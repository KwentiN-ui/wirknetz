//! M28 Leistung: warmer Start aus einer Vorlage (Vertrag) und Zeiten der Balkenfragen
//! (release, `--ignored --nocapture`).
#![expect(
    clippy::many_single_char_names,
    reason = "kurze Namen wie in den anderen Tests"
)]
#![expect(clippy::unwrap_used, reason = "Tests: Abbruch bei verletzter Annahme")]

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::{Belegung, Frage, Modell, Ort, Struktur, Vorlage};

const BALKEN: &str = include_str!("../../modelle/balken.wn");

fn modell(text: &str) -> &'static Modell {
    let gelesen = Quelltext::lies(text).modell();
    assert!(gelesen.fehler.is_empty(), "{:#?}", gelesen.fehler);
    Box::leak(Box::new(gelesen.modell.unwrap()))
}

/// Mittlere Zeit je Lösung über `n` Läufe nach einem Aufwärmlauf: kalt, und warm (beim
/// Ziehen: `ziehe` ändert sich je Lauf um 0,5 %, Start aus der vorigen Lösung).
fn zeit(
    m: &'static Modell,
    bekannt: &[(&str, f64)],
    gesucht: &[&str],
    ziehe: &str,
    n: u32,
) -> (Duration, Duration) {
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, gesucht).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let belegung = |faktor: f64| {
        let mut b = Belegung::neu();
        for (name, w) in bekannt {
            let w = if *name == ziehe { w * faktor } else { *w };
            b.setze(m.groesse_id(name).unwrap(), w);
        }
        b
    };
    let b = belegung(1.0);
    Ort::neu(gf, &b).unwrap().loese().unwrap();
    let start = Instant::now();
    for _ in 0..n {
        Ort::neu(gf, &b).unwrap().loese().unwrap();
    }
    let kalt = start.elapsed() / n;
    let mut vorlage: Vorlage = Ort::neu(gf, &b).unwrap().loese().unwrap().vorlage();
    let mut werte: Vec<(wirknetz_kern::GroesseId, f64)> = Vec::new();
    let start = Instant::now();
    for k in 1..=n {
        let mut b = belegung(1.0 + 0.005 * f64::from(k));
        for &(g, w) in &werte {
            b.setze(g, w);
        }
        let los = Ort::neu(gf, &b)
            .unwrap()
            .mit_vorlage(&vorlage)
            .loese()
            .unwrap();
        vorlage = los.vorlage();
        werte = gesucht
            .iter()
            .map(|g| {
                let id = m.groesse_id(g).unwrap();
                (id, los.wert(id).unwrap())
            })
            .collect();
    }
    (kalt, start.elapsed() / n)
}

#[test]
#[ignore = "Zeitmessung, nur release"]
fn balken_zeiten() {
    let m = modell(BALKEN);
    let vor = zeit(
        m,
        &[
            ("q", 10e3),
            ("F", 20e3),
            ("a", 1.2),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("h", 0.1),
        ],
        &["f"],
        "q",
        20,
    );
    let um = zeit(
        m,
        &[
            ("q", 10e3),
            ("F", 0.0),
            ("a", 1.0),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("f", 0.004),
        ],
        &["h"],
        "f",
        20,
    );
    let vorwaerts = [
        ("q", 10e3),
        ("F", 20e3),
        ("a", 1.2),
        ("L", 2.0),
        ("E", 210e9),
        ("b", 0.05),
        ("h", 0.1),
    ];
    let a = zeit(m, &vorwaerts, &["f"], "a", 20);
    let l = zeit(m, &vorwaerts, &["f"], "L", 20);
    eprintln!("vorwärts f (kalt, warm): {vor:?}, umgekehrt h: {um:?}");
    eprintln!("a ziehen: {a:?}, L ziehen: {l:?}");
    // M29 Teil 2: Ableitungen des ganzen Verlaufs nach allen bekannten Größen.
    let namen: Vec<&str> = vorwaerts.iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, &["f", "w"]).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let mut b = Belegung::neu();
    for (name, w) in vorwaerts {
        b.setze(m.groesse_id(name).unwrap(), w);
    }
    let los = Ort::neu(gf, &b).unwrap().loese().unwrap();
    let w = m.groesse_id("w").unwrap();
    let start = Instant::now();
    let mut anzahl = 0;
    for _ in 0..20 {
        anzahl = los.verlauf_ableitungen(w).unwrap().len();
    }
    eprintln!(
        "Ableitungen von w nach {anzahl} Größen: {:?}",
        start.elapsed() / 20
    );
    // M29: Aufwand der Vorwärtsableitung mit vielen bekannten Größen (30 statt 7): E ist
    // ein Produkt aus E0 und 23 Faktoren.
    let faktoren: Vec<String> = (1..=23).map(|i| format!("e{i}")).collect();
    let mut text = String::from(BALKEN);
    for e in &faktoren {
        writeln!(text, "quantity {e} [1] \"Faktor\"").unwrap();
    }
    writeln!(
        text,
        "quantity E0 [Pa] \"Grundmodul\"\nblock Modul: E = E0*{}",
        faktoren.join("*")
    )
    .unwrap();
    let viele = modell(&text);
    let mut bekannt: Vec<(&str, f64)> = vorwaerts
        .iter()
        .map(|&(n, w)| if n == "E" { ("E0", w) } else { (n, w) })
        .collect();
    bekannt.extend(faktoren.iter().map(|e| (e.as_str(), 1.0)));
    let dreissig = zeit(viele, &bekannt, &["f"], "q", 20);
    let sieben = zeit(m, &vorwaerts, &["f"], "q", 20);
    eprintln!(
        "{} bekannte Größen: {dreissig:?}, 7 bekannte: {sieben:?}",
        bekannt.len()
    );
}

/// Warm aus der Vorlage einer Nachbarlösung gibt dasselbe wie kalt.
#[test]
fn warm_wie_kalt() {
    let m = modell(BALKEN);
    let bekannt = |f: f64| {
        [
            ("q", 10e3),
            ("F", 0.0),
            ("a", 1.0),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("f", f),
        ]
    };
    let namen: Vec<&str> = bekannt(0.0).iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, &["h"]).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let belegung = |f: f64| {
        let mut b = Belegung::neu();
        for (name, w) in bekannt(f) {
            b.setze(m.groesse_id(name).unwrap(), w);
        }
        b
    };
    let h = m.groesse_id("h").unwrap();
    let vorlage = Ort::neu(gf, &belegung(0.004))
        .unwrap()
        .loese()
        .unwrap()
        .vorlage();
    let kalt = Ort::neu(gf, &belegung(0.0041)).unwrap().loese().unwrap();
    let warm = Ort::neu(gf, &belegung(0.0041))
        .unwrap()
        .mit_vorlage(&vorlage)
        .loese()
        .unwrap();
    let (hk, hw) = (kalt.wert(h).unwrap(), warm.wert(h).unwrap());
    assert!((hw / hk - 1.0).abs() < 1e-10, "warm {hw}, kalt {hk}");
    assert!(warm.schritte() < kalt.schritte());
}

/// Warm auch bei verschobener Bruchstelle (Einzellast bei `a` gezogen): gleiche Zahl und
/// Ordnung der Bruchstellen, das Netz gilt bezogen je Abschnitt weiter.
#[test]
fn warm_bei_verschobener_bruchstelle() {
    let m = modell(BALKEN);
    let bekannt = |a: f64| {
        [
            ("q", 10e3),
            ("F", 20e3),
            ("a", a),
            ("L", 2.0),
            ("E", 210e9),
            ("b", 0.05),
            ("h", 0.1),
        ]
    };
    let namen: Vec<&str> = bekannt(0.0).iter().map(|(n, _)| *n).collect();
    let frage = Frage::aus_namen(m, &namen, &["f"]).unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = Box::leak(Box::new(s.pruefe(&frage).unwrap()));
    let belegung = |a: f64| {
        let mut b = Belegung::neu();
        for (name, w) in bekannt(a) {
            b.setze(m.groesse_id(name).unwrap(), w);
        }
        b
    };
    let f = m.groesse_id("f").unwrap();
    let vorlage = Ort::neu(gf, &belegung(1.2))
        .unwrap()
        .loese()
        .unwrap()
        .vorlage();
    let kalt = Ort::neu(gf, &belegung(1.25)).unwrap().loese().unwrap();
    let warm = Ort::neu(gf, &belegung(1.25))
        .unwrap()
        .mit_vorlage(&vorlage)
        .loese()
        .unwrap();
    let (fk, fw) = (kalt.wert(f).unwrap(), warm.wert(f).unwrap());
    assert!((fw / fk - 1.0).abs() < 1e-10, "warm {fw}, kalt {fk}");
    assert!(
        warm.schritte() < kalt.schritte(),
        "warm {}, kalt {}",
        warm.schritte(),
        kalt.schritte()
    );
}

/// M29: Zeiten von Unschärfe, Bereich und Bestes mit Verläufen am Balken.
#[test]
#[ignore = "Zeitmessung, nur release"]
fn kasten_und_bestes_zeiten() {
    let text = BALKEN
        .replace(
            "quantity E       [Pa]                     \"Elastizitätsmodul\"",
            "quantity E       [Pa]    uncertain 200e9..215e9 \"Elastizitätsmodul\"",
        )
        .replace(
            "quantity q       [N/m]   demand 0..1e6    \"Streckenlast\"",
            "quantity q       [N/m]   uncertain 9e3..11e3 \"Streckenlast\"",
        );
    let m = modell(&text);
    let frage = Frage::aus_namen(m, &["q", "F", "a", "L", "E", "b", "h", "sig_zul"], &["f"])
        .unwrap()
        .mit_nachweisen_aus_namen(m, &["Nachweis Durchbiegung", "Nachweis Spannung"])
        .unwrap();
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let gf = s.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    for (n, w) in [
        ("q", 10e3),
        ("F", 0.0),
        ("a", 1.0),
        ("L", 2.0),
        ("E", 210e9),
        ("b", 0.05),
        ("h", 0.1),
        ("sig_zul", 160e6),
    ] {
        b.setze(m.groesse_id(n).unwrap(), w);
    }
    let start = Instant::now();
    let u = wirknetz_kern::unschaerfe(&gf, &b).unwrap();
    let unschaerfe = start.elapsed();

    let m = modell(BALKEN);
    let s: &'static Struktur<'static> = Box::leak(Box::new(Struktur::neu(m)));
    let stellung = m.frage("Baureihe").unwrap().stellung().unwrap();
    let gf = s.pruefe(stellung.frage()).unwrap();
    let start = Instant::now();
    let bereich =
        wirknetz_kern::bereichsantwort(&gf, stellung.belegung(), stellung.bereiche()).unwrap();
    let bereich_zeit = start.elapsed();

    let stellung = m.frage("Leichtester").unwrap().stellung().unwrap();
    let gf = s.pruefe(stellung.frage()).unwrap();
    let start = Instant::now();
    let bestes = wirknetz_kern::Mehrstart::neu(&stellung.bestes(&gf).unwrap().unwrap())
        .unwrap()
        .loese()
        .unwrap();
    let bestes_zeit = start.elapsed();
    assert!(matches!(bestes.bestes, wirknetz_kern::Bestes::Gefunden(_)));
    eprintln!(
        "Unschärfe {unschaerfe:?} ({} Rechnungen gesamt), Bereich {bereich_zeit:?} ({} Rechnungen), Leichtester {bestes_zeit:?}",
        u.gesamt().rechnungen(),
        bereich.ergebnis().rechnungen()
    );
}
