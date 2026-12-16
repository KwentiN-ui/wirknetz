//! Diskrete Größen: Wertemengen, Auswahlen und Kataloge, Nachbarn eines Werts, Schritt- und
//! Wahlwirkungen. Eine Wahl stellt man ein wie einen Wert, und man sieht ohne zu probieren,
//! was die Nachbarwahl ändern würde.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::antwort::{Liste, Verzeichnis, Zustand};
use crate::fehler::FrageFehler;
use crate::frage::Frage;
use crate::kennung::{AuswahlName, Blockkennung, GroesseName, ZeilenName};

/// Welche Werte eine Größe annimmt. Innerhalb der Menge rechnet der Kern stetig.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum Wertemenge {
    /// Jeder Wert im Bereich.
    #[default]
    Stetig,
    /// Ganze Zahlen im Bereich.
    Ganz,
    /// Die Werte einer Liste, streng steigend.
    Liste(Vec<f64>),
}

impl Wertemenge {
    /// `true` für [`Wertemenge::Stetig`].
    #[must_use]
    pub fn ist_stetig(&self) -> bool {
        matches!(self, Self::Stetig)
    }
}

/// Eine gewählte Zeile einer Auswahl, in Frage, Punkt, Stützen und Bedingungen.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Wahl {
    /// Die Auswahl.
    pub auswahl: AuswahlName,
    /// Die gewählte Zeile.
    pub zeile: ZeilenName,
}

impl fmt::Display for Wahl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.auswahl, self.zeile)
    }
}

/// Die Tabelle eines Katalogs: je Zeile ein Wert je Spalte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Katalogtabelle {
    /// Die Spaltengrößen, in der Reihenfolge der Angabe.
    pub spalten: Vec<GroesseName>,
    /// Je Spalte der Block, der die Größe auf den Wert der gewählten Zeile setzt
    /// (`Werkstoff (sig_y)`).
    pub bloecke: Vec<Blockkennung>,
    /// Die Zeilen in Katalogreihenfolge.
    pub zeilen: Liste<Katalogzeile>,
}

/// Eine Zeile eines Katalogs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Katalogzeile {
    /// Name der Zeile.
    pub name: ZeilenName,
    /// Je Spalte ein Wert.
    pub werte: Vec<f64>,
}

/// Was die App über eine Auswahl zeigt: ihre Zeilen und, bei einem Katalog, die
/// Tabelle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AuswahlInfo {
    /// Name, im Modell verschieden von allen Größen.
    pub name: AuswahlName,
    /// Zeilennamen in der Reihenfolge der Angabe.
    pub zeilen: Liste<ZeilenName>,
    /// Die Tabelle, wenn die Auswahl ein Katalog ist.
    pub katalog: Option<Katalogtabelle>,
    /// Im Bild der Ebene: die Zeile, die der gezeigte Punkt wählt.
    #[serde(default)]
    pub am_punkt: Option<ZeilenName>,
    /// Spalten, die keine Größe sind (Skizzenplätze, innere Tabellen), nach den Größen.
    #[serde(default)]
    pub weitere: Vec<Weitere>,
}

/// Was eine weitere Spalte einer Variantentabelle ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weiterart {
    /// Ein Skizzenplatz: Die Zeile wählt eine Skizze.
    Skizzenplatz,
    /// Eine innere Tabelle: Die Zeile wählt eine Zeile dieser Tabelle.
    Tabelle,
}

/// Eine Spalte einer Variantentabelle, die keine Größe ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Weitere {
    /// Name des Platzes oder der inneren Tabelle.
    pub name: String,
    /// Art.
    pub art: Weiterart,
    /// Im Bild der Ebene: die Skizze oder Zeile, die die Zeile am Punkt wählt.
    #[serde(default)]
    pub am_punkt: Option<String>,
}

impl AuswahlInfo {
    /// Die Werte der Spalten einer Zeile, wenn die Auswahl ein Katalog ist.
    #[must_use]
    pub fn katalogzeile(&self, zeile: &ZeilenName) -> Option<&Katalogzeile> {
        self.katalog
            .as_ref()?
            .zeilen
            .eintraege()
            .iter()
            .find(|z| &z.name == zeile)
    }
}

/// Die erlaubten Werte um einen stetig gelösten Wert einer Größe mit Wertemenge: der
/// größte nicht darüber und der kleinste nicht darunter. Am Rand der Menge fehlt einer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Nachbarn {
    /// Der größte erlaubte Wert nicht über dem gelösten.
    pub darunter: Option<f64>,
    /// Der kleinste erlaubte Wert nicht unter dem gelösten.
    pub darueber: Option<f64>,
}

/// Wovon eine [`WirkungAnfrage`] die Nachbarn rechnet.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Wirkungsquelle {
    /// Eine bekannte Größe mit Wertemenge: der nächste Wert nach unten und oben.
    Groesse(GroesseName),
    /// Eine Auswahl: jede andere Zeile.
    Auswahl(AuswahlName),
}

impl fmt::Display for Wirkungsquelle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Groesse(g) => write!(f, "{g}"),
            Self::Auswahl(a) => write!(f, "{a}"),
        }
    }
}

/// Anfrage der Schritt- oder Wahlwirkung, eigens wie Blockbild und Rechengang: Jeder
/// Nachbar kostet eine weitere Lösung, die Antwort selbst bleibt so schnell wie ohne.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WirkungAnfrage {
    /// Die Frage, wie gestellt.
    pub frage: Frage,
    /// Die bekannte Größe oder die Auswahl.
    pub ueber: Wirkungsquelle,
}

/// Ein Nachbar: ein anderer Wert der Größe oder eine andere Zeile der Auswahl.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Nachbarwahl {
    /// Der nächste erlaubte Wert der Größe.
    Wert(f64),
    /// Eine andere Zeile der Auswahl.
    Zeile(ZeilenName),
}

/// Zustand eines Nachweises am Nachbarn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nachbarnachweis {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Erfüllt oder verletzt; sonst die Meldung, warum nicht bewertbar.
    pub zustand: Result<Zustand, String>,
}

/// Die Frage, am Nachbarn erneut gelöst.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nachgerechnet {
    /// Wert jeder gesuchten Größe mit Zahl, in der Reihenfolge der Frage.
    pub werte: Vec<(GroesseName, f64)>,
    /// Zustand jedes gewählten Nachweises, in der Reihenfolge der Frage.
    pub nachweise: Vec<Nachbarnachweis>,
}

/// Ein Nachbar und was die Frage mit ihm ergibt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nachbarzeile {
    /// Der Nachbar.
    pub wahl: Nachbarwahl,
    /// Die erneut gelöste Frage, sonst der Grund, warum sie dort nicht lösbar ist.
    pub ergebnis: Result<Nachgerechnet, FrageFehler>,
}

/// Was die Nachbarwahl ändert: je Nachbar die erneut gelöste Frage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WirkungAntwort {
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Die bekannte Größe oder die Auswahl.
    pub ueber: Wirkungsquelle,
    /// Die Nachbarn: bei einer Größe darunter und darüber (am Rand nur einer), bei einer
    /// Auswahl die anderen Zeilen in Katalogreihenfolge.
    pub zeilen: Vec<Nachbarzeile>,
    /// `true`, wenn die Auswahl mehr andere Zeilen hat, als genannt sind.
    pub gekuerzt: bool,
    /// Zahl aller anderen Zeilen, auch der nicht genannten.
    pub gesamt: usize,
    /// Angaben zu allen genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}

/// Ein geprüfter Vergleich `Auswahl is Zeile` in der Bedingung eines Falls; ohne Abstand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wahlpruefung {
    /// Der Fall, zu dessen Bedingung der Vergleich gehört.
    pub fall: crate::FallName,
    /// Der Vergleich: die Auswahl und die verlangte Zeile.
    pub wahl: Wahl,
    /// `true`, wenn die Wahl der Frage diese Zeile ist.
    pub trifft_zu: bool,
}
