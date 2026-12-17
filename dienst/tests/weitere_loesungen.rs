//! Weitere Lösungen (L1 Teil C) über das Protokoll: Nebenlösungen mit Werten und Fall, der
//! Abbruch und die Meldung am Umkehrpunkt in der Antwort auf die Frage.

use dienst::{Bestand, Quelle};
use protokoll::{
    Eintrag, Frage, FrageFehler, GroesseName, ModellName, Rolle, Vollstaendigkeit,
    WeitereLoesungenAnfrage,
};

const RECHTECK: &str = "quantity x [m] 0.1..9.9\nquantity A [m^2] 0..\n\
quantity z [m] 0..\nblock Flaeche: A = x*(10[m] - x)\nblock Folge: z = 2*x + 1[m]\n";

fn frage(bekannt: &[(&str, &str)], gesucht: &[&str]) -> Frage {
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
        modell: ModellName::neu("m"),
        groessen,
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

fn bestand(text: &str) -> Bestand {
    Bestand::aus_quellen([(ModellName::neu("m"), Quelle::Text(text.into()))])
}

#[test]
fn nebenloesung_mit_werten_ueber_das_protokoll() {
    let b = bestand(RECHTECK);
    let anfrage = WeitereLoesungenAnfrage {
        frage: frage(&[("A", "16[m^2]")], &["x", "z"]),
        laeufe: None,
    };
    let a = b.weitere_loesungen(&anfrage, &|| false).unwrap();
    assert_eq!(a.teile.len(), 1, "{a:?}");
    let n = &a.teile[0].nebenloesungen;
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].vollstaendig, Vollstaendigkeit::Vollstaendig);
    let z = n[0]
        .gesucht
        .iter()
        .find(|w| w.groesse.als_str() == "z")
        .unwrap();
    assert!((z.wert - 17.0).abs() < 1e-6, "{z:?}");
    assert!(!a.begrenzt && !a.abgebrochen && a.laeufe > 0);
}

#[test]
fn abbruch_wird_gemeldet() {
    let b = bestand(RECHTECK);
    let anfrage = WeitereLoesungenAnfrage {
        frage: frage(&[("A", "16[m^2]")], &["x"]),
        laeufe: None,
    };
    let a = b.weitere_loesungen(&anfrage, &|| true).unwrap();
    assert!(
        a.abgebrochen && a.teile.is_empty() && a.laeufe == 0,
        "{a:?}"
    );
}

#[test]
fn die_antwort_auf_die_frage_nennt_das_erreichbare() {
    let b = bestand(RECHTECK);
    let FrageFehler::NichtErreichbar {
        text, erreichbar, ..
    } = b
        .frage(&frage(&[("A", "25.1[m^2]")], &["x"]))
        .err()
        .unwrap()
    else {
        panic!("NichtErreichbar erwartet");
    };
    assert_eq!(erreichbar.verlangt.groesse.als_str(), "A");
    assert!((erreichbar.verlangt.wert - 25.1).abs() < 1e-9);
    assert!(erreichbar.erreichbar <= 25.0 && erreichbar.erreichbar > 24.9);
    assert_eq!(erreichbar.bei[0].einheit, "m");
    assert!(
        text.contains("nicht erreichbar") && text.contains("bis etwa 24.9"),
        "{text}"
    );
}
