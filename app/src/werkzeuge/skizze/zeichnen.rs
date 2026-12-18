//! Zeichnen und Bedingen in der Skizze, ohne Oberfläche: Was ein Klick fängt, welche
//! Zeilen ein Linienzug, Bogen oder Kreis ergibt und welche Bedingung eine Auswahl
//! zulässt; alles reine Funktionen mit Tests. Die Zeilen gehen über [`protokoll::Werkzeugbefehl::ZeilenEinfuegen`] in den
//! Text; der Kern legt jede an den Platz ihrer Gruppe.

#![expect(
    clippy::many_single_char_names,
    reason = "Punkte und Koordinaten heißen wie in der Zeichnung"
)]

use protokoll::{Skizzenbild, Skizzenform};

/// Ein Punkt eines Entwurfs: ein vorhandener (Platz in [`Skizzenbild::punkte`]) oder ein
/// neuer an dieser Lage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anker {
    /// Vorhandener Punkt.
    Alt(usize),
    /// Neuer Punkt, Lage in der Einheit der Skizze.
    Neu([f64; 2]),
    /// Der Ursprung, solange kein Punkt auf ihm liegt: wird ein neuer Punkt bei 0, 0 mit
    /// `fix`, so dass man gegen ihn bemaßen kann.
    Ursprung,
}

impl Anker {
    /// Die Lage, mit den Lagen `l` der vorhandenen Punkte.
    #[must_use]
    pub fn lage(self, l: &[[f64; 2]]) -> Option<[f64; 2]> {
        match self {
            Self::Alt(nr) => l.get(nr).copied(),
            Self::Neu(p) => Some(p),
            Self::Ursprung => Some([0.0, 0.0]),
        }
    }
}

/// Was gerade gezeichnet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zeichenart {
    /// Einzelne Punkte.
    Punkt,
    /// Ein Linienzug, Punkt für Punkt.
    Linie,
    /// Ein Bogen durch drei Punkte: Anfang, Ende, dann ein Punkt auf dem Bogen, der Lage
    /// und Radius festlegt. Die Mitte rechnet [`dreipunktbogen`].
    Bogen,
    /// Ein Kreis: Mitte, Randpunkt.
    Kreis,
    /// Ein Weg: Punkte der Reihe nach anklicken (`path`), Doppelklick beendet.
    Weg,
}

impl Zeichenart {
    /// Wie viele Anker das Element braucht; `None` beim Linienzug (beliebig viele).
    #[must_use]
    pub fn anker(self) -> Option<usize> {
        match self {
            Self::Punkt => Some(1),
            Self::Linie | Self::Weg => None,
            Self::Bogen => Some(3),
            Self::Kreis => Some(2),
        }
    }
}

/// Fängt eine Lage: den nächsten Punkt innerhalb von `fang` Einheiten, sonst den Ursprung,
/// sonst den nächsten Rasterpunkt (halber Rasterabstand je Achse), ohne Raster die Lage
/// selbst. `ystreck`: wie viel stärker `y` gezeichnet ist als `x` (Abstände zählen auf dem
/// Schirm).
#[must_use]
pub fn fange(
    l: &[[f64; 2]],
    lage: [f64; 2],
    fang: f64,
    ystreck: f64,
    raster: Option<[f64; 2]>,
) -> Anker {
    let abstand = |p: [f64; 2]| (p[0] - lage[0]).hypot((p[1] - lage[1]) * ystreck);
    let naechster = l
        .iter()
        .enumerate()
        .map(|(i, p)| (i, abstand(*p)))
        .filter(|(_, d)| *d <= fang)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = naechster {
        return Anker::Alt(i);
    }
    if abstand([0.0, 0.0]) <= fang {
        return Anker::Ursprung;
    }
    match raster {
        Some([rx, ry]) if rx > 0.0 && ry > 0.0 => {
            let (fx, fy) = (rx / 2.0, ry / 2.0);
            Anker::Neu([
                runde((lage[0] / fx).round() * fx),
                runde((lage[1] / fy).round() * fy),
            ])
        }
        _ => Anker::Neu([runde(lage[0]), runde(lage[1])]),
    }
}

/// Auf sechs Nachkommastellen gerundet (die Lage im Text).
#[must_use]
pub fn runde(x: f64) -> f64 {
    let r = (x * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

/// Eine Zahl für den Text, ohne überflüssige Nullen.
#[must_use]
pub fn zahltext(x: f64, stellen: usize) -> String {
    let t = format!("{x:.stellen$}");
    let t = if t.contains('.') {
        t.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        t
    };
    if t == "-0" { "0".to_owned() } else { t }
}

/// Neue Punktnamen, die es noch nicht gibt: A … Z, dann P1, P2, …
pub fn neue_namen(vorhanden: &[String], n: usize) -> Vec<String> {
    let belegt = |s: &str| vorhanden.iter().any(|v| v.eq_ignore_ascii_case(s));
    let mut namen: Vec<String> = Vec::with_capacity(n);
    let buchstaben = ('A'..='Z').map(String::from);
    let nummern = (1..).map(|i| format!("P{i}"));
    for kandidat in buchstaben.chain(nummern) {
        if namen.len() == n {
            break;
        }
        if !belegt(&kandidat) && !namen.contains(&kandidat) {
            namen.push(kandidat);
        }
    }
    namen
}

/// Die Zeilen für einen fertigen Entwurf: neue Punkte, das Element (beim Linienzug jede
/// Strecke, `geschlossen` mit der letzten zurück zum ersten) und `horizontal`/`vertical`
/// für Strecken, die fast waagrecht oder senkrecht liegen. Leer, wenn der Entwurf nichts
/// ergibt.
#[must_use]
pub fn zeilen_fuer(
    art: Zeichenart,
    anker: &[Anker],
    geschlossen: bool,
    bild: &Skizzenbild,
    l: &[[f64; 2]],
    einheit: &str,
    einheit_y: &str,
) -> Vec<String> {
    let vorhanden: Vec<String> = bild.punkte.iter().map(|p| p.name.clone()).collect();
    // Beim Bogen bekommen nur Anfang und Ende einen Namen; der dritte Anker legt nur die
    // Lage fest, dafür kommt die Mitte als neuer Punkt dazu.
    let (benannt, extra) = if art == Zeichenart::Bogen {
        (anker.get(..2).unwrap_or(anker), 1)
    } else {
        (anker, 0)
    };
    let neu_zahl = benannt
        .iter()
        .filter(|a| matches!(a, Anker::Neu(_)))
        .count();
    // Der Ursprung wird höchstens ein Punkt, „O“ wenn der Name frei ist.
    let ursprung = benannt.contains(&Anker::Ursprung).then(|| {
        if vorhanden.iter().any(|v| v.eq_ignore_ascii_case("O")) {
            neue_namen(&vorhanden, 1).pop().unwrap_or_default()
        } else {
            "O".to_owned()
        }
    });
    let belegt: Vec<String> = vorhanden.iter().cloned().chain(ursprung.clone()).collect();
    let mut frische = neue_namen(&belegt, neu_zahl + extra).into_iter();
    let mut zeilen = Vec::new();
    let mut namen: Vec<(String, [f64; 2])> = Vec::new();
    if let Some(o) = &ursprung {
        zeilen.push(punktzeile(o, [0.0, 0.0]));
        let null = |e: &str| {
            if e.is_empty() {
                "0".to_owned()
            } else {
                format!("0[{e}]")
            }
        };
        zeilen.push(format!("fix {o} = {}, {}", null(einheit), null(einheit_y)));
    }
    for a in benannt {
        match *a {
            Anker::Ursprung => {
                let Some(name) = ursprung.clone() else {
                    return Vec::new();
                };
                namen.push((name, [0.0, 0.0]));
            }
            Anker::Alt(nr) => {
                let (Some(p), Some(lage)) = (bild.punkte.get(nr), l.get(nr)) else {
                    return Vec::new();
                };
                namen.push((p.name.clone(), *lage));
            }
            Anker::Neu(p) => {
                let Some(name) = frische.next() else {
                    return Vec::new();
                };
                zeilen.push(punktzeile(&name, p));
                namen.push((name, p));
            }
        }
    }
    match art {
        // Ein Weg nennt vorhandene Punkte und hat eigene Zeilen (`weg::zeile`).
        Zeichenart::Punkt | Zeichenart::Weg => {}
        Zeichenart::Linie => {
            let mut strecken: Vec<(usize, usize)> = (1..namen.len()).map(|i| (i - 1, i)).collect();
            if geschlossen && namen.len() > 2 {
                strecken.push((namen.len() - 1, 0));
            }
            let mut lagebedingungen = Vec::new();
            for (i, k) in strecken {
                let (Some((a, pa)), Some((b, pb))) = (namen.get(i), namen.get(k)) else {
                    continue;
                };
                if a == b {
                    continue;
                }
                zeilen.push(format!("line {a} {b}"));
                let (dy, dz) = (pb[0] - pa[0], pb[1] - pa[1]);
                if dz.abs() <= 0.02 * dy.abs() {
                    lagebedingungen.push(format!("horizontal {a} {b}"));
                } else if dy.abs() <= 0.02 * dz.abs() {
                    lagebedingungen.push(format!("vertical {a} {b}"));
                }
            }
            if !zeilen.iter().any(|z| z.starts_with("line ")) {
                return Vec::new();
            }
            zeilen.extend(lagebedingungen);
        }
        Zeichenart::Bogen => {
            let Some(mehr) = bogenzeilen(&namen, anker.get(2), frische.next(), bild, l) else {
                return Vec::new();
            };
            zeilen.extend(mehr);
        }
        Zeichenart::Kreis => {
            let [(m, _), (r, _)] = namen.as_slice() else {
                return Vec::new();
            };
            if m == r {
                return Vec::new();
            }
            zeilen.push(format!("circle {m} {r}"));
        }
    }
    zeilen
}

/// Die Zeilen des Bogens von Anfang nach Ende (`namen`) durch den Anker `dritter`: die
/// Mitte als neuer Punkt `mitte`, `arc` gegen den Uhrzeiger und `on`, wenn der dritte
/// Anker ein vorhandener Punkt ist.
fn bogenzeilen(
    namen: &[(String, [f64; 2])],
    dritter: Option<&Anker>,
    mitte: Option<String>,
    bild: &Skizzenbild,
    l: &[[f64; 2]],
) -> Option<Vec<String>> {
    let ([(a, pa), (b, pb)], Some(dritter), Some(m)) = (namen, dritter, mitte) else {
        return None;
    };
    let (mz, gegen) = dreipunktbogen(*pa, *pb, dritter.lage(l)?)?;
    let mut zeilen = vec![punktzeile(&m, [runde(mz[0]), runde(mz[1])])];
    // Der Kern läuft gegen den Uhrzeiger: sonst Anfang und Ende tauschen.
    let bogen = if gegen {
        format!("{m} {a} {b}")
    } else {
        format!("{m} {b} {a}")
    };
    zeilen.push(format!("arc {bogen}"));
    // Auf einen vorhandenen Punkt gefangen: der Bogen bleibt durch ihn.
    if let Anker::Alt(nr) = *dritter
        && let Some(p) = bild.punkte.get(nr)
        && p.name != *a
        && p.name != *b
    {
        zeilen.push(format!("on {}, {bogen}", p.name));
    }
    Some(zeilen)
}

/// Die Zeile eines neuen Punkts.
fn punktzeile(name: &str, p: [f64; 2]) -> String {
    format!("point {name} {}, {}", zahltext(p[0], 6), zahltext(p[1], 6))
}

/// Der Bogen von `a` nach `b` durch `c`: seine Mitte und ob er von `a` nach `b` gegen den
/// Uhrzeiger läuft. `None`, wenn die drei Punkte (fast) auf einer Geraden liegen.
#[must_use]
pub fn dreipunktbogen(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Option<([f64; 2], bool)> {
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let (cx, cy) = (c[0] - a[0], c[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    let (lb, lc) = (bx.hypot(by), cx.hypot(cy));
    let lbc = (c[0] - b[0]).hypot(c[1] - b[1]);
    if lb == 0.0 || lc == 0.0 || lbc == 0.0 || d.abs() <= 1e-6 * lb * lc {
        return None;
    }
    let (bb, cc) = (bx * bx + by * by, cx * cx + cy * cy);
    let m = [
        a[0] + (cy * bb - by * cc) / d,
        a[1] + (bx * cc - cx * bb) / d,
    ];
    let w = |p: [f64; 2]| (p[1] - m[1]).atan2(p[0] - m[0]);
    let tau = std::f64::consts::TAU;
    let wa = w(a);
    let bis_b = (w(b) - wa).rem_euclid(tau);
    let bis_c = (w(c) - wa).rem_euclid(tau);
    Some((m, bis_c < bis_b))
}

/// Punkte auf dem Bogen von `a` nach `b` durch `c` (für die Vorschau); ohne Bogen die
/// Strecke über `c`.
#[must_use]
pub fn bogenpunkte(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> Vec<[f64; 2]> {
    let Some((m, gegen)) = dreipunktbogen(a, b, c) else {
        return vec![a, c, b];
    };
    let tau = std::f64::consts::TAU;
    let r = (a[0] - m[0]).hypot(a[1] - m[1]);
    let wa = (a[1] - m[1]).atan2(a[0] - m[0]);
    let mut weg = ((b[1] - m[1]).atan2(b[0] - m[0]) - wa).rem_euclid(tau);
    if !gegen {
        weg -= tau;
    }
    let n = 64;
    (0..=n)
        .map(|i| {
            let w = wa + weg * f64::from(i) / f64::from(n);
            [m[0] + r * w.cos(), m[1] + r * w.sin()]
        })
        .collect()
}

/// Eine Bedingung aus der Leiste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bedingungswahl {
    /// Waagrecht (`horizontal`).
    Horizontal,
    /// Senkrecht (`vertical`).
    Vertikal,
    /// Parallel (`parallel`).
    Parallel,
    /// Rechtwinklig (`perpendicular`).
    Senkrecht,
    /// Tangential (`tangent`).
    Tangential,
    /// Gleich lang oder gleicher Radius (`equal`).
    Gleich,
    /// Symmetrisch (`symmetric`).
    Symmetrisch,
    /// Mittelpunkt (`midpoint`).
    Mitte,
    /// Festhalten (`fix`).
    Fest,
    /// Deckungsgleich (`coincident`).
    Deckend,
    /// Punkt auf Linie oder Kreis (`on`).
    Auf,
    /// Abstand bemaßen (`distance`).
    Abstand,
    /// Abstand in `x` bemaßen (`distance_x`).
    AbstandX,
    /// Abstand in `y` bemaßen (`distance_y`).
    AbstandY,
    /// Winkel bemaßen (`angle`).
    Winkel,
    /// Radius bemaßen (`radius`).
    Radius,
}

/// Was gewählt ist, nach Art: Punkte und Elemente (Platz im Bild).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wahl {
    /// Gewählte Punkte.
    pub punkte: Vec<usize>,
    /// Gewählte Elemente.
    pub elemente: Vec<usize>,
}

/// Bezug auf ein Element als Text: zwei Punkte für Linie und Kreis, drei für den Bogen.
fn bezug(bild: &Skizzenbild, form: Skizzenform) -> Option<String> {
    let n = |i: usize| bild.punkte.get(i).map(|p| p.name.as_str());
    Some(match form {
        Skizzenform::Linie { anfang, ende } => format!("{} {}", n(anfang)?, n(ende)?),
        Skizzenform::Kreis { mitte, rand } => format!("{} {}", n(mitte)?, n(rand)?),
        Skizzenform::Bogen {
            mitte,
            anfang,
            ende,
        } => format!("{} {} {}", n(mitte)?, n(anfang)?, n(ende)?),
    })
}

/// Die Zeilen einer Bedingung über die Auswahl, mit gemessenen Werten in der Einheit
/// `einheit` der Skizze (Winkel in Grad).
///
/// # Errors
/// Die Auswahl passt nicht zur Bedingung: ein Satz, was zu wählen ist.
#[expect(
    clippy::too_many_lines,
    reason = "eine Regel je Bedingung, nebeneinander lesbar"
)]
pub fn bedingung(
    wahl: Bedingungswahl,
    auswahl: &Wahl,
    bild: &Skizzenbild,
    l: &[[f64; 2]],
    einheit: &str,
    einheit_y: &str,
) -> Result<Vec<String>, String> {
    let name = |i: usize| bild.punkte.get(i).map(|p| p.name.clone());
    let lage = |i: usize| l.get(i).copied();
    let formen: Vec<Skizzenform> = auswahl
        .elemente
        .iter()
        .filter_map(|&e| bild.elemente.get(e).map(|e| e.form))
        .collect();
    let geraden: Vec<(usize, usize)> = formen
        .iter()
        .filter_map(|f| match *f {
            Skizzenform::Linie { anfang, ende } => Some((anfang, ende)),
            _ => None,
        })
        .collect();
    let runde_formen: Vec<Skizzenform> = formen
        .iter()
        .copied()
        .filter(|f| !matches!(f, Skizzenform::Linie { .. }))
        .collect();
    let punkte = &auswahl.punkte;
    let pu = |i: usize| punkte.get(i).copied();
    let ge = |i: usize| geraden.get(i).copied();
    let rf = |i: usize| runde_formen.get(i).copied();
    let fo = |i: usize| formen.get(i).copied();
    let gtext = |g: (usize, usize)| Some(format!("{} {}", name(g.0)?, name(g.1)?));
    let mass = |v: f64| format!("{}[{einheit}]", zahltext(v, 4));
    let mass_y = |v: f64| format!("{}[{einheit_y}]", zahltext(v, 4));
    let fehlt = || -> String {
        t!(
            "Dafür passt die Auswahl nicht: ",
            "The selection does not fit: "
        )
        .to_owned()
    };
    let nur = |p: usize, g: usize, r: usize| {
        punkte.len() == p && geraden.len() == g && runde_formen.len() == r
    };
    let regel = || -> Option<Result<Vec<String>, String>> {
        let zeilen: Option<Vec<String>> = match wahl {
            Bedingungswahl::Horizontal | Bedingungswahl::Vertikal => {
                let wort = if wahl == Bedingungswahl::Horizontal {
                    "horizontal"
                } else {
                    "vertical"
                };
                if nur(2, 0, 0) {
                    Some(vec![format!("{wort} {} {}", name(pu(0)?)?, name(pu(1)?)?)])
                } else if punkte.is_empty() && runde_formen.is_empty() && !geraden.is_empty() {
                    geraden
                        .iter()
                        .map(|&g| Some(format!("{wort} {}", gtext(g)?)))
                        .collect()
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "eine oder mehrere Linien, oder zwei Punkte.",
                            "one or more lines, or two points."
                        )));
                }
            }
            Bedingungswahl::Parallel | Bedingungswahl::Senkrecht => {
                let wort = if wahl == Bedingungswahl::Parallel {
                    "parallel"
                } else {
                    "perpendicular"
                };
                if punkte.is_empty() && runde_formen.is_empty() && geraden.len() >= 2 {
                    let erste = gtext(ge(0)?)?;
                    geraden
                        .get(1..)?
                        .iter()
                        .map(|&g| Some(format!("{wort} {erste}, {}", gtext(g)?)))
                        .collect()
                } else {
                    return Some(Err(fehlt() + t!("zwei Linien.", "two lines.")));
                }
            }
            Bedingungswahl::Gleich => {
                if punkte.is_empty()
                    && formen.len() >= 2
                    && (runde_formen.is_empty() || geraden.is_empty())
                {
                    let erste = bezug(bild, fo(0)?)?;
                    formen
                        .get(1..)?
                        .iter()
                        .map(|&f| Some(format!("equal {erste}, {}", bezug(bild, f)?)))
                        .collect()
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "zwei oder mehr Linien, oder zwei oder mehr Kreise und Bögen.",
                            "two or more lines, or two or more circles and arcs."
                        )));
                }
            }
            Bedingungswahl::Tangential => {
                if nur(0, 1, 1) {
                    Some(vec![format!(
                        "tangent {}, {}",
                        gtext(ge(0)?)?,
                        bezug(bild, rf(0)?)?
                    )])
                } else if nur(0, 0, 2) {
                    Some(vec![format!(
                        "tangent {}, {}",
                        bezug(bild, rf(0)?)?,
                        bezug(bild, rf(1)?)?
                    )])
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "eine Linie und einen Kreis, oder zwei Kreise.",
                            "a line and a circle, or two circles."
                        )));
                }
            }
            Bedingungswahl::Symmetrisch => {
                if nur(2, 1, 0) {
                    Some(vec![format!(
                        "symmetric {} {}, {}",
                        name(pu(0)?)?,
                        name(pu(1)?)?,
                        gtext(ge(0)?)?
                    )])
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "zwei Punkte und die Linie, zu der sie spiegeln.",
                            "two points and the line they mirror about."
                        )));
                }
            }
            Bedingungswahl::Mitte => {
                if nur(1, 1, 0) {
                    Some(vec![format!(
                        "midpoint {}, {}",
                        name(pu(0)?)?,
                        gtext(ge(0)?)?
                    )])
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "einen Punkt und die Linie, auf deren Mitte er liegt.",
                            "a point and the line whose midpoint it takes."
                        )));
                }
            }
            Bedingungswahl::Fest => {
                if !punkte.is_empty() && formen.is_empty() {
                    punkte
                        .iter()
                        .map(|&p| {
                            let q = lage(p)?;
                            Some(format!(
                                "fix {} = {}, {}",
                                name(p)?,
                                mass(q[0]),
                                mass_y(q[1])
                            ))
                        })
                        .collect()
                } else {
                    return Some(Err(
                        fehlt() + t!("einen oder mehr Punkte.", "one or more points.")
                    ));
                }
            }
            Bedingungswahl::Deckend => {
                if nur(2, 0, 0) {
                    Some(vec![format!(
                        "coincident {} {}",
                        name(pu(0)?)?,
                        name(pu(1)?)?
                    )])
                } else {
                    return Some(Err(fehlt() + t!("zwei Punkte.", "two points.")));
                }
            }
            Bedingungswahl::Auf => {
                if punkte.len() == 1 && formen.len() == 1 {
                    Some(vec![format!(
                        "on {}, {}",
                        name(pu(0)?)?,
                        bezug(bild, fo(0)?)?
                    )])
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "einen Punkt und eine Linie oder einen Kreis.",
                            "a point and a line or a circle."
                        )));
                }
            }
            Bedingungswahl::Abstand => {
                if nur(2, 0, 0) {
                    let (a, b) = (lage(pu(0)?)?, lage(pu(1)?)?);
                    Some(vec![format!(
                        "distance {} {} = {}",
                        name(pu(0)?)?,
                        name(pu(1)?)?,
                        mass((b[0] - a[0]).hypot(b[1] - a[1]))
                    )])
                } else if nur(0, 1, 0) {
                    let (a, b) = (lage(ge(0)?.0)?, lage(ge(0)?.1)?);
                    Some(vec![format!(
                        "distance {} = {}",
                        gtext(ge(0)?)?,
                        mass((b[0] - a[0]).hypot(b[1] - a[1]))
                    )])
                } else if nur(1, 1, 0) {
                    let p = lage(pu(0)?)?;
                    let (a, b) = (lage(ge(0)?.0)?, lage(ge(0)?.1)?);
                    Some(vec![format!(
                        "distance {}, {} = {}",
                        name(pu(0)?)?,
                        gtext(ge(0)?)?,
                        mass(abstand_gerade(p, a, b))
                    )])
                } else if nur(0, 2, 0) {
                    let (a, b) = (lage(ge(0)?.0)?, lage(ge(0)?.1)?);
                    let c = lage(ge(1)?.0)?;
                    Some(vec![format!(
                        "distance {}, {} = {}",
                        gtext(ge(0)?)?,
                        gtext(ge(1)?)?,
                        mass(abstand_gerade(c, a, b))
                    )])
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "zwei Punkte, eine Linie, einen Punkt und eine Linie, oder zwei parallele Linien.",
                            "two points, a line, a point and a line, or two parallel lines."
                        )));
                }
            }
            Bedingungswahl::AbstandX | Bedingungswahl::AbstandY => {
                let (wort, achse) = if wahl == Bedingungswahl::AbstandX {
                    ("distance_x", 0)
                } else {
                    ("distance_y", 1)
                };
                let mass = |v: f64| if achse == 0 { mass(v) } else { mass_y(v) };
                // Zwei Punkte, oder die beiden Enden einer Linie.
                let ends = if nur(2, 0, 0) {
                    Some((pu(0)?, pu(1)?))
                } else if nur(0, 1, 0) {
                    Some(ge(0)?)
                } else {
                    None
                };
                let Some((a, b)) = ends else {
                    return Some(Err(
                        fehlt() + t!("zwei Punkte oder eine Linie.", "two points or a line.")
                    ));
                };
                let (pa, pb) = (lage(a)?, lage(b)?);
                Some(vec![format!(
                    "{wort} {} {} = {}",
                    name(a)?,
                    name(b)?,
                    mass((pb.get(achse)? - pa.get(achse)?).abs())
                )])
            }
            Bedingungswahl::Winkel => {
                if nur(0, 2, 0) {
                    let (a, b) = (lage(ge(0)?.0)?, lage(ge(0)?.1)?);
                    let (c, d) = (lage(ge(1)?.0)?, lage(ge(1)?.1)?);
                    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
                    let w = (u[0] * v[1] - u[1] * v[0])
                        .atan2(u[0] * v[0] + u[1] * v[1])
                        .to_degrees();
                    Some(vec![format!(
                        "angle {}, {} = {}[deg]",
                        gtext(ge(0)?)?,
                        gtext(ge(1)?)?,
                        zahltext(w, 3)
                    )])
                } else {
                    return Some(Err(fehlt() + t!("zwei Linien.", "two lines.")));
                }
            }
            Bedingungswahl::Radius => {
                if punkte.is_empty() && geraden.is_empty() && !runde_formen.is_empty() {
                    runde_formen
                        .iter()
                        .map(|&f| {
                            let (m, r) = match f {
                                Skizzenform::Kreis { mitte, rand } => (mitte, rand),
                                Skizzenform::Bogen { mitte, anfang, .. } => (mitte, anfang),
                                Skizzenform::Linie { .. } => return None,
                            };
                            let (m, r) = (lage(m)?, lage(r)?);
                            Some(format!(
                                "radius {} = {}",
                                bezug(bild, f)?,
                                mass((r[0] - m[0]).hypot(r[1] - m[1]))
                            ))
                        })
                        .collect()
                } else {
                    return Some(Err(fehlt()
                        + t!(
                            "einen oder mehr Kreise und Bögen.",
                            "one or more circles and arcs."
                        )));
                }
            }
        };
        zeilen.map(Ok)
    };
    regel().unwrap_or_else(|| Err(fehlt()))
}

/// Abstand des Punkts `p` von der Geraden durch `a` und `b`.
fn abstand_gerade(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let n = u[0].hypot(u[1]);
    if n == 0.0 {
        v[0].hypot(v[1])
    } else {
        (u[0] * v[1] - u[1] * v[0]).abs() / n
    }
}

/// Die Zeile eines Elements mit umgeschaltetem `construction`.
#[must_use]
pub fn umgeschaltet(bild: &Skizzenbild, element: usize) -> Option<String> {
    let e = bild.elemente.get(element)?;
    let wort = match e.form {
        Skizzenform::Linie { .. } => "line",
        Skizzenform::Bogen { .. } => "arc",
        Skizzenform::Kreis { .. } => "circle",
    };
    let vorne = if e.konstruktion { "" } else { "construction " };
    Some(format!("{vorne}{wort} {}", bezug(bild, e.form)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{Skizzenelement, Skizzenpunkt};

    fn bild(punkte: &[(&str, [f64; 2])], linien: &[(usize, usize)]) -> Skizzenbild {
        Skizzenbild {
            punkte: punkte
                .iter()
                .enumerate()
                .map(|(i, (n, l))| Skizzenpunkt {
                    name: (*n).to_owned(),
                    lage: *l,
                    zeile: i,
                    frei: true,
                })
                .collect(),
            elemente: linien
                .iter()
                .enumerate()
                .map(|(i, &(anfang, ende))| Skizzenelement {
                    form: Skizzenform::Linie { anfang, ende },
                    konstruktion: false,
                    zeile: punkte.len() + i,
                    bestimmt: protokoll::Bestimmtheit::Frei,
                })
                .collect(),
            bedingungen: Vec::new(),
            konturen: Vec::new(),
            schwerpunkt: None,
            hauptachse: None,
            umgeklappt: None,
            abtastungen: Vec::new(),
            wege: Vec::new(),
            offen: false,
            anmerkungen: Vec::new(),
        }
    }

    #[test]
    fn linienzug_geschlossen_mit_lage() {
        let b = bild(&[("A", [0.0, 0.0])], &[]);
        let l = [[0.0, 0.0]];
        let anker = [
            Anker::Alt(0),
            Anker::Neu([40.0, 0.0]),
            Anker::Neu([40.0, 30.0]),
        ];
        let z = zeilen_fuer(Zeichenart::Linie, &anker, true, &b, &l, "mm", "mm");
        assert_eq!(
            z,
            [
                "point B 40, 0",
                "point C 40, 30",
                "line A B",
                "line B C",
                "line C A",
                "horizontal A B",
                "vertical B C",
            ]
        );
    }

    #[test]
    fn ursprung_wird_fester_punkt() {
        let b = bild(&[("A", [5.0, 5.0])], &[]);
        let l = [[5.0, 5.0]];
        assert_eq!(
            fange(&l, [0.1, -0.1], 0.5, 1.0, Some([1.0, 1.0])),
            Anker::Ursprung
        );
        assert_eq!(
            fange(&l, [5.1, 5.0], 0.5, 1.0, Some([1.0, 1.0])),
            Anker::Alt(0)
        );
        let anker = [Anker::Ursprung, Anker::Neu([10.0, 0.0])];
        let z = zeilen_fuer(Zeichenart::Linie, &anker, false, &b, &l, "mm", "mm");
        assert_eq!(
            z,
            [
                "point O 0, 0",
                "fix O = 0[mm], 0[mm]",
                "point B 10, 0",
                "line O B",
                "horizontal O B",
            ]
        );
        // „O“ ist schon vergeben: der nächste freie Name.
        let b = bild(&[("O", [5.0, 5.0])], &[]);
        let z = zeilen_fuer(
            Zeichenart::Punkt,
            &[Anker::Ursprung],
            false,
            &b,
            &l,
            "mm",
            "mm",
        );
        assert_eq!(z, ["point A 0, 0", "fix A = 0[mm], 0[mm]"]);
    }

    #[test]
    fn dreipunktbogen_mitte_und_richtung() {
        // Oberer Halbkreis von (10,0) nach (-10,0) über (0,10): gegen den Uhrzeiger.
        let (m, gegen) = dreipunktbogen([10.0, 0.0], [-10.0, 0.0], [0.0, 10.0]).unwrap();
        assert!(m[0].abs() < 1e-9 && m[1].abs() < 1e-9);
        assert!(gegen);
        // Über (0,-10): im Uhrzeigersinn.
        let (_, gegen) = dreipunktbogen([10.0, 0.0], [-10.0, 0.0], [0.0, -10.0]).unwrap();
        assert!(!gegen);
        assert!(dreipunktbogen([0.0, 0.0], [10.0, 0.0], [5.0, 0.0]).is_none());
    }

    #[test]
    fn bogen_aus_drei_klicks() {
        let b = bild(&[("A", [0.0, 0.0]), ("X", [10.0, -10.0])], &[]);
        let l: Vec<[f64; 2]> = b.punkte.iter().map(|p| p.lage).collect();
        // Von A nach (20,0) unten herum durch den vorhandenen Punkt X: gegen den Uhrzeiger.
        let anker = [Anker::Alt(0), Anker::Neu([20.0, 0.0]), Anker::Alt(1)];
        let z = zeilen_fuer(Zeichenart::Bogen, &anker, false, &b, &l, "mm", "mm");
        assert_eq!(
            z,
            ["point B 20, 0", "point C 10, 0", "arc C A B", "on X, C A B",]
        );
        // Oben herum über einen neuen Punkt: im Uhrzeigersinn, also im Text von B nach A;
        // kein `on`.
        let anker = [
            Anker::Alt(0),
            Anker::Neu([20.0, 0.0]),
            Anker::Neu([10.0, 10.0]),
        ];
        let z = zeilen_fuer(Zeichenart::Bogen, &anker, false, &b, &l, "mm", "mm");
        assert_eq!(z, ["point B 20, 0", "point C 10, 0", "arc C B A"]);
    }

    #[test]
    fn abstand_und_winkel_gemessen() {
        let b = bild(
            &[
                ("A", [0.0, 0.0]),
                ("B", [3.0, 4.0]),
                ("C", [0.0, 1.0]),
                ("D", [1.0, 1.0]),
            ],
            &[(0, 1), (2, 3)],
        );
        let l: Vec<[f64; 2]> = b.punkte.iter().map(|p| p.lage).collect();
        let zwei = Wahl {
            punkte: vec![0, 1],
            elemente: vec![],
        };
        assert_eq!(
            bedingung(Bedingungswahl::Abstand, &zwei, &b, &l, "mm", "mm"),
            Ok(vec!["distance A B = 5[mm]".to_owned()])
        );
        let linien = Wahl {
            punkte: vec![],
            elemente: vec![1, 0],
        };
        assert_eq!(
            bedingung(Bedingungswahl::Winkel, &linien, &b, &l, "mm", "mm"),
            Ok(vec!["angle C D, A B = 53.13[deg]".to_owned()])
        );
        assert!(bedingung(Bedingungswahl::Radius, &linien, &b, &l, "mm", "mm").is_err());
    }
}
