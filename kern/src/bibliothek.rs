//! Bausteine aus anderen Dateien: `use "pfad"`.
//!
//! ```text
//! use "bibliothek/stufe.wn"
//! ```
//! macht die Bausteine einer anderen Datei verwendbar. Der Kern liest selbst keine Dateien:
//! [`crate::lies_modell_mit`] fragt eine [`Quelle`] nach dem Text zu einem Pfad.
//!
//! - Pfade stehen in Anführungszeichen und gelten relativ zur nutzenden Datei, getrennt mit
//!   `/` (auch unter Windows). `.` und `..` sind erlaubt, aber nicht über den Ordner der
//!   gelesenen Datei hinaus; absolute Pfade und `\` sind Fehler. Die Quelle bekommt den
//!   Pfad relativ zum Ordner der gelesenen Datei, ohne `.` und `..`.
//! - Eine genutzte Datei enthält nur Bausteine und eigene `use`-Zeilen.
//! - Eine Datei sieht ihre eigenen Bausteine (die vor dem Teil stehen) und die Bausteine der
//!   Dateien, die sie selbst nutzt, nicht die der Dateien, die jene nutzen.
//! - Kreise aus `use` sind ein Fehler, der den Kreis nennt.
//! - Dieselbe Datei über zwei Wege wird einmal gelesen; ihre Bausteine sind dieselben. Zwei
//!   verschiedene Bausteine gleichen Namens in zwei Dateien sind ein Fehler, der beide
//!   Dateien nennt.
//! - `use` steht nur außerhalb von Bausteinen.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fmt;

use crate::lesen::{LeseUrsache, erstes_wort, ohne_kommentar};
use crate::textstelle::Datei;

/// Woher der Leser den Text einer genutzten Datei bekommt.
pub trait Quelle {
    /// Der Text der Datei unter `pfad` (relativ zum Ordner der gelesenen Datei, mit `/`);
    /// `None`, wenn es sie nicht gibt oder sie nicht lesbar ist.
    fn text(&self, pfad: &str) -> Option<String>;

    /// Die Pfade aller `.wn`-Dateien, die die Quelle kennt (wie bei [`Quelle::text`]
    /// relativ zum Ordner der gelesenen Datei, mit `/`), für Vorschläge hinter `use` und
    /// Korrekturen eines unbekannten Pfads. Eine Quelle, die ihre Dateien nicht aufzählen
    /// kann, gibt keine.
    fn pfade(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Eine Quelle ohne Dateien: Jede `use`-Zeile nennt eine fehlende Datei.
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

/// Fehler an `use`-Zeilen und genutzten Dateien, als [`LeseUrsache::Nutze`] gemeldet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NutzeFehler {
    /// Nach `use` steht nicht genau ein Pfad in Anführungszeichen.
    PfadFehlt,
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
    /// Dateien nutzen sich im Kreis.
    Kreis {
        /// Die Dateien des Kreises (relativ zum Ordner der gelesenen Datei, die gelesene
        /// Datei selbst als leerer Pfad), die erste steht auch am Ende.
        dateien: Vec<String>,
    },
    /// In einer genutzten Datei steht etwas anderes als Bausteine und `use`.
    NurBausteine {
        /// Das erste Wort der Zeile.
        wort: String,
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
                "nach `use` fehlt der Pfad in Anführungszeichen, z. B. `use \"bibliothek/stufe.wn\"`",
                "after `use` the path in quotes is missing, e.g. `use \"bibliothek/stufe.wn\"`"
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
            Self::DateiFehlt { pfad } => schreibe!(
                f,
                "Datei \"{pfad}\" gibt es nicht; der Pfad gilt relativ zur Datei mit der Zeile use, z. B. use \"bibliothek/stufe.wn\"",
                "file \"{pfad}\" does not exist; the path is relative to the file with the use line, e.g. use \"bibliothek/stufe.wn\""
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
                    "Dateien nutzen sich im Kreis: {}",
                    "files use each other in a circle: {}",
                    kreis.join(" → ")
                )
            }
            Self::NurBausteine { wort } => schreibe!(
                f,
                "\"{wort}\" in einer genutzten Datei: sie darf nur Bausteine und `use` enthalten",
                "\"{wort}\" in a used file: it may only contain components and `use`"
            ),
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
    /// Nummern der Dateien, die sie nutzt.
    pub(crate) nutzt: Vec<usize>,
}

/// Ein Fehler beim Laden, als Bytes in einer Datei, bis die Karten stehen.
pub(crate) struct Ladefehler {
    pub(crate) datei: usize,
    pub(crate) von: usize,
    pub(crate) bis: usize,
    pub(crate) ursache: NutzeFehler,
}

/// Alle Dateien eines Modells: die gelesene als erste, die genutzten danach.
pub(crate) struct Ladung<'t> {
    pub(crate) dateien: Vec<Geladen<'t>>,
    /// Die Dateien so geordnet, dass jede nach allen steht, die sie nutzt; die gelesene
    /// zuletzt.
    pub(crate) reihenfolge: Vec<usize>,
    pub(crate) fehler: Vec<Ladefehler>,
}

impl Ladung<'_> {
    /// Welche Datei welche sieht.
    pub(crate) fn sicht(&self) -> Sicht {
        Sicht(self.dateien.iter().map(|d| d.nutzt.clone()).collect())
    }
}

/// Je Datei die Dateien, die sie nutzt: Deren Bausteine sieht sie.
#[derive(Default)]
pub(crate) struct Sicht(Vec<Vec<usize>>);

impl Sicht {
    /// Ob die Datei `von` die Bausteine der Datei `zu` sieht: ihre eigenen und die der
    /// Dateien, die sie nutzt.
    pub(crate) fn sieht(&self, von: Datei, zu: Datei) -> bool {
        von == zu
            || self
                .0
                .get(von.nummer())
                .is_some_and(|n| n.contains(&zu.nummer()))
    }
}

/// Eine `use`-Zeile: das Stück, an dem ein Fehler steht, und der aufgelöste Pfad.
struct Verweis {
    von: usize,
    bis: usize,
    pfad: Result<String, NutzeFehler>,
}

/// Byte, an dem `stueck` in `text` beginnt.
fn versatz(text: &str, stueck: &str) -> usize {
    stueck.as_ptr().addr().saturating_sub(text.as_ptr().addr())
}

/// Die `use`-Zeilen außerhalb von Bausteinen, mit den Pfaden aufgelöst gegen den Ordner
/// `ordner` der Datei.
fn verweise(text: &str, ordner: &[&str]) -> Vec<Verweis> {
    let mut verweise = Vec::new();
    let mut im_baustein = false;
    let mut im_bild = false;
    for zeile in text.lines() {
        let ganz = ohne_kommentar(zeile).trim();
        let (wort, rest) = erstes_wort(ganz);
        match wort {
            "component" => {
                im_baustein = true;
                im_bild = false;
            }
            crate::bild::BILD | crate::symbol::SYMBOL => im_bild = true,
            // Das `ende` eines Abschnitts `bild` oder `symbol` schließt den Baustein nicht.
            "end" if im_bild => im_bild = false,
            _ if im_bild => {}
            "end" => im_baustein = false,
            "use" if !im_baustein => {
                let (stueck, pfad) = match in_anfuehrung(rest) {
                    Some(pfad) => (pfad, loese_auf(ordner, pfad)),
                    None if rest.is_empty() => (wort, Err(NutzeFehler::PfadFehlt)),
                    None => (rest, Err(NutzeFehler::PfadFehlt)),
                };
                let von = versatz(text, stueck);
                verweise.push(Verweis {
                    von,
                    bis: von + stueck.len(),
                    pfad,
                });
            }
            _ => {}
        }
    }
    verweise
}

/// Der Text zwischen den Anführungszeichen, wenn `rest` genau `"…"` ist.
fn in_anfuehrung(rest: &str) -> Option<&str> {
    let innen = rest.strip_prefix('"')?.strip_suffix('"')?;
    (!innen.contains('"')).then_some(innen)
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
    let mut teile: Vec<&str> = ordner.to_vec();
    for teil in pfad.split('/') {
        match teil {
            "" | "." => {}
            ".." => {
                teile.pop().ok_or_else(|| NutzeFehler::UeberDieWurzel {
                    pfad: pfad.to_owned(),
                })?;
            }
            name => teile.push(name),
        }
    }
    if teile.is_empty() {
        return Err(ungueltig());
    }
    Ok(teile.join("/"))
}

/// Der Pfad `pfad` (ab der Wurzel) so, wie ihn eine Datei im Ordner `ordner` nach `use`
/// schreibt: ohne den gemeinsamen Anfang, mit `../` für jeden Ordner, den sie verlässt.
pub(crate) fn relativ(ordner: &[&str], pfad: &str) -> String {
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

/// Lädt die gelesene Datei und alle, die sie mittelbar nutzt. Jede Datei wird einmal
/// geladen; Kreise und fehlende Dateien kommen als Fehler mit. Die gelesene Datei hat den
/// Pfad `pfad` unter der Wurzel von `quelle`: Ihre `use`-Zeilen gelten relativ zu ihrem
/// Ordner, und alle Pfade der Ladung zählen ab der Wurzel. Ohne Pfad liegt die Datei in
/// der Wurzel.
pub(crate) fn lade_in<'t>(
    text: &'t str,
    pfad: &str,
    quelle: &dyn Quelle,
    fehlend: Fehlend,
) -> Ladung<'t> {
    let mut ladung = Ladung {
        dateien: vec![Geladen {
            pfad: String::new(),
            text: Cow::Borrowed(text),
            nutzt: Vec::new(),
        }],
        reihenfolge: Vec::new(),
        fehler: Vec::new(),
    };
    let mut nummern: HashMap<String, usize> = HashMap::new();
    if !pfad.is_empty() {
        nummern.insert(pfad.to_owned(), 0);
    }
    let mut farben = vec![Farbe::Offen];
    // Tiefensuche ohne Rekursion: Datei, ihre Verweise und der nächste.
    let mut stapel: Vec<(usize, Vec<Verweis>, usize)> =
        vec![(0, verweise(text, &ordner_von(pfad)), 0)];
    while let Some((datei, liste, naechster)) = stapel.last_mut() {
        let datei = *datei;
        let Some(verweis) = liste.get(*naechster) else {
            if let Some(f) = farben.get_mut(datei) {
                *f = Farbe::Fertig;
            }
            ladung.reihenfolge.push(datei);
            stapel.pop();
            continue;
        };
        *naechster += 1;
        let (von, bis) = (verweis.von, verweis.bis);
        let fehler = |ursache| Ladefehler {
            datei,
            von,
            bis,
            ursache,
        };
        let pfad = match &verweis.pfad {
            Ok(pfad) => pfad.clone(),
            Err(ursache) => {
                ladung.fehler.push(fehler(ursache.clone()));
                continue;
            }
        };
        if let Some(&ziel) = nummern.get(&pfad) {
            if farben.get(ziel) == Some(&Farbe::Offen) {
                let ab = stapel.iter().position(|(d, _, _)| *d == ziel).unwrap_or(0);
                let mut kreis: Vec<String> = stapel
                    .get(ab..)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|(d, _, _)| ladung.dateien.get(*d).map(|g| g.pfad.clone()))
                    .collect();
                kreis.push(pfad);
                ladung
                    .fehler
                    .push(fehler(NutzeFehler::Kreis { dateien: kreis }));
            } else if let Some(g) = ladung.dateien.get_mut(datei) {
                g.nutzt.push(ziel);
            }
            continue;
        }
        let Some(inhalt) = quelle.text(&pfad) else {
            let ursache = match fehlend {
                Fehlend::Fehlt => NutzeFehler::DateiFehlt { pfad },
                Fehlend::NichtGeladen => NutzeFehler::DateiNichtGeladen { pfad },
            };
            ladung.fehler.push(fehler(ursache));
            continue;
        };
        let ziel = ladung.dateien.len();
        if let Some(g) = ladung.dateien.get_mut(datei) {
            g.nutzt.push(ziel);
        }
        let liste = verweise(&inhalt, &ordner_von(&pfad));
        nummern.insert(pfad.clone(), ziel);
        farben.push(Farbe::Offen);
        ladung.dateien.push(Geladen {
            pfad,
            text: Cow::Owned(inhalt),
            nutzt: Vec::new(),
        });
        stapel.push((ziel, liste, 0));
    }
    ladung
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
