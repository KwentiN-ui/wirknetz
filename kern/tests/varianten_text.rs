//! Variantentabellen als Text (für den Reiter „Varianten“): lesen, Einheit im Kopf setzen,
//! Zeilen verschieben.

use wirknetz_kern::quelltext::{Quelltext, Zeilenort};

const TEXT: &str = "\n\n\nvariants Werkstoff: E [GPa] 0.., Re [MPa] 0..\n    S235:    210, 235  # Baustahl\n    S355:    210, 355\n    \"6204\":  70, 2*120\n";

#[test]
fn liest_kopf_zeilen_und_zellen_wie_sie_dastehen() {
    let q = Quelltext::lies(TEXT);
    let t = q.variantentexte(None).expect("Ebene");
    assert_eq!(t.len(), 1);
    let w = &t[0];
    assert!(w.lesbar);
    assert_eq!(w.name, "Werkstoff");
    assert_eq!(w.zeile, 4);
    assert_eq!(w.spalten[0].name, "E");
    assert_eq!(w.spalten[0].einheit.as_deref(), Some("GPa"));
    assert_eq!(w.zeilen[2].name, "6204");
    assert_eq!(w.zeilen[2].zellen[1].text, "2*120");
    let s = w.zeilen[1].zellen[1].stelle;
    assert_eq!((s.zeile, s.spalte, s.laenge), (6, 19, 3));
}

#[test]
fn setzt_und_nimmt_die_einheit_im_kopf() {
    let mut q = Quelltext::lies(TEXT);
    q.setze_spalteneinheit(None, "Werkstoff", "Re", Some("Pa"))
        .expect("setzen");
    assert!(
        q.schreibe()
            .contains("variants Werkstoff: E [GPa] 0.., Re [Pa] 0..\n")
    );
    // Der Kopf erklärt die Größe; ohne Einheit wäre der Eintrag keine mehr.
    assert!(
        q.setze_spalteneinheit(None, "Werkstoff", "E", None)
            .is_err()
    );
}

#[test]
fn verschiebt_zeilen_mit_ihrem_kommentar() {
    let mut q = Quelltext::lies(TEXT);
    q.verschiebe_katalogzeile(None, "Werkstoff", "S235", Zeilenort::AmEnde)
        .expect("ans Ende");
    let namen: Vec<String> = q.variantentexte(None).expect("Ebene")[0]
        .zeilen
        .iter()
        .map(|z| z.name.clone())
        .collect();
    assert_eq!(namen, ["S355", "6204", "S235"]);
    assert!(
        q.schreibe()
            .ends_with("    S235:    210, 235  # Baustahl\n")
    );
    q.verschiebe_katalogzeile(None, "Werkstoff", "\"6204\"", Zeilenort::Nach("S235"))
        .expect("nach hinten");
    q.verschiebe_katalogzeile(None, "Werkstoff", "S235", Zeilenort::Nach("S355"))
        .expect("nach vorn");
    let namen: Vec<String> = q.variantentexte(None).expect("Ebene")[0]
        .zeilen
        .iter()
        .map(|z| z.name.clone())
        .collect();
    assert_eq!(namen, ["S355", "S235", "6204"]);
    assert!(q.modell().fehler.is_empty(), "{:?}", q.modell().fehler);
}
