//! Namen der Zeilen einer Auswahl oder eines Katalogs und ihre Schreibweise im Text.
//!
//! Eine Zeile heißt in der Praxis `6204`, `8.8`, `M10x1,5` oder `IPE 200`. Ihr Name ist
//! darum jeder Text ohne Anführungszeichen und Zeilenumbruch ([`ist_zeilenname`]);
//! Leerraum am Rand zählt nicht. Im Text steht er
//! - ohne Anführungszeichen, wenn er ein Bezeichner ist (ein Buchstabe, dann Buchstaben,
//!   Ziffern und `_`, wie der Name einer Größe): `S235`,
//! - sonst in Anführungszeichen: `"6204"`, `"IPE 200"`.
//!
//! `"M12"` und `M12` sind derselbe Name. Gelesen wird beides, geschrieben wird mit
//! [`geschrieben`]: Anführungszeichen genau dann, wenn der Name sie braucht
//! ([`braucht_anfuehrungszeichen`]). Die Namen im [`crate::Modell`], in Antworten und
//! Meldungen und die Namen, die Befehle entgegennehmen, sind immer ohne Anführungszeichen.
//!
//! Die einzige Stelle dieser Regel. Sie gilt überall, wo der Text eine Zeile nennt: in der
//! Zeile unter `catalog`, in der Liste nach `choice`, als Wahl in `point` und in `pick`
//! einer Frage, nach `is` in der Bedingung eines Falls und in der Zeile `per:` einer
//! Stufentabelle. Alle anderen Namen (Größen, Blöcke, Teile, Bausteine, Punkte, Fragen,
//! Kataloge) stehen nie in Anführungszeichen.
//!
//! Wo eine Zeile genannt wird, trennen `,`, `:`, `=` und Leerraum nur außerhalb von
//! Anführungszeichen ([`teile`], [`teile_einmal`], [`woerter`]).

use std::borrow::Cow;
use std::error::Error;
use std::fmt;

use crate::ausdruck::{gefaltet, ist_groessenname, kombinierendes_zeichen};
use crate::lesen::ist_schluesselwort;

/// Die Regel für Zeilennamen in einem Satz, für Meldungen (in der Sprache der Meldungen).
#[must_use]
pub fn regel() -> &'static str {
    t!(
        "ohne Anführungszeichen ein Buchstabe, dann Buchstaben, Ziffern und Unterstrich; in \
         Anführungszeichen jeder Text ohne Anführungszeichen und Zeilenumbruch, z. B. \"6204\"",
        "without quotes a letter, then letters, digits and underscore; in quotes any text \
         without quotes and line breaks, e.g. \"6204\""
    )
}

/// `true`, wenn `name` (ohne Anführungszeichen angegeben) eine Zeile benennen kann: nicht
/// leer, ohne Anführungszeichen, ohne Zeilenumbruch und, wie alle Namen, ohne
/// kombinierende Zeichen. Leerraum am Rand zählt nicht.
#[must_use]
pub fn ist_zeilenname(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && !name.contains(['"', '\n', '\r']) && kombinierendes_zeichen(name).is_none()
}

/// Wörter, die eine Bedingung gliedern und darum als Zeilenname in Anführungszeichen
/// stehen.
const BEDINGUNGSWOERTER: [&str; 3] = ["is", "and", "or"];

/// `true`, wenn der Name im Text in Anführungszeichen steht: Er ist kein Bezeichner, oder
/// er ist ein Wort, mit dem eine Zeile eigener Art beginnt (`else`, `end`, `block`) oder
/// das eine Bedingung gliedert (`is`, `and`, `or`).
#[must_use]
pub fn braucht_anfuehrungszeichen(name: &str) -> bool {
    let name = name.trim();
    !ist_groessenname(&gefaltet(name))
        || ist_schluesselwort(name)
        || BEDINGUNGSWOERTER.contains(&name)
}

/// Der Name, wie er im Text steht: in Anführungszeichen genau dann, wenn er sie braucht.
#[must_use]
pub fn geschrieben(name: &str) -> Cow<'_, str> {
    let name = name.trim();
    if braucht_anfuehrungszeichen(name) {
        Cow::Owned(format!("\"{name}\""))
    } else {
        Cow::Borrowed(name)
    }
}

/// Warum ein Stück Text kein Zeilenname ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Zeilennamenfehler {
    /// Nach dem öffnenden Anführungszeichen fehlt das schließende.
    Offen {
        /// Das Stück.
        text: String,
    },
    /// Zwischen den Anführungszeichen steht nichts: `""`.
    Leer,
    /// Vor oder hinter den Anführungszeichen steht noch Text, oder mitten im Namen steht
    /// ein Anführungszeichen.
    Unlesbar {
        /// Das Stück.
        text: String,
    },
    /// Der Name steht ohne Anführungszeichen und ist kein Bezeichner, etwa `6204`.
    OhneAnfuehrungszeichen {
        /// Der Name.
        name: String,
    },
}

impl fmt::Display for Zeilennamenfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offen { text } => schreibe!(
                f,
                "dem Zeilennamen {text} fehlt das schließende Anführungszeichen",
                "the row name {text} lacks the closing quote"
            ),
            Self::Leer => schreibe!(
                f,
                "der Zeilenname \"\" ist leer",
                "the row name \"\" is empty"
            ),
            Self::Unlesbar { text } => {
                let regel = regel();
                schreibe!(
                    f,
                    "{text} ist kein Zeilenname: Die Anführungszeichen umschließen den ganzen \
                 Namen ({regel})",
                    "{text} is not a row name: the quotes enclose the whole \
                 name ({regel})"
                )
            }
            Self::OhneAnfuehrungszeichen { name } => {
                let regel = regel();
                schreibe!(
                    f,
                    "der Zeilenname {name} braucht Anführungszeichen: \"{name}\" ({regel})",
                    "the row name {name} needs quotes: \"{name}\" ({regel})"
                )
            }
        }
    }
}

impl Error for Zeilennamenfehler {}

/// Ein Zeilenname, wie er im Text steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Geschrieben<'a> {
    /// Der Name ohne Anführungszeichen und ohne Leerraum am Rand; ein Stück des Texts.
    pub(crate) name: &'a str,
    /// Das ganze Stück mit seinen Anführungszeichen, ohne Leerraum am Rand.
    pub(crate) stueck: &'a str,
}

/// Liest einen Zeilennamen aus seinem Stück Text: mit Anführungszeichen jeder Text, ohne
/// ein Bezeichner.
pub(crate) fn lies(stueck: &str) -> Result<Geschrieben<'_>, Zeilennamenfehler> {
    let stueck = stueck.trim();
    let Some(nach) = stueck.strip_prefix('"') else {
        if stueck.contains('"') {
            return Err(Zeilennamenfehler::Unlesbar {
                text: stueck.to_owned(),
            });
        }
        if !ist_groessenname(&gefaltet(stueck)) {
            return Err(Zeilennamenfehler::OhneAnfuehrungszeichen {
                name: stueck.to_owned(),
            });
        }
        return Ok(Geschrieben {
            name: stueck,
            stueck,
        });
    };
    let Some((innen, danach)) = nach.split_once('"') else {
        return Err(Zeilennamenfehler::Offen {
            text: stueck.to_owned(),
        });
    };
    if !danach.is_empty() {
        return Err(Zeilennamenfehler::Unlesbar {
            text: stueck.to_owned(),
        });
    }
    let name = innen.trim();
    if name.is_empty() {
        return Err(Zeilennamenfehler::Leer);
    }
    Ok(Geschrieben { name, stueck })
}

/// Der Name in einem Stück Text, ohne Prüfung: ohne Leerraum am Rand und ohne die
/// Anführungszeichen, die ihn umschließen. Für das Suchen in Texten, die Fehler haben
/// können.
pub(crate) fn ohne_anfuehrungszeichen(stueck: &str) -> &str {
    let stueck = stueck.trim();
    stueck
        .strip_prefix('"')
        .map_or(stueck, |nach| nach.strip_suffix('"').unwrap_or(nach).trim())
}

/// Ob das Stück der Zeilenname `name` (gefaltet, ohne Anführungszeichen) ist.
pub(crate) fn ist_name(stueck: &str, name: &str) -> bool {
    gefaltet(ohne_anfuehrungszeichen(stueck)) == name
}

/// Die Bytes der Trenner in `text`, die außerhalb von Anführungszeichen stehen.
fn trennstellen(text: &str, trenner: char) -> impl Iterator<Item = usize> + '_ {
    let mut in_text = false;
    text.char_indices().filter_map(move |(i, z)| {
        if z == '"' {
            in_text = !in_text;
        }
        (z == trenner && !in_text).then_some(i)
    })
}

/// Die Stücke von `text` zwischen den Trennern außerhalb von Anführungszeichen, wie
/// `str::split`. Ohne Anführungszeichen im Text ist es `str::split`.
pub(crate) fn teile(text: &str, trenner: char) -> impl Iterator<Item = &str> {
    // Der häufige Fall kostet so nichts.
    let einfach = !text.contains('"');
    let mut stellen = trennstellen(text, trenner);
    let mut von = Some(0);
    let mut split = einfach.then(|| text.split(trenner));
    std::iter::from_fn(move || {
        if let Some(split) = &mut split {
            return split.next();
        }
        let anfang = von?;
        if let Some(i) = stellen.next() {
            von = Some(i + trenner.len_utf8());
            text.get(anfang..i)
        } else {
            von = None;
            text.get(anfang..)
        }
    })
}

/// Teilt `text` am ersten Trenner außerhalb von Anführungszeichen, wie `str::split_once`.
pub(crate) fn teile_einmal(text: &str, trenner: char) -> Option<(&str, &str)> {
    if !text.contains('"') {
        return text.split_once(trenner);
    }
    let i = trennstellen(text, trenner).next()?;
    Some((text.get(..i)?, text.get(i + trenner.len_utf8()..)?))
}

/// Die Wörter von `text`, durch Leerraum getrennt wie `str::split_whitespace`; Leerraum in
/// Anführungszeichen trennt nicht, `"IPE 200"` ist ein Wort.
pub(crate) fn woerter(text: &str) -> Vec<&str> {
    if !text.contains('"') {
        return text.split_whitespace().collect();
    }
    let mut woerter = Vec::new();
    let mut anfang = None;
    let mut in_text = false;
    for (i, z) in text.char_indices() {
        if z == '"' {
            in_text = !in_text;
        }
        match (anfang, z.is_whitespace() && !in_text) {
            (None, false) => anfang = Some(i),
            (Some(a), true) => {
                woerter.extend(text.get(a..i));
                anfang = None;
            }
            _ => {}
        }
    }
    if let Some(a) = anfang {
        woerter.extend(text.get(a..));
    }
    woerter
}

/// Der Text einer Bedingung in einheitlicher Schreibweise: Wörter durch ein Leerzeichen
/// getrennt, der Zeilenname nach `is` mit Anführungszeichen genau dann, wenn er sie
/// braucht. So heißt ein Fall gleich, ob im Text `"M12"` oder `M12` steht.
pub(crate) fn bedingung_geschrieben(text: &str) -> String {
    let mut nach_ist = false;
    let mut teile: Vec<Cow<'_, str>> = Vec::new();
    for wort in woerter(text) {
        teile.push(if nach_ist {
            geschrieben(ohne_anfuehrungszeichen(wort))
        } else {
            Cow::Borrowed(wort)
        });
        nach_ist = wort == "is";
    }
    teile.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anfuehrungszeichen_genau_wenn_noetig() {
        for (name, text) in [
            ("S235", "S235"),
            ("6204", "\"6204\""),
            ("8.8", "\"8.8\""),
            ("M10x1,5", "\"M10x1,5\""),
            ("IPE 200", "\"IPE 200\""),
            ("else", "\"else\""),
            ("is", "\"is\""),
        ] {
            assert_eq!(geschrieben(name), text);
            assert_eq!(lies(text).map(|g| g.name), Ok(name));
        }
        assert_eq!(lies("\"M12\"").map(|g| g.name), Ok("M12"));
        assert_eq!(lies(" \" a b \" ").map(|g| g.name), Ok("a b"));
    }

    #[test]
    fn fehler_beim_lesen() {
        assert!(matches!(
            lies("\"6204"),
            Err(Zeilennamenfehler::Offen { .. })
        ));
        assert_eq!(lies("\"\""), Err(Zeilennamenfehler::Leer));
        assert_eq!(lies("\"  \""), Err(Zeilennamenfehler::Leer));
        assert!(matches!(
            lies("\"a\" b"),
            Err(Zeilennamenfehler::Unlesbar { .. })
        ));
        assert!(matches!(
            lies("6204"),
            Err(Zeilennamenfehler::OhneAnfuehrungszeichen { .. })
        ));
    }

    #[test]
    fn trenner_in_anfuehrungszeichen_trennen_nicht() {
        let liste: Vec<&str> = teile("\"M10x1,5\", M12,\"a\"", ',').collect();
        assert_eq!(liste, ["\"M10x1,5\"", " M12", "\"a\""]);
        assert_eq!(teile("a,,b", ',').collect::<Vec<_>>(), ["a", "", "b"]);
        assert_eq!(teile("\"a\",", ',').collect::<Vec<_>>(), ["\"a\"", ""]);
        assert_eq!(teile_einmal("\"a:b\": 1", ':'), Some(("\"a:b\"", " 1")));
        assert_eq!(
            woerter("A is \"IPE 200\" and b"),
            ["A", "is", "\"IPE 200\"", "and", "b"]
        );
    }
}
