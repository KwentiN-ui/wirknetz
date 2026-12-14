//! Einstellungen, die einen Neustart überleben: Sprache, Thema, zuletzt geöffnete Ordner, Größe
//! und Lage des Fensters.
//!
//! Sie stehen als schlichter Text in `<Konfiguration>/wirknetz/einstellungen.txt`
//! (`dirs::config_dir`): je Zeile `schluessel=wert`. Unbekannte oder kaputte Zeilen werden
//! übergangen; eine fehlende Datei gibt die Vorgaben. Lesen und Schreiben des Texts sind
//! reine Funktionen.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::fensterlage::Fensterlage;
use crate::sprache::Sprache;
use crate::thema::Thema;

/// Höchstens so viele zuletzt geöffnete Ordner werden gemerkt.
pub const ZULETZT_HOECHSTENS: usize = 8;

/// Die Einstellungen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Einstellungen {
    /// Sprache der App.
    pub sprache: Sprache,
    /// Hell, dunkel oder wie das System.
    pub thema: Thema,
    /// Zuletzt geöffnete Ordner, der jüngste zuerst, ohne Doppelte.
    pub zuletzt: Vec<PathBuf>,
    /// Größe und Lage des Fensters beim letzten Schließen.
    pub fenster: Option<Fensterlage>,
}

impl Einstellungen {
    /// Liest den Text der Datei.
    #[must_use]
    pub fn aus_text(text: &str) -> Self {
        let mut e = Self::default();
        for zeile in text.lines() {
            let Some((schluessel, wert)) = zeile.split_once('=') else {
                continue;
            };
            match schluessel.trim() {
                "sprache" => {
                    if let Some(s) = Sprache::aus_kuerzel(wert) {
                        e.sprache = s;
                    }
                }
                "thema" => {
                    if let Some(t) = Thema::aus_kuerzel(wert) {
                        e.thema = t;
                    }
                }
                // Der Wert bleibt roh: Pfade dürfen mit Leerzeichen enden.
                "ordner" if !wert.is_empty() => e.merke_hinten(PathBuf::from(wert)),
                "fenster" => e.fenster = Fensterlage::aus_text(wert),
                _ => {}
            }
        }
        e
    }

    /// Der Text der Datei.
    #[must_use]
    pub fn als_text(&self) -> String {
        let mut text = format!(
            "sprache={}\nthema={}\n",
            self.sprache.kuerzel(),
            self.thema.kuerzel()
        );
        if let Some(lage) = &self.fenster {
            text.push_str("fenster=");
            text.push_str(&lage.als_text());
            text.push('\n');
        }
        for ordner in &self.zuletzt {
            // Ein Pfad mit Zeilenumbruch ließe sich nicht zurücklesen; er wird nicht gemerkt.
            if let Some(p) = ordner.to_str().filter(|p| !p.contains(['\n', '\r'])) {
                text.push_str("ordner=");
                text.push_str(p);
                text.push('\n');
            }
        }
        text
    }

    /// Merkt `ordner` als jüngsten; ein schon gemerkter rückt nach vorn.
    pub fn merke(&mut self, ordner: PathBuf) {
        self.zuletzt.retain(|o| o != &ordner);
        self.zuletzt.insert(0, ordner);
        self.zuletzt.truncate(ZULETZT_HOECHSTENS);
    }

    fn merke_hinten(&mut self, ordner: PathBuf) {
        if self.zuletzt.len() < ZULETZT_HOECHSTENS && !self.zuletzt.contains(&ordner) {
            self.zuletzt.push(ordner);
        }
    }

    /// Vergisst `ordner` (etwa wenn er nicht mehr da ist).
    pub fn vergiss(&mut self, ordner: &Path) {
        self.zuletzt.retain(|o| o != ordner);
    }
}

/// Wo die Einstellungen liegen; `None`, wenn das System kein Verzeichnis dafür nennt.
fn datei() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("wirknetz").join("einstellungen.txt"))
}

/// Die Einstellungen im Speicher, einmal beim Start gelesen.
static GELESEN: Mutex<Option<Einstellungen>> = Mutex::new(None);

/// Die Einstellungen (beim ersten Aufruf von der Platte gelesen).
#[must_use]
pub fn lies() -> Einstellungen {
    let mut gelesen = GELESEN.lock().unwrap_or_else(PoisonError::into_inner);
    gelesen
        .get_or_insert_with(|| {
            datei()
                .and_then(|d| std::fs::read_to_string(d).ok())
                .map(|t| Einstellungen::aus_text(&t))
                .unwrap_or_default()
        })
        .clone()
}

/// Ändert die Einstellungen und schreibt sie zurück. Ein Fehler beim Schreiben geht nur
/// auf die Fehlerausgabe: Die App läuft ohne gemerkte Einstellungen weiter.
pub fn aendere(aenderung: impl FnOnce(&mut Einstellungen)) {
    let mut e = lies();
    aenderung(&mut e);
    let text = e.als_text();
    *GELESEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(e);
    let Some(ziel) = datei() else {
        return;
    };
    let ergebnis = ziel
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| wirknetz_platte::schreibe_ueber_zwischendatei(&ziel, &text));
    if let Err(fehler) = ergebnis {
        eprintln!(
            "Einstellungen nicht gespeichert ({}): {fehler}",
            ziel.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_hin_und_zurueck() {
        let mut e = Einstellungen {
            sprache: Sprache::En,
            thema: Thema::Dunkel,
            zuletzt: Vec::new(),
            fenster: Fensterlage::aus_text("10,20,1000,700,0"),
        };
        e.merke(PathBuf::from("/a/b"));
        e.merke(PathBuf::from("C:\\Modelle mit Leerzeichen "));
        assert_eq!(Einstellungen::aus_text(&e.als_text()), e);
    }

    #[test]
    fn merken_ohne_doppelte_und_begrenzt() {
        let mut e = Einstellungen::default();
        for i in 0..20 {
            e.merke(PathBuf::from(format!("/o{i}")));
        }
        e.merke(PathBuf::from("/o15"));
        assert_eq!(e.zuletzt.len(), ZULETZT_HOECHSTENS);
        assert_eq!(e.zuletzt.first(), Some(&PathBuf::from("/o15")));
        assert_eq!(
            e.zuletzt
                .iter()
                .filter(|o| *o == &PathBuf::from("/o15"))
                .count(),
            1
        );
    }

    #[test]
    fn kaputter_text_gibt_vorgaben() {
        let e = Einstellungen::aus_text("quatsch\nsprache=fr\nordner=\n=x\n");
        assert_eq!(e, Einstellungen::default());
    }
}
