//! Die eingebettete Standardbibliothek im Dienst: `@std/…` liegt im Bestand, ist
//! einsetzbar, schreibgeschützt und lässt sich als Kopie übernehmen; beim Einsetzen kommen
//! die Beispielwerte in den Punkt (nur für Größen, die nicht übergeben sind).
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{
    AnlegeAnfrage, AnlegeFehler, Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, EbenenAnfrage,
    Ebenenwahl, Gesetzt, KopieAnfrage, SetzAnfrage, TextAnfrage,
};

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

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

/// Eine Datei der Standardbibliothek.
const STD: &str = "@std/mechanik/translation.wn";
/// Ein Baustein mit Beispielpunkt im Projektordner (Beispielwerte gelten für jede Datei).
const FEDER: &str = "feder.wn";
const FEDERTEXT: &str = "\
component Feder
    port F [N] 0.. \"Kraft\"
    port s [mm] 0.. \"Weg\"
    quantity c [N/mm] 0.. \"Federrate\"
    block Hooke: F = c*s
    point Example: F = 200[N], s = 10[mm], c = 20[N/mm]
end
";
const MODELL: &str = "quantity F [N] 0.. \"Kraft\"\n";

fn ordner() -> (Ordner, Speicher) {
    let s = Speicher::default();
    let ord = Ordner::neu(
        [
            (p("m.wn"), Quelle::Text(MODELL.to_owned())),
            (p(FEDER), Quelle::Text(FEDERTEXT.to_owned())),
            // Ein Ordner `@std` im Modellordner zählt nicht.
            (p(STD), Quelle::Text("kaputt".to_owned())),
        ],
        Box::new(s.clone()),
    );
    (ord, s)
}

fn text(ord: &Ordner, datei: &str) -> String {
    ord.bestand()
        .text(&TextAnfrage { datei: p(datei) })
        .unwrap()
        .text
}

fn einsetzen(ord: &Ordner, gleichnamige: bool, punkt: Option<&str>) -> Befehlsergebnis {
    einsetzen_aus(ord, "Feder", FEDER, gleichnamige, punkt)
}

fn einsetzen_aus(
    ord: &Ordner,
    baustein: &str,
    datei: &str,
    gleichnamige: bool,
    punkt: Option<&str>,
) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p("m.wn"),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: Befehl::TeilAnlegen {
            baustein: baustein.into(),
            name: "f".into(),
            gleichnamige,
            datei: Some(p(datei)),
            beispiel_in: punkt.map(str::to_owned),
            platz: None,
        },
        nur_vorschau: false,
    })
    .unwrap()
}

#[test]
fn standardbibliothek_im_bestand_und_einsetzbar() {
    let (ord, _) = ordner();
    let liste = ord.bestand().dateiliste();
    let std = liste.dateien.iter().find(|d| d.pfad == p(STD)).unwrap();
    assert_eq!(std.eigene_fehler, 0);
    assert!(text(&ord, STD).contains("component Rod"));
    let bild = ord
        .bestand()
        .ebene(&EbenenAnfrage {
            datei: p("m.wn"),
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .unwrap();
    let wahl = bild
        .kopf
        .einsetzbar
        .iter()
        .find(|w| w.name.als_str() == "Rod")
        .unwrap();
    assert_eq!(wahl.aus, Some(p(STD)));
    assert!(!wahl.beschreibung.is_empty());
}

#[test]
fn einsetzen_holt_import_und_beispielwerte() {
    let (ord, _) = ordner();
    let erg = einsetzen(&ord, true, Some("Beispiel"));
    let Befehlsergebnis::Gespeichert { nachsatz, .. } = erg else {
        panic!("{erg:?}");
    };
    let t = text(&ord, "m.wn");
    assert!(t.starts_with("import \"feder.wn\": Feder\n"), "{t}");
    // F ist übergeben (gleichnamig): Sein Beispielwert gehört nicht dem Teil.
    assert!(t.contains("part f: Feder (F = F)"), "{t}");
    let punkt = t
        .lines()
        .find(|z| z.starts_with("point Beispiel:"))
        .unwrap();
    assert!(
        punkt.contains("f.s = 10[mm]") && punkt.contains("f.c = 20[N/mm]"),
        "{punkt}"
    );
    assert!(!punkt.contains("f.F"), "{punkt}");
    assert!(nachsatz.hinweis.contains("f.F"), "{}", nachsatz.hinweis);
}

#[test]
fn standardbibliothek_ist_schreibgeschuetzt() {
    let (ord, s) = ordner();
    let gesetzt = ord
        .setze(&SetzAnfrage {
            datei: p(STD),
            stand: ord.stand(),
            text: String::new(),
        })
        .unwrap();
    assert_eq!(gesetzt, Gesetzt::NurLesen);
    let erg = ord
        .befehl(&BefehlAnfrage {
            datei: p(STD),
            ebene: Ebenenwahl::Oberste,
            stand: ord.stand(),
            befehl: Befehl::Mehrere(vec![Befehl::TeilAnlegen {
                baustein: "Spring".into(),
                name: "g".into(),
                gleichnamige: false,
                datei: None,
                beispiel_in: None,
                platz: None,
            }]),
            nur_vorschau: false,
        })
        .unwrap();
    assert!(matches!(erg, Befehlsergebnis::Abgelehnt { .. }), "{erg:?}");
    assert_eq!(
        ord.lege_an(&AnlegeAnfrage {
            pfad: "@std/neu.wn".into()
        }),
        Err(AnlegeFehler::NurLesen)
    );
    assert!(s.0.lock().unwrap().is_empty());
}

#[test]
fn als_kopie_uebernehmen_stellt_importe_um() {
    let (ord, s) = ordner();
    assert!(matches!(
        einsetzen_aus(&ord, "Rod", STD, false, None),
        Befehlsergebnis::Gespeichert { .. }
    ));
    let kopiert = ord
        .uebernimm_kopie(&KopieAnfrage {
            datei: p(STD),
            stand: ord.stand(),
        })
        .unwrap();
    assert_eq!(kopiert.pfad, p("bibliothek/mechanik/translation.wn"));
    assert_eq!(kopiert.umgestellt, [p("m.wn")]);
    let t = text(&ord, "m.wn");
    assert!(
        t.starts_with("import \"bibliothek/mechanik/translation.wn\": Rod\n"),
        "{t}"
    );
    assert_eq!(
        text(&ord, "bibliothek/mechanik/translation.wn"),
        text(&ord, STD)
    );
    let geschrieben = s.0.lock().unwrap();
    assert!(geschrieben.contains_key(&p("bibliothek/mechanik/translation.wn")));
    drop(geschrieben);
    // Die Kopie gibt es schon.
    assert!(matches!(
        ord.uebernimm_kopie(&KopieAnfrage {
            datei: p(STD),
            stand: ord.stand(),
        }),
        Err(AnlegeFehler::Vorhanden { .. })
    ));
}

#[test]
fn leerer_punktname_nimmt_den_ersten_punkt() {
    let ord = Ordner::neu(
        [
            (
                p("m.wn"),
                Quelle::Text(format!("{MODELL}\npoint Betrieb: F = 50[N]\n")),
            ),
            (p(FEDER), Quelle::Text(FEDERTEXT.to_owned())),
        ],
        Box::new(Speicher::default()),
    );
    let erg = einsetzen(&ord, false, Some(""));
    assert!(
        matches!(erg, Befehlsergebnis::Gespeichert { .. }),
        "{erg:?}"
    );
    let t = text(&ord, "m.wn");
    let punkt = t.lines().find(|z| z.starts_with("point Betrieb:")).unwrap();
    assert!(punkt.contains("f.F = 200[N]"), "{t}");
    assert_eq!(t.matches("point ").count(), 1, "{t}");
}

#[test]
fn import_aus_einem_unterordner_nach_oben() {
    let ord = Ordner::neu(
        [
            (
                p("lager.wn"),
                Quelle::Text(
                    "component Lager\n    port Fr [N] 0.. \"Radialkraft\"\nend\n".to_owned(),
                ),
            ),
            (
                p("sub/m.wn"),
                Quelle::Text("import \"../lager.wn\": Lager\n\npart l: Lager\n".to_owned()),
            ),
        ],
        Box::new(Speicher::default()),
    );
    let liste = ord.bestand().dateiliste();
    let m = liste
        .dateien
        .iter()
        .find(|d| d.pfad == p("sub/m.wn"))
        .unwrap();
    assert_eq!((m.eigene_fehler, m.folgefehler), (0, 0));
}
