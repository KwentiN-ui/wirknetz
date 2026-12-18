//! Formelteile für Verläufe über einer Laufgröße (`domain x [m] 0..L`).
//!
//! Ein Verlauf (eine Feldgröße wie `w(x)`) steht in Formeln wie eine Größe: `w` ist ihr
//! Wert an der laufenden Stelle, die Laufgröße `x` selbst ebenso. Dazu kommen die Teile
//! dieses Moduls ([`Feldknoten`]):
//!
//! ```text
//! der(w)  der(w, 2)          Ableitung nach der eigenen Laufgröße (Verlauf)
//! w(L)    der(w)(a)          Wert an einer Stelle (Zahl)
//! max(w)  min(w)             größter/kleinster Wert über den Bereich (Zahl)
//! argmax(w)  argmin(w)       Ort davon (Zahl, Einheit der Laufgröße)
//! integral(q)                Integral über den ganzen Bereich (Zahl)
//! integral(q, a, b)          Integral von a bis b (Zahl; mit b = x ein Verlauf)
//! first(omega >= 0.9*w0)     erste Stelle, an der die Bedingung gilt (Zahl)
//! jump(V, a)                 Sprung V(a+) - V(a-) an einer inneren Stelle (Zahl)
//! ```
//!
//! Der Leser kennt nur die Schreibweise. Ob ein Teil ein Verlauf oder eine Zahl ist und ob
//! die Laufgrößen zusammenpassen, prüft der [`crate::ModellBauer`] mit dem Wissen, welche
//! Größe ein Verlauf ist ([`crate::feld`]).

use std::collections::BTreeSet;
use std::fmt;
use std::num::NonZeroU8;

use super::{Ausdruck, FormelFehler, Knoten, Leser};
use crate::id::{Ebene, GroesseId, Modellebene};
use crate::werkzeug::abtasten::Abtastart;

/// Höchste Ordnung einer Ableitung `der(w, n)`.
pub const HOECHSTE_ORDNUNG: u8 = 9;

/// Ordnung einer Ableitung, `1..=`[`HOECHSTE_ORDNUNG`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ordnung(NonZeroU8);

impl Ordnung {
    /// Die erste Ableitung.
    pub const EINS: Self = Self(NonZeroU8::MIN);

    /// Ordnung `n`, `None` außerhalb von `1..=`[`HOECHSTE_ORDNUNG`].
    #[must_use]
    pub fn neu(n: u8) -> Option<Self> {
        if n > HOECHSTE_ORDNUNG {
            return None;
        }
        NonZeroU8::new(n).map(Self)
    }

    /// Die Ordnung als Zahl.
    #[must_use]
    pub fn get(self) -> u8 {
        self.0.get()
    }

    /// Eine Ordnung höher, `None` über [`HOECHSTE_ORDNUNG`].
    #[must_use]
    pub fn hoeher(self) -> Option<Self> {
        Self::neu(self.get().checked_add(1)?)
    }
}

/// Kennwert eines Verlaufs über den ganzen Bereich.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kennart {
    /// `max(w)`: größter Wert.
    Max,
    /// `min(w)`: kleinster Wert.
    Min,
    /// `argmax(w)`: Ort des größten Werts.
    ArgMax,
    /// `argmin(w)`: Ort des kleinsten Werts.
    ArgMin,
}

impl Kennart {
    /// Name, wie er in Formeln steht.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Max => "max",
            Self::Min => "min",
            Self::ArgMax => "argmax",
            Self::ArgMin => "argmin",
        }
    }

    /// `true` für `argmax` und `argmin`: Das Ergebnis ist ein Ort.
    #[must_use]
    pub fn ist_ort(self) -> bool {
        matches!(self, Self::ArgMax | Self::ArgMin)
    }

    /// `true` für `max` und `argmax`.
    #[must_use]
    pub fn sucht_groesstes(self) -> bool {
        matches!(self, Self::Max | Self::ArgMax)
    }
}

/// Vergleich in `first(links <vergleich> rechts)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Schwelle {
    /// `>=`
    AbGleich,
    /// `>`
    Ueber,
    /// `<=`
    BisGleich,
    /// `<`
    Unter,
}

impl Schwelle {
    /// Das Zeichen, wie es in Formeln steht.
    #[must_use]
    pub fn zeichen(self) -> &'static str {
        match self {
            Self::AbGleich => ">=",
            Self::Ueber => ">",
            Self::BisGleich => "<=",
            Self::Unter => "<",
        }
    }

    /// `true`, wenn die Bedingung bei wachsendem `links - rechts` eintritt (`>=`, `>`).
    #[must_use]
    pub fn von_unten(self) -> bool {
        matches!(self, Self::AbGleich | Self::Ueber)
    }
}

/// Verlauf, Ordnung und genannte Laufgröße aus `der(...)`.
type Ableitungsangabe<E> = (GroesseId<E>, Ordnung, Option<GroesseId<E>>);

/// Ein Formelteil über Verläufe (siehe Moduldoku).
#[derive(Debug, Clone, PartialEq)]
pub enum Feldknoten<E: Ebene = Modellebene> {
    /// `der(w)`, `der(w, n)`, `der(w, x)`, `der(w, x, n)`: `n`-te Ableitung des Verlaufs
    /// `feld` nach seiner Laufgröße an der laufenden Stelle. Ein Verlauf.
    Ableitung {
        /// Der abgeleitete Verlauf.
        feld: GroesseId<E>,
        /// Ordnung der Ableitung.
        ordnung: Ordnung,
        /// Die Laufgröße, wenn sie dasteht (`der(T, Time)`); sie muss die des Verlaufs sein.
        /// Vorrat für Verläufe über mehreren Laufgrößen (`der(T, X, 2)`).
        nach: Option<GroesseId<E>>,
    },
    /// `w(a)`, `der(w)(a)`: der Verlauf `verlauf` an der Stelle `an`. Eine Zahl.
    Stelle {
        /// Ein Verlauf, gelesen nur `w` oder `der(w, n)`.
        verlauf: Ausdruck<E>,
        /// Die Stelle, eine Zahl in der Einheit der Laufgröße.
        an: Ausdruck<E>,
    },
    /// `max(w)`, `min(w)`, `argmax(w)`, `argmin(w)` über den ganzen Bereich. Eine Zahl.
    Kennwert {
        /// Welcher Kennwert.
        art: Kennart,
        /// Der Verlauf.
        verlauf: Ausdruck<E>,
    },
    /// `integral(q)` über den ganzen Bereich oder `integral(q, a, b)`. Eine Zahl, mit der
    /// Laufgröße als oberer Grenze ein Verlauf.
    Integral {
        /// Der Integrand, ein Verlauf.
        verlauf: Ausdruck<E>,
        /// Untere und obere Grenze, ohne Angabe der ganze Bereich.
        grenzen: Option<(Ausdruck<E>, Ausdruck<E>)>,
    },
    /// `first(links >= rechts)`: die erste Stelle, an der die Bedingung gilt. Eine Zahl.
    Erste {
        /// Linke Seite, ein Verlauf oder eine Zahl.
        links: Ausdruck<E>,
        /// Der Vergleich.
        schwelle: Schwelle,
        /// Rechte Seite, ein Verlauf oder eine Zahl.
        rechts: Ausdruck<E>,
    },
    /// `jump(V, a)`: Sprung `V(a+) - V(a-)` an der Stelle `an`. Eine Zahl.
    Sprung {
        /// Der springende Verlauf.
        feld: GroesseId<E>,
        /// Die Stelle.
        an: Ausdruck<E>,
    },
    /// `top(S, x)`, `cut_y(S, x, P)`, `revolve_volume(S)` …: eine Skizze an einer Stelle
    /// abgetastet oder ausgemessen (siehe [`crate::werkzeug::abtasten`]). Mit einer
    /// Laufgröße als Stelle ein Verlauf, sonst eine Zahl. Der Leser kennt die Skizze nur
    /// beim Namen; der [`crate::ModellBauer`] senkt den Knoten in eine innere Größe ab.
    Abtastung {
        /// Welche Funktion.
        art: Abtastart,
        /// Name der Skizze, wie er dasteht.
        skizze: String,
        /// Die Stelle, ohne bei den Funktionen für die ganze Skizze.
        stelle: Option<Ausdruck<E>>,
        /// Ein Punkt der Skizze, ab dem die Stelle zählt.
        bezug: Option<String>,
    },
}

impl<E: Ebene> Feldknoten<E> {
    /// Die Teilausdrücke in fester Reihenfolge.
    pub(crate) fn teile(&self) -> Vec<&Ausdruck<E>> {
        match self {
            Self::Ableitung { .. } => Vec::new(),
            Self::Stelle { verlauf, an } => vec![verlauf, an],
            Self::Kennwert { verlauf, .. } => vec![verlauf],
            Self::Integral { verlauf, grenzen } => match grenzen {
                Some((a, b)) => vec![verlauf, a, b],
                None => vec![verlauf],
            },
            Self::Erste { links, rechts, .. } => vec![links, rechts],
            Self::Sprung { an, .. } => vec![an],
            Self::Abtastung { stelle, .. } => stelle.iter().collect(),
        }
    }

    /// Die Teilausdrücke zum Ändern, in derselben Reihenfolge wie [`Feldknoten::teile`].
    pub(crate) fn teile_mut(&mut self) -> Vec<&mut Ausdruck<E>> {
        match self {
            Self::Ableitung { .. } => Vec::new(),
            Self::Stelle { verlauf, an } => vec![verlauf, an],
            Self::Kennwert { verlauf, .. } => vec![verlauf],
            Self::Integral { verlauf, grenzen } => match grenzen {
                Some((a, b)) => vec![verlauf, a, b],
                None => vec![verlauf],
            },
            Self::Erste { links, rechts, .. } => vec![links, rechts],
            Self::Sprung { an, .. } => vec![an],
            Self::Abtastung { stelle, .. } => stelle.iter_mut().collect(),
        }
    }

    /// Die Verläufe, die der Knoten selbst nennt (nicht die in Teilausdrücken).
    pub(crate) fn eigene_groesse(&self) -> Option<GroesseId<E>> {
        match self {
            Self::Ableitung { feld, .. } | Self::Sprung { feld, .. } => Some(*feld),
            Self::Stelle { .. }
            | Self::Kennwert { .. }
            | Self::Integral { .. }
            | Self::Erste { .. }
            | Self::Abtastung { .. } => None,
        }
    }

    pub(super) fn sammle(&self, ziel: &mut BTreeSet<GroesseId<E>>) {
        if let Some(g) = self.eigene_groesse() {
            ziel.insert(g);
        }
        for teil in self.teile() {
            teil.sammle(ziel);
        }
    }

    pub(super) fn vorkommen(&self, groesse: GroesseId<E>) -> usize {
        usize::from(self.eigene_groesse() == Some(groesse))
            + self
                .teile()
                .into_iter()
                .map(|t| t.vorkommen(groesse))
                .sum::<usize>()
    }

    pub(super) fn abgeleitet(&self, ziel: &mut BTreeSet<GroesseId<E>>) {
        if let Self::Ableitung { feld, .. } = self {
            ziel.insert(*feld);
        }
        for teil in self.teile() {
            teil.sammle_abgeleitete(ziel);
        }
    }

    pub(super) fn knoten(&self) -> usize {
        1 + self
            .teile()
            .into_iter()
            .map(Ausdruck::knoten)
            .sum::<usize>()
    }

    pub(super) fn hat_einheit(&self) -> bool {
        self.teile().into_iter().any(Ausdruck::hat_einheit)
    }

    pub(super) fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
    ) -> Option<Feldknoten<F>> {
        Some(match self {
            Self::Ableitung {
                feld,
                ordnung,
                nach,
            } => Feldknoten::Ableitung {
                feld: neu(*feld)?,
                ordnung: *ordnung,
                nach: match nach {
                    Some(x) => Some(neu(*x)?),
                    None => None,
                },
            },
            Self::Stelle { verlauf, an } => Feldknoten::Stelle {
                verlauf: verlauf.umbenannt(neu)?,
                an: an.umbenannt(neu)?,
            },
            Self::Kennwert { art, verlauf } => Feldknoten::Kennwert {
                art: *art,
                verlauf: verlauf.umbenannt(neu)?,
            },
            Self::Integral { verlauf, grenzen } => Feldknoten::Integral {
                verlauf: verlauf.umbenannt(neu)?,
                grenzen: match grenzen {
                    Some((a, b)) => Some((a.umbenannt(neu)?, b.umbenannt(neu)?)),
                    None => None,
                },
            },
            Self::Erste {
                links,
                schwelle,
                rechts,
            } => Feldknoten::Erste {
                links: links.umbenannt(neu)?,
                schwelle: *schwelle,
                rechts: rechts.umbenannt(neu)?,
            },
            Self::Sprung { feld, an } => Feldknoten::Sprung {
                feld: neu(*feld)?,
                an: an.umbenannt(neu)?,
            },
            Self::Abtastung {
                art,
                skizze,
                stelle,
                bezug,
            } => Feldknoten::Abtastung {
                art: *art,
                skizze: skizze.clone(),
                stelle: match stelle {
                    Some(s) => Some(s.umbenannt(neu)?),
                    None => None,
                },
                bezug: bezug.clone(),
            },
        })
    }
}

impl Feldknoten {
    /// Derselbe Knoten mit vereinfachten Teilausdrücken.
    pub(super) fn vereinfacht(&self) -> Self {
        let mut neu = self.clone();
        for teil in neu.teile_mut() {
            *teil = teil.vereinfacht();
        }
        neu
    }
}

/// Schreibt einen Feldknoten in der Schreibweise des Textformats. `teil` schreibt einen
/// Teilausdruck ohne äußere Klammern, `name` eine Größe.
pub(super) fn schreibe<'a, E: Ebene>(
    f: &mut fmt::Formatter<'_>,
    knoten: &'a Feldknoten<E>,
    teil: &dyn Fn(&mut fmt::Formatter<'_>, &'a Ausdruck<E>) -> fmt::Result,
    name: &dyn Fn(&mut fmt::Formatter<'_>, GroesseId<E>) -> fmt::Result,
) -> fmt::Result {
    let ableitung = |f: &mut fmt::Formatter<'_>,
                     feld: GroesseId<E>,
                     ordnung: Ordnung,
                     nach: Option<GroesseId<E>>| {
        write!(f, "der(")?;
        name(f, feld)?;
        if let Some(x) = nach {
            write!(f, ", ")?;
            name(f, x)?;
        }
        if ordnung.get() > 1 {
            write!(f, ", {}", ordnung.get())?;
        }
        write!(f, ")")
    };
    match knoten {
        Feldknoten::Ableitung {
            feld,
            ordnung,
            nach,
        } => ableitung(f, *feld, *ordnung, *nach),
        Feldknoten::Stelle { verlauf, an } => {
            match ohne_umrechnung(verlauf) {
                Ausdruck::Groesse(g) => name(f, *g)?,
                Ausdruck::Feld(k) => match &**k {
                    Feldknoten::Ableitung {
                        feld,
                        ordnung,
                        nach,
                    } => ableitung(f, *feld, *ordnung, *nach)?,
                    andere => {
                        write!(f, "(")?;
                        schreibe(f, andere, teil, name)?;
                        write!(f, ")")?;
                    }
                },
                andere => {
                    write!(f, "(")?;
                    teil(f, andere)?;
                    write!(f, ")")?;
                }
            }
            write!(f, "(")?;
            teil(f, an)?;
            write!(f, ")")
        }
        Feldknoten::Kennwert { art, verlauf } => {
            write!(f, "{}(", art.name())?;
            teil(f, verlauf)?;
            write!(f, ")")
        }
        Feldknoten::Integral { verlauf, grenzen } => {
            write!(f, "integral(")?;
            teil(f, verlauf)?;
            if let Some((a, b)) = grenzen {
                write!(f, ", ")?;
                teil(f, a)?;
                write!(f, ", ")?;
                teil(f, b)?;
            }
            write!(f, ")")
        }
        Feldknoten::Erste {
            links,
            schwelle,
            rechts,
        } => {
            write!(f, "first(")?;
            teil(f, links)?;
            write!(f, " {} ", schwelle.zeichen())?;
            teil(f, rechts)?;
            write!(f, ")")
        }
        Feldknoten::Sprung { feld, an } => {
            write!(f, "jump(")?;
            name(f, *feld)?;
            write!(f, ", ")?;
            teil(f, an)?;
            write!(f, ")")
        }
        Feldknoten::Abtastung {
            art,
            skizze,
            stelle,
            bezug,
        } => schreibe_abtastung(f, (*art, skizze, bezug.as_deref()), stelle.as_ref(), teil),
    }
}

/// `S.top(x)`, `S.top(x, P)`, `S.min_x()` und `S.ray(P, phi)`.
fn schreibe_abtastung<'a, E: Ebene>(
    f: &mut fmt::Formatter<'_>,
    (art, skizze, bezug): (Abtastart, &str, Option<&str>),
    stelle: Option<&'a Ausdruck<E>>,
    teil: &dyn Fn(&mut fmt::Formatter<'_>, &'a Ausdruck<E>) -> fmt::Result,
) -> fmt::Result {
    write!(f, "{skizze}.{}(", art.name())?;
    // `S.ray(P, phi)`: erst der Punkt, dann der Winkel.
    let (vor, nach) = if art == Abtastart::Ray {
        (bezug, None)
    } else {
        (None, bezug)
    };
    let mut erstes = true;
    let mut komma = |f: &mut fmt::Formatter<'_>| {
        let r = if erstes { Ok(()) } else { write!(f, ", ") };
        erstes = false;
        r
    };
    if let Some(bezug) = vor {
        komma(f)?;
        write!(f, "{bezug}")?;
    }
    if let Some(stelle) = stelle {
        komma(f)?;
        teil(f, stelle)?;
    }
    if let Some(bezug) = nach {
        komma(f)?;
        write!(f, "{bezug}")?;
    }
    write!(f, ")")
}

/// Der Ausdruck ohne die unsichtbare Umrechnung in SI.
pub(crate) fn ohne_umrechnung<E: Ebene>(a: &Ausdruck<E>) -> &Ausdruck<E> {
    match a {
        Ausdruck::Umgerechnet { innen, .. } => ohne_umrechnung(innen),
        andere => andere,
    }
}

/// Namen der Funktionen über Verläufe, die der Leser kennt (dazu `max`/`min` mit einem
/// Argument).
pub const FELDFUNKTIONEN: [&str; 6] = ["der", "argmax", "argmin", "integral", "first", "jump"];

impl<E: Ebene, F> Leser<'_, F>
where
    F: Fn(&str) -> Option<GroesseId<E>>,
{
    /// Liest einen Formelteil über Verläufe, wenn hinter `name` eine Klammer folgt und der
    /// Name eine der Funktionen über Verläufe, `max`/`min` oder eine Größe ist (`w(L)`).
    /// `Ok(None)`: kein solcher Teil, der Leser steht unverändert.
    #[expect(
        clippy::too_many_lines,
        reason = "ein Fall je Formelteil über Verläufe, wie in der Grammatik"
    )]
    pub(super) fn feldteil(&mut self, name: &str) -> Result<Option<Knoten<E>>, FormelFehler> {
        let vor = self.pos;
        if self.naechstes() != Some(b'(') {
            self.pos = vor;
            return Ok(None);
        }
        let knoten = match name {
            "der" => {
                self.pos += 1;
                let (feld, ordnung, nach) = self.ableitungsangabe()?;
                let knoten = Feldknoten::Ableitung {
                    feld,
                    ordnung,
                    nach,
                };
                // `der(w)(a)`: die Ableitung an einer Stelle.
                return self
                    .vielleicht_stelle(Ausdruck::Feld(Box::new(knoten)), 1)
                    .map(Some);
            }
            "argmax" | "argmin" => {
                self.pos += 1;
                let (verlauf, t) = self.tiefer(Self::summe)?;
                self.klammer_zu()?;
                let art = if name == "argmax" {
                    Kennart::ArgMax
                } else {
                    Kennart::ArgMin
                };
                (Feldknoten::Kennwert { art, verlauf }, t)
            }
            "max" | "min" => {
                self.pos += 1;
                let (a, ta) = self.tiefer(Self::summe)?;
                if self.nimm(b',') {
                    let (b, tb) = self.tiefer(Self::summe)?;
                    self.klammer_zu()?;
                    let extrem = super::Extrem::aus_name(name).unwrap_or(super::Extrem::Min);
                    return self
                        .knoten(
                            Ausdruck::Extrem(extrem, Box::new(a), Box::new(b)),
                            1 + ta.max(tb),
                        )
                        .map(Some);
                }
                self.klammer_zu()?;
                let art = if name == "max" {
                    Kennart::Max
                } else {
                    Kennart::Min
                };
                (Feldknoten::Kennwert { art, verlauf: a }, ta)
            }
            "integral" => {
                self.pos += 1;
                let (verlauf, t) = self.tiefer(Self::summe)?;
                let mut tiefe = t;
                let grenzen = if self.nimm(b',') {
                    let (a, ta) = self.tiefer(Self::summe)?;
                    if !self.nimm(b',') {
                        return Err(FormelFehler::GrenzeFehlt { stelle: self.pos });
                    }
                    let (b, tb) = self.tiefer(Self::summe)?;
                    tiefe = tiefe.max(ta).max(tb);
                    Some((a, b))
                } else {
                    None
                };
                self.klammer_zu()?;
                (Feldknoten::Integral { verlauf, grenzen }, tiefe)
            }
            "first" => {
                self.pos += 1;
                let (links, tl) = self.tiefer(Self::summe)?;
                let schwelle = self.schwelle()?;
                let (rechts, tr) = self.tiefer(Self::summe)?;
                self.klammer_zu()?;
                (
                    Feldknoten::Erste {
                        links,
                        schwelle,
                        rechts,
                    },
                    tl.max(tr),
                )
            }
            "jump" => {
                self.pos += 1;
                let feld = self.feldname()?;
                if !self.nimm(b',') {
                    return Err(FormelFehler::KommaFehlt { stelle: self.pos });
                }
                let (an, t) = self.tiefer(Self::summe)?;
                self.klammer_zu()?;
                (Feldknoten::Sprung { feld, an }, t)
            }
            _ if Abtastart::aus_name(name).is_some() && (self.finde)(name).is_none() => {
                return Err(FormelFehler::FunktionsformVeraltet {
                    stelle: vor.saturating_sub(name.len()),
                    name: name.to_owned(),
                });
            }
            _ => {
                // `w(L)`: eine Größe mit Klammer ist ihr Wert an einer Stelle. Ob sie ein
                // Verlauf ist, prüft der ModellBauer.
                if super::Funktion::aus_name(name).is_some() {
                    self.pos = vor;
                    return Ok(None);
                }
                let Some(id) = (self.finde)(name) else {
                    self.pos = vor;
                    return Ok(None);
                };
                return self.vielleicht_stelle(Ausdruck::Groesse(id), 1).map(Some);
            }
        };
        let (knoten, tiefe) = knoten;
        self.knoten(Ausdruck::Feld(Box::new(knoten)), tiefe + 1)
            .map(Some)
    }

    /// `top(S, x)`, `top(S, x, P)` und `min_x(S)`: Argumente einer Abtastfunktion; `self.pos`
    /// steht auf `(`. Die Skizze und der Punkt sind Namen oder Pfade, die Stelle eine Formel.
    pub(super) fn abtastung(
        &mut self,
        name: &str,
        objekt: Option<String>,
    ) -> Result<Knoten<E>, FormelFehler> {
        let art = Abtastart::aus_name(name).unwrap_or(Abtastart::Top);
        let start = self.pos;
        self.pos += 1;
        // Methodenform `S.top(x)`: Die Skizze steht schon da, das erste Komma fehlt.
        let mut methode = objekt.is_some() && self.naechstes() != Some(b')');
        let skizze = match objekt {
            Some(o) => o,
            None => self.pfad()?,
        };
        let mut stelle = None;
        let mut bezug = None;
        let mut tiefe = 1;
        if art == Abtastart::Ray {
            // `ray(S, P, phi)`: erst der Punkt, dann der Winkel.
            if std::mem::take(&mut methode) || self.nimm(b',') {
                bezug = Some(self.pfad()?);
                if self.nimm(b',') {
                    let (s, t) = self.tiefer(Self::summe)?;
                    tiefe = t;
                    stelle = Some(s);
                }
            }
            self.klammer_zu()?;
            if stelle.is_none() || bezug.is_none() {
                return Err(FormelFehler::AbtastargumenteFalsch {
                    stelle: start,
                    funktion: art.name().to_owned(),
                    mit_stelle: true,
                });
            }
        } else {
            if std::mem::take(&mut methode) || self.nimm(b',') {
                let (s, t) = self.tiefer(Self::summe)?;
                tiefe = t;
                stelle = Some(s);
                if self.nimm(b',') {
                    bezug = Some(self.pfad()?);
                }
            }
            self.klammer_zu()?;
        }
        if stelle.is_some() != art.hat_stelle() {
            return Err(FormelFehler::AbtastargumenteFalsch {
                stelle: start,
                funktion: art.name().to_owned(),
                mit_stelle: art.hat_stelle(),
            });
        }
        self.knoten(
            Ausdruck::Feld(Box::new(Feldknoten::Abtastung {
                art,
                skizze,
                stelle,
                bezug,
            })),
            tiefe + 1,
        )
    }

    /// Ein Name oder Pfad (`S`, `S.A`) als Text.
    fn pfad(&mut self) -> Result<String, FormelFehler> {
        self.leerraum();
        let start = self.pos;
        if !self.zeichen().is_some_and(super::ist_namensanfang) {
            return Err(FormelFehler::WertErwartet { stelle: start });
        }
        loop {
            while let Some(z) = self.zeichen().filter(|&z| super::ist_namenszeichen(z)) {
                self.pos += z.len_utf8();
            }
            let weiter = self.text.get(self.pos..).is_some_and(|rest| {
                let mut zeichen = rest.chars();
                zeichen.next() == Some('.') && zeichen.next().is_some_and(super::ist_namensanfang)
            });
            if !weiter {
                break;
            }
            self.pos += 1;
        }
        Ok(self.stueck(start).to_owned())
    }

    /// Hinter einem Verlauf: `(stelle)` macht daraus den Wert an der Stelle.
    fn vielleicht_stelle(
        &mut self,
        verlauf: Ausdruck<E>,
        tiefe: usize,
    ) -> Result<Knoten<E>, FormelFehler> {
        let vor = self.pos;
        if !self.nimm(b'(') {
            self.pos = vor;
            return self.knoten(verlauf, tiefe);
        }
        let (an, t) = self.tiefer(Self::summe)?;
        self.klammer_zu()?;
        self.knoten(
            Ausdruck::Feld(Box::new(Feldknoten::Stelle { verlauf, an })),
            1 + tiefe.max(t),
        )
    }

    /// `w`, `w, n`, `w, x` oder `w, x, n` in `der(...)`, mit schließender Klammer.
    fn ableitungsangabe(&mut self) -> Result<Ableitungsangabe<E>, FormelFehler> {
        let feld = self.feldname()?;
        let mut nach = None;
        let mut ordnung = Ordnung::EINS;
        if self.nimm(b',') {
            self.leerraum();
            if self.zeichen().is_some_and(super::ist_namensanfang) {
                nach = Some(self.feldname()?);
                if self.nimm(b',') {
                    ordnung = self.ordnungszahl()?;
                }
            } else {
                ordnung = self.ordnungszahl()?;
            }
        }
        self.klammer_zu()?;
        Ok((feld, ordnung, nach))
    }

    /// Die Ordnung einer Ableitung, eine ganze Zahl ab 1.
    fn ordnungszahl(&mut self) -> Result<Ordnung, FormelFehler> {
        self.leerraum();
        let start = self.pos;
        self.solange(|z| z.is_ascii_digit());
        let text = self.stueck(start);
        text.parse::<u8>()
            .ok()
            .and_then(Ordnung::neu)
            .ok_or_else(|| FormelFehler::OrdnungUngueltig {
                stelle: start,
                text: text.to_owned(),
            })
    }

    /// Ein einzelner Name, der eine Größe nennt (in `der` und `jump`).
    fn feldname(&mut self) -> Result<GroesseId<E>, FormelFehler> {
        self.leerraum();
        let start = self.pos;
        if !self.zeichen().is_some_and(super::ist_namensanfang) {
            return Err(FormelFehler::VerlaufErwartet { stelle: start });
        }
        loop {
            while let Some(z) = self.zeichen().filter(|&z| super::ist_namenszeichen(z)) {
                self.pos += z.len_utf8();
            }
            // Ein Pfad wie `teil.w`: weiter, wenn hinter dem Punkt ein Name beginnt.
            let weiter = self.text.get(self.pos..).is_some_and(|rest| {
                let mut zeichen = rest.chars();
                zeichen.next() == Some('.') && zeichen.next().is_some_and(super::ist_namensanfang)
            });
            if !weiter {
                break;
            }
            self.pos += 1;
        }
        let name = self.stueck(start).to_owned();
        (self.finde)(&name).ok_or(FormelFehler::UnbekannteGroesse {
            stelle: start,
            name,
        })
    }

    /// Das Vergleichszeichen in `first(...)`.
    fn schwelle(&mut self) -> Result<Schwelle, FormelFehler> {
        let schwelle = match self.naechstes() {
            Some(b'>') => Schwelle::Ueber,
            Some(b'<') => Schwelle::Unter,
            _ => return Err(FormelFehler::VergleichFehlt { stelle: self.pos }),
        };
        self.pos += 1;
        if self.byte() == Some(b'=') {
            self.pos += 1;
            return Ok(match schwelle {
                Schwelle::Unter => Schwelle::BisGleich,
                _ => Schwelle::AbGleich,
            });
        }
        Ok(schwelle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Kennung;

    const NAMEN: [&str; 6] = ["w", "x", "L", "a", "q", "V"];

    fn finde(name: &str) -> Option<GroesseId> {
        NAMEN
            .iter()
            .position(|n| *n == name)
            .and_then(GroesseId::aus_nummer)
    }

    fn name(g: GroesseId) -> Option<&'static str> {
        NAMEN.get(g.nummer()).copied()
    }

    fn zurueck(text: &str) -> String {
        let a: Ausdruck = super::super::lies(text, &finde).unwrap();
        a.schreibe(&|g| name(g)).to_string()
    }

    #[test]
    fn liest_und_schreibt_alle_feldteile() {
        for text in [
            "der(w)",
            "der(w, 2)",
            "w(L)",
            "der(w)(a)",
            "der(w, 3)(L/2)",
            "max(w)",
            "min(abs(w))",
            "max(w, a)",
            "argmax(w)",
            "argmin(der(w))",
            "integral(q)",
            "integral(q, a, L)",
            "integral(q, 0, x)",
            "first(w >= 0.95*a)",
            "first(w < a)",
            "jump(V, a)",
            "-q*(L - x)",
        ] {
            assert_eq!(zurueck(text), text);
        }
    }

    #[test]
    fn meldet_fehler_der_schreibweise() {
        let lies = |t: &str| super::super::lies::<Modellebene, _>(t, &finde);
        assert!(matches!(
            lies("der(w, 0)"),
            Err(FormelFehler::OrdnungUngueltig { .. })
        ));
        assert!(matches!(
            lies("der(2*w)"),
            Err(FormelFehler::VerlaufErwartet { .. })
        ));
        assert!(matches!(
            lies("first(w)"),
            Err(FormelFehler::VergleichFehlt { .. })
        ));
        assert!(matches!(
            lies("integral(q, a)"),
            Err(FormelFehler::GrenzeFehlt { .. })
        ));
        assert!(matches!(
            lies("unbekannt(a)"),
            Err(FormelFehler::UnbekannteFunktion { .. })
        ));
    }
}
