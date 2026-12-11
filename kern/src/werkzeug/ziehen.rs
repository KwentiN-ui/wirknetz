//! Ziehen im Werkzeug: Die Oberfläche zieht einen Punkt, der Kern sucht die nächste Lage,
//! die alle Gleichungen des Werkzeugs erfüllt, und bewegt dabei den gezogenen Punkt so wenig
//! wie möglich vom Ziel weg (gewichtete Projektion mit kleinster Norm, Gauß-Newton).
//!
//! Bemaßungen, deren Größe in der Belegung keinen Wert hat, gelten beim Ziehen als frei:
//! Ihre Gleichung fällt weg, das Ziehen ändert sie mit.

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

impl Werkzeugeintrag {
    /// Zieht die inneren Größen `gezogen` (Platz in [`Werkzeugeintrag::groessen`], Ziel in
    /// der Einheit der Größe) und gibt die neuen Werte aller inneren Größen zurück, je in
    /// ihrer Einheit. `start` sind die Werte vor dem Ziehen. `None`, wenn keine Lage alle
    /// Gleichungen erfüllt.
    #[must_use]
    pub fn ziehe(
        &self,
        modell: &Modell,
        belegung: &Belegung,
        start: &[f64],
        gezogen: &[(usize, f64)],
    ) -> Option<Vec<f64>> {
        let n = self.groessen.len();
        if start.len() != n {
            return None;
        }
        let mut x = start.to_vec();
        let mut gewicht = vec![1.0; n];
        for &(i, ziel) in gezogen {
            *x.get_mut(i)? = ziel;
            *gewicht.get_mut(i)? = GEWICHT;
        }
        let spalte = |g: GroesseId| self.groessen.iter().position(|&h| h == g);
        let aussen = |g: GroesseId| belegung.wert(g);
        // Die Zeilen: Rest und Ableitungen. Fehlt ein Wert von außen, fällt sie weg.
        let mut zeilen: Vec<(Ausdruck, Vec<Ausdruck>)> = Vec::new();
        // Gleichungen, die das Werkzeug selbst setzt (Lage im Ganzen, Ergebnisse), gelten
        // beim Ziehen nicht: Die Skizze darf sich als Ganzes mitbewegen.
        for (&b, zeile) in self.bloecke.iter().zip(&self.blockzeilen) {
            if zeile.is_none() {
                continue;
            }
            let Some(Inhalt::Gleichung { links, rechts }) =
                modell.block(b).map(super::super::modell::Block::inhalt)
            else {
                continue;
            };
            let rest = Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()));
            let ports = rest.groessen();
            if ports
                .iter()
                .any(|&g| spalte(g).is_none() && aussen(g).is_none())
            {
                continue;
            }
            let ableitungen = self.groessen.iter().map(|&g| rest.ableitung(g)).collect();
            zeilen.push((rest, ableitungen));
        }
        for _ in 0..SCHRITTE {
            let wert = |g: GroesseId| {
                spalte(g)
                    .and_then(|i| x.get(i).copied())
                    .or_else(|| aussen(g))
            };
            let mut r = Vec::with_capacity(zeilen.len());
            let mut j = Vec::with_capacity(zeilen.len());
            for (rest, ableitungen) in &zeilen {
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
            // (J W⁻¹ Jᵀ + λ) y = r, Δx = −W⁻¹ Jᵀ y.
            let m = r.len();
            let mut a = vec![vec![0.0; m]; m];
            for (zeile_a, ja) in a.iter_mut().zip(&j) {
                for (feld, jb) in zeile_a.iter_mut().zip(&j) {
                    *feld = ja
                        .iter()
                        .zip(jb)
                        .zip(&gewicht)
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
}

impl Skizze {
    /// Zieht den Punkt `punkt` nach `ziel` (Einheit der Skizze) und gibt die neuen Lagen
    /// aller Punkte zurück, in der Reihenfolge von [`Skizze::punkte`]. Start ist die
    /// Zeichenlage. `None`, wenn keine Lage alle Bedingungen erfüllt. Was sich geändert hat,
    /// schreibt [`crate::quelltext::Quelltext::setze_skizzenpunkte`] in den Text.
    #[must_use]
    pub fn ziehe(
        &self,
        modell: &Modell,
        eintrag: &Werkzeugeintrag,
        belegung: &Belegung,
        punkt: PunktNr,
        ziel: [f64; 2],
    ) -> Option<Vec<[f64; 2]>> {
        let start: Vec<f64> = eintrag
            .groessen
            .iter()
            .map(|&g| modell.groesse(g).and_then(Groesse::start).unwrap_or(0.0))
            .collect();
        let k = punkt.nummer();
        let gezogen = [(2 * k, ziel[0]), (2 * k + 1, ziel[1])];
        let x = eintrag.ziehe(modell, belegung, &start, &gezogen)?;
        (0..self.punkte().len())
            .map(|k| Some([*x.get(2 * k)?, *x.get(2 * k + 1)?]))
            .collect()
    }
}
