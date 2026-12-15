//! Umbenennen über alle Dateien eines Modellordners.
//!
//! [`benenne_um`] nimmt alle Dateien des Ordners (Pfad ab seiner Wurzel und Text), ein
//! [`Ziel`] (von [`Verzeichnis::auskunft`] an der Stelle des Namens) und den neuen Namen.
//! Das Ergebnis ist alles oder nichts: entweder für jede betroffene Datei der neue Text
//! mit den geänderten Stellen ([`Umbenannt`]), oder ein Fehler mit allen Stellen, die es
//! verhindern ([`Umbenennfehler`]). Die Abfrage ändert selbst nichts und dient so auch als
//! Vorschau; der Aufrufer schreibt die Texte.
//!
//! Umbenannt wird, was das [`Verzeichnis`] kennt: Größe, Auswahl, Katalog, Wert, Block,
//! Teil, Baustein, Punkt, Datenreihe, Frage und die Datei eines `import`. Jede Datei wird einmal
//! als gelesene Datei durchgegangen; geändert werden genau die Vorkommen des Ziels, auch
//! hinter einem Teil (`s1.n`, über mehrere Ebenen) und in den Klammern eines Teils.
//! Kommentare und gleichnamige Elemente anderer Sichtbereiche bleiben. Eine neue Art von
//! Zeile muss nur das Verzeichnis kennen.
//!
//! Beim Umbenennen einer Datei ändern sich die `import`-Zeilen aller Nutzer, jede relativ
//! zum Ordner ihrer Datei; das Verschieben der Datei selbst macht der Aufrufer.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::ausdruck::gefaltet;
use crate::bibliothek::{loese_auf, ordner_von, relativ};
use crate::lesen::{
    Fehlerart, LeseFehler, ist_schluesselwort, lies_modell_alles_in, ohne_kommentar,
};
use crate::modell::pruefe_groessenname;
use crate::quelltext::{FUNKTIONEN, RESERVIERT};
use crate::textstelle::{Datei, Stelle};
use crate::verzeichnis::{Eintrag, Info, Verzeichnis, Ziel};
use crate::vorschlag::ist_wortzeichen;
use crate::zeilenname::{geschrieben, ist_zeilenname};

/// Eine Datei nach dem Umbenennen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeaenderteDatei {
    /// Ihr Pfad ab der Wurzel des Modellordners.
    pub pfad: String,
    /// Ihr neuer Text.
    pub text: String,
    /// Die geänderten Stellen im alten Text, in der Reihenfolge des Texts.
    pub stellen: Vec<Stelle>,
    /// Was an jeder Stelle jetzt steht: der neue Name, bei einer Datei ihr Pfad relativ
    /// zum Ordner dieser Datei.
    pub eingesetzt: String,
}

/// Das Ergebnis einer Umbenennung: jede Datei, in der sich etwas ändert, nach Pfad
/// geordnet. Alle anderen Dateien des Ordners bleiben, wie sie sind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Umbenannt {
    /// Die geänderten Dateien.
    pub dateien: Vec<GeaenderteDatei>,
}

/// Was eine Umbenennung verhindert.
#[derive(Debug, Clone, PartialEq)]
pub enum Hindernis {
    /// Der neue Name ist dort, wo das Ziel gilt, schon festgelegt.
    NameVergeben {
        /// Pfad der Datei mit der Festlegung.
        datei: String,
        /// Die Festlegung in dieser Datei ([`Stelle::datei`] ist die Datei selbst).
        stelle: Stelle,
    },
    /// Eine Datei, in der der alte Name vorkommt, hat einen eigenen Lesefehler; ob der
    /// Name dort das Ziel meint, ist nicht sicher.
    Lesefehler {
        /// Pfad der Datei.
        datei: String,
        /// Ihr erster eigener Fehler.
        fehler: LeseFehler,
    },
    /// Unter dem neuen Pfad gibt es schon eine Datei.
    DateiVorhanden {
        /// Der Pfad ab der Wurzel.
        pfad: String,
    },
}

/// Mindestens ein [`Hindernis`].
#[derive(Debug, Clone, PartialEq)]
pub struct Hindernisse {
    erstes: Box<Hindernis>,
    weitere: Vec<Hindernis>,
}

impl Hindernisse {
    fn aus(mut alle: Vec<Hindernis>) -> Option<Self> {
        if alle.is_empty() {
            return None;
        }
        let erstes = Box::new(alle.remove(0));
        Some(Self {
            erstes,
            weitere: alle,
        })
    }

    /// Alle Hindernisse, in der Reihenfolge der Dateien.
    pub fn alle(&self) -> impl Iterator<Item = &Hindernis> {
        std::iter::once(&*self.erstes).chain(&self.weitere)
    }
}

/// Warum nichts umbenannt wird.
#[derive(Debug, Clone, PartialEq)]
pub enum Umbenennfehler {
    /// Der neue Name einer Zeile eines Katalogs oder einer Auswahl ist kein Zeilenname
    /// ([`crate::zeilenname::ist_zeilenname`]).
    UngueltigerZeilenname {
        /// Der neue Name.
        name: String,
    },
    /// Der neue Name ist kein gültiger Name (leer, Schlüsselwort, Funktion, ungültige
    /// Zeichen) oder kein gültiger Pfad.
    UngueltigerName {
        /// Der Name.
        name: String,
    },
    /// Keine Datei des Ordners legt das Ziel fest oder nennt es.
    UnbekanntesZiel,
    /// Alle Stellen, die das Umbenennen verhindern.
    Verhindert(Hindernisse),
}

impl fmt::Display for Umbenennfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UngueltigerName { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Name",
                "\"{name}\" is not a valid name"
            ),
            Self::UngueltigerZeilenname { name } => schreibe!(
                f,
                "\"{}\" ist kein gültiger Zeilenname ({})",
                "\"{}\" is not a valid row name ({})",
                name.escape_debug(),
                crate::zeilenname::regel()
            ),
            Self::UnbekanntesZiel => schreibe!(
                f,
                "nichts dieses Namens im Modellordner",
                "nothing of this name in the model folder"
            ),
            Self::Verhindert(h) => {
                schreibe!(f, "Umbenennen nicht möglich:", "renaming not possible:")?;
                for hindernis in h.alle() {
                    match hindernis {
                        Hindernis::NameVergeben { datei, stelle } => schreibe!(
                            f,
                            " der Name ist in \"{datei}\" Zeile {} schon vergeben;",
                            " the name is already taken in \"{datei}\" line {};",
                            stelle.zeile
                        )?,
                        Hindernis::Lesefehler { datei, fehler } => schreibe!(
                            f,
                            " \"{datei}\" hat in Zeile {} einen Fehler ({});",
                            " \"{datei}\" has an error in line {} ({});",
                            fehler.stelle.zeile,
                            fehler.ursache
                        )?,
                        Hindernis::DateiVorhanden { pfad } => {
                            schreibe!(
                                f,
                                " die Datei \"{pfad}\" gibt es schon;",
                                " the file \"{pfad}\" already exists;"
                            )?;
                        }
                    }
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Umbenennfehler {}

/// Der alte Name des Ziels (gefaltet; bei einer Datei ihr Dateiname) und die Datei, auf
/// die es beschränkt ist: Nur Bausteine, ihr Inhalt und Dateien sind in anderen Dateien
/// sichtbar.
fn name_und_reichweite(ziel: &Ziel) -> (&str, Option<&str>) {
    match ziel {
        Ziel::Groesse { bereich, name }
        | Ziel::Auswahl { bereich, name }
        | Ziel::Wert { bereich, name, .. }
        | Ziel::Block { bereich, name }
        | Ziel::Zeile { bereich, name, .. }
        | Ziel::Teil { bereich, name }
        | Ziel::Werkzeug { bereich, name } => (
            name,
            bereich.baustein.is_none().then_some(bereich.datei.as_str()),
        ),
        Ziel::Punkt { datei, name }
        | Ziel::Datenreihe { datei, name }
        | Ziel::Frage { datei, name } => (name, Some(datei)),
        Ziel::Baustein { name, .. } => (name, None),
        Ziel::Datei { pfad } => (pfad.rsplit('/').next().unwrap_or(pfad), None),
    }
}

/// Prüft den neuen Namen für diese Art von Ziel.
fn gueltig(ziel: &Ziel, neu: &str) -> bool {
    match ziel {
        Ziel::Datei { .. } => loese_auf(&[], neu).is_ok_and(|p| p == neu),
        Ziel::Block { .. } | Ziel::Zeile { .. } => {
            !neu.is_empty() && !neu.contains([':', '#', '"'])
        }
        Ziel::Wert { .. } => ist_zeilenname(neu),
        _ => {
            pruefe_groessenname(neu).is_ok()
                && !ist_schluesselwort(neu)
                && !RESERVIERT.contains(&neu)
                && !FUNKTIONEN.contains(&gefaltet(neu).as_ref())
        }
    }
}

/// Der Eintrag, der den neuen Namen dort schon trägt, wo `eintrag` gilt.
fn vergeben(v: &Verzeichnis, nummer: usize, eintrag: &Eintrag, neu: &str) -> Option<usize> {
    let bereich = v.bereiche.get(eintrag.bereich)?;
    let schon = match &eintrag.info {
        Info::Groesse | Info::Auswahl { .. } | Info::Teil { .. } | Info::Werkzeug(_) => {
            bereich.namen.get(neu).copied()
        }
        Info::Block { .. } => bereich.bloecke.get(neu).copied(),
        // Eine Zeile heißt als Block `Gruppe: Zeile`.
        Info::Zeile { gruppe, .. } => v
            .eintraege
            .get(*gruppe)
            .and_then(|g| {
                bereich
                    .bloecke
                    .get(&format!("{}: {neu}", gefaltet(&g.name)))
            })
            .copied(),
        Info::Wert { auswahl } => v.wert_von(*auswahl, neu),
        // Vergeben in der gelesenen Datei oder in der des Bausteins.
        Info::Baustein { .. } => v
            .baustein_fuer(0, neu)
            .or_else(|| v.baustein_fuer(eintrag.stelle.datei.nummer(), neu)),
        Info::Punkt => v.punkte.get(neu).copied(),
        Info::Datenreihe => v.daten.get(neu).copied(),
        Info::Frage => v.fragen.get(neu).copied(),
        Info::Datei { .. } => None,
    };
    schon.filter(|s| *s != nummer)
}

/// Ob `wort` im Text außerhalb von Kommentaren als ganzes Wort (gefaltet) vorkommt.
fn nennt(text: &str, wort: &str) -> bool {
    // Ein Zeilenname in Anführungszeichen ist nicht immer ein Wort (`IPE 200`).
    if !wort.chars().all(|z| ist_wortzeichen(z) || z == '.') {
        return text
            .lines()
            .any(|zeile| gefaltet(ohne_kommentar(zeile)).contains(wort));
    }
    text.lines().any(|zeile| {
        ohne_kommentar(zeile)
            .split(|z: char| !(ist_wortzeichen(z) || (wort.contains('.') && z == '.')))
            .any(|w| gefaltet(w) == wort)
    })
}

/// Der Text mit `neu` an den Stellen (aufsteigend, alle in der gelesenen Datei).
fn ersetzt(text: &str, stellen: &[Stelle], neu: &str) -> String {
    let mut aus = String::with_capacity(text.len() + stellen.len() * neu.len());
    let mut offen = stellen.iter().peekable();
    for (nummer, zeile) in text.split_inclusive('\n').enumerate() {
        let mut ab = 0;
        if offen.peek().is_some_and(|s| s.zeile == nummer + 1) {
            // Das Byte, an dem jedes Zeichen beginnt, und das Ende der Zeile.
            let bytes: Vec<usize> = zeile
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(zeile.len()))
                .collect();
            while let Some(stelle) = offen.next_if(|s| s.zeile == nummer + 1) {
                let grenzen = stelle
                    .spalte
                    .checked_sub(1)
                    .and_then(|von| bytes.get(von).zip(bytes.get(von + stelle.laenge)));
                if let Some((von, bis)) = grenzen
                    && *von >= ab
                {
                    aus.push_str(zeile.get(ab..*von).unwrap_or_default());
                    aus.push_str(neu);
                    ab = *bis;
                }
            }
        }
        aus.push_str(zeile.get(ab..).unwrap_or_default());
    }
    aus
}

/// Benennt `goal` in allen Dateien des Modellordners in `neu` um, siehe
/// [`crate::umbenennen`]. `dateien` sind alle Dateien des Ordners: Pfad ab seiner Wurzel
/// und Text; die Pfade in `goal` zählen ebenso (wie bei [`Verzeichnis::neu`] mit dem Pfad
/// der Datei und diesen Dateien als Quelle). Für eine Datei ist `neu` ihr neuer Pfad ab
/// der Wurzel.
///
/// # Errors
/// [`Umbenennfehler`]; dann ändert sich keine Datei.
pub fn benenne_um(
    dateien: &BTreeMap<String, String>,
    ziel: &Ziel,
    neu: &str,
) -> Result<Umbenannt, Umbenennfehler> {
    let neu = neu.trim();
    if !gueltig(ziel, neu) {
        return Err(match ziel {
            Ziel::Wert { .. } => Umbenennfehler::UngueltigerZeilenname {
                name: neu.to_owned(),
            },
            _ => Umbenennfehler::UngueltigerName {
                name: neu.to_owned(),
            },
        });
    }
    let neu_gefaltet = gefaltet(neu);
    let (alt, reichweite) = name_und_reichweite(ziel);
    let mut hindernisse: Vec<Hindernis> = Vec::new();
    let mut vergebene: BTreeSet<(String, usize, usize)> = BTreeSet::new();
    let mut geaendert = Vec::new();
    let mut bekannt = false;
    if let Ziel::Datei { pfad } = ziel
        && pfad != neu
        && dateien.contains_key(neu)
    {
        hindernisse.push(Hindernis::DateiVorhanden {
            pfad: neu.to_owned(),
        });
    }
    for (pfad, text) in dateien {
        if reichweite.is_some_and(|r| r != pfad) {
            continue;
        }
        let v = Verzeichnis::neu(pfad, text, dateien);
        let mut stellen: Vec<Stelle> = Vec::new();
        for (nummer, eintrag) in v.eintraege.iter().enumerate() {
            if gefaltet(&eintrag.name) != alt && !matches!(eintrag.info, Info::Datei { .. }) {
                continue;
            }
            if v.ziel(eintrag) != *ziel {
                continue;
            }
            bekannt = true;
            if let Some(schon) =
                vergeben(&v, nummer, eintrag, &neu_gefaltet).and_then(|s| v.eintraege.get(s))
                && let Some(datei) = v.dateien().get(schon.stelle.datei.nummer())
                && vergebene.insert((datei.clone(), schon.stelle.zeile, schon.stelle.spalte))
            {
                hindernisse.push(Hindernis::NameVergeben {
                    datei: datei.clone(),
                    stelle: Stelle {
                        datei: Datei::HAUPT,
                        ..schon.stelle
                    },
                });
            }
            stellen.extend(
                v.vorkommen_von(nummer)
                    .iter()
                    .filter_map(|i| v.vorkommen.get(*i))
                    .map(|vorkommen| vorkommen.stelle),
            );
        }
        // Eine Datei mit eigenem Fehler, die den Namen nennt: nicht sicher, was er meint.
        if !stellen.is_empty() || nennt(text, alt) {
            let fehler = lies_modell_alles_in(text, pfad, dateien)
                .fehler
                .into_iter()
                .find(|f| f.art == Fehlerart::Eigen && f.stelle.datei == Datei::HAUPT);
            if let Some(fehler) = fehler {
                hindernisse.push(Hindernis::Lesefehler {
                    datei: pfad.clone(),
                    fehler,
                });
                continue;
            }
        }
        if stellen.is_empty() {
            continue;
        }
        stellen.sort_by_key(|s| (s.zeile, s.spalte));
        stellen.dedup();
        let eingesetzt = match ziel {
            Ziel::Datei { .. } => relativ(&ordner_von(pfad), neu),
            // Eine Zeile steht in Anführungszeichen, wenn ihr Name sie braucht.
            Ziel::Wert { .. } => geschrieben(neu).into_owned(),
            _ => neu.to_owned(),
        };
        geaendert.push(GeaenderteDatei {
            pfad: pfad.clone(),
            text: ersetzt(text, &stellen, &eingesetzt),
            stellen,
            eingesetzt,
        });
    }
    if let Some(hindernisse) = Hindernisse::aus(hindernisse) {
        return Err(Umbenennfehler::Verhindert(hindernisse));
    }
    if !bekannt {
        return Err(Umbenennfehler::UnbekanntesZiel);
    }
    Ok(Umbenannt { dateien: geaendert })
}
