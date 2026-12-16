//! Einstellungen, die einen Neustart überleben: Sprache, Thema, zuletzt geöffnete Ordner mit
//! ihrer letzten Sitzung, Größe und Lage des Fensters.
//!
//! Sie stehen als schlichter Text in `<Konfiguration>/wirknetz/einstellungen.txt`
//! (`dirs::config_dir`): je Zeile `schluessel=wert`. Unbekannte oder kaputte Zeilen werden
//! übergangen; eine fehlende Datei gibt die Vorgaben. Lesen und Schreiben des Texts sind
//! reine Funktionen.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::fensterlage::Fensterlage;
use crate::sitzung::Sitzung;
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
    /// Die letzte Sitzung je Ordner, nur für Ordner in [`Self::zuletzt`].
    pub sitzungen: Vec<Sitzung>,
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
                "fensterlage" => e.fenster = Fensterlage::aus_text(wert),
                "sitzung" => {
                    if let Some(s) = Sitzung::aus_text(wert)
                        && !e.sitzungen.iter().any(|a| a.ordner == s.ordner)
                    {
                        e.sitzungen.push(s);
                    }
                }
                _ => {}
            }
        }
        // Erst am Ende: Die Zeilen der Ordner dürfen hinter denen der Sitzungen stehen.
        e.raeume_sitzungen();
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
            text.push_str("fensterlage=");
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
        for sitzung in &self.sitzungen {
            if let Some(wert) = sitzung.als_text() {
                text.push_str("sitzung=");
                text.push_str(&wert);
                text.push('\n');
            }
        }
        text
    }

    /// Die gemerkte Sitzung in `ordner`.
    #[must_use]
    pub fn sitzung(&self, ordner: &Path) -> Option<&Sitzung> {
        self.sitzungen.iter().find(|s| s.ordner == ordner)
    }

    /// Merkt `sitzung` für ihren Ordner (ersetzt die bisherige); der Ordner rückt in
    /// [`Self::zuletzt`] nach vorn.
    pub fn merke_sitzung(&mut self, sitzung: Sitzung) {
        self.merke(sitzung.ordner.clone());
        self.sitzungen.retain(|s| s.ordner != sitzung.ordner);
        self.sitzungen.insert(0, sitzung);
        self.raeume_sitzungen();
    }

    /// Vergisst Sitzungen von Ordnern, die nicht mehr in [`Self::zuletzt`] stehen.
    fn raeume_sitzungen(&mut self) {
        let zuletzt = &self.zuletzt;
        self.sitzungen.retain(|s| zuletzt.contains(&s.ordner));
    }

    /// Merkt `ordner` als jüngsten; ein schon gemerkter rückt nach vorn.
    pub fn merke(&mut self, ordner: PathBuf) {
        self.zuletzt.retain(|o| o != &ordner);
        self.zuletzt.insert(0, ordner);
        self.zuletzt.truncate(ZULETZT_HOECHSTENS);
        self.raeume_sitzungen();
    }

    fn merke_hinten(&mut self, ordner: PathBuf) {
        if self.zuletzt.len() < ZULETZT_HOECHSTENS && !self.zuletzt.contains(&ordner) {
            self.zuletzt.push(ordner);
        }
    }

    /// Vergisst `ordner` (etwa wenn er nicht mehr da ist).
    pub fn vergiss(&mut self, ordner: &Path) {
        self.zuletzt.retain(|o| o != ordner);
        self.raeume_sitzungen();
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
            sitzungen: Vec::new(),
        };
        e.merke(PathBuf::from("/a/b"));
        e.merke(PathBuf::from("C:\\Modelle mit Leerzeichen "));
        e.merke_sitzung(sitzung("/a/b"));
        assert_eq!(Einstellungen::aus_text(&e.als_text()), e);
        assert_eq!(e.zuletzt.first(), Some(&PathBuf::from("/a/b")));
    }

    fn sitzung(ordner: &str) -> Sitzung {
        Sitzung {
            ordner: PathBuf::from(ordner),
            datei: protokoll::DateiPfad::neu("kran.wn").unwrap(),
            vorwahl: crate::fenster::Vorwahl::Fragen,
            ebene: crate::ebene::Ebenenort::Oberste,
            frage: Some("leichtester".to_owned()),
        }
    }

    #[test]
    fn sitzung_nur_fuer_gemerkte_ordner() {
        let mut e = Einstellungen::default();
        e.merke_sitzung(sitzung("/a"));
        e.merke_sitzung(Sitzung {
            vorwahl: crate::fenster::Vorwahl::Bauen,
            ..sitzung("/a")
        });
        assert_eq!(e.sitzungen.len(), 1);
        assert_eq!(
            e.sitzung(Path::new("/a")).map(|s| s.vorwahl),
            Some(crate::fenster::Vorwahl::Bauen)
        );
        e.vergiss(Path::new("/a"));
        assert_eq!(e.sitzung(Path::new("/a")), None);
        // Eine Sitzungszeile ohne Ordnerzeile wird nicht gelesen.
        let mut nur = Einstellungen::default();
        nur.merke_sitzung(sitzung("/b"));
        let text = nur.als_text().replace("ordner=/b\n", "");
        assert!(Einstellungen::aus_text(&text).sitzungen.is_empty());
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
