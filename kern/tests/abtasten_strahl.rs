//! A4 Teil 1: `ray(S, P, phi)` mit einer Zahl als Winkel: Kreis, exzentrischer Kreis,
//! Rechteck, Loch, Meldungen.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::PI;

use wirknetz_kern::{Belegung, Frage, Ort, Struktur, lies_modell};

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

/// Hand: Abstand vom Ursprung (in mm) zur äußersten Kante eines Polygons unter `phi`.
fn polygon(punkte: &[[f64; 2]], phi: f64) -> f64 {
    let u = [phi.cos(), phi.sin()];
    let mut beste = f64::NEG_INFINITY;
    for (&a, &b) in punkte.iter().zip(punkte.iter().cycle().skip(1)) {
        let ab = [b[0] - a[0], b[1] - a[1]];
        let nenner = u[0] * ab[1] - u[1] * ab[0];
        if nenner.abs() < 1e-14 {
            continue;
        }
        let t = (a[0] * ab[1] - a[1] * ab[0]) / nenner;
        let s = (a[0] * u[1] - a[1] * u[0]) / nenner;
        if (0.0..=1.0).contains(&s) && t > 0.0 {
            beste = beste.max(t);
        }
    }
    beste
}

/// Wie [`werte`], mit bekannten Größen (SI) für Maße der Skizze.
fn werte_mit(skizze: &str, formel: &str, bekannt: &[(&str, f64)]) -> Result<f64, String> {
    let text = format!("{skizze}\nquantity y [m] \"Ergebnis\"\nblock Y: y = {formel}\n");
    let m = lies_modell(&text).map_err(|e| e.to_string())?;
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(&m, &namen, &["y"]).map_err(|e| format!("{e:?}"))?;
    let g = Struktur::neu(&m)
        .pruefe(&frage)
        .map_err(|e| e.to_string())?;
    let mut belegung = Belegung::neu();
    for (n, w) in bekannt {
        belegung.setze(m.groesse_id(n).unwrap(), *w);
    }
    let l = Ort::neu(&g, &belegung)
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())?;
    Ok(l.wert(m.groesse_id("y").unwrap()).unwrap())
}

/// Raute um M mit beweglicher rechter Ecke A (`v` über der x-Achse).
fn raute(a_gezeichnet: f64) -> String {
    format!(
        "\
sketch Q [mm] \"Raute\"
    point M 0, 0
    point A 20, {a_gezeichnet}
    point B 0, 15
    point C -20, 0
    point E 0, -15
    line A B
    line B C
    line C E
    line E A
    fix M = 0, 0
    fix B = 0, 15
    fix C = -20, 0
    fix E = 0, -15
    distance_x M A = 20[mm]
    distance_y M A = v
end
quantity v [m] \"Höhe der rechten Ecke\"
"
    )
}

#[test]
fn ecke_am_winkel_null_zaehlt_zyklisch() {
    // Die Ecke A liegt gezeichnet auf der x-Achse (Winkel 0) oder knapp darunter; gerechnet
    // wird mit v = ±2 mm: der Abschnitt über den Winkel 0 hinweg gilt auf beiden Seiten.
    for gezeichnet in [0.0, -2.0, 2.0] {
        for v in [-2.0, 2.0] {
            let punkte = [[20.0, v], [0.0, 15.0], [-20.0, 0.0], [0.0, -15.0]];
            for grad in [0.0f64, 1.0, 359.0, 10.0, 350.0, 90.0, 200.0] {
                let ist = werte_mit(
                    &raute(gezeichnet),
                    &format!("ray(Q, M, {grad}[deg])"),
                    &[("v", v * 1e-3)],
                )
                .unwrap();
                let soll = polygon(&punkte, grad.to_radians()) * 1e-3;
                assert!(
                    (ist - soll).abs() < 1e-9,
                    "gezeichnet {gezeichnet}, v {v}, {grad}°: {ist} {soll}"
                );
            }
        }
    }
}

/// Rechteck 40 × 20 mm; M liegt `d` unter der oberen Kante (gezeichnet 10 mm).
const MIT_BEWEGLICHEM_PUNKT: &str = "\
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
    fix A = -20, -10
    fix B = 20, -10
    fix C = 20, 10
    fix D = -20, 10
    distance_x M C = 20[mm]
    distance_y M C = d
end
quantity d [m] \"Abstand von M zur oberen Kante\"
";

#[test]
fn bewegter_punkt_und_aus_der_flaeche() {
    // M liegt 15 mm unter der oberen Kante, also 5 mm unter der Mitte: M = (0, 5) im Rechteck
    // von (-20, -15) bis (20, 5) um M.
    let rechteck =
        |unten: f64, oben: f64| [[-20.0, unten], [20.0, unten], [20.0, oben], [-20.0, oben]];
    for grad in [10.0f64, 45.0, 100.0, 200.0, 300.0] {
        let ist = werte_mit(
            MIT_BEWEGLICHEM_PUNKT,
            &format!("ray(R, M, {grad}[deg])"),
            &[("d", 0.015)],
        )
        .unwrap();
        let soll = polygon(&rechteck(-5.0, 15.0), grad.to_radians());
        assert!((ist - soll * 1e-3).abs() < 1e-9, "{grad}°: {ist} {soll}");
    }
    // Außerhalb: M liegt 25 mm unter der oberen Kante, also 5 mm unter der unteren.
    let aus = werte_mit(
        MIT_BEWEGLICHEM_PUNKT,
        "ray(R, M, 350[deg])",
        &[("d", 0.025)],
    )
    .unwrap_err();
    assert!(
        aus.contains('M') && (aus.contains("Fläche") || aus.contains("area")),
        "{aus}"
    );
}

/// Halbkreis links (Radius 10 mm um M), Rechteck bis x = 40 mm rechts; P liegt gezeichnet bei
/// x = 25 mm und wandert mit `p`.
const HALBKREIS: &str = "\
sketch H [mm] \"Halbkreis mit Rechteck\"
    point M 0, 0
    point T 0, 10
    point U 0, -10
    point V 40, -10
    point W 40, 10
    point P 25, 0
    arc M T U
    line U V
    line V W
    line W T
    vertical M T
    fix T = 0, 10
    fix U = 0, -10
    fix V = 40, -10
    fix W = 40, 10
    horizontal M P
    distance_x M P = p
end
quantity p [m] \"Lage von P\"
";

#[test]
fn punkt_im_kreis_und_ausserhalb_melden_sich_schnell_in_worten() {
    let ok = werte_mit(HALBKREIS, "ray(H, P, 90[deg])", &[("p", 0.025)]).unwrap();
    assert!((ok - 0.010).abs() < 1e-9, "{ok}");
    for p in [0.005, 0.0, -0.005] {
        let start = std::time::Instant::now();
        let e = werte_mit(HALBKREIS, "ray(H, P, 90[deg])", &[("p", p)]).unwrap_err();
        assert!(e.contains("Kreis") || e.contains("circle"), "{p}: {e}");
        assert!(!e.contains("Anläufe"), "{e}");
        assert!(start.elapsed().as_secs() < 5, "zu langsam");
    }
    let start = std::time::Instant::now();
    let e = werte_mit(HALBKREIS, "ray(H, P, 90[deg])", &[("p", 0.045)]).unwrap_err();
    assert!(e.contains("Fläche") || e.contains("area"), "{e}");
    assert!(start.elapsed().as_secs() < 5, "zu langsam");
}
