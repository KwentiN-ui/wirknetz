//! Die Startseite eines Fensters ohne Projekt: Ordner öffnen, zuletzt geöffnete Ordner.

use dioxus::prelude::*;

use crate::fenster::Fensterzustand;
use crate::projekt::{Projektzustand, Startziel, oeffne, ordnername, waehle_ordner};

/// Die Startseite; zeigt auch, was beim Öffnen gerade passiert oder schiefging.
#[component]
pub fn Startseite() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut zuletzt = use_signal(|| crate::einstellungen::lies().zuletzt);
    let zustand = fenster.projekt.read().clone();
    rsx! {
        div { class: "startseite",
            h1 { {t!("Projekt öffnen", "Open project")} }
            p { class: "leise",
                {t!(
                    "Ein Projekt ist ein Ordner mit .wn-Dateien, gern mit git versioniert. Änderungen auf der Platte übernimmt wirknetz sofort.",
                    "A project is a folder of .wn files, ideally versioned with git. wirknetz picks up changes on disk right away."
                )}
            }
            match &zustand {
                Projektzustand::Oeffnet { wurzel } => rsx! {
                    p { class: "meldung hinweis", {t!("Lese ", "Reading ")} code { "{wurzel.display()}" } " …" }
                },
                Projektzustand::Fehler { wurzel, meldung } => rsx! {
                    p { class: "meldung fehler", code { "{wurzel.display()}" } ": {meldung}" }
                },
                Projektzustand::Keins | Projektzustand::Offen(_) => rsx! {},
            }
            button { r#type: "button", class: "primaer", onclick: move |_| waehle_ordner(fenster),
                {t!("Ordner öffnen …", "Open folder …")}
            }
            if !zuletzt.read().is_empty() {
                h3 { {t!("Zuletzt geöffnet", "Recently opened")} }
                ul { class: "zuletzt",
                    for ordner in zuletzt.read().iter().cloned() {
                        li { key: "{ordner.display()}",
                            button {
                                r#type: "button",
                                class: "zuletzt-ordner",
                                title: "{ordner.display()}",
                                onclick: {
                                    let ordner = ordner.clone();
                                    move |_| oeffne(fenster, Startziel { wurzel: ordner.clone(), datei: None })
                                },
                                span { class: "zuletzt-name", {ordnername(&ordner)} }
                                span { class: "zuletzt-pfad", "{ordner.display()}" }
                            }
                            button {
                                r#type: "button",
                                class: "klappe",
                                title: t!("Aus der Liste nehmen", "Remove from list"),
                                onclick: {
                                    let ordner = ordner.clone();
                                    move |_| {
                                        crate::einstellungen::aendere(|e| e.vergiss(&ordner));
                                        zuletzt.set(crate::einstellungen::lies().zuletzt);
                                    }
                                },
                                "✕"
                            }
                        }
                    }
                }
            }
        }
    }
}
