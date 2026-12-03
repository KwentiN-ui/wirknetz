//! Kleiner dichter Löser für quadratische Programme
//!
//! `min ½ dᵀ G d + gᵀ d` unter `a_j · d <= b_j`, `G` symmetrisch positiv definit. Dualer
//! Verfahren nach Goldfarb und Idnani: Es beginnt am freien Minimum und nimmt die jeweils am
//! stärksten verletzte Bedingung hinzu. Für wenige Unbekannte (die freien Größen einer Suche)
//! und einige Dutzend Bedingungen; alle Matrizen werden je Schritt neu gebildet.
#![expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen des Verfahrens nach Goldfarb und Idnani"
)]

/// Lösung eines quadratischen Programms.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QpLoesung {
    /// Der Schritt `d`.
    pub(crate) d: Vec<f64>,
    /// Multiplikator je Bedingung, `>= 0`, null für nicht aktive.
    pub(crate) lambda: Vec<f64>,
}

/// Warum ein quadratisches Programm keine Lösung hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QpFehler {
    /// Die Bedingungen widersprechen sich.
    Unzulaessig,
    /// `G` ist nicht positiv definit, die Rechnung ist entartet oder endet nicht.
    Entartet,
}

/// Eine Bedingung `a · d <= b`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bedingung {
    /// Zeile `a`.
    pub(crate) a: Vec<f64>,
    /// Grenze `b`.
    pub(crate) b: f64,
}

fn skalar(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm(a: &[f64]) -> f64 {
    skalar(a, a).sqrt()
}

/// Untere Dreiecksmatrix `L` mit `L Lᵀ = a`, `None`, wenn `a` nicht positiv definit ist.
fn cholesky(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let mut l: Vec<Vec<f64>> = Vec::with_capacity(a.len());
    for (i, ai) in a.iter().enumerate() {
        let mut zeile: Vec<f64> = Vec::with_capacity(i + 1);
        for j in 0..i {
            let lj = l.get(j)?;
            let summe = skalar(&zeile, lj);
            let ljj = *lj.get(j)?;
            zeile.push((ai.get(j)? - summe) / ljj);
        }
        let rest = ai.get(i)? - skalar(&zeile, &zeile);
        if rest.is_nan() || rest <= 0.0 {
            return None;
        }
        zeile.push(rest.sqrt());
        l.push(zeile);
    }
    Some(l)
}

/// Löst `L Lᵀ x = b`.
fn cholesky_loese(l: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
    let n = l.len();
    let mut y: Vec<f64> = Vec::with_capacity(n);
    for (i, li) in l.iter().enumerate() {
        let lii = *li.get(i)?;
        let wert = (b.get(i)? - skalar(li, &y)) / lii;
        y.push(wert);
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let lii = *l.get(i)?.get(i)?;
        let mut summe = 0.0;
        for (k, xk) in x.iter().enumerate().skip(i + 1) {
            summe += l.get(k)?.get(i)? * xk;
        }
        *x.get_mut(i)? = (y.get(i)? - summe) / lii;
    }
    Some(x)
}

/// Die am stärksten verletzte nicht aktive Bedingung bei `d`, bezogen auf die Länge ihrer
/// Zeile; `None`, wenn alle erfüllt sind.
fn staerkste_verletzung(
    bedingungen: &[Bedingung],
    aktiv: &[usize],
    d: &[f64],
) -> Result<Option<usize>, QpFehler> {
    let mut wahl: Option<(usize, f64)> = None;
    for (j, b) in bedingungen.iter().enumerate() {
        if aktiv.contains(&j) {
            continue;
        }
        let s = b.b - skalar(&b.a, d);
        let laenge = norm(&b.a);
        let toleranz = 1e-12 * (laenge * norm(d) + b.b.abs());
        if !s.is_finite() || !laenge.is_finite() {
            return Err(QpFehler::Entartet);
        }
        if s >= -toleranz {
            continue;
        }
        if laenge == 0.0 {
            return Err(QpFehler::Unzulaessig);
        }
        let bezogen = s / laenge;
        if wahl.is_none_or(|(_, w)| bezogen < w) {
            wahl = Some((j, bezogen));
        }
    }
    Ok(wahl.map(|(j, _)| j))
}

/// Richtung im Raum der Multiplikatoren und im Raum von `d`, wenn die Bedingung mit der
/// Normale `n_p` hinzukommt: `r = M⁻¹ Nᵀ G⁻¹ n_p` mit `M = Nᵀ G⁻¹ N` und
/// `z = G⁻¹ n_p - G⁻¹ N r`.
fn richtung(
    aktiv: &[usize],
    ginv_n: &[Vec<f64>],
    normale: &dyn Fn(usize) -> Result<Vec<f64>, QpFehler>,
    ginv_np: &[f64],
) -> Result<(Vec<f64>, Vec<f64>), QpFehler> {
    let r = if aktiv.is_empty() {
        Vec::new()
    } else {
        let mut m = Vec::with_capacity(aktiv.len());
        let mut rechts = Vec::with_capacity(aktiv.len());
        for &j in aktiv {
            let nj = normale(j)?;
            m.push(ginv_n.iter().map(|gk| skalar(&nj, gk)).collect::<Vec<_>>());
            rechts.push(skalar(&nj, ginv_np));
        }
        let lm = cholesky(&m).ok_or(QpFehler::Entartet)?;
        cholesky_loese(&lm, &rechts).ok_or(QpFehler::Entartet)?
    };
    let mut z = ginv_np.to_vec();
    for (rk, gk) in r.iter().zip(ginv_n) {
        for (zi, gi) in z.iter_mut().zip(gk) {
            *zi -= rk * gi;
        }
    }
    Ok((r, z))
}

/// Löst das quadratische Programm.
///
/// # Errors
/// [`QpFehler::Unzulaessig`], wenn keine Lösung alle Bedingungen erfüllt,
/// [`QpFehler::Entartet`] für ein nicht positiv definites `g_matrix` oder eine entartete
/// Rechnung.
pub(crate) fn loese(
    g_matrix: &[Vec<f64>],
    g: &[f64],
    bedingungen: &[Bedingung],
) -> Result<QpLoesung, QpFehler> {
    let n = g.len();
    let l = cholesky(g_matrix).ok_or(QpFehler::Entartet)?;
    let ginv = |v: &[f64]| cholesky_loese(&l, v).ok_or(QpFehler::Entartet);
    // Freies Minimum.
    let mut d: Vec<f64> = ginv(g)?.into_iter().map(|x| -x).collect();
    // Aktive Bedingungen und ihre Multiplikatoren, in der Form `n · d >= e` mit `n = -a`.
    let mut aktiv: Vec<usize> = Vec::new();
    let mut u: Vec<f64> = Vec::new();
    let mut ginv_n: Vec<Vec<f64>> = Vec::new();
    let normale = |j: usize| -> Result<Vec<f64>, QpFehler> {
        let b = bedingungen.get(j).ok_or(QpFehler::Entartet)?;
        Ok(b.a.iter().map(|x| -x).collect())
    };
    let ueberschuss = |j: usize, d: &[f64]| -> Result<f64, QpFehler> {
        let b = bedingungen.get(j).ok_or(QpFehler::Entartet)?;
        Ok(b.b - skalar(&b.a, d))
    };
    let grenze = 20 * (bedingungen.len() + n) + 50;
    let mut runden = 0;
    loop {
        let wahl = staerkste_verletzung(bedingungen, &aktiv, &d)?;
        let Some(p) = wahl else {
            let mut lambda = vec![0.0; bedingungen.len()];
            for (&j, &uj) in aktiv.iter().zip(&u) {
                *lambda.get_mut(j).ok_or(QpFehler::Entartet)? = uj;
            }
            return Ok(QpLoesung { d, lambda });
        };
        let np = normale(p)?;
        let ginv_np = ginv(&np)?;
        let mut up = 0.0;
        loop {
            runden += 1;
            if runden > grenze {
                return Err(QpFehler::Entartet);
            }
            let (r, z) = richtung(&aktiv, &ginv_n, &normale, &ginv_np)?;
            // Teilschritt: bis ein Multiplikator null wird.
            let mut t1: Option<(usize, f64)> = None;
            for (k, (&rk, &uk)) in r.iter().zip(&u).enumerate() {
                if rk > 0.0 {
                    let t = uk / rk;
                    if t1.is_none_or(|(_, w)| t < w) {
                        t1 = Some((k, t));
                    }
                }
            }
            // Voller Schritt: bis die Bedingung p erfüllt ist.
            let zn = skalar(&z, &np);
            let s = ueberschuss(p, &d)?;
            let t2 =
                (zn > 1e-14 * norm(&z) * norm(&np) && norm(&z) > 0.0).then(|| (-s / zn).max(0.0));
            match (t1, t2) {
                (None, None) => return Err(QpFehler::Unzulaessig),
                (Some((k, t)), None) => {
                    for (uj, rj) in u.iter_mut().zip(&r) {
                        *uj -= t * rj;
                    }
                    up += t;
                    aktiv.remove(k);
                    u.remove(k);
                    ginv_n.remove(k);
                }
                (t1, Some(t2)) => {
                    let (t, weg) = match t1 {
                        Some((k, t)) if t < t2 => (t, Some(k)),
                        Some(_) | None => (t2, None),
                    };
                    for (di, zi) in d.iter_mut().zip(&z) {
                        *di += t * zi;
                    }
                    for (uj, rj) in u.iter_mut().zip(&r) {
                        *uj -= t * rj;
                    }
                    up += t;
                    if let Some(k) = weg {
                        aktiv.remove(k);
                        u.remove(k);
                        ginv_n.remove(k);
                    } else {
                        aktiv.push(p);
                        u.push(up);
                        ginv_n.push(ginv_np);
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nahe(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-10, "{a} statt {b}");
    }

    fn einheit(n: usize) -> Vec<Vec<f64>> {
        (0..n)
            .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
            .collect()
    }

    #[test]
    fn ohne_bedingungen_freies_minimum() {
        let l = loese(&[vec![2.0, 0.0], vec![0.0, 4.0]], &[-2.0, 4.0], &[]).unwrap();
        nahe(l.d[0], 1.0);
        nahe(l.d[1], -1.0);
    }

    #[test]
    fn aktive_bedingung_mit_multiplikator() {
        // min ½|d|² - d0 - d1 unter d0 + d1 <= 1: d = (½, ½), lambda = ½.
        let b = vec![Bedingung {
            a: vec![1.0, 1.0],
            b: 1.0,
        }];
        let l = loese(&einheit(2), &[-1.0, -1.0], &b).unwrap();
        nahe(l.d[0], 0.5);
        nahe(l.d[1], 0.5);
        nahe(l.lambda[0], 0.5);
    }

    #[test]
    fn schranken_und_abwurf() {
        // min ½|d|² - 3 d0 - d1 unter d0 <= 1, d0 + d1 <= 1, -d1 <= 10.
        let b = vec![
            Bedingung {
                a: vec![1.0, 0.0],
                b: 1.0,
            },
            Bedingung {
                a: vec![1.0, 1.0],
                b: 1.0,
            },
            Bedingung {
                a: vec![0.0, -1.0],
                b: 10.0,
            },
        ];
        let l = loese(&einheit(2), &[-3.0, -1.0], &b).unwrap();
        // Lösung d = (1, 0): Gradient (1-3, 0-1) = (-2, -1) = -(λ0 (1,0) + λ1 (1,1)).
        nahe(l.d[0], 1.0);
        nahe(l.d[1], 0.0);
        nahe(l.lambda[0], 1.0);
        nahe(l.lambda[1], 1.0);
        nahe(l.lambda[2], 0.0);
    }

    #[test]
    fn widerspruch_unzulaessig() {
        let b = vec![
            Bedingung {
                a: vec![1.0],
                b: -1.0,
            },
            Bedingung {
                a: vec![-1.0],
                b: -1.0,
            },
        ];
        assert_eq!(loese(&einheit(1), &[0.0], &b), Err(QpFehler::Unzulaessig));
    }

    #[test]
    fn parallele_bedingungen() {
        let b = vec![
            Bedingung {
                a: vec![1.0, 0.0],
                b: 2.0,
            },
            Bedingung {
                a: vec![2.0, 0.0],
                b: 2.0,
            },
            Bedingung {
                a: vec![1.0, 0.0],
                b: 1.0,
            },
        ];
        let l = loese(&einheit(2), &[-5.0, 0.0], &b).unwrap();
        nahe(l.d[0], 1.0);
        let kkt = 1.0 - 5.0 + l.lambda[0] + 2.0 * l.lambda[1] + l.lambda[2];
        nahe(kkt, 0.0);
    }
}
