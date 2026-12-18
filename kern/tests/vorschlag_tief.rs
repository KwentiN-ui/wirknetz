//! Vorschläge hinter tiefen Pfaden: `r3.n.` nennt die Glieder der Anschlussart, Punkte
//! erreichen jede Größe in jeder Tiefe, Formeln ebenso (Anschlüsse zuerst).
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;

use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::vorschlag::{Vorschlaege, Vorschlagsart};

const MODELL: &str = r#"connector Pin
    quantity v [V] .. "Potential"
    flow     i [A]    "Strom in den Baustein"
end

component Resistor
    port p: Pin "positiver Anschluss"
    port n: Pin "negativer Anschluss"
    quantity R [Ohm] "Widerstand"
    quantity P [W] .. "Verlustleistung"
    block Current: p.i + n.i = 0
    block Ohm: p.v - n.v = R*p.i
end

component Divider
    port a: Pin "Eingang"
    quantity U [V] .. "Teilspannung"
    part r1: Resistor (p = a)
    part r2: Resistor (p = r1.n)
end

part d: Divider
part resistor3: Resistor
"#;

/// Vorschläge am Ende der Zeile `zeile`, die vor der Zeile `vor` (1-basiert) steht;
/// `None` hängt sie ans Ende.
fn nach(vor: Option<usize>, zeile: &str) -> Vorschlaege {
    let mut zeilen: Vec<&str> = MODELL.lines().collect();
    let nummer = vor.unwrap_or(zeilen.len() + 1);
    zeilen.insert(nummer - 1, zeile);
    let text = zeilen.join("\n");
    let ort = Textort {
        zeile: nummer,
        spalte: zeile.chars().count() + 1,
    };
    let dateien = HashMap::<String, String>::new();
    Verzeichnis::neu("modell.wn", &text, &dateien).vorschlaege(ort, &dateien)
}

fn texte(v: &Vorschlaege) -> Vec<&str> {
    v.liste.iter().map(|v| v.text.as_str()).collect()
}

/// Vor dem `end` des Bausteins Resistor.
fn im_widerstand(zeile: &str) -> Vorschlaege {
    let ende = MODELL
        .lines()
        .position(|z| z.starts_with("    block Ohm"))
        .unwrap()
        + 2;
    nach(Some(ende), zeile)
}

#[test]
fn hinter_einem_anschluss_mit_art_ihre_glieder() {
    // Formel auf der Ebene: `resistor3.n.` nennt v und i der Art Pin mit Einheit.
    let v = nach(None, "block X: 0 = resistor3.n.");
    assert_eq!(texte(&v), ["v", "i"]);
    let strom = v.liste.iter().find(|v| v.text == "i").unwrap();
    assert_eq!(strom.art, Vorschlagsart::Groesse);
    assert_eq!(strom.einheit.as_deref(), Some("A"));
    assert_eq!(strom.beschreibung.as_deref(), Some("Strom in den Baustein"));
    // Mit angefangenem Glied genauso.
    assert_eq!(texte(&nach(None, "block X: 0 = resistor3.n.v")), ["v", "i"]);
    // Im Baustein selbst über den eigenen Anschluss.
    assert_eq!(texte(&im_widerstand("    block Y: 0 = p.")), ["v", "i"]);
}

#[test]
fn anschluss_mit_art_zeigt_art_und_beschreibung() {
    let v = nach(None, "block X: 0 = resistor3.");
    assert_eq!(texte(&v), ["p", "n", "R", "P"]);
    let n = v.liste.iter().find(|v| v.text == "n").unwrap();
    assert_eq!(n.baustein.as_deref(), Some("Pin"));
    assert_eq!(n.beschreibung.as_deref(), Some("negativer Anschluss"));
}

#[test]
fn formeln_erreichen_jede_groesse_anschluesse_zuerst() {
    // Hinter einem Teil im Teil: erst die Anschlüsse, dann die übrigen Größen.
    assert_eq!(
        texte(&nach(None, "block X: 0 = d.r1.")),
        ["p", "n", "R", "P"]
    );
    assert_eq!(texte(&nach(None, "block X: 0 = d.r1.n.")), ["v", "i"]);
    assert_eq!(texte(&nach(None, "block X: 0 = d.a.")), ["v", "i"]);
    // Die Teile des Teils kommen nach den Größen.
    assert_eq!(
        texte(&nach(None, "block X: 0 = d.")),
        ["a", "U", "r1", "r2"]
    );
    // Eine Größe ohne Art führt nirgends hin.
    assert!(texte(&nach(None, "block X: 0 = resistor3.R.")).is_empty());
}

#[test]
fn punkte_erreichen_jede_groesse_in_jeder_tiefe() {
    let v = nach(None, "point P: d.");
    assert_eq!(texte(&v), ["a", "U", "r1", "r2"]);
    assert_eq!(texte(&nach(None, "point P: d.r1.")), ["p", "n", "R", "P"]);
    assert_eq!(texte(&nach(None, "point P: d.r1.n.")), ["v", "i"]);
    let r = nach(None, "point P: d.r2.");
    let widerstand = r.liste.iter().find(|v| v.text == "R").unwrap();
    assert_eq!(widerstand.einheit.as_deref(), Some("Ohm"));
    assert_eq!(widerstand.beschreibung.as_deref(), Some("Widerstand"));
}

#[test]
fn auch_aus_einer_importierten_datei() {
    // Nur Resistor ist importiert; seine Art Pin kommt aus derselben Datei mit.
    let bibliothek = MODELL.split("component Divider").next().unwrap().to_owned();
    let text = "import \"netz.wn\": Resistor\n\npart resistor3: Resistor\nblock X: 0 = resistor3.";
    let mut dateien = HashMap::from([
        ("netz.wn".to_owned(), bibliothek),
        ("modell.wn".to_owned(), text.to_owned()),
    ]);
    let ort = |zeile: &str| Textort {
        zeile: 4,
        spalte: zeile.chars().count() + 1,
    };
    let v = Verzeichnis::neu("modell.wn", text, &dateien)
        .vorschlaege(ort("block X: 0 = resistor3."), &dateien);
    assert_eq!(texte(&v), ["p", "n", "R", "P"]);
    assert_eq!(v.liste[1].baustein.as_deref(), Some("Pin"));
    assert_eq!(
        v.liste[1].beschreibung.as_deref(),
        Some("negativer Anschluss")
    );
    let text = text.replace("resistor3.", "resistor3.n.");
    dateien.insert("modell.wn".to_owned(), text.clone());
    let v = Verzeichnis::neu("modell.wn", &text, &dateien)
        .vorschlaege(ort("block X: 0 = resistor3.n."), &dateien);
    assert_eq!(texte(&v), ["v", "i"]);
    assert_eq!(v.liste[0].einheit.as_deref(), Some("V"));
}

const MIT_SKIZZE: &str = "quantity z [mm] 0..
quantity d [mm] = 2*Welle.top(z)

sketch Welle [mm]
    point O 0, 0
    point K 80, 15
    line O K
end
";

fn skizze_nach(zeile: &str) -> Vorschlaege {
    let text = format!("{MIT_SKIZZE}{zeile}");
    let ort = Textort {
        zeile: MIT_SKIZZE.lines().count() + 1,
        spalte: zeile.chars().count() + 1,
    };
    let dateien = HashMap::<String, String>::new();
    Verzeichnis::neu("modell.wn", &text, &dateien).vorschlaege(ort, &dateien)
}

#[test]
fn hinter_skizzenname_punkte_und_funktionen() {
    let v = skizze_nach("quantity a [mm] = Welle.");
    let text = |t: &str| {
        v.liste
            .iter()
            .find(|x| x.text == t || x.text.starts_with(&format!("{t}(")))
    };
    assert!(text("O").is_some() && text("K").is_some(), "{:?}", v.liste);
    assert!(text("top").is_some_and(|t| t.art == Vorschlagsart::Funktion));
    assert!(text("area").is_some());
    assert!(text("revolve_inertia").is_some());
}

#[test]
fn hinter_skizzenpunkt_koordinaten() {
    let v = skizze_nach("quantity a [mm] = Welle.K.");
    let namen: Vec<_> = v.liste.iter().map(|x| x.text.as_str()).collect();
    assert_eq!(namen, ["x", "y", "distance"]);
    assert!(skizze_nach("quantity a [mm] = Welle.Q.").liste.is_empty());
}

#[test]
fn skizze_selbst_wird_vorgeschlagen() {
    let v = skizze_nach("quantity a [mm] = Dre");
    assert!(v.liste.iter().any(|x| x.text == "Welle"), "{:?}", v.liste);
}
