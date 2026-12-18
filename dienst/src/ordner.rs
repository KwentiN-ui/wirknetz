//! Der veränderliche Modellordner (Meilenstein 18, A1 bis A3): hält den aktuellen
//! [`Bestand`], setzt Texte, legt Dateien an und nimmt Änderungen von außen auf.
//!
//! Jede Änderung baut einen neuen Bestand mit dem nächsten [`Ordnerstand`]. Neu gelesen
//! werden genau die geänderte Datei und die Dateien, die sie (auch mittelbar) nutzen;
//! alle anderen teilt der neue Bestand mit dem alten. Eine laufende Anfrage hält ihren
//! Bestand und rechnet auf ihm zu Ende. Änderungen laufen nacheinander (eine Sperre fürs
//! Schreiben), Anfragen warten nie auf sie.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use protokoll::{
    Aenderung, Angelegt, AnlegeAnfrage, AnlegeFehler, Befehl, BefehlAnfrage, Befehlsergebnis,
    DateiEintrag, DateiFehler, DateiPfad, DateiText, Dateiliste, Folgevorschlag, Gesetzt,
    Groessenangaben, KopieAnfrage, Kopiert, MeldungsAnfrage, Meldungsart, Modellmeldungen,
    Neugelesen, Ordnerstand, Projektdatei, PruefAnfrage, Pruefung, SetzAnfrage, TextAnfrage,
    Umbenannt, UmbenennAnfrage,
};

use crate::befehl;
use crate::bestand::{Bestand, Datei, Dateiinhalt, Quelle};
use crate::lesen::{Lesung, lies};

/// Wohin der Ordner schreibt. Der Dienst schreibt auf die Platte (erst in eine Datei
/// daneben, dann umbenennen); Tests halten die Texte im Speicher.
pub trait Ablage: Send + Sync {
    /// Schreibt den ganzen Text einer bestehenden Datei.
    ///
    /// # Errors
    /// Meldung des Betriebssystems; die Datei ist dann unverändert.
    fn schreibe(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()>;

    /// Legt eine neue Datei mit dem Text an, auch fehlende Ordner davor.
    ///
    /// # Errors
    /// Meldung des Betriebssystems, auch wenn es die Datei schon gibt.
    fn lege_an(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()>;

    /// Benennt eine Datei um (auch in einen anderen Ordner, fehlende Ordner davor legt sie
    /// an). Ohne eigene Umsetzung kann die Ablage das nicht.
    ///
    /// # Errors
    /// Meldung des Betriebssystems, auch wenn es `nach` schon gibt; `von` ist dann
    /// unverändert.
    fn benenne_um(&self, von: &DateiPfad, nach: &DateiPfad) -> std::io::Result<()> {
        let _ = (von, nach);
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            t!(
                "Diese Ablage kann nicht umbenennen",
                "This storage cannot rename"
            ),
        ))
    }
}

/// Eine Ablage, die nichts schreibt: Jeder Versuch ist ein Fehler. Für einen Ordner ohne
/// Schreibrecht und für Tests, die nur lesen.
pub struct KeineAblage;

impl Ablage for KeineAblage {
    fn schreibe(&self, _: &DateiPfad, _: &str) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            t!("Dieser Ordner wird nur gelesen", "This folder is read-only"),
        ))
    }
    fn lege_an(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.schreibe(pfad, text)
    }
}

/// Ob der Ordner Texte setzen und Dateien anlegen darf.
enum Zugang {
    /// Ja, über diese Ablage.
    Schreiben(Box<dyn Ablage>),
    /// Nein: Setzen und Anlegen werden als eigene Variante abgelehnt.
    NurLesen,
}

impl Zugang {
    fn ablage(&self) -> Option<&dyn Ablage> {
        match self {
            Self::Schreiben(a) => Some(a.as_ref()),
            Self::NurLesen => None,
        }
    }
}

/// Der Modellordner: der aktuelle Bestand und die Ablage.
pub struct Ordner {
    aktuell: RwLock<Arc<Bestand>>,
    /// Hält Änderungen nacheinander; Anfragen nehmen sie nie.
    aendern: Mutex<()>,
    zugang: Zugang,
    /// Befehle aus dem Bild formatieren die Dateien, die sie schreiben.
    autoformat: bool,
}

impl Ordner {
    /// Liest alle Dateien am Stand [`Ordnerstand::ANFANG`].
    pub fn neu(
        dateien: impl IntoIterator<Item = (DateiPfad, Quelle)>,
        ablage: Box<dyn Ablage>,
    ) -> Self {
        Self::aus_bestand(Bestand::aus_dateien(dateien), ablage)
    }

    /// Übernimmt einen gelesenen Bestand.
    #[must_use]
    pub fn aus_bestand(bestand: Bestand, ablage: Box<dyn Ablage>) -> Self {
        Self {
            aktuell: RwLock::new(Arc::new(bestand)),
            aendern: Mutex::new(()),
            zugang: Zugang::Schreiben(ablage),
            autoformat: false,
        }
    }

    /// Derselbe Ordner, in dem [`Ordner::befehl`] jede Datei, die es schreibt, gleich
    /// formatiert (Einrückung, Spalten wie beim Formatieren im Editor; Stücke mit Lesefehler
    /// bleiben). Ohne das bleibt der Text zeichengenau, wie ihn der Befehl ändert.
    #[must_use]
    pub fn mit_autoformat(self) -> Self {
        Self {
            autoformat: true,
            ..self
        }
    }

    /// Derselbe Ordner, aber nur lesend: Setzen gibt [`Gesetzt::NurLesen`], Anlegen
    /// [`AnlegeFehler::NurLesen`]. Änderungen von außen nimmt er weiter auf.
    #[must_use]
    pub fn nur_lesend(self) -> Self {
        Self {
            zugang: Zugang::NurLesen,
            ..self
        }
    }

    /// Der aktuelle Bestand. Eine Anfrage nimmt ihn einmal und rechnet darauf zu Ende.
    #[must_use]
    pub fn bestand(&self) -> Arc<Bestand> {
        Arc::clone(&self.aktuell.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Der aktuelle Stand; die Oberfläche fragt ihn alle paar Sekunden ab.
    #[must_use]
    pub fn stand(&self) -> Ordnerstand {
        self.bestand().stand
    }

    fn ersetze(&self, neu: Bestand) {
        *self.aktuell.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(neu);
    }

    /// Setzt den Text einer Datei. Geschrieben wird nur, wenn der Stand aktuell ist und
    /// der Text keinen eigenen Fehler hat.
    ///
    /// # Errors
    /// Unbekannte Datei, Schreibfehler (dann bleibt alles, wie es war).
    pub fn setze(&self, anfrage: &SetzAnfrage) -> Result<Gesetzt, DateiFehler> {
        let Some(ablage) = self.zugang.ablage() else {
            return Ok(Gesetzt::NurLesen);
        };
        if anfrage.datei.bibliothek().is_some() {
            return Ok(Gesetzt::NurLesen);
        }
        let _sperre = self.aendern.lock().unwrap_or_else(PoisonError::into_inner);
        let alt = self.bestand();
        if anfrage.stand != alt.stand {
            return Ok(Gesetzt::Veraltet { stand: alt.stand });
        }
        let Some(datei) = alt.dateien.get(&anfrage.datei) else {
            return Err(DateiFehler::Unbekannt {
                datei: anfrage.datei.clone(),
            });
        };
        if datei.text().is_some_and(|t| **t == *anfrage.text) {
            return Ok(Gesetzt::Gespeichert {
                stand: alt.stand,
                neu_gelesen: vec![Neugelesen {
                    datei: anfrage.datei.clone(),
                    meldungen: datei.meldungen.jetzt().clone(),
                }],
            });
        }
        let lesung = lies(&anfrage.datei, &anfrage.text, &alt.texte());
        if lesung.hat_eigene_fehler(&anfrage.datei) {
            return Ok(Gesetzt::EigeneFehler {
                meldungen: lesung.meldungen.in_jetzt(),
            });
        }
        ablage
            .schreibe(&anfrage.datei, &anfrage.text)
            .map_err(|f| DateiFehler::Schreiben {
                text: f.to_string(),
            })?;
        let (neu, neu_gelesen) = alt.mit_text(
            &anfrage.datei,
            &Dateiinhalt::Text(anfrage.text.as_str().into()),
            Some(lesung),
            false,
        );
        let stand = neu.stand;
        self.ersetze(neu);
        Ok(Gesetzt::Gespeichert { stand, neu_gelesen })
    }

    /// Führt einen Befehl aus dem Bild einer Ebene aus (GUI Scheibe 2). Gespeichert wird
    /// nur, wenn der Stand aktuell ist und keine geänderte Datei danach einen eigenen
    /// Fehler hat; dann alle geänderten Dateien in einem Zug.
    ///
    /// # Errors
    /// Schreibfehler; Dateien, die davor schon geschrieben waren, bleiben geschrieben und
    /// werden neu gelesen.
    #[expect(
        clippy::too_many_lines,
        reason = "ein Ablauf: prüfen, ausführen, jede Datei prüfen, speichern"
    )]
    pub fn befehl(&self, anfrage: &BefehlAnfrage) -> Result<Befehlsergebnis, DateiFehler> {
        let Some(ablage) = self.zugang.ablage() else {
            return Ok(Befehlsergebnis::NurLesen);
        };
        let _sperre = self.aendern.lock().unwrap_or_else(PoisonError::into_inner);
        let alt = self.bestand();
        if anfrage.stand != alt.stand {
            return Ok(Befehlsergebnis::Veraltet { stand: alt.stand });
        }
        if !alt.dateien.contains_key(&anfrage.datei) {
            return Err(DateiFehler::Unbekannt {
                datei: anfrage.datei.clone(),
            });
        }
        let ausgefuehrt =
            match befehl::fuehre_aus(&alt, &anfrage.datei, &anfrage.ebene, &anfrage.befehl) {
                Ok(a) => a,
                Err(befehl::Abgewiesen {
                    ergebnis:
                        Befehlsergebnis::Abgelehnt {
                            grund,
                            meldungen,
                            mut vorschlaege,
                            zeige,
                        },
                    fehlende_groesse,
                }) => {
                    if vorschlaege.is_empty() {
                        vorschlaege.extend(anlegen_vorschlag(
                            &alt,
                            anfrage,
                            fehlende_groesse.as_deref(),
                        ));
                    }
                    return Ok(Befehlsergebnis::Abgelehnt {
                        grund,
                        meldungen,
                        vorschlaege,
                        zeige,
                    });
                }
                Err(e) => return Ok(e.ergebnis),
            };
        // Nur, was sich wirklich ändert; jede geänderte Datei ohne eigenen Fehler.
        let mut texte = alt.texte();
        let mut geaendert: Vec<(DateiPfad, String, String)> = Vec::new();
        for (pfad, text) in &ausgefuehrt.texte {
            let vorher = alt
                .dateien
                .get(pfad)
                .and_then(|d| d.text().map(ToString::to_string))
                .unwrap_or_default();
            if vorher != *text {
                let text = if self.autoformat {
                    formatiere_geschrieben(pfad, text, &texte)
                } else {
                    text.clone()
                };
                if vorher != text {
                    geaendert.push((pfad.clone(), vorher, text));
                }
            }
        }
        if geaendert.is_empty() {
            return Ok(Befehlsergebnis::Unveraendert);
        }
        if let Some((pfad, _, _)) = geaendert.iter().find(|(p, _, _)| p.bibliothek().is_some()) {
            return Ok(Befehlsergebnis::Abgelehnt {
                grund: schreibgeschuetzt(pfad),
                meldungen: Vec::new(),
                vorschlaege: Vec::new(),
                zeige: Vec::new(),
            });
        }
        for (pfad, _, text) in &geaendert {
            texte.insert(pfad, text);
        }
        for (pfad, _, text) in &geaendert {
            let lesung = lies(pfad, text, &texte);
            if lesung.hat_eigene_fehler(pfad) {
                let vorschlaege =
                    anlegen_vorschlag(&alt, anfrage, lesung.fehlende_groesse.as_deref())
                        .into_iter()
                        .collect();
                let erste = lesung
                    .meldungen
                    .jetzt()
                    .iter()
                    .find(|m| m.art == Meldungsart::Eigen && &m.datei == pfad)
                    .map(|m| m.satz.clone())
                    .unwrap_or_default();
                return Ok(Befehlsergebnis::Abgelehnt {
                    grund: t!(
                        format!("Das ergäbe einen Fehler in {pfad}: {erste}"),
                        format!("That would give an error in {pfad}: {erste}")
                    ),
                    meldungen: lesung.meldungen.in_jetzt(),
                    vorschlaege,
                    zeige: Vec::new(),
                });
            }
        }
        if anfrage.nur_vorschau {
            return Ok(Befehlsergebnis::Vorschau {
                hinweis: ausgefuehrt.hinweis,
                dateien: geaendert.into_iter().map(|(p, _, _)| p).collect(),
                name: ausgefuehrt.name,
            });
        }
        let mut bestand = Arc::clone(&alt);
        let mut neu_gelesen = Vec::new();
        for (pfad, _, text) in &geaendert {
            ablage
                .schreibe(pfad, text)
                .map_err(|f| DateiFehler::Schreiben {
                    text: f.to_string(),
                })?;
            let (neu, gelesen) =
                bestand.mit_text(pfad, &Dateiinhalt::Text(text.as_str().into()), None, false);
            bestand = Arc::new(neu);
            neu_gelesen.extend(gelesen);
        }
        let stand = bestand.stand;
        *self.aktuell.write().unwrap_or_else(PoisonError::into_inner) = bestand;
        Ok(Befehlsergebnis::Gespeichert {
            stand,
            neu_gelesen,
            aenderungen: geaendert
                .into_iter()
                .map(|(datei, vorher, nachher)| Aenderung {
                    datei,
                    vorher,
                    nachher,
                })
                .collect(),
            waehle: ausgefuehrt.waehle,
            nachsatz: Box::new(protokoll::Nachsatz {
                hinweis: ausgefuehrt.hinweis,
                angebote: ausgefuehrt.angebote,
            }),
        })
    }

    /// Legt eine leere Datei an. Der Pfad wird geprüft; eine bestehende Datei bleibt.
    ///
    /// # Errors
    /// [`AnlegeFehler`] nach Ursache.
    pub fn lege_an(&self, anfrage: &AnlegeAnfrage) -> Result<Angelegt, AnlegeFehler> {
        let ablage = self.zugang.ablage().ok_or(AnlegeFehler::NurLesen)?;
        let pfad = DateiPfad::neu(anfrage.pfad.trim()).map_err(AnlegeFehler::Pfad)?;
        if pfad.bibliothek().is_some() {
            return Err(AnlegeFehler::NurLesen);
        }
        let _sperre = self.aendern.lock().unwrap_or_else(PoisonError::into_inner);
        let alt = self.bestand();
        if alt.dateien.contains_key(&pfad) {
            return Err(AnlegeFehler::Vorhanden { pfad });
        }
        ablage
            .lege_an(&pfad, "")
            .map_err(|f| AnlegeFehler::Schreiben {
                text: f.to_string(),
            })?;
        let (neu, _) = alt.mit_text(&pfad, &Dateiinhalt::Text("".into()), None, true);
        let stand = neu.stand;
        self.ersetze(neu);
        Ok(Angelegt { pfad, stand })
    }

    /// „Als Kopie übernehmen“: kopiert die Datei einer Bibliothek (`@std/a/b.wn`) und alle,
    /// die sie (mittelbar) relativ importiert, nach `bibliothek/a/b.wn` im Modellordner;
    /// ihre relativen `import`-Zeilen gelten dort weiter. Danach zeigt jede `import`-Zeile
    /// des Modellordners, die eine kopierte Datei meinte, auf die Kopie. Alles oder nichts
    /// bis aufs Schreiben (wie [`Ordner::befehl`]).
    ///
    /// # Errors
    /// [`AnlegeFehler::KeineBibliothek`], [`AnlegeFehler::Vorhanden`], wenn es eine Kopie
    /// schon gibt; [`AnlegeFehler::Veraltet`], [`AnlegeFehler::NurLesen`],
    /// [`AnlegeFehler::Schreiben`].
    pub fn uebernimm_kopie(&self, anfrage: &KopieAnfrage) -> Result<Kopiert, AnlegeFehler> {
        let ablage = self.zugang.ablage().ok_or(AnlegeFehler::NurLesen)?;
        let _sperre = self.aendern.lock().unwrap_or_else(PoisonError::into_inner);
        let alt = self.bestand();
        if anfrage.stand != alt.stand {
            return Err(AnlegeFehler::Veraltet { stand: alt.stand });
        }
        let keine = || AnlegeFehler::KeineBibliothek {
            pfad: anfrage.datei.clone(),
        };
        if anfrage.datei.bibliothek().is_none() || !alt.dateien.contains_key(&anfrage.datei) {
            return Err(keine());
        }
        // Die Datei und was sie relativ importiert, je mit dem Pfad ihrer Kopie.
        let mut kopien: Vec<(DateiPfad, DateiPfad, String)> = Vec::new();
        let mut offen = vec![anfrage.datei.clone()];
        while let Some(quelle) = offen.pop() {
            if kopien.iter().any(|(q, _, _)| *q == quelle) {
                continue;
            }
            let Some(text) = alt.dateien.get(&quelle).and_then(|d| d.text()) else {
                continue;
            };
            let ziel = DateiPfad::neu(&format!("{KOPIEN}{}", quelle.in_bibliothek()))
                .map_err(AnlegeFehler::Pfad)?;
            if alt.dateien.contains_key(&ziel) {
                return Err(AnlegeFehler::Vorhanden { pfad: ziel });
            }
            for pfad in importpfade(text) {
                if wirknetz_kern::bibliothek_von(pfad).is_none()
                    && let Some(z) = wirknetz_kern::import_ziel(quelle.als_str(), pfad)
                    && let Ok(z) = DateiPfad::neu(&z)
                {
                    offen.push(z);
                }
            }
            kopien.push((quelle, ziel, text.to_string()));
        }
        // Die Dateien des Modellordners, die eine kopierte Datei importieren.
        let mut umgestellt: Vec<(DateiPfad, String)> = Vec::new();
        for (pfad, datei) in &alt.dateien {
            let Some(text) = datei.text().filter(|_| pfad.bibliothek().is_none()) else {
                continue;
            };
            let neu = stelle_importe_um(pfad, text, &kopien);
            if neu != **text {
                umgestellt.push((pfad.clone(), neu));
            }
        }
        let schreibfehler = |f: std::io::Error| AnlegeFehler::Schreiben {
            text: f.to_string(),
        };
        let mut bestand = Arc::clone(&alt);
        for (_, ziel, text) in &kopien {
            ablage.lege_an(ziel, text).map_err(schreibfehler)?;
            let inhalt = Dateiinhalt::Text(text.as_str().into());
            bestand = Arc::new(bestand.mit_text(ziel, &inhalt, None, true).0);
        }
        for (pfad, text) in &umgestellt {
            ablage.schreibe(pfad, text).map_err(schreibfehler)?;
            let inhalt = Dateiinhalt::Text(text.as_str().into());
            bestand = Arc::new(bestand.mit_text(pfad, &inhalt, None, false).0);
        }
        let stand = bestand.stand;
        *self.aktuell.write().unwrap_or_else(PoisonError::into_inner) = bestand;
        let pfad = kopien
            .first()
            .map(|(_, z, _)| z.clone())
            .ok_or_else(keine)?;
        Ok(Kopiert {
            pfad,
            kopien: kopien.into_iter().map(|(_, z, _)| z).collect(),
            umgestellt: umgestellt.into_iter().map(|(p, _)| p).collect(),
            stand,
        })
    }

    /// Benennt eine Datei des Modellordners um oder verschiebt sie (ein Pfad mit `/` legt
    /// sie in einen Unterordner; ohne Endung kommt `.wn` dazu). Jede `import`-Zeile des
    /// Modellordners, die sie meint, zeigt danach auf den neuen Pfad, ihre eigenen relativen
    /// `import`-Zeilen gelten vom neuen Ort aus weiter; sonst bleibt jeder Text zeichengenau.
    /// Dateien der Bibliotheken bleiben unberührt. Erst wird umbenannt, dann werden die
    /// umgestellten Texte geschrieben; ein Schreibfehler danach lässt das Umbenennen stehen.
    ///
    /// # Errors
    /// [`AnlegeFehler::Unbekannt`], [`AnlegeFehler::Pfad`], [`AnlegeFehler::Vorhanden`],
    /// [`AnlegeFehler::Veraltet`], [`AnlegeFehler::NurLesen`] (auch für eine Datei einer
    /// Bibliothek, als Quelle oder Ziel), [`AnlegeFehler::Schreiben`].
    pub fn benenne_um(&self, anfrage: &UmbenennAnfrage) -> Result<Umbenannt, AnlegeFehler> {
        let ablage = self.zugang.ablage().ok_or(AnlegeFehler::NurLesen)?;
        let von = anfrage.datei.clone();
        let mut eingabe = anfrage.nach.trim().to_owned();
        if !eingabe.is_empty() && !eingabe.ends_with(protokoll::ENDUNG) {
            eingabe.push_str(protokoll::ENDUNG);
        }
        let nach = DateiPfad::neu(&eingabe).map_err(AnlegeFehler::Pfad)?;
        if von.bibliothek().is_some() || nach.bibliothek().is_some() {
            return Err(AnlegeFehler::NurLesen);
        }
        let _sperre = self.aendern.lock().unwrap_or_else(PoisonError::into_inner);
        let alt = self.bestand();
        if anfrage.stand != alt.stand {
            return Err(AnlegeFehler::Veraltet { stand: alt.stand });
        }
        let Some(datei) = alt.dateien.get(&von) else {
            return Err(AnlegeFehler::Unbekannt { pfad: von });
        };
        if nach == von {
            return Ok(Umbenannt {
                von,
                pfad: nach,
                umgestellt: Vec::new(),
                stand: alt.stand,
            });
        }
        if alt.dateien.contains_key(&nach) {
            return Err(AnlegeFehler::Vorhanden { pfad: nach });
        }
        // Der Inhalt am neuen Ort und die anderen Dateien mit umgestellten Zeilen.
        let inhalt = match &datei.inhalt {
            Dateiinhalt::Text(t) => {
                Dateiinhalt::Text(benenne_importe_um(&von, &nach, t, &von, &nach).into())
            }
            Dateiinhalt::Unlesbar(t) => Dateiinhalt::Unlesbar(t.clone()),
        };
        let mut umgestellt: Vec<(DateiPfad, String)> = Vec::new();
        for (pfad, d) in &alt.dateien {
            let Some(text) = d
                .text()
                .filter(|_| *pfad != von && pfad.bibliothek().is_none())
            else {
                continue;
            };
            let neu = benenne_importe_um(pfad, pfad, text, &von, &nach);
            if neu != **text {
                umgestellt.push((pfad.clone(), neu));
            }
        }
        let schreibfehler = |f: std::io::Error| AnlegeFehler::Schreiben {
            text: f.to_string(),
        };
        ablage.benenne_um(&von, &nach).map_err(schreibfehler)?;
        let mut bestand = Arc::new(alt.mit_text(&nach, &inhalt, None, true).0);
        let ergebnis = (|| {
            if let (Dateiinhalt::Text(neu), Some(vorher)) = (&inhalt, datei.text())
                && **neu != **vorher
            {
                ablage.schreibe(&nach, neu)?;
            }
            for (pfad, text) in &umgestellt {
                ablage.schreibe(pfad, text)?;
                let inhalt = Dateiinhalt::Text(text.as_str().into());
                bestand = Arc::new(bestand.mit_text(pfad, &inhalt, None, false).0);
            }
            Ok(())
        })();
        let bestand = bestand.ohne(&von);
        let stand = bestand.stand;
        self.ersetze(bestand);
        ergebnis.map_err(schreibfehler)?;
        Ok(Umbenannt {
            von,
            pfad: nach,
            umgestellt: umgestellt.into_iter().map(|(p, _)| p).collect(),
            stand,
        })
    }

    /// Nimmt die gelesene Projektdatei auf (in jeder Sprache gelesen, wegen der
    /// Meldungen). Ändert sie sich, steigt der Stand. Die Dateien der Bibliotheken bringt
    /// die Platte danach mit [`Ordner::von_aussen_mit`].
    pub fn setze_projekt(
        &self,
        projekt: wirknetz_sprache::Beide<Projektdatei>,
    ) -> Option<Ordnerstand> {
        let _sperre = self.aendern.lock().unwrap_or_else(PoisonError::into_inner);
        let alt = self.bestand();
        if *alt.projekt == projekt {
            return None;
        }
        let neu = Bestand {
            stand: alt.stand.naechster(),
            dateien: alt.dateien.clone(),
            projekt: Arc::new(projekt),
        };
        let stand = neu.stand;
        self.ersetze(neu);
        Some(stand)
    }

    /// Nimmt eine Änderung von außen auf (ein anderer Editor, Git): wie ein gesetzter Text,
    /// aber auch mit Fehlern (dann bleibt das letzte gute Modell und die Datei trägt
    /// Fehler). `None` heißt: Die Datei ist verschwunden. Gibt den neuen Stand, oder
    /// `None`, wenn sich nichts geändert hat (etwa das Echo des eigenen Schreibens).
    pub fn von_aussen(&self, pfad: &DateiPfad, quelle: Option<Quelle>) -> Option<Ordnerstand> {
        self.von_aussen_mit(pfad, || quelle)
    }

    /// Wie [`Ordner::von_aussen`], liest die Datei aber erst unter der Sperre für
    /// Änderungen: So kann ein gleichzeitiges Setzen nie von einem vorher gelesenen, älteren
    /// Text überschrieben werden.
    pub fn von_aussen_mit(
        &self,
        pfad: &DateiPfad,
        lies: impl FnOnce() -> Option<Quelle>,
    ) -> Option<Ordnerstand> {
        // Die Standardbibliothek ist eingebettet; eigene Bibliotheken liest die Platte.
        if pfad.bibliothek() == Some(protokoll::STD_NAME) {
            return None;
        }
        let _sperre = self.aendern.lock().unwrap_or_else(PoisonError::into_inner);
        let quelle = lies();
        let alt = self.bestand();
        let vorher = alt.dateien.get(pfad);
        let neu = match (quelle, vorher) {
            (None, None) => return None,
            (None, Some(_)) => alt.ohne(pfad),
            (Some(Quelle::Text(t)), Some(d)) if d.text().is_some_and(|a| **a == *t) => {
                return None;
            }
            (Some(Quelle::Unlesbar(t)), Some(d)) if matches!(&d.inhalt, Dateiinhalt::Unlesbar(a) if *a == t) =>
            {
                return None;
            }
            (Some(q), _) => {
                let inhalt = match q {
                    Quelle::Text(t) => Dateiinhalt::Text(t.into()),
                    Quelle::Unlesbar(t) => Dateiinhalt::Unlesbar(t),
                };
                alt.mit_text(pfad, &inhalt, None, vorher.is_none()).0
            }
        };
        let stand = neu.stand;
        self.ersetze(neu);
        Some(stand)
    }
}

impl Bestand {
    /// Die Texte aller lesbaren Dateien, für `import`.
    pub(crate) fn texte(&self) -> BTreeMap<&DateiPfad, &str> {
        self.dateien
            .iter()
            .filter_map(|(p, d)| d.text().map(|t| (p, &**t)))
            .collect()
    }

    /// Der Bestand mit dem neuen Inhalt von `pfad`, am nächsten Stand. Neu gelesen werden
    /// `pfad` (mit `lesung`, wenn schon gelesen) und jede Datei, die `pfad` nutzt; bei
    /// `neue_datei` auch jede Datei mit eigenem Fehler (ein `import` kann jetzt treffen).
    /// Dazu die neu gelesenen Dateien mit ihren Meldungen, `pfad` zuerst.
    fn mit_text(
        &self,
        pfad: &DateiPfad,
        inhalt: &Dateiinhalt,
        lesung: Option<Lesung>,
        neue_datei: bool,
    ) -> (Self, Vec<Neugelesen>) {
        let mut dateien = self.dateien.clone();
        let vorher = self.dateien.get(pfad).and_then(|d| d.geladen.clone());
        let datei = match inhalt {
            Dateiinhalt::Text(t) => {
                let lesung = lesung.unwrap_or_else(|| {
                    let mut texte = self.texte();
                    texte.insert(pfad, t);
                    lies(pfad, t, &texte)
                });
                Datei::aus(inhalt.clone(), lesung, vorher)
            }
            Dateiinhalt::Unlesbar(t) => Datei::unlesbar(t.clone(), vorher),
        };
        dateien.insert(pfad.clone(), Arc::new(datei));
        let neu = Self {
            stand: self.stand.naechster(),
            dateien,
            projekt: Arc::clone(&self.projekt),
        };
        let mut betroffen: BTreeSet<&DateiPfad> = self
            .dateien
            .iter()
            .filter(|(p, d)| *p != pfad && d.nutzt.contains(pfad))
            .map(|(p, _)| p)
            .collect();
        if neue_datei {
            betroffen.extend(
                self.dateien
                    .iter()
                    .filter(|(p, d)| {
                        *p != pfad
                            && d.meldungen
                                .jetzt()
                                .iter()
                                .any(|m| m.art == Meldungsart::Eigen)
                    })
                    .map(|(p, _)| p),
            );
        }
        let neu = neu.lies_neu(&betroffen);
        let neu_gelesen = std::iter::once(pfad)
            .chain(betroffen)
            .filter_map(|p| {
                Some(Neugelesen {
                    datei: p.clone(),
                    meldungen: neu.dateien.get(p)?.meldungen.jetzt().clone(),
                })
            })
            .collect();
        (neu, neu_gelesen)
    }

    /// Der Bestand ohne `pfad`, am nächsten Stand; die Dateien, die ihn nutzten, neu
    /// gelesen.
    fn ohne(&self, pfad: &DateiPfad) -> Self {
        let mut dateien = self.dateien.clone();
        dateien.remove(pfad);
        let neu = Self {
            stand: self.stand.naechster(),
            dateien,
            projekt: Arc::clone(&self.projekt),
        };
        let betroffen: BTreeSet<&DateiPfad> = self
            .dateien
            .iter()
            .filter(|(_, d)| d.nutzt.contains(pfad))
            .map(|(p, _)| p)
            .collect();
        neu.lies_neu(&betroffen)
    }

    /// Liest die genannten Dateien mit den Texten dieses Bestands neu; ihr letztes gutes
    /// Modell bleibt, wenn sie jetzt Fehler haben.
    fn lies_neu(mut self, pfade: &BTreeSet<&DateiPfad>) -> Self {
        let mut ersetzt = Vec::with_capacity(pfade.len());
        {
            let texte = self.texte();
            for &p in pfade {
                let Some(alt) = self.dateien.get(p) else {
                    continue;
                };
                let Some(text) = alt.text() else {
                    continue;
                };
                let lesung = lies(p, text, &texte);
                ersetzt.push((
                    p.clone(),
                    Datei::aus(
                        Dateiinhalt::Text(Arc::clone(text)),
                        lesung,
                        alt.geladen.clone(),
                    ),
                ));
            }
        }
        for (p, d) in ersetzt {
            self.dateien.insert(p, Arc::new(d));
        }
        self
    }

    /// Alle Dateien mit Art und Zahl der Fehler.
    #[must_use]
    pub fn dateiliste(&self) -> Dateiliste {
        Dateiliste {
            stand: self.stand,
            dateien: self
                .dateien
                .iter()
                .map(|(pfad, d)| {
                    let eigene = |art: Meldungsart| {
                        d.meldungen
                            .jetzt()
                            .iter()
                            .filter(|m| m.art == art && &m.datei == pfad)
                            .count()
                    };
                    DateiEintrag {
                        pfad: pfad.clone(),
                        art: d.art.clone(),
                        eigene_fehler: eigene(Meldungsart::Eigen),
                        folgefehler: eigene(Meldungsart::Folge),
                    }
                })
                .collect(),
        }
    }

    /// Text einer Datei mit ihren Meldungen.
    ///
    /// # Errors
    /// Unbekannte oder unlesbare Datei.
    pub fn text(&self, anfrage: &TextAnfrage) -> Result<DateiText, DateiFehler> {
        let d = self.datei_unter(&anfrage.datei)?;
        match &d.inhalt {
            Dateiinhalt::Text(t) => Ok(DateiText {
                datei: anfrage.datei.clone(),
                stand: self.stand,
                text: t.to_string(),
                meldungen: d.meldungen.jetzt().clone(),
            }),
            Dateiinhalt::Unlesbar(t) => Err(DateiFehler::Unlesbar { text: t.clone() }),
        }
    }

    /// Prüft einen Text für eine Datei, ohne etwas zu ändern: alle Meldungen des Kerns.
    /// Die Datei muss es noch nicht geben.
    #[must_use]
    pub fn pruefe(&self, anfrage: &PruefAnfrage) -> Pruefung {
        Pruefung {
            stand: self.stand,
            meldungen: lies(&anfrage.datei, &anfrage.text, &self.texte())
                .meldungen
                .in_jetzt(),
        }
    }

    /// Meldungen eines Modells: eigene und Folgefehler aller Dateien, die es nutzt.
    ///
    /// # Errors
    /// Unbekannte Datei.
    pub fn meldungen(&self, anfrage: &MeldungsAnfrage) -> Result<Modellmeldungen, DateiFehler> {
        let d = self.datei_unter(&anfrage.modell)?;
        Ok(Modellmeldungen {
            stand: self.stand,
            meldungen: d.meldungen.jetzt().clone(),
        })
    }

    fn datei_unter(&self, pfad: &DateiPfad) -> Result<&Datei, DateiFehler> {
        self.dateien
            .get(pfad)
            .map(AsRef::as_ref)
            .ok_or_else(|| DateiFehler::Unbekannt {
                datei: pfad.clone(),
            })
    }

    /// Die Pfade aller Dateien, sortiert.
    #[must_use]
    pub fn pfade(&self) -> Vec<DateiPfad> {
        self.dateien.keys().cloned().collect()
    }

    /// Die Namen der Bibliotheken, die eine `import`-Zeile des Modellordners nennt, die
    /// die Projektdatei aber nicht nennt (eine eingetragene ohne Dateien zählt als bekannt;
    /// einen fehlenden Ordner meldet die Projektdatei selbst), sortiert.
    #[must_use]
    pub fn unbekannte_bibliotheken(&self) -> Vec<String> {
        let mut bekannt: BTreeSet<&str> = self
            .dateien
            .keys()
            .filter_map(DateiPfad::bibliothek)
            .collect();
        bekannt.insert(protokoll::STD_NAME);
        let eingetragen = self.projekt.in_sprache(wirknetz_sprache::Sprache::De);
        bekannt.extend(eingetragen.bibliotheken.iter().map(|b| b.name.als_str()));
        // Ein fehlerhafter Eintrag (etwa ein fehlender Ordner) gilt nicht, ist aber
        // geschrieben: Die Meldung der Projektdatei sagt mehr als „nicht eingetragen“.
        bekannt.extend(
            eingetragen
                .fehlerhaft
                .iter()
                .map(protokoll::Bibliotheksname::als_str),
        );
        let mut namen: BTreeSet<String> = BTreeSet::new();
        for (pfad, datei) in &self.dateien {
            let Some(text) = datei.text().filter(|_| pfad.bibliothek().is_none()) else {
                continue;
            };
            for p in importpfade(text) {
                if let Some(name) = wirknetz_kern::bibliothek_von(p)
                    && !bekannt.contains(name)
                {
                    namen.insert(name.to_owned());
                }
            }
        }
        namen.into_iter().collect()
    }
}

/// Der Ordner im Modellordner, in den „Als Kopie übernehmen“ Dateien einer Bibliothek
/// legt.
const KOPIEN: &str = "bibliothek/";

/// Die Pfade der `import`-Zeilen eines Texts, wie sie dastehen.
fn importpfade(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(importpfad).map(|(_, p, _)| p)
}

/// Eine Zeile `import "<pfad>": …`, geteilt in das Stück vor dem Pfad, den Pfad und den
/// Rest ab dem schließenden `"`.
fn importpfad(zeile: &str) -> Option<(&str, &str, &str)> {
    let rest = zeile.trim_start().strip_prefix("import")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let anfang = zeile.find('"')? + 1;
    let laenge = zeile.get(anfang..)?.find('"')?;
    Some((
        zeile.get(..anfang)?,
        zeile.get(anfang..anfang + laenge)?,
        zeile.get(anfang + laenge..)?,
    ))
}

/// `text` der Datei `pfad` mit jeder `import`-Zeile, die eine Datei aus `kopien` (Quelle,
/// Kopie, Text) meint, auf die Kopie umgestellt; sonst zeichengenau gleich.
fn stelle_importe_um(
    pfad: &DateiPfad,
    text: &str,
    kopien: &[(DateiPfad, DateiPfad, String)],
) -> String {
    let mut aus = String::with_capacity(text.len());
    for zeile in text.split_inclusive('\n') {
        let neu = importpfad(zeile).and_then(|(vor, alt, nach)| {
            let ziel = wirknetz_kern::import_ziel(pfad.als_str(), alt)?;
            let (_, kopie, _) = kopien.iter().find(|(q, _, _)| q.als_str() == ziel)?;
            Some(format!(
                "{vor}{}{nach}",
                wirknetz_kern::import_pfad(pfad.als_str(), kopie.als_str())
            ))
        });
        aus.push_str(neu.as_deref().unwrap_or(zeile));
    }
    aus
}

/// `text` der Datei, die bisher unter `alt_ort` lag und jetzt unter `neu_ort` liegt (für
/// jede andere Datei beide gleich), nachdem `von` in `nach` umbenannt wurde: Jede `import`-
/// Zeile in den Modellordner, deren Datei jetzt anders heißt oder die vom neuen Ort aus
/// anders lautet, zeigt auf dieselbe Datei wie vorher. Zeilen in eine Bibliothek und
/// ungültige Pfade bleiben; sonst zeichengenau gleich.
fn benenne_importe_um(
    alt_ort: &DateiPfad,
    neu_ort: &DateiPfad,
    text: &str,
    von: &DateiPfad,
    nach: &DateiPfad,
) -> String {
    let mut aus = String::with_capacity(text.len());
    for zeile in text.split_inclusive('\n') {
        let neu = importpfad(zeile).and_then(|(vor, pfad, rest)| {
            if wirknetz_kern::bibliothek_von(pfad).is_some() {
                return None;
            }
            let ziel = wirknetz_kern::import_ziel(alt_ort.als_str(), pfad)?;
            let ziel = if ziel == von.als_str() {
                nach.als_str()
            } else if alt_ort == neu_ort {
                return None;
            } else {
                ziel.as_str()
            };
            let neu = wirknetz_kern::import_pfad(neu_ort.als_str(), ziel);
            (neu != pfad).then(|| format!("{vor}{neu}{rest}"))
        });
        aus.push_str(neu.as_deref().unwrap_or(zeile));
    }
    aus
}

/// Warum eine Datei einer Bibliothek sich nicht ändern lässt.
pub(crate) fn schreibgeschuetzt(pfad: &DateiPfad) -> String {
    let name = pfad.bibliothek().unwrap_or_default();
    if name != protokoll::STD_NAME {
        return t!(
            format!(
                "{pfad} gehört zur Bibliothek @{name} und ist in diesem Projekt schreibgeschützt. Zum Ändern „Als Kopie übernehmen“ oder ihren Ordner als Projekt öffnen."
            ),
            format!(
                "{pfad} belongs to the library @{name} and is read-only in this project. To change it, use “Copy into project” or open its folder as a project."
            )
        );
    }
    t!(
        format!(
            "{pfad} gehört zur Standardbibliothek und ist schreibgeschützt. Zum Ändern „Als Kopie übernehmen“."
        ),
        format!(
            "{pfad} belongs to the standard library and is read-only. To change it, use “Copy into project”."
        )
    )
}

/// Fehlt eine Größe (`fehlende_groesse`, aus der Art des Fehlers): der Vorschlag, sie
/// anzulegen und `befehl` dann noch einmal auszuführen (in einem Schritt, also ein
/// Rückgängig). Einheit und Beschreibung trägt er schon, wo `befehl` sie eindeutig sagt
/// (etwa die Einheit der Laufgröße für ihre Grenze, [`befehl::vorbelegung`]).
fn anlegen_vorschlag(
    bestand: &Bestand,
    anfrage: &BefehlAnfrage,
    fehlende_groesse: Option<&str>,
) -> Option<Folgevorschlag> {
    let name = fehlende_groesse.filter(|n| !n.is_empty())?.to_owned();
    let befehl = &anfrage.befehl;
    let (einheit, beschreibung) =
        befehl::vorbelegung(bestand, &anfrage.datei, &anfrage.ebene, befehl, &name);
    let mut befehle = vec![Befehl::GroesseAnlegen {
        angaben: Groessenangaben {
            name: name.clone(),
            einheit,
            bereich: String::new(),
            beschreibung,
            anschluss: false,
            lauf: protokoll::Laufrolle::Keine,
            menge: None,
        },
    }];
    match befehl {
        Befehl::Mehrere(v) => befehle.extend(v.iter().cloned()),
        b => befehle.push(b.clone()),
    }
    Some(Folgevorschlag {
        text: t!(
            format!("Größe {name} anlegen"),
            format!("Create quantity {name}")
        ),
        befehl: Befehl::Mehrere(befehle),
    })
}

/// Der Text `text` der Datei `pfad`, formatiert wie beim Formatieren im Editor.
fn formatiere_geschrieben(
    pfad: &DateiPfad,
    text: &str,
    texte: &BTreeMap<&DateiPfad, &str>,
) -> String {
    let wurzel = crate::lesen::Ordnerquelle { ordner: "", texte };
    wirknetz_kern::quelltext::Quelltext::lies_in(pfad.als_str(), text, &wurzel)
        .formatiert()
        .text
}
