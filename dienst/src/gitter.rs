//! Das Gitter der Punkte einer Datei (Scheibe 4, Teil B): Zeilen sind Größen und
//! Auswahlen, Spalten die Punkte. Jede Zelle zeigt den Wert so, wie er im Text steht, und
//! seine Stelle; geändert wird über den Befehl `PunktWerte`.

use std::collections::HashMap;

use protokoll::{
    EbenenFehler, GITTER_ALLE_BIS, GitterAnfrage, Gitterart, Gitterkatalog, Gitterpunkt,
    Gitterzeile, Gitterzelle, PunktName, Punktgitter,
};
use wirknetz_kern::textstelle::{Punkteintrag, Stelle};

use crate::Bestand;
use crate::text::{auswahl_info, groesse_info};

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

/// Gruppe einer Größe oder Auswahl nach ihrem Namen: der Pfad des Teils davor.
fn gruppe(name: &str) -> &str {
    name.rsplit_once(protokoll::PFAD_TRENNER)
        .map_or("", |(g, _)| g)
}

/// Zellen je Größe oder Auswahl, eine je Punkt.
type Zellen<K> = HashMap<K, Vec<Option<Gitterzelle>>>;

/// Die Punkte als Spalten und je Größe und Auswahl die Zellen der Punkte.
fn zellen_der_punkte(
    m: &wirknetz_kern::Modell,
    text: &str,
) -> (
    Vec<Gitterpunkt>,
    Zellen<wirknetz_kern::GroesseId>,
    Zellen<wirknetz_kern::AuswahlId>,
) {
    let n = m.punkte().len();
    let mut werte: HashMap<wirknetz_kern::GroesseId, Vec<Option<Gitterzelle>>> = HashMap::new();
    let mut wahlen: Zellen<wirknetz_kern::AuswahlId> = HashMap::new();
    let mut punkte = Vec::with_capacity(n);
    for (i, p) in m.punkte().iter().enumerate() {
        let paare = m.punktpaare(i);
        punkte.push(Gitterpunkt {
            name: PunktName::neu(p.name()),
            zeile: paare.first().map_or(0, |q| q.paar.zeile),
        });
        for paar in paare {
            let mut zelle = Gitterzelle {
                text: stueck(text, &paar.wert).unwrap_or_default(),
                zeile: paar.wert.zeile,
                spalte: paar.wert.spalte,
                ausserhalb: false,
            };
            match paar.eintrag {
                Punkteintrag::Wert(g) => {
                    let wert = p.wert(g);
                    if zelle.text.is_empty() {
                        zelle.text = wert.map(|w| w.to_string()).unwrap_or_default();
                    }
                    zelle.ausserhalb = wert
                        .zip(m.groesse(g).and_then(wirknetz_kern::Groesse::bereich))
                        .is_some_and(|(w, b)| w < b.untere() || w > b.obere());
                    if let Some(z) = werte.entry(g).or_insert_with(|| vec![None; n]).get_mut(i) {
                        *z = Some(zelle);
                    }
                }
                Punkteintrag::Wahl(a) => {
                    if let Some(z) = wahlen.entry(a).or_insert_with(|| vec![None; n]).get_mut(i) {
                        *z = Some(zelle);
                    }
                }
            }
        }
    }

    (punkte, werte, wahlen)
}

impl Bestand {
    /// Das Gitter der Punkte einer Datei, auf dem letzten fehlerfreien Stand.
    ///
    /// # Errors
    /// Unbekannte Datei oder Datei ohne guten Stand.
    pub fn punktgitter(&self, anfrage: &GitterAnfrage) -> Result<Punktgitter, EbenenFehler> {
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
        let text = datei.text().map(AsRef::as_ref).unwrap_or_default();
        let rechenstand = self.rechenstand(&anfrage.datei.modell());
        let n = m.punkte().len();
        let (punkte, mut werte, mut wahlen) = zellen_der_punkte(m, text);

        let alle = m.groessen().len() + m.auswahlen().len();
        let klein = alle <= GITTER_ALLE_BIS;
        let mut liste: Vec<Gitterzeile> = Vec::new();
        for (id, _) in m.groessen().iter() {
            let zellen = werte.remove(&id);
            if zellen.is_none() && !klein {
                continue;
            }
            let Some(info) = groesse_info(m, id) else {
                continue;
            };
            liste.push(Gitterzeile {
                gruppe: gruppe(info.name.als_str()).to_owned(),
                art: Gitterart::Groesse(info),
                zellen: zellen.unwrap_or_else(|| vec![None; n]),
            });
        }
        for (id, _) in m.auswahlen().iter() {
            let zellen = wahlen.remove(&id);
            if zellen.is_none() && !klein {
                continue;
            }
            let Some(info) = auswahl_info(m, id) else {
                continue;
            };
            liste.push(Gitterzeile {
                gruppe: gruppe(info.name.als_str()).to_owned(),
                art: Gitterart::Auswahl(info),
                zellen: zellen.unwrap_or_else(|| vec![None; n]),
            });
        }
        // Gruppen in der Reihenfolge ihres ersten Auftretens, die oberste Ebene zuerst; in
        // jeder Gruppe bleibt die Reihenfolge des Modells (stabil sortiert).
        let mut reihe: Vec<String> = vec![String::new()];
        for z in &liste {
            if !reihe.contains(&z.gruppe) {
                reihe.push(z.gruppe.clone());
            }
        }
        let rang: HashMap<&str, usize> = reihe
            .iter()
            .enumerate()
            .map(|(i, g)| (g.as_str(), i))
            .collect();
        liste.sort_by_key(|z| rang.get(z.gruppe.as_str()).copied().unwrap_or(0));
        let gezeigt = liste.len();
        let kataloge = m
            .auswahlen()
            .iter()
            .filter_map(|(id, _)| auswahl_info(m, id))
            .filter_map(|auswahl| {
                let spalten = auswahl
                    .katalog
                    .as_ref()?
                    .spalten
                    .iter()
                    .map(|g| m.groesse_id(g.als_str()).and_then(|id| groesse_info(m, id)))
                    .collect();
                Some(Gitterkatalog { auswahl, spalten })
            })
            .collect();
        Ok(Punktgitter {
            rechenstand,
            punkte,
            zeilen: liste,
            weitere: alle.saturating_sub(gezeigt),
            kataloge,
        })
    }
}
