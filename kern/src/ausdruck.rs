//! Formeln: lesen, auswerten und exakt ableiten.
//!
//! Formeln liegen als Baum vor. Ableitungen entstehen symbolisch und nicht über
//! Differenzenquotienten, damit Vorzeichen und Exponenten ohne Rundungsfehler stimmen.
//!
//! Grammatik (von schwach nach stark bindend):
//! ```text
//! summe     = produkt (("+" | "-") produkt)*
//! produkt   = vorzeichen (("*" | "/") vorzeichen)*
//! vorzeichen= "-" vorzeichen | potenz
//! potenz    = atom ("^" vorzeichen)?          rechtsassoziativ, bindet stärker als "-"
//! atom      = zahl | konstante | name | funktion "(" summe ")" | "(" summe ")"
//!           | ("min" | "max") "(" summe "," summe ")"
//!           | feldteil                       siehe [`Feldknoten`]
//! name      = buchstabe (buchstabe | ziffer | "_")*
//! ```
//! Buchstaben und Ziffern sind die von Unicode ([`char::is_alphabetic`],
//! [`char::is_alphanumeric`]), also auch `ü`, `ß` oder `σ`. Kombinierende Zeichen
//! (U+0300 bis U+036F) sind in Namen verboten, damit `ü` als ein Zeichen und `u` mit
//! Trema nie zwei verschiedene Namen sind. Funktionsnamen bleiben ASCII.
//!
//! `pi` und `π` sind dieselbe Konstante ([`KONSTANTEN`]) und kein Größenname; eine Größe
//! dieser Namen lehnt der [`crate::ModellBauer`] ab.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::id::{Ebene, GroesseId, Modellebene};

mod feld;

pub use feld::{FELDFUNKTIONEN, Feldknoten, HOECHSTE_ORDNUNG, Kennart, Ordnung, Schwelle};

/// Namen, die in Formeln die Konstante π sind und daher keine Größe benennen können.
pub const KONSTANTEN: [&str; 2] = ["pi", "π"];

/// Ob ein Name vor `(` eine Funktion ist; sonst ist `w(L)` der Wert eines Verlaufs an einer
/// Stelle.
#[must_use]
pub fn ist_funktionsname(name: &str) -> bool {
    Funktion::aus_name(name).is_some()
        || Extrem::aus_name(name).is_some()
        || FELDFUNKTIONEN.contains(&name)
        || crate::werkzeug::abtasten::Abtastart::aus_name(name).is_some()
}

/// `true` für ein kombinierendes Zeichen (U+0300 bis U+036F), das in Namen verboten ist.
#[must_use]
pub fn ist_kombinierend(zeichen: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&zeichen)
}

/// `true`, wenn ein Name mit diesem Zeichen beginnen darf: ein Buchstabe.
fn ist_namensanfang(zeichen: char) -> bool {
    zeichen.is_alphabetic()
}

/// `true`, wenn das Zeichen nach dem ersten in einem Namen stehen darf.
fn ist_namenszeichen(zeichen: char) -> bool {
    zeichen.is_alphanumeric() || zeichen == '_'
}

/// `true`, wenn `name` ein gültiger Name einer Größe ist: ein Buchstabe, dann Buchstaben,
/// Ziffern und `_`, ohne kombinierende Zeichen. Die einzige Stelle dieser Regel.
#[must_use]
pub fn ist_groessenname(name: &str) -> bool {
    let mut zeichen = name.chars();
    zeichen.next().is_some_and(ist_namensanfang) && zeichen.all(ist_namenszeichen)
}

/// Zeichen, die wie ein anderes aussehen und in Namen als dieses gelesen werden: Mikro als
/// griechisches My, Ohm als Omega, Kelvin als K, Ångström als Å. Die einzige Stelle dieser
/// Zuordnung; `µ` von der deutschen Tastatur und `μ` aus Unterlagen sind so eine Größe.
pub const DOPPELGAENGER: [(char, char); 4] = [
    ('\u{b5}', '\u{3bc}'),
    ('\u{2126}', '\u{3a9}'),
    ('\u{212a}', 'K'),
    ('\u{212b}', '\u{c5}'),
];

/// Zeichen aus Unterlagen, die in Formeln als ihr ASCII-Gegenstück gelesen werden:
/// geschützte Leerzeichen als Leerzeichen, das Minuszeichen als `-`, Malpunkte als `*`.
pub const FORMELZEICHEN: [(char, char); 5] = [
    ('\u{a0}', ' '),
    ('\u{202f}', ' '),
    ('\u{2212}', '-'),
    ('\u{b7}', '*'),
    ('\u{22c5}', '*'),
];

fn ersetze<'a>(text: &'a str, tabellen: &[&[(char, char)]]) -> Cow<'a, str> {
    let ersatz = |z: char| {
        tabellen
            .iter()
            .flat_map(|tabelle| tabelle.iter())
            .find(|(von, _)| *von == z)
            .map(|(_, zu)| *zu)
    };
    // Alle Ersatzzeichen liegen außerhalb von ASCII; der häufige Fall kostet so fast nichts.
    if !text.is_ascii() && text.chars().any(|z| ersatz(z).is_some()) {
        Cow::Owned(text.chars().map(|z| ersatz(z).unwrap_or(z)).collect())
    } else {
        Cow::Borrowed(text)
    }
}

/// Der Name mit gefalteten [`DOPPELGAENGER`]n, so wie er im Modell steht und gesucht wird.
/// Jedes Zeichen wird durch genau eines ersetzt, Stellen in Zeichen bleiben gleich.
#[must_use]
pub fn gefaltet(name: &str) -> Cow<'_, str> {
    ersetze(name, &[&DOPPELGAENGER])
}

/// Stelle des ersten kombinierenden Zeichens in `text`, in Zeichen gezählt.
#[must_use]
pub fn kombinierendes_zeichen(text: &str) -> Option<usize> {
    text.chars().position(ist_kombinierend)
}

/// Einstellige Funktionen, die in Formeln erlaubt sind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Funktion {
    /// Sinus (Bogenmaß).
    Sin,
    /// Kosinus (Bogenmaß).
    Cos,
    /// Tangens (Bogenmaß).
    Tan,
    /// Exponentialfunktion.
    Exp,
    /// Natürlicher Logarithmus.
    Ln,
    /// Quadratwurzel.
    Sqrt,
    /// Arkussinus, Hauptwert in `[-pi/2, pi/2]`.
    Asin,
    /// Arkuskosinus, Hauptwert in `[0, pi]`.
    Acos,
    /// Arkustangens, Hauptwert in `(-pi/2, pi/2)`.
    Atan,
    /// Betrag. Hat bei null einen Knick; die Ableitung folgt dem Zweig am Ort.
    Abs,
}

/// Zweistellige Auswahl `min(a, b)` oder `max(a, b)`. Die Ableitung folgt dem gewählten
/// Zweig; bei Gleichstand gilt `a` für `min` und `b` für `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extrem {
    /// Der kleinere Wert.
    Min,
    /// Der größere Wert.
    Max,
}

impl Extrem {
    fn aus_name(name: &str) -> Option<Self> {
        match name {
            "min" => Some(Self::Min),
            "max" => Some(Self::Max),
            _ => None,
        }
    }

    /// Name, wie er in Formeln steht.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
        }
    }

    pub(crate) fn wert(self, a: f64, b: f64) -> f64 {
        // Ein NaN bleibt NaN, statt still durch den anderen Wert ersetzt zu werden.
        if a.is_nan() || b.is_nan() {
            return f64::NAN;
        }
        match self {
            Self::Min => {
                if a <= b {
                    a
                } else {
                    b
                }
            }
            Self::Max => {
                if a <= b {
                    b
                } else {
                    a
                }
            }
        }
    }
}

impl Funktion {
    fn aus_name(name: &str) -> Option<Self> {
        Some(match name {
            "sin" => Self::Sin,
            "cos" => Self::Cos,
            "tan" => Self::Tan,
            "exp" => Self::Exp,
            "ln" => Self::Ln,
            "sqrt" => Self::Sqrt,
            "asin" => Self::Asin,
            "acos" => Self::Acos,
            "atan" => Self::Atan,
            "abs" => Self::Abs,
            _ => return None,
        })
    }

    /// Name der Funktion, wie er in Formeln steht.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Exp => "exp",
            Self::Ln => "ln",
            Self::Sqrt => "sqrt",
            Self::Asin => "asin",
            Self::Acos => "acos",
            Self::Atan => "atan",
            Self::Abs => "abs",
        }
    }

    pub(crate) fn wert(self, x: f64) -> f64 {
        match self {
            Self::Sin => x.sin(),
            Self::Cos => x.cos(),
            Self::Tan => x.tan(),
            Self::Exp => x.exp(),
            Self::Ln => x.ln(),
            Self::Sqrt => x.sqrt(),
            Self::Asin => x.asin(),
            Self::Acos => x.acos(),
            Self::Atan => x.atan(),
            Self::Abs => x.abs(),
        }
    }
}

/// Ein Ausdruck über Größen eines Modells.
#[derive(Debug, Clone, PartialEq)]
pub enum Ausdruck<E: Ebene = Modellebene> {
    /// Feste Zahl.
    Zahl(f64),
    /// Die Konstante π, benannt, damit sie als `pi` geschrieben wird.
    Pi,
    /// Zahl mit Einheit, `9.81[m/s^2]`: geschrieben, wie sie dasteht, gerechnet in SI.
    ZahlMitEinheit {
        /// Die Zahl, wie sie dasteht.
        zahl: f64,
        /// Die Einheit als Text, wie sie dasteht.
        einheit: Arc<str>,
        /// Der Wert in SI.
        si: f64,
    },
    /// Wert einer Größe.
    Groesse(GroesseId<E>),
    /// Einstelliges Minus.
    Neg(Box<Ausdruck<E>>),
    /// Summe.
    Add(Box<Ausdruck<E>>, Box<Ausdruck<E>>),
    /// Differenz.
    Sub(Box<Ausdruck<E>>, Box<Ausdruck<E>>),
    /// Produkt.
    Mul(Box<Ausdruck<E>>, Box<Ausdruck<E>>),
    /// Quotient.
    Div(Box<Ausdruck<E>>, Box<Ausdruck<E>>),
    /// Potenz, Basis hoch Exponent.
    Pot(Box<Ausdruck<E>>, Box<Ausdruck<E>>),
    /// Einstellige Funktion.
    Fkt(Funktion, Box<Ausdruck<E>>),
    /// `min(a, b)` oder `max(a, b)`.
    Extrem(Extrem, Box<Ausdruck<E>>, Box<Ausdruck<E>>),
    /// Fallweise: `dann`, wenn `links <= rechts`, sonst `else`. Entsteht nur beim Ableiten
    /// von `min`, `max` und `abs` und wird nicht gelesen.
    Zweig {
        /// Linke Seite des Vergleichs.
        links: Box<Ausdruck<E>>,
        /// Rechte Seite des Vergleichs.
        rechts: Box<Ausdruck<E>>,
        /// Wert, wenn `links <= rechts`.
        dann: Box<Ausdruck<E>>,
        /// Wert sonst.
        sonst: Box<Ausdruck<E>>,
    },
    /// `faktor * innen + versatz`: `innen` in eine andere Einheit umgerechnet, meist eine
    /// Größe oder Zahl von ihrer Einheit in SI (siehe [`crate::einheit`]). Entsteht beim
    /// Anlegen eines Blocks und beim Umstellen, wird nicht gelesen und wie `innen`
    /// geschrieben: Der Text bleibt, wie er dasteht, nur der Wert ist umgerechnet.
    Umgerechnet {
        /// Der umgerechnete Ausdruck.
        innen: Box<Ausdruck<E>>,
        /// Faktor.
        faktor: f64,
        /// Versatz (nur bei `°C` nicht null).
        versatz: f64,
    },
    /// Ein Teil über Verläufe: Ableitung, Wert an einer Stelle, Kennwert, Integral,
    /// erste Stelle, Sprung (siehe [`Feldknoten`]).
    Feld(Box<Feldknoten<E>>),
}

use Ausdruck::{
    Add, Div, Extrem as Ext, Feld, Fkt, Groesse, Mul, Neg, Pi, Pot, Sub, Umgerechnet, Zahl,
    ZahlMitEinheit, Zweig,
};

/// `faktor * innen + versatz`; ohne Umrechnung `innen` selbst, eine Zahl gefaltet.
pub(crate) fn umgerechnet<E: Ebene>(innen: Ausdruck<E>, faktor: f64, versatz: f64) -> Ausdruck<E> {
    if versatz == 0.0 && (faktor - 1.0).abs() <= 4.0 * f64::EPSILON {
        return innen;
    }
    match innen {
        Umgerechnet {
            innen,
            faktor: f2,
            versatz: v2,
        } => umgerechnet(*innen, faktor * f2, faktor * v2 + versatz),
        innen => Umgerechnet {
            innen: Box::new(innen),
            faktor,
            versatz,
        },
    }
}

/// `dann`, wenn `links <= rechts`, sonst `else`.
fn zweig(links: Ausdruck, rechts: Ausdruck, dann: Ausdruck, sonst: Ausdruck) -> Ausdruck {
    Zweig {
        links: Box::new(links),
        rechts: Box::new(rechts),
        dann: Box::new(dann),
        sonst: Box::new(sonst),
    }
}

/// `true`, wenn `x` genau den Wert `goal` hat. Gedacht für die Vereinfachung mit 0 und 1.
#[expect(
    clippy::float_cmp,
    reason = "Vereinfachung nur bei exakt 0 oder 1, Rundung ist hier gewollt ausgeschlossen"
)]
fn ist(x: f64, ziel: f64) -> bool {
    x == ziel
}

fn add(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    match (&a, &b) {
        (Zahl(x), Zahl(y)) => Zahl(x + y),
        (Zahl(x), _) if ist(*x, 0.0) => b,
        (_, Zahl(y)) if ist(*y, 0.0) => a,
        _ => Add(Box::new(a), Box::new(b)),
    }
}

fn sub(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    match (&a, &b) {
        (Zahl(x), Zahl(y)) => Zahl(x - y),
        (_, Zahl(y)) if ist(*y, 0.0) => a,
        (Zahl(x), _) if ist(*x, 0.0) => neg(b),
        _ => Sub(Box::new(a), Box::new(b)),
    }
}

fn mul(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    match (&a, &b) {
        (Zahl(x), Zahl(y)) => Zahl(x * y),
        (Zahl(x), _) | (_, Zahl(x)) if ist(*x, 0.0) => Zahl(0.0),
        (Zahl(x), _) if ist(*x, 1.0) => b,
        (_, Zahl(y)) if ist(*y, 1.0) => a,
        _ => Mul(Box::new(a), Box::new(b)),
    }
}

fn div(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    match (&a, &b) {
        (Zahl(x), _) if ist(*x, 0.0) => Zahl(0.0),
        (_, Zahl(y)) if ist(*y, 1.0) => a,
        _ => Div(Box::new(a), Box::new(b)),
    }
}

fn pot(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    match &b {
        Zahl(y) if ist(*y, 1.0) => a,
        Zahl(y) if ist(*y, 0.0) => Zahl(1.0),
        _ => Pot(Box::new(a), Box::new(b)),
    }
}

/// Summe zweier vereinfachter Ausdrücke, vereinfacht. Jede Regel nimmt ein Minus weg.
fn einfach_add(x: Ausdruck, y: Ausdruck) -> Ausdruck {
    match (x, y) {
        (Zahl(p), Zahl(q)) if (p + q).is_finite() => Zahl(p + q),
        (Zahl(p), y) if ist(p, 0.0) => y,
        (x, Zahl(q)) if ist(q, 0.0) => x,
        (x, Zahl(q)) if q < 0.0 => einfach_sub(x, Zahl(-q)),
        (x, Neg(y)) => einfach_sub(x, *y),
        (Neg(x), y) => einfach_sub(y, *x),
        (x, y) => Add(Box::new(x), Box::new(y)),
    }
}

/// Differenz zweier vereinfachter Ausdrücke, vereinfacht.
fn einfach_sub(x: Ausdruck, y: Ausdruck) -> Ausdruck {
    match (x, y) {
        (Zahl(p), Zahl(q)) if (p - q).is_finite() => Zahl(p - q),
        (x, Zahl(q)) if ist(q, 0.0) => x,
        (Zahl(p), y) if ist(p, 0.0) => einfach_neg(y),
        (x, Zahl(q)) if q < 0.0 => einfach_add(x, Zahl(-q)),
        (x, Neg(y)) => einfach_add(x, *y),
        (x, y) => Sub(Box::new(x), Box::new(y)),
    }
}

/// Minus eines vereinfachten Ausdrucks: Zahlen gefaltet, doppeltes Minus aufgehoben.
fn einfach_neg(a: Ausdruck) -> Ausdruck {
    match a {
        Zahl(x) => Zahl(-x),
        Neg(innen) => *innen,
        andere => Neg(Box::new(andere)),
    }
}

/// `sqrt(1 - a^2)`, für die Ableitungen von `asin` und `acos`.
fn wurzel_eins_minus_quadrat(a: &Ausdruck) -> Ausdruck {
    Fkt(
        Funktion::Sqrt,
        Box::new(sub(Zahl(1.0), pot(a.clone(), Zahl(2.0)))),
    )
}

fn neg<E: Ebene>(a: Ausdruck<E>) -> Ausdruck<E> {
    match a {
        Zahl(x) => Zahl(-x),
        Neg(innen) => *innen,
        andere => Neg(Box::new(andere)),
    }
}

impl<E: Ebene> Ausdruck<E> {
    /// Wert des Ausdrucks. `belegung` liefert den Wert einer Größe.
    ///
    /// Gibt `None` zurück, wenn eine Größe ohne Wert vorkommt. Ein nicht endliches
    /// Ergebnis (etwa `ln` einer negativen Zahl) wird als `NaN` oder unendlich zurückgegeben
    /// und muss vom Aufrufer geprüft werden.
    pub fn wert<F>(&self, belegung: &F) -> Option<f64>
    where
        F: Fn(GroesseId<E>) -> Option<f64>,
    {
        Some(match self {
            Zahl(x) => *x,
            Pi => std::f64::consts::PI,
            ZahlMitEinheit { si, .. } => *si,
            Groesse(id) => belegung(*id)?,
            Neg(a) => -a.wert(belegung)?,
            Add(a, b) => a.wert(belegung)? + b.wert(belegung)?,
            Sub(a, b) => a.wert(belegung)? - b.wert(belegung)?,
            Mul(a, b) => a.wert(belegung)? * b.wert(belegung)?,
            Div(a, b) => a.wert(belegung)? / b.wert(belegung)?,
            Pot(a, b) => a.wert(belegung)?.powf(b.wert(belegung)?),
            Fkt(f, a) => f.wert(a.wert(belegung)?),
            Ext(e, a, b) => e.wert(a.wert(belegung)?, b.wert(belegung)?),
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                if links.wert(belegung)? <= rechts.wert(belegung)? {
                    dann.wert(belegung)?
                } else {
                    sonst.wert(belegung)?
                }
            }
            Umgerechnet {
                innen,
                faktor,
                versatz,
            } => {
                let w = faktor * innen.wert(belegung)?;
                // Ohne Versatz nichts addieren: `-0.0 + 0.0` wäre `+0.0` und kehrte das
                // Vorzeichen eines unendlichen Kehrwerts um; das Programm in `rechnen`
                // addiert auch nichts.
                if *versatz == 0.0 { w } else { w + versatz }
            }
            // Ein Teil über Verläufe hat ohne gelösten Verlauf keinen Wert.
            Feld(_) => return None,
        })
    }
}

impl Ausdruck {
    /// Exakte partielle Ableitung nach der Größe `nach`, leicht vereinfacht.
    #[must_use]
    pub fn ableitung(&self, nach: GroesseId) -> Ausdruck {
        match self {
            Zahl(_) | Pi | ZahlMitEinheit { .. } => Zahl(0.0),
            Groesse(id) => Zahl(if *id == nach { 1.0 } else { 0.0 }),
            Neg(a) => neg(a.ableitung(nach)),
            Add(a, b) => add(a.ableitung(nach), b.ableitung(nach)),
            Sub(a, b) => sub(a.ableitung(nach), b.ableitung(nach)),
            Mul(a, b) => add(
                mul(a.ableitung(nach), (**b).clone()),
                mul((**a).clone(), b.ableitung(nach)),
            ),
            Div(a, b) => {
                // (a/b)' = a'/b - a*b'/b^2
                let links = div(a.ableitung(nach), (**b).clone());
                let rechts = div(
                    mul((**a).clone(), b.ableitung(nach)),
                    pot((**b).clone(), Zahl(2.0)),
                );
                sub(links, rechts)
            }
            Pot(a, b) => {
                let da = a.ableitung(nach);
                let db = b.ableitung(nach);
                if matches!(db, Zahl(d) if ist(d, 0.0)) {
                    // Der Exponent hängt nicht von `nach` ab (eine Zahl oder eine andere
                    // Größe): (a^b)' = b * a^(b-1) * a'. Das ist an a = 0 endlich (b >= 1)
                    // und teilt nicht durch a.
                    mul(
                        mul(
                            (**b).clone(),
                            pot((**a).clone(), sub((**b).clone(), Zahl(1.0))),
                        ),
                        da,
                    )
                } else {
                    // (a^b)' = a^b * (b' * ln a + b * a'/a)
                    let innen = add(
                        mul(db, Fkt(Funktion::Ln, a.clone())),
                        mul((**b).clone(), div(da, (**a).clone())),
                    );
                    mul(self.clone(), innen)
                }
            }
            Fkt(f, a) => {
                let aussen = match f {
                    Funktion::Sin => Fkt(Funktion::Cos, a.clone()),
                    Funktion::Cos => neg(Fkt(Funktion::Sin, a.clone())),
                    Funktion::Tan => div(Zahl(1.0), pot(Fkt(Funktion::Cos, a.clone()), Zahl(2.0))),
                    Funktion::Exp => self.clone(),
                    Funktion::Ln => div(Zahl(1.0), (**a).clone()),
                    Funktion::Sqrt => div(Zahl(0.5), self.clone()),
                    // asin' = 1/sqrt(1 - a^2), acos' = -1/sqrt(1 - a^2), atan' = 1/(1 + a^2)
                    Funktion::Asin => div(Zahl(1.0), wurzel_eins_minus_quadrat(a)),
                    Funktion::Acos => neg(div(Zahl(1.0), wurzel_eins_minus_quadrat(a))),
                    Funktion::Atan => div(Zahl(1.0), add(Zahl(1.0), pot((**a).clone(), Zahl(2.0)))),
                    // abs' = 1 für a >= 0, sonst -1.
                    Funktion::Abs => zweig(Zahl(0.0), (**a).clone(), Zahl(1.0), Zahl(-1.0)),
                };
                mul(aussen, a.ableitung(nach))
            }
            Ext(e, a, b) => {
                let (da, db) = (a.ableitung(nach), b.ableitung(nach));
                match e {
                    Extrem::Min => zweig((**a).clone(), (**b).clone(), da, db),
                    Extrem::Max => zweig((**a).clone(), (**b).clone(), db, da),
                }
            }
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => zweig(
                (**links).clone(),
                (**rechts).clone(),
                dann.ableitung(nach),
                sonst.ableitung(nach),
            ),
            Umgerechnet { innen, faktor, .. } => mul(Zahl(*faktor), innen.ableitung(nach)),
            // Ableitungen über Verläufe rechnet der Löser der Verläufe selbst; hier gibt es
            // keine, also auch keine falsche Zahl.
            Feld(_) => Zahl(f64::NAN),
        }
    }
}

impl<E: Ebene> Ausdruck<E> {
    /// Alle Größen, die im Ausdruck vorkommen, aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn groessen(&self) -> Vec<GroesseId<E>> {
        let mut gefunden = BTreeSet::new();
        self.sammle(&mut gefunden);
        gefunden.into_iter().collect()
    }

    /// Derselbe Ausdruck mit anderen Kennungen: `neu` übersetzt jede Größe. Für die
    /// Verwendung eines Bausteins, dessen Formeln einmal gelesen und je Teil nur umbenannt
    /// werden. `None`, wenn `neu` eine Größe nicht kennt.
    pub(crate) fn umbenannt<F: Ebene>(
        &self,
        neu: &impl Fn(GroesseId<E>) -> Option<GroesseId<F>>,
    ) -> Option<Ausdruck<F>> {
        let b = |a: &Self| a.umbenannt(neu).map(Box::new);
        Some(match self {
            Zahl(x) => Zahl(*x),
            Pi => Pi,
            ZahlMitEinheit { zahl, einheit, si } => ZahlMitEinheit {
                zahl: *zahl,
                einheit: Arc::clone(einheit),
                si: *si,
            },
            Groesse(id) => Groesse(neu(*id)?),
            Neg(a) => Neg(b(a)?),
            Fkt(f, a) => Fkt(*f, b(a)?),
            Add(x, y) => Add(b(x)?, b(y)?),
            Sub(x, y) => Sub(b(x)?, b(y)?),
            Mul(x, y) => Mul(b(x)?, b(y)?),
            Div(x, y) => Div(b(x)?, b(y)?),
            Pot(x, y) => Pot(b(x)?, b(y)?),
            Ext(e, x, y) => Ext(*e, b(x)?, b(y)?),
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => Zweig {
                links: b(links)?,
                rechts: b(rechts)?,
                dann: b(dann)?,
                sonst: b(sonst)?,
            },
            Umgerechnet {
                innen,
                faktor,
                versatz,
            } => Umgerechnet {
                innen: b(innen)?,
                faktor: *faktor,
                versatz: *versatz,
            },
            Feld(k) => Feld(Box::new(k.umbenannt(neu)?)),
        })
    }

    /// Die Verläufe, deren Ableitung (`der(w)`, `der(w, n)`) im Ausdruck vorkommt,
    /// aufsteigend und ohne Doppelte.
    #[must_use]
    pub fn abgeleitete(&self) -> Vec<GroesseId<E>> {
        let mut gefunden = BTreeSet::new();
        self.sammle_abgeleitete(&mut gefunden);
        gefunden.into_iter().collect()
    }

    fn sammle_abgeleitete(&self, ziel: &mut BTreeSet<GroesseId<E>>) {
        match self {
            Zahl(_) | Pi | ZahlMitEinheit { .. } | Groesse(_) => {}
            Umgerechnet { innen: a, .. } | Neg(a) | Fkt(_, a) => a.sammle_abgeleitete(ziel),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pot(a, b) | Ext(_, a, b) => {
                a.sammle_abgeleitete(ziel);
                b.sammle_abgeleitete(ziel);
            }
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                for t in [links, rechts, dann, sonst] {
                    t.sammle_abgeleitete(ziel);
                }
            }
            Feld(k) => k.abgeleitet(ziel),
        }
    }

    /// `true`, wenn eine Zahl mit Einheit vorkommt.
    #[must_use]
    pub fn hat_einheit(&self) -> bool {
        match self {
            ZahlMitEinheit { .. } => true,
            Zahl(_) | Pi | Groesse(_) => false,
            Neg(a) | Fkt(_, a) | Umgerechnet { innen: a, .. } => a.hat_einheit(),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pot(a, b) | Ext(_, a, b) => {
                a.hat_einheit() || b.hat_einheit()
            }
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => [links, rechts, dann, sonst].iter().any(|t| t.hat_einheit()),
            Feld(k) => k.hat_einheit(),
        }
    }

    /// Wie oft die Größe `quantity` im Ausdruck vorkommt.
    #[must_use]
    pub fn vorkommen(&self, groesse: GroesseId<E>) -> usize {
        match self {
            Zahl(_) | Pi | ZahlMitEinheit { .. } => 0,
            Groesse(id) => usize::from(*id == groesse),
            Neg(a) | Fkt(_, a) | Umgerechnet { innen: a, .. } => a.vorkommen(groesse),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pot(a, b) | Ext(_, a, b) => {
                a.vorkommen(groesse) + b.vorkommen(groesse)
            }
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                links.vorkommen(groesse)
                    + rechts.vorkommen(groesse)
                    + dann.vorkommen(groesse)
                    + sonst.vorkommen(groesse)
            }
            Feld(k) => k.vorkommen(groesse),
        }
    }

    /// Anzahl der Knoten des Baums: Zahlen, Größen, Rechenzeichen und Funktionen.
    #[must_use]
    pub fn knoten(&self) -> usize {
        match self {
            Zahl(_) | Pi | ZahlMitEinheit { .. } | Groesse(_) => 1,
            // Unsichtbar: zählt wie der Ausdruck darin.
            Umgerechnet { innen, .. } => innen.knoten(),
            Neg(a) | Fkt(_, a) => 1 + a.knoten(),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pot(a, b) | Ext(_, a, b) => {
                1 + a.knoten() + b.knoten()
            }
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => 1 + links.knoten() + rechts.knoten() + dann.knoten() + sonst.knoten(),
            Feld(k) => k.knoten(),
        }
    }

    /// `true`, wenn ein Teil über Verläufe (`der`, Stellenwert, Kennwert …) vorkommt.
    #[must_use]
    pub fn hat_feldknoten(&self) -> bool {
        match self {
            Zahl(_) | Pi | ZahlMitEinheit { .. } | Groesse(_) => false,
            Umgerechnet { innen: a, .. } | Neg(a) | Fkt(_, a) => a.hat_feldknoten(),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pot(a, b) | Ext(_, a, b) => {
                a.hat_feldknoten() || b.hat_feldknoten()
            }
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => [links, rechts, dann, sonst]
                .into_iter()
                .any(|t| t.hat_feldknoten()),
            Feld(_) => true,
        }
    }
}

impl Ausdruck {
    /// Derselbe Ausdruck, nur so weit vereinfacht, dass umgestellte Formeln lesbar bleiben:
    /// Rechnungen nur mit Zahlen gefaltet (wenn das Ergebnis endlich ist), `x*1`, `1*x`,
    /// `x/1`, `x+0`, `0+x`, `x-0`, `x^1` weggelassen, `--x` zu `x`, `0-x` zu `-x`,
    /// `a+(-b)` zu `a-b`, `-a+b` zu `b-a` und `a-(-b)` zu `a+b`; ebenso mit negativen
    /// Zahlen, `x + -2` zu `x - 2`. `pi` bleibt stehen. Kein Ausmultiplizieren, kein Kürzen, und
    /// `0*x` bleibt stehen, weil es für unendliches `x` nicht 0 ist. Funktionen von Zahlen
    /// bleiben stehen, damit etwa `ln(2)` lesbar bleibt. Jede Regel erhält den Wert.
    #[must_use]
    pub fn vereinfacht(&self) -> Ausdruck {
        let falte = |wert: f64, sonst: Ausdruck| {
            if wert.is_finite() { Zahl(wert) } else { sonst }
        };
        let kiste = Box::new;
        match self {
            Zahl(x) => Zahl(*x),
            Pi => Pi,
            ZahlMitEinheit { .. } => self.clone(),
            Groesse(id) => Groesse(*id),
            Neg(a) => einfach_neg(a.vereinfacht()),
            Fkt(f, a) => Fkt(*f, kiste(a.vereinfacht())),
            Add(x, y) => einfach_add(x.vereinfacht(), y.vereinfacht()),
            Sub(x, y) => einfach_sub(x.vereinfacht(), y.vereinfacht()),
            Mul(x, y) => match (x.vereinfacht(), y.vereinfacht()) {
                (Zahl(p), Zahl(q)) => falte(p * q, Mul(kiste(Zahl(p)), kiste(Zahl(q)))),
                (Zahl(p), y) if ist(p, 1.0) => y,
                (x, Zahl(q)) if ist(q, 1.0) => x,
                (x, y) => Mul(kiste(x), kiste(y)),
            },
            Div(x, y) => match (x.vereinfacht(), y.vereinfacht()) {
                (Zahl(p), Zahl(q)) => falte(p / q, Div(kiste(Zahl(p)), kiste(Zahl(q)))),
                (x, Zahl(q)) if ist(q, 1.0) => x,
                (x, y) => Div(kiste(x), kiste(y)),
            },
            Pot(x, y) => match (x.vereinfacht(), y.vereinfacht()) {
                (Zahl(p), Zahl(q)) => falte(p.powf(q), Pot(kiste(Zahl(p)), kiste(Zahl(q)))),
                (x, Zahl(q)) if ist(q, 1.0) => x,
                (x, y) => Pot(kiste(x), kiste(y)),
            },
            Ext(e, x, y) => Ext(*e, kiste(x.vereinfacht()), kiste(y.vereinfacht())),
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => zweig(
                links.vereinfacht(),
                rechts.vereinfacht(),
                dann.vereinfacht(),
                sonst.vereinfacht(),
            ),
            Umgerechnet {
                innen,
                faktor,
                versatz,
            } => umgerechnet(innen.vereinfacht(), *faktor, *versatz),
            Feld(k) => Feld(Box::new(k.vereinfacht())),
        }
    }
}

impl<E: Ebene> Ausdruck<E> {
    pub(crate) fn sammle(&self, ziel: &mut BTreeSet<GroesseId<E>>) {
        match self {
            Zahl(_) | Pi | ZahlMitEinheit { .. } => {}
            Groesse(id) => {
                ziel.insert(*id);
            }
            Neg(a) | Fkt(_, a) | Umgerechnet { innen: a, .. } => a.sammle(ziel),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pot(a, b) | Ext(_, a, b) => {
                a.sammle(ziel);
                b.sammle(ziel);
            }
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                for teil in [links, rechts, dann, sonst] {
                    teil.sammle(ziel);
                }
            }
            Feld(k) => k.sammle(ziel),
        }
    }

    /// `true`, wenn der Ausdruck nach seiner Bauart nie negativ wird: aus positiven Zahlen
    /// und Größen (`positiv`), Beträgen, Wurzeln und `exp` über Summe, Produkt, Quotient,
    /// Potenz einer positiven Basis, `min` und `max`. Ein Nachweis mit solchen Seiten ist
    /// eine Auslastung, auch wenn darin eine Größe mit Vorzeichen steht (`abs(M)/W`).
    pub(crate) fn ist_positiv(&self, positiv: &dyn Fn(GroesseId<E>) -> bool) -> bool {
        match self {
            Zahl(x) => *x > 0.0,
            ZahlMitEinheit { si, .. } => *si > 0.0,
            Pi | Fkt(Funktion::Abs | Funktion::Exp | Funktion::Sqrt, _) => true,
            Groesse(id) => positiv(*id),
            Neg(_) | Sub(..) | Feld(_) | Fkt(..) => false,
            Add(a, b) | Mul(a, b) | Div(a, b) | Ext(Extrem::Min, a, b) => {
                a.ist_positiv(positiv) && b.ist_positiv(positiv)
            }
            Ext(Extrem::Max, a, b) => a.ist_positiv(positiv) || b.ist_positiv(positiv),
            Pot(a, _) => a.ist_positiv(positiv),
            Zweig { dann, sonst, .. } => dann.ist_positiv(positiv) && sonst.ist_positiv(positiv),
            Umgerechnet {
                innen,
                faktor,
                versatz,
            } => *faktor > 0.0 && *versatz >= 0.0 && innen.ist_positiv(positiv),
        }
    }

    /// Schreibt den Ausdruck mit Namen, in der Schreibweise des Textformats und mit so
    /// wenig Klammern wie nötig: Wieder gelesen ergibt der Text denselben Baum. `name`
    /// übersetzt eine Größe in ihren Namen.
    pub fn schreibe<'a, F>(&'a self, name: &'a F) -> impl fmt::Display + 'a
    where
        F: Fn(GroesseId<E>) -> Option<&'a str>,
    {
        Schreiber {
            ausdruck: self,
            name,
        }
    }
}

struct Schreiber<'a, E: Ebene, F> {
    ausdruck: &'a Ausdruck<E>,
    name: &'a F,
}

/// Bindungsstärke eines Ausdrucks beim Schreiben, wie beim Lesen: Summe 1, Produkt 2,
/// Minus 3, Potenz 4, Zahl, Größe, `pi` und Funktion 5. Eine negative Zahl schreibt sich
/// mit Minus.
fn rang<E: Ebene>(a: &Ausdruck<E>) -> u8 {
    match a {
        Umgerechnet { innen, .. } => rang(innen),
        Zahl(x) if x.is_sign_negative() => 3,
        Zahl(_)
        | ZahlMitEinheit { .. }
        | Pi
        | Groesse(_)
        | Fkt(..)
        | Ext(..)
        | Zweig { .. }
        | Feld(_) => 5,
        Pot(..) => 4,
        Neg(_) => 3,
        Mul(..) | Div(..) => 2,
        Add(..) | Sub(..) => 1,
    }
}

impl<'a, E: Ebene, F> Schreiber<'a, E, F>
where
    F: Fn(GroesseId<E>) -> Option<&'a str>,
{
    /// Schreibt `a`, in Klammern, wenn es schwächer bindet als `mindestens`. Ein Minus
    /// rechts eines Rechenzeichens steht immer in Klammern (`a - (-b)`, `2^(-x)`).
    fn teil(
        &self,
        f: &mut fmt::Formatter<'_>,
        a: &'a Ausdruck<E>,
        mindestens: u8,
        rechts: bool,
    ) -> fmt::Result {
        let teil = Schreiber {
            ausdruck: a,
            name: self.name,
        };
        let r = rang(a);
        if r < mindestens || (rechts && r == 3) {
            write!(f, "({teil})")
        } else {
            write!(f, "{teil}")
        }
    }

    /// Ein Teilausdruck ohne äußere Klammern, etwa als Argument einer Funktion.
    fn ohne(&self, a: &'a Ausdruck<E>) -> Schreiber<'a, E, F> {
        Schreiber {
            ausdruck: a,
            name: self.name,
        }
    }

    fn zwei(
        &self,
        f: &mut fmt::Formatter<'_>,
        (l, links): (&'a Ausdruck<E>, u8),
        zeichen: &str,
        (r, rechts): (&'a Ausdruck<E>, u8),
    ) -> fmt::Result {
        self.teil(f, l, links, false)?;
        write!(f, "{zeichen}")?;
        self.teil(f, r, rechts, true)
    }
}

impl<'a, E: Ebene, F> fmt::Display for Schreiber<'a, E, F>
where
    F: Fn(GroesseId<E>) -> Option<&'a str>,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.ausdruck {
            Zahl(x) => write!(f, "{x}"),
            ZahlMitEinheit { zahl, einheit, .. } => write!(f, "{zahl}[{einheit}]"),
            Pi => write!(f, "pi"),
            Groesse(id) => match (self.name)(*id) {
                Some(n) => write!(f, "{n}"),
                None => write!(f, "{id:?}"),
            },
            Umgerechnet { innen, .. } => write!(f, "{}", self.ohne(innen)),
            Neg(a) => {
                write!(f, "-")?;
                self.teil(f, a, 3, false)
            }
            // Links gebunden: rechts eine Stufe stärker, damit a-(b-c) und a/(b*c) bleiben.
            Add(a, b) => self.zwei(f, (a, 1), " + ", (b, 2)),
            Sub(a, b) => self.zwei(f, (a, 1), " - ", (b, 2)),
            Mul(a, b) => self.zwei(f, (a, 2), "*", (b, 3)),
            Div(a, b) => self.zwei(f, (a, 2), "/", (b, 3)),
            // Rechts gebunden: a^b^c ist a^(b^c); die Basis ist ein Atom.
            Pot(a, b) => self.zwei(f, (a, 5), "^", (b, 4)),
            Fkt(funktion, a) => write!(
                f,
                "{}({})",
                funktion.name(),
                Schreiber {
                    ausdruck: a,
                    name: self.name,
                }
            ),
            Ext(e, a, b) => write!(f, "{}({}, {})", e.name(), self.ohne(a), self.ohne(b)),
            // Nur für Fehlersuche, nicht wieder lesbar.
            Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => schreibe!(
                f,
                "[{} wenn {} <= {}, sonst {}]",
                "[{} if {} <= {}, else {}]",
                self.ohne(dann),
                self.ohne(links),
                self.ohne(rechts),
                self.ohne(sonst)
            ),
            Feld(k) => {
                feld::schreibe(
                    f,
                    k,
                    &|f, a| write!(f, "{}", self.ohne(a)),
                    &|f, g| match (self.name)(g) {
                        Some(n) => write!(f, "{n}"),
                        None => write!(f, "{g:?}"),
                    },
                )
            }
        }
    }
}

/// Fehler beim Lesen einer Formel. `stelle` zählt Zeichen (nicht Bytes) ab 0 vom Beginn
/// der Formel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormelFehler {
    /// Nach einer vollständigen Formel folgt noch Text.
    UnerwartetesZeichen {
        /// Stelle des Zeichens.
        stelle: usize,
    },
    /// Eine geöffnete Klammer wird nicht geschlossen.
    KlammerFehlt {
        /// Stelle, an der die Klammer erwartet wurde.
        stelle: usize,
    },
    /// An dieser Stelle muss eine Zahl, eine Größe oder eine Klammer stehen.
    WertErwartet {
        /// Stelle des Fehlers.
        stelle: usize,
    },
    /// Die Formel endet, obwohl noch ein Wert fehlt.
    EndeZuFrueh {
        /// Länge der Formel.
        stelle: usize,
    },
    /// Eine Ziffernfolge ist keine gültige Zahl.
    KeineZahl {
        /// Beginn der Zahl.
        stelle: usize,
        /// Der gelesene Text.
        text: String,
    },
    /// `min` und `max` brauchen zwei Werte, durch ein Komma getrennt.
    KommaFehlt {
        /// Stelle, an der das Komma erwartet wurde.
        stelle: usize,
    },
    /// Ein Name vor einer Klammer ist keine bekannte Funktion.
    UnbekannteFunktion {
        /// Beginn des Namens.
        stelle: usize,
        /// Der Name.
        name: String,
    },
    /// Eine Funktion einer Skizze steht in der alten Form `f(Skizze, …)`; sie heißt jetzt
    /// `Skizze.f(…)`.
    FunktionsformVeraltet {
        /// Beginn des Namens.
        stelle: usize,
        /// Der Name der Funktion.
        name: String,
    },
    /// Eine Zahl ist nicht endlich, etwa `1e400`, oder ein Wert aus [`lies_zahl`] ergibt
    /// keine endliche Zahl, etwa `1/0`.
    ZahlNichtEndlich {
        /// Beginn der Zahl.
        stelle: usize,
        /// Der gelesene Text.
        text: String,
    },
    /// Die Formel ist tiefer geschachtelt als [`HOECHSTE_TIEFE`].
    ZuTief {
        /// Stelle, an der die Grenze überschritten wurde.
        stelle: usize,
    },
    /// Eine Größe ist im Modell nicht angelegt.
    UnbekannteGroesse {
        /// Beginn des Namens.
        stelle: usize,
        /// Der Name.
        name: String,
    },
    /// Ein Wert ([`lies_zahl`]) enthält einen Namen, der keine Konstante ist.
    GroesseImWert {
        /// Beginn des Namens.
        stelle: usize,
        /// Der Name.
        name: String,
    },
    /// Ein Name enthält ein kombinierendes Zeichen (etwa `u` mit nachgestelltem Trema).
    ZusammengesetztesZeichen {
        /// Stelle des kombinierenden Zeichens.
        stelle: usize,
        /// Der Name bis einschließlich dieses Zeichens.
        name: String,
    },
    /// Die Einheit hinter einer Zahl (`9.81[m/s^2]`) ist nicht lesbar.
    EinheitUnlesbar {
        /// Stelle der öffnenden Klammer.
        stelle: usize,
        /// Was nicht stimmt.
        fehler: crate::einheit::EinheitFehler,
    },
    /// Ein Wert ([`lies_zahl`]) trägt eine Einheit; dort gilt die Einheit der Größe.
    EinheitImWert {
        /// Stelle der öffnenden Klammer.
        stelle: usize,
    },
    /// `der(...)` und `jump(...)` nennen einen Verlauf mit seinem Namen.
    VerlaufErwartet {
        /// Stelle.
        stelle: usize,
    },
    /// Die Ordnung in `der(w, n)` ist keine ganze Zahl von 1 bis 9.
    OrdnungUngueltig {
        /// Stelle.
        stelle: usize,
        /// Der Text.
        text: String,
    },
    /// In `first(...)` fehlt der Vergleich.
    VergleichFehlt {
        /// Stelle.
        stelle: usize,
    },
    /// `integral(q, a, b)` braucht beide Grenzen.
    GrenzeFehlt {
        /// Stelle.
        stelle: usize,
    },
    /// Eine Ergebnisfunktion eines Werkzeugs nimmt keinen Bezugspunkt, etwa
    /// `section_modulus_y(S, P)` oder `area(S, P)`.
    OhneBezugspunkt {
        /// Stelle des zweiten Arguments.
        stelle: usize,
        /// Die Funktion.
        funktion: String,
    },
    /// Eine Ergebnisfunktion mischt beide Achsen einer Skizze mit zwei Einheiten
    /// (`perimeter`, Flächenmomente, Widerstandsmomente).
    ErgebnisGemischt {
        /// Stelle des ersten Arguments.
        stelle: usize,
        /// Die Funktion.
        funktion: String,
    },
    /// Eine Abtastfunktion der Skizze (`top`, `min_x` …) hat nicht die Argumente, die sie
    /// nimmt.
    AbtastargumenteFalsch {
        /// Stelle der öffnenden Klammer.
        stelle: usize,
        /// Die Funktion.
        funktion: String,
        /// Ob die Funktion eine Stelle verlangt.
        mit_stelle: bool,
    },
}

impl FormelFehler {
    /// Stelle des Fehlers in der Formel, ab 0 gezählt.
    #[must_use]
    pub fn stelle(&self) -> usize {
        match self {
            Self::UnerwartetesZeichen { stelle }
            | Self::KlammerFehlt { stelle }
            | Self::WertErwartet { stelle }
            | Self::EndeZuFrueh { stelle }
            | Self::KommaFehlt { stelle }
            | Self::KeineZahl { stelle, .. }
            | Self::ZahlNichtEndlich { stelle, .. }
            | Self::ZuTief { stelle }
            | Self::UnbekannteFunktion { stelle, .. }
            | Self::FunktionsformVeraltet { stelle, .. }
            | Self::UnbekannteGroesse { stelle, .. }
            | Self::GroesseImWert { stelle, .. }
            | Self::ZusammengesetztesZeichen { stelle, .. }
            | Self::EinheitUnlesbar { stelle, .. }
            | Self::VerlaufErwartet { stelle }
            | Self::OrdnungUngueltig { stelle, .. }
            | Self::VergleichFehlt { stelle }
            | Self::GrenzeFehlt { stelle }
            | Self::OhneBezugspunkt { stelle, .. }
            | Self::ErgebnisGemischt { stelle, .. }
            | Self::AbtastargumenteFalsch { stelle, .. }
            | Self::EinheitImWert { stelle } => *stelle,
        }
    }

    /// Derselbe Fehler, die Stelle um `versatz` Zeichen nach hinten geschoben.
    fn verschoben(self, versatz: usize) -> Self {
        self.mit_stelle(|stelle| stelle + versatz)
    }

    /// Rechnet die Stelle von Bytes in Zeichen von `text` um.
    fn in_zeichen(self, text: &str) -> Self {
        self.mit_stelle(|byte| text.get(..byte).map_or(byte, |t| t.chars().count()))
    }

    fn mit_stelle(mut self, neu: impl FnOnce(usize) -> usize) -> Self {
        match &mut self {
            Self::UnerwartetesZeichen { stelle }
            | Self::KlammerFehlt { stelle }
            | Self::WertErwartet { stelle }
            | Self::EndeZuFrueh { stelle }
            | Self::KommaFehlt { stelle }
            | Self::KeineZahl { stelle, .. }
            | Self::ZahlNichtEndlich { stelle, .. }
            | Self::ZuTief { stelle }
            | Self::UnbekannteFunktion { stelle, .. }
            | Self::FunktionsformVeraltet { stelle, .. }
            | Self::UnbekannteGroesse { stelle, .. }
            | Self::GroesseImWert { stelle, .. }
            | Self::ZusammengesetztesZeichen { stelle, .. }
            | Self::EinheitUnlesbar { stelle, .. }
            | Self::VerlaufErwartet { stelle }
            | Self::OrdnungUngueltig { stelle, .. }
            | Self::VergleichFehlt { stelle }
            | Self::GrenzeFehlt { stelle }
            | Self::OhneBezugspunkt { stelle, .. }
            | Self::ErgebnisGemischt { stelle, .. }
            | Self::AbtastargumenteFalsch { stelle, .. }
            | Self::EinheitImWert { stelle } => *stelle = neu(*stelle),
        }
        self
    }
}

/// Was gegen eine nicht angelegte Größe hilft: anlegen, oder für einen Pfad `s1.n` den
/// Namen im Baustein des Teils prüfen.
pub(crate) fn anlegen_hinweis(name: &str) -> String {
    if name.contains('.') {
        t!(
            "den Namen prüfen; die Größen eines Teils stehen in seinem Baustein",
            "check the name; the quantities of a part are in its component"
        )
        .to_owned()
    } else {
        formatiere!(
            "anlegen mit quantity {name} [Einheit] \"Beschreibung\"",
            "define it with quantity {name} [unit] \"description\""
        )
    }
}

impl fmt::Display for FormelFehler {
    #[expect(clippy::too_many_lines, reason = "eine Meldung je Variante")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        schreibe!(f, "Zeichen {}: ", "character {}: ", self.stelle() + 1)?;
        match self {
            Self::UnerwartetesZeichen { .. } => {
                schreibe!(
                    f,
                    "unerwartetes Zeichen; eine Seite einer Formel besteht aus Zahlen, Namen, + - * / ^, runden Klammern, Kommas zwischen Argumenten und Einheiten in [ ], z. B. 2*b^2 + max(c, 1[m])",
                    "unexpected character; one side of a formula consists of numbers, names, + - * / ^, round brackets, commas between arguments and units in [ ], e.g. 2*b^2 + max(c, 1[m])"
                )
            }
            Self::KlammerFehlt { .. } => {
                schreibe!(
                    f,
                    "schließende Klammer fehlt; zu jeder ( gehört eine ) und zu jeder [ eine ], z. B. a = (b + c)*2[mm]",
                    "closing bracket is missing; every ( needs a ) and every [ a ], e.g. a = (b + c)*2[mm]"
                )
            }
            Self::WertErwartet { .. } => schreibe!(
                f,
                "Zahl, Größe oder Klammer erwartet; zwischen zwei Rechenzeichen steht ein Wert, z. B. a = 2*b",
                "number, quantity or bracket expected; a value stands between two operators, e.g. a = 2*b"
            ),
            Self::EndeZuFrueh { .. } => {
                schreibe!(
                    f,
                    "Formel endet zu früh; nach dem letzten Rechenzeichen fehlt ein Wert, z. B. a = b + c",
                    "formula ends too early; a value is missing after the last operator, e.g. a = b + c"
                )
            }
            Self::KommaFehlt { .. } => {
                schreibe!(
                    f,
                    "Komma erwartet, min und max brauchen zwei Werte",
                    "comma expected, min and max need two values"
                )
            }
            Self::KeineZahl { text, .. } => {
                schreibe!(f, "\"{text}\" ist keine Zahl", "\"{text}\" is not a number")
            }
            Self::ZahlNichtEndlich { text, .. } => {
                schreibe!(
                    f,
                    "\"{text}\" ist keine endliche Zahl",
                    "\"{text}\" is not a finite number"
                )
            }
            Self::ZuTief { .. } => schreibe!(
                f,
                "Formel ist tiefer als {HOECHSTE_TIEFE} Stufen geschachtelt",
                "formula is nested deeper than {HOECHSTE_TIEFE} levels"
            ),
            Self::UnbekannteFunktion { name, .. } => schreibe!(
                f,
                "unbekannte Funktion \"{name}\"; bekannt sind z. B. sqrt, exp, ln, sin, cos, tan, abs, min, max",
                "unknown function \"{name}\"; known are e.g. sqrt, exp, ln, sin, cos, tan, abs, min, max"
            ),
            Self::FunktionsformVeraltet { name, .. } => schreibe!(
                f,
                "{name}(Skizze, …) gibt es nicht mehr; die Funktion steht hinter der Skizze: Skizze.{name}(…), z. B. Profil.{name}()",
                "{name}(sketch, …) no longer exists; the function follows the sketch: sketch.{name}(…), e.g. Profile.{name}()"
            ),
            Self::UnbekannteGroesse { name, .. } => {
                schreibe!(
                    f,
                    "Größe \"{name}\" ist nicht angelegt; {}",
                    "quantity \"{name}\" is not defined; {}",
                    anlegen_hinweis(name)
                )
            }
            Self::GroesseImWert { name, .. } => {
                schreibe!(
                    f,
                    "Wert darf keine Größe enthalten: {name}; hier steht eine Zahl mit Einheit, z. B. 20[mm]",
                    "a value must not contain a quantity: {name}; a number with a unit goes here, e.g. 20[mm]"
                )
            }
            Self::ZusammengesetztesZeichen { name, .. } => schreibe!(
                f,
                "\"{name}\" enthält ein kombinierendes Zeichen; bitte das fertige Zeichen verwenden (z. B. ü statt u mit Trema)",
                "\"{name}\" contains a combining character; please use the precomposed character (e.g. ü instead of u with diaeresis)"
            ),
            Self::EinheitUnlesbar { fehler, .. } => write!(f, "{fehler}"),
            Self::VerlaufErwartet { .. } => schreibe!(
                f,
                "hier steht der Name eines Verlaufs, z. B. der(w)",
                "the name of a field is expected here, e.g. der(w)"
            ),
            Self::OrdnungUngueltig { text, .. } => schreibe!(
                f,
                "\"{text}\" ist keine Ordnung von 1 bis {HOECHSTE_ORDNUNG}, z. B. der(w, 2)",
                "\"{text}\" is not an order from 1 to {HOECHSTE_ORDNUNG}, e.g. der(w, 2)"
            ),
            Self::VergleichFehlt { .. } => schreibe!(
                f,
                "first braucht einen Vergleich, z. B. first(omega >= 0.95*omega_0)",
                "first needs a comparison, e.g. first(omega >= 0.95*omega_0)"
            ),
            Self::GrenzeFehlt { .. } => schreibe!(
                f,
                "integral braucht keine oder zwei Grenzen: integral(q) oder integral(q, a, b)",
                "integral takes no or two bounds: integral(q) or integral(q, a, b)"
            ),
            Self::OhneBezugspunkt { funktion, .. } => schreibe!(
                f,
                "{funktion} nimmt keinen Punkt als zweites Argument; einen Bezugspunkt nehmen nur Schwerpunkt und Flächenmomente, z. B. S.inertia_x(P)",
                "{funktion} takes no point as second argument; only centroid and second moments take a reference point, e.g. S.inertia_x(P)"
            ),
            Self::ErgebnisGemischt { funktion, .. } => schreibe!(
                f,
                "{funktion} mischt beide Achsen und gibt es für eine Skizze mit zwei Einheiten oder nur offenen Zügen nicht; sie hat area, centroid_x und centroid_y",
                "{funktion} mixes both axes and does not exist for a sketch with two units or only open chains; it has area, centroid_x and centroid_y"
            ),
            Self::AbtastargumenteFalsch { funktion, .. } if funktion == "ray" => schreibe!(
                f,
                "ray braucht die Skizze, einen Punkt der Skizze und einen Winkel: Skizze.ray(Punkt, phi)",
                "ray needs the sketch, a point of the sketch and an angle: sketch.ray(point, phi)"
            ),
            Self::AbtastargumenteFalsch {
                funktion,
                mit_stelle: true,
                ..
            } => schreibe!(
                f,
                "{funktion} braucht eine Stelle, z. B. {funktion}(Skizze, x) oder {funktion}(Skizze, x, Punkt)",
                "{funktion} needs a place, e.g. {funktion}(sketch, x) or {funktion}(sketch, x, point)"
            ),
            Self::AbtastargumenteFalsch { funktion, .. } => schreibe!(
                f,
                "{funktion} nimmt keine Stelle und keinen Punkt, nur die Skizze: {funktion}(Skizze)",
                "{funktion} takes no place and no point, only the sketch: {funktion}(sketch)"
            ),
            Self::EinheitImWert { .. } => schreibe!(
                f,
                "ein Wert steht in der Einheit seiner Größe, ohne eigene Einheit",
                "a value is given in the unit of its quantity, without its own unit"
            ),
        }
    }
}

impl Error for FormelFehler {}

/// Höchste Schachtelungstiefe einer gelesenen Formel.
///
/// Begrenzt sowohl die Rekursion des Lesers (Klammern, Minus, Exponenten, Funktionen)
/// als auch die Tiefe des entstehenden Baums (lange Ketten wie `a+a+...+a`). Damit
/// bleiben auch [`Ausdruck::wert`], [`Ausdruck::ableitung`] und das Freigeben des Baums
/// in ihrer Rekursion begrenzt, und eine Datei kann keinen Stapelüberlauf auslösen.
pub const HOECHSTE_TIEFE: usize = 200;

/// Ein zweistelliges Rechenzeichen beim Lesen.
type Verknuepfung<E> = fn(Box<Ausdruck<E>>, Box<Ausdruck<E>>) -> Ausdruck<E>;

/// Ausdruck mit der Tiefe seines Baums.
type Knoten<E> = (Ausdruck<E>, usize);

/// Liest eine Formel. `finde` übersetzt den Namen einer Größe in ihre Kennung.
///
/// # Errors
/// [`FormelFehler`] mit der Stelle, an der der Text nicht zur Grammatik passt
/// oder eine Größe nicht angelegt ist, eine Zahl nicht endlich ist oder die Formel
/// tiefer als [`HOECHSTE_TIEFE`] geschachtelt ist.
pub fn lies<E: Ebene, F>(text: &str, finde: &F) -> Result<Ausdruck<E>, FormelFehler>
where
    F: Fn(&str) -> Option<GroesseId<E>>,
{
    // Zeichen für Zeichen ersetzt: Stellen in Zeichen gelten auch für den Originaltext.
    let text = ersetze(text, &[&FORMELZEICHEN, &DOPPELGAENGER]);
    let text = text.as_ref();
    let mut leser = Leser {
        text,
        pos: 0,
        tiefe: 0,
        finde,
    };
    let gelesen = leser.summe().and_then(|(ergebnis, _)| {
        if leser.naechstes().is_some() {
            Err(FormelFehler::UnerwartetesZeichen { stelle: leser.pos })
        } else {
            Ok(ergebnis)
        }
    });
    gelesen.map_err(|fehler| fehler.in_zeichen(text))
}

/// Liest einen konstanten Wert: alles, was die Formelgrammatik kann (Zahlen wie `50e3`,
/// `+ - * / ^`, Klammern, Funktionen, die Konstante `pi`), solange keine Größe vorkommt,
/// etwa `5*pi/180` oder `2^10`. Ein führendes `+` ist erlaubt, Leerraum ebenso. Gedacht für
/// Eingaben von außen, damit es nur eine Grammatik für Zahlen gibt.
///
/// # Errors
/// [`FormelFehler`] wie bei [`lies`]; statt einer nicht angelegten Größe
/// [`FormelFehler::GroesseImWert`], und [`FormelFehler::ZahlNichtEndlich`] für ein nicht
/// endliches Ergebnis wie `1/0`.
pub fn lies_zahl(text: &str) -> Result<f64, FormelFehler> {
    let ohne_plus = text.trim_start().strip_prefix('+').unwrap_or(text);
    let versatz = text.chars().count() - ohne_plus.chars().count();
    let ausdruck: Ausdruck = lies(ohne_plus, &|_| None).map_err(|fehler| match fehler {
        FormelFehler::UnbekannteGroesse { stelle, name } => FormelFehler::GroesseImWert {
            stelle: stelle + versatz,
            name,
        },
        andere => andere.verschoben(versatz),
    })?;
    if let Some(stelle) = ohne_plus.find('[')
        && ausdruck.hat_einheit()
    {
        return Err(FormelFehler::EinheitImWert {
            stelle: ohne_plus
                .get(..stelle)
                .map_or(stelle, |t| t.chars().count())
                + versatz,
        });
    }
    match ausdruck.wert(&|_| None) {
        Some(wert) if wert.is_finite() => Ok(wert),
        Some(_) | None => Err(FormelFehler::ZahlNichtEndlich {
            stelle: 0,
            text: text.trim().to_owned(),
        }),
    }
}

struct Leser<'a, F> {
    text: &'a str,
    pos: usize,
    /// Aktuelle Rekursionstiefe des Lesers.
    tiefe: usize,
    finde: &'a F,
}

impl<E: Ebene, F> Leser<'_, F>
where
    F: Fn(&str) -> Option<GroesseId<E>>,
{
    fn byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn leerraum(&mut self) {
        while self.byte().is_some_and(|z| z.is_ascii_whitespace()) {
            self.pos += 1;
        }
    }

    fn naechstes(&mut self) -> Option<u8> {
        self.leerraum();
        self.byte()
    }

    fn nimm(&mut self, zeichen: u8) -> bool {
        if self.naechstes() == Some(zeichen) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn solange(&mut self, bedingung: impl Fn(u8) -> bool) {
        while self.byte().is_some_and(&bedingung) {
            self.pos += 1;
        }
    }

    /// Das Zeichen an der aktuellen Stelle.
    fn zeichen(&self) -> Option<char> {
        self.text
            .get(self.pos..)
            .and_then(|rest| rest.chars().next())
    }

    fn stueck(&self, start: usize) -> &str {
        // Grenzen liegen immer an Zeichengrenzen, `get` scheitert daher nicht.
        self.text.get(start..self.pos).unwrap_or_default()
    }

    /// Prüft die Baumtiefe eines neuen Knotens.
    fn knoten(&self, ausdruck: Ausdruck<E>, tiefe: usize) -> Result<Knoten<E>, FormelFehler> {
        if tiefe > HOECHSTE_TIEFE {
            return Err(FormelFehler::ZuTief { stelle: self.pos });
        }
        Ok((ausdruck, tiefe))
    }

    /// Führt `schritt` eine Rekursionsstufe tiefer aus.
    fn tiefer(
        &mut self,
        schritt: impl FnOnce(&mut Self) -> Result<Knoten<E>, FormelFehler>,
    ) -> Result<Knoten<E>, FormelFehler> {
        if self.tiefe >= HOECHSTE_TIEFE {
            return Err(FormelFehler::ZuTief { stelle: self.pos });
        }
        self.tiefe += 1;
        let ergebnis = schritt(self);
        self.tiefe -= 1;
        ergebnis
    }

    fn summe(&mut self) -> Result<Knoten<E>, FormelFehler> {
        let (mut links, mut tiefe) = self.produkt()?;
        loop {
            let art: Verknuepfung<E> = if self.nimm(b'+') {
                Add
            } else if self.nimm(b'-') {
                Sub
            } else {
                return Ok((links, tiefe));
            };
            let (rechts, t) = self.produkt()?;
            (links, tiefe) =
                self.knoten(art(Box::new(links), Box::new(rechts)), 1 + tiefe.max(t))?;
        }
    }

    fn produkt(&mut self) -> Result<Knoten<E>, FormelFehler> {
        let (mut links, mut tiefe) = self.vorzeichen()?;
        loop {
            let art: Verknuepfung<E> = if self.nimm(b'*') {
                Mul
            } else if self.nimm(b'/') {
                Div
            } else {
                return Ok((links, tiefe));
            };
            let (rechts, t) = self.vorzeichen()?;
            (links, tiefe) =
                self.knoten(art(Box::new(links), Box::new(rechts)), 1 + tiefe.max(t))?;
        }
    }

    fn vorzeichen(&mut self) -> Result<Knoten<E>, FormelFehler> {
        if self.nimm(b'-') {
            let (innen, t) = self.tiefer(Self::vorzeichen)?;
            return self.knoten(neg(innen), t + 1);
        }
        self.potenz()
    }

    fn potenz(&mut self) -> Result<Knoten<E>, FormelFehler> {
        let (basis, tb) = self.atom()?;
        if self.nimm(b'^') {
            let (hoch, th) = self.tiefer(Self::vorzeichen)?;
            return self.knoten(Pot(Box::new(basis), Box::new(hoch)), 1 + tb.max(th));
        }
        Ok((basis, tb))
    }

    fn klammer_zu(&mut self) -> Result<(), FormelFehler> {
        if self.nimm(b')') {
            Ok(())
        } else {
            Err(FormelFehler::KlammerFehlt { stelle: self.pos })
        }
    }

    fn atom(&mut self) -> Result<Knoten<E>, FormelFehler> {
        match self.naechstes() {
            Some(b'(') => {
                self.pos += 1;
                let innen = self.tiefer(Self::summe)?;
                self.klammer_zu()?;
                Ok(innen)
            }
            Some(z) if z.is_ascii_digit() || z == b'.' => Ok((self.zahl()?, 1)),
            Some(_) if self.zeichen().is_some_and(ist_namensanfang) => self.name(),
            Some(_) => Err(FormelFehler::WertErwartet { stelle: self.pos }),
            None => Err(FormelFehler::EndeZuFrueh { stelle: self.pos }),
        }
    }

    /// Eine Zahl, dahinter wahlweise ihre Einheit in eckigen Klammern: `9.81[m/s^2]`.
    fn zahl(&mut self) -> Result<Ausdruck<E>, FormelFehler> {
        let zahl = self.zahl_wert()?;
        let vor_einheit = self.pos;
        if self.naechstes() != Some(b'[') {
            self.pos = vor_einheit;
            return Ok(Zahl(zahl));
        }
        let start = self.pos;
        let Some(laenge) = self.text.get(start..).and_then(|t| t.find(']')) else {
            return Err(FormelFehler::KlammerFehlt {
                stelle: self.text.len(),
            });
        };
        let text = self.text.get(start + 1..start + laenge).unwrap_or_default();
        self.pos = start + laenge + 1;
        let einheit =
            crate::einheit::lies(text).map_err(|fehler| FormelFehler::EinheitUnlesbar {
                stelle: start,
                fehler,
            })?;
        let si = einheit.in_si(zahl);
        if !si.is_finite() {
            return Err(FormelFehler::ZahlNichtEndlich {
                stelle: start,
                text: text.to_owned(),
            });
        }
        Ok(ZahlMitEinheit {
            zahl,
            einheit: Arc::from(text.trim()),
            si,
        })
    }

    fn zahl_wert(&mut self) -> Result<f64, FormelFehler> {
        let start = self.pos;
        self.solange(|z| z.is_ascii_digit());
        if self.byte() == Some(b'.') {
            self.pos += 1;
            self.solange(|z| z.is_ascii_digit());
        }
        if matches!(self.byte(), Some(b'e' | b'E')) {
            let vor_exponent = self.pos;
            self.pos += 1;
            if matches!(self.byte(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if self.byte().is_some_and(|z| z.is_ascii_digit()) {
                self.solange(|z| z.is_ascii_digit());
            } else {
                // Kein Exponent: das "e" gehört nicht zur Zahl.
                self.pos = vor_exponent;
            }
        }
        let stueck = self.stueck(start);
        let zahl: f64 = stueck.parse().map_err(|_| FormelFehler::KeineZahl {
            stelle: start,
            text: stueck.to_owned(),
        })?;
        if !zahl.is_finite() {
            return Err(FormelFehler::ZahlNichtEndlich {
                stelle: start,
                text: stueck.to_owned(),
            });
        }
        Ok(zahl)
    }

    /// Liest die Argumente einer Ergebnisfunktion eines Werkzeugs, etwa `area(Profil)`
    /// ([`crate::werkzeug`]); `self.pos` steht auf `(`. Argumente sind Namen oder Pfade.
    fn werkzeugfunktion(
        &mut self,
        name: String,
        start: usize,
        objekt: Option<&str>,
    ) -> Result<Knoten<E>, FormelFehler> {
        self.pos += 1;
        let mut argumente: Vec<(usize, usize)> = Vec::new();
        // `S.area()`: keine weiteren Argumente.
        let leer = objekt.is_some() && self.naechstes() == Some(b')');
        if !leer {
            loop {
                self.leerraum();
                let anfang = self.pos;
                while self
                    .zeichen()
                    .is_some_and(|z| ist_namenszeichen(z) || z == '.')
                {
                    self.pos += self.zeichen().map_or(1, char::len_utf8);
                }
                argumente.push((anfang, self.pos));
                if !self.nimm(b',') {
                    break;
                }
            }
        }
        self.klammer_zu()?;
        let versatz = usize::from(objekt.is_some());
        let texte: Vec<&str> = objekt
            .into_iter()
            .chain(
                argumente
                    .iter()
                    .map(|&(a, b)| self.text.get(a..b).unwrap_or_default()),
            )
            .collect();
        let finde = |n: &str| (self.finde)(n);
        match crate::werkzeug::formelfunktion(&name, &texte, &finde) {
            Some(Ok(ausdruck)) => self.knoten(ausdruck, 1),
            Some(Err(crate::werkzeug::Funktionsfehler::Fehlt {
                name: voll,
                argument,
            })) => Err(FormelFehler::UnbekannteGroesse {
                stelle: argument
                    .checked_sub(versatz)
                    .and_then(|i| argumente.get(i))
                    .map_or(start, |a| a.0),
                name: voll,
            }),
            Some(Err(crate::werkzeug::Funktionsfehler::Gemischt)) => {
                Err(FormelFehler::ErgebnisGemischt {
                    stelle: argumente.first().map_or(start, |a| a.0),
                    funktion: name,
                })
            }
            Some(Err(crate::werkzeug::Funktionsfehler::OhneBezugspunkt)) => {
                Err(FormelFehler::OhneBezugspunkt {
                    stelle: argumente.get(1 - versatz).map_or(start, |a| a.0),
                    funktion: name,
                })
            }
            None => Err(FormelFehler::UnbekannteFunktion {
                stelle: start,
                name,
            }),
        }
    }

    /// Liest einen Namen, auch einen Pfad wie `s1.z1` oder `p.s1.z1`: Jeder Abschnitt
    /// hinter einem Punkt beginnt mit einem Buchstaben, sonst endet der Name vor dem Punkt.
    fn name(&mut self) -> Result<Knoten<E>, FormelFehler> {
        let start = self.pos;
        loop {
            while let Some(z) = self.zeichen() {
                if ist_kombinierend(z) {
                    self.pos += z.len_utf8();
                    return Err(FormelFehler::ZusammengesetztesZeichen {
                        stelle: self.pos - z.len_utf8(),
                        name: self.stueck(start).to_owned(),
                    });
                }
                if !ist_namenszeichen(z) {
                    break;
                }
                self.pos += z.len_utf8();
            }
            let weiter = self.text.get(self.pos..).is_some_and(|rest| {
                let mut zeichen = rest.chars();
                zeichen.next() == Some('.') && zeichen.next().is_some_and(ist_namensanfang)
            });
            if !weiter {
                break;
            }
            self.pos += 1;
        }
        let name = self.stueck(start).to_owned();
        // Methodenform: `Skizze.top(z)` heißt `top(Skizze, z)`, `Skizze.area()` `area(Skizze)`.
        if self.naechstes() == Some(b'(')
            && let Some((objekt, funktion)) = name.rsplit_once('.')
            && (crate::werkzeug::ist_ergebnisfunktion(funktion)
                || (crate::werkzeug::abtasten::Abtastart::aus_name(funktion).is_some()
                    && (self.finde)(&name).is_none()))
        {
            let (objekt, funktion) = (objekt.to_owned(), funktion.to_owned());
            return if crate::werkzeug::abtasten::Abtastart::aus_name(&funktion).is_some() {
                self.abtastung(&funktion, Some(objekt))
            } else {
                self.werkzeugfunktion(funktion, start, Some(&objekt))
            };
        }
        // Verläufe (`der(w)`, `w(L)`, `max(w)` …) und `min`/`max` mit zwei Werten.
        if let Some(knoten) = self.feldteil(&name)? {
            return Ok(knoten);
        }
        if self.naechstes() == Some(b'(') {
            let Some(funktion) = Funktion::aus_name(&name) else {
                if crate::werkzeug::ist_ergebnisfunktion(&name) {
                    return Err(FormelFehler::FunktionsformVeraltet {
                        stelle: start,
                        name,
                    });
                }
                return Err(FormelFehler::UnbekannteFunktion {
                    stelle: start,
                    name,
                });
            };
            self.pos += 1;
            let (innen, t) = self.tiefer(Self::summe)?;
            self.klammer_zu()?;
            return self.knoten(Fkt(funktion, Box::new(innen)), t + 1);
        }
        if KONSTANTEN.contains(&name.as_str()) {
            return Ok((Pi, 1));
        }
        match (self.finde)(&name) {
            Some(id) => Ok((Groesse(id), 1)),
            None => Err(FormelFehler::UnbekannteGroesse {
                stelle: start,
                name,
            }),
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::float_cmp,
    reason = "Tests vergleichen exakt darstellbare Werte"
)]
mod tests {
    use super::*;
    use crate::id::{Kennung, TypVec};

    const NAMEN: [&str; 4] = ["x", "y", "E", "e"];

    fn id(nummer: usize) -> GroesseId {
        GroesseId::aus_nummer(nummer).unwrap()
    }

    fn finde(name: &str) -> Option<GroesseId> {
        NAMEN.iter().position(|n| *n == name).map(id)
    }

    fn lies_test(text: &str) -> Ausdruck {
        lies(text, &finde).unwrap()
    }

    fn wert(ausdruck: &Ausdruck, werte: &[f64]) -> f64 {
        let tabelle: TypVec<GroesseId, f64> = {
            let mut t = TypVec::neu();
            for w in werte {
                t.anhaengen(*w);
            }
            t
        };
        ausdruck.wert(&|g| tabelle.get(g).copied()).unwrap()
    }

    #[test]
    fn rechnet_mit_ueblichem_vorrang() {
        assert_eq!(wert(&lies_test("1 + 2 * 3"), &[]), 7.0);
        assert_eq!(wert(&lies_test("-2^2"), &[]), -4.0);
        assert_eq!(wert(&lies_test("2^-1"), &[]), 0.5);
        assert_eq!(wert(&lies_test("2^3^2"), &[]), 512.0);
        assert_eq!(wert(&lies_test("(1 + 2) * 3"), &[]), 9.0);
        assert_eq!(wert(&lies_test("8 / 4 / 2"), &[]), 1.0);
        assert_eq!(wert(&lies_test("10 - 4 - 3"), &[]), 3.0);
        assert_eq!(wert(&lies_test("-(-3)"), &[]), 3.0);
        assert_eq!(wert(&lies_test("2 * -3"), &[]), -6.0);
        assert!((wert(&lies_test("cos(pi)"), &[]) + 1.0).abs() < 1e-15);
        assert!((wert(&lies_test("sqrt(16) + ln(exp(2))"), &[]) - 6.0).abs() < 1e-15);
    }

    #[test]
    fn liest_zahlenformate() {
        assert_eq!(wert(&lies_test("50e3"), &[]), 50_000.0);
        assert_eq!(wert(&lies_test("1.5e-3"), &[]), 0.0015);
        assert_eq!(wert(&lies_test("2E+2"), &[]), 200.0);
        assert_eq!(wert(&lies_test(".5"), &[]), 0.5);
        assert_eq!(wert(&lies_test("3."), &[]), 3.0);
        assert_eq!(wert(&lies_test("0.25"), &[]), 0.25);
    }

    #[test]
    fn groesse_e_ist_kein_exponent() {
        let werte = [0.0, 0.0, 210.0, 3.0];
        assert_eq!(wert(&lies_test("2*E"), &werte), 420.0);
        assert_eq!(wert(&lies_test("E*e"), &werte), 630.0);
        assert_eq!(wert(&lies_test("e^2"), &werte), 9.0);
        assert_eq!(wert(&lies_test("2*e - 1e1"), &werte), -4.0);
        // "2e" ohne Ziffer danach ist keine Zahl mit Exponent, sondern 2 gefolgt von e.
        assert_eq!(
            lies("2e", &finde),
            Err(FormelFehler::UnerwartetesZeichen { stelle: 1 })
        );
    }

    #[test]
    fn meldet_fehler_mit_stelle() {
        assert_eq!(
            lies("x + q", &finde),
            Err(FormelFehler::UnbekannteGroesse {
                stelle: 4,
                name: "q".into()
            })
        );
        assert_eq!(
            lies("(x + y", &finde),
            Err(FormelFehler::KlammerFehlt { stelle: 6 })
        );
        assert_eq!(
            lies("x * ", &finde),
            Err(FormelFehler::EndeZuFrueh { stelle: 4 })
        );
        assert_eq!(
            lies("x * )", &finde),
            Err(FormelFehler::WertErwartet { stelle: 4 })
        );
        assert_eq!(
            lies("foo(x)", &finde),
            Err(FormelFehler::UnbekannteFunktion {
                stelle: 0,
                name: "foo".into()
            })
        );
        assert_eq!(
            lies(".", &finde),
            Err(FormelFehler::KeineZahl {
                stelle: 0,
                text: ".".into()
            })
        );
        let text = lies("x + q", &finde).unwrap_err().to_string();
        assert!(
            text.starts_with("Zeichen 5: Größe \"q\" ist nicht angelegt; anlegen mit quantity q")
        );
    }

    #[test]
    fn ableitung_stimmt_mit_differenzenquotient() {
        let formeln = [
            "x^2 * y / 6",
            "tan(x) - 2*y/x",
            "x / (1 + x/y)",
            "sqrt(x) * exp(-y) + ln(x*y)",
            "x^y",
            "sin(x) * cos(y)",
            "asin(x/3) + acos(y/2) * atan(x*y)",
            "48*E*x/y^3",
            "-x^-0.75 * (y - 3)^2",
        ];
        let punkt = [0.7, 1.3, 2.1, 0.0];
        for formel in formeln {
            let ausdruck = lies_test(formel);
            for nach in 0..3 {
                let exakt = wert(&ausdruck.ableitung(id(nach)), &punkt);
                let schritt = 1e-6;
                let mut vor = punkt;
                let mut zurueck = punkt;
                vor[nach] += schritt;
                zurueck[nach] -= schritt;
                let genaehert =
                    (wert(&ausdruck, &vor) - wert(&ausdruck, &zurueck)) / (2.0 * schritt);
                let grenze = 1e-7 * (1.0 + exakt.abs());
                assert!(
                    (exakt - genaehert).abs() < grenze,
                    "{formel} nach {nach}: {exakt} gegen {genaehert}"
                );
            }
        }
    }

    #[test]
    fn vereinfachen_erhaelt_den_wert() {
        let formeln = [
            ("x*1 + 0 - (0 - y)", "x + y"),
            ("1*x/1 - 0", "x"),
            ("(x + 0)^1 * (2 + 3)", "x * 5"),
            ("--x + -(-(y))", "x + y"),
            ("0 - x - -y", "y - x"),
            ("x + -y", "x - y"),
            ("-(sqrt(y)) + 1", "1 - sqrt(y)"),
            ("-x + -y", "-x - y"),
            ("x + -2 - -3", "x - 2 + 3"),
            ("2*pi + 0", "2*pi"),
            ("2^3 * ln(2) / (4 - 2)", "8 * ln(2) / 2"),
            ("0*x + y/1", "0*x + y"),
            ("sin(x*1)^1 - E*0", "sin(x) - E*0"),
            ("x^(1/0)", "x^(1/0)"),
        ];
        // Kleiner fester Zufallsgenerator (lineare Kongruenz), Werte in (-3, 3).
        let mut zustand: u64 = 0x2545_f491_4f6c_dd1d;
        let mut zufall = || {
            zustand = zustand
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let anteil = f64::from(u32::try_from(zustand >> 40).unwrap()) / f64::from(1_u32 << 24);
            6.0 * anteil - 3.0
        };
        for (formel, soll) in formeln {
            let ausdruck = lies_test(formel);
            let einfach = ausdruck.vereinfacht();
            assert_eq!(einfach, lies_test(soll).vereinfacht(), "{formel}");
            assert!(einfach.knoten() <= ausdruck.knoten(), "{formel}");
            for _ in 0..200 {
                let werte = [zufall(), zufall(), zufall(), zufall()];
                let tabelle = |g: GroesseId| werte.get(g.nummer()).copied();
                let a = ausdruck.wert(&tabelle).unwrap();
                let b = einfach.wert(&tabelle).unwrap();
                assert!(
                    a == b || (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-14 * a.abs(),
                    "{formel} bei {werte:?}: {a} gegen {b}"
                );
            }
        }
    }

    #[test]
    fn schreibt_mit_wenig_klammern() {
        let faelle = [
            ("x - (y - E)", "x - (y - E)"),
            ("x/(y*E)", "x/(y*E)"),
            ("x/(y/E)", "x/(y/E)"),
            ("(x/y)/E", "x/y/E"),
            ("-(x^2)", "-x^2"),
            ("(-x)^2", "(-x)^2"),
            ("2^(-x)", "2^(-x)"),
            ("x^(y^E)", "x^y^E"),
            ("(x^y)^E", "(x^y)^E"),
            ("x*(y + E)*cos(e)/(2*x)", "x*(y + E)*cos(e)/(2*x)"),
            ("x - (-y)", "x - (-y)"),
            ("x * -2", "x*(-2)"),
            ("-(x + y)", "-(x + y)"),
            ("2*pi", "2*pi"),
            ("(x + y) + (E + e)", "x + y + (E + e)"),
        ];
        for (formel, soll) in faelle {
            let ausdruck = lies_test(formel);
            let text = ausdruck
                .schreibe(&|g: GroesseId| NAMEN.get(g.nummer()).copied())
                .to_string();
            assert_eq!(text, soll, "{formel}");
            assert_eq!(lies_test(&text), ausdruck, "{formel}");
        }
    }

    #[test]
    fn geschrieben_und_gelesen_gleich() {
        // Zusammensetzungen aus Rechenzeichen, Minus, Konstante und Funktion.
        let blaetter = ["x", "-y", "2", "pi", "E^2", "-(x + y)", "x/y", "sin(x - y)"];
        let verbinde = ["+", "-", "*", "/", "^"];
        let mut zustand: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut zufall = || {
            zustand = zustand
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            f64::from(u32::try_from(zustand >> 40).unwrap()) / f64::from(1_u32 << 24)
        };
        for a in blaetter {
            for b in blaetter {
                for op in verbinde {
                    for c in blaetter {
                        for op2 in verbinde {
                            for formel in [
                                format!("({a}) {op} (({b}) {op2} ({c}))"),
                                format!("(({a}) {op} ({b})) {op2} ({c})"),
                            ] {
                                let ausdruck = lies_test(&formel);
                                let text = ausdruck
                                    .schreibe(&|g: GroesseId| NAMEN.get(g.nummer()).copied())
                                    .to_string();
                                let wieder = lies_test(&text);
                                assert_eq!(wieder, ausdruck, "{formel} als {text}");
                                let werte = [0.5 + zufall(), 0.5 + zufall(), 0.5 + zufall()];
                                let tabelle = |g: GroesseId| werte.get(g.nummer()).copied();
                                let x = ausdruck.wert(&tabelle).unwrap();
                                let y = wieder.wert(&tabelle).unwrap();
                                assert!(x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn liest_min_max_abs() {
        let ausdruck = lies_test("max(x, -y) + min(2, x*y) - abs(x - y)");
        assert_eq!(wert(&ausdruck, &[0.5, 2.0]), 0.5 + 1.0 - 1.5);
        let text = ausdruck
            .schreibe(&|g: GroesseId| NAMEN.get(g.nummer()).copied())
            .to_string();
        assert_eq!(text, "max(x, -y) + min(2, x*y) - abs(x - y)");
        assert_eq!(lies_test(&text), ausdruck);
        // Mit einem Argument ist `min` der kleinste Wert eines Verlaufs; ob `x` einer ist,
        // prüft das Modell.
        assert!(matches!(lies("min(x)", &finde), Ok(Ausdruck::Feld(_))));
        // Die Ableitung folgt dem Zweig: links vom Knick, rechts davon.
        let d = lies_test("abs(x) + max(x, y)").ableitung(id(0));
        assert_eq!(wert(&d, &[-1.0, 0.0]), -1.0);
        assert_eq!(wert(&d, &[1.0, 0.0]), 2.0);
        assert_eq!(wert(&d, &[1.0, 3.0]), 1.0);
    }

    #[test]
    fn zaehlt_vorkommen_und_knoten() {
        let ausdruck = lies_test("x * (x + y) - sin(x)");
        assert_eq!(ausdruck.vorkommen(id(0)), 3);
        assert_eq!(ausdruck.vorkommen(id(1)), 1);
        assert_eq!(ausdruck.vorkommen(id(2)), 0);
        assert_eq!(ausdruck.knoten(), 8);
    }

    #[test]
    fn begrenzt_die_tiefe() {
        let n = 100_000;
        let klammern = format!("{}y{}", "(".repeat(n), ")".repeat(n));
        let minus = format!("{}y", "-".repeat(n));
        let potenzen = format!("y{}", "^2".repeat(n));
        let kette = format!("y{}", "+y".repeat(n));
        let funktionen = format!("{}y{}", "sin(".repeat(n), ")".repeat(n));
        for text in [klammern, minus, potenzen, kette, funktionen] {
            let fehler = lies(&text, &finde).unwrap_err();
            assert!(matches!(fehler, FormelFehler::ZuTief { .. }), "{fehler}");
        }
        // Knapp unter der Grenze geht es noch.
        let tief = format!("{}y{}", "(".repeat(150), ")".repeat(150));
        assert_eq!(wert(&lies_test(&tief), &[0.0, 2.0]), 2.0);
        let kette = format!("y{}", "+y".repeat(150));
        assert_eq!(wert(&lies_test(&kette), &[0.0, 1.0]), 151.0);
    }

    #[test]
    fn lehnt_nicht_endliche_zahlen_ab() {
        assert_eq!(
            lies("1e400*y", &finde),
            Err(FormelFehler::ZahlNichtEndlich {
                stelle: 0,
                text: "1e400".into()
            })
        );
    }

    #[test]
    fn ableitung_vereinfacht_konstanten() {
        assert_eq!(lies_test("3*y").ableitung(id(0)), Zahl(0.0));
        assert_eq!(lies_test("x + 1").ableitung(id(0)), Zahl(1.0));
    }

    /// Potenz mit einem Exponenten, der keine Zahl ist, aber nicht von der Ableitungsgröße
    /// abhängt: Potenzregel `y * x^(y-1)`, auch an `x = 0` endlich (nicht `0 * 1/0`).
    #[test]
    fn ableitung_potenz_mit_exponent_als_groesse() {
        let d = lies_test("x^y").ableitung(id(0));
        assert_eq!(wert(&d, &[0.0, 2.0]), 0.0);
        assert_eq!(wert(&d, &[-2.0, 3.0]), 12.0);
        assert_eq!(wert(&d, &[3.0, 2.0]), 6.0);
        // Nach dem Exponenten selbst gilt weiter `x^y * ln(x)`.
        let dy = lies_test("x^y").ableitung(id(1));
        assert!((wert(&dy, &[2.0, 3.0]) - 8.0 * 2f64.ln()).abs() < 1e-14);
        // Hängt der Exponent von der Größe ab, bleibt die allgemeine Regel.
        let dxx = lies_test("x^x").ableitung(id(0));
        assert!((wert(&dxx, &[2.0]) - 4.0 * (2f64.ln() + 1.0)).abs() < 1e-14);
    }

    #[test]
    fn groessen_ohne_doppelte() {
        assert_eq!(lies_test("x*y + x/E").groessen(), vec![id(0), id(1), id(2)]);
    }

    #[test]
    fn schreibt_mit_namen() {
        let ausdruck = lies_test("x*y^2 - sin(E)");
        let name = |g: GroesseId| NAMEN.get(g.nummer()).copied();
        assert_eq!(ausdruck.schreibe(&name).to_string(), "x*y^2 - sin(E)");
    }

    #[test]
    fn konstante_werte() {
        let nahe = |text: &str, soll: f64| {
            let ist = lies_zahl(text).unwrap();
            assert!((ist - soll).abs() <= 1e-15 * soll.abs(), "{text}: {ist}");
        };
        nahe("5*pi/180", 5.0 * std::f64::consts::PI / 180.0);
        nahe("210e9", 210e9);
        nahe(" +50e3 ", 50e3);
        nahe("-1.5e-3", -1.5e-3);
        nahe("2^10", 1024.0);
        nahe("sin(pi/6)", 0.5);
        assert!(matches!(
            lies_zahl("1/0"),
            Err(FormelFehler::ZahlNichtEndlich { .. })
        ));
        assert_eq!(
            lies_zahl("2*b"),
            Err(FormelFehler::GroesseImWert {
                stelle: 2,
                name: "b".into()
            })
        );
        assert_eq!(
            lies_zahl("+ 2*b").unwrap_err().to_string(),
            "Zeichen 5: Wert darf keine Größe enthalten: b; hier steht eine Zahl mit Einheit, z. B. 20[mm]"
        );
        assert!(matches!(
            lies_zahl(""),
            Err(FormelFehler::EndeZuFrueh { .. })
        ));
    }
}
