//! Datenmodell (Kern v5, Teilmenge): Größen, Blöcke und Punkte.
//!
//! Ein [`Modell`] entsteht nur über den [`ModellBauer`] (oder den Leser in
//! [`crate::lesen`], der ihn benutzt). Der Bauer prüft jeden Eintrag beim Anlegen.
//! Ein fertiges Modell hat daher nur gültige Kennungen, eindeutige Namen,
//! keine leeren Blöcke, geordnete Bereiche und Punkte nur mit angelegten Größen.

use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::id::{BlockId, GroesseId, TypVec};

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

/// Geschlossener Bereich mit endlichen Grenzen und `0 < untere <= obere`.
///
/// Die untere Grenze ist positiv, solange der Rechenkern nur positive Werte kennt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bereich {
    untere: f64,
    obere: f64,
}

impl Bereich {
    /// Prüft und legt einen Bereich an.
    ///
    /// # Errors
    /// [`ModellFehler::BereichVerkehrt`], wenn `untere > obere`,
    /// [`ModellFehler::BereichNichtPositiv`], wenn `untere <= 0`,
    /// [`ModellFehler::NichtEndlich`], wenn eine Grenze nicht endlich ist.
    pub fn neu(untere: f64, obere: f64) -> Result<Self, ModellFehler> {
        if !untere.is_finite() || !obere.is_finite() {
            return Err(ModellFehler::NichtEndlich);
        }
        if untere > obere {
            return Err(ModellFehler::BereichVerkehrt { untere, obere });
        }
        if untere <= 0.0 {
            return Err(ModellFehler::BereichNichtPositiv { untere });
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

    /// Geometrisches Mittel der Grenzen.
    #[must_use]
    pub fn mitte(&self) -> f64 {
        (self.untere * self.obere).sqrt()
    }

    /// `true`, wenn der Wert im Bereich liegt (Grenzen eingeschlossen).
    #[must_use]
    pub fn enthaelt(&self, wert: f64) -> bool {
        (self.untere..=self.obere).contains(&wert)
    }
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

    /// Name, im Modell eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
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
}

impl Inhalt {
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

/// Fehler beim Aufbau eines Modells.
#[derive(Debug, Clone, PartialEq)]
pub enum ModellFehler {
    /// Ein Name ist leer oder enthält unerlaubte Zeichen.
    UngueltigerName {
        /// Der Name.
        name: String,
    },
    /// Der Name ist in Formeln eine Konstante (`pi`) und kann keine Größe benennen.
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
    /// Ein Bereich hat eine untere Grenze von null oder darunter.
    BereichNichtPositiv {
        /// Untere Grenze.
        untere: f64,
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
}

impl fmt::Display for ModellFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
            Self::BereichNichtPositiv { untere } => write!(
                f,
                "Bereich mit unterer Grenze {untere}: vorerst rechnet der Kern nur mit positiven Werten"
            ),
            Self::NichtEndlich => write!(f, "Zahl ist nicht endlich"),
            Self::DoppelterPunktwert { punkt, groesse } => {
                write!(f, "Punkt \"{punkt}\" nennt Größe \"{groesse}\" mehrfach")
            }
            Self::ZuVieleEintraege => write!(f, "zu viele Einträge für eine Kennung"),
        }
    }
}

impl Error for ModellFehler {}

/// Namen, die in Formeln Konstanten sind und daher keine Größe benennen können.
pub const KONSTANTEN: [&str; 1] = ["pi"];

/// `true`, wenn `name` ein gültiger Name einer Größe ist.
#[must_use]
pub fn ist_groessenname(name: &str) -> bool {
    let mut zeichen = name.chars();
    zeichen.next().is_some_and(|z| z.is_ascii_alphabetic())
        && zeichen.all(|z| z.is_ascii_alphanumeric() || z == '_')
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
    pub fn groesse(&mut self, groesse: Groesse) -> Result<GroesseId, ModellFehler> {
        if !ist_groessenname(&groesse.name) {
            return Err(ModellFehler::UngueltigerName { name: groesse.name });
        }
        if KONSTANTEN.contains(&groesse.name.as_str()) {
            return Err(ModellFehler::ReservierterName { name: groesse.name });
        }
        if self.modell.groesse_namen.contains_key(&groesse.name) {
            return Err(ModellFehler::DoppelteGroesse { name: groesse.name });
        }
        let name = groesse.name.clone();
        let id = self
            .modell
            .groessen
            .anhaengen(groesse)
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        self.modell.groesse_namen.insert(name, id);
        Ok(id)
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
        let name = name.into().trim().to_owned();
        if name.is_empty() {
            return Err(ModellFehler::UngueltigerName { name });
        }
        if self.modell.block_namen.contains_key(&name) {
            return Err(ModellFehler::DoppelterBlock { name });
        }
        let alle = inhalt.alle_ports();
        if alle.is_empty() {
            return Err(ModellFehler::LeererBlock { name });
        }
        let mut gesehen = BTreeSet::new();
        for groesse in alle {
            let eintrag = self.pruefe_kennung(groesse)?;
            if !gesehen.insert(groesse) {
                return Err(ModellFehler::DoppelterPort {
                    block: name,
                    groesse: eintrag.name.clone(),
                });
            }
        }
        if let Inhalt::Staerke { ports } = &inhalt
            && ports.iter().any(|p| !p.exponent.is_finite())
        {
            return Err(ModellFehler::NichtEndlich);
        }
        let id = self
            .modell
            .bloecke
            .anhaengen(Block {
                name: name.clone(),
                inhalt,
            })
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        self.modell.block_namen.insert(name, id);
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
        let name = name.into().trim().to_owned();
        if name.is_empty() {
            return Err(ModellFehler::UngueltigerName { name });
        }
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

    /// Das fertige Modell. Alle Prüfungen sind beim Anlegen geschehen.
    #[must_use]
    pub fn fertig(self) -> Modell {
        self.modell
    }
}

/// Ein geprüftes Modell. Entsteht nur über [`ModellBauer`] oder den Leser.
#[derive(Debug, Default, Clone)]
pub struct Modell {
    groessen: TypVec<GroesseId, Groesse>,
    bloecke: TypVec<BlockId, Block>,
    punkte: Vec<Punkt>,
    groesse_namen: HashMap<String, GroesseId>,
    block_namen: HashMap<String, BlockId>,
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

    /// Block zur Kennung, `None` bei fremder Kennung.
    #[must_use]
    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.bloecke.get(id)
    }

    /// Kennung der Größe mit diesem Namen.
    #[must_use]
    pub fn groesse_id(&self, name: &str) -> Option<GroesseId> {
        self.groesse_namen.get(name).copied()
    }

    /// Kennung des Blocks mit diesem Namen.
    #[must_use]
    pub fn block_id(&self, name: &str) -> Option<BlockId> {
        self.block_namen.get(name).copied()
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
        self.punkte.iter().find(|p| p.name == name)
    }

    /// Name einer Größe, `None` bei fremder Kennung.
    #[must_use]
    pub fn name(&self, id: GroesseId) -> Option<&str> {
        self.groessen.get(id).map(Groesse::name)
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
