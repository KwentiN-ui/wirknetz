//! Freie rechtwinklige Verlegung im Raster für Linien zu Knoten, die nicht in ihrer Spalte
//! stehen ([`super::fest`]).
//!
//! Jede Linie wird im Raster von 10 Einheiten gesucht (A* mit Knickstrafe): nicht durch
//! Kästen, wenige Knicke. Linien desselben Netzes (sie enden an demselben geteilten Stift)
//! laufen billig auf Zellen, die das Netz schon belegt, und bilden so gemeinsame Stämme; wo
//! sich ein Stamm verzweigt, sitzt ein Knotenpunkt. Die Reihenfolge ist die der Verbindungen:
//! derselbe Text gibt dasselbe Bild.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use protokoll::{Kasten, Wegpunkt};

/// Rasterweite.
pub(super) const RASTER: f64 = 10.0;
/// Abstand, den eine Linie von einem Kasten hält.
const ABSTAND: f64 = 5.0;
/// Rand ums Bild, in dem Linien noch laufen dürfen.
const RAND_ZELLEN: i64 = 8;
/// Kosten eines Schritts, eines Schritts auf dem Stamm des eigenen Netzes, eines Knicks und
/// eines Schritts auf dem Stamm eines anderen Netzes (zusätzlich).
const SCHRITT: u32 = 10;
const STAMM: u32 = 9;
const KNICK: u32 = 15;
const FREMD: u32 = 8;
/// Wie viele Zustände eine Suche höchstens abarbeitet.
const ZUSTAENDE_HOECHSTENS: usize = 5_000;
/// Wie weit (in Zellen) eine Suche über das Rechteck um Start und Ziel hinausgeht.
const FENSTER: i64 = 8;

/// Von welcher Seite ein Ende eines Wegs den Kasten verlässt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Seite {
    Links,
    Rechts,
    Oben,
    Unten,
}

impl Seite {
    /// Die Seite des Kastens, an der der Punkt `p` liegt (die nächste).
    pub(super) fn von(k: &Kasten, p: Wegpunkt) -> Self {
        let d = [
            ((p.x - k.x).abs(), Self::Links),
            ((p.x - (k.x + k.breite)).abs(), Self::Rechts),
            ((p.y - k.y).abs(), Self::Oben),
            ((p.y - (k.y + k.hoehe)).abs(), Self::Unten),
        ];
        d.into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(Self::Rechts, |(_, s)| s)
    }
}

/// Eine Linie, die zu legen ist.
pub(super) struct Auftrag {
    pub(super) von: (Wegpunkt, Seite),
    pub(super) nach: (Wegpunkt, Seite),
    /// Netz: Linien mit demselben Netz bilden gemeinsame Stämme.
    pub(super) netz: usize,
    /// Ob am Stamm dieses Netzes eine Übergabe hängt.
    pub(super) uebergabe: bool,
}

/// Das Raster mit den gesperrten Zellen.
pub(super) struct Gitter {
    x0: f64,
    y0: f64,
    breite: i64,
    hoehe: i64,
    gesperrt: Vec<bool>,
    /// Je Zelle das Netz, das sie zuerst belegt hat.
    /// Je Zelle das Netz plus 1 (0: unbelegt).
    belegt: Vec<u32>,
    /// Puffer der Suche (Kosten, Vorgänger, Lauf, in dem der Eintrag gilt).
    kosten: Vec<u32>,
    vorher: Vec<u32>,
    stempel: Vec<u32>,
    lauf: u32,
}

impl Gitter {
    pub(super) fn neu(kaesten: &[Kasten], punkte: &[Wegpunkt]) -> Self {
        let mut min = (f64::MAX, f64::MAX);
        let mut max = (f64::MIN, f64::MIN);
        let mut nimm = |x: f64, y: f64| {
            min = (min.0.min(x), min.1.min(y));
            max = (max.0.max(x), max.1.max(y));
        };
        for k in kaesten {
            nimm(k.x, k.y);
            nimm(k.x + k.breite, k.y + k.hoehe);
        }
        for p in punkte {
            nimm(p.x, p.y);
        }
        if min.0 > max.0 {
            min = (0.0, 0.0);
            max = (0.0, 0.0);
        }
        let rand = RASTER * to_f64(RAND_ZELLEN);
        let x0 = ((min.0 - rand) / RASTER).floor() * RASTER;
        let y0 = ((min.1 - rand) / RASTER).floor() * RASTER;
        let breite = zelle(max.0 + rand - x0) + 1;
        let hoehe = zelle(max.1 + rand - y0) + 1;
        let mut g = Self {
            x0,
            y0,
            breite,
            hoehe,
            gesperrt: vec![false; usize::try_from(breite * hoehe).unwrap_or(0)],
            belegt: vec![0; usize::try_from(breite * hoehe).unwrap_or(0)],
            kosten: Vec::new(),
            vorher: Vec::new(),
            stempel: Vec::new(),
            lauf: 0,
        };
        for k in kaesten {
            g.sperre(k);
        }
        g
    }

    fn sperre(&mut self, k: &Kasten) {
        let (a, b) = (
            self.zelle_von(k.x - ABSTAND, k.y - ABSTAND),
            self.zelle_von(k.x + k.breite + ABSTAND, k.y + k.hoehe + ABSTAND),
        );
        for cy in a.1..=b.1 {
            for cx in a.0..=b.0 {
                let (wx, wy) = self.welt(cx, cy);
                if wx > k.x - ABSTAND
                    && wx < k.x + k.breite + ABSTAND
                    && wy > k.y - ABSTAND
                    && wy < k.y + k.hoehe + ABSTAND
                    && let Some(i) = self.index(cx, cy)
                    && let Some(z) = self.gesperrt.get_mut(i)
                {
                    *z = true;
                }
            }
        }
    }

    fn zelle_von(&self, x: f64, y: f64) -> (i64, i64) {
        (zelle(x - self.x0), zelle(y - self.y0))
    }

    fn welt(&self, cx: i64, cy: i64) -> (f64, f64) {
        (self.x0 + to_f64(cx) * RASTER, self.y0 + to_f64(cy) * RASTER)
    }

    fn index(&self, cx: i64, cy: i64) -> Option<usize> {
        if cx < 0 || cy < 0 || cx >= self.breite || cy >= self.hoehe {
            return None;
        }
        usize::try_from(cy * self.breite + cx).ok()
    }

    fn frei(&self, cx: i64, cy: i64) -> bool {
        self.index(cx, cy)
            .and_then(|i| self.gesperrt.get(i))
            .is_some_and(|g| !g)
    }

    /// Die Zelle, in die eine Linie aus `p` über `seite` zuerst eintritt: auf dem Raster, in
    /// Richtung der Seite, außerhalb des Abstands zum Kasten.
    fn austritt(&self, p: Wegpunkt, seite: Seite) -> (i64, i64) {
        let (mut cx, mut cy) = self.zelle_von(p.x, p.y);
        match seite {
            Seite::Links => cx = zelle_ab(p.x - ABSTAND - RASTER / 2.0, self.x0),
            Seite::Rechts => cx = zelle_auf(p.x + ABSTAND + RASTER / 2.0, self.x0),
            Seite::Oben => cy = zelle_ab(p.y - ABSTAND - RASTER / 2.0, self.y0),
            Seite::Unten => cy = zelle_auf(p.y + ABSTAND + RASTER / 2.0, self.y0),
        }
        (cx, cy)
    }
}

/// Zelle unter dem Maß (abgerundet auf das Raster).
fn zelle(m: f64) -> i64 {
    #[expect(clippy::cast_possible_truncation, reason = "Bildmaße sind klein")]
    let z = (m / RASTER).round() as i64;
    z
}

fn zelle_ab(x: f64, x0: f64) -> i64 {
    #[expect(clippy::cast_possible_truncation, reason = "Bildmaße sind klein")]
    let z = ((x - x0) / RASTER).floor() as i64;
    z
}

fn zelle_auf(x: f64, x0: f64) -> i64 {
    #[expect(clippy::cast_possible_truncation, reason = "Bildmaße sind klein")]
    let z = ((x - x0) / RASTER).ceil() as i64;
    z
}

fn to_f64(z: i64) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "Bildmaße sind klein")]
    let f = z as f64;
    f
}

/// Ergebnis: der Linienzug und die Zellen, die er durchläuft.
pub(super) struct Gelegt {
    pub(super) weg: Vec<Wegpunkt>,
    zellen: Vec<(i64, i64)>,
}

impl Gitter {
    /// Legt die Linie `a`; `None`, wenn kein Weg im Raster zu finden ist.
    pub(super) fn lege(&mut self, a: &Auftrag) -> Option<Gelegt> {
        let start = self.austritt(a.von.0, a.von.1);
        let ziel = self.austritt(a.nach.0, a.nach.1);
        let zellen = self.suche(start, ziel, a.netz);
        let zellen = zellen?;
        for &(cx, cy) in &zellen {
            if let Some(i) = self.index(cx, cy)
                && let Some(b) = self.belegt.get_mut(i)
                && *b == 0
            {
                *b = u32::try_from(a.netz + 1).unwrap_or(u32::MAX);
            }
        }
        let mut punkte = vec![a.von.0];
        let (sx, sy) = self.welt(start.0, start.1);
        // Vom Platz zur Startzelle: erst in Richtung der Seite, dann quer.
        match a.von.1 {
            Seite::Links | Seite::Rechts => {
                punkte.push(Wegpunkt {
                    x: sx,
                    y: a.von.0.y,
                });
            }
            Seite::Oben | Seite::Unten => {
                punkte.push(Wegpunkt {
                    x: a.von.0.x,
                    y: sy,
                });
            }
        }
        for &(cx, cy) in &zellen {
            let (x, y) = self.welt(cx, cy);
            punkte.push(Wegpunkt { x, y });
        }
        let (ex, ey) = self.welt(ziel.0, ziel.1);
        match a.nach.1 {
            Seite::Links | Seite::Rechts => {
                punkte.push(Wegpunkt {
                    x: ex,
                    y: a.nach.0.y,
                });
            }
            Seite::Oben | Seite::Unten => {
                punkte.push(Wegpunkt {
                    x: a.nach.0.x,
                    y: ey,
                });
            }
        }
        punkte.push(a.nach.0);
        Some(Gelegt {
            weg: vereinfache(&punkte),
            zellen,
        })
    }

    /// A* von `start` nach `ziel` (Zellen). Start und Ziel gelten als frei. Zustand ist die
    /// Zelle mit der Richtung, in der sie betreten wurde (4 = Start).
    #[expect(clippy::too_many_lines, reason = "eine Suche in einem Durchgang")]
    fn suche(
        &mut self,
        start: (i64, i64),
        ziel: (i64, i64),
        netz: usize,
    ) -> Option<Vec<(i64, i64)>> {
        const RICHTUNGEN: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let rest = |c: (i64, i64)| -> u32 {
            let d = (c.0 - ziel.0).unsigned_abs() + (c.1 - ziel.1).unsigned_abs();
            u32::try_from(d)
                .unwrap_or(u32::MAX / 16)
                .saturating_mul(SCHRITT)
        };
        let zahl = usize::try_from(self.breite * self.hoehe).ok()? * 5;
        // Die Puffer bleiben zwischen Suchen liegen; `stempel` sagt, welche Einträge gelten.
        if self.kosten.len() != zahl {
            self.kosten = vec![u32::MAX; zahl];
            self.vorher = vec![u32::MAX; zahl];
            self.stempel = vec![0; zahl];
            self.lauf = 0;
        }
        self.lauf += 1;
        let lauf = self.lauf;
        let mut halde: BinaryHeap<Reverse<(u32, Reverse<u32>, usize)>> = BinaryHeap::new();
        let s0 = self.index(start.0, start.1)? * 5 + 4;
        if let (Some(k), Some(st), Some(v)) = (
            self.kosten.get_mut(s0),
            self.stempel.get_mut(s0),
            self.vorher.get_mut(s0),
        ) {
            *k = 0;
            *st = lauf;
            *v = u32::MAX;
        }
        halde.push(Reverse((rest(start), Reverse(0), s0)));
        let (fx0, fx1) = (start.0.min(ziel.0) - FENSTER, start.0.max(ziel.0) + FENSTER);
        let (fy0, fy1) = (start.1.min(ziel.1) - FENSTER, start.1.max(ziel.1) + FENSTER);
        let mut abgearbeitet = 0_usize;
        while let Some(Reverse((_, Reverse(g), z))) = halde.pop() {
            if self.kosten.get(z).is_some_and(|&k| k < g) && self.stempel.get(z) == Some(&lauf) {
                continue;
            }
            let (zelle_nr, d) = (z / 5, z % 5);
            let (cx, cy) = (
                i64::try_from(zelle_nr).ok()? % self.breite,
                i64::try_from(zelle_nr).ok()? / self.breite,
            );
            if (cx, cy) == ziel {
                let mut weg = vec![(cx, cy)];
                let mut z = z;
                while let Some(&v) = self.vorher.get(z) {
                    if v == u32::MAX {
                        break;
                    }
                    let vi = usize::try_from(v).ok()? / 5;
                    weg.push((
                        i64::try_from(vi).ok()? % self.breite,
                        i64::try_from(vi).ok()? / self.breite,
                    ));
                    z = usize::try_from(v).ok()?;
                }
                weg.reverse();
                return Some(weg);
            }
            abgearbeitet += 1;
            if abgearbeitet > ZUSTAENDE_HOECHSTENS {
                return None;
            }
            for (nd, &(dx, dy)) in RICHTUNGEN.iter().enumerate() {
                let nz = (cx + dx, cy + dy);
                if nz.0 < fx0 || nz.0 > fx1 || nz.1 < fy0 || nz.1 > fy1 {
                    continue;
                }
                let Some(ni) = self.index(nz.0, nz.1) else {
                    continue;
                };
                if nz != ziel && nz != start && !self.frei(nz.0, nz.1) {
                    continue;
                }
                let mut k = g + match self.belegt.get(ni).copied().unwrap_or(0) {
                    0 => SCHRITT,
                    b if usize::try_from(b).is_ok_and(|b| b == netz + 1) => STAMM,
                    _ => SCHRITT + FREMD,
                };
                if d != 4 && d != nd {
                    k += KNICK;
                }
                let zn = ni * 5 + nd;
                let alt = if self.stempel.get(zn) == Some(&lauf) {
                    self.kosten.get(zn).copied().unwrap_or(0)
                } else {
                    u32::MAX
                };
                if k < alt {
                    if let (Some(a), Some(b), Some(c)) = (
                        self.kosten.get_mut(zn),
                        self.vorher.get_mut(zn),
                        self.stempel.get_mut(zn),
                    ) {
                        *a = k;
                        *b = u32::try_from(z).unwrap_or(u32::MAX);
                        *c = lauf;
                    }
                    halde.push(Reverse((k + rest(nz), Reverse(k), zn)));
                }
            }
        }
        None
    }

    /// Knotenpunkte: Zellen, in denen sich der Stamm eines Netzes verzweigt (mindestens drei
    /// Nachbarn in den Linien dieses Netzes).
    pub(super) fn abzweige(&self, linien: &[(usize, &Gelegt)]) -> Vec<(usize, Wegpunkt)> {
        type Zelle = (i64, i64);
        let mut nachbarn: BTreeMap<(usize, Zelle), Vec<Zelle>> = BTreeMap::new();
        for (netz, l) in linien {
            for paar in l.zellen.windows(2) {
                let [a, b] = paar else { continue };
                let e = nachbarn.entry((*netz, *a)).or_default();
                if !e.contains(b) {
                    e.push(*b);
                }
                let e = nachbarn.entry((*netz, *b)).or_default();
                if !e.contains(a) {
                    e.push(*a);
                }
            }
        }
        nachbarn
            .into_iter()
            .filter(|(_, n)| n.len() >= 3)
            .map(|((netz, c), _)| {
                let (x, y) = self.welt(c.0, c.1);
                (netz, Wegpunkt { x, y })
            })
            .collect()
    }
}

/// Entfernt doppelte Punkte und Punkte mitten auf einer Geraden.
fn vereinfache(p: &[Wegpunkt]) -> Vec<Wegpunkt> {
    let mut aus: Vec<Wegpunkt> = Vec::with_capacity(p.len());
    for &q in p {
        if aus
            .last()
            .is_some_and(|l| (l.x - q.x).abs() < 1e-6 && (l.y - q.y).abs() < 1e-6)
        {
            continue;
        }
        while aus.len() >= 2 {
            let (Some(&a), Some(&b)) = (aus.get(aus.len() - 2), aus.last()) else {
                break;
            };
            let waagrecht = (a.y - b.y).abs() < 1e-6 && (b.y - q.y).abs() < 1e-6;
            let senkrecht = (a.x - b.x).abs() < 1e-6 && (b.x - q.x).abs() < 1e-6;
            if waagrecht || senkrecht {
                aus.pop();
            } else {
                break;
            }
        }
        aus.push(q);
    }
    aus
}
