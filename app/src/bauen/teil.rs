//! Ein Teil bearbeiten: Name; auflösen; entfernen.

use dioxus::prelude::*;
use protokoll::{Befehl, Teilanschluss};

use super::eigenschaften::{Karte, Namensfeld, fuehre};
use crate::fenster::Fensterzustand;

/// Das Formular eines Teils.
#[component]
pub fn TeilBearbeiten(
    karte: Karte,
    name: String,
    baustein: String,
    anschluesse: Vec<Teilanschluss>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let ohne = anschluesse.iter().all(|a| !a.anschluss);
    let aufloesen = {
        let name = name.clone();
        move |_| crate::ebene::aktion::aufloesen(fenster, name.clone())
    };
    let entfernen = {
        let (karte, name) = (karte.clone(), name.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::Entfernen(vec![format!("teil:{name}")]),
                t!(
                    "Teil entfernt (Strg+Z holt es zurück)",
                    "Part removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    rsx! {
        div { class: "bearbeiten",
            label { class: "eigenschaft-feld", span { {t!("Name", "Name")} }
                Namensfeld { karte: karte.clone(), art: "teil", name: name.clone() }
            }
            if ohne {
                p { class: "rest", {t!("Der Baustein hat noch keine Anschlüsse: Jede seiner Größen ist von außen erreichbar (`teil.größe`). Der Haken „Anschluss“ an einer Größe macht sie zusätzlich zum Platz am Rand.", "The component has no ports yet: every quantity of it is reachable from outside (`part.quantity`). The “Port” tick on a quantity also makes it a place at the edge.")} }
            }
            p {
                button { r#type: "button",
                    title: t!("Der Inhalt des Teils kommt auf diese Ebene, das Teil fällt weg. Erst kommt eine Vorschau.", "The part's content comes to this level, the part goes away. A preview comes first."),
                    onclick: aufloesen, {t!("Auflösen …", "Dissolve …")}
                }
            }
            button { r#type: "button", class: "entfernen", onclick: entfernen, {t!("Teil entfernen", "Remove part")} }
        }
    }
}
