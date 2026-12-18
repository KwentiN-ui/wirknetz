//! Was unter dem Zeiger liegt und was ein Rahmen umfasst, als reine Rechnung (die Formen
//! des Bilds nehmen keine Zeigerereignisse ab).

#![expect(
    clippy::many_single_char_names,
    reason = "Punkte und Koordinaten heißen wie in der Zeichnung"
)]

use std::f64::consts::TAU;

use protokoll::{Skizzenbild, Skizzenform};

use super::bild::{Masslinie, Teil, ZEICHEN_GROESSE, Zeichenmarke};
use super::geometrie::{Skizzenlage, laenge, sub, zur_skizze};
use crate::zeiger::{Kamera, Schirmpunkt};

/// Fangradius für Punkte in Pixeln.
pub const PUNKT_PX: f64 = 8.0;
/// Fangradius für Linien, Bögen und Kreise in Pixeln.
pub const LINIE_PX: f64 = 6.0;

/// Abstand von `p` zur Strecke `a`–`b`.
#[must_use]
pub fn abstand_strecke(p: Skizzenlage, a: Skizzenlage, b: Skizzenlage) -> f64 {
    let d = sub(b, a);
    let l2 = d[0] * d[0] + d[1] * d[1];
    if l2 <= 0.0 {
        return laenge(sub(p, a));
    }
    let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0);
    laenge(sub(p, [a[0] + t * d[0], a[1] + t * d[1]]))
}

/// Abstand von `p` zu einem Element (in der Einheit der Skizze).
#[must_use]
pub fn abstand_element(form: Skizzenform, l: &[Skizzenlage], p: Skizzenlage) -> Option<f64> {
    let q = |i: usize| l.get(i).copied();
    Some(match form {
        Skizzenform::Linie { anfang, ende } => abstand_strecke(p, q(anfang)?, q(ende)?),
        Skizzenform::Kreis { mitte, rand } => {
            let m = q(mitte)?;
            (laenge(sub(p, m)) - laenge(sub(q(rand)?, m))).abs()
        }
        Skizzenform::Bogen {
            mitte,
            anfang,
            ende,
        } => {
            let (m, a, e) = (q(mitte)?, q(anfang)?, q(ende)?);
            let winkel = |x: Skizzenlage| (x[1] - m[1]).atan2(x[0] - m[0]);
            let bis_ende = (winkel(e) - winkel(a)).rem_euclid(TAU);
            let bis_p = (winkel(p) - winkel(a)).rem_euclid(TAU);
            if bis_p <= bis_ende {
                (laenge(sub(p, m)) - laenge(sub(a, m))).abs()
            } else {
                laenge(sub(p, a)).min(laenge(sub(p, e)))
            }
        }
    })
}

/// Das Teil unter dem Zeiger `z`: zuerst Punkte, dann Maße und Zeichen, dann Elemente.
#[must_use]
pub fn treffer(
    b: &Skizzenbild,
    l: &[Skizzenlage],
    k: Kamera,
    masse: &[Masslinie],
    marken: &[Zeichenmarke],
    z: Schirmpunkt,
) -> Option<Teil> {
    // Abstände zählen auf dem Schirm: bei zwei Achseneinheiten ist `y` anders gestreckt.
    let streck = k.ystreck();
    let gestreckt = |q: Skizzenlage| [q[0], q[1] * streck];
    let l: Vec<Skizzenlage> = l.iter().map(|q| gestreckt(*q)).collect();
    let l = l.as_slice();
    let p = gestreckt(zur_skizze(k, z));
    let zoom = k.zoom().max(1e-12);
    let naechster = |it: &mut dyn Iterator<Item = (usize, f64)>, grenze: f64| {
        it.filter(|(_, d)| *d <= grenze)
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(i, _)| i)
    };
    if let Some(i) = naechster(
        &mut l.iter().enumerate().map(|(i, q)| (i, laenge(sub(*q, p)))),
        PUNKT_PX / zoom,
    ) {
        return Some(Teil::Punkt(i));
    }
    for m in masse.iter().rev() {
        let (mitte, hb, hh) = m.feld();
        if (z.x - mitte.x).abs() <= hb && (z.y - mitte.y).abs() <= hh {
            return Some(Teil::Bedingung(m.nr));
        }
    }
    for m in marken.iter().rev() {
        if z.x >= m.ort.x
            && z.x <= m.ort.x + ZEICHEN_GROESSE
            && z.y >= m.ort.y
            && z.y <= m.ort.y + ZEICHEN_GROESSE
        {
            return Some(Teil::Bedingung(m.nr));
        }
    }
    // Der Name eines Wegs wählt ihn (der Weg selbst liegt auf Elementen).
    if let Some(nr) = (0..b.wege.len()).find(|&nr| super::weg::trifft(b, l, k, nr, z)) {
        return Some(Teil::Weg(nr));
    }
    naechster(
        &mut b
            .elemente
            .iter()
            .enumerate()
            .filter_map(|(i, e)| Some((i, abstand_element(e.form, l, p)?))),
        LINIE_PX / zoom,
    )
    .map(Teil::Element)
}

/// Was ganz im Rahmen von `a` nach `e` (Schirm) liegt: Punkte und Elemente, deren Punkte
/// alle darin liegen.
#[must_use]
pub fn im_rahmen(b: &Skizzenbild, s: &[Schirmpunkt], a: Schirmpunkt, e: Schirmpunkt) -> Vec<Teil> {
    let (x0, x1) = (a.x.min(e.x), a.x.max(e.x));
    let (y0, y1) = (a.y.min(e.y), a.y.max(e.y));
    let drin = |i: usize| {
        s.get(i)
            .is_some_and(|q| (x0..=x1).contains(&q.x) && (y0..=y1).contains(&q.y))
    };
    let punkte = (0..b.punkte.len()).filter(|&i| drin(i)).map(Teil::Punkt);
    let elemente = b
        .elemente
        .iter()
        .enumerate()
        .filter(|(_, e)| e.form.punkte().iter().all(|&i| drin(i)))
        .map(|(i, _)| Teil::Element(i));
    punkte.chain(elemente).collect()
}

#[cfg(test)]
mod tests {
    use protokoll::{Bestimmtheit, Skizzenelement, Skizzenpunkt};

    use super::*;

    fn bild() -> (Skizzenbild, Vec<Skizzenlage>) {
        let l = vec![[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        let b = Skizzenbild {
            punkte: l
                .iter()
                .enumerate()
                .map(|(i, q)| Skizzenpunkt {
                    name: format!("P{i}"),
                    lage: *q,
                    zeile: i,
                    frei: true,
                })
                .collect(),
            elemente: vec![
                Skizzenelement {
                    form: Skizzenform::Linie { anfang: 0, ende: 1 },
                    konstruktion: false,
                    zeile: 3,
                    bestimmt: Bestimmtheit::Frei,
                },
                // Viertelbogen um P0 von P1 nach P2.
                Skizzenelement {
                    form: Skizzenform::Bogen {
                        mitte: 0,
                        anfang: 1,
                        ende: 2,
                    },
                    konstruktion: false,
                    zeile: 4,
                    bestimmt: Bestimmtheit::Frei,
                },
            ],
            bedingungen: Vec::new(),
            konturen: Vec::new(),
            schwerpunkt: None,
            hauptachse: None,
            umgeklappt: None,
            abtastungen: Vec::new(),
            wege: Vec::new(),
            offen: false,
            anmerkungen: Vec::new(),
        };
        (b, l)
    }

    #[test]
    fn bogen_nur_auf_seinem_stueck() {
        let (b, l) = bild();
        let Some(f) = b.elemente.get(1).map(|e| e.form) else {
            return;
        };
        let w = std::f64::consts::FRAC_PI_4;
        // Mitten auf dem Bogen.
        let auf = abstand_element(f, &l, [10.0 * w.cos(), 10.0 * w.sin()]);
        assert!(auf.is_some_and(|d| d < 1e-9));
        // Gegenüber, auf dem Kreis, aber nicht auf dem Bogen.
        let gegen = abstand_element(f, &l, [-10.0 * w.cos(), -10.0 * w.sin()]);
        assert!(gegen.is_some_and(|d| d > 5.0));
    }

    #[test]
    fn punkte_vor_linien() {
        let (b, l) = bild();
        // Zoom 4 um den Ursprung: Schirm = 4 · (x, −y), Fangweite 2 Einheiten.
        let k = Kamera::default().gezoomt(Schirmpunkt { x: 0.0, y: 0.0 }, 4.0);
        let am_punkt = Schirmpunkt { x: 36.0, y: 0.0 };
        assert_eq!(treffer(&b, &l, k, &[], &[], am_punkt), Some(Teil::Punkt(1)));
        let auf_linie = Schirmpunkt { x: 20.0, y: -4.0 };
        assert_eq!(
            treffer(&b, &l, k, &[], &[], auf_linie),
            Some(Teil::Element(0))
        );
        let frei = Schirmpunkt { x: 120.0, y: 120.0 };
        assert_eq!(treffer(&b, &l, k, &[], &[], frei), None);
    }
}
