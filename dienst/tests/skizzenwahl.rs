//! Feste Wahlen schneiden Fälle aus der Frage: Mit gewählter Form braucht die Frage nur die
//! Maße der Skizze dieser Form. Die Wahlwirkung prüft für jede andere Zeile neu.
#![expect(
    clippy::panic,
    clippy::many_single_char_names,
    reason = "Tests dürfen bei verletzter Annahme abbrechen; kurze Namen wie in der Mechanik"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Antwort, AuswahlName, Eintrag, Frage, FrageFehler, GroesseName, ModellName, Nachbarwahl, Rolle,
    Wahl, WirkungAnfrage, Wirkungsquelle, ZeilenName,
};

const FORMEN: &str = include_str!("../../modelle/kragarm_formen.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen([(ModellName::neu("formen"), Quelle::Text(FORMEN.into()))])
}

fn frage(bekannt: &[(&str, &str)], form: Option<&str>) -> Frage {
    let mut groessen: Vec<Eintrag> = [("F", "1000"), ("L", "1.5"), ("E", "210e9")]
        .iter()
        .chain(bekannt)
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).into()),
        })
        .collect();
    groessen.extend(["f", "A", "I"].map(|g| Eintrag {
        groesse: GroesseName::neu(g),
        rolle: Rolle::Gesucht,
    }));
    Frage {
        modell: ModellName::neu("formen"),
        groessen,
        nachweise: vec![],
        start: None,
        zusatz: vec![],
        wahlen: form
            .map(|z| Wahl {
                auswahl: AuswahlName::neu("Form"),
                zeile: ZeilenName::neu(z),
            })
            .into_iter()
            .collect(),
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn wert(a: &Antwort, name: &str) -> f64 {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == name)
        .unwrap_or_else(|| panic!("{name} fehlt"))
        .wert
}

fn relativ(ist: f64, soll: f64) -> f64 {
    (ist / soll - 1.0).abs()
}

#[test]
fn feste_form_braucht_nur_ihre_masse() {
    let b = bestand();
    let rohr = [("b", "80"), ("h", "50"), ("t", "4")];
    let a = b.frage(&frage(&rohr, Some("Rohr"))).unwrap();
    assert!(relativ(wert(&a, "A"), 976.0) < 1e-12);
    let i = (80.0 * 50.0_f64.powi(3) - 72.0 * 42.0_f64.powi(3)) / 12.0;
    assert!(relativ(wert(&a, "I"), i) < 1e-12);

    let a = b.frage(&frage(&[("d", "40")], Some("Kreis"))).unwrap();
    let pi = std::f64::consts::PI;
    assert!(relativ(wert(&a, "A"), pi * 400.0) < 1e-12);
    assert!(relativ(wert(&a, "I"), pi * 40.0_f64.powi(4) / 64.0) < 1e-12);

    // Ohne Wahl kann jeder Fall gelten: Dann fehlt der Durchmesser des Kreises, und die
    // Abhilfe ist, eine Zeile von Form zu wählen.
    let f = b.frage(&frage(&rohr, None)).unwrap_err();
    let FrageFehler::Struktur { fehlt, .. } = &f else {
        panic!("{f:?}");
    };
    let f_fehlt = fehlt.iter().find(|x| x.gesucht.als_str() == "f");
    assert!(
        f_fehlt.is_some_and(|x| x.zeile_waehlen.iter().any(|a| a.als_str() == "Form")
            && x.vorschlaege
                .iter()
                .flatten()
                .any(|g| g.name.als_str() == "d")),
        "{f:?}"
    );
}

#[test]
fn andere_zeile_wird_neu_geprueft() {
    let b = bestand();
    let rohr = [("b", "80"), ("h", "50"), ("t", "4")];
    let w = b
        .wirkung(&WirkungAnfrage {
            frage: frage(&rohr, Some("Rohr")),
            ueber: Wirkungsquelle::Auswahl(AuswahlName::neu("Form")),
        })
        .unwrap();
    let zeile = |name: &str| {
        &w.zeilen
            .iter()
            .find(|z| z.wahl == Nachbarwahl::Zeile(ZeilenName::neu(name)))
            .unwrap()
            .ergebnis
    };
    // Das Rechteck hat mit b und h alle Maße: dieselbe Zahl wie die direkte Frage.
    let direkt = b.frage(&frage(&rohr, Some("Rechteck"))).unwrap();
    let rechteck = zeile("Rechteck").as_ref().unwrap();
    let a = rechteck
        .werte
        .iter()
        .find(|(g, _)| g.als_str() == "A")
        .unwrap()
        .1;
    assert!(relativ(a, wert(&direkt, "A")) < 1e-12);
    assert!(relativ(a, 4000.0) < 1e-12);
    // Dem Kreis fehlt sein Durchmesser.
    match zeile("Kreis") {
        Err(FrageFehler::Struktur { text, .. }) => assert!(text.contains("Kreis"), "{text}"),
        andere => panic!("{andere:?}"),
    }
}

/// Die Zellen der Tabelle Form sind Formeln über die Skizzen. Der Einfluss des
/// Durchmessers auf die Durchbiegung geht durch die Zelle `inertia_x(Kreis)` und stimmt
/// mit einer zentralen Differenz überein.
#[test]
fn einfluss_durch_die_formelzelle() {
    let b = bestand();
    let f_bei = |d: f64| {
        let a = b
            .frage(&frage(&[("d", &d.to_string())], Some("Kreis")))
            .unwrap_or_else(|e| panic!("{e:?}"));
        wert(&a, "f")
    };
    let a = b.frage(&frage(&[("d", "40")], Some("Kreis"))).unwrap();
    let f = a
        .mit_zahl()
        .find(|e| e.gesucht.als_str() == "f")
        .unwrap_or_else(|| panic!("f fehlt"));
    let w = f
        .wirkungen
        .eintraege()
        .iter()
        .find(|w| w.bekannt.als_str() == "d")
        .unwrap_or_else(|| panic!("keine Wirkung von d"));
    let h = 1e-4;
    let (oben, unten) = (f_bei(40.0 * (1.0 + h)), f_bei(40.0 * (1.0 - h)));
    // d ln f / d ln d, zentral.
    let exponent = (oben.ln() - unten.ln()) / ((1.0 + h).ln() - (1.0 - h).ln());
    let soll = match w.einfluss.form {
        protokoll::Wirkform::Exponent => exponent,
        protokoll::Wirkform::EinheitenJeRelativ => exponent * f.wert,
        andere => panic!("{andere:?}"),
    };
    assert!(
        relativ(w.einfluss.wert, soll) < 1e-6,
        "{} {soll}",
        w.einfluss.wert
    );
    // Durchbiegung ~ 1/d^4.
    assert!((exponent + 4.0).abs() < 1e-6, "{exponent}");
}

/// Eine Zahl in einer Spalte mit Formeln gilt in der Einheit des Kopfs.
#[test]
fn zahl_neben_formeln_gilt_in_der_kopfeinheit() {
    let text = "quantity b [mm] 0..\n\
                \n\
                variants Form: A [cm^2] 0..\n\
                \x20   Quadrat: b^2\n\
                \x20   Fest: 5\n\
";
    let b = Bestand::aus_quellen([(ModellName::neu("t"), Quelle::Text(text.into()))]);
    let frage = |zeile: &str, bekannt: Vec<Eintrag>| Frage {
        modell: ModellName::neu("t"),
        groessen: bekannt
            .into_iter()
            .chain([Eintrag {
                groesse: GroesseName::neu("A"),
                rolle: Rolle::Gesucht,
            }])
            .collect(),
        nachweise: vec![],
        start: None,
        zusatz: vec![],
        wahlen: vec![Wahl {
            auswahl: AuswahlName::neu("Form"),
            zeile: ZeilenName::neu(zeile),
        }],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let a = b.frage(&frage("Fest", vec![])).unwrap();
    assert!(relativ(wert(&a, "A"), 5.0) < 1e-12, "{}", wert(&a, "A"));
    let bekannt = vec![Eintrag {
        groesse: GroesseName::neu("b"),
        rolle: Rolle::Bekannt("30".into()),
    }];
    let a = b.frage(&frage("Quadrat", bekannt)).unwrap();
    assert!(relativ(wert(&a, "A"), 9.0) < 1e-12, "{}", wert(&a, "A"));
}
