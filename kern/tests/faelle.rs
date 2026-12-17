//! Abnahme M12 Teil 1: Fallblöcke, Stufentabellen, `min`, `max` und `abs`. Lesen, Lösen mit
//! dem Fall je Stand, Antwort mit aktivem Fall und bewerteten Vergleichen, Rechengang im Fall,
//! Bausteine, Zusatzblöcke und der Abgleich-Fehler.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::float_cmp,
    clippy::many_single_char_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen; exakte Grenzen"
)]

use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::{
    AbgleichFehler, Abgleichsfrage, AbstandErsterOrdnung, Antwort, Ausdruck, Belegung,
    Blockkennung, Blockname, Ende, Fallwahl, Frage, GepruefteFrage, GroesseId, Gueltigkeit,
    LeseUrsache, Loesung, Modell, Ort, RechenFehler, Rechengang, Rolle, Schritt, Struktur,
    Stufengrenze, Verlaufsfrage, Zusatzblock, Zustand, gleiche_ab, lies_modell, verlauf,
};

const TABELLEN: &str = include_str!("../../pruefung/modelle/getriebestufe_tabellen.wn");

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name} fehlt"))
}

fn block(modell: &Modell, name: &str) -> Blockkennung {
    Blockkennung::Modell(
        modell
            .block_id(name)
            .unwrap_or_else(|| panic!("Block {name} fehlt")),
    )
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() <= toleranz,
        "{was}: {ist:.15e} statt {soll:.15e}"
    );
}

fn frage<'m>(
    struktur: &Struktur<'m>,
    modell: &'m Modell,
    bekannt: &[&str],
    gesucht: &[&str],
) -> GepruefteFrage<'m> {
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

fn loese<'f, 'm>(
    frage: &'f GepruefteFrage<'m>,
    werte: &Belegung,
) -> Result<Loesung<'f, 'm>, RechenFehler> {
    Ort::neu(frage, werte)?.loese()
}

/// Werte des Punkts `AP2_Stufe1` mit Ersetzungen.
fn punkt(modell: &Modell, ersetzt: &[(&str, f64)]) -> Vec<(String, f64)> {
    let p = modell.punkt("AP2_Stufe1").unwrap();
    p.werte()
        .iter()
        .map(|(g, w)| {
            let name = modell.name(*g).unwrap();
            let wert = ersetzt
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(*w, |(_, w)| *w);
            (name.to_owned(), wert)
        })
        .collect()
}

/// Löst das Getriebe am Punkt mit Ersetzungen und gibt die gesuchten Werte, die Antwort und
/// den Fall der Stufentabelle zurück.
fn getriebe(ersetzt: &[(&str, f64)], gesucht: &[&str]) -> (Vec<f64>, Antwort, usize, String) {
    let modell = lies_modell(TABELLEN).unwrap();
    let struktur = Struktur::neu(&modell);
    let werte = punkt(&modell, ersetzt);
    let namen: Vec<&str> = werte.iter().map(|(n, _)| n.as_str()).collect();
    let f = frage(&struktur, &modell, &namen, gesucht);
    let b = belegung(
        &modell,
        &werte
            .iter()
            .map(|(n, w)| (n.as_str(), *w))
            .collect::<Vec<_>>(),
    );
    let l = loese(&f, &b).unwrap();
    let stufen = block(&modell, "Linienlastfaktor");
    let fall = l.fall(stufen).unwrap();
    let Some(wirknetz_kern::Inhalt::Faelle(faelle)) = modell
        .block(modell.block_id("Linienlastfaktor").unwrap())
        .map(wirknetz_kern::Block::inhalt)
    else {
        panic!("kein Fallblock");
    };
    let name = faelle.fall(fall).unwrap().name().to_owned();
    let werte = gesucht
        .iter()
        .map(|n| l.wert(id(&modell, n)).unwrap())
        .collect();
    (werte, Antwort::aus(&l).unwrap(), fall, name)
}

/// Linienlast am Punkt wie im alten Rechengang: `T*1e-3/(bw*d1)*KA`.
fn linienlast(t: f64, bw: f64) -> f64 {
    t * 1e-3 / (bw * 0.063) * 1.1
}

const T: f64 = 205.0593;
const BW: f64 = 0.035;

#[test]
fn abnahme_1_getriebe_ohne_fk() {
    let (werte, _, fall, name) = getriebe(&[], &["KV", "sigH1", "fK"]);
    relativ(werte[0], 1.2850, 1e-4, "KV");
    relativ(werte[1], 1221.78, 1e-4, "sigH1");
    relativ(werte[2], 290.58, 1e-12, "fK");
    assert_eq!((fall, name.as_str()), (1, "upto 200"));
}

#[test]
fn abnahme_2_antwort_mit_fall_und_vergleichen() {
    let modell = lies_modell(TABELLEN).unwrap();
    let (_, antwort, _, _) = getriebe(&[], &["KV", "sigH1"]);
    let stand = antwort
        .fallstand(block(&modell, "Linienlastfaktor"))
        .unwrap();
    assert_eq!(stand.aktiv(), 1);
    // Geprüft: der Vergleich von "bis 100" (verletzt) und von "bis 200" (erfüllt).
    let pruefungen = stand.pruefungen();
    assert_eq!(pruefungen.len(), 2);
    assert_eq!((pruefungen[0].fall(), pruefungen[0].vergleich()), (0, 0));
    assert_eq!((pruefungen[1].fall(), pruefungen[1].vergleich()), (1, 0));
    let last = linienlast(T, BW);
    for (pruefung, grenze, zustand) in [
        (&pruefungen[0], 100.0, Zustand::Verletzt),
        (&pruefungen[1], 200.0, Zustand::Erfuellt),
    ] {
        let bewertung = pruefung.bewertung().unwrap();
        assert_eq!(bewertung.zustand(), zustand);
        let reichweite = bewertung.auslastung().unwrap();
        relativ(reichweite.auslastung(), last / grenze, 1e-12, "Auslastung");
        // Grenzabstand über bw und T, gegen die direkte Rechnung: Die Linienlast ist
        // umgekehrt proportional zu bw und proportional zu T.
        for (name, soll) in [("bw", last / grenze), ("T", grenze / last)] {
            let abstand = reichweite.abstand(id(&modell, name)).unwrap();
            let AbstandErsterOrdnung::Faktor(faktor) = abstand.abstand() else {
                panic!("{name}: {:?}", abstand.abstand());
            };
            relativ(faktor, soll, 1e-9, name);
            let (t, bw) = if name == "T" {
                (T * faktor, BW)
            } else {
                (T, BW * faktor)
            };
            relativ(linienlast(t, bw), grenze, 1e-9, "Linienlast an der Grenze");
        }
    }
    // T wirkt auf KV nur über die Bedingung: keine Wirkung, aber ein Grenzabstand. Auf
    // sigH1 wirkt T über die Umfangskraft.
    let kv = antwort.ergebnis(id(&modell, "KV")).unwrap();
    assert!(kv.wirkung(id(&modell, "T")).is_none());
    assert!(kv.wirkung(id(&modell, "bw")).is_none());
    assert!(kv.wirkung(id(&modell, "K")).is_some());
    let sig = antwort.ergebnis(id(&modell, "sigH1")).unwrap();
    assert!(sig.wirkung(id(&modell, "T")).is_some());
}

#[test]
fn abnahme_3_sprung_an_der_linienlast_200() {
    // bw, bei dem die Linienlast genau 200 ist.
    let grenze = BW * linienlast(T, BW) / 200.0;
    let (unten, _, fall_unten, _) = getriebe(&[("bw", grenze * (1.0 + 1e-6))], &["fF", "KV"]);
    let (oben, _, fall_oben, name_oben) = getriebe(&[("bw", grenze * (1.0 - 1e-6))], &["fF", "KV"]);
    assert_eq!((fall_unten, fall_oben), (1, 2));
    assert_eq!(name_oben, "upto 350");
    assert_eq!((unten[0], oben[0]), (1.67, 1.0));
    // KV - 1 ist proportional zu fF.
    relativ((unten[1] - 1.0) / (oben[1] - 1.0), 1.67, 1e-12, "KV");
}

const EPS: &str = "quantity epsa [1] 0..\nquantity epsb [1] 0..\nquantity Yeps [1] 0..\n\
cases Y:\n  if epsb < 1: Yeps = 0.2 + 0.8/epsa\n  else: Yeps = 1/epsa\n";

#[test]
fn abnahme_4_kleiner_fallblock() {
    let modell = lies_modell(EPS).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &modell, &["epsa", "epsb"], &["Yeps"]);
    for (epsb, fall, soll) in [
        (0.5, 0, 0.2 + 0.8 / 1.6),
        (1.0, 1, 1.0 / 1.6),
        (1.2, 1, 1.0 / 1.6),
    ] {
        let l = loese(&f, &belegung(&modell, &[("epsa", 1.6), ("epsb", epsb)])).unwrap();
        assert_eq!(l.fall(block(&modell, "Y")), Some(fall), "epsb = {epsb}");
        relativ(l.wert(id(&modell, "Yeps")).unwrap(), soll, 1e-12, "Yeps");
        // epsb wirkt nur über die Bedingung.
        let antwort = Antwort::aus(&l).unwrap();
        let yeps = antwort.ergebnis(id(&modell, "Yeps")).unwrap();
        assert!(yeps.wirkung(id(&modell, "epsb")).is_none());
        assert!(yeps.wirkung(id(&modell, "epsa")).is_some());
        let stand = antwort.fallstand(block(&modell, "Y")).unwrap();
        assert_eq!(stand.pruefungen().len(), 1);
        let erfuellt = stand.pruefungen()[0].bewertung().unwrap().zustand() == Zustand::Erfuellt;
        assert_eq!(erfuellt, fall == 0, "epsb = {epsb}");
    }
}

const B: &str = "quantity x [1] 0..\nquantity y [1] 0..\nquantity s [1] 0..\n\
cases B:\n  if x < 2: y = x\n  else: y = 2*x - 2\nblock Summe: x + y = s\n";

#[test]
fn abnahme_5_fall_mit_unbekannter_in_der_bedingung() {
    let modell = lies_modell(B).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &modell, &["s"], &["x", "y"]);
    for (s, fall, x) in [(6.0, 1, 8.0 / 3.0), (3.0, 0, 1.5)] {
        let l = loese(&f, &belegung(&modell, &[("s", s)])).unwrap();
        assert_eq!(l.fall(block(&modell, "B")), Some(fall), "s = {s}");
        relativ(l.wert(id(&modell, "x")).unwrap(), x, 1e-12, "x");
        // Die Wirkung von s folgt dem aktiven Fall: x = s/3 + 2/3 oder x = s/2.
        let e = l.exponent(id(&modell, "x"), id(&modell, "s")).unwrap();
        let soll = if fall == 1 { s / 3.0 / x } else { 1.0 };
        relativ(e, soll, 1e-9, "Exponent");
        // Grenzabstand der Bedingung über s in erster Näherung: Auslastung x/2, fortgeschrieben
        // mit dem Exponenten von x über s. Genau wäre s = 4.
        let antwort = Antwort::aus(&l).unwrap();
        let stand = antwort.fallstand(block(&modell, "B")).unwrap();
        let abstand = stand.pruefungen()[0]
            .bewertung()
            .unwrap()
            .grenzabstaende()
            .iter()
            .find(|a| a.bekannt() == id(&modell, "s"))
            .unwrap()
            .abstand();
        let AbstandErsterOrdnung::Faktor(faktor) = abstand else {
            panic!("{abstand:?}");
        };
        relativ(faktor, (x / 2.0).powf(-1.0 / soll), 1e-9, "Faktor s");
    }
}

#[test]
fn abnahme_6_sprung_zwischen_faellen() {
    let modell = lies_modell(
        "quantity x [1] 0..20\nquantity y [1] -20..20\nquantity s [1] 0..\n\
         cases S:\n  if x < 1: y = 0\n  else: y = 10\nblock Summe: x + y = s\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &modell, &["s"], &["x"]);
    let fehler = loese(&f, &belegung(&modell, &[("s", 5.0)])).unwrap_err();
    let RechenFehler::Fallsprung { block, von, nach } = &fehler else {
        panic!("Fallsprung erwartet: {fehler}");
    };
    assert_eq!(block, &Blockname::Modell("S".into()));
    let mut faelle = [von.as_str(), nach.as_str()];
    faelle.sort_unstable();
    assert_eq!(faelle, ["else", "if x < 1"]);
    let text = fehler.to_string();
    assert!(text.contains('S') && text.contains("else") && text.contains("if x < 1"));
}

#[test]
fn abnahme_7_stufen_ohne_sonst_ueber_der_letzten_grenze() {
    let modell = lies_modell(
        "quantity q [1] 0..\nquantity f [1] 0..\nsteps F: f over q\n  upto 1: 2\n  upto 2: 3\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &modell, &["q"], &["f"]);
    let l = loese(&f, &belegung(&modell, &[("q", 2.0)])).unwrap();
    relativ(l.wert(id(&modell, "f")).unwrap(), 3.0, 1e-12, "f");
    let fehler = loese(&f, &belegung(&modell, &[("q", 2.5)])).unwrap_err();
    let RechenFehler::KeineLoesung { erster, .. } = &fehler else {
        panic!("{fehler}");
    };
    let RechenFehler::KeinFall {
        block,
        werte,
        mit_sonst,
    } = erster.as_ref()
    else {
        panic!("{erster}");
    };
    assert_eq!(block, &Blockname::Modell("F".into()));
    assert_eq!(werte, &[("q".to_owned(), 2.5)]);
    assert!(!mit_sonst);
}

#[test]
fn stufentabelle_erkennbar() {
    let modell = lies_modell(TABELLEN).unwrap();
    let Some(wirknetz_kern::Inhalt::Faelle(faelle)) = modell
        .block(modell.block_id("Linienlastfaktor").unwrap())
        .map(wirknetz_kern::Block::inhalt)
    else {
        panic!("kein Fallblock");
    };
    let tabelle = faelle.stufentabelle().unwrap();
    assert_eq!(tabelle.ziel(), id(&modell, "fF"));
    assert_eq!(tabelle.ueber(), id(&modell, "linienlast"));
    let grenzen: Vec<Stufengrenze> = tabelle.zeilen().iter().map(|z| z.grenze).collect();
    let werte: Vec<Ausdruck> = tabelle
        .zeilen()
        .iter()
        .map(|z| z.wert(0).unwrap().clone())
        .collect();
    assert_eq!(
        grenzen,
        [100.0, 200.0, 350.0, 500.0, 800.0, 1200.0, 1500.0, 2000.0].map(Stufengrenze::Bis)
    );
    assert_eq!(
        werte,
        [3.22, 1.67, 1.0, 0.73, 0.5, 0.37, 0.32, 0.27].map(Ausdruck::Zahl)
    );
    // Mit sonst, und ein von Hand geschriebener Fallblock gleicher Wirkung ist keine Tabelle.
    let modell = lies_modell(
        "quantity q [1] 0..\nquantity f [1] 0..\nsteps F: f over q\n  upto 1: 2\n  else: 3\n\
         cases G:\n  if q <= 1: f = 2\n  else: f = 3\n",
    )
    .unwrap();
    let inhalt = |name: &str| {
        modell
            .block(modell.block_id(name).unwrap())
            .unwrap()
            .inhalt()
    };
    let wirknetz_kern::Inhalt::Faelle(f) = inhalt("F") else {
        panic!();
    };
    let zeilen = f.stufentabelle().unwrap().zeilen();
    assert_eq!(zeilen[1].grenze, Stufengrenze::Sonst);
    let wirknetz_kern::Inhalt::Faelle(g) = inhalt("G") else {
        panic!();
    };
    assert!(g.stufentabelle().is_none());
    for (a, b) in f.faelle().iter().zip(g.faelle()) {
        assert_eq!(
            (a.bedingung(), a.links(), a.rechts()),
            (b.bedingung(), b.links(), b.rechts())
        );
    }
}

#[test]
fn kein_fall_ueber_der_letzten_stufe() {
    // Linienlast 2500: oberhalb der letzten Grenze 2000, die Tabelle hat kein sonst.
    let bw = BW * linienlast(T, BW) / 2500.0;
    let modell = lies_modell(TABELLEN).unwrap();
    let struktur = Struktur::neu(&modell);
    let werte = punkt(&modell, &[("bw", bw)]);
    let namen: Vec<&str> = werte.iter().map(|(n, _)| n.as_str()).collect();
    let f = frage(&struktur, &modell, &namen, &["sigH1"]);
    let b = belegung(
        &modell,
        &werte
            .iter()
            .map(|(n, w)| (n.as_str(), *w))
            .collect::<Vec<_>>(),
    );
    let pruefe = |fehler: &RechenFehler, last: f64| {
        let RechenFehler::KeineLoesung { erster, .. } = fehler else {
            panic!("{fehler}");
        };
        let RechenFehler::KeinFall {
            block,
            werte,
            mit_sonst,
        } = erster.as_ref()
        else {
            panic!("{erster}");
        };
        assert_eq!(block, &Blockname::Modell("Linienlastfaktor".into()));
        assert!(!mit_sonst);
        let [(name, wert)] = werte.as_slice() else {
            panic!("{werte:?}");
        };
        assert_eq!(name, "linienlast");
        relativ(*wert, last, 1e-9, "Linienlast");
    };
    pruefe(&loese(&f, &b).unwrap_err(), 2500.0);
    // Als Ende im Verlauf: bw vom Ort aus kleiner, bis die Linienlast 2000 übersteigt.
    let am_ort = belegung(
        &modell,
        &punkt(&modell, &[])
            .iter()
            .map(|(n, w)| (n.as_str(), *w))
            .collect::<Vec<_>>(),
    );
    let v = verlauf(
        &f,
        &am_ort,
        &Verlaufsfrage::neu(id(&modell, "bw")).mit_faktoren(0.03, 1.0),
    )
    .unwrap();
    let Ende::NichtLoesbar {
        fehler, erreicht, ..
    } = v.ende_unten()
    else {
        panic!("{:?}", v.ende_unten());
    };
    let grenze = linienlast(T, BW) / 2000.0;
    relativ(erreicht.faktor().unwrap(), grenze, 1e-3, "erreicht");
    let RechenFehler::KeineLoesung { erster, .. } = fehler else {
        panic!("{fehler}");
    };
    let RechenFehler::KeinFall { werte, .. } = erster.as_ref() else {
        panic!("{erster}");
    };
    assert!(werte[0].1 > 2000.0, "{werte:?}");
}

/// Wert und Steigung `dy/da` von `y = formel(a, b)` an einer Stelle.
fn wert_und_steigung(modell: &Modell, a: f64, b: f64) -> (f64, f64) {
    let struktur = Struktur::neu(modell);
    let f = frage(&struktur, modell, &["a", "b"], &["y"]);
    let l = loese(&f, &belegung(modell, &[("a", a), ("b", b)])).unwrap();
    let y = id(modell, "y");
    (
        l.wert(y).unwrap(),
        l.einfluss(y, id(modell, "a")).unwrap().wert(),
    )
}

#[test]
fn abnahme_8_min_max_abs_am_knick() {
    for (formel, knick, links, rechts) in [
        ("max(a, b)", 1.0, 0.0, 1.0),
        ("min(a, b)", 1.0, 1.0, 0.0),
        ("abs(a - b)", 1.0, -1.0, 1.0),
        ("3*max(2*a, b) - min(a, -a)", 0.5, 1.0, 7.0),
    ] {
        let modell = lies_modell(&format!(
            "quantity a [1] -10..10\nquantity b [1] -10..10\nquantity y [1] -100..100\n\
             block Y: y = {formel}\n"
        ))
        .unwrap();
        for (a, steigung) in [(knick - 0.25, links), (knick + 0.25, rechts)] {
            let (wert, ableitung) = wert_und_steigung(&modell, a, 1.0);
            let h = 1e-6;
            let (oben, _) = wert_und_steigung(&modell, a + h, 1.0);
            let (unten, _) = wert_und_steigung(&modell, a - h, 1.0);
            let quotient = (oben - unten) / (2.0 * h);
            assert!(
                (ableitung - steigung).abs() < 1e-12 && (quotient - steigung).abs() < 1e-6,
                "{formel} bei a = {a}: {ableitung} und {quotient} statt {steigung}"
            );
            assert!(wert.is_finite());
        }
    }
    // Werte an einer Stelle.
    let modell = lies_modell(
        "quantity a [1] -10..10\nquantity b [1] -10..10\nquantity y [1] -100..100\n\
         block Y: y = max(a, b) + 10*min(a, b) + 100*abs(a)\n",
    )
    .unwrap();
    let (wert, _) = wert_und_steigung(&modell, -0.5, 0.25);
    relativ(wert, 0.25 - 5.0 + 50.0, 1e-12, "y");
}

#[test]
fn abnahme_9_rechengang_im_fall() {
    let modell = lies_modell(TABELLEN).unwrap();
    let struktur = Struktur::neu(&modell);
    let werte = punkt(&modell, &[]);
    let namen: Vec<&str> = werte.iter().map(|(n, _)| n.as_str()).collect();
    let f = frage(&struktur, &modell, &namen, &["KV"]);
    let b = belegung(
        &modell,
        &werte
            .iter()
            .map(|(n, w)| (n.as_str(), *w))
            .collect::<Vec<_>>(),
    );
    let l = loese(&f, &b).unwrap();
    let gang = Rechengang::aus(&l);
    let stufen = block(&modell, "Linienlastfaktor");
    let im_fall = Gueltigkeit::ImFall {
        faelle: vec![Fallwahl {
            block: stufen,
            fall: 1,
        }],
        segmente: Vec::new(),
        ast_des_orts: false,
    };
    let Some(Schritt::Formel {
        ausdruck,
        gueltigkeit,
        ..
    }) = gang.schritt(id(&modell, "fF"))
    else {
        panic!("fF ist keine Formel");
    };
    assert_eq!(gueltigkeit, &im_fall);
    assert_eq!(ausdruck, &wirknetz_kern::Ausdruck::Zahl(1.67));
    let text = gang.text(&f);
    assert!(text.contains("fF = 1.67 (im Fall upto 200"), "{text}");
    // Die eingesetzte Formel von KV erbt den Fall.
    let Some(wirknetz_kern::Eingesetzt::Geschlossen { gueltigkeit, .. }) =
        gang.eingesetzt(id(&modell, "KV"))
    else {
        panic!("KV nicht geschlossen");
    };
    assert_eq!(gueltigkeit, im_fall);
}

#[test]
fn abnahme_10_lesefehler() {
    let kopf = "quantity x [1] 0..\nquantity y [1] 0..\n";
    for (text, zeile, pruefe) in [
        (
            "cases F:\n  else: y = 1\n  if x < 1: y = 2\n",
            4,
            &(|u: &LeseUrsache| matches!(u, LeseUrsache::SonstNichtZuletzt))
                as &dyn Fn(&LeseUrsache) -> bool,
        ),
        (
            "cases F:\n",
            3,
            &|u: &LeseUrsache| matches!(u, LeseUrsache::FallblockLeer { name } if name == "F"),
        ),
        (
            "steps F: y over x\n  upto 2: 1\n  upto 2: 3\n",
            5,
            &|u: &LeseUrsache| matches!(u, LeseUrsache::StufenNichtSteigend { grenze, vorher } if *grenze == 2.0 && *vorher == 2.0),
        ),
        ("cases F:\n  if x = 1: y = 2\n", 4, &|u: &LeseUrsache| {
            matches!(u, LeseUrsache::BedingungUnlesbar { .. })
        }),
        (
            "cases F:\n  if x < 1 or x > 2: y = 2\n",
            4,
            &|u: &LeseUrsache| matches!(u, LeseUrsache::BedingungUnlesbar { .. }),
        ),
        ("cases F:\n  if x < 1: y <= 2\n", 4, &|u: &LeseUrsache| {
            matches!(u, LeseUrsache::FallOhneGleichung { .. })
        }),
        ("if x < 1: y = 2\n", 3, &|u: &LeseUrsache| {
            matches!(u, LeseUrsache::FallzeileOhneBlock { .. })
        }),
        ("cases F:\n  upto 1: 2\n", 3, &|u: &LeseUrsache| {
            matches!(u, LeseUrsache::FallblockLeer { .. })
        }),
        (
            "cases F:\n  else: y = 1\n  upto 1: 2\n",
            5,
            &|u: &LeseUrsache| matches!(u, LeseUrsache::FallzeileOhneBlock { .. }),
        ),
    ] {
        let fehler = lies_modell(&format!("{kopf}{text}")).unwrap_err();
        assert_eq!(fehler.stelle.zeile, zeile, "{text}: {fehler}");
        assert!(pruefe(&fehler.ursache), "{text}: {fehler}");
    }
    // Ein `sonst` mitten in einer Stufentabelle; Bedingungen mit `und`, `>=` und `>`.
    let fehler = lies_modell(&format!(
        "{kopf}steps F: y over x\n  upto 1: 1\n  else: 2\n  upto 3: 3\n"
    ))
    .unwrap_err();
    assert_eq!(
        (fehler.stelle.zeile, &fehler.ursache),
        (5, &LeseUrsache::SonstNichtZuletzt)
    );
    let modell = lies_modell(&format!(
        "{kopf}quantity z [1] 0..\ncases F:\n  if x >= 1 and x*2 > z: y = 2\n  else: y = 3\n"
    ))
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &modell, &["x", "z"], &["y"]);
    for (x, z, y) in [(1.0, 1.0, 2.0), (1.0, 2.0, 3.0), (0.5, 0.1, 3.0)] {
        let l = loese(&f, &belegung(&modell, &[("x", x), ("z", z)])).unwrap();
        relativ(l.wert(id(&modell, "y")).unwrap(), y, 1e-12, "y");
    }
}

#[test]
fn abnahme_11_baustein_zusatzblock_und_abgleich() {
    // Fallblock in einem Baustein.
    let modell = lies_modell(
        "component Stufe\n  port q [1] 0..\n  port f [1] 0..\n  steps F: f over q\n    upto 1: 2\n    else: 3\nend\n\
         quantity a [1] 0..\nquantity b [1] 0..\npart s1: Stufe (q = a, f = b)\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &modell, &["a"], &["b"]);
    for (a, b) in [(0.5, 2.0), (2.0, 3.0)] {
        let l = loese(&f, &belegung(&modell, &[("a", a)])).unwrap();
        relativ(l.wert(id(&modell, "b")).unwrap(), b, 1e-12, "b");
        assert!(l.fall(block(&modell, "s1.F")).is_some());
    }

    // Fallblock als Zusatzblock.
    let modell = lies_modell("quantity x [1] 0..\nquantity y [1] 0..\n").unwrap();
    let zusatz =
        Zusatzblock::lies(&modell, "cases Z:\n  if x < 1: y = 2*x\n  else: y = x").unwrap();
    assert!(zusatz.als_modellzeile().starts_with("cases Z:"));
    let struktur = Struktur::neu(&modell);
    let roh = Frage::aus_namen(&modell, &["x"], &["y"])
        .unwrap()
        .mit_zusatzbloecken(vec![zusatz])
        .unwrap();
    let f = struktur.pruefe(&roh).unwrap();
    for (x, y) in [(0.5, 1.0), (3.0, 3.0)] {
        let l = loese(&f, &belegung(&modell, &[("x", x)])).unwrap();
        relativ(l.wert(id(&modell, "y")).unwrap(), y, 1e-12, "y");
        let antwort = Antwort::aus(&l).unwrap();
        assert_eq!(antwort.faelle().len(), 1);
    }

    // Der Abgleich nimmt keine Fallblöcke.
    let modell = lies_modell(
        "quantity e [1] 0..\nquantity g [1] 0..\nquantity c [1] 0..\n\
         cases G:\n  if e < 1: g = c*e\n  else: g = c\n\
         data D: e, g\nrow D: 0.5, 1\nrow D: 2, 2\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let rollen = [("e", Rolle::Eingestellt), ("g", Rolle::Gemessen)];
    let frage = Abgleichsfrage::aus_namen(&modell, "D", &rollen, &[], &[("c", 1.0)]).unwrap();
    let fehler = gleiche_ab(&struktur, &frage).unwrap_err();
    assert_eq!(
        fehler,
        AbgleichFehler::FallblockNochNicht {
            bloecke: vec![Blockname::Modell("G".into())]
        }
    );
}

/// Kette `y_i = 2*y_(i-1) - y_(i-1)/2 ...` ohne Fallblock: `y_i^2 = y_(i-1)`.
fn kette(anzahl: usize) -> String {
    let mut text = String::from("quantity y0 [1] 0..\n");
    for i in 1..=anzahl {
        let _ = writeln!(text, "quantity y{i} [1]\nblock R{i}: y{i}^2 = y{}", i - 1);
    }
    text
}

#[test]
fn abnahme_12_kette_ohne_fallblock() {
    // Im Debug-Bau nur ein Zehntel. Die Zeit vergleicht der PR-Text mit main.
    const ANZAHL: usize = if cfg!(debug_assertions) {
        10_000
    } else {
        100_000
    };
    let modell = lies_modell(&kette(ANZAHL)).unwrap();
    let ende = format!("y{ANZAHL}");
    let mut zeiten = Vec::new();
    for _ in 0..15 {
        let t = Instant::now();
        let struktur = Struktur::neu(&modell);
        let f = frage(&struktur, &modell, &["y0"], &[&ende]);
        let l = loese(&f, &belegung(&modell, &[("y0", 2.0)])).unwrap();
        zeiten.push(t.elapsed());
        relativ(
            l.wert(id(&modell, &ende)).unwrap(),
            2.0_f64.powf(0.5_f64.powi(i32::try_from(ANZAHL).unwrap())),
            1e-12,
            "Ende",
        );
    }
    zeiten.sort_unstable();
    println!(
        "Kette mit {ANZAHL} Blöcken ohne Fallblock: Struktur, Prüfen und Lösen \
         bestenfalls {:.2?}, im Median {:.2?} (15 Läufe)",
        zeiten[0], zeiten[7]
    );
}
