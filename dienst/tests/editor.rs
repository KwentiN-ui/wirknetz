//! Hilfen für den Code-Editor (Befunde O2, O3): Vorschläge, Auskunft, Korrekturen.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{DateiPfad, EditorOrt, PruefAnfrage};

const TEXT: &str = "groesse F [N] waehlbar \"Kraft\"\ngroesse A [mm^2] \"Fläche\"\nblock Druck: p = F/A * S_k\ngro";

fn bestand() -> (Bestand, DateiPfad) {
    let p = DateiPfad::neu("zylinder.wn").unwrap();
    (
        Bestand::aus_dateien([(p.clone(), Quelle::Text(TEXT.into()))]),
        p,
    )
}

#[test]
fn schluesselwort_und_groesse_vorschlagen() {
    let (b, datei) = bestand();
    let v = b.editor_vorschlaege(&EditorOrt {
        datei: datei.clone(),
        text: TEXT.into(),
        zeile: 4,
        spalte: 4,
    });
    assert!(v.liste.iter().any(|x| x.text == "groesse"), "{v:?}");
    assert_eq!((v.spalte, v.laenge), (1, 3));
    // In der Formel hinter „F/“: die Größen mit Beschreibung.
    let v = b.editor_vorschlaege(&EditorOrt {
        datei,
        text: TEXT.into(),
        zeile: 3,
        spalte: 20,
    });
    let a = v.liste.iter().find(|x| x.text == "A").unwrap();
    assert!(a.info.contains("Fläche"), "{a:?}");
}

#[test]
fn auskunft_ueber_eine_groesse() {
    let (b, datei) = bestand();
    let t = b
        .editor_auskunft(&EditorOrt {
            datei,
            text: TEXT.into(),
            zeile: 3,
            spalte: 18,
        })
        .unwrap();
    assert!(t.contains("Kraft") && t.contains("[N]"), "{t}");
}

#[test]
fn groesse_anlegen_als_korrektur() {
    let (b, datei) = bestand();
    let k = b.editor_korrekturen(&PruefAnfrage {
        datei,
        text: TEXT.into(),
    });
    let anlegen = k.iter().find(|k| k.titel.contains("p anlegen")).unwrap();
    assert!(anlegen.text.contains("groesse p [1]"), "{}", anlegen.text);
    assert_eq!(anlegen.zeile, 3);
}

/// Kern M25: Ein Zeilenname, der Anführungszeichen braucht, hat eine Schnellkorrektur.
#[test]
fn zeilenname_in_anfuehrungszeichen_als_korrektur() {
    let (b, datei) = bestand();
    let k = b.editor_korrekturen(&PruefAnfrage {
        datei,
        text: "groesse C [N] \"Tragzahl\"\n\nkatalog Lager: C\n    6204: 12700\n    L6206: 20300\n"
            .into(),
    });
    let titel: Vec<&str> = k.iter().map(|k| k.titel.as_str()).collect();
    let k = k
        .iter()
        .find(|k| k.titel.contains("Anführungszeichen"))
        .unwrap_or_else(|| panic!("{titel:?}"));
    assert!(k.text.contains("    \"6204\": 12700"), "{}", k.text);
}

/// A3 (Scheibe 6): Die Korrektur „in Anführungszeichen setzen“ des Kerns kommt im Editor
/// als Klick an, an der Katalogzeile wie an einer Stelle, die die Zeile nennt.
#[test]
fn zeilenname_in_anfuehrungszeichen_auch_wo_er_genannt_ist() {
    let text = "groesse C [N] \"Tragzahl\"\nkatalog Lager: C\n    6204: 13500\n    \"6205\": 14800\npunkt E: Lager = 6205\n";
    let datei = DateiPfad::neu("lager.wn").unwrap();
    let b = Bestand::aus_dateien([(datei.clone(), Quelle::Text(text.into()))]);
    let k = b.editor_korrekturen(&PruefAnfrage {
        datei,
        text: text.into(),
    });
    let zeile = k
        .iter()
        .find(|k| k.titel.contains("6204") && k.titel.contains("Anführungszeichen"))
        .unwrap_or_else(|| panic!("{k:?}"));
    assert_eq!(zeile.zeile, 3);
    assert!(zeile.text.contains("    \"6204\": 13500"), "{}", zeile.text);
    let punkt = k
        .iter()
        .find(|k| k.zeile == 5 && k.titel.contains("Anführungszeichen"))
        .unwrap_or_else(|| panic!("{k:?}"));
    assert!(punkt.text.contains("Lager = \"6205\""), "{}", punkt.text);
}

/// Kern-Nachzug M26: Steht ein Zeilenname mehrfach ohne Anführungszeichen da, setzt eine
/// Korrektur ihn überall zugleich.
#[test]
fn zeilenname_an_allen_stellen_in_anfuehrungszeichen() {
    let text = "groesse d [mm] \"Durchmesser\"\nkatalog Lager: d\n    6204: 20\n    6205: 25\npunkt A: Lager = 6204\npunkt B: Lager = 6204\n";
    let datei = DateiPfad::neu("lager.wn").unwrap();
    let b = Bestand::aus_dateien([(datei.clone(), Quelle::Text(text.into()))]);
    let k = b.editor_korrekturen(&PruefAnfrage {
        datei,
        text: text.into(),
    });
    let titel: Vec<&str> = k.iter().map(|k| k.titel.as_str()).collect();
    let alle = k
        .iter()
        .find(|k| k.titel.contains("6204") && k.titel.contains("× in der Datei"))
        .unwrap_or_else(|| panic!("{titel:?}"));
    assert_eq!(alle.text.matches("\"6204\"").count(), 3, "{}", alle.text);
    assert!(!alle.text.contains("= 6204\n"), "{}", alle.text);
}
