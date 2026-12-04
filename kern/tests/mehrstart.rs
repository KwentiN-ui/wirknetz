//! M15c Nachtrag: Suche von einem Raster von Starts aus.
#![expect(
    clippy::unwrap_used,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::time::Instant;

use wirknetz_kern::{
    Belegung, Bestes, BestesFrage, Frage, GroesseId, Mehrergebnis, Mehrstand, Mehrstart, Modell,
    Startart, Startausgang, Struktur, Suche, Ziel, Zielrichtung, lies_modell,
};

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

/// Zwei Täler über `x`: bei etwa 1 (s ≈ 1) und bei etwa 5 (s ≈ 5).
const TAELER: &str = "groesse x [1] 0.1..10\n\
                      groesse s [1]\n\
                      block S: s = (x - 1)^2*(x - 5)^2/4 + x\n";

fn taeler(x0: Option<f64>) -> (Bestes, Mehrergebnis) {
    let modell = lies_modell(TAELER).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["x"], &["s"]).unwrap())
        .unwrap();
    let mut start = Belegung::neu();
    if let Some(x) = x0 {
        start.setze(id(&modell, "x"), x);
    }
    let ziel = Ziel {
        groesse: id(&modell, "s"),
        richtung: Zielrichtung::Kleinstes,
    };
    let x = id(&modell, "x");
    let bf = BestesFrage::neu(&frage, ziel, &[x], start).unwrap();
    let mehr = Mehrstart::neu(&bf).unwrap().loese().unwrap();
    let mut einzeln = Belegung::neu();
    einzeln.setze(x, 6.0);
    let bf = BestesFrage::neu(&frage, ziel, &[x], einzeln).unwrap();
    (Suche::neu(&bf).unwrap().loese(), mehr)
}

#[test]
fn zwei_taeler() {
    let (einzeln, mehr) = taeler(Some(6.0));
    // Die einzelne Suche vom schlechteren Tal aus bleibt dort.
    assert!(einzeln.ort().ziel() > 4.0, "{}", einzeln.ort().ziel());
    // Der Mehrstart findet das bessere und meldet beide.
    let x = mehr.bestes.ort().frei()[0].1;
    println!(
        "einzeln s = {}, mehr s = {} bei x = {x}, {} verschiedene, Täler {:?}",
        einzeln.ort().ziel(),
        mehr.bestes.ort().ziel(),
        mehr.verschiedene,
        mehr.taeler
            .iter()
            .map(|t| (t.ort.ziel(), t.starts))
            .collect::<Vec<_>>()
    );
    assert!(mehr.bestes.ort().ziel() < 1.5);
    assert_eq!(mehr.verschiedene, 2);
    assert_eq!(mehr.taeler.len(), 2);
    assert!(mehr.taeler[0].ort.ziel() < mehr.taeler[1].ort.ziel());
    assert_eq!(
        mehr.taeler.iter().map(|t| t.starts).sum::<usize>(),
        mehr.zulaessig()
    );
    // Arbeitspunkt mit Wert: erster Start, dazu 5 Rasterpunkte.
    assert_eq!(mehr.starts, 6);
    assert_eq!(mehr.ausgaenge[0].0, Startart::Arbeitspunkt);
    assert!(mehr.arbeitspunkt.is_some());
    assert!(matches!(mehr.von, Startart::Raster(_)));

    // Ohne Wert am Arbeitspunkt: nur das Raster, kein Wert vorher.
    let (_, ohne) = taeler(None);
    assert_eq!(ohne.starts, 5);
    assert!(ohne.arbeitspunkt.is_none());
    assert!(ohne.bestes.ort().ziel() < 1.5);
}

#[test]
fn einzeln_getrieben_wie_loese_und_bitgleich() {
    let modell = lies_modell(TAELER).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &["x"], &["s"]).unwrap())
        .unwrap();
    let ziel = Ziel {
        groesse: id(&modell, "s"),
        richtung: Zielrichtung::Kleinstes,
    };
    let bf = BestesFrage::neu(&frage, ziel, &[id(&modell, "x")], Belegung::neu()).unwrap();
    let mut m = Mehrstart::neu(&bf).unwrap();
    let mut zwischen = 0;
    let einzeln = loop {
        match m.schritt() {
            Mehrstand::Laeuft { .. } => {
                zwischen += 1;
                if let Some((_, b)) = m.bester() {
                    assert!(b.ort().ziel().is_finite());
                }
            }
            Mehrstand::Fertig(e) => break (*e).unwrap(),
        }
    };
    assert!(zwischen > 5);
    let ganz = Mehrstart::neu(&bf).unwrap().loese().unwrap();
    let nochmal = Mehrstart::neu(&bf).unwrap().loese().unwrap();
    assert_eq!(einzeln, ganz);
    assert_eq!(ganz, nochmal);
    assert_eq!(
        ganz.bestes.ort().ziel().to_bits(),
        nochmal.bestes.ort().ziel().to_bits()
    );
    // Abbrechen nach wenigen Schritten gibt einen Stand mit den bisherigen Starts.
    let mut m = Mehrstart::neu(&bf).unwrap();
    for _ in 0..3 {
        m.schritt();
    }
    let ab = m.abbrechen().unwrap();
    assert!(ab.ausgaenge.len() < ab.starts);
    // Abbrechen vor dem ersten Schritt beginnt den ersten Start und gibt seinen Stand.
    let sofort = Mehrstart::neu(&bf).unwrap().abbrechen().unwrap();
    assert_eq!(sofort.ausgaenge.len(), 1);
    assert!(sofort.bestes.ort().ziel().is_finite());
}

const KRAN: &str = include_str!("../../modelle/kran_zahlen.wn");

#[test]
fn kran_wie_die_einzelne_suche() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let punkt = modell.punkt("Beispielkran").unwrap();
    let namen: Vec<String> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.groesse(*g).unwrap().name().to_owned())
        .collect();
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let frage = Frage::aus_namen(&modell, &bekannt, &["m_ges"])
        .unwrap()
        .mit_nachweisen_aus_namen(
            &modell,
            &[
                "Nachweis Spannung",
                "Nachweis Durchbiegung",
                "Nachweis Beulen",
                "Nachweis Radlast",
            ],
        )
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let frei: Vec<GroesseId> = ["h", "b", "t_w", "t_f"]
        .iter()
        .map(|n| id(&modell, n))
        .collect();
    let ziel = Ziel {
        groesse: id(&modell, "m_ges"),
        richtung: Zielrichtung::Kleinstes,
    };
    let bf = BestesFrage::neu(&geprueft, ziel, &frei, Belegung::aus_punkt(punkt)).unwrap();
    let einzeln = Suche::neu(&bf).unwrap().loese();
    let beginn = Instant::now();
    let mehr = Mehrstart::neu(&bf).unwrap().loese().unwrap();
    let zeit = beginn.elapsed();
    println!(
        "Kran: einzeln {} kg, mehr {} kg aus {} Starts ({} gelaufen, {} zulässig, {} \
         verschieden) in {:.1} ms, Täler {:?}",
        einzeln.ort().ziel(),
        mehr.bestes.ort().ziel(),
        mehr.starts,
        mehr.gelaufen(),
        mehr.zulaessig(),
        mehr.verschiedene,
        zeit.as_secs_f64() * 1e3,
        mehr.taeler
            .iter()
            .map(|t| (t.ort.ziel(), t.starts))
            .collect::<Vec<_>>()
    );
    for t in &mehr.taeler {
        println!("  {:?} {}", t.ort.frei(), t.starts);
    }
    // Im Spielzeugkran gehen b und t_f nur als Produkt b*t_f ein: Das Optimum ist eine Linie.
    // Gleiches Ziel an anderem Ort zählt als eigenes Ergebnis, darum mehrere; alle mit
    // demselben Ziel und demselben b*t_f.
    let (b, t_f) = (id(&modell, "b"), id(&modell, "t_f"));
    let produkt = |t: &wirknetz_kern::Tal| {
        let w = |g| t.ort.frei().iter().find(|(x, _)| *x == g).unwrap().1;
        w(b) * w(t_f)
    };
    let erstes = &mehr.taeler[0];
    for t in &mehr.taeler {
        assert!((t.ort.ziel() - erstes.ort.ziel()).abs() <= 1e-9 * erstes.ort.ziel());
        assert!((produkt(t) - produkt(erstes)).abs() <= 1e-6 * produkt(erstes));
    }
    // Arbeitspunkt und 2^4 Rasterpunkte.
    assert_eq!(mehr.starts, 17);
    assert!(mehr.bestes.ort().zulaessig());
    assert!((mehr.bestes.ort().ziel() - einzeln.ort().ziel()).abs() <= 1e-6 * einzeln.ort().ziel());
}

#[test]
fn starts_ohne_loesung_werden_gezaehlt() {
    // Unterhalb von etwa a = 0.1142 hat der Betriebseingriff keine Lösung.
    let text = include_str!("../../modelle/getriebestufe_gerade.wn").replace(
        "groesse a      [m]     waehlbar",
        "groesse a      [m]     waehlbar 0.05..0.2",
    );
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let punkt = modell.punkt("AP2_Stufe1").unwrap();
    let namen: Vec<String> = punkt
        .werte()
        .iter()
        .map(|(g, _)| modell.groesse(*g).unwrap().name().to_owned())
        .collect();
    let bekannt: Vec<&str> = namen.iter().map(String::as_str).collect();
    let frage = Frage::aus_namen(&modell, &bekannt, &["sigH1"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &[])
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let ziel = Ziel {
        groesse: id(&modell, "sigH1"),
        richtung: Zielrichtung::Kleinstes,
    };
    let bf = BestesFrage::neu(
        &geprueft,
        ziel,
        &[id(&modell, "a")],
        Belegung::aus_punkt(punkt),
    )
    .unwrap();
    let mehr = Mehrstart::neu(&bf).unwrap().loese().unwrap();
    let uebersprungen = mehr
        .ausgaenge
        .iter()
        .filter(|(_, a)| matches!(a, Startausgang::Uebersprungen(_)))
        .count();
    println!(
        "Getriebe: {} Starts, {} übersprungen, bestes sigH1 {}",
        mehr.starts,
        uebersprungen,
        mehr.bestes.ort().ziel()
    );
    assert!(uebersprungen >= 1);
    assert_eq!(uebersprungen + mehr.gelaufen(), mehr.starts);
    assert!(mehr.bestes.ort().ziel().is_finite());
}
