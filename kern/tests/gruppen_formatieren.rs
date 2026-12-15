//! G1 Teil 2: Formatieren von Blöcken mit mehreren Zeilen. Folgezeilen stehen vier
//! Leerzeichen tiefer als der Kopf, die Inhalte in einer Spalte hinter den Zeilennamen;
//! zweimal formatieren gibt denselben Text, und das Modell bleibt dasselbe.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::lies_modell;
use wirknetz_kern::quelltext::Quelltext;

const GROESSEN: &str = "quantity a  [1]\nquantity b  [1]\nquantity c  [1]\n";
const VORHER: &str = "quantity a [1]\nquantity b [1]\nquantity c [1]\n";

/// Formatiert, prüft Stabilität und gleiches Modell, gibt den neuen Text.
fn formatiert(vorher: &str) -> String {
    let text = format!("{VORHER}{vorher}");
    let neu = Quelltext::lies(&text).formatiert().text;
    assert_eq!(
        Quelltext::lies(&neu).formatiert().text,
        neu,
        "zweimal formatieren"
    );
    // Der Name einer Zeile ohne Namen ist ihr Inhalt, ohne Leerraum verglichen.
    let blocknamen = |t: &str| -> Vec<String> {
        lies_modell(t)
            .unwrap()
            .bloecke()
            .iter()
            .map(|(_, b)| b.name().split_whitespace().collect())
            .collect()
    };
    assert_eq!(blocknamen(&text), blocknamen(&neu), "dasselbe Modell");
    neu.strip_prefix(GROESSEN)
        .map_or_else(|| neu.clone(), str::to_owned)
}

#[test]
fn zeilen_mit_namen_stehen_in_einer_spalte() {
    let neu = formatiert(
        "block G:   # kopf\n  Erste:  a   =  2*b\n\n\tc = 3\n   # k\n      Zweite Zeile: a<=b\nblock H: a = b\n",
    );
    assert_eq!(
        neu,
        "block G:  # kopf\n    Erste:        a = 2*b\n\n                  c = 3\n    # k\n    Zweite Zeile: a <= b\nblock H: a = b\n"
    );
}

#[test]
fn zeilen_ohne_namen_beginnen_an_der_einrueckung() {
    let neu = formatiert("block G:\n  a  =  2*b\n        c=3\n");
    assert_eq!(neu, "block G:\n    a = 2*b\n    c = 3\n");
}

#[test]
fn gemischte_zeilen_stehen_hinter_den_namen() {
    let neu = formatiert("block G:\n  Kurz: a = 2*b\n  c = 3\n  Eine lange Zeile: a <= b\n");
    assert_eq!(
        neu,
        "block G:\n    Kurz:             a = 2*b\n                      c = 3\n    Eine lange Zeile: a <= b\n"
    );
}

#[test]
fn gruppe_im_baustein_steht_eine_stufe_tiefer() {
    let neu = formatiert(
        "component K\n  port a [1]\n  port b [1]\n  port c [1]\n  block G:\n   a = b\n   c = 3\nend\n",
    );
    assert_eq!(
        neu,
        "component K\n    port a  [1]\n    port b  [1]\n    port c  [1]\n    block G:\n        a = b\n        c = 3\nend\n"
    );
}

#[test]
fn kopf_mit_anhang_und_folgezeilen_bleibt_eine_gruppe() {
    let neu = formatiert("block G:   @ 420, 300\n  a = b\n  c = 3\n");
    assert!(
        neu.contains("block G:") && neu.contains("@ 420, 300"),
        "{neu}"
    );
    assert!(neu.contains("\n    a = b\n    c = 3\n"), "{neu}");
}
