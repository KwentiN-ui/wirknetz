//! Der Bestand: alle Dateien des Modellordners zu einem Stand, mit dem zuletzt fehlerfrei
//! gelesenen Modell je Datei. Ein Bestand ändert sich nie; eine Änderung baut einen neuen
//! (siehe [`crate::Ordner`]), der die unveränderten Dateien mit dem alten teilt. Eine
//! Anfrage hält ihren Bestand über einen gezählten Verweis und rechnet auf ihm zu Ende.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use protokoll::{
    AuswahlInfo, BlockInfo, BlockName, DateiPfad, Dateiart, FrageFehler, Gleichsetzung,
    GroesseInfo, GroesseName, Kennung, LadeFehler, Liste, Meldung, ModellEintrag, ModellName,
    ModellZustand, Modellgueltigkeit, Ordnerstand, Projektdatei, PunktInfo, PunktName, PunktWert,
    Rechenstand, Stuetzpunkt, StuetzpunktAnfrage, SuchAnfrage, TeilInfo, TeilName,
};

use wirknetz_kern::{BlockId, GroesseId, Inhalt, Modell, Struktur, TeilId};
use wirknetz_sprache::Beide;

use crate::bild::teil_pfad;
use crate::lesen::{Lesung, lies};
use crate::text::{block_info, groesse_info};

/// Inhalt einer Modelldatei, wie der Dienst sie vorfindet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quelle {
    /// Der Text der Datei.
    Text(String),
    /// Die Datei war nicht lesbar; Meldung des Betriebssystems.
    Unlesbar(String),
}

self_cell::self_cell!(
    /// Ein Modell mit seinem Strukturgraphen, der es leiht. Beide leben zusammen hinter
    /// einem gezählten Verweis, solange eine Anfrage oder ein Bestand sie hält.
    struct ModellMitStruktur {
        owner: Modell,
        #[covariant]
        dependent: Struktur,
    }
);

/// Ein geladenes Modell mit seinem Strukturgraphen und dem Suchtext je Größe.
pub(crate) struct Geladen {
    gebaut: ModellMitStruktur,
    /// Name und Beschreibung je Größe in Kleinbuchstaben, in der Reihenfolge der Größen.
    suchtext_groessen: Vec<String>,
    /// Ungleichungs-Blöcke mit Name und Formel in Kleinbuchstaben.
    suchtext_nachweise: Vec<(BlockId, String)>,
    /// Gerechnete Lagen der Ebenen dieses Modells; sie hängen nur vom Modell ab und
    /// gelten, solange es gilt.
    pub(crate) lagen: crate::ebene::Lagen,
    /// Was der Finder durchsucht; einmal je Modell gezeichnet.
    pub(crate) findliste: std::sync::OnceLock<Vec<crate::ebene::Findzeile>>,
    /// Gelöste Verläufe der zuletzt gerechneten Frage als warmer Start der nächsten
    /// (Ziehen); der Schlüssel ist der Aufbau der Frage.
    pub(crate) vorlage: std::sync::Mutex<Option<(String, wirknetz_kern::Vorlage)>>,
    /// Zu einem Modell mit geteilter Laufgröße ohne Spanne das stationäre und das
    /// zeitliche Modell, je mit eigener Struktur, einmal gebaut (K9).
    zeit: Option<Box<Zeitgeladen>>,
    /// Platz und Metadaten der Elementzeilen der gelesenen Datei (Ebenenbild).
    pub(crate) metadaten: wirknetz_kern::metadaten::Metadaten,
}

/// Das stationäre und das zeitliche Modell zu einem gelesenen ([`Geladen::fuer_frage`]).
struct Zeitgeladen {
    stationaer: Geladen,
    zeitlich: Geladen,
}

impl Geladen {
    pub(crate) fn neu(modell: Modell) -> Self {
        let zeit = modell.hat_zeitmodelle().then(|| {
            Box::new(Zeitgeladen {
                stationaer: Self::neu(modell.stationaer().clone()),
                zeitlich: Self::neu(modell.zeitlich().clone()),
            })
        });
        let gebaut = ModellMitStruktur::new(modell, |m| Struktur::neu(m));
        let modell = gebaut.borrow_owner();
        // Gleichgesetzte Größen sind auch unter ihren Namen in den Teilen zu finden.
        let mut innen: HashMap<GroesseId, String> = HashMap::new();
        for (t, teil) in modell.teile().iter() {
            let pfad = teil_pfad(modell, t);
            for (name, aussen) in teil.gleichgesetzt() {
                let text = innen.entry(aussen).or_default();
                text.push('\n');
                text.push_str(pfad.als_str());
                text.push(protokoll::PFAD_TRENNER);
                text.push_str(name);
            }
        }
        let suchtext_groessen = modell
            .groessen()
            .iter()
            .map(|(id, g)| {
                suchform(&format!(
                    "{}\n{}{}",
                    g.name(),
                    g.beschreibung().unwrap_or_default(),
                    innen.get(&id).map_or("", String::as_str)
                ))
            })
            .collect();
        let suchtext_nachweise = modell
            .bloecke()
            .iter()
            .filter(|(_, b)| match b.inhalt() {
                Inhalt::Ungleichung { .. } => true,
                Inhalt::Abhaengigkeit { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Gleichung { .. }
                | Inhalt::Faelle(_)
                | Inhalt::Kennlinie(_)
                | Inhalt::Katalogspalte { .. } => false,
            })
            .filter_map(|(id, _)| {
                let info = block_info(modell, id)?;
                Some((id, suchform(&format!("{}\n{}", info.name, info.formel))))
            })
            .collect();
        Self {
            gebaut,
            suchtext_groessen,
            suchtext_nachweise,
            lagen: crate::ebene::Lagen::default(),
            findliste: std::sync::OnceLock::new(),
            vorlage: std::sync::Mutex::new(None),
            zeit,
            metadaten: wirknetz_kern::metadaten::Metadaten::default(),
        }
    }

    /// Das Modell, an das eine Frage geht: mit Spanne (`span`) das zeitliche, sonst das
    /// stationäre; ohne geteilte Laufgröße ohne Spanne dieses selbst. Kennungen von Größen
    /// und Blöcken stimmen in allen drei überein.
    pub(crate) fn fuer_frage(&self, mit_spanne: bool) -> &Self {
        match &self.zeit {
            Some(zeit) if mit_spanne => &zeit.zeitlich,
            Some(zeit) => &zeit.stationaer,
            None => self,
        }
    }

    /// Das Modell.
    pub(crate) fn modell(&self) -> &Modell {
        self.gebaut.borrow_owner()
    }

    /// Sein Strukturgraph.
    /// Die Ungleichungen des Modells, die als Nachweis taugen, in der Reihenfolge der Datei.
    pub(crate) fn nachweis_bloecke(&self) -> impl Iterator<Item = BlockId> + '_ {
        self.suchtext_nachweise.iter().map(|(id, _)| *id)
    }

    pub(crate) fn struktur(&self) -> &Struktur<'_> {
        self.gebaut.borrow_dependent()
    }
}

/// Text einer Datei oder warum er fehlt.
#[derive(Clone)]
pub(crate) enum Dateiinhalt {
    Text(Arc<str>),
    Unlesbar(String),
}

/// Eine Datei des Bestands mit dem, was der Dienst aus ihrem Text abgeleitet hat.
pub(crate) struct Datei {
    pub(crate) inhalt: Dateiinhalt,
    /// Modell, Bibliothek oder unlesbar.
    pub(crate) art: Dateiart,
    /// Meldungen beim Lesen dieser Datei (als gelesene Datei), auch die in genutzten Dateien;
    /// in beiden Sprachen, denn Anfragen beider Sprachen lesen sie.
    pub(crate) meldungen: Beide<Vec<Meldung>>,
    /// Ladefehler für die Modellliste: der erste Fehler, wenn es kein gutes Modell gibt.
    pub(crate) erster: Beide<Option<LadeFehler>>,
    /// Die Dateien, die das Lesen (auch mittelbar) geladen hat, ohne sie selbst.
    pub(crate) nutzt: Vec<DateiPfad>,
    /// Das zuletzt fehlerfrei gelesene Modell; bleibt, solange der Text Fehler hat.
    pub(crate) geladen: Option<Arc<Geladen>>,
}

impl Datei {
    /// Baut die Datei aus einer Lesung; `vorher` ist das letzte gute Modell, das bleibt,
    /// wenn die Lesung Fehler hat.
    pub(crate) fn aus(inhalt: Dateiinhalt, lesung: Lesung, vorher: Option<Arc<Geladen>>) -> Self {
        let Lesung {
            art,
            meldungen,
            erster,
            nutzt,
            modell,
            fehlende_groesse: _,
            metadaten,
        } = lesung;
        let geladen = match modell {
            Some(m) => {
                let mut g = Geladen::neu(m);
                g.metadaten = metadaten;
                Some(Arc::new(g))
            }
            None => vorher,
        };
        Self {
            inhalt,
            art,
            meldungen,
            erster,
            nutzt,
            geladen,
        }
    }

    pub(crate) fn unlesbar(text: String, vorher: Option<Arc<Geladen>>) -> Self {
        Self {
            art: Dateiart::Unlesbar { text: text.clone() },
            meldungen: Beide::default(),
            erster: Beide::gleich(Some(LadeFehler::Datei { text: text.clone() })),
            inhalt: Dateiinhalt::Unlesbar(text),
            nutzt: Vec::new(),
            geladen: vorher,
        }
    }

    pub(crate) fn text(&self) -> Option<&Arc<str>> {
        match &self.inhalt {
            Dateiinhalt::Text(t) => Some(t),
            Dateiinhalt::Unlesbar(_) => None,
        }
    }
}

/// Alle Dateien des Modellordners zu einem Stand. Unveränderlich; Anfragen lesen ihn ohne
/// Sperre.
pub struct Bestand {
    pub(crate) stand: Ordnerstand,
    pub(crate) dateien: BTreeMap<DateiPfad, Arc<Datei>>,
    /// Was die Projektdatei `wirknetz.toml` einbindet und was an ihr falsch ist.
    pub(crate) projekt: Arc<Beide<Projektdatei>>,
}

impl Bestand {
    /// Baut einen Bestand aus Modellen ohne Ordner, etwa für Tests: Jeder Name wird zur
    /// Datei `<name>.wn`; `import` findet die anderen Dateien unter ihrem Pfad. Ein Name,
    /// der kein gültiger Pfad ist, fällt weg. Eine fehlerhafte Datei verhindert nichts, sie
    /// erscheint mit ihrer Meldung in der Modellliste.
    pub fn aus_quellen(quellen: impl IntoIterator<Item = (ModellName, Quelle)>) -> Self {
        Self::aus_dateien(
            quellen
                .into_iter()
                .filter_map(|(name, q)| Some((DateiPfad::aus_modell(&name).ok()?, q))),
        )
    }

    /// Baut einen Bestand aus den Dateien des Modellordners, am Stand
    /// [`Ordnerstand::ANFANG`]. Dazu kommen die Dateien der Standardbibliothek unter
    /// `@std/…`; eine übergebene Datei unter `@std/` zählt nicht. Dateien eigener
    /// Bibliotheken (`@name/…`) liest die Platte und gibt sie hier mit.
    pub fn aus_dateien(dateien: impl IntoIterator<Item = (DateiPfad, Quelle)>) -> Self {
        let inhalte: BTreeMap<DateiPfad, Dateiinhalt> = dateien
            .into_iter()
            .filter(|(pfad, _)| pfad.bibliothek() != Some(protokoll::STD_NAME))
            .map(|(pfad, q)| {
                let inhalt = match q {
                    Quelle::Text(t) => Dateiinhalt::Text(t.into()),
                    Quelle::Unlesbar(t) => Dateiinhalt::Unlesbar(t),
                };
                (pfad, inhalt)
            })
            .chain(
                crate::standard::dateien()
                    .map(|(pfad, text)| (pfad, Dateiinhalt::Text(text.into()))),
            )
            .collect();
        let texte: BTreeMap<&DateiPfad, &str> = inhalte
            .iter()
            .filter_map(|(p, i)| match i {
                Dateiinhalt::Text(t) => Some((p, &**t)),
                Dateiinhalt::Unlesbar(_) => None,
            })
            .collect();
        let dateien = inhalte
            .iter()
            .map(|(pfad, inhalt)| {
                let datei = match inhalt {
                    Dateiinhalt::Text(t) => Datei::aus(inhalt.clone(), lies(pfad, t, &texte), None),
                    Dateiinhalt::Unlesbar(t) => Datei::unlesbar(t.clone(), None),
                };
                (pfad.clone(), Arc::new(datei))
            })
            .collect();
        Self {
            stand: Ordnerstand::ANFANG,
            dateien,
            projekt: Arc::default(),
        }
    }

    /// Der Stand des Bestands.
    #[must_use]
    pub fn stand(&self) -> Ordnerstand {
        self.stand
    }

    /// Derselbe Bestand mit der gelesenen Projektdatei, am selben Stand (beim Öffnen).
    #[must_use]
    pub fn mit_projekt(self, projekt: Beide<Projektdatei>) -> Self {
        Self {
            projekt: Arc::new(projekt),
            ..self
        }
    }

    /// Was die Projektdatei `wirknetz.toml` einbindet, mit ihren Meldungen.
    #[must_use]
    pub fn projekt(&self) -> &Projektdatei {
        self.projekt.jetzt()
    }

    /// Modellliste (Anfrage 1): die Modelle unter ihrem Pfad ohne Endung. Ein Modell mit
    /// Fehlern, das einen guten Stand hat, erscheint als geladen.
    #[must_use]
    pub fn modellliste(&self) -> Liste<ModellEintrag> {
        Liste::aus(self.dateien.iter().filter_map(|(pfad, d)| {
            let zustand = match (&d.art, &d.geladen) {
                (Dateiart::Bibliothek, _) => return None,
                (Dateiart::Modell | Dateiart::Unlesbar { .. }, Some(g)) => ModellZustand::Geladen {
                    groessen: g.modell().groessen().len(),
                    bloecke: g.modell().bloecke().len(),
                    punkte: g.modell().punkte().len(),
                },
                (Dateiart::Modell | Dateiart::Unlesbar { .. }, None) => ModellZustand::Fehlerhaft(
                    d.erster.jetzt().clone().unwrap_or(LadeFehler::Datei {
                        text: t!("kein Modell gelesen", "no model read").to_owned(),
                    }),
                ),
            };
            Some(ModellEintrag {
                name: pfad.modell(),
                zustand,
            })
        }))
    }

    /// Die Datei eines Modells.
    fn datei(&self, name: &ModellName) -> Option<&Datei> {
        let pfad = DateiPfad::aus_modell(name).ok()?;
        self.dateien.get(&pfad).map(AsRef::as_ref)
    }

    /// `true`, wenn der Bestand ein Modell dieses Namens führt, geladen oder fehlerhaft.
    #[must_use]
    pub fn kennt(&self, name: &ModellName) -> bool {
        self.datei(name)
            .is_some_and(|d| !matches!(d.art, Dateiart::Bibliothek))
    }

    /// Auf welchem Stand eine Antwort für dieses Modell gerechnet ist.
    #[must_use]
    pub fn rechenstand(&self, name: &ModellName) -> Rechenstand {
        let pfad = DateiPfad::aus_modell(name).ok();
        let modell = match (self.datei(name), pfad) {
            (Some(d), Some(pfad)) => match (
                d.meldungen
                    .jetzt()
                    .iter()
                    .find(|m| m.art != protokoll::Meldungsart::Hinweis),
                &d.inhalt,
            ) {
                (Some(erste), _) => Modellgueltigkeit::LetzterGuterStand {
                    meldungen: d
                        .meldungen
                        .jetzt()
                        .iter()
                        .filter(|m| m.art != protokoll::Meldungsart::Hinweis)
                        .count(),
                    erste: erste.clone(),
                },
                (None, Dateiinhalt::Unlesbar(text)) => Modellgueltigkeit::LetzterGuterStand {
                    meldungen: 1,
                    erste: Meldung {
                        datei: pfad,
                        stelle: protokoll::Textstelle {
                            zeile: 1,
                            spalte: 1,
                            laenge: 0,
                        },
                        art: protokoll::Meldungsart::Eigen,
                        satz: text.clone(),
                        bau: None,
                    },
                },
                (None, Dateiinhalt::Text(_)) => Modellgueltigkeit::Fehlerfrei,
            },
            _ => Modellgueltigkeit::Fehlerfrei,
        };
        Rechenstand {
            stand: self.stand,
            modell,
        }
    }

    /// Das geladene Modell zu einem Namen: das letzte gute.
    pub(crate) fn geladen(&self, name: &ModellName) -> Result<&Geladen, FrageFehler> {
        let datei = self
            .datei(name)
            .filter(|d| !matches!(d.art, Dateiart::Bibliothek))
            .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Modell(name.clone())))?;
        match (&datei.geladen, datei.erster.jetzt()) {
            (Some(g), _) => Ok(g),
            (None, f) => Err(FrageFehler::ModellNichtGeladen {
                modell: name.clone(),
                text: match f {
                    Some(LadeFehler::Datei { text }) => text.clone(),
                    Some(LadeFehler::Lesen { zeile, text }) => t!(
                        format!("Zeile {zeile}: {text}"),
                        format!("Line {zeile}: {text}")
                    ),
                    Some(LadeFehler::StaerkeMitVorzeichen {
                        zeile,
                        block,
                        groesse,
                    }) => t!(
                        format!("Zeile {zeile}: {}", staerke_mit_vorzeichen(block, groesse)),
                        format!("Line {zeile}: {}", staerke_mit_vorzeichen(block, groesse))
                    ),
                    None => t!("kein Modell gelesen", "no model read").to_owned(),
                },
            }),
        }
    }

    /// Größen suchen (Anfrage 2): höchstens [`protokoll::HOECHSTENS`] Treffer und ihre
    /// Gesamtzahl. Ein Durchlauf über die Größen, ohne Kopie des Modells. Größen aus
    /// [`SuchAnfrage::ohne`] stehen schon in der Auflistung und zählen nicht mit.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn suche_groessen(&self, anfrage: &SuchAnfrage) -> Result<Liste<GroesseInfo>, FrageFehler> {
        let geladen = self.geladen(&anfrage.modell)?;
        let nadel = suchform(anfrage.text.trim());
        Ok(Liste::aus(
            geladen
                .modell()
                .groessen()
                .iter()
                .zip(&geladen.suchtext_groessen)
                .filter(|(_, text)| text.contains(&nadel))
                .filter_map(|((id, _), _)| groesse_info(geladen.modell(), id))
                .filter(|info| !anfrage.ohne.contains(&info.name)),
        ))
    }

    /// Stützpunkte einer Kennlinie ab einer Nummer, höchstens [`protokoll::HOECHSTENS`];
    /// die Gesamtzahl zählt ab dieser Nummer.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell, unbekannter Block oder keine Kennlinie.
    pub fn stuetzpunkte(
        &self,
        anfrage: &StuetzpunktAnfrage,
    ) -> Result<Liste<Stuetzpunkt>, FrageFehler> {
        let geladen = self.geladen(&anfrage.modell)?;
        let unbekannt = || FrageFehler::UnbekannteKennung(Kennung::Block(anfrage.block.clone()));
        let block = geladen
            .modell()
            .block_id(anfrage.block.als_str())
            .and_then(|id| geladen.modell().block(id))
            .ok_or_else(unbekannt)?;
        let Inhalt::Kennlinie(k) = block.inhalt() else {
            return Err(unbekannt());
        };
        let n = k.stellen().len();
        let ab = anfrage.ab.min(n);
        let punkte = k
            .stellen()
            .iter()
            .zip(k.werte())
            .skip(ab)
            .take(protokoll::HOECHSTENS)
            .map(|(x, y)| Stuetzpunkt { x: *x, y: *y })
            .collect();
        Ok(Liste::begrenzt(punkte, n - ab))
    }

    /// Ungleichungs-Blöcke suchen, die als Nachweis gewählt werden können.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn suche_nachweise(&self, anfrage: &SuchAnfrage) -> Result<Liste<BlockInfo>, FrageFehler> {
        let geladen = self.geladen(&anfrage.modell)?;
        let nadel = suchform(anfrage.text.trim());
        Ok(Liste::aus(
            geladen
                .suchtext_nachweise
                .iter()
                .filter(|(_, text)| text.contains(&nadel))
                .filter_map(|(id, _)| block_info(geladen.modell(), *id))
                .filter(|info| !anfrage.ohne_bloecke.contains(info.name.name())),
        ))
    }

    /// Baum der Teile eines Modells, die obersten in der Reihenfolge der Datei.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn teile(&self, modell: &ModellName) -> Result<Vec<TeilInfo>, FrageFehler> {
        let m = self.geladen(modell)?.modell();
        Ok(m.oberste_teile().filter_map(|t| teil_info(m, t)).collect())
    }

    /// Auswahlen und Kataloge eines Modells mit ihren Zeilen, für die Eingabe der Wahl.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn auswahlen(&self, modell: &ModellName) -> Result<Vec<AuswahlInfo>, FrageFehler> {
        let m = self.geladen(modell)?.modell();
        Ok(m.auswahlen()
            .iter()
            .filter_map(|(id, _)| crate::text::auswahl_info(m, id))
            .collect())
    }

    /// Punkte eines Modells mit ihren Werten (Anfrage 3).
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn punkte(&self, modell: &ModellName) -> Result<Liste<PunktInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        let m = geladen.modell();
        let struktur = geladen.struktur();
        Ok(Liste::aus(m.punkte().iter().map(|p| {
            // Ohne Rollen (nur bei fremder Kennung) gilt jeder Wert als Eingang wie bisher.
            let rollen = struktur.rollen(p, &[]).ok();
            PunktInfo {
                name: PunktName::neu(p.name()),
                werte: p
                    .werte()
                    .iter()
                    .filter_map(|(g, wert)| {
                        groesse_info(m, *g).map(|groesse| PunktWert {
                            groesse,
                            wert: *wert,
                            folge: rollen.as_ref().and_then(|r| r.rolle(*g))
                                == Some(wirknetz_kern::Punktrolle::Folge),
                        })
                    })
                    .collect(),
                wahlen: p
                    .wahlen()
                    .iter()
                    .filter_map(|&(auswahl, zeile)| {
                        crate::text::wahl(m, wirknetz_kern::Zeilenwahl { auswahl, zeile })
                    })
                    .collect(),
            }
        })))
    }

    /// Angaben zu genannten Größen, etwa denen aus der Adresse.
    ///
    /// # Errors
    /// Unbekanntes Modell oder unbekannte Größe.
    pub fn beschreibe_groessen(
        &self,
        modell: &ModellName,
        namen: &[GroesseName],
    ) -> Result<Vec<GroesseInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        namen
            .iter()
            .map(|n| {
                geladen
                    .modell()
                    .groesse_id(n.als_str())
                    .and_then(|id| groesse_info(geladen.modell(), id))
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(n.clone())))
            })
            .collect()
    }

    /// Angaben zu genannten Blöcken.
    ///
    /// # Errors
    /// Unbekanntes Modell oder unbekannter Block.
    pub fn beschreibe_bloecke(
        &self,
        modell: &ModellName,
        namen: &[protokoll::BlockName],
    ) -> Result<Vec<BlockInfo>, FrageFehler> {
        let geladen = self.geladen(modell)?;
        namen
            .iter()
            .map(|n| {
                geladen
                    .modell()
                    .block_id(n.als_str())
                    .and_then(|id| block_info(geladen.modell(), id))
                    .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Block(n.clone())))
            })
            .collect()
    }
}

/// Ein Teil mit seinen Kindern.
fn teil_info(modell: &Modell, t: TeilId) -> Option<TeilInfo> {
    let teil = modell.teil(t)?;
    Some(TeilInfo {
        pfad: teil_pfad(modell, t),
        name: TeilName::neu(teil.name()),
        baustein: teil.baustein().to_owned(),
        groessen: teil.groessen().len(),
        bloecke: teil.bloecke().len(),
        gleichgesetzt: teil
            .gleichgesetzt()
            .filter_map(|(innen, aussen)| {
                Some(Gleichsetzung {
                    innen: innen.to_owned(),
                    aussen: GroesseName::neu(modell.name(aussen)?),
                })
            })
            .collect(),
        kinder: teil
            .kinder()
            .iter()
            .filter_map(|k| teil_info(modell, *k))
            .collect(),
    })
}

/// Form eines Texts für die Suche: klein geschrieben, Doppelgänger gefaltet (µ wie μ).
fn suchform(text: &str) -> String {
    wirknetz_kern::gefaltet(&text.to_lowercase()).into_owned()
}

/// Ladefehler auf der Leitung; die Stärke mit Vorzeichen als eigene Variante.
pub(crate) fn lade_fehler(fehler: &wirknetz_kern::LeseFehler) -> LadeFehler {
    match &fehler.ursache {
        wirknetz_kern::LeseUrsache::Modell(wirknetz_kern::ModellFehler::StaerkeMitVorzeichen {
            block,
            groesse,
        }) => LadeFehler::StaerkeMitVorzeichen {
            zeile: fehler.stelle.zeile,
            block: BlockName::neu(block.as_str()),
            groesse: GroesseName::neu(groesse.as_str()),
        },
        ursache => LadeFehler::Lesen {
            zeile: fehler.stelle.zeile,
            text: ursache.to_string(),
        },
    }
}

/// Satz zu einer Stärke mit einer Größe mit Vorzeichen.
pub(crate) fn staerke_mit_vorzeichen(block: &BlockName, groesse: &GroesseName) -> String {
    t!(
        format!(
            "Der Stärke-Block {block} enthält {groesse}, eine Größe mit Vorzeichen; ein Potenzgesetz verbindet nur positive Größen"
        ),
        format!(
            "The scaling block {block} contains {groesse}, a signed quantity; a power law connects only positive quantities"
        )
    )
}
