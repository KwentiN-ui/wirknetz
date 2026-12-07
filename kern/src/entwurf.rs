//! Entwürfe für neue Elemente: typisierte Angaben, aus denen der Kern den kanonischen Text
//! macht.
//!
//! Wer im Bild eine Größe oder einen Block anlegt, setzt keinen Modelltext aus Stücken
//! zusammen: Er füllt einen [`Entwurf`], und [`Quelltext::fuege_entwurf_ein`] schreibt das
//! Element an die passende Stelle seiner Ebene (Größen zu den Größen, Blöcke zu den
//! Blöcken, Teile zu den Teilen, sonst ans Ende der Ebene vor den Abschnitt `bild`),
//! geprüft wie jeder neue Text, in den Spalten seiner Nachbarn und auf Wunsch mit seiner
//! Zeile im Abschnitt `bild`. Das ist eine Änderung, ein Stand. Was ein Entwurf nicht
//! ausdrücken kann (Formeln, Fälle, Tabellen), schreibt der Nutzer im Text.
//!
//! Dazu gibt der Quelltext den nächsten freien Namen einer Ebene
//! ([`Quelltext::freier_name`]) und für einen Block die Spanne seines Inhalts mit seiner
//! Wissensform ([`Quelltext::blockinhalt`]); eine Wissensform zu heben ist dann
//! [`Quelltext::ersetze`] mit dem Text des Nutzers.

use crate::bild::Bildart;
use crate::modell::{Groesse, Wissensform, groesse_text};
#[cfg(doc)]
use crate::quelltext::Quelltext;
use crate::textstelle::Textspanne;

/// Ein neues Element, typisiert.
#[derive(Debug, Clone, PartialEq)]
pub enum Entwurf {
    /// Eine Größe mit Name, Einheit, Art, Bereich, Wertemenge und Beschreibung, in einem
    /// Baustein auch als Anschluss ([`Groesse::mit_anschluss`]).
    Groesse(Groesse),
    /// Ein Block als Abhängigkeit zwischen Größen (`abhaengig a, b`): Ein im Bild
    /// gezogener Block ist eine Abhängigkeit.
    Abhaengigkeit {
        /// Name des Blocks.
        name: String,
        /// Die beteiligten Größen (Namen oder Pfade der Ebene).
        groessen: Vec<String>,
    },
    /// Ein Nachweis `links <= rechts`.
    Nachweis {
        /// Name des Blocks.
        name: String,
        /// Die linke Seite, eine Formel oder ein Name.
        links: String,
        /// Die rechte Seite.
        rechts: String,
    },
    /// Ein Teil eines Bausteins.
    Teil {
        /// Name des Teils.
        name: String,
        /// Der Baustein.
        baustein: String,
        /// Die Übergaben: Größe oder Auswahl im Baustein und die außen, der sie
        /// gleichgesetzt ist.
        uebergaben: Vec<(String, String)>,
    },
}

impl Entwurf {
    /// Die Art des Elements im Bild.
    #[must_use]
    pub fn art(&self) -> Bildart {
        match self {
            Self::Groesse(_) => Bildart::Groesse,
            Self::Abhaengigkeit { .. } | Self::Nachweis { .. } => Bildart::Block,
            Self::Teil { .. } => Bildart::Teil,
        }
    }

    /// Der Name des Elements.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Groesse(groesse) => groesse.name(),
            Self::Abhaengigkeit { name, .. }
            | Self::Nachweis { name, .. }
            | Self::Teil { name, .. } => name,
        }
    }

    /// Der kanonische Text des Elements, eine Zeile ohne Zeilenende und ohne Einrückung.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Groesse(groesse) => groesse_text(groesse),
            Self::Abhaengigkeit { name, groessen } => {
                let liste: Vec<&str> = groessen.iter().map(|g| g.trim()).collect();
                format!("block {}: abhaengig {}", name.trim(), liste.join(", "))
            }
            Self::Nachweis {
                name,
                links,
                rechts,
            } => format!(
                "block {}: {} <= {}",
                name.trim(),
                links.trim(),
                rechts.trim()
            ),
            Self::Teil {
                name,
                baustein,
                uebergaben,
            } => {
                let paare: Vec<String> = uebergaben
                    .iter()
                    .map(|(innen, aussen)| format!("{} = {}", innen.trim(), aussen.trim()))
                    .collect();
                let klammer = if paare.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", paare.join(", "))
                };
                format!("teil {}: {}{klammer}", name.trim(), baustein.trim())
            }
        }
    }
}

/// Der Inhalt eines Blocks im Text: was [`Quelltext::ersetze`] austauscht, wenn seine
/// Wissensform gehoben wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Blockinhalt {
    /// Der Inhalt hinter dem Doppelpunkt, ohne Leerraum am Rand und ohne Kommentar; bei
    /// Fallblock, Stufentabelle und Kennlinie bis zum Ende ihrer letzten Zeile.
    pub spanne: Textspanne,
    /// Die Wissensform, am Text erkannt.
    pub wissensform: Wissensform,
}
