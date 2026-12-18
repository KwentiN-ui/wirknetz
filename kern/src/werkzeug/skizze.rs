//! Das Werkzeug `sketch`: eine ebene Skizze aus Punkten, Strecken, Bögen und Kreisen
//! (Konzept `konzept_dgl.md`, Abschnitt 4).
//!
//! ```text
//! sketch Profil [mm] "Rechteckrohr"
//!     point A 0, 0
//!     point B 60, 0
//!     point M 30, 20
//!     point R 40, 20
//!     line A B
//!     construction circle M R
//! end
//! ```
//!
//! - `point P x, y`: ein Punkt mit seiner Zeichenlage in der Einheit der Skizze. Die Zahlen
//!   sind keine Bedingung, nur der Startwert der Koordinaten `Profil.P.x` und `Profil.P.y`
//!   (Größen mit Vorzeichen). `x` zeigt nach rechts, `y` nach oben.
//! - `line P Q`: Strecke von `P` nach `Q`.
//! - `arc M P Q`: Kreisbogen um `M` von `P` nach `Q` gegen den Uhrzeiger. Der Bogen selbst
//!   verlangt `|MQ| = |MP|`.
//! - `circle M P`: Kreis um `M` durch `P` (der Randpunkt trägt den Radius; so sind alle
//!   Unbekannten Punktkoordinaten).
//! - `construction` vor einem Element: Hilfselement, es zählt nicht zur Fläche.
//! - `note P "Text" ne`: eine Anmerkung am Punkt `P` mit eigenem Text; der Anker sagt, auf
//!   welcher Seite des Punkts der Text steht (`n`, `ne`, `e`, `se`, `s`, `sw`, `w`, `nw`,
//!   `center`; ohne Anker `ne`). Sie ist keine Bedingung und zählt nicht zur Fläche.
//! - `path Weg A B C`: ein benannter Weg durch die Punkte der Reihe nach; zwischen zwei
//!   Punkten muss genau ein Element (auch `construction`) liegen. Gibt es mehrere, nennt
//!   `B (M) C` den Bogen um `M`. Der Weg ist ein Name der Skizze (`S.Weg`) mit der
//!   Bogenlänge als Stelle (`length`, `x_at`, `y_at`, `angle_at`, `curvature_at`).

use std::collections::HashMap;
use std::fmt;

use super::bedingung::{self, Bedingung, Bedingungsart, Bedingungsfehler, Bezug, lies_bedingung};
use super::flaeche::{self, Kontur, Konturfehler, Randpunkt, Zahlwerk as _};
use super::{
    Gelesen, Innengroesse, Kopfeinheit, Senke, Werkzeug, WerkzeugFehler, Werkzeugart,
    Werkzeugeintrag, Werkzeugfehler, Werkzeugfreiheit, Werkzeugkopf, Zeilenort,
};
use crate::ausdruck::{Ausdruck, gefaltet, ist_groessenname};
use crate::lesen::{LeseUrsache, erstes_wort};

/// Das Schlüsselwort der Skizze.
pub const SKIZZE: &str = "sketch";

/// Faktor zwischen der größten Koordinate der Zeichnung und der Grenze des Bereichs der
/// Koordinaten: Der Bereich gibt nur den Maßstab, er soll nie greifen.
const BEREICH_JE_AUSDEHNUNG: f64 = 1e3;

/// Die Flächenwerte, die eine Skizze mit zwei Einheiten hat: Fläche (Produkt der Einheiten)
/// und Schwerpunkt; alles andere mischt beide Achsen.
const ZWEI_EINHEITEN_ERGEBNISSE: [&str; 3] = ["area", "centroid_x", "centroid_y"];

/// Nummer eines Punkts in [`Skizze::punkte`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PunktNr(usize);

impl PunktNr {
    /// Die Nummer `i` (Platz in [`Skizze::punkte`]).
    #[must_use]
    pub fn aus(i: usize) -> Self {
        Self(i)
    }

    /// Die Nummer, ab 0.
    #[must_use]
    pub fn nummer(self) -> usize {
        self.0
    }
}

/// Ein Punkt der Skizze.
#[derive(Debug, Clone, PartialEq)]
pub struct Skizzenpunkt {
    /// Name, gefaltet.
    pub name: String,
    /// Zeichenlage `[x, y]` in der Einheit der Skizze.
    pub lage: [f64; 2],
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
}

/// Die Form eines Elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Form {
    /// Strecke von `anfang` nach `ende`.
    Linie {
        /// Anfang.
        anfang: PunktNr,
        /// Ende.
        ende: PunktNr,
    },
    /// Bogen um `mitte` von `anfang` nach `ende` gegen den Uhrzeiger.
    Bogen {
        /// Mittelpunkt.
        mitte: PunktNr,
        /// Anfang.
        anfang: PunktNr,
        /// Ende.
        ende: PunktNr,
    },
    /// Kreis um `mitte` durch `rand`.
    Kreis {
        /// Mittelpunkt.
        mitte: PunktNr,
        /// Ein Punkt auf dem Kreis.
        rand: PunktNr,
    },
}

impl Form {
    /// Das Wort der Zeile.
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::Linie { .. } => "line",
            Self::Bogen { .. } => "arc",
            Self::Kreis { .. } => "circle",
        }
    }

    /// Die Punkte in der Reihenfolge der Zeile.
    #[must_use]
    pub fn punkte(self) -> Vec<PunktNr> {
        match self {
            Self::Linie { anfang, ende } => vec![anfang, ende],
            Self::Bogen {
                mitte,
                anfang,
                ende,
            } => vec![mitte, anfang, ende],
            Self::Kreis { mitte, rand } => vec![mitte, rand],
        }
    }
}

/// Ein Element der Skizze.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skizzenelement {
    /// Seine Form.
    pub form: Form,
    /// Hilfselement: zählt nicht zur Fläche.
    pub konstruktion: bool,
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
}

/// Wo der Text einer Anmerkung zu seinem Punkt steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Anker {
    /// Über dem Punkt.
    N,
    /// Rechts oberhalb.
    NO,
    /// Rechts.
    O,
    /// Rechts unterhalb.
    SO,
    /// Unter dem Punkt.
    S,
    /// Links unterhalb.
    SW,
    /// Links.
    W,
    /// Links oberhalb.
    NW,
    /// Auf dem Punkt, zentriert.
    Mitte,
}

impl Anker {
    /// Alle Anker in der Reihenfolge der Wörter.
    pub const ALLE: [Self; 9] = [
        Self::N,
        Self::NO,
        Self::O,
        Self::SO,
        Self::S,
        Self::SW,
        Self::W,
        Self::NW,
        Self::Mitte,
    ];

    /// Der Anker ohne Angabe.
    pub const STANDARD: Self = Self::NO;

    /// Das Wort im Text (`ne`, `center` …).
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::N => "n",
            Self::NO => "ne",
            Self::O => "e",
            Self::SO => "se",
            Self::S => "s",
            Self::SW => "sw",
            Self::W => "w",
            Self::NW => "nw",
            Self::Mitte => "center",
        }
    }

    /// Der Anker zu einem Wort.
    #[must_use]
    pub fn von(wort: &str) -> Option<Self> {
        Self::ALLE
            .into_iter()
            .find(|a| a.wort().eq_ignore_ascii_case(wort))
    }
}

/// Eine Anmerkung an einem Punkt (`note P "Text" ne`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anmerkung {
    /// Der Punkt.
    pub punkt: PunktNr,
    /// Der Text, ohne Anführungszeichen.
    pub text: String,
    /// Wo der Text zum Punkt steht.
    pub anker: Anker,
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
}

/// Ein Stück eines Wegs: ein Element und ob der Weg es in seiner Richtung durchläuft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wegstueck {
    /// Das Element (Strecke oder Bogen).
    pub form: Form,
    /// `true`: von `anfang` nach `ende`; sonst umgekehrt.
    pub vorwaerts: bool,
}

/// Ein benannter Weg der Skizze (`path Weg A B C`).
#[derive(Debug, Clone, PartialEq)]
pub struct Weg {
    /// Name, gefaltet.
    pub name: String,
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
    /// Die Punkte der Reihe nach.
    pub punkte: Vec<PunktNr>,
    /// Die Stücke zwischen je zwei Punkten.
    pub stuecke: Vec<Wegstueck>,
}

/// Eine gelesene Skizze.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skizze {
    punkte: Vec<Skizzenpunkt>,
    elemente: Vec<Skizzenelement>,
    bedingungen: Vec<Bedingung>,
    konturen: Vec<Kontur>,
    randpunkte: Vec<Randpunkt>,
    offene: Vec<flaeche::OffeneKette>,
    offene_randpunkte: Vec<Randpunkt>,
    wege: Vec<Weg>,
    anmerkungen: Vec<Anmerkung>,
    /// Die Skizze hat je Achse eine eigene Einheit (`sketch Last [m, N/m]`).
    zwei_einheiten: bool,
}

impl Skizze {
    /// Die Punkte in der Reihenfolge des Texts.
    #[must_use]
    pub fn punkte(&self) -> &[Skizzenpunkt] {
        &self.punkte
    }

    /// Die Elemente in der Reihenfolge des Texts.
    #[must_use]
    pub fn elemente(&self) -> &[Skizzenelement] {
        &self.elemente
    }

    /// Die Wege (`path`) in der Reihenfolge des Texts.
    #[must_use]
    pub fn wege(&self) -> &[Weg] {
        &self.wege
    }

    /// Die Anmerkungen an Punkten in der Reihenfolge des Texts.
    #[must_use]
    pub fn anmerkungen(&self) -> &[Anmerkung] {
        &self.anmerkungen
    }

    /// Der Weg mit diesem Namen.
    #[must_use]
    pub fn weg(&self, name: &str) -> Option<&Weg> {
        let name = gefaltet(name.trim());
        self.wege.iter().find(|w| w.name == name)
    }

    /// Die Randpunkte der Konturen: Ecken und Scheitel.
    pub(crate) fn randpunkte(&self) -> &[Randpunkt] {
        &self.randpunkte
    }

    /// Ob die Skizze je Achse eine eigene Einheit hat: Dann mischen Abstände, Winkel, Bögen
    /// und die meisten Flächenwerte beide Achsen und sind nicht erlaubt.
    #[must_use]
    pub fn hat_zwei_einheiten(&self) -> bool {
        self.zwei_einheiten
    }

    /// Die Randpunkte der offenen Ketten (Enden, Bogenscheitel).
    pub(crate) fn offene_randpunkte(&self) -> &[Randpunkt] {
        &self.offene_randpunkte
    }

    /// Die Bedingungen in der Reihenfolge des Texts.
    #[must_use]
    pub fn bedingungen(&self) -> &[Bedingung] {
        &self.bedingungen
    }

    /// Ob die Bedingungen eine Verschiebung der ganzen Skizze verbieten (`fix`).
    fn haelt_verschiebung(&self) -> bool {
        self.bedingungen
            .iter()
            .any(|b| b.art == Bedingungsart::Fest)
    }

    /// Ob die Bedingungen eine Drehung der ganzen Skizze verbieten: eine Bedingung zu den
    /// Achsen oder zwei feste Punkte.
    fn haelt_drehung(&self) -> bool {
        let feste = self
            .bedingungen
            .iter()
            .filter(|b| b.art == Bedingungsart::Fest)
            .count();
        feste >= 2 || self.bedingungen.iter().any(|b| b.art.haelt_drehung())
    }

    /// Der Punkt mit dieser Nummer.
    #[must_use]
    pub fn punkt(&self, nr: PunktNr) -> Option<&Skizzenpunkt> {
        self.punkte.get(nr.0)
    }

    /// Die Nummer des Punkts mit diesem Namen.
    #[must_use]
    pub fn punkt_nr(&self, name: &str) -> Option<PunktNr> {
        let name = gefaltet(name.trim());
        self.punkte.iter().position(|p| p.name == name).map(PunktNr)
    }

    /// Endung der Koordinate `x` (`0`) oder `y` (`1`) eines Punkts: `P.x`, `P.y`.
    fn koordinate(&self, nr: PunktNr, achse: Achse) -> Option<String> {
        self.punkt(nr)
            .map(|p| format!("{}.{}", p.name, achse.wort()))
    }

    /// Die Achse, entlang der eine Gerade durch `a` und `b` läuft: `X` waagerecht, `Y`
    /// senkrecht, wenn sie so gezeichnet ist oder eine Bedingung sie so festlegt.
    fn achsparallel(&self, a: PunktNr, b: PunktNr) -> Option<Achse> {
        let gleich = |p: PunktNr, q: PunktNr| (p == a && q == b) || (p == b && q == a);
        for bed in &self.bedingungen {
            if let [Bezug::Punkt(p), Bezug::Punkt(q)] = bed.bezuege.as_slice()
                && gleich(*p, *q)
            {
                match bed.art {
                    Bedingungsart::Waagerecht => return Some(Achse::X),
                    Bedingungsart::Senkrecht => return Some(Achse::Y),
                    _ => {}
                }
            }
        }
        let (pa, pb) = (self.punkt(a)?.lage, self.punkt(b)?.lage);
        let eps = 1e-9 * self.ausdehnung();
        if (pa[1] - pb[1]).abs() <= eps {
            Some(Achse::X)
        } else if (pa[0] - pb[0]).abs() <= eps {
            Some(Achse::Y)
        } else {
            None
        }
    }

    /// Der Fehler, wenn die Bedingung in einer Skizze mit zwei Einheiten beide Achsen mischt.
    #[expect(
        clippy::many_single_char_names,
        reason = "Punkte heißen wie in der Zeichnung"
    )]
    fn achsen_gemischt(&self, b: &Bedingung) -> Option<SkizzenFehler> {
        let wort = b.art.wort();
        let ohne = |statt| Some(SkizzenFehler::AchsenGemischt { wort, statt });
        match b.art {
            Bedingungsart::Abstand => ohne(Some("distance_x oder distance_y")),
            Bedingungsart::Rechtwinklig => ohne(Some("horizontal oder vertical")),
            Bedingungsart::Winkel
            | Bedingungsart::Radius
            | Bedingungsart::Durchmesser
            | Bedingungsart::Tangential => ohne(None),
            Bedingungsart::Auf if matches!(b.bezuege.get(1), Some(Bezug::Rund { .. })) => {
                ohne(None)
            }
            Bedingungsart::Gleich => match b.bezuege.as_slice() {
                [Bezug::Gerade(a, e), Bezug::Gerade(c, d)]
                    if self.achsparallel(*a, *e).is_some()
                        && self.achsparallel(*a, *e) == self.achsparallel(*c, *d) =>
                {
                    None
                }
                _ => ohne(Some("distance_x oder distance_y")),
            },
            Bedingungsart::Symmetrisch => match b.bezuege.as_slice() {
                [_, _, Bezug::Gerade(a, e)] if self.achsparallel(*a, *e).is_some() => None,
                _ => ohne(None),
            },
            _ => None,
        }
    }

    /// Größte Koordinate einer Achse, mindestens 1.
    pub(super) fn ausdehnung_achse(&self, achse: Achse) -> f64 {
        self.punkte
            .iter()
            .map(|p| match achse {
                Achse::X => p.lage[0].abs(),
                Achse::Y => p.lage[1].abs(),
            })
            .fold(1.0, f64::max)
    }

    /// Größte Koordinate der Zeichnung, mindestens 1.
    pub(super) fn ausdehnung(&self) -> f64 {
        self.punkte
            .iter()
            .flat_map(|p| p.lage)
            .map(f64::abs)
            .fold(1.0, f64::max)
    }
}

/// Achse einer Koordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Achse {
    /// Nach rechts.
    X,
    /// Nach oben.
    Y,
}

impl Achse {
    fn wort(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
        }
    }
}

/// Fehler in einer Skizze.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkizzenFehler {
    /// Nach `point` fehlt der Name.
    PunktOhneName,
    /// Der Punktname ist kein gültiger Name.
    PunktnameUngueltig {
        /// Der Name.
        name: String,
    },
    /// Zwei Punkte gleichen Namens.
    PunktDoppelt {
        /// Der Name.
        name: String,
    },
    /// Die Zeichenlage ist nicht `x, y` mit zwei Zahlen.
    LageUnlesbar {
        /// Der Text.
        text: String,
    },
    /// Ein Element nennt einen Punkt, den es nicht gibt.
    PunktUnbekannt {
        /// Der Name.
        name: String,
    },
    /// Ein Element hat zu wenige oder zu viele Punkte.
    PunktzahlFalsch {
        /// Das Wort des Elements.
        wort: &'static str,
        /// So viele braucht es.
        noetig: usize,
        /// So viele stehen da.
        gefunden: usize,
    },
    /// Ein Element nennt denselben Punkt zweimal.
    PunktZweimal {
        /// Der Name.
        name: String,
    },
    /// `construction` ohne Element dahinter.
    KonstruktionOhneElement,
    /// `path` ohne Namen.
    WegOhneName,
    /// Der Wegname ist kein gültiger Name oder schon als Punkt oder Weg vergeben.
    WegnameUngueltig {
        /// Der Name.
        name: String,
    },
    /// Ein Weg braucht mindestens zwei Punkte.
    WegZuKurz,
    /// Zwischen zwei Punkten eines Wegs liegt kein passendes Element.
    WegNichtVerbunden {
        /// Der Punkt davor.
        von: String,
        /// Der Punkt danach.
        nach: String,
    },
    /// Zwischen zwei Punkten eines Wegs liegen mehrere Elemente.
    WegMehrdeutig {
        /// Der Punkt davor.
        von: String,
        /// Der Punkt danach.
        nach: String,
        /// Die Elemente, wie in ihren Zeilen.
        elemente: String,
    },
    /// Eine Klammer im Weg steht nicht vor einem Punkt oder ist nicht `(M)`.
    WegKlammer {
        /// Der Text der Klammer.
        text: String,
    },
    /// `note` ohne Punkt.
    AnmerkungOhnePunkt,
    /// Nach dem Punkt einer Anmerkung fehlt der Text in Anführungszeichen.
    AnmerkungOhneText,
    /// Hinter dem Text einer Anmerkung steht kein Anker.
    AnmerkungAnker {
        /// Der Text hinter dem Text.
        text: String,
    },
    /// Bögen und Kreise gibt es in einer Skizze mit zwei Einheiten nicht.
    RundMitZweiEinheiten {
        /// Das Wort des Elements.
        wort: &'static str,
    },
    /// Eine Bedingung mischt beide Achsen, die verschiedene Einheiten haben.
    AchsenGemischt {
        /// Das Wort der Bedingung.
        wort: &'static str,
        /// Was stattdessen geht, falls etwas geht.
        statt: Option<&'static str>,
    },
    /// Fehler einer Bedingung.
    Bedingung(Bedingungsfehler),
    /// Eine Kontur ist offen, verzweigt oder kreuzt eine andere.
    Kontur(Konturfehler),
}

impl fmt::Display for SkizzenFehler {
    #[expect(
        clippy::too_many_lines,
        reason = "ein Satz je Fehler, deutsch und englisch"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PunktOhneName => schreibe!(
                f,
                "nach point fehlt der Name des Punkts",
                "point needs the name of the point"
            ),
            Self::PunktnameUngueltig { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Punktname (Buchstabe, dann Buchstaben, Ziffern oder _)",
                "\"{name}\" is not a valid point name (a letter, then letters, digits or _)"
            ),
            Self::PunktDoppelt { name } => schreibe!(
                f,
                "der Punkt {name} steht schon in der Skizze",
                "the point {name} already exists in the sketch"
            ),
            Self::LageUnlesbar { text } => schreibe!(
                f,
                "\"{text}\": die Zeichenlage ist x, y mit zwei Zahlen, z. B. 10, 20",
                "\"{text}\": the drawing position is x, y with two numbers, such as 10, 20"
            ),
            Self::PunktUnbekannt { name } => schreibe!(
                f,
                "die Skizze hat keinen Punkt {name}",
                "the sketch has no point {name}"
            ),
            Self::PunktzahlFalsch {
                wort,
                noetig,
                gefunden,
            } => schreibe!(
                f,
                "{wort} braucht {noetig} Punkte, hier stehen {gefunden}",
                "{wort} needs {noetig} points, found {gefunden}"
            ),
            Self::PunktZweimal { name } => schreibe!(
                f,
                "der Punkt {name} steht zweimal im selben Element",
                "the point {name} appears twice in the same element"
            ),
            Self::KonstruktionOhneElement => schreibe!(
                f,
                "nach construction folgt line, arc oder circle",
                "construction is followed by line, arc or circle"
            ),
            Self::WegOhneName => schreibe!(
                f,
                "nach path fehlt der Name des Wegs",
                "path needs the name of the path"
            ),
            Self::WegnameUngueltig { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Wegname oder schon als Punkt oder Weg vergeben",
                "\"{name}\" is not a valid path name or is already used by a point or a path"
            ),
            Self::WegZuKurz => schreibe!(
                f,
                "ein Weg braucht mindestens zwei Punkte: path Weg A B",
                "a path needs at least two points: path Weg A B"
            ),
            Self::WegNichtVerbunden { von, nach } => schreibe!(
                f,
                "zwischen {von} und {nach} liegt kein Element der Skizze; die Punkte eines Wegs müssen der Reihe nach durch Linien oder Bögen verbunden sein",
                "there is no element of the sketch between {von} and {nach}; the points of a path must be connected in order by lines or arcs"
            ),
            Self::WegMehrdeutig {
                von,
                nach,
                elemente,
            } => schreibe!(
                f,
                "zwischen {von} und {nach} liegen mehrere Elemente ({elemente}); den Bogen wählt die Klammer mit seinem Mittelpunkt: {von} (M) {nach}",
                "there are several elements between {von} and {nach} ({elemente}); the parenthesis with its centre chooses the arc: {von} (M) {nach}"
            ),
            Self::WegKlammer { text } => schreibe!(
                f,
                "\"{text}\" steht falsch im Weg; die Klammer nennt den Mittelpunkt eines Bogens zwischen zwei Punkten: B (M) C",
                "\"{text}\" is misplaced in the path; the parenthesis names the centre of an arc between two points: B (M) C"
            ),
            Self::AnmerkungOhnePunkt => schreibe!(
                f,
                "nach note fehlt der Punkt: note P \"Text\" ne",
                "note needs a point: note P \"text\" ne"
            ),
            Self::AnmerkungOhneText => schreibe!(
                f,
                "nach dem Punkt der Anmerkung fehlt der Text in Anführungszeichen: note P \"Text\" ne",
                "the note needs its text in quotes after the point: note P \"text\" ne"
            ),
            Self::AnmerkungAnker { text } => schreibe!(
                f,
                "\"{text}\" ist kein Anker; erlaubt sind n, ne, e, se, s, sw, w, nw und center",
                "\"{text}\" is not an anchor; allowed are n, ne, e, se, s, sw, w, nw and center"
            ),
            Self::RundMitZweiEinheiten { wort } => schreibe!(
                f,
                "{wort} gibt es in einer Skizze mit zwei Einheiten nicht: ein Bogen oder Kreis mischt beide Achsen, die verschiedene Einheiten haben; zeichne Linienzüge, oder gib beiden Achsen dieselbe Einheit",
                "{wort} does not exist in a sketch with two units: an arc or circle mixes both axes, which have different units; draw lines, or give both axes the same unit"
            ),
            Self::AchsenGemischt {
                wort,
                statt: Some(statt),
            } => schreibe!(
                f,
                "{wort} mischt beide Achsen, die in dieser Skizze verschiedene Einheiten haben; nimm {statt}",
                "{wort} mixes both axes, which have different units in this sketch; use {statt}"
            ),
            Self::AchsenGemischt { wort, statt: None } => schreibe!(
                f,
                "{wort} mischt beide Achsen, die in dieser Skizze verschiedene Einheiten haben, und ist hier nicht möglich",
                "{wort} mixes both axes, which have different units in this sketch, and is not possible here"
            ),
            Self::Bedingung(fehler) => write!(f, "{fehler}"),
            Self::Kontur(fehler) => write!(f, "{fehler}"),
        }
    }
}

impl std::error::Error for SkizzenFehler {}

impl From<SkizzenFehler> for LeseUrsache {
    fn from(fehler: SkizzenFehler) -> Self {
        Self::Werkzeug(WerkzeugFehler::Skizze(fehler))
    }
}

/// Ein Fehler an einem Stück.
fn fehler(stueck: &str, f: SkizzenFehler) -> Werkzeugfehler<'_> {
    Werkzeugfehler {
        stueck,
        ursache: f.into(),
    }
}

/// Liest `x, y`.
fn lies_lage(text: &str) -> Option<[f64; 2]> {
    let (y, z) = text.split_once(',')?;
    let zahl = |t: &str| t.trim().parse::<f64>().ok().filter(|x| x.is_finite());
    Some([zahl(y)?, zahl(z)?])
}

/// Die Punkte nach dem Wort eines Elements.
fn element_punkte<'a>(
    namen: &HashMap<String, PunktNr>,
    rest: &'a str,
    wort: &'static str,
    noetig: usize,
    alle: &'a str,
) -> Result<Vec<PunktNr>, Werkzeugfehler<'a>> {
    let stuecke: Vec<&str> = rest.split_whitespace().collect();
    if stuecke.len() != noetig {
        return Err(fehler(
            alle,
            SkizzenFehler::PunktzahlFalsch {
                wort,
                noetig,
                gefunden: stuecke.len(),
            },
        ));
    }
    let mut punkte: Vec<PunktNr> = Vec::with_capacity(noetig);
    for stueck in stuecke {
        let nr = namen
            .get(gefaltet(stueck).as_ref())
            .copied()
            .ok_or_else(|| {
                fehler(
                    stueck,
                    SkizzenFehler::PunktUnbekannt {
                        name: stueck.to_owned(),
                    },
                )
            })?;
        if punkte.contains(&nr) {
            return Err(fehler(
                stueck,
                SkizzenFehler::PunktZweimal {
                    name: stueck.to_owned(),
                },
            ));
        }
        punkte.push(nr);
    }
    Ok(punkte)
}

/// Liest die Zeile eines Elements (ohne `construction`).
fn lies_element<'a>(
    namen: &HashMap<String, PunktNr>,
    zeile: &'a str,
) -> Result<Option<Form>, Werkzeugfehler<'a>> {
    let (wort, rest) = erstes_wort(zeile);
    let form = match wort {
        "line" => match element_punkte(namen, rest, "line", 2, zeile)?.as_slice() {
            &[anfang, ende] => Form::Linie { anfang, ende },
            _ => return Ok(None),
        },
        "arc" => match element_punkte(namen, rest, "arc", 3, zeile)?.as_slice() {
            &[mitte, anfang, ende] => Form::Bogen {
                mitte,
                anfang,
                ende,
            },
            _ => return Ok(None),
        },
        "circle" => match element_punkte(namen, rest, "circle", 2, zeile)?.as_slice() {
            &[mitte, rand] => Form::Kreis { mitte, rand },
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    Ok(Some(form))
}

/// Liest die Zeile `note P "Text" ne`.
fn lies_anmerkung<'a>(
    namen: &HashMap<String, PunktNr>,
    (zeile, rest): (&'a str, &'a str),
    nr: usize,
) -> Result<Anmerkung, Werkzeugfehler<'a>> {
    let (name, nach) = erstes_wort(rest);
    if name.is_empty() {
        return Err(fehler(zeile, SkizzenFehler::AnmerkungOhnePunkt));
    }
    let punkt = namen.get(gefaltet(name).as_ref()).copied().ok_or_else(|| {
        fehler(
            name,
            SkizzenFehler::PunktUnbekannt {
                name: name.to_owned(),
            },
        )
    })?;
    let Some(innen) = nach.strip_prefix('"') else {
        return Err(fehler(
            if nach.is_empty() { zeile } else { nach },
            SkizzenFehler::AnmerkungOhneText,
        ));
    };
    let Some((text, hinten)) = innen.split_once('"') else {
        return Err(fehler(nach, SkizzenFehler::AnmerkungOhneText));
    };
    let hinten = hinten.trim();
    let anker = if hinten.is_empty() {
        Anker::STANDARD
    } else {
        Anker::von(hinten).ok_or_else(|| {
            fehler(
                hinten,
                SkizzenFehler::AnmerkungAnker {
                    text: hinten.to_owned(),
                },
            )
        })?
    };
    Ok(Anmerkung {
        punkt,
        text: text.to_owned(),
        anker,
        zeile: nr,
    })
}

/// Liest die Zeile `path Weg A B (M) C`.
#[expect(
    clippy::too_many_lines,
    reason = "Name, Punktreihe und Stück je Paar der Reihe nach"
)]
fn lies_weg<'a>(
    skizze: &Skizze,
    namen: &HashMap<String, PunktNr>,
    (zeile, rest): (&'a str, &'a str),
    nr: usize,
) -> Result<Weg, Werkzeugfehler<'a>> {
    let (name, punkte) = erstes_wort(rest);
    if name.is_empty() {
        return Err(fehler(zeile, SkizzenFehler::WegOhneName));
    }
    let gefaltet_name = gefaltet(name).into_owned();
    if !ist_groessenname(&gefaltet_name)
        || namen.contains_key(&gefaltet_name)
        || skizze.wege.iter().any(|w| w.name == gefaltet_name)
    {
        return Err(fehler(
            name,
            SkizzenFehler::WegnameUngueltig {
                name: name.to_owned(),
            },
        ));
    }
    let punkt = |stueck: &'a str| -> Result<PunktNr, Werkzeugfehler<'a>> {
        namen
            .get(gefaltet(stueck).as_ref())
            .copied()
            .ok_or_else(|| {
                fehler(
                    stueck,
                    SkizzenFehler::PunktUnbekannt {
                        name: stueck.to_owned(),
                    },
                )
            })
    };
    // Die Punkte, je mit dem Mittelpunkt des Bogens zum nächsten, wenn einer genannt ist.
    let mut reihe: Vec<(PunktNr, Option<PunktNr>)> = Vec::new();
    for stueck in punkte.split_whitespace() {
        if let Some(innen) = stueck.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            let m = punkt(innen)?;
            match reihe.last_mut() {
                Some(letzter) if letzter.1.is_none() => letzter.1 = Some(m),
                _ => {
                    return Err(fehler(
                        stueck,
                        SkizzenFehler::WegKlammer {
                            text: stueck.to_owned(),
                        },
                    ));
                }
            }
        } else {
            reihe.push((punkt(stueck)?, None));
        }
    }
    if reihe.len() < 2 {
        return Err(fehler(zeile, SkizzenFehler::WegZuKurz));
    }
    let name_von = |p: PunktNr| skizze.punkt(p).map_or_else(String::new, |p| p.name.clone());
    let mut stuecke = Vec::with_capacity(reihe.len() - 1);
    for paar in reihe.windows(2) {
        let [(a, mitte), (b, _)] = paar else { continue };
        let treffer: Vec<(&Skizzenelement, bool)> = skizze
            .elemente
            .iter()
            .filter_map(|e| match e.form {
                Form::Linie { anfang, ende } if mitte.is_none() => {
                    if (anfang, ende) == (*a, *b) {
                        Some((e, true))
                    } else if (ende, anfang) == (*a, *b) {
                        Some((e, false))
                    } else {
                        None
                    }
                }
                Form::Bogen {
                    mitte: m,
                    anfang,
                    ende,
                } if mitte.is_none_or(|w| w == m) => {
                    if (anfang, ende) == (*a, *b) {
                        Some((e, true))
                    } else if (ende, anfang) == (*a, *b) {
                        Some((e, false))
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();
        match treffer.as_slice() {
            [(e, vorwaerts)] => stuecke.push(Wegstueck {
                form: e.form,
                vorwaerts: *vorwaerts,
            }),
            [] => {
                return Err(fehler(
                    zeile,
                    SkizzenFehler::WegNichtVerbunden {
                        von: name_von(*a),
                        nach: name_von(*b),
                    },
                ));
            }
            viele => {
                return Err(fehler(
                    zeile,
                    SkizzenFehler::WegMehrdeutig {
                        von: name_von(*a),
                        nach: name_von(*b),
                        elemente: viele
                            .iter()
                            .map(|(e, _)| skizze.elementname(e))
                            .collect::<Vec<_>>()
                            .join("; "),
                    },
                ));
            }
        }
    }
    Ok(Weg {
        name: gefaltet_name,
        zeile: nr,
        punkte: reihe.iter().map(|&(p, _)| p).collect(),
        stuecke,
    })
}

/// Die Wörter der Elemente.
const ELEMENTWOERTER: [&str; 3] = ["line", "arc", "circle"];

impl Werkzeug for Skizze {
    const ART: Werkzeugart = Werkzeugart::Skizze;
    const WORT: &'static str = SKIZZE;
    const ZEILENWOERTER: &'static [&'static str] = &[
        "point",
        "line",
        "arc",
        "circle",
        "construction",
        "path",
        "note",
        "fix",
        "coincident",
        "on",
        "horizontal",
        "vertical",
        "parallel",
        "perpendicular",
        "tangent",
        "equal",
        "symmetric",
        "midpoint",
        "distance",
        "distance_x",
        "distance_y",
        "angle",
        "radius",
        "diameter",
    ];
    const ERGEBNISSE: &'static [&'static str] = &flaeche::ERGEBNISSE;
    const EINHEIT: Kopfeinheit = Kopfeinheit::Laenge;

    #[expect(
        clippy::too_many_lines,
        reason = "Punkte, Elemente, Konturen, Bedingungen der Reihe nach"
    )]
    fn lies<'a>(kopf: &Werkzeugkopf, zeilen: &[&'a str]) -> Gelesen<'a, Self> {
        let mut skizze = Self {
            zwei_einheiten: kopf.hat_zwei_einheiten(),
            ..Self::default()
        };
        let mut fehlerliste = Vec::new();
        let mut namen: HashMap<String, PunktNr> = HashMap::new();
        // Erst die Punkte: Elemente dürfen Punkte nennen, die später stehen.
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            if wort != "point" {
                continue;
            }
            let (name, lage) = erstes_wort(rest);
            if name.is_empty() {
                fehlerliste.push(fehler(wort, SkizzenFehler::PunktOhneName));
                continue;
            }
            let gefaltet_name = gefaltet(name).into_owned();
            if !ist_groessenname(&gefaltet_name) {
                fehlerliste.push(fehler(
                    name,
                    SkizzenFehler::PunktnameUngueltig {
                        name: name.to_owned(),
                    },
                ));
                continue;
            }
            // Eine unlesbare Lage ist ein Fehler, der Punkt bleibt bekannt: Elemente, die ihn
            // nennen, melden nichts dazu.
            let lage_zahlen = lies_lage(lage).unwrap_or_else(|| {
                let stueck = if lage.is_empty() { name } else { lage };
                fehlerliste.push(fehler(
                    stueck,
                    SkizzenFehler::LageUnlesbar {
                        text: lage.to_owned(),
                    },
                ));
                [0.0, 0.0]
            });
            if namen.contains_key(&gefaltet_name) {
                fehlerliste.push(fehler(
                    name,
                    SkizzenFehler::PunktDoppelt {
                        name: name.to_owned(),
                    },
                ));
                continue;
            }
            namen.insert(gefaltet_name.clone(), PunktNr(skizze.punkte.len()));
            skizze.punkte.push(Skizzenpunkt {
                name: gefaltet_name,
                lage: lage_zahlen,
                zeile: i,
            });
        }
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            let (konstruktion, element) = match wort {
                "construction" => (true, rest),
                w if ELEMENTWOERTER.contains(&w) => (false, *zeile),
                _ => continue,
            };
            match lies_element(&namen, element) {
                Ok(Some(form)) if skizze.zwei_einheiten && !matches!(form, Form::Linie { .. }) => {
                    fehlerliste.push(fehler(
                        zeile,
                        SkizzenFehler::RundMitZweiEinheiten { wort: form.wort() },
                    ));
                }
                Ok(Some(form)) => skizze.elemente.push(Skizzenelement {
                    form,
                    konstruktion,
                    zeile: i,
                }),
                Ok(None) => {
                    fehlerliste.push(fehler(zeile, SkizzenFehler::KonstruktionOhneElement));
                }
                Err(f) => fehlerliste.push(f),
            }
        }
        // Die Konturen, wenn die Elemente fehlerfrei sind.
        if fehlerliste.is_empty() {
            match flaeche::konturen(&skizze) {
                Ok((konturen, randpunkte, offene)) => {
                    skizze.konturen = konturen;
                    skizze.randpunkte = randpunkte;
                    skizze.offene_randpunkte = flaeche::randpunkte_offener(&skizze, &offene);
                    skizze.offene = offene;
                }
                Err((zeile, f)) => fehlerliste.push(fehler(
                    zeilen.get(zeile).copied().unwrap_or_default(),
                    SkizzenFehler::Kontur(f),
                )),
            }
        }
        // Die Wege nennen Punkte und Elemente.
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            if wort != "path" {
                continue;
            }
            match lies_weg(&skizze, &namen, (zeile, rest), i) {
                Ok(weg) => skizze.wege.push(weg),
                Err(f) => fehlerliste.push(f),
            }
        }
        // Die Anmerkungen nennen Punkte.
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            if wort != "note" {
                continue;
            }
            match lies_anmerkung(&namen, (zeile, rest), i) {
                Ok(a) => skizze.anmerkungen.push(a),
                Err(f) => fehlerliste.push(f),
            }
        }
        // Zuletzt die Bedingungen: Sie nennen Punkte und Elemente.
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            let Some(art) = Bedingungsart::von(wort) else {
                continue;
            };
            match lies_bedingung(&skizze, art, zeile, rest, i) {
                Ok(b) => skizze.bedingungen.push(b),
                Err(f) => fehlerliste.push(f),
            }
        }
        if skizze.zwei_einheiten {
            for b in &skizze.bedingungen {
                if let Some(f) = skizze.achsen_gemischt(b)
                    && let Some(zeile) = zeilen.get(b.zeile)
                {
                    fehlerliste.push(fehler(zeile, f));
                }
            }
        }
        (skizze, fehlerliste)
    }

    fn innengroessen(&self, kopf: &Werkzeugkopf) -> Vec<Innengroesse> {
        let einheit_x = kopf.einheit.clone().unwrap_or_else(|| "m".to_owned());
        let einheit_y = kopf
            .einheit_der_y_achse()
            .map_or_else(|| einheit_x.clone(), str::to_owned);
        let (grenze_x, grenze_y) = (
            BEREICH_JE_AUSDEHNUNG * self.ausdehnung_achse(Achse::X),
            BEREICH_JE_AUSDEHNUNG * self.ausdehnung_achse(Achse::Y),
        );
        let grenze = BEREICH_JE_AUSDEHNUNG * self.ausdehnung();
        let mut groessen = Vec::with_capacity(2 * self.punkte.len());
        for punkt in &self.punkte {
            for (achse, start) in [Achse::X, Achse::Y].into_iter().zip(punkt.lage) {
                let (einheit, g) = match (self.zwei_einheiten, achse) {
                    (false, _) => (&einheit_x, grenze),
                    (true, Achse::X) => (&einheit_x, grenze_x),
                    (true, Achse::Y) => (&einheit_y, grenze_y),
                };
                groessen.push(Innengroesse {
                    endung: format!("{}.{}", punkt.name, achse.wort()),
                    einheit: einheit.clone(),
                    start,
                    bereich: Some((-g, g)),
                    beschreibung: format!("{} {}", punkt.name, achse.wort()),
                });
            }
        }
        if let Some(w) = flaeche::werte_an_der_zeichnung(self) {
            let punkt = |p: PunktNr| self.punkt(p).map(|p| p.lage);
            let (i1, i2) = flaeche::hauptmomente(w.iy, w.iz, w.iyz);
            let rand = |achse, c: f64| {
                flaeche::randabstand(&self.randpunkte, achse, &c, &punkt).unwrap_or(1.0)
            };
            let starts = [
                w.flaeche,
                w.umfang,
                w.cy,
                w.cz,
                w.iy,
                w.iz,
                w.iyz,
                i1,
                i2,
                w.iy / rand(Achse::Y, w.cz),
                w.iz / rand(Achse::X, w.cy),
            ];
            for (ergebnis, start) in flaeche::ERGEBNISSE.into_iter().zip(starts) {
                if (self.zwei_einheiten || self.konturen.is_empty())
                    && !ZWEI_EINHEITEN_ERGEBNISSE.contains(&ergebnis)
                {
                    continue;
                }
                let k = flaeche::potenz(ergebnis);
                let (einheit, g) = if self.zwei_einheiten {
                    match ergebnis {
                        "centroid_x" => (einheit_x.clone(), grenze_x),
                        "centroid_y" => (einheit_y.clone(), grenze_y),
                        _ => (produkt_einheit(&einheit_x, &einheit_y), grenze_x * grenze_y),
                    }
                } else {
                    let einheit = match k {
                        1 => einheit_x.clone(),
                        k => format!("{einheit_x}^{k}"),
                    };
                    (einheit, grenze.powi(k))
                };
                groessen.push(Innengroesse {
                    endung: ergebnis.to_owned(),
                    einheit,
                    start,
                    bereich: Some((-g, g)),
                    beschreibung: ergebnis.to_owned(),
                });
            }
        }
        groessen
    }

    fn gleichungen(&self, _kopf: &Werkzeugkopf, senke: &mut Senke<'_>) {
        // Der Bogen selbst verlangt gleichen Abstand von Anfang und Ende zur Mitte.
        for element in &self.elemente {
            if let Form::Bogen {
                mitte,
                anfang,
                ende,
            } = element.form
            {
                let (Some(a), Some(e)) = (
                    self.abstand_quadrat(senke, mitte, anfang),
                    self.abstand_quadrat(senke, mitte, ende),
                ) else {
                    continue;
                };
                let ort = Zeilenort {
                    zeile: element.zeile,
                    von: 0,
                    bis: 0,
                };
                senke.gleichung(self.elementname(element), Some(ort), e, a);
            }
        }
        for b in &self.bedingungen {
            let ort = Zeilenort {
                zeile: b.zeile,
                von: 0,
                bis: 0,
            };
            if let Some(paare) = bedingung::gleichungen(self, b, senke) {
                for (links, rechts) in paare {
                    senke.gleichung(b.name.clone(), Some(ort), links, rechts);
                }
            }
        }
        self.feste_lage(senke);
        self.flaechengleichungen(senke);
    }

    fn ast_treu(&self) -> bool {
        true
    }

    fn hinweise(&self, kopf: &Werkzeugkopf) -> Vec<super::Werkzeughinweis> {
        let name = |p: PunktNr| self.punkt(p).map_or_else(String::new, |p| p.name.clone());
        // Eine offene Kette, die ein Weg von Ende zu Ende abläuft, ist gewollt (Leitung, Bahn).
        let weg_ueber = |k: &flaeche::OffeneKette| {
            self.wege.iter().any(|w| {
                let (erster, letzter) = (w.punkte.first(), w.punkte.last());
                (erster, letzter) == (Some(&k.von), Some(&k.bis))
                    || (erster, letzter) == (Some(&k.bis), Some(&k.von))
            })
        };
        self.offene
            .iter()
            .filter(|k| !weg_ueber(k))
            .map(|k| super::Werkzeughinweis {
                zeile: k.zeile,
                wort: name(k.von),
                ursache: crate::bild::Hinweisursache::KonturOffen {
                    werkzeug: kopf.name.clone(),
                    von: name(k.von),
                    bis: name(k.bis),
                },
            })
            .collect()
    }

    fn formelstuecke(zeile: &str) -> Vec<(usize, usize)> {
        let (wort, rest) = erstes_wort(zeile);
        if Bedingungsart::von(wort).is_none() {
            return Vec::new();
        }
        let Some((_, nach)) = rest.split_once('=') else {
            return Vec::new();
        };
        nach.split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| {
                let ort = Zeilenort::von(0, zeile, w);
                (ort.von, ort.bis)
            })
            .collect()
    }
}

impl Skizze {
    /// Legt fest, was nach den Bedingungen von der Lage der ganzen Skizze noch frei ist: die
    /// Verschiebung am ersten Punkt, die Drehung an der Richtung der ersten Strecke (ohne
    /// Strecke an den ersten beiden Punkten). Beides wie gezeichnet.
    fn feste_lage(&self, senke: &mut Senke<'_>) {
        let Some(erster) = self.punkte.first() else {
            return;
        };
        let p0 = PunktNr(0);
        if !self.haelt_verschiebung() {
            for (achse, wert) in [Achse::X, Achse::Y].into_iter().zip(erster.lage) {
                if let Some(k) = self.koord(senke, p0, achse) {
                    senke.gleichung(
                        format!("{} {}", erster.name, achse.wort()),
                        None,
                        k,
                        Ausdruck::Zahl(wert),
                    );
                }
            }
        }
        // Ein Randpunkt, der nur seinen Kreis trägt: Sein Winkel ist keine Freiheit der
        // Geometrie, er bleibt wie gezeichnet.
        let raender = self.nur_randpunkte();
        for &(m, p) in &raender {
            self.richtung_wie_gezeichnet(senke, m, p);
        }
        if self.haelt_drehung() {
            return;
        }
        let strecke = self.elemente.iter().find_map(|e| match e.form {
            Form::Linie { anfang, ende } => Some((anfang, ende)),
            Form::Bogen { .. } | Form::Kreis { .. } => None,
        });
        let Some((a, b)) = strecke.or_else(|| (self.punkte.len() >= 2).then_some((p0, PunktNr(1))))
        else {
            return;
        };
        if raender.contains(&(a, b)) {
            return;
        }
        self.richtung_wie_gezeichnet(senke, a, b);
    }

    /// Die Kreise `M P`, deren Randpunkt `P` nirgends sonst vorkommt (kein anderes Element,
    /// keine Bedingung außer über den Kreis selbst).
    fn nur_randpunkte(&self) -> Vec<(PunktNr, PunktNr)> {
        let mut raender = Vec::new();
        for (i, e) in self.elemente.iter().enumerate() {
            let Form::Kreis { mitte, rand } = e.form else {
                continue;
            };
            let in_element = self
                .elemente
                .iter()
                .enumerate()
                .any(|(j, f)| j != i && f.form.punkte().contains(&rand));
            let in_bedingung = self.bedingungen.iter().any(|b| {
                b.bezuege.iter().any(|z| match *z {
                    Bezug::Punkt(p) => p == rand,
                    Bezug::Gerade(a, b) => a == rand || b == rand,
                    Bezug::Rund { mitte: m, rand: r } => r == rand && m != mitte,
                })
            });
            if !in_element && !in_bedingung && !raender.contains(&(mitte, rand)) {
                raender.push((mitte, rand));
            }
        }
        raender
    }

    /// `(B − A) × Richtung wie gezeichnet = 0`.
    fn richtung_wie_gezeichnet(&self, senke: &mut Senke<'_>, a: PunktNr, b: PunktNr) {
        let (Some(pa), Some(pb)) = (self.punkt(a), self.punkt(b)) else {
            return;
        };
        let richtung = [pb.lage[0] - pa.lage[0], pb.lage[1] - pa.lage[1]];
        let d = |achse| -> Option<Ausdruck> {
            Some(sub(
                self.koord(senke, b, achse)?,
                self.koord(senke, a, achse)?,
            ))
        };
        let (Some(dy), Some(dz)) = (d(Achse::X), d(Achse::Y)) else {
            return;
        };
        // (B - A) × Richtung = 0
        let kreuz = sub(
            Ausdruck::Mul(Box::new(dy), Box::new(Ausdruck::Zahl(richtung[1]))),
            Ausdruck::Mul(Box::new(dz), Box::new(Ausdruck::Zahl(richtung[0]))),
        );
        senke.gleichung(
            format!("{} {}", pa.name, pb.name),
            None,
            kreuz,
            Ausdruck::Zahl(0.0),
        );
    }

    /// Die Punkte, die nach `freiheit` noch beweglich sind.
    #[must_use]
    pub fn freie_punkte(
        &self,
        eintrag: &Werkzeugeintrag,
        freiheit: &Werkzeugfreiheit,
    ) -> Vec<PunktNr> {
        let frei = |i: usize| {
            eintrag
                .groessen
                .get(i)
                .is_some_and(|g| freiheit.freie.contains(g))
        };
        (0..self.punkte.len())
            .filter(|&k| frei(2 * k) || frei(2 * k + 1))
            .map(PunktNr)
            .collect()
    }

    /// Die Elemente (Plätze in [`Skizze::elemente`]), die einen freien Punkt haben.
    #[must_use]
    pub fn freie_elemente(&self, freie: &[PunktNr]) -> Vec<usize> {
        self.elemente
            .iter()
            .enumerate()
            .filter(|(_, e)| e.form.punkte().iter().any(|p| freie.contains(p)))
            .map(|(i, _)| i)
            .collect()
    }

    /// Die Bedingungen (Plätze in [`Skizze::bedingungen`]), die nach `freiheit` von
    /// früheren abhängen: überbestimmt.
    #[must_use]
    pub fn ueberbestimmte(
        &self,
        eintrag: &Werkzeugeintrag,
        freiheit: &Werkzeugfreiheit,
    ) -> Vec<usize> {
        let zeilen = eintrag.abhaengige_zeilen(freiheit);
        self.bedingungen
            .iter()
            .enumerate()
            .filter(|(_, b)| zeilen.contains(&b.zeile))
            .map(|(i, _)| i)
            .collect()
    }

    /// Die offenen Ketten: Sie zählen nicht zur Fläche ([`flaeche::konturen`]).
    #[must_use]
    pub fn offene_ketten(&self) -> &[flaeche::OffeneKette] {
        &self.offene
    }

    /// Die Konturen der Fläche ([`flaeche`]), leer ohne geschlossene Kontur.
    #[must_use]
    pub fn konturen(&self) -> &[Kontur] {
        &self.konturen
    }

    /// Die Gleichungen der Querschnittswerte, wenn die Skizze Fläche hat.
    fn flaechengleichungen(&self, senke: &mut Senke<'_>) {
        if self.konturen.is_empty() && self.offene.is_empty() {
            return;
        }
        let punkt = |p: PunktNr| -> Option<[Ausdruck; 2]> {
            Some([
                self.koord(senke, p, Achse::X)?,
                self.koord(senke, p, Achse::Y)?,
            ])
        };
        let Some((i, umfang)) = flaeche::flaechenintegrale(self, &punkt) else {
            return;
        };
        let q = |n: &str| senke.innen(n);
        if self.zwei_einheiten || self.konturen.is_empty() {
            if let (Some(area), Some(cy), Some(cz)) = (q("area"), q("centroid_x"), q("centroid_y"))
            {
                for (name, links, rechts) in [
                    ("area", area.clone(), i.a),
                    ("centroid_x", cy, i.sy.durch(area.clone())),
                    ("centroid_y", cz, i.sz.durch(area)),
                ] {
                    senke.gleichung(name.to_owned(), None, links, rechts);
                }
            }
            return;
        }
        let (
            Some(area),
            Some(perimeter),
            Some(cy),
            Some(cz),
            Some(iy),
            Some(iz),
            Some(iyz),
            Some(i1),
            Some(i2),
            Some(wy),
            Some(wz),
        ) = (
            q("area"),
            q("perimeter"),
            q("centroid_x"),
            q("centroid_y"),
            q("inertia_x"),
            q("inertia_y"),
            q("inertia_xy"),
            q("inertia_1"),
            q("inertia_2"),
            q("section_modulus_x"),
            q("section_modulus_y"),
        )
        else {
            return;
        };
        let rand_z = flaeche::randabstand(&self.randpunkte, Achse::Y, &cz, &punkt);
        let rand_y = flaeche::randabstand(&self.randpunkte, Achse::X, &cy, &punkt);
        let (h1, h2) = flaeche::hauptmomente(iy.clone(), iz.clone(), iyz.clone());
        let mut gleichungen = vec![
            ("area", area.clone(), i.a),
            ("perimeter", perimeter, umfang),
            ("centroid_x", cy.clone(), i.sy.durch(area.clone())),
            ("centroid_y", cz.clone(), i.sz.durch(area.clone())),
            (
                "inertia_x",
                iy.clone(),
                i.izz.minus(area.clone().mal(cz.clone().quadrat())),
            ),
            (
                "inertia_y",
                iz.clone(),
                i.iyy.minus(area.clone().mal(cy.clone().quadrat())),
            ),
            ("inertia_xy", iyz, i.iyz.minus(area.mal(cy).mal(cz))),
            ("inertia_1", i1, h1),
            ("inertia_2", i2, h2),
        ];
        if let (Some(ez), Some(ey)) = (rand_z, rand_y) {
            gleichungen.push(("section_modulus_x", wy, iy.durch(ez)));
            gleichungen.push(("section_modulus_y", wz, iz.durch(ey)));
        }
        for (name, links, rechts) in gleichungen {
            senke.gleichung(name.to_owned(), None, links, rechts);
        }
    }

    /// Die Koordinate eines Punkts als Formel.
    pub(crate) fn koord(&self, senke: &Senke<'_>, nr: PunktNr, achse: Achse) -> Option<Ausdruck> {
        senke.innen(&self.koordinate(nr, achse)?)
    }

    /// `(Q.x - P.x)^2 + (Q.y - P.y)^2`.
    fn abstand_quadrat(&self, senke: &Senke<'_>, p: PunktNr, q: PunktNr) -> Option<Ausdruck> {
        let d = |achse| -> Option<Ausdruck> {
            Some(quadrat(sub(
                self.koord(senke, q, achse)?,
                self.koord(senke, p, achse)?,
            )))
        };
        Some(add(d(Achse::X)?, d(Achse::Y)?))
    }

    /// Name eines Elements wie in seiner Zeile: `line A B`.
    pub(crate) fn elementname(&self, element: &Skizzenelement) -> String {
        let mut name = element.form.wort().to_owned();
        for nr in element.form.punkte() {
            name.push(' ');
            name.push_str(self.punkt(nr).map_or("?", |p| p.name.as_str()));
        }
        name
    }
}

pub(crate) fn add(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    Ausdruck::Add(Box::new(a), Box::new(b))
}

pub(crate) fn sub(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    Ausdruck::Sub(Box::new(a), Box::new(b))
}

pub(crate) fn quadrat(a: Ausdruck) -> Ausdruck {
    Ausdruck::Pot(Box::new(a), Box::new(Ausdruck::Zahl(2.0)))
}

/// Die Einheit von `x * y` für Flächen unter einer Kurve: `m` und `N/m` geben `N`, sonst das
/// Produkt, mit Klammern nur um Zusammengesetztes.
fn produkt_einheit(x: &str, y: &str) -> String {
    if let Some(zaehler) = y.strip_suffix(&format!("/{x}")) {
        return zaehler.to_owned();
    }
    let einfach = |e: &str| e.chars().all(|c| c.is_alphanumeric() || c == '^');
    let klammer = |e: &str| {
        if einfach(e) {
            e.to_owned()
        } else {
            format!("({e})")
        }
    };
    format!("{}*{}", klammer(x), klammer(y))
}
