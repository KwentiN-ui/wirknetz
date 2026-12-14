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
}

const LAGER: &str = "\
quantity C [kN] 0..     \"Tragzahl\"
quantity C_erf [kN] 0.. \"Erforderliche Tragzahl\"
quantity P [kN] 0..     \"Lagerlast\"
quantity L10 [1] 0..    \"Lebensdauer\"
block Erforderlich: C_erf = P*L10^(1/3)
block Haelt:        C >= C_erf
variants Lager: C [kN]
    \"6204\": 13.5
    \"6205\": 14.8
    \"6206\": 20.3
    \"6207\": 27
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

#[test]
fn parametersatz_nimmt_die_werte_des_punkts_und_der_punkt_waehlt_die_zeile() {
    let text = "quantity F [N] 0.. \"Last\"\nquantity L [m] 0.. \"Länge\"\nquantity A [mm^2] 0.. \"Fläche\"\n\npoint P1: F = 1000[N], L = 1.5[m], A = 400[mm^2]\n";
    let speicher = Speicher::default();
    let ord = Ordner::neu(
        [(p("m.wn"), Quelle::Text(text.to_owned()))],
        Box::new(speicher.clone()),
    );
    let r = aendere(
        &ord,
        Katalogaenderung::Parametersatz {
            name: "Last".to_owned(),
            groessen: vec!["F".to_owned(), "L".to_owned()],
            punkt: None,
        },
    );
    assert!(matches!(r, Befehlsergebnis::Gespeichert { .. }), "{r:?}");
    let neu = speicher.0.lock().unwrap().get(&p("m.wn")).cloned().unwrap();
    let l = tabellen(&ord);
    let t = &l.tabellen[0];
    assert_eq!(t.name, "Last", "{neu}");
    assert_eq!(t.zeilen[0].name, "P1", "{neu}");
    // Die Einheit steht im Kopf, die Zelle trägt die Zahl.
    assert_eq!(t.zeilen[0].zellen[0].text, "1000", "{neu}");
    assert_eq!(t.spalten[0].kopfeinheit.as_deref(), Some("N"), "{neu}");
    assert_eq!(t.am_punkt.as_deref(), Some("P1"), "{neu}");
    let punkt = neu.lines().find(|z| z.starts_with("point")).unwrap();
    assert!(!punkt.contains("F ="), "{punkt}");
    assert!(punkt.contains("A = 400[mm^2]"), "{punkt}");
    assert!(punkt.contains(&format!("{} = P1", t.name)), "{punkt}");
}
