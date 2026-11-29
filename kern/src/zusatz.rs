//! Zusatzblöcke: Gleichungen und Ungleichungen, die eine [`crate::Frage`] mitbringt.
//!
//! Ein Zusatzblock gilt nur für seine Frage und verändert das Modell nicht. Er wird geprüft,
//! gelöst und in der Antwort genannt wie ein Block des Modells. Überall, wo ein Block aus
//! einer Frage herauskommt, sagt die [`Blockkennung`] im Typ, ob es ein Block des Modells
//! oder ein Zusatzblock ist; Namen in Fehlern tragen dasselbe als [`Blockname`].
//!
//! Textform wie eine `block`-Zeile ohne das Schlüsselwort: `Verhaeltnis: h = 0.175*b`,
//! `Probe: eps*E <= 200e6` (`a >= b` wird `b <= a`).

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::id::{BlockId, GroesseId, ZusatzId};
use crate::lesen::{LeseUrsache, lies_vergleich, name_und_rest};
use crate::modell::{Inhalt, Modell};

/// Kennung eines Blocks, der aus einer Frage herauskommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Blockkennung {
    /// Ein Block des Modells.
    Modell(BlockId),
    /// Ein Zusatzblock der Frage.
    Zusatz(ZusatzId),
}

impl From<BlockId> for Blockkennung {
    fn from(block: BlockId) -> Self {
        Self::Modell(block)
    }
}

impl From<ZusatzId> for Blockkennung {
    fn from(zusatz: ZusatzId) -> Self {
        Self::Zusatz(zusatz)
    }
}

/// Name eines Blocks in Fehlern und Meldungen, mit seiner Herkunft.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Blockname {
    /// Ein Block des Modells.
    Modell(String),
    /// Ein Zusatzblock der Frage.
    Zusatz(String),
}

impl Blockname {
    /// Der Name ohne Herkunft.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Modell(name) | Self::Zusatz(name) => name,
        }
    }

    /// `true` für einen Zusatzblock.
    #[must_use]
    pub fn ist_zusatz(&self) -> bool {
        match self {
            Self::Modell(_) => false,
            Self::Zusatz(_) => true,
        }
    }
}

impl fmt::Display for Blockname {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Modell(name) => write!(f, "{name}"),
            Self::Zusatz(name) => write!(f, "Zusatzblock {name}"),
        }
    }
}

/// Inhalt eines Zusatzblocks: nur Gleichung oder Ungleichung.
#[derive(Debug, Clone, PartialEq)]
pub enum Zusatzinhalt {
    /// `links = rechts`.
    Gleichung {
        /// Linke Seite.
        links: Ausdruck,
        /// Rechte Seite.
        rechts: Ausdruck,
    },
    /// `links <= rechts`.
    Ungleichung {
        /// Linke Seite.
        links: Ausdruck,
        /// Rechte Seite.
        rechts: Ausdruck,
    },
}

/// Ein Zusatzblock: Name, Inhalt über Größen des Modells, der Text der Formel.
#[derive(Debug, Clone, PartialEq)]
pub struct Zusatzblock {
    name: String,
    formel: String,
    inhalt: Zusatzinhalt,
    ports: Vec<GroesseId>,
}

impl Zusatzblock {
    /// Liest einen Zusatzblock `Name: Formel` über Größen des Modells.
    ///
    /// # Errors
    /// [`ZusatzFehler::Lesen`] für Fehler der Schreibweise oder eine Größe, die nicht im
    /// Modell ist, [`ZusatzFehler::KeinVergleich`] ohne `=`, `<=` oder `>=`,
    /// [`ZusatzFehler::OhneGroesse`] für eine Formel ohne Größe,
    /// [`ZusatzFehler::NameImModell`], wenn ein Block des Modells den Namen trägt.
    pub fn lies(modell: &Modell, text: &str) -> Result<Self, ZusatzFehler> {
        let (name, formel) = name_und_rest(text.trim()).map_err(ZusatzFehler::Lesen)?;
        let name = crate::ausdruck::gefaltet(name);
        let name = name.as_ref();
        if name.is_empty() {
            return Err(ZusatzFehler::NameLeer);
        }
        if crate::ausdruck::kombinierendes_zeichen(name).is_some() {
            return Err(ZusatzFehler::ZusammengesetztesZeichen {
                name: name.to_owned(),
            });
        }
        if modell.block_id(name).is_some() {
            return Err(ZusatzFehler::NameImModell {
                name: name.to_owned(),
            });
        }
        let finde = |n: &str| modell.groesse_id(n);
        let inhalt = match lies_vergleich(formel, &finde).map_err(ZusatzFehler::Lesen)? {
            Some(Inhalt::Gleichung { links, rechts }) => Zusatzinhalt::Gleichung { links, rechts },
            Some(Inhalt::Ungleichung { links, rechts }) => {
                Zusatzinhalt::Ungleichung { links, rechts }
            }
            Some(
                Inhalt::Abhaengigkeit { .. } | Inhalt::Richtung { .. } | Inhalt::Staerke { .. },
            )
            | None => {
                return Err(ZusatzFehler::KeinVergleich {
                    text: formel.to_owned(),
                });
            }
        };
        let (Zusatzinhalt::Gleichung { links, rechts }
        | Zusatzinhalt::Ungleichung { links, rechts }) = &inhalt;
        let mut menge = BTreeSet::new();
        links.sammle(&mut menge);
        rechts.sammle(&mut menge);
        if menge.is_empty() {
            return Err(ZusatzFehler::OhneGroesse {
                name: name.to_owned(),
            });
        }
        Ok(Self {
            name: name.to_owned(),
            formel: formel.to_owned(),
            inhalt,
            ports: menge.into_iter().collect(),
        })
    }

    /// Name, in der Frage eindeutig und verschieden von den Blöcken des Modells.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Formel wie eingegeben.
    #[must_use]
    pub fn formel(&self) -> &str {
        &self.formel
    }

    /// Die Zeile, die diesen Block ins Modell übernimmt: `block Name: Formel`.
    #[must_use]
    pub fn als_modellzeile(&self) -> String {
        format!("block {}: {}", self.name, self.formel)
    }

    /// Inhalt des Blocks.
    #[must_use]
    pub fn inhalt(&self) -> &Zusatzinhalt {
        &self.inhalt
    }

    /// Ports, aufsteigend und ohne Doppelte, mindestens einer.
    #[must_use]
    pub fn ports(&self) -> &[GroesseId] {
        &self.ports
    }

    /// `true` für eine Gleichung.
    #[must_use]
    pub fn ist_gleichung(&self) -> bool {
        match self.inhalt {
            Zusatzinhalt::Gleichung { .. } => true,
            Zusatzinhalt::Ungleichung { .. } => false,
        }
    }
}

/// Fehler beim Lesen eines Zusatzblocks oder beim Zusammenstellen der Zusatzblöcke einer Frage.
#[derive(Debug, Clone, PartialEq)]
pub enum ZusatzFehler {
    /// Schreibweise, fehlender Doppelpunkt oder eine Größe, die nicht im Modell ist.
    Lesen(LeseUrsache),
    /// Vor dem Doppelpunkt steht kein Name.
    NameLeer,
    /// Die Formel ist weder Gleichung noch Ungleichung.
    KeinVergleich {
        /// Der gelesene Text.
        text: String,
    },
    /// Die Formel enthält keine Größe des Modells.
    OhneGroesse {
        /// Name des Zusatzblocks.
        name: String,
    },
    /// Ein Block des Modells trägt diesen Namen.
    NameImModell {
        /// Der Name.
        name: String,
    },
    /// Zwei Zusatzblöcke der Frage tragen denselben Namen.
    Doppelt {
        /// Der Name.
        name: String,
    },
    /// Mehr Zusatzblöcke, als eine Kennung fassen kann.
    ZuViele,
    /// Der Name enthält ein kombinierendes Zeichen (U+0300 bis U+036F).
    ZusammengesetztesZeichen {
        /// Der Name.
        name: String,
    },
}

impl fmt::Display for ZusatzFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lesen(ursache) => write!(f, "{ursache}"),
            Self::NameLeer => write!(f, "Zusatzblock braucht einen Namen vor dem Doppelpunkt"),
            Self::KeinVergleich { text } => write!(
                f,
                "\"{text}\" ist weder Gleichung noch Ungleichung (=, <= oder >=)"
            ),
            Self::OhneGroesse { name } => {
                write!(f, "Zusatzblock \"{name}\" enthält keine Größe des Modells")
            }
            Self::NameImModell { name } => write!(
                f,
                "\"{name}\" ist schon ein Block des Modells, der Zusatzblock braucht einen anderen Namen"
            ),
            Self::Doppelt { name } => {
                write!(f, "zwei Zusatzblöcke heißen \"{name}\"")
            }
            Self::ZuViele => write!(f, "zu viele Zusatzblöcke"),
            Self::ZusammengesetztesZeichen { name } => write!(
                f,
                "\"{name}\" enthält ein kombinierendes Zeichen; bitte das fertige Zeichen verwenden (etwa ü statt u mit Trema)"
            ),
        }
    }
}

impl Error for ZusatzFehler {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Lesen(_)
            | Self::NameLeer
            | Self::KeinVergleich { .. }
            | Self::OhneGroesse { .. }
            | Self::NameImModell { .. }
            | Self::Doppelt { .. }
            | Self::ZuViele
            | Self::ZusammengesetztesZeichen { .. } => None,
        }
    }
}
