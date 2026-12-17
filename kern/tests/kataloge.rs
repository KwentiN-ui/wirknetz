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
use wirknetz_kern::{Hinweisursache, Modell};

const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const STUFE: &str = include_str!("../../pruefung/modelle/getriebestufe_diskret.wn");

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
    let kopf = format!("variants {name}:");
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
    q.setze_katalogzelle(None, " Werkstoff", " S235 ", "sig_y ", " 240 ")
        .unwrap();
    let neu = q.schreibe();
    assert_eq!(
        geaendert(KRAN, &neu),
        (
            vec!["    S235: 235, 1.0", "    S355: 355, 1.15"],
            vec!["    S235: 240, 1.0", "    S355: 355, 1.2e0"]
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
    let text = "\n\
                \n\
                variants K: a [1] 0.., b [1] 0..\r\n\
                \tx :  1 ,\t2   # eins\r\n\
                # dazwischen\r\n\
                \n\
                \ty: 3, 2*pi\r\n\
";
    let mut q = Quelltext::lies(text);
    q.setze_katalogzelle(None, "K", "x", "b", "2.5").unwrap();
    q.setze_katalogzelle(None, "K", "y", "a", "1/3").unwrap();
    assert_eq!(
        q.schreibe(),
        "\n\
         \n\
         variants K: a [1] 0.., b [1] 0..\r\n\
         \tx :  1 ,\t2.5   # eins\r\n\
         # dazwischen\r\n\
         \n\
         \ty: 1/3, 2*pi\r\n\
"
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
            &["690", "1.9"],
            Zeilenort::AmEnde,
            None,
        )
        .unwrap();
    assert!(ergebnis.tabellen.is_empty());
    q.fuege_katalogzeile_ein(
        None,
        "Werkstoff",
        "S275",
        &["275", "1.05"],
        Zeilenort::Nach("S235"),
        None,
    )
    .unwrap();
    let neu = q.schreibe();
    assert_eq!(
        katalog(&neu, "Werkstoff"),
        [
            "variants Werkstoff: sig_y [MPa] 0.. \"Streckgrenze\", preis [1/kg] 0.. \"Preis je kg (S235 = 1)\"",
            "    S235: 235, 1.0",
            "    S275: 275, 1.05",
            "    S355: 355, 1.15",
            "    S460: 460, 1.35",
            "    S690: 690, 1.9",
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
        &["420", "1.3"],
        Zeilenort::Nach("S355"),
        None,
    )
    .unwrap();
    assert_eq!(q.formatiert().text, q.schreibe());
}

/// Die ersten Zeilen der Stufentabelle Linienlastfaktor.
fn stufentabelle(text: &str) -> Vec<&str> {
    text.lines()
        .skip_while(|z| !z.starts_with("steps Linienlastfaktor:"))
        .take(4)
        .collect()
}

#[test]
fn zeile_anlegen_zieht_die_stufentabelle_mit() {
    let mut q = Quelltext::lies(STUFE);
    let ergebnis = q
        .fuege_katalogzeile_ein(
            None,
            "Qualitaet",
            "Q9",
            &["120", "1.6"],
            Zeilenort::Nach("Q8"),
            None,
        )
        .unwrap();
    // Die Stufentabelle je Qualitaet bekommt die Spalte neben der Vorlage Q8, mit deren
    // Werten und in deren Breite; der Befehl nennt sie zum Prüfen.
    assert_eq!(ergebnis.tabellen, ["Linienlastfaktor"]);
    let neu = q.schreibe();
    assert_eq!(
        katalog(&neu, "Qualitaet"),
        [
            "variants Qualitaet: K [s/m] 0.. \"Faktor K (Dynamikfaktor)\", KHb [1] 0.. \"Breitenfaktor Flanke\"",
            "    Q8:  90,  1.5",
            "    Q9:  120, 1.6",
            "    Q10: 174, 1.7",
            "    Q12: 400, 2",
        ]
    );
    assert_eq!(
        stufentabelle(&neu),
        [
            "steps Linienlastfaktor: fF over linienlast per Qualitaet",
            "    per:       Q8,   Q9,   Q10,  Q12",
            "    upto 100:  2.95, 2.95, 3.22, 3.37",
            "    upto 200:  1.59, 1.59, 1.67, 1.71",
        ]
    );
    // Schreiben und Lesen geben dasselbe, kein neuer Fehler.
    let m = modell(&q);
    assert_eq!(
        m.auswahl(m.auswahl_id("Qualitaet").unwrap())
            .unwrap()
            .zeilen()
            .len(),
        4
    );

    // Am Ende mit eigener Vorlage: die Spalte hinter der von Q10, die neue Zeile zuletzt.
    let ergebnis = q
        .fuege_katalogzeile_ein(
            None,
            "Qualitaet",
            "Q14",
            &["900", "2.4"],
            Zeilenort::AmEnde,
            Some("Q10"),
        )
        .unwrap();
    assert_eq!(ergebnis.tabellen, ["Linienlastfaktor"]);
    // Mit der Vorlage der letzten Spalte: dahinter, alle Einträge in einer Spalte.
    q.fuege_katalogzeile_ein(
        None,
        "Qualitaet",
        "Q16",
        &["1e3", "3"],
        Zeilenort::AmEnde,
        Some("Q12"),
    )
    .unwrap();
    let neu = q.schreibe();
    assert_eq!(katalog(&neu, "Qualitaet").last(), Some(&"    Q16: 1e3, 3"));
    assert_eq!(
        stufentabelle(&neu)[1..],
        [
            "    per:       Q8,   Q9,   Q10,  Q14,  Q12,  Q16",
            "    upto 100:  2.95, 2.95, 3.22, 3.22, 3.37, 3.37",
            "    upto 200:  1.59, 1.59, 1.67, 1.67, 1.71, 1.71",
        ]
    );
    modell(&q);
    assert!(matches!(
        q.fuege_katalogzeile_ein(
            None,
            "Qualitaet",
            "Q18",
            &["1", "2"],
            Zeilenort::AmEnde,
            Some("Q1")
        ),
        Err(Aenderungsfehler::KeineZeile { .. })
    ));
}

#[test]
fn zeile_entfernen_nimmt_die_wahl_aus_dem_punkt() {
    // Der Punkt Beispielkran wählt S235: Er verliert das Paar und bleibt lesbar.
    let mut q = Quelltext::lies(KRAN);
    let vorab = q
        .folgen_ohne_katalogzeile(None, "Werkstoff", "S235")
        .unwrap();
    assert_eq!(q, Quelltext::lies(KRAN));
    let verlust = q.entferne_katalogzeile(None, "Werkstoff", "S235").unwrap();
    assert_eq!(verlust, vorab);
    let neu = q.schreibe();
    let (alt, neue) = geaendert(KRAN, &neu);
    assert_eq!(alt.len(), 2);
    assert_eq!(alt[0], "    S235: 235, 1.0");
    assert_eq!(neue, [alt[1].replace("Werkstoff = S235, ", "")]);
    assert!(neue[0].starts_with("point Beispielkran: Q = 10000.0[kg], L"));
    let [wahl] = verlust.wahlen.as_slice() else {
        panic!("{:?}", verlust.wahlen);
    };
    assert_eq!(wahl.ort, Wahlort::Punkt("Beispielkran".to_owned()));
    // Die Stelle, an der das Paar stand: jetzt beginnt dort das nächste.
    assert_eq!(wahl.stelle.laenge, 0);
    assert_eq!(
        stueck(
            &neu,
            Stelle {
                laenge: 1,
                ..wahl.stelle
            }
        ),
        "Q"
    );
    assert!(verlust.tabellen.is_empty());
    // Kein neuer Lesefehler: Der Punkt ist ohne Wahl da.
    let m = modell(&q);
    let punkt = m.punkt("Beispielkran").unwrap();
    assert!(punkt.wahlen().is_empty());
    assert_eq!(punkt.werte().len(), 36);

    // Die Frage Kosten wählt S355: Sie bleibt stehen, dort ist es ein Hinweis.
    let mut q = Quelltext::lies(KRAN);
    let Zeilenverlust { wahlen, .. } = q.entferne_katalogzeile(None, "Werkstoff", "S355").unwrap();
    let neu = q.schreibe();
    assert_eq!(geaendert(KRAN, &neu), (vec!["    S355: 355, 1.15"], vec![]));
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
fn zeile_entfernen_nimmt_die_spalte_aus_der_stufentabelle() {
    let mut q = Quelltext::lies(STUFE);
    let verlust = q.entferne_katalogzeile(None, "Qualitaet", "Q10").unwrap();
    let neu = q.schreibe();
    assert_eq!(verlust.tabellen, ["Linienlastfaktor"]);
    assert_eq!(
        stufentabelle(&neu),
        [
            "steps Linienlastfaktor: fF over linienlast per Qualitaet",
            "    per:       Q8,   Q12",
            "    upto 100:  2.95, 3.37",
            "    upto 200:  1.59, 1.71",
        ]
    );
    // Der Punkt AP2_Stufe1 wählte Q10.
    let orte: Vec<&Wahlort> = verlust.wahlen.iter().map(|w| &w.ort).collect();
    assert_eq!(orte, [&Wahlort::Punkt("AP2_Stufe1".to_owned())]);
    assert!(neu.contains("point AP2_Stufe1: T = 205.0593[N*m],"));
    modell(&q);
    // Die letzte Spalte der Tabelle.
    q.entferne_katalogzeile(None, "Qualitaet", "Q12").unwrap();
    assert_eq!(
        stufentabelle(&q.schreibe())[1..3],
        ["    per:       Q8", "    upto 100:  2.95"]
    );
    modell(&q);
}

#[test]
fn zeile_in_einer_bedingung_bleibt() {
    let text = "quantity a [1] 0..\nvariants Lager\n    fest\n    los\npoint P: Lager = fest, a = 1\n\
                cases F:\n  if Lager is fest: a = 1\n  else: a = 2\n";
    let mut q = Quelltext::lies(text);
    modell(&q);
    let vorher = q.clone();
    let fehler = q.entferne_katalogzeile(None, "Lager", "fest").unwrap_err();
    assert_eq!(
        q.folgen_ohne_katalogzeile(None, "Lager", "fest"),
        Err(fehler.clone())
    );
    let Aenderungsfehler::ZeileInBedingung { stellen, .. } = fehler else {
        panic!("{fehler:?}");
    };
    let [stelle] = stellen.as_slice() else {
        panic!("{stellen:?}");
    };
    assert_eq!(stelle.ort, Wahlort::Block("F".to_owned()));
    assert_eq!(stueck(text, stelle.stelle), "fest");
    assert_eq!(stelle.stelle.zeile, 7);
    assert_eq!(q, vorher);
    // Die andere Zeile nennt keine Bedingung.
    q.entferne_katalogzeile(None, "Lager", "los").unwrap();
    modell(&q);
}

#[test]
fn zeile_entfernen_nimmt_den_kommentar_darueber_mit() {
    let text =
        "\nvariants K: a [1] 0..\n  x: 1\n  # die zweite\n  y: 2\n\n  z: 3\n\npoint P: K = x\n";
    let mut q = Quelltext::lies(text);
    q.entferne_katalogzeile(None, "K", "y").unwrap();
    assert_eq!(
        q.schreibe(),
        "\nvariants K: a [1] 0..\n  x: 1\n\n  z: 3\n\npoint P: K = x\n"
    );
    rund(&q);
    // Die letzte Zeile des Stücks: Die Leerzeile davor steht danach hinter dem Katalog.
    q.entferne_katalogzeile(None, "K", "z").unwrap();
    assert_eq!(
        q.schreibe(),
        "\nvariants K: a [1] 0..\n  x: 1\n\n\npoint P: K = x\n"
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
            "variants Werkstoff: sig_y [MPa] 0.. \"Streckgrenze\", preis [1/kg] 0.. \"Preis je kg (S235 = 1)\", D_R [m] 0.. \"Raddurchmesser\"",
            "    S235: 235, 1.0, 0.4",
            "    S355: 355, 1.15, 0.5",
            "    S460: 460, 1.35, 0.63",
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
            "variants Werkstoff: preis [1/kg] 0.. \"Preis je kg (S235 = 1)\"",
            "    S235: 1.0",
            "    S355: 1.15",
            "    S460: 1.35",
        ]
    );
    let m = modell(&q);
    assert!(m.groesse_id("sig_y").is_some());
    // Ohne die letzte Spalte bleibt eine Tabelle, die nur Zeilen hat.
    q.entferne_katalogspalte(None, "Werkstoff", "preis")
        .unwrap();
    let neu = q.schreibe();
    assert!(
        neu.contains("variants Werkstoff\n    S235\n    S355\n    S460\n"),
        "{neu}"
    );
    modell(&q);

    let mut q = Quelltext::lies(STUFE);
    q.fuege_katalogspalte_ein(None, "Qualitaet", "x_max", &["1.5", "1.2", "1"])
        .unwrap();
    assert_eq!(
        katalog(&q.schreibe(), "Qualitaet"),
        [
            "variants Qualitaet: K [s/m] 0.. \"Faktor K (Dynamikfaktor)\", KHb [1] 0.. \"Breitenfaktor Flanke\", x_max [1] 0.. \"Größte zulässige Profilverschiebung\"",
            "    Q8:  90,  1.5, 1.5",
            "    Q10: 174, 1.7, 1.2",
            "    Q12: 400, 2, 1",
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
    // Formeln (`2*h`) und Zeilennamen (`teuer`) sind Zellen; was keine sein kann, nicht.
    for wert in ["", "1, 2", "1 # eins", "1/0", "2*", "\"a\"b\""] {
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
        q.fuege_katalogzeile_ein(
            None,
            "Werkstoff",
            "S355",
            &["1", "2"],
            Zeilenort::AmEnde,
            None
        )
        .unwrap_err(),
        Aenderungsfehler::ZeileVergeben {
            auswahl: w(),
            zeile: "S355".to_owned()
        }
    );
    // Seit M25 ist jeder Text ohne Anführungszeichen und Zeilenumbruch ein Zeilenname.
    for ungueltig in ["", "  ", "S\"690", "S\n690"] {
        assert_eq!(
            q.fuege_katalogzeile_ein(
                None,
                "Werkstoff",
                ungueltig,
                &["1", "2"],
                Zeilenort::AmEnde,
                None
            )
            .unwrap_err(),
            Aenderungsfehler::UngueltigerZeilenname {
                name: ungueltig.trim().to_owned()
            }
        );
    }
    assert_eq!(
        q.fuege_katalogzeile_ein(None, "Werkstoff", "S690", &["1"], Zeilenort::AmEnde, None)
            .unwrap_err(),
        Aenderungsfehler::FalscheWertezahl {
            katalog: w(),
            erwartet: 2,
            gefunden: 1
        }
    );
    assert!(matches!(
        q.fuege_katalogzeile_ein(
            None,
            "Werkstoff",
            "S690",
            &["1", "x*"],
            Zeilenort::AmEnde,
            None
        ),
        Err(Aenderungsfehler::KeineZahl { .. })
    ));
    assert!(matches!(
        q.fuege_katalogzeile_ein(
            None,
            "Werkstoff",
            "S690",
            &["1", "2"],
            Zeilenort::Nach("S1"),
            None,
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
    let mut q = Quelltext::lies("\n\nvariants K: a [1] 0.., b [1] 0..\n  x: 1\n  y: 1, 2\n");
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
    let text = "quantity a [1] 0..\nquantity b [1] 0..\nvariants Lager  # Art\n    fest\n    los\nsteps S: a over b per Lager\n  per: fest, los\n  upto 1: 2, 3\npoint P: a = 1, Lager = los\n";
    let mut q = Quelltext::lies(text);
    modell(&q);
    q.fuege_katalogzeile_ein(None, "Lager", "schwimmend", &[], Zeilenort::AmEnde, None)
        .unwrap();
    let neu = q
        .fuege_katalogzeile_ein(None, "Lager", "halb", &[], Zeilenort::Nach("fest"), None)
        .unwrap();
    assert_eq!(neu.tabellen, ["S"]);
    let zeilen = q.schreibe();
    let zeilen: Vec<&str> = zeilen.lines().collect();
    assert_eq!(
        zeilen[2..7],
        [
            "variants Lager  # Art",
            "    fest",
            "    halb",
            "    los",
            "    schwimmend"
        ]
    );
    assert_eq!(
        zeilen[8..10],
        [
            "  per: fest, halb, los, schwimmend",
            "  upto 1: 2, 2, 3,   3"
        ]
    );
    modell(&q);
    let verlust = q.entferne_katalogzeile(None, "Lager", "los").unwrap();
    let zeilen = q.schreibe();
    let zeilen: Vec<&str> = zeilen.lines().collect();
    assert_eq!(
        zeilen[2..6],
        [
            "variants Lager  # Art",
            "    fest",
            "    halb",
            "    schwimmend"
        ]
    );
    assert_eq!(
        zeilen[7..10],
        [
            "  per: fest, halb, schwimmend",
            "  upto 1: 2, 2, 3",
            "point P: a = 1"
        ]
    );
    assert_eq!(verlust.tabellen, ["S"]);
    let [wahl] = verlust.wahlen.as_slice() else {
        panic!("{:?}", verlust.wahlen);
    };
    assert_eq!(wahl.ort, Wahlort::Punkt("P".to_owned()));
    assert_eq!(
        (wahl.stelle.zeile, wahl.stelle.spalte, wahl.stelle.laenge),
        (10, 15, 0)
    );
    modell(&q);
    let kein = Err(Aenderungsfehler::KeinKatalog {
        name: "Lager".to_owned(),
    });
    assert_eq!(q.setze_katalogzelle(None, "Lager", "halb", "a", "1"), kein);
    assert_eq!(q.entferne_katalogspalte(None, "Lager", "a"), kein);
    assert!(matches!(
        q.fuege_katalogzeile_ein(None, "Lager", "neu", &["1"], Zeilenort::AmEnde, None),
        Err(Aenderungsfehler::FalscheWertezahl { .. })
    ));
    // Eine Spalte macht aus der Tabelle ohne Spalten eine mit Zellen.
    assert!(matches!(
        q.fuege_katalogspalte_ein(None, "Lager", "a", &["1", "2"]),
        Err(Aenderungsfehler::FalscheWertezahl { .. })
    ));
    q.fuege_katalogspalte_ein(None, "Lager", "b", &["1", "2", "3"])
        .unwrap();
    let neu = q.schreibe();
    assert!(
        neu.contains(
            "variants Lager: b [1] 0..  # Art\n    fest: 1\n    halb: 2\n    schwimmend: 3\n"
        ),
        "{neu}"
    );
}

#[test]
fn katalog_im_baustein_und_einspaltig() {
    let text = "component Rohr\n    port d [m] 0..\n    quantity DN [1] 0..\n    variants Reihe: d\n        DN25: 0.0285\n        DN50: 0.0545\nend\npart r1: Rohr\npoint P: r1.Reihe = DN25\n";
    let mut q = Quelltext::lies(text);
    modell(&q);
    q.fuege_katalogzeile_ein(
        Some("Rohr"),
        "Reihe",
        "DN40",
        &["0.0431"],
        Zeilenort::Nach("DN25"),
        None,
    )
    .unwrap();
    q.setze_katalogzelle(Some("Rohr"), "Reihe", "DN50", "d", "54.5e-3")
        .unwrap();
    q.fuege_katalogspalte_ein(Some("Rohr"), "Reihe", "DN", &["25", "40", "50"])
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "component Rohr\n    port d [m] 0..\n    variants Reihe: d, DN [1] 0..\n        DN25: 0.0285, 25\n        DN40: 0.0431, 40\n        DN50: 54.5e-3, 50\nend\npart r1: Rohr\npoint P: r1.Reihe = DN25\n"
    );
    modell(&q);
    // Die Wahl über den Pfad des Teils wird gemeldet.
    let verlust = q
        .entferne_katalogzeile(Some("Rohr"), "Reihe", "DN25")
        .unwrap();
    assert_eq!(verlust.wahlen[0].ort, Wahlort::Punkt("P".to_owned()));
    assert!(q.schreibe().ends_with("part r1: Rohr\npoint P:\n"));
    modell(&q);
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
        )
        .unwrap();
    assert_eq!(q.finde(Elementart::Katalog, "Rad", None), Some(platz));
    let neu = q.schreibe();
    // Hinter dem bestehenden Katalog nach einer Leerzeile, in Spalten wie der Formatierer.
    assert_eq!(
        neu.lines()
            .skip_while(|z| !z.starts_with("    S460"))
            .take(5)
            .collect::<Vec<_>>(),
        [
            "    S460: 460, 1.35",
            "",
            "variants Rad: D_R [m] 0.. \"Raddurchmesser\", R_zul [N] 0.. \"Zulässige Radlast\"",
            "    R400:  0.4, 80e3",
            "    R1000: 1,   200e3",
        ]
    );
    // Der Kopf erklärt die beiden Größen; ihre Zeilen `quantity` sind weg.
    // Ihre Werte nimmt der Kopf mit: Der Punkt nennt sie nicht mehr.
    let alt = geaendert(KRAN, &neu).0;
    assert_eq!(
        alt[..2],
        [
            "quantity R_zul  [N] 0..        \"Zulässige Radlast\"",
            "quantity D_R    [m] 0..                 \"Raddurchmesser\"",
        ]
    );
    assert_eq!(alt.len(), 3, "{alt:?}");
    assert!(alt[2].starts_with("point Beispielkran"), "{}", alt[2]);
    assert!(
        !neu.lines()
            .any(|z| z.starts_with("point") && z.contains("D_R"))
    );
    modell(&q);
    let platz = q
        .fuege_entwurf_ein(
            None,
            &Entwurf::Auswahl {
                name: "Lager".to_owned(),
                zeilen: vec!["fest".to_owned(), "los".to_owned()],
            },
        )
        .unwrap();
    assert_eq!(
        q.stueck(platz).unwrap().text(),
        "variants Lager\n    fest\n    los\n"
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
            q.fuege_entwurf_ein(None, &entwurf),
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
        "{KRAN}\nquantity zuschlag [1] 0..\ncases Zuschlag:\n  if Werkstoff is S355: zuschlag = 1.1\n  else: zuschlag = 1\n"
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
    assert!(neu[0].starts_with("    S355J2: 355"));
    assert!(neu[1].starts_with("point Beispielkran: Werkstoff = S355J2,"));
    assert!(neu[2].contains("Werkstoff = S355J2"));
    assert!(neu[3].contains("if Werkstoff is S355J2:"));
    let q = Quelltext::lies(&datei.text);
    let mut gelesen = q.modell();
    gelesen.hinweise.retain(|h| !h.ursache.ist_bauhinweis());
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
    assert!(gelesen.hinweise.is_empty(), "{:?}", gelesen.hinweise);
}

#[test]
fn zeile_umbenennen_nimmt_die_stufentabelle_mit() {
    let dateien: BTreeMap<String, String> = [("stufe.wn".to_owned(), STUFE.to_owned())]
        .into_iter()
        .collect();
    let ziel = Ziel::Wert {
        bereich: Sichtbereich {
            datei: "stufe.wn".to_owned(),
            baustein: None,
        },
        auswahl: "Qualitaet".to_owned(),
        name: "Q10".to_owned(),
    };
    let umbenannt = benenne_um(&dateien, &ziel, "IT10").unwrap();
    let neu = &umbenannt.dateien[0].text;
    let (alt, neue) = geaendert(STUFE, neu);
    // Katalogzeile, Kopf `je:` der Stufentabelle und Punkt.
    assert_eq!(alt.len(), 3, "{alt:?}");
    assert_eq!(neue[0], "    IT10: 174, 1.7");
    assert_eq!(neue[1], "    per:       Q8,   IT10,  Q12");
    assert!(neue[2].starts_with("point AP2_Stufe1: Qualitaet = IT10,"));
    modell(&Quelltext::lies(neu));
}

#[test]
fn zeile_umbenennen_ueber_dateien() {
    // Der Katalog steht im Baustein einer Bibliothek; ein Punkt einer anderen Datei wählt
    // seine Zeile über den Pfad des Teils.
    let bibliothek = "component Rohr\n    port d [m] 0..\n    variants Reihe: d\n        DN25: 0.0285\n        DN50: 0.0545\nend\n";
    let anlage = "import \"rohre.wn\": *\npart r1: Rohr\npart r2: Rohr\npoint P: r1.Reihe = DN25, r2.Reihe = DN50\n";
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
    let mut text = String::from("quantity x0 [1] 0..\nquantity k3 [1] 0..\n");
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
    writeln!(text, "variants Sorte: k1 [1] 0.., k2 [1] 0..").unwrap();
    for i in 1..=200 {
        writeln!(text, "    s{i}: {i}, {}", i * 2).unwrap();
    }
    writeln!(text, "point Start: Sorte = s100, x1 = 1").unwrap();
    let mut q = Quelltext::lies(&text);
    let vorher = wirknetz_kern::loesungen_im_thread();
    let t = Instant::now();
    q.setze_katalogzelle(None, "Sorte", "s150", "k2", "3.5e2")
        .unwrap();
    let zelle = t.elapsed();
    let t = Instant::now();
    q.fuege_katalogzeile_ein(
        None,
        "Sorte",
        "s201",
        &["201", "402"],
        Zeilenort::AmEnde,
        None,
    )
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
    let t = Instant::now();
    let gelesen = q.modell();
    let lesen = t.elapsed();
    println!(
        "100 002 Blöcke, Katalog mit 200 Zeilen: Zelle setzen {zelle:.2?}, Zeile anlegen \
         {anlegen:.2?}, Spalte anlegen {spalte:.2?}, Zeile entfernen {ungewaehlt:.2?}, eine gewählte Zeile entfernen \
         mit den Stellen der Wahlen {entfernen:.2?}, zum Vergleich das Modell lesen {lesen:.2?}"
    );
    assert_eq!(wirknetz_kern::loesungen_im_thread(), vorher);
    assert!(gelesen.fehler.is_empty(), "{:?}", gelesen.fehler);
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

/// Testbefund Runde 30: Eine Zeile ohne eigene Werte ist die Kopie ihrer Vorlage, und die
/// Werte stehen da, wie sie in der Vorlage getippt sind.
#[test]
fn kopie_einer_zeile_behaelt_die_schreibweise() {
    let text = "\n\
                \n\
                variants K: a [1] 0.., b [1] 0..\n\
                \x20   x: 2960031000, 1/3\n\
                \x20   y: 1, 2\n\
";
    let mut q = Quelltext::lies(text);
    q.fuege_katalogzeile_ein(None, "K", "z", &[], Zeilenort::Nach("x"), None)
        .unwrap();
    q.fuege_katalogzeile_ein(None, "K", "w", &[], Zeilenort::AmEnde, Some("x"))
        .unwrap();
    assert_eq!(
        q.schreibe(),
        "\n\
         \n\
         variants K: a [1] 0.., b [1] 0..\n\
         \x20   x: 2960031000, 1/3\n\
         \x20   z: 2960031000, 1/3\n\
         \x20   y: 1, 2\n\
         \x20   w: 2960031000, 1/3\n\
"
    );
    modell(&q);
}

/// Ein Katalogwert außerhalb des Bereichs seiner Größe ist ein Hinweis an der Zelle (kein
/// Lesefehler): Fragen mit dieser Zeile sind nicht rechenbar. Kein Modell des Repos hat ihn.
#[test]
fn katalogwert_ausserhalb_des_bereichs_ist_ein_hinweis() {
    use wirknetz_kern::bild::Hinweisursache;
    let text = "\n\
                variants Klasse: R_p [MPa] 700..800 \"Streckgrenze\"\n\
                \x20   K8: 640\n\
                \x20   K10: 750\n\
";
    let gelesen = wirknetz_kern::lies_modell_alles(text);
    assert!(gelesen.fehler.is_empty() && gelesen.modell.is_some());
    let treffer: Vec<_> = gelesen
        .hinweise
        .iter()
        .filter(|h| matches!(h.ursache, Hinweisursache::KatalogwertAusserhalb { .. }))
        .collect();
    let [hinweis] = treffer.as_slice() else {
        panic!("{:?}", gelesen.hinweise);
    };
    assert_eq!(
        (
            hinweis.stelle.zeile,
            hinweis.stelle.spalte,
            hinweis.stelle.laenge
        ),
        (3, 9, 3)
    );
    assert!(!hinweis.ursache.ist_leise() && !hinweis.ursache.ist_bauhinweis());
    let satz = hinweis.ursache.to_string();
    assert!(satz.contains("640") && satz.contains("700..800") && satz.contains("nicht rechenbar"));

    for verzeichnis in ["../modelle", "../pruefung/modelle"] {
        for datei in std::fs::read_dir(verzeichnis).unwrap() {
            let pfad = datei.unwrap().path();
            if pfad.extension().is_some_and(|e| e == "wn") {
                let gelesen =
                    wirknetz_kern::lies_modell_alles(&std::fs::read_to_string(&pfad).unwrap());
                assert!(
                    !gelesen
                        .hinweise
                        .iter()
                        .any(|h| matches!(h.ursache, Hinweisursache::KatalogwertAusserhalb { .. })),
                    "{}",
                    pfad.display()
                );
            }
        }
    }
}
