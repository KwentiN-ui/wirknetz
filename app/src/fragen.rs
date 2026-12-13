//! Die Vorwahl Fragen: was in den vier Feldern der Werkbank steht. Gehört dem Fragen-Strang
//! (Schritt 3); `fenster.rs` ruft nur [`felder`]. Vorerst ein Platzhalter.

use dioxus::prelude::*;

use crate::dateiwahl::Dateiwahl;
use crate::fenster::Felderinhalt;

/// Die Felder der Vorwahl Fragen.
#[must_use]
pub fn felder() -> Felderinhalt {
    Felderinhalt {
        titel_links: t!("Dateien", "Files").to_owned(),
        links: rsx! { Dateiwahl {} },
        mitte: rsx! {
            p { class: "leer", {t!("Hier entsteht die Frage an das Modell.", "The question to the model appears here.")} }
        },
        titel_rechts: t!("Antwort", "Answer").to_owned(),
        rechts: rsx! {},
        titel_unten: t!("Verlauf", "Course").to_owned(),
        unten: rsx! {},
    }
}
