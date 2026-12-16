//! Ein gesuchtes Maß, das über einen Verlauf im Nenner wirkt (`der(phi) = -M/(E*I)` mit
//! `I(z)` aus dem Maß), wird gefunden, auch wenn sein Startwert weit von der Lösung liegt und
//! es über Zeilen ohne Verlauf an anderen Unbekannten hängt (wie die Maße einer Skizze an
//! ihren Punkten).
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::{Belegung, Frage, Modell, Ort, Struktur, lies_modell};

/// Welle auf zwei Lagern mit Einzellast bei `a`; `{verlauf}` legt `I(z)` fest.
fn modell(verlauf: &str) -> Modell {
    let text = format!(
        "domain z [m] 0..L \"Ort\"
quantity L [m] 0..10 \"Länge\"
quantity E [Pa] 0.. \"Elastizitätsmodul\"
quantity r1 [m] 0.. \"Radius außen\"
quantity r2 [m] 0.016..0.05 \"Radius Bund\"
quantity F [N] -1e7..1e7 \"Last\"
quantity a [m] 0.. \"Ort der Last\"
quantity f [m] \"Durchbiegung\"
quantity I(z) [m^4] \"Flächenmoment\"
quantity w(z) [m] \"Durchbiegung\"
quantity phi(z) [1] \"Neigung\"
quantity M(z) [N*m] \"Moment\"
quantity V(z) [N] \"Querkraft\"
{verlauf}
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
    );
    lies_modell(&text).map_err(|e| e.to_string()).unwrap()
}

fn loese(m: &Modell, bekannt: &[(&str, f64)], gesucht: &str) -> f64 {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, &[gesucht]).unwrap();
    let struktur = Struktur::neu(m);
    let geprueft = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::neu();
    for (name, wert) in bekannt {
        belegung.setze(m.groesse_id(name).unwrap(), *wert);
    }
    let loesung = Ort::neu(&geprueft, &belegung)
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())
        .unwrap();
    loesung.wert(m.groesse_id(gesucht).unwrap()).unwrap()
}

/// Bekannte Größen in SI; `ohne` fehlt, `dazu` kommt hinzu.
fn bekannt(ohne: &str, dazu: (&'static str, f64)) -> Vec<(&'static str, f64)> {
    let mut v = vec![
        ("L", 0.160),
        ("E", 210e9),
        ("r1", 0.015),
        ("r2", 0.020),
        ("F", 1000.0),
        ("a", 0.080),
    ];
    v.retain(|(n, _)| *n != ohne);
    v.push(dazu);
    v
}

#[test]
fn gesuchter_radius_ueber_eine_zwischengroesse() {
    // Der Radius des Bunds wirkt links über die Höhe `y` (wie der Punkt einer Skizze, mit
    // Vorzeichen und ohne Bereich), die eine Zeile ohne Verlauf an ihn bindet, rechts
    // unmittelbar. `y` startet bei 1 m, `r2` in der Mitte seines Bereichs.
    let m = modell(
        "quantity y [m] \"Höhe des Bunds links\"
block Maß: y - r1 = r2 - r1
cases Flächenmoment:
    if z < 40[mm]: I = pi/4*r1^4
    if z >= 40[mm] and z < 80[mm]: I = pi/4*y^4
    if z >= 80[mm] and z < 120[mm]: I = pi/4*r2^4
    else: I = pi/4*r1^4",
    );
    for soll in [0.0165, 0.020, 0.030, 0.049] {
        let mut hin = bekannt("r2", ("r2", soll));
        hin.retain(|(n, _)| *n != "f");
        let f = loese(&m, &hin, "f");
        let r2 = loese(&m, &bekannt("r2", ("f", f)), "r2");
        assert!((r2 / soll - 1.0).abs() < 1e-6, "{r2} {soll}");
    }
}

#[test]
fn mass_geht_beim_start_zur_zeichnung() {
    // Stufenwelle als Skizze, die Länge des Gebiets kommt aus der Skizze. Der Bund ist mit
    // 20 mm gezeichnet, der gesuchte Radius `r2` startet in der Mitte seines Bereichs (10 mm,
    // unter `r1`). Ein Abstand kennt kein Vorzeichen: Ginge beim Start die Zeichnung zum Maß
    // statt das Maß zur Zeichnung, fiele der Bund in sich zusammen.
    let text = "sketch Welle [mm] \"Kontur über der Drehachse\"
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
    distance E F = l3
end
domain z [m] 0..L \"Ort\"
quantity r1 [m] 0.001..0.1 \"Radius der Zapfen\"
quantity r2 [m] 0.001..0.1 \"Radius des Bunds\"
quantity l1 [m] 0.. \"Länge links\"
quantity l2 [m] 0.. \"Länge des Bunds\"
quantity l3 [m] 0.. \"Länge rechts\"
quantity L [m] 0.. = max_x(Welle) \"Gesamtlänge\"
quantity E [Pa] 0.. \"Elastizitätsmodul\"
quantity F [N] -1e7..1e7 \"Last\"
quantity a [m] 0.. \"Ort der Last\"
quantity f [m] \"Durchbiegung\"
quantity I(z) [m^4] = revolve_inertia(Welle, z) \"Flächenmoment\"
quantity w(z) [m] \"Durchbiegung\"
quantity phi(z) [1] \"Neigung\"
quantity M(z) [N*m] \"Moment\"
quantity V(z) [N] \"Querkraft\"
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
";
    let m = lies_modell(text).map_err(|e| e.to_string()).unwrap();
    let fest = [
        ("r1", 0.015),
        ("l1", 0.040),
        ("l2", 0.080),
        ("l3", 0.040),
        ("E", 210e9),
        ("F", 1000.0),
        ("a", 0.080),
    ];
    let mit = |dazu: (&'static str, f64)| {
        let mut v = fest.to_vec();
        v.push(dazu);
        v
    };
    let f = loese(&m, &mit(("r2", 0.021)), "f");
    let r2 = loese(&m, &mit(("f", f)), "r2");
    assert!((r2 / 0.021 - 1.0).abs() < 1e-6, "{r2}");
}
