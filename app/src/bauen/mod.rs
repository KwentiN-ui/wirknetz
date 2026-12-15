//! Die Vorwahl Bauen: was in den vier Feldern der Werkbank steht. Gehört dem Bauen-Strang
//! (Schritt 2); `fenster.rs` ruft nur [`felder`].

pub mod baum;
pub mod bibliothek;
pub mod bibliotheken;
pub mod block;
pub mod eigenschaften;
pub mod formelfeld;
pub mod groesse;
pub mod gruppe;
pub mod katalog;
pub mod meldungen;
pub mod potenz;
pub mod punkte;
pub mod rand;
pub mod saetze;
pub mod standard;
pub mod stufen;
pub mod teil;
pub mod teilform;
pub mod varianten;

use dioxus::prelude::*;

use crate::fenster::Felderinhalt;

/// Die Felder der Vorwahl Bauen.
#[must_use]
pub fn felder() -> Felderinhalt {
    Felderinhalt {
        titel_links: t!("Modell und Bibliothek", "Model and library").to_owned(),
        links: rsx! { bibliothek::Links {} },
        mitte: rsx! { crate::code::BauenMitte {} },
        titel_rechts: t!("Eigenschaften", "Properties").to_owned(),
        rechts: rsx! { eigenschaften::Eigenschaften {} },
        titel_unten: t!("Meldungen", "Messages").to_owned(),
        unten: rsx! { meldungen::Meldungsfeld {} },
    }
}
