//! Zusatzblöcke: Gleichungen und Ungleichungen, die eine [`crate::Frage`] mitbringt.
//!
//! Ein Zusatzblock gilt nur für seine Frage und verändert das Modell nicht. Er wird geprüft,
//! gelöst und in der Antwort genannt wie ein Block des Modells. Überall, wo ein Block aus
//! einer Frage herauskommt, sagt die [`Blockkennung`] im Typ, ob es ein Block des Modells
//! oder ein Zusatzblock ist; Namen in Fehlern tragen dasselbe als [`Blockname`].
//!
//! Textform wie eine `block`-Zeile ohne das Schlüsselwort: `Verhaeltnis: h = 0.175*b`,
//! `Probe: eps*E <= 200e6` (`a >= b` wird `b <= a`), ebenso jede andere Wissensform:
//! `Ahnung: depends a, b`, `Richtung: balance a | b`, `Gesetz: scaling y * x^-2`. Ein Fallblock oder eine Stufentabelle
//! steht wie in der Datei, mit Schlüsselwort und ihren Zeilen darunter:
//! `cases Y:\n if x < 1: y = 0\n else: y = 1`.

use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::fall::Faelle;
use crate::id::{BlockId, GroesseId, Kennung, ZusatzId};
use crate::kennlinie::Kennlinie;
use crate::lesen::{LeseUrsache, lies_inhalt, name_und_rest};
use crate::modell::{
    Groesse, Inhalt, Modell, ModellFehler, StaerkePort, Wissensform, pruefe_inhalt, pruefe_staerke,
};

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
            Self::Zusatz(name) => schreibe!(f, "Zusatzblock {name}", "extra block {name}"),
        }
    }
}

/// Inhalt eines Zusatzblocks: jede Wissensform wie ein Block des Modells.
#[derive(Debug, Clone, PartialEq)]
pub enum Zusatzinhalt {
    /// Die Größen hängen zusammen, mehr ist nicht bekannt.
    Abhaengigkeit {
        /// Beteiligte Größen.
        ports: Vec<GroesseId>,
    },
    /// Waage: Größen auf verschiedenen Seiten bewegen sich gleich, auf derselben gegenläufig.
    Richtung {
        /// Linke Seite.
        links: Vec<GroesseId>,
        /// Rechte Seite.
        rechts: Vec<GroesseId>,
    },
    /// Stärke: Summe Exponent mal d ln x = 0 um den Bezug der Frage.
    Staerke {
        /// Größen mit Exponent.
        ports: Vec<StaerkePort>,
    },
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
        Self::lies_mit(modell, &Zusatzgroessen::neu(modell), text)
    }

    /// Wie [`Zusatzblock::lies`], die Formel darf dazu die Zusatzgrößen der Frage nennen.
    ///
    /// # Errors
    /// Wie [`Zusatzblock::lies`].
    pub fn lies_mit(
        modell: &Modell,
        zusatzgroessen: &Zusatzgroessen,
        text: &str,
    ) -> Result<Self, ZusatzFehler> {
        Self::lies_mit_stueck(modell, zusatzgroessen, text).map_err(|(fehler, _)| fehler)
    }

    /// Wie [`Zusatzblock::lies_mit`]; ein Fehler trägt dazu das Stück von `text`, das er
    /// trifft, wenn er an einer Stelle der Formel hängt.
    pub(crate) fn lies_mit_stueck<'a>(
        modell: &Modell,
        zusatzgroessen: &Zusatzgroessen,
        text: &'a str,
    ) -> Result<Self, (ZusatzFehler, Option<&'a str>)> {
        let ohne = |fehler: ZusatzFehler| (fehler, None);
        let finde = |n: &str| modell.groesse_id(n).or_else(|| zusatzgroessen.id(n));
        let name_von = |g: GroesseId| modell.name(g).or_else(|| zusatzgroessen.name(g));
        let groesse_von = |g: GroesseId| modell.groesse(g).or_else(|| zusatzgroessen.groesse(g));
        if let Some(block) = Self::lies_faelle(modell, &finde, text).map_err(ohne)? {
            return Ok(block);
        }
        if let Some(block) = Self::lies_kennlinie(modell, &finde, text).map_err(ohne)? {
            return Ok(block);
        }
        let (name, formel) =
            name_und_rest(text.trim()).map_err(|u| ohne(ZusatzFehler::Lesen(u)))?;
        let name_stueck = name;
        let name = crate::ausdruck::gefaltet(name);
        let name = name.as_ref();
        if name.is_empty() {
            return Err(ohne(ZusatzFehler::NameLeer));
        }
        if crate::ausdruck::kombinierendes_zeichen(name).is_some() {
            return Err((
                ZusatzFehler::ZusammengesetztesZeichen {
                    name: name.to_owned(),
                },
                Some(name_stueck),
            ));
        }
        if modell.block_id(name).is_some() {
            return Err((
                ZusatzFehler::NameImModell {
                    name: name.to_owned(),
                },
                Some(name_stueck),
            ));
        }
        let gelesen = lies_inhalt(formel, &finde)
            .map_err(|r| (ZusatzFehler::Lesen(r.ursache), Some(r.stueck)))?
            .ok_or_else(|| {
                (
                    ZusatzFehler::KeinVergleich {
                        text: formel.to_owned(),
                    },
                    Some(formel),
                )
            })?;
        let ports = gelesen.ports();
        if ports.is_empty() {
            return Err(ohne(ZusatzFehler::OhneGroesse {
                name: name.to_owned(),
            }));
        }
        pruefe_inhalt(name, &gelesen, &name_von).map_err(|f| ohne(ZusatzFehler::Inhalt(f)))?;
        pruefe_staerke(name, &gelesen, &groesse_von).map_err(|f| ohne(ZusatzFehler::Inhalt(f)))?;
        let inhalt = match gelesen {
            Inhalt::Gleichung { links, rechts } => Zusatzinhalt::Gleichung { links, rechts },
            Inhalt::Ungleichung { links, rechts } => Zusatzinhalt::Ungleichung { links, rechts },
            Inhalt::Abhaengigkeit { ports } => Zusatzinhalt::Abhaengigkeit { ports },
            Inhalt::Richtung { links, rechts } => Zusatzinhalt::Richtung { links, rechts },
            Inhalt::Staerke { ports } => Zusatzinhalt::Staerke { ports },
            Inhalt::Faelle(_) | Inhalt::Kennlinie(_) | Inhalt::Katalogspalte { .. } => {
                return Err(ohne(ZusatzFehler::KeinVergleich {
                    text: formel.to_owned(),
                }));
            }
        };
        Ok(Self {
            name: name.to_owned(),
            formel: formel.to_owned(),
            inhalt,
            paarbar: ports.clone(),
            ports,
        })
    }

    /// Liest einen Fallblock `cases Name:` oder eine Stufentabelle `steps Name: ...` mit
    /// ihren Zeilen darunter, eine je Zeile des Texts. `None`, wenn der Text nicht mit
    /// `cases` oder `steps` beginnt.
    fn lies_faelle(
        modell: &Modell,
        finde: &dyn Fn(&str) -> Option<GroesseId>,
        text: &str,
    ) -> Result<Option<Self>, ZusatzFehler> {
        let auswahl = |n: &str| {
            let id = modell.auswahl_id(n)?;
            Some((id, modell.auswahl(id)?.clone()))
        };
        let namen = crate::lesen::Namen {
            groesse: finde,
            auswahl: &auswahl,
        };
        let Some((name, faelle)) =
            crate::lesen::lies_fallblock_text(text, &namen).map_err(ZusatzFehler::Lesen)?
        else {
            return Ok(None);
        };
        let name = Self::pruefe_name(modell, name)?;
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

    /// Liest eine Kennlinie `curve Name: y over x` mit ihren Stützpunkten darunter,
    /// einer je Zeile des Texts. `None`, wenn der Text nicht mit `curve` beginnt.
    fn lies_kennlinie(
        modell: &Modell,
        finde: &dyn Fn(&str) -> Option<GroesseId>,
        text: &str,
    ) -> Result<Option<Self>, ZusatzFehler> {
        let Some((name, kennlinie)) =
            crate::lesen::lies_kennlinie_text(text, finde).map_err(ZusatzFehler::Lesen)?
        else {
            return Ok(None);
        };
        let name = Self::pruefe_name(modell, name)?;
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
            Zusatzinhalt::Gleichung { .. }
            | Zusatzinhalt::Ungleichung { .. }
            | Zusatzinhalt::Abhaengigkeit { .. }
            | Zusatzinhalt::Richtung { .. }
            | Zusatzinhalt::Staerke { .. } => {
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

    /// `true` für jeden Block außer einer Ungleichung: Blöcke, die in die Zuordnung
    /// eingehen (Gleichung, Fallblock, Kennlinie, Stärke, Waage, Abhängigkeit).
    #[must_use]
    pub fn ist_gleichung(&self) -> bool {
        match self.inhalt {
            Zusatzinhalt::Gleichung { .. }
            | Zusatzinhalt::Faelle(_)
            | Zusatzinhalt::Kennlinie(_)
            | Zusatzinhalt::Abhaengigkeit { .. }
            | Zusatzinhalt::Richtung { .. }
            | Zusatzinhalt::Staerke { .. } => true,
            Zusatzinhalt::Ungleichung { .. } => false,
        }
    }

    /// Wissensform des Zusatzblocks.
    #[must_use]
    pub fn wissensform(&self) -> Wissensform {
        match self.inhalt {
            Zusatzinhalt::Abhaengigkeit { .. } => Wissensform::Abhaengigkeit,
            Zusatzinhalt::Richtung { .. } => Wissensform::Richtung,
            Zusatzinhalt::Staerke { .. } => Wissensform::Staerke,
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
    /// Eine Zusatzgröße trägt den Namen einer Größe oder Auswahl des Modells.
    GroesseImModell {
        /// Der Name.
        name: String,
    },
    /// Zwei Zusatzgrößen der Frage tragen denselben Namen.
    GroesseDoppelt {
        /// Der Name.
        name: String,
    },
    /// Der Name enthält ein kombinierendes Zeichen (U+0300 bis U+036F).
    ZusammengesetztesZeichen {
        /// Der Name.
        name: String,
    },
    /// Der Inhalt ist ungültig wie bei einem Block des Modells: eine Größe doppelt, ein
    /// Exponent nicht endlich, eine Größe mit Vorzeichen in einer Stärke.
    Inhalt(ModellFehler),
}

impl fmt::Display for ZusatzFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lesen(ursache) => write!(f, "{ursache}"),
            Self::NameLeer => schreibe!(
                f,
                "Zusatzblock braucht einen Namen vor dem Doppelpunkt",
                "extra block needs a name before the colon"
            ),
            Self::KeinVergleich { text } => schreibe!(
                f,
                "\"{text}\" ist weder Gleichung noch Ungleichung (=, <= oder >=) noch depends, balance oder scaling",
                "\"{text}\" is neither an equation nor an inequality (=, <= or >=) nor depends, balance or scaling"
            ),
            Self::Inhalt(fehler) => write!(f, "{fehler}"),
            Self::OhneGroesse { name } => {
                schreibe!(
                    f,
                    "Zusatzblock \"{name}\" enthält keine Größe des Modells",
                    "extra block \"{name}\" contains no quantity of the model"
                )
            }
            Self::NameImModell { name } => schreibe!(
                f,
                "\"{name}\" ist schon ein Block des Modells, der Zusatzblock braucht einen anderen Namen",
                "\"{name}\" is already a block of the model, the extra block needs another name"
            ),
            Self::Doppelt { name } => {
                schreibe!(
                    f,
                    "zwei Zusatzblöcke heißen \"{name}\"",
                    "two extra blocks are named \"{name}\""
                )
            }
            Self::ZuViele => schreibe!(f, "zu viele Zusatzblöcke", "too many extra blocks"),
            Self::GroesseImModell { name } => schreibe!(
                f,
                "\"{name}\" ist schon eine Größe oder Auswahl des Modells, die Zusatzgröße braucht einen anderen Namen",
                "\"{name}\" is already a quantity or choice of the model, the extra quantity needs another name"
            ),
            Self::GroesseDoppelt { name } => schreibe!(
                f,
                "zwei Zusatzgrößen heißen \"{name}\"",
                "two extra quantities are named \"{name}\""
            ),
            Self::ZusammengesetztesZeichen { name } => schreibe!(
                f,
                "\"{name}\" enthält ein kombinierendes Zeichen; bitte das fertige Zeichen verwenden (z. B. ü statt u mit Trema)",
                "\"{name}\" contains a combining character; please use the precomposed character (e.g. ü instead of u with diaeresis)"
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
            | Self::GroesseImModell { .. }
            | Self::GroesseDoppelt { .. }
            | Self::ZusammengesetztesZeichen { .. } => None,
            Self::Inhalt(fehler) => Some(fehler),
        }
    }
}

/// Zusatzgrößen einer Frage: Größen (Name, Einheit, Bereich), die nur für sie gelten, wie
/// Zusatzblöcke. Ein Zusatzblock kann sie nennen ([`Zusatzblock::lies_mit`]), die Frage
/// kann sie suchen, etwa ein zusammengesetztes Ziel für [`crate::BestesFrage`].
///
/// Ihre Kennungen sind [`GroesseId`]s hinter denen des Modells, für das sie angelegt sind;
/// sie gelten nur zusammen mit der Frage, die sie trägt ([`crate::Frage::mit_zusatzgroessen`]).
/// Das Modell kennt sie nicht, die geprüfte Frage schon
/// ([`crate::GepruefteFrage::groesse`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Zusatzgroessen {
    erste: usize,
    groessen: Vec<Groesse>,
}

impl Zusatzgroessen {
    /// Keine Zusatzgrößen, für dieses Modell.
    #[must_use]
    pub fn neu(modell: &Modell) -> Self {
        Self {
            erste: modell
                .feldsystem()
                .naechste_kennung()
                .max(modell.groessen().len()),
            groessen: Vec::new(),
        }
    }

    /// Liest eine Zusatzgröße wie eine `quantity`-Zeile ohne das Schlüsselwort, etwa
    /// `vol [m^3] "Bauvolumen"`, und legt sie an.
    ///
    /// # Errors
    /// [`ZusatzFehler::Lesen`] für Fehler der Schreibweise, sonst wie
    /// [`Zusatzgroessen::dazu`].
    pub fn lies(&mut self, modell: &Modell, text: &str) -> Result<GroesseId, ZusatzFehler> {
        let groesse =
            crate::lesen::lies_groesse(text.trim()).map_err(|r| ZusatzFehler::Lesen(r.ursache))?;
        self.dazu(modell, groesse)
    }

    /// Legt eine Zusatzgröße an.
    ///
    /// # Errors
    /// [`ZusatzFehler::GroesseImModell`], wenn das Modell eine Größe oder Auswahl dieses
    /// Namens hat; [`ZusatzFehler::GroesseDoppelt`] bei gleichem Namen;
    /// [`ZusatzFehler::ZuViele`], wenn die Kennungen nicht reichen.
    pub fn dazu(&mut self, modell: &Modell, groesse: Groesse) -> Result<GroesseId, ZusatzFehler> {
        let name = groesse.name().to_owned();
        if modell.groesse_id(&name).is_some() || modell.auswahl_id(&name).is_some() {
            return Err(ZusatzFehler::GroesseImModell { name });
        }
        if self.id(&name).is_some() {
            return Err(ZusatzFehler::GroesseDoppelt { name });
        }
        let id =
            GroesseId::aus_nummer(self.erste + self.groessen.len()).ok_or(ZusatzFehler::ZuViele)?;
        self.groessen.push(groesse);
        Ok(id)
    }

    /// Kennung einer Zusatzgröße nach Namen.
    #[must_use]
    pub fn id(&self, name: &str) -> Option<GroesseId> {
        let name = crate::ausdruck::gefaltet(name);
        self.groessen
            .iter()
            .position(|g| g.name() == name.as_ref())
            .and_then(|k| GroesseId::aus_nummer(self.erste + k))
    }

    /// Die Zusatzgröße zu einer Kennung.
    #[must_use]
    pub fn groesse(&self, id: GroesseId) -> Option<&Groesse> {
        self.groessen.get(id.nummer().checked_sub(self.erste)?)
    }

    /// Name einer Zusatzgröße.
    #[must_use]
    pub fn name(&self, id: GroesseId) -> Option<&str> {
        self.groesse(id).map(Groesse::name)
    }

    /// Alle Kennungen, in der Reihenfolge des Anlegens.
    pub fn ids(&self) -> impl Iterator<Item = GroesseId> + '_ {
        (0..self.groessen.len()).filter_map(|k| GroesseId::aus_nummer(self.erste + k))
    }

    /// `true`, wenn die Kennungen für dieses Modell angelegt sind.
    pub(crate) fn passt_zu(&self, modell: &Modell) -> bool {
        self.erste
            == modell
                .feldsystem()
                .naechste_kennung()
                .max(modell.groessen().len())
    }

    /// Zahl der Zusatzgrößen.
    #[must_use]
    pub fn len(&self) -> usize {
        self.groessen.len()
    }

    /// `true` ohne Zusatzgröße.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.groessen.is_empty()
    }
}
