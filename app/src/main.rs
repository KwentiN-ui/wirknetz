//! wirknetz als Desktop-App (Dioxus Desktop, später Dioxus Native).
//!
//! Die Oberfläche läuft nativ und ruft `dienst` direkt auf, ohne HTTP. Gerechnet wird auf
//! Arbeitsfäden, die Ansicht wartet nie. Regeln für den späteren Wechsel auf Dioxus Native
//! (Blitz): kein `web-sys`, kein JavaScript außer im Modul der Codeansicht, Zeichnen und
//! Ziehen rechnen in Rust, schlichtes CSS (flex, grid, Variablen).

#![forbid(unsafe_code)]

// Zuerst, damit das Makro `t!` in allen Modulen darunter gilt.
#[macro_use]
mod sprache;
mod einstellungen;
mod fenster;
mod werkbank;

use dioxus::desktop::{Config, LogicalSize, WindowBuilder};

/// Der Stil der App, in den Code eingebettet (kein Bündeln nötig, gleich für Webview und
/// Blitz).
const STIL: &str = include_str!("../stil/app.css");

fn main() {
    let einstellungen = einstellungen::lies();
    sprache::setze(einstellungen.sprache);
    let fenster = WindowBuilder::new()
        .with_title("wirknetz")
        .with_inner_size(LogicalSize::new(1400.0, 900.0))
        .with_min_inner_size(LogicalSize::new(720.0, 480.0));
    let konfiguration = Config::new()
        .with_window(fenster)
        // Kein Menü der Webview: Die App hat ihre eigene Kopfleiste.
        .with_menu(None)
        .with_disable_context_menu(true)
        .with_background_color((255, 255, 255, 255));
    dioxus::LaunchBuilder::desktop()
        .with_cfg(konfiguration)
        .launch(fenster::Fenster);
}
