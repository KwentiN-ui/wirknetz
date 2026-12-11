//! Ziehen im Werkzeug: Die Oberfläche zieht einen Punkt, der Kern sucht die nächste Lage,
//! die alle Gleichungen des Werkzeugs erfüllt, und bewegt dabei den gezogenen Punkt so wenig
//! wie möglich vom Ziel weg (gewichtete Projektion mit kleinster Norm, Gauß-Newton).
//!
//! Größen des Modells, die in der Belegung keinen Wert haben (etwa die Wanddicke `t` in vier
//! Bemaßungen), sind beim Ziehen gemeinsame Unbekannte: Alle Zeilen, die sie nennen, bleiben
//! stehen, und die Größe folgt überall gleich. Ihr Start ist [`Groesse::start`] oder der an
//! der Zeichnung gemessene Wert.
//!
//! Ohne gezogenen Punkt ist Ziehen reines Lösen nahe der Zeichnung: Die Gleichungen, die das
//! Werkzeug selbst setzt (Lage im Ganzen), gelten dann mit, die Skizze bleibt, wo sie ist.

#![expect(
    clippy::many_single_char_names,
    reason = "Formeln mit Punkten wie in der Zeichnung"
)]
use crate::ausdruck::Ausdruck;
use crate::id::GroesseId;
use crate::modell::{Groesse, Inhalt, Modell};
use crate::rechnen::{Belegung, loese_linear};

use super::Werkzeugeintrag;
use super::skizze::{PunktNr, Skizze};

/// Gewicht der gezogenen Unbekannten gegenüber den anderen.
const GEWICHT: f64 = 1e12;
/// Höchstzahl der Schritte.
const SCHRITTE: usize = 60;
/// Ab diesem Rest (je Zeile durch die Norm ihrer Ableitung, in SI) gilt die Lage als gelöst.
const TOLERANZ: f64 = 1e-12;

/// Das Ergebnis des Ziehens: die inneren Größen und die Größen des Modells ohne Wert, die
/// das Ziehen mitbewegt hat, je in der Einheit der Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Gezogen {
    /// Die neuen Werte der inneren Größen, in der Reihenfolge von
    /// [`Werkzeugeintrag::groessen`].
    pub innen: Vec<f64>,
    /// Die Größen des Modells ohne Wert in der Belegung, mit ihrem Wert nach dem Ziehen, in
    /// der Reihenfolge der Kennungen.
    pub frei: Vec<(GroesseId, f64)>,
}

/// Eine Zeile der Gleichungen: Rest und Ableitungen nach allen Spalten.
type Zeile = (Ausdruck, Vec<Ausdruck>);

impl Werkzeugeintrag {
    /// Zieht die inneren Größen `gezogen` (Platz in [`Werkzeugeintrag::groessen`], Ziel in
    /// der Einheit der Größe) und gibt die neuen Werte zurück. `start` sind die Werte der
    /// inneren Größen vor dem Ziehen. Ist `gezogen` leer, löst es nur nahe `start` und hält
    /// die Lage im Ganzen. `None`, wenn keine Lage alle Gleichungen erfüllt.
    #[must_use]
    pub fn ziehe(
        &self,
        modell: &Modell,
        belegung: &Belegung,
        start: &[f64],
        gezogen: &[(usize, f64)],
    ) -> Option<Gezogen> {
        let n = self.groessen.len();
        if start.len() != n {
            return None;
        }
        let aussen = |g: GroesseId| belegung.wert(g);
        // Die Gleichungen. Beim Ziehen gelten die des Werkzeugs selbst (Lage im Ganzen,
        // feste Lage des Freien) nicht: Die Skizze darf sich als Ganzes mitbewegen.
        let mut gleichungen: Vec<Ausdruck> = Vec::new();
        let mut frei: Vec<GroesseId> = Vec::new();
        for (&b, zeile) in self.bloecke.iter().zip(&self.blockzeilen) {
            if zeile.is_none() && !gezogen.is_empty() {
                continue;
            }
            let Some(Inhalt::Gleichung { links, rechts }) =
                modell.block(b).map(super::super::modell::Block::inhalt)
            else {
                continue;
            };
            let rest = Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()));
            for g in rest.groessen() {
                if !self.groessen.contains(&g) && aussen(g).is_none() && !frei.contains(&g) {
                    frei.push(g);
                }
            }
            gleichungen.push(rest);
        }
        frei.sort_unstable();
        let spalten: Vec<GroesseId> = self
            .groessen
            .iter()
            .copied()
            .chain(frei.iter().copied())
            .collect();
        let zeilen: Vec<Zeile> = gleichungen
            .into_iter()
            .map(|rest| {
                let ableitungen = spalten.iter().map(|&g| rest.ableitung(g)).collect();
                (rest, ableitungen)
            })
            .collect();
        let mut x = start.to_vec();
        let mut gewicht = vec![1.0; spalten.len()];
        for &(i, ziel) in gezogen {
            *x.get_mut(i)? = ziel;
            *gewicht.get_mut(i)? = GEWICHT;
        }
        for &g in &frei {
            let gemessen = messe(&zeilen, &spalten, &x, g, modell, &aussen);
            x.push(gemessen);
        }
        let x = gauss_newton(&zeilen, &spalten, x, &gewicht, &aussen)?;
        Some(Gezogen {
            innen: x.get(..n)?.to_vec(),
            frei: frei.into_iter().zip(x.get(n..)?.iter().copied()).collect(),
        })
    }
}

/// Der Startwert einer Größe des Modells ohne Wert: [`Groesse::start`], sonst der Wert, mit
/// dem die erste Zeile, die sie nennt, an den Werten `x` aufgeht (Newton in dieser einen
/// Größe; die übrigen freien Größen stehen dabei auf 1).
fn messe(
    zeilen: &[Zeile],
    spalten: &[GroesseId],
    x: &[f64],
    g: GroesseId,
    modell: &Modell,
    aussen: &dyn Fn(GroesseId) -> Option<f64>,
) -> f64 {
    if let Some(s) = modell.groesse(g).and_then(Groesse::start) {
        return s;
    }
    let Some(k) = spalten.iter().position(|&h| h == g) else {
        return 1.0;
    };
    let mut t = 1.0;
    let Some((rest, ableitungen)) = zeilen.iter().find(|(r, _)| r.groessen().contains(&g)) else {
        return t;
    };
    for _ in 0..20 {
        let wert = |h: GroesseId| {
            if h == g {
                return Some(t);
            }
            match spalten.iter().position(|&s| s == h) {
                Some(i) => Some(x.get(i).copied().unwrap_or(1.0)),
                None => aussen(h),
            }
        };
        let (Some(r), Some(d)) = (
            rest.wert(&wert),
            ableitungen.get(k).and_then(|a| a.wert(&wert)),
        ) else {
            return t;
        };
        if !(r.is_finite() && d.is_finite()) || d == 0.0 {
            return t;
        }
        let schritt = r / d;
        t -= schritt;
        if schritt.abs() <= 1e-14 * t.abs().max(1.0) {
            break;
        }
    }
    t
}

/// Gewichtete Projektion mit kleinster Norm: (J W⁻¹ Jᵀ + λ) y = r, Δx = −W⁻¹ Jᵀ y, bis alle
/// Zeilen aufgehen.
fn gauss_newton(
    zeilen: &[Zeile],
    spalten: &[GroesseId],
    mut x: Vec<f64>,
    gewicht: &[f64],
    aussen: &dyn Fn(GroesseId) -> Option<f64>,
) -> Option<Vec<f64>> {
    for _ in 0..SCHRITTE {
        let wert = |g: GroesseId| {
            spalten
                .iter()
                .position(|&h| h == g)
                .and_then(|i| x.get(i).copied())
                .or_else(|| aussen(g))
        };
        let mut r = Vec::with_capacity(zeilen.len());
        let mut j = Vec::with_capacity(zeilen.len());
        for (rest, ableitungen) in zeilen {
            let reihe: Vec<f64> = ableitungen
                .iter()
                .map(|a| a.wert(&wert).filter(|v| v.is_finite()).unwrap_or(0.0))
                .collect();
            let norm = reihe.iter().map(|v| v * v).sum::<f64>().sqrt();
            let wert_rest = rest.wert(&wert).filter(|v| v.is_finite())?;
            if norm == 0.0 {
                continue;
            }
            r.push(wert_rest / norm);
            j.push(reihe.into_iter().map(|v| v / norm).collect::<Vec<f64>>());
        }
        if r.iter().all(|v| v.abs() < TOLERANZ) {
            return Some(x);
        }
        let m = r.len();
        let mut a = vec![vec![0.0; m]; m];
        for (zeile_a, ja) in a.iter_mut().zip(&j) {
            for (feld, jb) in zeile_a.iter_mut().zip(&j) {
                *feld = ja
                    .iter()
                    .zip(jb)
                    .zip(gewicht)
                    .map(|((p, q), w)| p * q / w)
                    .sum();
            }
        }
        for (k, zeile_a) in a.iter_mut().enumerate() {
            if let Some(d) = zeile_a.get_mut(k) {
                *d += 1e-15;
            }
        }
        let y = loese_linear(a, r)?;
        for (i, xi) in x.iter_mut().enumerate() {
            let w = gewicht.get(i).copied().unwrap_or(1.0);
            let schritt: f64 = j
                .iter()
                .zip(&y)
                .map(|(reihe, yk)| reihe.get(i).copied().unwrap_or(0.0) * yk)
                .sum();
            *xi -= schritt / w;
        }
    }
    None
}

/// Das Ergebnis des Ziehens in einer Skizze, siehe [`Skizze::ziehe`].
#[derive(Debug, Clone, PartialEq)]
pub struct Skizzenzug {
    /// Die neuen Lagen aller Punkte, in der Reihenfolge von [`Skizze::punkte`].
    pub punkte: Vec<[f64; 2]>,
    /// Die Größen des Modells ohne Wert, die das Ziehen mitbewegt hat (siehe
    /// [`Gezogen::frei`]).
    pub frei: Vec<(GroesseId, f64)>,
}

impl Skizze {
    /// Zieht den Punkt `zug.0` nach `zug.1` (Einheit der Skizze) und gibt die neuen Lagen
    /// aller Punkte zurück. Start ist die Zeichenlage. Ohne `zug` löst es nur nahe der
    /// Zeichnung und hält die Lage im Ganzen. `None`, wenn keine Lage alle Bedingungen
    /// erfüllt. Was sich geändert hat, schreibt
    /// [`crate::quelltext::Quelltext::setze_skizzenpunkte`] in den Text.
    #[must_use]
    pub fn ziehe(
        &self,
        modell: &Modell,
        eintrag: &Werkzeugeintrag,
        belegung: &Belegung,
        zug: Option<(PunktNr, [f64; 2])>,
    ) -> Option<Skizzenzug> {
        let start: Vec<f64> = eintrag
            .groessen
            .iter()
            .map(|&g| modell.groesse(g).and_then(Groesse::start).unwrap_or(0.0))
            .collect();
        let gezogen: Vec<(usize, f64)> = zug
            .map(|(punkt, ziel)| {
                let k = punkt.nummer();
                vec![(2 * k, ziel[0]), (2 * k + 1, ziel[1])]
            })
            .unwrap_or_default();
        let x = eintrag.ziehe(modell, belegung, &start, &gezogen)?;
        let punkte = (0..self.punkte().len())
            .map(|k| Some([*x.innen.get(2 * k)?, *x.innen.get(2 * k + 1)?]))
            .collect::<Option<Vec<_>>>()?;
        Some(Skizzenzug {
            punkte,
            frei: x.frei,
        })
    }
}
