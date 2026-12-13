//! Die Arbeitsfläche eines Fensters: links eine Spalte, in der Mitte das Modell, rechts eine
//! hohe Spalte und unten eine breite Zeile, wie in der heutigen Werkbank. Jedes Seitenfeld
//! lässt sich zuklappen. Die Aufteilung ist ein reiner Wert ([`Felder`]); das Raster
//! daraus rechnet Rust, nicht der Browser.

use dioxus::prelude::*;

/// Ein Seitenfeld der Arbeitsfläche (die Mitte klappt nie zu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feld {
    /// Die Spalte links.
    Links,
    /// Die hohe Spalte rechts.
    Rechts,
    /// Die Zeile unter der Mitte.
    Unten,
}

/// Breite eines zugeklappten Felds in Pixeln: Platz für den Knopf zum Aufklappen.
const ZU_PX: u16 = 34;

/// Welche Seitenfelder offen sind und wie groß sie sind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Felder {
    links_zu: bool,
    rechts_zu: bool,
    unten_zu: bool,
    /// Breite links in Pixeln (offen).
    links_px: u16,
    /// Breite rechts in Pixeln (offen).
    rechts_px: u16,
    /// Höhe unten in Pixeln (offen).
    unten_px: u16,
}

impl Default for Felder {
    fn default() -> Self {
        Self {
            links_zu: false,
            rechts_zu: false,
            unten_zu: false,
            links_px: 260,
            rechts_px: 340,
            unten_px: 200,
        }
    }
}

impl Felder {
    /// Ob `feld` zugeklappt ist.
    #[must_use]
    pub const fn zu(self, feld: Feld) -> bool {
        match feld {
            Feld::Links => self.links_zu,
            Feld::Rechts => self.rechts_zu,
            Feld::Unten => self.unten_zu,
        }
    }

    /// Klappt `feld` um.
    #[must_use]
    pub const fn umgeklappt(mut self, feld: Feld) -> Self {
        match feld {
            Feld::Links => self.links_zu = !self.links_zu,
            Feld::Rechts => self.rechts_zu = !self.rechts_zu,
            Feld::Unten => self.unten_zu = !self.unten_zu,
        }
        self
    }

    /// Das Zeichen auf dem Knopf zum Klappen: zeigt, wohin das Feld geht.
    #[must_use]
    pub const fn zeichen(self, feld: Feld) -> &'static str {
        match (feld, self.zu(feld)) {
            (Feld::Links, false) | (Feld::Rechts, true) => "◀",
            (Feld::Links, true) | (Feld::Rechts, false) => "▶",
            (Feld::Unten, false) => "▼",
            (Feld::Unten, true) => "▲",
        }
    }

    /// Das CSS-Raster der Arbeitsfläche: fünf Spalten (links, Trenner, Mitte, Trenner,
    /// rechts) und drei Zeilen (Mitte, Trenner, unten).
    #[must_use]
    pub fn raster(self) -> String {
        let breite = |zu: bool, px: u16| if zu { ZU_PX } else { px };
        format!(
            "grid-template-columns: {}px 1px minmax(0, 1fr) 1px {}px; grid-template-rows: minmax(0, 1fr) 1px {}px;",
            breite(self.links_zu, self.links_px),
            breite(self.rechts_zu, self.rechts_px),
            breite(self.unten_zu, self.unten_px),
        )
    }
}

/// Der Inhalt eines Seitenfelds: Titel und was darin steht.
#[derive(Props, Clone, PartialEq)]
pub struct WerkbankProps {
    /// Aufteilung (gehört dem Fenster).
    felder: Signal<Felder>,
    /// Titel links.
    titel_links: String,
    /// Inhalt links.
    links: Element,
    /// Das Modell in der Mitte.
    mitte: Element,
    /// Titel rechts.
    titel_rechts: String,
    /// Inhalt rechts.
    rechts: Element,
    /// Titel unten.
    titel_unten: String,
    /// Inhalt unten.
    unten: Element,
}

/// Die Arbeitsfläche.
#[component]
pub fn Werkbank(props: WerkbankProps) -> Element {
    let mut felder = props.felder;
    let f = felder();
    let klappe = move |feld: Feld| move |_| felder.set(felder().umgeklappt(feld));
    let klasse = move |feld: Feld, name: &str| {
        if f.zu(feld) {
            format!("feld {name} zu")
        } else {
            format!("feld {name}")
        }
    };
    let klapptitel = t!("Feld zu- oder aufklappen", "Collapse or expand panel");
    rsx! {
        div { class: "werkbank", style: f.raster(),
            section { class: klasse(Feld::Links, "links"),
                div { class: "feld-kopf",
                    span { class: "feld-titel", "{props.titel_links}" }
                    button { r#type: "button", class: "klappe", title: klapptitel, onclick: klappe(Feld::Links), "{f.zeichen(Feld::Links)}" }
                }
                div { class: "feld-inhalt", {props.links} }
            }
            div { class: "trenner senkrecht links" }
            section { class: "feld mitte", {props.mitte} }
            div { class: "trenner senkrecht rechts" }
            section { class: klasse(Feld::Rechts, "rechts"),
                div { class: "feld-kopf",
                    button { r#type: "button", class: "klappe", title: klapptitel, onclick: klappe(Feld::Rechts), "{f.zeichen(Feld::Rechts)}" }
                    span { class: "feld-titel", "{props.titel_rechts}" }
                }
                div { class: "feld-inhalt", {props.rechts} }
            }
            div { class: "trenner waagrecht" }
            section { class: klasse(Feld::Unten, "unten"),
                div { class: "feld-kopf",
                    span { class: "feld-titel", "{props.titel_unten}" }
                    button { r#type: "button", class: "klappe", title: klapptitel, onclick: klappe(Feld::Unten), "{f.zeichen(Feld::Unten)}" }
                }
                div { class: "feld-inhalt", {props.unten} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zugeklappt_bleibt_nur_der_knopf() {
        let f = Felder::default()
            .umgeklappt(Feld::Links)
            .umgeklappt(Feld::Unten);
        assert!(f.zu(Feld::Links) && f.zu(Feld::Unten) && !f.zu(Feld::Rechts));
        let r = f.raster();
        assert!(r.starts_with(&format!("grid-template-columns: {ZU_PX}px 1px")));
        assert!(r.ends_with(&format!("{ZU_PX}px;")));
        assert_eq!(
            f.umgeklappt(Feld::Links).umgeklappt(Feld::Unten),
            Felder::default()
        );
    }
}
