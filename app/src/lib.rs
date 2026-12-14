//! wirknetz als Desktop-App (Dioxus Desktop, später Dioxus Native). Die Bibliothek trägt
//! die ganze App; `main.rs` ruft nur [`starte`].
//!
//! Die Oberfläche läuft nativ und ruft `dienst` direkt auf, ohne HTTP. Gerechnet wird auf
//! Arbeitsfäden, die Ansicht wartet nie. Regeln für den späteren Wechsel auf Dioxus Native
//! (Blitz): kein `web-sys`, kein JavaScript außer im Modul der Codeansicht (`code::bruecke`), Zeichnen und
//! Ziehen rechnen in Rust, schlichtes CSS (flex, grid, Variablen).

#![forbid(unsafe_code)]

// Zuerst, damit das Makro `t!` in allen Modulen darunter gilt.
#[macro_use]
pub mod sprache;
pub mod aendern;
pub mod arbeit;
pub mod auswahl;
pub mod bauen;
pub mod code;
pub mod dateiwahl;
pub mod diagramm;
pub mod ebene;
pub mod eingabe;
pub mod einstellungen;
pub mod feld;
pub mod fenster;
pub mod fensterlage;
pub mod finder;
pub mod format;
pub mod fragen;
pub mod projekt;
pub mod start;
pub mod tasten;
pub mod thema;
pub mod werkbank;
pub mod werkzeuge;
pub mod zeiger;

use dioxus::desktop::{Config, WindowBuilder};

/// Der Stil der App, in den Code eingebettet (kein Bündeln nötig, gleich für Webview und
/// Blitz).
const STIL: &str = concat!(
    include_str!("../stil/app.css"),
    include_str!("../stil/ebene.css"),
    include_str!("../stil/werkzeuge.css"),
    include_str!("../stil/bauen.css"),
    include_str!("../stil/code.css")
);

/// Das Symbol der App (aus `app/symbole/`, Quelle `wirknetz.svg`).
const SYMBOL: &[u8] = include_bytes!("../symbole/256x256.png");

/// Ob die Webview unter Wayland nativ läuft: ja, außer mit `WIRKNETZ_X11=1`. Dioxus würde
/// sonst unter Wayland `XWayland` und `WebKit` ohne DMA-BUF erzwingen (ein Umweg für alte
/// Treiber, der jedes Bild über den Prozessor kopiert und Zoomen und Schwenken ruckeln
/// lässt). Ohne Wayland-Sitzung wählt GTK ohnehin X11.
fn wayland_nativ() -> bool {
    std::env::var_os("WIRKNETZ_X11").is_none_or(|w| w != "1")
}

/// Startet die App: Einstellungen lesen, erstes Fenster öffnen. Kehrt erst zurück, wenn
/// das letzte Fenster zu ist.
pub fn starte() {
    let einstellungen = einstellungen::lies();
    sprache::setze(einstellungen.sprache);
    // `wirknetz <Ordner>` oder `wirknetz <Datei.wn>` (Doppelklick); sonst der zuletzt
    // geöffnete Ordner, wenn es ihn noch gibt.
    let start = match std::env::args_os().nth(1).map(std::path::PathBuf::from) {
        Some(pfad) => {
            let ist_datei = pfad.is_file();
            Some(projekt::Startziel::aus_argument(pfad, ist_datei))
        }
        None => einstellungen
            .zuletzt
            .first()
            .filter(|o| o.is_dir())
            .map(|o| projekt::Startziel {
                wurzel: o.clone(),
                datei: None,
            }),
    };
    let fenster = fensterlage::beim_start(
        WindowBuilder::new().with_title("wirknetz"),
        einstellungen.fenster,
    );
    let mut konfiguration = Config::new()
        .with_window(fenster)
        // Kein Menü der Webview: Die App hat ihre eigene Kopfleiste.
        .with_menu(None)
        .with_disable_context_menu(true)
        // Bis die Seite steht: der Grund des gewählten Themas (bei „System“ hell).
        .with_background_color(if einstellungen.thema == thema::Thema::Dunkel {
            (27, 31, 36, 255)
        } else {
            (255, 255, 255, 255)
        })
        .with_disable_dma_buf_on_wayland(!wayland_nativ());
    // Das Symbol der App auch im Fenster und in der Taskleiste (unter Windows kommt es
    // zusätzlich aus dem Installer). Lässt es sich nicht lesen, bleibt das Standardsymbol.
    match dioxus::desktop::icon_from_memory::<dioxus::desktop::tao::window::Icon>(SYMBOL) {
        Ok(symbol) => konfiguration = konfiguration.with_icon(symbol),
        Err(fehler) => eprintln!("Fenstersymbol nicht lesbar: {fehler}"),
    }
    dioxus::LaunchBuilder::desktop()
        .with_cfg(konfiguration)
        .with_context(fenster::Start(start))
        .launch(fenster::Fenster);
}
