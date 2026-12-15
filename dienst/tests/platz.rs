//! Befehle zu Platz und Drehung (M3 Teil 3): Jeder ändert nur die Zeilen der genannten
//! Elemente, ein Befehl für mehrere Elemente ist ein Zug, und der Gegenbefehl (Rückgängig
//! gilt am Text) bringt den Ausgangstext zeichengenau zurück.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, Ebenenwahl, Platzauswahl};

#[derive(Clone, Default)]
struct Speicher(Arc<Mutex<BTreeMap<DateiPfad, String>>>);

impl Ablage for Speicher {
    fn schreibe(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(pfad.clone(), text.to_owned());
        Ok(())
    }
    fn lege_an(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.schreibe(pfad, text)
    }
}

const MODELL: &str = "quantity F [N] 0.. \"Kraft\"\nquantity A [mm^2] 0.. \"Fläche\"\nquantity sig [MPa] \"Spannung\"\n\nblock Spannung: sig = F/A\n";

fn p() -> DateiPfad {
    DateiPfad::neu("m.wn").unwrap()
}

fn ordner() -> Ordner {
    Ordner::neu(
        [(p(), Quelle::Text(MODELL.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn text(ord: &Ordner) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage { datei: p() })
        .unwrap()
        .text
}

fn ausfuehren(ord: &Ordner, b: Befehl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p(),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: b,
        nur_vorschau: false,
    })
    .unwrap()
}

fn gespeichert(e: &Befehlsergebnis) {
    assert!(
        matches!(e, Befehlsergebnis::Gespeichert { .. }),
        "nicht gespeichert: {e:?}"
    );
}

/// Zeilen, in denen sich zwei Texte unterscheiden.
fn geaenderte_zeilen(a: &str, b: &str) -> Vec<usize> {
    assert_eq!(a.lines().count(), b.lines().count());
    a.lines()
        .zip(b.lines())
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .map(|(i, _)| i + 1)
        .collect()
}

#[test]
fn platz_setzen_rundet_und_gibt_sich_frei() {
    let ord = ordner();
    let start = text(&ord);
    gespeichert(&ausfuehren(
        &ord,
        Befehl::PlatzSetzen(vec![("groesse:F".into(), 103, 247)]),
    ));
    let nachher = text(&ord);
    assert_eq!(geaenderte_zeilen(&start, &nachher), vec![1]);
    assert!(
        nachher.lines().next().unwrap().contains("@ 100, 250"),
        "{nachher}"
    );
    gespeichert(&ausfuehren(
        &ord,
        Befehl::PlatzFreigeben(Platzauswahl::Elemente(vec!["groesse:F".into()])),
    ));
    assert_eq!(text(&ord), start);
}

#[test]
fn platz_setzen_fuer_mehrere_ist_ein_zug_und_atomar() {
    let ord = ordner();
    let start = text(&ord);
    gespeichert(&ausfuehren(
        &ord,
        Befehl::PlatzSetzen(vec![
            ("groesse:F".into(), 0, 0),
            ("block:Spannung".into(), 200, 0),
        ]),
    ));
    assert_eq!(geaenderte_zeilen(&start, &text(&ord)), vec![1, 5]);
    // Ein unbekanntes Element lehnt den ganzen Befehl ab, nichts ändert sich.
    let vorher = text(&ord);
    let e = ausfuehren(
        &ord,
        Befehl::PlatzSetzen(vec![
            ("groesse:A".into(), 50, 50),
            ("groesse:gibtsnicht".into(), 0, 0),
        ]),
    );
    assert!(matches!(e, Befehlsergebnis::Abgelehnt { .. }), "{e:?}");
    assert_eq!(text(&ord), vorher);
}

#[test]
fn drehen_und_spiegeln_gehen_in_vier_und_zwei_schritten_zurueck() {
    let ord = ordner();
    let start = text(&ord);
    for _ in 0..4 {
        gespeichert(&ausfuehren(
            &ord,
            Befehl::Drehen(vec!["block:Spannung".into()]),
        ));
        if geaenderte_zeilen(&start, &text(&ord)).len() == 1 {
            assert!(text(&ord).contains("rotate"), "{}", text(&ord));
        }
    }
    assert_eq!(text(&ord), start);
    for _ in 0..2 {
        gespeichert(&ausfuehren(
            &ord,
            Befehl::Spiegeln(vec!["groesse:F".into()]),
        ));
    }
    assert_eq!(text(&ord), start);
    gespeichert(&ausfuehren(&ord, Befehl::Drehen(vec!["groesse:F".into()])));
    assert!(text(&ord).contains("{rotate: 90}"), "{}", text(&ord));
}

#[test]
fn festhalten_schreibt_alle_plaetze_und_freigeben_nimmt_sie_zurueck() {
    let ord = ordner();
    let start = text(&ord);
    gespeichert(&ausfuehren(
        &ord,
        Befehl::PlatzFesthalten(Platzauswahl::GanzeEbene),
    ));
    let fest = text(&ord);
    for zeile in fest
        .lines()
        .filter(|z| z.starts_with("quantity") || z.starts_with("block"))
    {
        assert!(zeile.contains('@'), "{zeile}");
    }
    // Wer schon einen Platz hat, bleibt: zweites Festhalten ändert nichts.
    assert!(matches!(
        ausfuehren(&ord, Befehl::PlatzFesthalten(Platzauswahl::GanzeEbene)),
        Befehlsergebnis::Unveraendert
    ));
    gespeichert(&ausfuehren(
        &ord,
        Befehl::PlatzFreigeben(Platzauswahl::GanzeEbene),
    ));
    assert_eq!(text(&ord), start);
}

#[test]
fn festhalten_einer_auswahl_aendert_nur_ihre_zeilen() {
    let ord = ordner();
    let start = text(&ord);
    gespeichert(&ausfuehren(
        &ord,
        Befehl::PlatzFesthalten(Platzauswahl::Elemente(vec!["groesse:A".into()])),
    ));
    assert_eq!(geaenderte_zeilen(&start, &text(&ord)), vec![2]);
}

#[test]
fn teil_aus_der_bibliothek_nimmt_einen_platz_mit() {
    const BIB: &str = "component Lager\n    port Fr [N] \"Radialkraft\"\n    quantity C [N] \"Tragzahl\"\n    block Lebensdauer: depends Fr, C\nend\n";
    let ord = Ordner::neu(
        [(p(), Quelle::Text(format!("{BIB}\nquantity F [N]\n")))],
        Box::new(Speicher::default()),
    );
    let angelegt = |platz: Option<(i32, i32)>| {
        let e = ausfuehren(
            &ord,
            Befehl::TeilAnlegen {
                baustein: "Lager".into(),
                name: "l".into(),
                gleichnamige: false,
                datei: None,
                beispiel_in: None,
                platz,
            },
        );
        gespeichert(&e);
        text(&ord)
    };
    let mit = angelegt(Some((304, 118)));
    let zeile = mit.lines().find(|z| z.starts_with("part l")).unwrap();
    assert!(zeile.contains("@ 300, 120"), "{zeile}");
}
