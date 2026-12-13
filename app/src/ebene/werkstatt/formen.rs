//! Reine Rechnungen der Symbol-Werkstatt: Raster, Treffer, Griffe und jede Änderung am
//! Symbol als Funktion `Symbolbild → Symbolbild`. Das Feld reicht von −100 bis 100 in beiden
//! Richtungen, y nach unten; Punkte des Felds sind ganze Zahlen.

use protokoll::{Symbolbild, Symbolform, Symboltextstueck};

/// Ein Punkt des Felds.
pub type Feld = (i32, i32);

/// Raster beim Zeichnen, in Einheiten des Felds.
pub const RASTER: i32 = 10;
/// Halbe Breite des Ausschnitts: das Feld mit etwas Rand.
pub const SICHT: f64 = 115.0;
/// Seitenlänge der Zeichenfläche in Bildpunkten (fest, damit nichts gemessen werden muss).
pub const FLAECHE: f64 = 300.0;
/// Wie nah (in Einheiten des Felds) ein Griff, ein Platz oder eine Linie getroffen ist.
const NAH: f64 = 6.0;

/// Was gerade gezeichnet wird.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Werkzeug {
    /// Wählen, verschieben, Griffe ziehen.
    #[default]
    Waehlen,
    /// Rechteck aufziehen.
    Rechteck,
    /// Ellipse aufziehen.
    Ellipse,
    /// Linie aufziehen oder Klick für Klick.
    Linie,
    /// Vieleck Klick für Klick.
    Vieleck,
    /// Text an den Punkt setzen.
    Text,
    /// Den Platz des Anschlusses setzen (ein Klick ins Feld).
    Platz(String),
}

/// Was die Werkstatt eines Fensters behält (liegt im Ebenenstand, damit ein Sprachwechsel
/// es nicht verliert). Gibt es ihn, ist die Werkstatt offen.
#[derive(Debug, Clone, PartialEq)]
pub struct Werkstattstand {
    /// Das Werkzeug.
    pub werkzeug: Werkzeug,
    /// Die gewählten Formen, aufsteigend, ohne Doppelte.
    pub gewaehlt: Vec<usize>,
    /// Inhalt eines neuen Texts.
    pub text: String,
    /// Linie und Vieleck Klick für Klick: die bisher gesetzten Punkte.
    pub zug: Vec<Feld>,
    /// Das zuletzt gesendete Symbol und das Bild, auf dem es aufbaut: Schnelle Gesten
    /// (Pfeiltasten) bauen darauf auf, bis ein neues Bild kommt.
    pub gesendet: Option<(Symbolbild, protokoll::Rechenstand)>,
}

impl Default for Werkstattstand {
    fn default() -> Self {
        Self {
            werkzeug: Werkzeug::Waehlen,
            gewaehlt: Vec::new(),
            text: "{name}".to_owned(),
            zug: Vec::new(),
            gesendet: None,
        }
    }
}

impl Werkstattstand {
    /// Die genau eine gewählte Form (Griffe und Füllen gibt es nur bei einer).
    #[must_use]
    pub fn einzeln(&self) -> Option<usize> {
        match self.gewaehlt.as_slice() {
            [n] => Some(*n),
            _ => None,
        }
    }

    /// Das Symbol, auf dem die nächste Geste aufbaut: das gesendete, solange das Bild noch
    /// das alte ist, sonst das gezeigte.
    #[must_use]
    pub fn basis(&self, gezeigt: &Symbolbild, stand: &protokoll::Rechenstand) -> Symbolbild {
        match &self.gesendet {
            Some((s, bei)) if bei == stand => s.clone(),
            _ => gezeigt.clone(),
        }
    }

    /// Form `nr` zur Wahl dazu oder aus ihr heraus (Umschalt-Klick).
    pub fn umschalten(&mut self, nr: usize) {
        if let Some(i) = self.gewaehlt.iter().position(|n| *n == nr) {
            self.gewaehlt.remove(i);
        } else {
            self.gewaehlt.push(nr);
            self.gewaehlt.sort_unstable();
        }
    }
}

/// Auf das Raster gelegt und ins Feld geklemmt.
#[must_use]
pub fn rastere(v: f64) -> i32 {
    (-100 / RASTER..=100 / RASTER)
        .map(|k| k * RASTER)
        .min_by(|a, b| {
            (f64::from(*a) - v)
                .abs()
                .total_cmp(&(f64::from(*b) - v).abs())
        })
        .unwrap_or(0)
}

/// Bildpunkt der Zeichenfläche → Koordinaten des Felds (ohne Raster).
#[must_use]
pub fn im_feld(x: f64, y: f64) -> (f64, f64) {
    let f = 2.0 * SICHT / FLAECHE;
    (-SICHT + x * f, -SICHT + y * f)
}

/// Auf das Raster gelegt.
#[must_use]
pub fn gerastert((x, y): (f64, f64)) -> Feld {
    (rastere(x), rastere(y))
}

/// Was unter dem Zeiger liegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ziel {
    /// Griff `.0` der einzeln gewählten Form.
    Griff(usize),
    /// Der Platz eines Anschlusses.
    Platz(String),
    /// Eine Form (die vorderste).
    Form(usize),
    /// Nichts.
    Leer,
}

/// Was am Punkt `p` (Feld, ungerastert) liegt: zuerst ein Griff der einzeln gewählten
/// Form, dann ein Platz, dann die vorderste Form.
#[must_use]
pub fn ziel(symbol: &Symbolbild, einzeln: Option<usize>, p: (f64, f64)) -> Ziel {
    let nah = |q: Feld| abstand(p, q) <= NAH;
    if let Some(g) = einzeln
        .and_then(|n| symbol.formen.get(n))
        .and_then(|f| griffe(f).into_iter().position(nah))
    {
        return Ziel::Griff(g);
    }
    if let Some((name, _)) = symbol.plaetze.iter().rev().find(|(_, q)| nah(*q)) {
        return Ziel::Platz(name.clone());
    }
    symbol
        .formen
        .iter()
        .enumerate()
        .rev()
        .find(|(_, f)| trifft(f, p))
        .map_or(Ziel::Leer, |(n, _)| Ziel::Form(n))
}

fn abstand((x, y): (f64, f64), (qx, qy): Feld) -> f64 {
    (x - f64::from(qx)).hypot(y - f64::from(qy))
}

/// Abstand von `p` zur Strecke `von`–`bis`.
fn zur_strecke(p: (f64, f64), von: Feld, bis: Feld) -> f64 {
    let (ax, ay) = (f64::from(von.0), f64::from(von.1));
    let (dx, dy) = (f64::from(bis.0) - ax, f64::from(bis.1) - ay);
    let laenge = dx.mul_add(dx, dy * dy);
    let anteil = if laenge > 0.0 {
        ((p.0 - ax).mul_add(dx, (p.1 - ay) * dy) / laenge).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p.0 - anteil.mul_add(dx, ax)).hypot(p.1 - anteil.mul_add(dy, ay))
}

/// Ob `p` im Vieleck liegt (Strahl nach rechts).
fn im_vieleck(p: (f64, f64), punkte: &[Feld]) -> bool {
    let mut drin = false;
    let n = punkte.len();
    for i in 0..n {
        let (Some(a), Some(b)) = (punkte.get(i), punkte.get((i + n - 1) % n)) else {
            continue;
        };
        let (ax, ay, bx, by) = (
            f64::from(a.0),
            f64::from(a.1),
            f64::from(b.0),
            f64::from(b.1),
        );
        if (ay > p.1) != (by > p.1) && p.0 < (bx - ax) * (p.1 - ay) / (by - ay) + ax {
            drin = !drin;
        }
    }
    drin
}

/// Ob die Form am Punkt `p` liegt: Flächen auch innen (wie ein Klick auf das Bild), Linien
/// nah am Zug, Texte in ihrem Umriss.
#[must_use]
pub fn trifft(form: &Symbolform, p: (f64, f64)) -> bool {
    match form {
        Symbolform::Rechteck { .. } | Symbolform::Text { .. } => {
            let ((x0, y0), (x1, y1)) = umriss(form);
            p.0 >= f64::from(x0) - 2.0
                && p.0 <= f64::from(x1) + 2.0
                && p.1 >= f64::from(y0) - 2.0
                && p.1 <= f64::from(y1) + 2.0
        }
        Symbolform::Ellipse { mitte, rx, ry, .. } => {
            let rx = f64::from(*rx) + 2.0;
            let ry = f64::from(*ry) + 2.0;
            let dx = (p.0 - f64::from(mitte.0)) / rx;
            let dy = (p.1 - f64::from(mitte.1)) / ry;
            dx.mul_add(dx, dy * dy) <= 1.0
        }
        Symbolform::Linie { punkte } => punkte
            .windows(2)
            .any(|w| matches!(w, [a, b] if zur_strecke(p, *a, *b) <= NAH)),
        Symbolform::Vieleck { punkte, .. } => {
            im_vieleck(p, punkte)
                || punkte
                    .iter()
                    .zip(punkte.iter().cycle().skip(1))
                    .any(|(a, b)| zur_strecke(p, *a, *b) <= NAH)
        }
    }
}

/// Die Form um `d` verschoben; `None`, wenn ein Punkt das Feld verließe.
#[must_use]
pub fn verschoben(form: &Symbolform, (dx, dy): Feld) -> Option<Symbolform> {
    let p = |(x, y): Feld| {
        let (nx, ny) = (x + dx, y + dy);
        ((-100..=100).contains(&nx) && (-100..=100).contains(&ny)).then_some((nx, ny))
    };
    Some(match form {
        Symbolform::Rechteck { von, bis, gefuellt } => Symbolform::Rechteck {
            von: p(*von)?,
            bis: p(*bis)?,
            gefuellt: *gefuellt,
        },
        Symbolform::Ellipse {
            mitte,
            rx,
            ry,
            gefuellt,
        } => Symbolform::Ellipse {
            mitte: p(*mitte)?,
            rx: *rx,
            ry: *ry,
            gefuellt: *gefuellt,
        },
        Symbolform::Linie { punkte } => Symbolform::Linie {
            punkte: punkte.iter().map(|q| p(*q)).collect::<Option<_>>()?,
        },
        Symbolform::Vieleck { punkte, gefuellt } => Symbolform::Vieleck {
            punkte: punkte.iter().map(|q| p(*q)).collect::<Option<_>>()?,
            gefuellt: *gefuellt,
        },
        Symbolform::Text {
            mitte,
            hoehe,
            inhalt,
            stuecke,
        } => Symbolform::Text {
            mitte: p(*mitte)?,
            hoehe: *hoehe,
            inhalt: inhalt.clone(),
            stuecke: stuecke.clone(),
        },
    })
}

/// Umriss einer Form (links oben, rechts unten). Texte grob nach Zeichenzahl und Höhe.
#[must_use]
pub fn umriss(form: &Symbolform) -> (Feld, Feld) {
    let aus_punkten = |p: &[Feld]| {
        let x0 = p.iter().map(|q| q.0).min().unwrap_or(0);
        let x1 = p.iter().map(|q| q.0).max().unwrap_or(0);
        let y0 = p.iter().map(|q| q.1).min().unwrap_or(0);
        let y1 = p.iter().map(|q| q.1).max().unwrap_or(0);
        ((x0, y0), (x1, y1))
    };
    match form {
        Symbolform::Rechteck { von, bis, .. } => aus_punkten(&[*von, *bis]),
        Symbolform::Ellipse { mitte, rx, ry, .. } => {
            ((mitte.0 - rx, mitte.1 - ry), (mitte.0 + rx, mitte.1 + ry))
        }
        Symbolform::Linie { punkte } | Symbolform::Vieleck { punkte, .. } => aus_punkten(punkte),
        Symbolform::Text {
            mitte,
            hoehe,
            inhalt,
            ..
        } => {
            let n = i32::try_from(inhalt.chars().count()).unwrap_or(i32::MAX / 8);
            let halb = (n.saturating_mul(*hoehe) * 3 / 10).max(1);
            (
                (mitte.0 - halb, mitte.1 - hoehe / 2),
                (mitte.0 + halb, mitte.1 + hoehe / 2),
            )
        }
    }
}

/// Die Formen, die ganz im Rahmen von `a` bis `b` liegen.
#[must_use]
pub fn im_rahmen(symbol: &Symbolbild, a: Feld, b: Feld) -> Vec<usize> {
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    symbol
        .formen
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            let ((links, oben), (rechts, unten)) = umriss(f);
            links >= x0 && rechts <= x1 && oben >= y0 && unten <= y1
        })
        .map(|(nr, _)| nr)
        .collect()
}

/// Die Formen `nr` alle um `d` verschoben; `None`, wenn eine das Feld verließe.
#[must_use]
pub fn alle_verschoben(symbol: &Symbolbild, nr: &[usize], d: Feld) -> Option<Symbolbild> {
    let mut neu = symbol.clone();
    for &n in nr {
        let f = neu.formen.get_mut(n)?;
        *f = verschoben(f, d)?;
    }
    Some(neu)
}

/// Die Griffe einer Form: die Ecken von Rechteck und Ellipse (im Uhrzeigersinn ab oben
/// links), die Punkte von Linie und Vieleck; Text hat keine.
#[must_use]
pub fn griffe(form: &Symbolform) -> Vec<Feld> {
    match form {
        Symbolform::Rechteck { von, bis, .. } => {
            let (x0, x1) = (von.0.min(bis.0), von.0.max(bis.0));
            let (y0, y1) = (von.1.min(bis.1), von.1.max(bis.1));
            vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        }
        Symbolform::Ellipse { mitte, rx, ry, .. } => vec![
            (mitte.0 - rx, mitte.1 - ry),
            (mitte.0 + rx, mitte.1 - ry),
            (mitte.0 + rx, mitte.1 + ry),
            (mitte.0 - rx, mitte.1 + ry),
        ],
        Symbolform::Linie { punkte } | Symbolform::Vieleck { punkte, .. } => punkte.clone(),
        Symbolform::Text { .. } => Vec::new(),
    }
}

/// Die Form mit Griff `nr` auf `p`: Bei Rechteck und Ellipse bleibt die gegenüberliegende
/// Ecke stehen. `None`, wenn nichts mehr zu sehen wäre oder sich nichts ändert.
#[must_use]
pub fn mit_griff(form: &Symbolform, nr: usize, p: Feld) -> Option<Symbolform> {
    let ecken = griffe(form);
    if ecken.get(nr) == Some(&p) {
        return None;
    }
    match form {
        Symbolform::Rechteck { gefuellt, .. } => {
            let gegen = *ecken.get((nr + 2) % 4)?;
            (gegen.0 != p.0 && gegen.1 != p.1).then_some(Symbolform::Rechteck {
                von: (gegen.0.min(p.0), gegen.1.min(p.1)),
                bis: (gegen.0.max(p.0), gegen.1.max(p.1)),
                gefuellt: *gefuellt,
            })
        }
        Symbolform::Ellipse { gefuellt, .. } => {
            let gegen = *ecken.get((nr + 2) % 4)?;
            let (rx, ry) = ((gegen.0 - p.0).abs() / 2, (gegen.1 - p.1).abs() / 2);
            (rx > 0 && ry > 0).then_some(Symbolform::Ellipse {
                mitte: (i32::midpoint(gegen.0, p.0), i32::midpoint(gegen.1, p.1)),
                rx,
                ry,
                gefuellt: *gefuellt,
            })
        }
        Symbolform::Linie { punkte } => {
            let mut punkte = punkte.clone();
            *punkte.get_mut(nr)? = p;
            Some(Symbolform::Linie { punkte })
        }
        Symbolform::Vieleck { punkte, gefuellt } => {
            let mut punkte = punkte.clone();
            *punkte.get_mut(nr)? = p;
            Some(Symbolform::Vieleck {
                punkte,
                gefuellt: *gefuellt,
            })
        }
        Symbolform::Text { .. } => None,
    }
}

/// Ein Zug aus den geklickten Punkten: Linie ab zwei, Vieleck ab drei Punkten.
#[must_use]
pub fn zug(werkzeug: &Werkzeug, punkte: &[Feld]) -> Option<Symbolform> {
    match werkzeug {
        Werkzeug::Linie if punkte.len() >= 2 => Some(Symbolform::Linie {
            punkte: punkte.to_vec(),
        }),
        Werkzeug::Vieleck if punkte.len() >= 3 => Some(Symbolform::Vieleck {
            punkte: punkte.to_vec(),
            gefuellt: false,
        }),
        _ => None,
    }
}

/// Eine neue Form aus zwei Punkten nach dem Werkzeug; `None`, wenn sie nichts zeigte.
#[must_use]
pub fn neue_form(werkzeug: &Werkzeug, a: Feld, b: Feld, text: &str) -> Option<Symbolform> {
    match werkzeug {
        Werkzeug::Rechteck => (a.0 != b.0 && a.1 != b.1).then_some(Symbolform::Rechteck {
            von: (a.0.min(b.0), a.1.min(b.1)),
            bis: (a.0.max(b.0), a.1.max(b.1)),
            gefuellt: false,
        }),
        Werkzeug::Ellipse => {
            let (rx, ry) = ((a.0 - b.0).abs() / 2, (a.1 - b.1).abs() / 2);
            (rx > 0 && ry > 0).then_some(Symbolform::Ellipse {
                mitte: (i32::midpoint(a.0, b.0), i32::midpoint(a.1, b.1)),
                rx,
                ry,
                gefuellt: false,
            })
        }
        Werkzeug::Linie => (a != b).then(|| Symbolform::Linie { punkte: vec![a, b] }),
        Werkzeug::Text => {
            let inhalt = if text.trim().is_empty() {
                "{name}".to_owned()
            } else {
                text.to_owned()
            };
            Some(Symbolform::Text {
                mitte: b,
                hoehe: 24,
                stuecke: stuecke(&inhalt),
                inhalt,
            })
        }
        Werkzeug::Waehlen | Werkzeug::Vieleck | Werkzeug::Platz(_) => None,
    }
}

/// Die Stücke eines Texts: `{name}`, `{component}`, `{x}` und fester Text dazwischen.
#[must_use]
pub fn stuecke(inhalt: &str) -> Vec<Symboltextstueck> {
    let mut aus = Vec::new();
    let mut rest = inhalt;
    while let Some(a) = rest.find('{') {
        let Some(e) = rest.get(a..).and_then(|r| r.find('}')).map(|e| a + e) else {
            break;
        };
        if a > 0 {
            aus.push(Symboltextstueck::Fest(
                rest.get(..a).unwrap_or_default().to_owned(),
            ));
        }
        let name = rest.get(a + 1..e).unwrap_or_default();
        aus.push(match name {
            "name" => Symboltextstueck::Name,
            "component" => Symboltextstueck::Baustein,
            g => Symboltextstueck::Groesse(g.to_owned()),
        });
        rest = rest.get(e + 1..).unwrap_or_default();
    }
    if !rest.is_empty() {
        aus.push(Symboltextstueck::Fest(rest.to_owned()));
    }
    aus
}

/// Ob eine Form sich füllen lässt.
#[must_use]
pub const fn fuellbar(form: &Symbolform) -> bool {
    matches!(
        form,
        Symbolform::Rechteck { .. } | Symbolform::Ellipse { .. } | Symbolform::Vieleck { .. }
    )
}

/// Ob eine Form gefüllt ist.
#[must_use]
pub const fn ist_gefuellt(form: &Symbolform) -> bool {
    matches!(
        form,
        Symbolform::Rechteck { gefuellt: true, .. }
            | Symbolform::Ellipse { gefuellt: true, .. }
            | Symbolform::Vieleck { gefuellt: true, .. }
    )
}

/// Die Formen `nr` gefüllt oder (`an` falsch) nicht.
pub fn fuelle(s: &mut Symbolbild, nr: &[usize], an: bool) {
    for &n in nr {
        if let Some(
            Symbolform::Rechteck { gefuellt, .. }
            | Symbolform::Ellipse { gefuellt, .. }
            | Symbolform::Vieleck { gefuellt, .. },
        ) = s.formen.get_mut(n)
        {
            *gefuellt = an;
        }
    }
}

/// Die Formen `nr` entfernt.
pub fn entferne(s: &mut Symbolbild, nr: &[usize]) {
    let mut i = 0;
    s.formen.retain(|_| {
        let bleibt = !nr.contains(&i);
        i += 1;
        bleibt
    });
}

/// Die Formen `nr` nach vorn (ans Ende) oder nach hinten (an den Anfang), untereinander in
/// ihrer Reihenfolge. Gibt die neuen Nummern der verschobenen Formen.
pub fn reihe(s: &mut Symbolbild, nr: &[usize], vorn: bool) -> Vec<usize> {
    let (mut wahl, mut rest) = (Vec::new(), Vec::new());
    for (i, f) in std::mem::take(&mut s.formen).into_iter().enumerate() {
        if nr.contains(&i) {
            wahl.push(f);
        } else {
            rest.push(f);
        }
    }
    let (anzahl, ende) = (wahl.len(), wahl.len() + rest.len());
    s.formen = if vorn {
        rest.into_iter().chain(wahl).collect()
    } else {
        wahl.into_iter().chain(rest).collect()
    };
    if vorn {
        (ende - anzahl..ende).collect()
    } else {
        (0..anzahl).collect()
    }
}

/// Kopie der Formen `nr`, gemeinsam um zwei Raster versetzt (in die erste Richtung, in der
/// alle im Feld bleiben), vorn angehängt. Gibt die Nummern der Kopien; `None`, wenn jede
/// Kopie das Feld verließe.
pub fn kopiere(s: &mut Symbolbild, nr: &[usize]) -> Option<Vec<usize>> {
    let kopie = [
        (2, 2),
        (-2, -2),
        (2, -2),
        (-2, 2),
        (2, 0),
        (-2, 0),
        (0, 2),
        (0, -2),
    ]
    .into_iter()
    .find_map(|(x, y)| {
        nr.iter()
            .map(|n| {
                s.formen
                    .get(*n)
                    .and_then(|f| verschoben(f, (x * RASTER, y * RASTER)))
            })
            .collect::<Option<Vec<_>>>()
    })?;
    let anfang = s.formen.len();
    s.formen.extend(kopie);
    Some((anfang..s.formen.len()).collect())
}

/// Den Platz des Anschlusses `name` auf `p` setzen.
pub fn setze_platz(s: &mut Symbolbild, name: &str, p: Feld) {
    s.plaetze.retain(|(n, _)| n != name);
    s.plaetze.push((name.to_owned(), p));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rechteck() -> Symbolform {
        Symbolform::Rechteck {
            von: (-50, -20),
            bis: (50, 20),
            gefuellt: false,
        }
    }

    #[test]
    fn raster_und_feld() {
        assert_eq!(rastere(14.9), 10);
        assert_eq!(rastere(-15.1), -20);
        assert_eq!(rastere(500.0), 100);
        assert_eq!(gerastert(im_feld(150.0, 0.0)), (0, -100));
        assert_eq!(gerastert(im_feld(FLAECHE, FLAECHE)), (100, 100));
    }

    #[test]
    fn treffer_griff_vor_platz_vor_form() {
        let symbol = Symbolbild {
            formen: vec![
                rechteck(),
                Symbolform::Linie {
                    punkte: vec![(-100, 60), (100, 60)],
                },
            ],
            plaetze: vec![("Q".into(), (-50, 0))],
        };
        assert_eq!(ziel(&symbol, Some(0), (-49.0, -19.0)), Ziel::Griff(0));
        assert_eq!(ziel(&symbol, None, (-49.0, -19.0)), Ziel::Form(0));
        assert_eq!(ziel(&symbol, None, (-51.0, 1.0)), Ziel::Platz("Q".into()));
        assert_eq!(ziel(&symbol, None, (0.0, 0.0)), Ziel::Form(0));
        assert_eq!(ziel(&symbol, None, (30.0, 62.0)), Ziel::Form(1));
        assert_eq!(ziel(&symbol, None, (30.0, 80.0)), Ziel::Leer);
    }

    #[test]
    fn griffe_halten_die_gegenecke() {
        let f = rechteck();
        assert_eq!(
            mit_griff(&f, 2, (80, 40)),
            Some(Symbolform::Rechteck {
                von: (-50, -20),
                bis: (80, 40),
                gefuellt: false
            })
        );
        assert_eq!(mit_griff(&f, 2, (50, 20)), None, "nichts geändert");
        assert_eq!(mit_griff(&f, 2, (-50, 40)), None, "nichts zu sehen");
    }

    #[test]
    fn verschieben_bleibt_im_feld() {
        let s = Symbolbild {
            formen: vec![rechteck()],
            plaetze: Vec::new(),
        };
        assert!(alle_verschoben(&s, &[0], (50, 0)).is_some());
        assert!(alle_verschoben(&s, &[0], (60, 0)).is_none());
    }

    #[test]
    fn reihe_kopie_entfernen() {
        let text = neue_form(&Werkzeug::Text, (0, 0), (0, 30), "T = {T}");
        let mut s = Symbolbild {
            formen: [Some(rechteck()), text].into_iter().flatten().collect(),
            plaetze: Vec::new(),
        };
        assert_eq!(reihe(&mut s, &[0], true), vec![1]);
        assert!(matches!(s.formen.get(1), Some(Symbolform::Rechteck { .. })));
        assert_eq!(kopiere(&mut s, &[1]), Some(vec![2]));
        entferne(&mut s, &[0, 2]);
        assert_eq!(s.formen, vec![rechteck()]);
    }

    #[test]
    fn stuecke_eines_texts() {
        assert_eq!(
            stuecke("{name}: T = {T}"),
            vec![
                Symboltextstueck::Name,
                Symboltextstueck::Fest(": T = ".into()),
                Symboltextstueck::Groesse("T".into()),
            ]
        );
    }
}
