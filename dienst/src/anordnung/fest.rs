//! Feste Plätze und Drehungen aus dem Text über der freien Anordnung.
//!
//! Die freie Anordnung ([`super::ordne_frei`]) ordnet **alle** Knoten an, als gäbe es keine
//! festen; feste Knoten nehmen also weiter ihren Platz in der Spalte ein, und ein
//! automatischer Knoten rückt nie, weil ein anderer festgelegt oder gezogen wurde. Danach:
//!
//! 1. Eine Drehung aus dem Text gilt für jeden Knoten; bei einem Teil mit Symbol liegen
//!    seine Plätze dann nach ihr ([`super::netzbild`] wählt sie schon vorher nach dem Text).
//! 2. Ein Knoten mit `@` sitzt mit der Mitte genau dort.
//! 3. Ein automatischer Knoten, der nun unter einem anderen läge, weicht auf den nächsten
//!    freien Rasterplatz aus (Ringe um seinen Platz, innen zuerst).
//! 4. Jede Linie, deren Ende sich bewegt hat, bekommt einen rechtwinkligen Weg zwischen
//!    den Plätzen, die sie hat.

use std::collections::BTreeMap;

use protokoll::{Drehung, Kasten, Platzlage, Wegpunkt};

use super::frei::{Auftrag, Gitter, RASTER as RASTER_FEIN, Seite, aussenweg, frei_von_kaesten};
use super::{Anordnung, Ende, Form, Kante, Knoten, Knotenpunkt, RAND};

/// Raster der Ausweichplätze.
const RASTER: f64 = 10.0;
/// Abstand, den zwei Kästen mindestens haben.
const LUFT: f64 = 30.0;
/// Wie viele Ringe (Rasterschritte) das Ausweichen höchstens sucht.
const RINGE: i32 = 400;

/// Wendet feste Plätze und Drehungen aus dem Text auf die freie Anordnung `a` an.
pub(super) fn wende_an(knoten: &[Knoten], kanten: &[Kante], mut a: Anordnung) -> Anordnung {
    let vorher: Vec<Kasten> = a.kaesten.clone();
    let plaetze_vorher: Vec<Vec<Platzlage>> = a.plaetze.clone();
    drehe(knoten, &mut a);
    let fest = setze_fest(knoten, &mut a);
    weiche_aus(&fest, &mut a);
    let bewegt: Vec<bool> = (0..knoten.len())
        .map(|i| {
            a.kaesten.get(i) != vorher.get(i)
                || a.plaetze.get(i) != plaetze_vorher.get(i)
                || knoten.get(i).is_some_and(seiten_drehen)
        })
        .collect();
    lege_linien(knoten, kanten, &bewegt, &vorher, &mut a);
    for k in &a.kaesten {
        a.breite = a.breite.max(k.x + k.breite + RAND);
        a.hoehe = a.hoehe.max(k.y + k.hoehe + RAND);
    }
    a
}

/// Drehung aus dem Text (Schritt 1): Plätze eines Symbols liegen nach ihr.
fn drehe(knoten: &[Knoten], a: &mut Anordnung) {
    for (i, k) in knoten.iter().enumerate() {
        let (Some(d), Some(kst)) = (k.drehung, a.kaesten.get(i).copied()) else {
            continue;
        };
        if let Some(x) = a.drehungen.get_mut(i) {
            *x = d;
        }
        if let (Form::Teil(t), Some(p)) = (&k.form, a.plaetze.get_mut(i))
            && t.symbol
        {
            *p = t
                .plaetze
                .iter()
                .zip(p.iter())
                .map(|(pf, alt)| match pf.symbolort {
                    Some(ort) => gedreht(&kst, ort, d),
                    None => *alt,
                })
                .collect();
        }
    }
}

/// Feste Plätze (Schritt 2): Die Mitte des Kastens sitzt auf dem Platz. Gibt zurück,
/// welche Knoten fest sind.
fn setze_fest(knoten: &[Knoten], a: &mut Anordnung) -> Vec<bool> {
    let mut fest = vec![false; knoten.len()];
    for (i, (k, f)) in knoten.iter().zip(fest.iter_mut()).enumerate() {
        let (Some((mx, my)), Some(kst)) = (k.platz, a.kaesten.get_mut(i)) else {
            continue;
        };
        *f = true;
        let (dx, dy) = (mx - kst.breite / 2.0 - kst.x, my - kst.hoehe / 2.0 - kst.y);
        kst.x += dx;
        kst.y += dy;
        if let Some(p) = a.plaetze.get_mut(i) {
            for q in p {
                q.x += dx;
                q.y += dy;
            }
        }
    }
    fest
}

/// Ausweichen (Schritt 3): Ein automatischer Knoten unter einem festen weicht auf den nächsten freien Platz aus.
fn weiche_aus(fest: &[bool], a: &mut Anordnung) {
    for (i, &ist_fest) in fest.iter().enumerate() {
        if ist_fest {
            continue;
        }
        let Some(&k) = a.kaesten.get(i) else { continue };
        let unter_festem = a
            .kaesten
            .iter()
            .zip(fest)
            .enumerate()
            .any(|(j, (f, &ist))| j != i && ist && ueberdeckt(&k, f, 0.0));
        if !unter_festem {
            continue;
        }
        if let Some(neu) = freier_platz(&a.kaesten, i) {
            let (dx, dy) = (neu.x - k.x, neu.y - k.y);
            if let Some(x) = a.kaesten.get_mut(i) {
                *x = neu;
            }
            if let Some(p) = a.plaetze.get_mut(i) {
                for q in p {
                    q.x += dx;
                    q.y += dy;
                }
            }
        }
    }
}

/// Linien (Schritt 4): Jede Linie, deren Ende sich bewegt hat, wird frei im Raster verlegt
/// ([`super::frei`]): nicht durch Kästen, wenige Knicke, gemeinsame Stämme je Netz mit
/// Knotenpunkten. Unveränderte Linien und ihre Knotenpunkte bleiben.
#[expect(
    clippy::too_many_lines,
    reason = "Aufträge sammeln, legen und Knotenpunkte ablesen in einem Durchgang"
)]
fn lege_linien(
    knoten: &[Knoten],
    kanten: &[Kante],
    bewegt: &[bool],
    vorher: &[Kasten],
    a: &mut Anordnung,
) {
    let ende = |a: &Anordnung, e: Ende, alt: Wegpunkt| {
        let (Some(k), Some(vk)) = (a.kaesten.get(e.knoten), vorher.get(e.knoten)) else {
            return alt;
        };
        if let Some(p) = e.platz.and_then(|p| a.plaetze.get(e.knoten)?.get(p)) {
            return Wegpunkt { x: p.x, y: p.y };
        }
        let p = Wegpunkt {
            x: alt.x + k.x - vk.x,
            y: alt.y + k.y - vk.y,
        };
        match knoten
            .get(e.knoten)
            .and_then(|n| n.drehung.filter(|_| seiten_drehen(n)))
        {
            Some(d) => drehe_stift(k, p, d),
            None => p,
        }
    };
    let ist_bewegt = |i: usize| bewegt.get(i).copied().unwrap_or(false);
    // Aufträge in der Reihenfolge der Verbindungen.
    let mut auftraege: Vec<(usize, Auftrag)> = Vec::new();
    let mut netze: BTreeMap<(usize, u8), usize> = BTreeMap::new();
    for (i, k) in kanten.iter().enumerate() {
        if k.a.knoten == k.b.knoten || !(ist_bewegt(k.a.knoten) || ist_bewegt(k.b.knoten)) {
            continue;
        }
        let (Some(erster), Some(letzter)) = (
            a.wege.get(i).and_then(|w| w.first().copied()),
            a.wege.get(i).and_then(|w| w.last().copied()),
        ) else {
            continue;
        };
        let (p0, p1) = (ende(a, k.a, erster), ende(a, k.b, letzter));
        let seite = |e: Ende, p: Wegpunkt| {
            a.kaesten
                .get(e.knoten)
                .map_or(Seite::Rechts, |kst| Seite::von(kst, p))
        };
        let (s0, s1) = (seite(k.a, p0), seite(k.b, p1));
        // Das Netz: alle Linien an demselben geteilten Stift.
        let schluessel = if k.a.geteilt {
            Some((k.a.knoten, s0))
        } else if k.b.geteilt {
            Some((k.b.knoten, s1))
        } else {
            None
        };
        let neu_nr = netze.len();
        let netz = match schluessel {
            Some((n, s)) => *netze.entry((n, s as u8)).or_insert(neu_nr),
            None => *netze.entry((usize::MAX - i, 0)).or_insert(neu_nr),
        };
        auftraege.push((
            i,
            Auftrag {
                von: (p0, s0),
                nach: (p1, s1),
                netz,
                uebergabe: k.uebergabe,
            },
        ));
    }
    let punkte: Vec<Wegpunkt> = auftraege
        .iter()
        .flat_map(|(_, t)| [t.von.0, t.nach.0])
        .collect();
    let mut gitter = Gitter::neu(&a.kaesten, &punkte, RASTER_FEIN);
    let mut grob = Gitter::neu(&a.kaesten, &punkte, RASTER_FEIN * 2.0);
    let mut weit: Option<Gitter> = None;
    let mut gelegt = Vec::new();
    let mut umgelegt = vec![false; kanten.len()];
    for (i, t) in &auftraege {
        // Erst fein im Fenster, dann grob über das ganze Bild, dann fein über das ganze Bild,
        // dann außen herum; jeder Weg muss frei von Kästen sein.
        let fein = gitter
            .lege(t)
            .filter(|g| frei_von_kaesten(&g.weg, &a.kaesten));
        let weg = if let Some(g) = fein {
            let w = g.weg.clone();
            gelegt.push((t.netz, t.uebergabe, g));
            w
        } else if let Some(w) = grob
            .lege(t)
            .map(|g| g.weg)
            .filter(|w| frei_von_kaesten(w, &a.kaesten))
        {
            w
        } else if let Some(w) = weit
            .get_or_insert_with(|| {
                let mut g = Gitter::neu(&a.kaesten, &punkte, RASTER_FEIN);
                g.weite_suche();
                g
            })
            .lege(t)
            .map(|g| g.weg)
            .filter(|w| frei_von_kaesten(w, &a.kaesten))
        {
            w
        } else if let Some(w) = aussenweg(&a.kaesten, t.von, t.nach) {
            w
        } else {
            rechtwinklig(t.von.0, t.nach.0)
        };
        if let Some(x) = a.wege.get_mut(*i) {
            *x = weg;
        }
        if let Some(u) = umgelegt.get_mut(*i) {
            *u = true;
        }
    }
    // Knotenpunkte: neue aus den Verzweigungen, alte nur, wo noch ein unveränderter Weg
    // durch sie läuft.
    let wege = &a.wege;
    let bleibt: Vec<bool> = a
        .abzweige
        .iter()
        .map(|z| {
            wege.iter().zip(&umgelegt).any(|(w, &u)| {
                !u && w
                    .iter()
                    .any(|p| (p.x - z.ort.x).abs() < 1e-6 && (p.y - z.ort.y).abs() < 1e-6)
            })
        })
        .collect();
    let mut es = bleibt.iter();
    a.abzweige.retain(|_| es.next().copied().unwrap_or(false));
    let linien: Vec<(usize, &super::frei::Gelegt)> =
        gelegt.iter().map(|(n, _, g)| (*n, g)).collect();
    for (netz, ort) in gitter.abzweige(&linien) {
        let uebergabe = gelegt.iter().any(|(n, u, _)| *n == netz && *u);
        a.abzweige.push(Knotenpunkt { ort, uebergabe });
    }
}

/// Ob die Seiten, an denen die Linien ansetzen, mit der Drehung aus dem Text wandern: bei
/// jedem Knoten außer einem Teil mit Symbol (dessen Plätze liegen nach der Drehung).
fn seiten_drehen(k: &Knoten) -> bool {
    let symbol = matches!(&k.form, Form::Teil(t) if t.symbol || t.tabelle);
    !symbol && k.drehung.is_some_and(|d| !d.ist_keine())
}

/// Der Stift `p` am Rand des Kastens `k`, nach `d` gedreht: Er wandert mit der Drehung auf
/// die neue Seite, ein Stift in der Mitte einer Seite bleibt in der Mitte.
fn drehe_stift(k: &Kasten, p: Wegpunkt, d: Drehung) -> Wegpunkt {
    let (hx, hy) = (k.breite / 2.0, k.hoehe / 2.0);
    let (cx, cy) = (k.x + hx, k.y + hy);
    // Auf die Einheitsseite bezogen, damit ein Viertel Dreh Breite und Höhe tauscht.
    let (ux, uy) = ((p.x - cx) / hx.max(1.0), (p.y - cy) / hy.max(1.0));
    let (rx, ry) = d.wende((ux, uy));
    if rx.abs() >= ry.abs() {
        Wegpunkt {
            x: cx + hx * rx.signum(),
            y: cy + hy * ry.clamp(-0.8, 0.8),
        }
    } else {
        Wegpunkt {
            x: cx + hx * rx.clamp(-0.8, 0.8),
            y: cy + hy * ry.signum(),
        }
    }
}

/// Ein Platz des Symbols im Kasten unter der Drehung `d`.
fn gedreht(kasten: &Kasten, ort: (i32, i32), d: Drehung) -> Platzlage {
    let gedreht = d.wende_feld(ort);
    let (x, y) = protokoll::symbolpunkt(kasten, gedreht);
    let (gx, gy) = gedreht;
    let waagrecht = gx.abs() >= gy.abs();
    Platzlage {
        x,
        y,
        links: waagrecht && gx < 0,
        senkrecht: !waagrecht,
    }
}

/// Ob sich zwei Kästen mit dem Abstand `luft` überdecken (0: berühren genügt nicht).
fn ueberdeckt(a: &Kasten, b: &Kasten, luft: f64) -> bool {
    a.x < b.x + b.breite + luft
        && b.x < a.x + a.breite + luft
        && a.y < b.y + b.hoehe + luft
        && b.y < a.y + a.hoehe + luft
}

/// Der nächste freie Rasterplatz für den Kasten `i`: Ringe von Rasterschritten um seinen
/// Platz, innen zuerst, in jedem Ring nach Abstand und dann nach Lage.
fn freier_platz(kaesten: &[Kasten], i: usize) -> Option<Kasten> {
    let k = *kaesten.get(i)?;
    let frei = |c: &Kasten| {
        kaesten
            .iter()
            .enumerate()
            .all(|(j, f)| j == i || !ueberdeckt(c, f, LUFT))
    };
    for r in 1..=RINGE {
        let mut zellen: Vec<(i32, i32)> = Vec::new();
        for dx in -r..=r {
            for dy in -r..=r {
                if dx.abs().max(dy.abs()) == r {
                    zellen.push((dx, dy));
                }
            }
        }
        zellen.sort_by_key(|&(dx, dy)| (dx * dx + dy * dy, dy, dx));
        for (dx, dy) in zellen {
            let c = Kasten {
                x: k.x + RASTER * f64::from(dx),
                y: k.y + RASTER * f64::from(dy),
                ..k
            };
            if c.x >= 0.0 && c.y >= 0.0 && frei(&c) {
                return Some(c);
            }
        }
    }
    None
}

/// Linienzug zwischen zwei Punkten, nur waagrecht und senkrecht, mit einem Knick in der
/// Mitte.
fn rechtwinklig(p0: Wegpunkt, p1: Wegpunkt) -> Vec<Wegpunkt> {
    if (p0.x - p1.x).abs() < 1e-6 || (p0.y - p1.y).abs() < 1e-6 {
        return vec![p0, p1];
    }
    let mx = (f64::midpoint(p0.x, p1.x) / RASTER).round() * RASTER;
    vec![
        p0,
        Wegpunkt { x: mx, y: p0.y },
        Wegpunkt { x: mx, y: p1.y },
        p1,
    ]
}
