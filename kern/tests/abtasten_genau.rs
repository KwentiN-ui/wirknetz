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

/// Fläche (`area`) und Integral des Querschnitts über die Breite (0,02 m) der Skizze `S`;
/// `bekannt`: Die Breite `L` ist gegeben, sonst folgt sie als `max_x(S)` aus der Skizze.
fn lauf(skizze: &str, bekannt: bool) -> Result<(f64, f64), String> {
    let breite = if bekannt {
        ""
    } else {
        "block Breite: L = S.max_x()"
    };
    let text = format!(
        "{skizze}
domain x [m] 0..L \"Ort\"
quantity L [m] 0.01..1 \"Breite\"
quantity A(x) [m] \"Schnittlänge\"
quantity V1 [m^2] \"Fläche\"
quantity V2 [m^2] \"Integral\"
{breite}
block Schnitt: A = S.cut_y(x)
block V1: V1 = S.area()
block V2: V2 = integral(A, 0[m], L)
"
    );
    let gelesen = Quelltext::lies(&text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    let m: &'static _ = Box::leak(Box::new(gelesen.modell.unwrap()));
    let bekannte: &[&str] = if bekannt { &["L"] } else { &[] };
    let frage = Frage::aus_namen(m, bekannte, &["V1", "V2"]).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).map_err(|e| format!("{e:?}"))?));
    let mut b = Belegung::neu();
    if bekannt {
        b.setze(m.groesse_id("L").unwrap(), 0.02);
    }
    let l = Ort::neu(gf, &b)
        .map_err(|e| format!("{e:?}"))?
        .loese()
        .map_err(|e| format!("{e}"))?;
    let w = |n: &str| m.groesse_id(n).and_then(|g| l.wert(g)).unwrap_or(f64::NAN);
    Ok((w("V1"), w("V2")))
}

fn pruefe(skizze: &str, flaeche: f64, bekannt: bool) {
    let (v1, v2) = lauf(skizze, bekannt).unwrap();
    assert!((v1 / flaeche - 1.0).abs() < 1e-9, "{v1} {flaeche}");
    assert!((v2 / v1 - 1.0).abs() < 1e-7, "{v1} {v2}");
}

const ROHR_FLAECHE: f64 = PI * (1e-4 - 0.004 * 0.004);

#[test]
fn voller_kreis_integral_gleich_flaeche() {
    pruefe(KREIS, PI * 1e-4, true);
}

#[test]
fn halbkreis_integral_gleich_flaeche() {
    pruefe(HALBKREIS, PI * 1e-4 / 2.0, true);
}

#[test]
fn rohr_integral_gleich_flaeche() {
    pruefe(ROHR, ROHR_FLAECHE, true);
}

/// `L = S.max_x()` unbekannt, wie es das Werkzeug "Verlauf abgreifen" der App schreibt: Das
/// Gebietsende liegt eine Rundung hinter dem Scheitel des Kreises, ohne dass die Rechnung
/// scheitert (die Wurzel dort hat keine endliche Ableitung).
#[test]
fn breite_aus_der_skizze_gesucht() {
    let t = std::time::Instant::now();
    pruefe(KREIS, PI * 1e-4, false);
    pruefe(ROHR, ROHR_FLAECHE, false);
    pruefe(HALBKREIS, PI * 1e-4 / 2.0, false);
    assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
}
