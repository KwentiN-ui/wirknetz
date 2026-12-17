//! Fälle, Stufentabellen und Kennlinien (M12 Teil B) über das Protokoll: Blockinhalt,
//! Stand am Ort, Fehler, Gültigkeit im Rechengang, Fallwechsel im Verlauf.
#![expect(
    clippy::unwrap_used,
    clippy::float_cmp,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::Instant;

use dienst::{Bestand, Quelle};
use protokoll::{
    AbgleichAnfrage, Abstand, Antwort, Bedingung, BlockForm, BlockName, Blockinhalt, Blockkennung,
    Eintrag, Frage, FrageFehler, GroesseName, Gueltigkeit, ModellName, NachweisStand, PunktName,
    RechengangAnfrage, ReiheName, Rolle, Schritt, SpaltenRolle, Spanne, StuetzpunktAnfrage,
    Vergleichsart, VerlaufAnfrage,
};

const TABELLEN: &str = include_str!("../../pruefung/modelle/getriebestufe_tabellen.wn");
const FALLSPRUNG: &str = include_str!("../../pruefung/modelle/fallsprung.wn");
const FEDER: &str = include_str!("../../pruefung/modelle/feder.wn");
const STUFEN: &str = include_str!("../../pruefung/modelle/stufen.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen([
        (ModellName::neu("tabellen"), Quelle::Text(TABELLEN.into())),
        (
            ModellName::neu("fallsprung"),
            Quelle::Text(FALLSPRUNG.into()),
        ),
        (ModellName::neu("feder"), Quelle::Text(FEDER.into())),
        (ModellName::neu("stufen"), Quelle::Text(STUFEN.into())),
        (
            ModellName::neu("abgleich"),
            Quelle::Text(
                "quantity e [1] 0..\nquantity g [1] 0..\nquantity c [1] 0..\n\
                 cases G:\n  if e < 1: g = c*e\n  else: g = c\n\
                 data D: e, g\nrow D: 0.5, 1\nrow D: 2, 2\n"
                    .into(),
            ),
        ),
    ])
}

fn frage(modell: &str, bekannt: &[(&str, &str)], gesucht: &[&str], start: Option<&str>) -> Frage {
    let mut groessen: Vec<Eintrag> = bekannt
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).into()),
        })
        .collect();
    groessen.extend(gesucht.iter().map(|g| Eintrag {
        groesse: GroesseName::neu(*g),
        rolle: Rolle::Gesucht,
    }));
    Frage {
        modell: ModellName::neu(modell),
        groessen,
        nachweise: vec![],
        start: start.map(PunktName::neu),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

/// Getriebe mit Tabellen am Punkt `AP2_Stufe1`, gesucht `sigH1`.
fn getriebe() -> Frage {
    frage(
        "tabellen",
        &[
            ("T", "205.0593"),
            ("n", "25"),
            ("z1", "21"),
            ("z2", "60"),
            ("m", "0.003"),
            ("a", "0.125"),
            ("bw", "0.035"),
            ("alpha", "0.3490658503988659"),
            ("KA", "1.1"),
            ("KHb", "1.7"),
            ("K", "174"),
            ("ZE", "0.1898"),
        ],
        &["sigH1"],
        Some("AP2_Stufe1"),
    )
}

fn wert(a: &Antwort, name: &str) -> f64 {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == name)
        .unwrap()
        .wert
}

#[test]
fn fallstand_mit_lesbarem_fall_und_grenzabstand() {
    let a = bestand().frage(&getriebe()).unwrap();
    let stand = a
        .faelle
        .eintraege()
        .iter()
        .find(|f| f.block.name().als_str() == "Linienlastfaktor")
        .unwrap();
    assert_eq!(stand.aktiv.als_str(), "upto 200");
    assert_eq!(stand.gleichung, "fF = 1.67");
    // Geprüft: "upto 100" (nicht erfüllt) und "upto 200" (erfüllt), je mit Abstand über bw.
    let faelle: Vec<&str> = stand
        .pruefungen
        .eintraege()
        .iter()
        .map(|p| p.fall.als_str())
        .collect();
    assert_eq!(faelle, ["upto 100", "upto 200"]);
    let p = stand.pruefungen.eintraege().last().unwrap();
    assert_eq!(p.vergleich.art, Vergleichsart::KleinerGleich);
    assert_eq!(p.vergleich.to_string(), "linienlast <= 200");
    let NachweisStand::Bewertet(b) = &p.stand else {
        panic!("{:?}", p.stand);
    };
    let bw = b
        .abstaende()
        .eintraege()
        .iter()
        .find(|x| x.bekannt.als_str() == "bw")
        .unwrap();
    assert!(
        matches!(bw.abstand, Abstand::Faktor(f) if f < 1.0),
        "{bw:?}"
    );
    // Der Block steht mit Fällen im Verzeichnis.
    let info = a
        .verzeichnis
        .block(&BlockName::neu("Linienlastfaktor"))
        .unwrap();
    assert_eq!(info.form, BlockForm::Fallblock);
    let Blockinhalt::Faelle {
        faelle: liste,
        stufen,
    } = &info.inhalt
    else {
        panic!("{:?}", info.inhalt);
    };
    // Aus `stufen` gelesen: die Tabelle mit einer Zeile je Fall.
    let stufen = stufen.as_ref().unwrap();
    assert_eq!(stufen.ziel.als_str(), "fF");
    assert_eq!(stufen.ueber.als_str(), "linienlast");
    assert_eq!(stufen.zeilen.gesamt(), 8);
    let zeile = stufen.zeilen.eintraege().first().unwrap();
    assert_eq!(zeile.fall.als_str(), "upto 100");
    assert_eq!(zeile.bis, Some(100.0));
    assert_eq!(zeile.werte, ["3.22"]);
    assert!(stufen.spalten.is_empty());
    assert_eq!(liste.gesamt(), 8);
    let erster = liste.eintraege().first().unwrap();
    assert_eq!(erster.name.als_str(), "upto 100");
    assert_eq!(erster.gleichung, "fF = 3.22");
    assert!(
        matches!(&erster.bedingung, Bedingung::Wenn { vergleiche: v, ist } if v.len() == 1 && ist.is_empty())
    );
    assert!(a.segmente.eintraege().is_empty());
}

#[test]
fn fallsprung() {
    let f = bestand()
        .frage(&frage("fallsprung", &[("s", "5")], &["x"], None))
        .unwrap_err();
    let FrageFehler::Fallsprung { block, von, nach } = &f else {
        panic!("{f:?}");
    };
    assert_eq!(block, &Blockkennung::Modell(BlockName::neu("S")));
    let mut faelle = [von.als_str(), nach.als_str()];
    faelle.sort_unstable();
    assert_eq!(faelle, ["else", "if x < 1"]);
    assert!(f.betrifft_block(&BlockName::neu("S")));
    assert!(f.to_string().contains("liegt im Sprung"));
}

#[test]
fn kennlinie_segment_und_bereich() {
    let b = bestand();
    let a = b
        .frage(&frage("feder", &[("s", "0.015")], &["F"], None))
        .unwrap();
    assert!((wert(&a, "F") - 210.0).abs() < 1e-9);
    let seg = a.segmente.eintraege().first().unwrap();
    assert_eq!(seg.block.name().als_str(), "Feder");
    assert_eq!((seg.x.als_str(), seg.y.als_str()), ("s", "F"));
    assert_eq!((seg.von.x, seg.bis.x), (0.01, 0.02));
    assert_eq!((seg.von.y, seg.bis.y), (120.0, 300.0));
    let info = a.verzeichnis.block(&BlockName::neu("Feder")).unwrap();
    let Blockinhalt::Kennlinie(k) = &info.inhalt else {
        panic!("{:?}", info.inhalt);
    };
    assert_eq!((k.punkte, k.skizze.len()), (3, 3));
    assert_eq!((k.bereich.unten, k.bereich.oben), (0.0, 0.02));

    let f = b
        .frage(&frage("feder", &[("s", "0.03")], &["F"], None))
        .unwrap_err();
    let FrageFehler::AusserhalbKennlinie {
        block,
        groesse,
        wert,
        bereich,
    } = &f
    else {
        panic!("{f:?}");
    };
    assert_eq!(block.name().als_str(), "Feder");
    assert_eq!((groesse.als_str(), *wert), ("s", 0.03));
    assert_eq!((bereich.unten, bereich.oben), (0.0, 0.02));
    assert!(f.betrifft_groesse(&GroesseName::neu("s")));

    let punkte = b
        .stuetzpunkte(&StuetzpunktAnfrage {
            modell: ModellName::neu("feder"),
            block: BlockName::neu("Feder"),
            ab: 1,
        })
        .unwrap();
    assert_eq!(punkte.gesamt(), 2);
    assert_eq!(punkte.eintraege().first().unwrap().y, 120.0);
}

#[test]
fn stufen_ohne_sonst_kein_fall() {
    let f = bestand()
        .frage(&frage("stufen", &[("q", "2.5")], &["g"], None))
        .unwrap_err();
    let FrageFehler::KeinFall {
        block,
        werte,
        ohne_sonst,
    } = &f
    else {
        panic!("{f:?}");
    };
    assert_eq!(block.name().als_str(), "F");
    assert!(*ohne_sonst);
    assert!(
        werte
            .eintraege()
            .iter()
            .any(|w| w.groesse.als_str() == "q" && w.wert == 2.5),
        "{werte:?}"
    );
    assert!(f.to_string().contains("else"));
}

#[test]
fn rechengang_im_fall_und_im_segment() {
    let b = bestand();
    let g = b
        .rechengang(&RechengangAnfrage {
            frage: getriebe(),
            ziel: GroesseName::neu("sigH1"),
        })
        .unwrap();
    let gueltigkeit = g
        .schritte
        .eintraege()
        .iter()
        .find_map(|s| match s {
            Schritt::Formel {
                groesse,
                gueltigkeit,
                ..
            } if groesse.als_str() == "fF" => Some(gueltigkeit.clone()),
            _ => None,
        })
        .unwrap();
    let Gueltigkeit::ImFall { faelle, .. } = gueltigkeit else {
        panic!("{gueltigkeit:?}");
    };
    let fall = faelle.first().unwrap();
    assert_eq!(
        (fall.block.name().als_str(), fall.fall.als_str()),
        ("Linienlastfaktor", "upto 200")
    );

    let g = b
        .rechengang(&RechengangAnfrage {
            frage: frage("feder", &[("s", "0.015")], &["F"], None),
            ziel: GroesseName::neu("F"),
        })
        .unwrap();
    let Some(Schritt::Formel {
        gueltigkeit: Gueltigkeit::ImFall { segmente, .. },
        ..
    }) = g.schritte.eintraege().last()
    else {
        panic!("{:?}", g.schritte);
    };
    let seg = segmente.first().unwrap();
    assert_eq!((seg.von, seg.bis), (0.01, 0.02));
}

#[test]
fn verlauf_mit_fallwechseln() {
    let v = bestand()
        .verlauf(&VerlaufAnfrage {
            frage: getriebe(),
            ueber: GroesseName::neu("bw"),
            spanne: Some(Spanne::Faktoren {
                unten: "0.3".into(),
                oben: "3".into(),
            }),
        })
        .unwrap();
    assert_eq!(v.fallbloecke.len(), 1);
    assert!(!v.fallwechsel.is_empty());
    for p in &v.punkte {
        assert_eq!(p.faelle.len(), 1);
    }
    for w in &v.fallwechsel {
        let unten = v.punkte.get(w.punkt_unten).unwrap();
        let oben = v.punkte.get(w.punkt_unten + 1).unwrap();
        assert_eq!(unten.faelle.first(), Some(&w.von));
        assert_eq!(oben.faelle.first(), Some(&w.nach));
        assert_ne!(w.von, w.nach);
    }
    // Am Ort "upto 200"; bei breiterem Rad sinkt die Linienlast in "upto 100".
    assert_eq!(
        v.punkte
            .get(v.ort)
            .unwrap()
            .faelle
            .first()
            .unwrap()
            .als_str(),
        "upto 200"
    );
}

#[test]
fn zusatzblock_stufen() {
    let mut f = frage("stufen", &[("q", "1.5")], &["g"], None);
    f.zusatz
        .push("steps Z: f over q\n  upto 1: 5\n  else: 7".to_owned());
    // Der Zusatzblock bestimmt f doppelt neben F: überzählig. Ohne F also eine eigene Frage
    // auf ein Modell ohne Fallblock.
    let ohne = Bestand::aus_quellen([(
        ModellName::neu("m"),
        Quelle::Text(
            "quantity q [1] 0..\nquantity f [1] 0..\nquantity g [1] 0..\nblock Folge: g = f*q\n"
                .into(),
        ),
    )]);
    f.modell = ModellName::neu("m");
    let a = ohne.frage(&f).unwrap();
    assert!((wert(&a, "g") - 10.5).abs() < 1e-9);
    let stand = a.faelle.eintraege().first().unwrap();
    assert_eq!(stand.block, Blockkennung::Zusatz(BlockName::neu("Z")));
    assert_eq!(stand.aktiv.als_str(), "else");
    let info = a.verzeichnis.block(&BlockName::neu("Z")).unwrap();
    assert_eq!(info.form, BlockForm::Fallblock);
    let Blockinhalt::Faelle {
        stufen: Some(stufen),
        ..
    } = &info.inhalt
    else {
        panic!("{:?}", info.inhalt);
    };
    assert_eq!(stufen.zeilen.eintraege().last().unwrap().bis, None);

    f.zusatz = vec!["steps Z: f over q\n  upto eins: 5".to_owned()];
    let fehler = ohne.frage(&f).unwrap_err();
    assert!(
        matches!(fehler, FrageFehler::Zusatzblock { .. }),
        "{fehler:?}"
    );
}

#[test]
fn zusatzblock_kennlinie() {
    let ohne = Bestand::aus_quellen([(
        ModellName::neu("m"),
        Quelle::Text(
            "quantity s [m] 0..\nquantity F [N] 0..\nquantity W [J] 0..\nblock Arbeit: W = F*s\n"
                .into(),
        ),
    )]);
    let mut f = frage("m", &[("s", "0.015")], &["W", "F"], None);
    f.modell = ModellName::neu("m");
    f.zusatz
        .push("curve K: F over s\n  0: 0\n  0.01: 120\n  0.02: 300".to_owned());
    let a = ohne.frage(&f).unwrap();
    assert!((wert(&a, "F") - 210.0).abs() < 1e-9);
    let seg = a.segmente.eintraege().first().unwrap();
    assert_eq!(seg.block, Blockkennung::Zusatz(BlockName::neu("K")));
    let info = a.verzeichnis.block(&BlockName::neu("K")).unwrap();
    assert_eq!(info.form, BlockForm::Kennlinie);
    let Blockinhalt::Kennlinie(k) = &info.inhalt else {
        panic!("{:?}", info.inhalt);
    };
    assert_eq!(k.punkte, 3);
}

#[test]
fn abgleich_ohne_fallblock() {
    let f = bestand()
        .gleiche_ab(&AbgleichAnfrage {
            modell: ModellName::neu("abgleich"),
            reihe: Some(ReiheName::neu("D")),
            rollen: vec![
                (GroesseName::neu("e"), SpaltenRolle::Eingestellt),
                (GroesseName::neu("g"), SpaltenRolle::Gemessen),
            ],
            fest: vec![],
            frei: vec![(GroesseName::neu("c"), "1".to_owned())],
        })
        .unwrap_err();
    let FrageFehler::FallblockImAbgleich { bloecke } = &f else {
        panic!("{f:?}");
    };
    assert_eq!(
        bloecke.eintraege(),
        [Blockkennung::Modell(BlockName::neu("G"))]
    );
}

/// Eine Kennlinie mit 100 000 Punkten: Blockangaben bleiben klein, die Frage schnell.
#[test]
fn grosse_kennlinie() {
    const PUNKTE: usize = 100_000;
    let mut text = String::from("quantity s [m] 0..2\nquantity F [N] 0..\ncurve Gross: F over s\n");
    for i in 0..PUNKTE {
        #[expect(clippy::cast_precision_loss, reason = "Nummern unter 2^52")]
        let x = i as f64 / PUNKTE as f64;
        let _ = writeln!(text, "  {x}: {}", x * x * 1000.0 + x);
    }
    let start = Instant::now();
    let b = Bestand::aus_quellen([(ModellName::neu("gross"), Quelle::Text(text))]);
    let laden = start.elapsed();
    let start = Instant::now();
    let a = b
        .frage(&frage("gross", &[("s", "0.5")], &["F"], None))
        .unwrap();
    let fragen = start.elapsed();
    assert!((wert(&a, "F") - 250.5).abs() < 1e-3);
    let info = a.verzeichnis.block(&BlockName::neu("Gross")).unwrap();
    let Blockinhalt::Kennlinie(k) = &info.inhalt else {
        panic!("{:?}", info.inhalt);
    };
    assert_eq!(k.punkte, PUNKTE);
    assert_eq!(k.skizze.len(), protokoll::SKIZZE_PUNKTE);
    eprintln!("Kennlinie mit {PUNKTE} Punkten: Laden {laden:?}, Frage {fragen:?}");
}
