//! Die Variantentabelle als reine Daten: Spalten, Klassen der Zeilen, Ordnung nach einer
//! Spalte, Abstand zum besten Ziel. Ohne Fenster, mit Tests; `mod.rs` zeichnet nur.

use std::cmp::Ordering;

use protokoll::{
    Achsenwert, Bindend, Blockkennung, Nachweiswert, Variantenantwort, Variantenergebnis,
    Variantenzeile,
};

use crate::format;

/// Eine Spalte der Tabelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spalte {
    /// Eine diskrete Achse (Tabelle oder Größe mit Wertemenge).
    Achse(usize),
    /// Eine stetig optimierte Größe.
    Frei(usize),
    /// Eine gesuchte Größe.
    Gesucht(usize),
    /// Das Ziel mit Abstand zum besten.
    Ziel,
    /// Ein Nachweis mit seiner Auslastung.
    Nachweis(usize),
}

impl Spalte {
    /// Schlüssel, der einen Wechsel der Antwort übersteht (zum Ein- und Ausblenden).
    #[must_use]
    pub fn schluessel(self, a: &Variantenantwort) -> String {
        match self {
            Self::Achse(i) => format!("a:{}", a.achsen.get(i).map_or("", |x| x.name.as_str())),
            Self::Frei(i) => format!("f:{}", a.frei.get(i).map_or("", |g| g.als_str())),
            Self::Gesucht(i) => format!("g:{}", a.gesucht.get(i).map_or("", |g| g.als_str())),
            Self::Ziel => "ziel".to_owned(),
            Self::Nachweis(i) => format!(
                "n:{}",
                a.nachweise
                    .get(i)
                    .map_or(String::new(), ToString::to_string)
            ),
        }
    }

    /// Überschrift.
    #[must_use]
    pub fn titel(self, a: &Variantenantwort, ziel: Option<&str>) -> String {
        match self {
            Self::Achse(i) => a.achsen.get(i).map_or(String::new(), |x| x.name.clone()),
            Self::Frei(i) => a.frei.get(i).map_or(String::new(), ToString::to_string),
            Self::Gesucht(i) => a.gesucht.get(i).map_or(String::new(), ToString::to_string),
            Self::Ziel => ziel.map_or_else(
                || t!("Ziel", "Goal").to_owned(),
                |z| t!(format!("Ziel {z}"), format!("goal {z}")),
            ),
            Self::Nachweis(i) => a
                .nachweise
                .get(i)
                .map_or(String::new(), ToString::to_string),
        }
    }
}

/// Die Spalten einer Antwort: Achsen, stetig optimierte, gesuchte Größen, das Ziel (nur mit
/// Ziel, dann ohne eigene Spalte als gesuchte Größe), die Nachweise.
#[must_use]
pub fn spalten(a: &Variantenantwort, ziel: Option<&str>) -> Vec<Spalte> {
    let mut s: Vec<Spalte> = (0..a.achsen.len()).map(Spalte::Achse).collect();
    s.extend((0..a.frei.len()).map(Spalte::Frei));
    // Die gesuchte Größe, die Ziel ist, steht nur einmal da (als Ziel mit Abstand).
    s.extend(
        (0..a.gesucht.len())
            .filter(|&i| ziel.is_none_or(|z| a.gesucht.get(i).is_none_or(|g| g.als_str() != z)))
            .map(Spalte::Gesucht),
    );
    if ziel.is_some() {
        s.push(Spalte::Ziel);
    }
    s.extend((0..a.nachweise.len()).map(Spalte::Nachweis));
    s
}

/// Wie eine Zeile ausgeht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Klasse {
    /// Gelöst, alle Nachweise halten.
    Zulaessig,
    /// Gelöst, mindestens ein Nachweis verletzt.
    Unzulaessig,
    /// Keine Lösung (mit Grund).
    OhneLoesung,
}

/// Die Klasse einer Zeile.
#[must_use]
pub fn klasse(z: &Variantenzeile) -> Klasse {
    match &z.ergebnis {
        Ok(e) if e.zulaessig => Klasse::Zulaessig,
        Ok(_) => Klasse::Unzulaessig,
        Err(_) => Klasse::OhneLoesung,
    }
}

/// Sortierung der Tabelle: ohne Spalte die Reihenfolge des Kerns (Rangfolge oder
/// Aufzählung).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Sortierung {
    /// Die Spalte, nach der sortiert wird.
    pub spalte: Option<Spalte>,
    /// Absteigend statt aufsteigend.
    pub absteigend: bool,
}

impl Sortierung {
    /// Nach einem Klick auf den Kopf von `s`: erst aufsteigend, dann absteigend, dann
    /// wieder die Reihenfolge des Kerns.
    #[must_use]
    pub fn klick(self, s: Spalte) -> Self {
        match self.spalte {
            Some(alt) if alt == s && !self.absteigend => Self {
                spalte: Some(s),
                absteigend: true,
            },
            Some(alt) if alt == s => Self::default(),
            _ => Self {
                spalte: Some(s),
                absteigend: false,
            },
        }
    }
}

/// Der Wert einer Zelle zum Sortieren; `None` für eine leere Zelle (immer unten).
#[must_use]
pub fn sortwert(antwort: &Variantenantwort, zeile: &Variantenzeile, spalte: Spalte) -> Option<f64> {
    let ergebnis = zeile.ergebnis.as_ref().ok();
    let wert = match spalte {
        Spalte::Achse(i) => match zeile.wahl.get(i)? {
            Achsenwert::Wert(x) => *x,
            w @ Achsenwert::Zeile(_) => {
                let stelle = antwort.achsen.get(i)?.werte.iter().position(|v| v == w)?;
                format::anzahl_f64(stelle)
            }
        },
        Spalte::Frei(i) => *ergebnis?.frei.get(i)?,
        Spalte::Gesucht(i) => *ergebnis?.werte.get(i)?,
        Spalte::Ziel => ergebnis?.ziel?,
        Spalte::Nachweis(i) => match ergebnis?.nachweise.get(i)?.wert {
            Nachweiswert::Auslastung(x) | Nachweiswert::Abstand(x) => x,
            Nachweiswert::NichtBewertbar => return None,
        },
    };
    wert.is_finite().then_some(wert)
}

/// Die gezeigten Zeilen (Plätze in [`Variantenantwort::varianten`]) in drei Gruppen:
/// zulässige, unzulässige, ohne Lösung. Jede Gruppe in der Reihenfolge des Kerns oder nach
/// der Sortierung; `nur_zulaessige` lässt die beiden anderen leer.
#[must_use]
pub fn ordnung(
    a: &Variantenantwort,
    sortierung: Sortierung,
    nur_zulaessige: bool,
) -> [Vec<usize>; 3] {
    let mut gruppen: [Vec<usize>; 3] = Default::default();
    for (i, z) in a.varianten.iter().enumerate() {
        let k = klasse(z);
        if nur_zulaessige && k != Klasse::Zulaessig {
            continue;
        }
        if let Some(g) = gruppen.get_mut(k as usize) {
            g.push(i);
        }
    }
    if let Some(s) = sortierung.spalte {
        for g in &mut gruppen {
            // Stabil: Gleiche bleiben in der Reihenfolge des Kerns.
            g.sort_by(|&x, &y| {
                let wert = |i: usize| a.varianten.get(i).and_then(|z| sortwert(a, z, s));
                let (vx, vy) = (wert(x), wert(y));
                match (vx, vy) {
                    (Some(p), Some(q)) => {
                        let o = p.partial_cmp(&q).unwrap_or(Ordering::Equal);
                        if sortierung.absteigend {
                            o.reverse()
                        } else {
                            o
                        }
                    }
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                }
            });
        }
    }
    gruppen
}

/// Das Ziel der besten Zeile, falls es eine gibt.
#[must_use]
pub fn bestes_ziel(a: &Variantenantwort) -> Option<f64> {
    let z = a.varianten.get(a.beste?)?;
    z.ergebnis.as_ref().ok()?.ziel
}

/// Abstand eines Ziels zum besten in Prozent seines Betrags (`+3,2 %`); leer für das beste
/// selbst oder ohne bestes.
#[must_use]
pub fn abstand(ziel: f64, bestes: Option<f64>) -> String {
    let Some(b) = bestes.filter(|b| b.is_finite() && *b != 0.0) else {
        return String::new();
    };
    let p = (ziel - b) / b.abs() * 100.0;
    if p.abs() < 0.05 {
        String::new()
    } else {
        format!(
            "{}{} %",
            if p > 0.0 { "+" } else { "−" },
            format::kurz(p.abs())
        )
    }
}

/// Ob ein Nachweis in einem Ergebnis bindet (die Suche hält an ihm an).
#[must_use]
pub fn bindet(e: &Variantenergebnis, nachweis: &Blockkennung) -> bool {
    e.bindend
        .iter()
        .any(|b| matches!(b, Bindend::Nachweis { block, .. } if block == nachweis))
}

/// Text eines Achsenwerts: der Zeilenname oder die Zahl.
#[must_use]
pub fn achsentext(w: &Achsenwert) -> String {
    match w {
        Achsenwert::Zeile(z) => z.to_string(),
        Achsenwert::Wert(x) => format::kurz(*x),
    }
}

/// Die verletzten Nachweise einer Zeile mit ihrer Auslastung, für die grauen Zeilen:
/// „Spannung 112 %, Radlast 104 %“.
#[must_use]
pub fn verletzt(a: &Variantenantwort, e: &Variantenergebnis) -> String {
    e.nachweise
        .iter()
        .zip(&a.nachweise)
        .filter(|(n, _)| !n.haelt)
        .map(|(n, b)| match n.wert {
            Nachweiswert::Auslastung(x) => format!("{b} {}", format::prozent(x)),
            Nachweiswert::Abstand(x) => format!("{b} {}", format::kurz(x)),
            Nachweiswert::NichtBewertbar => b.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use protokoll::{
        FrageFehler, GroesseName, Rechenstand, Variantenachse, Variantennachweis, Verzeichnis,
        ZeilenName,
    };

    use super::*;

    fn ergebnis(ziel: f64, zulaessig: bool, auslastung: f64) -> Variantenergebnis {
        Variantenergebnis {
            frei: vec![],
            werte: vec![ziel],
            nachweise: vec![Variantennachweis {
                wert: Nachweiswert::Auslastung(auslastung),
                auslegungsfall: 0,
                verletzung: Some(auslastung.ln()),
                haelt: auslastung <= 1.0,
            }],
            ziel: Some(ziel),
            zulaessig,
            groesste_verletzung: Some(auslastung.ln()),
            bindend: vec![],
        }
    }

    fn zeile(nummer: usize, w: &str, e: Result<Variantenergebnis, FrageFehler>) -> Variantenzeile {
        Variantenzeile {
            nummer,
            wahl: vec![Achsenwert::Zeile(ZeilenName::neu(w))],
            ergebnis: e,
        }
    }

    fn antwort() -> Variantenantwort {
        Variantenantwort {
            rechenstand: Rechenstand::default(),
            achsen: vec![Variantenachse {
                name: "W".into(),
                tabelle: true,
                werte: ["A", "B", "C", "D"]
                    .iter()
                    .map(|z| Achsenwert::Zeile(ZeilenName::neu(*z)))
                    .collect(),
            }],
            frei: vec![],
            gesucht: vec![GroesseName::neu("K")],
            nachweise: vec![Blockkennung::Modell(protokoll::BlockName::neu("Halt"))],
            varianten: vec![
                zeile(2, "C", Ok(ergebnis(3.0, true, 0.9))),
                zeile(0, "A", Ok(ergebnis(5.0, true, 0.5))),
                zeile(1, "B", Ok(ergebnis(1.0, false, 1.2))),
                zeile(3, "D", Err(FrageFehler::Intern { text: "x".into() })),
            ],
            kombinationen: 4,
            vollstaendig: true,
            abgebrochen: false,
            beste: Some(0),
            kleinste_verletzung: Some(2),
            beste_je_wert: vec![],
            verzeichnis: Verzeichnis::default(),
        }
    }

    #[test]
    fn gruppen_und_sortierung() {
        let a = antwort();
        let [ok, nein, ohne] = ordnung(&a, Sortierung::default(), false);
        assert_eq!((ok, nein, ohne), (vec![0, 1], vec![2], vec![3]));
        let s = Sortierung::default().klick(Spalte::Ziel);
        assert_eq!(ordnung(&a, s, false)[0], [0, 1]);
        let s = s.klick(Spalte::Ziel);
        assert!(s.absteigend);
        assert_eq!(ordnung(&a, s, false)[0], [1, 0]);
        assert_eq!(s.klick(Spalte::Ziel), Sortierung::default());
        // Nach der Achse: Reihenfolge der Zeilen in der Tabelle (A vor C).
        let s = Sortierung::default().klick(Spalte::Achse(0));
        assert_eq!(ordnung(&a, s, false)[0], [1, 0]);
        let [_, nein, ohne] = ordnung(&a, Sortierung::default(), true);
        assert!(nein.is_empty() && ohne.is_empty());
    }

    #[test]
    fn abstand_zum_besten() {
        let a = antwort();
        let b = bestes_ziel(&a);
        assert_eq!(b, Some(3.0));
        assert_eq!(abstand(3.0, b), "");
        assert!(abstand(3.3, b).starts_with('+'), "{}", abstand(3.3, b));
        assert_eq!(
            verletzt(&a, a.varianten[2].ergebnis.as_ref().unwrap()),
            "Halt 120 %"
        );
    }
}
