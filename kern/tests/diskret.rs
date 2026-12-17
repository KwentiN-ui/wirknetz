//! Abnahme M14: Zahlen aus einer Menge, Auswahl und Katalog (Teil 1); Fälle und Tabellen
//! über eine Auswahl, Verlauf über diskrete Größen (Teil 2).
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::float_cmp,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen; erlaubte Werte einer Menge sind exakt"
)]

use wirknetz_kern::{
    AbgleichFehler, Abgleichsfrage, Antwort, AuswahlId, BausteinFehler, Belegung, Blockkennung,
    Blockname, Eingesetzt, Frage, GepruefteFrage, GroesseId, Gueltigkeit, Inhalt, LeseUrsache,
    Loesung, Modell, ModellFehler, Ort, RechenFehler, Rechengang, Rolle, Schritt, Struktur,
    StrukturFehler, Wertemenge, Wirkungen, Zeilenwahl, Zustand, gleiche_ab, lies_modell,
};

const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const GETRIEBE: &str = include_str!("../../pruefung/modelle/getriebestufe_diskret.wn");

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name}"))
}

fn auswahl(modell: &Modell, name: &str) -> AuswahlId {
    modell
        .auswahl_id(name)
        .unwrap_or_else(|| panic!("Auswahl {name}"))
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() <= toleranz,
        "{was}: {ist:.15e} statt {soll:.15e}"
    );
}

fn frage<'m>(struktur: &Struktur<'m>, bekannt: &[&str], gesucht: &[&str]) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    struktur
        .pruefe(&Frage::aus_namen(modell, bekannt, gesucht).unwrap())
        .unwrap()
}

fn belegung(modell: &Modell, werte: &[(&str, f64)]) -> Belegung {
    let mut b = Belegung::neu();
    for (name, wert) in werte {
        b.setze(id(modell, name), *wert);
    }
    b
}

fn loese<'f, 'm>(f: &'f GepruefteFrage<'m>, b: &Belegung) -> Result<Loesung<'f, 'm>, RechenFehler> {
    Ort::neu(f, b)?.loese()
}

fn lesefehler(text: &str) -> LeseUrsache {
    lies_modell(text).unwrap_err().ursache
}

// ---------------------------------------------------------------------------------------
// Abnahme 1: Lesen

#[test]
fn abnahme_1_lesen() {
    let modell = lies_modell(
        "quantity n [1] 1..8 integer \"Zahl\"\n\
         quantity m [m] from 0.002, 0.0025, 0.003 \"Modul\"\n\
         \n\
         \n\
         variants Qualitaet\n\
         \x20   Q8\n\
         \x20   Q10\n\
         \x20   Q12\n\
         variants Werkstoff: s [Pa] 0.., p [1] 0..\n\
         \x20 S235: 235e6, 1.0\n\
         \x20 S355: 355e6, 2*0.575\n\
         point P: Qualitaet = Q10, Werkstoff = S355, n = 3\n\
",
    )
    .unwrap();
    let n = modell.groesse(id(&modell, "n")).unwrap();
    assert_eq!(n.wertemenge(), &Wertemenge::Ganz);
    assert_eq!(n.beschreibung(), Some("Zahl"));
    let m = modell.groesse(id(&modell, "m")).unwrap();
    assert_eq!(
        m.wertemenge(),
        &Wertemenge::Liste(vec![0.002, 0.0025, 0.003].into())
    );
    // Ohne Bereich folgt er aus der Liste.
    let bereich = m.bereich().unwrap();
    assert_eq!(bereich.geschlossen(), Some((0.002, 0.003)));

    let q = auswahl(&modell, "Qualitaet");
    assert_eq!(modell.auswahl(q).unwrap().zeilen(), ["Q8", "Q10", "Q12"]);
    let w = auswahl(&modell, "Werkstoff");
    let katalog = &modell.kataloge()[0];
    assert_eq!(katalog.auswahl(), w);
    // Je Spalte ein Block mit typisiertem Bezug auf Auswahl und Spalte.
    let (spalte, block) = katalog.spalten()[1];
    assert_eq!(spalte, id(&modell, "p"));
    let eintrag = modell.block(block).unwrap();
    assert_eq!(eintrag.name(), "Werkstoff (p)");
    let Inhalt::Katalogspalte {
        auswahl: a,
        groesse,
        werte,
    } = eintrag.inhalt()
    else {
        panic!("keine Katalogspalte");
    };
    assert_eq!((*a, *groesse), (w, spalte));
    relativ(werte[1], 1.15, 1e-15, "konstanter Ausdruck");
    assert_eq!(modell.katalog_von(block), Some(katalog));

    let p = modell.punkt("P").unwrap();
    assert_eq!(p.wahl(q), Some(1));
    assert_eq!(p.wahl(w), Some(1));
    assert_eq!(p.wert(id(&modell, "n")), Some(3.0));
}

#[test]
fn abnahme_1_lesefehler() {
    let modell_fehler = |text: &str| match lesefehler(text) {
        LeseUrsache::Modell(f) => f,
        andere => panic!("{andere:?}"),
    };
    assert!(matches!(
        modell_fehler("quantity m [m] from 0.003, 0.002\n"),
        ModellFehler::ListeNichtSteigend { wert, vorher, .. } if wert == 0.002 && vorher == 0.003
    ));
    assert!(matches!(
        modell_fehler("quantity m [m] 0.001..0.0025 from 0.002, 0.003\n"),
        ModellFehler::ListeAusserhalbBereich { wert, .. } if wert == 0.003
    ));
    assert_eq!(
        modell_fehler("quantity n [1] integer\n"),
        ModellFehler::GanzOhneBereich {
            groesse: "n".into()
        }
    );
    assert_eq!(
        modell_fehler("quantity n [1] 1.2..1.8 integer\n"),
        ModellFehler::MengeLeer {
            groesse: "n".into()
        }
    );
    assert!(matches!(
        lesefehler("quantity m [m] from 0.002, x\n"),
        LeseUrsache::ListeUnlesbar { .. }
    ));
    assert_eq!(
        modell_fehler("variants Q\n    Q8\n    Q10\n    Q8\n"),
        ModellFehler::DoppelteZeile {
            auswahl: "Q".into(),
            zeile: "Q8".into()
        }
    );
    let fehler = lies_modell("\nvariants W: s [1] 0..\n  A: 1\n  A: 2\n").unwrap_err();
    assert_eq!(
        fehler.stelle.zeile, 4,
        "der Fehler gehört zur doppelten Zeile"
    );
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Modell(ModellFehler::DoppelteZeile {
            auswahl: "W".into(),
            zeile: "A".into()
        })
    );
    let fehler =
        lies_modell("\n\nvariants W: s [1] 0.., p [1] 0..\n  A: 1, 2\n  B: 3\n").unwrap_err();
    assert_eq!(fehler.stelle.zeile, 5);
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Modell(ModellFehler::KatalogzeileUnvollstaendig {
            katalog: "W".into(),
            zeile: "B".into(),
            erwartet: 2,
            gefunden: 1
        })
    );
    assert_eq!(
        modell_fehler("\nvariants W: s [1] 0..\nblock X: s = 1\n"),
        ModellFehler::AuswahlOhneZeile { name: "W".into() }
    );
    assert_eq!(
        modell_fehler("quantity W [1] 0..\nvariants W\n    A\n    B\n"),
        ModellFehler::DoppelteAuswahl { name: "W".into() }
    );
    assert_eq!(
        lesefehler("variants Q\n    Q8\n    Q10\npoint P: Q = Q9\n"),
        LeseUrsache::UnbekannteAuswahlzeile {
            auswahl: "Q".into(),
            zeile: "Q9".into()
        }
    );
}

// ---------------------------------------------------------------------------------------
// Abnahme 2 und 3: F = n*F1 mit n ganz 1..8

const KLEIN: &str = "quantity n [1] 1..8 integer\nquantity F1 [N] 0..\nquantity F [N] 0..\n\
block Kraft: F = n*F1\nblock Grenze: F <= 25\n";

#[test]
fn abnahme_2_ganze_zahl_bekannt_und_gesucht() {
    let modell = lies_modell(KLEIN).unwrap();
    let struktur = Struktur::neu(&modell);
    let (n, f) = (id(&modell, "n"), id(&modell, "F"));
    let vorwaerts = frage(&struktur, &["n", "F1"], &["F"]);
    let l = loese(&vorwaerts, &belegung(&modell, &[("n", 3.0), ("F1", 10.0)])).unwrap();
    relativ(l.wert(f).unwrap(), 30.0, 1e-14, "F");

    let fehler = loese(&vorwaerts, &belegung(&modell, &[("n", 2.5), ("F1", 10.0)])).unwrap_err();
    assert_eq!(
        fehler,
        RechenFehler::NichtInMenge {
            name: "n".into(),
            wert: 2.5,
            darunter: Some(2.0),
            darueber: Some(3.0),
        }
    );
    assert!(fehler.to_string().contains("2 und 3"), "{fehler}");
    // Auf 1e-9 gerundet liegt der Wert in der Menge.
    assert!(
        loese(
            &vorwaerts,
            &belegung(&modell, &[("n", 3.0 + 1e-10), ("F1", 10.0)])
        )
        .is_ok()
    );

    let rueckwaerts = frage(&struktur, &["F", "F1"], &["n"]);
    let l = loese(
        &rueckwaerts,
        &belegung(&modell, &[("F", 26.0), ("F1", 10.0)]),
    )
    .unwrap();
    let antwort = Antwort::aus(&l).unwrap();
    let ergebnis = antwort.ergebnis(n).unwrap();
    relativ(ergebnis.wert(), 2.6, 1e-14, "n, nicht gerundet");
    let nachbarn = ergebnis.nachbarn().unwrap();
    assert_eq!(
        (nachbarn.darunter(), nachbarn.darueber()),
        (Some(2.0), Some(3.0))
    );
    // Eine stetige Größe hat keine Nachbarn.
    let l = loese(&vorwaerts, &belegung(&modell, &[("n", 3.0), ("F1", 10.0)])).unwrap();
    assert_eq!(
        Antwort::aus(&l).unwrap().ergebnis(f).unwrap().nachbarn(),
        None
    );
}

#[test]
fn abnahme_3_schrittwirkung() {
    let modell = lies_modell(KLEIN).unwrap();
    let struktur = Struktur::neu(&modell);
    let (n, f) = (id(&modell, "n"), id(&modell, "F"));
    let grenze = Blockkennung::Modell(modell.block_id("Grenze").unwrap());
    let frage = struktur
        .pruefe(
            &Frage::aus_namen(&modell, &["n", "F1"], &["F"])
                .unwrap()
                .mit_nachweisen(vec![grenze]),
        )
        .unwrap();
    let f1 = 8.0;
    let l = loese(&frage, &belegung(&modell, &[("n", 3.0), ("F1", f1)])).unwrap();
    let antwort = Antwort::aus(&l).unwrap();
    let wirkungen = Wirkungen::aus(&l).unwrap();
    // Der Einfluss bleibt wie bisher die Ableitung.
    relativ(
        antwort
            .ergebnis(f)
            .unwrap()
            .wirkung(n)
            .unwrap()
            .einfluss()
            .wert(),
        1.0,
        1e-12,
        "Exponent",
    );
    let schritt = wirkungen.schrittwirkung(n).unwrap();
    let unten = schritt.unten().unwrap();
    let oben = schritt.oben().unwrap();
    assert_eq!((unten.wert(), oben.wert()), (2.0, 4.0));
    relativ(
        unten.ergebnis().unwrap().wert(f).unwrap(),
        2.0 * f1,
        1e-14,
        "F(2)",
    );
    relativ(
        oben.ergebnis().unwrap().wert(f).unwrap(),
        4.0 * f1,
        1e-14,
        "F(4)",
    );
    // Nachweise mitbewertet: 24 <= 25 erfüllt, 32 <= 25 verletzt.
    assert_eq!(
        antwort
            .nachweis(grenze)
            .unwrap()
            .bewertung()
            .unwrap()
            .zustand(),
        Zustand::Erfuellt
    );
    assert_eq!(
        unten.ergebnis().unwrap().nachweis(grenze),
        Some(&Ok(Zustand::Erfuellt))
    );
    assert_eq!(
        oben.ergebnis().unwrap().nachweis(grenze),
        Some(&Ok(Zustand::Verletzt))
    );

    // Am Rand nur nach unten.
    let l = loese(&frage, &belegung(&modell, &[("n", 8.0), ("F1", f1)])).unwrap();
    let wirkungen = Wirkungen::aus(&l).unwrap();
    let schritt = wirkungen.schrittwirkung(n).unwrap();
    assert!(schritt.oben().is_none());
    assert_eq!(schritt.unten().unwrap().wert(), 7.0);
    relativ(
        schritt
            .unten()
            .unwrap()
            .ergebnis()
            .unwrap()
            .wert(f)
            .unwrap(),
        7.0 * f1,
        1e-14,
        "F(7)",
    );
    // Eine stetige Größe hat keine Schrittwirkung.
    assert!(wirkungen.schrittwirkung(id(&modell, "F1")).is_none());
}

// ---------------------------------------------------------------------------------------
// Abnahme 4 und 7: Kran mit Katalog

/// Bekannte Größen der Kranfrage: Vorgaben und Entwurf ohne Streckgrenze, dazu die Bezüge
/// der Stärken.
const KRAN_BEKANNT: [&str; 13] = [
    "Q", "L", "HK", "v_h", "H_max", "R_zul", "h", "b", "t_w", "t_f", "a", "n_R", "D_R",
];

/// Radlast, Kopfträgermasse und Trägermasse direkt gerechnet (Schleife durch Einsetzen).
fn kran_direkt(n_r: f64, preis: f64) -> (f64, f64) {
    let (h, b, t_w, t_f, l, q) = (
        1.0,
        0.5,
        0.005_757_585_914_120_929,
        0.005_864_510_794_860_668_5,
        22.0,
        10_000.0,
    );
    let m_t = 7850.0 * (2.0 * h * t_w + 2.0 * b * t_f) * l;
    let m_k = 1000.0;
    let mut r = 80_000.0;
    for _ in 0..200 {
        let m_kt = 600.0 * (r / 60e3_f64).powf(0.75);
        r = 0.6 * 9.81 * (m_t + m_k + m_kt + q) / n_r;
    }
    let m_kt = 600.0 * (r / 60e3_f64).powf(0.75);
    (r / 80_000.0, preis * (m_t + m_kt) + 50.0 * n_r)
}

fn kran_frage<'m>(struktur: &Struktur<'m>, gesucht: &[&str]) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    let nachweis = Blockkennung::Modell(modell.block_id("Radlast zulaessig").unwrap());
    struktur
        .pruefe(
            &Frage::aus_namen(modell, &KRAN_BEKANNT, gesucht)
                .unwrap()
                .mit_nachweisen(vec![nachweis])
                .mit_bezug(modell.punkt("Beispielkran").unwrap()),
        )
        .unwrap()
}

#[test]
fn abnahme_4_kran_mit_katalog() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let werkstoff = auswahl(&modell, "Werkstoff");
    let (eta_r, k, n_r) = (id(&modell, "eta_R"), id(&modell, "K"), id(&modell, "n_R"));
    let nachweis = Blockkennung::Modell(modell.block_id("Radlast zulaessig").unwrap());
    let f = kran_frage(&struktur, &["eta_R", "K"]);
    let punkt = modell.punkt("Beispielkran").unwrap();
    let l = loese(&f, &Belegung::aus_punkt(punkt)).unwrap();
    let (eta, kosten) = kran_direkt(2.0, 1.0);
    relativ(l.wert(eta_r).unwrap(), eta, 1e-12, "eta_R");
    relativ(l.wert(k).unwrap(), kosten, 1e-12, "K");

    let antwort = Antwort::aus(&l).unwrap();
    let wirkungen = Wirkungen::aus(&l).unwrap();
    // Wahlwirkung: die anderen Sorten in Katalogreihenfolge, erneut gelöst.
    let wahl = wirkungen.wahlwirkung(werkstoff).unwrap();
    assert_eq!(
        wahl.wahl(),
        Zeilenwahl {
            auswahl: werkstoff,
            zeile: 0
        }
    );
    assert!(!wahl.gekuerzt());
    let zeilen: Vec<usize> = wahl
        .zeilen()
        .iter()
        .map(wirknetz_kern::Zeilenwirkung::zeile)
        .collect();
    assert_eq!(zeilen, [1, 2]);
    for (zeile, preis) in [(1, 1.15), (2, 1.35)] {
        let ergebnis = wahl.zeile(zeile).unwrap().ergebnis().unwrap();
        let (eta, kosten) = kran_direkt(2.0, preis);
        relativ(
            ergebnis.wert(eta_r).unwrap(),
            eta,
            1e-12,
            "eta_R mit anderer Sorte",
        );
        relativ(
            ergebnis.wert(k).unwrap(),
            kosten,
            1e-12,
            "K mit anderer Sorte",
        );
        assert_eq!(ergebnis.nachweis(nachweis), Some(&Ok(Zustand::Erfuellt)));
    }
    // In den Stützen steht die Auswahl als Wahl, nicht als Zahl.
    let stuetzen = antwort.stuetzen_von(k).unwrap();
    assert_eq!(
        stuetzen.wahlen(),
        [Zeilenwahl {
            auswahl: werkstoff,
            zeile: 0
        }]
    );
    assert!(antwort.stuetzen_von(eta_r).unwrap().wahlen().is_empty());

    // Schrittwirkung der Räder nach 1 und 3; mit einem Rad ist die Radlast zu hoch.
    let schritt = wirkungen.schrittwirkung(n_r).unwrap();
    for (nachbar, n) in [
        (schritt.unten().unwrap(), 1.0),
        (schritt.oben().unwrap(), 3.0),
    ] {
        assert_eq!(nachbar.wert(), n);
        let (eta, kosten) = kran_direkt(n, 1.0);
        let ergebnis = nachbar.ergebnis().unwrap();
        relativ(
            ergebnis.wert(eta_r).unwrap(),
            eta,
            1e-12,
            "eta_R mit anderer Räderzahl",
        );
        relativ(
            ergebnis.wert(k).unwrap(),
            kosten,
            1e-12,
            "K mit anderer Räderzahl",
        );
        let zustand = if eta <= 1.0 {
            Zustand::Erfuellt
        } else {
            Zustand::Verletzt
        };
        assert_eq!(ergebnis.nachweis(nachweis), Some(&Ok(zustand)));
    }
    assert!(kran_direkt(1.0, 1.0).0 > 1.0, "ein Rad überlastet");

    // Dieselbe Frage mit S460 im Punkt gerechnet ergibt die Wahlwirkung.
    let mut b = Belegung::aus_punkt(punkt);
    b.waehle(werkstoff, 2);
    let l = loese(&f, &b).unwrap();
    relativ(
        l.wert(k).unwrap(),
        kran_direkt(2.0, 1.35).1,
        1e-12,
        "K mit S460",
    );
}

#[test]
fn abnahme_7_rechengang_fuer_die_wahl() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let werkstoff = auswahl(&modell, "Werkstoff");
    let sig_y = id(&modell, "sig_y");
    let f = frage(&struktur, &[], &["sig_y"]);
    let l = loese(
        &f,
        &Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap()),
    )
    .unwrap();
    relativ(l.wert(sig_y).unwrap(), 235.0, 1e-15, "sig_y");
    let gang = Rechengang::aus(&l);
    let Some(Schritt::Formel {
        ausdruck,
        gueltigkeit,
        ..
    }) = gang.schritt(sig_y)
    else {
        panic!("kein Formelschritt: {:?}", gang.schritt(sig_y));
    };
    assert_eq!(ausdruck, &wirknetz_kern::Ausdruck::Zahl(235.0));
    assert_eq!(
        gueltigkeit,
        &Gueltigkeit::FuerDieWahl {
            wahlen: vec![Zeilenwahl {
                auswahl: werkstoff,
                zeile: 0
            }],
            dazu: Box::new(Gueltigkeit::Allgemein),
        }
    );
    let text = gang.text(&f);
    assert!(
        text.contains("sig_y = 235 (für die Wahl S235 (Werkstoff))"),
        "{text}"
    );
}

#[test]
fn eingesetzte_formel_erbt_die_wahl() {
    let modell = lies_modell(
        "quantity x [1] 0..\n\
         \n\
         quantity y [1] 0..\n\
         block Y: y = k*x^2\n\
         variants Sorte: k [1] 0..\n\
         \x20 A: 2\n\
         \x20 B: 3\n\
         point P: Sorte = B\n\
",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let (x, y) = (id(&modell, "x"), id(&modell, "y"));
    let f = frage(&struktur, &["x"], &["y"]);
    let mut b = Belegung::aus_punkt(modell.punkt("P").unwrap());
    b.setze(x, 2.0);
    let l = loese(&f, &b).unwrap();
    relativ(l.wert(y).unwrap(), 12.0, 1e-15, "y");
    let Some(Eingesetzt::Geschlossen {
        ausdruck,
        gueltigkeit,
    }) = Rechengang::aus(&l).eingesetzt(y)
    else {
        panic!("nicht geschlossen");
    };
    assert_eq!(ausdruck.schreibe(&|g| modell.name(g)).to_string(), "3*x^2");
    assert!(matches!(gueltigkeit, Gueltigkeit::FuerDieWahl { wahlen, .. } if wahlen.len() == 1));
}

// ---------------------------------------------------------------------------------------
// Abnahme 5: Getriebe mit ganzen Zähnezahlen und Modul aus der Normreihe

/// Die bekannten Größen und Werte des Punkts `AP2_Stufe1`, mit Ersetzungen.
fn getriebe_punkt(modell: &Modell, ersetzt: &[(&str, f64)]) -> (Vec<String>, Belegung) {
    let p = modell.punkt("AP2_Stufe1").unwrap();
    let mut namen = Vec::new();
    let mut b = Belegung::neu();
    for &(g, w) in p.werte() {
        let name = modell.name(g).unwrap();
        let wert = ersetzt
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(w, |(_, w)| *w);
        namen.push(name.to_owned());
        b.setze(g, wert);
    }
    for &(a, z) in p.wahlen() {
        b.waehle(a, z);
    }
    (namen, b)
}

fn sig_h1(modell: &Modell, bekannt: &[&str], b: &Belegung) -> Result<f64, RechenFehler> {
    let struktur = Struktur::neu(modell);
    let f = frage(&struktur, bekannt, &["sigH1"]);
    loese(&f, b).map(|l| l.wert(id(modell, "sigH1")).unwrap())
}

#[test]
fn abnahme_5_getriebe_diskret() {
    let modell = lies_modell(GETRIEBE).unwrap();
    let struktur = Struktur::neu(&modell);
    let (m, sig) = (id(&modell, "m"), id(&modell, "sigH1"));
    let (namen, b) = getriebe_punkt(&modell, &[]);
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let f = frage(&struktur, &bekannt, &["sigH1"]);
    let l = loese(&f, &b).unwrap();
    // Dieselbe Zahl wie in M12 (getriebestufe_tabellen.wn).
    relativ(l.wert(sig).unwrap(), 1221.78, 1e-4, "sigH1");
    let alt = lies_modell(include_str!(
        "../../pruefung/modelle/getriebestufe_tabellen.wn"
    ))
    .unwrap();
    relativ(
        l.wert(sig).unwrap(),
        {
            let (alt_namen, alt_b) = getriebe_punkt(&alt, &[]);
            let alt_bekannt: Vec<&str> = alt_namen.iter().map(String::as_str).collect();
            sig_h1(&alt, &alt_bekannt, &alt_b).unwrap()
        },
        1e-14,
        "sigH1 wie M12",
    );

    // Mit festem Achsabstand passt kein anderer Modul: Der Grund steht statt der Zahl, wie
    // bei direkter Rechnung.
    let wirkungen = Wirkungen::aus(&l).unwrap();
    let schritt = wirkungen.schrittwirkung(m).unwrap();
    for nachbar in [schritt.unten().unwrap(), schritt.oben().unwrap()] {
        let (_, direkt) = getriebe_punkt(&modell, &[("m", nachbar.wert())]);
        match (nachbar.ergebnis(), sig_h1(&modell, &bekannt, &direkt)) {
            (Ok(e), Ok(d)) => relativ(e.wert(sig).unwrap(), d, 1e-12, "sigH1 am Nachbarn"),
            (Err(e), Err(d)) => assert_eq!(e, &d),
            (e, d) => panic!("{e:?} gegen {d:?}"),
        }
    }
    assert_eq!(
        (
            schritt.unten().unwrap().wert(),
            schritt.oben().unwrap().wert()
        ),
        (0.0025, 0.004)
    );

    // Mit fester Verschiebungssumme statt Achsabstand folgt der Achsabstand dem Modul.
    let xs = {
        let f = frage(&struktur, &bekannt, &["xs"]);
        loese(&f, &b).unwrap().wert(id(&modell, "xs")).unwrap()
    };
    let mit_xs: Vec<&str> = bekannt
        .iter()
        .copied()
        .filter(|n| *n != "a")
        .chain(["xs"])
        .collect();
    let mut b_xs = b.clone();
    b_xs.setze(id(&modell, "xs"), xs);
    let f = frage(&struktur, &mit_xs, &["sigH1"]);
    let l = loese(&f, &b_xs).unwrap();
    relativ(l.wert(sig).unwrap(), 1221.78, 1e-4, "sigH1 mit xs");
    let wirkungen = Wirkungen::aus(&l).unwrap();
    let schritt = wirkungen.schrittwirkung(m).unwrap();
    for nachbar in [schritt.unten().unwrap(), schritt.oben().unwrap()] {
        let mut direkt = b_xs.clone();
        direkt.setze(m, nachbar.wert());
        let d = sig_h1(&modell, &mit_xs, &direkt).unwrap();
        relativ(
            nachbar.ergebnis().unwrap().wert(sig).unwrap(),
            d,
            1e-10,
            "sigH1 am Nachbarn des Moduls",
        );
    }

    // z2 = 60.5 ist keine ganze Zahl.
    let (_, b) = getriebe_punkt(&modell, &[("z2", 60.5)]);
    assert_eq!(
        sig_h1(&modell, &bekannt, &b).unwrap_err(),
        RechenFehler::NichtInMenge {
            name: "z2".into(),
            wert: 60.5,
            darunter: Some(60.0),
            darueber: Some(61.0),
        }
    );
    // Ein Modul außerhalb der Normreihe ebenso.
    let (_, b) = getriebe_punkt(&modell, &[("m", 0.0035)]);
    assert!(matches!(
        sig_h1(&modell, &bekannt, &b).unwrap_err(),
        RechenFehler::NichtInMenge { darunter: Some(u), darueber: Some(o), .. } if u == 0.003 && o == 0.004
    ));
}

// ---------------------------------------------------------------------------------------
// Abnahme 6: Fehler der Frage

#[test]
fn abnahme_6_katalogspalte_bekannt_und_wahl_fehlt() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    // Die Streckgrenze ist eine Katalogspalte; bekannt legt sie doppelt fest.
    let mut bekannt = KRAN_BEKANNT.to_vec();
    bekannt.push("sig_y");
    let fehler = struktur
        .pruefe(&Frage::aus_namen(&modell, &bekannt, &["eta_sig"]).unwrap())
        .unwrap_err();
    let StrukturFehler::Ueberzaehlig { bloecke } = &fehler else {
        panic!("{fehler:?}");
    };
    assert!(
        bloecke.contains(&Blockname::Modell("Werkstoff (sig_y)".into())),
        "{fehler}"
    );
    assert!(fehler.to_string().contains("Werkstoff (sig_y)"), "{fehler}");

    // Ohne Wahl im Punkt: eigener Fehler.
    let f = kran_frage(&struktur, &["K"]);
    let mut b = Belegung::neu();
    for &(g, w) in modell.punkt("Beispielkran").unwrap().werte() {
        b.setze(g, w);
    }
    let fehler = loese(&f, &b).unwrap_err();
    assert_eq!(
        fehler,
        RechenFehler::WahlFehlt {
            auswahl: "Werkstoff".into()
        }
    );
    // Braucht der Ausschnitt den Katalog nicht, fehlt auch nichts.
    let f = kran_frage(&struktur, &["eta_R"]);
    assert!(f.auswahlen_im_ausschnitt().is_empty());
    assert!(loese(&f, &b).is_ok());
}

// ---------------------------------------------------------------------------------------
// Abnahme 8: Bausteine

const TRAEGER: &str = "component Traeger\n\
port M [N*m] 0..\n\
port W [m^3] 0..\n\
\n\
quantity eta [1] 0..\n\
variants Werkstoff: sig_y [Pa] 0..\n\
\x20 S235: 235e6\n\
\x20 S355: 355e6\n\
block Auslastung: eta = M/(W*sig_y)\n\
end\n\
";

#[test]
fn abnahme_8_baustein_mit_katalog() {
    let text = format!(
        "{TRAEGER}quantity M [N*m] 0..\nquantity W [m^3] 0..\n\
         part s1: Traeger (M = M, W = W)\npart s2: Traeger (M = M, W = W)\n\
         point P: M = 1e5[N*m], W = 1e-3[m^3], s1.Werkstoff = S235, s2.Werkstoff = S355\n"
    );
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let (w1, w2) = (
        auswahl(&modell, "s1.Werkstoff"),
        auswahl(&modell, "s2.Werkstoff"),
    );
    assert_ne!(w1, w2);
    assert!(modell.block_id("s1.Werkstoff (sig_y)").is_some());
    assert_eq!(modell.kataloge().len(), 2);
    let f = frage(&struktur, &["M", "W"], &["s1.eta", "s2.eta"]);
    let l = loese(&f, &Belegung::aus_punkt(modell.punkt("P").unwrap())).unwrap();
    relativ(
        l.wert(id(&modell, "s1.eta")).unwrap(),
        100.0 / 235.0,
        1e-14,
        "s1",
    );
    relativ(
        l.wert(id(&modell, "s2.eta")).unwrap(),
        100.0 / 355.0,
        1e-14,
        "s2",
    );
    let wirkungen = Wirkungen::aus(&l).unwrap();
    assert_eq!(wirkungen.wahlwirkungen().len(), 2);
    let andere = wirkungen.wahlwirkung(w2).unwrap().zeile(0).unwrap();
    relativ(
        andere
            .ergebnis()
            .unwrap()
            .wert(id(&modell, "s2.eta"))
            .unwrap(),
        100.0 / 235.0,
        1e-14,
        "s2 mit S235",
    );

    // Eine Auswahl wird übergeben, wenn die Zeilen gleich sind.
    let text = format!(
        "{TRAEGER}quantity M [N*m] 0..\nquantity W [m^3] 0..\nvariants Stahl\n    S235\n    S355\n\
         part s1: Traeger (M = M, W = W, Werkstoff = Stahl)\n\
         point P: M = 1e5[N*m], W = 1e-3[m^3], Stahl = S355\n"
    );
    let modell = lies_modell(&text).unwrap();
    assert_eq!(
        modell.auswahl_id("s1.Werkstoff"),
        Some(auswahl(&modell, "Stahl"))
    );
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["M", "W"], &["s1.eta"]);
    let l = loese(&f, &Belegung::aus_punkt(modell.punkt("P").unwrap())).unwrap();
    relativ(
        l.wert(id(&modell, "s1.eta")).unwrap(),
        100.0 / 355.0,
        1e-14,
        "übergeben",
    );

    // Andere Zeilen oder andere Reihenfolge: Fehler beim Bau.
    for zeilen in ["S235\n    S460", "S355\n    S235"] {
        let text = format!(
            "{TRAEGER}quantity M [N*m] 0..\nquantity W [m^3] 0..\nvariants Stahl\n    {zeilen}\n\
             part s1: Traeger (M = M, W = W, Werkstoff = Stahl)\n"
        );
        assert_eq!(
            lesefehler(&text),
            LeseUrsache::Baustein(BausteinFehler::AuswahlUngleich {
                teil: "s1".into(),
                innen: "Werkstoff".into(),
                aussen: "Stahl".into(),
            })
        );
    }
}

// ---------------------------------------------------------------------------------------
// Abnahme 9: Abgleich

#[test]
fn abnahme_9_abgleich_noch_nicht() {
    let modell = lies_modell(
        "quantity n [1] 1..8 integer\nquantity c [1] 0..\nquantity F1 [N] 0..\nquantity F [N] 0..\n\
         block Kraft: F = c*n*F1\n\
         data Reihe: F1, F\nrow Reihe: 1, 3.1\nrow Reihe: 2, 6.2\nrow Reihe: 3, 9.1\n",
    )
    .unwrap();
    let rollen = [("F1", Rolle::Eingestellt), ("F", Rolle::Gemessen)];
    let frage =
        Abgleichsfrage::aus_namen(&modell, "Reihe", &rollen, &[("n", 3.0)], &[("c", 1.0)]).unwrap();
    assert_eq!(
        gleiche_ab(&Struktur::neu(&modell), &frage).unwrap_err(),
        AbgleichFehler::DiskretNochNicht {
            namen: vec!["n".into()]
        }
    );
}

// ---------------------------------------------------------------------------------------
// Festlegung 10: frühe Auslegung

#[test]
fn fruehe_auslegung_mit_katalog() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let block = modell.block_id("Werkstoff (preis)").unwrap();
    assert_eq!(
        modell.block(block).unwrap().wissensform(),
        wirknetz_kern::Wissensform::Verlauf
    );
    let f = kran_frage(&struktur, &["K", "eta_sig"]);
    let belegung = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let antwort = wirknetz_kern::Fruehantwort::aus(&f, &belegung).unwrap();
    let Some(wirknetz_kern::Fruehergebnis::MitZahl(k)) = antwort.ergebnis(id(&modell, "K")) else {
        panic!("K ohne Zahl");
    };
    relativ(k.wert(), kran_direkt(2.0, 1.0).1, 1e-12, "K früh");
    assert!(matches!(
        antwort.ergebnis(id(&modell, "eta_sig")),
        Some(wirknetz_kern::Fruehergebnis::OhneZahl(_))
    ));
}

#[test]
fn antwort_loest_nicht_nach_wirkungen_schon() {
    use wirknetz_kern::{Schrittwirkung, Wahlwirkung, loesungen_im_thread};
    // Getriebe mit z1, z2, m und Qualität bekannt: Die Antwort löst nicht erneut, die
    // Wirkungen je Nachbar und je anderer Zeile einmal.
    let modell = lies_modell(GETRIEBE).unwrap();
    let struktur = Struktur::neu(&modell);
    let (namen, b) = getriebe_punkt(&modell, &[]);
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let f = frage(&struktur, &bekannt, &["sigH1"]);
    let l = loese(&f, &b).unwrap();
    let vorher = loesungen_im_thread();
    Antwort::aus(&l).unwrap();
    assert_eq!(
        loesungen_im_thread(),
        vorher,
        "Antwort::aus löst nicht erneut"
    );
    let wirkungen = Wirkungen::aus(&l).unwrap();
    let nachbarn: usize = wirkungen
        .schrittwirkungen()
        .iter()
        .map(|s| usize::from(s.unten().is_some()) + usize::from(s.oben().is_some()))
        .sum();
    let andere_zeilen: usize = wirkungen
        .wahlwirkungen()
        .iter()
        .map(|w| w.zeilen().len())
        .sum();
    assert_eq!(wirkungen.schrittwirkungen().len(), 3, "z1, z2 und m");
    assert_eq!(andere_zeilen, 2, "Q8 und Q12");
    assert_eq!(
        loesungen_im_thread() - vorher,
        u64::try_from(nachbarn + andere_zeilen).unwrap(),
        "eine Lösung je Nachbar und je anderer Zeile"
    );
    // Einzeln abgerufen dasselbe.
    let m = id(&modell, "m");
    assert_eq!(
        Schrittwirkung::aus(&l, m).unwrap().as_ref(),
        wirkungen.schrittwirkung(m)
    );
    assert!(
        Schrittwirkung::aus(&l, id(&modell, "sigH1"))
            .unwrap()
            .is_none()
    );

    // Kran: Wahlwirkung einzeln wie im Ganzen.
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = kran_frage(&struktur, &["eta_R", "K"]);
    let l = loese(
        &f,
        &Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap()),
    )
    .unwrap();
    let werkstoff = auswahl(&modell, "Werkstoff");
    let vorher = loesungen_im_thread();
    let einzeln = Wahlwirkung::aus(&l, werkstoff).unwrap().unwrap();
    assert_eq!(loesungen_im_thread() - vorher, 2, "zwei andere Sorten");
    assert_eq!(
        Some(&einzeln),
        Wirkungen::aus(&l).unwrap().wahlwirkung(werkstoff)
    );
}

// ---------------------------------------------------------------------------------------
// Teil 2, Abnahme 10: Fall über eine Auswahl

const STEG: &str = "variants Bauart\n    Kasten\n    Offen\n\
quantity h [m] 0..\nquantity t_w [m] 0..\nquantity b [m] 0..\nquantity t_f [m] 0..\nquantity A [m^2] 0..\n\
cases Stegform:\n\
  if Bauart is Kasten: A = 2*h*t_w + 2*b*t_f\n\
  else:                  A = h*t_w + 2*b*t_f\n\
point P: Bauart = Kasten, h = 1[m], t_w = 0.01[m], b = 0.5[m], t_f = 0.02[m]\n";

#[test]
fn abnahme_10_fall_ueber_auswahl() {
    let modell = lies_modell(STEG).unwrap();
    let bauart = auswahl(&modell, "Bauart");
    let stegform = modell.block_id("Stegform").unwrap();
    let Some(Inhalt::Faelle(faelle)) = modell.block(stegform).map(wirknetz_kern::Block::inhalt)
    else {
        panic!("kein Fallblock");
    };
    assert_eq!(faelle.auswahlen(), [bauart]);
    assert_eq!(
        faelle.faelle()[0].bedingung().ist(),
        [Zeilenwahl {
            auswahl: bauart,
            zeile: 0
        }]
    );
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["h", "t_w", "b", "t_f"], &["A"]);
    let a = id(&modell, "A");
    let mut b = Belegung::aus_punkt(modell.punkt("P").unwrap());
    // Beide Zweige.
    for (zeile, soll, aktiv) in [(0, 2.0 * 0.01 + 2.0 * 0.5 * 0.02, 0), (1, 0.01 + 0.02, 1)] {
        b.waehle(bauart, zeile);
        let l = loese(&f, &b).unwrap();
        relativ(l.wert(a).unwrap(), soll, 1e-14, "A");
        let antwort = Antwort::aus(&l).unwrap();
        let stand = antwort.fallstand(stegform).unwrap();
        assert_eq!(stand.aktiv(), aktiv);
        // Die Wahl ist ein geprüfter Vergleich ohne Abstand.
        let pruefung = stand.wahlpruefungen()[0];
        assert_eq!(pruefung.fall(), 0);
        assert_eq!(pruefung.trifft_zu(), zeile == 0);
        assert!(stand.pruefungen().is_empty());
    }
    // Ohne Wahl: eigener Fehler.
    let ohne = belegung(
        &modell,
        &[("h", 1.0), ("t_w", 0.01), ("b", 0.5), ("t_f", 0.02)],
    );
    assert!(matches!(
        loese(&f, &ohne),
        Err(RechenFehler::WahlFehlt { .. })
    ));
    // Wahlwirkung der anderen Bauart.
    b.waehle(bauart, 0);
    let l = loese(&f, &b).unwrap();
    let w = Wirkungen::aus(&l).unwrap();
    relativ(
        w.wahlwirkung(bauart)
            .unwrap()
            .zeile(1)
            .unwrap()
            .ergebnis()
            .unwrap()
            .wert(a)
            .unwrap(),
        0.03,
        1e-14,
        "A offen",
    );

    // Mit Vergleich verbunden.
    let text = STEG.replace("if Bauart is Kasten:", "if Bauart is Kasten and h > 2:");
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["h", "t_w", "b", "t_f"], &["A"]);
    let l = loese(&f, &Belegung::aus_punkt(modell.punkt("P").unwrap())).unwrap();
    relativ(l.wert(id(&modell, "A")).unwrap(), 0.03, 1e-14, "h <= 2");

    // Lesefehler: unbekannte Zeile, ist auf eine Zahlgröße, ist ohne Zeile.
    assert_eq!(
        lesefehler(&STEG.replace("is Kasten", "is Gitter")),
        LeseUrsache::UnbekannteAuswahlzeile {
            auswahl: "Bauart".into(),
            zeile: "Gitter".into()
        }
    );
    assert_eq!(
        lesefehler(&STEG.replace("Bauart is Kasten", "h is Kasten")),
        LeseUrsache::KeineAuswahl { name: "h".into() }
    );
    assert!(matches!(
        lesefehler(&STEG.replace("Bauart is Kasten", "Bauart is")),
        LeseUrsache::BedingungUnlesbar { .. }
    ));
}

#[test]
fn fall_ueber_auswahl_im_baustein() {
    let text = "component Steg\nvariants Bauart\n    Kasten\n    Offen\n\
                port h [m] 0..\nquantity A [m] 0..\n\
                cases Form:\n  if Bauart is Kasten: A = 2*h\n  else: A = h\nend\n\
                quantity h [m] 0..\n\
                part s1: Steg (h = h)\npart s2: Steg (h = h)\n\
                point P: h = 1[m], s1.Bauart = Kasten, s2.Bauart = Offen\n";
    let modell = lies_modell(text).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["h"], &["s1.A", "s2.A"]);
    let l = loese(&f, &Belegung::aus_punkt(modell.punkt("P").unwrap())).unwrap();
    assert_eq!(l.wert(id(&modell, "s1.A")), Some(2.0));
    assert_eq!(l.wert(id(&modell, "s2.A")), Some(1.0));
}

// ---------------------------------------------------------------------------------------
// Teil 2, Abnahme 11: Stufentabelle mit Spalten am Getriebe

/// Linienlastfaktor des alten Rechengangs, gerade Zähne, für Q8, Q10, Q12.
fn linienlastfaktor(linienlast: f64, spalte: usize) -> f64 {
    let tabelle: [(f64, [f64; 3]); 8] = [
        (100.0, [2.95, 3.22, 3.37]),
        (200.0, [1.59, 1.67, 1.71]),
        (350.0, [1.0, 1.0, 1.0]),
        (500.0, [0.77, 0.73, 0.72]),
        (800.0, [0.56, 0.5, 0.47]),
        (1200.0, [0.45, 0.37, 0.33]),
        (1500.0, [0.4, 0.32, 0.27]),
        (2000.0, [0.35, 0.27, 0.22]),
    ];
    tabelle
        .iter()
        .find(|(grenze, _)| linienlast <= *grenze)
        .and_then(|(_, werte)| werte.get(spalte).copied())
        .unwrap()
}

#[test]
fn abnahme_11_stufentabelle_je_qualitaet() {
    let modell = lies_modell(GETRIEBE).unwrap();
    let qualitaet = auswahl(&modell, "Qualitaet");
    let Some(Inhalt::Faelle(faelle)) = modell
        .block(modell.block_id("Linienlastfaktor").unwrap())
        .map(wirknetz_kern::Block::inhalt)
    else {
        panic!("kein Fallblock");
    };
    let tabelle = faelle.stufentabelle().unwrap();
    assert_eq!(tabelle.spaltenzahl(), 3);
    let spalten = tabelle.spalten().unwrap();
    assert_eq!(spalten.auswahl, qualitaet);
    assert_eq!(spalten.zeilen, [0, 1, 2]);
    assert_eq!(tabelle.zeilen().len(), 8);
    assert_eq!(
        tabelle.zeilen()[0].werte,
        [2.95, 3.22, 3.37].map(wirknetz_kern::Ausdruck::Zahl)
    );
    assert_eq!(faelle.faelle().len(), 24);
    assert_eq!(faelle.faelle()[8].name(), "upto 100 (Q10)");

    // Mit Q10 dieselben Zahlen wie M12.
    let struktur = Struktur::neu(&modell);
    let (namen, b) = getriebe_punkt(&modell, &[]);
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let gesucht = ["KV", "sigH1", "linienlast", "v", "u", "z1"];
    let f = frage(&struktur, &bekannt, &gesucht[..5]);
    let l = loese(&f, &b).unwrap();
    let alt = lies_modell(include_str!(
        "../../pruefung/modelle/getriebestufe_tabellen.wn"
    ))
    .unwrap();
    let alt_struktur = Struktur::neu(&alt);
    let (alt_namen, alt_b) = getriebe_punkt(&alt, &[]);
    let alt_bekannt: Vec<&str> = alt_namen.iter().map(String::as_str).collect();
    let alt_f = frage(&alt_struktur, &alt_bekannt, &gesucht[..5]);
    let alt_l = loese(&alt_f, &alt_b).unwrap();
    for name in &gesucht[..5] {
        relativ(
            l.wert(id(&modell, name)).unwrap(),
            alt_l.wert(id(&alt, name)).unwrap(),
            1e-14,
            name,
        );
    }

    // Wahlwirkung von Q8 und Q12 auf KV gegen direkte Rechnung.
    let wert = |name: &str| l.wert(id(&modell, name)).unwrap();
    let (last, v, u, z1) = (wert("linienlast"), wert("v"), wert("u"), 21.0);
    let wirkungen = Wirkungen::aus(&l).unwrap();
    let wahl = wirkungen.wahlwirkung(qualitaet).unwrap();
    assert_eq!(wahl.wahl().zeile, 1);
    for (zeile, k) in [(0, 90.0), (2, 400.0)] {
        let direkt = 1.0
            + linienlastfaktor(last, zeile) * k * z1 * v * (u * u / (1.0 + u * u)).sqrt() * 1e-5;
        let ergebnis = wahl.zeile(zeile).unwrap().ergebnis().unwrap();
        relativ(
            ergebnis.wert(id(&modell, "KV")).unwrap(),
            direkt,
            1e-12,
            "KV",
        );
    }
}

#[test]
fn stufentabelle_je_auswahl_lesen() {
    // Lesefehler der Spalten.
    let tabelle_text = "quantity q [1] 0..\nquantity f [1] 0..\nvariants Q\n    A\n    B\n";
    for (zeilen, erwartet) in [
        (
            "  per: A\n  upto 1: 2\n",
            LeseUrsache::SpaltenUngleichAuswahl {
                auswahl: "Q".into(),
                spalten: "A".into(),
            },
        ),
        (
            "  per: A, C\n  upto 1: 2, 3\n",
            LeseUrsache::UnbekannteAuswahlzeile {
                auswahl: "Q".into(),
                zeile: "C".into(),
            },
        ),
        (
            "  per: A, B\n  upto 1: 2\n",
            LeseUrsache::StufenzeileUnvollstaendig {
                erwartet: 2,
                gelesen: 1,
            },
        ),
        (
            "  upto 1: 2, 3\n",
            LeseUrsache::JeZeileFehlt {
                auswahl: "Q".into(),
            },
        ),
    ] {
        let text = format!("{tabelle_text}steps S: f over q per Q\n{zeilen}");
        assert_eq!(lesefehler(&text), erwartet, "{zeilen}");
    }
    assert_eq!(
        lesefehler(&format!(
            "{tabelle_text}steps S: f over q per f\n  per: A, B\n"
        )),
        LeseUrsache::KeineAuswahl { name: "f".into() }
    );
    // Spalten in anderer Reihenfolge und sonst je Spalte.
    let modell = lies_modell(&format!(
        "{tabelle_text}steps S: f over q per Q\n  per: B, A\n  upto 1: 2, 3\n  else: 4, 5\n\
         point P: q = 2, Q = A\n"
    ))
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["q"], &["f"]);
    let mut b = Belegung::aus_punkt(modell.punkt("P").unwrap());
    let q = auswahl(&modell, "Q");
    for (zeile, q_wert, soll) in [(0, 2.0, 5.0), (1, 2.0, 4.0), (0, 0.5, 3.0), (1, 0.5, 2.0)] {
        b.waehle(q, zeile);
        b.setze(id(&modell, "q"), q_wert);
        relativ(
            loese(&f, &b).unwrap().wert(id(&modell, "f")).unwrap(),
            soll,
            1e-14,
            "f",
        );
    }
}

// ---------------------------------------------------------------------------------------
// Teil 2, Abnahmen 12 bis 14: Verlauf

#[test]
fn abnahme_12_verlauf_ueber_ganze_zahl() {
    use wirknetz_kern::{Ende, Kreuzung, Stelle, Verlaufsfrage, verlauf};
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = kran_frage(&struktur, &["eta_R"]);
    let (eta_r, n_r) = (id(&modell, "eta_R"), id(&modell, "n_R"));
    let b = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let v = verlauf(&f, &b, &Verlaufsfrage::neu(n_r)).unwrap();
    let xs: Vec<f64> = v
        .punkte()
        .iter()
        .map(wirknetz_kern::Verlaufspunkt::x)
        .collect();
    assert_eq!(xs, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    assert_eq!(v.ort_index(), 1);
    for p in v.punkte() {
        relativ(
            p.wert(eta_r).unwrap().wert(),
            kran_direkt(p.x(), 1.0).0,
            1e-9,
            "eta_R",
        );
        assert_eq!(p.stelle(), Stelle::Faktor(p.x() / 2.0));
    }
    // Keine Tragweite der Kurzform; der Bereich 1..8 beschneidet beide Seiten.
    assert!(v.tragweiten().is_empty());
    assert_eq!(v.ende_unten(), &Ende::BereichVonX);
    assert_eq!(v.ende_oben(), &Ende::BereichVonX);
    // Der Nachweis kippt zwischen n_R = 2 und n_R = 1.
    assert!(kran_direkt(1.0, 1.0).0 > 1.0);
    let u = &v.uebergaenge()[0];
    assert_eq!(
        u.unten(),
        Kreuzung::Zwischen {
            innen: Stelle::Faktor(1.0),
            aussen: Stelle::Faktor(0.5)
        }
    );
    assert_eq!(u.oben(), Kreuzung::KeinUebergangImVerlauf);

    // Mit weniger Punkten als Werten: ausgedünnt, der äußerste bleibt.
    let v = verlauf(&f, &b, &Verlaufsfrage::neu(n_r).mit_punkten(4)).unwrap();
    let xs: Vec<f64> = v
        .punkte()
        .iter()
        .map(wirknetz_kern::Verlaufspunkt::x)
        .collect();
    assert_eq!(xs.len(), 4);
    assert_eq!(xs.first(), Some(&1.0));
    assert_eq!(xs.last(), Some(&8.0));
    assert!(xs.contains(&2.0));
}

#[test]
fn abnahme_13_verlauf_ueber_auswahl() {
    use wirknetz_kern::wahlverlauf;
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = kran_frage(&struktur, &["eta_R", "K"]);
    let k = id(&modell, "K");
    let werkstoff = auswahl(&modell, "Werkstoff");
    let b = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let v = wahlverlauf(&f, &b, werkstoff).unwrap();
    assert_eq!(v.auswahl(), werkstoff);
    assert_eq!(v.ort_index(), 0);
    let zeilen: Vec<usize> = v
        .punkte()
        .iter()
        .map(wirknetz_kern::Wahlpunkt::zeile)
        .collect();
    assert_eq!(zeilen, [0, 1, 2]);
    for (p, preis) in v.punkte().iter().zip([1.0, 1.15, 1.35]) {
        relativ(
            p.ergebnis().unwrap().wert(k).unwrap(),
            kran_direkt(2.0, preis).1,
            1e-9,
            "K",
        );
    }
    // Eine Auswahl außerhalb des Ausschnitts wirkt nicht.
    let f = kran_frage(&struktur, &["eta_R"]);
    assert!(matches!(
        wahlverlauf(&f, &b, werkstoff),
        Err(wirknetz_kern::VerlaufFehler::KeinEinfluss { .. })
    ));
}

#[test]
fn abnahme_14_verlauf_ueber_stetige_groesse_wie_m12() {
    use wirknetz_kern::{Verlaufsfrage, verlauf};
    let neu = lies_modell(GETRIEBE).unwrap();
    let alt = lies_modell(include_str!(
        "../../pruefung/modelle/getriebestufe_tabellen.wn"
    ))
    .unwrap();
    let verlauf_von = |modell: &Modell| {
        let struktur = Struktur::neu(modell);
        let (namen, b) = getriebe_punkt(modell, &[]);
        let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
        let f = frage(&struktur, &bekannt, &["sigH1", "fF"]);
        verlauf(
            &f,
            &b,
            &Verlaufsfrage::neu(id(modell, "bw")).mit_faktoren(0.3, 3.0),
        )
        .unwrap()
    };
    let (v, w) = (verlauf_von(&neu), verlauf_von(&alt));
    assert_eq!(v.punkte().len(), w.punkte().len());
    for (p, q) in v.punkte().iter().zip(w.punkte()) {
        assert_eq!(p.stelle(), q.stelle());
        for (a, b) in p.werte().iter().zip(q.werte()) {
            relativ(a.wert(), b.wert(), 1e-12, "Wert am Punkt");
        }
    }
    assert_eq!(v.tragweiten().len(), w.tragweiten().len());
    // Dieselben Fallwechsel; im neuen Modell sind die Fälle von Q10 die Nummern 8 bis 15.
    assert_eq!(v.fallwechsel().len(), 2);
    for (a, b) in v.fallwechsel().iter().zip(w.fallwechsel()) {
        assert_eq!(a.stelle(), b.stelle());
        assert_eq!((a.von(), a.nach()), (b.von() + 8, b.nach() + 8));
        assert_eq!(
            (a.punkt_unten(), a.punkt_oben()),
            (b.punkt_unten(), b.punkt_oben())
        );
    }
}
