//! Ein algebraischer Verlauf (ohne Ableitung) im Nenner einer Differenzialgleichung löst
//! wie die gleiche Zahl: Der Löser startet ihn mit dem Startwert der Größe statt mit null
//! (sonst steht `M/EI` im ersten Rest als `0/0`).
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::{Ort, Struktur, lies_modell};

/// Balken auf zwei Lagern, Einzellast in der Mitte; `{steifigkeit}` ersetzt die Zeile der
/// Krümmung samt Größe der Steifigkeit.
fn durchbiegung(steifigkeit: &str) -> f64 {
    let text = format!(
        "domain z [m] 0..L \"Ort\"
quantity L [m] 0.. \"Länge\"
quantity E [Pa] 0.. \"Elastizitätsmodul\"
quantity I0 [m^4] 0.. \"Flächenmoment\"
quantity F [N] -1e7..1e7 \"Last\"
quantity a [m] 0.. \"Ort der Last\"
quantity f [m] \"Durchbiegung\"
quantity w(z) [m] \"Durchbiegung\"
quantity phi(z) [1] \"Neigung\"
quantity M(z) [N*m] \"Moment\"
quantity V(z) [N] \"Querkraft\"
{steifigkeit}
block Balken:
    Biegelinie: der(w) = phi
    Momentenverlauf: der(M) = V
    Gleichgewicht: der(V) = 0[N/m]
block Last: jump(V, a) = -F
block Lagerung:
    Lager links: w(0[m]) = 0[m]
    Lager rechts: w(L) = 0[m]
    Moment links: M(0[m]) = 0[N*m]
    Moment rechts: M(L) = 0[N*m]
block Durchbiegung: f = w(a)

question Biegung \"Durchbiegung\"
    known L = 160[mm], E = 210[GPa], I0 = 4e-8[m^4], F = 1[kN], a = 80[mm]
    find f
end
"
    );
    let m = lies_modell(&text).map_err(|e| e.to_string()).unwrap();
    let frage = m.fragen().iter().find(|f| f.name() == "Biegung").unwrap();
    let s = frage.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung())
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())
        .unwrap();
    l.wert(m.groesse_id("f").unwrap()).unwrap()
}

#[test]
fn verlauf_im_nenner_wie_die_zahl() {
    let zahl = durchbiegung("block Krümmung: der(phi) = -M/(E*I0)");
    let soll = 1000.0 * 0.16_f64.powi(3) / (48.0 * 210e9 * 4e-8);
    assert!((zahl.abs() / soll - 1.0).abs() < 1e-6, "{zahl} {soll}");
    // Konstanter Verlauf der Steifigkeit.
    let verlauf = durchbiegung(
        "quantity I(z) [m^4] \"Flächenmoment über z\"\nblock Verlauf I: I = I0\nblock Krümmung: der(phi) = -M/(E*I)",
    );
    assert!((verlauf / zahl - 1.0).abs() < 1e-9, "{verlauf} {zahl}");
    // Abschnittsweise: dünn bis 80 mm, dann doppelt so steif. Gegenprobe: `cases` auf der DGL.
    let stufe = durchbiegung(
        "quantity I(z) [m^4] \"Flächenmoment über z\"\ncases Verlauf I:\n    if z < 80[mm]: I = I0\n    else: I = 2*I0\nblock Krümmung: der(phi) = -M/(E*I)",
    );
    let direkt = durchbiegung(
        "cases Krümmung:\n    if z < 80[mm]: der(phi) = -M/(E*I0)\n    else: der(phi) = -M/(E*2*I0)",
    );
    assert!((stufe / direkt - 1.0).abs() < 1e-9, "{stufe} {direkt}");
}
