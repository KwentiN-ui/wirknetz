//! Textformat `.wn` lesen.
//!
//! ```text
//! groesse <name> [<einheit>] [waehlbar|abzudecken|unsicher] [<von>..<bis>] ["Beschreibung"]
//! block <Name>: <ausdruck> = <ausdruck>
//! block <Name>: <ausdruck> <= <ausdruck>
//! block <Name>: abhaengig a, b, c
//! block <Name>: waage a, b | c, d
//! block <Name>: staerke a^1 * b^-0.75 * c^2
//! punkt <Name>: a = 1.0, b = 2e3
//! daten <Name>: a, b
//! unschaerfe <Name>: 0.25, -
//! zeile <Name>: 21.5, 0.030±0.005
//! baustein <Name>
//! teil <name>: <Baustein> (innen = außen, ...)
//! ende
//! ```
//! `a >= b` wird als Ungleichung `b <= a` gespeichert.
//! Die eckigen Klammern um die Einheit stehen wörtlich im Text und sind Pflicht
//! (dimensionslos: `[1]`),
//! Art, Bereich und Beschreibung sind wahlweise und stehen in dieser Reihenfolge.
//! `#` leitet einen Kommentar ein (außer in einer Beschreibung), Leerzeilen sind erlaubt.
//! Größen dürfen in der Datei auch nach den Blöcken stehen, die sie benutzen:
//! Zuerst werden alle `groesse`-Zeilen gelesen, danach Blöcke, Punkte und Datenreihen.
//!
//! Eine Datenreihe beginnt mit `daten` und ihren Spalten. Danach, unter ihrem Namen:
//! wahlweise einmal `unschaerfe` mit der absoluten halben Breite je Spalte (`-` für keine
//! Angabe), und je Messung eine `zeile` mit einem Wert je Spalte. Eine Zelle darf ihre
//! eigene Unschärfe tragen: `0.030±0.005` (oder `0.030+-0.005`).
//!
//! Ein Baustein reicht von `baustein` bis `ende` und enthält nur `groesse`, `block` und
//! `teil`. Ein Teil verwendet einen Baustein, der vor ihm steht; seine Größen und Blöcke
//! heißen dann `teil.name`. Gleichgesetzte Größen in Klammern sind die Größen außen. Pfade
//! wie `s1.z1` stehen überall, wo ein Größenname steht. Den Baum der Teile und die
//! Herkunft jeder Größe gibt das [`Modell`] heraus.
//!
//! Schlüsselwörter mit Umlaut gehen in beiden Schreibweisen: `größe`, `wählbar`,
//! `unschärfe`, `abhängig`, `stärke` neben `groesse`, `waehlbar`, `unschaerfe`,
//! `abhaengig`, `staerke` ([`SCHREIBWEISEN`]). Namen dürfen Umlaute und griechische
//! Buchstaben enthalten, siehe [`crate::ausdruck`]. Doppelgänger wie `µ` (Mikro) und `μ`
//! (My) sind derselbe Name ([`crate::ausdruck::DOPPELGAENGER`]). In Formeln gelten
//! geschützte Leerzeichen, das Minuszeichen `−` und die Malpunkte `·` und `⋅` wie ihr
//! ASCII-Gegenstück ([`crate::ausdruck::FORMELZEICHEN`]).

use std::error::Error;
use std::fmt;

/// Schlüsselwörter mit Umlaut: Schreibweise ohne und mit Umlaut. Die einzige Stelle dieser
/// Zuordnung; gelesen wird immer über [`normalform`].
pub const SCHREIBWEISEN: [(&str, &str); 5] = [
    ("groesse", "größe"),
    ("waehlbar", "wählbar"),
    ("unschaerfe", "unschärfe"),
    ("abhaengig", "abhängig"),
    ("staerke", "stärke"),
];

/// Schlüsselwort in der Schreibweise ohne Umlaut; andere Wörter unverändert.
pub(crate) fn normalform(wort: &str) -> &str {
    SCHREIBWEISEN
        .iter()
        .find(|(_, mit)| *mit == wort)
        .map_or(wort, |(ohne, _)| ohne)
}

use std::collections::HashSet;

use crate::ausdruck::{self, FormelFehler};
use crate::baustein::{self, BausteinFehler, Vorlagen, Zeile};
use crate::modell::{
    Art, Bereich, Groesse, Inhalt, Modell, ModellBauer, ModellFehler, StaerkePort, Zelle,
};

/// Seite einer Gleichung oder Ungleichung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seite {
    /// Links vom Vergleichszeichen.
    Links,
    /// Rechts vom Vergleichszeichen.
    Rechts,
}

/// Ursache eines Lesefehlers.
#[derive(Debug, Clone, PartialEq)]
pub enum LeseUrsache {
    /// Die Zeile beginnt nicht mit einem bekannten Schlüsselwort.
    UnbekannteZeile {
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Nach `groesse` fehlt der Name.
    NameFehlt,
    /// Die Einheit in eckigen Klammern fehlt oder ist nicht geschlossen.
    EinheitFehlt,
    /// Die Einheit ist leer; dimensionslose Größen haben `[1]`.
    EinheitLeer,
    /// Ein Bereich `von..bis` enthält keine Zahl.
    BereichUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Beschreibung beginnt mit `"`, endet aber nicht damit.
    BeschreibungOffen,
    /// Am Ende der Zeile steht noch Text, der nicht passt.
    UnerwarteterText {
        /// Der übrige Text.
        text: String,
    },
    /// Nach dem Namen eines Blocks oder Punkts fehlt der Doppelpunkt.
    DoppelpunktFehlt,
    /// Der Inhalt eines Blocks ist weder Formel noch Schlüsselwort.
    UnbekannterInhalt {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Waage hat kein `|` zwischen den Seiten.
    WaageOhneTrenner,
    /// Ein Glied eines Stärke-Blocks ist nicht `name^zahl`.
    StaerkeUnlesbar {
        /// Das Glied.
        text: String,
    },
    /// Eine Größe ist nicht angelegt.
    UnbekannteGroesse {
        /// Der Name.
        name: String,
    },
    /// Ein Punkt nennt eine Größe, die nicht angelegt ist.
    UnbekannteGroesseImPunkt {
        /// Der Name.
        name: String,
    },
    /// Ein Wert eines Punkts ist nicht `name = zahl`.
    PunktwertUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// `unschaerfe` oder `zeile` nennt eine Datenreihe, die (noch) nicht mit `daten` angelegt ist.
    UnbekannteDatenreihe {
        /// Der Name.
        name: String,
    },
    /// Ein Wert einer Datenreihe ist weder Zahl noch `zahl±zahl` (in `unschaerfe`: Zahl oder `-`).
    DatenwertUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Seite einer Formel ist fehlerhaft.
    Formel {
        /// Welche Seite.
        seite: Seite,
        /// Der Fehler der Formel.
        fehler: FormelFehler,
    },
    /// Das Modell lehnt den Eintrag ab.
    Modell(ModellFehler),
    /// Fehler an Bausteinen und Teilen.
    Baustein(BausteinFehler),
}

/// Ein Lesefehler mit Zeilennummer (ab 1) und Ursache.
#[derive(Debug, Clone, PartialEq)]
pub struct LeseFehler {
    /// Zeilennummer, ab 1 gezählt.
    pub zeile: usize,
    /// Ursache.
    pub ursache: LeseUrsache,
}

impl fmt::Display for LeseUrsache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannteZeile { wort } => write!(
                f,
                "\"{wort}\": Zeile muss mit groesse, block, teil, punkt, daten, unschaerfe, zeile, baustein oder ende beginnen"
            ),
            Self::NameFehlt => write!(f, "Name der Größe fehlt"),
            Self::EinheitFehlt => write!(f, "Einheit in eckigen Klammern fehlt, etwa [m] oder [1]"),
            Self::EinheitLeer => write!(
                f,
                "Einheit ist leer, für dimensionslose Größen [1] schreiben"
            ),
            Self::BereichUnlesbar { text } => {
                write!(f, "Bereich \"{text}\" ist nicht von der Form von..bis")
            }
            Self::BeschreibungOffen => write!(f, "Beschreibung endet nicht mit \""),
            Self::UnerwarteterText { text } => write!(f, "unerwarteter Text \"{text}\""),
            Self::DoppelpunktFehlt => write!(f, "Doppelpunkt nach dem Namen fehlt"),
            Self::UnbekannterInhalt { text } => write!(
                f,
                "\"{text}\" ist weder Gleichung, Ungleichung noch abhaengig, waage oder staerke"
            ),
            Self::WaageOhneTrenner => write!(f, "Waage braucht | zwischen den Seiten"),
            Self::StaerkeUnlesbar { text } => {
                write!(f, "\"{text}\" ist nicht von der Form name^exponent")
            }
            Self::UnbekannteGroesse { name } => write!(f, "Größe \"{name}\" ist nicht angelegt"),
            Self::UnbekannteGroesseImPunkt { name } => {
                write!(f, "Punkt nennt Größe \"{name}\", die nicht angelegt ist")
            }
            Self::PunktwertUnlesbar { text } => {
                write!(f, "\"{text}\" ist nicht von der Form name = zahl")
            }
            Self::UnbekannteDatenreihe { name } => write!(
                f,
                "Datenreihe \"{name}\" ist nicht angelegt, zuerst daten {name}: ... schreiben"
            ),
            Self::DatenwertUnlesbar { text } => {
                write!(f, "\"{text}\" ist weder Zahl noch zahl±unschärfe")
            }
            Self::Formel { seite, fehler } => {
                let seite = match seite {
                    Seite::Links => "linke",
                    Seite::Rechts => "rechte",
                };
                write!(f, "{seite} Seite, {fehler}")
            }
            Self::Modell(fehler) => write!(f, "{fehler}"),
            Self::Baustein(fehler) => write!(f, "{fehler}"),
        }
    }
}

impl fmt::Display for LeseFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Zeile {}: {}", self.zeile, self.ursache)
    }
}

impl Error for LeseFehler {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.ursache {
            LeseUrsache::Formel { fehler, .. } => Some(fehler),
            LeseUrsache::Modell(fehler) => Some(fehler),
            LeseUrsache::Baustein(fehler) => Some(fehler),
            LeseUrsache::UnbekannteZeile { .. }
            | LeseUrsache::NameFehlt
            | LeseUrsache::EinheitFehlt
            | LeseUrsache::EinheitLeer
            | LeseUrsache::BereichUnlesbar { .. }
            | LeseUrsache::BeschreibungOffen
            | LeseUrsache::UnerwarteterText { .. }
            | LeseUrsache::DoppelpunktFehlt
            | LeseUrsache::UnbekannterInhalt { .. }
            | LeseUrsache::WaageOhneTrenner
            | LeseUrsache::StaerkeUnlesbar { .. }
            | LeseUrsache::UnbekannteGroesse { .. }
            | LeseUrsache::UnbekannteGroesseImPunkt { .. }
            | LeseUrsache::PunktwertUnlesbar { .. }
            | LeseUrsache::UnbekannteDatenreihe { .. }
            | LeseUrsache::DatenwertUnlesbar { .. } => None,
        }
    }
}

impl From<BausteinFehler> for LeseUrsache {
    fn from(fehler: BausteinFehler) -> Self {
        Self::Baustein(fehler)
    }
}

impl From<ModellFehler> for LeseUrsache {
    fn from(fehler: ModellFehler) -> Self {
        Self::Modell(fehler)
    }
}

/// Liest ein Modell aus dem Textformat.
///
/// # Errors
/// Der erste [`LeseFehler`] mit Zeilennummer und Ursache.
pub fn lies_modell(text: &str) -> Result<Modell, LeseFehler> {
    let zeilen: Vec<Zeile<'_>> = text
        .lines()
        .enumerate()
        .filter_map(|(nummer, zeile)| {
            let inhalt = ohne_kommentar(zeile).trim();
            if inhalt.is_empty() {
                return None;
            }
            let (wort, rest) = erstes_wort(inhalt);
            Some((nummer + 1, wort, rest))
        })
        .collect();

    let gliederung = baustein::gliedere(&zeilen)?;
    baustein::pruefe_kreise(&gliederung.bausteine)?;
    let mut vorlagen = Vorlagen::neu(&gliederung.bausteine);
    for roh in &gliederung.bausteine {
        let mut bauer = ModellBauer::neu();
        lies_bereich(&roh.zeilen, &mut bauer, &vorlagen)?;
        vorlagen.ablegen(&roh.name, bauer.fertig());
    }
    let mut bauer = ModellBauer::neu();
    lies_bereich(&gliederung.wurzel, &mut bauer, &vorlagen)?;
    Ok(bauer.fertig())
}

/// Liest einen Sichtbereich: das Modell selbst oder einen Baustein (dort sind Punkte und
/// Datenreihen schon ausgeschlossen).
fn lies_bereich(
    zeilen: &[Zeile<'_>],
    bauer: &mut ModellBauer,
    vorlagen: &Vorlagen,
) -> Result<(), LeseFehler> {
    let mit_zeile = |zeile: usize| move |ursache: LeseUrsache| LeseFehler { zeile, ursache };

    // Erster Durchgang: Größen, damit Blöcke sie unabhängig von der Reihenfolge finden.
    for &(zeile, wort, rest) in zeilen {
        match normalform(wort) {
            "groesse" => {
                let groesse = lies_groesse(rest).map_err(mit_zeile(zeile))?;
                bauer
                    .groesse(groesse)
                    .map_err(|f| mit_zeile(zeile)(f.into()))?;
            }
            "block" | "teil" | "punkt" | "daten" | "unschaerfe" | "zeile" => {}
            andere => {
                return Err(mit_zeile(zeile)(LeseUrsache::UnbekannteZeile {
                    wort: andere.to_owned(),
                }));
            }
        }
    }
    // Zweiter Durchgang: Teile in der Reihenfolge der Datei. Ein Teil darf beim
    // Gleichsetzen Größen früherer Teile nennen.
    let mut teile = HashSet::new();
    for &(zeile, wort, rest) in zeilen {
        if wort == "teil" {
            baustein::lies_teil(rest, zeile, bauer, vorlagen, &mut teile)
                .map_err(mit_zeile(zeile))?;
        }
    }
    // Dritter Durchgang: Blöcke, Punkte und Datenreihen.
    for &(zeile, wort, rest) in zeilen {
        let ergebnis = match normalform(wort) {
            "block" => lies_block(rest, bauer),
            "punkt" => lies_punkt(rest, bauer),
            "daten" => lies_daten(rest, bauer),
            "unschaerfe" => lies_unschaerfe(rest, bauer),
            "zeile" => lies_zeile(rest, bauer),
            _ => Ok(()),
        };
        ergebnis.map_err(mit_zeile(zeile))?;
    }
    Ok(())
}

/// Schneidet einen Kommentar ab. Ein `#` innerhalb von Anführungszeichen zählt nicht.
fn ohne_kommentar(zeile: &str) -> &str {
    let mut in_text = false;
    for (stelle, zeichen) in zeile.char_indices() {
        match zeichen {
            '"' => in_text = !in_text,
            '#' if !in_text => return zeile.get(..stelle).unwrap_or(zeile),
            _ => {}
        }
    }
    zeile
}

/// Erstes Wort und Rest (ohne führenden Leerraum).
fn erstes_wort(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    match text.split_once(char::is_whitespace) {
        Some((wort, rest)) => (wort, rest.trim_start()),
        None => (text, ""),
    }
}

/// Rest nach dem Schlüsselwort (in der Schreibweise ohne Umlaut angegeben), wenn `text`
/// mit ihm in einer seiner Schreibweisen als eigenem Wort beginnt.
fn nach_schluesselwort<'a>(text: &'a str, wort: &str) -> Option<&'a str> {
    let (erstes, rest) = erstes_wort(text);
    (normalform(erstes) == wort).then_some(rest)
}

fn lies_groesse(rest: &str) -> Result<Groesse, LeseUrsache> {
    let (name, rest) = erstes_wort(rest);
    if name.is_empty() {
        return Err(LeseUrsache::NameFehlt);
    }
    let rest = rest.strip_prefix('[').ok_or(LeseUrsache::EinheitFehlt)?;
    let (einheit, rest) = rest.split_once(']').ok_or(LeseUrsache::EinheitFehlt)?;
    let einheit = einheit.trim();
    if einheit.is_empty() {
        return Err(LeseUrsache::EinheitLeer);
    }
    let mut groesse = Groesse::neu(name, einheit);
    let mut rest = rest.trim_start();

    let (wort, danach) = erstes_wort(rest);
    let art = match normalform(wort) {
        "waehlbar" => Some(Art::Waehlbar),
        "abzudecken" => Some(Art::Abzudecken),
        "unsicher" => Some(Art::Unsicher),
        _ => None,
    };
    if let Some(art) = art {
        groesse = groesse.mit_art(art);
        rest = danach;
    }

    let (wort, danach) = erstes_wort(rest);
    if let Some((von, bis)) = wort.split_once("..") {
        let unlesbar = || LeseUrsache::BereichUnlesbar {
            text: wort.to_owned(),
        };
        let von: f64 = von.parse().map_err(|_| unlesbar())?;
        let bis: f64 = bis.parse().map_err(|_| unlesbar())?;
        groesse = groesse.mit_bereich(Bereich::neu(von, bis)?);
        rest = danach;
    }

    if let Some(text) = rest.strip_prefix('"') {
        let (beschreibung, danach) = text.split_once('"').ok_or(LeseUrsache::BeschreibungOffen)?;
        groesse = groesse.mit_beschreibung(beschreibung);
        rest = danach.trim_start();
    }

    if rest.is_empty() {
        Ok(groesse)
    } else {
        Err(LeseUrsache::UnerwarteterText {
            text: rest.to_owned(),
        })
    }
}

pub(crate) fn name_und_rest(rest: &str) -> Result<(&str, &str), LeseUrsache> {
    let (name, rest) = rest.split_once(':').ok_or(LeseUrsache::DoppelpunktFehlt)?;
    Ok((name.trim(), rest.trim()))
}

fn formel(
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
    text: &str,
    seite: Seite,
) -> Result<ausdruck::Ausdruck, LeseUrsache> {
    ausdruck::lies(text, &|name| finde(name))
        .map_err(|fehler| LeseUrsache::Formel { seite, fehler })
}

/// Liest `a = b`, `a <= b` oder `a >= b` (als `b <= a`). `None`, wenn kein Vergleichszeichen
/// vorkommt.
pub(crate) fn lies_vergleich(
    text: &str,
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
) -> Result<Option<Inhalt>, LeseUrsache> {
    let inhalt = if let Some((links, rechts)) = text.split_once(">=") {
        // a >= b ist b <= a.
        Inhalt::Ungleichung {
            links: formel(finde, rechts, Seite::Rechts)?,
            rechts: formel(finde, links, Seite::Links)?,
        }
    } else if let Some((links, rechts)) = text.split_once("<=") {
        Inhalt::Ungleichung {
            links: formel(finde, links, Seite::Links)?,
            rechts: formel(finde, rechts, Seite::Rechts)?,
        }
    } else if let Some((links, rechts)) = text.split_once('=') {
        Inhalt::Gleichung {
            links: formel(finde, links, Seite::Links)?,
            rechts: formel(finde, rechts, Seite::Rechts)?,
        }
    } else {
        return Ok(None);
    };
    Ok(Some(inhalt))
}

fn liste(bauer: &ModellBauer, text: &str) -> Result<Vec<crate::id::GroesseId>, LeseUrsache> {
    text.split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|name| {
            bauer
                .groesse_id(name)
                .ok_or_else(|| LeseUrsache::UnbekannteGroesse {
                    name: name.to_owned(),
                })
        })
        .collect()
}

fn staerke(bauer: &ModellBauer, text: &str) -> Result<Vec<StaerkePort>, LeseUrsache> {
    text.split('*')
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(|glied| {
            let (name, exponent) = match glied.split_once('^') {
                Some((name, exponent)) => {
                    let exponent: f64 =
                        exponent
                            .trim()
                            .parse()
                            .map_err(|_| LeseUrsache::StaerkeUnlesbar {
                                text: glied.to_owned(),
                            })?;
                    (name.trim(), exponent)
                }
                None => (glied, 1.0),
            };
            let groesse = bauer
                .groesse_id(name)
                .ok_or_else(|| LeseUrsache::UnbekannteGroesse {
                    name: name.to_owned(),
                })?;
            Ok(StaerkePort { groesse, exponent })
        })
        .collect()
}

fn lies_block(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let finde = |name: &str| bauer.groesse_id(name);
    let inhalt = if let Some(inhalt) = lies_vergleich(text, &finde)? {
        inhalt
    } else if let Some(liste_text) = nach_schluesselwort(text, "abhaengig") {
        Inhalt::Abhaengigkeit {
            ports: liste(bauer, liste_text)?,
        }
    } else if let Some(seiten) = nach_schluesselwort(text, "waage") {
        let (links, rechts) = seiten
            .split_once('|')
            .ok_or(LeseUrsache::WaageOhneTrenner)?;
        Inhalt::Richtung {
            links: liste(bauer, links)?,
            rechts: liste(bauer, rechts)?,
        }
    } else if let Some(glieder) = nach_schluesselwort(text, "staerke") {
        Inhalt::Staerke {
            ports: staerke(bauer, glieder)?,
        }
    } else {
        return Err(LeseUrsache::UnbekannterInhalt {
            text: text.to_owned(),
        });
    };
    bauer.block(name, inhalt)?;
    Ok(())
}

fn lies_punkt(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let werte =
        text.split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|eintrag| {
                let unlesbar = || LeseUrsache::PunktwertUnlesbar {
                    text: eintrag.to_owned(),
                };
                let (groesse, wert) = eintrag.split_once('=').ok_or_else(unlesbar)?;
                let groesse = groesse.trim();
                let wert: f64 = wert.trim().parse().map_err(|_| unlesbar())?;
                let id = bauer.groesse_id(groesse).ok_or_else(|| {
                    LeseUrsache::UnbekannteGroesseImPunkt {
                        name: groesse.to_owned(),
                    }
                })?;
                Ok((id, wert))
            })
            .collect::<Result<Vec<_>, LeseUrsache>>()?;
    bauer.punkt(name, werte)?;
    Ok(())
}

fn lies_daten(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let spalten = liste(bauer, text)?;
    bauer.datenreihe(name, spalten)?;
    Ok(())
}

fn reihe(
    bauer: &ModellBauer,
    rest: &str,
) -> Result<(crate::id::DatenreiheId, Vec<String>), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let id = bauer
        .datenreihe_id(name)
        .ok_or_else(|| LeseUrsache::UnbekannteDatenreihe {
            name: name.to_owned(),
        })?;
    let werte = text.split(',').map(|w| w.trim().to_owned()).collect();
    Ok((id, werte))
}

fn zahl(text: &str) -> Result<f64, LeseUrsache> {
    text.trim()
        .parse()
        .map_err(|_| LeseUrsache::DatenwertUnlesbar {
            text: text.trim().to_owned(),
        })
}

fn lies_unschaerfe(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (id, werte) = reihe(bauer, rest)?;
    let unschaerfe = werte
        .iter()
        .map(|w| {
            if w == "-" {
                Ok(None)
            } else {
                zahl(w).map(Some)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    bauer.datenreihe_unschaerfe(id, unschaerfe)?;
    Ok(())
}

fn lies_zeile(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (id, werte) = reihe(bauer, rest)?;
    let zellen = werte
        .iter()
        .map(|w| {
            let geteilt = w.split_once('±').or_else(|| w.split_once("+-"));
            match geteilt {
                Some((wert, unschaerfe)) => Ok(Zelle::neu(zahl(wert)?, Some(zahl(unschaerfe)?))),
                None => Ok(Zelle::neu(zahl(w)?, None)),
            }
        })
        .collect::<Result<Vec<_>, LeseUrsache>>()?;
    bauer.datenreihe_zeile(id, zellen)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modell::Art;

    fn fehler(text: &str) -> LeseFehler {
        lies_modell(text).unwrap_err()
    }

    const KOPF: &str = "groesse a [m]\ngroesse b [1]\n";

    #[test]
    fn liest_groesse_mit_allen_teilen() {
        let modell = lies_modell(
            "# Kommentar\n\ngroesse h_1 [mm] waehlbar 2..30 \"Höhe # mit Raute\" # Rest\n\
             groesse S [N] abzudecken\ngroesse t [K] 1..2\ngroesse u [N/mm^2] unsicher\n",
        )
        .unwrap();
        let h = modell.groesse(modell.groesse_id("h_1").unwrap()).unwrap();
        assert_eq!(h.einheit(), "mm");
        assert_eq!(h.art(), Some(Art::Waehlbar));
        assert_eq!(
            h.bereich().map(|b| (b.untere(), b.obere())),
            Some((2.0, 30.0))
        );
        assert_eq!(h.beschreibung(), Some("Höhe # mit Raute"));
        let s = modell.groesse(modell.groesse_id("S").unwrap()).unwrap();
        assert_eq!((s.art(), s.bereich()), (Some(Art::Abzudecken), None));
        let u = modell.groesse(modell.groesse_id("u").unwrap()).unwrap();
        assert_eq!(u.einheit(), "N/mm^2");
    }

    #[test]
    fn liest_alle_fuenf_inhalte() {
        let text = format!(
            "{KOPF}groesse c [1]\n\
             block Gleichung eins: a*b = c\n\
             block Ungleichung: a <= 2*b\n\
             block Abh: abhaengig a, c\n\
             block Waage: waage a | b, c\n\
             block Stark: staerke a^1 * b^-0.75 * c\n"
        );
        let modell = lies_modell(&text).unwrap();
        let inhalt = |n: &str| {
            modell
                .block(modell.block_id(n).unwrap())
                .unwrap()
                .inhalt()
                .clone()
        };
        assert!(matches!(inhalt("Gleichung eins"), Inhalt::Gleichung { .. }));
        assert!(matches!(inhalt("Ungleichung"), Inhalt::Ungleichung { .. }));
        assert!(matches!(inhalt("Abh"), Inhalt::Abhaengigkeit { ports } if ports.len() == 2));
        assert!(
            matches!(inhalt("Waage"), Inhalt::Richtung { links, rechts } if links.len() == 1 && rechts.len() == 2)
        );
        let Inhalt::Staerke { ports } = inhalt("Stark") else {
            panic!("Stärke erwartet");
        };
        let exponenten: Vec<f64> = ports.iter().map(|p| p.exponent).collect();
        assert_eq!(exponenten, vec![1.0, -0.75, 1.0]);
    }

    #[test]
    fn groesser_gleich_wird_getauscht() {
        let modell = lies_modell(&format!("{KOPF}block U: a >= 2*b\n")).unwrap();
        let block = modell.block(modell.block_id("U").unwrap()).unwrap();
        let Inhalt::Ungleichung { links, rechts } = block.inhalt() else {
            panic!("Ungleichung erwartet");
        };
        let a = modell.groesse_id("a").unwrap();
        assert_eq!(rechts, &crate::Ausdruck::Groesse(a));
        assert_eq!(links.groessen(), vec![modell.groesse_id("b").unwrap()]);
    }

    #[test]
    fn fehler_formel_zu_tief_oder_unendlich() {
        let tief = format!(
            "{KOPF}block X: a = {}b{}\n",
            "(".repeat(100_000),
            ")".repeat(100_000)
        );
        let f = fehler(&tief);
        assert_eq!(f.zeile, 3);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Formel {
                seite: Seite::Rechts,
                fehler: FormelFehler::ZuTief { .. }
            }
        ));
        let f = fehler(&format!("{KOPF}\nblock X: a = 1e400*b\n"));
        assert_eq!(f.zeile, 4);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Formel {
                seite: Seite::Rechts,
                fehler: FormelFehler::ZahlNichtEndlich { stelle: 1, .. }
            }
        ));
    }

    #[test]
    fn groessen_duerfen_nach_den_bloecken_stehen() {
        let modell = lies_modell("block B: a = 2*b\ngroesse a [m]\ngroesse b [m]\n").unwrap();
        assert_eq!(modell.bloecke().len(), 1);
    }

    #[test]
    fn fehler_doppelte_groesse() {
        let f = fehler("groesse a [m]\n\ngroesse a [s]\n");
        assert_eq!(f.zeile, 3);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::DoppelteGroesse { .. })
        ));
        assert_eq!(f.to_string(), "Zeile 3: Größe \"a\" ist doppelt angelegt");
    }

    #[test]
    fn fehler_doppelter_block() {
        let f = fehler(&format!("{KOPF}block X: a = b\nblock X: a = 2*b\n"));
        assert_eq!(f.zeile, 4);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::DoppelterBlock { .. })
        ));
    }

    #[test]
    fn fehler_doppelter_punkt() {
        let f = fehler(&format!("{KOPF}punkt P: a = 1\npunkt P: b = 2\n"));
        assert_eq!(f.zeile, 4);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::DoppelterPunkt { .. })
        ));
    }

    #[test]
    fn fehler_nicht_angelegte_groesse_in_formel() {
        let f = fehler(&format!("{KOPF}block X: a = b * q\n"));
        assert_eq!(f.zeile, 3);
        assert!(matches!(
            &f.ursache,
            LeseUrsache::Formel { seite: Seite::Rechts, fehler: FormelFehler::UnbekannteGroesse { name, .. } } if name == "q"
        ));
        assert_eq!(
            f.to_string(),
            "Zeile 3: rechte Seite, Zeichen 6: Größe \"q\" ist nicht angelegt"
        );
    }

    #[test]
    fn fehler_nicht_angelegte_groesse_in_liste() {
        let f = fehler(&format!("{KOPF}block X: waage a | q\n"));
        assert_eq!(f.zeile, 3);
        assert!(matches!(&f.ursache, LeseUrsache::UnbekannteGroesse { name } if name == "q"));
        let f = fehler(&format!("{KOPF}block X: staerke a^2 * q^-1\n"));
        assert!(matches!(&f.ursache, LeseUrsache::UnbekannteGroesse { name } if name == "q"));
    }

    #[test]
    fn fehler_leerer_block() {
        let f = fehler(&format!("{KOPF}\nblock Leer: abhaengig\n"));
        assert_eq!(f.zeile, 4);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::LeererBlock { .. })
        ));
        let f = fehler(&format!("{KOPF}block Konstant: 1 = 1\n"));
        assert_eq!(f.zeile, 3);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::LeererBlock { .. })
        ));
    }

    #[test]
    fn fehler_bereich_verkehrt() {
        let f = fehler("groesse a [m]\ngroesse b [m] 5..1\n");
        assert_eq!(f.zeile, 2);
        assert!(matches!(
            f.ursache,
            LeseUrsache::Modell(ModellFehler::BereichVerkehrt { .. })
        ));
    }

    #[test]
    fn fehler_punktwert_fuer_unbekannte_groesse() {
        let f = fehler(&format!("{KOPF}punkt P: a = 1, q = 2\n"));
        assert_eq!(f.zeile, 3);
        assert!(
            matches!(&f.ursache, LeseUrsache::UnbekannteGroesseImPunkt { name } if name == "q")
        );
    }

    #[test]
    fn fehler_der_schreibweise() {
        let zeile_und = |text: &str| {
            let f = fehler(text);
            (f.zeile, f.ursache)
        };
        assert!(matches!(
            zeile_und("gruesse a [m]"),
            (1, LeseUrsache::UnbekannteZeile { .. })
        ));
        assert!(matches!(
            zeile_und("groesse a m"),
            (1, LeseUrsache::EinheitFehlt)
        ));
        assert!(matches!(
            zeile_und("groesse a [ ]"),
            (1, LeseUrsache::EinheitLeer)
        ));
        assert!(matches!(
            zeile_und("groesse a [m] 1..x"),
            (1, LeseUrsache::BereichUnlesbar { .. })
        ));
        assert!(matches!(
            zeile_und("groesse a [m] \"offen"),
            (1, LeseUrsache::BeschreibungOffen)
        ));
        assert!(matches!(
            zeile_und("groesse a [m] zuviel"),
            (1, LeseUrsache::UnerwarteterText { .. })
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X a = b")),
            (3, LeseUrsache::DoppelpunktFehlt)
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X: a > b")),
            (3, LeseUrsache::UnbekannterInhalt { .. })
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X: waage a, b")),
            (3, LeseUrsache::WaageOhneTrenner)
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}block X: staerke a^x")),
            (3, LeseUrsache::StaerkeUnlesbar { .. })
        ));
        assert!(matches!(
            zeile_und(&format!("{KOPF}punkt P: a 1")),
            (3, LeseUrsache::PunktwertUnlesbar { .. })
        ));
    }

    #[test]
    fn liest_datenreihe() {
        let modell = lies_modell(&format!(
            "{KOPF}daten R: a, b\nunschaerfe R: -, 0.5\nzeile R: 1, 2\nzeile R: 3, 4±0.1\nzeile R: 5+-0.2, 6\n"
        ))
        .unwrap();
        let reihe = modell
            .datenreihe(modell.datenreihe_id("R").unwrap())
            .unwrap();
        assert_eq!(reihe.zeilenzahl(), 3);
        let zeilen: Vec<&[Zelle]> = reihe.zeilen().collect();
        let wirksam: Vec<(f64, Option<f64>)> = zeilen
            .iter()
            .flat_map(|z| z.iter().enumerate())
            .map(|(spalte, zelle)| (zelle.wert(), reihe.unschaerfe(spalte, zelle)))
            .collect();
        assert_eq!(
            wirksam,
            vec![
                (1.0, None),
                (2.0, Some(0.5)),
                (3.0, None),
                (4.0, Some(0.1)),
                (5.0, Some(0.2)),
                (6.0, Some(0.5)),
            ]
        );
    }

    #[test]
    fn fehler_in_datenreihen() {
        let zeile_und = |rest: &str| {
            let f = fehler(&format!("{KOPF}daten R: a, b\n{rest}"));
            (f.zeile, f.ursache)
        };
        assert!(matches!(
            zeile_und("zeile Q: 1, 2"),
            (4, LeseUrsache::UnbekannteDatenreihe { .. })
        ));
        assert!(matches!(
            zeile_und("zeile R: 1, x"),
            (4, LeseUrsache::DatenwertUnlesbar { .. })
        ));
        assert!(matches!(
            zeile_und("zeile R: 1"),
            (
                4,
                LeseUrsache::Modell(ModellFehler::FalscheWertezahl { .. })
            )
        ));
        assert!(matches!(
            zeile_und("zeile R: 1, 0"),
            (
                4,
                LeseUrsache::Modell(ModellFehler::DatenNichtPositiv { .. })
            )
        ));
        assert!(matches!(
            zeile_und("unschaerfe R: 1, 1\nunschaerfe R: 1, 1"),
            (
                5,
                LeseUrsache::Modell(ModellFehler::DoppelteUnschaerfe { .. })
            )
        ));
        assert!(matches!(
            zeile_und("daten S: a, a"),
            (4, LeseUrsache::Modell(ModellFehler::DoppelteSpalte { .. }))
        ));
    }
}
