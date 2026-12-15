//! M1 Teil 3: Platz und Metadaten am Quelltext schreiben: setzen, entfernen, Ebene leeren,
//! mehrere Plätze in einem Zug, und was beim Umbenennen, Entfernen, Zusammenfassen und
//! Auflösen mit dem Anhang geschieht.

use wirknetz_kern::bild::Bildart;
use wirknetz_kern::metadaten::Platz as Ort;
use wirknetz_kern::quelltext::{Elementart, Quelltext, Umbaunamen, Umbenennung};

const TEXT: &str = "quantity a [N] 0.. \"a\"\nquantity bb [N] 0.. \"b\"  # Notiz\nquantity c [N] 0.. \"c\"\n\nblock B1: bb = 2*a\nblock B2: c = 3*bb\n";

fn ort(x: i64, y: i64) -> Ort {
    Ort { x, y }
}

fn zeilen(text: &str) -> Vec<&str> {
    text.lines().collect()
}

#[test]
fn platz_setzen_aendert_genau_eine_zeile() {
    let mut q = Quelltext::lies(TEXT);
    let platz = q.finde(Elementart::Groesse, "bb", None).unwrap();
    q.setze_bildplatz(platz, ort(40, 480)).unwrap();
    let neu = q.schreibe();
    let (alt, neu) = (zeilen(TEXT), zeilen(&neu));
    assert_eq!(alt.len(), neu.len());
    for (i, (a, n)) in alt.iter().zip(&neu).enumerate() {
        if i == 1 {
            assert_eq!(*n, "quantity bb [N] 0.. \"b\"  @ 40, 480  # Notiz");
        } else {
            assert_eq!(a, n, "Zeile {} geändert", i + 1);
        }
    }
}

#[test]
fn setzen_und_entfernen_gibt_den_ausgangstext_zurueck() {
    for element in ["a", "bb", "c"] {
        let mut q = Quelltext::lies(TEXT);
        let platz = q.finde(Elementart::Groesse, element, None).unwrap();
        q.setze_bildplatz(platz, ort(10, -20)).unwrap();
        assert_ne!(q.schreibe(), TEXT);
        q.entferne_bildplatz(platz).unwrap();
        assert_eq!(q.schreibe(), TEXT, "{element}");
    }
    let mut q = Quelltext::lies(TEXT);
    let platz = q.finde(Elementart::Block, "B1", None).unwrap();
    q.setze_schluessel(platz, "rotate", "90").unwrap();
    assert!(q.schreibe().contains("block B1: bb = 2*a  {rotate: 90}"));
    q.entferne_schluessel(platz, "rotate").unwrap();
    assert_eq!(q.schreibe(), TEXT);
}

#[test]
fn schluessel_setzen_ersetzt_und_ergaenzt() {
    let mut q = Quelltext::lies(TEXT);
    let platz = q.finde(Elementart::Block, "B1", None).unwrap();
    q.setze_bildplatz(platz, ort(10, 20)).unwrap();
    q.setze_schluessel(platz, "rotate", "90").unwrap();
    q.setze_schluessel(platz, "mirror", "yes").unwrap();
    q.setze_schluessel(platz, "rotate", "180").unwrap();
    assert!(
        q.schreibe()
            .contains("block B1: bb = 2*a  @ 10, 20 {rotate: 180; mirror: yes}")
    );
    // Ein kaputter Wert ist keine Änderung.
    assert!(q.setze_schluessel(platz, "rotate", "9 0 }").is_err());
}

#[test]
fn ebene_leeren_entfernt_plaetze_und_drehungen_aber_nicht_den_rest() {
    let text = "quantity a [N] 0.. \"a\"  @ 10, 20 {rotate: 90; label: x}\nblock B1: a = a  @ 30, 40 {mirror: yes}\n";
    let mut q = Quelltext::lies(text);
    q.entferne_bildplaetze(None).unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity a [N] 0.. \"a\"  {label: x}\nblock B1: a = a\n"
    );
}

#[test]
fn mehrere_plaetze_in_einem_zug_oder_gar_nicht() {
    let mut q = Quelltext::lies(TEXT);
    let a = q.finde(Elementart::Groesse, "a", None).unwrap();
    let c = q.finde(Elementart::Groesse, "c", None).unwrap();
    q.setze_bildplaetze(&[(a, ort(10, 10)), (c, ort(20, 20))])
        .unwrap();
    let neu = q.schreibe();
    assert!(
        neu.contains("\"a\"  @ 10, 10") && neu.contains("\"c\"  @ 20, 20"),
        "{neu}"
    );
    // Ein Punkt ist kein Knoten im Bild: Der Zug scheitert, nichts ändert sich.
    let mut q = Quelltext::lies(&format!("{TEXT}point P1: a = 3[N]\n"));
    let vorher = q.schreibe();
    let b1 = q.finde(Elementart::Block, "B1", None).unwrap();
    let punkt = q.finde(Elementart::Punkt, "P1", None).unwrap();
    assert!(
        q.setze_bildplaetze(&[(b1, ort(0, 0)), (punkt, ort(0, 0))])
            .is_err()
    );
    assert_eq!(q.schreibe(), vorher);
}

#[test]
fn unlesbarer_anhang_wird_nicht_angefasst() {
    let text = "quantity a [N] 0.. \"a\"  @ 10, 20 {rotate: 90; rotate: 180}\n";
    let mut q = Quelltext::lies(text);
    let platz = q.finde(Elementart::Groesse, "a", None).unwrap();
    assert!(q.setze_bildplatz(platz, ort(0, 0)).is_err());
    assert_eq!(q.schreibe(), text);
}

#[test]
fn kommentare_im_block_bleiben_beim_aendern() {
    let text = "quantity a [N] 0.. \"a\"  @ 10, 20 {\n    rotate: 90  # dreht\n    label: x\n}\n";
    let mut q = Quelltext::lies(text);
    let platz = q.finde(Elementart::Groesse, "a", None).unwrap();
    q.setze_bildplatz(platz, ort(30, 40)).unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity a [N] 0.. \"a\"  @ 30, 40 {\n    rotate: 90  # dreht\n    label: x\n}\n"
    );
}

#[test]
fn umbenennen_nimmt_den_anhang_mit_und_laesst_ihn_unberuehrt() {
    let text = "quantity a [N] 0.. \"a\"  @ 10, 20 {label: bb}\nquantity bb [N] 0.. \"b\"  @ 30, 20 {label: bb}\nblock B1: bb = 2*a  @ 100, 200 {label: bb}\n";
    let mut q = Quelltext::lies(text);
    q.benenne_um(Umbenennung::Groesse(None), "bb", "b2")
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "quantity a [N] 0.. \"a\"  @ 10, 20 {label: bb}\nquantity b2 [N] 0.. \"b\"  @ 30, 20 {label: bb}\nblock B1: b2 = 2*a  @ 100, 200 {label: bb}\n"
    );
}

#[test]
fn entfernen_nimmt_den_anhang_mit() {
    let text = "quantity a [N] 0.. \"a\"  @ 10, 20 {\n    label: x\n}\nquantity c [N] 0.. \"c\"  @ 30, 40\n";
    let mut q = Quelltext::lies(text);
    let platz = q.finde(Elementart::Groesse, "a", None).unwrap();
    q.entferne(platz).unwrap();
    assert_eq!(q.schreibe(), "quantity c [N] 0.. \"c\"  @ 30, 40\n");
}

#[test]
fn zusammenfassen_behaelt_plaetze_und_setzt_das_teil_in_die_mitte() {
    let text = "quantity a [N] 0.. \"a\"\nquantity b [N] 0.. \"b\"\nquantity c [N] 0.. \"c\"\nblock B1: b = 2*a  @ 100, 200\nblock B2: c = 3*b  @ 140, 220 {rotate: 90}\n";
    let q = Quelltext::lies(text);
    let menge = [(Bildart::Block, "B1"), (Bildart::Block, "B2")];
    let e = q
        .fasse_zusammen(None, &menge, Umbaunamen::default())
        .unwrap();
    let neu = e.quelltext.schreibe();
    // Die Elemente behalten ihren Platz im Innenbild.
    assert!(neu.contains("    block B1: b = 2*a  @ 100, 200\n"), "{neu}");
    assert!(
        neu.contains("    block B2: c = 3*b  @ 140, 220 {rotate: 90}\n"),
        "{neu}"
    );
    // Das Teil bekommt die Mitte der Auswahl.
    assert!(
        neu.contains("part gruppe: Gruppe (a = a, b = b, c = c)  @ 120, 210\n"),
        "{neu}"
    );
    // Ohne Platz bei einem der Elemente: kein Platz am Teil.
    let ohne = Quelltext::lies(&text.replace("  @ 100, 200", ""));
    let e = ohne
        .fasse_zusammen(None, &menge, Umbaunamen::default())
        .unwrap();
    assert!(
        !e.quelltext
            .schreibe()
            .contains("part gruppe: Gruppe (a = a, b = b, c = c)  @")
    );
}

#[test]
fn aufloesen_behaelt_den_anhang_der_elemente() {
    let text = "quantity a [N] 0.. \"a\"\nquantity b [N] 0.. \"b\"\nquantity c [N] 0.. \"c\"\nblock B1: b = 2*a  @ 100, 200\nblock B2: c = 3*b  @ 140, 220 {rotate: 90}\n";
    let q = Quelltext::lies(text);
    let menge = [(Bildart::Block, "B1"), (Bildart::Block, "B2")];
    let e = q
        .fasse_zusammen(None, &menge, Umbaunamen::default())
        .unwrap();
    let zurueck = e
        .quelltext
        .loese_auf(None, "gruppe")
        .unwrap()
        .quelltext
        .schreibe();
    assert!(
        zurueck.contains("block B1: b = 2*a  @ 100, 200"),
        "{zurueck}"
    );
    assert!(
        zurueck.contains("block B2: c = 3*b  @ 140, 220 {rotate: 90}"),
        "{zurueck}"
    );
    assert!(!zurueck.contains("part gruppe"), "{zurueck}");
}

#[test]
fn anhangsstellen_geben_beginn_und_ende_je_zeile() {
    use wirknetz_kern::lies_modell_alles;
    let text = "quantity F [N]  @ 10, 20  {rotate: 90}\nquantity G [N]  {\n  mirror: yes\n}\nquantity H [N]\n";
    let metadaten = lies_modell_alles(text).metadaten;
    let stellen = metadaten.anhangsstellen(text);
    assert_eq!(stellen.len(), 2);
    assert_eq!(
        (stellen[0].zeile, stellen[0].spalte, stellen[0].bis_zeile),
        (1, 17, 1)
    );
    assert_eq!(
        (stellen[1].zeile, stellen[1].spalte, stellen[1].bis_zeile),
        (2, 17, 4)
    );
}
