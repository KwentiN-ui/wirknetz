//! A4 Teil 3: `der(f)` und `der(f, 2)` eines Verlaufs, den eine Formel gibt (auch ein
//! Fallblock und `ray`), gegen die Ableitung von Hand.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::PI;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Belegung, Frage, Loesung, Modell, Ort, Struktur};

fn modell(t: &str) -> &'static Modell {
    let gelesen = Quelltext::lies(t).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

fn loese(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
) -> Result<Loesung<'static, 'static>, String> {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht).map_err(|e| format!("{e:?}"))?;
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).map_err(|e| e.to_string())?));
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(gf, &b)
        .map_err(|e| e.to_string())?
        .loese()
        .map_err(|e| e.to_string())
}

fn wert(los: &Loesung<'_, '_>, m: &Modell, name: &str) -> f64 {
    los.wert(m.groesse_id(name).unwrap()).unwrap()
}

const KENN: &str = "
quantity Vmax [m] \"größte Ableitung\"
quantity Vmin [m] \"kleinste Ableitung\"
quantity Amax [m] \"größte zweite Ableitung\"
quantity Amin [m] \"kleinste zweite Ableitung\"
block V1: Vmax = max(v)
block V2: Vmin = min(v)
block A1: Amax = max(a)
block A2: Amin = min(a)
";

/// `s = 0,5 sin(2 phi)` und `s = 2 phi`: `der` und `der(…, 2)` wie von Hand.
#[test]
fn sinus_und_gerade() {
    let t = format!(
        "domain phi [rad] 0..2*pi \"Winkel\"
quantity s(phi) [m] \"Weg\"
quantity v(phi) [m] \"erste Ableitung\"
quantity a(phi) [m] \"zweite Ableitung\"
block S: s = 0.5[m]*sin(2*phi)
block V: v = der(s)
block A: a = der(s, 2)
{KENN}"
    );
    let m = modell(&t);
    let los = loese(m, &[], &["Vmax", "Vmin", "Amax", "Amin"]).unwrap();
    assert!((wert(&los, m, "Vmax") - 1.0).abs() < 1e-6);
    assert!((wert(&los, m, "Vmin") + 1.0).abs() < 1e-6);
    assert!((wert(&los, m, "Amax") - 2.0).abs() < 1e-6);
    assert!((wert(&los, m, "Amin") + 2.0).abs() < 1e-6);

    let t = format!(
        "domain phi [rad] 0..2*pi \"Winkel\"
quantity s(phi) [m] \"Weg\"
quantity v(phi) [m] \"erste Ableitung\"
quantity a(phi) [m] \"zweite Ableitung\"
block S: s = 2*phi*1[m]
block V: v = der(s)
block A: a = der(s, 2)
{KENN}"
    );
    let m = modell(&t);
    let los = loese(m, &[], &["Vmax", "Vmin", "Amax", "Amin"]).unwrap();
    assert!((wert(&los, m, "Vmax") - 2.0).abs() < 1e-9);
    assert!((wert(&los, m, "Vmin") - 2.0).abs() < 1e-9);
    assert!(wert(&los, m, "Amax").abs() < 1e-9);
}

/// Ein Fallblock mit Knick: je Fall abgeleitet, am Knick springt die Ableitung.
#[test]
fn fallblock_mit_knick() {
    let t = format!(
        "domain phi [rad] 0..2*pi \"Winkel\"
quantity s(phi) [m] \"Weg\"
quantity v(phi) [m] \"erste Ableitung\"
quantity a(phi) [m] \"zweite Ableitung\"
cases S:
    if phi <= 1: s = phi^2*1[m]
    else: s = (2*phi - 1)*1[m]
block V: v = der(s)
block A: a = der(s, 2)
{KENN}"
    );
    let m = modell(&t);
    let los = loese(m, &[], &["Vmax", "Vmin", "Amax", "Amin"]).unwrap();
    // v = 2 phi bis 1 (also bis 2), danach 2.
    assert!(
        (wert(&los, m, "Vmax") - 2.0).abs() < 1e-6,
        "{}",
        wert(&los, m, "Vmax")
    );
    assert!(wert(&los, m, "Vmin").abs() < 1e-6);
    // a = 2 bis 1, danach 0.
    assert!((wert(&los, m, "Amax") - 2.0).abs() < 1e-6);
    assert!(wert(&los, m, "Amin").abs() < 1e-6);
}

/// `ray` auf einem außermittigen Kreis: Ableitung und zweite Ableitung gegen die Formel von Hand.
#[test]
#[cfg_attr(debug_assertions, ignore = "zu langsam im Debug-Profil (20 s)")]
fn ray_auf_aussermittigem_kreis() {
    let t = format!(
        "sketch K [mm] \"Kreis\"
    point C 10, 5
    point R 35, 5
    point M 0, 0
    circle C R
    fix C = 10, 5
    fix M = 0, 0
    horizontal C R
    radius C R = 25[mm]
end
domain phi [rad] 0..2*pi \"Winkel\"
quantity s(phi) [m] \"Abstand\"
quantity v(phi) [m] \"erste Ableitung\"
quantity a(phi) [m] \"zweite Ableitung\"
block S: s = ray(K, M, phi)
block V: v = der(s)
block A: a = der(s, 2)
{KENN}"
    );
    let m = modell(&t);
    let los = loese(m, &[], &["Vmax", "Amin"]).unwrap();
    let (d, r, al) = (125.0_f64.sqrt() * 1e-3, 25e-3, 5.0_f64.atan2(10.0));
    let rho = |p: f64| {
        let th = p - al;
        d * th.cos() + (r * r - d * d * th.sin().powi(2)).sqrt()
    };
    let n = 200_000;
    let h = 2.0 * PI / f64::from(n);
    let (mut vmax, mut amin) = (f64::MIN, f64::MAX);
    for i in 0..=n {
        let p = f64::from(i) * h;
        let v = (rho(p + h) - rho(p - h)) / (2.0 * h);
        let a = (rho(p + h) - 2.0 * rho(p) + rho(p - h)) / (h * h);
        vmax = vmax.max(v);
        amin = amin.min(a);
    }
    for (name, soll) in [("Vmax", vmax), ("Amin", amin)] {
        let ist = wert(&los, m, name);
        assert!(
            (ist - soll).abs() < 2e-5 * soll.abs().max(1e-3),
            "{name}: {ist} statt {soll}"
        );
    }
}

/// Springt der Verlauf selbst an der Grenze der Fälle, gibt es keine Ableitung: Meldung in Worten.
#[test]
fn sprung_des_verlaufs_wird_gemeldet() {
    let t = format!(
        "domain phi [rad] 0..2*pi \"Winkel\"
quantity s(phi) [m] \"Weg\"
quantity v(phi) [m] \"erste Ableitung\"
quantity a(phi) [m] \"zweite Ableitung\"
cases S:
    if phi <= 1: s = 1[m]
    else: s = 2[m]
block V: v = der(s)
block A: a = der(s, 2)
{KENN}"
    );
    let m = modell(&t);
    let Err(fehler) = loese(m, &[], &["Vmax"]) else {
        panic!("sollte scheitern");
    };
    assert!(
        fehler.contains("springt") || fehler.contains("jumps"),
        "{fehler}"
    );
}

/// Die Welle springt am Absatz: `der(top(…))` meldet den Absatz, ohne Absatz rechnet es.
#[test]
fn absatz_der_skizze_wird_gemeldet() {
    let welle = |c: &str| {
        format!(
            "sketch Welle [mm] \"Kontur\"
    point O 0, 0
    point A 0, 15
    point B 40, 15
    point C 40, {c}
    point D 120, {c}
    point E 120, 15
    point F 160, 15
    point G 160, 0
    line O A
    line A B
    line B C
    line C D
    line D E
    line E F
    line F G
    line G O
    fix O = 0, 0
    fix A = 0, 15
    fix B = 40, 15
    fix C = 40, {c}
    fix D = 120, {c}
    fix E = 120, 15
    fix F = 160, 15
    fix G = 160, 0
end
domain x [m] 0..0.16 \"Ort\"
quantity r(x) [m] \"Radius\"
quantity v(x) [1] \"Steigung\"
quantity Vmax [1] \"größte Steigung\"
block R: r = top(Welle, x)
block V: v = der(r)
block V1: Vmax = max(abs(v))
"
        )
    };
    let m = modell(&welle("20"));
    let Err(fehler) = loese(m, &[], &["Vmax"]) else {
        panic!("sollte scheitern");
    };
    assert!(
        fehler.contains("springt") || fehler.contains("jumps"),
        "{fehler}"
    );
    assert!(
        fehler.contains("0.04 m") && fehler.contains("0.015 m") && fehler.contains("0.02 m"),
        "{fehler}"
    );
    // Ohne Absatz keine Stufe: die Steigung ist 0.
    let m = modell(&welle("15"));
    let los = loese(m, &[], &["Vmax"]).unwrap();
    assert!(wert(&los, m, "Vmax").abs() < 1e-9);
}

/// Der Einfluss geht durch die abgeleitete Formel: `Amax = 4 A` (zweite Ableitung von
/// `A sin(2 phi)`), also Exponent 1 für `A`.
#[test]
fn einfluss_durch_die_ableitung() {
    use wirknetz_kern::Wirkform;
    let t = "domain phi [rad] 0..2*pi \"Winkel\"
quantity A [m] \"Amplitude\"
quantity s(phi) [m] \"Weg\"
quantity a(phi) [m] \"zweite Ableitung\"
quantity Amax [m] \"größte zweite Ableitung\"
block S: s = A*sin(2*phi)
block B: a = der(s, 2)
block K: Amax = max(a)
";
    let m = modell(t);
    let los = loese(m, &[("A", 0.01)], &["Amax"]).unwrap();
    assert!((wert(&los, m, "Amax") - 0.04).abs() < 1e-8);
    assert!(!los.einfluss_offen(), "{:?}", los.einfluss_grund());
    let (z, x) = (m.groesse_id("Amax").unwrap(), m.groesse_id("A").unwrap());
    let e = los.einfluss(z, x).unwrap();
    let (wz, wx) = (los.wert(z).unwrap(), los.wert(x).unwrap());
    let exponent = match e.form() {
        Wirkform::Exponent => e.wert(),
        Wirkform::RelativJeEinheit => e.wert() * wx,
        Wirkform::EinheitenJeRelativ => e.wert() / wz,
        Wirkform::Steigung => e.wert() * wx / wz,
    };
    assert!((exponent - 1.0).abs() < 1e-4, "{exponent}");
}
