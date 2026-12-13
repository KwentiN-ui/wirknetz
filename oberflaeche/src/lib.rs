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

// Zuerst, damit das Makro `t!` in allen Modulen darunter gilt.
#[macro_use]
pub mod sprache;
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
mod lauf;
mod liste;
mod meldungen;
mod potenz;
mod rechengang;
mod skizze;
mod sortierung;
mod symbol;
mod teile;
mod teilform;
mod unschaerfe;
mod verlauf;
mod wahlverlauf;
mod werkbank;
mod werkzeuge;
mod werkzeugrahmen;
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
    let sprache = sprache::aktuell();
    view! {
        <!DOCTYPE html>
        <html lang=sprache.kuerzel()>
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

/// Die Kopfleiste jeder Seite: Marke (zur Startseite), was die Seite dazugibt (Datei,
/// Vorwahl, Suche), rechts die Sprache.
#[expect(
    clippy::must_use_candidate,
    reason = "das Makro component übernimmt must_use nicht auf die erzeugte Funktion"
)]
#[component]
pub(crate) fn Kopfleiste(#[prop(optional)] children: Option<Children>) -> impl IntoView {
    view! {
        <header class="kopf" role="banner">
            <a href="/" class="marke" title=t!("Zur Startseite: alle Modelle", "To the start page: all models")>"wirknetz"</a>
            {children.map(|c| c())}
            <span class="kopf-rest"></span>
            <sprache::Sprachwahl/>
        </header>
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
    sprache::festlegen();
    view! {
        <Stylesheet id="wirknetz" href="/pkg/wirknetz.css"/>
        <Title text="wirknetz"/>
        <Router>
            <main>
                <Routes fallback=|| {
                    view! {
                        <Kopfleiste/>
                        <div class="blatt">
                            <teile::Meldung art=teile::MeldungArt::Fehler text=t!("Seite nicht gefunden", "Page not found").to_owned()/>
                        </div>
                    }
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
