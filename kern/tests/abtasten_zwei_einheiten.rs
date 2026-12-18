//! A3 Teil 2: Skizzen mit einer Einheit je Achse (`sketch Last [m, N/m]`): Kopf, Werte,
//! Fläche unter der Kurve, Meldungen für alles, was beide Achsen mischt.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Ort, Struktur, lies_modell};

/// Streckenlast als Trapez: Rampe auf 2 N/m, Plateau von 1 bis 3 m, Rampe zurück bis 4 m.
const LAST: &str = "\
sketch Last [m, N/m] \"Streckenlast\"
    point O 0, 0
    point A 1, 2
    point B 3, 2
    point C 4, 0
    line O A
    line A B
    line B C
    fix O = 0[m], 0[N/m]
    fix A = 1[m], 2[N/m]
    fix B = 3[m], 2[N/m]
    fix C = 4[m], 0[N/m]
end
";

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

/// Die Meldungen beim Lesen von `skizze` und einer Formel.
fn meldungen(skizze: &str, formel: &str) -> String {
    let text = format!("{skizze}\nquantity y [N] \"y\"\nblock Y: y = {formel}\n");
    let g = Quelltext::lies(&text).modell();
    g.fehler
        .iter()
        .map(|f| format!("{}", f.ursache))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn werte_haben_die_einheit_der_y_achse() {
    nahe(werte(LAST, "N/m", "Last.top(0.5[m])").unwrap(), 1.0);
    nahe(werte(LAST, "N/m", "Last.top(2[m])").unwrap(), 2.0);
    nahe(werte(LAST, "N/m", "Last.bottom(3.5[m])").unwrap(), 1.0);
    nahe(werte(LAST, "m", "Last.max_x()").unwrap(), 4.0);
    nahe(werte(LAST, "N/m", "Last.max_y()").unwrap(), 2.0);
}

#[test]
fn flaeche_unter_der_kurve_ist_die_gesamtlast() {
    // 1/2*1*2 + 2*2 + 1/2*1*2 = 6 N.
    nahe(werte(LAST, "N", "Last.area()").unwrap(), 6.0);
    // Schwerpunkt der symmetrischen Last bei 2 m.
    nahe(werte(LAST, "m", "Last.centroid_x()").unwrap(), 2.0);
}

#[test]
fn flaeche_gleich_integral_des_verlaufs() {
    let skizze = format!(
        "{LAST}\ndomain x [m] 0..4 \"Ort\"\nquantity q(x) [N/m] \"Last\"\nblock Q: q = Last.top(x)\n"
    );
    nahe(werte(&skizze, "N", "integral(q, 0[m], 4[m])").unwrap(), 6.0);
}

#[test]
fn die_x_einheit_darf_eine_zeit_sein() {
    // Fahrprofil v(t): gleiche Zeilen, Zeit und Geschwindigkeit als Einheiten.
    let fahrt = LAST
        .replace("Last", "Fahrt")
        .replace("[m, N/m]", "[s, m/s]")
        .replace("[N/m]", "[m/s]")
        .replace("[m]", "[s]");
    nahe(werte(&fahrt, "m/s", "Fahrt.top(2[s])").unwrap(), 2.0);
    // Der Weg: Fläche unter der Kurve.
    nahe(werte(&fahrt, "m", "Fahrt.area()").unwrap(), 6.0);
}

#[test]
fn stelle_mit_falscher_einheit_wird_gemeldet() {
    let m = meldungen(LAST, "Last.top(2[s])");
    assert!(m.contains("[m]") && m.contains("top"), "{m}");
}

#[test]
fn mischende_bedingungen_und_funktionen_haben_meldungen() {
    let mit = |zeile: &str| LAST.replace("end\n", &format!("    {zeile}\nend\n"));
    let m = meldungen(&mit("distance O A = 1[m]"), "Last.area()");
    assert!(m.contains("distance_x"), "{m}");
    let m = meldungen(&mit("angle O A, A B = 10[deg]"), "Last.area()");
    assert!(m.contains("angle") && m.contains("beide Achsen"), "{m}");
    let m = meldungen(&mit("perpendicular O A, A B"), "Last.area()");
    assert!(m.contains("horizontal"), "{m}");
    let m = meldungen(&mit("equal O A, B C"), "Last.area()");
    assert!(m.contains("distance_x"), "{m}");
    // Bögen und Kreise.
    let m = meldungen(&mit("circle O A"), "Last.area()");
    assert!(m.contains("circle"), "{m}");
    // Funktionen, die beide Achsen mischen.
    let m = meldungen(LAST, "Last.perimeter()");
    assert!(m.contains("perimeter") && m.contains("beide Achsen"), "{m}");
    let m = meldungen(LAST, "Last.inertia_x()");
    assert!(m.contains("inertia_x"), "{m}");
    let m = meldungen(LAST, "Last.revolve_area(1[m])");
    assert!(m.contains("revolve_area"), "{m}");
}

#[test]
fn achsparallele_gleichheit_und_symmetrie_gehen() {
    let mit = |zeile: &str| LAST.replace("end\n", &format!("    {zeile}\nend\n"));
    // A B liegt waagerecht, O C ebenso: gleiche Achse.
    let m = meldungen(&mit("equal A B, O C"), "Last.area()");
    assert!(!m.contains("mischt"), "{m}");
}

#[test]
fn eine_einheit_bleibt_wie_sie_war() {
    let dreieck = "\
sketch Dreieck [m] \"Dreieck\"
    point O 0, 0
    point A 3, 0
    point B 0, 4
    line O A
    line A B
    line B O
    fix O = 0, 0
    fix A = 3, 0
    fix B = 0, 4
end
";
    let m = meldungen(dreieck, "Dreieck.perimeter()/1[m]*1[N]");
    assert!(m.is_empty(), "{m}");
}

#[test]
fn kopf_mit_falschen_einheiten() {
    for kopf in ["[m, ]", "[m, N/m, s]", "[m, quark]"] {
        let skizze = LAST.replace("[m, N/m]", kopf);
        let m = meldungen(&skizze, "1[N]");
        assert!(m.contains("Einheit") || m.contains("unit"), "{kopf}: {m}");
    }
}

#[test]
fn gesuchtes_mass_der_kurve_aus_einem_kennwert() {
    // Trapez mit Maßen: Rampe ra, Plateau p, Höhe q0. Gesamtlast F = q0 * (p + ra).
    let text = "\
sketch Last [m, N/m] \"Streckenlast\"
    point O 0, 0
    point A 1, 2
    point B 3, 2
    point C 4, 0
    line O A
    line A B
    line B C
    fix O = 0[m], 0[N/m]
    distance_x O A = ra
    distance_y O A = q0
    horizontal A B
    distance_x A B = p
    horizontal O C
    distance_x B C = ra
end

quantity ra [m] 0.. \"Länge der Rampe\"
quantity p [m] 0.. \"Länge des Plateaus\"
quantity q0 [N/m] 0.. \"Höhe der Last\"
quantity F [N] \"Gesamtlast\"
block Gesamt: F = Last.area()
";
    let m = lies_modell(text).unwrap();
    let frage = wirknetz_kern::Frage::aus_namen(&m, &["F", "ra", "q0"], &["p"]).unwrap();
    let g = Struktur::neu(&m).pruefe(&frage).unwrap();
    let mut b = wirknetz_kern::Belegung::neu();
    for (n, w) in [("F", 6.0), ("ra", 1.0), ("q0", 2.0)] {
        b.setze(m.groesse_id(n).unwrap(), w);
    }
    let l = Ort::neu(&g, &b).unwrap().loese().unwrap();
    nahe(l.wert(m.groesse_id("p").unwrap()).unwrap(), 2.0);
}

#[test]
fn formatieren_kennt_den_kopf() {
    let q = Quelltext::lies(&format!(
        "{LAST}\nquantity F [N] \"Last\"\nblock G: F = Last.area()\n"
    ));
    let neu = q.formatiert();
    assert!(neu.text.contains("sketch Last [m, N/m]"), "{}", neu.text);
    // Zweites Formatieren ändert nichts.
    let q2 = Quelltext::lies(&neu.text);
    assert_eq!(q2.formatiert().text, neu.text);
    let g = q2.modell();
    assert!(g.fehler.is_empty(), "{:?}", g.fehler);
}
