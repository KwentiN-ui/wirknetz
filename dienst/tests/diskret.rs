//! Diskrete Größen (M14 Teil B) über das Protokoll: Wertemenge, Auswahl und Katalog,
//! Nachbarn, Wahlen in Frage, Punkt und Stützen, Schritt- und Wahlwirkung als eigene
//! Anfrage, Fälle mit `is`, Stufentabelle mit Spalten, Gültigkeit „für die Wahl“,
//! Verlauf über ganze Zahlen und über eine Auswahl, die neuen Fehler.
#![expect(
    clippy::panic,
    clippy::many_single_char_names,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    AbgleichAnfrage, AuswahlName, Bedingung, Blockinhalt, Eintrag, Frage, FrageFehler, GroesseName,
    Gueltigkeit, Kennung, Kreuzung, ModellName, Nachbarwahl, PunktName, RechengangAnfrage,
    ReiheName, Rolle, Schritt, SpaltenRolle, Stelle, VerlaufAnfrage, Wahl, WahlverlaufAnfrage,
    Wertemenge, WirkungAnfrage, Wirkungsquelle, ZeilenName, Zustand,
};

const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");
const GETRIEBE: &str = include_str!("../../pruefung/modelle/getriebestufe_diskret.wn");

/// Fall über eine Auswahl: Kasten oder offen.
const BAUART: &str = "quantity h [1] 0..\nquantity A [1] 0..\nvariants Bauart\n    Kasten\n    Offen\n\
    cases Stegform:\n  if Bauart is Kasten: A = 2*h\n  else: A = h\n";

fn bestand() -> Bestand {
    Bestand::aus_quellen([
        (ModellName::neu("kran"), Quelle::Text(KRAN.into())),
        (ModellName::neu("getriebe"), Quelle::Text(GETRIEBE.into())),
        (ModellName::neu("bauart"), Quelle::Text(BAUART.into())),
        (
            ModellName::neu("ganz_abgleich"),
            Quelle::Text(
                "quantity n [1] 1..5 integer\nquantity c [1] 0..\nquantity y [1] 0..\nblock B: y = c*n\n\
                 data D: n, y\nrow D: 1, 2\nrow D: 2, 4\n"
                    .into(),
            ),
        ),
    ])
}

fn wahl(auswahl: &str, zeile: &str) -> Wahl {
    Wahl {
        auswahl: AuswahlName::neu(auswahl),
        zeile: ZeilenName::neu(zeile),
    }
}

fn frage(
    modell: &str,
    bekannt: &[(&str, &str)],
    gesucht: &[&str],
    start: Option<&str>,
    wahlen: Vec<Wahl>,
) -> Frage {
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
        wahlen,
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

/// Kran mit allen Formeln: Vorgaben und Entwurf des Beispielkrans bekannt, `eta_R` und `K`
/// gesucht, der Nachweis der Radlast gewählt.
fn kran(wahlen: Vec<Wahl>, n_r: &str) -> Frage {
    let mut f = frage(
        "kran",
        &[
            ("Q", "10000"),
            ("L", "22"),
            ("h", "1"),
            ("b", "0.5"),
            ("t_w", "0.005757585914120929"),
            ("t_f", "0.0058645107948606685"),
            ("R_zul", "80000"),
            ("n_R", n_r),
        ],
        &["eta_R", "K"],
        Some("Beispielkran"),
        wahlen,
    );
    f.nachweise = vec![protokoll::BlockName::neu("Radlast zulaessig")];
    f
}

fn wert(a: &protokoll::Antwort, name: &str) -> f64 {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == name)
        .unwrap_or_else(|| panic!("{name} fehlt"))
        .wert
}

#[test]
fn katalog_wahl_und_verzeichnis() {
    let b = bestand();
    let a = b.frage(&kran(vec![], "2")).unwrap();
    // Die Wahl des Punkts gilt; die Antwort nennt sie.
    assert_eq!(a.wahlen, [wahl("Werkstoff", "S235")]);
    let k235 = wert(&a, "K");
    assert!((k235 / 3565.32 - 1.0).abs() < 1e-4, "{k235}");
    // Der Katalog steht einmal im Verzeichnis, mit Tabelle.
    let w = a
        .verzeichnis
        .auswahl(&AuswahlName::neu("Werkstoff"))
        .unwrap();
    let tabelle = w.katalog.as_ref().unwrap();
    assert_eq!(
        tabelle
            .spalten
            .iter()
            .map(GroesseName::als_str)
            .collect::<Vec<_>>(),
        ["sig_y", "preis"]
    );
    assert_eq!(tabelle.zeilen.gesamt(), 3);
    let s355 = w.katalogzeile(&ZeilenName::neu("S355")).unwrap();
    assert_eq!(s355.werte, [355.0, 1.15]);
    // Größe mit Wertemenge und Auswahl als Quellen der Nachbarwahl.
    assert!(
        a.nachbarquellen
            .contains(&Wirkungsquelle::Groesse(GroesseName::neu("n_R")))
    );
    assert!(
        a.nachbarquellen
            .contains(&Wirkungsquelle::Auswahl(AuswahlName::neu("Werkstoff")))
    );
    let n_r = a.verzeichnis.groesse(&GroesseName::neu("n_R")).unwrap();
    assert_eq!(n_r.menge, Wertemenge::Ganz);
    // In den Stützen steht die Auswahl als Wahl.
    let k = a
        .stuetzen
        .iter()
        .find(|s| s.gesucht.als_str() == "K")
        .unwrap();
    assert_eq!(k.wahlen, [wahl("Werkstoff", "S235")]);

    // Die Wahl der Frage überschreibt die des Punkts.
    let a = b
        .frage(&kran(vec![wahl("Werkstoff", "S355")], "2"))
        .unwrap();
    assert_eq!(a.wahlen, [wahl("Werkstoff", "S355")]);
    assert!(wert(&a, "K") > k235);

    // Die Spaltenblöcke sind Katalogspalten des einen Katalogs.
    let g = b
        .rechengang(&RechengangAnfrage {
            frage: kran(vec![], "2"),
            ziel: GroesseName::neu("K"),
        })
        .unwrap();
    let info = g
        .verzeichnis
        .bloecke
        .iter()
        .find(|i| matches!(&i.inhalt, Blockinhalt::Katalogspalte { .. }))
        .unwrap();
    assert_eq!(info.form, protokoll::BlockForm::Katalog);
    let fuer_die_wahl = g.schritte.eintraege().iter().any(|s| {
        matches!(
            s,
            Schritt::Formel {
                gueltigkeit: Gueltigkeit::FuerDieWahl { wahlen, .. },
                ..
            } if wahlen == &[wahl("Werkstoff", "S235")]
        )
    });
    assert!(fuer_die_wahl, "{:?}", g.schritte);
}

#[test]
fn punkt_traegt_wahl() {
    let punkte = bestand().punkte(&ModellName::neu("kran")).unwrap();
    let p = punkte.eintraege().first().unwrap();
    assert_eq!(p.wahlen, [wahl("Werkstoff", "S235")]);
}

#[test]
fn fehler_der_menge_und_der_wahl() {
    let b = bestand();
    let f = b.frage(&kran(vec![], "2.5")).unwrap_err();
    let FrageFehler::NichtInMenge {
        groesse,
        darunter,
        darueber,
        ..
    } = &f
    else {
        panic!("{f:?}");
    };
    assert_eq!(groesse.als_str(), "n_R");
    assert_eq!((*darunter, *darueber), (Some(2.0), Some(3.0)));
    assert!(f.betrifft_groesse(&GroesseName::neu("n_R")));

    let f = b
        .frage(&kran(vec![wahl("Werkstoff", "S999")], "2"))
        .unwrap_err();
    assert_eq!(
        f,
        FrageFehler::UnbekannteKennung(Kennung::Zeile(wahl("Werkstoff", "S999")))
    );
    let f = b
        .frage(&kran(vec![wahl("Holz", "Eiche")], "2"))
        .unwrap_err();
    assert_eq!(
        f,
        FrageFehler::UnbekannteKennung(Kennung::Auswahl(AuswahlName::neu("Holz")))
    );

    let f = b
        .frage(&frage("bauart", &[("h", "2")], &["A"], None, vec![]))
        .unwrap_err();
    assert_eq!(
        f,
        FrageFehler::WahlFehlt {
            auswahl: AuswahlName::neu("Bauart")
        }
    );
}

#[test]
fn gesucht_mit_menge_hat_nachbarn() {
    // Bei bekannter Radlast folgt n_R stetig; die Antwort nennt die Nachbarn.
    let mut f = kran(vec![], "2");
    f.groessen.retain(|e| e.groesse.als_str() != "n_R");
    f.groessen.push(Eintrag {
        groesse: GroesseName::neu("R"),
        rolle: Rolle::Bekannt("35000".into()),
    });
    f.groessen.push(Eintrag {
        groesse: GroesseName::neu("n_R"),
        rolle: Rolle::Gesucht,
    });
    let a = bestand().frage(&f).unwrap();
    let n = a.mit_zahl().find(|e| e.gesucht.als_str() == "n_R").unwrap();
    let nachbarn = n.nachbarn.unwrap();
    let (unten, oben) = (nachbarn.darunter.unwrap(), nachbarn.darueber.unwrap());
    assert!(
        unten < n.wert && n.wert < oben,
        "{nachbarn:?} um {}",
        n.wert
    );
    assert!((oben - unten - 1.0).abs() < 1e-12);
    // Stetige Größen haben keine.
    assert!(
        a.mit_zahl()
            .find(|e| e.gesucht.als_str() == "K")
            .unwrap()
            .nachbarn
            .is_none()
    );
}

#[test]
fn schritt_und_wahlwirkung() {
    let b = bestand();
    let f = kran(vec![], "2");
    let w = b
        .wirkung(&WirkungAnfrage {
            frage: f.clone(),
            ueber: Wirkungsquelle::Groesse(GroesseName::neu("n_R")),
        })
        .unwrap();
    let wahlen: Vec<&Nachbarwahl> = w.zeilen.iter().map(|z| &z.wahl).collect();
    assert_eq!(wahlen, [&Nachbarwahl::Wert(1.0), &Nachbarwahl::Wert(3.0)]);
    // Mit einem Rad ist die Radlast verletzt, mit drei erfüllt.
    let zustand = |i: usize| {
        let n = w.zeilen.get(i).unwrap().ergebnis.as_ref().unwrap();
        n.nachweise.first().unwrap().zustand.clone().unwrap()
    };
    assert_eq!(zustand(0), Zustand::Verletzt);
    assert_eq!(zustand(1), Zustand::Erfuellt);
    // Dieselben Zahlen wie die direkte Rechnung.
    let direkt = b.frage(&kran(vec![], "3")).unwrap();
    let n3 = w.zeilen.get(1).unwrap().ergebnis.as_ref().unwrap();
    let k3 = n3.werte.iter().find(|(g, _)| g.als_str() == "K").unwrap().1;
    assert!((k3 / wert(&direkt, "K") - 1.0).abs() < 1e-9);

    let w = b
        .wirkung(&WirkungAnfrage {
            frage: f.clone(),
            ueber: Wirkungsquelle::Auswahl(AuswahlName::neu("Werkstoff")),
        })
        .unwrap();
    let zeilen: Vec<&Nachbarwahl> = w.zeilen.iter().map(|z| &z.wahl).collect();
    assert_eq!(
        zeilen,
        [
            &Nachbarwahl::Zeile(ZeilenName::neu("S355")),
            &Nachbarwahl::Zeile(ZeilenName::neu("S460"))
        ]
    );
    assert!(!w.gekuerzt);
    assert_eq!(w.gesamt, 2);
    let direkt = b
        .frage(&kran(vec![wahl("Werkstoff", "S460")], "2"))
        .unwrap();
    let n460 = w.zeilen.get(1).unwrap().ergebnis.as_ref().unwrap();
    let k460 = n460
        .werte
        .iter()
        .find(|(g, _)| g.als_str() == "K")
        .unwrap()
        .1;
    assert!((k460 / wert(&direkt, "K") - 1.0).abs() < 1e-9);

    // Eine stetige Größe hat keine Nachbarwahl.
    let f = b
        .wirkung(&WirkungAnfrage {
            frage: f,
            ueber: Wirkungsquelle::Groesse(GroesseName::neu("L")),
        })
        .unwrap_err();
    assert!(matches!(f, FrageFehler::Struktur { .. }), "{f:?}");
}

#[test]
fn verlauf_ueber_ganze_zahl_und_ueber_auswahl() {
    let b = bestand();
    let v = b
        .verlauf(&VerlaufAnfrage {
            frage: kran(vec![], "2"),
            ueber: GroesseName::neu("n_R"),
            spanne: Some(protokoll::Spanne::Faktoren {
                unten: "0.5".into(),
                oben: "4".into(),
            }),
        })
        .unwrap();
    let xs: Vec<f64> = v.punkte.iter().map(|p| p.x).collect();
    assert_eq!(xs, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    let u = v.uebergaenge.first().unwrap();
    let Kreuzung::Zwischen { innen, aussen } = u.unten else {
        panic!("{:?}", u.unten);
    };
    assert_eq!((innen, aussen), (Stelle::Faktor(1.0), Stelle::Faktor(0.5)));
    assert_eq!(u.oben, Kreuzung::KeinUebergangImVerlauf);

    let w = b
        .wahlverlauf(&WahlverlaufAnfrage {
            frage: kran(vec![], "2"),
            auswahl: AuswahlName::neu("Werkstoff"),
        })
        .unwrap();
    let zeilen: Vec<&str> = w.punkte.iter().map(|p| p.zeile.als_str()).collect();
    assert_eq!(zeilen, ["S235", "S355", "S460"]);
    assert_eq!(w.ort, 0);
    let k = w.gesucht.iter().position(|g| g.als_str() == "K").unwrap();
    let ks: Vec<f64> = w
        .punkte
        .iter()
        .map(|p| *p.stand.as_ref().unwrap().werte.get(k).unwrap())
        .collect();
    assert!(ks.windows(2).all(|p| p[0] < p[1]), "{ks:?}");
}

#[test]
fn fall_ueber_auswahl_und_stufen_je_qualitaet() {
    let b = bestand();
    let a = b
        .frage(&frage(
            "bauart",
            &[("h", "2")],
            &["A"],
            None,
            vec![wahl("Bauart", "Offen")],
        ))
        .unwrap();
    assert!((wert(&a, "A") - 2.0).abs() < 1e-12);
    let stand = a.faelle.eintraege().first().unwrap();
    assert_eq!(stand.aktiv.als_str(), "else");
    let p = stand.wahlpruefungen.first().unwrap();
    assert_eq!(p.wahl, wahl("Bauart", "Kasten"));
    assert!(!p.trifft_zu);
    let info = a.verzeichnis.bloecke.first().unwrap();
    let Blockinhalt::Faelle { faelle, .. } = &info.inhalt else {
        panic!("{:?}", info.inhalt);
    };
    let Bedingung::Wenn { ist, .. } = &faelle.eintraege().first().unwrap().bedingung else {
        panic!("wenn erwartet");
    };
    assert_eq!(ist, &[wahl("Bauart", "Kasten")]);

    // Stufentabelle je Qualität am diskreten Getriebe: drei Spalten, Q10 aus dem Punkt.
    let a = b
        .frage(&frage(
            "getriebe",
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
                ("ZE", "0.1898"),
            ],
            &["sigH1"],
            Some("AP2_Stufe1"),
            vec![],
        ))
        .unwrap();
    assert_eq!(a.wahlen, [wahl("Qualitaet", "Q10")]);
    let stufen = a
        .verzeichnis
        .bloecke
        .iter()
        .find_map(|b| match &b.inhalt {
            Blockinhalt::Faelle {
                stufen: Some(s), ..
            } => Some(s),
            _ => None,
        })
        .unwrap();
    assert_eq!(stufen.spalten, ["Q8", "Q10", "Q12"]);
}

#[test]
fn abgleich_mit_diskreten_groessen_noch_nicht() {
    let f = bestand()
        .gleiche_ab(&AbgleichAnfrage {
            modell: ModellName::neu("ganz_abgleich"),
            reihe: Some(ReiheName::neu("D")),
            rollen: vec![
                (GroesseName::neu("n"), SpaltenRolle::Eingestellt),
                (GroesseName::neu("y"), SpaltenRolle::Gemessen),
            ],
            fest: vec![],
            frei: vec![(GroesseName::neu("c"), "1".to_owned())],
        })
        .unwrap_err();
    assert!(matches!(f, FrageFehler::DiskretImAbgleich { .. }), "{f:?}");
}

#[test]
fn blockbild_katalog_als_ein_kasten() {
    let b = bestand();
    let bild = |frage: Frage| {
        let protokoll::Blockbild::Bild(lage) = b
            .blockbild(&protokoll::BildAnfrage {
                frage,
                offen: vec![],
            })
            .unwrap()
        else {
            panic!("Bild erwartet");
        };
        lage
    };
    let lage = bild(kran(vec![wahl("Werkstoff", "S355")], "2"));
    let auswahlen: Vec<usize> = (0..lage.knoten.len())
        .filter(|i| {
            matches!(
                lage.knoten.get(*i).map(|k| &k.art),
                Some(protokoll::KnotenArt::Auswahl { .. })
            )
        })
        .collect();
    assert_eq!(auswahlen.len(), 1);
    let nr = *auswahlen.first().unwrap();
    let Some(protokoll::KnotenArt::Auswahl {
        name,
        katalog: Some(tabelle),
        gewaehlt,
    }) = lage.knoten.get(nr).map(|k| &k.art)
    else {
        panic!("Katalog erwartet");
    };
    assert_eq!(name.als_str(), "Werkstoff");
    assert_eq!(gewaehlt.as_ref().map(ZeilenName::als_str), Some("S355"));
    assert_eq!(tabelle.zeilen.gesamt(), 3);
    // Kein Block je Spalte; eine Kante vom Kasten zur Spaltengröße.
    assert!(!lage.knoten.iter().any(|k| matches!(
        &k.art,
        protokoll::KnotenArt::Block {
            form: protokoll::BlockForm::Katalog | protokoll::BlockForm::Gleichung,
            name,
            ..
        } if name.name().als_str().starts_with("Werkstoff")
    )));
    let ziele: Vec<String> = lage
        .kanten
        .iter()
        .filter(|k| protokoll::KnotenNr::aus_stelle(nr) == Some(k.block))
        .filter_map(|k| match &lage.knoten(k.groesse)?.art {
            protokoll::KnotenArt::Groesse { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(ziele, ["preis"]);

    // Eine Auswahl ohne Katalog ist mit dem Fallblock verbunden, der sie abfragt.
    let lage = bild(frage(
        "bauart",
        &[("h", "2")],
        &["A"],
        None,
        vec![wahl("Bauart", "Kasten")],
    ));
    let nr = lage
        .knoten
        .iter()
        .position(|k| matches!(&k.art, protokoll::KnotenArt::Auswahl { katalog: None, .. }))
        .unwrap();
    assert!(
        lage.kanten
            .iter()
            .any(|k| protokoll::KnotenNr::aus_stelle(nr) == Some(k.groesse))
    );
}
