//! Kurzreferenz des Textformats neben dem Code. Die Inhalte stehen in
//! `protokoll::kurzreferenz` (gemeinsam mit der Leptos-Oberfläche); jeder Eintrag lässt
//! sich an der Schreibmarke einfügen.

use dioxus::prelude::*;
use protokoll::kurzreferenz::ABSCHNITTE;

/// Die Kurzreferenz; `einfuegen` setzt den Text eines Eintrags an die Schreibmarke.
#[component]
pub fn Kurzreferenz(einfuegen: EventHandler<String>) -> Element {
    let sprache = crate::sprache::aktuell();
    rsx! {
        aside {
            class: "kurzreferenz",
            "aria-label": t!("Kurzreferenz des Textformats", "Quick reference of the text format"),
            for (titel , eintraege) in ABSCHNITTE.iter() {
                details { open: true,
                    summary { {titel.in_sprache(sprache)} }
                    ul {
                        for e in eintraege.iter() {
                            li {
                                div { class: "ref-kopf",
                                    b { {e.titel.in_sprache(sprache)} }
                                    button {
                                        r#type: "button",
                                        class: "klein",
                                        title: t!("an der Schreibmarke einfügen", "insert at the cursor"),
                                        onclick: move |_| einfuegen.call(e.text.to_owned()),
                                        {t!("einfügen", "insert")}
                                    }
                                }
                                p { {e.satz.in_sprache(sprache)} }
                                pre { {e.text} }
                            }
                        }
                    }
                }
            }
        }
    }
}
