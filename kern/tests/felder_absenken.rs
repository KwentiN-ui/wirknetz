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
quantity L [m] 0.. \"Länge\"
quantity q [N/m] 0.. \"Last am Ende\"
quantity Q0 [N] 0.. \"Querkraft am Anfang\"
quantity QL [N] 0.. \"Querkraft am Ende\"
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
quantity L [m] 0.. \"Länge\"
quantity uL [m^2] 0.. \"Wert am Ende\"
quantity s [m] 0.. \"Spanne\"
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
quantity L [m] 0.. \"Länge\"
quantity c [m] 0.. \"Länge der Abnahme\"
quantity a [1] 0.. \"Anfangswert\"
quantity yL [1] 0.. \"Wert am Ende\"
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

const HOCHLAUF: &str = "domain t [s] 0..t_end \"Zeit\"
quantity t_end [s] 0.. \"betrachtete Dauer\"
quantity J [kg*m^2] 1e-6..1e3 \"Trägheitsmoment\"
quantity T_k [N*m] 0.. \"Kippmoment\"
quantity omega_0 [1/s] 0.. \"Leerlaufdrehzahl\"
quantity t_95 [s] 0.. \"Hochlaufzeit bis 95 %\"
quantity omega(t) [1/s] \"Winkelgeschwindigkeit\"
block Bewegung: J*der(omega) = T_k*(1 - omega/omega_0)
block Stillstand: omega(0[s]) = 0[1/s]
block Hochlaufzeit: t_95 = first(omega >= 0.95*omega_0)
";

/// `first` als Bedingung: Welches Trägheitsmoment braucht 2 s bis 95 %?
#[test]
fn first_als_bedingung() {
    let m = modell(HOCHLAUF);
    let (tk, w0, t95) = (50.0_f64, 150.0, 2.0);
    let los = loese(
        m,
        &[("t_end", 10.0), ("T_k", tk), ("omega_0", w0), ("t_95", t95)],
        &["J"],
    );
    let j = wert(&los, m, "J");
    let soll = t95 * tk / (w0 * 20.0_f64.ln());
    assert!((j / soll - 1.0).abs() < 1e-8, "J = {j}, soll {soll}");
}

const BALKEN: &str = include_str!("../../modelle/balken.wn");

/// `argmax` als Bedingung: Wie groß muss die Streckenlast sein, damit die größte
/// Durchbiegung bei `xf` liegt? Gegenprobe vorwärts.
#[test]
fn argmax_als_bedingung() {
    let text = format!(
        "{BALKEN}\nquantity xf [m] 0.. \"Ort der größten Durchbiegung\"\nblock Ort: xf = argmax(abs(w))\n"
    );
    let m = modell(&text);
    let fest = [
        ("F", 20e3),
        ("a", 1.2),
        ("L", 2.0),
        ("E", 210e9),
        ("b", 0.05),
        ("h", 0.1),
    ];
    let mut vor = fest.to_vec();
    vor.push(("q", 10e3));
    let xf = wert(&loese(m, &vor, &["xf"]), m, "xf");
    let mut um = fest.to_vec();
    um.push(("xf", xf));
    let los = loese(m, &um, &["q"]);
    let q = wert(&los, m, "q");
    assert!((q / 10e3 - 1.0).abs() < 1e-7, "q = {q}, xf = {xf}");
}
