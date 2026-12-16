//! A4 Teil 1: `ray(S, P, phi)` mit einer Zahl als Winkel: Kreis, exzentrischer Kreis,
//! Rechteck, Loch, Meldungen.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::PI;

use wirknetz_kern::{Ort, Struktur, lies_modell};

/// Rechteck 40 × 20 mm, um M = (0, 0) herum.
const RECHTECK: &str = "\
sketch R [mm] \"Rechteck\"
    point M 0, 0
    point A -20, -10
    point B 20, -10
    point C 20, 10
    point D -20, 10
    line A B
    line B C
    line C D
    line D A
    fix M = 0, 0
    fix A = -20, -10
    fix B = 20, -10
    fix C = 20, 10
    fix D = -20, 10
end
";

/// Kreis mit Radius 25 mm um (10, 5); der Strahlpunkt M liegt auf (0, 0), also exzentrisch.
const KREIS: &str = "\
sketch K [mm] \"Kreis\"
    point C 10, 5
    point R 35, 5
    point M 0, 0
    circle C R
    fix C = 10, 5
    fix R = 35, 5
    fix M = 0, 0
end
";

/// Rechteck 60 × 60 mm mit rundem Loch (Radius 10 mm) in der Mitte.
const MIT_LOCH: &str = "\
sketch L [mm] \"Platte mit Loch\"
    point M 0, 0
    point A -30, -30
    point B 30, -30
    point C 30, 30
    point D -30, 30
    point H 10, 0
    line A B
    line B C
    line C D
    line D A
    circle M H
    fix M = 0, 0
    fix A = -30, -30
    fix B = 30, -30
    fix C = 30, 30
    fix D = -30, 30
    fix H = 10, 0
end
";

fn werte(skizze: &str, formel: &str) -> Result<f64, String> {
    let text = format!(
        "{skizze}\nquantity y [m] \"Ergebnis\"\nblock Y: y = {formel}\n\nquestion F\n    find y\nend\n"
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
fn kreis_um_den_mittelpunkt_ist_der_radius() {
    let kreis = KREIS
        .replace("point M 0, 0", "point M 10, 5")
        .replace("fix M = 0, 0", "fix M = 10, 5");
    for grad in [0.0, 17.0, 90.0, 123.0, 200.0, 359.0] {
        nahe(
            werte(&kreis, &format!("ray(K, M, {grad}[deg])")).unwrap(),
            0.025,
        );
    }
}

#[test]
fn exzentrischer_kreis_gegen_die_handformel() {
    // Strahl aus d = M − C = (−10, −5) mm: t = −b + √(b² − (|d|² − r²)), b = d·u.
    for grad in [0.0f64, 30.0, 75.0, 120.0, 181.0, 250.0, 330.0] {
        let phi = grad.to_radians();
        let b = -10.0 * phi.cos() - 5.0 * phi.sin();
        let soll = -b + (b * b - (125.0 - 625.0)).sqrt();
        nahe(
            werte(KREIS, &format!("ray(K, M, {grad}[deg])")).unwrap(),
            soll * 1e-3,
        );
    }
}

#[test]
fn rechteck_gegen_die_handrechnung() {
    // Aus der Mitte: x-Seite bei 20 mm, y-Seite bei 10 mm.
    nahe(werte(RECHTECK, "ray(R, M, 0[deg])").unwrap(), 0.020);
    nahe(werte(RECHTECK, "ray(R, M, 90[deg])").unwrap(), 0.010);
    nahe(werte(RECHTECK, "ray(R, M, 180[deg])").unwrap(), 0.020);
    nahe(werte(RECHTECK, "ray(R, M, 270[deg])").unwrap(), 0.010);
    nahe(
        werte(RECHTECK, "ray(R, M, 20[deg])").unwrap(),
        0.020 / 20f64.to_radians().cos(),
    );
    // 30° und 45°: die Ecke liegt bei atan(10/20) ≈ 26,6°, darüber trifft der Strahl die obere
    // Seite.
    nahe(
        werte(RECHTECK, "ray(R, M, 30[deg])").unwrap(),
        0.010 / 30f64.to_radians().sin(),
    );
    nahe(
        werte(RECHTECK, "ray(R, M, 45[deg])").unwrap(),
        0.010 / 45f64.to_radians().sin(),
    );
    // Direkt auf die Ecke.
    nahe(
        werte(RECHTECK, "ray(R, M, 26.565051177077986[deg])").unwrap(),
        0.020_f64.hypot(0.010),
    );
}

#[test]
fn winkel_zaehlt_modulo_zwei_pi() {
    nahe(
        werte(RECHTECK, "ray(R, M, 390[deg])").unwrap(),
        werte(RECHTECK, "ray(R, M, 30[deg])").unwrap(),
    );
    nahe(
        werte(RECHTECK, "ray(R, M, -330[deg])").unwrap(),
        werte(RECHTECK, "ray(R, M, 30[deg])").unwrap(),
    );
    nahe(
        werte(RECHTECK, &format!("ray(R, M, {})", 2.0 * PI + 0.5)).unwrap(),
        werte(RECHTECK, "ray(R, M, 0.5)").unwrap(),
    );
}

#[test]
fn loecher_zaehlen_nicht() {
    // Das Loch (Radius 10 mm) liegt vor der Außenkontur: der Wert ist der äußere Abstand.
    nahe(werte(MIT_LOCH, "ray(L, M, 0[deg])").unwrap(), 0.030);
    nahe(
        werte(MIT_LOCH, "ray(L, M, 45[deg])").unwrap(),
        0.030 / 45f64.to_radians().cos(),
    );
}

#[test]
fn meldungen_in_worten() {
    let einheit = werte(RECHTECK, "ray(R, M, 30[mm])").unwrap_err();
    assert!(
        einheit.contains("Winkel") || einheit.contains("angle"),
        "{einheit}"
    );
    let punkt = werte(RECHTECK, "ray(R, Z, 30[deg])").unwrap_err();
    assert!(punkt.contains('Z'), "{punkt}");
    let args = werte(RECHTECK, "ray(R, M)").unwrap_err();
    assert!(args.contains("ray"), "{args}");
    let skizze = werte(RECHTECK, "ray(Gibtsnicht, M, 30[deg])").unwrap_err();
    assert!(skizze.contains("Gibtsnicht"), "{skizze}");
    // Der Name der Abtastung in der Meldung nennt den Punkt vor dem Winkel.
    assert!(einheit.contains("ray(R, M, 30"), "{einheit}");
}
