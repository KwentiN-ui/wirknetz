//! wirknetz als Desktop-App (Dioxus Desktop, später Dioxus Native). Die Bibliothek trägt
//! die ganze App; `main.rs` ruft nur [`starte`].
//!
//! Die Oberfläche läuft nativ und ruft `dienst` direkt auf, ohne HTTP. Gerechnet wird auf
//! Arbeitsfäden, die Ansicht wartet nie. Regeln für den späteren Wechsel auf Dioxus Native
//! (Blitz): kein `web-sys`, kein JavaScript außer im Modul der Codeansicht (`code::bruecke`)
//! und für Zoomen und Schwenken im Ebenenbild (`ebene::kamera`, mit Rust als Ersatzweg),
//! Zeichnen und Ziehen rechnen in Rust, schlichtes CSS (flex, grid, Variablen).

#![forbid(unsafe_code)]

// Zuerst, damit das Makro `t!` in allen Modulen darunter gilt.
#[macro_use]
pub mod sprache;
pub mod aendern;
pub mod aktualisierung;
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
pub mod sitzung;
pub mod start;
pub mod tasten;
pub mod thema;
pub mod werkbank;
pub mod werkzeuge;
pub mod zeiger;
pub mod zug;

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
#[must_use]
pub fn wayland_nativ() -> bool {
    std::env::var_os("WIRKNETZ_X11").is_none_or(|w| w != "1")
}

/// Ob `WebKit` unter Wayland auf DMA-BUF verzichten muss: mit dem NVIDIA-Treiber scheitert
/// es dort an GBM-Puffern („Failed to create GBM buffer“) und das Fenster bleibt leer.
/// `WIRKNETZ_DMABUF=1` erzwingt DMA-BUF trotzdem (zum Ausprobieren neuer Treiber).
fn ohne_dmabuf() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("XDG_SESSION_TYPE").is_some_and(|t| t == "wayland");
    let nvidia = std::path::Path::new("/sys/module/nvidia_drm").exists()
        || std::path::Path::new("/proc/driver/nvidia/version").exists();
    cfg!(target_os = "linux")
        && wayland_nativ()
        && wayland
        && nvidia
        && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
        && std::env::var_os("WIRKNETZ_DMABUF").is_none_or(|w| w != "1")
}

/// In einer `AppImage` das Verzeichnis `usr/` des eingehängten Abbilds, wenn dort die
/// mitgelieferten `WebKit`-Hilfsprozesse liegen und der Neustart dafür noch aussteht.
///
/// `WebKit` sucht `WebKitNetworkProcess` und `WebKitWebProcess` unter einem beim Bauen
/// festgelegten Pfad (auf dem Bauserver `/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1`), den es
/// auf Arch & Co. nicht gibt („Unable to spawn a new child process“). Der Bau der `AppImage`
/// (`.github/skripte/appimage_nachbessern.sh`) schreibt ihn in der mitgelieferten Bibliothek
/// zu einem relativen Pfad um; der gilt, wenn das Arbeitsverzeichnis `usr/` des Abbilds ist.
fn appimage_wurzel() -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "linux") || std::env::var_os("WIRKNETZ_IM_ABBILD").is_some() {
        return None;
    }
    let wurzel = std::path::PathBuf::from(std::env::var_os("APPDIR")?).join("usr");
    wurzel
        .join("lib/x86_64-linux-gnu/webkit2gtk-4.1/WebKitNetworkProcess")
        .is_file()
        .then_some(wurzel)
}

/// Startet das Programm noch einmal, wenn die Umgebung es verlangt: mit
/// `WEBKIT_DISABLE_DMABUF_RENDERER=1`, wenn [`ohne_dmabuf`] es verlangt, und in einer
/// `AppImage` mit deren `usr/` als Arbeitsverzeichnis (siehe [`appimage_wurzel`]; Pfade in
/// den Argumenten werden vorher absolut gemacht). Die Umgebung des eigenen Prozesses lässt
/// sich ohne `unsafe` nicht ändern. Gibt den Endcode des neuen Prozesses zurück. `None`:
/// hier weitermachen.
#[must_use]
pub fn neu_starten() -> Option<i32> {
    let dmabuf = ohne_dmabuf();
    let abbild = appimage_wurzel();
    if !dmabuf && abbild.is_none() {
        return None;
    }
    if dmabuf {
        eprintln!(
            "wirknetz: NVIDIA unter Wayland, starte mit WEBKIT_DISABLE_DMABUF_RENDERER=1 (WIRKNETZ_DMABUF=1 schaltet das ab)"
        );
    }
    let programm = std::env::current_exe().ok()?;
    let mut befehl = std::process::Command::new(programm);
    befehl.args(std::env::args_os().skip(1).map(|a| {
        let pfad = std::path::PathBuf::from(&a);
        if abbild.is_some() && pfad.exists() {
            std::path::absolute(&pfad).map_or(a, std::path::PathBuf::into_os_string)
        } else {
            a
        }
    }));
    if dmabuf {
        befehl.env("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    if let Some(wurzel) = abbild {
        befehl.current_dir(wurzel).env("WIRKNETZ_IM_ABBILD", "1");
    }
    let status = befehl.status().ok()?;
    Some(status.code().unwrap_or(1))
}

/// Startet die App: Einstellungen lesen, erstes Fenster öffnen. Kehrt erst zurück, wenn
/// das letzte Fenster zu ist.
pub fn starte() {
    if let Some(code) = neu_starten() {
        std::process::exit(code);
    }
    let einstellungen = einstellungen::lies();
    sprache::setze(einstellungen.sprache);
    // `wirknetz <Ordner>` oder `wirknetz <Datei.wn>` (Doppelklick); sonst der zuletzt
    // geöffnete Ordner, wenn es ihn noch gibt. Ohne genannte Datei kommt die letzte Sitzung
    // im Ordner zurück (`sitzung.rs`).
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
