//! Die Struktur der offenen Datei: Größen, Bausteine und Teile als begrenzte Listen aus
//! `dienst`, neu bei jedem Stand des Ordners (auch nach Änderungen auf der Platte).
//! Erste echte Ansicht der App, als Beweis der Kette Platte → Dienst → Ansicht.

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    DateiPfad, Dateiuebersicht, EbenenFehler, GroesseInfo, Liste, Ordnerstand, UebersichtAnfrage,
};

use crate::arbeit::{Abfrage, use_abfrage};
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;

/// Die Größen, deren Name oder Beschreibung `filter` enthält, begrenzt.
#[must_use]
pub fn groessen_gefiltert<'a>(groessen: &'a [GroesseInfo], filter: &str) -> Liste<&'a GroesseInfo> {
    let filter = filter.trim().to_lowercase();
    Liste::aus(groessen.iter().filter(|g| {
        filter.is_empty()
            || g.name.als_str().to_lowercase().contains(&filter)
            || g.beschreibung.to_lowercase().contains(&filter)
    }))
}

/// Schlüssel der Abfrage: Ordner, Datei, Stand.
type Schluessel = (OrdnerZeiger, DateiPfad, Ordnerstand);

fn frage((ordner, datei, _): Schluessel) -> (DateiPfad, Result<Dateiuebersicht, EbenenFehler>) {
    let antwort = ordner.0.bestand().uebersicht(&UebersichtAnfrage {
        datei: datei.clone(),
        unter: None,
    });
    (datei, antwort)
}

/// „12 von 340 gezeigt“, wenn etwas fehlt.
fn rest<T>(l: &Liste<T>) -> Option<String> {
    (l.weggelassen() > 0).then(|| {
        format!(
            "{} {} {} {}",
            l.eintraege().len(),
            t!("von", "of"),
            l.gesamt(),
            t!("gezeigt", "shown")
        )
    })
}

/// Die Struktur der offenen Datei.
#[component]
pub fn Struktur() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut filter = use_signal(String::new);
    let abfrage = use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let offen = projekt.offen()?;
            Some((
                OrdnerZeiger(Arc::clone(&offen.projekt.ordner)),
                offen.datei.clone()?,
                (fenster.stand)(),
            ))
        },
        |k: Option<Schluessel>| k.map(frage),
    );
    let abfrage = abfrage.read();
    let (datei, uebersicht) = match &*abfrage {
        Abfrage::Laeuft => return rsx! { p { class: "leer", {t!("Lese …", "Reading …")} } },
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler", {t!("Die Struktur ließ sich nicht lesen.", "The structure could not be read.")} } };
        }
        Abfrage::Da(None) => {
            return rsx! { p { class: "leer", {t!("Links eine Datei wählen.", "Choose a file on the left.")} } };
        }
        Abfrage::Da(Some((d, u))) => (d, u),
    };
    let u = match uebersicht {
        Ok(u) => u,
        Err(EbenenFehler::KeinGuterStand { .. }) => {
            return rsx! {
                div { class: "struktur",
                    h2 { "{datei}" }
                    p { class: "meldung fehler", {t!("Die Datei hat noch keinen fehlerfreien Stand; siehe Meldungen.", "The file has no error-free state yet; see messages.")} }
                }
            };
        }
        Err(f) => return rsx! { p { class: "meldung fehler", "{f}" } },
    };
    let groessen = groessen_gefiltert(&u.groessen, &filter.read());
    let bausteine = Liste::aus(u.bausteine.iter());
    let teile = Liste::aus(u.teile.iter());
    rsx! {
        div { class: "struktur",
            h2 { "{datei}" }
            section {
                div { class: "struktur-kopf",
                    h3 { {t!("Größen", "Quantities")} span { class: "anzahl", " {u.groessen.len()}" } }
                    input {
                        r#type: "search",
                        placeholder: t!("Größen filtern", "Filter quantities"),
                        value: "{filter}",
                        oninput: move |e| filter.set(e.value()),
                    }
                }
                table {
                    thead { tr {
                        th { {t!("Beschreibung", "Description")} }
                        th { {t!("Name", "Name")} }
                        th { {t!("Einheit", "Unit")} }
                    } }
                    tbody {
                        for g in groessen.eintraege().iter().copied() {
                            tr { key: "{g.name}",
                                td { "{g.beschreibung}" }
                                td { class: "name", "{g.name}" }
                                td { class: "name", "{g.einheit}" }
                            }
                        }
                    }
                }
                if let Some(r) = rest(&groessen) { p { class: "rest", "{r}" } }
            }
            if !u.bausteine.is_empty() {
                section {
                    h3 { {t!("Bausteine", "Components")} span { class: "anzahl", " {u.bausteine.len()}" } }
                    table {
                        tbody {
                            for b in bausteine.eintraege().iter().copied() {
                                tr { key: "{b.name}",
                                    td { class: "name", "{b.name}" }
                                    td { class: "leise", {format!("{} {}", b.verwendungen, t!("Verwendungen", "uses"))} }
                                }
                            }
                        }
                    }
                    if let Some(r) = rest(&bausteine) { p { class: "rest", "{r}" } }
                }
            }
            if !u.teile.is_empty() {
                section {
                    h3 { {t!("Teile", "Parts")} span { class: "anzahl", " {u.teile.len()}" } }
                    table {
                        tbody {
                            for t in teile.eintraege().iter().copied() {
                                tr { key: "{t.pfad}",
                                    td { class: "name", "{t.name}" }
                                    td { class: "leise", "{t.baustein}" }
                                }
                            }
                        }
                    }
                    if let Some(r) = rest(&teile) { p { class: "rest", "{r}" } }
                }
            }
        }
    }
}
