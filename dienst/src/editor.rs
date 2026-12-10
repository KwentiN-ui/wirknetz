//! Hilfen für den Code-Editor aus dem Verzeichnis des Kerns (M19): Vorschläge an der
//! Schreibmarke, Auskunft über einen Namen, Korrekturen zu den eigenen Fehlern, Formatieren.

use protokoll::{
    EditorOrt, Editorersetzung, Editorkorrektur, Editorvorschlaege, Editorvorschlag, PruefAnfrage,
};
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::{Stelle, Textort};
use wirknetz_kern::verzeichnis::{Auskunft, Bedeutung, Verzeichnis};
use wirknetz_kern::vorschlag::Vorschlagsart;
use wirknetz_kern::{Art, Fehlerart, lies_modell_alles_mit};

use crate::bestand::Bestand;
use crate::lesen::Ordnerquelle;

/// Die Schlüsselwörter des Textformats für die Hervorhebung im Editor, aus denselben
/// Listen, aus denen der Kern liest.
#[must_use]
pub fn editor_schluessel() -> protokoll::Editorschluessel {
    let w = wirknetz_kern::schluesselwoerter();
    let text = |v: Vec<&str>| v.into_iter().map(str::to_owned).collect();
    protokoll::Editorschluessel {
        zeilenanfang: text(w.zeilenanfang),
        ueberall: text(w.ueberall),
    }
}

/// So viele Korrekturen je Meldung höchstens.
const KORREKTUREN_JE_MELDUNG: usize = 4;

impl Bestand {
    /// Die Ersetzungen, die den Text des Editors formatieren (Regeln in
    /// [`wirknetz_kern::formatieren`]); leer, wenn er schon formatiert ist. Stücke mit eigenem
    /// Lesefehler bleiben, wie sie sind. `use` gilt wie beim Speichern ab dem Ordner der
    /// Datei.
    #[must_use]
    pub fn editor_formatieren(&self, anfrage: &PruefAnfrage) -> Vec<Editorersetzung> {
        let texte = self.texte();
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        Quelltext::lies_in(anfrage.datei.als_str(), &anfrage.text, &wurzel)
            .formatiert()
            .ersetzungen
            .into_iter()
            .map(|e| Editorersetzung {
                von_zeile: e.spanne.von.zeile,
                von_spalte: e.spanne.von.spalte,
                bis_zeile: e.spanne.bis.zeile,
                bis_spalte: e.spanne.bis.spalte,
                text: e.text,
            })
            .collect()
    }

    /// Was an der Schreibmarke stehen kann, mit Beschreibung und Einheit der Größen.
    #[must_use]
    pub fn editor_vorschlaege(&self, ort: &EditorOrt) -> Editorvorschlaege {
        let texte = self.texte();
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        let verzeichnis = Verzeichnis::neu(ort.datei.als_str(), &ort.text, &wurzel);
        let v = verzeichnis.vorschlaege(
            Textort {
                zeile: ort.zeile,
                spalte: ort.spalte,
            },
            &wurzel,
        );
        Editorvorschlaege {
            spalte: v.ersetzt.spalte,
            laenge: v.ersetzt.laenge,
            liste: v
                .liste
                .into_iter()
                .map(|x| {
                    let info = match (&x.beschreibung, &x.einheit, &x.baustein) {
                        (_, _, Some(b)) => format!("Baustein {b}"),
                        (Some(b), Some(e), None) if !b.is_empty() => format!("{b} [{e}]"),
                        (_, Some(e), None) => format!("[{e}]"),
                        (Some(b), None, None) => b.clone(),
                        (None, None, None) => String::new(),
                    };
                    Editorvorschlag {
                        text: x.text,
                        art: vorschlagsart(x.art).to_owned(),
                        info,
                    }
                })
                .collect(),
        }
    }

    /// Kurzer Text über den Namen an einem Ort (für das Kärtchen beim Überfahren); `None`,
    /// wenn dort nichts Benanntes steht.
    #[must_use]
    pub fn editor_auskunft(&self, ort: &EditorOrt) -> Option<String> {
        let texte = self.texte();
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        let verzeichnis = Verzeichnis::neu(ort.datei.als_str(), &ort.text, &wurzel);
        match verzeichnis.auskunft(Textort {
            zeile: ort.zeile,
            spalte: ort.spalte,
        }) {
            Auskunft::Nichts | Auskunft::Konstante { .. } => None,
            Auskunft::Schluesselwort { wort, .. } => Some(format!("Schlüsselwort {wort}")),
            Auskunft::Funktion { name, .. } => Some(format!("Funktion {name}")),
            Auskunft::Name(n) => {
                let hier = n
                    .festlegung
                    .filter(|s| s.datei == wirknetz_kern::textstelle::Datei::HAUPT);
                let wo = hier
                    .map(|s| format!(" · festgelegt in Zeile {}", s.zeile))
                    .unwrap_or_default();
                // Ein Block wird nicht benutzt, er legt fest: seine Formel sagt mehr.
                let formel = matches!(n.bedeutung, Bedeutung::Block { .. })
                    .then(|| hier.and_then(|s| blockformel(&ort.text, s.zeile)))
                    .flatten();
                let benutzt = match (&formel, n.verwendungen.len()) {
                    (Some(f), _) => format!(": {f}"),
                    (None, 0) => " · nirgends benutzt".to_owned(),
                    (None, 1) => " · 1× benutzt".to_owned(),
                    (None, k) => format!(" · {k}× benutzt"),
                };
                let was = match &n.bedeutung {
                    Bedeutung::Groesse(Some(g)) => {
                        let art = match g.art() {
                            Some(Art::Waehlbar) => ", wählbar",
                            Some(Art::Abzudecken) => ", abzudecken",
                            Some(Art::Unsicher) => ", unsicher",
                            None => "",
                        };
                        let b = g.beschreibung().unwrap_or("");
                        if b.is_empty() {
                            format!("Größe {} [{}]{art}", n.name, g.einheit())
                        } else {
                            format!("{b}: Größe {} [{}]{art}", n.name, g.einheit())
                        }
                    }
                    Bedeutung::Groesse(None) => format!("Größe {}", n.name),
                    Bedeutung::Auswahl { werte } => {
                        format!("Auswahl {}: {}", n.name, werte.join(", "))
                    }
                    Bedeutung::Katalog { zeilen } => {
                        format!("Katalog {} mit {} Zeilen", n.name, zeilen.len())
                    }
                    Bedeutung::Wert { auswahl } => format!("Wert von {auswahl}"),
                    Bedeutung::Block { nachweis: true } => format!("Nachweis {}", n.name),
                    Bedeutung::Block { nachweis: false } => format!("Block {}", n.name),
                    Bedeutung::Teil { baustein } => {
                        format!("Teil {} aus Baustein {baustein}", n.name)
                    }
                    Bedeutung::Baustein => format!("Baustein {}", n.name),
                    Bedeutung::Punkt => format!("Punkt {}", n.name),
                    Bedeutung::Frage => format!("Frage {}", n.name),
                    Bedeutung::Datenreihe => format!("Datenreihe {}", n.name),
                    Bedeutung::Datei => format!("Datei {}", n.name),
                };
                if formel.is_some() {
                    Some(format!("{was}{benutzt}{wo}"))
                } else {
                    Some(format!("{was}{wo}{benutzt}"))
                }
            }
        }
    }

    /// Korrekturen zu den eigenen Fehlern des Texts und zu Hinweisen mit Vorschlag (Namen in
    /// gespeicherten Fragen): je Meldung, was sie behebt, als ganzer Text danach.
    #[must_use]
    pub fn editor_korrekturen(&self, anfrage: &PruefAnfrage) -> Vec<Editorkorrektur> {
        let texte = self.texte();
        let neben = Ordnerquelle {
            ordner: anfrage.datei.ordner(),
            texte: &texte,
        };
        let wurzel = Ordnerquelle {
            ordner: "",
            texte: &texte,
        };
        let gelesen = lies_modell_alles_mit(&anfrage.text, &neben);
        let eigene: Vec<_> = gelesen
            .fehler
            .iter()
            .filter(|f| {
                f.art == Fehlerart::Eigen
                    && f.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
            })
            .collect();
        // Hinweise mit Vorschlägen: Namen in gespeicherten Fragen.
        let hinweise: Vec<_> = gelesen
            .hinweise
            .iter()
            .filter(|h| {
                matches!(h.ursache, wirknetz_kern::bild::Hinweisursache::Frage { .. })
                    && h.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
            })
            .collect();
        if eigene.is_empty() && hinweise.is_empty() {
            return Vec::new();
        }
        let verzeichnis = Verzeichnis::neu(anfrage.datei.als_str(), &anfrage.text, &wurzel);
        let mut liste = Vec::new();
        for h in hinweise {
            for k in verzeichnis
                .korrekturen_zu_hinweis(h, &wurzel)
                .into_iter()
                .take(KORREKTUREN_JE_MELDUNG)
            {
                let Some((titel, text)) = anwenden(&anfrage.text, &k, &neben) else {
                    continue;
                };
                liste.push(Editorkorrektur {
                    zeile: h.stelle.zeile,
                    spalte: h.stelle.spalte,
                    laenge: h.stelle.laenge,
                    titel,
                    text,
                });
            }
        }
        // Werte ohne Einheit: alle der Datei auf einmal, damit ein altes Modell mit einem
        // Griff stimmt.
        let ohne_einheit: Vec<(wirknetz_kern::textstelle::Stelle, &str)> = eigene
            .iter()
            .filter_map(|f| match &f.ursache {
                wirknetz_kern::LeseUrsache::EinheitenFehlen { ersatz, .. } => {
                    Some((f.stelle, ersatz.as_str()))
                }
                _ => None,
            })
            .collect();
        let alle_einheiten = (ohne_einheit.len() > 1)
            .then(|| einheiten_ergaenzt(&anfrage.text, &ohne_einheit))
            .flatten();
        for f in eigene {
            if let (Some(ergebnis), wirknetz_kern::LeseUrsache::EinheitenFehlen { .. }) =
                (&alle_einheiten, &f.ursache)
            {
                liste.push(Editorkorrektur {
                    zeile: f.stelle.zeile,
                    spalte: f.stelle.spalte,
                    laenge: f.stelle.laenge,
                    titel: format!(
                        "Einheiten in der ganzen Datei ergänzen ({} Stellen)",
                        ohne_einheit.len()
                    ),
                    text: ergebnis.clone(),
                });
            }
            for k in verzeichnis
                .korrekturen(f, &wurzel)
                .into_iter()
                .take(KORREKTUREN_JE_MELDUNG)
            {
                let Some((titel, text)) = anwenden(&anfrage.text, &k, &neben) else {
                    continue;
                };
                liste.push(Editorkorrektur {
                    zeile: f.stelle.zeile,
                    spalte: f.stelle.spalte,
                    laenge: f.stelle.laenge,
                    titel,
                    text,
                });
            }
        }
        liste
    }
}

fn vorschlagsart(art: Vorschlagsart) -> &'static str {
    match art {
        Vorschlagsart::Zeilenanfang | Vorschlagsart::Wort => "Schlüsselwort",
        Vorschlagsart::Groesse => "Größe",
        Vorschlagsart::Auswahl => "Auswahl",
        Vorschlagsart::Katalog => "Katalog",
        Vorschlagsart::Teil => "Teil",
        Vorschlagsart::Block => "Block",
        Vorschlagsart::Baustein => "Baustein",
        Vorschlagsart::Wert => "Wert",
        Vorschlagsart::Funktion => "Funktion",
        Vorschlagsart::Konstante => "Konstante",
        Vorschlagsart::Datei => "Datei",
        Vorschlagsart::Einheit => "Einheit",
        Vorschlagsart::Datenreihe => "Datenreihe",
        Vorschlagsart::Punkt => "Punkt",
    }
}

/// Titel und Text nach der Korrektur; `None`, wenn sie sich nicht anwenden lässt.
fn anwenden(
    text: &str,
    k: &Korrektur,
    quelle: &dyn wirknetz_kern::Quelle,
) -> Option<(String, String)> {
    match k {
        Korrektur::Ersetze {
            art: Ersetzungsart::Dezimalpunkt,
            stelle,
            ..
        } => {
            // Gleich alle Zahlen der Zeile: wer ein Komma schreibt, schreibt meist mehrere.
            let (anzahl, ergebnis) = dezimalpunkte(text, stelle.zeile)?;
            let titel = if anzahl == 1 {
                "Dezimalpunkt statt Komma".to_owned()
            } else {
                format!("Dezimalpunkt statt Komma ({anzahl}× in der Zeile)")
            };
            Some((titel, ergebnis))
        }
        Korrektur::Ersetze {
            art,
            stelle,
            text: neu,
        } => {
            let (von, bis) = bytes(text, *stelle)?;
            let alt = text.get(von..bis)?;
            let titel = match art {
                Ersetzungsart::AehnlicherName
                | Ersetzungsart::Zeilenanfang
                | Ersetzungsart::Datei
                | Ersetzungsart::Dezimalpunkt => format!("„{alt}“ durch „{neu}“ ersetzen"),
                Ersetzungsart::EndeErgaenzen => "Zeile „ende“ ergänzen".to_owned(),
                Ersetzungsart::Anfuehrungszeichen => format!("„{alt}“ in Anführungszeichen setzen"),
                Ersetzungsart::Einheit => format!("Einheit ergänzen: „{neu}“"),
            };
            let mut ergebnis = String::with_capacity(text.len() + neu.len());
            ergebnis.push_str(text.get(..von)?);
            ergebnis.push_str(neu);
            ergebnis.push_str(text.get(bis..)?);
            Some((titel, ergebnis))
        }
        Korrektur::ErsetzeAlle {
            art,
            stellen,
            text: neu,
        } => {
            // Alle oder keine, von hinten nach vorn: so bleiben die vorderen Stellen gültig.
            let mut bereiche = stellen
                .iter()
                .map(|s| bytes(text, *s))
                .collect::<Option<Vec<_>>>()?;
            let (von, bis) = *bereiche.first()?;
            let alt = text.get(von..bis)?.to_owned();
            bereiche.sort_unstable();
            let mut ergebnis = text.to_owned();
            for (von, bis) in bereiche.into_iter().rev() {
                ergebnis.replace_range(von..bis, neu);
            }
            let n = stellen.len();
            let titel = match art {
                Ersetzungsart::Anfuehrungszeichen => {
                    format!("„{alt}“ in Anführungszeichen setzen ({n}× in der Datei)")
                }
                _ => format!("„{alt}“ durch „{neu}“ ersetzen ({n}× in der Datei)"),
            };
            Some((titel, ergebnis))
        }
        Korrektur::Anlegen { ort, text: zeile } => {
            let mut q = Quelltext::lies_mit(text, quelle);
            let einfuegeort = q.einfuegeort(ort)?;
            q.fuege_ein(einfuegeort, zeile).ok()?;
            let name = zeile
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            Some((format!("Größe {name} anlegen"), q.schreibe()))
        }
    }
}

/// Byte-Bereich einer Stelle (Zeile, Spalte und Länge in Zeichen) im Text.
fn bytes(text: &str, stelle: Stelle) -> Option<(usize, usize)> {
    let mut anfang = 0;
    for (nr, zeile) in text.split('\n').enumerate() {
        if nr + 1 == stelle.zeile {
            let zeile = zeile.strip_suffix('\r').unwrap_or(zeile);
            let zeichen: Vec<(usize, char)> = zeile.char_indices().collect();
            let bei = |spalte: usize| -> Option<usize> {
                let i = spalte.checked_sub(1)?;
                match zeichen.get(i) {
                    Some((b, _)) => Some(*b),
                    None if i == zeichen.len() => Some(zeile.len()),
                    None => None,
                }
            };
            let von = bei(stelle.spalte)?;
            let bis = bei(stelle.spalte + stelle.laenge)?;
            return Some((anfang + von, anfang + bis));
        }
        anfang += zeile.len() + 1;
    }
    None
}

/// Die Formel eines Blocks aus seiner Zeile (`zeile` ab 1): alles nach dem ersten
/// Doppelpunkt, gekürzt auf eine lesbare Länge; `None`, wenn dort keine steht.
fn blockformel(text: &str, zeile: usize) -> Option<String> {
    const HOECHSTENS: usize = 90;
    let z = text.lines().nth(zeile.checked_sub(1)?)?;
    let (_, rest) = z.split_once(':')?;
    let f = rest.split('#').next().unwrap_or("").trim();
    if f.is_empty() {
        return None;
    }
    if f.chars().count() > HOECHSTENS {
        let kurz: String = f.chars().take(HOECHSTENS).collect();
        Some(format!("{kurz}…"))
    } else {
        Some(f.to_owned())
    }
}

/// Der Text mit jedem Ersatz an seiner Stelle, von hinten nach vorn. `None`, wenn eine
/// Stelle nicht im Text liegt oder zwei sich überschneiden.
fn einheiten_ergaenzt(
    text: &str,
    ersaetze: &[(wirknetz_kern::textstelle::Stelle, &str)],
) -> Option<String> {
    let mut bereiche = ersaetze
        .iter()
        .map(|(s, neu)| Some((bytes(text, *s)?, *neu)))
        .collect::<Option<Vec<_>>>()?;
    bereiche.sort_unstable_by_key(|((von, _), _)| *von);
    if bereiche.windows(2).any(|w| match w {
        [((_, bis), _), ((von, _), _)] => von < bis,
        _ => false,
    }) {
        return None;
    }
    let mut ergebnis = text.to_owned();
    for ((von, bis), neu) in bereiche.into_iter().rev() {
        ergebnis.replace_range(von..bis, neu);
    }
    Some(ergebnis)
}

/// Ersetzt in Zeile `zeile` (ab 1) jedes Komma zwischen zwei Ziffern außerhalb von
/// Anführungszeichen durch einen Punkt. Anzahl und neuer Text; `None` ohne ein solches Komma.
fn dezimalpunkte(text: &str, zeile: usize) -> Option<(usize, String)> {
    let mut anzahl = 0;
    let mut ergebnis = String::with_capacity(text.len());
    for (nr, z) in text.split_inclusive('\n').enumerate() {
        if nr + 1 != zeile {
            ergebnis.push_str(z);
            continue;
        }
        let zeichen: Vec<char> = z.chars().collect();
        let mut in_text = false;
        for (i, c) in zeichen.iter().enumerate() {
            match c {
                '"' => in_text = !in_text,
                '#' if !in_text => {
                    ergebnis.extend(zeichen.iter().skip(i));
                    break;
                }
                ',' if !in_text
                    && i.checked_sub(1)
                        .and_then(|v| zeichen.get(v))
                        .is_some_and(char::is_ascii_digit)
                    && zeichen.get(i + 1).is_some_and(char::is_ascii_digit) =>
                {
                    anzahl += 1;
                    ergebnis.push('.');
                    continue;
                }
                _ => {}
            }
            ergebnis.push(*c);
        }
    }
    (anzahl > 0).then_some((anzahl, ergebnis))
}

#[cfg(test)]
mod zeilen_tests {
    use super::{blockformel, dezimalpunkte};

    #[test]
    fn alle_kommas_der_zeile_aber_nicht_im_text() {
        let t = "a\nquantity b [m] design 0,04..0,2 \"Maß 1,5\" # 2,5\nc 1,2\n";
        assert_eq!(
            dezimalpunkte(t, 2),
            Some((
                2,
                "a\nquantity b [m] design 0.04..0.2 \"Maß 1,5\" # 2,5\nc 1,2\n".to_owned()
            ))
        );
        assert_eq!(dezimalpunkte(t, 1), None);
    }

    #[test]
    fn formel_nach_dem_doppelpunkt() {
        let t = "block Teilkreis Rad:   d2 = m*z2  # Kommentar\nblock x\n";
        assert_eq!(blockformel(t, 1).as_deref(), Some("d2 = m*z2"));
        assert_eq!(blockformel(t, 2), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wirknetz_kern::textstelle::Datei;

    #[test]
    fn bytes_mit_umlaut_und_crlf() {
        let text = "a\r\nquantity x\r\n";
        let s = Stelle {
            datei: Datei::HAUPT,
            zeile: 2,
            spalte: 10,
            laenge: 1,
        };
        let (von, bis) = bytes(text, s).unwrap_or_default();
        assert_eq!(text.get(von..bis), Some("x"));
    }
}
