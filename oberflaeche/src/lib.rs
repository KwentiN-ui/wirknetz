//! Oberfläche von wirknetz: Leptos-Komponenten und Server-Funktionen.
//!
//! Gerechnet wird nur auf dem Server. Die Server-Funktionen in [`api`] rufen unter dem
//! Merkmal `ssr` ausschließlich `dienst` auf; im Browser sind sie Netzaufrufe.
//!
//! Regel "die Ansicht zeigt nie alles": keine Liste, deren Länge mit dem Modell wächst,
//! wird vollständig gezeichnet. Listen kommen begrenzt vom Server und nennen ihre
//! Gesamtzahl.

#![forbid(unsafe_code)]
// Die Werkbank schachtelt die Frageseite (M18 B5); die Typen ihrer Ansichten werden tief.
#![recursion_limit = "256"]
#![warn(missing_docs)]

mod abgleich;
mod abgleich_ergebnis;
pub mod achsen;
mod antwort;
pub mod api;
mod arbeit;
mod auswahl;
mod baum;
mod bereich;
mod bestes;
mod bild;
mod code;
mod diskret;
mod ebenenbild;
mod eigenschaften;
mod eingabe;
mod erkunden;
mod faelle;
mod finder;
pub mod format;
mod frueh;
mod gespeichert;
mod gitter;
mod kurzreferenz;
mod liste;
mod meldungen;
mod potenz;
mod rechengang;
mod sortierung;
mod symbol;
mod teile;
mod unschaerfe;
mod verlauf;
mod wahlverlauf;
mod werkbank;
mod werkzeuge;
mod zeichnen;

use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::components::{Route, Router, Routes};
use leptos_router::{ParamSegment, StaticSegment, WildcardSegment};

/// Name der erzeugten Dateien unter `/pkg` (WASM, JS, CSS).
pub const AUSGABE: &str = "wirknetz";

/// Rahmen der Seite für das Rendern auf dem Server.
#[must_use]
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="de">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <script src="/editor.js" defer></script>
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

/// Die Anwendung mit ihren Seiten: Modellliste, Frage, Abgleich.
#[expect(
    clippy::must_use_candidate,
    reason = "das Makro component übernimmt must_use nicht auf die erzeugte Funktion"
)]
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Stylesheet id="wirknetz" href="/pkg/wirknetz.css"/>
        <Title text="wirknetz"/>
        <Router>
            <header class="kopf">
                <a href="/">"wirknetz"</a>
            </header>
            <main>
                <Routes fallback=|| {
                    view! { <teile::Meldung art=teile::MeldungArt::Fehler text="Seite nicht gefunden".to_owned()/> }
                }>
                    <Route path=StaticSegment("") view=liste::Startseite/>
                    <Route path=(StaticSegment("datei"), WildcardSegment("pfad")) view=werkbank::Werkbankseite/>
                    <Route path=(StaticSegment("modell"), ParamSegment("name")) view=werkbank::Modellseite/>
                    <Route path=(StaticSegment("modell"), ParamSegment("name"), StaticSegment("abgleich")) view=abgleich::Abgleichseite/>
                </Routes>
            </main>
        </Router>
    }
}
