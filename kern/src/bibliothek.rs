//! Bausteine aus anderen Dateien: `import "pfad": Name, …`.
//!
//! ```text
//! import "bibliothek/stufe.wn": Stufe, Getriebe
//! import "lager.wn": *
//! ```
//! holt die genannten Bausteine einer anderen Datei, `*` alle ihre eigenen. Der Kern liest
//! selbst keine Dateien: [`crate::lies_modell_mit`] fragt eine [`Quelle`] nach dem Text zu
//! einem Pfad.
//!
//! - Pfade stehen in Anführungszeichen und gelten relativ zur importierenden Datei, getrennt
//!   mit `/` (auch unter Windows). `.` und `..` sind erlaubt, aber nicht über den Ordner der
//!   gelesenen Datei hinaus; absolute Pfade und `\` sind Fehler. Die Quelle bekommt den
//!   Pfad relativ zum Ordner der gelesenen Datei, ohne `.` und `..`.
//! - Die importierte Datei darf ein ganzes Modell sein: Von ihr zählen nur die genannten
//!   Bausteine und die Bausteine, die diese als Teile brauchen (aus derselben Datei oder
//!   aus Dateien, die sie selbst importiert). Alles andere in ihr wird nicht gelesen.
//! - Eine Datei sieht ihre eigenen Bausteine (die vor dem Teil stehen) und die, die sie
//!   importiert. Ein mit Namen importierter Baustein darf in der Datei selbst importiert
//!   sein; `*` holt nur die eigenen Bausteine der Datei.
//! - Kreise aus `import` sind ein Fehler, der den Kreis nennt.
//! - Dieselbe Datei über zwei Wege wird einmal gelesen; ihre Bausteine sind dieselben. Zwei
//!   verschiedene Bausteine gleichen Namens, die beide gebraucht werden, sind ein Fehler,
//!   der beide Dateien nennt.
//! - `import` steht nur außerhalb von Bausteinen.
//! - `Name as Anders` holt den Baustein `Name` unter dem Namen `Anders`: In der Datei
//!   heißt er nur so, und `Name` darf dort ein anderer Baustein sein. Liest das Modell
//!   ihn auch unter seinem eigenen Namen (weil ein anderer Baustein ihn als Teil braucht),
//!   ist er unter beiden Namen da.
//! - Ein Pfad, der mit `@name/` beginnt, meint eine Bibliothek (`@std/` die mitgelieferte
//!   Standardbibliothek): Er gilt nicht relativ zur Datei, sondern geht so an die Quelle,
//!   die ihre Bibliotheken kennt. `@name/` steht nur am Anfang, der Name ist ein
//!   Bezeichner, und `..` führt nicht aus der Bibliothek heraus. Eine Datei einer Bibliothek
//!   importiert relativ und bleibt dabei in ihr.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::error::Error;
use std::fmt;

use crate::ausdruck::gefaltet;
use crate::lesen::{LeseUrsache, erstes_wort};
use crate::textstelle::Datei;

/// Woher der Leser den Text einer genutzten Datei bekommt.
pub trait Quelle {
    /// Der Text der Datei unter `pfad` (relativ zum Ordner der gelesenen Datei, mit `/`);
    /// `None`, wenn es sie nicht gibt oder sie nicht lesbar ist.
    fn text(&self, pfad: &str) -> Option<String>;

    /// Die Pfade aller `.wn`-Dateien, die die Quelle kennt (wie bei [`Quelle::text`]
    /// relativ zum Ordner der gelesenen Datei, mit `/`), für Vorschläge hinter `import` und
    /// Korrekturen eines unbekannten Pfads. Eine Quelle, die ihre Dateien nicht aufzählen
    /// kann, gibt keine.
    fn pfade(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Eine Quelle ohne Dateien: Jede `import`-Zeile nennt eine fehlende Datei.
pub struct KeineQuelle;

impl Quelle for KeineQuelle {
    fn text(&self, _pfad: &str) -> Option<String> {
        None
    }
}

impl<S: std::hash::BuildHasher> Quelle for HashMap<String, String, S> {
    fn text(&self, pfad: &str) -> Option<String> {
        self.get(pfad).cloned()
    }

    fn pfade(&self) -> Vec<String> {
        let mut pfade: Vec<String> = self.keys().cloned().collect();
        pfade.sort();
        pfade
    }
}

impl Quelle for BTreeMap<String, String> {
    fn text(&self, pfad: &str) -> Option<String> {
        self.get(pfad).cloned()
    }

    fn pfade(&self) -> Vec<String> {
        self.keys().cloned().collect()
    }
}

/// Fehler an `import`-Zeilen und importierten Dateien, als [`LeseUrsache::Nutze`] gemeldet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NutzeFehler {
    /// Nach `import` steht nicht ein Pfad in Anführungszeichen.
    PfadFehlt,
    /// Nach dem Pfad fehlen `:` und die Namen der Bausteine.
    NamenFehlen {
        /// Der Pfad, wie er dasteht.
        pfad: String,
    },
    /// Ein Eintrag der Liste hinter `:` ist kein Name eines Bausteins (leer, mit
    /// Leerzeichen, `*` neben Namen).
    UngueltigerName {
        /// Der Eintrag, wie er dasteht.
        name: String,
    },
    /// Die importierte Datei hat keinen Baustein dieses Namens.
    UnbekannterBaustein {
        /// Der Name, wie er dasteht.
        name: String,
        /// Die Datei, relativ zum Ordner der gelesenen Datei.
        pfad: String,
    },
    /// Der Pfad ist leer, absolut oder enthält `\`.
    UngueltigerPfad {
        /// Der Pfad, wie er dasteht.
        pfad: String,
    },
    /// Der Pfad führt mit `..` über den Ordner der gelesenen Datei hinaus.
    UeberDieWurzel {
        /// Der Pfad, wie er dasteht.
        pfad: String,
    },
    /// `@name` steht nicht am Anfang, ist kein Bezeichner, oder `..` führt aus der
    /// Bibliothek heraus.
    Bibliothekspfad {
        /// Der Pfad, wie er dasteht.
        pfad: String,
    },
    /// Zwei Einträge einer Datei holen Bausteine unter demselben Namen.
    NameDoppelt {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Die Quelle kennt keine Datei der Bibliothek `@name/` am Anfang des Pfads: Das
    /// Projekt nennt sie nicht.
    BibliothekUnbekannt {
        /// Der Pfad, wie er dasteht.
        pfad: String,
        /// Die Namen der Bibliotheken, die die Quelle kennt, sortiert.
        bekannte: Vec<String>,
    },
    /// Die Quelle kennt die Datei nicht.
    DateiFehlt {
        /// Der Pfad relativ zum Ordner der gelesenen Datei.
        pfad: String,
    },
    /// Ein [`crate::quelltext::Quelltext`] hat die Datei nicht geladen: Sie kam erst mit
    /// einer Änderung ohne Quelle dazu (siehe [`crate::quelltext::Quelltext::fuege_ein_mit`]).
    DateiNichtGeladen {
        /// Der Pfad relativ zum Ordner der gelesenen Datei.
        pfad: String,
    },
    /// Dateien importieren sich im Kreis.
    Kreis {
        /// Die Dateien des Kreises (relativ zum Ordner der gelesenen Datei, die gelesene
        /// Datei selbst als leerer Pfad), die erste steht auch am Ende.
        dateien: Vec<String>,
    },
    /// Zwei verschiedene Bausteine gleichen Namens in zwei Dateien.
    BausteinInZweiDateien {
        /// Der Name, gefaltet.
        name: String,
        /// Die Datei des ersten und die des zweiten.
        dateien: Box<[String; 2]>,
    },
}

impl fmt::Display for NutzeFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let datei = |pfad: &str, gelesene: &str| {
            if pfad.is_empty() {
                gelesene.to_owned()
            } else {
                format!("\"{pfad}\"")
            }
        };
        match self {
            Self::PfadFehlt => schreibe!(
                f,
                "nach `import` fehlt der Pfad in Anführungszeichen, z. B. `import \"bibliothek/stufe.wn\": Stufe`",
                "after `import` the path in quotes is missing, e.g. `import \"bibliothek/stufe.wn\": Stufe`"
            ),
            Self::NamenFehlen { pfad } => schreibe!(
                f,
                "nach dem Pfad fehlen `:` und die Bausteine, z. B. `import \"{pfad}\": Stufe, Getriebe` oder `import \"{pfad}\": *` für alle",
                "after the path `:` and the components are missing, e.g. `import \"{pfad}\": Stufe, Getriebe` or `import \"{pfad}\": *` for all"
            ),
            Self::UngueltigerName { name } => schreibe!(
                f,
                "\"{name}\" ist kein Name eines Bausteins; Namen mit Komma trennen, `*` allein holt alle",
                "\"{name}\" is not a component name; separate names with commas, `*` alone imports all"
            ),
            Self::UnbekannterBaustein { name, pfad } => schreibe!(
                f,
                "in \"{pfad}\" gibt es keinen Baustein \"{name}\"",
                "\"{pfad}\" has no component \"{name}\""
            ),
            Self::UngueltigerPfad { pfad } => schreibe!(
                f,
                "Pfad \"{pfad}\" ist leer, absolut oder enthält \\; Pfade sind relativ und mit / getrennt",
                "path \"{pfad}\" is empty, absolute or contains \\; paths are relative and separated by /"
            ),
            Self::UeberDieWurzel { pfad } => schreibe!(
                f,
                "Pfad \"{pfad}\" führt mit .. über den Ordner der gelesenen Datei hinaus",
                "path \"{pfad}\" leads with .. beyond the folder of the read file"
            ),
            Self::Bibliothekspfad { pfad } => schreibe!(
                f,
                "Pfad \"{pfad}\": eine Bibliothek `@name/` steht nur am Anfang eines Pfads (z. B. `{STD}…`), und `..` führt nicht aus ihr heraus",
                "path \"{pfad}\": a library `@name/` only starts a path (e.g. `{STD}…`), and `..` does not lead out of it"
            ),
            Self::NameDoppelt { name } => schreibe!(
                f,
                "\"{name}\" wird in dieser Datei zweimal importiert; einen mit `as` umbenennen",
                "\"{name}\" is imported twice in this file; rename one with `as`"
            ),
            Self::BibliothekUnbekannt { pfad, bekannte } => {
                let name = bibliothek_von(pfad).unwrap_or_default();
                let liste = bekannte
                    .iter()
                    .map(|b| format!("@{b}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                schreibe!(
                    f,
                    "Die Bibliothek `@{name}` ist in diesem Projekt nicht eingetragen; in wirknetz.toml unter [libraries] eintragen: {name} = {{ path = \"../{name}\" }}. Bekannt: {liste}",
                    "the library `@{name}` is not registered in this project; add it to wirknetz.toml under [libraries]: {name} = {{ path = \"../{name}\" }}. Known: {liste}"
                )
            }
            Self::DateiFehlt { pfad } if bibliothek_von(pfad).is_some() => schreibe!(
                f,
                "Datei \"{pfad}\" gibt es nicht; die Bibliothek `@{}` kennt sie nicht",
                "file \"{pfad}\" does not exist; the library `@{}` does not know it",
                bibliothek_von(pfad).unwrap_or_default()
            ),
            Self::DateiFehlt { pfad } => schreibe!(
                f,
                "Datei \"{pfad}\" gibt es nicht; der Pfad gilt relativ zur Datei mit der Zeile import",
                "file \"{pfad}\" does not exist; the path is relative to the file with the import line"
            ),
            Self::DateiNichtGeladen { pfad } => schreibe!(
                f,
                "Datei \"{pfad}\" ist nicht geladen; mit einer Quelle einfügen oder neu lesen",
                "file \"{pfad}\" is not loaded; insert it with a source or read again"
            ),
            Self::Kreis { dateien } => {
                let kreis: Vec<String> = dateien
                    .iter()
                    .map(|d| datei(d, t!("die gelesene Datei", "the read file")))
                    .collect();
                schreibe!(
                    f,
                    "Dateien importieren sich im Kreis: {}",
                    "files import each other in a circle: {}",
                    kreis.join(" → ")
                )
            }
            Self::BausteinInZweiDateien { name, dateien } => {
                let [erste, zweite] = dateien.as_ref();
                schreibe!(
                    f,
                    "Baustein \"{name}\" steht in {} und in {}",
                    "component \"{name}\" is in {} and in {}",
                    datei(erste, t!("der gelesenen Datei", "the read file")),
                    datei(zweite, t!("der gelesenen Datei", "the read file"))
                )
            }
        }
    }
}

impl Error for NutzeFehler {}

impl From<NutzeFehler> for LeseUrsache {
    fn from(fehler: NutzeFehler) -> Self {
        Self::Nutze(fehler)
    }
}

/// Eine Datei, die das Modell liest.
pub(crate) struct Geladen<'t> {
    /// Pfad relativ zum Ordner der gelesenen Datei; leer für sie selbst.
    pub(crate) pfad: String,
    pub(crate) text: Cow<'t, str>,
    /// Nummern der Dateien, die sie importiert.
    pub(crate) nutzt: Vec<usize>,
    /// Ihre eigenen Bausteine in der Reihenfolge der Datei.
    pub(crate) eigene: Vec<Eigener>,
    /// Die Bausteine, die sie importiert: Name in dieser Datei (gefaltet) und Nummer der
    /// Datei, in der er steht.
    pub(crate) importiert: HashMap<String, usize>,
    /// Die importierten Bausteine, die hier anders heißen als in ihrer Datei: Name hier
    /// (gefaltet) und Name dort (gefaltet).
    pub(crate) aliase: HashMap<String, String>,
    /// Die eigenen Bausteine (gefaltet), die das Modell braucht. Bei der gelesenen Datei
    /// alle.
    pub(crate) gebraucht: HashSet<String>,
    /// Je gebrauchtem eigenen Baustein (gefaltet) die Namen (gefaltet), unter denen das
    /// Modell ihn liest: sein eigener und Aliase anderer Dateien.
    pub(crate) gelesen_als: HashMap<String, BTreeSet<String>>,
}

/// Ein Baustein einer Datei, wie ihn das Laden kennt.
pub(crate) struct Eigener {
    /// Sein Name, wie er dasteht.
    pub(crate) name: String,
    /// Sein Name, gefaltet.
    pub(crate) gefaltet: String,
    /// Die Bausteine seiner Teile, gefaltet.
    pub(crate) teile: Vec<String>,
    /// Seine erste und letzte Zeile (ab 1, mit `component` und `end`).
    pub(crate) zeilen: (usize, usize),
}

impl Geladen<'_> {
    fn hat(&self, name: &str) -> bool {
        self.eigene.iter().any(|e| e.gefaltet == name)
    }

    /// Ob die Zeile `nummer` in einem gebrauchten Baustein steht.
    pub(crate) fn in_gebrauchtem(&self, nummer: usize) -> bool {
        self.eigene.iter().any(|e| {
            self.gebraucht.contains(&e.gefaltet) && (e.zeilen.0..=e.zeilen.1).contains(&nummer)
        })
    }
}

/// Ein Fehler beim Laden, als Bytes in einer Datei, bis die Karten stehen.
pub(crate) struct Ladefehler {
    pub(crate) datei: usize,
    pub(crate) von: usize,
    pub(crate) bis: usize,
    pub(crate) ursache: NutzeFehler,
}

/// Alle Dateien eines Modells: die gelesene als erste, die importierten danach.
pub(crate) struct Ladung<'t> {
    pub(crate) dateien: Vec<Geladen<'t>>,
    /// Die Dateien so geordnet, dass jede nach allen steht, die sie importiert; die
    /// gelesene zuletzt.
    pub(crate) reihenfolge: Vec<usize>,
    pub(crate) fehler: Vec<Ladefehler>,
}

impl Ladung<'_> {
    /// Welche Datei welche Bausteine sieht.
    pub(crate) fn sicht(&self) -> Sicht {
        Sicht(self.dateien.iter().map(|d| d.importiert.clone()).collect())
    }

    /// Die Namen (gefaltet), unter denen das Modell den Baustein `name` (gefaltet) der
    /// Datei `datei` liest; leer, wenn es ihn nicht braucht.
    pub(crate) fn gelesen_als(&self, datei: usize, name: &str) -> Vec<String> {
        self.dateien
            .get(datei)
            .and_then(|d| d.gelesen_als.get(name))
            .map(|n| n.iter().cloned().collect())
            .unwrap_or_default()
    }
}

/// Je Datei die Bausteine, die sie importiert, mit der Datei, in der sie stehen.
#[derive(Default)]
pub(crate) struct Sicht(Vec<HashMap<String, usize>>);

impl Sicht {
    /// Ob die Datei `von` den Baustein `name` (gefaltet) der Datei `zu` sieht: einen
    /// eigenen oder einen importierten.
    pub(crate) fn sieht(&self, von: Datei, zu: Datei, name: &str) -> bool {
        von == zu || self.ort(von, name) == Some(zu)
    }

    /// Die Datei, aus der `von` den Baustein `name` (gefaltet) importiert.
    pub(crate) fn ort(&self, von: Datei, name: &str) -> Option<Datei> {
        self.0
            .get(von.nummer())
            .and_then(|n| n.get(name))
            .map(|d| Datei(*d))
    }
}

/// Der Anfang eines Pfads in die Standardbibliothek.
pub const STD: &str = "@std/";

/// Die Bibliothek, in die der Pfad (ab der Wurzel oder wie er in der Zeile steht) führt:
/// ihr Name ohne `@` (`std` für `@std/…`). `None` für einen Pfad im Modellordner und für
/// einen, dessen Name kein Bezeichner ist.
#[must_use]
pub fn bibliothek_von(pfad: &str) -> Option<&str> {
    let (kopf, _) = pfad.strip_prefix('@')?.split_once('/')?;
    ist_bibliotheksname(kopf).then_some(kopf)
}

/// Die Datei, die eine `import`-Zeile in der Datei `datei` mit dem Pfad `pfad` meint, als
/// Pfad ab der Wurzel (`a/b.wn` mit `"../c.wn"` gibt `c.wn`; `"@std/x.wn"` bleibt);
/// `None`, wenn der Pfad ungültig ist oder über die Wurzel führt.
#[must_use]
pub fn import_ziel(datei: &str, pfad: &str) -> Option<String> {
    loese_auf(&ordner_von(datei), pfad).ok()
}

/// Der Pfad, unter dem die Datei `datei` die Datei `ziel` (ab der Wurzel) importiert:
/// relativ zu ihrem Ordner, eine Datei einer anderen Bibliothek mit `@name/` davor.
#[must_use]
pub fn import_pfad(datei: &str, ziel: &str) -> String {
    relativ(&ordner_von(datei), ziel)
}

/// Die Namen aller Bibliotheken, die die Quelle kennt, wenn der Pfad in eine Bibliothek
/// führt, die nicht darunter ist; sonst `None` (auch wenn die Quelle ihre Dateien nicht
/// aufzählen kann).
fn unbekannte_bibliothek(pfad: &str, quelle: &dyn Quelle) -> Option<Vec<String>> {
    let name = bibliothek_von(pfad)?;
    let pfade = quelle.pfade();
    let mut bekannte: Vec<String> = pfade
        .iter()
        .filter_map(|p| bibliothek_von(p))
        .map(ToOwned::to_owned)
        .collect();
    bekannte.sort();
    bekannte.dedup();
    (!pfade.is_empty() && !bekannte.iter().any(|b| b == name)).then_some(bekannte)
}

/// Ob `name` als Name einer Bibliothek taugt: ein Bezeichner aus ASCII-Buchstaben,
/// Ziffern und `_`, nicht mit einer Ziffer vorn.
#[must_use]
pub fn ist_bibliotheksname(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|z| z.is_ascii_alphabetic() || z == '_')
        && name.chars().all(|z| z.is_ascii_alphanumeric() || z == '_')
}

/// Was hinter dem Pfad einer `import`-Zeile steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Namen<'t> {
    /// `*`: alle eigenen Bausteine der Datei.
    Alle,
    /// Die genannten Bausteine, als Stücke der Zeile.
    Liste(Vec<Importname<'t>>),
}

/// Ein Eintrag der Liste hinter `:`: `Name` oder `Name as Anders`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Importname<'t> {
    /// Der Name des Bausteins in seiner Datei.
    pub(crate) name: &'t str,
    /// Der Name in der importierenden Datei, wenn er anders heißt.
    pub(crate) alias: Option<&'t str>,
}

impl<'t> Importname<'t> {
    /// Der Name, unter dem die importierende Datei den Baustein kennt.
    pub(crate) fn lokal(&self) -> &'t str {
        self.alias.unwrap_or(self.name)
    }
}

impl fmt::Display for Importname<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.alias {
            Some(alias) => write!(f, "{} {ALS} {alias}", self.name),
            None => f.write_str(self.name),
        }
    }
}

/// Das Wort zwischen einem Namen und seinem Alias.
pub(crate) const ALS: &str = "as";

/// Eine `import`-Zeile, zerlegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Importzeile<'t> {
    /// Der Pfad zwischen den Anführungszeichen.
    pub(crate) pfad: &'t str,
    /// Die Namen; ein Fehler am Stück, an dem er steht.
    pub(crate) namen: Result<Namen<'t>, (&'t str, NutzeFehler)>,
}

/// Zerlegt den Rest einer `import`-Zeile (hinter dem Wort, ohne Kommentar). `Err` mit dem
/// Stück, an dem der Fehler steht, wenn der Pfad fehlt.
pub(crate) fn zerlege_import(rest: &str) -> Result<Importzeile<'_>, (&str, NutzeFehler)> {
    let rest = rest.trim();
    let Some(innen) = rest.strip_prefix('"') else {
        return Err((rest, NutzeFehler::PfadFehlt));
    };
    let Some((pfad, danach)) = innen.split_once('"') else {
        return Err((rest, NutzeFehler::PfadFehlt));
    };
    let danach_getrimmt = danach.trim_start();
    let namen = match danach_getrimmt.strip_prefix(':') {
        None if danach_getrimmt.is_empty() => Err((
            pfad,
            NutzeFehler::NamenFehlen {
                pfad: pfad.to_owned(),
            },
        )),
        None => Err((
            danach_getrimmt,
            NutzeFehler::NamenFehlen {
                pfad: pfad.to_owned(),
            },
        )),
        Some(liste) => lies_namen(liste, pfad),
    };
    Ok(Importzeile { pfad, namen })
}

fn lies_namen<'t>(liste: &'t str, pfad: &'t str) -> Result<Namen<'t>, (&'t str, NutzeFehler)> {
    if liste.trim() == "*" {
        return Ok(Namen::Alle);
    }
    if liste.trim().is_empty() {
        return Err((
            pfad,
            NutzeFehler::NamenFehlen {
                pfad: pfad.to_owned(),
            },
        ));
    }
    let gut = |name: &str| {
        !name.is_empty()
            && name
                .chars()
                .all(|z| z.is_alphanumeric() || z == '_' || crate::ausdruck::ist_kombinierend(z))
    };
    let mut namen = Vec::new();
    for eintrag in liste.split(',') {
        let ganz = eintrag.trim();
        let woerter: Vec<&str> = ganz.split_whitespace().collect();
        let gelesen = match woerter.as_slice() {
            [name] if gut(name) => Some(Importname { name, alias: None }),
            [name, als, alias] if *als == ALS && gut(name) && gut(alias) => Some(Importname {
                name,
                alias: Some(alias),
            }),
            _ => None,
        };
        let Some(gelesen) = gelesen else {
            let stueck = if ganz.is_empty() { eintrag } else { ganz };
            return Err((
                stueck,
                NutzeFehler::UngueltigerName {
                    name: ganz.to_owned(),
                },
            ));
        };
        namen.push(gelesen);
    }
    Ok(Namen::Liste(namen))
}

/// Ein Name einer `import`-Zeile mit seinen Bytes in der Datei.
struct Namensstueck {
    name: String,
    von: usize,
    bis: usize,
    /// Der Alias mit seinen Bytes.
    alias: Option<(String, usize, usize)>,
}

/// Die Namen einer `import`-Zeile (`None` für `*`), oder ein Fehler an einem Stück.
type Namensstuecke = Result<Option<Vec<Namensstueck>>, (usize, usize, NutzeFehler)>;

/// Eine `import`-Zeile einer Datei: das Stück des Pfads, der aufgelöste Pfad und die
/// Namen als Bytes in der Datei.
struct Verweis {
    von: usize,
    bis: usize,
    pfad: Result<String, NutzeFehler>,
    namen: Namensstuecke,
    /// Die Datei, auf die er zeigt, sobald sie geladen ist.
    ziel: Option<usize>,
}

/// Byte, an dem `stueck` in `text` beginnt.
fn versatz(text: &str, stueck: &str) -> usize {
    stueck.as_ptr().addr().saturating_sub(text.as_ptr().addr())
}

/// Die Namen einer `import`-Zeile als Bytes im Text der Datei.
fn namensstuecke<'t>(
    text: &str,
    namen: Result<Namen<'t>, (&'t str, NutzeFehler)>,
) -> Namensstuecke {
    match namen {
        Ok(Namen::Alle) => Ok(None),
        Ok(Namen::Liste(l)) => Ok(Some(
            l.into_iter()
                .map(|n| {
                    let a = versatz(text, n.name);
                    Namensstueck {
                        name: n.name.to_owned(),
                        von: a,
                        bis: a + n.name.len(),
                        alias: n.alias.map(|alias| {
                            let a = versatz(text, alias);
                            (alias.to_owned(), a, a + alias.len())
                        }),
                    }
                })
                .collect(),
        )),
        Err((stueck, f)) => {
            let a = versatz(text, stueck);
            Err((a, a + stueck.len(), f))
        }
    }
}

/// Die Bausteine einer Datei (mit den Bausteinen ihrer Teile) und ihre `import`-Zeilen
/// außerhalb von Bausteinen, mit den Pfaden aufgelöst gegen den Ordner `ordner` der Datei.
fn gliedere(text: &str, ordner: &[&str]) -> (Vec<Eigener>, Vec<Verweis>) {
    let mut eigene: Vec<Eigener> = Vec::new();
    let mut verweise = Vec::new();
    let mut im_baustein = false;
    let mut letzte = 0;
    for (zeile, reihe) in crate::verzeichnis::gang(text) {
        letzte = zeile.nummer;
        if im_baustein && let Some(e) = eigene.last_mut() {
            e.zeilen.1 = zeile.nummer;
        }
        if reihe.is_some() {
            continue;
        }
        match zeile.wort {
            "component" | crate::anschlussart::CONNECTOR => {
                if im_baustein && let Some(e) = eigene.last_mut() {
                    // Ohne `end` endet er vor dem nächsten.
                    e.zeilen.1 = zeile.nummer.saturating_sub(1);
                }
                im_baustein = true;
                let name = erstes_wort(zeile.rest).0;
                eigene.push(Eigener {
                    name: name.to_owned(),
                    gefaltet: gefaltet(name).into_owned(),
                    teile: Vec::new(),
                    zeilen: (zeile.nummer, zeile.nummer),
                });
            }
            "end" => im_baustein = false,
            "domain" | "quantity" | crate::anschlussart::FLOW => {
                laufzeile(
                    zeile.wort,
                    zeile.rest,
                    zeile.nummer,
                    im_baustein,
                    &mut eigene,
                );
            }
            // Ein Anschluss mit Art braucht die Art wie ein Teil seinen Baustein.
            "port" if im_baustein => {
                if let Some((_, danach)) = crate::lesen::buendelzeile(zeile.rest)
                    && let Some(e) = eigene.last_mut()
                {
                    e.teile.push(gefaltet(erstes_wort(danach).0).into_owned());
                } else if let Some((_, lauf)) =
                    crate::lesen::feld::name_und_lauf(erstes_wort(zeile.rest).0)
                    && let Some(e) = eigene.last_mut()
                {
                    e.teile
                        .extend(lauf.split(',').map(|l| gefaltet(l.trim()).into_owned()));
                }
            }
            "part" if im_baustein => {
                if let Ok(kopf) = crate::baustein::lies_teil_kopf(zeile.rest)
                    && let Some(e) = eigene.last_mut()
                {
                    e.teile.push(gefaltet(kopf.baustein).into_owned());
                }
            }
            IMPORT if !im_baustein => {
                let verweis = match zerlege_import(zeile.rest) {
                    Ok(z) => {
                        let von = versatz(text, z.pfad);
                        let namen = namensstuecke(text, z.namen);
                        Verweis {
                            von,
                            bis: von + z.pfad.len(),
                            pfad: loese_auf(ordner, z.pfad),
                            namen,
                            ziel: None,
                        }
                    }
                    Err((stueck, f)) => {
                        let stueck = if stueck.is_empty() {
                            zeile.wort
                        } else {
                            stueck
                        };
                        let von = versatz(text, stueck);
                        Verweis {
                            von,
                            bis: von + stueck.len(),
                            pfad: Err(f),
                            namen: Ok(None),
                            ziel: None,
                        }
                    }
                };
                verweise.push(verweis);
            }
            _ => {}
        }
    }
    if im_baustein && let Some(e) = eigene.last_mut() {
        e.zeilen.1 = letzte;
    }
    (eigene, verweise)
}

/// Eine geteilte Laufgröße (`domain Time [s]` ohne Spanne auf oberster Ebene) bietet die
/// Datei an wie einen Baustein. Ein Verlauf im Baustein braucht seine Laufgröße wie ein Teil
/// seinen Baustein; eine eigene Laufgröße des Bausteins findet sich nicht und zählt nicht.
fn laufzeile(wort: &str, rest: &str, nummer: usize, im_baustein: bool, eigene: &mut Vec<Eigener>) {
    if wort == "domain" {
        if let (false, Some(name)) = (im_baustein, crate::lesen::feld::ohne_spanne(rest)) {
            eigene.push(Eigener {
                name: name.to_owned(),
                gefaltet: gefaltet(name).into_owned(),
                teile: Vec::new(),
                zeilen: (nummer, nummer),
            });
        }
    } else if im_baustein
        && let Some((_, lauf)) = crate::lesen::feld::name_und_lauf(erstes_wort(rest).0)
        && let Some(e) = eigene.last_mut()
    {
        e.teile
            .extend(lauf.split(',').map(|l| gefaltet(l.trim()).into_owned()));
    }
}

/// Das Schlüsselwort einer Zeile, die Bausteine aus einer anderen Datei holt.
pub(crate) const IMPORT: &str = "import";

/// Die Namen der eigenen Bausteine eines Texts, wie sie dastehen, in der Reihenfolge des
/// Texts (für Vorschläge und Korrekturen hinter `import "…":`).
pub(crate) fn bausteine_in(text: &str) -> Vec<String> {
    gliedere(text, &[]).0.into_iter().map(|e| e.name).collect()
}

/// Ordner einer Datei als Teile ihres Pfads.
pub(crate) fn ordner_von(pfad: &str) -> Vec<&str> {
    let mut teile: Vec<&str> = pfad.split('/').collect();
    teile.pop();
    teile
}

/// Löst `pfad` gegen `ordner` auf.
pub(crate) fn loese_auf(ordner: &[&str], pfad: &str) -> Result<String, NutzeFehler> {
    let ungueltig = || NutzeFehler::UngueltigerPfad {
        pfad: pfad.to_owned(),
    };
    if pfad.trim().is_empty() || pfad.starts_with('/') || pfad.contains(['\\', ':']) {
        return Err(ungueltig());
    }
    let bibliotheksfehler = || NutzeFehler::Bibliothekspfad {
        pfad: pfad.to_owned(),
    };
    // `@name/…` gilt ab der Wurzel der Bibliothek, alles andere ab dem Ordner.
    let (mut teile, rest): (Vec<&str>, &str) = if pfad.starts_with('@') {
        let (kopf, rest) = pfad.split_once('/').unwrap_or((pfad, ""));
        if bibliothek_von(pfad).is_none() {
            return Err(bibliotheksfehler());
        }
        (vec![kopf], rest)
    } else {
        (ordner.to_vec(), pfad)
    };
    let in_bibliothek = teile.first().is_some_and(|t| t.starts_with('@'));
    for teil in rest.split('/') {
        match teil {
            "" | "." => {}
            ".." => {
                if in_bibliothek && teile.len() <= 1 {
                    return Err(bibliotheksfehler());
                }
                teile.pop().ok_or_else(|| NutzeFehler::UeberDieWurzel {
                    pfad: pfad.to_owned(),
                })?;
            }
            name if name.starts_with('@') => return Err(bibliotheksfehler()),
            name => teile.push(name),
        }
    }
    if teile.is_empty() || (in_bibliothek && teile.len() <= 1) {
        return Err(ungueltig());
    }
    Ok(teile.join("/"))
}

/// Der Pfad `pfad` (ab der Wurzel) so, wie ihn eine Datei im Ordner `ordner` nach `import`
/// schreibt: ohne den gemeinsamen Anfang, mit `../` für jeden Ordner, den sie verlässt.
pub(crate) fn relativ(ordner: &[&str], pfad: &str) -> String {
    // In eine Bibliothek von außen: so, wie er ist.
    if let Some(name) = bibliothek_von(pfad)
        && ordner
            .first()
            .and_then(|o| o.strip_prefix('@'))
            .is_none_or(|o| o != name)
    {
        return pfad.to_owned();
    }
    let teile: Vec<&str> = pfad.split('/').collect();
    let gemeinsam = ordner
        .iter()
        .zip(teile.iter().take(teile.len().saturating_sub(1)))
        .take_while(|(a, b)| a == b)
        .count();
    let hoch = ordner.len().saturating_sub(gemeinsam);
    std::iter::repeat_n("..", hoch)
        .chain(teile.into_iter().skip(gemeinsam))
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Farbe {
    Offen,
    Fertig,
}

/// Was eine Datei ist, die die Quelle nicht kennt.
#[derive(Clone, Copy)]
pub(crate) enum Fehlend {
    /// Es gibt sie nicht ([`NutzeFehler::DateiFehlt`]).
    Fehlt,
    /// Die Quelle hält nur, was beim Lesen geladen wurde
    /// ([`NutzeFehler::DateiNichtGeladen`]).
    NichtGeladen,
}

/// Erst die eine Quelle, dann die andere.
pub(crate) struct Verbund<'q>(pub(crate) &'q dyn Quelle, pub(crate) &'q dyn Quelle);

impl Quelle for Verbund<'_> {
    fn text(&self, pfad: &str) -> Option<String> {
        self.0.text(pfad).or_else(|| self.1.text(pfad))
    }

    fn pfade(&self) -> Vec<String> {
        let mut pfade = self.0.pfade();
        pfade.extend(self.1.pfade());
        pfade.sort();
        pfade.dedup();
        pfade
    }
}

/// Lädt die gelesene Datei und alle, die sie mittelbar importiert. Jede Datei wird einmal
/// geladen; Kreise und fehlende Dateien kommen als Fehler mit. Die gelesene Datei hat den
/// Pfad `pfad` unter der Wurzel von `quelle`: Ihre `import`-Zeilen gelten relativ zu ihrem
/// Ordner, und alle Pfade der Ladung zählen ab der Wurzel. Ohne Pfad liegt die Datei in
/// der Wurzel. Danach stehen je Datei die importierten Bausteine und die gebrauchten fest.
#[expect(
    clippy::too_many_lines,
    reason = "eine Tiefensuche, je Verweis ein Fall"
)]
pub(crate) fn lade_in<'t>(
    text: &'t str,
    pfad: &str,
    quelle: &dyn Quelle,
    fehlend: Fehlend,
) -> Ladung<'t> {
    let (eigene, liste) = gliedere(text, &ordner_von(pfad));
    let mut ladung = Ladung {
        dateien: vec![Geladen {
            pfad: String::new(),
            text: Cow::Borrowed(text),
            nutzt: Vec::new(),
            eigene,
            importiert: HashMap::new(),
            aliase: HashMap::new(),
            gebraucht: HashSet::new(),
            gelesen_als: HashMap::new(),
        }],
        reihenfolge: Vec::new(),
        fehler: Vec::new(),
    };
    let mut nummern: HashMap<String, usize> = HashMap::new();
    if !pfad.is_empty() {
        nummern.insert(pfad.to_owned(), 0);
    }
    let mut farben = vec![Farbe::Offen];
    let mut verweise: Vec<Vec<Verweis>> = vec![liste];
    // Tiefensuche ohne Rekursion: Datei und ihr nächster Verweis.
    let mut stapel: Vec<(usize, usize)> = vec![(0, 0)];
    while let Some((datei, naechster)) = stapel.last_mut() {
        let datei = *datei;
        let Some(verweis) = verweise.get(datei).and_then(|l| l.get(*naechster)) else {
            if let Some(f) = farben.get_mut(datei) {
                *f = Farbe::Fertig;
            }
            ladung.reihenfolge.push(datei);
            stapel.pop();
            continue;
        };
        let nummer = *naechster;
        *naechster += 1;
        let (von, bis) = (verweis.von, verweis.bis);
        let fehler = |ursache| Ladefehler {
            datei,
            von,
            bis,
            ursache,
        };
        if let Err((a, b, ursache)) = &verweis.namen {
            ladung.fehler.push(Ladefehler {
                datei,
                von: *a,
                bis: *b,
                ursache: ursache.clone(),
            });
        }
        let pfad = match &verweis.pfad {
            Ok(pfad) => pfad.clone(),
            Err(ursache) => {
                ladung.fehler.push(fehler(ursache.clone()));
                continue;
            }
        };
        if let Some(&ziel) = nummern.get(&pfad) {
            if farben.get(ziel) == Some(&Farbe::Offen) {
                let ab = stapel.iter().position(|(d, _)| *d == ziel).unwrap_or(0);
                let mut kreis: Vec<String> = stapel
                    .get(ab..)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|(d, _)| ladung.dateien.get(*d).map(|g| g.pfad.clone()))
                    .collect();
                kreis.push(pfad);
                ladung
                    .fehler
                    .push(fehler(NutzeFehler::Kreis { dateien: kreis }));
            } else {
                if let Some(g) = ladung.dateien.get_mut(datei) {
                    g.nutzt.push(ziel);
                }
                if let Some(v) = verweise.get_mut(datei).and_then(|l| l.get_mut(nummer)) {
                    v.ziel = Some(ziel);
                }
            }
            continue;
        }
        let Some(inhalt) = quelle.text(&pfad) else {
            let ursache = match fehlend {
                Fehlend::Fehlt => match unbekannte_bibliothek(&pfad, quelle) {
                    Some(bekannte) => NutzeFehler::BibliothekUnbekannt { pfad, bekannte },
                    None => NutzeFehler::DateiFehlt { pfad },
                },
                Fehlend::NichtGeladen => NutzeFehler::DateiNichtGeladen { pfad },
            };
            ladung.fehler.push(fehler(ursache));
            continue;
        };
        let ziel = ladung.dateien.len();
        if let Some(g) = ladung.dateien.get_mut(datei) {
            g.nutzt.push(ziel);
        }
        if let Some(v) = verweise.get_mut(datei).and_then(|l| l.get_mut(nummer)) {
            v.ziel = Some(ziel);
        }
        let (eigene, liste) = gliedere(&inhalt, &ordner_von(&pfad));
        nummern.insert(pfad.clone(), ziel);
        farben.push(Farbe::Offen);
        verweise.push(liste);
        ladung.dateien.push(Geladen {
            pfad,
            text: Cow::Owned(inhalt),
            nutzt: Vec::new(),
            eigene,
            importiert: HashMap::new(),
            aliase: HashMap::new(),
            gebraucht: HashSet::new(),
            gelesen_als: HashMap::new(),
        });
        stapel.push((ziel, 0));
    }
    verknuepfe(&mut ladung, &verweise);
    ladung
}

/// Der Baustein `name` (gefaltet), wie ihn die Datei `datei` sieht: die Nummer der Datei,
/// in der er steht, und sein Name dort (gefaltet).
fn finde(ladung: &Ladung<'_>, datei: usize, name: &str) -> Option<(usize, String)> {
    let d = ladung.dateien.get(datei)?;
    if d.hat(name) {
        Some((datei, name.to_owned()))
    } else {
        let ort = *d.importiert.get(name)?;
        let dort = d.aliase.get(name).map_or(name, String::as_str);
        Some((ort, dort.to_owned()))
    }
}

/// Ein Name, den eine `import`-Zeile holt, bis er geprüft ist.
struct Geholt {
    /// Name in der importierenden Datei, gefaltet.
    lokal: String,
    /// Wo ein Fehler steht.
    von: usize,
    bis: usize,
    /// Datei und Name (gefaltet) dort, wenn es ihn gibt.
    fund: Option<(usize, String)>,
    /// Der Name, wie er dasteht.
    name: String,
}

/// Legt je Datei die importierten Bausteine fest (in der Reihenfolge der Ladung, also nach
/// denen der importierten Dateien) und danach die gebrauchten.
#[expect(
    clippy::too_many_lines,
    reason = "erst die Namen je Datei, dann die gebrauchten"
)]
fn verknuepfe(ladung: &mut Ladung<'_>, verweise: &[Vec<Verweis>]) {
    let pfade: Vec<String> = ladung.dateien.iter().map(|d| d.pfad.clone()).collect();
    let pfad_von = |d: usize| pfade.get(d).cloned().unwrap_or_default();
    for &datei in &ladung.reihenfolge.clone() {
        let mut importiert: HashMap<String, usize> = HashMap::new();
        let mut aliase: HashMap<String, String> = HashMap::new();
        // Je Name hier: die Datei und der Name dort, für Doppelte.
        let mut herkunft: HashMap<String, (usize, String)> = HashMap::new();
        for verweis in verweise.get(datei).into_iter().flatten() {
            let Some(ziel) = verweis.ziel else { continue };
            let mut neue: Vec<Geholt> = Vec::new();
            match &verweis.namen {
                Ok(None) => {
                    for e in ladung
                        .dateien
                        .get(ziel)
                        .map(|g| &g.eigene[..])
                        .unwrap_or_default()
                    {
                        neue.push(Geholt {
                            lokal: e.gefaltet.clone(),
                            von: verweis.von,
                            bis: verweis.bis,
                            fund: Some((ziel, e.gefaltet.clone())),
                            name: e.name.clone(),
                        });
                    }
                }
                Ok(Some(liste)) => {
                    for n in liste {
                        let g = gefaltet(&n.name).into_owned();
                        let fund = finde(ladung, ziel, &g);
                        let (lokal, von, bis) = match &n.alias {
                            Some((alias, von, bis)) => (gefaltet(alias).into_owned(), *von, *bis),
                            None => (g, n.von, n.bis),
                        };
                        if fund.is_none() {
                            ladung.fehler.push(Ladefehler {
                                datei,
                                von: n.von,
                                bis: n.bis,
                                ursache: NutzeFehler::UnbekannterBaustein {
                                    name: n.name.clone(),
                                    pfad: pfad_von(ziel),
                                },
                            });
                            continue;
                        }
                        neue.push(Geholt {
                            lokal,
                            von,
                            bis,
                            fund,
                            name: n.alias.as_ref().map_or(&n.name, |a| &a.0).clone(),
                        });
                    }
                }
                Err(_) => {}
            }
            for geholt in neue {
                let fehler = |ursache| Ladefehler {
                    datei,
                    von: geholt.von,
                    bis: geholt.bis,
                    ursache,
                };
                let Some((ort, dort)) = geholt.fund else {
                    continue;
                };
                let g = geholt.lokal;
                let eigener = ladung.dateien.get(datei).is_some_and(|d| d.hat(&g));
                let anderer = herkunft
                    .get(&g)
                    .filter(|(d, n)| *d != ort || *n != dort)
                    .map(|(d, n)| (*d, n.clone()));
                let zwei = match anderer {
                    Some((erste, _)) if erste != ort => Some([pfad_von(erste), pfad_von(ort)]),
                    Some(_) => {
                        ladung
                            .fehler
                            .push(fehler(NutzeFehler::NameDoppelt { name: geholt.name }));
                        continue;
                    }
                    None => eigener.then(|| [pfad_von(ort), pfad_von(datei)]),
                };
                if let Some(zwei) = zwei {
                    ladung
                        .fehler
                        .push(fehler(NutzeFehler::BausteinInZweiDateien {
                            name: g,
                            dateien: Box::new(zwei),
                        }));
                    continue;
                }
                importiert.insert(g.clone(), ort);
                if dort == g {
                    aliase.remove(&g);
                } else {
                    aliase.insert(g.clone(), dort.clone());
                }
                herkunft.insert(g, (ort, dort));
            }
        }
        if let Some(d) = ladung.dateien.get_mut(datei) {
            d.importiert = importiert;
            d.aliase = aliase;
        }
    }
    // Gebraucht: alle eigenen und importierten Bausteine der gelesenen Datei und mittelbar
    // die Bausteine ihrer Teile, je mit dem Namen, unter dem sie gelesen werden.
    let mut offen: Vec<(usize, String, String)> = Vec::new();
    if let Some(haupt) = ladung.dateien.first() {
        offen.extend(
            haupt
                .eigene
                .iter()
                .map(|e| (0, e.gefaltet.clone(), e.gefaltet.clone())),
        );
        for lokal in haupt.importiert.keys() {
            if let Some((ort, dort)) = finde(ladung, 0, lokal) {
                offen.push((ort, dort, lokal.clone()));
            }
        }
    }
    while let Some((datei, name, als)) = offen.pop() {
        let Some(d) = ladung.dateien.get_mut(datei) else {
            continue;
        };
        if !d.hat(&name) {
            continue;
        }
        d.gelesen_als.entry(name.clone()).or_default().insert(als);
        if !d.gebraucht.insert(name.clone()) {
            continue;
        }
        let teile: Vec<String> = d
            .eigene
            .iter()
            .filter(|e| e.gefaltet == name)
            .flat_map(|e| e.teile.iter().cloned())
            .collect();
        for teil in teile {
            if let Some((ort, dort)) = finde(ladung, datei, &teil) {
                offen.push((ort, dort, teil));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pfade() {
        let ordner = ["a", "b"];
        assert_eq!(loese_auf(&ordner, "c.wn").unwrap(), "a/b/c.wn");
        assert_eq!(loese_auf(&ordner, "../c.wn").unwrap(), "a/c.wn");
        assert_eq!(loese_auf(&ordner, "./../../c.wn").unwrap(), "c.wn");
        assert_eq!(
            loese_auf(&ordner, "../../../c.wn"),
            Err(NutzeFehler::UeberDieWurzel {
                pfad: "../../../c.wn".into()
            })
        );
        assert_eq!(relativ(&ordner, "a/b/c.wn"), "c.wn");
        assert_eq!(relativ(&ordner, "a/c.wn"), "../c.wn");
        assert_eq!(relativ(&ordner, "c.wn"), "../../c.wn");
        assert_eq!(relativ(&ordner, "a/b/d/c.wn"), "d/c.wn");
        assert_eq!(relativ(&[], "d/c.wn"), "d/c.wn");
        for falsch in ["/c.wn", "a\\c.wn", "C:/c.wn", "", ".."] {
            assert!(loese_auf(&[], falsch).is_err(), "{falsch}");
        }
    }
}
