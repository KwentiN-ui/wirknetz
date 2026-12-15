//! V3: Vertrag der Frage über diskrete Achsen zwischen Dienst und App. Die Antwort nennt
//! Achsen, Kombinationen in Aufzählreihenfolge und den Grund einer Kombination ohne
//! Ergebnis.

use dienst::{Bestand, Quelle};
use protokoll::{
    Achsenangabe, Achsenwert, AuswahlName, BlockName, Eintrag, Frage, GroesseName, ModellName,
    Rolle, Suchvorgabe, VariantenAnfrage, ZeilenName,
};

const FORMEN: &str = include_str!("../../modelle/kragarm_formen.wn");

fn frage() -> Frage {
    let mut f = Frage::leer(ModellName::neu("formen"));
    for (n, w) in [
        ("F", "1000"),
        ("L", "1.5"),
        ("E", "210e9"),
        ("b", "80"),
        ("h", "50"),
        ("t", "4"),
    ] {
        f.groessen.push(Eintrag {
            groesse: GroesseName::neu(n),
            rolle: Rolle::Bekannt(w.into()),
        });
    }
    for g in ["f", "m"] {
        f.groessen.push(Eintrag {
            groesse: GroesseName::neu(g),
            rolle: Rolle::Gesucht,
        });
    }
    f
}

#[test]
fn formen_mal_werkstoffe() {
    let b = Bestand::aus_quellen([(ModellName::neu("formen"), Quelle::Text(FORMEN.into()))]);
    let anfrage = VariantenAnfrage {
        frage: frage(),
        achsen: vec![
            Achsenangabe::Tabelle {
                tabelle: AuswahlName::neu("Form"),
                zeilen: vec![ZeilenName::neu("Rohr"), ZeilenName::neu("Kreis")],
            },
            Achsenangabe::Tabelle {
                tabelle: AuswahlName::neu("Werkstoff"),
                zeilen: Vec::new(),
            },
        ],
        suche: None,
    };
    let a = b.varianten(&anfrage).unwrap_or_else(|f| panic!("{f:?}"));
    assert_eq!(a.kombinationen, 6);
    assert!(a.vollstaendig && !a.abgebrochen);
    assert_eq!(a.achsen[0].werte.len(), 2);
    assert_eq!(a.achsen[1].werte.len(), 3);
    assert_eq!(a.gesucht.len(), 2);
    assert_eq!(a.beste, None);
    let erste = &a.varianten[0];
    assert_eq!(
        erste.wahl,
        [
            Achsenwert::Zeile(ZeilenName::neu("Rohr")),
            Achsenwert::Zeile(ZeilenName::neu("Stahl"))
        ]
    );
    let e = erste.ergebnis.as_ref().unwrap_or_else(|f| panic!("{f:?}"));
    // Rohr 80×50×4: A = 976 mm², m = 7850 · 976e-6 · 1.5 kg.
    let m = e.werte[1];
    assert!((m / (7850.0 * 976e-6 * 1.5) - 1.0).abs() < 1e-9, "{m}");
    // Dem Kreis fehlt der Durchmesser: Die Kombination nennt den Grund.
    for v in &a.varianten[3..] {
        assert!(v.ergebnis.is_err(), "{v:?}");
    }
    // Was jede Zeile zusätzlich braucht, je Wert der Achse: Kreis braucht d.
    let namen = |i: usize| -> Vec<String> {
        a.achsen[0].eingaben[i]
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    assert_eq!(a.achsen[0].eingaben.len(), 2);
    assert_eq!(namen(1), ["d"]);
    assert!(!namen(0).contains(&"d".to_owned()), "{:?}", namen(0));
    assert_eq!(a.achsen[1].eingaben.len(), 3);
}

const LAGER: &str = "\n\
quantity C_erf [kN] 0.. \"Erforderliche Tragzahl\"\n\
quantity P [kN] 0..     \"Lagerlast\"\n\
quantity L10 [1] 0..    \"Lebensdauer\"\n\
block Erforderlich: C_erf = P*L10^(1/3)\n\
block Haelt:        C >= C_erf\n\
variants Lager: C [kN] 0..     \"Tragzahl\"\n\
\x20   \"6204\": 13.5\n\
\x20   \"6205\": 14.8\n\
\x20   \"6206\": 20.3\n\
\x20   \"6207\": 27\n\
";

/// Suche ohne Ziel über eine Tabelle: Die beste ist die erste Zeile, die hält, die Liste
/// steht in Aufzählreihenfolge.
#[test]
fn erste_passende_zeile() {
    let b = Bestand::aus_quellen([(ModellName::neu("lager"), Quelle::Text(LAGER.into()))]);
    let mut frage = Frage::leer(ModellName::neu("lager"));
    for (n, w) in [("P", "2"), ("L10", "500")] {
        frage.groessen.push(Eintrag {
            groesse: GroesseName::neu(n),
            rolle: Rolle::Bekannt(w.into()),
        });
    }
    frage.groessen.push(Eintrag {
        groesse: GroesseName::neu("C_erf"),
        rolle: Rolle::Gesucht,
    });
    frage.nachweise.push(BlockName::neu("Haelt"));
    let anfrage = VariantenAnfrage {
        frage,
        achsen: vec![Achsenangabe::Tabelle {
            tabelle: AuswahlName::neu("Lager"),
            zeilen: Vec::new(),
        }],
        suche: Some(Suchvorgabe::default()),
    };
    let a = b.varianten(&anfrage).unwrap_or_else(|f| panic!("{f:?}"));
    assert_eq!(a.kombinationen, 4);
    let nummern: Vec<usize> = a.varianten.iter().map(|v| v.nummer).collect();
    assert_eq!(nummern, [0, 1, 2, 3]);
    assert_eq!(a.beste, Some(2));
    let haelt: Vec<bool> = a
        .varianten
        .iter()
        .map(|v| v.ergebnis.as_ref().is_ok_and(|e| e.zulaessig))
        .collect();
    assert_eq!(haelt, [false, false, true, true]);
    let e = a.varianten[0]
        .ergebnis
        .as_ref()
        .unwrap_or_else(|f| panic!("{f:?}"));
    assert!(e.nachweise[0].verletzung.is_some_and(|v| v > 0.0));
}

/// V4: Fortschritt je Schritt; bricht die Ansicht ab, kommt die Liste bis dahin als
/// abgebrochen.
#[test]
fn fortschritt_und_abbruch() {
    let b = Bestand::aus_quellen([(ModellName::neu("formen"), Quelle::Text(FORMEN.into()))]);
    let mut f = frage();
    f.waehle(protokoll::Wahl {
        auswahl: AuswahlName::neu("Form"),
        zeile: ZeilenName::neu("Rohr"),
    });
    let anfrage = VariantenAnfrage {
        frage: f,
        achsen: vec![Achsenangabe::Tabelle {
            tabelle: AuswahlName::neu("Werkstoff"),
            zeilen: Vec::new(),
        }],
        suche: None,
    };
    let mut gemeldet = Vec::new();
    let a = b
        .varianten_mit(
            &anfrage,
            std::time::Duration::from_secs(20),
            &mut |f, alle| {
                gemeldet.push((f, alle));
                f < 1
            },
        )
        .unwrap_or_else(|f| panic!("{f:?}"));
    assert_eq!(gemeldet.first(), Some(&(1, 3)), "{gemeldet:?}");
    assert!(a.abgebrochen && !a.vollstaendig, "{a:?}");
    assert_eq!(a.kombinationen, 3);
    assert_eq!(a.varianten.len(), 1);
}

const KRAN: &str = include_str!("../../modelle/kran_katalog.wn");

/// Werkstoff mal Radzahl mit stetiger Suche über Höhe und Breite: Jede zulässige Zeile nennt,
/// was ihr Ziel begrenzt; die beste als gewöhnliche Frage gestellt gibt dasselbe Ziel.
#[test]
fn kran_bindend_und_als_frage() {
    let b = Bestand::aus_quellen([(ModellName::neu("kran"), Quelle::Text(KRAN.into()))]);
    let mut frage = Frage::leer(ModellName::neu("kran"));
    for (n, w) in [
        ("Q", "10000"),
        ("L", "22"),
        ("HK", "1"),
        ("v_h", "0.13"),
        ("H_max", "2"),
        ("R_zul", "80000"),
        ("t_w", "0.005757585914120929"),
        ("t_f", "0.0058645107948606685"),
        ("a", "2"),
        ("D_R", "0.4"),
        ("h", "1"),
        ("b", "0.5"),
    ] {
        frage.groessen.push(Eintrag {
            groesse: GroesseName::neu(n),
            rolle: Rolle::Bekannt(w.into()),
        });
    }
    for g in ["K", "eta_R"] {
        frage.groessen.push(Eintrag {
            groesse: GroesseName::neu(g),
            rolle: Rolle::Gesucht,
        });
    }
    frage.nachweise.push(BlockName::neu("Radlast zulaessig"));
    frage.start = Some(protokoll::PunktName::neu("Beispielkran"));
    let bereich = |unten, oben| Some(protokoll::Bereich { unten, oben });
    let anfrage = VariantenAnfrage {
        frage,
        achsen: vec![
            Achsenangabe::Tabelle {
                tabelle: AuswahlName::neu("Werkstoff"),
                zeilen: Vec::new(),
            },
            Achsenangabe::Groesse {
                groesse: GroesseName::neu("n_R"),
                von: "1".into(),
                bis: "4".into(),
            },
        ],
        suche: Some(Suchvorgabe {
            ziel: Some((GroesseName::neu("K"), protokoll::Zielrichtung::Kleinstes)),
            optimiert: vec![
                protokoll::Optimiert {
                    groesse: GroesseName::neu("h"),
                    suchbereich: bereich(0.8, 1.5),
                },
                protokoll::Optimiert {
                    groesse: GroesseName::neu("b"),
                    suchbereich: bereich(0.3, 0.8),
                },
            ],
            auslegungsfaelle: vec![protokoll::Auslegungsfall {
                name: "schwer".into(),
                werte: vec![(GroesseName::neu("Q"), "12500".into())],
            }],
        }),
    };
    let a = b.varianten(&anfrage).unwrap_or_else(|f| panic!("{f:?}"));
    assert_eq!(a.kombinationen, 12);
    let beste = &a.varianten[a.beste.unwrap()];
    let e = beste.ergebnis.as_ref().unwrap_or_else(|f| panic!("{f:?}"));
    assert!(!e.bindend.is_empty(), "{e:?}");
    let gestellt = b
        .variante_als_frage(&anfrage, beste.nummer)
        .unwrap_or_else(|f| panic!("{f:?}"));
    let antwort = b.frage(&gestellt).unwrap_or_else(|f| panic!("{f:?}"));
    let k = antwort
        .mit_zahl()
        .find(|w| w.gesucht.als_str() == "K")
        .unwrap()
        .wert;
    let ziel = e.ziel.unwrap();
    assert!((k - ziel).abs() <= 1e-9 * ziel, "{k} != {ziel}");
    assert!(b.variante_als_frage(&anfrage, 12).is_err());
}

/// V4: Die Zahl der Kombinationen vor dem Rechnen, mit der Grenze des Kerns.
#[test]
fn umfang_vor_dem_rechnen() {
    let b = Bestand::aus_quellen([(ModellName::neu("formen"), Quelle::Text(FORMEN.into()))]);
    let anfrage = VariantenAnfrage {
        frage: frage(),
        achsen: vec![
            Achsenangabe::Tabelle {
                tabelle: AuswahlName::neu("Form"),
                zeilen: Vec::new(),
            },
            Achsenangabe::Tabelle {
                tabelle: AuswahlName::neu("Werkstoff"),
                zeilen: vec![ZeilenName::neu("Stahl")],
            },
        ],
        suche: None,
    };
    let u = b
        .variantenumfang(&anfrage)
        .unwrap_or_else(|f| panic!("{f:?}"));
    assert_eq!(
        u.achsen,
        [("Form".to_owned(), 3), ("Werkstoff".to_owned(), 1)]
    );
    assert_eq!(u.kombinationen, 3);
    assert!(u.passt());
    assert_eq!(u.grenze, wirknetz_kern::GRENZE_VARIANTEN);
}

/// V4: Eine leere Seite der Spanne einer Größenachse reicht bis zur Grenze im Modell.
#[test]
fn groessenachse_mit_einer_seite() {
    let b = Bestand::aus_quellen([(ModellName::neu("kran"), Quelle::Text(KRAN.into()))]);
    let zahl = |von: &str, bis: &str| {
        let anfrage = VariantenAnfrage {
            frage: Frage::leer(ModellName::neu("kran")),
            achsen: vec![Achsenangabe::Groesse {
                groesse: GroesseName::neu("n_R"),
                von: von.into(),
                bis: bis.into(),
            }],
            suche: None,
        };
        b.variantenumfang(&anfrage)
            .unwrap_or_else(|f| panic!("{f:?}"))
            .kombinationen
    };
    assert_eq!(zahl("", ""), 8);
    assert_eq!(zahl("", "3"), 3);
    assert_eq!(zahl("6", ""), 3);
}
