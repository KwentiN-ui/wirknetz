//! A5 Teil 4: Beispiel `modelle/rohrleitung.wn` (Druck entlang eines Wegs mit Höhenprofil)
//! rechnet und stimmt mit der Handrechnung.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::f64::consts::PI;

use wirknetz_kern::{Modell, Ort, Struktur, lies_modell};

fn frage(m: &Modell, name: &str, gesucht: &[&str]) -> Result<Vec<(String, f64)>, String> {
    let f = m.fragen().iter().find(|f| f.name() == name).unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(m)
        .pruefe(s.frage())
        .map_err(|e| e.to_string())?;
    let los = Ort::neu(&g, s.belegung())
        .map_err(|e| e.to_string())?
        .ohne_einfluss()
        .loese()
        .map_err(|e| e.to_string())?;
    Ok(gesucht
        .iter()
        .filter_map(|n| {
            let id = m.groesse_id(n)?;
            los.wert(id).map(|w| ((*n).to_owned(), w))
        })
        .collect())
}

#[test]
fn druck_am_ende_stimmt_mit_der_handrechnung() {
    let m = lies_modell(include_str!("../../modelle/rohrleitung.wn")).unwrap();
    let wert = |l: &[(String, f64)], n: &str| l.iter().find(|x| x.0 == n).unwrap().1;
    let a = frage(&m, "Druck", &["p_ende", "p_min", "s_min", "L"]).unwrap();
    // Weg: 20 + 5π/2 + 10 + 5π/2 + 30, Höhe 0 → 20 m.
    let laenge = 60.0 + 5.0 * PI;
    assert!((wert(&a, "L") - laenge).abs() < 1e-6, "{a:?}");
    let v = 4.0 * 0.01 / (PI * 0.1 * 0.1);
    let reibung = 0.02 / 0.1 * 1000.0 / 2.0 * v * v * laenge;
    let erwartet = 5e5 - reibung - 1000.0 * 9.81 * 20.0;
    assert!(
        (wert(&a, "p_ende") - erwartet).abs() < 5.0,
        "{a:?} {erwartet}"
    );
    // Der Druck fällt entlang der ganzen Leitung: das Minimum liegt am Ende.
    assert!(
        (wert(&a, "p_min") - wert(&a, "p_ende")).abs() < 5.0,
        "{a:?}"
    );
    assert!((wert(&a, "s_min") - laenge).abs() < 1e-3 * laenge, "{a:?}");
}

#[test]
fn gesuchter_durchmesser_haelt_den_enddruck() {
    let m = lies_modell(include_str!("../../modelle/rohrleitung.wn")).unwrap();
    let a = frage(&m, "Durchmesser", &["d"]).unwrap();
    let d = a.first().unwrap().1;
    // Probe: mit diesem Durchmesser kommt am Ende 2,9 bar an.
    let laenge = 60.0 + 5.0 * PI;
    let v = 4.0 * 0.01 / (PI * d * d);
    let p_ende = 5e5 - 0.02 / d * 500.0 * v * v * laenge - 1000.0 * 9.81 * 20.0;
    assert!((p_ende - 2.9e5).abs() < 50.0, "d = {d}, p_ende = {p_ende}");
}

#[test]
fn gesuchte_steighoehe_haelt_den_enddruck() {
    let m = lies_modell(include_str!("../../modelle/rohrleitung.wn")).unwrap();
    let a = frage(&m, "Steighöhe", &["H"]).unwrap();
    let h = a.first().unwrap().1;
    // Probe: Länge 50 + H + πr, Höhe H + 2r (r = 5 m).
    let laenge = 50.0 + h + 5.0 * PI;
    let v = 4.0 * 0.01 / (PI * 0.1 * 0.1);
    let p_ende = 5e5 - 0.02 / 0.1 * 500.0 * v * v * laenge - 1000.0 * 9.81 * (h + 10.0);
    assert!((p_ende - 2e5).abs() < 50.0, "H = {h}, p_ende = {p_ende}");
}

/// Ein zu großes Maß (Steighöhe 25 m, Radius 3 m) klappt die Skizze um: Der Kern meldet es in
/// Worten, statt still mit falscher Länge zu rechnen.
#[test]
fn umgeklappte_skizze_wird_gemeldet() {
    let text = include_str!("../../modelle/rohrleitung.wn").replacen(
        "known H = 10[m], r = 5[m], d",
        "known H = 25[m], r = 3[m], d",
        1,
    );
    let m = lies_modell(&text).unwrap();
    let a = frage(&m, "Druck", &["L", "p_ende"]);
    // Entweder die Meldung, oder (wenn die Lage doch stimmt) die richtige Länge.
    match a {
        Err(e) => assert!(e.contains("umgeklappt"), "{e}"),
        Ok(w) => {
            let l = w.iter().find(|x| x.0 == "L").unwrap().1;
            assert!((l - (75.0 + 3.0 * PI)).abs() < 1e-6, "{w:?}");
        }
    }
}
