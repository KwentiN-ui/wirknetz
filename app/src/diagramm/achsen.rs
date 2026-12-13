//! Teilstriche für Achsen: runde Werte, linear (Schritt 1, 2 oder 5 mal Zehnerpotenz) und
//! logarithmisch (Dekaden, bei engem Bereich auch 2 und 5).

/// Wenigste und meiste Teilstriche einer Achse.
const WENIGSTE: usize = 3;
const MEISTE: usize = 6;

/// Ein Teilstrich: Lage und Beschriftung.
#[derive(Debug, Clone, PartialEq)]
pub struct Teilstrich {
    /// Wert auf der Achse.
    pub wert: f64,
    /// Beschriftung mit nur so vielen Stellen, wie der Schritt verlangt.
    pub text: String,
}

/// `floor(log10(x))` für endliche positive Zahlen.
#[expect(
    clippy::cast_possible_truncation,
    reason = "log10 einer endlichen f64 liegt zwischen -324 und 309"
)]
fn potenz(x: f64) -> i32 {
    x.log10().floor() as i32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "Zählungen von Teilstrichen sind klein; Bereich und Schritt sind endlich"
)]
fn ganz(x: f64) -> i64 {
    x as i64
}

/// Ob eine Achse mit diesen Werten feste Stellen schreibt: wenn der größte Betrag zwischen
/// 1e-3 und 1e4 liegt. Eine Achse schreibt alle Striche gleich, nie `0.002` neben `5e-4`.
fn fest(werte: impl Iterator<Item = f64>, schritt: f64) -> bool {
    let groesst = werte.map(f64::abs).fold(0.0, f64::max);
    (1e-3..1e5).contains(&groesst) && schritt >= 1e-7
}

/// Runde Beschriftung zum Schritt: mit festen Stellen (so viele, wie der Schritt verlangt)
/// oder mit Exponent.
fn beschriftung(wert: f64, schritt: f64, fest: bool) -> String {
    if wert == 0.0 {
        return "0".to_owned();
    }
    let betrag = wert.abs();
    if fest {
        let nach = usize::try_from(-potenz(schritt)).unwrap_or(0);
        format!("{wert:.nach$}")
    } else {
        // Kürzeste Darstellung mit Exponent, auf den Schritt gerundet.
        let p = potenz(schritt);
        let gerundet = (wert / 10f64.powi(p)).round() * 10f64.powi(p);
        let hoch = potenz(betrag);
        let mantisse = gerundet / 10f64.powi(hoch);
        let nach = usize::try_from(hoch - p).unwrap_or(0);
        let text = format!("{mantisse:.nach$}");
        // Ohne Nullen am Ende, damit `5e3` neben `1e4` steht, nicht neben `1.0e4`.
        let text = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.')
        } else {
            &text
        };
        format!("{text}e{hoch}")
    }
}

/// Lineare Teilstriche in `[unten, oben]`: der kleinste Schritt 1, 2 oder 5 mal einer
/// Zehnerpotenz, mit dem höchstens sechs Striche entstehen; es sind mindestens drei,
/// sofern der Bereich nicht leer ist.
#[must_use]
pub fn linear(unten: f64, oben: f64) -> Vec<Teilstrich> {
    if !(unten.is_finite() && oben.is_finite()) || oben <= unten {
        return Vec::new();
    }
    let breite = oben - unten;
    let start = potenz(breite) - 2;
    for k in start..=start + 4 {
        for faktor in [1.0, 2.0, 5.0] {
            let schritt = faktor * 10f64.powi(k);
            let erster = ganz((unten / schritt).ceil());
            let letzter = ganz((oben / schritt).floor());
            let zahl = usize::try_from(letzter - erster + 1).unwrap_or(0);
            if zahl <= MEISTE {
                #[expect(clippy::cast_precision_loss, reason = "Index eines Teilstrichs, klein")]
                let fest = fest(
                    [erster, letzter].into_iter().map(|i| i as f64 * schritt),
                    schritt,
                );
                return (erster..=letzter)
                    .map(|i| {
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "Index eines Teilstrichs, klein"
                        )]
                        let wert = i as f64 * schritt;
                        Teilstrich {
                            wert,
                            text: beschriftung(wert, schritt, fest),
                        }
                    })
                    .collect();
            }
        }
    }
    Vec::new()
}

/// Logarithmische Teilstriche in `[unten, oben]` (beide positiv): Dekaden, bei weniger als
/// drei Dekaden zusätzlich 2 und 5 je Dekade, bei mehr als sechs nur jede n-te Dekade.
/// Ist der Bereich enger als eine Folge 1, 2, 5 hergibt, linear.
#[must_use]
pub fn logarithmisch(unten: f64, oben: f64) -> Vec<Teilstrich> {
    if !(unten.is_finite() && oben.is_finite()) || unten <= 0.0 || oben <= unten {
        return Vec::new();
    }
    let erste = potenz(unten);
    let letzte = potenz(oben) + 1;
    // Alle Striche gleich geschrieben: fest nur, wenn der ganze Bereich es zulässt.
    let fest = unten >= 1e-3 && oben < 1e5;
    let strich = |wert: f64| Teilstrich {
        wert,
        text: beschriftung(wert, wert, fest),
    };
    let dekaden: Vec<f64> = (erste..=letzte)
        .map(|k| 10f64.powi(k))
        .filter(|w| (unten..=oben).contains(w))
        .collect();
    if dekaden.len() >= WENIGSTE {
        let jede = dekaden.len().div_ceil(MEISTE);
        return dekaden.into_iter().step_by(jede).map(strich).collect();
    }
    let mit_zwischen: Vec<f64> = (erste..=letzte)
        .flat_map(|k| [1.0, 2.0, 5.0].map(|f| f * 10f64.powi(k)))
        .filter(|w| (unten..=oben).contains(w))
        .collect();
    if (WENIGSTE..=MEISTE + 3).contains(&mit_zwischen.len()) {
        mit_zwischen.into_iter().map(strich).collect()
    } else {
        linear(unten, oben)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eine_schreibweise_je_achse() {
        // Nicht 0.002 neben 5e-4.
        assert_eq!(
            texte(&linear(0.0, 0.0021)),
            ["0", "0.0005", "0.0010", "0.0015", "0.0020"]
        );
        let log = logarithmisch(1e-4, 0.05);
        assert!(
            log.iter().all(|t| t.text.contains('e')),
            "{:?}",
            texte(&log)
        );
    }

    fn texte(t: &[Teilstrich]) -> Vec<&str> {
        t.iter().map(|x| x.text.as_str()).collect()
    }

    #[test]
    fn linear_rund() {
        assert_eq!(texte(&linear(17.8, 99.2)), ["20", "40", "60", "80"]);
        assert_eq!(texte(&linear(0.01897, 0.1515)), ["0.05", "0.10", "0.15"]);
        assert_eq!(
            texte(&linear(0.0, 1.0)),
            ["0", "0.2", "0.4", "0.6", "0.8", "1.0"]
        );
        assert_eq!(
            texte(&linear(1e9, 5e9)),
            ["1e9", "2e9", "3e9", "4e9", "5e9"]
        );
        for (u, o) in [
            (17.8, 99.2),
            (0.01897, 0.1515),
            (3.2, 3.9),
            (-5.0, 7.0),
            (1e-6, 3e-6),
        ] {
            let n = linear(u, o).len();
            assert!((3..=6).contains(&n), "{u}..{o}: {n}");
        }
    }

    #[test]
    fn logarithmisch_dekaden_und_zwischen() {
        assert_eq!(
            texte(&logarithmisch(0.5, 2000.0)),
            ["1", "10", "100", "1000"]
        );
        assert_eq!(
            texte(&logarithmisch(0.15, 6.0)),
            ["0.2", "0.5", "1", "2", "5"]
        );
        assert!(logarithmisch(1e-12, 1e12).len() <= 6);
    }
}
