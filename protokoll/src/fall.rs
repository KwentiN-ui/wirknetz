//! Fallblöcke und Kennlinien: Inhalt eines Blocks, Stand am Ort, Wechsel im Verlauf.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::antwort::{Bereich, Liste, NachweisStand};
use crate::kennung::{Blockkennung, FallName, GroesseName};

/// Schlüssel der aufgeklappten Fallblöcke im Abfrageteil der Arbeitsseite, Wert der Name
/// des Blocks (mehrfach).
pub const FALL_SCHLUESSEL: &str = "fall";

/// Art eines Vergleichs in der Bedingung eines Falls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Vergleichsart {
    /// `<`
    Kleiner,
    /// `<=`
    KleinerGleich,
    /// `>`
    Groesser,
    /// `>=`
    GroesserGleich,
}

impl Vergleichsart {
    /// Das Zeichen in der Schreibweise der Datei.
    #[must_use]
    pub fn zeichen(self) -> &'static str {
        match self {
            Self::Kleiner => "<",
            Self::KleinerGleich => "<=",
            Self::Groesser => ">",
            Self::GroesserGleich => ">=",
        }
    }
}

/// Ein Vergleich `links <art> rechts` in der Bedingung eines Falls, die Seiten als Formeltext.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fallvergleich {
    /// Linke Seite.
    pub links: String,
    /// Art.
    pub art: Vergleichsart,
    /// Rechte Seite.
    pub rechts: String,
}

impl fmt::Display for Fallvergleich {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.links, self.art.zeichen(), self.rechts)
    }
}

/// Bedingung eines Falls.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Bedingung {
    /// Alle Vergleiche treffen zu und jede Auswahl hat die genannte Zeile.
    Wenn {
        /// Die Vergleiche von Zahlen.
        vergleiche: Vec<Fallvergleich>,
        /// Die Vergleiche `Auswahl ist Zeile`.
        ist: Vec<crate::Wahl>,
    },
    /// Kein früherer Fall trifft zu.
    Sonst,
}

/// Ein Fall eines Fallblocks: Name, Bedingung und Gleichung.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FallInfo {
    /// Name, etwa `bis 200` in einer Stufentabelle.
    pub name: FallName,
    /// Bedingung.
    pub bedingung: Bedingung,
    /// Die Gleichung des Falls als Text, etwa `fF = 1.67`.
    pub gleichung: String,
}

/// Ein Stützpunkt einer Kennlinie.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stuetzpunkt {
    /// Stelle.
    pub x: f64,
    /// Wert.
    pub y: f64,
}

/// Höchstzahl der gezeichneten Stützpunkte einer Kennlinie ([`KennlinieInfo::skizze`]).
pub const SKIZZE_PUNKTE: usize = 200;

/// Was der Browser über eine Kennlinie `y ueber x` zeigt. Die Stützpunkte selbst kommen nur
/// auf eigene Anfrage ([`StuetzpunktAnfrage`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KennlinieInfo {
    /// Die Größe der Werte.
    pub y: GroesseName,
    /// Die Größe der Stellen.
    pub x: GroesseName,
    /// Erste und letzte Stelle.
    pub bereich: Bereich,
    /// Kleinster und größter Wert.
    pub wertebereich: Bereich,
    /// Zahl der Stützpunkte.
    pub punkte: usize,
    /// Höchstens [`SKIZZE_PUNKTE`] Punkte zum Zeichnen, vom Server ausgedünnt; erster und
    /// letzter Stützpunkt sind immer dabei.
    pub skizze: Vec<Stuetzpunkt>,
}

/// Eine Zeile einer Stufentabelle: der Fall, den sie bildet, die Grenze und der Wert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stufenzeile {
    /// Der Fall dieser Zeile, etwa „bis 200“.
    pub fall: FallName,
    /// Die Grenze `bis`; `None` für `sonst`.
    pub bis: Option<f64>,
    /// Der Wert der Zielgröße in dieser Stufe als Formel, je Spalte einer; ohne Spalten
    /// genau einer.
    pub werte: Vec<String>,
}

/// Eine Stufentabelle `stufen Name: ziel ueber ueber`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StufenInfo {
    /// Die Größe, deren Werte die Tabelle angibt.
    pub ziel: GroesseName,
    /// Die Größe, über der die Tabelle steht.
    pub ueber: GroesseName,
    /// Bei `je Auswahl` die Namen der Spalten (Zeilen der Auswahl); sonst leer.
    pub spalten: Vec<String>,
    /// Die Zeilen in ihrer Reihenfolge, eine je Fall.
    pub zeilen: Liste<Stufenzeile>,
}

/// Inhalt eines Blocks über seine Formel hinaus.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Blockinhalt {
    /// Eine Formel; sie steht in [`crate::BlockInfo::formel`].
    Formel,
    /// Ein Fallblock: die Fälle in ihrer Reihenfolge; aus `stufen` gelesen auch die
    /// Stufentabelle.
    Faelle {
        /// Die Fälle in ihrer Reihenfolge.
        faelle: Liste<FallInfo>,
        /// Die Stufentabelle, wenn der Block eine ist.
        stufen: Option<StufenInfo>,
    },
    /// Eine Kennlinie.
    Kennlinie(KennlinieInfo),
    /// Eine Spalte eines Katalogs; die Tabelle steht einmal je Katalog unter
    /// [`crate::Verzeichnis::auswahlen`].
    Katalogspalte {
        /// Der Katalog.
        katalog: crate::AuswahlName,
        /// Die Spaltengröße.
        spalte: GroesseName,
    },
}

/// Anfrage der Stützpunkte einer Kennlinie, ab einer Nummer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StuetzpunktAnfrage {
    /// Das Modell.
    pub modell: crate::ModellName,
    /// Die Kennlinie.
    pub block: crate::BlockName,
    /// Nummer des ersten Stützpunkts, ab 0.
    pub ab: usize,
}

/// Ein geprüfter Vergleich der Bedingung eines Falls, bewertet wie ein Nachweis: erfüllt
/// heißt, der Vergleich trifft zu.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fallpruefung {
    /// Der Fall, zu dessen Bedingung der Vergleich gehört.
    pub fall: FallName,
    /// Der Vergleich.
    pub vergleich: Fallvergleich,
    /// Bewertung am Ort mit Grenzabständen.
    pub stand: NachweisStand,
}

/// Stand eines Fallblocks am Ort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fallstand {
    /// Der Fallblock; Herkunft und Fälle im Verzeichnis.
    pub block: Blockkennung,
    /// Der aktive Fall.
    pub aktiv: FallName,
    /// Gleichung des aktiven Falls als Text.
    pub gleichung: String,
    /// Jeder Vergleich der Fälle bis einschließlich des aktiven, in der Reihenfolge des
    /// Blocks. Bei den Fällen vor dem aktiven ist mindestens einer nicht erfüllt, beim
    /// aktiven sind alle erfüllt.
    pub pruefungen: Liste<Fallpruefung>,
    /// Jeder Vergleich `Auswahl ist Zeile` der Fälle bis einschließlich des aktiven, ohne
    /// Abstand. Trifft die Wahl eines Falls nicht zu, fehlen seine Zahlenvergleiche.
    pub wahlpruefungen: Vec<crate::Wahlpruefung>,
}

/// Stand einer Kennlinie am Ort: das aktive Segment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segmentstand {
    /// Die Kennlinie.
    pub block: Blockkennung,
    /// Größe der Stellen.
    pub x: GroesseName,
    /// Größe der Werte.
    pub y: GroesseName,
    /// Unterer Stützpunkt des Segments.
    pub von: Stuetzpunkt,
    /// Oberer Stützpunkt des Segments.
    pub bis: Stuetzpunkt,
}

/// Ein Fall, in dem eine Formel des Rechengangs gilt.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fallwahl {
    /// Der Fallblock.
    pub block: Blockkennung,
    /// Der Fall.
    pub fall: FallName,
}

/// Ein Segment einer Kennlinie, in dem eine Formel des Rechengangs gilt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Segmentwahl {
    /// Die Kennlinie.
    pub block: Blockkennung,
    /// Erste Stelle des Segments.
    pub von: f64,
    /// Letzte Stelle des Segments.
    pub bis: f64,
}

/// Ein Wert einer Größe, etwa einer Bedingungsgröße, an der kein Fall zutrifft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Belegt {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Ihr Wert.
    pub wert: f64,
}
