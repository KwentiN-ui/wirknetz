//! Die Variantentabellen einer Ebene für den Reiter „Varianten“ in Bauen (V2): Kopf, Zeilen
//! und Zellen so, wie sie im Text stehen, mit Einheiten, Stellen und Meldungen je Zelle.
//! Geändert wird über [`crate::Befehl::Katalog`].

use serde::{Deserialize, Serialize};

use crate::datei::{DateiPfad, Textstelle};
use crate::ebene::Ebenenwahl;
use crate::kennung::PunktName;

/// Anfrage der Variantentabellen einer Ebene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variantenanfrage {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Die Ebene.
    pub ebene: Ebenenwahl,
    /// Der Arbeitspunkt: Je Tabelle steht dabei, welche Zeile er wählt; `None`: der erste
    /// Punkt der Datei.
    pub punkt: Option<PunktName>,
    /// Nur Namen und Zahl der Zeilen (für die Liste im Aufbau), ohne Zeilen und Spalten.
    #[serde(default)]
    pub kurz: bool,
}

/// Was eine Spalte einer Variantentabelle ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spaltenart {
    /// Eine Größe: Die Zelle ist ein Ausdruck.
    Groesse,
    /// Eine andere Tabelle: Die Zelle ist einer ihrer Zeilennamen.
    Tabelle(Vec<String>),
    /// Ein Skizzenplatz (`sketch Profil`): Die Zelle ist der Name einer Skizze; hier die
    /// Skizzen der Ebene zur Wahl.
    Skizze(Vec<String>),
    /// Weder Größe noch Tabelle der Ebene (ein Lesefehler).
    Unbekannt,
}

/// Eine Spalte einer Variantentabelle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variantenspalte {
    /// Name der Größe oder Tabelle, wie im Kopf.
    pub name: String,
    /// Was die Spalte ist.
    pub art: Spaltenart,
    /// Die Einheit im Kopf (`Re [MPa]`), `None` ohne.
    pub kopfeinheit: Option<String>,
    /// Die Einheit der Größe (leer: ohne Einheit, keine Größe oder unbekannt).
    pub einheit: String,
    /// Ob Einheit und Beschreibung aus dem Modell kommen (ohne gutes Modell nicht).
    pub bekannt: bool,
    /// Beschreibung der Größe, leer ohne.
    pub beschreibung: String,
    /// Stelle im Kopf.
    pub stelle: Textstelle,
}

impl Variantenspalte {
    /// Die Einheit, in der blanke Zahlen der Spalte stehen: die im Kopf, sonst die der
    /// Größe.
    #[must_use]
    pub fn zahleneinheit(&self) -> &str {
        self.kopfeinheit.as_deref().unwrap_or(&self.einheit)
    }
}

/// Eine Zelle einer Variantentabelle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variantenzelle {
    /// Der Text, wie er dasteht.
    pub text: String,
    /// Stelle im Text.
    pub stelle: Textstelle,
    /// Die Meldungen des Lesens an dieser Zelle (Einheit passt nicht, unbekannter Name …).
    pub meldungen: Vec<String>,
}

/// Eine Zeile einer Variantentabelle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tabellenreihe {
    /// Der Name ohne Anführungszeichen.
    pub name: String,
    /// Stelle des Namens.
    pub stelle: Textstelle,
    /// Je Spalte eine Zelle.
    pub zellen: Vec<Variantenzelle>,
    /// Die Größen, die nur diese Zeile verlangt (aus dem Kern; leer, solange er sie nicht
    /// kennt).
    pub braucht: Vec<String>,
}

/// Eine Variantentabelle einer Ebene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variantentabelle {
    /// Name.
    pub name: String,
    /// Zeile des Kopfs im Text, ab 1.
    pub zeile: usize,
    /// Die Spalten; leer für eine Tabelle ohne Spalten (die frühere `choice`).
    pub spalten: Vec<Variantenspalte>,
    /// Die Zeilen in der Reihenfolge des Texts (leer bei [`Variantenanfrage::kurz`]).
    pub zeilen: Vec<Tabellenreihe>,
    /// Die Zahl der Zeilen.
    pub zeilenzahl: usize,
    /// Ob sich der Text als Tabelle lesen ließ (sonst sind die Zeilen leer).
    pub lesbar: bool,
    /// Die Meldungen des Lesens an der Tabelle, die keiner Zelle gehören.
    pub meldungen: Vec<String>,
    /// Die Zeile, die der Arbeitspunkt wählt.
    pub am_punkt: Option<String>,
    /// Die Tabelle, die diese über eine Spalte bestimmt (dann ist sie in der Frage nicht
    /// frei).
    pub bestimmt_von: Option<String>,
}

/// Die Variantentabellen einer Ebene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variantenliste {
    /// Die Tabellen in der Reihenfolge des Texts.
    pub tabellen: Vec<Variantentabelle>,
    /// Ob sie sich hier bearbeiten lassen (die Ebene steht in der Datei selbst).
    pub bearbeitbar: bool,
    /// Die Größen der Ebene (für eine neue Spalte), nach Namen.
    pub groessen: Vec<Spaltenwahl>,
    /// Die Skizzen der Ebene (für einen neuen Skizzenplatz und die Zellen).
    #[serde(default)]
    pub skizzen: Vec<String>,
    /// Die Umrisse dieser Skizzen (wie im Bild der Ebene) für Vorschaubilder; leer in einem
    /// Baustein.
    #[serde(default)]
    pub skizzenbilder: Vec<crate::WerkzeugInfo>,
    /// Die Datei, in der die Ebene steht (für den Sprung in den Code).
    pub datei: DateiPfad,
}

/// Eine Größe, die Spalte werden kann.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spaltenwahl {
    /// Name.
    pub name: String,
    /// Einheit, leer ohne.
    pub einheit: String,
    /// Beschreibung, leer ohne.
    pub beschreibung: String,
    /// Die Tabelle, deren Spalte sie schon ist (eine Größe ist Spalte höchstens einer).
    pub in_tabelle: Option<String>,
}
