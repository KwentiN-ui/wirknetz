//! Kanäle zwischen den Spalten: Netze, Spuren, Linienzüge. Ein Netz sind die Abschnitte in
//! einem Kanal, die sich an gemeinsamen Stiften treffen; es hat einen senkrechten Stamm auf
//! einer Spur. Die Reihenfolge der Spuren wird je Haufen sich überschneidender Stämme so
//! gewählt, dass möglichst wenige waagrechte Stücke einen fremden Stamm kreuzen oder auf
//! einem fremden Stück liegen (Einfügen an der billigsten Stelle). Danach bekommt jeder
//! Stamm die erste Spur rechts von allen Vorgängern, mit denen er sich überschneidet.

use std::collections::{BTreeMap, HashMap};

use protokoll::{Kasten, Wegpunkt};

use super::hoehen::{Lage, Stiftart};
use super::{
    Anordnung, BLOCK_EINZUG, Form, KANAL_MINDESTENS, Kante, Knotenpunkt, RAND, SPUR, Seite, to_f64,
};

/// Waagrechte Stücke verschiedener Netze, die näher als das beieinander liegen, laufen
/// übereinander; Stämme, die sich bis auf das nahekommen, brauchen verschiedene Spuren.
const GETRENNT: f64 = 8.0;
/// Kosten zweier übereinander laufender Stücke, gemessen in Kreuzungen.
const UEBERLAPPUNG: u32 = 6;
/// Bis zu so vielen Stämmen je Haufen wird die Reihenfolge gesucht.
const SUCHE_BIS: usize = 400;

/// Ein Netz in einem Kanal.
#[derive(Debug, Default)]
struct Netz {
    /// Höhen der Stifte am linken Rand des Kanals (Kästen links davon).
    links: Vec<f64>,
    /// Höhen der Stifte am rechten Rand.
    rechts: Vec<f64>,
    y0: f64,
    y1: f64,
    /// Zwei Stifte auf gleicher Höhe gegenüber: ohne Stamm.
    gerade: bool,
    uebergabe: bool,
    spur: usize,
}

impl Netz {
    fn trifft(&self, y: f64) -> bool {
        y >= self.y0 - 1.0 && y <= self.y1 + 1.0
    }

    fn ueberschneidet(&self, o: &Self) -> bool {
        self.y0 <= o.y1 + GETRENNT && o.y0 <= self.y1 + GETRENNT
    }
}

/// Kosten, wenn der Stamm von `l` links vom Stamm von `r` liegt.
fn kosten(l: &Netz, r: &Netz) -> u32 {
    let mut n: u32 = 0;
    for &y in &l.rechts {
        if r.trifft(y) {
            n += 1;
        }
        for &v in &r.links {
            if (y - v).abs() < GETRENNT {
                n += UEBERLAPPUNG;
            }
        }
    }
    for &y in &r.links {
        if l.trifft(y) {
            n += 1;
        }
    }
    n
}

/// Spuren der Netze eines Kanals; gibt die Zahl der Spuren zurück.
fn spuren(netze: &mut [Netz], nummern: &[usize]) -> usize {
    let mut mit_stamm: Vec<usize> = nummern
        .iter()
        .copied()
        .filter(|&i| netze.get(i).is_some_and(|n| !n.gerade))
        .collect();
    let y0 = |i: usize, netze: &[Netz]| netze.get(i).map_or(0.0, |n| n.y0);
    mit_stamm.sort_by(|&a, &b| y0(a, netze).total_cmp(&y0(b, netze)).then(a.cmp(&b)));
    // Haufen sich überschneidender Stämme.
    let mut haufen: Vec<Vec<usize>> = Vec::new();
    let mut bis = f64::NEG_INFINITY;
    for i in mit_stamm {
        let Some(n) = netze.get(i) else {
            continue;
        };
        if n.y0 > bis + GETRENNT || haufen.is_empty() {
            haufen.push(Vec::new());
            bis = n.y1;
        } else {
            bis = bis.max(n.y1);
        }
        if let Some(h) = haufen.last_mut() {
            h.push(i);
        }
    }
    let mut zahl = 0;
    for h in haufen {
        zahl = zahl.max(lege_haufen(netze, &h));
    }
    zahl
}

/// Spuren eines Haufens; gibt die Zahl der Spuren zurück.
fn lege_haufen(netze: &mut [Netz], haufen: &[usize]) -> usize {
    if haufen.len() > SUCHE_BIS {
        // Groß: von oben nach unten auf die erste freie Spur.
        let mut ende: Vec<f64> = Vec::new();
        for &i in haufen {
            let Some(n) = netze.get_mut(i) else {
                continue;
            };
            let frei = ende.iter().position(|e| *e + GETRENNT < n.y0);
            let s = frei.unwrap_or(ende.len());
            if s == ende.len() {
                ende.push(n.y1);
            } else if let Some(e) = ende.get_mut(s) {
                *e = n.y1;
            }
            n.spur = s;
        }
        return ende.len();
    }
    let mut reihe: Vec<usize> = Vec::with_capacity(haufen.len());
    for &i in haufen {
        let Some(n) = netze.get(i) else {
            continue;
        };
        let davor: Vec<u32> = reihe
            .iter()
            .map(|&m| netze.get(m).map_or(0, |m| kosten(m, n)))
            .collect();
        let danach: Vec<u32> = reihe
            .iter()
            .map(|&m| netze.get(m).map_or(0, |m| kosten(n, m)))
            .collect();
        // Kosten an Stelle p: alle davor links, alle danach rechts.
        let mut summe: u32 = danach.iter().sum();
        let mut beste = (summe, 0);
        for p in 0..reihe.len() {
            summe =
                summe + davor.get(p).copied().unwrap_or(0) - danach.get(p).copied().unwrap_or(0);
            if summe < beste.0 {
                beste = (summe, p + 1);
            }
        }
        reihe.insert(beste.1, i);
    }
    let mut zahl = 0;
    for (k, &i) in reihe.iter().enumerate() {
        let Some(n) = netze.get(i) else {
            continue;
        };
        let spur = reihe
            .iter()
            .take(k)
            .filter_map(|&m| netze.get(m))
            .filter(|m| m.ueberschneidet(n))
            .map(|m| m.spur + 1)
            .max()
            .unwrap_or(0);
        if let Some(n) = netze.get_mut(i) {
            n.spur = spur;
        }
        zahl = zahl.max(spur + 1);
    }
    zahl
}

fn wurzel(eltern: &mut [usize], mut i: usize) -> usize {
    while let Some(&e) = eltern.get(i) {
        if e == i {
            break;
        }
        let ee = eltern.get(e).copied().unwrap_or(e);
        if let Some(x) = eltern.get_mut(i) {
            *x = ee;
        }
        i = e;
    }
    i
}

/// Breite links und rechts des Kastens, in der die Namen der Plätze eines Symbols stehen.
fn zonen(lage: &Lage<'_>, u: usize) -> (f64, f64) {
    let Some(Form::Teil(t)) = lage.knoten.get(u).map(|k| &k.form) else {
        return (0.0, 0.0);
    };
    if !t.symbol {
        return (0.0, 0.0);
    }
    let k = Kasten {
        x: 0.0,
        y: 0.0,
        breite: lage.knoten.get(u).map_or(0.0, |k| k.breite),
        hoehe: lage.hoehe.get(u).copied().unwrap_or(0.0),
    };
    let mut z = (0.0_f64, 0.0_f64);
    for (pf, p) in t.plaetze.iter().zip(lage.plaetze(u, &k)) {
        if p.links {
            z.0 = z.0.max(pf.namenszone);
        } else {
            z.1 = z.1.max(pf.namenszone);
        }
    }
    z
}

/// Legt die Kanäle und die Kästen waagrecht und zieht die Linien.
#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "Kanäle, Spalten und Linien hängen an denselben Nummern; Geometrie"
)]
pub(super) fn lege(lage: &Lage<'_>, kanten: &[Kante]) -> Anordnung {
    let n = lage.knoten.len();
    let mut kaesten: Vec<Kasten> = lage
        .knoten
        .iter()
        .map(|k| Kasten {
            x: 0.0,
            y: 0.0,
            breite: k.breite,
            hoehe: k.hoehe,
        })
        .collect();
    let band_von = |u: usize| lage.band.get(u).copied().unwrap_or(usize::MAX);
    let spalte_von = |u: usize| lage.spalte.get(u).copied().unwrap_or(0);
    let kanal_von = |p: usize| {
        lage.stifte.get(p).map(|s| {
            (
                band_von(s.knoten),
                spalte_von(s.knoten) + usize::from(s.seite == Seite::Rechts),
            )
        })
    };
    // Netze: Stifte, die Abschnitte verbinden.
    let mut eltern: Vec<usize> = (0..lage.stifte.len()).collect();
    for abschnitte in &lage.abschnitte {
        for &(p, q) in abschnitte {
            let (a, b) = (wurzel(&mut eltern, p), wurzel(&mut eltern, q));
            if a != b {
                let (klein, gross) = (a.min(b), a.max(b));
                if let Some(e) = eltern.get_mut(gross) {
                    *e = klein;
                }
            }
        }
    }
    // Je Kanal (Band, Nummer) seine Netze; je Stift die Nummer seines Netzes.
    let mut netze: Vec<Netz> = Vec::new();
    let mut netz_von_wurzel: HashMap<usize, usize> = HashMap::new();
    let mut je_kanal: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut netz_von: Vec<Option<usize>> = vec![None; lage.stifte.len()];
    for (e, abschnitte) in lage.abschnitte.iter().enumerate() {
        let uebergabe = kanten.get(e).is_some_and(|k| k.uebergabe);
        for &(p, q) in abschnitte {
            let w = wurzel(&mut eltern, p);
            let nr = *netz_von_wurzel.entry(w).or_insert_with(|| {
                netze.push(Netz::default());
                if let Some(k) = kanal_von(p) {
                    je_kanal.entry(k).or_default().push(netze.len() - 1);
                }
                netze.len() - 1
            });
            if let Some(netz) = netze.get_mut(nr) {
                netz.uebergabe |= uebergabe;
            }
            for s in [p, q] {
                if let Some(x) = netz_von.get_mut(s) {
                    *x = Some(nr);
                }
            }
        }
    }
    for (s, netz) in netz_von.iter().enumerate() {
        let (Some(nr), Some(stift)) = (netz, lage.stifte.get(s)) else {
            continue;
        };
        if let Some(netz) = netze.get_mut(*nr) {
            let y = lage.stift_y(s);
            // Ein Stift rechts am Kasten liegt am linken Rand des Kanals.
            if stift.seite == Seite::Rechts {
                netz.links.push(y);
            } else {
                netz.rechts.push(y);
            }
        }
    }
    for netz in &mut netze {
        let alle = netz.links.iter().chain(&netz.rechts);
        netz.y0 = alle.clone().copied().fold(f64::INFINITY, f64::min);
        netz.y1 = alle.copied().fold(f64::NEG_INFINITY, f64::max);
        netz.gerade = matches!((netz.links.as_slice(), netz.rechts.as_slice()), ([a], [b]) if (a - b).abs() < 0.5);
    }
    let mut spurzahl: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (kanal, nummern) in &je_kanal {
        spurzahl.insert(*kanal, spuren(&mut netze, nummern));
    }
    // Waagrecht: je Band Kanäle und Spalten von links nach rechts.
    let mut kanal_x: HashMap<(usize, usize), (f64, f64)> = HashMap::new();
    let mut spalte_x: HashMap<(usize, usize), (f64, f64)> = HashMap::new();
    let mut breite = RAND;
    for (b, spalten) in lage.baender.iter().enumerate() {
        let mut x = RAND;
        for k in 0..=spalten.len() {
            let spuren = spurzahl.get(&(b, k)).copied().unwrap_or(0);
            let aussen = k == 0 || k == spalten.len();
            let w = if spuren == 0 && aussen {
                0.0
            } else if aussen {
                to_f64(spuren + 1) * SPUR
            } else {
                (to_f64(spuren + 1) * SPUR).max(KANAL_MINDESTENS)
            };
            kanal_x.insert((b, k), (x, w));
            x += w;
            let Some(spalte) = spalten.get(k) else {
                continue;
            };
            let mass: Vec<(usize, f64, f64)> = spalte
                .iter()
                .map(|&u| {
                    let (l, r) = zonen(lage, u);
                    (u, l, r)
                })
                .collect();
            let w = mass
                .iter()
                .map(|&(u, l, r)| lage.knoten.get(u).map_or(0.0, |k| k.breite) + l + r)
                .fold(0.0, f64::max);
            for &(u, l, r) in &mass {
                if let Some(k) = kaesten.get_mut(u) {
                    k.x = x + (w - (k.breite + l + r)) / 2.0 + l;
                    k.y = lage.y.get(u).copied().unwrap_or(0.0);
                    k.hoehe = lage.hoehe.get(u).copied().unwrap_or(k.hoehe);
                }
            }
            spalte_x.insert((b, k), (x, w));
            x += w;
        }
        breite = breite.max(x + RAND);
    }
    let hoehe = lage.band_y.last().map_or(RAND, |&(_, unten)| unten + RAND);
    let plaetze: Vec<Vec<protokoll::Platzlage>> = (0..n)
        .map(|u| kaesten.get(u).map_or_else(Vec::new, |k| lage.plaetze(u, k)))
        .collect();
    // Orte der Stifte.
    let ort = |p: usize| -> (f64, f64) {
        let Some(s) = lage.stifte.get(p) else {
            return (0.0, 0.0);
        };
        let Some(k) = kaesten.get(s.knoten) else {
            return (0.0, 0.0);
        };
        let y = k.y + s.dy;
        let links = s.seite == Seite::Links;
        let x = match s.art {
            Stiftart::Kasten => {
                if links {
                    k.x
                } else {
                    k.x + k.breite
                }
            }
            Stiftart::Block => {
                if links {
                    k.x + BLOCK_EINZUG
                } else {
                    k.x + k.breite - BLOCK_EINZUG
                }
            }
            Stiftart::Platz(nr) => {
                return plaetze
                    .get(s.knoten)
                    .and_then(|l| l.get(nr))
                    .map_or((k.x, y), |pl| (pl.x, pl.y));
            }
            Stiftart::Luecke => {
                let (sx, sw) = spalte_x
                    .get(&(band_von(s.knoten), spalte_von(s.knoten)))
                    .copied()
                    .unwrap_or((k.x, k.breite));
                if links { sx } else { sx + sw }
            }
        };
        (x, y)
    };
    let spur_x = |p: usize, netz: &Netz| -> f64 {
        let Some(kanal) = kanal_von(p) else {
            return 0.0;
        };
        let (x, w) = kanal_x.get(&kanal).copied().unwrap_or((0.0, 0.0));
        let zahl = spurzahl.get(&kanal).copied().unwrap_or(0);
        x + w * to_f64(netz.spur + 1) / to_f64(zahl + 1)
    };
    let wege: Vec<Vec<Wegpunkt>> = lage
        .abschnitte
        .iter()
        .map(|abschnitte| {
            let mut punkte: Vec<(f64, f64)> = Vec::new();
            for &(p, q) in abschnitte {
                let (pa, pb) = (ort(p), ort(q));
                let netz = netz_von
                    .get(p)
                    .copied()
                    .flatten()
                    .and_then(|nr| netze.get(nr));
                punkte.push(pa);
                if let Some(netz) = netz.filter(|n| !n.gerade) {
                    let t = spur_x(p, netz);
                    punkte.push((t, pa.1));
                    punkte.push((t, pb.1));
                }
                punkte.push(pb);
            }
            glaette(&punkte)
        })
        .collect();
    // Knotenpunkte: wo am Stamm drei oder mehr Stücke zusammenkommen.
    let mut abzweige = Vec::new();
    let mut gesehen: HashMap<usize, usize> = HashMap::new();
    for (s, nr) in netz_von.iter().enumerate() {
        if let Some(nr) = nr {
            gesehen.entry(*nr).or_insert(s);
        }
    }
    let mut je_netz: Vec<(usize, usize)> = gesehen.into_iter().collect();
    je_netz.sort_unstable();
    for (nr, s) in je_netz {
        let Some(netz) = netze.get(nr) else {
            continue;
        };
        if netz.gerade || netz.links.len() + netz.rechts.len() < 3 {
            continue;
        }
        let t = spur_x(s, netz);
        let mut hoehen: Vec<f64> = netz.links.iter().chain(&netz.rechts).copied().collect();
        hoehen.sort_by(f64::total_cmp);
        hoehen.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        for y in hoehen {
            let stuecke = netz
                .links
                .iter()
                .chain(&netz.rechts)
                .filter(|v| (**v - y).abs() < 0.5)
                .count()
                + usize::from(y > netz.y0 + 0.5)
                + usize::from(y < netz.y1 - 0.5);
            if stuecke >= 3 {
                abzweige.push(Knotenpunkt {
                    ort: Wegpunkt { x: t, y },
                    uebergabe: netz.uebergabe,
                });
            }
        }
    }
    Anordnung {
        drehungen: vec![protokoll::Drehung::default(); kaesten.len()],
        kaesten,
        plaetze,
        wege,
        abzweige,
        breite,
        hoehe,
    }
}

/// Linienzug ohne doppelte Punkte und ohne Punkte mitten auf einer Geraden.
pub(super) fn glaette(punkte: &[(f64, f64)]) -> Vec<Wegpunkt> {
    let mut aus: Vec<(f64, f64)> = Vec::with_capacity(punkte.len());
    for &p in punkte {
        if aus
            .last()
            .is_some_and(|q| (q.0 - p.0).abs() < 0.01 && (q.1 - p.1).abs() < 0.01)
        {
            continue;
        }
        if aus.len() >= 2
            && let (Some(&a), Some(&b)) = (aus.get(aus.len() - 2), aus.last())
        {
            let gleich_x = (a.0 - b.0).abs() < 0.01 && (b.0 - p.0).abs() < 0.01;
            let gleich_y = (a.1 - b.1).abs() < 0.01 && (b.1 - p.1).abs() < 0.01;
            if gleich_x || gleich_y {
                aus.pop();
            }
        }
        aus.push(p);
    }
    aus.into_iter().map(|(x, y)| Wegpunkt { x, y }).collect()
}
