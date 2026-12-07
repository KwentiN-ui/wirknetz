//! Das Gitter der Punkte eines Modells: Zeilen sind Größen und Auswahlen, Spalten die
//! Punkte, jede Zelle ein Paar `name = wert` einer Zeile `punkt` (Scheibe 4, Teil B).

use serde::{Deserialize, Serialize};

use crate::antwort::GroesseInfo;
use crate::datei::{DateiPfad, Rechenstand};
use crate::diskret::AuswahlInfo;
use crate::kennung::PunktName;

/// Anfrage des Gitters einer Datei (ihre oberste Ebene).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitterAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
}

/// Ein Punkt als Spalte des Gitters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gitterpunkt {
    /// Name.
    pub name: PunktName,
    /// Zeile der Zeile `punkt` im Text, ab 1.
    pub zeile: usize,
}

/// Was eine Zeile des Gitters ist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Gitterart {
    /// Eine Größe (Name oder Pfad `s1.n`), mit Beschreibung, Einheit und Bereich.
    Groesse(GroesseInfo),
    /// Eine Auswahl oder ein Katalog, mit seinen Zeilen.
    Auswahl(AuswahlInfo),
}

impl Gitterart {
    /// Name oder Pfad.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Groesse(g) => g.name.als_str(),
            Self::Auswahl(a) => a.name.als_str(),
        }
    }
}

/// Eine Zelle: der Wert eines Punkts für die Größe der Zeile, wie er im Text steht.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gitterzelle {
    /// Der Wert (die Zahl, wie geschrieben) oder der Name der gewählten Zeile.
    pub text: String,
    /// Stelle des Werts im Text: Zeile und Spalte (ab 1, in Zeichen).
    pub zeile: usize,
    /// Spalte, ab 1.
    pub spalte: usize,
    /// Der Wert liegt außerhalb des Bereichs der Größe (das Lesen meldet es).
    pub ausserhalb: bool,
    /// Der Wert folgt im Punkt aus den übrigen (Rolle Folge des Kerns): Er taugt als
    /// Startwert, nicht als bekannt.
    #[serde(default)]
    pub folge: bool,
    /// Der Punkt ist hier überbestimmt und das Modell ergibt aus seinen Eingängen einen
    /// anderen Wert: dieser Wert.
    #[serde(default)]
    pub modellwert: Option<f64>,
}

/// Eine Zeile des Gitters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gitterzeile {
    /// Die Gruppe: leer für die oberste Ebene, sonst der Pfad des Teils (`s1`, `s1.f`).
    pub gruppe: String,
    /// Größe oder Auswahl.
    pub art: Gitterart,
    /// Je Punkt (in der Reihenfolge der Spalten) die Zelle; `None`: Der Punkt nennt sie
    /// nicht.
    pub zellen: Vec<Option<Gitterzelle>>,
}

/// Das Gitter der Punkte einer Datei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Punktgitter {
    /// Stand, auf dem das Gitter gelesen ist.
    pub rechenstand: Rechenstand,
    /// Die Punkte als Spalten, in der Reihenfolge des Texts.
    pub punkte: Vec<Gitterpunkt>,
    /// Die Zeilen: zuerst die oberste Ebene, dann je Teil; in jeder Gruppe die Größen und
    /// Auswahlen in der Reihenfolge des Modells. Es stehen alle Größen und Auswahlen da,
    /// die ein Punkt nennt, dazu bei kleinen Modellen alle übrigen (leere Zeilen zum Füllen).
    pub zeilen: Vec<Gitterzeile>,
    /// Größen und Auswahlen des Modells, die nicht als Zeile dastehen (großes Modell): Sie
    /// lassen sich über ihren Namen dazunehmen.
    pub weitere: usize,
    /// Die Kataloge des Modells als Tabellen, nur zum Lesen und zum Wählen einer Zeile
    /// für die Frage (Teil D).
    #[serde(default)]
    pub kataloge: Vec<Gitterkatalog>,
}

/// Ein Katalog im Gitter: seine Zeilen und, je Spalte, die Angaben der Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gitterkatalog {
    /// Die Auswahl mit der Tabelle.
    pub auswahl: AuswahlInfo,
    /// Je Spalte der Tabelle die Größe (Beschreibung, Einheit); `None`, wenn sie sich nicht
    /// beschreiben lässt.
    pub spalten: Vec<Option<GroesseInfo>>,
}

/// Höchstzahl der Größen und Auswahlen, bis zu der das Gitter alle als Zeilen zeigt.
pub const GITTER_ALLE_BIS: usize = 300;

/// Eine Änderung an einem Punkt, wie sie eine Zelle des Gitters schickt. Namen sind Namen
/// der obersten Ebene oder Pfade (`s1.n`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Punktsetzung {
    /// Wert einer Größe setzen (als Text, so wie er im Text stehen soll).
    Wert {
        /// Die Größe.
        groesse: String,
        /// Der Wert.
        wert: String,
    },
    /// Wert einer Größe entfernen.
    OhneWert {
        /// Die Größe.
        groesse: String,
    },
    /// Zeile einer Auswahl wählen.
    Wahl {
        /// Die Auswahl.
        auswahl: String,
        /// Die Zeile.
        zeile: String,
    },
    /// Wahl einer Auswahl entfernen.
    OhneWahl {
        /// Die Auswahl.
        auswahl: String,
    },
}

/// Ein Vorschlag für den Einstieg in eine leere Frage (Scheibe 5, H6): nie gespeichert, ein
/// Klick schreibt nur seine Paare in die Adresse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fragevorschlag {
    /// Die Frage in Worten, etwa „Was folgt am Punkt Entwurf?“.
    pub titel: String,
    /// Was sie bekannt nimmt und was sie sucht, in einem Satz.
    pub erklaerung: String,
    /// Die Paare der Adresse.
    pub abfrage: Vec<(String, String)>,
}

/// Was einem Modell für Vorschläge fehlt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Einstiegsluecke {
    /// Kein Punkt (Werte, an denen gerechnet wird).
    KeinPunkt,
    /// Weder Punkt noch Nachweis.
    KeinPunktKeinNachweis,
}

/// Der Einstieg in eine leere Frage: Vorschläge aus Punkten und Nachweisen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Einstieg {
    /// Zwei bis vier Vorschläge, leer wenn es keine gibt.
    pub vorschlaege: Vec<Fragevorschlag>,
    /// Was für Vorschläge fehlt.
    pub luecke: Option<Einstiegsluecke>,
}
