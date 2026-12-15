//! Blockbild der Frage A (M3) und Verhalten bei großen Modellen.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::HashSet;
use std::fmt::Write as _;
use std::time::Instant;

use dienst::{Bestand, Quelle};
use protokoll::{
    BildAnfrage, Blockbild, Eintrag, Frage, GroesseName, KnotenArt, Lage, ModellName, PunktName,
    Rolle, SuchAnfrage,
};

const MESSGERAET: &str = include_str!("../../modelle/messgeraet.wn");

fn eintrag(name: &str, rolle: Rolle) -> Eintrag {
    Eintrag {
        groesse: GroesseName::neu(name),
        rolle,
    }
}

fn frage_a() -> Frage {
    let mut groessen: Vec<Eintrag> = [
        ("S", "50e3"),
        ("L", "0.2"),
        ("c", "0.01"),
        ("b", "0.076"),
        ("h", "0.0133"),
        ("E", "210e9"),
        ("rho", "7850"),
    ]
    .iter()
    .map(|(n, w)| eintrag(n, Rolle::Bekannt((*w).into())))
    .collect();
    groessen.extend(["eps", "N"].map(|n| eintrag(n, Rolle::Gesucht)));
    Frage {
        modell: ModellName::neu("messgeraet"),
        groessen,
        nachweise: vec![],
        start: Some(PunktName::neu("Bezug")),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn blockbild(bestand: &Bestand, frage: &Frage) -> Blockbild {
    bestand
        .blockbild(&BildAnfrage {
            frage: frage.clone(),
            offen: Vec::new(),
        })
        .unwrap()
}

fn bild(bestand: &Bestand, frage: &Frage) -> Lage {
    match blockbild(bestand, frage) {
        Blockbild::Bild(lage) => lage,
        Blockbild::ZuGross { knoten, .. } => panic!("kein Bild bei {knoten} Knoten"),
    }
}

#[test]
fn blockbild_frage_a() {
    let bestand = Bestand::aus_quellen([(
        ModellName::neu("messgeraet"),
        Quelle::Text(MESSGERAET.into()),
    )]);
    let frage = frage_a();
    let lage = bild(&bestand, &frage);

    let mut groessen = HashSet::new();
    let mut bloecke = HashSet::new();
    for k in &lage.knoten {
        let neu = match &k.art {
            KnotenArt::Groesse { name, .. } => groessen.insert(name.to_string()),
            KnotenArt::Block { name, .. } => bloecke.insert(name.to_string()),
            KnotenArt::Teil { .. } => panic!("Teil in einem Modell ohne Teile"),
            KnotenArt::Auswahl { .. } => panic!("Auswahl in einem Modell ohne Auswahl"),
        };
        assert!(neu, "doppelt: {:?}", k.art);
    }
    // Ausschnitt für eps und N: 11 Blöcke ohne die Masse, 7 bekannte (ohne rho) und
    // 10 unbekannte Größen.
    assert_eq!(bloecke.len(), 10, "{bloecke:?}");
    assert!(!bloecke.contains("Masse Ruecken"));
    assert_eq!(groessen.len(), 6 + 10, "{groessen:?}");

    let lagen: HashSet<(u64, u64)> = lage
        .knoten
        .iter()
        .map(|k| (k.x.to_bits(), k.y.to_bits()))
        .collect();
    assert_eq!(
        lagen.len(),
        lage.knoten.len(),
        "zwei Knoten auf derselben Lage"
    );

    // Der Ring Seildreieck, Querkraft, Durchbiegung, Auslenkung liegt in genau einem Kasten.
    let ring = [
        "Seildreieck",
        "Querkraft",
        "Durchbiegung Ruecken",
        "Auslenkung",
    ];
    assert_eq!(lage.kaesten.len(), 1);
    let kasten = lage.kaesten[0];
    let drin = |k: &protokoll::Knoten| {
        k.x > kasten.x
            && k.x < kasten.x + kasten.breite
            && k.y > kasten.y
            && k.y < kasten.y + kasten.hoehe
    };
    let im_kasten: HashSet<String> = lage
        .knoten
        .iter()
        .filter(|k| drin(k))
        .map(|k| match &k.art {
            KnotenArt::Groesse { name, .. } => name.to_string(),
            KnotenArt::Block { name, .. } => name.to_string(),
            KnotenArt::Teil { pfad, .. } => pfad.to_string(),
            KnotenArt::Auswahl { name, .. } => name.to_string(),
        })
        .collect();
    let soll: HashSet<String> = ring
        .iter()
        .chain(&["alpha", "d", "P", "w"])
        .map(ToString::to_string)
        .collect();
    assert_eq!(im_kasten, soll);

    // Jede Kante verbindet einen Block mit einer Größe.
    for kante in &lage.kanten {
        assert!(matches!(
            lage.knoten(kante.block).unwrap().art,
            KnotenArt::Block { .. }
        ));
        assert!(matches!(
            lage.knoten(kante.groesse).unwrap().art,
            KnotenArt::Groesse { .. }
        ));
    }

    assert_eq!(
        bild(&bestand, &frage),
        lage,
        "zweimal gerechnet ist es gleich"
    );
}

/// Kette wie `kern/tests/gross.rs`: Ring `i` hängt über `x_(i-1)` am vorigen.
fn kette(ringe: usize) -> String {
    let mut text = String::from("quantity x0 [1] 0..\n");
    for i in 1..=ringe {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1]\nquantity y{i} [1]\nquantity z{i} [1]"
        )
        .unwrap();
        writeln!(text, "block R{i}a: y{i}*z{i} = 2*x{p}").unwrap();
        writeln!(text, "block R{i}b: z{i} = y{i} + x{i}").unwrap();
        writeln!(text, "block R{i}c: 2*x{i}*y{i} = z{i}").unwrap();
    }
    text
}

fn kettenfrage(bekannt: usize, gesucht: usize) -> Frage {
    Frage {
        modell: ModellName::neu("kette"),
        groessen: vec![
            eintrag(&format!("x{bekannt}"), Rolle::Bekannt("1".into())),
            eintrag(&format!("x{gesucht}"), Rolle::Gesucht),
        ],
        nachweise: vec![],
        start: None,
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

#[test]
fn kette_mit_100_000_bloecken() {
    const RINGE: usize = 33_334;
    let t = Instant::now();
    let bestand = Bestand::aus_quellen([(ModellName::neu("kette"), Quelle::Text(kette(RINGE)))]);
    let laden = t.elapsed();

    let t = Instant::now();
    let treffer = bestand
        .suche_groessen(&SuchAnfrage {
            modell: ModellName::neu("kette"),
            text: "X1".into(),
            ohne: Vec::new(),
            ohne_bloecke: Vec::new(),
        })
        .unwrap();
    let suche = t.elapsed();
    assert_eq!(treffer.eintraege().len(), protokoll::HOECHSTENS);
    assert!(treffer.gesamt() > 10_000, "{}", treffer.gesamt());

    // Ausschnitt 198 Blöcke, also fast 400 Knoten: Zahlen statt Bild.
    let t = Instant::now();
    let gross = bestand.frage(&kettenfrage(100, 166)).unwrap();
    let frage_gross = t.elapsed();
    assert!(gross.ausschnitt.bloecke > 100);
    assert!(matches!(
        blockbild(&bestand, &kettenfrage(100, 166)),
        Blockbild::ZuGross { knoten, .. } if knoten > protokoll::GRENZE_BILD
    ));

    // Kleiner Ausschnitt am Ende der Kette: Bild.
    let t = Instant::now();
    let klein = bestand.frage(&kettenfrage(RINGE - 3, RINGE)).unwrap();
    let frage_klein = t.elapsed();
    assert!(matches!(
        blockbild(&bestand, &kettenfrage(RINGE - 3, RINGE)),
        Blockbild::Bild(_)
    ));
    assert!((klein.mit_zahl().next().unwrap().wert - 1.0).abs() < 1e-9);

    println!(
        "Kette {} Blöcke: Laden {laden:.2?}, Suche {suche:.2?} ({} Treffer), \
         Frage mit 198 Blöcken {frage_gross:.2?}, Frage am Ende mit {} Blöcken {frage_klein:.2?}",
        3 * RINGE,
        treffer.gesamt(),
        klein.ausschnitt.bloecke
    );
}
