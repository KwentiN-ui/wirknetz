//! Abnahme M10 Teil 1: Größen mit Vorzeichen und null. Lesen, Lösen in `x` bezogen auf die
//! Bereichsbreite, Wirkung in vier Formen, Nachweise mit Abstand, Abgleich-Fehler.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::similar_names,
    clippy::float_cmp,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen; exakte Grenzen"
)]

use wirknetz_kern::{
    AbgleichFehler, Abgleichsfrage, AbstandErsterOrdnung, Antwort, BausteinFehler, Belegung,
    Bewertung, Frage, GroesseId, LeseUrsache, Modell, Ort, RechenFehler, Richtung, Rolle, Struktur,
    Wertart, Wirkform, Zustand, gleiche_ab, lies_modell,
};

const GERADE: &str = include_str!("../../modelle/getriebestufe_gerade.wn");
const VORZEICHEN: &str = include_str!("../../pruefung/modelle/getriebestufe_vorzeichen.wn");

const ALPHA: f64 = 0.349_065_850_398_865_9;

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

/// Ergebnis einer Frage: Werte der gesuchten Größen und die Antwort.
struct Gerechnet {
    werte: Vec<f64>,
    antwort: Antwort,
}

/// Löst eine Frage mit bekannten Werten, gesuchten Größen und Nachweisen.
fn rechne(
    modell: &Modell,
    bekannt: &[(String, f64)],
    gesucht: &[&str],
    nachweise: &[&str],
) -> Result<Gerechnet, RechenFehler> {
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
    let loesung = Ort::neu(&frage, &belegung)?.loese()?;
    let werte = gesucht
        .iter()
        .map(|n| loesung.wert(id(modell, n)).unwrap())
        .collect::<Vec<f64>>();
    assert!(
        werte.iter().all(|w| w.is_finite()),
        "nicht endlich: {werte:?}"
    );
    Ok(Gerechnet {
        werte,
        antwort: Antwort::aus(&loesung).unwrap(),
    })
}

/// Werte des Punkts `AP2_Stufe1`, mit Ersetzungen; Namen ohne Wert in `ohne` fehlen.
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

/// Fall 2 der Abnahme: z2 = 70, m = 0.00275, a wie angegeben.
fn fall_2(modell: &Modell, a: f64, x_min: f64) -> Vec<(String, f64)> {
    punkt(
        modell,
        &[("z2", 70.0), ("m", 0.00275), ("a", a), ("x_min", x_min)],
        &[],
    )
}

#[test]
fn wertart_aus_dem_bereich() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let wertart = |n: &str| modell.groesse(id(&modell, n)).unwrap().wertart();
    for name in ["xs", "x1", "x2", "k", "x_min"] {
        assert_eq!(wertart(name), Wertart::MitVorzeichen, "{name}");
    }
    for name in ["a", "atw", "epsa", "sigH1"] {
        assert_eq!(wertart(name), Wertart::Positiv, "{name}");
    }
    assert_eq!(
        modell
            .groesse(id(&modell, "x2"))
            .unwrap()
            .bereich()
            .unwrap()
            .mitte(),
        0.5
    );
    // Ein Bereich ab null ist positiv (die Null gehört nicht dazu); ohne Bereich frei.
    let null = lies_modell("quantity z [1] 0..1\nquantity f [1]\nblock B: z = 1 + f").unwrap();
    assert_eq!(
        null.groesse(id(&null, "z")).unwrap().wertart(),
        Wertart::Positiv
    );
    assert_eq!(
        null.groesse(id(&null, "f")).unwrap().wertart(),
        Wertart::MitVorzeichen
    );
    for falsch in ["0..0", "-1..-1", "1..-1"] {
        let f = lies_modell(&format!("quantity z [1] {falsch}")).unwrap_err();
        assert!(
            matches!(f.ursache, LeseUrsache::Modell(_)),
            "{falsch}: {f:?}"
        );
    }
    // Positive Größen dürfen weiter einen Bereich aus einem Punkt haben.
    assert!(lies_modell("quantity z [1] 2..2").is_ok());
}

#[test]
fn abnahme_1_ap2_wie_das_alte_modell() {
    let gesucht = ["sigH1", "sigH2", "x1", "x2", "epsa", "KV"];
    let alt = lies_modell(GERADE).unwrap();
    let neu = lies_modell(VORZEICHEN).unwrap();
    let soll = rechne(&alt, &punkt(&alt, &[], &[]), &gesucht, &[]).unwrap();
    let ist = rechne(&neu, &punkt(&neu, &[], &["x_min"]), &gesucht, &[]).unwrap();
    for ((name, i), s) in gesucht.iter().zip(&ist.werte).zip(&soll.werte) {
        relativ(*i, *s, 1e-10, name);
    }
}

const GEOMETRIE: [&str; 5] = ["atw", "xs", "x1", "x2", "k"];

#[test]
fn abnahme_2_und_3_profilverschiebung_negativ_und_null() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let fall = rechne(&modell, &fall_2(&modell, 0.125, -2.0), &GEOMETRIE, &[]).unwrap();
    let soll = [
        0.346_307_920_6,
        -0.045_282_551_38,
        0.211_466_456_9,
        -0.256_749_008_3,
        0.000_171_994_074_7,
    ];
    for ((name, ist), soll) in GEOMETRIE.iter().zip(&fall.werte).zip(soll) {
        relativ(*ist, soll, 1e-8, name);
    }

    let null = rechne(&modell, &fall_2(&modell, 0.125_125, -2.0), &GEOMETRIE, &[]).unwrap();
    absolut(null.werte[1], 0.0, 1e-10, "xs");
    absolut(null.werte[4], 0.0, 1e-10, "k");
    relativ(null.werte[2], 0.223_965_981_5, 1e-8, "x1");
    relativ(null.werte[3], -0.223_965_981_5, 1e-8, "x2");
}

#[test]
fn abnahme_4_rueckwaerts() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let ohne_a = |name: &str, wert: f64| {
        punkt(
            &modell,
            &[("z2", 70.0), ("m", 0.00275), (name, wert)],
            &["a"],
        )
    };
    let aus_xs = rechne(&modell, &ohne_a("xs", 0.0), &["a"], &[]).unwrap();
    relativ(aus_xs.werte[0], 0.125_125, 1e-10, "a aus xs = 0");
    let aus_x2 = rechne(&modell, &ohne_a("x2", -0.385_345_551_2), &["a", "x1"], &[]).unwrap();
    relativ(aus_x2.werte[0], 0.1245, 1e-8, "a aus x2");

    // Positive gesuchte über eine bekannte mit Vorzeichen: relative Änderung je Einheit.
    let ueber_xs = aus_xs.antwort.ergebnisse()[0]
        .wirkung(id(&modell, "xs"))
        .unwrap()
        .einfluss();
    assert_eq!(ueber_xs.form(), Wirkform::RelativJeEinheit);
    let h = 1e-4;
    let a_bei = |xs: f64| {
        rechne(&modell, &ohne_a("xs", xs), &["a"], &[])
            .unwrap()
            .werte[0]
    };
    let differenz = (a_bei(h).ln() - a_bei(-h).ln()) / (2.0 * h);
    relativ(ueber_xs.wert(), differenz, 1e-6, "d ln a / d xs");
    assert_eq!(ueber_xs.richtung(), Richtung::Steigt);

    // Zwei Größen mit Vorzeichen: Steigung dx1/dx2.
    let ueber_x2 = aus_x2.antwort.ergebnisse()[1]
        .wirkung(id(&modell, "x2"))
        .unwrap()
        .einfluss();
    assert_eq!(ueber_x2.form(), Wirkform::Steigung);
    let x1_bei = |x2: f64| {
        rechne(&modell, &ohne_a("x2", x2), &["a", "x1"], &[])
            .unwrap()
            .werte[1]
    };
    let x2 = -0.385_345_551_2;
    let differenz = (x1_bei(x2 + h) - x1_bei(x2 - h)) / (2.0 * h);
    relativ(ueber_x2.wert(), differenz, 1e-6, "dx1/dx2");
}

#[test]
fn abnahme_5_wirkung_und_waage_in_ihrer_form() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let nachweise = ["Unterschnitt Rad", "Flanke Ritzel"];
    let fall = rechne(
        &modell,
        &fall_2(&modell, 0.125, -0.3),
        &GEOMETRIE,
        &nachweise,
    )
    .unwrap();
    let x2 = fall.antwort.ergebnis(id(&modell, "x2")).unwrap();
    let ueber_a = x2.wirkung(id(&modell, "a")).unwrap();
    let einfluss = ueber_a.einfluss();
    assert_eq!(einfluss.form(), Wirkform::EinheitenJeRelativ);
    // dx2 / d ln a gegen den Differenzenquotienten.
    let h = 1e-6;
    let x2_bei = |a: f64| {
        rechne(&modell, &fall_2(&modell, a, -0.3), &["x2"], &[])
            .unwrap()
            .werte[0]
    };
    let differenz =
        (x2_bei(0.125 * (1.0 + h)) - x2_bei(0.125 * (1.0 - h))) / ((1.0 + h).ln() - (1.0 - h).ln());
    relativ(einfluss.wert(), differenz, 1e-6, "dx2 / d ln a");
    assert_eq!(einfluss.richtung(), Richtung::Steigt);
    // Bezogen auf die Bereichsbreite 3 von x2.
    relativ(einfluss.bezogen(), einfluss.wert() / 3.0, 1e-12, "bezogen");
    let summe: f64 = ueber_a
        .waage()
        .iter()
        .map(wirknetz_kern::Beitrag::wert)
        .sum();
    relativ(summe, einfluss.wert(), 1e-10, "Summe der Waage");

    // Wirkung einer positiven gesuchten über eine positive bekannte bleibt der Exponent.
    let atw = fall.antwort.ergebnis(id(&modell, "atw")).unwrap();
    assert_eq!(
        atw.wirkung(id(&modell, "a")).unwrap().einfluss().form(),
        Wirkform::Exponent
    );

    // x_min wirkt auf nichts Gesuchtes, nur auf den Abstand des Nachweises.
    let x_min = id(&modell, "x_min");
    for ergebnis in fall.antwort.ergebnisse() {
        assert!(ergebnis.wirkung(x_min).is_none());
    }
    let nachweis = fall
        .antwort
        .nachweis(modell.block_id("Unterschnitt Rad").unwrap())
        .unwrap();
    let Ok(Bewertung::Abstand(spielraum)) = nachweis.bewertung() else {
        panic!("Abstand erwartet: {:?}", nachweis.bewertung());
    };
    let ueber_x_min = spielraum.grenzabstand(x_min).unwrap();
    assert_eq!(ueber_x_min.einfluss().form(), Wirkform::Steigung);
    absolut(ueber_x_min.einfluss().wert(), -1.0, 1e-12, "dA / dx_min");
    // Abstand null bei x_min = x2.
    let AbstandErsterOrdnung::Wert(grenze) = ueber_x_min.abstand() else {
        panic!("Wert erwartet: {:?}", ueber_x_min.abstand());
    };
    relativ(grenze, -0.256_749_008_3, 1e-8, "x_min an der Grenze");
    // Über a: dA / d ln a = dx2 / d ln a, die Näherung ist ein Faktor.
    let ueber_a = spielraum.grenzabstand(id(&modell, "a")).unwrap();
    assert_eq!(ueber_a.einfluss().form(), Wirkform::EinheitenJeRelativ);
    relativ(ueber_a.einfluss().wert(), differenz, 1e-6, "dA / d ln a");
    let AbstandErsterOrdnung::Faktor(f) = ueber_a.abstand() else {
        panic!("Faktor erwartet: {:?}", ueber_a.abstand());
    };
    relativ(f, (-spielraum.abstand() / differenz).exp(), 1e-6, "Faktor");
}

#[test]
fn abnahme_6_nachweis_mit_abstand() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let nachweise = ["Unterschnitt Rad", "Flanke Ritzel"];
    let bewertung = |x_min: f64, block: &str| {
        let fall = rechne(&modell, &fall_2(&modell, 0.125, x_min), &["x2"], &nachweise).unwrap();
        fall.antwort
            .nachweis(modell.block_id(block).unwrap())
            .unwrap()
            .bewertung()
            .unwrap()
            .clone()
    };
    let Bewertung::Abstand(erfuellt) = bewertung(-0.3, "Unterschnitt Rad") else {
        panic!("Abstand erwartet");
    };
    relativ(erfuellt.abstand(), 0.043_250_991_7, 1e-8, "Abstand");
    assert_eq!(erfuellt.zustand(), Zustand::Erfuellt);
    let Bewertung::Abstand(verletzt) = bewertung(-0.2, "Unterschnitt Rad") else {
        panic!("Abstand erwartet");
    };
    assert!(verletzt.abstand() < 0.0);
    assert_eq!(verletzt.zustand(), Zustand::Verletzt);
    let Bewertung::Auslastung(flanke) = bewertung(-0.3, "Flanke Ritzel") else {
        panic!("Auslastung erwartet");
    };
    assert!(flanke.auslastung() > 0.0);

    // Ein Abstand hat keine Auslastung.
    let unterschnitt = bewertung(-0.3, "Unterschnitt Rad");
    assert!(unterschnitt.auslastung().is_none());
    assert!(unterschnitt.abstand().is_some());
}

/// Kleines Modell mit Größen mit Vorzeichen.
fn klein(text: &str) -> Modell {
    lies_modell(text).unwrap()
}

#[test]
fn abnahme_7_kleine_modelle() {
    let modell = klein(
        "quantity x [1] -10..10\nquantity y [1] -10..10\nblock A: x + y = 1\nblock B: x - y = 3",
    );
    let xy = rechne(&modell, &[], &["x", "y"], &[]).unwrap();
    absolut(xy.werte[0], 2.0, 1e-12, "x");
    absolut(xy.werte[1], -1.0, 1e-12, "y");

    let parabel = |bereich: &str| {
        klein(&format!(
            "quantity x [1] {bereich}\nquantity y [1] -10..30\nblock P: y = x^2 - 4"
        ))
    };
    let modell = parabel("-5..5");
    let y = rechne(&modell, &[("x".to_owned(), 1.0)], &["y"], &[]).unwrap();
    absolut(y.werte[0], -3.0, 1e-12, "y");
    for (bereich, soll) in [("-5..0", -2.0), ("0..5", 2.0)] {
        let modell = parabel(bereich);
        let x = rechne(&modell, &[("y".to_owned(), 0.0)], &["x"], &[]).unwrap();
        absolut(x.werte[0], soll, 1e-12, bereich);
    }
}

#[test]
fn abnahme_8_null_und_negativ_als_bekannter_wert() {
    let modell = klein("quantity p [1] 0..\nquantity s [1] -1..1\nblock B: p = s + 2");
    for (s, p) in [(0.0, 2.0), (-0.5, 1.5)] {
        let r = rechne(&modell, &[("s".to_owned(), s)], &["p"], &[]).unwrap();
        absolut(r.werte[0], p, 1e-12, "p");
    }
    let fehler = rechne(&modell, &[("p".to_owned(), 0.0)], &["s"], &[])
        .err()
        .unwrap();
    assert!(
        matches!(&fehler, RechenFehler::NichtPositiv { name, .. } if name == "p"),
        "{fehler:?}"
    );
    // Außerhalb des Bereichs bleibt es der bekannte Fehler.
    let fehler = rechne(&modell, &[("s".to_owned(), -2.0)], &["p"], &[])
        .err()
        .unwrap();
    assert!(matches!(fehler, RechenFehler::AusserhalbBereich { .. }));
}

#[test]
fn abnahme_9_ohne_wert_nennt_block_und_groesse() {
    let modell = klein("quantity x [1] -1..1\nquantity y [1] 0..\nblock Wurzel: y = sqrt(x)");
    let fehler = rechne(&modell, &[("x".to_owned(), -0.5)], &["y"], &[])
        .err()
        .unwrap();
    let text = fehler.to_string();
    assert!(text.contains("Wurzel"), "{text}");
    assert!(text.contains("x = -0.5"), "{text}");
    assert!(!text.contains("NaN"), "{text}");

    // Die Lösung verlangte x < 0: y mit Vorzeichen ist bekannt und negativ.
    let modell = klein("quantity x [1] -1..1\nquantity y [1] -1..1\nblock Wurzel: y = sqrt(x)");
    let fehler = rechne(&modell, &[("y".to_owned(), -0.5)], &["x"], &[])
        .err()
        .unwrap();
    let text = fehler.to_string();
    assert!(text.contains("Wurzel"), "{text}");
    assert!(!text.contains("NaN"), "{text}");

    // ln(0) und Teilen durch null ebenso.
    let modell = klein("quantity x [1] -1..1\nquantity y [1] -10..10\nblock Log: y = ln(x)");
    let fehler = rechne(&modell, &[("x".to_owned(), 0.0)], &["y"], &[])
        .err()
        .unwrap();
    assert!(fehler.to_string().contains("Log"), "{fehler}");
    let modell = klein("quantity x [1] -1..1\nquantity y [1] -10..10\nblock Bruch: y = 1/x");
    let fehler = rechne(&modell, &[("x".to_owned(), 0.0)], &["y"], &[])
        .err()
        .unwrap();
    assert!(fehler.to_string().contains("Bruch"), "{fehler}");
    // Ganzzahlige Potenzen negativer Werte haben einen Wert.
    let modell = klein("quantity x [1] -1..1\nquantity y [1] -10..10\nblock K: y = x^3");
    let r = rechne(&modell, &[("x".to_owned(), -0.5)], &["y"], &[]).unwrap();
    absolut(r.werte[0], -0.125, 1e-15, "y");
}

const ABGLEICH: &str = "quantity e [1] 1..10
quantity g [1] 0..
quantity c [1] 0..
quantity s [1] -1..1
block B: g = c*e*(1 + s)
data D: e, g
row D: 1, 2
row D: 2, 4
data Mit: s, g
row Mit: -0.5, 1
row Mit: 0, 2
";

#[test]
fn abnahme_10_abgleich_mit_vorzeichen_noch_nicht() {
    let modell = klein(ABGLEICH);
    let struktur = Struktur::neu(&modell);
    let rollen = [("e", Rolle::Eingestellt), ("g", Rolle::Gemessen)];
    let frage =
        Abgleichsfrage::aus_namen(&modell, "D", &rollen, &[("c", 1.0)], &[("s", 0.0)]).unwrap();
    let fehler = gleiche_ab(&struktur, &frage).unwrap_err();
    assert!(
        matches!(&fehler, AbgleichFehler::VorzeichenNochNicht { name } if name == "s"),
        "{fehler:?}"
    );
    assert!(fehler.to_string().contains("\"s\""));
    // Eingestellt mit Vorzeichen ebenso.
    let rollen = [("s", Rolle::Eingestellt), ("g", Rolle::Gemessen)];
    let frage =
        Abgleichsfrage::aus_namen(&modell, "Mit", &rollen, &[("e", 1.0)], &[("c", 1.0)]).unwrap();
    assert!(matches!(
        gleiche_ab(&struktur, &frage).unwrap_err(),
        AbgleichFehler::VorzeichenNochNicht { .. }
    ));
    // Fest vorgegeben, auch mit null, ist erlaubt.
    let frage = Abgleichsfrage::aus_namen(
        &modell,
        "D",
        &[("e", Rolle::Eingestellt), ("g", Rolle::Gemessen)],
        &[("s", 0.0)],
        &[("c", 1.0)],
    )
    .unwrap();
    let abgleich = gleiche_ab(&struktur, &frage).unwrap();
    relativ(
        abgleich.frei(id(&modell, "c")).unwrap().wert(),
        2.0,
        1e-8,
        "c",
    );
}

#[test]
fn bausteine_gleichsetzen_schneidet_die_bereiche() {
    let baustein = "component Glied
  port x [1] -1..1
  port y [1]
  block R: y = 2 + x
end
";
    let fehler = |rest: &str| {
        let f = lies_modell(&format!("{baustein}{rest}")).unwrap_err();
        match f.ursache {
            LeseUrsache::Baustein(b) => b,
            andere => panic!("Bausteinfehler erwartet, nicht {andere:?}"),
        }
    };
    // Zwei Bereiche verschiedener Wertart schneiden sich; der Schnitt gibt die Wertart.
    let modell = lies_modell(&format!(
        "{baustein}quantity q [1] 0.5..2\npart g: Glied (x = q)"
    ))
    .unwrap();
    let q = modell.groesse(id(&modell, "q")).unwrap();
    assert_eq!(q.wertart(), Wertart::Positiv);
    assert_eq!(q.bereich().and_then(|b| b.geschlossen()), Some((0.5, 1.0)));
    assert!(matches!(
        fehler("quantity q [1] 2..3\npart g: Glied (x = q)"),
        BausteinFehler::BereichLeer { .. }
    ));
    // Hat nur eine Seite einen Bereich, gilt er: innen -1..1, außen ohne Bereich macht
    // die Größe außen zu einer mit Vorzeichen.
    let modell = lies_modell(&format!("{baustein}quantity q [1]\npart g: Glied (x = q)")).unwrap();
    let q = modell.groesse(id(&modell, "q")).unwrap();
    assert_eq!(q.wertart(), Wertart::MitVorzeichen);
    let r = rechne(&modell, &[("q".to_owned(), 0.0)], &["g.y"], &[]).unwrap();
    absolut(r.werte[0], 2.0, 1e-12, "g.y");
    // Außen mit Bereich, innen ohne: der Bereich außen bleibt.
    let modell = lies_modell(&format!(
        "{baustein}quantity q [1] -1..1\npart g: Glied (y = q)"
    ))
    .unwrap();
    assert_eq!(
        modell.groesse(id(&modell, "q")).unwrap().wertart(),
        Wertart::MitVorzeichen
    );
    // Der Schnitt zweier Bereiche mit Vorzeichen braucht eine Breite.
    assert!(matches!(
        fehler("quantity q [1] -2..-1\npart g: Glied (x = q)"),
        BausteinFehler::BereichLeer { .. }
    ));
    let modell = lies_modell(&format!(
        "{baustein}quantity q [1] -0.5..2\npart g: Glied (x = q)"
    ))
    .unwrap();
    let q = modell.groesse(id(&modell, "q")).unwrap();
    assert_eq!(q.bereich().unwrap().untere(), Some(-0.5));
    assert_eq!(q.bereich().unwrap().obere(), Some(1.0));
    let r = rechne(&modell, &[("q".to_owned(), -0.5)], &["g.y"], &[]).unwrap();
    absolut(r.werte[0], 1.5, 1e-12, "g.y");
}

#[test]
fn datenzellen_mit_vorzeichen() {
    let modell = klein(ABGLEICH);
    assert!(modell.datenreihe_id("Mit").is_some());
    let falsch = lies_modell(
        "quantity e [1] 0..\nquantity g [1] 0..\nblock B: g = e\ndata D: e, g\nrow D: 0, 1",
    );
    assert!(falsch.is_err());
}

#[test]
fn alpha_im_punkt() {
    let modell = lies_modell(VORZEICHEN).unwrap();
    let werte = punkt(&modell, &[], &[]);
    let alpha = werte.iter().find(|(n, _)| n == "alpha").unwrap().1;
    assert_eq!(alpha, ALPHA);
}
