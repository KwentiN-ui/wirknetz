//! Entwürfe über einen Neustart der App: je Projekt und Datei eine Textdatei in
//! `<Konfiguration>/wirknetz/entwuerfe/`, neben `einstellungen.txt`. Geschrieben wird über
//! eine Zwischendatei auf EINEM Faden der Reihe nach (ein älterer Text überholt nie einen
//! neueren); gelesen beim Laden einer Datei auf dem Arbeitsfaden. Ein Entwurf von der
//! Platte wird beim Öffnen nur angeboten, nie still übernommen.
//!
//! Aufbau der Datei: Kennzeile, Projektordner, Datei, Länge des gespeicherten Texts in
//! Bytes, dann gespeicherter und getippter Text hintereinander. Projektordner und Datei
//! stehen mit drin, damit ein gleicher Name (Streuwert) nie einen fremden Entwurf liefert.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock, PoisonError};

use protokoll::DateiPfad;

use super::sitzung::Entwurf;

/// Erste Zeile jeder Entwurfsdatei.
const KENNUNG: &str = "wirknetz-entwurf 1";

/// Das Verzeichnis der Entwürfe; `None`, wenn das System kein Konfigurationsverzeichnis
/// nennt.
fn verzeichnis() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("wirknetz").join("entwuerfe"))
}

/// FNV-1a über die Bytes: stabil über Versionen und Plattformen (anders als der
/// Standard-Hasher).
fn streuwert(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Dateiname des Entwurfs für `datei` im Projekt `wurzel`.
#[must_use]
pub fn dateiname(wurzel: &Path, datei: &DateiPfad) -> String {
    let w = wurzel.to_string_lossy();
    let h = streuwert(
        w.bytes()
            .chain(std::iter::once(0))
            .chain(datei.als_str().bytes()),
    );
    format!("{h:016x}.txt")
}

/// Der Inhalt der Entwurfsdatei.
#[must_use]
pub fn als_text(wurzel: &Path, datei: &DateiPfad, entwurf: &Entwurf) -> String {
    format!(
        "{KENNUNG}\n{}\n{}\n{}\n{}{}",
        wurzel.to_string_lossy(),
        datei.als_str(),
        entwurf.basis.len(),
        entwurf.basis,
        entwurf.text
    )
}

/// Liest eine Entwurfsdatei; `None`, wenn sie kaputt ist oder zu einem anderen Projekt
/// oder einer anderen Datei gehört.
#[must_use]
pub fn aus_text(text: &str, wurzel: &Path, datei: &DateiPfad) -> Option<Entwurf> {
    let mut rest = text;
    let mut zeile = || {
        let (z, r) = rest.split_once('\n')?;
        rest = r;
        Some(z)
    };
    if zeile()? != KENNUNG || zeile()? != wurzel.to_string_lossy() || zeile()? != datei.als_str() {
        return None;
    }
    let laenge: usize = zeile()?.parse().ok()?;
    let basis = rest.get(..laenge)?;
    let text = rest.get(laenge..)?;
    Some(Entwurf {
        basis: basis.to_owned(),
        text: text.to_owned(),
    })
}

/// Ein Auftrag an den Schreibfaden.
enum Auftrag {
    Schreibe(PathBuf, String),
    Loesche(PathBuf),
}

/// Der Schreibfaden, beim ersten Auftrag gestartet.
fn schreiber() -> Option<Sender<Auftrag>> {
    static SCHREIBER: OnceLock<Option<Mutex<Sender<Auftrag>>>> = OnceLock::new();
    SCHREIBER
        .get_or_init(|| {
            let (senden, empfangen) = channel::<Auftrag>();
            std::thread::Builder::new()
                .name("wirknetz-entwuerfe".to_owned())
                .spawn(move || {
                    for auftrag in empfangen {
                        let ergebnis = match auftrag {
                            Auftrag::Schreibe(ziel, text) => ziel
                                .parent()
                                .map_or(Ok(()), std::fs::create_dir_all)
                                .and_then(|()| {
                                    wirknetz_platte::schreibe_ueber_zwischendatei(&ziel, &text)
                                }),
                            Auftrag::Loesche(ziel) => match std::fs::remove_file(&ziel) {
                                Err(f) if f.kind() == std::io::ErrorKind::NotFound => Ok(()),
                                anders => anders,
                            },
                        };
                        if let Err(fehler) = ergebnis {
                            eprintln!("Entwurf nicht abgelegt: {fehler}");
                        }
                    }
                })
                .ok()
                .map(|_| Mutex::new(senden))
        })
        .as_ref()
        .map(|s| s.lock().unwrap_or_else(PoisonError::into_inner).clone())
}

/// Legt den Entwurf ab (im Hintergrund).
pub fn merke(wurzel: &Path, datei: &DateiPfad, entwurf: &Entwurf) {
    if let (Some(v), Some(s)) = (verzeichnis(), schreiber()) {
        let _ = s.send(Auftrag::Schreibe(
            v.join(dateiname(wurzel, datei)),
            als_text(wurzel, datei, entwurf),
        ));
    }
}

/// Vergisst den Entwurf (im Hintergrund).
pub fn vergiss(wurzel: &Path, datei: &DateiPfad) {
    if let (Some(v), Some(s)) = (verzeichnis(), schreiber()) {
        let _ = s.send(Auftrag::Loesche(v.join(dateiname(wurzel, datei))));
    }
}

/// Liest den abgelegten Entwurf (auf einem Arbeitsfaden aufrufen).
#[must_use]
pub fn hole(wurzel: &Path, datei: &DateiPfad) -> Option<Entwurf> {
    let pfad = verzeichnis()?.join(dateiname(wurzel, datei));
    let text = std::fs::read_to_string(pfad).ok()?;
    aus_text(&text, wurzel, datei)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck_mit_umlauten_und_zeilenenden() {
        let w = Path::new("/home/q/Modelle mit Leerzeichen");
        let d = DateiPfad::neu("unter/messgerät.wn").unwrap();
        let e = Entwurf {
            basis: "quantity ä [m] 0..\r\n".to_owned(),
            text: "quantity ä [m] 0..\r\nblock x\n".to_owned(),
        };
        assert_eq!(aus_text(&als_text(w, &d, &e), w, &d), Some(e.clone()));
        // Anderes Projekt oder andere Datei: kein Entwurf.
        assert_eq!(aus_text(&als_text(w, &d, &e), Path::new("/x"), &d), None);
        let anders = DateiPfad::neu("b.wn").unwrap();
        assert_eq!(aus_text(&als_text(w, &d, &e), w, &anders), None);
        // Abgeschnitten: kein Entwurf.
        assert_eq!(
            aus_text(
                "wirknetz-entwurf 1\n/x\nb.wn\n99\nkurz",
                Path::new("/x"),
                &anders
            ),
            None
        );
    }

    #[test]
    fn dateiname_ist_stabil() {
        let d = DateiPfad::neu("a.wn").unwrap();
        assert_eq!(
            dateiname(Path::new("/p"), &d),
            dateiname(Path::new("/p"), &d)
        );
        assert_ne!(
            dateiname(Path::new("/p"), &d),
            dateiname(Path::new("/q"), &d)
        );
    }
}
