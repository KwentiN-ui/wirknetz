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

/// Teil 3: Das leichteste Rechteck unter Streckenlast. Die Spannung an der Einspannung
/// (`M = qL²/8`) bindet, die Breite liegt am unteren Rand: `h = sqrt(6 M / (b σ))`.
#[test]
fn leichtester_balken() {
    let m = modell(BALKEN);
    let stellung = m.frage("Leichtester").unwrap().stellung().unwrap();
    let struktur = Struktur::neu(m);
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let ergebnis = wirknetz_kern::Mehrstart::neu(&stellung.bestes(&geprueft).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();
    let wirknetz_kern::Bestes::Gefunden(g) = &ergebnis.bestes else {
        panic!("{:?}", ergebnis.bestes);
    };
    let werte: std::collections::HashMap<&str, f64> = g
        .ort
        .frei()
        .iter()
        .map(|(id, w)| (m.groesse(*id).unwrap().name(), *w))
        .collect();
    let (b, h) = (werte["b"], werte["h"]);
    let moment: f64 = 10e3 * 2.0 * 2.0 / 8.0;
    let soll = (6.0 * moment / (0.01 * 160e6)).sqrt();
    eprintln!("b {b}, h {h}, soll h {soll}");
    assert!((b - 0.01).abs() < 1e-9 && (h / soll - 1.0).abs() < 1e-6);
}

/// Teil 3: Frage über einen Bereich mit Verläufen. `f ∝ q L^4`, Spannung `∝ q L^2`: Beide
/// am schweren, langen Balken; die Durchbiegung `L/300` am schweren, kurzen nicht.
#[test]
fn baureihe_ueber_einen_bereich() {
    let m = modell(BALKEN);
    let stellung = m.frage("Baureihe").unwrap().stellung().unwrap();
    let struktur = Struktur::neu(m);
    let frage = struktur.pruefe(stellung.frage()).unwrap();
    let antwort =
        wirknetz_kern::bereichsantwort(&frage, stellung.belegung(), stellung.bereiche()).unwrap();
    let ergebnis = antwort.ergebnis();
    assert!(!ergebnis.abgebrochen() && ergebnis.nicht_rechenbar().is_none());
    let (q, l) = (m.groesse_id("q").unwrap(), m.groesse_id("L").unwrap());
    let f = antwort.gesucht(m.groesse_id("f").unwrap()).unwrap();
    let band = f.band().unwrap();
    let gross = band.groesster();
    assert_eq!(gross.stelle().wert(q), Some(15e3));
    assert_eq!(gross.stelle().wert(l), Some(2.5));
    let f0 = loese(
        m,
        &[
            ("q", 10e3),
            ("F", 0.0),
            ("a", 1.0),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("h", 0.1),
        ],
        &["f"],
    )
    .wert(m.groesse_id("f").unwrap())
    .unwrap();
    let soll = f0 * 1.5 * 1.25_f64.powi(4);
    assert!(
        (gross.wert() / soll - 1.0).abs() < 1e-9,
        "{} {soll}",
        gross.wert()
    );
    // Der Nachweis über alle Stellen zählt mit: `M = qL²/8` an der Einspannung.
    let spannung = antwort
        .nachweis(m.block_id("Nachweis Spannung").unwrap())
        .unwrap();
    let soll = 15e3 * 2.5 * 2.5 / 8.0 / (0.05 * 0.1 * 0.1 / 6.0) / 160e6;
    assert!((spannung.schlechteste.wert() / soll - 1.0).abs() < 1e-9);
    assert_eq!(spannung.schlechteste.stelle().wert(l), Some(2.5));
    assert_eq!(antwort.nachweise().len(), 2);
}

/// Teil 3: Unschärfe über Verläufe. `f ∝ q/E`, Spannung hängt nicht von `E` ab.
#[test]
fn unschaerfe_mit_verlaeufen() {
    let text = BALKEN
        .replace(
            "quantity E       [Pa]                     \"Elastizitätsmodul\"",
            "quantity E       [Pa]    uncertain 200e9..215e9 \"Elastizitätsmodul\"",
        )
        .replace(
            "quantity q       [N/m]   demand 0..1e6    \"Streckenlast\"",
            "quantity q       [N/m]   uncertain 9e3..11e3 \"Streckenlast\"",
        );
    let m = modell(&text);
    let frage = Frage::aus_namen(m, &["q", "F", "a", "L", "E", "b", "h", "sig_zul"], &["f"])
        .unwrap()
        .mit_nachweisen_aus_namen(m, &["Nachweis Durchbiegung", "Nachweis Spannung"])
        .unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let frage = s.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    for (n, w) in STRECKENLAST.iter().chain(&[("sig_zul", 160e6)]) {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    let u = wirknetz_kern::unschaerfe(&frage, &b).unwrap();
    let f = m.groesse_id("f").unwrap();
    let band = u.band(f).unwrap();
    let f0 = band.am_wert().unwrap();
    let b = band.band().unwrap();
    let (klein, gross) = (b.kleinster().wert(), b.groesster().wert());
    assert!(
        (klein / (f0 * 0.9 * 210.0 / 215.0) - 1.0).abs() < 1e-9,
        "{klein}"
    );
    assert!(
        (gross / (f0 * 1.1 * 210.0 / 200.0) - 1.0).abs() < 1e-9,
        "{gross}"
    );
    let spannung =
        wirknetz_kern::Kastenziel::Nachweis(m.block_id("Nachweis Spannung").unwrap().into());
    let nur_e = u.anteil(spannung, m.groesse_id("E").unwrap()).unwrap();
    assert!(nur_e.breite() < 1e-9, "{nur_e:?}");
}

/// Teil 3: Band des ganzen Verlaufs. Nur Streckenlast: `w(s·L) ∝ q L^4 / E` an jedem
/// Anteil `s`. `a` verschiebt nur die Stützstellen (ohne Einzellast) und ändert das Band nicht.
#[test]
fn band_des_verlaufs() {
    let m = modell(BALKEN);
    let frage = Frage::aus_namen(m, &["q", "F", "a", "L", "E", "b", "h"], &["f", "w"]).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let frage = s.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    for (n, w) in STRECKENLAST {
        b.setze(m.groesse_id(n).unwrap(), w);
    }
    let id = |n: &str| m.groesse_id(n).unwrap();
    let kasten = [
        wirknetz_kern::Kastengroesse::neu(id("q"), 9e3, 11e3).unwrap(),
        wirknetz_kern::Kastengroesse::neu(id("L"), 1.8, 2.2).unwrap(),
        wirknetz_kern::Kastengroesse::neu(id("E"), 200e9, 215e9).unwrap(),
        wirknetz_kern::Kastengroesse::neu(id("a"), 0.5, 1.5).unwrap(),
    ];
    let band = wirknetz_kern::verlaufsband(&frage, &b, &kasten, id("w"), 21).unwrap();
    assert_eq!(band.wirkende(), [id("q"), id("L"), id("E"), id("a")]);
    assert_eq!(band.ecken(), 16);
    assert!((band.x()[20] - 2.0).abs() < 1e-12 && (band.x()[10] - 1.0).abs() < 1e-12);
    let faktoren = [
        0.9 * 0.9_f64.powi(4) * 210.0 / 215.0,
        1.1 * 1.1_f64.powi(4) * 210.0 / 200.0,
    ];
    let skala = band.am_wert().iter().fold(0.0_f64, |a, w| a.max(w.abs()));
    for ((w, u), o) in band.am_wert().iter().zip(band.unten()).zip(band.oben()) {
        let (k, g) = (w * faktoren[0], w * faktoren[1]);
        let (soll_u, soll_o) = (k.min(g).min(*w), k.max(g).max(*w));
        assert!((u - soll_u).abs() < 1e-8 * skala, "{u} {soll_u}");
        assert!((o - soll_o).abs() < 1e-8 * skala, "{o} {soll_o}");
    }
    // Kein Verlauf: Fehler statt eines Bands.
    let fehler = wirknetz_kern::verlaufsband(&frage, &b, &kasten, id("f"), 21).unwrap_err();
    assert_eq!(fehler, wirknetz_kern::Verlaufsbandfehler::KeinVerlauf);
}

/// Ableitung der Kurve eines Nachweises für alle Stellen: Spannung `|M|/W <= sig_zul`,
/// Auslastung `u = |M|·6/(b h² sig_zul)`. Je relativer Änderung: nach `h` `−2u`, nach `b`
/// `−u`, nach `sig_zul` `−u`, dazu gegen Differenzen nach `h` und `b`. Nach `L`: vor der
/// Stelle `a` bleiben die Stützstellen stehen, dort gilt mit `M = R(L−x) − q(L−x)²/2`,
/// `R = 3qL/8` die geschlossene Ableitung.
#[test]
fn ableitung_der_nachweiskurve() {
    let m = modell(BALKEN);
    let mut bekannt: Vec<(&str, f64)> = STRECKENLAST.to_vec();
    bekannt.push(("sig_zul", 160e6));
    let los = loese_mit(m, &bekannt, &["f"], &["Nachweis Spannung"]);
    let block = m.block_id("Nachweis Spannung").unwrap();
    let alle = los.nachweis_ableitungen(block).unwrap();
    let id = |n: &str| m.groesse_id(n).unwrap();
    let je = |n: &str| alle.iter().find(|a| a.bekannt() == id(n)).unwrap();
    assert!(!je("h").abstand() && je("h").je_relativ());
    for (name, faktor) in [("h", -2.0), ("b", -1.0), ("sig_zul", -1.0)] {
        let a = je(name);
        for ((u, dx), du) in a.werte().iter().zip(a.dx()).zip(a.dwerte()) {
            assert!(
                dx.abs() < 1e-15 && (du - faktor * u).abs() < 1e-8,
                "{name}: {du} {u}"
            );
        }
    }
    // Statisch unbestimmt, aber mit gleichem E überall: M hängt nicht von E ab.
    if let Some(e) = alle.iter().find(|a| a.bekannt() == id("E")) {
        assert!(
            e.dwerte().iter().all(|d| d.abs() < 1e-9),
            "{:?}",
            e.dwerte()
        );
    }
    let kurve = |name: &str, faktor: f64| {
        let mut b = bekannt.clone();
        b.iter_mut().find(|(n, _)| *n == name).unwrap().1 *= faktor;
        let l = loese_mit(m, &b, &["f"], &["Nachweis Spannung"]);
        l.nachweis_ableitungen(block)
            .unwrap()
            .swap_remove(0)
            .werte()
            .to_vec()
    };
    let d: f64 = 1e-6;
    let teiler = (1.0 + d).ln() - (1.0 - d).ln();
    for name in ["h", "b"] {
        let a = je(name);
        let (plus, minus) = (kurve(name, 1.0 + d), kurve(name, 1.0 - d));
        assert_eq!(plus.len(), a.werte().len(), "{name}");
        for ((p, q), du) in plus.iter().zip(&minus).zip(a.dwerte()) {
            assert!(
                ((p - q) / teiler - du).abs() < 1e-7,
                "{name}: {} {du}",
                (p - q) / teiler
            );
        }
    }
    let (q, l, nenner) = (10e3, 2.0, 0.05 * 0.1 * 0.1 / 6.0 * 160e6);
    let a = je("L");
    let mut geprueft = 0;
    for (((x, u), dx), du) in a.x().iter().zip(a.werte()).zip(a.dx()).zip(a.dwerte()) {
        let r = 3.0 * q * l / 8.0;
        let moment = r * (l - x) - q * (l - x) * (l - x) / 2.0;
        assert!((u - moment.abs() / nenner).abs() < 1e-9, "u {u} bei {x}");
        if *x >= 1.0 || moment.abs() / nenner < 1e-6 {
            continue;
        }
        assert!(dx.abs() < 1e-15);
        let nach_l = 3.0 * q * (l - x) / 8.0 + r - q * (l - x);
        let soll = moment.signum() * l * nach_l / nenner;
        assert!((du - soll).abs() < 1e-8, "L: du {du}, soll {soll} bei {x}");
        geprueft += 1;
    }
    assert!(geprueft > 50, "{geprueft}");
}
