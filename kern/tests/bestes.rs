//! Abnahme M15: Frageart "Bestes", lokale Optimierung vom Arbeitspunkt aus; Teil 2 mit
//! Auslegungsfällen.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;

use wirknetz_kern::{
    Auslegungsfall, Belegung, Bestes, BestesFehler, BestesFrage, Bindend, Blockkennung, Frage,
    GepruefteFrage, GroesseId, Modell, Rand, Struktur, Suche, Ziel, Zielrichtung, lies_modell,
};

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() <= toleranz,
        "{was}: {ist:.12} statt {soll:.12}"
    );
}

/// Kleines Modell: `s = x + y`, Nachweis `1 <= k*x*y`.
fn klein(x: (f64, f64), y: (f64, f64), k: f64) -> Modell {
    lies_modell(&format!(
        "quantity x [1] {}..{}\n\
         quantity y [1] {}..{}\n\
         quantity s [1]\n\
         block Summe: s = x + y\n\
         block Produkt: 1 <= {k}*x*y\n",
        x.0, x.1, y.0, y.1
    ))
    .unwrap()
}

fn klein_frage<'m>(struktur: &Struktur<'m>, modell: &'m Modell) -> GepruefteFrage<'m> {
    let frage = Frage::aus_namen(modell, &["x", "y"], &["s"])
        .unwrap()
        .mit_nachweisen_aus_namen(modell, &["Produkt"])
        .unwrap();
    struktur.pruefe(&frage).unwrap()
}

fn start(modell: &Modell, x: f64, y: f64) -> Belegung {
    let mut b = Belegung::neu();
    b.setze(id(modell, "x"), x);
    b.setze(id(modell, "y"), y);
    b
}

/// Sucht das kleinste `s` im kleinen Modell.
fn kleinstes_s(x: (f64, f64), y: (f64, f64), k: f64, x0: f64, y0: f64) -> Bestes {
    let modell = klein(x, y, k);
    let struktur = Struktur::neu(&modell);
    let frage = klein_frage(&struktur, &modell);
    let bestes = BestesFrage::neu(
        &frage,
        Ziel {
            groesse: id(&modell, "s"),
            richtung: Zielrichtung::Kleinstes,
        },
        &[id(&modell, "x"), id(&modell, "y")],
        start(&modell, x0, y0),
    )
    .unwrap();
    Suche::neu(&bestes).unwrap().loese()
}

fn gefunden(bestes: &Bestes) -> &wirknetz_kern::Gefunden {
    match bestes {
        Bestes::Gefunden(g) => g,
        anders => panic!("nicht gefunden: {anders:?}"),
    }
}

fn frei(bestes: &Bestes, nummer: usize) -> f64 {
    bestes.ort().frei()[nummer].1
}

#[test]
fn abnahme_1_kleines_modell() {
    let bestes = kleinstes_s((0.1, 10.0), (0.1, 10.0), 1.0, 3.0, 0.5);
    let g = gefunden(&bestes);
    relativ(frei(&bestes, 0), 1.0, 1e-6, "x");
    relativ(frei(&bestes, 1), 1.0, 1e-6, "y");
    relativ(g.ort.ziel(), 2.0, 1e-9, "s");
    assert_eq!(bestes.guete(), wirknetz_kern::Guete::LokalVomArbeitspunkt);
    let [Bindend::Nachweis { preis, .. }] = g.bindend.as_slice() else {
        panic!("bindend: {:?}", g.bindend);
    };
    // Differenzenquotient: rechte Seite mal 1.01, neu optimiert.
    let weiter = kleinstes_s((0.1, 10.0), (0.1, 10.0), 1.01, 3.0, 0.5);
    let fd = (weiter.ort().ziel() / g.ort.ziel()).ln() / 1.01_f64.ln();
    relativ(preis.wert(), fd, 1e-2, "Preis");
    relativ(preis.wert(), -0.5, 1e-6, "Preis");
    println!("Schritte {}, Lösungen {}", g.schritte, g.loesungen);
}

#[test]
fn abnahme_2_am_rand() {
    let bestes = kleinstes_s((2.0, 10.0), (0.1, 10.0), 1.0, 3.0, 0.5);
    let g = gefunden(&bestes);
    relativ(frei(&bestes, 0), 2.0, 1e-9, "x");
    relativ(frei(&bestes, 1), 0.5, 1e-6, "y");
    let mut nachweis = None;
    let mut rand = None;
    for b in &g.bindend {
        match b {
            Bindend::Nachweis { preis, .. } => nachweis = Some(preis.wert()),
            Bindend::Rand {
                rand: Rand::Unten,
                preis,
                ..
            } => rand = Some(preis.wert()),
            anders => panic!("unerwartet bindend: {anders:?}"),
        }
    }
    let ziel = g.ort.ziel();
    let fd_nachweis = (kleinstes_s((2.0, 10.0), (0.1, 10.0), 1.01, 3.0, 0.5)
        .ort()
        .ziel()
        / ziel)
        .ln()
        / 1.01_f64.ln();
    let fd_rand = (kleinstes_s((2.02, 10.0), (0.1, 10.0), 1.0, 3.0, 0.5)
        .ort()
        .ziel()
        / ziel)
        .ln()
        / 1.01_f64.ln();
    relativ(nachweis.unwrap(), fd_nachweis, 1e-2, "Preis Nachweis");
    relativ(rand.unwrap(), fd_rand, 1e-2, "Preis Rand");
    relativ(nachweis.unwrap(), -0.2, 1e-6, "Preis Nachweis");
    relativ(rand.unwrap(), 0.6, 1e-6, "Preis Rand");
}

#[test]
fn abnahme_3_unzulaessiger_start() {
    let bestes = kleinstes_s((0.1, 10.0), (0.1, 10.0), 1.0, 0.5, 0.5);
    gefunden(&bestes);
    relativ(frei(&bestes, 0), 1.0, 1e-6, "x");
    relativ(frei(&bestes, 1), 1.0, 1e-6, "y");

    let bestes = kleinstes_s((0.1, 0.5), (0.1, 0.5), 1.0, 0.3, 0.2);
    let Bestes::NichtErfuellbar(n) = &bestes else {
        panic!("erfüllbar: {bestes:?}");
    };
    relativ(frei(&bestes, 0), 0.5, 1e-12, "x");
    relativ(frei(&bestes, 1), 0.5, 1e-12, "y");
    assert_eq!(n.verletzt.len(), 1);
    assert!(matches!(n.verletzt[0].block, Blockkennung::Modell(_)));
    let _ = BestesFehler::Intern;
}

// ---------------------------------------------------------------- Getriebe

const GETRIEBE: &str = include_str!("../../modelle/getriebestufe_gerade.wn");

/// Getriebe mit Bereichen für `bw` und `a`.
fn getriebe(a: &str) -> Modell {
    let text = GETRIEBE
        .replace(
            "quantity bw       [m]    design",
            "quantity bw       [m]    design 0.005..0.2",
        )
        .replace(
            "quantity a        [m]    design",
            &format!("quantity a        [m]    design {a}"),
        );
    lies_modell(&text).unwrap()
}

fn punkt(modell: &Modell) -> Belegung {
    Belegung::aus_punkt(modell.punkt("AP2_Stufe1").unwrap())
}

fn punktnamen(modell: &Modell) -> Vec<String> {
    modell
        .punkt("AP2_Stufe1")
        .unwrap()
        .werte()
        .iter()
        .map(|(g, _)| modell.groesse(*g).unwrap().name().to_owned())
        .collect()
}

/// Frage mit einer Zusatzgröße als Ziel, ihrem Zusatzblock und Nachweisen.
fn frage_mit_ziel(
    modell: &Modell,
    zusatzgroesse: &str,
    zusatzblock: &str,
    nachweise: &[&str],
) -> (Frage, GroesseId) {
    let mut groessen = wirknetz_kern::Zusatzgroessen::neu(modell);
    let ziel = groessen.lies(modell, zusatzgroesse).unwrap();
    let block = wirknetz_kern::Zusatzblock::lies_mit(modell, &groessen, zusatzblock).unwrap();
    let namen = punktnamen(modell);
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let frage = Frage::aus_namen(modell, &bekannt, &[])
        .unwrap()
        .mit_zusatzgroessen(groessen)
        .sucht_auch(&[ziel])
        .mit_zusatzbloecken(vec![block])
        .unwrap()
        .mit_nachweisen_aus_namen(modell, nachweise)
        .unwrap();
    (frage, ziel)
}

fn suche(
    frage: &GepruefteFrage<'_>,
    ziel: GroesseId,
    richtung: Zielrichtung,
    frei: &[GroesseId],
    start: Belegung,
) -> Bestes {
    let bestes = BestesFrage::neu(
        frage,
        Ziel {
            groesse: ziel,
            richtung,
        },
        frei,
        start,
    )
    .unwrap();
    Suche::neu(&bestes).unwrap().loese()
}

/// Wert des Ziels am Ort `belegung` mit geänderten freien Werten, wenn dort lösbar und alle
/// Nachweise erfüllt sind.
fn zulaessiges_ziel(
    frage: &GepruefteFrage<'_>,
    ziel: GroesseId,
    belegung: &Belegung,
) -> Option<f64> {
    let loesung = wirknetz_kern::Ort::neu(frage, belegung)
        .ok()?
        .loese()
        .ok()?;
    let antwort = wirknetz_kern::Antwort::aus(&loesung).ok()?;
    let erfuellt = antwort.nachweise().iter().all(|n| {
        n.bewertung()
            .is_ok_and(|b| b.zustand() == wirknetz_kern::Zustand::Erfuellt)
    });
    erfuellt.then(|| loesung.wert(ziel)).flatten()
}

/// Probe erster Ordnung: keine zulässige Richtung aus 200 festen Richtungen verbessert das
/// Ziel bei Schritt 1e-4 (im Maß `ln x`, alle freien Größen positiv).
fn probe_erster_ordnung(
    frage: &GepruefteFrage<'_>,
    ziel: GroesseId,
    richtung: Zielrichtung,
    bestes: &Bestes,
) {
    let ort = bestes.ort();
    let besser = |z: f64| match richtung {
        Zielrichtung::Kleinstes => z < ort.ziel() * (1.0 - 1e-9),
        Zielrichtung::Groesstes => z > ort.ziel() * (1.0 + 1e-9),
    };
    let n = ort.frei().len();
    let mut zufall: u64 = 0x2545_F491_4F6C_DD1D;
    let mut zulaessige = 0;
    for _ in 0..200 {
        let mut d: Vec<f64> = (0..n)
            .map(|_| {
                zufall = zufall
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let oben = u32::try_from(zufall >> 32).unwrap();
                f64::from(oben) / f64::from(u32::MAX) * 2.0 - 1.0
            })
            .collect();
        let laenge = d.iter().map(|x| x * x).sum::<f64>().sqrt();
        for x in &mut d {
            *x /= laenge;
        }
        let mut belegung = ort.belegung().clone();
        let mut im_bereich = true;
        for (&(g, x), di) in ort.frei().iter().zip(&d) {
            let neu = x * (1e-4 * di).exp();
            let bereich = frage.groesse(g).unwrap().bereich().unwrap();
            im_bereich &= bereich.enthaelt(neu);
            belegung.setze(g, neu);
        }
        if !im_bereich {
            continue;
        }
        if let Some(z) = zulaessiges_ziel(frage, ziel, &belegung) {
            zulaessige += 1;
            assert!(
                !besser(z),
                "Richtung {d:?} verbessert: {z} statt {}",
                ort.ziel()
            );
        }
    }
    assert!(zulaessige > 0, "keine zulässige Richtung");
}

#[test]
fn abnahme_4_kleinste_zahnbreite_wie_rueckwaerts() {
    let modell = getriebe("0.1..0.2");
    let struktur = Struktur::neu(&modell);
    let (frage, ziel) = frage_mit_ziel(&modell, "ziel [m]", "Ziel: ziel = bw", &["Flanke Ritzel"]);
    let geprueft = struktur.pruefe(&frage).unwrap();
    let bw = id(&modell, "bw");
    let bestes = suche(
        &geprueft,
        ziel,
        Zielrichtung::Kleinstes,
        &[bw],
        punkt(&modell),
    );
    let g = gefunden(&bestes);
    assert!(
        matches!(g.bindend.as_slice(), [Bindend::Nachweis { .. }]),
        "{:?}",
        g.bindend
    );

    // Rückwärtsfrage: sigH1 = sigHzul bekannt, bw gesucht.
    let namen = punktnamen(&modell);
    let mut bekannt: Vec<&str> = namen
        .iter()
        .map(String::as_str)
        .filter(|n| *n != "bw")
        .collect();
    bekannt.push("sigH1");
    let rueck = struktur
        .pruefe(&Frage::aus_namen(&modell, &bekannt, &["bw"]).unwrap())
        .unwrap();
    let mut start = punkt(&modell);
    start.setze(id(&modell, "sigH1"), 1200.0);
    let loesung = wirknetz_kern::Ort::neu(&rueck, &start)
        .unwrap()
        .loese()
        .unwrap();
    let soll = loesung.wert(bw).unwrap();
    relativ(bestes.ort().frei()[0].1, soll, 1e-8, "bw");
    relativ(g.ort.ziel(), soll, 1e-8, "ziel");
    println!(
        "bw {soll}, Schritte {}, Lösungen {}",
        g.schritte, g.loesungen
    );
}

#[test]
fn abnahme_5_kleinstes_volumen() {
    let modell = getriebe("0.125..0.2");
    let struktur = Struktur::neu(&modell);
    let nachweise = ["Flanke Ritzel", "Verschiebung Ritzel", "Verschiebung Rad"];
    let (frage, ziel) = frage_mit_ziel(&modell, "vol [m^3]", "Volumen: vol = a^2*bw", &nachweise);
    let geprueft = struktur.pruefe(&frage).unwrap();
    let frei = [id(&modell, "bw"), id(&modell, "a")];
    let bestes = suche(
        &geprueft,
        ziel,
        Zielrichtung::Kleinstes,
        &frei,
        punkt(&modell),
    );
    let g = gefunden(&bestes);
    println!(
        "vol {} -> {}, frei {:?}, Schritte {}, Lösungen {}, bindend {:?}",
        g.ziel_vorher,
        g.ort.ziel(),
        g.ort.frei(),
        g.schritte,
        g.loesungen,
        g.bindend
    );
    assert!(g.ort.zulaessig());
    probe_erster_ordnung(&geprueft, ziel, Zielrichtung::Kleinstes, &bestes);
    assert!(!g.bindend.is_empty());
    // Preise gegen den Differenzenquotienten: Grenze (bekannte rechte Seite) mal 1.01.
    for b in &g.bindend {
        let (block, preis) = match b {
            Bindend::Nachweis { block, preis, .. } => (*block, preis),
            Bindend::Rand {
                groesse,
                rand: Rand::Unten,
                preis,
                ..
            } if *groesse == id(&modell, "a") => {
                let weiter = suche(
                    &struktur
                        .pruefe(
                            &frage_mit_ziel(
                                &getriebe("0.12625..0.2"),
                                "vol [m^3]",
                                "Volumen: vol = a^2*bw",
                                &nachweise,
                            )
                            .0,
                        )
                        .unwrap(),
                    ziel,
                    Zielrichtung::Kleinstes,
                    &frei,
                    punkt(&modell),
                );
                let fd = (weiter.ort().ziel() / g.ort.ziel()).ln() / 1.01_f64.ln();
                relativ(preis.wert(), fd, 2e-2, "Rand a");
                continue;
            }
            anders => panic!("unerwartet bindend: {anders:?}"),
        };
        let grenze = match geprueft.blockname(block).to_string().as_str() {
            "Flanke Ritzel" => "sigHzul",
            "Verschiebung Ritzel" | "Verschiebung Rad" => "x_max",
            anders => panic!("unerwarteter Nachweis {anders}"),
        };
        let mut start = punkt(&modell);
        let g0 = id(&modell, grenze);
        start.setze(g0, start.wert(g0).unwrap() * 1.01);
        let weiter = suche(&geprueft, ziel, Zielrichtung::Kleinstes, &frei, start);
        let fd = (weiter.ort().ziel() / g.ort.ziel()).ln() / 1.01_f64.ln();
        relativ(preis.wert(), fd, 2e-2, grenze);
    }
}

#[test]
fn abnahme_9_probepunkte_ohne_loesung() {
    // Unterhalb von etwa a = 0.1142 hat der Betriebseingriff keine Lösung.
    let modell = getriebe("0.1..0.2");
    let struktur = Struktur::neu(&modell);
    let (frage, ziel) = frage_mit_ziel(&modell, "ziel [m]", "Ziel: ziel = a", &["Flanke Ritzel"]);
    let geprueft = struktur.pruefe(&frage).unwrap();
    let a = id(&modell, "a");
    // Breiter als im Punkt, damit die Flanke nicht vor dem Rand der Lösbarkeit bindet.
    let mut start = punkt(&modell);
    start.setze(id(&modell, "bw"), 0.1);
    let bestes = suche(&geprueft, ziel, Zielrichtung::Kleinstes, &[a], start);
    let g = gefunden(&bestes);
    assert!(g.ort.ziel().is_finite());
    assert!(g.ort.frei().iter().all(|(_, x)| x.is_finite()));
    assert!(g.ort.ziel() < 0.125 && g.ort.ziel() > 0.114);
    // Jenseits verlässt eine Unbekannte ihren Bereich; das Ergebnis sagt es.
    assert!(
        g.bindend.iter().any(|b| matches!(
            b,
            Bindend::Loesbarkeit {
                grenze: wirknetz_kern::Loesbarkeitsgrenze::Bereich { .. },
                ..
            }
        )),
        "{:?}",
        g.bindend
    );
    println!(
        "a {} nach {} Schritten, {} Lösungen, bindend {:?}",
        g.ort.ziel(),
        g.schritte,
        g.loesungen,
        g.bindend
    );
}

// ---------------------------------------------------------------- Kran

const KRAN: &str = include_str!("../../modelle/kran_zahlen.wn");
const KRAN_NACHWEISE: [&str; 4] = [
    "Nachweis Spannung",
    "Nachweis Durchbiegung",
    "Nachweis Beulen",
    "Nachweis Radlast",
];

fn kran_frage(modell: &Modell) -> Frage {
    let namen: Vec<String> = modell
        .punkt("Beispielkran")
        .unwrap()
        .werte()
        .iter()
        .map(|(g, _)| modell.groesse(*g).unwrap().name().to_owned())
        .collect();
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    Frage::aus_namen(modell, &bekannt, &["m_ges"])
        .unwrap()
        .mit_nachweisen_aus_namen(modell, &KRAN_NACHWEISE)
        .unwrap()
}

fn kran_frei(modell: &Modell) -> Vec<GroesseId> {
    ["h", "b", "t_w", "t_f"]
        .iter()
        .map(|n| id(modell, n))
        .collect()
}

#[test]
fn abnahme_6_leichtester_kran() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(&kran_frage(&modell)).unwrap();
    let m_ges = id(&modell, "m_ges");
    let start = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let bestes = suche(
        &geprueft,
        m_ges,
        Zielrichtung::Kleinstes,
        &kran_frei(&modell),
        start,
    );
    println!("{:?}", bestes.ort().frei());
    let g = gefunden(&bestes);
    println!(
        "m_ges {} -> {}, Schritte {}, Lösungen {}, bindend {:?}",
        g.ziel_vorher,
        g.ort.ziel(),
        g.schritte,
        g.loesungen,
        g.bindend
    );
    assert!(g.ort.zulaessig());
    probe_erster_ordnung(&geprueft, m_ges, Zielrichtung::Kleinstes, &bestes);
    let namen: Vec<String> = g
        .bindend
        .iter()
        .filter_map(|b| match b {
            Bindend::Nachweis { block, .. } => Some(geprueft.blockname(*block).to_string()),
            Bindend::Rand { .. } | Bindend::Fallgrenze { .. } | Bindend::Loesbarkeit { .. } => None,
        })
        .collect();
    println!("bindend: {namen:?}");
    assert!(!namen.is_empty());
}

// ---------------------------------------------------------------- Messgerät

#[test]
fn abnahme_7_groesste_dehnung() {
    let text = include_str!("../../modelle/messgeraet_nachweise.wn")
        .replace(
            "quantity b      [m]       design",
            "quantity b      [m]       design 0.01..0.2",
        )
        .replace(
            "quantity h      [m]       design",
            "quantity h      [m]       design 0.005..0.05",
        );
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let bezug = modell.punkt("Bezug").unwrap();
    let namen: Vec<String> = bezug
        .werte()
        .iter()
        .map(|(g, _)| modell.groesse(*g).unwrap().name().to_owned())
        .collect();
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let frage = Frage::aus_namen(&modell, &bekannt, &["eps"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &["Spannungsnachweis", "Mindestbreite"])
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let eps = id(&modell, "eps");
    let mut start = Belegung::aus_punkt(bezug);
    // Startwerte der Unbekannten wie in den Abnahmen des Messgeräts.
    for (name, wert) in [("alpha", 0.1), ("d", 0.009), ("w", 5e-4)] {
        start.setze(id(&modell, name), wert);
    }
    let bestes = suche(
        &geprueft,
        eps,
        Zielrichtung::Groesstes,
        &[id(&modell, "b"), id(&modell, "h")],
        start,
    );
    let g = gefunden(&bestes);
    println!(
        "eps {} -> {}, frei {:?}, Schritte {}, Lösungen {}, bindend {:?}",
        g.ziel_vorher,
        g.ort.ziel(),
        g.ort.frei(),
        g.schritte,
        g.loesungen,
        g.bindend
    );
    assert!(g.ort.zulaessig());
    assert!(g.ort.ziel() > g.ziel_vorher);
    relativ(
        g.ort.ziel(),
        250e6 / 210e9,
        1e-9,
        "eps an der Spannungsgrenze",
    );
    probe_erster_ordnung(&geprueft, eps, Zielrichtung::Groesstes, &bestes);
}

// ---------------------------------------------------------------- Tabellenmodell

fn tabellen(bw: &str) -> Modell {
    let text = include_str!("../../modelle/getriebestufe_tabellen.wn").replace(
        "quantity bw       [m]    design",
        &format!("quantity bw       [m]    design {bw}"),
    );
    lies_modell(&text).unwrap()
}

/// Kleinste Pressung über `bw`, von `bw0` aus; `schritt()` einzeln getrieben, das Ziel der
/// zulässigen Stände darf nie steigen.
fn kleinste_pressung(modell: &Modell, bw0: f64) -> (Bestes, Vec<f64>) {
    let struktur = Struktur::neu(modell);
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let namen: Vec<String> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.groesse(*g).unwrap().name().to_owned())
        .collect();
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let frage = struktur
        .pruefe(&Frage::aus_namen(modell, &bekannt, &["sigH1"]).unwrap())
        .unwrap();
    let bw = id(modell, "bw");
    let mut start = Belegung::aus_punkt(punkt);
    start.setze(bw, bw0);
    let bestes = BestesFrage::neu(
        &frage,
        Ziel {
            groesse: id(modell, "sigH1"),
            richtung: Zielrichtung::Kleinstes,
        },
        &[bw],
        start,
    )
    .unwrap();
    let mut suche = Suche::neu(&bestes).unwrap();
    let mut ziele = Vec::new();
    loop {
        match suche.schritt() {
            wirknetz_kern::Suchstand::Laeuft { bester, .. } => ziele.push(bester.ziel()),
            wirknetz_kern::Suchstand::Fertig(b) => {
                assert!(
                    ziele.windows(2).all(|w| w[1] <= w[0]),
                    "Ziel steigt: {ziele:?}"
                );
                return (b, ziele);
            }
        }
    }
}

/// Pressung bei `bw` und aktiver Fall des Linienlastfaktors.
fn pressung(modell: &Modell, bw: f64) -> (f64, usize) {
    let struktur = Struktur::neu(modell);
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let namen: Vec<String> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.groesse(*g).unwrap().name().to_owned())
        .collect();
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let frage = struktur
        .pruefe(&Frage::aus_namen(modell, &bekannt, &["sigH1"]).unwrap())
        .unwrap();
    let mut start = Belegung::aus_punkt(punkt);
    start.setze(id(modell, "bw"), bw);
    let loesung = wirknetz_kern::Ort::neu(&frage, &start)
        .unwrap()
        .loese()
        .unwrap();
    (
        loesung.wert(id(modell, "sigH1")).unwrap(),
        loesung.faelle()[0].fall,
    )
}

#[test]
fn abnahme_8_ueber_fallwechsel() {
    // Linienlast 200 bei bw ≈ 0.0179, 100 bei bw ≈ 0.0358: zwei Fallwechsel im Bereich.
    let modell = tabellen("0.015..0.05");
    let (bestes, ziele) = kleinste_pressung(&modell, 0.02);
    let g = gefunden(&bestes);
    println!(
        "sigH1 {} -> {}, bw {:?}, Schritte {}, bindend {:?}, Stände {ziele:?}",
        g.ziel_vorher,
        g.ort.ziel(),
        g.ort.frei(),
        g.schritte,
        g.bindend
    );
    assert!(g.schritte < 60, "{} Schritte", g.schritte);
    let (_, fall) = pressung(&modell, g.ort.frei()[0].1);
    for k in 0..200 {
        let bw = (0.015 + (0.05 - 0.015) * f64::from(k) / 199.0).min(0.05);
        let (sig, f) = pressung(&modell, bw);
        if f == fall {
            assert!(
                g.ort.ziel() <= sig * (1.0 + 1e-12),
                "bw {bw}: {sig} < {}",
                g.ort.ziel()
            );
        }
    }

    // Knapp unter der Fallgrenze bei bw ≈ 0.0358 begonnen und ohne den oberen Teil des
    // Bereichs: Jenseits ist die Pressung höher, das Beste liegt an der Fallgrenze.
    let modell = tabellen("0.015..0.037");
    let (bestes, _) = kleinste_pressung(&modell, 0.034);
    let g = gefunden(&bestes);
    println!(
        "an der Grenze: bw {:?}, bindend {:?}",
        g.ort.frei(),
        g.bindend
    );
    assert!(
        g.bindend
            .iter()
            .any(|b| matches!(b, Bindend::Fallgrenze { .. })),
        "{:?}",
        g.bindend
    );
    let (_, fall) = pressung(&modell, g.ort.frei()[0].1);
    for k in 0..200 {
        let bw = (0.015 + (0.037 - 0.015) * f64::from(k) / 199.0).min(0.037);
        let (sig, f) = pressung(&modell, bw);
        if f == fall {
            assert!(
                g.ort.ziel() <= sig * (1.0 + 1e-12),
                "bw {bw}: {sig} < {}",
                g.ort.ziel()
            );
        }
    }
}

// ---------------------------------------------------------------- Treiben, Fehler, Zeit

#[test]
fn abnahme_10_schritte_einzeln_wie_loese_und_bitgleich() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(&kran_frage(&modell)).unwrap();
    let start = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let frage = BestesFrage::neu(
        &geprueft,
        Ziel {
            groesse: id(&modell, "m_ges"),
            richtung: Zielrichtung::Kleinstes,
        },
        &kran_frei(&modell),
        start,
    )
    .unwrap();
    let mut suche = Suche::neu(&frage).unwrap();
    let einzeln = loop {
        match suche.schritt() {
            wirknetz_kern::Suchstand::Laeuft { bester, .. } => {
                let ort = wirknetz_kern::Ort::neu(&geprueft, bester.belegung()).unwrap();
                ort.loese().unwrap();
            }
            wirknetz_kern::Suchstand::Fertig(b) => break b,
        }
    };
    // Nach dem Ende bleibt es beim Ergebnis.
    assert_eq!(
        suche.schritt(),
        wirknetz_kern::Suchstand::Fertig(einzeln.clone())
    );
    let ganz = Suche::neu(&frage).unwrap().loese();
    let nochmal = Suche::neu(&frage).unwrap().loese();
    assert_eq!(einzeln, ganz);
    assert_eq!(ganz, nochmal);
    let bits = |b: &Bestes| -> Vec<u64> {
        std::iter::once(b.ort().ziel().to_bits())
            .chain(b.ort().frei().iter().map(|(_, x)| x.to_bits()))
            .collect()
    };
    assert_eq!(bits(&einzeln), bits(&ganz));
    assert_eq!(bits(&ganz), bits(&nochmal));
}

fn fehler(
    text: &str,
    gesucht: &[&str],
    ziel: &str,
    frei: &[&str],
    werte: &[(&str, f64)],
) -> BestesFehler {
    let modell = lies_modell(text).unwrap();
    let struktur = Struktur::neu(&modell);
    let bekannt: Vec<&str> = werte.iter().map(|(n, _)| *n).collect();
    let nachweise: Vec<&str> = if text.contains("block P:") {
        vec!["P"]
    } else {
        Vec::new()
    };
    let frage = Frage::aus_namen(&modell, &bekannt, gesucht)
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &nachweise)
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::neu();
    for (n, w) in werte {
        if w.is_finite() {
            belegung.setze(id(&modell, n), *w);
        }
    }
    let frei: Vec<GroesseId> = frei.iter().map(|n| id(&modell, n)).collect();
    let ziel = Ziel {
        groesse: id(&modell, ziel),
        richtung: Zielrichtung::Kleinstes,
    };
    match BestesFrage::neu(&geprueft, ziel, &frei, belegung) {
        Err(e) => e,
        Ok(frage) => match Suche::neu(&frage) {
            Err(e) => e,
            Ok(_) => panic!("kein Fehler"),
        },
    }
}

#[test]
fn abnahme_11_je_fehler_ein_test() {
    const GRUND: &str = "quantity x [1] 0.1..10\nquantity y [1] 0.1..10\nquantity s [1]\n\
                         block Summe: s = x + y\n";
    let xy = [("x", 2.0), ("y", 2.0)];
    assert_eq!(
        fehler(GRUND, &["s"], "s", &[], &xy),
        BestesFehler::KeineFreieGroesse
    );
    assert!(matches!(
        fehler(GRUND, &["s"], "x", &["y"], &xy),
        BestesFehler::ZielNichtGesucht { name } if name == "x"
    ));
    let mit_t = format!("{GRUND}quantity t [1]\nblock T: t = 2*s\n");
    assert!(matches!(
        fehler(&mit_t, &["s", "t"], "t", &["s"], &xy),
        BestesFehler::FreieNichtBekannt { name } if name == "s"
    ));
    let ohne_bereich = GRUND.replace("quantity y [1] 0.1..10", "quantity y [1]");
    assert!(matches!(
        fehler(&ohne_bereich, &["s"], "s", &["x", "y"], &xy),
        BestesFehler::FreieOhneBereich { name } if name == "y"
    ));
    let ganz = GRUND.replace("quantity y [1] 0.1..10", "quantity y [1] 1..10 integer");
    assert!(matches!(
        fehler(&ganz, &["s"], "s", &["y"], &xy),
        BestesFehler::FreieDiskret { name } if name == "y"
    ));
    let getrennt = format!("{GRUND}quantity z [1] 0.1..10\nquantity t [1]\nblock T: t = 2*z\n");
    assert!(matches!(
        fehler(&getrennt, &["s", "t"], "t", &["x"], &[("x", 2.0), ("y", 2.0), ("z", 1.0)]),
        BestesFehler::ZielOhneFreie { name } if name == "t"
    ));
    let schwach = "quantity x [1] 0.1..10\nquantity s [1]\nblock W: balance s | x\n";
    assert!(matches!(
        fehler(schwach, &["s"], "s", &["x"], &[("x", 2.0)]),
        BestesFehler::UnterStaerke { bloecke } if bloecke.len() == 1
    ));
    assert!(matches!(
        fehler(GRUND, &["s"], "s", &["x"], &[("x", 2.0), ("y", f64::NAN)]),
        BestesFehler::Arbeitspunkt(wirknetz_kern::RechenFehler::FehlenderWert { name }) if name == "y"
    ));
    let nachweis = format!("{GRUND}block P: 1 <= x - y\n");
    assert!(matches!(
        fehler(&nachweis, &["s"], "s", &["x"], &[("x", 1.0), ("y", 2.0)]),
        BestesFehler::NachweisAmArbeitspunkt(_)
    ));
}

#[test]
fn abnahme_12_lange_kette() {
    const GLIEDER: usize = 100_000;
    let mut text = String::from("quantity x0 [1] 0.1..10\n");
    for i in 1..=GLIEDER {
        let p = i - 1;
        writeln!(text, "quantity x{i} [1]\nblock K{i}: x{i} = x{p}^1.000001").unwrap();
    }
    writeln!(
        text,
        "quantity s [1]\nblock Ziel: s = x{GLIEDER} + 1/x{GLIEDER}\nblock P: 1.5 <= x{GLIEDER}"
    )
    .unwrap();
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = Frage::aus_namen(&modell, &["x0"], &["s"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &["P"])
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let mut start = Belegung::neu();
    start.setze(id(&modell, "x0"), 3.0);
    let bestes = BestesFrage::neu(
        &geprueft,
        Ziel {
            groesse: id(&modell, "s"),
            richtung: Zielrichtung::Kleinstes,
        },
        &[id(&modell, "x0")],
        start,
    )
    .unwrap();
    let zeit = std::time::Instant::now();
    let ergebnis = Suche::neu(&bestes).unwrap().loese();
    let zeit = zeit.elapsed();
    let g = gefunden(&ergebnis);
    println!(
        "Kette mit {GLIEDER} Blöcken: {} Schritte, {} Lösungen, {:.0} ms",
        g.schritte,
        g.loesungen,
        zeit.as_secs_f64() * 1e3
    );
    assert!(g.loesungen < 100);
    relativ(g.ort.ziel(), 1.5 + 1.0 / 1.5, 1e-9, "s");
    assert!(matches!(g.bindend.as_slice(), [Bindend::Nachweis { .. }]));
}

// ---------------------------------------------------------------- Teil 2: Auslegungsfälle

fn kran_bestes(auslegungsfaelle: Option<Vec<Auslegungsfall>>) -> Bestes {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(&kran_frage(&modell)).unwrap();
    let start = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let mut frage = BestesFrage::neu(
        &geprueft,
        Ziel {
            groesse: id(&modell, "m_ges"),
            richtung: Zielrichtung::Kleinstes,
        },
        &kran_frei(&modell),
        start,
    )
    .unwrap();
    if let Some(l) = auslegungsfaelle {
        frage = frage.mit_auslegungsfaellen(l).unwrap();
    }
    Suche::neu(&frage).unwrap().loese()
}

fn kran_auslegungsfall(modell: &Modell, name: &str, q: f64, l: f64) -> Auslegungsfall {
    Auslegungsfall::neu(name, vec![(id(modell, "Q"), q), (id(modell, "L"), l)])
}

#[test]
fn abnahme_13_kran_mit_zwei_auslegungsfaellen() {
    let modell = lies_modell(KRAN).unwrap();
    let leicht = kran_auslegungsfall(&modell, "leicht", 10_000.0, 22.0);
    let schwer = kran_auslegungsfall(&modell, "schwer", 16_000.0, 26.0);
    let beide = kran_bestes(Some(vec![leicht.clone(), schwer.clone()]));
    let nur_leicht = kran_bestes(Some(vec![leicht]));
    let nur_schwer = kran_bestes(Some(vec![schwer]));
    let g = gefunden(&beide);
    println!(
        "m_ges leicht {}, beide {}, schwer {}; Lösungen {}, bindend {:?}",
        nur_leicht.ort().ziel(),
        g.ort.ziel(),
        nur_schwer.ort().ziel(),
        g.loesungen,
        g.bindend
    );
    assert!(g.ort.zulaessig());
    assert!(nur_leicht.ort().ziel() <= g.ort.ziel() * (1.0 + 1e-9));
    assert!(g.ort.ziel() <= nur_schwer.ort().ziel());

    // Alle Nachweise in beiden Auslegungsfällen, nachgerechnet mit der gewöhnlichen Frage.
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(&kran_frage(&modell)).unwrap();
    let m_ges = id(&modell, "m_ges");
    assert_eq!(g.ort.weitere_auslegungsfaelle().len(), 1);
    for belegung in std::iter::once(g.ort.belegung()).chain(g.ort.weitere_auslegungsfaelle()) {
        assert!(zulaessiges_ziel(&geprueft, m_ges, belegung).is_some());
    }
    // Bindende Nachweise nennen ihren Auslegungsfall; der schwere bindet.
    let auslegungsfaelle: Vec<usize> = g
        .bindend
        .iter()
        .filter_map(|b| match b {
            Bindend::Nachweis { auslegungsfall, .. } => Some(*auslegungsfall),
            Bindend::Rand { .. } | Bindend::Fallgrenze { .. } | Bindend::Loesbarkeit { .. } => None,
        })
        .collect();
    assert!(auslegungsfaelle.contains(&1), "{:?}", g.bindend);
    assert!(auslegungsfaelle.iter().all(|&k| k < 2));
}

#[test]
fn abnahme_14_ein_auslegungsfall_wie_teil_1() {
    let ohne = kran_bestes(None);
    let einer = kran_bestes(Some(vec![Auslegungsfall::neu("einzig", Vec::new())]));
    assert_eq!(ohne, einer);
    let bits = |b: &Bestes| -> Vec<u64> {
        std::iter::once(b.ort().ziel().to_bits())
            .chain(b.ort().frei().iter().map(|(_, x)| x.to_bits()))
            .collect()
    };
    assert_eq!(bits(&ohne), bits(&einer));
}

#[test]
fn abnahme_15_fehler_der_auslegungsfaelle() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(&kran_frage(&modell)).unwrap();
    let start = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let frage = BestesFrage::neu(
        &geprueft,
        Ziel {
            groesse: id(&modell, "m_ges"),
            richtung: Zielrichtung::Kleinstes,
        },
        &kran_frei(&modell),
        start,
    )
    .unwrap();
    assert!(matches!(
        frage
            .clone()
            .mit_auslegungsfaellen(vec![Auslegungsfall::neu("hoch", vec![(id(&modell, "h"), 2.0)])]),
        Err(BestesFehler::AuslegungsfallBelegtFreie { auslegungsfall, name }) if auslegungsfall == "hoch" && name == "h"
    ));
    assert!(matches!(
        frage.clone().mit_auslegungsfaellen(Vec::new()),
        Err(BestesFehler::KeinAuslegungsfall)
    ));

    // Getriebe: Bei a = 0.1 hat der Betriebseingriff keine Lösung.
    let modell = getriebe("0.1..0.2");
    let struktur = Struktur::neu(&modell);
    let (frage, ziel) = frage_mit_ziel(&modell, "ziel [m]", "Ziel: ziel = bw", &["Flanke Ritzel"]);
    let geprueft = struktur.pruefe(&frage).unwrap();
    let frage = BestesFrage::neu(
        &geprueft,
        Ziel {
            groesse: ziel,
            richtung: Zielrichtung::Kleinstes,
        },
        &[id(&modell, "bw")],
        punkt(&modell),
    )
    .unwrap()
    .mit_auslegungsfaellen(vec![
        Auslegungsfall::neu("normal", Vec::new()),
        Auslegungsfall::neu("eng", vec![(id(&modell, "a"), 0.1)]),
    ])
    .unwrap();
    assert!(matches!(
        Suche::neu(&frage),
        Err(BestesFehler::AuslegungsfallNichtLoesbar { auslegungsfall, .. }) if auslegungsfall == "eng"
    ));
}

#[test]
fn start_nennt_verletzte_nachweise_mit_auslegungsfall() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let geprueft = struktur.pruefe(&kran_frage(&modell)).unwrap();
    let start = Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap());
    let ziel = Ziel {
        groesse: id(&modell, "m_ges"),
        richtung: Zielrichtung::Kleinstes,
    };
    let frage = BestesFrage::neu(&geprueft, ziel, &kran_frei(&modell), start.clone()).unwrap();

    // Am Beispielkran zulässig: leer.
    let ohne = Suche::neu(&frage).unwrap();
    assert!(ohne.bester().zulaessig());
    assert!(ohne.start_verletzt().is_empty());

    let auslegungsfaelle = vec![
        kran_auslegungsfall(&modell, "leicht", 10_000.0, 22.0),
        kran_auslegungsfall(&modell, "schwer", 16_000.0, 26.0),
    ];
    let frage = frage.mit_auslegungsfaellen(auslegungsfaelle).unwrap();
    let suche = Suche::neu(&frage).unwrap();
    // Keine zusätzliche Lösung: eine je Auslegungsfall.
    assert_eq!(suche.loesungen(), 2);
    let verletzt = suche.start_verletzt().to_vec();
    assert!(!suche.bester().zulaessig());
    assert!(!verletzt.is_empty());
    assert!(
        verletzt.iter().all(|v| v.auslegungsfall == 1),
        "{verletzt:?}"
    );

    // Dieselbe Bewertung wie die gewöhnliche Antwort im schweren Auslegungsfall (bis auf die
    // Rundung der freien Größen im Maß der Suche).
    let mut schwer = start;
    schwer.setze(id(&modell, "Q"), 16_000.0);
    schwer.setze(id(&modell, "L"), 26.0);
    let loesung = wirknetz_kern::Ort::neu(&geprueft, &schwer)
        .unwrap()
        .loese()
        .unwrap();
    let antwort = wirknetz_kern::Antwort::aus(&loesung).unwrap();
    let soll: Vec<_> = antwort
        .nachweise()
        .iter()
        .map(|n| (n.block(), n.bewertung().unwrap().clone()))
        .filter(|(_, b)| b.zustand() == wirknetz_kern::Zustand::Verletzt)
        .collect();
    assert_eq!(verletzt.len(), soll.len());
    for (v, (block, bewertung)) in verletzt.iter().zip(&soll) {
        assert_eq!(v.block, *block);
        let ist = v.bewertung.auslastung().unwrap();
        let soll = bewertung.auslastung().unwrap();
        relativ(ist.auslastung(), soll.auslastung(), 1e-12, "Auslastung");
        assert_eq!(ist.abstaende().len(), soll.abstaende().len());
    }

    // Das Ergebnis der Suche ist dasselbe wie ohne die Auskunft.
    assert_eq!(
        suche.loese(),
        kran_bestes(Some(vec![
            kran_auslegungsfall(&modell, "leicht", 10_000.0, 22.0),
            kran_auslegungsfall(&modell, "schwer", 16_000.0, 26.0),
        ]))
    );
}
