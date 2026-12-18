//! Werkzeugblöcke (GUI Scheibe 8): Vertrag zwischen Oberfläche, Dienst und Kern für die
//! allgemeinen Nachrichten Öffnen, Befehl und Ziehen, am Beispiel der Skizze.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{
    Befehl, BefehlAnfrage, Befehlsergebnis, Bestimmtheit, DateiPfad, Ebenenwahl, Skizzenbefehl,
    UebersichtAnfrage, WerkzeugAnfrage, Werkzeugart, Werkzeugbefehl, Werkzeugeigen, Werkzeuggriff,
    Werkzeuginhalt, Werkzeuglage, Werkzeugstand, Wertquelle, ZiehAnfrage,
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

const ROHR: &str = include_str!("../../modelle/rechteckrohr.wn");

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

fn ordner() -> Ordner {
    Ordner::neu(
        [(p("rohr.wn"), Quelle::Text(ROHR.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn oeffne(ord: &Ordner, werte: Wertquelle) -> Werkzeugstand {
    ord.bestand()
        .werkzeug(&WerkzeugAnfrage {
            datei: p("rohr.wn"),
            werkzeug: "Profil".to_owned(),
            werte,
        })
        .unwrap()
        .unwrap()
}

fn befehl(ord: &Ordner, b: Werkzeugbefehl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("rohr.wn"),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: Befehl::Werkzeug {
            werkzeug: "Profil".to_owned(),
            befehl: b,
        },
        nur_vorschau: false,
    })
    .unwrap()
}

fn text(ord: &Ordner) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage {
            datei: p("rohr.wn"),
        })
        .unwrap()
        .text
}

fn ergebnis(s: &Werkzeugstand, f: &str) -> f64 {
    s.ergebnisse
        .iter()
        .find(|e| e.funktion == f)
        .and_then(|e| e.wert)
        .unwrap()
}

/// Öffnen: Kopf, Zeilen, Ergebnisse der Zeichnung; mit den Werten einer Frage die
/// gebundenen Maße erfüllt. Die Übersicht nennt das Werkzeug.
#[test]
fn oeffnen_mit_und_ohne_werte() {
    let ord = ordner();
    let s = oeffne(&ord, Wertquelle::Zeichnung);
    assert_eq!(s.kopf.art, Werkzeugart::Skizze);
    assert_eq!(s.kopf.einheit.as_deref(), Some("mm"));
    assert_eq!(
        s.kopf.zeilen.len(),
        26,
        "8 Punkte, 8 Linien, 10 Bedingungen"
    );
    assert_eq!(s.frei, 0, "die Lage im Ganzen legt der Kern selbst fest");
    let Werkzeuginhalt::Skizze(bild) = &s.inhalt;
    assert_eq!(bild.konturen.len(), 2);
    assert_eq!(bild.konturen.iter().filter(|k| k.loch).count(), 1);
    // 60×40 außen, 50×30 innen.
    assert!((ergebnis(&s, "area") - (2400.0 - 1500.0)).abs() < 1e-6);
    let bindung = |n: &str| s.bindungen.iter().find(|b| b.name == n).unwrap();
    assert_eq!(bindung("t").wert, None);
    assert!(s.fragen.contains(&"Durchbiegung".to_owned()));

    let s = oeffne(&ord, Wertquelle::Frage("Durchbiegung".to_owned()));
    assert_eq!(s.werte, Wertquelle::Frage("Durchbiegung".to_owned()));
    assert!(s.unerfuellbar.is_none());
    // b = 80, h = 50, t = 4.
    let flaeche = 80.0 * 50.0 - 72.0 * 42.0;
    assert!(
        (ergebnis(&s, "area") - flaeche).abs() < 1e-6,
        "{:?}",
        s.ergebnisse
    );
    let Werkzeuginhalt::Skizze(bild) = &s.inhalt;
    let d = bild
        .bedingungen
        .iter()
        .find(|b| b.werte.first().is_some_and(|w| w.text == "b"))
        .unwrap();
    assert_eq!(d.werte[0].wert, Some(80.0));
    assert!(
        bild.elemente
            .iter()
            .all(|e| e.bestimmt == Bestimmtheit::Bestimmt || e.bestimmt == Bestimmtheit::Frei)
    );

    // Ist t gesucht, zeigt die Skizze die gelöste Frage: t folgt aus f = 8 mm, alle vier
    // Wände gleich dick, der Querschnitt symmetrisch.
    let s = oeffne(&ord, Wertquelle::Frage("Wanddicke".to_owned()));
    assert!(s.unerfuellbar.is_none(), "{:?}", s.unerfuellbar);
    let t = s
        .bindungen
        .iter()
        .find(|b| b.name == "t")
        .unwrap()
        .wert
        .unwrap();
    assert!((1.0..20.0).contains(&t), "t = {t}");
    assert!(ergebnis(&s, "inertia_xy").abs() < 1e-6 * ergebnis(&s, "inertia_x"));
    let flaeche = 80.0 * 50.0 - (80.0 - 2.0 * t) * (50.0 - 2.0 * t);
    assert!((ergebnis(&s, "area") - flaeche).abs() < 1e-6 * flaeche);

    let u = ord
        .bestand()
        .uebersicht(&UebersichtAnfrage {
            datei: p("rohr.wn"),
            unter: None,
        })
        .unwrap();
    assert_eq!(u.werkzeuge.len(), 1);
    assert_eq!(u.werkzeuge[0].name, "Profil");
}

/// Ziehen löst live und speichert nichts; die Lagen als Befehl schreiben nur geänderte
/// Punkte; Rückgängig über den Text wie jeder Befehl.
#[test]
fn ziehen_und_lagen_schreiben() {
    let ord = ordner();
    let vorher = text(&ord);
    let a = ord
        .bestand()
        .ziehe_werkzeug(&ZiehAnfrage {
            datei: p("rohr.wn"),
            werkzeug: "Profil".to_owned(),
            werte: Wertquelle::Frage("Durchbiegung".to_owned()),
            griff: Werkzeuggriff::Skizzenpunkt("C".to_owned()),
            ziel: [100.0, 60.0],
        })
        .unwrap();
    let Some(Werkzeuglage::Skizze(lagen)) = a.lage else {
        panic!("keine Lage");
    };
    // b und h gebunden: Die Skizze verschiebt sich als Ganzes, C landet am Ziel.
    assert!((lagen[2][0] - 100.0).abs() < 1e-6 && (lagen[2][1] - 60.0).abs() < 1e-6);
    assert!((lagen[0][0] - 20.0).abs() < 1e-6 && (lagen[0][1] - 10.0).abs() < 1e-6);
    assert_eq!(text(&ord), vorher, "Ziehen speichert nicht");

    let erg = befehl(
        &ord,
        Werkzeugbefehl::Eigen(Werkzeugeigen::Skizze(Skizzenbefehl::Lagen(vec![(
            "B".to_owned(),
            70.0,
            0.0,
        )]))),
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord);
    assert!(
        t.contains("point B  70,   0")
            || t.contains("point B 70, 0")
            || t.contains("point B  70, 0"),
        "{t}"
    );
    assert_eq!(t.lines().count(), vorher.lines().count());
}

/// Entfernen nimmt mit, was am Entfernten hängt; Wert setzen bindet ein Maß.
#[test]
fn entfernen_und_binden() {
    let ord = ordner();
    let s = oeffne(&ord, Wertquelle::Zeichnung);
    let Werkzeuginhalt::Skizze(bild) = &s.inhalt;
    // Die innere Kontur entfernen (ihre vier Linien): mit ihren Maßen und den Punkten,
    // die dann kein Element mehr nutzt.
    let innen: Vec<usize> = bild
        .elemente
        .iter()
        .filter(|e| e.form.punkte().iter().all(|&p| p >= 4))
        .map(|e| e.zeile)
        .collect();
    assert_eq!(innen.len(), 4);
    let erg = befehl(&ord, Werkzeugbefehl::Entfernen(innen));
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord);
    assert!(!t.contains("line E F"), "{t}");
    assert!(!t.contains("distance A B, E F"), "{t}");
    assert!(!t.contains("point E"), "{t}");
    assert!(t.contains("distance A B = b"), "{t}");

    let s = oeffne(&ord, Wertquelle::Zeichnung);
    let Werkzeuginhalt::Skizze(bild) = &s.inhalt;
    let b = bild
        .bedingungen
        .iter()
        .find(|b| b.werte.first().is_some_and(|w| w.text == "h"))
        .unwrap();
    let erg = befehl(
        &ord,
        Werkzeugbefehl::WertSetzen {
            zeile: b.zeile,
            wert: "45[mm]".to_owned(),
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert!(text(&ord).contains("distance B C = 45[mm]"));
}

/// Ein neues Werkzeug anlegen: leerer Abschnitt, freier Name.
#[test]
fn anlegen() {
    let ord = ordner();
    let erg = ord
        .befehl(&BefehlAnfrage {
            datei: p("rohr.wn"),
            ebene: Ebenenwahl::Oberste,
            stand: ord.stand(),
            befehl: Befehl::WerkzeugAnlegen {
                art: Werkzeugart::Skizze,
                name: "Profil".to_owned(),
            },
            nur_vorschau: false,
        })
        .unwrap();
    let Befehlsergebnis::Gespeichert { waehle, .. } = erg else {
        panic!("{erg:?}");
    };
    assert_eq!(waehle.as_deref(), Some("werkzeug:Profil2"));
    assert!(text(&ord).contains("sketch Profil2 [mm]\nend"));
}

/// Eine Skizze kopieren: Die Kopie steht direkt hinter dem Original unter dem nächsten
/// freien Namen, ihre Punkte und Bedingungen sind dieselben; der Name kommt zurück.
#[test]
fn kopieren() {
    let ord = ordner();
    let erg = ord
        .befehl(&BefehlAnfrage {
            datei: p("rohr.wn"),
            ebene: Ebenenwahl::Oberste,
            stand: ord.stand(),
            befehl: Befehl::WerkzeugKopieren {
                werkzeug: "Profil".to_owned(),
            },
            nur_vorschau: false,
        })
        .unwrap();
    let Befehlsergebnis::Gespeichert { waehle, .. } = erg else {
        panic!("{erg:?}");
    };
    assert_eq!(waehle.as_deref(), Some("werkzeug:Profil2"));
    let t = text(&ord);
    let original = t.find("sketch Profil [").unwrap();
    let kopie = t.find("sketch Profil2 [").unwrap();
    assert!(original < kopie, "{t}");
    let abschnitt = |von: usize| {
        let rest = t.get(von..).unwrap();
        let ende = rest.find("\nend").unwrap();
        rest.get(rest.find('\n').unwrap()..ende).unwrap().to_owned()
    };
    assert_eq!(abschnitt(original), abschnitt(kopie));
    // Ein Werkzeug, das es nicht gibt, ändert nichts.
    let vorher = text(&ord);
    let erg = ord
        .befehl(&BefehlAnfrage {
            datei: p("rohr.wn"),
            ebene: Ebenenwahl::Oberste,
            stand: ord.stand(),
            befehl: Befehl::WerkzeugKopieren {
                werkzeug: "Gibtsnicht".to_owned(),
            },
            nur_vorschau: false,
        })
        .unwrap();
    assert!(
        !matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert_eq!(text(&ord), vorher);
}

/// Im Bild der Ebene ist die Skizze ein Knoten mit Umriss: Ihre inneren Größen und Blöcke
/// stehen nicht einzeln da, Kanten führen zu den gebundenen Größen und zu den Blöcken, die
/// ihre Ergebnisse nutzen. Die Bilanz nennt den Anteil der Skizze.
#[test]
fn knoten_in_der_ebene() {
    use protokoll::{EbenenAnfrage, Ebenenelement, Ebeneninhalt};
    let ord = ordner();
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("rohr.wn"),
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
    let name = |e: &Ebenenelement| match e {
        Ebenenelement::Groesse(g) => g.name.to_string(),
        Ebenenelement::Block(b) => b.name.to_string(),
        Ebenenelement::Auswahl(a) => a.name.to_string(),
        Ebenenelement::Teil { name, .. } => name.to_string(),
        Ebenenelement::Werkzeug(w) => format!("werkzeug:{}", w.name),
    };
    let namen: Vec<String> = l.knoten.iter().map(|k| name(&k.element)).collect();
    assert!(!namen.iter().any(|n| n.starts_with("Profil")), "{namen:?}");
    let nr = namen.iter().position(|n| n == "werkzeug:Profil").unwrap();
    let Ebenenelement::Werkzeug(w) = &l.knoten[nr].element else {
        panic!("kein Werkzeug")
    };
    assert_eq!(w.umriss.len(), 8, "acht Linien");
    let nachbarn: Vec<&str> = l
        .verbindungen
        .iter()
        .filter_map(|v| {
            let (a, b) = (v.a.stelle(), v.b.stelle());
            if a == nr {
                Some(namen[b].as_str())
            } else if b == nr {
                Some(namen[a].as_str())
            } else {
                None
            }
        })
        .collect();
    for n in ["b", "h", "t", "Flächenmoment", "Fläche"] {
        assert!(nachbarn.contains(&n), "{n} fehlt in {nachbarn:?}");
    }
    assert_eq!(bild.bau.werkzeuge.len(), 1);
    assert_eq!(bild.bau.werkzeuge[0].name, "Profil");
}

/// Umbenennen eines Werkzeugs aus der Oberfläche: Kopf und alle Verweise (`f(Name)`) folgen.
#[test]
fn umbenennen() {
    let ord = ordner();
    let erg = ord
        .befehl(&BefehlAnfrage {
            datei: p("rohr.wn"),
            ebene: Ebenenwahl::Oberste,
            stand: ord.stand(),
            befehl: Befehl::Umbenennen {
                element: "werkzeug:Profil".to_owned(),
                neu: "Querschnitt".to_owned(),
            },
            nur_vorschau: false,
        })
        .unwrap();
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord);
    assert!(t.contains("sketch Querschnitt [mm]"), "{t}");
    assert!(t.contains("Querschnitt.inertia_x()"), "{t}");
    assert!(
        !t.contains("(Profil)") && !t.contains("sketch Profil"),
        "{t}"
    );
}

/// Werte aus einem Punkt der Datei: Die gebundenen Maße nehmen die Werte des Punkts an;
/// der Stand nennt die Punkte, aus denen Werte kommen können.
#[test]
fn oeffnen_mit_werten_eines_punkts() {
    let text = format!("{ROHR}\npoint Gross: b = 100[mm], h = 60[mm], t = 5[mm]\n");
    let ord = Ordner::neu(
        [(p("rohr.wn"), Quelle::Text(text))],
        Box::new(Speicher::default()),
    );
    let s = oeffne(&ord, Wertquelle::Zeichnung);
    assert_eq!(s.punkte, ["Gross"]);
    let s = oeffne(&ord, Wertquelle::Punkt("Gross".to_owned()));
    assert_eq!(s.werte, Wertquelle::Punkt("Gross".to_owned()));
    assert!(s.unerfuellbar.is_none(), "{:?}", s.unerfuellbar);
    let flaeche = 100.0 * 60.0 - 90.0 * 50.0;
    assert!(
        (ergebnis(&s, "area") - flaeche).abs() < 1e-6,
        "{:?}",
        s.ergebnisse
    );
    let bindung = |n: &str| s.bindungen.iter().find(|b| b.name == n).unwrap();
    assert_eq!(bindung("t").wert, Some(5.0));
    // Ein unbekannter Punkt gilt als Zeichnung.
    let s = oeffne(&ord, Wertquelle::Punkt("Fehlt".to_owned()));
    assert_eq!(s.werte, Wertquelle::Zeichnung);
}
