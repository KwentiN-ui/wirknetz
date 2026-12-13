//! Die Fälle einer Antwort als reine Werte: welcher Fall aktiv ist, was das Überschreiten
//! einer Grenze bewirkt (endet, Wechsel zu, nur ein Teil), die Sätze dazu, der nächste
//! Fallwechsel über einer bekannten Größe (Marke am Schieber), welche Fallblöcke seit der
//! letzten Antwort wechselten, und die kleine Zeichnung einer Kennlinie.

use protokoll::{
    Abstand, Antwort, Bedingung, Bewertung, Blockkennung, FallName, Fallpruefung, Fallstand,
    GroesseName, KennlinieInfo, NachweisStand, Zustand,
};

use crate::format;

/// Fallblöcke, deren aktiver Fall von `vorher` zu `jetzt` wechselte.
#[must_use]
pub fn gewechselt(vorher: &Antwort, jetzt: &Antwort) -> Vec<Blockkennung> {
    jetzt
        .faelle
        .eintraege()
        .iter()
        .filter(|f| {
            vorher
                .faelle
                .eintraege()
                .iter()
                .any(|v| v.block == f.block && v.aktiv != f.aktiv)
        })
        .map(|f| f.block.clone())
        .collect()
}

/// Was das Überschreiten der Grenze eines geprüften Vergleichs bewirkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folge<'a> {
    /// Der Vergleich gehört zum aktiven Fall: dieser endet.
    Endet(&'a FallName),
    /// Der Vergleich ist der einzige nicht erfüllte eines früheren Falls: dieser wird aktiv.
    Zu(&'a FallName),
    /// Einer von mehreren nicht erfüllten Vergleichen eines früheren Falls: allein wechselt
    /// nichts.
    Teil(&'a FallName),
}

/// Ob ein geprüfter Vergleich zutrifft; `None`, wenn er nicht bewertbar ist.
#[must_use]
pub fn erfuellt(p: &Fallpruefung) -> Option<bool> {
    match &p.stand {
        NachweisStand::Bewertet(b) => Some(b.zustand() == Zustand::Erfuellt),
        NachweisStand::NichtBewertbar { .. } => None,
    }
}

/// Folge jeder Prüfung eines Fallstands.
#[must_use]
pub fn folgen(f: &Fallstand) -> Vec<(&Fallpruefung, Folge<'_>)> {
    let alle = f.pruefungen.eintraege();
    alle.iter()
        .map(|p| {
            let folge = if p.fall == f.aktiv {
                Folge::Endet(&p.fall)
            } else {
                let offen = alle
                    .iter()
                    .filter(|q| q.fall == p.fall && erfuellt(q) != Some(true))
                    .count();
                if offen == 1 {
                    Folge::Zu(&p.fall)
                } else {
                    Folge::Teil(&p.fall)
                }
            };
            (p, folge)
        })
        .collect()
}

/// Satz zu einem Grenzabstand eines Vergleichs; keiner ohne Einfluss oder bei „fern“.
#[must_use]
pub fn wechselsatz(bekannt: &GroesseName, folge: Folge<'_>, abstand: Abstand) -> Option<String> {
    let bei = match abstand {
        Abstand::Faktor(f) => t!(
            format!("bei {bekannt} mal {}", format::faktor(f)),
            format!("at {bekannt} times {}", format::faktor(f))
        ),
        Abstand::Wert(x) => t!(
            format!("bei {bekannt} = {}", format::kurz(x)),
            format!("at {bekannt} = {}", format::kurz(x))
        ),
        Abstand::Fern | Abstand::KeinEinfluss => return None,
    };
    Some(match folge {
        Folge::Endet(fall) => t!(
            format!("„{fall}“ endet {bei} (erste Näherung)"),
            format!("“{fall}” ends {bei} (first approximation)")
        ),
        Folge::Zu(fall) => t!(
            format!("Wechsel zu „{fall}“ {bei} (erste Näherung)"),
            format!("switch to “{fall}” {bei} (first approximation)")
        ),
        Folge::Teil(fall) => t!(
            format!("Vergleich von „{fall}“ trifft zu {bei}; der Fall braucht noch weitere"),
            format!("comparison of “{fall}” holds {bei}; the case needs further ones")
        ),
    })
}

/// Wie nah eine Grenze liegt: `|ln Faktor|` oder der Abstand des Werts; ohne Grenze `None`.
#[must_use]
pub fn naehe(a: Abstand) -> Option<f64> {
    match a {
        Abstand::Faktor(f) if f > 0.0 => Some(f.ln().abs()),
        Abstand::Wert(x) => Some(x.abs()),
        Abstand::Faktor(_) | Abstand::Fern | Abstand::KeinEinfluss => None,
    }
}

/// Der nächste Fallwechsel über eine bekannte Größe: Abstand und ein Satz für den Titel der
/// Marke am Schieber. Ein Vergleich, der allein nichts wechselt, zählt nicht.
#[must_use]
pub fn naechster_wechsel(antwort: &Antwort, groesse: &GroesseName) -> Option<(Abstand, String)> {
    let mut bester: Option<(f64, Abstand, String)> = None;
    for f in antwort.faelle.eintraege() {
        for (p, folge) in folgen(f) {
            if matches!(folge, Folge::Teil(_)) {
                continue;
            }
            let NachweisStand::Bewertet(b) = &p.stand else {
                continue;
            };
            for a in b
                .abstaende()
                .eintraege()
                .iter()
                .filter(|a| &a.bekannt == groesse)
            {
                let Some(mass) = naehe(a.abstand) else {
                    continue;
                };
                let Some(satz) = wechselsatz(groesse, folge, a.abstand) else {
                    continue;
                };
                if bester.as_ref().is_none_or(|(m, ..)| mass < *m) {
                    bester = Some((mass, a.abstand, format!("{}: {satz}", f.block)));
                }
            }
        }
    }
    bester.map(|(_, a, s)| (a, s))
}

/// Wert, an dem der Wechsel liegt, bei `jetzt` als heutigem Wert.
#[must_use]
pub fn wechselstelle(abstand: Abstand, jetzt: f64) -> Option<f64> {
    match abstand {
        Abstand::Faktor(f) => Some(jetzt * f),
        Abstand::Wert(x) => Some(x),
        Abstand::Fern | Abstand::KeinEinfluss => None,
    }
}

/// Grenzabstände je geprüftem Vergleich, die gezeigt werden.
pub const GEZEIGT: usize = 6;

/// Eine Zeile der Tabelle geprüfter Vergleiche.
#[derive(Debug, Clone, PartialEq)]
pub struct Pruefzeile {
    /// Der Fall, zu dem der Vergleich gehört.
    pub fall: String,
    /// Der Vergleich.
    pub vergleich: String,
    /// Stand (Auslastung, Abstand, nicht bewertbar).
    pub stand: String,
    /// Trifft zu?
    pub trifft: Option<bool>,
    /// Die nächsten Grenzen in Worten, höchstens [`GEZEIGT`].
    pub saetze: Vec<String>,
    /// Weitere Grenzen, die nicht gezeigt sind.
    pub weitere: usize,
}

/// Die geprüften Vergleiche eines Fallstands, zuerst die Wahlen.
#[must_use]
pub fn pruefzeilen(f: &Fallstand) -> Vec<Pruefzeile> {
    let wahlen = f.wahlpruefungen.iter().map(|w| Pruefzeile {
        fall: w.fall.to_string(),
        vergleich: t!(
            format!("{} ist {}", w.wahl.auswahl, w.wahl.zeile),
            format!("{} is {}", w.wahl.auswahl, w.wahl.zeile)
        ),
        stand: t!("Wahl", "Pick").to_owned(),
        trifft: Some(w.trifft_zu),
        saetze: Vec::new(),
        weitere: 0,
    });
    let vergleiche = folgen(f).into_iter().map(|(p, folge)| {
        let stand = match &p.stand {
            NachweisStand::Bewertet(Bewertung::Auslastung(r)) => t!(
                format!("Auslastung {}", format::kurz(r.auslastung)),
                format!("utilisation {}", format::kurz(r.auslastung))
            ),
            NachweisStand::Bewertet(Bewertung::Abstand(s)) => t!(
                format!("Abstand {}", format::kurz(s.abstand)),
                format!("margin {}", format::kurz(s.abstand))
            ),
            NachweisStand::NichtBewertbar { text } => text.clone(),
        };
        let mut naechste: Vec<(f64, String)> = match &p.stand {
            NachweisStand::Bewertet(b) => b
                .abstaende()
                .eintraege()
                .iter()
                .filter_map(|a| {
                    Some((
                        naehe(a.abstand)?,
                        wechselsatz(&a.bekannt, folge, a.abstand)?,
                    ))
                })
                .collect(),
            NachweisStand::NichtBewertbar { .. } => Vec::new(),
        };
        naechste.sort_by(|a, b| a.0.total_cmp(&b.0));
        let weitere = naechste.len().saturating_sub(GEZEIGT);
        Pruefzeile {
            fall: p.fall.to_string(),
            vergleich: p.vergleich.to_string(),
            stand,
            trifft: erfuellt(p),
            saetze: naechste.into_iter().take(GEZEIGT).map(|(_, s)| s).collect(),
            weitere,
        }
    });
    wahlen.chain(vergleiche).collect()
}

/// Die Bedingung eines Falls in der Schreibweise der Datei.
#[must_use]
pub fn bedingung_text(b: &Bedingung) -> String {
    match b {
        Bedingung::Sonst => "else".to_owned(),
        Bedingung::Wenn { vergleiche, ist } => format!(
            "if {}",
            ist.iter()
                .map(|w| format!("{} is {}", w.auswahl, w.zeile))
                .chain(vergleiche.iter().map(ToString::to_string))
                .collect::<Vec<_>>()
                .join(" and ")
        ),
    }
}

/// Breite und Höhe der kleinen Zeichnung einer Kennlinie.
pub const SKIZZE_B: f64 = 160.0;
/// Höhe der Zeichnung.
pub const SKIZZE_H: f64 = 40.0;

/// Die Kennlinie als Punkte einer `polyline` in der kleinen Zeichnung und das aktive Segment
/// als Strecke, falls eines.
#[must_use]
pub fn skizze(
    k: &KennlinieInfo,
    segment: Option<(protokoll::Stuetzpunkt, protokoll::Stuetzpunkt)>,
) -> (String, Option<[f64; 4]>) {
    let (x0, x1) = (k.bereich.unten, k.bereich.oben);
    let (y0, y1) = (k.wertebereich.unten, k.wertebereich.oben);
    let sx = |x: f64| {
        if x1 > x0 {
            2.0 + (x - x0) / (x1 - x0) * (SKIZZE_B - 4.0)
        } else {
            SKIZZE_B / 2.0
        }
    };
    let sy = |y: f64| {
        if y1 > y0 {
            SKIZZE_H - 2.0 - (y - y0) / (y1 - y0) * (SKIZZE_H - 4.0)
        } else {
            SKIZZE_H / 2.0
        }
    };
    let punkte = k
        .skizze
        .iter()
        .map(|p| format!("{:.1},{:.1}", sx(p.x), sy(p.y)))
        .collect::<Vec<_>>()
        .join(" ");
    let strecke = segment.map(|(a, b)| [sx(a.x), sy(a.y), sx(b.x), sy(b.y)]);
    (punkte, strecke)
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{Bereich, Stuetzpunkt};

    #[test]
    fn saetze_zum_wechsel() {
        let bw = GroesseName::neu("bw");
        let fall = FallName::neu("upto 100");
        assert_eq!(
            wechselsatz(&bw, Folge::Zu(&fall), Abstand::Faktor(2.3141)).as_deref(),
            Some("Wechsel zu „upto 100“ bei bw mal 2,314 (erste Näherung)")
        );
        assert_eq!(
            wechselsatz(&bw, Folge::Endet(&fall), Abstand::Wert(-0.5)).as_deref(),
            Some("„upto 100“ endet bei bw = -0,5 (erste Näherung)")
        );
        assert_eq!(wechselsatz(&bw, Folge::Zu(&fall), Abstand::Fern), None);
    }

    #[test]
    fn naehe_und_stelle() {
        assert_eq!(naehe(Abstand::Faktor(1.0)), Some(0.0));
        assert_eq!(naehe(Abstand::Faktor(-1.0)), None);
        assert_eq!(naehe(Abstand::Wert(-2.0)), Some(2.0));
        assert_eq!(wechselstelle(Abstand::Faktor(2.0), 3.0), Some(6.0));
        assert_eq!(wechselstelle(Abstand::Wert(5.0), 3.0), Some(5.0));
        assert_eq!(wechselstelle(Abstand::Fern, 3.0), None);
    }

    #[test]
    fn skizze_im_rahmen() {
        let k = KennlinieInfo {
            y: GroesseName::neu("y"),
            x: GroesseName::neu("x"),
            bereich: Bereich {
                unten: 0.0,
                oben: 10.0,
            },
            wertebereich: Bereich {
                unten: 0.0,
                oben: 1.0,
            },
            punkte: 2,
            skizze: vec![
                Stuetzpunkt { x: 0.0, y: 0.0 },
                Stuetzpunkt { x: 10.0, y: 1.0 },
            ],
        };
        let (punkte, strecke) = skizze(
            &k,
            Some((
                Stuetzpunkt { x: 0.0, y: 0.0 },
                Stuetzpunkt { x: 10.0, y: 1.0 },
            )),
        );
        assert_eq!(punkte, "2.0,38.0 158.0,2.0");
        assert_eq!(strecke, Some([2.0, 38.0, 158.0, 2.0]));
    }
}
