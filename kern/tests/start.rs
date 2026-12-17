//! Abnahme M3b: Start ohne Angabe, bindende Bereiche und weitere Anläufe.
//!
//! Die Zufallsstarts laufen in Release mit 2000 Starts je Fall (wie im Auftrag), in Debug
//! mit 200, damit die CI schnell bleibt. Die Quoten gelten anteilig.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use wirknetz_kern::{
    Belegung, Blockname, Frage, GepruefteFrage, GroesseId, Modell, Ort, RechenFehler, Start,
    Struktur, lies_modell,
};

const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");

const BEKANNT_A: [&str; 7] = ["S", "L", "c", "b", "h", "E", "rho"];
const GESUCHT_A: [&str; 7] = ["P", "w", "d", "eps", "g", "N", "m"];
const BEKANNT_B: [&str; 7] = ["S", "L", "c", "E", "rho", "eps", "N"];
const GESUCHT_B: [&str; 4] = ["b", "h", "m", "P"];

const STARTS: usize = if cfg!(debug_assertions) { 200 } else { 2000 };

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn frage<'m>(struktur: &Struktur<'m>, bekannt: &[&str], gesucht: &[&str]) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    struktur
        .pruefe(&Frage::aus_namen(modell, bekannt, gesucht).unwrap())
        .unwrap()
}

/// Nur die bekannten Werte aus dem Punkt "Bezug", dazu `weitere`.
fn bekannte_werte(modell: &Modell, weitere: &[(&str, f64)]) -> Belegung {
    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    for (name, wert) in weitere {
        belegung.setze(id(modell, name), *wert);
    }
    belegung
}

/// Lösung ohne Startwerte für Unbekannte, als Belegung.
fn ohne_startwerte(frage: &GepruefteFrage<'_>, bekannt: &Belegung) -> Belegung {
    let mut belegung = Belegung::neu();
    for &g in frage.bekannt_im_ausschnitt() {
        belegung.setze(g, bekannt.wert(g).unwrap());
    }
    match Ort::neu(frage, &belegung).unwrap().loese() {
        Ok(l) => l.belegung(),
        Err(f) => panic!("{f}"),
    }
}

/// Kleiner fester Zufallsgenerator (xorshift64*), gleichverteilt in [0, 1).
struct Zufall(u64);

impl Zufall {
    fn gleich(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11;
        // 53 Bit passen genau in die Mantisse.
        #[expect(clippy::cast_precision_loss, reason = "53 Bit, verlustfrei")]
        let x = x as f64;
        x / 2_f64.powi(53)
    }
}

#[derive(Debug, Default)]
struct Quote {
    richtig: usize,
    andere: usize,
    fehler: usize,
}

/// Startet jede Unbekannte log-gleichverteilt innerhalb `dekaden` um die Lösung (auf den
/// Bereich begrenzt) und zählt, wie oft die Lösung wiedergefunden wird.
fn zufallsstarts(
    modell: &Modell,
    frage: &GepruefteFrage<'_>,
    loesung: &Belegung,
    dekaden: f64,
    keim: u64,
) -> Quote {
    let mut zufall = Zufall(keim);
    let mut quote = Quote::default();
    let unbekannte: Vec<GroesseId> = frage.unbekannte().collect();
    for _ in 0..STARTS {
        let mut belegung = Belegung::neu();
        for &g in frage.bekannt_im_ausschnitt() {
            belegung.setze(g, loesung.wert(g).unwrap());
        }
        for &g in &unbekannte {
            let wahr = loesung.wert(g).unwrap();
            let mut x = wahr * 10_f64.powf(dekaden * (2.0 * zufall.gleich() - 1.0));
            if let Some(b) = modell.groesse(g).unwrap().bereich() {
                x = b.begrenze(x);
            }
            belegung.setze(g, x);
        }
        match Ort::neu(frage, &belegung).unwrap().loese() {
            Ok(l) => {
                let gleich = unbekannte.iter().all(|&g| {
                    let (ist, soll) = (l.wert(g).unwrap(), loesung.wert(g).unwrap());
                    (ist - soll).abs() <= 1e-6 * soll.abs()
                });
                if gleich {
                    quote.richtig += 1;
                } else {
                    quote.andere += 1;
                }
            }
            Err(_) => quote.fehler += 1,
        }
    }
    quote
}

/// Mindestens `anteil` richtig und keine andere Lösung.
fn pruefe_quote(was: &str, quote: &Quote, anteil: f64) {
    println!("{was}: {quote:?} von {STARTS}");
    #[expect(clippy::cast_precision_loss, reason = "kleine Zählwerte")]
    let richtig = quote.richtig as f64 / STARTS as f64;
    assert!(richtig >= anteil, "{was}: {quote:?} von {STARTS}");
    assert_eq!(quote.andere, 0, "{was}: {quote:?}");
}

fn nahe(ist: f64, soll: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= 1e-9 * soll.abs(),
        "{was}: {ist} statt {soll}"
    );
}

#[test]
fn fragen_a_b_c_ohne_startwerte() {
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    // Frage A: dieselben Werte wie ab den groben Startwerten der Abnahme M2.
    let fa = frage(&struktur, &BEKANNT_A, &GESUCHT_A);
    let a = ohne_startwerte(&fa, &bekannte_werte(&modell, &[]));
    for (name, soll) in [
        ("P", 9454.0),
        ("w", 5.036e-4),
        ("d", 9.496e-3),
        ("eps", 1.005e-3),
        ("g", 0.05327),
        ("N", 0.05057),
        ("m", 1.587),
    ] {
        let ist = a.wert(id(&modell, name)).unwrap();
        assert!(
            (ist - soll).abs() < 0.005 * soll,
            "{name}: {ist} statt {soll}"
        );
    }
    // Frage B.
    let fb = frage(&struktur, &BEKANNT_B, &GESUCHT_B);
    let b = ohne_startwerte(&fb, &bekannte_werte(&modell, &[("eps", 1e-3), ("N", 0.05)]));
    for (name, soll) in [("b", 0.0754), ("h", 0.0134), ("m", 1.58), ("P", 9.5e3)] {
        let ist = b.wert(id(&modell, name)).unwrap();
        assert!(
            (ist - soll).abs() < 0.005 * soll,
            "{name}: {ist} statt {soll}"
        );
    }
    // Frage C: eps aus Frage A, S wird wiedergefunden.
    let fc = frage(&struktur, &["eps", "L", "c", "b", "h", "E", "rho"], &["S"]);
    let eps = a.wert(id(&modell, "eps")).unwrap();
    let c = ohne_startwerte(&fc, &bekannte_werte(&modell, &[("eps", eps)]));
    nahe(c.wert(id(&modell, "S")).unwrap(), 50e3, "S");
}

#[test]
fn messgeraet_zufallsstarts() {
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    let fa = frage(&struktur, &BEKANNT_A, &GESUCHT_A);
    let a = ohne_startwerte(&fa, &bekannte_werte(&modell, &[]));
    let fb = frage(&struktur, &BEKANNT_B, &GESUCHT_B);
    let b = ohne_startwerte(&fb, &bekannte_werte(&modell, &[("eps", 1e-3), ("N", 0.05)]));
    for (name, f, l) in [("Frage A", &fa, &a), ("Frage B", &fb, &b)] {
        let drei = zufallsstarts(&modell, f, l, 3.0, 0x5EED_0003);
        pruefe_quote(&format!("{name}, drei Dekaden"), &drei, 0.995);
        let sechs = zufallsstarts(&modell, f, l, 6.0, 0x5EED_0006);
        pruefe_quote(&format!("{name}, sechs Dekaden"), &sechs, 0.95);
    }
}

#[test]
fn exp_ring_zufallsstarts() {
    // exp(x) + x*y = k, y = x^3 + sqrt(x), k so, dass x = 2.
    let k = 2_f64.exp() + 2.0 * (8.0 + 2_f64.sqrt());
    let modell = lies_modell(
        "quantity x [1] 0..\nquantity y [1] 0..\nquantity k [1] 0..\n\
         block R1: exp(x) + x*y = k\nblock R2: y = x^3 + sqrt(x)\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["k"], &["x"]);
    let mut bekannt = Belegung::neu();
    bekannt.setze(id(&modell, "k"), k);
    let l = ohne_startwerte(&f, &bekannt);
    nahe(l.wert(id(&modell, "x")).unwrap(), 2.0, "x");
    let quote = zufallsstarts(&modell, &f, &l, 3.0, 0x05EE_DE4B);
    pruefe_quote("exp-Ring, drei Dekaden", &quote, 0.975);
}

#[test]
fn bereiche_binden() {
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    // Bekannte Größe außerhalb ihres Bereichs: N = 2 bei Bereich bis 1.
    let fb = frage(&struktur, &BEKANNT_B, &GESUCHT_B);
    let belegung = bekannte_werte(&modell, &[("eps", 1e-3), ("N", 2.0)]);
    let fehler = Ort::neu(&fb, &belegung).unwrap_err();
    assert!(
        matches!(&fehler, RechenFehler::AusserhalbBereich { name, .. } if name == "N"),
        "{fehler}"
    );
    assert!(fehler.to_string().contains("0.0001..1"), "{fehler}");

    // Ohne Startwerte: Teile mit Bereich starten in der Mitte (`0..` bei 1).
    let fa = frage(&struktur, &BEKANNT_A, &GESUCHT_A);
    let loesung = Ort::neu(&fa, &bekannte_werte(&modell, &[]))
        .unwrap()
        .loese()
        .unwrap();
    assert!(loesung.starts().iter().all(|s| *s == Start::Bereichsmitte));

    // Kein Winkel im Bereich 1.0..1.5 passt: Fehler mit den Blöcken des Rings.
    let text = MESSGERAET.replace("0.001..1.5", "1.0..1.5");
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let fa = frage(&struktur, &BEKANNT_A, &GESUCHT_A);
    let fehler = Ort::neu(&fa, &bekannte_werte(&modell, &[]))
        .unwrap()
        .loese()
        .unwrap_err();
    let RechenFehler::KeineLoesung {
        bloecke,
        anlaeufe,
        ohne_bereich,
        ..
    } = &fehler
    else {
        panic!("KeineLoesung erwartet, nicht {fehler}");
    };
    assert_eq!(*anlaeufe, wirknetz_kern::HOECHSTE_ANLAEUFE);
    assert!(
        bloecke
            .iter()
            .any(|b| *b == Blockname::Modell("Seildreieck".into())),
        "{bloecke:?}"
    );
    // P hat im Ring keinen Bereich; der Fehler nennt es.
    assert_eq!(ohne_bereich, &vec!["P".to_owned()]);
}

#[test]
fn ring_ohne_bereich_weit_von_eins() {
    // x*y = k, x = y^3*1e-9 + y mit k = 1e24: Lösung y um 1.8e8, x um 5.6e15.
    let text = "quantity x [1] 0..\nquantity y [1] 0..\nquantity k [1] 0..\n\
                block P: x*y = k\nblock Q: x = y^3*1e-9 + y\n";
    let modell = lies_modell(text).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["k"], &["x"]);
    let mut bekannt = Belegung::neu();
    bekannt.setze(id(&modell, "k"), 1e24);
    let loesung = Ort::neu(&f, &bekannt).unwrap().loese().unwrap();
    let (x, y) = (
        loesung.wert(id(&modell, "x")).unwrap(),
        loesung.wert(id(&modell, "y")).unwrap(),
    );
    nahe(x * y, 1e24, "x*y");
    nahe(y.powi(3) * 1e-9 + y, x, "x");
    println!("x = {x:e}, y = {y:e}, Start {:?}", loesung.starts());

    // Ohne Lösung: Der Fehler nennt die Unbekannten ohne Bereich.
    let modell =
        lies_modell("quantity x [1] 0..\nquantity k [1] 0..\nblock A: x + 1/x = k\n").unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["k"], &["x"]);
    let mut bekannt = Belegung::neu();
    bekannt.setze(id(&modell, "k"), 1.0);
    let fehler = Ort::neu(&f, &bekannt).unwrap().loese().unwrap_err();
    let RechenFehler::KeineLoesung { ohne_bereich, .. } = &fehler else {
        panic!("KeineLoesung erwartet, nicht {fehler}");
    };
    assert_eq!(ohne_bereich, &vec!["x".to_owned()]);
    assert!(
        fehler.to_string().contains("Bereich oder ein Startwert"),
        "{fehler}"
    );
}

#[test]
fn weiterer_anlauf_wird_genannt() {
    // Ein Start, von dem Newton nicht wegkommt, braucht einen weiteren Anlauf.
    let modell = lies_modell(MESSGERAET).unwrap();
    let struktur = Struktur::neu(&modell);
    let fa = frage(&struktur, &BEKANNT_A, &GESUCHT_A);
    let a = ohne_startwerte(&fa, &bekannte_werte(&modell, &[]));
    let mut zufall = Zufall(0x5EED_0006);
    let unbekannte: Vec<GroesseId> = fa.unbekannte().collect();
    for _ in 0..STARTS {
        let mut belegung = bekannte_werte(&modell, &[]);
        for &g in &unbekannte {
            let mut x = a.wert(g).unwrap() * 10_f64.powf(6.0 * (2.0 * zufall.gleich() - 1.0));
            if let Some(b) = modell.groesse(g).unwrap().bereich() {
                x = b.begrenze(x);
            }
            belegung.setze(g, x);
        }
        if let Ok(l) = Ort::neu(&fa, &belegung).unwrap().loese()
            && l.anlaeufe() > 0
        {
            assert!(
                l.starts()
                    .iter()
                    .any(|s| matches!(s, Start::Anlauf(_) | Start::OhneStartwerte)),
                "{:?}",
                l.starts()
            );
            return;
        }
    }
    panic!("kein Start mit weiterem Anlauf gefunden");
}
