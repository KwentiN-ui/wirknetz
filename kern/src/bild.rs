//! Die Lage der Elemente im Bild einer Ebene, wie sie im Text steht.
//!
//! Ein Abschnitt `layout … ende` je Ebene (in einem Baustein für dessen Ebene, außerhalb
//! jedes Bausteins für die oberste Ebene der Datei) nennt je Zeile ein Element und seinen
//! Ort:
//!
//! ```text
//! layout
//!     quantity T:          40, 480
//!     block Umfangskraft: 200, 480
//!     part lager:         400, 300
//! end
//! ```
//!
//! Die Art ist `quantity`, `block` (jede Wissensform, auch Nachweis, Fallblock,
//! Stufentabelle und Kennlinie), `part`, `choice` oder `catalog` ([`Bildart`]); der Name
//! steht wie im Text, der Doppelpunkt beendet ihn; der Ort sind zwei ganze Zahlen und meint
//! die Mitte des Elements ([`Bildort`]). Größe und Form eines Kastens und die Wege der Linien
//! stehen nicht im Text.
//!
//! Der Kern liest die Lage, prüft die Namen und reicht sie durch ([`Modell::lage`]); er
//! rechnet nichts damit. Das Modell ist mit und ohne Abschnitt dasselbe. Die Lage gehört
//! zur Ebene: Alle Teile eines Bausteins zeigen die Lage seiner Beschreibung
//! ([`crate::Baustein::beschreibung`]).
//!
//! Fehlt der Abschnitt oder ein Eintrag, ist das kein Fehler ([`Modell::ohne_ort`] nennt
//! die Elemente ohne Ort). Ein Eintrag für ein Element, das es auf der Ebene nicht gibt,
//! und ein zweiter Eintrag für dasselbe Element sind [`Hinweis`]e, keine Lesefehler: Die
//! Datei bleibt speicherbar, das Modell rechnet. Eine Zeile, die sich nicht lesen lässt,
//! ein zweiter Abschnitt auf derselben Ebene und ein Abschnitt ohne `end` sind Lesefehler
//! ([`BildFehler`]); sie lassen das Modell sonst unberührt.
//!
//! Geändert wird die Lage am [`crate::quelltext::Quelltext`]
//! ([`crate::quelltext::Quelltext::setze_lage`]).

use std::collections::HashMap;
use std::error::Error;
use std::fmt;

use crate::ausdruck::gefaltet;
use crate::id::{AuswahlId, BlockId, Ebene, GroesseId, Modellebene, TeilId, WerkzeugId};
use crate::lesen::{Abbruch, LeseUrsache, Sammler, Zeile, roh};
use crate::modell::Modell;
use crate::quelltext::Elementart;
use crate::textstelle::{Datei, Spanne, Stelle};
use crate::werkzeug::Werkzeugart;

/// Das Schlüsselwort, mit dem der Abschnitt beginnt.
pub const BILD: &str = "layout";

/// Art eines Eintrags im Abschnitt `layout`, nach seinem ersten Wort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bildart {
    /// `quantity`.
    Groesse,
    /// `block`: ein Block jeder Wissensform, auch ein Nachweis, ein Fallblock, eine
    /// Stufentabelle oder eine Kennlinie.
    Block,
    /// `part`.
    Teil,
    /// `choice`.
    Auswahl,
    /// `catalog`.
    Katalog,
    /// Ein Werkzeug mit seinem Wort (`sketch`).
    Werkzeug(Werkzeugart),
}

impl Bildart {
    /// Alle Arten in der Reihenfolge, in der Vorschläge sie nennen.
    pub const ALLE: [Self; 6] = [
        Self::Groesse,
        Self::Block,
        Self::Teil,
        Self::Auswahl,
        Self::Katalog,
        Self::Werkzeug(Werkzeugart::Skizze),
    ];

    /// Das Schlüsselwort der Art.
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::Groesse => "quantity",
            Self::Block => "block",
            Self::Teil => "part",
            Self::Auswahl => "choice",
            Self::Katalog => "catalog",
            Self::Werkzeug(art) => art.wort(),
        }
    }

    /// Die Art zu einem ersten Wort.
    #[must_use]
    pub fn von(wort: &str) -> Option<Self> {
        Self::ALLE
            .into_iter()
            .find(|a| a.wort() == wort)
            .or_else(|| Werkzeugart::von(wort).map(Self::Werkzeug))
    }
}

impl Bildart {
    /// Die Art des Elements im Quelltext, das ein Eintrag dieser Art nennt.
    #[must_use]
    pub fn elementart(self) -> Elementart {
        match self {
            Self::Groesse => Elementart::Groesse,
            Self::Block => Elementart::Block,
            Self::Teil => Elementart::Teil,
            Self::Auswahl => Elementart::Auswahl,
            Self::Katalog => Elementart::Katalog,
            Self::Werkzeug(_) => Elementart::Werkzeug,
        }
    }

    /// Die Art des Eintrags für ein Element des Quelltexts; `None` für Elemente, die nicht
    /// im Bild liegen (Punkte, Datenreihen, Bausteine, `use`), und für Werkzeuge: Deren
    /// Art steht erst im Wort der Kopfzeile, siehe [`crate::quelltext::Stueck::bildart`].
    #[must_use]
    pub fn von_elementart(art: Elementart) -> Option<Self> {
        if art == Elementart::Werkzeug {
            return None;
        }
        Self::ALLE.into_iter().find(|a| a.elementart() == art)
    }
}

impl fmt::Display for Bildart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.wort())
    }
}

/// Ein Ort im Bild: die Mitte eines Elements in Bildpunkten. Der Ursprung ist frei, `x`
/// wächst nach rechts, `y` nach unten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Bildort {
    /// Nach rechts.
    pub x: i32,
    /// Nach unten.
    pub y: i32,
}

impl fmt::Display for Bildort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, {}", self.x, self.y)
    }
}

/// Ein Element, das im Bild einer Ebene liegt. Die Kennungen tragen die Ebene `E` im Typ:
/// Elemente der Beschreibung eines Bausteins und des Modells lassen sich nicht vermischen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bildelement<E: Ebene = Modellebene> {
    /// Eine Größe der Ebene.
    Groesse(GroesseId<E>),
    /// Ein Block der Ebene (nicht die Spalten eines Katalogs; sie liegen mit dem Katalog).
    Block(BlockId<E>),
    /// Ein Teil der Ebene.
    Teil(TeilId<E>),
    /// Eine Auswahl oder ein Katalog der Ebene.
    Auswahl(AuswahlId<E>),
    /// Ein Werkzeug der Ebene (`sketch`); seine inneren Größen und Blöcke liegen in ihm.
    Werkzeug(WerkzeugId<E>),
}

impl<E: Ebene> Bildelement<E> {
    /// Dasselbe Element auf einer anderen Ebene (dieselbe Nummer).
    pub(crate) fn auf<F: Ebene>(self) -> Bildelement<F> {
        match self {
            Self::Groesse(id) => Bildelement::Groesse(id.auf()),
            Self::Block(id) => Bildelement::Block(id.auf()),
            Self::Teil(id) => Bildelement::Teil(id.auf()),
            Self::Auswahl(id) => Bildelement::Auswahl(id.auf()),
            Self::Werkzeug(id) => Bildelement::Werkzeug(id.auf()),
        }
    }
}

/// Ein Eintrag der Lage: ein Element mit seinem Ort und der Zeile, die ihn nennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lageeintrag<E: Ebene = Modellebene> {
    /// Das Element.
    pub element: Bildelement<E>,
    /// Sein Ort.
    pub ort: Bildort,
    /// Der Eintrag im Text: von der Art bis zur zweiten Zahl.
    pub stelle: Stelle,
}

/// Wo der Abschnitt `layout` einer Ebene im Text steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abschnitt {
    /// Die Datei.
    pub datei: Datei,
    /// Die Zeilen von `layout` bis `end`.
    pub zeilen: Spanne,
}

/// Die Lage der Elemente einer Ebene, wie sie im Text steht.
#[derive(Debug, Clone)]
pub struct Lage<E: Ebene = Modellebene> {
    eintraege: Vec<Lageeintrag<E>>,
    nach_element: HashMap<Bildelement<E>, usize>,
    abschnitt: Option<Abschnitt>,
}

impl<E: Ebene> Default for Lage<E> {
    fn default() -> Self {
        Self {
            eintraege: Vec::new(),
            nach_element: HashMap::new(),
            abschnitt: None,
        }
    }
}

impl<E: Ebene> Lage<E> {
    /// Die Einträge in der Reihenfolge des Texts, je Element einer.
    #[must_use]
    pub fn eintraege(&self) -> &[Lageeintrag<E>] {
        &self.eintraege
    }

    /// Der Eintrag eines Elements; `None`, wenn der Text keinen Ort für es nennt.
    #[must_use]
    pub fn eintrag(&self, element: Bildelement<E>) -> Option<&Lageeintrag<E>> {
        self.eintraege.get(*self.nach_element.get(&element)?)
    }

    /// Der Ort eines Elements; `None`, wenn der Text keinen nennt.
    #[must_use]
    pub fn ort(&self, element: Bildelement<E>) -> Option<Bildort> {
        self.eintrag(element).map(|e| e.ort)
    }

    /// Wo der Abschnitt steht; `None` ohne Abschnitt.
    #[must_use]
    pub fn abschnitt(&self) -> Option<Abschnitt> {
        self.abschnitt
    }

    /// Ob kein Element einen Ort hat.
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.eintraege.is_empty()
    }

    /// Dieselbe Lage auf einer anderen Ebene (dieselben Nummern).
    pub(crate) fn auf<F: Ebene>(self) -> Lage<F> {
        Lage {
            eintraege: self
                .eintraege
                .into_iter()
                .map(|e| Lageeintrag {
                    element: e.element.auf(),
                    ort: e.ort,
                    stelle: e.stelle,
                })
                .collect(),
            nach_element: self
                .nach_element
                .into_iter()
                .map(|(e, i)| (e.auf(), i))
                .collect(),
            abschnitt: self.abschnitt,
        }
    }
}

/// Lesefehler am Abschnitt `layout`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BildFehler {
    /// Ein zweiter Abschnitt `layout` auf derselben Ebene.
    ZweiterAbschnitt,
    /// Dem Abschnitt fehlt sein `end`.
    EndeFehlt,
    /// `layout :` am Zeilenanfang: gemeint ist ein Name, `layout` ist dort aber das
    /// Schlüsselwort des Abschnitts.
    AlsName,
    /// Eine Zeile im Abschnitt beginnt nicht mit `quantity`, `block`, `part`, `choice`
    /// oder `catalog`.
    UnbekannteArt {
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Der Ort ist nicht `x, y` mit zwei ganzen Zahlen.
    OrtUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
}

impl fmt::Display for BildFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZweiterAbschnitt => {
                schreibe!(
                    f,
                    "die Ebene hat schon einen Abschnitt `layout`; die Einträge in den ersten verschieben",
                    "the level already has a `layout` section; move the entries into the first one"
                )
            }
            Self::EndeFehlt => schreibe!(
                f,
                "dem Abschnitt `layout` fehlt `end`",
                "the section `layout` lacks `end`"
            ),
            Self::AlsName => schreibe!(
                f,
                "`layout` ist ein Schlüsselwort und beginnt den Abschnitt der Lage; als Name \
                 steht es direkt vor dem Doppelpunkt (`layout:`)",
                "`layout` is a keyword and starts the section of the layout; as a name \
                 it stands directly before the colon (`layout:`)"
            ),
            Self::UnbekannteArt { wort } => schreibe!(
                f,
                "\"{wort}\" ist keine Art im Abschnitt `layout` (quantity, block, part, choice, catalog)",
                "\"{wort}\" is not a kind in the section `layout` (quantity, block, part, choice, catalog)"
            ),
            Self::OrtUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist kein Ort; erwartet sind zwei ganze Zahlen `x, y`",
                "\"{text}\" is not a location; expected are two integers `x, y`"
            ),
        }
    }
}

impl Error for BildFehler {}

impl From<BildFehler> for LeseUrsache {
    fn from(fehler: BildFehler) -> Self {
        Self::Bild(fehler)
    }
}

/// Warum ein Hinweis steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hinweisursache {
    /// Ein Eintrag im Abschnitt `layout` nennt ein Element, das es auf der Ebene nicht gibt.
    BildOhneElement {
        /// Art des Eintrags.
        art: Bildart,
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Ein zweiter Eintrag im Abschnitt `layout` für dasselbe Element; der erste gilt.
    BildDoppelt {
        /// Art des Eintrags.
        art: Bildart,
        /// Der Name, wie er dasteht.
        name: String,
        /// Der erste Eintrag.
        erster: Stelle,
    },
    /// Ein Baustein hat Anschlüsse, und eine Verwendung greift an ihnen vorbei auf eine
    /// Größe zu, die kein Anschluss ist. Die Stelle ist das Element, das zugreift (der
    /// Block oder das Teil mit der Übergabe). Punkte geben keinen Hinweis.
    VorbeiAmAnschluss {
        /// Der Baustein.
        baustein: String,
        /// Das Teil, in das zugegriffen wird.
        teil: String,
        /// Die Größe im Baustein, die kein Anschluss ist.
        groesse: String,
    },
    /// Eine Zeile `port` im Abschnitt `symbol` nennt eine Größe, die kein Anschluss
    /// des Bausteins ist (oder die es nicht gibt).
    SymbolOhneAnschluss {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Ein zweiter Platz im Abschnitt `symbol` für denselben Anschluss; der erste gilt.
    SymbolDoppelt {
        /// Der Name, wie er dasteht.
        name: String,
        /// Der erste Platz.
        erster: Stelle,
    },
    /// Ein Platzhalter `{name}` in einem Text des Symbols nennt keine Größe des
    /// Bausteins; die Oberfläche zeigt ihn, wie er dasteht.
    SymbolOhneGroesse {
        /// Der Name im Platzhalter.
        name: String,
    },
    /// Ein Wert eines Punkts liegt außerhalb des Bereichs oder der Wertemenge seiner
    /// Größe. Die Stelle ist der Wert.
    PunktwertAusserhalb {
        /// Name des Punkts.
        punkt: String,
        /// Name der Größe.
        groesse: String,
    },
    /// Ein Wert eines Punkts ist null oder negativ, seine Größe hat aber keinen Bereich und
    /// ist damit positiv: Eine Frage von diesem Punkt aus ist nicht rechenbar. Die Stelle ist
    /// der Wert. Der Editor bietet an, hinter der Einheit der Größe einen nach oben offenen
    /// Bereich zu ergänzen (`0..`, bei einem negativen Wert ab diesem Wert).
    PunktwertNichtPositiv {
        /// Name des Punkts.
        punkt: String,
        /// Name der Größe.
        groesse: String,
        /// Der Wert, wie der Kern ihn schreibt.
        wert: String,
        /// Der Name der Größe in ihrer Zeile `quantity`; `None`, wenn sie nicht in der
        /// gelesenen Datei selbst steht (Baustein, genutzte Datei).
        name: Option<Stelle>,
    },
    /// Ein Wert eines Katalogs liegt außerhalb des Bereichs oder der Wertemenge der Größe
    /// seiner Spalte: Eine Frage mit dieser Zeile ist nicht rechenbar. Die Stelle ist die
    /// Zelle.
    KatalogwertAusserhalb {
        /// Name des Katalogs.
        katalog: String,
        /// Name der Zeile.
        zeile: String,
        /// Name der Größe der Spalte.
        groesse: String,
        /// Der Wert, wie der Kern ihn schreibt.
        wert: String,
        /// Der Bereich der Größe `von..bis`; `None`, wenn nur die Wertemenge verletzt ist.
        bereich: Option<String>,
    },
    /// Eine gespeicherte Frage ist nicht stellbar: Sie nennt etwas, das es nicht (mehr)
    /// gibt, oder widerspricht sich ([`crate::frage`]). Das Modell selbst bleibt heil.
    Frage {
        /// Name der Frage.
        frage: String,
        /// Was sie hindert.
        hindernis: crate::frage::Fragehindernis,
    },
    /// Kein Block (auch kein Nachweis) und kein Teil der Ebene nennt die Größe; Punkte,
    /// Fragen und die Lage zählen nicht ([`crate::modell::Freiheiten`] und seine
    /// Nachbarn). Oft fehlt hier noch ein Block. Die Stelle ist der Name der Größe.
    GroesseOhneVerwendung {
        /// Name der Größe.
        groesse: String,
        /// Der Baustein, in dem sie steht; `None` auf der obersten Ebene.
        baustein: Option<String>,
    },
    /// Genau ein Block nennt die Größe, und sie ist weder Anschluss noch einem Teil
    /// übergeben noch hat sie eine Art (`design`, `demand`, `uncertain`): Sie hat
    /// keine Gegenwirkung. Das ist oft richtig (ein Eingang wie die Last, ein Ergebnis wie
    /// die Masse) und darum ein leiser Hinweis, den die Oberfläche getrennt und
    /// zurückhaltend zeigt. Die Stelle ist der Name der Größe.
    GroesseInEinemBlock {
        /// Name der Größe.
        groesse: String,
        /// Name des einen Blocks.
        block: String,
        /// Der Baustein, in dem sie steht; `None` auf der obersten Ebene.
        baustein: Option<String>,
    },
    /// Ein Baustein der gelesenen Datei, den weder ein Teil des Modells noch ein anderer
    /// Baustein einsetzt. Eine Datei, die nur Bausteine trägt, bekommt den Hinweis nicht;
    /// ob eine andere Datei den Baustein nutzt, sieht das Lesen nicht. Die Stelle ist der
    /// Name des Bausteins.
    BausteinOhneVerwendung {
        /// Name des Bausteins.
        baustein: String,
    },
    /// Eine Größe oder ein Anschluss der gelesenen Datei hat keine Beschreibung in
    /// Anführungszeichen. Ohne sie steht in Listen und im Bild nur das Formelzeichen. Ein
    /// leiser Hinweis vom Bauen. Die Stelle ist der Name der Größe.
    BeschreibungFehlt {
        /// Name der Größe.
        groesse: String,
        /// Der Baustein, in dem sie steht; `None` auf der obersten Ebene.
        baustein: Option<String>,
    },
    /// Ein Werkzeug (etwa eine Skizze) lässt Teile frei beweglich: Es fehlen Bedingungen.
    /// Eine Frage, die das Werkzeug braucht, ist dann unterbestimmt. Die Stelle ist der
    /// Name des Werkzeugs.
    WerkzeugFrei {
        /// Name des Werkzeugs.
        werkzeug: String,
        /// Was noch frei ist (bei der Skizze die Punkte).
        frei: Vec<String>,
        /// Zahl der freien Richtungen.
        anzahl: usize,
    },
    /// Eine Bedingung eines Werkzeugs hängt von früheren ab: Sie widerspricht ihnen oder
    /// wiederholt sie. Die Stelle ist ihre Zeile.
    WerkzeugUeberbestimmt {
        /// Name des Werkzeugs.
        werkzeug: String,
        /// Die Bedingung, wie sie dasteht.
        bedingung: String,
    },
    /// Eine Kette von Elementen einer Skizze ist offen: Sie zählt nicht zur Fläche. Die
    /// Stelle ist der Punkt am ersten Ende in der Zeile seines Elements.
    KonturOffen {
        /// Name des Werkzeugs.
        werkzeug: String,
        /// Der Punkt am ersten Ende.
        von: String,
        /// Der Punkt am anderen Ende.
        bis: String,
    },
}

impl Hinweisursache {
    /// Ob der Hinweis leise ist: etwas, das oft richtig ist und das die Oberfläche
    /// getrennt und zurückhaltend zeigt ([`Hinweisursache::GroesseInEinemBlock`],
    /// [`Hinweisursache::BeschreibungFehlt`]).
    #[must_use]
    pub fn ist_leise(&self) -> bool {
        matches!(
            self,
            Self::GroesseInEinemBlock { .. } | Self::BeschreibungFehlt { .. }
        )
    }

    /// Ob der Hinweis einer vom Bauen ist: Er fällt am Netz ohne eine Frage auf
    /// (Größe ohne Verwendung, Größe in nur einem Block, Baustein ohne Verwendung,
    /// Beschreibung fehlt) und
    /// steht an fast jedem halb gebauten Modell. Die Oberfläche zeigt diese Gruppe für sich.
    #[must_use]
    pub fn ist_bauhinweis(&self) -> bool {
        matches!(
            self,
            Self::GroesseOhneVerwendung { .. }
                | Self::GroesseInEinemBlock { .. }
                | Self::BausteinOhneVerwendung { .. }
                | Self::BeschreibungFehlt { .. }
        )
    }
}

/// Ein Hinweis zu einer Stelle des Texts: etwas, das der Nutzer wissen sollte, das aber
/// weder das Lesen noch das Speichern noch das Rechnen hindert. Hinweise stehen neben den
/// Lesefehlern in [`crate::Gelesen::hinweise`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hinweis {
    /// Die Stelle, zu der er gehört.
    pub stelle: Stelle,
    /// Warum er steht.
    pub ursache: Hinweisursache,
}

impl fmt::Display for Hinweisursache {
    #[expect(clippy::too_many_lines, reason = "eine Meldung je Variante")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WerkzeugFrei {
                werkzeug,
                frei,
                anzahl,
            } => schreibe!(
                f,
                "{werkzeug} ist noch nicht ganz bestimmt ({anzahl} frei): es fehlen Bedingungen an {}",
                "{werkzeug} is not fully constrained yet ({anzahl} free): constraints are missing at {}",
                frei.join(", ")
            ),
            Self::WerkzeugUeberbestimmt {
                werkzeug,
                bedingung,
            } => schreibe!(
                f,
                "{werkzeug}: die Bedingung \"{bedingung}\" folgt schon aus den früheren oder widerspricht ihnen",
                "{werkzeug}: the constraint \"{bedingung}\" already follows from the earlier ones or contradicts them"
            ),
            Self::KonturOffen { werkzeug, von, bis } => schreibe!(
                f,
                "{werkzeug}: die Kontur ist zwischen {von} und {bis} offen und zählt nicht zur Fläche",
                "{werkzeug}: the contour is open between {von} and {bis} and does not count towards the area"
            ),
            Self::BildOhneElement { art, name } => schreibe!(
                f,
                "das Bild nennt {art} \"{name}\", das es auf dieser Ebene nicht gibt; den Namen korrigieren oder die Zeile löschen",
                "the layout names {art} \"{name}\", which does not exist on this level; fix the name or delete the line"
            ),
            Self::BildDoppelt { art, name, erster } => schreibe!(
                f,
                "das Bild nennt {art} \"{name}\" schon in Zeile {}; der erste Eintrag gilt",
                "the layout already names {art} \"{name}\" in line {}; the first entry applies",
                erster.zeile
            ),
            Self::VorbeiAmAnschluss {
                baustein,
                teil,
                groesse,
            } => schreibe!(
                f,
                "\"{teil}.{groesse}\" ist kein Anschluss des Bausteins \"{baustein}\", der Anschlüsse hat",
                "\"{teil}.{groesse}\" is not a port of the component \"{baustein}\", which has ports"
            ),
            Self::SymbolOhneAnschluss { name } => schreibe!(
                f,
                "das Symbol nennt einen Platz für \"{name}\", das kein Anschluss des Bausteins ist",
                "the symbol names a place for \"{name}\", which is not a port of the component"
            ),
            Self::SymbolDoppelt { name, erster } => schreibe!(
                f,
                "das Symbol nennt den Platz von \"{name}\" schon in Zeile {}; der erste gilt",
                "the symbol already names the place of \"{name}\" in line {}; the first applies",
                erster.zeile
            ),
            Self::SymbolOhneGroesse { name } => schreibe!(
                f,
                "der Platzhalter \"{{{name}}}\" nennt keine Größe des Bausteins",
                "the placeholder \"{{{name}}}\" names no quantity of the component"
            ),
            Self::PunktwertAusserhalb { punkt, groesse } => schreibe!(
                f,
                "der Wert von \"{groesse}\" im Punkt \"{punkt}\" liegt außerhalb des Bereichs der Größe",
                "the value of \"{groesse}\" in the point \"{punkt}\" is outside the range of the quantity"
            ),
            Self::PunktwertNichtPositiv {
                punkt,
                groesse,
                wert,
                ..
            } => schreibe!(
                f,
                "der Wert {wert} von \"{groesse}\" im Punkt \"{punkt}\" ist nicht positiv; \
                 ohne Bereich ist \"{groesse}\" positiv, für null und negative Werte braucht \
                 sie einen Bereich wie `0..`",
                "the value {wert} of \"{groesse}\" in the point \"{punkt}\" is not positive; \
                 without a range \"{groesse}\" is positive, zero and negative values need a \
                 range like `0..`"
            ),
            Self::KatalogwertAusserhalb {
                katalog,
                zeile,
                groesse,
                wert,
                bereich,
            } => {
                schreibe!(
                    f,
                    "der Wert {wert} von \"{groesse}\" in der Zeile \"{zeile}\" des Katalogs \"{katalog}\" liegt außerhalb ",
                    "the value {wert} of \"{groesse}\" in the row \"{zeile}\" of the catalog \"{katalog}\" is outside "
                )?;
                match bereich {
                    Some(bereich) => schreibe!(
                        f,
                        "des Bereichs {bereich} der Größe",
                        "the range {bereich} of the quantity"
                    )?,
                    None => schreibe!(
                        f,
                        "der erlaubten Werte der Größe",
                        "the allowed values of the quantity"
                    )?,
                }
                schreibe!(
                    f,
                    "; Fragen mit dieser Zeile sind nicht rechenbar",
                    "; questions with this row cannot be calculated"
                )
            }
            Self::Frage { frage, hindernis } => {
                schreibe!(
                    f,
                    "Frage \"{frage}\" ist nicht stellbar: {hindernis}",
                    "question \"{frage}\" cannot be asked: {hindernis}"
                )
            }
            Self::GroesseOhneVerwendung { groesse, .. } => schreibe!(
                f,
                "kein Block und kein Teil nennt \"{groesse}\"; hier fehlt wohl noch ein Block",
                "no block and no part names \"{groesse}\"; a block is probably still missing here"
            ),
            Self::GroesseInEinemBlock { groesse, block, .. } => schreibe!(
                f,
                "\"{groesse}\" steht nur im Block \"{block}\" und hat keine Gegenwirkung (Eingang oder Ergebnis)",
                "\"{groesse}\" is only in the block \"{block}\" and has no counter-effect (input or result)"
            ),
            Self::BausteinOhneVerwendung { baustein } => {
                schreibe!(
                    f,
                    "kein Teil verwendet den Baustein \"{baustein}\"",
                    "no part uses the component \"{baustein}\""
                )
            }
            Self::BeschreibungFehlt { groesse, .. } => schreibe!(
                f,
                "Beschreibung fehlt: am Ende der Zeile in Anführungszeichen, z. B. \"Breite des Balkens\". Sie steht dann neben {groesse} in Listen und im Bild.",
                "Description missing: at the end of the line in quotes, e.g. \"Width of the beam\". It then appears next to {groesse} in lists and in the picture."
            ),
        }
    }
}

impl fmt::Display for Hinweis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.stelle, self.ursache)
    }
}

/// Der Abschnitt `layout` einer Ebene, wie er in der Datei steht, noch ungelesen.
#[derive(Debug, Default)]
pub(crate) struct RohBild<'a> {
    /// Die Zeile `layout`.
    pub(crate) kopf: Option<Zeile<'a>>,
    /// Die Zeilen zwischen `layout` und `end`.
    pub(crate) zeilen: Vec<Zeile<'a>>,
    /// Zeile von `end` (fehlt sie, die letzte Zeile des Abschnitts).
    pub(crate) ende: usize,
}

/// Ein gelesener Eintrag: Art, Name (ohne Leerraum am Rand) und Ort.
pub(crate) struct Bildzeile<'a> {
    pub(crate) art: Bildart,
    pub(crate) name: &'a str,
    pub(crate) ort: Bildort,
}

/// Liest eine Zeile des Abschnitts aus ihrem Inhalt (ohne Kommentar und Leerraum am
/// Rand): `art name: x, y`.
pub(crate) fn lies_bildzeile(inhalt: &str) -> Result<Bildzeile<'_>, crate::lesen::Roh<'_>> {
    let (wort, rest) = crate::lesen::erstes_wort(inhalt);
    let art = Bildart::von(wort).ok_or_else(|| {
        roh(
            wort,
            BildFehler::UnbekannteArt {
                wort: wort.to_owned(),
            },
        )
    })?;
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
    let ort_stueck = nach.trim();
    let unlesbar = || {
        roh(
            if ort_stueck.is_empty() {
                inhalt
            } else {
                ort_stueck
            },
            BildFehler::OrtUnlesbar {
                text: ort_stueck.to_owned(),
            },
        )
    };
    let (x, y) = ort_stueck.split_once(',').ok_or_else(unlesbar)?;
    let zahl = |text: &str| text.trim().parse::<i32>().map_err(|_| unlesbar());
    Ok(Bildzeile {
        art,
        name,
        ort: Bildort {
            x: zahl(x)?,
            y: zahl(y)?,
        },
    })
}

/// Liest die Lage einer Ebene aus ihrem Abschnitt und löst die Namen im Netz der Ebene
/// auf. Unlesbare Zeilen sind Lesefehler; mit `hinweise` wird ein Eintrag ohne Element und
/// ein doppelter Eintrag als Hinweis vermerkt (ohne: stillschweigend ausgelassen, wenn die
/// Ebene eigene Fehler hat und deshalb Elemente fehlen können).
pub(crate) fn lies_lage(
    bild: &RohBild<'_>,
    netz: &Modell,
    hinweise: bool,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Lage, Abbruch> {
    let Some(kopf) = &bild.kopf else {
        return Ok(Lage::default());
    };
    let mut lage = Lage {
        eintraege: Vec::with_capacity(bild.zeilen.len()),
        nach_element: HashMap::with_capacity(bild.zeilen.len()),
        abschnitt: Some(Abschnitt {
            datei: kopf.datei,
            zeilen: Spanne {
                erste: kopf.nummer,
                letzte: bild.ende.max(kopf.nummer),
            },
        }),
    };
    // Teile der Ebene nach gefaltetem Namen, erst beim ersten Eintrag `teil` gebaut.
    let mut teile: Option<HashMap<String, TeilId>> = None;
    for zeile in &bild.zeilen {
        let eintrag = match lies_bildzeile(zeile.ganz) {
            Ok(eintrag) => eintrag,
            Err(fehler) => {
                sammler.melde(fehler)?;
                continue;
            }
        };
        let element = match eintrag.art {
            Bildart::Groesse
            | Bildart::Block
            | Bildart::Auswahl
            | Bildart::Katalog
            | Bildart::Werkzeug(_) => netz.bildelement(eintrag.art, eintrag.name),
            Bildart::Teil => teile
                .get_or_insert_with(|| {
                    netz.oberste_teile()
                        .filter_map(|id| Some((gefaltet(netz.teil(id)?.name()).into_owned(), id)))
                        .collect()
                })
                .get(gefaltet(eintrag.name).as_ref())
                .map(|id| Bildelement::Teil(*id)),
        };
        let stelle = sammler.karten.stelle(zeile.ganz);
        let Some(element) = element else {
            if hinweise {
                sammler.hinweis(Hinweis {
                    stelle,
                    ursache: Hinweisursache::BildOhneElement {
                        art: eintrag.art,
                        name: eintrag.name.to_owned(),
                    },
                });
            }
            continue;
        };
        if let Some(erster) = lage.eintrag(element) {
            if hinweise {
                sammler.hinweis(Hinweis {
                    stelle,
                    ursache: Hinweisursache::BildDoppelt {
                        art: eintrag.art,
                        name: eintrag.name.to_owned(),
                        erster: erster.stelle,
                    },
                });
            }
            continue;
        }
        lage.nach_element.insert(element, lage.eintraege.len());
        lage.eintraege.push(Lageeintrag {
            element,
            ort: eintrag.ort,
            stelle,
        });
    }
    Ok(lage)
}
