//! Ein Fenster der App: sein Zustand und sein Aufbau (Kopfleiste über der Arbeitsfläche).
//!
//! Was in der Leptos-Oberfläche in der Adresse stand (Vorwahl, offene Datei, Auswahl), ist
//! hier ein typisierter Zustand je Fenster ([`Fensterzustand`]). Er liegt über dem Wechsel
//! der Sprache, der alles darunter neu zeichnet: Was einen Sprachwechsel überleben soll,
//! gehört hierher, nicht in lokale Signale einer Ansicht.

use dioxus::prelude::*;
use protokoll::Ordnerstand;

use crate::auswahl::Auswahl;
use crate::ebene::Ebenenstand;
use crate::projekt::{Projektzustand, Startziel, oeffne, waehle_ordner};
use crate::sprache::{SPRACHE, Sprachwahl};
use crate::start::Startseite;
use crate::werkbank::{Felder, Werkbank};
use crate::zeiger::Kamera;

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
    /// Was gewählt ist; gehört zur offenen Datei (leer nach Wechsel von Datei oder Projekt).
    pub auswahl: Signal<Auswahl>,
    /// Kamera des Ebenenbilds; gehört zur offenen Datei (zurückgesetzt beim Wechsel).
    pub kamera: Signal<Kamera>,
    /// Offene Ebene und was ihr Bild behält (gemerkte Kameras, Schalter, Baum); gehört
    /// zur offenen Datei. Gehört dem Bauen-Strang, Fragen liest es nur.
    pub ebene: Signal<Ebenenstand>,
    /// Die Fragen je Datei und die Antwort auf die offene (Vorwahl Fragen).
    pub fragen: crate::fragen::Fragenzustand,
}

impl Fensterzustand {
    /// Setzt zurück, was zur offenen Datei gehört (Auswahl, Kamera, Ebene). `projekt.rs` ruft das
    /// bei jedem Wechsel der Datei oder des Projekts.
    pub fn datei_gewechselt(self) {
        let Self {
            mut auswahl,
            mut kamera,
            mut ebene,
            ..
        } = self;
        auswahl.set(Auswahl::default());
        kamera.set(Kamera::default());
        ebene.set(Ebenenstand::default());
    }
}

/// Was eine Vorwahl in die vier Felder der Werkbank legt.
pub struct Felderinhalt {
    /// Titel links.
    pub titel_links: String,
    /// Inhalt links.
    pub links: Element,
    /// Das Modell in der Mitte.
    pub mitte: Element,
    /// Titel rechts.
    pub titel_rechts: String,
    /// Inhalt rechts.
    pub rechts: Element,
    /// Titel unten.
    pub titel_unten: String,
    /// Inhalt unten.
    pub unten: Element,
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
        auswahl: Signal::new(Auswahl::default()),
        kamera: Signal::new(Kamera::default()),
        ebene: Signal::new(Ebenenstand::default()),
        fragen: crate::fragen::Fragenzustand::neu(),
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
    // Ein `key` wirkt nur in einer Liste: Als Liste aus einem Eintrag baut der Wechsel der
    // Sprache alles darunter wirklich neu (ein einzelnes Element mit `key` behielt seine
    // Kinder, und Bauteile ohne geänderte Eigenschaften zeigten die alte Sprache).
    rsx! {
        for sprache in std::iter::once(sprache) {
        div { key: "{sprache.kuerzel()}", class: "app", lang: sprache.kuerzel(),
            style { {crate::STIL} }
            Kopfleiste {}
            if offen {
                {
                    // Jede Vorwahl liefert ihre Felder aus ihrem eigenen Modul.
                    let f = match (zustand.vorwahl)() {
                        Vorwahl::Bauen => crate::bauen::felder(),
                        Vorwahl::Fragen => crate::fragen::felder(),
                    };
                    rsx! {
                        Werkbank {
                            felder: zustand.felder,
                            titel_links: f.titel_links,
                            links: f.links,
                            mitte: f.mitte,
                            titel_rechts: f.titel_rechts,
                            rechts: f.rechts,
                            titel_unten: f.titel_unten,
                            unten: f.unten,
                        }
                    }
                }
            } else {
                Startseite {}
            }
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
