//! R6: Die Linien einer Variantentabelle im Ebenenbild enden an der Zeile ihrer Spalte, nicht
//! irgendwo am Rand des Knotens.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    DateiPfad, EbenenAnfrage, Ebenenelement, Ebeneninhalt, Ebenenknoten, Ebenenlage, Ebenenwahl,
    ModellName, Verbindungsart, spaltenzeile_dy,
};

/// Eine Tabelle mit drei Spalten, jede von einem eigenen Block verwendet.
fn modell(kopf: &str) -> String {
    format!(
        "quantity x [m]\nquantity y [m]\nquantity z [m]\n\n\
         variants T: p [m], q [m], r [m]{kopf}\n\
         \x20   A: 1, 2, 3\n\
         \x20   B: 4, 5, 6\n\n\
         block Bx: x = 2*p\nblock By: y = 3*q\nblock Bz: z = 4*r\n"
    )
}

fn lage(text: &str) -> Ebenenlage {
    let b = Bestand::aus_quellen([(ModellName::neu("m"), Quelle::Text(text.into()))]);
    let bild = b
        .ebene(&EbenenAnfrage {
            datei: DateiPfad::neu("m.wn").unwrap(),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    match bild.inhalt {
        Ebeneninhalt::Lage(l) => l,
        anders => panic!("keine Lage: {anders:?}"),
    }
}

fn tabelle(l: &Ebenenlage) -> (usize, &Ebenenknoten) {
    l.knoten
        .iter()
        .enumerate()
        .find(|(_, k)| matches!(&k.element, Ebenenelement::Auswahl(a) if a.katalog.is_some()))
        .unwrap()
}

/// Für jeden der drei Blöcke: der Anfang seiner Linie an der Tabelle (Höhe über deren
/// Oberkante).
fn anfangshoehen(l: &Ebenenlage) -> Vec<f64> {
    let (nr, t) = tabelle(l);
    let mut hoehen = Vec::new();
    for block in ["Bx", "By", "Bz"] {
        let v = l
            .verbindungen
            .iter()
            .find(|v| {
                v.art == Verbindungsart::Port
                    && (v.a.stelle() == nr || v.b.stelle() == nr)
                    && [v.a, v.b].iter().any(|n| {
                        matches!(&l.knoten(*n).unwrap().element,
                            Ebenenelement::Block(b) if b.name.name().als_str() == block)
                    })
            })
            .unwrap_or_else(|| panic!("keine Linie zu {block}"));
        let p = if v.a.stelle() == nr {
            v.weg.first()
        } else {
            v.weg.last()
        }
        .unwrap();
        // Die Linie beginnt am linken oder rechten Rand der Tabelle.
        assert!(
            (p.x - t.kasten.x).abs() < 1e-6 || (p.x - t.kasten.x - t.kasten.breite).abs() < 1e-6,
            "{block}: x = {} nicht am Rand von {:?}",
            p.x,
            t.kasten
        );
        hoehen.push(p.y - t.kasten.y);
    }
    hoehen
}

#[test]
fn linien_beginnen_an_der_zeile_ihrer_spalte() {
    let l = lage(&modell(""));
    let h = anfangshoehen(&l);
    for (c, y) in h.iter().enumerate() {
        assert!(
            (y - spaltenzeile_dy(c)).abs() < 1e-6,
            "Spalte {c}: Linie beginnt auf {y}, Zeile liegt auf {}",
            spaltenzeile_dy(c)
        );
    }
    assert!(h[0] < h[1] && h[1] < h[2], "{h:?}");
}

#[test]
fn gedreht_stimmen_die_anfaenge_weiter() {
    for kopf in [" {rotate: 90}", " {rotate: 90; mirror: yes}"] {
        let l = lage(&modell(kopf));
        let h = anfangshoehen(&l);
        for (c, y) in h.iter().enumerate() {
            assert!(
                (y - spaltenzeile_dy(c)).abs() < 1e-6,
                "{kopf}: Spalte {c}: {y}"
            );
        }
    }
}

#[test]
fn eingaben_von_formelzellen_kommen_je_spalte_an_ihrer_zeile_an() {
    let text = "quantity u [m]\nquantity v [m]\nquantity x [m]\n\n\
        variants T: p [m], q [m]\n    A: u, 2\n    B: v, 3\n\n\
        block Bx: x = p + q\n";
    let l = lage(text);
    let (nr, t) = tabelle(&l);
    // Zwei Eingaben (u, v) für Spalte 0: beide enden an der Zeile von p.
    let von_groessen: Vec<f64> = l
        .verbindungen
        .iter()
        .filter(|v| v.a.stelle() == nr && v.art == Verbindungsart::Port)
        .map(|v| v.weg.first().unwrap().y - t.kasten.y)
        .collect();
    assert!(!von_groessen.is_empty(), "keine Eingaben");
    for y in von_groessen {
        assert!((y - spaltenzeile_dy(0)).abs() < 1e-6, "{y}");
    }
}
