//! Beschreibungen je Sprache: `de "…" en "…"` an Größen, Laufgrößen, Fragen und
//! Anschlüssen; Fehler mit Korrektur; der Formatierer und das Speichern einer Frage
//! behalten die übrigen Sprachen.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;

use wirknetz_kern::LeseUrsache;
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::lesen::lies_modell_alles;
use wirknetz_kern::mehrsprachig::{Beschreibung, Beschreibungsfehler, Sprache};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::verzeichnis::Verzeichnis;

const TEXT: &str = "\
quantity c [N/mm] 0.. de \"Federsteifigkeit\" en \"spring stiffness\"
quantity s [mm] 0..100 \"Weg\"
quantity F [N] 0.. = c*s de \"Kraft\" en \"force\"
quantity z [1] from 1, 2, 3 en \"count\" de \"Anzahl\"
domain x [m] 0..1 de \"Ort\" en \"position\"

question Q de \"Kraft bestimmen\" en \"find force\"
    known c = 2[N/mm], s = 3[mm]
    find F
end
";

#[test]
fn lesen_je_sprache() {
    let gelesen = lies_modell_alles(TEXT);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let modell = gelesen.modell.unwrap();
    let text = |name: &str, sprache: Sprache| {
        let g = modell.groesse(modell.groesse_id(name).unwrap()).unwrap();
        wirknetz_sprache::mit(sprache, || g.beschreibung().unwrap().to_owned())
    };
    assert_eq!(text("c", Sprache::De), "Federsteifigkeit");
    assert_eq!(text("c", Sprache::En), "spring stiffness");
    assert_eq!(text("s", Sprache::En), "Weg");
    assert_eq!(text("F", Sprache::En), "force");
    assert_eq!(text("z", Sprache::De), "Anzahl");
    assert_eq!(text("x", Sprache::En), "position");
    let frage = modell.fragen().iter().next().unwrap();
    assert_eq!(
        wirknetz_sprache::mit(Sprache::En, || frage.beschreibung().unwrap().to_owned()),
        "find force"
    );
}

fn fehler_und_korrekturen(text: &str) -> (LeseUrsache, Vec<String>) {
    let gelesen = lies_modell_alles(text);
    let fehler = gelesen.fehler.first().unwrap().clone();
    let v = Verzeichnis::neu("", text, &HashMap::<String, String>::new());
    let texte = v
        .korrekturen(&fehler, &HashMap::<String, String>::new())
        .into_iter()
        .filter_map(|k| match k {
            Korrektur::Ersetze {
                art: Ersetzungsart::Sprachkennung,
                stelle,
                text: neu,
            } => {
                // Die Korrektur angewandt auf die Zeile.
                let zeile: Vec<char> = text.lines().nth(stelle.zeile - 1)?.chars().collect();
                let mut aus: String = zeile.iter().take(stelle.spalte - 1).collect();
                aus.push_str(&neu);
                aus.extend(zeile.iter().skip(stelle.spalte - 1 + stelle.laenge));
                Some(aus)
            }
            _ => None,
        })
        .collect();
    (fehler.ursache, texte)
}

#[test]
fn fehler_mit_korrektur() {
    let (u, k) = fehler_und_korrekturen("quantity c [1] 0.. fr \"ressort\"\n");
    assert!(matches!(
        u,
        LeseUrsache::Beschreibung(Beschreibungsfehler::UnbekannteSprache { .. })
    ));
    assert_eq!(
        k,
        [
            "quantity c [1] 0.. de \"ressort\"",
            "quantity c [1] 0.. en \"ressort\""
        ]
    );
    let (u, k) = fehler_und_korrekturen("quantity c [1] 0.. de \"a\" de \"b\"\n");
    assert!(matches!(
        u,
        LeseUrsache::Beschreibung(Beschreibungsfehler::DoppelteSprache { .. })
    ));
    assert_eq!(k, ["quantity c [1] 0.. de \"a\" en \"b\""]);
    let (u, k) = fehler_und_korrekturen("quantity c [1] 0.. de \"a\" \"b\"\n");
    assert!(matches!(
        u,
        LeseUrsache::Beschreibung(Beschreibungsfehler::Gemischt)
    ));
    assert_eq!(k, ["quantity c [1] 0.. de \"a\" en \"b\""]);
    let (_, k) = fehler_und_korrekturen("quantity c [1] 0.. \"a\" en \"b\"\n");
    assert_eq!(k, ["quantity c [1] 0.. de \"a\" en \"b\""]);
}

#[test]
fn formatierer_und_frage_behalten_die_sprachen() {
    let q = Quelltext::lies(TEXT);
    let formatiert = q.formatiert().text;
    assert!(
        formatiert.contains("de \"Federsteifigkeit\" en \"spring stiffness\""),
        "{formatiert}"
    );
    assert!(lies_modell_alles(&formatiert).fehler.is_empty());

    // Eine Frage mit einem Text speichern: nur die Sprache der Oberfläche ändert sich.
    let mut q = Quelltext::lies(TEXT);
    let mut entwurf = wirknetz_kern::frage::Frageentwurf::aus_text(
        "question Q \"Kraft finden\"\n    known c = 2[N/mm], s = 3[mm]\n    find F\nend\n",
    )
    .unwrap();
    entwurf.beschreibung = Some(Beschreibung::from("Kraft finden"));
    wirknetz_sprache::mit(Sprache::De, || q.setze_frage(&entwurf)).unwrap();
    assert!(
        q.schreibe()
            .contains("question Q de \"Kraft finden\" en \"find force\""),
        "{}",
        q.schreibe()
    );
}

#[test]
fn baustein_aus_kommentaren() {
    let text = "# Druckfeder nach DIN EN 13906-1\n# de: Druckfeder\n# en: compression spring\ncomponent Feder\nend\n";
    let b = wirknetz_kern::mehrsprachig::ueber_baustein(text, "Feder").unwrap();
    assert_eq!(
        b.in_sprache(Sprache::En),
        "Druckfeder nach DIN EN 13906-1\ncompression spring"
    );
    assert!(b.hat(Sprache::De));
}
