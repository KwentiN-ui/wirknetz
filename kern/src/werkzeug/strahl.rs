//! `ray(S, P, phi)`: der Abstand vom Skizzenpunkt `P` zur äußersten Kontur unter dem Winkel
//! `phi` (gegen den Uhrzeiger ab der x-Achse der Skizze).
//!
//! Wie bei den anderen Abtastfunktionen legt die Zeichnung fest, welche Kante der Strahl
//! trifft: Die Richtungen der Ecken um `P` (und die Tangenten an Kreise und Bögen) teilen den
//! Vollwinkel zyklisch in Abschnitte (der letzte läuft von der letzten Grenze über den Winkel 0
//! bis zur ersten plus `2π`); in jedem Abschnitt trifft der Strahl dieselbe Kante zuletzt.
//! Der Wert ist je Abschnitt eine geschlossene Formel der Punktkoordinaten und des Winkels
//! (Gerade: Schnitt Strahl/Gerade; Kreis: quadratische Gleichung, Ast wie gezeichnet). Die
//! Grenzen sind Winkelformeln der Punkte und wandern mit den Maßen; die Reihenfolge der
//! Zeichnung bleibt gültig.

#![expect(
    clippy::many_single_char_names,
    reason = "Formeln mit Punkten wie in der Zeichnung"
)]

use std::f64::consts::TAU;

use super::abtasten::Abtastfehler;
use super::flaeche::{Zahlwerk, betrag_quadrat, differenz};
use super::skizze::{Form, PunktNr, Skizze};

/// Woher eine Grenze der Abschnitte kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Winkelquelle {
    /// Der Winkel 0, wenn der Umfang keine Ecke und keine Tangente hat (feste Anfangsgrenze).
    Null,
    /// Die Richtung von `P` zu einem Punkt der Kontur.
    Punkt(PunktNr),
    /// Die Tangente von `P` an den Kreis um `mitte` durch `rand`; `plus`: die linke (größerer
    /// Winkel) von beiden.
    Tangente {
        mitte: PunktNr,
        rand: PunktNr,
        plus: bool,
    },
}

/// Was der Strahl in einem Abschnitt zuletzt trifft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Treffer {
    /// Eine Gerade von `anfang` nach `ende`.
    Linie { anfang: PunktNr, ende: PunktNr },
    /// Ein Kreisast: der hintere (`plus`) oder der vordere Schnitt mit dem Kreis um `mitte`
    /// durch `rand`.
    Kreis {
        mitte: PunktNr,
        rand: PunktNr,
        plus: bool,
    },
}

/// Die Zerlegung des Umfangs um `P`.
#[derive(Debug, Clone)]
pub(crate) struct Strahlzerlegung {
    /// Die Grenzen, aufsteigend an der Zeichnung, in `[-ε, 2π - ε)`, mit ihrer Winkellage;
    /// nie leer (ohne Ecken und Tangenten steht der Winkel 0 da).
    pub(crate) grenzen: Vec<(f64, Winkelquelle)>,
    /// Je Abschnitt von `grenzen[i]` bis `grenzen[i + 1]` (der letzte bis `grenzen[0] + 2π`) die
    /// zuletzt getroffene Kante; `None`, wo der Strahl nichts trifft.
    pub(crate) abschnitte: Vec<Option<Treffer>>,
}

/// Die Richtung `d` als Winkel, ohne `atan2`: gedreht aus der gezeichneten Richtung `g`
/// (`θ = θ₀ + 2·atan(u₀ × d / (|d| + u₀ · d))`, `u₀ = g/|g|`). Das bleibt für jede Lage glatt,
/// außer wenn `d` genau gegen die gezeichnete Richtung zeigt. Mit einem Boden (einer kleinen
/// Länge) bleibt der Nenner positiv, auch wenn `d` verschwindet.
fn richtung<T: Zahlwerk>(d: &[T; 2], g: [f64; 2], boden: Option<&T>) -> T {
    let laenge = g[0].hypot(g[1]);
    let (u, theta0) = if laenge > 0.0 {
        ([g[0] / laenge, g[1] / laenge], g[1].atan2(g[0]))
    } else {
        ([1.0, 0.0], 0.0)
    };
    let (dx, dy) = (d[0].clone(), d[1].clone());
    let zaehler = dy.clone().mal_zahl(u[0]).minus(dx.clone().mal_zahl(u[1]));
    let nenner = dx
        .clone()
        .quadrat()
        .plus(dy.clone().quadrat())
        .wurzel()
        .plus(dx.mal_zahl(u[0]))
        .plus(dy.mal_zahl(u[1]));
    let nenner = match boden {
        Some(b) => nenner.max(b.clone()),
        None => nenner,
    };
    zaehler
        .durch(nenner)
        .atan()
        .mal_zahl(2.0)
        .plus(T::zahl(theta0))
}

/// Der Winkel einer Grenze ohne Verschiebung um Vielfache von `2π`.
fn roh<T: Zahlwerk>(
    quelle: Winkelquelle,
    p: PunktNr,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
    lage: &dyn Fn(PunktNr) -> Option<[f64; 2]>,
) -> Option<T> {
    let von = |q: PunktNr| -> Option<([T; 2], [f64; 2])> {
        let (a, b) = (punkt(q)?, punkt(p)?);
        let (ga, gb) = (lage(q)?, lage(p)?);
        Some((differenz(&a, &b), [ga[0] - gb[0], ga[1] - gb[1]]))
    };
    match quelle {
        Winkelquelle::Null => Some(T::zahl(0.0)),
        Winkelquelle::Punkt(q) => {
            let (d, g) = von(q)?;
            Some(richtung(&d, g, None))
        }
        Winkelquelle::Tangente { mitte, rand, plus } => {
            let (d, g) = von(mitte)?;
            let r2 = betrag_quadrat(&differenz(&punkt(rand)?, &punkt(mitte)?));
            let abstand2 = betrag_quadrat(&d);
            // Der Winkel zwischen Mitte und Tangente: atan(r / Tangentenlänge).
            // Liegt `P` im Kreis, gibt es keine Tangente; der Rest bleibt knapp positiv, damit
            // die Rechnung weiterläuft und die Prüfung nach dem Lösen es in Worten meldet.
            let tangente = abstand2.minus(r2.clone()).max(r2.clone().mal_zahl(1e-12));
            let halb = r2.clone().wurzel().durch(tangente.wurzel()).atan();
            let boden = r2.clone().wurzel().mal_zahl(1e-9);
            let mitte_winkel = richtung(&d, g, Some(&boden));
            Some(if plus {
                mitte_winkel.plus(halb)
            } else {
                mitte_winkel.minus(halb)
            })
        }
    }
}

/// Der Winkel der Grenze `quelle` als Formel, verschoben so, dass er an der Zeichnung gleich
/// `ziel` (in `[0, 2π)`) ist.
pub(crate) fn grenzwinkel<T: Zahlwerk>(
    quelle: Winkelquelle,
    ziel: f64,
    p: PunktNr,
    skizze: &Skizze,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<T> {
    let lage = |q: PunktNr| skizze.punkt(q).map(|s| s.lage);
    let gezeichnet: f64 = roh(quelle, p, &lage, &lage)?;
    let wert = roh(quelle, p, punkt, &lage)?;
    let k = ((ziel - gezeichnet) / TAU).round();
    Some(if k == 0.0 {
        wert
    } else {
        wert.plus(T::pi().mal_zahl(2.0 * k))
    })
}

/// Der Abstand des Strahls vom Winkel `phi` aus `P` zur Kante `treffer`.
pub(crate) fn strahlwert<T: Zahlwerk>(
    treffer: Treffer,
    phi: &T,
    p: PunktNr,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<T> {
    let (c, s) = (phi.clone().cos(), phi.clone().sin());
    let lage_p = punkt(p)?;
    match treffer {
        Treffer::Linie { anfang, ende } => {
            let (a, b) = (punkt(anfang)?, punkt(ende)?);
            let pa = differenz(&a, &lage_p);
            let ab = differenz(&b, &a);
            let zaehler = pa[0]
                .clone()
                .mal(ab[1].clone())
                .minus(pa[1].clone().mal(ab[0].clone()));
            let nenner = c.mal(ab[1].clone()).minus(s.mal(ab[0].clone()));
            Some(zaehler.durch(nenner))
        }
        Treffer::Kreis { mitte, rand, plus } => {
            let m = punkt(mitte)?;
            let r2 = betrag_quadrat(&differenz(&punkt(rand)?, &m));
            let dd = differenz(&lage_p, &m);
            let b = dd[0].clone().mal(c).plus(dd[1].clone().mal(s));
            let cc = betrag_quadrat(&dd).minus(r2);
            let w = b.clone().quadrat().minus(cc).max(T::zahl(0.0)).wurzel();
            Some(if plus {
                w.minus(b)
            } else {
                T::zahl(0.0).minus(b).minus(w)
            })
        }
    }
}

/// Zerlegt den Umfang um den Punkt `p` der Skizze `skizze` (Name `name` für Meldungen).
pub(crate) fn zerlege_strahl(
    skizze: &Skizze,
    name: &str,
    p: PunktNr,
) -> Result<Strahlzerlegung, Abtastfehler> {
    if skizze.konturen().is_empty() {
        return Err(Abtastfehler::OhneKontur {
            skizze: name.to_owned(),
        });
    }
    let lage = |q: PunktNr| skizze.punkt(q).map(|s| s.lage);
    let Some(zentrum) = lage(p) else {
        return Err(Abtastfehler::PunktFehlt {
            skizze: name.to_owned(),
            punkt: String::new(),
        });
    };
    let eps_laenge = 1e-9 * skizze.ausdehnung();
    let eps_winkel = 1e-9;
    let winkel_von = |q: [f64; 2]| (q[1] - zentrum[1]).atan2(q[0] - zentrum[0]).rem_euclid(TAU);

    let mut kandidaten: Vec<(f64, Winkelquelle)> = Vec::new();
    let punktwinkel = |q: PunktNr, ziel: &mut Vec<(f64, Winkelquelle)>| {
        if let Some(l) = lage(q)
            && (l[0] - zentrum[0]).hypot(l[1] - zentrum[1]) > eps_laenge
        {
            ziel.push((winkel_von(l), Winkelquelle::Punkt(q)));
        }
    };
    let kreisrand = |mitte: PunktNr, rand: PunktNr, ziel: &mut Vec<(f64, Winkelquelle)>| {
        let (Some(m), Some(r)) = (lage(mitte), lage(rand)) else {
            return;
        };
        let radius = (r[0] - m[0]).hypot(r[1] - m[1]);
        let abstand = (m[0] - zentrum[0]).hypot(m[1] - zentrum[1]);
        if abstand > radius * (1.0 + 1e-9) {
            let halb = (radius / abstand).asin();
            let mitte_winkel = winkel_von(m);
            for (plus, w) in [(true, mitte_winkel + halb), (false, mitte_winkel - halb)] {
                ziel.push((
                    w.rem_euclid(TAU),
                    Winkelquelle::Tangente { mitte, rand, plus },
                ));
            }
        }
    };
    for kontur in skizze.konturen() {
        for &(form, _) in &kontur.kanten {
            match form {
                Form::Linie { anfang, ende } => {
                    punktwinkel(anfang, &mut kandidaten);
                    punktwinkel(ende, &mut kandidaten);
                }
                Form::Bogen {
                    mitte,
                    anfang,
                    ende,
                } => {
                    punktwinkel(anfang, &mut kandidaten);
                    punktwinkel(ende, &mut kandidaten);
                    kreisrand(mitte, anfang, &mut kandidaten);
                }
                Form::Kreis { mitte, rand } => kreisrand(mitte, rand, &mut kandidaten),
            }
        }
    }
    // Zyklisch: Eine Ecke knapp vor 2π gilt als knapp vor 0.
    for (w, _) in &mut kandidaten {
        if *w > TAU - eps_winkel {
            *w -= TAU;
        }
    }
    kandidaten.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut grenzen: Vec<(f64, Winkelquelle)> = Vec::new();
    for (w, q) in kandidaten {
        // Eine Ecke ist die einfachere Formel als eine Tangente.
        match grenzen.last_mut() {
            Some((letzter, quelle)) if (w - *letzter).abs() <= eps_winkel => {
                if matches!(q, Winkelquelle::Punkt(_)) && !matches!(quelle, Winkelquelle::Punkt(_))
                {
                    *quelle = q;
                }
            }
            _ => grenzen.push((w, q)),
        }
    }
    if grenzen.is_empty() {
        grenzen.push((0.0, Winkelquelle::Null));
    }
    let mut stellen: Vec<f64> = grenzen.iter().map(|g| g.0).collect();
    stellen.push(stellen.first().copied().unwrap_or(0.0) + TAU);
    let abschnitte = stellen
        .windows(2)
        .map(|paar| {
            let [von, bis] = paar else { return None };
            letzter_treffer(skizze, p, f64::midpoint(*von, *bis))
        })
        .collect();
    Ok(Strahlzerlegung {
        grenzen,
        abschnitte,
    })
}

/// Die Kante, die der Strahl unter dem Winkel `phi` an der Zeichnung zuletzt trifft.
fn letzter_treffer(skizze: &Skizze, p: PunktNr, phi: f64) -> Option<Treffer> {
    let lage = |q: PunktNr| skizze.punkt(q).map(|s| s.lage);
    let zentrum = lage(p)?;
    let u = [phi.cos(), phi.sin()];
    let mut beste: Option<(f64, Treffer)> = None;
    let mut merke = |t: f64, treffer: Treffer| {
        if t > 0.0 && beste.is_none_or(|(b, _)| t > b) {
            beste = Some((t, treffer));
        }
    };
    for kontur in skizze.konturen() {
        for &(form, _) in &kontur.kanten {
            match form {
                Form::Linie { anfang, ende } => {
                    let (Some(a), Some(b)) = (lage(anfang), lage(ende)) else {
                        continue;
                    };
                    let ab = [b[0] - a[0], b[1] - a[1]];
                    let pa = [a[0] - zentrum[0], a[1] - zentrum[1]];
                    let nenner = u[0] * ab[1] - u[1] * ab[0];
                    if nenner.abs() < 1e-14 * ab[0].hypot(ab[1]) {
                        continue;
                    }
                    let t = (pa[0] * ab[1] - pa[1] * ab[0]) / nenner;
                    let anteil = (pa[0] * u[1] - pa[1] * u[0]) / nenner;
                    if anteil > 0.0 && anteil < 1.0 {
                        merke(t, Treffer::Linie { anfang, ende });
                    }
                }
                Form::Bogen {
                    mitte,
                    anfang,
                    ende,
                } => kreistreffer(skizze, (mitte, anfang, Some(ende)), zentrum, u, &mut merke),
                Form::Kreis { mitte, rand } => {
                    kreistreffer(skizze, (mitte, rand, None), zentrum, u, &mut merke);
                }
            }
        }
    }
    beste.map(|(_, t)| t)
}

/// Die Schnitte des Strahls mit einem Kreis (oder Bogen bis `ende`).
fn kreistreffer(
    skizze: &Skizze,
    (mitte, rand, ende): (PunktNr, PunktNr, Option<PunktNr>),
    zentrum: [f64; 2],
    u: [f64; 2],
    merke: &mut dyn FnMut(f64, Treffer),
) {
    let lage = |q: PunktNr| skizze.punkt(q).map(|s| s.lage);
    let (Some(m), Some(r)) = (lage(mitte), lage(rand)) else {
        return;
    };
    let r2 = (r[0] - m[0]).powi(2) + (r[1] - m[1]).powi(2);
    let dd = [zentrum[0] - m[0], zentrum[1] - m[1]];
    let b = dd[0] * u[0] + dd[1] * u[1];
    let diskriminante = b * b - (dd[0] * dd[0] + dd[1] * dd[1] - r2);
    if diskriminante <= 0.0 {
        return;
    }
    let winkel = |q: [f64; 2]| (q[1] - m[1]).atan2(q[0] - m[0]).rem_euclid(TAU);
    let bogen = ende.and_then(lage).map(|e| {
        let von = winkel(r);
        (von, (winkel(e) - von).rem_euclid(TAU))
    });
    for plus in [true, false] {
        let w = diskriminante.sqrt();
        let t = if plus { w - b } else { -b - w };
        let treffer = [zentrum[0] + t * u[0], zentrum[1] + t * u[1]];
        if bogen.is_none_or(|(von, laenge)| (winkel(treffer) - von).rem_euclid(TAU) <= laenge) {
            merke(t, Treffer::Kreis { mitte, rand, plus });
        }
    }
}
