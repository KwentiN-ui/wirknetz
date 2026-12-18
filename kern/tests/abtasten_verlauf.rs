//! A1 Teil 2: Abtastfunktionen mit einer Laufgröße als Stelle sind Verläufe. Abnahme:
//! Biegelinie einer Welle auf zwei Lagern mit d(z) aus der Skizze, gesuchte Skizzenmaße,
//! Einfluss der Maße, Volumen als Integral.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::PI;

use wirknetz_kern::lies_modell;
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{
    Abtastart, Belegung, Frage, Loesung, Modell, Ort, Skizzenachse, Struktur, Wirkform,
};

/// Eine Stufenwelle mit Maßen: Radius `r1` auf `l1`, `r2` auf `l2`, wieder `r1` bis zur
/// Gesamtlänge `L` (ein Maß der Skizze, damit die Länge des Gebiets bekannt ist).
const STUFENWELLE: &str = "\
sketch Welle [mm] \"Kontur über der Drehachse\"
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
    horizontal O G
    vertical F G
    vertical O A
    horizontal A B
    vertical B C
    horizontal C D
    vertical D E
    horizontal E F
    distance O A = r1
    distance A B = l1
    distance B C = r2 - r1
    distance C D = l2
    distance D E = r2 - r1
    distance O G = L
end
";

/// Eine Vollwelle, d = 30 mm, l = 160 mm, alle Punkte fest.
const VOLLWELLE: &str = "\
sketch Welle [mm] \"Kontur über der Drehachse\"
    point O 0, 0
    point A 0, 15
    point B 160, 15
    point C 160, 0
    line O A
    line A B
    line B C
    line C O
    fix O = 0, 0
    fix A = 0, 15
    fix B = 160, 15
    fix C = 160, 0
end
";

/// Das Modell: Welle auf zwei Lagern, Einzellast bei `a`, `I(z)` aus der Skizze.
fn modell_text(i_zeilen: &str) -> String {
    modell_mit(STUFENWELLE, i_zeilen)
}

fn modell_mit(skizze: &str, i_zeilen: &str) -> String {
    format!(
        "{skizze}
domain z [m] 0..L \"Ort entlang der Welle\"

quantity r1 [m] 0.. \"Radius außen\"
quantity r2 [m] 0.016..0.05 \"Radius Bund\"
quantity l1 [m] 0.. \"Länge 1\"
quantity l2 [m] 0.. \"Länge 2\"
quantity L [m] 0..10 \"Länge\"
quantity E [Pa] 0.. \"Elastizitätsmodul\"
quantity F [N] -1e7..1e7 \"Einzellast\"
quantity a [m] 0.. \"Ort der Last\"
quantity f [m] \"Durchbiegung an der Last\"
quantity I(z) [m^4] \"Flächenmoment\"
quantity w(z) [m] \"Durchbiegung\"
quantity phi(z) [1] \"Neigung\"
quantity M(z) [N*m] \"Biegemoment\"
quantity V(z) [N] \"Querkraft\"

{i_zeilen}
block Balken:
    Biegelinie: der(w) = phi
    Krümmung: der(phi) = -M/(E*I)
    Momentenverlauf: der(M) = V
    Gleichgewicht: der(V) = 0[N/m]
block Last: jump(V, a) = -F
block Lagerung:
    Lager links: w(0[m]) = 0[m]
    Lager rechts: w(L) = 0[m]
    Moment links: M(0[m]) = 0[N*m]
    Moment rechts: M(L) = 0[N*m]
block Durchbiegung: f = w(a)
"
    )
}

const AUS_DER_SKIZZE: &str = "block Flächenmoment: I = revolve_inertia(Welle, z)";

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
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let mut b = Belegung::neu();
    for (n, w) in bekannt {
        b.setze(m.groesse_id(n).unwrap(), *w);
    }
    Ort::neu(gf, &b).unwrap().loese().unwrap()
}

fn wert(los: &Loesung<'_, '_>, m: &Modell, name: &str) -> f64 {
    los.wert(m.groesse_id(name).unwrap()).unwrap()
}

/// Bekannte Größen der Stufenwelle in SI (Radien und Längen in m).
fn welle(r1: f64, r2: f64) -> Vec<(&'static str, f64)> {
    vec![
        ("r1", r1),
        ("r2", r2),
        ("l1", 0.040),
        ("l2", 0.080),
        ("L", 0.160),
        ("E", 210e9),
        ("F", 1000.0),
        ("a", 0.080),
    ]
}

/// Hand: Flächenmoment eines Kreises vom Radius `r`.
fn kreis(r: f64) -> f64 {
    PI / 4.0 * r.powi(4)
}

#[test]
fn vollwelle_stimmt_mit_der_handformel() {
    let m = modell(&modell_mit(VOLLWELLE, AUS_DER_SKIZZE));
    let mut bekannt = welle(0.015, 0.015);
    bekannt.retain(|(n, _)| !["r1", "r2", "l1", "l2"].contains(n));
    let los = loese(m, &bekannt, &["f"]);
    let soll = 1000.0 * 0.160_f64.powi(3) / (48.0 * 210e9 * kreis(0.015));
    let f = wert(&los, m, "f");
    assert!((f.abs() / soll - 1.0).abs() < 1e-6, "{f} {soll}");
}

#[test]
fn stufenwelle_wie_handgeschriebene_faelle() {
    let skizze = modell(&modell_text(AUS_DER_SKIZZE));
    let hand = modell(&modell_text(&format!(
        "cases Flächenmoment:\n    if z < 40[mm]: I = {a:e}[m^4]\n    if z >= 40[mm] and z < 120[mm]: I = {b:e}[m^4]\n    else: I = {a:e}[m^4]",
        a = kreis(0.015),
        b = kreis(0.020)
    )));
    let bekannt = welle(0.015, 0.020);
    let f_skizze = wert(&loese(skizze, &bekannt, &["f"]), skizze, "f");
    let f_hand = wert(&loese(hand, &bekannt, &["f"]), hand, "f");
    assert!(
        (f_skizze / f_hand - 1.0).abs() < 1e-6,
        "{f_skizze} {f_hand}"
    );
    // Der Bund macht die Welle steifer als die dünne Vollwelle (Handformel).
    let dünn = 1000.0 * 0.160_f64.powi(3) / (48.0 * 210e9 * kreis(0.015));
    assert!(f_skizze.abs() < dünn);
}

#[test]
fn gesuchtes_skizzenmass() {
    let m = modell(&modell_text(AUS_DER_SKIZZE));
    // Aus r2 = 20 mm die Durchbiegung, daraus rückwärts r2 wiederfinden.
    let los = loese(m, &welle(0.015, 0.020), &["f"]);
    let f = wert(&los, m, "f");
    let mut bekannt = welle(0.015, 0.020);
    bekannt.retain(|(n, _)| *n != "r2");
    bekannt.push(("f", f));
    let los = loese(m, &bekannt, &["r2"]);
    let r2 = wert(&los, m, "r2");
    assert!((r2 / 0.020 - 1.0).abs() < 1e-6, "{r2}");
}

#[test]
fn einfluss_eines_skizzenmasses_gegen_differenzenquotient() {
    let m = modell(&modell_text(AUS_DER_SKIZZE));
    let los = loese(m, &welle(0.015, 0.020), &["f"]);
    assert!(!los.einfluss_offen(), "{:?}", los.einfluss_grund());
    let (z, x) = (m.groesse_id("f").unwrap(), m.groesse_id("r2").unwrap());
    let e = los.einfluss(z, x).unwrap();
    let (wz, wx) = (los.wert(z).unwrap(), los.wert(x).unwrap());
    let exponent = match e.form() {
        Wirkform::Exponent => e.wert(),
        Wirkform::RelativJeEinheit => e.wert() * wx,
        Wirkform::EinheitenJeRelativ => e.wert() / wz,
        Wirkform::Steigung => e.wert() * wx / wz,
    };
    let h = 1e-3;
    let f = |r2: f64| wert(&loese(m, &welle(0.015, r2), &["f"]), m, "f").abs();
    let diff =
        (f(0.020 * (1.0 + h)).ln() - f(0.020 * (1.0 - h)).ln()) / ((1.0 + h).ln() - (1.0 - h).ln());
    assert!(
        (exponent - diff).abs() < 1e-3 * diff.abs().max(1.0),
        "{exponent} {diff}"
    );
}

#[test]
fn volumen_ist_das_integral_der_flaeche() {
    let text = format!(
        "{}\nquantity A(z) [m^2] \"Fläche\"\nquantity V1 [m^3] \"Volumen\"\nquantity V2 [m^3] \"Integral\"\nblock Fläche: A = revolve_area(Welle, z)\nblock V1: V1 = revolve_volume(Welle)\nblock V2: V2 = integral(A, 0[m], L)\n",
        modell_text(AUS_DER_SKIZZE)
    );
    let m = modell(&text);
    let los = loese(m, &welle(0.015, 0.020), &["V1", "V2"]);
    let (v1, v2) = (wert(&los, m, "V1"), wert(&los, m, "V2"));
    let soll = PI * (0.015_f64.powi(2) * 0.080 + 0.020_f64.powi(2) * 0.080);
    assert!((v1 / soll - 1.0).abs() < 1e-9, "{v1} {soll}");
    assert!((v2 / v1 - 1.0).abs() < 1e-9, "{v2} {v1}");
}

/// Eine Welle mit Viertelkreis-Ausrundung (r = 3 mm) am Absatz.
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
fn ausrundung_als_verlauf_ist_genau() {
    // Fläche als Verlauf über z; ihr Integral ist das Volumen der Skizze (Pappus).
    let text = format!(
        "{WELLE_RUND}
domain z [m] 0..L \"Ort\"
quantity L [m] 0.. \"Länge\"
quantity A(z) [m^2] \"Fläche\"
quantity V1 [m^3] \"Volumen\"
quantity V2 [m^3] \"Integral\"
quantity A38 [m^2] \"Fläche bei 38 mm\"
block Fläche: A = revolve_area(Welle, z)
block V1: V1 = revolve_volume(Welle)
block V2: V2 = integral(A, 0[m], L)
block Probe: A38 = A(38[mm])
"
    );
    let m = modell(&text);
    let los = loese(m, &[("L", 0.120)], &["V1", "V2", "A38"]);
    let soll = PI * (225.0 * 37.0 + (990.0 - 81.0 * PI) + 400.0 * 80.0) * 1e-9;
    let (v1, v2) = (wert(&los, m, "V1"), wert(&los, m, "V2"));
    assert!((v1 / soll - 1.0).abs() < 1e-9, "{v1} {soll}");
    assert!((v2 / soll - 1.0).abs() < 1e-7, "{v2} {soll}");
    let r = 18.0 - (9.0_f64 - 1.0).sqrt();
    let a = wert(&los, m, "A38");
    assert!((a / (PI * r * r * 1e-6) - 1.0).abs() < 1e-7, "{a}");
}

#[test]
fn abfrage_welche_groesse_welche_skizze_abtastet() {
    let m = modell(&modell_text(
        "block Flächenmoment: I = revolve_inertia(Welle, z)",
    ));
    let a = m.abtastungen();
    assert_eq!(a.len(), 1, "{a:?}");
    let a = &a[0];
    assert_eq!(a.funktion(), Abtastart::RevolveInertia);
    assert_eq!(a.skizze(), "Welle");
    assert_eq!(a.achse(), Skizzenachse::X);
    assert_eq!(a.lauf(), m.groesse_id("z"));
    assert_eq!(a.bezugspunkt(), None);
    assert_eq!(a.einheit(), "mm");
    // Grenzen: Ecken bei 0, 40, 120, 160 mm, je mit der Koordinate des Eckpunkts.
    let x: Vec<f64> = a.grenzen().iter().map(|g| g.0).collect();
    assert_eq!(x, [0.0, 40.0, 120.0, 160.0]);
    assert!(a.grenzen().iter().all(|g| g.1.is_some()));
    assert_eq!(
        m.groesse(a.groesse()).unwrap().name(),
        "revolve_inertia(Welle, z)"
    );
}

/// Die Stufenwelle mit der Gesamtlänge aus der Skizze: `L = max_x(Welle)`, Längen `l1..l3`.
fn mit_laenge_aus_skizze() -> String {
    modell_text(AUS_DER_SKIZZE)
        .replace("    distance O G = L\n", "    distance E F = l3\n")
        .replace(
            "quantity L [m] 0..10 \"Länge\"",
            "quantity l3 [m] 0.. \"Länge 3\"\nquantity L [m] 0..10 = max_x(Welle) \"Länge\"",
        )
}

fn suche_mass(m: &'static Modell, gesucht: &str, ziel_f: f64) -> f64 {
    let mut bekannt = vec![
        ("r1", 0.015),
        ("r2", 0.020),
        ("l1", 0.040),
        ("l2", 0.080),
        ("l3", 0.040),
        ("E", 210e9),
        ("F", 1000.0),
        ("a", 0.080),
    ];
    bekannt.retain(|(n, _)| *n != gesucht);
    bekannt.push(("f", ziel_f));
    wert(&loese(m, &bekannt, &[gesucht]), m, gesucht)
}

#[test]
fn gesuchtes_mass_mit_laenge_aus_der_skizze() {
    let m = modell(&mit_laenge_aus_skizze());
    // Vorwärts: f bei r2 = 25 mm; rückwärts muss r2 = 25 mm herauskommen, obwohl die
    // Zeichnung 20 mm hat.
    let mut k = vec![
        ("r1", 0.015),
        ("r2", 0.025),
        ("l1", 0.040),
        ("l2", 0.080),
        ("l3", 0.040),
        ("E", 210e9),
        ("F", 1000.0),
        ("a", 0.080),
    ];
    let f = wert(&loese(m, &k, &["f"]), m, "f");
    let r2 = suche_mass(m, "r2", f);
    assert!((r2 / 0.025 - 1.0).abs() < 1e-6, "{r2}");
    // Gesuchte Länge des rechten Zapfens, Gesamtlänge aus der Skizze.
    k[2].1 = 0.040;
    k[4].1 = 0.050;
    k[1].1 = 0.020;
    let f = wert(&loese(m, &k, &["f"]), m, "f");
    let l3 = suche_mass(m, "l3", f);
    assert!((l3 / 0.050 - 1.0).abs() < 1e-6, "{l3}");
}

fn versuche(text: &str, l: f64) -> Result<(), String> {
    let m = modell(text);
    let frage = Frage::aus_namen(m, &["E", "F", "a", "L"], &["f"]).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let mut b = Belegung::neu();
    for (n, w) in [("E", 210e9), ("F", 1000.0), ("a", 0.08), ("L", l)] {
        b.setze(m.groesse_id(n).unwrap(), w);
    }
    Ort::neu(gf, &b)
        .unwrap()
        .loese()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[test]
fn laufgroesse_ueber_die_skizze_hinaus_wird_gemeldet() {
    // Die Skizze ist 160 mm lang, das Gebiet reicht bis 200 mm. Vorher steht eine
    // Abtastung ohne Laufgröße: Sie darf die Prüfung nicht abbrechen.
    let i = "quantity Lm [m]\nblock Länge Skizze: Lm = max_x(Welle)\nblock Flächenmoment: I = pi/4*top(Welle, z)^4";
    let text = modell_mit(VOLLWELLE, i);
    assert!(versuche(&text, 0.16).is_ok());
    let e = versuche(&text, 0.2).unwrap_err();
    // Der ursprüngliche Fehler bleibt, der Grund hängt an.
    assert!(e.contains("keine Lösung"), "{e}");
    assert!(
        e.contains("vermutlich") && e.contains("Welle") && e.contains("160"),
        "{e}"
    );
    // Mit Bezugspunkt C (bei 160 mm) zählt die Stelle ab C: schon 0..100 mm ist zu weit.
    let mit_bezug = modell_mit(
        VOLLWELLE,
        "block Flächenmoment: I = pi/4*top(Welle, z, C)^4",
    );
    assert!(
        versuche(&mit_bezug, 0.1)
            .unwrap_err()
            .contains("vermutlich")
    );
    let ohne = modell_mit(VOLLWELLE, "block Flächenmoment: I = pi/4*top(Welle, z)^4");
    assert!(versuche(&ohne, 0.1).is_ok());
}

#[test]
fn keine_vermutung_wenn_die_grenze_unbekannt_ist() {
    // Die Gesamtlänge kommt aus der Skizze (unbekannte Grenze) und f ist unerreichbar: Die
    // Meldung bleibt der ursprüngliche Fehler, ohne die Vermutung zur Spanne.
    let text = include_str!("../../modelle/welle.wn").replace("f = 2[um]", "f = 1[m]");
    let m = lies_modell(&text).unwrap();
    let f = m
        .fragen()
        .iter()
        .find(|f| f.name() == "Bundradius")
        .unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let e = Ort::neu(&g, s.belegung())
        .and_then(Ort::loese)
        .err()
        .map(|e| e.to_string());
    if let Some(e) = e {
        assert!(!e.contains("vermutlich"), "{e}");
    }
}

/// Eine voll bestimmte Drehskizze, deren Punkt O neben dem fixierten Ursprung gezeichnet
/// ist: Newton trifft `O.y = 0` bis auf etwa 1e-309, und der Rest durfte daran nicht als
/// „Formeln ohne Wert“ scheitern (Quentin, 2026-12-18).
const DREHSKIZZE: &str = "\
sketch Drehskizze [mm]
    point O 0, -0.000001
    point A 0, 19.999999
    point B 45, 19.999999
    point C 50, 24.999999
    point D 68.098333, 24.999999
    point E 73.098333, 19.999999
    point F 83.098333, 19.999999
    point G 83.098333, -0.000002
    point H 45, 19.999999
    point I 73.098333, 19.999999
    point J 59.049166, 24.999999
    point K 59.049166, 19.999999
    line O A
    line A B
    line B C
    line C D
    line D E
    line E F
    line F G
    construction line H I
    line O G
    construction line J K
    fix O = 0[mm], 0[mm]
    vertical O A
    horizontal A B
    horizontal C D
    horizontal E F
    vertical F G
    horizontal G O
    distance O A = 10[mm]
    distance A B = 45[mm]
    distance E F = 10[mm]
    horizontal H I
    coincident H B
    coincident I E
    midpoint J, C D
    midpoint K, H I
    vertical J K
    distance J K = 5[mm]
    angle B C, H I = -45[deg]
    distance C D = 20[mm]
end
quantity L_z [mm] = max_x(Drehskizze) \"Ende von Drehskizze\"
domain z [mm] 0..L_z
quantity d(z) [mm] = 2*top(Drehskizze, z)
";

#[test]
fn fixpunkt_fast_auf_null_loest() {
    let m = modell(DREHSKIZZE);
    let los = loese(m, &[], &["d"]);
    // C liegt 5 mm über B, D 20 mm rechts von C; E spiegelt B um die Mitte von C D (60
    // mm), F 10 mm dahinter. L_z steht in seiner Einheit mm.
    assert!((wert(&los, m, "L_z") - 85.0).abs() < 1e-9);
}
