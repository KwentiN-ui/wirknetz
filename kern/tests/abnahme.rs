//! Abnahme M2: drei Fragen an das Messgerät gegen die Python-Referenz
//! (`messgeraet_check.py`). Toleranz 0,01 auf Exponenten, 0,5 % auf Werte.
#![expect(
    clippy::unwrap_used,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use wirknetz_kern::{
    Belegung, Blockname, Frage, GroesseId, Loesung, Modell, Ort, Struktur, StrukturFehler,
    lies_modell,
};

const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn pruefe_wert(modell: &Modell, loesung: &Loesung<'_, '_>, name: &str, soll: f64) {
    let ist = loesung.wert(id(modell, name)).unwrap();
    let abweichung = (ist - soll).abs() / soll.abs();
    assert!(abweichung < 0.005, "{name}: {ist} statt {soll}");
}

fn pruefe_exponenten(
    modell: &Modell,
    loesung: &Loesung<'_, '_>,
    gesucht: &str,
    ueber: &[&str],
    soll: &[f64],
) {
    for (bekannt, soll) in ueber.iter().zip(soll) {
        let ist = loesung
            .exponent(id(modell, gesucht), id(modell, bekannt))
            .unwrap();
        assert!(
            (ist - soll).abs() < 0.01,
            "d ln {gesucht} / d ln {bekannt}: {ist:+.4} statt {soll:+.2}"
        );
    }
}

const BEKANNT_A: [&str; 7] = ["S", "L", "c", "b", "h", "E", "rho"];
const GESUCHT_A: [&str; 7] = ["P", "w", "d", "eps", "g", "N", "m"];

/// Startwerte der Unbekannten grob wie im Python-Skript.
fn startwerte(modell: &Modell, belegung: &mut Belegung) {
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
}

fn frage_a(modell: &Modell) -> Belegung {
    let struktur = Struktur::neu(modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(modell, &BEKANNT_A, &GESUCHT_A).unwrap())
        .unwrap();
    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    startwerte(modell, &mut belegung);
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    loesung.belegung()
}

#[test]
fn frage_a_nachrechnung() {
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &BEKANNT_A, &GESUCHT_A).unwrap())
        .unwrap();
    assert_eq!(frage.anzahl_bloecke(), 11);
    // Der Ring Seildreieck, Querkraft, Durchbiegung, Auslenkung wird gemeinsam gelöst.
    let groesster = frage
        .teile()
        .iter()
        .map(wirknetz_kern::Teil::len)
        .max()
        .unwrap();
    assert_eq!(groesster, 4);

    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    startwerte(&modell, &mut belegung);
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();

    for (name, soll) in [
        ("P", 9454.0),
        ("w", 5.036e-4),
        ("d", 9.496e-3),
        ("eps", 1.005e-3),
        ("g", 0.05327),
        ("N", 0.05057),
        ("m", 1.587),
    ] {
        pruefe_wert(&modell, &loesung, name, soll);
    }
    let ueber = ["S", "L", "c", "b", "h", "E"];
    pruefe_exponenten(
        &modell,
        &loesung,
        "eps",
        &ueber,
        &[0.95, -0.09, 0.99, -0.95, -1.85, -0.95],
    );
    pruefe_exponenten(
        &modell,
        &loesung,
        "N",
        &ueber,
        &[0.95, 1.90, 0.00, -0.95, -2.85, -0.95],
    );
    // rho liegt außerhalb des Ausschnitts von eps.
    assert_eq!(
        loesung.exponent(id(&modell, "eps"), id(&modell, "rho")),
        Some(0.0)
    );
    // Masse: m = rho b h L, Exponenten genau 1.
    pruefe_exponenten(&modell, &loesung, "m", &["rho", "b", "h", "L"], &[1.0; 4]);
}

#[test]
fn frage_b_auslegung() {
    let modell = lies_modell(MESSGERAET).unwrap();
    let start = frage_a(&modell);
    let struktur = Struktur::neu(&modell);
    let bekannt = ["S", "L", "c", "E", "rho", "eps", "N"];
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &bekannt, &["b", "h", "m", "P"]).unwrap())
        .unwrap();
    let mut belegung = start;
    belegung.setze(id(&modell, "eps"), 1e-3);
    belegung.setze(id(&modell, "N"), 0.05);
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();

    for (name, soll) in [("b", 0.0754), ("h", 0.0134), ("m", 1.58), ("P", 9.5e3)] {
        pruefe_wert(&modell, &loesung, name, soll);
    }
    let ueber = ["S", "L", "c", "E", "eps", "N"];
    pruefe_exponenten(
        &modell,
        &loesung,
        "b",
        &ueber,
        &[1.00, -3.97, 2.97, -1.00, -3.00, 1.95],
    );
    pruefe_exponenten(
        &modell,
        &loesung,
        "h",
        &ueber,
        &[0.00, 1.99, -0.99, 0.00, 1.00, -1.00],
    );
}

#[test]
fn frage_c_betrieb() {
    let modell = lies_modell(MESSGERAET).unwrap();
    let a = frage_a(&modell);
    let struktur = Struktur::neu(&modell);
    let bekannt = ["eps", "L", "c", "b", "h", "E", "rho"];
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &bekannt, &["S"]).unwrap())
        .unwrap();
    // Startwert für S bewusst daneben, damit das Wiederfinden etwas beweist.
    let mut belegung = a;
    belegung.setze(id(&modell, "S"), 30e3);
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();

    pruefe_wert(&modell, &loesung, "S", 50e3);
    let s = loesung.wert(id(&modell, "S")).unwrap();
    assert!((s - 50e3).abs() < 1e-6 * 50e3, "S = {s}");
    pruefe_exponenten(
        &modell,
        &loesung,
        "S",
        &["eps", "L", "c", "b", "h", "E"],
        &[1.05, 0.10, -1.04, 1.00, 1.95, 1.00],
    );
}

#[test]
fn verstaendliche_strukturfehler() {
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    let pruefe = |bekannt: &[&str], gesucht: &[&str]| {
        struktur.pruefe(&Frage::aus_namen(&modell, bekannt, gesucht).unwrap())
    };

    // Ohne h (und ohne rho) bleibt eps offen.
    let fehler = pruefe(&["S", "L", "c", "b", "E"], &["eps"]).unwrap_err();
    let StrukturFehler::Unbestimmt { gesucht, frei, .. } = &fehler else {
        panic!("Unbestimmt erwartet, nicht {fehler}");
    };
    assert_eq!(gesucht, &vec!["eps".to_owned()], "{fehler}");
    // In der Komponente fehlen h und rho (rho hängt über die Masse mit h zusammen).
    assert_eq!(frei.len(), 2, "{fehler}");

    // P zusätzlich bekannt: d aus der Auslenkung, alpha aus dem Seildreieck,
    // dann legt die Querkraft P = 2 S sin(alpha) das bekannte P ein zweites Mal fest.
    let fehler = pruefe(&["S", "L", "c", "b", "h", "E", "P"], &["d", "w"]).unwrap_err();
    assert_eq!(
        fehler,
        StrukturFehler::Ueberzaehlig {
            bloecke: vec![Blockname::Modell("Querkraft".into())]
        }
    );
    // Nur eps gesucht: der Ring wird nicht gebraucht und nicht angefasst.
    assert!(pruefe(&["S", "L", "c", "b", "h", "E", "P"], &["eps"]).is_ok());
    assert!(
        matches!(&fehler, StrukturFehler::Ueberzaehlig { bloecke } if !bloecke.is_empty()),
        "{fehler}"
    );
    assert!(fehler.to_string().starts_with("überzählig"));

    assert_eq!(
        pruefe(&["S"], &["S"]).unwrap_err(),
        StrukturFehler::GesuchtIstBekannt { name: "S".into() }
    );
    assert_eq!(
        pruefe(&["S"], &[]).unwrap_err(),
        StrukturFehler::NichtsGesucht
    );
    assert!(matches!(
        Frage::aus_namen(&modell, &["q"], &["S"]),
        Err(StrukturFehler::UnbekannterName { .. })
    ));
}

#[test]
fn ort_lehnt_fehlende_und_nicht_positive_werte_ab() {
    use wirknetz_kern::{RechenFehler, Start};
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &BEKANNT_A, &["m"]).unwrap())
        .unwrap();
    assert_eq!(frage.anzahl_bloecke(), 1);
    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    // Ohne Startwert für die Unbekannte m (`0..`): Start bei 1 aus dem Bereich.
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    pruefe_wert(&modell, &loesung, "m", 1.587);
    assert_eq!(loesung.starts(), &[Start::Bereichsmitte]);
    belegung.setze(id(&modell, "m"), -1.0);
    assert!(matches!(
        Ort::neu(&frage, &belegung),
        Err(RechenFehler::NichtPositiv { .. })
    ));
    // Eine bekannte Größe ohne Wert.
    let rho = id(&modell, "rho");
    let mut ohne_rho = Belegung::neu();
    for (g, w) in belegung.iter().filter(|(g, _)| *g != rho) {
        ohne_rho.setze(g, w);
    }
    ohne_rho.setze(id(&modell, "m"), 1.0);
    assert!(matches!(
        Ort::neu(&frage, &ohne_rho),
        Err(RechenFehler::FehlenderWert { name }) if name == "rho"
    ));
}

#[test]
fn frage_a_mit_startwerten_eins() {
    // Alle Unbekannten starten bei 1 statt bei groben Schätzwerten.
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &BEKANNT_A, &GESUCHT_A).unwrap())
        .unwrap();
    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    for g in frage.unbekannte() {
        belegung.setze(g, 1.0);
    }
    let ergebnis = Ort::neu(&frage, &belegung).unwrap().loese();
    match ergebnis {
        Ok(loesung) => {
            println!(
                "Frage A mit Startwerten 1: {} Newton-Schritte",
                loesung.schritte()
            );
            for (name, soll) in [("P", 9454.0), ("eps", 1.005e-3), ("N", 0.05057)] {
                pruefe_wert(&modell, &loesung, name, soll);
            }
        }
        Err(fehler) => panic!("Frage A mit Startwerten 1: {fehler}"),
    }
}
