//! Vertrag zwischen Protokoll und Kern: die Abnahmefragen aus M2 und M3 über die
//! Protokoll-Typen gestellt liefern dieselben Zahlen; jede Fehler-Variante ist erreichbar.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Abstand, Antwort, Bewertung, BlockName, Eintrag, Frage, FrageFehler, GroesseName, Kennung,
    ModellName, NachweisStand, PunktName, Rolle, Zustand,
};

const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");
const NACHWEISE: &str = include_str!("../../modelle/messgeraet_nachweise.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen([
        (
            ModellName::neu("messgeraet"),
            Quelle::Text(MESSGERAET.into()),
        ),
        (ModellName::neu("nachweise"), Quelle::Text(NACHWEISE.into())),
        (
            ModellName::neu("kaputt"),
            Quelle::Text("quantity a [1] 0..\nblock X: a = b\n".into()),
        ),
    ])
}

fn bekannt(name: &str, wert: &str) -> Eintrag {
    Eintrag {
        groesse: GroesseName::neu(name),
        rolle: Rolle::Bekannt(wert.into()),
    }
}

fn gesucht(name: &str) -> Eintrag {
    Eintrag {
        groesse: GroesseName::neu(name),
        rolle: Rolle::Gesucht,
    }
}

fn frage(modell: &str, groessen: Vec<Eintrag>, nachweise: &[&str]) -> Frage {
    Frage {
        modell: ModellName::neu(modell),
        groessen,
        nachweise: nachweise.iter().map(|n| BlockName::neu(*n)).collect(),
        start: Some(PunktName::neu("Bezug")),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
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

fn bezug_ohne(ohne: &[&str]) -> Vec<Eintrag> {
    BEZUG
        .iter()
        .filter(|(n, _)| !ohne.contains(n))
        .map(|(n, w)| bekannt(n, w))
        .collect()
}

fn wert(antwort: &Antwort, name: &str) -> f64 {
    antwort
        .mit_zahl()
        .find(|e| e.gesucht.als_str() == name)
        .unwrap()
        .wert
}

fn exponent(antwort: &Antwort, gesucht: &str, ueber: &str) -> f64 {
    antwort
        .mit_zahl()
        .find(|e| e.gesucht.als_str() == gesucht)
        .unwrap()
        .wirkungen
        .eintraege()
        .iter()
        .find(|w| w.bekannt.als_str() == ueber)
        // Die Antwort ist dünn: nicht genannte bekannte Größen wirken nicht.
        .map_or(0.0, |w| w.einfluss.wert)
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!((ist - soll).abs() < toleranz, "{was}: {ist} statt {soll}");
}

fn relativ(ist: f64, soll: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() < 0.005,
        "{was}: {ist} statt {soll}"
    );
}

fn pruefe_exponenten(a: &Antwort, gesucht: &str, ueber: &[&str], soll: &[f64]) {
    for (x, s) in ueber.iter().zip(soll) {
        nahe(
            exponent(a, gesucht, x),
            *s,
            0.01,
            &format!("{gesucht} über {x}"),
        );
    }
}

#[test]
fn m2_frage_a() {
    let mut groessen = bezug_ohne(&[]);
    groessen.extend(["P", "w", "d", "eps", "g", "N", "m"].map(gesucht));
    let a = bestand()
        .frage(&frage("messgeraet", groessen, &[]))
        .unwrap();
    for (n, s) in [
        ("P", 9454.0),
        ("w", 5.036e-4),
        ("d", 9.496e-3),
        ("eps", 1.005e-3),
        ("g", 0.05327),
        ("N", 0.05057),
        ("m", 1.587),
    ] {
        relativ(wert(&a, n), s, n);
    }
    let ueber = ["S", "L", "c", "b", "h", "E"];
    pruefe_exponenten(&a, "eps", &ueber, &[0.95, -0.09, 0.99, -0.95, -1.85, -0.95]);
    pruefe_exponenten(&a, "N", &ueber, &[0.95, 1.90, 0.00, -0.95, -2.85, -0.95]);
}

#[test]
fn m2_frage_b() {
    let mut groessen = bezug_ohne(&["b", "h"]);
    groessen.extend([bekannt("eps", "1e-3"), bekannt("N", "0.05")]);
    groessen.extend(["b", "h", "m", "P"].map(gesucht));
    let a = bestand()
        .frage(&frage("messgeraet", groessen, &[]))
        .unwrap();
    for (n, s) in [("b", 0.0754), ("h", 0.0134), ("m", 1.58), ("P", 9.5e3)] {
        nahe(wert(&a, n) / s, 1.0, 0.01, n);
    }
    let ueber = ["S", "L", "c", "E", "eps", "N"];
    pruefe_exponenten(&a, "b", &ueber, &[1.00, -3.97, 2.97, -1.00, -3.00, 1.95]);
    pruefe_exponenten(&a, "h", &ueber, &[0.00, 1.99, -0.99, 0.00, 1.00, -1.00]);
}

#[test]
fn m2_frage_c() {
    let mut groessen = bezug_ohne(&["S"]);
    groessen.push(bekannt("eps", "1.00497e-3"));
    groessen.push(gesucht("S"));
    let a = bestand()
        .frage(&frage("messgeraet", groessen, &[]))
        .unwrap();
    nahe(wert(&a, "S") / 50e3, 1.0, 0.005, "S");
    let ueber = ["eps", "L", "c", "b", "h", "E"];
    pruefe_exponenten(&a, "S", &ueber, &[1.05, 0.10, -1.04, 1.00, 1.95, 1.00]);
}

fn m3_frage_a() -> Frage {
    let mut groessen = bezug_ohne(&[]);
    groessen.extend([bekannt("sig_zul", "250e6"), bekannt("b_min", "0.030")]);
    groessen.extend(["eps", "N"].map(gesucht));
    frage("nachweise", groessen, &["Spannungsnachweis"])
}

fn beitrag(a: &Antwort, gesucht: &str, ueber: &str, block: &str) -> f64 {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == gesucht)
        .unwrap()
        .wirkungen
        .eintraege()
        .iter()
        .find(|w| w.bekannt.als_str() == ueber)
        .unwrap()
        .waage
        .eintraege()
        .iter()
        .find(|b| b.block.name().als_str() == block)
        .map_or(0.0, |b| b.wert)
}

fn reichweite(a: &Antwort, block: &str) -> protokoll::Reichweite {
    let n = a
        .nachweise
        .iter()
        .find(|n| n.block.name().als_str() == block)
        .unwrap();
    match &n.stand {
        NachweisStand::Bewertet(Bewertung::Auslastung(r)) => r.clone(),
        NachweisStand::Bewertet(Bewertung::Abstand(s)) => panic!("Abstand statt Auslastung: {s:?}"),
        NachweisStand::NichtBewertbar { text } => panic!("{text}"),
    }
}

fn faktor(r: &protokoll::Reichweite, ueber: &str) -> f64 {
    match r
        .abstaende
        .eintraege()
        .iter()
        .find(|a| a.bekannt.als_str() == ueber)
        .unwrap()
        .abstand
    {
        Abstand::Faktor(f) => f,
        Abstand::Wert(_) | Abstand::Fern | Abstand::KeinEinfluss => {
            panic!("kein naher Faktor über {ueber}")
        }
    }
}

#[test]
fn m3_frage_a_antwort() {
    let a = bestand().frage(&m3_frage_a()).unwrap();
    nahe(
        beitrag(&a, "eps", "h", "Widerstandsmoment"),
        -2.00,
        0.01,
        "Waage eps/h W",
    );
    nahe(
        beitrag(&a, "eps", "h", "Flaechenmoment"),
        0.15,
        0.01,
        "Waage eps/h I",
    );
    nahe(
        beitrag(&a, "eps", "b", "Widerstandsmoment"),
        -1.00,
        0.01,
        "Waage eps/b W",
    );
    nahe(
        beitrag(&a, "eps", "b", "Flaechenmoment"),
        0.05,
        0.01,
        "Waage eps/b I",
    );
    nahe(
        beitrag(&a, "N", "h", "Flaechenmoment"),
        -2.85,
        0.01,
        "Waage N/h I",
    );
    let stuetzen: Vec<&str> = a.stuetzen[0]
        .liste
        .eintraege()
        .iter()
        .map(|s| s.bekannt.als_str())
        .collect();
    assert_eq!(&stuetzen[..2], ["h", "c"]);
    let r = reichweite(&a, "Spannungsnachweis");
    nahe(r.auslastung, 0.844, 0.01, "eta");
    assert_eq!(r.zustand, Zustand::Erfuellt);
    nahe(faktor(&r, "S"), 1.195, 0.01, "Abstand S");
    nahe(faktor(&r, "h"), 0.912, 0.01, "Abstand h");
}

#[test]
fn m3_frage_b_antwort() {
    let mut groessen = bezug_ohne(&["b", "h"]);
    groessen.extend([
        bekannt("eps", "1e-3"),
        bekannt("N", "0.05"),
        bekannt("b_min", "0.030"),
    ]);
    groessen.extend(["b", "h"].map(gesucht));
    let a = bestand()
        .frage(&frage("nachweise", groessen, &["Mindestbreite"]))
        .unwrap();
    let r = reichweite(&a, "Mindestbreite");
    nahe(r.auslastung, 0.398, 0.01, "eta");
    assert_eq!(r.zustand, Zustand::Erfuellt);
    nahe(faktor(&r, "L"), 1.26, 0.01, "Abstand L");
    nahe(faktor(&r, "c"), 0.733, 0.01, "Abstand c");
    nahe(faktor(&r, "eps"), 1.36, 0.01, "Abstand eps");
}

#[expect(clippy::needless_pass_by_value, reason = "kürzer an der Aufrufstelle")]
fn fehler(f: Frage) -> FrageFehler {
    bestand().frage(&f).unwrap_err()
}

#[test]
fn unlesbare_eingaben() {
    // `2*b` ist keine Zahl, sondern eine Formel: eigener Fehler mit Vorschlag (M6 Teil B).
    for eingabe in ["abc", "1e400", "", "2*b", "1/0"] {
        let mut groessen = bezug_ohne(&["S"]);
        groessen.push(bekannt("S", eingabe));
        groessen.push(gesucht("eps"));
        let f = fehler(frage("messgeraet", groessen, &[]));
        assert!(
            matches!(&f, FrageFehler::EingabeUnlesbar { groesse, .. }
                | FrageFehler::EingabeIstFormel { groesse, .. }
                | FrageFehler::WertFehlt { groesse, .. } if groesse.als_str() == "S"),
            "{eingabe:?}: {f:?}"
        );
        assert!(f.betrifft_groesse(&GroesseName::neu("S")));
        if eingabe.is_empty() {
            assert_eq!(f.to_string(), "Seilkraft (S) braucht einen Wert");
        }
    }
}

#[test]
fn konstanter_ausdruck_als_wert() {
    let frage_mit = |s: &str| {
        let mut groessen = bezug_ohne(&["S"]);
        groessen.push(bekannt("S", s));
        groessen.push(gesucht("eps"));
        wert(
            &bestand()
                .frage(&frage("messgeraet", groessen, &[]))
                .unwrap(),
            "eps",
        )
    };
    relativ(frage_mit("5*10^4"), frage_mit("50e3"), "eps");
}

#[test]
fn unbekannte_kennungen() {
    let mut groessen = bezug_ohne(&[]);
    groessen.push(gesucht("gibtsnicht"));
    assert_eq!(
        fehler(frage("messgeraet", groessen, &[])),
        FrageFehler::UnbekannteKennung(Kennung::Groesse(GroesseName::neu("gibtsnicht")))
    );
    let f = fehler(frage("nachweise", vec![gesucht("eps")], &["Kein Block"]));
    assert!(matches!(
        f,
        FrageFehler::UnbekannteKennung(Kennung::Block(_))
    ));
    let mut ohne_punkt = frage("messgeraet", vec![gesucht("eps")], &[]);
    ohne_punkt.start = Some(PunktName::neu("Nirgends"));
    assert!(matches!(
        fehler(ohne_punkt),
        FrageFehler::UnbekannteKennung(Kennung::Punkt(_))
    ));
    assert!(matches!(
        fehler(frage("gibtsnicht", vec![gesucht("eps")], &[])),
        FrageFehler::UnbekannteKennung(Kennung::Modell(_))
    ));
}

#[test]
fn unbestimmt_und_ueberzaehlig() {
    let mut groessen = bezug_ohne(&["S"]);
    groessen.push(gesucht("eps"));
    let f = fehler(frage("messgeraet", groessen, &[]));
    assert!(matches!(&f, FrageFehler::Struktur { .. }), "{f:?}");
    assert!(f.betrifft_groesse(&GroesseName::neu("eps")));
    assert!(f.to_string().contains("unbestimmt"), "{f}");
    let FrageFehler::Struktur { fehlt, .. } = &f else {
        panic!("{f:?}")
    };
    // Eine einzige Größe genügt, etwa die Querkraft P statt der Last S.
    assert!(
        fehlt
            .iter()
            .any(|x| x.gesucht.als_str() == "eps"
                && x.vorschlaege.first().is_some_and(|v| v.len() == 1)),
        "{fehlt:?}"
    );

    let mut groessen = bezug_ohne(&["rho"]);
    groessen.push(bekannt("P", "9454"));
    groessen.extend(["d", "w"].map(gesucht));
    let f = fehler(frage("messgeraet", groessen, &[]));
    assert!(matches!(&f, FrageFehler::Struktur { .. }), "{f:?}");
    assert!(f.to_string().contains("überzählig"), "{f}");
    assert!(
        matches!(&f, FrageFehler::Struktur { betroffen, .. } if betroffen.bloecke.gesamt() > 0)
    );
}

#[test]
fn rechenfehler_nennt_die_groesse() {
    let mut groessen = bezug_ohne(&["L"]);
    groessen.push(bekannt("L", "-0.2"));
    groessen.push(gesucht("eps"));
    let f = fehler(frage("messgeraet", groessen, &[]));
    assert!(matches!(&f, FrageFehler::Rechnen { .. }), "{f:?}");
    assert!(f.betrifft_groesse(&GroesseName::neu("L")));
}

#[test]
fn fehlerhaftes_modell_ist_gelistet_und_nicht_geladen() {
    let b = bestand();
    let liste = b.modellliste();
    let kaputt = liste
        .eintraege()
        .iter()
        .find(|e| e.name.als_str() == "kaputt")
        .unwrap();
    assert!(matches!(
        &kaputt.zustand,
        protokoll::ModellZustand::Fehlerhaft(protokoll::LadeFehler::Lesen { zeile: 2, .. })
    ));
    assert!(matches!(
        fehler(frage("kaputt", vec![gesucht("a")], &[])),
        FrageFehler::ModellNichtGeladen { .. }
    ));
}

/// Eine Frage nur mit Nachweis: keine gesuchte Größe, die Reichweite kommt trotzdem.
#[test]
fn nur_nachweis() {
    let mut groessen = bezug_ohne(&[]);
    groessen.extend([bekannt("sig_zul", "250e6"), bekannt("b_min", "0.030")]);
    let a = bestand()
        .frage(&frage("nachweise", groessen, &["Spannungsnachweis"]))
        .unwrap();
    assert!(a.ergebnisse.is_empty());
    let r = reichweite(&a, "Spannungsnachweis");
    assert!(r.auslastung > 0.0);
}

#[test]
fn ueberbestimmt_mit_widerspruch() {
    let bestand = Bestand::aus_quellen([(
        ModellName::neu("ueber"),
        Quelle::Text(
            "quantity a [1] 0..\nquantity b [1] 0..\nquantity c [1] 0..\nquantity z [1] 0..\nblock X: a = 2 * b\nblock Y: c = b + 1\n"
                .into(),
        ),
    )]);
    let mut f = frage(
        "ueber",
        vec![
            bekannt("a", "5"),
            bekannt("b", "2"),
            bekannt("z", "7"),
            gesucht("c"),
        ],
        &[],
    );
    f.start = None;
    let a = bestand.frage(&f).unwrap();
    nahe(wert(&a, "c"), 3.0, 1e-9, "c");
    let u = &a.ueberzaehlig;
    assert!(
        u.stellen.iter().any(|s| s.block.name().als_str() == "X"
            && matches!(s.stand, protokoll::Widerspruchsstand::Widerspricht { .. })),
        "{u:?}"
    );
}
