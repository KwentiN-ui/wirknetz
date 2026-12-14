//! Gruppen und Spalten: Jede zusammenhängende Gruppe steht in Spalten nach dem Abstand
//! (Zahl der Verbindungen) von ihrem ersten Element im Text. So liegen die Enden jeder
//! Verbindung in derselben oder in benachbarten Spalten. In jeder Spalte stehen die
//! Elemente so, dass sich möglichst wenige Verbindungen kreuzen (Mittel der Nachbarn, einige
//! Durchgänge hin und zurück, ohne Zufall).

use std::collections::{HashMap, VecDeque};

/// Größte Gruppe, deren Spalten noch nachsortiert werden (Zählen der Kreuzungen wächst
/// quadratisch mit den Verbindungen zwischen zwei Spalten).
const BERUHIGEN_BIS: usize = 2000;
/// Durchgänge hin und zurück.
const DURCHGAENGE: usize = 4;

/// Die Gruppen mit mehr als einem Element (je die Spalten mit ihren Elementen von oben nach
/// unten) und die Elemente ohne Verbindung, beides in der Reihenfolge des Texts.
pub(super) fn gruppen(nachbarn: &[Vec<usize>]) -> (Vec<Vec<Vec<usize>>>, Vec<usize>) {
    let mut abstand: Vec<Option<usize>> = vec![None; nachbarn.len()];
    let mut gruppen = Vec::new();
    let mut einzeln = Vec::new();
    for start in 0..nachbarn.len() {
        if abstand.get(start).is_some_and(Option::is_some) {
            continue;
        }
        let spalten = gruppe(start, nachbarn, &mut abstand);
        if spalten.len() == 1 && spalten.first().is_some_and(|s| s.len() == 1) {
            einzeln.push(start);
        } else {
            gruppen.push(spalten);
        }
    }
    (gruppen, einzeln)
}

/// Die Gruppe des Elements `start` in Spalten nach dem Abstand von ihm (Breitensuche, die
/// Nachbarn in der Reihenfolge des Texts), jede Spalte nach dem mittleren Platz der
/// Nachbarn in der Spalte davor geordnet. Trägt den Abstand jedes Elements ein.
fn gruppe(start: usize, nachbarn: &[Vec<usize>], abstand: &mut [Option<usize>]) -> Vec<Vec<usize>> {
    let mut spalten: Vec<Vec<usize>> = Vec::new();
    let mut schlange = VecDeque::from([start]);
    if let Some(a) = abstand.get_mut(start) {
        *a = Some(0);
    }
    while let Some(u) = schlange.pop_front() {
        let Some(d) = abstand.get(u).copied().flatten() else {
            continue;
        };
        if spalten.len() <= d {
            spalten.resize_with(d + 1, Vec::new);
        }
        if let Some(s) = spalten.get_mut(d) {
            s.push(u);
        }
        for &v in nachbarn.get(u).map_or(&[][..], Vec::as_slice) {
            if let Some(a) = abstand.get_mut(v)
                && a.is_none()
            {
                *a = Some(d + 1);
                schlange.push_back(v);
            }
        }
    }
    ordne_spalten(&mut spalten, nachbarn, &[]);
    spalten
}

/// Ordnet jede Spalte nach dem mittleren Platz der Nachbarn in der Spalte davor (bei
/// Gleichstand erst die ohne Merkmal `aussen`, dann nach der Nummer) und beruhigt dann die
/// Kreuzungen ([`beruhige`]).
pub(super) fn ordne_spalten(
    spalten: &mut Vec<Vec<usize>>,
    nachbarn: &[Vec<usize>],
    aussen: &[bool],
) {
    let mut platz: HashMap<usize, usize> = HashMap::new();
    for spalte in spalten.iter_mut() {
        let mitte = |u: usize| -> (usize, bool, usize) {
            let mut summe = 0;
            let mut zahl = 0;
            for v in nachbarn.get(u).map_or(&[][..], Vec::as_slice) {
                if let Some(p) = platz.get(v) {
                    summe += p;
                    zahl += 1;
                }
            }
            // Mittel mal 1000 als Ganzzahl: ohne Gleitkomma im Vergleich.
            (
                (summe * 1000).checked_div(zahl).unwrap_or(0),
                aussen.get(u).copied().unwrap_or(false),
                u,
            )
        };
        spalte.sort_by_cached_key(|u| mitte(*u));
        for (i, u) in spalte.iter().enumerate() {
            platz.insert(*u, i);
        }
    }
    beruhige(spalten, nachbarn);
}

/// Weniger Kreuzungen: einige Durchgänge, die jede Spalte nach dem mittleren Platz ihrer
/// Nachbarn in der Spalte dahinter, dann davor sortieren. Übernommen wird die Ordnung mit
/// den wenigsten Kreuzungen, die erste bei Gleichstand; ohne Zufall.
fn beruhige(spalten: &mut Vec<Vec<usize>>, nachbarn: &[Vec<usize>]) {
    if spalten.iter().map(Vec::len).sum::<usize>() > BERUHIGEN_BIS || spalten.len() < 2 {
        return;
    }
    let mut beste = spalten.clone();
    let mut wenigste = kreuzungen(spalten, nachbarn);
    for _ in 0..DURCHGAENGE {
        for i in (0..spalten.len() - 1).rev() {
            ordne(spalten, i, i + 1, nachbarn);
        }
        for i in 1..spalten.len() {
            ordne(spalten, i, i - 1, nachbarn);
        }
        let zahl = kreuzungen(spalten, nachbarn);
        if zahl < wenigste {
            wenigste = zahl;
            beste.clone_from(spalten);
        }
    }
    *spalten = beste;
}

/// Sortiert Spalte `i` nach dem mittleren Platz der Nachbarn in Spalte `nach`; ohne
/// Nachbarn dort bleibt ein Element an seinem Platz.
fn ordne(spalten: &mut [Vec<usize>], i: usize, nach: usize, nachbarn: &[Vec<usize>]) {
    let platz: HashMap<usize, usize> = spalten
        .get(nach)
        .map(|s| s.iter().enumerate().map(|(p, u)| (*u, p)).collect())
        .unwrap_or_default();
    let Some(spalte) = spalten.get_mut(i) else {
        return;
    };
    let schluessel: HashMap<usize, (usize, usize)> = spalte
        .iter()
        .enumerate()
        .map(|(jetzt, &u)| {
            let mut summe = 0;
            let mut zahl = 0;
            for v in nachbarn.get(u).map_or(&[][..], Vec::as_slice) {
                if let Some(p) = platz.get(v) {
                    summe += p * 1000;
                    zahl += 1;
                }
            }
            (u, (summe.checked_div(zahl).unwrap_or(jetzt * 1000), jetzt))
        })
        .collect();
    spalte.sort_by_key(|u| schluessel.get(u).copied().unwrap_or_default());
}

/// Kreuzungen der Verbindungen zwischen benachbarten Spalten.
fn kreuzungen(spalten: &[Vec<usize>], nachbarn: &[Vec<usize>]) -> usize {
    let mut zahl = 0;
    for paar in spalten.windows(2) {
        let [links, rechts] = paar else {
            continue;
        };
        let rechts_platz: HashMap<usize, usize> =
            rechts.iter().enumerate().map(|(p, u)| (*u, p)).collect();
        let mut kanten: Vec<(usize, usize)> = Vec::new();
        for (pl, u) in links.iter().enumerate() {
            for v in nachbarn.get(*u).map_or(&[][..], Vec::as_slice) {
                if let Some(pr) = rechts_platz.get(v) {
                    kanten.push((pl, *pr));
                }
            }
        }
        for (i, (a1, b1)) in kanten.iter().enumerate() {
            for (a2, b2) in kanten.iter().skip(i + 1) {
                if (a1 < a2 && b1 > b2) || (a1 > a2 && b1 < b2) {
                    zahl += 1;
                }
            }
        }
    }
    zahl
}
