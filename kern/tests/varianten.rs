//! V1 Teil 1: Variantentabellen (`variants`). Einheit im Kopf, eigene Einheit einer Zelle,
//! Schreiben und Lesen geben dasselbe, und eine Zelle mit falscher Einheit ist ein
//! Lesefehler.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::many_single_char_names,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Element;
use wirknetz_kern::{Inhalt, LeseUrsache, Modell, lies_modell};

const TABELLE: &str = "\
quantity Re [Pa] \"Streckgrenze\"
quantity p [1] \"Preis\"
variants Werkstoff: Re [MPa], p
    S235: 235,         1.0
    S355: 0.355[GPa],  1.15
point P: Werkstoff = S355
";

/// Die Werte der Spalte `groesse` (in der Einheit der Größe).
fn spalte(m: &Modell, groesse: &str) -> Vec<f64> {
    let g = m.groesse_id(groesse).unwrap();
    let katalog = &m.kataloge()[0];
    let (_, block) = katalog
        .spalten()
        .iter()
        .copied()
        .find(|(s, _)| *s == g)
        .unwrap();
    let Inhalt::Katalogspalte { werte, .. } = m.block(block).unwrap().inhalt() else {
        panic!("keine Spalte");
    };
    werte.to_vec()
}

fn nah(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs(), "{a} != {b}");
}

#[test]
fn einheit_im_kopf_und_in_der_zelle() {
    let m = lies_modell(TABELLE).unwrap();
    let re = spalte(&m, "Re");
    nah(re[0], 235e6);
    nah(re[1], 355e6);
    let p = spalte(&m, "p");
    nah(p[1], 1.15);
    let w = m.auswahl_id("Werkstoff").unwrap();
    assert_eq!(m.auswahl(w).unwrap().zeilen(), ["S235", "S355"]);
    // Das Modell schreibt die Spalte in der Einheit des Kopfs.
    let text = m.schreibe(Element::Auswahl(w)).unwrap();
    assert_eq!(
        text,
        "variants Werkstoff: Re [MPa], p\n  S235: 235, 1\n  S355: 355, 1.15"
    );
    // Und liest es wieder so.
    let neu = TABELLE.replace(
        "variants Werkstoff: Re [MPa], p\n    S235: 235,         1.0\n    S355: 0.355[GPa],  1.15",
        &text,
    );
    let wieder = lies_modell(&neu).unwrap();
    assert_eq!(spalte(&wieder, "Re"), re);
}

#[test]
fn tabelle_ohne_spalten_schreibt_ihre_zeilen() {
    let text = "variants Lager\n    fest\n    \"6204\"\n";
    let m = lies_modell(text).unwrap();
    let w = m.auswahl_id("Lager").unwrap();
    assert_eq!(m.auswahl(w).unwrap().zeilen(), ["fest", "6204"]);
    assert_eq!(
        m.schreibe(Element::Auswahl(w)).unwrap(),
        "variants Lager\n  fest\n  \"6204\""
    );
    let q = Quelltext::lies(text);
    assert_eq!(q.schreibe(), text);
    assert_eq!(q.formatiert().text, text);
}

#[test]
fn formatierer_richtet_zellen_mit_einheit_aus() {
    let text = "quantity Re [Pa]\nquantity p [1]\nvariants   W:Re[MPa] ,p\n  S235 :235,1\n  S355:355 , 1.15\n";
    let formatiert = Quelltext::lies(text).formatiert().text;
    assert!(
        formatiert.contains("variants W: Re [MPa], p\n    S235: 235, 1\n    S355: 355, 1.15\n"),
        "{formatiert}"
    );
    lies_modell(&formatiert).unwrap();
}

#[test]
fn falsche_einheit_einer_zelle_ist_ein_lesefehler() {
    let text = TABELLE.replace("0.355[GPa]", "0.355[s]");
    let fehler = lies_modell(&text).unwrap_err();
    assert!(
        matches!(&fehler.ursache, LeseUrsache::Wert { groesse, .. } if groesse == "Re"),
        "{fehler:?}"
    );
    assert_eq!(fehler.stelle.zeile, 5);
    // Eine Einheit im Kopf, die nicht zur Größe passt, ebenso.
    let text = TABELLE.replace("Re [MPa]", "Re [m]");
    let fehler = lies_modell(&text).unwrap_err();
    assert_eq!(fehler.stelle.zeile, 3, "{fehler:?}");
}

#[test]
fn known_waehlt_die_zeile_in_der_frage() {
    let text = format!(
        "{TABELLE}quantity s [Pa]\nblock B: s = Re\n\nquestion F\n    known Werkstoff = S235\n    find  s\nend\n"
    );
    let gelesen = wirknetz_kern::lies_modell_alles(&text);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    // Eine Tabelle unter `known`, die es nicht gibt, meldet die Frage, nicht "keine Zahl".
    let text = text.replace("known Werkstoff = S235", "known Stahl = S235");
    let gelesen = wirknetz_kern::lies_modell_alles(&text);
    assert!(
        !format!("{:?}", gelesen.fehler).contains("KeineZahl"),
        "{:?}",
        gelesen.fehler
    );
}

const FORMELN: &str = "\
quantity b [mm] 0..
quantity h [mm] 0..
quantity A [mm^2] 0..
quantity k [1]
variants Form: A [cm^2], k
    Rechteck: b*h,  1
    Quadrat:  b^2,  2
    Fest:     5,    3
point P: Form = Rechteck, b = 10[mm], h = 20[mm]
";

/// Eine Spalte mit Formeln wird ein Fallblock der Tabelle, eine Spalte nur aus Zahlen
/// bleibt eine Spalte von Zahlen; beide gehören zur Tabelle und schreiben sich in ihr.
#[test]
fn formeln_in_zellen() {
    let m = lies_modell(FORMELN).unwrap();
    let katalog = &m.kataloge()[0];
    let [(a, block_a), (k, block_k)] = katalog.spalten() else {
        panic!("zwei Spalten");
    };
    assert_eq!(
        (*a, *k),
        (m.groesse_id("A").unwrap(), m.groesse_id("k").unwrap())
    );
    let Inhalt::Faelle(faelle) = m.block(*block_a).unwrap().inhalt() else {
        panic!("Formeln als Fälle");
    };
    assert_eq!(faelle.faelle().len(), 3);
    assert_eq!(faelle.faelle()[1].name(), "if Form is Quadrat");
    assert!(matches!(
        m.block(*block_k).unwrap().inhalt(),
        Inhalt::Katalogspalte { .. }
    ));
    assert_eq!(m.katalog_von(*block_a), Some(katalog));
    // Der Fallblock steht nicht für sich, sondern in der Tabelle; die Zahl der Zelle
    // `Fest` steht wieder in der Einheit des Kopfs.
    assert_eq!(m.schreibe(Element::Block(*block_a)), None);
    let w = m.auswahl_id("Form").unwrap();
    assert_eq!(
        m.schreibe(Element::Auswahl(w)).unwrap(),
        "variants Form: A [cm^2], k\n  Rechteck: b*h, 1\n  Quadrat: b^2, 2\n  Fest: 5, 3"
    );
    let q = Quelltext::lies(FORMELN);
    assert_eq!(q.schreibe(), FORMELN);
    assert!(
        q.formatiert()
            .text
            .contains("    Rechteck: b*h, 1\n    Quadrat:  b^2, 2\n    Fest:     5,   3\n"),
        "{}",
        q.formatiert().text
    );
}

/// Eine Formel, die sich nicht lesen lässt, ist ein Fehler an ihrer Zelle.
#[test]
fn unlesbare_formel_trifft_ihre_zelle() {
    let text = FORMELN.replace("b^2,", "b*q,");
    let fehler = lies_modell(&text).unwrap_err();
    assert_eq!(fehler.stelle.zeile, 7, "{fehler:?}");
    assert!(
        matches!(&fehler.ursache, LeseUrsache::Formel { .. }),
        "{fehler:?}"
    );
    // Eine Formel mit falscher Einheit meldet der Fallblock der Spalte.
    let text = FORMELN.replace("b^2,", "b,");
    assert!(lies_modell(&text).is_err());
}

/// `known Name = Zeile` mit einem Namen, der weder Größe noch Tabelle ist, lässt beides
/// offen.
#[test]
fn known_mit_unbekanntem_namen() {
    let text = format!(
        "{TABELLE}quantity s [Pa]\nblock B: s = Re\n\nquestion F\n    known Wekstoff = S235\n    find  s\nend\n"
    );
    let gelesen = wirknetz_kern::lies_modell_alles(&text);
    let m = gelesen.modell.unwrap();
    let hinweise = format!("{:?}", m.frage("F").unwrap().hindernisse());
    assert!(hinweise.contains("UnbekannterName"), "{hinweise}");
}
