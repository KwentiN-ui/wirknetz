//! A1b Teil 2: Verläufe aus Abschnitten, deren Kante ein Kreisast mit senkrechter Tangente an
//! beiden Enden ist (voller Kreis, Halbkreis, Rohr), erreichen die Zielgenauigkeit.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::PI;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Belegung, Frage, Ort, Struktur};

const KREIS: &str = "\
sketch S [m] \"Voller Kreis\"
    point M 0.01, 0
    point R 0.02, 0
    circle M R
    fix M = 0.01, 0
    fix R = 0.02, 0
end
";

const HALBKREIS: &str = "\
sketch S [m] \"Halbkreis\"
    point M 0.01, 0
    point R 0.02, 0
    point C 0, 0
    arc M R C
    line C R
    fix M = 0.01, 0
    fix R = 0.02, 0
    horizontal M C
end
";

const ROHR: &str = "\
sketch S [m] \"Rohr\"
    point M 0.01, 0
    point R 0.02, 0
    point N 0.014, 0
    circle M R
    circle M N
    fix M = 0.01, 0
    fix R = 0.02, 0
    fix N = 0.014, 0
end
";

/// Fläche (`area`) und Integral des Querschnitts über die Breite (0,02 m) der Skizze `S`.
fn lauf(skizze: &str) -> Result<(f64, f64), String> {
    let text = format!(
        "{skizze}
domain x [m] 0..L \"Ort\"
quantity L [m] 0.. \"Breite\"
quantity A(x) [m] \"Schnittlänge\"
quantity V1 [m^2] \"Fläche\"
quantity V2 [m^2] \"Integral\"
block Schnitt: A = cut_y(S, x)
block V1: V1 = area(S)
block V2: V2 = integral(A, 0[m], L)
"
    );
    let gelesen = Quelltext::lies(&text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    let m: &'static _ = Box::leak(Box::new(gelesen.modell.unwrap()));
    let frage = Frage::aus_namen(m, &["L"], &["V1", "V2"]).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).map_err(|e| format!("{e:?}"))?));
    let mut b = Belegung::neu();
    b.setze(m.groesse_id("L").unwrap(), 0.02);
    let l = Ort::neu(gf, &b)
        .map_err(|e| format!("{e:?}"))?
        .loese()
        .map_err(|e| format!("{e}"))?;
    let w = |n: &str| m.groesse_id(n).and_then(|g| l.wert(g)).unwrap_or(f64::NAN);
    Ok((w("V1"), w("V2")))
}

fn pruefe(skizze: &str, flaeche: f64) {
    let (v1, v2) = lauf(skizze).unwrap();
    assert!((v1 / flaeche - 1.0).abs() < 1e-9, "{v1} {flaeche}");
    assert!((v2 / v1 - 1.0).abs() < 1e-7, "{v1} {v2}");
}

#[test]
fn voller_kreis_integral_gleich_flaeche() {
    pruefe(KREIS, PI * 1e-4);
}

#[test]
fn halbkreis_integral_gleich_flaeche() {
    pruefe(HALBKREIS, PI * 1e-4 / 2.0);
}

#[test]
fn rohr_integral_gleich_flaeche() {
    pruefe(ROHR, PI * (1e-4 - 0.004_f64.powi(2)));
}
