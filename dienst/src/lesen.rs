//! Eine Datei des Modellordners lesen: Art, Meldungen mit Datei und Stelle, genutzte
//! Dateien und, wenn der Text keinen Fehler hat, das Modell.

use std::collections::BTreeMap;

use protokoll::{DateiPfad, Dateiart, LadeFehler, Meldung, Meldungsart, Textstelle};
use wirknetz_kern::quelltext::{Elementart, Quelltext, Stueckart};
use wirknetz_kern::{Fehlerart, LeseFehler, Modell, lies_modell_alles_mit};

use crate::bestand::lade_fehler;

/// Was das Lesen einer Datei ergibt.
pub(crate) struct Lesung {
    pub(crate) art: Dateiart,
    /// Alle Meldungen, die der gelesenen Datei zuerst, dann nach Datei und Stelle.
    pub(crate) meldungen: Vec<Meldung>,
    /// Der erste Fehler für die Modellliste.
    pub(crate) erster: Option<LadeFehler>,
    /// Die Dateien, die das Lesen (auch mittelbar) geladen hat, ohne die gelesene.
    pub(crate) nutzt: Vec<DateiPfad>,
    /// Das Modell, nur wenn es keine Meldung gibt.
    pub(crate) modell: Option<Modell>,
}

impl Lesung {
    /// Ob die gelesene Datei selbst einen eigenen Fehler hat; dann wird sie nicht
    /// gespeichert.
    pub(crate) fn hat_eigene_fehler(&self, pfad: &DateiPfad) -> bool {
        self.meldungen
            .iter()
            .any(|m| m.art == Meldungsart::Eigen && &m.datei == pfad)
    }
}

/// Die Texte des Modellordners für `nutze`, aus Sicht der gelesenen Datei: Pfade relativ
/// zu ihrem Ordner.
pub(crate) struct Ordnerquelle<'a> {
    pub(crate) ordner: &'a str,
    pub(crate) texte: &'a BTreeMap<&'a DateiPfad, &'a str>,
}

impl Ordnerquelle<'_> {
    fn pfad(&self, relativ: &str) -> Option<DateiPfad> {
        DateiPfad::neu(&format!("{}{relativ}", self.ordner)).ok()
    }
}

/// Die Datei, die `gelesen` mit `nutze "<relativ>"` meint, als Pfad im Modellordner.
pub(crate) fn im_ordner_von(gelesen: &DateiPfad, relativ: &str) -> Option<DateiPfad> {
    DateiPfad::neu(&format!("{}{relativ}", gelesen.ordner())).ok()
}

impl wirknetz_kern::Quelle for Ordnerquelle<'_> {
    fn text(&self, pfad: &str) -> Option<String> {
        let pfad = self.pfad(pfad)?;
        self.texte.get(&pfad).map(|t| (*t).to_owned())
    }
}

/// Liest die Datei `pfad` mit dem Text `text`; `nutze` findet die anderen Dateien in
/// `texte` (der Text von `pfad` selbst darf dort fehlen oder veraltet sein).
pub(crate) fn lies(pfad: &DateiPfad, text: &str, texte: &BTreeMap<&DateiPfad, &str>) -> Lesung {
    let quelle = Ordnerquelle {
        ordner: pfad.ordner(),
        texte,
    };
    let gelesen = lies_modell_alles_mit(text, &quelle);
    let datei_von = |nummer: usize| -> DateiPfad {
        if nummer == wirknetz_kern::textstelle::Datei::HAUPT.nummer() {
            return pfad.clone();
        }
        gelesen
            .dateien
            .get(nummer)
            .and_then(|relativ| quelle.pfad(relativ))
            .unwrap_or_else(|| pfad.clone())
    };
    let meldungen: Vec<Meldung> = gelesen
        .fehler
        .iter()
        .map(|f| {
            let mut m = meldung(f, datei_von(f.stelle.datei.nummer()));
            if f.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
                && let Some(hinweis) = text
                    .lines()
                    .nth(f.stelle.zeile.saturating_sub(1))
                    .and_then(komma_hinweis)
                && !m.satz.contains("Dezimalpunkt")
            {
                m.satz.push_str(&hinweis);
            }
            m
        })
        .collect();
    let nutzt = gelesen
        .dateien
        .iter()
        .skip(1)
        .filter_map(|relativ| quelle.pfad(relativ))
        .collect();
    let erster = gelesen.fehler.first().map(lade_fehler);
    let modell = gelesen.modell.filter(|_| meldungen.is_empty());
    let mut meldungen = meldungen;
    meldungen.extend(gelesen.hinweise.iter().map(|h| Meldung {
        datei: datei_von(h.stelle.datei.nummer()),
        stelle: Textstelle {
            zeile: h.stelle.zeile,
            spalte: h.stelle.spalte,
            laenge: h.stelle.laenge,
        },
        art: Meldungsart::Hinweis,
        satz: h.ursache.to_string(),
        bau: bauhinweis(&h.ursache),
    }));
    Lesung {
        art: art(text),
        meldungen,
        erster,
        nutzt,
        modell,
    }
}

/// Steht in der Zeile eine Zahl mit Komma (`0,04`), ein Hinweis auf den Dezimalpunkt.
fn komma_hinweis(zeile: &str) -> Option<String> {
    let ohne_kommentar = zeile.split('#').next().unwrap_or_default();
    // Text in Anführungszeichen (Beschreibungen) zählt nicht.
    let mut in_text = false;
    let zeichen: Vec<char> = ohne_kommentar
        .chars()
        .map(|c| {
            if c == '"' {
                in_text = !in_text;
            }
            if in_text { ' ' } else { c }
        })
        .collect();
    let i = zeichen
        .windows(3)
        .position(|w| matches!(w, [a, ',', b] if a.is_ascii_digit() && b.is_ascii_digit()))?;
    // Die ganze Zahl um das Komma herum.
    let mut a = i;
    while a > 0 && zeichen.get(a - 1).is_some_and(char::is_ascii_digit) {
        a -= 1;
    }
    let mut e = i + 2;
    while zeichen.get(e + 1).is_some_and(char::is_ascii_digit) {
        e += 1;
    }
    let zahl: String = zeichen.get(a..=e)?.iter().collect();
    Some(format!(
        " Zahlen mit Dezimalpunkt schreiben: „{}“ statt „{zahl}“.",
        zahl.replace(',', ".")
    ))
}

/// Meldung eines Lesefehlers in der Datei `datei`.
fn meldung(f: &LeseFehler, datei: DateiPfad) -> Meldung {
    Meldung {
        datei,
        stelle: Textstelle {
            zeile: f.stelle.zeile,
            spalte: f.stelle.spalte,
            laenge: f.stelle.laenge,
        },
        art: match f.art {
            Fehlerart::Eigen => Meldungsart::Eigen,
            Fehlerart::Folge => Meldungsart::Folge,
        },
        satz: f.ursache.to_string(),
        bau: None,
    }
}

/// Ein Hinweis vom Bauen für die Oberfläche; `None` für andere Hinweise.
fn bauhinweis(u: &wirknetz_kern::bild::Hinweisursache) -> Option<protokoll::Bauhinweis> {
    use protokoll::{Bauhinweis, Bauhinweisart};
    use wirknetz_kern::bild::Hinweisursache as H;
    match u {
        H::GroesseOhneVerwendung { groesse, baustein } => Some(Bauhinweis {
            element: format!("groesse:{groesse}"),
            baustein: baustein.clone(),
            art: Bauhinweisart::GroesseOhneVerwendung,
        }),
        H::GroesseInEinemBlock {
            groesse,
            block,
            baustein,
        } => Some(Bauhinweis {
            element: format!("groesse:{groesse}"),
            baustein: baustein.clone(),
            art: Bauhinweisart::GroesseInEinemBlock {
                block: block.clone(),
            },
        }),
        H::BausteinOhneVerwendung { baustein } => Some(Bauhinweis {
            element: format!("baustein:{baustein}"),
            baustein: None,
            art: Bauhinweisart::BausteinOhneVerwendung,
        }),
        _ => None,
    }
}

/// Bibliothek, wenn der Text mindestens einen Baustein und außerhalb von Bausteinen nur
/// `nutze` hat; sonst Modell (auch leer).
fn art(text: &str) -> Dateiart {
    let quelltext = Quelltext::lies(text);
    let mut bausteine = false;
    for stueck in quelltext.stuecke() {
        let Stueckart::Element(s) = stueck.art() else {
            continue;
        };
        match s.art {
            Elementart::Baustein => bausteine = true,
            Elementart::Ende | Elementart::Nutze => {}
            Elementart::Groesse
            | Elementart::Auswahl
            | Elementart::Katalog
            | Elementart::Block
            | Elementart::Teil
            | Elementart::Punkt
            | Elementart::Daten
            | Elementart::Unschaerfe
            | Elementart::Messung
            | Elementart::Bild
            | Elementart::Symbol
            | Elementart::Frage
            | Elementart::Unbekannt => {
                if s.baustein.is_none() {
                    return Dateiart::Modell;
                }
            }
        }
    }
    if bausteine {
        Dateiart::Bibliothek
    } else {
        Dateiart::Modell
    }
}

#[cfg(test)]
mod komma_tests {
    use super::komma_hinweis;

    #[test]
    fn komma_in_zahl_aber_nicht_in_beschreibung() {
        assert_eq!(
            komma_hinweis("groesse b [m] waehlbar 0,04..0,2 \"Breite\"").as_deref(),
            Some(" Zahlen mit Dezimalpunkt schreiben: „0.04“ statt „0,04“.")
        );
        assert_eq!(komma_hinweis("groesse b [m] \"Maß 1,5 fach\""), None);
    }
}
