//! Vertrag für den Abgleich: die Abnahmefälle 1 bis 4 aus M5 über die Protokoll-Typen,
//! dazu die Liste der Datenreihen, die Frage am Abgleich und die Fehler nach Ursache.
#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Bestand, Quelle};
use protokoll::{
    AbgleichAnfrage, AbgleichAntwort, Festlegung, FrageFehler, GroesseName, Halt, Kennung,
    ModellName, Rand, ReiheName, SpaltenRolle, Stand,
};

const FELD: &str = include_str!("../../modelle/messgeraet_feld.wn");
const FEST: [(&str, &str); 5] = [
    ("L", "0.2"),
    ("c", "0.01"),
    ("b", "0.076"),
    ("h", "0.0133"),
    ("gE", "9.81"),
];

fn bestand() -> Bestand {
    Bestand::aus_quellen([(ModellName::neu("feld"), Quelle::Text(FELD.into()))])
}

fn paare(liste: &[(&str, &str)]) -> Vec<(GroesseName, String)> {
    liste
        .iter()
        .map(|(n, w)| (GroesseName::neu(*n), (*w).to_owned()))
        .collect()
}

fn anfrage(reihe: &str, fest: &[(&str, &str)], frei: &[(&str, &str)]) -> AbgleichAnfrage {
    AbgleichAnfrage {
        modell: ModellName::neu("feld"),
        reihe: Some(ReiheName::neu(reihe)),
        rollen: vec![
            (GroesseName::neu("last"), SpaltenRolle::Eingestellt),
            (GroesseName::neu("U"), SpaltenRolle::Gemessen),
        ],
        fest: paare(fest),
        frei: paare(frei),
    }
}

fn gleiche_ab(reihe: &str) -> AbgleichAntwort {
    bestand()
        .gleiche_ab(&anfrage(reihe, &FEST, &[("kd", "1000"), ("E", "3e9")]))
        .unwrap()
}

fn nahe(ist: f64, soll: f64, toleranz: f64, was: &str) {
    assert!(
        (ist - soll).abs() <= toleranz,
        "{was}: {ist} statt {soll} (±{toleranz})"
    );
}

fn frei<'a>(a: &'a AbgleichAntwort, name: &str) -> &'a protokoll::FreiesErgebnis {
    a.freie
        .iter()
        .find(|f| f.groesse.als_str() == name)
        .unwrap()
}

fn sigma(a: &AbgleichAntwort, name: &str) -> f64 {
    match frei(a, name).halt {
        Halt::Fest { sigma_ln } | Halt::Schwach { sigma_ln } => sigma_ln,
        anders => panic!("{name}: {anders:?}"),
    }
}

/// N am Abgleich bei 95,5 kg über die Frage, die "Als Frage öffnen" stellt.
fn n_am_abgleich(a: &AbgleichAntwort) -> f64 {
    let mut frage = a.als_frage.clone();
    assert!(
        frage.groessen.iter().any(|e| e.groesse.als_str() == "last"
            && e.rolle == protokoll::Rolle::Bekannt("95.5".to_owned())),
        "last fehlt mit dem Wert der letzten Zeile"
    );
    frage.groessen.push(protokoll::Eintrag {
        groesse: GroesseName::neu("N"),
        rolle: protokoll::Rolle::Gesucht,
    });
    let antwort = bestand().frage(&frage).unwrap();
    antwort
        .ergebnisse
        .iter()
        .find(|e| e.gesucht.als_str() == "N")
        .unwrap()
        .wert
}

#[test]
fn datenreihen_mit_zeilen() {
    let reihen = bestand().datenreihen(&ModellName::neu("feld")).unwrap();
    let namen: Vec<&str> = reihen
        .eintraege()
        .iter()
        .map(|r| r.name.als_str())
        .collect();
    assert_eq!(namen, ["Feldversuch", "Feld_ab_zwei", "Feld_gewichtet"]);
    let g = &reihen.eintraege()[2];
    assert_eq!(g.spalten.len(), 2);
    assert_eq!(g.zeilen.gesamt(), 5);
    // Eigene Unschärfe der ersten Zelle, sonst die der Spalte.
    assert_eq!(g.zeilen.eintraege()[0][1].unschaerfe, Some(0.005));
    assert_eq!(g.zeilen.eintraege()[1][1].unschaerfe, Some(0.0005));
    assert_eq!(g.zeilen.eintraege()[1][0].unschaerfe, None);
}

#[test]
fn fall_1_ab_zwei() {
    let a = gleiche_ab("Feld_ab_zwei");
    nahe(frei(&a, "kd").wert, 162.0, 3.0, "kd");
    nahe(frei(&a, "E").wert / 1e9, 4.43, 0.1, "E");
    nahe(a.rms_ln, 0.0087, 0.0003, "rms");
    assert!(matches!(frei(&a, "kd").halt, Halt::Schwach { .. }));
    nahe(sigma(&a, "kd"), 0.63, 0.05, "sigma kd");
    nahe(sigma(&a, "E"), 0.65, 0.05, "sigma E");
    let modell: Vec<f64> = a.vergleiche.eintraege().iter().map(|v| v.modell).collect();
    for (ist, soll) in modell.iter().zip([0.0626, 0.0907, 0.1183, 0.1455]) {
        nahe(*ist, soll, 0.0003, "Modellwert");
    }
    assert_eq!(a.vergleiche.eintraege()[0].zeile, 1);
    // Bild über last, nach last geordnet, alle vier Punkte.
    let kurve = &a.kurven[0];
    assert_eq!(kurve.x.as_ref().unwrap().als_str(), "last");
    assert_eq!(kurve.gesamt, 4);
    assert!(kurve.punkte.windows(2).all(|p| p[0].x <= p[1].x));
    nahe(n_am_abgleich(&a), 0.045, 0.003, "N bei 95,5 kg");
}

#[test]
fn fall_2_feldversuch_am_rand() {
    let a = gleiche_ab("Feldversuch");
    assert_eq!(frei(&a, "E").halt, Halt::AmRand { rand: Rand::Oben });
    nahe(a.rms_ln, 0.042, 0.002, "rms");
    nahe(
        a.vergleiche.eintraege()[0].abweichung,
        0.084,
        0.005,
        "Abweichung Zeile 1",
    );
}

#[test]
fn fall_3_gewichtet() {
    let a = gleiche_ab("Feld_gewichtet");
    nahe(frei(&a, "kd").wert, 125.0, 3.0, "kd");
    nahe(frei(&a, "E").wert / 1e9, 3.37, 0.1, "E");
    assert!(matches!(frei(&a, "kd").halt, Halt::Fest { .. }));
    nahe(sigma(&a, "kd"), 0.21, 0.03, "sigma kd");
    nahe(sigma(&a, "E"), 0.22, 0.03, "sigma E");
    nahe(a.summe_normiert, 8.9, 0.3, "Summe");
    assert!(a.gewichtet);
    assert_eq!(a.vergleiche.eintraege()[2].stand, Stand::Ausserhalb);
    assert_eq!(a.kurven[0].punkte[0].unschaerfe, Some(0.005));
    nahe(n_am_abgleich(&a), 0.058, 0.003, "N bei 95,5 kg");
}

#[test]
fn fall_4_e_und_b_nur_gemeinsam() {
    let fest: Vec<(&str, &str)> = FEST.into_iter().filter(|(n, _)| *n != "b").collect();
    let a = bestand()
        .gleiche_ab(&anfrage(
            "Feld_ab_zwei",
            &fest,
            &[("kd", "1000"), ("E", "3e9"), ("b", "0.076")],
        ))
        .unwrap();
    let offen: Vec<_> = a
        .freiheiten
        .iter()
        .filter(|f| f.festlegung == Festlegung::Unbestimmt)
        .collect();
    assert_eq!(offen.len(), 1);
    let anteil = |name: &str| {
        offen[0]
            .anteile
            .iter()
            .find(|(g, _)| g.als_str() == name)
            .unwrap()
            .1
    };
    nahe(anteil("E").abs(), 0.707, 0.01, "Anteil E");
    nahe(anteil("b").abs(), 0.707, 0.01, "Anteil b");
    assert!(anteil("E") * anteil("b") < 0.0);
    assert!(anteil("kd").abs() < 0.01);
    assert_eq!(frei(&a, "E").halt, Halt::Unbestimmt);
    assert_eq!(frei(&a, "b").halt, Halt::Unbestimmt);
}

#[test]
fn fehler_nach_ursache() {
    let b = bestand();
    let mut unbekannt = anfrage("gibt_es_nicht", &FEST, &[("kd", "1000")]);
    assert_eq!(
        b.gleiche_ab(&unbekannt).unwrap_err(),
        FrageFehler::UnbekannteKennung(Kennung::Reihe(ReiheName::neu("gibt_es_nicht")))
    );
    unbekannt.reihe = Some(ReiheName::neu("Feld_ab_zwei"));
    unbekannt.frei = paare(&[("kd", "abc")]);
    let f = b.gleiche_ab(&unbekannt).unwrap_err();
    assert!(matches!(f, FrageFehler::EingabeUnlesbar { .. }), "{f:?}");
    assert!(f.betrifft_groesse(&GroesseName::neu("kd")));

    // Nicht positiver Start: Fehler der Eingabe, nicht der Reihe.
    for start in ["-5", "0"] {
        unbekannt.frei = paare(&[("kd", start)]);
        let f = b.gleiche_ab(&unbekannt).unwrap_err();
        assert!(matches!(f, FrageFehler::WertNichtPositiv { .. }), "{f:?}");
        assert!(f.betrifft_groesse(&GroesseName::neu("kd")));
    }

    // Spalte zugleich fest: Fehler des Abgleichs, der die Spalte nennt.
    let mut fest: Vec<(&str, &str)> = FEST.to_vec();
    fest.push(("U", "0.1"));
    let f = b
        .gleiche_ab(&anfrage("Feld_ab_zwei", &fest, &[("kd", "1000")]))
        .unwrap_err();
    assert!(matches!(f, FrageFehler::Abgleich { .. }), "{f:?}");
    assert!(f.betrifft_groesse(&GroesseName::neu("U")));

    let f = b
        .gleiche_ab(&anfrage("Feld_ab_zwei", &FEST, &[]))
        .unwrap_err();
    assert!(matches!(f, FrageFehler::Abgleich { .. }), "{f:?}");
}

/// Fest vorgegebenes S schneidet die Spalte last ab: Sie wird als wirkungslos genannt, c
/// trägt den Abgleich.
#[test]
fn wirkungslose_spalte() {
    let text = format!(
        "{FELD}\ndaten Zwei: last, c, U\nzeile Zwei: 40, 0.008, 0.050\nzeile Zwei: 60, 0.010, 0.062\n\
         zeile Zwei: 80, 0.012, 0.075\nzeile Zwei: 95.5, 0.014, 0.087\n"
    );
    let b = Bestand::aus_quellen([(ModellName::neu("feld"), Quelle::Text(text))]);
    let mut fest: Vec<(&str, &str)> = FEST.iter().copied().filter(|(n, _)| *n != "c").collect();
    fest.push(("S", "50e3"));
    let mut a = anfrage("Zwei", &fest, &[("kd", "1000"), ("E", "3e9")]);
    a.rollen
        .insert(1, (GroesseName::neu("c"), SpaltenRolle::Eingestellt));
    let antwort = b.gleiche_ab(&a).unwrap();
    assert_eq!(antwort.wirkungslos, vec![GroesseName::neu("last")]);
}
