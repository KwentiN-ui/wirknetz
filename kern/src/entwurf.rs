//! Entwürfe für neue Elemente: typisierte Angaben, aus denen der Kern den kanonischen Text
//! macht.
//!
//! Wer im Bild eine Größe oder einen Block anlegt, setzt keinen Modelltext aus Stücken
//! zusammen: Er füllt einen [`Entwurf`], und [`Quelltext::fuege_entwurf_ein`] schreibt das
//! Element an die passende Stelle seiner Ebene (Größen zu den Größen, Blöcke zu den
//! Blöcken, Teile zu den Teilen, Punkte zu den Punkten, sonst ans Ende der Ebene vor den
//! Abschnitt `symbol`), geprüft wie jeder neue Text und in den Spalten seiner Nachbarn.
//! Das ist eine Änderung, ein Stand. Was ein Entwurf nicht
//! ausdrücken kann (Formeln, Fälle, Tabellen), schreibt der Nutzer im Text.
//!
//! Dazu gibt der Quelltext den nächsten freien Namen einer Ebene
//! ([`Quelltext::freier_name`]) und für einen Block die Spanne seines Inhalts mit seiner
//! Wissensform ([`Quelltext::blockinhalt`]); eine Wissensform zu heben ist dann
//! [`Quelltext::ersetze`] mit dem Text des Nutzers.

use crate::bild::Bildart;

use crate::modell::{Groesse, Wissensform, groesse_text, lauf_text};
use crate::quelltext::Elementart;
#[cfg(doc)]
use crate::quelltext::Quelltext;
use crate::textstelle::Textspanne;
use crate::zeilenname::geschrieben;

/// Ein neues Element, typisiert.
#[derive(Debug, Clone, PartialEq)]
pub enum Entwurf {
    /// Eine Größe mit Name, Einheit, Art, Bereich, Wertemenge und Beschreibung, in einem
    /// Baustein auch als Anschluss ([`Groesse::mit_anschluss`]).
    Groesse(Groesse),
    /// Eine Laufgröße (`domain t [s] 0..T`) oder ein Verlauf über einer
    /// (`quantity x(t) [m]`): die Größe mit ihrer Rolle.
    Lauf {
        /// Name, Einheit und Beschreibung (beim Verlauf auch Art und Bereich).
        groesse: Groesse,
        /// Laufgröße mit Grenzen oder Verlauf über einer Laufgröße.
        angabe: Laufangabe,
    },
    /// Ein Block als Abhängigkeit zwischen Größen (`depends a, b`): Ein im Bild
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
    /// Ein Block mit einer Formel, wie der Nutzer sie schreibt (`v(0) = v0`).
    Formel {
        /// Name des Blocks.
        name: String,
        /// Die Formel.
        formel: String,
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
    /// Ein Anschluss mit Art im Baustein: `port name: Art` ([`crate::anschlussart`]).
    /// Liegt die Art in einer anderen Datei, holt [`Quelltext::fuege_teil_ein`] sie mit.
    Anschluss {
        /// Name des Anschlusses.
        name: String,
        /// Die Anschlussart.
        art: String,
    },
    /// Ein Punkt: ein benannter Satz von Werten und gewählten Zeilen, etwa aus allen
    /// Werten einer Lösung. Punkte stehen nur auf der obersten Ebene einer Datei und
    /// liegen nicht im Bild. Einzelne Werte eines bestehenden Punkts ändert
    /// [`Quelltext::setze_punktwerte`].
    Punkt {
        /// Name des Punkts.
        name: String,
        /// Die Werte: Name oder Pfad der Größe und der Wert als Text, so wie er im Text
        /// stehen soll (`50e3` bleibt `50e3`).
        werte: Vec<(String, String)>,
        /// Die Wahlen: Name oder Pfad der Auswahl und der Name der gewählten Zeile, ohne
        /// Anführungszeichen ([`crate::zeilenname`]).
        wahlen: Vec<(String, String)>,
    },
    /// Ein Katalog: Größen der Ebene als Spalten und je Zeile ein Name mit einem Wert je
    /// Spalte. Einzelne Zellen, Zeilen und Spalten eines bestehenden Katalogs ändern
    /// [`Quelltext::setze_katalogzelle`] und seine Nachbarn.
    Katalog {
        /// Name des Katalogs.
        name: String,
        /// Die Größen der Spalten.
        spalten: Vec<String>,
        /// Die Zeilen: Name (ohne Anführungszeichen, [`crate::zeilenname`]) und je Spalte
        /// der Wert als Text, so wie er im Text stehen soll.
        zeilen: Vec<(String, Vec<String>)>,
    },
    /// Eine einfache Auswahl: eine Liste von Zeilennamen ohne Spalten.
    Auswahl {
        /// Name der Auswahl.
        name: String,
        /// Die Namen der Zeilen, ohne Anführungszeichen ([`crate::zeilenname`]).
        zeilen: Vec<String>,
    },
}

/// Die Rolle einer Größe für Verläufe, in Namen und Texten: was die Zeile einer Größe
/// über `quantity name [einheit]` hinaus sagt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Laufangabe {
    /// Die Größe ist eine Laufgröße mit den Grenzen `von..bis` (Formeln in ihrer Einheit,
    /// etwa `0` und `T`).
    Laufgroesse {
        /// Untere Grenze als Text.
        von: String,
        /// Obere Grenze als Text.
        bis: String,
    },
    /// Die Größe ist eine geteilte Laufgröße ohne Spanne (`domain Time [s]`); die Spanne
    /// gibt die Frage.
    Geteilt,
    /// Die Größe verläuft über der Laufgröße dieses Namens (`x(t)`).
    Feld {
        /// Name der Laufgröße.
        lauf: String,
    },
}

impl Entwurf {
    /// Die Art des Elements im Bild; `None` für einen Punkt, der nicht im Bild liegt.
    #[must_use]
    pub fn art(&self) -> Option<Bildart> {
        match self {
            Self::Groesse(_) | Self::Lauf { .. } | Self::Anschluss { .. } => Some(Bildart::Groesse),
            Self::Abhaengigkeit { .. } | Self::Nachweis { .. } | Self::Formel { .. } => {
                Some(Bildart::Block)
            }
            Self::Teil { .. } => Some(Bildart::Teil),
            Self::Katalog { .. } => Some(Bildart::Katalog),
            Self::Auswahl { .. } => Some(Bildart::Auswahl),
            Self::Punkt { .. } => None,
        }
    }

    /// Die Art des Elements im Quelltext.
    #[must_use]
    pub fn elementart(&self) -> Elementart {
        match self {
            Self::Groesse(_) | Self::Lauf { .. } | Self::Anschluss { .. } => Elementart::Groesse,
            Self::Abhaengigkeit { .. } | Self::Nachweis { .. } | Self::Formel { .. } => {
                Elementart::Block
            }
            Self::Teil { .. } => Elementart::Teil,
            Self::Punkt { .. } => Elementart::Punkt,
            Self::Katalog { .. } => Elementart::Katalog,
            Self::Auswahl { .. } => Elementart::Auswahl,
        }
    }

    /// Der Name des Elements.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Groesse(groesse) | Self::Lauf { groesse, .. } => groesse.name(),
            Self::Abhaengigkeit { name, .. }
            | Self::Nachweis { name, .. }
            | Self::Formel { name, .. }
            | Self::Teil { name, .. }
            | Self::Anschluss { name, .. }
            | Self::Punkt { name, .. }
            | Self::Katalog { name, .. }
            | Self::Auswahl { name, .. } => name,
        }
    }

    /// Der kanonische Text des Elements ohne Zeilenende und ohne Einrückung: eine Zeile,
    /// für einen Katalog der Kopf und je Zeile eine weitere (mit `\n` getrennt, zwei
    /// Leerzeichen eingerückt).
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Groesse(groesse) => groesse_text(groesse),
            Self::Lauf { groesse, angabe } => lauf_text(groesse, angabe),
            Self::Abhaengigkeit { name, groessen } => {
                let liste: Vec<&str> = groessen.iter().map(|g| g.trim()).collect();
                format!("block {}: depends {}", name.trim(), liste.join(", "))
                    .trim_end()
                    .to_owned()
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
            Self::Formel { name, formel } => format!("block {}: {}", name.trim(), formel.trim()),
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
                format!("part {}: {}{klammer}", name.trim(), baustein.trim())
            }
            Self::Anschluss { name, art } => format!("port {}: {}", name.trim(), art.trim()),
            Self::Punkt {
                name,
                werte,
                wahlen,
            } => {
                let paare: Vec<String> =
                    werte
                        .iter()
                        .map(|(name, wert)| format!("{} = {}", name.trim(), wert.trim()))
                        .chain(wahlen.iter().map(|(name, zeile)| {
                            format!("{} = {}", name.trim(), geschrieben(zeile))
                        }))
                        .collect();
                format!("point {}: {}", name.trim(), paare.join(", "))
                    .trim_end()
                    .to_owned()
            }
            Self::Katalog {
                name,
                spalten,
                zeilen,
            } => {
                let liste = |eintraege: &[String]| {
                    let eintraege: Vec<&str> = eintraege.iter().map(|e| e.trim()).collect();
                    eintraege.join(", ")
                };
                let zeilen: Vec<String> = zeilen
                    .iter()
                    .map(|(zeile, werte)| format!("\n  {}: {}", geschrieben(zeile), liste(werte)))
                    .collect();
                format!(
                    "variants {}: {}{}",
                    name.trim(),
                    liste(spalten),
                    zeilen.concat()
                )
            }
            Self::Auswahl { name, zeilen } => {
                let zeilen: Vec<String> = zeilen
                    .iter()
                    .map(|z| format!("\n  {}", geschrieben(z)))
                    .collect();
                format!("variants {}{}", name.trim(), zeilen.concat())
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
