//! A4 Teil 4: Beispiel `modelle/kurvenscheibe.wn` rechnet und stimmt mit der Handrechnung.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::{Modell, Ort, Struktur, lies_modell};

fn frage(m: &Modell, name: &str) -> Result<Vec<(String, f64)>, String> {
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
    Ok(["s_max", "v_max", "a_max", "rs", "rg"]
        .iter()
        .filter_map(|n| {
            let id = m.groesse_id(n)?;
            los.wert(id).map(|w| ((*n).to_owned(), w))
        })
        .collect())
}

/// Rechnet im Debug-Profil etwa 30 s je Frage; deshalb nur im Release-Lauf.
#[test]
#[cfg_attr(debug_assertions, ignore = "zu langsam im Debug-Profil")]
fn kurvenscheibe_stimmt_mit_der_handrechnung() {
    let text = include_str!("../../modelle/kurvenscheibe.wn");
    let m = lies_modell(text).unwrap();
    let wert = |l: &[(String, f64)], n: &str| l.iter().find(|x| x.0 == n).unwrap().1;

    // Der größte Hub ist das Maß h der Skizze: Die Spitze liegt h über dem Grundkreis.
    let a = frage(&m, "Hub").unwrap();
    assert!((wert(&a, "s_max") - 0.018).abs() < 1e-6, "{a:?}");

    // Doppelte Winkelgeschwindigkeit: Geschwindigkeit mal 2, Beschleunigung mal 4.
    let m2 = lies_modell(&text.replace(
        "h = 18[mm], omega = 10[rad/s]\n    find s_max",
        "h = 18[mm], omega = 20[rad/s]\n    find s_max",
    ))
    .unwrap();
    let b = frage(&m2, "Hub").unwrap();
    assert!((wert(&b, "v_max") / wert(&a, "v_max") - 2.0).abs() < 1e-6);
    assert!((wert(&b, "a_max") / wert(&a, "a_max") - 4.0).abs() < 1e-6);

    // Gesuchter Spitzenradius aus der Beschleunigung: die Frage `Spitzenradius` (8,683 mm, ohne Startpunkt,
    // einige Sekunden; vor A4b gut drei Minuten mit Startpunkt) gibt die verlangte Beschleunigung, und mit
    // diesem Radius bekannt rechnet die Hub-Frage dieselbe Beschleunigung (Wert gegen Einsetzen).
    let aus_a = frage(&m, "Spitzenradius").unwrap();
    assert!((wert(&aus_a, "a_max") - 150.0).abs() < 1e-6, "{aus_a:?}");
    let rs = wert(&aus_a, "rs");
    assert!((rs - 0.008_683).abs() < 1e-6, "{aus_a:?}");
    let eingesetzt = |zeile: &str| {
        let m = lies_modell(&text.replace(
            "rs = 8[mm], rf = 40[mm], h = 18[mm], omega = 10[rad/s]\n    find s_max",
            &format!("{zeile}\n    find s_max"),
        ))
        .unwrap();
        frage(&m, "Hub").unwrap()
    };
    let probe = eingesetzt(&format!(
        "rs = {rs}[m], rf = 40[mm], h = 18[mm], omega = 10[rad/s]"
    ));
    assert!(
        (wert(&probe, "a_max") / 150.0 - 1.0).abs() < 1e-5,
        "{probe:?}"
    );

    // Gesuchter Spitzenradius aus der Geschwindigkeit: ebenso gegen Einsetzen.
    let m4 = lies_modell(&text.replace(
        "a_max = 150[m/s^2]\n    find rs, s_max",
        "v_max = 0.75[m/s]\n    find rs, s_max",
    ))
    .unwrap();
    let aus_v = frage(&m4, "Spitzenradius").unwrap();
    let probe_v = eingesetzt(&format!(
        "rs = {}[m], rf = 40[mm], h = 18[mm], omega = 10[rad/s]",
        wert(&aus_v, "rs")
    ));
    assert!(
        (wert(&probe_v, "v_max") / 0.75 - 1.0).abs() < 1e-5,
        "{probe_v:?}"
    );
}
