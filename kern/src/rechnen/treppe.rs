//! Lineare Gleichungen mit Treppengestalt: der Löser für berandete, fast blockdiagonale
//! Matrizen der Verläufe (Konzept `konzept_dgl.md`, 3.2).
//!
//! Die Spalten zerfallen in **Gitterspalten** (Werte und Steigungen eines Verlaufs, nach
//! der Laufgröße geordnet) und einen dichten **Schwanz** weniger Spalten (Sprunghöhen und
//! skalare Unbekannte wie Lagerkraft, Höhe oder Knicklast). Jede Zeile speichert ihre
//! Gitterspalten als zusammenhängendes Stück ab ihrer ersten Spalte und ihren Schwanz
//! dicht. Gauß-Elimination geht Spalte für Spalte durch das Gitter; als Pivot dient unter
//! den Zeilen, die die Spalte erreichen, eine mit großem Betrag (mindestens ein Zehntel
//! des größten) und kürzestem Stück. So bleibt die Füllung auf die Treppe beschränkt, und
//! der Aufwand wächst linear mit der Zahl der Intervalle. Zeilen, die das ganze Gitter
//! überspannen (ein Integral, ein Maximum über den Bereich), wandern mit, werden aber nur
//! Pivot, wenn nichts anderes geht. Am Ende bleibt ein dichtes System für den Schwanz.
//!
//! Keine fremde Bibliothek: Die Matrizen sind klein (Hunderte bis wenige Tausend Zeilen)
//! und ihre Gestalt ist bekannt.

use super::loese_linear;

/// Anteil des größten Betrags einer Spalte, den ein Pivot mindestens haben muss.
const PIVOT_SCHWELLE: f64 = 0.1;

/// Eine Zeile: Gitterteil ab `start`, dichter Schwanz, rechte Seite.
#[derive(Debug, Clone)]
struct Treppenzeile {
    start: usize,
    gitter: Vec<f64>,
    schwanz: Vec<f64>,
    /// Je rechter Seite ein Wert.
    rechts: Vec<f64>,
}

impl Treppenzeile {
    fn ende(&self) -> usize {
        self.start + self.gitter.len()
    }

    fn bei(&self, spalte: usize) -> f64 {
        spalte
            .checked_sub(self.start)
            .and_then(|k| self.gitter.get(k))
            .copied()
            .unwrap_or(0.0)
    }
}

/// Ein lineares System in Treppengestalt, Zeile für Zeile aufgebaut.
#[derive(Debug, Clone)]
pub(crate) struct Treppe {
    gitter: usize,
    schwanz: usize,
    zeilen: Vec<Treppenzeile>,
}

impl Treppe {
    /// Leeres System mit `gitter` Gitterspalten und `schwanz` dichten Spalten dahinter.
    pub(crate) fn neu(gitter: usize, schwanz: usize) -> Self {
        Self {
            gitter,
            schwanz,
            zeilen: Vec::with_capacity(gitter + schwanz),
        }
    }

    /// Hängt eine Zeile an: Einträge `(Spalte, Wert)`, Spalten ab `gitter` gehören zum
    /// Schwanz; doppelte Spalten werden addiert. `None` bei einer Spalte außerhalb.
    pub(crate) fn zeile(&mut self, eintraege: &[(usize, f64)], rechts: f64) -> Option<()> {
        self.zeile_mit(eintraege, vec![rechts])
    }

    /// Wie [`Self::zeile`], mit mehreren rechten Seiten (alle Zeilen gleich viele): Eine
    /// Zerlegung löst alle zugleich.
    pub(crate) fn zeile_mit(&mut self, eintraege: &[(usize, f64)], rechts: Vec<f64>) -> Option<()> {
        if self
            .zeilen
            .first()
            .is_some_and(|z| z.rechts.len() != rechts.len())
        {
            return None;
        }
        let mut erste = usize::MAX;
        let mut letzte = 0;
        for &(s, _) in eintraege {
            if s >= self.gitter + self.schwanz {
                return None;
            }
            if s < self.gitter {
                erste = erste.min(s);
                letzte = letzte.max(s);
            }
        }
        let (start, laenge) = if erste == usize::MAX {
            (self.gitter, 0)
        } else {
            (erste, letzte - erste + 1)
        };
        let mut zeile = Treppenzeile {
            start,
            gitter: vec![0.0; laenge],
            schwanz: vec![0.0; self.schwanz],
            rechts,
        };
        for &(s, w) in eintraege {
            let platz = if s < self.gitter {
                zeile.gitter.get_mut(s - start)
            } else {
                zeile.schwanz.get_mut(s - self.gitter)
            };
            *platz? += w;
        }
        self.zeilen.push(zeile);
        Some(())
    }

    /// Löst das System. `None`, wenn es nicht quadratisch, singulär oder nicht endlich ist.
    pub(crate) fn loese(self) -> Option<Vec<f64>> {
        self.loese_alle()?.into_iter().next()
    }

    /// Löst das System für jede rechte Seite. `None` wie bei [`Self::loese`].
    #[expect(
        clippy::too_many_lines,
        reason = "Vorwärts, Schwanz und Rückwärts in einem Zug"
    )]
    pub(crate) fn loese_alle(self) -> Option<Vec<Vec<f64>>> {
        let Self {
            gitter,
            schwanz,
            mut zeilen,
        } = self;
        if zeilen.len() != gitter + schwanz {
            return None;
        }
        let mut reihenfolge: Vec<usize> = (0..zeilen.len()).collect();
        reihenfolge.sort_by_key(|&z| zeilen.get(z).map_or(usize::MAX, |r| r.start));
        let mut naechste = reihenfolge.iter().copied().peekable();
        let mut aktiv: Vec<usize> = Vec::new();
        let mut pivots: Vec<usize> = Vec::with_capacity(gitter);
        let mut verbraucht = vec![false; zeilen.len()];
        for spalte in 0..gitter {
            while let Some(&z) = naechste.peek() {
                if zeilen.get(z)?.start > spalte {
                    break;
                }
                aktiv.push(z);
                naechste.next();
            }
            // Pivot: großer Betrag, kurzes Stück.
            let groesster = aktiv
                .iter()
                .filter_map(|&z| zeilen.get(z))
                .map(|r| r.bei(spalte).abs())
                .fold(0.0_f64, f64::max);
            if groesster == 0.0 || !groesster.is_finite() {
                return None;
            }
            let (stelle, &p) = aktiv
                .iter()
                .enumerate()
                .filter(|&(_, &z)| {
                    zeilen
                        .get(z)
                        .is_some_and(|r| r.bei(spalte).abs() >= PIVOT_SCHWELLE * groesster)
                })
                .min_by_key(|&(_, &z)| zeilen.get(z).map_or(usize::MAX, Treppenzeile::ende))?;
            aktiv.swap_remove(stelle);
            let pivot = zeilen.get(p)?.clone();
            let a = pivot.bei(spalte);
            for &z in &aktiv {
                let zeile = zeilen.get_mut(z)?;
                let faktor = zeile.bei(spalte) / a;
                if faktor == 0.0 {
                    continue;
                }
                if zeile.ende() < pivot.ende() {
                    zeile.gitter.resize(pivot.ende() - zeile.start, 0.0);
                }
                for s in spalte..pivot.ende() {
                    let wert = pivot.bei(s);
                    if let Some(platz) = s
                        .checked_sub(zeile.start)
                        .and_then(|k| zeile.gitter.get_mut(k))
                    {
                        *platz -= faktor * wert;
                    }
                }
                if let Some(platz) = spalte
                    .checked_sub(zeile.start)
                    .and_then(|k| zeile.gitter.get_mut(k))
                {
                    *platz = 0.0;
                }
                for (x, y) in zeile.schwanz.iter_mut().zip(&pivot.schwanz) {
                    *x -= faktor * y;
                }
                for (x, y) in zeile.rechts.iter_mut().zip(&pivot.rechts) {
                    *x -= faktor * y;
                }
            }
            *verbraucht.get_mut(p)? = true;
            pivots.push(p);
        }
        // Dichter Rest für den Schwanz.
        let rest: Vec<&Treppenzeile> = zeilen
            .iter()
            .zip(&verbraucht)
            .filter(|(_, v)| !**v)
            .map(|(z, _)| z)
            .collect();
        if rest.len() != schwanz {
            return None;
        }
        let seiten = zeilen.first().map_or(0, |z| z.rechts.len());
        let mut loesungen = Vec::with_capacity(seiten);
        let matrix: Vec<Vec<f64>> = rest.iter().map(|z| z.schwanz.clone()).collect();
        for r in 0..seiten {
            let x_schwanz = if schwanz == 0 {
                Vec::new()
            } else {
                loese_linear(
                    matrix.clone(),
                    rest.iter()
                        .map(|z| z.rechts.get(r).copied())
                        .collect::<Option<_>>()?,
                )?
            };
            // Rückwärts einsetzen.
            let mut x = vec![0.0; gitter];
            for (spalte, &p) in pivots.iter().enumerate().rev() {
                let zeile = zeilen.get(p)?;
                let mut summe = *zeile.rechts.get(r)?;
                for s in (spalte + 1)..zeile.ende() {
                    summe -= zeile.bei(s) * x.get(s)?;
                }
                for (a, xs) in zeile.schwanz.iter().zip(&x_schwanz) {
                    summe -= a * xs;
                }
                *x.get_mut(spalte)? = summe / zeile.bei(spalte);
            }
            x.extend(x_schwanz);
            if !x.iter().all(|v| v.is_finite()) {
                return None;
            }
            loesungen.push(x);
        }
        Some(loesungen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine Treppe mit Randzeilen oben und unten und einer dichten Zeile über alles:
    /// gleiche Lösung wie die dichte Elimination.
    #[test]
    fn treppe_loest_wie_dicht() {
        let n = 12;
        let schwanz = 2;
        let mut dicht = vec![vec![0.0; n + schwanz]; n + schwanz];
        let mut treppe = Treppe::neu(n, schwanz);
        let mut rechts = Vec::new();
        let mut zeile = |eintraege: Vec<(usize, f64)>, b: f64, nummer: usize| {
            for &(s, w) in &eintraege {
                dicht[nummer][s] += w;
            }
            treppe.zeile(&eintraege, b).unwrap();
            rechts.push(b);
        };
        // Rand oben, Kette, Rand unten, zwei Zeilen mit Schwanz.
        zeile(vec![(0, 1.0)], 1.0, 0);
        for i in 0..n - 1 {
            zeile(
                vec![
                    (i, -1.0 - 0.1 * f64::from(u32::try_from(i).unwrap_or(0))),
                    (i + 1, 2.0),
                    (n, 0.5),
                ],
                0.3 * f64::from(u32::try_from(i).unwrap_or(0)),
                i + 1,
            );
        }
        zeile(
            (0..n).map(|s| (s, 0.25)).chain([(n + 1, 1.0)]).collect(),
            2.0,
            n,
        );
        zeile(vec![(n - 1, 1.0), (n, 1.0), (n + 1, -1.0)], 0.0, n + 1);
        let x = treppe.loese().unwrap();
        let y = loese_linear(dicht.clone(), rechts.clone()).unwrap();
        for (a, b) in x.iter().zip(&y) {
            assert!((a - b).abs() < 1e-12 * (1.0 + b.abs()), "{x:?}\n{y:?}");
        }
    }
}
