//! Anmerkungen an Skizzenpunkten (`note P "Text" ne`): Lesen, Fehler, Formatieren.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use wirknetz_kern::lies_modell;
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::werkzeug::{Anker, Werkzeugblock};

const TEXT: &str = "\
sketch S [mm] \"Skizze\"
    point A 0, 0
    point B 10, 0
    line A B
    note A \"Fest  lager\" sw
    note B \"Last\"
    note B \"Mitte\" center  # Kommentar
end
";

fn skizze(text: &str) -> wirknetz_kern::werkzeug::Skizze {
    let m = lies_modell(text).unwrap();
    let e = m.werkzeug("S").unwrap();
    match &e.block {
        Werkzeugblock::Skizze(s) => s.clone(),
    }
}

#[test]
fn anmerkungen_werden_gelesen() {
    let s = skizze(TEXT);
    let a = s.anmerkungen();
    assert_eq!(a.len(), 3);
    assert_eq!(a[0].text, "Fest  lager");
    assert_eq!(a[0].anker, Anker::SW);
    assert_eq!(a[1].anker, Anker::STANDARD);
    assert_eq!(a[2].anker, Anker::Mitte);
    assert_eq!(s.punkt(a[2].punkt).unwrap().name, "B");
}

#[test]
fn fehler_bei_falschem_anker_text_und_punkt() {
    for (zeile, teil) in [
        ("note A \"x\" mitte", "kein Anker"),
        ("note A x", "Anführungszeichen"),
        ("note Z \"x\"", "keinen Punkt"),
        ("note", "fehlt der Punkt"),
    ] {
        let text = format!("sketch S [mm]\n    point A 0, 0\n    {zeile}\nend\n");
        let f = lies_modell(&text)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(f.contains(teil), "{zeile}: {f}");
    }
}

#[test]
fn formatieren_behaelt_den_text_und_ist_idempotent() {
    let roh = TEXT.replace("note B \"Last\"", "note   B   \"La  st\"    ne");
    let neu = Quelltext::lies(&roh).formatiert().text;
    assert!(neu.contains("note A \"Fest  lager\" sw"), "{neu}");
    assert!(neu.contains("note B \"La  st\" ne"), "{neu}");
    assert!(neu.contains("center  # Kommentar") || neu.contains("center # Kommentar"));
    assert_eq!(Quelltext::lies(&neu).formatiert().text, neu);
}
