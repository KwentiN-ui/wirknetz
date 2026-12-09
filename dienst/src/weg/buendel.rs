//! Gebündelte Leitungen nach dem Vorbild von `OMEdit`. Alle Verbindungen mit Platz, die zum
//! selben Ende `b` führen (einer Größe, einer Auswahl oder einem Platz an einem Teil), sind
//! ein Netz. Ein Netz läuft als ein Strang: Von der Nabe (Ende `b`) führt eine waagrechte
//! Linie zu einem senkrechten Stamm, und vom Stamm zweigt je Ende `a` eine waagrechte Linie
//! ab. Wo eine Linie vom Stamm abzweigt, sitzt ein sichtbarer Knotenpunkt.
//!
//! Liegen die Enden auf beiden Seiten der Nabe, gibt es je Seite einen Stamm (eine Gruppe).
//! Die Stämme liegen in Kanälen zwischen den Kästen. Gruppen, deren Kanäle und Höhen sich
//! überschneiden, bilden einen Haufen; in ihm wird die Reihenfolge der Stämme von links nach
//! rechts so gewählt, dass möglichst wenige Linien einander kreuzen oder übereinander
//! laufen (Einfügen an der billigsten Stelle, Kosten paarweise). Danach bekommt jeder Stamm
//! eine Spur: die erste rechts von allen Vorgängern, mit denen er sich in der Höhe
//! überschneidet. Stämme ohne Überschneidung teilen sich eine Spur.
//!
//! Aufwand: Gruppen und Haufen in O(n log n) plus O(m²) je Haufen mit m Gruppen (bis
//! [`OPTIMIERT_BIS`], darüber ohne Reihenfolge-Suche). Ohne Zufall: gleiche Lage gibt
//! gleiche Leitungen. Was sich nicht bündeln lässt (Enden über- statt nebeneinander,
//! Hindernis im Weg), bleibt `None` und wird einzeln geführt.

use std::collections::{BTreeMap, HashMap};

use protokoll::{Kasten, Wegpunkt};

use super::{Belegt, GETRENNT, LUFT, Platzende, Punkt, Raster, stummelende};

/// Abstand eines Stamms von den Kästen und Stummeln, zwischen denen er liegt.
const RAND: f64 = 3.0 * LUFT;
/// Größter Abstand zweier Spuren im Kanal.
const SPUR: f64 = 12.0;
/// Kleinster Abstand zweier Spuren, wenn der Kanal eng ist.
const SPUR_ENG: f64 = 4.0;
/// Schrittweite bei der Suche nach einer freien Spur, wenn die geplante belegt ist.
const SUCHSCHRITT: f64 = 2.0;
/// Bis zu so vielen Gruppen je Haufen wird die Reihenfolge der Stämme gesucht.
const OPTIMIERT_BIS: usize = 2_000;
/// Kosten zweier übereinander laufender waagrechter Stücke verschiedener Netze, gemessen in
/// Kreuzungen: Das sieht schlimmer aus als eine Kreuzung.
const UEBERLAPPUNG: u32 = 6;
/// Kosten einer Reihenfolge, die der Kanal nicht zulässt.
const UNMOEGLICH: u32 = 1_000_000;
/// Seitenlänge einer Zelle im Verzeichnis der gelegten Stämme.
const STAMMZELLE: f64 = 64.0;

/// Ein sichtbarer Knotenpunkt: Ort und eine der Verbindungen, die an ihm abzweigen (für
/// ihre Art).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Knotenpunkt {
    pub(crate) ort: Wegpunkt,
    pub(crate) verbindung: usize,
}

/// Ergebnis des Bündelns: je Verbindung der Weg, wenn sie gebündelt ist.
pub(crate) struct Gebuendelt {
    pub(crate) wege: Vec<Option<Vec<Wegpunkt>>>,
    pub(crate) abzweige: Vec<Knotenpunkt>,
}

/// In welche Richtung die Linien vom Stamm zur Nabe laufen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Richtung {
    /// Die Enden liegen links der Nabe.
    NachRechts,
    /// Die Enden liegen rechts der Nabe.
    NachLinks,
}

/// Ein Ende im Bündel: die Mitte eines Kastens oder ein Platz an seinem Rand.
#[derive(Debug, Clone, Copy)]
enum Ende {
    /// Die Linie beginnt in der Mitte des Kastens (der Kasten selbst ist kein Hindernis).
    Mitte { nr: usize, kasten: Kasten },
    /// Die Linie beginnt am Ende des Stummels vor dem Platz.
    Platz { stummel: Punkt, links: bool },
}

impl Ende {
    fn neu(nr: usize, platz: Platzende, kasten: Kasten) -> Self {
        match (platz, stummelende(platz)) {
            (Some((_, links, _)), Some(stummel)) => Self::Platz { stummel, links },
            _ => Self::Mitte { nr, kasten },
        }
    }

    /// Der Punkt, an dem die waagrechte Linie beginnt.
    fn anfang(self) -> Punkt {
        match self {
            Self::Mitte { kasten: k, .. } => (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0),
            Self::Platz { stummel, .. } => stummel,
        }
    }

    /// Waagrechte Ausdehnung (für einen Platz nur das Ende des Stummels).
    fn spanne(self) -> (f64, f64) {
        match self {
            Self::Mitte { kasten: k, .. } => (k.x, k.x + k.breite),
            Self::Platz { stummel, .. } => (stummel.0, stummel.0),
        }
    }

    /// Ob die Linie von diesem Ende nach rechts (`true`) hinaus darf.
    fn darf(self, nach_rechts: bool) -> bool {
        match self {
            Self::Mitte { .. } => true,
            Self::Platz { links, .. } => links != nach_rechts,
        }
    }

    /// Der Kasten, den das Raster bei der ersten Strecke nicht als Hindernis zählt.
    fn ausnahme(self) -> usize {
        match self {
            Self::Mitte { nr, .. } => nr,
            Self::Platz { .. } => usize::MAX,
        }
    }

    /// Ob dieses Ende die Höhe seiner Linie frei wählen kann, und in welchem Bereich.
    fn hoehenbereich(self) -> Option<(f64, f64)> {
        match self {
            Self::Mitte { kasten: k, .. } => {
                let r = (k.hoehe / 2.0).min(8.0);
                Some((k.y + r, k.y + k.hoehe - r))
            }
            Self::Platz { .. } => None,
        }
    }
}

/// Ein Abzweig vom Stamm zu einem Ende `a`.
#[derive(Debug, Clone, Copy)]
struct Zweig {
    verbindung: usize,
    ende: Ende,
    /// Wo die Linie beginnt.
    anfang: Punkt,
    /// Die Kante (waagrecht), jenseits derer der Stamm liegen muss.
    kante: f64,
}

/// Die Enden eines Netzes auf einer Seite der Nabe.
#[derive(Debug, Clone)]
struct Gruppe {
    richtung: Richtung,
    nabe: Ende,
    /// Wo die Linie an der Nabe endet: Höhe und Punkt (Kasten: Mitte in dieser Höhe).
    nabe_y: f64,
    nabe_x: f64,
    /// Die Kante der Nabe, diesseits derer der Stamm liegen muss.
    nabe_kante: f64,
    zweige: Vec<Zweig>,
    /// Kanal des Stamms (waagrecht).
    lo: f64,
    hi: f64,
    /// Höhe des Stamms.
    y0: f64,
    y1: f64,
}

impl Gruppe {
    fn vz(&self) -> f64 {
        match self.richtung {
            Richtung::NachRechts => 1.0,
            Richtung::NachLinks => -1.0,
        }
    }

    /// Ob die Gruppe ohne Stamm auskommt: ein Ende auf Höhe der Nabe.
    fn gerade(&self) -> bool {
        matches!(self.zweige.as_slice(), [z] if (z.anfang.1 - self.nabe_y).abs() < 0.5)
    }

    fn mitte(&self) -> f64 {
        f64::midpoint(self.lo, self.hi)
    }

    /// Die waagrechten Stücke bei Stamm `t`: (Höhe, von, bis).
    fn waagrechte(&self, t: f64) -> impl Iterator<Item = (f64, f64, f64)> + '_ {
        let spanne = |a: f64, b: f64| (a.min(b), a.max(b));
        self.zweige
            .iter()
            .map(move |z| {
                let (a, b) = spanne(z.kante, t);
                (z.anfang.1, a, b)
            })
            .chain(std::iter::once({
                let (a, b) = spanne(t, self.nabe_kante);
                (self.nabe_y, a, b)
            }))
    }

    /// Ob sich die Gruppe mit `o` in Kanal und Höhe überschneidet (sich also stören kann).
    fn stoert(&self, o: &Self) -> bool {
        self.lo <= o.hi
            && o.lo <= self.hi
            && self.y0 - GETRENNT <= o.y1
            && o.y0 - GETRENNT <= self.y1
    }
}

/// Kosten, wenn der Stamm von `l` links vom Stamm von `r` liegt: Kreuzungen und
/// übereinander laufende Stücke.
fn kosten(l: &Gruppe, r: &Gruppe) -> u32 {
    let (lo, hi) = (l.lo.max(r.lo), l.hi.min(r.hi));
    let (tl, tr) = if lo <= hi {
        let m = f64::midpoint(lo, hi);
        let d = ((hi - lo) / 4.0).clamp(1e-3, SPUR / 2.0);
        (m - d, m + d)
    } else if l.hi < r.lo {
        (l.mitte(), r.mitte())
    } else {
        return UNMOEGLICH;
    };
    einseitig(l, tl, r, tr) + einseitig(r, tr, l, tl) + ueberlappungen(l, tl, r, tr)
}

/// Wie oft waagrechte Stücke von `g` (Stamm bei `tg`) den Stamm von `o` (bei `to`) kreuzen.
fn einseitig(g: &Gruppe, tg: f64, o: &Gruppe, to: f64) -> u32 {
    if o.gerade() {
        return 0;
    }
    let mut n = 0;
    for (y, a, b) in g.waagrechte(tg) {
        if a < to && to < b && o.y0 < y && y < o.y1 {
            n += 1;
        }
    }
    n
}

/// Wie oft waagrechte Stücke beider Gruppen übereinander laufen.
fn ueberlappungen(l: &Gruppe, tl: f64, r: &Gruppe, tr: f64) -> u32 {
    let mut n = 0;
    for (y, a, b) in l.waagrechte(tl) {
        for (v, c, d) in r.waagrechte(tr) {
            if (y - v).abs() < GETRENNT && a.max(c) < b.min(d) - 1.0 {
                n += UEBERLAPPUNG;
            }
        }
    }
    n
}

/// Die Netze, je Seite ihrer Nabe eine Gruppe. Verbindungen ohne Platz (gerade Blocklinien)
/// und solche, deren Enden nicht nebeneinander liegen, bleiben außen vor.
fn gruppen(
    raster: &Raster<'_>,
    kanten: &[(usize, usize)],
    enden: &[(Platzende, Platzende)],
) -> Vec<Gruppe> {
    // Netz: Ende `b` (Element und, wenn vorhanden, Ort des Platzes).
    type Schluessel = (usize, Option<(u64, u64)>);
    let mut netze: BTreeMap<Schluessel, Vec<usize>> = BTreeMap::new();
    for (nr, (&(a, b), &(ea, eb))) in kanten.iter().zip(enden).enumerate() {
        if (ea.is_none() && eb.is_none()) || a == b {
            continue;
        }
        let ort = eb.map(|((x, y), _, _)| (x.to_bits(), y.to_bits()));
        netze.entry((b, ort)).or_default().push(nr);
    }
    let mut gruppen = Vec::new();
    for ((b, _), verbindungen) in netze {
        let Some(&kb) = raster.kaesten.get(b) else {
            continue;
        };
        let platz_b = verbindungen
            .first()
            .and_then(|&nr| enden.get(nr))
            .and_then(|e| e.1);
        let nabe = Ende::neu(b, platz_b, kb);
        let (n0, n1) = nabe.spanne();
        let mut seiten: [Vec<Zweig>; 2] = [Vec::new(), Vec::new()];
        for nr in verbindungen {
            let (Some(&(a, _)), Some(&(ea, _))) = (kanten.get(nr), enden.get(nr)) else {
                continue;
            };
            let Some(&ka) = raster.kaesten.get(a) else {
                continue;
            };
            let ende = Ende::neu(a, ea, ka);
            let (e0, e1) = ende.spanne();
            let anfang = ende.anfang();
            if e1 + 2.0 * RAND < n0 && ende.darf(true) && nabe.darf(false) {
                seiten[0].push(Zweig {
                    verbindung: nr,
                    ende,
                    anfang,
                    kante: e1,
                });
            } else if e0 - 2.0 * RAND > n1 && ende.darf(false) && nabe.darf(true) {
                seiten[1].push(Zweig {
                    verbindung: nr,
                    ende,
                    anfang,
                    kante: e0,
                });
            }
        }
        for (richtung, zweige) in [Richtung::NachRechts, Richtung::NachLinks]
            .into_iter()
            .zip(seiten)
        {
            if zweige.is_empty() {
                continue;
            }
            let (nabe_kante, lo, hi) = match richtung {
                Richtung::NachRechts => {
                    let rand = zweige.iter().map(|z| z.kante).fold(f64::MIN, f64::max);
                    (n0, rand + RAND, n0 - RAND)
                }
                Richtung::NachLinks => {
                    let rand = zweige.iter().map(|z| z.kante).fold(f64::MAX, f64::min);
                    (n1, n1 + RAND, rand - RAND)
                }
            };
            if lo > hi {
                continue;
            }
            let (nabe_x, mitte_y) = nabe.anfang();
            // Eine Nabe mit Kasten nimmt die Linie auf der Höhe eines Endes auf, wenn eines
            // in ihrer Höhe liegt (dann läuft es gerade), sonst in der Mitte.
            let nabe_y = nabe.hoehenbereich().map_or(mitte_y, |(o, u)| {
                zweige
                    .iter()
                    .map(|z| z.anfang.1)
                    .filter(|y| (o..=u).contains(y))
                    .min_by(|p, q| (p - mitte_y).abs().total_cmp(&(q - mitte_y).abs()))
                    .unwrap_or(mitte_y)
            });
            let (y0, y1) = zweige
                .iter()
                .map(|z| z.anfang.1)
                .fold((nabe_y, nabe_y), |(a, b), y| (a.min(y), b.max(y)));
            gruppen.push(Gruppe {
                richtung,
                nabe,
                nabe_y,
                nabe_x,
                nabe_kante,
                zweige,
                lo,
                hi,
                y0,
                y1,
            });
        }
    }
    gruppen
}

/// Wurzel von `i` im Wald `eltern` (mit Pfadhalbierung).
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

/// Die Haufen sich störender Gruppen (Nummern in `gruppen`), jeder nach Kanalmitte und Höhe.
fn haufen(gruppen: &[Gruppe], mit_stamm: &[usize]) -> Vec<Vec<usize>> {
    let mut eltern: Vec<usize> = (0..gruppen.len()).collect();
    // Durchlauf nach Höhe: Nur Gruppen, die noch in die Höhe reichen, können stören.
    let mut nach_hoehe: Vec<usize> = mit_stamm.to_vec();
    nach_hoehe.sort_by(|&a, &b| {
        let ya = gruppen.get(a).map_or(0.0, |g| g.y0);
        let yb = gruppen.get(b).map_or(0.0, |g| g.y0);
        ya.total_cmp(&yb).then(a.cmp(&b))
    });
    let mut offen: Vec<usize> = Vec::new();
    for &i in &nach_hoehe {
        let Some(g) = gruppen.get(i) else {
            continue;
        };
        offen.retain(|&j| gruppen.get(j).is_some_and(|o| o.y1 + GETRENNT >= g.y0));
        for &j in &offen {
            if gruppen.get(j).is_some_and(|o| g.stoert(o)) {
                let (ri, rj) = (wurzel(&mut eltern, i), wurzel(&mut eltern, j));
                if let Some(e) = eltern.get_mut(ri) {
                    *e = rj;
                }
            }
        }
        offen.push(i);
    }
    let mut haufen: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &i in mit_stamm {
        let w = wurzel(&mut eltern, i);
        haufen.entry(w).or_default().push(i);
    }
    let mut liste: Vec<Vec<usize>> = haufen.into_values().collect();
    for h in &mut liste {
        h.sort_by(|&a, &b| {
            let (ga, gb) = (gruppen.get(a), gruppen.get(b));
            let ma = ga.map_or(0.0, Gruppe::mitte);
            let mb = gb.map_or(0.0, Gruppe::mitte);
            let ya = ga.map_or(0.0, |g| g.y0);
            let yb = gb.map_or(0.0, |g| g.y0);
            ma.total_cmp(&mb).then(ya.total_cmp(&yb)).then(a.cmp(&b))
        });
    }
    liste
}

/// Reihenfolge der Stämme eines Haufens von links nach rechts: jede Gruppe an der Stelle
/// eingefügt, an der sie mit den schon gereihten am wenigsten kostet.
fn reihe(gruppen: &[Gruppe], haufen: &[usize]) -> Vec<usize> {
    if haufen.len() > OPTIMIERT_BIS {
        return haufen.to_vec();
    }
    let mut folge: Vec<usize> = Vec::with_capacity(haufen.len());
    for &g in haufen {
        let Some(neu) = gruppen.get(g) else {
            continue;
        };
        // Kosten, wenn `neu` rechts (links) von der Gruppe an Stelle k liegt.
        let rechts_von: Vec<u32> = folge
            .iter()
            .map(|&q| {
                gruppen
                    .get(q)
                    .map_or(0, |o| if o.stoert(neu) { kosten(o, neu) } else { 0 })
            })
            .collect();
        let links_von: Vec<u32> = folge
            .iter()
            .map(|&q| {
                gruppen
                    .get(q)
                    .map_or(0, |o| if o.stoert(neu) { kosten(neu, o) } else { 0 })
            })
            .collect();
        // Stelle p: alle davor links von `neu`, alle danach rechts.
        let mut summe: u64 = links_von.iter().map(|&c| u64::from(c)).sum();
        let mut beste = (summe, 0);
        for (p, (&r, &l)) in rechts_von.iter().zip(&links_von).enumerate() {
            summe = summe - u64::from(l) + u64::from(r);
            if summe < beste.0 {
                beste = (summe, p + 1);
            }
        }
        folge.insert(beste.1, g);
    }
    folge
}

/// Die gelegten Stämme nach Zellen, um nah beieinander liegende zu finden.
#[derive(Default)]
struct Staemme(HashMap<i64, Vec<(f64, f64, f64)>>);

impl Staemme {
    fn zelle(x: f64) -> i64 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "abgerundete Zellnummer einer endlichen Lage"
        )]
        let n = (x / STAMMZELLE).floor() as i64;
        n
    }

    fn frei(&self, x: f64, y0: f64, y1: f64) -> bool {
        let z = Self::zelle(x);
        (z - 1..=z + 1).all(|z| {
            self.0.get(&z).is_none_or(|l| {
                l.iter().all(|&(ux, u0, u1)| {
                    (ux - x).abs() >= SPUR_ENG - 0.5
                        || u1 + GETRENNT / 2.0 < y0
                        || y1 + GETRENNT / 2.0 < u0
                })
            })
        })
    }

    fn lege(&mut self, x: f64, y0: f64, y1: f64) {
        self.0.entry(Self::zelle(x)).or_default().push((x, y0, y1));
    }
}

/// Bündelt die Verbindungen und trägt die gelegten Stücke in `belegt` ein.
pub(crate) fn buendle(
    raster: &Raster<'_>,
    kanten: &[(usize, usize)],
    enden: &[(Platzende, Platzende)],
    belegt: &mut Belegt,
) -> Gebuendelt {
    let mut wege: Vec<Option<Vec<Wegpunkt>>> = vec![None; kanten.len()];
    let mut abzweige = Vec::new();
    let gruppen = gruppen(raster, kanten, enden);
    let mut staemme = Staemme::default();

    // Gerade Gruppen (ein Ende auf Höhe der Nabe, frei) brauchen keinen Stamm.
    let mut mit_stamm = Vec::new();
    for (i, g) in gruppen.iter().enumerate() {
        if let ([z], true) = (g.zweige.as_slice(), g.gerade()) {
            let ziel = (g.nabe_kante, g.nabe_y);
            if !raster.trifft(z.anfang, ziel, z.ende.ausnahme(), nabe_ausnahme(g)) {
                if let Some(w) = wege.get_mut(z.verbindung) {
                    *w = Some(weg(z, g, None));
                }
                let (a, b) = (z.anfang.0.min(g.nabe_x), z.anfang.0.max(g.nabe_x));
                belegt.waagrecht.push((g.nabe_y, a, b));
                continue;
            }
        }
        mit_stamm.push(i);
    }

    for haufen in haufen(&gruppen, &mit_stamm) {
        let folge = reihe(&gruppen, &haufen);
        // Spur je Gruppe: rechts von allen störenden Vorgängern.
        let mut spur: Vec<usize> = Vec::with_capacity(folge.len());
        for (k, &g) in folge.iter().enumerate() {
            let s = folge
                .iter()
                .take(k)
                .zip(&spur)
                .filter(|(q, _)| {
                    let (Some(a), Some(b)) = (gruppen.get(**q), gruppen.get(g)) else {
                        return false;
                    };
                    a.stoert(b)
                })
                .map(|(_, &s)| s + 1)
                .max()
                .unwrap_or(0);
            spur.push(s);
        }
        let spuren = spur.iter().copied().max().map_or(0, |m| m + 1);
        // Gemeinsamer Kanal des Haufens.
        let (kl, kh) = folge
            .iter()
            .filter_map(|&g| gruppen.get(g))
            .fold((f64::MIN, f64::MAX), |(l, h), g| (l.max(g.lo), h.min(g.hi)));
        let anzahl = to_f64(spuren);
        // Abstand der Spuren: gleichmäßig über den gemeinsamen Kanal, höchstens SPUR.
        let abstand = if spuren > 1 {
            ((kh - kl) / (anzahl - 1.0)).min(SPUR)
        } else {
            0.0
        };
        let gemeinsam = kh >= kl && (spuren == 1 || abstand >= SPUR_ENG);
        for (&g, &s) in folge.iter().zip(&spur) {
            let Some(gruppe) = gruppen.get(g) else {
                continue;
            };
            let versatz = to_f64(s) - (anzahl - 1.0) / 2.0;
            let geplant = if gemeinsam {
                f64::midpoint(kl, kh) + versatz * abstand
            } else {
                (gruppe.mitte() + versatz * SPUR_ENG).clamp(gruppe.lo, gruppe.hi)
            };
            lege_gruppe(
                raster,
                gruppe,
                geplant,
                &mut staemme,
                belegt,
                &mut wege,
                &mut abzweige,
            );
        }
    }
    Gebuendelt { wege, abzweige }
}

fn nabe_ausnahme(g: &Gruppe) -> usize {
    g.nabe.ausnahme()
}

/// Legt den Stamm einer Gruppe bei `geplant` oder, wenn dort etwas liegt, an der nächsten
/// freien Stelle im Kanal; Zweige, die ein Hindernis kreuzen, bleiben ungebündelt.
fn lege_gruppe(
    raster: &Raster<'_>,
    g: &Gruppe,
    geplant: f64,
    staemme: &mut Staemme,
    belegt: &mut Belegt,
    wege: &mut [Option<Vec<Wegpunkt>>],
    abzweige: &mut Vec<Knotenpunkt>,
) {
    let ib = nabe_ausnahme(g);
    let passt = |t: f64| {
        staemme.frei(t, g.y0, g.y1)
            && !raster.trifft((t, g.y0), (t, g.y1), usize::MAX, usize::MAX)
            && !raster.trifft((t, g.nabe_y), (g.nabe_kante, g.nabe_y), usize::MAX, ib)
    };
    let mut kandidaten = vec![geplant, g.lo, g.hi];
    let mut d = SUCHSCHRITT;
    while geplant - d >= g.lo || geplant + d <= g.hi {
        // Zuerst zur Nabe hin, dann weg: so bleibt die Reihenfolge eher erhalten.
        for t in [geplant + g.vz() * d, geplant - g.vz() * d] {
            if (g.lo..=g.hi).contains(&t) {
                kandidaten.push(t);
            }
        }
        d += SUCHSCHRITT;
    }
    let Some(t) = kandidaten.into_iter().find(|&t| passt(t)) else {
        return;
    };
    let zweige: Vec<&Zweig> = g
        .zweige
        .iter()
        .filter(|z| !raster.trifft(z.anfang, (t, z.anfang.1), z.ende.ausnahme(), usize::MAX))
        .collect();
    if zweige.is_empty() {
        return;
    }
    let (y0, y1) = zweige
        .iter()
        .map(|z| z.anfang.1)
        .fold((g.nabe_y, g.nabe_y), |(a, b), y| (a.min(y), b.max(y)));
    staemme.lege(t, y0, y1);
    belegt.senkrecht.push((t, y0, y1));
    belegt
        .waagrecht
        .push((g.nabe_y, t.min(g.nabe_x), t.max(g.nabe_x)));
    for z in &zweige {
        belegt
            .waagrecht
            .push((z.anfang.1, t.min(z.anfang.0), t.max(z.anfang.0)));
        if let Some(w) = wege.get_mut(z.verbindung) {
            *w = Some(weg(z, g, Some(t)));
        }
    }
    // Knotenpunkte: wo am Stamm mehr als zwei Linien zusammenkommen.
    let mut hoehen: Vec<(f64, u32)> = Vec::new();
    for y in zweige
        .iter()
        .map(|z| z.anfang.1)
        .chain(std::iter::once(g.nabe_y))
    {
        match hoehen.iter_mut().find(|(h, _)| (h - y).abs() < 0.5) {
            Some((_, n)) => *n += 1,
            None => hoehen.push((y, 1)),
        }
    }
    let Some(verbindung) = zweige.first().map(|z| z.verbindung) else {
        return;
    };
    for (y, waagrecht) in hoehen {
        let hoch = u32::from(y > y0 + 0.5);
        let runter = u32::from(y < y1 - 0.5);
        if waagrecht + hoch + runter >= 3 {
            abzweige.push(Knotenpunkt {
                ort: Wegpunkt { x: t, y },
                verbindung,
            });
        }
    }
}

/// Der Weg eines Zweigs: vom Anfang (mit Stummel) waagrecht zum Stamm `t`, darin zur Höhe
/// der Nabe und waagrecht hinein; ohne Stamm gerade.
fn weg(z: &Zweig, g: &Gruppe, stamm: Option<f64>) -> Vec<Wegpunkt> {
    let mut punkte: Vec<Punkt> = Vec::with_capacity(5);
    if matches!(z.ende, Ende::Platz { .. }) {
        punkte.push(z.anfang);
    }
    if let Some(t) = stamm {
        punkte.push((t, z.anfang.1));
        punkte.push((t, g.nabe_y));
    }
    // Am Kasten der Nabe: waagrecht bis zur Mitte, die Oberfläche führt dann zur Mitte.
    punkte.push((g.nabe_x, g.nabe_y));
    punkte.dedup_by(|p, q| (p.0 - q.0).abs() < 1e-9 && (p.1 - q.1).abs() < 1e-9);
    punkte.into_iter().map(|(x, y)| Wegpunkt { x, y }).collect()
}

fn to_f64(n: usize) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "Zahl der Spuren eines Kanals")]
    let x = n as f64;
    x
}

#[cfg(test)]
mod tests {
    use super::super::{STUMMEL, wege_mit_plaetzen};
    use super::*;

    fn k(x: f64, y: f64, breite: f64, hoehe: f64) -> Kasten {
        Kasten {
            x,
            y,
            breite,
            hoehe,
        }
    }

    /// Platz am rechten Rand von Kasten `k` in Höhe `y`.
    fn rechts(k: &Kasten, y: f64) -> Platzende {
        let ende = ((k.x + k.breite, y), false, STUMMEL);
        y.is_finite().then_some(ende)
    }

    /// Zwei Teile links, je mit zwei Plätzen, zwei Größen rechts; beide Teile hängen an
    /// beiden Größen (wie zwei Stufen an Anwendungsfaktor und Elastizitätsfaktor).
    type Fall = (
        Vec<Kasten>,
        Vec<(usize, usize)>,
        Vec<(Platzende, Platzende)>,
    );

    fn zwei_teile_zwei_groessen() -> Fall {
        let teil1 = k(0.0, 0.0, 100.0, 100.0);
        let teil2 = k(0.0, 200.0, 100.0, 100.0);
        let ga = k(300.0, 40.0, 120.0, 40.0);
        let gb = k(300.0, 160.0, 120.0, 40.0);
        let kaesten = vec![teil1, teil2, ga, gb];
        let kanten = vec![(0, 2), (0, 3), (1, 2), (1, 3)];
        let enden = vec![
            (rechts(&teil1, 30.0), None),
            (rechts(&teil1, 60.0), None),
            (rechts(&teil2, 230.0), None),
            (rechts(&teil2, 260.0), None),
        ];
        (kaesten, kanten, enden)
    }

    fn zug(w: &[Wegpunkt]) -> Vec<(f64, f64)> {
        w.iter().map(|p| (p.x, p.y)).collect()
    }

    #[test]
    fn gleiche_groesse_ein_stamm_mit_knotenpunkt() {
        let (kaesten, kanten, enden) = zwei_teile_zwei_groessen();
        let l = wege_mit_plaetzen(&kaesten, &kanten, &enden);
        // Beide Wege zur Größe 2 teilen den Stamm (gleiche Senkrechte).
        let stamm = |w: &[Wegpunkt]| w.get(1).map(|p| p.x);
        let (Some(w0), Some(w2)) = (l.wege.first(), l.wege.get(2)) else {
            panic!("Wege fehlen");
        };
        assert_eq!(stamm(w0), stamm(w2), "{:?} / {:?}", zug(w0), zug(w2));
        // Die beiden Netze haben verschiedene Stämme.
        let (Some(w1), Some(w3)) = (l.wege.get(1), l.wege.get(3)) else {
            panic!("Wege fehlen");
        };
        assert_eq!(stamm(w1), stamm(w3));
        assert_ne!(stamm(w0), stamm(w1));
        // Jedes Netz hat drei Linien am Stamm (zwei Zweige, eine zur Nabe): ein Knotenpunkt
        // je Netz, wo die Nabe oder ein Zweig mitten am Stamm sitzt.
        assert_eq!(l.abzweige.len(), 2, "{:?}", l.abzweige);
    }

    #[test]
    fn keine_parallelen_stuecke_verschiedener_netze() {
        let (kaesten, kanten, enden) = zwei_teile_zwei_groessen();
        let l = wege_mit_plaetzen(&kaesten, &kanten, &enden);
        // Senkrechte Stücke je Netz (Netz = Ende b).
        let mut senkrecht: Vec<(usize, f64, f64, f64)> = Vec::new();
        for (w, &(_, b)) in l.wege.iter().zip(&kanten) {
            for s in w.windows(2) {
                if let [p, q] = s
                    && (p.x - q.x).abs() < 1e-9
                    && (p.y - q.y).abs() > 1e-9
                {
                    senkrecht.push((b, p.x, p.y.min(q.y), p.y.max(q.y)));
                }
            }
        }
        for (i, a) in senkrecht.iter().enumerate() {
            for c in senkrecht.iter().skip(i + 1) {
                if a.0 != c.0 {
                    let nah = (a.1 - c.1).abs() < SPUR_ENG - 0.5;
                    let ueber = a.2 < c.3 && c.2 < a.3;
                    assert!(!(nah && ueber), "{a:?} liegt auf {c:?}");
                }
            }
        }
    }

    #[test]
    fn ende_auf_hoehe_der_nabe_laeuft_gerade() {
        let teil = k(0.0, 0.0, 100.0, 100.0);
        let g = k(300.0, 30.0, 120.0, 40.0);
        let l = wege_mit_plaetzen(&[teil, g], &[(0, 1)], &[(rechts(&teil, 45.0), None)]);
        let Some(w) = l.wege.first() else {
            panic!("Weg fehlt");
        };
        assert!(w.iter().all(|p| (p.y - 45.0).abs() < 1e-9), "{:?}", zug(w));
        assert!(l.abzweige.is_empty());
    }

    #[test]
    fn grosses_netz_bleibt_schnell() {
        // 600 Teile mit je vier Plätzen in einer Spalte, 600 Größen rechts daneben; jede
        // Größe hängt an vier weit verstreuten Teilen: lange Stämme, ein großer Kanal.
        let n = 600_usize;
        let mut kaesten = Vec::new();
        for i in 0..n {
            kaesten.push(k(0.0, to_f64(i) * 120.0, 160.0, 100.0));
        }
        for i in 0..n {
            kaesten.push(k(600.0, to_f64(i) * 120.0 + 30.0, 160.0, 40.0));
        }
        let mut kanten = Vec::new();
        let mut enden = Vec::new();
        for g in 0..n {
            for j in 0..4_usize {
                let t = (g * 7 + j * 131) % n;
                let Some(kt) = kaesten.get(t).copied() else {
                    continue;
                };
                kanten.push((t, n + g));
                enden.push((rechts(&kt, kt.y + 20.0 + to_f64(j) * 18.0), None));
            }
        }
        let start = std::time::Instant::now();
        let l = wege_mit_plaetzen(&kaesten, &kanten, &enden);
        let dauer = start.elapsed();
        assert_eq!(l.wege.len(), kanten.len());
        assert!(dauer.as_secs_f64() < 10.0, "zu langsam: {dauer:?}");
    }
}
