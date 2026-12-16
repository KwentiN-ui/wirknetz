//! Die Achseneinheiten im Kopf einer Skizze: `[m]` für eine Einheit, `[m, N/m]` für eine
//! gezeichnete Kurve mit eigener Einheit je Achse. Die zweite Einheit lässt sich setzen,
//! ändern und entfernen; was die Skizze dann nicht mehr lesen kann (Maße in der alten Einheit,
//! Bögen bei zwei Einheiten), lehnt der Kern mit seinem Satz ab.

use dioxus::prelude::*;
use protokoll::{Skizzenbefehl, Werkzeugbefehl, Werkzeugeigen};

use super::sende;
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;

/// Der Befehl, der die Einheiten im Kopf setzt.
#[must_use]
pub fn befehl(x: &str, y: Option<&str>) -> Werkzeugbefehl {
    Werkzeugbefehl::Eigen(Werkzeugeigen::Skizze(Skizzenbefehl::Einheiten {
        x: x.trim().to_owned(),
        y: y.map(|y| y.trim().to_owned()),
    }))
}

/// Die Einheiten als Kopf: `[x]` oder `[x, y]`, dazu die Knöpfe zum Setzen und Entfernen.
#[component]
pub fn Achseneinheiten(x: String, y: Option<String>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut offen = use_signal(|| false);
    let text = use_signal(String::new);
    let kopf = match &y {
        Some(y) => format!("[{x}, {y}]"),
        None => format!("[{x}]"),
    };
    let hat_y = y.is_some();
    let uebernehmen = {
        let x = x.clone();
        use_callback(move |()| {
            let neu = text.peek().trim().to_owned();
            if neu.is_empty() {
                return;
            }
            sende(
                fenster,
                befehl(&x, Some(&neu)),
                t!(
                    "Einheit der y-Achse gesetzt (Strg+Z nimmt sie zurück)",
                    "y-axis unit set (Ctrl+Z takes it back)"
                ),
            );
            offen.set(false);
            crate::tasten::fokus_zurueck();
        })
    };
    rsx! {
        span { class: "einheit", "{kopf}" }
        button {
            r#type: "button",
            class: "klein werkzeug-einheit-knopf",
            title: if hat_y {
                t!("Einheit der y-Achse ändern", "Change the y-axis unit")
            } else {
                t!(
                    "Zweite Einheit für die y-Achse setzen, z. B. N/m: dann ist die Skizze eine gezeichnete Kurve",
                    "Set a second unit for the y axis, e.g. N/m: the sketch then is a drawn curve"
                )
            },
            onclick: {
                let y = y.clone();
                move |_| {
                    let mut text = text;
                    text.set(y.clone().unwrap_or_default());
                    offen.set(!offen());
                }
            },
            if hat_y { {t!("y-Einheit", "y unit")} } else { {t!("+ y-Einheit", "+ y unit")} }
        }
        if hat_y {
            button {
                r#type: "button",
                class: "klein werkzeug-einheit-knopf",
                title: t!(
                    "Zurück zu einer einzigen Einheit für beide Achsen (geht nur, wenn nichts dagegen spricht)",
                    "Back to a single unit for both axes (only if nothing speaks against it)"
                ),
                onclick: {
                    let x = x.clone();
                    move |_| {
                        sende(
                            fenster,
                            befehl(&x, None),
                            t!(
                                "Eine Einheit für beide Achsen (Strg+Z nimmt es zurück)",
                                "One unit for both axes (Ctrl+Z takes it back)"
                            ),
                        );
                    }
                },
                {t!("eine Einheit", "one unit")}
            }
        }
        if offen() {
            span { class: "werkzeug-einheit-feld",
                Eingabefeld {
                    wert: text,
                    platzhalter: "N/m",
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Enter {
                            e.prevent_default();
                            uebernehmen.call(());
                        } else if e.key() == Key::Escape {
                            offen.set(false);
                        }
                    },
                }
                button {
                    r#type: "button",
                    class: "klein haupt",
                    onclick: move |_| uebernehmen.call(()),
                    {t!("Setzen", "Set")}
                }
            }
        }
    }
}
