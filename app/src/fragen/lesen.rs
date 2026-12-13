//! Die Antwort in lesbare Zeilen fassen: reine Funktionen ohne Fenster, mit Tests. Die
//! Bauteile in `antwort.rs` zeichnen nur, was hier entschieden wird.

use protokoll::{
    Antwort, Bewertung, BlockName, Fruehergebnis, Grenzen, GroesseInfo, GroesseName, NachweisStand,
    Tendenz, Verzeichnis, Wertart, Widerspruchsstand, Zustand,
};

use crate::format;

/// Anteil der Bereichsbreite, unter dem ein Wert mit Vorzeichen als null gezeigt wird; der
/// Kern löst auf 1e-10 genau.
const NULL_IM_BEREICH: f64 = 1e-9;

/// Eine Abweichung unter 0,01 % kommt vom Runden der eingegebenen Zahl, nicht von einem
/// echten Widerspruch.
#[must_use]
pub fn nur_rundung(relativ: f64) -> bool {
    relativ.abs() < 1e-4
}

/// Der Wert, wie er gezeigt wird: Rauschen um null bei Größen mit Vorzeichen ist null.
#[must_use]
pub fn gezeigt(wert: f64, info: Option<&GroesseInfo>) -> f64 {
    match info {
        Some(GroesseInfo {
            wertart: Wertart::MitVorzeichen,
            bereich: Some(b),
            ..
        }) if wert.abs() < NULL_IM_BEREICH * b.massbreite() => 0.0,
        _ => wert,
    }
}

/// Wert mit Einheit der Größe, vier geltende Stellen, etwa `75,37 mm`.
#[must_use]
pub fn wert_text(wert: f64, info: Option<&GroesseInfo>) -> String {
    let einheit = info.map_or("", |i| i.einheit.as_str());
    format::mit_einheit(gezeigt(wert, info), einheit, 4)
}

/// Bereich einer Größe lesbar mit Einheit, etwa `200 … 215 GPa`, offen `≥ 0 m`; leer ohne.
#[must_use]
pub fn bereich_text(bereich: Option<Grenzen>, einheit: &str) -> String {
    let z = |x: f64| format::mit_einheit(x, einheit, 4);
    match bereich.map(|b| (b.unten, b.oben)) {
        Some((Some(u), Some(o))) => format!("{} … {}", z(u), z(o)),
        Some((Some(u), None)) => format!("≥ {}", z(u)),
        Some((None, Some(o))) => format!("≤ {}", z(o)),
        Some((None, None)) | None => String::new(),
    }
}

/// Beschreibung und Zeichen einer Größe: Beschreibung vor Formelzeichen. Ohne Beschreibung
/// steht das Zeichen allein (erster Teil leer).
#[must_use]
pub fn benannt(name: &GroesseName, info: Option<&GroesseInfo>) -> (String, String) {
    (
        info.map(|i| i.beschreibung.clone()).unwrap_or_default(),
        name.to_string(),
    )
}

/// Benannt in einem Satz: „Breite des Rückens (b)“, ohne Beschreibung nur „b“.
#[must_use]
pub fn im_satz(name: &GroesseName, v: &Verzeichnis) -> String {
    match v.groesse(name).map(|i| i.beschreibung.as_str()) {
        Some(b) if !b.is_empty() => format!("{b} ({name})"),
        Some(_) | None => name.to_string(),
    }
}

/// Eine gesuchte Größe in der Antwort.
#[derive(Debug, Clone, PartialEq)]
pub struct Ergebniszeile {
    /// Die Größe.
    pub name: GroesseName,
    /// Ihre Beschreibung, leer ohne.
    pub beschreibung: String,
    /// Wert mit Einheit, oder ein Satz, warum es keine Zahl gibt.
    pub wert: Ergebniswert,
}

/// Wert einer gesuchten Größe.
#[derive(Debug, Clone, PartialEq)]
pub enum Ergebniswert {
    /// Eine Zahl; `naeherung`, wenn sie nur um den Bezug gilt.
    Zahl {
        /// Mit Einheit.
        text: String,
        /// Näherung um den Bezugspunkt (Stärke im Weg).
        naeherung: bool,
    },
    /// Keine Zahl (frühe Auslegung): Tendenzen je bekannter Größe als Sätze.
    Tendenzen(Vec<String>),
}

/// Die gesuchten Größen der Antwort in der Reihenfolge der Frage.
#[must_use]
pub fn ergebnisse(a: &Antwort) -> Vec<Ergebniszeile> {
    let v = &a.verzeichnis;
    a.ergebnisse
        .iter()
        .map(|e| {
            let name = e.gesucht().clone();
            let info = v.groesse(&name);
            let wert = match e {
                Fruehergebnis::MitZahl(z) => Ergebniswert::Zahl {
                    text: wert_text(z.wert, info),
                    naeherung: z.kennzeichnung.ist_naeherung(),
                },
                Fruehergebnis::OhneZahl(o) => Ergebniswert::Tendenzen(
                    o.tendenzen
                        .eintraege()
                        .iter()
                        .filter_map(|t| tendenzsatz(&t.bekannt, &t.tendenz, v))
                        .collect(),
                ),
            };
            Ergebniszeile {
                beschreibung: info.map(|i| i.beschreibung.clone()).unwrap_or_default(),
                name,
                wert,
            }
        })
        .collect()
}

/// Tendenz als Satz; `None` ohne Einfluss.
fn tendenzsatz(bekannt: &GroesseName, t: &Tendenz, v: &Verzeichnis) -> Option<String> {
    let x = im_satz(bekannt, v);
    Some(match t {
        Tendenz::Steigt => t!(format!("steigt mit {x}"), format!("rises with {x}")),
        Tendenz::Faellt => t!(format!("fällt mit {x}"), format!("falls with {x}")),
        Tendenz::Gegenlaeufig { .. } => t!(
            format!("{x} wirkt in beide Richtungen"),
            format!("{x} acts both ways")
        ),
        Tendenz::Offen { .. } => t!(
            format!("Wirkung von {x} noch offen"),
            format!("effect of {x} still open")
        ),
        Tendenz::KeinEinfluss => return None,
    })
}

/// Wie ein Nachweis steht.
#[derive(Debug, Clone, PartialEq)]
pub enum Nachweisanzeige {
    /// Auslastung (1 = Grenze).
    Auslastung(f64),
    /// Abstand zur Grenze (bei Grenze null).
    Abstand(f64),
    /// Nicht bewertbar, mit Grund.
    Offen(String),
}

/// Ein Nachweis der Antwort.
#[derive(Debug, Clone, PartialEq)]
pub struct Nachweiszeile {
    /// Der Block.
    pub name: BlockName,
    /// Formel des Blocks, leer ohne.
    pub formel: String,
    /// Wie er steht.
    pub anzeige: Nachweisanzeige,
    /// Verletzt.
    pub verletzt: bool,
    /// Der maßgebende: höchste Auslastung (oder verletzt), bindet als Erster.
    pub massgebend: bool,
}

impl Nachweiszeile {
    /// Rang zum Ordnen: verletzt vor erfüllt, dann knapper vor weiter.
    fn rang(&self) -> (bool, f64) {
        let knapp = match self.anzeige {
            Nachweisanzeige::Auslastung(x) => x,
            Nachweisanzeige::Abstand(x) => 1.0 - x,
            Nachweisanzeige::Offen(_) => f64::NEG_INFINITY,
        };
        (self.verletzt, knapp)
    }

    /// Der Stand als kurzer Text, etwa `84 %` oder `Abstand 0,3`.
    #[must_use]
    pub fn text(&self) -> String {
        match &self.anzeige {
            Nachweisanzeige::Auslastung(x) => format::prozent(*x),
            Nachweisanzeige::Abstand(x) => {
                t!(
                    format!("Abstand {}", format::kurz(*x)),
                    format!("margin {}", format::kurz(*x))
                )
            }
            Nachweisanzeige::Offen(_) => t!("nicht bewertbar", "not assessable").to_owned(),
        }
    }
}

/// Die Nachweise der Antwort, der maßgebende zuerst, dann nach Knappheit.
#[must_use]
pub fn nachweise(a: &Antwort) -> Vec<Nachweiszeile> {
    let mut zeilen: Vec<Nachweiszeile> = a
        .nachweise
        .iter()
        .map(|n| {
            let (anzeige, verletzt) = match &n.stand {
                NachweisStand::Bewertet(Bewertung::Auslastung(r)) => (
                    Nachweisanzeige::Auslastung(r.auslastung),
                    r.zustand == Zustand::Verletzt,
                ),
                NachweisStand::Bewertet(Bewertung::Abstand(s)) => (
                    Nachweisanzeige::Abstand(s.abstand),
                    s.zustand == Zustand::Verletzt,
                ),
                NachweisStand::NichtBewertbar { text } => {
                    (Nachweisanzeige::Offen(text.clone()), false)
                }
            };
            let name = n.block.name().clone();
            Nachweiszeile {
                formel: a
                    .verzeichnis
                    .block(&name)
                    .map(|b| b.formel.clone())
                    .unwrap_or_default(),
                name,
                anzeige,
                verletzt,
                massgebend: false,
            }
        })
        .collect();
    zeilen.sort_by(|x, y| {
        y.rang()
            .partial_cmp(&x.rang())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some(erste) = zeilen
        .first_mut()
        .filter(|z| !matches!(z.anzeige, Nachweisanzeige::Offen(_)))
    {
        erste.massgebend = true;
    }
    zeilen
}

/// Ein Widerspruch an einer überbestimmten Stelle als Satz; `None`, wenn die Werte passen.
#[must_use]
pub fn widerspruch(stand: &Widerspruchsstand) -> Option<String> {
    match *stand {
        Widerspruchsstand::Widerspricht {
            links,
            rechts,
            relativ,
        } if !nur_rundung(relativ) => Some(t!(
            format!(
                "links {} gegen rechts {} ({} Abweichung)",
                format::kurz(links),
                format::kurz(rechts),
                format::prozent(relativ.abs())
            ),
            format!(
                "left {} against right {} ({} deviation)",
                format::kurz(links),
                format::kurz(rechts),
                format::prozent(relativ.abs())
            )
        )),
        Widerspruchsstand::Widerspricht { .. }
        | Widerspruchsstand::Stimmt
        | Widerspruchsstand::OhneZahl => None,
    }
}

/// Breite eines Auslastungsbalkens in Prozent der Bahn; die Bahn reicht bis 125 %, die
/// Grenze steht bei 80 % der Bahn.
#[must_use]
pub fn balkenbreite(auslastung: f64) -> f64 {
    if auslastung.is_finite() {
        (auslastung / 1.25 * 100.0).clamp(0.0, 100.0)
    } else {
        100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balken_bleibt_in_der_bahn() {
        assert!((balkenbreite(1.0) - 80.0).abs() < 1e-9);
        assert!((balkenbreite(3.0) - 100.0).abs() < 1e-9);
        assert!((balkenbreite(-1.0)).abs() < 1e-9);
        assert!((balkenbreite(f64::NAN) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn verletzt_ist_maßgebend_vor_hoher_auslastung() {
        let zeile = |n: &str, anzeige, verletzt| Nachweiszeile {
            name: BlockName::neu(n),
            formel: String::new(),
            anzeige,
            verletzt,
            massgebend: false,
        };
        let mut v = [
            zeile("a", Nachweisanzeige::Auslastung(0.9), false),
            zeile("b", Nachweisanzeige::Abstand(0.5), true),
            zeile("c", Nachweisanzeige::Offen(String::new()), false),
        ];
        v.sort_by(|x, y| {
            y.rang()
                .partial_cmp(&x.rang())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let namen: Vec<_> = v.iter().map(|z| z.name.to_string()).collect();
        assert_eq!(namen, ["b", "a", "c"]);
    }

    #[test]
    fn rundung_ist_kein_widerspruch() {
        assert!(
            widerspruch(&Widerspruchsstand::Widerspricht {
                links: 1.0,
                rechts: 1.00001,
                relativ: 1e-5
            })
            .is_none()
        );
        assert!(
            widerspruch(&Widerspruchsstand::Widerspricht {
                links: 1.0,
                rechts: 2.0,
                relativ: 0.5
            })
            .is_some()
        );
    }
}
