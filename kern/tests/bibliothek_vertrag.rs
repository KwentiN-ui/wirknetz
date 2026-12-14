//! Vertrag der Standardbibliothek (`bibliothek/` an der Wurzel, in der App unter `@std/`):
//! Jede Datei liest sich ohne Fehler und ohne Hinweis (außer leisen), jede gespeicherte
//! Frage rechnet, jeder Baustein und jede seiner Größen hat eine Beschreibung in beiden
//! Sprachen, jede Größe eine Einheit, und ein Symbol nennt alle Anschlüsse. Läuft nur,
//! wenn sich `bibliothek/` oder der Kern ändert (Pfadfilter der CI).

#![expect(clippy::unwrap_used, reason = "Test: Abbruch bei verletzter Annahme")]

use std::collections::BTreeMap;
use std::path::Path;

use wirknetz_kern::mehrsprachig::{Beschreibung, Sprache, ueber_baustein};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::Datei;
use wirknetz_kern::{Ort, STD, Struktur};

/// Alle `.wn` unter `ordner`, mit dem Pfad unter `@std/`.
fn sammle(wurzel: &Path, ordner: &Path, dateien: &mut BTreeMap<String, String>) {
    for eintrag in std::fs::read_dir(ordner).unwrap() {
        let pfad = eintrag.unwrap().path();
        if pfad.is_dir() {
            sammle(wurzel, &pfad, dateien);
        } else if pfad.extension().is_some_and(|e| e == "wn") {
            let relativ: Vec<String> = pfad
                .strip_prefix(wurzel)
                .unwrap()
                .components()
                .map(|c| c.as_os_str().to_str().unwrap().to_owned())
                .collect();
            dateien.insert(
                format!("{STD}{}", relativ.join("/")),
                std::fs::read_to_string(&pfad).unwrap(),
            );
        }
    }
}

fn bibliothek() -> BTreeMap<String, String> {
    let wurzel = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bibliothek");
    let mut dateien = BTreeMap::new();
    sammle(&wurzel, &wurzel, &mut dateien);
    dateien
}

fn beide(b: Option<&Beschreibung>) -> bool {
    b.is_some_and(|b| matches!(b, Beschreibung::Je(_)) && Sprache::ALLE.iter().all(|s| b.hat(*s)))
}

#[test]
fn standardbibliothek_haelt_ihren_vertrag() {
    let dateien = bibliothek();
    assert!(!dateien.is_empty(), "bibliothek/ ist leer");
    let mut fehler: Vec<String> = Vec::new();
    for (pfad, text) in &dateien {
        let mut melde = |satz: String| fehler.push(format!("{pfad}: {satz}"));
        let gelesen = Quelltext::lies_in(pfad, text, &dateien).modell();
        for f in &gelesen.fehler {
            melde(format!("Fehler Zeile {}: {}", f.stelle.zeile, f.ursache));
        }
        for h in gelesen.hinweise.iter().filter(|h| !h.ursache.ist_leise()) {
            melde(format!("Hinweis Zeile {}: {}", h.stelle.zeile, h.ursache));
        }
        let Some(modell) = gelesen.modell else {
            continue;
        };
        for (_, b) in modell.bausteine().iter() {
            if b.datei() != Datei::HAUPT {
                continue;
            }
            let name = b.name();
            if !beide(ueber_baustein(text, name).as_ref()) {
                melde(format!(
                    "Baustein {name}: Beschreibung `# de:`/`# en:` fehlt"
                ));
            }
            for (_, g) in b.groessen() {
                if g.einheit().trim().is_empty() {
                    melde(format!("{name}.{}: keine Einheit", g.name()));
                }
                if !beide(g.beschreibungen()) {
                    melde(format!(
                        "{name}.{}: Beschreibung `de \"…\" en \"…\"` fehlt",
                        g.name()
                    ));
                }
            }
            let symbol = b.symbol();
            if !symbol.formen().is_empty() {
                for (id, g) in b.anschluesse() {
                    if symbol.platz(id).is_none() {
                        melde(format!("{name}: Symbol ohne Anschluss {}", g.name()));
                    }
                }
            }
        }
        for frage in modell.fragen() {
            let Some(stellung) = frage.stellung() else {
                melde(format!("Frage {}: nicht stellbar", frage.name()));
                continue;
            };
            if !stellung.bereiche().is_empty() {
                continue;
            }
            // Mit `span` rechnet die Frage am zeitlichen Modell, sonst am stationären.
            let struktur = Struktur::neu(stellung.modell(&modell));
            let ergebnis = struktur
                .pruefe(stellung.frage())
                .map_err(|f| format!("{f:?}"))
                .and_then(|g| {
                    Ort::neu(&g, stellung.belegung())
                        .map_err(|f| format!("{f:?}"))?
                        .loese()
                        .map(|_| ())
                        .map_err(|f| format!("{f:?}"))
                });
            if let Err(f) = ergebnis {
                melde(format!("Frage {}: rechnet nicht: {f}", frage.name()));
            }
        }
    }
    assert!(fehler.is_empty(), "\n{}", fehler.join("\n"));
}
