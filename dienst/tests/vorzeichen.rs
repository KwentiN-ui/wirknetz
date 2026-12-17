//! Größen mit Vorzeichen (M10 Teil B): Wertart, die vier Wirkformen, Nachweise mit Abstand,
//! Abstand zur Grenze als Wert und Verläufe über Faktoren und Werte, über das Protokoll.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Abstand, Antwort, Bewertung, BlockName, Eintrag, Frage, FrageFehler, GroesseName, Kreuzung,
    ModellName, NachweisStand, Nachweiswert, PunktName, Rolle, Spanne, Stelle, VerlaufAnfrage,
    VerlaufAntwort, VerlaufEnde, Wertart, Wirkform, Zustand,
};

const MODELL: &str = include_str!("../../pruefung/modelle/getriebestufe_vorzeichen.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen([(ModellName::neu("vz"), Quelle::Text(MODELL.into()))])
}

/// Werte des Punkts `AP2_Stufe1` mit z2 = 70 und m = 0.00275 (Fall 2 des Kerns).
const FALL_2: [(&str, &str); 15] = [
    ("T", "205.0593"),
    ("n", "25"),
    ("z1", "21"),
    ("z2", "70"),
    ("m", "0.00275"),
    ("a", "0.125"),
    ("bw", "0.035"),
    ("alpha", "0.3490658503988659"),
    ("KA", "1.1"),
    ("KHb", "1.7"),
    ("fK", "290.58"),
    ("ZE", "0.1898"),
    ("sigHzul", "1200"),
    ("x_max", "1.5"),
    ("x_min", "-0.3"),
];

/// Frage auf Fall 2 mit ersetzten Werten, ohne die genannten bekannten Größen.
fn frage(ersetzt: &[(&str, &str)], ohne: &[&str], gesucht: &[&str], nachweise: &[&str]) -> Frage {
    let mut groessen: Vec<Eintrag> = FALL_2
        .iter()
        .filter(|(n, _)| !ohne.contains(n))
        .map(|(n, w)| {
            let w = ersetzt.iter().find(|(e, _)| e == n).map_or(*w, |(_, w)| *w);
            Eintrag {
                groesse: GroesseName::neu(*n),
                rolle: Rolle::Bekannt(w.into()),
            }
        })
        .collect();
    for (n, w) in ersetzt {
        if !FALL_2.iter().any(|(f, _)| f == n) {
            groessen.push(Eintrag {
                groesse: GroesseName::neu(*n),
                rolle: Rolle::Bekannt((*w).into()),
            });
        }
    }
    groessen.extend(gesucht.iter().map(|g| Eintrag {
        groesse: GroesseName::neu(*g),
        rolle: Rolle::Gesucht,
    }));
    Frage {
        modell: ModellName::neu("vz"),
        groessen,
        nachweise: nachweise.iter().map(|n| BlockName::neu(*n)).collect(),
        start: Some(PunktName::neu("AP2_Stufe1")),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() < toleranz,
        "{was}: {ist} statt {soll}"
    );
}

fn wert(a: &Antwort, name: &str) -> f64 {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == name)
        .unwrap()
        .wert
}

fn wirkung(a: &Antwort, gesucht: &str, ueber: &str) -> protokoll::Einfluss {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == gesucht)
        .unwrap()
        .wirkungen
        .eintraege()
        .iter()
        .find(|w| w.bekannt.als_str() == ueber)
        .unwrap()
        .einfluss
}

#[test]
fn wertart_negative_werte_und_wirkformen() {
    let b = bestand();
    let a = b.frage(&frage(&[], &[], &["xs", "x2"], &[])).unwrap();
    relativ(wert(&a, "xs"), -0.045_282_551_38, 1e-8, "xs");
    relativ(wert(&a, "x2"), -0.256_749_008_3, 1e-8, "x2");
    let xs = a.verzeichnis.groesse(&GroesseName::neu("xs")).unwrap();
    assert_eq!(xs.wertart, Wertart::MitVorzeichen);
    assert!(xs.bereich.is_some_and(|b| b.unten.is_some_and(|u| u < 0.0)));
    let m = a.verzeichnis.groesse(&GroesseName::neu("m")).unwrap();
    assert_eq!(m.wertart, Wertart::Positiv);
    // z mit Vorzeichen über x positiv; die Waage summiert in derselben Form.
    let xs_a = wirkung(&a, "xs", "a");
    assert_eq!(xs_a.form, Wirkform::EinheitenJeRelativ);
    let waage: f64 = a
        .mit_zahl()
        .find(|e| e.gesucht.als_str() == "xs")
        .unwrap()
        .wirkungen
        .eintraege()
        .iter()
        .find(|w| w.bekannt.als_str() == "a")
        .unwrap()
        .waage
        .eintraege()
        .iter()
        .map(|b| b.wert)
        .sum();
    relativ(waage, xs_a.wert, 1e-6, "Summe der Waage");
    // Stützen tragen dieselbe Form.
    let stuetze = a
        .stuetzen
        .iter()
        .find(|s| s.gesucht.als_str() == "xs")
        .unwrap()
        .liste
        .eintraege()
        .iter()
        .find(|s| s.bekannt.als_str() == "a")
        .unwrap();
    assert_eq!(stuetze.einfluss.form, Wirkform::EinheitenJeRelativ);

    // Rückwärts: xs bekannt (null), a gesucht. a positiv über xs, x2 über xs.
    let r = b
        .frage(&frage(&[("xs", "0")], &["a"], &["a", "x2"], &[]))
        .unwrap();
    relativ(wert(&r, "a"), 0.125_125, 1e-8, "a für xs = 0");
    assert_eq!(wirkung(&r, "a", "xs").form, Wirkform::RelativJeEinheit);
    assert_eq!(wirkung(&r, "x2", "xs").form, Wirkform::Steigung);
    assert_eq!(wirkung(&r, "a", "m").form, Wirkform::Exponent);

    // Null und negativ als Eingabe für eine positive Größe bleibt der bekannte Fehler.
    let f = b.frage(&frage(&[("m", "-0.003")], &[], &["xs"], &[]));
    assert!(matches!(f, Err(FrageFehler::Rechnen { .. })), "{f:?}");
}

#[test]
fn nachweis_mit_abstand_und_grenze_als_wert() {
    let b = bestand();
    let nachweise = ["Unterschnitt Rad", "Flanke Ritzel"];
    let a = b.frage(&frage(&[], &[], &["x2"], &nachweise)).unwrap();
    let stand = |name: &str| {
        &a.nachweise
            .iter()
            .find(|n| n.block.name().als_str() == name)
            .unwrap()
            .stand
    };
    let NachweisStand::Bewertet(Bewertung::Abstand(s)) = stand("Unterschnitt Rad") else {
        panic!("Abstand erwartet: {:?}", stand("Unterschnitt Rad"));
    };
    relativ(s.abstand, 0.043_250_991_7, 1e-7, "Abstand");
    assert_eq!(s.zustand, Zustand::Erfuellt);
    let ueber = |name: &str| {
        s.abstaende
            .eintraege()
            .iter()
            .find(|g| g.bekannt.als_str() == name)
            .unwrap()
    };
    let x_min = ueber("x_min");
    assert_eq!(x_min.einfluss.form, Wirkform::Steigung);
    let Abstand::Wert(grenze) = x_min.abstand else {
        panic!("Wert erwartet: {:?}", x_min.abstand);
    };
    relativ(grenze, -0.256_749_008_3, 1e-7, "x_min an der Grenze");
    assert!(matches!(ueber("a").abstand, Abstand::Faktor(_)));
    assert_eq!(ueber("a").einfluss.form, Wirkform::EinheitenJeRelativ);
    assert!(matches!(
        stand("Flanke Ritzel"),
        NachweisStand::Bewertet(Bewertung::Auslastung(_))
    ));

    let verletzt = b
        .frage(&frage(&[("x_min", "-0.2")], &[], &["x2"], &nachweise))
        .unwrap();
    let n = verletzt
        .nachweise
        .iter()
        .find(|n| n.block.name().als_str() == "Unterschnitt Rad")
        .unwrap();
    let NachweisStand::Bewertet(bw) = &n.stand else {
        panic!("{:?}", n.stand);
    };
    assert_eq!(bw.zustand(), Zustand::Verletzt);
}

fn verlauf(
    gesucht: &[&str],
    ueber: &str,
    spanne: Option<Spanne>,
) -> Result<VerlaufAntwort, FrageFehler> {
    bestand().verlauf(&VerlaufAnfrage {
        frage: frage(&[], &[], gesucht, &["Unterschnitt Rad"]),
        ueber: GroesseName::neu(ueber),
        spanne,
    })
}

#[test]
fn verlauf_ueber_faktoren_und_werte() {
    // xs über a: Faktoren, gesucht mit Vorzeichen, Nulldurchgang ohne Ende.
    let v = verlauf(
        &["xs"],
        "a",
        Some(Spanne::Faktoren {
            unten: "0.99".into(),
            oben: "1.01".into(),
        }),
    )
    .unwrap();
    assert_eq!(v.ende_unten, VerlaufEnde::Vollstaendig);
    assert_eq!(v.ende_oben, VerlaufEnde::Vollstaendig);
    assert!(
        v.punkte
            .iter()
            .all(|p| matches!(p.stelle, Stelle::Faktor(_)))
    );
    let xs: Vec<f64> = v.punkte.iter().map(|p| p.werte[0]).collect();
    assert!(xs.iter().any(|w| *w < 0.0) && xs.iter().any(|w| *w > 0.0));
    assert!(
        v.punkte
            .iter()
            .all(|p| p.einfluesse[0].form == Wirkform::EinheitenJeRelativ)
    );
    assert!(
        v.punkte
            .iter()
            .all(|p| matches!(p.nachweise[0], Nachweiswert::Abstand(_)))
    );
    assert_eq!(v.tragweiten[0].einfluss.form, Wirkform::EinheitenJeRelativ);

    // x2 über x_min: Werte; der Abstand kreuzt null bei x_min = x2.
    let w = verlauf(
        &["x2"],
        "x_min",
        Some(Spanne::Werte {
            von: "-0.5".into(),
            bis: "0".into(),
        }),
    )
    .unwrap();
    assert!(w.punkte.iter().all(|p| matches!(p.stelle, Stelle::Wert(_))));
    let u = &w.uebergaenge[0];
    let Kreuzung::Bei(Stelle::Wert(x)) = u.oben else {
        panic!("Übergang oben als Wert erwartet: {u:?}");
    };
    relativ(x, -0.256_749_008_3, 1e-5, "Übergang");
    assert!(matches!(u.erste_ordnung, Some(Abstand::Wert(_))));
    // Ohne Spanne der ganze Bereich.
    let ganz = verlauf(&["x2"], "x_min", None).unwrap();
    let (erster, letzter) = (ganz.punkte.first().unwrap(), ganz.punkte.last().unwrap());
    assert!(
        erster.x <= -1.99 && letzter.x >= 1.99,
        "{} bis {}",
        erster.x,
        letzter.x
    );

    // Faktoren über eine Größe mit Vorzeichen passen nicht.
    let f = verlauf(
        &["x2"],
        "x_min",
        Some(Spanne::Faktoren {
            unten: "0.5".into(),
            oben: "2".into(),
        }),
    );
    assert!(
        matches!(f, Err(FrageFehler::EingabeUnlesbar { .. })),
        "{f:?}"
    );
}
