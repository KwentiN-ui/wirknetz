//! Abnahme M6 Teil A: Zusatzblöcke der Frage am Messgerät mit Nachweisen, Punkt Bezug.
//! Toleranz 0,01, sofern nicht anders genannt.
#![expect(
    clippy::unwrap_used,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::{
    AbstandErsterOrdnung, Antwort, Belegung, Blockkennung, Blockname, FormelFehler, Frage,
    GepruefteFrage, GroesseId, LeseUrsache, Modell, Ort, RechenFehler, Struktur, StrukturFehler,
    ZusatzFehler, Zusatzblock, Zustand, lies_modell,
};

const MODELL: &str = include_str!("../../modelle/messgeraet_nachweise.wn");
const BEKANNT_A: [&str; 7] = ["S", "L", "c", "b", "h", "E", "rho"];

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist:+.6} statt {soll:+.6}"
    );
}

fn zusatz(modell: &Modell, texte: &[&str]) -> Vec<Zusatzblock> {
    texte
        .iter()
        .map(|t| Zusatzblock::lies(modell, t).unwrap())
        .collect()
}

fn frage(
    modell: &Modell,
    bekannt: &[&str],
    gesucht: &[&str],
    zusatzbloecke: &[&str],
    nachweise: &[&str],
) -> Frage {
    Frage::aus_namen(modell, bekannt, gesucht)
        .unwrap()
        .mit_zusatzbloecken(zusatz(modell, zusatzbloecke))
        .unwrap()
        .mit_nachweisen_aus_namen(modell, nachweise)
        .unwrap()
}

/// Startwerte wie in der Abnahme M3, dazu der Punkt Bezug.
fn startwerte(modell: &Modell) -> Belegung {
    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    for (name, wert) in [
        ("W", 2e-6),
        ("I", 1.5e-8),
        ("alpha", 0.1),
        ("d", 0.009),
        ("P", 9e3),
        ("w", 5e-4),
        ("eps", 1e-3),
        ("k", 2e7),
        ("g", 0.05),
        ("N", 0.05),
        ("m", 1.5),
    ] {
        belegung.setze(id(modell, name), wert);
    }
    belegung
}

fn loese(frage: &GepruefteFrage<'_>, belegung: &Belegung) -> (Antwort, Belegung) {
    let loesung = Ort::neu(frage, belegung).unwrap().loese().unwrap();
    (Antwort::aus(&loesung).unwrap(), loesung.belegung())
}

/// Fall 1: Auslegung mit Verhältnis.
#[test]
fn auslegung_mit_verhaeltnis() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let a = struktur
        .pruefe(&frage(&modell, &BEKANNT_A, &["eps"], &[], &[]))
        .unwrap();
    let (_, geloest) = loese(&a, &startwerte(&modell));
    let eps = geloest.wert(id(&modell, "eps")).unwrap();

    let auslegung = frage(
        &modell,
        &["S", "L", "c", "E", "rho", "eps"],
        &["b", "h", "m"],
        &["Verhaeltnis: h = 0.175*b"],
        &[],
    );
    let geprueft = struktur.pruefe(&auslegung).unwrap();
    let verhaeltnis = Blockkennung::Zusatz(auslegung.zusatz_id("Verhaeltnis").unwrap());
    assert!(
        geprueft
            .teile()
            .iter()
            .flat_map(wirknetz_kern::Teil::bloecke)
            .any(|b| b == verhaeltnis)
    );
    assert_eq!(
        geprueft.blockname(verhaeltnis),
        Blockname::Zusatz("Verhaeltnis".into())
    );
    assert!(geprueft.ungenutzte_zusatzbloecke().is_empty());

    let mut start = startwerte(&modell);
    start.setze(id(&modell, "eps"), eps);
    start.setze(id(&modell, "b"), 0.05);
    start.setze(id(&modell, "h"), 0.01);
    let (antwort, _) = loese(&geprueft, &start);
    let wert = |n: &str| antwort.ergebnis(id(&modell, n)).unwrap().wert();
    nahe(wert("b") / 0.076, 1.0, 1e-6, "b");
    nahe(wert("h") / 0.0133, 1.0, 1e-6, "h");
}

/// Fall 2: Waage über einen Zusatzblock, mit Gegenprobe über den Differenzenquotienten.
#[test]
fn waage_ueber_zusatzblock() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let bekannt = ["S", "L", "b", "h", "E", "rho"];
    let f = frage(
        &modell,
        &bekannt,
        &["eps"],
        &["Zustellung: c = 0.05*L"],
        &[],
    );
    let zustellung = Blockkennung::Zusatz(f.zusatz_id("Zustellung").unwrap());
    let geprueft = struktur.pruefe(&f).unwrap();
    let start = startwerte(&modell);
    let (antwort, geloest) = loese(&geprueft, &start);
    let eps = antwort.ergebnis(id(&modell, "eps")).unwrap();
    let ueber_l = eps.wirkung(id(&modell, "L")).unwrap();
    nahe(ueber_l.einfluss().wert(), 0.900, 0.01, "eps über L");

    let beitrag = |b: Blockkennung| {
        ueber_l
            .waage()
            .iter()
            .find(|x| x.block() == b)
            .unwrap()
            .wert()
    };
    let modellblock = |n: &str| Blockkennung::Modell(modell.block_id(n).unwrap());
    nahe(beitrag(zustellung), 0.9915, 0.01, "Zustellung");
    nahe(
        beitrag(modellblock("Dehnung am DMS")),
        1.000,
        0.01,
        "Dehnung",
    );
    nahe(
        beitrag(modellblock("Seildreieck")),
        -0.9416,
        0.01,
        "Seildreieck",
    );
    nahe(
        beitrag(modellblock("Steifigkeit Ruecken")),
        -0.1498,
        0.01,
        "Steifigkeit",
    );
    let summe: f64 = ueber_l
        .waage()
        .iter()
        .map(wirknetz_kern::Beitrag::wert)
        .sum();
    nahe(summe, ueber_l.einfluss().wert(), 1e-9, "Summe der Waage");

    // Differenzenquotient in ln L, zentral.
    let l = id(&modell, "L");
    let h = 1e-5_f64;
    let eps_bei = |faktor: f64| {
        let mut b = geloest.clone();
        b.setze(l, start.wert(l).unwrap() * faktor);
        loese(&geprueft, &b).1.wert(id(&modell, "eps")).unwrap()
    };
    let quotient = (eps_bei(h.exp()).ln() - eps_bei((-h).exp()).ln()) / (2.0 * h);
    nahe(
        quotient,
        ueber_l.einfluss().wert(),
        1e-6,
        "Differenzenquotient",
    );
}

/// Fall 3 und 6: Zusatz-Ungleichung als Nachweis; nicht genannt wird sie gemeldet.
#[test]
fn zusatz_ungleichung_als_nachweis() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let probe = ["Probe: eps*E <= 200e6"];
    let f = frage(&modell, &BEKANNT_A, &["eps"], &probe, &["Probe"]);
    let kennung = f.zusatz_id("Probe").unwrap();
    let geprueft = struktur.pruefe(&f).unwrap();
    assert!(geprueft.ungenutzte_zusatzbloecke().is_empty());
    let (antwort, _) = loese(&geprueft, &startwerte(&modell));
    let nachweis = antwort.nachweis(kennung).unwrap();
    assert_eq!(nachweis.block(), Blockkennung::Zusatz(kennung));
    let r = nachweis.bewertung().unwrap().auslastung().unwrap();
    nahe(r.auslastung(), 1.055, 0.01, "Auslastung");
    assert_eq!(r.zustand(), Zustand::Verletzt);
    let AbstandErsterOrdnung::Faktor(faktor) = r.abstand(id(&modell, "S")).unwrap().abstand()
    else {
        panic!("Faktor über S erwartet");
    };
    nahe(faktor, 0.945, 0.01, "Faktor über S");

    // Fall 6: ohne Nennung als Nachweis geht sie nicht ein und wird gemeldet.
    let f = frage(&modell, &BEKANNT_A, &["eps"], &probe, &[]);
    let geprueft = struktur.pruefe(&f).unwrap();
    assert_eq!(geprueft.ungenutzte_zusatzbloecke(), [kennung]);
    let (antwort, _) = loese(&geprueft, &startwerte(&modell));
    assert_eq!(antwort.ungenutzte_zusatzbloecke(), [kennung]);
    assert!(antwort.nachweise().is_empty());
}

/// Fall 4: Ein Zusatzblock über lauter bekannte Größen ist überzählig.
#[test]
fn ueberzaehliger_zusatzblock() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(
        &modell,
        &BEKANNT_A,
        &["eps"],
        &["Verhaeltnis: h = 0.175*b"],
        &[],
    );
    let fehler = struktur.pruefe(&f).unwrap_err();
    assert_eq!(
        fehler,
        StrukturFehler::Ueberzaehlig {
            bloecke: vec![Blockname::Zusatz("Verhaeltnis".into())]
        }
    );
    assert!(
        fehler.to_string().contains("Zusatzblock Verhaeltnis"),
        "{fehler}"
    );
}

/// Fall 5: Lesefehler.
#[test]
fn lesefehler() {
    let modell = lies_modell(MODELL).unwrap();
    assert_eq!(
        Zusatzblock::lies(&modell, "X: 3 = 3").unwrap_err(),
        ZusatzFehler::OhneGroesse { name: "X".into() }
    );
    assert!(matches!(
        Zusatzblock::lies(&modell, "X: h = 2*gibtsnicht").unwrap_err(),
        ZusatzFehler::Lesen(LeseUrsache::Formel {
            fehler: FormelFehler::UnbekannteGroesse { .. },
            ..
        })
    ));
    assert_eq!(
        Zusatzblock::lies(&modell, "Seildreieck: h = 2*b").unwrap_err(),
        ZusatzFehler::NameImModell {
            name: "Seildreieck".into()
        }
    );
    assert_eq!(
        Frage::neu(vec![], vec![])
            .mit_zusatzbloecken(zusatz(&modell, &["X: h = 2*b", "X: c = L"]))
            .unwrap_err(),
        ZusatzFehler::Doppelt { name: "X".into() }
    );
    assert!(matches!(
        Zusatzblock::lies(&modell, "X: h abhaengig b").unwrap_err(),
        ZusatzFehler::KeinVergleich { .. }
    ));
    // Eine Zusatz-Gleichung ist kein Nachweis.
    let f = frage(&modell, &BEKANNT_A, &["eps"], &["X: m = 2*b"], &["X"]);
    assert_eq!(
        Struktur::neu(&modell).pruefe(&f).unwrap_err(),
        StrukturFehler::KeineUngleichung {
            block: Blockname::Zusatz("X".into())
        }
    );
    let z = Zusatzblock::lies(&modell, "Probe: eps*E >= 1").unwrap();
    assert_eq!(z.als_modellzeile(), "block Probe: eps*E >= 1");
}

/// Fall 7: Kette mit 100 000 Blöcken und einer freien Größe am Ende. Ein Zusatzblock
/// bindet sie an die Kette; Aufwand wie ohne Zusatzblock, unabhängig von der Länge.
#[test]
fn zusatzblock_in_langer_kette() {
    let mut besucht = Vec::new();
    for glieder in [999_usize, 99_999] {
        let mut text =
            String::from("quantity k [1]\nquantity y [1]\nquantity x0 [1]\nblock K: x0 = k\n");
        for i in 1..=glieder {
            let p = i - 1;
            writeln!(text, "quantity x{i} [1]\nblock G{i}: x{i} = 1.001*x{p}").unwrap();
        }
        let modell = lies_modell(&text).unwrap();
        let struktur = Struktur::neu(&modell);
        let bekannt = format!("x{}", glieder - 9);
        let letzte = format!("x{glieder}");
        let mut zeiten = Vec::new();
        let mut schritte = Vec::new();
        for (gesucht, zusatzblock) in [
            (letzte.as_str(), None),
            ("y", Some(format!("Ende: y = 3*{letzte}"))),
        ] {
            let zusatzbloecke: Vec<&str> = zusatzblock.iter().map(String::as_str).collect();
            let f = frage(&modell, &[&bekannt], &[gesucht], &zusatzbloecke, &[]);
            let t = Instant::now();
            let geprueft = struktur.pruefe(&f).unwrap();
            let mut belegung = Belegung::neu();
            for g in geprueft.groessen_im_ausschnitt() {
                belegung.setze(g, 1.0);
            }
            let loesung = Ort::neu(&geprueft, &belegung).unwrap().loese().unwrap();
            let zeit = t.elapsed();
            let wert = loesung.wert(id(&modell, gesucht)).unwrap();
            let soll = 1.001_f64.powi(9) * if zusatzblock.is_some() { 3.0 } else { 1.0 };
            nahe(wert / soll, 1.0, 1e-12, gesucht);
            println!(
                "Kette mit {} Blöcken, {}: prüfen und lösen {zeit:.2?}, {} Blöcke im Ausschnitt, {} Nachbarschaften",
                glieder + 1,
                if zusatzblock.is_some() {
                    "mit Zusatzblock"
                } else {
                    "ohne Zusatzblock"
                },
                geprueft.anzahl_bloecke(),
                geprueft.besuchte_nachbarn()
            );
            zeiten.push(zeit);
            schritte.push(geprueft.besuchte_nachbarn());
        }
        besucht.push(schritte);
    }
    // Gleicher Aufwand in der kurzen und der langen Kette.
    assert_eq!(besucht[0], besucht[1]);
    assert!(besucht[1].iter().all(|&n| n < 100), "{besucht:?}");
}

/// Zwei widersprüchliche Zusatzblöcke: singulär in allen Anläufen, ohne den Rat zu
/// Bereich oder Startwert.
#[test]
fn widerspruechliche_zusatzbloecke_sind_singulaer() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(
        &modell,
        &["S", "L", "c", "E", "rho"],
        &["b", "h", "m", "eps"],
        &["V1: h = 0.175*b", "V2: h = 0.2*b"],
        &[],
    );
    let geprueft = struktur.pruefe(&f).unwrap();
    let fehler = Ort::neu(&geprueft, &startwerte(&modell))
        .unwrap()
        .loese()
        .unwrap_err();
    let RechenFehler::KeineLoesung {
        immer_singulaer,
        ref ohne_bereich,
        ref bloecke,
        ..
    } = fehler
    else {
        panic!("KeineLoesung erwartet: {fehler}");
    };
    assert!(immer_singulaer, "{fehler}");
    assert!(ohne_bereich.is_empty());
    assert!(
        bloecke.contains(&Blockname::Zusatz("V1".into())),
        "{bloecke:?}"
    );
    let text = fehler.to_string();
    assert!(
        text.contains("singulär") && !text.contains("hilft"),
        "{text}"
    );
}

/// Zusatzgröße der Frage: lesen, in einem Zusatzblock nutzen und als gesuchte Größe einer
/// gewöhnlichen Frage lösen.
#[test]
fn zusatzgroesse_als_gesuchte() {
    let modell = lies_modell(MODELL).unwrap();
    let mut groessen = wirknetz_kern::Zusatzgroessen::neu(&modell);
    let summe = groessen.lies(&modell, "summe [m] \"b plus h\"").unwrap();
    assert_eq!(groessen.id("summe"), Some(summe));
    assert!(matches!(
        groessen.lies(&modell, "summe [m]"),
        Err(ZusatzFehler::GroesseDoppelt { .. })
    ));
    assert!(matches!(
        groessen.lies(&modell, "b [m]"),
        Err(ZusatzFehler::GroesseImModell { .. })
    ));
    let block = Zusatzblock::lies_mit(&modell, &groessen, "Summe: summe = b + h").unwrap();
    let frage = Frage::aus_namen(&modell, &BEKANNT_A, &["eps"])
        .unwrap()
        .mit_zusatzgroessen(groessen)
        .sucht_auch(&[summe])
        .mit_zusatzbloecken(vec![block])
        .unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(&frage).unwrap();
    assert_eq!(geprueft.name(summe), Some("summe"));
    let (antwort, geloest) = loese(&geprueft, &startwerte(&modell));
    let b = geloest.wert(id(&modell, "b")).unwrap();
    let h = geloest.wert(id(&modell, "h")).unwrap();
    nahe(
        antwort.ergebnis(summe).unwrap().wert(),
        b + h,
        1e-12,
        "summe",
    );
}
