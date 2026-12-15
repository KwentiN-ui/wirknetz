//! Die Variantentabelle als reine Daten: Spalten, Klassen der Zeilen, Ordnung nach einer
//! Spalte, Abstand zum besten Ziel. Ohne Fenster, mit Tests; `mod.rs` zeichnet nur.

use std::cmp::Ordering;

use protokoll::{
    Achsenwert, Bindend, Blockkennung, GroesseName, Nachweiswert, Variantenantwort,
    Variantenergebnis, Variantenzeile,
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

/// Der Rand des Suchbereichs, an dem eine stetig optimierte Größe in dieser Zeile liegt.
#[must_use]
pub fn am_rand<'a>(e: &'a Variantenergebnis, g: &GroesseName) -> Option<&'a Bindend> {
    e.bindend
        .iter()
        .find(|b| matches!(b, Bindend::Rand { groesse, .. } if groesse == g))
}

/// Text zu einem Rand: „am unteren Rand des Suchbereichs“.
#[must_use]
pub fn randtext(b: &Bindend) -> String {
    let Bindend::Rand { rand, herkunft, .. } = b else {
        return String::new();
    };
    let unten = matches!(rand, protokoll::Rand::Unten);
    match (unten, herkunft) {
        (true, protokoll::Randherkunft::Frage) => t!(
            "am unteren Rand des Suchbereichs",
            "at the lower end of the search range"
        ),
        (false, protokoll::Randherkunft::Frage) => t!(
            "am oberen Rand des Suchbereichs",
            "at the upper end of the search range"
        ),
        (true, protokoll::Randherkunft::Modell) => t!(
            "am unteren Rand des Bereichs im Modell",
            "at the lower end of the model range"
        ),
        (false, protokoll::Randherkunft::Modell) => t!(
            "am oberen Rand des Bereichs im Modell",
            "at the upper end of the model range"
        ),
    }
    .to_owned()
}

/// Was einer Zeile ohne Lösung an Eingaben fehlt: die Werte der Tabellenachsen, deren
/// Zeile etwas zusätzlich braucht (`Kreis`), und die Größen, die die Frage dafür noch nicht
/// kennt (`d`). `None`, wenn die Zeilen nichts fehlen lassen (dann bleibt der Grund des
/// Dienstes).
#[must_use]
pub fn zeilenbedarf(
    a: &Variantenantwort,
    z: &Variantenzeile,
    bekannt: &dyn Fn(&GroesseName) -> bool,
) -> Option<(Vec<String>, Vec<GroesseName>)> {
    let mut werte = Vec::new();
    let mut fehlt: Vec<GroesseName> = Vec::new();
    for (achse, w) in a.achsen.iter().zip(&z.wahl) {
        let Some(j) = achse.werte.iter().position(|x| x == w) else {
            continue;
        };
        let offen: Vec<&GroesseName> = achse
            .eingaben
            .get(j)
            .into_iter()
            .flatten()
            .filter(|g| !bekannt(g))
            .collect();
        if offen.is_empty() {
            continue;
        }
        werte.push(achsentext(w));
        for g in offen {
            if !fehlt.contains(g) {
                fehlt.push(g.clone());
            }
        }
    }
    (!fehlt.is_empty()).then_some((werte, fehlt))
}

/// Der Satz zu einem Bedarf für `n` Zeilen: „Kreis braucht d (Durchmesser)“, bei mehreren
/// „3 Zeilen mit Kreis: brauchen d (Durchmesser)“.
#[must_use]
pub fn bedarfsatz(
    werte: &[String],
    fehlt: &[GroesseName],
    n: usize,
    beschreibung: &dyn Fn(&GroesseName) -> String,
) -> String {
    let namen = fehlt
        .iter()
        .map(|g| {
            let b = beschreibung(g);
            if b.is_empty() {
                g.to_string()
            } else {
                format!("{g} ({b})")
            }
        })
        .collect::<Vec<_>>()
        .join(t!(" und ", " and "));
    let mit = werte.join(" + ");
    if n == 1 {
        t!(
            format!("{mit} braucht {namen}"),
            format!("{mit} needs {namen}")
        )
    } else {
        t!(
            format!("{n} Zeilen mit {mit}: brauchen {namen}"),
            format!("{n} rows with {mit}: need {namen}")
        )
    }
}

/// Ab so großer Spanne (bezogen auf das beste) bewegt eine Achse das Ziel spürbar.
const KAUM: f64 = 0.02;

/// „Woran es hängt“: höchstens drei Sätze, nur aus den Daten gerechnet und nur, wenn sie
/// stimmen. Lieber kein Satz als ein falscher.
#[must_use]
pub fn woran_es_haengt(a: &Variantenantwort, mit_ziel: bool) -> Vec<String> {
    let mut saetze = Vec::new();
    let zulaessige: Vec<&Variantenergebnis> = a
        .varianten
        .iter()
        .filter_map(|z| z.ergebnis.as_ref().ok())
        .filter(|e| e.zulaessig)
        .collect();
    saetze.extend(was_begrenzt(a, &zulaessige, mit_ziel));
    if mit_ziel {
        saetze.extend(kaum_bewegt(a));
    }
    if a.vollstaendig && !zulaessige.is_empty() {
        saetze.extend(fallen_aus(a));
    }
    saetze.truncate(3);
    saetze
}

/// Satz 1: Welcher Nachweis unter den besten bindet (mit Ziel), sonst welcher über den
/// Bereich der knappste ist.
fn was_begrenzt(
    a: &Variantenantwort,
    zulaessige: &[&Variantenergebnis],
    mit_ziel: bool,
) -> Option<String> {
    let mut saetze = Vec::new();
    if mit_ziel {
        let beste: Vec<&Variantenergebnis> = zulaessige.iter().take(5).copied().collect();
        if beste.len() >= 2 {
            let mut zaehlung: Vec<(usize, &Blockkennung)> = a
                .nachweise
                .iter()
                .map(|n| (beste.iter().filter(|e| bindet(e, n)).count(), n))
                .collect();
            zaehlung.sort_by_key(|(k, _)| std::cmp::Reverse(*k));
            if let Some((k, n)) = zaehlung.first()
                && *k * 2 > beste.len()
            {
                saetze.push(t!(
                    format!("Unter den {} besten Varianten bindet „{n}“ in {k}: Dieser Nachweis begrenzt das Ziel.", beste.len()),
                    format!("Among the {} best variants, “{n}” binds in {k}: this check limits the goal.", beste.len())
                ));
            } else if beste
                .iter()
                .all(|e| e.bindend.iter().all(|b| matches!(b, Bindend::Rand { .. })))
                && beste.iter().any(|e| !e.bindend.is_empty())
            {
                saetze.push(t!(
                    "Bei den besten Varianten bindet kein Nachweis, sondern der Suchbereich: Ein weiterer Bereich ergäbe ein besseres Ziel.",
                    "For the best variants no check binds but the search range: a wider range would give a better goal."
                ).to_owned());
            }
        }
    } else if zulaessige.len() >= 3 && !a.nachweise.is_empty() {
        // Über einen Bereich: der knappste Nachweis, wenn er fast überall derselbe ist.
        let knappster = |e: &Variantenergebnis| {
            e.nachweise
                .iter()
                .enumerate()
                .filter_map(|(i, n)| match n.wert {
                    Nachweiswert::Auslastung(x) => Some((i, x)),
                    _ => None,
                })
                .max_by(|p, q| p.1.total_cmp(&q.1))
                .map(|(i, _)| i)
        };
        let mut zaehlung = vec![0_usize; a.nachweise.len()];
        for e in zulaessige {
            if let Some(i) = knappster(e)
                && let Some(z) = zaehlung.get_mut(i)
            {
                *z += 1;
            }
        }
        if let Some((i, k)) = zaehlung.iter().enumerate().max_by_key(|(_, k)| **k)
            && *k * 5 >= zulaessige.len() * 4
            && let Some(n) = a.nachweise.get(i)
        {
            saetze.push(t!(
                format!(
                    "In {k} von {} zulässigen Zeilen ist „{n}“ der knappste Nachweis.",
                    zulaessige.len()
                ),
                format!(
                    "In {k} of {} feasible rows “{n}” is the tightest check.",
                    zulaessige.len()
                )
            ));
        }
    }
    saetze.pop()
}

/// Satz 2: Welche Achse das Ziel kaum bewegt.
fn kaum_bewegt(a: &Variantenantwort) -> Vec<String> {
    let mut saetze = Vec::new();
    {
        for (k, achse) in a.achsen.iter().enumerate() {
            let Some(je_wert) = a.beste_je_wert.get(k) else {
                continue;
            };
            if achse.werte.len() < 2 || je_wert.iter().any(Option::is_none) {
                continue;
            }
            let ziele: Vec<f64> = je_wert
                .iter()
                .flatten()
                .filter_map(|&i| a.varianten.get(i)?.ergebnis.as_ref().ok()?.ziel)
                .collect();
            if ziele.len() != achse.werte.len() {
                continue;
            }
            let (lo, hi) = ziele
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &z| {
                    (l.min(z), h.max(z))
                });
            if lo.is_finite() && hi.is_finite() && lo != 0.0 && (hi - lo) / lo.abs() < KAUM {
                saetze.push(t!(
                    format!(
                        "{} bewegt das Ziel kaum: Die beste Variante je Wert liegt innerhalb {}.",
                        achse.name,
                        format::prozent((hi - lo) / lo.abs())
                    ),
                    format!(
                        "{} barely moves the goal: the best variant per value lies within {}.",
                        achse.name,
                        format::prozent((hi - lo) / lo.abs())
                    )
                ));
            }
        }
    }
    saetze
}

/// Satz 3: Welche Werte einer Achse in jeder Kombination ausfallen (nur vollständig
/// gerechnet).
fn fallen_aus(a: &Variantenantwort) -> Vec<String> {
    let mut saetze = Vec::new();
    let mut gruppen: Vec<(usize, String, Vec<String>)> = Vec::new();
    {
        for (k, achse) in a.achsen.iter().enumerate() {
            for (j, w) in achse.werte.iter().enumerate() {
                let mit: Vec<&Variantenzeile> = a
                    .varianten
                    .iter()
                    .filter(|z| z.wahl.get(k) == Some(w))
                    .collect();
                if mit.is_empty() || mit.iter().any(|z| klasse(z) == Klasse::Zulaessig) {
                    continue;
                }
                // Der Nachweis, der in allen gelösten verletzt ist.
                let geloest: Vec<&Variantenergebnis> = mit
                    .iter()
                    .filter_map(|z| z.ergebnis.as_ref().ok())
                    .collect();
                let immer: Vec<String> = a
                    .nachweise
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| {
                        !geloest.is_empty()
                            && geloest
                                .iter()
                                .all(|e| e.nachweise.get(*i).is_some_and(|n| !n.haelt))
                    })
                    .map(|(_, n)| format!("„{n}“"))
                    .collect();
                // Fehlt der Zeile eine Eingabe, ist das der Grund, nicht „ohne Lösung“.
                let braucht: Vec<String> = achse
                    .eingaben
                    .get(j)
                    .into_iter()
                    .flatten()
                    .map(ToString::to_string)
                    .collect();
                if geloest.is_empty() && !braucht.is_empty() {
                    let namen = braucht.join(", ");
                    let wert = achsentext(w);
                    saetze.push(t!(
                        format!("{wert} braucht {namen}: Ohne {namen} hat keine Kombination mit {wert} eine Lösung."),
                        format!("{wert} needs {namen}: without {namen} no combination with {wert} has a solution.")
                    ));
                    continue;
                }
                let woran = if geloest.is_empty() {
                    t!("ohne Lösung", "without solution").to_owned()
                } else if immer.is_empty() {
                    t!(
                        "verschiedene Nachweise verletzt",
                        "different checks violated"
                    )
                    .to_owned()
                } else {
                    t!(
                        format!("{} verletzt", immer.join(", ")),
                        format!("{} violated", immer.join(", "))
                    )
                };
                // Gleiche Gründe derselben Achse kommen in einen Satz.
                match gruppen.iter_mut().find(|g| g.0 == k && g.1 == woran) {
                    Some(g) => g.2.push(achsentext(w)),
                    None => gruppen.push((k, woran, vec![achsentext(w)])),
                }
            }
        }
    }
    for (k, woran, werte) in gruppen {
        let name = a.achsen.get(k).map_or("", |x| x.name.as_str());
        saetze.push(ausfallsatz(name, &werte, &woran));
    }
    saetze.truncate(3);
    saetze
}

/// Ein Satz für die Werte `werte` einer Achse, die aus demselben Grund in jeder Kombination
/// ausfallen; bei vielen mit Anzahl und den ersten.
fn ausfallsatz(name: &str, werte: &[String], woran: &str) -> String {
    const ZEIGEN: usize = 4;
    match werte {
        [w] => t!(
            format!("{name} = {w} fällt in jeder Kombination aus ({woran})."),
            format!("{name} = {w} fails in every combination ({woran}).")
        ),
        _ if werte.len() <= ZEIGEN => {
            let liste = werte.join(", ");
            t!(
                format!("{name} = {liste} fallen in jeder Kombination aus ({woran})."),
                format!("{name} = {liste} fail in every combination ({woran}).")
            )
        }
        _ => {
            let n = werte.len();
            let liste = werte.get(..ZEIGEN).unwrap_or(werte).join(", ");
            t!(
                format!(
                    "{n} Werte von {name} ({liste}, …) fallen in jeder Kombination aus ({woran})."
                ),
                format!("{n} values of {name} ({liste}, …) fail in every combination ({woran}).")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use protokoll::{
        FrageFehler, GroesseName, Rechenstand, Variantenachse, Variantennachweis, Verzeichnis,
        ZeilenName,
    };

    use super::*;

    #[test]
    fn gleiche_ausfaelle_in_einem_satz() {
        let w = |n: usize| (1..=n).map(|i| format!("62{i:02}")).collect::<Vec<_>>();
        let grund = "„L“ verletzt";
        assert!(ausfallsatz("Lager", &w(1), grund).contains("Lager = 6201 fällt"));
        assert!(ausfallsatz("Lager", &w(2), grund).contains("Lager = 6201, 6202 fallen"));
        let viele = ausfallsatz("Lager", &w(6), grund);
        assert!(
            viele.starts_with("6 Werte von Lager (6201, 6202, 6203, 6204, …)"),
            "{viele}"
        );
    }

    fn ergebnis(ziel: f64, zulaessig: bool, auslastung: f64) -> Variantenergebnis {
        Variantenergebnis {
            frei: vec![],
            werte: vec![ziel],
            nachweise: vec![Variantennachweis {
                wert: Nachweiswert::Auslastung(auslastung),
                auslegungsfall: 0,
                verletzung: Some(auslastung.ln()),
                haelt: auslastung <= 1.0,
                sicher: None,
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
                eingaben: Vec::new(),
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

    #[test]
    fn woran_es_haengt_nennt_ausfallende_zeile() {
        let a = antwort();
        let saetze = woran_es_haengt(&a, false);
        assert!(
            saetze
                .iter()
                .any(|s| s.contains("W = B") && s.contains("Halt")),
            "{saetze:?}"
        );
        assert!(
            saetze
                .iter()
                .any(|s| s.contains("W = D") && s.contains("ohne Lösung")),
            "{saetze:?}"
        );
        // Unvollständig gerechnet: kein Satz über Ausfälle.
        let mut b = a;
        b.vollstaendig = false;
        assert!(
            woran_es_haengt(&b, false)
                .iter()
                .all(|s| !s.contains("fällt"))
        );
    }

    #[test]
    fn bedarf_je_zeile_zusammengefasst() {
        let mut a = antwort();
        if let Some(x) = a.achsen.first_mut() {
            x.eingaben = vec![vec![], vec![], vec![], vec![GroesseName::neu("d")]];
        }
        let z = |w: &str| zeile(9, w, Ok(ergebnis(1.0, true, 0.5)));
        let unbekannt = |_: &GroesseName| false;
        assert_eq!(zeilenbedarf(&a, &z("A"), &unbekannt), None);
        let (werte, fehlt) = zeilenbedarf(&a, &z("D"), &unbekannt).unwrap_or_default();
        assert_eq!(werte, ["D"]);
        assert_eq!(fehlt, [GroesseName::neu("d")]);
        // Kennt die Frage d schon, fehlt nichts.
        assert_eq!(zeilenbedarf(&a, &z("D"), &|g| g.als_str() == "d"), None);
        let b = |_: &GroesseName| "Durchmesser".to_owned();
        assert_eq!(
            bedarfsatz(&werte, &fehlt, 1, &b),
            "D braucht d (Durchmesser)"
        );
        assert_eq!(
            bedarfsatz(&werte, &fehlt, 3, &b),
            "3 Zeilen mit D: brauchen d (Durchmesser)"
        );
    }
}
