//! M28 Teil C: Kennzahlen in Feldblöcken, verschachtelte Kennzahlen und laufende
//! Integrale werden innere Größen mit eigener Bedingung.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Belegung, Frage, Loesung, Modell, Ort, Struktur};

fn modell(text: &str) -> &'static Modell {
    let gelesen = Quelltext::lies(text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

fn loese(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
) -> Loesung<'static, 'static> {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(gf, &b).unwrap().loese().unwrap()
}

fn wert(los: &Loesung<'_, '_>, m: &Modell, name: &str) -> f64 {
    los.wert(m.groesse_id(name).unwrap()).unwrap()
}

/// `integral(q, 0, x)` als Verlauf: Querkraft unter einer Dreieckslast.
#[test]
fn laufendes_integral_als_verlauf() {
    let m = modell(
        "domain x [m] 0..L \"Ort\"
quantity L [m] \"Länge\"
quantity q [N/m] \"Last am Ende\"
quantity Q0 [N] \"Querkraft am Anfang\"
quantity QL [N] \"Querkraft am Ende\"
quantity qx(x) [N/m] \"Last\"
quantity Q(x) [N] \"Querkraft\"
block Last: qx = q*x/L
block Querkraft: Q = Q0 - integral(qx, 0[m], x)
block Ende: QL = Q(L)
",
    );
    // Innere Größen stehen nicht im Bild.
    assert!(
        m.bildelemente()
            .all(|e| m.bildname(e).is_some_and(|(_, n)| !n.contains("integral")))
    );
    let (l, q, q0) = (2.0, 3e3, 5e3);
    let los = loese(m, &[("L", l), ("q", q), ("Q0", q0)], &["QL"]);
    let ql = wert(&los, m, "QL");
    let soll = q0 - q * l / 2.0;
    assert!((ql / soll - 1.0).abs() < 1e-10, "QL = {ql}, soll {soll}");
}

/// `max(v)` in einem Feldblock und eine Kennzahl in einer Kennzahl.
#[test]
fn kennwert_im_feldblock_und_verschachtelt() {
    let m = modell(
        "domain x [m] 0..L \"Ort\"
quantity L [m] \"Länge\"
quantity uL [m^2] \"Wert am Ende\"
quantity s [m] \"Spanne\"
quantity v(x) [m] \"Ort als Verlauf\"
quantity u(x) [m^2] \"Fläche\"
block Steigung: der(v) = 1
block Anfang v: v(0[m]) = 0[m]
block Fläche: der(u) = max(v)
block Anfang u: u(0[m]) = 0[m^2]
block Ende: uL = u(L)
block Spanne: s = max(v - v(0[m]))
",
    );
    let l = 1.5;
    let los = loese(m, &[("L", l)], &["uL", "s"]);
    let ul = wert(&los, m, "uL");
    assert!((ul / (l * l) - 1.0).abs() < 1e-10, "uL = {ul}");
    let s = wert(&los, m, "s");
    assert!((s / l - 1.0).abs() < 1e-10, "s = {s}");
}

/// Kennwert, der vom selben Verlauf abhängt: `der(y) = -y*max(y)/c`, gelöst im selben Teil.
#[test]
fn kennwert_gekoppelt() {
    let m = modell(
        "domain x [m] 0..L \"Ort\"
quantity L [m] \"Länge\"
quantity c [m] \"Länge der Abnahme\"
quantity a [1] \"Anfangswert\"
quantity yL [1] \"Wert am Ende\"
quantity y(x) [1] \"Verlauf\"
block Abnahme: der(y) = -y*max(y)/c
block Anfang: y(0[m]) = a
block Ende: yL = y(L)
",
    );
    let (l, c, a) = (2.0_f64, 1.0, 1.5);
    let los = loese(m, &[("L", l), ("c", c), ("a", a)], &["yL"]);
    let yl = wert(&los, m, "yL");
    let soll = a * (-a * l / c).exp();
    assert!((yl / soll - 1.0).abs() < 1e-8, "yL = {yl}, soll {soll}");
}
