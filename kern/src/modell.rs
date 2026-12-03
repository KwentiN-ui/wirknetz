//! Datenmodell (Kern v5, Teilmenge): Größen, Blöcke, Punkte und Datenreihen.
//!
//! Ein [`Modell`] entsteht nur über den [`ModellBauer`] (oder den Leser in
//! [`crate::lesen`], der ihn benutzt). Der Bauer prüft jeden Eintrag beim Anlegen.
//! Ein fertiges Modell hat daher nur gültige Kennungen, eindeutige Namen,
//! keine leeren Blöcke, geordnete Bereiche und Punkte nur mit angelegten Größen.
//! Datenreihen haben nur angelegte, verschiedene Spalten, Zeilen mit genau einem Wert
//! je Spalte und nur positive, endliche Werte und Unschärfen.

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::ausdruck::Ausdruck;
use crate::fall::Faelle;
use crate::id::{BlockId, DatenreiheId, GroesseId, Kennung, TeilId, TypVec};
use crate::kennlinie::Kennlinie;

/// Art einer Größe. Ohne Art folgt die Größe aus dem Modell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// Wir legen den Wert fest.
    Waehlbar,
    /// Muss für alle Werte des Bereichs gelten (Lastfälle, Betriebsbereich).
    Abzudecken,
    /// Ohne unseren Einfluss (Verschleiß, Toleranz).
    Unsicher,
}

/// Wertart einer Größe: ob sie nur positive Werte hat oder auch null und negative.
///
/// Eine Größe ist [`Wertart::MitVorzeichen`] genau dann, wenn ihr Bereich eine untere
/// Grenze von null oder darunter hat; ohne Bereich ist sie [`Wertart::Positiv`]. Der Löser
/// rechnet positive Größen in `ln x`, Größen mit Vorzeichen in `x` bezogen auf die Breite
/// ihres Bereichs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wertart {
    /// Nur positive Werte (der Normalfall).
    Positiv,
    /// Auch null und negative Werte; der Bereich gibt den Maßstab.
    MitVorzeichen,
}

/// Geschlossener Bereich mit endlichen Grenzen. Mit positiver unterer Grenze gilt
/// `untere <= obere` (Wertart positiv), sonst `untere < obere` (Wertart mit Vorzeichen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bereich {
    untere: f64,
    obere: f64,
}

impl Bereich {
    /// Prüft und legt einen Bereich an.
    ///
    /// # Errors
    /// [`ModellFehler::BereichVerkehrt`], wenn `untere > obere` oder, bei einer unteren
    /// Grenze von null oder darunter, `untere == obere` (der Bereich gäbe keinen Maßstab),
    /// [`ModellFehler::NichtEndlich`], wenn eine Grenze nicht endlich ist.
    pub fn neu(untere: f64, obere: f64) -> Result<Self, ModellFehler> {
        if !untere.is_finite() || !obere.is_finite() {
            return Err(ModellFehler::NichtEndlich);
        }
        if untere > obere || (untere <= 0.0 && untere >= obere) {
            return Err(ModellFehler::BereichVerkehrt { untere, obere });
        }
        Ok(Self { untere, obere })
    }

    /// Wertart der Größen mit diesem Bereich.
    #[must_use]
    pub fn wertart(&self) -> Wertart {
        if self.untere > 0.0 {
            Wertart::Positiv
        } else {
            Wertart::MitVorzeichen
        }
    }

    /// Breite `obere - untere`.
    #[must_use]
    pub fn breite(&self) -> f64 {
        self.obere - self.untere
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

    /// Mitte im Maß der Wertart: geometrisches Mittel der Grenzen für positive Größen,
    /// arithmetisches für Größen mit Vorzeichen.
    #[must_use]
    pub fn mitte(&self) -> f64 {
        match self.wertart() {
            Wertart::Positiv => (self.untere * self.obere).sqrt(),
            Wertart::MitVorzeichen => 0.5 * (self.untere + self.obere),
        }
    }

    /// `true`, wenn der Wert im Bereich liegt (Grenzen eingeschlossen).
    #[must_use]
    pub fn enthaelt(&self, wert: f64) -> bool {
        (self.untere..=self.obere).contains(&wert)
    }
}

/// Welcher Rand eines Bereichs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rand {
    /// Untere Grenze.
    Unten,
    /// Obere Grenze.
    Oben,
}

/// Eine Größe des Modells.
#[derive(Debug, Clone, PartialEq)]
pub struct Groesse {
    name: String,
    einheit: String,
    art: Option<Art>,
    bereich: Option<Bereich>,
    beschreibung: Option<String>,
}

impl Groesse {
    /// Neue Größe mit Name und Einheit, ohne Art, Bereich und Beschreibung.
    #[must_use]
    pub fn neu(name: impl Into<String>, einheit: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            einheit: einheit.into(),
            art: None,
            bereich: None,
            beschreibung: None,
        }
    }

    /// Setzt die Art.
    #[must_use]
    pub fn mit_art(mut self, art: Art) -> Self {
        self.art = Some(art);
        self
    }

    /// Setzt den Bereich.
    #[must_use]
    pub fn mit_bereich(mut self, bereich: Bereich) -> Self {
        self.bereich = Some(bereich);
        self
    }

    /// Setzt die Beschreibung.
    #[must_use]
    pub fn mit_beschreibung(mut self, beschreibung: impl Into<String>) -> Self {
        self.beschreibung = Some(beschreibung.into());
        self
    }

    /// Name, im Modell eindeutig. In einem Teil der volle Pfad, etwa `s1.z1`; Pfad und
    /// Name im Baustein einzeln gibt [`Modell::herkunft`].
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Dieselbe Größe unter anderem Namen (Verwendung in einem Teil).
    pub(crate) fn umbenannt(&self, name: String) -> Self {
        Self {
            name,
            ..self.clone()
        }
    }

    /// Setzt den Bereich auf einen schon geprüften Wert.
    pub(crate) fn setze_bereich(&mut self, bereich: Bereich) {
        self.bereich = Some(bereich);
    }

    /// Einheit als Text (noch ohne Dimensionsprüfung).
    #[must_use]
    pub fn einheit(&self) -> &str {
        &self.einheit
    }

    /// Art, falls angegeben.
    #[must_use]
    pub fn art(&self) -> Option<Art> {
        self.art
    }

    /// Bereich, falls angegeben.
    #[must_use]
    pub fn bereich(&self) -> Option<Bereich> {
        self.bereich
    }

    /// Wertart: mit Vorzeichen genau dann, wenn der Bereich eine untere Grenze von null
    /// oder darunter hat.
    #[must_use]
    pub fn wertart(&self) -> Wertart {
        self.bereich.map_or(Wertart::Positiv, |b| b.wertart())
    }

    /// Beschreibung, falls angegeben.
    #[must_use]
    pub fn beschreibung(&self) -> Option<&str> {
        self.beschreibung.as_deref()
    }
}

/// Ein Port eines Stärke-Blocks: Größe mit Exponent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaerkePort {
    /// Die Größe.
    pub groesse: GroesseId,
    /// Ihr Exponent in `Summe Exponent * d ln x = 0`.
    pub exponent: f64,
}

/// Wie genau ein Block einen Zusammenhang kennt, vom schwächsten zum stärksten Wissen.
/// Die Reihenfolge der Varianten ist die Ordnung: Eine Antwort ist nie genauer als ihr
/// schwächster Block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Wissensform {
    /// Die Größen hängen zusammen, mehr ist nicht bekannt (`abhaengig`).
    Abhaengigkeit,
    /// Bekannt ist, welche Größen gleich- und welche gegenläufig wirken (`waage`).
    Richtung,
    /// Bekannt sind die Exponenten eines Potenzgesetzes um einen Bezugspunkt (`staerke`).
    Staerke,
    /// Der volle Verlauf: Gleichung, Ungleichung, Fallblock oder Kennlinie.
    Verlauf,
}

impl fmt::Display for Wissensform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Abhaengigkeit => "Abhängigkeit",
            Self::Richtung => "Richtung",
            Self::Staerke => "Stärke",
            Self::Verlauf => "Verlauf",
        })
    }
}

/// Der Inhalt eines Blocks, genau eine Wissensform.
#[derive(Debug, Clone, PartialEq)]
pub enum Inhalt {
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
    /// Summe Exponent mal d ln x = 0.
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
    /// Fallblock: geordnete Fälle, es gilt der erste zutreffende (siehe [`crate::fall`]).
    Faelle(Faelle),
    /// Kennlinie aus Stützpunkten (siehe [`crate::kennlinie`]).
    Kennlinie(Kennlinie),
}

impl Inhalt {
    /// Die Wissensform des Inhalts.
    #[must_use]
    pub fn wissensform(&self) -> Wissensform {
        match self {
            Self::Abhaengigkeit { .. } => Wissensform::Abhaengigkeit,
            Self::Richtung { .. } => Wissensform::Richtung,
            Self::Staerke { .. } => Wissensform::Staerke,
            Self::Gleichung { .. }
            | Self::Ungleichung { .. }
            | Self::Faelle(_)
            | Self::Kennlinie(_) => Wissensform::Verlauf,
        }
    }

    /// Derselbe Inhalt mit anderen Kennungen; `None`, wenn `neu` eine Größe nicht kennt.
    pub(crate) fn umbenannt(&self, neu: &impl Fn(GroesseId) -> Option<GroesseId>) -> Option<Self> {
        let liste = |l: &[GroesseId]| l.iter().map(|g| neu(*g)).collect::<Option<Vec<_>>>();
        Some(match self {
            Self::Abhaengigkeit { ports } => Self::Abhaengigkeit {
                ports: liste(ports)?,
            },
            Self::Richtung { links, rechts } => Self::Richtung {
                links: liste(links)?,
                rechts: liste(rechts)?,
            },
            Self::Staerke { ports } => Self::Staerke {
                ports: ports
                    .iter()
                    .map(|p| {
                        Some(StaerkePort {
                            groesse: neu(p.groesse)?,
                            exponent: p.exponent,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?,
            },
            Self::Gleichung { links, rechts } => Self::Gleichung {
                links: links.umbenannt(neu)?,
                rechts: rechts.umbenannt(neu)?,
            },
            Self::Ungleichung { links, rechts } => Self::Ungleichung {
                links: links.umbenannt(neu)?,
                rechts: rechts.umbenannt(neu)?,
            },
            Self::Faelle(faelle) => Self::Faelle(faelle.umbenannt(neu)?),
            Self::Kennlinie(kennlinie) => Self::Kennlinie(kennlinie.umbenannt(neu)?),
        })
    }

    /// Alle Größen des Inhalts in der Reihenfolge des Auftretens, mit Doppelten.
    fn alle_ports(&self) -> Vec<GroesseId> {
        match self {
            Self::Abhaengigkeit { ports } => ports.clone(),
            Self::Richtung { links, rechts } => links.iter().chain(rechts).copied().collect(),
            Self::Staerke { ports } => ports.iter().map(|p| p.groesse).collect(),
            Self::Gleichung { links, rechts } | Self::Ungleichung { links, rechts } => {
                let mut menge = BTreeSet::new();
                links.sammle(&mut menge);
                rechts.sammle(&mut menge);
                menge.into_iter().collect()
            }
            Self::Faelle(faelle) => faelle.groessen(),
            Self::Kennlinie(kennlinie) => vec![kennlinie.y(), kennlinie.x()],
        }
    }

    /// Die Ports des Inhalts, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn ports(&self) -> Vec<GroesseId> {
        let mut ports = self.alle_ports();
        ports.sort_unstable();
        ports.dedup();
        ports
    }
}

/// Ein Block des Modells: ein Name und genau ein Inhalt. Die Ports folgen aus dem Inhalt.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    name: String,
    inhalt: Inhalt,
}

impl Block {
    /// Name, im Modell eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Inhalt des Blocks.
    #[must_use]
    pub fn inhalt(&self) -> &Inhalt {
        &self.inhalt
    }

    /// Ports des Blocks, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn ports(&self) -> Vec<GroesseId> {
        self.inhalt.ports()
    }

    /// Wissensform des Blocks.
    #[must_use]
    pub fn wissensform(&self) -> Wissensform {
        self.inhalt.wissensform()
    }
}

/// Ein benannter Satz von Werten für einige Größen.
#[derive(Debug, Clone, PartialEq)]
pub struct Punkt {
    name: String,
    werte: Vec<(GroesseId, f64)>,
}

impl Punkt {
    /// Name, im Modell eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Werte des Punkts in der Reihenfolge der Angabe, jede Größe höchstens einmal, alle endlich.
    #[must_use]
    pub fn werte(&self) -> &[(GroesseId, f64)] {
        &self.werte
    }

    /// Wert einer Größe in diesem Punkt.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.werte
            .iter()
            .find(|(g, _)| *g == groesse)
            .map(|(_, w)| *w)
    }
}

/// Ein Wert einer Datenreihe, wahlweise mit eigener Unschärfe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zelle {
    wert: f64,
    unschaerfe: Option<f64>,
}

impl Zelle {
    /// Zelle mit Wert und wahlweise eigener Unschärfe (absolute halbe Breite).
    /// Geprüft wird beim Anlegen der Zeile im [`ModellBauer`].
    #[must_use]
    pub fn neu(wert: f64, unschaerfe: Option<f64>) -> Self {
        Self { wert, unschaerfe }
    }

    /// Der Wert, positiv und endlich.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Die eigene Unschärfe der Zelle, ohne die der Spalte.
    #[must_use]
    pub fn eigene_unschaerfe(&self) -> Option<f64> {
        self.unschaerfe
    }
}

/// Eine Datenreihe: Spalten (Größen des Modells) und Zeilen mit je einem Wert pro Spalte.
#[derive(Debug, Clone, PartialEq)]
pub struct Datenreihe {
    name: String,
    spalten: Vec<GroesseId>,
    unschaerfe: Vec<Option<f64>>,
    unschaerfe_gesetzt: bool,
    zellen: Vec<Zelle>,
}

impl Datenreihe {
    /// Name, im Modell eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Spalten, jede Größe höchstens einmal, mindestens eine.
    #[must_use]
    pub fn spalten(&self) -> &[GroesseId] {
        &self.spalten
    }

    /// Unschärfe je Spalte (absolute halbe Breite), `None` ohne Angabe.
    #[must_use]
    pub fn spalten_unschaerfe(&self) -> &[Option<f64>] {
        &self.unschaerfe
    }

    /// Stelle der Spalte einer Größe.
    #[must_use]
    pub fn spalte(&self, groesse: GroesseId) -> Option<usize> {
        self.spalten.iter().position(|g| *g == groesse)
    }

    /// Anzahl der Zeilen.
    #[must_use]
    pub fn zeilenzahl(&self) -> usize {
        self.zellen.len() / self.spalten.len().max(1)
    }

    /// Die Zeilen in der Reihenfolge der Angabe, jede mit genau einer Zelle je Spalte.
    #[must_use]
    pub fn zeilen(&self) -> impl ExactSizeIterator<Item = &[Zelle]> {
        self.zellen.chunks_exact(self.spalten.len().max(1))
    }

    /// Wirksame Unschärfe einer Zelle in der Spalte an Stelle `spalte`:
    /// ihre eigene, sonst die der Spalte.
    #[must_use]
    pub fn unschaerfe(&self, spalte: usize, zelle: &Zelle) -> Option<f64> {
        zelle
            .unschaerfe
            .or_else(|| self.unschaerfe.get(spalte).copied().flatten())
    }
}

/// Fehler beim Aufbau eines Modells.
#[derive(Debug, Clone, PartialEq)]
pub enum ModellFehler {
    /// Ein Name ist leer oder enthält unerlaubte Zeichen.
    UngueltigerName {
        /// Der Name.
        name: String,
    },
    /// Ein Name enthält ein kombinierendes Zeichen (U+0300 bis U+036F), etwa `u` mit
    /// nachgestelltem Trema statt `ü`.
    ZusammengesetztesZeichen {
        /// Der Name.
        name: String,
    },
    /// Der Name ist in Formeln eine Konstante (`pi`, `π`) und kann keine Größe benennen.
    ReservierterName {
        /// Der Name.
        name: String,
    },
    /// Eine Größe dieses Namens ist schon angelegt.
    DoppelteGroesse {
        /// Der Name.
        name: String,
    },
    /// Ein Block dieses Namens ist schon angelegt.
    DoppelterBlock {
        /// Der Name.
        name: String,
    },
    /// Ein Punkt dieses Namens ist schon angelegt.
    DoppelterPunkt {
        /// Der Name.
        name: String,
    },
    /// Eine Kennung gehört nicht zu diesem Modell.
    FremdeKennung {
        /// Die Kennung.
        groesse: GroesseId,
    },
    /// Ein Block hat keine Größe.
    LeererBlock {
        /// Name des Blocks.
        name: String,
    },
    /// Eine Größe steht in einem Block mehrfach in den Ports.
    DoppelterPort {
        /// Name des Blocks.
        block: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Ein Bereich hat die untere Grenze über der oberen.
    BereichVerkehrt {
        /// Untere Grenze.
        untere: f64,
        /// Obere Grenze.
        obere: f64,
    },
    /// Eine Zahl ist nicht endlich.
    NichtEndlich,
    /// Ein Punkt nennt dieselbe Größe mehrfach.
    DoppelterPunktwert {
        /// Name des Punkts.
        punkt: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Mehr Einträge, als eine Kennung fassen kann.
    ZuVieleEintraege,
    /// Eine Datenreihe dieses Namens ist schon angelegt.
    DoppelteDatenreihe {
        /// Der Name.
        name: String,
    },
    /// Eine Datenreihe hat keine Spalte.
    DatenreiheOhneSpalte {
        /// Name der Datenreihe.
        name: String,
    },
    /// Eine Datenreihe nennt eine Größe mehrfach als Spalte.
    DoppelteSpalte {
        /// Name der Datenreihe.
        reihe: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Eine Kennung einer Datenreihe gehört nicht zu diesem Modell.
    FremdeDatenreihe {
        /// Die Kennung.
        reihe: DatenreiheId,
    },
    /// Eine Zeile oder Unschärfe-Angabe hat nicht so viele Werte, wie die Reihe Spalten hat.
    FalscheWertezahl {
        /// Name der Datenreihe.
        reihe: String,
        /// Zahl der Spalten.
        erwartet: usize,
        /// Zahl der Werte.
        gefunden: usize,
    },
    /// Ein Wert oder eine Unschärfe einer Datenreihe ist null oder negativ.
    DatenNichtPositiv {
        /// Name der Datenreihe.
        reihe: String,
        /// Der Wert.
        wert: f64,
    },
    /// Eine Datenreihe hat schon eine Unschärfe je Spalte.
    DoppelteUnschaerfe {
        /// Name der Datenreihe.
        reihe: String,
    },
    /// Ein Stärke-Block enthält eine Größe mit Vorzeichen; ein Potenzgesetz verbindet nur
    /// positive Größen.
    StaerkeMitVorzeichen {
        /// Name des Blocks.
        block: String,
        /// Name der Größe.
        groesse: String,
    },
}

impl fmt::Display for ModellFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZusammengesetztesZeichen { name } => write!(
                f,
                "\"{name}\" enthält ein kombinierendes Zeichen; bitte das fertige Zeichen verwenden (etwa ü statt u mit Trema)"
            ),
            Self::UngueltigerName { name } => write!(
                f,
                "\"{name}\" ist kein gültiger Name (Buchstaben, Ziffern, Unterstrich, beginnend mit Buchstabe)"
            ),
            Self::ReservierterName { name } => write!(
                f,
                "\"{name}\" ist in Formeln eine Konstante und kann keine Größe benennen"
            ),
            Self::DoppelteGroesse { name } => write!(f, "Größe \"{name}\" ist doppelt angelegt"),
            Self::DoppelterBlock { name } => write!(f, "Block \"{name}\" ist doppelt angelegt"),
            Self::DoppelterPunkt { name } => write!(f, "Punkt \"{name}\" ist doppelt angelegt"),
            Self::FremdeKennung { groesse } => {
                write!(f, "Kennung {groesse:?} gehört nicht zu diesem Modell")
            }
            Self::LeererBlock { name } => write!(f, "Block \"{name}\" hat keine Größe"),
            Self::DoppelterPort { block, groesse } => {
                write!(f, "Block \"{block}\" nennt Größe \"{groesse}\" mehrfach")
            }
            Self::BereichVerkehrt { untere, obere } => {
                write!(
                    f,
                    "Bereich {untere}..{obere}: untere Grenze liegt über der oberen"
                )
            }
            Self::NichtEndlich => write!(f, "Zahl ist nicht endlich"),
            Self::DoppelterPunktwert { punkt, groesse } => {
                write!(f, "Punkt \"{punkt}\" nennt Größe \"{groesse}\" mehrfach")
            }
            Self::ZuVieleEintraege => write!(f, "zu viele Einträge für eine Kennung"),
            Self::DoppelteDatenreihe { name } => {
                write!(f, "Datenreihe \"{name}\" ist doppelt angelegt")
            }
            Self::DatenreiheOhneSpalte { name } => {
                write!(f, "Datenreihe \"{name}\" hat keine Spalte")
            }
            Self::DoppelteSpalte { reihe, groesse } => write!(
                f,
                "Datenreihe \"{reihe}\" nennt Größe \"{groesse}\" mehrfach als Spalte"
            ),
            Self::FremdeDatenreihe { reihe } => {
                write!(f, "Kennung {reihe:?} gehört nicht zu diesem Modell")
            }
            Self::FalscheWertezahl {
                reihe,
                erwartet,
                gefunden,
            } => write!(
                f,
                "Datenreihe \"{reihe}\" hat {erwartet} Spalten, angegeben sind {gefunden} Werte"
            ),
            Self::DatenNichtPositiv { reihe, wert } => write!(
                f,
                "Datenreihe \"{reihe}\": {wert} ist nicht positiv, Werte und Unschärfen müssen über null liegen"
            ),
            Self::DoppelteUnschaerfe { reihe } => write!(
                f,
                "Datenreihe \"{reihe}\" hat ihre Unschärfe je Spalte schon"
            ),
            Self::StaerkeMitVorzeichen { block, groesse } => write!(
                f,
                "Block \"{block}\": Größe \"{groesse}\" hat ein Vorzeichen, eine Stärke verbindet nur positive Größen"
            ),
        }
    }
}

impl Error for ModellFehler {}

pub use crate::ausdruck::{DOPPELGAENGER, KONSTANTEN, ist_groessenname};
use crate::ausdruck::{gefaltet, kombinierendes_zeichen};

/// Prüft den Namen eines Blocks, Punkts oder einer Datenreihe: nicht leer, ohne
/// kombinierende Zeichen. Leerzeichen und andere Zeichen sind erlaubt.
fn pruefe_name(name: &str) -> Result<(), ModellFehler> {
    if name.is_empty() {
        return Err(ModellFehler::UngueltigerName {
            name: name.to_owned(),
        });
    }
    if kombinierendes_zeichen(name).is_some() {
        return Err(ModellFehler::ZusammengesetztesZeichen {
            name: name.to_owned(),
        });
    }
    Ok(())
}

/// Prüft den Namen einer Größe, die keinem Teil angehört, und gibt ihn gefaltet zurück.
pub(crate) fn pruefe_groessenname(name: &str) -> Result<Cow<'_, str>, ModellFehler> {
    let name = gefaltet(name);
    if kombinierendes_zeichen(&name).is_some() {
        return Err(ModellFehler::ZusammengesetztesZeichen {
            name: name.into_owned(),
        });
    }
    if !ist_groessenname(&name) {
        return Err(ModellFehler::UngueltigerName {
            name: name.into_owned(),
        });
    }
    if KONSTANTEN.contains(&name.as_ref()) {
        return Err(ModellFehler::ReservierterName {
            name: name.into_owned(),
        });
    }
    Ok(name)
}

/// Prüft den Namen eines Blocks und gibt ihn gefaltet zurück.
pub(crate) fn pruefe_blockname(name: &str) -> Result<String, ModellFehler> {
    let name = gefaltet(name.trim()).into_owned();
    pruefe_name(&name)?;
    Ok(name)
}

/// Prüft den Inhalt eines Blocks: mindestens eine Größe, keine doppelt, endliche Exponenten.
/// `name_von` gibt den Namen einer Größe für die Meldung, `None` bei fremder Kennung.
pub(crate) fn pruefe_inhalt<'a>(
    block: &str,
    inhalt: &Inhalt,
    name_von: &dyn Fn(GroesseId) -> Option<&'a str>,
) -> Result<(), ModellFehler> {
    let alle = inhalt.alle_ports();
    if alle.is_empty() {
        return Err(ModellFehler::LeererBlock {
            name: block.to_owned(),
        });
    }
    let mut gesehen = BTreeSet::new();
    for groesse in alle {
        let name = name_von(groesse).ok_or(ModellFehler::FremdeKennung { groesse })?;
        if !gesehen.insert(groesse) {
            return Err(ModellFehler::DoppelterPort {
                block: block.to_owned(),
                groesse: name.to_owned(),
            });
        }
    }
    if let Inhalt::Staerke { ports } = inhalt
        && ports.iter().any(|p| !p.exponent.is_finite())
    {
        return Err(ModellFehler::NichtEndlich);
    }
    Ok(())
}

/// Prüft, dass ein Stärke-Block nur positive Größen verbindet. `groesse_von` gibt die
/// Größe zur Kennung; fremde Kennungen prüft [`pruefe_inhalt`].
pub(crate) fn pruefe_staerke<'a>(
    block: &str,
    inhalt: &Inhalt,
    groesse_von: &dyn Fn(GroesseId) -> Option<&'a Groesse>,
) -> Result<(), ModellFehler> {
    let Inhalt::Staerke { ports } = inhalt else {
        return Ok(());
    };
    for port in ports {
        if let Some(groesse) = groesse_von(port.groesse)
            && groesse.wertart() == Wertart::MitVorzeichen
        {
            return Err(ModellFehler::StaerkeMitVorzeichen {
                block: block.to_owned(),
                groesse: groesse.name().to_owned(),
            });
        }
    }
    Ok(())
}

/// `praefix.name` ohne den Umweg über `format!`.
fn pfadname(praefix: &str, name: &str) -> String {
    let mut pfad = String::with_capacity(praefix.len() + 1 + name.len());
    pfad.push_str(praefix);
    pfad.push('.');
    pfad.push_str(name);
    pfad
}

/// Ursprung eines Eintrags in einem Teil: das innerste Teil und der Name im Baustein.
/// Einträge direkt im Modell haben keinen.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ursprung {
    teil: TeilId,
    name: Arc<str>,
}

/// Woher eine Größe oder ein Block stammt: der Pfad der Teile von außen nach innen und der
/// Name im Baustein. Ohne Teil ist der Pfad leer und der Name der Name im Modell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Herkunft<'m> {
    pfad: &'m [TeilId],
    name: &'m str,
}

impl<'m> Herkunft<'m> {
    /// Teile von außen nach innen; leer, wenn der Eintrag direkt im Modell steht.
    #[must_use]
    pub fn pfad(&self) -> &'m [TeilId] {
        self.pfad
    }

    /// Das innerste Teil, `None` direkt im Modell.
    #[must_use]
    pub fn teil(&self) -> Option<TeilId> {
        self.pfad.last().copied()
    }

    /// Name im Baustein (ohne Pfad).
    #[must_use]
    pub fn name(&self) -> &'m str {
        self.name
    }
}

/// Eine Verwendung eines Bausteins im Modell, ein Knoten im Baum der Teile.
#[derive(Debug, Clone, PartialEq)]
pub struct TeilKnoten {
    name: String,
    baustein: Arc<str>,
    pfad: Vec<TeilId>,
    kinder: Vec<TeilId>,
    groessen: Vec<GroesseId>,
    bloecke: Vec<BlockId>,
    gleichgesetzt: Vec<(Arc<str>, GroesseId)>,
}

impl TeilKnoten {
    /// Name des Teils in seinem Sichtbereich, etwa `s1`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Name des Bausteins, den das Teil verwendet.
    #[must_use]
    pub fn baustein(&self) -> &str {
        &self.baustein
    }

    /// Teile von außen nach innen bis einschließlich dieses.
    #[must_use]
    pub fn pfad(&self) -> &[TeilId] {
        &self.pfad
    }

    /// Das umgebende Teil, `None` direkt im Modell.
    #[must_use]
    pub fn eltern(&self) -> Option<TeilId> {
        self.pfad.iter().rev().nth(1).copied()
    }

    /// Teile in diesem Teil, in der Reihenfolge der Datei.
    #[must_use]
    pub fn kinder(&self) -> &[TeilId] {
        &self.kinder
    }

    /// Größen, die das Teil selbst anlegt (ohne die seiner Kinder und ohne gleichgesetzte).
    #[must_use]
    pub fn groessen(&self) -> &[GroesseId] {
        &self.groessen
    }

    /// Blöcke des Teils selbst (ohne die seiner Kinder).
    #[must_use]
    pub fn bloecke(&self) -> &[BlockId] {
        &self.bloecke
    }

    /// Gleichgesetzte Größen: Name im Baustein und die Größe außerhalb, die sie ist.
    #[must_use]
    pub fn gleichgesetzt(&self) -> impl ExactSizeIterator<Item = (&str, GroesseId)> + '_ {
        self.gleichgesetzt.iter().map(|(n, id)| (n.as_ref(), *id))
    }
}

/// Ein gelesener Baustein, bereit zum Einsetzen: sein Netz als kleines Modell mit eigenen
/// Kennungen und je Größe und Block das innerste Teil und der Name im Baustein, einmal
/// angelegt und von allen Teilen geteilt.
#[derive(Debug)]
pub(crate) struct Vorlage {
    name: Arc<str>,
    modell: Modell,
    groessen: Vec<(Option<TeilId>, Arc<str>)>,
    bloecke: Vec<(Option<TeilId>, Arc<str>)>,
}

impl Vorlage {
    /// Vorlage aus dem gelesenen Netz des Bausteins `name`.
    pub(crate) fn neu(name: &str, modell: Modell) -> Self {
        let eintrag = |u: &Option<Ursprung>, eigen: &str| match u {
            Some(u) => (Some(u.teil), Arc::clone(&u.name)),
            None => (None, Arc::from(eigen)),
        };
        let groessen = modell
            .groessen
            .iter()
            .zip(&modell.groesse_ursprung)
            .map(|((_, g), u)| eintrag(u, &g.name))
            .collect();
        let bloecke = modell
            .bloecke
            .iter()
            .zip(&modell.block_ursprung)
            .map(|((_, b), u)| eintrag(u, &b.name))
            .collect();
        Self {
            name: Arc::from(name),
            modell,
            groessen,
            bloecke,
        }
    }

    /// Name des Bausteins.
    pub(crate) fn name(&self) -> &Arc<str> {
        &self.name
    }

    /// Das Netz des Bausteins.
    pub(crate) fn modell(&self) -> &Modell {
        &self.modell
    }
}

/// Baut ein [`Modell`] Eintrag für Eintrag und prüft dabei jeden Eintrag.
#[derive(Debug, Default)]
pub struct ModellBauer {
    modell: Modell,
}

impl ModellBauer {
    /// Leerer Bauer.
    #[must_use]
    pub fn neu() -> Self {
        Self::default()
    }

    /// Kennung einer schon angelegten Größe.
    #[must_use]
    pub fn groesse_id(&self, name: &str) -> Option<GroesseId> {
        self.modell.groesse_id(name)
    }

    /// Legt eine Größe an.
    ///
    /// # Errors
    /// Ungültiger oder doppelter Name, zu viele Größen.
    pub fn groesse(&mut self, mut groesse: Groesse) -> Result<GroesseId, ModellFehler> {
        if let Cow::Owned(name) = pruefe_groessenname(&groesse.name)? {
            groesse.name = name;
        }
        self.groesse_anlegen(groesse, None)
    }

    /// Legt eine Größe an, deren Name schon geprüft ist (direkt im Modell) oder ein Pfad ist
    /// (in einem Teil).
    fn groesse_anlegen(
        &mut self,
        groesse: Groesse,
        ursprung: Option<Ursprung>,
    ) -> Result<GroesseId, ModellFehler> {
        let id = GroesseId::aus_nummer(self.modell.groessen.len())
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        match self.modell.groesse_namen.entry(groesse.name.clone()) {
            Entry::Occupied(_) => return Err(ModellFehler::DoppelteGroesse { name: groesse.name }),
            Entry::Vacant(platz) => platz.insert(id),
        };
        self.modell
            .groessen
            .anhaengen(groesse)
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        if let Some(teil) = ursprung
            .as_ref()
            .and_then(|u| self.modell.teile.get_mut(u.teil))
        {
            teil.groessen.push(id);
        }
        self.modell.groesse_ursprung.push(ursprung);
        Ok(id)
    }

    /// Zweiter Name einer Größe: der Pfad einer gleichgesetzten Größe in einem Teil.
    pub(crate) fn alias(&mut self, name: String, id: GroesseId) -> Result<(), ModellFehler> {
        match self.modell.groesse_namen.entry(name) {
            Entry::Occupied(platz) => Err(ModellFehler::DoppelteGroesse {
                name: platz.key().clone(),
            }),
            Entry::Vacant(platz) => {
                platz.insert(id);
                Ok(())
            }
        }
    }

    /// Setzt den Bereich einer angelegten Größe auf einen schon geprüften Wert.
    pub(crate) fn setze_bereich(&mut self, id: GroesseId, bereich: Bereich) {
        if let Some(groesse) = self.modell.groessen.get_mut(id) {
            groesse.setze_bereich(bereich);
        }
    }

    /// Größe zur Kennung.
    pub(crate) fn groesse_von(&self, id: GroesseId) -> Option<&Groesse> {
        self.modell.groessen.get(id)
    }

    /// Legt ein Teil an, unter `eltern` oder direkt im Modell.
    pub(crate) fn teil(
        &mut self,
        name: String,
        baustein: Arc<str>,
        eltern: Option<TeilId>,
    ) -> Result<TeilId, ModellFehler> {
        let id =
            TeilId::aus_nummer(self.modell.teile.len()).ok_or(ModellFehler::ZuVieleEintraege)?;
        let mut pfad = match eltern.and_then(|e| self.modell.teile.get(e)) {
            Some(e) => Vec::with_capacity(e.pfad.len() + 1),
            None => Vec::with_capacity(1),
        };
        if let Some(e) = eltern.and_then(|e| self.modell.teile.get(e)) {
            pfad.extend_from_slice(&e.pfad);
        }
        pfad.push(id);
        self.modell
            .teile
            .anhaengen(TeilKnoten {
                name,
                baustein,
                pfad,
                kinder: Vec::new(),
                groessen: Vec::new(),
                bloecke: Vec::new(),
                gleichgesetzt: Vec::new(),
            })
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        if let Some(e) = eltern.and_then(|e| self.modell.teile.get_mut(e)) {
            e.kinder.push(id);
        }
        Ok(id)
    }

    /// Hält fest, dass die Größe `innen` des Teils die Größe `id` außerhalb ist.
    pub(crate) fn gleichgesetzt(&mut self, teil: TeilId, innen: Arc<str>, id: GroesseId) {
        if let Some(t) = self.modell.teile.get_mut(teil) {
            t.gleichgesetzt.push((innen, id));
        }
    }

    /// Setzt eine Vorlage (das gelesene Netz eines Bausteins) in das schon angelegte Teil
    /// `teil` ein. `gebunden` gibt je Größe der Vorlage (nach ihrer Nummer) die Größe
    /// außerhalb, mit der sie gleichgesetzt ist; die übrigen entstehen neu unter dem
    /// Pfadnamen `teil.name`. Blöcke werden nicht neu gelesen, nur umbenannt.
    /// Aufwand linear in der Größe der Vorlage.
    pub(crate) fn setze_ein(
        &mut self,
        vorlage: &Vorlage,
        teil: TeilId,
        praefix: &str,
        gebunden: &[Option<GroesseId>],
    ) -> Result<(), ModellFehler> {
        let netz = &vorlage.modell;
        // Teile der Vorlage, Eltern vor Kindern.
        let mut teile: Vec<TeilId> = Vec::with_capacity(netz.teile.len());
        for (_, innen) in netz.teile.iter() {
            let eltern = match innen.eltern() {
                Some(e) => teile.get(e.nummer()).copied(),
                None => Some(teil),
            };
            let id = self.teil(innen.name.clone(), Arc::clone(&innen.baustein), eltern)?;
            teile.push(id);
        }
        let ursprung = |(lokal, name): &(Option<TeilId>, Arc<str>)| {
            Some(Ursprung {
                teil: lokal
                    .and_then(|t| teile.get(t.nummer()).copied())
                    .unwrap_or(teil),
                name: Arc::clone(name),
            })
        };
        // Größen: gleichgesetzte übernehmen, übrige neu anlegen.
        let mut neu: Vec<GroesseId> = Vec::with_capacity(netz.groessen.len());
        for ((lokal, groesse), herkunft) in netz.groessen.iter().zip(&vorlage.groessen) {
            if let Some(Some(aussen)) = gebunden.get(lokal.nummer()) {
                neu.push(*aussen);
                // Direkt im Baustein ist der Name im Baustein der Name der Größe.
                let innen = match herkunft {
                    (None, name) => Arc::clone(name),
                    (Some(_), _) => Arc::from(groesse.name.as_str()),
                };
                self.gleichgesetzt(teil, innen, *aussen);
                continue;
            }
            let name = pfadname(praefix, &groesse.name);
            neu.push(self.groesse_anlegen(groesse.umbenannt(name), ursprung(herkunft))?);
        }
        // Zweite Namen: Pfade auf gleichgesetzte Größen, auch in inneren Teilen.
        for (name, lokal) in &netz.groesse_namen {
            let eigen = netz.groessen.get(*lokal).is_some_and(|g| &g.name == name)
                && gebunden.get(lokal.nummer()).is_none_or(Option::is_none);
            if let (false, Some(id)) = (eigen, neu.get(lokal.nummer())) {
                self.alias(pfadname(praefix, name), *id)?;
            }
        }
        for ((_, innen), ziel) in netz.teile.iter().zip(&teile) {
            for (name, lokal) in &innen.gleichgesetzt {
                if let Some(id) = neu.get(lokal.nummer()) {
                    self.gleichgesetzt(*ziel, Arc::clone(name), *id);
                }
            }
        }
        // Blöcke: umbenennen. Die Vorlage hat sie geprüft; neu zu prüfen sind sie nur, wenn
        // zwei Größen der Vorlage mit derselben Größe gleichgesetzt sind und so zwei
        // Anschlüsse eines Blocks zusammenfallen können.
        let pruefen = gebunden.iter().flatten().nth(1).is_some() && {
            let mut aussen: Vec<GroesseId> = gebunden.iter().flatten().copied().collect();
            aussen.sort_unstable();
            aussen
                .windows(2)
                .any(|paar| matches!(paar, [a, b] if a == b))
        };
        for ((_, block), herkunft) in netz.bloecke.iter().zip(&vorlage.bloecke) {
            // `neu` hat einen Eintrag je Größe der Vorlage, der Fehler tritt nicht auf.
            let inhalt = block
                .inhalt
                .umbenannt(&|g| neu.get(g.nummer()).copied())
                .ok_or_else(|| ModellFehler::LeererBlock {
                    name: block.name.clone(),
                })?;
            let name = pfadname(praefix, &block.name);
            self.block_anlegen(name, inhalt, ursprung(herkunft), pruefen)?;
        }
        Ok(())
    }

    fn pruefe_kennung(&self, groesse: GroesseId) -> Result<&Groesse, ModellFehler> {
        self.modell
            .groessen
            .get(groesse)
            .ok_or(ModellFehler::FremdeKennung { groesse })
    }

    /// Legt einen Block an.
    ///
    /// # Errors
    /// Leerer oder doppelter Name, fremde Kennungen, Block ohne Größe,
    /// Größe mehrfach in einer Liste, nicht endlicher Exponent.
    pub fn block(
        &mut self,
        name: impl Into<String>,
        inhalt: Inhalt,
    ) -> Result<BlockId, ModellFehler> {
        let name = pruefe_blockname(&name.into())?;
        self.block_anlegen(name, inhalt, None, true)
    }

    /// Legt einen Block an, dessen Name schon geprüft ist oder ein Pfad ist. Den Inhalt
    /// prüft er nur mit `pruefen`, sonst ist er schon geprüft.
    fn block_anlegen(
        &mut self,
        name: String,
        inhalt: Inhalt,
        ursprung: Option<Ursprung>,
        pruefen: bool,
    ) -> Result<BlockId, ModellFehler> {
        if pruefen {
            pruefe_inhalt(&name, &inhalt, &|g| {
                self.modell.groessen.get(g).map(Groesse::name)
            })?;
        }
        // Auch in Bausteinen: Ein Port kann an eine Größe mit Vorzeichen gebunden sein.
        pruefe_staerke(&name, &inhalt, &|g| self.modell.groessen.get(g))?;
        let id =
            BlockId::aus_nummer(self.modell.bloecke.len()).ok_or(ModellFehler::ZuVieleEintraege)?;
        match self.modell.block_namen.entry(name.clone()) {
            Entry::Occupied(_) => return Err(ModellFehler::DoppelterBlock { name }),
            Entry::Vacant(platz) => platz.insert(id),
        };
        self.modell
            .bloecke
            .anhaengen(Block { name, inhalt })
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        if let Some(teil) = ursprung
            .as_ref()
            .and_then(|u| self.modell.teile.get_mut(u.teil))
        {
            teil.bloecke.push(id);
        }
        self.modell.block_ursprung.push(ursprung);
        Ok(id)
    }

    /// Legt einen Punkt an.
    ///
    /// # Errors
    /// Leerer oder doppelter Name, fremde Kennungen, Größe mehrfach, nicht endlicher Wert.
    pub fn punkt(
        &mut self,
        name: impl Into<String>,
        werte: Vec<(GroesseId, f64)>,
    ) -> Result<(), ModellFehler> {
        let name = gefaltet(name.into().trim()).into_owned();
        pruefe_name(&name)?;
        if self.modell.punkte.iter().any(|p| p.name == name) {
            return Err(ModellFehler::DoppelterPunkt { name });
        }
        let mut gesehen = BTreeSet::new();
        for (groesse, wert) in &werte {
            let eintrag = self.pruefe_kennung(*groesse)?;
            if !gesehen.insert(*groesse) {
                return Err(ModellFehler::DoppelterPunktwert {
                    punkt: name,
                    groesse: eintrag.name.clone(),
                });
            }
            if !wert.is_finite() {
                return Err(ModellFehler::NichtEndlich);
            }
        }
        self.modell.punkte.push(Punkt { name, werte });
        Ok(())
    }

    /// Legt eine leere Datenreihe mit ihren Spalten an.
    ///
    /// # Errors
    /// Leerer oder doppelter Name, keine Spalte, fremde Kennung, Spalte doppelt.
    pub fn datenreihe(
        &mut self,
        name: impl Into<String>,
        spalten: Vec<GroesseId>,
    ) -> Result<DatenreiheId, ModellFehler> {
        let name = gefaltet(name.into().trim()).into_owned();
        pruefe_name(&name)?;
        if self.modell.datenreihe_namen.contains_key(&name) {
            return Err(ModellFehler::DoppelteDatenreihe { name });
        }
        if spalten.is_empty() {
            return Err(ModellFehler::DatenreiheOhneSpalte { name });
        }
        let mut gesehen = BTreeSet::new();
        for groesse in &spalten {
            let eintrag = self.pruefe_kennung(*groesse)?;
            if !gesehen.insert(*groesse) {
                return Err(ModellFehler::DoppelteSpalte {
                    reihe: name,
                    groesse: eintrag.name.clone(),
                });
            }
        }
        let id = self
            .modell
            .datenreihen
            .anhaengen(Datenreihe {
                name: name.clone(),
                unschaerfe: vec![None; spalten.len()],
                unschaerfe_gesetzt: false,
                spalten,
                zellen: Vec::new(),
            })
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        self.modell.datenreihe_namen.insert(name, id);
        Ok(id)
    }

    /// Kennung einer schon angelegten Datenreihe.
    #[must_use]
    pub fn datenreihe_id(&self, name: &str) -> Option<DatenreiheId> {
        self.modell.datenreihe_id(name)
    }

    /// Setzt die Unschärfe je Spalte (absolute halbe Breite, `None` ohne Angabe), einmal je Reihe.
    ///
    /// # Errors
    /// Fremde Kennung, schon gesetzt, falsche Zahl der Werte, Wert nicht positiv oder nicht endlich.
    pub fn datenreihe_unschaerfe(
        &mut self,
        reihe: DatenreiheId,
        unschaerfe: Vec<Option<f64>>,
    ) -> Result<(), ModellFehler> {
        let eintrag = self
            .modell
            .datenreihen
            .get_mut(reihe)
            .ok_or(ModellFehler::FremdeDatenreihe { reihe })?;
        if eintrag.unschaerfe_gesetzt {
            return Err(ModellFehler::DoppelteUnschaerfe {
                reihe: eintrag.name.clone(),
            });
        }
        pruefe_daten(
            &eintrag.name,
            eintrag.spalten.len(),
            unschaerfe.iter().flatten().map(|u| (*u, Wertart::Positiv)),
            unschaerfe.len(),
        )?;
        eintrag.unschaerfe = unschaerfe;
        eintrag.unschaerfe_gesetzt = true;
        Ok(())
    }

    /// Hängt eine Zeile an eine Datenreihe an.
    ///
    /// # Errors
    /// Fremde Kennung, falsche Zahl der Werte, Wert oder Unschärfe nicht positiv oder nicht endlich.
    pub fn datenreihe_zeile(
        &mut self,
        reihe: DatenreiheId,
        zeile: Vec<Zelle>,
    ) -> Result<(), ModellFehler> {
        let groessen = &self.modell.groessen;
        let eintrag = self
            .modell
            .datenreihen
            .get_mut(reihe)
            .ok_or(ModellFehler::FremdeDatenreihe { reihe })?;
        // Werte in der Wertart ihrer Spalte, Unschärfen immer positiv.
        let zahlen = zeile.iter().zip(&eintrag.spalten).flat_map(|(z, g)| {
            let wertart = groessen.get(*g).map_or(Wertart::Positiv, Groesse::wertart);
            std::iter::once((z.wert, wertart)).chain(z.unschaerfe.map(|u| (u, Wertart::Positiv)))
        });
        pruefe_daten(&eintrag.name, eintrag.spalten.len(), zahlen, zeile.len())?;
        eintrag.zellen.extend(zeile);
        Ok(())
    }

    /// Das fertige Modell. Alle Prüfungen sind beim Anlegen geschehen.
    #[must_use]
    pub fn fertig(self) -> Modell {
        self.modell
    }
}

/// Prüft Zahl und Werte einer Zeile oder Unschärfe-Angabe einer Datenreihe. Jeder Wert
/// kommt mit der Wertart, in der er liegen muss: positiv oder beliebig endlich.
fn pruefe_daten(
    reihe: &str,
    erwartet: usize,
    zahlen: impl Iterator<Item = (f64, Wertart)>,
    gefunden: usize,
) -> Result<(), ModellFehler> {
    if gefunden != erwartet {
        return Err(ModellFehler::FalscheWertezahl {
            reihe: reihe.to_owned(),
            erwartet,
            gefunden,
        });
    }
    for (wert, wertart) in zahlen {
        if !wert.is_finite() {
            return Err(ModellFehler::NichtEndlich);
        }
        if wert <= 0.0 && wertart == Wertart::Positiv {
            return Err(ModellFehler::DatenNichtPositiv {
                reihe: reihe.to_owned(),
                wert,
            });
        }
    }
    Ok(())
}

/// Ein geprüftes Modell. Entsteht nur über [`ModellBauer`] oder den Leser.
#[derive(Debug, Default, Clone)]
pub struct Modell {
    groessen: TypVec<GroesseId, Groesse>,
    bloecke: TypVec<BlockId, Block>,
    punkte: Vec<Punkt>,
    datenreihen: TypVec<DatenreiheId, Datenreihe>,
    groesse_namen: HashMap<String, GroesseId>,
    block_namen: HashMap<String, BlockId>,
    datenreihe_namen: HashMap<String, DatenreiheId>,
    /// Je Größe ihr Ursprung in einem Teil, in der Reihenfolge der Kennungen.
    groesse_ursprung: Vec<Option<Ursprung>>,
    /// Je Block sein Ursprung in einem Teil, in der Reihenfolge der Kennungen.
    block_ursprung: Vec<Option<Ursprung>>,
    teile: TypVec<TeilId, TeilKnoten>,
}

impl Modell {
    /// Alle Größen.
    #[must_use]
    pub fn groessen(&self) -> &TypVec<GroesseId, Groesse> {
        &self.groessen
    }

    /// Alle Blöcke.
    #[must_use]
    pub fn bloecke(&self) -> &TypVec<BlockId, Block> {
        &self.bloecke
    }

    /// Alle Punkte.
    #[must_use]
    pub fn punkte(&self) -> &[Punkt] {
        &self.punkte
    }

    /// Größe zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn groesse(&self, id: GroesseId) -> Option<&Groesse> {
        self.groessen.get(id)
    }

    /// Alle Datenreihen.
    #[must_use]
    pub fn datenreihen(&self) -> &TypVec<DatenreiheId, Datenreihe> {
        &self.datenreihen
    }

    /// Datenreihe zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn datenreihe(&self, id: DatenreiheId) -> Option<&Datenreihe> {
        self.datenreihen.get(id)
    }

    /// Kennung der Datenreihe mit diesem Namen.
    #[must_use]
    pub fn datenreihe_id(&self, name: &str) -> Option<DatenreiheId> {
        self.datenreihe_namen.get(gefaltet(name).as_ref()).copied()
    }

    /// Block zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.bloecke.get(id)
    }

    /// Kennung der Größe mit diesem Namen.
    #[must_use]
    pub fn groesse_id(&self, name: &str) -> Option<GroesseId> {
        self.groesse_namen.get(gefaltet(name).as_ref()).copied()
    }

    /// Kennung des Blocks mit diesem Namen.
    #[must_use]
    pub fn block_id(&self, name: &str) -> Option<BlockId> {
        self.block_namen.get(gefaltet(name).as_ref()).copied()
    }

    /// Name einer Größe für Meldungen; bei fremder Kennung deren Kurzform.
    pub(crate) fn name_oder_kennung(&self, id: GroesseId) -> String {
        self.name(id)
            .map_or_else(|| format!("{id:?}"), ToOwned::to_owned)
    }

    /// Name eines Blocks für Meldungen; bei fremder Kennung dessen Kurzform.
    pub(crate) fn blockname_oder_kennung(&self, id: BlockId) -> String {
        self.block(id)
            .map_or_else(|| format!("{id:?}"), |b| b.name().to_owned())
    }

    /// `true`, wenn die Größe zu diesem Modell gehört.
    pub(crate) fn kennt(&self, id: GroesseId) -> bool {
        self.groessen.get(id).is_some()
    }

    /// Punkt mit diesem Namen.
    #[must_use]
    pub fn punkt(&self, name: &str) -> Option<&Punkt> {
        let name = gefaltet(name);
        self.punkte.iter().find(|p| p.name == name)
    }

    /// Name einer Größe, `None` bei fremder Kennung.
    #[must_use]
    pub fn name(&self, id: GroesseId) -> Option<&str> {
        self.groessen.get(id).map(Groesse::name)
    }

    /// Herkunft einer Größe: Pfad der Teile und Name im Baustein.
    #[must_use]
    pub fn herkunft(&self, id: GroesseId) -> Option<Herkunft<'_>> {
        let groesse = self.groessen.get(id)?;
        Some(self.herkunft_aus(self.groesse_ursprung.get(id.nummer()), &groesse.name))
    }

    /// Herkunft eines Blocks: Pfad der Teile und Name im Baustein.
    #[must_use]
    pub fn block_herkunft(&self, id: BlockId) -> Option<Herkunft<'_>> {
        let block = self.bloecke.get(id)?;
        Some(self.herkunft_aus(self.block_ursprung.get(id.nummer()), &block.name))
    }

    fn herkunft_aus<'m>(
        &'m self,
        ursprung: Option<&'m Option<Ursprung>>,
        name: &'m str,
    ) -> Herkunft<'m> {
        match ursprung {
            Some(Some(u)) => Herkunft {
                pfad: self.teile.get(u.teil).map_or(&[], |t| &t.pfad),
                name: &u.name,
            },
            Some(None) | None => Herkunft { pfad: &[], name },
        }
    }

    /// Alle Teile, Eltern vor Kindern.
    #[must_use]
    pub fn teile(&self) -> &TypVec<TeilId, TeilKnoten> {
        &self.teile
    }

    /// Teil zur Kennung.
    #[must_use]
    pub fn teil(&self, id: TeilId) -> Option<&TeilKnoten> {
        self.teile.get(id)
    }

    /// Teile direkt im Modell, die Wurzeln des Baums der Teile.
    pub fn oberste_teile(&self) -> impl Iterator<Item = TeilId> + '_ {
        self.teile
            .iter()
            .filter(|(_, t)| t.pfad.len() == 1)
            .map(|(id, _)| id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ausdruck::lies;

    fn bauer_mit(namen: &[&str]) -> (ModellBauer, Vec<GroesseId>) {
        let mut bauer = ModellBauer::neu();
        let ids = namen
            .iter()
            .map(|n| bauer.groesse(Groesse::neu(*n, "1")).unwrap())
            .collect();
        (bauer, ids)
    }

    #[test]
    fn baut_alle_fuenf_inhalte() {
        let (mut bauer, ids) = bauer_mit(&["a", "b", "c"]);
        let [a, b, c] = [ids[0], ids[1], ids[2]];
        let formel = |t: &str, bauer: &ModellBauer| lies(t, &|n| bauer.groesse_id(n)).unwrap();
        let links = formel("a*b", &bauer);
        let rechts = formel("c", &bauer);
        bauer
            .block("Abh", Inhalt::Abhaengigkeit { ports: vec![c, a] })
            .unwrap();
        bauer
            .block(
                "Waage",
                Inhalt::Richtung {
                    links: vec![a],
                    rechts: vec![b, c],
                },
            )
            .unwrap();
        bauer
            .block(
                "Stark",
                Inhalt::Staerke {
                    ports: vec![
                        StaerkePort {
                            groesse: a,
                            exponent: 1.0,
                        },
                        StaerkePort {
                            groesse: b,
                            exponent: -0.75,
                        },
                    ],
                },
            )
            .unwrap();
        bauer
            .block(
                "Gl",
                Inhalt::Gleichung {
                    links: links.clone(),
                    rechts: rechts.clone(),
                },
            )
            .unwrap();
        bauer
            .block("Ungl", Inhalt::Ungleichung { links, rechts })
            .unwrap();
        let modell = bauer.fertig();
        assert_eq!(modell.bloecke().len(), 5);
        let ports = |n: &str| modell.block(modell.block_id(n).unwrap()).unwrap().ports();
        assert_eq!(ports("Abh"), vec![a, c]);
        assert_eq!(ports("Waage"), vec![a, b, c]);
        assert_eq!(ports("Stark"), vec![a, b]);
        assert_eq!(ports("Gl"), vec![a, b, c]);
        assert_eq!(ports("Ungl"), vec![a, b, c]);
    }

    #[test]
    fn lehnt_fehlerhafte_eintraege_ab() {
        let (mut bauer, ids) = bauer_mit(&["a"]);
        assert!(matches!(
            bauer.groesse(Groesse::neu("a", "m")),
            Err(ModellFehler::DoppelteGroesse { .. })
        ));
        assert!(matches!(
            bauer.groesse(Groesse::neu("1x", "m")),
            Err(ModellFehler::UngueltigerName { .. })
        ));
        assert!(matches!(
            bauer.groesse(Groesse::neu("pi", "1")),
            Err(ModellFehler::ReservierterName { .. })
        ));
        assert!(matches!(
            bauer.block("leer", Inhalt::Abhaengigkeit { ports: vec![] }),
            Err(ModellFehler::LeererBlock { .. })
        ));
        assert!(matches!(
            bauer.block(
                "doppelt",
                Inhalt::Abhaengigkeit {
                    ports: vec![ids[0], ids[0]]
                }
            ),
            Err(ModellFehler::DoppelterPort { .. })
        ));
        let fremd = {
            let (_, andere) = bauer_mit(&["x", "y"]);
            andere[1]
        };
        assert!(matches!(
            bauer.block("fremd", Inhalt::Abhaengigkeit { ports: vec![fremd] }),
            Err(ModellFehler::FremdeKennung { .. })
        ));
        assert!(matches!(
            Bereich::neu(2.0, 1.0),
            Err(ModellFehler::BereichVerkehrt { .. })
        ));
        assert!(matches!(
            bauer.punkt("p", vec![(ids[0], f64::NAN)]),
            Err(ModellFehler::NichtEndlich)
        ));
    }
}
