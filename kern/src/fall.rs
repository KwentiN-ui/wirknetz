//! Fallunterscheidungen: Fallblöcke und Stufentabellen (Meilenstein 12).
//!
//! Ein Fallblock ([`Faelle`]) ist eine geordnete Liste von [`Fall`]en. Jeder Fall hat eine
//! [`Bedingung`] und genau eine Gleichung. Es gilt der erste Fall, dessen Bedingung zutrifft;
//! ein Fall `sonst` darf nur als letzter stehen. Eine Bedingung ist ein oder mehrere
//! [`Fallvergleich`]e und Wahlen `Auswahl ist Zeile`, die alle zutreffen müssen (`und`).
//! Eine Wahl ist kein Vergleich von Zahlen: Sie trifft zu oder nicht, ohne Abstand, und
//! wechselt in einem Verlauf über stetige Größen nie (Meilenstein 14).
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
//! Eine Stufentabelle mit Spalten je Zeile einer Auswahl
//!
//! ```text
//! stufen Linienlastfaktor: fF ueber linienlast je Qualitaet
//!   je:      Q8,  Q10,  Q12
//!   bis 100: 2.1, 3.22, 4.5
//! ```
//!
//! heißt je Spalte und Zeile `wenn Qualitaet ist Q8 und linienlast <= 100: fF = 2.1`, Spalte
//! um Spalte in der Reihenfolge der Tabelle; `sonst` wird je Spalte zu
//! `wenn Qualitaet ist Q8`.
//!
//! Ports eines Fallblocks sind alle Größen aller Fälle und Bedingungen. Gepaart werden nur
//! Größen der Gleichungen; eine Größe, die nur in Bedingungen steht, gehört zum Ausschnitt,
//! wird aber nie diesem Block zugeordnet.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::id::{AuswahlId, GroesseId};
use crate::modell::Zeilenwahl;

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
    /// Alle Vergleiche und alle Wahlen müssen zutreffen; zusammen mindestens eins.
    Wenn {
        /// Vergleiche von Zahlen.
        vergleiche: Vec<Fallvergleich>,
        /// Wahlen `Auswahl ist Zeile`.
        ist: Vec<Zeilenwahl>,
    },
    /// Trifft immer zu; nur als letzter Fall.
    Sonst,
}

impl Bedingung {
    /// Eine Bedingung `wenn` nur aus Vergleichen.
    #[must_use]
    pub fn wenn(vergleiche: Vec<Fallvergleich>) -> Self {
        Self::Wenn {
            vergleiche,
            ist: Vec::new(),
        }
    }

    /// Die Vergleiche; leer für `sonst`.
    #[must_use]
    pub fn vergleiche(&self) -> &[Fallvergleich] {
        match self {
            Self::Wenn { vergleiche, .. } => vergleiche,
            Self::Sonst => &[],
        }
    }

    /// Die Wahlen `Auswahl ist Zeile`; leer für `sonst`.
    #[must_use]
    pub fn ist(&self) -> &[Zeilenwahl] {
        match self {
            Self::Wenn { ist, .. } => ist,
            Self::Sonst => &[],
        }
    }

    /// Ob alle Wahlen zutreffen; `None`, wenn eine Auswahl keine Wahl hat.
    pub fn wahl_trifft<W>(&self, wahl: &W) -> Option<bool>
    where
        W: Fn(AuswahlId) -> Option<usize>,
    {
        let mut alle = true;
        for w in self.ist() {
            alle &= wahl(w.auswahl)? == w.zeile;
        }
        Some(alle)
    }

    /// Ob die Bedingung zutrifft; `None`, wenn ein Vergleich keinen Wert oder eine Auswahl
    /// keine Wahl hat. Trifft eine Wahl nicht zu, werden die Vergleiche nicht geprüft.
    pub fn gilt<F, W>(&self, belegung: &F, wahl: &W) -> Option<bool>
    where
        F: Fn(GroesseId) -> Option<f64>,
        W: Fn(AuswahlId) -> Option<usize>,
    {
        if !self.wahl_trifft(wahl)? {
            return Some(false);
        }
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
    /// Eine Bedingung `wenn` ohne Vergleich und ohne Wahl; die Nummer zählt ab 0.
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

/// Eine Zeile einer Stufentabelle: Grenze und Werte.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufe {
    /// Die Grenze.
    pub grenze: Stufengrenze,
    /// Der Wert der Größe in dieser Stufe, je Spalte einer; ohne Spalten genau einer.
    pub werte: Vec<Ausdruck>,
}

impl Stufe {
    /// Der Wert in einer Spalte, ab 0; ohne Spalten ist die Spalte 0.
    #[must_use]
    pub fn wert(&self, spalte: usize) -> Option<&Ausdruck> {
        self.werte.get(spalte)
    }
}

/// Die Spalten einer Stufentabelle `je Auswahl`: genau die Zeilen der Auswahl, jede einmal,
/// in der Reihenfolge der Tabelle.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufenspalten {
    /// Die Auswahl.
    pub auswahl: AuswahlId,
    /// Je Spalte die Nummer der Zeile der Auswahl.
    pub zeilen: Vec<usize>,
}

/// Eine Stufentabelle `stufen Name: ziel ueber ueber`, mit oder ohne `je Auswahl`, wie sie
/// gelesen wurde. Garantiert streng steigende Grenzen, `sonst` höchstens als letzte Zeile
/// und je Zeile einen Wert je Spalte, wie ihr Fallblock.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufentabelle {
    ziel: GroesseId,
    ueber: GroesseId,
    spalten: Option<Stufenspalten>,
    zeilen: Vec<Stufe>,
}

impl Stufentabelle {
    /// Eine Tabelle; der Leser prüft Grenzen und Zahl der Werte.
    pub(crate) fn neu(
        ziel: GroesseId,
        ueber: GroesseId,
        spalten: Option<Stufenspalten>,
        zeilen: Vec<Stufe>,
    ) -> Self {
        Self {
            ziel,
            ueber,
            spalten,
            zeilen,
        }
    }

    /// Die Spalten je Zeile einer Auswahl; `None` für eine Tabelle ohne `je`.
    #[must_use]
    pub fn spalten(&self) -> Option<&Stufenspalten> {
        self.spalten.as_ref()
    }

    /// Zahl der Spalten: die der Auswahl oder 1.
    #[must_use]
    pub fn spaltenzahl(&self) -> usize {
        self.spalten.as_ref().map_or(1, |s| s.zeilen.len())
    }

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

    fn umbenannt(
        &self,
        neu: &impl Fn(GroesseId) -> Option<GroesseId>,
        wahl: &impl Fn(AuswahlId) -> Option<AuswahlId>,
    ) -> Option<Self> {
        Some(Self {
            ziel: neu(self.ziel)?,
            ueber: neu(self.ueber)?,
            spalten: match &self.spalten {
                Some(s) => Some(Stufenspalten {
                    auswahl: wahl(s.auswahl)?,
                    zeilen: s.zeilen.clone(),
                }),
                None => None,
            },
            zeilen: self
                .zeilen
                .iter()
                .map(|z| {
                    Some(Stufe {
                        grenze: z.grenze,
                        werte: z
                            .werte
                            .iter()
                            .map(|w| w.umbenannt(neu))
                            .collect::<Option<_>>()?,
                    })
                })
                .collect::<Option<_>>()?,
        })
    }
}

/// Ein Fallblock: geordnete Fälle, es gilt der erste zutreffende. Garantiert mindestens einen
/// Fall, `sonst` höchstens als letzten, und jede Bedingung `wenn` mit mindestens einem
/// Vergleich oder einer Wahl.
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
    /// Bedingung weder Vergleich noch Wahl hat.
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
                Bedingung::Wenn { vergleiche, ist } if vergleiche.is_empty() && ist.is_empty() => {
                    return Err(FallFehler::BedingungLeer { fall: nummer });
                }
                Bedingung::Sonst | Bedingung::Wenn { .. } => {}
            }
        }
        Ok(Self {
            faelle,
            stufen: None,
        })
    }

    /// Der Fallblock einer Stufentabelle. Ohne Spalten je Zeile `ziel = wert` unter
    /// `ueber <= g` oder `sonst`; mit Spalten Spalte um Spalte je Zeile
    /// `wenn Auswahl ist Spalte und ueber <= g` oder `wenn Auswahl ist Spalte`. Die Namen der
    /// Fälle sind die der Zeilen, mit Spalten dazu der Spaltenname in Klammern.
    ///
    /// # Errors
    /// [`FallFehler`] wie bei [`Faelle::neu`], etwa für eine Tabelle ohne Zeile.
    pub(crate) fn aus_stufen(
        tabelle: Stufentabelle,
        zeilennamen: &[String],
        spaltennamen: &[String],
    ) -> Result<Self, FallFehler> {
        let ziel = Ausdruck::Groesse(tabelle.ziel);
        let vergleiche = |grenze: Stufengrenze| match grenze {
            Stufengrenze::Bis(g) => vec![Fallvergleich {
                links: Ausdruck::Groesse(tabelle.ueber),
                art: Vergleichsart::KleinerGleich,
                rechts: Ausdruck::Zahl(g),
            }],
            Stufengrenze::Sonst => Vec::new(),
        };
        let mut faelle = Vec::with_capacity(tabelle.zeilen.len() * tabelle.spaltenzahl());
        match &tabelle.spalten {
            None => {
                for (stufe, name) in tabelle.zeilen.iter().zip(zeilennamen) {
                    let Some(wert) = stufe.wert(0) else {
                        continue;
                    };
                    let bedingung = match stufe.grenze {
                        Stufengrenze::Sonst => Bedingung::Sonst,
                        Stufengrenze::Bis(_) => Bedingung::wenn(vergleiche(stufe.grenze)),
                    };
                    faelle.push(Fall::neu(
                        name.clone(),
                        bedingung,
                        ziel.clone(),
                        wert.clone(),
                    ));
                }
            }
            Some(spalten) => {
                for ((spalte, &zeile), spaltenname) in
                    spalten.zeilen.iter().enumerate().zip(spaltennamen)
                {
                    for (stufe, name) in tabelle.zeilen.iter().zip(zeilennamen) {
                        let Some(wert) = stufe.wert(spalte) else {
                            continue;
                        };
                        faelle.push(Fall::neu(
                            format!("{name} ({spaltenname})"),
                            Bedingung::Wenn {
                                vergleiche: vergleiche(stufe.grenze),
                                ist: vec![Zeilenwahl {
                                    auswahl: spalten.auswahl,
                                    zeile,
                                }],
                            },
                            ziel.clone(),
                            wert.clone(),
                        ));
                    }
                }
            }
        }
        let mut faelle = Self::neu(faelle)?;
        faelle.stufen = Some(tabelle);
        Ok(faelle)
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
    /// keinen Wert oder eine Auswahl keine Wahl hat; innen `None`, wenn kein Fall zutrifft.
    pub fn aktiv<F, W>(&self, belegung: &F, wahl: &W) -> Option<Option<usize>>
    where
        F: Fn(GroesseId) -> Option<f64>,
        W: Fn(AuswahlId) -> Option<usize>,
    {
        for (nummer, fall) in self.faelle.iter().enumerate() {
            if fall.bedingung.gilt(belegung, wahl)? {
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
        let mut menge = BTreeSet::new();
        for fall in &self.faelle {
            menge.extend(fall.bedingung.ist().iter().map(|w| w.auswahl));
        }
        menge.into_iter().collect()
    }

    pub(crate) fn umbenannt(
        &self,
        neu: &impl Fn(GroesseId) -> Option<GroesseId>,
        wahl: &impl Fn(AuswahlId) -> Option<AuswahlId>,
    ) -> Option<Self> {
        let faelle = self
            .faelle
            .iter()
            .map(|fall| {
                Some(Fall {
                    name: fall.name.clone(),
                    bedingung: match &fall.bedingung {
                        Bedingung::Wenn { vergleiche, ist } => Bedingung::Wenn {
                            vergleiche: vergleiche
                                .iter()
                                .map(|v| v.umbenannt(neu))
                                .collect::<Option<_>>()?,
                            ist: ist
                                .iter()
                                .map(|w| {
                                    Some(Zeilenwahl {
                                        auswahl: wahl(w.auswahl)?,
                                        zeile: w.zeile,
                                    })
                                })
                                .collect::<Option<_>>()?,
                        },
                        Bedingung::Sonst => Bedingung::Sonst,
                    },
                    links: fall.links.umbenannt(neu)?,
                    rechts: fall.rechts.umbenannt(neu)?,
                })
            })
            .collect::<Option<_>>()?;
        let stufen = match &self.stufen {
            Some(t) => Some(t.umbenannt(neu, wahl)?),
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
