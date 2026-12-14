//! Der Modellordner auf der Platte (M18 A3): lesen, schreiben über eine Zwischendatei,
//! beobachten. Genutzt von der Desktop-App (`app`); braucht
//! keine Laufzeit für `async`, die Beobachtung entprellt auf einem eigenen Faden.

#![forbid(unsafe_code)]

/// Wählt den Text in der Sprache des Fadens: `t!("Ordner", "Folder")`.
macro_rules! t {
    ($de:expr, $en:expr $(,)?) => {
        wirknetz_sprache::de_en!(wirknetz_sprache::jetzt(); $de, $en)
    };
}

mod projekt;

pub use projekt::{
    Projektlage, deute, eintragspfad, lies_projekt, loese_auf, projektdatei, trage_aus, trage_ein,
};

use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use dienst::{Ablage, Bestand, Ordner, Quelle};
use notify::{RecursiveMode, Watcher as _};
use protokoll::{Bibliotheksname, DateiPfad};

/// Wie lange nach dem letzten Ereignis gewartet wird, bevor der Ordner abgeglichen wird:
/// Editoren schreiben oft in mehreren Schritten.
const ENTPRELLEN: Duration = Duration::from_millis(150);

/// Liest alle `.wn` des Modellordners, auch in Unterordnern (versteckte Ordner und
/// Dateien ausgenommen), und die der Bibliotheken aus `wirknetz.toml` unter `@name/…`.
/// Eine unlesbare Datei wird als solche geführt.
///
/// # Errors
/// Nur wenn der Ordner selbst nicht lesbar ist.
pub fn lies_ordner(wurzel: &Path) -> std::io::Result<Vec<(DateiPfad, Quelle)>> {
    let orte = Dateiorte::neu(wurzel, &lies_projekt(wurzel));
    Ok(orte
        .alle_pfade()?
        .into_iter()
        .filter_map(|p| {
            let quelle = lies_datei(&orte.ort(&p)?);
            Some((p, quelle))
        })
        .collect())
}

/// Wo die Dateien des Bestands auf der Platte liegen: im Modellordner, oder unter
/// `@name/…` im Ordner einer Bibliothek aus `wirknetz.toml`.
struct Dateiorte {
    wurzel: PathBuf,
    bibliotheken: Vec<(Bibliotheksname, PathBuf)>,
}

impl Dateiorte {
    fn neu(wurzel: &Path, lage: &Projektlage) -> Self {
        Self {
            wurzel: wurzel.to_path_buf(),
            bibliotheken: lage.ordner.clone(),
        }
    }

    /// Die Datei auf der Platte; `None` für die eingebettete Standardbibliothek und eine
    /// Bibliothek, die die Projektdatei nicht (mehr) nennt.
    fn ort(&self, pfad: &DateiPfad) -> Option<PathBuf> {
        let mut ziel = match pfad.bibliothek() {
            None => self.wurzel.clone(),
            Some(name) => self
                .bibliotheken
                .iter()
                .find(|(n, _)| n.als_str() == name)?
                .1
                .clone(),
        };
        ziel.extend(pfad.in_bibliothek().split('/'));
        Some(ziel)
    }

    /// Bibliotheksordner, die im Modellordner liegen: Ihre Dateien zählen nur unter
    /// `@name/…`.
    fn ausgenommen(&self) -> Vec<PathBuf> {
        let wurzel = echt(&self.wurzel);
        self.bibliotheken
            .iter()
            .map(|(_, o)| echt(o))
            .filter(|o| o.starts_with(&wurzel) && *o != wurzel)
            .collect()
    }

    /// Die Pfade aller `.wn` des Modellordners und der Bibliotheken, sortiert. Eine
    /// unlesbare Bibliothek fehlt einfach.
    ///
    /// # Errors
    /// Nur wenn der Modellordner selbst nicht lesbar ist.
    fn alle_pfade(&self) -> std::io::Result<Vec<DateiPfad>> {
        let mut pfade = lies_ordner_pfade(&self.wurzel, &self.ausgenommen())?;
        for (name, ordner) in &self.bibliotheken {
            let Ok(dateien) = lies_ordner_pfade(ordner, &[]) else {
                continue;
            };
            pfade.extend(
                dateien
                    .iter()
                    .filter_map(|d| DateiPfad::neu(&format!("@{name}/{d}")).ok()),
            );
        }
        pfade.sort();
        Ok(pfade)
    }
}

/// Der Pfad ohne Verweise und `..`, wenn er sich auflösen lässt.
fn echt(pfad: &Path) -> PathBuf {
    std::fs::canonicalize(pfad).unwrap_or_else(|_| pfad.to_path_buf())
}

/// Die Pfade aller `.wn` unter `wurzel`, sortiert; Ordner in `ausgenommen` (aufgelöst)
/// und Ordner, die mit `@` beginnen (das ist der Platz der Bibliotheken), nicht.
fn lies_ordner_pfade(wurzel: &Path, ausgenommen: &[PathBuf]) -> std::io::Result<Vec<DateiPfad>> {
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
                let versteckt = relativ
                    .rsplit('/')
                    .next()
                    .is_some_and(|n| n.starts_with('.') || n.starts_with('@'));
                if !versteckt && (ausgenommen.is_empty() || !ausgenommen.contains(&echt(&pfad))) {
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
    let lage = lies_projekt(wurzel);
    let bestand = Bestand::aus_dateien(lies_ordner(wurzel)?).mit_projekt(lage.datei);
    Ok(Ordner::aus_bestand(
        bestand,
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

    fn benenne_um(&self, von: &DateiPfad, nach: &DateiPfad) -> std::io::Result<()> {
        let (quelle, ziel) = (self.pfad(von), self.pfad(nach));
        // Nur Groß- und Kleinschreibung anders: Auf Windows und macOS ist das dieselbe
        // Datei, `exists` sagt dann ja; umbenennen geht trotzdem.
        let nur_schreibweise = von.als_str().to_lowercase() == nach.als_str().to_lowercase();
        if ziel.exists() && !nur_schreibweise {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                t!("Die Datei gibt es schon", "The file already exists"),
            ));
        }
        if let Some(ordner) = ziel.parent() {
            std::fs::create_dir_all(ordner)?;
        }
        std::fs::rename(&quelle, &ziel)?;
        // Ein Unterordner, den das Verschieben geleert hat, geht mit (bestes Bemühen:
        // `remove_dir` nimmt nur leere Ordner).
        let mut ordner = quelle.parent();
        while let Some(o) = ordner.filter(|o| *o != self.wurzel && o.starts_with(&self.wurzel)) {
            if std::fs::remove_dir(o).is_err() {
                break;
            }
            ordner = o.parent();
        }
        Ok(())
    }
}

/// Gleicht den Ordner mit der Platte ab: erst die Projektdatei `wirknetz.toml`, dann jede
/// Datei des Modellordners und der Bibliotheken. Eine Datei, deren Text sich geändert hat,
/// wird wie ein gesetzter Text aufgenommen, verschwundene fallen weg (auch alle einer
/// Bibliothek, die die Projektdatei nicht mehr nennt). Das Echo eigener Schreibvorgänge
/// ändert nichts. Jede Datei wird erst unter der Sperre des Ordners gelesen, damit ein
/// gleichzeitiges Setzen nicht von einem älteren Text überholt wird. Gibt zurück, ob sich
/// der Stand geändert hat.
pub fn gleiche_ab(ordner: &Ordner, wurzel: &Path) -> bool {
    gleiche_ab_mit(ordner, wurzel, lies_projekt(wurzel))
}

fn gleiche_ab_mit(ordner: &Ordner, wurzel: &Path, lage: Projektlage) -> bool {
    let orte = Dateiorte::neu(wurzel, &lage);
    let Ok(dateien) = orte.alle_pfade() else {
        return false;
    };
    let mut geaendert = ordner.setze_projekt(lage.datei).is_some();
    let mut alle: BTreeSet<DateiPfad> = dateien.into_iter().collect();
    alle.extend(ordner.bestand().pfade());
    for pfad in alle {
        let ziel = orte.ort(&pfad);
        if ziel.is_none() && pfad.bibliothek() == Some(protokoll::STD_NAME) {
            continue;
        }
        geaendert |= ordner
            .von_aussen_mit(&pfad, || {
                ziel.filter(|z| z.is_file()).map(|z| lies_datei(&z))
            })
            .is_some();
    }
    geaendert
}

/// Eine laufende Beobachtung des Modellordners. Fällt sie weg, endet die Beobachtung und
/// mit ihr der Faden, der entprellt und abgleicht.
pub struct Beobachtung {
    _beobachter: Arc<Mutex<Beobachter>>,
}

/// Der Beobachter und die Ordner der Bibliotheken, die er außer dem Modellordner sieht.
struct Beobachter {
    wache: notify::RecommendedWatcher,
    bibliotheken: Vec<PathBuf>,
}

impl Beobachter {
    /// Beobachtet genau die Ordner der Bibliotheken in `lage`, die nicht schon im
    /// Modellordner liegen. Ein Ordner, der sich nicht beobachten lässt, bleibt ohne.
    fn folge(&mut self, wurzel: &Path, lage: &Projektlage) {
        let wurzel = echt(wurzel);
        let neu: Vec<PathBuf> = lage
            .ordner
            .iter()
            .map(|(_, o)| echt(o))
            .filter(|o| !o.starts_with(&wurzel))
            .collect();
        for alt in self.bibliotheken.iter().filter(|o| !neu.contains(o)) {
            let _ = self.wache.unwatch(alt);
        }
        let mut beobachtet = Vec::new();
        for o in neu {
            if self.bibliotheken.contains(&o)
                || self.wache.watch(&o, RecursiveMode::Recursive).is_ok()
            {
                beobachtet.push(o);
            }
        }
        self.bibliotheken = beobachtet;
    }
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
    let mut beobachter = Beobachter {
        wache: beobachter,
        bibliotheken: Vec::new(),
    };
    beobachter.folge(&wurzel, &lies_projekt(&wurzel));
    let beobachter = Arc::new(Mutex::new(beobachter));
    let schwach: Weak<Mutex<Beobachter>> = Arc::downgrade(&beobachter);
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
                let lage = lies_projekt(&wurzel);
                match schwach.upgrade() {
                    Some(b) => b
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .folge(&wurzel, &lage),
                    None => return,
                }
                if gleiche_ab_mit(&ordner, &wurzel, lage) {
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
