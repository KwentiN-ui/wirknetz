//! Eine Auswahl oder einen Katalog bearbeiten: Name, Zeilen als Text, eine Zeile dazu,
//! entfernen.

use dioxus::prelude::*;
use protokoll::{AuswahlInfo, Befehl, Katalogaenderung, Zeilen};

use super::block::Blocktext;
use super::eigenschaften::{Karte, Namensfeld, fuehre};
use super::stufen::{freie_zeile, kurz};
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
    let ist_katalog = a.katalog.is_some();
    let satz = if ist_katalog {
        let n = reihen.len();
        let sp = spalten.join(", ");
        t!(
            format!(
                "Katalog: {}, je Zeile ein Wert für {sp}. Ein Punkt oder eine Frage wählt eine Zeile.",
                if n == 1 {
                    "1 Zeile".to_owned()
                } else {
                    format!("{n} Zeilen")
                }
            ),
            format!(
                "Catalog: {}, each with a value for {sp}. A point or a question picks a row.",
                if n == 1 {
                    "1 row".to_owned()
                } else {
                    format!("{n} rows")
                }
            )
        )
    } else {
        let r = reihen.join(", ");
        t!(
            format!(
                "Auswahl ohne Zahl: {r}. Mit Spalten wird sie ein Katalog (Vorlage Katalog, oder bei einer Größe „Katalog“)."
            ),
            format!(
                "Choice without numbers: {r}. With columns it becomes a catalog (template Catalog, or “Catalog” at a quantity)."
            )
        )
    };
    // Eine neue Zeile bekommt die Werte der letzten.
    let letzte: Vec<String> = a
        .katalog
        .as_ref()
        .and_then(|t| t.zeilen.eintraege().last())
        .map_or_else(Vec::new, |z| z.werte.iter().map(|w| kurz(*w)).collect());
    let zeile_dazu = {
        let (karte, name) = (karte.clone(), name.clone());
        let neu = freie_zeile(&reihen);
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::Katalog(Katalogaenderung::ZeileAnlegen {
                    katalog: name.clone(),
                    name: neu.clone(),
                    werte: letzte.clone(),
                    nach: None,
                }),
                t!(
                    "Zeile angelegt (Strg+Z holt es zurück)",
                    "Row created (Ctrl+Z brings it back)"
                ),
            );
        }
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
            Blocktext { karte: karte.clone(), name: name.clone(), zeilen, groessen: spalten, tabelle: true, auswahl: true }
            p {
                button { r#type: "button", title: t!("Neue Zeile am Ende, mit den Werten der letzten", "New row at the end, with the values of the last one"),
                    onclick: zeile_dazu, {t!("+ Zeile", "+ Row")}
                }
            }
            button { r#type: "button", class: "entfernen", onclick: entfernen,
                if ist_katalog { {t!("Katalog entfernen", "Remove catalog")} } else { {t!("Auswahl entfernen", "Remove choice")} }
            }
        }
    }
}
