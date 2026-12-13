//! Der Verlauf in Worten und Zahlen: Sätze zu Tragweite, Übergängen, Fallwechseln und
//! Enden, die Zahlentabelle. Rein, ohne Ansicht.

use protokoll::{
    Abstand, AmRand, Fallwechsel, FrageFehler, GroesseName, Kreuzung, Nachweiswert, Rand, Richtung,
    Stelle, Tragweitengrenze, VerlaufAntwort, VerlaufEnde,
};

use super::szene::{mass_von, mass_x, sprung, titel, ueber_menge};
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
            let grund = randgrund(am_rand).map_or_else(String::new, |g| {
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
            let grund = randgrund(am_rand).map_or_else(String::new, |g| {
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

/// "y den unteren Rand seines Bereichs erreicht", mehrere mit "und"; `None` ohne Größe am Rand.
fn randgrund(am_rand: &[AmRand]) -> Option<String> {
    let teile: Vec<String> = am_rand
        .iter()
        .map(|r| {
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

    pub fn name(self) -> &'static str {
        match self {
            Self::Auslastung => t!("Auslastung", "Utilisation"),
            Self::Abstand => t!("Abstand", "Margin"),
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

/// Erklärung unter dem Bild.
pub fn legende(menge: bool) -> &'static str {
    if menge {
        t!(
            "Punkte: die erlaubten Werte von x, dünn gestrichelt verbunden; zwischen ihnen gibt es keine Werte. Großer Punkt: Ort, waagerecht ziehbar, rastet auf die Werte. Rot getönt: ein Nachweis ist verletzt. Senkrecht: ein Nachweis kippt zwischen zwei Werten. Achsen logarithmisch für positive Größen, linear für Größen mit Vorzeichen.",
            "Points: the allowed values of x, joined by thin dashes; there are no values between them. Large point: location, draggable horizontally, snaps to the values. Red tint: a check fails. Vertical: a check tips between two values. Axes logarithmic for positive quantities, linear for signed quantities."
        )
    } else {
        t!(
            "Linie: Verlauf. Gestrichelt: Kurzform mit dem Einfluss am Ort. Punkt: Ort, waagerecht ziehbar. Hinterlegt: Tragweite der Kurzform. Rot getönt: ein Nachweis ist verletzt. Senkrecht: Grenze eines Nachweises (Auslastung 1 oder Abstand null); blau gestrichelt: Fallwechsel, dort gilt eine andere Gleichung, eine Lücke in der Linie ist ein Sprung. Blass: Verlauf vor dem Verstellen einer anderen Größe. Achsen logarithmisch für positive Größen, linear für Größen mit Vorzeichen.",
            "Line: plot. Dashed: short form with the influence at the location. Point: location, draggable horizontally. Shaded: reach of the short form. Red tint: a check fails. Vertical: limit of a check (utilisation 1 or margin zero); blue dashed: case change, a different equation holds there, a gap in the line is a jump. Faint: plot before another quantity was changed. Axes logarithmic for positive quantities, linear for signed quantities."
        )
    }
}

/// Einflüsse der k-ten Gesuchten je Punkt im Maß ihres Satzes, mit Kopf nach der Form am
/// Ort.
pub fn einfluss_spalte(v: &VerlaufAntwort, k: usize, gesucht: &GroesseName) -> (Vec<f64>, String) {
    let (bereich_x, einheit_x, einheit_z) = einheiten(v, gesucht);
    let werte = v
        .punkte
        .iter()
        .filter_map(|p| {
            p.einfluesse
                .get(k)
                .map(|e| e.wert * format::mass_faktor(e.form, bereich_x))
        })
        .collect();
    let form_am_ort = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.einfluesse.get(k))
        .map(|e| e.form);
    let kopf = match form_am_ort {
        Some(protokoll::Wirkform::Exponent) | None => t!(
            format!("Exponent über {}", v.ueber),
            format!("Exponent over {}", v.ueber)
        ),
        Some(f) => t!(
            format!(
                "über {} ({})",
                v.ueber,
                format::mass_zusatz(f, bereich_x, einheit_x, einheit_z).trim()
            ),
            format!(
                "over {} ({})",
                v.ueber,
                format::mass_zusatz(f, bereich_x, einheit_x, einheit_z).trim()
            )
        ),
    };
    (werte, kopf)
}

/// Höchstzahl der Zeilen der Zahlentabelle; die Kurve zeigt alle Punkte.
pub const TABELLE_ZEILEN: usize = 41;

/// Zeilen der Tabelle: jede n-te vom Ort aus, dazu Ort und beide Enden, höchstens
/// [`TABELLE_ZEILEN`]. Gibt n und die Indizes aufsteigend.
pub fn zeilen_auswahl(anzahl: usize, ort: usize) -> (usize, Vec<usize>) {
    if anzahl <= TABELLE_ZEILEN {
        return (1, (0..anzahl).collect());
    }
    // Vom Ort aus je Seite höchstens (anzahl - 1) / jede Zeilen, mit den Enden zusammen
    // höchstens TABELLE_ZEILEN.
    let jede = (anzahl - 1).div_ceil(TABELLE_ZEILEN - 3);
    let indizes = (0..anzahl)
        .filter(|&i| i == 0 || i + 1 == anzahl || i.abs_diff(ort) % jede == 0)
        .collect();
    (jede, indizes)
}

/// Die Zahlentabelle eines Verlaufs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tabelle {
    /// Spaltenköpfe.
    pub koepfe: Vec<String>,
    /// Zeilen: Index des Punkts und Zellen.
    pub zeilen: Vec<(usize, Vec<String>)>,
    /// Hinweis zur Auswahl der Zeilen.
    pub hinweis: String,
}

/// Die Zahlentabelle der k-ten Gesuchten.
#[must_use]
pub fn tabelle(v: &VerlaufAntwort, k: usize) -> Tabelle {
    let Some(gesucht) = v.gesucht.get(k) else {
        return Tabelle::default();
    };
    let ohne = |werte: Vec<f64>| -> Vec<String> {
        format::spalte(&werte.into_iter().map(|w| (w, None)).collect::<Vec<_>>())
    };
    let mut spalten: Vec<Vec<String>> = Vec::new();
    let mut koepfe = Vec::new();
    if mass_x(v) == Mass::Log && !ueber_menge(v) {
        spalten.push(ohne(
            v.punkte
                .iter()
                .map(|p| p.stelle.faktor().unwrap_or(f64::NAN))
                .collect(),
        ));
        koepfe.push(t!("Faktor", "Factor").to_owned());
    }
    spalten.push(ohne(v.punkte.iter().map(|p| p.x).collect()));
    spalten.push(ohne(
        v.punkte
            .iter()
            .map(|p| p.werte.get(k).copied().unwrap_or(f64::NAN))
            .collect(),
    ));
    let (einfluesse, kopf_einfluss) = einfluss_spalte(v, k, gesucht);
    spalten.push(ohne(einfluesse));
    koepfe.extend([
        titel(&v.verzeichnis, &v.ueber),
        titel(&v.verzeichnis, gesucht),
        kopf_einfluss,
    ]);
    for (j, n) in v.nachweise.iter().enumerate() {
        let stand: Vec<Option<f64>> = v
            .punkte
            .iter()
            .map(|p| match p.nachweise.get(j) {
                Some(Nachweiswert::Auslastung(a) | Nachweiswert::Abstand(a)) => Some(*a),
                Some(Nachweiswert::NichtBewertbar) | None => None,
            })
            .collect();
        let texte = ohne(stand.iter().map(|a| a.unwrap_or(0.0)).collect());
        spalten.push(
            texte
                .into_iter()
                .zip(stand)
                .map(|(t, a)| if a.is_some() { t } else { "–".to_owned() })
                .collect(),
        );
        koepfe.push(format!("{} {n}", grenzmass(v, j).name()));
    }
    let (jede, gewaehlt) = zeilen_auswahl(v.punkte.len(), v.ort);
    let anzahl = gewaehlt.len();
    let zeilen = gewaehlt
        .into_iter()
        .map(|i| {
            (
                i,
                spalten
                    .iter()
                    .map(|s| s.get(i).cloned().unwrap_or_default())
                    .collect(),
            )
        })
        .collect();
    let hinweis = if jede > 1 {
        t!(
            format!(
                "{anzahl} von {} Punkten: jede {jede}. Zeile, dazu Ort und beide Enden; die Zeile des Orts ist hervorgehoben.",
                v.punkte.len()
            ),
            format!(
                "{anzahl} of {} points: every {jede}th row, plus location and both ends; the location's row is highlighted.",
                v.punkte.len()
            )
        )
    } else {
        t!(
            format!("{anzahl} Punkte; die Zeile des Orts ist hervorgehoben."),
            format!("{anzahl} points; the location's row is highlighted.")
        )
    };
    Tabelle {
        koepfe,
        zeilen,
        hinweis,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabelle_hoechstens_41_zeilen() {
        for (anzahl, ort) in [
            (201, 100),
            (201, 0),
            (201, 200),
            (150, 37),
            (41, 20),
            (5, 2),
        ] {
            let (_, z) = zeilen_auswahl(anzahl, ort);
            assert!(z.len() <= TABELLE_ZEILEN, "{anzahl}/{ort}: {}", z.len());
            assert!(z.contains(&0) && z.contains(&ort) && z.contains(&(anzahl - 1)));
            assert!(z.windows(2).all(|w| w[0] < w[1]));
        }
        assert_eq!(zeilen_auswahl(201, 100).0, 6);
    }

    #[test]
    fn saetze_nennen_das_ende() {
        let v = super::super::szene::tests::beispiel();
        let s = saetze(&v, 0);
        assert!(s.iter().any(|t| t.contains('x')), "{s:?}");
        let t = tabelle(&v, 0);
        assert_eq!(t.koepfe.len(), 5);
        assert_eq!(t.zeilen.len(), v.punkte.len());
        assert!(t.zeilen.iter().all(|(_, z)| z.len() == t.koepfe.len()));
    }
}
