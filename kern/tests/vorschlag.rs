//! M19 Teil 2a: Vorschläge zum Vervollständigen an festen Orten.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::lies_modell;
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::verzeichnis::Verzeichnis;
use wirknetz_kern::vorschlag::{Vorschlaege, Vorschlagsart, Vorschlagsort};

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const KETTE_GETEILT: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");

type Dateien = HashMap<String, String>;

/// Vorschläge am Ende einer unfertigen Zeile, die vor der Zeile `vor` (1-basiert)
/// eingefügt ist; `None` hängt sie ans Ende der Datei.
fn nach(basis: &str, vor: Option<usize>, zeile: &str, dateien: &Dateien) -> Vorschlaege {
    let mut zeilen: Vec<&str> = basis.lines().collect();
    let nummer = vor.unwrap_or(zeilen.len() + 1);
    zeilen.insert(nummer - 1, zeile);
    let text = zeilen.join("\n");
    let ort = Textort {
        zeile: nummer,
        spalte: zeile.chars().count() + 1,
    };
    Verzeichnis::neu("modell.wn", &text, dateien).vorschlaege(ort, dateien)
}

fn am_ende(basis: &str, zeile: &str) -> Vorschlaege {
    nach(basis, None, zeile, &Dateien::new())
}

/// Vor dem `ende` des Bausteins Stufe in der Kette.
fn in_stufe(zeile: &str) -> Vorschlaege {
    let ende = KETTE.lines().position(|z| z == "end").unwrap() + 1;
    nach(KETTE, Some(ende), zeile, &Dateien::new())
}

fn texte(v: &Vorschlaege) -> Vec<&str> {
    v.liste.iter().map(|v| v.text.as_str()).collect()
}

fn von_art(v: &Vorschlaege, art: Vorschlagsart) -> Vec<&str> {
    v.liste
        .iter()
        .filter(|v| v.art == art)
        .map(|v| v.text.as_str())
        .collect()
}

/// Die Namen der Größen des Bausteins Stufe in der Reihenfolge des Texts.
fn groessen_der_stufe() -> Vec<&'static str> {
    KETTE
        .lines()
        .take_while(|z| *z != "end")
        .filter_map(|z| {
            z.trim()
                .strip_prefix("quantity ")
                .or_else(|| z.trim().strip_prefix("port "))
        })
        .filter_map(|z| z.split_whitespace().next())
        .collect()
}

/// Die Anschlüsse des Bausteins Stufe: Nur sie nennen Formeln und Übergaben von außen.
fn anschluesse_der_stufe() -> Vec<&'static str> {
    KETTE
        .lines()
        .take_while(|z| *z != "end")
        .filter_map(|z| z.trim().strip_prefix("port "))
        .filter_map(|z| z.split_whitespace().next())
        .collect()
}

#[test]
fn zeilenanfang_auf_der_ebene_und_im_baustein() {
    // Ort 1: leere Zeile auf der Ebene der Datei.
    let v = am_ende(KETTE, "");
    assert_eq!(v.ort, Vorschlagsort::Zeilenanfang);
    assert_eq!(v.ersetzt.laenge, 0);
    assert_eq!(
        texte(&v),
        [
            "quantity",
            "domain",
            "variants",
            "block",
            "cases",
            "steps",
            "curve",
            "part",
            "point",
            "data",
            "uncertainty",
            "row",
            "import",
            "component",
            "connector",
            "question",
            "sketch"
        ]
    );
    // Ort 2: angefangenes Wort im Baustein; der Kern filtert nicht, nennt aber das Wort.
    // `anschluss` und `symbol` gibt es nur im Baustein.
    let v = in_stufe("    gro");
    assert_eq!(v.ort, Vorschlagsort::Zeilenanfang);
    assert_eq!((v.ersetzt.spalte, v.ersetzt.laenge), (5, 3));
    assert_eq!(
        texte(&v),
        [
            "quantity", "domain", "port", "variants", "block", "cases", "steps", "curve", "part",
            "point", "symbol", "sketch", "end"
        ]
    );
}

#[test]
fn unfertige_formel_am_dateiende_und_im_baustein() {
    // Ort 3: am Ende des Krans.
    let v = am_ende(KRAN, "block X: sig = F/");
    assert_eq!(v.ort, Vorschlagsort::Formel);
    assert_eq!(v.ersetzt.laenge, 0);
    let groessen = von_art(&v, Vorschlagsart::Groesse);
    assert_eq!(groessen.first(), Some(&"Q"));
    assert_eq!(groessen.last(), Some(&"preis"));
    assert_eq!(groessen.len(), 38);
    let m = v.liste.iter().find(|v| v.text == "M").unwrap();
    assert_eq!(m.beschreibung.as_deref(), Some("Biegemoment"));
    assert_eq!(m.einheit.as_deref(), Some("N*m"));
    assert_eq!(von_art(&v, Vorschlagsart::Funktion).len(), 18);
    assert_eq!(von_art(&v, Vorschlagsart::Konstante), ["pi"]);
    // Der Katalog ist kein Glied einer Formel.
    assert!(!texte(&v).contains(&"Werkstoff"));

    // Ort 4: im Baustein nur dessen Größen, keine der Ebene der Datei.
    let v = in_stufe("    block X: sig = Ft/");
    assert_eq!(v.ort, Vorschlagsort::Formel);
    assert_eq!(von_art(&v, Vorschlagsart::Groesse), groessen_der_stufe());
    assert!(!texte(&v).contains(&"n2"));
    assert!(von_art(&v, Vorschlagsart::Teil).is_empty());
    let herkunft = v.liste.first().unwrap().herkunft.as_ref().unwrap();
    assert_eq!(herkunft.baustein.as_deref(), Some("Stufe"));
}

#[test]
fn hinter_einem_teil_stehen_die_groessen_seines_bausteins() {
    // Ort 5: `s1.` auf der Ebene der Datei.
    let v = am_ende(KETTE, "block X: n2 = s1.");
    assert_eq!(v.ort, Vorschlagsort::Formel);
    assert_eq!(v.ersetzt.laenge, 0);
    // Die Anschlüsse zuerst, dann die übrigen Größen des Bausteins.
    let ports = anschluesse_der_stufe();
    assert_eq!(texte(&v)[..ports.len()], ports);
    assert!(texte(&v).contains(&"sigH1"));
    assert!(v.liste.iter().all(|v| v.art == Vorschlagsart::Groesse
        && v.beschreibung.is_some()
        && v.einheit.is_some()));
    let n = v.liste.iter().find(|v| v.text == "n").unwrap();
    assert_eq!(n.beschreibung.as_deref(), Some("Drehzahl des Ritzels"));
    // Mit angefangenem Glied wird nur das Glied ersetzt.
    let v = am_ende(KETTE, "block X: n2 = s1.sig");
    assert_eq!((v.ersetzt.spalte, v.ersetzt.laenge), (18, 3));
    assert_eq!(texte(&v)[..7], anschluesse_der_stufe());
    // Ohne Punkt: Größen der Ebene, dann die Teile mit ihrem Baustein.
    let v = am_ende(KETTE, "block X: n2 = ");
    assert_eq!(
        von_art(&v, Vorschlagsart::Groesse),
        ["alpha", "KA", "ZE", "sigHzul", "x_max", "n2"]
    );
    assert_eq!(von_art(&v, Vorschlagsart::Teil), ["s1", "s2"]);
    let s1 = v.liste.iter().find(|v| v.text == "s1").unwrap();
    assert_eq!(s1.baustein.as_deref(), Some("Stufe"));
    // Ein unbekanntes Teil hat nichts.
    assert!(am_ende(KETTE, "block X: n2 = s9.").liste.is_empty());
}

#[test]
fn teil_baustein_und_uebergaben() {
    // Ort 6: hinter `teil x:` die sichtbaren Bausteine.
    let v = am_ende(KETTE, "part s3: ");
    assert_eq!(v.ort, Vorschlagsort::Bausteine);
    assert_eq!(texte(&v), ["Stufe"]);
    // Im Baustein selbst ist er nicht einsetzbar.
    assert!(in_stufe("    part t: ").liste.is_empty());

    // Ort 7: links vom `=` die Größen des Bausteins, die noch nicht übergeben sind.
    let v = am_ende(KETTE, "part s3: Stufe (alpha = alpha, KA = KA, ");
    assert_eq!(v.ort, Vorschlagsort::UebergabeInnen);
    let erwartet: Vec<_> = anschluesse_der_stufe()
        .into_iter()
        .filter(|g| !["alpha", "KA"].contains(g))
        .collect();
    assert_eq!(texte(&v)[..erwartet.len()], erwartet);

    // Ort 8: rechts vom `=` die Namen der Ebene.
    let v = am_ende(KETTE, "part s3: Stufe (n = ");
    assert_eq!(v.ort, Vorschlagsort::UebergabeAussen);
    assert_eq!(
        von_art(&v, Vorschlagsart::Groesse),
        ["alpha", "KA", "ZE", "sigHzul", "x_max", "n2"]
    );
    let v = am_ende(KETTE, "part s3: Stufe (n = s1.");
    assert_eq!(texte(&v)[..7], anschluesse_der_stufe());
}

#[test]
fn punkt_und_werte() {
    // Ort 9: hinter `Katalog =` seine Zeilen.
    let v = am_ende(KRAN, "point P: Werkstoff = ");
    assert_eq!(v.ort, Vorschlagsort::Werte);
    assert_eq!(texte(&v), ["S235", "S355", "S460"]);
    assert!(v.liste.iter().all(|v| v.art == Vorschlagsart::Wert));
    // Hinter `Größe =` steht eine Zahl: kein Vorschlag.
    assert_eq!(am_ende(KRAN, "point P: Q = ").ort, Vorschlagsort::Nichts);

    // Ort 10: der nächste Eintrag nennt nur, was der Punkt noch nicht setzt.
    let v = am_ende(KRAN, "point P: Werkstoff = S235, Q = 1e4[kg], ");
    assert_eq!(v.ort, Vorschlagsort::Punkt);
    assert!(!texte(&v).contains(&"Werkstoff"));
    assert!(!texte(&v).contains(&"Q"));
    assert_eq!(von_art(&v, Vorschlagsart::Groesse).len(), 37);
    let v = am_ende(KRAN, "point P: ");
    assert_eq!(von_art(&v, Vorschlagsart::Katalog), ["Werkstoff"]);
    // In der Kette nennt ein Punkt die Größen der Teile über den Pfad.
    let v = am_ende(KETTE, "point P: s1.");
    assert_eq!(texte(&v), groessen_der_stufe());
}

#[test]
fn zeilen_unter_einem_kopf() {
    let mit = |zeile: &str| {
        let basis = format!("{KRAN}\ncases Zuschlag:");
        am_ende(&basis, zeile)
    };
    let v = mit("  if Werkstoff is ");
    assert_eq!(v.ort, Vorschlagsort::Werte);
    assert_eq!(texte(&v), ["S235", "S355", "S460"]);
    let v = mit("  if ");
    assert_eq!(v.ort, Vorschlagsort::Bedingung);
    assert!(texte(&v).contains(&"Werkstoff"));
    assert!(texte(&v).contains(&"Q"));
    let v = mit("  if Werkstoff is S235: K = ");
    assert_eq!(v.ort, Vorschlagsort::Formel);
    assert!(!texte(&v).contains(&"Werkstoff"));
    let v = mit("  ");
    assert_eq!(
        texte(&v).get(..3),
        Some(["if", "else", "quantity"].as_slice())
    );
}

#[test]
fn listen_von_groessen_einheiten_und_merkmale() {
    let v = am_ende(KRAN, "block X: balance I | ");
    assert_eq!(v.ort, Vorschlagsort::Groessen);
    assert_eq!(von_art(&v, Vorschlagsart::Groesse).len(), 38);
    assert!(von_art(&v, Vorschlagsart::Funktion).is_empty());
    let v = am_ende(KRAN, "block X: ");
    assert_eq!(
        von_art(&v, Vorschlagsart::Wort),
        ["depends", "balance", "scaling"]
    );
    let v = am_ende(KRAN, "variants Profil: ");
    assert_eq!(v.ort, Vorschlagsort::Groessen);

    // Einheiten: die häufigste zuerst, bei Gleichstand die frühere.
    let v = am_ende(KRAN, "quantity neu [");
    assert_eq!(v.ort, Vorschlagsort::Einheiten);
    assert_eq!(texte(&v).get(..4), Some(["m", "1", "kg", "N"].as_slice()));
    assert!(v.liste.iter().all(|v| v.art == Vorschlagsart::Einheit));
    let v = am_ende(KRAN, "quantity neu [N*");
    assert_eq!((v.ersetzt.spalte, v.ersetzt.laenge), (15, 2));

    let v = am_ende(KRAN, "quantity neu [m] 0.. ");
    assert_eq!(v.ort, Vorschlagsort::Merkmale);
    assert!(texte(&v).contains(&"integer"));
    // Hinter `=` die Formel der Kurzform: Größen und Funktionen.
    let v = am_ende(KRAN, "quantity neu [m] 0.. = sq");
    assert_eq!(v.ort, Vorschlagsort::Formel);
    assert!(texte(&v).contains(&"sqrt"));
    // Im Namen, in der Beschreibung und im Kommentar schlägt der Kern nichts vor.
    for zeile in [
        "quantity ne",
        "quantity neu [m] 0.. \"Tr",
        "block X: A = h # und",
        "block Neuer Na",
    ] {
        let v = am_ende(KRAN, zeile);
        assert_eq!(v.ort, Vorschlagsort::Nichts, "{zeile}");
        assert!(v.liste.is_empty());
    }
}

#[test]
fn dateien_hinter_nutze_und_bausteine_genutzter_dateien() {
    let dateien: Dateien = [
        ("bibliothek/stufe.wn", STUFE),
        ("modell.wn", KETTE_GETEILT),
        ("anderes.wn", "quantity x [1] 0..\n"),
    ]
    .into_iter()
    .map(|(p, t)| (p.to_owned(), t.to_owned()))
    .collect();
    let v = nach(KETTE_GETEILT, Some(1), "import \"bib", &dateien);
    assert_eq!(v.ort, Vorschlagsort::Dateien);
    assert_eq!((v.ersetzt.spalte, v.ersetzt.laenge), (9, 3));
    assert_eq!(texte(&v), ["anderes.wn", "bibliothek/stufe.wn"]);

    // Der Baustein der genutzten Datei ist sichtbar, seine Größen stehen hinter dem Teil.
    let v = nach(KETTE_GETEILT, None, "part s3: ", &dateien);
    assert_eq!(texte(&v), ["Stufe"]);
    let v = nach(KETTE_GETEILT, None, "block X: n2 = s1.", &dateien);
    assert!(texte(&v).contains(&"sigHzul"));
    assert!(texte(&v).contains(&"sigH1"));
    let n = v.liste.iter().find(|v| v.text == "n").unwrap();
    assert_eq!(n.beschreibung.as_deref(), Some("Drehzahl des Ritzels"));
    assert_eq!(n.einheit.as_deref(), Some("1/s"));
    let herkunft = n.herkunft.as_ref().unwrap();
    assert_eq!(herkunft.datei, "bibliothek/stufe.wn");
    let v = nach(KETTE_GETEILT, None, "part s3: Stufe (", &dateien);
    assert_eq!(v.ort, Vorschlagsort::UebergabeInnen);
    assert!(texte(&v).contains(&"alpha"));
}

#[test]
fn vorschlaege_in_einer_datei_mit_fehlern() {
    // Die Zeile davor ist unlesbar, die Klammer der Formel offen.
    let basis = format!("{KRAN}\ngrosse kaputt [m]\nblock Y: A = = 2");
    let v = am_ende(&basis, "block X: sig = sqrt(F/");
    assert_eq!(v.ort, Vorschlagsort::Formel);
    assert_eq!(von_art(&v, Vorschlagsart::Groesse).len(), 38);
}

/// Zeitmaß des Auftrags: am Kran unter 5 ms, an der Kette mit 100 000 Blöcken nicht
/// langsamer als ein Lesen. Gemessen wird Verzeichnis und Vorschlag zusammen.
#[test]
fn zeitmass() {
    let dateien = Dateien::new();
    let zeile = KRAN
        .lines()
        .position(|z| z.starts_with("block Kosten"))
        .unwrap();
    let ort = Textort {
        zeile: zeile + 1,
        spalte: KRAN.lines().nth(zeile).unwrap().chars().count() + 1,
    };
    let beginn = Instant::now();
    let v = Verzeichnis::neu("kran.wn", KRAN, &dateien).vorschlaege(ort, &dateien);
    let kran = beginn.elapsed();
    assert!(!v.liste.is_empty());

    let n = 100_000;
    let mut text = String::new();
    for i in 0..=n {
        writeln!(text, "quantity x{i} [1] \"Glied {i}\"").unwrap();
    }
    for i in 1..=n {
        writeln!(text, "block Glied {i}: x{i} = x{} + 1", i - 1).unwrap();
    }
    text.push_str("block Letzter: x0 = x1/");
    let ort = Textort {
        zeile: text.lines().count(),
        spalte: 24,
    };
    let beginn = Instant::now();
    let modell = lies_modell(&text);
    let lesen = beginn.elapsed();
    assert!(modell.is_err(), "die letzte Zeile ist unfertig");
    let beginn = Instant::now();
    let verzeichnis = Verzeichnis::neu("kette.wn", &text, &dateien);
    let aufbau = beginn.elapsed();
    let beginn = Instant::now();
    let v = verzeichnis.vorschlaege(ort, &dateien);
    let vorschlag = beginn.elapsed();
    assert_eq!(v.liste.len(), n + 1 + 19);
    println!(
        "Kran {kran:?}; Kette: Lesen {lesen:?}, Verzeichnis {aufbau:?}, Vorschlag {vorschlag:?}"
    );
    if !cfg!(debug_assertions) {
        assert!(kran.as_millis() < 5, "Kran {kran:?}");
        assert!(
            aufbau + vorschlag <= lesen,
            "{aufbau:?} + {vorschlag:?} > {lesen:?}"
        );
    }
}

const BALKEN: &str = include_str!("../../modelle/balken.wn");

#[test]
fn argumente_eingebauter_funktionen() {
    use wirknetz_kern::signatur::Argumentart;
    // In `der(` nur die Verläufe, mit der Signatur und dem ersten Argument an der Marke.
    let v = am_ende(BALKEN, "block Neu: f = der(");
    assert_eq!(texte(&v), ["w", "phi", "M", "V"]);
    let s = v.signatur.as_ref().unwrap();
    assert_eq!((s.funktion.as_str(), s.form, s.argument), ("der", 0, 0));
    // Ein angefangenes Wort zählt nicht als Inhalt des Arguments.
    assert_eq!(
        texte(&am_ende(BALKEN, "block Neu: f = der(p")),
        ["w", "phi", "M", "V"]
    );
    // Zweites Argument von `der`: eine Ordnung, keine Namen.
    let v = am_ende(BALKEN, "block Neu: f = der(w, ");
    assert!(v.liste.is_empty());
    let s = v.signatur.unwrap();
    assert_eq!((s.form, s.argument), (1, 1));
    assert_eq!(s.formen[1].argumente[1].art, Argumentart::Ordnung);
    // In einem Ausdruck im Argument: wieder alles.
    let v = am_ende(BALKEN, "block Neu: f = der(w*");
    assert!(texte(&v).contains(&"L") && texte(&v).contains(&"sin"));
    // `max(`: Verläufe zuerst, dann alles andere.
    let v = am_ende(BALKEN, "block Neu: f = max(");
    assert_eq!(texte(&v)[..4], ["w", "phi", "M", "V"]);
    assert!(texte(&v).contains(&"L"));
    // Grenze eines Integrals: die Laufgröße zuerst.
    let v = am_ende(BALKEN, "block Neu: f = integral(q, ");
    assert_eq!(texte(&v)[0], "x");
    assert_eq!(v.signatur.unwrap().form, 1);
    // Außerhalb einer Klammer keine Signatur.
    assert!(
        am_ende(BALKEN, "block Neu: f = der(w) + ")
            .signatur
            .is_none()
    );
}
