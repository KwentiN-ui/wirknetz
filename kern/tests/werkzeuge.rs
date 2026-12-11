//! M30: Werkzeugabschnitte im Editor. Ein Werkzeug (hier die Skizze) läuft durch Lesen,
//! Gliederung, Formatierer, Verzeichnis und Vorschläge, ohne dass dort ein Sonderfall für
//! die Skizze steht.

use wirknetz_kern::bibliothek::KeineQuelle;
use wirknetz_kern::gliederung::Eintragsart;
use wirknetz_kern::quelltext::{Elementart, Quelltext};
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::{Werkzeugart, Werkzeugblock, lies_modell, lies_modell_alles};

const SKIZZE: &str = "\
quantity b [mm] \"Breite\"

sketch Profil [mm]   \"Winkel\"
    point A 0,   0   # Ursprung
    point B 60, 0
    point M 30, 20
    point R 40, 20
    line   A B

    construction circle M R
    arc M R B
end

block Breite: b = 60[mm]
";

/// Das Modell kennt die Skizze mit ihren Punkten und Elementen; ihre Punktzeilen sind
/// keine Punkte des Modells.
#[test]
fn skizze_wird_gelesen() {
    let modell = lies_modell(SKIZZE).unwrap();
    assert!(modell.punkte().is_empty());
    let eintrag = modell.werkzeug("Profil").unwrap();
    assert_eq!(eintrag.kopf.art, Werkzeugart::Skizze);
    let Werkzeugblock::Skizze(skizze) = &eintrag.block;
    assert_eq!(skizze.punkte().len(), 4);
    assert_eq!(skizze.elemente().len(), 3);
    assert!(skizze.elemente()[1].konstruktion);
    let y = modell.groesse_id("Profil.B.y").unwrap();
    assert_eq!(modell.groesse(y).unwrap().start(), Some(60.0));
    assert!(modell.block_id("Profil: arc M R B").is_some());
}

/// Gliederung, Formatierer und Verzeichnis behandeln den Abschnitt als ein Element.
#[test]
fn skizze_im_editor() {
    let q = Quelltext::lies(SKIZZE);
    let gliederung = q.gliederung();
    let skizze = gliederung
        .iter()
        .find(|e| e.art == Eintragsart::Element(Elementart::Werkzeug))
        .unwrap();
    assert_eq!(skizze.name.as_ref().unwrap().text, "Profil");
    assert_eq!((skizze.zeilen.erste, skizze.zeilen.letzte), (3, 12));
    assert!(q.finde(Elementart::Werkzeug, "Profil", None).is_some());
    let formatiert = q.formatiert().text;
    assert!(
        formatiert.contains(
            "sketch Profil [mm] \"Winkel\"\n    point A 0, 0  # Ursprung\n    point B 60, 0\n"
        ),
        "{formatiert}"
    );
    assert!(formatiert.contains("    construction circle M R\n    arc M R B\nend\n"));
    // Formatieren ändert nichts mehr am formatierten Text.
    assert_eq!(Quelltext::lies(&formatiert).formatiert().text, formatiert);
    // Die Zeilen der Skizze sind keine Punkte des Modells.
    let verzeichnis = Verzeichnis::neu("", SKIZZE, &KeineQuelle);
    let auskunft = verzeichnis.auskunft(Textort {
        zeile: 4,
        spalte: 11,
    });
    assert!(
        !matches!(auskunft, wirknetz_kern::verzeichnis::Auskunft::Name(_)),
        "{auskunft:?}"
    );
}

/// In einer Skizze schlägt der Editor ihre Zeilenwörter vor, außerhalb das Wort `sketch`.
#[test]
fn vorschlaege() {
    let text = SKIZZE.replace("    line   A B\n", "    li\n");
    let verzeichnis = Verzeichnis::neu("", &text, &KeineQuelle);
    let innen = verzeichnis.vorschlaege(
        Textort {
            zeile: 8,
            spalte: 7,
        },
        &KeineQuelle,
    );
    let woerter: Vec<&str> = innen.liste.iter().map(|v| v.text.as_str()).collect();
    assert!(
        woerter.contains(&"line") && woerter.contains(&"end"),
        "{woerter:?}"
    );
    assert!(!woerter.contains(&"quantity"), "{woerter:?}");
    let aussen = verzeichnis.vorschlaege(
        Textort {
            zeile: 13,
            spalte: 1,
        },
        &KeineQuelle,
    );
    assert!(aussen.liste.iter().any(|v| v.text == "sketch"));
}

/// Fehler: unbekannte Zeile, unbekannter Punkt, falsche Lage, keine Längeneinheit.
#[test]
fn fehler_in_der_skizze() {
    let text = SKIZZE
        .replace("line   A B", "line A X")
        .replace("point B 60, 0", "point B 60")
        .replace("construction circle", "konstruktion circle");
    let gelesen = lies_modell_alles(&text);
    let zeilen: Vec<usize> = gelesen.fehler.iter().map(|f| f.stelle.zeile).collect();
    assert_eq!(zeilen, vec![5, 8, 10], "{:?}", gelesen.fehler);
    let gelesen = lies_modell_alles(&SKIZZE.replace("[mm]   \"Winkel\"", "\"Winkel\""));
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    assert_eq!(gelesen.fehler[0].stelle.zeile, 3);
}
