//! A1 Teil 1: Abtastfunktionen der Skizze mit einer Zahl als Stelle (`top`, `cut_y`,
//! `revolve_*`, `min_x` …): Werte gegen die Handrechnung, Bezugspunkt, Meldungen.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::PI;

use wirknetz_kern::{Ort, Struktur, lies_modell};

/// Eine abgesetzte Welle: d = 30 mm auf 0..40, 40 mm auf 40..120, 30 mm auf 120..160, nur
/// die Hälfte über der Drehachse gezeichnet.
const WELLE: &str = "\
sketch Welle [mm] \"Kontur der Welle über der Drehachse\"
    point O 0, 0
    point A 0, 15
    point B 40, 15
    point C 40, 20
    point D 120, 20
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
    fix C = 40, 20
    fix D = 120, 20
    fix E = 120, 15
    fix F = 160, 15
    fix G = 160, 0
end
";

/// Löst `quantity y [Einheit] = formel` und gibt `y` in SI.
fn werte(skizze: &str, einheit: &str, formel: &str) -> Result<f64, String> {
    let text = format!(
        "{skizze}\nquantity y [{einheit}] \"Ergebnis\"\nblock Y: y = {formel}\n\nquestion F\n    find y\nend\n"
    );
    let m = lies_modell(&text).map_err(|e| e.to_string())?;
    let f = m.fragen().iter().find(|f| f.name() == "F").unwrap();
    let s = f
        .stellung()
        .ok_or_else(|| format!("{:?}", f.hindernisse()))?;
    let g = Struktur::neu(&m)
        .pruefe(s.frage())
        .map_err(|e| e.to_string())?;
    let l = Ort::neu(&g, s.belegung())
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())?;
    Ok(l.wert(m.groesse_id("y").unwrap()).unwrap())
}

fn nahe(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1e-12), "{a} {b}");
}

#[test]
fn kanten_und_schnitte_an_einer_zahl() {
    // Bei 20 mm (30 mm Durchmesser) und bei 80 mm (40 mm).
    nahe(werte(WELLE, "m", "top(Welle, 20[mm])").unwrap(), 0.015);
    nahe(werte(WELLE, "m", "top(Welle, 80[mm])").unwrap(), 0.020);
    nahe(werte(WELLE, "m", "bottom(Welle, 80[mm])").unwrap(), 0.0);
    nahe(werte(WELLE, "m", "cut_y(Welle, 80[mm])").unwrap(), 0.020);
    // Am Absatz gilt rechts der Wert rechts davon, am rechten Ende der Wert links.
    nahe(werte(WELLE, "m", "top(Welle, 40[mm])").unwrap(), 0.020);
    nahe(werte(WELLE, "m", "top(Welle, 160[mm])").unwrap(), 0.015);
    // Waagerechter Schnitt bei y = 17,5 mm: nur der dicke Teil, 80 mm lang.
    nahe(werte(WELLE, "m", "cut_x(Welle, 17.5[mm])").unwrap(), 0.080);
}

#[test]
fn drehkoerper_an_einer_zahl() {
    let r: f64 = 0.020;
    nahe(
        werte(WELLE, "m^2", "revolve_area(Welle, 80[mm])").unwrap(),
        PI * r * r,
    );
    nahe(
        werte(WELLE, "m^4", "revolve_inertia(Welle, 80[mm])").unwrap(),
        PI / 4.0 * r.powi(4),
    );
    nahe(
        werte(WELLE, "m^4", "revolve_polar(Welle, 80[mm])").unwrap(),
        PI / 2.0 * r.powi(4),
    );
}

#[test]
fn ganze_skizze() {
    nahe(werte(WELLE, "m", "max_x(Welle)").unwrap(), 0.160);
    nahe(werte(WELLE, "m", "min_x(Welle)").unwrap(), 0.0);
    nahe(werte(WELLE, "m", "max_y(Welle)").unwrap(), 0.020);
    nahe(werte(WELLE, "m", "min_y(Welle)").unwrap(), 0.0);
    let v = PI * (0.015f64.powi(2) * 0.040 + 0.020f64.powi(2) * 0.080 + 0.015f64.powi(2) * 0.040);
    nahe(werte(WELLE, "m^3", "revolve_volume(Welle)").unwrap(), v);
}

#[test]
fn bezugspunkt_zaehlt_die_stelle_ab_dem_punkt() {
    // Ab B (x = 40 mm): 10 mm sind 50 mm von O, also im dicken Teil.
    nahe(werte(WELLE, "m", "top(Welle, 10[mm], B)").unwrap(), 0.020);
    nahe(werte(WELLE, "m", "top(Welle, -10[mm], B)").unwrap(), 0.015);
    nahe(
        werte(WELLE, "m", "top(Welle, 10[mm], Welle.B)").unwrap(),
        0.020,
    );
}

#[test]
fn meldungen_in_worten() {
    let aussen = werte(WELLE, "m", "top(Welle, 200[mm])").unwrap_err();
    assert!(!aussen.is_empty(), "{aussen}");
    let achse = werte(
        &WELLE
            .replace("point O 0, 0", "point O 0, -5")
            .replace("fix O = 0, 0", "fix O = 0, -5"),
        "m^2",
        "revolve_area(Welle, 20[mm])",
    )
    .unwrap_err();
    assert!(
        achse.contains("Drehachse") || achse.contains("axis"),
        "{achse}"
    );
    let unbekannt = werte(WELLE, "m", "top(Gibtsnicht, 20[mm])").unwrap_err();
    assert!(unbekannt.contains("Gibtsnicht"), "{unbekannt}");
    let punkt = werte(WELLE, "m", "top(Welle, 20[mm], Z)").unwrap_err();
    assert!(punkt.contains('Z'), "{punkt}");
    let args = werte(WELLE, "m", "top(Welle)").unwrap_err();
    assert!(args.contains("top"), "{args}");
}

/// Die Welle mit Ausrundung am Absatz: ein Viertelkreis (r = 3 mm) statt der Ecke bei x = 40.
const WELLE_RUND: &str = "\
sketch Welle [mm] \"Welle mit Ausrundung\"
    point O 0, 0
    point A 0, 15
    point B 37, 15
    point M 37, 18
    point C 40, 18
    point D 40, 20
    point E 120, 20
    point F 120, 0
    line O A
    line A B
    arc M B C
    line C D
    line D E
    line E F
    line F O
    fix O = 0, 0
    fix A = 0, 15
    fix B = 37, 15
    fix M = 37, 18
    horizontal M C
    fix D = 40, 20
    fix E = 120, 20
    fix F = 120, 0
end
";

#[test]
fn ausrundung_rechnet_auf_uebliche_genauigkeit() {
    // Auf dem Viertelkreis: y = 18 − √(9 − (x − 37)²).
    for x in [37.5, 38.5, 39.0, 39.9] {
        let soll = 18.0 - (9.0 - (x - 37.0f64).powi(2)).sqrt();
        let ist = werte(WELLE_RUND, "m", &format!("top(Welle, {x}[mm])")).unwrap();
        assert!((ist - soll * 1e-3).abs() < 1e-12, "{x}: {ist} {soll}");
    }
    // Davor die Welle, danach der dicke Teil.
    nahe(werte(WELLE_RUND, "m", "top(Welle, 20[mm])").unwrap(), 0.015);
    nahe(werte(WELLE_RUND, "m", "top(Welle, 40[mm])").unwrap(), 0.020);
    // Volumen: π (15²·37 + (990 − 81π) + 20²·80) mm³ (die Ausrundung ist ∫ (18 − s)² du mit
    // s = √(9 − u²) über 0..3).
    let soll = PI * (225.0 * 37.0 + (990.0 - 81.0 * PI) + 400.0 * 80.0) * 1e-9;
    nahe(
        werte(WELLE_RUND, "m^3", "revolve_volume(Welle)").unwrap(),
        soll,
    );
}

#[test]
fn korrekturen_aus_der_pruefung() {
    // Stelle ohne Länge: eigene Meldung mit Korrektur.
    let e = werte(WELLE, "m", "top(Welle, 20[N])").unwrap_err();
    assert!(e.contains("Welle"), "{e}");
    let e = werte(WELLE, "m", "top(Welle, 20)").unwrap_err();
    assert!(e.contains("[mm]"), "{e}");
    // Außerhalb der Skizze: eigene Meldung statt 16 Neustarts.
    let e = werte(WELLE, "m", "top(Welle, 500[mm])").unwrap_err();
    assert!(e.contains("außerhalb") || e.contains("outside"), "{e}");
    assert!(!e.contains("Neustart"), "{e}");
    // In einem Fallblock (und nicht nur in einer einfachen Gleichung).
    let text = format!(
        "{WELLE}\nquantity a [mm]\nquantity y [mm]\nblock A: a = 10[mm]\ncases Y:\n  if a < 20[mm]: y = top(Welle, 20[mm])\n  else: y = 0[mm]\n\nquestion F\n    find y\nend\n"
    );
    let m = lies_modell(&text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "F").unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung()).and_then(Ort::loese).unwrap();
    nahe(l.wert(m.groesse_id("y").unwrap()).unwrap(), 15.0);
}

#[test]
fn grenze_der_laufgroesse_aus_der_skizze_in_jeder_reihenfolge() {
    let domain = "domain z [mm] 0..max_x(Welle)\nquantity w(z) [m] -1..1\nblock B: der(w) = 0[1]\n";
    for text in [format!("{domain}{WELLE}"), format!("{WELLE}{domain}")] {
        assert!(
            lies_modell(&text).is_ok(),
            "{:?}",
            lies_modell(&text).err().map(|e| e.to_string())
        );
    }
}

/// Methodenform: `Welle.f(…)` heißt `f(Welle, …)`.
#[test]
fn methodenform_wie_funktionsform() {
    for (methode, funktion, einheit) in [
        ("Welle.top(20[mm])", "top(Welle, 20[mm])", "m"),
        (
            "Welle.revolve_area(80[mm])",
            "revolve_area(Welle, 80[mm])",
            "m^2",
        ),
        ("Welle.area()", "area(Welle)", "m^2"),
        ("Welle.inertia_x(O)", "inertia_x(Welle, O)", "m^4"),
        ("Welle.max_x()", "max_x(Welle)", "m"),
    ] {
        nahe(
            werte(WELLE, einheit, methode).unwrap(),
            werte(WELLE, einheit, funktion).unwrap(),
        );
    }
}
