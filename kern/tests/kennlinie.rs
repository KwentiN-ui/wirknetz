//! Abnahme M12 Teil 2: Kennlinien aus Stützpunkten.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::{
    Antwort, Belegung, Blockkennung, Blockname, Ende, Frage, GepruefteFrage, GroesseId,
    Gueltigkeit, LeseUrsache, Loesung, Modell, Ort, RechenFehler, Rechengang, Schritt, Segmentwahl,
    Struktur, Verlaufsfrage, ZusatzFehler, Zusatzblock, Zusatzinhalt, lies_modell, verlauf,
};

const FEDER: &str = "quantity s [m] -0.01..0.05\nquantity F [N] -100..400\n\
curve Feder: F over s\n  0:    0\n  0.01: 120\n  0.02: 300\n";

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn feder(modell: &Modell) -> Blockkennung {
    Blockkennung::Modell(modell.block_id("Feder").unwrap())
}

fn frage<'m>(struktur: &Struktur<'m>, bekannt: &str, gesucht: &str) -> GepruefteFrage<'m> {
    struktur
        .pruefe(&Frage::aus_namen(struktur.modell(), &[bekannt], &[gesucht]).unwrap())
        .unwrap()
}

fn loese<'f, 'm>(
    frage: &'f GepruefteFrage<'m>,
    groesse: GroesseId,
    wert: f64,
) -> Result<Loesung<'f, 'm>, RechenFehler> {
    let mut b = Belegung::neu();
    b.setze(groesse, wert);
    Ort::neu(frage, &b)?.loese()
}

fn nahe(ist: f64, soll: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= 1e-9 * soll.abs().max(1.0),
        "{was}: {ist} statt {soll}"
    );
}

#[test]
fn abnahme_15_kennlinie_in_beide_richtungen() {
    let modell = lies_modell(FEDER).unwrap();
    let struktur = Struktur::neu(&modell);
    let (s, f) = (id(&modell, "s"), id(&modell, "F"));

    // F aus s, im Segment 0.01 bis 0.02.
    let vorwaerts = frage(&struktur, "s", "F");
    let l = loese(&vorwaerts, s, 0.015).unwrap();
    nahe(l.wert(f).unwrap(), 210.0, "F(0.015)");
    assert_eq!(l.segment(feder(&modell)), Some(1));
    let antwort = Antwort::aus(&l).unwrap();
    let stand = antwort.segmentstand(feder(&modell)).unwrap();
    assert_eq!(stand.segment(), 1);
    assert_eq!((stand.von(), stand.bis()), ((0.01, 120.0), (0.02, 300.0)));
    assert!(antwort.faelle().is_empty(), "ein Segment ist kein Fall");
    // Rechengang: Formel des Segments, gültig im Segment.
    let gang = Rechengang::aus(&l);
    let [Schritt::Formel { gueltigkeit, .. }] = gang.schritte() else {
        panic!("{:?}", gang.schritte());
    };
    assert_eq!(
        gueltigkeit,
        &Gueltigkeit::ImFall {
            faelle: Vec::new(),
            segmente: vec![Segmentwahl {
                block: feder(&modell),
                segment: 1,
            }],
            ast_des_orts: false,
        }
    );
    let text = gang.text(&vorwaerts);
    assert!(
        text.contains("im Segment 0.01 bis 0.02 von Feder"),
        "{text}"
    );

    // s aus F, im Segment 0 bis 0.01.
    let rueckwaerts = frage(&struktur, "F", "s");
    let l = loese(&rueckwaerts, f, 60.0).unwrap();
    nahe(l.wert(s).unwrap(), 0.005, "s(F = 60)");
    assert_eq!(l.segment(feder(&modell)), Some(0));
    // Rückwärts außerhalb der Stützwerte: dieselbe klare Meldung mit dem Wertebereich.
    let fehler = loese(&rueckwaerts, f, 350.0).unwrap_err();
    let RechenFehler::AusserhalbKennlinie {
        groesse, von, bis, ..
    } = &fehler
    else {
        panic!("{fehler}");
    };
    assert_eq!((groesse.as_str(), *von, *bis), ("F", 0.0, 300.0));

    // Außerhalb der Stellen kein Wert; die Meldung nennt Kennlinie und Bereich.
    let fehler = loese(&vorwaerts, s, 0.03).unwrap_err();
    let RechenFehler::AusserhalbKennlinie {
        block,
        groesse,
        wert,
        von,
        bis,
    } = &fehler
    else {
        panic!("{fehler}");
    };
    assert_eq!(block, &Blockname::Modell("Feder".into()));
    assert_eq!(
        (groesse.as_str(), *wert, *von, *bis),
        ("s", 0.03, 0.0, 0.02)
    );
    let text = fehler.to_string();
    assert!(text.contains("Feder") && text.contains("0.02"), "{text}");

    // Verlauf von F über s: Ende an beiden Rändern der Kennlinie, Knick ohne Fallwechsel.
    let mut b = Belegung::neu();
    b.setze(s, 0.015);
    let v = verlauf(&vorwaerts, &b, &Verlaufsfrage::neu(s).mit_punkten(61)).unwrap();
    assert!(v.fallwechsel().is_empty());
    for (ende, rand) in [(v.ende_unten(), 0.0), (v.ende_oben(), 0.02)] {
        let Ende::NichtLoesbar {
            erreicht, fehler, ..
        } = ende
        else {
            panic!("{ende:?}");
        };
        assert!(
            matches!(fehler, RechenFehler::AusserhalbKennlinie { .. }),
            "{fehler}"
        );
        let erreicht = erreicht.wert().unwrap();
        assert!((erreicht - rand).abs() < 1e-5, "{erreicht} statt {rand}");
    }
    for p in v.punkte() {
        let x = p.x();
        let soll = if x <= 0.01 {
            12_000.0 * x
        } else {
            120.0 + 18_000.0 * (x - 0.01)
        };
        assert!((p.wert(f).unwrap().wert() - soll).abs() < 1e-9, "F({x})");
    }
    // Der Knick liegt zwischen den Punkten; links und rechts davon die Steigung des Segments.
    let steigung = |x: f64| {
        let l = loese(&vorwaerts, s, x).unwrap();
        l.einfluss(f, s).unwrap().wert()
    };
    assert!(v.punkte().iter().any(|p| p.x() < 0.01) && v.punkte().iter().any(|p| p.x() > 0.01));
    let (unten, oben) = (steigung(0.009), steigung(0.011));
    assert!((unten / 12_000.0 - 1.0).abs() < 1e-6, "{unten}");
    assert!((oben / 18_000.0 - 1.0).abs() < 1e-6, "{oben}");
}

#[test]
fn abnahme_15_lesefehler() {
    let fehler = lies_modell("quantity s [m] 0..\nquantity F [N] 0..\ncurve K: F over s\n  0: 1\n")
        .unwrap_err();
    assert_eq!(fehler.stelle.zeile, 3);
    assert!(
        matches!(fehler.ursache, LeseUrsache::Kennlinie(_)),
        "{fehler}"
    );
    let fehler = lies_modell(
        "quantity s [m] 0..\nquantity F [N] 0..\ncurve K: F over s\n  0: 1\n  0.5: 2\n  0.5: 3\n",
    )
    .unwrap_err();
    assert_eq!(fehler.stelle.zeile, 6, "{fehler}");
    let fehler = lies_modell("quantity s [m] 0..\n0.5: 2\n").unwrap_err();
    assert_eq!(fehler.stelle.zeile, 2);
    assert!(
        matches!(fehler.ursache, LeseUrsache::StuetzpunktOhneKennlinie { .. }),
        "{fehler}"
    );
    // Schreibweisen des Stützpunkts.
    let modell = lies_modell(
        "quantity s [m] 0..\nquantity F [N] 0..\ncurve K: F over s\n  1 : 2\n  2:4\n  3: 6 # Kommentar\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, "s", "F");
    let l = loese(&f, id(&modell, "s"), 2.5).unwrap();
    nahe(l.wert(id(&modell, "F")).unwrap(), 5.0, "F(2.5)");
}

#[test]
fn abnahme_16_kennlinie_mit_100000_punkten() {
    const ANZAHL: u32 = 100_000;
    // y = x^2 über x von 1 bis 2.
    let mut text =
        String::from("quantity x [1] 0..\nquantity y [1] 0..\ncurve Parabel: y over x\n");
    for i in 0..ANZAHL {
        let x = 1.0 + f64::from(i) / f64::from(ANZAHL - 1);
        let _ = writeln!(text, "  {x}: {}", x * x);
    }
    let anfang = Instant::now();
    let modell = lies_modell(&text).unwrap();
    let lesen = anfang.elapsed();
    let struktur = Struktur::neu(&modell);
    let anfang = Instant::now();
    let f = frage(&struktur, "x", "y");
    let l = loese(&f, id(&modell, "x"), 1.5).unwrap();
    let y = l.wert(id(&modell, "y")).unwrap();
    let frage_vor = anfang.elapsed();
    let anfang = Instant::now();
    let r = frage(&struktur, "y", "x");
    let l = loese(&r, id(&modell, "y"), 2.25).unwrap();
    let x = l.wert(id(&modell, "x")).unwrap();
    let frage_rueck = anfang.elapsed();
    eprintln!(
        "Kennlinie mit {ANZAHL} Punkten: lesen {lesen:?}, Frage y(x) {frage_vor:?}, Frage x(y) {frage_rueck:?}"
    );
    assert!((y - 2.25).abs() < 1e-9, "{y}");
    assert!((x - 1.5).abs() < 1e-9, "{x}");
    // Großzügig, damit der Test auch ohne Optimierung hält.
    assert!(lesen.as_secs_f64() < 5.0 && frage_rueck.as_secs_f64() < 1.0);
}

#[test]
fn kennlinie_als_zusatzblock() {
    let modell = lies_modell("quantity s [m] -0.01..0.05\nquantity F [N] -100..400\n").unwrap();
    let text = "curve Feder: F over s\n  0:    0\n  0.01: 120\n  0.02: 300\n";
    let zusatz = Zusatzblock::lies(&modell, text).unwrap();
    assert!(matches!(zusatz.inhalt(), Zusatzinhalt::Kennlinie(_)));
    assert!(zusatz.ist_gleichung());
    assert_eq!(zusatz.als_modellzeile(), text.trim());
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(
            &Frage::aus_namen(&modell, &["s"], &["F"])
                .unwrap()
                .mit_zusatzbloecken(vec![zusatz])
                .unwrap(),
        )
        .unwrap();
    let l = loese(&frage, id(&modell, "s"), 0.015).unwrap();
    nahe(l.wert(id(&modell, "F")).unwrap(), 210.0, "F(0.015)");
    // Dieselben Lesefehler wie in der Datei.
    let fehler = Zusatzblock::lies(&modell, "curve K: F over s\n  0: 1\n").unwrap_err();
    assert!(
        matches!(fehler, ZusatzFehler::Lesen(LeseUrsache::Kennlinie(_))),
        "{fehler}"
    );
    let fehler = Zusatzblock::lies(&modell, "curve K: F over s\n  0: 1\n  0.5 2\n").unwrap_err();
    assert!(
        matches!(fehler, ZusatzFehler::Lesen(LeseUrsache::DoppelpunktFehlt)),
        "{fehler}"
    );
}
