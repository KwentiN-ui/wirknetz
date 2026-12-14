//! Vertrag „Datei umbenennen“ ([`Ordner::benenne_um`]): Die Datei zieht um, jede
//! `import`-Zeile des Modellordners zeigt danach auf sie, ihre eigenen relativen Zeilen gelten
//! vom neuen Ort aus; alles andere bleibt zeichengenau. Namenskonflikt, Bibliothek und
//! veralteter Stand werden abgelehnt.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{AnlegeFehler, DateiPfad, TextAnfrage, UmbenennAnfrage};

/// Ablage im Speicher.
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
    fn benenne_um(&self, von: &DateiPfad, nach: &DateiPfad) -> std::io::Result<()> {
        let mut m = self.0.lock().unwrap();
        let text = m.remove(von).unwrap_or_default();
        m.insert(nach.clone(), text);
        Ok(())
    }
}

fn p(t: &str) -> DateiPfad {
    DateiPfad::neu(t).unwrap()
}

const WERKSTOFF: &str = "component Stahl\n    quantity E [MPa] \"Modul\"\nend\n";
const LAGER: &str = "import \"werkstoff.wn\": Stahl\n\ncomponent Lager\n    port Fr [N] \"Radialkraft\"\n    quantity C [N] \"Tragzahl\"\n    block Lebensdauer: depends Fr, C\nend\n";
const NUTZER: &str = "# oben\nimport \"lager.wn\": *\n\nquantity F [N]\npart A: Lager (Fr = F)\n";
const TIEF: &str = "import  \"../lager.wn\": Lager\nquantity F [N]\npart B: Lager (Fr = F)\n";

fn ordner() -> (Ordner, Speicher) {
    let s = Speicher::default();
    let dateien = [
        ("werkstoff.wn", WERKSTOFF),
        ("lager.wn", LAGER),
        ("nutzer.wn", NUTZER),
        ("sub/tief.wn", TIEF),
    ];
    for (pfad, text) in dateien {
        s.schreibe(&p(pfad), text).unwrap();
    }
    let o = Ordner::neu(
        dateien
            .iter()
            .map(|(pfad, text)| (p(pfad), Quelle::Text((*text).to_owned()))),
        Box::new(s.clone()),
    );
    (o, s)
}

fn text(o: &Ordner, pfad: &str) -> String {
    o.bestand()
        .text(&TextAnfrage { datei: p(pfad) })
        .unwrap()
        .text
}

fn fehlerfrei(o: &Ordner) {
    for d in o.bestand().dateiliste().dateien {
        assert_eq!(d.eigene_fehler + d.folgefehler, 0, "{}", d.pfad);
    }
}

#[test]
fn verschieben_stellt_alle_importe_um() {
    let (o, s) = ordner();
    fehlerfrei(&o);
    let u = o
        .benenne_um(&UmbenennAnfrage {
            datei: p("lager.wn"),
            nach: " teile/kugellager ".to_owned(),
            stand: o.stand(),
        })
        .unwrap();
    assert_eq!(u.pfad, p("teile/kugellager.wn"));
    assert_eq!(u.umgestellt, vec![p("nutzer.wn"), p("sub/tief.wn")]);
    assert_eq!(u.stand, o.stand());
    assert_eq!(
        text(&o, "nutzer.wn"),
        NUTZER.replace("\"lager.wn\"", "\"teile/kugellager.wn\"")
    );
    assert_eq!(
        text(&o, "sub/tief.wn"),
        TIEF.replace("\"../lager.wn\"", "\"../teile/kugellager.wn\"")
    );
    // Die eigene relative Zeile gilt vom neuen Ort aus.
    let lager = LAGER.replace("\"werkstoff.wn\"", "\"../werkstoff.wn\"");
    assert_eq!(text(&o, "teile/kugellager.wn"), lager);
    assert_eq!(text(&o, "werkstoff.wn"), WERKSTOFF);
    assert!(!o.bestand().pfade().contains(&p("lager.wn")));
    fehlerfrei(&o);
    // Auf der Ablage genauso.
    let g = s.0.lock().unwrap().clone();
    assert!(!g.contains_key(&p("lager.wn")));
    assert_eq!(g[&p("teile/kugellager.wn")], lager);
    assert_eq!(g[&p("sub/tief.wn")], text(&o, "sub/tief.wn"));
}

#[test]
fn zurueck_umbenennen_gibt_die_alten_texte() {
    let (o, _) = ordner();
    o.benenne_um(&UmbenennAnfrage {
        datei: p("lager.wn"),
        nach: "teile/lager.wn".to_owned(),
        stand: o.stand(),
    })
    .unwrap();
    o.benenne_um(&UmbenennAnfrage {
        datei: p("teile/lager.wn"),
        nach: "lager.wn".to_owned(),
        stand: o.stand(),
    })
    .unwrap();
    assert_eq!(text(&o, "lager.wn"), LAGER);
    assert_eq!(text(&o, "nutzer.wn"), NUTZER);
    assert_eq!(text(&o, "sub/tief.wn"), TIEF);
}

#[test]
fn abgelehnt_ohne_aenderung() {
    let (o, s) = ordner();
    let vorher = s.0.lock().unwrap().clone();
    let stand = o.stand();
    let um = |datei: &str, nach: &str, stand| {
        o.benenne_um(&UmbenennAnfrage {
            datei: p(datei),
            nach: nach.to_owned(),
            stand,
        })
    };
    assert_eq!(
        um("lager.wn", "nutzer", stand),
        Err(AnlegeFehler::Vorhanden {
            pfad: p("nutzer.wn")
        })
    );
    assert!(matches!(
        um("lager.wn", "../x.wn", stand),
        Err(AnlegeFehler::Pfad(_))
    ));
    assert_eq!(
        um("lager.wn", "@std/x.wn", stand),
        Err(AnlegeFehler::NurLesen)
    );
    assert_eq!(
        um("fehlt.wn", "x.wn", stand),
        Err(AnlegeFehler::Unbekannt {
            pfad: p("fehlt.wn")
        })
    );
    assert!(matches!(
        um("lager.wn", "x.wn", stand.naechster()),
        Err(AnlegeFehler::Veraltet { .. })
    ));
    assert_eq!(o.stand(), stand);
    assert_eq!(*s.0.lock().unwrap(), vorher);
}
