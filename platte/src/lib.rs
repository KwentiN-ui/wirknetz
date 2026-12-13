//! Der Modellordner auf der Platte (M18 A3): lesen, schreiben über eine Zwischendatei,
//! beobachten. Geteilt von der Desktop-App (`app`) und dem alten Server (`server`); braucht
//! keine Laufzeit für `async`, die Beobachtung entprellt auf einem eigenen Faden.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use dienst::{Ablage, Ordner, Quelle};
use notify::{RecursiveMode, Watcher as _};
use protokoll::DateiPfad;

/// Wie lange nach dem letzten Ereignis gewartet wird, bevor der Ordner abgeglichen wird:
/// Editoren schreiben oft in mehreren Schritten.
const ENTPRELLEN: Duration = Duration::from_millis(150);

/// Liest alle `.wn` des Modellordners, auch in Unterordnern (versteckte Ordner und
/// Dateien ausgenommen). Eine unlesbare Datei wird als solche geführt.
///
/// # Errors
/// Nur wenn der Ordner selbst nicht lesbar ist.
pub fn lies_ordner(wurzel: &Path) -> std::io::Result<Vec<(DateiPfad, Quelle)>> {
    Ok(lies_ordner_pfade(wurzel)?
        .into_iter()
        .map(|p| {
            let mut ziel = wurzel.to_path_buf();
            ziel.extend(p.glieder());
            let quelle = lies_datei(&ziel);
            (p, quelle)
        })
        .collect())
}

/// Die Pfade aller `.wn` des Modellordners, sortiert.
fn lies_ordner_pfade(wurzel: &Path) -> std::io::Result<Vec<DateiPfad>> {
    let mut dateien = Vec::new();
    let mut offen = vec![wurzel.to_path_buf()];
    let mut erster = true;
    while let Some(ordner) = offen.pop() {
        let eintraege = match std::fs::read_dir(&ordner) {
            Ok(e) => e,
            Err(f) if erster => return Err(f),
            Err(_) => continue,
        };
        erster = false;
        for eintrag in eintraege.flatten() {
            let pfad = eintrag.path();
            let Some(relativ) = relativ(wurzel, &pfad) else {
                continue;
            };
            if eintrag.file_type().is_ok_and(|t| t.is_dir()) {
                if !relativ
                    .rsplit('/')
                    .next()
                    .is_some_and(|n| n.starts_with('.'))
                {
                    offen.push(pfad);
                }
                continue;
            }
            let Ok(datei) = DateiPfad::neu(&relativ) else {
                continue;
            };
            dateien.push(datei);
        }
    }
    dateien.sort();
    Ok(dateien)
}

/// Pfad relativ zur Wurzel mit `/`; `None` außerhalb oder nicht als UTF-8 darstellbar.
fn relativ(wurzel: &Path, pfad: &Path) -> Option<String> {
    let rest = pfad.strip_prefix(wurzel).ok()?;
    let glieder: Option<Vec<&str>> = rest.components().map(|c| c.as_os_str().to_str()).collect();
    Some(glieder?.join("/"))
}

fn lies_datei(pfad: &Path) -> Quelle {
    match std::fs::read(pfad) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Quelle::Text(text),
            Err(_) => Quelle::Unlesbar("Die Datei ist kein UTF-8-Text".to_owned()),
        },
        Err(f) => Quelle::Unlesbar(f.to_string()),
    }
}

/// Liest den Modellordner (auch Unterordner) in einen [`Ordner`], der auf die Platte
/// schreibt. Eine unlesbare Datei wird als solche geführt und verhindert das Öffnen nicht.
///
/// # Errors
/// Nur wenn das Verzeichnis selbst nicht lesbar ist.
pub fn lade_ordner(wurzel: &Path) -> std::io::Result<Ordner> {
    Ok(Ordner::neu(
        lies_ordner(wurzel)?,
        Box::new(Platte::neu(wurzel.to_path_buf())),
    ))
}

/// Die Ablage auf der Platte unter dem Modellordner.
pub struct Platte {
    wurzel: PathBuf,
}

impl Platte {
    /// Ablage unter `wurzel`.
    #[must_use]
    pub fn neu(wurzel: PathBuf) -> Self {
        Self { wurzel }
    }

    fn pfad(&self, datei: &DateiPfad) -> PathBuf {
        let mut pfad = self.wurzel.clone();
        pfad.extend(datei.glieder());
        pfad
    }
}

/// Name der Zwischendatei neben `ziel`: versteckt und ohne Endung `.wn`, damit weder der
/// Ordner noch die Beobachtung sie als Modell nehmen.
fn zwischendatei(ziel: &Path) -> PathBuf {
    let name = ziel.file_name().and_then(|n| n.to_str()).unwrap_or("datei");
    ziel.with_file_name(format!(".{name}.{}.schreiben", std::process::id()))
}

/// Schreibt `text` erst in eine Datei neben `ziel`, bringt sie auf die Platte und benennt
/// sie dann um. Bricht etwas vorher ab, bleibt `ziel` wie es war.
///
/// # Errors
/// Meldung des Betriebssystems; die Zwischendatei ist dann entfernt.
pub fn schreibe_ueber_zwischendatei(ziel: &Path, text: &str) -> std::io::Result<()> {
    let zwischen = zwischendatei(ziel);
    let ergebnis = (|| {
        let mut f = std::fs::File::create(&zwischen)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&zwischen, ziel)
    })();
    if ergebnis.is_err() {
        // Aufräumen ist bestes Bemühen; der Fehler oben ist die Auskunft.
        let _ = std::fs::remove_file(&zwischen);
    }
    ergebnis
}

impl Ablage for Platte {
    fn schreibe(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        schreibe_ueber_zwischendatei(&self.pfad(pfad), text)
    }

    fn lege_an(&self, pfad: &DateiPfad, text: &str) -> std::io::Result<()> {
        let ziel = self.pfad(pfad);
        if let Some(ordner) = ziel.parent() {
            std::fs::create_dir_all(ordner)?;
        }
        if ziel.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "Die Datei gibt es schon",
            ));
        }
        schreibe_ueber_zwischendatei(&ziel, text)
    }
}

/// Gleicht den Ordner mit der Platte ab: jede Datei, deren Text sich geändert hat, wird
/// wie ein gesetzter Text aufgenommen, verschwundene fallen weg. Das Echo eigener
/// Schreibvorgänge ändert nichts. Jede Datei wird erst unter der Sperre des Ordners gelesen,
/// damit ein gleichzeitiges Setzen nicht von einem älteren Text überholt wird. Gibt zurück,
/// ob sich der Stand geändert hat.
pub fn gleiche_ab(ordner: &Ordner, wurzel: &Path) -> bool {
    let Ok(dateien) = lies_ordner_pfade(wurzel) else {
        return false;
    };
    let mut alle: BTreeSet<DateiPfad> = dateien.into_iter().collect();
    alle.extend(ordner.bestand().pfade());
    let mut geaendert = false;
    for pfad in alle {
        let mut ziel = wurzel.to_path_buf();
        ziel.extend(pfad.glieder());
        geaendert |= ordner
            .von_aussen_mit(&pfad, || ziel.is_file().then(|| lies_datei(&ziel)))
            .is_some();
    }
    geaendert
}

/// Eine laufende Beobachtung des Modellordners. Fällt sie weg, endet die Beobachtung und
/// mit ihr der Faden, der entprellt und abgleicht.
pub struct Beobachtung {
    _beobachter: notify::RecommendedWatcher,
}

/// Beobachtet den Modellordner und gleicht ihn nach jeder Ruhe von [`ENTPRELLEN`] ab.
/// Hat sich der Stand geändert, ruft der Faden danach `geaendert` auf (die App weckt damit
/// ihre Ansicht). Die Beobachtung läuft, solange der zurückgegebene Wert lebt.
///
/// # Errors
/// Wenn das Betriebssystem keine Beobachtung erlaubt; der Ordner bleibt dann ohne.
pub fn beobachte(
    ordner: Arc<Ordner>,
    wurzel: PathBuf,
    geaendert: impl Fn() + Send + 'static,
) -> notify::Result<Beobachtung> {
    let (senden, empfangen) = mpsc::channel::<()>();
    let mut beobachter =
        notify::recommended_watcher(move |ereignis: notify::Result<notify::Event>| {
            let betrifft_modelle = match &ereignis {
                Ok(e) => e.need_rescan() || e.paths.iter().any(|p| !ist_zwischendatei(p)),
                Err(_) => true,
            };
            if betrifft_modelle {
                // Ist der Empfänger fort, endet die Beobachtung ohnehin.
                let _ = senden.send(());
            }
        })?;
    beobachter.watch(&wurzel, RecursiveMode::Recursive)?;
    // Der Faden endet, sobald der Beobachter (und mit ihm der Sender) wegfällt.
    std::thread::Builder::new()
        .name("wirknetz-beobachtung".to_owned())
        .spawn(move || {
            while empfangen.recv().is_ok() {
                // Entprellen: warten, bis ENTPRELLEN lang nichts mehr kam.
                loop {
                    match empfangen.recv_timeout(ENTPRELLEN) {
                        Ok(()) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => break,
                    }
                }
                if gleiche_ab(&ordner, &wurzel) {
                    geaendert();
                }
            }
        })
        .map_err(notify::Error::io)?;
    Ok(Beobachtung {
        _beobachter: beobachter,
    })
}

fn ist_zwischendatei(pfad: &Path) -> bool {
    pfad.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.') && n.ends_with(".schreiben"))
}
