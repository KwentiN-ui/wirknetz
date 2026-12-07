//! Wege der Verbindungen im Bild einer Ebene (M18 B-2). Eine Verbindung ist eine gerade
//! Linie von Mitte zu Mitte, solange sie keinen fremden Kasten kreuzt. Sonst führt sie
//! waagrecht aus ihrem Kasten in einen freien senkrechten Gang, darin zur Höhe des anderen
//! Endes und waagrecht hinein. Die Lage setzt verbundene Elemente in dieselbe oder in
//! benachbarte Spalten; zwischen Spalten und neben jeder Spalte liegt ein freier Gang.
//!
//! Gesucht wird in einem Raster, damit der Aufwand je Verbindung nur von den Kästen in
//! ihrer Nähe abhängt. Ohne Zufall: gleiche Lage gibt gleiche Wege.

use std::collections::HashMap;

use protokoll::{Kasten, Wegpunkt};

/// Seitenlänge einer Zelle des Rasters.
const ZELLE: f64 = 200.0;
/// Abstand, den eine Linie von fremden Kästen hält.
const LUFT: f64 = 4.0;
/// Schrittweite bei der Suche nach einem freien Gang.
const SCHRITT: f64 = 4.0;
/// So weit neben die Kästen wird ein Gang für eine Verbindung in derselben Spalte gesucht.
const SEITLICH: f64 = 240.0;

type Punkt = (f64, f64);

fn mitte(k: &Kasten) -> Punkt {
    (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0)
}

fn zelle(z: f64) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "abgerundete Zellnummer einer endlichen Lage"
    )]
    let n = (z / ZELLE).floor() as i64;
    n
}

/// Kästen nach Zellen des Rasters.
struct Raster<'a> {
    kaesten: &'a [Kasten],
    zellen: HashMap<(i64, i64), Vec<usize>>,
}

impl<'a> Raster<'a> {
    fn neu(kaesten: &'a [Kasten]) -> Self {
        let mut zellen: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, k) in kaesten.iter().enumerate() {
            for zx in zelle(k.x - LUFT)..=zelle(k.x + k.breite + LUFT) {
                for zy in zelle(k.y - LUFT)..=zelle(k.y + k.hoehe + LUFT) {
                    zellen.entry((zx, zy)).or_default().push(i);
                }
            }
        }
        Self { kaesten, zellen }
    }

    /// Ob die Strecke `p`–`q` einen Kasten außer `a` und `b` trifft.
    fn trifft(&self, p: Punkt, q: Punkt, a: usize, b: usize) -> bool {
        let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
        let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
        for zx in zelle(x0)..=zelle(x1) {
            for zy in zelle(y0)..=zelle(y1) {
                let Some(liste) = self.zellen.get(&(zx, zy)) else {
                    continue;
                };
                for &i in liste {
                    if i != a
                        && i != b
                        && self.kaesten.get(i).is_some_and(|k| strecke_trifft(p, q, k))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Ob der Linienzug frei von fremden Kästen ist.
    fn frei(&self, zug: &[Punkt], a: usize, b: usize) -> bool {
        zug.windows(2).all(|w| match w {
            [p, q] => !self.trifft(*p, *q, a, b),
            _ => true,
        })
    }
}

/// Ob die Strecke `p`–`q` den um [`LUFT`] vergrößerten Kasten `k` trifft (Liang-Barsky).
fn strecke_trifft(p: Punkt, q: Punkt, k: &Kasten) -> bool {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let mut t0: f64 = 0.0;
    let mut t1: f64 = 1.0;
    let raender = [
        (-dx, p.0 - (k.x - LUFT)),
        (dx, (k.x + k.breite + LUFT) - p.0),
        (-dy, p.1 - (k.y - LUFT)),
        (dy, (k.y + k.hoehe + LUFT) - p.1),
    ];
    for (r, abstand) in raender {
        if r == 0.0 {
            if abstand < 0.0 {
                return false;
            }
        } else {
            let t = abstand / r;
            if r < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Mögliche Gänge, nach Vorrang: zwischen den Enden von der Mitte nach außen; liegen die
/// Enden übereinander, rechts und links neben ihren Kästen, nach außen.
fn gaenge(ka: &Kasten, kb: &Kasten) -> Vec<f64> {
    let links = (ka.x + ka.breite).min(kb.x + kb.breite);
    let rechts = ka.x.max(kb.x);
    let mut liste = Vec::new();
    if rechts - links > 2.0 * LUFT {
        // Die Kästen stehen nebeneinander: Gang dazwischen.
        let halb = f64::midpoint(links, rechts);
        let mut d = 0.0;
        while halb - d > links || halb + d < rechts {
            liste.push(halb + d);
            if d > 0.0 {
                liste.push(halb - d);
            }
            d += SCHRITT;
        }
        // Von Hand gelegt kann der Raum dazwischen belegt sein: auch außen herum.
        aussen(
            &mut liste,
            (ka.x + ka.breite).max(kb.x + kb.breite),
            ka.x.min(kb.x),
        );
    } else {
        // Übereinander (dieselbe Spalte): neben den Kästen.
        let rand_r = (ka.x + ka.breite).max(kb.x + kb.breite) + 2.0 * LUFT;
        let rand_l = ka.x.min(kb.x) - 2.0 * LUFT;
        let mut d = 0.0;
        while d <= SEITLICH {
            liste.push(rand_r + d);
            liste.push(rand_l - d);
            d += SCHRITT;
        }
    }
    liste
}

/// Gänge jenseits von `gross` und diesseits von `klein`, nach außen.
fn aussen(liste: &mut Vec<f64>, gross: f64, klein: f64) {
    let mut d = 0.0;
    while d <= SEITLICH {
        liste.push(gross + 2.0 * LUFT + d);
        liste.push(klein - 2.0 * LUFT - d);
        d += SCHRITT;
    }
}

/// Mögliche waagrechte Gänge (für Lagen von Hand, in denen die Enden nicht in Spalten
/// stehen): zwischen den Kästen, wenn sie übereinander Luft haben, sonst darüber und
/// darunter, nach außen.
fn gaenge_waagrecht(ka: &Kasten, kb: &Kasten) -> Vec<f64> {
    let oben = (ka.y + ka.hoehe).min(kb.y + kb.hoehe);
    let unten = ka.y.max(kb.y);
    let mut liste = Vec::new();
    if unten - oben > 2.0 * LUFT {
        let halb = f64::midpoint(oben, unten);
        let mut d = 0.0;
        while halb - d > oben || halb + d < unten {
            liste.push(halb + d);
            if d > 0.0 {
                liste.push(halb - d);
            }
            d += SCHRITT;
        }
        aussen(
            &mut liste,
            (ka.y + ka.hoehe).max(kb.y + kb.hoehe),
            ka.y.min(kb.y),
        );
    } else {
        let rand_u = (ka.y + ka.hoehe).max(kb.y + kb.hoehe) + 2.0 * LUFT;
        let rand_o = ka.y.min(kb.y) - 2.0 * LUFT;
        let mut d = 0.0;
        while d <= SEITLICH {
            liste.push(rand_u + d);
            liste.push(rand_o - d);
            d += SCHRITT;
        }
    }
    liste
}

/// Abstand zweier senkrechter Stücke im selben Gang, damit sie getrennt zu sehen sind.
const GETRENNT: f64 = 8.0;

/// Je Verbindung (Kästen `a`, `b`) die Zwischenpunkte; leer für die gerade Linie. Ein Gang
/// wird bevorzugt, in dem noch kein anderes senkrechtes Stück auf derselben Höhe liegt.
pub(crate) fn wege(kaesten: &[Kasten], kanten: &[(usize, usize)]) -> Vec<Vec<Wegpunkt>> {
    let raster = Raster::neu(kaesten);
    let mut belegt: Vec<(f64, f64, f64)> = Vec::new();
    let mut belegt_w: Vec<(f64, f64, f64)> = Vec::new();
    kanten
        .iter()
        .map(|&(a, b)| {
            let (Some(ka), Some(kb)) = (kaesten.get(a), kaesten.get(b)) else {
                return Vec::new();
            };
            let (von, nach) = (mitte(ka), mitte(kb));
            if !raster.trifft(von, nach, a, b) {
                return Vec::new();
            }
            let (y0, y1) = (von.1.min(nach.1), von.1.max(nach.1));
            let zug = |x: f64| [von, (x, von.1), (x, nach.1), nach];
            let frei_von_anderen = |x: f64| {
                !belegt
                    .iter()
                    .any(|&(ux, u0, u1)| (ux - x).abs() < GETRENNT && u0 <= y1 && y0 <= u1)
            };
            let kandidaten = gaenge(ka, kb);
            let gang = kandidaten
                .iter()
                .copied()
                .find(|&x| frei_von_anderen(x) && raster.frei(&zug(x), a, b))
                .or_else(|| {
                    kandidaten
                        .iter()
                        .copied()
                        .find(|&x| raster.frei(&zug(x), a, b))
                });
            if let Some(x) = gang {
                belegt.push((x, y0, y1));
                return vec![Wegpunkt { x, y: von.1 }, Wegpunkt { x, y: nach.1 }];
            }
            // Von Hand gelegt: senkrecht hinaus, waagrecht im Gang, senkrecht hinein.
            let zug_w = |y: f64| [von, (von.0, y), (nach.0, y), nach];
            let (x0, x1) = (von.0.min(nach.0), von.0.max(nach.0));
            let frei_w = |y: f64| {
                !belegt_w
                    .iter()
                    .any(|&(uy, u0, u1)| (uy - y).abs() < GETRENNT && u0 <= x1 && x0 <= u1)
            };
            let waagrecht = gaenge_waagrecht(ka, kb);
            if let Some(y) = waagrecht
                .iter()
                .copied()
                .find(|&y| frei_w(y) && raster.frei(&zug_w(y), a, b))
                .or_else(|| {
                    waagrecht
                        .iter()
                        .copied()
                        .find(|&y| raster.frei(&zug_w(y), a, b))
                })
            {
                belegt_w.push((y, x0, x1));
                return vec![Wegpunkt { x: von.0, y }, Wegpunkt { x: nach.0, y }];
            }
            // Kein freier Weg: lieber gerade als ein Umweg durch Kästen.
            Vec::new()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(x: f64, y: f64) -> Kasten {
        Kasten {
            x,
            y,
            breite: 100.0,
            hoehe: 40.0,
        }
    }

    #[test]
    fn gerade_wenn_frei_sonst_durch_einen_gang() {
        // Drei Kästen in einer Spalte; 0–2 liefe durch 1, 0–1 ist frei.
        let kaesten = [k(0.0, 0.0), k(0.0, 80.0), k(0.0, 160.0)];
        let w = wege(&kaesten, &[(0, 1), (0, 2)]);
        assert_eq!(w.first(), Some(&Vec::new()));
        let Some([p, q]) = w.get(1).map(Vec::as_slice) else {
            panic!("zwei Zwischenpunkte erwartet: {w:?}");
        };
        assert!(p.x > 100.0 && (p.x - q.x).abs() < 1e-9);
        let mitte = k(0.0, 80.0);
        assert!(!strecke_trifft((p.x, p.y), (q.x, q.y), &mitte));
    }
}
