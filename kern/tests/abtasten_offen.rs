//! A3 Teil 1: `top` und `bottom` tasten offene Linienzüge ab (gezeichnete Verläufe).
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::{Ort, Struktur, lies_modell};

/// Ein Trapez als offener Zug: Rampe auf 2, Plateau von 1 bis 3, Rampe zurück bis 4.
const TRAPEZ: &str = "\
sketch Last [m] \"Verlauf\"
    point O 0, 0
    point A 1, 2
    point B 3, 2
    point C 4, 0
    line O A
    line A B
    line B C
    fix O = 0, 0
    fix A = 1, 2
    fix B = 3, 2
    fix C = 4, 0
end
";

/// Eine Treppe mit senkrechtem Sprung bei x = 2.
const TREPPE: &str = "\
sketch Last [m] \"Verlauf\"
    point O 0, 1
    point A 2, 1
    point B 2, 3
    point C 4, 3
    line O A
    line A B
    line B C
    fix O = 0, 1
    fix A = 2, 1
    fix B = 2, 3
    fix C = 4, 3
end
";

fn lesen(skizze: &str, formel: &str) -> Result<(wirknetz_kern::Modell, f64), String> {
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
    let y = l.wert(m.groesse_id("y").unwrap()).unwrap();
    drop(l);
    Ok((m, y))
}

fn werte(skizze: &str, formel: &str) -> Result<f64, String> {
    lesen(skizze, formel).map(|(_, y)| y)
}

fn nahe(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1e-12), "{a} {b}");
}

#[test]
fn trapez_an_zahlen() {
    nahe(werte(TRAPEZ, "top(Last, 0.5[m])").unwrap(), 1.0);
    nahe(werte(TRAPEZ, "top(Last, 2[m])").unwrap(), 2.0);
    nahe(werte(TRAPEZ, "top(Last, 3.5[m])").unwrap(), 1.0);
    // Mit einem einzigen Zug sind oben und unten gleich.
    nahe(werte(TRAPEZ, "bottom(Last, 3.5[m])").unwrap(), 1.0);
}

#[test]
fn senkrechtes_stueck_ist_ein_sprung() {
    nahe(werte(TREPPE, "top(Last, 1[m])").unwrap(), 1.0);
    nahe(werte(TREPPE, "top(Last, 3[m])").unwrap(), 3.0);
    // An der Stufe gilt der Wert rechts davon.
    nahe(werte(TREPPE, "top(Last, 2[m])").unwrap(), 3.0);
}

#[test]
fn ausserhalb_ist_ein_fehler_in_worten() {
    let f = werte(TRAPEZ, "top(Last, 5[m])").unwrap_err();
    assert!(f.contains("top") && f.contains("außerhalb"), "{f}");
}

#[test]
fn offener_zug_ist_kein_hinweis_mehr_wenn_er_abgegriffen_wird() {
    let ohne = "quantity y [m] \"y\"\nblock Y: y = 1[m]\n";
    let g = wirknetz_kern::quelltext::Quelltext::lies(&format!("{TRAPEZ}{ohne}")).modell();
    assert!(
        g.hinweise
            .iter()
            .any(|h| matches!(h.ursache, wirknetz_kern::Hinweisursache::KonturOffen { .. })),
        "{:?}",
        g.hinweise
    );
    let mit = "quantity y [m] \"y\"\nblock Y: y = top(Last, 2[m])\n";
    let g = wirknetz_kern::quelltext::Quelltext::lies(&format!("{TRAPEZ}{mit}")).modell();
    assert!(
        g.fehler.is_empty()
            && !g
                .hinweise
                .iter()
                .any(|h| matches!(h.ursache, wirknetz_kern::Hinweisursache::KonturOffen { .. })),
        "{:?} {:?}",
        g.fehler,
        g.hinweise
    );
}

#[test]
fn verlauf_ueber_laufgroesse() {
    // Fläche unter dem Trapez: 1/2*1*2 + 2*2 + 1/2*1*2 = 6.
    let skizze = format!(
        "{TRAPEZ}\ndomain x [m] 0..4 \"Ort\"\nquantity q(x) [m] \"Höhe\"\nblock Q: q = top(Last, x)\n"
    );
    nahe(
        werte(&skizze, "integral(q, 0[m], 4[m]) / 1[m]").unwrap(),
        6.0,
    );
}

#[test]
fn flaeche_unter_einem_offenen_zug_auch_mit_einer_einheit() {
    // Trapez [m]: 1/2*1*2 + 2*2 + 1/2*1*2 = 6 m².
    let text = format!(
        "{TRAPEZ}\nquantity y [m^2] \"A\"\nblock Y: y = area(Last)\nquantity c [m] \"c\"\nblock C: c = centroid_x(Last)\n\nquestion F\n    find y, c\nend\n"
    );
    let m = lies_modell(&text).unwrap();
    let f = m.fragen().iter().find(|f| f.name() == "F").unwrap();
    let s = f.stellung().unwrap();
    let g = Struktur::neu(&m).pruefe(s.frage()).unwrap();
    let l = Ort::neu(&g, s.belegung()).and_then(Ort::loese).unwrap();
    nahe(l.wert(m.groesse_id("y").unwrap()).unwrap(), 6.0);
    nahe(l.wert(m.groesse_id("c").unwrap()).unwrap(), 2.0);
}
