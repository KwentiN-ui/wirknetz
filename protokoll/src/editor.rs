//! Hilfen für den Code-Editor: Vorschläge an der Schreibmarke, Auskunft über einen Namen
//! und Korrekturen zu den Meldungen. Zeilen und Spalten zählen ab 1, Spalten in Zeichen.

use serde::{Deserialize, Serialize};

use crate::{DateiPfad, Ebenenwahl};

/// Ein Ort im Text einer Datei, die gerade bearbeitet wird (der Text muss nicht
/// gespeichert und nicht fehlerfrei sein).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorOrt {
    /// Die Datei, für die der Text gedacht ist (bestimmt, wo `use` sucht).
    pub datei: DateiPfad,
    /// Der Text, wie er im Editor steht.
    pub text: String,
    /// Zeile der Schreibmarke, ab 1.
    pub zeile: usize,
    /// Spalte der Schreibmarke, ab 1, in Zeichen.
    pub spalte: usize,
}

/// Ein Formelfeld der Oberfläche (etwa die Formel eines Blocks in den Eigenschaften): Der
/// Dienst setzt das Feld an seinen Platz im Text der Datei und fragt dort nach Vorschlägen,
/// als stünde die Schreibmarke im Code-Editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormelOrt {
    /// Die Datei des Bilds.
    pub datei: DateiPfad,
    /// Die Ebene, auf der die Formel gilt.
    pub ebene: Ebenenwahl,
    /// Der Block, dessen Inhalt das Feld ist: Das Feld ersetzt den Text nach dem
    /// Doppelpunkt seiner Kopfzeile. Ohne Block (oder wenn es ihn dort nicht gibt) ist das
    /// Feld ein neuer Block `Name: Formel` am Ende der Ebene.
    pub block: Option<String>,
    /// Die Zeile des Felds, in der die Schreibmarke steht.
    pub text: String,
    /// Spalte der Schreibmarke in `text`, ab 1, in Zeichen.
    pub spalte: usize,
}

/// Ein Vorschlag zum Vervollständigen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Editorvorschlag {
    /// Der einzusetzende Text.
    pub text: String,
    /// Was er ist, kurz („Größe“, „Schlüsselwort“, …).
    pub art: String,
    /// Beschreibung und Einheit einer Größe, Baustein eines Teils; sonst leer.
    pub info: String,
}

/// Die Vorschläge an einem Ort.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Editorvorschlaege {
    /// Spalte, ab der das angefangene Wort steht, das ein Vorschlag ersetzt.
    pub spalte: usize,
    /// Länge des angefangenen Worts in Zeichen (0 ohne).
    pub laenge: usize,
    /// Die Vorschläge in der Reihenfolge des Kerns; der Editor filtert nach dem Wort.
    pub liste: Vec<Editorvorschlag>,
}

/// Eine Korrektur zu einer Meldung: der ganze Text danach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Editorkorrektur {
    /// Zeile der Meldung, ab 1.
    pub zeile: usize,
    /// Spalte der Meldung, ab 1, in Zeichen.
    pub spalte: usize,
    /// Länge der Meldung in Zeichen.
    pub laenge: usize,
    /// Was die Korrektur tut, als Knopftext.
    pub titel: String,
    /// Der Text mit der Korrektur.
    pub text: String,
}

/// Eine Ersetzung im Text des Editors, damit er formatiert ist. Orte wie im Kern: Zeile
/// und Spalte ab 1, Spalten in Zeichen; `bis` ist der Ort nach dem letzten ersetzten
/// Zeichen (gleich `von` zum Einfügen).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Editorersetzung {
    /// Zeile des ersten ersetzten Zeichens.
    pub von_zeile: usize,
    /// Spalte des ersten ersetzten Zeichens.
    pub von_spalte: usize,
    /// Zeile des Orts nach dem letzten ersetzten Zeichen.
    pub bis_zeile: usize,
    /// Spalte des Orts nach dem letzten ersetzten Zeichen.
    pub bis_spalte: usize,
    /// Der Text an seiner Stelle.
    pub text: String,
}

/// Die Schlüsselwörter, die der Editor hervorhebt, in beiden Schreibweisen (aus dem Kern).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Editorschluessel {
    /// Nur als erstes Wort einer Zeile Schlüsselwort.
    pub zeilenanfang: Vec<String>,
    /// Überall Schlüsselwort.
    pub ueberall: Vec<String>,
}
