//! Die eine Formatierfunktion für Zahlen.

/// Zahl mit vier signifikanten Stellen. Ab `1e5` und unter `1e-3` (Betrag) in technischer
/// Schreibweise mit Exponent als Vielfaches von 3, etwa `210.0e9` oder `503.6e-6`.
#[must_use]
pub fn zahl(x: f64) -> String {
    if !x.is_finite() {
        return format!("{x}");
    }
    if x == 0.0 {
        return "0".to_owned();
    }
    let betrag = x.abs();
    if (1e-3..1e5).contains(&betrag) {
        return mit_stellen(x);
    }
    let mut exponent = zehnerpotenz(betrag).div_euclid(3) * 3;
    let mut mantisse = x / 10f64.powi(exponent);
    // Rundung kann 999.95 zu 1000 machen: dann eine Stufe weiter.
    if mit_stellen(mantisse.abs()).starts_with("1000") {
        exponent += 3;
        mantisse = x / 10f64.powi(exponent);
    }
    format!("{}e{exponent}", mit_stellen(mantisse))
}

/// Exponent mit Vorzeichen, etwa `+0.9500` oder `-1.850`.
#[must_use]
pub fn exponent(x: f64) -> String {
    if x > 0.0 {
        format!("+{}", zahl(x))
    } else {
        zahl(x)
    }
}

/// Exponent einer Wirkung: ohne Einfluss genau `0`, sonst wie [`exponent`]. Der Kern meldet
/// „kein Einfluss“ mit einer Toleranz; der Rest der Rechnung (etwa `-111.0e-18`) ist Rauschen.
#[must_use]
pub fn wirkung(e: protokoll::Exponent) -> String {
    match e.richtung {
        protokoll::Richtung::KeinEinfluss => "0".to_owned(),
        protokoll::Richtung::Steigt | protokoll::Richtung::Faellt => exponent(e.wert),
    }
}

/// Wert mit Unschärfe im selben Format: dieselbe Schreibweise und Zehnerpotenz wie
/// [`zahl`] für den Wert, beide mit so vielen Nachkommastellen, dass auch die erste
/// geltende Stelle der Unschärfe steht, etwa `0.06200 ± 0.00050` oder `210.0e9 ± 5.0e9`.
#[must_use]
pub fn mit_unschaerfe(wert: f64, unschaerfe: f64) -> String {
    let text = zahl(wert);
    if !wert.is_finite() || !unschaerfe.is_finite() || unschaerfe <= 0.0 {
        return format!("{text} ± {}", zahl(unschaerfe));
    }
    let (mantisse, hoch) = match text.split_once('e') {
        Some((m, e)) => (m, e.parse::<i32>().unwrap_or(0)),
        None => (text.as_str(), 0),
    };
    let stellen = mantisse.split_once('.').map_or(0, |(_, n)| n.len());
    let teiler = 10f64.powi(hoch);
    let u = unschaerfe / teiler;
    let noetig = usize::try_from(-zehnerpotenz(u)).unwrap_or(0);
    let nach = stellen.max(noetig);
    let w = wert / teiler;
    if hoch == 0 {
        format!("{w:.nach$} ± {u:.nach$}")
    } else {
        format!("{w:.nach$}e{hoch} ± {u:.nach$}e{hoch}")
    }
}

/// `floor(log10(betrag))` für endliche positive Zahlen; liegt zwischen -324 und 308.
#[expect(
    clippy::cast_possible_truncation,
    reason = "log10 einer endlichen f64 liegt zwischen -324 und 309"
)]
fn zehnerpotenz(betrag: f64) -> i32 {
    betrag.log10().floor() as i32
}

/// Vier signifikante Stellen ohne Exponent.
fn mit_stellen(x: f64) -> String {
    let vor = zehnerpotenz(x.abs()) + 1;
    let nach = usize::try_from(4 - vor).unwrap_or(0);
    let text = format!("{x:.nach$}");
    // Rundet die Zahl über eine Zehnerpotenz (0.99996 zu 1.0000), eine Stelle weniger.
    let uebergelaufen = text
        .trim_start_matches('-')
        .parse::<f64>()
        .is_ok_and(|g| g >= 10f64.powi(vor));
    if uebergelaufen && nach > 0 {
        let nach = nach - 1;
        format!("{x:.nach$}")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vier_stellen_und_technisch() {
        assert_eq!(zahl(0.0), "0");
        assert_eq!(zahl(9454.3), "9454");
        assert_eq!(zahl(1.587_2), "1.587");
        assert_eq!(zahl(-0.050_57), "-0.05057");
        assert_eq!(zahl(1.004_97e-3), "0.001005");
        assert_eq!(zahl(5.036e-4), "503.6e-6");
        assert_eq!(zahl(210e9), "210.0e9");
        assert_eq!(zahl(1e5), "100.0e3");
        assert_eq!(zahl(99_999.9), "100000");
        assert_eq!(zahl(999.96e-6), "1.000e-3");
        assert_eq!(exponent(0.95), "+0.9500");
        let rauschen = protokoll::Exponent {
            wert: -111.0e-18,
            richtung: protokoll::Richtung::KeinEinfluss,
        };
        assert_eq!(wirkung(rauschen), "0");
    }

    #[test]
    fn unschaerfe_im_format_des_werts() {
        assert_eq!(mit_unschaerfe(0.062, 0.0005), "0.06200 ± 0.00050");
        assert_eq!(mit_unschaerfe(0.030, 0.005), "0.03000 ± 0.00500");
        assert_eq!(mit_unschaerfe(40.0, 0.25), "40.00 ± 0.25");
        assert_eq!(mit_unschaerfe(210e9, 5e9), "210.0e9 ± 5.0e9");
    }
}
