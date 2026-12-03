//! Textformat `.wn` lesen.
//!
//! ```text
//! groesse <name> [<einheit>] [waehlbar|abzudecken|unsicher] [<von>..<bis>] [ganz|aus <wert>, ...] ["Beschreibung"]
//! auswahl <Name>: <zeile>, <zeile>, ...
//! katalog <Name>: <größe>, <größe>, ...
//!   <zeile>: <wert>, <wert>, ...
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
//! faelle <Name>:
//!   wenn <vergleich> [und <vergleich> ...]: <ausdruck> = <ausdruck>
//!   sonst: <ausdruck> = <ausdruck>
//! stufen <Name>: <größe> ueber <größe>
//!   bis <wert>: <wert>
//!   sonst: <wert>
//! kennlinie <Name>: <größe> ueber <größe>
//!   <stelle>: <wert>
//! ```
//! Ein Fallblock (`faelle`) und eine Stufentabelle (`stufen`) nehmen die direkt folgenden
//! Zeilen mit `wenn`, `sonst` beziehungsweise `bis`, `sonst` als ihre Fälle, siehe
//! [`crate::fall`]. Ein Vergleich ist `<`, `<=`, `>` oder `>=`; `bis g` heißt `<= g`.
//! `a >= b` wird als Ungleichung `b <= a` gespeichert. Eine Kennlinie (`kennlinie`) nimmt
//! die direkt folgenden Zeilen `<stelle>: <wert>` als Stützpunkte, siehe
//! [`crate::kennlinie`]; eine solche Zeile beginnt mit einer Ziffer, einem Vorzeichen oder
//! einem Punkt.
//! Die eckigen Klammern um die Einheit stehen wörtlich im Text und sind Pflicht
//! (dimensionslos: `[1]`),
//! Art, Bereich und Beschreibung sind wahlweise und stehen in dieser Reihenfolge.
//! `#` leitet einen Kommentar ein (außer in einer Beschreibung), Leerzeilen sind erlaubt.
//! Größen dürfen in der Datei auch nach den Blöcken stehen, die sie benutzen:
//! Zuerst werden alle `groesse`- und `auswahl`-Zeilen gelesen, dann die Kataloge, dann
//! die Teile, danach Blöcke, Punkte und Datenreihen.
//!
//! Eine Größe nimmt mit `ganz` nur ganze Zahlen ihres Bereichs an, mit `aus` nur die Werte
//! der Liste (streng steigend; ohne Bereich folgt er aus der Liste). Eine Auswahl ist eine
//! Größe ohne Zahl: Ihr Wert ist einer ihrer Zeilennamen, ein Punkt setzt ihn mit
//! `Werkstoff = S235`. Ein Katalog ist eine Auswahl, deren Zeilen (die direkt folgenden
//! Zeilen `<zeile>: <wert>, ...`) je Spaltengröße einen Wert tragen; er legt je Spalte einen
//! Block `Name (spalte)` an ([`crate::Inhalt::Katalogspalte`]). Spalten eines Katalogs sind
//! Größen dieses Sichtbereichs, keine Pfade in Teile.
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
pub const SCHREIBWEISEN: [(&str, &str); 7] = [
    ("groesse", "größe"),
    ("waehlbar", "wählbar"),
    ("unschaerfe", "unschärfe"),
    ("abhaengig", "abhängig"),
    ("staerke", "stärke"),
    ("faelle", "fälle"),
    ("ueber", "über"),
];

/// Schlüsselwort in der Schreibweise ohne Umlaut; andere Wörter unverändert.
pub(crate) fn normalform(wort: &str) -> &str {
    SCHREIBWEISEN
        .iter()
        .find(|(_, mit)| *mit == wort)
        .map_or(wort, |(ohne, _)| ohne)
}

use std::collections::HashSet;

use crate::ausdruck::{self, Ausdruck, FormelFehler, gefaltet, lies_zahl};
use crate::baustein::{self, BausteinFehler, Vorlagen, Zeile};
use crate::fall::{
    Bedingung, Faelle, Fall, FallFehler, Fallvergleich, Stufe, Stufengrenze, Stufenspalten,
    Stufentabelle, Vergleichsart,
};
use crate::id::{AuswahlId, GroesseId};
use crate::kennlinie::{Kennlinie, KennlinieFehler};
use crate::modell::{
    Art, Auswahl, Bereich, Groesse, Inhalt, Modell, ModellBauer, ModellFehler, StaerkePort,
    Wertemenge, Zeilenwahl, Zelle,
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
    /// Ein Fallblock oder eine Stufentabelle ohne Fall.
    FallblockLeer {
        /// Name des Blocks.
        name: String,
    },
    /// `sonst` steht nicht als letzter Fall (die Zeile ist die von `sonst`).
    SonstNichtZuletzt,
    /// Die Grenzen einer Stufentabelle steigen nicht streng.
    StufenNichtSteigend {
        /// Die Grenze dieser Zeile.
        grenze: f64,
        /// Die Grenze davor.
        vorher: f64,
    },
    /// Eine Bedingung ist nicht ein oder mehrere Vergleiche `<`, `<=`, `>`, `>=`, mit `und`
    /// verbunden.
    BedingungUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Fall hat keine Gleichung `a = b`.
    FallOhneGleichung {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Zeile mit `wenn`, `sonst` oder `bis` steht nicht unter einem passenden
    /// `faelle` oder `stufen`.
    FallzeileOhneBlock {
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Der Kopf einer Stufentabelle ist nicht `Name: größe ueber größe` mit oder ohne
    /// `je Auswahl`.
    StufenKopfUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Die Stützpunkte ergeben keine Kennlinie.
    Kennlinie(KennlinieFehler),
    /// Eine Zeile `<stelle>: <wert>` steht nicht unter einer Kennlinie.
    StuetzpunktOhneKennlinie {
        /// Der gelesene Text.
        text: String,
    },
    /// Die Liste nach `aus` ist keine Folge von Zahlen, mit Komma getrennt.
    ListeUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Eine Zeile eines Katalogs ist nicht `<zeile>: <wert>, ...`.
    KatalogzeileUnlesbar {
        /// Der gelesene Text.
        text: String,
    },
    /// Ein Punkt, eine Bedingung `ist` oder eine Spalte einer Stufentabelle nennt eine
    /// Zeile, die die Auswahl nicht hat.
    UnbekannteAuswahlzeile {
        /// Name der Auswahl.
        auswahl: String,
        /// Der Zeilenname.
        zeile: String,
    },
    /// `ist` oder `je` nennt etwas, das keine Auswahl ist, etwa eine Größe mit Zahl.
    KeineAuswahl {
        /// Der gelesene Name.
        name: String,
    },
    /// Die Zeile `je:` einer Stufentabelle nennt nicht genau die Zeilen der Auswahl, jede
    /// einmal.
    SpaltenUngleichAuswahl {
        /// Name der Auswahl.
        auswahl: String,
        /// Die gelesenen Spalten.
        spalten: String,
    },
    /// Eine Stufentabelle `je Auswahl` ohne Zeile `je:` als erste Zeile.
    JeZeileFehlt {
        /// Name der Auswahl.
        auswahl: String,
    },
    /// Eine Zeile einer Stufentabelle mit Spalten hat nicht je Spalte einen Wert.
    StufenzeileUnvollstaendig {
        /// Zahl der Spalten.
        erwartet: usize,
        /// Zahl der gelesenen Werte.
        gelesen: usize,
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
    #[expect(clippy::too_many_lines, reason = "eine Meldung je Variante")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannteZeile { wort } => write!(
                f,
                "\"{wort}\": Zeile muss mit groesse, auswahl, katalog, block, faelle, stufen, kennlinie, teil, punkt, daten, unschaerfe, zeile, baustein oder ende beginnen"
            ),
            Self::FallblockLeer { name } => write!(
                f,
                "\"{name}\" hat keinen Fall, darunter fehlen Zeilen mit wenn, bis oder sonst"
            ),
            Self::SonstNichtZuletzt => write!(f, "sonst muss der letzte Fall sein"),
            Self::StufenNichtSteigend { grenze, vorher } => write!(
                f,
                "Grenze {grenze} ist nicht größer als die Grenze {vorher} davor, die Grenzen müssen steigen"
            ),
            Self::BedingungUnlesbar { text } => write!(
                f,
                "\"{text}\" ist keine Bedingung: ein oder mehrere Vergleiche mit <, <=, > oder >=, verbunden mit und"
            ),
            Self::FallOhneGleichung { text } => {
                write!(f, "\"{text}\" ist keine Gleichung a = b")
            }
            Self::FallzeileOhneBlock { wort } => write!(
                f,
                "\"{wort}\" steht nicht unter faelle (wenn, sonst) oder stufen (je, bis, sonst)"
            ),
            Self::StufenKopfUnlesbar { text } => write!(
                f,
                "\"{text}\" ist nicht von der Form Name: größe ueber größe (je Auswahl)"
            ),
            Self::Kennlinie(fehler) => write!(f, "{fehler}"),
            Self::StuetzpunktOhneKennlinie { text } => write!(
                f,
                "\"{text}\" steht nicht unter einer Kennlinie (kennlinie Name: größe ueber größe)"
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
            Self::ListeUnlesbar { text } => write!(
                f,
                "\"{text}\" ist keine Liste von Zahlen, mit Komma getrennt"
            ),
            Self::KatalogzeileUnlesbar { text } => write!(
                f,
                "\"{text}\" ist keine Katalogzeile der Form Name: wert, wert, ..."
            ),
            Self::UnbekannteAuswahlzeile { auswahl, zeile } => {
                write!(f, "Auswahl \"{auswahl}\" hat keine Zeile \"{zeile}\"")
            }
            Self::KeineAuswahl { name } => write!(
                f,
                "\"{name}\" ist keine Auswahl; ist und je gehen nur mit einer Auswahl"
            ),
            Self::SpaltenUngleichAuswahl { auswahl, spalten } => write!(
                f,
                "die Spalten \"{spalten}\" sind nicht genau die Zeilen der Auswahl \"{auswahl}\", \
                 jede einmal"
            ),
            Self::JeZeileFehlt { auswahl } => write!(
                f,
                "die Stufentabelle je \"{auswahl}\" braucht als erste Zeile je: mit den \
                 Spalten"
            ),
            Self::StufenzeileUnvollstaendig { erwartet, gelesen } => write!(
                f,
                "die Zeile hat {gelesen} Werte, die Tabelle {erwartet} Spalten"
            ),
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
            LeseUrsache::Kennlinie(fehler) => Some(fehler),
            LeseUrsache::UnbekannteZeile { .. }
            | LeseUrsache::StuetzpunktOhneKennlinie { .. }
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
            | LeseUrsache::DatenwertUnlesbar { .. }
            | LeseUrsache::FallblockLeer { .. }
            | LeseUrsache::SonstNichtZuletzt
            | LeseUrsache::StufenNichtSteigend { .. }
            | LeseUrsache::BedingungUnlesbar { .. }
            | LeseUrsache::FallOhneGleichung { .. }
            | LeseUrsache::FallzeileOhneBlock { .. }
            | LeseUrsache::StufenKopfUnlesbar { .. }
            | LeseUrsache::ListeUnlesbar { .. }
            | LeseUrsache::KatalogzeileUnlesbar { .. }
            | LeseUrsache::UnbekannteAuswahlzeile { .. }
            | LeseUrsache::KeineAuswahl { .. }
            | LeseUrsache::SpaltenUngleichAuswahl { .. }
            | LeseUrsache::JeZeileFehlt { .. }
            | LeseUrsache::StufenzeileUnvollstaendig { .. } => None,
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

/// Ein gelesener Katalog vor dem Anlegen: Zeilennummer, Kopf und seine Zeilen.
type RohKatalog<'z, 'a> = (usize, &'a str, &'z [Zeile<'a>]);

/// Erster Durchgang: Größen und Auswahlen, damit Blöcke sie unabhängig von der Reihenfolge
/// finden. Die Zeilen eines Katalogs folgen direkt auf ihn; gibt je Katalog Zeilennummer,
/// Kopf und Zeilen zurück.
fn lies_groessen_und_auswahlen<'z, 'a>(
    zeilen: &'z [Zeile<'a>],
    bauer: &mut ModellBauer,
) -> Result<Vec<RohKatalog<'z, 'a>>, LeseFehler> {
    let mit_zeile = |zeile: usize| move |ursache: LeseUrsache| LeseFehler { zeile, ursache };
    let mut kataloge = Vec::new();
    let mut naechste = 0;
    while let Some(&(zeile, wort, rest)) = zeilen.get(naechste) {
        naechste += 1;
        match normalform(wort) {
            "groesse" => {
                let groesse = lies_groesse(rest).map_err(mit_zeile(zeile))?;
                bauer
                    .groesse(groesse)
                    .map_err(|f| mit_zeile(zeile)(f.into()))?;
            }
            "auswahl" => lies_auswahl(rest, bauer).map_err(mit_zeile(zeile))?,
            "katalog" => {
                let anfang = naechste;
                while zeilen
                    .get(naechste)
                    .is_some_and(|&(_, w, _)| !ist_schluesselwort(w))
                {
                    naechste += 1;
                }
                kataloge.push((
                    zeile,
                    rest,
                    zeilen.get(anfang..naechste).unwrap_or_default(),
                ));
            }
            "block" | "teil" | "punkt" | "daten" | "unschaerfe" | "zeile" | "faelle" | "stufen"
            | "kennlinie" => {}
            _ if Fallzeile::von(wort).is_some() || ist_stuetzpunkt(wort) => {}
            andere => {
                return Err(mit_zeile(zeile)(LeseUrsache::UnbekannteZeile {
                    wort: andere.to_owned(),
                }));
            }
        }
    }
    Ok(kataloge)
}

/// Liest einen Sichtbereich: das Modell selbst oder einen Baustein (dort sind Punkte und
/// Datenreihen schon ausgeschlossen).
fn lies_bereich(
    zeilen: &[Zeile<'_>],
    bauer: &mut ModellBauer,
    vorlagen: &Vorlagen,
) -> Result<(), LeseFehler> {
    let mit_zeile = |zeile: usize| move |ursache: LeseUrsache| LeseFehler { zeile, ursache };

    let kataloge = lies_groessen_und_auswahlen(zeilen, bauer)?;
    // Kataloge: Ihre Spalten sind jetzt alle angelegt, ihre Auswahlen stehen vor den Teilen.
    for (zeile, kopf, reihen) in kataloge {
        lies_katalog(zeile, kopf, reihen, bauer)?;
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
    // Dritter Durchgang: Blöcke, Punkte und Datenreihen. Ein Fallblock nimmt die direkt
    // folgenden Fallzeilen mit.
    let mut naechste = 0;
    while let Some(&(zeile, wort, rest)) = zeilen.get(naechste) {
        naechste += 1;
        let art = match normalform(wort) {
            "faelle" => Some(Blockart::Faelle),
            "stufen" => Some(Blockart::Stufen),
            _ => None,
        };
        if let Some(art) = art {
            let anfang = naechste;
            while let Some(&(_, w, _)) = zeilen.get(naechste) {
                if !Fallzeile::von(w).is_some_and(|z| z.passt_zu(art)) {
                    break;
                }
                naechste += 1;
            }
            let faelle = zeilen.get(anfang..naechste).unwrap_or_default();
            let finde = |name: &str| bauer.groesse_id(name);
            let auswahl = |name: &str| {
                let id = bauer.auswahl_id(name)?;
                Some((id, bauer.auswahl_von(id)?.clone()))
            };
            let namen = Namen {
                groesse: &finde,
                auswahl: &auswahl,
            };
            let fortsetzung: Vec<(&str, &str)> = faelle.iter().map(|&(_, w, r)| (w, r)).collect();
            let (name, inhalt) =
                lies_fallblock(art, rest, &fortsetzung, &namen).map_err(|(k, ursache)| {
                    let nummer = k
                        .checked_sub(1)
                        .and_then(|i| faelle.get(i))
                        .map_or(zeile, |&(n, _, _)| n);
                    LeseFehler {
                        zeile: nummer,
                        ursache,
                    }
                })?;
            bauer
                .block(name, Inhalt::Faelle(inhalt))
                .map_err(|f| mit_zeile(zeile)(f.into()))?;
            continue;
        }
        if normalform(wort) == "kennlinie" {
            let anfang = naechste;
            while zeilen
                .get(naechste)
                .is_some_and(|&(_, w, _)| ist_stuetzpunkt(w))
            {
                naechste += 1;
            }
            let punkte = zeilen.get(anfang..naechste).unwrap_or_default();
            let finde = |name: &str| bauer.groesse_id(name);
            let (name, inhalt) =
                lies_kennlinie(rest, punkte, &finde).map_err(|(nummer, ursache)| LeseFehler {
                    zeile: nummer.unwrap_or(zeile),
                    ursache,
                })?;
            bauer
                .block(name, Inhalt::Kennlinie(inhalt))
                .map_err(|f| mit_zeile(zeile)(f.into()))?;
            continue;
        }
        let ergebnis = match normalform(wort) {
            "block" => lies_block(rest, bauer),
            "punkt" => lies_punkt(rest, bauer),
            "daten" => lies_daten(rest, bauer),
            "unschaerfe" => lies_unschaerfe(rest, bauer),
            "zeile" => lies_zeile(rest, bauer),
            "auswahl" | "katalog" => Ok(()),
            _ if Fallzeile::von(wort).is_some() => Err(LeseUrsache::FallzeileOhneBlock {
                wort: wort.to_owned(),
            }),
            _ if ist_stuetzpunkt(wort) => Err(LeseUrsache::StuetzpunktOhneKennlinie {
                text: format!("{wort} {rest}").trim().to_owned(),
            }),
            _ => Ok(()),
        };
        ergebnis.map_err(mit_zeile(zeile))?;
    }
    Ok(())
}

/// Ob ein erstes Wort eine Zeile eigener Art beginnt (Schlüsselwort, Fallzeile oder
/// Stützpunkt); alle anderen Zeilen nach `katalog` sind seine Zeilen.
fn ist_schluesselwort(wort: &str) -> bool {
    matches!(
        normalform(wort),
        "groesse"
            | "auswahl"
            | "katalog"
            | "block"
            | "teil"
            | "punkt"
            | "daten"
            | "unschaerfe"
            | "zeile"
            | "faelle"
            | "stufen"
            | "kennlinie"
            | "baustein"
            | "ende"
    ) || Fallzeile::von(wort).is_some()
        || ist_stuetzpunkt(wort)
}

/// Liest `auswahl Name: zeile, zeile, ...`.
fn lies_auswahl(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let zeilen = text
        .split(',')
        .map(str::trim)
        .filter(|z| !z.is_empty())
        .map(str::to_owned)
        .collect();
    bauer.auswahl(name, zeilen)?;
    Ok(())
}

/// Liest einen Katalog: den Kopf `Name: spalte, ...` und seine Zeilen
/// `zeile: wert, ...` als (Zeilennummer, erstes Wort, Rest).
fn lies_katalog(
    zeile: usize,
    kopf: &str,
    reihen: &[Zeile<'_>],
    bauer: &mut ModellBauer,
) -> Result<(), LeseFehler> {
    let mit_zeile = |zeile: usize| move |ursache: LeseUrsache| LeseFehler { zeile, ursache };
    let (name, text) = name_und_rest(kopf).map_err(mit_zeile(zeile))?;
    let spalten = liste(&|n| bauer.groesse_id(n), text).map_err(mit_zeile(zeile))?;
    let mut eintraege = Vec::with_capacity(reihen.len());
    for &(nummer, wort, rest) in reihen {
        let ganz = format!("{wort} {rest}");
        let (zeilenname, werte) = ganz.split_once(':').ok_or_else(|| {
            mit_zeile(nummer)(LeseUrsache::KatalogzeileUnlesbar {
                text: ganz.trim().to_owned(),
            })
        })?;
        let werte = werte
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| stuetzwert(w, Seite::Rechts))
            .collect::<Result<Vec<f64>, _>>()
            .map_err(mit_zeile(nummer))?;
        eintraege.push((zeilenname.trim().to_owned(), werte));
    }
    // Ein Fehler einer Zeile (unvollständig, doppelt) gehört zu ihr, sonst zum Kopf.
    // Bei einer doppelten Zeile ist es ihr zweites Vorkommen.
    let fehlerzeile = |fehler: &ModellFehler| {
        let (name, vorkommen) = if let ModellFehler::DoppelteZeile { zeile: z, .. } = fehler {
            (z, 1)
        } else if let ModellFehler::KatalogzeileUnvollstaendig { zeile: z, .. }
        | ModellFehler::UngueltigeZeile { zeile: z, .. } = fehler
        {
            (z, 0)
        } else {
            return zeile;
        };
        reihen
            .iter()
            .zip(&eintraege)
            .filter(|(_, (n, _))| gefaltet(n.trim()) == name.as_str())
            .nth(vorkommen)
            .map_or(zeile, |((n, _, _), _)| *n)
    };
    bauer
        .katalog(name, &spalten, &eintraege)
        .map_err(|f| mit_zeile(fehlerzeile(&f))(f.into()))?;
    Ok(())
}

/// Ob eine Zeile mit diesem ersten Wort ein Stützpunkt `<stelle>: <wert>` ist: Sie beginnt
/// mit einer Ziffer, einem Vorzeichen oder einem Punkt.
fn ist_stuetzpunkt(wort: &str) -> bool {
    wort.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.'))
}

/// Eine Zahl eines Stützpunkts: zuerst als einfache Zahl, sonst wie ein Wert in einem Punkt
/// (etwa `1e-3`, `2*pi`).
fn stuetzwert(text: &str, seite: Seite) -> Result<f64, LeseUrsache> {
    match text.trim().parse::<f64>() {
        Ok(zahl) if zahl.is_finite() => Ok(zahl),
        Ok(_) | Err(_) => stufenwert(text, seite),
    }
}

/// Liest eine Kennlinie: den Kopf `Name: y ueber x` und die Stützpunktzeilen als
/// (Zeilennummer, erstes Wort, Rest). Ein Fehler trägt die Zeile, `None` für den Kopf.
fn lies_kennlinie(
    kopf: &str,
    zeilen: &[Zeile<'_>],
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<(String, Kennlinie), (Option<usize>, LeseUrsache)> {
    let (name, rest) = name_und_rest(kopf).map_err(|u| (None, u))?;
    let (y, x) = ueberkopf(rest, rest, finde).map_err(|u| (None, u))?;
    let mut punkte = Vec::with_capacity(zeilen.len());
    for &(zeile, wort, rest) in zeilen {
        let punkt = || {
            // `0.01: 120` oder `0.01 : 120`: Der Doppelpunkt hängt am Wort oder steht im Rest.
            let (stelle, wert) = match wort.split_once(':') {
                Some((stelle, nach)) => (stelle, if nach.is_empty() { rest } else { nach }),
                None => (
                    wort,
                    rest.trim_start()
                        .strip_prefix(':')
                        .ok_or(LeseUrsache::DoppelpunktFehlt)?,
                ),
            };
            if wort
                .split_once(':')
                .is_some_and(|(_, nach)| !nach.is_empty())
                && !rest.is_empty()
            {
                return Err(LeseUrsache::UnerwarteterText {
                    text: rest.to_owned(),
                });
            }
            Ok((
                stuetzwert(stelle, Seite::Links)?,
                stuetzwert(wert, Seite::Rechts)?,
            ))
        };
        punkte.push(punkt().map_err(|u| (Some(zeile), u))?);
    }
    let kennlinie = Kennlinie::neu(y, x, &punkte).map_err(|fehler| {
        let zeile = match fehler {
            KennlinieFehler::NichtSteigend { punkt, .. }
            | KennlinieFehler::NichtEndlich { punkt } => zeilen.get(punkt).map(|&(z, _, _)| z),
            KennlinieFehler::ZuWenigPunkte { .. } => None,
        };
        (zeile, LeseUrsache::Kennlinie(fehler))
    })?;
    Ok((name.to_owned(), kennlinie))
}

/// Art eines Blocks mit Fallzeilen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blockart {
    /// `faelle`: Zeilen `wenn` und `sonst`.
    Faelle,
    /// `stufen`: Zeilen `bis` und `sonst`.
    Stufen,
}

/// Eine Zeile unter einem Fallblock, nach ihrem ersten Wort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fallzeile {
    Wenn,
    Bis,
    Je,
    Sonst,
}

impl Fallzeile {
    /// Art der Zeile nach dem ersten Wort; `sonst` darf den Doppelpunkt direkt tragen.
    fn von(wort: &str) -> Option<Self> {
        match wort {
            "wenn" => Some(Self::Wenn),
            "bis" => Some(Self::Bis),
            _ if wort
                .strip_prefix("je")
                .is_some_and(|r| r.is_empty() || r.starts_with(':')) =>
            {
                Some(Self::Je)
            }
            _ if wort
                .strip_prefix("sonst")
                .is_some_and(|r| r.is_empty() || r.starts_with(':')) =>
            {
                Some(Self::Sonst)
            }
            _ => None,
        }
    }

    fn passt_zu(self, art: Blockart) -> bool {
        match (self, art) {
            (Self::Sonst, _)
            | (Self::Wenn, Blockart::Faelle)
            | (Self::Bis | Self::Je, Blockart::Stufen) => true,
            (Self::Wenn, Blockart::Stufen) | (Self::Bis | Self::Je, Blockart::Faelle) => false,
        }
    }
}

/// Ein Fehler eines Fallblocks: 0 für den Kopf, sonst die Nummer der Fallzeile ab 1.
type Fallblockfehler = (usize, LeseUrsache);

/// Namen, die Fallzeilen kennen: Größen und Auswahlen.
pub(crate) struct Namen<'a> {
    /// Kennung einer Größe nach Namen.
    pub(crate) groesse: &'a dyn Fn(&str) -> Option<GroesseId>,
    /// Kennung und Auswahl nach Namen.
    pub(crate) auswahl: &'a dyn Fn(&str) -> Option<(AuswahlId, Auswahl)>,
}

/// Liest einen Fallblock oder eine Stufentabelle: den Kopf nach dem Schlüsselwort und die
/// Fallzeilen als (erstes Wort, Rest). Gibt Name und Fälle zurück.
pub(crate) fn lies_fallblock(
    art: Blockart,
    kopf: &str,
    zeilen: &[(&str, &str)],
    namen: &Namen<'_>,
) -> Result<(String, Faelle), Fallblockfehler> {
    let (name, rest) = name_und_rest(kopf).map_err(|u| (0, u))?;
    let faelle = match art {
        Blockart::Faelle => {
            if !rest.is_empty() {
                return Err((
                    0,
                    LeseUrsache::UnerwarteterText {
                        text: rest.to_owned(),
                    },
                ));
            }
            faelle_aus_zeilen(name, zeilen, namen)?
        }
        Blockart::Stufen => lies_stufen(name, rest, zeilen, namen)?,
    };
    Ok((name.to_owned(), faelle))
}

/// Ein Fehler beim Bilden der Fälle als Fehler des Fallblocks.
fn fallfehler(name: &str, fehler: FallFehler) -> Fallblockfehler {
    match fehler {
        FallFehler::Leer => (
            0,
            LeseUrsache::FallblockLeer {
                name: name.to_owned(),
            },
        ),
        FallFehler::SonstNichtZuletzt { fall } => (fall + 1, LeseUrsache::SonstNichtZuletzt),
        FallFehler::BedingungLeer { fall } => (
            fall + 1,
            LeseUrsache::BedingungUnlesbar {
                text: String::new(),
            },
        ),
    }
}

/// Die Zeilen `wenn` und `sonst` eines Fallblocks.
fn faelle_aus_zeilen(
    name: &str,
    zeilen: &[(&str, &str)],
    namen: &Namen<'_>,
) -> Result<Faelle, Fallblockfehler> {
    let mut faelle = Vec::with_capacity(zeilen.len());
    let mut sonst_in: Option<usize> = None;
    for (k, &(wort, rest)) in zeilen.iter().enumerate() {
        let nummer = k + 1;
        if let Some(s) = sonst_in {
            return Err((s, LeseUrsache::SonstNichtZuletzt));
        }
        let fall = match Fallzeile::von(wort) {
            Some(Fallzeile::Sonst) => {
                sonst_in = Some(nummer);
                sonst_fall(wort, rest, namen.groesse)
            }
            Some(Fallzeile::Wenn) => wenn_fall(rest, namen),
            Some(Fallzeile::Bis | Fallzeile::Je) | None => Err(LeseUrsache::FallzeileOhneBlock {
                wort: wort.to_owned(),
            }),
        }
        .map_err(|u| (nummer, u))?;
        faelle.push(fall);
    }
    Faelle::neu(faelle).map_err(|f| fallfehler(name, f))
}

/// Text nach einem Schlüsselwort, das den Doppelpunkt direkt tragen darf (`sonst:`, `je:`).
fn nach_doppelpunkt<'t>(
    wort: &str,
    rest: &'t str,
    schluessel: &str,
) -> Result<std::borrow::Cow<'t, str>, LeseUrsache> {
    let ohne = wort.strip_prefix(schluessel).unwrap_or_default();
    if ohne.is_empty() {
        return rest
            .trim_start()
            .strip_prefix(':')
            .map(std::borrow::Cow::Borrowed)
            .ok_or(LeseUrsache::DoppelpunktFehlt);
    }
    let ganz = format!("{ohne} {rest}");
    ganz.strip_prefix(':')
        .map(|t| std::borrow::Cow::Owned(t.to_owned()))
        .ok_or(LeseUrsache::DoppelpunktFehlt)
}

/// Spalten einer Stufentabelle `je Auswahl`: die Auswahl, je Spalte die Zeile der Auswahl
/// und ihr Name.
type Spaltenkopf = (AuswahlId, Vec<usize>, Vec<String>);

/// Liest eine Stufentabelle: Kopf `ziel ueber größe` oder `ziel ueber größe je Auswahl`,
/// bei Spalten zuerst die Zeile `je:`, dann Zeilen `bis` mit steigenden Grenzen und
/// höchstens zuletzt `sonst`.
fn lies_stufen(
    name: &str,
    kopf: &str,
    zeilen: &[(&str, &str)],
    namen: &Namen<'_>,
) -> Result<Faelle, Fallblockfehler> {
    let (ziel, ueber, je) = stufenkopf(kopf, namen).map_err(|u| (0, u))?;
    let mut erste = 0;
    let spalten: Option<Spaltenkopf> = match je {
        None => None,
        Some((auswahl_name, auswahl, a)) => {
            let je_zeile = zeilen
                .first()
                .filter(|(w, _)| Fallzeile::von(w) == Some(Fallzeile::Je));
            let Some(&(wort, rest)) = je_zeile else {
                return Err((
                    1,
                    LeseUrsache::JeZeileFehlt {
                        auswahl: auswahl_name,
                    },
                ));
            };
            erste = 1;
            let text = nach_doppelpunkt(wort, rest, "je").map_err(|u| (1, u))?;
            Some(spaltenkopf(&text, auswahl, &auswahl_name, &a).map_err(|u| (1, u))?)
        }
    };
    let spaltenzahl = spalten.as_ref().map_or(1, |(_, z, _)| z.len());
    let mut stufen = Vec::with_capacity(zeilen.len());
    let mut zeilennamen = Vec::with_capacity(zeilen.len());
    let mut sonst_in: Option<usize> = None;
    let mut letzte_grenze: Option<f64> = None;
    for (k, &(wort, rest)) in zeilen.iter().enumerate().skip(erste) {
        let nummer = k + 1;
        if let Some(s) = sonst_in {
            return Err((s, LeseUrsache::SonstNichtZuletzt));
        }
        let (zeilenname, stufe) = match Fallzeile::von(wort) {
            Some(Fallzeile::Sonst) => {
                sonst_in = Some(nummer);
                nach_doppelpunkt(wort, rest, "sonst").and_then(|werte| {
                    Ok((
                        "sonst".to_owned(),
                        Stufe {
                            grenze: Stufengrenze::Sonst,
                            werte: stufenwerte(&werte, spaltenzahl, spalten.is_some())?,
                        },
                    ))
                })
            }
            Some(Fallzeile::Bis) => {
                bis_stufe(rest, spaltenzahl, spalten.is_some(), &mut letzte_grenze)
            }
            Some(Fallzeile::Wenn | Fallzeile::Je) | None => Err(LeseUrsache::FallzeileOhneBlock {
                wort: wort.to_owned(),
            }),
        }
        .map_err(|u| (nummer, u))?;
        zeilennamen.push(zeilenname);
        stufen.push(stufe);
    }
    let (spalten, spaltennamen) = match spalten {
        Some((auswahl, zeilen, namen)) => (Some(Stufenspalten { auswahl, zeilen }), namen),
        None => (None, Vec::new()),
    };
    Faelle::aus_stufen(
        Stufentabelle::neu(ziel, ueber, spalten, stufen),
        &zeilennamen,
        &spaltennamen,
    )
    .map_err(|f| fallfehler(name, f))
}

/// Die Spalten der Zeile `je:`: genau die Zeilen der Auswahl, jede einmal.
fn spaltenkopf(
    text: &str,
    auswahl: AuswahlId,
    auswahl_name: &str,
    a: &Auswahl,
) -> Result<Spaltenkopf, LeseUrsache> {
    let ungleich = || LeseUrsache::SpaltenUngleichAuswahl {
        auswahl: auswahl_name.to_owned(),
        spalten: text.trim().to_owned(),
    };
    let mut zeilen = Vec::with_capacity(a.zeilen().len());
    let mut namen = Vec::with_capacity(a.zeilen().len());
    for spalte in text.split(',').map(str::trim) {
        let zeile = a
            .zeile(spalte)
            .ok_or_else(|| LeseUrsache::UnbekannteAuswahlzeile {
                auswahl: auswahl_name.to_owned(),
                zeile: spalte.to_owned(),
            })?;
        if zeilen.contains(&zeile) {
            return Err(ungleich());
        }
        zeilen.push(zeile);
        namen.push(spalte.to_owned());
    }
    if zeilen.len() != a.zeilen().len() {
        return Err(ungleich());
    }
    Ok((auswahl, zeilen, namen))
}

/// Die Werte einer Zeile einer Stufentabelle: mit Spalten durch Komma getrennt, je Spalte
/// einer; ohne Spalten genau einer.
fn stufenwerte(
    text: &str,
    spaltenzahl: usize,
    mit_spalten: bool,
) -> Result<Vec<Ausdruck>, LeseUrsache> {
    if !mit_spalten {
        return Ok(vec![Ausdruck::Zahl(stufenwert(text, Seite::Rechts)?)]);
    }
    let werte = text
        .split(',')
        .map(|w| stufenwert(w, Seite::Rechts).map(Ausdruck::Zahl))
        .collect::<Result<Vec<_>, _>>()?;
    if werte.len() != spaltenzahl {
        return Err(LeseUrsache::StufenzeileUnvollstaendig {
            erwartet: spaltenzahl,
            gelesen: werte.len(),
        });
    }
    Ok(werte)
}

/// Zeile `bis grenze: werte` einer Stufentabelle; die Grenzen steigen.
fn bis_stufe(
    rest: &str,
    spaltenzahl: usize,
    mit_spalten: bool,
    letzte_grenze: &mut Option<f64>,
) -> Result<(String, Stufe), LeseUrsache> {
    let (grenze_text, wert_text) = rest.split_once(':').ok_or(LeseUrsache::DoppelpunktFehlt)?;
    let grenze = stufenwert(grenze_text, Seite::Links)?;
    if let Some(vorher) = *letzte_grenze
        && grenze <= vorher
    {
        return Err(LeseUrsache::StufenNichtSteigend { grenze, vorher });
    }
    *letzte_grenze = Some(grenze);
    Ok((
        format!("bis {}", grenze_text.trim()),
        Stufe {
            grenze: Stufengrenze::Bis(grenze),
            werte: stufenwerte(wert_text, spaltenzahl, mit_spalten)?,
        },
    ))
}

/// Fall `sonst: gleichung`.
fn sonst_fall(
    wort: &str,
    rest: &str,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<Fall, LeseUrsache> {
    let nach = nach_doppelpunkt(wort, rest, "sonst")?;
    let (links, rechts) = gleichung(&nach, finde)?;
    Ok(Fall::neu("sonst", Bedingung::Sonst, links, rechts))
}

/// Fall `wenn bedingung: gleichung`.
fn wenn_fall(rest: &str, namen: &Namen<'_>) -> Result<Fall, LeseUrsache> {
    let (bedingung, nach) = rest.split_once(':').ok_or(LeseUrsache::DoppelpunktFehlt)?;
    let (vergleiche, ist) = lies_bedingung(bedingung, namen)?;
    let (links, rechts) = gleichung(nach, namen.groesse)?;
    let text = bedingung.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(Fall::neu(
        format!("wenn {text}"),
        Bedingung::Wenn { vergleiche, ist },
        links,
        rechts,
    ))
}

/// Liest einen Fallblock aus einem Text mit einer Zeile je Fall, etwa für einen
/// Zusatzblock. `None`, wenn die erste Zeile nicht mit `faelle` oder `stufen` beginnt.
///
/// # Errors
/// [`LeseUrsache`] wie beim Lesen eines Modells.
/// Liest eine Kennlinie aus einem Text `kennlinie Name: y ueber x` mit den Stützpunkten
/// darunter, einer je Zeile. `None`, wenn der Text nicht mit `kennlinie` beginnt.
pub(crate) fn lies_kennlinie_text(
    text: &str,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<Option<(String, Kennlinie)>, LeseUrsache> {
    let mut zeilen = text
        .lines()
        .map(|z| ohne_kommentar(z).trim())
        .filter(|z| !z.is_empty())
        .map(erstes_wort)
        .enumerate()
        .map(|(n, (wort, rest))| (n + 1, wort, rest));
    let Some((_, wort, kopf)) = zeilen.next() else {
        return Ok(None);
    };
    if normalform(wort) != "kennlinie" {
        return Ok(None);
    }
    let punkte: Vec<Zeile<'_>> = zeilen.collect();
    if let Some(&(_, wort, rest)) = punkte.iter().find(|(_, w, _)| !ist_stuetzpunkt(w)) {
        return Err(LeseUrsache::UnerwarteterText {
            text: format!("{wort} {rest}").trim().to_owned(),
        });
    }
    lies_kennlinie(kopf, &punkte, finde)
        .map(Some)
        .map_err(|(_, ursache)| ursache)
}

pub(crate) fn lies_fallblock_text(
    text: &str,
    namen: &Namen<'_>,
) -> Result<Option<(String, Faelle)>, LeseUrsache> {
    let mut zeilen = text
        .lines()
        .map(|z| ohne_kommentar(z).trim())
        .filter(|z| !z.is_empty())
        .map(erstes_wort);
    let Some((wort, kopf)) = zeilen.next() else {
        return Ok(None);
    };
    let art = match normalform(wort) {
        "faelle" => Blockart::Faelle,
        "stufen" => Blockart::Stufen,
        _ => return Ok(None),
    };
    let rest: Vec<(&str, &str)> = zeilen.collect();
    lies_fallblock(art, kopf, &rest, namen)
        .map(Some)
        .map_err(|(_, ursache)| ursache)
}

/// Die Auswahl nach `je` einer Stufentabelle: Name, Kennung und Auswahl.
type Je = (String, AuswahlId, Auswahl);

/// Kopf einer Stufentabelle `ziel ueber groesse` oder `ziel ueber groesse je Auswahl`:
/// die Kennungen beider Größen und die Auswahl der Spalten.
fn stufenkopf(
    text: &str,
    namen: &Namen<'_>,
) -> Result<(GroesseId, GroesseId, Option<Je>), LeseUrsache> {
    let woerter: Vec<&str> = text.split_whitespace().collect();
    let (vorn, je) = match woerter.as_slice() {
        [vorn @ .., je, auswahl] if normalform(je) == "je" => (vorn, Some(*auswahl)),
        vorn => (vorn, None),
    };
    let (ziel, ueber) = ueberkopf(&vorn.join(" "), text, namen.groesse)?;
    let je = match je {
        None => None,
        Some(name) => {
            let (kennung, auswahl) =
                (namen.auswahl)(name).ok_or_else(|| LeseUrsache::KeineAuswahl {
                    name: name.to_owned(),
                })?;
            Some((name.to_owned(), kennung, auswahl))
        }
    };
    Ok((ziel, ueber, je))
}

/// Kopf `y ueber x` einer Stufentabelle oder Kennlinie: die Kennungen beider Größen.
/// `ganz` ist der ganze Kopf für die Meldung.
fn ueberkopf(
    text: &str,
    ganz: &str,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<(GroesseId, GroesseId), LeseUrsache> {
    let unlesbar = || LeseUrsache::StufenKopfUnlesbar {
        text: ganz.to_owned(),
    };
    let mut woerter = text.split_whitespace();
    let (Some(ziel), Some(ueber), Some(groesse), None) = (
        woerter.next(),
        woerter.next(),
        woerter.next(),
        woerter.next(),
    ) else {
        return Err(unlesbar());
    };
    if normalform(ueber) != "ueber" {
        return Err(unlesbar());
    }
    let id = |name: &str| {
        finde(name).ok_or_else(|| LeseUrsache::UnbekannteGroesse {
            name: name.to_owned(),
        })
    };
    Ok((id(ziel)?, id(groesse)?))
}

/// Eine Zahl oder ein konstanter Ausdruck einer Stufentabelle.
fn stufenwert(text: &str, seite: Seite) -> Result<f64, LeseUrsache> {
    ausdruck::lies_zahl(text).map_err(|fehler| LeseUrsache::Formel { seite, fehler })
}

/// Die Gleichung eines Falls.
fn gleichung(
    text: &str,
    finde: &dyn Fn(&str) -> Option<GroesseId>,
) -> Result<(Ausdruck, Ausdruck), LeseUrsache> {
    match lies_vergleich(text, finde)? {
        Some(Inhalt::Gleichung { links, rechts }) => Ok((links, rechts)),
        Some(
            Inhalt::Ungleichung { .. }
            | Inhalt::Abhaengigkeit { .. }
            | Inhalt::Richtung { .. }
            | Inhalt::Staerke { .. }
            | Inhalt::Faelle(_)
            | Inhalt::Kennlinie(_)
            | Inhalt::Katalogspalte { .. },
        )
        | None => Err(LeseUrsache::FallOhneGleichung {
            text: text.trim().to_owned(),
        }),
    }
}

/// Liest eine Bedingung: Vergleiche `<`, `<=`, `>`, `>=` und Wahlen `Auswahl ist Zeile`,
/// mit `und` verbunden. Kein `=`, kein `oder`, je Vergleich genau ein Zeichen.
fn lies_bedingung(
    text: &str,
    namen: &Namen<'_>,
) -> Result<(Vec<Fallvergleich>, Vec<Zeilenwahl>), LeseUrsache> {
    let normal = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let unlesbar = || LeseUrsache::BedingungUnlesbar {
        text: normal.clone(),
    };
    let woerter: Vec<&str> = normal.split(' ').collect();
    if woerter.contains(&"oder") {
        return Err(unlesbar());
    }
    let mut vergleiche = Vec::new();
    let mut ist = Vec::new();
    for teil in woerter.split(|w| *w == "und") {
        if teil.contains(&"ist") {
            let [auswahl, "ist", zeile] = teil else {
                return Err(unlesbar());
            };
            let (kennung, a) =
                (namen.auswahl)(auswahl).ok_or_else(|| LeseUrsache::KeineAuswahl {
                    name: (*auswahl).to_owned(),
                })?;
            let nummer = a
                .zeile(zeile)
                .ok_or_else(|| LeseUrsache::UnbekannteAuswahlzeile {
                    auswahl: (*auswahl).to_owned(),
                    zeile: (*zeile).to_owned(),
                })?;
            ist.push(Zeilenwahl {
                auswahl: kennung,
                zeile: nummer,
            });
            continue;
        }
        let teil = teil.join(" ");
        let mut zeichen = teil
            .char_indices()
            .filter(|(_, z)| matches!(z, '<' | '>' | '='));
        let (Some((stelle, erstes)), weiter) = (zeichen.next(), zeichen.next()) else {
            return Err(unlesbar());
        };
        let (art, laenge) = match (erstes, weiter) {
            ('<', Some((s, '='))) if s == stelle + 1 => (Vergleichsart::KleinerGleich, 2),
            ('>', Some((s, '='))) if s == stelle + 1 => (Vergleichsart::GroesserGleich, 2),
            ('<', None) => (Vergleichsart::Kleiner, 1),
            ('>', None) => (Vergleichsart::Groesser, 1),
            _ => return Err(unlesbar()),
        };
        if laenge == 2 && zeichen.next().is_some() {
            return Err(unlesbar());
        }
        let links = teil.get(..stelle).ok_or_else(unlesbar)?;
        let rechts = teil.get(stelle + laenge..).ok_or_else(unlesbar)?;
        vergleiche.push(Fallvergleich {
            links: formel(namen.groesse, links, Seite::Links)?,
            art,
            rechts: formel(namen.groesse, rechts, Seite::Rechts)?,
        });
    }
    Ok((vergleiche, ist))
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

pub(crate) fn lies_groesse(rest: &str) -> Result<Groesse, LeseUrsache> {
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

    let (wort, danach) = erstes_wort(rest);
    if wort == "ganz" {
        groesse = groesse.mit_wertemenge(Wertemenge::Ganz);
        rest = danach;
    } else if wort == "aus" {
        let ende = danach.find('"').unwrap_or(danach.len());
        let (liste, danach) = danach.split_at(ende);
        let werte = liste
            .split(',')
            .map(|w| lies_zahl(w.trim()).ok())
            .collect::<Option<Vec<f64>>>()
            .ok_or_else(|| LeseUrsache::ListeUnlesbar {
                text: liste.trim().to_owned(),
            })?;
        groesse = groesse.mit_wertemenge(Wertemenge::Liste(werte.into()));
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

fn liste(
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
    text: &str,
) -> Result<Vec<crate::id::GroesseId>, LeseUrsache> {
    text.split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|name| {
            finde(name).ok_or_else(|| LeseUrsache::UnbekannteGroesse {
                name: name.to_owned(),
            })
        })
        .collect()
}

fn staerke(
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
    text: &str,
) -> Result<Vec<StaerkePort>, LeseUrsache> {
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
            let groesse = finde(name).ok_or_else(|| LeseUrsache::UnbekannteGroesse {
                name: name.to_owned(),
            })?;
            Ok(StaerkePort { groesse, exponent })
        })
        .collect()
}

/// Liest den Inhalt einer `block`-Zeile nach dem Doppelpunkt: Gleichung, Ungleichung,
/// `abhaengig`, `waage` oder `staerke`. `None` für einen anderen Text.
pub(crate) fn lies_inhalt(
    text: &str,
    finde: &dyn Fn(&str) -> Option<crate::id::GroesseId>,
) -> Result<Option<Inhalt>, LeseUrsache> {
    Ok(Some(if let Some(inhalt) = lies_vergleich(text, finde)? {
        inhalt
    } else if let Some(liste_text) = nach_schluesselwort(text, "abhaengig") {
        Inhalt::Abhaengigkeit {
            ports: liste(finde, liste_text)?,
        }
    } else if let Some(seiten) = nach_schluesselwort(text, "waage") {
        let (links, rechts) = seiten
            .split_once('|')
            .ok_or(LeseUrsache::WaageOhneTrenner)?;
        Inhalt::Richtung {
            links: liste(finde, links)?,
            rechts: liste(finde, rechts)?,
        }
    } else if let Some(glieder) = nach_schluesselwort(text, "staerke") {
        Inhalt::Staerke {
            ports: staerke(finde, glieder)?,
        }
    } else {
        return Ok(None);
    }))
}

fn lies_block(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let finde = |name: &str| bauer.groesse_id(name);
    let inhalt = lies_inhalt(text, &finde)?.ok_or_else(|| LeseUrsache::UnbekannterInhalt {
        text: text.to_owned(),
    })?;
    bauer.block(name, inhalt)?;
    Ok(())
}

fn lies_punkt(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let mut werte = Vec::new();
    let mut wahlen = Vec::new();
    for eintrag in text.split(',').map(str::trim).filter(|w| !w.is_empty()) {
        let unlesbar = || LeseUrsache::PunktwertUnlesbar {
            text: eintrag.to_owned(),
        };
        let (groesse, wert) = eintrag.split_once('=').ok_or_else(unlesbar)?;
        let (groesse, wert) = (groesse.trim(), wert.trim());
        if let Some(auswahl) = bauer.auswahl_id(groesse) {
            let zeile = bauer
                .auswahl_von(auswahl)
                .and_then(|a| a.zeile(wert))
                .ok_or_else(|| LeseUrsache::UnbekannteAuswahlzeile {
                    auswahl: groesse.to_owned(),
                    zeile: wert.to_owned(),
                })?;
            wahlen.push((auswahl, zeile));
            continue;
        }
        let wert: f64 = wert.parse().map_err(|_| unlesbar())?;
        let id =
            bauer
                .groesse_id(groesse)
                .ok_or_else(|| LeseUrsache::UnbekannteGroesseImPunkt {
                    name: groesse.to_owned(),
                })?;
        werte.push((id, wert));
    }
    bauer.punkt_mit_wahlen(name, werte, wahlen)?;
    Ok(())
}

fn lies_daten(rest: &str, bauer: &mut ModellBauer) -> Result<(), LeseUrsache> {
    let (name, text) = name_und_rest(rest)?;
    let spalten = liste(&|n| bauer.groesse_id(n), text)?;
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
