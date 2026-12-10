//! Gleichungen in Restform (`... = 0`) und Differenzen großer Zahlen.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;

use wirknetz_kern::{Belegung, Frage, Ort, Struktur, lies_modell};

/// Löst eine Frage. `werte` enthält die bekannten Werte und die Startwerte.
fn loese(
    groessen: &str,
    bloecke: &str,
    bekannt: &[&str],
    werte: &[(&str, f64)],
    gesucht: &str,
) -> f64 {
    let mut text = String::new();
    for g in groessen.split_whitespace() {
        writeln!(text, "quantity {g} [1]").unwrap();
    }
    text.push_str(bloecke);
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, bekannt, &[gesucht]).unwrap())
        .unwrap();
    let mut belegung = Belegung::neu();
    for g in frage.groessen_im_ausschnitt() {
        belegung.setze(g, 1.0);
    }
    for (name, wert) in werte {
        belegung.setze(modell.groesse_id(name).unwrap(), *wert);
    }
    match Ort::neu(&frage, &belegung).unwrap().loese() {
        Ok(loesung) => loesung.wert(modell.groesse_id(gesucht).unwrap()).unwrap(),
        Err(fehler) => panic!("{fehler}"),
    }
}

fn nahe(ist: f64, soll: f64, relativ: f64) {
    assert!(
        (ist - soll).abs() <= relativ * soll.abs(),
        "{ist} statt {soll}"
    );
}

#[test]
fn rest_rechts_null() {
    let x = loese("x k", "block A: x - 5*k = 0\n", &["k"], &[("k", 2.0)], "x");
    nahe(x, 10.0, 1e-12);
}

#[test]
fn rest_links_null() {
    let x = loese("x k", "block A: 0 = x - 5*k\n", &["k"], &[("k", 2.0)], "x");
    nahe(x, 10.0, 1e-12);
}

#[test]
fn produkt_in_restform_mit_vorgaenger() {
    let x = loese(
        "x y k",
        "block A: x*y - k = 0\nblock B: y = 2\n",
        &["k"],
        &[("k", 6.0)],
        "x",
    );
    nahe(x, 3.0, 1e-12);
}

#[test]
fn startwert_weit_weg_in_restform() {
    let x = loese(
        "x k",
        "block A: x - 5*k = 0\n",
        &["k"],
        &[("k", 2e6), ("x", 1e-6)],
        "x",
    );
    nahe(x, 1e7, 1e-12);
}

#[test]
fn differenz_grosser_zahlen() {
    // a - b = c mit a, b um 1e9 und c um 1.
    let modell = "a b c";
    let block = "block D: a - b = c\n";
    let a = loese(modell, block, &["b", "c"], &[("b", 1e9), ("c", 1.5)], "a");
    nahe(a, 1e9 + 1.5, 1e-15);
    let c = loese(
        modell,
        block,
        &["a", "b"],
        &[("a", 1e9 + 1.5), ("b", 1e9)],
        "c",
    );
    nahe(c, 1.5, 1e-6);
    // Startwert für a bei 1, Lösung bei 1e9.
    let a = loese(
        modell,
        block,
        &["b", "c"],
        &[("b", 1e9), ("c", 1.5), ("a", 1.0)],
        "a",
    );
    nahe(a, 1e9 + 1.5, 1e-15);
}

#[test]
fn linear_mit_grossem_faktor() {
    let x = loese(
        "x k",
        "block A: x*1e12 - k = 0\n",
        &["k"],
        &[("k", 1e-9)],
        "x",
    );
    nahe(x, 1e-21, 1e-12);
    let x = loese(
        "x k",
        "block A: x*1e-12 - k = 0\n",
        &["k"],
        &[("k", 1e9)],
        "x",
    );
    nahe(x, 1e21, 1e-12);
}

#[test]
fn exponentialfunktion_weit_weg() {
    let x = loese(
        "x k",
        "block A: exp(x) - k = 0\n",
        &["k"],
        &[("k", 1e30)],
        "x",
    );
    nahe(x, 1e30_f64.ln(), 1e-12);
}
