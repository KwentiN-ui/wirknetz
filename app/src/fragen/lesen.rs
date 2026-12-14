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

/// Ein eingegebener Wert, solange das Feld nicht bearbeitet wird, in handlicher Einheit:
/// `50000` in N wird `50 kN`, `210e9` in Pa `210 GPa`. `None`, wenn der Text keine reine
/// Zahl ist (dann bleibt er, wie getippt) oder die Größe keine Einheit hat.
#[must_use]
pub fn handlich(text: &str, einheit: &str) -> Option<String> {
    if einheit.is_empty() || einheit == "1" {
        return None;
    }
    let wert: f64 = text.trim().parse().ok()?;
    Some(format::mit_einheit(wert, einheit, 6))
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
    /// Bei einer Größe mit Wertemenge, die stetig gelöst ist: zwischen welchen erlaubten
    /// Werten sie liegt.
    pub nachbarn: Option<String>,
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
            let nachbarn = match e {
                Fruehergebnis::MitZahl(z) => z
                    .nachbarn
                    .as_ref()
                    .and_then(super::diskret::wahlbild::nachbarn_text),
                Fruehergebnis::OhneZahl(_) => None,
            };
            Ergebniszeile {
                beschreibung: info.map(|i| i.beschreibung.clone()).unwrap_or_default(),
                name,
                wert,
                nachbarn,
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

/// Die Matrix der Einflüsse: je bekannter Eingang (Zeile) und gesuchte Größe (Spalte), wie
/// stark sie reagiert. Die Zeilen sind nach dem stärksten Einfluss geordnet: Was oben steht,
/// treibt das Ergebnis.
#[derive(Debug, Clone, PartialEq)]
pub struct Einflussmatrix {
    /// Die gesuchten Größen mit Zahl.
    pub spalten: Vec<GroesseName>,
    /// Je Eingang die Einflüsse in der Reihenfolge der Spalten.
    pub zeilen: Vec<(GroesseName, Vec<Option<protokoll::Einfluss>>)>,
}

/// Stärke eines Einflusses zum Ordnen (der Betrag seines Werts, ohne Einfluss null).
fn staerke(e: &protokoll::Einfluss) -> f64 {
    match e.richtung {
        protokoll::Richtung::KeinEinfluss => 0.0,
        protokoll::Richtung::Steigt | protokoll::Richtung::Faellt => e.wert.abs(),
    }
}

/// Die Einflussmatrix einer Antwort.
#[must_use]
pub fn einflussmatrix(a: &Antwort) -> Einflussmatrix {
    let ergebnisse: Vec<&protokoll::Ergebnis> = a.mit_zahl().collect();
    let spalten: Vec<GroesseName> = ergebnisse.iter().map(|e| e.gesucht.clone()).collect();
    let mut eingaenge: Vec<GroesseName> = Vec::new();
    for e in &ergebnisse {
        for w in e.wirkungen.eintraege() {
            if !eingaenge.contains(&w.bekannt) {
                eingaenge.push(w.bekannt.clone());
            }
        }
    }
    let mut zeilen: Vec<(GroesseName, Vec<Option<protokoll::Einfluss>>)> = eingaenge
        .into_iter()
        .map(|x| {
            let zellen = ergebnisse
                .iter()
                .map(|e| {
                    e.wirkungen
                        .eintraege()
                        .iter()
                        .find(|w| w.bekannt == x)
                        .map(|w| w.einfluss)
                })
                .collect();
            (x, zellen)
        })
        .collect();
    let groesste =
        |z: &[Option<protokoll::Einfluss>]| z.iter().flatten().map(staerke).fold(0.0, f64::max);
    zeilen.sort_by(|a, b| groesste(&b.1).total_cmp(&groesste(&a.1)));
    Einflussmatrix { spalten, zeilen }
}

/// Breite des Balkens einer Zelle in Prozent: Betrag gegen den größten Betrag der Spalte.
#[must_use]
pub fn zellbreite(e: &protokoll::Einfluss, groesster: f64) -> f64 {
    if groesster > 0.0 {
        (staerke(e) / groesster * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// Der größte Betrag je Spalte der Matrix.
#[must_use]
pub fn spaltenmaxima(m: &Einflussmatrix) -> Vec<f64> {
    (0..m.spalten.len())
        .map(|i| {
            m.zeilen
                .iter()
                .filter_map(|(_, z)| z.get(i).copied().flatten())
                .map(|e| staerke(&e))
                .fold(0.0, f64::max)
        })
        .collect()
}

/// Eine Zeile von „Was fehlt für Zahlen“: Block, Form und Inhalt in seiner Wissensform.
#[derive(Debug, Clone, PartialEq)]
pub struct Hebezeile {
    /// Der Block.
    pub name: BlockName,
    /// Die Wissensform heute (Waage, Abhängigkeit …).
    pub form: &'static str,
    /// Der Inhalt, ohne Schlüsselwort.
    pub inhalt: String,
}

/// Die Blöcke unterhalb von Stärke, die eine Zahl verhindern (`Antwort::heben`), höchstens
/// `n`, und ihre Gesamtzahl.
#[must_use]
pub fn heben(a: &Antwort, n: usize) -> (Vec<Hebezeile>, usize) {
    use protokoll::{BlockForm, Wissensform};
    let zeilen = a
        .heben
        .iter()
        .take(n)
        .map(|b| {
            let info = a.verzeichnis.block(b.name());
            let form = info.map_or("", |i| match i.form.wissensform() {
                Wissensform::Abhaengigkeit => t!("Abhängigkeit", "dependency"),
                Wissensform::Richtung => t!("Waage", "balance"),
                Wissensform::Staerke => t!("Stärke", "scaling"),
                Wissensform::Verlauf => t!("Verlauf", "curve"),
            });
            let inhalt = info.map_or_else(String::new, |i| {
                let ohne = |wort: &str| {
                    i.formel
                        .strip_prefix(wort)
                        .unwrap_or(&i.formel)
                        .trim()
                        .to_owned()
                };
                match i.form {
                    BlockForm::Waage => ohne("balance"),
                    BlockForm::Staerke => ohne("scaling").replace(" * ", " · "),
                    BlockForm::Abhaengigkeit => ohne("depends"),
                    _ => i.formel.clone(),
                }
            });
            Hebezeile {
                name: b.name().clone(),
                form,
                inhalt,
            }
        })
        .collect();
    (zeilen, a.heben.len())
}

#[cfg(test)]
mod tests {
    #[test]
    fn handliche_einheit() {
        assert_eq!(super::handlich("50000", "N").as_deref(), Some("50 kN"));
        assert_eq!(super::handlich("210e9", "Pa").as_deref(), Some("210 GPa"));
        assert_eq!(super::handlich("12.5", "mm").as_deref(), Some("12,5 mm"));
        assert_eq!(super::handlich("2*a", "N"), None);
        assert_eq!(super::handlich("3", ""), None);
    }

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

    #[test]
    fn staerkster_eingang_oben() {
        use protokoll::{Einfluss, Richtung, Wirkform};
        let e = |wert: f64| Einfluss {
            form: Wirkform::Exponent,
            wert,
            richtung: if wert > 0.0 {
                Richtung::Steigt
            } else {
                Richtung::Faellt
            },
        };
        let mut m = Einflussmatrix {
            spalten: vec![GroesseName::neu("z")],
            zeilen: vec![
                (GroesseName::neu("a"), vec![Some(e(0.5))]),
                (GroesseName::neu("b"), vec![Some(e(-2.0))]),
            ],
        };
        let groesste = |z: &[Option<Einfluss>]| z.iter().flatten().map(staerke).fold(0.0, f64::max);
        m.zeilen
            .sort_by(|a, b| groesste(&b.1).total_cmp(&groesste(&a.1)));
        assert_eq!(m.zeilen[0].0, GroesseName::neu("b"));
        assert_eq!(spaltenmaxima(&m), vec![2.0]);
        assert!((zellbreite(&e(0.5), 2.0) - 25.0).abs() < 1e-9);
    }
}
