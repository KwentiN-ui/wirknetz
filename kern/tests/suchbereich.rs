//! Abnahme M15c Teil 1: Suchbereich je optimierter Größe in der Frage.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use wirknetz_kern::{
    Belegung, Bestes, BestesFehler, BestesFrage, Bindend, Frage, GepruefteFrage, GroesseId, Modell,
    Rand, Randherkunft, Struktur, Suchbereich, SuchbereichFehler, Suche, Variiert, Ziel,
    Zielrichtung, lies_modell,
};

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn sb(untere: f64, obere: f64) -> Suchbereich {
    Suchbereich::neu(untere, obere).unwrap()
}

fn gefunden(bestes: &Bestes) -> &wirknetz_kern::Gefunden {
    match bestes {
        Bestes::Gefunden(g) => g,
        anders => panic!("nicht gefunden: {anders:?}"),
    }
}

/// Kleines Modell: `s = x + y`, Nachweis `1 <= x*y`; `x` mit Bereich `bereich_x` im Text
/// (leer: ohne Bereich).
fn klein(bereich_x: &str) -> Modell {
    lies_modell(&format!(
        "quantity x [1] {bereich_x}\n\
         quantity y [1] 0.1..10\n\
         quantity s [1] 0..\n\
         block Summe: s = x + y\n\
         block Produkt: 1 <= x*y\n"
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

/// Baut und löst im kleinen Modell, Start (3, 0.5).
fn klein_suche(bereich_x: &str, x: Option<Suchbereich>) -> Result<Bestes, BestesFehler> {
    let modell = klein(bereich_x);
    let struktur = Struktur::neu(&modell);
    let frage = klein_frage(&struktur, &modell);
    let mut start = Belegung::neu();
    start.setze(id(&modell, "x"), 3.0);
    start.setze(id(&modell, "y"), 0.5);
    let frei = [
        Variiert {
            groesse: id(&modell, "x"),
            suchbereich: x,
        },
        id(&modell, "y").into(),
    ];
    let ziel = Ziel {
        groesse: id(&modell, "s"),
        richtung: Zielrichtung::Kleinstes,
    };
    let bestes = BestesFrage::neu(&frage, ziel, &frei, start)?;
    Ok(Suche::neu(&bestes)?.loese())
}

/// Bindende Ränder: (Nummer der freien Größe im kleinen Modell, Rand, Herkunft).
fn raender(bestes: &Bestes) -> Vec<(Rand, Randherkunft)> {
    gefunden(bestes)
        .bindend
        .iter()
        .filter_map(|b| match b {
            Bindend::Rand { rand, herkunft, .. } => Some((*rand, *herkunft)),
            Bindend::Nachweis { .. } | Bindend::Loesbarkeit { .. } | Bindend::Fallgrenze { .. } => {
                None
            }
        })
        .collect()
}

fn bits(b: &Bestes) -> Vec<u64> {
    std::iter::once(b.ort().ziel().to_bits())
        .chain(b.ort().frei().iter().map(|(_, x)| x.to_bits()))
        .collect()
}

#[test]
fn suchbereich_selbst_geprueft() {
    assert_eq!(
        Suchbereich::neu(1.0, 1.0),
        Err(SuchbereichFehler::Verkehrt {
            untere: 1.0,
            obere: 1.0
        })
    );
    assert!(matches!(
        Suchbereich::neu(2.0, 1.0),
        Err(SuchbereichFehler::Verkehrt { .. })
    ));
    assert_eq!(
        Suchbereich::neu(f64::NAN, 1.0),
        Err(SuchbereichFehler::NichtEndlich)
    );
    assert_eq!(
        Suchbereich::neu(0.1, f64::INFINITY),
        Err(SuchbereichFehler::NichtEndlich)
    );
}

/// Bereich im Modell, kein Suchbereich: wie heute, Rand aus dem Modell.
#[test]
fn nur_modell_wie_heute() {
    let bestes = klein_suche("2..10", None).unwrap();
    assert!((bestes.ort().frei()[0].1 - 2.0).abs() < 1e-9);
    assert_eq!(raender(&bestes), [(Rand::Unten, Randherkunft::Modell)]);
}

/// Nur Suchbereich: die Suche bleibt darin; der Rand stammt aus der Frage. Dieselben Zahlen
/// wie mit demselben Bereich im Modell, Bit für Bit.
#[test]
fn nur_suchbereich() {
    let frage = klein_suche("0..", Some(sb(2.0, 10.0))).unwrap();
    let modell = klein_suche("2..10", None).unwrap();
    assert_eq!(bits(&frage), bits(&modell));
    assert_eq!(raender(&frage), [(Rand::Unten, Randherkunft::Frage)]);
}

/// Beides: es gilt der Schnitt; jeder Rand nennt, woher er kommt.
#[test]
fn schnitt_von_modell_und_suchbereich() {
    // Modell 0.1..10, Frage 2..5: unten aus der Frage.
    let bestes = klein_suche("0.1..10", Some(sb(2.0, 5.0))).unwrap();
    assert!((bestes.ort().frei()[0].1 - 2.0).abs() < 1e-9);
    assert_eq!(raender(&bestes), [(Rand::Unten, Randherkunft::Frage)]);
    // Modell 2..10, Frage 0.5..5: unten aus dem Modell.
    let bestes = klein_suche("2..10", Some(sb(0.5, 5.0))).unwrap();
    assert!((bestes.ort().frei()[0].1 - 2.0).abs() < 1e-9);
    assert_eq!(raender(&bestes), [(Rand::Unten, Randherkunft::Modell)]);
    // Modell 0.1..10, Frage 0.2..0.8: oben aus der Frage, x am oberen Rand.
    let bestes = klein_suche("0.1..10", Some(sb(0.2, 0.8))).unwrap();
    assert!((bestes.ort().frei()[0].1 - 0.8).abs() < 1e-9);
    assert_eq!(raender(&bestes), [(Rand::Oben, Randherkunft::Frage)]);
}

#[test]
fn schnitt_leer() {
    let e = klein_suche("2..10", Some(sb(0.1, 1.0))).unwrap_err();
    let BestesFehler::SuchbereichAusserhalbModell {
        name,
        suchbereich,
        modell,
    } = e
    else {
        panic!("{e:?}");
    };
    assert_eq!(name, "x");
    assert_eq!(suchbereich, sb(0.1, 1.0));
    assert_eq!(modell.geschlossen(), Some((2.0, 10.0)));
    // Berühren ist leer.
    assert!(matches!(
        klein_suche("2..10", Some(sb(0.1, 2.0))),
        Err(BestesFehler::SuchbereichAusserhalbModell { .. })
    ));
}

#[test]
fn offener_modellbereich_braucht_suchbereich() {
    let modell = klein("1..");
    assert!(matches!(
        klein_suche("1..", None),
        Err(BestesFehler::FreieBereichOffen { name, modell: m })
            if name == "x" && m == modell.groesse(id(&modell, "x")).unwrap().bereich().unwrap()
    ));
    // Mit Suchbereich: Die offene Seite begrenzt nicht, die vorhandene schon.
    let mit = klein_suche("1..", Some(sb(0.5, 5.0))).unwrap();
    assert!(gefunden(&mit).ziel_vorher.is_finite());
    assert!(matches!(
        klein_suche("1..", Some(sb(0.1, 0.5))),
        Err(BestesFehler::SuchbereichAusserhalbModell { .. })
    ));
}

#[test]
fn ohne_beides_wie_heute() {
    assert!(matches!(
        klein_suche("", None),
        Err(BestesFehler::FreieOhneBereich { name }) if name == "x"
    ));
}

#[test]
fn suchbereich_einer_positiven_groesse_bis_null() {
    // Mit Bereich ab null im Modell ist x positiv.
    assert!(matches!(
        klein_suche("0..", Some(sb(-1.0, 1.0))),
        Err(BestesFehler::SuchbereichNichtPositiv { name, .. }) if name == "x"
    ));
    assert!(matches!(
        klein_suche("0.1..10", Some(sb(0.0, 1.0))),
        Err(BestesFehler::SuchbereichNichtPositiv { .. })
    ));
}

#[test]
fn suchbereich_doppelt() {
    let modell = klein("0.1..10");
    let struktur = Struktur::neu(&modell);
    let frage = klein_frage(&struktur, &modell);
    let x = id(&modell, "x");
    let ziel = Ziel {
        groesse: id(&modell, "s"),
        richtung: Zielrichtung::Kleinstes,
    };
    let mit = |s: Option<Suchbereich>| Variiert {
        groesse: x,
        suchbereich: s,
    };
    let gleich = [mit(Some(sb(1.0, 2.0))), mit(Some(sb(1.0, 2.0)))];
    let b = BestesFrage::neu(&frage, ziel, &gleich, Belegung::neu()).unwrap();
    assert_eq!(b.frei(), [x]);
    assert_eq!(b.suchbereich(x), Some(sb(1.0, 2.0)));
    assert_eq!(b.grenze(x, Rand::Unten), Some((1.0, Randherkunft::Frage)));
    assert_eq!(b.grenze(x, Rand::Oben), Some((2.0, Randherkunft::Frage)));
    let ohne = BestesFrage::neu(&frage, ziel, &[x], Belegung::neu()).unwrap();
    assert_eq!(
        ohne.grenze(x, Rand::Oben),
        Some((10.0, Randherkunft::Modell))
    );
    assert_eq!(ohne.grenze(id(&modell, "y"), Rand::Oben), None);
    for anders in [
        [mit(Some(sb(1.0, 2.0))), mit(Some(sb(1.0, 3.0)))],
        [mit(Some(sb(1.0, 2.0))), mit(None)],
    ] {
        assert!(matches!(
            BestesFrage::neu(&frage, ziel, &anders, Belegung::neu()),
            Err(BestesFehler::SuchbereichDoppelt { name }) if name == "x"
        ));
    }
}

// ---------------------------------------------------------------- Kran

const KRAN: &str = include_str!("../../pruefung/modelle/kran_zahlen.wn");
const KRAN_NACHWEISE: [&str; 4] = [
    "Nachweis Spannung",
    "Nachweis Durchbiegung",
    "Nachweis Beulen",
    "Nachweis Radlast",
];

fn kran(frei: &[(&str, Option<Suchbereich>)]) -> (Bestes, Vec<(String, Rand, Randherkunft)>) {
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
        .mit_nachweisen_aus_namen(&modell, &KRAN_NACHWEISE)
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let frei: Vec<Variiert> = frei
        .iter()
        .map(|&(n, s)| Variiert {
            groesse: id(&modell, n),
            suchbereich: s,
        })
        .collect();
    let ziel = Ziel {
        groesse: id(&modell, "m_ges"),
        richtung: Zielrichtung::Kleinstes,
    };
    let bf = BestesFrage::neu(&geprueft, ziel, &frei, Belegung::aus_punkt(punkt)).unwrap();
    let bestes = Suche::neu(&bf).unwrap().loese();
    let raender = match &bestes {
        Bestes::Gefunden(g) => g
            .bindend
            .iter()
            .filter_map(|b| match b {
                Bindend::Rand {
                    groesse,
                    rand,
                    herkunft,
                    ..
                } => Some((
                    modell.groesse(*groesse).unwrap().name().to_owned(),
                    *rand,
                    *herkunft,
                )),
                Bindend::Nachweis { .. }
                | Bindend::Loesbarkeit { .. }
                | Bindend::Fallgrenze { .. } => None,
            })
            .collect(),
        Bestes::NichtErfuellbar(_) | Bestes::Schrittgrenze(_) => Vec::new(),
    };
    (bestes, raender)
}

/// Ohne Suchbereich bitgleich wie mit den bloßen Kennungen (wie vor M15c); ein Suchbereich
/// gleich dem Bereich im Modell ändert nichts.
#[test]
fn kran_ohne_suchbereich_bitgleich() {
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
        .mit_nachweisen_aus_namen(&modell, &KRAN_NACHWEISE)
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let ids: Vec<GroesseId> = ["h", "b", "t_w", "t_f"]
        .iter()
        .map(|n| id(&modell, n))
        .collect();
    let ziel = Ziel {
        groesse: id(&modell, "m_ges"),
        richtung: Zielrichtung::Kleinstes,
    };
    let vorher =
        Suche::neu(&BestesFrage::neu(&geprueft, ziel, &ids, Belegung::aus_punkt(punkt)).unwrap())
            .unwrap()
            .loese();

    let (ohne, _) = kran(&[("h", None), ("b", None), ("t_w", None), ("t_f", None)]);
    assert_eq!(ohne, vorher);
    assert_eq!(bits(&ohne), bits(&vorher));

    let (gleich, raender) = kran(&[
        ("h", Some(sb(0.3, 3.0))),
        ("b", Some(sb(0.1, 2.0))),
        ("t_w", Some(sb(0.001, 0.1))),
        ("t_f", Some(sb(0.001, 0.2))),
    ]);
    assert_eq!(bits(&gleich), bits(&vorher));
    assert!(raender.iter().all(|(_, _, h)| *h == Randherkunft::Modell));
}

/// Kran, `h` auf 1 bis 1.3 eingeengt: `h` endet am Rand 1.3 aus der Frage.
#[test]
fn kran_h_eingeengt() {
    let (bestes, raender) = kran(&[("h", Some(sb(1.0, 1.3))), ("b", None)]);
    let g = gefunden(&bestes);
    assert!(g.ort.zulaessig());
    let h = g.ort.frei()[0].1;
    assert!((h - 1.3).abs() < 1e-9, "h = {h}");
    assert!(
        raender.contains(&("h".to_owned(), Rand::Oben, Randherkunft::Frage)),
        "{raender:?}"
    );
}

// ---------------------------------------------------------------- Messgerät

/// Quentins Fall: `messgeraet_nachweise`, Punkt `Bezug`, größtes `eps`, `L` in 0.1..0.4 und
/// `b` in 0.03..0.1; im Modell haben beide keinen Bereich.
fn messgeraet(nachweise: &[&str]) -> Result<(Bestes, Vec<String>), BestesFehler> {
    let modell = lies_modell(include_str!("../../modelle/messgeraet_nachweise.wn")).unwrap();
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
        .mit_nachweisen_aus_namen(&modell, nachweise)
        .unwrap();
    let geprueft = struktur.pruefe(&frage).unwrap();
    let mut start = Belegung::aus_punkt(bezug);
    for (name, wert) in [("alpha", 0.1), ("d", 0.009), ("w", 5e-4)] {
        start.setze(id(&modell, name), wert);
    }
    let ziel = Ziel {
        groesse: id(&modell, "eps"),
        richtung: Zielrichtung::Groesstes,
    };
    // Ohne Suchbereich: der Fehler von heute.
    assert!(matches!(
        BestesFrage::neu(
            &geprueft,
            ziel,
            &[id(&modell, "L"), id(&modell, "b")],
            start.clone()
        ),
        Err(BestesFehler::FreieBereichOffen { name, .. }) if name == "L"
    ));
    let frei = [
        Variiert {
            groesse: id(&modell, "L"),
            suchbereich: Some(sb(0.1, 0.4)),
        },
        Variiert {
            groesse: id(&modell, "b"),
            suchbereich: Some(sb(0.03, 0.1)),
        },
    ];
    let bf = BestesFrage::neu(&geprueft, ziel, &frei, start)?;
    let bestes = Suche::neu(&bf)?.loese();
    let bindend = gefunden(&bestes)
        .bindend
        .iter()
        .map(|b| match b {
            Bindend::Nachweis { block, .. } => geprueft.blockname(*block).to_string(),
            Bindend::Rand {
                groesse,
                rand,
                herkunft,
                ..
            } => format!(
                "{} {rand:?} {herkunft:?}",
                modell.groesse(*groesse).unwrap().name()
            ),
            anders => format!("{anders:?}"),
        })
        .collect();
    Ok((bestes, bindend))
}

#[test]
fn messgeraet_groesstes_eps_mit_suchbereichen() {
    let (bestes, bindend) = messgeraet(&["Spannungsnachweis", "Mindestbreite"]).unwrap();
    let g = gefunden(&bestes);
    println!(
        "eps {} -> {}, frei {:?}, Lösungen {}, bindend {bindend:?}",
        g.ziel_vorher,
        g.ort.ziel(),
        g.ort.frei(),
        g.loesungen,
    );
    assert!(g.ort.zulaessig());
    assert!(g.ort.ziel() > g.ziel_vorher);
    // Das Ziel steht selbst im Spannungsnachweis: eps endet an sig_zul/E, kein Rand bindet.
    assert!((g.ort.ziel() - 250e6 / 210e9).abs() / g.ort.ziel() < 1e-9);
    assert_eq!(bindend, ["Spannungsnachweis"]);
    for ((_, x), (u, o)) in g.ort.frei().iter().zip([(0.1, 0.4), (0.03, 0.1)]) {
        assert!((u..=o).contains(x), "{x} außerhalb {u}..{o}");
    }

    // Nur die Mindestbreite: L läuft an den unteren Rand aus der Frage (bei fester Zustellung
    // gibt die kürzere Stützweite mehr Dehnung), b an die Mindestbreite.
    let (bestes, bindend) = messgeraet(&["Mindestbreite"]).unwrap();
    let g = gefunden(&bestes);
    println!(
        "nur Mindestbreite: frei {:?}, bindend {bindend:?}",
        g.ort.frei()
    );
    assert!(g.ort.zulaessig());
    assert!((g.ort.frei()[0].1 - 0.1).abs() < 1e-9);
    assert!(bindend.contains(&"L Unten Frage".to_owned()), "{bindend:?}");
}
