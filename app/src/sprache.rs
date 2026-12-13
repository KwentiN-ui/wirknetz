//! Sprache der App: welche gilt, und der Umschalter DE/EN.
//!
//! Texte schreibt man mit [`t!`](crate::t): `t!("Speichern", "Save")`. Beide Texte sind
//! Pflicht; fehlt einer, baut die App nicht. Die gewählte Sprache steht in einem
//! Signal der App (für die Ansicht) und gespiegelt in einer atomaren Zahl, damit `t!` und die
//! Meldungen von Protokoll und Dienst sie überall lesen können, auch in reinen Funktionen
//! und Tests ohne Fenster. Ein Wechsel zeichnet das ganze Fenster neu (der Zustand des
//! Fensters liegt darüber und bleibt).

use std::sync::atomic::{AtomicU8, Ordering};

use dioxus::prelude::*;
pub use wirknetz_sprache::Sprache;

/// Wählt den Text in der Sprache der App: `t!("Speichern", "Save")`. Nur der gewählte
/// Ausdruck wird ausgewertet.
#[macro_export]
macro_rules! t {
    ($de:expr, $en:expr $(,)?) => {
        wirknetz_sprache::de_en!($crate::sprache::aktuell(); $de, $en)
    };
}

/// Die gewählte Sprache als Zahl (Index in [`Sprache::ALLE`]).
static GEWAEHLT: AtomicU8 = AtomicU8::new(0);

/// Die gewählte Sprache, auf jedem Faden lesbar.
#[must_use]
pub fn aktuell() -> Sprache {
    match GEWAEHLT.load(Ordering::Relaxed) {
        1 => Sprache::En,
        _ => Sprache::De,
    }
}

/// Setzt die Sprache für `t!` und die Meldungen des Dienstes. Die Ansicht folgt erst über
/// das Signal [`SPRACHE`]; dafür ist [`waehle`] da.
pub fn setze(sprache: Sprache) {
    let zahl = match sprache {
        Sprache::De => 0,
        Sprache::En => 1,
    };
    GEWAEHLT.store(zahl, Ordering::Relaxed);
    // Meldungen aus Protokoll und Dienst auf dem Faden der Ansicht in derselben Sprache.
    wirknetz_sprache::quelle_setzen(aktuell);
}

/// Die Sprache, nach der das Fenster gezeichnet ist.
pub static SPRACHE: GlobalSignal<Sprache> = Signal::global(aktuell);

/// Wechselt die Sprache: Spiegel, Signal (zeichnet neu) und Einstellungen.
pub fn waehle(sprache: Sprache) {
    setze(sprache);
    *SPRACHE.write() = sprache;
    crate::einstellungen::aendere(|e| e.sprache = sprache);
}

/// Der Umschalter DE/EN in der Kopfleiste.
#[component]
pub fn Sprachwahl() -> Element {
    let jetzt = SPRACHE();
    rsx! {
        span { class: "sprachwahl", role: "group", title: t!("Sprache", "Language"),
            for s in Sprache::ALLE {
                button {
                    r#type: "button",
                    class: if s == jetzt { "gewaehlt" },
                    disabled: s == jetzt,
                    onclick: move |_| waehle(s),
                    "{s.knopf()}"
                }
            }
        }
    }
}

/// Dezimaltrennzeichen der Sprache: im Deutschen Komma, im Englischen Punkt.
#[must_use]
pub fn dezimal(text: &str) -> String {
    match aktuell() {
        Sprache::De => text.replace('.', ","),
        Sprache::En => text.to_owned(),
    }
}
