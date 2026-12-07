//! M24 Teil 1: Kataloge und Auswahlen bearbeiten. Zellen, Zeilen und Spalten ändern nur
//! ihre Zeilen, ein neuer Katalog entsteht aus einem Entwurf, und das Modell sagt, wo jede
//! Zelle im Text steht.
#![expect(
    clippy::unwrap_used,
    clippy::too_many_lines,
    reason = "Tests: Abbruch bei verletzter Annahme"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::entwurf::Entwurf;
use wirknetz_kern::quelltext::{
    Aenderungsfehler, Elementart, Quelltext, Wahlort, Zeilenort, Zeilenverlust,
};
use wirknetz_kern::textstelle::Stelle;
use wirknetz_kern::umbenennen::benenne_um;
use wirknetz_kern::verzeichnis::{Sichtbereich, Ziel};
use wirknetz_kern::{Hinweisursache, LeseUrsache, Modell};

const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const STUFE: &str = include_str!("../../modelle/getriebestufe_diskret.wn");

/// Das Modell eines Quelltexts ohne Fehler; Schreiben und Lesen geben dasselbe.
fn modell(q: &Quelltext) -> Modell {
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    rund(q);
    gelesen.modell.unwrap()
}

/// Schreiben und Lesen geben dasselbe.
fn rund(q: &Quelltext) {
    assert_eq!(Quelltext::lies(&q.schreibe()), *q);
}

/// Das Stück des Texts an einer Stelle.
fn stueck(text: &str, stelle: Stelle) -> String {
    text.lines()
        .nth(stelle.zeile - 1)
        .unwrap()
        .chars()
        .skip(stelle.spalte - 1)
        .take(stelle.laenge)
        .collect()
}

/// Die Zeilen, die nur in einem der Texte stehen: (nur alt, nur neu).
fn geaendert<'a>(alt: &'a str, neu: &'a str) -> (Vec<&'a str>, Vec<&'a str>) {
    (
        alt.lines()
            .filter(|z| !neu.lines().any(|n| n == *z))
            .collect(),
        neu.lines()
            .filter(|z| !alt.lines().any(|a| a == *z))
            .collect(),
    )
}

/// Der Katalog als Text: seine Zeilen vom Kopf an.
fn katalog<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let kopf = format!("katalog {name}:");
    text.lines()
        .skip_while(|z| !z.starts_with(&kopf))
        .take_while(|z| !z.trim().is_empty())
        .collect()
}

#[test]
fn zelle_setzen_aendert_nur_die_zahl() {
    let mut q = Quelltext::lies(KRAN);
    q.setze_katalogzelle(None, "Werkstoff", "S355", "preis", "1.2e0")
        .unwrap();
    q.setze_katalogzelle(None, " Werkstoff", " S235 ", "sig_y ", " 240e6 ")
        .unwrap();
    let neu = q.schreibe();
    assert_eq!(
        geaendert(KRAN, &neu),
        (
            vec!["  S235: 235e6, 1.0", "  S355: 355e6, 1.15"],
            vec!["  S235: 240e6, 1.0", "  S355: 355e6, 1.2e0"]
        )
    );
    let m = modell(&q);
    // Der Wert wirkt: Die Spalte des Katalogs trägt ihn.
    let auswahl = m.auswahl_id("Werkstoff").unwrap();
    let stellen = m.katalogstellen(auswahl).unwrap();
    assert_eq!(stueck(&neu, stellen.zeilen[1].werte[1]), "1.2e0");
}

#[test]
fn zelle_behaelt_abstaende_und_kommentar() {
    let text = "groesse a [1]\ngroesse b [1]\nkatalog K: a , b\r\n\tx :  1 ,\t2   # eins\r\n\
                # dazwischen\r\n\n\ty: 3, 2*pi\r\n";
    let mut q = Quelltext::lies(text);
    q.setze_katalogzelle(None, "K", "x", "b", "2.5").unwrap();
    q.setze_katalogzelle(None, "K", "y", "a", "1/3").unwrap();
    assert_eq!(
        q.schreibe(),
        "groesse a [1]\ngroesse b [1]\nkatalog K: a , b\r\n\tx :  1 ,\t2.5   # eins\r\n\
         # dazwischen\r\n\n\ty: 1/3, 2*pi\r\n"
    );
    modell(&q);
}

#[test]
fn zeile_anlegen_steht_wie_die_nachbarn() {
    let mut q = Quelltext::lies(KRAN);
    let ergebnis = q
        .fuege_katalogzeile_ein(
            None,
            "Werkstoff",
            "S690",
            &["690e6", "1.9"],
            Zeilenort::AmEnde,
        )
        .unwrap();
    assert!(ergebnis.tabellen.is_empty());
    q.fuege_katalogzeile_ein(
        None,
        "Werkstoff",
        "S275",
        &["275e6", "1.05"],
        Zeilenort::Nach("S235"),
    )
    .unwrap();
    let neu = q.schreibe();
    assert_eq!(
        katalog(&neu, "Werkstoff"),
        [
            "katalog Werkstoff: sig_y, preis",
            "  S235: 235e6, 1.0",
            "  S275: 275e6, 1.05",
            "  S355: 355e6, 1.15",
            "  S460: 460e6, 1.35",
            "  S690: 690e6, 1.9",
        ]
    );
    assert_eq!(geaendert(KRAN, &neu).0, Vec::<&str>::new());
    let m = modell(&q);
    let auswahl = m.auswahl(m.auswahl_id("Werkstoff").unwrap()).unwrap();
    assert_eq!(auswahl.zeilen().len(), 5);
    // In einem formatierten Text lässt der Formatierer die neue Zeile stehen.
    let mut q = Quelltext::lies(&Quelltext::lies(KRAN).formatiert().text);
    q.fuege_katalogzeile_ein(
        None,
        "Werkstoff",
        "S420",
        &["420e6", "1.3"],
        Zeilenort::Nach("S355"),
    )
    .unwrap();
    assert_eq!(q.formatiert().text, q.schreibe());
}

#[test]
fn zeile_anlegen_nimmt_die_spalten_der_nachbarzeile() {
    let mut q = Quelltext::lies(STUFE);
    let ergebnis = q
        .fuege_katalogzeile_ein(
            None,
            "Qualitaet",
            "Q9",
            &["120", "1.6"],
            Zeilenort::Nach("Q8"),
        )
        .unwrap();
    // Die Stufentabelle je Qualitaet nennt die neue Zeile noch nicht: Der Befehl sagt es,
    // das Lesen meldet es an der Tabelle.
    assert_eq!(ergebnis.tabellen, ["Linienlastfaktor"]);
    let neu = q.schreibe();
    assert_eq!(
        katalog(&neu, "Qualitaet"),
        [
            "katalog Qualitaet: K, KHb",
            "  Q8:  90,  1.5",
            "  Q9:  120, 1.6",
            "  Q10: 174, 1.7",
            "  Q12: 400, 2",
        ]
    );
    rund(&q);
    let fehler = q.modell().fehler;
    assert_eq!(fehler.len(), 1, "{fehler:?}");
    assert!(matches!(
        fehler[0].ursache,
        LeseUrsache::SpaltenUngleichAuswahl { .. }
    ));
    assert!(
        neu.lines()
            .nth(fehler[0].stelle.zeile - 1)
            .unwrap()
            .contains("je:")
    );
}

#[test]
fn zeile_entfernen_meldet_punkt_und_frage() {
    // Der Punkt Beispielkran wählt S235.
    let mut q = Quelltext::lies(KRAN);
    let Zeilenverlust { wahlen, .. } = q.entferne_katalogzeile(None, "Werkstoff", "S235").unwrap();
    let neu = q.schreibe();
    assert_eq!(geaendert(KRAN, &neu), (vec!["  S235: 235e6, 1.0"], vec![]));
    let [wahl] = wahlen.as_slice() else {
        panic!("{wahlen:?}");
    };
    assert_eq!(wahl.ort, Wahlort::Punkt("Beispielkran".to_owned()));
    assert_eq!(stueck(&neu, wahl.stelle), "S235");
    rund(&q);
    // Im Punkt ist die unbekannte Zeile heute ein Lesefehler an ihrem Wert; der Punkt
    // fehlt dann im Modell, der Rest ist da.
    let gelesen = q.modell();
    let [fehler] = gelesen.fehler.as_slice() else {
        panic!("{:?}", gelesen.fehler);
    };
    assert!(matches!(
        fehler.ursache,
        LeseUrsache::UnbekannteAuswahlzeile { .. }
    ));
    assert_eq!(fehler.stelle, wahl.stelle);
    let m = gelesen.modell.unwrap();
    assert!(m.punkt("Beispielkran").is_none());
    assert_eq!(m.fragen().len(), 1);

    // Die Frage Kosten wählt S355: Dort ist es ein Hinweis, kein Fehler.
    let mut q = Quelltext::lies(KRAN);
    let Zeilenverlust { wahlen, .. } = q.entferne_katalogzeile(None, "Werkstoff", "S355").unwrap();
    let neu = q.schreibe();
    let [wahl] = wahlen.as_slice() else {
        panic!("{wahlen:?}");
    };
    assert_eq!(wahl.ort, Wahlort::Frage("Kosten".to_owned()));
    assert_eq!(stueck(&neu, wahl.stelle), "S355");
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(
        gelesen
            .hinweise
            .iter()
            .any(|h| matches!(h.ursache, Hinweisursache::Frage { .. })
                && h.stelle.zeile == wahl.stelle.zeile),
        "{:?}",
        gelesen.hinweise
    );
}

#[test]
fn zeile_entfernen_meldet_die_stufentabelle() {
    let mut q = Quelltext::lies(STUFE);
    let Zeilenverlust { wahlen, .. } = q.entferne_katalogzeile(None, "Qualitaet", "Q10").unwrap();
    let neu = q.schreibe();
    assert_eq!(geaendert(STUFE, &neu), (vec!["  Q10: 174, 1.7"], vec![]));
    let orte: Vec<&Wahlort> = wahlen.iter().map(|w| &w.ort).collect();
    assert_eq!(
        orte,
        [
            &Wahlort::Block("Linienlastfaktor".to_owned()),
            &Wahlort::Punkt("AP2_Stufe1".to_owned())
        ]
    );
    for wahl in &wahlen {
        assert_eq!(stueck(&neu, wahl.stelle), "Q10");
    }
    rund(&q);
}

#[test]
fn zeile_entfernen_nimmt_den_kommentar_darueber_mit() {
    let text =
        "groesse a [1]\nkatalog K: a\n  x: 1\n  # die zweite\n  y: 2\n\n  z: 3\n\npunkt P: a = 1\n";
    let mut q = Quelltext::lies(text);
    q.entferne_katalogzeile(None, "K", "y").unwrap();
    assert_eq!(
        q.schreibe(),
        "groesse a [1]\nkatalog K: a\n  x: 1\n\n  z: 3\n\npunkt P: a = 1\n"
    );
    rund(&q);
    // Die letzte Zeile des Stücks: Die Leerzeile davor steht danach hinter dem Katalog.
    q.entferne_katalogzeile(None, "K", "z").unwrap();
    assert_eq!(
        q.schreibe(),
        "groesse a [1]\nkatalog K: a\n  x: 1\n\n\npunkt P: a = 1\n"
    );
    modell(&q);
    assert_eq!(
        q.entferne_katalogzeile(None, "K", "x"),
        Err(Aenderungsfehler::LetzteZeile {
            auswahl: "K".to_owned()
        })
    );
}

#[test]
fn spalte_anlegen_und_entfernen() {
    let mut q = Quelltext::lies(KRAN);
    // D_R ist bisher frei wählbar; als Spalte bestimmt sie der Werkstoff.
    q.fuege_katalogspalte_ein(None, "Werkstoff", "D_R", &["0.4", "0.5", "0.63"])
        .unwrap();
    let neu = q.schreibe();
    assert_eq!(
        katalog(&neu, "Werkstoff"),
        [
            "katalog Werkstoff: sig_y, preis, D_R",
            "  S235: 235e6, 1.0, 0.4",
            "  S355: 355e6, 1.15, 0.5",
            "  S460: 460e6, 1.35, 0.63",
        ]
    );
    let m = modell(&q);
    let k = m
        .kataloge()
        .iter()
        .find(|k| k.auswahl() == m.auswahl_id("Werkstoff").unwrap())
        .unwrap();
    assert_eq!(k.spalten().len(), 3);

    // Die erste Spalte heraus: Die Größe sig_y bleibt stehen.
    q.entferne_katalogspalte(None, "Werkstoff", "sig_y")
        .unwrap();
    q.entferne_katalogspalte(None, "Werkstoff", "D_R").unwrap();
    let neu = q.schreibe();
    assert_eq!(
        katalog(&neu, "Werkstoff"),
        [
            "katalog Werkstoff: preis",
            "  S235: 1.0",
            "  S355: 1.15",
            "  S460: 1.35",
        ]
    );
    let m = modell(&q);
    assert!(m.groesse_id("sig_y").is_some());
    assert_eq!(
        q.entferne_katalogspalte(None, "Werkstoff", "preis"),
        Err(Aenderungsfehler::LetzteSpalte {
            katalog: "Werkstoff".to_owned()
        })
    );

    let mut q = Quelltext::lies(STUFE);
    q.fuege_katalogspalte_ein(None, "Qualitaet", "x_max", &["1.5", "1.2", "1"])
        .unwrap();
    assert_eq!(
        katalog(&q.schreibe(), "Qualitaet"),
        [
            "katalog Qualitaet: K, KHb, x_max",
            "  Q8:  90,  1.5, 1.5",
            "  Q10: 174, 1.7, 1.2",
            "  Q12: 400, 2, 1",
        ]
    );
    modell(&q);
}

#[test]
fn ablehnungen_aendern_nichts() {
    let mut q = Quelltext::lies(KRAN);
    let vorher = q.clone();
    let name = |n: &str| Aenderungsfehler::UnbekannterName { name: n.to_owned() };
    let w = || "Werkstoff".to_owned();
    assert_eq!(
        q.setze_katalogzelle(None, "Stahl", "S235", "preis", "1"),
        Err(name("Stahl"))
    );
    assert_eq!(
        q.setze_katalogzelle(None, "Werkstoff", "S999", "preis", "1"),
        Err(Aenderungsfehler::KeineZeile {
            auswahl: w(),
            zeile: "S999".to_owned()
        })
    );
    assert_eq!(
        q.setze_katalogzelle(None, "Werkstoff", "S235", "Q", "1"),
        Err(Aenderungsfehler::KeineSpalte {
            katalog: w(),
            groesse: "Q".to_owned()
        })
    );
    for wert in ["", "teuer", "1, 2", "1 # eins", "1/0", "2*h"] {
        assert_eq!(
            q.setze_katalogzelle(None, "Werkstoff", "S235", "preis", wert),
            Err(Aenderungsfehler::KeineZahl {
                groesse: "preis".to_owned(),
                wert: wert.to_owned()
            }),
            "{wert}"
        );
    }
    assert_eq!(
        q.fuege_katalogzeile_ein(None, "Werkstoff", "S355", &["1", "2"], Zeilenort::AmEnde)
            .unwrap_err(),
        Aenderungsfehler::ZeileVergeben {
            auswahl: w(),
            zeile: "S355".to_owned()
        }
    );
    for ungueltig in ["", "8.8", "S 690", "S:690", "block", "wenn"] {
        assert_eq!(
            q.fuege_katalogzeile_ein(None, "Werkstoff", ungueltig, &["1", "2"], Zeilenort::AmEnde)
                .unwrap_err(),
            Aenderungsfehler::UngueltigerName {
                name: ungueltig.to_owned()
            }
        );
    }
    assert_eq!(
        q.fuege_katalogzeile_ein(None, "Werkstoff", "S690", &["1"], Zeilenort::AmEnde)
            .unwrap_err(),
        Aenderungsfehler::FalscheWertezahl {
            katalog: w(),
            erwartet: 2,
            gefunden: 1
        }
    );
    assert!(matches!(
        q.fuege_katalogzeile_ein(None, "Werkstoff", "S690", &["1", "x"], Zeilenort::AmEnde),
        Err(Aenderungsfehler::KeineZahl { .. })
    ));
    assert!(matches!(
        q.fuege_katalogzeile_ein(
            None,
            "Werkstoff",
            "S690",
            &["1", "2"],
            Zeilenort::Nach("S1")
        ),
        Err(Aenderungsfehler::KeineZeile { .. })
    ));
    assert!(matches!(
        q.entferne_katalogzeile(None, "Werkstoff", "S1"),
        Err(Aenderungsfehler::KeineZeile { .. })
    ));
    assert_eq!(
        q.fuege_katalogspalte_ein(None, "Werkstoff", "rho", &["1", "2", "3"]),
        Err(name("rho"))
    );
    assert_eq!(
        q.fuege_katalogspalte_ein(None, "Werkstoff", "preis", &["1", "2", "3"]),
        Err(Aenderungsfehler::SpalteVergeben {
            katalog: w(),
            groesse: "preis".to_owned()
        })
    );
    assert!(matches!(
        q.fuege_katalogspalte_ein(None, "Werkstoff", "D_R", &["1", "2"]),
        Err(Aenderungsfehler::FalscheWertezahl { .. })
    ));
    assert!(matches!(
        q.entferne_katalogspalte(None, "Werkstoff", "D_R"),
        Err(Aenderungsfehler::KeineSpalte { .. })
    ));
    assert!(matches!(
        q.setze_katalogzelle(Some("Stufe"), "Werkstoff", "S235", "preis", "1"),
        Err(Aenderungsfehler::UnbekannterBaustein { .. })
    ));
    assert_eq!(q, vorher);

    // Ein Katalog mit einer unvollständigen Zeile wird im Text berichtigt.
    let mut q =
        Quelltext::lies("groesse a [1]\ngroesse b [1]\nkatalog K: a, b\n  x: 1\n  y: 1, 2\n");
    let vorher = q.clone();
    assert_eq!(
        q.setze_katalogzelle(None, "K", "y", "a", "3"),
        Err(Aenderungsfehler::KatalogUnlesbar {
            name: "K".to_owned()
        })
    );
    assert_eq!(q, vorher);
}

#[test]
fn einfache_auswahl_hat_zeilen_aber_keine_zellen() {
    let text = "groesse a [1]\nauswahl Lager : fest,  los  # Art\nfaelle F: \n  wenn Lager ist fest: a = 1\n  sonst: a = 2\npunkt P: Lager = los\n";
    let mut q = Quelltext::lies(text);
    modell(&q);
    q.fuege_katalogzeile_ein(None, "Lager", "schwimmend", &[], Zeilenort::AmEnde)
        .unwrap();
    q.fuege_katalogzeile_ein(None, "Lager", "halb", &[], Zeilenort::Nach("fest"))
        .unwrap();
    assert_eq!(
        q.schreibe().lines().nth(1).unwrap(),
        "auswahl Lager : fest, halb,  los, schwimmend  # Art"
    );
    modell(&q);
    let verlust = q.entferne_katalogzeile(None, "Lager", "fest").unwrap();
    assert_eq!(
        q.schreibe().lines().nth(1).unwrap(),
        "auswahl Lager : halb,  los, schwimmend  # Art"
    );
    let orte: Vec<&Wahlort> = verlust.wahlen.iter().map(|w| &w.ort).collect();
    assert_eq!(orte, [&Wahlort::Block("F".to_owned())]);
    assert_eq!(stueck(&q.schreibe(), verlust.wahlen[0].stelle), "fest");
    let verlust = q.entferne_katalogzeile(None, "Lager", "los").unwrap();
    assert_eq!(verlust.wahlen[0].ort, Wahlort::Punkt("P".to_owned()));
    rund(&q);
    let kein = Err(Aenderungsfehler::KeinKatalog {
        name: "Lager".to_owned(),
    });
    assert_eq!(q.setze_katalogzelle(None, "Lager", "halb", "a", "1"), kein);
    assert_eq!(
        q.fuege_katalogspalte_ein(None, "Lager", "a", &["1", "2"]),
        kein
    );
    assert_eq!(q.entferne_katalogspalte(None, "Lager", "a"), kein);
    assert!(matches!(
        q.fuege_katalogzeile_ein(None, "Lager", "neu", &["1"], Zeilenort::AmEnde),
        Err(Aenderungsfehler::FalscheWertezahl { .. })
    ));
}

#[test]
fn katalog_im_baustein_und_einspaltig() {
    let text = "baustein Rohr\n    anschluss d [m]\n    groesse DN [1]\n    katalog Reihe: d\n        DN25: 0.0285\n        DN50: 0.0545\nende\nteil r1: Rohr\npunkt P: r1.Reihe = DN25\n";
    let mut q = Quelltext::lies(text);
    modell(&q);
    q.fuege_katalogzeile_ein(
        Some("Rohr"),
        "Reihe",
        "DN40",
        &["0.0431"],
        Zeilenort::Nach("DN25"),
    )
    .unwrap();
    q.setze_katalogzelle(Some("Rohr"), "Reihe", "DN50", "d", "54.5e-3")
        .unwrap();
    q.fuege_katalogspalte_ein(Some("Rohr"), "Reihe", "DN", &["25", "40", "50"])
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "baustein Rohr\n    anschluss d [m]\n    groesse DN [1]\n    katalog Reihe: d, DN\n        DN25: 0.0285, 25\n        DN40: 0.0431, 40\n        DN50: 54.5e-3, 50\nende\nteil r1: Rohr\npunkt P: r1.Reihe = DN25\n"
    );
    modell(&q);
    // Die Wahl über den Pfad des Teils wird gemeldet.
    let verlust = q
        .entferne_katalogzeile(Some("Rohr"), "Reihe", "DN25")
        .unwrap();
    assert_eq!(verlust.wahlen[0].ort, Wahlort::Punkt("P".to_owned()));
    assert_eq!(stueck(&q.schreibe(), verlust.wahlen[0].stelle), "DN25");
    // Auf der obersten Ebene gibt es den Katalog nicht.
    assert!(matches!(
        q.setze_katalogzelle(None, "Reihe", "DN50", "d", "1"),
        Err(Aenderungsfehler::UnbekannterName { .. })
    ));
}

#[test]
fn katalog_und_auswahl_als_entwurf() {
    let mut q = Quelltext::lies(KRAN);
    let platz = q
        .fuege_entwurf_ein(
            None,
            &Entwurf::Katalog {
                name: "Rad".to_owned(),
                spalten: vec!["D_R".to_owned(), "R_zul".to_owned()],
                zeilen: vec![
                    ("R400".to_owned(), vec!["0.4".to_owned(), "80e3".to_owned()]),
                    ("R1000".to_owned(), vec!["1".to_owned(), "200e3".to_owned()]),
                ],
            },
            None,
        )
        .unwrap();
    assert_eq!(q.finde(Elementart::Katalog, "Rad", None), Some(platz));
    let neu = q.schreibe();
    // Hinter dem bestehenden Katalog, in Spalten wie der Formatierer.
    assert_eq!(
        neu.lines()
            .skip_while(|z| !z.starts_with("  S460"))
            .take(4)
            .collect::<Vec<_>>(),
        [
            "  S460: 460e6, 1.35",
            "katalog Rad: D_R, R_zul",
            "    R400:  0.4, 80e3",
            "    R1000: 1,   200e3",
        ]
    );
    assert_eq!(geaendert(KRAN, &neu).0, Vec::<&str>::new());
    modell(&q);
    let platz = q
        .fuege_entwurf_ein(
            None,
            &Entwurf::Auswahl {
                name: "Lager".to_owned(),
                zeilen: vec!["fest".to_owned(), "los".to_owned()],
            },
            None,
        )
        .unwrap();
    assert_eq!(
        q.stueck(platz).unwrap().text(),
        "auswahl Lager: fest, los\n"
    );
    modell(&q);

    // Ein Entwurf mit Fehler ändert nichts: unbekannte Spalte, vergebener Name.
    let vorher = q.clone();
    for (name, spalte) in [("Neu", "rho"), ("Werkstoff", "h")] {
        let entwurf = Entwurf::Katalog {
            name: name.to_owned(),
            spalten: vec![spalte.to_owned()],
            zeilen: vec![("x".to_owned(), vec!["1".to_owned()])],
        };
        assert!(matches!(
            q.fuege_entwurf_ein(None, &entwurf, None),
            Err(Aenderungsfehler::Lesen(_))
        ));
    }
    assert_eq!(q, vorher);
}

#[test]
fn stellen_der_zellen() {
    let q = Quelltext::lies(STUFE);
    let m = modell(&q);
    let auswahl = m.auswahl_id("Qualitaet").unwrap();
    let stellen = m.katalogstellen(auswahl).unwrap();
    let spalten: Vec<String> = stellen.spalten.iter().map(|s| stueck(STUFE, *s)).collect();
    assert_eq!(spalten, ["K", "KHb"]);
    let zeilen: Vec<(String, Vec<String>)> = stellen
        .zeilen
        .iter()
        .map(|z| {
            (
                stueck(STUFE, z.name),
                z.werte.iter().map(|w| stueck(STUFE, *w)).collect(),
            )
        })
        .collect();
    assert_eq!(
        zeilen,
        [
            ("Q8".to_owned(), vec!["90".to_owned(), "1.5".to_owned()]),
            ("Q10".to_owned(), vec!["174".to_owned(), "1.7".to_owned()]),
            ("Q12".to_owned(), vec!["400".to_owned(), "2".to_owned()]),
        ]
    );
    // Reihenfolge wie Auswahl und Katalog des Modells.
    let namen: Vec<&str> = m
        .auswahl(auswahl)
        .unwrap()
        .zeilen()
        .iter()
        .map(|z| &**z)
        .collect();
    assert_eq!(namen, ["Q8", "Q10", "Q12"]);
}

#[test]
fn zeile_umbenennen_nimmt_punkt_frage_und_faelle_mit() {
    let mit_faellen = format!(
        "{KRAN}\ngroesse zuschlag [1]\nfaelle Zuschlag:\n  wenn Werkstoff ist S355: zuschlag = 1.1\n  sonst: zuschlag = 1\n"
    );
    let mit_faellen = mit_faellen.replace("Werkstoff = S235, Q", "Werkstoff = S355, Q");
    let dateien: BTreeMap<String, String> = [("kran.wn".to_owned(), mit_faellen.clone())]
        .into_iter()
        .collect();
    let ziel = Ziel::Wert {
        bereich: Sichtbereich {
            datei: "kran.wn".to_owned(),
            baustein: None,
        },
        auswahl: "Werkstoff".to_owned(),
        name: "S355".to_owned(),
    };
    let umbenannt = benenne_um(&dateien, &ziel, "S355J2").unwrap();
    let [datei] = umbenannt.dateien.as_slice() else {
        panic!("eine Datei ändert sich");
    };
    let (alt, neu) = geaendert(&mit_faellen, &datei.text);
    assert_eq!(alt.len(), 4, "{alt:?}");
    let erwartet: Vec<String> = alt.iter().map(|z| z.replace("S355", "S355J2")).collect();
    assert_eq!(neu, erwartet);
    // Katalogzeile, Punkt, Wahl der Frage und Bedingung des Fallblocks.
    assert!(neu[0].starts_with("  S355J2: 355e6"));
    assert!(neu[1].starts_with("punkt Beispielkran: Werkstoff = S355J2,"));
    assert!(neu[2].contains("wahl      Werkstoff = S355J2"));
    assert!(neu[3].contains("wenn Werkstoff ist S355J2:"));
    let q = Quelltext::lies(&datei.text);
    let gelesen = q.modell();
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.hinweise.is_empty(), "{:?}", gelesen.hinweise);
}

#[test]
fn zeile_umbenennen_ueber_dateien() {
    // Der Katalog steht im Baustein einer Bibliothek; ein Punkt einer anderen Datei wählt
    // seine Zeile über den Pfad des Teils.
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
    let umbenannt = benenne_um(&dateien, &ziel, "DN_25").unwrap();
    let texte: BTreeMap<&str, &str> = umbenannt
        .dateien
        .iter()
        .map(|d| (d.pfad.as_str(), d.text.as_str()))
        .collect();
    assert_eq!(
        texte["rohre.wn"],
        bibliothek.replace("DN25:", "DN_25:").as_str()
    );
    assert_eq!(
        texte["anlage.wn"],
        anlage.replace("= DN25", "= DN_25").as_str()
    );
}

#[test]
fn befehle_an_der_grossen_kette_lesen_kein_modell() {
    // 33 334 Ringe = 100 002 Blöcke, dazu ein Katalog mit 200 Zeilen und ein Punkt.
    let ringe = 33_334;
    let mut text = String::from("groesse x0 [1]\ngroesse k1 [1]\ngroesse k2 [1]\ngroesse k3 [1]\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(text, "groesse x{i} [1]\ngroesse y{i} [1]\ngroesse z{i} [1]").unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    writeln!(text, "katalog Sorte: k1, k2").unwrap();
    for i in 1..=200 {
        writeln!(text, "  s{i}: {i}, {}", i * 2).unwrap();
    }
    writeln!(text, "punkt Start: Sorte = s100, x1 = 1").unwrap();
    let mut q = Quelltext::lies(&text);
    let vorher = wirknetz_kern::loesungen_im_thread();
    let t = Instant::now();
    q.setze_katalogzelle(None, "Sorte", "s150", "k2", "3.5e2")
        .unwrap();
    let zelle = t.elapsed();
    let t = Instant::now();
    q.fuege_katalogzeile_ein(None, "Sorte", "s201", &["201", "402"], Zeilenort::AmEnde)
        .unwrap();
    let anlegen = t.elapsed();
    let werte: Vec<String> = (1..=201).map(|i| i.to_string()).collect();
    assert_eq!(werte.len(), 201);
    let werte: Vec<&str> = werte.iter().map(String::as_str).collect();
    let t = Instant::now();
    q.fuege_katalogspalte_ein(None, "Sorte", "k3", &werte)
        .unwrap();
    let spalte = t.elapsed();
    let t = Instant::now();
    let verlust = q.entferne_katalogzeile(None, "Sorte", "s77").unwrap();
    let ungewaehlt = t.elapsed();
    assert!(verlust.wahlen.is_empty());
    let t = Instant::now();
    let verlust = q.entferne_katalogzeile(None, "Sorte", "s100").unwrap();
    let entfernen = t.elapsed();
    assert_eq!(verlust.wahlen.len(), 1);
    assert_eq!(stueck(&q.schreibe(), verlust.wahlen[0].stelle), "s100");
    let t = Instant::now();
    let gelesen = q.modell();
    let lesen = t.elapsed();
    println!(
        "100 002 Blöcke, Katalog mit 200 Zeilen: Zelle setzen {zelle:.2?}, Zeile anlegen \
         {anlegen:.2?}, Spalte anlegen {spalte:.2?}, Zeile entfernen {ungewaehlt:.2?}, eine gewählte Zeile entfernen \
         mit den Stellen der Wahlen {entfernen:.2?}, zum Vergleich das Modell lesen {lesen:.2?}"
    );
    assert_eq!(wirknetz_kern::loesungen_im_thread(), vorher);
    assert_eq!(gelesen.fehler.len(), 1, "{:?}", gelesen.fehler);
    let m = gelesen.modell.unwrap();
    let auswahl = m.auswahl_id("Sorte").unwrap();
    assert_eq!(m.auswahl(auswahl).unwrap().zeilen().len(), 199);
    assert_eq!(m.katalogstellen(auswahl).unwrap().spalten.len(), 3);
    // Ohne Lesen des Modells: weit unter der Zeit eines Lesens.
    assert!(zelle * 4 < lesen, "{zelle:?} gegen {lesen:?}");
    assert!(anlegen * 4 < lesen, "{anlegen:?} gegen {lesen:?}");
    assert!(spalte * 4 < lesen, "{spalte:?} gegen {lesen:?}");
    assert!(ungewaehlt * 4 < lesen, "{ungewaehlt:?} gegen {lesen:?}");
}
