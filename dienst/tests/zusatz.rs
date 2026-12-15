//! Vertrag M6 Teil B: Zusatzblöcke über die Protokoll-Typen gestellt liefern die Zahlen der
//! Kern-Abnahme (Fälle 1 bis 4 am Messgerät mit Nachweisen, Punkt Bezug); Kennungen von
//! Zusatzblöcken tragen im Typ ihre Herkunft.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Abstand, Antwort, BlockForm, BlockName, Blockkennung, Eintrag, Frage, FrageFehler, GroesseName,
    ModellName, NachweisStand, PunktName, Rolle, Zustand,
};

const NACHWEISE: &str = include_str!("../../modelle/messgeraet_nachweise.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen([(ModellName::neu("nachweise"), Quelle::Text(NACHWEISE.into()))])
}

const BEZUG: [(&str, &str); 7] = [
    ("S", "50e3"),
    ("L", "0.2"),
    ("c", "0.01"),
    ("b", "0.076"),
    ("h", "0.0133"),
    ("E", "210e9"),
    ("rho", "7850"),
];

fn eintrag(name: &str, rolle: Rolle) -> Eintrag {
    Eintrag {
        groesse: GroesseName::neu(name),
        rolle,
    }
}

fn bekannt(namen: &[&str]) -> Vec<Eintrag> {
    BEZUG
        .iter()
        .filter(|(n, _)| namen.contains(n))
        .map(|(n, w)| eintrag(n, Rolle::Bekannt((*w).into())))
        .collect()
}

fn frage(groessen: Vec<Eintrag>, zusatz: &[&str], nachweise: &[&str]) -> Frage {
    Frage {
        modell: ModellName::neu("nachweise"),
        groessen,
        nachweise: nachweise.iter().map(|n| BlockName::neu(*n)).collect(),
        start: Some(PunktName::neu("Bezug")),
        zusatz: zusatz.iter().map(|z| (*z).to_owned()).collect(),
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

const BEKANNT_A: [&str; 7] = ["S", "L", "c", "b", "h", "E", "rho"];

fn frage_a(zusatz: &[&str], nachweise: &[&str]) -> Frage {
    let mut groessen = bekannt(&BEKANNT_A);
    groessen.push(eintrag("eps", Rolle::Gesucht));
    frage(groessen, zusatz, nachweise)
}

fn wert(a: &Antwort, name: &str) -> f64 {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == name)
        .unwrap()
        .wert
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist:+.6} statt {soll:+.6}"
    );
}

fn zusatz(name: &str) -> Blockkennung {
    Blockkennung::Zusatz(BlockName::neu(name))
}

fn modellblock(name: &str) -> Blockkennung {
    Blockkennung::Modell(BlockName::neu(name))
}

/// Fall 1: Auslegung mit Verhältnis, eps aus Frage A gemerkt.
#[test]
fn fall_1_auslegung_mit_verhaeltnis() {
    let b = bestand();
    let eps = wert(&b.frage(&frage_a(&[], &[])).unwrap(), "eps");

    let mut groessen = bekannt(&["S", "L", "c", "E", "rho"]);
    groessen.push(eintrag("eps", Rolle::Bekannt(format!("{eps}"))));
    groessen.extend(["b", "h", "m"].map(|n| eintrag(n, Rolle::Gesucht)));
    let a = b
        .frage(&frage(groessen, &["Verhaeltnis: h = 0.175*b"], &[]))
        .unwrap();
    nahe(wert(&a, "b") / 0.076, 1.0, 1e-6, "b");
    nahe(wert(&a, "h") / 0.0133, 1.0, 1e-6, "h");
    assert!(a.ungenutzte_zusatzbloecke.is_empty());
    let info = a.verzeichnis.block(&BlockName::neu("Verhaeltnis")).unwrap();
    assert_eq!(info.name, zusatz("Verhaeltnis"));
    assert_eq!(info.form, BlockForm::Gleichung);
    assert_eq!(info.formel, "h = 0.175*b");
}

/// Fall 2: Die Waage nennt den Zusatzblock mit seiner Herkunft.
#[test]
fn fall_2_waage_ueber_zusatzblock() {
    let mut groessen = bekannt(&["S", "L", "b", "h", "E", "rho"]);
    groessen.push(eintrag("eps", Rolle::Gesucht));
    let a = bestand()
        .frage(&frage(groessen, &["Zustellung: c = 0.05*L"], &[]))
        .unwrap();
    let ueber_l = a
        .mit_zahl()
        .next()
        .unwrap()
        .wirkungen
        .eintraege()
        .iter()
        .find(|w| w.bekannt.als_str() == "L")
        .unwrap();
    nahe(ueber_l.einfluss.wert, 0.900, 0.01, "eps über L");
    let beitrag = |k: Blockkennung| {
        ueber_l
            .waage
            .eintraege()
            .iter()
            .find(|b| b.block == k)
            .unwrap_or_else(|| panic!("{k} fehlt in der Waage"))
            .wert
    };
    nahe(beitrag(zusatz("Zustellung")), 0.9915, 0.01, "Zustellung");
    nahe(
        beitrag(modellblock("Dehnung am DMS")),
        1.000,
        0.01,
        "Dehnung",
    );
    nahe(beitrag(modellblock("Seildreieck")), -0.9416, 0.01, "Seil");
    nahe(
        beitrag(modellblock("Steifigkeit Ruecken")),
        -0.1498,
        0.01,
        "Steifigkeit",
    );
}

/// Fall 3: Zusatz-Ungleichung als Nachweis; ohne Nennung wird sie als ungenutzt gemeldet.
#[test]
fn fall_3_zusatz_ungleichung_als_nachweis() {
    let probe = ["Probe: eps*E <= 200e6"];
    let antwort = bestand().frage(&frage_a(&probe, &["Probe"])).unwrap();
    let nachweis = antwort.nachweise.first().unwrap();
    assert_eq!(nachweis.block, zusatz("Probe"));
    let NachweisStand::Bewertet(protokoll::Bewertung::Auslastung(r)) = &nachweis.stand else {
        panic!("Probe nicht bewertet");
    };
    nahe(r.auslastung, 1.055, 0.01, "Auslastung");
    assert_eq!(r.zustand, Zustand::Verletzt);
    let ueber_s = r
        .abstaende
        .eintraege()
        .iter()
        .find(|x| x.bekannt.als_str() == "S")
        .unwrap();
    let Abstand::Faktor(f) = ueber_s.abstand else {
        panic!("Faktor über S erwartet");
    };
    nahe(f, 0.945, 0.01, "Faktor über S");

    let a = bestand().frage(&frage_a(&probe, &[])).unwrap();
    assert!(a.nachweise.is_empty());
    assert_eq!(a.ungenutzte_zusatzbloecke, [BlockName::neu("Probe")]);
}

/// Fall 4: Ein Zusatzblock über lauter bekannte Größen ist überzählig; der Fehler nennt ihn
/// als Zusatzblock.
#[test]
fn fall_4_ueberzaehliger_zusatzblock() {
    let f = bestand()
        .frage(&frage_a(&["Verhaeltnis: h = 0.175*b"], &[]))
        .unwrap_err();
    let FrageFehler::Struktur {
        betroffen, text, ..
    } = &f
    else {
        panic!("Strukturfehler erwartet: {f:?}");
    };
    assert_eq!(betroffen.bloecke.eintraege(), [zusatz("Verhaeltnis")]);
    assert!(text.contains("Zusatzblock Verhaeltnis"), "{text}");
    assert!(f.betrifft_block(&BlockName::neu("Verhaeltnis")));
}

/// Unlesbare oder doppelte Zusatzblöcke nennen ihre Eingabe.
#[test]
fn fehler_nennen_die_eingabe() {
    let fehler = |zusatz: &[&str]| bestand().frage(&frage_a(zusatz, &[])).unwrap_err();
    for eingabe in [
        "X: 3 = 3",
        "X: h = 2*gibtsnicht",
        "ohne Doppelpunkt",
        "Seildreieck: h = b",
    ] {
        match fehler(&[eingabe]) {
            FrageFehler::Zusatzblock { eingabe: e, .. } => assert_eq!(e, eingabe),
            f => panic!("{eingabe}: {f:?}"),
        }
    }
    match fehler(&["A: h <= b", "A: b <= h"]) {
        FrageFehler::Zusatzblock { eingabe, text } => {
            assert_eq!(eingabe, "A: b <= h");
            assert!(!text.is_empty());
        }
        f => panic!("doppelt: {f:?}"),
    }
}

/// Eine Formel über Größen des Modells im Wertfeld: der Fehler schlägt den Zusatzblock vor,
/// und mit ihm und der Größe frei ergibt die Frage dieselben Zahlen wie Fall 1.
#[test]
fn formel_im_wertfeld() {
    let b = bestand();
    let eps = wert(&b.frage(&frage_a(&[], &[])).unwrap(), "eps");
    let mut groessen = bekannt(&["S", "L", "c", "E", "rho"]);
    groessen.push(eintrag("eps", Rolle::Bekannt(format!("{eps}"))));
    groessen.push(eintrag("h", Rolle::Bekannt("0.175*b".into())));
    groessen.extend(["b", "m"].map(|n| eintrag(n, Rolle::Gesucht)));
    let FrageFehler::EingabeIstFormel {
        groesse, zusatz, ..
    } = b.frage(&frage(groessen.clone(), &[], &[])).unwrap_err()
    else {
        panic!("EingabeIstFormel erwartet");
    };
    assert_eq!(groesse.als_str(), "h");
    assert_eq!(zusatz, "Formel h: h = 0.175*b");

    if let Some(h) = groessen.iter_mut().find(|e| e.groesse.als_str() == "h") {
        h.rolle = Rolle::Frei;
    }
    let antwort = b.frage(&frage(groessen, &[&zusatz], &[])).unwrap();
    nahe(wert(&antwort, "b") / 0.076, 1.0, 1e-6, "b");

    let mut groessen = bekannt(&["S", "L", "c", "b", "E", "rho"]);
    groessen.push(eintrag("h", Rolle::Bekannt("0.1*gibtsnicht".into())));
    groessen.push(eintrag("eps", Rolle::Gesucht));
    assert!(matches!(
        b.frage(&frage(groessen, &[], &[])).unwrap_err(),
        FrageFehler::EingabeUnlesbar { .. }
    ));
}
