//! Frageart "Bestes" (M15 Teil B) über das Protokoll: jede Variante des Ergebnisses, die
//! Fehler des Baus, Auslegungsfälle und Zusatzgrößen.
#![expect(
    clippy::panic,
    clippy::many_single_char_names,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::time::{Duration, Instant};

use dienst::{Bestand, Quelle};
use protokoll::{
    Auslegungsfall, Bereich, BestesAnfrage, BestesAntwort, BestesErgebnis, BestesFehler, Bindend,
    BlockName, Eintrag, Frage, GroesseName, ModellName, Optimiert, PunktName, Rolle, Zielrichtung,
};

const KRAN: &str = include_str!("../../modelle/kran_zahlen.wn");
const KRAN_KATALOG: &str = include_str!("../../modelle/kran_katalog.wn");
const GETRIEBE: &str = include_str!("../../pruefung/modelle/getriebe_bereiche.wn");
const GETRIEBE_OHNE: &str = include_str!("../../modelle/getriebestufe_gerade.wn");
const TABELLEN: &str = include_str!("../../pruefung/modelle/tabellen_bereiche.wn");
const MESSGERAET: &str = include_str!("../../pruefung/modelle/messgeraet_bereiche.wn");
const UNERFUELLBAR: &str = include_str!("../../pruefung/modelle/unerfuellbar.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen(
        [
            ("kran", KRAN),
            ("kran_katalog", KRAN_KATALOG),
            ("getriebe", GETRIEBE),
            ("getriebe_ohne", GETRIEBE_OHNE),
            ("tabellen", TABELLEN),
            ("messgeraet", MESSGERAET),
            ("unerfuellbar", UNERFUELLBAR),
        ]
        .map(|(n, t)| (ModellName::neu(n), Quelle::Text(t.into()))),
    )
}

fn frage(modell: &str, bekannt: &[(&str, &str)], gesucht: &[&str], start: &str) -> Frage {
    let mut f = Frage::leer(ModellName::neu(modell));
    f.groessen = bekannt
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).into()),
        })
        .chain(gesucht.iter().map(|g| Eintrag {
            groesse: GroesseName::neu(*g),
            rolle: Rolle::Gesucht,
        }))
        .collect();
    f.start = Some(PunktName::neu(start));
    f
}

const GETRIEBE_WERTE: [(&str, &str); 15] = [
    ("T", "205.0593"),
    ("n", "25"),
    ("z1", "21"),
    ("z2", "60"),
    ("m", "0.003"),
    ("a", "0.125"),
    ("bw", "0.035"),
    ("alpha", "0.3490658503988659"),
    ("KA", "1.1"),
    ("KHb", "1.7"),
    ("fK", "290.58"),
    ("ZE", "0.1898"),
    ("sigHzul", "1200"),
    ("x_max", "1.5"),
    ("n", "25"),
];

const KRAN_WERTE: [(&str, &str); 12] = [
    ("Q", "10000"),
    ("L", "22"),
    ("HK", "1"),
    ("v_h", "0.13"),
    ("R_zul", "80000"),
    ("sig_y", "235e6"),
    ("h", "1.2"),
    ("b", "0.5"),
    ("a", "2"),
    ("t_w", "0.0075"),
    ("t_f", "0.008"),
    ("n_R", "2"),
];

fn kran_anfrage(auslegungsfaelle: Vec<Auslegungsfall>) -> BestesAnfrage {
    let mut f = frage("kran", &KRAN_WERTE, &["m_ges"], "Beispielkran");
    f.nachweise = [
        "Nachweis Spannung",
        "Nachweis Durchbiegung",
        "Nachweis Beulen",
        "Nachweis Radlast",
    ]
    .map(BlockName::neu)
    .to_vec();
    BestesAnfrage {
        frage: f,
        ziel: GroesseName::neu("m_ges"),
        richtung: Zielrichtung::Kleinstes,
        optimiert: ["h", "b", "t_w", "t_f"]
            .map(|g| Optimiert::ohne_bereich(GroesseName::neu(g)))
            .to_vec(),
        auslegungsfaelle,
    }
}

fn gefunden(a: &BestesAntwort) -> &[Bindend] {
    match &a.ergebnis {
        BestesErgebnis::Gefunden { bindend, .. } => bindend,
        anders => panic!("nicht gefunden: {anders:?}"),
    }
}

fn schwer() -> Auslegungsfall {
    Auslegungsfall {
        name: "schwer".into(),
        werte: vec![
            (GroesseName::neu("Q"), "16000".into()),
            (GroesseName::neu("L"), "26".into()),
        ],
    }
}

#[test]
fn kran_leichtester_mit_und_ohne_auslegungsfall() {
    let b = bestand();
    let beginn = Instant::now();
    let a = b.bestes(&kran_anfrage(vec![])).unwrap();
    println!("Kran-Suche: {:.1} ms", beginn.elapsed().as_secs_f64() * 1e3);
    let bindend = gefunden(&a);
    let v = a.ergebnis.vorschlag();
    assert!(v.zulaessig);
    assert!(v.ziel_nachher < v.ziel_vorher.unwrap(), "{v:?}");
    assert_eq!(v.frei.len(), 4);
    assert_eq!(a.auslegungsfaelle, ["Arbeitspunkt"]);
    assert!(
        bindend
            .iter()
            .any(|x| matches!(x, Bindend::Nachweis { .. })),
        "{bindend:?}"
    );
    assert_eq!(v.nachweise.len(), 4);
    assert!(v.start_verletzt.is_empty(), "{:?}", v.start_verletzt);
    assert!(a.verzeichnis.groesse(&GroesseName::neu("h")).is_some());
    // b und t_f gehen nur als Produkt ein: Das beste Ziel liegt an mehreren Orten.
    assert_eq!(
        v.mehrdeutig,
        [GroesseName::neu("b"), GroesseName::neu("t_f")]
    );

    // Ein schwerer Auslegungsfall macht den Kran schwerer; ein bindender Nachweis nennt ihn.
    let s = b.bestes(&kran_anfrage(vec![schwer()])).unwrap();
    let bindend = gefunden(&s);
    assert_eq!(s.auslegungsfaelle, ["Arbeitspunkt", "schwer"]);
    assert!(s.ergebnis.vorschlag().ziel_nachher > v.ziel_nachher);
    // Der Arbeitspunkt verletzt Nachweise nur im Auslegungsfall schwer, jeder mit Auslastung über 1.
    let start = &s.ergebnis.vorschlag().start_verletzt;
    assert!(!start.is_empty());
    for x in start {
        assert_eq!(x.auslegungsfall, "schwer");
        assert!(x.wert.erfuellt() == Some(false), "{x:?}");
        assert!(s.verzeichnis.block(x.block.name()).is_some());
    }
    assert!(
        bindend.iter().any(
            |x| matches!(x, Bindend::Nachweis { auslegungsfall, .. } if auslegungsfall == "schwer")
        ),
        "{bindend:?}"
    );

    // Vom Vorschlag aus gibt es nichts zu verbessern.
    let mut weiter = kran_anfrage(vec![]);
    for w in &v.frei {
        for e in &mut weiter.frage.groessen {
            if e.groesse == w.groesse {
                e.rolle = Rolle::Bekannt(format!("{:e}", w.nachher));
            }
        }
    }
    let w = b.bestes(&weiter).unwrap();
    let wv = w.ergebnis.vorschlag();
    assert!(
        (wv.ziel_nachher / v.ziel_nachher - 1.0).abs() < 1e-6,
        "{wv:?}"
    );
    assert!(wv.schritte <= 1, "{}", wv.schritte);
}

#[test]
fn abbruch_nach_zeit_mit_bestem_stand() {
    let a = bestand()
        .bestes_mit_frist(&kran_anfrage(vec![]), Duration::ZERO)
        .unwrap();
    let BestesErgebnis::Abgebrochen { vorschlag, .. } = &a.ergebnis else {
        panic!("{:?}", a.ergebnis);
    };
    assert_eq!(vorschlag.schritte, 0);
}

#[test]
fn getriebe_mit_zusatzgroesse_als_ziel() {
    let mut f = frage(
        "getriebe",
        &[
            ("T", "205.0593"),
            ("n", "25"),
            ("z1", "21"),
            ("z2", "60"),
            ("m", "0.003"),
            ("a", "0.125"),
            ("bw", "0.035"),
            ("alpha", "0.3490658503988659"),
            ("KA", "1.1"),
            ("ZE", "0.1898"),
            ("KHb", "1.7"),
            ("fK", "290.58"),
            ("sigHzul", "1200"),
            ("x_max", "1.5"),
        ],
        &["vol"],
        "AP2_Stufe1",
    );
    f.zusatzgroessen = vec!["vol [m^3]".into()];
    f.zusatz = vec!["Volumen: vol = a^2*bw".into()];
    f.nachweise = vec![BlockName::neu("Flanke Ritzel")];
    let a = bestand()
        .bestes(&BestesAnfrage {
            frage: f,
            ziel: GroesseName::neu("vol"),
            richtung: Zielrichtung::Kleinstes,
            optimiert: ["a", "bw"]
                .map(|g| Optimiert::ohne_bereich(GroesseName::neu(g)))
                .to_vec(),
            auslegungsfaelle: vec![],
        })
        .unwrap();
    let bindend = gefunden(&a);
    let v = a.ergebnis.vorschlag();
    // Der Arbeitspunkt verletzt die Flanke knapp; der Vorschlag ist zulässig, die Flanke
    // bindet mit Preis.
    assert!(v.zulaessig);
    assert!(
        matches!(bindend, [Bindend::Nachweis { preis, .. }] if preis.wert < 0.0),
        "{bindend:?}"
    );
    assert_eq!(
        a.verzeichnis
            .groesse(&GroesseName::neu("vol"))
            .map(|g| g.einheit.as_str()),
        Some("m^3")
    );
}

#[test]
fn kein_zulaessiger_entwurf() {
    let mut f = frage(
        "unerfuellbar",
        &[("x", "0.3"), ("y", "0.2")],
        &["s"],
        "Start",
    );
    f.nachweise = vec![BlockName::neu("Produkt")];
    let a = bestand()
        .bestes(&BestesAnfrage {
            frage: f,
            ziel: GroesseName::neu("s"),
            richtung: Zielrichtung::Kleinstes,
            optimiert: ["x", "y"]
                .map(|g| Optimiert::ohne_bereich(GroesseName::neu(g)))
                .to_vec(),
            auslegungsfaelle: vec![],
        })
        .unwrap();
    let BestesErgebnis::NichtErfuellbar {
        verletzt,
        vorschlag,
    } = &a.ergebnis
    else {
        panic!("{:?}", a.ergebnis);
    };
    assert_eq!(verletzt.len(), 1);
    assert!(!vorschlag.zulaessig);
    assert!(vorschlag.frei.iter().all(|w| w.am_rand.is_some()));
}

#[test]
fn tabellenmodell_und_messgeraet() {
    let b = bestand();
    let f = frage(
        "tabellen",
        &[
            ("T", "205.0593"),
            ("n", "25"),
            ("z1", "21"),
            ("z2", "60"),
            ("m", "0.003"),
            ("a", "0.125"),
            ("bw", "0.02"),
            ("alpha", "0.3490658503988659"),
            ("KA", "1.1"),
            ("KHb", "1.7"),
            ("K", "174"),
            ("ZE", "0.1898"),
        ],
        &["sigH1"],
        "AP2_Stufe1",
    );
    let a = b
        .bestes(&BestesAnfrage {
            frage: f,
            ziel: GroesseName::neu("sigH1"),
            richtung: Zielrichtung::Kleinstes,
            optimiert: vec![Optimiert::ohne_bereich(GroesseName::neu("bw"))],
            auslegungsfaelle: vec![],
        })
        .unwrap();
    gefunden(&a);

    let mut f = frage(
        "messgeraet",
        &[
            ("S", "50e3"),
            ("L", "0.2"),
            ("c", "0.01"),
            ("b", "0.076"),
            ("h", "0.0133"),
            ("E", "210e9"),
            ("rho", "7850"),
            ("sig_zul", "250e6"),
            ("b_min", "0.030"),
        ],
        &["eps"],
        "Bezug",
    );
    f.nachweise = ["Spannungsnachweis", "Mindestbreite"]
        .map(BlockName::neu)
        .to_vec();
    let a = b
        .bestes(&BestesAnfrage {
            frage: f,
            ziel: GroesseName::neu("eps"),
            richtung: Zielrichtung::Groesstes,
            optimiert: ["b", "h"]
                .map(|g| Optimiert::ohne_bereich(GroesseName::neu(g)))
                .to_vec(),
            auslegungsfaelle: vec![],
        })
        .unwrap();
    gefunden(&a);
    let v = a.ergebnis.vorschlag();
    assert!(v.ziel_nachher > v.ziel_vorher.unwrap());
}

#[test]
fn fehler_des_baus() {
    let b = bestand();
    let fehler = |a: BestesAnfrage| b.bestes(&a).unwrap_err();
    let kran = || kran_anfrage(vec![]);

    let mut a = kran();
    a.optimiert.clear();
    assert_eq!(fehler(a), BestesFehler::KeineFreieGroesse);

    let mut a = kran();
    a.ziel = GroesseName::neu("m_T");
    assert!(matches!(fehler(a), BestesFehler::ZielNichtGesucht { .. }));

    let mut a = kran();
    a.optimiert = vec![Optimiert::ohne_bereich(GroesseName::neu("Q"))];
    assert!(matches!(fehler(a), BestesFehler::FreieOhneBereich { .. }));

    let mut a = kran();
    a.optimiert = vec![Optimiert::ohne_bereich(GroesseName::neu("sig_y"))];
    assert!(
        matches!(
            fehler(a.clone()),
            BestesFehler::ZielOhneFreie { .. } | BestesFehler::FreieOhneBereich { .. }
        ),
        "{:?}",
        fehler(a)
    );

    let a = kran_anfrage(vec![Auslegungsfall {
        name: "falsch".into(),
        werte: vec![(GroesseName::neu("h"), "1".into())],
    }]);
    assert!(matches!(
        fehler(a),
        BestesFehler::AuslegungsfallBelegtFreie { .. }
    ));

    let a = kran_anfrage(vec![Auslegungsfall {
        name: "unlesbar".into(),
        werte: vec![(GroesseName::neu("Q"), "viel".into())],
    }]);
    assert!(matches!(
        fehler(a),
        BestesFehler::AuslegungsfallUnlesbar { .. }
    ));

    let a = kran_anfrage(vec![schwer(), schwer()]);
    assert!(matches!(
        fehler(a),
        BestesFehler::AuslegungsfallDoppelt { .. }
    ));

    let mut a = kran();
    a.frage.groessen.push(Eintrag {
        groesse: GroesseName::neu("gibt_es_nicht"),
        rolle: Rolle::Gesucht,
    });
    assert!(matches!(fehler(a), BestesFehler::Frage(_)));

    // Ohne Bereich in der Kopie aus modelle/: die Sätze an der Eingabe.
    let mut f = frage("getriebe_ohne", &GETRIEBE_WERTE, &["sigH1"], "AP2_Stufe1");
    f.nachweise = vec![];
    let a = BestesAnfrage {
        frage: f,
        ziel: GroesseName::neu("sigH1"),
        richtung: Zielrichtung::Kleinstes,
        optimiert: vec![Optimiert::ohne_bereich(GroesseName::neu("bw"))],
        auslegungsfaelle: vec![],
    };
    let e = fehler(a);
    assert!(matches!(e, BestesFehler::FreieOhneBereich { .. }), "{e:?}");
    assert!(e.to_string().contains("Suchbereich für bw angeben"), "{e}");

    // Diskret: n_R ist ganz.
    let f = frage(
        "kran_katalog",
        &[
            ("Q", "10000"),
            ("L", "22"),
            ("h", "1"),
            ("b", "0.5"),
            ("t_w", "0.005757585914120929"),
            ("t_f", "0.0058645107948606685"),
            ("R_zul", "80000"),
            ("n_R", "2"),
        ],
        &["K"],
        "Beispielkran",
    );
    let a = BestesAnfrage {
        frage: f,
        ziel: GroesseName::neu("K"),
        richtung: Zielrichtung::Kleinstes,
        optimiert: vec![Optimiert::ohne_bereich(GroesseName::neu("n_R"))],
        auslegungsfaelle: vec![],
    };
    let e = fehler(a);
    assert!(
        matches!(
            e,
            BestesFehler::FreieDiskret { .. } | BestesFehler::FreieOhneBereich { .. }
        ),
        "{e:?}"
    );
}

fn mit_bereich(g: &str, unten: f64, oben: f64) -> Optimiert {
    Optimiert {
        groesse: GroesseName::neu(g),
        suchbereich: Some(Bereich { unten, oben }),
    }
}

/// M15c: Suchbereich aus der Frage, Herkunft des Rands und die Fehler des Suchbereichs.
#[test]
fn suchbereich_der_frage() {
    let b = bestand();
    // Kran, h auf 1 bis 1.3 eingeengt: h endet am oberen Rand aus der Frage.
    let mut a = kran_anfrage(vec![]);
    a.optimiert = vec![
        mit_bereich("h", 1.0, 1.3),
        Optimiert::ohne_bereich(GroesseName::neu("b")),
    ];
    let antwort = b.bestes(&a).unwrap();
    let bindend = gefunden(&antwort);
    assert!(
        bindend.iter().any(|x| matches!(
            x,
            Bindend::Rand { groesse, rand: protokoll::Rand::Oben, herkunft: protokoll::Randherkunft::Frage, wert, .. }
                if groesse.als_str() == "h" && (*wert - 1.3).abs() < 1e-12
        )),
        "{bindend:?}"
    );
    let h = &antwort.ergebnis.vorschlag().frei[0];
    assert_eq!(
        h.am_rand,
        Some(protokoll::Suchrand {
            rand: protokoll::Rand::Oben,
            herkunft: protokoll::Randherkunft::Frage
        })
    );
    // Der Arbeitspunkt (h = 1.2) liegt außerhalb von 2 bis 5: kein „vorher“.
    a.optimiert = vec![mit_bereich("h", 2.0, 5.0)];
    let v = b.bestes(&a).unwrap().ergebnis.vorschlag().clone();
    assert_eq!(v.ziel_vorher, None);
    assert_eq!(v.frei[0].vorher, None);
    assert_eq!(v.start_ausserhalb, [GroesseName::neu("h")]);

    let fehler = |o: Optimiert| {
        let mut a = kran_anfrage(vec![]);
        a.optimiert = vec![o];
        b.bestes(&a).unwrap_err()
    };
    assert!(matches!(
        fehler(mit_bereich("h", 5.0, 6.0)),
        BestesFehler::SuchbereichAusserhalbModell {
            modell: protokoll::Grenzen { unten: Some(unten), oben: Some(oben) },
            ..
        } if (unten - 0.3).abs() < 1e-12 && (oben - 3.0).abs() < 1e-12
    ));
    assert!(matches!(
        fehler(mit_bereich("h", 1.3, 1.0)),
        BestesFehler::SuchbereichUngueltig { .. }
    ));
    assert!(matches!(
        fehler(mit_bereich("h", -1.0, 1.0)),
        BestesFehler::SuchbereichNichtPositiv { .. }
    ));
}
