//! V3: Vertrag der Frage über diskrete Achsen zwischen Dienst und App. Die Antwort nennt
//! Achsen, Kombinationen in Aufzählreihenfolge und den Grund einer Kombination ohne
//! Ergebnis.

use dienst::{Bestand, Quelle};
use protokoll::{
    Achsenangabe, Achsenwert, AuswahlName, Eintrag, Frage, GroesseName, ModellName, Rolle,
    VariantenAnfrage, ZeilenName,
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
