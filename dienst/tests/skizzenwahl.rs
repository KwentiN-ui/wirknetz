//! Feste Wahlen schneiden Fälle aus der Frage: Mit gewählter Form braucht die Frage nur die
//! Maße der Skizze dieser Form. Die Wahlwirkung prüft für jede andere Zeile neu.
#![expect(
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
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
        zusatzgroessen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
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

    // Ohne Wahl kann jeder Fall gelten: Dann fehlt der Durchmesser des Kreises.
    let f = b.frage(&frage(&rohr, None)).unwrap_err();
    assert!(
        matches!(&f, FrageFehler::Struktur { text, .. } if text.contains("Kreis")),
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
