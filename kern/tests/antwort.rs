//! Abnahme M3: Antwort in fester Gestalt (Ergebnis, Waage, Stützen, Reichweite) am
//! Messgerät mit Nachweisen. Toleranz 0,01, sofern nicht anders genannt.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;

use wirknetz_kern::{
    AbstandErsterOrdnung, Antwort, Belegung, Frage, GepruefteFrage, GroesseId, Modell,
    NachweisFehler, Ort, Reichweite, Richtung, Struktur, StrukturFehler, Zustand, lies_modell,
};

const MODELL: &str = include_str!("../../modelle/messgeraet_nachweise.wn");

const BEKANNT_A: [&str; 9] = ["S", "L", "c", "b", "h", "E", "rho", "sig_zul", "b_min"];
const BEKANNT_B: [&str; 8] = ["S", "L", "c", "E", "rho", "eps", "N", "b_min"];

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist:+.4} statt {soll:+.4}"
    );
}

fn frage<'m>(
    struktur: &Struktur<'m>,
    bekannt: &[&str],
    gesucht: &[&str],
    nachweise: &[&str],
) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    let frage = Frage::aus_namen(modell, bekannt, gesucht)
        .unwrap()
        .mit_nachweisen_aus_namen(modell, nachweise)
        .unwrap();
    struktur.pruefe(&frage).unwrap()
}

/// Startwerte der Unbekannten grob wie im Python-Skript.
fn startwerte(modell: &Modell) -> Belegung {
    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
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
    belegung
}

fn antwort(frage: &GepruefteFrage<'_>, belegung: &Belegung) -> (Antwort, Belegung) {
    let loesung = Ort::neu(frage, belegung).unwrap().loese().unwrap();
    (Antwort::aus(&loesung).unwrap(), loesung.belegung())
}

fn reichweite<'a>(modell: &Modell, antwort: &'a Antwort, block: &str) -> &'a Reichweite {
    antwort
        .nachweis(modell.block_id(block).unwrap())
        .unwrap()
        .bewertung()
        .unwrap()
        .auslastung()
        .unwrap()
}

fn faktor(modell: &Modell, r: &Reichweite, ueber: &str) -> f64 {
    match r.abstand(id(modell, ueber)).unwrap().abstand() {
        AbstandErsterOrdnung::Faktor(f) => f,
        anders => panic!("Faktor über {ueber} erwartet, nicht {anders:?}"),
    }
}

/// Waage als (Blockname, Beitrag), wie sie die Antwort liefert.
fn waage(modell: &Modell, antwort: &Antwort, gesucht: &str, ueber: &str) -> Vec<(String, f64)> {
    antwort
        .ergebnis(id(modell, gesucht))
        .unwrap()
        .wirkung(id(modell, ueber))
        .unwrap()
        .waage()
        .iter()
        .map(|b| {
            let wirknetz_kern::Blockkennung::Modell(block) = b.block() else {
                panic!("Zusatzblock in der Waage")
            };
            (modell.block(block).unwrap().name().to_owned(), b.wert())
        })
        .collect()
}

/// Prüft die Waage: genannte Blöcke mit Sollwert, alle übrigen höchstens 1e-9.
fn pruefe_waage(
    modell: &Modell,
    antwort: &Antwort,
    gesucht: &str,
    ueber: &str,
    soll: &[(&str, f64)],
) {
    let ist = waage(modell, antwort, gesucht, ueber);
    for (block, wert) in &ist {
        match soll.iter().find(|(b, _)| b == block) {
            Some((_, s)) => nahe(*wert, *s, 0.01, &format!("{gesucht} over {ueber}, {block}")),
            None => assert!(
                wert.abs() <= 1e-9,
                "{gesucht} over {ueber}: unerwarteter Beitrag {block} {wert}"
            ),
        }
    }
    for (block, _) in soll {
        assert!(
            ist.iter().any(|(b, _)| b == block),
            "{gesucht} over {ueber}: {block} fehlt in {ist:?}"
        );
    }
}

/// Jede Waage summiert sich auf ihren Exponenten.
fn pruefe_summen(antwort: &Antwort) {
    for ergebnis in antwort.ergebnisse() {
        for wirkung in ergebnis.wirkungen() {
            let summe: f64 = wirkung
                .waage()
                .iter()
                .map(wirknetz_kern::Beitrag::wert)
                .sum();
            let exponent = wirkung.einfluss().wert();
            assert!(
                (summe - exponent).abs() <= 1e-9,
                "Waage {summe} statt Exponent {exponent}"
            );
            let betraege: Vec<f64> = wirkung.waage().iter().map(|b| b.wert().abs()).collect();
            assert!(betraege.windows(2).all(|w| w[0] >= w[1]), "{betraege:?}");
        }
    }
}

#[test]
fn frage_a_antwort() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage(&struktur, &BEKANNT_A, &["eps", "N"], &["Spannungsnachweis"]);
    let (antwort, _) = antwort(&frage, &startwerte(&modell));
    pruefe_summen(&antwort);

    // Waage.
    pruefe_waage(
        &modell,
        &antwort,
        "eps",
        "h",
        &[("Widerstandsmoment", -2.00), ("Flaechenmoment", 0.15)],
    );
    let eps = antwort.ergebnis(id(&modell, "eps")).unwrap();
    let ueber_h = eps.wirkung(id(&modell, "h")).unwrap();
    nahe(ueber_h.einfluss().wert(), -1.85, 0.01, "eps über h");
    assert_eq!(ueber_h.einfluss().richtung(), Richtung::Faellt);
    pruefe_waage(
        &modell,
        &antwort,
        "eps",
        "b",
        &[("Widerstandsmoment", -1.00), ("Flaechenmoment", 0.05)],
    );
    pruefe_waage(&modell, &antwort, "N", "h", &[("Flaechenmoment", -2.85)]);

    // Stützen von eps: h, c, dann S, b, E gleichauf (Reihenfolge offen), dann L.
    let stuetzen: Vec<(String, f64)> = antwort
        .stuetzen_von(id(&modell, "eps"))
        .unwrap()
        .liste()
        .iter()
        .map(|s| {
            assert!(s.unschaerfe().is_none());
            (
                modell.name(s.bekannt()).unwrap().to_owned(),
                s.einfluss().wert(),
            )
        })
        .collect();
    let namen: Vec<&str> = stuetzen.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(&namen[..2], &["h", "c"], "{stuetzen:?}");
    let mut gruppe = namen[2..5].to_vec();
    gruppe.sort_unstable();
    assert_eq!(gruppe, vec!["E", "S", "b"], "{stuetzen:?}");
    for (_, e) in &stuetzen[2..5] {
        nahe(e.abs(), 0.95, 0.01, "Gruppe S, b, E");
    }
    assert_eq!(namen[5], "L", "{stuetzen:?}");
    // Dünn: sig_zul und b_min wirken nicht auf eps und fehlen.
    assert_eq!(namen.len(), 6, "{stuetzen:?}");
    assert!(eps.wirkung(id(&modell, "sig_zul")).is_none());

    // Spannungsnachweis.
    let r = reichweite(&modell, &antwort, "Spannungsnachweis");
    nahe(r.auslastung(), 0.844, 0.01, "eta");
    assert_eq!(r.zustand(), Zustand::Erfuellt);
    nahe(faktor(&modell, r, "S"), 1.195, 0.01, "Faktor S");
    nahe(faktor(&modell, r, "h"), 0.912, 0.01, "Faktor h");
    // sig_zul wirkt direkt als Port, b_min gar nicht.
    nahe(
        r.abstand(id(&modell, "sig_zul")).unwrap().einfluss().wert(),
        -1.0,
        1e-12,
        "eta über sig_zul",
    );
    assert!(r.abstand(id(&modell, "b_min")).is_none());
}

#[test]
fn frage_a_gegenprobe_ueber_s() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage(&struktur, &BEKANNT_A, &["eps"], &["Spannungsnachweis"]);
    let start = startwerte(&modell);
    let (antwort, geloest) = antwort(&frage, &start);
    let f = faktor(
        &modell,
        reichweite(&modell, &antwort, "Spannungsnachweis"),
        "S",
    );
    let mut neu = geloest.clone();
    let s = id(&modell, "S");
    neu.setze(s, start.wert(s).unwrap() * f);
    let (antwort, _) = self::antwort(&frage, &neu);
    let eta = reichweite(&modell, &antwort, "Spannungsnachweis").auslastung();
    assert!((0.97..=1.03).contains(&eta), "eta = {eta}");
}

fn frage_b_start(modell: &Modell) -> Belegung {
    let struktur = Struktur::neu(modell);
    let a = frage(&struktur, &BEKANNT_A, &["eps", "N"], &[]);
    let (_, mut belegung) = antwort(&a, &startwerte(modell));
    for (name, wert) in [("eps", 1e-3), ("N", 0.05), ("b_min", 0.030)] {
        belegung.setze(id(modell, name), wert);
    }
    for g in ["S", "L", "c", "E", "rho"] {
        let bezug = modell.punkt("Bezug").unwrap();
        let wert = Belegung::aus_punkt(bezug).wert(id(modell, g)).unwrap();
        belegung.setze(id(modell, g), wert);
    }
    belegung
}

#[test]
fn frage_b_antwort_und_gegenprobe() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage(&struktur, &BEKANNT_B, &["b", "h"], &["Mindestbreite"]);
    let start = frage_b_start(&modell);
    let (antwort, geloest) = antwort(&frage, &start);
    pruefe_summen(&antwort);
    let r = reichweite(&modell, &antwort, "Mindestbreite");
    nahe(r.auslastung(), 0.398, 0.01, "eta");
    assert_eq!(r.zustand(), Zustand::Erfuellt);
    nahe(faktor(&modell, r, "L"), 1.26, 0.01, "Faktor L");
    nahe(faktor(&modell, r, "c"), 0.733, 0.01, "Faktor c");
    nahe(faktor(&modell, r, "eps"), 1.36, 0.01, "Faktor eps");
    // b_min ist selbst Port: Exponent 1, Faktor 1/eta.
    let b_min = r.abstand(id(&modell, "b_min")).unwrap();
    nahe(b_min.einfluss().wert(), 1.0, 1e-12, "eta über b_min");

    // Gegenprobe über L.
    let f = faktor(&modell, r, "L");
    let mut neu = geloest;
    let l = id(&modell, "L");
    neu.setze(l, start.wert(l).unwrap() * f);
    let (antwort, _) = self::antwort(&frage, &neu);
    let eta = reichweite(&modell, &antwort, "Mindestbreite").auslastung();
    assert!((0.97..=1.03).contains(&eta), "eta = {eta}");
}

/// Dieselbe Gleichung in zwei Schreibweisen: gleiche Beiträge, unabhängig von der
/// Zeilenskalierung des Lösers.
#[test]
fn waage_haengt_nicht_von_der_schreibweise_ab() {
    let mut beitraege = Vec::new();
    for gleichung in ["W = b*h^2/6", "6*W - b*h^2 = 0", "W*1e9 = b*h^2/6*1e9"] {
        let text = format!(
            "quantity W [1] 0..\nquantity b [1] 0..\nquantity h [1] 0..\nquantity z [1] 0..\n\
             block Moment: {gleichung}\nblock Ziel: z = 3/W + W\n"
        );
        let modell = lies_modell(&text).unwrap();
        let struktur = Struktur::neu(&modell);
        let frage = frage(&struktur, &["b", "h"], &["z"], &[]);
        let mut belegung = Belegung::neu();
        for (name, wert) in [("b", 0.5), ("h", 0.3), ("W", 1.0), ("z", 1.0)] {
            belegung.setze(id(&modell, name), wert);
        }
        let (antwort, _) = antwort(&frage, &belegung);
        pruefe_summen(&antwort);
        let w = waage(&modell, &antwort, "z", "h");
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].0, "Moment");
        beitraege.push(w[0].1);
    }
    for b in &beitraege[1..] {
        assert!((b - beitraege[0]).abs() <= 1e-12, "{beitraege:?}");
    }
}

#[test]
fn nachweis_muss_ungleichung_sein() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let gleichung = Frage::aus_namen(&modell, &BEKANNT_A, &["eps"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &["Widerstandsmoment"])
        .unwrap();
    assert_eq!(
        struktur.pruefe(&gleichung).unwrap_err(),
        StrukturFehler::KeineUngleichung {
            block: wirknetz_kern::Blockname::Modell("Widerstandsmoment".to_owned())
        }
    );
    assert_eq!(
        Frage::aus_namen(&modell, &BEKANNT_A, &["eps"])
            .unwrap()
            .mit_nachweisen_aus_namen(&modell, &["Gibtsnicht"])
            .unwrap_err(),
        StrukturFehler::UnbekannterBlock {
            name: "Gibtsnicht".to_owned()
        }
    );
}

#[test]
fn nachweis_bringt_seine_ports_in_den_ausschnitt() {
    // Gesucht nur N; der Spannungsnachweis braucht eps, das dadurch mitgelöst wird.
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage(&struktur, &BEKANNT_A, &["N"], &["Spannungsnachweis"]);
    assert_eq!(frage.gesucht(), &[id(&modell, "N")]);
    assert!(frage.ziele().contains(&id(&modell, "eps")));
    let (antwort, _) = antwort(&frage, &startwerte(&modell));
    assert_eq!(antwort.ergebnisse().len(), 1);
    let r = reichweite(&modell, &antwort, "Spannungsnachweis");
    nahe(r.auslastung(), 0.844, 0.01, "eta");
}

#[test]
fn seite_mit_differenz_ist_ein_abstand() {
    let modell = lies_modell(
        "quantity x [1] 0..\nquantity k [1] 0..\nblock A: x = 2*k\n\
         block Unsinn: x - 3*k <= k\nblock Gut: x <= 4*k\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage(&struktur, &["k"], &["x"], &["Unsinn", "Gut"]);
    let mut belegung = Belegung::neu();
    belegung.setze(id(&modell, "k"), 1.0);
    belegung.setze(id(&modell, "x"), 1.0);
    let (antwort, _) = antwort(&frage, &belegung);
    let unsinn = antwort
        .nachweis(modell.block_id("Unsinn").unwrap())
        .unwrap()
        .bewertung();
    // Eine Seite mit Differenz ist nicht nach ihrer Bauart positiv: Abstand statt
    // Auslastung, auch wenn alle Größen positiv sind.
    let Ok(wirknetz_kern::Bewertung::Abstand(spielraum)) = unsinn else {
        panic!("Abstand erwartet, nicht {unsinn:?}");
    };
    assert!((spielraum.links() + 1.0).abs() < 1e-12);
    let gut = reichweite(&modell, &antwort, "Gut");
    nahe(gut.auslastung(), 0.5, 1e-12, "eta");
    // x = 2k, eta = x / 4k hängt nicht von k ab.
    let k = gut.abstand(id(&modell, "k")).unwrap();
    assert_eq!(k.einfluss().richtung(), Richtung::KeinEinfluss);
    assert_eq!(k.abstand(), AbstandErsterOrdnung::KeinEinfluss);
    assert_eq!(
        antwort.ergebnisse()[0].wirkungen()[0].einfluss().richtung(),
        Richtung::Steigt
    );
}

#[test]
fn verletzter_nachweis() {
    let modell =
        lies_modell("quantity x [1] 0..\nquantity k [1] 0..\nblock A: x = k^2\nblock Grenze: x <= 3\n")
            .unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage(&struktur, &["k"], &["x"], &["Grenze"]);
    let mut belegung = Belegung::neu();
    belegung.setze(id(&modell, "k"), 2.0);
    belegung.setze(id(&modell, "x"), 1.0);
    let (antwort, _) = antwort(&frage, &belegung);
    let r = reichweite(&modell, &antwort, "Grenze");
    assert_eq!(r.zustand(), Zustand::Verletzt);
    nahe(r.auslastung(), 4.0 / 3.0, 1e-12, "eta");
    // eta = k^2/3: Faktor sqrt(3/4) exakt, da der Exponent konstant ist.
    nahe(
        faktor(&modell, r, "k"),
        (0.75_f64).sqrt(),
        1e-12,
        "Faktor k",
    );
}

/// Kette `x0 = k`, `x_i = 1.001 * x_(i-1)`: Antwort für das letzte Glied.
#[test]
fn antwort_fuer_lange_kette() {
    let mut zeiten = Vec::new();
    for glieder in [999_usize, 99_999] {
        let mut text = String::from("quantity k [1] 0..\nquantity x0 [1] 0..\nblock K: x0 = k\n");
        for i in 1..=glieder {
            let p = i - 1;
            writeln!(text, "quantity x{i} [1] 0..\nblock G{i}: x{i} = 1.001*x{p}").unwrap();
        }
        let modell = lies_modell(&text).unwrap();
        let struktur = Struktur::neu(&modell);
        let letzte = format!("x{glieder}");
        let frage = frage(&struktur, &["k"], &[&letzte], &[]);
        let mut belegung = Belegung::neu();
        for g in frage.groessen_im_ausschnitt() {
            belegung.setze(g, 1.0);
        }
        let t = std::time::Instant::now();
        let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
        let zeit_loesen = t.elapsed();
        // Startwert 1, Lösung bis 1.001^99999 = e^100: ein voller Newton-Schritt je Block.
        assert!(
            loesung.schritte() <= 2 * (glieder + 1),
            "{}",
            loesung.schritte()
        );
        let t = std::time::Instant::now();
        let antwort = Antwort::aus(&loesung).unwrap();
        let zeit = t.elapsed();
        println!(
            "Kette mit {} Blöcken: lösen mit Adjungierter {zeit_loesen:.2?}, Antwort {zeit:.2?}",
            frage.anzahl_bloecke()
        );
        zeiten.push(zeit.as_secs_f64());
        let w = waage(&modell, &antwort, &letzte, "k");
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].0, "K");
        nahe(w[0].1, 1.0, 1e-9, "Beitrag K");
    }
    // Linear: 100-mal so lang darf höchstens grob 100-mal so lange dauern (quadratisch
    // wären 10 000). Untere Grenze gegen Messrauschen bei sehr kurzen Zeiten.
    assert!(zeiten[1] <= 1000.0 * zeiten[0].max(1e-4), "{zeiten:?}");
}

#[test]
fn ferner_abstand() {
    // eta = 1e-3 mit Exponent 1: Faktor 1000 liegt außerhalb der ersten Näherung.
    let modell =
        lies_modell("quantity x [1] 0..\nquantity k [1] 0..\nblock A: x = k\nblock Grenze: x <= 1000\n")
            .unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage(&struktur, &["k"], &[], &["Grenze"]);
    let mut belegung = Belegung::neu();
    belegung.setze(id(&modell, "k"), 1.0);
    belegung.setze(id(&modell, "x"), 1.0);
    let (antwort, _) = antwort(&frage, &belegung);
    let r = reichweite(&modell, &antwort, "Grenze");
    assert_eq!(
        r.abstand(id(&modell, "k")).unwrap().abstand(),
        AbstandErsterOrdnung::Fern
    );
}

#[test]
fn frage_nur_mit_nachweisen() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    // Unbekannter Port eps wird mitgelöst.
    let frage_s = frage(&struktur, &BEKANNT_A, &[], &["Spannungsnachweis"]);
    let (antwort, _) = antwort(&frage_s, &startwerte(&modell));
    assert!(antwort.ergebnisse().is_empty());
    let r = reichweite(&modell, &antwort, "Spannungsnachweis");
    nahe(r.auslastung(), 0.844, 0.01, "eta");
    // Nur bekannte Ports: nichts zu lösen.
    let frage_b = frage(&struktur, &BEKANNT_A, &[], &["Mindestbreite"]);
    assert_eq!(frage_b.anzahl_bloecke(), 0);
    let (antwort, _) = self::antwort(&frage_b, &startwerte(&modell));
    let r = reichweite(&modell, &antwort, "Mindestbreite");
    nahe(r.auslastung(), 0.030 / 0.076, 1e-12, "eta");
    nahe(
        r.abstand(id(&modell, "b")).unwrap().einfluss().wert(),
        -1.0,
        1e-12,
        "eta über b",
    );
}

/// Kette `x0 = k`, `x_i = 1.001 * x_(i-1)` mit Nachweisen `x_i <= g_i` und lauter
/// bekannten `g_i`. Die Antwort bleibt dünn: je Nachweis genau `k` und sein `g_i`.
#[test]
fn nachweis_kette_bleibt_duenn() {
    for glieder in [200_usize, 2000] {
        let mut text = String::from("quantity k [1] 0..\nquantity x0 [1] 0..\nblock K: x0 = k\n");
        let mut bekannt = vec!["k".to_owned()];
        let mut nachweise = Vec::new();
        for i in 1..=glieder {
            let p = i - 1;
            writeln!(
                text,
                "quantity x{i} [1] 0..\nquantity g{i} [1] 0..\nblock G{i}: x{i} = 1.001*x{p}\nblock N{i}: x{i} <= g{i}"
            )
            .unwrap();
            bekannt.push(format!("g{i}"));
            nachweise.push(format!("N{i}"));
        }
        let modell = lies_modell(&text).unwrap();
        let struktur = Struktur::neu(&modell);
        let bekannt: Vec<&str> = bekannt.iter().map(String::as_str).collect();
        let nachweise: Vec<&str> = nachweise.iter().map(String::as_str).collect();
        let t = std::time::Instant::now();
        let frage = frage(&struktur, &bekannt, &[], &nachweise);
        let zeit_pruefen = t.elapsed();
        let mut belegung = Belegung::neu();
        for g in frage.groessen_im_ausschnitt() {
            belegung.setze(g, 2.0);
        }
        let t = std::time::Instant::now();
        let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
        let zeit_loesen = t.elapsed();
        let t = std::time::Instant::now();
        let antwort = Antwort::aus(&loesung).unwrap();
        let zeit_antwort = t.elapsed();
        println!(
            "Nachweis-Kette mit {glieder} Nachweisen: prüfen {zeit_pruefen:.2?}, lösen {zeit_loesen:.2?}, Antwort {zeit_antwort:.2?}"
        );
        assert_eq!(antwort.nachweise().len(), glieder);
        for n in antwort.nachweise() {
            let r = n.bewertung().unwrap().auslastung().unwrap();
            assert_eq!(r.abstaende().len(), 2);
            nahe(
                r.abstand(id(&modell, "k")).unwrap().einfluss().wert(),
                1.0,
                1e-9,
                "k",
            );
        }
    }
}
