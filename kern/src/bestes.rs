//! Frageart "Bestes": lokale Optimierung vom Arbeitspunkt aus.
//!
//! Eine [`BestesFrage`] ist eine gewöhnliche Frage mit einem [`Ziel`] und freien Größen.
//! Innen löst der Kern das Netz wie immer und liefert die exakten Einflüsse der freien
//! Größen auf Ziel und Nachweise. Außen sucht [`Suche`] nur über die freien Größen, im Maß
//! ihrer Wertart (`ln x` für positive, `x / Breite` für Größen mit Vorzeichen).
//!
//! Verfahren: sequentielle quadratische Programme mit gedämpfter BFGS-Näherung der zweiten
//! Ableitung und einem Vertrauensbereich. Ein unzulässiger Arbeitspunkt baut zuerst die
//! größte Verletzung ab. Angenommen wird nur ein Schritt, der zulässig ist und das Ziel
//! echt verbessert; so kann die Suche nicht pendeln, auch nicht an Fallgrenzen. Ein
//! Probepunkt ohne Lösung verkürzt den Schritt.
//!
//! Jedes Ergebnis gilt lokal, vom Arbeitspunkt aus; der Kern behauptet nie ein globales
//! Optimum.

pub(crate) mod mehrstart;
mod qp;

pub use mehrstart::{
    Eindeutigkeit, GRENZE_ERGEBNISSE, GRENZE_STARTS, Mehrergebnis, Mehrstand, Mehrstart,
    PUNKTE_JE_GROESSE, Startart, Startausgang, Tal, Zielwert,
};

use crate::innen::Innen;
use std::collections::HashSet;
use std::error::Error;
use std::fmt;

use crate::antwort::{AntwortFehler, Bewertung, Einfluss, NachweisFehler, bewerte, nachweismass};
use crate::fall::Fallwahl;
use crate::id::GroesseId;
use crate::modell::{Bereich, Rand, Wertart, Wertemenge, Wissensform};
use crate::rechnen::{Belegung, Mass, Ort, RechenFehler};
use crate::struktur::GepruefteFrage;
use crate::zusatz::{Blockkennung, Blockname};

use qp::{Bedingung, QpLoesung};

/// Höchstzahl der Schritte einer Suche; danach endet sie mit [`Bestes::Schrittgrenze`].
pub const GRENZE_SCHRITTE: usize = 500;

/// Wofür ein Ergebnis gilt. Der Kern behauptet nie ein globales Optimum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Guete {
    /// Lokal, vom Arbeitspunkt aus.
    LokalVomArbeitspunkt,
}

/// Kleinster Vertrauensbereich im Maß der Wertart; darunter endet die Suche.
const KLEINSTER_BEREICH: f64 = 1e-10;
/// Vertrauensbereich zu Beginn.
const ERSTER_BEREICH: f64 = 0.5;
/// Größter Vertrauensbereich.
const GROESSTER_BEREICH: f64 = 4.0;
/// Ein Schritt bis zu dieser Länge (größte Komponente) gilt als Stillstand.
const KLEINSTER_SCHRITT: f64 = 1e-10;
/// Abstand nach innen, den die linearisierten Nachweise höchstens halten.
const RAND_INNEN: f64 = 1e-12;
/// Höchstzahl der Korrekturen zweiter Ordnung je Schritt.
const KORREKTUREN: usize = 3;
/// Abstand von einer Grenze im Maß des Lösers, bis zu dem sie als bindend gilt.
const NAEHE_GRENZE: f64 = 1e-8;
/// Gewicht des quadratischen Glieds beim Abbau einer Verletzung.
const GEWICHT_VERLETZUNG: f64 = 1e-3;

/// Ob das Ziel möglichst klein oder möglichst groß werden soll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zielrichtung {
    /// Kleinster Wert.
    Kleinstes,
    /// Größter Wert.
    Groesstes,
}

impl Zielrichtung {
    /// Vorzeichen der zu verkleinernden Funktion.
    fn vorzeichen(self) -> f64 {
        match self {
            Self::Kleinstes => 1.0,
            Self::Groesstes => -1.0,
        }
    }
}

/// Das Ziel einer Suche: eine gesuchte Größe der Frage und ihre Richtung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ziel {
    /// Die Größe, gesucht in der Frage.
    pub groesse: GroesseId,
    /// Kleinstes oder größtes.
    pub richtung: Zielrichtung,
}

/// Wie weit die Suche eine optimierte Größe verändern darf: eine Angabe der Frage, getrennt
/// vom Bereich im Modell (der sagt, wo das Modell gilt). Geprüft: beide Grenzen endlich,
/// untere kleiner als obere. Ob die Grenzen positiv sein müssen, hängt von der Größe ab und
/// wird beim Bau der [`BestesFrage`] geprüft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Suchbereich {
    untere: f64,
    obere: f64,
}

impl Suchbereich {
    /// Prüft und legt einen Suchbereich an.
    ///
    /// # Errors
    /// [`SuchbereichFehler::NichtEndlich`], wenn eine Grenze nicht endlich ist,
    /// [`SuchbereichFehler::Verkehrt`], wenn die untere nicht kleiner als die obere ist.
    pub fn neu(untere: f64, obere: f64) -> Result<Self, SuchbereichFehler> {
        if !untere.is_finite() || !obere.is_finite() {
            return Err(SuchbereichFehler::NichtEndlich);
        }
        if untere >= obere {
            return Err(SuchbereichFehler::Verkehrt { untere, obere });
        }
        Ok(Self { untere, obere })
    }

    /// Untere Grenze.
    #[must_use]
    pub fn untere(&self) -> f64 {
        self.untere
    }

    /// Obere Grenze.
    #[must_use]
    pub fn obere(&self) -> f64 {
        self.obere
    }
}

/// Warum ein Suchbereich ungültig ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SuchbereichFehler {
    /// Eine Grenze ist nicht endlich.
    NichtEndlich,
    /// Die untere Grenze ist nicht kleiner als die obere.
    Verkehrt {
        /// Untere Grenze.
        untere: f64,
        /// Obere Grenze.
        obere: f64,
    },
}

impl fmt::Display for SuchbereichFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NichtEndlich => schreibe!(
                f,
                "Grenze des Suchbereichs ist nicht endlich",
                "limit of the search range is not finite"
            ),
            Self::Verkehrt { untere, obere } => schreibe!(
                f,
                "untere Grenze des Suchbereichs {untere} ist nicht kleiner als die obere {obere}",
                "lower limit of the search range {untere} is not less than the upper one {obere}"
            ),
        }
    }
}

impl Error for SuchbereichFehler {}

/// Eine Größe, die die Suche verändern darf, mit ihrem Suchbereich aus der Frage, falls einer
/// angegeben ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Variiert {
    /// Die Größe, bekannt in der Frage.
    pub groesse: GroesseId,
    /// Suchbereich aus der Frage; ohne ihn gilt der Bereich im Modell.
    pub suchbereich: Option<Suchbereich>,
}

impl From<GroesseId> for Variiert {
    fn from(groesse: GroesseId) -> Self {
        Self {
            groesse,
            suchbereich: None,
        }
    }
}

/// Woher ein Rand der Suche stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Randherkunft {
    /// Aus dem Bereich der Größe im Modell.
    Modell,
    /// Aus dem Suchbereich der Frage (er ist dort enger als das Modell oder das Modell hat
    /// keinen Bereich).
    Frage,
}

/// Fehler beim Bau einer [`BestesFrage`] oder am Arbeitspunkt.
#[derive(Debug, Clone, PartialEq)]
pub enum BestesFehler {
    /// Die Frage nennt keine freie Größe.
    KeineFreieGroesse,
    /// Das Ziel ist keine gesuchte Größe der Frage.
    ZielNichtGesucht {
        /// Name der Größe.
        name: String,
    },
    /// Eine freie Größe ist keine bekannte Größe der Frage.
    FreieNichtBekannt {
        /// Name der Größe.
        name: String,
    },
    /// Eine freie Größe hat weder einen Bereich im Modell noch einen Suchbereich.
    FreieOhneBereich {
        /// Name der Größe.
        name: String,
    },
    /// Eine freie Größe hat im Modell einen nach einer Seite offenen Bereich (`0..`) und
    /// keinen Suchbereich: Die Suche weiß nicht, wie weit sie gehen darf.
    FreieBereichOffen {
        /// Name der Größe.
        name: String,
        /// Der Bereich im Modell.
        modell: Bereich,
    },
    /// Eine freie Größe ist mit verschiedenen Suchbereichen genannt.
    SuchbereichDoppelt {
        /// Name der Größe.
        name: String,
    },
    /// Der Suchbereich einer positiven Größe reicht bis null oder darunter.
    SuchbereichNichtPositiv {
        /// Name der Größe.
        name: String,
        /// Der Suchbereich.
        suchbereich: Suchbereich,
    },
    /// Suchbereich und Bereich im Modell haben keinen gemeinsamen Teil.
    SuchbereichAusserhalbModell {
        /// Name der Größe.
        name: String,
        /// Der Suchbereich der Frage.
        suchbereich: Suchbereich,
        /// Der Bereich im Modell.
        modell: Bereich,
    },
    /// Eine freie Größe ist diskret: Sie hat eine Wertemenge oder ist eine Spalte einer
    /// Variantentabelle. Die stetige Suche nimmt sie nicht; diskrete Achsen zählt die
    /// Variantensuche auf ([`crate::Variantensuche`], `optimize n_R = 1..4` oder
    /// `optimize Werkstoff` in der Frage).
    FreieIstAchse {
        /// Name der Größe.
        name: String,
        /// Die Variantentabelle, wenn die Größe eine ihrer Spalten ist.
        tabelle: Option<String>,
    },
    /// Das Ziel hängt von keiner freien Größe ab.
    ZielOhneFreie {
        /// Name des Ziels.
        name: String,
    },
    /// Auf dem Weg zum Ziel oder zu einem Nachweis liegen Blöcke unterhalb der Wissensform
    /// Stärke.
    UnterStaerke {
        /// Die Blöcke.
        bloecke: Vec<Blockname>,
    },
    /// Der Arbeitspunkt ist nicht lösbar.
    Arbeitspunkt(RechenFehler),
    /// Ein Nachweis ist am Arbeitspunkt nicht auswertbar.
    NachweisAmArbeitspunkt(NachweisFehler),
    /// Die Liste der Auslegungsfälle ist leer.
    KeinAuslegungsfall,
    /// Ein Auslegungsfall belegt eine freie Größe.
    AuslegungsfallBelegtFreie {
        /// Name des Auslegungsfalls.
        auslegungsfall: String,
        /// Name der Größe.
        name: String,
    },
    /// Ein Auslegungsfall belegt eine Größe, die in der Frage nicht bekannt ist.
    AuslegungsfallBelegtUnbekannte {
        /// Name des Auslegungsfalls.
        auslegungsfall: String,
        /// Name der Größe.
        name: String,
    },
    /// Kein Start einer Suche von mehreren Starts aus war lösbar.
    KeinStartLoesbar {
        /// Zahl der Starts.
        starts: usize,
        /// Fehler des ersten Starts.
        erster: Box<BestesFehler>,
    },
    /// Der Arbeitspunkt ist in einem Auslegungsfall nicht lösbar.
    AuslegungsfallNichtLoesbar {
        /// Name des Auslegungsfalls.
        auslegungsfall: String,
        /// Der Fehler beim Lösen.
        fehler: RechenFehler,
    },
    /// Eine innere Annahme ist verletzt (Fehler im Kern, nicht im Modell).
    Intern(crate::innen::Innen),
}

impl BestesFehler {
    /// Ein innerer Fehler an der Stelle des Aufrufs.
    #[must_use]
    #[track_caller]
    pub fn intern() -> Self {
        Self::Intern(Innen::hier())
    }
}

impl fmt::Display for BestesFehler {
    #[expect(
        clippy::too_many_lines,
        reason = "eine Meldung je Fall, in zwei Sprachen"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeineFreieGroesse => {
                schreibe!(f, "keine freie Größe angegeben", "no free quantity given")
            }
            Self::ZielNichtGesucht { name } => {
                schreibe!(
                    f,
                    "Ziel {name} ist keine gesuchte Größe der Frage",
                    "goal {name} is not a sought quantity of the question"
                )
            }
            Self::FreieNichtBekannt { name } => {
                schreibe!(
                    f,
                    "freie Größe {name} ist keine bekannte Größe der Frage",
                    "free quantity {name} is not a known quantity of the question"
                )
            }
            Self::FreieOhneBereich { name } => schreibe!(
                f,
                "freie Größe {name} hat weder einen Bereich im Modell noch einen Suchbereich",
                "free quantity {name} has neither a range in the model nor a search range"
            ),
            Self::FreieBereichOffen { name, modell } => schreibe!(
                f,
                "freie Größe {name} hat im Modell den offenen Bereich {}; die Suche braucht \
                 einen Suchbereich mit beiden Grenzen",
                "free quantity {name} has the open range {} in the model; the search needs \
                 a search range with both limits",
                modell.text(|w| w.to_string())
            ),
            Self::SuchbereichDoppelt { name } => schreibe!(
                f,
                "freie Größe {name} ist mit verschiedenen Suchbereichen genannt",
                "free quantity {name} is named with different search ranges"
            ),
            Self::SuchbereichNichtPositiv { name, suchbereich } => schreibe!(
                f,
                "Suchbereich {} .. {} von {name} reicht bis null oder darunter; {name} ist \
                 positiv",
                "search range {} .. {} of {name} reaches zero or below; {name} is \
                 positive",
                suchbereich.untere(),
                suchbereich.obere()
            ),
            Self::SuchbereichAusserhalbModell {
                name,
                suchbereich,
                modell,
            } => schreibe!(
                f,
                "Suchbereich {} .. {} von {name} liegt außerhalb des Bereichs im Modell {}",
                "search range {} .. {} of {name} is outside the range in the model {}",
                suchbereich.untere(),
                suchbereich.obere(),
                modell.text(|w| w.to_string())
            ),
            Self::FreieIstAchse {
                name,
                tabelle: Some(tabelle),
            } => schreibe!(
                f,
                "{name} kommt aus der Variantentabelle {tabelle}: `optimize {tabelle}` zählt \
                 ihre Zeilen auf",
                "{name} comes from the variant table {tabelle}: `optimize {tabelle}` \
                 enumerates its rows"
            ),
            Self::FreieIstAchse {
                name,
                tabelle: None,
            } => schreibe!(
                f,
                "{name} ist diskret: Die Suche zählt ihre Werte als Achse auf \
                 (`optimize {name} = von..bis`), nicht stetig",
                "{name} is discrete: the search enumerates its values as an axis \
                 (`optimize {name} = from..to`), not continuously"
            ),
            Self::ZielOhneFreie { name } => {
                schreibe!(
                    f,
                    "Ziel {name} hängt von keiner freien Größe ab",
                    "goal {name} depends on no free quantity"
                )
            }
            Self::UnterStaerke { bloecke } => {
                schreibe!(
                    f,
                    "auf dem Weg zum Ziel oder zu einem Nachweis liegen Blöcke unterhalb der \
                     Wissensform Stärke:",
                    "on the way to the goal or to a check there are blocks below the \
                     knowledge form scaling:"
                )?;
                for b in bloecke {
                    write!(f, " {b}")?;
                }
                Ok(())
            }
            Self::Arbeitspunkt(e) => schreibe!(
                f,
                "Arbeitspunkt nicht lösbar: {e}",
                "working point not solvable: {e}"
            ),
            Self::NachweisAmArbeitspunkt(e) => {
                schreibe!(f, "am Arbeitspunkt: {e}", "at the working point: {e}")
            }
            Self::KeinAuslegungsfall => schreibe!(
                f,
                "keine Auslegungsfälle angegeben",
                "no design cases given"
            ),
            Self::AuslegungsfallBelegtFreie {
                auslegungsfall,
                name,
            } => {
                schreibe!(
                    f,
                    "Auslegungsfall {auslegungsfall} belegt die freie Größe {name}",
                    "design case {auslegungsfall} sets the free quantity {name}"
                )
            }
            Self::AuslegungsfallBelegtUnbekannte {
                auslegungsfall,
                name,
            } => schreibe!(
                f,
                "Auslegungsfall {auslegungsfall} belegt {name}, das in der Frage nicht bekannt ist",
                "design case {auslegungsfall} sets {name}, which is not known in the question"
            ),
            Self::AuslegungsfallNichtLoesbar {
                auslegungsfall,
                fehler,
            } => {
                schreibe!(
                    f,
                    "Arbeitspunkt im Auslegungsfall {auslegungsfall} nicht lösbar: {fehler}",
                    "working point in design case {auslegungsfall} not solvable: {fehler}"
                )
            }
            Self::KeinStartLoesbar { starts, erster } => schreibe!(
                f,
                "keiner der {starts} Starts ist lösbar; der erste: {erster}",
                "none of the {starts} starts is solvable; the first: {erster}"
            ),
            Self::Intern(stelle) => schreibe!(
                f,
                "innerer Fehler bei der Suche: eine Annahme im Programm hielt nicht (an {stelle}). Das liegt an wirknetz, nicht am Modell; bitte mit dem Modell melden",
                "internal error during the search: an assumption in the program did not hold (at {stelle}). This is a bug in wirknetz, not in the model; please report it with the model"
            ),
        }
    }
}

impl Error for BestesFehler {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Arbeitspunkt(e) => Some(e),
            Self::NachweisAmArbeitspunkt(e) => Some(e),
            Self::AuslegungsfallNichtLoesbar { fehler, .. } => Some(fehler),
            Self::KeinStartLoesbar { erster, .. } => Some(erster.as_ref()),
            Self::KeineFreieGroesse
            | Self::ZielNichtGesucht { .. }
            | Self::FreieNichtBekannt { .. }
            | Self::FreieOhneBereich { .. }
            | Self::FreieBereichOffen { .. }
            | Self::SuchbereichDoppelt { .. }
            | Self::SuchbereichNichtPositiv { .. }
            | Self::SuchbereichAusserhalbModell { .. }
            | Self::FreieIstAchse { .. }
            | Self::ZielOhneFreie { .. }
            | Self::UnterStaerke { .. }
            | Self::KeinAuslegungsfall
            | Self::AuslegungsfallBelegtFreie { .. }
            | Self::AuslegungsfallBelegtUnbekannte { .. }
            | Self::Intern(_) => None,
        }
    }
}

/// Ein Auslegungsfall: bekannte, nicht freie Größen mit Werten, die vom Arbeitspunkt abweichen.
#[derive(Debug, Clone, PartialEq)]
pub struct Auslegungsfall {
    /// Name, etwa `Volllast`.
    pub name: String,
    /// Abweichende Werte.
    pub werte: Vec<(GroesseId, f64)>,
}

impl Auslegungsfall {
    /// Auslegungsfall mit Namen und abweichenden Werten.
    #[must_use]
    pub fn neu(name: impl Into<String>, werte: Vec<(GroesseId, f64)>) -> Self {
        Self {
            name: name.into(),
            werte,
        }
    }
}

/// Eine Frage nach dem Besten: gewöhnliche Frage, Ziel, freie Größen, Arbeitspunkt und
/// Auslegungsfälle. Ohne angegebene Auslegungsfälle gilt einer ohne Abweichung, `Arbeitspunkt`.
#[derive(Debug, Clone)]
pub struct BestesFrage<'f, 'm> {
    frage: &'f GepruefteFrage<'m>,
    ziel: Ziel,
    frei: Vec<GroesseId>,
    /// Suchbereich aus der Frage je freier Größe, in derselben Reihenfolge.
    suchbereiche: Vec<Option<Suchbereich>>,
    arbeitspunkt: Belegung,
    auslegungsfaelle: Vec<Auslegungsfall>,
    /// `true`, wenn die Auslegungsfälle angegeben wurden; dann nennen Fehler den Auslegungsfall.
    mit_auslegungsfaellen: bool,
}

impl<'f, 'm> BestesFrage<'f, 'm> {
    /// Prüft und baut die Frage. Die freien Größen sind [`GroesseId`]s (Suche im Bereich
    /// des Modells) oder [`Variiert`] mit einem Suchbereich der Frage. Doppelt genannte freie
    /// Größen zählen einmal.
    ///
    /// # Errors
    /// Je Verstoß eine Variante von [`BestesFehler`]; der Arbeitspunkt wird erst von
    /// [`Suche::neu`] gelöst.
    pub fn neu<V: Copy + Into<Variiert>>(
        frage: &'f GepruefteFrage<'m>,
        ziel: Ziel,
        frei: &[V],
        arbeitspunkt: Belegung,
    ) -> Result<Self, BestesFehler> {
        let name = |g: GroesseId| frage.name_oder_kennung(g);
        let mut eindeutig: Vec<GroesseId> = Vec::with_capacity(frei.len());
        let mut suchbereiche: Vec<Option<Suchbereich>> = Vec::with_capacity(frei.len());
        for &v in frei {
            let v: Variiert = v.into();
            match eindeutig.iter().position(|&g| g == v.groesse) {
                None => {
                    eindeutig.push(v.groesse);
                    suchbereiche.push(v.suchbereich);
                }
                Some(i) => {
                    if suchbereiche.get(i).copied().flatten() != v.suchbereich {
                        return Err(BestesFehler::SuchbereichDoppelt {
                            name: name(v.groesse),
                        });
                    }
                }
            }
        }
        if eindeutig.is_empty() {
            return Err(BestesFehler::KeineFreieGroesse);
        }
        if !frage.gesucht().contains(&ziel.groesse) {
            return Err(BestesFehler::ZielNichtGesucht {
                name: name(ziel.groesse),
            });
        }
        for (&g, &suchbereich) in eindeutig.iter().zip(&suchbereiche) {
            if !frage.bekannt().contains(&g) {
                return Err(BestesFehler::FreieNichtBekannt { name: name(g) });
            }
            let groesse = frage.groesse(g).ok_or(BestesFehler::intern())?;
            suchgrenzen(groesse.bereich(), suchbereich, || name(g))?;
            stetig(frage, g, groesse.wertemenge(), || name(g))?;
        }
        // Struktur: Blöcke auf dem Weg zum Ziel und zu den unbekannten Größen der Nachweise.
        let weg_ziel = frage
            .bloecke_auf_dem_weg(ziel.groesse)
            .ok_or(BestesFehler::intern())?;
        let wirkt = weg_ziel
            .iter()
            .flat_map(|&b| frage.wegports(b))
            .any(|g| eindeutig.contains(&g));
        if !wirkt {
            return Err(BestesFehler::ZielOhneFreie {
                name: name(ziel.groesse),
            });
        }
        let unbekannt: HashSet<GroesseId> = frage.unbekannte().collect();
        let mut bloecke: Vec<Blockkennung> = weg_ziel;
        for &nachweis in frage.nachweise() {
            bloecke.push(nachweis);
            for port in frage.ports(nachweis) {
                if unbekannt.contains(&port) {
                    bloecke.extend(
                        frage
                            .bloecke_auf_dem_weg(port)
                            .ok_or(BestesFehler::intern())?,
                    );
                }
            }
        }
        let mut schwach: Vec<Blockkennung> = Vec::new();
        for b in bloecke {
            let form = frage.wissensform(b).ok_or(BestesFehler::intern())?;
            if form < Wissensform::Staerke && !schwach.contains(&b) {
                schwach.push(b);
            }
        }
        if !schwach.is_empty() {
            return Err(BestesFehler::UnterStaerke {
                bloecke: schwach.into_iter().map(|b| frage.blockname(b)).collect(),
            });
        }
        Ok(Self {
            frage,
            ziel,
            frei: eindeutig,
            suchbereiche,
            arbeitspunkt,
            auslegungsfaelle: vec![Auslegungsfall::neu("Arbeitspunkt", Vec::new())],
            mit_auslegungsfaellen: false,
        })
    }

    /// Die gewöhnliche Frage.
    #[must_use]
    pub fn frage(&self) -> &'f GepruefteFrage<'m> {
        self.frage
    }

    /// Das Ziel.
    #[must_use]
    pub fn ziel(&self) -> Ziel {
        self.ziel
    }

    /// Die freien Größen, ohne Doppelte, in der Reihenfolge der Angabe.
    #[must_use]
    pub fn frei(&self) -> &[GroesseId] {
        &self.frei
    }

    /// Suchbereich der Frage für eine freie Größe; `None`, wenn keiner angegeben ist oder
    /// die Größe nicht frei ist.
    #[must_use]
    pub fn suchbereich(&self, groesse: GroesseId) -> Option<Suchbereich> {
        let i = self.frei.iter().position(|&g| g == groesse)?;
        self.suchbereiche.get(i).copied().flatten()
    }

    /// Ein Rand der Suche für eine freie Größe: der Bereich im Modell, eingeengt durch den
    /// Suchbereich, mit seiner Herkunft. `None`, wenn die Größe nicht frei ist.
    #[must_use]
    pub fn grenze(&self, groesse: GroesseId, rand: Rand) -> Option<(f64, Randherkunft)> {
        let i = self.frei.iter().position(|&g| g == groesse)?;
        let bereich = self.frage.groesse(groesse)?.bereich();
        let suchbereich = self.suchbereiche.get(i).copied().flatten();
        let (unten, oben) = suchgrenzen(bereich, suchbereich, String::new).ok()?;
        Some(match rand {
            Rand::Unten => unten,
            Rand::Oben => oben,
        })
    }

    /// Der Arbeitspunkt.
    #[must_use]
    pub fn arbeitspunkt(&self) -> &Belegung {
        &self.arbeitspunkt
    }

    /// Dieselbe Frage mit anderen Startwerten der freien Größen im Arbeitspunkt (für den
    /// Warmstart von einer Nachbarlösung).
    #[must_use]
    pub(crate) fn mit_start(mut self, werte: &[(GroesseId, f64)]) -> Self {
        for &(g, x) in werte {
            if self.frei.contains(&g) {
                self.arbeitspunkt.setze(g, x);
            }
        }
        self
    }

    /// Dieselbe Frage mit diesen Auslegungsfällen; ersetzt frühere. Jeder Nachweis muss in jedem
    /// Auslegungsfall gelten, das Ziel zählt im ersten.
    ///
    /// # Errors
    /// [`BestesFehler::KeinAuslegungsfall`] für eine leere Liste,
    /// [`BestesFehler::AuslegungsfallBelegtFreie`], wenn ein Auslegungsfall eine freie Größe belegt,
    /// [`BestesFehler::AuslegungsfallBelegtUnbekannte`] für eine Größe, die in der Frage nicht
    /// bekannt ist.
    pub fn mit_auslegungsfaellen(
        mut self,
        auslegungsfaelle: Vec<Auslegungsfall>,
    ) -> Result<Self, BestesFehler> {
        if auslegungsfaelle.is_empty() {
            return Err(BestesFehler::KeinAuslegungsfall);
        }
        for auslegungsfall in &auslegungsfaelle {
            for &(g, _) in &auslegungsfall.werte {
                let name = || self.frage.name_oder_kennung(g);
                if self.frei.contains(&g) {
                    return Err(BestesFehler::AuslegungsfallBelegtFreie {
                        auslegungsfall: auslegungsfall.name.clone(),
                        name: name(),
                    });
                }
                if !self.frage.bekannt().contains(&g) {
                    return Err(BestesFehler::AuslegungsfallBelegtUnbekannte {
                        auslegungsfall: auslegungsfall.name.clone(),
                        name: name(),
                    });
                }
            }
        }
        self.auslegungsfaelle = auslegungsfaelle;
        self.mit_auslegungsfaellen = true;
        Ok(self)
    }

    /// Die Auslegungsfälle, mindestens einer.
    #[must_use]
    pub fn auslegungsfaelle(&self) -> &[Auslegungsfall] {
        &self.auslegungsfaelle
    }

    /// Startbelegung je Auslegungsfall: der Arbeitspunkt mit den Werten des Auslegungsfalls.
    fn startbelegungen(&self) -> Vec<Belegung> {
        self.auslegungsfaelle
            .iter()
            .map(|l| {
                let mut b = self.arbeitspunkt.clone();
                for &(g, x) in &l.werte {
                    b.setze(g, x);
                }
                b
            })
            .collect()
    }
}

/// Grenzen der Suche einer freien Größe als Wert, je mit Herkunft: der Bereich im Modell,
/// eingeengt durch den Suchbereich der Frage. Ein Rand stammt aus der Frage, wenn er echt
/// Prüft, dass eine freie Größe stetig ist: keine Spalte einer Variantentabelle und ohne
/// Wertemenge. Diskrete Achsen zählt die Variantensuche auf.
fn stetig(
    frage: &GepruefteFrage<'_>,
    g: GroesseId,
    wertemenge: &Wertemenge,
    name: impl Fn() -> String,
) -> Result<(), BestesFehler> {
    let modell = frage.modell();
    if let Some(k) = modell
        .kataloge()
        .iter()
        .find(|k| k.spalten().iter().any(|&(s, _)| s == g))
        // Eine Zelle, die die Größe in der fest gewählten Zeile frei lässt, macht sie dort zur
        // gewöhnlichen Größe.
        .filter(|k| {
            !frage
                .feste_wahlen()
                .iter()
                .any(|&(a, z)| a == k.auswahl() && modell.zelle_frei(g, z).is_some())
        })
    {
        return Err(BestesFehler::FreieIstAchse {
            name: name(),
            tabelle: modell.auswahl(k.auswahl()).map(|t| t.name().to_owned()),
        });
    }
    match wertemenge {
        Wertemenge::Stetig => Ok(()),
        Wertemenge::Ganz | Wertemenge::Liste(_) => Err(BestesFehler::FreieIstAchse {
            name: name(),
            tabelle: None,
        }),
    }
}

/// enger ist als der des Modells oder das Modell keinen Bereich hat.
type Grenzen = ((f64, Randherkunft), (f64, Randherkunft));

fn suchgrenzen(
    modell: Option<Bereich>,
    suchbereich: Option<Suchbereich>,
    name: impl Fn() -> String,
) -> Result<Grenzen, BestesFehler> {
    match (modell, suchbereich) {
        (None, None) => Err(BestesFehler::FreieOhneBereich { name: name() }),
        (Some(m), None) => match m.geschlossen() {
            Some((unten, oben)) => {
                Ok(((unten, Randherkunft::Modell), (oben, Randherkunft::Modell)))
            }
            None => Err(BestesFehler::FreieBereichOffen {
                name: name(),
                modell: m,
            }),
        },
        (modell, Some(s)) => {
            // Ohne Bereich im Modell hat eine Größe ein Vorzeichen.
            let wertart = modell.map_or(Wertart::MitVorzeichen, |m| m.wertart());
            match wertart {
                Wertart::Positiv if s.untere() <= 0.0 => {
                    return Err(BestesFehler::SuchbereichNichtPositiv {
                        name: name(),
                        suchbereich: s,
                    });
                }
                Wertart::Positiv | Wertart::MitVorzeichen => {}
            }
            let Some(m) = modell else {
                return Ok((
                    (s.untere(), Randherkunft::Frage),
                    (s.obere(), Randherkunft::Frage),
                ));
            };
            // Eine offene Seite im Modell begrenzt nicht; dort gilt der Suchbereich.
            let unten = match m.untere() {
                Some(mu) if s.untere() <= mu => (mu, Randherkunft::Modell),
                _ => (s.untere(), Randherkunft::Frage),
            };
            let oben = match m.obere() {
                Some(mo) if s.obere() >= mo => (mo, Randherkunft::Modell),
                _ => (s.obere(), Randherkunft::Frage),
            };
            if unten.0 >= oben.0 {
                return Err(BestesFehler::SuchbereichAusserhalbModell {
                    name: name(),
                    suchbereich: s,
                    modell: m,
                });
            }
            Ok((unten, oben))
        }
    }
}

/// Ein Stand der Suche: ein Ort, an dem alle Auslegungsfälle gelöst sind.
#[derive(Debug, Clone, PartialEq)]
pub struct Suchort {
    belegung: Belegung,
    weitere: Vec<Belegung>,
    frei: Vec<(GroesseId, f64)>,
    ziel: f64,
    groesste_verletzung: f64,
    zulaessig: bool,
}

impl Suchort {
    /// Die gelöste Belegung: freie Größen, übrige bekannte und alle Unbekannten. Ein
    /// gültiger Ort für die gewöhnliche Frage.
    #[must_use]
    pub fn belegung(&self) -> &Belegung {
        &self.belegung
    }

    /// Die gelösten Belegungen der Auslegungsfälle nach dem ersten, in ihrer Reihenfolge.
    #[must_use]
    pub fn weitere_auslegungsfaelle(&self) -> &[Belegung] {
        &self.weitere
    }

    /// Werte der freien Größen.
    #[must_use]
    pub fn frei(&self) -> &[(GroesseId, f64)] {
        &self.frei
    }

    /// Wert des Ziels.
    #[must_use]
    pub fn ziel(&self) -> f64 {
        self.ziel
    }

    /// Größte Verletzung eines Nachweises, im Maß des Nachweises (`ln(links/rechts)` oder
    /// `links - rechts` bezogen auf die Größenordnung der Seiten am Arbeitspunkt); nicht
    /// positiv, wenn alle erfüllt sind.
    #[must_use]
    pub fn groesste_verletzung(&self) -> f64 {
        self.groesste_verletzung
    }

    /// `true`, wenn alle Nachweise erfüllt sind.
    #[must_use]
    pub fn zulaessig(&self) -> bool {
        self.zulaessig
    }
}

/// Etwas, das das Ergebnis festhält.
#[derive(Debug, Clone, PartialEq)]
pub enum Bindend {
    /// Ein Nachweis an seiner Grenze. Preis: Einfluss seiner rechten Seite auf das Ziel,
    /// wenn das Ergebnis neu gesucht würde ("1 % mehr Grenze gibt p % weniger Ziel").
    Nachweis {
        /// Der Nachweis.
        block: Blockkennung,
        /// Nummer des Auslegungsfalls, ab 0.
        auslegungsfall: usize,
        /// Einfluss der Grenze auf das Ziel.
        preis: Einfluss,
    },
    /// Eine freie Größe an einem Rand ihres Bereichs. Preis: Einfluss des Rands auf das Ziel.
    Rand {
        /// Die freie Größe.
        groesse: GroesseId,
        /// Welcher Rand.
        rand: Rand,
        /// Ob der Rand aus dem Modell oder aus dem Suchbereich der Frage stammt.
        herkunft: Randherkunft,
        /// Einfluss des Rands auf das Ziel.
        preis: Einfluss,
    },
    /// Eine Grenze der Lösbarkeit: Jenseits hat das Netz keine Lösung, etwa weil eine
    /// Unbekannte ihren Bereich verlässt. Ohne Preis.
    Loesbarkeit {
        /// Nummer des Auslegungsfalls, ab 0.
        auslegungsfall: usize,
        /// Der Grund.
        grenze: Loesbarkeitsgrenze,
    },
    /// Eine Fallgrenze: Jenseits gilt in einem Fallblock ein anderer Fall, und das Ziel
    /// wird dort nicht besser.
    Fallgrenze {
        /// Der Fallblock.
        block: Blockkennung,
        /// Nummer des Auslegungsfalls, ab 0.
        auslegungsfall: usize,
        /// Fall am Ergebnis, ab 0.
        fall: usize,
        /// Fall jenseits der Grenze, ab 0.
        nachbar: usize,
    },
}

/// Woran die Lösbarkeit jenseits des Ergebnisses scheitert.
#[derive(Debug, Clone, PartialEq)]
pub enum Loesbarkeitsgrenze {
    /// Eine Unbekannte verlässt dort ihren Bereich.
    Bereich {
        /// Die Unbekannte.
        groesse: GroesseId,
        /// Welche Seite ihres Bereichs.
        rand: Rand,
    },
    /// Ein anderer Grund; der Fehler nennt die Blöcke oder den Teil.
    Fehler(RechenFehler),
}

impl Loesbarkeitsgrenze {
    fn aus(frage: &GepruefteFrage<'_>, fehler: &RechenFehler) -> Self {
        match bereich_aus(frage, fehler) {
            Some((groesse, rand)) => Self::Bereich { groesse, rand },
            None => Self::Fehler(fehler.clone()),
        }
    }
}

/// Unbekannte und Bereichsseite, wenn ein Bereich der Grund des Fehlers ist.
fn bereich_aus(frage: &GepruefteFrage<'_>, fehler: &RechenFehler) -> Option<(GroesseId, Rand)> {
    match fehler {
        RechenFehler::AusserhalbBereich {
            name,
            wert,
            bereich,
        } => {
            let rand = if bereich.untere().is_some_and(|u| *wert < u) {
                Rand::Unten
            } else {
                Rand::Oben
            };
            Some((frage.groesse_id(name)?, rand))
        }
        RechenFehler::KeineKonvergenz { am_rand, .. } => {
            let (name, rand) = am_rand.first()?;
            Some((frage.groesse_id(name)?, *rand))
        }
        RechenFehler::KeineLoesung { erster, .. } => bereich_aus(frage, erster),
        RechenFehler::FehlenderWert { .. }
        | RechenFehler::NichtEndlich { .. }
        | RechenFehler::NichtPositiv { .. }
        | RechenFehler::KeineGleichung { .. }
        | RechenFehler::NichtAuswertbar { .. }
        | RechenFehler::Singulaer { .. }
        | RechenFehler::Fallsprung { .. }
        | RechenFehler::KeinFall { .. }
        | RechenFehler::AusserhalbKennlinie { .. }
        | RechenFehler::AbtastungAusserhalb(_)
        | RechenFehler::AbtastungVertauscht { .. }
        | RechenFehler::AbtastungWeg { .. }
        | RechenFehler::AbtastungVermutet(_)
        | RechenFehler::AbtastungStrahl { .. }
        | RechenFehler::AbleitungSprung(_)
        | RechenFehler::OhneBezug { .. }
        | RechenFehler::NichtInMenge { .. }
        | RechenFehler::WahlFehlt { .. }
        | RechenFehler::ZeileUnbestimmt { .. }
        | RechenFehler::Verlauf(_)
        | RechenFehler::Umgeklappt { .. }
        | RechenFehler::Intern(_) => None,
    }
}

/// Ein am Ergebnis verletzter Nachweis.
#[derive(Debug, Clone, PartialEq)]
pub struct Verletzt {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Nummer des Auslegungsfalls, ab 0.
    pub auslegungsfall: usize,
    /// Seine Bewertung am Ort.
    pub bewertung: Bewertung,
}

/// Ein Ergebnis mit Ort.
#[derive(Debug, Clone, PartialEq)]
pub struct Gefunden {
    /// Der Ort.
    pub ort: Suchort,
    /// Wert des Ziels am Arbeitspunkt.
    pub ziel_vorher: f64,
    /// Zahl der Schritte.
    pub schritte: usize,
    /// Zahl der Lösungen des Netzes.
    pub loesungen: u64,
    /// Was das Ergebnis festhält, je mit Preis.
    pub bindend: Vec<Bindend>,
}

/// Ergebnis, wenn kein Ort alle Nachweise erfüllt.
#[derive(Debug, Clone, PartialEq)]
pub struct NichtErfuellbar {
    /// Der Ort mit der kleinsten größten Verletzung.
    pub ort: Suchort,
    /// Die dort verletzten Nachweise.
    pub verletzt: Vec<Verletzt>,
    /// Zahl der Schritte.
    pub schritte: usize,
    /// Zahl der Lösungen des Netzes.
    pub loesungen: u64,
}

/// Ergebnis einer Suche. Jedes gilt lokal, vom Arbeitspunkt aus ([`Guete`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Bestes {
    /// Ein lokal bester zulässiger Ort.
    Gefunden(Gefunden),
    /// Kein Ort in der Nähe erfüllt alle Nachweise.
    NichtErfuellbar(NichtErfuellbar),
    /// Nach [`GRENZE_SCHRITTE`] Schritten nicht konvergiert: der beste Stand bisher, ohne
    /// bindende Dinge. Er ist zulässig, wenn ein zulässiger Ort erreicht wurde.
    Schrittgrenze(Gefunden),
}

impl Bestes {
    /// Wofür das Ergebnis gilt: immer lokal, vom Arbeitspunkt aus.
    #[must_use]
    pub fn guete(&self) -> Guete {
        Guete::LokalVomArbeitspunkt
    }

    /// Der Ort des Ergebnisses.
    #[must_use]
    pub fn ort(&self) -> &Suchort {
        match self {
            Self::Gefunden(g) | Self::Schrittgrenze(g) => &g.ort,
            Self::NichtErfuellbar(n) => &n.ort,
        }
    }
}

/// Zwischenstand oder Ende einer Suche.
#[derive(Debug, Clone, PartialEq)]
pub enum Suchstand {
    /// Die Suche läuft.
    Laeuft {
        /// Zahl der Schritte bisher.
        schritt: usize,
        /// Der beste Stand bisher: zulässig, sobald einer erreicht ist, sonst der mit der
        /// kleinsten größten Verletzung.
        bester: Suchort,
    },
    /// Die Suche ist zu Ende.
    Fertig(Bestes),
}

/// Ein Nachweis in einem Auslegungsfall, linearisiert am Ort.
#[derive(Debug, Clone)]
struct Nebenbedingung {
    auslegungsfall: usize,
    block: Blockkennung,
    /// Überschuss, positiv heißt verletzt.
    c: f64,
    /// Ableitung nach `u` jeder freien Größe.
    a: Vec<f64>,
    erfuellt: bool,
}

/// Alles, was die Suche an einem Ort braucht.
#[derive(Debug, Clone)]
struct Auswertung {
    u: Vec<f64>,
    belegungen: Vec<Belegung>,
    faelle: Vec<Vec<Fallwahl>>,
    ziel: f64,
    f: f64,
    grad_f: Vec<f64>,
    neben: Vec<Nebenbedingung>,
    /// Bezugsgröße der Abstandsnachweise, je Auslegungsfall und Nachweis.
    skalen: Vec<Vec<f64>>,
}

impl Auswertung {
    fn verletzung(&self) -> f64 {
        self.neben
            .iter()
            .map(|n| n.c)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    fn zulaessig(&self) -> bool {
        self.neben.iter().all(|n| n.erfuellt)
    }

    fn suchort(&self, frei: &[GroesseId], masse: &[Frei]) -> Suchort {
        Suchort {
            belegung: self
                .belegungen
                .first()
                .cloned()
                .unwrap_or_else(Belegung::neu),
            weitere: self.belegungen.iter().skip(1).cloned().collect(),
            frei: frei
                .iter()
                .zip(masse)
                .zip(&self.u)
                .map(|((&g, m), &u)| (g, m.x(u)))
                .collect(),
            ziel: self.ziel,
            groesste_verletzung: self.verletzung(),
            zulaessig: self.zulaessig(),
        }
    }
}

/// Maß und Bereich einer freien Größe.
#[derive(Debug, Clone, Copy)]
struct Frei {
    mass: Mass,
    /// Unterer und oberer Rand im Maß des Lösers.
    u: (f64, f64),
    /// Unterer und oberer Rand als Wert.
    x: (f64, f64),
    /// Herkunft des unteren und oberen Rands.
    herkunft: (Randherkunft, Randherkunft),
}

impl Frei {
    /// Wert zu `u`; an den Rändern genau deren Wert.
    fn x(self, u: f64) -> f64 {
        if u <= self.u.0 {
            self.x.0
        } else if u >= self.u.1 {
            self.x.1
        } else {
            self.mass.x(u)
        }
    }
}

/// Warum ein Probepunkt nicht taugt.
#[derive(Debug)]
enum Probefehler {
    Rechnen(usize, RechenFehler),
    Nachweis(NachweisFehler),
    Intern,
}

impl From<AntwortFehler> for Probefehler {
    fn from(fehler: AntwortFehler) -> Self {
        match fehler {
            AntwortFehler::Intern(_) => Self::Intern,
        }
    }
}

/// Eine laufende Suche nach dem Besten. Der Aufrufer treibt sie mit [`Suche::schritt`] und
/// darf zwischen zwei Schritten aufhören; ohne Fäden und ohne Uhr.
#[derive(Debug, Clone)]
pub struct Suche<'f, 'm> {
    frage: BestesFrage<'f, 'm>,
    masse: Vec<Frei>,
    aktuell: Auswertung,
    b: Vec<Vec<f64>>,
    bereich: f64,
    schritte: usize,
    loesungen: u64,
    ziel_vorher: f64,
    /// Fälle des zuletzt abgelehnten Probepunkts, je Auslegungsfall.
    abgelehnt_faelle: Option<Vec<Vec<Fallwahl>>>,
    /// Fehler des zuletzt abgelehnten Probepunkts ohne Lösung seit dem letzten angenommenen
    /// Schritt, mit Auslegungsfall.
    abgelehnt_fehler: Option<(usize, RechenFehler)>,
    /// Multiplikatoren des letzten zulässigen quadratischen Programms.
    letzte_lambda: Option<Vec<f64>>,
    ende: Option<Bestes>,
    /// Am Start verletzte Nachweise.
    start_verletzt: Vec<Verletzt>,
}

impl<'f, 'm> Suche<'f, 'm> {
    /// Beginnt eine Suche: löst den Arbeitspunkt.
    ///
    /// # Errors
    /// [`BestesFehler::Arbeitspunkt`], wenn er nicht lösbar ist,
    /// [`BestesFehler::NachweisAmArbeitspunkt`], wenn ein Nachweis dort nicht auswertbar ist.
    pub fn neu(frage: &BestesFrage<'f, 'm>) -> Result<Self, BestesFehler> {
        let frage = frage.clone();
        let mut masse = Vec::with_capacity(frage.frei.len());
        let mut start = Vec::with_capacity(frage.frei.len());
        for (&g, &suchbereich) in frage.frei.iter().zip(&frage.suchbereiche) {
            let groesse = frage.frage.groesse(g).ok_or(BestesFehler::intern())?;
            let ((x0, h0), (x1, h1)) = suchgrenzen(groesse.bereich(), suchbereich, || {
                frage.frage.name_oder_kennung(g)
            })?;
            let mass = Mass::von(Some(groesse));
            let (u0, u1) = (mass.u(x0), mass.u(x1));
            let x = frage.arbeitspunkt.wert(g).ok_or_else(|| {
                BestesFehler::Arbeitspunkt(RechenFehler::FehlenderWert {
                    name: frage.frage.name_oder_kennung(g),
                })
            })?;
            // Ein Startwert außerhalb des Bereichs wird an den Rand gelegt.
            start.push(mass.u(x).clamp(u0, u1));
            masse.push(Frei {
                mass,
                u: (u0, u1),
                x: (x0, x1),
                herkunft: (h0, h1),
            });
        }
        let n = frage.frei.len();
        let mut loesungen = 0;
        let belegungen = frage.startbelegungen();
        let mut start_verletzt = Vec::new();
        let aktuell = werte_aus(
            &frage,
            &masse,
            &start,
            &belegungen,
            None,
            &mut loesungen,
            Some(&mut start_verletzt),
        )
        .map_err(|e| match e {
            Probefehler::Rechnen(k, fehler) if frage.mit_auslegungsfaellen => {
                BestesFehler::AuslegungsfallNichtLoesbar {
                    auslegungsfall: frage
                        .auslegungsfaelle
                        .get(k)
                        .map(|l| l.name.clone())
                        .unwrap_or_default(),
                    fehler,
                }
            }
            Probefehler::Rechnen(_, e) => BestesFehler::Arbeitspunkt(e),
            Probefehler::Nachweis(e) => BestesFehler::NachweisAmArbeitspunkt(e),
            Probefehler::Intern => BestesFehler::intern(),
        })?;
        Ok(Self {
            ziel_vorher: aktuell.ziel,
            frage,
            masse,
            aktuell,
            b: einheit(n),
            bereich: ERSTER_BEREICH,
            schritte: 0,
            loesungen,
            abgelehnt_faelle: None,
            abgelehnt_fehler: None,
            letzte_lambda: None,
            ende: None,
            start_verletzt,
        })
    }

    /// Die am Start (dem Arbeitspunkt, in die Bereiche gelegt) verletzten Nachweise je
    /// Auslegungsfall mit ihrer gewöhnlichen Bewertung, wie in [`NichtErfuellbar::verletzt`]; leer,
    /// wenn der Start zulässig ist. Aus den Werten des Starts, ohne weitere Lösung.
    #[must_use]
    pub fn start_verletzt(&self) -> &[Verletzt] {
        &self.start_verletzt
    }

    /// Der beste Stand bisher.
    #[must_use]
    pub fn bester(&self) -> Suchort {
        self.aktuell.suchort(&self.frage.frei, &self.masse)
    }

    /// Zahl der Lösungen des Netzes bisher.
    #[must_use]
    pub fn loesungen(&self) -> u64 {
        self.loesungen
    }

    /// Treibt die Suche bis zum Ende.
    #[must_use]
    pub fn loese(mut self) -> Bestes {
        loop {
            if let Suchstand::Fertig(bestes) = self.schritt() {
                return bestes;
            }
        }
    }

    /// Ein Schritt der Suche: höchstens wenige Lösungen des Netzes.
    pub fn schritt(&mut self) -> Suchstand {
        if let Some(ende) = &self.ende {
            return Suchstand::Fertig(ende.clone());
        }
        if self.schritte >= GRENZE_SCHRITTE {
            return self.beende_schrittgrenze();
        }
        self.schritte += 1;
        let ende = if self.aktuell.zulaessig() {
            self.schritt_zulaessig()
        } else {
            self.schritt_unzulaessig()
        };
        match ende {
            Some(bestes) => {
                self.ende = Some(bestes.clone());
                Suchstand::Fertig(bestes)
            }
            None => Suchstand::Laeuft {
                schritt: self.schritte,
                bester: self.bester(),
            },
        }
    }

    /// Schranken der freien Größen und Vertrauensbereich als Bedingungen an `d`; `extra`
    /// Nullen hinten an jeder Zeile.
    fn kasten(&self, extra: usize, mit_bereich: bool) -> Vec<Bedingung> {
        let n = self.masse.len();
        let mut bedingungen = Vec::with_capacity(4 * n);
        for i in 0..n {
            let zeile = |s: f64| {
                let mut a = vec![0.0; n + extra];
                if let Some(x) = a.get_mut(i) {
                    *x = s;
                }
                a
            };
            let u = self.aktuell.u.get(i).copied().unwrap_or(0.0);
            let (unten, oben) = self.masse.get(i).map_or((u, u), |f| f.u);
            bedingungen.push(Bedingung {
                a: zeile(1.0),
                b: (oben - u).max(0.0),
            });
            bedingungen.push(Bedingung {
                a: zeile(-1.0),
                b: (u - unten).max(0.0),
            });
            if mit_bereich {
                bedingungen.push(Bedingung {
                    a: zeile(1.0),
                    b: self.bereich,
                });
                bedingungen.push(Bedingung {
                    a: zeile(-1.0),
                    b: self.bereich,
                });
            }
        }
        bedingungen
    }

    /// Linearisierte Nachweise am aktuellen Ort, `c + a·d <= -rand`; `korrektur` ersetzt
    /// je Nachweis den Überschuss und gibt zusätzlichen Abstand nach innen (Korrektur
    /// zweiter Ordnung).
    fn nachweisbedingungen(&self, korrektur: Option<&[(f64, f64)]>) -> Vec<Bedingung> {
        self.aktuell
            .neben
            .iter()
            .enumerate()
            .map(|(j, n)| {
                let (c, mehr) = korrektur
                    .and_then(|k| k.get(j).copied())
                    .unwrap_or((n.c, 0.0));
                let rand = RAND_INNEN.min((-n.c).max(0.0)) + mehr;
                Bedingung {
                    a: n.a.clone(),
                    b: -c - rand,
                }
            })
            .collect()
    }

    fn probe(&mut self, u: &[f64]) -> Result<Auswertung, Probefehler> {
        werte_aus(
            &self.frage,
            &self.masse,
            u,
            &self.aktuell.belegungen,
            Some(&self.aktuell.skalen),
            &mut self.loesungen,
            None,
        )
    }

    /// Punkt `u + d`, genau in die Schranken gelegt.
    fn ziel_u(&self, d: &[f64]) -> Vec<f64> {
        self.aktuell
            .u
            .iter()
            .zip(d)
            .zip(&self.masse)
            .map(|((u, d), f)| (u + d).clamp(f.u.0, f.u.1))
            .collect()
    }

    fn lehne_ab(&mut self, d: &[f64], probe: Result<&Auswertung, Option<&Probefehler>>) {
        self.bereich = 0.5 * self.bereich.min(groesste(d));
        self.abgelehnt_faelle = probe
            .ok()
            .map(|p| p.faelle.clone())
            .filter(|f| *f != self.aktuell.faelle);
        // Ein gescheitertes quadratisches Programm ändert nichts an der letzten Probe.
        match probe {
            Err(Some(Probefehler::Rechnen(k, e))) => self.abgelehnt_fehler = Some((*k, e.clone())),
            Ok(_) | Err(Some(Probefehler::Nachweis(_) | Probefehler::Intern)) => {
                self.abgelehnt_fehler = None;
            }
            Err(None) => {}
        }
    }

    /// Schritt bei zulässigem Ort: quadratisches Programm um das Ziel.
    fn schritt_zulaessig(&mut self) -> Option<Bestes> {
        let mut bedingungen = self.nachweisbedingungen(None);
        let zahl_neben = bedingungen.len();
        bedingungen.extend(self.kasten(0, true));
        let Ok(QpLoesung { d, lambda }) = qp::loese(&self.b, &self.aktuell.grad_f, &bedingungen)
        else {
            self.lehne_ab(&[self.bereich], Err(None));
            return (self.bereich < KLEINSTER_BEREICH).then(|| self.beende_gefunden());
        };
        let lambda_neben: Vec<f64> = lambda.iter().take(zahl_neben).copied().collect();
        self.letzte_lambda = Some(lambda.clone());
        let vorhersage = -(skalar(&self.aktuell.grad_f, &d) + 0.5 * quadrat(&self.b, &d));
        if groesste(&d) <= KLEINSTER_SCHRITT || vorhersage <= 1e-15 * (1.0 + self.aktuell.f.abs()) {
            return Some(self.beende_gefunden());
        }
        let u_neu = self.ziel_u(&d);
        let mut probe = self.probe(&u_neu);
        // Korrektur zweiter Ordnung, wenn die Krümmung eines Nachweises den Probepunkt
        // hinausträgt: Überschuss am Probepunkt statt der Linearisierung, dazu etwas Abstand
        // nach innen in Höhe der Verletzung; höchstens dreimal.
        let mut schritt_probe = d.clone();
        for _ in 0..KORREKTUREN {
            let Ok(p) = &probe else { break };
            if p.zulaessig() || p.neben.len() != zahl_neben {
                break;
            }
            let korrektur: Vec<(f64, f64)> = p
                .neben
                .iter()
                .zip(&self.aktuell.neben)
                .map(|(neu, alt)| (neu.c - skalar(&alt.a, &schritt_probe), 0.5 * neu.c.max(0.0)))
                .collect();
            let mut korr = self.nachweisbedingungen(Some(&korrektur));
            korr.extend(self.kasten(0, true));
            let Ok(l) = qp::loese(&self.b, &self.aktuell.grad_f, &korr) else {
                break;
            };
            let u_korr = self.ziel_u(&l.d);
            schritt_probe = l.d;
            probe = self.probe(&u_korr);
        }
        match probe {
            Ok(p) if p.zulaessig() && p.f < self.aktuell.f => {
                let tatsaechlich = self.aktuell.f - p.f;
                let schritt: Vec<f64> =
                    p.u.iter()
                        .zip(&self.aktuell.u)
                        .map(|(a, b)| a - b)
                        .collect();
                if p.faelle == self.aktuell.faelle {
                    self.bfgs(&schritt, &p, &lambda_neben);
                } else {
                    self.b = einheit(self.masse.len());
                }
                let rho = tatsaechlich / vorhersage;
                let laenge = groesste(&schritt);
                if rho > 0.75 && laenge >= 0.9 * self.bereich {
                    self.bereich = (2.0 * self.bereich).min(GROESSTER_BEREICH);
                } else if rho < 0.25 {
                    self.bereich = (0.5 * laenge).max(0.5 * KLEINSTER_BEREICH);
                }
                self.aktuell = p;
                self.abgelehnt_faelle = None;
                self.abgelehnt_fehler = None;
                None
            }
            Ok(p) => {
                self.lehne_ab(&d, Ok(&p));
                (self.bereich < KLEINSTER_BEREICH).then(|| self.beende_gefunden())
            }
            Err(e) => {
                self.lehne_ab(&d, Err(Some(&e)));
                (self.bereich < KLEINSTER_BEREICH).then(|| self.beende_gefunden())
            }
        }
    }

    /// Schritt bei unzulässigem Ort: größte Verletzung abbauen.
    #[expect(
        clippy::many_single_char_names,
        reason = "Formelzeichen des Verfahrens"
    )]
    fn schritt_unzulaessig(&mut self) -> Option<Bestes> {
        let n = self.masse.len();
        let verletzung = self.aktuell.verletzung();
        // Unbekannte (d, s): min s + ½ w (|d|² + s²) unter c + a·d <= s.
        let mut bedingungen: Vec<Bedingung> = self
            .aktuell
            .neben
            .iter()
            .map(|nb| {
                let mut a = nb.a.clone();
                a.push(-1.0);
                Bedingung { a, b: -nb.c }
            })
            .collect();
        bedingungen.extend(self.kasten(1, true));
        let mut g_matrix = einheit(n + 1);
        for (i, zeile) in g_matrix.iter_mut().enumerate() {
            if let Some(x) = zeile.get_mut(i) {
                *x = GEWICHT_VERLETZUNG;
            }
        }
        let mut g = vec![0.0; n + 1];
        if let Some(x) = g.get_mut(n) {
            *x = 1.0;
        }
        let Ok(QpLoesung { d: ds, .. }) = qp::loese(&g_matrix, &g, &bedingungen) else {
            self.lehne_ab(&[self.bereich], Err(None));
            return (self.bereich < KLEINSTER_BEREICH).then(|| self.beende_nicht_erfuellbar());
        };
        let d: Vec<f64> = ds.iter().take(n).copied().collect();
        let s = ds.get(n).copied().unwrap_or(verletzung);
        if groesste(&d) <= KLEINSTER_SCHRITT || s >= verletzung - 1e-12 * (1.0 + verletzung.abs()) {
            return Some(self.beende_nicht_erfuellbar());
        }
        let u_neu = self.ziel_u(&d);
        match self.probe(&u_neu) {
            Ok(p) if p.verletzung() < verletzung => {
                if p.zulaessig() {
                    self.bereich = ERSTER_BEREICH.max(self.bereich);
                }
                self.aktuell = p;
                self.abgelehnt_faelle = None;
                self.abgelehnt_fehler = None;
                None
            }
            Ok(p) => {
                self.lehne_ab(&d, Ok(&p));
                (self.bereich < KLEINSTER_BEREICH).then(|| self.beende_nicht_erfuellbar())
            }
            Err(e) => {
                self.lehne_ab(&d, Err(Some(&e)));
                (self.bereich < KLEINSTER_BEREICH).then(|| self.beende_nicht_erfuellbar())
            }
        }
    }

    /// Gedämpfte BFGS-Aufdatierung (Powell) mit dem Gradienten der Lagrange-Funktion.
    fn bfgs(&mut self, s: &[f64], neu: &Auswertung, lambda: &[f64]) {
        let gradient = |a: &Auswertung| -> Vec<f64> {
            let mut g = a.grad_f.clone();
            for (nb, l) in a.neben.iter().zip(lambda) {
                for (gi, ai) in g.iter_mut().zip(&nb.a) {
                    *gi += l * ai;
                }
            }
            g
        };
        let y: Vec<f64> = gradient(neu)
            .iter()
            .zip(gradient(&self.aktuell))
            .map(|(a, b)| a - b)
            .collect();
        let bs = mal(&self.b, s);
        let sbs = skalar(s, &bs);
        if !(sbs > 0.0 && sbs.is_finite()) {
            return;
        }
        let sy = skalar(s, &y);
        let theta = if sy >= 0.2 * sbs {
            1.0
        } else {
            0.8 * sbs / (sbs - sy)
        };
        let r: Vec<f64> = y
            .iter()
            .zip(&bs)
            .map(|(yi, bsi)| theta * yi + (1.0 - theta) * bsi)
            .collect();
        let sr = skalar(s, &r);
        if !(sr > 0.0 && sr.is_finite()) {
            return;
        }
        let mut neu_b = self.b.clone();
        for (i, zeile) in neu_b.iter_mut().enumerate() {
            for (j, x) in zeile.iter_mut().enumerate() {
                let (bsi, bsj) = (
                    bs.get(i).copied().unwrap_or(0.0),
                    bs.get(j).copied().unwrap_or(0.0),
                );
                let (ri, rj) = (
                    r.get(i).copied().unwrap_or(0.0),
                    r.get(j).copied().unwrap_or(0.0),
                );
                *x += -bsi * bsj / sbs + ri * rj / sr;
            }
        }
        if neu_b.iter().flatten().all(|x| x.is_finite()) {
            self.b = neu_b;
        }
    }

    fn beende_gefunden(&mut self) -> Bestes {
        Bestes::Gefunden(Gefunden {
            ort: self.bester(),
            ziel_vorher: self.ziel_vorher,
            schritte: self.schritte,
            loesungen: self.loesungen,
            bindend: self.bindend(),
        })
    }

    fn beende_schrittgrenze(&mut self) -> Suchstand {
        let bestes = Bestes::Schrittgrenze(Gefunden {
            ort: self.bester(),
            ziel_vorher: self.ziel_vorher,
            schritte: self.schritte,
            loesungen: self.loesungen,
            bindend: Vec::new(),
        });
        self.ende = Some(bestes.clone());
        Suchstand::Fertig(bestes)
    }

    fn beende_nicht_erfuellbar(&mut self) -> Bestes {
        let mut verletzt = Vec::new();
        for (k, belegung) in self.aktuell.belegungen.iter().enumerate() {
            if self
                .aktuell
                .neben
                .iter()
                .all(|n| n.auslegungsfall != k || n.erfuellt)
            {
                continue;
            }
            self.loesungen += 1;
            // Nur Werte der Nachweise: ohne Einfluss.
            let Ok(loesung) = Ort::neu(self.frage.frage, belegung)
                .map(Ort::ohne_einfluss)
                .and_then(Ort::loese)
            else {
                continue;
            };
            for n in self.aktuell.neben.iter().filter(|n| n.auslegungsfall == k) {
                if n.erfuellt {
                    continue;
                }
                if let Ok(Ok(bewertung)) = bewerte(&loesung, n.block) {
                    verletzt.push(Verletzt {
                        block: n.block,
                        auslegungsfall: k,
                        bewertung,
                    });
                }
            }
        }
        Bestes::NichtErfuellbar(NichtErfuellbar {
            ort: self.bester(),
            verletzt,
            schritte: self.schritte,
            loesungen: self.loesungen,
        })
    }

    /// Bindende Dinge am aktuellen Ort mit Preisen aus den Multiplikatoren eines
    /// quadratischen Programms ohne Vertrauensbereich.
    fn bindend(&self) -> Vec<Bindend> {
        let mut bedingungen = self.nachweisbedingungen(None);
        for (b, n) in bedingungen.iter_mut().zip(&self.aktuell.neben) {
            b.b = -n.c;
        }
        let zahl_neben = bedingungen.len();
        bedingungen.extend(self.kasten(0, false));
        let lambda = match qp::loese(&self.b, &self.aktuell.grad_f, &bedingungen) {
            Ok(l) => l.lambda,
            Err(_) => self.letzte_lambda.clone().unwrap_or_default(),
        };
        let richtung = self.frage.ziel.richtung.vorzeichen();
        let mass_ziel = self.mass_ziel();
        let mut bindend = Vec::new();
        for (nb, &l) in self.aktuell.neben.iter().zip(&lambda) {
            if l > 0.0 && nb.c >= -NAEHE_GRENZE {
                let skala = self
                    .aktuell
                    .skalen
                    .get(nb.auslegungsfall)
                    .and_then(|s| {
                        let j = self
                            .frage
                            .frage
                            .nachweise()
                            .iter()
                            .position(|&b| b == nb.block)?;
                        s.get(j).copied()
                    })
                    .unwrap_or(0.0);
                let mass_grenze = if skala > 0.0 {
                    Mass::Linear { breite: skala }
                } else {
                    Mass::Log
                };
                bindend.push(Bindend::Nachweis {
                    block: nb.block,
                    auslegungsfall: nb.auslegungsfall,
                    preis: Einfluss::aus_roh(-richtung * l, mass_ziel, mass_grenze),
                });
            }
        }
        // Schranken: je freie Größe oben, unten.
        for (i, (&g, frei)) in self.frage.frei.iter().zip(&self.masse).enumerate() {
            let mass = frei.mass;
            let oben = lambda.get(zahl_neben + 2 * i).copied().unwrap_or(0.0);
            let unten = lambda.get(zahl_neben + 2 * i + 1).copied().unwrap_or(0.0);
            let u = self.aktuell.u.get(i).copied().unwrap_or(f64::NAN);
            let am = |grenze: f64| (u - grenze).abs() <= NAEHE_GRENZE;
            if oben > 0.0 && am(frei.u.1) {
                bindend.push(Bindend::Rand {
                    groesse: g,
                    rand: Rand::Oben,
                    herkunft: frei.herkunft.1,
                    preis: Einfluss::aus_roh(-richtung * oben, mass_ziel, mass),
                });
            }
            if unten > 0.0 && am(frei.u.0) {
                bindend.push(Bindend::Rand {
                    groesse: g,
                    rand: Rand::Unten,
                    herkunft: frei.herkunft.0,
                    preis: Einfluss::aus_roh(richtung * unten, mass_ziel, mass),
                });
            }
        }
        if let Some((auslegungsfall, fehler)) = &self.abgelehnt_fehler {
            bindend.push(Bindend::Loesbarkeit {
                auslegungsfall: *auslegungsfall,
                grenze: Loesbarkeitsgrenze::aus(self.frage.frage, fehler),
            });
        }
        if let Some(nachbar) = &self.abgelehnt_faelle {
            for (k, (hier, dort)) in self.aktuell.faelle.iter().zip(nachbar).enumerate() {
                for w in hier {
                    if let Some(v) = dort.iter().find(|v| v.block == w.block)
                        && v.fall != w.fall
                    {
                        bindend.push(Bindend::Fallgrenze {
                            block: w.block,
                            auslegungsfall: k,
                            fall: w.fall,
                            nachbar: v.fall,
                        });
                    }
                }
            }
        }
        bindend
    }

    fn mass_ziel(&self) -> Mass {
        Mass::von(self.frage.frage.groesse(self.frage.ziel.groesse))
    }
}

/// Löst alle Auslegungsfälle bei `u` und linearisiert Ziel und Nachweise.
#[expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen des Verfahrens"
)]
fn werte_aus(
    frage: &BestesFrage<'_, '_>,
    masse: &[Frei],
    u: &[f64],
    von: &[Belegung],
    skalen: Option<&[Vec<f64>]>,
    loesungen: &mut u64,
    mut verletzt: Option<&mut Vec<Verletzt>>,
) -> Result<Auswertung, Probefehler> {
    let gf = frage.frage;
    let richtung = frage.ziel.richtung.vorzeichen();
    let mut belegungen = Vec::with_capacity(von.len());
    let mut faelle = Vec::with_capacity(von.len());
    let mut neben = Vec::new();
    let mut alle_skalen = Vec::with_capacity(von.len());
    let mut ziel = None;
    for (k, start) in von.iter().enumerate() {
        let mut b = start.clone();
        for ((&g, m), &ui) in frage.frei.iter().zip(masse).zip(u) {
            b.setze(g, m.x(ui));
        }
        *loesungen += 1;
        let loesung = Ort::neu(gf, &b)
            .and_then(Ort::loese)
            .map_err(|e| Probefehler::Rechnen(k, e))?;
        if k == 0 {
            let z = loesung
                .wert(frage.ziel.groesse)
                .ok_or(Probefehler::Intern)?;
            let mass = loesung
                .mass(frage.ziel.groesse)
                .ok_or(Probefehler::Intern)?;
            let grad: Vec<f64> = frage
                .frei
                .iter()
                .map(|&p| richtung * loesung.wirkung_roh(frage.ziel.groesse, p).unwrap_or(0.0))
                .collect();
            let f = richtung * mass.u(z);
            if !f.is_finite() || grad.iter().any(|g| !g.is_finite()) {
                return Err(Probefehler::Intern);
            }
            ziel = Some((z, f, grad));
        }
        let mut skalen_k = Vec::with_capacity(gf.nachweise().len());
        for (j, &block) in gf.nachweise().iter().enumerate() {
            let m = nachweismass(&loesung, block)?.map_err(Probefehler::Nachweis)?;
            let skala = if m.mit_abstand {
                skalen
                    .and_then(|s| s.get(k)?.get(j).copied())
                    .unwrap_or(m.skala)
            } else {
                0.0
            };
            let teiler = if skala > 0.0 { skala } else { 1.0 };
            let a: Vec<f64> = frage
                .frei
                .iter()
                .map(|p| m.je_bekannt.get(p).copied().unwrap_or(0.0) / teiler)
                .collect();
            let c = m.ueberschuss / teiler;
            if !c.is_finite() || a.iter().any(|x| !x.is_finite()) {
                return Err(Probefehler::Intern);
            }
            let erfuellt = m.links <= m.rechts;
            if !erfuellt && let Some(verletzt) = verletzt.as_deref_mut() {
                let bewertung = bewerte(&loesung, block)?.map_err(Probefehler::Nachweis)?;
                verletzt.push(Verletzt {
                    block,
                    auslegungsfall: k,
                    bewertung,
                });
            }
            neben.push(Nebenbedingung {
                auslegungsfall: k,
                block,
                c,
                a,
                erfuellt,
            });
            skalen_k.push(skala);
        }
        alle_skalen.push(skalen_k);
        faelle.push(loesung.faelle().to_vec());
        belegungen.push(loesung.belegung());
    }
    let (z, f, grad_f) = ziel.ok_or(Probefehler::Intern)?;
    Ok(Auswertung {
        u: u.to_vec(),
        belegungen,
        faelle,
        ziel: z,
        f,
        grad_f,
        neben,
        skalen: alle_skalen,
    })
}

fn einheit(n: usize) -> Vec<Vec<f64>> {
    (0..n)
        .map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect())
        .collect()
}

fn skalar(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn mal(m: &[Vec<f64>], v: &[f64]) -> Vec<f64> {
    m.iter().map(|z| skalar(z, v)).collect()
}

fn quadrat(m: &[Vec<f64>], v: &[f64]) -> f64 {
    skalar(v, &mal(m, v))
}

fn groesste(v: &[f64]) -> f64 {
    v.iter().fold(0.0, |a: f64, x| a.max(x.abs()))
}
