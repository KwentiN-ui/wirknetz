//! Anschlüsse mit Art im Bild einer Ebene (S2 Teil C): ein Platz je Anschluss mit Art,
//! eine Linie je Übergabe, offene Anschlüsse erkennbar.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    BausteinName, DateiPfad, EbenenAnfrage, Ebenenelement, Ebeneninhalt, Ebenenlage, Ebenenwahl,
    Teilanschluss, Verbindungsart,
};

const NETZ: &str = "\
connector Flange
    quantity s [m] -10..10 \"Weg\"
    flow     F [N]          \"Kraft in den Baustein\"
end

component Fixed
    port a: Flange
    quantity s0 [m] -10..10 \"Lage\"
    block Position: a.s = s0
end

component Spring
    port a: Flange \"linkes Ende\"
    port b: Flange \"rechtes Ende\"
    quantity c [N/m] 0.. \"Federsteifigkeit\"
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end

component Pair
    port a: Flange
    port b: Flange
    part f1: Spring (a = a)
    part f2: Spring (a = f1.b, b = b)
end

part fix:  Fixed
part f1:   Spring (a = fix.a)
part f2:   Spring (a = f1.b)
part f3:   Spring (a = f1.b)
part paar: Pair   (a = f2.b)
";

fn lage(wahl: Ebenenwahl) -> Ebenenlage {
    let pfad = DateiPfad::neu("netz.wn").unwrap();
    let b = Bestand::aus_dateien([(pfad.clone(), Quelle::Text(NETZ.into()))]);
    let bild = b
        .ebene(&EbenenAnfrage {
            datei: pfad,
            ebene: wahl,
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

fn plaetze<'l>(l: &'l Ebenenlage, teil: &str) -> (usize, &'l [Teilanschluss]) {
    l.knoten
        .iter()
        .enumerate()
        .find_map(|(i, k)| match &k.element {
            Ebenenelement::Teil {
                name, anschluesse, ..
            } if name.als_str() == teil => Some((i, anschluesse.as_slice())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Teil {teil} fehlt"))
}

#[test]
fn ein_platz_und_eine_linie_je_anschluss_mit_art() {
    let l = lage(Ebenenwahl::Oberste);
    let (f2, an_f2) = plaetze(&l, "f2");
    let namen: Vec<&str> = an_f2.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(namen, ["a", "b"]);
    let a = &an_f2[0];
    let art = a.art.as_ref().unwrap();
    assert_eq!(
        (
            art.name.as_str(),
            art.fluss,
            art.offen,
            art.glieder.as_slice()
        ),
        (
            "Flange",
            true,
            false,
            ["s".to_owned(), "F".to_owned()].as_slice()
        )
    );
    assert_eq!(a.aussen.as_ref().unwrap().als_str(), "f1.b");
    assert_eq!(a.beschreibung, "linkes Ende");
    // f3.b hängt an nichts: offen.
    let (_, an_f3) = plaetze(&l, "f3");
    assert!(an_f3[1].art.as_ref().unwrap().offen);
    // Eine Linie f2 → f1 für den Anschluss a, keine je Glied.
    let (f1, _) = plaetze(&l, "f1");
    let zu_f1: Vec<&Verbindungsart> = l
        .verbindungen
        .iter()
        .filter(|v| v.a.stelle() == f2 && v.b.stelle() == f1)
        .map(|v| &v.art)
        .collect();
    assert_eq!(zu_f1, [&Verbindungsart::Uebergabe { innen: "a".into() }]);
    assert!(!l.verbindungen.iter().any(|v| matches!(&v.art,
        Verbindungsart::Uebergabe { innen } if innen.contains('.'))));
}

/// Im Baustein: Übergabe an einen eigenen Anschluss (`a = a`) führt zu dessen Glied.
#[test]
fn eigener_anschluss_im_baustein() {
    let l = lage(Ebenenwahl::Baustein(BausteinName::neu("Pair")));
    let (f1, an_f1) = plaetze(&l, "f1");
    assert_eq!(an_f1[0].aussen.as_ref().unwrap().als_str(), "a");
    let ziel = l
        .verbindungen
        .iter()
        .find(|v| {
            v.a.stelle() == f1
                && matches!(&v.art, Verbindungsart::Uebergabe { innen } if innen == "a")
        })
        .map(|v| &l.knoten[v.b.stelle()].element)
        .unwrap();
    assert!(
        matches!(ziel, Ebenenelement::Groesse(g) if g.name.als_str() == "a.s"),
        "{ziel:?}"
    );
}

/// Die Glieder eines eigenen Anschlusses mit Art sagen, zu welchem Anschluss sie gehören.
#[test]
fn glieder_kennen_ihren_anschluss() {
    let l = lage(Ebenenwahl::Baustein(BausteinName::neu("Pair")));
    let glied = l
        .knoten
        .iter()
        .find_map(|k| match &k.element {
            Ebenenelement::Groesse(g) if g.name.als_str() == "a.F" => Some(g),
            _ => None,
        })
        .unwrap();
    let von = glied.glied_von.as_ref().unwrap();
    assert_eq!((von.anschluss.as_str(), von.art.as_str()), ("a", "Flange"));
    let glieder: Vec<&str> = von
        .glieder
        .iter()
        .map(protokoll::GroesseName::als_str)
        .collect();
    assert_eq!(glieder, ["a.s", "a.F"]);
}
