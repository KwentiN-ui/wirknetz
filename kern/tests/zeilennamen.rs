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
    Belegung, Fehlerart, Frageentwurf, LeseUrsache, Modell, Ort, Struktur, lies_modell,
    lies_modell_alles, wahlverlauf,
};

/// Das Testmodell des Test-Threads (Lagerkatalog), mit den Zeilennamen der Praxis und
/// jeder Stelle, an der der Text eine Zeile nennt.
const LAGER: &str = r#"# Rillenkugellager und Schraube: Zeilen heißen wie im Katalog des Herstellers.
quantity P_r  [N]       demand  "Äquivalente Lagerlast"
quantity C    [N]               "Dynamische Tragzahl"
quantity d_i  [mm]              "Bohrungsdurchmesser"
quantity L10  [1]               "Lebensdauer in Millionen Umdrehungen"
quantity Re   [N/mm^2]          "Streckgrenze"
quantity d_g  [mm]              "Gewindedurchmesser"
quantity P    [mm]              "Steigung"
quantity W    [mm^3]            "Widerstandsmoment"
quantity fz   [1]               "Zuschlag"
block Lebensdauer: L10 = (C/P_r)^3
catalog Lager: C, d_i
    "6204": 13500, 20
    "6205": 14800, 25
    L6206:  20300, 30
choice Klasse: "8.8", "10.9"
catalog Gewinde: d_g, P
    "M10x1,5": 10, 1.5
    M12:       12, 1.75
catalog Profil: W
    "IPE 200": 194000
    "IPE 220": 252000
cases Streckgrenze:
    if Klasse is "8.8": Re = 640
    else:               Re = 900
steps Zuschlag: fz over P_r per Lager
    per:       "6204", "6205", L6206
    upto 1000: 1,      1.1,    1.2
    else:      2,      2.1,    2.2
point Entwurf: P_r = 2000[N], Lager = "6204", Klasse = "8.8", Gewinde = "M10x1,5", Profil = "IPE 200"

question Leben
    known P_r = 2000[N]
    find  L10
    pick  Lager = "6205"
end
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
        .replace("is \"8.8\":", "is   \"8.8\" :");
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
        ("is \"8.8\":", "is \"8.8:"),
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
        fall("choice Klasse: \"8.8\"", "choice Klasse: \" \""),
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
        fall("choice Klasse: \"8.8\"", "choice Klasse: 8.8"),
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
        text.contains("per:       \"6204\", \"6304 2RS\", \"6205\", L6206"),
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
        text.contains("choice Klasse: \"8.8\", \"10.9\", \"12.9\"\n"),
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
            "point Entwurf: P_r = 2000[N], Lager = \"6304 2RS\", Klasse = \"8.8\", Gewinde = M16, Profil = \"IPE 200\""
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
        text.contains("choice Toleranz: \"H7/h6\", frei\n"),
        "{text}"
    );
    assert!(
        text.contains("point Zweiter: P_r = 1500[N], Passfeder = \"A 8x7x32\", Toleranz = frei"),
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
            "else:               Re = 900",
            "if Lager is L6204: Re = 700\n    else:               Re = 900",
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
        "per:       \"6204\",",
        "if Lager is \"6204\":",
        "P_r = 2000[N], Lager = \"6204\",",
        "pick  Lager = \"6204\"",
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
    let bibliothek = "component Rohr\n    port d [m]\n    catalog Reihe: d\n        DN25: 0.0285\n        DN50: 0.0545\nend\n";
    let anlage = "use \"rohre.wn\"\npart r1: Rohr\npart r2: Rohr\npoint P: r1.Reihe = DN25, r2.Reihe = DN50\n";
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
    assert!(text("anlage.wn").contains("point P: r1.Reihe = \"DN 25\", r2.Reihe = DN50"));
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
    let Auskunft::Name(klasse) = v.auskunft(ort(LAGER, "is \"8.8\"", 6)) else {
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

/// Ein Modell, das die Zeile `name` an allen sechs Stellen nennt; `name` so, wie er im
/// Text steht.
fn ueberall(name: &str) -> String {
    let roh = format!(
        r#"quantity P_r [N] demand "Last"
quantity C [N] "Tragzahl"
quantity L10 [1] "Lebensdauer"
quantity Re [1] "Streckgrenze"
quantity fz [1] "Zuschlag"
block Lebensdauer: L10 = (C/P_r)^3
catalog Lager: C
    {name}: 13500 # erste Zeile
    L2: 14800
choice Art: {name}, glatt
cases Streckgrenze:
    if Lager is {name} and Art is {name}: Re = 640 # Fall
    else: Re = 900
steps Zuschlag: fz over P_r per Lager
    per: {name}, L2
    upto 1000: 1, 1.1
    else: 2, 2.1
point Entwurf: P_r = 2000[N], Lager = {name}, Art = {name} # Punkt

question Leben
    known P_r = 2000[N]
    find L10
    pick Lager = {name}, Art = {name}
end
"#
    );
    Quelltext::lies(&roh).formatiert().text
}

/// Text in Anführungszeichen ist ein Stück: Komma, Doppelpunkt, `#`, `=` und die Wörter
/// `ist`, `und`, `oder` teilen darin nichts, an keiner der Stellen, die eine Zeile nennen,
/// und in keinem Befehl.
#[test]
fn text_in_anfuehrungszeichen_teilt_nichts() {
    let quelle = BTreeMap::<String, String>::new();
    let ziel = |auswahl: &str, name: &str| Ziel::Wert {
        bereich: Sichtbereich {
            datei: "m.wn".to_owned(),
            baustein: None,
        },
        auswahl: auswahl.to_owned(),
        name: name.to_owned(),
    };
    let dateien = |text: &str| -> BTreeMap<String, String> {
        [("m.wn".to_owned(), text.to_owned())].into_iter().collect()
    };
    let schlicht = ueberall("L1");
    for name in [
        "a, b",
        "x: y",
        "#1",
        "a = b",
        "M10x1,5",
        "a ist b und c oder d",
        "else: 1, 2 # x",
        "if Lager is L2",
    ] {
        let text = ueberall(&format!("\"{name}\""));
        // Lesen: ohne Fehler und ohne Hinweis außer den leisen Bauhinweisen.
        let q = Quelltext::lies(&text);
        let mut gelesen = q.modell();
        assert!(gelesen.fehler.is_empty(), "{name}: {:?}", gelesen.fehler);
        gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
        assert!(
            gelesen.hinweise.is_empty(),
            "{name}: {:?}",
            gelesen.hinweise
        );
        let m = modell(&q);
        assert_eq!(zeilen(&m, "Lager"), [name, "L2"]);
        assert_eq!(zeilen(&m, "Art"), [name, "glatt"]);
        assert_eq!(wahl(&m, "Entwurf", "Lager").as_deref(), Some(name));
        assert_eq!(wahl(&m, "Entwurf", "Art").as_deref(), Some(name));
        // Die Frage wählt die Zeile und ist stellbar; ihr Entwurf nennt sie ohne
        // Anführungszeichen.
        let frage = m.frage("Leben").unwrap();
        assert!(frage.ist_stellbar(), "{name}: {:?}", frage.hindernisse());
        let entwurf = q.frage_entwurf("Leben").unwrap();
        assert_eq!(
            entwurf.wahlen,
            [
                ("Lager".to_owned(), name.to_owned()),
                ("Art".to_owned(), name.to_owned())
            ]
        );
        // Fall und Stufentabelle treffen die Zeile: am Punkt gilt Re = 640 und fz = 2.
        let (re, fz) = (m.groesse_id("Re").unwrap(), m.groesse_id("fz").unwrap());
        let struktur = Struktur::neu(&m);
        let rechenfrage =
            wirknetz_kern::Frage::neu(vec![m.groesse_id("P_r").unwrap()], vec![re, fz]);
        let geprueft = struktur.pruefe(&rechenfrage).unwrap();
        let b = Belegung::aus_punkt(m.punkt("Entwurf").unwrap());
        let loesung = Ort::neu(&geprueft, &b).unwrap().loese().unwrap();
        assert!((loesung.wert(re).unwrap() - 640.0).abs() < 1e-9, "{name}");
        assert!((loesung.wert(fz).unwrap() - 2.0).abs() < 1e-9, "{name}");
        // Formatieren ändert nichts mehr und ist stabil.
        assert_eq!(q.formatiert().text, text, "{name}");

        // Das Verzeichnis: die Zeile des Katalogs hat vier Verwendungen (Bedingung,
        // Kopf `je:`, Punkt, Frage), jede Stelle ist der Name samt Anführungszeichen.
        let v = Verzeichnis::neu("m.wn", &text, &quelle);
        let Auskunft::Name(auskunft) = v.auskunft(ort(&text, "Lager = \"", 9)) else {
            panic!("{name}: Auskunft auf der Zeile im Punkt");
        };
        assert_eq!(auskunft.name, name);
        assert_eq!(auskunft.verwendungen.len(), 4, "{name}");
        for stelle in auskunft
            .verwendungen
            .iter()
            .chain(auskunft.festlegung.iter())
        {
            assert_eq!(stueck(&text, *stelle), format!("\"{name}\""));
        }

        // Umbenennen hin: derselbe Text; und zurück: der schlichte Text.
        let hin = benenne_um(&dateien(&schlicht), &ziel("Lager", "L1"), name).unwrap();
        assert_eq!(hin.dateien[0].stellen.len(), 5, "{name}");
        let hin = benenne_um(&dateien(&hin.dateien[0].text), &ziel("Art", "L1"), name).unwrap();
        assert_eq!(hin.dateien[0].stellen.len(), 4, "{name}");
        let umbenannt = Quelltext::lies(&hin.dateien[0].text).formatiert().text;
        assert_eq!(umbenannt, text, "{name}");
        let zurueck = benenne_um(&dateien(&text), &ziel("Lager", name), "L1").unwrap();
        let zurueck =
            benenne_um(&dateien(&zurueck.dateien[0].text), &ziel("Art", name), "L1").unwrap();
        assert_eq!(
            Quelltext::lies(&zurueck.dateien[0].text).formatiert().text,
            schlicht,
            "{name}"
        );

        // Befehle auf dem schlichten Text: Zeile anlegen, im Punkt und in der Frage wählen.
        let mut q = Quelltext::lies(&schlicht);
        q.fuege_katalogzeile_ein(None, "Lager", name, &["1"], Zeilenort::AmEnde, None)
            .unwrap();
        q.fuege_katalogzeile_ein(None, "Art", name, &[], Zeilenort::AmEnde, None)
            .unwrap();
        q.setze_punktwerte(
            "Entwurf",
            &[
                Punktaenderung::Wahl {
                    auswahl: "Lager",
                    zeile: name,
                },
                Punktaenderung::Wahl {
                    auswahl: "Art",
                    zeile: name,
                },
            ],
        )
        .unwrap();
        let mut entwurf = q.frage_entwurf("Leben").unwrap();
        entwurf.wahlen = vec![("Lager".to_owned(), name.to_owned())];
        q.setze_frage(&entwurf).unwrap();
        let m = modell(&q);
        assert_eq!(zeilen(&m, "Lager"), ["L1", "L2", name]);
        assert_eq!(wahl(&m, "Entwurf", "Lager").as_deref(), Some(name));
        assert_eq!(wahl(&m, "Entwurf", "Art").as_deref(), Some(name));
        assert!(m.frage("Leben").unwrap().ist_stellbar());
        assert_eq!(q.frage_entwurf("Leben").unwrap().wahlen, entwurf.wahlen);
        // Zelle setzen und Zeile wieder entfernen treffen die Zeile.
        q.setze_katalogzelle(None, "Lager", name, "C", "7").unwrap();
        assert!(q.schreibe().contains(&format!("\"{name}\": 7\n")), "{name}");
        let verlust = q.entferne_katalogzeile(None, "Lager", name).unwrap();
        assert_eq!(verlust.wahlen.len(), 2, "{name}");
        assert_eq!(zeilen(&modell(&q), "Lager"), ["L1", "L2"]);
    }
}

/// Kaputte Zeilen eines Katalogs: je Zeile genau ein Fehler mit seiner Ursache, der
/// Katalog bleibt mit den guten Zeilen, und wer ihn nutzt, bekommt keinen Folgefehler.
#[test]
fn kaputte_katalogzeilen_nehmen_den_katalog_nicht_mit() {
    let text = r#"quantity C [N] "Tragzahl"
quantity d [mm] "Bohrung"
catalog Lager: C, d
    6204: 13500, 20
    "": 1, 2
    "offen: 1, 2
    "a"b": 1, 2
    L5: 14800, 25
    L5: 1, 2
    L6: 20300
point Gut: Lager = L5
point Weg: Lager = 6204
point Nach: Lager = "6204"
"#;
    let gelesen = lies_modell_alles(text);
    // Der Punkt, der die kaputte Zeile richtig geschrieben wählt, ist nur eine Folge.
    let folgen: Vec<usize> = gelesen
        .fehler
        .iter()
        .filter(|f| f.art == Fehlerart::Folge)
        .map(|f| f.stelle.zeile)
        .collect();
    assert_eq!(folgen, [13]);
    let fehler: Vec<(usize, &LeseUrsache)> = gelesen
        .fehler
        .iter()
        .filter(|f| f.art == Fehlerart::Eigen)
        .map(|f| (f.stelle.zeile, &f.ursache))
        .collect();
    assert_eq!(fehler.len(), 7, "{fehler:#?}");
    assert_eq!(
        *fehler[0].1,
        LeseUrsache::Zeilenname(Zeilennamenfehler::OhneAnfuehrungszeichen {
            name: "6204".to_owned()
        })
    );
    assert_eq!(
        *fehler[1].1,
        LeseUrsache::Zeilenname(Zeilennamenfehler::Leer)
    );
    assert!(matches!(
        fehler[2].1,
        LeseUrsache::Zeilenname(Zeilennamenfehler::Offen { .. })
    ));
    assert!(matches!(
        fehler[3].1,
        LeseUrsache::Zeilenname(Zeilennamenfehler::Unlesbar { .. })
    ));
    assert!(fehler[3].1.to_string().contains("Anführungszeichen"));
    assert_eq!(
        fehler.iter().map(|(z, _)| *z).collect::<Vec<_>>(),
        [4, 5, 6, 7, 9, 10, 12]
    );
    // Der Punkt, der die kaputte Zeile wählt, sagt dasselbe wie die Zeile selbst.
    assert_eq!(fehler[6].1, fehler[0].1);
    // Die Stelle ist der Name, die Korrektur setzt die Anführungszeichen.
    assert_eq!(stueck(text, gelesen.fehler[0].stelle), "6204");
    let quelle = BTreeMap::<String, String>::new();
    let v = Verzeichnis::neu("m.wn", text, &quelle);
    // Davor steht die Korrektur für alle Nennungen zugleich (eigener Test).
    assert_eq!(
        v.korrekturen(&gelesen.fehler[0], &quelle).last(),
        Some(&Korrektur::Ersetze {
            art: Ersetzungsart::Anfuehrungszeichen,
            stelle: gelesen.fehler[0].stelle,
            text: "\"6204\"".to_owned()
        })
    );
    // Der Katalog bleibt mit seiner guten Zeile, der Punkt darauf auch.
    let m = gelesen.modell.unwrap();
    assert_eq!(zeilen(&m, "Lager"), ["L5"]);
    assert_eq!(wahl(&m, "Gut", "Lager").as_deref(), Some("L5"));

    // Mit der Korrektur ist die Zeile da und der Punkt gut.
    let besser = text.replace("    6204:", "    \"6204\":");
    let gelesen = lies_modell_alles(&besser);
    assert_eq!(gelesen.fehler.len(), 6, "{:?}", gelesen.fehler);
    assert!(gelesen.fehler.iter().all(|f| f.art == Fehlerart::Eigen));
    assert_eq!(gelesen.fehler[5].stelle.zeile, 12);
    let m = gelesen.modell.unwrap();
    assert_eq!(zeilen(&m, "Lager"), ["6204", "L5"]);
    assert_eq!(wahl(&m, "Nach", "Lager").as_deref(), Some("6204"));

    // Bleibt keine Zeile, fehlt der Katalog; der Punkt darauf ist eine Folge und schweigt.
    let leer = "quantity C [N] \"Tragzahl\"\ncatalog Lager: C\n    6204: 13500\npoint P: Lager = \"6204\", C = 1\n";
    let gelesen = lies_modell_alles(leer);
    let eigen: Vec<usize> = gelesen
        .fehler
        .iter()
        .filter(|f| f.art == Fehlerart::Eigen)
        .map(|f| f.stelle.zeile)
        .collect();
    assert_eq!(eigen, [3], "{:?}", gelesen.fehler);
}

/// Der Fall, den man als Erstes tippt: alle Zeilen ohne Anführungszeichen. Der Name des
/// Katalogs (der Auswahl) bleibt bekannt; wer ihn nennt, ist höchstens eine Folge oder
/// meldet selbst die fehlenden Anführungszeichen, nie "Größe nicht angelegt".
#[test]
fn katalog_ohne_lesbare_zeile_bleibt_als_name_bekannt() {
    for (kopf, kaputt) in [
        ("catalog Lager: C\n    6204: 13500\n    6205: 14800\n", 2),
        ("choice Lager: 6204, 6205\n", 1),
    ] {
        let text = format!(
            r#"quantity C [N] "Tragzahl"
quantity P [N] "Last"
quantity Re [1] "Streckgrenze"
quantity fz [1] "Zuschlag"
{kopf}cases S:
    if Lager is "6204": Re = 1
    else: Re = 2
steps Z: fz over P per Lager
    per: "6204", "6205"
    upto 1: 1, 2
    else: 2, 3
point E: Lager = "6204", P = 3
point F: Lager = 6205, P = 3[N]

question Mit
    known P = 1[N]
    find fz
    pick Lager = "6204"
end
"#
        );
        let gelesen = lies_modell_alles(&text);
        let eigen: Vec<&LeseUrsache> = gelesen
            .fehler
            .iter()
            .filter(|f| f.art == Fehlerart::Eigen)
            .map(|f| &f.ursache)
            .collect();
        assert_eq!(eigen.len(), kaputt, "{:#?}", gelesen.fehler);
        for ursache in eigen {
            assert!(
                matches!(
                    ursache,
                    LeseUrsache::Zeilenname(Zeilennamenfehler::OhneAnfuehrungszeichen { .. })
                ),
                "{ursache:?}"
            );
        }
        // Fallblock, Stufentabelle und beide Punkte sind Folgen und schweigen damit.
        let folgen = gelesen.fehler.len() - kaputt;
        assert_eq!(folgen, 4, "{:#?}", gelesen.fehler);
    }
}

/// Fehlen die Anführungszeichen an der Katalogzeile und an ihren Nennungen, setzt die
/// erste Korrektur sie an allen Stellen zugleich; danach bleibt kein Lesefehler.
#[test]
fn korrektur_setzt_anfuehrungszeichen_an_allen_nennungen() {
    let text = "quantity C [N] \"Tragzahl\"\n\
                quantity P_r [N] \"Last\"\n\
                quantity fz [1] \"Zuschlag\"\n\
                quantity Re [MPa] \"Streckgrenze\"\n\
                catalog Lager: C\n    6204: 12700\n    L5: 14000\n\
                steps Zuschlag: fz over P_r per Lager\n    per: 6204, L5\n    \
                upto 1000: 1, 1.1\n    else: 2, 2.1\n\
                cases Streckgrenze:\n    if Lager is 6204: Re = 640\n    else: Re = 900\n\
                point P: Lager = 6204, P_r = 5[N]\n\
                question Q\n    known P_r = 2000[N]\n    pick Lager = 6204\n    find fz\nend\n";
    let gelesen = lies_modell_alles(text);
    let quelle = BTreeMap::<String, String>::new();
    let v = Verzeichnis::neu("m.wn", text, &quelle);
    // Katalogzeile, Kopf `je:`, Bedingung, Punkt und `wahl` der Frage.
    let zeilen = [6, 9, 13, 15, 18];
    for fehler in &gelesen.fehler {
        let korrekturen = v.korrekturen(fehler, &quelle);
        let [
            Korrektur::ErsetzeAlle {
                art: Ersetzungsart::Anfuehrungszeichen,
                stellen,
                text: neu,
            },
            Korrektur::Ersetze { .. },
        ] = korrekturen.as_slice()
        else {
            panic!("{korrekturen:?}");
        };
        assert_eq!(stellen.iter().map(|s| s.zeile).collect::<Vec<_>>(), zeilen);
        assert!(stellen.contains(&fehler.stelle));
        let mut besser: Vec<Vec<char>> = text.lines().map(|z| z.chars().collect()).collect();
        for s in stellen.iter().rev() {
            let von = s.spalte - 1;
            besser[s.zeile - 1].splice(von..von + s.laenge, neu.chars());
        }
        let besser: String = besser
            .iter()
            .map(|z| z.iter().collect::<String>() + "\n")
            .collect();
        let danach = lies_modell_alles(&besser);
        assert!(danach.fehler.is_empty(), "{:?}", danach.fehler);
    }
    assert_eq!(gelesen.fehler.len(), zeilen.len());
}

/// Eine Größe hat eine Art: Die zweite ist ein Lesefehler an ihrem Wort, der den Ausweg
/// nennt; wer die Größe nutzt, meldet keinen eigenen Fehler.
#[test]
fn zweite_art_an_einer_groesse() {
    let text = "quantity p [Pa] uncertain 150e5..170e5 demand \"Betriebsdruck\"\n\
                quantity q [Pa] \"Folge\"\n\
                block B: q = 2*p\n\
                point P: p = 160e5[Pa]\n";
    let gelesen = lies_modell_alles(text);
    let eigene: Vec<_> = gelesen
        .fehler
        .iter()
        .filter(|f| f.art == Fehlerart::Eigen)
        .collect();
    let [fehler] = eigene.as_slice() else {
        panic!("{:?}", gelesen.fehler);
    };
    assert_eq!(stueck(text, fehler.stelle), "demand");
    assert!(matches!(&fehler.ursache, LeseUrsache::ZweiteArt { wort } if wort == "demand"));
    assert!(
        fehler
            .ursache
            .to_string()
            .contains("in der Frage die Zeile `range`")
    );
    // Dieselbe Meldung englisch, wenn die Anfrage Englisch ist.
    let englisch =
        wirknetz_sprache::mit(wirknetz_sprache::Sprache::En, || fehler.ursache.to_string());
    assert!(
        englisch.contains("the line `range` in the question"),
        "{englisch}"
    );
}
