//! Ein Teil als Formular (Teile als Bündel, Variante A): Eingaben mit den Werten eines
//! Punkts, die Ergebnisse daraus und die Nachweise des Teils mit Auslastung. Gerechnet wird
//! mit der Frage „Eingänge des Punkts bekannt, die übrigen Größen des Teils gesucht“, wie
//! das Punkte-Gitter seine blassen Werte rechnet.

use std::collections::HashMap;

use protokoll::{
    Art, BlockForm, EbenenFehler, Frage, GroesseName, PunktName, Teilauswahl, Teilfeld, Teilform,
    TeilformAnfrage, Teilnachweis,
};
use wirknetz_kern::{Modell, Punkt, Punktrolle, Struktur, TeilId};

use crate::Bestand;
use crate::bild::teil_pfad;
use crate::text::{auswahl_info, block_info, groesse_info};

/// Name im Teil: was nach `vorne` kommt.
fn innen<'a>(voll: &'a str, vorne: &str) -> Option<&'a str> {
    voll.strip_prefix(vorne)
}

/// Das Teil zum Pfad.
fn teil_zum_pfad(m: &Modell, pfad: &str) -> Option<TeilId> {
    m.teile()
        .iter()
        .map(|(id, _)| id)
        .find(|&id| teil_pfad(m, id).als_str() == pfad)
}

/// Die Frage „Eingänge des Punkts bekannt (mit seinen Wahlen), `gesucht` gesucht,
/// `nachweise` als Nachweise“ an einem Punkt, mit ihm als Startpunkt.
pub(crate) fn frage_am_punkt(
    modell: &protokoll::ModellName,
    m: &Modell,
    struktur: &Struktur<'_>,
    p: &Punkt,
    gesucht: &[GroesseName],
    nachweise: Vec<protokoll::BlockName>,
) -> Frage {
    let mut frage = Frage::leer(modell.clone());
    frage.start = Some(PunktName::neu(p.name()));
    if let Ok(rollen) = struktur.rollen(p, &[]) {
        for (g, rolle) in rollen.alle() {
            if *rolle != Punktrolle::Eingang {
                continue;
            }
            let (Some(info), Some(w)) = (groesse_info(m, *g), p.wert(*g)) else {
                continue;
            };
            frage.groessen.push(protokoll::Eintrag {
                groesse: info.name,
                rolle: protokoll::Rolle::Bekannt(format!("{w}")),
            });
        }
    }
    for &(auswahl, zeile) in p.wahlen() {
        if let Some(w) = crate::text::wahl(m, wirknetz_kern::Zeilenwahl { auswahl, zeile }) {
            frage.wahlen.push(w);
        }
    }
    let bekannt: Vec<GroesseName> = frage.groessen.iter().map(|e| e.groesse.clone()).collect();
    frage
        .groessen
        .extend(
            gesucht
                .iter()
                .filter(|g| !bekannt.contains(g))
                .map(|g| protokoll::Eintrag {
                    groesse: g.clone(),
                    rolle: protokoll::Rolle::Gesucht,
                }),
        );
    frage.nachweise = nachweise;
    frage
}

/// Nachweise (Ungleichungen) eines Teils und seiner Teile, mit vollem Namen.
pub(crate) fn nachweise_im_teil(m: &Modell, t: TeilId) -> Vec<protokoll::BlockInfo> {
    let Some(teil) = m.teil(t) else {
        return Vec::new();
    };
    let mut liste: Vec<protokoll::BlockInfo> = teil
        .bloecke()
        .iter()
        .filter_map(|&b| block_info(m, b))
        .filter(|b| b.form == BlockForm::Ungleichung)
        .collect();
    for &k in teil.kinder() {
        liste.extend(nachweise_im_teil(m, k));
    }
    liste
}

impl Bestand {
    /// Das Formular eines Teils an einem Punkt.
    ///
    /// # Errors
    /// Unbekannte Datei, Datei ohne guten Stand, unbekanntes Teil.
    #[expect(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        reason = "Eingaben, Ergebnisse, Nachweise und Auswahlen in einem Durchgang; m, p, t wie im Kern"
    )]
    pub fn teilform(&self, anfrage: &TeilformAnfrage) -> Result<Teilform, EbenenFehler> {
        let datei =
            self.dateien
                .get(&anfrage.datei)
                .ok_or_else(|| EbenenFehler::UnbekannteDatei {
                    datei: anfrage.datei.clone(),
                })?;
        let geladen = datei
            .geladen
            .as_ref()
            .ok_or_else(|| EbenenFehler::KeinGuterStand {
                datei: anfrage.datei.clone(),
            })?;
        let m = geladen.modell();
        let struktur = geladen.struktur();
        let text = datei.text().map(AsRef::as_ref).unwrap_or_default();
        let modell = anfrage.datei.modell();
        let t = teil_zum_pfad(m, &anfrage.teil).ok_or_else(|| EbenenFehler::UnbekanntesTeil {
            teil: anfrage.teil.clone(),
        })?;
        let knoten = m.teil(t).ok_or_else(|| EbenenFehler::UnbekanntesTeil {
            teil: anfrage.teil.clone(),
        })?;
        let vorne = format!("{}{}", anfrage.teil, protokoll::PFAD_TRENNER);
        let baustein = knoten.baustein().to_owned();
        let geschwister: Vec<TeilId> = m
            .teile()
            .iter()
            .filter(|(id, k)| *id != t && k.baustein() == baustein && k.eltern() == knoten.eltern())
            .map(|(id, _)| id)
            .collect();
        let geschwister_namen: Vec<String> = geschwister
            .iter()
            .map(|&g| teil_pfad(m, g).to_string())
            .collect();

        // Punkte und der gewählte.
        let punkte: Vec<PunktName> = m
            .punkte()
            .iter()
            .map(|p| PunktName::neu(p.name()))
            .collect();
        let nr = match &anfrage.punkt {
            Some(n) => punkte.iter().position(|p| p == n),
            None => (!punkte.is_empty()).then_some(0),
        };
        let p = nr.and_then(|i| m.punkte().get(i));
        let (_, zellen, _) = crate::gitter::zellen_der_punkte(m, struktur, text);
        let zelle = |g: wirknetz_kern::GroesseId| {
            nr.and_then(|i| zellen.get(&g).and_then(|z| z.get(i)).cloned().flatten())
        };
        // Innere Namen, die ein Geschwister im Punkt als Eingang bekommt.
        let bei_geschwistern: Vec<String> = geschwister
            .iter()
            .filter_map(|&g| m.teil(g))
            .flat_map(|k| k.groessen().iter().copied())
            .filter(|&g| zelle(g).is_some_and(|z| !z.folge))
            .filter_map(|g| {
                let name = groesse_info(m, g)?.name.to_string();
                let (_, i) = name.rsplit_once(protokoll::PFAD_TRENNER)?;
                Some(i.to_owned())
            })
            .collect();

        let mut eingaben = Vec::new();
        let mut ergebnisse = Vec::new();
        for &g in knoten.groessen() {
            if m.feldrolle(g).is_some() {
                continue;
            }
            let Some(info) = groesse_info(m, g) else {
                continue;
            };
            let Some(i) = innen(info.name.als_str(), &vorne).map(str::to_owned) else {
                continue;
            };
            let z = zelle(g);
            let eingabe = info.art != Art::Folgt
                || z.as_ref().is_some_and(|z| !z.folge)
                || bei_geschwistern.contains(&i);
            let feld = Teilfeld {
                info,
                innen: i,
                text: z.as_ref().map(|z| z.text.clone()),
                wert: None,
                folge: z.as_ref().is_some_and(|z| z.folge),
            };
            if eingabe {
                eingaben.push(feld);
            } else {
                ergebnisse.push(feld);
            }
        }

        // Rechnen: Eingänge des Punkts bekannt, die Größen des Teils ohne Eingang gesucht.
        let bloecke = nachweise_im_teil(m, t);
        let mut nachweise: Vec<Teilnachweis> = bloecke
            .iter()
            .map(|b| {
                let voll = b.name.name().to_string();
                Teilnachweis {
                    innen: voll.strip_prefix(&vorne).unwrap_or(&voll).to_owned(),
                    voll,
                    formel: b.formel.clone(),
                    zustand: None,
                    auslastung: None,
                }
            })
            .collect();
        let mut hinweis = None;
        match p {
            Some(p) => {
                let gesucht: Vec<GroesseName> = eingaben
                    .iter()
                    .chain(&ergebnisse)
                    .filter(|f| f.text.is_none() || f.folge)
                    .map(|f| f.info.name.clone())
                    .collect();
                let frage = frage_am_punkt(
                    &modell,
                    m,
                    struktur,
                    p,
                    &gesucht,
                    nachweise
                        .iter()
                        .map(|n| protokoll::BlockName::neu(&n.voll))
                        .collect(),
                );
                match self.frage(&frage) {
                    Ok(antwort) => {
                        let werte: HashMap<&str, f64> = antwort
                            .mit_zahl()
                            .map(|e| (e.gesucht.als_str(), e.wert))
                            .collect();
                        for f in eingaben.iter_mut().chain(ergebnisse.iter_mut()) {
                            f.wert = werte.get(f.info.name.als_str()).copied();
                        }
                        for n in &antwort.nachweise {
                            let Some(t) = nachweise
                                .iter_mut()
                                .find(|t| t.voll == n.block.name().als_str())
                            else {
                                continue;
                            };
                            if let protokoll::NachweisStand::Bewertet(b) = &n.stand {
                                t.zustand = Some(b.zustand());
                                if let protokoll::Bewertung::Auslastung(r) = b {
                                    t.auslastung = Some(r.auslastung);
                                }
                            }
                        }
                        if ergebnisse
                            .iter()
                            .all(|f| f.wert.is_none() && f.text.is_none())
                            && !ergebnisse.is_empty()
                        {
                            hinweis = Some(
                                t!(
                                    "Der Punkt legt dieses Teil noch nicht fest: Es fehlen Werte unter den Eingaben.",
                                    "The point does not fix this part yet: values are missing among the inputs."
                                )
                                .to_owned(),
                            );
                        }
                    }
                    Err(_) => {
                        hinweis = Some(
                            t!(
                                "Der Punkt legt dieses Teil noch nicht fest: Es fehlen Werte unter den Eingaben.",
                                "The point does not fix this part yet: values are missing among the inputs."
                            )
                            .to_owned(),
                        );
                    }
                }
            }
            None => {
                hinweis = Some(
                    t!(
                        "Die Datei hat noch keinen Punkt. Ein Wert hier legt den ersten an.",
                        "The file has no point yet. A value here creates the first one."
                    )
                    .to_owned(),
                );
            }
        }
        // Ein Nachweis ohne Bewertung steht hinten.
        nachweise.sort_by_key(|n| n.auslastung.is_none() && n.zustand.is_none());

        let auswahlen = m
            .auswahlen()
            .iter()
            .filter_map(|(id, _)| {
                let auswahl = auswahl_info(m, id)?;
                let i = innen(auswahl.name.als_str(), &vorne)?.to_owned();
                if i.contains(protokoll::PFAD_TRENNER) {
                    return None;
                }
                let gewaehlt = p.and_then(|p| {
                    p.wahlen()
                        .iter()
                        .find(|(a, _)| *a == id)
                        .and_then(|(_, z)| auswahl.zeilen.eintraege().get(*z))
                        .map(ToString::to_string)
                });
                Some(Teilauswahl {
                    auswahl,
                    innen: i,
                    gewaehlt,
                })
            })
            .collect();
        Ok(Teilform {
            rechenstand: self.rechenstand(&modell),
            teil: anfrage.teil.clone(),
            baustein,
            punkt: nr.and_then(|i| punkte.get(i).cloned()),
            punkte,
            eingaben,
            ergebnisse,
            nachweise,
            auswahlen,
            geschwister: geschwister_namen,
            bearbeitbar: true,
            hinweis,
        })
    }
}
