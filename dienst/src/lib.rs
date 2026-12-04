//! Zustand des Servers und Übersetzung zwischen Protokoll und Rechenkern.
//!
//! Alles hier sind reine Funktionen ohne Netz, ohne Dateien und ohne Leptos, damit sie
//! nativ testbar sind. Der [`Bestand`] hält die Modelle unveränderlich; Anfragen lesen
//! ihn nur und brauchen keine Sperre.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod abgleich;
mod bestand;
mod bestes;
mod bild;
mod frage;
mod rechengang;
mod text;
mod verlauf;
mod wirkung;

pub use bestand::{Bestand, Quelle};
pub use bestes::FRIST;
