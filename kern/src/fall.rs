//! Fallunterscheidungen: Fallblöcke und Stufentabellen (Meilenstein 12).
//!
//! Ein Fallblock ([`Faelle`]) ist eine geordnete Liste von [`Fall`]en. Jeder Fall hat eine
//! [`Bedingung`] und genau eine Gleichung. Es gilt der erste Fall, dessen Bedingung zutrifft;
//! ein Fall `sonst` darf nur als letzter stehen. Eine Bedingung ist ein oder mehrere
//! [`Fallvergleich`]e, die alle zutreffen müssen (`und`).
//!
//! ```text
//! faelle Name:
//!   wenn epsb < 1: Yeps = 0.2 + 0.8/epsa
//!   sonst: Yeps = 1/epsa
//! ```
//!
//! Eine Stufentabelle ist eine Kurzform dafür: `stufen fF: fF ueber linienlast` mit Zeilen
//! `bis 100: 1.61` heißt `wenn linienlast <= 100: fF = 1.61`. Gerechnet wird sie wie der
//! Fallblock; ein aus `stufen` gelesener Fallblock trägt dazu seine [`Stufentabelle`]. Ein
//! von Hand geschriebener `faelle`-Block gleicher Wirkung trägt keine.
//!
//! Ports eines Fallblocks sind alle Größen aller Fälle und Bedingungen. Gepaart werden nur
//! Größen der Gleichungen; eine Größe, die nur in Bedingungen steht, gehört zum Ausschnitt,
//! wird aber nie diesem Block zugeordnet.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::id::{AuswahlId, GroesseId};

/// Art eines Vergleichs in einer Bedingung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vergleichsart {
    /// `<`
    Kleiner,
    /// `<=`
    KleinerGleich,
    /// `>`
    Groesser,
    /// `>=`
    GroesserGleich,
}

impl Vergleichsart {
    /// Das Zeichen, wie es in Formeln steht.
    #[must_use]
    pub fn zeichen(self) -> &'static str {
        match self {
            Self::Kleiner => "<",
            Self::KleinerGleich => "<=",
            Self::Groesser => ">",
            Self::GroesserGleich => ">=",
        }
    }

    /// Ob `links <art> rechts` zutrifft. `NaN` trifft nie zu.
    #[must_use]
    pub fn gilt(self, links: f64, rechts: f64) -> bool {
        match self {
            Self::Kleiner => links < rechts,
            Self::KleinerGleich => links <= rechts,
            Self::Groesser => links > rechts,
            Self::GroesserGleich => links >= rechts,
        }
    }
}

/// Ein Vergleich `links <art> rechts` in einer Bedingung.
#[derive(Debug, Clone, PartialEq)]
pub struct Fallvergleich {
    /// Linke Seite.
    pub links: Ausdruck,
    /// Art des Vergleichs.
    pub art: Vergleichsart,
    /// Rechte Seite.
    pub rechts: Ausdruck,
}

impl Fallvergleich {
    /// Ob der Vergleich bei dieser Belegung zutrifft; `None`, wenn eine Seite keinen Wert
    /// hat.
    pub fn gilt<F>(&self, belegung: &F) -> Option<bool>
    where
        F: Fn(GroesseId) -> Option<f64>,
    {
        Some(
            self.art
                .gilt(self.links.wert(belegung)?, self.rechts.wert(belegung)?),
        )
    }

    /// Der Vergleich in der Form `klein <= gross` oder `klein < gross` wie ein Nachweis:
    /// kleinere Seite, größere Seite und ob er streng ist.
    #[must_use]
    pub fn als_nachweis(&self) -> (&Ausdruck, &Ausdruck, bool) {
        match self.art {
            Vergleichsart::Kleiner => (&self.links, &self.rechts, true),
            Vergleichsart::KleinerGleich => (&self.links, &self.rechts, false),
            Vergleichsart::Groesser => (&self.rechts, &self.links, true),
            Vergleichsart::GroesserGleich => (&self.rechts, &self.links, false),
        }
    }

    fn umbenannt(&self, neu: &impl Fn(GroesseId) -> Option<GroesseId>) -> Option<Self> {
        Some(Self {
            links: self.links.umbenannt(neu)?,
            art: self.art,
            rechts: self.rechts.umbenannt(neu)?,
        })
    }
}

/// Die Bedingung eines Falls.
#[derive(Debug, Clone, PartialEq)]
pub enum Bedingung {
    /// Alle Vergleiche müssen zutreffen; mindestens einer.
    Wenn(Vec<Fallvergleich>),
    /// Trifft immer zu; nur als letzter Fall.
    Sonst,
}

impl Bedingung {
    /// Die Vergleiche; leer für `sonst`.
    #[must_use]
    pub fn vergleiche(&self) -> &[Fallvergleich] {
        match self {
            Self::Wenn(vergleiche) => vergleiche,
            Self::Sonst => &[],
        }
    }

    /// Ob die Bedingung zutrifft; `None`, wenn ein Vergleich keinen Wert hat.
    pub fn gilt<F>(&self, belegung: &F) -> Option<bool>
    where
        F: Fn(GroesseId) -> Option<f64>,
    {
        let mut alle = true;
        for vergleich in self.vergleiche() {
            alle &= vergleich.gilt(belegung)?;
        }
        Some(alle)
    }
}

/// Ein Fall: Name, Bedingung und eine Gleichung `links = rechts`.
#[derive(Debug, Clone, PartialEq)]
pub struct Fall {
    name: String,
    bedingung: Bedingung,
    links: Ausdruck,
    rechts: Ausdruck,
}

impl Fall {
    /// Ein Fall. Der Name nennt ihn in Meldungen, etwa `bis 200`, `sonst` oder
    /// `wenn epsb < 1`.
    #[must_use]
    pub fn neu(
        name: impl Into<String>,
        bedingung: Bedingung,
        links: Ausdruck,
        rechts: Ausdruck,
    ) -> Self {
        Self {
            name: name.into(),
            bedingung,
            links,
            rechts,
        }
    }

    /// Name in Meldungen.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Bedingung.
    #[must_use]
    pub fn bedingung(&self) -> &Bedingung {
        &self.bedingung
    }

    /// Linke Seite der Gleichung.
    #[must_use]
    pub fn links(&self) -> &Ausdruck {
        &self.links
    }

    /// Rechte Seite der Gleichung.
    #[must_use]
    pub fn rechts(&self) -> &Ausdruck {
        &self.rechts
    }

    /// Größen der Gleichung, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn gleichungsgroessen(&self) -> Vec<GroesseId> {
        let mut menge = BTreeSet::new();
        self.links.sammle(&mut menge);
        self.rechts.sammle(&mut menge);
        menge.into_iter().collect()
    }
}

/// Fehler beim Bilden eines Fallblocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallFehler {
    /// Der Fallblock hat keinen Fall.
    Leer,
    /// `sonst` steht nicht als letzter Fall; die Nummer zählt ab 0.
    SonstNichtZuletzt {
        /// Nummer des Falls `sonst`.
        fall: usize,
    },
    /// Eine Bedingung `wenn` ohne Vergleich; die Nummer zählt ab 0.
    BedingungLeer {
        /// Nummer des Falls.
        fall: usize,
    },
}

impl fmt::Display for FallFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Leer => write!(f, "Fallblock ohne Fall, mindestens ein wenn oder sonst"),
            Self::SonstNichtZuletzt { fall } => write!(
                f,
                "sonst steht als Fall {} und nicht als letzter Fall",
                fall + 1
            ),
            Self::BedingungLeer { fall } => {
                write!(f, "Fall {} hat eine Bedingung ohne Vergleich", fall + 1)
            }
        }
    }
}

impl Error for FallFehler {}

/// Grenze einer Zeile einer Stufentabelle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stufengrenze {
    /// `bis g`: gilt für `ueber <= g`, wenn keine Zeile davor gilt.
    Bis(f64),
    /// `sonst`: gilt oberhalb der letzten Grenze.
    Sonst,
}

/// Eine Zeile einer Stufentabelle: Grenze und Wert.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufe {
    /// Die Grenze.
    pub grenze: Stufengrenze,
    /// Der Wert der Größe in dieser Stufe.
    pub wert: Ausdruck,
}

/// Eine Stufentabelle `stufen Name: ziel ueber ueber`, wie sie gelesen wurde. Garantiert
/// streng steigende Grenzen und `sonst` höchstens als letzte Zeile, wie ihr Fallblock.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufentabelle {
    ziel: GroesseId,
    ueber: GroesseId,
    zeilen: Vec<Stufe>,
}

impl Stufentabelle {
    /// Die Größe, deren Werte die Tabelle angibt.
    #[must_use]
    pub fn ziel(&self) -> GroesseId {
        self.ziel
    }

    /// Die Größe, über der die Tabelle steht.
    #[must_use]
    pub fn ueber(&self) -> GroesseId {
        self.ueber
    }

    /// Die Zeilen in ihrer Reihenfolge, eine je Fall des Fallblocks.
    #[must_use]
    pub fn zeilen(&self) -> &[Stufe] {
        &self.zeilen
    }

    fn umbenannt(&self, neu: &impl Fn(GroesseId) -> Option<GroesseId>) -> Option<Self> {
        Some(Self {
            ziel: neu(self.ziel)?,
            ueber: neu(self.ueber)?,
            zeilen: self
                .zeilen
                .iter()
                .map(|z| {
                    Some(Stufe {
                        grenze: z.grenze,
                        wert: z.wert.umbenannt(neu)?,
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

/// Ein Fallblock: geordnete Fälle, es gilt der erste zutreffende. Garantiert mindestens einen
/// Fall, `sonst` höchstens als letzten, und jede Bedingung `wenn` mit mindestens einem
/// Vergleich.
#[derive(Debug, Clone, PartialEq)]
pub struct Faelle {
    faelle: Vec<Fall>,
    stufen: Option<Stufentabelle>,
}

impl Faelle {
    /// Prüft die Fälle.
    ///
    /// # Errors
    /// [`FallFehler`], wenn kein Fall da ist, `sonst` nicht zuletzt steht oder eine
    /// Bedingung keinen Vergleich hat.
    pub fn neu(faelle: Vec<Fall>) -> Result<Self, FallFehler> {
        if faelle.is_empty() {
            return Err(FallFehler::Leer);
        }
        let letzter = faelle.len() - 1;
        for (nummer, fall) in faelle.iter().enumerate() {
            match &fall.bedingung {
                Bedingung::Sonst if nummer != letzter => {
                    return Err(FallFehler::SonstNichtZuletzt { fall: nummer });
                }
                Bedingung::Wenn(vergleiche) if vergleiche.is_empty() => {
                    return Err(FallFehler::BedingungLeer { fall: nummer });
                }
                Bedingung::Sonst | Bedingung::Wenn(_) => {}
            }
        }
        Ok(Self {
            faelle,
            stufen: None,
        })
    }

    /// Hängt die Stufentabelle an, aus der die Fälle gelesen wurden: je Fall `ziel = wert`
    /// unter `ueber <= g` oder `sonst`. `None`, wenn ein Fall nicht diese Form hat.
    pub(crate) fn mit_stufen(mut self, ziel: GroesseId, ueber: GroesseId) -> Option<Self> {
        let zeilen = self
            .faelle
            .iter()
            .map(|fall| {
                if fall.links != Ausdruck::Groesse(ziel) {
                    return None;
                }
                let grenze = match &fall.bedingung {
                    Bedingung::Sonst => Stufengrenze::Sonst,
                    Bedingung::Wenn(vergleiche) => match vergleiche.as_slice() {
                        [
                            Fallvergleich {
                                links: Ausdruck::Groesse(g),
                                art: Vergleichsart::KleinerGleich,
                                rechts: Ausdruck::Zahl(grenze),
                            },
                        ] if *g == ueber => Stufengrenze::Bis(*grenze),
                        _ => return None,
                    },
                };
                Some(Stufe {
                    grenze,
                    wert: fall.rechts.clone(),
                })
            })
            .collect::<Option<_>>()?;
        self.stufen = Some(Stufentabelle {
            ziel,
            ueber,
            zeilen,
        });
        Some(self)
    }

    /// Die Stufentabelle, wenn der Fallblock aus `stufen` gelesen wurde.
    #[must_use]
    pub fn stufentabelle(&self) -> Option<&Stufentabelle> {
        self.stufen.as_ref()
    }

    /// Die Fälle in ihrer Reihenfolge.
    #[must_use]
    pub fn faelle(&self) -> &[Fall] {
        &self.faelle
    }

    /// Ein Fall nach Nummer.
    #[must_use]
    pub fn fall(&self, nummer: usize) -> Option<&Fall> {
        self.faelle.get(nummer)
    }

    /// Nummer des ersten zutreffenden Falls. Außen `None`, wenn eine geprüfte Bedingung
    /// keinen Wert hat; innen `None`, wenn kein Fall zutrifft.
    pub fn aktiv<F>(&self, belegung: &F) -> Option<Option<usize>>
    where
        F: Fn(GroesseId) -> Option<f64>,
    {
        for (nummer, fall) in self.faelle.iter().enumerate() {
            if fall.bedingung.gilt(belegung)? {
                return Some(Some(nummer));
            }
        }
        Some(None)
    }

    /// Alle Größen aller Fälle und Bedingungen, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn groessen(&self) -> Vec<GroesseId> {
        let mut menge = BTreeSet::new();
        for fall in &self.faelle {
            fall.links.sammle(&mut menge);
            fall.rechts.sammle(&mut menge);
            for v in fall.bedingung.vergleiche() {
                v.links.sammle(&mut menge);
                v.rechts.sammle(&mut menge);
            }
        }
        menge.into_iter().collect()
    }

    /// Größen der Gleichungen aller Fälle: die paarbaren Ports, aufsteigend.
    #[must_use]
    pub fn gleichungsgroessen(&self) -> Vec<GroesseId> {
        let mut menge = BTreeSet::new();
        for fall in &self.faelle {
            fall.links.sammle(&mut menge);
            fall.rechts.sammle(&mut menge);
        }
        menge.into_iter().collect()
    }

    /// Größen, die in einer Bedingung stehen, aufsteigend.
    #[must_use]
    pub fn bedingungsgroessen(&self) -> Vec<GroesseId> {
        let mut menge = BTreeSet::new();
        for fall in &self.faelle {
            for v in fall.bedingung.vergleiche() {
                v.links.sammle(&mut menge);
                v.rechts.sammle(&mut menge);
            }
        }
        menge.into_iter().collect()
    }

    /// Größen, die nur in Bedingungen stehen, aufsteigend.
    #[must_use]
    pub fn nur_in_bedingungen(&self) -> Vec<GroesseId> {
        let gleichung: BTreeSet<GroesseId> = self.gleichungsgroessen().into_iter().collect();
        self.bedingungsgroessen()
            .into_iter()
            .filter(|g| !gleichung.contains(g))
            .collect()
    }

    /// Auswahlen, die die Bedingungen vergleichen, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn auswahlen(&self) -> Vec<AuswahlId> {
        Vec::new()
    }

    pub(crate) fn umbenannt(
        &self,
        neu: &impl Fn(GroesseId) -> Option<GroesseId>,
        _wahl: &impl Fn(AuswahlId) -> Option<AuswahlId>,
    ) -> Option<Self> {
        let faelle = self
            .faelle
            .iter()
            .map(|fall| {
                Some(Fall {
                    name: fall.name.clone(),
                    bedingung: match &fall.bedingung {
                        Bedingung::Wenn(vergleiche) => Bedingung::Wenn(
                            vergleiche
                                .iter()
                                .map(|v| v.umbenannt(neu))
                                .collect::<Option<_>>()?,
                        ),
                        Bedingung::Sonst => Bedingung::Sonst,
                    },
                    links: fall.links.umbenannt(neu)?,
                    rechts: fall.rechts.umbenannt(neu)?,
                })
            })
            .collect::<Option<_>>()?;
        let stufen = match &self.stufen {
            Some(t) => Some(t.umbenannt(neu)?),
            None => None,
        };
        Some(Self { faelle, stufen })
    }
}

/// Welcher Fall eines Fallblocks am Ort gilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Fallwahl {
    /// Der Fallblock.
    pub block: crate::zusatz::Blockkennung,
    /// Nummer des Falls, ab 0.
    pub fall: usize,
}
