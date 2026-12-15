//! Eigene Bibliotheken über `wirknetz.toml` (Standardbibliothek S3): Die Projektdatei liest
//! sich mit Stellen, `import "@name/…"` rechnet, Dateien einer Bibliothek sind
//! schreibgeschützt, Änderungen in der Bibliothek und an der Projektdatei kommen an, und
//! Eintragen erhält Kommentare.
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use protokoll::{
    Bibliotheksname, DateiPfad, Eintrag, Frage, Gesetzt, GroesseName, ModellName, Projektdatei,
    Rolle, SetzAnfrage,
};
use wirknetz_sprache::{Sprache, mit};

/// Ein frischer Ordner unter dem Temp-Verzeichnis mit einem Projekt `projekt/` darin;
/// wird am Ende entfernt.
struct Platz(PathBuf);

impl Platz {
    fn neu(dateien: &[(&str, &str)]) -> Self {
        static ZAEHLER: AtomicUsize = AtomicUsize::new(0);
        let pfad = std::env::temp_dir().join(format!(
            "wirknetz-bibliotheken-{}-{}",
            std::process::id(),
            ZAEHLER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&pfad);
        std::fs::create_dir_all(pfad.join("projekt")).unwrap();
        let platz = Self(pfad);
        for (name, text) in dateien {
            platz.schreibe(name, text);
        }
        platz
    }

    fn schreibe(&self, name: &str, text: &str) {
        let ziel = self.0.join(name);
        std::fs::create_dir_all(ziel.parent().unwrap()).unwrap();
        std::fs::write(ziel, text).unwrap();
    }

    fn projekt(&self) -> PathBuf {
        self.0.join("projekt")
    }
}

impl Drop for Platz {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const DOPPEL: &str = "\
component Doppel
    port a [m] 0.. \"ein\"
    port b [m] 0.. \"aus\"
    block B: b = 2*a
end
";

const HAUPT: &str = "\
import \"@werk/doppel.wn\": Doppel
quantity x [m] 0.. \"ein\"
quantity y [m] 0.. \"aus\"
part d: Doppel (a = x, b = y)
";

fn frage() -> Frage {
    Frage {
        modell: ModellName::neu("haupt"),
        groessen: vec![
            Eintrag {
                groesse: GroesseName::neu("x"),
                rolle: Rolle::Bekannt("3[m]".into()),
            },
            Eintrag {
                groesse: GroesseName::neu("y"),
                rolle: Rolle::Gesucht,
            },
        ],
        nachweise: vec![],
        start: None,
        zusatz: vec![],
        wahlen: vec![],
        bereiche: Vec::new(),
        streuungen: Vec::new(),
        konstanten: Vec::new(),
        spanne: None,
        achsen: Vec::new(),
    }
}

fn y(o: &dienst::Ordner) -> Option<f64> {
    Some(o.bestand().frage(&frage()).ok()?.mit_zahl().next()?.wert)
}

fn deute(text: &str, wurzel: &Path) -> Projektdatei {
    mit(Sprache::De, || {
        wirknetz_platte::deute(text, wurzel)
            .datei
            .in_sprache(Sprache::De)
            .clone()
    })
}

fn eigene_fehler(o: &dienst::Ordner, datei: &str) -> usize {
    o.bestand()
        .dateiliste()
        .dateien
        .iter()
        .find(|d| d.pfad.als_str() == datei)
        .map_or(usize::MAX, |d| d.eigene_fehler)
}

#[test]
fn projektdatei_liest_sich_mit_stellen() {
    let platz = Platz::neu(&[("werk/doppel.wn", DOPPEL)]);
    let wurzel = platz.projekt();

    let gut = deute(
        "# Kommentar\n[libraries]\nwerk = { path = \"../werk\" }\n",
        &wurzel,
    );
    assert!(gut.meldungen.is_empty(), "{:?}", gut.meldungen);
    assert_eq!(gut.bibliotheken.len(), 1);
    assert_eq!(gut.bibliotheken[0].name.als_str(), "werk");
    // `\` trennt wie `/` (Windows).
    let rueck = deute("[libraries]\nwerk = { path = \"..\\\\werk\" }\n", &wurzel);
    assert!(rueck.meldungen.is_empty(), "{:?}", rueck.meldungen);

    // Syntaxfehler mit Stelle; nichts gilt.
    let kaputt = deute("[libraries]\nwerk = { path = \"../werk\" \n", &wurzel);
    assert_eq!(kaputt.meldungen.len(), 1);
    assert_eq!(kaputt.meldungen[0].stelle.zeile, 2);
    assert!(kaputt.bibliotheken.is_empty());

    // Jede Regel eine Meldung an ihrer Zeile; der gültige Eintrag gilt trotzdem.
    let text = "[libraries]\n\
                std = { path = \"../werk\" }\n\
                fehlt = { path = \"../gibtsnicht\" }\n\
                fern = { git = \"https://example.org/x\", rev = \"1\" }\n\
                werk = { path = \"../werk\" }\n\
                seltsam = { path = \"../werk\", farbe = \"rot\" }\n\
                [sonst]\n";
    let d = deute(text, &wurzel);
    let zeilen: Vec<usize> = d.meldungen.iter().map(|m| m.stelle.zeile).collect();
    assert_eq!(zeilen, [7, 2, 3, 4, 6], "{:?}", d.meldungen);
    assert!(d.meldungen[1].satz.contains("std"));
    assert!(d.meldungen[2].satz.contains("gibtsnicht"));
    assert!(d.meldungen[3].satz.contains("später"));
    assert_eq!(d.meldungen[1].stelle.spalte, 1);
    assert_eq!(d.meldungen[1].stelle.laenge, 3);
    let namen: Vec<&str> = d.bibliotheken.iter().map(|b| b.name.als_str()).collect();
    assert_eq!(namen, ["werk"]);
    let fehlerhaft: Vec<&str> = d.fehlerhaft.iter().map(Bibliotheksname::als_str).collect();
    assert_eq!(fehlerhaft, ["fehlt", "fern", "seltsam"]);
}

#[test]
fn import_aus_eigener_bibliothek_rechnet_und_ist_schreibgeschuetzt() {
    let platz = Platz::neu(&[
        ("werk/doppel.wn", DOPPEL),
        ("projekt/haupt.wn", HAUPT),
        (
            "projekt/wirknetz.toml",
            "[libraries]\nwerk = { path = \"../werk\" }\n",
        ),
    ]);
    let o = wirknetz_platte::lade_ordner(&platz.projekt()).unwrap();
    assert_eq!(eigene_fehler(&o, "haupt.wn"), 0);
    assert!((y(&o).unwrap() - 6.0).abs() < 1e-12);
    assert_eq!(o.bestand().projekt().bibliotheken.len(), 1);

    let g = o
        .setze(&SetzAnfrage {
            datei: DateiPfad::neu("@werk/doppel.wn").unwrap(),
            stand: o.stand(),
            text: DOPPEL.replace("2*a", "3*a"),
        })
        .unwrap();
    assert!(matches!(g, Gesetzt::NurLesen));
    assert_eq!(
        std::fs::read_to_string(platz.0.join("werk/doppel.wn")).unwrap(),
        DOPPEL
    );
}

#[test]
fn aenderungen_in_bibliothek_und_projektdatei_kommen_an() {
    let platz = Platz::neu(&[("werk/doppel.wn", DOPPEL), ("projekt/haupt.wn", HAUPT)]);
    let wurzel = platz.projekt();
    let o = wirknetz_platte::lade_ordner(&wurzel).unwrap();
    // Ohne Eintrag kennt das Projekt `@werk` nicht.
    assert!(eigene_fehler(&o, "haupt.wn") > 0);
    assert_eq!(o.bestand().unbekannte_bibliotheken(), ["werk"]);

    // Eintragen (die Datei entsteht), abgleichen: rechnet.
    let werk = Bibliotheksname::neu("werk").unwrap();
    wirknetz_platte::trage_ein(&wurzel, &werk, &platz.0.join("werk")).unwrap();
    let toml = std::fs::read_to_string(wurzel.join("wirknetz.toml")).unwrap();
    assert!(toml.contains("werk = { path = \"../werk\" }"), "{toml}");
    assert!(wirknetz_platte::gleiche_ab(&o, &wurzel));
    assert_eq!(eigene_fehler(&o, "haupt.wn"), 0);
    assert!(o.bestand().unbekannte_bibliotheken().is_empty());
    assert!((y(&o).unwrap() - 6.0).abs() < 1e-12);

    // Eine Änderung in der Bibliothek kommt an.
    platz.schreibe("werk/doppel.wn", &DOPPEL.replace("2*a", "5*a"));
    assert!(wirknetz_platte::gleiche_ab(&o, &wurzel));
    assert!((y(&o).unwrap() - 15.0).abs() < 1e-12);

    // Eine Bibliothek darf eine andere nur nutzen, wenn das Projekt sie nennt.
    platz.schreibe(
        "werk/doppel.wn",
        &format!("import \"@hilfe/h.wn\": H\n{DOPPEL}"),
    );
    platz.schreibe("hilfe/h.wn", "component H\n    port c [m] 0.. \"c\"\nend\n");
    assert!(wirknetz_platte::gleiche_ab(&o, &wurzel));
    assert!(eigene_fehler(&o, "@werk/doppel.wn") > 0);
    wirknetz_platte::trage_ein(
        &wurzel,
        &Bibliotheksname::neu("hilfe").unwrap(),
        &platz.0.join("hilfe"),
    )
    .unwrap();
    assert!(wirknetz_platte::gleiche_ab(&o, &wurzel));
    assert_eq!(eigene_fehler(&o, "@werk/doppel.wn"), 0);

    // Austragen: Die Dateien verschwinden aus dem Bestand, nicht von der Platte.
    wirknetz_platte::trage_aus(&wurzel, &werk).unwrap();
    assert!(wirknetz_platte::gleiche_ab(&o, &wurzel));
    assert!(
        !o.bestand()
            .pfade()
            .iter()
            .any(|p| p.bibliothek() == Some("werk"))
    );
    assert!(eigene_fehler(&o, "haupt.wn") > 0);
    assert_eq!(o.bestand().unbekannte_bibliotheken(), ["werk"]);
    assert!(platz.0.join("werk/doppel.wn").is_file());

    // Eingetragen, aber der Ordner fehlt: nicht „nicht eingetragen“, die Projektdatei meldet.
    wirknetz_platte::trage_ein(&wurzel, &werk, &platz.0.join("werk")).unwrap();
    std::fs::rename(platz.0.join("werk"), platz.0.join("werk_weg")).unwrap();
    assert!(wirknetz_platte::gleiche_ab(&o, &wurzel));
    assert!(o.bestand().unbekannte_bibliotheken().is_empty());
    assert!(!o.bestand().projekt().meldungen.is_empty());

    // Eine kaputte Projektdatei meldet sich und verhindert nichts.
    platz.schreibe("projekt/wirknetz.toml", "[libraries\n");
    assert!(wirknetz_platte::gleiche_ab(&o, &wurzel));
    let projekt = o.bestand().projekt().clone();
    assert_eq!(projekt.meldungen.len(), 1);
    assert_eq!(projekt.meldungen[0].stelle.zeile, 1);
    assert!(o.bestand().kennt(&ModellName::neu("haupt")));
}

#[test]
fn eintragen_erhaelt_kommentare_und_schreibt_den_pfad_passend() {
    let platz = Platz::neu(&[
        (
            "projekt/wirknetz.toml",
            "# Meine Bibliotheken\n[libraries]\n# die alte\nalt = { path = \"../alt\" } # bleibt\n",
        ),
        ("projekt/innen/x.wn", ""),
        ("alt/a.wn", ""),
        ("werk/doppel.wn", DOPPEL),
    ]);
    let wurzel = platz.projekt();
    let neu = Bibliotheksname::neu("werk").unwrap();
    wirknetz_platte::trage_ein(&wurzel, &neu, &platz.0.join("werk")).unwrap();
    let text = std::fs::read_to_string(wurzel.join("wirknetz.toml")).unwrap();
    assert!(
        text.starts_with(
            "# Meine Bibliotheken\n[libraries]\n# die alte\nalt = { path = \"../alt\" } # bleibt\n"
        ),
        "{text}"
    );
    assert!(text.contains("werk = { path = \"../werk\" }"), "{text}");

    // Unter dem Projekt relativ, sonst absolut.
    assert_eq!(
        wirknetz_platte::eintragspfad(&wurzel, &wurzel.join("innen")),
        "innen"
    );
    let fern = std::env::temp_dir();
    let geschrieben = wirknetz_platte::eintragspfad(&wurzel, &fern);
    assert!(!geschrieben.starts_with(".."), "{geschrieben}");

    // Ein Bibliotheksordner im Projekt zählt nur unter `@name/…`.
    wirknetz_platte::trage_ein(
        &wurzel,
        &Bibliotheksname::neu("innen").unwrap(),
        &wurzel.join("innen"),
    )
    .unwrap();
    let o = wirknetz_platte::lade_ordner(&wurzel).unwrap();
    let pfade: Vec<String> = o
        .bestand()
        .pfade()
        .iter()
        .filter(|p| p.bibliothek() != Some("std"))
        .map(|p| p.als_str().to_owned())
        .collect();
    assert_eq!(pfade, ["@alt/a.wn", "@innen/x.wn", "@werk/doppel.wn"]);
}
