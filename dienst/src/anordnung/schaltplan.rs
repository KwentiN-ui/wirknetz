//! Schaltpläne: Gruppen, in denen Teile über Plätze mit festem Ort im Symbol verbunden sind
//! (Anschlüsse eines Netzes aus Widerständen, Federn, Wärmeleitern …). Dort sagt der Ort
//! des Platzes, auf welcher Seite die Linie den Kasten verlässt; die Spalten folgen daraus
//! statt aus dem Abstand im Netz ([`super::spalten`]):
//!
//! - Zwei Plätze auf derselben Seite, die sich treffen, stehen in derselben Spalte: Ihr
//!   Netz läuft als Schiene im Kanal an dieser Seite (`r1.p` und `src.p` links).
//! - Ein rechter Platz an einem linken: Das Teil mit dem linken Platz steht mindestens eine
//!   Spalte weiter rechts. Längste Wege über diese Bedingungen geben die Spalten; Kreise
//!   werden in der Reihenfolge des Texts aufgebrochen.
//! - Was nicht über solche Plätze hängt (Blöcke, Größen, Teile ohne Symbol), steht neben
//!   seinem ersten Nachbarn, zur Seite seines Platzes.
//!
//! Eine Verbindung über mehr als einen Kanal bekommt in jeder Spalte dazwischen einen
//! unsichtbaren Hilfsknoten; ihr Linienzug wird am Ende aus den Stücken zusammengesetzt.
//! So läuft auch eine Quelle, die über mehrere Teile hinweg an die Masse geht, rechtwinklig
//! und nie durch einen Kasten.

use std::collections::{BTreeSet, HashMap, VecDeque};

use super::{Anordnung, Ende, Form, Kante, Knoten, Seite, spalten};

/// Bis zu so vielen Bedingungen je Gruppe wird vor jeder Klasse und Bedingung geprüft, ob
/// sie einen Kreis schließt (sonst bricht erst die Tiefensuche Kreise auf).
const PRUEFEN_BIS: usize = 3000;

/// Die erweiterte Lage: Elemente und Verbindungen mit Hilfsknoten, Bänder mit Spalten.
pub(super) struct Plan {
    pub(super) knoten: Vec<Knoten>,
    pub(super) kanten: Vec<Kante>,
    pub(super) baender: Vec<Vec<Vec<usize>>>,
    /// Je ursprüngliche Verbindung die Nummern ihrer Stücke in `kanten`, von `a` nach `b`.
    ketten: Vec<Vec<usize>>,
    /// Je Element (mit Hilfsknoten), ob es in einer Schaltplangruppe steht.
    pub(super) dicht: Vec<bool>,
    /// Zahl der ursprünglichen Elemente (die Hilfsknoten folgen danach).
    zahl: usize,
}

/// Seite eines Endes, wenn das Symbol sie vorgibt (wie in [`super::hoehen`]).
fn seite(knoten: &[Knoten], e: Ende) -> Option<Seite> {
    let p = e.platz?;
    let Form::Teil(t) = &knoten.get(e.knoten)?.form else {
        return None;
    };
    let (x, _) = t.plaetze.get(p)?.symbolort?;
    Some(if x <= 0 { Seite::Links } else { Seite::Rechts })
}

/// Plant die Gruppen um, in denen Plätze mit fester Seite verbunden sind; `None`, wenn es
/// keine solche Gruppe gibt (dann gilt die Anordnung nach dem Abstand unverändert).
#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "Spalten, Ketten und Bänder hängen an denselben Nummern; Kanten a/b, Spalten c"
)]
pub(super) fn plane(
    knoten: &[Knoten],
    kanten: &[Kante],
    gruppen: &[Vec<Vec<usize>>],
) -> Option<Plan> {
    let n = knoten.len();
    let mut gruppe_von = vec![usize::MAX; n];
    for (g, spalten) in gruppen.iter().enumerate() {
        for &u in spalten.iter().flatten() {
            if let Some(x) = gruppe_von.get_mut(u) {
                *x = g;
            }
        }
    }
    let mut schalt = vec![false; gruppen.len()];
    for k in kanten {
        if k.a.knoten != k.b.knoten
            && gruppe(&gruppe_von, k.a.knoten) == gruppe(&gruppe_von, k.b.knoten)
            && seite(knoten, k.a).is_some()
            && seite(knoten, k.b).is_some()
            && let Some(s) = schalt.get_mut(gruppe(&gruppe_von, k.a.knoten))
        {
            *s = true;
        }
    }
    if !schalt.iter().any(|s| *s) {
        return None;
    }
    // Spalten der Elemente in Schaltplangruppen.
    let mut spalte: Vec<usize> = vec![usize::MAX; n];
    for (g, spalten) in gruppen.iter().enumerate() {
        if !schalt.get(g).copied().unwrap_or(false) {
            continue;
        }
        let mut glieder: Vec<usize> = spalten.iter().flatten().copied().collect();
        glieder.sort_unstable();
        for (u, c) in spalten_der_gruppe(knoten, kanten, &glieder, &gruppe_von, g) {
            if let Some(x) = spalte.get_mut(u) {
                *x = c;
            }
        }
    }
    // Verbindungen über mehrere Kanäle: Ketten über Hilfsknoten.
    let mut neu_knoten = knoten.to_vec();
    let mut neu_kanten: Vec<Kante> = Vec::with_capacity(kanten.len());
    let mut ketten: Vec<Vec<usize>> = Vec::with_capacity(kanten.len());
    for k in kanten {
        let (a, b) = (k.a.knoten, k.b.knoten);
        let g = gruppe(&gruppe_von, a);
        let ca = spalte.get(a).copied().unwrap_or(usize::MAX);
        let cb = spalte.get(b).copied().unwrap_or(usize::MAX);
        if a == b || g != gruppe(&gruppe_von, b) || ca == usize::MAX || cb == usize::MAX {
            ketten.push(vec![neu_kanten.len()]);
            neu_kanten.push(*k);
            continue;
        }
        let sa = seite(knoten, k.a).unwrap_or_else(|| richtung(ca, cb, seite(knoten, k.b)));
        let sb = seite(knoten, k.b).unwrap_or_else(|| richtung(cb, ca, seite(knoten, k.a)));
        let ka = ca + usize::from(sa == Seite::Rechts);
        let kb = cb + usize::from(sb == Seite::Rechts);
        let zwischen: Vec<usize> = if ka < kb {
            (ka..kb).collect()
        } else {
            (kb..ka).rev().collect()
        };
        let mut enden = vec![k.a];
        for c in zwischen {
            let d = neu_knoten.len();
            neu_knoten.push(Knoten {
                breite: 0.0,
                hoehe: 0.0,
                form: Form::Kasten,
                platz: None,
                drehung: None,
            });
            spalte.push(c);
            gruppe_von.push(g);
            enden.push(Ende {
                knoten: d,
                platz: None,
                geteilt: false,
            });
        }
        enden.push(k.b);
        let mut kette = Vec::with_capacity(enden.len() - 1);
        for paar in enden.windows(2) {
            if let [x, y] = paar {
                kette.push(neu_kanten.len());
                neu_kanten.push(Kante {
                    a: *x,
                    b: *y,
                    uebergabe: k.uebergabe,
                });
            }
        }
        ketten.push(kette);
    }
    // Nachbarn im erweiterten Netz, für die Reihenfolge in den Spalten.
    let mut nachbarn: Vec<Vec<usize>> = vec![Vec::new(); neu_knoten.len()];
    for k in &neu_kanten {
        let (a, b) = (k.a.knoten, k.b.knoten);
        if a == b {
            continue;
        }
        if let Some(l) = nachbarn.get_mut(a) {
            l.push(b);
        }
        if let Some(l) = nachbarn.get_mut(b) {
            l.push(a);
        }
    }
    for l in &mut nachbarn {
        l.sort_unstable();
        l.dedup();
    }
    // Lange Verbindungen laufen außen: Ihre Enden und Hilfsknoten stehen bei Gleichstand
    // unten in der Spalte (die Quelle unter dem Widerstand, der zur Last führt).
    let mut aussen = vec![false; neu_knoten.len()];
    for kette in ketten.iter().filter(|k| k.len() > 1) {
        for k in kette.iter().filter_map(|&i| neu_kanten.get(i)) {
            for u in [k.a.knoten, k.b.knoten] {
                if let Some(x) = aussen.get_mut(u) {
                    *x = true;
                }
            }
        }
    }
    let mut baender = Vec::with_capacity(gruppen.len());
    for (g, alt) in gruppen.iter().enumerate() {
        if !schalt.get(g).copied().unwrap_or(false) {
            baender.push(alt.clone());
            continue;
        }
        let mut spalten: Vec<Vec<usize>> = Vec::new();
        for (u, &c) in spalte.iter().enumerate() {
            if gruppe_von.get(u) != Some(&g) || c == usize::MAX {
                continue;
            }
            if spalten.len() <= c {
                spalten.resize_with(c + 1, Vec::new);
            }
            if let Some(s) = spalten.get_mut(c) {
                s.push(u);
            }
        }
        spalten::ordne_spalten(&mut spalten, &nachbarn, &aussen);
        baender.push(spalten);
    }
    let dicht = gruppe_von
        .iter()
        .map(|&g| schalt.get(g).copied().unwrap_or(false))
        .collect();
    Some(Plan {
        dicht,
        knoten: neu_knoten,
        kanten: neu_kanten,
        baender,
        ketten,
        zahl: n,
    })
}

fn gruppe(gruppe_von: &[usize], u: usize) -> usize {
    gruppe_von.get(u).copied().unwrap_or(usize::MAX)
}

/// Seite eines freien Endes in Spalte `eigen`: zum anderen Ende; in derselben Spalte die
/// Seite des anderen Endes, sonst rechts (wie in [`super::hoehen`]).
fn richtung(eigen: usize, ander: usize, ander_seite: Option<Seite>) -> Seite {
    match ander.cmp(&eigen) {
        std::cmp::Ordering::Greater => Seite::Rechts,
        std::cmp::Ordering::Less => Seite::Links,
        std::cmp::Ordering::Equal => ander_seite.unwrap_or(Seite::Rechts),
    }
}

impl Plan {
    /// Die Anordnung der ursprünglichen Elemente und Verbindungen: Linienzüge der Ketten
    /// zusammengesetzt, Hilfsknoten weggelassen.
    pub(super) fn zurueck(&self, mut a: Anordnung) -> Anordnung {
        let wege = self
            .ketten
            .iter()
            .map(|kette| {
                let punkte: Vec<(f64, f64)> = kette
                    .iter()
                    .filter_map(|&i| a.wege.get(i))
                    .flatten()
                    .map(|w| (w.x, w.y))
                    .collect();
                super::kanal::glaette(&punkte)
            })
            .collect();
        a.wege = wege;
        a.kaesten.truncate(self.zahl);
        a.plaetze.truncate(self.zahl);
        a.drehungen.truncate(self.zahl);
        a
    }
}

/// Ein Nachbar: Nummer, Seite des eigenen und des fremden Endes.
type Nachbar = (usize, Option<Seite>, Option<Seite>);

/// Spalten der Elemente einer Schaltplangruppe (`glieder` aufsteigend), beginnend bei 0.
#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "Klassen, Bedingungen, Kreise und Versatz hängen an denselben Nummern"
)]
fn spalten_der_gruppe(
    knoten: &[Knoten],
    kanten: &[Kante],
    glieder: &[usize],
    gruppe_von: &[usize],
    g: usize,
) -> Vec<(usize, usize)> {
    let m = glieder.len();
    let nr: HashMap<usize, usize> = glieder.iter().enumerate().map(|(i, &u)| (u, i)).collect();
    let in_gruppe = |k: &Kante| {
        k.a.knoten != k.b.knoten
            && gruppe_von.get(k.a.knoten) == Some(&g)
            && gruppe_von.get(k.b.knoten) == Some(&g)
    };
    // Je Element seine Nachbarn mit der Seite des eigenen und des fremden Endes; die
    // Bedingungen (`links` vor `rechts`) und die Paare gleicher Seite.
    let mut nachbarn: Vec<Vec<Nachbar>> = vec![Vec::new(); m];
    let mut bedingungen: Vec<(usize, usize)> = Vec::new();
    let mut gleich: Vec<(usize, usize)> = Vec::new();
    for k in kanten.iter().filter(|k| in_gruppe(k)) {
        let (Some(&a), Some(&b)) = (nr.get(&k.a.knoten), nr.get(&k.b.knoten)) else {
            continue;
        };
        let (sa, sb) = (seite(knoten, k.a), seite(knoten, k.b));
        if let Some(l) = nachbarn.get_mut(a) {
            l.push((b, sa, sb));
        }
        if let Some(l) = nachbarn.get_mut(b) {
            l.push((a, sb, sa));
        }
        match (sa, sb) {
            (Some(x), Some(y)) if x == y => gleich.push((a, b)),
            (Some(Seite::Rechts), Some(Seite::Links)) => bedingungen.push((a, b)),
            (Some(Seite::Links), Some(Seite::Rechts)) => bedingungen.push((b, a)),
            _ => {}
        }
    }
    // Erst die Bedingungen (ohne Kreis), dann die Klassen: Zwei Plätze gleicher Seite
    // stehen in einer Spalte, wenn keine Bedingung sie hintereinander stellt (in einem Ring
    // aus Widerständen kann nicht alles in einer Spalte stehen).
    let pruefen = bedingungen.len() + gleich.len() <= PRUEFEN_BIS;
    let mut eltern: Vec<usize> = (0..m).collect();
    let mut mitglieder: Vec<Vec<usize>> = (0..m).map(|i| vec![i]).collect();
    let mut nach: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); m];
    for &(l, r) in &bedingungen {
        if l != r
            && !(pruefen && erreicht(r, l, &mut eltern, &mitglieder, &nach))
            && let Some(x) = nach.get_mut(l)
        {
            x.insert(r);
        }
    }
    for &(x, y) in &gleich {
        let (wx, wy) = (wurzel(&mut eltern, x), wurzel(&mut eltern, y));
        if wx == wy
            || (pruefen
                && (erreicht(x, y, &mut eltern, &mitglieder, &nach)
                    || erreicht(y, x, &mut eltern, &mitglieder, &nach)))
        {
            continue;
        }
        vereinige(&mut eltern, x, y);
        let (klein, gross) = (wx.min(wy), wx.max(wy));
        let weg = mitglieder
            .get_mut(gross)
            .map(std::mem::take)
            .unwrap_or_default();
        if let Some(l) = mitglieder.get_mut(klein) {
            l.extend(weg);
        }
    }
    let klasse: Vec<usize> = (0..m).map(|i| wurzel(&mut eltern, i)).collect();
    let kl = |i: usize| klasse.get(i).copied().unwrap_or(i);
    // Bedingungen zwischen Klassen.
    let mut nach_klasse: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); m];
    for (l, rs) in nach.iter().enumerate() {
        for &r in rs {
            if kl(l) != kl(r)
                && let Some(x) = nach_klasse.get_mut(kl(l))
            {
                x.insert(kl(r));
            }
        }
    }
    let nach = nach_klasse;
    // Kreise aufbrechen: Tiefensuche in der Reihenfolge des Texts; Kanten zurück auf den
    // Stapel fallen weg. Die Nachordnung rückwärts ist eine topologische Ordnung.
    let mut zustand = vec![0_u8; m];
    let mut behalten: Vec<Vec<usize>> = vec![Vec::new(); m];
    let mut nachordnung: Vec<usize> = Vec::with_capacity(m);
    for start in 0..m {
        if kl(start) != start || zustand.get(start).copied().unwrap_or(2) != 0 {
            continue;
        }
        let mut stapel: Vec<(usize, Vec<usize>)> = vec![(
            start,
            nach.get(start)
                .map_or_else(Vec::new, |s| s.iter().rev().copied().collect()),
        )];
        if let Some(z) = zustand.get_mut(start) {
            *z = 1;
        }
        while let Some((u, offen)) = stapel.last_mut() {
            let u = *u;
            if let Some(v) = offen.pop() {
                match zustand.get(v).copied().unwrap_or(2) {
                    0 => {
                        if let Some(b) = behalten.get_mut(u) {
                            b.push(v);
                        }
                        if let Some(z) = zustand.get_mut(v) {
                            *z = 1;
                        }
                        let weiter = nach
                            .get(v)
                            .map_or_else(Vec::new, |s| s.iter().rev().copied().collect());
                        stapel.push((v, weiter));
                    }
                    2 => {
                        if let Some(b) = behalten.get_mut(u) {
                            b.push(v);
                        }
                    }
                    _ => {}
                }
            } else {
                if let Some(z) = zustand.get_mut(u) {
                    *z = 2;
                }
                nachordnung.push(u);
                stapel.pop();
            }
        }
    }
    let ordnung: Vec<usize> = nachordnung.into_iter().rev().collect();
    let mut vor: Vec<Vec<usize>> = vec![Vec::new(); m];
    for (u, l) in behalten.iter().enumerate() {
        for &v in l {
            if let Some(x) = vor.get_mut(v) {
                x.push(u);
            }
        }
    }
    // Längste Wege von links; Klassen ohne Vorgänger rücken an ihre Nachfolger heran.
    let mut rel: Vec<i64> = vec![0; m];
    for &u in &ordnung {
        let c = vor.get(u).map_or(0, |l| {
            l.iter()
                .map(|&p| rel.get(p).copied().unwrap_or(0) + 1)
                .max()
                .unwrap_or(0)
        });
        if let Some(x) = rel.get_mut(u) {
            *x = c;
        }
    }
    for &u in ordnung.iter().rev() {
        if vor.get(u).is_some_and(Vec::is_empty)
            && let Some(c) = behalten
                .get(u)
                .and_then(|l| l.iter().map(|&s| rel.get(s).copied().unwrap_or(0)).min())
            && let Some(x) = rel.get_mut(u)
        {
            *x = c - 1;
        }
    }
    // Zusammenhängende Stücke der Bedingungen: Jedes bekommt einen Versatz, so dass seine
    // Elemente neben ihren ersten Nachbarn außerhalb stehen.
    let mut stueck_eltern: Vec<usize> = (0..m).collect();
    for i in 0..m {
        vereinige(&mut stueck_eltern, i, kl(i));
    }
    for (u, l) in behalten.iter().enumerate() {
        for &v in l {
            vereinige(&mut stueck_eltern, u, v);
        }
    }
    let stueck: Vec<usize> = (0..m).map(|i| wurzel(&mut stueck_eltern, i)).collect();
    let st = |i: usize| stueck.get(i).copied().unwrap_or(i);
    let relativ = |i: usize| rel.get(kl(i)).copied().unwrap_or(0);
    let mut glieder_von: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..m {
        glieder_von.entry(st(i)).or_default().push(i);
    }
    let mut versatz: Vec<Option<i64>> = vec![None; m];
    let mut spalte: Vec<i64> = vec![0; m];
    for anfang in 0..m {
        if versatz.get(st(anfang)).copied().flatten().is_some() {
            continue;
        }
        if let Some(x) = versatz.get_mut(st(anfang)) {
            *x = Some(0);
        }
        let mut schlange = VecDeque::from([st(anfang)]);
        while let Some(s) = schlange.pop_front() {
            let v0 = versatz.get(s).copied().flatten().unwrap_or(0);
            for &u in glieder_von.get(&s).map_or(&[][..], Vec::as_slice) {
                let cu = v0 + relativ(u);
                if let Some(x) = spalte.get_mut(u) {
                    *x = cu;
                }
                for &(v, su, sv) in nachbarn.get(u).map_or(&[][..], Vec::as_slice) {
                    if versatz.get(st(v)).copied().flatten().is_some() {
                        continue;
                    }
                    let schritt = match (su, sv) {
                        (Some(Seite::Links), _) | (None, Some(Seite::Rechts)) => -1,
                        _ => 1,
                    };
                    if let Some(x) = versatz.get_mut(st(v)) {
                        *x = Some(cu + schritt - relativ(v));
                    }
                    schlange.push_back(st(v));
                }
            }
        }
    }
    let kleinste = spalte.iter().copied().min().unwrap_or(0);
    glieder
        .iter()
        .zip(&spalte)
        .map(|(&u, &c)| (u, usize::try_from(c - kleinste).unwrap_or(0)))
        .collect()
}

/// Ob die Klasse von `ziel` über Bedingungen von der Klasse von `von` aus erreichbar ist
/// (Bedingungen zwischen Elementen, Klassen mit ihren Mitgliedern).
fn erreicht(
    von: usize,
    ziel: usize,
    eltern: &mut [usize],
    mitglieder: &[Vec<usize>],
    nach: &[BTreeSet<usize>],
) -> bool {
    let ziel = wurzel(eltern, ziel);
    let start = wurzel(eltern, von);
    if start == ziel {
        return true;
    }
    let mut gesehen: BTreeSet<usize> = BTreeSet::from([start]);
    let mut schlange = VecDeque::from([start]);
    while let Some(k) = schlange.pop_front() {
        for &u in mitglieder.get(k).map_or(&[][..], Vec::as_slice) {
            for &v in nach.get(u).into_iter().flatten() {
                let w = wurzel(eltern, v);
                if w == ziel {
                    return true;
                }
                if gesehen.insert(w) {
                    schlange.push_back(w);
                }
            }
        }
    }
    false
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

/// Vereinigt die Klassen von `a` und `b`; Wurzel ist die kleinere Nummer.
fn vereinige(eltern: &mut [usize], a: usize, b: usize) {
    let (x, y) = (wurzel(eltern, a), wurzel(eltern, b));
    if x != y {
        let (klein, gross) = (x.min(y), x.max(y));
        if let Some(e) = eltern.get_mut(gross) {
            *e = klein;
        }
    }
}
