//! Eine Variantentabelle in den Eigenschaften: Name, kurz was sie ist, die Zeile am
//! Punkt, „In Varianten bearbeiten“ und entfernen. Bearbeitet wird im Reiter Varianten.

use dioxus::prelude::*;
use protokoll::{AuswahlInfo, Befehl, Zeilen};

use super::eigenschaften::{Karte, Namensfeld, fuehre};
use crate::fenster::Fensterzustand;

/// Das Formular einer Auswahl oder eines Katalogs.
#[component]
pub fn AuswahlBearbeiten(karte: Karte, a: AuswahlInfo, zeilen: Zeilen) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = a.name.to_string();
    let spalten: Vec<String> = a.katalog.as_ref().map_or_else(Vec::new, |t| {
        t.spalten.iter().map(ToString::to_string).collect()
    });
    let reihen: Vec<String> = a
        .zeilen
        .eintraege()
        .iter()
        .map(ToString::to_string)
        .collect();
    let n = reihen.len();
    let zeilenzahl = t!(
        if n == 1 {
            "1 Zeile".to_owned()
        } else {
            format!("{n} Zeilen")
        },
        if n == 1 {
            "1 row".to_owned()
        } else {
            format!("{n} rows")
        }
    );
    let satz = if spalten.is_empty() {
        t!(
            format!("Variantentabelle ohne Spalten, {zeilenzahl}: eine Wahl ohne Werte."),
            format!("Variant table without columns, {zeilenzahl}: a pick without values.")
        )
    } else {
        let sp = spalten.join(", ");
        t!(
            format!(
                "Variantentabelle, {zeilenzahl}, je Zeile ein Wert für {sp}. Ein Punkt oder eine Frage wählt eine Zeile."
            ),
            format!(
                "Variant table, {zeilenzahl}, each with a value for {sp}. A point or a question picks a row."
            )
        )
    };
    let am_punkt = a.am_punkt.as_ref().map(ToString::to_string);
    let oeffnen = {
        let name = name.clone();
        move |_| crate::bauen::varianten::zeige_tabelle(fenster, &name)
    };
    let entfernen = {
        let (karte, name) = (karte.clone(), name.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::Entfernen(vec![format!("auswahl:{name}")]),
                t!(
                    "Entfernt (Strg+Z holt es zurück)",
                    "Removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    rsx! {
        div { class: "bearbeiten",
            label { class: "eigenschaft-feld", span { {t!("Name", "Name")} }
                Namensfeld { karte: karte.clone(), art: "auswahl", name: name.clone() }
            }
            p { class: "rest", "{satz}" }
            if let Some(z) = am_punkt {
                p { {t!("Am Punkt gewählt: ", "Picked at the point: ")} strong { class: "mono", "{z}" } }
            }
            p {
                button { r#type: "button", onclick: oeffnen, {t!("In Varianten bearbeiten", "Edit in Variants")} }
            }
            button { r#type: "button", class: "entfernen", onclick: entfernen,
                {t!("Tabelle entfernen", "Remove table")}
            }
        }
    }
}
