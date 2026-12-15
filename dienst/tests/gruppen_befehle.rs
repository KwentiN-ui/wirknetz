//! Zeilen eines Blocks im Bild bearbeiten (G2 Teil B): „+ Zeile“ macht aus einem einzeiligen
//! Block die mehrzeilige Form, eine Zeile ändern ändert genau diese Zeile der Datei.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, Ebenenwahl};

#[derive(Clone, Default)]
struct Speicher(Arc<Mutex<BTreeMap<DateiPfad, String>>>);

impl Ablage for Speicher {
    fn schreibe(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(pfad.clone(), text.to_owned());
        Ok(())
    }
    fn lege_an(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.schreibe(pfad, text)
    }
}

const MODELL: &str = "quantity a [1] \"A\"\nquantity b [1] \"B\"\nquantity c [1] \"C\"\n\nblock Eins: b = 2*a\n\nblock Drei:\n    Erste: b = a\n    Zweite: c = b\n    c = 2*a\n";

fn ordner() -> Ordner {
    Ordner::neu(
        [(
            DateiPfad::neu("m.wn").unwrap(),
            Quelle::Text(MODELL.to_owned()),
        )],
        Box::new(Speicher::default()),
    )
}

fn fuehre(ord: &Ordner, b: Befehl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: DateiPfad::neu("m.wn").unwrap(),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: b,
        nur_vorschau: false,
    })
    .unwrap()
}

fn text(ord: &Ordner) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage {
            datei: DateiPfad::neu("m.wn").unwrap(),
        })
        .unwrap()
        .text
}

#[test]
fn zeile_an_einzeiligem_block_schreibt_die_mehrzeilige_form() {
    let ord = ordner();
    let r = fuehre(
        &ord,
        Befehl::ZeileEinfuegen {
            block: "Eins".into(),
            an: 1,
            name: Some("Zweite".into()),
            inhalt: "c = b".into(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let t = text(&ord);
    assert!(
        t.contains("block Eins:\n    b = 2*a\n    Zweite: c = b\n"),
        "{t}"
    );
}

#[test]
fn zeile_aendern_veraendert_genau_diese_zeile() {
    let ord = ordner();
    let vorher = text(&ord);
    let r = fuehre(
        &ord,
        Befehl::ZeileAendern {
            block: "Drei".into(),
            nummer: 1,
            name: Some("Zweite".into()),
            inhalt: "c = 3*b".into(),
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let nachher = text(&ord);
    let unterschied: Vec<_> = vorher
        .lines()
        .zip(nachher.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(unterschied.len(), 1, "{nachher}");
    assert_eq!(vorher.lines().count(), nachher.lines().count());
    assert!(nachher.contains("    Zweite: c = 3*b"));
}

#[test]
fn zeile_verschieben_und_entfernen() {
    let ord = ordner();
    fuehre(
        &ord,
        Befehl::ZeileVerschieben {
            block: "Drei".into(),
            von: 2,
            nach: 0,
        },
    );
    assert!(text(&ord).contains("block Drei:\n    c = 2*a\n    Erste: b = a\n"));
    fuehre(
        &ord,
        Befehl::ZeileEntfernen {
            block: "Drei".into(),
            nummer: 0,
        },
    );
    assert!(!text(&ord).contains("c = 2*a"));
}

fn aenderungen(r: Befehlsergebnis) -> Vec<protokoll::Aenderung> {
    match r {
        Befehlsergebnis::Gespeichert { aenderungen, .. } => aenderungen,
        anders => panic!("nicht gespeichert: {anders:?}"),
    }
}

#[test]
fn zusammenfassen_aufteilen_und_rueckgaengig_stellen_den_text_zeichengenau_her() {
    let ord = ordner();
    let start = text(&ord);
    let r = fuehre(
        &ord,
        Befehl::BloeckeZusammenfassen {
            bloecke: vec!["Eins".into(), "Drei".into()],
            name: "Alle".into(),
        },
    );
    let a = aenderungen(r);
    let zusammen = text(&ord);
    assert!(zusammen.contains("block Alle:\n"), "{zusammen}");
    assert!(!zusammen.contains("block Eins:"), "{zusammen}");
    // Rückgängig: genau der Text von vorher.
    let r = fuehre(&ord, Befehl::Zuruecksetzen(a));
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    assert_eq!(text(&ord), start);
    // Aufteilen und wieder zurück.
    let r = fuehre(
        &ord,
        Befehl::GruppeAufteilen {
            block: "Drei".into(),
        },
    );
    let a = aenderungen(r);
    assert!(!text(&ord).contains("block Drei:"));
    fuehre(&ord, Befehl::Zuruecksetzen(a));
    assert_eq!(text(&ord), start);
}

#[test]
fn zeile_herausloesen_macht_einen_eigenen_block() {
    let ord = ordner();
    let r = fuehre(
        &ord,
        Befehl::ZeileHerausloesen {
            block: "Drei".into(),
            nummer: 0,
        },
    );
    let a = aenderungen(r);
    let t = text(&ord);
    assert!(t.contains("block Erste: b = a"), "{t}");
    fuehre(&ord, Befehl::Zuruecksetzen(a));
    assert!(text(&ord).contains("block Drei:\n    Erste: b = a\n"));
}
