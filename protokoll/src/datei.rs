//! Dateien des Modellordners: Pfade, Stände, Text holen, prüfen und setzen, Meldungen
//! (Meilenstein 18, Teil A).
//!
//! Grundsätze: Der Text ist die einzige Wahrheit, der Dienst hält ihn. Ein
//! [`Ordnerstand`] ist der Zustand aller Dateien des Modellordners; jede Änderung nennt
//! den Stand, auf dem getippt wurde, eine veraltete wird abgelehnt. Gespeichert wird eine
//! Datei ohne eigenen Lesefehler; Folgefehler in Modellen, die sie nutzen, verhindern das
//! Speichern nicht.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::kennung::ModellName;

/// Endung der Dateien, die der Dienst führt.
pub const ENDUNG: &str = ".wn";

/// Pfad einer Datei relativ zum Modellordner, mit `/` auch unter Windows, Endung `.wn`.
/// Nur über [`DateiPfad::neu`] (oder geprüft beim Lesen von der Leitung) zu bauen; damit
/// zeigt jeder Pfad unter den Modellordner.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct DateiPfad(String);

/// Warum ein Text kein [`DateiPfad`] ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PfadFehler {
    /// Leer oder nur Endung.
    Leer,
    /// Endet nicht auf `.wn`.
    Endung,
    /// Beginnt mit `/` oder einem Laufwerk: Pfade sind relativ zum Modellordner.
    Absolut,
    /// Ein Glied ist leer, `.` oder `..`.
    Glied,
    /// Enthält `\`, `:` oder ein Steuerzeichen.
    Zeichen,
    /// Ein Glied beginnt mit `.` (versteckte Datei oder Zwischendatei des Dienstes).
    Versteckt,
}

impl fmt::Display for PfadFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Leer => t!("Der Dateiname ist leer", "The file name is empty"),
            Self::Endung => t!(
                "Der Dateiname muss auf .wn enden",
                "The file name must end in .wn"
            ),
            Self::Absolut => t!(
                "Der Pfad muss relativ zum Modellordner sein",
                "The path must be relative to the model folder"
            ),
            Self::Glied => t!(
                "Der Pfad darf keine leeren Glieder, „.“ oder „..“ enthalten",
                "The path must not contain empty parts, “.” or “..”"
            ),
            Self::Zeichen => t!(
                "Der Pfad darf weder \\ noch : noch Steuerzeichen enthalten",
                "The path must contain neither \\ nor : nor control characters"
            ),
            Self::Versteckt => t!(
                "Kein Glied des Pfads darf mit einem Punkt beginnen",
                "No part of the path may start with a dot"
            ),
        })
    }
}

impl std::error::Error for PfadFehler {}

impl DateiPfad {
    /// Prüft einen Pfad relativ zum Modellordner.
    ///
    /// # Errors
    /// [`PfadFehler`] nach der ersten verletzten Regel.
    pub fn neu(text: &str) -> Result<Self, PfadFehler> {
        if text.starts_with('/') {
            return Err(PfadFehler::Absolut);
        }
        if text
            .chars()
            .any(|c| c == '\\' || c == ':' || c.is_control())
        {
            return Err(PfadFehler::Zeichen);
        }
        let Some(stamm) = text.strip_suffix(ENDUNG) else {
            return Err(if text.is_empty() {
                PfadFehler::Leer
            } else {
                PfadFehler::Endung
            });
        };
        if stamm.is_empty() || stamm.ends_with('/') {
            return Err(PfadFehler::Leer);
        }
        for glied in text.split('/') {
            if glied.is_empty() || glied == "." || glied == ".." {
                return Err(PfadFehler::Glied);
            }
            if glied.starts_with('.') {
                return Err(PfadFehler::Versteckt);
            }
        }
        Ok(Self(text.to_owned()))
    }

    /// Der Pfad einer Datei für ein Modell: der Name mit Endung.
    ///
    /// # Errors
    /// Wie [`DateiPfad::neu`].
    pub fn aus_modell(name: &ModellName) -> Result<Self, PfadFehler> {
        Self::neu(&format!("{}{ENDUNG}", name.als_str()))
    }

    /// Der Pfad als Text.
    #[must_use]
    pub fn als_str(&self) -> &str {
        &self.0
    }

    /// Der Name des Modells in dieser Datei: der Pfad ohne Endung.
    #[must_use]
    pub fn modell(&self) -> ModellName {
        ModellName::neu(self.0.strip_suffix(ENDUNG).unwrap_or(&self.0))
    }

    /// Der Ordner der Datei mit abschließendem `/`; leer im Modellordner selbst.
    #[must_use]
    pub fn ordner(&self) -> &str {
        self.0
            .rfind('/')
            .map_or("", |i| self.0.get(..=i).unwrap_or(""))
    }

    /// Der Name der Bibliothek, wenn der Pfad in einer liegt (`@std/mechanik/feder.wn`
    /// gibt `std`). Dateien einer Bibliothek bringt die App mit; sie sind schreibgeschützt.
    #[must_use]
    pub fn bibliothek(&self) -> Option<&str> {
        self.0
            .split('/')
            .next()
            .and_then(|g| g.strip_prefix('@'))
            .filter(|_| self.0.contains('/'))
    }

    /// Der Pfad ohne `@name/` davor (`mechanik/feder.wn`); außerhalb einer Bibliothek der
    /// ganze Pfad.
    #[must_use]
    pub fn in_bibliothek(&self) -> &str {
        match self.bibliothek() {
            Some(name) => self.0.get(name.len() + 2..).unwrap_or(&self.0),
            None => &self.0,
        }
    }

    /// Die Glieder des Pfads (Ordner und Dateiname).
    pub fn glieder(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }
}

impl TryFrom<String> for DateiPfad {
    type Error = PfadFehler;
    fn try_from(text: String) -> Result<Self, PfadFehler> {
        Self::neu(&text)
    }
}

impl From<DateiPfad> for String {
    fn from(p: DateiPfad) -> Self {
        p.0
    }
}

impl fmt::Display for DateiPfad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Stand des Modellordners: steigt mit jeder gespeicherten Änderung, gleich von wo. Nur der
/// Dienst zählt ihn weiter; die App vergleicht und gibt ihn zurück.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Ordnerstand(u64);

impl Ordnerstand {
    /// Der Stand beim Start des Dienstes.
    pub const ANFANG: Self = Self(0);

    /// Der nächste Stand.
    #[must_use]
    pub fn naechster(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

impl fmt::Display for Ordnerstand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        schreibe!(f, "Stand {}", "Revision {}", self.0)
    }
}

/// Was eine Datei ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dateiart {
    /// Ein Modell: Es hat Elemente außerhalb von Bausteinen (oder ist leer).
    Modell,
    /// Eine Bibliothek: nur Bausteine und `import`.
    Bibliothek,
    /// Die Datei war nicht lesbar; Meldung des Betriebssystems.
    Unlesbar {
        /// Die Meldung.
        text: String,
    },
}

/// Eintrag des Verzeichnisses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateiEintrag {
    /// Pfad.
    pub pfad: DateiPfad,
    /// Modell oder Bibliothek.
    pub art: Dateiart,
    /// Zahl der eigenen Lesefehler in der Datei.
    pub eigene_fehler: usize,
    /// Zahl der Folgefehler in der Datei.
    pub folgefehler: usize,
}

/// Alle Dateien des Modellordners (auch in Unterordnern), nach Pfad sortiert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dateiliste {
    /// Stand, zu dem die Liste gehört.
    pub stand: Ordnerstand,
    /// Die Dateien.
    pub dateien: Vec<DateiEintrag>,
}

/// Ob eine Meldung für sich steht oder nur Folge einer anderen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Meldungsart {
    /// Eigener Fehler: verhindert das Speichern seiner Datei.
    Eigen,
    /// Folge eines anderen Fehlers (ein Name, dessen Element wegen eines eigenen Fehlers
    /// fehlt).
    Folge,
    /// Hinweis: hindert weder Speichern noch Rechnen (etwa ein Platz im
    /// Abschnitt `symbol` für eine Größe, die kein Anschluss ist).
    Hinweis,
}

/// Stelle im Text einer Datei, wie der Kern sie zählt: Zeile und Spalte ab 1, Spalte und
/// Länge in Zeichen (Unicode-Skalarwerten), nicht in Bytes und nicht in UTF-16-Einheiten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Textstelle {
    /// Zeile, ab 1.
    pub zeile: usize,
    /// Spalte des ersten Zeichens, ab 1.
    pub spalte: usize,
    /// Länge; 0 für eine Stelle zwischen zwei Zeichen.
    pub laenge: usize,
}

/// Ein Lesefehler des Kerns mit Datei, Stelle, Art und Satz.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meldung {
    /// Die Datei, in der die Stelle liegt.
    pub datei: DateiPfad,
    /// Die Stelle.
    pub stelle: Textstelle,
    /// Eigen oder Folge.
    pub art: Meldungsart,
    /// Der Satz des Kerns.
    pub satz: String,
    /// Ein Hinweis vom Bauen (Scheibe 5, Teil C): Die Oberfläche zeigt ihn als eigene,
    /// ruhige Gruppe und kann das Element wählen.
    #[serde(default)]
    pub bau: Option<Bauhinweis>,
}

/// Was ein Hinweis vom Bauen betrifft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bauhinweis {
    /// Das Element, `groesse:name` oder `baustein:name`.
    pub element: String,
    /// Der Baustein, in dessen Ebene es steht; `None`: oberste Ebene.
    pub baustein: Option<String>,
    /// Was der Hinweis meldet.
    pub art: Bauhinweisart,
}

/// Die Arten der Hinweise vom Bauen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bauhinweisart {
    /// Kein Block und kein Teil nennt die Größe.
    GroesseOhneVerwendung,
    /// Nur dieser Block nennt die Größe (leise: oft richtig).
    GroesseInEinemBlock {
        /// Der Block.
        block: String,
        /// Ist der Block eine Katalogspalte: der Katalog.
        #[serde(default)]
        katalog: Option<String>,
    },
    /// Kein Teil setzt den Baustein ein.
    BausteinOhneVerwendung,
    /// Die Größe hat keine Beschreibung in Anführungszeichen (leise).
    BeschreibungFehlt,
}

impl Bauhinweisart {
    /// Ob der Hinweis leise ist (nie eine Marke im Bild).
    #[must_use]
    pub fn leise(&self) -> bool {
        matches!(
            self,
            Self::GroesseInEinemBlock { .. } | Self::BeschreibungFehlt
        )
    }

    /// Ob der Editor den Hinweis unterstreicht. Was er unterstreicht, steht immer auch in
    /// der Meldungsliste; nur die Größe in einem Block (oft gewollt, an fast jedem Eingang
    /// und Ergebnis) steht allein dort.
    #[must_use]
    pub fn im_editor(&self) -> bool {
        !matches!(self, Self::GroesseInEinemBlock { .. })
    }
}

/// Text einer Datei holen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
}

/// Der Text einer Datei mit seinen Meldungen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateiText {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Stand, zu dem der Text gehört.
    pub stand: Ordnerstand,
    /// Der Text, Zeichen für Zeichen wie in der Datei (Zeilenenden, Tabulatoren).
    pub text: String,
    /// Meldungen beim Lesen dieser Datei, in Reihenfolge Datei, Stelle.
    pub meldungen: Vec<Meldung>,
}

/// Einen Text prüfen, ohne ihn zu speichern.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PruefAnfrage {
    /// Die Datei, für die der Text gedacht ist (bestimmt, wo `import` sucht).
    pub datei: DateiPfad,
    /// Der Text.
    pub text: String,
}

/// Ergebnis der Prüfung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pruefung {
    /// Stand, gegen den geprüft wurde (die genutzten Dateien).
    pub stand: Ordnerstand,
    /// Alle Meldungen des Kerns, in Reihenfolge Datei, Stelle.
    pub meldungen: Vec<Meldung>,
}

impl Pruefung {
    /// Ob der Text gespeichert würde: keine eigene Meldung in der geprüften Datei.
    #[must_use]
    pub fn speicherbar(&self, datei: &DateiPfad) -> bool {
        !self
            .meldungen
            .iter()
            .any(|m| m.art == Meldungsart::Eigen && &m.datei == datei)
    }
}

/// Einen Text setzen: speichern, wenn er keinen eigenen Fehler hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetzAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Der Stand, auf dem getippt wurde.
    pub stand: Ordnerstand,
    /// Der neue Text.
    pub text: String,
}

/// Meldungen einer Datei, die eine Änderung neu gelesen hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Neugelesen {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Ihre Meldungen beim Lesen, auch die in genutzten Dateien.
    pub meldungen: Vec<Meldung>,
}

/// Antwort auf das Setzen eines Texts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gesetzt {
    /// Geschrieben. Neuer Stand; die geänderte Datei und jedes Modell, das sie (auch
    /// mittelbar) nutzt, mit ihren Meldungen, die geänderte Datei zuerst.
    Gespeichert {
        /// Der neue Stand.
        stand: Ordnerstand,
        /// Die neu gelesenen Dateien.
        neu_gelesen: Vec<Neugelesen>,
    },
    /// Nicht geschrieben: Der Text hat eigene Fehler.
    EigeneFehler {
        /// Alle Meldungen des Texts.
        meldungen: Vec<Meldung>,
    },
    /// Nicht geschrieben: Seit dem genannten Stand hat sich der Ordner geändert.
    Veraltet {
        /// Der aktuelle Stand.
        stand: Ordnerstand,
    },
    /// Nicht geschrieben: Der Ordner ist nur lesend geöffnet.
    NurLesen,
}

/// Eine neue Datei anlegen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnlegeAnfrage {
    /// Der gewünschte Pfad, noch ungeprüft (so wie eingegeben).
    pub pfad: String,
}

/// Warum eine Datei nicht angelegt wurde.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnlegeFehler {
    /// Der Pfad ist ungültig.
    Pfad(PfadFehler),
    /// Unter dem Pfad liegt schon eine Datei.
    Vorhanden {
        /// Der Pfad.
        pfad: DateiPfad,
    },
    /// Der Dienst konnte nicht schreiben; Meldung des Betriebssystems.
    Schreiben {
        /// Die Meldung.
        text: String,
    },
    /// Der Ordner ist nur lesend geöffnet, oder der Pfad liegt in einer Bibliothek.
    NurLesen,
    /// Zum Kopieren: Die Datei liegt in keiner Bibliothek oder ist unbekannt.
    KeineBibliothek {
        /// Der Pfad.
        pfad: DateiPfad,
    },
    /// Seit dem genannten Stand hat sich der Ordner geändert.
    Veraltet {
        /// Der aktuelle Stand.
        stand: Ordnerstand,
    },
    /// Zum Umbenennen: Die Datei gibt es nicht (mehr).
    Unbekannt {
        /// Der Pfad.
        pfad: DateiPfad,
    },
}

impl fmt::Display for AnlegeFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pfad(p) => p.fmt(f),
            Self::Vorhanden { pfad } => {
                schreibe!(f, "{pfad} gibt es schon", "{pfad} already exists")
            }
            Self::Schreiben { text } => schreibe!(
                f,
                "Schreiben fehlgeschlagen: {text}",
                "Writing failed: {text}"
            ),
            Self::NurLesen => f.write_str(t!(
                "Der Ordner ist nur lesend geöffnet; nichts wird angelegt",
                "The folder is open read-only; nothing is created"
            )),
            Self::KeineBibliothek { pfad } => schreibe!(
                f,
                "{pfad} ist keine Datei einer Bibliothek",
                "{pfad} is not a library file"
            ),
            Self::Veraltet { stand } => schreibe!(
                f,
                "Der Ordner hat sich geändert ({stand}); bitte noch einmal",
                "The folder has changed ({stand}); please try again"
            ),
            Self::Unbekannt { pfad } => schreibe!(
                f,
                "{pfad} gibt es nicht (mehr)",
                "{pfad} does not exist (any more)"
            ),
        }
    }
}

/// Die neu angelegte Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Angelegt {
    /// Der Pfad.
    pub pfad: DateiPfad,
    /// Der neue Stand.
    pub stand: Ordnerstand,
}

/// Eine Datei einer Bibliothek (`@std/…`) als Kopie in den Modellordner übernehmen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KopieAnfrage {
    /// Die Datei der Bibliothek.
    pub datei: DateiPfad,
    /// Der Stand, auf dem die Oberfläche sie zeigt.
    pub stand: Ordnerstand,
}

/// Was „Als Kopie übernehmen“ getan hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kopiert {
    /// Die Kopie der gewählten Datei (`bibliothek/…` im Modellordner).
    pub pfad: DateiPfad,
    /// Alle angelegten Kopien: die gewählte Datei und was sie relativ importiert.
    pub kopien: Vec<DateiPfad>,
    /// Die Dateien des Modellordners, deren `import`-Zeilen jetzt auf die Kopien zeigen.
    pub umgestellt: Vec<DateiPfad>,
    /// Der neue Stand.
    pub stand: Ordnerstand,
}

/// Eine Datei des Modellordners umbenennen oder verschieben (ein Pfad mit `/` legt sie in
/// einen Unterordner). Jede `import`-Zeile des Modellordners, die sie meint, und ihre eigenen
/// relativen `import`-Zeilen ziehen mit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UmbenennAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Der neue Pfad, noch ungeprüft (so wie eingegeben; ohne Endung kommt `.wn` dazu).
    pub nach: String,
    /// Der Stand, auf dem die Oberfläche sie zeigt.
    pub stand: Ordnerstand,
}

/// Was das Umbenennen getan hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Umbenannt {
    /// Der alte Pfad.
    pub von: DateiPfad,
    /// Der neue Pfad.
    pub pfad: DateiPfad,
    /// Die anderen Dateien, deren `import`-Zeilen jetzt auf den neuen Pfad zeigen.
    pub umgestellt: Vec<DateiPfad>,
    /// Der neue Stand.
    pub stand: Ordnerstand,
}

/// Fehler einer Anfrage an eine bestehende Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateiFehler {
    /// Die Datei gibt es nicht (mehr).
    Unbekannt {
        /// Der Pfad.
        datei: DateiPfad,
    },
    /// Die Datei ist nicht lesbar; Meldung des Betriebssystems.
    Unlesbar {
        /// Die Meldung.
        text: String,
    },
    /// Der Dienst konnte nicht schreiben; Meldung des Betriebssystems. Nichts geändert.
    Schreiben {
        /// Die Meldung.
        text: String,
    },
}

impl fmt::Display for DateiFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unbekannt { datei } => {
                schreibe!(f, "{datei} gibt es nicht", "{datei} does not exist")
            }
            Self::Unlesbar { text } => {
                schreibe!(f, "Datei nicht lesbar: {text}", "File not readable: {text}")
            }
            Self::Schreiben { text } => schreibe!(
                f,
                "Schreiben fehlgeschlagen: {text}",
                "Writing failed: {text}"
            ),
        }
    }
}

/// Meldungen eines Modells holen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeldungsAnfrage {
    /// Die Datei des Modells.
    pub modell: DateiPfad,
}

/// Alle Meldungen eines Modells: eigene und Folgefehler aller Dateien, die es nutzt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modellmeldungen {
    /// Stand.
    pub stand: Ordnerstand,
    /// In Reihenfolge Datei (das Modell zuerst), Stelle.
    pub meldungen: Vec<Meldung>,
}

/// Auf welchem Stand eine Antwort gerechnet ist (A4). Jede rechnende Antwort trägt ihn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rechenstand {
    /// Der Stand des Ordners beim Beginn der Rechnung.
    pub stand: Ordnerstand,
    /// Ob das Modell zu diesem Stand Fehler hat; dann ist mit seinem letzten Stand ohne
    /// Fehler gerechnet.
    pub modell: Modellgueltigkeit,
}

impl Rechenstand {
    /// Ein Rechenstand ohne Fehler am Anfang, für Antworten, die nicht aus einem Ordner
    /// kommen (Tests, Platzhalter).
    pub const ANFANG: Self = Self {
        stand: Ordnerstand::ANFANG,
        modell: Modellgueltigkeit::Fehlerfrei,
    };
}

impl Default for Rechenstand {
    fn default() -> Self {
        Self::ANFANG
    }
}

/// Ob ein Modell zum aktuellen Stand fehlerfrei ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Modellgueltigkeit {
    /// Gerechnet mit dem Text dieses Stands.
    Fehlerfrei,
    /// Der Text hat Fehler; gerechnet mit dem letzten Stand ohne Fehler.
    LetzterGuterStand {
        /// Zahl der Meldungen des Modells zum aktuellen Stand.
        meldungen: usize,
        /// Die erste davon, für einen Hinweis über der Antwort.
        erste: Meldung,
    },
}

#[cfg(test)]
mod tests {

    use super::*;

    fn hin_und_zurueck<T: Serialize + for<'de> Deserialize<'de> + PartialEq + fmt::Debug>(x: &T) {
        let text = serde_json::to_string(x).unwrap();
        let zurueck: T = serde_json::from_str(&text).unwrap();
        assert_eq!(&zurueck, x, "{text}");
    }

    fn p(text: &str) -> DateiPfad {
        DateiPfad::neu(text).unwrap()
    }

    #[test]
    fn pfade_nur_unter_dem_modellordner() {
        assert_eq!(p("bibliothek/stufe.wn").ordner(), "bibliothek/");
        assert_eq!(p("kran.wn").ordner(), "");
        assert_eq!(
            p("bibliothek/stufe.wn").modell().als_str(),
            "bibliothek/stufe"
        );
        assert_eq!(p("messgerät_umlaute.wn").als_str(), "messgerät_umlaute.wn");
        for (text, fehler) in [
            ("", PfadFehler::Leer),
            (".wn", PfadFehler::Leer),
            ("a/.wn", PfadFehler::Leer),
            ("kran", PfadFehler::Endung),
            ("kran.txt", PfadFehler::Endung),
            ("/etc/x.wn", PfadFehler::Absolut),
            ("../x.wn", PfadFehler::Glied),
            ("a/../x.wn", PfadFehler::Glied),
            ("a//x.wn", PfadFehler::Glied),
            ("./x.wn", PfadFehler::Glied),
            ("a\\x.wn", PfadFehler::Zeichen),
            ("C:x.wn", PfadFehler::Zeichen),
            ("a\nb.wn", PfadFehler::Zeichen),
            (".x.wn", PfadFehler::Versteckt),
            ("a/.git/x.wn", PfadFehler::Versteckt),
        ] {
            assert_eq!(DateiPfad::neu(text), Err(fehler), "{text:?}");
        }
        // Von der Leitung wird ebenso geprüft.
        assert!(serde_json::from_str::<DateiPfad>("\"../x.wn\"").is_err());
        assert_eq!(
            serde_json::from_str::<DateiPfad>("\"a/b.wn\"").unwrap(),
            p("a/b.wn")
        );
    }

    /// Jede Variante jeder Anfrage und Antwort geht über die Leitung und kommt gleich zurück.
    #[test]
    #[expect(clippy::too_many_lines, reason = "eine Variante je Zeile")]
    fn jede_variante_ueber_die_leitung() {
        let stand = Ordnerstand::ANFANG.naechster();
        let meldung = |art| Meldung {
            datei: p("bibliothek/stufe.wn"),
            stelle: Textstelle {
                zeile: 3,
                spalte: 18,
                laenge: 2,
            },
            art,
            satz: "unbekannte Größe".into(),
            bau: None,
        };
        hin_und_zurueck(&Dateiliste {
            stand,
            dateien: vec![
                DateiEintrag {
                    pfad: p("kran.wn"),
                    art: Dateiart::Modell,
                    eigene_fehler: 0,
                    folgefehler: 1,
                },
                DateiEintrag {
                    pfad: p("b/s.wn"),
                    art: Dateiart::Bibliothek,
                    eigene_fehler: 2,
                    folgefehler: 0,
                },
                DateiEintrag {
                    pfad: p("x.wn"),
                    art: Dateiart::Unlesbar {
                        text: "Zugriff verweigert".into(),
                    },
                    eigene_fehler: 0,
                    folgefehler: 0,
                },
            ],
        });
        hin_und_zurueck(&TextAnfrage { datei: p("a.wn") });
        hin_und_zurueck(&DateiText {
            datei: p("a.wn"),
            stand,
            text: "quantity a [m] 0..\r\n\tquantity b [m] 0..".into(),
            meldungen: vec![meldung(Meldungsart::Eigen), meldung(Meldungsart::Folge)],
        });
        hin_und_zurueck(&PruefAnfrage {
            datei: p("a.wn"),
            text: "x".into(),
        });
        hin_und_zurueck(&Pruefung {
            stand,
            meldungen: vec![meldung(Meldungsart::Eigen)],
        });
        hin_und_zurueck(&SetzAnfrage {
            datei: p("a.wn"),
            stand,
            text: "x".into(),
        });
        for g in [
            Gesetzt::Gespeichert {
                stand,
                neu_gelesen: vec![Neugelesen {
                    datei: p("a.wn"),
                    meldungen: vec![meldung(Meldungsart::Folge)],
                }],
            },
            Gesetzt::EigeneFehler {
                meldungen: vec![meldung(Meldungsart::Eigen)],
            },
            Gesetzt::Veraltet { stand },
            Gesetzt::NurLesen,
        ] {
            hin_und_zurueck(&g);
        }
        hin_und_zurueck(&AnlegeAnfrage {
            pfad: "neu/x.wn".into(),
        });
        for f in [
            PfadFehler::Leer,
            PfadFehler::Endung,
            PfadFehler::Absolut,
            PfadFehler::Glied,
            PfadFehler::Zeichen,
            PfadFehler::Versteckt,
        ] {
            hin_und_zurueck(&Err::<Angelegt, _>(AnlegeFehler::Pfad(f)));
        }
        hin_und_zurueck(&Err::<Angelegt, _>(AnlegeFehler::Vorhanden {
            pfad: p("a.wn"),
        }));
        hin_und_zurueck(&Err::<Angelegt, _>(AnlegeFehler::Schreiben {
            text: "voll".into(),
        }));
        hin_und_zurueck(&Err::<Angelegt, _>(AnlegeFehler::NurLesen));
        hin_und_zurueck(&Ok::<_, AnlegeFehler>(Angelegt {
            pfad: p("a.wn"),
            stand,
        }));
        for f in [
            DateiFehler::Unbekannt { datei: p("a.wn") },
            DateiFehler::Unlesbar { text: "x".into() },
            DateiFehler::Schreiben { text: "x".into() },
        ] {
            hin_und_zurueck(&f);
        }
        hin_und_zurueck(&MeldungsAnfrage { modell: p("a.wn") });
        hin_und_zurueck(&Modellmeldungen {
            stand,
            meldungen: vec![meldung(Meldungsart::Folge)],
        });
        for modell in [
            Modellgueltigkeit::Fehlerfrei,
            Modellgueltigkeit::LetzterGuterStand {
                meldungen: 3,
                erste: meldung(Meldungsart::Eigen),
            },
        ] {
            hin_und_zurueck(&Rechenstand { stand, modell });
        }
    }
}
