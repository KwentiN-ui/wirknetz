//! Befehle zu Platz und Drehung von Knoten im Bild: `PlatzSetzen`, `Drehen`, `Spiegeln`,
//! `PlatzFreigeben`, `PlatzFesthalten`. Sie schreiben nur den Anhang der Zeile des Elements
//! (`@ x, y {rotate: …; mirror: …}`) über die Schreibwege des Kerns; jeder Befehl ist ein
//! Zug und ändert nur die Zeilen der genannten Elemente.

use std::collections::BTreeMap;

use protokoll::{
    DateiPfad, Drehung, EbenenAnfrage, Ebeneninhalt, Ebenenknoten, Ebenenwahl, Platzauswahl,
};
use wirknetz_kern::metadaten::Platz as Bildplatz;
use wirknetz_kern::quelltext::{Platz, Quelltext};

use super::{Abgewiesen, abgelehnt, aus_kern, element, platz as finde_platz};
use crate::bestand::{Bestand, Quelle};
use crate::ebene::adresswert;

/// Ein Knoten der Ebene, wie das Bild ihn gerade zeigt.
struct Knoten {
    wahl: String,
    kasten_mitte: (f64, f64),
    drehung: Drehung,
    platz_fest: bool,
}

/// Die Knoten der Ebene für die Texte `texte`, so wie das Bild sie zeigt (mit den Plätzen,
/// die die Automatik wählt).
fn knoten_der_ebene(
    texte: &BTreeMap<&DateiPfad, &str>,
    datei: &DateiPfad,
    ebene: &Ebenenwahl,
) -> Result<Vec<Knoten>, Abgewiesen> {
    let bestand = Bestand::aus_dateien(
        texte
            .iter()
            .map(|(p, t)| ((*p).clone(), Quelle::Text((*t).to_owned()))),
    );
    let bild = bestand
        .ebene_ganz(&EbenenAnfrage {
            datei: datei.clone(),
            ebene: ebene.clone(),
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .map_err(|f| abgelehnt(f.to_string()))?;
    let Ebeneninhalt::Lage(lage) = bild.inhalt else {
        return Err(abgelehnt(t!(
            "Das Bild ist zu groß für Plätze",
            "The picture is too large for places"
        )));
    };
    Ok(lage
        .knoten
        .iter()
        .map(|k: &Ebenenknoten| Knoten {
            wahl: adresswert(&k.element),
            kasten_mitte: (
                k.kasten.x + k.kasten.breite / 2.0,
                k.kasten.y + k.kasten.hoehe / 2.0,
            ),
            drehung: k.drehung,
            platz_fest: k.platz_fest,
        })
        .collect())
}

/// Der Platz im Quelltext des Elements `wahl`.
fn platz_von(q: &Quelltext, wahl: &str, ebene: Option<&str>) -> Result<Platz, Abgewiesen> {
    let (art, name) =
        element(wahl).ok_or_else(|| abgelehnt(t!("Unbekanntes Element", "Unknown element")))?;
    finde_platz(q, art, name, ebene).ok_or_else(|| {
        abgelehnt(t!(
            format!("„{name}“ steht nicht auf dieser Ebene"),
            format!("“{name}” is not on this level")
        ))
    })
}

/// Rundet auf das 10er-Raster des Texts.
fn raster(x: f64, y: f64) -> Bildplatz {
    #[expect(clippy::cast_possible_truncation, reason = "Bildmaße sind klein")]
    let (x, y) = (x.round() as i64, y.round() as i64);
    Bildplatz { x, y }.gerastert()
}

/// Schreibt `rotate` und `mirror` für die Drehung `d`: Was dem Ausgangszustand entspricht,
/// fehlt im Text.
fn schreibe_drehung(q: &mut Quelltext, platz: Platz, d: Drehung) -> Result<(), Abgewiesen> {
    if d.viertel.is_multiple_of(4) {
        q.entferne_schluessel(platz, "rotate")
    } else {
        q.setze_schluessel(
            platz,
            "rotate",
            &(u32::from(d.viertel % 4) * 90).to_string(),
        )
    }
    .map_err(|f| aus_kern(&f))?;
    if d.gespiegelt {
        q.setze_schluessel(platz, "mirror", "yes")
    } else {
        q.entferne_schluessel(platz, "mirror")
    }
    .map_err(|f| aus_kern(&f))
}

/// Führt einen der Platzbefehle am Quelltext `q` aus. Gibt den Namen des ersten Elements
/// zurück, das danach gewählt sein soll.
pub(super) fn fuehre_aus(
    q: &mut Quelltext,
    texte: &BTreeMap<&DateiPfad, &str>,
    datei: &DateiPfad,
    ebene: &Ebenenwahl,
    befehl: &protokoll::Befehl,
) -> Result<Option<String>, Abgewiesen> {
    use protokoll::Befehl;
    let ebene_name: Option<&str> = match ebene {
        Ebenenwahl::Oberste => None,
        Ebenenwahl::Baustein(b) => Some(b.als_str()),
    };
    match befehl {
        Befehl::PlatzSetzen(liste) => {
            let mut zeilen = Vec::with_capacity(liste.len());
            for (wahl, x, y) in liste {
                zeilen.push((
                    platz_von(q, wahl, ebene_name)?,
                    raster(f64::from(*x), f64::from(*y)),
                ));
            }
            q.setze_bildplaetze(&zeilen).map_err(|f| aus_kern(&f))?;
            Ok(liste.first().map(|(w, ..)| w.clone()))
        }
        Befehl::Drehen(liste) | Befehl::Spiegeln(liste) => {
            let spiegeln = matches!(befehl, Befehl::Spiegeln(_));
            let knoten = knoten_der_ebene(texte, datei, ebene)?;
            for wahl in liste {
                let platz = platz_von(q, wahl, ebene_name)?;
                let jetzt = knoten
                    .iter()
                    .find(|k| &k.wahl == wahl)
                    .map_or_else(Drehung::default, |k| k.drehung);
                let neu = if spiegeln {
                    Drehung::neu(jetzt.viertel, !jetzt.gespiegelt)
                } else {
                    Drehung::neu(jetzt.viertel + 1, jetzt.gespiegelt)
                };
                schreibe_drehung(q, platz, neu)?;
            }
            Ok(liste.first().cloned())
        }
        Befehl::PlatzFreigeben(auswahl) => match auswahl {
            Platzauswahl::GanzeEbene => {
                q.entferne_bildplaetze(ebene_name)
                    .map_err(|f| aus_kern(&f))?;
                Ok(None)
            }
            Platzauswahl::Elemente(liste) => {
                for wahl in liste {
                    let platz = platz_von(q, wahl, ebene_name)?;
                    q.entferne_bildplatz(platz).map_err(|f| aus_kern(&f))?;
                    for schluessel in ["rotate", "mirror"] {
                        q.entferne_schluessel(platz, schluessel)
                            .map_err(|f| aus_kern(&f))?;
                    }
                }
                Ok(liste.first().cloned())
            }
        },
        Befehl::PlatzFesthalten(auswahl) => {
            let knoten = knoten_der_ebene(texte, datei, ebene)?;
            let gewaehlt = |wahl: &str| match auswahl {
                Platzauswahl::GanzeEbene => true,
                Platzauswahl::Elemente(l) => l.iter().any(|w| w == wahl),
            };
            let mut plaetze = Vec::new();
            let mut drehungen = Vec::new();
            for k in knoten.iter().filter(|k| !k.platz_fest && gewaehlt(&k.wahl)) {
                let Ok(platz) = platz_von(q, &k.wahl, ebene_name) else {
                    continue;
                };
                plaetze.push((platz, raster(k.kasten_mitte.0, k.kasten_mitte.1)));
                if !k.drehung.ist_keine() {
                    drehungen.push((platz, k.drehung));
                }
            }
            q.setze_bildplaetze(&plaetze).map_err(|f| aus_kern(&f))?;
            for (platz, d) in drehungen {
                schreibe_drehung(q, platz, d)?;
            }
            Ok(None)
        }
        _ => Err(abgelehnt(t!("Kein Platzbefehl", "Not a place command"))),
    }
}
