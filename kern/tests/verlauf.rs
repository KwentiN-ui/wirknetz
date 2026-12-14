//! Abnahme M7 Teil A: Verlauf am Messgerät mit Nachweisen, Frage A am Punkt Bezug mit
//! Nachweis Spannungsnachweis.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::fmt::Write as _;
use std::time::Instant;

use wirknetz_kern::{
    AbstandErsterOrdnung, AmRand, Antwort, Belegung, Ende, Frage, GepruefteFrage, GroesseId,
    Kreuzung, Modell, Nachweiswert, Ort, Stelle, Struktur, Tragweitengrenze, Verlauf,
    VerlaufFehler, Verlaufsfrage, lies_modell, verlauf,
};

const MODELL: &str = include_str!("../../modelle/messgeraet_nachweise.wn");
const BEKANNT_A: [&str; 9] = ["S", "L", "c", "b", "h", "E", "rho", "sig_zul", "b_min"];

fn id(modell: &Modell, name: &str) -> GroesseId {
    modell.groesse_id(name).unwrap()
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist:.6} statt {soll:.6}"
    );
}

fn relativ(ist: f64, soll: f64, toleranz: f64, was: &str) {
    nahe(ist / soll, 1.0, toleranz, was);
}

fn frage_a<'m>(struktur: &Struktur<'m>) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    let frage = Frage::aus_namen(modell, &BEKANNT_A, &["eps"])
        .unwrap()
        .mit_nachweisen_aus_namen(modell, &["Spannungsnachweis"])
        .unwrap();
    struktur.pruefe(&frage).unwrap()
}

/// Startwerte wie in der Abnahme M3.
fn startwerte(modell: &Modell) -> Belegung {
    let mut belegung = Belegung::aus_punkt(modell.punkt("Bezug").unwrap());
    for (name, wert) in [
        ("W", 2e-6),
        ("I", 1.5e-8),
        ("alpha", 0.1),
        ("d", 0.009),
        ("P", 9e3),
        ("w", 5e-4),
        ("eps", 1e-3),
        ("k", 2e7),
    ] {
        belegung.setze(id(modell, name), wert);
    }
    belegung
}

/// eps am Punkt mit diesem Faktor.
fn eps_bei(verlauf: &Verlauf, eps: GroesseId, faktor: f64) -> f64 {
    let p = verlauf
        .punkte()
        .iter()
        .find(|p| (p.stelle().faktor().unwrap() / faktor - 1.0).abs() < 1e-9)
        .unwrap_or_else(|| panic!("kein Punkt bei {faktor}"));
    p.wert(eps).unwrap().wert()
}

fn bei(grenze: Tragweitengrenze) -> f64 {
    match grenze {
        Tragweitengrenze::Bei(f) => f.faktor().unwrap(),
        Tragweitengrenze::BisRandDesVerlaufs => panic!("Grenze erwartet"),
    }
}

/// Fall 1: eps über S, 0.1 bis 10.
#[test]
fn verlauf_ueber_s() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage_a(&struktur);
    let eps = id(&modell, "eps");
    let s = id(&modell, "S");
    let v = verlauf(&frage, &startwerte(&modell), &Verlaufsfrage::neu(s)).unwrap();
    assert_eq!(v.punkte().len(), 41);
    assert_eq!(v.ort_index(), 20);
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig);
    relativ(eps_bei(&v, eps, 0.1), 1.0518e-4, 1e-3, "eps bei 0.1");
    relativ(eps_bei(&v, eps, 10.0), 6.9237e-3, 1e-3, "eps bei 10");
    // 0.5 und 2 mit eigenem Verlauf, der sie trifft: 0.5 bis 2 mit drei Punkten.
    let v2 = verlauf(
        &frage,
        &startwerte(&modell),
        &Verlaufsfrage::neu(s).mit_faktoren(0.5, 2.0).mit_punkten(3),
    )
    .unwrap();
    relativ(eps_bei(&v2, eps, 0.5), 5.1516e-4, 1e-3, "eps bei 0.5");
    relativ(eps_bei(&v2, eps, 2.0), 1.9136e-3, 1e-3, "eps bei 2");

    let t = v.tragweite(eps).unwrap();
    nahe(bei(t.unten()), 0.160, 0.01, "Tragweite unten");
    nahe(bei(t.oben()), 3.29, 0.01, "Tragweite oben");
    let u = v.uebergaenge()[0];
    assert_eq!(u.unten(), Kreuzung::KeinUebergangImVerlauf);
    let Kreuzung::Bei(Stelle::Faktor(f)) = u.oben() else {
        panic!("Übergang oben erwartet");
    };
    nahe(f, 1.1967, 0.001, "Übergang");
    let Some(AbstandErsterOrdnung::Faktor(erste)) = u.erste_ordnung() else {
        panic!("erste Ordnung erwartet");
    };
    nahe(erste, 1.196, 0.001, "erste Ordnung");
    println!(
        "eps über S: Tragweite {:.4} bis {:.4}, Übergang {f:.5}, erste Ordnung {erste:.5}",
        bei(t.unten()),
        bei(t.oben())
    );
}

/// Fall 2 und 3: eps über h, 0.5 bis 2; Exponenten gegen Antwort und Differenzenquotient.
#[test]
fn verlauf_ueber_h() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage_a(&struktur);
    let eps = id(&modell, "eps");
    let h = id(&modell, "h");
    let start = startwerte(&modell);
    let v = verlauf(
        &frage,
        &start,
        &Verlaufsfrage::neu(h).mit_faktoren(0.5, 2.0),
    )
    .unwrap();
    relativ(eps_bei(&v, eps, 0.5), 2.9754e-3, 1e-3, "eps bei 0.5");
    relativ(eps_bei(&v, eps, 2.0), 2.6262e-4, 1e-3, "eps bei 2");
    let t = v.tragweite(eps).unwrap();
    nahe(bei(t.unten()), 0.673, 0.01, "Tragweite unten");
    nahe(bei(t.oben()), 1.844, 0.01, "Tragweite oben");
    let u = v.uebergaenge()[0];
    let Kreuzung::Bei(Stelle::Faktor(f)) = u.unten() else {
        panic!("Übergang unten erwartet");
    };
    nahe(f, 0.9113, 0.001, "Übergang");
    assert_eq!(u.oben(), Kreuzung::KeinUebergangImVerlauf);
    println!(
        "eps über h: Tragweite {:.4} bis {:.4}, Übergang {f:.5}",
        bei(t.unten()),
        bei(t.oben())
    );

    // Fall 3: am Ort wie die Antwort, sonst wie der Differenzenquotient.
    let loesung = Ort::neu(&frage, &start).unwrap().loese().unwrap();
    let antwort = Antwort::aus(&loesung).unwrap();
    let soll = antwort
        .ergebnis(eps)
        .unwrap()
        .wirkung(h)
        .unwrap()
        .einfluss()
        .wert();
    let ort = v.ort().unwrap();
    nahe(
        ort.wert(eps).unwrap().einfluss().wert(),
        soll,
        1e-12,
        "Exponent am Ort",
    );
    let geloest = loesung.belegung();
    let h0 = start.wert(h).unwrap();
    let ln_eps = |x: f64| {
        let mut b = geloest.clone();
        b.setze(h, x);
        Ort::neu(&frage, &b)
            .unwrap()
            .loese()
            .unwrap()
            .wert(eps)
            .unwrap()
            .ln()
    };
    let d = 1e-5_f64;
    for p in v.punkte().iter().step_by(5) {
        let x = h0 * p.stelle().faktor().unwrap();
        let quotient = (ln_eps(x * d.exp()) - ln_eps(x * (-d).exp())) / (2.0 * d);
        nahe(
            p.wert(eps).unwrap().einfluss().wert(),
            quotient,
            1e-5,
            &format!("Exponent bei {}", p.stelle().faktor().unwrap()),
        );
    }
}

/// Fall 4: Verlauf über c nach oben.
#[test]
fn verlauf_ueber_c() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage_a(&struktur);
    let c = id(&modell, "c");
    let v = verlauf(&frage, &startwerte(&modell), &Verlaufsfrage::neu(c)).unwrap();
    let letzter = v.punkte().last().unwrap();
    println!(
        "eps über c: Ende oben {:?}, letzter Punkt Faktor {:.4}, eps {:.4e}",
        v.ende_oben(),
        letzter.stelle().faktor().unwrap(),
        letzter.wert(id(&modell, "eps")).unwrap().wert()
    );
    match v.ende_oben() {
        Ende::Vollstaendig => nahe(
            letzter.stelle().faktor().unwrap(),
            10.0,
            1e-9,
            "letzter Faktor",
        ),
        Ende::NichtLoesbar { fehler, .. } => {
            assert!(fehler.to_string().contains('d'), "{fehler}");
        }
        Ende::BereichVonX => panic!("c hat keinen Bereich"),
        Ende::AstEndet { stelle, .. } => panic!("Ast endet bei {stelle:?}"),
    }
}

/// Fall 5: Fehler.
#[test]
fn fehlerfaelle() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage_a(&struktur);
    let start = startwerte(&modell);
    let v = |auftrag: Verlaufsfrage| verlauf(&frage, &start, &auftrag).unwrap_err();
    assert_eq!(
        v(Verlaufsfrage::neu(id(&modell, "eps"))),
        VerlaufFehler::NichtBekannt { name: "eps".into() }
    );
    // rho ist bekannt, wirkt aber nicht auf eps.
    assert_eq!(
        v(Verlaufsfrage::neu(id(&modell, "rho"))),
        VerlaufFehler::KeinEinfluss { name: "rho".into() }
    );
    let s = id(&modell, "S");
    assert_eq!(
        v(Verlaufsfrage::neu(s).mit_faktoren(10.0, 0.1)),
        VerlaufFehler::FaktorenUngueltig {
            unten: 10.0,
            oben: 0.1
        }
    );
    assert_eq!(
        v(Verlaufsfrage::neu(s).mit_punkten(0)),
        VerlaufFehler::Punktzahl { punkte: 0 }
    );
    assert_eq!(
        v(Verlaufsfrage::neu(s).mit_punkten(202)),
        VerlaufFehler::Punktzahl { punkte: 202 }
    );
}

/// Bereich von x beschneidet die Faktoren.
#[test]
fn bereich_von_x_beschneidet() {
    let modell = lies_modell(
        "quantity a [1] 0.5..2\nquantity y [1] 0..\nblock A: y = a^2\nblock G: y <= 3\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = Frage::aus_namen(&modell, &["a"], &["y"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &["G"])
        .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(id(&modell, "a"), 1.0);
    let v = verlauf(&frage, &b, &Verlaufsfrage::neu(id(&modell, "a"))).unwrap();
    assert_eq!(v.ende_unten(), &Ende::BereichVonX);
    assert_eq!(v.ende_oben(), &Ende::BereichVonX);
    nahe(v.punkte()[0].x(), 0.5, 1e-12, "unten");
    nahe(v.punkte().last().unwrap().x(), 2.0, 1e-12, "oben");
    // Potenzgesetz exakt: Kurzform trägt überall.
    let t = v.tragweite(id(&modell, "y")).unwrap();
    assert_eq!(t.unten(), Tragweitengrenze::BisRandDesVerlaufs);
    assert_eq!(t.oben(), Tragweitengrenze::BisRandDesVerlaufs);
    // y = a^2 = 3 bei a = sqrt(3).
    let Kreuzung::Bei(Stelle::Faktor(f)) = v.uebergaenge()[0].oben() else {
        panic!("Übergang erwartet");
    };
    nahe(f, 3_f64.sqrt(), 1e-6, "Übergang");
}

/// Fall 6: Kette mit 100 000 Blöcken, Verlauf mit 41 Punkten am Ende.
#[test]
fn verlauf_in_langer_kette() {
    let glieder = 99_999_usize;
    let mut text = String::from("quantity x0 [1] 0..\n");
    for i in 1..=glieder {
        let p = i - 1;
        writeln!(
            text,
            "quantity x{i} [1] 0..\nblock G{i}: x{i} = 1.001*x{p}^1.1"
        )
        .unwrap();
    }
    let modell = lies_modell(&text).unwrap();
    let struktur = Struktur::neu(&modell);
    let bekannt = format!("x{}", glieder - 9);
    let letzte = format!("x{glieder}");
    let frage = struktur
        .pruefe(&Frage::aus_namen(&modell, &[&bekannt], &[&letzte]).unwrap())
        .unwrap();
    let mut b = Belegung::neu();
    for g in frage.groessen_im_ausschnitt() {
        b.setze(g, 1.0);
    }
    let t = Instant::now();
    let v = verlauf(&frage, &b, &Verlaufsfrage::neu(id(&modell, &bekannt))).unwrap();
    let zeit = t.elapsed();
    println!(
        "Kette mit {} Blöcken, Ausschnitt {} Blöcke: Verlauf mit {} Punkten in {zeit:.2?}",
        glieder,
        frage.anzahl_bloecke(),
        v.punkte().len()
    );
    assert_eq!(v.punkte().len(), 41);
    // x_n = c * x_(n-9)^(1.1^9): Exponent überall 1.1^9.
    let e = v.ort().unwrap().werte()[0].einfluss().wert();
    nahe(e, 1.1_f64.powi(9), 1e-9, "Exponent");
}

/// Modell mit Falte: y^3 - 6y^2 + 9y + 1 = a hat zwei Äste, der untere endet bei a = 5
/// (y = 1), der obere bei a = 1 (y = 3).
fn falte(mit_bereich: bool) -> Modell {
    let bereich = if mit_bereich { " 0.01..10" } else { " 0.." };
    lies_modell(&format!(
        "quantity a [1] 0..\nquantity y [1]{bereich}\nquantity lim [1] 0..\n\
         block F: y^3 - 6*y^2 + 9*y + 1 = a\nblock N: y <= lim\n"
    ))
    .unwrap()
}

/// Verlauf über a am Modell mit Falte; prüft, dass kein Punkt springt und N nicht kreuzt.
fn pruefe_falte(
    mit_bereich: bool,
    a0: f64,
    y0: f64,
    unten: f64,
    oben: f64,
    punkte: u32,
) -> Verlauf {
    let modell = falte(mit_bereich);
    let struktur = Struktur::neu(&modell);
    let frage = Frage::aus_namen(&modell, &["a", "lim"], &["y"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &["N"])
        .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(id(&modell, "a"), a0);
    b.setze(id(&modell, "lim"), 2.0);
    b.setze(id(&modell, "y"), y0);
    let auftrag = Verlaufsfrage::neu(id(&modell, "a"))
        .mit_faktoren(unten, oben)
        .mit_punkten(punkte);
    let v = verlauf(&frage, &b, &auftrag).unwrap();
    let y = id(&modell, "y");
    let werte: Vec<f64> = v
        .punkte()
        .iter()
        .map(|p| p.wert(y).unwrap().wert())
        .collect();
    // Alle Punkte auf dem Ast des Orts: unter 1 oder über 3.
    let unterer = y0 < 2.0;
    assert!(
        werte.iter().all(|&w| if unterer {
            w <= 1.0 + 1e-6
        } else {
            w >= 3.0 - 1e-6
        }),
        "Sprung: {werte:?}"
    );
    let u = *v.uebergaenge().first().unwrap();
    assert_eq!(u.unten(), Kreuzung::KeinUebergangImVerlauf);
    assert_eq!(u.oben(), Kreuzung::KeinUebergangImVerlauf);
    v
}

/// Kein stiller Astwechsel an einer Falte, mit und ohne Bereich an y, in beide Richtungen.
#[test]
fn kein_astwechsel_an_der_falte() {
    for mit_bereich in [true, false] {
        for punkte in [15, 201] {
            // Aufwärts vom unteren Ast: endet vor a = 5, also vor Faktor 2.5.
            let v = pruefe_falte(mit_bereich, 2.0, 0.1, 1.0, 4.0, punkte);
            let ende = v.ende_oben();
            println!("Falte aufwärts, Bereich {mit_bereich}, {punkte} Punkte: {ende:?}");
            match ende {
                Ende::AstEndet {
                    stelle, erreicht, ..
                }
                | Ende::NichtLoesbar {
                    stelle, erreicht, ..
                } => {
                    assert!(
                        stelle.faktor().unwrap() >= 2.5 - 1e-9,
                        "Ende bei {stelle:?}"
                    );
                    pruefe_erreicht(&v, *erreicht, 2.5, true);
                }
                Ende::Vollstaendig | Ende::BereichVonX => panic!("Ende erwartet: {ende:?}"),
            }
            if mit_bereich {
                assert!(matches!(ende, Ende::AstEndet { .. }), "{ende:?}");
            }
            assert!(v.punkte().last().unwrap().stelle().faktor().unwrap() < 2.5);
            // Abwärts vom oberen Ast: endet vor a = 1, also vor Faktor 1/8.
            let v = pruefe_falte(mit_bereich, 8.0, 4.5, 0.1, 1.0, punkte);
            let ende = v.ende_unten();
            println!("Falte abwärts, Bereich {mit_bereich}, {punkte} Punkte: {ende:?}");
            assert!(
                matches!(ende, Ende::AstEndet { .. } | Ende::NichtLoesbar { .. }),
                "{ende:?}"
            );
            assert!(v.punkte()[0].stelle().faktor().unwrap() > 0.125);
            let (Ende::AstEndet { erreicht, .. } | Ende::NichtLoesbar { erreicht, .. }) = ende
            else {
                panic!("{ende:?}");
            };
            pruefe_erreicht(&v, *erreicht, 0.125, false);
        }
    }
}

/// Der Ast reicht bis nahe an die Falte, und der letzte Punkt dort ist `erreicht`.
fn pruefe_erreicht(v: &Verlauf, erreicht: Stelle, falte: f64, oben: bool) {
    let erreicht = erreicht.faktor().unwrap();
    let rand = if oben {
        v.punkte().last().unwrap()
    } else {
        v.punkte().first().unwrap()
    };
    nahe(
        rand.stelle().faktor().unwrap(),
        erreicht,
        1e-12,
        "letzter Punkt",
    );
    nahe(erreicht / falte, 1.0, 0.01, "erreicht");
}

/// Nicht monotone Auslastung: genannt wird die erste Kreuzung vom Ort aus.
#[test]
fn erste_kreuzung_vom_ort_aus() {
    let modell = lies_modell(
        "quantity a [1] 0..\nquantity y [1] 0..\nquantity lim [1] 0..\n\
         block F: y = 1.2 + sin(a)\nblock N: y <= lim\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = Frage::aus_namen(&modell, &["a", "lim"], &["y"])
        .unwrap()
        .mit_nachweisen_aus_namen(&modell, &["N"])
        .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(id(&modell, "a"), 0.5);
    b.setze(id(&modell, "lim"), 2.0);
    let auftrag = Verlaufsfrage::neu(id(&modell, "a")).mit_faktoren(0.5, 12.0);
    let v = verlauf(&frage, &b, &auftrag).unwrap();
    // eta = 1 bei sin(a) = 0.8: a = asin(0.8) = 0.9273 (hinauf) und pi - 0.9273 (zurück).
    let Kreuzung::Bei(Stelle::Faktor(f)) = v.uebergaenge()[0].oben() else {
        panic!("Kreuzung erwartet");
    };
    nahe(f * 0.5, 0.8_f64.asin(), 1e-6, "erste Kreuzung");
    // Die Punkte zeigen auch die Rückkehr unter 1.
    let zurueck = v.punkte().iter().any(|p| {
        p.stelle().faktor().unwrap() > 5.0
            && matches!(p.nachweise()[0], Nachweiswert::Auslastung(a) if a < 1.0)
    });
    assert!(zurueck);
}

/// Grobes Raster an der Falte ohne Bereich: Newton spränge ohne Anlauf direkt auf den
/// oberen Ast. Die Prüfung gegen die Vorhersage hält den Verlauf auf seinem Ast.
#[test]
fn kein_sprung_bei_grobem_raster() {
    for punkte in [2, 3] {
        let v = pruefe_falte(false, 2.0, 0.1, 1.0, 4.0, punkte);
        let ende = v.ende_oben();
        println!("Falte grob, {punkte} Punkte: {ende:?}");
        let (Ende::AstEndet { erreicht, .. } | Ende::NichtLoesbar { erreicht, .. }) = ende else {
            panic!("{ende:?}");
        };
        pruefe_erreicht(&v, *erreicht, 2.5, true);
    }
}

/// Gegenproben, die vollständig bleiben müssen: stetige Kurven bei grobem Raster.
#[test]
fn grobes_raster_auf_stetigen_kurven() {
    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage_a(&struktur);
    let auftrag = Verlaufsfrage::neu(id(&modell, "S")).mit_punkten(3);
    let v = verlauf(&frage, &startwerte(&modell), &auftrag).unwrap();
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig);
    relativ(
        eps_bei(&v, id(&modell, "eps"), 10.0),
        6.9237e-3,
        1e-3,
        "eps bei 10",
    );

    let quadrat =
        lies_modell("quantity a [1] 0..\nquantity y [1] 0..\nblock A: y = a^2\n").unwrap();
    let struktur = Struktur::neu(&quadrat);
    let frage = struktur
        .pruefe(&Frage::aus_namen(&quadrat, &["a"], &["y"]).unwrap())
        .unwrap();
    let mut b = Belegung::neu();
    b.setze(id(&quadrat, "a"), 1.0);
    let auftrag = Verlaufsfrage::neu(id(&quadrat, "a")).mit_punkten(2);
    let v = verlauf(&frage, &b, &auftrag).unwrap();
    assert_eq!(v.punkte().len(), 2);
    assert!(
        v.ende_unten() == &Ende::Vollstaendig && v.ende_oben() == &Ende::Vollstaendig,
        "{:?} {:?}",
        v.ende_unten(),
        v.ende_oben()
    );

    let sinus = lies_modell(
        "quantity a [1] 0..\nquantity y [1] 0..\nquantity lim [1] 0..\n\
         block F: y = 1.2 + sin(a)\nblock N: y <= lim\n",
    )
    .unwrap();
    let struktur = Struktur::neu(&sinus);
    let frage = Frage::aus_namen(&sinus, &["a", "lim"], &["y"])
        .unwrap()
        .mit_nachweisen_aus_namen(&sinus, &["N"])
        .unwrap();
    let frage = struktur.pruefe(&frage).unwrap();
    let mut b = Belegung::neu();
    b.setze(id(&sinus, "a"), 0.5);
    b.setze(id(&sinus, "lim"), 2.0);
    let auftrag = Verlaufsfrage::neu(id(&sinus, "a"))
        .mit_faktoren(0.5, 12.0)
        .mit_punkten(5);
    let v = verlauf(&frage, &b, &auftrag).unwrap();
    assert_eq!(v.ende_unten(), &Ende::Vollstaendig);
    assert_eq!(v.ende_oben(), &Ende::Vollstaendig);
    let y = id(&sinus, "y");
    for p in v.punkte() {
        let a = 0.5 * p.stelle().faktor().unwrap();
        nahe(p.wert(y).unwrap().wert(), 1.2 + a.sin(), 1e-9, "y");
    }
}

/// Größen am Rand ihres Bereichs, wo eine Seite endet.
fn am_rand(ende: &Ende) -> &[AmRand] {
    match ende {
        Ende::AstEndet { am_rand, .. } | Ende::NichtLoesbar { am_rand, .. } => am_rand,
        Ende::Vollstaendig | Ende::BereichVonX => panic!("Ende erwartet: {ende:?}"),
    }
}

/// Ende am Bereich: Am Faltenmodell nach unten läuft y an 0.01, nach oben endet der Ast an
/// der Falte ohne Bereich. Am Messgerät läuft w bei großem h an seinen unteren Rand.
#[test]
fn ende_am_rand_eines_bereichs() {
    let y = id(&falte(true), "y");
    for punkte in [15, 201] {
        let v = pruefe_falte(true, 2.0, 0.1, 0.1, 1.0, punkte);
        let ende = v.ende_unten();
        println!("Falte nach unten, {punkte} Punkte: {ende:?}");
        let rand = am_rand(ende);
        assert_eq!(rand.len(), 1, "{ende:?}");
        assert_eq!(rand[0].groesse(), y);
        assert_eq!(rand[0].rand(), wirknetz_kern::Rand::Unten);
        for mit_bereich in [true, false] {
            let v = pruefe_falte(mit_bereich, 2.0, 0.1, 1.0, 4.0, punkte);
            assert!(am_rand(v.ende_oben()).is_empty(), "{:?}", v.ende_oben());
        }
    }

    let modell = lies_modell(MODELL).unwrap();
    let struktur = Struktur::neu(&modell);
    let frage = frage_a(&struktur);
    let v = verlauf(
        &frage,
        &startwerte(&modell),
        &Verlaufsfrage::neu(id(&modell, "h")),
    )
    .unwrap();
    let ende = v.ende_oben();
    println!("eps über h nach oben: {ende:?}");
    let w = id(&modell, "w");
    assert!(
        am_rand(ende)
            .iter()
            .any(|r| r.groesse() == w && r.rand() == wirknetz_kern::Rand::Unten),
        "{ende:?}"
    );
}
