//! Der Verlauf in Worten: Sätze zu Tragweite, Übergängen, Fallwechseln und Enden (als
//! Tooltips an den Marken und als Hinweise im JSON-Export). Rein, ohne Ansicht.

use protokoll::{
    Abstand, AmRand, Fallwechsel, FrageFehler, GroesseName, Kreuzung, Nachweiswert, Rand, Richtung,
    Stelle, Tragweitengrenze, VerlaufAntwort, VerlaufEnde,
};

use super::szene::{mass_von, sprung, ueber_menge};
use crate::diagramm::Mass;
use crate::format::{self, knapp, kurz};

/// Bereich und Einheit der Größe des Verlaufs, Einheit der gesuchten Größe.
pub fn einheiten<'v>(
    v: &'v VerlaufAntwort,
    gesucht: &GroesseName,
) -> (Option<protokoll::Grenzen>, &'v str, &'v str) {
    let x = v.verzeichnis.groesse(&v.ueber);
    (
        x.and_then(|g| g.bereich),
        x.map_or("", |g| g.einheit.as_str()),
        v.verzeichnis
            .groesse(gesucht)
            .map_or("", |g| g.einheit.as_str()),
    )
}

/// Seitenname für Sätze.
fn seite(oben: bool) -> &'static str {
    if oben {
        t!("Nach oben", "Upwards")
    } else {
        t!("Nach unten", "Downwards")
    }
}

/// Stelle auf der Achse in Worten: „Faktor 1,197“ oder „`x_min` = -0,2567“ (vier Stellen).
pub fn stelle_text(v: &VerlaufAntwort, s: Stelle) -> String {
    match s {
        Stelle::Faktor(f) => t!(
            format!("Faktor {}", format::faktor(f)),
            format!("factor {}", format::faktor(f))
        ),
        Stelle::Wert(x) => format!("{} = {}", v.ueber, format::faktor(x)),
    }
}

/// Ende einer Seite in Worten; `None`, wenn alle Punkte gelöst sind. `AstEndet` und
/// `NichtLoesbar` sind verschieden benannt: Der Ast hört auf, oder der Löser scheitert.
#[expect(clippy::too_many_lines, reason = "jeder Text steht zweisprachig da")]
pub fn ende_text(v: &VerlaufAntwort, ende: &VerlaufEnde, oben: bool) -> Option<String> {
    let s = seite(oben);
    match ende {
        VerlaufEnde::Vollstaendig => None,
        VerlaufEnde::BereichVonX => Some(t!(
            format!("{s} endet der Verlauf am Bereich von {}.", v.ueber),
            format!("{s} the plot ends at the range of {}.", v.ueber)
        )),
        VerlaufEnde::NichtLoesbar {
            erreicht,
            fehler:
                FrageFehler::AusserhalbKennlinie {
                    block,
                    groesse,
                    bereich,
                    ..
                },
            ..
        } => Some(t!(
            format!(
                "{s} endet der Verlauf bei {} am Rand der Kennlinie {block}: sie reicht für {groesse} von {} bis {}.",
                stelle_text(v, *erreicht),
                format::faktor(bereich.unten),
                format::faktor(bereich.oben)
            ),
            format!(
                "{s} the plot ends at {} at the edge of the curve {block}: it covers {groesse} from {} to {}.",
                stelle_text(v, *erreicht),
                format::faktor(bereich.unten),
                format::faktor(bereich.oben)
            )
        )),
        VerlaufEnde::NichtLoesbar {
            erreicht,
            fehler: FrageFehler::KeinFall {
                block, ohne_sonst, ..
            },
            ..
        } => Some(t!(
            format!(
                "{s} endet der Verlauf bei {}: dahinter trifft in {block} kein Fall zu{}.",
                stelle_text(v, *erreicht),
                if *ohne_sonst {
                    t!(
                        "; der Block hat keinen Fall „else“",
                        "; the block has no “else” case"
                    )
                } else {
                    ""
                }
            ),
            format!(
                "{s} the plot ends at {}: beyond it no case of {block} holds{}.",
                stelle_text(v, *erreicht),
                if *ohne_sonst {
                    t!(
                        "; der Block hat keinen Fall „else“",
                        "; the block has no “else” case"
                    )
                } else {
                    ""
                }
            )
        )),
        VerlaufEnde::NichtLoesbar {
            stelle,
            erreicht,
            am_rand,
            fehler,
        } => {
            let grund = randgrund(v, am_rand).map_or_else(String::new, |g| {
                t!(format!(", weil {g}"), format!(", because {g}"))
            });
            Some(t!(
                format!(
                    "{s} gelöst bis {}; der Punkt bei {} ist nicht lösbar{grund}: {fehler}",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                ),
                format!(
                    "{s} solved up to {}; the point at {} is not solvable{grund}: {fehler}",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                )
            ))
        }
        VerlaufEnde::AstEndet {
            stelle,
            erreicht,
            am_rand,
        } => {
            let grund = randgrund(v, am_rand).map_or_else(String::new, |g| {
                t!(format!(", weil {g}"), format!(", because {g}"))
            });
            Some(t!(
                format!(
                    "{s} endet der Lösungsast bei {}, vor {}{grund}; der Verlauf springt nicht auf einen anderen Ast.",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                ),
                format!(
                    "{s} the solution branch ends at {}, before {}{grund}; the plot does not jump to another branch.",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                )
            ))
        }
    }
}

/// `true`, wenn `r` eine positive Größe (Bereich ab null) an ihrem unteren Rand ist: Dahinter
/// würde sie null oder negativ.
fn ab_null(v: &VerlaufAntwort, r: &AmRand) -> bool {
    r.rand == Rand::Unten
        && v.verzeichnis
            .groesse(&r.groesse)
            .and_then(|g| g.bereich)
            .is_some_and(|b| b.unten == Some(0.0))
}

/// "y den unteren Rand seines Bereichs erreicht", mehrere mit "und"; `None` ohne Größe am Rand.
/// Eine positive Größe (`0..`) heißt beim Namen: Sie würde null oder negativ.
fn randgrund(v: &VerlaufAntwort, am_rand: &[AmRand]) -> Option<String> {
    let teile: Vec<String> = am_rand
        .iter()
        .map(|r| {
            if ab_null(v, r) {
                return t!(
                    format!(
                        "{} null oder negativ würde, sein Bereich 0.. aber nur positive Werte zulässt (ohne Bereich darf es das Vorzeichen wechseln)",
                        r.groesse
                    ),
                    format!(
                        "{} would become zero or negative, but its range 0.. allows only positive values (without a range it may change sign)",
                        r.groesse
                    )
                );
            }
            let welcher = match r.rand {
                Rand::Unten => t!("unteren", "lower"),
                Rand::Oben => t!("oberen", "upper"),
            };
            t!(
                format!("{} den {welcher} Rand seines Bereichs erreicht", r.groesse),
                format!("{} reaches the {welcher} edge of its range", r.groesse)
            )
        })
        .collect();
    (!teile.is_empty()).then(|| teile.join(t!(" und ", " and ")))
}

/// Kurzer Grund, warum eine Seite vor dem Rand des Bilds endet, für die leere Fläche im
/// Bild; `None`, wenn die Seite nicht vorzeitig endet (vollständig oder am Bereich von x).
#[must_use]
pub fn ende_kurz(v: &VerlaufAntwort, ende: &VerlaufEnde) -> Option<String> {
    let am_rand = match ende {
        VerlaufEnde::Vollstaendig | VerlaufEnde::BereichVonX => return None,
        VerlaufEnde::NichtLoesbar { am_rand, .. } | VerlaufEnde::AstEndet { am_rand, .. } => {
            am_rand
        }
    };
    let Some(r) = am_rand.first() else {
        return ende_marke(ende)
            .map(|m| t!(format!("Keine Lösung: {m}"), format!("No solution: {m}")));
    };
    let mehr = if am_rand.len() > 1 { " …" } else { "" };
    Some(if ab_null(v, r) {
        t!(
            format!("Keine Lösung: {} würde ≤ 0 (Bereich 0..){mehr}", r.groesse),
            format!("No solution: {} would be ≤ 0 (range 0..){mehr}", r.groesse)
        )
    } else {
        let welcher = match r.rand {
            Rand::Unten => t!("unteren", "lower"),
            Rand::Oben => t!("oberen", "upper"),
        };
        t!(
            format!(
                "Keine Lösung: {} am {welcher} Rand des Bereichs{mehr}",
                r.groesse
            ),
            format!(
                "No solution: {} at the {welcher} edge of its range{mehr}",
                r.groesse
            )
        )
    })
}

/// Kurzbeschriftung des Endes im Bild.
pub fn ende_marke(ende: &VerlaufEnde) -> Option<&'static str> {
    match ende {
        VerlaufEnde::Vollstaendig => None,
        VerlaufEnde::BereichVonX => Some(t!("Bereich", "range")),
        VerlaufEnde::NichtLoesbar {
            fehler: FrageFehler::AusserhalbKennlinie { .. },
            ..
        } => Some(t!("Rand der Kennlinie", "edge of the curve")),
        VerlaufEnde::NichtLoesbar {
            fehler: FrageFehler::KeinFall { .. },
            ..
        } => Some(t!("kein Fall", "no case")),
        VerlaufEnde::NichtLoesbar { .. } => Some(t!("nicht lösbar", "not solvable")),
        VerlaufEnde::AstEndet { .. } => Some(t!("Ast endet", "branch ends")),
    }
}

/// Maß eines Nachweises im Verlauf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grenzmass {
    Auslastung,
    Abstand,
}

impl Grenzmass {
    /// Die Grenze in Worten.
    pub fn grenze(self) -> &'static str {
        match self {
            Self::Auslastung => t!("Auslastung 1", "utilisation 1"),
            Self::Abstand => t!("Abstand null", "margin zero"),
        }
    }
}

/// Maß des j-ten Nachweises, nach seinem Wert am Ort.
pub fn grenzmass(v: &VerlaufAntwort, j: usize) -> Grenzmass {
    match v.punkte.get(v.ort).and_then(|p| p.nachweise.get(j)) {
        Some(Nachweiswert::Abstand(_)) => Grenzmass::Abstand,
        Some(Nachweiswert::Auslastung(_) | Nachweiswert::NichtBewertbar) | None => {
            Grenzmass::Auslastung
        }
    }
}

pub fn saetze(v: &VerlaufAntwort, k: usize) -> Vec<String> {
    let mut saetze: Vec<String> = Vec::new();
    if let Some(t) = v
        .tragweiten
        .iter()
        .find(|t| v.gesucht.get(k) == Some(&t.gesucht))
    {
        let gesucht = &t.gesucht;
        let satz = if t.einfluss.richtung == Richtung::KeinEinfluss {
            t!(
                format!("{} wirkt in diesem Verlauf nicht auf {gesucht}.", v.ueber),
                format!("{} does not act on {gesucht} in this plot.", v.ueber)
            )
        } else {
            let bereich = match (t.unten, t.oben) {
                (Tragweitengrenze::BisRandDesVerlaufs, Tragweitengrenze::BisRandDesVerlaufs) => {
                    t!("im ganzen Verlauf", "over the whole plot").to_owned()
                }
                (Tragweitengrenze::Bei(u), Tragweitengrenze::BisRandDesVerlaufs) => {
                    t!(
                        format!("von {} bis zum Rand des Verlaufs", stelle_text(v, u)),
                        format!("from {} to the edge of the plot", stelle_text(v, u))
                    )
                }
                (Tragweitengrenze::BisRandDesVerlaufs, Tragweitengrenze::Bei(o)) => {
                    t!(
                        format!("vom Rand des Verlaufs bis {}", stelle_text(v, o)),
                        format!("from the edge of the plot to {}", stelle_text(v, o))
                    )
                }
                (Tragweitengrenze::Bei(u), Tragweitengrenze::Bei(o)) => {
                    t!(
                        format!("von {} bis {}", stelle_text(v, u), stelle_text(v, o)),
                        format!("from {} to {}", stelle_text(v, u), stelle_text(v, o))
                    )
                }
            };
            let wie_weit = match mass_von(&v.verzeichnis, gesucht) {
                Mass::Log => t!("höchstens 5 %", "at most 5 %"),
                Mass::Linear => t!(
                    "höchstens 5 % der Spanne der Kurve",
                    "at most 5 % of the curve's span"
                ),
            };
            let (bereich_x, einheit_x, einheit_z) = einheiten(v, gesucht);
            match t.einfluss.form {
                protokoll::Wirkform::Exponent => t!(
                    format!(
                        "Die Kurzform mit Exponent {} weicht {bereich} {wie_weit} vom Verlauf ab.",
                        kurz(t.einfluss.wert)
                    ),
                    format!(
                        "The short form with exponent {} deviates {bereich} {wie_weit} from the plot.",
                        kurz(t.einfluss.wert)
                    )
                ),
                f => t!(
                    format!(
                        "Die Gerade mit {}{} weicht {bereich} {wie_weit} vom Verlauf ab.",
                        kurz(t.einfluss.wert * format::mass_faktor(f, bereich_x)),
                        format::mass_zusatz(f, bereich_x, einheit_x, einheit_z)
                    ),
                    format!(
                        "The straight line with {}{} deviates {bereich} {wie_weit} from the plot.",
                        kurz(t.einfluss.wert * format::mass_faktor(f, bereich_x)),
                        format::mass_zusatz(f, bereich_x, einheit_x, einheit_z)
                    )
                ),
            }
        };
        saetze.push(satz);
    }
    saetze.extend(uebergang_saetze(v));
    let nummern = v.fallwechsel.len() > VIELE_WECHSEL;
    saetze.extend(v.fallwechsel.iter().enumerate().map(|(i, w)| {
        let text = wechsel_text(v, w, k);
        if nummern {
            format!("({}) {text}", i + 1)
        } else {
            text
        }
    }));
    saetze.extend(ende_text(v, &v.ende_unten, false));
    saetze.extend(ende_text(v, &v.ende_oben, true));
    saetze
}

/// Je Nachweis ein Satz zu seinem Übergang im Verlauf.
pub fn uebergang_saetze(v: &VerlaufAntwort) -> Vec<String> {
    let mut saetze = Vec::new();
    let menge = ueber_menge(v);
    for (j, u) in v.uebergaenge.iter().enumerate() {
        let mut kreuzungen = Vec::new();
        let mut kippt = Vec::new();
        for k in [u.unten, u.oben] {
            if let Kreuzung::Zwischen { innen, aussen } = k {
                let x0 = v.punkte.get(v.ort).map_or(1.0, |p| p.x);
                kippt.push(kippt_zwischen(innen.x(x0), aussen.x(x0)));
            }
            if let Kreuzung::Bei(s) = k {
                kreuzungen.push(match s {
                    Stelle::Faktor(f) => {
                        let x = x_bei(v, f).map_or_else(String::new, |x| {
                            format!(" ({} = {})", v.ueber, format::faktor(x))
                        });
                        format!("{}{x}", stelle_text(v, s))
                    }
                    Stelle::Wert(_) => stelle_text(v, s),
                });
            }
        }
        if !kreuzungen.is_empty() {
            kippt.insert(
                0,
                t!(
                    format!(
                        "{} bei {}",
                        grenzmass(v, j).grenze(),
                        kreuzungen.join(t!(" und ", " and "))
                    ),
                    format!(
                        "{} at {}",
                        grenzmass(v, j).grenze(),
                        kreuzungen.join(t!(" und ", " and "))
                    )
                ),
            );
        }
        let wahr = if kippt.is_empty() {
            t!("im Verlauf kein Übergang", "no transition in the plot").to_owned()
        } else {
            kippt.join("; ")
        };
        // Über einer Menge ist die erste Näherung stetig gerechnet: als Wert der Größe.
        let x0 = v.punkte.get(v.ort).map(|p| p.x);
        let erste = match (u.erste_ordnung, x0) {
            (Some(Abstand::Faktor(f)), Some(x0)) if menge => t!(
                format!(
                    "; stetig gerechnet bei {} ≈ {}",
                    v.ueber,
                    format::kurz(x0 * f)
                ),
                format!(
                    "; computed continuously at {} ≈ {}",
                    v.ueber,
                    format::kurz(x0 * f)
                )
            ),
            (Some(Abstand::Wert(x)), _) if menge => {
                t!(
                    format!("; stetig gerechnet bei {} ≈ {}", v.ueber, format::kurz(x)),
                    format!(
                        "; computed continuously at {} ≈ {}",
                        v.ueber,
                        format::kurz(x)
                    )
                )
            }
            (Some(_), _) if menge => String::new(),
            _ => match u.erste_ordnung {
                Some(Abstand::Faktor(f)) => t!(
                    format!("; erste Näherung {}", format::faktor(f)),
                    format!("; first approximation {}", format::faktor(f))
                ),
                Some(Abstand::Wert(x)) => {
                    t!(
                        format!("; erste Näherung {} = {}", v.ueber, format::faktor(x)),
                        format!("; first approximation {} = {}", v.ueber, format::faktor(x))
                    )
                }
                Some(Abstand::Fern) => {
                    t!("; erste Näherung: fern", "; first approximation: far").to_owned()
                }
                Some(Abstand::KeinEinfluss) => t!(
                    "; erste Näherung: kein Einfluss",
                    "; first approximation: no influence"
                )
                .to_owned(),
                None => String::new(),
            },
        };
        saetze.push(format!("{}: {wahr}{erste}.", u.block));
    }
    saetze
}

/// Ab so vielen Fallwechseln tragen ihre Linien nur Nummern; die Sätze unter dem Bild
/// nennen sie mit derselben Nummer.
const VIELE_WECHSEL: usize = 4;

/// Beschriftung der Linie eines Fallwechsels: kurz, damit sie an ihrer Linie Platz hat.
pub fn wechsel_marke(v: &VerlaufAntwort, i: usize, w: &Fallwechsel) -> String {
    if v.fallwechsel.len() > VIELE_WECHSEL {
        format!("({})", i + 1)
    } else if v.fallbloecke.len() > 1 {
        format!("{}: {} → {}", w.block, w.von, w.nach)
    } else {
        format!("{} → {}", w.von, w.nach)
    }
}

/// Ein Fallwechsel in Worten, mit den Werten davor und danach, wenn die Gesuchte springt.
fn wechsel_text(v: &VerlaufAntwort, wechsel: &Fallwechsel, k: usize) -> String {
    let stelle = match wechsel.stelle {
        Stelle::Faktor(faktor) => {
            let wert = x_bei(v, faktor).map_or_else(String::new, |x| {
                format!(" ({} = {})", v.ueber, format::faktor(x))
            });
            format!("{}{wert}", stelle_text(v, wechsel.stelle))
        }
        Stelle::Wert(_) => stelle_text(v, wechsel.stelle),
    };
    let springt = match (sprung(v, wechsel, k), v.gesucht.get(k)) {
        (Some((davor, danach)), Some(name)) => t!(
            format!(
                "; {name} springt von {} auf {}",
                format::faktor(davor),
                format::faktor(danach)
            ),
            format!(
                "; {name} jumps from {} to {}",
                format::faktor(davor),
                format::faktor(danach)
            )
        ),
        _ => String::new(),
    };
    t!(
        format!(
            "{}: Fallwechsel bei {stelle} von „{}“ zu „{}“{springt}.",
            wechsel.block, wechsel.von, wechsel.nach
        ),
        format!(
            "{}: case change at {stelle} from “{}” to “{}”{springt}.",
            wechsel.block, wechsel.von, wechsel.nach
        )
    )
}

/// Der Wert von x bei einem Faktor um den Ort.
pub fn x_bei(v: &VerlaufAntwort, faktor: f64) -> Option<f64> {
    v.punkte.get(v.ort).map(|o| o.x * faktor)
}

/// Satz zu einem Übergang zwischen zwei erlaubten Werten, der kleinere zuerst.
pub fn kippt_zwischen(a: f64, b: f64) -> String {
    t!(
        format!("kippt zwischen {} und {}", knapp(a.min(b)), knapp(a.max(b))),
        format!("tips between {} and {}", knapp(a.min(b)), knapp(a.max(b)))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saetze_nennen_das_ende() {
        let v = super::super::szene::tests::beispiel();
        let s = saetze(&v, 0);
        assert!(s.iter().any(|t| t.contains('x')), "{s:?}");
    }
}
