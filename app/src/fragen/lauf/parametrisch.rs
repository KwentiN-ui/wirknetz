//! Das Feld für parametrische Verläufe: zwei Größen einer Laufgröße gegeneinander
//! aufgetragen (etwa `y` über `x` einer Bahn über `t`). Als reine Daten wie [`super::szene`]:
//! Pfad, Teilstriche und Lagen in Pixeln; die Ansicht setzt sie nur in SVG um.

use std::fmt::Write as _;

use crate::diagramm::achsen;

/// Rand links für Skala und Titel der y-Achse.
pub const LINKS: f64 = 70.0;
/// Rand oben.
pub const OBEN: f64 = 12.0;
/// Rand rechts.
pub const RECHTS: f64 = 24.0;
/// Platz unten für Skala und Titel der x-Achse.
pub const UNTEN: f64 = 46.0;

/// Die Achsen des Felds: Teilstriche in Pixeln mit Beschriftung.
#[derive(Debug, Clone, PartialEq)]
pub struct Paraszene {
    /// Breite des Felds.
    pub breite: f64,
    /// Höhe des Felds.
    pub hoehe: f64,
    /// Die Kurve als Pfad; Lücken unterbrechen sie.
    pub pfad: String,
    /// Teilstriche der x-Achse: (Pixelspalte, Text).
    pub x_achse: Vec<(f64, String)>,
    /// Teilstriche der y-Achse: (Pixelzeile, Text).
    pub y_achse: Vec<(f64, String)>,
    /// Pixelspalte von `x = 0`, wenn im Bild.
    pub null_x: Option<f64>,
    /// Pixelzeile von `y = 0`, wenn im Bild.
    pub null_y: Option<f64>,
    /// Beginn der Kurve in Pixeln.
    pub start: Option<(f64, f64)>,
    /// Ende der Kurve in Pixeln.
    pub ende: Option<(f64, f64)>,
    px: (f64, f64),
    py: (f64, f64),
    /// Die Punkte der Kurve in Pixeln mit ihrer Nummer in den Reihen (nur endliche).
    punkte: Vec<(usize, (f64, f64))>,
}

/// Der Punkt der Kurve, der einem Zeiger am nächsten liegt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Treffer {
    /// Nummer des Punkts davor in den Reihen.
    pub index: usize,
    /// Anteil auf dem Weg zum nächsten Punkt (0 bis 1).
    pub anteil: f64,
    /// Lage des Treffers in Pixeln.
    pub pixel: (f64, f64),
}

impl Paraszene {
    /// Der Punkt der Kurve nahe dem Zeiger bei `(x, y)` Pixeln: auf den Strecken zwischen
    /// benachbarten Punkten, nicht weiter als `reichweite` Pixel entfernt.
    #[must_use]
    pub fn naechster(&self, x: f64, y: f64, reichweite: f64) -> Option<Treffer> {
        let mut bester: Option<(f64, Treffer)> = None;
        let mut pruefe = |abstand: f64, t: Treffer| {
            if abstand <= reichweite && bester.is_none_or(|(a, _)| abstand < a) {
                bester = Some((abstand, t));
            }
        };
        for (&(i, a), &(j, b)) in self.punkte.iter().zip(self.punkte.iter().skip(1)) {
            if j != i + 1 {
                continue;
            }
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let laenge2 = dx * dx + dy * dy;
            let u = if laenge2 > 0.0 {
                (((x - a.0) * dx + (y - a.1) * dy) / laenge2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = (a.0 + u * dx, a.1 + u * dy);
            pruefe(
                (x - q.0).hypot(y - q.1),
                Treffer {
                    index: i,
                    anteil: u,
                    pixel: q,
                },
            );
        }
        // Ein einzelner Punkt (oder ein Punkt ohne Nachbarn) zählt auch.
        for (i, a) in &self.punkte {
            pruefe(
                (x - a.0).hypot(y - a.1),
                Treffer {
                    index: *i,
                    anteil: 0.0,
                    pixel: *a,
                },
            );
        }
        bester.map(|(_, t)| t)
    }

    /// Unterkante des Zeichenbereichs.
    #[must_use]
    pub fn unten(&self) -> f64 {
        self.hoehe - UNTEN
    }

    /// Rechter Rand des Zeichenbereichs.
    #[must_use]
    pub fn rechts(&self) -> f64 {
        self.breite - RECHTS
    }

    /// Pixellage eines Werts `(x, y)`.
    #[must_use]
    pub fn pixel(&self, x: f64, y: f64) -> (f64, f64) {
        (self.px.0 + self.px.1 * x, self.py.0 + self.py.1 * y)
    }
}

/// Kleinster und größter Wert der endlichen Paare, `None` ohne Paar.
fn grenzen(xs: &[f64], ys: &[f64]) -> Option<((f64, f64), (f64, f64))> {
    let mut aus: Option<((f64, f64), (f64, f64))> = None;
    for (x, y) in xs
        .iter()
        .zip(ys)
        .filter(|(x, y)| x.is_finite() && y.is_finite())
    {
        aus = Some(match aus {
            None => ((*x, *x), (*y, *y)),
            Some(((x0, x1), (y0, y1))) => ((x0.min(*x), x1.max(*x)), (y0.min(*y), y1.max(*y))),
        });
    }
    aus
}

/// Ein Bereich mit etwas Luft; ein Punkt (Breite null) wird zu einem Bereich um ihn.
fn mit_luft((lo, hi): (f64, f64)) -> (f64, f64) {
    if hi - lo <= f64::EPSILON * hi.abs().max(lo.abs()).max(1e-300) {
        let m = if lo.abs() > 1e-300 {
            0.5 * lo.abs()
        } else {
            1.0
        };
        return (lo - m, hi + m);
    }
    let luft = 0.05 * (hi - lo);
    (lo - luft, hi + luft)
}

/// Die Szene für `ys` über `xs` in einem Feld von `breite` mal `hoehe` Pixeln. Mit `gleich`
/// ist ein Pixel in x und y gleich viel Einheit (eine Bahn bleibt unverzerrt); das setzt
/// gleiche Einheiten voraus, darum bleibt es eine Wahl. `None` ohne ein endliches Paar.
#[must_use]
pub fn paraszene(
    xs: &[f64],
    ys: &[f64],
    breite: f64,
    hoehe: f64,
    gleich: bool,
) -> Option<Paraszene> {
    let (gx, gy) = grenzen(xs, ys)?;
    let (mut x0, mut x1) = mit_luft(gx);
    let (mut y0, mut y1) = mit_luft(gy);
    let b = (breite - LINKS - RECHTS).max(10.0);
    let h = (hoehe - OBEN - UNTEN).max(10.0);
    if gleich {
        // Die Einheit je Pixel der gröberen Achse gilt für beide, um die Mitte.
        let je_pixel = ((x1 - x0) / b).max((y1 - y0) / h);
        let (mx, my) = (f64::midpoint(x0, x1), f64::midpoint(y0, y1));
        (x0, x1) = (mx - je_pixel * b / 2.0, mx + je_pixel * b / 2.0);
        (y0, y1) = (my - je_pixel * h / 2.0, my + je_pixel * h / 2.0);
    }
    let sx = b / (x1 - x0);
    let sy = -h / (y1 - y0);
    // pixel = versatz + steigung * wert
    let px = (LINKS - sx * x0, sx);
    let py = (OBEN + h - sy * y0, sy);
    let umrechnen = |x: f64, y: f64| (px.0 + px.1 * x, py.0 + py.1 * y);
    let mut pfad = String::new();
    let mut neu = true;
    for (x, y) in xs.iter().zip(ys) {
        if !(x.is_finite() && y.is_finite()) {
            neu = true;
            continue;
        }
        let (a, c) = umrechnen(*x, *y);
        let _ = write!(pfad, "{}{a:.1},{c:.1} ", if neu { 'M' } else { 'L' });
        neu = false;
    }
    let endlich = || {
        xs.iter()
            .zip(ys)
            .filter(|(x, y)| x.is_finite() && y.is_finite())
    };
    let striche = |lo: f64, hi: f64| {
        achsen::linear(lo, hi)
            .into_iter()
            .filter(|t| t.wert >= lo && t.wert <= hi)
            .collect::<Vec<_>>()
    };
    Some(Paraszene {
        breite,
        hoehe,
        pfad: pfad.trim_end().to_owned(),
        x_achse: striche(x0, x1)
            .into_iter()
            .map(|t| (px.0 + px.1 * t.wert, crate::sprache::dezimal(&t.text)))
            .collect(),
        y_achse: striche(y0, y1)
            .into_iter()
            .map(|t| (py.0 + py.1 * t.wert, crate::sprache::dezimal(&t.text)))
            .collect(),
        null_x: (x0 < 0.0 && x1 > 0.0).then_some(px.0),
        null_y: (y0 < 0.0 && y1 > 0.0).then_some(py.0),
        punkte: xs
            .iter()
            .zip(ys)
            .enumerate()
            .filter(|(_, (x, y))| x.is_finite() && y.is_finite())
            .map(|(i, (x, y))| (i, umrechnen(*x, *y)))
            .collect(),
        start: endlich().next().map(|(x, y)| umrechnen(*x, *y)),
        ende: endlich().next_back().map(|(x, y)| umrechnen(*x, *y)),
        px,
        py,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bahn_im_feld() {
        let xs = [0.0, 1.0, 2.0, 3.0];
        let ys = [0.0, 1.0, 0.0, -1.0];
        let s = paraszene(&xs, &ys, 400.0, 300.0, false).expect("Szene");
        // Alle Punkte liegen im Zeichenbereich.
        for (x, y) in xs.iter().zip(&ys) {
            let (a, b) = s.pixel(*x, *y);
            assert!(a >= LINKS && a <= s.rechts(), "x {a}");
            assert!(b >= OBEN && b <= s.unten(), "y {b}");
        }
        // y wächst nach oben.
        assert!(s.pixel(0.0, 1.0).1 < s.pixel(0.0, 0.0).1);
        assert_eq!(s.pfad.matches('M').count(), 1);
        assert!(s.null_x.is_some() && s.null_y.is_some());
    }

    #[test]
    fn zeiger_findet_die_naechste_stelle() {
        let xs = [0.0, 10.0, 20.0];
        let ys = [0.0, 0.0, 0.0];
        let s = paraszene(&xs, &ys, 400.0, 300.0, false).expect("Szene");
        let (a, b) = s.pixel(5.0, 0.0);
        // Knapp daneben: trifft die Mitte der ersten Strecke.
        let t = s.naechster(a, b + 3.0, 10.0).expect("Treffer");
        assert_eq!(t.index, 0);
        assert!((t.anteil - 0.5).abs() < 1e-6);
        // Weit weg: kein Treffer.
        assert!(s.naechster(a, b + 100.0, 10.0).is_none());
    }

    #[test]
    fn gleicher_massstab() {
        let xs = [0.0, 10.0];
        let ys = [0.0, 1.0];
        let s = paraszene(&xs, &ys, 400.0, 300.0, true).expect("Szene");
        let (a0, b0) = s.pixel(0.0, 0.0);
        let (a1, b1) = s.pixel(1.0, 1.0);
        assert!(
            ((a1 - a0) - (b0 - b1)).abs() < 1e-9,
            "gleich viele Pixel je Einheit"
        );
    }

    #[test]
    fn luecken_und_leere() {
        let s =
            paraszene(&[0.0, 1.0, 2.0], &[0.0, f64::NAN, 1.0], 300.0, 200.0, false).expect("Szene");
        assert_eq!(s.pfad.matches('M').count(), 2);
        assert!(paraszene(&[f64::NAN], &[1.0], 300.0, 200.0, false).is_none());
        // Ein einzelner Punkt hat einen Bereich um sich.
        assert!(paraszene(&[2.0, 2.0], &[3.0, 3.0], 300.0, 200.0, false).is_some());
    }
}
