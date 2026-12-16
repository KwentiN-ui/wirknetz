//! A3 Teil 3: Die Achseneinheiten im Kopf einer Skizze setzen und entfernen. Der Kern lehnt
//! ab, was die Skizze danach nicht mehr lesen kann; der Stand nennt die zweite Einheit und
//! einen offenen Linienzug.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use dienst::{Ablage, Ordner, Quelle};
use protokoll::{
    Befehl, BefehlAnfrage, Befehlsergebnis, DateiPfad, Ebenenwahl, Skizzenbefehl, WerkzeugAnfrage,
    Werkzeugbefehl, Werkzeugeigen, Werkzeuginhalt, Werkzeugstand, Wertquelle,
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

const KURVE: &str = "\
sketch Last [m, N/m] \"Last\"
    point O 0, 0
    point A 1, 2
    point B 3, 2
    line O A
    line A B
    fix O = 0[m], 0[N/m]
    fix A = 1[m], 2[N/m]
    fix B = 3[m], 2[N/m]
end
";

const GEOMETRIE: &str = "\
sketch Platte [mm] \"Platte\"
    point O 0, 0
    point A 10, 0
    line O A
    fix O = 0, 0
    distance O A = 10[mm]
end
";

fn p() -> DateiPfad {
    DateiPfad::neu("s.wn").unwrap()
}

fn ordner(text: &str) -> Ordner {
    Ordner::neu(
        [(p(), Quelle::Text(text.to_owned()))],
        Box::new(Speicher::default()),
    )
}

fn stand(ord: &Ordner, name: &str) -> Werkzeugstand {
    ord.bestand()
        .werkzeug(&WerkzeugAnfrage {
            datei: p(),
            werkzeug: name.to_owned(),
            werte: Wertquelle::Zeichnung,
        })
        .unwrap()
        .unwrap()
}

fn einheiten(ord: &Ordner, name: &str, x: &str, y: Option<&str>) -> Befehlsergebnis {
    ord.befehl(&BefehlAnfrage {
        datei: p(),
        ebene: Ebenenwahl::Oberste,
        stand: ord.stand(),
        befehl: Befehl::Werkzeug {
            werkzeug: name.to_owned(),
            befehl: Werkzeugbefehl::Eigen(Werkzeugeigen::Skizze(Skizzenbefehl::Einheiten {
                x: x.to_owned(),
                y: y.map(str::to_owned),
            })),
        },
        nur_vorschau: false,
    })
    .unwrap()
}

fn text(ord: &Ordner) -> String {
    ord.bestand()
        .text(&protokoll::TextAnfrage { datei: p() })
        .unwrap()
        .text
}

#[test]
fn stand_nennt_beide_einheiten_und_den_offenen_zug() {
    let ord = ordner(KURVE);
    let s = stand(&ord, "Last");
    assert_eq!(s.kopf.einheit.as_deref(), Some("m"));
    assert_eq!(s.kopf.einheit_y.as_deref(), Some("N/m"));
    let Werkzeuginhalt::Skizze(b) = &s.inhalt;
    assert!(b.offen);
    // Fläche unter der Last: Meter mal Newton je Meter ist Newton.
    let flaeche = s.ergebnisse.iter().find(|e| e.funktion == "area").unwrap();
    assert_eq!(flaeche.einheit, "N");
    let ord = ordner(GEOMETRIE);
    let s = stand(&ord, "Platte");
    assert_eq!(s.kopf.einheit_y, None);
}

#[test]
fn zweite_einheit_setzen_ablehnen_und_wieder_entfernen() {
    // `distance O A = 10[mm]` hat keine Einheit je Achse: Der Kern lehnt ab, und der Text
    // bleibt, wie er war.
    let ord = ordner(GEOMETRIE);
    let r = einheiten(&ord, "Platte", "mm", Some("N/m"));
    assert!(matches!(r, Befehlsergebnis::Abgelehnt { .. }), "{r:?}");
    assert!(text(&ord).contains("sketch Platte [mm]"));

    // Eine Kurve mit nur festen Punkten: die zweite Einheit geht, und sie geht wieder ab,
    // wenn die Werte in `N/m` nicht mehr stehen.
    let ord = ordner(KURVE);
    let r = einheiten(&ord, "Last", "m", Some("kN/m"));
    assert!(!matches!(r, Befehlsergebnis::Abgelehnt { .. }), "{r:?}");
    assert!(
        text(&ord).contains("sketch Last [m, kN/m]"),
        "{}",
        text(&ord)
    );
    assert_eq!(stand(&ord, "Last").kopf.einheit_y.as_deref(), Some("kN/m"));
}

#[test]
fn eine_einheit_zurueck_wird_vom_kern_geprueft() {
    // Mit `fix O = 0[m], 0[N/m]` ist `[m]` allein falsch (N/m ist keine Länge).
    let ord = ordner(KURVE);
    let r = einheiten(&ord, "Last", "m", None);
    assert!(matches!(r, Befehlsergebnis::Abgelehnt { .. }), "{r:?}");
    assert!(text(&ord).contains("sketch Last [m, N/m]"));
}
