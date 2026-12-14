//! Aufklappbare Abschnitte der linken Spalte und ihr Reiter. Ob ein Abschnitt offen ist,
//! steht im Fensterzustand ([`Spaltenzustand`]), damit es Sprach- und Vorwahlwechsel
//! überlebt; ohne Wahl der Nutzerin gilt der Standard des Abschnitts.

use std::collections::BTreeMap;

use dioxus::prelude::*;

use super::Fragelage;

/// Ein aufklappbarer Abschnitt der linken Spalte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Art {
    /// Die Punkte des Modells.
    Punkte,
    /// Die diskreten Wahlen.
    Wahlen,
    /// Die Nachweise der Frage.
    Nachweise,
    /// Zusatzblöcke und Zusatzgrößen.
    Zusaetze,
}

/// Der Reiter der linken Spalte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reiter {
    /// Die Frage: Größen, Punkte, Nachweise, Zusätze.
    #[default]
    Frage,
    /// Die Vorgabe der Suche nach dem Besten.
    Bestes,
}

/// Reiter und Auf/Zu der Abschnitte.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Spaltenzustand {
    /// Der offene Reiter.
    pub reiter: Reiter,
    /// Welche Größen die Liste zeigt.
    pub sicht: super::groessenliste::Sicht,
    /// Gezogene Höhe der Größenliste in Pixeln; ohne Zug die Vorgabe im Stil.
    pub liste_hoehe: Option<f64>,
    /// Was die Nutzerin je Abschnitt gewählt hat (`true` offen).
    gewaehlt: BTreeMap<Art, bool>,
}

impl Spaltenzustand {
    /// Ob `art` offen ist; ohne Wahl `standard`.
    #[must_use]
    pub fn offen(&self, art: Art, standard: bool) -> bool {
        self.gewaehlt.get(&art).copied().unwrap_or(standard)
    }

    /// Klappt `art` um, ausgehend vom gezeigten Zustand.
    pub fn klappe(&mut self, art: Art, standard: bool) {
        let jetzt = self.offen(art, standard);
        self.gewaehlt.insert(art, !jetzt);
    }
}

/// Ein Abschnitt mit Kopf zum Auf- und Zuklappen.
#[component]
pub fn Abschnitt(
    art: Art,
    titel: String,
    #[props(default)] anzahl: Option<usize>,
    #[props(default = true)] standard: bool,
    #[props(default)] hinweis: Option<String>,
    children: Element,
) -> Element {
    let lage = Fragelage::hole();
    let mut spalte = lage.zustand().spalte;
    let offen = spalte.read().offen(art, standard);
    rsx! {
        div { class: "abschnitt",
            button {
                r#type: "button",
                class: "abschnitt-kopf",
                "aria-expanded": offen,
                title: hinweis.unwrap_or_default(),
                onclick: move |_| spalte.with_mut(|s| s.klappe(art, standard)),
                span { class: "klappzeichen", if offen { "▾" } else { "▸" } }
                "{titel}"
                if let Some(n) = anzahl { span { class: "anzahl", " ({n})" } }
            }
            if offen { {children} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auf_und_zu_bleibt_gewaehlt() {
        let mut s = Spaltenzustand::default();
        assert!(s.offen(Art::Punkte, true));
        assert!(!s.offen(Art::Zusaetze, false));
        s.klappe(Art::Punkte, true);
        assert!(!s.offen(Art::Punkte, true));
        // Die Wahl gilt auch, wenn sich der Standard ändert (Zusätze bekommen Inhalt).
        s.klappe(Art::Zusaetze, false);
        assert!(s.offen(Art::Zusaetze, true));
        s.klappe(Art::Zusaetze, true);
        assert!(!s.offen(Art::Zusaetze, true));
    }
}
