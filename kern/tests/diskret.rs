//! Abnahme M14 Teil 1: Zahlen aus einer Menge, Auswahl und Katalog.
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
const GETRIEBE: &str = include_str!("../../modelle/getriebestufe_diskret.wn");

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
        "groesse n [1] 1..8 ganz \"Zahl\"\n\
         groesse m [m] aus 0.002, 0.0025, 0.003 \"Modul\"\n\
         groesse s [Pa]\ngroesse p [1]\n\
         auswahl Qualitaet: Q8, Q10, Q12\n\
         katalog Werkstoff: s, p\n\
         \x20 S235: 235e6, 1.0\n\
         \x20 S355: 355e6, 2*0.575\n\
         punkt P: Qualitaet = Q10, Werkstoff = S355, n = 3\n",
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
    assert_eq!((bereich.untere(), bereich.obere()), (0.002, 0.003));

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
        modell_fehler("groesse m [m] aus 0.003, 0.002\n"),
        ModellFehler::ListeNichtSteigend { wert, vorher, .. } if wert == 0.002 && vorher == 0.003
    ));
    assert!(matches!(
        modell_fehler("groesse m [m] 0.001..0.0025 aus 0.002, 0.003\n"),
        ModellFehler::ListeAusserhalbBereich { wert, .. } if wert == 0.003
    ));
    assert_eq!(
        modell_fehler("groesse n [1] ganz\n"),
        ModellFehler::GanzOhneBereich {
            groesse: "n".into()
        }
    );
    assert_eq!(
        modell_fehler("groesse n [1] 1.2..1.8 ganz\n"),
        ModellFehler::MengeLeer {
            groesse: "n".into()
        }
    );
    assert!(matches!(
        lesefehler("groesse m [m] aus 0.002, x\n"),
        LeseUrsache::ListeUnlesbar { .. }
    ));
    assert_eq!(
        modell_fehler("auswahl Q: Q8, Q10, Q8\n"),
        ModellFehler::DoppelteZeile {
            auswahl: "Q".into(),
            zeile: "Q8".into()
        }
    );
    let fehler = lies_modell("groesse s [1]\nkatalog W: s\n  A: 1\n  A: 2\n").unwrap_err();
    assert_eq!(fehler.zeile, 4, "der Fehler gehört zur doppelten Zeile");
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Modell(ModellFehler::DoppelteZeile {
            auswahl: "W".into(),
            zeile: "A".into()
        })
    );
    let fehler = lies_modell("groesse s [1]\ngroesse p [1]\nkatalog W: s, p\n  A: 1, 2\n  B: 3\n")
        .unwrap_err();
    assert_eq!(fehler.zeile, 5);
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
        modell_fehler("groesse s [1]\nkatalog W: s\nblock X: s = 1\n"),
        ModellFehler::AuswahlOhneZeile { name: "W".into() }
    );
    assert_eq!(
        modell_fehler("groesse W [1]\nauswahl W: A, B\n"),
        ModellFehler::DoppelteAuswahl { name: "W".into() }
    );
    assert_eq!(
        lesefehler("auswahl Q: Q8, Q10\npunkt P: Q = Q9\n"),
        LeseUrsache::UnbekannteZeileImPunkt {
            auswahl: "Q".into(),
            zeile: "Q9".into()
        }
    );
}

// ---------------------------------------------------------------------------------------
// Abnahme 2 und 3: F = n*F1 mit n ganz 1..8

const KLEIN: &str = "groesse n [1] 1..8 ganz\ngroesse F1 [N]\ngroesse F [N]\n\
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
    relativ(l.wert(sig_y).unwrap(), 235e6, 1e-15, "sig_y");
    let gang = Rechengang::aus(&l);
    let Some(Schritt::Formel {
        ausdruck,
        gueltigkeit,
        ..
    }) = gang.schritt(sig_y)
    else {
        panic!("kein Formelschritt: {:?}", gang.schritt(sig_y));
    };
    assert_eq!(ausdruck, &wirknetz_kern::Ausdruck::Zahl(235e6));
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
        text.contains("sig_y = 235000000 (für die Wahl S235 (Werkstoff))"),
        "{text}"
    );
}

#[test]
fn eingesetzte_formel_erbt_die_wahl() {
    let modell = lies_modell(
        "groesse x [1]\ngroesse k [1]\ngroesse y [1]\nblock Y: y = k*x^2\n\
         katalog Sorte: k\n  A: 2\n  B: 3\npunkt P: Sorte = B\n",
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
    let alt = lies_modell(include_str!("../../modelle/getriebestufe_tabellen.wn")).unwrap();
    relativ(
        l.wert(sig).unwrap(),
        sig_h1(&alt, &bekannt, &getriebe_punkt(&alt, &[]).1).unwrap(),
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

const TRAEGER: &str = "baustein Traeger\n\
groesse M [N*m]\ngroesse W [m^3]\ngroesse sig_y [Pa]\ngroesse eta [1]\n\
katalog Werkstoff: sig_y\n  S235: 235e6\n  S355: 355e6\n\
block Auslastung: eta = M/(W*sig_y)\n\
ende\n";

#[test]
fn abnahme_8_baustein_mit_katalog() {
    let text = format!(
        "{TRAEGER}groesse M [N*m]\ngroesse W [m^3]\n\
         teil s1: Traeger (M = M, W = W)\nteil s2: Traeger (M = M, W = W)\n\
         punkt P: M = 1e5, W = 1e-3, s1.Werkstoff = S235, s2.Werkstoff = S355\n"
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
        "{TRAEGER}groesse M [N*m]\ngroesse W [m^3]\nauswahl Stahl: S235, S355\n\
         teil s1: Traeger (M = M, W = W, Werkstoff = Stahl)\n\
         punkt P: M = 1e5, W = 1e-3, Stahl = S355\n"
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
    for zeilen in ["S235, S460", "S355, S235"] {
        let text = format!(
            "{TRAEGER}groesse M [N*m]\ngroesse W [m^3]\nauswahl Stahl: {zeilen}\n\
             teil s1: Traeger (M = M, W = W, Werkstoff = Stahl)\n"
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
        "groesse n [1] 1..8 ganz\ngroesse c [1]\ngroesse F1 [N]\ngroesse F [N]\n\
         block Kraft: F = c*n*F1\n\
         daten Reihe: F1, F\nzeile Reihe: 1, 3.1\nzeile Reihe: 2, 6.2\nzeile Reihe: 3, 9.1\n",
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
    // Getriebe mit z1, z2 und m bekannt: Die Antwort löst nicht erneut, die Wirkungen je
    // Nachbar einmal.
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
    assert_eq!(wirkungen.schrittwirkungen().len(), 3, "z1, z2 und m");
    assert_eq!(
        loesungen_im_thread() - vorher,
        u64::try_from(nachbarn).unwrap(),
        "eine Lösung je Nachbar"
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
