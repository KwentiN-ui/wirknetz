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

fn x_am_ende(a: &protokoll::VerlaufAntwort) -> Option<(f64, f64)> {
    let p = a.punkte.last()?;
    Some((p.x, *p.werte.first()?))
}

/// Rechteck über A: Haupt- und Nebenast laufen bei A = 25 m² bei x = 5 m zusammen; mit der
/// Belegung der Nebenlösung als Start sind die Äste vertauscht.
#[test]
fn rechteck_zeigt_beide_aeste_bis_zum_umkehrpunkt() {
    let b = bestand(RECHTECK);
    let fr = frage(&[("A", "16[m^2]")], &["x"]);
    let weitere = b
        .weitere_loesungen(
            &WeitereLoesungenAnfrage {
                frage: fr.clone(),
                laeufe: None,
            },
            &|| false,
        )
        .unwrap();
    let neben = &weitere.teile[0].nebenloesungen[0];
    let haupt_x = weitere.teile[0].jetzt[0].wert;
    let neben_x = neben.belegung[0].wert;
    assert!((haupt_x - neben_x).abs() > 1.0);

    let anfrage = protokoll::VerlaufAnfrage {
        frage: fr,
        ueber: GroesseName::neu("A"),
        spanne: None,
    };
    let haupt = b.verlauf(&anfrage).unwrap();
    let ast = b
        .verlauf_auf_ast(&protokoll::NebenastAnfrage {
            verlauf: anfrage.clone(),
            belegung: neben.belegung.clone(),
        })
        .unwrap();
    // Beide enden am Umkehrpunkt A ~ 25 bei x ~ 5.
    for v in [&haupt, &ast] {
        let (a_ende, x_ende) = x_am_ende(v).unwrap();
        assert!((a_ende - 25.0).abs() < 0.5, "{a_ende}");
        assert!((x_ende - 5.0).abs() < 0.5, "{x_ende}");
    }
    // Am Ort liegen die Äste auf verschiedenen Seiten von x = 5.
    let am_ort = |v: &protokoll::VerlaufAntwort| v.punkte[v.ort].werte[0];
    assert!((am_ort(&haupt) - haupt_x).abs() < 1e-6);
    assert!((am_ort(&ast) - neben_x).abs() < 1e-6);

    // Ein Start, der den Ast nicht trifft, wird abgelehnt statt still zu wechseln.
    let falsch = b.verlauf_auf_ast(&protokoll::NebenastAnfrage {
        verlauf: anfrage,
        belegung: vec![protokoll::Groessenwert {
            groesse: GroesseName::neu("z"),
            wert: 1.0,
        }],
    });
    assert!(falsch.is_err());
}
