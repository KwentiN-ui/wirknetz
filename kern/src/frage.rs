//! Gespeicherte Fragen: der Abschnitt `question … ende` im Text eines Modells.
//!
//! Ein Modell bringt seine Fragen mit. Jede steht mit Namen auf der obersten Ebene der
//! gelesenen Datei:
//!
//! ```text
//! question Auslegung "Balken für gegebene Seilkraft auslegen"
//!     known   S = 50e3, L = 0.2, c = 0.01, Werkstoff = S235
//!     find   b, h
//!     checks Spannungsnachweis, Mindestbreite
//!     start     Bezug
//!     block     Verhaeltnis: h <= 3*b
//!     goal      vol min
//!     optimize b 0.03..0.1, h
//!     designcase  schwer: S = 80e3
//! end
//! ```
//!
//! Jede Zeile beginnt mit einem [`Fragewort`]; jedes Wort darf mehrfach stehen, die Listen
//! hängen sich aneinander, die Reihenfolge ist frei. `block`, `cases`, `steps` und
//! `curve` stehen wie im Modell (die Zeilen eines Fallblocks, einer
//! Stufentabelle und einer Kennlinie darunter) und gelten nur in dieser Frage. Eine Größe
//! unter `optimize` darf in `known` fehlen: Sie startet dann nur aus dem Raster.
//!
//! **Der Inhalt einer Frage macht das Modell nie unlesbar.** Schreibfehler im Abschnitt
//! sind Lesefehler ([`FragenFehler`]) und lassen nur die Frage wegfallen. Nennt eine Frage
//! etwas, das es nicht (mehr) gibt, oder widerspricht sie sich, sind das [`Hinweis`]e an
//! der Stelle ([`Fragehindernis`]); die Frage gilt dann als nicht stellbar, das Modell
//! bleibt heil und rechenbar. Ob eine Frage bestimmt und lösbar ist, prüft das Lesen nicht.
//!
//! Das Modell gibt seine Fragen heraus ([`Modell::fragen`]): Name, Beschreibung, Stelle,
//! die Einträge mit aufgelösten Kennungen und Stellen ([`Frageeintrag`]) und, wenn sie
//! stellbar ist, alles zum Stellen ([`Fragestellung`]): die [`Frage`] des Kerns mit
//! Zusatzblöcken, Nachweisen und Bezug, die Belegung des Orts und für die
//! Suche nach dem Besten Ziel, optimierte Größen und Auslegungsfälle. Prüfen
//! ([`crate::Struktur::pruefe`]) und Rechnen bleiben beim Aufrufer.
//!
//! Geschrieben wird eine Frage aus einem [`Frageentwurf`]
//! ([`crate::quelltext::Quelltext::setze_frage`]); denselben Entwurf gibt der Quelltext
//! aus dem Text zurück ([`crate::quelltext::Quelltext::frage_entwurf`]), auch für eine
//! Frage, die nicht stellbar ist.

use crate::mehrsprachig::Beschreibung;
use std::error::Error;
use std::fmt;

use crate::ausdruck::{FormelFehler, gefaltet, lies_zahl};
use crate::bestes::{Auslegungsfall, BestesFehler, BestesFrage, Suchbereich, Variiert, Ziel};
use crate::bild::{Hinweis, Hinweisursache};
use crate::feld::Feldrolle;
use crate::id::{AuswahlId, GroesseId, Kennung, ZusatzId};
use crate::kasten::{Kastengroesse, Kastenstelle};
use crate::lesen::{
    Abbruch, An, Blockart, Fallzeile, LeseUrsache, Roh, Sammler, Zeile, einheiten_fehlen,
    erstes_wort, ist_stuetzpunkt, roh,
};
use crate::modell::{Groesse, Inhalt, Modell, pruefe_groessenname};
use crate::rechnen::Belegung;
use crate::struktur::{Frage, GepruefteFrage};
use crate::textstelle::{Fundort, Spanne, Stelle};
use crate::varianten::{AchsenFehler, Achsenart, Achswert, DiskreteAchse};
use crate::wertangabe::{self, Wertfehler};
use crate::zeilenname::{self, geschrieben, ohne_anfuehrungszeichen, teile_einmal};
use crate::zusatz::{Blockkennung, ZusatzFehler, Zusatzblock};
use crate::{Zielrichtung, formatieren::EINRUECKUNG};

/// Das Schlüsselwort, mit dem der Abschnitt beginnt.
pub const FRAGE: &str = "question";

/// Name des Auslegungsfalls ohne Abweichung, der immer als erster gilt.
pub const ARBEITSPUNKT: &str = "Arbeitspunkt";

/// Länge, ab der [`Frageentwurf::text`] eine Liste auf eine weitere Zeile umbricht.
const ZEILENLAENGE: usize = 96;

/// Das erste Wort einer Zeile im Abschnitt `question`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Fragewort {
    /// `known`: Paare `Größe = Wert` und `Tabelle = Zeile` (die gewählte Zeile einer
    /// Variantentabelle).
    Bekannt,
    /// `range`: bekannte Größen, die statt eines Werts eine Spanne durchlaufen
    /// (`range Q = 1000..5000`, ohne Spanne der Bereich der Größe im Modell).
    Bereich,
    /// `uncertain`: bekannte Größen, die um ihren Wert streuen, mit ihrer Spanne
    /// (`uncertain E = 200..220[GPa]`); die Antwort zeigt das Unschärfe-Band.
    Streuung,
    /// `span`: die Spanne einer geteilten Laufgröße (`span Time = 0..t_end`); ohne sie ist
    /// das Modell stationär (K9 A3).
    Spanne,
    /// `fixed`: bekannte Größen, die in dieser Frage fest bleiben (ohne Schieber, nicht im
    /// Einfluss); jede steht zugleich unter `known`.
    Konstant,
    /// `find`: Größen.
    Gesucht,
    /// `checks`: Ungleichungen des Modells oder dieser Frage.
    Nachweise,
    /// `start`: ein Punkt des Modells.
    Start,
    /// `block`: ein Zusatzblock in einer Zeile.
    Block,
    /// `cases`: ein Zusatz-Fallblock mit seinen Zeilen.
    Faelle,
    /// `steps`: eine Zusatz-Stufentabelle mit ihren Zeilen.
    Stufen,
    /// `curve`: eine Zusatz-Kennlinie mit ihren Stützpunkten.
    Kennlinie,
    /// `goal`: die Größe, die möglichst klein oder groß werden soll.
    Ziel,
    /// `optimize`: Größen, die die Suche verändern darf, wahlweise mit Suchbereich.
    Optimiere,
    /// `designcase`: ein weiterer Auslegungsfall mit abweichenden Werten.
    Auslegungsfall,
}

impl Fragewort {
    /// Alle Wörter in der Reihenfolge, in der Vorschläge und Entwürfe sie schreiben.
    pub const ALLE: [Self; 15] = [
        Self::Bekannt,
        Self::Konstant,
        Self::Streuung,
        Self::Bereich,
        Self::Spanne,
        Self::Gesucht,
        Self::Nachweise,
        Self::Start,
        Self::Block,
        Self::Faelle,
        Self::Stufen,
        Self::Kennlinie,
        Self::Ziel,
        Self::Optimiere,
        Self::Auslegungsfall,
    ];

    /// Das Wort im Text.
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::Bekannt => "known",
            Self::Bereich => "range",
            Self::Spanne => "span",
            Self::Streuung => "uncertain",
            Self::Konstant => "fixed",
            Self::Gesucht => "find",
            Self::Nachweise => "checks",
            Self::Start => "start",
            Self::Block => "block",
            Self::Faelle => "cases",
            Self::Stufen => "steps",
            Self::Kennlinie => "curve",
            Self::Ziel => "goal",
            Self::Optimiere => "optimize",
            Self::Auslegungsfall => "designcase",
        }
    }

    /// Das Wort zu einem ersten Wort der Zeile.
    #[must_use]
    pub fn von(wort: &str) -> Option<Self> {
        let normal = wort;
        Self::ALLE.into_iter().find(|w| w.wort() == normal)
    }

    /// Die Art der Zeilen darunter, für `cases` und `steps`.
    fn blockart(self) -> Option<Blockart> {
        match self {
            Self::Faelle => Some(Blockart::Faelle),
            Self::Stufen => Some(Blockart::Stufen),
            _ => None,
        }
    }

    /// Ob eine Zeile mit diesem ersten Wort unter den Kopf gehört (`cases`, `steps`,
    /// `curve`); für jedes andere Wort nie.
    pub(crate) fn nimmt(self, wort: &str) -> bool {
        match self {
            Self::Kennlinie => ist_stuetzpunkt(wort),
            _ => self
                .blockart()
                .is_some_and(|art| Fallzeile::von(wort).is_some_and(|z| z.passt_zu(art))),
        }
    }
}

impl fmt::Display for Fragewort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.wort())
    }
}

/// Lesefehler am Abschnitt `question`: Schreibfehler, die nur die Frage wegfallen lassen.
#[derive(Debug, Clone, PartialEq)]
pub enum FragenFehler {
    /// Eine Frage steht in einem Baustein; Fragen gibt es nur auf der obersten Ebene.
    ImBaustein {
        /// Der Baustein.
        baustein: String,
    },
    /// Dem Abschnitt fehlt sein `end`.
    EndeFehlt,
    /// `question :` am Zeilenanfang: gemeint ist ein Name, `question` ist dort aber das
    /// Schlüsselwort des Abschnitts.
    AlsName,
    /// Zwei Fragen der Datei tragen denselben Namen.
    Doppelt {
        /// Der Name.
        name: String,
    },
    /// Eine Zeile im Abschnitt beginnt mit keinem [`Fragewort`].
    UnbekanntesWort {
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Ein Eintrag ist kein Paar `name = wert`.
    PaarUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Der Wert einer Größe ist keine Zahl.
    KeineZahl {
        /// Die Größe, wie sie dasteht.
        groesse: String,
        /// Der gelesene Text.
        text: String,
    },
    /// Nach `start` steht nicht genau ein Name.
    StartUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine zweite Zeile `start`.
    ZweiterStart,
    /// Die Zeile `goal` ist nicht `Größe min` oder `Größe max`.
    ZielUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine zweite Zeile `goal`.
    ZweitesZiel,
    /// Ein Eintrag nach `optimize` ist nicht `Größe` oder `Größe von..bis` mit zwei
    /// Zahlen, die untere kleiner als die obere.
    SuchbereichUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Eintrag nach `uncertain` ist nicht `Größe = von..bis` mit zwei Zahlen, die
    /// untere höchstens so groß wie die obere.
    StreuungUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Eintrag nach `range` ist nicht `Größe` oder `Größe = von..bis` mit zwei
    /// Zahlen, die untere höchstens so groß wie die obere.
    BereichUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Zusatzblock ist für sich fehlerhaft.
    Zusatz(Box<ZusatzFehler>),
    /// Ein Eintrag nach `span` ist nicht `Laufgröße = von..bis`.
    SpanneUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Grenze nach `span` ist unlesbar.
    Spanne(Box<crate::Spannenfehler>),
}

impl fmt::Display for FragenFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ImBaustein { baustein } => schreibe!(
                f,
                "`question` steht im Baustein \"{baustein}\"; Fragen gibt es nur auf der obersten Ebene",
                "`question` is in the component \"{baustein}\"; questions only exist on the top level"
            ),
            Self::EndeFehlt => schreibe!(
                f,
                "dem Abschnitt `question` fehlt `end`",
                "the section `question` lacks `end`"
            ),
            Self::AlsName => schreibe!(
                f,
                "`question` ist ein Schlüsselwort und beginnt eine gespeicherte Frage; als Name \
                 steht es direkt vor dem Doppelpunkt (`question:`)",
                "`question` is a keyword and starts a saved question; as a name \
                 it stands directly before the colon (`question:`)"
            ),
            Self::Doppelt { name } => schreibe!(
                f,
                "zwei Fragen heißen \"{name}\"; eine umbenennen",
                "two questions are named \"{name}\"; rename one"
            ),
            Self::UnbekanntesWort { wort } => {
                schreibe!(
                    f,
                    "\"{wort}\" beginnt keine Zeile einer Frage (",
                    "\"{wort}\" does not start a line of a question ("
                )?;
                for (i, w) in Fragewort::ALLE.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{w}")?;
                }
                write!(f, ")")
            }
            Self::PaarUnlesbar { text } => {
                schreibe!(
                    f,
                    "\"{text}\" ist kein Paar `name = wert`",
                    "\"{text}\" is not a pair `name = value`"
                )
            }
            Self::KeineZahl { groesse, text } => {
                schreibe!(
                    f,
                    "\"{text}\" ist keine Zahl für \"{groesse}\"",
                    "\"{text}\" is not a number for \"{groesse}\""
                )
            }
            Self::StartUnlesbar { text } => schreibe!(
                f,
                "\"{text}\": nach `start` steht genau ein Punkt des Modells",
                "\"{text}\": after `start` comes exactly one point of the model"
            ),
            Self::ZweiterStart => schreibe!(
                f,
                "die Frage hat schon eine Zeile `start`; eine der beiden löschen",
                "the question already has a `start` line; delete one of the two"
            ),
            Self::ZielUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist kein Ziel; erwartet ist `Größe min` oder `Größe max`",
                "\"{text}\" is not a goal; expected is `quantity min` or `quantity max`"
            ),
            Self::ZweitesZiel => schreibe!(
                f,
                "die Frage hat schon ein Ziel; eine der beiden Zeilen `goal` löschen",
                "the question already has a goal; delete one of the two `goal` lines"
            ),
            Self::SuchbereichUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist keine optimierte Größe; erwartet ist `Größe` oder `Größe von..bis` \
                 mit von kleiner als bis",
                "\"{text}\" is not an optimized quantity; expected is `quantity` or `quantity from..to` \
                 with from less than to"
            ),
            Self::SpanneUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist keine Spanne; gemeint ist `span Time = 0..t_end`",
                "\"{text}\" is no span; meant is `span Time = 0..t_end`"
            ),
            Self::Spanne(fehler) => write!(f, "{fehler}"),
            Self::BereichUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist kein Bereich; erwartet ist `Größe` oder `Größe = von..bis` mit \
                 von höchstens bis",
                "\"{text}\" is not a range; expected is `quantity` or `quantity = from..to` with \
                 from at most to"
            ),
            Self::StreuungUnlesbar { text } => schreibe!(
                f,
                "\"{text}\" ist keine Streuung; erwartet ist `Größe = von..bis` mit von \
                 höchstens bis, z. B. E = 200..220[GPa]",
                "\"{text}\" is not an uncertainty; expected is `quantity = from..to` with \
                 from at most to, e.g. E = 200..220[GPa]"
            ),
            Self::Zusatz(fehler) => write!(f, "{fehler}"),
        }
    }
}

impl Error for FragenFehler {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Zusatz(fehler) => Some(fehler.as_ref()),
            _ => None,
        }
    }
}

impl From<FragenFehler> for LeseUrsache {
    fn from(fehler: FragenFehler) -> Self {
        Self::Frage(fehler)
    }
}

/// Warum eine gespeicherte Frage nicht stellbar ist: etwas an ihrem Inhalt, das nicht zum
/// Modell oder nicht zu ihr selbst passt. Ein [`Hinweis`], kein Lesefehler.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fragehindernis {
    /// Die Frage nennt eine Größe, die es im Modell nicht gibt.
    UnbekannteGroesse {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Wo eine Größe stehen soll, steht eine Variantentabelle (ihre Zeile gehört unter
    /// `known`).
    AuswahlStattGroesse {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// `checks` nennt einen Block, den es weder im Modell noch in der Frage gibt.
    UnbekannterNachweis {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// `checks` nennt einen Block, der keine Ungleichung ist.
    KeinNachweis {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// `start` nennt einen Punkt, den es nicht gibt.
    UnbekannterPunkt {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Eine Wahl nennt eine Variantentabelle, die es nicht gibt.
    UnbekannteAuswahl {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// `known Name = Zeile` nennt einen Namen, der weder Größe noch Variantentabelle ist.
    UnbekannterName {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// `known Tabelle = Zeile` wählt eine Tabelle, deren Zeile eine andere festlegt.
    BestimmteTabelle {
        /// Die festgelegte Tabelle, wie sie dasteht.
        name: String,
        /// Die Tabelle, deren Spalte sie ist.
        durch: String,
    },
    /// `known Tabelle = Zeile` nennt eine Zeile, die die Tabelle nicht hat.
    UnbekannteZeile {
        /// Die Auswahl.
        auswahl: String,
        /// Die Zeile, wie sie dasteht.
        zeile: String,
    },
    /// Dieselbe Größe, Auswahl oder optimierte Größe steht ein zweites Mal.
    Doppelt {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Eine Größe ist zugleich bekannt und gesucht.
    BekanntUndGesucht {
        /// Der Name, wie er unter `find` steht.
        name: String,
    },
    /// Das Ziel ist nicht gesucht.
    ZielNichtGesucht {
        /// Der Name des Ziels.
        name: String,
    },
    /// Eine optimierte Größe ist zugleich gesucht.
    OptimiertUndGesucht {
        /// Der Name, wie er unter `optimize` steht.
        name: String,
    },
    /// `optimize` oder `designcase` ohne `goal`: Beide gehören zur Suche nach dem Besten.
    OhneZiel {
        /// Das Wort der Zeile.
        wort: Fragewort,
    },
    /// Ein Auslegungsfall heißt wie der Arbeitspunkt, der immer als erster gilt.
    AuslegungsfallArbeitspunkt {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Ein Zusatzblock trägt einen Namen des Modells.
    NameImModell {
        /// Der Name.
        name: String,
    },
    /// `range` ohne Spanne für eine Größe, die im Modell keinen Bereich mit beiden Grenzen
    /// hat (keinen oder einen offenen wie `0..`).
    OhneBereich {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Ein Wert oder eine Spanne einer Größe liegt außerhalb dessen, was die gewählte Zeile
    /// einer Tabelle ihr lässt (`12..40`, `from (1, 2)`).
    ZelleAusserhalb {
        /// Der Name, wie er dasteht.
        name: String,
        /// Die Tabelle.
        tabelle: String,
        /// Die gewählte Zeile.
        zeile: String,
        /// Was die Zelle lässt, wie sie dasteht (`12..40`).
        zelle: String,
    },
    /// Die Spanne unter `range` reicht über den Bereich der Größe im Modell hinaus.
    BereichAusserhalb {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Eine Größe steht zugleich unter `known` und unter `range`.
    BekanntUndBereich {
        /// Der Name, wie er unter `range` steht.
        name: String,
    },
    /// Ein Verlauf oder eine Laufgröße steht unter `known`: Bekannt sind nur Zahlen; ein
    /// Verlauf folgt aus seinen Blöcken und Bedingungen.
    VerlaufBekannt {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Eine Laufgröße steht unter `find`: Gesucht werden Verläufe über ihr oder Zahlen
    /// wie `argmax(w)`.
    LaufgroesseGesucht {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// `range` steht zusammen mit `goal`, `optimize` oder `designcase`: Die Frage über
    /// einen Bereich und die Suche nach dem Besten gehen noch nicht in einer Frage.
    BereichMitBestem {
        /// Das Wort der Suche nach dem Besten, das in der Frage steht.
        wort: Fragewort,
    },
    /// Eine Größe unter `fixed` steht nicht unter `known`: Fest ist nur ein Wert.
    KonstantOhneWert {
        /// Der Name, wie er unter `fixed` steht.
        name: String,
    },
    /// Eine Größe steht unter `uncertain` und unter `range`, `find` oder `fixed`: Eine
    /// streuende Größe ist bekannt mit Wert und ändert sich nur im Band.
    StreuungWiderspruch {
        /// Der Name, wie er unter `uncertain` steht.
        name: String,
        /// Das Wort der anderen Zeile.
        wort: Fragewort,
    },
    /// Eine Achse unter `range` oder `optimize` lässt sich nicht bilden.
    Achse {
        /// Warum.
        fehler: AchsenFehler,
    },
    /// Eine Tabelle oder diskrete Größe steht unter zwei der Wörter `known`, `range`,
    /// `optimize`.
    AchseZweimal {
        /// Name der Achse.
        name: String,
        /// Das andere Wort.
        wort: Fragewort,
    },
    /// Hinter einer Teilmenge steht der Name einer Variantentabelle oder Größe: Glieder
    /// nach einer Teilmenge lesen sich als weitere Zeilen, eine neue Achse braucht eine
    /// eigene Zeile desselben Worts.
    NeueAchseNachTeilmenge {
        /// Die Tabelle mit der Teilmenge.
        auswahl: String,
        /// Der Name, der als Zeile gelesen wurde.
        name: String,
        /// `true`, wenn der Name eine Variantentabelle ist, sonst eine Größe.
        tabelle: bool,
        /// `range` oder `optimize`.
        wort: Fragewort,
    },
    /// Die Größe ist Spalte einer Variantentabelle: Ihren Wert setzt die gewählte Zeile, die
    /// Frage wählt die Zeile statt den Wert (`known` mit Zahlspalte, `range`, `optimize`,
    /// `uncertain`). Nur die Größe einer Spalte mit Formeln darf unter `known` stehen.
    Spaltengroesse {
        /// Der Name, wie er dasteht.
        name: String,
        /// Die Tabelle, deren Spalte sie ist.
        tabelle: String,
        /// Das Wort der Zeile.
        wort: Fragewort,
        /// Ob die Spalte Formeln hat (sonst nur Zahlen).
        formel: bool,
        /// Bei `known`: die Zeilen der Tabelle, deren Zelle diesen Wert hat.
        zeilen: Vec<String>,
    },
    /// Eine stetige Größe unter `range` zusammen mit diskreten Achsen: noch nicht
    /// unterstützt.
    BereichGemischt {
        /// Name der stetigen Größe.
        name: String,
    },
}

impl fmt::Display for Fragehindernis {
    #[expect(
        clippy::too_many_lines,
        reason = "eine Meldung je Fall, in zwei Sprachen"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannteGroesse { name } => schreibe!(
                f,
                "die Größe \"{name}\" gibt es nicht",
                "the quantity \"{name}\" does not exist"
            ),
            Self::VerlaufBekannt { name } => schreibe!(
                f,
                "\"{name}\" ist ein Verlauf und kann nicht bekannt sein; er folgt aus seinen Blöcken und Randbedingungen",
                "\"{name}\" is a curve and cannot be known; it follows from its blocks and boundary conditions"
            ),
            Self::LaufgroesseGesucht { name } => schreibe!(
                f,
                "\"{name}\" ist eine Laufgröße; gesucht werden Verläufe über ihr oder Zahlen wie argmax(w)",
                "\"{name}\" is a domain; find curves over it or numbers like argmax(w)"
            ),
            Self::AuswahlStattGroesse { name } => schreibe!(
                f,
                "\"{name}\" ist eine Variantentabelle; ihre Zeile steht unter `known` ({name} = Zeile)",
                "\"{name}\" is a variant table; its row goes under `known` ({name} = row)"
            ),
            Self::UnbekannterNachweis { name } => {
                schreibe!(
                    f,
                    "den Block \"{name}\" gibt es nicht",
                    "the block \"{name}\" does not exist"
                )
            }
            Self::KeinNachweis { name } => schreibe!(
                f,
                "der Block \"{name}\" ist keine Ungleichung und kein Nachweis",
                "the block \"{name}\" is neither an inequality nor a check"
            ),
            Self::UnbekannterPunkt { name } => schreibe!(
                f,
                "den Punkt \"{name}\" gibt es nicht",
                "the point \"{name}\" does not exist"
            ),
            Self::UnbekannteAuswahl { name } => {
                schreibe!(
                    f,
                    "die Variantentabelle \"{name}\" gibt es nicht",
                    "the variant table \"{name}\" does not exist"
                )
            }
            Self::BestimmteTabelle { name, durch } => {
                schreibe!(
                    f,
                    "die Zeile von \"{name}\" legt \"{durch}\" fest; dort eine Zeile wählen (known {durch} = Zeile)",
                    "the row of \"{name}\" is set by \"{durch}\"; choose a row there (known {durch} = row)"
                )
            }
            Self::UnbekannterName { name } => {
                schreibe!(
                    f,
                    "\"{name}\" ist weder eine Größe noch eine Variantentabelle",
                    "\"{name}\" is neither a quantity nor a variant table"
                )
            }
            Self::UnbekannteZeile { auswahl, zeile } => {
                schreibe!(
                    f,
                    "\"{auswahl}\" hat keine Zeile \"{zeile}\"",
                    "\"{auswahl}\" has no row \"{zeile}\""
                )
            }
            Self::Doppelt { name } => schreibe!(
                f,
                "\"{name}\" steht ein zweites Mal; die zweite Nennung streichen",
                "\"{name}\" appears a second time; remove the second mention"
            ),
            Self::BekanntUndGesucht { name } => {
                schreibe!(
                    f,
                    "\"{name}\" ist zugleich bekannt und gesucht; unter `known` oder unter `find` streichen",
                    "\"{name}\" is both known and sought; remove it from `known` or from `find`"
                )
            }
            Self::ZielNichtGesucht { name } => {
                schreibe!(
                    f,
                    "das Ziel \"{name}\" ist nicht gesucht; ergänzen: find {name}",
                    "the goal \"{name}\" is not sought; add: find {name}"
                )
            }
            Self::OptimiertUndGesucht { name } => {
                schreibe!(
                    f,
                    "\"{name}\" wird optimiert und ist zugleich gesucht; unter `optimize` oder unter `find` streichen",
                    "\"{name}\" is optimized and sought at the same time; remove it from `optimize` or from `find`"
                )
            }
            Self::OhneZiel { wort } => {
                schreibe!(
                    f,
                    "`{wort}` ohne `goal`; ein Ziel ergänzen, z. B. goal m min",
                    "`{wort}` without `goal`; add a goal, e.g. goal m min"
                )
            }
            Self::AuslegungsfallArbeitspunkt { name } => schreibe!(
                f,
                "\"{name}\" heißt der Arbeitspunkt selbst; der Auslegungsfall braucht einen anderen Namen",
                "\"{name}\" is the name of the working point itself; the design case needs another name"
            ),
            Self::NameImModell { name } => schreibe!(
                f,
                "\"{name}\" ist schon ein Name des Modells; die Frage braucht einen anderen",
                "\"{name}\" is already a name in the model; the question needs another one"
            ),
            Self::OhneBereich { name } => schreibe!(
                f,
                "\"{name}\" hat im Modell keinen Bereich mit beiden Grenzen; die Zeile braucht \
                 `{name} = von..bis`",
                "\"{name}\" has no range with both limits in the model; the line needs \
                 `{name} = from..to`"
            ),
            Self::ZelleAusserhalb {
                name,
                tabelle,
                zeile,
                zelle,
            } => schreibe!(
                f,
                "\"{name}\" liegt außerhalb dessen, was die Zeile \"{zeile}\" von \"{tabelle}\" \
                 der Größe lässt: {zelle}",
                "\"{name}\" is outside of what the row \"{zeile}\" of \"{tabelle}\" leaves to \
                 the quantity: {zelle}"
            ),
            Self::BereichAusserhalb { name } => schreibe!(
                f,
                "die Spanne von \"{name}\" liegt nicht im Bereich der Größe im Modell",
                "the span of \"{name}\" is not within the range of the quantity in the model"
            ),
            Self::Spaltengroesse {
                name,
                tabelle,
                wort,
                formel,
                ..
            } => {
                if *formel {
                    schreibe!(
                        f,
                        "\"{name}\" ist eine Spalte mit Formeln der Variantentabelle \
                         \"{tabelle}\": unter `{wort}` darf sie nicht stehen, nur unter `known`; \
                         sonst wählt die Frage die Zeile ({tabelle} = Zeile)",
                        "\"{name}\" is a column with formulas of the variant table \
                         \"{tabelle}\": it cannot stand under `{wort}`, only under `known`; \
                         otherwise the question picks the row ({tabelle} = row)"
                    )
                } else {
                    schreibe!(
                        f,
                        "\"{name}\" ist eine Spalte der Variantentabelle \"{tabelle}\": ihren \
                         Wert setzt die gewählte Zeile, unter `{wort}` darf sie nicht stehen; \
                         die Frage wählt die Zeile ({tabelle} = Zeile)",
                        "\"{name}\" is a column of the variant table \"{tabelle}\": the chosen \
                         row sets its value, it cannot stand under `{wort}`; the question \
                         picks the row ({tabelle} = row)"
                    )
                }
            }
            Self::BekanntUndBereich { name } => schreibe!(
                f,
                "\"{name}\" steht unter `known` und unter `range`; eine Größe hat einen Wert \
                 oder einen Bereich",
                "\"{name}\" is under `known` and under `range`; a quantity has a value \
                 or a range"
            ),
            Self::BereichMitBestem { wort } => schreibe!(
                f,
                "`range` und `{wort}` gehen noch nicht in einer Frage; die Frage über einen \
                 Bereich und die Suche nach dem Besten sind zwei Fragen",
                "`range` and `{wort}` do not work in one question yet; the question over a \
                 range and the search for the best are two questions"
            ),
            Self::KonstantOhneWert { name } => schreibe!(
                f,
                "\"{name}\" steht unter `fixed`, aber nicht unter `known`; fest ist nur ein \
                 Wert, z. B. known {name} = …",
                "\"{name}\" is under `fixed` but not under `known`; only a value can be \
                 fixed, e.g. known {name} = …"
            ),
            Self::Achse { fehler } => fehler.fmt(f),
            Self::AchseZweimal { name, wort } => schreibe!(
                f,
                "\"{name}\" steht auch unter `{wort}`; eine Achse steht unter höchstens einem \
                 der Wörter `known`, `range`, `optimize`",
                "\"{name}\" is also under `{wort}`; an axis is under at most one of the \
                 words `known`, `range`, `optimize`"
            ),
            Self::NeueAchseNachTeilmenge {
                auswahl,
                name,
                tabelle,
                wort,
            } => {
                let (art_de, art_en) = if *tabelle {
                    ("eine Variantentabelle", "a variant table")
                } else {
                    ("eine Größe", "a quantity")
                };
                schreibe!(
                    f,
                    "\"{name}\" ist {art_de}, keine Zeile von \"{auswahl}\"; nach einer \
                     Teilmenge beginnt eine neue Achse in einer neuen Zeile `{wort}`",
                    "\"{name}\" is {art_en}, not a row of \"{auswahl}\"; after a subset a \
                     new axis starts on a new line `{wort}`"
                )
            }
            Self::BereichGemischt { name } => schreibe!(
                f,
                "die stetige Größe \"{name}\" unter `range` zusammen mit Tabellen oder \
                 diskreten Größen ist noch nicht unterstützt; frage sie getrennt",
                "the continuous quantity \"{name}\" under `range` together with tables or \
                 discrete quantities is not supported yet; ask them separately"
            ),
            Self::StreuungWiderspruch { name, wort } => schreibe!(
                f,
                "\"{name}\" steht unter `uncertain` und unter `{wort}`; eine streuende Größe \
                 hat einen Wert und streut nur im Band",
                "\"{name}\" is under `uncertain` and under `{wort}`; an uncertain quantity \
                 has a value and only varies in the band"
            ),
        }
    }
}

/// Was ein Eintrag einer gespeicherten Frage sagt, mit aufgelösten Kennungen.
#[derive(Debug, Clone, PartialEq)]
pub enum Frageinhalt {
    /// Eine bekannte Größe mit ihrem Wert.
    Bekannt {
        /// Die Größe.
        groesse: GroesseId,
        /// Der Wert als Zahl; wie er geschrieben ist, steht an [`Frageeintrag::wert`].
        wert: f64,
    },
    /// Die Spanne einer geteilten Laufgröße (`span`).
    Spanne(crate::Zeitspanne),
    /// Eine bekannte Größe, die statt eines Werts eine Spanne durchläuft.
    Bereich(Kastengroesse),
    /// Eine bekannte Größe, die um ihren Wert in dieser Spanne streut.
    Streuung(Kastengroesse),
    /// Eine bekannte Größe, die in dieser Frage fest bleibt.
    Konstant(GroesseId),
    /// Eine Tabelle, deren Zellen in dieser Frage nicht streuen (`fixed Werkstoff`).
    KonstanteTabelle(AuswahlId),
    /// Eine gesuchte Größe.
    Gesucht(GroesseId),
    /// Eine Ungleichung, die als Nachweis ausgewertet wird.
    Nachweis(Blockkennung),
    /// Der Startpunkt, nach seinem Platz in [`Modell::punkte`].
    Start(usize),
    /// Die gewählte Zeile einer Auswahl.
    Wahl {
        /// Die Auswahl.
        auswahl: AuswahlId,
        /// Die Zeile, nach Nummer in der Auswahl.
        zeile: usize,
    },
    /// Ein Zusatzblock der Frage.
    Zusatzblock(ZusatzId),
    /// Das Ziel der Suche nach dem Besten.
    Ziel(Ziel),
    /// Eine optimierte Größe mit ihrem Suchbereich.
    Optimiert(Variiert),
    /// Eine diskrete Achse unter `range`: Jede Kombination wird gerechnet.
    Bereichsachse(DiskreteAchse),
    /// Eine diskrete Achse unter `optimize`: Die Suche zählt ihre Werte auf.
    Suchachse(DiskreteAchse),
    /// Ein abweichender Wert eines Auslegungsfalls.
    Auslegungsfallwert {
        /// Der Auslegungsfall, nach seinem Platz in [`Fragestellung::auslegungsfaelle`].
        auslegungsfall: usize,
        /// Die Größe.
        groesse: GroesseId,
        /// Der Wert.
        wert: f64,
    },
}

/// Ein Eintrag einer gespeicherten Frage mit seinen Stellen im Text.
#[derive(Debug, Clone, PartialEq)]
pub struct Frageeintrag {
    /// Was er sagt.
    pub inhalt: Frageinhalt,
    /// Der ganze Eintrag: das Paar, der Name in einer Liste oder der Kopf eines
    /// Zusatzblocks.
    pub stelle: Stelle,
    /// Der Name darin (Größe, Block, Punkt, Auswahl), wie er dasteht.
    pub name: Stelle,
    /// Der Wert eines Paars (die Zahl oder die Zeile), der Suchbereich einer optimierten
    /// Größe oder die Richtung des Ziels.
    pub wert: Option<Stelle>,
}

/// Alles, um eine gespeicherte Frage zu stellen: was der Dienst sonst aus der Adresse baut.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragestellung {
    frage: Frage,
    belegung: Belegung,
    ziel: Option<Ziel>,
    variiert: Vec<Variiert>,
    auslegungsfaelle: Vec<Auslegungsfall>,
    bereiche: Vec<Kastengroesse>,
    konstanten: Vec<GroesseId>,
    spanne: Option<crate::Zeitspanne>,
    bereichsachsen: Vec<DiskreteAchse>,
    suchachsen: Vec<DiskreteAchse>,
}

impl Fragestellung {
    /// Die diskreten Achsen unter `range` (Tabellen, Größen mit Wertemenge), in der
    /// Reihenfolge des Texts. Nicht leer heißt: Die Antwort ist eine
    /// [`crate::Variantenliste`] über alle Kombinationen ([`Fragestellung::varianten`]).
    /// Am Arbeitspunkt ([`Fragestellung::belegung`]) steht jede auf ihrem ersten Wert
    /// (oder dem des Startpunkts, wenn er zu ihr gehört).
    #[must_use]
    pub fn bereichsachsen(&self) -> &[DiskreteAchse] {
        &self.bereichsachsen
    }

    /// Die diskreten Achsen unter `optimize`, in der Reihenfolge des Texts. Nicht leer
    /// heißt: Die Suche zählt ihre Kombinationen auf ([`Fragestellung::varianten`]); ohne
    /// Ziel gilt die erste passende Kombination.
    #[must_use]
    pub fn suchachsen(&self) -> &[DiskreteAchse] {
        &self.suchachsen
    }

    /// Die Rechnung über die diskreten Achsen der Frage, an der geprüften Frage
    /// ([`Fragestellung::frage`]) und der Belegung: über `range` je Kombination die
    /// gelöste Frage, über `optimize` je Kombination das Beste. `None` ohne diskrete
    /// Achse.
    ///
    /// # Errors
    /// [`crate::VariantenFehler`] wie [`crate::Variantensuche::neu`].
    #[must_use]
    pub fn varianten<'m>(
        &self,
        geprueft: &GepruefteFrage<'m>,
    ) -> Option<Result<crate::Variantensuche<'m>, crate::VariantenFehler>> {
        let (achsen, auftrag) = if !self.bereichsachsen.is_empty() {
            (
                self.bereichsachsen.clone(),
                crate::Variantenauftrag::Bereich,
            )
        } else if !self.suchachsen.is_empty() {
            (
                self.suchachsen.clone(),
                crate::Variantenauftrag::Suche {
                    ziel: self.ziel,
                    frei: self.variiert.clone(),
                    auslegungsfaelle: self.auslegungsfaelle.clone(),
                },
            )
        } else {
            return None;
        };
        Some(crate::Variantensuche::neu(
            geprueft,
            &self.belegung,
            achsen,
            auftrag,
        ))
    }

    /// Die Spanne der geteilten Laufgröße (`span`); `None`: Die Frage ist stationär, oder
    /// das Modell hat keine geteilte Laufgröße ohne Spanne.
    #[must_use]
    pub fn spanne(&self) -> Option<&crate::Zeitspanne> {
        self.spanne.as_ref()
    }

    /// Das Modell, an das diese Frage geht: mit `span` das zeitliche des gelesenen Modells,
    /// sonst das stationäre (ohne geteilte Laufgröße beide das Modell selbst). Kennungen
    /// der Frage gelten dort.
    #[must_use]
    pub fn modell<'m>(&self, gelesen: &'m Modell) -> &'m Modell {
        if self.spanne.is_some() {
            gelesen.zeitlich()
        } else {
            gelesen.stationaer()
        }
    }

    /// Die bekannten Größen, die in dieser Frage fest bleiben (`fixed`), in der
    /// Reihenfolge des Texts: Die Oberfläche zeigt ihnen keinen Schieber und lässt sie im
    /// Einfluss aus. Gerechnet wird mit ihnen wie mit jeder bekannten Größe.
    #[must_use]
    pub fn konstanten(&self) -> &[GroesseId] {
        &self.konstanten
    }

    /// Die bekannten Größen, die statt eines Werts eine Spanne durchlaufen (`range`), in
    /// der Reihenfolge des Texts: der Kasten für [`crate::bereichsfrage`]. Leer für eine
    /// gewöhnliche Frage. In [`Fragestellung::frage`] sind sie bekannt, die
    /// [`Fragestellung::belegung`] gibt ihnen den Wert des Startpunkts, wenn er in der
    /// Spanne liegt, sonst deren Mitte.
    #[must_use]
    pub fn bereiche(&self) -> &[Kastengroesse] {
        &self.bereiche
    }

    /// Die gewöhnliche Frage an einer Stelle des Kastens: Die Größen der Stelle sind
    /// bekannt mit ihren Werten dort und durchlaufen keine Spanne mehr; eine Größe unter
    /// `range`, die die Stelle nicht nennt, behält den Wert der Belegung. Damit springt
    /// die Oberfläche an die schlechteste Stelle und benutzt dort alle Werkzeuge.
    #[must_use]
    pub fn an_stelle(&self, stelle: &Kastenstelle) -> Self {
        Self {
            belegung: stelle.in_belegung(&self.belegung),
            bereiche: Vec::new(),
            ..self.clone()
        }
    }

    /// Die Frage des Kerns für [`crate::Struktur::pruefe`]: bekannt und gesucht, mit
    /// Zusatzblöcken, Nachweisen und dem Startpunkt als Bezug. Eine
    /// optimierte Größe ohne Wert ist bekannt, die [`Fragestellung::belegung`] belegt sie
    /// nicht.
    #[must_use]
    pub fn frage(&self) -> &Frage {
        &self.frage
    }

    /// Die Belegung des Orts: die Werte und Wahlen des Startpunkts, darüber die bekannten
    /// Werte, darüber die Wahlen der Frage.
    #[must_use]
    pub fn belegung(&self) -> &Belegung {
        &self.belegung
    }

    /// Das Ziel, wenn die Frage das Beste sucht.
    #[must_use]
    pub fn ziel(&self) -> Option<Ziel> {
        self.ziel
    }

    /// Die optimierten Größen mit ihrem Suchbereich, in der Reihenfolge des Texts.
    #[must_use]
    pub fn variiert(&self) -> &[Variiert] {
        &self.variiert
    }

    /// Die weiteren Auslegungsfälle, ohne den Arbeitspunkt.
    #[must_use]
    pub fn auslegungsfaelle(&self) -> &[Auslegungsfall] {
        &self.auslegungsfaelle
    }

    /// Die Frage nach dem Besten zur geprüften Frage (aus [`Fragestellung::frage`]):
    /// Ziel, optimierte Größen und die Belegung als Arbeitspunkt; mit weiteren Auslegungsfällen
    /// steht der Auslegungsfall [`ARBEITSPUNKT`] ohne Abweichung voran. `None` ohne Ziel
    /// und mit diskreten Achsen unter `optimize` (dann [`Fragestellung::varianten`]).
    ///
    /// # Errors
    /// [`BestesFehler`] wie [`BestesFrage::neu`] und [`BestesFrage::mit_auslegungsfaellen`].
    #[must_use]
    pub fn bestes<'f, 'm>(
        &self,
        geprueft: &'f GepruefteFrage<'m>,
    ) -> Option<Result<BestesFrage<'f, 'm>, BestesFehler>> {
        if !self.suchachsen.is_empty() {
            return None;
        }
        let ziel = self.ziel?;
        let bau = || {
            let frage = BestesFrage::neu(geprueft, ziel, &self.variiert, self.belegung.clone())?;
            if self.auslegungsfaelle.is_empty() {
                return Ok(frage);
            }
            let mut auslegungsfaelle = Vec::with_capacity(self.auslegungsfaelle.len() + 1);
            auslegungsfaelle.push(Auslegungsfall::neu(ARBEITSPUNKT, Vec::new()));
            auslegungsfaelle.extend(self.auslegungsfaelle.iter().cloned());
            frage.mit_auslegungsfaellen(auslegungsfaelle)
        };
        Some(bau())
    }
}

/// Eine Frage, wie sie im Text des Modells steht ([`Modell::fragen`]).
#[derive(Debug, Clone, PartialEq)]
pub struct GespeicherteFrage {
    name: String,
    beschreibung: Option<Beschreibung>,
    fundort: Fundort,
    eintraege: Vec<Frageeintrag>,
    hindernisse: Vec<Hinweis>,
    stellung: Fragestellung,
}

impl GespeicherteFrage {
    /// Der Name, wie er im Text steht; unter den Fragen der Datei eindeutig.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Die Beschreibung hinter dem Namen, in der Sprache von [`wirknetz_sprache::jetzt`].
    #[must_use]
    pub fn beschreibung(&self) -> Option<&str> {
        self.beschreibung.as_ref().map(Beschreibung::jetzt)
    }

    /// Die Beschreibung hinter dem Namen mit allen Sprachen.
    #[must_use]
    pub fn beschreibungen(&self) -> Option<&Beschreibung> {
        self.beschreibung.as_ref()
    }

    /// Wo die Frage steht: ihr Name und die Zeilen von `question` bis `end`.
    #[must_use]
    pub fn stelle(&self) -> &Fundort {
        &self.fundort
    }

    /// Die Einträge, die sich auflösen ließen, in der Reihenfolge des Texts. Ein Eintrag
    /// mit einem Hindernis fehlt hier und steht unter
    /// [`GespeicherteFrage::hindernisse`].
    #[must_use]
    pub fn eintraege(&self) -> &[Frageeintrag] {
        &self.eintraege
    }

    /// Was die Frage am Stellen hindert, je mit seiner Stelle; dieselben Hinweise stehen
    /// in [`crate::Gelesen::hinweise`], solange die oberste Ebene keinen eigenen
    /// Lesefehler hat.
    #[must_use]
    pub fn hindernisse(&self) -> &[Hinweis] {
        &self.hindernisse
    }

    /// Ob die Frage stellbar ist: Sie hat kein Hindernis.
    #[must_use]
    pub fn ist_stellbar(&self) -> bool {
        self.hindernisse.is_empty()
    }

    /// Alles zum Stellen der Frage; `None`, wenn sie nicht stellbar ist.
    #[must_use]
    pub fn stellung(&self) -> Option<&Fragestellung> {
        self.ist_stellbar().then_some(&self.stellung)
    }

    /// Der Zusatzblock zu einer Kennung aus [`Frageinhalt::Zusatzblock`].
    #[must_use]
    pub fn zusatzblock(&self, id: ZusatzId) -> Option<&Zusatzblock> {
        self.stellung.frage.zusatzbloecke().get(id)
    }
}

/// Ein Paar `name = wert` als Stücke der Zeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Paar<'a> {
    pub(crate) ganz: &'a str,
    pub(crate) name: &'a str,
    pub(crate) wert: &'a str,
}

/// Ein Eintrag nach `range` oder `optimize`: die Größe oder Tabelle, die Spanne `von..bis`
/// (nach `=` oder Leerraum) oder die Zeilen einer Tabelle (`Werkstoff = S235, S355`), wie
/// sie dastehen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Frei<'a> {
    pub(crate) ganz: &'a str,
    pub(crate) name: &'a str,
    pub(crate) bereich: Option<&'a str>,
    /// Die Zeilen einer Teilmenge, mit Anführungszeichen, wie sie dastehen; leer für alle
    /// Zeilen oder eine Größe.
    pub(crate) zeilen: Vec<&'a str>,
}

/// Die Einträge einer Zeile `range` oder `optimize`. Ein Eintrag `Name = Zeile` beginnt
/// eine Teilmenge von Zeilen; ihr folgende Glieder ohne `=` und ohne `..` sind weitere
/// Zeilen derselben Tabelle (`Werkstoff = S235, S355`). Eine Spanne steht nach `=` oder
/// Leerraum (`n_R = 2..6`, `h 0.8..1.5[m]`).
pub(crate) fn achsenglieder(rest: &str) -> Vec<Frei<'_>> {
    let mut liste: Vec<Frei<'_>> = Vec::new();
    for ganz in glieder(rest) {
        let gleich = teile_einmal(ganz, '=');
        let ist_spanne = |t: &str| !t.trim_start().starts_with('"') && t.contains("..");
        if gleich.is_none()
            && !ist_spanne(ganz)
            && let Some(vorige) = liste.last_mut()
            && !vorige.zeilen.is_empty()
        {
            vorige.zeilen.push(ganz);
            continue;
        }
        let frei = if let Some((name, wert)) = gleich {
            let wert = wert.trim();
            let spanne = ist_spanne(wert);
            Frei {
                ganz,
                name: name.trim(),
                bereich: spanne.then_some(wert),
                zeilen: if spanne || wert.is_empty() {
                    Vec::new()
                } else {
                    vec![wert]
                },
            }
        } else {
            let (name, bereich) = erstes_wort(ganz);
            Frei {
                ganz,
                name,
                bereich: (!bereich.is_empty()).then_some(bereich),
                zeilen: Vec::new(),
            }
        };
        liste.push(frei);
    }
    liste
}

/// Eine Zeile des Abschnitts, zerlegt in ihre Stücke, noch ohne Modell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fragezeile<'a> {
    Bekannt(Vec<Paar<'a>>),
    /// Einträge `Laufgröße = von..bis`.
    Spanne(Vec<Paar<'a>>),
    /// Einträge `Größe = von..bis` oder `Größe`.
    Bereich(Vec<Frei<'a>>),
    /// Einträge `Größe = von..bis`.
    Streuung(Vec<Paar<'a>>),
    Konstant(Vec<&'a str>),
    Gesucht(Vec<&'a str>),
    Nachweise(Vec<&'a str>),
    Start(&'a str),
    /// Der Rest der Zeile nach `block`: `Name: Formel`.
    Block(&'a str),
    /// Der Kopf eines Fallblocks, einer Stufentabelle oder einer Kennlinie; seine Zeilen
    /// folgen.
    Tabelle(Fragewort),
    Ziel {
        groesse: &'a str,
        richtung: &'a str,
    },
    Optimiere(Vec<Frei<'a>>),
    Auslegungsfall {
        name: &'a str,
        werte: Vec<Paar<'a>>,
    },
}

/// Die Glieder einer Liste: an Kommas außerhalb von Klammern und Anführungszeichen
/// geteilt, ohne Leerraum am Rand, leere ausgelassen.
pub(crate) fn glieder(text: &str) -> Vec<&str> {
    let mut liste = Vec::new();
    let mut tiefe = 0_usize;
    let mut anfang = 0;
    let mut in_text = false;
    for (i, z) in text.char_indices() {
        match z {
            '"' => in_text = !in_text,
            _ if in_text => {}
            '(' => tiefe += 1,
            ')' => tiefe = tiefe.saturating_sub(1),
            ',' if tiefe == 0 => {
                liste.push(text.get(anfang..i).unwrap_or_default().trim());
                anfang = i + 1;
            }
            _ => {}
        }
    }
    liste.push(text.get(anfang..).unwrap_or_default().trim());
    liste.retain(|g| !g.is_empty());
    liste
}

fn paare(text: &str) -> Result<Vec<Paar<'_>>, Roh<'_>> {
    glieder(text)
        .into_iter()
        .map(|ganz| {
            let unlesbar = || {
                roh(
                    ganz,
                    FragenFehler::PaarUnlesbar {
                        text: ganz.to_owned(),
                    },
                )
            };
            let (name, wert) = teile_einmal(ganz, '=').ok_or_else(unlesbar)?;
            let (name, wert) = (name.trim(), wert.trim());
            if name.is_empty() || wert.is_empty() {
                return Err(unlesbar());
            }
            Ok(Paar { ganz, name, wert })
        })
        .collect()
}

/// Ob der Wert eines Paars unter `known` ohne Modell als Zeile einer Variantentabelle
/// gilt: Text in Anführungszeichen oder ein Bezeichner, der keine Konstante einer Formel
/// ist (`S235`, `Rohr`). Zahlen beginnen mit einer Ziffer, einem Vorzeichen oder einem
/// Punkt, Werte mit Einheit tragen Klammern.
pub(crate) fn ist_wahlwert(wert: &str) -> bool {
    let wert = wert.trim();
    if wert.starts_with('"') {
        return true;
    }
    crate::ausdruck::ist_groessenname(&gefaltet(wert))
        && !crate::ausdruck::KONSTANTEN.contains(&wert)
}

/// Die Richtung eines Ziels nach ihrem Wort (`max` wird mitgelesen).
pub(crate) fn zielrichtung(wort: &str) -> Option<Zielrichtung> {
    match wort {
        "min" => Some(Zielrichtung::Kleinstes),
        "max" => Some(Zielrichtung::Groesstes),
        _ => None,
    }
}

/// Das Wort einer Zielrichtung, wie der Kern es schreibt.
#[must_use]
pub(crate) fn richtungswort(richtung: Zielrichtung) -> &'static str {
    match richtung {
        Zielrichtung::Kleinstes => "min",
        Zielrichtung::Groesstes => "max",
    }
}

/// Zerlegt eine Zeile des Abschnitts nach ihrem Wort; `rest` ist die Zeile dahinter ohne
/// Kommentar und Leerraum am Rand. Geprüft wird nur die Schreibweise.
pub(crate) fn zerlege_zeile(wort: Fragewort, rest: &str) -> Result<Fragezeile<'_>, Roh<'_>> {
    Ok(match wort {
        Fragewort::Bekannt => Fragezeile::Bekannt(paare(rest)?),
        Fragewort::Spanne => Fragezeile::Spanne(paare(rest)?),
        Fragewort::Bereich => Fragezeile::Bereich(achsenglieder(rest)),
        Fragewort::Streuung => Fragezeile::Streuung(paare(rest)?),
        Fragewort::Konstant => Fragezeile::Konstant(glieder(rest)),
        Fragewort::Gesucht => Fragezeile::Gesucht(glieder(rest)),
        Fragewort::Nachweise => Fragezeile::Nachweise(glieder(rest)),
        Fragewort::Start => {
            if rest.is_empty() || rest.contains([',', '=', ':']) {
                return Err(roh(
                    rest,
                    FragenFehler::StartUnlesbar {
                        text: rest.to_owned(),
                    },
                ));
            }
            Fragezeile::Start(rest)
        }
        Fragewort::Block => Fragezeile::Block(rest),
        Fragewort::Faelle | Fragewort::Stufen | Fragewort::Kennlinie => Fragezeile::Tabelle(wort),
        Fragewort::Ziel => {
            let (groesse, richtung) = erstes_wort(rest);
            if groesse.is_empty() || zielrichtung(richtung).is_none() {
                return Err(roh(
                    rest,
                    FragenFehler::ZielUnlesbar {
                        text: rest.to_owned(),
                    },
                ));
            }
            Fragezeile::Ziel { groesse, richtung }
        }
        Fragewort::Optimiere => Fragezeile::Optimiere(achsenglieder(rest)),
        Fragewort::Auslegungsfall => {
            let (name, werte) = rest
                .split_once(':')
                .ok_or_else(|| roh(rest, LeseUrsache::DoppelpunktFehlt))?;
            let name = name.trim();
            if name.is_empty() {
                return Err(roh(rest, LeseUrsache::NameFehlt));
            }
            Fragezeile::Auslegungsfall {
                name,
                werte: paare(werte)?,
            }
        }
    })
}

/// Name und Beschreibung aus dem Rest der Kopfzeile `question Name "Beschreibung"` (auch
/// mehrsprachig, `de "…" en "…"`).
pub(crate) fn lies_kopf(rest: &str) -> Result<(&str, Option<Beschreibung>), Roh<'_>> {
    let rest = rest.trim_start();
    let (name, danach) = erstes_wort(rest);
    if name.is_empty() {
        return Err(roh(rest, LeseUrsache::NameFehlt));
    }
    // Der Name endet auch an einem Anführungszeichen ohne Leerraum davor.
    let (name, danach) = match name.find('"') {
        Some(stelle) => (
            name.get(..stelle).unwrap_or(name),
            rest.get(stelle..).unwrap_or_default(),
        ),
        None => (name, danach),
    };
    pruefe_groessenname(name).an(name)?;
    let danach = danach.trim();
    let Some((beschreibung, uebrig)) = crate::lesen::lies_beschreibung(danach)? else {
        if danach.is_empty() {
            return Ok((name, None));
        }
        return Err(roh(
            danach,
            LeseUrsache::UnerwarteterText {
                text: danach.to_owned(),
            },
        ));
    };
    let uebrig = uebrig.trim();
    if !uebrig.is_empty() {
        return Err(roh(
            uebrig,
            LeseUrsache::UnerwarteterText {
                text: uebrig.to_owned(),
            },
        ));
    }
    Ok((name, Some(beschreibung)))
}

/// Ein Abschnitt `question`, wie er in der Datei steht, noch ungelesen.
#[derive(Debug)]
pub(crate) struct RohFrage<'a> {
    /// Die Zeile `question Name "…"`.
    pub(crate) kopf: Zeile<'a>,
    /// Die Zeilen zwischen Kopf und `end`.
    pub(crate) zeilen: Vec<Zeile<'a>>,
    /// Zeile von `end` (fehlt sie, die letzte Zeile des Abschnitts).
    pub(crate) ende: usize,
    /// Der Abschnitt hat einen Fehler in seiner Gliederung (kein `end`, Text hinter
    /// `end`) und wird nicht gelesen.
    pub(crate) kaputt: bool,
}

/// Ein Fehler eines Zusatzblocks ist ein Hindernis, wenn er am Modell liegt (ein Name
/// fehlt oder ist vergeben), sonst ein Lesefehler.
fn ordne(fehler: ZusatzFehler) -> Result<Fragehindernis, LeseUrsache> {
    match fehler {
        ZusatzFehler::Lesen(
            LeseUrsache::UnbekannteGroesse { name }
            | LeseUrsache::Formel {
                fehler: FormelFehler::UnbekannteGroesse { name, .. },
                ..
            },
        ) => Ok(Fragehindernis::UnbekannteGroesse { name }),
        ZusatzFehler::Lesen(LeseUrsache::UnbekannteAuswahlzeile { auswahl, zeile }) => {
            Ok(Fragehindernis::UnbekannteZeile { auswahl, zeile })
        }
        ZusatzFehler::Lesen(LeseUrsache::KeineAuswahl { name }) => {
            Ok(Fragehindernis::UnbekannteAuswahl { name })
        }
        ZusatzFehler::NameImModell { name } => Ok(Fragehindernis::NameImModell { name }),
        ZusatzFehler::Lesen(ursache) => Err(ursache),
        andere => Err(FragenFehler::Zusatz(Box::new(andere)).into()),
    }
}

/// Der Bau einer Frage beim Lesen: was sich auflösen ließ und was sie hindert.
struct Bau<'s, 'k, 'a, 'm> {
    modell: &'m Modell,
    sammler: &'s mut Sammler<'k, 'a>,
    frage: String,
    eintraege: Vec<Frageeintrag>,
    hindernisse: Vec<Hinweis>,
    bloecke: Vec<Zusatzblock>,
    /// Die Zusatzblöcke mit mehreren Zeilen: gefalteter Name der Gruppe und die Plätze ihrer
    /// Zeilen in `bloecke`.
    zusatzgruppen: Vec<(String, Vec<usize>)>,
    /// Größen freier Zellen unter `known`, `range`, `uncertain`, `optimize`: Ob die Zeile sie
    /// frei lässt, entscheidet erst die gewählte Zeile ([`Bau::freie_zellen_pruefen`]).
    freie: Vec<FreieZelle>,
}

/// Eine Angabe zu einer Größe, deren Tabelle die Größe in manchen Zeilen frei lässt.
struct FreieZelle {
    name: String,
    stelle: Stelle,
    groesse: GroesseId,
    wort: Fragewort,
    /// Der Wert (`known`) oder die Spanne (`range`, `uncertain`) der Angabe.
    spanne: Option<(f64, f64)>,
}

impl Bau<'_, '_, '_, '_> {
    fn stelle(&self, stueck: &str) -> Stelle {
        self.sammler.karten.stelle(stueck)
    }

    /// Meldet eine Größe, die Spalte einer Variantentabelle ist und unter `wort` nicht stehen
    /// darf; `true`, wenn sie gemeldet wurde. Unter `known` darf die Spalte mit Formeln stehen
    /// (die Frage rechnet dann durch die Formel der gewählten Zeile zurück).
    fn spaltengroesse(
        &mut self,
        name: &str,
        groesse: GroesseId,
        wort: Fragewort,
        gesetzt: Option<f64>,
        spanne: Option<(f64, f64)>,
    ) -> bool {
        let Some((tabelle, art)) = self.modell.spalte_von(groesse) else {
            return false;
        };
        // Lässt eine Zeile der Tabelle die Größe frei, ist sie dort eine gewöhnliche Größe:
        // Ob die Angabe gilt, sagt die gewählte Zeile.
        if self.modell.spalte_hat_freie_zellen(groesse) {
            let stelle = self.stelle(name);
            self.freie.push(FreieZelle {
                name: name.to_owned(),
                stelle,
                groesse,
                wort,
                spanne: spanne.or(gesetzt.map(|w| (w, w))),
            });
            return false;
        }
        let formel = art == crate::Zellenart::Formel;
        if formel && wort == Fragewort::Bekannt {
            return false;
        }
        let zeilen = match (wort, gesetzt) {
            (Fragewort::Bekannt, Some(w)) => self
                .modell
                .zeilen_mit_wert(groesse, w)
                .into_iter()
                .filter_map(|i| {
                    self.modell
                        .auswahl(tabelle)
                        .and_then(|a| a.zeilen().get(i).map(ToString::to_string))
                })
                .collect(),
            _ => Vec::new(),
        };
        let tabelle = self.modell.auswahlname_oder_kennung(tabelle);
        self.hindert(
            name,
            Fragehindernis::Spaltengroesse {
                name: name.to_owned(),
                tabelle,
                wort,
                formel,
                zeilen,
            },
        );
        true
    }

    fn hindert(&mut self, stueck: &str, hindernis: Fragehindernis) {
        let stelle = self.stelle(stueck);
        self.hindert_an(stelle, hindernis);
    }

    fn hindert_an(&mut self, stelle: Stelle, hindernis: Fragehindernis) {
        self.hindernisse.push(Hinweis {
            stelle,
            ursache: Hinweisursache::Frage {
                frage: self.frage.clone(),
                hindernis,
            },
        });
    }

    fn eintrag(&mut self, inhalt: Frageinhalt, ganz: &str, name: &str, wert: Option<&str>) {
        let eintrag = Frageeintrag {
            inhalt,
            stelle: self.stelle(ganz),
            name: self.stelle(name),
            wert: wert.map(|w| self.stelle(w)),
        };
        self.eintraege.push(eintrag);
    }

    /// Die Größe des Modells mit diesem Namen; sonst ein Hindernis am Namen.
    fn groesse(&mut self, name: &str) -> Option<GroesseId> {
        let gefunden = self.modell.groesse_id(name);
        if gefunden.is_none() {
            let hindernis = if self.modell.auswahl_id(name).is_some() {
                Fragehindernis::AuswahlStattGroesse {
                    name: name.to_owned(),
                }
            } else {
                Fragehindernis::UnbekannteGroesse {
                    name: name.to_owned(),
                }
            };
            self.hindert(name, hindernis);
        }
        gefunden
    }

    /// Die Größe des Modells zur Kennung.
    fn groesse_zu(&self, id: GroesseId) -> Option<Groesse> {
        self.modell.groesse(id).cloned()
    }

    /// Meldet einen Fehler der Einheit am Wert `stueck` der Größe `name`. Ein Fehler, der
    /// nicht an der Einheit liegt, wird zu `else`.
    fn melde_wertfehler<'x>(
        &mut self,
        name: &'x str,
        stueck: &'x str,
        fehler: Wertfehler,
        sonst: Roh<'x>,
    ) -> Result<(), Abbruch> {
        let roh_fehler = match fehler {
            Wertfehler::EinheitFehlt { groesse: einheit } => {
                einheiten_fehlen(stueck, &[(name, einheit, stueck)]).unwrap_or(sonst)
            }
            Wertfehler::KeineZahl { .. } => sonst,
            fehler => roh(
                stueck,
                LeseUrsache::Wert {
                    groesse: name.to_owned(),
                    fehler: Box::new(fehler),
                },
            ),
        };
        self.sammler.melde(roh_fehler)
    }

    /// Größe und Zahl eines Paars `Größe = Wert`, die Zahl in der Einheit der Größe. Ein
    /// Wert, der keine Zahl ist oder dessen Einheit fehlt oder nicht passt, ist ein
    /// Lesefehler.
    fn wertpaar(&mut self, paar: &Paar<'_>) -> Result<Option<(GroesseId, f64)>, Abbruch> {
        let keine_zahl = || {
            roh(
                paar.wert,
                FragenFehler::KeineZahl {
                    groesse: paar.name.to_owned(),
                    text: paar.wert.to_owned(),
                },
            )
        };
        let Some(id) = self.groesse(paar.name) else {
            // Den Wert trotzdem lesen: Eine falsche Zahl ist auch dann ein Fehler.
            if lies_zahl(wertangabe::teile(paar.wert).0).is_err() {
                self.sammler.melde(keine_zahl())?;
            }
            return Ok(None);
        };
        let Some(groesse) = self.groesse_zu(id) else {
            return Ok(None);
        };
        match wertangabe::lies_wert(paar.wert, &groesse) {
            Ok(wert) => Ok(Some((id, wert))),
            Err(fehler) => {
                self.melde_wertfehler(paar.name, paar.wert, fehler, keine_zahl())?;
                Ok(None)
            }
        }
    }

    /// Liest einen Zusatzblock mit mehreren Zeilen: Jede Zeile wird ein Zusatzblock
    /// `Gruppe: Zeile` ([`crate::gruppe`]).
    fn zusatzgruppe(&mut self, kopf: &Zeile<'_>, name: &str) -> Result<(), Abbruch> {
        let gruppe = gefaltet(name.trim()).into_owned();
        if self.modell.block_id(&gruppe).is_some()
            || self.modell.gruppe_id(&gruppe).is_some()
            || self.zusatzgruppen.iter().any(|(g, _)| *g == gruppe)
            || self.bloecke.iter().any(|b| b.name() == gruppe)
        {
            let fehler = ZusatzFehler::Doppelt {
                name: gruppe.clone(),
            };
            return self
                .sammler
                .melde(roh(name, FragenFehler::Zusatz(Box::new(fehler))));
        }
        let mut plaetze = Vec::new();
        for zeile in kopf.folgezeilen() {
            let z = match crate::lesen::zerlege_gruppenzeile(&zeile) {
                Ok(z) => z,
                Err(fehler) => {
                    self.sammler.melde(fehler)?;
                    continue;
                }
            };
            let voll = format!("{gruppe}: {}", z.anzeige);
            match Zusatzblock::lies_gruppenzeile(self.modell, &voll, z.stueck, z.text) {
                Ok(block) => {
                    if self.bloecke.iter().any(|b| b.name() == block.name()) {
                        let fehler = ZusatzFehler::Doppelt {
                            name: block.name().to_owned(),
                        };
                        self.sammler
                            .melde(roh(z.stueck, FragenFehler::Zusatz(Box::new(fehler))))?;
                        continue;
                    }
                    if let Some(id) = ZusatzId::aus_nummer(self.bloecke.len()) {
                        self.eintrag(Frageinhalt::Zusatzblock(id), zeile.ganz, z.stueck, None);
                    }
                    plaetze.push(self.bloecke.len());
                    self.bloecke.push(block);
                }
                Err((fehler, stueck)) => {
                    let stueck = stueck.filter(|s| !s.is_empty()).unwrap_or(z.stueck);
                    match ordne(fehler) {
                        Ok(hindernis) => self.hindert(stueck, hindernis),
                        Err(ursache) => self.sammler.melde(roh(stueck, ursache))?,
                    }
                }
            }
        }
        self.zusatzgruppen.push((gruppe, plaetze));
        Ok(())
    }

    /// Die Nachweise, die `checks` mit diesem Namen meint, wenn er eine Gruppe nennt (des
    /// Modells oder der Frage): ihre Ungleichungen in der Reihenfolge des Texts. `None`,
    /// wenn der Name keine Gruppe nennt.
    fn nachweise_der_gruppe(&self, name: &str) -> Option<Vec<Blockkennung>> {
        let gemeint = gefaltet(name.trim());
        if let Some((_, plaetze)) = self
            .zusatzgruppen
            .iter()
            .find(|(g, _)| g.as_str() == gemeint.as_ref())
        {
            return Some(
                plaetze
                    .iter()
                    .filter(|p| self.bloecke.get(**p).is_some_and(|b| !b.ist_gleichung()))
                    .filter_map(|p| ZusatzId::aus_nummer(*p).map(Blockkennung::Zusatz))
                    .collect(),
            );
        }
        let gruppe = self.modell.gruppe(self.modell.gruppe_id(name)?)?;
        Some(
            gruppe
                .bloecke()
                .filter(|b| {
                    self.modell
                        .block(*b)
                        .is_some_and(|b| matches!(b.inhalt(), Inhalt::Ungleichung { .. }))
                })
                .map(Blockkennung::Modell)
                .collect(),
        )
    }

    /// Liest einen Zusatzblock aus `text` (eine Zeile `Name: Formel` oder ein Kopf mit
    /// seinen Zeilen); `kopf` ist seine erste Zeile in der Datei, `name` sein Name dort.
    fn zusatzblock(&mut self, text: &str, kopf: &Zeile<'_>, name: &str) -> Result<(), Abbruch> {
        match Zusatzblock::lies_mit_stueck(self.modell, text) {
            Ok(block) => {
                if self.bloecke.iter().any(|b| b.name() == block.name()) {
                    let fehler = ZusatzFehler::Doppelt {
                        name: block.name().to_owned(),
                    };
                    return self
                        .sammler
                        .melde(roh(name, FragenFehler::Zusatz(Box::new(fehler))));
                }
                if let Some(id) = ZusatzId::aus_nummer(self.bloecke.len()) {
                    self.eintrag(Frageinhalt::Zusatzblock(id), kopf.ganz, name, None);
                }
                self.bloecke.push(block);
            }
            Err((fehler, stueck)) => {
                // Das Stück eines Blocks aus mehreren Zeilen liegt im zusammengesetzten
                // Text, nicht in der Datei: Dann trägt der Name die Stelle.
                let stueck = stueck
                    .filter(|s| !s.is_empty() && std::ptr::eq(text, kopf.rest))
                    .unwrap_or(name);
                match ordne(fehler) {
                    Ok(hindernis) => self.hindert(stueck, hindernis),
                    Err(ursache) => self.sammler.melde(roh(stueck, ursache))?,
                }
            }
        }
        Ok(())
    }
}

/// Was ein Eintrag unter `range` oder `optimize` als Achse ergibt.
enum Achsenlesung {
    /// Eine stetige (oder unbekannte) Größe: wie bisher.
    Stetig,
    /// Eine diskrete Achse.
    Achse(DiskreteAchse),
    /// Gemeldet (Lesefehler oder Hindernis), nichts weiter zu tun.
    Erledigt,
}

/// Was die Zeilen einer Frage ohne Zusatzblöcke ergeben.
#[derive(Default)]
struct Angaben<'a> {
    bekannt: Vec<(GroesseId, f64)>,
    gesucht: Vec<(GroesseId, &'a str)>,
    nachweise: Vec<Blockkennung>,
    start: Option<usize>,
    start_gesehen: bool,
    wahlen: Vec<(AuswahlId, usize)>,
    ziel: Option<(Ziel, &'a str)>,
    ziel_gesehen: bool,
    variiert: Vec<(Variiert, &'a str)>,
    auslegungsfaelle: Vec<Auslegungsfall>,
    bereiche: Vec<(Kastengroesse, &'a str)>,
    spanne: Option<crate::Zeitspanne>,
    streuung: Vec<(Kastengroesse, &'a str)>,
    konstanten: Vec<(GroesseId, &'a str)>,
    feste_tabellen: Vec<(AuswahlId, &'a str)>,
    /// Diskrete Achsen unter `range` und unter `optimize`, je mit ihrem Namen.
    bereichsachsen: Vec<(DiskreteAchse, &'a str)>,
    suchachsen: Vec<(DiskreteAchse, &'a str)>,
    /// Das Wort der ersten Zeile `range`.
    erster_bereich: Option<&'a str>,
    /// Das Wort der ersten Zeile `optimize` und der ersten Zeile `designcase`.
    erste_optimiere: Option<&'a str>,
    erster_auslegungsfall: Option<&'a str>,
}

impl<'a> Bau<'_, '_, '_, '_> {
    /// `known Tabelle = Zeile`: die gewählte Zeile einer Variantentabelle. Ein
    /// unlesbarer Zeilenname ist ein Lesefehler, eine unbekannte Zeile oder eine zweite
    /// Wahl derselben Tabelle ein Hindernis.
    fn wahl(&mut self, a: &mut Angaben<'a>, paar: &Paar<'a>) -> Result<(), Abbruch> {
        if let Err(f) = zeilenname::lies(paar.wert) {
            return self
                .sammler
                .melde(roh(paar.wert, LeseUrsache::Zeilenname(f)));
        }
        let Some(auswahl) = self.modell.auswahl_id(paar.name) else {
            // Hierher kommt nur ein Name, der auch keine Größe ist.
            self.hindert(
                paar.name,
                Fragehindernis::UnbekannterName {
                    name: paar.name.to_owned(),
                },
            );
            return Ok(());
        };
        if let Some(aussen) = self.modell.bestimmt_durch(auswahl) {
            self.hindert(
                paar.name,
                Fragehindernis::BestimmteTabelle {
                    name: paar.name.to_owned(),
                    durch: self.modell.auswahlname_oder_kennung(aussen),
                },
            );
            return Ok(());
        }
        let Some(nummer) = self
            .modell
            .auswahl(auswahl)
            .and_then(|t| t.zeile(ohne_anfuehrungszeichen(paar.wert)))
        else {
            self.hindert(
                paar.wert,
                Fragehindernis::UnbekannteZeile {
                    auswahl: paar.name.to_owned(),
                    zeile: ohne_anfuehrungszeichen(paar.wert).to_owned(),
                },
            );
            return Ok(());
        };
        if a.wahlen.iter().any(|(w, _)| *w == auswahl) {
            self.hindert(
                paar.name,
                Fragehindernis::Doppelt {
                    name: paar.name.to_owned(),
                },
            );
            return Ok(());
        }
        a.wahlen.push((auswahl, nummer));
        self.eintrag(
            Frageinhalt::Wahl {
                auswahl,
                zeile: nummer,
            },
            paar.ganz,
            paar.name,
            Some(paar.wert),
        );
        Ok(())
    }

    /// Ein Eintrag unter `range` oder `optimize` als diskrete Achse: eine Tabelle (alle
    /// Zeilen oder die genannten) oder eine Größe mit Wertemenge (ihre Werte in der Spanne,
    /// ohne Spanne alle). [`Achsenlesung::Stetig`] für eine stetige oder unbekannte Größe:
    /// Dann gilt das Bisherige.
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Art der Größe")]
    fn achse(
        &mut self,
        frei: &Frei<'a>,
        wort: Fragewort,
        unlesbar: Roh<'a>,
        wahlen: &[(AuswahlId, usize)],
    ) -> Result<Achsenlesung, Abbruch> {
        let hindert_achse = |bau: &mut Self, fehler: AchsenFehler| {
            bau.hindert(frei.name, Fragehindernis::Achse { fehler });
            Ok(Achsenlesung::Erledigt)
        };
        if self.modell.groesse_id(frei.name).is_none()
            && let Some(auswahl) = self.modell.auswahl_id(frei.name)
        {
            if frei.bereich.is_some() {
                self.sammler.melde(unlesbar)?;
                return Ok(Achsenlesung::Erledigt);
            }
            let mut nummern = Vec::with_capacity(frei.zeilen.len());
            let mut heil = true;
            for &zeile in &frei.zeilen {
                if let Err(f) = zeilenname::lies(zeile) {
                    self.sammler.melde(roh(zeile, LeseUrsache::Zeilenname(f)))?;
                    heil = false;
                    continue;
                }
                let name = ohne_anfuehrungszeichen(zeile);
                if let Some(n) = self.modell.auswahl(auswahl).and_then(|t| t.zeile(name)) {
                    nummern.push(n);
                } else {
                    let ist_tabelle = self.modell.auswahl_id(name).is_some();
                    let hindernis = if zeile == name
                        && (ist_tabelle || self.modell.groesse_id(name).is_some())
                    {
                        Fragehindernis::NeueAchseNachTeilmenge {
                            auswahl: frei.name.to_owned(),
                            name: name.to_owned(),
                            tabelle: ist_tabelle,
                            wort,
                        }
                    } else {
                        Fragehindernis::UnbekannteZeile {
                            auswahl: frei.name.to_owned(),
                            zeile: name.to_owned(),
                        }
                    };
                    self.hindert(zeile, hindernis);
                    heil = false;
                }
            }
            if !heil {
                return Ok(Achsenlesung::Erledigt);
            }
            let teilmenge = (!frei.zeilen.is_empty()).then_some(nummern);
            return match DiskreteAchse::tabelle(self.modell, auswahl, teilmenge) {
                Ok(achse) => Ok(Achsenlesung::Achse(achse)),
                Err(fehler) => hindert_achse(self, fehler),
            };
        }
        let groesse = self
            .modell
            .groesse_id(frei.name)
            .and_then(|g| Some((g, self.groesse_zu(g)?)));
        let Some((id, groesse)) = groesse else {
            if frei.zeilen.is_empty() {
                return Ok(Achsenlesung::Stetig);
            }
            self.hindert(
                frei.name,
                Fragehindernis::UnbekannteAuswahl {
                    name: frei.name.to_owned(),
                },
            );
            return Ok(Achsenlesung::Erledigt);
        };
        if !frei.zeilen.is_empty() {
            self.sammler.melde(unlesbar)?;
            return Ok(Achsenlesung::Erledigt);
        }
        if groesse.wertemenge().ist_stetig() {
            // Eine Reihe `from (…)` in der Zelle der gewählten Zeile macht die Größe dort
            // zu einer Achse über die Werte der Reihe.
            let Some(werte) = self.reihe_der_zeile(id, wahlen) else {
                return Ok(Achsenlesung::Stetig);
            };
            let werte = match frei.bereich {
                None => werte,
                Some(text) => match wertangabe::lies_spanne(text, &groesse) {
                    Some(Ok((von, bis))) if von <= bis => werte
                        .into_iter()
                        .filter(|w| (von..=bis).contains(w))
                        .collect(),
                    _ => {
                        self.sammler.melde(unlesbar)?;
                        return Ok(Achsenlesung::Erledigt);
                    }
                },
            };
            return match DiskreteAchse::reihe(self.modell, id, werte) {
                Ok(achse) => Ok(Achsenlesung::Achse(achse)),
                Err(fehler) => hindert_achse(self, fehler),
            };
        }
        let spanne = match frei.bereich {
            None => None,
            Some(text) => match wertangabe::lies_spanne(text, &groesse) {
                Some(Ok(spanne)) if spanne.0 <= spanne.1 => Some(spanne),
                Some(Err(fehler)) => {
                    self.melde_wertfehler(frei.name, text, fehler, unlesbar)?;
                    return Ok(Achsenlesung::Erledigt);
                }
                Some(Ok(_)) | None => {
                    self.sammler.melde(unlesbar)?;
                    return Ok(Achsenlesung::Erledigt);
                }
            },
        };
        match DiskreteAchse::groesse(self.modell, id, spanne) {
            Ok(achse) => Ok(Achsenlesung::Achse(achse)),
            Err(fehler) => hindert_achse(self, fehler),
        }
    }

    /// Die Reihe `from (…)` in der Zelle der Spaltengröße `groesse` in der gewählten Zeile ihrer
    /// Tabelle; `None` ohne gewählte Zeile oder ohne Reihe.
    fn reihe_der_zeile(
        &self,
        groesse: GroesseId,
        wahlen: &[(AuswahlId, usize)],
    ) -> Option<Vec<f64>> {
        let (tabelle, _) = self.modell.spalte_von(groesse)?;
        let &(_, zeile) = wahlen.iter().find(|(t, _)| *t == tabelle)?;
        let reihe = &self.modell.zelle_frei(groesse, zeile)?.reihe;
        (!reihe.is_empty()).then(|| reihe.clone())
    }

    /// Nimmt eine gelesene Achse unter `range` (`bereich`) oder `optimize` auf.
    fn nimm_achse(
        &mut self,
        a: &mut Angaben<'a>,
        achse: DiskreteAchse,
        frei: &Frei<'a>,
        bereich: bool,
    ) {
        let liste = if bereich {
            &mut a.bereichsachsen
        } else {
            &mut a.suchachsen
        };
        if liste.iter().any(|(b, _)| b.art() == achse.art()) {
            self.hindert(
                frei.name,
                Fragehindernis::Doppelt {
                    name: frei.name.to_owned(),
                },
            );
            return;
        }
        liste.push((achse.clone(), frei.name));
        let wert = frei.bereich.or_else(|| frei.zeilen.first().copied());
        let inhalt = if bereich {
            Frageinhalt::Bereichsachse(achse)
        } else {
            Frageinhalt::Suchachse(achse)
        };
        self.eintrag(inhalt, frei.ganz, frei.name, wert);
    }

    #[expect(clippy::too_many_lines, reason = "ein Zweig je Wort der Frage")]
    fn angabe(
        &mut self,
        zeile: &Zeile<'a>,
        gelesen: Fragezeile<'a>,
        a: &mut Angaben<'a>,
    ) -> Result<(), Abbruch> {
        match gelesen {
            Fragezeile::Block(_) | Fragezeile::Tabelle(_) => {}
            Fragezeile::Bekannt(paare) => {
                for paar in paare {
                    // `Tabelle = Zeile`: die gewählte Zeile einer Variantentabelle. Ein
                    // Zeilenname rechts meint auch dann eine Tabelle, wenn sie fehlt.
                    if self.modell.groesse_id(paar.name).is_none()
                        && (self.modell.auswahl_id(paar.name).is_some() || ist_wahlwert(paar.wert))
                    {
                        self.wahl(a, &paar)?;
                        continue;
                    }
                    // Ein Verlauf ist keine Zahl: Er folgt aus seinen Blöcken.
                    if self
                        .modell
                        .groesse_id(paar.name)
                        .and_then(|g| self.modell.feldrolle(g))
                        .is_some()
                    {
                        self.hindert(
                            paar.name,
                            Fragehindernis::VerlaufBekannt {
                                name: paar.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    let Some((groesse, wert)) = self.wertpaar(&paar)? else {
                        continue;
                    };
                    if self.spaltengroesse(paar.name, groesse, Fragewort::Bekannt, Some(wert), None)
                    {
                        continue;
                    }
                    if a.bekannt.iter().any(|(g, _)| *g == groesse) {
                        self.hindert(
                            paar.name,
                            Fragehindernis::Doppelt {
                                name: paar.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    a.bekannt.push((groesse, wert));
                    self.eintrag(
                        Frageinhalt::Bekannt { groesse, wert },
                        paar.ganz,
                        paar.name,
                        Some(paar.wert),
                    );
                }
            }
            Fragezeile::Gesucht(namen) => {
                for name in namen {
                    let Some(groesse) = self.groesse(name) else {
                        continue;
                    };
                    if matches!(
                        self.modell.feldrolle(groesse),
                        Some(Feldrolle::Laufgroesse(_))
                    ) {
                        self.hindert(
                            name,
                            Fragehindernis::LaufgroesseGesucht {
                                name: name.to_owned(),
                            },
                        );
                        continue;
                    }
                    if a.gesucht.iter().all(|(g, _)| *g != groesse) {
                        a.gesucht.push((groesse, name));
                        self.eintrag(Frageinhalt::Gesucht(groesse), name, name, None);
                    }
                }
            }
            Fragezeile::Nachweise(namen) => {
                for name in namen {
                    if let Some(kennungen) = self.nachweise_der_gruppe(name) {
                        if kennungen.is_empty() {
                            self.hindert(
                                name,
                                Fragehindernis::KeinNachweis {
                                    name: name.to_owned(),
                                },
                            );
                        }
                        for kennung in kennungen {
                            if !a.nachweise.contains(&kennung) {
                                a.nachweise.push(kennung);
                                self.eintrag(Frageinhalt::Nachweis(kennung), name, name, None);
                            }
                        }
                        continue;
                    }
                    let gemeint = gefaltet(name);
                    let eigener = self
                        .bloecke
                        .iter()
                        .position(|b| b.name() == gemeint.as_ref());
                    let kennung = if let Some(platz) = eigener {
                        let ungleichung =
                            self.bloecke.get(platz).is_some_and(|b| !b.ist_gleichung());
                        ZusatzId::aus_nummer(platz)
                            .map(|id| (Blockkennung::Zusatz(id), ungleichung))
                    } else {
                        self.modell.block_id(name).map(|id| {
                            let ungleichung = self
                                .modell
                                .block(id)
                                .is_some_and(|b| matches!(b.inhalt(), Inhalt::Ungleichung { .. }));
                            (Blockkennung::Modell(id), ungleichung)
                        })
                    };
                    match kennung {
                        None => self.hindert(
                            name,
                            Fragehindernis::UnbekannterNachweis {
                                name: name.to_owned(),
                            },
                        ),
                        Some((_, false)) => self.hindert(
                            name,
                            Fragehindernis::KeinNachweis {
                                name: name.to_owned(),
                            },
                        ),
                        Some((kennung, true)) => {
                            if !a.nachweise.contains(&kennung) {
                                a.nachweise.push(kennung);
                                self.eintrag(Frageinhalt::Nachweis(kennung), name, name, None);
                            }
                        }
                    }
                }
            }
            Fragezeile::Start(name) => {
                if std::mem::replace(&mut a.start_gesehen, true) {
                    return self
                        .sammler
                        .melde(roh(zeile.wort, FragenFehler::ZweiterStart));
                }
                let gemeint = gefaltet(name);
                let platz = self
                    .modell
                    .punkte()
                    .iter()
                    .position(|p| p.name() == gemeint.as_ref());
                match platz {
                    Some(platz) => {
                        a.start = Some(platz);
                        self.eintrag(Frageinhalt::Start(platz), name, name, None);
                    }
                    None => self.hindert(
                        name,
                        Fragehindernis::UnbekannterPunkt {
                            name: name.to_owned(),
                        },
                    ),
                }
            }
            Fragezeile::Ziel { groesse, richtung } => {
                if std::mem::replace(&mut a.ziel_gesehen, true) {
                    return self
                        .sammler
                        .melde(roh(zeile.wort, FragenFehler::ZweitesZiel));
                }
                let (Some(id), Some(wohin)) = (self.groesse(groesse), zielrichtung(richtung))
                else {
                    return Ok(());
                };
                let ziel = Ziel {
                    groesse: id,
                    richtung: wohin,
                };
                a.ziel = Some((ziel, groesse));
                self.eintrag(Frageinhalt::Ziel(ziel), zeile.rest, groesse, Some(richtung));
            }
            Fragezeile::Bereich(freie) => {
                if a.erster_bereich.is_none() {
                    a.erster_bereich = Some(zeile.wort);
                }
                for frei in freie {
                    let unlesbar = || {
                        roh(
                            frei.ganz,
                            FragenFehler::BereichUnlesbar {
                                text: frei.ganz.to_owned(),
                            },
                        )
                    };
                    if frei.name.is_empty() || frei.name.contains(char::is_whitespace) {
                        self.sammler.melde(unlesbar())?;
                        continue;
                    }
                    match self.achse(&frei, Fragewort::Bereich, unlesbar(), &a.wahlen)? {
                        Achsenlesung::Stetig => {}
                        Achsenlesung::Erledigt => continue,
                        Achsenlesung::Achse(achse) => {
                            self.nimm_achse(a, achse, &frei, true);
                            continue;
                        }
                    }
                    let Some(groesse) = self.groesse(frei.name) else {
                        continue;
                    };
                    let spanne = match (frei.bereich, self.groesse_zu(groesse)) {
                        (None, _) => None,
                        (Some(_), None) => continue,
                        (Some(text), Some(g)) => match wertangabe::lies_spanne(text, &g) {
                            Some(Ok(spanne)) if spanne.0 <= spanne.1 => Some(spanne),
                            Some(Err(fehler)) => {
                                self.melde_wertfehler(frei.name, text, fehler, unlesbar())?;
                                continue;
                            }
                            Some(Ok(_)) | None => {
                                self.sammler.melde(unlesbar())?;
                                continue;
                            }
                        },
                    };
                    if a.bereiche.iter().any(|(k, _)| k.groesse() == groesse) {
                        self.hindert(
                            frei.name,
                            Fragehindernis::Doppelt {
                                name: frei.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    let im_modell = self.modell.groesse(groesse).and_then(Groesse::bereich);
                    let Some((von, bis)) = spanne.or(im_modell.and_then(|b| b.geschlossen()))
                    else {
                        self.hindert(
                            frei.name,
                            Fragehindernis::OhneBereich {
                                name: frei.name.to_owned(),
                            },
                        );
                        continue;
                    };
                    if im_modell.is_some_and(|b| !(b.enthaelt(von) && b.enthaelt(bis))) {
                        self.hindert(
                            frei.bereich.unwrap_or(frei.name),
                            Fragehindernis::BereichAusserhalb {
                                name: frei.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    let Ok(kastengroesse) = Kastengroesse::neu(groesse, von, bis) else {
                        self.sammler.melde(unlesbar())?;
                        continue;
                    };
                    if self.spaltengroesse(
                        frei.name,
                        groesse,
                        Fragewort::Bereich,
                        None,
                        Some((von, bis)),
                    ) {
                        continue;
                    }
                    a.bereiche.push((kastengroesse, frei.name));
                    self.eintrag(
                        Frageinhalt::Bereich(kastengroesse),
                        frei.ganz,
                        frei.name,
                        frei.bereich,
                    );
                }
            }
            Fragezeile::Spanne(paare) => {
                for paar in paare {
                    let Some((von, bis)) = paar.wert.split_once("..") else {
                        self.sammler.melde(roh(
                            paar.ganz,
                            FragenFehler::SpanneUnlesbar {
                                text: paar.ganz.to_owned(),
                            },
                        ))?;
                        continue;
                    };
                    let spanne = match crate::Zeitspanne::lies(self.modell, paar.name, von, bis) {
                        Ok(spanne) => spanne,
                        Err(fehler) => {
                            self.sammler
                                .melde(roh(paar.ganz, FragenFehler::Spanne(Box::new(fehler))))?;
                            continue;
                        }
                    };
                    if a.spanne.is_some() {
                        self.hindert(
                            paar.name,
                            Fragehindernis::Doppelt {
                                name: paar.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    a.spanne = Some(spanne.clone());
                    self.eintrag(
                        Frageinhalt::Spanne(spanne),
                        paar.ganz,
                        paar.name,
                        Some(paar.wert),
                    );
                }
            }
            Fragezeile::Streuung(paare) => {
                for paar in paare {
                    let unlesbar = || {
                        roh(
                            paar.ganz,
                            FragenFehler::StreuungUnlesbar {
                                text: paar.ganz.to_owned(),
                            },
                        )
                    };
                    let Some(groesse) = self.groesse(paar.name) else {
                        continue;
                    };
                    let Some(g) = self.groesse_zu(groesse) else {
                        continue;
                    };
                    let (von, bis) = match wertangabe::lies_spanne(paar.wert, &g) {
                        Some(Ok(spanne)) => spanne,
                        Some(Err(fehler)) => {
                            self.melde_wertfehler(paar.name, paar.wert, fehler, unlesbar())?;
                            continue;
                        }
                        None => {
                            self.sammler.melde(unlesbar())?;
                            continue;
                        }
                    };
                    let Ok(kastengroesse) = Kastengroesse::neu(groesse, von, bis) else {
                        self.sammler.melde(unlesbar())?;
                        continue;
                    };
                    if self.spaltengroesse(
                        paar.name,
                        groesse,
                        Fragewort::Streuung,
                        None,
                        Some((von, bis)),
                    ) {
                        continue;
                    }
                    if a.streuung.iter().any(|(k, _)| k.groesse() == groesse) {
                        self.hindert(
                            paar.name,
                            Fragehindernis::Doppelt {
                                name: paar.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    a.streuung.push((kastengroesse, paar.name));
                    self.eintrag(
                        Frageinhalt::Streuung(kastengroesse),
                        paar.ganz,
                        paar.name,
                        Some(paar.wert),
                    );
                }
            }
            Fragezeile::Konstant(namen) => {
                for name in namen {
                    if self.modell.groesse_id(name).is_none()
                        && let Some(tabelle) = self.modell.auswahl_id(name)
                    {
                        if a.feste_tabellen.iter().any(|(t, _)| *t == tabelle) {
                            self.hindert(
                                name,
                                Fragehindernis::Doppelt {
                                    name: name.to_owned(),
                                },
                            );
                        } else {
                            a.feste_tabellen.push((tabelle, name));
                            self.eintrag(Frageinhalt::KonstanteTabelle(tabelle), name, name, None);
                        }
                        continue;
                    }
                    let Some(groesse) = self.groesse(name) else {
                        continue;
                    };
                    if a.konstanten.iter().any(|(g, _)| *g == groesse) {
                        self.hindert(
                            name,
                            Fragehindernis::Doppelt {
                                name: name.to_owned(),
                            },
                        );
                        continue;
                    }
                    a.konstanten.push((groesse, name));
                    self.eintrag(Frageinhalt::Konstant(groesse), name, name, None);
                }
            }
            Fragezeile::Optimiere(freie) => {
                if a.erste_optimiere.is_none() {
                    a.erste_optimiere = Some(zeile.wort);
                }
                for frei in freie {
                    let unlesbar = || {
                        roh(
                            frei.ganz,
                            FragenFehler::SuchbereichUnlesbar {
                                text: frei.ganz.to_owned(),
                            },
                        )
                    };
                    if frei.name.is_empty() {
                        self.sammler.melde(unlesbar())?;
                        continue;
                    }
                    match self.achse(&frei, Fragewort::Optimiere, unlesbar(), &a.wahlen)? {
                        Achsenlesung::Stetig => {}
                        Achsenlesung::Erledigt => continue,
                        Achsenlesung::Achse(achse) => {
                            self.nimm_achse(a, achse, &frei, false);
                            continue;
                        }
                    }
                    let Some(groesse) = self.groesse(frei.name) else {
                        continue;
                    };
                    let suchbereich = match (frei.bereich, self.groesse_zu(groesse)) {
                        (None, _) => None,
                        (Some(_), None) => continue,
                        (Some(text), Some(g)) => match wertangabe::lies_spanne(text, &g) {
                            Some(Ok((von, bis))) => {
                                let Ok(bereich) = Suchbereich::neu(von, bis) else {
                                    self.sammler.melde(unlesbar())?;
                                    continue;
                                };
                                Some(bereich)
                            }
                            Some(Err(fehler)) => {
                                self.melde_wertfehler(frei.name, text, fehler, unlesbar())?;
                                continue;
                            }
                            None => {
                                self.sammler.melde(unlesbar())?;
                                continue;
                            }
                        },
                    };
                    if self.spaltengroesse(frei.name, groesse, Fragewort::Optimiere, None, None) {
                        continue;
                    }
                    if a.variiert.iter().any(|(v, _)| v.groesse == groesse) {
                        self.hindert(
                            frei.name,
                            Fragehindernis::Doppelt {
                                name: frei.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    let variiert = Variiert {
                        groesse,
                        suchbereich,
                    };
                    a.variiert.push((variiert, frei.name));
                    self.eintrag(
                        Frageinhalt::Optimiert(variiert),
                        frei.ganz,
                        frei.name,
                        frei.bereich,
                    );
                }
            }
            Fragezeile::Auslegungsfall { name, werte } => {
                if a.erster_auslegungsfall.is_none() {
                    a.erster_auslegungsfall = Some(zeile.wort);
                }
                let arbeitspunkt = gefaltet(name) == ARBEITSPUNKT;
                if arbeitspunkt {
                    self.hindert(
                        name,
                        Fragehindernis::AuslegungsfallArbeitspunkt {
                            name: name.to_owned(),
                        },
                    );
                }
                // Zeilen desselben Namens hängen sich aneinander.
                let platz = a
                    .auslegungsfaelle
                    .iter()
                    .position(|l| gefaltet(&l.name) == gefaltet(name))
                    .unwrap_or(a.auslegungsfaelle.len());
                let mut gelesen: Vec<(GroesseId, f64)> = a
                    .auslegungsfaelle
                    .get(platz)
                    .map(|l| l.werte.clone())
                    .unwrap_or_default();
                for paar in werte {
                    let Some((groesse, wert)) = self.wertpaar(&paar)? else {
                        continue;
                    };
                    if gelesen.iter().any(|(g, _)| *g == groesse) {
                        self.hindert(
                            paar.name,
                            Fragehindernis::Doppelt {
                                name: paar.name.to_owned(),
                            },
                        );
                        continue;
                    }
                    gelesen.push((groesse, wert));
                    if !arbeitspunkt {
                        self.eintrag(
                            Frageinhalt::Auslegungsfallwert {
                                auslegungsfall: platz,
                                groesse,
                                wert,
                            },
                            paar.ganz,
                            paar.name,
                            Some(paar.wert),
                        );
                    }
                }
                if arbeitspunkt {
                    return Ok(());
                }
                match a.auslegungsfaelle.get_mut(platz) {
                    Some(auslegungsfall) => auslegungsfall.werte = gelesen,
                    None => a.auslegungsfaelle.push(Auslegungsfall::neu(name, gelesen)),
                }
            }
        }
        Ok(())
    }

    /// Prüft die Angaben zu Größen, die eine Tabelle in manchen Zeilen frei lässt. Wählt die
    /// Frage eine Zeile fest und lässt sie die Größe frei, gilt die Angabe, wenn ihr Wert in
    /// den Grenzen der Zelle liegt (sonst [`Fragehindernis::ZelleAusserhalb`]). Setzt die
    /// Zeile die Größe, ist die Angabe doppelt ([`Fragehindernis::Spaltengroesse`]). Über
    /// eine Tabelle unter `range` oder `optimize` gilt die Angabe für die Zeilen, die frei
    /// lassen; ohne gewählte Zeile und ohne solche Achse ist es ebenfalls
    /// [`Fragehindernis::Spaltengroesse`].
    fn freie_zellen_pruefen(&mut self, a: &Angaben<'a>) {
        let freie = std::mem::take(&mut self.freie);
        for frei in &freie {
            let Some((tabelle, art)) = self.modell.spalte_von(frei.groesse) else {
                continue;
            };
            let wahl = a
                .wahlen
                .iter()
                .find(|(t, _)| *t == tabelle)
                .map(|(_, z)| *z);
            let ueber_achse = a
                .bereichsachsen
                .iter()
                .chain(&a.suchachsen)
                .any(|(achse, _)| achse.art() == Achsenart::Tabelle(tabelle));
            let zeilenname = |zeile: usize| {
                self.modell
                    .auswahl(tabelle)
                    .and_then(|x| x.zeilen().get(zeile).cloned())
                    .unwrap_or_default()
            };
            match wahl.map(|z| (z, self.modell.zelle_frei(frei.groesse, z).cloned())) {
                Some((nummer, Some(zelle))) => {
                    // Eine Spanne unter `range` liegt innen, wenn beide Enden in der Zelle
                    // liegen; für eine Reihe zählt jeder Wert.
                    let ausserhalb = frei
                        .spanne
                        .is_some_and(|(von, bis)| !(zelle.laesst(von) && zelle.laesst(bis)));
                    if ausserhalb {
                        let zelle_text = self
                            .modell
                            .schreibe_zelle(frei.groesse, nummer)
                            .unwrap_or_default();
                        self.hindert_an(
                            frei.stelle,
                            Fragehindernis::ZelleAusserhalb {
                                name: frei.name.clone(),
                                tabelle: self.modell.auswahlname_oder_kennung(tabelle),
                                zeile: zeilenname(nummer),
                                zelle: zelle_text,
                            },
                        );
                    }
                }
                None if ueber_achse => {}
                _ => {
                    let formel = art == crate::Zellenart::Formel;
                    if formel && frei.wort == Fragewort::Bekannt {
                        continue;
                    }
                    let zeilen = match (frei.wort, frei.spanne) {
                        (Fragewort::Bekannt, Some((w, _))) => self
                            .modell
                            .zeilen_mit_wert(frei.groesse, w)
                            .into_iter()
                            .map(zeilenname)
                            .collect(),
                        _ => Vec::new(),
                    };
                    let tabellenname = self.modell.auswahlname_oder_kennung(tabelle);
                    self.hindert_an(
                        frei.stelle,
                        Fragehindernis::Spaltengroesse {
                            name: frei.name.clone(),
                            tabelle: tabellenname,
                            wort: frei.wort,
                            formel,
                            zeilen,
                        },
                    );
                }
            }
        }
    }

    /// Was die diskreten Achsen den übrigen Angaben widersprechen.
    fn achsenwidersprueche(&mut self, a: &Angaben<'a>) {
        let unter = |achse: &DiskreteAchse, wort: Fragewort| -> bool {
            match (achse.art(), wort) {
                (Achsenart::Tabelle(t), Fragewort::Bekannt) => {
                    a.wahlen.iter().any(|(w, _)| *w == t)
                }
                (Achsenart::Groesse(g), Fragewort::Bekannt) => {
                    a.bekannt.iter().any(|(b, _)| *b == g)
                }
                (Achsenart::Groesse(g), Fragewort::Gesucht) => {
                    a.gesucht.iter().any(|(b, _)| *b == g)
                }
                (art, Fragewort::Optimiere) => a.suchachsen.iter().any(|(b, _)| b.art() == art),
                _ => false,
            }
        };
        for (achse, name) in &a.bereichsachsen {
            for wort in [Fragewort::Bekannt, Fragewort::Gesucht, Fragewort::Optimiere] {
                if unter(achse, wort) {
                    self.hindert(
                        name,
                        Fragehindernis::AchseZweimal {
                            name: (*name).to_owned(),
                            wort,
                        },
                    );
                }
            }
        }
        for (achse, name) in &a.suchachsen {
            for wort in [Fragewort::Bekannt, Fragewort::Gesucht] {
                if unter(achse, wort) {
                    self.hindert(
                        name,
                        Fragehindernis::AchseZweimal {
                            name: (*name).to_owned(),
                            wort,
                        },
                    );
                }
            }
        }
        if !a.bereichsachsen.is_empty() {
            for (_, name) in &a.bereiche {
                self.hindert(
                    name,
                    Fragehindernis::BereichGemischt {
                        name: (*name).to_owned(),
                    },
                );
            }
        }
    }

    /// Was die Angaben einander widersprechen.
    #[expect(
        clippy::too_many_lines,
        reason = "eine Prüfung je Paar von Wörtern der Frage"
    )]
    fn widersprueche(&mut self, a: &Angaben<'a>) {
        for (groesse, name) in &a.gesucht {
            if a.bekannt.iter().any(|(g, _)| g == groesse) {
                self.hindert(
                    name,
                    Fragehindernis::BekanntUndGesucht {
                        name: (*name).to_owned(),
                    },
                );
            }
        }
        for (kastengroesse, name) in &a.bereiche {
            let groesse = kastengroesse.groesse();
            if a.bekannt.iter().any(|(g, _)| *g == groesse) {
                self.hindert(
                    name,
                    Fragehindernis::BekanntUndBereich {
                        name: (*name).to_owned(),
                    },
                );
            }
            if a.gesucht.iter().any(|(g, _)| *g == groesse) {
                self.hindert(
                    name,
                    Fragehindernis::BekanntUndGesucht {
                        name: (*name).to_owned(),
                    },
                );
            }
        }
        self.achsenwidersprueche(a);
        for (groesse, name) in &a.konstanten {
            if a.bekannt.iter().all(|(g, _)| g != groesse) {
                self.hindert(
                    name,
                    Fragehindernis::KonstantOhneWert {
                        name: (*name).to_owned(),
                    },
                );
            }
        }
        for (kastengroesse, name) in &a.streuung {
            let groesse = kastengroesse.groesse();
            let wort = if a.bereiche.iter().any(|(k, _)| k.groesse() == groesse) {
                Some(Fragewort::Bereich)
            } else if a.gesucht.iter().any(|(g, _)| *g == groesse) {
                Some(Fragewort::Gesucht)
            } else if a.konstanten.iter().any(|(g, _)| *g == groesse) {
                Some(Fragewort::Konstant)
            } else {
                None
            };
            if let Some(wort) = wort {
                self.hindert(
                    name,
                    Fragehindernis::StreuungWiderspruch {
                        name: (*name).to_owned(),
                        wort,
                    },
                );
            }
        }
        if let Some(stueck) = a.erster_bereich {
            let wort = if a.ziel_gesehen {
                Some(Fragewort::Ziel)
            } else if a.erste_optimiere.is_some() {
                Some(Fragewort::Optimiere)
            } else if a.erster_auslegungsfall.is_some() {
                Some(Fragewort::Auslegungsfall)
            } else {
                None
            };
            if let Some(wort) = wort {
                self.hindert(stueck, Fragehindernis::BereichMitBestem { wort });
            }
        }
        for (variiert, name) in &a.variiert {
            if a.gesucht.iter().any(|(g, _)| *g == variiert.groesse) {
                self.hindert(
                    name,
                    Fragehindernis::OptimiertUndGesucht {
                        name: (*name).to_owned(),
                    },
                );
            }
        }
        match &a.ziel {
            Some((ziel, name)) => {
                if a.gesucht.iter().all(|(g, _)| *g != ziel.groesse) {
                    self.hindert(
                        name,
                        Fragehindernis::ZielNichtGesucht {
                            name: (*name).to_owned(),
                        },
                    );
                }
            }
            // Ein Ziel mit Hindernis ist schon vermerkt.
            None if a.ziel_gesehen => {}
            // Nur diskrete Achsen unter `optimize`: ohne Ziel die erste passende Kombination.
            None => {
                let ohne_achsen = a.suchachsen.is_empty();
                for (stueck, wort) in [
                    (
                        a.erste_optimiere
                            .filter(|_| ohne_achsen || !a.variiert.is_empty()),
                        Fragewort::Optimiere,
                    ),
                    (
                        a.erster_auslegungsfall.filter(|_| ohne_achsen),
                        Fragewort::Auslegungsfall,
                    ),
                ] {
                    if let Some(stueck) = stueck {
                        self.hindert(stueck, Fragehindernis::OhneZiel { wort });
                    }
                }
            }
        }
    }
}

/// Liest eine Frage. `None`, wenn sie einen Lesefehler hat.
#[expect(
    clippy::too_many_lines,
    reason = "drei Durchgänge über die Zeilen der Frage"
)]
fn lies_frage(
    roh_frage: &RohFrage<'_>,
    name: &str,
    beschreibung: Option<Beschreibung>,
    modell: &Modell,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Option<GespeicherteFrage>, Abbruch> {
    let vorher = sammler.anzahl();
    // Die Zeilen nach ihrem Wort; ein Kopf nimmt seine Zeilen mit.
    let mut zeilen: Vec<(&Zeile<'_>, Fragezeile<'_>, &[Zeile<'_>])> = Vec::new();
    let mut naechste = 0;
    while let Some(zeile) = roh_frage.zeilen.get(naechste) {
        naechste += 1;
        let Some(wort) = Fragewort::von(zeile.wort) else {
            let ursache = if Fallzeile::von(zeile.wort).is_some() {
                LeseUrsache::FallzeileOhneBlock {
                    wort: zeile.wort.to_owned(),
                }
            } else if ist_stuetzpunkt(zeile.wort) {
                LeseUrsache::StuetzpunktOhneKennlinie {
                    text: zeile.ganz.to_owned(),
                }
            } else {
                FragenFehler::UnbekanntesWort {
                    wort: zeile.wort.to_owned(),
                }
                .into()
            };
            let stueck = if ist_stuetzpunkt(zeile.wort) {
                zeile.ganz
            } else {
                zeile.wort
            };
            sammler.melde(roh(stueck, ursache))?;
            continue;
        };
        let anfang = naechste;
        while roh_frage
            .zeilen
            .get(naechste)
            .is_some_and(|z| wort.nimmt(z.wort))
        {
            naechste += 1;
        }
        let darunter = roh_frage.zeilen.get(anfang..naechste).unwrap_or_default();
        match zerlege_zeile(wort, zeile.rest) {
            Ok(gelesen) => zeilen.push((zeile, gelesen, darunter)),
            Err(fehler) => sammler.melde(fehler)?,
        }
    }
    let mut bau = Bau {
        modell,
        sammler,
        frage: name.to_owned(),
        eintraege: Vec::new(),
        hindernisse: Vec::new(),
        bloecke: Vec::new(),
        zusatzgruppen: Vec::new(),
        freie: Vec::new(),
    };
    // Erst die Zusatzblöcke, dann der Rest: Die Reihenfolge der Zeilen ist frei.
    for (zeile, gelesen, darunter) in &zeilen {
        let name_im_kopf = zeile
            .rest
            .split_once(':')
            .map_or(zeile.rest, |(n, _)| n)
            .trim();
        match gelesen {
            Fragezeile::Block(_) if zeile.ist_gruppenkopf() => {
                bau.zusatzgruppe(zeile, name_im_kopf)?;
            }
            Fragezeile::Block(text) => bau.zusatzblock(text, zeile, name_im_kopf)?,
            Fragezeile::Tabelle(_) => {
                let mut text = zeile.ganz.to_owned();
                for z in *darunter {
                    text.push('\n');
                    text.push_str(z.ganz);
                }
                bau.zusatzblock(&text, zeile, name_im_kopf)?;
            }
            _ => {}
        }
    }
    let mut angaben = Angaben::default();
    for (zeile, gelesen, _) in zeilen {
        bau.angabe(zeile, gelesen, &mut angaben)?;
    }
    bau.widersprueche(&angaben);
    bau.freie_zellen_pruefen(&angaben);
    for (variiert, _) in &mut angaben.variiert {
        *variiert = in_zeilengrenzen(modell, &angaben.wahlen, *variiert);
    }
    let Bau {
        sammler,
        mut eintraege,
        mut hindernisse,
        bloecke,
        ..
    } = bau;
    // Eine optimierte Größe ist bekannt, auch ohne Wert: Sie startet dann aus dem Raster.
    let mut bekannt: Vec<GroesseId> = angaben.bekannt.iter().map(|(g, _)| *g).collect();
    if angaben.ziel.is_some() {
        for (variiert, _) in &angaben.variiert {
            if !bekannt.contains(&variiert.groesse) {
                bekannt.push(variiert.groesse);
            }
        }
    }
    // Eine Größe mit Bereich ist bekannt; ihren Wert gibt die Belegung. Ebenso eine
    // Größe als diskrete Achse.
    for (kastengroesse, _) in &angaben.bereiche {
        if !bekannt.contains(&kastengroesse.groesse()) {
            bekannt.push(kastengroesse.groesse());
        }
    }
    for (achse, _) in angaben.bereichsachsen.iter().chain(&angaben.suchachsen) {
        if let Achsenart::Groesse(g) = achse.art()
            && !bekannt.contains(&g)
        {
            bekannt.push(g);
        }
    }
    let gesucht = angaben.gesucht.iter().map(|(g, _)| *g).collect();
    let frage = Frage::neu(bekannt, gesucht);
    let frage = match frage.mit_zusatzbloecken(bloecke) {
        Ok(frage) => frage,
        Err(fehler) => {
            sammler.melde(roh(
                roh_frage.kopf.wort,
                FragenFehler::Zusatz(Box::new(fehler)),
            ))?;
            return Ok(None);
        }
    };
    let mut frage = frage
        .mit_nachweisen(angaben.nachweise)
        .mit_streuung(angaben.streuung.iter().map(|(k, _)| *k))
        .mit_festen_tabellen(angaben.feste_tabellen.iter().map(|(t, _)| *t));
    let start = angaben.start.and_then(|platz| modell.punkte().get(platz));
    let mut belegung = start.map_or_else(Belegung::neu, Belegung::aus_punkt);
    if let Some(punkt) = start {
        frage = frage.mit_bezug(punkt);
    }
    for (groesse, wert) in &angaben.bekannt {
        belegung.setze(*groesse, *wert);
    }
    for (kastengroesse, _) in &angaben.bereiche {
        let g = kastengroesse.groesse();
        let groesse = modell.groesse(g);
        let wert = wert_im_bereich(groesse, *kastengroesse, belegung.wert(g));
        belegung.setze(g, wert);
    }
    for (auswahl, zeile) in &angaben.wahlen {
        belegung.waehle(*auswahl, *zeile);
    }
    // Eine Achse steht am Arbeitspunkt auf dem Wert des Startpunkts, wenn er zu ihr gehört,
    // sonst auf ihrem ersten.
    for (achse, _) in angaben.bereichsachsen.iter().chain(&angaben.suchachsen) {
        let jetzt = match achse.art() {
            Achsenart::Tabelle(t) => belegung.wahl(t).map(Achswert::Zeile),
            Achsenart::Groesse(g) => belegung.wert(g).map(Achswert::Wert),
        };
        let wert = jetzt
            .filter(|w| achse.stelle(*w).is_some())
            .or_else(|| achse.wert(0));
        match (achse.art(), wert) {
            (Achsenart::Tabelle(t), Some(Achswert::Zeile(z))) => belegung.waehle(t, z),
            (Achsenart::Groesse(g), Some(Achswert::Wert(x))) => belegung.setze(g, x),
            _ => {}
        }
    }
    // Die Wahlen stehen fest: Fälle anderer Zeilen gehören nicht zur Frage.
    frage = frage.mit_festen_wahlen(belegung.wahlen());
    if let Some(spanne) = &angaben.spanne {
        frage = match frage.mit_spanne(spanne, &mut belegung) {
            Ok(frage) => frage,
            Err(fehler) => {
                sammler.melde(roh(
                    roh_frage.kopf.wort,
                    FragenFehler::Zusatz(Box::new(fehler)),
                ))?;
                return Ok(None);
            }
        };
    }
    if sammler.anzahl() > vorher {
        return Ok(None);
    }
    eintraege.sort_by_key(|e| e.stelle);
    hindernisse.sort_by_key(|h| h.stelle);
    Ok(Some(GespeicherteFrage {
        name: name.to_owned(),
        beschreibung,
        fundort: Fundort {
            name: sammler.karten.stelle(name),
            zeilen: Spanne {
                erste: roh_frage.kopf.nummer,
                letzte: roh_frage.ende.max(roh_frage.kopf.nummer),
            },
            teile: Box::default(),
        },
        eintraege,
        hindernisse,
        stellung: Fragestellung {
            frage,
            belegung,
            ziel: angaben.ziel.map(|(z, _)| z),
            variiert: angaben.variiert.iter().map(|(v, _)| *v).collect(),
            auslegungsfaelle: angaben.auslegungsfaelle,
            bereiche: angaben.bereiche.iter().map(|(k, _)| *k).collect(),
            konstanten: angaben.konstanten.iter().map(|(g, _)| *g).collect(),
            spanne: angaben.spanne,
            bereichsachsen: angaben.bereichsachsen.into_iter().map(|(a, _)| a).collect(),
            suchachsen: angaben.suchachsen.into_iter().map(|(a, _)| a).collect(),
        },
    }))
}

/// Der Suchbereich einer optimierten Größe in der gewählten Zeile ihrer Tabelle: Lässt die
/// Zelle der Zeile die Größe frei mit Grenzen (`12..40`), sucht die Frage nur dort, eingeengt
/// um einen Suchbereich der Frage. Ohne gewählte freie Zeile bleibt `variiert`, wie es ist.
pub(crate) fn in_zeilengrenzen(
    modell: &Modell,
    wahlen: &[(AuswahlId, usize)],
    variiert: Variiert,
) -> Variiert {
    let Some((tabelle, _)) = modell.spalte_von(variiert.groesse) else {
        return variiert;
    };
    let Some(zelle) = wahlen
        .iter()
        .find(|(t, _)| *t == tabelle)
        .and_then(|(_, z)| modell.zelle_frei(variiert.groesse, *z))
    else {
        return variiert;
    };
    let bereich = modell.groesse(variiert.groesse).and_then(Groesse::bereich);
    let schon = variiert.suchbereich;
    let untere = [
        zelle.von,
        schon.map(|s| s.untere()),
        zelle.von.and(bereich.and_then(|b| b.untere())),
    ]
    .into_iter()
    .flatten()
    .reduce(f64::max)
    .or_else(|| bereich.and_then(|b| b.untere()));
    let obere = [zelle.bis, schon.map(|s| s.obere())]
        .into_iter()
        .flatten()
        .reduce(f64::min)
        .or_else(|| bereich.and_then(|b| b.obere()));
    let suchbereich = match (untere, obere) {
        (Some(u), Some(o)) => Suchbereich::neu(u, o).ok().or(schon),
        _ => schon,
    };
    Variiert {
        groesse: variiert.groesse,
        suchbereich,
    }
}

/// Der Wert, den die Belegung einer Größe mit Bereich gibt: der Wert des Startpunkts, wenn
/// er in der Spanne liegt, sonst ihre Mitte; für eine diskrete Größe der erlaubte Wert
/// daneben.
fn wert_im_bereich(groesse: Option<&Groesse>, spanne: Kastengroesse, start: Option<f64>) -> f64 {
    let (von, bis) = (spanne.von(), spanne.bis());
    let wert = start
        .filter(|w| (von..=bis).contains(w))
        .unwrap_or(von + (bis - von) / 2.0);
    let Some(groesse) = groesse else {
        return wert;
    };
    let (darunter, darueber) = groesse.wertemenge().nachbarn(wert, groesse.bereich());
    [darunter, darueber]
        .into_iter()
        .flatten()
        .find(|w| (von..=bis).contains(w))
        .unwrap_or(wert)
}

/// Liest die Fragen der obersten Ebene gegen das fertige Modell. Mit `hinweise` gehen die
/// Hindernisse auch an den Sammler (ohne: Die Ebene hat eigene Fehler, Elemente können
/// deshalb fehlen; die Hindernisse stehen dann nur an der Frage).
pub(crate) fn lies_fragen(
    fragen: &[RohFrage<'_>],
    modell: &Modell,
    hinweise: bool,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Vec<GespeicherteFrage>, Abbruch> {
    let mut gelesen: Vec<GespeicherteFrage> = Vec::with_capacity(fragen.len());
    let mut namen: Vec<String> = Vec::with_capacity(fragen.len());
    for roh_frage in fragen {
        let (name, beschreibung) = match lies_kopf(roh_frage.kopf.rest) {
            Ok(kopf) => kopf,
            Err(fehler) => {
                let stueck = if fehler.stueck.is_empty() {
                    roh_frage.kopf.ganz
                } else {
                    fehler.stueck
                };
                sammler.melde(roh(stueck, fehler.ursache))?;
                continue;
            }
        };
        let gemeint = gefaltet(name).into_owned();
        if namen.contains(&gemeint) {
            sammler.melde(roh(
                name,
                FragenFehler::Doppelt {
                    name: name.to_owned(),
                },
            ))?;
            continue;
        }
        namen.push(gemeint);
        if roh_frage.kaputt {
            continue;
        }
        let Some(frage) = lies_frage(roh_frage, name, beschreibung, modell, sammler)? else {
            continue;
        };
        if hinweise {
            for hinweis in &frage.hindernisse {
                sammler.hinweis(hinweis.clone());
            }
        }
        gelesen.push(frage);
    }
    Ok(gelesen)
}

/// Eine Frage als Entwurf: Namen und Werte als Text, wie sie im Abschnitt stehen (sollen).
/// Das sind dieselben Angaben, die sonst die Adresse der App trägt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Frageentwurf {
    /// Name der Frage.
    pub name: String,
    /// Beschreibung hinter dem Namen (auch je Sprache).
    pub beschreibung: Option<Beschreibung>,
    /// Bekannte Größen (Name oder Pfad) mit ihrem Wert als Text, so wie er im Text stehen
    /// soll (`50e3` bleibt `50e3`).
    pub bekannt: Vec<(String, String)>,
    /// Die Spanne der geteilten Laufgröße (`span Time = von..bis`): Laufgröße und Grenzen
    /// als Text; ohne sie ist die Frage stationär.
    pub spanne: Option<(String, (String, String))>,
    /// Bekannte Größen, die eine Spanne durchlaufen (`range`), wahlweise mit der Spanne
    /// als Text (von, bis); ohne Spanne gilt der Bereich der Größe im Modell.
    pub bereiche: Vec<(String, Option<(String, String)>)>,
    /// Bekannte Größen, die um ihren Wert streuen (`uncertain`), mit der Spanne als Text
    /// (von, bis).
    pub streuungen: Vec<(String, (String, String))>,
    /// Bekannte Größen, die in der Frage fest bleiben (`fixed`).
    pub konstanten: Vec<String>,
    /// Gesuchte Größen.
    pub gesucht: Vec<String>,
    /// Ungleichungen des Modells oder dieser Frage, die als Nachweise gelten.
    pub nachweise: Vec<String>,
    /// Der Startpunkt.
    pub start: Option<String>,
    /// Gewählte Zeilen: Auswahl und Zeile, die Zeile ohne Anführungszeichen
    /// ([`crate::zeilenname`]).
    pub wahlen: Vec<(String, String)>,
    /// Zusatzblöcke wie in der Adresse: `Name: Formel` für eine Zeile `block`, oder der
    /// ganze Text eines Fallblocks, einer Stufentabelle oder einer Kennlinie mit
    /// Schlüsselwort und den Zeilen darunter.
    pub zusatzbloecke: Vec<String>,
    /// Das Ziel: Größe und Richtung.
    pub ziel: Option<(String, Zielrichtung)>,
    /// Optimierte Größen, wahlweise mit Suchbereich als Text (untere, obere Grenze); auch
    /// Tabellen und Größen mit Wertemenge als diskrete Achsen.
    pub optimiert: Vec<(String, Option<(String, String)>)>,
    /// Teilmengen der Tabellen unter `range`: Tabelle (wie in [`Frageentwurf::bereiche`])
    /// und ihre Zeilen ohne Anführungszeichen. Eine Tabelle ohne Eintrag hier läuft über
    /// alle Zeilen.
    pub bereichszeilen: Vec<(String, Vec<String>)>,
    /// Teilmengen der Tabellen unter `optimize` wie [`Frageentwurf::bereichszeilen`].
    pub suchzeilen: Vec<(String, Vec<String>)>,
    /// Weitere Auslegungsfälle: Name und abweichende Werte.
    pub auslegungsfaelle: Vec<(String, Vec<(String, String)>)>,
}

/// Ob ein Zusatzblock als Text mit einem Kopf `cases`, `steps` oder `curve` beginnt.
fn tabellenwort(text: &str) -> Option<Fragewort> {
    Fragewort::von(erstes_wort(text).0).filter(|w| {
        matches!(
            w,
            Fragewort::Faelle | Fragewort::Stufen | Fragewort::Kennlinie
        )
    })
}

/// Eine Zeile eines Entwurfs: ihr Wort, der Rest und die Zeilen darunter.
type Entwurfszeile = (Fragewort, String, Vec<String>);

/// Hängt eine Liste als Zeilen des Worts an; eine lange Liste verteilt sich auf mehrere
/// Zeilen, jede mit `vorspann` vor ihren Gliedern. Ohne Glied keine Zeile.
fn haenge_liste(
    zeilen: &mut Vec<Entwurfszeile>,
    wort: Fragewort,
    vorspann: &str,
    glieder: Vec<String>,
) {
    let mut zeile = String::new();
    for glied in glieder {
        if !zeile.is_empty() && zeile.len() + glied.len() > ZEILENLAENGE {
            zeilen.push((wort, format!("{vorspann}{zeile}"), Vec::new()));
            zeile.clear();
        }
        if !zeile.is_empty() {
            zeile.push_str(", ");
        }
        zeile.push_str(&glied);
    }
    if !zeile.is_empty() {
        zeilen.push((wort, format!("{vorspann}{zeile}"), Vec::new()));
    }
}

/// Glieder einer Zeile `range` oder `optimize`: Nach einer Teilmenge von Zeilen beginnt
/// eine neue Zeile, damit das nächste Glied nicht als weitere Zeile gelesen wird.
fn haenge_achsen(zeilen: &mut Vec<Entwurfszeile>, wort: Fragewort, glieder: Vec<(String, bool)>) {
    let mut stueck: Vec<String> = Vec::new();
    for (glied, teilmenge) in glieder {
        stueck.push(glied);
        if teilmenge {
            haenge_liste(zeilen, wort, "", std::mem::take(&mut stueck));
        }
    }
    haenge_liste(zeilen, wort, "", stueck);
}

/// Ein Glied einer Zeile `range` oder `optimize` (`trenner` vor einer Spanne), mit der
/// Angabe, ob es eine Teilmenge von Zeilen ist.
fn achsenglied(
    name: &str,
    spanne: Option<&(String, String)>,
    zeilen: &[(String, Vec<String>)],
    trenner: &str,
) -> (String, bool) {
    let name = name.trim();
    if let Some((_, liste)) = zeilen
        .iter()
        .find(|(t, l)| t.trim() == name && !l.is_empty())
    {
        let liste: Vec<String> = liste.iter().map(|z| geschrieben(z).into_owned()).collect();
        return (format!("{name} = {}", liste.join(", ")), true);
    }
    match spanne {
        Some((von, bis)) => (
            format!("{name}{trenner}{}..{}", von.trim(), bis.trim()),
            false,
        ),
        None => (name.to_owned(), false),
    }
}

impl Frageentwurf {
    /// Fasst die Nachweise, die alle Ungleichungen einer Gruppe des Modells nennen
    /// ([`crate::gruppe`]), zu einem Eintrag mit dem Namen der Gruppe zusammen, an der
    /// Stelle des ersten; die übrigen bleiben einzeln (`Gruppe: Zeile`).
    pub fn nachweise_buendeln(&mut self, modell: &Modell) {
        for gruppe in modell.gruppen() {
            let ungleichungen: Vec<String> = gruppe
                .bloecke()
                .filter_map(|b| modell.block(b))
                .filter(|b| matches!(b.inhalt(), Inhalt::Ungleichung { .. }))
                .map(|b| gefaltet(b.name()).into_owned())
                .collect();
            if ungleichungen.is_empty() {
                continue;
            }
            let gewaehlt = |n: &String| ungleichungen.contains(&gefaltet(n.trim()).into_owned());
            let alle = ungleichungen.iter().all(|u| {
                self.nachweise
                    .iter()
                    .any(|n| gefaltet(n.trim()).as_ref() == u)
            });
            if !alle {
                continue;
            }
            let Some(erste) = self.nachweise.iter().position(gewaehlt) else {
                continue;
            };
            let mut platz = 0;
            self.nachweise.retain(|n| {
                let weg = gewaehlt(n);
                if weg && platz == erste {
                    // Der erste bleibt als Gruppe stehen.
                    platz += 1;
                    return true;
                }
                platz += 1;
                !weg
            });
            if let Some(n) = self.nachweise.get_mut(erste) {
                gruppe.name().clone_into(n);
            }
        }
    }

    /// Derselbe Entwurf mit jedem Wert als bloße Zahl in der Einheit seiner Größe
    /// ([`crate::wertangabe`]): `20[kN]` bei `S [N]` wird `20000`. Für die Oberfläche, die
    /// Werte in der Einheit der Größe zeigt. Ein Wert, der sich nicht lesen lässt (oder
    /// eine Größe, die es nicht gibt), bleibt, wie er ist.
    #[must_use]
    pub fn in_zahlen(&self, modell: &Modell) -> Self {
        let groesse = |name: &str| -> Option<Groesse> {
            let name = name.trim();
            modell
                .groesse_id(name)
                .and_then(|id| modell.groesse(id))
                .cloned()
        };
        // In der Einheit der Größe bleibt die Zahl, wie sie dasteht (`2.5e2[N]` wird
        // `2.5e2`); sonst die umgerechnete.
        let zahl_in = |g: &Groesse, w: &str| -> Option<String> {
            let x = wertangabe::lies_wert(w, g).ok()?;
            Some(match wertangabe::teile(w) {
                (z, Some(e)) if e == g.einheit().trim() => z.to_owned(),
                (z, None) => z.to_owned(),
                _ => x.to_string(),
            })
        };
        let zahl = |name: &str, w: &str| -> String {
            groesse(name)
                .and_then(|g| zahl_in(&g, w))
                .unwrap_or_else(|| w.to_owned())
        };
        let wert = |(name, w): &(String, String)| (name.clone(), zahl(name, w));
        let spanne = |(name, bereich): &(String, Option<(String, String)>)| {
            let neu = bereich.as_ref().map(|(von, bis)| {
                let gelesen = groesse(name).and_then(|g| {
                    wertangabe::lies_spanne(&format!("{von}..{bis}"), &g)?.ok()?;
                    // Eine Einheit nur am Ende gilt für beide Enden.
                    let gemeinsam = wertangabe::teile(bis).1.or(wertangabe::teile(von).1);
                    let ende = |w: &str| match (wertangabe::teile(w).1, gemeinsam) {
                        (None, Some(e)) => zahl_in(&g, &format!("{w}[{e}]")),
                        _ => zahl_in(&g, w),
                    };
                    Some((ende(von)?, ende(bis)?))
                });
                gelesen.unwrap_or_else(|| (von.clone(), bis.clone()))
            });
            (name.clone(), neu)
        };
        Self {
            bekannt: self.bekannt.iter().map(wert).collect(),
            bereiche: self.bereiche.iter().map(spanne).collect(),
            streuungen: self
                .streuungen
                .iter()
                .filter_map(|(name, s)| {
                    let (name, neu) = spanne(&(name.clone(), Some(s.clone())));
                    Some((name, neu?))
                })
                .collect(),
            optimiert: self.optimiert.iter().map(spanne).collect(),
            auslegungsfaelle: self
                .auslegungsfaelle
                .iter()
                .map(|(name, werte)| (name.clone(), werte.iter().map(wert).collect()))
                .collect(),
            ..self.clone()
        }
    }

    /// Alle Texte des Entwurfs, die in einer Zeile stehen müssen.
    pub(crate) fn einzeilige(&self) -> Vec<&str> {
        fn paare(liste: &[(String, String)]) -> impl Iterator<Item = &str> {
            liste.iter().flat_map(|(a, b)| [a.as_str(), b.as_str()])
        }
        let mut texte: Vec<&str> = vec![self.name.as_str()];
        texte.extend(
            self.beschreibung
                .iter()
                .flat_map(|b| b.texte().map(|(_, t)| t)),
        );
        if let Some((lauf, (von, bis))) = &self.spanne {
            texte.extend([lauf.as_str(), von, bis]);
        }
        texte.extend(paare(&self.bekannt));
        for (groesse, bereich) in &self.bereiche {
            texte.push(groesse);
            if let Some((von, bis)) = bereich {
                texte.push(von);
                texte.push(bis);
            }
        }
        for (groesse, (von, bis)) in &self.streuungen {
            texte.extend([groesse.as_str(), von, bis]);
        }
        texte.extend(self.konstanten.iter().map(String::as_str));
        texte.extend(self.gesucht.iter().map(String::as_str));
        texte.extend(self.nachweise.iter().map(String::as_str));
        texte.extend(self.start.as_deref());
        texte.extend(paare(&self.wahlen));
        texte.extend(self.ziel.iter().map(|(g, _)| g.as_str()));
        for (groesse, bereich) in &self.optimiert {
            texte.push(groesse);
            if let Some((von, bis)) = bereich {
                texte.push(von);
                texte.push(bis);
            }
        }
        for (name, werte) in &self.auslegungsfaelle {
            texte.push(name);
            texte.extend(paare(werte));
        }
        for (tabelle, zeilen) in self.bereichszeilen.iter().chain(&self.suchzeilen) {
            texte.push(tabelle);
            texte.extend(zeilen.iter().map(String::as_str));
        }
        texte
    }

    /// Der kanonische Text des Abschnitts von `question` bis `end`, so wie der Formatierer
    /// ihn schreibt: die Wörter in einer Spalte, lange Listen auf mehrere Zeilen desselben
    /// Worts verteilt. Jede Zeile endet mit `zeilenende`.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "eine Liste je Wort der Frage")]
    pub fn text(&self, zeilenende: &str) -> String {
        let mut zeilen: Vec<Entwurfszeile> = Vec::new();
        let paar = |(name, wert): &(String, String)| format!("{} = {}", name.trim(), wert.trim());
        let namen = |liste: &[String]| liste.iter().map(|n| n.trim().to_owned()).collect();
        if let Some((lauf, (von, bis))) = &self.spanne {
            zeilen.push((
                Fragewort::Spanne,
                format!("{} = {}..{}", lauf.trim(), von.trim(), bis.trim()),
                Vec::new(),
            ));
        }
        // Die gewählten Zeilen stehen hinter den Werten unter demselben `known`.
        haenge_liste(
            &mut zeilen,
            Fragewort::Bekannt,
            "",
            self.bekannt
                .iter()
                .map(paar)
                .chain(
                    self.wahlen
                        .iter()
                        .map(|(name, zeile)| format!("{} = {}", name.trim(), geschrieben(zeile))),
                )
                .collect(),
        );
        haenge_achsen(
            &mut zeilen,
            Fragewort::Bereich,
            self.bereiche
                .iter()
                .map(|(g, b)| achsenglied(g, b.as_ref(), &self.bereichszeilen, " = "))
                .collect(),
        );
        haenge_liste(
            &mut zeilen,
            Fragewort::Konstant,
            "",
            namen(&self.konstanten),
        );
        haenge_liste(
            &mut zeilen,
            Fragewort::Streuung,
            "",
            self.streuungen
                .iter()
                .map(|(groesse, (von, bis))| {
                    format!("{} = {}..{}", groesse.trim(), von.trim(), bis.trim())
                })
                .collect(),
        );
        haenge_liste(&mut zeilen, Fragewort::Gesucht, "", namen(&self.gesucht));
        haenge_liste(
            &mut zeilen,
            Fragewort::Nachweise,
            "",
            namen(&self.nachweise),
        );
        if let Some(start) = &self.start {
            zeilen.push((Fragewort::Start, start.trim().to_owned(), Vec::new()));
        }
        for block in &self.zusatzbloecke {
            if let Some(wort) = tabellenwort(block) {
                let mut teile = block.lines().map(str::trim).filter(|z| !z.is_empty());
                let kopf = teile.next().map(|k| erstes_wort(k).1).unwrap_or_default();
                zeilen.push((wort, kopf.to_owned(), teile.map(str::to_owned).collect()));
            } else {
                let mut teile = block.lines().map(str::trim).filter(|z| !z.is_empty());
                let kopf = teile.next().unwrap_or_default().to_owned();
                zeilen.push((Fragewort::Block, kopf, teile.map(str::to_owned).collect()));
            }
        }
        if let Some((groesse, richtung)) = &self.ziel {
            zeilen.push((
                Fragewort::Ziel,
                format!("{} {}", groesse.trim(), richtungswort(*richtung)),
                Vec::new(),
            ));
        }
        haenge_achsen(
            &mut zeilen,
            Fragewort::Optimiere,
            self.optimiert
                .iter()
                .map(|(g, b)| achsenglied(g, b.as_ref(), &self.suchzeilen, " "))
                .collect(),
        );
        for (name, werte) in &self.auslegungsfaelle {
            let vorspann = format!("{}: ", name.trim());
            if werte.is_empty() {
                zeilen.push((
                    Fragewort::Auslegungsfall,
                    vorspann.trim_end().to_owned(),
                    Vec::new(),
                ));
            } else {
                haenge_liste(
                    &mut zeilen,
                    Fragewort::Auslegungsfall,
                    &vorspann,
                    werte.iter().map(paar).collect(),
                );
            }
        }
        let breite = zeilen
            .iter()
            .map(|(wort, _, _)| wort.wort().len())
            .max()
            .unwrap_or(0);
        let mut text = format!("{FRAGE} {}", self.name.trim());
        if let Some(beschreibung) = &self.beschreibung {
            text.push(' ');
            text.push_str(&beschreibung.geschrieben());
        }
        text.push_str(zeilenende);
        for (wort, rest, darunter) in zeilen {
            let zeile = format!("{EINRUECKUNG}{:<breite$} {rest}", wort.wort());
            text.push_str(zeile.trim_end());
            text.push_str(zeilenende);
            for zeile in darunter {
                text.push_str(EINRUECKUNG);
                text.push_str(EINRUECKUNG);
                text.push_str(&zeile);
                text.push_str(zeilenende);
            }
        }
        text.push_str("end");
        text.push_str(zeilenende);
        text
    }

    /// Der Entwurf aus dem Text eines Abschnitts (von `question` bis `end`, mit Kommentaren
    /// und Leerzeilen dazwischen). `None`, wenn sich der Kopf oder eine Zeile nicht
    /// zerlegen lässt. Gelesen wird ohne Modell: Ob es die Namen gibt, spielt keine Rolle.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Wort der Frage")]
    pub fn aus_text(text: &str) -> Option<Self> {
        let mut zeilen = text
            .lines()
            .map(crate::lesen::ohne_kommentar)
            .map(|z| (z.len() - z.trim_start().len(), z.trim()))
            .filter(|(_, z)| !z.is_empty())
            .peekable();
        let (wort, rest) = erstes_wort(zeilen.next()?.1);
        if wort != FRAGE {
            return None;
        }
        let (name, beschreibung) = lies_kopf(rest).ok()?;
        let mut entwurf = Self {
            name: name.to_owned(),
            beschreibung,
            ..Self::default()
        };
        let text_paare = |paare: Vec<Paar<'_>>| -> Vec<(String, String)> {
            paare
                .into_iter()
                .map(|p| (p.name.to_owned(), p.wert.to_owned()))
                .collect()
        };
        while let Some((einzug, zeile)) = zeilen.next() {
            let (wort, rest) = erstes_wort(zeile);
            if wort == "end" {
                break;
            }
            let wort = Fragewort::von(wort)?;
            match zerlege_zeile(wort, rest).ok()? {
                Fragezeile::Bekannt(paare) => {
                    // Ohne Modell: Ein Wert, der ein Zeilenname ist (ein Bezeichner oder
                    // Text in Anführungszeichen), wählt eine Zeile; Zahlen tragen Ziffern.
                    for p in paare {
                        if ist_wahlwert(p.wert) {
                            entwurf.wahlen.push((
                                p.name.to_owned(),
                                ohne_anfuehrungszeichen(p.wert).to_owned(),
                            ));
                        } else {
                            entwurf.bekannt.push((p.name.to_owned(), p.wert.to_owned()));
                        }
                    }
                }
                Fragezeile::Spanne(paare) => {
                    for p in paare {
                        let (von, bis) = p.wert.split_once("..")?;
                        entwurf.spanne = Some((
                            p.name.to_owned(),
                            (von.trim().to_owned(), bis.trim().to_owned()),
                        ));
                    }
                }
                Fragezeile::Gesucht(namen) => {
                    entwurf.gesucht.extend(namen.into_iter().map(str::to_owned));
                }
                Fragezeile::Konstant(namen) => {
                    entwurf
                        .konstanten
                        .extend(namen.into_iter().map(str::to_owned));
                }
                Fragezeile::Streuung(paare) => {
                    for p in paare {
                        let (von, bis) = p.wert.split_once("..")?;
                        entwurf.streuungen.push((
                            p.name.to_owned(),
                            (von.trim().to_owned(), bis.trim().to_owned()),
                        ));
                    }
                }
                Fragezeile::Nachweise(namen) => {
                    entwurf
                        .nachweise
                        .extend(namen.into_iter().map(str::to_owned));
                }
                Fragezeile::Start(name) => entwurf.start = Some(name.to_owned()),
                Fragezeile::Block(rest) => {
                    // Ein Gruppenkopf (`block Name:`) nimmt die tiefer eingerückten Zeilen mit.
                    let mut block = rest.to_owned();
                    if rest.trim_end().ends_with(':') {
                        while let Some((_, darunter)) = zeilen.next_if(|(e, _)| *e > einzug) {
                            block.push('\n');
                            block.push_str(darunter);
                        }
                    }
                    entwurf.zusatzbloecke.push(block);
                }
                Fragezeile::Tabelle(wort) => {
                    let mut block = format!("{} {rest}", wort.wort());
                    while let Some((_, darunter)) =
                        zeilen.next_if(|(_, z)| wort.nimmt(erstes_wort(z).0))
                    {
                        block.push('\n');
                        block.push_str(darunter);
                    }
                    entwurf.zusatzbloecke.push(block);
                }
                Fragezeile::Ziel { groesse, richtung } => {
                    entwurf.ziel = Some((groesse.to_owned(), zielrichtung(richtung)?));
                }
                Fragezeile::Bereich(freie) => {
                    for frei in freie {
                        let (name, bereich, zeilen) = entwurfsachse(&frei)?;
                        entwurf.bereiche.push((name.clone(), bereich));
                        if let Some(zeilen) = zeilen {
                            entwurf.bereichszeilen.push((name, zeilen));
                        }
                    }
                }
                Fragezeile::Optimiere(freie) => {
                    for frei in freie {
                        let (name, bereich, zeilen) = entwurfsachse(&frei)?;
                        entwurf.optimiert.push((name.clone(), bereich));
                        if let Some(zeilen) = zeilen {
                            entwurf.suchzeilen.push((name, zeilen));
                        }
                    }
                }
                Fragezeile::Auslegungsfall { name, werte } => {
                    let werte = text_paare(werte);
                    // Ein umbrochener Auslegungsfall: Die Zeilen desselben Namens hängen sich an.
                    match entwurf
                        .auslegungsfaelle
                        .iter_mut()
                        .find(|(n, _)| gefaltet(n) == gefaltet(name))
                    {
                        Some((_, bisher)) => bisher.extend(werte),
                        None => entwurf.auslegungsfaelle.push((name.to_owned(), werte)),
                    }
                }
            }
        }
        Some(entwurf)
    }
}

/// Name, Spanne und Teilmenge von Zeilen eines Eintrags unter `range` oder `optimize`
/// für den Entwurf; `None`, wenn die Spanne kein `..` hat.
type Entwurfsachse = (String, Option<(String, String)>, Option<Vec<String>>);

fn entwurfsachse(frei: &Frei<'_>) -> Option<Entwurfsachse> {
    let bereich = match frei.bereich {
        Some(text) => {
            let (von, bis) = text.split_once("..")?;
            Some((von.trim().to_owned(), bis.trim().to_owned()))
        }
        None => None,
    };
    let zeilen = (!frei.zeilen.is_empty()).then(|| {
        frei.zeilen
            .iter()
            .map(|z| ohne_anfuehrungszeichen(z).to_owned())
            .collect()
    });
    Some((frei.name.to_owned(), bereich, zeilen))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glieder_an_kommas_ausserhalb_von_klammern() {
        assert_eq!(glieder("a = max(1, 2), b=3,, "), ["a = max(1, 2)", "b=3"]);
        assert!(glieder("  ").is_empty());
    }

    #[test]
    fn zeilen_zerlegen() {
        let z = zerlege_zeile(Fragewort::Optimiere, "b 0.03..0.1, h").unwrap();
        let Fragezeile::Optimiere(freie) = z else {
            panic!("optimize")
        };
        assert_eq!(freie[0].name, "b");
        assert_eq!(freie[0].bereich, Some("0.03..0.1"));
        assert_eq!(freie[1].bereich, None);
        assert!(zerlege_zeile(Fragewort::Ziel, "vol kleiner").is_err());
        assert!(zerlege_zeile(Fragewort::Bekannt, "S 50e3").is_err());
        assert!(zerlege_zeile(Fragewort::Auslegungsfall, "schwer S = 1").is_err());
        assert!(zerlege_zeile(Fragewort::Start, "A, B").is_err());
    }

    #[test]
    fn kopf_mit_und_ohne_beschreibung() {
        assert_eq!(lies_kopf("A").unwrap(), ("A", None));
        assert_eq!(
            lies_kopf("A \"x # y\"").unwrap(),
            ("A", Some(Beschreibung::from("x # y")))
        );
        assert_eq!(
            lies_kopf("A\"x\"").unwrap(),
            ("A", Some(Beschreibung::from("x")))
        );
        assert_eq!(
            lies_kopf("A de \"x\" en \"y\"")
                .unwrap()
                .1
                .unwrap()
                .in_sprache(crate::mehrsprachig::Sprache::En),
            "y"
        );
        assert!(lies_kopf("A b").is_err());
        assert!(lies_kopf("A \"x").is_err());
        assert!(lies_kopf("").is_err());
    }
}
