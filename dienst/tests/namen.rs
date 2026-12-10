//! Vertrag M8 Teil B: Namen mit Umlauten und griechischen Buchstaben auf dem Weg
//! Adresse, Dienst, Antwort, Adresse.

use dienst::{Bestand, Quelle};
use protokoll::{BlockName, Frage, GroesseName, ModellName, SuchAnfrage, VerlaufWahl};

const UMLAUTE: &str = include_str!("../../modelle/messgerät_umlaute.wn");
const NACHWEISE: &str = include_str!("../../modelle/messgeraet_nachweise.wn");

fn bestand() -> Bestand {
    Bestand::aus_quellen([
        (
            ModellName::neu("messgerät_umlaute"),
            Quelle::Text(UMLAUTE.into()),
        ),
        (
            ModellName::neu("messgeraet_nachweise"),
            Quelle::Text(NACHWEISE.into()),
        ),
    ])
}

/// Frage A als Abfrage-Paare, mit den Namen des jeweiligen Modells.
fn frage_a(modell: &str, eps: &str, h: &str, rho: &str, sig: &str) -> Frage {
    let paare = [
        ("bekannt", "S:50e3".to_owned()),
        ("bekannt", "L:0.2".to_owned()),
        ("bekannt", "c:0.01".to_owned()),
        ("bekannt", "b:0.076".to_owned()),
        ("bekannt", format!("{h}:0.0133")),
        ("bekannt", "E:210e9".to_owned()),
        ("bekannt", format!("{rho}:7850")),
        ("bekannt", format!("{sig}:250e6")),
        ("bekannt", "b_min:0.030".to_owned()),
        ("gesucht", eps.to_owned()),
        ("nachweis", "Spannungsnachweis".to_owned()),
        ("start", "Bezug".to_owned()),
    ];
    Frage::aus_abfrage(
        ModellName::neu(modell),
        paare.iter().map(|(k, v)| (*k, v.as_str())),
    )
}

#[test]
fn umlaute_ueberstehen_den_weg() {
    let b = bestand();
    let umlaut = frage_a("messgerät_umlaute", "ε", "Rückenhöhe", "ρ", "σ_zul");
    // Adresse hin und zurück: dieselbe Frage.
    let zurueck = Frage::aus_abfrage(
        umlaut.modell.clone(),
        umlaut.als_abfrage().iter().map(|(k, v)| (*k, v.as_str())),
    );
    assert_eq!(zurueck, umlaut);

    let a = b.frage(&umlaut).unwrap();
    let ascii = b
        .frage(&frage_a(
            "messgeraet_nachweise",
            "eps",
            "h",
            "rho",
            "sig_zul",
        ))
        .unwrap();
    let (e, e_ascii) = (
        a.mit_zahl().next().unwrap(),
        ascii.mit_zahl().next().unwrap(),
    );
    assert_eq!(e.gesucht, GroesseName::neu("ε"));
    assert!((e.wert / e_ascii.wert - 1.0).abs() < 1e-12);
    let h = e
        .wirkungen
        .eintraege()
        .iter()
        .find(|w| w.bekannt.als_str() == "Rückenhöhe")
        .unwrap();
    assert!((h.einfluss.wert + 1.85).abs() < 0.01, "{}", h.einfluss.wert);
    assert!(a.verzeichnis.groesse(&GroesseName::neu("σ_zul")).is_some());

    // Wahl eines Verlaufs mit griechischem und umgelautetem Namen.
    let wahl = VerlaufWahl::aus_wert("ε:Rückenhöhe").unwrap();
    assert_eq!(wahl.als_wert(), "ε:Rückenhöhe");
}

#[test]
fn suche_ohne_gross_und_klein_auch_bei_umlauten() {
    let b = bestand();
    for text in ["RÜCKEN", "rücken", "Σ_ZUL"] {
        let treffer = b
            .suche_groessen(&SuchAnfrage {
                modell: ModellName::neu("messgerät_umlaute"),
                text: text.to_owned(),
                art: None,
                ohne: Vec::new(),
                ohne_bloecke: Vec::new(),
            })
            .unwrap();
        assert!(!treffer.eintraege().is_empty(), "{text}: kein Treffer");
    }
}

/// µ von der Tastatur findet eine Größe μ (griechisch) und umgekehrt, in Name und
/// Beschreibung, groß wie klein.
#[test]
fn suche_faltet_doppelgaenger() {
    let modell = "quantity μ [1] \"Reibwert µ der Paarung\"\nquantity F [N]\nquantity N [N]\nblock R: F = μ*N\n";
    let b = Bestand::aus_quellen([(ModellName::neu("reibung"), Quelle::Text(modell.into()))]);
    for text in ["µ", "μ", "Μ", "reibwert µ"] {
        let treffer = b
            .suche_groessen(&SuchAnfrage {
                modell: ModellName::neu("reibung"),
                text: text.into(),
                art: None,
                ohne: Vec::new(),
                ohne_bloecke: Vec::new(),
            })
            .unwrap();
        assert!(
            treffer
                .eintraege()
                .iter()
                .any(|g| g.name == GroesseName::neu("μ")),
            "{text:?} findet μ nicht"
        );
    }
}

#[test]
fn suche_laesst_gelistete_groessen_weg() {
    let b = bestand();
    let suche = |ohne: Vec<GroesseName>| {
        b.suche_groessen(&SuchAnfrage {
            modell: ModellName::neu("messgerät_umlaute"),
            text: "rücken".to_owned(),
            art: None,
            ohne,
            ohne_bloecke: Vec::new(),
        })
        .unwrap()
    };
    let alle = suche(Vec::new());
    let erste = alle.eintraege().first().expect("ein Treffer").name.clone();
    let ohne_erste = suche(vec![erste.clone()]);
    assert_eq!(ohne_erste.gesamt() + 1, alle.gesamt());
    assert!(ohne_erste.eintraege().iter().all(|i| i.name != erste));
}

#[test]
fn suche_laesst_gewaehlte_nachweise_weg() {
    let b = bestand();
    let suche = |ohne_bloecke: Vec<BlockName>| {
        b.suche_nachweise(&SuchAnfrage {
            modell: ModellName::neu("messgerät_umlaute"),
            text: "nachweis".to_owned(),
            art: None,
            ohne: Vec::new(),
            ohne_bloecke,
        })
        .unwrap()
    };
    let alle = suche(Vec::new());
    let erster = alle
        .eintraege()
        .first()
        .expect("ein Treffer")
        .name
        .name()
        .clone();
    let ohne_ersten = suche(vec![erster.clone()]);
    assert_eq!(ohne_ersten.gesamt() + 1, alle.gesamt());
    assert!(
        ohne_ersten
            .eintraege()
            .iter()
            .all(|i| i.name.name() != &erster)
    );
}
