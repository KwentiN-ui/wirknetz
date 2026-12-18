//! Zustand des Modellordners und Übersetzung zwischen Protokoll und Rechenkern.
//!
//! Alles hier sind reine Funktionen ohne Netz, ohne Dateien und ohne Oberfläche, damit sie
//! nativ testbar sind. Der [`Bestand`] hält die Dateien eines Stands unveränderlich;
//! Anfragen lesen ihn ohne Sperre. Der [`Ordner`] baut bei jeder Änderung einen neuen
//! Bestand und schreibt über eine [`Ablage`], die die App stellt (`wirknetz-platte`).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Wählt den Text in der Sprache der laufenden Anfrage (siehe [`wirknetz_sprache::mit`]):
/// `t!("Kein Block", "No block")`. Beide Texte sind Pflicht.
macro_rules! t {
    ($de:expr, $en:expr $(,)?) => {
        wirknetz_sprache::de_en!(wirknetz_sprache::jetzt(); $de, $en)
    };
}

mod abgleich;
mod anordnung;
mod befehl;
mod bestand;
mod bestes;
mod bild;
mod ebene;
mod editor;
mod einstieg;
mod frage;
mod gespeichert;
mod gitter;
mod kasten;
mod lauf;
mod lesen;
mod ordner;
mod rechengang;
mod standard;
mod tabellen;
mod teilform;
mod text;
mod varianten;
mod verlauf;
mod weitere;
mod werkzeug;
mod wirkung;
mod zeit;

pub use bestand::{Bestand, Quelle};
pub use bestes::FRIST;
pub use editor::editor_schluessel;
pub use ordner::{Ablage, KeineAblage, Ordner};
pub use varianten::FRIST_VARIANTEN;
pub use wirknetz_kern::{Abbruchflag, Abgebrochen, mit_abbruch};
