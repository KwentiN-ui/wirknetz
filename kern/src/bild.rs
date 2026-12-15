//! Was im Bild einer Ebene liegt: die Arten der Elemente ([`Bildart`]), die Elemente selbst
//! ([`Bildelement`]) und die Hinweise des Lesens ([`Hinweis`]).
//!
//! Wo die Elemente im Bild liegen, steht nicht im Text: Die Oberfläche ordnet das Bild
//! jeder Ebene allein aus den Beziehungen der Elemente an.

use std::fmt;

use crate::id::{AuswahlId, BlockId, Ebene, GroesseId, GruppenId, Modellebene, TeilId, WerkzeugId};
use crate::lesen::Zeile;
use crate::quelltext::Elementart;
use crate::textstelle::{Datei, Spanne, Stelle};
use crate::werkzeug::Werkzeugart;

/// Art eines Elements im Bild, nach dem ersten Wort seiner Zeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bildart {
    /// `quantity`.
    Groesse,
    /// `block`: ein Block jeder Wissensform, auch ein Nachweis, ein Fallblock, eine
    /// Stufentabelle oder eine Kennlinie.
    Block,
    /// `part`.
    Teil,
    /// `variants` ohne Spalten.
    Auswahl,
    /// `variants` mit Spalten.
    Katalog,
    /// Ein Werkzeug mit seinem Wort (`sketch`).
    Werkzeug(Werkzeugart),
    /// `block` mit mehreren Zeilen ([`crate::gruppe`]); steht nicht in [`Bildart::ALLE`].
    Gruppe,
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
            Self::Block | Self::Gruppe => "block",
            Self::Teil => "part",
            Self::Auswahl | Self::Katalog => crate::lesen::VARIANTEN,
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
            Self::Block | Self::Gruppe => Elementart::Block,
            Self::Teil => Elementart::Teil,
            Self::Auswahl => Elementart::Auswahl,
            Self::Katalog => Elementart::Katalog,
            Self::Werkzeug(_) => Elementart::Werkzeug,
        }
    }

    /// Die Art des Eintrags für ein Element des Quelltexts; `None` für Elemente, die nicht
    /// im Bild liegen (Punkte, Datenreihen, Bausteine, `import`), und für Werkzeuge: Deren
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
    /// Ein Block mit mehreren Zeilen: Seine Blöcke liegen nicht einzeln im Bild, seine Kanten
    /// sind die Kanten seiner Zeilen ([`crate::gruppe`]).
    Gruppe(GruppenId<E>),
}

/// Wo ein Abschnitt (etwa `symbol`) im Text steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abschnitt {
    /// Die Datei.
    pub datei: Datei,
    /// Die Zeilen von der Kopfzeile bis `end`.
    pub zeilen: Spanne,
}

/// Warum ein Hinweis steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hinweisursache {
    /// Platz oder Metadaten einer Zeile stimmen nicht ([`crate::metadaten`]).
    Metadaten {
        /// Was nicht stimmt.
        meldung: crate::metadaten::MetadatenHinweis,
        /// Was es behebt, wenn eine Änderung des Texts es kann.
        aenderung: Option<crate::metadaten::Aenderung>,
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
    /// Ein Wert eines Punkts ist null oder negativ, seine Größe hat aber einen Bereich ab
    /// null und ist damit positiv: Eine Frage von diesem Punkt aus ist nicht rechenbar. Die
    /// Stelle ist der Wert. Der Editor bietet an, den Bereich der Größe zu entfernen (dann
    /// ist sie frei).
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
    /// Kein Block (auch kein Nachweis) und kein Teil der Ebene nennt die Größe; Punkte
    /// und Fragen zählen nicht ([`crate::modell::Freiheiten`] und seine
    /// Nachbarn). Oft fehlt hier noch ein Block. Die Stelle ist der Name der Größe.
    GroesseOhneVerwendung {
        /// Name der Größe.
        groesse: String,
        /// Der Baustein, in dem sie steht; `None` auf der obersten Ebene.
        baustein: Option<String>,
    },
    /// Genau ein Block nennt die Größe, und sie ist weder Anschluss noch einem Teil
    /// übergeben: Sie hat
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
    /// Eine Gruppe (`block Name:` mit mehreren Zeilen) hat mehr Gleichungen (ohne
    /// Ungleichungen und frühe Formen) als verschiedene Größen in ihnen. Die Stelle ist der
    /// Name der Gruppe.
    GruppeUeberbestimmt {
        /// Name der Gruppe.
        gruppe: String,
        /// Zahl der Gleichungen.
        gleichungen: usize,
        /// Zahl der verschiedenen Größen in ihnen.
        groessen: usize,
    },
    /// Die Zeilen einer Gruppe hängen über gemeinsame Größen nicht zusammen: Es sind mehrere
    /// getrennte Systeme. Die Stelle ist der Name der Gruppe.
    GruppeZerfaellt {
        /// Name der Gruppe.
        gruppe: String,
        /// Zahl der Zusammenhangskomponenten, mindestens zwei.
        teile: usize,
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
    /// Ein Anschluss mit Fluss ist nicht verbunden ([`crate::anschlussart`]): Sein Fluss hat
    /// keine Gleichung und ist eine gewöhnliche Größe der Frage (oft die Last). Die
    /// Korrektur setzt den Fluss null. Die Stelle ist der Name des Teils.
    AnschlussOffen {
        /// Der Anschluss, `f2.b`.
        anschluss: String,
        /// Die Flussglieder, `f2.b.F`.
        fluesse: Vec<String>,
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
                | Self::AnschlussOffen { .. }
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
            Self::Metadaten { meldung, .. } => write!(f, "{meldung}"),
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
            Self::AnschlussOffen { anschluss, fluesse } => schreibe!(
                f,
                "Anschluss {anschluss} ist offen: {} hat keine Gleichung; als Last in der Frage vorgeben oder null setzen, wenn nichts angreift",
                "connector {anschluss} is open: {} has no equation; give it as a load in the question or set it to zero if nothing acts there",
                fluesse.join(", ")
            ),
            Self::KonturOffen { werkzeug, von, bis } => schreibe!(
                f,
                "{werkzeug}: die Kontur ist zwischen {von} und {bis} offen und zählt nicht zur Fläche",
                "{werkzeug}: the contour is open between {von} and {bis} and does not count towards the area"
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
                 der Bereich ab null macht \"{groesse}\" positiv, für null und negative Werte \
                 den Bereich weglassen",
                "the value {wert} of \"{groesse}\" in the point \"{punkt}\" is not positive; \
                 the range from zero makes \"{groesse}\" positive, for zero and negative values \
                 leave out the range"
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
            Self::GruppeUeberbestimmt {
                gruppe,
                gleichungen,
                groessen,
            } => schreibe!(
                f,
                "die Gruppe \"{gruppe}\" hat {gleichungen} Gleichungen, aber nur {groessen} verschiedene Größen darin: Sie ist überbestimmt",
                "the group \"{gruppe}\" has {gleichungen} equations but only {groessen} distinct quantities in them: it is overdetermined"
            ),
            Self::GruppeZerfaellt { gruppe, teile } => schreibe!(
                f,
                "die Zeilen der Gruppe \"{gruppe}\" hängen über keine gemeinsame Größe zusammen, es sind {teile} getrennte Systeme",
                "the lines of the group \"{gruppe}\" share no quantity, they are {teile} separate systems"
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

/// Ein Abschnitt bis `end` (etwa `symbol`), wie er in der Datei steht, noch ungelesen.
#[derive(Debug, Default, Clone)]
pub(crate) struct RohBild<'a> {
    /// Die Kopfzeile.
    pub(crate) kopf: Option<Zeile<'a>>,
    /// Die Zeilen zwischen Kopfzeile und `end`.
    pub(crate) zeilen: Vec<Zeile<'a>>,
    /// Zeile von `end` (fehlt sie, die letzte Zeile des Abschnitts).
    pub(crate) ende: usize,
}
