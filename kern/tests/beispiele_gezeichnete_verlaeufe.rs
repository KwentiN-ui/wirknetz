//! A3 Teil 4: die Beispiele `trapezlast.wn` und `fahrprofil.wn` gegen Handrechnung. Die
//! gezeichnete Last gibt dieselbe Durchbiegung wie die Last als Formel; die Dreieckslast
//! gibt die Handformel `w0 L^4 / (120 E I)`; das Fahrprofil gibt Weg und Höchstgeschwindigkeit
//! der Trapezfläche.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::{Ort, Struktur, lies_modell};

const TRAPEZ: &str = include_str!("../../modelle/trapezlast.wn");
const PROFIL: &str = include_str!("../../modelle/fahrprofil.wn");

/// Löst die Frage `frage` des Texts und gibt den Wert der Größe `name`.
fn wert(text: &str, frage: &str, name: &str) -> f64 {
    let m = lies_modell(text).unwrap_or_else(|e| panic!("{e}"));
    let f = m.fragen().iter().find(|f| f.name() == frage).unwrap();
    let s = f
        .stellung()
        .unwrap_or_else(|| panic!("{:?}", f.hindernisse()));
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung()).and_then(Ort::loese).unwrap();
    l.wert(m.groesse_id(name).unwrap()).unwrap()
}

fn nahe(a: f64, b: f64, eps: f64) {
    assert!((a - b).abs() <= eps * b.abs(), "{a} gegen {b}");
}

#[test]
fn trapezlast_gezeichnet_gleich_formel() {
    let gezeichnet = wert(TRAPEZ, "Durchbiegung", "f");
    // Dieselbe Last als Formel: Rampen und Plateau, ohne Skizze.
    let (kopf, rest) = TRAPEZ.split_once("sketch Last").unwrap();
    let (_, nach) = rest.split_once("\nend\n").unwrap();
    let formel = format!("{kopf}{nach}")
        .replace("top(Last, x)", "(q0*min(min(1, x/rampe), (L - x)/rampe))")
        .replace("max_x(Last)", "(2*rampe + plateau)")
        .replace(" = area(Last)", "")
        .replace("find  f, F_ges, w, q", "find  f, w, q");
    nahe(gezeichnet, wert(&formel, "Durchbiegung", "f"), 1e-5);
    // Die Fläche unter der Kurve ist die Gesamtlast: q0 * (Plateau + Rampe) = 15 kN.
    nahe(wert(TRAPEZ, "Durchbiegung", "F_ges"), 15_000.0, 1e-9);
}

#[test]
fn gesuchtes_plateau_trifft_die_grenze() {
    // Mit dem gefundenen Plateau gibt die Vorwärtsfrage die gesetzte Durchbiegung.
    let plateau = wert(TRAPEZ, "Plateau", "plateau");
    let text = TRAPEZ.replace("plateau = 1[m]", &format!("plateau = {plateau:.12}[m]"));
    nahe(wert(&text, "Durchbiegung", "f"), 0.3e-3, 1e-6);
}

#[test]
fn dreieckslast_gegen_handformel() {
    // Frei aufliegend, Dreieck mit Spitze w0 in der Mitte: w_max = w0 L^4 / (120 E I).
    let text = "\
domain x [m] 0..L \"Ort\"
quantity L [m] 0.. \"Länge\"
quantity w0 [N/m] 0.. \"Spitze\"
quantity E [Pa] 0.. \"E-Modul\"
quantity I [m^4] 0.. \"Flächenmoment\"
quantity f [m] 0.. \"größte Durchbiegung\"
quantity q(x) [N/m] = top(Last, x) \"Last\"
quantity w(x) [m] \"Durchbiegung\"
quantity phi(x) [1] \"Neigung\"
quantity M(x) [N*m] \"Moment\"
quantity V(x) [N] \"Querkraft\"
sketch Last [m, N/m] \"Dreieck\"
    point O 0, 0
    point A 1, 5000
    point C 2, 0
    line O A
    line A C
    fix O = 0[m], 0[N/m]
    horizontal O C
    distance_y O A = w0
    distance_x O A = L/2
    distance_x A C = L/2
end
block Balken:
    der(w) = phi
    der(phi) = M/(E*I)
    der(M) = V
    der(V) = -q
block Lager:
    w(0) = 0
    w(L) = 0
    M(0) = 0
    M(L) = 0
block Größte: f = max(abs(w))
question F \"Durchbiegung\"
    known w0 = 6[kN/m], E = 210[GPa], I = 8e-6[m^4], L = 3[m]
    find f
end
";
    let hand = 6000.0 * 3.0_f64.powi(4) / (120.0 * 210e9 * 8e-6);
    nahe(wert(text, "F", "f"), hand, 1e-4);
}

#[test]
fn fahrprofil_weg_und_hoechstgeschwindigkeit() {
    // Trapezfläche: 6 m/s * (12 s + 4 s) = 96 m, größte Beschleunigung 1,5 m/s^2.
    nahe(wert(PROFIL, "Weg", "weg"), 96.0, 1e-9);
    nahe(wert(PROFIL, "Weg", "a_max"), 1.5, 1e-9);
    // 100 m in 20 s mit 4 s Rampen: v_max * (20 s - 4 s) = 100 m.
    nahe(wert(PROFIL, "Hoechstgeschwindigkeit", "v_max"), 6.25, 1e-9);
    // Die größte Beschleunigung kommt aus dem abgeleiteten Verlauf: v_max / rampe.
    nahe(
        wert(PROFIL, "Hoechstgeschwindigkeit", "a_max"),
        1.5625,
        1e-6,
    );
}
