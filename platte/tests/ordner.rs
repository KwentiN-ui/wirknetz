//! Der Modellordner auf der Platte (M18 A3): Schreiben über die Zwischendatei, Änderung von
//! außen über die Beobachtung, Frage auf dem neuen Text. Diesen Weg geht die App beim
//! Öffnen eines Projekts (`app::projekt::oeffne`).
#![expect(
    clippy::unwrap_used,
    reason = "Tests dürfen bei verletzter Annahme abbrechen"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use protokoll::{
    AnlegeAnfrage, DateiPfad, Eintrag, Frage, Gesetzt, GroesseName, ModellName, Rolle, SetzAnfrage,
};

/// Ein frischer Ordner unter dem Temp-Verzeichnis; wird am Ende entfernt.
struct Ordnerplatz(PathBuf);

impl Ordnerplatz {
    fn neu(dateien: &[(&str, &str)]) -> Self {
        static ZAEHLER: AtomicUsize = AtomicUsize::new(0);
        let pfad = std::env::temp_dir().join(format!(
            "wirknetz-ordner-{}-{}",
            std::process::id(),
            ZAEHLER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&pfad);
        std::fs::create_dir_all(&pfad).unwrap();
        for (name, text) in dateien {
            let ziel = pfad.join(name);
            std::fs::create_dir_all(ziel.parent().unwrap()).unwrap();
            std::fs::write(ziel, text).unwrap();
        }
        Self(pfad)
    }

    fn zwischendateien(&self) -> Vec<String> {
        let mut gefunden = Vec::new();
        let mut offen = vec![self.0.clone()];
        while let Some(o) = offen.pop() {
            for e in std::fs::read_dir(o).unwrap().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if e.path().is_dir() {
                    offen.push(e.path());
                } else if name.ends_with(".schreiben") {
                    gefunden.push(name);
                }
            }
        }
        gefunden
    }
}

impl Drop for Ordnerplatz {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const KLEIN: &str = "quantity a [m] 0..\r\nquantity b [m] 0..\r\n\tblock B: b = 2*a\r\n";

fn frage() -> Frage {
    Frage {
        modell: ModellName::neu("klein"),
        groessen: vec![
            Eintrag {
                groesse: GroesseName::neu("a"),
                rolle: Rolle::Bekannt("3".into()),
            },
            Eintrag {
                groesse: GroesseName::neu("b"),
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

fn b(o: &dienst::Ordner) -> f64 {
    o.bestand()
        .frage(&frage())
        .unwrap()
        .mit_zahl()
        .next()
        .unwrap()
        .wert
}

#[test]
fn setzen_schreibt_genau_den_text_ueber_die_zwischendatei() {
    let platz = Ordnerplatz::neu(&[("klein.wn", KLEIN), ("lib/leer.wn", "")]);
    let o = wirknetz_platte::lade_ordner(&platz.0).unwrap();
    let liste = o.bestand().dateiliste();
    // Ohne die eingebettete Standardbibliothek (`@std/…`).
    let pfade: Vec<&str> = liste
        .dateien
        .iter()
        .filter(|e| e.pfad.bibliothek().is_none())
        .map(|e| e.pfad.als_str())
        .collect();
    assert_eq!(pfade, ["klein.wn", "lib/leer.wn"]);
    let neu = KLEIN.replace("2*a", "4*a");
    let g = o
        .setze(&SetzAnfrage {
            datei: DateiPfad::neu("klein.wn").unwrap(),
            stand: o.stand(),
            text: neu.clone(),
        })
        .unwrap();
    assert!(matches!(g, Gesetzt::Gespeichert { .. }));
    // Zeilenenden und Tabulatoren bleiben, wie sie getippt sind.
    assert_eq!(
        std::fs::read_to_string(platz.0.join("klein.wn")).unwrap(),
        neu
    );
    assert!(platz.zwischendateien().is_empty());
    assert!((b(&o) - 12.0).abs() < 1e-12);

    // Anlegen auch in einem neuen Unterordner.
    o.lege_an(&AnlegeAnfrage {
        pfad: "neu/ordner/x.wn".into(),
    })
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(platz.0.join("neu/ordner/x.wn")).unwrap(),
        ""
    );
}

#[test]
fn abgebrochenes_schreiben_laesst_die_datei_wie_sie_war() {
    let platz = Ordnerplatz::neu(&[("klein.wn", KLEIN)]);
    // Das Umbenennen scheitert (das Ziel ist ein Ordner mit Inhalt): kein halber Inhalt,
    // keine Zwischendatei bleibt liegen.
    let ziel = platz.0.join("ordner.wn");
    std::fs::create_dir_all(ziel.join("drin")).unwrap();
    assert!(wirknetz_platte::schreibe_ueber_zwischendatei(&ziel, "quantity x [m]\n").is_err());
    assert!(ziel.is_dir());
    assert!(platz.zwischendateien().is_empty());
    // Ein fehlender Ordner: ebenso nichts geschrieben.
    let fehlt = platz.0.join("fehlt/x.wn");
    assert!(wirknetz_platte::schreibe_ueber_zwischendatei(&fehlt, "x").is_err());
    assert!(!fehlt.exists());
    assert_eq!(
        std::fs::read_to_string(platz.0.join("klein.wn")).unwrap(),
        KLEIN
    );
}

#[test]
fn abgleich_nimmt_aenderungen_von_aussen_auf() {
    let platz = Ordnerplatz::neu(&[("klein.wn", KLEIN)]);
    let o = wirknetz_platte::lade_ordner(&platz.0).unwrap();
    let vorher = o.stand();
    assert!(
        !wirknetz_platte::gleiche_ab(&o, &platz.0),
        "nichts geändert"
    );
    std::fs::write(platz.0.join("klein.wn"), KLEIN.replace("2*a", "5*a")).unwrap();
    std::fs::write(platz.0.join("dazu.wn"), "quantity z [m] 0..\n").unwrap();
    assert!(wirknetz_platte::gleiche_ab(&o, &platz.0));
    assert!(o.stand() > vorher);
    assert!((b(&o) - 15.0).abs() < 1e-12);
    assert!(o.bestand().kennt(&ModellName::neu("dazu")));
    std::fs::remove_file(platz.0.join("dazu.wn")).unwrap();
    assert!(wirknetz_platte::gleiche_ab(&o, &platz.0));
    assert!(!o.bestand().kennt(&ModellName::neu("dazu")));
}

#[test]
fn umbenennen_verschiebt_auf_der_platte_und_raeumt_leere_ordner() {
    let platz = Ordnerplatz::neu(&[
        ("alt/klein.wn", KLEIN),
        ("nutzer.wn", "import \"alt/klein.wn\": *\n"),
    ]);
    let o = wirknetz_platte::lade_ordner(&platz.0).unwrap();
    let u = o
        .benenne_um(&protokoll::UmbenennAnfrage {
            datei: DateiPfad::neu("alt/klein.wn").unwrap(),
            nach: "neu/tief/Klein".to_owned(),
            stand: o.stand(),
        })
        .unwrap();
    assert_eq!(u.pfad.als_str(), "neu/tief/Klein.wn");
    assert_eq!(
        std::fs::read_to_string(platz.0.join("neu/tief/Klein.wn")).unwrap(),
        KLEIN
    );
    assert!(
        !platz.0.join("alt").exists(),
        "geleerter Ordner bleibt nicht"
    );
    assert_eq!(
        std::fs::read_to_string(platz.0.join("nutzer.wn")).unwrap(),
        "import \"neu/tief/Klein.wn\": *\n"
    );
    // Nur die Schreibweise anders: geht auch dort, wo das dieselbe Datei ist.
    o.benenne_um(&protokoll::UmbenennAnfrage {
        datei: u.pfad,
        nach: "neu/tief/klein.wn".to_owned(),
        stand: o.stand(),
    })
    .unwrap();
    assert!(platz.0.join("neu/tief/klein.wn").is_file());
    // Das Echo auf der Platte ändert nichts mehr.
    assert!(!wirknetz_platte::gleiche_ab(&o, &platz.0));
    assert!(platz.zwischendateien().is_empty());
}

/// Wartet, bis `bedingung` gilt, höchstens fünf Sekunden.
fn warte(bedingung: impl Fn() -> bool) -> bool {
    let beginn = Instant::now();
    while beginn.elapsed() < Duration::from_secs(5) {
        if bedingung() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn beobachtung_hebt_den_stand_und_die_frage_rechnet_neu() {
    let platz = Ordnerplatz::neu(&[("klein.wn", KLEIN)]);
    let o = Arc::new(wirknetz_platte::lade_ordner(&platz.0).unwrap());
    let _beobachter = wirknetz_platte::beobachte(Arc::clone(&o), platz.0.clone(), || {}).unwrap();
    let vorher = o.stand();
    // Echo des eigenen Schreibens hebt den Stand nur einmal.
    let g = o
        .setze(&SetzAnfrage {
            datei: DateiPfad::neu("klein.wn").unwrap(),
            stand: vorher,
            text: KLEIN.replace("2*a", "3*a"),
        })
        .unwrap();
    let Gesetzt::Gespeichert { stand: gesetzt, .. } = g else {
        panic!("{g:?}");
    };
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(o.stand(), gesetzt, "Echo des eigenen Schreibens");

    std::fs::write(platz.0.join("klein.wn"), KLEIN.replace("2*a", "6*a")).unwrap();
    assert!(warte(|| o.stand() > gesetzt), "Stand nicht gestiegen");
    assert!((b(&o) - 18.0).abs() < 1e-12);
    // Mit Fehler von außen: Text übernommen, gerechnet auf dem letzten guten Stand.
    let s = o.stand();
    std::fs::write(platz.0.join("klein.wn"), "quantity a [m\n").unwrap();
    assert!(warte(|| o.stand() > s));
    assert!((b(&o) - 18.0).abs() < 1e-12);
    assert!(!Path::new(&platz.0).join(".klein.wn.schreiben").exists());
}
