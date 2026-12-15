//! Befehle aus dem Bild einer Ebene (GUI Scheibe 2): Vertrag zwischen Oberfläche, Dienst und
//! Kern. Jeder Befehl ist ein Stand; abgelehnt wird, was einen eigenen Fehler ergäbe.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{
    BausteinName, Befehl, BefehlAnfrage, Befehlsergebnis, Blockstufe, DateiPfad, EbenenAnfrage,
    Ebenenelement, Ebeneninhalt, Ebenenwahl, Groessenangaben, Laufrolle,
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

const MODELL: &str = "quantity F [N] 0.. \"Kraft\"\nquantity A [mm^2] 0.. \"Fläche\"\nquantity sig [MPa] \"Spannung\"\n\nblock Spannung: sig = F/A\n";

const BIB: &str = "component Lager\n    port Fr [N] \"Radialkraft\"\n    quantity C [N] \"Tragzahl\"\n    block Lebensdauer: depends Fr, C\nend\n";
const NUTZER: &str = "import \"lager.wn\": *\n\nquantity F [N]\npart A: Lager (Fr = F)\n";

fn ordner() -> (Ordner, Speicher) {
    let s = Speicher::default();
    let ord = Ordner::neu(
        [
            (p("m.wn"), Quelle::Text(MODELL.to_owned())),
            (p("lager.wn"), Quelle::Text(BIB.to_owned())),
            (p("nutzer.wn"), Quelle::Text(NUTZER.to_owned())),
        ],
        Box::new(s.clone()),
    );
    (ord, s)
}

fn befehl(ord: &Ordner, datei: &str, ebene: Ebenenwahl, b: Befehl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p(datei),
        ebene,
        stand: ord.stand(),
        befehl: b,
        nur_vorschau: false,
    })
    .unwrap()
}

fn text(ord: &Ordner, datei: &str) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage { datei: p(datei) })
        .unwrap()
        .text
}

fn angaben(name: &str) -> Groessenangaben {
    Groessenangaben {
        name: name.to_owned(),
        einheit: "kW".to_owned(),
        bereich: String::new(),
        beschreibung: "Leistung".to_owned(),
        anschluss: false,
        lauf: Laufrolle::Keine,
        menge: None,
    }
}

#[test]
fn leerer_block_anlegen_und_verbinden() {
    let (ord, _) = ordner();
    // „+ Block“ ohne Auswahl: ein leerer Block; eine Linie gibt ihm die erste Größe.
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::BlockAnlegen {
            name: String::new(),
            groessen: Vec::new(),
        },
    );
    let Befehlsergebnis::Gespeichert { waehle, .. } = erg else {
        panic!("{erg:?}");
    };
    assert_eq!(waehle.as_deref(), Some("block:Zusammenhang"));
    // Die Zeilen ohne die Spalten des Formatierers.
    let zeilen = |ord| -> Vec<String> {
        text(ord, "m.wn")
            .lines()
            .map(|z| z.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    };
    assert!(
        zeilen(&ord).contains(&"block Zusammenhang: depends".to_owned()),
        "{:?}",
        zeilen(&ord)
    );
    befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Verbinden {
            block: "Zusammenhang".to_owned(),
            groesse: "A".to_owned(),
            loesen: false,
        },
    );
    assert!(
        zeilen(&ord).contains(&"block Zusammenhang: depends A".to_owned()),
        "{:?}",
        zeilen(&ord)
    );
}

#[test]
fn groesse_und_block_anlegen_verbinden_heben() {
    let (ord, _) = ordner();
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAnlegen {
            angaben: Groessenangaben {
                bereich: "0..".to_owned(),
                ..angaben("F")
            },
        },
    );
    // Der Name F ist vergeben: F2.
    let Befehlsergebnis::Gespeichert { waehle, .. } = erg else {
        panic!("{erg:?}");
    };
    assert_eq!(waehle.as_deref(), Some("groesse:F2"));
    let t = text(&ord, "m.wn");
    assert!(t.contains("quantity F2") && t.contains("[kW]"), "{t}");
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::BlockAnlegen {
            name: String::new(),
            groessen: vec!["F".to_owned(), "F2".to_owned()],
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert!(text(&ord, "m.wn").contains("block Zusammenhang F F2: depends F, F2"));
    befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Verbinden {
            block: "Zusammenhang F F2".to_owned(),
            groesse: "A".to_owned(),
            loesen: false,
        },
    );
    assert!(text(&ord, "m.wn").contains("depends F, F2, A"));
    // Eine Formel nimmt keine Größe per Linie an.
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Verbinden {
            block: "Spannung".to_owned(),
            groesse: "F2".to_owned(),
            loesen: false,
        },
    );
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
    befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Inhalt {
            block: "Zusammenhang F F2".to_owned(),
            stufe: Blockstufe::Staerke(vec![
                ("F".to_owned(), 1.0),
                ("F2".to_owned(), -0.5),
                ("A".to_owned(), 2.0),
            ]),
        },
    );
    assert!(text(&ord, "m.wn").contains("block Zusammenhang F F2: scaling F * F2^-0.5 * A^2"));
    // Eine Formel mit unbekanntem Namen wird abgelehnt, die Datei bleibt.
    let vorher = text(&ord, "m.wn");
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Inhalt {
            block: "Zusammenhang F F2".to_owned(),
            stufe: Blockstufe::Text("F = gibtsnicht * 2".to_owned()),
        },
    );
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
    assert_eq!(text(&ord, "m.wn"), vorher);
}

#[test]
fn im_baustein_aendern_umbenennen_entfernen() {
    let (ord, _) = ordner();
    let lager = || Ebenenwahl::Baustein(BausteinName::neu("Lager"));
    let mut a = angaben("C");
    a.einheit = "kN".to_owned();
    a.beschreibung = "Dynamische Tragzahl".to_owned();
    let erg = befehl(
        &ord,
        "lager.wn",
        lager(),
        Befehl::GroesseAendern {
            name: "C".to_owned(),
            angaben: a,
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert!(
        text(&ord, "lager.wn").contains("    quantity C [kN] \"Dynamische Tragzahl\""),
        "{}",
        text(&ord, "lager.wn")
    );
    // Umbenennen über Dateien: die Übergabe im Nutzer zieht mit.
    let erg = befehl(
        &ord,
        "lager.wn",
        lager(),
        Befehl::Umbenennen {
            element: "groesse:Fr".to_owned(),
            neu: "F_r".to_owned(),
        },
    );
    let Befehlsergebnis::Gespeichert { aenderungen, .. } = erg else {
        panic!("{erg:?}");
    };
    assert_eq!(aenderungen.len(), 2);
    assert!(text(&ord, "nutzer.wn").contains("part A: Lager (F_r = F)"));
    // Rückgängig nimmt beide Dateien in einem Zug zurück.
    let erg = befehl(
        &ord,
        "lager.wn",
        lager(),
        Befehl::Zuruecksetzen(aenderungen),
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert_eq!(text(&ord, "nutzer.wn"), NUTZER);
    assert!(text(&ord, "lager.wn").contains("port Fr"));
    // Entfernen im Baustein.
    befehl(
        &ord,
        "lager.wn",
        lager(),
        Befehl::Entfernen(vec!["block:Lebensdauer".to_owned()]),
    );
    assert!(!text(&ord, "lager.wn").contains("Lebensdauer"));
}

#[test]
fn mehrere_in_einem_stand() {
    let (ord, _) = ordner();
    let vorher = ord.stand();
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Mehrere(vec![
            Befehl::GroesseAnlegen {
                angaben: angaben("P"),
            },
            Befehl::GroesseAnlegen {
                angaben: angaben("Q"),
            },
        ]),
    );
    let Befehlsergebnis::Gespeichert {
        aenderungen,
        waehle,
        ..
    } = erg
    else {
        panic!("{erg:?}");
    };
    assert_eq!(aenderungen.len(), 1);
    assert_eq!(waehle.as_deref(), Some("groesse:Q"));
    assert_eq!(ord.stand(), vorher.naechster());
    let t = text(&ord, "m.wn");
    assert!(t.contains("quantity P") && t.contains("quantity Q"), "{t}");
}

#[test]
fn veraltet_und_nur_lesen() {
    let (ord, _) = ordner();
    let erg = ord
        .befehl(&BefehlAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            stand: protokoll::Ordnerstand::ANFANG.naechster(),
            befehl: Befehl::Entfernen(vec!["groesse:F".to_owned()]),
            nur_vorschau: false,
        })
        .unwrap();
    assert!(matches!(erg, Befehlsergebnis::Veraltet { .. }), "{erg:?}");
}

#[test]
fn ablehnung_mit_vorschlag_und_senken_der_formel() {
    let (ord, _) = ordner();
    let o = Ebenenwahl::Oberste;
    // Entfernen einer benutzten Größe nennt den Block und schlägt vor, ihn mitzunehmen.
    let erg = befehl(
        &ord,
        "m.wn",
        o.clone(),
        Befehl::Entfernen(vec!["groesse:A".to_owned()]),
    );
    let Befehlsergebnis::Abgelehnt {
        grund,
        vorschlaege,
        zeige,
        ..
    } = erg
    else {
        panic!("{erg:?}");
    };
    assert_eq!(grund, "A wird in Spannung benutzt.");
    assert_eq!(zeige, vec!["block:Spannung".to_owned()]);
    let erg = befehl(&ord, "m.wn", o.clone(), vorschlaege[0].befehl.clone());
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert!(!text(&ord, "m.wn").contains("Spannung:"));
    assert!(!text(&ord, "m.wn").contains("quantity A"));

    // Eine Formel mit unbekannter Größe: Vorschlag, sie anzulegen, in einem Stand.
    let (ord, _) = ordner();
    let erg = befehl(
        &ord,
        "m.wn",
        o.clone(),
        Befehl::Inhalt {
            block: "Spannung".to_owned(),
            stufe: Blockstufe::Text("sig = k*F/A".to_owned()),
        },
    );
    let Befehlsergebnis::Abgelehnt { vorschlaege, .. } = erg else {
        panic!("{erg:?}");
    };
    assert_eq!(vorschlaege[0].text, "Größe k anlegen");
    // Englisch derselbe Vorschlag: Der Name kommt aus der Art des Fehlers, nicht aus dem Satz.
    let englisch = wirknetz_sprache::mit(wirknetz_sprache::Sprache::En, || {
        befehl(
            &ord,
            "m.wn",
            o.clone(),
            Befehl::Inhalt {
                block: "Spannung".to_owned(),
                stufe: Blockstufe::Text("sig = k*F/A".to_owned()),
            },
        )
    });
    let Befehlsergebnis::Abgelehnt {
        grund,
        vorschlaege: englische,
        ..
    } = englisch
    else {
        panic!("{englisch:?}");
    };
    assert!(grund.contains("quantity \"k\" is not defined"), "{grund}");
    assert_eq!(englische.len(), 1, "{englische:?}");
    let erg = befehl(&ord, "m.wn", o.clone(), vorschlaege[0].befehl.clone());
    let Befehlsergebnis::Gespeichert { aenderungen, .. } = erg else {
        panic!("{erg:?}");
    };
    assert_eq!(aenderungen.len(), 1);
    assert!(text(&ord, "m.wn").contains("quantity k"));
    assert!(text(&ord, "m.wn").contains("block Spannung: sig = k*F/A"));

    // Senken der Formel zur Abhängigkeit: die Größen kommen aus dem Block.
    let erg = befehl(
        &ord,
        "m.wn",
        o,
        Befehl::Inhalt {
            block: "Spannung".to_owned(),
            stufe: Blockstufe::Abhaengigkeit(Vec::new()),
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    assert!(t.contains("block Spannung: depends "), "{t}");
    for g in ["sig", "k", "F", "A"] {
        assert!(
            t.lines()
                .any(|l| l.starts_with("block Spannung") && l.contains(g)),
            "{t}"
        );
    }
}

#[test]
fn nachweis_heisst_nach_der_beschreibung() {
    let (ord, _) = ordner();
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::NachweisAnlegen {
            name: String::new(),
            links: "sig".to_owned(),
            rechts: "180".to_owned(),
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert!(
        text(&ord, "m.wn").contains("block Nachweis Spannung: sig <= 180"),
        "{}",
        text(&ord, "m.wn")
    );
}

#[test]
fn zusammenfassen_mit_vorschau_und_aufloesen() {
    let (ord, _) = ordner();
    let vorher = text(&ord, "m.wn");
    let b = Befehl::Zusammenfassen {
        elemente: vec!["block:Spannung".into(), "groesse:sig".into()],
        baustein: String::new(),
        teil: String::new(),
    };
    let erg = ord
        .befehl(&BefehlAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            stand: ord.stand(),
            befehl: b.clone(),
            nur_vorschau: true,
        })
        .unwrap();
    let Befehlsergebnis::Vorschau {
        hinweis, dateien, ..
    } = erg
    else {
        panic!("{erg:?}");
    };
    assert!(hinweis.contains("Baustein"), "{hinweis}");
    assert_eq!(dateien, vec![p("m.wn")]);
    assert_eq!(text(&ord, "m.wn"), vorher, "Vorschau speichert nichts");

    let erg = befehl(&ord, "m.wn", Ebenenwahl::Oberste, b);
    let Befehlsergebnis::Gespeichert { waehle, .. } = erg else {
        panic!("{erg:?}");
    };
    let teil = waehle.unwrap();
    let t = text(&ord, "m.wn");
    assert!(t.contains("component ") && t.contains("part "), "{t}");

    let name = teil.strip_prefix("teil:").unwrap().to_owned();
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Aufloesen { teil: name },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    assert!(t.contains("block Spannung") && !t.contains("part "), "{t}");
}

#[test]
fn symbol_setzen_und_am_teil_sehen() {
    let (ord, _) = ordner();
    let bild = protokoll::Symbolbild {
        formen: vec![
            protokoll::Symbolform::Rechteck {
                von: (-80, -40),
                bis: (80, 40),
                gefuellt: false,
            },
            protokoll::Symbolform::Text {
                mitte: (0, 0),
                hoehe: 30,
                inhalt: "{name}".into(),
                stuecke: Vec::new(),
            },
        ],
        plaetze: Vec::new(),
    };
    let erg = befehl(
        &ord,
        "lager.wn",
        Ebenenwahl::Baustein(protokoll::BausteinName::neu("Lager")),
        Befehl::Symbol(bild),
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "lager.wn");
    assert!(
        t.contains("symbol: [") && t.contains("text(0, 0, 30, \"{name}\")"),
        "{t}"
    );
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("nutzer.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let Ebeneninhalt::Lage(l) = bild.inhalt else {
        panic!("keine Lage");
    };
    let symbol = l
        .knoten
        .iter()
        .find_map(|k| match &k.element {
            Ebenenelement::Teil { symbol, .. } => symbol.clone(),
            _ => None,
        })
        .expect("Teil mit Symbol");
    assert_eq!(symbol.formen.len(), 2);
    assert!(matches!(
        symbol.formen.get(1),
        Some(protokoll::Symbolform::Text { stuecke, .. }) if stuecke == &vec![protokoll::Symboltextstueck::Name]
    ));
    // Außerhalb des Felds: abgelehnt, nichts geändert.
    let erg = befehl(
        &ord,
        "lager.wn",
        Ebenenwahl::Baustein(protokoll::BausteinName::neu("Lager")),
        Befehl::Symbol(protokoll::Symbolbild {
            formen: vec![protokoll::Symbolform::Linie {
                punkte: vec![(0, 0), (150, 0)],
            }],
            plaetze: Vec::new(),
        }),
    );
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
}

/// Laufgröße und Verläufe aus dem Bild: anlegen, im Bild mit ihrer Rolle sehen, die Grenzen
/// ändern, ohne dass die Rolle verloren geht.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "ein Ablauf: anlegen, ablehnen, ändern, im Bild sehen, Startwert"
)]
fn laufgroesse_und_verlaeufe_anlegen_und_aendern() {
    let (ord, _) = ordner();
    let mut lauf = angaben("t");
    lauf.einheit = "s".to_owned();
    lauf.beschreibung = "Zeit".to_owned();
    lauf.lauf = Laufrolle::Laufgroesse {
        von: "0".to_owned(),
        bis: "10".to_owned(),
    };
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAnlegen {
            angaben: lauf.clone(),
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    for name in ["x", "v"] {
        let mut feld = angaben(name);
        feld.einheit = if name == "x" { "m" } else { "m/s" }.to_owned();
        feld.lauf = Laufrolle::Verlauf {
            lauf: "t".to_owned(),
        };
        let erg = befehl(
            &ord,
            "m.wn",
            Ebenenwahl::Oberste,
            Befehl::GroesseAnlegen { angaben: feld },
        );
        assert!(
            matches!(erg, Befehlsergebnis::Gespeichert { .. }),
            "{erg:?}"
        );
    }
    let t = text(&ord, "m.wn");
    assert!(t.contains("domain   t"), "{t}");
    assert!(t.contains("quantity x(t)"), "{t}");
    // Ohne Grenzen keine Laufgröße.
    let mut ohne = lauf.clone();
    ohne.name = "y".to_owned();
    ohne.lauf = Laufrolle::Laufgroesse {
        von: String::new(),
        bis: "1".to_owned(),
    };
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAnlegen { angaben: ohne },
    );
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
    // Grenze ändern: bleibt Laufgröße; Verläufe bleiben Verläufe.
    lauf.lauf = Laufrolle::Laufgroesse {
        von: "0".to_owned(),
        bis: "20".to_owned(),
    };
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAendern {
            name: "t".to_owned(),
            angaben: lauf,
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let Ebeneninhalt::Lage(l) = bild.inhalt else {
        panic!("keine Lage");
    };
    let rolle = |name: &str| {
        l.knoten
            .iter()
            .find_map(|k| match &k.element {
                Ebenenelement::Groesse(g) if g.name.als_str() == name => Some(g.lauf.clone()),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(
        rolle("t"),
        Laufrolle::Laufgroesse {
            von: "0".to_owned(),
            bis: "20".to_owned()
        }
    );
    assert_eq!(
        rolle("x"),
        Laufrolle::Verlauf {
            lauf: "t".to_owned()
        }
    );
    assert_eq!(rolle("F"), Laufrolle::Keine);
    // Randbedingung eines Verlaufs mit neuer Größe: die Kurzform `quantity v0 [m/s] = v(0)`
    // in einem Schritt; ist v0 vergeben, nimmt der Dienst den nächsten freien Namen.
    let mut v0 = angaben("v0");
    v0.einheit = "m/s".to_owned();
    let rand = |ordnung: u8, rechts: &str, neu: Option<protokoll::Groessenangaben>| {
        Befehl::RandbedingungAnlegen {
            feld: "v".to_owned(),
            ordnung,
            stelle: "0".to_owned(),
            rechts: rechts.to_owned(),
            neu,
        }
    };
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        rand(0, "v0", Some(v0.clone())),
    );
    assert!(
        matches!(&erg, Befehlsergebnis::Gespeichert { waehle: Some(w), .. } if w == "groesse:v"),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    assert!(
        t.lines()
            .any(|z| z.starts_with("quantity v0") && z.contains("[m/s]") && z.contains("= v(0)")),
        "{t}"
    );
    assert!(!t.contains("block Rand"), "{t}");
    // Das Bild nennt die Größe als Randbedingung von v.
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let Ebeneninhalt::Lage(l) = bild.inhalt else {
        panic!("keine Lage");
    };
    let raender: Vec<String> = l
        .knoten
        .iter()
        .filter_map(|k| match &k.element {
            Ebenenelement::Groesse(g)
                if g.randbedingung_fuer.iter().any(|f| f.als_str() == "v") =>
            {
                Some(g.name.to_string())
            }
            _ => None,
        })
        .collect();
    assert_eq!(raender, vec!["v0".to_owned()]);
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        rand(0, "v0", Some(v0.clone())),
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    assert!(
        t.lines()
            .any(|z| z.starts_with("quantity v02") && z.contains("= v(0)")),
        "{t}"
    );
    // Eine Ableitung mit vorhandener Größe rechts: kein neuer Name.
    let erg = befehl(&ord, "m.wn", Ebenenwahl::Oberste, rand(2, "0[m/s^3]", None));
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    assert!(t.contains("der(v, 2)(0) = 0[m/s^3]"), "{t}");
    // Ohne rechte Seite abgelehnt.
    let erg = befehl(&ord, "m.wn", Ebenenwahl::Oberste, rand(0, " ", None));
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
}

/// Den ganzen Text eines Blocks ersetzen (Stufentabelle aus dem Bild) und die Wertemenge
/// einer Größe ändern: Die Oberfläche schreibt, was es dafür in den Formularen nicht gibt.
#[test]
fn blocktext_und_wertemenge() {
    let (ord, _) = ordner();
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Blocktext {
            block: "Spannung".to_owned(),
            text: "steps Stufe: sig over F\n    upto 10: 1\n    upto 20: 2".to_owned(),
        },
    );
    let Befehlsergebnis::Gespeichert { waehle, .. } = &erg else {
        panic!("{erg:?}");
    };
    assert_eq!(waehle.as_deref(), Some("block:Stufe"));
    let t = text(&ord, "m.wn");
    assert!(
        t.contains("steps Stufe: sig over F\n    upto 10: 1\n"),
        "{t}"
    );
    assert!(!t.contains("block Spannung"), "{t}");

    let mut a = angaben("A");
    a.einheit = "mm^2".to_owned();
    a.beschreibung = "Fläche".to_owned();
    a.menge = Some(protokoll::Wertemenge::Liste(vec![1.0, 2.0, 5.0]));
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAendern {
            name: "A".to_owned(),
            angaben: a,
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    assert!(t.contains("from 1, 2, 5"), "{t}");
}

/// Ein Bewegungsmodell nur aus Befehlen des Bilds: Die Laufgröße darf eine Grenze nennen,
/// die es noch nicht gibt (sie entsteht mit), und Blöcke mit Verläufen entstehen mit einer
/// Formel, benannt nach der Beschreibung ihrer ersten Größe.
#[test]
fn verlaeufe_aus_dem_bild() {
    let s = Speicher::default();
    let ord = Ordner::neu(
        [(p("b.wn"), Quelle::Text(String::new()))],
        Box::new(s.clone()),
    );
    let groesse =
        |name: &str, einheit: &str, beschreibung: &str, lauf: Laufrolle| Befehl::GroesseAnlegen {
            angaben: Groessenangaben {
                name: name.to_owned(),
                einheit: einheit.to_owned(),
                bereich: String::new(),
                beschreibung: beschreibung.to_owned(),
                anschluss: false,
                lauf,
                menge: None,
            },
        };
    let feld = || Laufrolle::Verlauf {
        lauf: "t".to_owned(),
    };
    for b in [
        groesse(
            "t",
            "s",
            "Zeit",
            Laufrolle::Laufgroesse {
                von: "0".to_owned(),
                bis: "t_max".to_owned(),
            },
        ),
        groesse("x", "m", "Ort", feld()),
        groesse("v", "m/s", "Geschwindigkeit", feld()),
        Befehl::FormelblockAnlegen {
            name: String::new(),
            formel: "v = der(x)".to_owned(),
        },
    ] {
        let erg = befehl(&ord, "b.wn", Ebenenwahl::Oberste, b);
        assert!(
            matches!(erg, Befehlsergebnis::Gespeichert { .. }),
            "{erg:?}\n{}",
            text(&ord, "b.wn")
        );
    }
    let t = text(&ord, "b.wn");
    assert!(t.contains("quantity t_max"), "{t}");
    assert!(t.contains("block Geschwindigkeit: v = der(x)"), "{t}");
}

/// Eine Auswahl aus dem Blockeditor anlegen und als Text zum Katalog umschreiben; eine
/// Größe aus den Eigenschaften als Spalte dazunehmen; ein falscher Kopf wird abgelehnt.
#[test]
fn auswahl_im_blockeditor() {
    let (ord, _) = ordner();
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Katalog(protokoll::Katalogaenderung::Neu {
            name: "Werkstoff".to_owned(),
            spalten: Vec::new(),
        }),
    );
    let Befehlsergebnis::Gespeichert { waehle, .. } = &erg else {
        panic!("{erg:?}");
    };
    assert_eq!(waehle.as_deref(), Some("auswahl:Werkstoff"));

    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Auswahltext {
            auswahl: "Werkstoff".to_owned(),
            text: "block Werkstoff: sig = 1".to_owned(),
        },
    );
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");

    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Auswahltext {
            auswahl: "Werkstoff".to_owned(),
            text: "variants Stahl: Re [MPa] 0..\n    S235: 235\n    S355: 355".to_owned(),
        },
    );
    let Befehlsergebnis::Gespeichert { waehle, .. } = &erg else {
        panic!("{erg:?}");
    };
    assert_eq!(waehle.as_deref(), Some("auswahl:Stahl"));
    let t = text(&ord, "m.wn");
    assert!(
        t.contains("variants Stahl: Re [MPa] 0..\n    S235: 235\n"),
        "{t}"
    );
    assert!(!t.contains("variants Werkstoff"), "{t}");

    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Katalog(protokoll::Katalogaenderung::SpalteAnlegen {
            katalog: "Stahl".to_owned(),
            groesse: "A".to_owned(),
            werte: vec!["1".to_owned(); 2],
        }),
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    // Die Zeile der Größe wandert in den Kopf der Tabelle.
    let t = text(&ord, "m.wn");
    assert!(
        t.contains("variants Stahl: Re [MPa] 0.., A [mm^2] 0.. \"Fläche\"\n"),
        "{t}"
    );
    assert!(!t.contains("quantity A "), "{t}");
}

/// Kurzform `quantity A [m^2] = Formel`: im Bild ein Größenknoten mit Formel und Linien zu
/// ihren Größen, kein eigener Block; Formel setzen, umwandeln, Angaben ändern behält sie.
#[test]
fn groesse_mit_formel() {
    let modell = "quantity d [mm] \"Durchmesser\"\nquantity A [mm^2] = pi*d^2/4 \"Fläche\"\n";
    let s = Speicher::default();
    let ord = Ordner::neu(
        [(p("f.wn"), Quelle::Text(modell.to_owned()))],
        Box::new(s.clone()),
    );
    let bild = |ord: &Ordner| {
        let e = ord
            .bestand()
            .ebene(&EbenenAnfrage {
                datei: p("f.wn"),
                ebene: Ebenenwahl::Oberste,
                fenster: None,
                frage: None,
                um: None,
                punkt: None,
                eingeklappt: Vec::new(),
            })
            .unwrap();
        let Ebeneninhalt::Lage(l) = e.inhalt else {
            panic!("keine Lage");
        };
        l
    };
    let l = bild(&ord);
    assert_eq!(l.knoten.len(), 2, "kein eigener Blockknoten");
    let formel = l.knoten.iter().find_map(|k| match &k.element {
        Ebenenelement::Groesse(g) if g.name.als_str() == "A" => Some(g.formel.clone()),
        _ => None,
    });
    assert_eq!(formel, Some(Some("pi*d^2/4".to_owned())));
    assert_eq!(l.verbindungen.len(), 1, "A – d");

    // Angaben ändern behält die Formel.
    let mut a = angaben("A");
    a.einheit = "mm^2".to_owned();
    a.beschreibung = "Querschnitt".to_owned();
    befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAendern {
            name: "A".to_owned(),
            angaben: a,
        },
    );
    let t = text(&ord, "f.wn");
    assert!(t.contains("= pi*d^2/4 \"Querschnitt\""), "{t}");

    // Formel ersetzen, in Block umwandeln und zurück.
    befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::Groessenformel {
            name: "A".to_owned(),
            formel: "= d^2".to_owned(),
        },
    );
    assert!(text(&ord, "f.wn").contains("= d^2 \"Querschnitt\""));
    befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::FormelAlsBlock {
            groesse: "A".to_owned(),
        },
    );
    let t = text(&ord, "f.wn");
    assert!(t.contains("block A: A = d^2"), "{t}");
    assert_eq!(bild(&ord).knoten.len(), 3);
    befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::BlockAlsFormel {
            block: "A".to_owned(),
        },
    );
    let t = text(&ord, "f.wn");
    assert!(!t.contains("block"), "{t}");
    // Leer nimmt die Formel weg.
    befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::Groessenformel {
            name: "A".to_owned(),
            formel: String::new(),
        },
    );
    assert!(!text(&ord, "f.wn").contains('='));
}

/// Der Vorschlag „Größe … anlegen“ trägt die Einheit, wo sie eindeutig ist: die der
/// Laufgröße für ihre Grenze, die der anderen Seite eines Nachweises.
#[test]
fn anlegen_vorschlag_mit_einheit() {
    let (ord, _) = ordner();
    let mut lauf = angaben("t");
    lauf.einheit = "s".to_owned();
    lauf.beschreibung = "Zeit".to_owned();
    lauf.lauf = Laufrolle::Laufgroesse {
        von: "0".to_owned(),
        bis: "10".to_owned(),
    };
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAnlegen {
            angaben: lauf.clone(),
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let erste_angaben = |erg: Befehlsergebnis| {
        let Befehlsergebnis::Abgelehnt { vorschlaege, .. } = erg else {
            panic!("{erg:?}");
        };
        let Befehl::Mehrere(v) = &vorschlaege[0].befehl else {
            panic!("{vorschlaege:?}");
        };
        let Befehl::GroesseAnlegen { angaben, .. } = &v[0] else {
            panic!("{v:?}");
        };
        angaben.clone()
    };
    // Obere Grenze einer bestehenden Laufgröße auf einen unbekannten Namen.
    lauf.lauf = Laufrolle::Laufgroesse {
        von: "0".to_owned(),
        bis: "T_end".to_owned(),
    };
    let a = erste_angaben(befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAendern {
            name: "t".to_owned(),
            angaben: lauf,
        },
    ));
    assert_eq!(
        (a.name.as_str(), a.einheit.as_str(), a.beschreibung.as_str()),
        ("T_end", "s", "Ende von t")
    );
    // Nachweis gegen eine unbekannte Grenze: deren Einheit ist die der linken Seite.
    let a = erste_angaben(befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::NachweisAnlegen {
            name: String::new(),
            links: "sig".to_owned(),
            rechts: "sig_zul".to_owned(),
        },
    ));
    assert_eq!(
        (a.name.as_str(), a.einheit.as_str(), a.beschreibung.as_str()),
        ("sig_zul", "MPa", "Grenze für sig")
    );
    // Eine Formel sagt die Einheit nicht eindeutig: leer.
    let a = erste_angaben(befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::Inhalt {
            block: "Spannung".to_owned(),
            stufe: Blockstufe::Text("sig = k*F/A".to_owned()),
        },
    ));
    assert_eq!((a.einheit.as_str(), a.beschreibung.as_str()), ("", ""));
}

/// Ein ganzes Modell mit eigenen Größen, Blöcken und einem Baustein.
const GETRIEBE: &str = "component Welle\n    port M [N*m] \"Moment\"\nend\n\nquantity M0 [N*m] \"Antrieb\"\npart w: Welle (M = M0)\n";

#[test]
fn baustein_aus_einem_modell_einsetzen() {
    let s = Speicher::default();
    let ord = Ordner::neu(
        [
            (p("m.wn"), Quelle::Text(MODELL.to_owned())),
            (p("getriebe.wn"), Quelle::Text(GETRIEBE.to_owned())),
        ],
        Box::new(s.clone()),
    );
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    // Auch Bausteine aus Modellen sind einsetzbar.
    let welle = bild
        .kopf
        .einsetzbar
        .iter()
        .find(|w| w.name.als_str() == "Welle")
        .expect("Welle aus getriebe.wn");
    assert_eq!(welle.aus, Some(p("getriebe.wn")));
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::TeilAnlegen {
            baustein: "Welle".into(),
            name: String::new(),
            gleichnamige: false,
            datei: welle.aus.clone(),
            beispiel_in: None,
            platz: None,
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    assert!(t.starts_with("import \"getriebe.wn\": Welle\n"), "{t}");
    assert!(t.contains("part ") && t.contains(": Welle\n"), "{t}");
}

const FEDERN: &str = "connector Flange
    quantity s [mm] ..
    flow     F [N]
end
component Fixed
    port a: Flange
    quantity s0 [mm] ..
    block Position: a.s = s0
end
component Spring
    port a: Flange
    port b: Flange
    quantity c [N/mm]
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end
component Force
    port a: Flange
    quantity F [N] ..
    block Load: a.F = -F
end
part fixed: Fixed
part spring: Spring (a = fixed.a)
part force: Force (a = spring.b)
point Beispiel: fixed.s0 = 0[mm], spring.c = 1[N/mm], force.F = 100[N]

question Netz
    known fixed.s0 = 0[mm], spring.c = 1[N/mm], force.F = 100[N]
    find  spring.b.s
end
";

fn federn() -> Ordner {
    Ordner::neu(
        [(p("f.wn"), Quelle::Text(FEDERN.to_owned()))],
        Box::new(Speicher::default()),
    )
}

#[test]
fn teil_entfernen_nimmt_verweise_mit() {
    let ord = federn();
    let e = befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::Entfernen(vec!["teil:force".into()]),
    );
    assert!(matches!(e, Befehlsergebnis::Gespeichert { .. }), "{e:?}");
    let t = text(&ord, "f.wn");
    assert!(!t.contains("part force"), "{t}");
    assert!(
        t.contains("point Beispiel: fixed.s0 = 0[mm], spring.c = 1[N/mm]\n"),
        "{t}"
    );
    assert!(!t.contains("force.F"), "{t}");

    // Die Feder: Die Übergabe des Teils dahinter geht mit, alles in einem Schritt.
    let ord = federn();
    let e = befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::Entfernen(vec!["teil:spring".into(), "teil:fixed".into()]),
    );
    assert!(matches!(e, Befehlsergebnis::Gespeichert { .. }), "{e:?}");
    let t = text(&ord, "f.wn");
    assert!(t.contains("part force: Force\n"), "{t}");
    assert!(t.contains("point Beispiel: force.F = 100[N]\n"), "{t}");
    assert!(!t.contains("spring.b.s"), "{t}");
}

#[test]
fn teil_in_einer_formel_wird_genannt() {
    let text_mit_block = format!("{FEDERN}quantity G [N]\nblock Doppelt: G = 2 * force.F\n");
    let ord = Ordner::neu(
        [(p("f.wn"), Quelle::Text(text_mit_block))],
        Box::new(Speicher::default()),
    );
    let e = befehl(
        &ord,
        "f.wn",
        Ebenenwahl::Oberste,
        Befehl::Entfernen(vec!["teil:force".into()]),
    );
    let Befehlsergebnis::Abgelehnt {
        grund,
        vorschlaege,
        zeige,
        ..
    } = e
    else {
        panic!("nicht abgelehnt: {e:?}");
    };
    assert!(grund.contains("Doppelt"), "{grund}");
    assert_eq!(zeige, vec!["block:Doppelt".to_owned()]);
    assert_eq!(vorschlaege.len(), 1);
}

const MIT_VERSCHWUNDENEM: &str = "quantity a [m] ..
quantity b [m] ..
block Doppelt: b = 2*a
point P: a = 1[m]

question Q
    known a = 1[m], c = 2[m]
    find  b, d
end
";

#[test]
fn fragen_aufraeumen_nimmt_was_es_nicht_mehr_gibt() {
    let ord = Ordner::neu(
        [(p("f.wn"), Quelle::Text(MIT_VERSCHWUNDENEM.to_owned()))],
        Box::new(Speicher::default()),
    );
    assert_eq!(
        ord.bestand().aufzuraeumen(&p("f.wn")),
        vec![
            ("Q".to_owned(), "c".to_owned()),
            ("Q".to_owned(), "d".to_owned())
        ]
    );
    let e = befehl(&ord, "f.wn", Ebenenwahl::Oberste, Befehl::FragenAufraeumen);
    let Befehlsergebnis::Gespeichert { nachsatz, .. } = e else {
        panic!("nicht gespeichert: {e:?}");
    };
    assert!(nachsatz.hinweis.contains('c') && nachsatz.hinweis.contains('d'));
    let t = text(&ord, "f.wn");
    assert!(t.contains("known a = 1[m]\n"), "{t}");
    assert!(t.contains("find  b\n") || t.contains("find b\n"), "{t}");
    assert!(!t.contains("c = 2"), "{t}");
    // Ein zweites Mal: nichts mehr zu tun.
    assert!(ord.bestand().aufzuraeumen(&p("f.wn")).is_empty());
    let e = befehl(&ord, "f.wn", Ebenenwahl::Oberste, Befehl::FragenAufraeumen);
    assert!(matches!(e, Befehlsergebnis::Unveraendert), "{e:?}");
}

#[test]
fn verschwundenes_in_der_offenen_frage() {
    use protokoll::{Eintrag, Frage, GroesseName, Kennung, PunktName, Rolle, Suchvorgabe};
    let ord = Ordner::neu(
        [(p("f.wn"), Quelle::Text(MIT_VERSCHWUNDENEM.to_owned()))],
        Box::new(Speicher::default()),
    );
    let mut frage = Frage::leer(p("f.wn").modell());
    for (n, r) in [
        ("a", Rolle::Bekannt("1".into())),
        ("x", Rolle::Bekannt("1".into())),
        ("b", Rolle::Gesucht),
    ] {
        frage.groessen.push(Eintrag {
            groesse: GroesseName::neu(n),
            rolle: r,
        });
    }
    frage.start = Some(PunktName::neu("Weg"));
    frage.nachweise.push(protokoll::BlockName::neu("Doppelt"));
    let weg = ord.bestand().verschwunden(&frage, &Suchvorgabe::default());
    assert_eq!(
        weg,
        vec![
            Kennung::Groesse(GroesseName::neu("x")),
            Kennung::Punkt(PunktName::neu("Weg")),
        ]
    );
}

#[test]
fn erster_verlauf_ueber_zeit_holt_die_zeit() {
    let (ord, _) = ordner();
    let mut a = angaben("v");
    a.einheit = "m/s".to_owned();
    a.lauf = Laufrolle::Verlauf {
        lauf: "Time".into(),
    };
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAnlegen { angaben: a.clone() },
    );
    let Befehlsergebnis::Gespeichert { nachsatz, .. } = erg else {
        panic!("{erg:?}");
    };
    assert!(nachsatz.hinweis.contains("@std/time.wn"), "{nachsatz:?}");
    let t = text(&ord, "m.wn");
    assert!(t.starts_with("import \"@std/time.wn\": Time\n"), "{t}");
    assert!(t.contains("quantity v(Time)"), "{t}");
    // Der zweite Verlauf über Time holt nichts mehr.
    a.name = "w".to_owned();
    let erg = befehl(
        &ord,
        "m.wn",
        Ebenenwahl::Oberste,
        Befehl::GroesseAnlegen { angaben: a },
    );
    let Befehlsergebnis::Gespeichert { nachsatz, .. } = erg else {
        panic!("{erg:?}");
    };
    assert!(nachsatz.hinweis.is_empty(), "{nachsatz:?}");
    let t = text(&ord, "m.wn");
    assert_eq!(t.matches("import").count(), 1, "{t}");
    assert!(t.contains("quantity w(Time)"), "{t}");
}
