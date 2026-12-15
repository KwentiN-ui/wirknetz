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
    /// Wie viele der ersten inneren Größen die Lage bestimmen (Koordinaten der Punkte).
    fn lagespalten(&self) -> usize {
        match &self.block {
            super::Werkzeugblock::Skizze(s) => 2 * s.punkte().len(),
            #[cfg(test)]
            super::Werkzeugblock::Probe(_) => 0,
        }
    }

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
        // Erst nur die Zeilen der Geometrie (Punkte und gemeinsame Größen): Sie bestimmen die
        // Lage. Die abgeleiteten inneren Größen (Fläche, Momente, ...) hängen explizit an der
        // Lage und würden den Newtonschritt weit weg von der Lösung verzerren. Danach gelten
        // alle Zeilen mit festgehaltener Lage, was für jene Größen ein Schritt ist.
        let lage = self.lagespalten();
        let geometrie: Vec<Zeile> = zeilen
            .iter()
            .filter(|(rest, _)| {
                rest.groessen().iter().all(|g| {
                    spalten
                        .iter()
                        .position(|h| h == g)
                        .is_none_or(|i| i < lage || i >= n)
                })
            })
            .cloned()
            .collect();
        let x = if geometrie.len() < zeilen.len() {
            let mut x = gauss_newton(&geometrie, &spalten, x, &gewicht, &aussen)?;
            abgeleitete_nacheinander(&zeilen, &spalten, &mut x, lage, n, &aussen);
            let mut fest = gewicht.clone();
            for (i, w) in fest.iter_mut().enumerate() {
                if i < lage || i >= n {
                    *w = GEWICHT;
                }
            }
            gauss_newton(&zeilen, &spalten, x, &fest, &aussen)?
        } else {
            gauss_newton(&zeilen, &spalten, x, &gewicht, &aussen)?
        };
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

/// Setzt die abgeleiteten inneren Größen (Spalten `lage..n`) der Reihe nach aus ihren Zeilen:
/// Jede Zeile bestimmt die erste noch freie Größe, die sie nennt (Newton in dieser einen
/// Größe, bei Lage und übrigen Größen wie sie sind). Die Zeilen stehen in Abhängigkeits-
/// reihenfolge; zwei Durchgänge fangen den Rest ab.
fn abgeleitete_nacheinander(
    zeilen: &[Zeile],
    spalten: &[GroesseId],
    x: &mut [f64],
    lage: usize,
    n: usize,
    aussen: &dyn Fn(GroesseId) -> Option<f64>,
) {
    let mut zuordnung: Vec<Option<usize>> = vec![None; zeilen.len()];
    let mut vergeben = vec![false; n];
    for (z, (rest, _)) in zeilen.iter().enumerate() {
        let genannt = rest.groessen();
        let Some(c) = (lage..n).find(|&c| {
            !vergeben.get(c).copied().unwrap_or(true)
                && spalten.get(c).is_some_and(|g| genannt.contains(g))
        }) else {
            continue;
        };
        if let Some(v) = vergeben.get_mut(c) {
            *v = true;
        }
        if let Some(slot) = zuordnung.get_mut(z) {
            *slot = Some(c);
        }
    }
    for _ in 0..2 {
        for (z, (rest, ableitungen)) in zeilen.iter().enumerate() {
            let Some(c) = zuordnung.get(z).copied().flatten() else {
                continue;
            };
            for _ in 0..8 {
                let wert = |g: GroesseId| {
                    spalten
                        .iter()
                        .position(|&h| h == g)
                        .and_then(|i| x.get(i).copied())
                        .or_else(|| aussen(g))
                };
                let (Some(r), Some(d)) = (
                    rest.wert(&wert).filter(|v| v.is_finite()),
                    ableitungen
                        .get(c)
                        .and_then(|a| a.wert(&wert))
                        .filter(|v| v.is_finite() && *v != 0.0),
                ) else {
                    break;
                };
                let Some(xc) = x.get_mut(c) else {
                    break;
                };
                let schritt = r / d;
                *xc -= schritt;
                if schritt.abs() <= 1e-14 * xc.abs().max(1.0) {
                    break;
                }
            }
        }
    }
}

/// Gewichtete Projektion mit kleinster Norm: (J W⁻¹ Jᵀ + λ) y = r, Δx = −W⁻¹ Jᵀ y, bis alle
/// Zeilen aufgehen. Jede Zeile wird durch die gewichtete Norm ihrer Ableitung geteilt (ihr
/// Rest ist dann die Länge des Schritts, der sie schließt, unabhängig vom Maßstab der Größen),
/// und der Schritt wird gedämpft, wenn er den Rest nicht senkt.
#[expect(
    clippy::too_many_lines,
    reason = "ein Newtonschritt mit Dämpfung und Abbruch"
)]
fn gauss_newton(
    zeilen: &[Zeile],
    spalten: &[GroesseId],
    mut x: Vec<f64>,
    gewicht: &[f64],
    aussen: &dyn Fn(GroesseId) -> Option<f64>,
) -> Option<Vec<f64>> {
    let rest_bei = |x: &[f64], normen: &[f64]| -> Option<Vec<f64>> {
        let wert = |g: GroesseId| {
            spalten
                .iter()
                .position(|&h| h == g)
                .and_then(|i| x.get(i).copied())
                .or_else(|| aussen(g))
        };
        let mut r = Vec::with_capacity(zeilen.len());
        for ((rest, _), &n) in zeilen.iter().zip(normen) {
            if n == 0.0 {
                continue;
            }
            r.push(rest.wert(&wert).filter(|v| v.is_finite())? / n);
        }
        Some(r)
    };
    for _ in 0..SCHRITTE {
        let wert = |g: GroesseId| {
            spalten
                .iter()
                .position(|&h| h == g)
                .and_then(|i| x.get(i).copied())
                .or_else(|| aussen(g))
        };
        let mut normen = Vec::with_capacity(zeilen.len());
        let mut j = Vec::with_capacity(zeilen.len());
        for (_, ableitungen) in zeilen {
            let reihe: Vec<f64> = ableitungen
                .iter()
                .map(|a| a.wert(&wert).filter(|v| v.is_finite()).unwrap_or(0.0))
                .collect();
            let norm = reihe
                .iter()
                .zip(gewicht)
                .map(|(v, w)| v * v / w)
                .sum::<f64>()
                .sqrt();
            normen.push(norm);
            if norm != 0.0 {
                j.push(reihe.into_iter().map(|v| v / norm).collect::<Vec<f64>>());
            }
        }
        let r = rest_bei(&x, &normen)?;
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
                *d += 1e-12 * *d + 1e-300;
            }
        }
        let y = loese_linear(a, r.clone())?;
        let schritt: Vec<f64> = (0..x.len())
            .map(|i| {
                let w = gewicht.get(i).copied().unwrap_or(1.0);
                let d: f64 = j
                    .iter()
                    .zip(&y)
                    .map(|(reihe, yk)| reihe.get(i).copied().unwrap_or(0.0) * yk)
                    .sum();
                -d / w
            })
            .collect();
        // Schrittweite halbieren, bis der Rest sinkt: Weit weg von der Lösung schießt der
        // volle Newtonschritt sonst über.
        let alt = quadratsumme(&r);
        let mut alpha = 1.0;
        let mut neu = x.clone();
        let mut gut = false;
        for _ in 0..30 {
            for ((n, &x0), &d) in neu.iter_mut().zip(&x).zip(&schritt) {
                *n = x0 + alpha * d;
            }
            if let Some(rn) = rest_bei(&neu, &normen)
                && quadratsumme(&rn) < alt
            {
                gut = true;
                break;
            }
            alpha *= 0.5;
        }
        if !gut {
            // Kein Abstieg: der volle Schritt (die Lösung kann hinter einem Sattel liegen).
            for ((n, &x0), &d) in neu.iter_mut().zip(&x).zip(&schritt) {
                *n = x0 + d;
            }
        }
        // Der Maßstab der Größen ist frei (Fläche 1e8, Länge 1): am Ende gilt der Schritt
        // relativ zum Wert, nicht der absolute Rest. Im Rundungsrauschen findet die Dämpfung
        // keinen Abstieg mehr; ein winziger Schritt bei kleinem Rest heißt dann gelöst.
        let groesse = x.iter().fold(1.0_f64, |m, v| m.max(v.abs()));
        let klein = schritt
            .iter()
            .zip(&x)
            .all(|(d, v)| d.abs() <= 1e-6 * (1.0 + v.abs()))
            && alt.sqrt() <= 1e-5 * groesse;
        x = neu;
        if klein {
            return Some(x);
        }
    }
    None
}

fn quadratsumme(r: &[f64]) -> f64 {
    r.iter().map(|v| v * v).sum()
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
