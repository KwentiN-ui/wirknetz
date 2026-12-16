//! Das Beispiel `modelle/wellennachweis.wn`: Wellennachweis am Absatz (DIN 743) mit Durchmessern
//! aus der Skizze. Die Referenzwerte stammen aus dem Python-Programm `ME_Wellennachweis`
//! (`Welle_Absatz`, 42CrMo4, d = 30 mm, D = 40 mm, r = 1 mm, Rz = 10 µm).
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::{Ort, Struktur, lies_modell};

const NACHWEIS: &str = include_str!("../../modelle/wellennachweis.wn");

fn werte(frage: &str, namen: &[&str]) -> Vec<f64> {
    let m = lies_modell(NACHWEIS).unwrap();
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

#[test]
fn faktoren_stimmen_mit_der_python_vorlage() {
    let w = werte(
        "Nachweis",
        &[
            "beta_b",
            "beta_t",
            "K_b",
            "K_t",
            "sigma_bWK",
            "tau_tWK",
            "sigma_bFK",
            "tau_tFK",
        ],
    );
    let soll = [
        2.239_844_748_972_433,
        1.637_099_091_213_987,
        2.648_151_919_808_534,
        1.900_145_296_799_895_5,
        186.203_282_021_505_1,
        155.702_170_646_740_74,
        1_027.264_071_697_19,
        539.173_807_566_549,
    ];
    for (n, (ist, soll)) in w.iter().zip(soll).enumerate() {
        assert!((ist / soll - 1.0).abs() < 1e-9, "{n}: {ist} statt {soll}");
    }
}

#[test]
fn gesuchte_ausrundung_stimmt_mit_der_vorwaertsrechnung() {
    let r = werte("Ausrundung", &["r"])[0];
    let text = NACHWEIS.replace("r = 1[mm],", &format!("r = {r:e}[mm],"));
    let m = lies_modell(&text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "Nachweis").unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung())
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())
        .unwrap();
    let s_d = l.wert(m.groesse_id("S_D").unwrap()).unwrap();
    assert!((s_d / 4.0 - 1.0).abs() < 1e-6, "{s_d}");
}
