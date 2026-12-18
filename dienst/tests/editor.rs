//! Hilfen für den Code-Editor (Befunde O2, O3): Vorschläge, Auskunft, Korrekturen.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{BausteinName, DateiPfad, Ebenenwahl, EditorOrt, FormelOrt, PruefAnfrage};

const TEXT: &str = "quantity F [N] 0.. \"Kraft\"\nquantity A [mm^2] 0.. \"Fläche\"\nblock Druck: p = F/A * S_k\nqua";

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
    assert!(v.liste.iter().any(|x| x.text == "quantity"), "{v:?}");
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
    assert!(anlegen.text.contains("quantity p [1]"), "{}", anlegen.text);
    assert_eq!(anlegen.zeile, 3);
}

/// Kern M25: Ein Zeilenname, der Anführungszeichen braucht, hat eine Schnellkorrektur.
#[test]
fn zeilenname_in_anfuehrungszeichen_als_korrektur() {
    let (b, datei) = bestand();
    let k = b.editor_korrekturen(&PruefAnfrage {
        datei,
        text: "\n\nvariants Lager: C [N] 0.. \"Tragzahl\"\n    6204: 12700\n    L6206: 20300\n"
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
    let text = "\nvariants Lager: C [N] 0.. \"Tragzahl\"\n    6204: 13500\n    \"6205\": 14800\npoint E: Lager = 6205\n";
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
    let text = "\nvariants Lager: d [mm] 0.. \"Durchmesser\"\n    6204: 20\n    6205: 25\npoint A: Lager = 6204\npoint B: Lager = 6204\n";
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

/// Wendet Ersetzungen (Orte in Zeichen, ab 1) von hinten nach vorn auf `text` an.
fn wende_an(text: &str, liste: &[protokoll::Editorersetzung]) -> String {
    let byte = |zeile: usize, spalte: usize| -> usize {
        let anfang: usize = text
            .split_inclusive('\n')
            .take(zeile - 1)
            .map(str::len)
            .sum();
        let rest = text.get(anfang..).unwrap();
        anfang
            + rest
                .char_indices()
                .nth(spalte - 1)
                .map_or(rest.len(), |(i, _)| i)
    };
    let mut neu = text.to_owned();
    for e in liste.iter().rev() {
        neu.replace_range(
            byte(e.von_zeile, e.von_spalte)..byte(e.bis_zeile, e.bis_spalte),
            &e.text,
        );
    }
    neu
}

#[test]
fn formatieren_liefert_ersetzungen_zum_kanonischen_text() {
    let text = "quantity p [MPa] 0..\nquantity F [N] 0.. \"Kraft\"\nquantity Fläche [mm^2] 0..   \"Fläche\"\n\n\nblock Druck:   p=F/Fläche\n";
    let p = DateiPfad::neu("zylinder.wn").unwrap();
    let b = Bestand::aus_dateien([(p.clone(), Quelle::Text(text.into()))]);
    let liste = b.editor_formatieren(&PruefAnfrage {
        datei: p.clone(),
        text: text.into(),
    });
    assert!(!liste.is_empty());
    let neu = wende_an(text, &liste);
    assert!(neu.contains("block Druck: p = F/Fläche\n"), "{neu}");
    assert!(!neu.contains("\n\n\n"), "{neu}");
    // Ein zweites Mal ist nichts mehr zu tun.
    assert!(
        b.editor_formatieren(&PruefAnfrage {
            datei: p,
            text: neu
        })
        .is_empty()
    );
}

/// Ein Formelfeld der Oberfläche bekommt die Vorschläge seiner Ebene: in einem Baustein
/// dessen Größen, oben die des Modells; die Spalte zählt im Feld.
#[test]
fn formelfeld_vorschlaege_der_ebene() {
    const MIT_BAUSTEIN: &str = "quantity rho [kg/m^3] 0.. \"Dichte\"\nquantity m [kg] 0..\nblock Masse: m = rho\n\ncomponent Rohr\n    quantity Laenge [m] 0.. \"Länge des Rohrs\"\n    quantity Lager [m] 0..\n    block Halb: Laenge = 2*Lager\nend\n";
    let p = DateiPfad::neu("rohr.wn").unwrap();
    let b = Bestand::aus_dateien([(p.clone(), Quelle::Text(MIT_BAUSTEIN.into()))]);
    let frage = |ebene: Ebenenwahl, block: Option<&str>, text: &str| {
        b.formel_vorschlaege(&FormelOrt {
            datei: p.clone(),
            ebene,
            block: block.map(str::to_owned),
            text: text.into(),
            zeile: 1,
            spalte: text.chars().count() + 1,
            ganz: false,
        })
    };
    let rohr = || Ebenenwahl::Baustein(BausteinName::neu("Rohr"));
    // Im Block des Bausteins: „La“ ergänzt zu Laenge und Lager, nicht zu rho.
    let v = frage(rohr(), Some("Halb"), "Laenge = 3*La");
    let namen: Vec<_> = v.liste.iter().map(|x| x.text.as_str()).collect();
    assert!(
        namen.contains(&"Laenge") && namen.contains(&"Lager"),
        "{v:?}"
    );
    assert!(!namen.contains(&"rho"), "{v:?}");
    assert_eq!((v.spalte, v.laenge), (12, 2));
    let l = v.liste.iter().find(|x| x.text == "Laenge").unwrap();
    assert!(l.info.contains("Länge des Rohrs"), "{l:?}");
    // Ein neuer Block oben (ohne Namen im Feld: Name und Formel).
    let v = frage(Ebenenwahl::Oberste, None, "Neu: m = r");
    assert!(v.liste.iter().any(|x| x.text == "rho"), "{v:?}");
    assert!(!v.liste.iter().any(|x| x.text == "Lager"), "{v:?}");
    assert_eq!(v.spalte, 10);
    // Ein Block oben, der noch keine Formel hat (unbekannter Name: neuer Block).
    let v = frage(Ebenenwahl::Oberste, Some("Masse"), "m = r");
    assert!(v.liste.iter().any(|x| x.text == "rho"), "{v:?}");
    let v = frage(rohr(), Some("Fehlt"), "Lag");
    assert!(v.liste.iter().any(|x| x.text == "Lager"), "{v:?}");
    // Ein Baustein, den die Datei nicht kennt: nichts (nicht die Größen von oben).
    let v = frage(
        Ebenenwahl::Baustein(BausteinName::neu("Gibtsnicht")),
        None,
        "X: m = r",
    );
    assert!(v.liste.is_empty(), "{v:?}");
    // Ein Zusatzblock mit eigenem Wort bekommt kein zweites `block`.
    let v = frage(Ebenenwahl::Oberste, None, "block Neu: m = r");
    assert!(v.liste.iter().any(|x| x.text == "rho"), "{v:?}");
}
