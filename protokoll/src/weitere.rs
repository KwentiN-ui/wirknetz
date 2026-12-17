//! Weitere Lösungen (L1 Teil C): Was der Kern nach der Lösung an anderen Lösungen einzelner
//! Teile findet. Eine eigene Anfrage, die nach der Antwort läuft, damit die Antwort auf die
//! Frage so schnell bleibt wie ohne; die Suche kostet bis zu einige Hundert Lösungsläufe.
//!
//! Die Antwort sagt "mindestens": Leer heißt nur, dass nichts gefunden wurde.

use serde::{Deserialize, Serialize};

use crate::antwort::Verzeichnis;
use crate::fall::Fallwahl;
use crate::frage::Frage;
use crate::kennung::GroesseName;

/// Anfrage nach weiteren Lösungen der Frage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeitereLoesungenAnfrage {
    /// Die Frage.
    pub frage: Frage,
    /// Höchstzahl der Lösungsläufe je Teil; `None` die Standardgrenze des Kerns (die große
    /// Suche, 1024). Mit einer kleinen Grenze bleibt die Suche billig; sie meldet dann
    /// `begrenzt`, wenn sie nicht zu Ende kam.
    #[serde(default)]
    pub laeufe: Option<u32>,
}

/// Der Wert einer Größe in der Einheit ihrer Zeile `quantity`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Groessenwert {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Ihr Wert.
    pub wert: f64,
}

/// Ob eine Nebenlösung bis zum Ende durchgerechnet werden konnte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Vollstaendigkeit {
    /// Alle späteren Teile ließen sich von hier aus lösen; `gesucht` ist vollständig.
    Vollstaendig,
    /// Ein späterer Teil scheiterte oder ist umgeklappt; `gesucht` hat nur, was sich rechnen
    /// ließ.
    Gescheitert {
        /// Die Meldung des Kerns.
        text: String,
    },
    /// Ein späterer Teil rechnet Verläufe; sie werden von Nebenlösungen aus nicht verfolgt.
    VerlaufDanach,
    /// Die Suche wurde abgebrochen, bevor die Nebenlösung zu Ende gerechnet war.
    Abgebrochen,
}

/// Eine weitere Lösung eines Teils.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Nebenloesung {
    /// Die Unbekannten des Teils mit ihren Werten dort.
    pub belegung: Vec<Groessenwert>,
    /// Die gesuchten Größen der Frage mit ihren Werten bei dieser Nebenlösung.
    pub gesucht: Vec<Groessenwert>,
    /// Fälle, die hier anders gelten als bei der Lösung der Frage, mit Namen.
    pub faelle: Vec<Fallwahl>,
    /// Ob sie bis zum Ende durchgerechnet ist.
    pub vollstaendig: Vollstaendigkeit,
}

/// Die weiteren Lösungen eines Teils.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeilNebenloesungen {
    /// Die Unbekannten des Teils.
    pub unbekannte: Vec<GroesseName>,
    /// Die Unbekannten des Teils mit ihren Werten bei der Lösung der Frage ("jetzt").
    pub jetzt: Vec<Groessenwert>,
    /// Die gesuchten Größen der Frage mit ihren Werten bei der Lösung der Frage.
    pub jetzt_gesucht: Vec<Groessenwert>,
    /// Die Nebenlösungen, höchstens acht, in der Reihenfolge ihres Fundes.
    pub nebenloesungen: Vec<Nebenloesung>,
    /// Es gab mehr, als aufgezählt sind.
    pub mehr: bool,
}

/// Was die Suche nach weiteren Lösungen fand. Nie "eindeutig": Leer heißt nur, dass nichts
/// gefunden wurde.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeitereLoesungenAntwort {
    /// Stand des Modellordners, auf dem gerechnet ist.
    pub rechenstand: crate::Rechenstand,
    /// Die Teile mit weiteren Lösungen, in der Reihenfolge des Lösens.
    pub teile: Vec<TeilNebenloesungen>,
    /// Unbekannte ohne beidseitigen Bereich in den abgesuchten Teilen: Das Raster reichte nur
    /// ±3 Dekaden um die gefundene Lösung. Ein geschlossener Bereich sucht gründlicher.
    pub ohne_bereich: Vec<GroesseName>,
    /// Unbekannte von Teilen mit Verläufen; sie wurden nicht abgesucht.
    pub nicht_abgesucht: Vec<GroesseName>,
    /// Zahl der Lösungsläufe, die die Suche brauchte.
    pub laeufe: u32,
    /// Die Obergrenze der Läufe war erreicht; es kann mehr geben.
    pub begrenzt: bool,
    /// Die Suche wurde abgebrochen; es kann mehr geben.
    pub abgebrochen: bool,
    /// Angaben zu den genannten Größen und Blöcken (Einheit, Herkunft).
    pub verzeichnis: Verzeichnis,
}

/// Ein Wert mit der Einheit seiner Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Einheitswert {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Der Wert in der Einheit der Größe.
    pub wert: f64,
    /// Die Einheit wie in der Zeile `quantity`.
    pub einheit: String,
}

/// Bis wohin ein bekannter Wert lösbar ist (aus der Meldung "nicht erreichbar").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Erreichbarkeit {
    /// Die bekannte Größe mit dem verlangten Wert.
    pub verlangt: Einheitswert,
    /// Ein nahe liegender Wert, der sicher lösbar ist (zur lösbaren Seite gerundet).
    pub erreichbar: f64,
    /// Die Unbekannten des gescheiterten Teils an diesem Punkt.
    pub bei: Vec<Einheitswert>,
}
