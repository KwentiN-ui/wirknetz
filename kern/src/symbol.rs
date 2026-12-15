//! Das Symbol eines Bausteins: wie seine Teile im Bild aussehen, wie es im Text steht.
//!
//! Das Symbol steht in den Metadaten ([`crate::metadaten`]): die Formen als Auflistung
//! `symbol` im Block des Bausteins, der Platz eines Anschlusses als `pin` an seiner
//! `port`-Zeile.
//!
//! ```text
//! component Stufe
//!     port T [N*m] "Drehmoment am Ritzel"  {pin: -100, 0}
//!
//!     {
//!         symbol: [
//!             rect(-100, -60, 100, 60)
//!             ellipse(-30, 0, 40, 40)
//!             line(-100, 0, -70, 0)
//!             polygon(60, -20, 90, 0, 60, 20, filled)
//!             text(0, -80, 14, "{name}")
//!         ]
//!     }
//! end
//! ```
//!
//! Die Zahlen sind ganze Zahlen im Feld von -100 bis 100 ([`Feldwert`]; `x` nach rechts,
//! `y` nach unten wie im Bild). Es gibt fünf Formen ([`Form`]), gezeichnet in der
//! Reihenfolge des Texts; als letztes Argument von `rect`, `ellipse` und `polygon` darf
//! `filled` stehen. Halbachsen einer Ellipse und die Schrifthöhe eines Texts sind Maße von 1
//! bis 200 ([`Feldmass`]). Der Text eines `text` ist sein letztes Argument. Farben,
//! Strichstärken und Drehung stehen nicht im Text.
//!
//! Der Inhalt eines Texts ([`Symboltext`]) trägt Platzhalter in geschweiften Klammern:
//! `{name}` ist der Name des Teils, `{component}` der des Bausteins, `{x}` der Wert der
//! Größe `x` des Bausteins (diese beiden Wörter gehen vor einer Größe gleichen Namens).
//! Eine geschweifte Klammer selbst schreibt man doppelt.
//!
//! Der Kern liest das Symbol, prüft die Namen und reicht es durch
//! ([`crate::Baustein::symbol`]); er rechnet nichts damit. Das Modell ist mit und ohne
//! Symbol dasselbe. Ein Eintrag, der sich nicht lesen lässt, und ein `pin`, der kein Platz
//! ist, sind Lesefehler ([`SymbolFehler`]); sie lassen Baustein und Modell sonst
//! unberührt. Ein Platzhalter ohne Größe ist ein Hinweis ([`crate::bild::Hinweisursache`]),
//! `pin` und `symbol` an der falschen Stelle ein Hinweis der Metadaten.
//!
//! Geändert wird das Symbol am [`crate::quelltext::Quelltext`]
//! ([`crate::quelltext::Quelltext::setze_symbol`] und die Befehle für einzelne Formen).

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::ausdruck::gefaltet;
use crate::bild::{Bildart, Bildelement, Hinweis, Hinweisursache};
use crate::id::{Bausteinebene, GroesseId};
use crate::lesen::{Abbruch, LeseUrsache, Roh, Sammler, roh};
use crate::metadaten::{Atom, Metadaten, Objekt, Wert, stelle_von};
use crate::modell::Modell;
use crate::textstelle::Stelle;

/// Der Schlüssel im Block des Bausteins, der die Formen als Auflistung trägt.
pub const SYMBOL: &str = "symbol";

/// Der Schlüssel an einer `port`-Zeile, der den Platz des Anschlusses im Symbol nennt.
pub const PIN: &str = "pin";

/// Das Wort hinter einer Form, die gefüllt gezeichnet wird.
pub const GEFUELLT: &str = "filled";

/// Das Wort, mit dem die Zeile für den Platz eines Anschlusses beginnt.
pub const ANSCHLUSS: &str = "port";

/// Eine Koordinate im Feld des Symbols: eine ganze Zahl von -100 bis 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Feldwert(i8);

impl Feldwert {
    /// Der Rand des Felds: Koordinaten reichen von `-RAND` bis `RAND`.
    pub const RAND: i32 = 100;

    /// Die Koordinate `wert`; `None` außerhalb des Felds.
    #[must_use]
    pub fn neu(wert: i32) -> Option<Self> {
        if wert.abs() > Self::RAND {
            return None;
        }
        i8::try_from(wert).ok().map(Self)
    }

    /// Die Zahl.
    #[must_use]
    pub fn wert(self) -> i32 {
        i32::from(self.0)
    }
}

impl fmt::Display for Feldwert {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Ein Maß im Feld des Symbols (Halbachse, Schrifthöhe): eine ganze Zahl von 1 bis 200.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Feldmass(u8);

impl Feldmass {
    /// Das größte Maß: die Breite des Felds.
    pub const GROESSTES: i32 = 200;

    /// Das Maß `wert`; `None` unter 1 und über 200.
    #[must_use]
    pub fn neu(wert: i32) -> Option<Self> {
        if !(1..=Self::GROESSTES).contains(&wert) {
            return None;
        }
        u8::try_from(wert).ok().map(Self)
    }

    /// Die Zahl.
    #[must_use]
    pub fn wert(self) -> i32 {
        i32::from(self.0)
    }
}

impl fmt::Display for Feldmass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Ein Punkt im Feld des Symbols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Feldpunkt {
    /// Nach rechts.
    pub x: Feldwert,
    /// Nach unten.
    pub y: Feldwert,
}

impl Feldpunkt {
    /// Der Punkt `x, y`; `None`, wenn eine Zahl außerhalb des Felds liegt.
    #[must_use]
    pub fn neu(x: i32, y: i32) -> Option<Self> {
        Some(Self {
            x: Feldwert::neu(x)?,
            y: Feldwert::neu(y)?,
        })
    }

    /// Der Punkt um `dx, dy` verschoben; `None`, wenn er das Feld verlässt.
    #[must_use]
    pub fn verschoben(self, dx: i32, dy: i32) -> Option<Self> {
        Self::neu(
            self.x.wert().checked_add(dx)?,
            self.y.wert().checked_add(dy)?,
        )
    }
}

impl fmt::Display for Feldpunkt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {}", self.x, self.y)
    }
}

/// Mindestens `N` Punkte: die Ecken eines Linienzugs (`N = 2`) oder Vielecks (`N = 3`).
/// Weniger Punkte lassen sich nicht anlegen.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Punkte<const N: usize> {
    erste: [Feldpunkt; N],
    weitere: Vec<Feldpunkt>,
}

impl<const N: usize> Punkte<N> {
    /// Die Punkte `erste` und danach `weitere`.
    #[must_use]
    pub fn neu(erste: [Feldpunkt; N], weitere: Vec<Feldpunkt>) -> Self {
        Self { erste, weitere }
    }

    /// Die Punkte einer Liste; `None` bei weniger als `N`.
    #[must_use]
    pub fn aus(punkte: Vec<Feldpunkt>) -> Option<Self> {
        let mut erste = punkte;
        if erste.len() < N {
            return None;
        }
        let weitere = erste.split_off(N);
        Some(Self {
            erste: erste.try_into().ok()?,
            weitere,
        })
    }

    /// Die Punkte in ihrer Reihenfolge.
    pub fn iter(&self) -> impl Iterator<Item = Feldpunkt> + '_ {
        self.erste.iter().chain(&self.weitere).copied()
    }

    /// Wie viele es sind (mindestens `N`).
    #[must_use]
    pub fn anzahl(&self) -> usize {
        N + self.weitere.len()
    }

    fn verschoben(&self, dx: i32, dy: i32) -> Option<Self> {
        Self::aus(
            self.iter()
                .map(|p| p.verschoben(dx, dy))
                .collect::<Option<Vec<_>>>()?,
        )
    }
}

impl<const N: usize> fmt::Display for Punkte<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, punkt) in self.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{punkt}")?;
        }
        Ok(())
    }
}

/// Ein Stück des Inhalts eines Texts im Symbol.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Textstueck {
    /// Fester Text.
    Fest(String),
    /// `{name}`: der Name des Teils.
    Name,
    /// `{component}`: der Name des Bausteins.
    Baustein,
    /// `{x}`: der Wert der Größe `x` des Bausteins am Ort der Frage (ohne Frage ihr
    /// Formelzeichen). Der Name steht, wie er im Text steht.
    Groesse(String),
}

/// Der Inhalt eines Texts im Symbol, in festen Text und Platzhalter zerlegt.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Symboltext {
    stuecke: Vec<Textstueck>,
}

impl Symboltext {
    /// Liest den Inhalt, wie er zwischen den Anführungszeichen steht: `{name}`,
    /// `{component}` und `{x}` sind Platzhalter, `{{` und `}}` die Klammern selbst.
    ///
    /// # Errors
    /// [`SymbolFehler::Klammer`] für eine einzelne Klammer, die nichts öffnet oder
    /// schließt, und für einen leeren Platzhalter; [`SymbolFehler::TextZeichen`] für ein
    /// Anführungszeichen oder einen Zeilenumbruch im Inhalt.
    pub fn lies(inhalt: &str) -> Result<Self, SymbolFehler> {
        if inhalt.contains(['"', '\n', '\r']) {
            return Err(SymbolFehler::TextZeichen);
        }
        let mut stuecke = Vec::new();
        let mut fest = String::new();
        let mut rest = inhalt;
        while let Some(stelle) = rest.find(['{', '}']) {
            let (davor, ab) = rest.split_at(stelle);
            fest.push_str(davor);
            if let Some(nach) = ab.strip_prefix("{{") {
                fest.push('{');
                rest = nach;
            } else if let Some(nach) = ab.strip_prefix("}}") {
                fest.push('}');
                rest = nach;
            } else if let Some(nach) = ab.strip_prefix('{') {
                let (name, nach) = nach.split_once('}').ok_or(SymbolFehler::Klammer)?;
                let name = name.trim();
                if name.is_empty() || name.contains('{') {
                    return Err(SymbolFehler::Klammer);
                }
                if !fest.is_empty() {
                    stuecke.push(Textstueck::Fest(std::mem::take(&mut fest)));
                }
                stuecke.push(match name {
                    "name" => Textstueck::Name,
                    "component" => Textstueck::Baustein,
                    _ => Textstueck::Groesse(name.to_owned()),
                });
                rest = nach;
            } else {
                return Err(SymbolFehler::Klammer);
            }
        }
        fest.push_str(rest);
        if !fest.is_empty() {
            stuecke.push(Textstueck::Fest(fest));
        }
        Ok(Self { stuecke })
    }

    /// Die Stücke in ihrer Reihenfolge.
    #[must_use]
    pub fn stuecke(&self) -> &[Textstueck] {
        &self.stuecke
    }

    /// Die Namen der Größen in den Platzhaltern, wie sie dastehen.
    pub fn groessen(&self) -> impl Iterator<Item = &str> + '_ {
        self.stuecke.iter().filter_map(|s| match s {
            Textstueck::Groesse(name) => Some(name.as_str()),
            Textstueck::Fest(_) | Textstueck::Name | Textstueck::Baustein => None,
        })
    }
}

impl fmt::Display for Symboltext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for stueck in &self.stuecke {
            match stueck {
                Textstueck::Fest(text) => {
                    for zeichen in text.chars() {
                        match zeichen {
                            '{' => f.write_str("{{")?,
                            '}' => f.write_str("}}")?,
                            _ => write!(f, "{zeichen}")?,
                        }
                    }
                }
                Textstueck::Name => f.write_str("{name}")?,
                Textstueck::Baustein => f.write_str("{component}")?,
                Textstueck::Groesse(name) => write!(f, "{{{name}}}")?,
            }
        }
        Ok(())
    }
}

/// Eine Form im Symbol. Ihre [`fmt::Display`]-Ausgabe ist ihr Eintrag in der Auflistung.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Form {
    /// `rect(x1, y1, x2, y2)`: zwei gegenüberliegende Ecken.
    Rechteck {
        /// Eine Ecke.
        von: Feldpunkt,
        /// Die gegenüberliegende.
        bis: Feldpunkt,
        /// Ob es gefüllt gezeichnet wird.
        gefuellt: bool,
    },
    /// `ellipse(mx, my, rx, ry)`: Mitte und Halbachsen.
    Ellipse {
        /// Die Mitte.
        mitte: Feldpunkt,
        /// Halbachse nach rechts.
        rx: Feldmass,
        /// Halbachse nach unten.
        ry: Feldmass,
        /// Ob sie gefüllt gezeichnet wird.
        gefuellt: bool,
    },
    /// `line(x1, y1, x2, y2, …)`: ein Linienzug.
    Linie {
        /// Seine Punkte.
        punkte: Punkte<2>,
    },
    /// `polygon(x1, y1, …)`: geschlossen.
    Vieleck {
        /// Seine Ecken.
        punkte: Punkte<3>,
        /// Ob es gefüllt gezeichnet wird.
        gefuellt: bool,
    },
    /// `text(x, y, hoehe, "Inhalt")`.
    Text {
        /// Die Mitte des Texts.
        mitte: Feldpunkt,
        /// Die Schrifthöhe in Einheiten des Felds.
        hoehe: Feldmass,
        /// Der Inhalt mit seinen Platzhaltern.
        inhalt: Symboltext,
    },
}

/// Die Wörter der fünf Formen, in der Reihenfolge, in der Vorschläge sie nennen.
pub const FORMEN: [&str; 5] = ["rect", "ellipse", "line", "polygon", "text"];

impl Form {
    /// Das Wort, mit dem die Zeile der Form beginnt.
    #[must_use]
    pub fn wort(&self) -> &'static str {
        match self {
            Self::Rechteck { .. } => "rect",
            Self::Ellipse { .. } => "ellipse",
            Self::Linie { .. } => "line",
            Self::Vieleck { .. } => "polygon",
            Self::Text { .. } => "text",
        }
    }

    /// Die Form um `dx, dy` verschoben; `None`, wenn ein Punkt das Feld verlässt.
    #[must_use]
    pub fn verschoben(&self, dx: i32, dy: i32) -> Option<Self> {
        Some(match self {
            Self::Rechteck { von, bis, gefuellt } => Self::Rechteck {
                von: von.verschoben(dx, dy)?,
                bis: bis.verschoben(dx, dy)?,
                gefuellt: *gefuellt,
            },
            Self::Ellipse {
                mitte,
                rx,
                ry,
                gefuellt,
            } => Self::Ellipse {
                mitte: mitte.verschoben(dx, dy)?,
                rx: *rx,
                ry: *ry,
                gefuellt: *gefuellt,
            },
            Self::Linie { punkte } => Self::Linie {
                punkte: punkte.verschoben(dx, dy)?,
            },
            Self::Vieleck { punkte, gefuellt } => Self::Vieleck {
                punkte: punkte.verschoben(dx, dy)?,
                gefuellt: *gefuellt,
            },
            Self::Text {
                mitte,
                hoehe,
                inhalt,
            } => Self::Text {
                mitte: mitte.verschoben(dx, dy)?,
                hoehe: *hoehe,
                inhalt: inhalt.clone(),
            },
        })
    }

    /// Die Argumente in den runden Klammern: die Zahlen, `filled` oder der Inhalt.
    pub(crate) fn argumente(&self) -> String {
        let fuellung = |gefuellt: &bool| if *gefuellt { ", filled" } else { "" };
        match self {
            Self::Rechteck { von, bis, gefuellt } => {
                format!("{von}, {bis}{}", fuellung(gefuellt))
            }
            Self::Ellipse {
                mitte,
                rx,
                ry,
                gefuellt,
            } => format!("{mitte}, {rx}, {ry}{}", fuellung(gefuellt)),
            Self::Linie { punkte } => punkte.to_string(),
            Self::Vieleck { punkte, gefuellt } => format!("{punkte}{}", fuellung(gefuellt)),
            Self::Text {
                mitte,
                hoehe,
                inhalt,
            } => format!("{mitte}, {hoehe}, \"{inhalt}\""),
        }
    }
}

impl fmt::Display for Form {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}({})", self.wort(), self.argumente())
    }
}

/// Eine Form des Symbols mit der Stelle, an der sie steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbolform {
    /// Die Form.
    pub form: Form,
    /// Ihr Eintrag im Text, vom Wort der Form bis zur schließenden Klammer.
    pub stelle: Stelle,
}

/// Der Platz eines Anschlusses im Symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anschlussplatz {
    /// Der Anschluss in der Beschreibung des Bausteins.
    pub anschluss: GroesseId<Bausteinebene>,
    /// Sein Platz.
    pub ort: Feldpunkt,
    /// Seine `port`-Zeile im Text.
    pub stelle: Stelle,
}

/// Das Symbol eines Bausteins, wie es im Text steht ([`crate::Baustein::symbol`]).
#[derive(Debug, Clone, Default)]
pub struct Symbol {
    formen: Vec<Symbolform>,
    plaetze: Vec<Anschlussplatz>,
    groessen: HashMap<String, GroesseId<Bausteinebene>>,
    /// Je Glied eines Anschlusses mit Art das erste Glied: Der Platz des Anschlusses gilt
    /// für alle seine Glieder.
    glieder: HashMap<GroesseId<Bausteinebene>, GroesseId<Bausteinebene>>,
}

impl Symbol {
    /// Die Formen in der Reihenfolge des Texts; so werden sie gezeichnet, die erste
    /// zuunterst.
    #[must_use]
    pub fn formen(&self) -> &[Symbolform] {
        &self.formen
    }

    /// Die Plätze der Anschlüsse in der Reihenfolge des Texts, je Anschluss einer.
    /// Anschlüsse ohne Platz verteilt die Oberfläche selbst.
    #[must_use]
    pub fn plaetze(&self) -> &[Anschlussplatz] {
        &self.plaetze
    }

    /// Der Platz eines Anschlusses; `None`, wenn der Text keinen nennt.
    #[must_use]
    pub fn platz(&self, anschluss: GroesseId<Bausteinebene>) -> Option<Feldpunkt> {
        let anschluss = self.glieder.get(&anschluss).copied().unwrap_or(anschluss);
        self.plaetze
            .iter()
            .find(|p| p.anschluss == anschluss)
            .map(|p| p.ort)
    }

    /// Die Größe des Bausteins, die ein Platzhalter `{name}` in einem Text des Symbols
    /// meint ([`Textstueck::Groesse`]); `None`, wenn es sie nicht gibt (dazu steht ein
    /// Hinweis).
    #[must_use]
    pub fn groesse(&self, name: &str) -> Option<GroesseId<Bausteinebene>> {
        self.groessen.get(gefaltet(name.trim()).as_ref()).copied()
    }

    /// Ob der Baustein kein eigenes Symbol hat (keine Auflistung oder kein lesbarer Eintrag):
    /// Die Oberfläche zeichnet dann ihren Kasten.
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.formen.is_empty() && self.plaetze.is_empty()
    }
}
/// Lesefehler am Symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SymbolFehler {
    /// `symbol` ist keine Auflistung `[ … ]` von Objekten.
    AuflistungErwartet,
    /// Ein Eintrag der Auflistung ist keine der fünf Formen.
    UnbekannteForm {
        /// Der Name des Objekts.
        wort: String,
    },
    /// Wo eine ganze Zahl stehen soll, steht etwas anderes.
    KeineZahl {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Koordinate liegt außerhalb des Felds von -100 bis 100.
    AusserhalbFeld {
        /// Die Zahl.
        zahl: i64,
    },
    /// Ein Maß (Halbachse, Schrifthöhe) liegt nicht zwischen 1 und 200.
    MassUngueltig {
        /// Die Zahl.
        zahl: i64,
    },
    /// Die Form hat nicht die Zahlen, die sie braucht.
    Zahlen {
        /// Das Wort der Form.
        form: &'static str,
        /// Was erwartet ist.
        erwartet: &'static str,
        /// Wie viele Zahlen dastehen.
        gelesen: usize,
    },
    /// `filled` an einer Form, die keine Fläche hat.
    NichtFuellbar {
        /// Das Wort der Form.
        form: &'static str,
    },
    /// Dem Text fehlt sein Inhalt in Anführungszeichen als letztes Argument.
    TextFehlt,
    /// Eine einzelne geschweifte Klammer oder ein leerer Platzhalter im Inhalt eines
    /// Texts.
    Klammer,
    /// Ein Anführungszeichen oder ein Zeilenumbruch im Inhalt eines Texts.
    TextZeichen,
    /// Der Platz eines Anschlusses ist nicht `pin: x, y` mit zwei ganzen Zahlen.
    PlatzUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
}

impl fmt::Display for SymbolFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AuflistungErwartet => schreibe!(
                f,
                "`symbol` ist eine Auflistung von Formen: `symbol: [rect(-50, -15, 50, 15)]`",
                "`symbol` is a list of shapes: `symbol: [rect(-50, -15, 50, 15)]`"
            ),
            Self::UnbekannteForm { wort } => schreibe!(
                f,
                "\"{wort}\" ist keine Form im Symbol (rect, ellipse, line, polygon, text)",
                "\"{wort}\" is not a shape in the symbol (rect, ellipse, line, polygon, text)"
            ),
            Self::KeineZahl { text } => schreibe!(
                f,
                "\"{text}\" ist keine ganze Zahl",
                "\"{text}\" is not an integer"
            ),
            Self::AusserhalbFeld { zahl } => schreibe!(
                f,
                "{zahl} liegt außerhalb des Felds; Koordinaten reichen von -100 bis 100",
                "{zahl} is outside the field; coordinates reach from -100 to 100"
            ),
            Self::MassUngueltig { zahl } => schreibe!(
                f,
                "{zahl} ist kein Maß; Halbachsen und Schrifthöhe reichen von 1 bis 200",
                "{zahl} is not a size; half axes and text height reach from 1 to 200"
            ),
            Self::Zahlen {
                form,
                erwartet,
                gelesen,
            } => schreibe!(
                f,
                "`{form}` braucht {erwartet}; hier stehen {gelesen} Zahlen",
                "`{form}` needs {erwartet}; here there are {gelesen} numbers"
            ),
            Self::NichtFuellbar { form } => {
                schreibe!(
                    f,
                    "`{form}` hat keine Fläche und kann nicht `filled` sein",
                    "`{form}` has no area and cannot be `filled`"
                )
            }
            Self::TextFehlt => schreibe!(
                f,
                "`text` braucht hinter den drei Zahlen seinen Inhalt in Anführungszeichen \
                 als letztes Argument",
                "`text` needs its content in quotes after the three numbers \
                 as its last argument"
            ),
            Self::Klammer => schreibe!(
                f,
                "eine einzelne geschweifte Klammer im Text; ein Platzhalter ist `{{name}}`, \
                 die Klammer selbst schreibt man doppelt",
                "a single curly brace in the text; a placeholder is `{{name}}`, \
                 the brace itself is written twice"
            ),
            Self::TextZeichen => schreibe!(
                f,
                "der Inhalt eines Texts darf kein Anführungszeichen und keinen Zeilenumbruch \
                 enthalten",
                "the content of a text must not contain a quote or a line break"
            ),
            Self::PlatzUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist kein Platz; erwartet sind zwei ganze Zahlen `pin: x, y`",
                "\"{text}\" is not a place; expected are two integers `pin: x, y`"
            ),
        }
    }
}

impl Error for SymbolFehler {}

impl From<SymbolFehler> for LeseUrsache {
    fn from(fehler: SymbolFehler) -> Self {
        Self::Symbol(fehler)
    }
}

type Gelesen<'a, T> = Result<T, Roh<'a>>;

/// Eine ganze Zahl aus einem Argument; `stueck` ist das Objekt oder der Pfad, an dem ein
/// Fehler steht.
fn ganze_zahl<'a>(atom: &Atom, stueck: &'a str) -> Gelesen<'a, i64> {
    let kein = |text: String| roh(stueck, SymbolFehler::KeineZahl { text });
    match atom {
        Atom::Zahl(z) => {
            #[expect(clippy::cast_possible_truncation, reason = "geprüft gleich danach")]
            let i = *z as i64;
            #[expect(clippy::cast_precision_loss, reason = "Vergleich mit der Eingabe")]
            let gleich = (i as f64 - z).abs() < f64::EPSILON && z.abs() < 1e12;
            if gleich {
                Ok(i)
            } else {
                Err(kein(z.to_string()))
            }
        }
        Atom::Wort(w) => Err(kein(w.clone())),
        Atom::Text(t) => Err(kein(format!("\"{t}\""))),
    }
}

fn feldwert<'a>(atom: &Atom, stueck: &'a str) -> Gelesen<'a, Feldwert> {
    let zahl = ganze_zahl(atom, stueck)?;
    i32::try_from(zahl)
        .ok()
        .and_then(Feldwert::neu)
        .ok_or_else(|| roh(stueck, SymbolFehler::AusserhalbFeld { zahl }))
}

fn feldmass<'a>(atom: &Atom, stueck: &'a str) -> Gelesen<'a, Feldmass> {
    let zahl = ganze_zahl(atom, stueck)?;
    i32::try_from(zahl)
        .ok()
        .and_then(Feldmass::neu)
        .ok_or_else(|| roh(stueck, SymbolFehler::MassUngueltig { zahl }))
}

fn punkt<'a>(x: &Atom, y: &Atom, stueck: &'a str) -> Gelesen<'a, Feldpunkt> {
    Ok(Feldpunkt {
        x: feldwert(x, stueck)?,
        y: feldwert(y, stueck)?,
    })
}

/// Die Punkte einer Liste `x1, y1, x2, y2, …`; die Anzahl prüft der Aufrufer.
fn punkte<'a>(zahlen: &[Atom], stueck: &'a str) -> Gelesen<'a, Vec<Feldpunkt>> {
    zahlen
        .chunks_exact(2)
        .map(|paar| match paar {
            [x, y] => punkt(x, y, stueck),
            _ => Ok(Feldpunkt::default()),
        })
        .collect()
}

/// Trennt ein `filled` am Ende ab.
fn ohne_fuellung(argumente: &[Atom]) -> (&[Atom], bool) {
    match argumente.split_last() {
        Some((Atom::Wort(w), davor)) if w == GEFUELLT => (davor, true),
        _ => (argumente, false),
    }
}

fn zahlen_fehler<'a>(
    stueck: &'a str,
    form: &'static str,
    erwartet: &'static str,
    gelesen: usize,
) -> Roh<'a> {
    roh(
        stueck,
        SymbolFehler::Zahlen {
            form,
            erwartet,
            gelesen,
        },
    )
}

/// Liest ein Objekt der Auflistung als Form; `stueck` ist sein Text.
#[expect(clippy::too_many_lines, reason = "ein Zweig je Form")]
pub(crate) fn lies_form<'a>(objekt: &Objekt, stueck: &'a str) -> Gelesen<'a, Form> {
    let (zahlen, gefuellt) = ohne_fuellung(&objekt.argumente);
    let ist_flaeche = matches!(objekt.name.as_str(), "rect" | "ellipse" | "polygon");
    if gefuellt && !ist_flaeche {
        let form = if objekt.name == "line" {
            "line"
        } else {
            "text"
        };
        return Err(roh(stueck, SymbolFehler::NichtFuellbar { form }));
    }
    match objekt.name.as_str() {
        "rect" => {
            let [a, b, c, d] = zahlen else {
                return Err(zahlen_fehler(
                    stueck,
                    "rect",
                    t!(
                        "vier Zahlen `x1, y1, x2, y2`",
                        "four numbers `x1, y1, x2, y2`"
                    ),
                    zahlen.len(),
                ));
            };
            Ok(Form::Rechteck {
                von: punkt(a, b, stueck)?,
                bis: punkt(c, d, stueck)?,
                gefuellt,
            })
        }
        "ellipse" => {
            let [a, b, c, d] = zahlen else {
                return Err(zahlen_fehler(
                    stueck,
                    "ellipse",
                    t!(
                        "vier Zahlen `mx, my, rx, ry`",
                        "four numbers `mx, my, rx, ry`"
                    ),
                    zahlen.len(),
                ));
            };
            Ok(Form::Ellipse {
                mitte: punkt(a, b, stueck)?,
                rx: feldmass(c, stueck)?,
                ry: feldmass(d, stueck)?,
                gefuellt,
            })
        }
        "line" | "polygon" => {
            let vieleck = objekt.name == "polygon";
            let fehler = || {
                if vieleck {
                    zahlen_fehler(
                        stueck,
                        "polygon",
                        t!(
                            "mindestens drei Punkte `x1, y1, x2, y2, x3, y3`",
                            "at least three points `x1, y1, x2, y2, x3, y3`"
                        ),
                        zahlen.len(),
                    )
                } else {
                    zahlen_fehler(
                        stueck,
                        "line",
                        t!(
                            "mindestens zwei Punkte `x1, y1, x2, y2`",
                            "at least two points `x1, y1, x2, y2`"
                        ),
                        zahlen.len(),
                    )
                }
            };
            if !zahlen.len().is_multiple_of(2) {
                return Err(fehler());
            }
            let punkte = punkte(zahlen, stueck)?;
            if vieleck {
                Ok(Form::Vieleck {
                    punkte: Punkte::aus(punkte).ok_or_else(fehler)?,
                    gefuellt,
                })
            } else {
                Ok(Form::Linie {
                    punkte: Punkte::aus(punkte).ok_or_else(fehler)?,
                })
            }
        }
        "text" => {
            let fehlt = || roh(stueck, SymbolFehler::TextFehlt);
            let (Some((Atom::Text(inhalt), zahlen)), false) =
                (objekt.argumente.split_last(), gefuellt)
            else {
                return Err(fehlt());
            };
            let [x, y, hoehe] = zahlen else {
                return Err(zahlen_fehler(
                    stueck,
                    "text",
                    t!(
                        "drei Zahlen `x, y, hoehe` vor dem Inhalt",
                        "three numbers `x, y, height` before the content"
                    ),
                    zahlen.len(),
                ));
            };
            let inhalt = Symboltext::lies(inhalt).map_err(|fehler| roh(stueck, fehler))?;
            Ok(Form::Text {
                mitte: punkt(x, y, stueck)?,
                hoehe: feldmass(hoehe, stueck)?,
                inhalt,
            })
        }
        wort => Err(roh(
            stueck,
            SymbolFehler::UnbekannteForm {
                wort: wort.to_owned(),
            },
        )),
    }
}

/// Der Platz aus dem Wert von `pin`.
fn lies_pin<'a>(wert: &Wert, stueck: &'a str) -> Gelesen<'a, Feldpunkt> {
    let unlesbar = || {
        roh(
            stueck,
            SymbolFehler::PlatzUnlesbar {
                text: stueck.to_owned(),
            },
        )
    };
    match wert {
        Wert::Einfach(a) => match a.as_slice() {
            [x, y] => punkt(x, y, stueck),
            _ => Err(unlesbar()),
        },
        _ => Err(unlesbar()),
    }
}

/// Die Größe, an der ein Platz im Symbol hängt: ein Anschluss oder, bei einem
/// Anschluss mit Art (`port a: Flange`), dessen erstes Glied. Die Glieder
/// werden dann alle auf dieses erste abgebildet.
fn platz_anschluss(
    netz: &Modell,
    name: &str,
    glieder: &mut HashMap<GroesseId<Bausteinebene>, GroesseId<Bausteinebene>>,
) -> Option<GroesseId<Bausteinebene>> {
    if let Some(buendel) = netz.buendel_namens(name).filter(|b| b.teil().is_none()) {
        let erstes = buendel.glieder().first()?.auf::<Bausteinebene>();
        for g in buendel.glieder() {
            glieder.insert(g.auf::<Bausteinebene>(), erstes);
        }
        return Some(erstes);
    }
    match netz.bildelement(Bildart::Groesse, name) {
        Some(Bildelement::Groesse(id))
            if netz.groesse(id).is_some_and(crate::Groesse::ist_anschluss) =>
        {
            Some(id.auf::<Bausteinebene>())
        }
        _ => None,
    }
}

/// Was `lies_symbol` über den Baustein wissen muss.
pub(crate) struct Fundstelle<'a> {
    /// Der Text der Datei des Bausteins.
    pub(crate) text: &'a str,
    /// Platz und Metadaten dieser Datei.
    pub(crate) metadaten: &'a Metadaten,
    /// Zeile von `component`.
    pub(crate) zeile: usize,
    /// Zeile von `end` (fehlt es, die letzte Zeile des Bausteins).
    pub(crate) ende: usize,
}

/// Der Name einer `port`-Zeile ohne Laufgröße: `p(x)` ist `p`.
fn portname(name: &str) -> &str {
    name.split_once('(').map_or(name, |(n, _)| n)
}

/// Liest das Symbol eines Bausteins aus seinen Metadaten und löst die Namen in seinem
/// Netz auf. Unlesbare Einträge sind Lesefehler; mit `hinweise` wird ein Platzhalter ohne
/// Größe als Hinweis vermerkt (ohne: stillschweigend ausgelassen, wenn der Baustein
/// eigene Fehler hat und deshalb Größen fehlen können).
pub(crate) fn lies_symbol(
    wo: &Fundstelle<'_>,
    netz: &Modell,
    hinweise: bool,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Symbol, Abbruch> {
    let mut symbol = Symbol::default();
    let stueck = |von: usize, bis: usize| wo.text.get(von..bis).unwrap_or_default();
    let block = wo
        .metadaten
        .behaelter
        .iter()
        .find(|b| b.behaelter.is_some() && b.zeile > wo.zeile && b.zeile <= wo.ende);
    if let Some(paar) = block.and_then(|b| b.block.paare.iter().find(|p| p.schluessel == SYMBOL)) {
        match &paar.wert {
            Wert::Liste(objekte) => {
                for objekt in objekte {
                    let text = stueck(objekt.spanne.von, objekt.spanne.bis);
                    let form = match lies_form(objekt, text) {
                        Ok(form) => form,
                        Err(fehler) => {
                            sammler.melde(fehler)?;
                            continue;
                        }
                    };
                    let stelle = stelle_von(
                        wo.text,
                        sammler.karten,
                        objekt.spanne.von,
                        objekt.spanne.bis,
                    );
                    if let Form::Text { inhalt, .. } = &form {
                        for name in inhalt.groessen() {
                            let schluessel = gefaltet(name).into_owned();
                            if symbol.groessen.contains_key(&schluessel) {
                                continue;
                            }
                            if let Some(id) = netz.groesse_id(name) {
                                symbol.groessen.insert(schluessel, id.auf());
                            } else if hinweise {
                                sammler.hinweis(Hinweis {
                                    stelle,
                                    ursache: Hinweisursache::SymbolOhneGroesse {
                                        name: name.to_owned(),
                                    },
                                });
                            }
                        }
                    }
                    symbol.formen.push(Symbolform { form, stelle });
                }
            }
            _ => sammler.melde(roh(
                stueck(paar.spanne.von, paar.spanne.bis),
                SymbolFehler::AuflistungErwartet,
            ))?,
        }
    }
    for knoten in &wo.metadaten.knoten {
        if knoten.wort != ANSCHLUSS || knoten.zeile <= wo.zeile || knoten.zeile > wo.ende {
            continue;
        }
        let Some(paar) = knoten
            .anhang
            .block
            .paare
            .iter()
            .find(|p| p.schluessel == PIN)
        else {
            continue;
        };
        let text = stueck(paar.spanne.von, paar.spanne.bis);
        let ort = match lies_pin(&paar.wert, text) {
            Ok(ort) => ort,
            Err(fehler) => {
                sammler.melde(fehler)?;
                continue;
            }
        };
        let Some(anschluss) = platz_anschluss(netz, portname(&knoten.name), &mut symbol.glieder)
        else {
            continue;
        };
        if symbol.plaetze.iter().any(|p| p.anschluss == anschluss) {
            continue;
        }
        let stelle = stelle_von(wo.text, sammler.karten, paar.spanne.von, paar.spanne.bis);
        symbol.plaetze.push(Anschlussplatz {
            anschluss,
            ort,
            stelle,
        });
    }
    Ok(symbol)
}

/// Die Namen in den Platzhaltern der Texte, die in `inhalt` stehen (eine Zeile oder ein
/// ganzer Block), als Stücke von `inhalt` (ohne `name` und `component`): für Verweise,
/// Umbenennen und Auskunft. Ein Kommentar zählt nicht.
pub(crate) fn platzhalter_der_zeile(inhalt: &str) -> Vec<&str> {
    let mut namen = Vec::new();
    let mut ab = 0;
    while let Some(i) = inhalt.get(ab..).and_then(|r| r.find("text(")) {
        let start = ab + i;
        ab = start + "text(".len();
        let vorher = inhalt.get(..start).and_then(|v| v.chars().next_back());
        if vorher.is_some_and(|z| z.is_alphanumeric() || z == '_') {
            continue;
        }
        let Some(anfang) = inhalt.get(ab..).and_then(|r| r.find('"')) else {
            break;
        };
        let mut rest_von = ab + anfang + 1;
        while let Some(stelle) = inhalt.get(rest_von..).and_then(|r| r.find(['{', '}', '"'])) {
            let pos = rest_von + stelle;
            let ab_hier = inhalt.get(pos..).unwrap_or_default();
            if ab_hier.starts_with('"') {
                rest_von = pos + 1;
                break;
            }
            if ab_hier.starts_with("{{") || ab_hier.starts_with("}}") {
                rest_von = pos + 2;
            } else if let Some(nach) = ab_hier.strip_prefix('{') {
                let Some(ende) = nach.find('}') else {
                    rest_von = inhalt.len();
                    break;
                };
                let name = nach.get(..ende).unwrap_or_default();
                let lang = name.len();
                let name_t = name.trim();
                if !name_t.is_empty() && name_t != "name" && name_t != "component" {
                    let lead = name.len() - name.trim_start().len();
                    if let Some(s) = inhalt.get(pos + 1 + lead..pos + 1 + lead + name_t.len()) {
                        namen.push(s);
                    }
                }
                rest_von = pos + 1 + lang + 1;
            } else {
                rest_von = pos + 1;
            }
        }
        ab = rest_von;
    }
    namen
}
