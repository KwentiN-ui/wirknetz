//! Korrekturen, die nur aus der Zeile des Fehlers folgen: fehlende Zeichen ergänzen,
//! Überzähliges entfernen, Schreibweisen umschreiben, Grenzen tauschen, `end` eines
//! Abschnitts ergänzen und alte deutsche Schlüsselwörter durch die englischen ersetzen.
//!
//! Jede Korrektur entscheidet nach der Art des Fehlers ([`LeseUrsache`]) und dem Text der
//! Zeile, nie nach dem Satz der Meldung.

use super::{Ersetzungsart, Korrektur};
use crate::lesen::{LeseUrsache, ohne_kommentar};
use crate::textstelle::{Datei, Stelle};
use crate::verzeichnis::Verzeichnis;

/// Anfang und Ende eines Glieds in einer Zeile (Zeichenpositionen).
type Spanne = (usize, usize);

/// Alte deutsche Schlüsselwörter am Anfang einer Zeile und ihr englisches Gegenstück
/// (wie `werkzeuge/auf_englisch.py`).
const ALTE_WOERTER: [(&str, &str); 38] = [
    ("groesse", "quantity"),
    ("größe", "quantity"),
    ("anschluss", "port"),
    ("katalog", "variants"),
    ("catalog", "variants"),
    ("faelle", "cases"),
    ("fälle", "cases"),
    ("stufen", "steps"),
    ("kennlinie", "curve"),
    ("teil", "part"),
    ("punkt", "point"),
    ("daten", "data"),
    ("unschaerfe", "uncertainty"),
    ("unschärfe", "uncertainty"),
    ("zeile", "row"),
    ("nutze", "import"),
    ("baustein", "component"),
    ("frage", "question"),
    ("ende", "end"),
    ("wenn", "if"),
    ("sonst", "else"),
    ("bis", "upto"),
    ("je", "per"),
    ("bekannt", "known"),
    ("gesucht", "find"),
    ("bereich", "range"),
    ("nachweise", "checks"),
    ("wahl", "known"),
    ("pick", "known"),
    ("ziel", "goal"),
    ("optimiere", "optimize"),
    ("auslegungsfall", "designcase"),
    ("rechteck", "rect"),
    ("linie", "line"),
    ("vieleck", "polygon"),
    ("laufgroesse", "domain"),
    ("laufgröße", "domain"),
    ("skizze", "sketch"),
];

/// Zeichen, die man aus Textverarbeitung und Formelsatz mitbringt, und ihre Schreibweise
/// in Formeln.
const SCHREIBWEISEN: [(char, &str); 15] = [
    ('×', "*"),
    ('·', "*"),
    ('⋅', "*"),
    ('∙', "*"),
    ('∗', "*"),
    ('÷', "/"),
    ('−', "-"),
    ('–', "-"),
    ('≤', "<="),
    ('≥', ">="),
    ('⩽', "<="),
    ('⩾', ">="),
    ('²', "^2"),
    ('³', "^3"),
    ('¹', "^1"),
];

/// Buchstabe, kombinierendes Zeichen und das fertige Zeichen.
const ZUSAMMENGESETZT: [(char, char, char); 76] = [
    ('a', '\u{0308}', 'ä'),
    ('e', '\u{0308}', 'ë'),
    ('i', '\u{0308}', 'ï'),
    ('o', '\u{0308}', 'ö'),
    ('u', '\u{0308}', 'ü'),
    ('y', '\u{0308}', 'ÿ'),
    ('A', '\u{0308}', 'Ä'),
    ('E', '\u{0308}', 'Ë'),
    ('I', '\u{0308}', 'Ï'),
    ('O', '\u{0308}', 'Ö'),
    ('U', '\u{0308}', 'Ü'),
    ('Y', '\u{0308}', 'Ÿ'),
    ('a', '\u{0301}', 'á'),
    ('e', '\u{0301}', 'é'),
    ('i', '\u{0301}', 'í'),
    ('o', '\u{0301}', 'ó'),
    ('u', '\u{0301}', 'ú'),
    ('y', '\u{0301}', 'ý'),
    ('A', '\u{0301}', 'Á'),
    ('E', '\u{0301}', 'É'),
    ('I', '\u{0301}', 'Í'),
    ('O', '\u{0301}', 'Ó'),
    ('U', '\u{0301}', 'Ú'),
    ('Y', '\u{0301}', 'Ý'),
    ('c', '\u{0301}', 'ć'),
    ('n', '\u{0301}', 'ń'),
    ('s', '\u{0301}', 'ś'),
    ('z', '\u{0301}', 'ź'),
    ('C', '\u{0301}', 'Ć'),
    ('N', '\u{0301}', 'Ń'),
    ('S', '\u{0301}', 'Ś'),
    ('Z', '\u{0301}', 'Ź'),
    ('a', '\u{0300}', 'à'),
    ('e', '\u{0300}', 'è'),
    ('i', '\u{0300}', 'ì'),
    ('o', '\u{0300}', 'ò'),
    ('u', '\u{0300}', 'ù'),
    ('A', '\u{0300}', 'À'),
    ('E', '\u{0300}', 'È'),
    ('I', '\u{0300}', 'Ì'),
    ('O', '\u{0300}', 'Ò'),
    ('U', '\u{0300}', 'Ù'),
    ('a', '\u{0302}', 'â'),
    ('e', '\u{0302}', 'ê'),
    ('i', '\u{0302}', 'î'),
    ('o', '\u{0302}', 'ô'),
    ('u', '\u{0302}', 'û'),
    ('A', '\u{0302}', 'Â'),
    ('E', '\u{0302}', 'Ê'),
    ('I', '\u{0302}', 'Î'),
    ('O', '\u{0302}', 'Ô'),
    ('U', '\u{0302}', 'Û'),
    ('a', '\u{0303}', 'ã'),
    ('n', '\u{0303}', 'ñ'),
    ('o', '\u{0303}', 'õ'),
    ('A', '\u{0303}', 'Ã'),
    ('N', '\u{0303}', 'Ñ'),
    ('O', '\u{0303}', 'Õ'),
    ('c', '\u{0327}', 'ç'),
    ('C', '\u{0327}', 'Ç'),
    ('s', '\u{0327}', 'ş'),
    ('S', '\u{0327}', 'Ş'),
    ('a', '\u{030a}', 'å'),
    ('u', '\u{030a}', 'ů'),
    ('A', '\u{030a}', 'Å'),
    ('U', '\u{030a}', 'Ů'),
    ('c', '\u{030c}', 'č'),
    ('s', '\u{030c}', 'š'),
    ('z', '\u{030c}', 'ž'),
    ('C', '\u{030c}', 'Č'),
    ('S', '\u{030c}', 'Š'),
    ('Z', '\u{030c}', 'Ž'),
    ('e', '\u{030c}', 'ě'),
    ('r', '\u{030c}', 'ř'),
    ('E', '\u{030c}', 'Ě'),
    ('R', '\u{030c}', 'Ř'),
];

/// Das englische Schlüsselwort zu einem alten deutschen, Groß- und Kleinschreibung egal.
pub(super) fn englisches_wort(wort: &str) -> Option<&'static str> {
    let klein = wort.to_lowercase();
    ALTE_WOERTER
        .iter()
        .find(|(alt, _)| *alt == klein)
        .map(|(_, neu)| *neu)
}

/// Die Stelle in Zeile `zeile` von Zeichen `von` (ab 0) mit `laenge` Zeichen.
fn stelle(zeile: usize, von: usize, laenge: usize) -> Stelle {
    Stelle {
        datei: Datei::HAUPT,
        zeile,
        spalte: von + 1,
        laenge,
    }
}

/// Bereich `[von, bis)` (Zeichen ab 0) des Codes einer Zeile, der weder in Anführungszeichen
/// noch in eckigen Klammern (Einheit) noch im Kommentar steht, als Merkmal je Zeichen.
fn ist_code(zeichen: &[char]) -> Vec<bool> {
    let mut code = Vec::with_capacity(zeichen.len());
    let mut in_text = false;
    let mut in_einheit = false;
    let mut kommentar = false;
    for z in zeichen {
        match z {
            '"' if !kommentar => {
                in_text = !in_text;
                code.push(false);
                continue;
            }
            '#' if !in_text => kommentar = true,
            '[' if !in_text && !kommentar => in_einheit = true,
            ']' if !in_text && !kommentar => {
                in_einheit = false;
                code.push(false);
                continue;
            }
            _ => {}
        }
        code.push(!in_text && !in_einheit && !kommentar);
    }
    code
}

/// Ob Zeichen `i` außerhalb von Anführungszeichen und vor einem Kommentar steht.
fn ausserhalb_text(zeichen: &[char], i: usize) -> bool {
    let mut in_text = false;
    for z in zeichen.iter().take(i) {
        match z {
            '"' => in_text = !in_text,
            '#' if !in_text => return false,
            _ => {}
        }
    }
    !in_text
}

impl Verzeichnis {
    /// Die Zeichen von Zeile `nummer`.
    fn zeichen(&self, nummer: usize) -> Option<Vec<char>> {
        Some(self.zeile(nummer)?.chars().collect())
    }

    /// Formelzeichen aus dem Formelsatz (×, ·, −, ≤, ², …) in der Zeile: alle auf einmal,
    /// als eine Ersetzung vom ersten bis zum letzten.
    pub(super) fn schreibweise(&self, nummer: usize) -> Option<Korrektur> {
        let zeichen = self.zeichen(nummer)?;
        let code = ist_code(&zeichen);
        let ersatz = |i: usize| {
            let z = zeichen.get(i)?;
            if !code.get(i).copied().unwrap_or(false) {
                return None;
            }
            SCHREIBWEISEN
                .iter()
                .find(|(alt, _)| alt == z)
                .map(|(_, neu)| *neu)
        };
        let von = (0..zeichen.len()).find(|i| ersatz(*i).is_some())?;
        let bis = (0..zeichen.len()).rev().find(|i| ersatz(*i).is_some())? + 1;
        let text: String = (von..bis)
            .map(|i| match ersatz(i) {
                Some(neu) => neu.to_owned(),
                None => zeichen.get(i).map(char::to_string).unwrap_or_default(),
            })
            .collect();
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Schreibweise,
            stelle: stelle(nummer, von, bis - von),
            text,
        })
    }

    /// Buchstabe und kombinierendes Zeichen in der Zeile als ein fertiges Zeichen, alle
    /// auf einmal.
    pub(super) fn zusammensetzen(&self, nummer: usize) -> Option<Korrektur> {
        let zeichen = self.zeichen(nummer)?;
        let fertig = |i: usize| {
            let a = zeichen.get(i)?;
            let b = zeichen.get(i + 1)?;
            ZUSAMMENGESETZT
                .iter()
                .find(|(x, y, _)| x == a && y == b)
                .map(|(_, _, z)| *z)
        };
        let von = (0..zeichen.len()).find(|i| fertig(*i).is_some())?;
        let bis = (0..zeichen.len()).rev().find(|i| fertig(*i).is_some())? + 2;
        let mut text = String::new();
        let mut i = von;
        while i < bis {
            if let Some(z) = fertig(i) {
                text.push(z);
                i += 2;
            } else {
                text.extend(zeichen.get(i));
                i += 1;
            }
        }
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Zusammensetzen,
            stelle: stelle(nummer, von, bis - von),
            text,
        })
    }

    /// Die Glieder einer Zeile wie `known F = 1, E = 2[GPa]` oder `point P: a = 1, b = 2`:
    /// je Glied Anfang und Ende (Zeichen, ohne Leerraum am Rand), getrennt an Kommas
    /// außerhalb von Klammern und Anführungszeichen, hinter dem ersten Wort (hinter dem
    /// Doppelpunkt bei `point`, `symbol` und ähnlichen Zeilen mit Namen).
    fn zeilenglieder(&self, nummer: usize) -> Option<Vec<(usize, usize)>> {
        let zeile = self.zeile(nummer)?;
        let inhalt: Vec<char> = ohne_kommentar(zeile).trim_end().chars().collect();
        let erstes = inhalt.iter().position(|c| !c.is_whitespace())?;
        let wort_ende = inhalt
            .iter()
            .skip(erstes)
            .position(|c| c.is_whitespace())
            .map_or(inhalt.len(), |i| i + erstes);
        let wort: String = inhalt.get(erstes..wort_ende)?.iter().collect();
        let mut anfang = if wort == "point" {
            inhalt.iter().position(|c| *c == ':')? + 1
        } else {
            wort_ende
        };
        while inhalt.get(anfang).is_some_and(|c| c.is_whitespace()) {
            anfang += 1;
        }
        let mut aus = Vec::new();
        let (mut tiefe, mut in_text, mut von) = (0_usize, false, anfang);
        for i in anfang..=inhalt.len() {
            let z = inhalt.get(i).copied();
            match z {
                Some('"') => in_text = !in_text,
                Some('(' | '[') if !in_text => tiefe += 1,
                Some(')' | ']') if !in_text => tiefe = tiefe.saturating_sub(1),
                Some(',') if !in_text && tiefe == 0 => {}
                Some(_) => continue,
                None => {}
            }
            if z.is_none() || (z == Some(',') && !in_text && tiefe == 0) {
                let mut bis = i;
                while bis > von && inhalt.get(bis - 1).is_some_and(|c| c.is_whitespace()) {
                    bis -= 1;
                }
                if bis > von {
                    aus.push((von, bis));
                }
                von = i + 1;
                while inhalt.get(von).is_some_and(|c| c.is_whitespace()) {
                    von += 1;
                }
            }
        }
        Some(aus)
    }

    /// Das Glied der Zeile, in dem die Stelle liegt: sein Anfang und Ende und alle Glieder.
    fn glied_an(&self, s: Stelle) -> Option<(Spanne, Vec<Spanne>)> {
        let glieder = self.zeilenglieder(s.zeile)?;
        let pos = s.spalte.checked_sub(1)?;
        let glied = *glieder
            .iter()
            .find(|(von, bis)| (*von..*bis).contains(&pos))?;
        Some((glied, glieder))
    }

    /// Das Glied an der Stelle samt seinem Komma entfernen: Steht es allein in einer Zeile
    /// einer Frage, die ganze Zeile (`ganze_zeile`).
    pub(super) fn glied_entfernen(&self, s: Stelle, ganze_zeile: bool) -> Option<Korrektur> {
        let ((von, bis), glieder) = self.glied_an(s)?;
        if glieder.len() == 1 && ganze_zeile {
            return Some(Korrektur::ZeileEntfernen { zeile: s.zeile });
        }
        let nummer = glieder.iter().position(|g| *g == (von, bis))?;
        let (anfang, ende) = match (nummer.checked_sub(1), glieder.get(nummer + 1)) {
            // Das erste von mehreren: bis zum Anfang des nächsten.
            (None, Some(&(naechste, _))) => (von, naechste),
            // Sonst vom Ende des Glieds davor (mit dem Komma).
            (Some(davor), _) => (glieder.get(davor)?.1, bis),
            // Das einzige (Punkt): nur das Glied.
            (None, None) => (von, bis),
        };
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::GliedEntfernen,
            stelle: stelle(s.zeile, anfang, ende - anfang),
            text: String::new(),
        })
    }

    /// Das Paar an der Stelle (`E = aussen`) durch die Bindung der Tabelle `tabelle` des
    /// Bausteins an eine gleichnamige Tabelle außen ersetzen; `None`, wenn es außen keine
    /// gibt.
    pub(super) fn tabelle_binden(&self, s: Stelle, tabelle: &str) -> Option<Korrektur> {
        let gefaltet_name = crate::gefaltet(tabelle);
        let gibt_es = self.eintraege.iter().any(|e| {
            matches!(e.info, crate::verzeichnis::Info::Auswahl { .. })
                && crate::gefaltet(&e.name) == gefaltet_name
                && self
                    .bereiche
                    .get(e.bereich)
                    .is_some_and(|b| b.sicht.baustein.is_none())
        });
        gibt_es.then(|| Korrektur::Ersetze {
            art: Ersetzungsart::TabelleBinden,
            stelle: s,
            text: format!("{tabelle} = {tabelle}"),
        })
    }

    /// Je Skizze der Datei eine Ersetzung des Stücks an der Stelle durch ihren Namen.
    pub(super) fn skizze_waehlen(&self, s: Stelle) -> Vec<Korrektur> {
        self.eintraege
            .iter()
            .filter(|e| {
                matches!(
                    e.info,
                    crate::verzeichnis::Info::Werkzeug(crate::werkzeug::Werkzeugart::Skizze)
                )
            })
            .map(|e| Korrektur::Ersetze {
                art: Ersetzungsart::SkizzeWaehlen,
                stelle: s,
                text: e.name.clone(),
            })
            .collect()
    }

    /// Die Zelle an der Stelle ohne ihre Streuung: nur der Teil vor `±` oder `+-`.
    pub(super) fn streuung_weglassen(&self, s: Stelle) -> Option<Korrektur> {
        let (stueck, _) = self.stueck(s)?;
        let (vor, _) = stueck.split_once('±').or_else(|| stueck.split_once("+-"))?;
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::StreuungWeglassen,
            stelle: s,
            text: vor.trim().to_owned(),
        })
    }

    /// Die Zelle an der Stelle mit einer Abweichung ohne Vorzeichen.
    pub(super) fn streuung_ohne_vorzeichen(&self, s: Stelle) -> Option<Korrektur> {
        let (stueck, _) = self.stueck(s)?;
        let (links, ab) = stueck.split_once('±').or_else(|| stueck.split_once("+-"))?;
        let positiv = ab.trim().trim_start_matches('-').trim();
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::StreuungOhneVorzeichen,
            stelle: s,
            text: format!("{}±{positiv}", links.trim()),
        })
    }

    /// Das Glied an der Stelle durch `neu` ersetzen.
    pub(super) fn glied_ersetzen(&self, s: Stelle, neu: String) -> Option<Korrektur> {
        let ((von, bis), _) = self.glied_an(s)?;
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::ZeileWaehlen,
            stelle: stelle(s.zeile, von, bis - von),
            text: neu,
        })
    }

    /// Das Stück an der Stelle mit den Leerzeichen davor entfernen.
    pub(super) fn entfernen(&self, s: Stelle) -> Option<Korrektur> {
        if s.laenge == 0 {
            return None;
        }
        let zeichen = self.zeichen(s.zeile)?;
        let von = s.spalte.checked_sub(1)?;
        let mut anfang = von;
        while anfang > 0 && zeichen.get(anfang - 1).is_some_and(|z| z.is_whitespace()) {
            anfang -= 1;
        }
        // Am Anfang der Zeile bleibt der Einzug.
        if anfang == 0 {
            anfang = von;
        }
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Entfernen,
            stelle: stelle(s.zeile, anfang, von + s.laenge - anfang),
            text: String::new(),
        })
    }

    /// Text am Ende einer `quantity`-, `port`- oder `domain`-Zeile ohne Anführungszeichen:
    /// als Beschreibung in Anführungszeichen.
    pub(super) fn als_beschreibung(&self, s: Stelle) -> Option<Korrektur> {
        let zeile = self.zeile(s.zeile)?;
        let erstes = zeile.split_whitespace().next()?;
        if !matches!(erstes, "quantity" | "port" | "domain") {
            return None;
        }
        let (stueck, _) = self.stueck(s)?;
        if stueck.contains('"') || stueck.trim().is_empty() {
            return None;
        }
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Anfuehrungszeichen,
            stelle: s,
            text: format!("\"{}\"", stueck.trim()),
        })
    }

    /// Das schließende Zeichen hinter der Stelle einfügen.
    /// Korrekturen einer Sprachkennung ([`crate::mehrsprachig::Beschreibungsfehler`]):
    /// eine unbekannte oder doppelte durch eine andere bekannte ersetzen; bei einem Text
    /// ohne Kennung neben Texten mit Kennung vor ihm eine einfügen.
    pub(super) fn sprachkennungen(
        &self,
        s: Stelle,
        fehler: &crate::mehrsprachig::Beschreibungsfehler,
    ) -> Vec<Korrektur> {
        use crate::mehrsprachig::{Beschreibungsfehler, Sprache};
        let Some(zeichen) = self.zeichen(s.zeile) else {
            return Vec::new();
        };
        let stueck: String = zeichen
            .iter()
            .skip(s.spalte.saturating_sub(1))
            .take(s.laenge)
            .collect();
        // Die Kennungen, die in der Zeile schon vor einem Text stehen.
        let zeile: String = zeichen.iter().collect();
        let schon: Vec<&str> = Sprache::ALLE
            .iter()
            .map(|sp| sp.kuerzel())
            .filter(|k| zeile.contains(&format!("{k} \"")))
            .collect();
        let frei = Sprache::ALLE
            .iter()
            .map(|sp| sp.kuerzel())
            .filter(|k| !schon.contains(k));
        let korrektur = |stelle: Stelle, text: String| Korrektur::Ersetze {
            art: Ersetzungsart::Sprachkennung,
            stelle,
            text,
        };
        match fehler {
            Beschreibungsfehler::UnbekannteSprache { .. }
            | Beschreibungsfehler::DoppelteSprache { .. } => {
                frei.map(|k| korrektur(s, k.to_owned())).collect()
            }
            Beschreibungsfehler::Gemischt => {
                // Vor dem Text ohne Kennung: das Stück selbst oder, steht der Fehler an
                // einer Kennung, der Text davor.
                let spalte = if stueck.starts_with('"') {
                    s.spalte
                } else {
                    let vorher: Vec<usize> = zeichen
                        .iter()
                        .take(s.spalte.saturating_sub(1))
                        .enumerate()
                        .filter(|(_, z)| **z == '"')
                        .map(|(i, _)| i)
                        .collect();
                    match vorher.len().checked_sub(2).and_then(|i| vorher.get(i)) {
                        Some(i) => i + 1,
                        None => return Vec::new(),
                    }
                };
                let stelle = Stelle {
                    spalte,
                    laenge: 0,
                    ..s
                };
                frei.map(|k| korrektur(stelle, format!("{k} "))).collect()
            }
            Beschreibungsfehler::Offen => Vec::new(),
        }
    }

    pub(super) fn schliessen(s: Stelle, zeichen: &str) -> Korrektur {
        Korrektur::Ersetze {
            art: Ersetzungsart::Schliessen,
            stelle: Stelle {
                spalte: s.spalte + s.laenge,
                laenge: 0,
                ..s
            },
            text: zeichen.to_owned(),
        }
    }

    /// `[]` in der Zeile: `[1]`.
    pub(super) fn einheit_eins(&self, nummer: usize) -> Option<Korrektur> {
        let zeichen = self.zeichen(nummer)?;
        let i = (0..zeichen.len()).find(|i| {
            zeichen.get(*i) == Some(&'[')
                && zeichen
                    .iter()
                    .skip(i + 1)
                    .find(|z| !z.is_whitespace())
                    .is_some_and(|z| *z == ']')
                && ausserhalb_text(&zeichen, *i)
        })?;
        let laenge = zeichen.iter().skip(i).position(|z| *z == ']')? + 1;
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Einheit,
            stelle: stelle(nummer, i, laenge),
            text: "[1]".to_owned(),
        })
    }

    /// Den Doppelpunkt nach dem Namen einfügen. Beginnt die Stelle mit dem Namen (Block,
    /// Punkt), kommt er hinter ihr erstes Wort; sonst (die Stelle ist das, was dem Namen
    /// folgt) vor sie.
    pub(super) fn doppelpunkt(&self, s: Stelle) -> Option<Korrektur> {
        let zeichen = self.zeichen(s.zeile)?;
        let von = s.spalte.checked_sub(1)?;
        let bis = (von + s.laenge).min(zeichen.len());
        let stueck = zeichen.get(von..bis)?;
        let beginnt_mit_name = stueck
            .first()
            .is_some_and(|z| z.is_alphabetic() || *z == '_');
        let ort = if beginnt_mit_name {
            let wort = stueck.iter().position(|z| z.is_whitespace())?;
            // Hinter dem Wort steht noch etwas: sonst fehlt mehr als der Doppelpunkt.
            stueck.get(wort..)?.iter().find(|z| !z.is_whitespace())?;
            von + wort
        } else {
            let mut ort = von;
            while ort > 0 && zeichen.get(ort - 1).is_some_and(|z| z.is_whitespace()) {
                ort -= 1;
            }
            if ort == 0 {
                return None;
            }
            ort
        };
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Doppelpunkt,
            stelle: stelle(s.zeile, ort, 0),
            text: ":".to_owned(),
        })
    }

    /// `von..bis` an der Stelle mit getauschten Grenzen.
    pub(super) fn grenzen_tauschen(&self, s: Stelle) -> Option<Korrektur> {
        let (stueck, _) = self.stueck(s)?;
        let (unten, oben) = stueck.split_once("..")?;
        if unten.trim().is_empty()
            || oben.trim().is_empty()
            || oben.contains("..")
            || unten.trim() == oben.trim()
        {
            return None;
        }
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::GrenzenTauschen,
            stelle: s,
            text: format!("{}..{}", oben.trim(), unten.trim()),
        })
    }

    /// `\` im Pfad an der Stelle durch `/`, wenn der Pfad sonst gültig ist.
    pub(super) fn schraegstriche(&self, s: Stelle) -> Option<Korrektur> {
        let (stueck, _) = self.stueck(s)?;
        let neu = stueck.trim_matches('"').replace('\\', "/");
        let gueltig =
            stueck.contains('\\') && !neu.is_empty() && !neu.starts_with('/') && !neu.contains(':');
        if !gueltig {
            return None;
        }
        let neu = if stueck.starts_with('"') {
            format!("\"{neu}\"")
        } else {
            neu
        };
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Schreibweise,
            stelle: s,
            text: neu,
        })
    }

    /// Hinter dem Pfad einer `import`-Zeile ohne Namen: `: *` und je Baustein der Datei
    /// (höchstens drei) `: Name`.
    pub(super) fn importnamen(&self, s: Stelle) -> Vec<Korrektur> {
        let Some((stueck, davor)) = self.stueck(s) else {
            return Vec::new();
        };
        let Some(zeile) = self.zeile(s.zeile) else {
            return Vec::new();
        };
        let nach = zeile
            .get(davor.len() + stueck.len()..)
            .map(|r| ohne_kommentar(r).trim_end());
        if !davor.ends_with('"') || nach != Some("\"") {
            return Vec::new();
        }
        let stelle = Stelle {
            spalte: s.spalte + s.laenge + 1,
            laenge: 0,
            ..s
        };
        let eigene = self.dateien().first().cloned().unwrap_or_default();
        let namen = crate::bibliothek::loese_auf(&crate::bibliothek::ordner_von(&eigene), stueck)
            .ok()
            .and_then(|ziel| self.dateien().iter().skip(1).position(|d| *d == ziel))
            .and_then(|i| self.texte.get(i + 1))
            .map(|text| crate::bibliothek::bausteine_in(text))
            .unwrap_or_default();
        std::iter::once("*".to_owned())
            .chain(namen.into_iter().take(3))
            .map(|n| Korrektur::Ersetze {
                art: Ersetzungsart::Importnamen,
                stelle,
                text: format!(": {n}"),
            })
            .collect()
    }

    /// Das englische Schlüsselwort für ein altes deutsches an der Stelle, wenn es unter
    /// `erlaubt` ist (was an der Stelle eine Zeile beginnen darf).
    /// Eine alte Auswahl `choice Name: a, b` (auch `auswahl`) als Variantentabelle ohne
    /// Spalten: `variants Name` und darunter je Zeile ihr Name, eingerückt. Ersetzt wird die
    /// Zeile ab dem Wort bis vor einen Kommentar.
    pub(super) fn alte_auswahl(&self, s: Stelle, wort: &str) -> Option<Korrektur> {
        if !matches!(wort.to_lowercase().as_str(), "choice" | "auswahl") {
            return None;
        }
        let (stueck, davor) = self.stueck(s)?;
        if stueck != wort {
            return None;
        }
        let zeile = self.zeile(s.zeile)?;
        let code = ohne_kommentar(zeile).trim_end();
        let rest = code.get(davor.len() + wort.len()..)?;
        let (name, zeilen) = rest.split_once(':')?;
        let einzug: String = davor.chars().take_while(|z| z.is_whitespace()).collect();
        let mut text = format!("{} {}", crate::lesen::VARIANTEN, name.trim());
        for eintrag in crate::zeilenname::teile(zeilen, ',') {
            let eintrag = eintrag.trim();
            if !eintrag.is_empty() {
                text.push('\n');
                text.push_str(&einzug);
                text.push_str(crate::formatieren::EINRUECKUNG);
                text.push_str(eintrag);
            }
        }
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::Zeilenanfang,
            stelle: Stelle {
                laenge: code.get(davor.len()..)?.chars().count(),
                ..s
            },
            text,
        })
    }

    pub(super) fn englisch(&self, s: Stelle, wort: &str, erlaubt: &[&str]) -> Option<Korrektur> {
        let neu = englisches_wort(wort).filter(|neu| erlaubt.contains(neu))?;
        let (stueck, _) = self.stueck(s)?;
        (stueck == wort).then(|| Korrektur::Ersetze {
            art: Ersetzungsart::Zeilenanfang,
            stelle: s,
            text: neu.to_owned(),
        })
    }

    /// Die Zeile `end` für einen Abschnitt (`symbol`, `question`, Werkzeug),
    /// dessen Kopf in Zeile `kopf` steht: hinter die letzte eingerückte Zeile nach dem
    /// Kopf; sind die Zeilen nicht eingerückt, vor die nächste Zeile mit `component` oder
    /// `question` oder ans Ende der Datei. Eingerückt wie der Kopf.
    pub(super) fn abschnittsende(&self, kopf: usize) -> Option<Korrektur> {
        let kopfzeile = self.zeile(kopf)?;
        let einzug: String = kopfzeile
            .chars()
            .take_while(|z| z.is_whitespace())
            .collect();
        let tiefe = einzug.chars().count();
        let einrueckung = |z: &str| z.chars().take_while(|c| c.is_whitespace()).count();
        let inhalt = |nummer: usize| {
            self.zeile(nummer)
                .map(ohne_kommentar)
                .filter(|z| !z.trim().is_empty())
        };
        let erste = (kopf + 1..=self.anzahl_zeilen()).find_map(inhalt);
        let eingerueckt = erste.is_some_and(|z| einrueckung(z) > tiefe);
        let mut letzte = kopf;
        for nummer in kopf + 1..=self.anzahl_zeilen() {
            let Some(zeile) = inhalt(nummer) else {
                continue;
            };
            let draussen = if eingerueckt {
                einrueckung(zeile) <= tiefe
            } else {
                matches!(
                    zeile.split_whitespace().next(),
                    Some("component" | "question")
                )
            };
            if draussen {
                break;
            }
            letzte = nummer;
        }
        let (stelle, text) = if letzte < self.anzahl_zeilen() {
            (stelle(letzte + 1, 0, 0), format!("{einzug}end\n"))
        } else {
            let zeichen = self.zeile(letzte)?.chars().count();
            (stelle(letzte, zeichen, 0), format!("\n{einzug}end"))
        };
        Some(Korrektur::Ersetze {
            art: Ersetzungsart::EndeErgaenzen,
            stelle,
            text,
        })
    }
}

/// Ob die Ursache in einer Formel oder einer Zeile steht, in der Formelzeichen aus dem
/// Formelsatz stören können.
pub(super) fn formelartig(ursache: &LeseUrsache) -> bool {
    matches!(
        ursache,
        LeseUrsache::Formel { .. }
            | LeseUrsache::UnbekannterInhalt { .. }
            | LeseUrsache::BedingungUnlesbar { .. }
            | LeseUrsache::FallOhneGleichung { .. }
            | LeseUrsache::StaerkeUnlesbar { .. }
            | LeseUrsache::WaageOhneTrenner
            | LeseUrsache::UnbekannteGroesse { .. }
            | LeseUrsache::PunktwertUnlesbar { .. }
    )
}
