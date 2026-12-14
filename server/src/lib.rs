//! Der wirknetz-Server: axum mit den Leptos-Routen, den Server-Funktionen und den
//! statischen Dateien. Gerechnet wird in `dienst`; hier ist nur Netz und Datei.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
// Die Ansichtstypen von Leptos sind tief verschachtelt; im Debug-Bau des ganzen Workspace
// (Merkmale ssr und hydrate zusammen) reicht die Vorgabe 128 nicht.
#![recursion_limit = "256"]

use percent_encoding::percent_decode_str;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path as Pfad, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use dienst::{Bestand, Ordner};
use leptos::config::LeptosOptions;
use leptos::prelude::provide_context;
use leptos_axum::{LeptosRoutes, generate_route_list};
use oberflaeche::{App, shell};
use protokoll::ModellName;

mod eingebettet {
    include!(concat!(env!("OUT_DIR"), "/eingebettet.rs"));
}

/// Der Modellordner auf der Platte; geteilt mit der Desktop-App.
pub use wirknetz_platte as platte;
pub mod seitenfaden;

/// Liest den Modellordner (auch Unterordner) in einen [`Ordner`], der auf die Platte
/// schreibt. Eine unlesbare Datei wird als solche geführt und verhindert den Start nicht.
///
/// # Errors
/// Nur wenn das Verzeichnis selbst nicht lesbar ist.
pub fn lade_ordner(verzeichnis: &Path) -> std::io::Result<Ordner> {
    platte::lade_ordner(verzeichnis)
}

/// Liest den Modellordner nur zum Lesen, als [`Bestand`] am ersten Stand.
///
/// # Errors
/// Nur wenn das Verzeichnis selbst nicht lesbar ist.
pub fn lade_modelle(verzeichnis: &Path) -> std::io::Result<Bestand> {
    Ok(Bestand::aus_dateien(platte::lies_ordner(verzeichnis)?))
}

/// Leptos-Einstellungen ohne Umgebungsvariablen, damit die Binary allein läuft.
#[must_use]
pub fn einstellungen(adresse: SocketAddr, site_root: &str) -> LeptosOptions {
    LeptosOptions::builder()
        .output_name(oberflaeche::AUSGABE)
        .site_root(site_root)
        .site_pkg_dir("pkg")
        .site_addr(adresse)
        .build()
}

/// Die Anwendung als axum-Router. Einmal vor dem ersten Horchen bauen, nie je Anfrage oder
/// während Seiten gerendert werden: `generate_route_list` rendert die Anwendung, und parallel
/// dazu gerenderte Seiten können dann für immer warten (Befund in PR 39, Sperre in
/// `server/tests/seiten.rs`).
pub fn anwendung(ordner: Arc<Ordner>, optionen: LeptosOptions) -> Router {
    let routen = generate_route_list(App);
    let pruefung = Arc::clone(&ordner);
    let kontext = move || provide_context(Arc::clone(&ordner));
    let wege = Router::new()
        .route("/pkg/{datei}", get(statisch))
        .route("/editor.js", get(editor))
        .leptos_routes_with_context(&optionen, routen, kontext, {
            let optionen = optionen.clone();
            move || shell(optionen.clone())
        })
        .fallback(nicht_gefunden)
        .layer(middleware::from_fn(
            move |anfrage: Request, weiter: Next| {
                let bestand = pruefung.bestand();
                async move { unbekanntes_modell(&bestand, anfrage, weiter).await }
            },
        ));
    // Seiten auf einem eigenen Faden zeichnen (siehe `seitenfaden`); ohne ihn wie bisher.
    let wege = match seitenfaden::Seitenfaden::starte() {
        Ok(faden) => wege.layer(middleware::from_fn(
            move |anfrage: Request, weiter: Next| faden.clone().leite(anfrage, weiter),
        )),
        Err(fehler) => {
            eprintln!("Seitenfaden nicht gestartet, Seiten werden mehrfädig gezeichnet: {fehler}");
            wege
        }
    };
    wege.with_state(optionen)
}

/// `/modell/<name>` und `/modell/<name>/abgleich` mit einem (prozentkodierten) Namen, den der Bestand nicht führt, antwortet mit 404. Die
/// Seite selbst (mit ihrer Meldung) bleibt dieselbe.
async fn unbekanntes_modell(bestand: &Bestand, anfrage: Request, weiter: Next) -> Response {
    let unbekannt = anfrage
        .uri()
        .path()
        .strip_prefix("/modell/")
        .and_then(|rest| rest.split('/').next())
        // Der Pfad kommt prozentkodiert: `messger%C3%A4t_umlaute` ist `messgerät_umlaute`.
        .map(|name| percent_decode_str(name).decode_utf8_lossy())
        .is_some_and(|name| !name.is_empty() && !bestand.kennt(&ModellName::neu(&*name)));
    let mut antwort = weiter.run(anfrage).await;
    if unbekannt && antwort.status() == StatusCode::OK {
        *antwort.status_mut() = StatusCode::NOT_FOUND;
    }
    antwort
}

/// `CodeMirror` 6 für die Codeansicht, zuletzt gebündelt aus
/// `oberflaeche/editor`, das jetzt nur noch die App baut (`app/src/code/editor`); bleibt so,
/// bis die alte Oberfläche entfernt ist.
const EDITOR: &str = include_str!("../editor.js");

async fn editor() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/javascript"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        EDITOR,
    )
}

async fn nicht_gefunden() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, "nicht gefunden")
}

/// Liefert eine Datei unter `/pkg`: vom Datenträger, falls vorhanden (Entwicklung),
/// sonst aus der Binary.
async fn statisch(State(optionen): State<LeptosOptions>, Pfad(datei): Pfad<String>) -> Response {
    let art = match Path::new(&datei).extension().and_then(|e| e.to_str()) {
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // Leptos verlangt `<name>_bg.wasm`, wenn es ohne cargo-leptos übersetzt wurde (etwa
    // durch `cargo test`); cargo-leptos legt `<name>.wasm` ab. Beides ist dieselbe Datei.
    let datei = if datei == format!("{}_bg.wasm", oberflaeche::AUSGABE) {
        format!("{}.wasm", oberflaeche::AUSGABE)
    } else {
        datei
    };
    // Nur schlichte Dateinamen, kein Weg aus dem Verzeichnis heraus.
    if datei.contains(['/', '\\']) || datei.starts_with('.') {
        return StatusCode::NOT_FOUND.into_response();
    }
    let pfad: PathBuf = [
        optionen.site_root.as_ref(),
        optionen.site_pkg_dir.as_ref(),
        datei.as_str(),
    ]
    .iter()
    .collect();
    let inhalt = match tokio::fs::read(&pfad).await {
        Ok(inhalt) => inhalt,
        Err(_) => match eingebettet::DATEIEN.iter().find(|(name, _)| *name == datei) {
            Some((_, inhalt)) => inhalt.to_vec(),
            None => return StatusCode::NOT_FOUND.into_response(),
        },
    };
    ([(header::CONTENT_TYPE, art)], inhalt).into_response()
}

/// Zahl der eingebetteten Dateien, für die Startmeldung.
#[must_use]
pub fn eingebettete_dateien() -> usize {
    eingebettet::DATEIEN.len()
}
