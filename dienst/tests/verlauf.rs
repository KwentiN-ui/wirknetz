//! Vertrag für den Verlauf: die Abnahmefälle 1 und 2 aus M7 über die Protokoll-Typen,
//! dazu die Fehler nach Ursache.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    Abstand, AmRand, BlockName, Blockkennung, Eintrag, Frage, FrageFehler, GroesseName, Kreuzung,
    ModellName, PunktName, Rand, Rolle, Spanne, Tragweitengrenze, VERLAUF_PUNKTE, VerlaufAnfrage,
    VerlaufAntwort, VerlaufEnde,
};

const NACHWEISE: &str = include_str!("../../modelle/messgeraet_nachweise.wn");
/// Bekannte Größen der Frage A mit den Werten des Punkts Bezug.
const BEKANNT_A: [(&str, &str); 9] = [
    ("S", "50e3"),
    ("L", "0.2"),
    ("c", "0.01"),
    ("b", "0.076"),
    ("h", "0.0133"),
    ("E", "210e9"),
    ("rho", "7850"),
    ("sig_zul", "250e6"),
    ("b_min", "0.030"),
];

fn bestand() -> Bestand {
    Bestand::aus_quellen([(ModellName::neu("nachweise"), Quelle::Text(NACHWEISE.into()))])
}

/// Frage A am Punkt Bezug mit Nachweis Spannungsnachweis.
fn frage_a() -> Frage {
    let mut groessen: Vec<Eintrag> = BEKANNT_A
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).to_owned()),
        })
        .collect();
    groessen.push(Eintrag {
        groesse: GroesseName::neu("eps"),
        rolle: Rolle::Gesucht,
    });
    Frage {
        modell: ModellName::neu("nachweise"),
        groessen,
        nachweise: vec![BlockName::neu("Spannungsnachweis")],
        start: Some(PunktName::neu("Bezug")),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn anfrage(ueber: &str, faktoren: Option<(&str, &str)>) -> VerlaufAnfrage {
    VerlaufAnfrage {
        frage: frage_a(),
        ueber: GroesseName::neu(ueber),
        spanne: faktoren.map(|(u, o)| Spanne::Faktoren {
            unten: u.to_owned(),
            oben: o.to_owned(),
        }),
    }
}

fn verlauf(ueber: &str, faktoren: Option<(&str, &str)>) -> VerlaufAntwort {
    bestand().verlauf(&anfrage(ueber, faktoren)).unwrap()
}

/// Faktor eines Punkts im Verlauf über eine positive Größe.
fn f(p: &protokoll::Verlaufspunkt) -> f64 {
    p.stelle.faktor().unwrap()
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist} statt {soll} (±{toleranz})"
    );
}

fn eps_bei(v: &VerlaufAntwort, faktor: f64) -> f64 {
    let p = v
        .punkte
        .iter()
        .find(|p| (f(p) / faktor - 1.0).abs() < 1e-9)
        .unwrap_or_else(|| panic!("kein Punkt bei {faktor}"));
    *p.werte.first().unwrap()
}

fn relativ(ist: f64, soll: f64, was: &str) {
    nahe(ist / soll, 1.0, 1e-3, was);
}

fn bei(g: Tragweitengrenze) -> f64 {
    match g {
        Tragweitengrenze::Bei(s) => s.faktor().unwrap(),
        Tragweitengrenze::BisRandDesVerlaufs => panic!("Grenze erwartet"),
    }
}

fn uebergang_oben(v: &VerlaufAntwort) -> f64 {
    let u = v.uebergaenge.first().unwrap();
    match u.oben {
        Kreuzung::Bei(s) => s.faktor().unwrap(),
        Kreuzung::Zwischen { .. } | Kreuzung::KeinUebergangImVerlauf => {
            panic!("Übergang oben erwartet")
        }
    }
}

/// Gemeinsame Form jeder Antwort: Punkte aufsteigend, Ort bei Faktor 1, Spalten passend.
fn pruefe_form(v: &VerlaufAntwort) {
    assert!(v.punkte.len() <= VERLAUF_PUNKTE as usize);
    assert!(v.punkte.windows(2).all(|w| match w {
        [a, b] => f(a) < f(b),
        _ => false,
    }));
    nahe(f(v.punkte.get(v.ort).unwrap()), 1.0, 1e-12, "Ort");
    assert_eq!(v.gesucht, vec![GroesseName::neu("eps")]);
    assert_eq!(
        v.nachweise,
        vec![Blockkennung::Modell(BlockName::neu("Spannungsnachweis"))]
    );
    assert_eq!(
        v.uebergaenge.first().unwrap().block.name().als_str(),
        "Spannungsnachweis"
    );
    for p in &v.punkte {
        assert_eq!(p.werte.len(), 1);
        assert_eq!(p.einfluesse.len(), 1);
        assert_eq!(p.nachweise.len(), 1);
    }
    let namen: Vec<&str> = v
        .verzeichnis
        .groessen
        .iter()
        .map(|g| g.name.als_str())
        .collect();
    assert!(namen.contains(&"eps") && namen.contains(&v.ueber.als_str()));
}

/// Fall 1: eps über S, 0.1 bis 10 (Vorgabe).
#[test]
fn fall_1_eps_ueber_s() {
    let v = verlauf("S", None);
    pruefe_form(&v);
    assert_eq!(v.punkte.len(), VERLAUF_PUNKTE as usize);
    assert_eq!(v.ende_unten, VerlaufEnde::Vollstaendig);
    assert_eq!(v.ende_oben, VerlaufEnde::Vollstaendig);
    relativ(eps_bei(&v, 0.1), 1.0518e-4, "eps bei 0.1");
    relativ(eps_bei(&v, 10.0), 6.9237e-3, "eps bei 10");
    let enger = verlauf("S", Some(("0.5", "2")));
    relativ(eps_bei(&enger, 0.5), 5.1516e-4, "eps bei 0.5");
    relativ(eps_bei(&enger, 2.0), 1.9136e-3, "eps bei 2");

    let t = v.tragweiten.first().unwrap();
    assert_eq!(t.gesucht.als_str(), "eps");
    nahe(bei(t.unten), 0.160, 0.01, "Tragweite unten");
    nahe(bei(t.oben), 3.29, 0.01, "Tragweite oben");
    nahe(uebergang_oben(&v), 1.1967, 0.001, "Übergang");
    let u = v.uebergaenge.first().unwrap();
    assert_eq!(u.unten, Kreuzung::KeinUebergangImVerlauf);
    let Some(Abstand::Faktor(erste)) = u.erste_ordnung else {
        panic!("erste Ordnung erwartet");
    };
    nahe(erste, 1.196, 0.001, "erste Ordnung");
}

/// Fall 2: eps über h, 0.5 bis 2.
#[test]
fn fall_2_eps_ueber_h() {
    let v = verlauf("h", Some(("0.5", "2")));
    pruefe_form(&v);
    relativ(eps_bei(&v, 0.5), 2.9754e-3, "eps bei 0.5");
    relativ(eps_bei(&v, 2.0), 2.6262e-4, "eps bei 2");
    let t = v.tragweiten.first().unwrap();
    nahe(bei(t.unten), 0.673, 0.01, "Tragweite unten");
    nahe(bei(t.oben), 1.844, 0.01, "Tragweite oben");
    // Dünnerer Rücken: eps steigt, der Nachweis kippt unterhalb des Orts.
    let u = v.uebergaenge.first().unwrap();
    assert_eq!(u.oben, Kreuzung::KeinUebergangImVerlauf);
    let Kreuzung::Bei(f) = u.unten else {
        panic!("Übergang unten erwartet");
    };
    nahe(f.faktor().unwrap(), 0.9113, 0.001, "Übergang");
}

/// Fehler nach Ursache: Größe ohne Rolle, Größe ohne Einfluss, Faktoren.
#[test]
fn fehler_nach_ursache() {
    let b = bestand();
    match b.verlauf(&anfrage("eps", None)) {
        Err(FrageFehler::Struktur { betroffen, .. }) => {
            assert_eq!(betroffen.groessen.eintraege(), [GroesseName::neu("eps")]);
        }
        anders => panic!("Strukturfehler erwartet: {anders:?}"),
    }
    match b.verlauf(&anfrage("rho", None)) {
        Err(FrageFehler::Struktur { betroffen, .. }) => {
            assert_eq!(betroffen.groessen.eintraege(), [GroesseName::neu("rho")]);
        }
        anders => panic!("Strukturfehler erwartet: {anders:?}"),
    }
    assert!(matches!(
        b.verlauf(&anfrage("S", Some(("2", "10")))),
        Err(FrageFehler::EingabeUnlesbar { .. })
    ));
    assert!(matches!(
        b.verlauf(&anfrage("S", Some(("x", "10")))),
        Err(FrageFehler::EingabeUnlesbar { .. })
    ));
}

/// Früh endender Verlauf: der zweite Lauf legt alle Punkte in den gelösten Bereich, die
/// Enden bleiben die des ersten Laufs.
#[test]
fn frueh_endend_mit_zweitem_lauf() {
    let b = Bestand::aus_quellen([(
        ModellName::neu("falte"),
        Quelle::Text(include_str!("../../pruefung/modelle/falte.wn").into()),
    )]);
    let eintrag = |n: &str, rolle| Eintrag {
        groesse: GroesseName::neu(n),
        rolle,
    };
    let frage = Frage {
        modell: ModellName::neu("falte"),
        groessen: vec![
            eintrag("a", Rolle::Bekannt("2".into())),
            eintrag("lim", Rolle::Bekannt("2".into())),
            eintrag("y", Rolle::Gesucht),
        ],
        nachweise: vec![BlockName::neu("N")],
        start: Some(PunktName::neu("Start")),
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let v = b
        .verlauf(&VerlaufAnfrage {
            frage,
            ueber: GroesseName::neu("a"),
            spanne: None,
        })
        .unwrap();
    // Nach unten läuft y an den unteren Rand seines Bereichs.
    let am_rand = match &v.ende_unten {
        VerlaufEnde::AstEndet { am_rand, .. } | VerlaufEnde::NichtLoesbar { am_rand, .. } => {
            am_rand
        }
        anders => panic!("früher Abbruch unten erwartet: {anders:?}"),
    };
    assert_eq!(
        am_rand,
        &[AmRand {
            groesse: GroesseName::neu("y"),
            rand: Rand::Unten,
        }]
    );
    assert!(
        matches!(v.ende_oben, VerlaufEnde::AstEndet { .. }),
        "{:?}",
        v.ende_oben
    );
    let (erster, letzter) = (v.punkte.first().unwrap(), v.punkte.last().unwrap());
    assert!(
        f(erster) > 0.5 && f(letzter) < 2.6,
        "{} bis {}",
        f(erster),
        f(letzter)
    );
    assert!(v.punkte.len() > 150, "nur {} Punkte", v.punkte.len());
}

/// Verlauf über einer Größe in einem Modell mit gesuchtem Verlauf `w(x)`: `w` hat keine
/// einzelne Zahl je Punkt und bleibt weg (statt „innerer Fehler“); die Punkte laufen warm
/// vom Gitter des Nachbarn weiter, statt nach dem Ort abzubrechen.
#[test]
fn verlauf_ueber_groesse_mit_gesuchtem_feld() {
    const BALKEN: &str = include_str!("../../pruefung/modelle/balken_unsicher.wn");
    let bestand = Bestand::aus_quellen([(ModellName::neu("balken"), Quelle::Text(BALKEN.into()))]);
    let bekannt = [
        ("q", "10[kN/m]"),
        ("F", "20[kN]"),
        ("a", "1.2[m]"),
        ("L", "2[m]"),
        ("E", "210[GPa]"),
        ("b", "50[mm]"),
        ("h", "100[mm]"),
    ];
    let mut groessen: Vec<Eintrag> = bekannt
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).to_owned()),
        })
        .collect();
    for g in ["f", "w"] {
        groessen.push(Eintrag {
            groesse: GroesseName::neu(g),
            rolle: Rolle::Gesucht,
        });
    }
    let frage = Frage {
        modell: ModellName::neu("balken"),
        groessen,
        nachweise: Vec::new(),
        start: None,
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let v = bestand
        .verlauf(&VerlaufAnfrage {
            frage,
            ueber: GroesseName::neu("b"),
            spanne: None,
        })
        .unwrap();
    assert_eq!(v.gesucht, vec![GroesseName::neu("f")]);
    assert!(v.punkte.iter().all(|p| p.werte.len() == 1));
    assert!(v.punkte.len() > 150, "nur {} Punkte", v.punkte.len());
}

/// Wie oben mit einem Verlauf über der Zeit (Anfangswertaufgabe, Feder-Masse-Schwinger):
/// Verlauf über c mit gesuchtem `x(t)` gab vor dem Fix „innerer Fehler beim Rechnen“.
#[test]
fn verlauf_ueber_groesse_mit_gesuchtem_zeitverlauf() {
    const SCHWINGER: &str = "domain t [s] 0..t_max \"zeit\"
quantity x(t) [m] \"Position\"
quantity t_max [s] 0.. \"Simulationszeit\"
quantity c [N/m] 0.. \"Federsteifigkeit\"
quantity x0 [m] 0.. = x(0) \"Startposition\"
quantity ddx(t) [m/s^2] = der(x, 2) \"Beschleunigung\"
quantity dx0 [m/s] = der(x) (0) \"Startgeschwindigkeit\"
quantity m [kg] 0.. \"Masse\"
quantity f0 [1/s] 0.. = sqrt(c/m)/(2*pi) \"Eigenfrequenz\"
block Kraefte: c*x = -m*ddx
";
    let bestand =
        Bestand::aus_quellen([(ModellName::neu("schwinger"), Quelle::Text(SCHWINGER.into()))]);
    let bekannt = [
        ("t_max", "10[s]"),
        ("c", "1[N/m]"),
        ("x0", "1[m]"),
        ("dx0", "0[m/s]"),
        ("m", "1[kg]"),
    ];
    let mut groessen: Vec<Eintrag> = bekannt
        .iter()
        .map(|(n, w)| Eintrag {
            groesse: GroesseName::neu(*n),
            rolle: Rolle::Bekannt((*w).to_owned()),
        })
        .collect();
    for g in ["f0", "x"] {
        groessen.push(Eintrag {
            groesse: GroesseName::neu(g),
            rolle: Rolle::Gesucht,
        });
    }
    let frage = Frage {
        modell: ModellName::neu("schwinger"),
        groessen,
        nachweise: Vec::new(),
        start: None,
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    };
    let v = bestand
        .verlauf(&VerlaufAnfrage {
            frage,
            ueber: GroesseName::neu("c"),
            spanne: None,
        })
        .unwrap();
    assert_eq!(v.gesucht, vec![GroesseName::neu("f0")]);
    assert!(v.punkte.len() > 150, "nur {} Punkte", v.punkte.len());
}

/// Der Verlauf schrittweise: Er meldet sich mehrmals, jeder Stand ist geordnet und
/// wächst, der Ort bleibt, das Ergebnis liegt auf dem gleichmäßig gerechneten Verlauf, und
/// ein Abbruch liefert den letzten gemeldeten Stand.
#[test]
fn schrittweise_waechst_und_trifft_den_verlauf() {
    let bestand = bestand();
    let a = anfrage("S", None);
    let mut zahlen = Vec::new();
    let v = bestand
        .verlauf_schrittweise(&a, &mut |zwischen| {
            // Zwischenstände tragen noch keine Übergänge, sonst gilt die Form.
            assert!(zwischen.uebergaenge.is_empty() || zwischen.punkte.len() == 201);
            assert!(zwischen.punkte.windows(2).all(|w| f(&w[0]) < f(&w[1])));
            nahe(f(&zwischen.punkte[zwischen.ort]), 1.0, 1e-12, "Ort");
            zahlen.push(zwischen.punkte.len());
            true
        })
        .unwrap();
    pruefe_form(&v);
    assert!(zahlen.len() >= 2, "Zwischenstände: {zahlen:?}");
    assert!(zahlen.windows(2).all(|w| w[0] <= w[1]), "{zahlen:?}");
    assert!(zahlen[0] < v.punkte.len());
    assert_eq!(v.ende_unten, VerlaufEnde::Vollstaendig);
    assert_eq!(v.ende_oben, VerlaufEnde::Vollstaendig);
    // Gleiche Kurve wie die gleichmäßige: dort, wo beide einen Punkt haben.
    let gleichmaessig = verlauf("S", None);
    for p in &v.punkte {
        let q = gleichmaessig
            .punkte
            .iter()
            .find(|q| (f(q) / f(p) - 1.0).abs() < 1e-6);
        if let Some(q) = q {
            relativ(p.werte[0], q.werte[0], "eps auf gleichem Punkt");
        }
    }
    // Abbruch nach dem ersten Stand.
    let grob = bestand.verlauf_schrittweise(&a, &mut |_| false).unwrap();
    assert_eq!(grob.punkte.len(), zahlen[0]);
}

/// Ein gesetztes Abbruchflag beendet die Rechnung an der nächsten Prüfstelle: Sie gibt
/// `Abgebrochen` zurück, statt alle Punkte zu rechnen.
#[test]
fn abbruchflag_beendet_den_verlauf() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    let bestand = bestand();
    let a = anfrage("S", None);
    // Schon vor dem Start gesetzt.
    let flag = Arc::new(AtomicBool::new(true));
    assert!(
        dienst::mit_abbruch(&flag, || bestand.verlauf_schrittweise(&a, &mut |_| true)).is_err()
    );
    // Nach dem groben Stand gesetzt: kein weiterer Stand mehr.
    let flag = Arc::new(AtomicBool::new(false));
    let mut staende = 0;
    let r = dienst::mit_abbruch(&flag, || {
        bestand.verlauf_schrittweise(&a, &mut |_| {
            staende += 1;
            flag.store(true, Ordering::Relaxed);
            true
        })
    });
    assert!(r.is_err());
    assert_eq!(staende, 1);
    // Ohne Flag rechnet es wie sonst.
    let flag = Arc::new(AtomicBool::new(false));
    assert!(
        dienst::mit_abbruch(&flag, || bestand.verlauf_schrittweise(&a, &mut |_| true))
            .unwrap()
            .is_ok()
    );
}
