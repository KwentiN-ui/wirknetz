//! Bedingungen einer Skizze: lesen und als Gleichungen zwischen Punktkoordinaten an die
//! Struktur geben.
//!
//! Jede Bedingung wird eine oder zwei Gleichungen `g(Koordinaten) = Wert`: links steht nur
//! Geometrie, rechts eine Formel über Modellgrößen, eine Zahl oder `0`. So hängt die
//! Ableitung nach den Koordinaten nie vom Wert ab, und die Freiheitsgrade lassen sich an der
//! Zeichenlage zählen ([`super::freiheit`]).
//!
//! | Zeile | Gleichung |
//! | --- | --- |
//! | `fix P = x, y` | `P.x = x`, `P.y = y` |
//! | `coincident P Q` | `P = Q` |
//! | `on P, A B` / `on P, M R` | `P` auf der Geraden / auf dem Kreis |
//! | `horizontal A B`, `vertical A B` | gleiche `y` / gleiche `x` |
//! | `parallel A B, C D`, `perpendicular A B, C D` | Kreuz- / Skalarprodukt null |
//! | `tangent A B, M R` / `tangent M R, N S` | Abstand Mitte–Gerade = Radius / Kreise berühren sich (außen oder innen wie gezeichnet) |
//! | `equal A B, C D` / `equal M R, N S` | gleiche Länge / gleicher Radius |
//! | `symmetric P Q, A B` | `P` und `Q` spiegelbildlich zur Geraden `A B` |
//! | `midpoint P, A B` | `P` liegt in der Mitte der Strecke `A B` |
//! | `distance P Q = e` | Abstand Punkt–Punkt |
//! | `distance P, A B = e` | Abstand Punkt–Gerade (Seite wie gezeichnet) |
//! | `distance A B, C D = e` | `C D` parallel zu `A B` im Abstand `e` |
//! | `distance_x P Q = e`, `distance_y P Q = e` | `Q.x - P.x = e` / `Q.y - P.y = e` |
//! | `angle A B, C D = a` | Winkel von `A B` nach `C D` gegen den Uhrzeiger |
//! | `radius M R = r`, `diameter M R = d` | Radius / Durchmesser eines Kreises oder Bogens (`M P Q`) |
//!
//! Ein Bezug auf ein Element sind seine Punkte: zwei für eine Gerade (auch ohne `line`) oder
//! einen Kreis `M R`, drei für einen Bogen `M P Q`. Mehrere Bezüge trennt ein Komma.

use std::fmt;

use super::skizze::{Achse, Form, PunktNr, Skizze, add, quadrat, sub};
use super::{Senke, Werkzeugfehler, Zeilenort};
use crate::ausdruck::{Ausdruck, Funktion};
use crate::lesen::LeseUrsache;

/// Art einer Bedingung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bedingungsart {
    /// `fix`.
    Fest,
    /// `coincident`.
    Deckend,
    /// `on`.
    Auf,
    /// `horizontal`.
    Waagerecht,
    /// `vertical`.
    Senkrecht,
    /// `parallel`.
    Parallel,
    /// `perpendicular`.
    Rechtwinklig,
    /// `tangent`.
    Tangential,
    /// `equal`.
    Gleich,
    /// `symmetric`.
    Symmetrisch,
    /// `midpoint`.
    Mitte,
    /// `distance`.
    Abstand,
    /// `distance_x`.
    AbstandY,
    /// `distance_y`.
    AbstandZ,
    /// `angle`.
    Winkel,
    /// `radius`.
    Radius,
    /// `diameter`.
    Durchmesser,
}

impl Bedingungsart {
    /// Alle in der Reihenfolge der Doku.
    pub const ALLE: [Self; 17] = [
        Self::Fest,
        Self::Deckend,
        Self::Auf,
        Self::Waagerecht,
        Self::Senkrecht,
        Self::Parallel,
        Self::Rechtwinklig,
        Self::Tangential,
        Self::Gleich,
        Self::Symmetrisch,
        Self::Mitte,
        Self::Abstand,
        Self::AbstandY,
        Self::AbstandZ,
        Self::Winkel,
        Self::Radius,
        Self::Durchmesser,
    ];

    /// Das Wort im Text.
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::Fest => "fix",
            Self::Deckend => "coincident",
            Self::Auf => "on",
            Self::Waagerecht => "horizontal",
            Self::Senkrecht => "vertical",
            Self::Parallel => "parallel",
            Self::Rechtwinklig => "perpendicular",
            Self::Tangential => "tangent",
            Self::Gleich => "equal",
            Self::Symmetrisch => "symmetric",
            Self::Mitte => "midpoint",
            Self::Abstand => "distance",
            Self::AbstandY => "distance_x",
            Self::AbstandZ => "distance_y",
            Self::Winkel => "angle",
            Self::Radius => "radius",
            Self::Durchmesser => "diameter",
        }
    }

    /// Die Art zu einem Wort.
    #[must_use]
    pub fn von(wort: &str) -> Option<Self> {
        Self::ALLE.into_iter().find(|a| a.wort() == wort)
    }

    /// Wie viele Werte hinter `=` stehen.
    #[must_use]
    pub fn werte(self) -> usize {
        match self {
            Self::Fest => 2,
            Self::Abstand
            | Self::AbstandY
            | Self::AbstandZ
            | Self::Winkel
            | Self::Radius
            | Self::Durchmesser => 1,
            Self::Deckend
            | Self::Auf
            | Self::Waagerecht
            | Self::Senkrecht
            | Self::Parallel
            | Self::Rechtwinklig
            | Self::Tangential
            | Self::Gleich
            | Self::Symmetrisch
            | Self::Mitte => 0,
        }
    }

    /// Ob die Bedingung eine Drehung der ganzen Skizze verbietet (sie bezieht sich auf die
    /// Achsen).
    pub(crate) fn haelt_drehung(self) -> bool {
        match self {
            Self::Waagerecht | Self::Senkrecht | Self::AbstandY | Self::AbstandZ => true,
            Self::Fest
            | Self::Deckend
            | Self::Auf
            | Self::Parallel
            | Self::Rechtwinklig
            | Self::Tangential
            | Self::Gleich
            | Self::Symmetrisch
            | Self::Mitte
            | Self::Abstand
            | Self::Winkel
            | Self::Radius
            | Self::Durchmesser => false,
        }
    }
}

/// Worauf sich eine Bedingung bezieht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bezug {
    /// Ein Punkt.
    Punkt(PunktNr),
    /// Die Gerade durch zwei Punkte.
    Gerade(PunktNr, PunktNr),
    /// Ein Kreis (`circle M R`) oder Bogen (`arc M R Q`): Mitte und ein Randpunkt.
    Rund {
        /// Mitte.
        mitte: PunktNr,
        /// Ein Punkt auf dem Rand.
        rand: PunktNr,
    },
}

impl Bezug {
    /// Die Punkte des Bezugs.
    #[must_use]
    pub fn punkte(self) -> Vec<PunktNr> {
        match self {
            Self::Punkt(p) => vec![p],
            Self::Gerade(a, b) => vec![a, b],
            Self::Rund { mitte, rand } => vec![mitte, rand],
        }
    }
}

/// Eine gelesene Bedingung.
#[derive(Debug, Clone, PartialEq)]
pub struct Bedingung {
    /// Ihre Art.
    pub art: Bedingungsart,
    /// Ihre Bezüge in der Reihenfolge der Zeile.
    pub bezuege: Vec<Bezug>,
    /// Die Formeln hinter `=`.
    pub werte: Vec<Zeilenort>,
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
    /// Der Text vor `=`, für den Namen des Blocks.
    pub(crate) name: String,
    /// Seite oder Art (außen/innen) wie gezeichnet: `+1` oder `-1`.
    pub(crate) seite: f64,
}

/// Fehler einer Bedingung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bedingungsfehler {
    /// Die Bezüge passen nicht zur Art.
    BezuegeFalsch {
        /// Die Art.
        art: Bedingungsart,
    },
    /// Ein Bezug mit drei Punkten ist kein Bogen der Skizze.
    KeinBogen {
        /// Der Bezug.
        text: String,
    },
    /// Die Zahl der Werte hinter `=` passt nicht.
    WerteFalsch {
        /// Das Wort.
        wort: &'static str,
        /// So viele braucht sie.
        noetig: usize,
    },
}

impl fmt::Display for Bedingungsfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BezuegeFalsch { art } => {
                let (de, en) = erwartet(*art);
                let wort = art.wort();
                schreibe!(f, "{wort} erwartet {de}", "{wort} expects {en}")
            }
            Self::KeinBogen { text } => schreibe!(
                f,
                "\"{text}\" ist kein Bogen der Skizze (arc M P Q)",
                "\"{text}\" is not an arc of the sketch (arc M P Q)"
            ),
            Self::WerteFalsch { wort, noetig: 0 } => schreibe!(
                f,
                "{wort} hat keinen Wert hinter =",
                "{wort} takes no value after ="
            ),
            Self::WerteFalsch { wort, noetig: 1 } => schreibe!(
                f,
                "{wort} braucht einen Wert hinter =, z. B. = 10[mm] oder = b",
                "{wort} needs a value after =, such as = 10[mm] or = b"
            ),
            Self::WerteFalsch { wort, noetig } => schreibe!(
                f,
                "{wort} braucht {noetig} Werte hinter =, getrennt durch Komma",
                "{wort} needs {noetig} values after =, separated by a comma"
            ),
        }
    }
}

impl std::error::Error for Bedingungsfehler {}

impl From<Bedingungsfehler> for LeseUrsache {
    fn from(fehler: Bedingungsfehler) -> Self {
        super::skizze::SkizzenFehler::Bedingung(fehler).into()
    }
}

/// Was eine Art als Bezüge erwartet (für die Meldung), deutsch und englisch.
fn erwartet(art: Bedingungsart) -> (&'static str, &'static str) {
    match art {
        Bedingungsart::Fest => ("einen Punkt: fix P = x, y", "one point: fix P = x, y"),
        Bedingungsart::Deckend => ("zwei Punkte: coincident P Q", "two points: coincident P Q"),
        Bedingungsart::Auf => (
            "Punkt und Element: on P, A B",
            "a point and an element: on P, A B",
        ),
        Bedingungsart::Waagerecht | Bedingungsart::Senkrecht => {
            ("zwei Punkte: horizontal A B", "two points: horizontal A B")
        }
        Bedingungsart::Parallel | Bedingungsart::Rechtwinklig | Bedingungsart::Winkel => (
            "zwei Geraden: parallel A B, C D",
            "two lines: parallel A B, C D",
        ),
        Bedingungsart::Tangential => (
            "Gerade und Kreis oder zwei Kreise: tangent A B, M R",
            "a line and a circle or two circles: tangent A B, M R",
        ),
        Bedingungsart::Gleich => (
            "zwei Geraden oder zwei Kreise: equal A B, C D",
            "two lines or two circles: equal A B, C D",
        ),
        Bedingungsart::Symmetrisch => (
            "zwei Punkte und eine Gerade: symmetric P Q, A B",
            "two points and a line: symmetric P Q, A B",
        ),
        Bedingungsart::Mitte => (
            "Punkt und Gerade: midpoint P, A B",
            "a point and a line: midpoint P, A B",
        ),
        Bedingungsart::Abstand => ("P Q, P, A B oder A B, C D", "P Q, P, A B or A B, C D"),
        Bedingungsart::AbstandY | Bedingungsart::AbstandZ => {
            ("zwei Punkte: distance_x P Q", "two points: distance_x P Q")
        }
        Bedingungsart::Radius | Bedingungsart::Durchmesser => (
            "einen Kreis oder Bogen: radius M R",
            "a circle or arc: radius M R",
        ),
    }
}

/// Liest die Bezüge einer Gruppe von Punktnamen.
fn bezug<'a>(skizze: &Skizze, gruppe: &'a str) -> Result<Vec<PunktNr>, Werkzeugfehler<'a>> {
    gruppe
        .split_whitespace()
        .map(|name| {
            skizze.punkt_nr(name).ok_or_else(|| Werkzeugfehler {
                stueck: name,
                ursache: super::skizze::SkizzenFehler::PunktUnbekannt {
                    name: name.to_owned(),
                }
                .into(),
            })
        })
        .collect()
}

/// Ein Kreis oder Bogen mit dieser Mitte und diesem Randpunkt in der Skizze.
fn ist_rund(skizze: &Skizze, mitte: PunktNr, rand: PunktNr) -> bool {
    skizze.elemente().iter().any(|e| match e.form {
        Form::Kreis { mitte: m, rand: r } => m == mitte && r == rand,
        Form::Bogen {
            mitte: m,
            anfang,
            ende,
        } => m == mitte && (anfang == rand || ende == rand),
        Form::Linie { .. } => false,
    })
}

/// Liest eine Zeile mit Bedingungswort. `zeile` ist ihr Text, `i` ihre Nummer.
#[expect(clippy::too_many_lines, reason = "ein Zweig je Form der Bezüge")]
#[expect(
    clippy::many_single_char_names,
    reason = "Punkte heißen wie in der Zeichnung"
)]
pub(crate) fn lies_bedingung<'a>(
    skizze: &Skizze,
    art: Bedingungsart,
    zeile: &'a str,
    rest: &'a str,
    i: usize,
) -> Result<Bedingung, Werkzeugfehler<'a>> {
    let falsch = |stueck: &'a str, f: Bedingungsfehler| Werkzeugfehler {
        stueck,
        ursache: f.into(),
    };
    let (vor, nach) = match rest.split_once('=') {
        Some((v, n)) => (v, Some(n)),
        None => (rest, None),
    };
    let werte: Vec<Zeilenort> = nach
        .map(|n| {
            n.split(',')
                .map(|w| Zeilenort::von(i, zeile, w.trim()))
                .collect()
        })
        .unwrap_or_default();
    let leer = werte.iter().any(|o| o.von == o.bis);
    if werte.len() != art.werte() || leer {
        return Err(falsch(
            nach.unwrap_or(zeile),
            Bedingungsfehler::WerteFalsch {
                wort: art.wort(),
                noetig: art.werte(),
            },
        ));
    }
    let gruppen: Vec<&str> = vor.split(',').map(str::trim).collect();
    let mut punkte: Vec<(Vec<PunktNr>, &str)> = Vec::with_capacity(gruppen.len());
    for g in &gruppen {
        punkte.push((bezug(skizze, g)?, g));
    }
    let fehlt = || falsch(vor.trim(), Bedingungsfehler::BezuegeFalsch { art });
    // Eine Gruppe als Gerade oder Kreis/Bogen.
    let element = |(p, text): &(Vec<PunktNr>, &'a str)| -> Result<Bezug, Werkzeugfehler<'a>> {
        match *p.as_slice() {
            [a, b] if ist_rund(skizze, a, b) => Ok(Bezug::Rund { mitte: a, rand: b }),
            [a, b] => Ok(Bezug::Gerade(a, b)),
            [m, a, e] => {
                let bogen = skizze.elemente().iter().any(|el| {
                    el.form
                        == Form::Bogen {
                            mitte: m,
                            anfang: a,
                            ende: e,
                        }
                });
                if bogen {
                    Ok(Bezug::Rund { mitte: m, rand: a })
                } else {
                    Err(falsch(
                        text,
                        Bedingungsfehler::KeinBogen {
                            text: (*text).to_owned(),
                        },
                    ))
                }
            }
            _ => Err(fehlt()),
        }
    };
    let gerade = |g: &(Vec<PunktNr>, &'a str)| match element(g)? {
        Bezug::Gerade(a, b) => Ok(Bezug::Gerade(a, b)),
        Bezug::Rund { .. } | Bezug::Punkt(_) => Err(fehlt()),
    };
    let rund = |g: &(Vec<PunktNr>, &'a str)| match element(g)? {
        // Zwei Punkte ohne Kreis: Mitte und Rand.
        Bezug::Rund { mitte, rand } | Bezug::Gerade(mitte, rand) => Ok(Bezug::Rund { mitte, rand }),
        Bezug::Punkt(_) => Err(fehlt()),
    };
    // Zwei Punkte, als eine Gruppe `P Q` oder zwei `P, Q`.
    let paar = || -> Result<Vec<Bezug>, Werkzeugfehler<'a>> {
        match punkte.as_slice() {
            [(p, _)] => match p.as_slice() {
                &[a, b] => Ok(vec![Bezug::Punkt(a), Bezug::Punkt(b)]),
                _ => Err(fehlt()),
            },
            [(p, _), (q, _)] => match (p.as_slice(), q.as_slice()) {
                (&[a], &[b]) => Ok(vec![Bezug::Punkt(a), Bezug::Punkt(b)]),
                _ => Err(fehlt()),
            },
            _ => Err(fehlt()),
        }
    };
    let bezuege = match art {
        Bedingungsart::Fest => match punkte.as_slice() {
            [(p, _)] => match p.as_slice() {
                &[a] => vec![Bezug::Punkt(a)],
                _ => return Err(fehlt()),
            },
            _ => return Err(fehlt()),
        },
        Bedingungsart::Deckend
        | Bedingungsart::Waagerecht
        | Bedingungsart::Senkrecht
        | Bedingungsart::AbstandY
        | Bedingungsart::AbstandZ => paar()?,
        Bedingungsart::Auf => match punkte.as_slice() {
            [(p, _), g] => match p.as_slice() {
                &[a] => vec![Bezug::Punkt(a), element(g)?],
                _ => return Err(fehlt()),
            },
            _ => return Err(fehlt()),
        },
        Bedingungsart::Parallel | Bedingungsart::Rechtwinklig | Bedingungsart::Winkel => {
            match punkte.as_slice() {
                [g, h] => vec![gerade(g)?, gerade(h)?],
                _ => return Err(fehlt()),
            }
        }
        Bedingungsart::Tangential | Bedingungsart::Gleich => match punkte.as_slice() {
            [g, h] => {
                let (a, b) = (element(g)?, element(h)?);
                match (art, a, b) {
                    (Bedingungsart::Tangential, Bezug::Gerade(..), Bezug::Gerade(..))
                    | (Bedingungsart::Gleich, Bezug::Gerade(..), Bezug::Rund { .. })
                    | (Bedingungsart::Gleich, Bezug::Rund { .. }, Bezug::Gerade(..)) => {
                        return Err(fehlt());
                    }
                    _ => vec![a, b],
                }
            }
            _ => return Err(fehlt()),
        },
        Bedingungsart::Symmetrisch => match punkte.as_slice() {
            [(p, _), g] => match p.as_slice() {
                &[a, b] => vec![Bezug::Punkt(a), Bezug::Punkt(b), gerade(g)?],
                _ => return Err(fehlt()),
            },
            [(p, _), (q, _), g] => match (p.as_slice(), q.as_slice()) {
                (&[a], &[b]) => vec![Bezug::Punkt(a), Bezug::Punkt(b), gerade(g)?],
                _ => return Err(fehlt()),
            },
            _ => return Err(fehlt()),
        },
        Bedingungsart::Mitte => match punkte.as_slice() {
            [(p, _), g] => match p.as_slice() {
                &[a] => vec![Bezug::Punkt(a), gerade(g)?],
                _ => return Err(fehlt()),
            },
            _ => return Err(fehlt()),
        },
        Bedingungsart::Abstand => match punkte.as_slice() {
            [(p, _)] => match p.as_slice() {
                &[a, b] => vec![Bezug::Punkt(a), Bezug::Punkt(b)],
                _ => return Err(fehlt()),
            },
            [(p, _), g] if p.len() == 1 => match p.as_slice() {
                &[a] => vec![Bezug::Punkt(a), gerade(g)?],
                _ => return Err(fehlt()),
            },
            [g, h] => vec![gerade(g)?, gerade(h)?],
            _ => return Err(fehlt()),
        },
        Bedingungsart::Radius | Bedingungsart::Durchmesser => match punkte.as_slice() {
            [g] => vec![rund(g)?],
            _ => return Err(fehlt()),
        },
    };
    let mut bedingung = Bedingung {
        art,
        bezuege,
        werte,
        zeile: i,
        name: format!(
            "{} {}",
            art.wort(),
            vor.split_whitespace().collect::<Vec<_>>().join(" ")
        )
        .replace(" ,", ","),
        seite: 1.0,
    };
    bedingung.seite = seite_wie_gezeichnet(skizze, &bedingung);
    Ok(bedingung)
}

/// Zeichenlage eines Punkts.
fn lage(skizze: &Skizze, p: PunktNr) -> [f64; 2] {
    skizze.punkt(p).map_or([0.0, 0.0], |p| p.lage)
}

fn kreuz(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn differenz(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [b[0] - a[0], b[1] - a[1]]
}

fn laenge(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

/// Vorzeichen, das eine Bedingung mit Seite in der Zeichnung hat: Abstand Punkt–Gerade und
/// Gerade–Gerade (welche Seite), zwei Kreise (außen oder innen berührend).
#[expect(
    clippy::many_single_char_names,
    reason = "Punkte heißen wie in der Zeichnung"
)]
fn seite_wie_gezeichnet(skizze: &Skizze, b: &Bedingung) -> f64 {
    let vorzeichen = |x: f64| if x < 0.0 { -1.0 } else { 1.0 };
    match (b.art, b.bezuege.as_slice()) {
        (
            Bedingungsart::Abstand,
            &[Bezug::Punkt(p), Bezug::Gerade(a, e)] | &[Bezug::Gerade(a, e), Bezug::Gerade(p, _)],
        ) => {
            let (pa, pe, pp) = (lage(skizze, a), lage(skizze, e), lage(skizze, p));
            vorzeichen(kreuz(differenz(pa, pe), differenz(pa, pp)))
        }
        (
            Bedingungsart::Tangential,
            &[
                Bezug::Rund { mitte: m, rand: r },
                Bezug::Rund { mitte: n, rand: s },
            ],
        ) => {
            let r1 = laenge(differenz(lage(skizze, m), lage(skizze, r)));
            let r2 = laenge(differenz(lage(skizze, n), lage(skizze, s)));
            let d = laenge(differenz(lage(skizze, m), lage(skizze, n)));
            // Außen (+1), wenn der Abstand näher an r1 + r2 liegt als an |r1 - r2|.
            if (d - (r1 + r2)).abs() <= (d - (r1 - r2).abs()).abs() {
                1.0
            } else {
                -1.0
            }
        }
        _ => 1.0,
    }
}

/// Formeln über Koordinaten.
struct Geo<'s, 'k> {
    skizze: &'s Skizze,
    senke: &'s Senke<'k>,
}

impl Geo<'_, '_> {
    fn k(&self, p: PunktNr, achse: Achse) -> Option<Ausdruck> {
        self.skizze.koord(self.senke, p, achse)
    }

    /// `[Q.x - P.x, Q.y - P.y]`.
    fn d(&self, p: PunktNr, q: PunktNr) -> Option<[Ausdruck; 2]> {
        Some([
            sub(self.k(q, Achse::X)?, self.k(p, Achse::X)?),
            sub(self.k(q, Achse::Y)?, self.k(p, Achse::Y)?),
        ])
    }

    fn kreuz(a: [Ausdruck; 2], b: [Ausdruck; 2]) -> Ausdruck {
        let [ay, az] = a;
        let [by, bz] = b;
        sub(mul(ay, bz), mul(az, by))
    }

    fn punkt(a: [Ausdruck; 2], b: [Ausdruck; 2]) -> Ausdruck {
        let [ay, az] = a;
        let [by, bz] = b;
        add(mul(ay, by), mul(az, bz))
    }

    fn quadrat(a: [Ausdruck; 2]) -> Ausdruck {
        let [y, z] = a;
        add(quadrat(y), quadrat(z))
    }

    /// Radius eines Kreises zum Quadrat.
    fn r2(&self, mitte: PunktNr, rand: PunktNr) -> Option<Ausdruck> {
        Some(Self::quadrat(self.d(mitte, rand)?))
    }
}

fn mul(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    Ausdruck::Mul(Box::new(a), Box::new(b))
}

fn div(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    Ausdruck::Div(Box::new(a), Box::new(b))
}

pub(crate) fn wurzel(a: Ausdruck) -> Ausdruck {
    Ausdruck::Fkt(Funktion::Sqrt, Box::new(a))
}

fn null() -> Ausdruck {
    Ausdruck::Zahl(0.0)
}

/// Die Gleichungen einer Bedingung als `(links, rechts)`.
#[expect(clippy::too_many_lines, reason = "ein Zweig je Art und Bezug")]
#[expect(
    clippy::many_single_char_names,
    reason = "Punkte heißen wie in der Zeichnung"
)]
pub(crate) fn gleichungen(
    skizze: &Skizze,
    b: &Bedingung,
    senke: &mut Senke<'_>,
) -> Option<Vec<(Ausdruck, Ausdruck)>> {
    use Achse::{X, Y};
    use Bedingungsart as A;
    use Bezug as B;
    let mut werte = Vec::with_capacity(b.werte.len());
    for ort in &b.werte {
        werte.push(senke.formel(*ort)?);
    }
    let g = Geo {
        skizze,
        senke: &*senke,
    };
    let s = Ausdruck::Zahl(b.seite);
    let mut wert = werte.into_iter();
    let mut naechster = || wert.next();
    Some(match (b.art, b.bezuege.as_slice()) {
        (A::Fest, &[B::Punkt(p)]) => vec![(g.k(p, X)?, naechster()?), (g.k(p, Y)?, naechster()?)],
        (A::Deckend, &[B::Punkt(p), B::Punkt(q)]) => {
            vec![(g.k(q, X)?, g.k(p, X)?), (g.k(q, Y)?, g.k(p, Y)?)]
        }
        (A::Auf, &[B::Punkt(p), B::Gerade(a, e)]) => {
            vec![(Geo::kreuz(g.d(a, e)?, g.d(a, p)?), null())]
        }
        (A::Auf, &[B::Punkt(p), B::Rund { mitte, rand }]) => {
            vec![(g.r2(mitte, p)?, g.r2(mitte, rand)?)]
        }
        (A::Waagerecht, &[B::Punkt(p), B::Punkt(q)]) => vec![(g.k(q, Y)?, g.k(p, Y)?)],
        (A::Senkrecht, &[B::Punkt(p), B::Punkt(q)]) => vec![(g.k(q, X)?, g.k(p, X)?)],
        (A::Parallel, &[B::Gerade(a, e), B::Gerade(c, d)]) => {
            vec![(Geo::kreuz(g.d(a, e)?, g.d(c, d)?), null())]
        }
        (A::Rechtwinklig, &[B::Gerade(a, e), B::Gerade(c, d)]) => {
            vec![(Geo::punkt(g.d(a, e)?, g.d(c, d)?), null())]
        }
        (
            A::Tangential,
            &[B::Gerade(a, e), B::Rund { mitte, rand }]
            | &[B::Rund { mitte, rand }, B::Gerade(a, e)],
        ) => {
            // (d × (M - A))² = r² |d|²
            vec![(
                quadrat(Geo::kreuz(g.d(a, e)?, g.d(a, mitte)?)),
                mul(g.r2(mitte, rand)?, Geo::quadrat(g.d(a, e)?)),
            )]
        }
        (A::Tangential, &[B::Rund { mitte: m, rand: r }, B::Rund { mitte: n, rand: q }]) => {
            // |MN| = r1 + r2 (außen) oder |r1 - r2| wie gezeichnet (innen).
            let (r1, r2) = (wurzel(g.r2(m, r)?), wurzel(g.r2(n, q)?));
            let rechts = if b.seite > 0.0 {
                add(r1, r2)
            } else {
                Ausdruck::Fkt(Funktion::Abs, Box::new(sub(r1, r2)))
            };
            vec![(wurzel(g.r2(m, n)?), rechts)]
        }
        (A::Gleich, &[B::Gerade(a, e), B::Gerade(c, d)]) => {
            vec![(Geo::quadrat(g.d(c, d)?), Geo::quadrat(g.d(a, e)?))]
        }
        (A::Gleich, &[B::Rund { mitte: m, rand: r }, B::Rund { mitte: n, rand: q }]) => {
            vec![(g.r2(n, q)?, g.r2(m, r)?)]
        }
        (A::Symmetrisch, &[B::Punkt(p), B::Punkt(q), B::Gerade(a, e)]) => {
            // Mitte von P und Q auf der Geraden, P Q senkrecht zu ihr.
            let halb = |achse| -> Option<Ausdruck> {
                Some(sub(
                    mul(Ausdruck::Zahl(0.5), add(g.k(p, achse)?, g.k(q, achse)?)),
                    g.k(a, achse)?,
                ))
            };
            vec![
                (Geo::kreuz(g.d(a, e)?, [halb(X)?, halb(Y)?]), null()),
                (Geo::punkt(g.d(a, e)?, g.d(p, q)?), null()),
            ]
        }
        (A::Mitte, &[B::Punkt(p), B::Gerade(a, e)]) => {
            // 2 P = A + E, je Achse.
            let achse = |ax| -> Option<(Ausdruck, Ausdruck)> {
                Some((
                    mul(Ausdruck::Zahl(2.0), g.k(p, ax)?),
                    add(g.k(a, ax)?, g.k(e, ax)?),
                ))
            };
            vec![achse(X)?, achse(Y)?]
        }
        (A::Abstand, &[B::Punkt(p), B::Punkt(q)]) => {
            vec![(wurzel(Geo::quadrat(g.d(p, q)?)), naechster()?)]
        }
        (A::Abstand, &[B::Punkt(p), B::Gerade(a, e)]) => {
            let abstand = div(
                Geo::kreuz(g.d(a, e)?, g.d(a, p)?),
                wurzel(Geo::quadrat(g.d(a, e)?)),
            );
            vec![(mul(s, abstand), naechster()?)]
        }
        (A::Abstand, &[B::Gerade(a, e), B::Gerade(c, d)]) => {
            let abstand = div(
                Geo::kreuz(g.d(a, e)?, g.d(a, c)?),
                wurzel(Geo::quadrat(g.d(a, e)?)),
            );
            vec![
                (Geo::kreuz(g.d(a, e)?, g.d(c, d)?), null()),
                (mul(s, abstand), naechster()?),
            ]
        }
        (A::AbstandY, &[B::Punkt(p), B::Punkt(q)]) => {
            vec![(sub(g.k(q, X)?, g.k(p, X)?), naechster()?)]
        }
        (A::AbstandZ, &[B::Punkt(p), B::Punkt(q)]) => {
            vec![(sub(g.k(q, Y)?, g.k(p, Y)?), naechster()?)]
        }
        (A::Winkel, &[B::Gerade(a, e), B::Gerade(c, d)]) => {
            // atan2(s, c) = 2 atan(s / (sqrt(s² + c²) + c)), Winkel von A B nach C D.
            let sinus = Geo::kreuz(g.d(a, e)?, g.d(c, d)?);
            let kosinus = Geo::punkt(g.d(a, e)?, g.d(c, d)?);
            let betrag = wurzel(add(quadrat(sinus.clone()), quadrat(kosinus.clone())));
            let winkel = mul(
                Ausdruck::Zahl(2.0),
                Ausdruck::Fkt(Funktion::Atan, Box::new(div(sinus, add(betrag, kosinus)))),
            );
            vec![(winkel, naechster()?)]
        }
        (A::Radius, &[B::Rund { mitte, rand }]) => {
            vec![(wurzel(g.r2(mitte, rand)?), naechster()?)]
        }
        (A::Durchmesser, &[B::Rund { mitte, rand }]) => vec![(
            mul(Ausdruck::Zahl(2.0), wurzel(g.r2(mitte, rand)?)),
            naechster()?,
        )],
        _ => return None,
    })
}
