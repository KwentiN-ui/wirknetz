//! Reine Teile der diskreten Wahlen: Rasten auf eine Wertemenge, Sätze zu Nachbarn und das
//! Bild des Verlaufs über eine Auswahl (eine Säule je Zeile, ein Streifen je gesuchter
//! Größe). Ohne Dioxus, mit Tests.

use protokoll::{Nachbarn, Nachweiswert, Verzeichnis, WahlverlaufAntwort, Wertemenge};

use crate::diagramm::achsen;
use crate::format::{anzahl_f64, knapp, zahl};
use crate::sprache::dezimal;

/// Ein Wert auf die Wertemenge gerastet: ganze Zahl oder nächster Wert der Liste.
#[must_use]
pub fn gerastet(menge: &Wertemenge, x: f64) -> f64 {
    match menge {
        Wertemenge::Stetig => x,
        Wertemenge::Ganz => x.round(),
        Wertemenge::Liste(werte) => werte
            .iter()
            .copied()
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
            .unwrap_or(x),
    }
}

/// „zwischen 2 und 3“, am Rand nur ein Nachbar; `None`, wenn der Wert erlaubt ist.
#[must_use]
pub fn nachbarn_text(n: &Nachbarn) -> Option<String> {
    let k = |x: f64| dezimal(&knapp(x));
    match (n.darunter, n.darueber) {
        (Some(a), Some(b)) if a.total_cmp(&b).is_eq() => None,
        (Some(a), Some(b)) => Some(t!(
            format!("zwischen den erlaubten Werten {} und {}", k(a), k(b)),
            format!("between the allowed values {} and {}", k(a), k(b))
        )),
        (Some(a), None) => Some(t!(
            format!("über dem größten erlaubten Wert {}", k(a)),
            format!("above the largest allowed value {}", k(a))
        )),
        (None, Some(b)) => Some(t!(
            format!("unter dem kleinsten erlaubten Wert {}", k(b)),
            format!("below the smallest allowed value {}", k(b))
        )),
        (None, None) => None,
    }
}

/// Änderung gegenüber dem Wert am Ort: in Prozent, bei einer Größe mit Vorzeichen oder vom
/// Wert null aus als Differenz.
#[must_use]
pub fn aenderung(alt: f64, neu: f64, mit_vorzeichen: bool) -> String {
    if mit_vorzeichen || alt == 0.0 {
        let d = neu - alt;
        format!("{}{}", if d >= 0.0 { "+" } else { "" }, dezimal(&zahl(d)))
    } else {
        let p = (neu / alt - 1.0) * 100.0;
        dezimal(&format!("{}{p:.1} %", if p >= 0.0 { "+" } else { "" }))
    }
}

/// Stand eines Nachweises als kurzer Text und ob er verletzt ist.
#[must_use]
pub fn nachweis_text(n: Nachweiswert) -> (String, bool) {
    match n {
        Nachweiswert::Auslastung(x) => (dezimal(&format!("{} %", knapp(x * 100.0))), x > 1.0),
        Nachweiswert::Abstand(x) => (
            t!(
                format!("Abstand {}", dezimal(&knapp(x))),
                format!("margin {}", knapp(x))
            ),
            x < 0.0,
        ),
        Nachweiswert::NichtBewertbar => (t!("nicht bewertbar", "not assessable").to_owned(), false),
    }
}

/// Rand links (Titel und Skala).
pub const LINKS: f64 = 170.0;
/// Rand rechts.
pub const RECHTS: f64 = 16.0;
/// Höhe eines Streifens.
pub const STREIFEN: f64 = 80.0;
/// Abstand zwischen zwei Streifen.
pub const LUECKE: f64 = 12.0;
/// Platz unter den Streifen für die Zeilennamen.
pub const FUSS: f64 = 34.0;
/// Höchstens so viele Streifen (gesuchte Größen).
pub const STREIFEN_HOECHSTENS: usize = 6;

/// Eine Säule: eine Zeile in einem Streifen.
#[derive(Debug, Clone, PartialEq)]
pub struct Saeule {
    /// Links, oben, Breite, Höhe.
    pub rechteck: (f64, f64, f64, f64),
    /// Ohne Lösung: nur ein Strich am Fuß.
    pub ohne: bool,
}

/// Ein Streifen: eine gesuchte Größe über allen Zeilen.
#[derive(Debug, Clone, PartialEq)]
pub struct Saeulenstreifen {
    /// Oberkante.
    pub oben: f64,
    /// Titel links (Beschreibung und Zeichen), in Zeilen.
    pub titel: Vec<String>,
    /// Ganzer Titel für den Tooltip.
    pub titel_voll: String,
    /// Einheit unter dem Titel, leer ohne.
    pub einheit: String,
    /// Beschriftete Striche: (y, Text).
    pub skala: Vec<(f64, String)>,
    /// Lage der Null.
    pub null: f64,
    /// Je Zeile eine Säule.
    pub saeulen: Vec<Saeule>,
}

/// Eine Spalte: eine Zeile der Auswahl über alle Streifen.
#[derive(Debug, Clone, PartialEq)]
pub struct Spalte {
    /// Mitte.
    pub x: f64,
    /// Linke Kante und Breite der Fläche, die die Zeile wählt.
    pub flaeche: (f64, f64),
    /// Name der Zeile.
    pub zeile: protokoll::ZeilenName,
    /// Name unten zeigen (bei vielen Zeilen nur jeden n-ten).
    pub beschriftet: bool,
    /// Die gewählte Zeile.
    pub gewaehlt: bool,
    /// Ein Nachweis ist verletzt.
    pub verletzt: bool,
    /// Text beim Zeigen: Zeile, Werte, Nachweise oder Grund.
    pub titel: String,
}

/// Das Bild des Verlaufs über eine Auswahl.
#[derive(Debug, Clone, PartialEq)]
pub struct Wahlbild {
    /// Breite.
    pub breite: f64,
    /// Höhe.
    pub hoehe: f64,
    /// Ein Streifen je gesuchter Größe (höchstens [`STREIFEN_HOECHSTENS`]).
    pub streifen: Vec<Saeulenstreifen>,
    /// Eine Spalte je Zeile.
    pub spalten: Vec<Spalte>,
    /// Gesuchte Größen, die nicht mehr als Streifen passen.
    pub weggelassen: usize,
}

/// Das Bild aus der Antwort, `breite` gemessen.
#[must_use]
pub fn wahlbild(a: &WahlverlaufAntwort, v: &Verzeichnis, breite: f64) -> Wahlbild {
    let breite = breite.max(LINKS + RECHTS + 120.0);
    let zahl_zeilen = a.punkte.len().max(1);
    let fach = (breite - LINKS - RECHTS) / anzahl_f64(zahl_zeilen);
    let jeder = (60.0 / fach).ceil().max(1.0);
    let gezeigt = a.gesucht.len().min(STREIFEN_HOECHSTENS);
    let streifen = (0..gezeigt)
        .map(|k| streifen(a, v, k, LUECKE + anzahl_f64(k) * (STREIFEN + LUECKE), fach))
        .collect();
    let unten = LUECKE + anzahl_f64(gezeigt) * (STREIFEN + LUECKE);
    let spalten =
        a.punkte
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let links = LINKS + fach * anzahl_f64(i);
                let (verletzt, titel) = match &p.stand {
                    Ok(s) => {
                        let werte =
                            a.gesucht
                                .iter()
                                .zip(&s.werte)
                                .map(|(g, w)| format!("{g} = {}", dezimal(&zahl(*w))))
                                .chain(a.nachweise.iter().zip(&s.nachweise).map(|(b, n)| {
                                    format!("{}: {}", b.name(), nachweis_text(*n).0)
                                }));
                        (
                            s.nachweise.iter().any(|n| n.erfuellt() == Some(false)),
                            std::iter::once(p.zeile.to_string())
                                .chain(werte)
                                .collect::<Vec<_>>()
                                .join("\n"),
                        )
                    }
                    Err(f) => (
                        false,
                        t!(
                            format!("{}: keine Lösung ({f})", p.zeile),
                            format!("{}: no solution ({f})", p.zeile)
                        ),
                    ),
                };
                #[expect(clippy::cast_precision_loss, reason = "Nummer einer Zeile, klein")]
                let beschriftet = i == a.ort || (i as f64 % jeder) == 0.0;
                Spalte {
                    x: links + fach / 2.0,
                    flaeche: (links, fach),
                    zeile: p.zeile.clone(),
                    beschriftet,
                    gewaehlt: i == a.ort,
                    verletzt,
                    titel,
                }
            })
            .collect();
    Wahlbild {
        breite,
        hoehe: unten + FUSS,
        streifen,
        spalten,
        weggelassen: a.gesucht.len() - gezeigt,
    }
}

fn streifen(
    antwort: &WahlverlaufAntwort,
    verz: &Verzeichnis,
    nr: usize,
    oben: f64,
    fach: f64,
) -> Saeulenstreifen {
    let werte: Vec<Option<f64>> = antwort
        .punkte
        .iter()
        .map(|p| p.stand.as_ref().ok().and_then(|s| s.werte.get(nr).copied()))
        .collect();
    let (lo, hi) = werte
        .iter()
        .flatten()
        .fold((0.0_f64, 0.0_f64), |(lo, hi), y| (lo.min(*y), hi.max(*y)));
    let rand = ((hi - lo) * 0.08).max(1e-12);
    let (lo, hi) = (if lo < 0.0 { lo - rand } else { 0.0 }, hi + rand);
    let unten = oben + STREIFEN;
    let py = |y: f64| unten - (y - lo) / (hi - lo) * STREIFEN;
    let null = py(0.0);
    let saeulen = werte
        .iter()
        .enumerate()
        .map(|(i, y)| {
            let mitte = LINKS + fach * (anzahl_f64(i) + 0.5);
            let dicke = (fach * 0.6).min(48.0);
            match y {
                Some(w) => {
                    let spitze = py(*w);
                    Saeule {
                        rechteck: (
                            mitte - dicke / 2.0,
                            spitze.min(null),
                            dicke,
                            (spitze - null).abs().max(1.0),
                        ),
                        ohne: false,
                    }
                }
                None => Saeule {
                    rechteck: (mitte - dicke / 2.0, null - 1.0, dicke, 2.0),
                    ohne: true,
                },
            }
        })
        .collect();
    let Some(g) = antwort.gesucht.get(nr) else {
        return Saeulenstreifen {
            oben,
            titel: Vec::new(),
            titel_voll: String::new(),
            einheit: String::new(),
            skala: Vec::new(),
            null: oben + STREIFEN,
            saeulen: Vec::new(),
        };
    };
    let info = verz.groesse(g);
    // Höchstens drei Zeilen; bei Platzmangel wird nur die Beschreibung gekürzt.
    let (titel, titel_voll) = crate::diagramm::titelzeilen(
        info.map_or("", |i| i.beschreibung.as_str()),
        g.als_str(),
        18,
        3,
    );
    let einheit = crate::format::einheit_schoen(info.map_or("", |i| i.einheit.as_str()));
    let skala = achsen::linear(lo, hi)
        .into_iter()
        .filter(|t| (lo..=hi).contains(&t.wert))
        .map(|t| (py(t.wert), dezimal(&t.text)))
        .collect::<Vec<_>>();
    // Höchstens vier Striche beschriftet.
    let jeder = skala.len().div_ceil(4).max(1);
    Saeulenstreifen {
        oben,
        titel,
        titel_voll,
        einheit: if einheit == "1" {
            String::new()
        } else {
            einheit
        },
        skala: skala.into_iter().step_by(jeder).collect(),
        null,
        saeulen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{AuswahlName, GroesseName, Rechenstand, Wahlpunkt, Wahlstand, ZeilenName};

    fn antwort() -> WahlverlaufAntwort {
        let punkt = |z: &str, w: Option<(f64, f64)>| Wahlpunkt {
            zeile: ZeilenName::neu(z),
            stand: w.map_or_else(
                || {
                    Err(protokoll::FrageFehler::Intern {
                        text: "nein".into(),
                    })
                },
                |(a, n)| {
                    Ok(Wahlstand {
                        werte: vec![a],
                        nachweise: vec![Nachweiswert::Auslastung(n)],
                    })
                },
            ),
        };
        WahlverlaufAntwort {
            rechenstand: Rechenstand::ANFANG,
            auswahl: AuswahlName::neu("Lager"),
            gesucht: vec![GroesseName::neu("L10")],
            nachweise: vec![],
            punkte: vec![
                punkt("6204", Some((100.0, 0.5))),
                punkt("6205", Some((200.0, 1.2))),
                punkt("6206", None),
            ],
            gesamt: 3,
            ort: 1,
            erste_haltende: None,
            verzeichnis: Verzeichnis::default(),
        }
    }

    #[test]
    fn saeulen_je_zeile() {
        let a = antwort();
        let b = wahlbild(&a, &Verzeichnis::default(), 600.0);
        assert_eq!(b.streifen.len(), 1);
        let s = &b.streifen[0];
        assert_eq!(s.saeulen.len(), 3);
        assert_eq!(s.titel, ["L10"]);
        // Die höhere Zahl hat die höhere Säule; ohne Lösung nur ein Strich.
        assert!(s.saeulen[1].rechteck.3 > s.saeulen[0].rechteck.3);
        assert!(s.saeulen[2].ohne);
        assert!(b.spalten[1].gewaehlt && b.spalten[1].verletzt);
        assert!(!b.spalten[0].verletzt);
    }

    #[test]
    fn rasten_und_saetze() {
        assert!((gerastet(&Wertemenge::Ganz, 2.6) - 3.0).abs() < 1e-12);
        let liste = Wertemenge::Liste(vec![1.0, 2.5, 4.0]);
        assert!((gerastet(&liste, 3.0) - 2.5).abs() < 1e-12);
        let n = Nachbarn {
            darunter: Some(2.0),
            darueber: Some(2.0),
        };
        assert_eq!(nachbarn_text(&n), None);
        assert_eq!(aenderung(2.0, 3.0, false), "+50,0 %");
        assert_eq!(aenderung(2.0, 1.0, true), "-1,000");
    }
}
