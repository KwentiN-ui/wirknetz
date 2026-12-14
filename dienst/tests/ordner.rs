//! Der veränderliche Ordner (M18 Teil A): Text setzen, ablehnen bei eigenen Fehlern und
//! veraltetem Stand, genau die nutzenden Modelle neu lesen, letzter guter Stand, Datei
//! anlegen, Änderung von außen, laufende Frage während einer Änderung.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{
    AnlegeAnfrage, AnlegeFehler, DateiFehler, DateiPfad, Dateiart, Eintrag, Frage, Gesetzt,
    GroesseName, MeldungsAnfrage, Meldungsart, ModellName, Modellgueltigkeit, PfadFehler,
    PruefAnfrage, PunktName, Rolle, SetzAnfrage, TextAnfrage,
};

/// Ablage im Speicher; zählt, was geschrieben wurde.
#[derive(Clone, Default)]
struct Speicher(Arc<Mutex<BTreeMap<DateiPfad, String>>>);

impl Ablage for Speicher {
    fn schreibe(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(pfad.clone(), text.to_owned());
        Ok(())
    }
    fn lege_an(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(pfad.clone(), text.to_owned());
        Ok(())
    }
}

impl Speicher {
    fn geschrieben(&self) -> BTreeMap<DateiPfad, String> {
        self.0.lock().unwrap().clone()
    }
}

fn p(text: &str) -> DateiPfad {
    DateiPfad::neu(text).unwrap()
}

/// Alle `.wn` unter einem Ordner, auch in Unterordnern.
fn dateien(wurzel: &Path) -> Vec<(DateiPfad, Quelle)> {
    let mut alle = Vec::new();
    let mut offen = vec![wurzel.to_path_buf()];
    while let Some(ordner) = offen.pop() {
        for e in std::fs::read_dir(ordner).unwrap() {
            let pfad = e.unwrap().path();
            if pfad.is_dir() {
                offen.push(pfad);
            } else if pfad.extension().is_some_and(|e| e == "wn") {
                let relativ = pfad.strip_prefix(wurzel).unwrap().to_str().unwrap();
                alle.push((
                    p(&relativ.replace('\\', "/")),
                    Quelle::Text(std::fs::read_to_string(&pfad).unwrap()),
                ));
            }
        }
    }
    alle
}

fn pruefordner() -> (Ordner, Speicher) {
    let speicher = Speicher::default();
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pruefung/modelle");
    (
        Ordner::neu(dateien(&wurzel), Box::new(speicher.clone())),
        speicher,
    )
}

fn ordner(dateien: &[(&str, &str)]) -> (Ordner, Speicher) {
    let speicher = Speicher::default();
    let o = Ordner::neu(
        dateien
            .iter()
            .map(|(pfad, text)| (p(pfad), Quelle::Text((*text).to_owned()))),
        Box::new(speicher.clone()),
    );
    (o, speicher)
}

fn eintrag(name: &str, rolle: Rolle) -> Eintrag {
    Eintrag {
        groesse: GroesseName::neu(name),
        rolle,
    }
}

fn frage(modell: &str, bekannt: &[(&str, &str)], gesucht: &[&str], start: Option<&str>) -> Frage {
    Frage {
        modell: ModellName::neu(modell),
        groessen: bekannt
            .iter()
            .map(|(n, w)| eintrag(n, Rolle::Bekannt((*w).to_owned())))
            .chain(gesucht.iter().map(|n| eintrag(n, Rolle::Gesucht)))
            .collect(),
        nachweise: vec![],
        start: start.map(PunktName::neu),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn wert(o: &Ordner, f: &Frage) -> f64 {
    o.bestand()
        .frage(f)
        .unwrap()
        .mit_zahl()
        .next()
        .unwrap()
        .wert
}

fn setze(o: &Ordner, datei: &str, text: &str) -> Gesetzt {
    o.setze(&SetzAnfrage {
        datei: p(datei),
        stand: o.stand(),
        text: text.to_owned(),
    })
    .unwrap()
}

/// Werte von `AP2_Stufe1` für die erste Stufe der Kette.
const STUFE1: [(&str, &str); 14] = [
    ("s1.T", "205.0593"),
    ("s1.n", "25"),
    ("s1.z1", "21"),
    ("s1.z2", "60"),
    ("s1.m", "0.003"),
    ("s1.a", "0.125"),
    ("s1.bw", "0.035"),
    ("s1.KHb", "1.7"),
    ("s1.fK", "290.58"),
    ("alpha", "0.3490658503988659"),
    ("KA", "1.1"),
    ("ZE", "0.1898"),
    ("sigHzul", "1200"),
    ("x_max", "1.5"),
];

const KLEIN: &str = "quantity a [m] 0..\nquantity b [m] 0..\nblock B: b = 2*a\n";

#[test]
fn text_setzen_aendert_modell_und_stand() {
    let (o, speicher) = ordner(&[("klein.wn", KLEIN)]);
    let f = frage("klein", &[("a", "3")], &["b"], None);
    assert!((wert(&o, &f) - 6.0).abs() < 1e-12);
    let vorher = o.stand();
    let neu = KLEIN.replace("2*a", "5*a");
    let Gesetzt::Gespeichert { stand, neu_gelesen } = setze(&o, "klein.wn", &neu) else {
        panic!("nicht gespeichert");
    };
    assert!(stand > vorher);
    assert_eq!(o.stand(), stand);
    assert_eq!(neu_gelesen.len(), 1);
    assert_eq!(speicher.geschrieben().get(&p("klein.wn")), Some(&neu));
    assert!((wert(&o, &f) - 15.0).abs() < 1e-12);
    let antwort = o.bestand().frage(&f).unwrap();
    assert_eq!(antwort.rechenstand.stand, stand);
    assert_eq!(antwort.rechenstand.modell, Modellgueltigkeit::Fehlerfrei);
    let text = o
        .bestand()
        .text(&TextAnfrage {
            datei: p("klein.wn"),
        })
        .unwrap();
    assert_eq!(text.text, neu);
    assert_eq!(text.stand, stand);
}

#[test]
fn eigener_fehler_wird_abgelehnt_nichts_geschrieben() {
    let (o, speicher) = ordner(&[("klein.wn", KLEIN)]);
    let vorher = o.stand();
    let falsch = KLEIN.replace("2*a", "2*ä");
    let Gesetzt::EigeneFehler { meldungen } = setze(&o, "klein.wn", &falsch) else {
        panic!("gespeichert trotz Fehler");
    };
    let [m] = meldungen.as_slice() else {
        panic!("{meldungen:?}");
    };
    assert_eq!(m.datei, p("klein.wn"));
    assert_eq!(m.art, Meldungsart::Eigen);
    assert_eq!(
        (m.stelle.zeile, m.stelle.spalte, m.stelle.laenge),
        (3, 16, 1)
    );
    assert!(speicher.geschrieben().is_empty());
    assert_eq!(o.stand(), vorher);
    assert_eq!(
        o.bestand()
            .text(&TextAnfrage {
                datei: p("klein.wn")
            })
            .unwrap()
            .text,
        KLEIN
    );
    // Prüfen ohne Speichern meldet dasselbe und ändert nichts.
    let pruefung = o.bestand().pruefe(&PruefAnfrage {
        datei: p("klein.wn"),
        text: falsch,
    });
    assert_eq!(pruefung.meldungen, meldungen);
    assert!(!pruefung.speicherbar(&p("klein.wn")));
    assert_eq!(o.stand(), vorher);
}

#[test]
fn veralteter_stand_wird_abgelehnt() {
    let (o, speicher) = ordner(&[("klein.wn", KLEIN)]);
    let alt = o.stand();
    setze(&o, "klein.wn", &KLEIN.replace("2*a", "3*a"));
    let g = o
        .setze(&SetzAnfrage {
            datei: p("klein.wn"),
            stand: alt,
            text: KLEIN.replace("2*a", "4*a"),
        })
        .unwrap();
    assert_eq!(g, Gesetzt::Veraltet { stand: o.stand() });
    assert_eq!(
        speicher.geschrieben().get(&p("klein.wn")).unwrap(),
        &KLEIN.replace("2*a", "3*a")
    );
    assert_eq!(
        o.setze(&SetzAnfrage {
            datei: p("fehlt.wn"),
            stand: o.stand(),
            text: String::new(),
        }),
        Err(DateiFehler::Unbekannt {
            datei: p("fehlt.wn")
        })
    );
}

#[test]
fn bibliothek_aendern_liest_genau_die_nutzer_neu() {
    let (o, _) = pruefordner();
    let stufe = p("bibliothek/stufe.wn");
    let liste = o.bestand().dateiliste();
    let art = |pfad: &DateiPfad| {
        liste
            .dateien
            .iter()
            .find(|e| &e.pfad == pfad)
            .unwrap()
            .art
            .clone()
    };
    assert_eq!(art(&stufe), Dateiart::Bibliothek);
    assert_eq!(art(&p("kette_mit_nutze.wn")), Dateiart::Modell);

    let ap = frage(
        "kette_mit_nutze",
        &STUFE1,
        &["s1.sigH1"],
        Some("AP2_Stufe1"),
    );
    let vorher = wert(&o, &ap);
    let text = o
        .bestand()
        .text(&TextAnfrage {
            datei: stufe.clone(),
        })
        .unwrap()
        .text;
    let neu = text.replace("Breitenfaktor Flanke", "Breitenfaktor der Flanke");
    assert_ne!(neu, text);
    let Gesetzt::Gespeichert { neu_gelesen, .. } = setze(&o, stufe.als_str(), &neu) else {
        panic!("nicht gespeichert");
    };
    let gelesen: Vec<&str> = neu_gelesen.iter().map(|n| n.datei.als_str()).collect();
    assert_eq!(gelesen, ["bibliothek/stufe.wn", "kette_mit_nutze.wn"]);
    assert!((wert(&o, &ap) / vorher - 1.0).abs() < 1e-12);

    // Eine Formel des Bausteins ändern: Das nutzende Modell rechnet neu.
    let formel = o
        .bestand()
        .text(&TextAnfrage {
            datei: stufe.clone(),
        })
        .unwrap()
        .text;
    let zeile = formel
        .lines()
        .find(|z| z.contains("sigH1") && z.contains("block"))
        .unwrap();
    let geaendert = formel.replace(zeile, &format!("{zeile} * 2"));
    assert!(matches!(
        setze(&o, stufe.als_str(), &geaendert),
        Gesetzt::Gespeichert { .. }
    ));
    let nachher = wert(&o, &ap);
    assert!(
        (nachher / vorher - 1.0).abs() > 0.01,
        "{vorher} -> {nachher}"
    );
}

#[test]
fn fehler_nur_im_nutzer_wird_gespeichert_nutzer_behaelt_letzten_guten_stand() {
    let (o, speicher) = pruefordner();
    let stufe = p("bibliothek/stufe.wn");
    let ap = frage(
        "kette_mit_nutze",
        &STUFE1,
        &["s1.sigH1"],
        Some("AP2_Stufe1"),
    );
    let vorher = wert(&o, &ap);
    let text = o
        .bestand()
        .text(&TextAnfrage {
            datei: stufe.clone(),
        })
        .unwrap()
        .text;
    // Für sich fehlerfrei, im Nutzer fehlt der Baustein Stufe.
    let umbenannt = text.replace("component Stufe", "component Stufe2");
    let Gesetzt::Gespeichert { stand, neu_gelesen } = setze(&o, stufe.als_str(), &umbenannt) else {
        panic!("nicht gespeichert");
    };
    assert_eq!(speicher.geschrieben().get(&stufe), Some(&umbenannt));
    let nutzer = neu_gelesen
        .iter()
        .find(|n| n.datei.als_str() == "kette_mit_nutze.wn")
        .unwrap();
    assert!(!nutzer.meldungen.is_empty());
    // Frage rechnet weiter auf dem letzten guten Stand und sagt das.
    let antwort = o.bestand().frage(&ap).unwrap();
    assert!((antwort.mit_zahl().next().unwrap().wert / vorher - 1.0).abs() < 1e-12);
    assert_eq!(antwort.rechenstand.stand, stand);
    assert!(matches!(
        antwort.rechenstand.modell,
        Modellgueltigkeit::LetzterGuterStand { .. }
    ));
    let meldungen = o
        .bestand()
        .meldungen(&MeldungsAnfrage {
            modell: p("kette_mit_nutze.wn"),
        })
        .unwrap();
    assert_eq!(meldungen.meldungen, nutzer.meldungen);
    // Einmal gelesen, in jeder Sprache: eine englische Anfrage bekommt englische Sätze.
    let englisch = wirknetz_sprache::mit(wirknetz_sprache::Sprache::En, || {
        o.bestand()
            .meldungen(&MeldungsAnfrage {
                modell: p("kette_mit_nutze.wn"),
            })
            .unwrap()
    });
    let (de, en) = (&meldungen.meldungen[0], &englisch.meldungen[0]);
    assert_eq!(de.stelle, en.stelle);
    assert_ne!(de.satz, en.satz);
    assert!(en.satz.contains("component"), "{}", en.satz);
    // Zurück: wieder fehlerfrei.
    setze(&o, stufe.als_str(), &text);
    assert_eq!(
        o.bestand().frage(&ap).unwrap().rechenstand.modell,
        Modellgueltigkeit::Fehlerfrei
    );
}

#[test]
fn datei_anlegen_und_ein_kleines_modell_tippen() {
    let (o, speicher) = ordner(&[("klein.wn", KLEIN)]);
    for (pfad, fehler) in [
        ("../x.wn", AnlegeFehler::Pfad(PfadFehler::Glied)),
        ("x.txt", AnlegeFehler::Pfad(PfadFehler::Endung)),
        ("/x.wn", AnlegeFehler::Pfad(PfadFehler::Absolut)),
        (
            "klein.wn",
            AnlegeFehler::Vorhanden {
                pfad: p("klein.wn"),
            },
        ),
    ] {
        assert_eq!(
            o.lege_an(&AnlegeAnfrage {
                pfad: pfad.to_owned()
            }),
            Err(fehler),
            "{pfad}"
        );
    }
    let a = o
        .lege_an(&AnlegeAnfrage {
            pfad: "neu/zwei.wn".into(),
        })
        .unwrap();
    assert_eq!(a.pfad, p("neu/zwei.wn"));
    assert_eq!(o.stand(), a.stand);
    assert_eq!(speicher.geschrieben().get(&a.pfad), Some(&String::new()));
    let text = "quantity x [m] 0..\nquantity y [m] 0..\nblock Y: y = x + 1[m]\npoint P: x = 2[m]\n";
    assert!(matches!(
        setze(&o, "neu/zwei.wn", text),
        Gesetzt::Gespeichert { .. }
    ));
    assert!((wert(&o, &frage("neu/zwei", &[("x", "2")], &["y"], Some("P"))) - 3.0).abs() < 1e-12);
}

#[test]
fn aenderung_von_aussen_auch_mit_fehlern() {
    let (o, _) = ordner(&[("klein.wn", KLEIN)]);
    let f = frage("klein", &[("a", "3")], &["b"], None);
    let vorher = o.stand();
    // Echo des eigenen Schreibens: nichts geändert.
    assert_eq!(
        o.von_aussen(&p("klein.wn"), Some(Quelle::Text(KLEIN.to_owned()))),
        None
    );
    let s = o
        .von_aussen(
            &p("klein.wn"),
            Some(Quelle::Text(KLEIN.replace("2*a", "7*a"))),
        )
        .unwrap();
    assert!(s > vorher);
    assert!((wert(&o, &f) - 21.0).abs() < 1e-12);
    // Mit Fehler: Text übernommen, Modell bleibt beim letzten guten Stand.
    let falsch = KLEIN.replace("2*a", "7*");
    o.von_aussen(&p("klein.wn"), Some(Quelle::Text(falsch.clone())))
        .unwrap();
    let b = o.bestand();
    assert_eq!(
        b.text(&TextAnfrage {
            datei: p("klein.wn")
        })
        .unwrap()
        .text,
        falsch
    );
    assert!((wert(&o, &f) - 21.0).abs() < 1e-12);
    let gueltig = b.frage(&f).unwrap().rechenstand.modell;
    assert!(
        matches!(&gueltig, Modellgueltigkeit::LetzterGuterStand { meldungen, erste }
            if *meldungen >= 1 && erste.datei == p("klein.wn") && erste.stelle.zeile == 3),
        "{gueltig:?}"
    );
    // Verschwunden: das Modell ist nicht mehr bekannt.
    o.von_aussen(&p("klein.wn"), None).unwrap();
    assert!(!o.bestand().kennt(&ModellName::neu("klein")));
}

#[test]
fn nur_lesend_lehnt_setzen_und_anlegen_ab() {
    let (o, speicher) = ordner(&[("klein.wn", KLEIN)]);
    let o = o.nur_lesend();
    assert_eq!(
        setze(&o, "klein.wn", &KLEIN.replace("2*a", "7*a")),
        Gesetzt::NurLesen
    );
    assert_eq!(
        o.lege_an(&AnlegeAnfrage {
            pfad: "neu.wn".into()
        }),
        Err(AnlegeFehler::NurLesen)
    );
    assert!(speicher.geschrieben().is_empty());
    // Von außen nimmt er weiter auf.
    assert!(
        o.von_aussen(
            &p("klein.wn"),
            Some(Quelle::Text(KLEIN.replace("2*a", "7*a")))
        )
        .is_some()
    );
}

#[test]
fn laufende_frage_endet_auf_ihrem_stand() {
    // Eine Anfrage hält ihren Bestand: Ein zweiter Faden setzt währenddessen einen Text,
    // die Antwort der ersten gehört zum alten Stand und stimmt mit ihm.
    let (o, _) = ordner(&[("klein.wn", KLEIN)]);
    let o = Arc::new(o);
    let f = frage("klein", &[("a", "3")], &["b"], None);
    let bestand = o.bestand();
    let alt = bestand.stand();
    let schreiber = {
        let o = Arc::clone(&o);
        std::thread::spawn(move || {
            for k in 3..50 {
                let text = KLEIN.replace("2*a", &format!("{k}*a"));
                assert!(matches!(
                    setze(&o, "klein.wn", &text),
                    Gesetzt::Gespeichert { .. }
                ));
            }
        })
    };
    for _ in 0..200 {
        let a = bestand.frage(&f).unwrap();
        assert_eq!(a.rechenstand.stand, alt);
        assert!((a.mit_zahl().next().unwrap().wert - 6.0).abs() < 1e-12);
    }
    schreiber.join().unwrap();
    assert!((wert(&o, &f) - 147.0).abs() < 1e-9);
}

/// Kette wie `kern/tests/gross.rs`: Ring `i` hängt über `x_(i-1)` am vorigen.
fn kette(ringe: usize) -> String {
    use std::fmt::Write as _;
    let mut text = String::from("quantity x0 [1] 0..\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

/// Bestes von `n` Läufen.
fn bestes_von(n: usize, mut f: impl FnMut()) -> std::time::Duration {
    (0..n)
        .map(|_| {
            let t = std::time::Instant::now();
            f();
            t.elapsed()
        })
        .min()
        .unwrap()
}

/// A6: Setzen an `getriebe_kette.wn` unter 20 ms (Release), Prüfen nicht langsamer als
/// Setzen: streng an der Kette mit 100 000 Blöcken, grob an `getriebe_kette.wn`.
#[test]
fn zeit_setzen_und_pruefen() {
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../modelle");
    let text = std::fs::read_to_string(wurzel.join("getriebe_kette.wn")).unwrap();
    let (o, _) = ordner(&[("getriebe_kette.wn", &text)]);
    // Setzen und Prüfen laufen abwechselnd, damit beide dieselbe Last sehen: In der CI
    // laufen andere Tests gleichzeitig (nextest), und bei Zeiten unter einer Millisekunde
    // verschob ein Lastschub zwischen zwei getrennten Messreihen den Vergleich.
    let mut k = 0_u32;
    let mut setzen = std::time::Duration::MAX;
    let mut pruefen = std::time::Duration::MAX;
    for _ in 0..21 {
        setzen = setzen.min(bestes_von(1, || {
            k += 1;
            let neu = format!("{text}\n# Änderung {k}\n");
            assert!(matches!(
                setze(&o, "getriebe_kette.wn", &neu),
                Gesetzt::Gespeichert { .. }
            ));
        }));
        pruefen = pruefen.min(bestes_von(1, || {
            let p = o.bestand().pruefe(&PruefAnfrage {
                datei: p("getriebe_kette.wn"),
                text: text.clone(),
            });
            assert!(
                p.meldungen.iter().all(|m| m.bau.is_some()),
                "{:?}",
                p.meldungen
            );
        }));
    }

    let gross = kette(33_334);
    let (o, _) = ordner(&[("kette.wn", &gross)]);
    let mut k = 0_u32;
    let setzen_kette = bestes_von(3, || {
        k += 1;
        let neu = format!("{gross}# {k}\n");
        assert!(matches!(
            setze(&o, "kette.wn", &neu),
            Gesetzt::Gespeichert { .. }
        ));
    });
    let pruefen_kette = bestes_von(3, || {
        let p = o.bestand().pruefe(&PruefAnfrage {
            datei: p("kette.wn"),
            text: gross.clone(),
        });
        assert!(p.meldungen.iter().all(|m| m.bau.is_some()));
        println!("Hinweise vom Bauen an der Kette: {}", p.meldungen.len());
    });
    println!(
        "Setzen getriebe_kette {setzen:.2?}, Prüfen {pruefen:.2?}; \
         Kette 100 002 Blöcke: Setzen {setzen_kette:.2?}, Prüfen {pruefen_kette:.2?}"
    );
    if !cfg!(debug_assertions) {
        assert!(setzen < std::time::Duration::from_millis(20), "{setzen:?}");
        // Prüfen ist sonst rund 15 % schneller. Streng (10 % Spielraum) an der Kette: Bei
        // einer halben Sekunde je Messung verschiebt Rauschen das Verhältnis nicht. An
        // getriebe_kette (unter 1 ms) kippte ein Lastschub der CI den Vergleich (302 µs
        // gegen 268 µs); dort nur grob, mit absoluter Untergrenze für den Spielraum.
        assert!(
            pruefen_kette <= setzen_kette + setzen_kette / 10,
            "Kette: Prüfen {pruefen_kette:?} langsamer als Setzen {setzen_kette:?}"
        );
        let spiel = (setzen / 10).max(std::time::Duration::from_micros(250));
        assert!(
            pruefen <= setzen + spiel,
            "Prüfen {pruefen:?} langsamer als Setzen {setzen:?}"
        );
    }
}
