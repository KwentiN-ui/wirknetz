//! M19 Teil 2b: Korrekturvorschläge zu Lesefehlern. Jede Korrektur wird angewendet und
//! geprüft, dass derselbe Fehler danach nicht mehr gemeldet wird.
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::collections::HashMap;

use wirknetz_kern::korrektur::{Anlegeort, Ersetzungsart, Korrektur};
use wirknetz_kern::lesen::{LeseFehler, lies_modell_alles_mit};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Stelle;
use wirknetz_kern::verzeichnis::Verzeichnis;

const KETTE: &str = include_str!("../../modelle/getriebe_kette.wn");
const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const KETTE_GETEILT: &str = include_str!("../../pruefung/modelle/kette_mit_nutze.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/bibliothek/stufe.wn");

type Dateien = HashMap<String, String>;

fn bibliothek() -> Dateien {
    [("bibliothek/stufe.wn", STUFE), ("bibliothek/welle.wn", "")]
        .into_iter()
        .map(|(p, t)| (p.to_owned(), t.to_owned()))
        .collect()
}

fn fehler(text: &str, dateien: &Dateien) -> Vec<LeseFehler> {
    lies_modell_alles_mit(text, dateien).fehler
}

/// Der Text mit der Ersetzung an der Stelle.
fn ersetzt(text: &str, stelle: Stelle, neu: &str) -> String {
    let mut zeilen: Vec<String> = text.split('\n').map(str::to_owned).collect();
    let zeile = zeilen.get_mut(stelle.zeile - 1).unwrap();
    let zeichen: Vec<char> = zeile.chars().collect();
    let (vor, ab) = zeichen.split_at(stelle.spalte - 1);
    let (_, nach) = ab.split_at(stelle.laenge);
    *zeile = vor
        .iter()
        .chain(neu.chars().collect::<Vec<_>>().iter())
        .chain(nach)
        .collect();
    zeilen.join("\n")
}

/// Der Text nach der Korrektur.
fn angewendet(text: &str, korrektur: &Korrektur, dateien: &Dateien) -> String {
    match korrektur {
        Korrektur::Ersetze {
            stelle, text: neu, ..
        } => ersetzt(text, *stelle, neu),
        Korrektur::ErsetzeAlle {
            stellen, text: neu, ..
        } => stellen
            .iter()
            .rev()
            .fold(text.to_owned(), |text, stelle| ersetzt(&text, *stelle, neu)),
        Korrektur::Anlegen { ort, text: neu } => {
            let mut quelltext = Quelltext::lies_mit(text, dateien);
            let ort = quelltext.einfuegeort(ort).unwrap();
            quelltext.fuege_ein(ort, neu).unwrap();
            quelltext.schreibe()
        }
        Korrektur::ZeileEntfernen { zeile } => text
            .split_inclusive('\n')
            .enumerate()
            .filter(|(nr, _)| nr + 1 != *zeile)
            .map(|(_, z)| z)
            .collect(),
        Korrektur::Aendere { aenderungen, .. } => {
            use wirknetz_kern::metadaten::Aenderung;
            // Erst die Ersetzungen (Stellen der gelesenen Datei), dann die Zeilen, von hinten.
            let mut text = text.to_owned();
            let mut ersetze: Vec<_> = aenderungen
                .iter()
                .filter_map(|a| match a {
                    Aenderung::Ersetze { stelle, text } => Some((*stelle, text.clone())),
                    Aenderung::ZeileEntfernen { .. } => None,
                })
                .collect();
            ersetze.sort_by_key(|(s, _)| (s.zeile, s.spalte));
            for (stelle, neu) in ersetze.into_iter().rev() {
                text = ersetzt(&text, stelle, &neu);
            }
            let weg: Vec<usize> = aenderungen
                .iter()
                .filter_map(|a| match a {
                    Aenderung::ZeileEntfernen { zeile } => Some(*zeile),
                    Aenderung::Ersetze { .. } => None,
                })
                .collect();
            text.split_inclusive('\n')
                .enumerate()
                .filter(|(nr, _)| !weg.contains(&(nr + 1)))
                .map(|(_, z)| z)
                .collect()
        }
    }
}

/// Die Korrekturen zum ersten Fehler des Texts. Prüft für jede, dass der Fehler (dieselbe
/// Ursache) nach ihr nicht mehr gemeldet wird, und gibt die Korrekturen und die Texte.
fn korrekturen(text: &str, dateien: &Dateien) -> Vec<(Korrektur, String)> {
    let alle = fehler(text, dateien);
    let erster = alle.first().unwrap();
    let liste = Verzeichnis::neu("modell.wn", text, dateien).korrekturen(erster, dateien);
    liste
        .into_iter()
        .map(|k| {
            let neu = angewendet(text, &k, dateien);
            let danach = fehler(&neu, dateien);
            assert!(
                !danach.iter().any(|f| f.ursache == erster.ursache),
                "{k:?} behebt {:?} nicht: {danach:?}",
                erster.ursache
            );
            (k, neu)
        })
        .collect()
}

fn ersetzungen(liste: &[(Korrektur, String)]) -> Vec<(Ersetzungsart, &str)> {
    liste
        .iter()
        .filter_map(|(k, _)| match k {
            Korrektur::Ersetze { art, text, .. } => Some((*art, text.as_str())),
            Korrektur::ErsetzeAlle { .. }
            | Korrektur::Anlegen { .. }
            | Korrektur::Aendere { .. }
            | Korrektur::ZeileEntfernen { .. } => None,
        })
        .collect()
}

fn anlegen(liste: &[(Korrektur, String)]) -> Option<(&Anlegeort, &str)> {
    liste.iter().find_map(|(k, _)| match k {
        Korrektur::Anlegen { ort, text } => Some((ort, text.as_str())),
        Korrektur::Ersetze { .. }
        | Korrektur::ErsetzeAlle { .. }
        | Korrektur::Aendere { .. }
        | Korrektur::ZeileEntfernen { .. } => None,
    })
}

/// Die Kette mit einer geänderten Zeile.
fn kette(alt: &str, neu: &str) -> String {
    assert!(KETTE.contains(alt));
    KETTE.replacen(alt, neu, 1)
}

const AEHNLICH: Ersetzungsart = Ersetzungsart::AehnlicherName;

#[test]
fn unbekannter_name_in_der_formel() {
    // Im Baustein: `sigHzull` statt `sigHzul`.
    let text = kette("sigH1 <= sigHzul", "sigH1 <= sigHzull");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "sigHzul")]);
    // Anlegen: hinter der letzten Größe des Bausteins, eingerückt.
    let (ort, zeile) = anlegen(&liste).unwrap();
    assert_eq!(
        ort,
        &Anlegeort::NachGroesse {
            name: "sigH2".to_owned(),
            baustein: Some("Stufe".to_owned())
        }
    );
    assert_eq!(zeile, "    quantity sigHzull [1] \"\"");
    let (_, neu) = liste.last().unwrap();
    let nach = neu
        .lines()
        .position(|z| z.contains("quantity sigH2"))
        .unwrap();
    assert_eq!(neu.lines().nth(nach + 1), Some(zeile));

    // Mehrere ähnliche: die ähnlichsten zuerst, höchstens drei.
    let text = format!("{KRAN}\nblock X: A = eta_X\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(
        ersetzungen(&liste),
        [
            (AEHNLICH, "eta_f"),
            (AEHNLICH, "eta_B"),
            (AEHNLICH, "eta_R")
        ]
    );
    let (ort, zeile) = anlegen(&liste).unwrap();
    assert_eq!(
        ort,
        &Anlegeort::NachGroesse {
            name: "preis".to_owned(),
            baustein: None
        }
    );
    assert_eq!(zeile, "quantity eta_X [1] \"\"");

    // Nichts Ähnliches: nur Anlegen.
    let text = format!("{KRAN}\nblock X: A = voellig_neu\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert!(ersetzungen(&liste).is_empty());
    assert!(anlegen(&liste).is_some());

    // Eine unbekannte Funktion: nur Funktionen, kein Anlegen.
    let text = format!("{KRAN}\nblock X: A = sqr(h)\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "sqrt")]);
    assert!(anlegen(&liste).is_none());
}

#[test]
fn unbekannter_name_im_pfad_und_in_listen() {
    // Das Glied hinter dem Teil: die Größen seines Bausteins, ähnlichste zuerst.
    let text = format!("{KETTE}\nblock X: n2 = s1.sigHzu\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(
        ersetzungen(&liste),
        [
            (AEHNLICH, "sigHzul"),
            (AEHNLICH, "sigH1"),
            (AEHNLICH, "sigH2")
        ]
    );
    assert!(anlegen(&liste).is_none(), "ein Pfad wird nicht angelegt");
    let Korrektur::Ersetze { stelle, .. } = &liste.first().unwrap().0 else {
        panic!()
    };
    assert_eq!((stelle.spalte, stelle.laenge), (18, 6), "nur das Glied");
    // Das Teil selbst.
    let text = format!("{KETTE}\nblock X: n2 = s3.n\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "s1"), (AEHNLICH, "s2")]);
    // Ein kurzer Name findet nur, was ein Zeichen entfernt ist, nicht alles mit `z`.
    let text = kette("u = z2/z1", "u = z3/z1");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "z1"), (AEHNLICH, "z2")]);

    // Waage, Katalogspalte und Punkt.
    for zeile in [
        "block X: balance eta_X | h",
        "variants Profil: eta_X\n  P1: 1",
        "point P: eta_X = 1",
    ] {
        let text = format!("{KRAN}\n{zeile}\n");
        let liste = korrekturen(&text, &Dateien::new());
        assert_eq!(
            ersetzungen(&liste).first(),
            Some(&(AEHNLICH, "eta_f")),
            "{zeile}"
        );
        // Im Kopf einer Tabelle erklärt sich die Größe selbst (mit Einheit): kein Anlegen.
        assert_eq!(
            anlegen(&liste).is_some(),
            !zeile.starts_with("variants"),
            "{zeile}"
        );
    }
    // Die Zeile eines Katalogs im Punkt und hinter `ist`.
    for zeile in [
        "point P: Werkstoff = S253",
        "cases Zuschlag:\n  if Werkstoff is S253: K = 1\n  else: K = 2",
    ] {
        let text = format!("{KRAN}\n{zeile}\n");
        let liste = korrekturen(&text, &Dateien::new());
        assert_eq!(
            ersetzungen(&liste),
            [(AEHNLICH, "S235"), (AEHNLICH, "S355")],
            "{zeile}"
        );
        assert!(anlegen(&liste).is_none());
    }
}

#[test]
fn zeilenanfang_dezimalkomma_und_ende() {
    let text = kette("quantity n2 ", "quantty n2 ");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::Zeilenanfang, "quantity")]
    );
    let liste = korrekturen(&format!("{KRAN}\nbolck X: A = h\n"), &Dateien::new());
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::Zeilenanfang, "block")]
    );

    // `2,5` in Formel, Bereich und Punkt.
    for (zeile, erwartet) in [
        ("block X: A = 2,5*h^2", "block X: A = 2.5*h^2"),
        (
            "quantity neu [m] 0,5..2 \"Neu\"",
            "quantity neu [m] 0.5..2 \"Neu\"",
        ),
        ("point P: Q = 2,5[kg]", "point P: Q = 2.5[kg]"),
    ] {
        let text = format!("{KRAN}\n{zeile}\n");
        let liste = korrekturen(&text, &Dateien::new());
        assert_eq!(
            ersetzungen(&liste),
            [(Ersetzungsart::Dezimalpunkt, ".")],
            "{zeile}"
        );
        let (_, neu) = liste.first().unwrap();
        assert_eq!(neu.lines().last(), Some(erwartet));
        assert!(fehler(neu, &Dateien::new()).is_empty(), "{zeile}");
    }
    // Das Komma von `min` und `max` ist keines.
    let text = format!("{KRAN}\nblock X: A = min(2,5) +\n");
    assert!(korrekturen(&text, &Dateien::new()).is_empty());

    // Fehlendes `ende`: hinter die letzte eingerückte Zeile des Bausteins.
    let text = KETTE.replacen("\nend\n", "\n", 1);
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::EndeErgaenzen, "end\n")]
    );
    assert_eq!(liste.first().unwrap().1, KETTE);
    // Am Ende der Datei, ohne Einrückung und ohne Zeilenende.
    let text = "quantity a [m]\ncomponent B\nquantity x [1]\nblock X: x = 1";
    let liste = korrekturen(text, &Dateien::new());
    assert_eq!(liste.first().unwrap().1, format!("{text}\nend"));
    // Ohne Einrückung vor der ersten Zeile, die im Baustein nicht stehen darf.
    let text = "quantity a [m]\ncomponent B\nquantity x [1]\n\n# Daten\ndata D: a\n";
    let liste = korrekturen(text, &Dateien::new());
    assert_eq!(
        liste.first().unwrap().1,
        "quantity a [m]\ncomponent B\nquantity x [1]\nend\n\n# Daten\ndata D: a\n"
    );
}

#[test]
fn baustein_uebergaben_und_datei() {
    // Unbekannter Baustein hinter `teil x:`.
    let text = format!("{KETTE}\npart s3: Stuffe (n = n2)\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "Stufe")]);
    assert!(anlegen(&liste).is_none());

    // Übergabe an eine Größe, die der Baustein nicht hat.
    let text = format!("{KETTE}\npart s3: Stufe (alfa = alpha)\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "alpha")]);
    assert!(anlegen(&liste).is_none(), "im Baustein wird nicht angelegt");

    // Übergabe von einer Größe, die es außen nicht gibt.
    let text = format!("{KETTE}\npart s3: Stufe (n = n3)\n");
    let liste = korrekturen(&text, &Dateien::new());
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "n2")]);
    let (ort, zeile) = anlegen(&liste).unwrap();
    assert_eq!(
        ort,
        &Anlegeort::NachGroesse {
            name: "n2".to_owned(),
            baustein: None
        }
    );
    assert_eq!(zeile, "quantity n3 [1] \"\"");

    // Unbekannte Datei hinter `nutze`; auch der Baustein der genutzten Datei ist gültig.
    let dateien = bibliothek();
    let text = KETTE_GETEILT.replacen("bibliothek/stufe.wn", "bibliotek/stufe.w", 1);
    let liste = korrekturen(&text, &dateien);
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::Datei, "bibliothek/stufe.wn")]
    );
    assert_eq!(liste.first().unwrap().1, KETTE_GETEILT);
    let text = format!("{KETTE_GETEILT}\npart s3: Stuffe (n = n2)\n");
    let liste = korrekturen(&text, &dateien);
    assert_eq!(ersetzungen(&liste), [(AEHNLICH, "Stufe")]);
}

#[test]
fn nichts_zu_folgefehlern_und_fremden_dateien() {
    // Die Größe steht da, ist aber unlesbar: nicht noch einmal anlegen.
    let text = "quantity a [m]\nquantity b m\nblock X: a = b\n";
    let alle = fehler(text, &Dateien::new());
    let folge = alle.get(1).unwrap();
    let v = Verzeichnis::neu("modell.wn", text, &Dateien::new());
    assert!(
        v.korrekturen(folge, &Dateien::new()).is_empty(),
        "{folge:?}"
    );
    // Ohne Vorschlag: ein Fehler, zu dem der Kern nichts weiß.
    assert!(
        v.korrekturen(alle.first().unwrap(), &Dateien::new())
            .is_empty()
    );
}

/// Korrekturen, die aus der Art des Fehlers und seiner Zeile folgen: Jede behebt den
/// Fehler (geprüft in [`korrekturen`]); erwartet ist der Text danach.
#[test]
fn korrekturen_aus_der_zeile() {
    const AB: &str = "quantity a [m] \"x\"\nquantity b [m] \"y\"\n";
    let faelle: [(String, &str); 14] = [
        ("quantity a [] \"x\"".into(), "quantity a [1] \"x\""),
        ("quantity a [m] \"x".into(), "quantity a [m] \"x\""),
        (
            "quantity a [m] Kraft am Rad".into(),
            "quantity a [m] \"Kraft am Rad\"",
        ),
        (format!("{AB}block B a = 2*b"), "block B: a = 2*b"),
        (format!("{AB}point P a = 2[m]"), "point P: a = 2[m]"),
        (format!("{AB}block B: a = (2*b"), "block B: a = (2*b)"),
        (format!("{AB}block B: a = 2×b·b"), "block B: a = 2*b*b"),
        (format!("{AB}block B: a = b²"), "block B: a = b^2"),
        (format!("{AB}block B: a ≤ b"), "block B: a <= b"),
        (
            "quantity a [m] 5..1 \"x\"".into(),
            "quantity a [m] 1..5 \"x\"",
        ),
        (
            "quantity ga\u{308} [m] \"x\"".into(),
            "quantity gä [m] \"x\"",
        ),
        ("größe a [m] \"x\"".into(), "quantity a [m] \"x\""),
        (
            format!("{AB}block B: a = b\nquestion Q\n  known b = 2[m]\n  find a"),
            "  find a\nend",
        ),
        (
            format!("{AB}block B: a = b\nquestion Q\n  bekannt b = 2[m]\n  find a\nend"),
            "  known b = 2[m]",
        ),
    ];
    for (text, erwartet) in &faelle {
        let liste = korrekturen(text, &Dateien::new());
        assert!(
            liste.iter().any(|(_, neu)| neu.contains(erwartet)),
            "{text:?}: keine Korrektur ergibt {erwartet:?}: {liste:?}"
        );
    }
    // Altes Schlüsselwort, das auch ein ähnlicher Name wäre: nur einmal.
    let liste = korrekturen("quantity a [m] \"x\"\npunkt P: a = 2[m]\n", &Dateien::new());
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::Zeilenanfang, "point")]
    );
    // `end` außerhalb eines Bausteins: die Zeile entfernen.
    let liste = korrekturen("quantity a [m] \"x\"\nend\n", &Dateien::new());
    assert!(matches!(
        liste.first(),
        Some((Korrektur::ZeileEntfernen { zeile: 2 }, _))
    ));
    // `\\` im Pfad.
    let liste = korrekturen("import \"bibliothek\\stufe.wn\": *\n", &bibliothek());
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::Schreibweise, "bibliothek/stufe.wn")]
    );
}

/// Die alten Wörter `choice`, `catalog` und `pick` sind fort; ein Klick schreibt sie als
/// Variantentabelle beziehungsweise `known` um, und danach liest sich der Text.
#[test]
fn alte_tabellenwoerter_werden_zu_variants() {
    let leer = Dateien::new();
    let text = "quantity a [1]\nchoice Lager: fest, \"6204\"\npoint P: Lager = fest, a = 1\n";
    let liste = korrekturen(text, &leer);
    let (_, neu) = liste.first().unwrap();
    assert_eq!(
        neu,
        "quantity a [1]\nvariants Lager\n    fest\n    \"6204\"\npoint P: Lager = fest, a = 1\n"
    );
    assert!(fehler(neu, &leer).is_empty(), "{:?}", fehler(neu, &leer));

    let text = "\ncatalog W: a [1]\n    x: 1\n    y: 2\npoint P: W = x\n";
    let liste = korrekturen(text, &leer);
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::Zeilenanfang, "variants")]
    );
    let (_, neu) = liste.first().unwrap();
    assert!(fehler(neu, &leer).is_empty(), "{:?}", fehler(neu, &leer));

    let text = "\n\
                quantity b [1]\n\
                variants W: a [1]\n\
                \x20   x: 1\n\
                \x20   y: 2\n\
                block B: b = 2*a\n\
                \n\
                question F\n\
                \x20   pick W = y\n\
                \x20   find b\n\
                end\n\
";
    let liste = korrekturen(text, &leer);
    assert_eq!(
        ersetzungen(&liste),
        [(Ersetzungsart::Zeilenanfang, "known")]
    );
    let (_, neu) = liste.first().unwrap();
    assert!(neu.contains("    known W = y\n"), "{neu}");
    assert!(fehler(neu, &leer).is_empty(), "{:?}", fehler(neu, &leer));
}

/// Teil 1 (R1): Eine `quantity`-Zeile für eine Größe, die der Kopf einer Tabelle erklärt, ist
/// ein Lesefehler (zweisprachig, mit Stelle); ein Klick schiebt Beschreibung und Bereich in
/// den Kopf, bei mehreren Größen auch für die ganze Datei.
#[test]
fn quantity_zeile_einer_kopfgroesse_wird_in_den_kopf_geschoben() {
    use wirknetz_kern::LeseUrsache;
    let leer = Dateien::new();
    let text = "quantity E [GPa] 0.. \"Elastizität\"\nquantity Re [MPa] \"Streckgrenze\"\n\
                variants W: E [GPa], Re [MPa]\n    S235: 210, 235\n";
    let alle = fehler(text, &leer);
    assert_eq!(alle.len(), 2, "{alle:?}");
    let erster = &alle[0];
    assert!(
        matches!(&erster.ursache, LeseUrsache::GroesseImKopf { name } if name == "E"),
        "{erster:?}"
    );
    assert_eq!((erster.stelle.zeile, erster.stelle.spalte), (1, 10));
    let satz = erster.ursache.to_string();
    assert!(satz.contains("quantity"), "{satz}");
    // Der Klick auf den ersten Fehler: eine Größe; dazu die Korrektur für die ganze Datei.
    let liste = korrekturen(text, &leer);
    assert!(liste.len() >= 2, "{liste:?}");
    let (_, einzeln) = &liste[0];
    assert!(
        einzeln.contains("variants W: E [GPa] 0.. \"Elastizität\", Re [MPa]\n"),
        "{einzeln}"
    );
    assert!(!einzeln.contains("quantity E"), "{einzeln}");
    let (_, ganz) = liste.last().unwrap();
    assert!(
        ganz.contains("variants W: E [GPa] 0.. \"Elastizität\", Re [MPa] \"Streckgrenze\"\n"),
        "{ganz}"
    );
    assert!(fehler(ganz, &leer).is_empty(), "{:?}", fehler(ganz, &leer));
}

/// R5: Dasselbe für einen Verlauf: Die Beschreibung wandert in den Kopf, `(x)` bleibt, die
/// Datei liest danach ohne Meldung.
#[test]
fn quantity_zeile_eines_verlaufs_wird_in_den_kopf_geschoben() {
    let leer = Dateien::new();
    let text = "domain x [m] 0..2[m]\nquantity q(x) [N/m] \"Streckenlast\"\n\
                variants Last: q(x) [N/m]\n    flach: 10\n    rampe: 10[N/m]*x/1[m]\n";
    assert_eq!(fehler(text, &leer).len(), 1, "{:?}", fehler(text, &leer));
    let liste = korrekturen(text, &leer);
    let (_, neu) = liste.first().unwrap();
    assert!(
        neu.contains("variants Last: q(x) [N/m] \"Streckenlast\"\n"),
        "{neu}"
    );
    assert!(!neu.contains("quantity q"), "{neu}");
    assert!(fehler(neu, &leer).is_empty(), "{:?}", fehler(neu, &leer));
}
