//! Ein Fenster der App: sein Zustand und sein Aufbau (Kopfleiste über der Arbeitsfläche).
//!
//! Was in der Leptos-Oberfläche in der Adresse stand (Vorwahl, offene Datei, Auswahl), ist
//! hier ein typisierter Zustand je Fenster ([`Fensterzustand`]). Er liegt über dem Wechsel
//! der Sprache, der alles darunter neu zeichnet: Was einen Sprachwechsel überleben soll,
//! gehört hierher, nicht in lokale Signale einer Ansicht.

use dioxus::prelude::*;
use protokoll::Ordnerstand;

use crate::arbeit::Abfrage;
use crate::dateiwahl::{Dateiwahl, fehlertext, use_dateiliste};
use crate::projekt::{Projektzustand, Startziel, oeffne, waehle_ordner};
use crate::sprache::{SPRACHE, Sprachwahl};
use crate::start::Startseite;
use crate::struktur::Struktur;
use crate::werkbank::{Felder, Werkbank};

/// Die zwei Vorwahlen der Werkbank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Vorwahl {
    /// Das Modell bauen: Ebene, Code, Punkte.
    #[default]
    Bauen,
    /// Fragen an das Modell stellen.
    Fragen,
}

impl Vorwahl {
    /// Alle in der Reihenfolge der Leiste.
    pub const ALLE: [Self; 2] = [Self::Bauen, Self::Fragen];

    /// Name auf dem Knopf.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Bauen => t!("Bauen", "Build"),
            Self::Fragen => t!("Fragen", "Ask"),
        }
    }
}

/// Der Zustand eines Fensters. Die Signale gehören dem Fenster; Ansichten bekommen sie
/// über den Kontext.
#[derive(Clone, Copy)]
pub struct Fensterzustand {
    /// Projekt und offene Datei.
    pub projekt: Signal<Projektzustand>,
    /// Stand des Ordners im offenen Projekt; steigt bei jeder Änderung, auch von außen.
    /// Abfragen nehmen ihn in ihren Schlüssel und fragen dann neu.
    pub stand: Signal<Ordnerstand>,
    /// Gewählte Vorwahl.
    pub vorwahl: Signal<Vorwahl>,
    /// Aufteilung der Arbeitsfläche.
    pub felder: Signal<Felder>,
}

/// Womit das erste Fenster startet (aus der Befehlszeile oder dem zuletzt offenen Ordner).
#[derive(Clone)]
pub struct Start(pub Option<Startziel>);

/// Das Fenster: Stil, Kopfleiste, Startseite oder Arbeitsfläche. Der Wechsel der Sprache
/// zeichnet alles darunter neu; der Zustand des Fensters bleibt, weil er hier oben liegt.
#[component]
pub fn Fenster() -> Element {
    let zustand = use_context_provider(|| Fensterzustand {
        projekt: Signal::new(Projektzustand::Keins),
        stand: Signal::new(Ordnerstand::ANFANG),
        vorwahl: Signal::new(Vorwahl::default()),
        felder: Signal::new(Felder::default()),
    });
    use_hook(move || {
        if let Some(ziel) = try_consume_context::<Start>().and_then(|s| s.0) {
            oeffne(zustand, ziel);
        }
    });
    // Fenstertitel: Datei und Projekt.
    use_effect(move || {
        let titel = match &*zustand.projekt.read() {
            Projektzustand::Offen(o) => match &o.datei {
                Some(d) => format!("{d} – {} – wirknetz", o.projekt.name()),
                None => format!("{} – wirknetz", o.projekt.name()),
            },
            Projektzustand::Keins
            | Projektzustand::Oeffnet { .. }
            | Projektzustand::Fehler { .. } => "wirknetz".to_owned(),
        };
        dioxus::desktop::window().set_title(&titel);
    });
    let sprache = SPRACHE();
    let offen = zustand.projekt.read().offen().is_some();
    rsx! {
        div { key: "{sprache.kuerzel()}", class: "app", lang: sprache.kuerzel(),
            style { {crate::STIL} }
            Kopfleiste {}
            if offen {
                Werkbank {
                    felder: zustand.felder,
                    titel_links: t!("Dateien", "Files").to_owned(),
                    links: rsx! { Dateiwahl {} },
                    mitte: rsx! { Struktur {} },
                    titel_rechts: t!("Eigenschaften", "Properties").to_owned(),
                    rechts: rsx! {},
                    titel_unten: t!("Meldungen", "Messages").to_owned(),
                    unten: rsx! { Meldungszahl {} },
                }
            } else {
                Startseite {}
            }
        }
    }
}

/// Die Kopfleiste: Marke, Projekt, Vorwahl, rechts die Sprache.
#[component]
fn Kopfleiste() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut vorwahl = fenster.vorwahl;
    let mut projekt = fenster.projekt;
    let jetzt = vorwahl();
    let offen = projekt.read().offen().cloned();
    rsx! {
        header { class: "kopf", role: "banner",
            span { class: "marke", span { class: "marke-zeichen" } "wirknetz" }
            if let Some(o) = &offen {
                button {
                    r#type: "button",
                    class: "projekt-knopf",
                    title: "{o.projekt.wurzel.display()}",
                    onclick: move |_| waehle_ordner(fenster),
                    {format!("📁 {}", o.projekt.name())}
                }
                button {
                    r#type: "button",
                    class: "klappe",
                    title: t!("Projekt schließen", "Close project"),
                    onclick: move |_| projekt.set(Projektzustand::Keins),
                    "✕"
                }
                nav { class: "vorwahl",
                    for v in Vorwahl::ALLE {
                        button {
                            r#type: "button",
                            class: if v == jetzt { "aktiv" },
                            onclick: move |_| vorwahl.set(v),
                            "{v.name()}"
                        }
                    }
                }
            }
            span { class: "kopf-rest" }
            Sprachwahl {}
        }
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
