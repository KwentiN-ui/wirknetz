//! Stifte und Höhen: Jedes Ende einer Verbindung bekommt einen Stift am Rand seines
//! Kastens, und jeder Kasten rückt auf die mittlere Höhe der Stifte, mit denen er verbunden
//! ist (in der Reihenfolge seiner Spalte, ohne Überdeckung, kleinste Quadrate).

use std::collections::HashMap;

use protokoll::{Kasten, Platzlage, TEIL_ANSCHLUSS, TEIL_KOPF};

use super::{
    BANDABSTAND, BLOCK_STIFTABSTAND, Form, Kante, Knoten, RAND, Seite, Teilform, ZEILENABSTAND,
    to_f64,
};

/// Durchgänge des Ausrichtens (je einer von links und einer von rechts zählt einzeln).
const DURCHGAENGE: usize = 32;
/// In so vielen letzten Durchgängen bleibt die Reihenfolge in den Spalten.
const UMORDNEN_BIS_VOR_ENDE: usize = 32;
/// Abstand der Stifte eines Blocks von seiner Ober- und Unterkante.
const BLOCK_RAND: f64 = 8.0;
/// Gewicht, mit dem das erste Element einer Gruppe an seiner Höhe hängt.
const ANKER: f64 = 2.0;
/// Gewicht, mit dem ein Kasten im Schaltplan an seinen Vorgänger in der Spalte rückt.
const DICHT: f64 = 0.25;
/// Linien mit kleinerem Knick werden gerade gezogen.
const GERADE_BIS: f64 = 12.0;

/// Wo ein Stift sitzt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stiftart {
    /// Am Rand eines Kastens (Größe, Auswahl, Werkzeug, Teil ohne Platz).
    Kasten,
    /// Am Rand der Form eines Blocks.
    Block,
    /// An einem Platz eines Teils.
    Platz(usize),
    /// Am Rand der Spalte in der Lücke über dem Kasten: Hier quert eine Linie die Spalte,
    /// wenn ein Platz auf der falschen Seite seines Teils sitzt.
    Luecke,
}

/// Ein Anschlusspunkt.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stift {
    pub(super) knoten: usize,
    pub(super) seite: Seite,
    pub(super) art: Stiftart,
    /// Höhe über der Oberkante des Kastens.
    pub(super) dy: f64,
}

/// Elemente in Bändern und Spalten, ihre Stifte und Höhen.
pub(super) struct Lage<'a> {
    pub(super) knoten: &'a [Knoten],
    /// Je Band die Spalten mit ihren Elementen von oben nach unten.
    pub(super) baender: Vec<Vec<Vec<usize>>>,
    /// Je Element Band und Spalte (`usize::MAX` ohne Band).
    pub(super) band: Vec<usize>,
    pub(super) spalte: Vec<usize>,
    /// Je Element die Höhe seines Kastens (Blöcke und Teile wachsen mit ihren Stiften).
    pub(super) hoehe: Vec<f64>,
    /// Je Element die Oberkante.
    pub(super) y: Vec<f64>,
    /// Je Band die Oberkante und die Unterkante.
    pub(super) band_y: Vec<(f64, f64)>,
    pub(super) stifte: Vec<Stift>,
    /// Je Verbindung ihre Abschnitte von `a` nach `b`: Paare von Stiften im selben Kanal.
    pub(super) abschnitte: Vec<Vec<(usize, usize)>>,
    /// Je Element und Platz die Seite.
    platz_seite: Vec<Vec<Seite>>,
    /// Je Element und Platz die Höhe über der Oberkante und der Ort, wenn das Symbol ihn
    /// vorgibt.
    platz_dy: Vec<Vec<f64>>,
    /// Stifte je Element und Seite (ohne Plätze und Lücken).
    je_seite: Vec<((usize, Seite), Vec<usize>)>,
    /// Je Stift die Stifte am anderen Ende seiner Abschnitte.
    gegenueber: Vec<Vec<usize>>,
    /// Je Element seine Stifte (ohne Lücken).
    stifte_von: Vec<Vec<usize>>,
    /// Stelle in `je_seite` je Element und Seite.
    seite_nr: HashMap<(usize, Seite), usize>,
    /// Je Element, ob es im Schaltplan steht ([`super::schaltplan`]) und dicht an seinen
    /// Vorgänger in der Spalte rückt.
    pub(super) dicht: Vec<bool>,
}

impl<'a> Lage<'a> {
    #[expect(
        clippy::too_many_lines,
        reason = "Seiten der Plätze, Stifte und Verzeichnisse hängen an denselben Nummern"
    )]
    pub(super) fn neu(knoten: &'a [Knoten], kanten: &[Kante], baender: &[Vec<Vec<usize>>]) -> Self {
        let n = knoten.len();
        let mut band = vec![usize::MAX; n];
        let mut spalte = vec![0; n];
        for (b, spalten) in baender.iter().enumerate() {
            for (s, liste) in spalten.iter().enumerate() {
                for &u in liste {
                    if let Some(x) = band.get_mut(u) {
                        *x = b;
                    }
                    if let Some(x) = spalte.get_mut(u) {
                        *x = s;
                    }
                }
            }
        }
        let hol = |v: &[usize], i: usize| v.get(i).copied().unwrap_or(usize::MAX);
        // Seiten der Plätze: fest im Symbol, sonst die Seite der meisten Ziele.
        let mut stimmen: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
        for k in kanten {
            for (e, o) in [(k.a, k.b), (k.b, k.a)] {
                let (Some(p), se, so) = (e.platz, hol(&spalte, e.knoten), hol(&spalte, o.knoten))
                else {
                    continue;
                };
                if hol(&band, e.knoten) != hol(&band, o.knoten) || se == so {
                    continue;
                }
                let s = stimmen.entry((e.knoten, p)).or_default();
                if so < se {
                    s.0 += 1;
                } else {
                    s.1 += 1;
                }
            }
        }
        let mut platz_seite: Vec<Vec<Seite>> = knoten
            .iter()
            .enumerate()
            .map(|(i, k)| match &k.form {
                Form::Teil(t) => {
                    let mut seiten: Vec<Option<Seite>> = t
                        .plaetze
                        .iter()
                        .enumerate()
                        .map(|(p, pf)| match pf.symbolort {
                            // Ein Platz in der Mitte (oben oder unten am Symbol) gehört keiner
                            // Seite: Er nimmt wie ein Platz ohne Ort die Seite seiner Linien.
                            Some((x, _)) if x != 0 => {
                                Some(if x < 0 { Seite::Links } else { Seite::Rechts })
                            }
                            _ => stimmen
                                .get(&(i, p))
                                .map(|&(l, r)| if l > r { Seite::Links } else { Seite::Rechts }),
                        })
                        .collect();
                    // Plätze ohne Linie zur Nachbarspalte: auf die Seite mit weniger Plätzen.
                    for p in 0..seiten.len() {
                        if seiten.get(p).is_some_and(Option::is_none) {
                            let links = seiten.iter().filter(|s| **s == Some(Seite::Links)).count();
                            let rechts =
                                seiten.iter().filter(|s| **s == Some(Seite::Rechts)).count();
                            if let Some(s) = seiten.get_mut(p) {
                                *s = Some(if links < rechts {
                                    Seite::Links
                                } else {
                                    Seite::Rechts
                                });
                            }
                        }
                    }
                    seiten
                        .into_iter()
                        .map(|s| s.unwrap_or(Seite::Rechts))
                        .collect()
                }
                _ => Vec::new(),
            })
            .collect();
        let platz_dy: Vec<Vec<f64>> = platz_seite.iter().map(|s| vec![0.0; s.len()]).collect();
        let mut lage = Lage {
            knoten,
            baender: baender.to_vec(),
            band,
            spalte,
            hoehe: knoten.iter().map(|k| k.hoehe).collect(),
            y: vec![0.0; n],
            band_y: Vec::new(),
            stifte: Vec::new(),
            abschnitte: Vec::with_capacity(kanten.len()),
            platz_seite: Vec::new(),
            platz_dy,
            je_seite: Vec::new(),
            gegenueber: Vec::new(),
            stifte_von: vec![Vec::new(); n],
            seite_nr: HashMap::new(),
            dicht: vec![false; n],
        };
        let mut geteilt: HashMap<(usize, Seite, Option<usize>), usize> = HashMap::new();
        for k in kanten {
            let abschnitte = lage.verbinde(k, &mut platz_seite, &mut geteilt);
            lage.abschnitte.push(abschnitte);
        }
        lage.platz_seite = platz_seite;
        // Stifte je Seite und die Gegenüber.
        let mut je: HashMap<(usize, Seite), usize> = HashMap::new();
        for (nr, s) in lage.stifte.iter().enumerate() {
            if matches!(s.art, Stiftart::Kasten | Stiftart::Block) {
                let stelle = *je.entry((s.knoten, s.seite)).or_insert_with(|| {
                    lage.je_seite.push(((s.knoten, s.seite), Vec::new()));
                    lage.je_seite.len() - 1
                });
                if let Some((_, l)) = lage.je_seite.get_mut(stelle) {
                    l.push(nr);
                }
            }
        }
        lage.seite_nr = je;
        for (nr, s) in lage.stifte.iter().enumerate() {
            if s.art != Stiftart::Luecke
                && let Some(l) = lage.stifte_von.get_mut(s.knoten)
            {
                l.push(nr);
            }
        }
        lage.gegenueber = vec![Vec::new(); lage.stifte.len()];
        for abschnitte in &lage.abschnitte {
            for &(p, q) in abschnitte {
                if let Some(l) = lage.gegenueber.get_mut(p) {
                    l.push(q);
                }
                if let Some(l) = lage.gegenueber.get_mut(q) {
                    l.push(p);
                }
            }
        }
        lage.setze_hoehen();
        lage
    }

    /// Die Stifte einer Verbindung, als Abschnitte je Kanal.
    fn verbinde(
        &mut self,
        k: &Kante,
        platz_seite: &mut [Vec<Seite>],
        geteilt: &mut HashMap<(usize, Seite, Option<usize>), usize>,
    ) -> Vec<(usize, usize)> {
        let (a, b) = (k.a, k.b);
        let band = |u: usize| self.band.get(u).copied().unwrap_or(usize::MAX);
        let spalte = |u: usize| self.spalte.get(u).copied().unwrap_or(0);
        if a.knoten == b.knoten || band(a.knoten) == usize::MAX || band(a.knoten) != band(b.knoten)
        {
            return Vec::new();
        }
        let (sa, sb) = (spalte(a.knoten), spalte(b.knoten));
        if sa.abs_diff(sb) > 1 {
            return Vec::new();
        }
        let seite_des_platzes = |e: super::Ende| {
            e.platz
                .and_then(|p| platz_seite.get(e.knoten).and_then(|s| s.get(p)).copied())
        };
        // Die gewünschten Seiten: zum anderen Ende; in derselben Spalte die Seite eines
        // Platzes, sonst rechts.
        let (wa, wb) = match sa.cmp(&sb) {
            std::cmp::Ordering::Less => (Seite::Rechts, Seite::Links),
            std::cmp::Ordering::Greater => (Seite::Links, Seite::Rechts),
            std::cmp::Ordering::Equal => {
                let s = seite_des_platzes(a)
                    .or(seite_des_platzes(b))
                    .unwrap_or(Seite::Rechts);
                (s, s)
            }
        };
        let ist_a = seite_des_platzes(a).is_some_and(|s| s != wa);
        let ist_b = seite_des_platzes(b).is_some_and(|s| s != wb);
        if ist_a {
            // Der Platz von `a` sitzt auf der anderen Seite: über die Lücke über `a`.
            let s = seite_des_platzes(a).unwrap_or(wa);
            let pa = self.stift(a, s, geteilt);
            let v1 = self.luecke(a.knoten, s);
            let v2 = self.luecke(a.knoten, wa);
            let pb = self.stift(b, wb, geteilt);
            vec![(pa, v1), (v2, pb)]
        } else if ist_b {
            let s = seite_des_platzes(b).unwrap_or(wb);
            let pa = self.stift(a, wa, geteilt);
            let v2 = self.luecke(b.knoten, wb);
            let v1 = self.luecke(b.knoten, s);
            let pb = self.stift(b, s, geteilt);
            vec![(pa, v2), (v1, pb)]
        } else {
            let pa = self.stift(a, wa, geteilt);
            let pb = self.stift(b, wb, geteilt);
            vec![(pa, pb)]
        }
    }

    fn stift(
        &mut self,
        e: super::Ende,
        seite: Seite,
        geteilt: &mut HashMap<(usize, Seite, Option<usize>), usize>,
    ) -> usize {
        let art = match (e.platz, self.knoten.get(e.knoten).map(|k| &k.form)) {
            (Some(p), Some(Form::Teil(_))) => Stiftart::Platz(p),
            (_, Some(Form::Block)) => Stiftart::Block,
            _ => Stiftart::Kasten,
        };
        let schluessel = match art {
            Stiftart::Platz(p) => Some((e.knoten, Seite::Links, Some(p))),
            _ if e.geteilt => Some((e.knoten, seite, None)),
            _ => None,
        };
        if let Some(s) = schluessel
            && let Some(&nr) = geteilt.get(&s)
        {
            return nr;
        }
        self.stifte.push(Stift {
            knoten: e.knoten,
            seite,
            art,
            dy: 0.0,
        });
        let nr = self.stifte.len() - 1;
        if let Some(s) = schluessel {
            geteilt.insert(s, nr);
        }
        nr
    }

    fn luecke(&mut self, knoten: usize, seite: Seite) -> usize {
        self.stifte.push(Stift {
            knoten,
            seite,
            art: Stiftart::Luecke,
            dy: -ZEILENABSTAND / 2.0,
        });
        self.stifte.len() - 1
    }

    /// Blöcke werden so hoch, wie ihre Stifte brauchen, Teile ohne Symbol so hoch, wie ihre
    /// Reihen brauchen.
    fn setze_hoehen(&mut self) {
        for ((u, _), stifte) in &self.je_seite {
            if matches!(self.knoten.get(*u).map(|k| &k.form), Some(Form::Block))
                && let Some(h) = self.hoehe.get_mut(*u)
            {
                let noetig = 2.0 * BLOCK_RAND + BLOCK_STIFTABSTAND * to_f64(stifte.len() - 1);
                *h = h.max(noetig);
            }
        }
        for (u, k) in self.knoten.iter().enumerate() {
            let Form::Teil(t) = &k.form else {
                continue;
            };
            if t.symbol || t.tabelle {
                continue;
            }
            let seiten = self.platz_seite.get(u).map_or(&[][..], Vec::as_slice);
            let links = seiten.iter().filter(|s| **s == Seite::Links).count();
            let reihen = links.max(seiten.len() - links);
            if let Some(h) = self.hoehe.get_mut(u) {
                *h = h.max(TEIL_KOPF + to_f64(reihen) * TEIL_ANSCHLUSS + 6.0);
            }
        }
    }

    fn y_von(&self, u: usize) -> f64 {
        self.y.get(u).copied().unwrap_or(0.0)
    }

    fn h_von(&self, u: usize) -> f64 {
        self.hoehe.get(u).copied().unwrap_or(0.0)
    }

    /// Höhe des Stifts in der Lage.
    pub(super) fn stift_y(&self, p: usize) -> f64 {
        self.stifte
            .get(p)
            .map_or(0.0, |s| self.y_von(s.knoten) + s.dy)
    }

    /// Mittlere Höhe der Stifte gegenüber; ohne Gegenüber `None`.
    fn ziel_y(&self, p: usize) -> Option<f64> {
        let l = self.gegenueber.get(p)?;
        if l.is_empty() {
            return None;
        }
        Some(l.iter().map(|&q| self.stift_y(q)).sum::<f64>() / to_f64(l.len()))
    }

    /// Setzt die Höhe jedes Stifts in seinem Kasten: je Seite in der Reihenfolge der Höhe
    /// des anderen Endes.
    fn setze_stifte(&mut self) {
        let mut neu: Vec<(usize, f64)> = Vec::new();
        for ((u, _), stifte) in &self.je_seite {
            let mut liste: Vec<(f64, usize)> = stifte
                .iter()
                .map(|&p| (self.ziel_y(p).unwrap_or(0.0), p))
                .collect();
            liste.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let h = self.h_von(*u);
            let block = matches!(self.knoten.get(*u).map(|k| &k.form), Some(Form::Block));
            let teil = matches!(self.knoten.get(*u).map(|k| &k.form), Some(Form::Teil(_)));
            let m = to_f64(liste.len());
            for (i, (_, p)) in liste.iter().enumerate() {
                let dy = if teil {
                    TEIL_KOPF / 2.0
                } else if block {
                    BLOCK_RAND + (h - 2.0 * BLOCK_RAND) * (to_f64(i) + 1.0) / (m + 1.0)
                } else {
                    h * (to_f64(i) + 1.0) / (m + 1.0)
                };
                neu.push((*p, dy));
            }
        }
        // Plätze der Teile.
        let mut platz_neu: Vec<(usize, Vec<f64>)> = Vec::new();
        for (u, k) in self.knoten.iter().enumerate() {
            let Form::Teil(t) = &k.form else {
                continue;
            };
            let seiten = self.platz_seite.get(u).map_or(&[][..], Vec::as_slice);
            // Ziel je Platz: mittlere Höhe der Stifte gegenüber.
            let mut ziel: Vec<Option<f64>> = vec![None; t.plaetze.len()];
            for &nr in self.stifte_von.get(u).map_or(&[][..], Vec::as_slice) {
                if let Some(s) = self.stifte.get(nr)
                    && let Stiftart::Platz(p) = s.art
                    && let Some(z) = ziel.get_mut(p)
                {
                    *z = self.ziel_y(nr);
                }
            }
            platz_neu.push((u, platz_hoehen(t, seiten, &ziel, self.h_von(u), k.breite)));
        }
        for (p, dy) in neu {
            if let Some(s) = self.stifte.get_mut(p) {
                s.dy = dy;
            }
        }
        for (u, dys) in platz_neu {
            if let Some(d) = self.platz_dy.get_mut(u) {
                *d = dys;
            }
        }
        let platz_dy = &self.platz_dy;
        for s in &mut self.stifte {
            if let Stiftart::Platz(p) = s.art {
                s.dy = platz_dy
                    .get(s.knoten)
                    .and_then(|d| d.get(p))
                    .copied()
                    .unwrap_or(0.0);
            }
        }
    }

    /// Richtet die Kästen aus und stapelt die Bänder untereinander.
    pub(super) fn richte_aus(&mut self) {
        // Anfang: jede Spalte gestapelt, mittig zur höchsten.
        for spalten in self.baender.clone() {
            let hoehen: Vec<f64> = spalten.iter().map(|s| self.spaltenhoehe(s)).collect();
            let band = hoehen.iter().copied().fold(0.0, f64::max);
            for (s, h) in spalten.iter().zip(hoehen) {
                let mut y = (band - h) / 2.0;
                for &u in s {
                    if let Some(x) = self.y.get_mut(u) {
                        *x = y;
                    }
                    y += self.h_von(u) + ZEILENABSTAND;
                }
            }
        }
        for durchgang in 0..DURCHGAENGE {
            self.setze_stifte();
            // Zuerst darf jede Spalte sich nach den Zielen umordnen, zuletzt bleibt die
            // Reihenfolge, damit die Höhen zur Ruhe kommen.
            let umordnen = durchgang + UMORDNEN_BIS_VOR_ENDE < DURCHGAENGE;
            for b in 0..self.baender.len() {
                let zahl = self.baender.get(b).map_or(0, Vec::len);
                for i in 0..zahl {
                    let c = if durchgang % 2 == 0 { i } else { zahl - 1 - i };
                    self.richte_spalte(b, c, umordnen, false);
                }
            }
        }
        // Zuletzt rastet jeder Kasten auf die Höhe eines Gegenübers ein, damit möglichst
        // viele Linien gerade laufen.
        self.setze_stifte();
        for b in 0..self.baender.len() {
            for c in 0..self.baender.get(b).map_or(0, Vec::len) {
                self.richte_spalte(b, c, false, true);
            }
        }
        self.setze_stifte();
        self.begradige();
        // Bänder untereinander.
        let mut y0 = RAND;
        for spalten in self.baender.clone() {
            let mut oben = f64::INFINITY;
            let mut unten = f64::NEG_INFINITY;
            for &u in spalten.iter().flatten() {
                oben = oben.min(self.y_von(u));
                unten = unten.max(self.y_von(u) + self.h_von(u));
            }
            if !oben.is_finite() {
                continue;
            }
            // Platz über dem obersten Kasten für Linien durch die Lücke.
            // In Stufen, damit ein Kasten, der oben dazukommt, nicht gleich alle verschiebt.
            let rueck = y0 - oben + ZEILENABSTAND / 2.0;
            for &u in spalten.iter().flatten() {
                if let Some(y) = self.y.get_mut(u) {
                    *y += rueck;
                }
            }
            self.band_y.push((y0, unten + rueck));
            y0 = unten + rueck + BANDABSTAND;
        }
    }

    /// Fast gerade Linien zwischen genau zwei Stiften werden gerade: Ein Stift am Rand eines
    /// Kastens oder Blocks rückt auf die Höhe des anderen, wenn er dabei in seinem Kasten
    /// und weit genug von seinen Nachbarn bleibt.
    fn begradige(&mut self) {
        for nr in 0..self.abschnitte.len() {
            let Some(abschnitte) = self.abschnitte.get(nr).cloned() else {
                continue;
            };
            for (p, q) in abschnitte {
                let einzeln = |s: usize| self.gegenueber.get(s).is_some_and(|l| l.len() == 1);
                if !einzeln(p) || !einzeln(q) {
                    continue;
                }
                let (yp, yq) = (self.stift_y(p), self.stift_y(q));
                if (yp - yq).abs() < 0.01 || (yp - yq).abs() > GERADE_BIS {
                    continue;
                }
                for (bewegt, ziel) in [(q, yp), (p, yq)] {
                    if self.darf_hin(bewegt, ziel) {
                        let y0 =
                            self.stift_y(bewegt) - self.stifte.get(bewegt).map_or(0.0, |s| s.dy);
                        if let Some(s) = self.stifte.get_mut(bewegt) {
                            s.dy = ziel - y0;
                        }
                        break;
                    }
                }
            }
        }
    }

    /// Ob der Stift `p` auf die Höhe `y` rücken darf.
    fn darf_hin(&self, p: usize, y: f64) -> bool {
        let Some(s) = self.stifte.get(p) else {
            return false;
        };
        let rand = match s.art {
            Stiftart::Kasten => 4.0,
            Stiftart::Block => BLOCK_RAND - 2.0,
            Stiftart::Platz(_) | Stiftart::Luecke => return false,
        };
        let oben = self.y_von(s.knoten);
        if y < oben + rand || y > oben + self.h_von(s.knoten) - rand {
            return false;
        }
        self.seite_nr
            .get(&(s.knoten, s.seite))
            .and_then(|&i| self.je_seite.get(i))
            .map_or(&[][..], |(_, l)| l.as_slice())
            .iter()
            .filter(|&&o| o != p)
            .all(|&o| (self.stift_y(o) - y).abs() >= BLOCK_STIFTABSTAND * 0.8)
    }

    /// Ob der Stift an einem Platz oben (`true`) oder unten (`false`) am Symbol sitzt.
    fn haengt(&self, stift: &Stift) -> Option<bool> {
        let Stiftart::Platz(platz) = stift.art else {
            return None;
        };
        let Form::Teil(teil) = &self.knoten.get(stift.knoten)?.form else {
            return None;
        };
        let (px, py) = teil.plaetze.get(platz)?.symbolort?;
        (px.abs() < py.abs()).then_some(py < 0)
    }

    fn spaltenhoehe(&self, s: &[usize]) -> f64 {
        s.iter()
            .map(|&u| self.h_von(u) + ZEILENABSTAND)
            .sum::<f64>()
            - ZEILENABSTAND
    }

    /// Eine Spalte: jeder Kasten zur mittleren Höhe seiner Stifte gegenüber in anderen
    /// Spalten (kleinste Quadrate unter der Reihenfolge und den Abständen). Mit `umordnen`
    /// stellt sich die Spalte zuvor nach diesen Höhen um. Mit `einrasten` rückt jeder Kasten
    /// genau auf die Höhe eines Gegenübers (des dem Mittel nächsten).
    fn richte_spalte(&mut self, b: usize, c: usize, umordnen: bool, einrasten: bool) {
        let Some(mut s) = self.baender.get(b).and_then(|sp| sp.get(c)).cloned() else {
            return;
        };
        // Je Kasten: Summe der Ziele, Zahl, Gegenüber (eines genügt zum Erkennen).
        let mut einzel: Vec<Vec<f64>> = vec![Vec::new(); s.len()];
        for (i, &u) in s.iter().enumerate() {
            for &p in self.stifte_von.get(u).map_or(&[][..], Vec::as_slice) {
                let Some(eigen) = self.stifte.get(p) else {
                    continue;
                };
                let mut werte: Vec<f64> = Vec::new();
                for &q in self.gegenueber.get(p).map_or(&[][..], Vec::as_slice) {
                    let Some(fremd) = self.stifte.get(q) else {
                        continue;
                    };
                    // Wer hängt, zieht nicht an den anderen (sonst wandern beide nach unten).
                    if fremd.art == Stiftart::Luecke
                        || self.spalte.get(fremd.knoten) == self.spalte.get(eigen.knoten)
                        || self.haengt(fremd).is_some()
                    {
                        continue;
                    }
                    werte.push(self.y_von(fremd.knoten) + fremd.dy - eigen.dy);
                }
                // Ein Platz oben am Symbol (Masse) hängt unter dem tiefsten Gegenüber, einer
                // unten steht über dem höchsten.
                match self.haengt(eigen) {
                    Some(true) => werte = werte.into_iter().reduce(f64::max).into_iter().collect(),
                    Some(false) => werte = werte.into_iter().reduce(f64::min).into_iter().collect(),
                    None => {}
                }
                if let Some(z) = einzel.get_mut(i) {
                    z.extend(werte);
                }
            }
        }
        // Das erste Element der Gruppe hält das Band an seinem Ort (Höhe 0), damit das Bild
        // als Ganzes nicht wandert.
        let anker = self
            .baender
            .get(b)
            .and_then(|sp| sp.first())
            .and_then(|sp| sp.first())
            .copied();
        let mut ziele: Vec<(f64, f64)> = s
            .iter()
            .zip(&einzel)
            .map(|(&u, z)| {
                let jetzt = self.y_von(u);
                let zahl = to_f64(z.len());
                if z.is_empty() {
                    (jetzt, if einrasten { 1.0 } else { 1e-3 })
                } else if einrasten {
                    // Das Ziel, das dem Mittel am nächsten liegt: Diese Linie wird gerade.
                    let mittel = z.iter().sum::<f64>() / zahl;
                    let naechstes = z
                        .iter()
                        .copied()
                        .min_by(|a, b| (a - mittel).abs().total_cmp(&(b - mittel).abs()))
                        .unwrap_or(jetzt);
                    (naechstes, 1.0)
                } else if Some(u) == anker {
                    (z.iter().sum::<f64>() / (zahl + ANKER), zahl + ANKER)
                } else {
                    (z.iter().sum::<f64>() / zahl, zahl)
                }
            })
            .collect();
        // Im Schaltplan rückt jeder Kasten sacht an seinen Vorgänger in der Spalte heran:
        // Teile, die nur aneinander hängen (Quelle und lange Leitung), treiben sonst ab.
        if !einrasten {
            for nr in 1..s.len() {
                let (Some(&jetzt), Some(&davor)) = (s.get(nr), s.get(nr - 1)) else {
                    continue;
                };
                if !self.dicht.get(jetzt).copied().unwrap_or(false) {
                    continue;
                }
                let dicht = self.y_von(davor) + self.h_von(davor) + ZEILENABSTAND;
                if let Some(ziel) = ziele.get_mut(nr) {
                    *ziel = (
                        (ziel.0 * ziel.1 + dicht * DICHT) / (ziel.1 + DICHT),
                        ziel.1 + DICHT,
                    );
                }
            }
        }
        if umordnen {
            let mut reihe: Vec<usize> = (0..s.len()).collect();
            let mitte = |i: usize| {
                ziele.get(i).map_or(0.0, |z| z.0) + s.get(i).map_or(0.0, |&u| self.h_von(u)) / 2.0
            };
            reihe.sort_by(|&a, &b| mitte(a).total_cmp(&mitte(b)).then(a.cmp(&b)));
            s = reihe.iter().filter_map(|&i| s.get(i).copied()).collect();
            ziele = reihe
                .iter()
                .filter_map(|&i| ziele.get(i).copied())
                .collect();
        }
        let groessen: Vec<f64> = s.iter().map(|&u| self.h_von(u) + ZEILENABSTAND).collect();
        let lagen = staffle(&ziele, &groessen);
        for (&u, y) in s.iter().zip(lagen) {
            if let Some(x) = self.y.get_mut(u) {
                *x = y;
            }
        }
        if let Some(sp) = self.baender.get_mut(b).and_then(|sp| sp.get_mut(c)) {
            *sp = s;
        }
    }

    /// Die Plätze eines Teils am Rand seines Kastens `k`.
    #[expect(clippy::many_single_char_names, reason = "Geometrie: Kasten, Punkt")]
    pub(super) fn plaetze(&self, u: usize, k: &Kasten) -> Vec<Platzlage> {
        let Some(Form::Teil(t)) = self.knoten.get(u).map(|k| &k.form) else {
            return Vec::new();
        };
        let seiten = self.platz_seite.get(u).map_or(&[][..], Vec::as_slice);
        let dys = self.platz_dy.get(u).map_or(&[][..], Vec::as_slice);
        t.plaetze
            .iter()
            .enumerate()
            .map(|(p, pf)| {
                let links = seiten.get(p).is_none_or(|s| *s == Seite::Links);
                if let Some(ort) = pf.symbolort {
                    let (x, y) = protokoll::symbolpunkt(k, ort);
                    return Platzlage {
                        x,
                        y,
                        links,
                        senkrecht: false,
                    };
                }
                Platzlage {
                    x: if links { k.x } else { k.x + k.breite },
                    y: k.y + dys.get(p).copied().unwrap_or(0.0),
                    links,
                    senkrecht: false,
                }
            })
            .collect()
    }
}

/// Höhen der Plätze eines Teils über seiner Oberkante: je Seite in der Reihenfolge ihrer
/// Ziele (ohne Ziel zuletzt), ohne Symbol in Reihen unter dem Kopf, mit Symbol über die
/// ganze Höhe verteilt; Plätze mit Ort im Symbol bleiben dort.
fn platz_hoehen(
    t: &Teilform,
    seiten: &[Seite],
    ziel: &[Option<f64>],
    hoehe: f64,
    breite: f64,
) -> Vec<f64> {
    let k = Kasten {
        x: 0.0,
        y: 0.0,
        breite,
        hoehe,
    };
    let mut dy: Vec<f64> = t
        .plaetze
        .iter()
        .map(|pf| {
            pf.fest_dy.unwrap_or_else(|| {
                pf.symbolort
                    .map_or(0.0, |o| protokoll::symbolpunkt(&k, o).1)
            })
        })
        .collect();
    for seite in [Seite::Links, Seite::Rechts] {
        let mut frei: Vec<usize> = (0..t.plaetze.len())
            .filter(|&p| {
                seiten.get(p) == Some(&seite)
                    && t.plaetze
                        .get(p)
                        .is_some_and(|pf| pf.symbolort.is_none() && pf.fest_dy.is_none())
            })
            .collect();
        frei.sort_by(|&a, &b| {
            let za = ziel.get(a).copied().flatten().unwrap_or(f64::INFINITY);
            let zb = ziel.get(b).copied().flatten().unwrap_or(f64::INFINITY);
            za.total_cmp(&zb).then(a.cmp(&b))
        });
        if t.symbol {
            let fest: Vec<f64> = (0..t.plaetze.len())
                .filter(|&p| {
                    seiten.get(p) == Some(&seite)
                        && t.plaetze.get(p).is_some_and(|pf| pf.symbolort.is_some())
                })
                .filter_map(|p| dy.get(p).copied())
                .collect();
            let gesamt = frei.len() + fest.len();
            let m = to_f64(gesamt);
            let reihen = (0..gesamt)
                .map(|i| (to_f64(i) + 1.0) * hoehe / (m + 1.0))
                .filter(|y| fest.iter().all(|f| (f - y).abs() >= TEIL_ANSCHLUSS * 0.8));
            for (p, y) in frei.into_iter().zip(reihen) {
                if let Some(d) = dy.get_mut(p) {
                    *d = y;
                }
            }
        } else {
            for (r, p) in frei.into_iter().enumerate() {
                if let Some(d) = dy.get_mut(p) {
                    *d = TEIL_KOPF + (to_f64(r) + 0.5) * TEIL_ANSCHLUSS;
                }
            }
        }
    }
    dy
}

/// Plätze eines Teils ohne Verbindungen: wie ohne Anordnung ([`protokoll::anschlussplatz`]).
pub(super) fn plaetze_ohne_linien(teil: &Teilform, kasten: &Kasten) -> Vec<Platzlage> {
    let zahl = teil.plaetze.len();
    teil.plaetze
        .iter()
        .enumerate()
        .map(|(nr, pf)| {
            if let Some(dy) = pf.fest_dy {
                Platzlage {
                    x: kasten.x + kasten.breite,
                    y: kasten.y + dy,
                    links: false,
                    senkrecht: false,
                }
            } else if let Some(ort) = pf.symbolort {
                let (x, y) = protokoll::symbolpunkt(kasten, ort);
                Platzlage {
                    x,
                    y,
                    links: ort.0 <= 0,
                    senkrecht: false,
                }
            } else {
                let (x, y, links) = protokoll::anschlussplatz(kasten, nr, zahl);
                Platzlage {
                    x,
                    y,
                    links,
                    senkrecht: false,
                }
            }
        })
        .collect()
}

/// Lagen von Kästen in fester Reihenfolge: je `(Ziel, Gewicht)` und Platzbedarf (Höhe und
/// Abstand). Kleinste gewichtete Quadrate unter `y[i+1] >= y[i] + groesse[i]`
/// (Zusammenlegen benachbarter Verletzer, linear).
fn staffle(ziele: &[(f64, f64)], groessen: &[f64]) -> Vec<f64> {
    // Versatz jedes Kastens gegenüber dem ersten bei dichtem Stapel.
    let mut versatz = Vec::with_capacity(ziele.len());
    let mut summe = 0.0;
    for g in groessen {
        versatz.push(summe);
        summe += g;
    }
    // Blöcke: (gewichtete Summe, Gewicht, Zahl der Kästen).
    let mut bloecke: Vec<(f64, f64, usize)> = Vec::new();
    for (i, &(z, w)) in ziele.iter().enumerate() {
        let wert = z - versatz.get(i).copied().unwrap_or(0.0);
        bloecke.push((wert * w, w, 1));
        while bloecke.len() >= 2 {
            let n = bloecke.len();
            let (Some(&(s1, w1, c1)), Some(&(s2, w2, c2))) =
                (bloecke.get(n - 2), bloecke.get(n - 1))
            else {
                break;
            };
            if s1 / w1 <= s2 / w2 {
                break;
            }
            bloecke.truncate(n - 2);
            bloecke.push((s1 + s2, w1 + w2, c1 + c2));
        }
    }
    let mut lagen = Vec::with_capacity(ziele.len());
    for (s, w, c) in bloecke {
        for _ in 0..c {
            let i = lagen.len();
            lagen.push(s / w + versatz.get(i).copied().unwrap_or(0.0));
        }
    }
    lagen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staffeln_haelt_abstand_und_ziel() {
        // Zwei Kästen wollen auf dieselbe Höhe: Sie teilen sich den Fehler.
        let l = staffle(&[(100.0, 1.0), (100.0, 1.0)], &[50.0, 50.0]);
        assert!(
            (l[0] - 75.0).abs() < 1e-9 && (l[1] - 125.0).abs() < 1e-9,
            "{l:?}"
        );
        // Ohne Konflikt genau auf dem Ziel.
        let l = staffle(&[(0.0, 1.0), (300.0, 1.0)], &[50.0, 50.0]);
        assert_eq!(l, vec![0.0, 300.0]);
    }
}
