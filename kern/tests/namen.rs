//! Abnahme M8 Teil A: Umlaute und griechische Buchstaben in Namen; Schlüsselwörter nur
//! englisch.
#![expect(
    clippy::unwrap_used,
    clippy::many_single_char_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use wirknetz_kern::{
    Antwort, Belegung, FormelFehler, Frage, LeseUrsache, Modell, ModellFehler, Ort, Struktur,
    ZusatzFehler, Zusatzblock, lies_modell, lies_zahl,
};

const ASCII: &str = include_str!("../../modelle/messgeraet_nachweise.wn");
const UMLAUTE: &str = include_str!("../../pruefung/modelle/messgerät_umlaute.wn");

/// Frage A mit Nachweis, in den Namen des jeweiligen Modells.
fn antwort_a(modell: &Modell, namen: &[&str; 12]) -> Antwort {
    let [s, l, c, b, h, e, rho, sig, bmin, eps, alpha, nachweis] = *namen;
    let struktur = Struktur::neu(modell);
    let frage = Frage::aus_namen(modell, &[s, l, c, b, h, e, rho, sig, bmin], &[eps, "N"])
        .unwrap()
        .mit_nachweisen_aus_namen(modell, &[nachweis])
        .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut start = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    for (name, wert) in [
        ("W", 2e-6),
        ("I", 1.5e-8),
        (alpha, 0.1),
        ("d", 0.009),
        ("P", 9e3),
        ("w", 5e-4),
        (eps, 1e-3),
        ("k", 2e7),
        ("g", 0.05),
        ("N", 0.05),
    ] {
        start.setze(modell.groesse_id(name).unwrap(), wert);
    }
    let loesung = Ort::neu(&frage, &start).unwrap().loese().unwrap();
    Antwort::aus(&loesung).unwrap()
}

/// Fall 1: Das Umlaut-Modell gibt dieselbe Antwort wie das ASCII-Modell. Die Größen stehen
/// in derselben Reihenfolge, die Kennungen sind daher gleich und die Antworten vergleichbar.
#[test]
fn umlaut_modell_gibt_dieselbe_antwort() {
    let ascii = lies_modell(ASCII).unwrap();
    let umlaute = lies_modell(UMLAUTE).unwrap();
    assert_eq!(ascii.groessen().len(), umlaute.groessen().len());
    let a = antwort_a(
        &ascii,
        &[
            "S",
            "L",
            "c",
            "b",
            "h",
            "E",
            "rho",
            "sig_zul",
            "b_min",
            "eps",
            "alpha",
            "Spannungsnachweis",
        ],
    );
    let u = antwort_a(
        &umlaute,
        &[
            "S",
            "L",
            "c",
            "b",
            "Rückenhöhe",
            "E",
            "ρ",
            "σ_zul",
            "b_min",
            "ε",
            "α",
            "Spannungsnachweis",
        ],
    );
    // Gleich bis aufs Bit, also auch auf 1e-12 relativ: Werte, Exponenten, Waage, Nachweis.
    assert_eq!(a, u);
    let eps = umlaute.groesse_id("ε").unwrap();
    assert!(u.ergebnis(eps).unwrap().wert() > 0.0);
    let h = umlaute.groesse_id("Rückenhöhe").unwrap();
    assert_eq!(umlaute.name(h), Some("Rückenhöhe"));
    assert!(u.ergebnis(eps).unwrap().wirkung(h).is_some());
}

/// Fall 2: Zusatzblock mit Umlauten wie M6 Fall 1.
#[test]
fn zusatzblock_mit_umlauten() {
    let modell = lies_modell(UMLAUTE).unwrap();
    let struktur = Struktur::neu(&modell);
    let id = |n: &str| modell.groesse_id(n).unwrap();
    let zusatz = Zusatzblock::lies(&modell, "Verhältnis: Rückenhöhe = 0.175*b").unwrap();
    assert_eq!(zusatz.name(), "Verhältnis");
    let frage = Frage::aus_namen(
        &modell,
        &["S", "L", "c", "E", "ρ", "ε"],
        &["b", "Rückenhöhe", "m"],
    )
    .unwrap()
    .mit_zusatzbloecken(vec![zusatz])
    .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    // eps aus Frage A am Punkt Bezug (M6 Fall 1).
    let mut start = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    let eps = antwort_a(
        &modell,
        &[
            "S",
            "L",
            "c",
            "b",
            "Rückenhöhe",
            "E",
            "ρ",
            "σ_zul",
            "b_min",
            "ε",
            "α",
            "Spannungsnachweis",
        ],
    )
    .ergebnis(id("ε"))
    .unwrap()
    .wert();
    for (name, wert) in [
        ("ε", eps),
        ("b", 0.05),
        ("Rückenhöhe", 0.01),
        ("W", 2e-6),
        ("I", 1.5e-8),
        ("α", 0.1),
        ("d", 0.009),
        ("P", 9e3),
        ("w", 5e-4),
        ("k", 2e7),
        ("m", 1.5),
    ] {
        start.setze(id(name), wert);
    }
    let loesung = Ort::neu(&frage, &start).unwrap().loese().unwrap();
    let b = loesung.wert(id("b")).unwrap();
    let h = loesung.wert(id("Rückenhöhe")).unwrap();
    assert!((b / 0.076 - 1.0).abs() < 1e-6, "b = {b}");
    assert!((h / 0.0133 - 1.0).abs() < 1e-6, "h = {h}");
}

/// Fall 3: Zeile und Stelle (in Zeichen) eines Lesefehlers hinter einem Umlaut.
#[test]
fn lesefehler_hinter_umlaut() {
    let kopf = "quantity Rückenhöhe [m] 0..\nquantity b [m] 0..\n";
    let fehler = lies_modell(&format!("{kopf}block X: Rückenhöhe = 2*gibtsnicht\n")).unwrap_err();
    assert_eq!(fehler.stelle.zeile, 3);
    let LeseUrsache::Formel { fehler: f, .. } = &fehler.ursache else {
        panic!("{fehler}");
    };
    // Rechte Seite " 2*gibtsnicht": der Name beginnt an Zeichen 3.
    assert_eq!(
        *f,
        FormelFehler::UnbekannteGroesse {
            stelle: 3,
            name: "gibtsnicht".into()
        }
    );
    // Linke Seite "Rückenhöhe*gibtsnicht ": 11 Zeichen, aber 13 Bytes vor dem Namen.
    let fehler = lies_modell(&format!("{kopf}block X: Rückenhöhe*gibtsnicht = b\n")).unwrap_err();
    assert_eq!(fehler.stelle.zeile, 3);
    let LeseUrsache::Formel { fehler: f, .. } = &fehler.ursache else {
        panic!("{fehler}");
    };
    assert_eq!(f.stelle(), 11);
    assert!(fehler.to_string().contains("Zeichen 12"), "{fehler}");
}

/// Fall 4: kombinierende Zeichen sind eine eigene Ursache, in jeder Art von Namen.
#[test]
fn kombinierendes_zeichen_wird_abgewiesen() {
    let zerlegt = "u\u{308}ber";
    let fehler = lies_modell(&format!("quantity {zerlegt} [1]\n")).unwrap_err();
    assert_eq!(
        fehler.ursache,
        LeseUrsache::Modell(ModellFehler::ZusammengesetztesZeichen {
            name: zerlegt.into()
        })
    );
    assert!(fehler.to_string().contains("fertige Zeichen"), "{fehler}");
    // In einer Formel, als Punkt- und Blockname, als Zusatzblock.
    let fehler = lies_modell(&format!("quantity a [1]\nblock A: a = 2*{zerlegt}\n")).unwrap_err();
    assert!(
        matches!(
            fehler.ursache,
            LeseUrsache::Formel {
                fehler: FormelFehler::ZusammengesetztesZeichen { stelle: 4, .. },
                ..
            }
        ),
        "{fehler:?}"
    );
    let fehler = lies_modell(&format!("quantity a [1]\npoint {zerlegt}: a = 1\n")).unwrap_err();
    assert!(
        matches!(
            fehler.ursache,
            LeseUrsache::Modell(ModellFehler::ZusammengesetztesZeichen { .. })
        ),
        "{fehler:?}"
    );
    let fehler = lies_modell(&format!("quantity a [1]\nblock {zerlegt}: a = 1\n")).unwrap_err();
    assert!(
        matches!(
            fehler.ursache,
            LeseUrsache::Modell(ModellFehler::ZusammengesetztesZeichen { .. })
        ),
        "{fehler:?}"
    );
    let modell = lies_modell("quantity a [1] 0..\n").unwrap();
    assert!(matches!(
        Zusatzblock::lies(&modell, &format!("{zerlegt}: a = 2")),
        Err(ZusatzFehler::ZusammengesetztesZeichen { .. })
    ));
    // Das fertige Zeichen geht.
    assert!(lies_modell("quantity over [1]\n").is_ok());
}

/// Fall 5: π ist die Konstante wie pi.
#[test]
fn pi_in_beiden_schreibweisen() {
    for name in ["π", "pi"] {
        assert_eq!(
            lies_modell(&format!("quantity {name} [1]\n"))
                .unwrap_err()
                .ursache,
            LeseUrsache::Modell(ModellFehler::ReservierterName { name: name.into() })
        );
    }
    assert_eq!(lies_zahl("2*π"), lies_zahl("2*pi"));
    assert!((lies_zahl("2*π").unwrap() - 2.0 * std::f64::consts::PI).abs() < 1e-15);
}

/// Fall 6: Namen beginnen mit einem Buchstaben; Schlüsselwörter nur englisch, die alten
/// deutschen liest der Kern nicht mehr.
#[test]
fn namensregeln_und_schluesselwoerter() {
    for name in ["1a", "_a", "a-b", "a.b"] {
        assert!(
            matches!(
                lies_modell(&format!("quantity {name} [1]\n"))
                    .unwrap_err()
                    .ursache,
                LeseUrsache::Modell(ModellFehler::UngueltigerName { .. })
            ),
            "{name}"
        );
    }
    let modell = lies_modell(
        "quantity σ_zul [1] 0..\nquantity Zähnezahl [1] 0..\nquantity η [1] 0..\n\
         block A: η = σ_zul*Zähnezahl\nblock B: depends η, σ_zul\nblock C: scaling η^1 * Zähnezahl^-1\n\
         data R: σ_zul, η\nuncertainty R: 1, -\nrow R: 2, 3\nuncertainty Q: 1\n",
    );
    // `uncertainty Q` nennt eine Reihe, die es nicht gibt: Das Schlüsselwort wurde erkannt.
    assert!(matches!(
        modell.unwrap_err().ursache,
        LeseUrsache::UnbekannteDatenreihe { .. }
    ));
    let modell = lies_modell(
        "quantity σ_zul [1] 0..\nquantity Zähnezahl [1] 0..\nquantity η [1] 0..\n\
         block A: η = σ_zul*Zähnezahl\nblock B: depends η, σ_zul\nblock C: scaling η^1 * Zähnezahl^-1\n\
         data R: σ_zul, η\nuncertainty R: 1, -\nrow R: 2, 3\n",
    )
    .unwrap();
    assert_eq!(modell.groessen().len(), 3);
    assert_eq!(modell.bloecke().len(), 3);
    for alt in ["groesse a [1]\n", "größe a [1]\n", "baustein B\nende\n"] {
        assert!(lies_modell(alt).is_err(), "{alt}");
    }
}

/// Fall 7: Doppelgänger (Mikro und My, Ohm und Omega, Kelvin und K, Ångström und Å) sind
/// dieselbe Größe, an jeder Stelle, an der ein Name gelesen oder gesucht wird.
#[test]
fn doppelgaenger_sind_ein_name() {
    let mikro = '\u{b5}';
    let my = '\u{3bc}';
    // Angelegt mit Mikro (AltGr+M), in der Formel mit My.
    let modell = lies_modell(&format!(
        "quantity {mikro} [1]\nquantity y [1] 0..\nblock A: y = 2*{my}\n\
         point P{mikro}: {my} = 1, y = 2\ndata R{my}: {mikro}, y\nrow R{mikro}: 1, 2\n"
    ))
    .unwrap();
    let id = modell.groesse_id(&mikro.to_string()).unwrap();
    assert_eq!(modell.groesse_id(&my.to_string()), Some(id));
    assert_eq!(modell.name(id), Some("\u{3bc}"));
    assert!(modell.punkt(&format!("P{my}")).is_some());
    assert!(modell.punkt(&format!("P{mikro}")).is_some());
    assert!(modell.datenreihe_id(&format!("R{mikro}")).is_some());
    let zusatz = Zusatzblock::lies(&modell, &format!("Z{mikro}: y = 3*{mikro}")).unwrap();
    assert_eq!(zusatz.name(), "Z\u{3bc}");
    // Beide Schreibweisen nebeneinander sind ein doppelter Name.
    for (a, b) in [
        (mikro, my),
        ('\u{2126}', '\u{3a9}'),
        ('\u{212a}', 'K'),
        ('\u{212b}', '\u{c5}'),
    ] {
        let fehler = lies_modell(&format!("quantity {a} [1]\nquantity {b} [1]\n")).unwrap_err();
        assert!(
            matches!(
                fehler.ursache,
                LeseUrsache::Modell(ModellFehler::DoppelteGroesse { .. })
            ),
            "{a} {b}: {fehler:?}"
        );
        let modell = lies_modell(&format!("quantity {b} [1]\n")).unwrap();
        assert!(modell.groesse_id(&a.to_string()).is_some(), "{a}");
    }
}

/// Fall 8: Zeichen aus Unterlagen in Formeln: geschützte Leerzeichen, Minuszeichen, Malpunkte.
#[test]
fn formelzeichen_aus_unterlagen() {
    for (text, wert) in [
        ("2\u{a0}*\u{a0}3", 6.0),
        ("2\u{202f}*\u{202f}3", 6.0),
        ("5\u{2212}3", 2.0),
        ("\u{2212}3", -3.0),
        ("2e\u{2212}3", 2e-3),
        ("2\u{b7}3", 6.0),
        ("2\u{22c5}3", 6.0),
    ] {
        assert_eq!(lies_zahl(text), Ok(wert), "{text}");
    }
    let modell =
        lies_modell("quantity a [1] 0..\nquantity y [1] 0..\nblock A: y = 2\u{22c5}a\u{2212}1\n");
    assert!(modell.is_ok(), "{modell:?}");
    // Stellen bleiben in Zeichen: "2·\u{a0}x", der Name beginnt an Zeichen 3.
    assert_eq!(
        lies_zahl("2\u{b7}\u{a0}x"),
        Err(FormelFehler::GroesseImWert {
            stelle: 3,
            name: "x".into()
        })
    );
}

/// Fall 9: Die Suche nach dem Namen eines Zusatzblocks faltet wie das Anlegen.
#[test]
fn nachweis_findet_zusatzblock_in_beiden_schreibweisen() {
    let modell = lies_modell(ASCII).unwrap();
    for (angelegt, gesucht) in [('\u{b5}', '\u{3bc}'), ('\u{3bc}', '\u{b5}')] {
        let zusatz =
            Zusatzblock::lies(&modell, &format!("Pr{angelegt}fung: eps*E <= 200e6")).unwrap();
        let frage = Frage::aus_namen(&modell, &["S", "L", "c", "b", "h", "E"], &["eps"])
            .unwrap()
            .mit_zusatzbloecken(vec![zusatz])
            .unwrap();
        let name = format!("Pr{gesucht}fung");
        let id = frage.zusatz_id(&name);
        assert!(id.is_some(), "{angelegt} -> {gesucht}");
        let frage = frage.mit_nachweisen_aus_namen(&modell, &[&name]).unwrap();
        assert_eq!(frage.nachweise().len(), 1);
    }
    assert_eq!(wirknetz_kern::gefaltet("Pr\u{b5}fung"), "Pr\u{3bc}fung");
}
