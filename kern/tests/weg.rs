//! A5: Wege der Skizze (`path`): Länge und Funktionen der Bogenlänge gegen die Handrechnung,
//! Lesefehler, Verlauf über der Bogenlänge.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use wirknetz_kern::{Belegung, Frage, Ort, Struktur, lies_modell};

/// Strecke 100 mm nach rechts, Viertelkreis (r = 50 mm) nach oben, Strecke 100 mm nach oben.
const BAHN: &str = "\
sketch S [mm] \"Bahn\"
    point O 0, 0
    point A 100, 0
    point M 100, 50
    point B 150, 50
    point C 150, 150
    line O A
    arc M A B
    line B C
    path Weg O A B C
    path Rueck C B A O
    fix O = 0, 0
    fix A = 100, 0
    fix M = 100, 50
    horizontal M B
    fix C = 150, 150
end
";

fn werte(text: &str, formel: &str) -> Result<f64, String> {
    // Winkel und Krümmung ohne Länge: mit einer Länge malnehmen, damit `y` [m] stimmt.
    let formel = if formel.starts_with("angle_at") {
        format!("{formel} * 1[m]")
    } else if formel.starts_with("curvature_at") {
        format!("{formel} * 1[m^2]")
    } else {
        formel.to_owned()
    };
    let text = format!(
        "{text}\nquantity y [m] \"Ergebnis\"\nblock Y: y = {formel}\n\nquestion F\n    find y\nend\n"
    );
    loese(&text)
}

fn loese(text: &str) -> Result<f64, String> {
    let m = lies_modell(text).map_err(|e| e.to_string())?;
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
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{a} {b}");
}

#[test]
fn laenge_ist_strecken_plus_bogenlaenge() {
    nahe(
        werte(BAHN, "length(S.Weg)").unwrap(),
        0.2 + 0.05 * FRAC_PI_2,
    );
    nahe(
        werte(BAHN, "length(S.Rueck)").unwrap(),
        0.2 + 0.05 * FRAC_PI_2,
    );
}

#[test]
fn lage_richtung_und_kruemmung_in_jedem_stueck() {
    let ende_bogen = 0.1 + 0.05 * FRAC_PI_2;
    let mitte = 0.1 + 0.05 * FRAC_PI_4;
    // Erste Strecke.
    nahe(werte(BAHN, "x_at(S.Weg, 50[mm])").unwrap(), 0.05);
    nahe(werte(BAHN, "y_at(S.Weg, 50[mm])").unwrap(), 0.0);
    nahe(werte(BAHN, "angle_at(S.Weg, 50[mm])").unwrap(), 0.0);
    nahe(werte(BAHN, "curvature_at(S.Weg, 50[mm])").unwrap(), 0.0);
    // Mitte des Bogens: 45 Grad weiter.
    let s = format!("{mitte}[m]");
    let w = 0.05 * FRAC_PI_4.cos();
    nahe(werte(BAHN, &format!("x_at(S.Weg, {s})")).unwrap(), 0.1 + w);
    nahe(werte(BAHN, &format!("y_at(S.Weg, {s})")).unwrap(), 0.05 - w);
    nahe(
        werte(BAHN, &format!("angle_at(S.Weg, {s})")).unwrap(),
        FRAC_PI_4,
    );
    nahe(
        werte(BAHN, &format!("curvature_at(S.Weg, {s})")).unwrap(),
        20.0,
    );
    // Zweite Strecke, 10 mm nach dem Bogen.
    let s = format!("{}[m]", ende_bogen + 0.01);
    nahe(werte(BAHN, &format!("x_at(S.Weg, {s})")).unwrap(), 0.15);
    nahe(werte(BAHN, &format!("y_at(S.Weg, {s})")).unwrap(), 0.06);
    nahe(
        werte(BAHN, &format!("angle_at(S.Weg, {s})")).unwrap(),
        FRAC_PI_2,
    );
    nahe(
        werte(BAHN, &format!("curvature_at(S.Weg, {s})")).unwrap(),
        0.0,
    );
}

#[test]
fn umgekehrt_durchlaufen_dreht_den_winkel_stetig_fort() {
    // C nach B: nach unten (-π/2); der Bogen im Uhrzeigersinn: Krümmung negativ, Winkel
    // sinkt; die letzte Strecke zeigt nach links: -π, nicht +π.
    nahe(
        werte(BAHN, "angle_at(S.Rueck, 50[mm])").unwrap(),
        -FRAC_PI_2,
    );
    let s = format!("{}[m]", 0.1 + 0.05 * FRAC_PI_4);
    nahe(
        werte(BAHN, &format!("angle_at(S.Rueck, {s})")).unwrap(),
        -FRAC_PI_2 - FRAC_PI_4,
    );
    nahe(
        werte(BAHN, &format!("curvature_at(S.Rueck, {s})")).unwrap(),
        -20.0,
    );
    let s = format!("{}[m]", 0.1 + 0.05 * FRAC_PI_2 + 0.05);
    nahe(
        werte(BAHN, &format!("angle_at(S.Rueck, {s})")).unwrap(),
        -PI,
    );
    nahe(werte(BAHN, &format!("x_at(S.Rueck, {s})")).unwrap(), 0.05);
}

#[test]
fn integral_des_kosinus_ist_der_unterschied_der_lagen() {
    let text = format!(
        "{BAHN}
domain s [m] 0..L \"Bogenlänge\"
quantity L [m] 0.. \"Länge\"
quantity c(s) [1] \"cos der Richtung\"
quantity sn(s) [1] \"sin der Richtung\"
quantity dx [m] \"Unterschied x\"
quantity dy [m] \"Unterschied y\"
block C: c = cos(angle_at(S.Weg, s))
block SN: sn = sin(angle_at(S.Weg, s))
block DX: dx = integral(c, 0[m], L)
block DY: dy = integral(sn, 0[m], L)
block LL: L = length(S.Weg)
"
    );
    let m = lies_modell(&format!("{text}\nquestion F\n    find dx, dy\nend\n")).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "F").unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung()).and_then(Ort::loese).unwrap();
    let dx = l.wert(m.groesse_id("dx").unwrap()).unwrap();
    let dy = l.wert(m.groesse_id("dy").unwrap()).unwrap();
    assert!((dx - 0.15).abs() < 1e-6, "{dx}");
    assert!((dy - 0.15).abs() < 1e-6, "{dy}");
}

#[test]
fn lesefehler_in_worten() {
    let ohne_weg = werte(BAHN, "x_at(S.Nirgends, 10[mm])").unwrap_err();
    assert!(
        ohne_weg.contains("keinen Weg") || ohne_weg.contains("has no path"),
        "{ohne_weg}"
    );
    let ausserhalb = werte(BAHN, "x_at(S.Weg, 500[mm])").unwrap_err();
    assert!(!ausserhalb.is_empty());
    let getrennt = BAHN.replace("path Weg O A B C", "path Weg O B");
    let e = lies_modell(&getrennt).map(|_| ()).unwrap_err().to_string();
    assert!(
        e.contains("kein Element") || e.contains("no element"),
        "{e}"
    );
    let unbekannt = BAHN.replace("path Weg O A B C", "path Weg O A Z");
    assert!(lies_modell(&unbekannt).is_err());
}

#[test]
fn mehrdeutig_waehlt_die_klammer() {
    let text = "\
sketch S [mm] \"Zwei Wege\"
    point A 0, 0
    point B 100, 0
    point M 50, 0
    point N 50, 20
    arc M A B
    construction line A B
    construction arc N A B
    path Gerade A B
    fix A = 0, 0
    fix B = 100, 0
    fix M = 50, 0
    fix N = 50, 20
end
";
    let e = lies_modell(text).map(|_| ()).unwrap_err().to_string();
    assert!(
        e.contains("mehrere Elemente") || e.contains("several elements"),
        "{e}"
    );
}

#[test]
fn klammer_waehlt_den_bogen_mit_seinem_mittelpunkt() {
    let text = "\
sketch S [mm] \"Zwei Wege\"
    point A 0, 0
    point B 100, 0
    point M 50, 0
    point N 50, 20
    arc M A B
    construction line A B
    construction arc N A B
    path Halb A (M) B
    path Flach A B (N) A
    fix A = 0, 0
    fix M = 50, 0
    fix N = 50, 20
end
";
    // Der Halbkreis hat die Länge π·50 mm; mit Klammer ist der Weg eindeutig.
    let nur_halb = text.replace("    path Flach A B (N) A\n", "");
    nahe(werte(&nur_halb, "length(S.Halb)").unwrap(), PI * 0.05);
    // Die Klammer nennt den Mittelpunkt eines Bogens, der es nicht gibt.
    let falsch = nur_halb
        .replace("A (M) B", "A (O) B")
        .replace("point M", "point O2\n    point M");
    assert!(lies_modell(&falsch).is_err());
}

#[test]
fn gesuchtes_mass_aus_gegebener_weglaenge_und_einfluss() {
    // Eine Strecke der Länge a, dann ein Viertelkreis mit r = 50 mm: a aus der Weglänge.
    let text = "\
sketch S [mm] \"Bahn\"
    point O 0, 0
    point A 100, 0
    point M 100, 50
    point B 150, 50
    line O A
    arc M A B
    path Weg O A B
    fix O = 0, 0
    horizontal O A
    horizontal M B
    vertical A M
    distance A M = 50[mm]
    distance O A = a
end
quantity a [mm] 0.. \"Länge der Strecke\"
quantity y [m] \"Weglänge\"
block Y: y = length(S.Weg)
";
    let m = lies_modell(text).unwrap();
    let frage = Frage::aus_namen(&m, &["y"], &["a"]).unwrap();
    let st = Struktur::neu(&m);
    let g = st.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(m.groesse_id("y").unwrap(), 0.3);
    let l = Ort::neu(&g, &b).and_then(Ort::loese).unwrap();
    let a = l.wert(m.groesse_id("a").unwrap()).unwrap();
    // `a` steht in mm.
    nahe(a, 1000.0 * (0.3 - 0.05 * FRAC_PI_2));
}

/// Die Abfrage für die Zeichnung (`weg_stelle`) gibt dieselben Werte wie die Gleichungen.
#[test]
fn weg_stelle_fuer_die_zeichnung() {
    use wirknetz_kern::werkzeug::Werkzeugblock;
    let m = lies_modell(BAHN).unwrap();
    let eintrag = m.werkzeug("S").unwrap();
    let Werkzeugblock::Skizze(s) = &eintrag.block;
    let lagen: Vec<[f64; 2]> = s.punkte().iter().map(|p| p.lage).collect();
    let ganz = 200.0 + 25.0 * PI;
    assert!((s.weg_laenge("Weg", &lagen).unwrap() - ganz).abs() < 1e-9);
    // Mitte des Viertelkreises (r = 50 mm, Mittelpunkt (100, 50)): 22,5° vor dem Ende.
    let st = s
        .weg_stelle("Weg", &lagen, 100.0 + 25.0 * PI / 2.0)
        .unwrap();
    let a = -FRAC_PI_2 + FRAC_PI_4;
    assert!((st.lage[0] - (100.0 + 50.0 * a.cos())).abs() < 1e-9);
    assert!((st.lage[1] - (50.0 + 50.0 * a.sin())).abs() < 1e-9);
    assert!((st.winkel - FRAC_PI_4).abs() < 1e-9);
    assert!((st.kruemmung - 1.0 / 50.0).abs() < 1e-12);
    assert!(s.weg_stelle("Weg", &lagen, ganz + 1.0).is_none());
    assert!(s.weg_stelle("Nix", &lagen, 0.0).is_none());
    let g = s.weg_grenzen("Weg", &lagen).unwrap();
    assert_eq!(g.len(), 4);
    assert!((g[3] - ganz).abs() < 1e-9);
}

#[test]
fn stelle_am_ende_gilt_auch_mit_bewegten_massen() {
    // Gleiche Bahn mit Maßen, die von der Zeichnung abweichen: g und r statt fester Punkte.
    let text = "\
sketch S [mm] \"Bahn\"
    point O 0, 0
    point A 100, 0
    point M 100, 50
    point B 150, 50
    point C 150, 150
    line O A
    arc M A B
    line B C
    path Weg O A B C
    fix O = 0, 0
    horizontal O A
    distance O A = g
    vertical A M
    distance A M = r
    horizontal M B
    vertical B C
    distance B C = 100[mm]
end
quantity g [mm] 0..
quantity r [mm] 0..
quantity Lw [m] \"Weglänge\"
quantity ende [1] \"Endwinkel\"
block LL: Lw = length(S.Weg)
block EE: ende = angle_at(S.Weg, Lw)
";
    let m = lies_modell(text).unwrap();
    let frage = Frage::aus_namen(&m, &["g", "r"], &["ende"]).unwrap();
    let st = Struktur::neu(&m);
    let gf = st.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(m.groesse_id("g").unwrap(), 60.0);
    b.setze(m.groesse_id("r").unwrap(), 80.0);
    let l = Ort::neu(&gf, &b).and_then(Ort::loese).unwrap();
    nahe(l.wert(m.groesse_id("ende").unwrap()).unwrap(), FRAC_PI_2);
}

/// Strecke, Viertelkreis, Strecke mit Maßen `g` und `r`; `horizontal M B` lässt B links oder
/// rechts von M zu.
const BAHN_MASSE: &str = "\
sketch S [mm] \"Bahn\"
    point O 0, 0
    point A 100, 0
    point M 100, 50
    point B 150, 50
    point C 150, 150
    line O A
    arc M A B
    line B C
    path Weg O A B C
    fix O = 0, 0
    horizontal O A
    distance O A = g
    vertical A M
    distance A M = r
    horizontal M B
    vertical B C
    distance B C = 100[mm]
end
quantity g [mm] 0..
quantity r [mm] 0..
quantity Lw [m] \"Weglänge\"
block LL: Lw = length(S.Weg)
";

fn weglaenge(g: f64, r: f64) -> Result<f64, String> {
    let m = lies_modell(BAHN_MASSE).unwrap();
    let frage = Frage::aus_namen(&m, &["g", "r"], &["Lw"]).unwrap();
    let st = Struktur::neu(&m);
    let gf = st.pruefe(&frage).map_err(|e| e.to_string())?;
    let mut b = Belegung::neu();
    b.setze(m.groesse_id("g").unwrap(), g);
    b.setze(m.groesse_id("r").unwrap(), r);
    let l = Ort::neu(&gf, &b)
        .and_then(Ort::loese)
        .map_err(|e| e.to_string())?;
    Ok(l.wert(m.groesse_id("Lw").unwrap()).unwrap())
}

#[test]
fn kleine_massaenderung_rechnet_weiter() {
    nahe(
        weglaenge(120.0, 40.0).unwrap(),
        0.12 + 0.04 * FRAC_PI_2 + 0.1,
    );
}

#[test]
fn umgeklappter_bogen_wird_gemeldet() {
    // Gezeichnet liegt B rechts von M (90°); ein Maß zwingt B nach links: Fehler in Worten
    // statt einer falschen Länge.
    let text = BAHN_MASSE.replace("    horizontal M B\n", "    distance_x B M = 0.6 * r\n");
    let m = lies_modell(&text).unwrap();
    let frage = Frage::aus_namen(&m, &["g", "r"], &["Lw"]).unwrap();
    let st = Struktur::neu(&m);
    let gf = st.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(m.groesse_id("g").unwrap(), 120.0);
    b.setze(m.groesse_id("r").unwrap(), 40.0);
    let ergebnis = Ort::neu(&gf, &b).and_then(Ort::loese);
    let e = ergebnis.map(|_| ()).unwrap_err().to_string();
    assert!(e.contains("umgeklappt") || e.contains("flipped"), "{e}");
}
