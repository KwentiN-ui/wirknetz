//! Frühe Auslegung (M13 Teil B) über das Protokoll: Kennzeichnung auf Stärke, Ergebnis ohne
//! Zahl mit jeder Tendenz, „heben“, fehlender Bezug, Gültigkeit nahe dem Bezug, Stärke mit
//! Vorzeichen, Abgleich mit Blöcken unterhalb von Verlauf.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    AbgleichAnfrage, Antwort, BlockName, Blockkennung, Eintrag, Frage, FrageFehler, Fruehergebnis,
    GroesseName, Gueltigkeit, LadeFehler, ModellName, ModellZustand, OhneZahl, PunktName,
    RechengangAnfrage, ReiheName, Rolle, Schritt, SpaltenRolle, Spanne, Tendenz, VerlaufAnfrage,
    Wissensform,
};

const KRAN: &str = include_str!("../../pruefung/modelle/kran_frueh.wn");

/// Kleines Modell mit jeder Tendenz: `z` aus einer Waage über `a` (andere Seite) und `c`
/// (dieselbe Seite), `y` aus einer Abhängigkeit über `d`.
const TENDENZEN: &str = "quantity a [1] 0..\nquantity c [1] 0..\nquantity d [1] 0..\nquantity z [1] 0..\n\
    quantity y [1] 0..\nblock W: balance z, c | a\nblock A: depends y, d\n";

fn bestand() -> Bestand {
    Bestand::aus_quellen([
        (ModellName::neu("kran_frueh"), Quelle::Text(KRAN.into())),
        (ModellName::neu("tendenzen"), Quelle::Text(TENDENZEN.into())),
        (
            ModellName::neu("vorzeichen"),
            Quelle::Text(
                "quantity x [1] -1..1\nquantity w [1] 0..\nblock S: scaling w * x^2\n".into(),
            ),
        ),
        (
            ModellName::neu("kran_abgleich"),
            Quelle::Text(format!(
                "{KRAN}\ndata D: Q, m_K\nrow D: 1000, 200\nrow D: 2000, 300\n"
            )),
        ),
    ])
}

/// Vorgaben und Entwurf des Beispielkrans als bekannte Größen.
const KRAN_BEKANNT: [(&str, &str); 14] = [
    ("Q", "10000"),
    ("L", "22"),
    ("HK", "1"),
    ("v_h", "0.13"),
    ("H_max", "2"),
    ("R_zul", "80000"),
    ("h", "1"),
    ("b", "0.5"),
    ("t_w", "0.005757585914120929"),
    ("t_f", "0.0058645107948606685"),
    ("a", "2"),
    ("sig_y", "235000000"),
    ("n_R", "1.0849336447381461"),
    ("D_R", "0.4"),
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

fn kran(gesucht: &[&str]) -> Frage {
    frage("kran_frueh", &KRAN_BEKANNT, gesucht, Some("Beispielkran"))
}

fn modellblock(name: &str) -> Blockkennung {
    Blockkennung::Modell(BlockName::neu(name))
}

fn ohne<'a>(a: &'a Antwort, name: &str) -> &'a OhneZahl {
    a.ohne_zahl()
        .find(|o| o.gesucht.als_str() == name)
        .unwrap_or_else(|| panic!("{name} ohne Zahl fehlt: {:?}", a.ergebnisse))
}

fn tendenz<'a>(o: &'a OhneZahl, ueber: &str) -> &'a Tendenz {
    &o.tendenzen
        .eintraege()
        .iter()
        .find(|t| t.bekannt.als_str() == ueber)
        .unwrap()
        .tendenz
}

#[test]
fn kran_mit_und_ohne_zahl() {
    let a = bestand().frage(&kran(&["eta_sig", "m_ges"])).unwrap();
    // Reihenfolge der Frage, je Größe genau ein Ergebnis.
    let namen: Vec<&str> = a.ergebnisse.iter().map(|e| e.gesucht().als_str()).collect();
    assert_eq!(namen, ["eta_sig", "m_ges"]);
    assert_eq!(a.bezug, Some(PunktName::neu("Beispielkran")));

    let m = a
        .mit_zahl()
        .find(|e| e.gesucht.als_str() == "m_ges")
        .unwrap();
    assert!((m.wert / 4745.955 - 1.0).abs() < 1e-3, "{}", m.wert);
    assert_eq!(m.kennzeichnung.form, Wissensform::Staerke);
    assert!(m.kennzeichnung.bloecke.contains(&modellblock("Katzmasse")));
    assert!(m.kennzeichnung.ist_naeherung());

    let e = ohne(&a, "eta_sig");
    assert!(!e.wegen.is_empty());
    let Tendenz::Gegenlaeufig { steigend, fallend } = tendenz(e, "h") else {
        panic!("{:?}", tendenz(e, "h"));
    };
    assert!(!steigend.is_empty());
    assert!(
        fallend.contains(&modellblock("Widerstandsmoment")),
        "{fallend:?}"
    );

    // Heben: Blöcke unterhalb von Stärke, jeder im Verzeichnis mit seiner Form.
    assert!(!a.heben.is_empty());
    for b in &a.heben {
        let info = a.verzeichnis.block(b.name()).unwrap();
        assert!(info.form.wissensform() < Wissensform::Staerke, "{b}");
    }
    // Größen ohne Zahl haben keine Stützen.
    assert!(a.stuetzen.iter().all(|s| s.gesucht.als_str() == "m_ges"));
}

#[test]
fn nur_formeln_ohne_hinweis_und_ohne_zahl_offen_oder_mit_richtung() {
    let a = bestand().frage(&kran(&["m_T", "eta_B"])).unwrap();
    let m = a.mit_zahl().next().unwrap();
    assert_eq!(m.gesucht.als_str(), "m_T");
    assert!(!m.kennzeichnung.ist_naeherung());
    assert!(m.kennzeichnung.bloecke.is_empty());
    assert!(ohne(&a, "eta_B").tendenzen.gesamt() > 0);
}

#[test]
fn modell_nur_aus_formeln_unveraendert() {
    // Ohne Block unterhalb von Stärke: alle mit Zahl, nichts zu heben.
    let a = bestand().frage(&kran(&["m_T"])).unwrap();
    assert!(a.heben.is_empty());
    assert!(matches!(
        a.ergebnisse.as_slice(),
        [Fruehergebnis::MitZahl(_)]
    ));
    assert!(a.ohne_zahl().next().is_none());
}

#[test]
fn gewaehlter_nachweis_ohne_zahl_nicht_bewertet() {
    // Z hat einen Weg ohne Block unterhalb von Stärke: bewertet neben eta_sig ohne Zahl.
    // S führt über Waagen: nicht bewertbar, mit genau diesen Blöcken.
    let mut frage = kran(&["m_ges", "eta_sig"]);
    frage.zusatz = vec!["Z: R <= R_zul".to_owned(), "S: sig <= sig_y/1.5".to_owned()];
    frage.nachweise = vec![BlockName::neu("Z"), BlockName::neu("S")];
    let bestand = bestand();
    let antwort = bestand.frage(&frage).unwrap();
    assert_eq!(antwort.nachweise.len(), 1);
    assert_eq!(antwort.nicht_bewertet.len(), 1);
    let n = &antwort.nicht_bewertet[0];
    assert_eq!(n.nachweis, Blockkennung::Zusatz(BlockName::neu("S")));
    assert!(
        n.wegen
            .contains(&Blockkennung::Modell(BlockName::neu("Widerstandsmoment")))
    );
    assert!(
        antwort
            .verzeichnis
            .block(&BlockName::neu("Widerstandsmoment"))
            .is_some()
    );

    // Der Verlauf trägt denselben Satz statt Werten des Nachweises.
    let v = bestand
        .verlauf(&VerlaufAnfrage {
            frage: frage.clone(),
            ueber: GroesseName::neu("Q"),
            spanne: None,
        })
        .unwrap();
    assert_eq!(v.nicht_bewertet, antwort.nicht_bewertet);
}

#[test]
fn jede_tendenz() {
    let a = bestand()
        .frage(&frage(
            "tendenzen",
            &[("a", "1"), ("c", "2"), ("d", "3")],
            &["z", "y"],
            None,
        ))
        .unwrap();
    let z = ohne(&a, "z");
    assert_eq!(tendenz(z, "a"), &Tendenz::Steigt);
    assert_eq!(tendenz(z, "c"), &Tendenz::Faellt);
    assert_eq!(tendenz(z, "d"), &Tendenz::KeinEinfluss);
    let y = ohne(&a, "y");
    assert_eq!(
        tendenz(y, "d"),
        &Tendenz::Offen {
            wegen: vec![modellblock("A")]
        }
    );
    assert_eq!(a.heben, [modellblock("W"), modellblock("A")]);
}

#[test]
fn ohne_bezug_mit_passendem_punkt() {
    let f = bestand()
        .frage(&frage("kran_frueh", &KRAN_BEKANNT, &["m_ges"], None))
        .unwrap_err();
    let FrageFehler::OhneBezug {
        block,
        punkt,
        fehlend,
        passend,
    } = &f
    else {
        panic!("{f:?}");
    };
    assert!(
        [modellblock("Katzmasse"), modellblock("Eigengewicht")].contains(block),
        "{block}"
    );
    assert_eq!(punkt, &None);
    assert!(fehlend.gesamt() > 0);
    assert_eq!(passend, &Some(PunktName::neu("Beispielkran")));
    assert!(
        f.to_string()
            .contains("ist eine Stärke und braucht einen Punkt als Bezug")
    );
}

#[test]
fn rechengang_nahe_bezug_und_verlauf() {
    let b = bestand();
    let g = b
        .rechengang(&RechengangAnfrage {
            frage: kran(&["eta_sig", "m_ges"]),
            ziel: GroesseName::neu("m_ges"),
        })
        .unwrap();
    let nahe = g.schritte.eintraege().iter().any(|s| {
        matches!(
            s,
            Schritt::Formel {
                gueltigkeit: Gueltigkeit::NaheBezug { bezug: Some(p), .. },
                ..
            } if p.als_str() == "Beispielkran"
        )
    });
    assert!(nahe, "{:?}", g.schritte);

    let v = b
        .verlauf(&VerlaufAnfrage {
            frage: kran(&["eta_sig", "m_ges"]),
            ueber: GroesseName::neu("Q"),
            spanne: Some(Spanne::Faktoren {
                unten: "0.5".into(),
                oben: "2".into(),
            }),
        })
        .unwrap();
    assert!(v.punkte.len() > 10);
}

#[test]
fn staerke_mit_vorzeichen_ist_ladefehler() {
    let liste = bestand().modellliste();
    let eintrag = liste
        .eintraege()
        .iter()
        .find(|e| e.name.als_str() == "vorzeichen")
        .unwrap();
    let ModellZustand::Fehlerhaft(LadeFehler::StaerkeMitVorzeichen { block, groesse, .. }) =
        &eintrag.zustand
    else {
        panic!("{:?}", eintrag.zustand);
    };
    assert_eq!((block.als_str(), groesse.als_str()), ("S", "x"));
}

#[test]
fn abgleich_mit_staerke_noch_nicht() {
    let f = bestand()
        .gleiche_ab(&AbgleichAnfrage {
            modell: ModellName::neu("kran_abgleich"),
            reihe: Some(ReiheName::neu("D")),
            rollen: vec![
                (GroesseName::neu("Q"), SpaltenRolle::Eingestellt),
                (GroesseName::neu("m_K"), SpaltenRolle::Gemessen),
            ],
            fest: vec![],
            frei: vec![(GroesseName::neu("L"), "22".to_owned())],
        })
        .unwrap_err();
    let FrageFehler::WissensformImAbgleich { bloecke } = &f else {
        panic!("{f:?}");
    };
    assert!(bloecke.eintraege().contains(&modellblock("Katzmasse")));
}
