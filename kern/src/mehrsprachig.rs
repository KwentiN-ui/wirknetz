//! Beschreibungen in mehreren Sprachen.
//!
//! Wo eine Beschreibung `"…"` steht (`quantity`, `port`, `domain`, `flow`, Werkzeugabschnitte,
//! `question`), darf statt des einen Texts ein Wörterbuch stehen: vor jedem Text eine
//! Sprachkennung.
//!
//! ```text
//! quantity c [N/mm] "Federsteifigkeit"                           # gilt für alle Sprachen
//! quantity c [N/mm] de "Federsteifigkeit" en "spring stiffness"  # je Sprache
//! ```
//!
//! Die Kennungen sind die von [`Sprache`]; eine weitere Sprache ist ein neuer Eintrag dort,
//! keine Formatänderung. Eine unbekannte oder doppelte Kennung und ein Text ohne Kennung
//! neben Texten mit Kennung sind Fehler ([`Beschreibungsfehler`]).
//!
//! Über `component` gelten die `#`-Zeilen direkt darüber als Beschreibung des Bausteins
//! ([`aus_kommentaren`]): `# de: …` und `# en: …` sind die Fassungen je Sprache, Zeilen
//! ohne Kennung gelten für alle.

use std::error::Error;
use std::fmt;

pub use wirknetz_sprache::Sprache;

/// Eine Beschreibung: ein Text für alle Sprachen oder ein Wörterbuch je Sprache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beschreibung {
    /// Ein Text ohne Kennung: gilt für alle Sprachen.
    Einzeln(String),
    /// Je Sprache ein Text, in der Reihenfolge des Texts; nie leer, keine Sprache doppelt.
    Je(Vec<(Sprache, String)>),
}

impl From<String> for Beschreibung {
    fn from(text: String) -> Self {
        Self::Einzeln(text)
    }
}

impl From<&str> for Beschreibung {
    fn from(text: &str) -> Self {
        Self::Einzeln(text.to_owned())
    }
}

impl Beschreibung {
    /// Der Text in `sprache`. Rückfall: der Text ohne Kennung, sonst die erste Sprache.
    #[must_use]
    pub fn in_sprache(&self, sprache: Sprache) -> &str {
        match self {
            Self::Einzeln(text) => text,
            Self::Je(liste) => liste
                .iter()
                .find(|(s, _)| *s == sprache)
                .or_else(|| liste.first())
                .map_or("", |(_, t)| t.as_str()),
        }
    }

    /// Der Text in der Sprache, in der wirknetz gerade spricht ([`wirknetz_sprache::jetzt`]).
    #[must_use]
    pub fn jetzt(&self) -> &str {
        self.in_sprache(wirknetz_sprache::jetzt())
    }

    /// Ob es einen eigenen Text für `sprache` gibt (ein Text ohne Kennung zählt für alle).
    #[must_use]
    pub fn hat(&self, sprache: Sprache) -> bool {
        match self {
            Self::Einzeln(_) => true,
            Self::Je(liste) => liste.iter().any(|(s, _)| *s == sprache),
        }
    }

    /// Die Texte mit ihrer Sprache; `None` für den Text ohne Kennung.
    pub fn texte(&self) -> impl Iterator<Item = (Option<Sprache>, &str)> + '_ {
        let (einzeln, je) = match self {
            Self::Einzeln(text) => (Some(text.as_str()), &[][..]),
            Self::Je(liste) => (None, liste.as_slice()),
        };
        einzeln
            .map(|t| (None, t))
            .into_iter()
            .chain(je.iter().map(|(s, t)| (Some(*s), t.as_str())))
    }

    /// Dieselbe Beschreibung mit `text` für `sprache`: Ein Text ohne Kennung wird ersetzt
    /// (eigene Modelle in einer Sprache), im Wörterbuch nur der Eintrag dieser Sprache; die
    /// übrigen bleiben.
    #[must_use]
    pub fn mit(&self, sprache: Sprache, text: &str) -> Self {
        match self {
            Self::Einzeln(_) => Self::Einzeln(text.to_owned()),
            Self::Je(liste) => {
                let mut liste = liste.clone();
                match liste.iter_mut().find(|(s, _)| *s == sprache) {
                    Some(eintrag) => text.clone_into(&mut eintrag.1),
                    None => liste.push((sprache, text.to_owned())),
                }
                Self::Je(liste)
            }
        }
    }

    /// Wie sie im Text steht: `"…"` oder `de "…" en "…"`.
    #[must_use]
    pub fn geschrieben(&self) -> String {
        match self {
            Self::Einzeln(text) => format!("\"{text}\""),
            Self::Je(liste) => liste
                .iter()
                .map(|(s, t)| format!("{} \"{t}\"", s.kuerzel()))
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

/// Ein Fehler in einer Beschreibung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Beschreibungsfehler {
    /// Das schließende `"` fehlt.
    Offen,
    /// Eine Kennung, die keine bekannte Sprache ist.
    UnbekannteSprache {
        /// Die Kennung, wie sie dasteht.
        kennung: String,
    },
    /// Eine Sprache steht zweimal.
    DoppelteSprache {
        /// Die Kennung, wie sie dasteht.
        kennung: String,
    },
    /// Ein Text ohne Kennung neben Texten mit Kennung.
    Gemischt,
}

impl fmt::Display for Beschreibungsfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bekannt = Sprache::ALLE
            .iter()
            .map(|s| format!("`{}`", s.kuerzel()))
            .collect::<Vec<_>>()
            .join(", ");
        match self {
            Self::Offen => schreibe!(
                f,
                "der Beschreibung fehlt das schließende \"",
                "the description lacks the closing \""
            ),
            Self::UnbekannteSprache { kennung } => schreibe!(
                f,
                "\"{kennung}\" ist keine bekannte Sprache; bekannt sind {bekannt}",
                "\"{kennung}\" is not a known language; known are {bekannt}"
            ),
            Self::DoppelteSprache { kennung } => schreibe!(
                f,
                "die Sprache \"{kennung}\" steht zweimal in der Beschreibung",
                "the language \"{kennung}\" appears twice in the description"
            ),
            Self::Gemischt => schreibe!(
                f,
                "vor jedem Text der Beschreibung steht eine Sprache ({bekannt}) oder vor keinem",
                "either every text of the description has a language ({bekannt}) or none has"
            ),
        }
    }
}

impl Error for Beschreibungsfehler {}

/// Ob `wort` wie eine Sprachkennung aussieht: zwei ASCII-Kleinbuchstaben.
fn ist_kennung(wort: &str) -> bool {
    wort.len() == 2 && wort.chars().all(|z| z.is_ascii_lowercase())
}

/// Byte, an dem in `text` eine Beschreibung beginnt: am ersten `"` oder an der Kennung
/// direkt davor (`de "…"`). `None` ohne `"`.
pub(crate) fn anfang(text: &str) -> Option<usize> {
    let quote = text.find('"')?;
    let davor = text.get(..quote).unwrap_or_default().trim_end();
    let wort_anfang = davor
        .rfind(|z: char| !z.is_ascii_alphabetic())
        .map_or(0, |i| i + 1);
    let wort = davor.get(wort_anfang..).unwrap_or_default();
    // Die Kennung ist ein eigenes Wort (Leerraum oder Anfang davor).
    let frei = wort_anfang == 0
        || davor
            .get(..wort_anfang)
            .is_some_and(|v| v.ends_with(char::is_whitespace));
    Some(if ist_kennung(wort) && frei {
        wort_anfang
    } else {
        quote
    })
}

/// Liest eine Beschreibung am Anfang von `rest` (Leerraum davor erlaubt): `"…"` oder ein
/// Wörterbuch `de "…" en "…"`. `Ok(None)`, wenn dort keine beginnt; sonst die
/// Beschreibung und der Rest dahinter. Ein Fehler kommt mit dem Stück, an dem er steht.
///
/// # Errors
/// [`Beschreibungsfehler`] mit dem Stück von `rest`.
pub(crate) fn lies(
    rest: &str,
) -> Result<Option<(Beschreibung, &str)>, (&str, Beschreibungsfehler)> {
    let mut rest = rest.trim_start();
    let mut einzeln: Option<&str> = None;
    let mut liste: Vec<(Sprache, String)> = Vec::new();
    let mut erstes = true;
    loop {
        let (kennung, nach) = if rest.starts_with('"') {
            (None, rest)
        } else {
            let ende = rest
                .find(|z: char| !z.is_ascii_alphabetic())
                .unwrap_or(rest.len());
            let (wort, nach) = rest.split_at(ende);
            let nach_trim = nach.trim_start();
            if !ist_kennung(wort) || !nach_trim.starts_with('"') {
                break;
            }
            (Some(wort), nach_trim)
        };
        let innen = nach.get(1..).unwrap_or_default();
        let Some((text, danach)) = innen.split_once('"') else {
            return Err((nach, Beschreibungsfehler::Offen));
        };
        let ganz = nach.get(..text.len() + 2).unwrap_or(nach);
        match kennung {
            None => {
                if !erstes {
                    return Err((ganz, Beschreibungsfehler::Gemischt));
                }
                einzeln = Some(text);
            }
            Some(wort) => {
                if einzeln.is_some() {
                    return Err((wort, Beschreibungsfehler::Gemischt));
                }
                let Some(sprache) = Sprache::ALLE.into_iter().find(|s| s.kuerzel() == wort) else {
                    return Err((
                        wort,
                        Beschreibungsfehler::UnbekannteSprache {
                            kennung: wort.to_owned(),
                        },
                    ));
                };
                if liste.iter().any(|(s, _)| *s == sprache) {
                    return Err((
                        wort,
                        Beschreibungsfehler::DoppelteSprache {
                            kennung: wort.to_owned(),
                        },
                    ));
                }
                liste.push((sprache, text.to_owned()));
            }
        }
        erstes = false;
        rest = danach.trim_start();
    }
    if let Some(text) = einzeln {
        return Ok(Some((Beschreibung::Einzeln(text.to_owned()), rest)));
    }
    if liste.is_empty() {
        return Ok(None);
    }
    Ok(Some((Beschreibung::Je(liste), rest)))
}

/// Die Beschreibung in einer Zeile (`quantity c [N/mm] de "…" en "…"`, ohne Kommentar),
/// falls sie eine lesbare hat.
#[must_use]
pub fn in_zeile(zeile: &str) -> Option<Beschreibung> {
    let ab = anfang(zeile)?;
    lies(zeile.get(ab..)?).ok()?.map(|(b, _)| b)
}

/// Die Beschreibung eines Bausteins aus den `#`-Zeilen direkt über `component`
/// (`zeilen` ohne `#`, in der Reihenfolge des Texts): `de: …` und `en: …` sind die
/// Fassungen je Sprache, Zeilen ohne Kennung gelten für alle Sprachen und stehen jeder
/// Fassung voran; Zeilen einer Fassung sind mit Zeilenumbrüchen verbunden. `None` ohne
/// Text.
#[must_use]
pub fn aus_kommentaren<'a>(zeilen: impl IntoIterator<Item = &'a str>) -> Option<Beschreibung> {
    let mut alle: Vec<&str> = Vec::new();
    let mut je: Vec<(Sprache, Vec<&str>)> = Vec::new();
    for zeile in zeilen {
        let zeile = zeile.trim();
        let sprache = zeile.split_once(':').and_then(|(k, t)| {
            let s = Sprache::ALLE
                .into_iter()
                .find(|s| s.kuerzel() == k.trim())?;
            Some((s, t.trim()))
        });
        match sprache {
            Some((s, text)) => match je.iter_mut().find(|(x, _)| *x == s) {
                Some((_, liste)) => liste.push(text),
                None => je.push((s, vec![text])),
            },
            None if !zeile.is_empty() => alle.push(zeile),
            None => {}
        }
    }
    let gemeinsam = alle.join("\n");
    if je.is_empty() {
        return (!gemeinsam.is_empty()).then_some(Beschreibung::Einzeln(gemeinsam));
    }
    Some(Beschreibung::Je(
        je.into_iter()
            .map(|(s, liste)| {
                let eigen = liste.join("\n");
                let text = if gemeinsam.is_empty() {
                    eigen
                } else {
                    format!("{gemeinsam}\n{eigen}")
                };
                (s, text)
            })
            .collect(),
    ))
}

/// Die Beschreibung des Bausteins (oder der Anschlussart) `name` in `text`: die `#`-Zeilen
/// direkt über seiner Zeile `component` (`connector`) ([`aus_kommentaren`]).
#[must_use]
pub fn ueber_baustein(text: &str, name: &str) -> Option<Beschreibung> {
    let zeilen: Vec<&str> = text.lines().collect();
    let kopf = zeilen.iter().position(|z| {
        let mut w = z.split_whitespace();
        matches!(w.next(), Some("component" | crate::anschlussart::CONNECTOR))
            && w.next() == Some(name)
    })?;
    let mut oben: Vec<&str> = zeilen
        .get(..kopf)
        .unwrap_or_default()
        .iter()
        .rev()
        .map(|z| z.trim())
        .take_while(|z| z.starts_with('#'))
        .map(|z| z.trim_start_matches('#').trim())
        .collect();
    oben.reverse();
    aus_kommentaren(oben)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lesen_und_schreiben() {
        let (b, rest) = lies(r#" de "Feder" en "spring" # x"#).unwrap().unwrap();
        assert_eq!(rest, "# x");
        assert_eq!(b.in_sprache(Sprache::En), "spring");
        assert_eq!(b.in_sprache(Sprache::De), "Feder");
        assert_eq!(b.geschrieben(), r#"de "Feder" en "spring""#);
        assert_eq!(
            b.mit(Sprache::En, "coil").geschrieben(),
            r#"de "Feder" en "coil""#
        );
        let (b, _) = lies(r#""Feder""#).unwrap().unwrap();
        assert_eq!(b.in_sprache(Sprache::En), "Feder");
        assert_eq!(lies("1..2").unwrap(), None);
        let (b, _) = lies(r#"en "spring""#).unwrap().unwrap();
        assert_eq!(b.in_sprache(Sprache::De), "spring");
    }

    #[test]
    fn fehler() {
        assert!(matches!(
            lies(r#"fr "ressort""#),
            Err(("fr", Beschreibungsfehler::UnbekannteSprache { .. }))
        ));
        assert!(matches!(
            lies(r#"de "a" de "b""#),
            Err(("de", Beschreibungsfehler::DoppelteSprache { .. }))
        ));
        assert!(matches!(
            lies(r#""a" en "b""#),
            Err(("en", Beschreibungsfehler::Gemischt))
        ));
        assert!(matches!(
            lies(r#"de "a" "b""#),
            Err((r#""b""#, Beschreibungsfehler::Gemischt))
        ));
        assert!(matches!(
            lies(r#"de "a"#),
            Err((_, Beschreibungsfehler::Offen))
        ));
    }

    #[test]
    fn anfang_findet_die_kennung() {
        assert_eq!(anfang(r#"x*2 de "a""#), Some(4));
        assert_eq!(anfang(r#"x*2 "a""#), Some(4));
        assert_eq!(anfang("x*2"), None);
    }

    #[test]
    fn kommentare() {
        let b = aus_kommentaren([
            "Feder nach DIN.",
            "de: Druckfeder",
            "en: compression spring",
        ])
        .unwrap();
        assert_eq!(
            b.in_sprache(Sprache::En),
            "Feder nach DIN.\ncompression spring"
        );
        assert_eq!(aus_kommentaren(["", " "]), None);
    }
}
