//! A4 Teil 2: `ray(S, P, phi)` mit einer Laufgröße als Winkel ist ein Verlauf. Abnahme:
//! `integral(ray²/2)` gleich Fläche, gesuchtes Maß aus gegebenem größten Abstand, Einfluss
//! gegen den Differenzenquotienten, Meldung für einen Winkel als Verlauf.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::f64::consts::PI;

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Belegung, Frage, Loesung, Modell, Ort, Struktur, Wirkform};

/// Kreis mit gesuchtem Radius `Rad` um C = (10, 5) mm; der Strahlpunkt M liegt auf (0, 0).
const KREIS: &str = "\
sketch K [mm] \"Kreis\"
    point C 10, 5
    point R 35, 5
    point M 0, 0
    circle C R
    fix C = 10, 5
    fix M = 0, 0
    horizontal C R
    radius C R = Rad
end
";

/// Rechteck mit Breite `B` und Höhe `H` um M = (0, 0).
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
    fix A = -20, -10
    fix M = 0, 0
    horizontal A B
    vertical B C
    horizontal C D
    vertical D A
    distance A B = Br
    distance B C = Ho
end
";

fn text(skizze: &str, rest: &str) -> String {
    format!(
        "{skizze}
domain phi [rad] 0..2*pi \"Winkel\"

quantity Rad [m] 0.001.. \"Radius\"
quantity Br [m] 0.001.. \"Breite\"
quantity Ho [m] 0.001.. \"Höhe\"
quantity s(phi) [m] \"Abstand\"
quantity A(phi) [m^2] \"Flächenelement\"
quantity Flaeche [m^2] \"Fläche aus dem Integral\"
quantity Flaeche2 [m^2] \"Fläche der Skizze\"
quantity Smax [m] \"größter Abstand\"
quantity Smin [m] \"kleinster Abstand\"

{rest}
block Fläche: A = s^2/2
block Integral: Flaeche = integral(A, 0, 2*pi)
block Maxwert: Smax = max(s)
block Minwert: Smin = min(s)
"
    )
}

fn modell(t: &str) -> &'static Modell {
    let gelesen = Quelltext::lies(t).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

fn loese(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
) -> Result<Loesung<'static, 'static>, String> {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht).map_err(|e| format!("{e:?}"))?;
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).map_err(|e| e.to_string())?));
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(gf, &b)
        .map_err(|e| e.to_string())?
        .loese()
        .map_err(|e| e.to_string())
}

fn wert(los: &Loesung<'_, '_>, m: &Modell, name: &str) -> f64 {
    los.wert(m.groesse_id(name).unwrap()).unwrap()
}

fn kreis_text() -> String {
    text(
        KREIS,
        "block Skizze: s = ray(K, M, phi)\nblock Flächeskizze: Flaeche2 = area(K)",
    )
}

fn rechteck_text() -> String {
    text(
        RECHTECK,
        "block Skizze: s = ray(R, M, phi)\nblock Flächeskizze: Flaeche2 = area(R)",
    )
}

#[test]
fn exzentrischer_kreis_als_verlauf() {
    let m = modell(&kreis_text());
    let los = loese(
        m,
        &[("Rad", 0.025)],
        &["Flaeche", "Flaeche2", "Smax", "Smin"],
    )
    .unwrap();
    let e = (10.0_f64.hypot(5.0)) * 1e-3;
    let (fl, fs) = (wert(&los, m, "Flaeche"), wert(&los, m, "Flaeche2"));
    assert!((fl / (PI * 0.025 * 0.025) - 1.0).abs() < 1e-7, "{fl}");
    assert!((fl / fs - 1.0).abs() < 1e-7, "{fl} {fs}");
    let (smax, smin) = (wert(&los, m, "Smax"), wert(&los, m, "Smin"));
    assert!((smax / (0.025 + e) - 1.0).abs() < 1e-6, "{smax}");
    assert!((smin / (0.025 - e) - 1.0).abs() < 1e-6, "{smin}");
}

#[test]
fn rechteck_integral_ist_die_flaeche() {
    let m = modell(&rechteck_text());
    let los = loese(
        m,
        &[("Br", 0.040), ("Ho", 0.020)],
        &["Flaeche", "Flaeche2", "Smax", "Smin"],
    )
    .unwrap();
    let (fl, fs) = (wert(&los, m, "Flaeche"), wert(&los, m, "Flaeche2"));
    assert!((fl / 0.040 / 0.020 - 1.0).abs() < 1e-7, "{fl}");
    assert!((fl / fs - 1.0).abs() < 1e-7, "{fl} {fs}");
    assert!((wert(&los, m, "Smax") / 0.020_f64.hypot(0.010) - 1.0).abs() < 1e-7);
    assert!((wert(&los, m, "Smin") / 0.010 - 1.0).abs() < 1e-7);
}

#[test]
fn gesuchtes_mass_aus_dem_groessten_abstand() {
    let m = modell(&kreis_text());
    let e = (10.0_f64.hypot(5.0)) * 1e-3;
    let los = loese(m, &[("Smax", 0.030 + e)], &["Rad"]).unwrap();
    assert!((wert(&los, m, "Rad") / 0.030 - 1.0).abs() < 1e-6);
}

#[test]
fn einfluss_gegen_differenzenquotient() {
    let m = modell(&kreis_text());
    let los = loese(m, &[("Rad", 0.025)], &["Flaeche"]).unwrap();
    assert!(!los.einfluss_offen(), "{:?}", los.einfluss_grund());
    let (z, x) = (
        m.groesse_id("Flaeche").unwrap(),
        m.groesse_id("Rad").unwrap(),
    );
    let e = los.einfluss(z, x).unwrap();
    let (wz, wx) = (los.wert(z).unwrap(), los.wert(x).unwrap());
    let exponent = match e.form() {
        Wirkform::Exponent => e.wert(),
        Wirkform::RelativJeEinheit => e.wert() * wx,
        Wirkform::EinheitenJeRelativ => e.wert() / wz,
        Wirkform::Steigung => e.wert() * wx / wz,
    };
    // A ~ Rad²: Exponent 2.
    assert!((exponent - 2.0).abs() < 1e-4, "{exponent}");
}

#[test]
fn winkel_als_verlauf_ueber_einer_anderen_laufgroesse_meldet_in_worten() {
    let t = format!(
        "{}\ndomain t [s] 0..1 \"Zeit\"\nquantity w(t) [rad] \"Winkel\"\nquantity h(t) [m] \"Hub\"\nblock W: w = 3*t*1[rad/s]\nblock H: h = ray(K, M, w)\n",
        kreis_text()
    );
    let g = Quelltext::lies(&t).modell();
    let meldung = format!("{:?}{:?}", g.fehler, g.modell.as_ref().map(|_| ()));
    assert!(!g.fehler.is_empty(), "{meldung}");
}

/// Raute um M, rechte Ecke A bei `v` über der x-Achse (gezeichnet bei `a_gezeichnet`).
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
fn ecke_am_winkel_null_wandert_als_netzpunkt_mit() {
    for gezeichnet in [0.0, -2.0, 2.0] {
        for v in [-0.002, 0.0, 0.002] {
            let t = text(
                &raute(gezeichnet),
                "block Skizze: s = ray(Q, M, phi)\nblock Flächeskizze: Flaeche2 = area(Q)",
            );
            let m = modell(&t);
            let los = loese(m, &[("v", v)], &["Flaeche", "Flaeche2"]).unwrap();
            let (fl, fs) = (wert(&los, m, "Flaeche"), wert(&los, m, "Flaeche2"));
            assert!(
                (fl / fs - 1.0).abs() < 1e-7,
                "gezeichnet {gezeichnet}, v {v}: {fl} {fs}"
            );
        }
    }
}

#[test]
fn laufgroesse_ausserhalb_der_umlaeufe_meldet_in_worten() {
    // Drei Umläufe sind abgedeckt; 0..5π reicht darüber hinaus.
    let t = kreis_text().replace("domain phi [rad] 0..2*pi", "domain phi [rad] 0..7*pi");
    let g = Quelltext::lies(&t).modell();
    let meldung = format!("{:?}", g.fehler);
    assert!(meldung.contains("WinkelBereich"), "{meldung}");
}

#[test]
fn laufgroesse_von_minus_pi_bis_pi() {
    let t = kreis_text()
        .replace("domain phi [rad] 0..2*pi", "domain phi [rad] -pi..pi")
        .replace("integral(A, 0, 2*pi)", "integral(A, -pi, pi)");
    let m = modell(&t);
    let los = loese(m, &[("Rad", 0.025)], &["Flaeche", "Flaeche2"]).unwrap();
    let (fl, fs) = (wert(&los, m, "Flaeche"), wert(&los, m, "Flaeche2"));
    assert!((fl / fs - 1.0).abs() < 1e-7, "{fl} {fs}");
}

/// Halbkreis links, Rechteck rechts; P bei x = 25 mm, wandert mit `p`.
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
domain phi [rad] 0..2*pi \"Winkel\"
quantity p [m] \"Lage von P\"
quantity s(phi) [m] \"Abstand\"
quantity Smax [m] \"größter Abstand\"
block S: s = ray(H, P, phi)
block Maxwert: Smax = max(s)
";

#[test]
fn verlauf_mit_punkt_im_kreis_oder_ausserhalb_meldet_schnell() {
    let m = modell(HALBKREIS);
    let los = loese(m, &[("p", 0.025)], &["Smax"]).unwrap();
    assert!(wert(&los, m, "Smax") > 0.0);
    for (p, wort) in [(0.005, "Kreis"), (0.045, "Fläche")] {
        let start = std::time::Instant::now();
        let e = loese(m, &[("p", p)], &["Smax"]).err().unwrap();
        assert!(e.contains(wort), "{p}: {e}");
        assert!(start.elapsed().as_secs() < 5, "{p}: zu langsam");
    }
}
