//! Blockbild: die Lage rechnet der Server, der Browser zeichnet nur.

use serde::{Deserialize, Serialize};

use crate::antwort::BlockForm;

use crate::frage::Frage;
use crate::kennung::{Blockkennung, GroesseName, TeilName, TeilPfad};

/// Nummer eines Knotens in [`Lage::knoten`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KnotenNr(u32);

impl KnotenNr {
    /// Nummer zur Stelle in der Knotenliste, `None` wenn sie nicht in `u32` passt.
    #[must_use]
    pub fn aus_stelle(stelle: usize) -> Option<Self> {
        u32::try_from(stelle).ok().map(Self)
    }

    /// Stelle in der Knotenliste.
    #[must_use]
    pub fn stelle(self) -> usize {
        // u32 passt auf allen unterstützten Zielen in usize.
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// Rolle einer Größe im Bild.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BildRolle {
    /// Bekannt (links).
    Bekannt,
    /// Gesucht (hervorgehoben).
    Gesucht,
    /// Weder bekannt noch gesucht, aber im Ausschnitt.
    Zwischen,
}

/// Was ein Knoten darstellt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum KnotenArt {
    /// Eine Größe.
    Groesse {
        /// Name.
        name: GroesseName,
        /// Name im Baustein; der Knoten steht im Rahmen seines Teils.
        kurz: String,
        /// Rolle.
        rolle: BildRolle,
    },
    /// Ein Block.
    Block {
        /// Name, mit Herkunft (Modell oder Zusatzblock).
        name: Blockkennung,
        /// Name im Baustein.
        kurz: String,
        /// Wissensform; Fallblöcke und Kennlinien sehen anders aus als Gleichungen.
        form: BlockForm,
    },
    /// Eine Auswahl: ein Katalog als ein Kasten mit kleiner Tabelle (Kanten zu seinen
    /// Spaltengrößen), sonst eine eigene Form mit Kanten zu den Fallblöcken, die sie
    /// abfragen.
    Auswahl {
        /// Name.
        name: crate::AuswahlName,
        /// Die Tabelle, wenn die Auswahl ein Katalog ist; höchstens
        /// [`KATALOG_ZEILEN_BILD`] Zeilen.
        katalog: Option<crate::Katalogtabelle>,
        /// Die gewählte Zeile, falls Frage oder Punkt eine wählen.
        gewaehlt: Option<crate::ZeilenName>,
    },
    /// Ein zugeklapptes Teil als ein Kasten.
    Teil {
        /// Pfad des Teils.
        pfad: TeilPfad,
        /// Name des Teils in seinem Sichtbereich.
        name: TeilName,
        /// Name des Bausteins.
        baustein: String,
        /// Blöcke des Ausschnitts im Teil; ohne sie trägt es nur bekannte Größen bei.
        bloecke: usize,
        /// Größen des Ausschnitts im Teil.
        groessen: usize,
    },
}

/// Höchstzahl der Zeilen eines Katalogs im Blockbild.
pub const KATALOG_ZEILEN_BILD: usize = 20;

/// Ein Knoten mit seinem Mittelpunkt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Knoten {
    /// Größe oder Block.
    pub art: KnotenArt,
    /// Schicht (0 = bekannte Größen).
    pub schicht: u32,
    /// Mittelpunkt, waagerecht.
    pub x: f64,
    /// Mittelpunkt, senkrecht.
    pub y: f64,
}

/// Kante "verwendet" zwischen einem Block und einer Größe. Liegt eines der Enden in einem
/// zugeklappten Teil, zeigt die Kante auf dessen Kasten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kante {
    /// Der Block.
    pub block: KnotenNr,
    /// Die Größe.
    pub groesse: KnotenNr,
}

/// Rahmen um die Größen und Blöcke eines Rings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Kasten {
    /// Linke Kante.
    pub x: f64,
    /// Obere Kante.
    pub y: f64,
    /// Breite.
    pub breite: f64,
    /// Höhe.
    pub hoehe: f64,
}

/// Fertige Lage eines Blockbilds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lage {
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Breite der Zeichenfläche.
    pub breite: f64,
    /// Höhe der Zeichenfläche.
    pub hoehe: f64,
    /// Knoten.
    pub knoten: Vec<Knoten>,
    /// Kanten.
    pub kanten: Vec<Kante>,
    /// Kästen der Ringe.
    pub kaesten: Vec<Kasten>,
    /// Rahmen der aufgeklappten Teile, äußere vor inneren.
    pub rahmen: Vec<Rahmen>,
}

/// Rahmen eines aufgeklappten Teils um seinen Inhalt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rahmen {
    /// Lage des Rahmens.
    pub kasten: Kasten,
    /// Pfad des Teils.
    pub pfad: TeilPfad,
    /// Name des Teils in seinem Sichtbereich.
    pub name: TeilName,
    /// Name des Bausteins.
    pub baustein: String,
}

/// Anfrage des Blockbilds einer Frage: welche Teile aufgeklappt sind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BildAnfrage {
    /// Die Frage, deren Ausschnitt gezeichnet wird.
    pub frage: Frage,
    /// Aufgeklappte Teile; ein inneres Teil zählt nur, wenn alle äußeren offen sind.
    pub offen: Vec<TeilPfad>,
}

impl Lage {
    /// Knoten zur Nummer.
    #[must_use]
    pub fn knoten(&self, nr: KnotenNr) -> Option<&Knoten> {
        usize::try_from(nr.0).ok().and_then(|i| self.knoten.get(i))
    }
}

/// Blockbild oder der Grund, warum keines geliefert wird.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Blockbild {
    /// Das Bild.
    Bild(Lage),
    /// Der Ausschnitt hat mehr Knoten als [`crate::GRENZE_BILD`].
    ZuGross {
        /// Stand, auf dem gerechnet ist (wie [`Lage::rechenstand`]).
        rechenstand: crate::Rechenstand,
        /// Knoten des Ausschnitts.
        knoten: usize,
        /// Kanten des Ausschnitts.
        kanten: usize,
        /// Die Grenze.
        grenze: usize,
    },
}
