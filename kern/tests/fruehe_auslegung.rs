//! Abnahme M13 Teil 2: Antwort ohne Zahl mit Waage und Abhängigkeit, Kran der frühen
//! Auslegung.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::{
    Belegung, Blockkennung, Frage, Fruehantwort, Fruehergebnis, GepruefteFrage, Modell, OhneZahl,
    Ort, RechenFehler, Richtung, Struktur, Tendenz, Wissensform, Zusatzblock, lies_modell,
};

const KRAN: &str = include_str!("../../pruefung/modelle/kran_frueh.wn");
const VORGABE: [&str; 6] = ["Q", "L", "HK", "v_h", "H_max", "R_zul"];
const ENTWURF: [&str; 8] = ["h", "b", "t_w", "t_f", "a", "sig_y", "n_R", "D_R"];

fn id(modell: &Modell, name: &str) -> wirknetz_kern::GroesseId {
    modell.groesse_id(name).unwrap()
}

fn bloecke(modell: &Modell, namen: &[&str]) -> Vec<Blockkennung> {
    namen
        .iter()
        .map(|n| Blockkennung::Modell(modell.block_id(n).unwrap()))
        .collect()
}

fn frage<'m>(
    struktur: &Struktur<'m>,
    bekannt: &[&str],
    gesucht: &[&str],
    punkt: Option<&str>,
) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    let mut f = Frage::aus_namen(modell, bekannt, gesucht).unwrap();
    if let Some(p) = punkt {
        f = f.mit_bezug(modell.punkt(p).unwrap());
    }
    struktur.pruefe(&f).unwrap()
}

fn ohne_zahl<'a>(antwort: &'a Fruehantwort, modell: &Modell, name: &str) -> &'a OhneZahl {
    let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(modell, name)).unwrap() else {
        panic!("{name} hat eine Zahl");
    };
    o
}

/// Kran, bekannt Vorgaben und Entwurf, am Beispielkran.
fn kran_frage(struktur: &Struktur<'_>, gesucht: &[&str]) -> (Fruehantwort, Belegung) {
    let bekannt: Vec<&str> = VORGABE.iter().chain(&ENTWURF).copied().collect();
    let f = frage(struktur, &bekannt, gesucht, Some("Beispielkran"));
    let belegung = Belegung::aus_punkt(struktur.modell().punkt("Beispielkran").unwrap());
    // Ohne Zahl, aber kein Fehler.
    assert!(matches!(
        Ort::neu(&f, &belegung).unwrap().loese(),
        Err(RechenFehler::KeineGleichung { .. })
    ));
    (Fruehantwort::aus(&f, &belegung).unwrap(), belegung)
}

/// Vorzeichen der Wege aus `kran_stufe2_check.py` (Frage A, einfache Wege im gerichteten
/// Graphen der Waagen): `+`, `-`, `?` für beide, `0` ohne Weg.
const STUFE2_ETA_SIG: [(&str, char); 14] = [
    ("h", '?'),
    ("b", '?'),
    ("t_w", '?'),
    ("t_f", '?'),
    ("a", '0'),
    ("sig_y", '-'),
    ("n_R", '0'),
    ("D_R", '0'),
    ("Q", '+'),
    ("L", '+'),
    ("HK", '+'),
    ("v_h", '+'),
    ("H_max", '0'),
    ("R_zul", '0'),
];
const STUFE2_M_GES: [(&str, char); 14] = [
    ("h", '+'),
    ("b", '+'),
    ("t_w", '+'),
    ("t_f", '+'),
    ("a", '0'),
    ("sig_y", '0'),
    ("n_R", '-'),
    ("D_R", '0'),
    ("Q", '+'),
    ("L", '+'),
    ("HK", '0'),
    ("v_h", '0'),
    ("H_max", '0'),
    ("R_zul", '0'),
];

fn zeichen(t: &Tendenz) -> char {
    match t {
        Tendenz::Steigt => '+',
        Tendenz::Faellt => '-',
        Tendenz::Gegenlaeufig { .. } => '?',
        Tendenz::Offen { .. } => 'o',
        Tendenz::KeinEinfluss => '0',
    }
}

#[test]
fn abnahme_7_kranmodell() {
    let modell = lies_modell(KRAN).unwrap();
    assert_eq!(modell.bloecke().len(), 23);
    let zahl = |f: Wissensform| {
        modell
            .bloecke()
            .iter()
            .filter(|(_, b)| b.wissensform() == f)
            .count()
    };
    assert_eq!(zahl(Wissensform::Verlauf), 6);
    assert_eq!(zahl(Wissensform::Staerke), 2);
    assert_eq!(zahl(Wissensform::Richtung), 15);
    for formel in ["Querschnittsflaeche", "Traegermasse", "Spannung"] {
        let (_, b) = modell
            .bloecke()
            .iter()
            .find(|(_, b)| b.name() == formel)
            .unwrap();
        assert_eq!(b.wissensform(), Wissensform::Verlauf, "{formel}");
    }
    assert!(KRAN.contains("Spielzeugmodell zur Probe der Methode"));
    // Der Punkt belegt jede Größe.
    assert_eq!(
        modell.punkt("Beispielkran").unwrap().werte().len(),
        modell.groessen().len()
    );
}

#[test]
fn abnahme_8_richtungen_wie_stufe_2() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let (antwort, _) = kran_frage(&struktur, &["eta_sig", "m_ges"]);
    // eta_sig hat keine Zahl: Tendenzen gegen die Probe.
    let eta = ohne_zahl(&antwort, &modell, "eta_sig");
    let mut eindeutig = 0;
    for (name, soll) in STUFE2_ETA_SIG {
        let t = eta.tendenz(id(&modell, name)).unwrap();
        assert_eq!(zeichen(t), soll, "eta_sig über {name}: {t:?}");
        eindeutig += usize::from(matches!(t, Tendenz::Steigt | Tendenz::Faellt));
    }
    // Festgehalten: 5 eindeutig, 4 gegenläufig, 5 ohne Weg.
    assert_eq!(eindeutig, 5);
    // Gegenläufig nennt die Blöcke der Wege: h steigert das Eigengewicht und damit die
    // Spannung, und es mindert sie über das Widerstandsmoment.
    let Tendenz::Gegenlaeufig { steigend, fallend } = eta.tendenz(id(&modell, "h")).unwrap() else {
        panic!();
    };
    for b in bloecke(&modell, &["Querschnittsflaeche", "Eigengewicht", "Moment"]) {
        assert!(steigend.contains(&b), "{steigend:?}");
    }
    assert!(steigend.contains(&bloecke(&modell, &["Spannung"])[0]));
    assert_eq!(fallend[0], bloecke(&modell, &["Widerstandsmoment"])[0]);
    assert!(!fallend.contains(&bloecke(&modell, &["Eigengewicht"])[0]));

    // m_ges kommt ohne Waage aus (Formeln, Stärke der Katzmasse und die Schleife aus
    // Formeln): eine Zahl, deren Richtungen ebenfalls zur Probe passen.
    let Fruehergebnis::MitZahl(m_ges) = antwort.ergebnis(id(&modell, "m_ges")).unwrap() else {
        panic!();
    };
    assert!((m_ges.wert() / 4_745.955_076_291_487 - 1.0).abs() < 1e-9);
    assert_eq!(m_ges.kennzeichnung().form(), Wissensform::Staerke);
    assert_eq!(antwort.bezug(), Some("Beispielkran"));
    let mut eindeutig_m = 0;
    for (name, soll) in STUFE2_M_GES {
        let ist = match m_ges
            .wirkung(id(&modell, name))
            .map(|w| w.einfluss().richtung())
        {
            Some(Richtung::Steigt) => '+',
            Some(Richtung::Faellt) => '-',
            Some(Richtung::KeinEinfluss) | None => '0',
        };
        assert_eq!(ist, soll, "m_ges über {name}");
        eindeutig_m += usize::from(ist != '0');
    }
    assert_eq!(eindeutig_m, 7);
}

#[test]
fn abnahme_9_zahl_wo_der_weg_traegt() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let (antwort, _) = kran_frage(&struktur, &["m_T", "eta_B"]);
    let Fruehergebnis::MitZahl(m_t) = antwort.ergebnis(id(&modell, "m_T")).unwrap() else {
        panic!();
    };
    assert!((m_t.wert() / 3_001.471_189_009_807 - 1.0).abs() < 1e-9);
    assert_eq!(m_t.kennzeichnung().form(), Wissensform::Verlauf);
    let eta_b = ohne_zahl(&antwort, &modell, "eta_B");
    assert_eq!(
        eta_b.wegen(),
        bloecke(
            &modell,
            &[
                "Widerstandsmoment",
                "Dynamikbeiwert",
                "Bemessungslast",
                "Moment",
                "Beulspannung",
                "Nachweis Beulen",
            ]
        )
    );
}

#[test]
fn abnahme_10_kleine_faelle() {
    let lies = |text: &str, bekannt: &[&str], gesucht: &str| {
        let modell = lies_modell(text).unwrap();
        let struktur = Struktur::neu(&modell);
        let f = frage(&struktur, bekannt, &[gesucht], None);
        let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
        let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, gesucht)).unwrap() else {
            panic!();
        };
        (modell.clone(), o.clone(), antwort.heben().to_vec())
    };
    // Abhängigkeit allein: offen wegen dieses Blocks.
    let (m, o, heben) = lies(
        "quantity a [1] 0..\nquantity b [1] 0..\nblock A: depends a, b\n",
        &["a"],
        "b",
    );
    let a_block = bloecke(&m, &["A"]);
    assert_eq!(
        o.tendenz(id(&m, "a")),
        Some(&Tendenz::Offen {
            wegen: a_block.clone()
        })
    );
    assert_eq!(heben, a_block);
    // Zwei Waagen hintereinander: Vorzeichen multiplizieren sich.
    let zwei = "quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] 0..\nblock W1: balance x, y |\n\
                block W2: balance y, z |\n";
    let (m, o, _) = lies(zwei, &["x"], "z");
    assert_eq!(
        o.tendenz(id(&m, "x")),
        Some(&Tendenz::Steigt),
        "- mal - ist +"
    );
    let eins = "quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] 0..\nblock W1: balance x, y |\n\
                block W2: balance z | y\n";
    let (m, o, _) = lies(eins, &["x"], "z");
    assert_eq!(o.tendenz(id(&m, "x")), Some(&Tendenz::Faellt));
    // Zwei Wege mit verschiedenem Vorzeichen.
    let beide = "quantity x [1] 0..\nquantity y [1] 0..\nquantity w [1] 0..\nquantity z [1] 0..\n\
                 block Auf: balance y | x\nblock Ab: balance w, x |\nblock Summe: balance z | y, w\n";
    let (m, o, _) = lies(beide, &["x"], "z");
    assert_eq!(
        o.tendenz(id(&m, "x")),
        Some(&Tendenz::Gegenlaeufig {
            steigend: bloecke(&m, &["Auf", "Summe"]),
            fallend: bloecke(&m, &["Ab", "Summe"]),
        })
    );
    // Eine unbeteiligte bekannte Größe.
    let (m, o, _) = lies(
        "quantity x [1] 0..\nquantity y [1] 0..\nquantity u [1] 0..\nblock W: balance y | x\n",
        &["x", "u"],
        "y",
    );
    assert_eq!(o.tendenz(id(&m, "x")), Some(&Tendenz::Steigt));
    assert_eq!(o.tendenz(id(&m, "u")), Some(&Tendenz::KeinEinfluss));
}

#[test]
fn abnahme_11_schleife_aus_waagen() {
    let modell = lies_modell(
        "quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] 0..\nblock W1: balance y | x, z\n\
         block W2: balance z | y, x\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["x"], &["y"], None);
    assert_eq!(f.teile().len(), 1, "eine Schleife");
    let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
    let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, "y")).unwrap() else {
        panic!();
    };
    let Some(Tendenz::Offen { wegen }) = o.tendenz(id(&modell, "x")) else {
        panic!("{o:?}");
    };
    let mut wegen = wegen.clone();
    wegen.sort_unstable();
    assert_eq!(wegen, bloecke(&modell, &["W1", "W2"]));
}

#[test]
fn schleife_aus_formeln_am_punkt() {
    // y = x + z/2, z = y/2 + x: am Punkt linear gelöst steigen beide mit x. Eine Waage
    // außerhalb verhindert die Zahl.
    let modell = lies_modell(
        "quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] 0..\nquantity v [1] 0..\n\
         block G1: y = x + z/2\nblock G2: z = y/2 + x\nblock W: balance v | y\n\
         point P: x = 1, y = 4, z = 3, v = 1\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["x"], &["v"], Some("P"));
    let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
    let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, "v")).unwrap() else {
        panic!();
    };
    assert_eq!(o.tendenz(id(&modell, "x")), Some(&Tendenz::Steigt));
    // Ohne Punkt sind die Formeln nicht auswertbar: offen wegen der Schleife.
    let f = frage(&struktur, &["x"], &["v"], None);
    let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
    let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, "v")).unwrap() else {
        panic!();
    };
    assert!(
        matches!(o.tendenz(id(&modell, "x")), Some(Tendenz::Offen { wegen }) if wegen.len() == 2)
    );
}

#[test]
fn schleife_aus_formel_und_staerke() {
    // y = x + z und z proportional zu y: am Punkt dy = dx + dz, dz = dy/2, also dy = 2 dx.
    let modell = lies_modell(
        "quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] 0..\nquantity v [1] 0..\n\
         block G: y = x + z\nblock S: scaling z * y^-1\nblock W: balance v | y\n\
         point P: x = 1, y = 2, z = 1, v = 1\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["x"], &["v"], Some("P"));
    assert!(f.teile().iter().any(|t| t.len() == 2), "eine Schleife");
    let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
    let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, "v")).unwrap() else {
        panic!();
    };
    assert_eq!(o.tendenz(id(&modell, "x")), Some(&Tendenz::Steigt));
    // Mit z proportional zu y^4 ist dz = 4 z/y dy = 2 dy, also dy = dx + 2 dy und dy = -dx.
    let modell = lies_modell(
        "quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] 0..\nquantity v [1] 0..\n\
         block G: y = x + z\nblock S: scaling z * y^-4\nblock W: balance v | y\n\
         point P: x = 1, y = 2, z = 1, v = 1\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["x"], &["v"], Some("P"));
    let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
    let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, "v")).unwrap() else {
        panic!();
    };
    assert_eq!(o.tendenz(id(&modell, "x")), Some(&Tendenz::Faellt));
}

#[test]
fn abnahme_12_heben() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let (antwort, _) = kran_frage(&struktur, &["eta_sig", "m_ges"]);
    assert_eq!(
        antwort.heben(),
        bloecke(
            &modell,
            &[
                "Widerstandsmoment",
                "Dynamikbeiwert",
                "Bemessungslast",
                "Moment",
                "Nachweis Spannung",
            ]
        )
    );
}

#[test]
fn abnahme_13_kette_aus_waagen() {
    const ANZAHL: usize = if cfg!(debug_assertions) {
        10_000
    } else {
        100_000
    };
    let mut text = String::from("quantity y0 [1] 0..\n");
    for i in 1..=ANZAHL {
        // Abwechselnd gleich- und gegenläufig: am Ende steigt y mit y0 (gerade Zahl).
        let (seite, ende) = if i % 2 == 0 { ("|", "") } else { (",", " |") };
        let _ = writeln!(
            text,
            "quantity y{i} [1]\nblock W{i}: balance y{i} {seite} y{}{ende}",
            i - 1
        );
    }
    let modell = lies_modell(&text).unwrap();
    let ende = format!("y{ANZAHL}");
    let mut zeiten = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        let struktur = Struktur::neu(&modell);
        let f = frage(&struktur, &["y0"], &[&ende], None);
        let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
        zeiten.push(t.elapsed());
        let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, &ende)).unwrap() else {
            panic!();
        };
        assert_eq!(o.tendenz(id(&modell, "y0")), Some(&Tendenz::Steigt));
        assert_eq!(antwort.heben().len(), ANZAHL);
    }
    zeiten.sort_unstable();
    println!(
        "Kette mit {ANZAHL} Waagen: Struktur, Prüfen und Antwort ohne Zahl bestenfalls {:.2?}, \
         im Median {:.2?} (5 Läufe)",
        zeiten[0], zeiten[2]
    );
}

#[test]
fn zusatzblock_jeder_wissensform() {
    let modell =
        lies_modell("quantity x [1] 0..\nquantity y [1] 0..\nquantity z [1] -1..1\n").unwrap();
    for (text, form) in [
        ("Ahnung: depends x, y", Wissensform::Abhaengigkeit),
        ("Richtung: balance y | x", Wissensform::Richtung),
        ("Gesetz: scaling y * x^-2", Wissensform::Staerke),
        ("Formel: y = 2*x", Wissensform::Verlauf),
    ] {
        let zusatz = Zusatzblock::lies(&modell, text).unwrap();
        assert_eq!(zusatz.wissensform(), form, "{text}");
        assert!(zusatz.ist_gleichung());
        assert!(zusatz.als_modellzeile().starts_with("block "));
    }
    // Eine Waage als Zusatzblock gibt die Antwort ohne Zahl.
    let zusatz = Zusatzblock::lies(&modell, "Richtung: balance y | x").unwrap();
    let struktur = Struktur::neu(&modell);
    let f = struktur
        .pruefe(
            &Frage::aus_namen(&modell, &["x"], &["y"])
                .unwrap()
                .mit_zusatzbloecken(vec![zusatz])
                .unwrap(),
        )
        .unwrap();
    let antwort = Fruehantwort::aus(&f, &Belegung::neu()).unwrap();
    let Fruehergebnis::OhneZahl(o) = antwort.ergebnis(id(&modell, "y")).unwrap() else {
        panic!();
    };
    assert_eq!(o.tendenz(id(&modell, "x")), Some(&Tendenz::Steigt));
    // Größe mit Vorzeichen in einer Stärke: derselbe Fehler wie im Modell.
    assert!(Zusatzblock::lies(&modell, "Gesetz: scaling y * z").is_err());
}
