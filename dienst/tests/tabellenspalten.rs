//! V1 Teil 3: Eine Variantentabelle als Spalte einer anderen. Die Wahl der äußeren Zeile
//! legt die Zeilen der inneren fest; die Frage rechnet damit wie mit einzeln gewählten
//! Zeilen, die Nachbarwahl wechselt nur die äußere Tabelle.
#![expect(
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Antwort, AuswahlName, Eintrag, Frage, FrageFehler, GroesseName, ModellName, Nachbarwahl, Rolle,
    Wahl, WirkungAnfrage, Wirkungsquelle, ZeilenName,
};

const MODELL: &str = "\n\
\n\
\n\
quantity F [N] 0..\n\
variants Werkstoff: Re [MPa] 0..\n\
\x20   S235: 235\n\
\x20   S355: 355\n\
variants Form: A [mm^2] 0..\n\
\x20   Rohr:   10[mm]*t\n\
\x20   Platte: 20[mm]*t\n\
variants Ausführung: Form, Werkstoff, t [mm] 0..\n\
\x20   leicht: Rohr,   S355, 2\n\
\x20   schwer: Platte, S235, 10\n\
block Last: F = Re*A\n\
";

fn bestand() -> Bestand {
    Bestand::aus_quellen([(ModellName::neu("m"), Quelle::Text(MODELL.into()))])
}

fn frage(wahlen: &[(&str, &str)]) -> Frage {
    Frage {
        modell: ModellName::neu("m"),
        groessen: vec![Eintrag {
            groesse: GroesseName::neu("F"),
            rolle: Rolle::Gesucht,
        }],
        nachweise: vec![],
        start: None,
        zusatz: vec![],
        wahlen: wahlen
            .iter()
            .map(|(a, z)| Wahl {
                auswahl: AuswahlName::neu(*a),
                zeile: ZeilenName::neu(*z),
            })
            .collect(),
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn kraft(a: &Antwort) -> f64 {
    a.mit_zahl()
        .find(|e| e.gesucht.als_str() == "F")
        .unwrap_or_else(|| panic!("F fehlt"))
        .wert
}

fn relativ(ist: f64, soll: f64) -> f64 {
    (ist / soll - 1.0).abs()
}

#[test]
fn aeussere_zeile_legt_die_inneren_fest() {
    let b = bestand();
    let leicht = b
        .frage(&frage(&[("Ausführung", "leicht")]))
        .unwrap_or_else(|e| panic!("{e:?}"));
    // S355, Rohr mit t = 2 mm: 355 MPa * 20 mm².
    assert!(relativ(kraft(&leicht), 355.0 * 20.0) < 1e-12);
    let schwer = b.frage(&frage(&[("Ausführung", "schwer")])).unwrap();
    assert!(relativ(kraft(&schwer), 235.0 * 200.0) < 1e-12);

    // Die festgelegte Tabelle selbst zu wählen, ist ein Fehler, der die äußere nennt.
    match b.frage(&frage(&[("Ausführung", "leicht"), ("Form", "Platte")])) {
        Err(FrageFehler::BestimmteTabelle { auswahl, durch }) => {
            assert_eq!((auswahl.als_str(), durch.als_str()), ("Form", "Ausführung"));
        }
        andere => panic!("{andere:?}"),
    }
    // Ohne Wahl fehlt die Wahl der äußeren Tabelle, nicht die der inneren.
    match b.frage(&frage(&[])) {
        Err(FrageFehler::WahlFehlt { auswahl }) => assert_eq!(auswahl.als_str(), "Ausführung"),
        andere => panic!("{andere:?}"),
    }
}

#[test]
fn nachbarwahl_wechselt_die_aeussere_tabelle() {
    let b = bestand();
    let w = b
        .wirkung(&WirkungAnfrage {
            frage: frage(&[("Ausführung", "leicht")]),
            ueber: Wirkungsquelle::Auswahl(AuswahlName::neu("Ausführung")),
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    let schwer = w
        .zeilen
        .iter()
        .find(|z| z.wahl == Nachbarwahl::Zeile(ZeilenName::neu("schwer")))
        .unwrap_or_else(|| panic!("schwer fehlt"));
    let f = schwer
        .ergebnis
        .as_ref()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .werte
        .iter()
        .find(|(g, _)| g.als_str() == "F")
        .unwrap_or_else(|| panic!("F fehlt"))
        .1;
    assert!(relativ(f, 235.0 * 200.0) < 1e-12);
}

struct OhneAblage;

impl dienst::Ablage for OhneAblage {
    fn schreibe(&self, _: &protokoll::DateiPfad, _: &str) -> std::io::Result<()> {
        Ok(())
    }
    fn lege_an(&self, _: &protokoll::DateiPfad, _: &str) -> std::io::Result<()> {
        Ok(())
    }
}

/// Im Bild der Ebene ist jede Tabelle ein Knoten: Die äußere hat eine Linie zu jeder
/// Tabelle in ihren Spalten, eine Tabelle mit Formeln eine zu jeder Größe ihrer Zellen;
/// der Fallblock einer Formelspalte steht nicht für sich; Spaltengrößen haben keinen
/// eigenen Knoten, Linien zu ihnen enden an der Tabelle.
#[test]
fn tabellen_im_bild_der_ebene() {
    use protokoll::{
        DateiPfad, EbenenAnfrage, Ebenenelement, Ebeneninhalt, Ebenenwahl, Verbindungsart,
    };
    let datei = DateiPfad::neu("m.wn").unwrap_or_else(|e| panic!("{e:?}"));
    let ord = dienst::Ordner::neu(
        [(datei.clone(), Quelle::Text(MODELL.to_owned()))],
        Box::new(OhneAblage),
    );
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei,
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap_or_else(|e| panic!("{e:?}"));
    let Ebeneninhalt::Lage(l) = bild.inhalt else {
        panic!("keine Lage");
    };
    let namen: Vec<String> = l
        .knoten
        .iter()
        .map(|k| match &k.element {
            Ebenenelement::Groesse(g) => g.name.to_string(),
            Ebenenelement::Block(b) => format!("block:{}", b.name),
            Ebenenelement::Auswahl(a) => format!("tabelle:{}", a.name),
            Ebenenelement::Teil { name, .. } => name.to_string(),
            Ebenenelement::Werkzeug(w) => w.name.clone(),
        })
        .collect();
    assert_eq!(
        namen.iter().filter(|n| n.starts_with("block:")).count(),
        1,
        "nur der Block Last: {namen:?}"
    );
    let linien: Vec<(&str, &str, &Verbindungsart)> = l
        .verbindungen
        .iter()
        .map(|v| {
            (
                namen[v.a.stelle()].as_str(),
                namen[v.b.stelle()].as_str(),
                &v.art,
            )
        })
        .collect();
    for (a, b, art) in [
        ("tabelle:Ausführung", "tabelle:Form", Verbindungsart::Wahl),
        (
            "tabelle:Ausführung",
            "tabelle:Werkstoff",
            Verbindungsart::Wahl,
        ),
        ("tabelle:Form", "tabelle:Ausführung", Verbindungsart::Port),
        ("block:Last", "tabelle:Form", Verbindungsart::Port),
    ] {
        assert!(linien.contains(&(a, b, &art)), "{a} – {b}: {linien:?}");
    }
    // Die Spaltengrößen sind Ausgänge ihrer Tabelle, keine eigenen Knoten.
    for spalte in ["A", "Re", "t"] {
        assert!(
            !namen.iter().any(|n| n == spalte),
            "Knoten für Spaltengröße {spalte}: {namen:?}"
        );
    }
}
