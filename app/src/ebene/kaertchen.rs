//! Kärtchen beim Überfahren eines Knotens: Beschreibung vor Formelzeichen, Einheit, Art,
//! Bereich, Formel, Plätze eines Teils.

use dioxus::prelude::*;
use protokoll::{Art, BlockForm, Ebenenelement, Laufrolle};

/// Name der Art einer Größe für Menschen; leer für „folgt“.
#[must_use]
pub fn artname(art: Art) -> &'static str {
    match art {
        Art::Waehlbar => t!("wählbar", "choosable"),
        Art::Abzudecken => t!("abzudecken", "to cover"),
        Art::Unsicher => t!("unsicher", "uncertain"),
        Art::Folgt => "",
    }
}

/// Name der Wissensform eines Blocks.
#[must_use]
pub fn formname(form: BlockForm) -> &'static str {
    match form {
        BlockForm::Ungleichung => t!("Nachweis", "Check"),
        BlockForm::Fallblock => t!("Fallblock", "Case block"),
        BlockForm::Kennlinie => t!("Kennlinie", "Curve"),
        BlockForm::Katalog => t!("Katalog", "Catalog"),
        BlockForm::Staerke => t!("Stärke", "Scaling"),
        BlockForm::Waage => t!("Waage", "Balance"),
        BlockForm::Abhaengigkeit => t!("Abhängigkeit", "Dependency"),
        BlockForm::Gleichung => t!("Gleichung", "Equation"),
    }
}

/// Inhalt des Kärtchens zu einem Element.
#[expect(clippy::too_many_lines, reason = "ein match über alle Elementarten")]
pub(crate) fn kaertchen(element: &Ebenenelement) -> Element {
    match element {
        Ebenenelement::Werkzeug(w) => rsx! {
            p { class: "kaertchen-titel",
                strong { {w.beschreibung.clone().unwrap_or_else(|| w.name.clone())} }
                " "
                code { "{w.name}" }
            }
            p { class: "kaertchen-angaben", {t!("Skizze · Doppelklick öffnet", "Sketch · double-click opens")} }
        },
        Ebenenelement::Groesse(g) => {
            let titel = if g.beschreibung.is_empty() {
                g.name.to_string()
            } else {
                g.beschreibung.clone()
            };
            let mut angaben = Vec::new();
            match &g.lauf {
                Laufrolle::Keine => {}
                Laufrolle::Laufgroesse { von, bis } => angaben.push(t!(
                    format!("Laufgröße von {von} bis {bis}"),
                    format!("Domain from {von} to {bis}")
                )),
                Laufrolle::Verlauf { lauf } => angaben.push(t!(
                    format!("Verlauf über {lauf}"),
                    format!("Field over {lauf}")
                )),
            }
            if !g.einheit.is_empty() && g.einheit != "1" {
                angaben.push(t!(
                    format!("Einheit {}", g.einheit),
                    format!("Unit {}", g.einheit)
                ));
            }
            let art = artname(g.art);
            angaben.push(if art.is_empty() {
                t!("folgt aus dem Modell", "follows from the model").to_owned()
            } else {
                art.to_owned()
            });
            if let Some(b) = g.bereich {
                let grenze = |x: Option<f64>| x.map_or_else(String::new, super::zeichnung::zelle);
                let (u, o) = (grenze(b.unten), grenze(b.oben));
                angaben.push(t!(format!("Bereich {u} … {o}"), format!("Range {u} … {o}")));
            }
            rsx! {
                p { class: "kaertchen-titel",
                    strong { "{titel}" }
                    " "
                    code { {g.lauf.zeichen(g.name.als_str())} }
                }
                p { class: "kaertchen-angaben", {angaben.join(" · ")} }
                if let Some(f) = &g.formel {
                    p { code { "{g.name} = {f}" } }
                }
            }
        }
        Ebenenelement::Block(b) => rsx! {
            p { class: "kaertchen-titel",
                strong { "{b.name}" }
                " "
                span { class: "rest", {formname(b.form)} }
            }
            p { code { "{b.formel}" } }
        },
        Ebenenelement::Auswahl(a) => rsx! {
            p { class: "kaertchen-titel",
                strong { "{a.name}" }
                " "
                span { class: "rest",
                    if a.katalog.is_some() { {t!("Katalog", "Catalog")} } else { {t!("Auswahl", "Choice")} }
                }
            }
        },
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            gleichgesetzt,
            anschluesse,
            ..
        } => {
            // Übergaben an Plätze stehen bei den Plätzen; nur die übrigen hier.
            let uebrige: Vec<_> = gleichgesetzt
                .iter()
                .filter(|g| !anschluesse.iter().any(|a| a.name == g.innen))
                .collect();
            rsx! {
                p { class: "kaertchen-titel",
                    strong { "{name}" }
                    " "
                    span { class: "rest",
                        {t!(format!("Teil aus Baustein {baustein}, {verwendungen}× verwendet"), format!("Part from component {baustein}, used {verwendungen}×"))}
                    }
                }
                if !anschluesse.is_empty() {
                    p { class: "rest", {t!("Anschlüsse:", "Ports:")} }
                    ul { class: "kaertchen-liste",
                        for a in anschluesse.iter() {
                            li { class: if a.anschluss { "" } else { "gestrichelt" },
                                code { "{a.name}" }
                                match &a.aussen {
                                    Some(g) => rsx! { " = {g}" },
                                    None => rsx! { {t!(" offen", " open")} },
                                }
                            }
                        }
                    }
                }
                if !uebrige.is_empty() {
                    ul { class: "kaertchen-liste",
                        for g in uebrige {
                            li { code { "{g.innen}" } " = " code { "{g.aussen}" } }
                        }
                    }
                }
                p { class: "rest", {t!("Doppelklick öffnet die Ebene des Teils.", "Double-click opens the part's level.")} }
            }
        }
    }
}
