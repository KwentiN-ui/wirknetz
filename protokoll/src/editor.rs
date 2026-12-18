//! Hilfen für den Code-Editor: Vorschläge an der Schreibmarke, Auskunft über einen Namen
//! und Korrekturen zu den Meldungen. Zeilen und Spalten zählen ab 1, Spalten in Zeichen.

use serde::{Deserialize, Serialize};

use crate::{DateiPfad, Ebenenwahl};

/// Ein Ort im Text einer Datei, die gerade bearbeitet wird (der Text muss nicht
/// gespeichert und nicht fehlerfrei sein).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditorOrt {
    /// Die Datei, für die der Text gedacht ist (bestimmt, wo `import` sucht).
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
    /// Der Text des Felds (bei mehrzeiligen Feldern alle Zeilen).
    pub text: String,
    /// Zeile der Schreibmarke in `text`, ab 1.
    pub zeile: usize,
    /// Spalte der Schreibmarke in dieser Zeile, ab 1, in Zeichen.
    pub spalte: usize,
    /// `text` ist der ganze Block samt Kopfzeile (`block Name: …`) und ersetzt ihn.
    pub ganz: bool,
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
    /// Eine Funktion: Der Editor setzt die Klammern mit ein, die Marke dazwischen.
    #[serde(default)]
    pub klammer: bool,
    /// So viele Zeichen vor dem angefangenen Wort ersetzt der Vorschlag mit (der Pfad
    /// samt Punkt: `Skizze.` wird zu `top(Skizze, )`); die Marke steht dann vor der
    /// letzten Klammer. 0: nur das Wort.
    #[serde(default)]
    pub davor: usize,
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
    /// In der offenen Klammer einer eingebauten Funktion ihre Signatur (wie die
    /// Signaturhilfe in VS Code).
    #[serde(default)]
    pub signatur: Option<Editorsignatur>,
}

/// Die Signatur der Funktion, in deren Klammer die Schreibmarke steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Editorsignatur {
    /// Name der Funktion.
    pub funktion: String,
    /// Ihre Formen (`max(a, b)` und `max(w)`).
    pub formen: Vec<Editorform>,
    /// Die Form, die zur Zahl der Argumente passt (Index in `formen`).
    pub form: usize,
    /// Das Argument an der Schreibmarke, ab 0.
    pub argument: usize,
}

/// Eine Form einer Funktion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Editorform {
    /// Die Argumente in ihrer Reihenfolge.
    pub argumente: Vec<Editorargument>,
    /// Was die Form liefert.
    pub beschreibung: String,
}

/// Ein Argument einer Form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Editorargument {
    /// Sein Name (`w`).
    pub name: String,
    /// Was dort stehen soll, kurz („Verlauf“, „Skizze“).
    pub art: String,
    /// Was es bedeutet.
    pub beschreibung: String,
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
