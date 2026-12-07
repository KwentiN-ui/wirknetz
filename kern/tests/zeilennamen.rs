//! M25: Zeilennamen von Katalogen und Auswahlen in Anführungszeichen. `6204`, `8.8`,
//! `M10x1,5` und `IPE 200` sind Zeilen; überall, wo der Text eine Zeile nennt, gilt
//! dieselbe Schreibweise, und nach außen gibt der Kern den Namen ohne Anführungszeichen.
#![expect(
    clippy::unwrap_used,
    clippy::too_many_lines,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;

use wirknetz_kern::entwurf::Entwurf;
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::quelltext::{Aenderungsfehler, Punktaenderung, Quelltext, Zeilenort};
use wirknetz_kern::textstelle::{Stelle, Textort};
use wirknetz_kern::umbenennen::{Umbenennfehler, benenne_um};
use wirknetz_kern::verzeichnis::{Auskunft, Sichtbereich, Verzeichnis, Ziel};
use wirknetz_kern::zeilenname::Zeilennamenfehler;
use wirknetz_kern::{
    Belegung, Frageentwurf, LeseUrsache, Modell, Ort, Struktur, lies_modell, lies_modell_alles,
    wahlverlauf,
};

/// Das Testmodell des Test-Threads (Lagerkatalog), mit den Zeilennamen der Praxis und
/// jeder Stelle, an der der Text eine Zeile nennt.
const LAGER: &str = r#"# Rillenkugellager und Schraube: Zeilen heißen wie im Katalog des Herstellers.
groesse P_r  [N]       abzudecken  "Äquivalente Lagerlast"
groesse C    [N]                   "Dynamische Tragzahl"
groesse d_i  [mm]                  "Bohrungsdurchmesser"
groesse L10  [1]                   "Lebensdauer in Millionen Umdrehungen"
groesse Re   [N/mm^2]              "Streckgrenze"
groesse d_g  [mm]                  "Gewindedurchmesser"
groesse P    [mm]                  "Steigung"
groesse W    [mm^3]                "Widerstandsmoment"
groesse fz   [1]                   "Zuschlag"
block Lebensdauer: L10 = (C/P_r)^3
katalog Lager: C, d_i
    "6204": 13500, 20
    "6205": 14800, 25
    L6206:  20300, 30
auswahl Klasse: "8.8", "10.9"
katalog Gewinde: d_g, P
    "M10x1,5": 10, 1.5
    M12:       12, 1.75
katalog Profil: W
    "IPE 200": 194000
    "IPE 220": 252000
faelle Streckgrenze:
    wenn Klasse ist "8.8": Re = 640
    sonst:                 Re = 900
stufen Zuschlag: fz ueber P_r je Lager
    je:       "6204", "6205", L6206
    bis 1000: 1,      1.1,    1.2
    sonst:    2,      2.1,    2.2
punkt Entwurf: P_r = 2000, Lager = "6204", Klasse = "8.8", Gewinde = "M10x1,5", Profil = "IPE 200"

frage Leben
    bekannt P_r = 2000
    gesucht L10
    wahl    Lager = "6205"
ende
"#;

/// Das Modell eines Texts ohne Fehler; Schreiben und Lesen geben dasselbe.
fn modell(q: &Quelltext) -> Modell {
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert_eq!(Quelltext::lies(&q.schreibe()), *q);
    gelesen.modell.unwrap()
}

fn zeilen(m: &Modell, auswahl: &str) -> Vec<String> {
    m.auswahl(m.auswahl_id(auswahl).unwrap())
        .unwrap()
        .zeilen()
        .to_vec()
}

/// Die gewählte Zeile eines Punkts, als Name.
fn wahl(m: &Modell, punkt: &str, auswahl: &str) -> Option<String> {
    let id = m.auswahl_id(auswahl).unwrap();
    m.punkt(punkt)
        .unwrap()
        .wahlen()
        .iter()
        .find(|(a, _)| *a == id)
        .and_then(|(_, z)| m.auswahl(id).unwrap().zeilenname(*z))
        .map(str::to_owned)
}

fn stueck(text: &str, stelle: Stelle) -> String {
    text.lines()
        .nth(stelle.zeile - 1)
        .unwrap()
        .chars()
        .skip(stelle.spalte - 1)
        .take(stelle.laenge)
        .collect()
}

/// Ort des ersten Vorkommens von `stueck` im Text, `versatz` Zeichen dahinter.
fn ort(text: &str, stueck: &str, versatz: usize) -> Textort {
    let (nummer, zeile) = text
        .lines()
        .enumerate()
        .find(|(_, z)| z.contains(stueck))
        .unwrap();
    let byte = zeile.find(stueck).unwrap();
    Textort {
        zeile: nummer + 1,
        spalte: zeile[..byte].chars().count() + 1 + versatz,
    }
}

fn ursache(text: &str) -> LeseUrsache {
    lies_modell(text).unwrap_err().ursache
}

#[test]
fn lesen_frage_und_verlauf_mit_zeilennamen_der_praxis() {
    let q = Quelltext::lies(LAGER);
    let m = modell(&q);
    // Nach außen ohne Anführungszeichen.
    assert_eq!(zeilen(&m, "Lager"), ["6204", "6205", "L6206"]);
    assert_eq!(zeilen(&m, "Klasse"), ["8.8", "10.9"]);
    assert_eq!(zeilen(&m, "Gewinde"), ["M10x1,5", "M12"]);
    assert_eq!(zeilen(&m, "Profil"), ["IPE 200", "IPE 220"]);
    assert_eq!(wahl(&m, "Entwurf", "Gewinde").as_deref(), Some("M10x1,5"));
    assert_eq!(wahl(&m, "Entwurf", "Profil").as_deref(), Some("IPE 200"));
    // `"M12"` und `M12` sind derselbe Name.
    let lager = m.auswahl(m.auswahl_id("Lager").unwrap()).unwrap();
    assert_eq!(lager.zeile("6205"), Some(1));
    let gleich = lies_modell(&LAGER.replace("M12:", "\"M12\":")).unwrap();
    assert_eq!(zeilen(&gleich, "Gewinde"), ["M10x1,5", "M12"]);

    // Die gespeicherte Frage wählt 6205.
    let gespeichert = m.frage("Leben").unwrap();
    assert!(
        gespeichert.ist_stellbar(),
        "{:?}",
        gespeichert.hindernisse()
    );
    let stellung = gespeichert.stellung().unwrap();
    let struktur = Struktur::neu(&m);
    let geprueft = struktur.pruefe(stellung.frage()).unwrap();
    let loesung = Ort::neu(&geprueft, stellung.belegung())
        .unwrap()
        .loese()
        .unwrap();
    let l10 = m.groesse_id("L10").unwrap();
    let erwartet = |c: f64| (c / 2000.0_f64).powi(3);
    assert!((loesung.wert(l10).unwrap() - erwartet(14800.0)).abs() < 1e-9);

    // Verlauf über alle Zeilen des Katalogs.
    let b = Belegung::aus_punkt(m.punkt("Entwurf").unwrap());
    let v = wahlverlauf(&geprueft, &b, m.auswahl_id("Lager").unwrap()).unwrap();
    assert_eq!(v.punkte().len(), 3);
    for (p, c) in v.punkte().iter().zip([13500.0, 14800.0, 20300.0]) {
        assert!((p.ergebnis().unwrap().wert(l10).unwrap() - erwartet(c)).abs() < 1e-9);
    }
}

#[test]
fn formatierer_schreibt_anfuehrungszeichen_genau_wenn_noetig() {
    // Der Text oben steht schon so, wie der Formatierer ihn schreibt: Die Spalten richten
    // sich nach der geschriebenen Breite samt Anführungszeichen.
    let q = Quelltext::lies(LAGER);
    assert_eq!(q.formatiert().text, LAGER);
    // Unnötige Anführungszeichen gehen, nötige bleiben, der Name bleibt zeichengenau.
    let roh = LAGER
        .replace("M12:      ", "\"M12\" :")
        .replace("L6206:  20300", "\"L6206\":20300")
        .replace("\"6205\", L6206", "\"6205\",\"L6206\"")
        .replace("Klasse = \"8.8\"", "Klasse=\"8.8\"")
        .replace("ist \"8.8\":", "ist   \"8.8\" :");
    assert_ne!(roh, LAGER);
    let formatiert = Quelltext::lies(&roh).formatiert().text;
    assert_eq!(formatiert, LAGER);
    // Leerraum im Namen ist Teil des Namens.
    let doppelt = LAGER.replace("IPE 200", "IPE  200");
    let formatiert = Quelltext::lies(&doppelt).formatiert().text;
    assert!(formatiert.contains("    \"IPE  200\": 194000\n    \"IPE 220\":  252000\n"));
    assert!(formatiert.contains("Profil = \"IPE  200\""));
    assert_eq!(Quelltext::lies(&formatiert).formatiert().text, formatiert);
    assert_eq!(
        zeilen(&lies_modell(&doppelt).unwrap(), "Profil"),
        ["IPE  200", "IPE 220"]
    );
}

#[test]
fn lesefehler_sind_klar() {
    let fall = |alt: &str, neu: &str| ursache(&LAGER.replace(alt, neu));
    // Fehlendes schließendes Anführungszeichen: in der Zeile des Katalogs, im Punkt.
    for (alt, neu) in [
        ("\"6204\": 13500", "\"6204: 13500"),
        ("Profil = \"IPE 200\"", "Profil = \"IPE 200"),
        ("ist \"8.8\":", "ist \"8.8:"),
    ] {
        let u = fall(alt, neu);
        assert!(
            matches!(
                u,
                LeseUrsache::Zeilenname(Zeilennamenfehler::Offen { .. })
                    | LeseUrsache::DoppelpunktFehlt
            ),
            "{neu}: {u:?}"
        );
    }
    assert!(matches!(
        fall("\"6204\": 13500", "\"6204: 13500"),
        LeseUrsache::Zeilenname(Zeilennamenfehler::Offen { .. })
    ));
    // Leerer Name.
    assert_eq!(
        fall("\"6204\": 13500", "\"\": 13500"),
        LeseUrsache::Zeilenname(Zeilennamenfehler::Leer)
    );
    assert_eq!(
        fall("auswahl Klasse: \"8.8\"", "auswahl Klasse: \" \""),
        LeseUrsache::Zeilenname(Zeilennamenfehler::Leer)
    );
    // Ohne Anführungszeichen gilt die alte Regel; die Meldung nennt die Schreibweise.
    let ohne = fall("Lager = \"6204\"", "Lager = 6204");
    assert_eq!(
        ohne,
        LeseUrsache::Zeilenname(Zeilennamenfehler::OhneAnfuehrungszeichen {
            name: "6204".to_owned()
        })
    );
    assert!(ohne.to_string().contains("\"6204\""), "{ohne}");
    assert!(matches!(
        fall("auswahl Klasse: \"8.8\"", "auswahl Klasse: 8.8"),
        LeseUrsache::Zeilenname(Zeilennamenfehler::OhneAnfuehrungszeichen { .. })
    ));
    // Eine unbekannte Zeile heißt in der Meldung ohne Anführungszeichen.
    assert_eq!(
        fall("Lager = \"6204\"", "Lager = \"6304\""),
        LeseUrsache::UnbekannteAuswahlzeile {
            auswahl: "Lager".to_owned(),
            zeile: "6304".to_owned()
        }
    );
    // Die Stelle eines Fehlers ist der Name mit seinen Anführungszeichen.
    let text = LAGER.replace("Profil = \"IPE 200\"", "Profil = \"IPE 300\"");
    let fehler = lies_modell(&text).unwrap_err();
    assert_eq!(stueck(&text, fehler.stelle), "\"IPE 300\"");
}

#[test]
fn befehle_nehmen_den_namen_ohne_anfuehrungszeichen() {
    let mut q = Quelltext::lies(LAGER);
    // Zeile anlegen: Katalog, Stufentabelle `je Lager` zieht mit.
    q.fuege_katalogzeile_ein(
        None,
        "Lager",
        "6304 2RS",
        &["15900", "20"],
        Zeilenort::Nach("6204"),
        None,
    )
    .unwrap();
    let text = q.schreibe();
    assert!(text.contains("    \"6304 2RS\": 15900, 20\n"), "{text}");
    assert!(
        text.contains("je:       \"6204\", \"6304 2RS\", \"6205\", L6206"),
        "{text}"
    );
    let m = modell(&q);
    assert_eq!(zeilen(&m, "Lager"), ["6204", "6304 2RS", "6205", "L6206"]);
    // Ein Name, der keine braucht, bekommt keine; in einer Auswahl ebenso.
    q.fuege_katalogzeile_ein(
        None,
        "Gewinde",
        "M16",
        &["16", "2"],
        Zeilenort::AmEnde,
        None,
    )
    .unwrap();
    q.fuege_katalogzeile_ein(None, "Klasse", "12.9", &[], Zeilenort::AmEnde, None)
        .unwrap();
    let text = q.schreibe();
    assert!(text.contains("    M16:       16, 2\n"), "{text}");
    assert!(
        text.contains("auswahl Klasse: \"8.8\", \"10.9\", \"12.9\"\n"),
        "{text}"
    );
    // Vergeben ist der Name auch mit der anderen Schreibweise; ungültig nennt die Regel.
    assert!(matches!(
        q.fuege_katalogzeile_ein(None, "Gewinde", "M12", &["1", "2"], Zeilenort::AmEnde, None),
        Err(Aenderungsfehler::ZeileVergeben { .. })
    ));
    let ungueltig = q
        .fuege_katalogzeile_ein(
            None,
            "Gewinde",
            "M\"8",
            &["1", "2"],
            Zeilenort::AmEnde,
            None,
        )
        .unwrap_err();
    assert!(matches!(
        ungueltig,
        Aenderungsfehler::UngueltigerZeilenname { .. }
    ));
    assert!(ungueltig.to_string().contains("in Anführungszeichen"));

    // Zelle setzen und Wahl im Punkt.
    q.setze_katalogzelle(None, "Gewinde", "M10x1,5", "P", "1.25")
        .unwrap();
    q.setze_punktwerte(
        "Entwurf",
        &[
            Punktaenderung::Wahl {
                auswahl: "Lager",
                zeile: "6304 2RS",
            },
            Punktaenderung::Wahl {
                auswahl: "Gewinde",
                zeile: "M16",
            },
        ],
    )
    .unwrap();
    let text = q.schreibe();
    assert!(text.contains("    \"M10x1,5\": 10, 1.25\n"), "{text}");
    assert!(
        text.contains(
            "punkt Entwurf: P_r = 2000, Lager = \"6304 2RS\", Klasse = \"8.8\", Gewinde = M16, Profil = \"IPE 200\""
        ),
        "{text}"
    );
    let m = modell(&q);
    assert_eq!(wahl(&m, "Entwurf", "Lager").as_deref(), Some("6304 2RS"));

    // Zeile entfernen: Der Punkt verliert die Wahl, die Stufentabelle die Spalte; die
    // Bedingung eines Falls hindert.
    let verlust = q.entferne_katalogzeile(None, "Lager", "6304 2RS").unwrap();
    assert_eq!(verlust.wahlen.len(), 1);
    assert_eq!(verlust.tabellen, ["Zuschlag"]);
    let m = modell(&q);
    assert_eq!(zeilen(&m, "Lager"), ["6204", "6205", "L6206"]);
    assert_eq!(wahl(&m, "Entwurf", "Lager"), None);
    assert!(matches!(
        q.entferne_katalogzeile(None, "Klasse", "8.8"),
        Err(Aenderungsfehler::ZeileInBedingung { .. })
    ));

    // Entwürfe: Katalog, Auswahl und Punkt.
    for entwurf in [
        Entwurf::Katalog {
            name: "Passfeder".to_owned(),
            spalten: vec!["W".to_owned()],
            zeilen: vec![
                ("A 8x7x32".to_owned(), vec!["1".to_owned()]),
                ("B8".to_owned(), vec!["2".to_owned()]),
            ],
        },
        Entwurf::Auswahl {
            name: "Toleranz".to_owned(),
            zeilen: vec!["H7/h6".to_owned(), "frei".to_owned()],
        },
        Entwurf::Punkt {
            name: "Zweiter".to_owned(),
            werte: vec![("P_r".to_owned(), "1500".to_owned())],
            wahlen: vec![
                ("Passfeder".to_owned(), "A 8x7x32".to_owned()),
                ("Toleranz".to_owned(), "frei".to_owned()),
            ],
        },
    ] {
        q.fuege_entwurf_ein(None, &entwurf, None).unwrap();
    }
    let text = q.schreibe();
    assert!(text.contains("\"A 8x7x32\": 1\n"), "{text}");
    assert!(
        text.contains("auswahl Toleranz: \"H7/h6\", frei\n"),
        "{text}"
    );
    assert!(
        text.contains("punkt Zweiter: P_r = 1500, Passfeder = \"A 8x7x32\", Toleranz = frei"),
        "{text}"
    );
    let m = modell(&q);
    assert_eq!(
        wahl(&m, "Zweiter", "Passfeder").as_deref(),
        Some("A 8x7x32")
    );

    // Frage setzen und als Entwurf zurücklesen: beide Male ohne Anführungszeichen.
    let frage = Frageentwurf {
        name: "Schraube".to_owned(),
        bekannt: vec![("P_r".to_owned(), "2000".to_owned())],
        gesucht: vec!["L10".to_owned()],
        wahlen: vec![
            ("Lager".to_owned(), "6204".to_owned()),
            ("Gewinde".to_owned(), "M10x1,5".to_owned()),
        ],
        ..Frageentwurf::default()
    };
    q.setze_frage(&frage).unwrap();
    let text = q.schreibe();
    assert!(
        text.contains("Lager = \"6204\", Gewinde = \"M10x1,5\"\n"),
        "{text}"
    );
    assert_eq!(q.frage_entwurf("Schraube").unwrap().wahlen, frage.wahlen);
    let m = modell(&q);
    assert!(m.frage("Schraube").unwrap().ist_stellbar());
}

/// Dasselbe Modell mit `L6204` als Zeile, an allen Stellen genannt.
fn mit_l6204() -> String {
    let text = LAGER
        .replace("\"6204\"", "L6204")
        .replace("Lager = \"6205\"", "Lager = L6204")
        .replace(
            "sonst:                 Re = 900",
            "wenn Lager ist L6204:  Re = 700\n    sonst:                 Re = 900",
        );
    Quelltext::lies(&text).formatiert().text
}

#[test]
fn zeile_umbenennen_wechselt_die_schreibweise() {
    let alt = mit_l6204();
    assert!(lies_modell_alles(&alt).fehler.is_empty());
    let ziel = |name: &str| Ziel::Wert {
        bereich: Sichtbereich {
            datei: "lager.wn".to_owned(),
            baustein: None,
        },
        auswahl: "Lager".to_owned(),
        name: name.to_owned(),
    };
    let dateien = |text: &str| -> BTreeMap<String, String> {
        [("lager.wn".to_owned(), text.to_owned())]
            .into_iter()
            .collect()
    };
    let hin = benenne_um(&dateien(&alt), &ziel("L6204"), "6204").unwrap();
    let neu = &hin.dateien[0].text;
    // Katalog, Stufentabelle, Fallbedingung, Punkt und Frage gehen mit.
    assert_eq!(hin.dateien[0].stellen.len(), 5);
    assert_eq!(hin.dateien[0].eingesetzt, "\"6204\"");
    for stelle in [
        "    \"6204\":",
        "je:       \"6204\",",
        "wenn Lager ist \"6204\":",
        "P_r = 2000, Lager = \"6204\",",
        "wahl    Lager = \"6204\"",
    ] {
        assert!(neu.contains(stelle), "{stelle}\n{neu}");
    }
    assert!(!neu.contains("L6204"));
    let gelesen = lies_modell_alles(neu);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    assert_eq!(zeilen(&m, "Lager"), ["6204", "6205", "L6206"]);
    assert!(m.frage("Leben").unwrap().ist_stellbar());
    // Und zurück: zeichengleich der Text von vorher (bis auf die Spaltenbreiten).
    let zurueck = benenne_um(&dateien(neu), &ziel("6204"), "L6204").unwrap();
    assert_eq!(zurueck.dateien[0].eingesetzt, "L6204");
    assert_eq!(
        Quelltext::lies(&zurueck.dateien[0].text).formatiert().text,
        alt
    );
    // Vergeben, auch in der anderen Schreibweise; ungültig nennt die Regel.
    assert!(matches!(
        benenne_um(&dateien(neu), &ziel("6204"), "6205"),
        Err(Umbenennfehler::Verhindert(_))
    ));
    let fehler = benenne_um(&dateien(neu), &ziel("6204"), "62\"04").unwrap_err();
    assert!(matches!(
        fehler,
        Umbenennfehler::UngueltigerZeilenname { .. }
    ));
    assert!(fehler.to_string().contains("in Anführungszeichen"));
}

#[test]
fn zeile_im_baustein_umbenennen_geht_ueber_dateien() {
    let bibliothek = "baustein Rohr\n    anschluss d [m]\n    katalog Reihe: d\n        DN25: 0.0285\n        DN50: 0.0545\nende\n";
    let anlage = "nutze \"rohre.wn\"\nteil r1: Rohr\nteil r2: Rohr\npunkt P: r1.Reihe = DN25, r2.Reihe = DN50\n";
    let dateien: BTreeMap<String, String> = [
        ("rohre.wn".to_owned(), bibliothek.to_owned()),
        ("anlage.wn".to_owned(), anlage.to_owned()),
    ]
    .into_iter()
    .collect();
    let ziel = Ziel::Wert {
        bereich: Sichtbereich {
            datei: "rohre.wn".to_owned(),
            baustein: Some("Rohr".to_owned()),
        },
        auswahl: "Reihe".to_owned(),
        name: "DN25".to_owned(),
    };
    let umbenannt = benenne_um(&dateien, &ziel, "DN 25").unwrap();
    let text = |pfad: &str| {
        &umbenannt
            .dateien
            .iter()
            .find(|d| d.pfad == pfad)
            .unwrap_or_else(|| panic!("{pfad}"))
            .text
    };
    assert!(text("rohre.wn").contains("        \"DN 25\": 0.0285\n"));
    assert!(text("anlage.wn").contains("punkt P: r1.Reihe = \"DN 25\", r2.Reihe = DN50"));
}

#[test]
fn auskunft_vorschlag_und_korrektur() {
    let quelle = BTreeMap::<String, String>::new();
    let v = Verzeichnis::neu("lager.wn", LAGER, &quelle);
    // Auskunft auf dem Namen im Punkt: die Zeile, ohne Anführungszeichen; Festlegung und
    // Verwendungen treffen den Namen mit seinen Anführungszeichen.
    let Auskunft::Name(auskunft) = v.auskunft(ort(LAGER, "Lager = \"6204\"", 10)) else {
        panic!("Auskunft auf der Zeile");
    };
    assert_eq!(auskunft.name, "6204");
    assert!(matches!(auskunft.ziel, Ziel::Wert { .. }));
    assert_eq!(stueck(LAGER, auskunft.stelle), "\"6204\"");
    assert_eq!(stueck(LAGER, auskunft.festlegung.unwrap()), "\"6204\"");
    // Stufentabelle und Punkt.
    assert_eq!(auskunft.verwendungen.len(), 2);
    let Auskunft::Name(profil) = v.auskunft(ort(LAGER, "\"IPE 200\":", 5)) else {
        panic!("Auskunft auf der Zeile mit Leerzeichen");
    };
    assert_eq!(profil.name, "IPE 200");
    assert_eq!(profil.verwendungen.len(), 1);
    let Auskunft::Name(klasse) = v.auskunft(ort(LAGER, "ist \"8.8\"", 6)) else {
        panic!("Auskunft in der Bedingung");
    };
    assert_eq!(klasse.name, "8.8");

    // Ein vorgeschlagener Zeilenname kommt in der richtigen Schreibweise.
    let offen = LAGER.replace("Lager = \"6204\"", "Lager = ");
    let v = Verzeichnis::neu("lager.wn", &offen, &quelle);
    let vorschlaege = v.vorschlaege(ort(&offen, "Lager = ,", 8), &quelle);
    let texte: Vec<&str> = vorschlaege.liste.iter().map(|k| k.text.as_str()).collect();
    assert_eq!(texte, ["\"6204\"", "\"6205\"", "L6206"]);

    // Korrektur: fehlende Anführungszeichen setzen.
    let ohne = LAGER.replace("Lager = \"6204\"", "Lager = 6204");
    let fehler = lies_modell(&ohne).unwrap_err();
    let v = Verzeichnis::neu("lager.wn", &ohne, &quelle);
    assert_eq!(
        v.korrekturen(&fehler, &quelle),
        [Korrektur::Ersetze {
            art: Ersetzungsart::Anfuehrungszeichen,
            stelle: fehler.stelle,
            text: "\"6204\"".to_owned()
        }]
    );
    // Korrektur: ähnliche Zeile, in ihrer Schreibweise, an der Stelle des ganzen Namens.
    let vertippt = LAGER.replace("Lager = \"6204\"", "Lager = \"6214\"");
    let fehler = lies_modell(&vertippt).unwrap_err();
    let v = Verzeichnis::neu("lager.wn", &vertippt, &quelle);
    let korrekturen = v.korrekturen(&fehler, &quelle);
    let Some(Korrektur::Ersetze { stelle, text, .. }) = korrekturen.first() else {
        panic!("eine ähnliche Zeile: {korrekturen:?}");
    };
    assert_eq!(text, "\"6204\"");
    assert_eq!(stueck(&vertippt, *stelle), "\"6214\"");
}
