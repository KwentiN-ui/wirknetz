//! Verläufe über einer Laufgröße: Ort oder Zeit (Konzept `konzept_dgl.md`).
//!
//! ```text
//! domain x [m] 0..L "Ort entlang des Balkens"
//! quantity w(x) [m] "Durchbiegung"
//! block Biegelinie: der(w) = phi
//! block Lager:      w(L) = 0
//! ```
//!
//! Eine **Laufgröße** (`domain`) ist eine Größe mit Bereich `von..bis`; die Grenzen sind
//! Formeln über gewöhnliche Größen. Ein **Verlauf** (`quantity w(x)`) ist eine Größe, die
//! über genau einer Laufgröße verläuft ([`Feldrolle`]). Beide stehen in Formeln wie
//! Größen; dazu kommen die Formelteile aus [`crate::ausdruck::Feldknoten`].
//!
//! **Blockarten** ([`Blockart`]): Ein Block, in dem ein Verlauf oder die Laufgröße selbst
//! steht, gilt für alle Stellen (Feldblock; als Ungleichung ein Nachweis für alle Stellen).
//! Ein Block, in dem Verläufe nur über Stellenwerte und Kennwerte vorkommen (`w(L) = 0`,
//! `f = max(abs(w))`), ist ein gewöhnlicher Block mit Bezug auf die Laufgröße: Er ist
//! eine Bedingung an den Verlauf oder liest eine Zahl aus ihm.
//!
//! **Struktur** ([`Feldsystem`]): Die Feldblöcke einer Laufgröße bestimmen ihre Verläufe
//! bis auf so viele freie Werte, wie die Summe der Ableitungsordnungen ist, dazu einen je
//! Sprung. Die Strukturanalyse sieht diese freien Werte als Unbekannte ([`Feldfreiheit`]); die
//! Blöcke mit Bezug auf die Laufgröße hängen von ihnen und von allen Größen der Feldblöcke
//! ab. So zählt die vorhandene Zuordnung die Bedingungen mit.

use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::ausdruck::{Ausdruck, Feldknoten};
use crate::einheit::Unstimmigkeit;
use crate::id::{Ebene, GroesseId, LaufId, Modellebene, TypVec};
use crate::modell::{Groesse, Inhalt};

mod netz;

pub use netz::{
    Feldbedarf, Feldfreiheit, Feldsystem, Netzausschnitt, Netzstufe, Netzsystem, Systemfehler,
    Teilnetz,
};

/// Woher eine geteilte Laufgröße kommt: die Datei, in der ihre Zeile `domain Time [s]`
/// steht (Pfad ab der Wurzel, leer für die gelesene Datei), und ihr Name dort (gefaltet).
/// Zwei geteilte Laufgrößen sind dieselbe, wenn ihre Laufherkunft gleich ist, gleich unter
/// welchem Namen eine Datei sie importiert.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Laufherkunft {
    datei: Arc<str>,
    name: Arc<str>,
}

impl Laufherkunft {
    pub(crate) fn neu(datei: &str, name: &str) -> Self {
        Self {
            datei: Arc::from(datei),
            name: Arc::from(name),
        }
    }

    /// Die Datei (Pfad ab der Wurzel, leer für die gelesene Datei).
    #[must_use]
    pub fn datei(&self) -> &str {
        &self.datei
    }

    /// Der Name in ihrer Datei, gefaltet.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Eine geteilte Laufgröße, wie ihre Datei sie anbietet: `domain Time [s] "Zeit"` auf
/// oberster Ebene, ohne Spanne. Bausteine und Anschlussarten nennen sie direkt
/// (`quantity v(Time)`); die Spanne gibt die Frage.
#[derive(Debug, Clone, PartialEq)]
pub struct GeteilterLauf {
    herkunft: Laufherkunft,
    /// Die Größe, wie sie in der Zeile steht: Name, Einheit, Beschreibung.
    groesse: Groesse,
}

impl GeteilterLauf {
    pub(crate) fn neu(herkunft: Laufherkunft, groesse: Groesse) -> Self {
        Self { herkunft, groesse }
    }

    /// Woher sie kommt; bestimmt, welche Laufgrößen dieselben sind.
    #[must_use]
    pub fn herkunft(&self) -> &Laufherkunft {
        &self.herkunft
    }

    /// Die Größe, wie sie in ihrer Zeile steht.
    #[must_use]
    pub fn groesse(&self) -> &Groesse {
        &self.groesse
    }
}

/// Der Bereich `von..bis` einer Laufgröße.
#[derive(Debug, Clone, PartialEq)]
pub struct Laufspanne<E: Ebene = Modellebene> {
    von: Ausdruck<E>,
    bis: Ausdruck<E>,
    /// Die Grenzen als Text in der Einheit der Laufgröße, so wie der Nutzer sie schreibt
    /// (`0`, `L`, `2[m]`): für die Oberfläche, die sie zum Bearbeiten zeigt.
    texte: [String; 2],
}

impl<E: Ebene> Laufspanne<E> {
    pub(crate) fn neu(von: Ausdruck<E>, bis: Ausdruck<E>, texte: [String; 2]) -> Self {
        Self { von, bis, texte }
    }

    /// Die Grenzen `von` und `bis` als Text, wie sie in der Zeile stehen (kanonisch
    /// geschrieben, nicht in SI).
    #[must_use]
    pub fn grenztexte(&self) -> [&str; 2] {
        [&self.texte[0], &self.texte[1]]
    }

    /// Untere Grenze, eine Formel über gewöhnliche Größen (in SI gerechnet).
    #[must_use]
    pub fn von(&self) -> &Ausdruck<E> {
        &self.von
    }

    /// Obere Grenze.
    #[must_use]
    pub fn bis(&self) -> &Ausdruck<E> {
        &self.bis
    }

    fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
    ) -> Option<Laufspanne<F>> {
        Some(Laufspanne {
            von: self.von.umbenannt(neu)?,
            bis: self.bis.umbenannt(neu)?,
            texte: self.texte.clone(),
        })
    }
}

/// Eigene oder geteilte Laufgröße.
#[derive(Debug, Clone, PartialEq)]
pub enum Laufart<E: Ebene = Modellebene> {
    /// `domain x [m] 0..L`: gehört dieser Ebene (im Baustein: je Teil eine) und hat ihre
    /// Spanne im Modell.
    Eigen(Laufspanne<E>),
    /// `domain Time [s]` ohne Spanne auf oberster Ebene, oder von dort importiert: eine
    /// für alle, die sie nennen. Die Spanne gibt die Frage (`span`); ohne sie ist das
    /// Modell stationär.
    Geteilt {
        /// Woher sie kommt.
        lauf: Arc<GeteilterLauf>,
        /// Die Spanne aus der Frage; `None` im gelesenen Modell.
        spanne: Option<Laufspanne<E>>,
    },
}

/// Eine Laufgröße: die Größe, über die Verläufe laufen, und ihr Bereich.
#[derive(Debug, Clone, PartialEq)]
pub struct Lauf<E: Ebene = Modellebene> {
    groesse: GroesseId<E>,
    art: Laufart<E>,
}

impl<E: Ebene> Lauf<E> {
    pub(crate) fn eigen(groesse: GroesseId<E>, spanne: Laufspanne<E>) -> Self {
        Self {
            groesse,
            art: Laufart::Eigen(spanne),
        }
    }

    pub(crate) fn neu_geteilt(groesse: GroesseId<E>, lauf: Arc<GeteilterLauf>) -> Self {
        Self {
            groesse,
            art: Laufart::Geteilt { lauf, spanne: None },
        }
    }

    /// Die Größe der Laufgröße (`x`).
    #[must_use]
    pub fn groesse(&self) -> GroesseId<E> {
        self.groesse
    }

    /// Eigen oder geteilt.
    #[must_use]
    pub fn art(&self) -> &Laufart<E> {
        &self.art
    }

    /// Der Bereich: bei einer eigenen Laufgröße immer, bei einer geteilten erst, wenn die
    /// Frage ihn gibt.
    #[must_use]
    pub fn spanne(&self) -> Option<&Laufspanne<E>> {
        match &self.art {
            Laufart::Eigen(s) => Some(s),
            Laufart::Geteilt { spanne, .. } => spanne.as_ref(),
        }
    }

    /// Die geteilte Laufgröße, wenn sie eine ist.
    #[must_use]
    pub fn geteilt(&self) -> Option<&Arc<GeteilterLauf>> {
        match &self.art {
            Laufart::Eigen(_) => None,
            Laufart::Geteilt { lauf, .. } => Some(lauf),
        }
    }

    /// Gibt einer geteilten Laufgröße ihre Spanne (das zeitliche Modell, K9 A3); `false`
    /// für eine eigene.
    pub(crate) fn setze_spanne(&mut self, neu: Laufspanne<E>) -> bool {
        match &mut self.art {
            Laufart::Eigen(_) => false,
            Laufart::Geteilt { spanne, .. } => {
                *spanne = Some(neu);
                true
            }
        }
    }

    /// Ob dies eine geteilte Laufgröße ohne Spanne ist: Die Frage gibt sie mit `span`,
    /// sonst ist das Modell stationär.
    #[must_use]
    pub fn ohne_spanne(&self) -> bool {
        matches!(self.art, Laufart::Geteilt { spanne: None, .. })
    }

    /// Die Grenzen zum Ändern (in SI umsetzen).
    pub(crate) fn grenzen_mut(&mut self) -> Vec<&mut Ausdruck<E>> {
        let spanne = match &mut self.art {
            Laufart::Eigen(s) => Some(s),
            Laufart::Geteilt { spanne, .. } => spanne.as_mut(),
        };
        spanne.map_or_else(Vec::new, |s| vec![&mut s.von, &mut s.bis])
    }

    /// Die Größen, die die Grenzen nennen.
    #[must_use]
    pub fn grenzgroessen(&self) -> Vec<GroesseId<E>> {
        self.spanne().map_or_else(Vec::new, |s| {
            let mut g = s.von.groessen();
            g.extend(s.bis.groessen());
            g
        })
    }

    pub(crate) fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
    ) -> Option<Lauf<F>> {
        Some(Lauf {
            groesse: neu(self.groesse)?,
            art: match &self.art {
                Laufart::Eigen(s) => Laufart::Eigen(s.umbenannt(neu)?),
                Laufart::Geteilt { lauf, spanne } => Laufart::Geteilt {
                    lauf: Arc::clone(lauf),
                    spanne: match spanne {
                        Some(s) => Some(s.umbenannt(neu)?),
                        None => None,
                    },
                },
            },
        })
    }
}

/// Welche Rolle eine Größe für Verläufe spielt; gewöhnliche Größen haben keine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feldrolle<E: Ebene = Modellebene> {
    /// Die Größe ist die Laufgröße selbst (`domain x`).
    Laufgroesse(LaufId<E>),
    /// Die Größe ist ein Verlauf über dieser Laufgröße (`quantity w(x)`).
    Feld(LaufId<E>),
}

impl<E: Ebene> Feldrolle<E> {
    /// Die Laufgröße.
    #[must_use]
    pub fn lauf(self) -> LaufId<E> {
        match self {
            Self::Laufgroesse(l) | Self::Feld(l) => l,
        }
    }
}

/// Laufgrößen eines Modells und die Rollen ihrer Größen.
#[derive(Debug, Clone, PartialEq)]
pub struct Laeufe<E: Ebene = Modellebene> {
    laeufe: TypVec<LaufId<E>, Lauf<E>>,
    rollen: HashMap<GroesseId<E>, Feldrolle<E>>,
}

impl<E: Ebene> Default for Laeufe<E> {
    fn default() -> Self {
        Self {
            laeufe: TypVec::neu(),
            rollen: HashMap::new(),
        }
    }
}

impl<E: Ebene> Laeufe<E> {
    /// Alle Laufgrößen.
    #[must_use]
    pub fn alle(&self) -> &TypVec<LaufId<E>, Lauf<E>> {
        &self.laeufe
    }

    /// Eine Laufgröße.
    #[must_use]
    pub fn lauf(&self, id: LaufId<E>) -> Option<&Lauf<E>> {
        self.laeufe.get(id)
    }

    /// Rolle einer Größe; `None` für eine gewöhnliche Größe.
    #[must_use]
    pub fn rolle(&self, groesse: GroesseId<E>) -> Option<Feldrolle<E>> {
        self.rollen.get(&groesse).copied()
    }

    /// `true`, wenn es keine Laufgröße gibt.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.laeufe.is_empty()
    }

    /// Die Verläufe einer Laufgröße, aufsteigend.
    #[must_use]
    pub fn felder(&self, lauf: LaufId<E>) -> Vec<GroesseId<E>> {
        let mut felder: Vec<GroesseId<E>> = self
            .rollen
            .iter()
            .filter(|(_, r)| **r == Feldrolle::Feld(lauf))
            .map(|(g, _)| *g)
            .collect();
        felder.sort_unstable();
        felder
    }

    /// Die Größe der geteilten Laufgröße mit dieser Laufherkunft, wenn es sie gibt.
    #[must_use]
    pub fn geteilt_von(&self, herkunft: &Laufherkunft) -> Option<GroesseId<E>> {
        self.laeufe
            .iter()
            .find(|(_, l)| l.geteilt().is_some_and(|g| g.herkunft() == herkunft))
            .map(|(_, l)| l.groesse())
    }

    /// Legt eine Laufgröße an. Die Größe muss gewöhnlich sein.
    pub(crate) fn lauf_anlegen(&mut self, lauf: Lauf<E>) -> Option<LaufId<E>> {
        if self.rollen.contains_key(&lauf.groesse) {
            return None;
        }
        let groesse = lauf.groesse;
        let id = self.laeufe.anhaengen(lauf)?;
        self.rollen.insert(groesse, Feldrolle::Laufgroesse(id));
        Some(id)
    }

    /// Macht eine gewöhnliche Größe zum Verlauf über `lauf`.
    pub(crate) fn feld_anlegen(&mut self, feld: GroesseId<E>, lauf: LaufId<E>) -> bool {
        if self.rollen.contains_key(&feld) || self.laeufe.get(lauf).is_none() {
            return false;
        }
        self.rollen.insert(feld, Feldrolle::Feld(lauf));
        true
    }

    /// Macht die Verläufe in `felder` wieder zu gewöhnlichen Größen (stationäres Modell).
    pub(crate) fn felder_loesen(&mut self, felder: &std::collections::HashSet<GroesseId<E>>) {
        self.rollen
            .retain(|g, r| !(matches!(r, Feldrolle::Feld(_)) && felder.contains(g)));
    }

    /// Eine Laufgröße zum Ändern.
    pub(crate) fn lauf_mut(&mut self, id: LaufId<E>) -> Option<&mut Lauf<E>> {
        self.laeufe.get_mut(id)
    }

    pub(crate) fn laeufe_mut(&mut self) -> impl Iterator<Item = &mut Lauf<E>> {
        self.laeufe.werte_mut()
    }

    /// Dieselben Laufgrößen mit anderen Kennungen (Beschreibung eines Bausteins).
    pub(crate) fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
    ) -> Option<Laeufe<F>> {
        let mut aus = Laeufe::default();
        for (_, lauf) in self.laeufe.iter() {
            aus.laeufe.anhaengen(lauf.umbenannt(neu)?)?;
        }
        for (g, rolle) in &self.rollen {
            let rolle = match rolle {
                Feldrolle::Laufgroesse(l) => Feldrolle::Laufgroesse(l.auf()),
                Feldrolle::Feld(l) => Feldrolle::Feld(l.auf()),
            };
            aus.rollen.insert(neu(*g)?, rolle);
        }
        Some(aus)
    }
}

/// Art eines Ausdrucks: eine Zahl oder ein Verlauf über einer Laufgröße.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typ<E: Ebene = Modellebene> {
    /// Eine Zahl.
    Zahl,
    /// Ein Verlauf über dieser Laufgröße.
    Verlauf(LaufId<E>),
}

/// Was die Typprüfung eines Ausdrucks findet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Typbefund<E: Ebene> {
    pub(crate) typ: Typ<E>,
    /// Laufgrößen, deren Verläufe in Stellenwerten, Kennwerten, Integralen, `first` oder
    /// `jump` gelesen werden.
    pub(crate) bezuege: BTreeSet<LaufId<E>>,
}

/// Ein Fehler der Typprüfung: was nicht zusammenpasst, mit dem Namen der Größe, an deren
/// Stelle der Leser ihn zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typfehler {
    /// Verläufe über zwei Laufgrößen in einem Ausdruck.
    ZweiLaeufe {
        /// Ein Verlauf über der ersten Laufgröße.
        erster: String,
        /// Ein Verlauf über der zweiten.
        zweiter: String,
    },
    /// `der(T, x)` nennt eine Laufgröße, über der `T` nicht verläuft.
    FremdeLaufgroesse {
        /// Der Verlauf.
        feld: String,
        /// Die genannte Laufgröße.
        nach: String,
    },
    /// Eine Funktion über Verläufe hat eine Zahl als Argument (`der(L)`, `max(L)`, `L(2)`).
    KeinVerlauf {
        /// Die Funktion, wie sie in Formeln steht (`der`, `max`, `stelle` …).
        funktion: &'static str,
        /// Die Größe im Argument, an der der Leser den Fehler zeigt.
        groesse: String,
    },
    /// Eine Stelle, Grenze oder Ableitungsangabe läuft selbst (`w(x)` in einer Formel,
    /// `jump(V, x)`).
    StelleLaeuft {
        /// Die Funktion.
        funktion: &'static str,
        /// Ein Verlauf in der Stelle.
        groesse: String,
    },
    /// Ein Stellen- oder Kennwert steht in einem Block, der für alle Stellen gilt (kommt
    /// später).
    KennwertImVerlauf {
        /// Die Funktion.
        funktion: &'static str,
        /// Ein Verlauf darin.
        groesse: String,
    },
    /// Ein Verlauf in einer Liste (`depends`, `balance`, `scaling`) oder einem Katalog.
    NurInFormeln {
        /// Der Verlauf.
        groesse: String,
    },
    /// Eine Kennlinie über zwei verschiedene Laufgrößen oder mit Verlauf als Stelle.
    Kennlinie {
        /// Der Verlauf.
        groesse: String,
    },
}

impl Typfehler {
    /// Die Größe, an der der Leser den Fehler zeigt.
    #[must_use]
    pub fn groesse(&self) -> &str {
        match self {
            Self::ZweiLaeufe { zweiter, .. } => zweiter,
            Self::FremdeLaufgroesse { nach, .. } => nach,
            Self::KeinVerlauf { groesse, .. }
            | Self::StelleLaeuft { groesse, .. }
            | Self::KennwertImVerlauf { groesse, .. }
            | Self::NurInFormeln { groesse }
            | Self::Kennlinie { groesse } => groesse,
        }
    }
}

impl fmt::Display for Typfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZweiLaeufe { erster, zweiter } => schreibe!(
                f,
                "\"{erster}\" und \"{zweiter}\" verlaufen über verschiedene Laufgrößen; ein Block verbindet sie nur über Zahlen wie {erster}(0) oder max({zweiter})",
                "\"{erster}\" and \"{zweiter}\" run over different domains; a block links them only through numbers such as {erster}(0) or max({zweiter})"
            ),
            Self::FremdeLaufgroesse { feld, nach } => schreibe!(
                f,
                "der({feld}, {nach}): \"{feld}\" verläuft nicht über {nach}; nenne die \
                 Laufgröße aus seiner quantity-Zeile oder schreib der({feld})",
                "der({feld}, {nach}): \"{feld}\" does not run over {nach}; name the domain \
                 from its quantity line or write der({feld})"
            ),
            Self::KeinVerlauf { funktion, groesse } => schreibe!(
                f,
                "\"{groesse}\" ist kein Verlauf; {funktion}(...) braucht einen Verlauf wie w aus quantity w(x)",
                "\"{groesse}\" is not a field; {funktion}(...) needs a field such as w from quantity w(x)"
            ),
            Self::StelleLaeuft { funktion, groesse } => schreibe!(
                f,
                "die Stelle in {funktion}(...) ist eine Zahl, kein Verlauf wie \"{groesse}\"",
                "the position in {funktion}(...) is a number, not a field such as \"{groesse}\""
            ),
            Self::KennwertImVerlauf { funktion, groesse } => schreibe!(
                f,
                "{funktion}(...) über \"{groesse}\" in einem Block eines Bausteins, der für alle Stellen gilt, kann der Kern noch nicht (kommt später; im Modell selbst geht es); lege die Zahl im Baustein als eigene Größe mit eigenem Block an",
                "{funktion}(...) of \"{groesse}\" in a block of a building block that holds at every position is not supported yet (coming later; it works in the model itself); introduce the number as a quantity with its own block inside the building block"
            ),
            Self::NurInFormeln { groesse } => schreibe!(
                f,
                "der Verlauf \"{groesse}\" steht nur in Formeln, nicht in depends, balance, scaling oder Katalogen",
                "the field \"{groesse}\" may only appear in formulas, not in depends, balance, scaling or catalogs"
            ),
            Self::Kennlinie { groesse } => schreibe!(
                f,
                "eine Kennlinie mit dem Verlauf \"{groesse}\" braucht als Stelle dessen Laufgröße: curve q over x",
                "a curve with the field \"{groesse}\" needs its domain as input: curve q over x"
            ),
        }
    }
}

/// Fehler beim Anlegen von Laufgrößen und Verläufen im Modell.
#[derive(Debug, Clone, PartialEq)]
pub enum FeldFehler {
    /// `quantity w(y)`: `y` ist keine Laufgröße.
    KeineLaufgroesse {
        /// Der Verlauf.
        feld: String,
        /// Der Name in der Klammer.
        name: String,
    },
    /// `point P: w = 1`: Ein Punkt gibt Zahlen; ein Verlauf oder eine Laufgröße hat dort
    /// keinen Wert (bekannt ist etwa der Startwert über eine eigene Größe `w0` und den
    /// Block `w(0) = w0`).
    Punktwert {
        /// Der Punkt.
        punkt: String,
        /// Der Verlauf oder die Laufgröße.
        groesse: String,
    },
    /// `port w(x)`: Verläufe als Anschluss kommen später.
    FeldAlsAnschluss {
        /// Der Verlauf.
        feld: String,
        /// Seine eigene Laufgröße.
        lauf: String,
    },
    /// Eine Grenze der Laufgröße ist selbst ein Verlauf.
    GrenzeLaeuft {
        /// Die Laufgröße.
        lauf: String,
    },
    /// Eine Grenze passt nicht zur Einheit der Laufgröße.
    GrenzeEinheit {
        /// Die Laufgröße.
        lauf: String,
        /// Was nicht passt.
        unstimmigkeit: Box<Unstimmigkeit>,
    },
    /// Ein Ausdruck eines Blocks passt nicht zu den Verläufen.
    Typ {
        /// Der Block.
        block: String,
        /// Was nicht passt.
        fehler: Typfehler,
    },
}

impl fmt::Display for FeldFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeineLaufgroesse { feld, name } => schreibe!(
                f,
                "\"{feld}({name})\": \"{name}\" ist keine Laufgröße; lege sie mit domain {name} [Einheit] von..bis an",
                "\"{feld}({name})\": \"{name}\" is not a domain; define it with domain {name} [unit] from..to"
            ),
            Self::FeldAlsAnschluss { feld, lauf } => schreibe!(
                f,
                "\"{feld}\" kann kein Anschluss sein: {lauf} gehört jedem Teil selbst; gib Randwerte weiter, etwa {feld}({lauf}_end) als eigene Größe. Anschluss sein kann ein Verlauf über einer geteilten Laufgröße wie Time",
                "\"{feld}\" cannot be a port: {lauf} belongs to each part itself; pass on boundary values, e.g. {feld}({lauf}_end) as a quantity of its own. A field over a shared domain such as Time can be a port"
            ),
            Self::Punktwert { punkt, groesse } => schreibe!(
                f,
                "Punkt \"{punkt}\": \"{groesse}\" ist ein Verlauf oder eine Laufgröße und hat keinen einzelnen Wert. Bekannt sind Zahlen: für einen Verlauf z. B. ein Startwert {groesse}0 mit dem Block {groesse}(0) = {groesse}0, für eine Laufgröße ihre Grenzen",
                "point \"{punkt}\": \"{groesse}\" is a field or domain and has no single value. Known are numbers: for a field e.g. an initial value {groesse}0 with the block {groesse}(0) = {groesse}0, for a domain its bounds"
            ),
            Self::GrenzeLaeuft { lauf } => schreibe!(
                f,
                "Laufgröße \"{lauf}\": die Grenzen sind Zahlen oder Größen, keine Verläufe",
                "domain \"{lauf}\": the bounds are numbers or quantities, not fields"
            ),
            Self::GrenzeEinheit {
                lauf,
                unstimmigkeit,
            } => schreibe!(
                f,
                "Laufgröße \"{lauf}\": {unstimmigkeit}",
                "domain \"{lauf}\": {unstimmigkeit}"
            ),
            Self::Typ { block, fehler } => {
                schreibe!(
                    f,
                    "Block \"{block}\": {fehler}",
                    "block \"{block}\": {fehler}"
                )
            }
        }
    }
}

impl Error for FeldFehler {}

/// Prüft, ob ein Ausdruck eine Zahl oder ein Verlauf ist. `rolle` gibt die Rolle einer
/// Größe, `name` ihren Namen für Meldungen.
pub(crate) fn typ_von<E: Ebene>(
    a: &Ausdruck<E>,
    rolle: &dyn Fn(GroesseId<E>) -> Option<Feldrolle<E>>,
    name: &dyn Fn(GroesseId<E>) -> String,
) -> Result<Typbefund<E>, Typfehler> {
    Pruefung { rolle, name }.typ(a)
}

struct Pruefung<'a, E: Ebene> {
    rolle: &'a dyn Fn(GroesseId<E>) -> Option<Feldrolle<E>>,
    name: &'a dyn Fn(GroesseId<E>) -> String,
}

impl<E: Ebene> Pruefung<'_, E> {
    /// Ein Verlauf im Ausdruck (für Meldungen), sonst irgendeine Größe darin.
    fn zeige(&self, a: &Ausdruck<E>) -> String {
        let groessen = a.groessen();
        let verlauf = groessen.iter().find(|g| (self.rolle)(**g).is_some());
        verlauf
            .or(groessen.first())
            .map_or_else(|| a.schreibe(&|_| None).to_string(), |g| (self.name)(*g))
    }

    fn vereint(
        &self,
        (a, ta): (&Ausdruck<E>, Typbefund<E>),
        (b, tb): (&Ausdruck<E>, Typbefund<E>),
    ) -> Result<Typbefund<E>, Typfehler> {
        let typ = match (ta.typ, tb.typ) {
            (Typ::Zahl, t) | (t, Typ::Zahl) => t,
            (Typ::Verlauf(x), Typ::Verlauf(y)) if x == y => Typ::Verlauf(x),
            (Typ::Verlauf(_), Typ::Verlauf(_)) => {
                return Err(Typfehler::ZweiLaeufe {
                    erster: self.zeige(a),
                    zweiter: self.zeige(b),
                });
            }
        };
        let mut bezuege = ta.bezuege;
        bezuege.extend(tb.bezuege);
        Ok(Typbefund { typ, bezuege })
    }

    fn zahl() -> Typbefund<E> {
        Typbefund {
            typ: Typ::Zahl,
            bezuege: BTreeSet::new(),
        }
    }

    /// Ein Argument, das ein Verlauf sein muss; gibt seine Laufgröße.
    fn verlauf(
        &self,
        funktion: &'static str,
        a: &Ausdruck<E>,
    ) -> Result<(LaufId<E>, Typbefund<E>), Typfehler> {
        let t = self.typ(a)?;
        match t.typ {
            Typ::Verlauf(l) => Ok((l, t)),
            Typ::Zahl => Err(Typfehler::KeinVerlauf {
                funktion,
                groesse: self.zeige(a),
            }),
        }
    }

    /// Ein Argument, das eine Zahl sein muss (Stelle, Grenze).
    fn stelle(&self, funktion: &'static str, a: &Ausdruck<E>) -> Result<Typbefund<E>, Typfehler> {
        let t = self.typ(a)?;
        match t.typ {
            Typ::Zahl => Ok(t),
            Typ::Verlauf(_) => Err(Typfehler::StelleLaeuft {
                funktion,
                groesse: self.zeige(a),
            }),
        }
    }

    fn feld(&self, funktion: &'static str, g: GroesseId<E>) -> Result<LaufId<E>, Typfehler> {
        match (self.rolle)(g) {
            Some(Feldrolle::Feld(l)) => Ok(l),
            Some(Feldrolle::Laufgroesse(_)) | None => Err(Typfehler::KeinVerlauf {
                funktion,
                groesse: (self.name)(g),
            }),
        }
    }

    fn typ(&self, a: &Ausdruck<E>) -> Result<Typbefund<E>, Typfehler> {
        Ok(match a {
            Ausdruck::Zahl(_) | Ausdruck::Pi | Ausdruck::ZahlMitEinheit { .. } => Self::zahl(),
            Ausdruck::Groesse(g) => Typbefund {
                typ: (self.rolle)(*g).map_or(Typ::Zahl, |r| Typ::Verlauf(r.lauf())),
                bezuege: BTreeSet::new(),
            },
            Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
                self.typ(x)?
            }
            Ausdruck::Add(x, y)
            | Ausdruck::Sub(x, y)
            | Ausdruck::Mul(x, y)
            | Ausdruck::Div(x, y)
            | Ausdruck::Pot(x, y)
            | Ausdruck::Extrem(_, x, y) => self.vereint((x, self.typ(x)?), (y, self.typ(y)?))?,
            Ausdruck::Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                let seiten =
                    self.vereint((links, self.typ(links)?), (rechts, self.typ(rechts)?))?;
                let arme = self.vereint((dann, self.typ(dann)?), (sonst, self.typ(sonst)?))?;
                self.vereint((links, seiten), (dann, arme))?
            }
            Ausdruck::Feld(k) => self.feldknoten(k)?,
        })
    }

    #[expect(
        clippy::many_single_char_names,
        reason = "k, t, a, b, l wie in der Grammatik der Formelteile"
    )]
    fn feldknoten(&self, k: &Feldknoten<E>) -> Result<Typbefund<E>, Typfehler> {
        let mit_bezug = |lauf: LaufId<E>, mut t: Typbefund<E>| {
            t.typ = Typ::Zahl;
            t.bezuege.insert(lauf);
            t
        };
        Ok(match k {
            Feldknoten::Ableitung { feld, nach, .. } => {
                let lauf = self.feld("der", *feld)?;
                if let Some(x) = *nach
                    && (self.rolle)(x) != Some(Feldrolle::Laufgroesse(lauf))
                {
                    return Err(Typfehler::FremdeLaufgroesse {
                        feld: (self.name)(*feld),
                        nach: (self.name)(x),
                    });
                }
                Typbefund {
                    typ: Typ::Verlauf(lauf),
                    bezuege: BTreeSet::new(),
                }
            }
            Feldknoten::Stelle { verlauf, an } => {
                let (lauf, mut t) = self.verlauf("stelle", verlauf)?;
                t.bezuege.extend(self.stelle("stelle", an)?.bezuege);
                mit_bezug(lauf, t)
            }
            Feldknoten::Kennwert { art, verlauf } => {
                let (lauf, t) = self.verlauf(art.name(), verlauf)?;
                mit_bezug(lauf, t)
            }
            Feldknoten::Integral { verlauf, grenzen } => {
                let (lauf, mut t) = self.verlauf("integral", verlauf)?;
                match grenzen {
                    None => mit_bezug(lauf, t),
                    Some((a, b)) => {
                        t.bezuege.extend(self.stelle("integral", a)?.bezuege);
                        let tb = self.typ(b)?;
                        match tb.typ {
                            // Obere Grenze läuft: ein laufendes Integral, ein Verlauf.
                            Typ::Verlauf(l) if l == lauf => {
                                t.bezuege.extend(tb.bezuege);
                                t.typ = Typ::Verlauf(lauf);
                                t
                            }
                            Typ::Verlauf(_) => {
                                return Err(Typfehler::ZweiLaeufe {
                                    erster: self.zeige(verlauf),
                                    zweiter: self.zeige(b),
                                });
                            }
                            Typ::Zahl => {
                                t.bezuege.extend(tb.bezuege);
                                mit_bezug(lauf, t)
                            }
                        }
                    }
                }
            }
            Feldknoten::Erste { links, rechts, .. } => {
                let t = self.vereint((links, self.typ(links)?), (rechts, self.typ(rechts)?))?;
                match t.typ {
                    Typ::Verlauf(lauf) => mit_bezug(lauf, t),
                    Typ::Zahl => {
                        return Err(Typfehler::KeinVerlauf {
                            funktion: "first",
                            groesse: self.zeige(links),
                        });
                    }
                }
            }
            Feldknoten::Sprung { feld, an } => {
                let lauf = self.feld("jump", *feld)?;
                mit_bezug(lauf, self.stelle("jump", an)?)
            }
            // Wird vor dem Typprüfen in eine innere Größe abgesenkt.
            Feldknoten::Abtastung { .. } => Typbefund {
                typ: Typ::Zahl,
                bezuege: BTreeSet::new(),
            },
        })
    }
}

/// Ob ein Ausdruck einen Stellen- oder Kennwert enthält; gibt die Funktion und einen
/// Verlauf darin.
fn erster_kennwert<E: Ebene>(a: &Ausdruck<E>) -> Option<(&'static str, &Ausdruck<E>)> {
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => None,
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            erster_kennwert(x)
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => erster_kennwert(x).or_else(|| erster_kennwert(y)),
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => [links, rechts, dann, sonst]
            .into_iter()
            .find_map(|t| erster_kennwert(t)),
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Ableitung { .. } | Feldknoten::Abtastung { .. } => None,
            Feldknoten::Stelle { verlauf, .. } => Some(("stelle", verlauf)),
            Feldknoten::Kennwert { art, verlauf } => Some((art.name(), verlauf)),
            Feldknoten::Integral { verlauf, grenzen } => match grenzen {
                // Ein laufendes Integral ist selbst ein Verlauf; geprüft wird sein Inneres.
                Some((a, b)) => erster_kennwert(verlauf)
                    .or_else(|| erster_kennwert(a))
                    .or_else(|| erster_kennwert(b))
                    .or(Some(("integral", verlauf))),
                None => Some(("integral", verlauf)),
            },
            Feldknoten::Erste { links, .. } => Some(("first", links)),
            Feldknoten::Sprung { an, .. } => Some(("jump", an)),
        },
    }
}

/// Wie ein Block zu den Verläufen steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blockart<E: Ebene = Modellebene> {
    /// Kein Verlauf: ein gewöhnlicher Block.
    Gewoehnlich,
    /// Gilt für alle Stellen der Laufgröße: Gleichung, Fallblock oder Kennlinie mit einem
    /// Verlauf; als Ungleichung ein Nachweis für alle Stellen.
    Feldblock(LaufId<E>),
    /// Ein gewöhnlicher Block, der Verläufe dieser Laufgrößen über Stellenwerte,
    /// Kennwerte, Integrale, `first` oder `jump` liest: eine Bedingung an die Verläufe oder
    /// eine Zahl aus ihnen.
    Bezug(Vec<LaufId<E>>),
}

/// Bestimmt die Blockart und prüft die Typen eines Blockinhalts.
///
/// # Errors
/// [`Typfehler`] mit dem ersten Teil, der nicht passt.
pub(crate) fn blockart<E: Ebene>(
    inhalt: &Inhalt<E>,
    rolle: &dyn Fn(GroesseId<E>) -> Option<Feldrolle<E>>,
    name: &dyn Fn(GroesseId<E>) -> String,
) -> Result<Blockart<E>, Typfehler> {
    let mut formeln: Vec<&Ausdruck<E>> = Vec::new();
    match inhalt {
        Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } => {
            formeln.extend([links, rechts]);
        }
        Inhalt::Faelle(faelle) => {
            for fall in faelle.faelle() {
                formeln.extend([fall.links(), fall.rechts()]);
                for v in fall.bedingung().vergleiche() {
                    formeln.extend([&v.links, &v.rechts]);
                }
            }
        }
        Inhalt::Kennlinie(k) => {
            // `curve q over x`: der Verlauf `q` über seiner Laufgröße (oder einem Verlauf
            // derselben Laufgröße).
            return match (rolle(k.x()), rolle(k.y())) {
                (None, None) => Ok(Blockart::Gewoehnlich),
                (Some(rx), Some(Feldrolle::Feld(l))) if rx.lauf() == l => {
                    Ok(Blockart::Feldblock(l))
                }
                (_, Some(_)) => Err(Typfehler::Kennlinie {
                    groesse: name(k.y()),
                }),
                (Some(_), None) => Err(Typfehler::Kennlinie {
                    groesse: name(k.x()),
                }),
            };
        }
        Inhalt::Abhaengigkeit { .. }
        | Inhalt::Richtung { .. }
        | Inhalt::Staerke { .. }
        | Inhalt::Katalogspalte { .. } => {
            return match inhalt.ports().into_iter().find(|g| rolle(*g).is_some()) {
                Some(g) => Err(Typfehler::NurInFormeln { groesse: name(g) }),
                None => Ok(Blockart::Gewoehnlich),
            };
        }
    }
    let mut lauf: Option<LaufId<E>> = None;
    let mut bezuege = BTreeSet::new();
    let mut erste: Option<&Ausdruck<E>> = None;
    for formel in &formeln {
        let t = typ_von(formel, rolle, name)?;
        bezuege.extend(t.bezuege);
        if let Typ::Verlauf(l) = t.typ {
            match (lauf, erste) {
                (Some(alt), Some(vorher)) if alt != l => {
                    let pruefung = Pruefung { rolle, name };
                    return Err(Typfehler::ZweiLaeufe {
                        erster: pruefung.zeige(vorher),
                        zweiter: pruefung.zeige(formel),
                    });
                }
                _ => {
                    lauf = Some(l);
                    erste = Some(formel);
                }
            }
        }
    }
    match lauf {
        Some(l) => {
            // Für alle Stellen: Stellen- und Kennwerte darin kommen später.
            if let Some((funktion, verlauf)) = formeln.iter().find_map(|f| erster_kennwert(f)) {
                let pruefung = Pruefung { rolle, name };
                return Err(Typfehler::KennwertImVerlauf {
                    funktion,
                    groesse: pruefung.zeige(verlauf),
                });
            }
            Ok(Blockart::Feldblock(l))
        }
        None if bezuege.is_empty() => Ok(Blockart::Gewoehnlich),
        None => Ok(Blockart::Bezug(bezuege.into_iter().collect())),
    }
}

/// Höchste Ordnung, in der jeder Verlauf in einem Ausdruck steht (0: ohne Ableitung).
/// Teile in Stellenwerten, Kennwerten und laufenden Integralen zählen nicht.
fn ordnungen<E: Ebene>(a: &Ausdruck<E>, ziel: &mut HashMap<GroesseId<E>, u8>) {
    let mut setze = |g: GroesseId<E>, n: u8| {
        let eintrag = ziel.entry(g).or_insert(0);
        *eintrag = (*eintrag).max(n);
    };
    match a {
        Ausdruck::Zahl(_) | Ausdruck::Pi | Ausdruck::ZahlMitEinheit { .. } => {}
        Ausdruck::Groesse(g) => setze(*g, 0),
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            ordnungen(x, ziel);
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => {
            ordnungen(x, ziel);
            ordnungen(y, ziel);
        }
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => {
            for t in [links, rechts, dann, sonst] {
                ordnungen(t, ziel);
            }
        }
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Ableitung { feld, ordnung, .. } => setze(*feld, ordnung.get()),
            Feldknoten::Stelle { .. }
            | Feldknoten::Kennwert { .. }
            | Feldknoten::Integral { .. }
            | Feldknoten::Erste { .. }
            | Feldknoten::Sprung { .. }
            | Feldknoten::Abtastung { .. } => {}
        },
    }
}

/// Die Sprünge `jump(V, a)` in einem Ausdruck: der springende Verlauf.
fn spruenge<E: Ebene>(a: &Ausdruck<E>, ziel: &mut Vec<GroesseId<E>>) {
    if let Ausdruck::Feld(k) = a
        && let Feldknoten::Sprung { feld, .. } = &**k
    {
        ziel.push(*feld);
    }
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => {}
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            spruenge(x, ziel);
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => {
            spruenge(x, ziel);
            spruenge(y, ziel);
        }
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => {
            for t in [links, rechts, dann, sonst] {
                spruenge(t, ziel);
            }
        }
        Ausdruck::Feld(k) => {
            for t in k.teile() {
                spruenge(t, ziel);
            }
        }
    }
}

/// Ob ein Inhalt Verläufe an einzelnen Stellen liest (`w(L)`, `der(w)(0)`, `jump`): eine
/// Rand- oder Übergangsbedingung. Ein Block nur mit Kennwerten (`max`, `integral`, `first`)
/// legt dagegen eher eine Zahl aus dem Verlauf fest.
#[must_use]
pub fn liest_stellen<E: Ebene>(inhalt: &Inhalt<E>) -> bool {
    formeln(inhalt).into_iter().any(stellenwert)
}

fn stellenwert<E: Ebene>(a: &Ausdruck<E>) -> bool {
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => false,
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            stellenwert(x)
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => stellenwert(x) || stellenwert(y),
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => [links, rechts, dann, sonst]
            .into_iter()
            .any(|t| stellenwert(t)),
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Stelle { .. } | Feldknoten::Sprung { .. } => true,
            Feldknoten::Ableitung { .. }
            | Feldknoten::Kennwert { .. }
            | Feldknoten::Integral { .. }
            | Feldknoten::Erste { .. }
            | Feldknoten::Abtastung { .. } => k.teile().into_iter().any(|t| stellenwert(t)),
        },
    }
}

/// Die Verläufe, die ein Inhalt an einzelnen Stellen liest (`w(L)`, `der(w)(0)`,
/// `jump(V, a)`), ohne Doppelte in der Reihenfolge ihres ersten Auftretens: Für diese
/// Verläufe ist der Block eine Rand- oder Übergangsbedingung.
#[must_use]
pub fn stellenfelder<E: Ebene>(inhalt: &Inhalt<E>) -> Vec<GroesseId<E>> {
    let mut aus = Vec::new();
    for f in formeln(inhalt) {
        sammle_stellenfelder(f, &mut aus);
    }
    aus
}

fn sammle_stellenfelder<E: Ebene>(a: &Ausdruck<E>, aus: &mut Vec<GroesseId<E>>) {
    fn neu<E: Ebene>(aus: &mut Vec<GroesseId<E>>, g: GroesseId<E>) {
        if !aus.contains(&g) {
            aus.push(g);
        }
    }
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => {}
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            sammle_stellenfelder(x, aus);
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => {
            sammle_stellenfelder(x, aus);
            sammle_stellenfelder(y, aus);
        }
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => {
            for t in [links, rechts, dann, sonst] {
                sammle_stellenfelder(t, aus);
            }
        }
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Stelle { verlauf, an } => {
                for g in verlauf.groessen() {
                    neu(aus, g);
                }
                sammle_stellenfelder(an, aus);
            }
            Feldknoten::Sprung { feld, an } => {
                neu(aus, *feld);
                sammle_stellenfelder(an, aus);
            }
            Feldknoten::Ableitung { .. }
            | Feldknoten::Kennwert { .. }
            | Feldknoten::Integral { .. }
            | Feldknoten::Erste { .. }
            | Feldknoten::Abtastung { .. } => {
                for t in k.teile() {
                    sammle_stellenfelder(t, aus);
                }
            }
        },
    }
}

/// Die Formeln eines Inhalts (Gleichungsseiten und Bedingungen).
fn formeln<E: Ebene>(inhalt: &Inhalt<E>) -> Vec<&Ausdruck<E>> {
    match inhalt {
        Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } => {
            vec![links, rechts]
        }
        Inhalt::Faelle(faelle) => faelle
            .faelle()
            .iter()
            .flat_map(|fall| {
                [fall.links(), fall.rechts()].into_iter().chain(
                    fall.bedingung()
                        .vergleiche()
                        .iter()
                        .flat_map(|v| [&v.links, &v.rechts]),
                )
            })
            .collect(),
        Inhalt::Kennlinie(_)
        | Inhalt::Abhaengigkeit { .. }
        | Inhalt::Richtung { .. }
        | Inhalt::Staerke { .. }
        | Inhalt::Katalogspalte { .. } => Vec::new(),
    }
}

/// Warum ein Verlauf nicht gerechnet werden kann.
#[derive(Debug, Clone, PartialEq)]
pub enum Verlaufsgrund {
    /// Der Löser für Verläufe ist für diese Rechnung nicht zuständig: Ein Ausdruck über
    /// Verläufe kam an eine Stelle, die nur Zahlen rechnet.
    OhneLoeser,
    /// Etwas, das der Löser für Verläufe noch nicht kann (kommt mit M28).
    KommtSpaeter {
        /// Der Block.
        block: String,
        /// Was fehlt.
        was: Spaeter,
    },
    /// Eine Stelle (`w(a)`, `jump(V, a)`, Grenze eines Integrals) liegt außerhalb des
    /// Bereichs der Laufgröße, ein Sprung auf seinem Rand.
    StelleAusserhalb {
        /// Der Block.
        block: String,
        /// Die Stelle in SI.
        stelle: f64,
        /// Untere Grenze in SI.
        von: f64,
        /// Obere Grenze in SI.
        bis: f64,
    },
    /// Die Grenzen der Laufgröße sind nicht aufsteigend.
    BereichLeer {
        /// Die Laufgröße.
        lauf: String,
        /// Untere Grenze in SI.
        von: f64,
        /// Obere Grenze in SI.
        bis: f64,
    },
    /// Eine geteilte Laufgröße (`domain Time [s]`) hat keine Spanne: Die Frage gibt sie mit
    /// `span Time = 0..t_end`.
    OhneSpanne {
        /// Die Laufgröße.
        lauf: String,
    },
    /// `first(...)` trifft im ganzen Bereich nicht zu.
    NieErfuellt {
        /// Der Block.
        block: String,
    },
    /// Zwei Stellen, die zu Beginn zusammenfielen oder in einer Reihenfolge lagen, haben
    /// beim Lösen ihre Lage zueinander geändert.
    StellenVerschoben {
        /// Die Laufgröße.
        lauf: String,
    },
    /// Das Netz eines Verlaufs bräuchte mehr Intervalle als erlaubt, um die Zielgenauigkeit
    /// zu erreichen.
    Ungenau {
        /// Die Laufgröße.
        lauf: String,
        /// Erreichte geschätzte Genauigkeit (relativ).
        erreicht: f64,
        /// Zahl der Intervalle beim Abbruch.
        intervalle: usize,
    },
    /// Die Bedingungen an einer Stelle legen dieselben Werte doppelt fest (über die
    /// Gleichungen), andere Werte dort bleiben offen: etwa `x(0)` und `der(x, 2)(0)` für
    /// `m der(x, 2) + c x = 0`, die Geschwindigkeit am Anfang fehlt. Widersprechen sich die
    /// Werte, gibt es keine Lösung; passen sie zusammen, unendlich viele.
    BedingungenDoppelt(Box<DoppelteBedingungen>),
}

/// Was an einer Stelle doppelt und was offen ist ([`Verlaufsgrund::BedingungenDoppelt`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoppelteBedingungen {
    /// Die Laufgröße.
    pub lauf: String,
    /// Wo die Bedingungen stehen.
    pub stelle: Randstelle,
    /// Die Blöcke der Bedingungen, die zusammen zu viel festlegen.
    pub bedingungen: Vec<String>,
    /// Die Feldblöcke, über die ein Wert aus anderen folgt.
    pub ueber: Vec<String>,
    /// Werte an der Stelle, die eine Bedingung vorgibt, obwohl sie aus den übrigen
    /// folgen (etwa `ddx(0)`).
    pub abgeleitet: Vec<String>,
    /// Werte an der Stelle, die keine Bedingung festlegt (etwa `der(x)(0)`).
    pub offen: Vec<String>,
}

/// Wo Bedingungen an einen Verlauf stehen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Randstelle {
    /// Untere Grenze der Laufgröße.
    Anfang,
    /// Obere Grenze der Laufgröße.
    Ende,
    /// Eine Stelle dazwischen, wie geschrieben.
    Innen(String),
}

/// Zählt Namen auf: `„a“, „b“ und „c“` bzw. `"a", "b" and "c"`.
fn aufzaehlen(namen: &[String], anfuehren: bool) -> String {
    let de = matches!(wirknetz_sprache::jetzt(), wirknetz_sprache::Sprache::De);
    let teile: Vec<String> = namen
        .iter()
        .map(|n| match (anfuehren, de) {
            (false, _) => n.clone(),
            (true, true) => format!("„{n}“"),
            (true, false) => format!("\"{n}\""),
        })
        .collect();
    match teile.split_last() {
        None => String::new(),
        Some((letzter, [])) => letzter.clone(),
        Some((letzter, rest)) => {
            let und = if de { "und" } else { "and" };
            format!("{} {und} {letzter}", rest.join(", "))
        }
    }
}

/// Was der Löser für Verläufe noch nicht kann.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spaeter {
    /// `cases` mit einem Verlauf.
    Faelle,
    /// `curve … over x` mit einem Verlauf.
    Kennlinie,
    /// `integral(q, 0, x)` als Verlauf.
    LaufendesIntegral,
    /// Ein Stellen- oder Kennwert in einem anderen (etwa `max(w - w(L))`, `w(argmax(M))`).
    Verschachtelt,
    /// Eine Ableitung über der Ordnung der Gleichungen oder von einem Verlauf ohne
    /// Ableitung in den Gleichungen.
    HoehereAbleitung,
    /// `argmax`, `argmin` oder `first` als Bedingung, die den Verlauf oder eine Größe im
    /// selben Teil festlegt.
    OrtAlsBedingung,
    /// Eine Stelle, die erst nach dem Verlauf bekannt ist (`w(s) = 1[mm]`, `s` gesucht);
    /// `first(w >= 1[mm])` fragt das.
    StelleSpaeter,
    /// Eine Größe, von der eine Kennzahl abhängt, folgt erst nach dem Verlauf (`max(w/s)`,
    /// `s` gesucht).
    KennzahlMitUnbekannter,
}

impl fmt::Display for Spaeter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Faelle => schreibe!(
                f,
                "Fallunterscheidung über einen Verlauf",
                "cases over a field"
            ),
            Self::Kennlinie => {
                schreibe!(f, "Kennlinie über der Laufgröße", "curve over the domain")
            }
            Self::LaufendesIntegral => schreibe!(
                f,
                "laufendes Integral integral(q, a, x)",
                "running integral integral(q, a, x)"
            ),
            Self::Verschachtelt => schreibe!(
                f,
                "Stellen- oder Kennwert innerhalb eines anderen",
                "point value or characteristic inside another one"
            ),
            Self::HoehereAbleitung => schreibe!(
                f,
                "Ableitung über der Ordnung der Gleichungen",
                "derivative above the order of the equations"
            ),
            Self::OrtAlsBedingung => schreibe!(
                f,
                "argmax, argmin oder first als Bedingung an den Verlauf",
                "argmax, argmin or first as a condition on the field"
            ),
            Self::StelleSpaeter => schreibe!(
                f,
                "Stelle, die erst aus dem Verlauf folgt (dafür gibt es first(...))",
                "a position that only follows from the field (use first(...))"
            ),
            Self::KennzahlMitUnbekannter => schreibe!(
                f,
                "Kennzahl über eine Größe, die erst danach bestimmt wird",
                "characteristic over a quantity that is determined only afterwards"
            ),
        }
    }
}

impl fmt::Display for Verlaufsgrund {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OhneLoeser => schreibe!(
                f,
                "Verläufe über einer Laufgröße rechnet hier noch nichts",
                "fields over a domain are not calculated here yet"
            ),
            Self::KommtSpaeter { block, was } => schreibe!(
                f,
                "Block \"{block}\": {was} kann der Löser für Verläufe noch nicht (kommt später)",
                "block \"{block}\": the field solver cannot do {was} yet (coming later)"
            ),
            Self::StelleAusserhalb {
                block,
                stelle,
                von,
                bis,
            } => schreibe!(
                f,
                "Block \"{block}\": die Stelle {stelle} liegt nicht im Bereich {von}..{bis} (ein Sprung braucht eine Stelle innen)",
                "block \"{block}\": the position {stelle} is not inside the range {von}..{bis} (a jump needs an inner position)"
            ),
            Self::BereichLeer { lauf, von, bis } => schreibe!(
                f,
                "der Bereich von {lauf} ist leer: {von}..{bis}",
                "the range of {lauf} is empty: {von}..{bis}"
            ),
            Self::OhneSpanne { lauf } => schreibe!(
                f,
                "{lauf} braucht eine Spanne: in der Frage span {lauf} = 0..t_end",
                "{lauf} needs a span: in the question span {lauf} = 0..t_end"
            ),
            Self::NieErfuellt { block } => schreibe!(
                f,
                "Block \"{block}\": die Bedingung in first(...) gilt nirgends im Bereich",
                "block \"{block}\": the condition in first(...) holds nowhere in the range"
            ),
            Self::StellenVerschoben { lauf } => schreibe!(
                f,
                "Stellen über {lauf} haben beim Lösen ihre Reihenfolge geändert",
                "positions over {lauf} changed their order while solving"
            ),
            Self::Ungenau {
                lauf,
                erreicht,
                intervalle,
            } => schreibe!(
                f,
                "der Verlauf über {lauf} erreicht mit {intervalle} Intervallen nur die relative Genauigkeit {erreicht:.1e} (Ziel 1e-8)",
                "the field over {lauf} only reaches a relative accuracy of {erreicht:.1e} with {intervalle} intervals (target 1e-8)"
            ),
            Self::BedingungenDoppelt(d) => d.fmt(f),
        }
    }
}

impl fmt::Display for DoppelteBedingungen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let DoppelteBedingungen {
            lauf,
            stelle,
            bedingungen,
            ueber,
            abgeleitet,
            offen,
        } = self;
        let wo = match stelle {
            Randstelle::Anfang => {
                formatiere!("am Anfang von {lauf}", "at the start of {lauf}")
            }
            Randstelle::Ende => formatiere!("am Ende von {lauf}", "at the end of {lauf}"),
            Randstelle::Innen(a) => formatiere!("bei {lauf} = {a}", "at {lauf} = {a}"),
        };
        let eine = bedingungen.len() == 1;
        let bedingungen = aufzaehlen(bedingungen, true);
        let offen = aufzaehlen(offen, false);
        let a = aufzaehlen(abgeleitet, false);
        if eine {
            schreibe!(
                f,
                "{wo} legt {bedingungen} einen Wert fest, den die Gleichungen schon bestimmen",
                "{wo}, {bedingungen} fixes a value the equations already determine"
            )?;
        } else {
            schreibe!(
                f,
                "{wo} legen {bedingungen} dieselben Werte doppelt fest",
                "{wo}, {bedingungen} fix the same values twice"
            )?;
        }
        if !a.is_empty() {
            let u = aufzaehlen(ueber, true);
            schreibe!(
                f,
                ": {a} folgt über {u} schon aus den übrigen Werten",
                ": {a} already follows from the other values through {u}"
            )?;
        }
        if !offen.is_empty() {
            schreibe!(
                f,
                ", dafür legt nichts {offen} fest",
                ", while nothing fixes {offen}"
            )?;
        }
        match (offen.is_empty(), a.is_empty()) {
            (false, false) => {
                schreibe!(
                    f,
                    ". Gib {offen} vor statt {a}",
                    ". Give {offen} instead of {a}"
                )
            }
            (false, true) => schreibe!(
                f,
                ". Gib {offen} vor statt einer dieser Bedingungen",
                ". Give {offen} instead of one of these conditions"
            ),
            (true, false) => schreibe!(
                f,
                ". Gib statt {a} einen Wert vor, der nicht daraus folgt",
                ". Instead of {a}, give a value that does not follow from them"
            ),
            (true, true) => schreibe!(
                f,
                ". Gib statt einer dieser Bedingungen einen anderen Wert vor",
                ". Give another value instead of one of these conditions"
            ),
        }
    }
}
