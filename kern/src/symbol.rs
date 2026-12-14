//! Das Symbol eines Bausteins: wie seine Teile im Bild aussehen, wie es im Text steht.
//!
//! Ein Abschnitt `symbol … ende` im Baustein nennt je Zeile eine Form oder den Platz eines
//! Anschlusses:
//!
//! ```text
//! component Stufe
//!     port T [N*m] "Drehmoment am Ritzel"
//!     symbol
//!         rect -100, -60, 100, 60
//!         ellipse  -30, 0, 40, 40
//!         line    -100, 0, -70, 0
//!         polygon  60, -20, 90, 0, 60, 20 filled
//!         text     0, -80, 14 "{name}"
//!         port T: -100, 0
//!     end
//! end
//! ```
//!
//! Die Zahlen sind ganze Zahlen im Feld von -100 bis 100 ([`Feldwert`]; `x` nach rechts,
//! `y` nach unten wie im Bild). Es gibt fünf Formen ([`Form`]), gezeichnet in der
//! Reihenfolge des Texts; hinter `rect`, `ellipse` und `polygon` darf `filled`
//! stehen. Halbachsen einer Ellipse und die Schrifthöhe eines Texts sind Maße von 1 bis 200
//! ([`Feldmass`]). Farben, Strichstärken und Drehung stehen nicht im Text.
//!
//! Der Inhalt eines Texts ([`Symboltext`]) trägt Platzhalter in geschweiften Klammern:
//! `{name}` ist der Name des Teils, `{component}` der des Bausteins, `{x}` der Wert der
//! Größe `x` des Bausteins (diese beiden Wörter gehen vor einer Größe gleichen Namens).
//! Eine geschweifte Klammer selbst schreibt man doppelt.
//!
//! Der Kern liest das Symbol, prüft die Namen und reicht es durch
//! ([`crate::Baustein::symbol`]); er rechnet nichts damit. Das Modell ist mit und ohne
//! Abschnitt dasselbe. Eine Zeile, die sich nicht lesen lässt, ein zweiter Abschnitt im
//! selben Baustein, ein Abschnitt ohne `end` und ein Abschnitt außerhalb eines Bausteins
//! sind Lesefehler ([`SymbolFehler`]); sie lassen Baustein und Modell sonst unberührt. Ein
//! Platz für eine Größe, die kein Anschluss des Bausteins ist, ein zweiter Platz für
//! denselben Anschluss und ein Platzhalter ohne Größe sind Hinweise
//! ([`crate::bild::Hinweisursache`]).
//!
//! Geändert wird das Symbol am [`crate::quelltext::Quelltext`]
//! ([`crate::quelltext::Quelltext::setze_symbol`] und die Befehle für einzelne Formen).

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::ausdruck::gefaltet;
use crate::bild::{Abschnitt, Bildart, Bildelement, Hinweis, Hinweisursache, RohBild};
use crate::id::{Bausteinebene, GroesseId};
use crate::lesen::{Abbruch, LeseUrsache, Roh, Sammler, erstes_wort, roh};
use crate::modell::Modell;
use crate::textstelle::{Spanne, Stelle};

/// Das Schlüsselwort, mit dem der Abschnitt beginnt.
pub const SYMBOL: &str = "symbol";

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

/// Eine Form im Symbol. Ihre [`fmt::Display`]-Ausgabe ist ihre Zeile im Text (ohne
/// Einrückung).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Form {
    /// `rect x1, y1, x2, y2`: zwei gegenüberliegende Ecken.
    Rechteck {
        /// Eine Ecke.
        von: Feldpunkt,
        /// Die gegenüberliegende.
        bis: Feldpunkt,
        /// Ob es gefüllt gezeichnet wird.
        gefuellt: bool,
    },
    /// `ellipse mx, my, rx, ry`: Mitte und Halbachsen.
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
    /// `line x1, y1, x2, y2, …`: ein Linienzug.
    Linie {
        /// Seine Punkte.
        punkte: Punkte<2>,
    },
    /// `polygon x1, y1, …`: geschlossen.
    Vieleck {
        /// Seine Ecken.
        punkte: Punkte<3>,
        /// Ob es gefüllt gezeichnet wird.
        gefuellt: bool,
    },
    /// `text x, y, hoehe "Inhalt"`.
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

    /// Was hinter dem Wort der Form steht: die Zahlen und `filled` oder der Inhalt.
    pub(crate) fn rest(&self) -> String {
        let fuellung = |gefuellt: &bool| if *gefuellt { " filled" } else { "" };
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
            } => format!("{mitte}, {hoehe} \"{inhalt}\""),
        }
    }
}

impl fmt::Display for Form {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.wort(), self.rest())
    }
}

/// Eine Form des Symbols mit der Zeile, in der sie steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbolform {
    /// Die Form.
    pub form: Form,
    /// Ihre Zeile im Text, vom Wort der Form bis zum letzten Zeichen.
    pub stelle: Stelle,
}

/// Der Platz eines Anschlusses im Symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anschlussplatz {
    /// Der Anschluss in der Beschreibung des Bausteins.
    pub anschluss: GroesseId<Bausteinebene>,
    /// Sein Platz.
    pub ort: Feldpunkt,
    /// Seine Zeile im Text.
    pub stelle: Stelle,
}

/// Das Symbol eines Bausteins, wie es im Text steht ([`crate::Baustein::symbol`]).
#[derive(Debug, Clone, Default)]
pub struct Symbol {
    formen: Vec<Symbolform>,
    plaetze: Vec<Anschlussplatz>,
    groessen: HashMap<String, GroesseId<Bausteinebene>>,
    abschnitt: Option<Abschnitt>,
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

    /// Wo der Abschnitt steht; `None` ohne Abschnitt.
    #[must_use]
    pub fn abschnitt(&self) -> Option<Abschnitt> {
        self.abschnitt
    }

    /// Ob der Baustein kein eigenes Symbol hat (kein Abschnitt oder keine lesbare Zeile):
    /// Die Oberfläche zeichnet dann ihren Kasten.
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.formen.is_empty() && self.plaetze.is_empty()
    }
}

/// Lesefehler am Abschnitt `symbol`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SymbolFehler {
    /// Ein zweiter Abschnitt `symbol` im selben Baustein.
    ZweiterAbschnitt,
    /// Dem Abschnitt fehlt sein `end`.
    EndeFehlt,
    /// `symbol :` am Zeilenanfang: gemeint ist ein Name, `symbol` ist dort aber das
    /// Schlüsselwort des Abschnitts.
    AlsName,
    /// Ein Abschnitt `symbol` außerhalb eines Bausteins.
    AusserhalbBaustein,
    /// Eine Zeile im Abschnitt beginnt weder mit einer der fünf Formen noch mit
    /// `port`.
    UnbekannteForm {
        /// Das erste Wort der Zeile.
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
    /// `filled` hinter einer Form, die keine Fläche hat.
    NichtFuellbar {
        /// Das Wort der Form.
        form: &'static str,
    },
    /// Dem Text fehlt sein Inhalt in Anführungszeichen, oder dahinter steht noch etwas.
    TextFehlt,
    /// Eine einzelne geschweifte Klammer oder ein leerer Platzhalter im Inhalt eines
    /// Texts.
    Klammer,
    /// Ein Anführungszeichen oder ein Zeilenumbruch im Inhalt eines Texts.
    TextZeichen,
    /// Der Platz eines Anschlusses ist nicht `x, y` mit zwei ganzen Zahlen.
    PlatzUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
}

impl fmt::Display for SymbolFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZweiterAbschnitt => {
                schreibe!(
                    f,
                    "der Baustein hat schon einen Abschnitt `symbol`; die Zeilen in den ersten verschieben",
                    "the component already has a `symbol` section; move the lines into the first one"
                )
            }
            Self::EndeFehlt => schreibe!(
                f,
                "dem Abschnitt `symbol` fehlt `end`",
                "the section `symbol` lacks `end`"
            ),
            Self::AlsName => schreibe!(
                f,
                "`symbol` ist ein Schlüsselwort und beginnt den Abschnitt des Symbols; als \
                 Name steht es direkt vor dem Doppelpunkt (`symbol:`)",
                "`symbol` is a keyword and starts the section of the symbol; as a \
                 name it stands directly before the colon (`symbol:`)"
            ),
            Self::AusserhalbBaustein => {
                schreibe!(
                    f,
                    "ein Abschnitt `symbol` steht nur in einem Baustein",
                    "a `symbol` section only goes in a component"
                )
            }
            Self::UnbekannteForm { wort } => schreibe!(
                f,
                "\"{wort}\" ist keine Form im Abschnitt `symbol` (rect, ellipse, line, \
                 polygon, text) und nicht `port`",
                "\"{wort}\" is not a shape in the section `symbol` (rect, ellipse, line, \
                 polygon, text) and not `port`"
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
                 und nichts dahinter",
                "`text` needs its content in quotes after the three numbers \
                 and nothing after it"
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
                "\"{text}\" ist kein Platz; erwartet sind zwei ganze Zahlen `x, y`",
                "\"{text}\" is not a place; expected are two integers `x, y`"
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

/// Eine gelesene Zeile des Abschnitts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Symbolzeile<'a> {
    /// Eine Form.
    Form(Form),
    /// Der Platz eines Anschlusses: sein Name (ohne Leerraum am Rand) und der Punkt.
    Platz { name: &'a str, ort: Feldpunkt },
}

fn ganze_zahl(text: &str) -> Result<i64, Roh<'_>> {
    let stueck = text.trim();
    stueck.parse::<i64>().map_err(|_| {
        roh(
            if stueck.is_empty() { text } else { stueck },
            SymbolFehler::KeineZahl {
                text: stueck.to_owned(),
            },
        )
    })
}

fn feldwert(text: &str) -> Result<Feldwert, Roh<'_>> {
    let zahl = ganze_zahl(text)?;
    i32::try_from(zahl)
        .ok()
        .and_then(Feldwert::neu)
        .ok_or_else(|| roh(text.trim(), SymbolFehler::AusserhalbFeld { zahl }))
}

fn feldmass(text: &str) -> Result<Feldmass, Roh<'_>> {
    let zahl = ganze_zahl(text)?;
    i32::try_from(zahl)
        .ok()
        .and_then(Feldmass::neu)
        .ok_or_else(|| roh(text.trim(), SymbolFehler::MassUngueltig { zahl }))
}

/// Die Punkte einer Liste `x1, y1, x2, y2, …`; die Anzahl der Zahlen prüft der Aufrufer.
fn punkte<'a>(zahlen: &[&'a str]) -> Result<Vec<Feldpunkt>, Roh<'a>> {
    zahlen
        .chunks_exact(2)
        .map(|paar| match paar {
            [x, y] => Ok(Feldpunkt {
                x: feldwert(x)?,
                y: feldwert(y)?,
            }),
            _ => Ok(Feldpunkt::default()),
        })
        .collect()
}

/// Die Einträge einer Liste mit Kommas; leer für einen leeren Text.
fn liste(text: &str) -> Vec<&str> {
    if text.trim().is_empty() {
        Vec::new()
    } else {
        text.split(',').collect()
    }
}

/// Trennt ein `filled` am Ende ab.
fn ohne_fuellung(rest: &str) -> (&str, bool) {
    let rest = rest.trim_end();
    if let Some(davor) = rest.strip_suffix(GEFUELLT)
        && davor.ends_with(|z: char| z.is_whitespace() || z == ',')
    {
        return (davor.trim_end(), true);
    }
    (rest, false)
}

/// Der Fehler einer Form, die nicht die Zahlen hat, die sie braucht.
fn zahlen_fehler<'a>(
    wort: &'a str,
    rest: &'a str,
    form: &'static str,
    erwartet: &'static str,
    gelesen: usize,
) -> Roh<'a> {
    roh(
        if rest.is_empty() { wort } else { rest },
        SymbolFehler::Zahlen {
            form,
            erwartet,
            gelesen,
        },
    )
}

/// `port name: x, y`.
fn lies_platz<'a>(
    wort: &'a str,
    rest: &'a str,
    inhalt: &'a str,
) -> Result<Symbolzeile<'a>, Roh<'a>> {
    let Some((name, nach)) = rest.split_once(':') else {
        return Err(roh(
            if rest.is_empty() { wort } else { rest },
            LeseUrsache::DoppelpunktFehlt,
        ));
    };
    let name = name.trim();
    if name.is_empty() {
        return Err(roh(wort, LeseUrsache::NameFehlt));
    }
    let stueck = nach.trim();
    let unlesbar = || {
        roh(
            if stueck.is_empty() { inhalt } else { stueck },
            SymbolFehler::PlatzUnlesbar {
                text: stueck.to_owned(),
            },
        )
    };
    let (x, y) = stueck.split_once(',').ok_or_else(unlesbar)?;
    if y.contains(',') {
        return Err(unlesbar());
    }
    Ok(Symbolzeile::Platz {
        name,
        ort: Feldpunkt {
            x: feldwert(x)?,
            y: feldwert(y)?,
        },
    })
}

/// `rect x1, y1, x2, y2` und `ellipse mx, my, rx, ry`, je mit `filled` dahinter.
fn lies_vier<'a>(wort: &'a str, rest: &'a str, ellipse: bool) -> Result<Form, Roh<'a>> {
    let (zahlen, gefuellt) = ohne_fuellung(rest);
    let zahlen = liste(zahlen);
    let [a, b, c, d] = zahlen.as_slice() else {
        let (form, erwartet) = if ellipse {
            (
                "ellipse",
                t!(
                    "vier Zahlen `mx, my, rx, ry`",
                    "four numbers `mx, my, rx, ry`"
                ),
            )
        } else {
            (
                "rect",
                t!(
                    "vier Zahlen `x1, y1, x2, y2`",
                    "four numbers `x1, y1, x2, y2`"
                ),
            )
        };
        return Err(zahlen_fehler(wort, rest, form, erwartet, zahlen.len()));
    };
    let erster = Feldpunkt {
        x: feldwert(a)?,
        y: feldwert(b)?,
    };
    Ok(if ellipse {
        Form::Ellipse {
            mitte: erster,
            rx: feldmass(c)?,
            ry: feldmass(d)?,
            gefuellt,
        }
    } else {
        Form::Rechteck {
            von: erster,
            bis: Feldpunkt {
                x: feldwert(c)?,
                y: feldwert(d)?,
            },
            gefuellt,
        }
    })
}

/// `line x1, y1, …` und `polygon x1, y1, …` (mit `filled` dahinter).
fn lies_zug<'a>(wort: &'a str, rest: &'a str, vieleck: bool) -> Result<Form, Roh<'a>> {
    let (zahlen, gefuellt) = ohne_fuellung(rest);
    if gefuellt && !vieleck {
        return Err(roh(rest, SymbolFehler::NichtFuellbar { form: "line" }));
    }
    let zahlen = liste(zahlen);
    let fehler = || {
        let (form, erwartet) = if vieleck {
            (
                "polygon",
                t!(
                    "mindestens drei Punkte `x1, y1, x2, y2, x3, y3`",
                    "at least three points `x1, y1, x2, y2, x3, y3`"
                ),
            )
        } else {
            (
                "line",
                t!(
                    "mindestens zwei Punkte `x1, y1, x2, y2`",
                    "at least two points `x1, y1, x2, y2`"
                ),
            )
        };
        zahlen_fehler(wort, rest, form, erwartet, zahlen.len())
    };
    if !zahlen.len().is_multiple_of(2) {
        return Err(fehler());
    }
    let punkte = punkte(&zahlen)?;
    Ok(if vieleck {
        Form::Vieleck {
            punkte: Punkte::aus(punkte).ok_or_else(fehler)?,
            gefuellt,
        }
    } else {
        Form::Linie {
            punkte: Punkte::aus(punkte).ok_or_else(fehler)?,
        }
    })
}

/// `text x, y, hoehe "Inhalt"`.
fn lies_text<'a>(wort: &'a str, rest: &'a str) -> Result<Form, Roh<'a>> {
    let fehlt = || {
        roh(
            if rest.is_empty() { wort } else { rest },
            SymbolFehler::TextFehlt,
        )
    };
    let (zahlen, ab) = rest.split_once('"').ok_or_else(fehlt)?;
    let inhalt_text = ab.trim_end().strip_suffix('"').ok_or_else(fehlt)?;
    let zahlen = liste(zahlen);
    let [x, y, hoehe] = zahlen.as_slice() else {
        return Err(zahlen_fehler(
            wort,
            rest,
            "text",
            t!(
                "drei Zahlen `x, y, hoehe` vor dem Inhalt",
                "three numbers `x, y, height` before the content"
            ),
            zahlen.len(),
        ));
    };
    let inhalt = Symboltext::lies(inhalt_text).map_err(|fehler| roh(inhalt_text, fehler))?;
    Ok(Form::Text {
        mitte: Feldpunkt {
            x: feldwert(x)?,
            y: feldwert(y)?,
        },
        hoehe: feldmass(hoehe)?,
        inhalt,
    })
}

/// Liest eine Zeile des Abschnitts aus ihrem Inhalt (ohne Kommentar und Leerraum am
/// Rand).
pub(crate) fn lies_symbolzeile(inhalt: &str) -> Result<Symbolzeile<'_>, Roh<'_>> {
    let (wort, rest) = erstes_wort(inhalt);
    let form = match wort {
        ANSCHLUSS => return lies_platz(wort, rest, inhalt),
        "rect" => lies_vier(wort, rest, false)?,
        "ellipse" => lies_vier(wort, rest, true)?,
        "line" => lies_zug(wort, rest, false)?,
        "polygon" => lies_zug(wort, rest, true)?,
        "text" => lies_text(wort, rest)?,
        _ => {
            return Err(roh(
                wort,
                SymbolFehler::UnbekannteForm {
                    wort: wort.to_owned(),
                },
            ));
        }
    };
    Ok(Symbolzeile::Form(form))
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

/// Liest das Symbol eines Bausteins aus seinem Abschnitt und löst die Namen in seinem
/// Netz auf. Unlesbare Zeilen sind Lesefehler; mit `hinweise` werden ein Platz ohne
/// Anschluss, ein doppelter Platz und ein Platzhalter ohne Größe als Hinweis vermerkt
/// (ohne: stillschweigend ausgelassen, wenn der Baustein eigene Fehler hat und deshalb
/// Größen fehlen können).
pub(crate) fn lies_symbol(
    abschnitt: &RohBild<'_>,
    netz: &Modell,
    hinweise: bool,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Symbol, Abbruch> {
    let Some(kopf) = &abschnitt.kopf else {
        return Ok(Symbol::default());
    };
    let mut symbol = Symbol {
        formen: Vec::with_capacity(abschnitt.zeilen.len()),
        plaetze: Vec::new(),
        groessen: HashMap::new(),
        glieder: HashMap::new(),
        abschnitt: Some(Abschnitt {
            datei: kopf.datei,
            zeilen: Spanne {
                erste: kopf.nummer,
                letzte: abschnitt.ende.max(kopf.nummer),
            },
        }),
    };
    for zeile in &abschnitt.zeilen {
        let gelesen = match lies_symbolzeile(zeile.ganz) {
            Ok(gelesen) => gelesen,
            Err(fehler) => {
                sammler.melde(fehler)?;
                continue;
            }
        };
        let stelle = sammler.karten.stelle(zeile.ganz);
        match gelesen {
            Symbolzeile::Form(form) => {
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
            Symbolzeile::Platz { name, ort } => {
                let anschluss = platz_anschluss(netz, name, &mut symbol.glieder);
                let Some(anschluss) = anschluss else {
                    if hinweise {
                        sammler.hinweis(Hinweis {
                            stelle,
                            ursache: Hinweisursache::SymbolOhneAnschluss {
                                name: name.to_owned(),
                            },
                        });
                    }
                    continue;
                };
                if let Some(erster) = symbol.plaetze.iter().find(|p| p.anschluss == anschluss) {
                    if hinweise {
                        sammler.hinweis(Hinweis {
                            stelle,
                            ursache: Hinweisursache::SymbolDoppelt {
                                name: name.to_owned(),
                                erster: erster.stelle,
                            },
                        });
                    }
                    continue;
                }
                symbol.plaetze.push(Anschlussplatz {
                    anschluss,
                    ort,
                    stelle,
                });
            }
        }
    }
    Ok(symbol)
}

/// Die Namen in den Platzhaltern einer Zeile `text` des Abschnitts als Stücke der Zeile
/// (ohne Leerraum am Rand, ohne `name` und `component`): für Verweise, Umbenennen und
/// Auskunft. Leer für jede andere Zeile.
pub(crate) fn platzhalter_der_zeile(inhalt: &str) -> Vec<&str> {
    let mut namen = Vec::new();
    if erstes_wort(inhalt).0 != "text" {
        return namen;
    }
    let Some((_, mut rest)) = inhalt.split_once('"') else {
        return namen;
    };
    while let Some(stelle) = rest.find(['{', '}', '"']) {
        let ab = rest.get(stelle..).unwrap_or_default();
        if ab.starts_with('"') {
            break;
        }
        if let Some(nach) = ab.strip_prefix("{{").or_else(|| ab.strip_prefix("}}")) {
            rest = nach;
        } else if let Some(nach) = ab.strip_prefix('{') {
            let Some((name, nach)) = nach.split_once('}') else {
                break;
            };
            let name = name.trim();
            if !name.is_empty() && name != "name" && name != "component" {
                namen.push(name);
            }
            rest = nach;
        } else {
            rest = ab.get(1..).unwrap_or_default();
        }
    }
    namen
}
