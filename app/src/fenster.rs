//! Ein Fenster der App: sein Zustand und sein Aufbau (Kopfleiste über der Arbeitsfläche).
//!
//! Was heute in der Adresse der Leptos-Oberfläche steht (Vorwahl, offene Datei, Auswahl),
//! ist hier ein typisierter Zustand je Fenster.

use dioxus::prelude::*;

use crate::sprache::{SPRACHE, Sprachwahl};
use crate::werkbank::{Felder, Werkbank};

/// Die zwei Vorwahlen der Werkbank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Vorwahl {
    /// Das Modell bauen: Ebene, Code, Punkte.
    #[default]
    Bauen,
    /// Fragen an das Modell stellen.
    Fragen,
}

impl Vorwahl {
    /// Alle in der Reihenfolge der Leiste.
    pub const ALLE: [Self; 2] = [Self::Bauen, Self::Fragen];

    /// Name auf dem Knopf.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Bauen => t!("Bauen", "Build"),
            Self::Fragen => t!("Fragen", "Ask"),
        }
    }
}

/// Der Zustand eines Fensters. Die Signale gehören dem Fenster; Ansichten bekommen sie
/// über den Kontext.
#[derive(Clone, Copy)]
pub struct Fensterzustand {
    /// Gewählte Vorwahl.
    pub vorwahl: Signal<Vorwahl>,
    /// Aufteilung der Arbeitsfläche.
    pub felder: Signal<Felder>,
}

/// Das Fenster: Stil, Kopfleiste, Arbeitsfläche. Der Wechsel der Sprache zeichnet alles
/// darunter neu; der Zustand des Fensters bleibt, weil er hier oben liegt.
#[component]
pub fn Fenster() -> Element {
    let zustand = use_context_provider(|| Fensterzustand {
        vorwahl: Signal::new(Vorwahl::default()),
        felder: Signal::new(Felder::default()),
    });
    let sprache = SPRACHE();
    rsx! {
        div { key: "{sprache.kuerzel()}", class: "app", lang: sprache.kuerzel(),
            style { {crate::STIL} }
            Kopfleiste {}
            Werkbank {
                felder: zustand.felder,
                titel_links: t!("Dateien", "Files").to_owned(),
                links: rsx! {},
                mitte: rsx! {
                    p { class: "leer", {t!("Hier entsteht das Modell.", "The model appears here.")} }
                },
                titel_rechts: t!("Eigenschaften", "Properties").to_owned(),
                rechts: rsx! {},
                titel_unten: t!("Meldungen", "Messages").to_owned(),
                unten: rsx! {},
            }
        }
    }
}

/// Die Kopfleiste: Marke, Vorwahl, rechts die Sprache.
#[component]
fn Kopfleiste() -> Element {
    let mut vorwahl = use_context::<Fensterzustand>().vorwahl;
    let jetzt = vorwahl();
    rsx! {
        header { class: "kopf", role: "banner",
            span { class: "marke", span { class: "marke-zeichen" } "wirknetz" }
            nav { class: "vorwahl",
                for v in Vorwahl::ALLE {
                    button {
                        r#type: "button",
                        class: if v == jetzt { "aktiv" },
                        onclick: move |_| vorwahl.set(v),
                        "{v.name()}"
                    }
                }
            }
            span { class: "kopf-rest" }
            Sprachwahl {}
        }
    }
}
