//! Die Vorwahl Bauen: was in den vier Feldern der Werkbank steht. Gehört dem Bauen-Strang
//! (Schritt 2); `fenster.rs` ruft nur [`felder`].

pub mod baum;
pub mod block;
pub mod eigenschaften;
pub mod formelfeld;
pub mod groesse;
pub mod katalog;
pub mod meldungen;
pub mod potenz;
pub mod saetze;
pub mod stufen;
pub mod teil;

use dioxus::prelude::*;

use crate::ebene::Ebenenansicht;
use crate::fenster::Felderinhalt;

use baum::Baum;

/// Die Felder der Vorwahl Bauen.
#[must_use]
pub fn felder() -> Felderinhalt {
    Felderinhalt {
        titel_links: t!("Aufbau", "Structure").to_owned(),
        links: rsx! { Baum {} },
        mitte: rsx! { Ebenenansicht { bearbeiten: true } },
        titel_rechts: t!("Eigenschaften", "Properties").to_owned(),
        rechts: rsx! { eigenschaften::Eigenschaften {} },
        titel_unten: t!("Meldungen", "Messages").to_owned(),
        unten: rsx! { meldungen::Meldungsfeld {} },
    }
}
