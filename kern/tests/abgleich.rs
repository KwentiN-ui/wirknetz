//! Abnahme M5 Teil A: Abgleich des Messgeräts mit dem Feldversuch. Sollwerte aus der
//! Referenzrechnung `messgeraet_abgleich_check.py` (scipy), Toleranzen wie im Auftrag.
//! Abweichung vom Messgerät: `w` hat den Bereich 1e-9..0.1 statt 1e-6..0.1, sonst
//! verbietet der Bereich von `w` große E (bei E = 1e13 ist w = 5e-8 m).
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;

use wirknetz_kern::{
    Abgleich, AbgleichFehler, Abgleichsfrage, Festlegung, Frage, GroesseId, Halt, Modell, Ort,
    Rand, Rolle, Stand, Struktur, Vergleich, Vorgabe, gleiche_ab, lies_modell,
};

const MODELL: &str = include_str!("../../modelle/messgeraet_feld.wn");

const FEST: [(&str, f64); 5] = [
    ("L", 0.2),
    ("c", 0.01),
    ("b", 0.076),
    ("h", 0.0133),
    ("gE", 9.81),
];
const ROLLEN: [(&str, Rolle); 2] = [("last", Rolle::Eingestellt), ("U", Rolle::Gemessen)];

fn modell() -> Modell {
    lies_modell(MODELL).unwrap()
}

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist} statt {soll} (±{toleranz})"
    );
}

fn abgleich(
    modell: &Modell,
    reihe: &str,
    fest: &[(&str, f64)],
    frei: &[(&str, f64)],
) -> Result<Abgleich, AbgleichFehler> {
    let frage = Abgleichsfrage::aus_namen(modell, reihe, &ROLLEN, fest, frei)?;
    gleiche_ab(&Struktur::neu(modell), &frage)
}

fn wert(modell: &Modell, abgleich: &Abgleich, name: &str) -> f64 {
    abgleich.frei(id(modell, name)).unwrap().wert()
}

fn sigma(modell: &Modell, abgleich: &Abgleich, name: &str) -> f64 {
    match abgleich.frei(id(modell, name)).unwrap().halt() {
        Halt::Fest { sigma_ln } | Halt::Schwach { sigma_ln } => sigma_ln,
        andere @ (Halt::Unbestimmt | Halt::OhneStreuung | Halt::AmRand { .. }) => {
            panic!("{name}: Halt {andere:?}")
        }
    }
}

/// N bei `last` mit den abgeglichenen Werten als gewöhnliche Frage.
fn n_bei(modell: &Modell, abgleich: &Abgleich, last: f64) -> f64 {
    let struktur = Struktur::neu(modell);
    let frage = Frage::aus_namen(modell, &["L", "c", "b", "h", "gE", "E", "last"], &["N"]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = abgleich.belegung().clone();
    belegung.setze(id(modell, "last"), last);
    let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
    loesung.wert(id(modell, "N")).unwrap()
}

fn pruefe_fall_1(modell: &Modell, ergebnis: &Abgleich) {
    nahe(wert(modell, ergebnis, "kd"), 162.0, 3.0, "kd");
    nahe(wert(modell, ergebnis, "E"), 4.43e9, 0.1e9, "E");
    nahe(ergebnis.rms_ln(), 0.0087, 0.0003, "rms");
    assert!(matches!(
        ergebnis.frei(id(modell, "kd")).unwrap().halt(),
        Halt::Schwach { .. }
    ));
    assert!(matches!(
        ergebnis.frei(id(modell, "E")).unwrap().halt(),
        Halt::Schwach { .. }
    ));
    nahe(sigma(modell, ergebnis, "kd"), 0.63, 0.05, "sigma kd");
    nahe(sigma(modell, ergebnis, "E"), 0.65, 0.05, "sigma E");
    let modellwerte: Vec<f64> = ergebnis
        .vergleiche()
        .iter()
        .map(Vergleich::modell)
        .collect();
    for (ist, soll) in modellwerte.iter().zip([0.0626, 0.0907, 0.1183, 0.1455]) {
        nahe(*ist, soll, 0.0003, "Modellwert");
    }
    assert_eq!(modellwerte.len(), 4);
    assert!(
        ergebnis
            .vergleiche()
            .iter()
            .all(|v| v.stand() == Stand::OhneUnschaerfe)
    );
    nahe(n_bei(modell, ergebnis, 95.5), 0.045, 0.003, "N");
}

#[test]
fn fall_1_ab_zwei() {
    let modell = modell();
    let ergebnis = abgleich(
        &modell,
        "Feld_ab_zwei",
        &FEST,
        &[("kd", 1000.0), ("E", 3e9)],
    )
    .unwrap();
    pruefe_fall_1(&modell, &ergebnis);
}

#[test]
fn fall_2_alle_fuenf_ungewichtet() {
    let modell = modell();
    let ergebnis = abgleich(&modell, "Feldversuch", &FEST, &[("kd", 1000.0), ("E", 3e9)]).unwrap();
    assert_eq!(
        ergebnis.frei(id(&modell, "E")).unwrap().halt(),
        Halt::AmRand { rand: Rand::Oben }
    );
    assert!(ergebnis.begrenzt_durch().is_empty());
    nahe(ergebnis.rms_ln(), 0.042, 0.002, "rms");
    nahe(
        100.0 * ergebnis.vergleiche()[0].abweichung(),
        8.4,
        0.5,
        "Abweichung erste Zeile in %",
    );
}

#[test]
fn fall_3_gewichtet() {
    let modell = modell();
    let ergebnis = abgleich(
        &modell,
        "Feld_gewichtet",
        &FEST,
        &[("kd", 1000.0), ("E", 3e9)],
    )
    .unwrap();
    assert!(ergebnis.gewichtet());
    nahe(wert(&modell, &ergebnis, "kd"), 125.0, 3.0, "kd");
    nahe(wert(&modell, &ergebnis, "E"), 3.37e9, 0.1e9, "E");
    for (name, soll) in [("kd", 0.21), ("E", 0.22)] {
        assert!(matches!(
            ergebnis.frei(id(&modell, name)).unwrap().halt(),
            Halt::Fest { .. }
        ));
        nahe(sigma(&modell, &ergebnis, name), soll, 0.03, name);
    }
    nahe(
        ergebnis.summe_normiert(),
        8.9,
        0.3,
        "Summe der normierten Restquadrate",
    );
    nahe(n_bei(&modell, &ergebnis, 95.5), 0.058, 0.003, "N");
    assert_eq!(ergebnis.vergleiche()[2].stand(), Stand::Ausserhalb);
}

#[test]
fn fall_4_e_und_b_nur_gemeinsam() {
    let modell = modell();
    let fest: Vec<(&str, f64)> = FEST.iter().copied().filter(|(n, _)| *n != "b").collect();
    let frei = [("kd", 1000.0), ("E", 3e9), ("b", 0.076)];
    let ergebnis = abgleich(&modell, "Feld_ab_zwei", &fest, &frei).unwrap();
    let unbestimmt: Vec<_> = ergebnis
        .freiheiten()
        .iter()
        .filter(|f| f.festlegung() == Festlegung::Unbestimmt)
        .collect();
    assert_eq!(unbestimmt.len(), 1, "{:?}", ergebnis.freiheiten());
    let anteil = |name: &str| {
        let g = id(&modell, name);
        unbestimmt[0]
            .anteile()
            .iter()
            .find(|(h, _)| *h == g)
            .unwrap()
            .1
    };
    nahe(anteil("E").abs(), 0.707, 0.01, "Anteil E");
    nahe(anteil("b").abs(), 0.707, 0.01, "Anteil b");
    assert!(
        anteil("E") * anteil("b") < 0.0,
        "Vorzeichen entgegengesetzt"
    );
    assert!(anteil("kd").abs() < 0.01, "Anteil kd {}", anteil("kd"));
    for name in ["E", "b"] {
        assert_eq!(
            ergebnis.frei(id(&modell, name)).unwrap().halt(),
            Halt::Unbestimmt
        );
    }
    let fall_1 = abgleich(
        &modell,
        "Feld_ab_zwei",
        &FEST,
        &[("kd", 1000.0), ("E", 3e9)],
    )
    .unwrap();
    let produkt = |a: &Abgleich, b: f64| wert(&modell, a, "E") * b;
    let verhaeltnis = produkt(&ergebnis, wert(&modell, &ergebnis, "b")) / produkt(&fall_1, 0.076);
    nahe(verhaeltnis, 1.0, 0.02, "E·b gegen Fall 1");
    // Die unbestimmte Kombination E/b bleibt am Start stehen.
    let quotient = wert(&modell, &ergebnis, "E") / wert(&modell, &ergebnis, "b");
    nahe(quotient / (3e9 / 0.076), 1.0, 1e-6, "E/b am Start");
}

#[test]
fn fall_5_start_weit_weg() {
    let modell = modell();
    let ergebnis = abgleich(&modell, "Feld_ab_zwei", &FEST, &[("kd", 1.0), ("E", 2e11)]).unwrap();
    pruefe_fall_1(&modell, &ergebnis);
}

#[test]
fn fall_6_fehler() {
    let text = format!(
        "{MODELL}\ndaten Einzeln: last, U\nzeile Einzeln: 40, 0.062\n\
         daten Teilweise: last, U\nzeile Teilweise: 40, 0.062±0.001\nzeile Teilweise: 58.5, 0.092\n"
    );
    let modell = lies_modell(&text).unwrap();
    let frei = [("kd", 1000.0), ("E", 3e9)];
    let mit =
        |reihe: &str, rollen: &[(&str, Rolle)], fest: &[(&str, f64)], frei: &[(&str, f64)]| {
            Abgleichsfrage::aus_namen(&modell, reihe, rollen, fest, frei)
                .and_then(|f| gleiche_ab(&Struktur::neu(&modell), &f))
                .unwrap_err()
        };
    let ohne = |name: &str| -> Vec<(&str, f64)> {
        FEST.iter().copied().filter(|(n, _)| *n != name).collect()
    };
    assert!(matches!(
        mit("Gibtsnicht", &ROLLEN, &FEST, &frei),
        AbgleichFehler::UnbekannteDatenreihe { .. }
    ));
    assert!(matches!(
        mit("Feld_ab_zwei", &ROLLEN, &FEST, &[("xyz", 1.0)]),
        AbgleichFehler::UnbekannteGroesse { .. }
    ));
    let mit_u: Vec<(&str, f64)> = FEST.iter().copied().chain([("U", 0.1)]).collect();
    assert_eq!(
        mit("Feld_ab_zwei", &ROLLEN, &mit_u, &frei),
        AbgleichFehler::SpalteFreiOderFest { name: "U".into() }
    );
    let doppelt = [("kd", 1000.0), ("E", 3e9), ("L", 0.2)];
    assert_eq!(
        mit("Feld_ab_zwei", &ROLLEN, &FEST, &doppelt),
        AbgleichFehler::MehrfachAngegeben { name: "L".into() }
    );
    let fremde_rolle = [ROLLEN[0], ROLLEN[1], ("S", Rolle::Eingestellt)];
    assert!(matches!(
        mit("Feld_ab_zwei", &fremde_rolle, &FEST, &frei),
        AbgleichFehler::KeineSpalte { .. }
    ));
    assert_eq!(
        mit("Feld_ab_zwei", &ROLLEN[1..], &FEST, &frei),
        AbgleichFehler::OhneRolle {
            name: "last".into()
        }
    );
    let nur_eingestellt = [("last", Rolle::Eingestellt), ("U", Rolle::Eingestellt)];
    assert_eq!(
        mit("Feld_ab_zwei", &nur_eingestellt, &FEST, &frei),
        AbgleichFehler::KeineGemesseneSpalte
    );
    let alles_fest: Vec<(&str, f64)> = FEST
        .iter()
        .copied()
        .chain([("kd", 162.0), ("E", 4.4e9)])
        .collect();
    assert_eq!(
        mit("Feld_ab_zwei", &ROLLEN, &alles_fest, &[]),
        AbgleichFehler::KeineFreieGroesse
    );
    assert_eq!(
        mit("Einzeln", &ROLLEN, &FEST, &frei),
        AbgleichFehler::ZuWenigMesswerte {
            messwerte: 1,
            freie: 2
        }
    );
    assert_eq!(
        mit("Teilweise", &ROLLEN, &FEST, &frei),
        AbgleichFehler::TeilweiseUnschaerfe { mit: 1, ohne: 1 }
    );
    assert!(matches!(
        mit("Feld_ab_zwei", &ROLLEN, &ohne("h"), &frei),
        AbgleichFehler::Struktur(_)
    ));
    // Ein nicht positiver fester Wert hat seit dem Nachtrag zu M5 eine eigene Variante,
    // siehe `ungueltige_werte`.
    let negativ: Vec<(&str, f64)> = ohne("L").into_iter().chain([("L", -0.2)]).collect();
    assert!(matches!(
        mit("Feld_ab_zwei", &ROLLEN, &negativ, &frei),
        AbgleichFehler::UngueltigerWert {
            vorgabe: Vorgabe::Fest,
            ..
        }
    ));
    // Kennung einer Reihe aus einem anderen Modell.
    let ohne_reihen = lies_modell(include_str!("../../modelle/messgeraet.wn")).unwrap();
    let frage = Abgleichsfrage::aus_namen(&modell, "Feld_ab_zwei", &ROLLEN, &FEST, &frei).unwrap();
    assert_eq!(
        gleiche_ab(&Struktur::neu(&ohne_reihen), &frage).unwrap_err(),
        AbgleichFehler::FremdeDatenreihe
    );
}

/// Zeilen der erzeugten Reihe; in Debug weniger, damit der Lauf kurz bleibt.
const ZEILEN: usize = if cfg!(debug_assertions) { 200 } else { 10_000 };

#[test]
fn lange_reihe() {
    let basis = modell();
    let struktur = Struktur::neu(&basis);
    let frage = Frage::aus_namen(
        &basis,
        &["L", "c", "b", "h", "gE", "E", "kd", "last"],
        &["U"],
    )
    .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut belegung = wirknetz_kern::Belegung::neu();
    for (name, w) in FEST.iter().copied().chain([("E", 4.4e9), ("kd", 160.0)]) {
        belegung.setze(id(&basis, name), w);
    }
    let mut text = format!("{MODELL}\ndaten Lang: last, U\n");
    for i in 0..ZEILEN {
        let anteil =
            f64::from(u32::try_from(i).unwrap()) / f64::from(u32::try_from(ZEILEN).unwrap());
        let last = 20.0 + 80.0 * anteil;
        belegung.setze(id(&basis, "last"), last);
        let loesung = Ort::neu(&frage, &belegung).unwrap().loese().unwrap();
        // Gleichmäßig verteiltes Rauschen von ±1 %.
        let rauschen = 1.0 + 0.01 * (7.0 * anteil * std::f64::consts::TAU * 100.0).sin();
        let u = loesung.wert(id(&basis, "U")).unwrap() * rauschen;
        writeln!(text, "zeile Lang: {last}, {u}").unwrap();
    }
    let modell = lies_modell(&text).unwrap();
    let start = std::time::Instant::now();
    let ergebnis = abgleich(&modell, "Lang", &FEST, &[("kd", 1000.0), ("E", 3e9)]).unwrap();
    let dauer = start.elapsed();
    println!(
        "{ZEILEN} Zeilen: {dauer:?}, {} Auswertungen, kd = {:.2}, E = {:.4e}",
        ergebnis.auswertungen(),
        wert(&modell, &ergebnis, "kd"),
        wert(&modell, &ergebnis, "E")
    );
    nahe(wert(&modell, &ergebnis, "kd") / 160.0, 1.0, 0.05, "kd");
    nahe(wert(&modell, &ergebnis, "E") / 4.4e9, 1.0, 0.05, "E");
    assert_eq!(ergebnis.vergleiche().len(), ZEILEN);
}

#[test]
fn ohne_freiheitsgrad_keine_streuung() {
    let text = format!("{MODELL}\ndaten Einzeln: last, U\nzeile Einzeln: 40, 0.062\n");
    let modell = lies_modell(&text).unwrap();
    let fest: Vec<(&str, f64)> = FEST.iter().copied().chain([("E", 4.4e9)]).collect();
    let ergebnis = abgleich(&modell, "Einzeln", &fest, &[("kd", 1000.0)]).unwrap();
    assert_eq!(
        ergebnis.frei(id(&modell, "kd")).unwrap().halt(),
        Halt::OhneStreuung
    );
    assert_eq!(
        ergebnis.freiheiten()[0].festlegung(),
        Festlegung::OhneStreuung
    );
}

#[test]
fn bereich_einer_unbekannten_bremst() {
    // Der Bereich von w aus dem Messgerät (1e-6..0.1) verbietet große E.
    let alt = "groesse w      [m]       1e-9..0.1";
    assert!(MODELL.contains(alt));
    let text = MODELL.replace(alt, "groesse w      [m]       1e-6..0.1");
    let modell = lies_modell(&text).unwrap();
    let ergebnis = abgleich(&modell, "Feldversuch", &FEST, &[("kd", 1000.0), ("E", 3e9)]).unwrap();
    assert!(wert(&modell, &ergebnis, "E") < 1e12);
    let begrenzt: Vec<(GroesseId, Rand)> = ergebnis
        .begrenzt_durch()
        .iter()
        .map(|b| (b.groesse(), b.rand()))
        .collect();
    assert_eq!(begrenzt, vec![(id(&modell, "w"), Rand::Unten)]);
}

/// Nachtrag M5, Teil 1: Mit S fest wirkt `last` nicht mehr; der Abgleich liefe gegen ein
/// Modell, das für jede Zeile denselben Wert gibt.
#[test]
fn eingestellte_spalte_ohne_wirkung() {
    let modell = modell();
    let fest: Vec<(&str, f64)> = FEST.iter().copied().chain([("S", 50e3)]).collect();
    let frei = [("kd", 100.0), ("E", 1e10)];
    let fehler = abgleich(&modell, "Feld_ab_zwei", &fest, &frei).unwrap_err();
    assert_eq!(
        fehler,
        AbgleichFehler::KeineEingestellteWirkt {
            spalten: vec!["last".into()],
            abgeschnitten_durch: vec!["S".into()],
        }
    );
    assert!(fehler.to_string().contains("\"S\""), "{fehler}");

    // Eine zweite eingestellte Spalte c, die wirkt: Ergebnis, last wird als wirkungslos genannt.
    let (kd, e) = (162.0, 4.43e9);
    let struktur = Struktur::neu(&modell);
    let frage = Frage::aus_namen(&modell, &["S", "L", "c", "b", "h", "E", "kd"], &["U"]).unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut zeilen = String::new();
    for (last, c) in [(40.0, 0.008), (60.0, 0.01), (80.0, 0.012), (95.5, 0.014)] {
        let mut belegung = wirknetz_kern::Belegung::neu();
        for (name, wert) in [
            ("S", 50e3),
            ("L", 0.2),
            ("c", c),
            ("b", 0.076),
            ("h", 0.0133),
            ("E", e),
            ("kd", kd),
        ] {
            belegung.setze(id(&modell, name), wert);
        }
        let u = Ort::neu(&frage, &belegung)
            .unwrap()
            .loese()
            .unwrap()
            .wert(id(&modell, "U"))
            .unwrap();
        writeln!(zeilen, "zeile Zwei: {last}, {c}, {u}").unwrap();
    }
    let modell = lies_modell(&format!("{MODELL}\ndaten Zwei: last, c, U\n{zeilen}")).unwrap();
    let rollen = [
        ("last", Rolle::Eingestellt),
        ("c", Rolle::Eingestellt),
        ("U", Rolle::Gemessen),
    ];
    let fest: Vec<(&str, f64)> = fest.into_iter().filter(|(n, _)| *n != "c").collect();
    let frage = Abgleichsfrage::aus_namen(&modell, "Zwei", &rollen, &fest, &frei).unwrap();
    let ergebnis = gleiche_ab(&Struktur::neu(&modell), &frage).unwrap();
    assert_eq!(ergebnis.wirkungslose_spalten(), &[id(&modell, "last")]);
    nahe(wert(&modell, &ergebnis, "kd") / kd, 1.0, 1e-3, "kd");
    // Ohne S fest wirkt last wieder, die Liste ist leer.
    let ergebnis = abgleich(&modell, "Feld_ab_zwei", &FEST, &frei).unwrap();
    assert!(ergebnis.wirkungslose_spalten().is_empty());
}

/// Nachtrag M5, Teil 2: nicht positive oder nicht endliche feste Werte und Startwerte.
#[test]
fn ungueltige_werte() {
    let modell = modell();
    for wert in [0.0, -1.0, f64::INFINITY, f64::NAN] {
        let fest: Vec<(&str, f64)> = FEST
            .iter()
            .map(|&(n, w)| (n, if n == "L" { wert } else { w }))
            .collect();
        let fehler = abgleich(
            &modell,
            "Feld_ab_zwei",
            &fest,
            &[("kd", 100.0), ("E", 1e10)],
        )
        .unwrap_err();
        assert!(
            matches!(
                &fehler,
                AbgleichFehler::UngueltigerWert { name, vorgabe: Vorgabe::Fest, wert: w }
                    if name == "L" && (w.to_bits() == wert.to_bits())
            ),
            "{fehler:?}"
        );
        assert!(fehler.to_string().contains("fester Wert"), "{fehler}");
        let fehler = abgleich(
            &modell,
            "Feld_ab_zwei",
            &FEST,
            &[("kd", 100.0), ("E", wert)],
        )
        .unwrap_err();
        assert!(
            matches!(
                &fehler,
                AbgleichFehler::UngueltigerWert { name, vorgabe: Vorgabe::Frei, wert: w }
                    if name == "E" && (w.to_bits() == wert.to_bits())
            ),
            "{fehler:?}"
        );
        assert!(fehler.to_string().contains("Startwert"), "{fehler}");
    }
}
