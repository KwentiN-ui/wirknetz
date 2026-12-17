//! Abnahme M11: Rechengang, eingesetzte Formel und Näherung am Ort.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::many_single_char_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen; kurze Namen wie in den Formeln"
)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::ausdruck::lies;
use wirknetz_kern::{
    Antwort, Ausdruck, Belegung, Blockkennung, Eingesetzt, Frage, GepruefteFrage, GroesseId, Grund,
    Gueltigkeit, Loesung, Modell, Naeherung, Ort, Rechengang, Schritt, Struktur, Wertart,
    lies_modell,
};

const GERADE: &str = include_str!("../../modelle/getriebestufe_gerade.wn");
const VORZEICHEN: &str = include_str!("../../pruefung/modelle/getriebestufe_vorzeichen.wn");
const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name} fehlt"))
}

fn block(modell: &Modell, name: &str) -> Blockkennung {
    modell.block_id(name).unwrap().into()
}

/// Liest eine Formel über die Größen des Modells.
fn formel(modell: &Modell, text: &str) -> Ausdruck {
    lies(text, &|n| modell.groesse_id(n)).unwrap()
}

/// Eine geprüfte Frage aus Namen.
fn frage<'m>(modell: &'m Modell, bekannt: &[&str], gesucht: &[&str]) -> GepruefteFrage<'m> {
    Struktur::neu(modell)
        .pruefe(&Frage::aus_namen(modell, bekannt, gesucht).unwrap())
        .unwrap()
}

/// Belegung aus Namen und Werten; auch Startwerte für Unbekannte.
fn belegung(modell: &Modell, werte: &[(&str, f64)]) -> Belegung {
    let mut b = Belegung::neu();
    for (name, wert) in werte {
        b.setze(id(modell, name), *wert);
    }
    b
}

fn loese<'f, 'm>(frage: &'f GepruefteFrage<'m>, werte: &Belegung) -> Loesung<'f, 'm> {
    Ort::neu(frage, werte).unwrap().loese().unwrap()
}

/// Werte des Punkts `AP2_Stufe1` mit Ersetzungen, ohne die Namen in `ohne`.
fn punkt(modell: &Modell, ersetzt: &[(&str, f64)], ohne: &[&str]) -> Vec<(String, f64)> {
    let mut werte: Vec<(String, f64)> = modell
        .punkt("AP2_Stufe1")
        .unwrap()
        .werte()
        .iter()
        .map(|(g, w)| (modell.name(*g).unwrap().to_owned(), *w))
        .filter(|(n, _)| !ohne.contains(&n.as_str()))
        .collect();
    for (name, wert) in ersetzt {
        match werte.iter_mut().find(|(n, _)| n == name) {
            Some(platz) => platz.1 = *wert,
            None => werte.push(((*name).to_owned(), *wert)),
        }
    }
    werte
}

/// Frage und Belegung aus einem Punkt.
fn aus_punkt<'m>(
    modell: &'m Modell,
    werte: &[(String, f64)],
    gesucht: &[&str],
) -> (GepruefteFrage<'m>, Belegung) {
    let namen: Vec<&str> = werte.iter().map(|(n, _)| n.as_str()).collect();
    let paare: Vec<(&str, f64)> = werte.iter().map(|(n, w)| (n.as_str(), *w)).collect();
    (frage(modell, &namen, gesucht), belegung(modell, &paare))
}

fn formel_von(gang: &Rechengang, groesse: GroesseId) -> &Ausdruck {
    match gang.schritt(groesse).unwrap() {
        Schritt::Formel { ausdruck, .. } => ausdruck,
        andere => panic!("Formel erwartet: {andere:?}"),
    }
}

fn gueltigkeit_von(gang: &Rechengang, groesse: GroesseId) -> Gueltigkeit {
    match gang.schritt(groesse).unwrap() {
        Schritt::Formel { gueltigkeit, .. } => gueltigkeit.clone(),
        andere => panic!("Formel erwartet: {andere:?}"),
    }
}

/// Wert eines Ausdrucks mit den Werten einer Lösung.
fn wert_in(ausdruck: &Ausdruck, loesung: &Loesung<'_, '_>) -> f64 {
    ausdruck.wert(&|g| loesung.wert(g)).unwrap()
}

#[test]
fn abnahme_1_kraft_und_spannung() {
    let modell = lies_modell(
        "quantity m [kg] 0..\nquantity g [m/s^2] 0..\nquantity F [N] 0..\nquantity A [m^2] 0..\nquantity sig [Pa] 0..\n\
         block Gewicht: F = m*g\nblock Spannung: sig = F/A",
    )
    .unwrap();
    let f = frage(&modell, &["m", "g", "A"], &["sig"]);
    let l = loese(
        &f,
        &belegung(&modell, &[("m", 10.0), ("g", 9.81), ("A", 0.002)]),
    );
    let gang = Rechengang::aus(&l);
    assert_eq!(gang.schritte().len(), 2);
    assert_eq!(formel_von(&gang, id(&modell, "F")), &formel(&modell, "m*g"));
    assert_eq!(
        formel_von(&gang, id(&modell, "sig")),
        &formel(&modell, "F/A")
    );
    assert_eq!(
        gang.eingesetzt(id(&modell, "sig")),
        Some(Eingesetzt::Geschlossen {
            ausdruck: formel(&modell, "m*g/A"),
            gueltigkeit: Gueltigkeit::Allgemein,
        })
    );
    assert_eq!(gang.text(&f), "F = m*g\nsig = F/A\n");

    let f = frage(&modell, &["m", "g", "sig"], &["A"]);
    let l = loese(
        &f,
        &belegung(&modell, &[("m", 10.0), ("g", 9.81), ("sig", 5e4)]),
    );
    let gang = Rechengang::aus(&l);
    assert_eq!(
        formel_von(&gang, id(&modell, "A")),
        &formel(&modell, "F/sig")
    );
    assert_eq!(
        gang.eingesetzt(id(&modell, "A")),
        Some(Eingesetzt::Geschlossen {
            ausdruck: formel(&modell, "m*g/sig"),
            gueltigkeit: Gueltigkeit::Allgemein,
        })
    );
}

#[test]
fn abnahme_2_getriebe_vorwaerts() {
    let modell = lies_modell(GERADE).unwrap();
    let (f, b) = aus_punkt(&modell, &punkt(&modell, &[], &[]), &["sigH1"]);
    let l = loese(&f, &b);
    let gang = Rechengang::aus(&l);
    for schritt in gang.schritte() {
        assert!(
            matches!(schritt, Schritt::Formel { .. }),
            "{schritt:?}\n{}",
            gang.text(&f)
        );
    }
    let atw = formel_von(&gang, id(&modell, "atw"));
    assert!(matches!(
        atw,
        Ausdruck::Fkt(wirknetz_kern::Funktion::Acos, _)
    ));
    assert_eq!(
        formel_von(&gang, id(&modell, "x2")),
        &formel(&modell, "xs - x1")
    );
    let text = gang.text(&f);
    for zeile in [
        "atw = acos(m*(z1 + z2)*cos(alpha)/(2*a))",
        "v = d1*pi*n",
        "x2 = xs - x1",
        "epsa = (z1*(tan(a01) - tan(atw)) + z2*(tan(a02) - tan(atw)))/(2*pi)",
    ] {
        assert!(text.lines().any(|z| z == zeile), "{zeile} fehlt in\n{text}");
    }
    assert_eq!(
        gueltigkeit_von(&gang, id(&modell, "atw")),
        Gueltigkeit::AstDesOrts
    );
    assert_eq!(
        gueltigkeit_von(&gang, id(&modell, "x2")),
        Gueltigkeit::Allgemein
    );
    let sig = id(&modell, "sigH1");
    let Some(Eingesetzt::ZuGross { knoten }) = gang.eingesetzt(sig) else {
        panic!("ZuGross erwartet: {:?}", gang.eingesetzt(sig));
    };
    println!("sigH1 eingesetzt: {knoten} Knoten\n{}", gang.text(&f));
    assert!(knoten > 200);
}

#[test]
fn abnahme_3_getriebe_rueckwaerts() {
    let modell = lies_modell(GERADE).unwrap();
    // xs aus dem Vorwärtslauf bei a = 0.125.
    let (f, b) = aus_punkt(&modell, &punkt(&modell, &[], &[]), &["xs"]);
    let xs = loese(&f, &b).wert(id(&modell, "xs")).unwrap();
    let (f, b) = aus_punkt(&modell, &punkt(&modell, &[("xs", xs)], &["a"]), &["a"]);
    let l = loese(&f, &b);
    let gang = Rechengang::aus(&l);
    let atw = id(&modell, "atw");
    assert_eq!(
        gang.schritt(atw),
        Some(&Schritt::Numerisch {
            groesse: atw,
            block: block(&modell, "Verschiebungssumme"),
            grund: Grund::Mehrfach { anzahl: 2 },
        })
    );
    let a = id(&modell, "a");
    assert!(matches!(gang.schritt(a), Some(Schritt::Formel { .. })));
    assert_eq!(
        gang.eingesetzt(a),
        Some(Eingesetzt::NichtGeschlossen {
            schritt: gang.schritt(atw).unwrap().clone()
        })
    );
    assert!(
        gang.text(&f)
            .contains("atw numerisch aus \"Verschiebungssumme\"")
    );
}

#[test]
fn abnahme_4_schleife_gemeinsam() {
    let modell = lies_modell(
        "quantity x [1] -10..10\nquantity y [1] -10..10\nquantity c [1] 0..\n\
         block S: x + y = c\nblock D: x - y = 3",
    )
    .unwrap();
    let f = frage(&modell, &["c"], &["x", "y"]);
    let l = loese(&f, &belegung(&modell, &[("c", 1.0)]));
    let gang = Rechengang::aus(&l);
    let [Schritt::Gemeinsam { paare }] = gang.schritte() else {
        panic!("ein gemeinsamer Schritt erwartet: {:?}", gang.schritte());
    };
    let bloecke: BTreeSet<Blockkennung> = paare.iter().map(|(b, _)| *b).collect();
    assert_eq!(
        bloecke,
        BTreeSet::from([block(&modell, "S"), block(&modell, "D")])
    );
    assert!(matches!(
        gang.eingesetzt(id(&modell, "x")),
        Some(Eingesetzt::NichtGeschlossen {
            schritt: Schritt::Gemeinsam { .. }
        })
    ));
}

#[test]
fn abnahme_5_wurzel_nach_dem_ast() {
    for (bereich, soll) in [("-5..0", "-sqrt(y + 4)"), ("0..5", "sqrt(y + 4)")] {
        let modell = lies_modell(&format!(
            "quantity x [1] {bereich}\nquantity y [1] -10..30\nblock P: y = x^2 - 4"
        ))
        .unwrap();
        let f = frage(&modell, &["y"], &["x"]);
        let l = loese(&f, &belegung(&modell, &[("y", 0.0)]));
        let gang = Rechengang::aus(&l);
        assert_eq!(
            formel_von(&gang, id(&modell, "x")),
            &formel(&modell, soll),
            "{bereich}"
        );
        assert_eq!(
            gueltigkeit_von(&gang, id(&modell, "x")),
            Gueltigkeit::AstDesOrts
        );
    }
}

#[test]
fn abnahme_6_sinus_nur_im_hauptwert() {
    let modell =
        lies_modell("quantity x [1] 0.1..3\nquantity y [1] -2..2\nblock S: y = sin(x)").unwrap();
    let f = frage(&modell, &["y"], &["x"]);
    let x = id(&modell, "x");
    let l = loese(&f, &belegung(&modell, &[("y", 2.5_f64.sin()), ("x", 2.5)]));
    assert!((l.wert(x).unwrap() - 2.5).abs() < 1e-12);
    let gang = Rechengang::aus(&l);
    assert_eq!(
        gang.schritt(x),
        Some(&Schritt::Numerisch {
            groesse: x,
            block: block(&modell, "S"),
            grund: Grund::AndererAst,
        })
    );
    let l = loese(&f, &belegung(&modell, &[("y", 0.5_f64.sin()), ("x", 0.5)]));
    let gang = Rechengang::aus(&l);
    assert_eq!(formel_von(&gang, x), &formel(&modell, "asin(y)"));
    assert_eq!(gueltigkeit_von(&gang, x), Gueltigkeit::AstDesOrts);
}

#[test]
fn abnahme_7_exponent_und_dritte_wurzel() {
    let modell =
        lies_modell("quantity x [1] -10..10\nquantity y [1] 0..\nblock P: y = 2^x").unwrap();
    let f = frage(&modell, &["y"], &["x"]);
    let l = loese(&f, &belegung(&modell, &[("y", 8.0)]));
    let gang = Rechengang::aus(&l);
    assert_eq!(
        formel_von(&gang, id(&modell, "x")),
        &formel(&modell, "ln(y)/ln(2)")
    );
    assert_eq!(
        gueltigkeit_von(&gang, id(&modell, "x")),
        Gueltigkeit::Allgemein
    );

    let modell =
        lies_modell("quantity x [1] -5..5\nquantity y [1] -200..200\nblock P: y = x^3").unwrap();
    let f = frage(&modell, &["y"], &["x"]);
    let x = id(&modell, "x");
    for y in [-8.0, 8.0] {
        let l = loese(&f, &belegung(&modell, &[("y", y)]));
        let gang = Rechengang::aus(&l);
        match gang.schritt(x).unwrap() {
            Schritt::Formel { ausdruck, .. } => {
                let ist = wert_in(ausdruck, &l);
                assert!((ist - l.wert(x).unwrap()).abs() < 1e-9, "y = {y}: {ist}");
                assert!((ist - y.signum() * 2.0).abs() < 1e-9, "y = {y}: {ist}");
            }
            Schritt::Numerisch { .. } => {}
            Schritt::Gemeinsam { .. } => panic!("ein Block"),
        }
        println!("y = {y}: {}", gang.text(&f));
    }
}

#[test]
fn abnahme_8_vorzeichen_fall_2() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let werte = punkt(
        &modell,
        &[("z2", 70.0), ("m", 0.00275), ("a", 0.125), ("x_min", -0.3)],
        &[],
    );
    let (f, b) = aus_punkt(&modell, &werte, &["x2"]);
    let l = loese(&f, &b);
    let x2 = id(&modell, "x2");
    assert!(l.wert(x2).unwrap() < 0.0);
    let gang = Rechengang::aus(&l);
    let weg = gang.fuer(x2).unwrap();
    for schritt in weg.schritte() {
        assert!(
            matches!(schritt, Schritt::Formel { .. }),
            "{schritt:?}\n{}",
            gang.text(&f)
        );
    }
    // atw über acos: nur auf dem Ast des Orts, und das erbt die eingesetzte Formel.
    let Some(Eingesetzt::Geschlossen {
        ausdruck: eingesetzt,
        gueltigkeit: Gueltigkeit::AstDesOrts,
    }) = gang.eingesetzt(x2)
    else {
        panic!("geschlossen erwartet: {:?}", gang.eingesetzt(x2));
    };
    assert!((wert_in(&eingesetzt, &l) - l.wert(x2).unwrap()).abs() < 1e-9);
    println!("{}", gang.text(&f));
}

/// `fuer(ziel)` nennt dieselben bekannten Größen wie die Wirkungen der Antwort.
fn pruefe_abhaengigkeit(f: &GepruefteFrage<'_>, l: &Loesung<'_, '_>) {
    let gang = Rechengang::aus(l);
    let antwort = Antwort::aus(l).unwrap();
    for &ziel in f.gesucht() {
        let weg = gang.fuer(ziel).unwrap();
        let aus_weg: BTreeSet<GroesseId> = weg.bekannt().iter().copied().collect();
        let aus_wirkung: BTreeSet<GroesseId> = antwort
            .ergebnis(ziel)
            .unwrap()
            .wirkungen()
            .iter()
            .map(wirknetz_kern::Wirkung::bekannt)
            .collect();
        assert_eq!(aus_weg, aus_wirkung, "{:?}", f.modell().name(ziel));
        // Der letzte Schritt ist der des Ziels, die Reihenfolge die der Lösung.
        assert!(weg.schritte().last().unwrap().groessen().any(|g| g == ziel));
    }
}

#[test]
fn abnahme_9_abhaengigkeit_wie_wirkungen() {
    let modell = lies_modell(GERADE).unwrap();
    let (f, b) = aus_punkt(
        &modell,
        &punkt(&modell, &[], &[]),
        &["sigH1", "epsa", "u", "x2"],
    );
    pruefe_abhaengigkeit(&f, &loese(&f, &b));

    let modell = lies_modell(MESSGERAET).unwrap();
    let bezug: Vec<(String, f64)> = modell
        .punkt("Bezug")
        .unwrap()
        .werte()
        .iter()
        .map(|(g, w)| (modell.name(*g).unwrap().to_owned(), *w))
        .collect();
    let (f, b) = aus_punkt(&modell, &bezug, &["eps", "N", "m", "w"]);
    let l = loese(&f, &b);
    pruefe_abhaengigkeit(&f, &l);
    println!("{}", Rechengang::aus(&l).text(&f));
}

/// Abweichung der Näherung von einer neuen Lösung, wenn jede bekannte Größe der Näherung
/// einzeln um den Anteil `schritt` wächst (Größen mit Vorzeichen: um diesen Anteil ihrer
/// Bereichsbreite). Relativ für eine positive gesuchte Größe, bezogen auf die
/// Bereichsbreite sonst. Je bekannte Größe der Näherung eine Abweichung, in ihrer Ordnung.
fn abweichungen(modell: &Modell, werte: &[(String, f64)], gesucht: &str, schritt: f64) -> Vec<f64> {
    let (f, b) = aus_punkt(modell, werte, &[gesucht]);
    let l = loese(&f, &b);
    let ziel = id(modell, gesucht);
    let n = Naeherung::aus(&l, ziel).unwrap();
    let z0 = l.wert(ziel).unwrap();
    assert_eq!(n.wert(&Belegung::neu()), Some(z0));
    assert_eq!(n.wert(&b), Some(z0));
    let breite_von = |g: GroesseId| {
        let groesse = modell.groesse(g).unwrap();
        match groesse.wertart() {
            Wertart::Positiv => None,
            Wertart::MitVorzeichen => Some(groesse.bereich().unwrap().massbreite()),
        }
    };
    assert!(!n.terme().is_empty());
    for paar in n.terme().windows(2) {
        assert!(paar[0].einfluss().bezogen().abs() >= paar[1].einfluss().bezogen().abs());
    }
    n.terme()
        .iter()
        .map(|term| {
            let x = term.groesse();
            let neu_x = match breite_von(x) {
                None => term.x0() * (1.0 + schritt),
                Some(breite) => term.x0() + schritt * breite,
            };
            let mut neu = b.clone();
            neu.setze(x, neu_x);
            let genau = loese(&f, &neu).wert(ziel).unwrap();
            let genaehert = n.wert(&neu).unwrap();
            let abweichung = match breite_von(ziel) {
                None => (genaehert / genau - 1.0).abs(),
                Some(breite) => (genaehert - genau).abs() / breite,
            };
            println!(
                "{gesucht} over {} um {schritt}: Abweichung {abweichung:.2e}",
                modell.name(x).unwrap()
            );
            abweichung
        })
        .collect()
}

/// Die Näherung ist am Ort genau und ihr Fehler von zweiter Ordnung: bei 0,1 % Änderung
/// höchstens 1e-4, und etwa ein Hundertstel des Fehlers bei 1 %. Bei 1 % selbst bleibt
/// er für stark gekrümmte Wirkungen (Achsabstand und Modul auf die Flankenpressung) über
/// 1e-3, siehe PR-Text.
fn pruefe_naeherung(modell: &Modell, werte: &[(String, f64)], gesucht: &str) {
    let grob = abweichungen(modell, werte, gesucht, 0.01);
    let fein = abweichungen(modell, werte, gesucht, 0.001);
    for (g, f) in grob.iter().zip(&fein) {
        assert!(*f <= 1e-4, "{gesucht}: {f:e} bei 0,1 %");
        assert!(
            *f <= g / 50.0 + 1e-12,
            "{gesucht}: {f:e} gegen {g:e}, nicht zweiter Ordnung"
        );
    }
}

#[test]
fn abnahme_10_naeherung_am_ort() {
    let modell = lies_modell(GERADE).unwrap();
    pruefe_naeherung(&modell, &punkt(&modell, &[], &[]), "sigH1");

    let modell = lies_modell(VORZEICHEN).unwrap();
    let fall_2 = punkt(
        &modell,
        &[("z2", 70.0), ("m", 0.00275), ("a", 0.125), ("x_min", -0.3)],
        &[],
    );
    // Gesuchte mit Vorzeichen über positive Größen.
    pruefe_naeherung(&modell, &fall_2, "xs");
    // Positive gesuchte über eine Größe mit Vorzeichen (xs bekannt, a gesucht).
    let (f, b) = aus_punkt(&modell, &fall_2, &["xs"]);
    let xs = loese(&f, &b).wert(id(&modell, "xs")).unwrap();
    let rueck = punkt(
        &modell,
        &[("z2", 70.0), ("m", 0.00275), ("xs", xs), ("x_min", -0.3)],
        &["a"],
    );
    pruefe_naeherung(&modell, &rueck, "a");
    // Gesuchte mit Vorzeichen über eine Größe mit Vorzeichen.
    let (f, b) = aus_punkt(&modell, &rueck, &["x2"]);
    let l = loese(&f, &b);
    let n = Naeherung::aus(&l, id(&modell, "x2")).unwrap();
    assert_eq!(n.wertart(), Wertart::MitVorzeichen);
    pruefe_naeherung(&modell, &rueck, "x2");
}

#[test]
fn abnahme_11_arkusfunktionen_im_modell() {
    let modell = lies_modell(
        "quantity x [1] 0.1..0.9\nquantity y [1] 0..\nblock B: y = asin(x) + acos(x/2) * atan(3*x)",
    )
    .unwrap();
    let x = id(&modell, "x");
    let y = id(&modell, "y");
    let funktion = |x: f64| x.asin() + (x / 2.0).acos() * (3.0 * x).atan();
    let f = frage(&modell, &["x"], &["y"]);
    let x0 = 0.4;
    let l = loese(&f, &belegung(&modell, &[("x", x0)]));
    assert!((l.wert(y).unwrap() - funktion(x0)).abs() < 1e-14);
    // Ableitung gegen den Differenzenquotienten.
    let h = 1e-6;
    let steigung = (funktion(x0 + h) - funktion(x0 - h)) / (2.0 * h);
    let exponent = steigung * x0 / funktion(x0);
    assert!((l.exponent(y, x).unwrap() - exponent).abs() < 1e-7);
    // Rückwärts löst Newton mit der Ableitung.
    let f = frage(&modell, &["y"], &["x"]);
    let l = loese(&f, &belegung(&modell, &[("y", funktion(0.7))]));
    assert!((l.wert(x).unwrap() - 0.7).abs() < 1e-12);
    // Schreiben und wieder lesen ergibt dieselbe Formel.
    let block = modell.block(modell.block_id("B").unwrap()).unwrap();
    let wirknetz_kern::Inhalt::Gleichung { rechts, .. } = block.inhalt() else {
        panic!("Gleichung erwartet");
    };
    let text = rechts.schreibe(&|g| modell.name(g)).to_string();
    assert!(text.contains("asin(x)") && text.contains("acos(") && text.contains("atan("));
    assert_eq!(&formel(&modell, &text), rechts);
}

/// Kette `y_i^2 = y_(i-1)`: jeder Schritt `y_i = sqrt(y_(i-1))`.
fn kette(anzahl: usize) -> String {
    let mut text = String::from("quantity y0 [1] 0..\n");
    for i in 1..=anzahl {
        let _ = writeln!(text, "quantity y{i} [1]\nblock R{i}: y{i}^2 = y{}", i - 1);
    }
    text
}

#[test]
fn abnahme_12_kette_mit_100000_bloecken() {
    // Im Debug-Bau nur ein Zehntel.
    const ANZAHL: usize = if cfg!(debug_assertions) {
        10_000
    } else {
        100_000
    };
    let modell = lies_modell(&kette(ANZAHL)).unwrap();
    let ende = format!("y{ANZAHL}");
    let f = frage(&modell, &["y0"], &[&ende]);
    let l = loese(&f, &belegung(&modell, &[("y0", 2.0)]));
    let t = Instant::now();
    let gang = Rechengang::aus(&l);
    let aufbau = t.elapsed();
    assert_eq!(gang.schritte().len(), ANZAHL);
    assert!(
        gang.schritte()
            .iter()
            .all(|s| matches!(s, Schritt::Formel { .. }))
    );
    let t = Instant::now();
    let eingesetzt = gang.eingesetzt(id(&modell, &ende));
    let einsetzen = t.elapsed();
    let Some(Eingesetzt::ZuGross { knoten }) = eingesetzt else {
        panic!("ZuGross erwartet: {eingesetzt:?}");
    };
    assert!(knoten > 200);
    let t = Instant::now();
    let weg = gang.fuer(id(&modell, &ende)).unwrap();
    let fuer = t.elapsed();
    assert_eq!(weg.schritte().len(), ANZAHL);
    assert_eq!(weg.bekannt(), &[id(&modell, "y0")]);
    println!(
        "Kette mit {ANZAHL} Blöcken: Rechengang {aufbau:.2?}, eingesetzt {einsetzen:.2?} \
         ({knoten} Knoten), Weg {fuer:.2?}"
    );
    // Die letzte Formel ist am Ort genau: y_n = 2^(1/2^n) ist fast 1.
    let y = id(&modell, &ende);
    assert!((wert_in(formel_von(&gang, y), &l) / l.wert(y).unwrap() - 1.0).abs() < 1e-12);
    if !cfg!(debug_assertions) {
        assert!(aufbau.as_secs_f64() < 2.0, "{aufbau:?}");
        assert!(einsetzen.as_secs_f64() < 0.5, "{einsetzen:?}");
    }
}
