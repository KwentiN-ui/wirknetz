//! Rechengang (M11 Teil B) über das Protokoll: Formeln in Stücken, Gründe, eingesetzte
//! Formel und Näherung.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Eingesetzt, Eintrag, Formel, FormelStueck, Frage, FrageFehler, GroesseName, Grund, Gueltigkeit,
    ModellName, PunktName, RechengangAnfrage, RechengangAntwort, Rolle, Schritt, Wertart,
};

const GERADE: &str = include_str!("../../modelle/getriebestufe_gerade.wn");

const AP2: [(&str, &str); 14] = [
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
    ("fK", "290.58"),
    ("ZE", "0.1898"),
    ("sigHzul", "1200"),
    ("x_max", "1.5"),
];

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

fn gang(
    quelle: &str,
    bekannt: &[(&str, &str)],
    gesucht: &[&str],
    ziel: &str,
) -> Result<RechengangAntwort, FrageFehler> {
    let bestand = Bestand::aus_quellen([(ModellName::neu("m"), Quelle::Text(quelle.into()))]);
    let start = quelle.contains("point AP2_Stufe1").then_some("AP2_Stufe1");
    bestand.rechengang(&RechengangAnfrage {
        frage: frage("m", bekannt, gesucht, start),
        ziel: GroesseName::neu(ziel),
    })
}

fn formel_von<'a>(g: &'a RechengangAntwort, name: &str) -> &'a Schritt {
    g.schritte
        .eintraege()
        .iter()
        .find(|s| match s {
            Schritt::Formel { groesse, .. } | Schritt::Numerisch { groesse, .. } => {
                groesse.als_str() == name
            }
            Schritt::Gemeinsam { .. } => false,
        })
        .unwrap()
}

fn art(f: &Formel, name: &str) -> &'static str {
    f.stuecke
        .iter()
        .find_map(|s| match s {
            FormelStueck::Bekannt(g) if g.als_str() == name => Some("bekannt"),
            FormelStueck::Berechnet(g) if g.als_str() == name => Some("berechnet"),
            _ => None,
        })
        .unwrap_or("fehlt")
}

#[test]
fn vorwaerts_mit_formeln_in_stuecken() {
    let g = gang(GERADE, &AP2, &["sigH1"], "sigH1").unwrap();
    let schritte = g.schritte.eintraege();
    assert_eq!(g.schritte.gesamt(), schritte.len());
    assert!(schritte.len() >= 15, "{} Schritte", schritte.len());
    let Some(Schritt::Formel { groesse, wert, .. }) = schritte.last() else {
        panic!("letzter Schritt keine Formel");
    };
    assert_eq!(groesse.als_str(), "sigH1");
    let Schritt::Formel {
        formel,
        gueltigkeit,
        wert: w_atw,
        ..
    } = formel_von(&g, "atw")
    else {
        panic!("atw keine Formel");
    };
    assert_eq!(formel.to_string(), "acos(m*(z1 + z2)*cos(alpha)/(2*a))");
    assert_eq!(*gueltigkeit, Gueltigkeit::AstDesOrts);
    assert!(*w_atw > 0.3 && *w_atw < 0.5, "atw = {w_atw}");
    assert_eq!(art(formel, "m"), "bekannt");
    let Schritt::Formel { formel: f_v, .. } = formel_von(&g, "v") else {
        panic!("v keine Formel");
    };
    assert_eq!(art(f_v, "d1"), "berechnet");
    assert_eq!(art(f_v, "n"), "bekannt");
    assert!(matches!(g.eingesetzt, Eingesetzt::ZuGross { knoten, grenze } if knoten > grenze));
    // Näherung: am Ort der gelöste Wert, Terme nach Betrag, jede Größe im Verzeichnis.
    assert!((g.naeherung.z0 - wert).abs() < 1e-9 * wert);
    assert_eq!(g.naeherung.wertart, Wertart::Positiv);
    let terme = g.naeherung.terme.eintraege();
    assert!(terme.iter().any(|t| t.groesse.als_str() == "a"));
    for t in terme {
        assert!(g.verzeichnis.groessen.iter().any(|i| i.name == t.groesse));
    }
    assert!(
        g.verzeichnis
            .bloecke
            .iter()
            .any(|b| b.name.to_string().contains("Betriebseingriff"))
    );
}

#[test]
fn rueckwaerts_numerisch_und_nicht_geschlossen() {
    let bekannt: Vec<_> = AP2
        .iter()
        .copied()
        .filter(|(n, _)| *n != "a")
        .chain([("xs", "0.5")])
        .collect();
    let g = gang(GERADE, &bekannt, &["a"], "a").unwrap();
    assert!(matches!(
        formel_von(&g, "atw"),
        Schritt::Numerisch {
            grund: Grund::Mehrfach { anzahl: 2 },
            ..
        }
    ));
    let Schritt::Formel { formel, .. } = formel_von(&g, "a") else {
        panic!("a keine Formel");
    };
    assert_eq!(art(formel, "atw"), "berechnet");
    let Eingesetzt::NichtGeschlossen {
        schritt: Schritt::Numerisch { groesse, .. },
    } = &g.eingesetzt
    else {
        panic!("{:?}", g.eingesetzt);
    };
    assert_eq!(groesse.als_str(), "atw");
}

#[test]
fn kleines_modell_geschlossen_eingesetzt() {
    let quelle = "quantity m [kg] 0..\nquantity g [m/s^2] 0..\nquantity A [m^2] 0..\nquantity F [N] 0..\n\
                  quantity sig [Pa] 0..\nblock Last: F = m*g\nblock Spannung: sig = F/A";
    let g = gang(
        quelle,
        &[("m", "2"), ("g", "9.81"), ("A", "0.01")],
        &["sig"],
        "sig",
    )
    .unwrap();
    let Eingesetzt::Geschlossen {
        formel,
        gueltigkeit,
    } = &g.eingesetzt
    else {
        panic!("{:?}", g.eingesetzt);
    };
    assert_eq!(formel.to_string(), "m*g/A");
    assert_eq!(*gueltigkeit, Gueltigkeit::Allgemein);
    assert!(
        formel
            .stuecke
            .iter()
            .all(|s| !matches!(s, FormelStueck::Berechnet(_)))
    );
    let Schritt::Formel { formel, .. } = formel_von(&g, "sig") else {
        panic!("sig keine Formel");
    };
    assert_eq!(art(formel, "F"), "berechnet");
    assert_eq!(g.schritte.eintraege().len(), 2);
}

#[test]
fn wurzel_auf_dem_ast_des_orts() {
    let quelle = "quantity x [1] -5..0\nquantity y [1] -10..30\nblock P: y = x^2 - 4";
    let g = gang(quelle, &[("y", "5")], &["x"], "x").unwrap();
    let Eingesetzt::Geschlossen {
        formel,
        gueltigkeit,
    } = &g.eingesetzt
    else {
        panic!("{:?}", g.eingesetzt);
    };
    assert_eq!(formel.to_string(), "-sqrt(y + 4)");
    assert_eq!(*gueltigkeit, Gueltigkeit::AstDesOrts);
    assert_eq!(g.naeherung.wertart, Wertart::MitVorzeichen);
}

#[test]
fn ziel_keine_unbekannte() {
    let f = gang(GERADE, &AP2, &["sigH1"], "m").unwrap_err();
    assert!(matches!(f, FrageFehler::Struktur { .. }), "{f:?}");
    let f = gang(GERADE, &AP2, &["sigH1"], "gibtsnicht").unwrap_err();
    assert!(matches!(f, FrageFehler::UnbekannteKennung(_)), "{f:?}");
}
