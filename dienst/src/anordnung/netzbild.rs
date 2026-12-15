//! Schaltpläne wie im Lehrbuch: Gruppen aus Teilen mit Symbol, die nur über Plätze mit festem
//! Ort verbunden sind (Widerstände, Quellen, Federn, Wärmeleiter …), zeichnet dieses Modul
//! selbst statt über Spalten und Kanäle ([`super::spalten`], [`super::kanal`]).
//!
//! - Die Knoten des Netzes (alle Plätze, die sich treffen) werden Schienen: gerade Linien
//!   quer zu einer Achse von einem Knoten `s` zu einem Knoten `t`.
//! - Ein Teil mit zwei Plätzen ist ein Zweig zwischen zwei Schienen und steht längs der
//!   Achse, gedreht oder gespiegelt, so dass seine Plätze zu ihren Schienen zeigen.
//!   Hintereinander liegende Zweige stehen in einer Reihe, nebeneinander liegende
//!   nebeneinander (Zerlegung in Reihen und Parallelen); so kreuzt sich nichts.
//! - Ein Teil mit einem Platz (Masse, Wand, feste Temperatur) ist ein Abschluss. An `t`
//!   steht er hinter der Schiene, an `s` davor oder als Stummel, sonst als Stummel, der
//!   von seiner Schiene zu `t` hin hängt; wo sein Platz nicht zur Schiene zeigt, auch am
//!   Ende der Schiene oder gedreht.
//! - Die Achse (senkrecht oder waagrecht, in welche Richtung) und `s`, `t` werden unter
//!   allen Möglichkeiten nach Kosten gewählt: Abschlüsse, die gedreht werden müssten,
//!   kosten viel, Fläche und Leitungslänge wenig; die Quelle (der einzige Zweig seines
//!   Bausteins) steht gern links neben allem.
//! - Elemente ohne Symbol, die Größen der Teile verwenden (ein Block als Messgerät),
//!   stehen rechts daneben; ihre Linien laufen rechtwinklig an den Knoten des Platzes.
//!
//! Gelingt die Zerlegung nicht (Brücken, Teile mit mehr als zwei Plätzen, Blöcke zwischen
//! Teilen), bleibt es bei der Anordnung nach Spalten ([`super::schaltplan`]).

#![expect(
    clippy::many_single_char_names,
    reason = "Graphen und Geometrie: Knoten s, t, v, w; Kasten k, Mitte m; Zellen x, y"
)]

use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use protokoll::{Drehung, Kasten, Platzlage, Wegpunkt};

use super::{BLOCK_EINZUG, Form, Kante, Knoten, Knotenpunkt, to_f64};

/// Punkt im Bild.
type Punkt = (f64, f64);
/// Je Klemme (Teil, Platz): Platzpunkt und Anschlussstelle an der Schiene.
type Klemmen = HashMap<(usize, usize), (Punkt, Punkt)>;
/// Strecke einer Linie eines Knotens.
type Segment = (usize, Punkt, Punkt);

/// Seitenlänge des Kastens eines Teils mit Symbol.
const SEITE: f64 = protokoll::SYMBOL_KASTEN;
/// Mittenabstand nebeneinander stehender Zweige, wenn die Achse senkrecht ist (Platz für
/// die Texte links und rechts eines gedrehten Symbols).
const QUER_SENKRECHT: f64 = 200.0;
/// Mittenabstand der Schienen, wenn die Achse senkrecht ist.
const LAENGS_SENKRECHT: f64 = 180.0;
/// Wie oben bei waagrechter Achse.
const QUER_WAAGRECHT: f64 = 170.0;
const LAENGS_WAAGRECHT: f64 = 200.0;
/// Abstand eines Abschlusses am Ende einer Schiene vom letzten Platz an ihr.
const ENDABSTAND: f64 = 90.0;
/// Abstand der Messelemente rechts vom Schaltplan.
const NEBEN: f64 = 70.0;
/// Raster für die Linien der Messelemente.
const RASTER: f64 = 10.0;
/// Höchstens so viele Teile zeichnet dieses Modul (sonst Spalten).
const HOECHSTENS: usize = 300;
/// Höchstens so viele Messelemente.
const MESS_HOECHSTENS: usize = 16;
/// Bis zu so vielen Knoten werden alle Paare `s`, `t` versucht.
const ALLE_PAARE_BIS: usize = 40;

/// Kosten.
const DREHEN: f64 = 1000.0;
const SPIEGELN: f64 = 300.0;
const AM_ENDE: f64 = 100.0;
const STUMMEL: f64 = 100.0;
const OHNE_BEZUG: f64 = 400.0;
const QUELLE_LINKS: f64 = -150.0;
/// Je Zweig zwischen `s` und `t`, wenn an beiden ein Abschluss hängt: Die Kette zwischen
/// zwei Abschlüssen (Wand und Kraft, innen und außen) steht längs der Achse.
const KETTE: f64 = -200.0;

/// Ergebnis für eine Gruppe, in Lagekoordinaten ab (0, 0).
pub(super) struct Netzbild {
    /// Je Element der Gruppe: Nummer, Kasten, Plätze, Drehung.
    pub(super) elemente: Vec<(usize, Kasten, Vec<Platzlage>, Drehung)>,
    /// Je Verbindung der Gruppe: Nummer und Linienzug.
    pub(super) wege: Vec<(usize, Vec<Wegpunkt>)>,
    pub(super) abzweige: Vec<Knotenpunkt>,
    pub(super) breite: f64,
    pub(super) hoehe: f64,
}

/// Richtung im Bild.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Richtung {
    Oben,
    Unten,
    Links,
    Rechts,
}

/// Richtung eines Punkts des Felds von der Mitte aus (zu welchem Rand er gehört).
fn richtung((x, y): (i32, i32)) -> Richtung {
    if x.abs() >= y.abs() {
        if x < 0 {
            Richtung::Links
        } else {
            Richtung::Rechts
        }
    } else if y < 0 {
        Richtung::Oben
    } else {
        Richtung::Unten
    }
}

/// Richtung in der Zeichnung: längs zur Quelle `s` (−) oder zu `t` (+), quer (−/+).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Abstrakt {
    ZuS,
    ZuT,
    QuerMinus,
    QuerPlus,
}

/// Wie die Zeichnung (quer `b`, längs `d`) ins Bild kommt.
#[expect(
    clippy::enum_variant_names,
    reason = "die Lage von `t` unterscheidet die Achsen"
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Achse {
    /// `t` unten: x = b, y = d.
    TUnten,
    /// `t` links: x = −d, y = b.
    TLinks,
    /// `t` rechts: x = d, y = b.
    TRechts,
    /// `t` oben: x = b, y = −d.
    TOben,
}

impl Achse {
    const ALLE: [Self; 4] = [Self::TUnten, Self::TLinks, Self::TRechts, Self::TOben];

    fn senkrecht(self) -> bool {
        matches!(self, Self::TUnten | Self::TOben)
    }

    fn quer(self) -> f64 {
        if self.senkrecht() {
            QUER_SENKRECHT
        } else {
            QUER_WAAGRECHT
        }
    }

    fn laengs(self) -> f64 {
        if self.senkrecht() {
            LAENGS_SENKRECHT
        } else {
            LAENGS_WAAGRECHT
        }
    }

    /// Bildpunkt (vor dem Verschieben) zu quer `b`, längs `d`.
    fn bild(self, b: f64, d: f64) -> (f64, f64) {
        match self {
            Self::TUnten => (b, d),
            Self::TOben => (b, -d),
            Self::TRechts => (d, b),
            Self::TLinks => (-d, b),
        }
    }

    /// Richtung im Bild zu einer Richtung der Zeichnung.
    fn im_bild(self, a: Abstrakt) -> Richtung {
        use Abstrakt::{QuerMinus, QuerPlus, ZuS, ZuT};
        use Richtung::{Links, Oben, Rechts, Unten};
        match (self, a) {
            (Self::TUnten, ZuS)
            | (Self::TOben, ZuT)
            | (Self::TLinks | Self::TRechts, QuerMinus) => Oben,
            (Self::TUnten, ZuT) | (Self::TOben, ZuS) | (Self::TLinks | Self::TRechts, QuerPlus) => {
                Unten
            }
            (Self::TUnten | Self::TOben, QuerMinus)
            | (Self::TRechts, ZuS)
            | (Self::TLinks, ZuT) => Links,
            (Self::TUnten | Self::TOben, QuerPlus) | (Self::TRechts, ZuT) | (Self::TLinks, ZuS) => {
                Rechts
            }
        }
    }
}

/// Ein Zweig: Teil mit zwei Plätzen zwischen zwei Knoten.
#[derive(Debug, Clone, Copy)]
struct Zweig {
    teil: usize,
    /// Plätze (Nummern im Teil) und ihre Knoten.
    plaetze: [(usize, usize); 2],
}

/// Ein Abschluss: Teil mit einem Platz an einem Knoten.
#[derive(Debug, Clone, Copy)]
struct Abschluss {
    teil: usize,
    platz: usize,
    netz: usize,
}

/// Baum der Zerlegung.
#[derive(Debug, Clone)]
enum Bau {
    Zweig(usize),
    /// Abschluss als Stummel von `a` zu `t` (oder zu `s`, dann hängt er nach oben).
    Stummel(usize),
    /// Teile von `a` nach `b`.
    Reihe(Vec<usize>),
    Parallel(Vec<usize>),
}

#[derive(Debug, Clone)]
struct Glied {
    bau: Bau,
    a: usize,
    b: usize,
    /// Kleinste Nummer eines Teils darin (Reihenfolge des Texts).
    erstes: usize,
    /// Ob die Quelle darin direkt ist (für die Reihenfolge der Parallelen).
    quelle: bool,
    stummel: bool,
}

/// Was die Gruppe ausmacht.
struct Netz {
    zweige: Vec<Zweig>,
    abschluesse: Vec<Abschluss>,
    knotenzahl: usize,
    /// Die Quelle: der erste Zweig, dessen Baustein unter den Zweigen sonst nicht vorkommt.
    quelle: Option<usize>,
    /// Messelemente (ohne Symbol) und ihre Verbindungen: (Kante, Element, Teil, Platz).
    mess: Vec<(usize, usize, usize, usize)>,
    /// Klemme (Teil, Platz) → Knoten.
    klemme: HashMap<(usize, usize), usize>,
    /// Verbindungen zwischen Klemmen (Nummer der Kante).
    leitungen: Vec<usize>,
    teile: Vec<usize>,
    messelemente: Vec<usize>,
}

fn symbolort(knoten: &[Knoten], teil: usize, platz: usize) -> Option<(i32, i32)> {
    match &knoten.get(teil)?.form {
        Form::Teil(t) if t.symbol => t.plaetze.get(platz)?.symbolort,
        _ => None,
    }
}

fn teilform(knoten: &[Knoten], teil: usize) -> Option<&super::Teilform> {
    match &knoten.get(teil)?.form {
        Form::Teil(t) if t.symbol => Some(t),
        _ => None,
    }
}

/// Liest die Gruppe `glieder`; `None`, wenn sie kein reiner Schaltplan ist.
#[expect(clippy::too_many_lines, reason = "Prüfungen der Gruppe hintereinander")]
fn lies(knoten: &[Knoten], kanten: &[Kante], glieder: &[usize]) -> Option<Netz> {
    let drin: HashSet<usize> = glieder.iter().copied().collect();
    let ist_teil = |u: usize| teilform(knoten, u).is_some();
    let teile: Vec<usize> = glieder.iter().copied().filter(|&u| ist_teil(u)).collect();
    let messelemente: Vec<usize> = glieder.iter().copied().filter(|&u| !ist_teil(u)).collect();
    if teile.len() < 2 || teile.len() > HOECHSTENS || messelemente.len() > MESS_HOECHSTENS {
        return None;
    }
    let mut leitungen = Vec::new();
    let mut mess = Vec::new();
    let mut paare: Vec<((usize, usize), (usize, usize))> = Vec::new();
    for (i, k) in kanten.iter().enumerate() {
        if !drin.contains(&k.a.knoten) || !drin.contains(&k.b.knoten) {
            continue;
        }
        if k.a.knoten == k.b.knoten {
            return None;
        }
        match (ist_teil(k.a.knoten), ist_teil(k.b.knoten)) {
            (true, true) => {
                let (pa, pb) = (k.a.platz?, k.b.platz?);
                symbolort(knoten, k.a.knoten, pa)?;
                symbolort(knoten, k.b.knoten, pb)?;
                leitungen.push(i);
                paare.push(((k.a.knoten, pa), (k.b.knoten, pb)));
            }
            (false, true) => {
                let p = k.b.platz?;
                symbolort(knoten, k.b.knoten, p)?;
                mess.push((i, k.a.knoten, k.b.knoten, p));
            }
            (true, false) => {
                let p = k.a.platz?;
                symbolort(knoten, k.a.knoten, p)?;
                mess.push((i, k.b.knoten, k.a.knoten, p));
            }
            (false, false) => return None,
        }
    }
    // Knoten: Klemmen, die sich treffen.
    let mut klemmen: Vec<(usize, usize)> = Vec::new();
    for &u in &teile {
        let t = teilform(knoten, u)?;
        for (p, pf) in t.plaetze.iter().enumerate() {
            if pf.symbolort.is_some() {
                klemmen.push((u, p));
            }
        }
    }
    let nr: HashMap<(usize, usize), usize> =
        klemmen.iter().enumerate().map(|(i, &k)| (k, i)).collect();
    let mut eltern: Vec<usize> = (0..klemmen.len()).collect();
    for (x, y) in &paare {
        let (Some(&a), Some(&b)) = (nr.get(x), nr.get(y)) else {
            return None;
        };
        vereinige(&mut eltern, a, b);
    }
    let mut netz_von: BTreeMap<usize, usize> = BTreeMap::new();
    let mut klemme = HashMap::new();
    for (i, &k) in klemmen.iter().enumerate() {
        let w = wurzel(&mut eltern, i);
        let n = netz_von.len();
        let id = *netz_von.entry(w).or_insert(n);
        klemme.insert(k, id);
    }
    let mut zweige = Vec::new();
    let mut abschluesse = Vec::new();
    for &u in &teile {
        let t = teilform(knoten, u)?;
        let eigene: Vec<usize> = (0..t.plaetze.len())
            .filter(|p| t.plaetze.get(*p).is_some_and(|pf| pf.symbolort.is_some()))
            .collect();
        match eigene.as_slice() {
            [p] => abschluesse.push(Abschluss {
                teil: u,
                platz: *p,
                netz: *klemme.get(&(u, *p))?,
            }),
            [p, q] => {
                let (a, b) = (*klemme.get(&(u, *p))?, *klemme.get(&(u, *q))?);
                if a == b {
                    return None;
                }
                zweige.push(Zweig {
                    teil: u,
                    plaetze: [(*p, a), (*q, b)],
                });
            }
            _ => return None,
        }
    }
    if zweige.is_empty() {
        return None;
    }
    // Messelemente verbinden nur Teile, nicht einander.
    let quelle = {
        let mut zahl: HashMap<&str, usize> = HashMap::new();
        for z in &zweige {
            if let Some(t) = teilform(knoten, z.teil) {
                *zahl.entry(t.baustein.as_str()).or_default() += 1;
            }
        }
        zweige.iter().position(|z| {
            teilform(knoten, z.teil)
                .is_some_and(|t| zahl.get(t.baustein.as_str()).copied() == Some(1))
        })
    };
    Some(Netz {
        zweige,
        abschluesse,
        knotenzahl: netz_von.len(),
        quelle,
        mess,
        klemme,
        leitungen,
        teile,
        messelemente,
    })
}

/// Zerlegt das Netz zwischen `s` und `t` mit den Stummeln `stummel` (Abschlüsse) in Reihen
/// und Parallelen. Gibt die Glieder und die Wurzel.
#[expect(
    clippy::too_many_lines,
    reason = "Zusammenlegen von Reihen und Parallelen in einer Schleife"
)]
fn zerlege(
    netz: &Netz,
    s: usize,
    t: usize,
    stummel: &[(usize, bool)],
) -> Option<(Vec<Glied>, usize)> {
    let mut glieder: Vec<Glied> = Vec::new();
    for (i, z) in netz.zweige.iter().enumerate() {
        glieder.push(Glied {
            bau: Bau::Zweig(i),
            a: z.plaetze[0].1,
            b: z.plaetze[1].1,
            erstes: z.teil,
            quelle: netz.quelle == Some(i),
            stummel: false,
        });
    }
    for &(j, nach_s) in stummel {
        let ab = netz.abschluesse.get(j)?;
        glieder.push(Glied {
            bau: Bau::Stummel(j),
            a: ab.netz,
            b: if nach_s { s } else { t },
            erstes: ab.teil,
            quelle: false,
            stummel: true,
        });
    }
    let mut aktiv: Vec<usize> = (0..glieder.len()).collect();
    loop {
        if aktiv
            .iter()
            .any(|&g| glieder.get(g).is_some_and(|x| x.a == x.b))
        {
            return None;
        }
        if let [g] = aktiv.as_slice() {
            let x = glieder.get(*g)?;
            return ((x.a == s && x.b == t) || (x.a == t && x.b == s)).then_some((glieder, *g));
        }
        // Parallele.
        let mut paare: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for &g in &aktiv {
            let x = glieder.get(g)?;
            paare
                .entry((x.a.min(x.b), x.a.max(x.b)))
                .or_default()
                .push(g);
        }
        if paare.values().any(|l| l.len() > 1) {
            let mut neu = Vec::with_capacity(aktiv.len());
            for ((a, b), mut l) in paare {
                if l.len() == 1 {
                    neu.extend(l);
                    continue;
                }
                l.sort_by_key(|&g| {
                    glieder.get(g).map_or((true, true, usize::MAX), |x| {
                        (!x.quelle, x.stummel, x.erstes)
                    })
                });
                let erstes = l
                    .iter()
                    .filter_map(|&g| glieder.get(g).map(|x| x.erstes))
                    .min()
                    .unwrap_or(usize::MAX);
                let quelle = l.iter().any(|&g| glieder.get(g).is_some_and(|x| x.quelle));
                let stummel = l.iter().all(|&g| glieder.get(g).is_some_and(|x| x.stummel));
                neu.push(glieder.len());
                glieder.push(Glied {
                    bau: Bau::Parallel(l),
                    a,
                    b,
                    erstes,
                    quelle,
                    stummel,
                });
            }
            aktiv = neu;
            continue;
        }
        // Reihe über einen Knoten mit zwei Gliedern (nicht `s`, `t`).
        let mut grad: HashMap<usize, Vec<usize>> = HashMap::new();
        for &g in &aktiv {
            let x = glieder.get(g)?;
            grad.entry(x.a).or_default().push(g);
            grad.entry(x.b).or_default().push(g);
        }
        let mut mitte: Vec<(&usize, &Vec<usize>)> = grad
            .iter()
            .filter(|(v, l)| **v != s && **v != t && l.len() <= 2)
            .collect();
        mitte.sort_by_key(|(v, _)| **v);
        let &(&w, l) = mitte.first()?;
        let [g1, g2] = l.as_slice() else {
            return None;
        };
        let (g1, g2) = (*g1, *g2);
        let (x1, x2) = (glieder.get(g1)?.clone(), glieder.get(g2)?.clone());
        let ende1 = if x1.a == w { x1.b } else { x1.a };
        let ende2 = if x2.a == w { x2.b } else { x2.a };
        // Reihenfolge: erst das Glied an ende1, dann über w das an ende2. Innere Reihen
        // waren von ihrem a nach b geordnet; die Richtung jedes Teils bestimmt die
        // Zeichnung aus seinen Enden.
        let mut geordnet = Vec::new();
        for (g, x) in [(g1, &x1), (g2, &x2)] {
            let innen: Vec<usize> = match &x.bau {
                Bau::Reihe(i) => i.clone(),
                _ => vec![g],
            };
            // x läuft von x.a nach x.b; für g1 soll es von ende1 nach w laufen.
            let vorwaerts = if g == g1 { x.a == ende1 } else { x.a == w };
            if vorwaerts {
                geordnet.extend(innen);
            } else {
                geordnet.extend(innen.into_iter().rev());
            }
        }
        let neu = glieder.len();
        glieder.push(Glied {
            bau: Bau::Reihe(geordnet),
            a: ende1,
            b: ende2,
            erstes: x1.erstes.min(x2.erstes),
            quelle: false,
            stummel: false,
        });
        aktiv.retain(|&g| g != g1 && g != g2);
        aktiv.push(neu);
    }
}

/// Größe eines Glieds in Zellen: quer, längs.
fn groesse(glieder: &[Glied], g: usize) -> (usize, usize) {
    match glieder.get(g).map(|x| &x.bau) {
        Some(Bau::Reihe(l)) => l.iter().fold((0, 0), |(b, d), &c| {
            let (cb, cd) = groesse(glieder, c);
            (b.max(cb), d + cd)
        }),
        Some(Bau::Parallel(l)) => l.iter().fold((0, 0), |(b, d), &c| {
            let (cb, cd) = groesse(glieder, c);
            (b + cb, d.max(cd))
        }),
        _ => (1, 1),
    }
}

/// Ein gesetztes Teil in der Zeichnung: Mitte (quer, längs in Zellen), Klemmen oben
/// (zu `s`) und unten mit den Längen ihrer Schienen.
#[derive(Debug, Clone, Copy)]
struct Gesetzt {
    glied: usize,
    b: f64,
    d: f64,
    /// Knoten zu `s` hin und seine Schiene (längs).
    oben: (usize, f64),
    /// Knoten zu `t` hin und seine Schiene; bei einem Stummel ohne.
    unten: Option<(usize, f64)>,
    /// Ein Stummel zu `s` hin: Er hängt an `oben` von unten (an der Schiene `oben.1`).
    hoch: bool,
}

/// Setzt das Glied `g` mit Knoten `oben` zu `s` hin in die Zellen ab quer `b0`, längs
/// `d0`..`d1`.
fn setze(
    glieder: &[Glied],
    g: usize,
    oben: usize,
    b0: f64,
    d0: f64,
    d1: f64,
    aus: &mut Vec<Gesetzt>,
) {
    let Some(x) = glieder.get(g) else { return };
    let unten = if x.a == oben { x.b } else { x.a };
    match &x.bau {
        Bau::Zweig(_) => aus.push(Gesetzt {
            glied: g,
            b: b0 + 0.5,
            d: f64::midpoint(d0, d1),
            oben: (oben, d0),
            unten: Some((unten, d1)),
            hoch: false,
        }),
        // Ein Stummel hängt an seinem Knoten `a`: oben (zu `t` hin) oder unten (zu `s`).
        Bau::Stummel(_) if x.a == oben => aus.push(Gesetzt {
            glied: g,
            b: b0 + 0.5,
            d: d0 + 0.5,
            oben: (oben, d0),
            unten: None,
            hoch: false,
        }),
        Bau::Stummel(_) => aus.push(Gesetzt {
            glied: g,
            b: b0 + 0.5,
            d: d1 - 0.5,
            oben: (x.a, d1),
            unten: None,
            hoch: true,
        }),
        Bau::Parallel(l) => {
            let mut b = b0;
            for &c in l {
                setze(glieder, c, oben, b, d0, d1, aus);
                b += to_f64(groesse(glieder, c).0);
            }
        }
        Bau::Reihe(l) => {
            let summe: usize = l.iter().map(|&c| groesse(glieder, c).1).sum();
            let mass = (d1 - d0) / to_f64(summe.max(1));
            let mut d = d0;
            let mut jetzt = oben;
            // Die Reihe ist von `a` nach `b` geordnet.
            let folge: Vec<usize> = if x.a == oben {
                l.clone()
            } else {
                l.iter().rev().copied().collect()
            };
            for c in folge {
                let h = to_f64(groesse(glieder, c).1) * mass;
                setze(glieder, c, jetzt, b0, d, d + h, aus);
                if let Some(y) = glieder.get(c) {
                    jetzt = if y.a == jetzt { y.b } else { y.a };
                }
                d += h;
            }
        }
    }
}

/// Auf das Raster gerundet.
fn rund(x: f64) -> f64 {
    (x / RASTER).round() * RASTER
}

/// Wie ein Abschluss an `s` oder `t` steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Abschlusslage {
    /// Hinter der Schiene (an `t` jenseits, an `s` davor).
    Jenseits,
    /// Am Ende der Schiene (quer minus oder plus).
    Ende(bool),
    /// Als Stummel in der Zeichnung.
    Stummel,
}

/// Eine fertige Zeichnung (vor dem Verschieben ins Band).
struct Entwurf {
    kosten: f64,
    /// Je Teil: Mitte im Bild, Drehung.
    teile: Vec<(usize, (f64, f64), Drehung)>,
    /// Je Knoten seine Schiene: Anfang und Ende im Bild (quer), Lage längs; leer, wenn
    /// der Knoten nur einen Platz hat.
    klemmen: Klemmen,
}

/// Wählt die Drehung, unter der die Plätze `p` und `q` in die Richtungen `rp` und `rq`
/// zeigen; zuerst die, unter der Texte gut stehen.
fn drehung_fuer(ziele: &[((i32, i32), Richtung)], senkrecht: bool) -> Option<Drehung> {
    let folge: [Drehung; 8] = if senkrecht {
        [
            Drehung::neu(1, false),
            Drehung::neu(1, true),
            Drehung::neu(3, false),
            Drehung::neu(3, true),
            Drehung::neu(0, false),
            Drehung::neu(0, true),
            Drehung::neu(2, false),
            Drehung::neu(2, true),
        ]
    } else {
        Drehung::ALLE
    };
    folge.into_iter().find(|d| {
        ziele
            .iter()
            .all(|(ort, r)| richtung(d.wende_feld(*ort)) == *r)
    })
}

/// Kosten einer Drehung eines Abschlusses.
fn drehkosten(d: Drehung) -> f64 {
    if d.ist_keine() {
        0.0
    } else if d.viertel == 0 {
        SPIEGELN
    } else {
        DREHEN
    }
}

/// Der Abschluss in Richtung `r` zeigend, möglichst ungedreht.
fn abschluss_drehung(ort: (i32, i32), r: Richtung) -> Drehung {
    [
        Drehung::neu(0, false),
        Drehung::neu(0, true),
        Drehung::neu(1, false),
        Drehung::neu(3, false),
        Drehung::neu(2, false),
        Drehung::neu(1, true),
        Drehung::neu(3, true),
        Drehung::neu(2, true),
    ]
    .into_iter()
    .find(|d| richtung(d.wende_feld(ort)) == r)
    .unwrap_or_default()
}

/// Bildpunkt eines Platzes eines Teils mit Mitte `m` unter Drehung `d`.
fn platzpunkt(m: (f64, f64), ort: (i32, i32), d: Drehung) -> (f64, f64) {
    let (x, y) = d.wende((f64::from(ort.0), f64::from(ort.1)));
    (m.0 + x / 200.0 * SEITE, m.1 + y / 200.0 * SEITE)
}

/// Entwirft die Zeichnung für `s`, `t` und eine Achse.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "Setzen, Abschlüsse und Kosten einer Zeichnung hängen zusammen"
)]
fn entwirf(
    knoten: &[Knoten],
    netz: &Netz,
    s: usize,
    t: usize,
    achse: Achse,
    glieder_basis: &[Glied],
    wurzel_basis: usize,
    zwischen: &[(usize, bool)],
) -> Option<Entwurf> {
    let (qb, qd) = (achse.quer(), achse.laengs());
    let mut kosten = 0.0;
    let mut glieder = glieder_basis.to_vec();
    let mut wurzel = wurzel_basis;
    // Abschlüsse an s und t: Lage nach der Richtung ihres Platzes.
    let mut an_s: Vec<(usize, Abschlusslage, Drehung)> = Vec::new();
    let mut an_t: Vec<(usize, Abschlusslage, Drehung)> = Vec::new();
    let mut s_stummel = Vec::new();
    let mut enden_t = [false, false];
    let mut enden_s = [false, false];
    for (j, ab) in netz.abschluesse.iter().enumerate() {
        let ort = symbolort(knoten, ab.teil, ab.platz)?;
        let r = richtung(ort);
        let ist = |a: Abstrakt| achse.im_bild(a) == r;
        if ab.netz == t {
            let (lage, zu) = if ist(Abstrakt::ZuS) {
                (Abschlusslage::Jenseits, Abstrakt::ZuS)
            } else if ist(Abstrakt::QuerPlus) && !enden_t[0] {
                enden_t[0] = true;
                (Abschlusslage::Ende(false), Abstrakt::QuerPlus)
            } else if ist(Abstrakt::QuerMinus) && !enden_t[1] {
                enden_t[1] = true;
                (Abschlusslage::Ende(true), Abstrakt::QuerMinus)
            } else {
                (Abschlusslage::Jenseits, Abstrakt::ZuS)
            };
            let d = abschluss_drehung(ort, achse.im_bild(zu));
            kosten += drehkosten(d)
                + if matches!(lage, Abschlusslage::Ende(_)) {
                    AM_ENDE
                } else {
                    0.0
                };
            an_t.push((j, lage, d));
        } else if ab.netz == s {
            let (lage, zu) = if ist(Abstrakt::ZuT) {
                (Abschlusslage::Jenseits, Abstrakt::ZuT)
            } else if ist(Abstrakt::ZuS) {
                (Abschlusslage::Stummel, Abstrakt::ZuS)
            } else if ist(Abstrakt::QuerPlus) && !enden_s[0] {
                enden_s[0] = true;
                (Abschlusslage::Ende(false), Abstrakt::QuerPlus)
            } else if ist(Abstrakt::QuerMinus) && !enden_s[1] {
                enden_s[1] = true;
                (Abschlusslage::Ende(true), Abstrakt::QuerMinus)
            } else {
                (Abschlusslage::Stummel, Abstrakt::ZuS)
            };
            let d = abschluss_drehung(ort, achse.im_bild(zu));
            kosten += drehkosten(d)
                + match lage {
                    Abschlusslage::Ende(_) => AM_ENDE,
                    Abschlusslage::Stummel => STUMMEL,
                    Abschlusslage::Jenseits => 0.0,
                };
            if lage == Abschlusslage::Stummel {
                s_stummel.push(j);
            }
            an_s.push((j, lage, d));
        }
    }
    // Stummel an s: parallel neben allem.
    if !s_stummel.is_empty() {
        let mut l = vec![wurzel];
        for &j in &s_stummel {
            let ab = netz.abschluesse.get(j)?;
            l.push(glieder.len());
            glieder.push(Glied {
                bau: Bau::Stummel(j),
                a: s,
                b: t,
                erstes: ab.teil,
                quelle: false,
                stummel: true,
            });
        }
        let erstes = glieder.get(wurzel)?.erstes;
        wurzel = glieder.len();
        glieder.push(Glied {
            bau: Bau::Parallel(l),
            a: s,
            b: t,
            erstes,
            quelle: false,
            stummel: false,
        });
    }
    for &(j, nach_s) in zwischen {
        let ort = symbolort(
            knoten,
            netz.abschluesse.get(j)?.teil,
            netz.abschluesse.get(j)?.platz,
        )?;
        let zu = if nach_s { Abstrakt::ZuT } else { Abstrakt::ZuS };
        let d = abschluss_drehung(ort, achse.im_bild(zu));
        kosten += STUMMEL + drehkosten(d);
    }
    let (breite, tiefe) = groesse(&glieder, wurzel);
    let mut gesetzt = Vec::new();
    setze(&glieder, wurzel, s, 0.0, 0.0, to_f64(tiefe), &mut gesetzt);
    // Quelle links neben allem?
    if let Some(q) = netz.quelle
        && let Some(Bau::Parallel(l)) = glieder.get(wurzel).map(|x| &x.bau)
        && l.iter()
            .any(|&c| matches!(glieder.get(c).map(|x| &x.bau), Some(Bau::Zweig(z)) if *z == q))
    {
        kosten += QUELLE_LINKS;
    }
    let mut teile: Vec<(usize, (f64, f64), Drehung)> = Vec::new();
    // Je Klemme: Platzpunkt und Anschlusspunkt an der Schiene (im Bild).
    let mut klemmen: Klemmen = HashMap::new();
    // Je Knoten die Anschlusspunkte quer an seiner Schiene (für Abschlüsse).
    let mut schiene: HashMap<usize, (f64, Vec<f64>)> = HashMap::new();
    for g in &gesetzt {
        let mitte_q = rund(g.b * qb);
        let mitte_l = rund(g.d * qd);
        let m = achse.bild(mitte_q, mitte_l);
        match glieder.get(g.glied).map(|x| &x.bau) {
            Some(Bau::Zweig(z)) => {
                let zw = netz.zweige.get(*z)?;
                let (unten_netz, unten_d) = g.unten?;
                let (po, pu) = if zw.plaetze[0].1 == g.oben.0 {
                    (zw.plaetze[0].0, zw.plaetze[1].0)
                } else {
                    (zw.plaetze[1].0, zw.plaetze[0].0)
                };
                let (oo, ou) = (
                    symbolort(knoten, zw.teil, po)?,
                    symbolort(knoten, zw.teil, pu)?,
                );
                // Eine Drehung aus dem Text gilt vor der eigenen Wahl.
                let dreh = match knoten.get(zw.teil).and_then(|k| k.drehung) {
                    Some(d) => d,
                    None => drehung_fuer(
                        &[
                            (oo, achse.im_bild(Abstrakt::ZuS)),
                            (ou, achse.im_bild(Abstrakt::ZuT)),
                        ],
                        achse.senkrecht(),
                    )?,
                };
                teile.push((zw.teil, m, dreh));
                for (p, ort, netz_nr, dl) in
                    [(po, oo, g.oben.0, g.oben.1), (pu, ou, unten_netz, unten_d)]
                {
                    let pp = platzpunkt(m, ort, dreh);
                    let schiene_l = rund(dl * qd);
                    // quer des Platzes
                    let quer = if achse.senkrecht() { pp.0 } else { pp.1 };
                    let an = achse.bild(quer, schiene_l);
                    let an = if achse.senkrecht() {
                        (pp.0, an.1)
                    } else {
                        (an.0, pp.1)
                    };
                    klemmen.insert((zw.teil, p), (pp, an));
                    let e = schiene.entry(netz_nr).or_insert((schiene_l, Vec::new()));
                    e.1.push(quer);
                }
            }
            Some(Bau::Stummel(j)) => {
                let ab = netz.abschluesse.get(*j)?;
                let ort = symbolort(knoten, ab.teil, ab.platz)?;
                let zu = if g.hoch { Abstrakt::ZuT } else { Abstrakt::ZuS };
                let dreh = knoten
                    .get(ab.teil)
                    .and_then(|k| k.drehung)
                    .unwrap_or_else(|| abschluss_drehung(ort, achse.im_bild(zu)));
                teile.push((ab.teil, m, dreh));
                let pp = platzpunkt(m, ort, dreh);
                let schiene_l = rund(g.oben.1 * qd);
                let quer = if achse.senkrecht() { pp.0 } else { pp.1 };
                let an = achse.bild(quer, schiene_l);
                let an = if achse.senkrecht() {
                    (pp.0, an.1)
                } else {
                    (an.0, pp.1)
                };
                klemmen.insert((ab.teil, ab.platz), (pp, an));
                schiene
                    .entry(g.oben.0)
                    .or_insert((schiene_l, Vec::new()))
                    .1
                    .push(quer);
            }
            _ => {}
        }
    }
    // Abschlüsse an s und t.
    for (liste, netz_nr, jenseits_d) in [(&an_t, t, to_f64(tiefe) * qd), (&an_s, s, 0.0)] {
        let (schiene_l, quer) = schiene
            .get(&netz_nr)
            .cloned()
            .unwrap_or((rund(jenseits_d), vec![0.5 * qb]));
        let mut quer = quer;
        quer.sort_by(f64::total_cmp);
        quer.dedup_by(|a, b| (*a - *b).abs() < 0.5);
        let lo = quer.first().copied().unwrap_or(0.0);
        let hi = quer.last().copied().unwrap_or(0.0);
        let mut jenseits_nr = 0_usize;
        let richtung_aussen = if netz_nr == t { 1.0 } else { -1.0 };
        for &(j, lage, dreh) in liste {
            let ab = netz.abschluesse.get(j)?;
            let ort = symbolort(knoten, ab.teil, ab.platz)?;
            // Platz relativ zur Mitte (quer, längs).
            let (px, py) = dreh.wende((f64::from(ort.0), f64::from(ort.1)));
            let (px, py) = (px / 200.0 * SEITE, py / 200.0 * SEITE);
            let (rel_q, rel_l) = match achse {
                Achse::TUnten => (px, py),
                Achse::TOben => (px, -py),
                Achse::TRechts => (py, px),
                Achse::TLinks => (py, -px),
            };
            let (platz_q, platz_l) = match lage {
                Abschlusslage::Jenseits => {
                    let q = quer.get(jenseits_nr).copied().unwrap_or_else(|| {
                        hi + to_f64(jenseits_nr + 1).max(to_f64(quer.len())) * qb
                            - to_f64(quer.len()) * qb
                    });
                    jenseits_nr += 1;
                    // Platz eine halbe Zelle jenseits der Schiene … der Kasten dahinter.
                    (q, schiene_l + richtung_aussen * (qd - SEITE) / 2.0)
                }
                Abschlusslage::Ende(plus) => {
                    let q = if plus {
                        hi + ENDABSTAND
                    } else {
                        lo - ENDABSTAND
                    };
                    (q, schiene_l)
                }
                Abschlusslage::Stummel => continue,
            };
            let mitte = achse.bild(rund(platz_q - rel_q), rund(platz_l - rel_l));
            teile.push((ab.teil, mitte, dreh));
            let pp = platzpunkt(mitte, ort, dreh);
            let an = achse.bild(platz_q, schiene_l);
            klemmen.insert((ab.teil, ab.platz), (pp, an));
        }
    }
    // Kosten: Fläche und Länge der Schienen.
    let flaeche = to_f64(breite) * to_f64(tiefe);
    let mut laenge = 0.0;
    for (_, quer) in schiene.values() {
        let lo = quer.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = quer.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        laenge += (hi - lo) / qb;
    }
    kosten += flaeche * 30.0 + laenge * 10.0;
    if netz.abschluesse.iter().any(|a| a.netz == s) && netz.abschluesse.iter().any(|a| a.netz == t)
    {
        kosten += KETTE * to_f64(abstand(netz, s, t));
    }
    if !netz.abschluesse.is_empty() && !netz.abschluesse.iter().any(|a| a.netz == t) {
        kosten += OHNE_BEZUG;
    }
    Some(Entwurf {
        kosten,
        teile,
        klemmen,
    })
}

/// Zahl der Zweige auf dem kürzesten Weg von `s` nach `t`.
fn abstand(netz: &Netz, s: usize, t: usize) -> usize {
    let mut weit = vec![usize::MAX; netz.knotenzahl];
    if let Some(x) = weit.get_mut(s) {
        *x = 0;
    }
    let mut schlange = std::collections::VecDeque::from([s]);
    while let Some(v) = schlange.pop_front() {
        let dv = weit.get(v).copied().unwrap_or(usize::MAX);
        for z in &netz.zweige {
            let [(_, a), (_, b)] = z.plaetze;
            let w = if a == v {
                b
            } else if b == v {
                a
            } else {
                continue;
            };
            if let Some(x) = weit.get_mut(w)
                && *x == usize::MAX
            {
                *x = dv + 1;
                schlange.push_back(w);
            }
        }
    }
    weit.get(t)
        .copied()
        .filter(|&d| d != usize::MAX)
        .unwrap_or(0)
}

/// Zeichnet die Gruppe `glieder` als Schaltplan; `None`, wenn sie keiner ist oder sich nicht
/// in Reihen und Parallelen zerlegen lässt.
#[expect(
    clippy::too_many_lines,
    reason = "Wahl der Zeichnung, Linien und Messelemente hintereinander"
)]
pub(super) fn zeichne(knoten: &[Knoten], kanten: &[Kante], glieder: &[usize]) -> Option<Netzbild> {
    let netz = lies(knoten, kanten, glieder)?;
    let n = netz.knotenzahl;
    if n < 2 {
        return None;
    }
    // Kandidaten für t: zuerst Knoten mit Abschluss (Reihenfolge des Texts), dann alle.
    let mut reihenfolge: Vec<usize> = Vec::new();
    let mut abs = netz.abschluesse.clone();
    abs.sort_by_key(|a| a.teil);
    for a in &abs {
        if !reihenfolge.contains(&a.netz) {
            reihenfolge.push(a.netz);
        }
    }
    let mit_abschluss = reihenfolge.len();
    let mut zweig_netze: Vec<usize> = Vec::new();
    for z in &netz.zweige {
        for (_, v) in z.plaetze {
            if !zweig_netze.contains(&v) {
                zweig_netze.push(v);
            }
        }
    }
    for &v in &zweig_netze {
        if !reihenfolge.contains(&v) {
            reihenfolge.push(v);
        }
    }
    let ts: Vec<usize> = if n <= ALLE_PAARE_BIS {
        reihenfolge.clone()
    } else {
        reihenfolge
            .iter()
            .copied()
            .take(mit_abschluss.max(3))
            .collect()
    };
    let mut bestes: Option<Entwurf> = None;
    for &t in &ts {
        for &s in &reihenfolge {
            if s == t || !zweig_netze.contains(&s) || !zweig_netze.contains(&t) {
                continue;
            }
            for achse in Achse::ALLE {
                // Ein Abschluss an einem Knoten dazwischen hängt zu `t` hin, wenn sein
                // Platz zu `s` zeigt, sonst zu `s` hin, wenn er zu `t` zeigt.
                let zwischen: Vec<(usize, bool)> = netz
                    .abschluesse
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.netz != s && a.netz != t)
                    .map(|(j, a)| {
                        let nach_s = symbolort(knoten, a.teil, a.platz)
                            .is_some_and(|o| richtung(o) == achse.im_bild(Abstrakt::ZuT));
                        (j, nach_s)
                    })
                    .collect();
                let Some((gl, wurzel)) = zerlege(&netz, s, t, &zwischen) else {
                    continue;
                };
                if let Some(e) = entwirf(knoten, &netz, s, t, achse, &gl, wurzel, &zwischen)
                    && bestes.as_ref().is_none_or(|b| e.kosten < b.kosten - 1e-9)
                {
                    bestes = Some(e);
                }
            }
        }
    }
    let entwurf = bestes?;
    // Ins Band verschieben.
    let halb = SEITE / 2.0;
    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for (_, m, _) in &entwurf.teile {
        x0 = x0.min(m.0 - halb);
        y0 = y0.min(m.1 - halb);
        x1 = x1.max(m.0 + halb);
        y1 = y1.max(m.1 + halb);
    }
    for (p, a) in entwurf.klemmen.values() {
        for q in [p, a] {
            x0 = x0.min(q.0);
            y0 = y0.min(q.1);
            x1 = x1.max(q.0);
            y1 = y1.max(q.1);
        }
    }
    // Platz für Texte am Rand (gedrehte Symbole tragen sie seitlich).
    let rand = 50.0;
    let dx = rand - x0;
    let dy = 20.0 - y0;
    let schiebe = |p: (f64, f64)| (p.0 + dx, p.1 + dy);
    let mut elemente = Vec::new();
    let mut kasten_von: HashMap<usize, Kasten> = HashMap::new();
    for &(u, m, dreh) in &entwurf.teile {
        let m = schiebe(m);
        let k = Kasten {
            x: m.0 - halb,
            y: m.1 - halb,
            breite: SEITE,
            hoehe: SEITE,
        };
        kasten_von.insert(u, k);
        let t = teilform(knoten, u)?;
        let zahl = t.plaetze.len();
        let plaetze = t
            .plaetze
            .iter()
            .enumerate()
            .map(|(nr, pf)| {
                if let Some(ort) = pf.symbolort {
                    let (x, y) = platzpunkt(m, ort, dreh);
                    let r = richtung(dreh.wende_feld(ort));
                    Platzlage {
                        x,
                        y,
                        links: r == Richtung::Links,
                        senkrecht: matches!(r, Richtung::Oben | Richtung::Unten),
                    }
                } else {
                    let (x, y, links) = protokoll::anschlussplatz(&k, nr, zahl);
                    Platzlage {
                        x,
                        y,
                        links,
                        senkrecht: false,
                    }
                }
            })
            .collect();
        elemente.push((u, k, plaetze, dreh));
    }
    if elemente.len() != netz.teile.len() {
        return None;
    }
    let klemmen: Klemmen = entwurf
        .klemmen
        .iter()
        .map(|(k, (p, a))| (*k, (schiebe(*p), schiebe(*a))))
        .collect();
    // Linien zwischen Klemmen: Platz, Schiene, Schiene, Platz.
    let mut wege = Vec::new();
    for &i in &netz.leitungen {
        let k = kanten.get(i)?;
        let (pa, aa) = *klemmen.get(&(k.a.knoten, k.a.platz?))?;
        let (pb, ab) = *klemmen.get(&(k.b.knoten, k.b.platz?))?;
        wege.push((i, super::kanal::glaette(&[pa, aa, ab, pb])));
    }
    // Knotenpunkte: wo sich an einem Knoten drei Linien treffen.
    let mut je_netz: HashMap<usize, Vec<(Punkt, Punkt)>> = HashMap::new();
    for (kl, &v) in &netz.klemme {
        if let Some(&pa) = klemmen.get(kl) {
            je_netz.entry(v).or_default().push(pa);
        }
    }
    let mut abzweige = Vec::new();
    let mut segmente: Vec<Segment> = Vec::new();
    for (&v, liste) in &je_netz {
        let mut liste = liste.clone();
        liste.sort_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.1.1.total_cmp(&b.1.1)));
        // Schiene: von der kleinsten zur größten Anschlussstelle.
        let (lo, hi) = (liste.first().map(|x| x.1), liste.last().map(|x| x.1));
        if let (Some(lo), Some(hi)) = (lo, hi)
            && (lo.0 - hi.0).abs() + (lo.1 - hi.1).abs() > 0.5
        {
            segmente.push((v, lo, hi));
        }
        for &(p, a) in &liste {
            if (p.0 - a.0).abs() + (p.1 - a.1).abs() > 0.5 {
                segmente.push((v, p, a));
            }
        }
        let mut stellen: Vec<(f64, f64)> = liste.iter().map(|x| x.1).collect();
        stellen.dedup_by(|a, b| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5);
        for st in stellen {
            let mut zahl = 0;
            if let (Some(lo), Some(hi)) = (lo, hi) {
                if (st.0 - lo.0).abs() + (st.1 - lo.1).abs() > 0.5 {
                    zahl += 1;
                }
                if (st.0 - hi.0).abs() + (st.1 - hi.1).abs() > 0.5 {
                    zahl += 1;
                }
            }
            zahl += liste
                .iter()
                .filter(|(p, a)| {
                    (a.0 - st.0).abs() < 0.5
                        && (a.1 - st.1).abs() < 0.5
                        && (p.0 - a.0).abs() + (p.1 - a.1).abs() > 0.5
                })
                .count();
            if zahl >= 3 {
                abzweige.push(Knotenpunkt {
                    ort: Wegpunkt { x: st.0, y: st.1 },
                    uebergabe: true,
                });
            }
        }
    }
    let mut breite = x1 + dx + rand;
    let mut hoehe = y1 + dy + 30.0;
    // Messelemente rechts daneben, auf der Höhe ihrer Knoten.
    if !netz.messelemente.is_empty() {
        let links_x = rund(breite + NEBEN);
        let mut ziele: Vec<(usize, f64)> = Vec::new();
        for &m in &netz.messelemente {
            let ys: Vec<f64> = netz
                .mess
                .iter()
                .filter(|x| x.1 == m)
                .filter_map(|x| klemmen.get(&(x.2, x.3)).map(|(_, a)| a.1))
                .collect();
            let y = if ys.is_empty() {
                0.0
            } else {
                ys.iter().sum::<f64>() / to_f64(ys.len())
            };
            ziele.push((m, y));
        }
        ziele.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        let mut unten = 0.0_f64;
        let mut neue_kaesten = Vec::new();
        for (m, y) in ziele {
            let e = knoten.get(m)?;
            let zahl = netz.mess.iter().filter(|x| x.1 == m).count();
            let h = e.hoehe.max(to_f64(zahl + 1) * 2.0 * RASTER);
            let top = rund((y - h / 2.0).max(unten));
            let k = Kasten {
                x: links_x,
                y: top,
                breite: e.breite,
                hoehe: h,
            };
            unten = top + h + 2.0 * RASTER;
            neue_kaesten.push((m, k));
            breite = breite.max(k.x + k.breite + 20.0);
            hoehe = hoehe.max(k.y + k.hoehe + 20.0);
        }
        let hindernisse: Vec<Kasten> = kasten_von
            .values()
            .copied()
            .chain(neue_kaesten.iter().map(|(_, k)| *k))
            .collect();
        let mut gitter = Gitter::neu(breite, hoehe, &hindernisse, &segmente);
        for (m, k) in &neue_kaesten {
            let einzug = if matches!(knoten.get(*m).map(|e| &e.form), Some(Form::Block)) {
                BLOCK_EINZUG
            } else {
                0.0
            };
            let mut linien: Vec<&(usize, usize, usize, usize)> =
                netz.mess.iter().filter(|x| x.1 == *m).collect();
            linien.sort_by(|a, b| {
                let ya = klemmen.get(&(a.2, a.3)).map_or(0.0, |x| x.1.1);
                let yb = klemmen.get(&(b.2, b.3)).map_or(0.0, |x| x.1.1);
                ya.total_cmp(&yb)
            });
            let schritt = (k.hoehe / to_f64(linien.len() + 1) / RASTER)
                .floor()
                .max(1.0)
                * RASTER;
            for (nr, &&(i, _, teil, platz)) in linien.iter().enumerate() {
                let ziel_netz = *netz.klemme.get(&(teil, platz))?;
                let start = (k.x + einzug, rund(k.y + schritt * to_f64(nr + 1)));
                let weg = gitter.suche(start, k.x, ziel_netz)?;
                if let Some(ende) = weg.last() {
                    abzweige.push(Knotenpunkt {
                        ort: Wegpunkt {
                            x: ende.0,
                            y: ende.1,
                        },
                        uebergabe: false,
                    });
                }
                gitter.belege(&weg);
                // Die Linie läuft vom Rand des Messelements (a) zum Knoten (b), gleich
                // wie herum die Verbindung steht.
                let kante = kanten.get(i)?;
                let mut punkte = weg;
                if kante.a.knoten != *m {
                    punkte.reverse();
                }
                wege.push((i, super::kanal::glaette(&punkte)));
            }
            elemente.push((*m, *k, Vec::new(), Drehung::default()));
        }
    }
    Some(Netzbild {
        elemente,
        wege,
        abzweige,
        breite,
        hoehe,
    })
}

/// Raster für die Linien der Messelemente: Kästen gesperrt, Linien der Knoten kreuzbar.
struct Gitter {
    nx: usize,
    ny: usize,
    /// Je Zelle: gesperrt, Knoten waagrecht, Knoten senkrecht.
    gesperrt: Vec<bool>,
    waag: Vec<Option<usize>>,
    senk: Vec<Option<usize>>,
    /// Belegt durch schon gelegte Messlinien.
    belegt: Vec<bool>,
}

impl Gitter {
    fn zelle(x: f64) -> Option<usize> {
        let z = (x / RASTER).round();
        if z < 0.0 {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "gerundet, nicht negativ, kleine Bildmaße"
        )]
        let z = z as usize;
        Some(z)
    }

    fn neu(breite: f64, hoehe: f64, kaesten: &[Kasten], segmente: &[Segment]) -> Self {
        let nx = Self::zelle(breite).unwrap_or(0) + 2;
        let ny = Self::zelle(hoehe).unwrap_or(0) + 2;
        let mut g = Self {
            nx,
            ny,
            gesperrt: vec![false; nx * ny],
            waag: vec![None; nx * ny],
            senk: vec![None; nx * ny],
            belegt: vec![false; nx * ny],
        };
        for k in kaesten {
            let (Some(xa), Some(xb), Some(ya), Some(yb)) = (
                Self::zelle(k.x.max(0.0)),
                Self::zelle(k.x + k.breite),
                Self::zelle(k.y.max(0.0)),
                Self::zelle(k.y + k.hoehe),
            ) else {
                continue;
            };
            for y in ya..=yb {
                for x in xa..=xb {
                    if let Some(c) = g.nr(x, y)
                        && let Some(z) = g.gesperrt.get_mut(c)
                    {
                        *z = true;
                    }
                }
            }
        }
        for &(v, a, b) in segmente {
            let (Some(xa), Some(xb), Some(ya), Some(yb)) = (
                Self::zelle(a.0.min(b.0)),
                Self::zelle(a.0.max(b.0)),
                Self::zelle(a.1.min(b.1)),
                Self::zelle(a.1.max(b.1)),
            ) else {
                continue;
            };
            for y in ya..=yb {
                for x in xa..=xb {
                    let Some(c) = g.nr(x, y) else { continue };
                    let feld = if ya == yb { &mut g.waag } else { &mut g.senk };
                    if let Some(z) = feld.get_mut(c) {
                        *z = Some(v);
                    }
                }
            }
        }
        g
    }

    fn nr(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.nx && y < self.ny).then(|| y * self.nx + x)
    }

    /// Kürzeste Linie (wenige Knicke) vom Punkt am linken Rand eines Messelements nach links
    /// hinaus bis an eine Linie des Knotens `ziel`.
    #[expect(
        clippy::too_many_lines,
        reason = "Dijkstra mit Richtung und Kosten in einem Stück"
    )]
    fn suche(&self, start: (f64, f64), rand_x: f64, ziel: usize) -> Option<Vec<(f64, f64)>> {
        const KNICK: u32 = 6;
        const KREUZ: u32 = 25;
        const NEBEN_BELEGT: u32 = 40;
        let sx = Self::zelle(rand_x)?.checked_sub(1)?;
        let sy = Self::zelle(start.1)?;
        // Richtungen: 0 links, 1 rechts, 2 oben, 3 unten.
        let schritte: [(isize, isize); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
        let zustaende = self.nx * self.ny * 4;
        let mut kosten = vec![u32::MAX; zustaende];
        let mut vorher = vec![usize::MAX; zustaende];
        let mut haufen = BinaryHeap::new();
        // Erst links neben dem Kasten, in Richtung links.
        let s0 = self.nr(sx, sy)? * 4;
        if let Some(k) = kosten.get_mut(s0) {
            *k = 0;
        }
        haufen.push(std::cmp::Reverse((0_u32, s0)));
        let mut gefunden = None;
        while let Some(std::cmp::Reverse((k, z))) = haufen.pop() {
            if kosten.get(z).copied() != Some(k) {
                continue;
            }
            let c = z / 4;
            let r = z % 4;
            let (x, y) = (c % self.nx, c / self.nx);
            let Some(&(ddx, ddy)) = schritte.get(r) else {
                continue;
            };
            for (nr, &(sx2, sy2)) in schritte.iter().enumerate() {
                // nicht umkehren
                if sx2 == -ddx && sy2 == -ddy {
                    continue;
                }
                let (Some(x2), Some(y2)) = (x.checked_add_signed(sx2), y.checked_add_signed(sy2))
                else {
                    continue;
                };
                let Some(c2) = self.nr(x2, y2) else { continue };
                if self.gesperrt.get(c2).copied().unwrap_or(true) {
                    continue;
                }
                let waagrecht = sy2 == 0;
                let w = self.waag.get(c2).copied().flatten();
                let s = self.senk.get(c2).copied().flatten();
                // Am Ziel?
                if w == Some(ziel) || s == Some(ziel) {
                    let nk = k + 1;
                    let z2 = c2 * 4 + nr;
                    if kosten.get(z2).is_none_or(|&alt| nk < alt) {
                        if let Some(x) = kosten.get_mut(z2) {
                            *x = nk;
                        }
                        if let Some(x) = vorher.get_mut(z2) {
                            *x = z;
                        }
                    }
                    if gefunden.is_none_or(|(gk, _)| nk < gk) {
                        gefunden = Some((nk, z2));
                    }
                    continue;
                }
                // Längs auf einer fremden Linie: verboten; quer: kreuzen.
                let mut schritt_kosten = 1;
                match (w, s) {
                    (Some(_), Some(_)) => continue,
                    (Some(_), None) if waagrecht => continue,
                    (None, Some(_)) if !waagrecht => continue,
                    (Some(_), None) | (None, Some(_)) => schritt_kosten += KREUZ,
                    (None, None) => {}
                }
                if self.belegt.get(c2).copied().unwrap_or(false) {
                    schritt_kosten += NEBEN_BELEGT;
                }
                if nr != r {
                    schritt_kosten += KNICK;
                }
                let nk = k.saturating_add(schritt_kosten);
                let z2 = c2 * 4 + nr;
                if kosten.get(z2).is_none_or(|&alt| nk < alt) {
                    if let Some(x) = kosten.get_mut(z2) {
                        *x = nk;
                    }
                    if let Some(x) = vorher.get_mut(z2) {
                        *x = z;
                    }
                    haufen.push(std::cmp::Reverse((nk, z2)));
                }
            }
            if let Some((gk, _)) = gefunden
                && k >= gk
            {
                break;
            }
        }
        let (_, mut z) = gefunden?;
        let mut punkte = Vec::new();
        loop {
            let c = z / 4;
            punkte.push((to_f64(c % self.nx) * RASTER, to_f64(c / self.nx) * RASTER));
            if z == s0 {
                break;
            }
            z = *vorher.get(z)?;
            if z == usize::MAX {
                return None;
            }
        }
        punkte.push(start);
        punkte.reverse();
        Some(punkte)
    }

    fn belege(&mut self, weg: &[(f64, f64)]) {
        for paar in weg.windows(2) {
            let [a, b] = paar else { continue };
            let (Some(xa), Some(xb), Some(ya), Some(yb)) = (
                Self::zelle(a.0.min(b.0)),
                Self::zelle(a.0.max(b.0)),
                Self::zelle(a.1.min(b.1)),
                Self::zelle(a.1.max(b.1)),
            ) else {
                continue;
            };
            for y in ya..=yb {
                for x in xa..=xb {
                    if let Some(c) = self.nr(x, y)
                        && let Some(z) = self.belegt.get_mut(c)
                    {
                        *z = true;
                    }
                }
            }
        }
    }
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

fn vereinige(eltern: &mut [usize], a: usize, b: usize) {
    let (x, y) = (wurzel(eltern, a), wurzel(eltern, b));
    if x != y {
        let (klein, gross) = (x.min(y), x.max(y));
        if let Some(e) = eltern.get_mut(gross) {
            *e = klein;
        }
    }
}
