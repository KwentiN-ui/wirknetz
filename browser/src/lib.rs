//! Einstieg für die Hydration im Browser. Rechnet nichts: alle Antworten kommen vom
//! Server.

#![warn(missing_docs)]
// Die verschachtelten View-Typen von Leptos brauchen beim Bauen mehr Tiefe.
#![recursion_limit = "256"]

/// Hydriert die vom Server gelieferte Seite. Wird vom erzeugten JavaScript aufgerufen.
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(oberflaeche::App);
}
