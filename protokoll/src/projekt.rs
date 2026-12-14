//! Die Projektdatei `wirknetz.toml` (Standardbibliothek S3): welche eigenen Bibliotheken ein
//! Projekt einbindet. Gelesen wird sie von der Platte; der Dienst führt das Ergebnis im
//! Bestand, damit Browser und Meldungen denselben Stand sehen wie die Dateien.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::datei::Textstelle;

/// Name der Projektdatei an der Wurzel des Modellordners.
pub const PROJEKTDATEI: &str = "wirknetz.toml";

/// Der Name der mitgelieferten Standardbibliothek; in der Projektdatei reserviert.
pub const STD_NAME: &str = "std";

/// Der Name einer Bibliothek, wie Dateien ihn hinter `@` schreiben: ein Bezeichner aus
/// ASCII-Buchstaben, Ziffern und `_`, nicht mit einer Ziffer vorn. Nur über
/// [`Bibliotheksname::neu`] zu bauen.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Bibliotheksname(String);

impl Bibliotheksname {
    /// Prüft einen Namen; `None`, wenn er kein Bezeichner ist.
    #[must_use]
    pub fn neu(text: &str) -> Option<Self> {
        let gueltig = text
            .chars()
            .next()
            .is_some_and(|z| z.is_ascii_alphabetic() || z == '_')
            && text.chars().all(|z| z.is_ascii_alphanumeric() || z == '_');
        gueltig.then(|| Self(text.to_owned()))
    }

    /// Ein Name aus einem beliebigen Text (etwa einem Ordnernamen): Kleinbuchstaben,
    /// Umlaute umschrieben, jedes andere Zeichen `_`, eine Ziffer vorn mit `_` davor.
    /// `None`, wenn nichts Brauchbares bleibt.
    #[must_use]
    pub fn bereinigt(text: &str) -> Option<Self> {
        let mut name = String::new();
        for z in text.chars().flat_map(char::to_lowercase) {
            match z {
                'ä' => name.push_str("ae"),
                'ö' => name.push_str("oe"),
                'ü' => name.push_str("ue"),
                'ß' => name.push_str("ss"),
                z if z.is_ascii_alphanumeric() => name.push(z),
                _ if !name.ends_with('_') => name.push('_'),
                _ => {}
            }
        }
        let name = name.trim_matches('_');
        if name.is_empty() {
            return None;
        }
        if name.starts_with(|z: char| z.is_ascii_digit()) {
            return Self::neu(&format!("_{name}"));
        }
        Self::neu(name)
    }

    /// Der Name als Text, ohne `@`.
    #[must_use]
    pub fn als_str(&self) -> &str {
        &self.0
    }

    /// Ob es der Name der Standardbibliothek ist.
    #[must_use]
    pub fn ist_std(&self) -> bool {
        self.0 == STD_NAME
    }
}

impl TryFrom<String> for Bibliotheksname {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        Self::neu(&text).ok_or(text)
    }
}

impl From<Bibliotheksname> for String {
    fn from(n: Bibliotheksname) -> Self {
        n.0
    }
}

impl fmt::Display for Bibliotheksname {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Eine eingetragene Bibliothek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projektbibliothek {
    /// Ihr Name; Dateien schreiben `@name/…`.
    pub name: Bibliotheksname,
    /// Der Pfad, wie er in der Projektdatei steht.
    pub pfad: String,
    /// Der Ordner auf der Platte, aufgelöst und zum Anzeigen.
    pub ordner: String,
}

/// Eine Meldung zur Projektdatei. Sie verhindert nichts: Das Modell rechnet mit den
/// gültigen Einträgen weiter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projektmeldung {
    /// Die Stelle in `wirknetz.toml`.
    pub stelle: Textstelle,
    /// Der Satz.
    pub satz: String,
}

/// Was die Projektdatei einbindet und was an ihr falsch ist. Leer, wenn es keine gibt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Projektdatei {
    /// Ob es die Datei gibt.
    pub vorhanden: bool,
    /// Die gültigen Einträge in der Reihenfolge der Datei.
    pub bibliotheken: Vec<Projektbibliothek>,
    /// Die Meldungen in der Reihenfolge der Datei.
    pub meldungen: Vec<Projektmeldung>,
    /// Namen von Einträgen, die wegen eines Fehlers nicht gelten (etwa ein fehlender
    /// Ordner): Sie sind geschrieben, die Meldung sagt, was fehlt.
    #[serde(default)]
    pub fehlerhaft: Vec<Bibliotheksname>,
}

#[cfg(test)]
mod tests {
    use super::Bibliotheksname;

    #[test]
    fn bereinigt() {
        let n = |t: &str| Bibliotheksname::bereinigt(t).map(|n| n.als_str().to_owned());
        assert_eq!(n("Hydraulik"), Some("hydraulik".into()));
        assert_eq!(n("Meine Bausteine-2"), Some("meine_bausteine_2".into()));
        assert_eq!(n("2024 Lager"), Some("_2024_lager".into()));
        assert_eq!(n("Größen"), Some("groessen".into()));
        assert_eq!(n("--"), None);
        assert!(Bibliotheksname::neu("a b").is_none());
    }
}
