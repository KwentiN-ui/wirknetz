//! Das Beispiel `modelle/welle.wn`: Stufenwelle mit Kontur als Skizze, Biegelinie, gesuchtes
//! Skizzenmaß und `range` über ein Maß.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::PI;

use wirknetz_kern::{Ort, Struktur, lies_modell};

const WELLE: &str = include_str!("../../modelle/welle.wn");

fn werte(frage: &str, namen: &[&str]) -> Vec<f64> {
    let m = lies_modell(WELLE).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == frage).unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung())
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())
        .unwrap();
    namen
        .iter()
        .map(|n| l.wert(m.groesse_id(n).unwrap()).unwrap())
        .collect()
}

/// Durchbiegung in der Mitte eines Balkens mit zwei Flächenmomenten (Stufe bei 40 und
/// 120 mm), mit zweifacher Integration von Hand: hier gegen die Vollwellen-Grenzen geprüft.
#[test]
fn durchbiegung_liegt_zwischen_den_vollwellen() {
    let f = werte("Durchbiegung", &["f"])[0].abs();
    let i = |r: f64| PI / 4.0 * r.powi(4);
    let vollwelle = |r: f64| 1000.0 * 0.16_f64.powi(3) / (48.0 * 210e9 * i(r));
    assert!(f > vollwelle(0.020) && f < vollwelle(0.015), "{f}");
}

#[test]
fn gesuchter_bundradius_stimmt_mit_der_vorwaertsrechnung() {
    // Die Durchbiegung mit r2 = 20 mm als Vorgabe von Bundradius.
    let f = werte("Durchbiegung", &["f"])[0].abs();
    let text = WELLE.replace("f = 5[um]", &format!("f = {f:e}[m]"));
    let m = lies_modell(&text).unwrap();
    let fr = m
        .fragen()
        .iter()
        .find(|f| f.name() == "Bundradius")
        .unwrap();
    let s = fr.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung())
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())
        .unwrap();
    let r2 = l.wert(m.groesse_id("r2").unwrap()).unwrap();
    assert!((r2 / 0.020 - 1.0).abs() < 1e-6, "{r2}");
}

#[test]
fn range_ueber_ein_skizzenmass_loest() {
    let m = lies_modell(WELLE).unwrap();
    let f = m
        .fragen()
        .iter()
        .find(|f| f.name() == "Absatzlage")
        .unwrap();
    assert!(f.stellung().is_some(), "{:?}", f.hindernisse());
}
