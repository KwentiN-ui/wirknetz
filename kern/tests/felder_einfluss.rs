//! M29 Teil 1: Einfluss der Kennzahlen bei Fragen mit Verläufen (Abnahme aus dem Auftrag).
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]
#![expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen wie im Konzept"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Belegung, Frage, Loesung, Modell, Ort, Struktur, Wirkform};

const BALKEN: &str = include_str!("../../modelle/balken.wn");
const HOCHLAUF: &str = include_str!("../../pruefung/modelle/hochlauf.wn");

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
    loese_mit(m, bekannt, gesucht, &[])
}

fn loese_mit(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
    nachweise: &[&str],
) -> Loesung<'static, 'static> {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht)
        .unwrap()
        .mit_nachweisen_aus_namen(m, nachweise)
        .unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(gf, &b).unwrap().loese().unwrap()
}

/// `d ln z / d ln x` aus dem Einfluss in seiner Form (Größen mit Vorzeichen mal ihrem
/// Wert).
fn exponent(m: &Modell, los: &Loesung<'_, '_>, gesucht: &str, bekannt: &str) -> f64 {
    assert!(!los.einfluss_offen(), "{:?}", los.einfluss_grund());
    let (z, x) = (
        m.groesse_id(gesucht).unwrap(),
        m.groesse_id(bekannt).unwrap(),
    );
    let e = los.einfluss(z, x).unwrap();
    let (wz, wx) = (los.wert(z).unwrap(), los.wert(x).unwrap());
    match e.form() {
        Wirkform::Exponent => e.wert(),
        Wirkform::RelativJeEinheit => e.wert() * wx,
        Wirkform::EinheitenJeRelativ => e.wert() / wz,
        Wirkform::Steigung => e.wert() * wx / wz,
    }
}

const STRECKENLAST: [(&str, f64); 7] = [
    ("q", 10e3),
    ("F", 0.0),
    ("a", 1.0),
    ("L", 2.0),
    ("E", 210e9),
    ("b", 0.05),
    ("h", 0.1),
];

/// Größte Durchbiegung unter Streckenlast: `f ∝ q L^4 / (E b h^3)`.
#[test]
fn exponenten_der_durchbiegung() {
    let m = modell(BALKEN);
    let los = loese(m, &STRECKENLAST, &["f"]);
    for (x, soll) in [
        ("h", -3.0),
        ("b", -1.0),
        ("E", -1.0),
        ("q", 1.0),
        ("L", 4.0),
    ] {
        let e = exponent(m, &los, "f", x);
        eprintln!("f nach {x}: {e}");
        assert!((e - soll).abs() < 1e-8, "f nach {x}: {e}, soll {soll}");
    }
}

/// Balken mit Lagerkraft als Größe.
fn balken_mit_lagerkraft() -> String {
    format!(
        "{BALKEN}\nquantity R [N] -1e9..1e9 \"Lagerkraft rechts\"\nblock Lagerkraft: R = -V(L)\n"
    )
}

/// Einzellast: Exponent der Lagerkraft nach dem Ort der Last gegen Differenzen.
#[test]
fn lagerkraft_nach_ort_der_einzellast() {
    let m = modell(&balken_mit_lagerkraft());
    let mut bekannt = vec![
        ("q", 0.0),
        ("F", 20e3),
        ("a", 1.2),
        ("L", 2.0),
        ("E", 210e9),
        ("b", 0.05),
        ("h", 0.1),
    ];
    let los = loese(m, &bekannt, &["R"]);
    let e = exponent(m, &los, "R", "a");
    let r = |a: f64, bekannt: &mut Vec<(&str, f64)>| {
        bekannt[2].1 = a;
        loese(m, bekannt, &["R"])
            .wert(m.groesse_id("R").unwrap())
            .unwrap()
    };
    let d = 1e-5;
    let differenz = (r(1.2 * (1.0 + d), &mut bekannt).ln() - r(1.2 * (1.0 - d), &mut bekannt).ln())
        / ((1.0 + d).ln() - (1.0 - d).ln());
    eprintln!("R nach a: {e}, Differenzen {differenz}");
    assert!((e - differenz).abs() < 1e-6 * differenz.abs().max(1.0));
    // Waage: Summe der Blöcke ist die Wirkung.
    let (z, x) = (m.groesse_id("R").unwrap(), m.groesse_id("a").unwrap());
    let einfluss = los.einfluss(z, x).unwrap();
    let antwort = wirknetz_kern::Antwort::aus(&los).unwrap();
    let wirkung = antwort
        .ergebnis(z)
        .unwrap()
        .wirkungen()
        .iter()
        .find(|w| w.bekannt() == x)
        .unwrap();
    let summe: f64 = wirkung
        .waage()
        .iter()
        .map(wirknetz_kern::Beitrag::wert)
        .sum();
    eprintln!("Waage {:?}", wirkung.waage());
    assert!((summe - einfluss.wert()).abs() < 1e-12 * einfluss.wert().abs().max(1.0));
}

/// Hochlauf: `t_95 ∝ J`.
#[test]
fn hochlaufzeit_nach_traegheit() {
    let m = modell(HOCHLAUF);
    let los = loese(
        m,
        &[
            ("t_end", 30.0),
            ("J", 2.0),
            ("T_k", 50.0),
            ("omega_0", 150.0),
        ],
        &["t_95"],
    );
    let e = exponent(m, &los, "t_95", "J");
    eprintln!("t_95 nach J: {e}");
    assert!((e - 1.0).abs() < 1e-8, "t_95 nach J: {e}");
}

const KNICK: &str = "domain x [m] 0..L \"Ort\"
quantity L [m] \"Länge\"
quantity E [Pa] \"E-Modul\"
quantity I [m^4] \"Flächenmoment\"
quantity F [N] 1e3..1e6 \"Druckkraft\"
quantity w(x) [m] \"Auslenkung\"
quantity phi(x) [1] \"Neigung\"
block Neigung: der(w) = phi
block Knickgleichung: der(phi) = -F/(E*I)*w
block Lager links: w(0) = 0
block Lager rechts: w(L) = 0
block Normierung: phi(0) = 1e-3
";

/// Knicklast nach Euler: `F ∝ E I / L²`.
#[test]
fn knicklast_nach_laenge() {
    let m = modell(KNICK);
    let los = loese(m, &[("L", 2.0), ("E", 210e9), ("I", 8.33e-8)], &["F"]);
    for (x, soll) in [("L", -2.0), ("E", 1.0), ("I", 1.0)] {
        let e = exponent(m, &los, "F", x);
        eprintln!("F nach {x}: {e}");
        assert!((e - soll).abs() < 1e-8, "F nach {x}: {e}");
    }
}

/// Umkehrfrage: Höhe für eine vorgegebene Durchbiegung, `h ∝ (q L^4 / (E b f))^(1/3)`.
#[test]
fn umkehrfrage_hoehe() {
    let m = modell(BALKEN);
    let los = loese(
        m,
        &[
            ("q", 10e3),
            ("F", 0.0),
            ("a", 1.0),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("f", 0.004),
        ],
        &["h"],
    );
    for (x, soll) in [
        ("f", -1.0 / 3.0),
        ("L", 4.0 / 3.0),
        ("E", -1.0 / 3.0),
        ("q", 1.0 / 3.0),
    ] {
        let e = exponent(m, &los, "h", x);
        eprintln!("h nach {x}: {e}");
        assert!((e - soll).abs() < 1e-8, "h nach {x}: {e}");
    }
}

/// Nachweis für alle Stellen: Auslastung `max|M| / (W sig_zul) ∝ q L² / (b h² sig_zul)`,
/// Exponenten an der ungünstigsten Stelle (Einspannung) über die Verläufe.
#[test]
fn grenzabstaende_eines_nachweises_ueber_den_verlauf() {
    let m = modell(BALKEN);
    let mut bekannt = STRECKENLAST.to_vec();
    bekannt.push(("sig_zul", 160e6));
    let los = loese_mit(
        m,
        &bekannt,
        &["f"],
        &["Nachweis Spannung", "Nachweis Durchbiegung"],
    );
    let antwort = wirknetz_kern::Antwort::aus(&los).unwrap();
    let [spannung, durchbiegung] = antwort.nachweise() else {
        panic!("zwei Nachweise");
    };
    let exponent = |n: &wirknetz_kern::Nachweis, x: &str| {
        let b = n.bewertung().unwrap();
        let x = m.groesse_id(x).unwrap();
        let a = b
            .grenzabstaende()
            .iter()
            .find(|a| a.bekannt() == x)
            .unwrap();
        assert_eq!(a.einfluss().form(), Wirkform::Exponent);
        a.einfluss().wert()
    };
    for (x, soll) in [("L", 2.0), ("b", -1.0), ("h", -2.0), ("sig_zul", -1.0)] {
        let e = exponent(spannung, x);
        eprintln!("Spannung nach {x}: {e}");
        assert!((e - soll).abs() < 1e-8, "Spannung nach {x}: {e}");
    }
    // f <= L/300: f ∝ L^4, also Auslastung ∝ L^3.
    let e = exponent(durchbiegung, "L");
    assert!((e - 3.0).abs() < 1e-8, "Durchbiegung nach L: {e}");
}

const SCHWINGUNG: &str = "domain x [m] 0..L \"Ort\"
quantity L [m] \"Länge\"
quantity k [1/m] \"Wellenzahl\"
quantity s [m] \"Spitze\"
quantity w(x) [m] \"Auslenkung\"
quantity phi(x) [1] \"Neigung\"
block Neigung: der(w) = phi
block Schwingung: der(phi) = -k^2*w
block Anfang: w(0) = 0[m]
block Steigung: phi(0) = 1
block Spitze: s = max(w)
";

/// Zwei gleich hohe Buckel (`sin` über mehr als zwei Perioden): Das Extrem ist knapp, der
/// Einfluss trotzdem bestimmt (`s = 1/k`); über einen Buckel allein nicht knapp.
#[test]
fn zwei_gleich_hohe_buckel_sind_knapp() {
    let m = modell(SCHWINGUNG);
    let los = loese(m, &[("L", 9.0), ("k", 1.0)], &["s"]);
    let e = exponent(m, &los, "s", "k");
    // Genau bis auf den Fehler des Gitters (Ziel 1e-8 je Intervall).
    assert!((e + 1.0).abs() < 1e-6, "s nach k: {e}");
    let [knapp] = los.knappe_extreme() else {
        panic!("{:?}", los.knappe_extreme());
    };
    assert!(knapp.abstand() < 1e-6, "{knapp:?}");
    let los = loese(m, &[("L", 3.0), ("k", 1.0)], &["s"]);
    assert!(los.knappe_extreme().is_empty());
}

/// Ort eines Extrems: `argmax(w) = π/(2k)` für `w = sin(k x)/k`, also Exponent −1 nach `k`.
#[test]
fn ort_des_maximums_nach_wellenzahl() {
    let text =
        format!("{SCHWINGUNG}quantity xs [m] \"Ort der Spitze\"\nblock Ort: xs = argmax(w)\n");
    let m = modell(&text);
    let los = loese(m, &[("L", 3.0), ("k", 1.0)], &["xs"]);
    let e = exponent(m, &los, "xs", "k");
    assert!((e + 1.0).abs() < 1e-10, "xs nach k: {e}");
    assert!(exponent(m, &los, "xs", "L").abs() < 1e-10);
}

/// Ort der größten Durchbiegung unter einer Einzellast nach dem Ort der Last, gegen
/// Differenzen.
#[test]
fn ort_der_groessten_durchbiegung_nach_ort_der_last() {
    let text = format!(
        "{BALKEN}\nquantity xf [m] \"Ort der Durchbiegung\"\nblock Ort: xf = argmax(abs(w))\n"
    );
    let m = modell(&text);
    let mut bekannt = vec![
        ("q", 0.0),
        ("F", 20e3),
        ("a", 0.6),
        ("L", 2.0),
        ("E", 210e9),
        ("b", 0.05),
        ("h", 0.1),
    ];
    let los = loese(m, &bekannt, &["xf"]);
    let e = exponent(m, &los, "xf", "a");
    let xf = |a: f64, bekannt: &mut Vec<(&str, f64)>| {
        bekannt[2].1 = a;
        loese(m, bekannt, &["xf"])
            .wert(m.groesse_id("xf").unwrap())
            .unwrap()
    };
    let d = 1e-5;
    let differenz = (xf(0.6 * (1.0 + d), &mut bekannt).ln()
        - xf(0.6 * (1.0 - d), &mut bekannt).ln())
        / ((1.0 + d).ln() - (1.0 - d).ln());
    eprintln!("xf nach a: {e}, Differenzen {differenz}");
    assert!(e.abs() > 0.01 && (e - differenz).abs() < 1e-6);
}

/// Teil 2: Ableitung des ganzen Verlaufs. Unter Streckenlast ist `w ∝ q / (E h^3)`: je
/// relativer Änderung `dw = w` nach `q`, `-w` nach `E`, `-3w` nach `h`; die Stützstellen
/// bleiben stehen.
#[test]
fn ableitung_des_verlaufs() {
    let m = modell(BALKEN);
    let los = loese(m, &STRECKENLAST, &["f", "w"]);
    let w = m.groesse_id("w").unwrap();
    let alle = los.verlauf_ableitungen(w).unwrap();
    let skala = los
        .verlauf(w)
        .unwrap()
        .werte()
        .iter()
        .fold(0.0_f64, |a, b| a.max(b.abs()));
    for (name, soll) in [("q", 1.0), ("E", -1.0), ("h", -3.0)] {
        let id = m.groesse_id(name).unwrap();
        let a = alle.iter().find(|a| a.bekannt() == id).unwrap();
        // Je Einheit bei Größen mit Vorzeichen (q hat den Bereich 0..1e6): mal dem Wert.
        let wert_p = STRECKENLAST.iter().find(|(n, _)| *n == name).unwrap().1;
        let relativ = if a.je_relativ() { 1.0 } else { wert_p };
        for ((wert, dx), dw) in a.werte().iter().zip(a.dx()).zip(a.dwerte()) {
            assert!(dx.abs() < 1e-15, "{name}: dx {dx}");
            let dw = dw * relativ;
            assert!(
                (dw - soll * wert).abs() < 1e-9 * skala,
                "{name}: dw {dw}, w {wert}"
            );
        }
    }
}

/// Wandernde Stützstellen: `w = sin(k x)/k` über `0..L`. Nach `L` wandern alle Stellen mit
/// (`dx = x` je relativer Änderung), der Wert an der wandernden Stelle ändert sich um
/// `w'(x)·x = cos(k x)·x`; nach `k` bleiben sie stehen, `dw = x cos(k x) - sin(k x)/k`.
#[test]
fn ableitung_des_verlaufs_mit_wandernden_stellen() {
    let m = modell(SCHWINGUNG);
    let (l, k) = (3.0, 1.3);
    let los = loese(m, &[("L", l), ("k", k)], &["s", "w"]);
    let w = m.groesse_id("w").unwrap();
    let alle = los.verlauf_ableitungen(w).unwrap();
    let nach = |n: &str| {
        let id = m.groesse_id(n).unwrap();
        alle.iter().find(|a| a.bekannt() == id).unwrap()
    };
    let a = nach("L");
    for ((x, dx), dw) in a.x().iter().zip(a.dx()).zip(a.dwerte()) {
        assert!((dx - x).abs() < 1e-12, "dx {dx} bei {x}");
        let soll = (k * x).cos() * x;
        assert!((dw - soll).abs() < 1e-7, "L: dw {dw}, soll {soll} bei {x}");
    }
    let a = nach("k");
    for ((x, dx), dw) in a.x().iter().zip(a.dx()).zip(a.dwerte()) {
        assert!(dx.abs() < 1e-15);
        let soll = x * (k * x).cos() - (k * x).sin() / k;
        assert!((dw - soll).abs() < 1e-7, "k: dw {dw}, soll {soll} bei {x}");
    }
}
