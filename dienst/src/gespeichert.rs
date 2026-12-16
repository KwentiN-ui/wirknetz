//! Gespeicherte Fragen (Scheibe 4, Teil C): der Abschnitt `question` des Kerns als Paare der
//! Adresse und zurück. Der Dienst baut nichts nach, was der Kern liefert: Lesen, Stellbarkeit
//! und Vorschläge kommen aus dem Kern, hier wird nur übersetzt.

use std::collections::BTreeMap;

use protokoll::{
    DateiPfad, Fragehindernis, Fragekorrektur, GespeicherteFrage, ModellName, Optimiert, Rolle,
    Suchvorgabe,
};
use wirknetz_kern::bild::Hinweisursache;
use wirknetz_kern::korrektur::Korrektur;
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::{Datei, Stelle};
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::{Frageentwurf, Modell};

use crate::lesen::Ordnerquelle;

/// Vorschläge je Hindernis höchstens.
const KORREKTUREN_JE_HINDERNIS: usize = 3;

/// Die Richtung des Kerns als Richtung des Protokolls und zurück.
fn richtung(r: wirknetz_kern::Zielrichtung) -> protokoll::Zielrichtung {
    match r {
        wirknetz_kern::Zielrichtung::Kleinstes => protokoll::Zielrichtung::Kleinstes,
        wirknetz_kern::Zielrichtung::Groesstes => protokoll::Zielrichtung::Groesstes,
    }
}

fn richtung_kern(r: protokoll::Zielrichtung) -> wirknetz_kern::Zielrichtung {
    match r {
        protokoll::Zielrichtung::Kleinstes => wirknetz_kern::Zielrichtung::Kleinstes,
        protokoll::Zielrichtung::Groesstes => wirknetz_kern::Zielrichtung::Groesstes,
    }
}

/// Die Paare der Adresse, die den Entwurf stellen: dieselben, die die Oberfläche selbst
/// schreibt ([`protokoll::Frage::als_abfrage`], [`Suchvorgabe::als_abfrage`]).
#[must_use]
/// `arbeitswert` gibt einer Größe über einem Bereich den Wert, an dem die übrigen
/// Werkzeuge rechnen (C3: sichtbar in der Adresse statt leer).
///
/// `achse` sagt, ob ein Name unter `range` oder `optimize` eine diskrete Achse ist:
/// `Some(true)` für eine Variantentabelle, `Some(false)` für eine Größe mit Wertemenge.
pub(crate) fn abfrage_aus(
    modell: &ModellName,
    e: &Frageentwurf,
    arbeitswert: &dyn Fn(&str) -> Option<f64>,
    achse: &dyn Fn(&str) -> Option<bool>,
) -> Vec<(String, String)> {
    let mut paare: Vec<(String, String)> = Vec::new();
    for (g, w) in &e.bekannt {
        paare.push(("bekannt".to_owned(), format!("{g}:{w}")));
    }
    let achsen = achsen_aus(e, achse);
    let ist_achse = |g: &str| achse(g).is_some();
    for (g, _) in e.bereiche.iter().filter(|(g, _)| !ist_achse(g)) {
        if let Some(x) = arbeitswert(g) {
            paare.push(("bekannt".to_owned(), format!("{g}:{x}")));
        }
    }
    for (g, spanne) in e.bereiche.iter().filter(|(g, _)| !ist_achse(g)) {
        let b = protokoll::Bereichsangabe {
            groesse: protokoll::GroesseName::neu(g),
            von: spanne.as_ref().map(|s| s.0.clone()).unwrap_or_default(),
            bis: spanne.as_ref().map(|s| s.1.clone()).unwrap_or_default(),
        };
        paare.push((protokoll::BEREICH_SCHLUESSEL.to_owned(), b.als_wert()));
    }
    for (g, (von, bis)) in &e.streuungen {
        let b = protokoll::Bereichsangabe {
            groesse: protokoll::GroesseName::neu(g),
            von: von.clone(),
            bis: bis.clone(),
        };
        paare.push((protokoll::STREUT.to_owned(), b.als_wert()));
    }
    for g in &e.konstanten {
        paare.push((protokoll::KONSTANT.to_owned(), g.clone()));
    }
    if let Some((lauf, (von, bis))) = &e.spanne {
        let b = protokoll::Bereichsangabe {
            groesse: protokoll::GroesseName::neu(lauf),
            von: von.clone(),
            bis: bis.clone(),
        };
        paare.push((protokoll::SPANNE.to_owned(), b.als_wert()));
    }
    for g in &e.gesucht {
        paare.push(("gesucht".to_owned(), g.clone()));
    }
    let mut frage = protokoll::Frage::aus_abfrage(
        modell.clone(),
        paare
            .iter()
            .map(|(k, w)| (k.as_str(), w.as_str()))
            .chain(e.nachweise.iter().map(|n| ("nachweis", n.as_str())))
            .chain(e.start.iter().map(|s| ("start", s.as_str())))
            .chain(e.zusatzbloecke.iter().map(|z| ("zusatz", z.as_str()))),
    );
    for (a, z) in &e.wahlen {
        frage.waehle(protokoll::Wahl {
            auswahl: protokoll::AuswahlName::neu(a),
            zeile: protokoll::ZeilenName::neu(z),
        });
    }
    frage.achsen = achsen;
    let vorgabe = Suchvorgabe {
        ziel: e
            .ziel
            .as_ref()
            .map(|(g, r)| (protokoll::GroesseName::neu(g), richtung(*r))),
        optimiert: e
            .optimiert
            .iter()
            .filter(|(g, _)| !ist_achse(g))
            .map(|(g, bereich)| {
                let mut o = Optimiert::ohne_bereich(protokoll::GroesseName::neu(g));
                if let Some((u, b)) = bereich
                    && let (Ok(unten), Ok(oben)) = (u.trim().parse(), b.trim().parse())
                {
                    o.suchbereich = Some(protokoll::Bereich { unten, oben });
                }
                o
            })
            .collect(),
        auslegungsfaelle: e
            .auslegungsfaelle
            .iter()
            .map(|(name, werte)| protokoll::Auslegungsfall {
                name: name.clone(),
                werte: werte
                    .iter()
                    .map(|(g, w)| (protokoll::GroesseName::neu(g), w.clone()))
                    .collect(),
            })
            .collect(),
    };
    frage
        .als_abfrage()
        .into_iter()
        .chain(vorgabe.als_abfrage())
        .map(|(k, w)| (k.to_owned(), w))
        .collect()
}

/// Die diskreten Achsen eines Entwurfs (V4): erst die unter `range`, dann die unter
/// `optimize`; `achse` wie bei [`abfrage_aus`].
fn achsen_aus(
    e: &Frageentwurf,
    achse: &dyn Fn(&str) -> Option<bool>,
) -> Vec<protokoll::Frageachse> {
    let mut achsen = Vec::new();
    for (liste, zeilen, suche) in [
        (&e.bereiche, &e.bereichszeilen, false),
        (&e.optimiert, &e.suchzeilen, true),
    ] {
        for (g, spanne) in liste {
            let angabe = match achse(g) {
                Some(true) => protokoll::Achsenangabe::Tabelle {
                    tabelle: protokoll::AuswahlName::neu(g),
                    zeilen: zeilen
                        .iter()
                        .find(|(t, _)| t == g)
                        .map(|(_, z)| z.iter().map(protokoll::ZeilenName::neu).collect())
                        .unwrap_or_default(),
                },
                Some(false) => protokoll::Achsenangabe::Groesse {
                    groesse: protokoll::GroesseName::neu(g),
                    von: spanne.as_ref().map(|s| s.0.clone()).unwrap_or_default(),
                    bis: spanne.as_ref().map(|s| s.1.clone()).unwrap_or_default(),
                },
                None => continue,
            };
            achsen.push(protokoll::Frageachse { angabe, suche });
        }
    }
    achsen
}

/// Der Entwurf aus den Paaren der Adresse. Freie Größen gehören nicht zur Frage; Zahlen
/// bekommen den Dezimalpunkt.
#[must_use]
pub(crate) fn entwurf_aus(
    name: &str,
    beschreibung: &str,
    abfrage: &[(String, String)],
) -> Frageentwurf {
    let paare = || abfrage.iter().map(|(k, w)| (k.as_str(), w.as_str()));
    let frage = protokoll::Frage::aus_abfrage(ModellName::neu("x"), paare());
    let vorgabe = Suchvorgabe::aus_abfrage(paare());
    let punkt = |w: &str| protokoll::dezimalpunkt(w.trim()).into_owned();
    let mut e = Frageentwurf {
        name: name.trim().to_owned(),
        beschreibung: Some(beschreibung.trim())
            .filter(|b| !b.is_empty())
            .map(Into::into),
        ..Frageentwurf::default()
    };
    // Eine Größe über einem Bereich steht im Text nur unter `bereich`, ihr Wert in der
    // Adresse ist der Arbeitswert der übrigen Werkzeuge.
    e.bereiche = frage
        .bereiche
        .iter()
        .map(|b| {
            let spanne = (!b.von.trim().is_empty() || !b.bis.trim().is_empty())
                .then(|| (punkt(&b.von), punkt(&b.bis)));
            (b.groesse.to_string(), spanne)
        })
        .collect();
    for eintrag in &frage.groessen {
        match &eintrag.rolle {
            Rolle::Bekannt(_) if frage.bereich(&eintrag.groesse).is_some() => {}
            Rolle::Bekannt(w) => e.bekannt.push((eintrag.groesse.to_string(), punkt(w))),
            Rolle::Gesucht => e.gesucht.push(eintrag.groesse.to_string()),
            Rolle::Frei => {}
        }
    }
    e.streuungen = frage
        .streuungen
        .iter()
        .map(|b| (b.groesse.to_string(), (punkt(&b.von), punkt(&b.bis))))
        .collect();
    e.konstanten = frage.konstanten.iter().map(ToString::to_string).collect();
    e.spanne = frage
        .spanne
        .as_ref()
        .map(|b| (b.groesse.to_string(), (b.von.clone(), b.bis.clone())));
    e.nachweise = frage.nachweise.iter().map(ToString::to_string).collect();
    e.start = frage.start.as_ref().map(ToString::to_string);
    e.wahlen = frage
        .wahlen
        .iter()
        .map(|w| (w.auswahl.to_string(), w.zeile.to_string()))
        .collect();
    e.zusatzbloecke = frage.zusatz;
    e.ziel = vorgabe.ziel.map(|(g, r)| (g.to_string(), richtung_kern(r)));
    e.optimiert = vorgabe
        .optimiert
        .iter()
        .map(|o| {
            (
                o.groesse.to_string(),
                o.suchbereich
                    .map(|b| (b.unten.to_string(), b.oben.to_string())),
            )
        })
        .collect();
    for a in &frage.achsen {
        let name = a.name().to_owned();
        let (liste, zeilenliste) = if a.suche {
            (&mut e.optimiert, &mut e.suchzeilen)
        } else {
            (&mut e.bereiche, &mut e.bereichszeilen)
        };
        match &a.angabe {
            protokoll::Achsenangabe::Tabelle { zeilen, .. } => {
                liste.push((name.clone(), None));
                if !zeilen.is_empty() {
                    zeilenliste.push((name, zeilen.iter().map(ToString::to_string).collect()));
                }
            }
            protokoll::Achsenangabe::Groesse { von, bis, .. } => {
                let spanne = (!von.trim().is_empty() || !bis.trim().is_empty())
                    .then(|| (punkt(von), punkt(bis)));
                liste.push((name, spanne));
            }
        }
    }
    e.auslegungsfaelle = vorgabe
        .auslegungsfaelle
        .iter()
        .map(|l| {
            (
                l.name.clone(),
                l.werte
                    .iter()
                    .map(|(g, w)| (g.to_string(), punkt(w)))
                    .collect(),
            )
        })
        .collect();
    e
}

/// Der Name, den die Oberfläche aus der Frage nehmen kann, um das Hindernis zu beheben.
fn hindernisname(h: &wirknetz_kern::Fragehindernis) -> Option<String> {
    use wirknetz_kern::Fragehindernis as H;
    match h {
        H::UnbekannteGroesse { name }
        | H::AuswahlStattGroesse { name }
        | H::UnbekannterNachweis { name }
        | H::KeinNachweis { name }
        | H::UnbekannterPunkt { name }
        | H::UnbekannteAuswahl { name }
        | H::UnbekannterName { name }
        | H::BestimmteTabelle { name, .. }
        | H::BekanntUndGesucht { name }
        | H::OptimiertUndGesucht { name }
        | H::OhneBereich { name }
        | H::BereichAusserhalb { name }
        | H::BekanntUndBereich { name }
        | H::VerlaufBekannt { name }
        | H::LaufgroesseGesucht { name }
        | H::KonstantOhneWert { name }
        | H::StreuungWiderspruch { name, .. }
        | H::AchseZweimal { name, .. }
        | H::Spaltengroesse { name, .. }
        | H::ZelleAusserhalb { name, .. }
        | H::BereichGemischt { name } => Some(name.clone()),
        H::UnbekannteZeile { auswahl, .. } | H::NeueAchseNachTeilmenge { auswahl, .. } => {
            Some(auswahl.clone())
        }
        H::Achse { .. }
        | H::Doppelt { .. }
        | H::ZielNichtGesucht { .. }
        | H::OhneZiel { .. }
        | H::AuslegungsfallArbeitspunkt { .. }
        | H::NameImModell { .. }
        | H::BereichMitBestem { .. } => None,
    }
}

/// Das Stück des Texts an `s` (Zeile und Spalte ab 1, Länge in Zeichen).
fn stueck(text: &str, s: &Stelle) -> Option<String> {
    let zeile = text.lines().nth(s.zeile.checked_sub(1)?)?;
    Some(
        zeile
            .chars()
            .skip(s.spalte.checked_sub(1)?)
            .take(s.laenge)
            .collect(),
    )
}

/// Die gespeicherten Fragen, die in der Datei selbst stehen, mit ihren Paaren und, wenn
/// eine nicht stellbar ist, den Hindernissen samt Vorschlägen des Kerns. `text` ist der
/// Text, aus dem `modell` gelesen ist.
#[must_use]
pub(crate) fn gespeicherte_fragen(
    pfad: &DateiPfad,
    text: &str,
    modell: &Modell,
    texte: &BTreeMap<&DateiPfad, &str>,
) -> Vec<GespeicherteFrage> {
    let eigene: Vec<_> = modell
        .fragen()
        .iter()
        .filter(|f| f.stelle().name.datei == Datei::HAUPT)
        .collect();
    if eigene.is_empty() {
        return Vec::new();
    }
    let wurzel = Ordnerquelle { ordner: "", texte };
    let q = Quelltext::lies_in(pfad.als_str(), text, &wurzel);
    let mit_hindernis = eigene.iter().any(|f| !f.hindernisse().is_empty());
    let verzeichnis = mit_hindernis.then(|| Verzeichnis::neu(pfad.als_str(), text, &wurzel));
    let name_des_modells = pfad.modell();
    eigene
        .into_iter()
        .map(|f| {
            let abfrage = q
                .frage_entwurf(f.name())
                .map(|e| e.in_zahlen(modell))
                .map(|e| {
                    let arbeitswert = |g: &str| {
                        let id = modell.groesse_id(g)?;
                        f.stellung()?.belegung().wert(id)
                    };
                    let achse = |g: &str| {
                        if modell.auswahl_id(g).is_some() {
                            return Some(true);
                        }
                        let id = modell.groesse_id(g)?;
                        (!modell.groesse(id)?.wertemenge().ist_stetig()).then_some(false)
                    };
                    abfrage_aus(&name_des_modells, &e, &arbeitswert, &achse)
                })
                .unwrap_or_default();
            let hindernisse = f
                .hindernisse()
                .iter()
                .map(|h| {
                    let (text_h, name) = match &h.ursache {
                        Hinweisursache::Frage { hindernis, .. } => {
                            (hindernis.to_string(), hindernisname(hindernis))
                        }
                        andere => (andere.to_string(), None),
                    };
                    let korrekturen = verzeichnis
                        .as_ref()
                        .map(|v| v.korrekturen_zu_hinweis(h, &wurzel))
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|k| match k {
                            Korrektur::Ersetze {
                                stelle, text: neu, ..
                            } => {
                                let alt = stueck(text, &stelle)?;
                                Some(Fragekorrektur {
                                    titel: t!(
                                        format!("„{alt}“ durch „{neu}“ ersetzen"),
                                        format!("Replace “{alt}” with “{neu}”")
                                    ),
                                    zeile: stelle.zeile,
                                    spalte: stelle.spalte,
                                    laenge: stelle.laenge,
                                    alt,
                                    neu,
                                })
                            }
                            // Eine Stelle je Vorschlag: mehrere Stellen zugleich behebt der Editor.
                            Korrektur::Anlegen { .. }
                            | Korrektur::ErsetzeAlle { .. }
                            | Korrektur::Aendere { .. }
                            | Korrektur::ZeileEntfernen { .. } => None,
                        })
                        .take(KORREKTUREN_JE_HINDERNIS)
                        .collect();
                    Fragehindernis {
                        text: text_h,
                        zeile: h.stelle.zeile,
                        korrekturen,
                        name,
                    }
                })
                .collect();
            GespeicherteFrage {
                name: f.name().to_owned(),
                beschreibung: f.beschreibung().map(ToOwned::to_owned),
                zeile: f.stelle().zeilen.erste,
                abfrage,
                stellbar: f.ist_stellbar(),
                hindernisse,
            }
        })
        .collect()
}

/// Ersetzt an Zeile und Spalte (ab 1, in Zeichen) `laenge` Zeichen durch `neu`, wenn dort
/// `alt` steht; `None` sonst.
#[must_use]
pub(crate) fn ersetze_stelle(
    text: &str,
    zeile: usize,
    spalte: usize,
    laenge: usize,
    alt: &str,
    neu: &str,
) -> Option<String> {
    let mut anfang = 0;
    for (i, z) in text.split_inclusive('\n').enumerate() {
        if i + 1 == zeile {
            let von = z
                .char_indices()
                .nth(spalte.checked_sub(1)?)
                .map(|(b, _)| b)?;
            let bis = z
                .get(von..)?
                .char_indices()
                .nth(laenge)
                .map_or(z.len(), |(b, _)| von + b);
            if z.get(von..bis)? != alt {
                return None;
            }
            let mut aus = String::with_capacity(text.len() + neu.len());
            aus.push_str(text.get(..anfang + von)?);
            aus.push_str(neu);
            aus.push_str(text.get(anfang + bis..)?);
            return Some(aus);
        }
        anfang += z.len();
    }
    None
}

impl crate::Bestand {
    /// Die gespeicherten Fragen einer Datei, auf dem letzten fehlerfreien Stand.
    ///
    /// # Errors
    /// Unbekannte Datei oder Datei ohne guten Stand.
    pub fn gespeicherte_fragen(
        &self,
        anfrage: &protokoll::FragenAnfrage,
    ) -> Result<Vec<GespeicherteFrage>, protokoll::EbenenFehler> {
        let datei = self.dateien.get(&anfrage.datei).ok_or_else(|| {
            protokoll::EbenenFehler::UnbekannteDatei {
                datei: anfrage.datei.clone(),
            }
        })?;
        let geladen =
            datei
                .geladen
                .as_ref()
                .ok_or_else(|| protokoll::EbenenFehler::KeinGuterStand {
                    datei: anfrage.datei.clone(),
                })?;
        Ok(self.fragen_von(&anfrage.datei, datei, geladen.modell()))
    }

    /// Was [`protokoll::Befehl::FragenAufraeumen`] aus den gespeicherten Fragen von `datei`
    /// nähme (je Eintrag Frage und Name), ohne etwas zu ändern; leer bei einer unbekannten
    /// Datei oder einem Text mit Lesefehlern.
    #[must_use]
    pub fn aufzuraeumen(&self, datei: &DateiPfad) -> Vec<(String, String)> {
        let texte = self.texte();
        let Some(text) = texte.get(datei).copied() else {
            return Vec::new();
        };
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        Quelltext::lies_in(datei.als_str(), text, &wurzel).raeume_fragen()
    }

    /// Die gespeicherten Fragen von `datei` aus ihrem guten Modell. Vorschläge nur, wenn
    /// der Text der Datei das Modell ergab (ohne eigenen Fehler), sonst passen die Stellen
    /// nicht.
    pub(crate) fn fragen_von(
        &self,
        pfad: &DateiPfad,
        datei: &crate::bestand::Datei,
        modell: &Modell,
    ) -> Vec<GespeicherteFrage> {
        let texte = self.texte();
        let text = datei.text().map(AsRef::as_ref).unwrap_or_default();
        let mut fragen = gespeicherte_fragen(pfad, text, modell, &texte);
        if datei.meldungen.jetzt().iter().any(|m| {
            m.art != protokoll::Meldungsart::Folge && m.art != protokoll::Meldungsart::Hinweis
        }) {
            for f in &mut fragen {
                for h in &mut f.hindernisse {
                    h.korrekturen.clear();
                }
            }
        }
        fragen
    }
}
