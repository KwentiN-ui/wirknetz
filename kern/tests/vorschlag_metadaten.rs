//! M1 Teil 3: Vervollständigung von Schlüsseln und Werten im Metadaten-Block.

use std::collections::HashMap;

use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::vorschlag::Vorschlagsort;

fn vorschlag(zeile: &str) -> (Vorschlagsort, Vec<String>) {
    let text = format!("quantity F [N]\n{zeile}\n");
    let ort = Textort {
        zeile: 2,
        spalte: zeile.chars().count() + 1,
    };
    let dateien: HashMap<String, String> = HashMap::new();
    let v = Verzeichnis::neu("modell.wn", &text, &dateien).vorschlaege(ort, &dateien);
    let liste = v.liste.iter().map(|e| e.text.clone()).collect();
    (v.ort, liste)
}

#[test]
fn nach_der_klammer_kommen_die_schluessel() {
    let (ort, liste) = vorschlag("quantity G [N]  @ 10, 20  {");
    assert_eq!(ort, Vorschlagsort::MetadatenSchluessel);
    assert!(liste.iter().any(|t| t == "rotate"));
    assert!(liste.iter().any(|t| t == "mirror"));
}

#[test]
fn nach_dem_doppelpunkt_kommen_die_werte() {
    let (ort, liste) = vorschlag("quantity G [N]  {rotate: ");
    assert_eq!(ort, Vorschlagsort::MetadatenWerte);
    assert_eq!(liste, ["0", "90", "180", "270"]);
    let (_, liste) = vorschlag("quantity G [N]  {rotate: 90; mirror: ");
    assert_eq!(liste, ["yes", "no"]);
}

#[test]
fn in_einem_text_wird_nichts_vorgeschlagen() {
    let (ort, _) = vorschlag("quantity G [N]  {label: \"a");
    assert!(!matches!(
        ort,
        Vorschlagsort::MetadatenSchluessel | Vorschlagsort::MetadatenWerte
    ));
}
