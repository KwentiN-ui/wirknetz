//! Fallunterscheidungen: Fallblöcke und Stufentabellen (Meilenstein 12).
//!
//! Ein Fallblock ([`Faelle`]) ist eine geordnete Liste von [`Fall`]en. Jeder Fall hat eine
//! [`Bedingung`] und genau eine Gleichung. Es gilt der erste Fall, dessen Bedingung zutrifft;
//! ein Fall `else` darf nur als letzter stehen. Eine Bedingung ist ein oder mehrere
//! [`Fallvergleich`]e und Wahlen `Auswahl is Zeile`, die alle zutreffen müssen (`and`).
//! Eine Wahl ist kein Vergleich von Zahlen: Sie trifft zu oder nicht, ohne Abstand, und
//! wechselt in einem Verlauf über stetige Größen nie (Meilenstein 14).
//!
//! ```text
//! cases Name:
//!   if epsb < 1: Yeps = 0.2 + 0.8/epsa
//!   else: Yeps = 1/epsa
//! ```
//!
//! Eine Stufentabelle ist eine Kurzform dafür: `steps fF: fF over linienlast` mit Zeilen
//! `upto 100: 1.61` heißt `if linienlast <= 100: fF = 1.61`. Gerechnet wird sie wie der
//! Fallblock; ein aus `steps` gelesener Fallblock trägt dazu seine [`Stufentabelle`]. Ein
//! von Hand geschriebener `cases`-Block gleicher Wirkung trägt keine.
//!
//! Eine Stufentabelle mit Spalten je Zeile einer Auswahl
//!
//! ```text
//! steps Linienlastfaktor: fF over linienlast per Qualitaet
//!   per:      Q8,  Q10,  Q12
//!   upto 100: 2.1, 3.22, 4.5
//! ```
//!
//! heißt je Spalte und Zeile `if Qualitaet is Q8 and linienlast <= 100: fF = 2.1`, Spalte
//! um Spalte in der Reihenfolge der Tabelle; `else` wird je Spalte zu
//! `if Qualitaet is Q8`.
//!
//! Ports eines Fallblocks sind alle Größen aller Fälle und Bedingungen. Gepaart werden nur
//! Größen der Gleichungen; eine Größe, die nur in Bedingungen steht, gehört zum Ausschnitt,
//! wird aber nie diesem Block zugeordnet.

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::id::{AuswahlId, Ebene, GroesseId, Modellebene};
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
pub struct Fallvergleich<E: Ebene = Modellebene> {
    /// Linke Seite.
    pub links: Ausdruck<E>,
    /// Art des Vergleichs.
    pub art: Vergleichsart,
    /// Rechte Seite.
    pub rechts: Ausdruck<E>,
}

impl<E: Ebene> Fallvergleich<E> {
    /// Ob der Vergleich bei dieser Belegung zutrifft; `None`, wenn eine Seite keinen Wert
    /// hat.
    pub fn gilt<F>(&self, belegung: &F) -> Option<bool>
    where
        F: Fn(GroesseId<E>) -> Option<f64>,
    {
        Some(
            self.art
                .gilt(self.links.wert(belegung)?, self.rechts.wert(belegung)?),
        )
    }

    /// Der Vergleich in der Form `klein <= gross` oder `klein < gross` wie ein Nachweis:
    /// kleinere Seite, größere Seite und ob er streng ist.
    #[must_use]
    pub fn als_nachweis(&self) -> (&Ausdruck<E>, &Ausdruck<E>, bool) {
        match self.art {
            Vergleichsart::Kleiner => (&self.links, &self.rechts, true),
            Vergleichsart::KleinerGleich => (&self.links, &self.rechts, false),
            Vergleichsart::Groesser => (&self.rechts, &self.links, true),
            Vergleichsart::GroesserGleich => (&self.rechts, &self.links, false),
        }
    }

    fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
    ) -> Option<Fallvergleich<F>> {
        Some(Fallvergleich {
            links: self.links.umbenannt(neu)?,
            art: self.art,
            rechts: self.rechts.umbenannt(neu)?,
        })
    }
}

/// Die Bedingung eines Falls.
#[derive(Debug, Clone, PartialEq)]
pub enum Bedingung<E: Ebene = Modellebene> {
    /// Alle Vergleiche und alle Wahlen müssen zutreffen; zusammen mindestens eins.
    Wenn {
        /// Vergleiche von Zahlen.
        vergleiche: Vec<Fallvergleich<E>>,
        /// Wahlen `Auswahl is Zeile`.
        ist: Vec<Zeilenwahl<E>>,
    },
    /// Trifft immer zu; nur als letzter Fall.
    Sonst,
}

impl<E: Ebene> Bedingung<E> {
    /// Eine Bedingung `if` nur aus Vergleichen.
    #[must_use]
    pub fn wenn(vergleiche: Vec<Fallvergleich<E>>) -> Self {
        Self::Wenn {
            vergleiche,
            ist: Vec::new(),
        }
    }

    /// Die Vergleiche; leer für `else`.
    #[must_use]
    pub fn vergleiche(&self) -> &[Fallvergleich<E>] {
        match self {
            Self::Wenn { vergleiche, .. } => vergleiche,
            Self::Sonst => &[],
        }
    }

    /// Die Wahlen `Auswahl is Zeile`; leer für `else`.
    #[must_use]
    pub fn ist(&self) -> &[Zeilenwahl<E>] {
        match self {
            Self::Wenn { ist, .. } => ist,
            Self::Sonst => &[],
        }
    }

    /// Ob alle Wahlen zutreffen; `None`, wenn eine Auswahl keine Wahl hat.
    pub fn wahl_trifft<W>(&self, wahl: &W) -> Option<bool>
    where
        W: Fn(AuswahlId<E>) -> Option<usize>,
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
        F: Fn(GroesseId<E>) -> Option<f64>,
        W: Fn(AuswahlId<E>) -> Option<usize>,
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
pub struct Fall<E: Ebene = Modellebene> {
    name: String,
    bedingung: Bedingung<E>,
    links: Ausdruck<E>,
    rechts: Ausdruck<E>,
}

impl<E: Ebene> Fall<E> {
    /// Ein Fall. Der Name nennt ihn in Meldungen, etwa `upto 200`, `else` oder
    /// `if epsb < 1`.
    #[must_use]
    pub fn neu(
        name: impl Into<String>,
        bedingung: Bedingung<E>,
        links: Ausdruck<E>,
        rechts: Ausdruck<E>,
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
    pub fn bedingung(&self) -> &Bedingung<E> {
        &self.bedingung
    }

    /// Linke Seite der Gleichung.
    #[must_use]
    pub fn links(&self) -> &Ausdruck<E> {
        &self.links
    }

    /// Rechte Seite der Gleichung.
    #[must_use]
    pub fn rechts(&self) -> &Ausdruck<E> {
        &self.rechts
    }

    /// Größen der Gleichung, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn gleichungsgroessen(&self) -> Vec<GroesseId<E>> {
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
    /// `else` steht nicht als letzter Fall; die Nummer zählt ab 0.
    SonstNichtZuletzt {
        /// Nummer des Falls `else`.
        fall: usize,
    },
    /// Eine Bedingung `if` ohne Vergleich und ohne Wahl; die Nummer zählt ab 0.
    BedingungLeer {
        /// Nummer des Falls.
        fall: usize,
    },
}

impl fmt::Display for FallFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Leer => schreibe!(
                f,
                "Fallblock ohne Fall, mindestens ein `if` oder `else`",
                "case block without a case, at least one `if` or `else`"
            ),
            Self::SonstNichtZuletzt { fall } => schreibe!(
                f,
                "`else` steht als Fall {} und nicht als letzter Fall",
                "`else` is case {} and not the last case",
                fall + 1
            ),
            Self::BedingungLeer { fall } => {
                schreibe!(
                    f,
                    "Fall {} hat eine Bedingung ohne Vergleich",
                    "case {} has a condition without a comparison",
                    fall + 1
                )
            }
        }
    }
}

impl Error for FallFehler {}

/// Grenze einer Zeile einer Stufentabelle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stufengrenze {
    /// `upto g`: gilt für `over <= g`, wenn keine Zeile davor gilt.
    Bis(f64),
    /// `else`: gilt oberhalb der letzten Grenze.
    Sonst,
}

/// Eine Zeile einer Stufentabelle: Grenze und Werte.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufe<E: Ebene = Modellebene> {
    /// Die Grenze.
    pub grenze: Stufengrenze,
    /// Der Wert der Größe in dieser Stufe, je Spalte einer; ohne Spalten genau einer.
    pub werte: Vec<Ausdruck<E>>,
}

impl<E: Ebene> Stufe<E> {
    /// Der Wert in einer Spalte, ab 0; ohne Spalten ist die Spalte 0.
    #[must_use]
    pub fn wert(&self, spalte: usize) -> Option<&Ausdruck<E>> {
        self.werte.get(spalte)
    }
}

/// Die Spalten einer Stufentabelle `per Auswahl`: genau die Zeilen der Auswahl, jede einmal,
/// in der Reihenfolge der Tabelle.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufenspalten<E: Ebene = Modellebene> {
    /// Die Auswahl.
    pub auswahl: AuswahlId<E>,
    /// Je Spalte die Nummer der Zeile der Auswahl.
    pub zeilen: Vec<usize>,
}

/// Eine Stufentabelle `steps Name: ziel over over`, mit oder ohne `per Auswahl`, wie sie
/// gelesen wurde. Garantiert streng steigende Grenzen, `else` höchstens als letzte Zeile
/// und je Zeile einen Wert je Spalte, wie ihr Fallblock.
#[derive(Debug, Clone, PartialEq)]
pub struct Stufentabelle<E: Ebene = Modellebene> {
    ziel: GroesseId<E>,
    ueber: GroesseId<E>,
    spalten: Option<Stufenspalten<E>>,
    zeilen: Vec<Stufe<E>>,
}

impl<E: Ebene> Stufentabelle<E> {
    /// Eine Tabelle; der Leser prüft Grenzen und Zahl der Werte.
    pub(crate) fn neu(
        ziel: GroesseId<E>,
        ueber: GroesseId<E>,
        spalten: Option<Stufenspalten<E>>,
        zeilen: Vec<Stufe<E>>,
    ) -> Self {
        Self {
            ziel,
            ueber,
            spalten,
            zeilen,
        }
    }

    /// Die Spalten je Zeile einer Auswahl; `None` für eine Tabelle ohne `per`.
    #[must_use]
    pub fn spalten(&self) -> Option<&Stufenspalten<E>> {
        self.spalten.as_ref()
    }

    /// Zahl der Spalten: die der Auswahl oder 1.
    #[must_use]
    pub fn spaltenzahl(&self) -> usize {
        self.spalten.as_ref().map_or(1, |s| s.zeilen.len())
    }

    /// Die Größe, deren Werte die Tabelle angibt.
    #[must_use]
    pub fn ziel(&self) -> GroesseId<E> {
        self.ziel
    }

    /// Die Größe, über der die Tabelle steht.
    #[must_use]
    pub fn ueber(&self) -> GroesseId<E> {
        self.ueber
    }

    /// Die Zeilen in ihrer Reihenfolge, eine je Fall des Fallblocks.
    #[must_use]
    pub fn zeilen(&self) -> &[Stufe<E>] {
        &self.zeilen
    }

    fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
        wahl: &impl Fn(AuswahlId<E>) -> Option<AuswahlId<F>>,
    ) -> Option<Stufentabelle<F>> {
        Some(Stufentabelle {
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
/// Fall, `else` höchstens als letzten, und jede Bedingung `if` mit mindestens einem
/// Vergleich oder einer Wahl.
#[derive(Debug, Clone, PartialEq)]
#[expect(clippy::struct_field_names, reason = "die Fälle der Fälle")]
pub struct Faelle<E: Ebene = Modellebene> {
    faelle: Vec<Fall<E>>,
    stufen: Option<Stufentabelle<E>>,
    /// Eine Spalte einer Variantentabelle mit freien Zellen: Eine Zeile ohne Fall lässt die
    /// Größe frei, der Block gilt dort nicht (statt `kein Fall trifft zu`).
    luecken: bool,
}

impl<E: Ebene> Faelle<E> {
    /// Dieselben Fälle für eine Spalte mit freien Zellen: Eine Zeile ohne Fall lässt die
    /// Größe frei.
    #[must_use]
    pub(crate) fn mit_luecken(mut self) -> Self {
        self.luecken = true;
        self
    }

    /// Dieselben Bedingungen mit anderen Gleichungen: `neu` gibt zu jedem Fall sein neues
    /// `links = rechts`. Eine Stufentabelle fällt weg, gerechnet wird mit den Fällen.
    pub(crate) fn mit_gleichungen<Er>(
        &self,
        mut neu: impl FnMut(&Fall<E>) -> Result<(Ausdruck<E>, Ausdruck<E>), Er>,
    ) -> Result<Self, Er> {
        let mut faelle = Vec::with_capacity(self.faelle.len());
        for fall in &self.faelle {
            let (links, rechts) = neu(fall)?;
            faelle.push(Fall {
                name: fall.name.clone(),
                bedingung: fall.bedingung.clone(),
                links,
                rechts,
            });
        }
        Ok(Self {
            faelle,
            stufen: None,
            luecken: self.luecken,
        })
    }

    /// Prüft die Fälle.
    ///
    /// # Errors
    /// [`FallFehler`], wenn kein Fall da ist, `else` nicht zuletzt steht oder eine
    /// Bedingung weder Vergleich noch Wahl hat.
    pub fn neu(faelle: Vec<Fall<E>>) -> Result<Self, FallFehler> {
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
            luecken: false,
        })
    }

    /// Der Fallblock einer Stufentabelle. Ohne Spalten je Zeile `goal = wert` unter
    /// `over <= g` oder `else`; mit Spalten Spalte um Spalte je Zeile
    /// `if Auswahl is Spalte and over <= g` oder `if Auswahl is Spalte`. Die Namen der
    /// Fälle sind die der Zeilen, mit Spalten dazu der Spaltenname in Klammern.
    ///
    /// # Errors
    /// [`FallFehler`] wie bei [`Faelle::neu`], etwa für eine Tabelle ohne Zeile.
    pub(crate) fn aus_stufen(
        tabelle: Stufentabelle<E>,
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

    /// Die Stufentabelle, wenn der Fallblock aus `steps` gelesen wurde.
    #[must_use]
    pub fn stufentabelle(&self) -> Option<&Stufentabelle<E>> {
        self.stufen.as_ref()
    }

    /// Die Fälle in ihrer Reihenfolge.
    #[must_use]
    pub fn faelle(&self) -> &[Fall<E>] {
        &self.faelle
    }

    /// Ein Fall nach Nummer.
    #[must_use]
    pub fn fall(&self, nummer: usize) -> Option<&Fall<E>> {
        self.faelle.get(nummer)
    }

    /// Nummer des ersten zutreffenden Falls. Außen `None`, wenn eine geprüfte Bedingung
    /// keinen Wert oder eine Auswahl keine Wahl hat; innen `None`, wenn kein Fall zutrifft.
    pub fn aktiv<F, W>(&self, belegung: &F, wahl: &W) -> Option<Option<usize>>
    where
        F: Fn(GroesseId<E>) -> Option<f64>,
        W: Fn(AuswahlId<E>) -> Option<usize>,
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
    pub fn groessen(&self) -> Vec<GroesseId<E>> {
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
    pub fn gleichungsgroessen(&self) -> Vec<GroesseId<E>> {
        let mut menge = BTreeSet::new();
        for fall in &self.faelle {
            fall.links.sammle(&mut menge);
            fall.rechts.sammle(&mut menge);
        }
        menge.into_iter().collect()
    }

    /// Größen, die in einer Bedingung stehen, aufsteigend.
    #[must_use]
    pub fn bedingungsgroessen(&self) -> Vec<GroesseId<E>> {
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
    pub fn nur_in_bedingungen(&self) -> Vec<GroesseId<E>> {
        let gleichung: BTreeSet<GroesseId<E>> = self.gleichungsgroessen().into_iter().collect();
        self.bedingungsgroessen()
            .into_iter()
            .filter(|g| !gleichung.contains(g))
            .collect()
    }

    /// Auswahlen, die die Bedingungen vergleichen, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn auswahlen(&self) -> Vec<AuswahlId<E>> {
        let mut menge = BTreeSet::new();
        for fall in &self.faelle {
            menge.extend(fall.bedingung.ist().iter().map(|w| w.auswahl));
        }
        menge.into_iter().collect()
    }

    /// Die Fälle, die bei festen Wahlen noch gelten können, in ihrer Reihenfolge; `None`,
    /// wenn das alle sind. Ein Fall fällt weg, wenn eine seiner Wahlen fest auf eine andere
    /// Zeile steht, und hinter einem Fall, der sicher gilt (`else` oder nur feste, passende
    /// Wahlen). Eine Auswahl ohne feste Wahl kann jede Zeile haben. Auch `None`, wenn kein
    /// Fall gelten kann.
    pub(crate) fn moegliche<W>(&self, fest: &W) -> Option<Vec<usize>>
    where
        W: Fn(AuswahlId<E>) -> Option<usize>,
    {
        let mut moegliche = Vec::new();
        for (nummer, fall) in self.faelle.iter().enumerate() {
            let ist = fall.bedingung.ist();
            if ist
                .iter()
                .any(|w| fest(w.auswahl).is_some_and(|z| z != w.zeile))
            {
                continue;
            }
            moegliche.push(nummer);
            let sicher = fall.bedingung.vergleiche().is_empty()
                && ist.iter().all(|w| fest(w.auswahl).is_some());
            if sicher {
                break;
            }
        }
        // Eine Zeile ohne Fall lässt bei einer Spalte mit freien Zellen die Größe frei.
        if moegliche.is_empty() && self.luecken {
            return Some(moegliche);
        }
        // Kann kein Fall gelten, bleibt der Block, wie er ist: Das Rechnen sagt dann, dass
        // kein Fall zutrifft.
        (!moegliche.is_empty() && moegliche.len() < self.faelle.len()).then_some(moegliche)
    }

    /// Gleichungsgrößen und Größen nur in Bedingungen dieser Fälle, je aufsteigend.
    pub(crate) fn groessen_der_faelle(
        &self,
        nummern: &[usize],
    ) -> (Vec<GroesseId<E>>, Vec<GroesseId<E>>) {
        let mut gleichung = BTreeSet::new();
        let mut bedingung = BTreeSet::new();
        for fall in nummern.iter().filter_map(|&n| self.faelle.get(n)) {
            fall.links.sammle(&mut gleichung);
            fall.rechts.sammle(&mut gleichung);
            for v in fall.bedingung.vergleiche() {
                v.links.sammle(&mut bedingung);
                v.rechts.sammle(&mut bedingung);
            }
        }
        let nur = bedingung
            .into_iter()
            .filter(|g| !gleichung.contains(g))
            .collect();
        (gleichung.into_iter().collect(), nur)
    }

    /// Alle Paare von Seiten zum Prüfen und Umrechnen der Einheiten: je Fall seine Vergleiche
    /// und seine Gleichung, mit dem Namen des Falls. Die Stufentabelle bleibt, wie sie
    /// gelesen wurde; gerechnet wird mit den Fällen.
    pub(crate) fn beziehungen_mut(&mut self) -> Vec<(&str, &mut Ausdruck<E>, &mut Ausdruck<E>)> {
        let mut paare = Vec::new();
        for fall in &mut self.faelle {
            if let Bedingung::Wenn { vergleiche, .. } = &mut fall.bedingung {
                for v in vergleiche {
                    paare.push((fall.name.as_str(), &mut v.links, &mut v.rechts));
                }
            }
            paare.push((fall.name.as_str(), &mut fall.links, &mut fall.rechts));
        }
        paare
    }

    pub(crate) fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
        wahl: &impl Fn(AuswahlId<E>) -> Option<AuswahlId<F>>,
    ) -> Option<Faelle<F>> {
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
        Some(Faelle {
            faelle,
            stufen,
            luecken: self.luecken,
        })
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
