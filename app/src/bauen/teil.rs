//! Ein Teil bearbeiten: Name; Größen, die von außen benutzt werden, aber kein Anschluss
//! sind (ein Fehler: von außen geht es nur über Anschlüsse), im Baustein zum Anschluss
//! machen; auflösen; entfernen.

use dioxus::prelude::*;
use protokoll::{Befehl, Teilanschluss};

use super::eigenschaften::{Karte, Namensfeld, fuehre};
use crate::aendern;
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
    let gestrichelt: Vec<String> = anschluesse
        .iter()
        .filter(|a| !a.anschluss)
        .map(|a| a.name.clone())
        .collect();
    let ohne = anschluesse.iter().all(|a| !a.anschluss);
    let n = gestrichelt.len();
    let zu_text = if n == 1 {
        let g = gestrichelt.join("");
        t!(
            format!("{g} im Baustein zum Anschluss machen"),
            format!("make {g} a port in the component")
        )
    } else {
        t!(
            format!("{n} benutzte Größen im Baustein zu Anschlüssen machen"),
            format!("make {n} used quantities ports in the component")
        )
    };
    let zu_anschluessen = {
        let ziel = karte.ziel_im_baustein(&baustein);
        move |_| {
            aendern::fuehre(
                fenster,
                ziel.clone(),
                Befehl::Anschluss {
                    groessen: gestrichelt.clone(),
                    an: true,
                },
                t!(
                    "Im Baustein zu Anschlüssen gemacht (gilt für jedes Teil)",
                    "Made into ports in the component (applies to every part)"
                ),
            );
        }
    };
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
            if n > 0 {
                p {
                    button { r#type: "button",
                        title: t!("Rot gestrichelte Plätze sind Fehler: Von außen geht es nur über Anschlüsse (`port`). Das macht die benutzten Größen im Baustein zu Anschlüssen.", "Red dashed places are errors: from outside only ports (`port`) are reachable. This makes the used quantities ports in the component."),
                        onclick: zu_anschluessen, "{zu_text}"
                    }
                }
            }
            if ohne {
                p { class: "rest", {t!("Der Baustein hat noch keine Anschlüsse, von außen ist nichts erreichbar. Doppelklick auf das Teil öffnet ihn; dort macht der Haken „Anschluss“ an einer Größe sie zum Platz am Rand.", "The component has no ports yet, nothing is reachable from outside. Double-click the part to open it; there the “Port” tick on a quantity makes it a place at the edge.")} }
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
