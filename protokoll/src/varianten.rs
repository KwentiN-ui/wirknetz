//! Fragen über diskrete Achsen (V3): jede Kombination von Zeilen der Variantentabellen und
//! Werten von Größen mit Wertemenge, als Variantenliste.

use serde::{Deserialize, Serialize};

use crate::kennung::{AuswahlName, GroesseName, ZeilenName};
use crate::{Blockkennung, Frage, FrageFehler, Nachweiswert, Suchvorgabe, Verzeichnis};

/// Eine diskrete Achse der Frage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Achsenangabe {
    /// Zeilen einer Variantentabelle; leer heißt alle, in Tabellenreihenfolge, sonst diese
    /// in der angegebenen Reihenfolge.
    Tabelle {
        /// Die Tabelle.
        tabelle: AuswahlName,
        /// Die Teilmenge der Zeilen.
        zeilen: Vec<ZeilenName>,
    },
    /// Werte einer Größe mit Wertemenge (`integer`, `from …`) in einer Spanne; beide
    /// Grenzen leer heißt die ganze Menge im Bereich des Modells. Grenzen als Text wie
    /// eingegeben (Zahl in der Einheit der Größe, oder mit Einheit in Klammern).
    Groesse {
        /// Die Größe.
        groesse: GroesseName,
        /// Untere Grenze.
        von: String,
        /// Obere Grenze.
        bis: String,
    },
}

/// Anfrage: die Frage über diskrete Achsen. Ohne [`VariantenAnfrage::suche`] ist es eine
/// Frage über einen Bereich (`range`): je Kombination die gelöste Frage. Die Frage am
/// Arbeitspunkt braucht für jede Achse keinen eigenen Wert: Fehlt er, setzt der Dienst den
/// ersten Wert der Achse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VariantenAnfrage {
    /// Die Frage am Arbeitspunkt.
    pub frage: Frage,
    /// Die Achsen; die letzte läuft am schnellsten.
    pub achsen: Vec<Achsenangabe>,
    /// Die Suche nach dem Besten über die Achsen (`optimize`), mit Ziel (ohne: die erste
    /// passende Kombination), stetigen optimierten Größen und Auslegungsfällen.
    #[serde(default)]
    pub suche: Option<Suchvorgabe>,
}

/// Ein Wert auf einer Achse.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Achsenwert {
    /// Eine Zeile der Tabelle.
    Zeile(ZeilenName),
    /// Ein Wert der Größe, in ihrer Einheit.
    Wert(f64),
}

/// Eine Achse der Antwort mit ihren Werten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variantenachse {
    /// Name der Tabelle oder Größe.
    pub name: String,
    /// `true` für eine Tabelle.
    pub tabelle: bool,
    /// Die Werte in der Reihenfolge der Achse.
    pub werte: Vec<Achsenwert>,
    /// Je Wert einer Tabelle die Größen der Ebene, die eine Frage mit dieser Zeile
    /// zusätzlich kennen muss (`Kreis`: `d`), gleich lang wie [`Variantenachse::werte`];
    /// leer bei einer Größenachse.
    #[serde(default)]
    pub eingaben: Vec<Vec<GroesseName>>,
}

/// Ein Nachweis einer Kombination im maßgebenden Auslegungsfall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variantennachweis {
    /// Auslastung oder Abstand.
    pub wert: Nachweiswert,
    /// Der maßgebende Auslegungsfall, ab 0 (0 ist der Arbeitspunkt).
    pub auslegungsfall: usize,
    /// Verletzung ohne Einheit, positiv heißt verletzt (`ln` der Auslastung, sonst der
    /// Abstand bezogen auf die Seiten); `None`, wenn nicht bewertbar.
    pub verletzung: Option<f64>,
    /// Ob der Nachweis hält.
    pub haelt: bool,
    /// Ob er auch über dem Band der unsicheren Größen der Kombination hält (`uncertain`,
    /// streuende Zellen `210±5`): `Some(false)` heißt, er hält nur am Nennwert oder gar
    /// nicht; `None` ohne unsichere Größen.
    #[serde(default)]
    pub sicher: Option<bool>,
}

/// Was eine Kombination ergab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variantenergebnis {
    /// Werte der stetig optimierten Größen, in der Reihenfolge von
    /// [`Variantenantwort::frei`].
    pub frei: Vec<f64>,
    /// Werte der gesuchten Größen im Arbeitspunkt, in der Reihenfolge von
    /// [`Variantenantwort::gesucht`].
    pub werte: Vec<f64>,
    /// Je Nachweis sein Stand, in der Reihenfolge von [`Variantenantwort::nachweise`].
    pub nachweise: Vec<Variantennachweis>,
    /// Wert des Ziels, wenn die Suche eins hat.
    pub ziel: Option<f64>,
    /// Ob alle Nachweise in allen Auslegungsfällen halten.
    pub zulaessig: bool,
    /// Größte Verletzung (wie [`Variantennachweis::verletzung`]); `None`, wenn ein
    /// Nachweis nicht bewertbar ist.
    pub groesste_verletzung: Option<f64>,
    /// Was das Ziel dieser Zeile begrenzt (wie in [`crate::BestesAntwort`]): Nachweise an
    /// ihrer Grenze, optimierte Größen am Rand der Suche. Leer ohne stetige Suche oder
    /// wenn die Suche nicht konvergierte.
    #[serde(default)]
    pub bindend: Vec<crate::Bindend>,
}

/// Eine Kombination der Liste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variantenzeile {
    /// Nummer in Aufzählreihenfolge, ab 0.
    pub nummer: usize,
    /// Je Achse ihr Wert.
    pub wahl: Vec<Achsenwert>,
    /// Das Ergebnis, sonst der Grund (etwa „mit Form = Kreis: d fehlt“).
    pub ergebnis: Result<Variantenergebnis, FrageFehler>,
}

/// Die Antwort über diskrete Achsen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variantenantwort {
    /// Stand des Modellordners, auf dem gerechnet ist.
    pub rechenstand: crate::Rechenstand,
    /// Die Achsen.
    pub achsen: Vec<Variantenachse>,
    /// Die stetig optimierten Größen (leer über einen Bereich).
    pub frei: Vec<GroesseName>,
    /// Die gesuchten Größen mit einer Zahl.
    pub gesucht: Vec<GroesseName>,
    /// Die Nachweise.
    pub nachweise: Vec<Blockkennung>,
    /// Die gerechneten Kombinationen: über einen Bereich und ohne Ziel in
    /// Aufzählreihenfolge, mit Ziel als Rangliste (zulässige nach dem Ziel, dann
    /// unzulässige nach kleinster größter Verletzung, dann die ohne Ergebnis).
    pub varianten: Vec<Variantenzeile>,
    /// Zahl aller Kombinationen.
    pub kombinationen: usize,
    /// Ob jede Kombination gerechnet wurde ("vollständig aufgezählt").
    pub vollstaendig: bool,
    /// Ob die Rechnung abgebrochen wurde (Zeitgrenze).
    pub abgebrochen: bool,
    /// Bei der Suche: Platz der besten Kombination in [`Variantenantwort::varianten`]
    /// (mit Ziel die beste zulässige, ohne Ziel die erste zulässige).
    pub beste: Option<usize>,
    /// Platz der unzulässigen Kombination mit der kleinsten größten Verletzung.
    pub kleinste_verletzung: Option<usize>,
    /// Je Achse und Wert der Platz der besten zulässigen Kombination mit diesem Wert (für
    /// ein Säulenbild je Achse).
    pub beste_je_wert: Vec<Vec<Option<usize>>>,
    /// Einheiten und Beschreibungen der genannten Größen.
    pub verzeichnis: Verzeichnis,
}

/// Wie viele Kombinationen eine Frage über diskrete Achsen hat, ohne zu rechnen: je Achse
/// ihr Name und die Zahl ihrer Werte, das Produkt und die Grenze des Kerns (für den
/// Hinweis vor dem Rechnen).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variantenumfang {
    /// Je Achse Name und Zahl der Werte, in der Reihenfolge der Anfrage.
    pub achsen: Vec<(String, usize)>,
    /// Das Produkt (gesättigt).
    pub kombinationen: usize,
    /// Höchstens so viele rechnet der Kern (über einen Bereich mehr als bei der Suche).
    pub grenze: usize,
}

impl Variantenumfang {
    /// Ob der Kern die Frage rechnen kann.
    #[must_use]
    pub const fn passt(&self) -> bool {
        self.kombinationen <= self.grenze
    }
}
