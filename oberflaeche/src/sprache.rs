//! Sprache der Oberfläche: welche gilt, und der Umschalter DE/EN.
//!
//! Die Sprache steht für eine ganze Seite fest. Auf dem Server kommt sie aus der Anfrage
//! (Cookie, sonst `Accept-Language`), im Browser aus `<html lang>`, das der Server dafür
//! schreibt; so zeichnen beide dieselben Texte und die Hydration passt. Der Umschalter setzt
//! das Cookie und lädt die Seite neu. Entwürfe im Editor überleben das (Speicher des
//! Browsers), ungespeicherter Text lässt den Browser vorher nachfragen.
//!
//! Texte schreibt man mit [`t!`](crate::t): `t!("Speichern", "Save")`. Beide Texte sind
//! Pflicht; fehlt einer, baut die Oberfläche nicht.

use leptos::prelude::*;
pub use wirknetz_sprache::{Sprache, Text};

/// Wählt den Text in der Sprache der Seite: `t!("Speichern", "Save")`. Nur der gewählte
/// Ausdruck wird ausgewertet.
#[macro_export]
macro_rules! t {
    ($de:expr, $en:expr $(,)?) => {
        wirknetz_sprache::de_en!($crate::sprache::aktuell(); $de, $en)
    };
}

/// Die Sprache der gerade gezeichneten Seite oder der laufenden Server-Funktion.
#[cfg(feature = "ssr")]
#[must_use]
pub fn aktuell() -> Sprache {
    use_context::<Sprache>().unwrap_or_else(aus_der_anfrage)
}

/// Die Sprache der Anfrage, die der Server gerade beantwortet; ohne Anfrage Deutsch.
#[cfg(feature = "ssr")]
fn aus_der_anfrage() -> Sprache {
    let Some(teile) = use_context::<http::request::Parts>() else {
        return Sprache::default();
    };
    let kopf = |name: http::header::HeaderName| {
        teile
            .headers
            .get_all(name)
            .iter()
            .filter_map(|w| w.to_str().ok())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let cookie = kopf(http::header::COOKIE);
    let browser = kopf(http::header::ACCEPT_LANGUAGE).replace("; ", ",");
    Sprache::aus_anfrage(Some(&cookie), Some(&browser))
}

/// Die Sprache der Seite im Browser: aus `<html lang>`, einmal gelesen.
#[cfg(not(feature = "ssr"))]
#[must_use]
pub fn aktuell() -> Sprache {
    thread_local! {
        static SEITE: Sprache = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
            .and_then(|e| e.get_attribute("lang"))
            .and_then(|l| Sprache::aus_kuerzel(&l))
            .unwrap_or_default();
    }
    SEITE.with(|s| *s)
}

/// Ein fester zweisprachiger Text in der Sprache der Seite.
#[must_use]
pub fn text(t: Text) -> &'static str {
    t.in_sprache(aktuell())
}

/// Legt die Sprache der Seite für alles darunter fest (auf dem Server einmal je Anfrage).
pub(crate) fn festlegen() {
    #[cfg(feature = "ssr")]
    provide_context(aus_der_anfrage());
    // Meldungen aus Protokoll und Dienst, die die Seite als Text zeigt, in derselben Sprache.
    wirknetz_sprache::quelle_setzen(aktuell);
}

/// Wechselt die Sprache: Cookie für ein Jahr setzen, Seite neu laden.
fn wechseln(s: Sprache) {
    use web_sys::wasm_bindgen::JsCast;
    let Some(fenster) = web_sys::window() else {
        return;
    };
    if let Some(d) = fenster
        .document()
        .and_then(|d| d.dyn_into::<web_sys::HtmlDocument>().ok())
    {
        let _ = d.set_cookie(&format!(
            "{}={}; path=/; max-age=31536000; SameSite=Lax",
            Sprache::COOKIE,
            s.kuerzel()
        ));
    }
    let _ = fenster.location().reload();
}

/// Umschalter DE/EN im Kopf der Seite.
#[expect(
    clippy::must_use_candidate,
    reason = "das Makro component übernimmt must_use nicht auf die erzeugte Funktion"
)]
#[component]
pub fn Sprachwahl() -> impl IntoView {
    let jetzt = aktuell();
    let knoepfe = Sprache::ALLE
        .into_iter()
        .map(|s| {
            let titel =
                wirknetz_sprache::de_en!(s; "Oberfläche auf Deutsch", "Interface in English");
            view! {
                <button
                    type="button"
                    lang=s.kuerzel()
                    title=titel
                    class:gewaehlt=move || s == jetzt
                    aria-pressed=if s == jetzt { "true" } else { "false" }
                    on:click=move |_| {
                        if s != jetzt {
                            wechseln(s);
                        }
                    }
                >
                    {s.knopf()}
                </button>
            }
        })
        .collect_view();
    view! { <span class="sprachwahl" role="group" aria-label=t!("Sprache", "Language")>{knoepfe}</span> }
}

/// Zahl im Text der Sprache: Deutsch mit Dezimalkomma, Englisch mit Dezimalpunkt. Erwartet
/// den Text mit Punkt, wie Rust ihn schreibt.
#[must_use]
pub fn dezimal(text: &str) -> String {
    match aktuell() {
        Sprache::De => text.replace('.', ","),
        Sprache::En => text.to_owned(),
    }
}
