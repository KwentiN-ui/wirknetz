//! Die Vorwahl Bauen: was in den vier Feldern der Werkbank steht. Gehört dem Bauen-Strang
//! (Schritt 2); `fenster.rs` ruft nur [`felder`].

pub mod baum;
pub mod block;
pub mod eigenschaften;
pub mod formelfeld;
pub mod groesse;
pub mod katalog;
pub mod potenz;
pub mod saetze;
pub mod stufen;
pub mod teil;

use dioxus::prelude::*;

use crate::arbeit::Abfrage;
use crate::dateiwahl::{fehlertext, use_dateiliste};
use crate::ebene::Ebenenansicht;
use crate::fenster::{Felderinhalt, Fensterzustand};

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
        unten: rsx! { Meldungszahl {} },
    }
}

/// Die Meldungen der offenen Datei, vorerst als Zahl.
#[component]
fn Meldungszahl() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let liste = use_dateiliste();
    let datei = fenster.projekt.read().offen().and_then(|o| o.datei.clone());
    let liste = liste.read();
    let eintrag = match (&*liste, &datei) {
        (Abfrage::Da(Some(l)), Some(d)) => l.dateien.iter().find(|e| &e.pfad == d),
        _ => None,
    };
    let text = eintrag.map(fehlertext).unwrap_or_default();
    rsx! {
        p { class: if text.is_empty() { "leise" } else { "meldung fehler" },
            if text.is_empty() { {t!("Keine Meldungen.", "No messages.")} } else { "{text}" }
        }
    }
}
