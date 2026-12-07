//! Hilfen für den Code-Editor aus dem Verzeichnis des Kerns (M19): Vorschläge an der
//! Schreibmarke, Auskunft über einen Namen, Korrekturen zu den eigenen Fehlern.

use protokoll::{EditorOrt, Editorkorrektur, Editorvorschlaege, Editorvorschlag, PruefAnfrage};
use wirknetz_kern::korrektur::{Ersetzungsart, Korrektur};
use wirknetz_kern::quelltext::Quelltext;
use wirknetz_kern::textstelle::{Stelle, Textort};
use wirknetz_kern::verzeichnis::{Auskunft, Bedeutung, Verzeichnis};
use wirknetz_kern::vorschlag::Vorschlagsart;
use wirknetz_kern::{Art, Fehlerart, lies_modell_alles_mit};

use crate::bestand::Bestand;
use crate::lesen::Ordnerquelle;

/// So viele Korrekturen je Meldung höchstens.
const KORREKTUREN_JE_MELDUNG: usize = 4;

impl Bestand {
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
                let wo = n
                    .festlegung
                    .filter(|s| s.datei == wirknetz_kern::textstelle::Datei::HAUPT)
                    .map(|s| format!(" · festgelegt in Zeile {}", s.zeile))
                    .unwrap_or_default();
                let benutzt = match n.verwendungen.len() {
                    0 => " · nirgends benutzt".to_owned(),
                    1 => " · 1× benutzt".to_owned(),
                    k => format!(" · {k}× benutzt"),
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
                    Bedeutung::Datenreihe => format!("Datenreihe {}", n.name),
                    Bedeutung::Datei => format!("Datei {}", n.name),
                };
                Some(format!("{was}{wo}{benutzt}"))
            }
        }
    }

    /// Korrekturen zu den eigenen Fehlern des Texts: je Meldung, was sie behebt, als ganzer
    /// Text danach.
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
        if eigene.is_empty() {
            return Vec::new();
        }
        let verzeichnis = Verzeichnis::neu(anfrage.datei.als_str(), &anfrage.text, &wurzel);
        let mut liste = Vec::new();
        for f in eigene {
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
        Vorschlagsart::Baustein => "Baustein",
        Vorschlagsart::Wert => "Wert",
        Vorschlagsart::Funktion => "Funktion",
        Vorschlagsart::Konstante => "Konstante",
        Vorschlagsart::Datei => "Datei",
        Vorschlagsart::Einheit => "Einheit",
        Vorschlagsart::Datenreihe => "Datenreihe",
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
            art,
            stelle,
            text: neu,
        } => {
            let (von, bis) = bytes(text, *stelle)?;
            let alt = text.get(von..bis)?;
            let titel = match art {
                Ersetzungsart::AehnlicherName
                | Ersetzungsart::Zeilenanfang
                | Ersetzungsart::Datei => format!("„{alt}“ durch „{neu}“ ersetzen"),
                Ersetzungsart::Dezimalpunkt => format!("Dezimalpunkt: „{alt}“ → „{neu}“"),
                Ersetzungsart::EndeErgaenzen => "Zeile „ende“ ergänzen".to_owned(),
            };
            let mut ergebnis = String::with_capacity(text.len() + neu.len());
            ergebnis.push_str(text.get(..von)?);
            ergebnis.push_str(neu);
            ergebnis.push_str(text.get(bis..)?);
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

#[cfg(test)]
mod tests {
    use super::*;
    use wirknetz_kern::textstelle::Datei;

    #[test]
    fn bytes_mit_umlaut_und_crlf() {
        let text = "a\r\ngröße x\r\n";
        let s = Stelle {
            datei: Datei::HAUPT,
            zeile: 2,
            spalte: 7,
            laenge: 1,
        };
        let (von, bis) = bytes(text, s).unwrap_or_default();
        assert_eq!(text.get(von..bis), Some("x"));
    }
}
