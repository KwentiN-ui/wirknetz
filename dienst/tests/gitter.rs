//! Gitter der Punkte (GUI Scheibe 4, Teil B): Vertrag zwischen Oberfläche, Dienst und Kern.
//! Zellen zeigen den Wert, wie er im Text steht; eine Zelle ändern ändert nur ihr Paar;
//! „als Punkt speichern“ legt an oder überschreibt an Ort und Stelle.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use dienst::{Ordner, Quelle};
use protokoll::{
    Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, Ebenenwahl, GitterAnfrage, Gitterart,
    Punktgitter, Punktsetzung,
};

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

const MODELL: &str = "groesse F [N] 1..1000 \"Kraft\"\ngroesse A [mm^2] \"Fläche\"\ngroesse sig [MPa] \"Spannung\"\nauswahl W: S235, S355\n\nblock Spannung: sig = F/A\n\npunkt Entwurf: F = 50e1, A = 10, W = S235  # erster\npunkt Grenze: F = 2000\n";

#[derive(Clone, Default)]
struct Speicher(std::sync::Arc<std::sync::Mutex<String>>);

impl dienst::Ablage for Speicher {
    fn schreibe(&self, _: &DateiPfad, text: &str) -> std::io::Result<()> {
        text.clone_into(&mut self.0.lock().unwrap());
        Ok(())
    }
    fn lege_an(&self, p: &DateiPfad, text: &str) -> std::io::Result<()> {
        self.schreibe(p, text)
    }
}

fn ordner() -> Ordner {
    Ordner::neu(
        [(p("m.wn"), Quelle::Text(MODELL.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn gitter(ord: &Ordner) -> Punktgitter {
    ord.bestand()
        .punktgitter(&GitterAnfrage { datei: p("m.wn") })
        .unwrap()
}

fn befehl(ord: &Ordner, b: Befehl) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("m.wn"),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: b,
        nur_vorschau: false,
    })
    .unwrap()
}

fn text(ord: &Ordner) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage { datei: p("m.wn") })
        .unwrap()
        .text
}

fn zelle(g: &Punktgitter, zeile: &str, punkt: usize) -> Option<(String, bool)> {
    g.zeilen
        .iter()
        .find(|z| z.art.name() == zeile)?
        .zellen
        .get(punkt)?
        .as_ref()
        .map(|c| (c.text.clone(), c.ausserhalb))
}

#[test]
fn gitter_zeigt_werte_wie_im_text() {
    let ord = ordner();
    let g = gitter(&ord);
    let namen: Vec<&str> = g.punkte.iter().map(|p| p.name.als_str()).collect();
    assert_eq!(namen, ["Entwurf", "Grenze"]);
    assert_eq!(zelle(&g, "F", 0), Some(("50e1".to_owned(), false)));
    assert_eq!(zelle(&g, "F", 1), Some(("2000".to_owned(), true)));
    assert_eq!(zelle(&g, "A", 1), None);
    assert_eq!(zelle(&g, "W", 0), Some(("S235".to_owned(), false)));
    // Kleines Modell: auch die Größe ohne Wert steht als Zeile da.
    assert!(
        g.zeilen
            .iter()
            .any(|z| matches!(&z.art, Gitterart::Groesse(i) if i.name.als_str() == "sig"))
    );
    assert_eq!(g.weitere, 0);
}

#[test]
fn zelle_aendern_aendert_nur_ihr_paar() {
    let ord = ordner();
    let erg = befehl(
        &ord,
        Befehl::PunktWerte {
            punkt: "Entwurf".to_owned(),
            aenderungen: vec![
                Punktsetzung::Wert {
                    groesse: "A".to_owned(),
                    wert: "12,5".to_owned(),
                },
                Punktsetzung::Wahl {
                    auswahl: "W".to_owned(),
                    zeile: "S355".to_owned(),
                },
            ],
        },
    );
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert!(text(&ord).contains("punkt Entwurf: F = 50e1, A = 12.5, W = S355  # erster"));
    let erg = befehl(
        &ord,
        Befehl::PunktWerte {
            punkt: "Grenze".to_owned(),
            aenderungen: vec![Punktsetzung::Wert {
                groesse: "X".to_owned(),
                wert: "1".to_owned(),
            }],
        },
    );
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
}

#[test]
fn als_punkt_speichern_legt_an_und_ueberschreibt() {
    let ord = ordner();
    let anlegen = |name: &str, ersetzen: bool| Befehl::PunktAnlegen {
        name: name.to_owned(),
        werte: vec![
            ("F".to_owned(), "300".to_owned()),
            ("sig".to_owned(), "30".to_owned()),
        ],
        wahlen: vec![("W".to_owned(), "S355".to_owned())],
        ersetzen,
    };
    // Vergebener Name ohne Ersetzen: der nächste freie.
    assert!(matches!(
        befehl(&ord, anlegen("Entwurf", false)),
        Befehlsergebnis::Gespeichert { .. }
    ));
    assert!(text(&ord).contains("punkt Entwurf2: F = 300, sig = 30, W = S355"));
    // Mit Ersetzen: an Ort und Stelle, genau diese Werte.
    assert!(matches!(
        befehl(&ord, anlegen("Grenze", true)),
        Befehlsergebnis::Gespeichert { .. }
    ));
    let t = text(&ord);
    assert!(
        t.contains("punkt Grenze: F = 300, sig = 30, W = S355"),
        "{t}"
    );
    assert!(t.find("punkt Grenze").unwrap() < t.find("punkt Entwurf2").unwrap());
    // Entfernen über den bestehenden Befehl.
    assert!(matches!(
        befehl(&ord, Befehl::Entfernen(vec!["punkt:Entwurf2".to_owned()])),
        Befehlsergebnis::Gespeichert { .. }
    ));
    assert!(!text(&ord).contains("Entwurf2"));
    // Ein leerer Punkt („+ Punkt“ im Gitter).
    let leer = Befehl::PunktAnlegen {
        name: String::new(),
        werte: Vec::new(),
        wahlen: Vec::new(),
        ersetzen: false,
    };
    let erg = befehl(&ord, leer);
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    assert_eq!(gitter(&ord).punkte.len(), 3);
}
