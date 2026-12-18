//! Abnahme M10 Teil 2: Verläufe mit Größen mit Vorzeichen. Über eine positive Größe in
//! Faktoren, über eine Größe mit Vorzeichen linear in Werten; Kurzform einer gesuchten
//! Größe mit Vorzeichen als Gerade, Übergänge beim Nulldurchgang des Abstands.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen; exakte Werte"
)]

use wirknetz_kern::{
    Belegung, Ende, Frage, GroesseId, Kreuzung, Modell, Nachweiswert, Ort, Stelle, Struktur,
    Tragweitengrenze, Verlauf, VerlaufFehler, Verlaufsfrage, Verlaufspunkt, Wertart, Wirkform,
    lies_modell, verlauf,
};

const VORZEICHEN: &str = include_str!("../../pruefung/modelle/getriebestufe_vorzeichen.wn");

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell
        .groesse_id(name)
        .unwrap_or_else(|| panic!("Größe {name} fehlt"))
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        ((ist - soll) / soll).abs() <= toleranz,
        "{was}: {ist:.15e} statt {soll:.15e}"
    );
}

fn absolut(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist:.15e} statt {soll:.15e}"
    );
}

/// Faktor eines Punkts in einem Verlauf über eine positive Größe.
fn faktor(p: &Verlaufspunkt) -> f64 {
    p.stelle().faktor().unwrap()
}

/// Ob alle Punkte eines Verlaufs Stellen der Art `werte` (sonst Faktoren) haben.
fn stellen_sind_werte(v: &Verlauf, werte: bool) -> bool {
    v.punkte()
        .iter()
        .all(|p| matches!(p.stelle(), Stelle::Wert(_)) == werte)
}

/// Verlauf einer Frage mit bekannten Werten, gesuchten Größen und Nachweisen.
fn verlaufe(
    modell: &Modell,
    bekannt: &[(String, f64)],
    gesucht: &[&str],
    nachweise: &[&str],
    auftrag: impl Fn(GroesseId) -> Verlaufsfrage,
    ueber: &str,
) -> Result<Verlauf, VerlaufFehler> {
    let struktur = Struktur::neu(modell);
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| n.as_str()).collect();
    let frage = Frage::aus_namen(modell, &namen, gesucht)
        .unwrap()
        .mit_nachweisen_aus_namen(modell, nachweise)
        .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::neu();
    for (name, wert) in bekannt {
        belegung.setze(id(modell, name), *wert);
    }
    verlauf(&frage, &belegung, &auftrag(id(modell, ueber)))
}

/// Löst eine Frage und gibt den Wert der ersten gesuchten Größe.
fn loese(modell: &Modell, bekannt: &[(String, f64)], gesucht: &str) -> f64 {
    let struktur = Struktur::neu(modell);
    let namen: Vec<&str> = bekannt.iter().map(|(n, _)| n.as_str()).collect();
    let frage = Frage::aus_namen(modell, &namen, &[gesucht]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = Belegung::neu();
    for (name, wert) in bekannt {
        belegung.setze(id(modell, name), *wert);
    }
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    loesung.wert(id(modell, gesucht)).unwrap()
}

/// Werte des Punkts `AP2_Stufe1` mit Ersetzungen, ohne die Namen in `ohne`.
fn punkt(modell: &Modell, ersetzt: &[(&str, f64)], ohne: &[&str]) -> Vec<(String, f64)> {
    let mut werte: Vec<(String, f64)> = modell
        .punkt("AP2_Stufe1")
        .unwrap()
        .werte()
        .iter()
        .map(|(g, w)| (modell.name(*g).unwrap().to_owned(), *w))
        .filter(|(n, _)| !ohne.contains(&n.as_str()))
        .collect();
    for (name, wert) in ersetzt {
        match werte.iter_mut().find(|(n, _)| n == name) {
            Some(platz) => platz.1 = *wert,
            None => werte.push(((*name).to_owned(), *wert)),
        }
    }
    werte
}

#[test]
fn abnahme_12_und_13_xs_ueber_a_durch_null() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let bekannt = punkt(
        &modell,
        &[("z2", 70.0), ("m", 0.00275), ("a", 0.125), ("x_min", -0.3)],
        &[],
    );
    let v = verlaufe(
        &modell,
        &bekannt,
        &["xs", "x2"],
        &["Unterschnitt Rad"],
        |a| Verlaufsfrage::neu(a).mit_faktoren(0.99, 1.01),
        "a",
    )
    .unwrap();
    assert!(stellen_sind_werte(&v, false));
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig);
    assert_eq!(v.punkte().len(), 41);
    let xs = id(&modell, "xs");
    let werte: Vec<f64> = v
        .punkte()
        .iter()
        .map(|p| p.wert(xs).unwrap().wert())
        .collect();
    assert!(werte.iter().any(|w| *w < 0.0) && werte.iter().any(|w| *w > 0.0));
    assert!(werte.windows(2).all(|w| w[0] < w[1]), "xs steigt mit a");

    // Kurzform: Gerade in ln f durch den Ort mit dx_s / d ln a.
    let tragweite = v.tragweite(xs).unwrap();
    assert_eq!(tragweite.einfluss().form(), Wirkform::EinheitenJeRelativ);
    let ort = v.ort().unwrap();
    let xs0 = ort.wert(xs).unwrap().wert();
    relativ(xs0, -0.045_282_551_38, 1e-8, "xs am Ort");
    let spanne = werte.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - werte.iter().copied().fold(f64::INFINITY, f64::min);
    for p in v.punkte() {
        let kurz = xs0 + tragweite.einfluss().wert() * faktor(p).ln();
        let traegt = (kurz - p.wert(xs).unwrap().wert()).abs() <= 0.05 * spanne;
        let innen = |g: Tragweitengrenze, unten: bool| match g {
            Tragweitengrenze::Bei(f) => {
                let f = f.faktor().unwrap();
                if unten {
                    faktor(p) >= f
                } else {
                    faktor(p) <= f
                }
            }
            Tragweitengrenze::BisRandDesVerlaufs => true,
        };
        if innen(tragweite.unten(), true) && innen(tragweite.oben(), false) {
            assert!(traegt, "Kurzform trägt nicht bei {}", faktor(p));
        }
    }

    // Übergang von Unterschnitt Rad beim selben a wie die Rückwärtsfrage x2 = -0.3.
    let uebergang = v
        .uebergang(modell.block_id("Unterschnitt Rad").unwrap())
        .unwrap();
    let Kreuzung::Bei(Stelle::Faktor(f)) = uebergang.unten() else {
        panic!("Übergang unten erwartet: {uebergang:?}");
    };
    assert_eq!(uebergang.oben(), Kreuzung::KeinUebergangImVerlauf);
    let a = loese(
        &modell,
        &punkt(
            &modell,
            &[("z2", 70.0), ("m", 0.00275), ("x2", -0.3)],
            &["a"],
        ),
        "a",
    );
    relativ(0.125 * f, a, 1e-6, "a am Übergang");
    // Die Abstände der Punkte wechseln dort das Vorzeichen.
    for p in v.punkte() {
        let Nachweiswert::Abstand(abstand) = p.nachweise()[0] else {
            panic!("Abstand erwartet: {:?}", p.nachweise());
        };
        assert_eq!(abstand >= 0.0, faktor(p) >= f, "bei {}", faktor(p));
    }
}

#[test]
fn abnahme_14_parabel_ueber_werte() {
    let modell =
        lies_modell("quantity x [1] -5..5\nquantity y [1] -10..30\nblock P: y = x^2 - 4").unwrap();
    let v = verlaufe(
        &modell,
        &[("x".to_owned(), 0.0)],
        &["y"],
        &[],
        |x| Verlaufsfrage::neu(x).mit_werten(-3.0, 3.0).mit_punkten(41),
        "x",
    )
    .unwrap();
    assert!(stellen_sind_werte(&v, true));
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig);
    let punkte = v.punkte();
    assert_eq!(punkte.len(), 41);
    let y = id(&modell, "y");
    let werte: Vec<(f64, f64)> = punkte
        .iter()
        .map(|p| (p.x(), p.wert(y).unwrap().wert()))
        .collect();
    absolut(werte[0].0, -3.0, 1e-12, "erster Punkt");
    absolut(werte[40].0, 3.0, 1e-12, "letzter Punkt");
    let (x_min, y_min) = werte
        .iter()
        .copied()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    absolut(x_min, 0.0, 1e-12, "x am Minimum");
    absolut(y_min, -4.0, 1e-12, "kleinster Wert");
    for (links, rechts) in werte.iter().zip(werte.iter().rev()) {
        absolut(links.0, -rechts.0, 1e-12, "x symmetrisch");
        absolut(links.1, rechts.1, 1e-10, "y symmetrisch");
        absolut(links.1, links.0 * links.0 - 4.0, 1e-10, "y = x^2 - 4");
    }
    // Stellen sind Werte; am Ort ist die Steigung null, die Gerade trägt nur nahe dabei.
    assert_eq!(punkte[20].stelle(), Stelle::Wert(punkte[20].x()));
    let tragweite = v.tragweite(y).unwrap();
    assert_eq!(tragweite.einfluss().form(), Wirkform::Steigung);
    absolut(tragweite.einfluss().wert(), 0.0, 1e-12, "Steigung am Ort");
    let Tragweitengrenze::Bei(Stelle::Wert(oben)) = tragweite.oben() else {
        panic!("Grenze oben erwartet");
    };
    // |x^2| = 0.05 * Spanne (von -4 bis 5, also 9): x = sqrt(0.45).
    relativ(oben, 0.45_f64.sqrt(), 1e-5, "Tragweite oben");
}

#[test]
fn abnahme_15_positiv_ueber_vorzeichen_und_umgekehrt() {
    // Positive gesuchte über eine Größe mit Vorzeichen.
    let modell =
        lies_modell("quantity p [1] 0..\nquantity s [1] -1..1\nblock B: p = s + 2").unwrap();
    let v = verlaufe(
        &modell,
        &[("s".to_owned(), 0.0)],
        &["p"],
        &[],
        |s| Verlaufsfrage::neu(s).mit_werten(-0.5, 0.5).mit_punkten(11),
        "s",
    )
    .unwrap();
    assert!(stellen_sind_werte(&v, true));
    let p = id(&modell, "p");
    for punkt in v.punkte() {
        absolut(punkt.wert(p).unwrap().wert(), punkt.x() + 2.0, 1e-12, "p");
        assert_eq!(
            punkt.wert(p).unwrap().einfluss().form(),
            Wirkform::RelativJeEinheit
        );
    }
    // Kurzform 2 * exp(x / 2): weicht bei x = ±0.5 um rund 3 % ab, trägt also überall.
    let tragweite = v.tragweite(p).unwrap();
    relativ(tragweite.einfluss().wert(), 0.5, 1e-12, "d ln p / ds");
    assert_eq!(tragweite.unten(), Tragweitengrenze::BisRandDesVerlaufs);
    assert_eq!(tragweite.oben(), Tragweitengrenze::BisRandDesVerlaufs);
    // Vorgabe über eine Größe mit Vorzeichen: ihr ganzer Bereich.
    let ganz = verlaufe(
        &modell,
        &[("s".to_owned(), 0.0)],
        &["p"],
        &[],
        |s| Verlaufsfrage::neu(s).mit_punkten(5),
        "s",
    )
    .unwrap();
    let xs: Vec<f64> = ganz.punkte().iter().map(Verlaufspunkt::x).collect();
    assert_eq!(xs, vec![-1.0, -0.5, 0.0, 0.5, 1.0]);

    // Gesuchte mit Vorzeichen über eine positive Größe: s = ln q ist eine Gerade in ln f.
    let modell =
        lies_modell("quantity q [1] 0..\nquantity s [1] -10..10\nblock L: s = ln(q)").unwrap();
    let v = verlaufe(
        &modell,
        &[("q".to_owned(), 1.0)],
        &["s"],
        &[],
        |q| Verlaufsfrage::neu(q).mit_faktoren(0.5, 2.0),
        "q",
    )
    .unwrap();
    assert!(stellen_sind_werte(&v, false));
    let s = id(&modell, "s");
    for punkt in v.punkte() {
        absolut(
            punkt.wert(s).unwrap().wert(),
            faktor(punkt).ln(),
            1e-12,
            "s",
        );
    }
    let tragweite = v.tragweite(s).unwrap();
    assert_eq!(tragweite.einfluss().form(), Wirkform::EinheitenJeRelativ);
    relativ(tragweite.einfluss().wert(), 1.0, 1e-12, "ds / d ln q");
    assert_eq!(tragweite.unten(), Tragweitengrenze::BisRandDesVerlaufs);
    assert_eq!(tragweite.oben(), Tragweitengrenze::BisRandDesVerlaufs);
}

#[test]
fn spanne_passt_zur_wertart() {
    let modell =
        lies_modell("quantity p [1] 0..\nquantity s [1] -1..1\nblock B: p = s + 2").unwrap();
    let fehler = verlaufe(
        &modell,
        &[("s".to_owned(), 0.0)],
        &["p"],
        &[],
        |s| Verlaufsfrage::neu(s).mit_faktoren(0.5, 2.0),
        "s",
    )
    .unwrap_err();
    assert!(matches!(
        fehler,
        VerlaufFehler::SpanneUnpassend {
            wertart: Wertart::MitVorzeichen,
            ..
        }
    ));
    // Über eine positive Größe geht auch eine Spanne in Werten (lineare Achse): der Kern
    // rechnet sie in Faktoren um den Ort um.
    let v = verlaufe(
        &modell,
        &[("p".to_owned(), 2.0)],
        &["s"],
        &[],
        |p| Verlaufsfrage::neu(p).mit_werten(1.0, 3.0),
        "p",
    )
    .unwrap();
    let (erste, letzte) = (v.punkte().first().unwrap(), v.punkte().last().unwrap());
    relativ(faktor(erste), 0.5, 1e-9, "unterer Faktor");
    relativ(faktor(letzte), 1.5, 1e-9, "oberer Faktor");
    for (von, bis) in [(-2.0, 0.5), (0.1, 0.5), (-0.5, f64::NAN)] {
        let fehler = verlaufe(
            &modell,
            &[("s".to_owned(), 0.0)],
            &["p"],
            &[],
            |s| Verlaufsfrage::neu(s).mit_werten(von, bis),
            "s",
        )
        .unwrap_err();
        assert!(
            matches!(fehler, VerlaufFehler::WerteUngueltig { .. }),
            "{von}..{bis}: {fehler:?}"
        );
        assert!(!fehler.to_string().is_empty());
    }
}
