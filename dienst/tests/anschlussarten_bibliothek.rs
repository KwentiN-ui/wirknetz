//! Anschlussarten in der Bibliothek: Die Ebene bietet `connector`s aus der
//! Standardbibliothek mit Gliedern und Beschreibung an; `AnschlussAnlegen` schreibt in einem
//! Baustein `port a: Flange` samt `import`, auf der obersten Ebene nicht.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{
    BausteinName, Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, EbenenAnfrage, Ebenenwahl,
    TextAnfrage,
};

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

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

const STD: &str = "@std/mechanik/translation.wn";
const MODELL: &str = "\
component Daempfer
    quantity d [N*s/mm] 0.. \"Dämpfung\"
end
";

fn ordner() -> Ordner {
    Ordner::neu(
        [(p("m.wn"), Quelle::Text(MODELL.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn anlegen(ord: &Ordner, ebene: Ebenenwahl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("m.wn"),
        ebene,
        stand: ord.stand(),
        befehl: Befehl::AnschlussAnlegen {
            art: "Flange".into(),
            name: String::new(),
            datei: Some(p(STD)),
        },
        nur_vorschau: false,
    })
    .unwrap()
}

fn baustein() -> Ebenenwahl {
    Ebenenwahl::Baustein(BausteinName::neu("Daempfer"))
}

#[test]
fn bibliothek_zeigt_anschlussarten() {
    let ord = ordner();
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("m.wn"),
            ebene: baustein(),
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let flange = bild
        .kopf
        .einsetzbar
        .iter()
        .find(|w| w.name.als_str() == "Flange")
        .unwrap();
    assert_eq!(flange.aus, Some(p(STD)));
    assert!(!flange.beschreibung.is_empty());
    let glieder = flange.anschlussart.as_ref().unwrap();
    let namen: Vec<(&str, bool)> = glieder.iter().map(|g| (g.name.as_str(), g.fluss)).collect();
    assert_eq!(namen, [("s", false), ("F", true)]);
    assert_eq!(glieder[1].einheit, "N");
    // Bausteine bleiben Bausteine.
    let spring = bild
        .kopf
        .einsetzbar
        .iter()
        .find(|w| w.name.als_str() == "Spring")
        .unwrap();
    assert!(!spring.ist_anschlussart());
}

#[test]
fn anschluss_mit_art_im_baustein() {
    let ord = ordner();
    let erg = anlegen(&ord, baustein());
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let erg = anlegen(&ord, baustein());
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = ord
        .bestand()
        .text(&TextAnfrage { datei: p("m.wn") })
        .unwrap()
        .text;
    assert!(
        t.starts_with("import \"@std/mechanik/translation.wn\": Flange\n"),
        "{t}"
    );
    assert_eq!(t.matches("import").count(), 1, "{t}");
    assert!(t.contains("port a: Flange"), "{t}");
    assert!(t.contains("port b: Flange"), "{t}");
}

#[test]
fn anschluss_mit_art_nicht_oben() {
    let ord = ordner();
    let erg = anlegen(&ord, Ebenenwahl::Oberste);
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
}
