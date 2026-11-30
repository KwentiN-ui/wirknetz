//! Blockbild: die Lage rechnet der Server, der Browser zeichnet nur.

use serde::{Deserialize, Serialize};

use crate::kennung::{Blockkennung, GroesseName};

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
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum KnotenArt {
    /// Eine Größe.
    Groesse {
        /// Name.
        name: GroesseName,
        /// Rolle.
        rolle: BildRolle,
    },
    /// Ein Block.
    Block {
        /// Name, mit Herkunft (Modell oder Zusatzblock).
        name: Blockkennung,
    },
}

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

/// Kante "verwendet" zwischen einem Block und einer Größe.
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
        /// Knoten des Ausschnitts.
        knoten: usize,
        /// Kanten des Ausschnitts.
        kanten: usize,
        /// Die Grenze.
        grenze: usize,
    },
}
