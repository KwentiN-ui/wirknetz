//! Abnahme M13c: die Teilung einer Frage an einer Stelle, Nachweise mit Zahl bleiben, ein
//! Lösen je Frühantwort.
#![expect(
    clippy::unwrap_used,
    reason = "Hilfsfunktionen der Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::borrow::Cow;

use wirknetz_kern::{
    Antwort, Belegung, Blockkennung, Frage, Fruehantwort, Fruehergebnis, GepruefteFrage, Modell,
    Nachweisteilung, Ort, Struktur, Zusatzblock, lies_modell,
};

const KRAN: &str = include_str!("../../pruefung/modelle/kran_frueh.wn");
const BEKANNT: [&str; 14] = [
    "Q", "L", "HK", "v_h", "H_max", "R_zul", "h", "b", "t_w", "t_f", "a", "sig_y", "n_R", "D_R",
];

fn frage<'m>(
    struktur: &Struktur<'m>,
    gesucht: &[&str],
    zusatz: &str,
    nachweis: &str,
) -> GepruefteFrage<'m> {
    let modell = struktur.modell();
    let zusatz = Zusatzblock::lies(modell, zusatz).unwrap();
    let f = Frage::aus_namen(modell, &BEKANNT, gesucht)
        .unwrap()
        .mit_bezug(modell.punkt("Beispielkran").unwrap())
        .mit_zusatzbloecken(vec![zusatz])
        .unwrap()
        .mit_nachweisen_aus_namen(modell, &[nachweis])
        .unwrap();
    struktur.pruefe(&f).unwrap()
}

fn belegung(modell: &Modell) -> Belegung {
    Belegung::aus_punkt(modell.punkt("Beispielkran").unwrap())
}

#[test]
fn nachweis_mit_zahl_bleibt() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["m_ges", "eta_sig"], "Z: R <= R_zul", "Z");
    let teilung = f.teilung().unwrap();
    let m_ges = modell.groesse_id("m_ges").unwrap();
    let eta_sig = modell.groesse_id("eta_sig").unwrap();
    assert_eq!(teilung.mit_zahl(), [m_ges]);
    assert_eq!(teilung.ohne_zahl().len(), 1);
    assert_eq!(teilung.ohne_zahl()[0].0, eta_sig);
    assert_eq!(teilung.nachweise()[0].1, Nachweisteilung::Bewertbar);

    let antwort = Fruehantwort::aus(&f, &belegung(&modell)).unwrap();
    assert!(matches!(
        antwort.ergebnis(m_ges),
        Some(Fruehergebnis::MitZahl(_))
    ));
    assert!(matches!(
        antwort.ergebnis(eta_sig),
        Some(Fruehergebnis::OhneZahl(_))
    ));
    assert!(antwort.nicht_bewertbar().is_empty());
    assert_eq!(antwort.nachweise().len(), 1);

    // Dieselben Zahlen wie die Frage ohne eta_sig.
    let ohne = frage(&struktur, &["m_ges"], "Z: R <= R_zul", "Z");
    let loesung = Ort::neu(&ohne, &belegung(&modell))
        .unwrap()
        .loese()
        .unwrap();
    let soll = Antwort::aus(&loesung).unwrap();
    assert_eq!(antwort.nachweise(), soll.nachweise());
    let Some(Fruehergebnis::MitZahl(e)) = antwort.ergebnis(m_ges) else {
        panic!();
    };
    assert_eq!(e.wert().to_bits(), soll.ergebnisse()[0].wert().to_bits());
}

#[test]
fn nachweis_ueber_eine_waage_ist_nicht_bewertbar() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["m_ges"], "S: sig <= sig_y", "S");
    let antwort = Fruehantwort::aus(&f, &belegung(&modell)).unwrap();
    assert!(antwort.nachweise().is_empty());
    let [(block, wegen)] = antwort.nicht_bewertbar() else {
        panic!("{:?}", antwort.nicht_bewertbar());
    };
    assert!(matches!(block, Blockkennung::Zusatz(_)));
    let w = Blockkennung::Modell(modell.block_id("Widerstandsmoment").unwrap());
    assert!(wegen.contains(&w), "{wegen:?}");
    assert!(
        wegen
            .iter()
            .all(|b| f.wissensform(*b).unwrap() < wirknetz_kern::Wissensform::Staerke)
    );
    // m_ges hat trotzdem eine Zahl.
    let m_ges = modell.groesse_id("m_ges").unwrap();
    assert!(matches!(
        antwort.ergebnis(m_ges),
        Some(Fruehergebnis::MitZahl(_))
    ));
}

#[test]
fn ohne_schwachen_block_ist_die_teilfrage_die_frage() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["m_ges"], "Z: R <= R_zul", "Z");
    let teilung = f.teilung().unwrap();
    assert!(teilung.ohne_zahl().is_empty());
    let teilfrage = f.teilfrage(&teilung).unwrap().unwrap();
    assert!(matches!(teilfrage, Cow::Borrowed(_)));
    // Bitgleich wie die gewöhnliche Antwort.
    let loesung = Ort::neu(&f, &belegung(&modell)).unwrap().loese().unwrap();
    let soll = Antwort::aus(&loesung).unwrap();
    let frueh = Fruehantwort::aus(&f, &belegung(&modell)).unwrap();
    let Some(Fruehergebnis::MitZahl(e)) = frueh.ergebnis(modell.groesse_id("m_ges").unwrap())
    else {
        panic!();
    };
    assert_eq!(e, &soll.ergebnisse()[0]);
    assert_eq!(frueh.nachweise(), soll.nachweise());
}

#[test]
fn ein_loesen_je_fruehantwort() {
    let modell = lies_modell(KRAN).unwrap();
    let struktur = Struktur::neu(&modell);
    let f = frage(&struktur, &["m_ges", "eta_sig"], "Z: R <= R_zul", "Z");
    let teilung = f.teilung().unwrap();
    // Der Aufrufer löst die Teilfrage einmal und bildet daraus die Frühantwort (und, wenn
    // er will, Rechengang und Verlauf); `aus_loesung` löst nicht.
    let mut loesungen = 0;
    let teilfrage = f.teilfrage(&teilung).unwrap().unwrap();
    let loesung = {
        loesungen += 1;
        Ort::neu(&teilfrage, &belegung(&modell))
            .unwrap()
            .loese()
            .unwrap()
    };
    let antwort = Fruehantwort::aus_loesung(&f, &teilung, Some(&loesung)).unwrap();
    assert_eq!(loesungen, 1);
    assert_eq!(antwort, Fruehantwort::aus(&f, &belegung(&modell)).unwrap());
    // Ohne Lösung, obwohl die Teilfrage etwas zu lösen hat: Fehler statt stiller Lücke.
    assert!(Fruehantwort::aus_loesung(&f, &teilung, None).is_err());
}
