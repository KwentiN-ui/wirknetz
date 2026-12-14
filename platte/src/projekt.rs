//! Die Projektdatei `wirknetz.toml` an der Wurzel des Modellordners (Standardbibliothek S3):
//! welche eigenen Bibliotheken das Projekt einbindet.
//!
//! ```toml
//! [libraries]
//! hydraulik = { path = "../hydraulik" }
//! ```
//!
//! Gelesen wird mit Stellen, damit jede Meldung auf Zeile und Spalte zeigt; geschrieben
//! über `toml_edit`, damit Kommentare und Anordnung bleiben. Ein Fehler in der Datei
//! verhindert nichts: Es gelten die gültigen Einträge. Gelesen wird in jeder Sprache
//! einmal, damit die Meldungen der gewählten Sprache folgen.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use protokoll::{
    Bibliotheksname, PROJEKTDATEI, Projektbibliothek, Projektdatei, Projektmeldung, Textstelle,
};
use toml_edit::{Document, DocumentMut, InlineTable, Item, Table, Value};
use wirknetz_sprache::Beide;

/// Der Abschnitt mit den Bibliotheken.
const BIBLIOTHEKEN: &str = "libraries";
/// Der Schlüssel des Ordners einer Bibliothek.
const PFAD: &str = "path";
/// Schlüssel, die für später vorgesehen sind (eine Bibliothek aus git).
const SPAETER: [&str; 2] = ["git", "rev"];

/// Die gelesene Projektdatei: was der Dienst zeigt, und die Ordner der gültigen Einträge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Projektlage {
    /// Für den Bestand: Einträge und Meldungen, in jeder Sprache.
    pub datei: Beide<Projektdatei>,
    /// Je gültigem Eintrag der Ordner auf der Platte, in der Reihenfolge der Datei.
    pub ordner: Vec<(Bibliotheksname, PathBuf)>,
}

/// Der Pfad der Projektdatei im Modellordner.
#[must_use]
pub fn projektdatei(wurzel: &Path) -> PathBuf {
    wurzel.join(PROJEKTDATEI)
}

/// Liest `wirknetz.toml` im Modellordner. Fehlt sie, gibt es keine Bibliotheken und keine
/// Meldung; ist sie unlesbar, eine Meldung am Anfang.
#[must_use]
pub fn lies_projekt(wurzel: &Path) -> Projektlage {
    match std::fs::read(projektdatei(wurzel)) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => deute(&text, wurzel),
            Err(_) => nur_meldung(|| {
                t!(
                    "Die Datei ist kein UTF-8-Text",
                    "The file is not UTF-8 text"
                )
                .to_owned()
            }),
        },
        Err(f) if f.kind() == std::io::ErrorKind::NotFound => Projektlage::default(),
        Err(f) => nur_meldung(|| f.to_string()),
    }
}

fn nur_meldung(satz: impl Fn() -> String) -> Projektlage {
    Projektlage {
        datei: Beide::bilde(|| Projektdatei {
            vorhanden: true,
            bibliotheken: Vec::new(),
            meldungen: vec![Projektmeldung {
                stelle: Textstelle {
                    zeile: 1,
                    spalte: 1,
                    laenge: 0,
                },
                satz: satz(),
            }],
            fehlerhaft: Vec::new(),
        }),
        ordner: Vec::new(),
    }
}

/// Deutet den Text einer Projektdatei; relative Pfade gelten ab `wurzel`. Prüft auch, ob
/// es die Ordner gibt.
#[must_use]
pub fn deute(text: &str, wurzel: &Path) -> Projektlage {
    let ordner = deute_in_sprache(text, wurzel).ordner;
    Projektlage {
        datei: Beide::bilde(|| deute_in_sprache(text, wurzel).datei),
        ordner,
    }
}

/// Was [`deute`] in der Sprache des Fadens liest.
struct Gedeutet {
    datei: Projektdatei,
    ordner: Vec<(Bibliotheksname, PathBuf)>,
}

#[expect(
    clippy::too_many_lines,
    reason = "eine Prüfung je Regel der Projektdatei, in der Reihenfolge der Datei"
)]
fn deute_in_sprache(text: &str, wurzel: &Path) -> Gedeutet {
    let mut lage = Gedeutet {
        datei: Projektdatei {
            vorhanden: true,
            ..Projektdatei::default()
        },
        ordner: Vec::new(),
    };
    let mut melde = |stelle: Option<Range<usize>>, satz: String| {
        lage.datei.meldungen.push(Projektmeldung {
            stelle: textstelle(text, stelle.unwrap_or(0..0)),
            satz,
        });
    };
    let dokument = match Document::parse(text) {
        Ok(d) => d,
        Err(f) => {
            melde(
                f.span(),
                format!(
                    "{}: {}",
                    t!(
                        "Die Datei ist kein gültiges TOML",
                        "The file is not valid TOML"
                    ),
                    f.message().trim()
                ),
            );
            return lage;
        }
    };
    let wurzeltabelle = dokument.as_table();
    for (schluessel, _) in wurzeltabelle {
        if schluessel != BIBLIOTHEKEN {
            let stelle = wurzeltabelle.key(schluessel).and_then(toml_edit::Key::span);
            melde(
                stelle,
                format!(
                    "{} `{schluessel}`; {}",
                    t!("Unbekannter Abschnitt", "Unknown section"),
                    t!("bekannt ist nur [libraries]", "only [libraries] is known")
                ),
            );
        }
    }
    let Some(abschnitt) = wurzeltabelle.get(BIBLIOTHEKEN) else {
        return lage;
    };
    let Some(abschnitt) = abschnitt.as_table_like() else {
        melde(
            abschnitt.span(),
            t!(
                "[libraries] muss eine Tabelle sein: [libraries] und darunter name = { path = \"…\" }",
                "[libraries] must be a table: [libraries] and below it name = { path = \"…\" }"
            )
            .to_owned(),
        );
        return lage;
    };
    let mut gesehen: Vec<PathBuf> = Vec::new();
    for (name, eintrag) in abschnitt.iter() {
        let namensstelle = abschnitt.get_key_value(name).and_then(|(k, _)| k.span());
        let Some(bname) = Bibliotheksname::neu(name) else {
            melde(
                namensstelle,
                format!(
                    "`{name}`: {}",
                    t!(
                        "Der Name einer Bibliothek besteht aus Buchstaben, Ziffern und _ und beginnt nicht mit einer Ziffer",
                        "a library name consists of letters, digits and _ and does not start with a digit"
                    )
                ),
            );
            continue;
        };
        if bname.ist_std() {
            melde(
                namensstelle,
                t!(
                    "`std` ist die mitgelieferte Standardbibliothek; wähle einen anderen Namen",
                    "`std` is the shipped standard library; choose another name"
                )
                .to_owned(),
            );
            continue;
        }
        let Some(felder) = eintrag.as_table_like() else {
            melde(
                eintrag.span().or(namensstelle),
                format!(
                    "`{name}`: {} {name} = {{ path = \"../{name}\" }}",
                    t!("so eintragen:", "write it like this:")
                ),
            );
            lage.datei.fehlerhaft.push(bname);
            continue;
        };
        let mut pfad: Option<(&str, Option<Range<usize>>)> = None;
        let mut gueltig = true;
        for (schluessel, wert) in felder.iter() {
            let stelle = felder.get_key_value(schluessel).and_then(|(k, _)| k.span());
            if schluessel == PFAD {
                if let Some(p) = wert.as_str() {
                    pfad = Some((p, wert.span()));
                } else {
                    melde(
                        wert.span().or(stelle),
                        t!(
                            "path ist ein Text in Anführungszeichen",
                            "path is a text in quotes"
                        )
                        .to_owned(),
                    );
                    gueltig = false;
                }
            } else if SPAETER.contains(&schluessel) {
                // `git` und `rev` gehören zusammen: eine Meldung je Eintrag.
                if !gueltig {
                    continue;
                }
                melde(
                    stelle,
                    format!(
                        "`{schluessel}`: {}",
                        t!(
                            "Bibliotheken aus git kommen später; bis dahin path = \"…\" auf einen Ordner",
                            "libraries from git come later; until then use path = \"…\" to a folder"
                        )
                    ),
                );
                gueltig = false;
            } else {
                melde(
                    stelle,
                    format!(
                        "{} `{schluessel}`; {}",
                        t!("Unbekannter Schlüssel", "Unknown key"),
                        t!("bekannt ist nur path", "only path is known")
                    ),
                );
                gueltig = false;
            }
        }
        if !gueltig {
            lage.datei.fehlerhaft.push(bname);
            continue;
        }
        let Some((geschrieben, wertstelle)) = pfad else {
            melde(
                namensstelle,
                format!(
                    "`{name}`: {} {name} = {{ path = \"../{name}\" }}",
                    t!("path fehlt:", "path is missing:")
                ),
            );
            lage.datei.fehlerhaft.push(bname);
            continue;
        };
        let ordner = loese_auf(wurzel, geschrieben);
        if !ordner.is_dir() {
            melde(
                wertstelle,
                format!(
                    "{} {}",
                    t!("Den Ordner gibt es nicht:", "The folder does not exist:"),
                    ordner.display()
                ),
            );
            lage.datei.fehlerhaft.push(bname);
            continue;
        }
        let echt = std::fs::canonicalize(&ordner).unwrap_or_else(|_| ordner.clone());
        if gesehen.contains(&echt) {
            melde(
                wertstelle,
                t!(
                    "Diesen Ordner nennt schon ein anderer Eintrag",
                    "Another entry already names this folder"
                )
                .to_owned(),
            );
            continue;
        }
        gesehen.push(echt);
        lage.datei.bibliotheken.push(Projektbibliothek {
            name: bname.clone(),
            pfad: geschrieben.to_owned(),
            ordner: ordner.display().to_string(),
        });
        lage.ordner.push((bname, ordner));
    }
    lage
}

/// Zeile und Spalte (ab 1, in Zeichen) und Länge in Zeichen zu einem Bereich in Bytes.
fn textstelle(text: &str, bereich: Range<usize>) -> Textstelle {
    let von = bereich.start.min(text.len());
    let davor = text.get(..von).unwrap_or("");
    let zeile = davor.matches('\n').count() + 1;
    let zeilenanfang = davor.rfind('\n').map_or(0, |i| i + 1);
    let spalte = davor.get(zeilenanfang..).unwrap_or("").chars().count() + 1;
    let laenge = text
        .get(von..bereich.end.clamp(von, text.len()))
        .unwrap_or("")
        .chars()
        .count();
    Textstelle {
        zeile,
        spalte,
        laenge,
    }
}

/// Ob der Pfad unter Windows oder hier absolut ist: `/…`, `\\…` oder `C:…`.
fn ist_absolut(pfad: &str) -> bool {
    let mut z = pfad.chars();
    pfad.starts_with('/')
        || pfad.starts_with('\\')
        || (z.next().is_some_and(|b| b.is_ascii_alphabetic()) && z.next() == Some(':'))
}

/// Der Ordner zu einem geschriebenen Pfad: absolut, wie er ist; sonst ab `wurzel`. `\` und
/// `/` trennen beide.
#[must_use]
pub fn loese_auf(wurzel: &Path, geschrieben: &str) -> PathBuf {
    let einheitlich = geschrieben.replace('\\', "/");
    if ist_absolut(geschrieben) {
        return PathBuf::from(if cfg!(windows) {
            geschrieben.to_owned()
        } else {
            einheitlich
        });
    }
    let mut ordner = wurzel.to_path_buf();
    for glied in einheitlich.split('/') {
        match glied {
            "" | "." => {}
            ".." => {
                if !ordner.pop() {
                    ordner.push("..");
                }
            }
            g => ordner.push(g),
        }
    }
    ordner
}

/// Der Pfad, unter dem `ordner` in die Projektdatei kommt: relativ mit `/`, wenn er neben
/// dem Projekt oder darunter liegt, sonst absolut.
#[must_use]
pub fn eintragspfad(wurzel: &Path, ordner: &Path) -> String {
    let echt = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (wurzel, ordner) = (echt(wurzel), echt(ordner));
    let glieder = |p: &Path| -> Option<Vec<String>> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| c.as_os_str().to_str().map(ToOwned::to_owned))
            .collect()
    };
    let absolut = || ordner.to_string_lossy().replace('\\', "/");
    if let Ok(rest) = ordner.strip_prefix(&wurzel)
        && let Some(g) = glieder(rest)
    {
        return if g.is_empty() {
            ".".to_owned()
        } else {
            g.join("/")
        };
    }
    if let Some(eltern) = wurzel.parent()
        && let Ok(rest) = ordner.strip_prefix(eltern)
        && let Some(g) = glieder(rest)
        && !g.is_empty()
    {
        return format!("../{}", g.join("/"));
    }
    absolut()
}

/// Trägt die Bibliothek `name` mit dem Ordner `ordner` in `wirknetz.toml` ein; legt die
/// Datei an, wenn sie fehlt. Kommentare und Anordnung bleiben. Ein Eintrag gleichen Namens
/// bekommt den neuen Pfad.
///
/// # Errors
/// Die Datei ist kein TOML oder lässt sich nicht lesen oder schreiben.
pub fn trage_ein(wurzel: &Path, name: &Bibliotheksname, ordner: &Path) -> std::io::Result<()> {
    let pfad = eintragspfad(wurzel, ordner);
    aendere(wurzel, |dokument| {
        let abschnitt = dokument
            .entry(BIBLIOTHEKEN)
            .or_insert_with(|| Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or_else(|| {
                ungueltig(t!(
                    "[libraries] ist keine Tabelle",
                    "[libraries] is not a table"
                ))
            })?;
        let mut eintrag = InlineTable::new();
        eintrag.insert(PFAD, Value::from(pfad.as_str()));
        match abschnitt
            .get_mut(name.als_str())
            .and_then(Item::as_table_like_mut)
        {
            Some(alt) => {
                alt.insert(PFAD, Item::Value(Value::from(pfad.as_str())));
            }
            None => {
                abschnitt.insert(name.als_str(), Item::Value(Value::InlineTable(eintrag)));
            }
        }
        Ok(())
    })
}

/// Nimmt die Bibliothek `name` aus `wirknetz.toml`; ihre Dateien bleiben.
///
/// # Errors
/// Wie [`trage_ein`].
pub fn trage_aus(wurzel: &Path, name: &Bibliotheksname) -> std::io::Result<()> {
    aendere(wurzel, |dokument| {
        if let Some(abschnitt) = dokument
            .get_mut(BIBLIOTHEKEN)
            .and_then(Item::as_table_like_mut)
        {
            abschnitt.remove(name.als_str());
        }
        Ok(())
    })
}

fn ungueltig(satz: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, satz.to_owned())
}

/// Liest die Projektdatei (oder einen Anfang mit Kommentar), ändert sie und schreibt sie
/// über eine Zwischendatei.
fn aendere(
    wurzel: &Path,
    aenderung: impl FnOnce(&mut DocumentMut) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let ziel = projektdatei(wurzel);
    let text = match std::fs::read_to_string(&ziel) {
        Ok(t) => t,
        Err(f) if f.kind() == std::io::ErrorKind::NotFound => t!(
            "# Bibliotheken dieses Projekts. Dateien sprechen sie als @name/… an.\n",
            "# Libraries of this project. Files refer to them as @name/….\n"
        )
        .to_owned(),
        Err(f) => return Err(f),
    };
    let mut dokument: DocumentMut = text
        .parse()
        .map_err(|f: toml_edit::TomlError| ungueltig(f.message()))?;
    aenderung(&mut dokument)?;
    crate::schreibe_ueber_zwischendatei(&ziel, &dokument.to_string())
}

#[cfg(test)]
mod tests {
    use super::{ist_absolut, loese_auf, textstelle};
    use std::path::Path;

    #[test]
    fn stellen_und_pfade() {
        let s = textstelle("a\nbä = 1\n", 6..7);
        assert_eq!((s.zeile, s.spalte, s.laenge), (2, 4, 1));
        assert!(ist_absolut("C:/x") && ist_absolut("c:\\x") && ist_absolut("/x"));
        assert!(!ist_absolut("../x") && !ist_absolut("x"));
        assert_eq!(
            loese_auf(Path::new("/a/b"), "..\\c/d"),
            Path::new("/a/c/d").to_path_buf()
        );
    }
}
