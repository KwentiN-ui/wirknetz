//! Zusatzblöcke: Gleichungen und Ungleichungen, die eine [`crate::Frage`] mitbringt.
//!
//! Ein Zusatzblock gilt nur für seine Frage und verändert das Modell nicht. Er wird geprüft,
//! gelöst und in der Antwort genannt wie ein Block des Modells. Überall, wo ein Block aus
//! einer Frage herauskommt, sagt die [`Blockkennung`] im Typ, ob es ein Block des Modells
//! oder ein Zusatzblock ist; Namen in Fehlern tragen dasselbe als [`Blockname`].
//!
//! Textform wie eine `block`-Zeile ohne das Schlüsselwort: `Verhaeltnis: h = 0.175*b`,
//! `Probe: eps*E <= 200e6` (`a >= b` wird `b <= a`). Ein Fallblock oder eine Stufentabelle
//! steht wie in der Datei, mit Schlüsselwort und ihren Zeilen darunter:
//! `faelle Y:\n wenn x < 1: y = 0\n sonst: y = 1`.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::fall::Faelle;
use crate::id::{BlockId, GroesseId, ZusatzId};
use crate::kennlinie::Kennlinie;
use crate::lesen::{LeseUrsache, lies_vergleich, name_und_rest};
use crate::modell::{Inhalt, Modell, Wissensform};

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
    /// Fallblock oder Stufentabelle, siehe [`crate::fall`].
    Faelle(Faelle),
    /// Kennlinie aus Stützpunkten, siehe [`crate::kennlinie`].
    Kennlinie(Kennlinie),
}

/// Ein Zusatzblock: Name, Inhalt über Größen des Modells, der Text der Formel.
#[derive(Debug, Clone, PartialEq)]
pub struct Zusatzblock {
    name: String,
    formel: String,
    inhalt: Zusatzinhalt,
    ports: Vec<GroesseId>,
    /// Größen, die gepaart werden können: die der Gleichung oder der Gleichungen der Fälle.
    paarbar: Vec<GroesseId>,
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
        if let Some(block) = Self::lies_faelle(modell, text)? {
            return Ok(block);
        }
        if let Some(block) = Self::lies_kennlinie(modell, text)? {
            return Ok(block);
        }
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
                Inhalt::Abhaengigkeit { .. }
                | Inhalt::Richtung { .. }
                | Inhalt::Staerke { .. }
                | Inhalt::Faelle(_)
                | Inhalt::Kennlinie(_),
            )
            | None => {
                return Err(ZusatzFehler::KeinVergleich {
                    text: formel.to_owned(),
                });
            }
        };
        let mut menge = BTreeSet::new();
        if let Zusatzinhalt::Gleichung { links, rechts }
        | Zusatzinhalt::Ungleichung { links, rechts } = &inhalt
        {
            links.sammle(&mut menge);
            rechts.sammle(&mut menge);
        }
        if menge.is_empty() {
            return Err(ZusatzFehler::OhneGroesse {
                name: name.to_owned(),
            });
        }
        let ports: Vec<GroesseId> = menge.into_iter().collect();
        Ok(Self {
            name: name.to_owned(),
            formel: formel.to_owned(),
            inhalt,
            paarbar: ports.clone(),
            ports,
        })
    }

    /// Liest einen Fallblock `faelle Name:` oder eine Stufentabelle `stufen Name: ...` mit
    /// ihren Zeilen darunter, eine je Zeile des Texts. `None`, wenn der Text nicht mit
    /// `faelle` oder `stufen` beginnt.
    fn lies_faelle(modell: &Modell, text: &str) -> Result<Option<Self>, ZusatzFehler> {
        let finde = |n: &str| modell.groesse_id(n);
        let Some((name, faelle)) =
            crate::lesen::lies_fallblock_text(text, &finde).map_err(ZusatzFehler::Lesen)?
        else {
            return Ok(None);
        };
        let name = Self::pruefe_name(modell, &name)?;
        let ports = faelle.groessen();
        if ports.is_empty() {
            return Err(ZusatzFehler::OhneGroesse { name });
        }
        Ok(Some(Self {
            name,
            formel: text.trim().to_owned(),
            paarbar: faelle.gleichungsgroessen(),
            inhalt: Zusatzinhalt::Faelle(faelle),
            ports,
        }))
    }

    /// Liest eine Kennlinie `kennlinie Name: y ueber x` mit ihren Stützpunkten darunter,
    /// einer je Zeile des Texts. `None`, wenn der Text nicht mit `kennlinie` beginnt.
    fn lies_kennlinie(modell: &Modell, text: &str) -> Result<Option<Self>, ZusatzFehler> {
        let finde = |n: &str| modell.groesse_id(n);
        let Some((name, kennlinie)) =
            crate::lesen::lies_kennlinie_text(text, &finde).map_err(ZusatzFehler::Lesen)?
        else {
            return Ok(None);
        };
        let name = Self::pruefe_name(modell, &name)?;
        let mut ports = vec![kennlinie.y(), kennlinie.x()];
        ports.sort_unstable();
        ports.dedup();
        Ok(Some(Self {
            name,
            formel: text.trim().to_owned(),
            paarbar: ports.clone(),
            inhalt: Zusatzinhalt::Kennlinie(kennlinie),
            ports,
        }))
    }

    /// Name eines Zusatzblocks aus mehreren Zeilen, gefaltet und geprüft.
    fn pruefe_name(modell: &Modell, name: &str) -> Result<String, ZusatzFehler> {
        let name = crate::ausdruck::gefaltet(name).into_owned();
        if name.is_empty() {
            return Err(ZusatzFehler::NameLeer);
        }
        if crate::ausdruck::kombinierendes_zeichen(&name).is_some() {
            return Err(ZusatzFehler::ZusammengesetztesZeichen { name });
        }
        if modell.block_id(&name).is_some() {
            return Err(ZusatzFehler::NameImModell { name });
        }
        Ok(name)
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

    /// Die Zeile, die diesen Block ins Modell übernimmt: `block Name: Formel`; für einen
    /// Fallblock oder eine Kennlinie der Text, wie er eingegeben wurde, mit seinen Zeilen.
    #[must_use]
    pub fn als_modellzeile(&self) -> String {
        match self.inhalt {
            Zusatzinhalt::Gleichung { .. } | Zusatzinhalt::Ungleichung { .. } => {
                format!("block {}: {}", self.name, self.formel)
            }
            Zusatzinhalt::Faelle(_) | Zusatzinhalt::Kennlinie(_) => self.formel.clone(),
        }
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

    /// Ports, die gepaart werden können, aufsteigend: bei einem Fallblock nur die Größen
    /// der Gleichungen, sonst alle.
    #[must_use]
    pub fn paarbare_ports(&self) -> &[GroesseId] {
        &self.paarbar
    }

    /// `true` für eine Gleichung, einen Fallblock oder eine Kennlinie: Blöcke, die Werte
    /// festlegen.
    #[must_use]
    pub fn ist_gleichung(&self) -> bool {
        match self.inhalt {
            Zusatzinhalt::Gleichung { .. }
            | Zusatzinhalt::Faelle(_)
            | Zusatzinhalt::Kennlinie(_) => true,
            Zusatzinhalt::Ungleichung { .. } => false,
        }
    }

    /// Wissensform des Zusatzblocks.
    #[must_use]
    pub fn wissensform(&self) -> Wissensform {
        match self.inhalt {
            Zusatzinhalt::Gleichung { .. }
            | Zusatzinhalt::Ungleichung { .. }
            | Zusatzinhalt::Faelle(_)
            | Zusatzinhalt::Kennlinie(_) => Wissensform::Verlauf,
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
