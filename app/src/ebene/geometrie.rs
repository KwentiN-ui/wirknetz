//! Reine Geometrie des Ebenenbilds: Mitten, Umfänge, Linienzüge der Verbindungen, direkte
//! Linien bei ausgeblendeten Blöcken, Stummel. Alles in Koordinaten der Lage, ohne Fenster
//! und ohne Signale, damit es ohne Oberfläche testbar ist.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use protokoll::{Abzweigart, Ebenenelement, Ebenenlage, Kasten, Verbindungsart};

use crate::zeiger::Lagepunkt;

/// Ein Punkt der Lage aus zwei Zahlen.
#[must_use]
pub const fn punkt(x: f64, y: f64) -> Lagepunkt {
    Lagepunkt { x, y }
}

/// `p` um `d` verschoben.
#[must_use]
pub fn plus(p: Lagepunkt, d: (f64, f64)) -> Lagepunkt {
    punkt(p.x + d.0, p.y + d.1)
}

/// Abstand zweier Punkte.
#[must_use]
pub fn abstand(a: Lagepunkt, b: Lagepunkt) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Mitte eines Kastens.
#[must_use]
pub fn mitte(k: &Kasten) -> Lagepunkt {
    punkt(k.x + k.breite / 2.0, k.y + k.hoehe / 2.0)
}

/// Ob zwei Kästen sich schneiden (Ränder zählen mit).
#[must_use]
pub fn schneidet(a: &Kasten, b: &Kasten) -> bool {
    a.x <= b.x + b.breite && b.x <= a.x + a.breite && a.y <= b.y + b.hoehe && b.y <= a.y + a.hoehe
}

/// Ob `p` im Kasten liegt, um `rand` nach außen erweitert.
#[must_use]
pub fn enthaelt(k: &Kasten, p: Lagepunkt, rand: f64) -> bool {
    p.x >= k.x - rand
        && p.x <= k.x + k.breite + rand
        && p.y >= k.y - rand
        && p.y <= k.y + k.hoehe + rand
}

/// Kleinster Kasten um alle; `None` ohne Kästen.
#[must_use]
pub fn umfang(kaesten: impl IntoIterator<Item = Kasten>) -> Option<Kasten> {
    let mut it = kaesten.into_iter();
    let erster = it.next()?;
    let (mut x0, mut y0) = (erster.x, erster.y);
    let (mut x1, mut y1) = (erster.x + erster.breite, erster.y + erster.hoehe);
    for k in it {
        x0 = x0.min(k.x);
        y0 = y0.min(k.y);
        x1 = x1.max(k.x + k.breite);
        y1 = y1.max(k.y + k.hoehe);
    }
    Some(Kasten {
        x: x0,
        y: y0,
        breite: (x1 - x0).max(1.0),
        hoehe: (y1 - y0).max(1.0),
    })
}

/// Kleinster Kasten um Punkte; `None` ohne Punkte.
#[must_use]
pub fn umfang_punkte(punkte: &[Lagepunkt]) -> Option<Kasten> {
    umfang(punkte.iter().map(|p| Kasten {
        x: p.x,
        y: p.y,
        breite: 0.0,
        hoehe: 0.0,
    }))
}

/// Wie eine Linie aussieht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Linienart {
    /// Ein Block verwendet eine Größe (auch eine Größe in einem Teil).
    Kante,
    /// Fallblock fragt Auswahl ab, Spalte eines Katalogs (gestrichelt).
    Wahl,
    /// Übergabe an ein Teil (Akzentfarbe).
    Uebergabe,
}

impl Linienart {
    /// Die Art einer Verbindung.
    #[must_use]
    pub const fn von(art: &Verbindungsart) -> Self {
        match art {
            Verbindungsart::Port | Verbindungsart::Teilgroesse { .. } => Self::Kante,
            Verbindungsart::Wahl | Verbindungsart::Spalte => Self::Wahl,
            Verbindungsart::Uebergabe { .. } => Self::Uebergabe,
        }
    }

    /// Klasse im SVG.
    #[must_use]
    pub const fn klasse(self) -> &'static str {
        match self {
            Self::Kante => "kante",
            Self::Wahl => "kante wahl",
            Self::Uebergabe => "kante uebergabe",
        }
    }
}

/// Eine gezeichnete Verbindung: ihre Enden (Nummern der Knoten) und ihr Linienzug.
#[derive(Debug, Clone, PartialEq)]
pub struct Linie {
    /// Erstes Ende.
    pub a: usize,
    /// Zweites Ende.
    pub b: usize,
    /// Aussehen.
    pub art: Linienart,
    /// Von der Mitte (oder dem Platz am Rand) von `a` über die Wegpunkte des Dienstes zu
    /// `b`; mindestens zwei Lagepunkte.
    pub punkte: Vec<Lagepunkt>,
    /// Kasten um den Linienzug, zum Ausschneiden.
    pub umfang: Kasten,
}

impl Linie {
    /// Die Lagepunkte für das SVG-Attribut `points`; mit Versatz der Enden `da`, `db` beim
    /// Ziehen eine gerade Linie zwischen den verschobenen Enden.
    #[must_use]
    pub fn zug(&self, da: Option<(f64, f64)>, db: Option<(f64, f64)>) -> String {
        if da.is_none() && db.is_none() {
            return zug(&self.punkte);
        }
        let erster = self.punkte.first().copied().unwrap_or(punkt(0.0, 0.0));
        let letzter = self.punkte.last().copied().unwrap_or(punkt(0.0, 0.0));
        zug(&[
            da.map_or(erster, |d| plus(erster, d)),
            db.map_or(letzter, |d| plus(letzter, d)),
        ])
    }
}

/// Lagepunkte als Text für `points`.
#[must_use]
pub fn zug(punkte: &[Lagepunkt]) -> String {
    let mut s = String::with_capacity(punkte.len() * 12);
    for (n, p) in punkte.iter().enumerate() {
        if n > 0 {
            s.push(' ');
        }
        let _ = write!(s, "{:.1},{:.1}", p.x, p.y);
    }
    s
}

/// Die Linien aller Verbindungen der Lage. Übergaben und Teilgrößen enden an ihrem Platz
/// am Rand des Teils; der Weg des Dienstes führt von dort nach außen.
#[must_use]
pub fn linien(lage: &Ebenenlage) -> Vec<Linie> {
    lage.verbindungen
        .iter()
        .filter_map(|v| {
            let a = lage.knoten(v.a)?;
            let b = lage.knoten(v.b)?;
            let (pa, pb) =
                protokoll::platzenden((&a.element, &a.plaetze), (&b.element, &b.plaetze), &v.art);
            let ma = pa.map_or_else(|| mitte(&a.kasten), |p| punkt(p.x, p.y));
            let mb = pb.map_or_else(|| mitte(&b.kasten), |p| punkt(p.x, p.y));
            let mut punkte = Vec::with_capacity(v.weg.len() + 2);
            punkte.push(ma);
            punkte.extend(v.weg.iter().map(|w| punkt(w.x, w.y)));
            punkte.push(mb);
            let umfang = umfang_punkte(&punkte)?;
            Some(Linie {
                a: v.a.stelle(),
                b: v.b.stelle(),
                art: Linienart::von(&v.art),
                punkte,
                umfang,
            })
        })
        .collect()
}

/// Bei ausgeblendeten Blöcken: je Paar von Größen (oder Teilen), die ein Block verbindet,
/// eine gerade Linie, mit den Namen der Blöcke.
#[derive(Debug, Clone, PartialEq)]
pub struct Direkt {
    /// Erstes Ende.
    pub a: usize,
    /// Zweites Ende.
    pub b: usize,
    /// Die Blöcke, die die beiden verbinden.
    pub bloecke: Vec<String>,
    /// Mitte von `a`.
    pub von: Lagepunkt,
    /// Mitte von `b`.
    pub nach: Lagepunkt,
}

/// Die direkten Linien zwischen Größen, die ein Block verbindet.
#[must_use]
pub fn direkte(lage: &Ebenenlage) -> Vec<Direkt> {
    let mut je_block: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for v in &lage.verbindungen {
        if !matches!(
            v.art,
            Verbindungsart::Port | Verbindungsart::Teilgroesse { .. }
        ) {
            continue;
        }
        let (x, y) = (v.a.stelle(), v.b.stelle());
        for (block, andere) in [(x, y), (y, x)] {
            let ist_block = matches!(
                lage.knoten.get(block).map(|k| &k.element),
                Some(Ebenenelement::Block(_))
            );
            let ist_groesse = matches!(
                lage.knoten.get(andere).map(|k| &k.element),
                Some(Ebenenelement::Groesse(_) | Ebenenelement::Teil { .. })
            );
            if ist_block && ist_groesse {
                je_block.entry(block).or_default().push(andere);
            }
        }
    }
    let mut paare: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    for (block, mut groessen) in je_block {
        let Some(Ebenenelement::Block(info)) = lage.knoten.get(block).map(|k| &k.element) else {
            continue;
        };
        groessen.sort_unstable();
        groessen.dedup();
        for (n, &x) in groessen.iter().enumerate() {
            for &y in groessen.iter().skip(n + 1) {
                paare.entry((x, y)).or_default().push(info.name.to_string());
            }
        }
    }
    paare
        .into_iter()
        .filter_map(|((a, b), bloecke)| {
            Some(Direkt {
                a,
                b,
                bloecke,
                von: mitte(&lage.knoten.get(a)?.kasten),
                nach: mitte(&lage.knoten.get(b)?.kasten),
            })
        })
        .collect()
}

/// Ein Stummel: Verbindung zu einem Element außerhalb des Fensters, als kurzer Strich in
/// seine Richtung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stummelstrich {
    /// Das Element im Fenster.
    pub innen: usize,
    /// Anfang (Mitte des Elements).
    pub von: Lagepunkt,
    /// Ende.
    pub nach: Lagepunkt,
}

/// Die Stummel der Lage.
#[must_use]
pub fn stummel(lage: &Ebenenlage) -> Vec<Stummelstrich> {
    lage.stummel
        .iter()
        .filter_map(|s| {
            let k = lage.knoten(s.innen)?;
            let von = mitte(&k.kasten);
            let ziel = mitte(&s.aussen);
            let laenge = abstand(von, ziel).max(1.0);
            let weit = k.kasten.breite.max(k.kasten.hoehe) / 2.0 + 30.0;
            Some(Stummelstrich {
                innen: s.innen.stelle(),
                von,
                nach: punkt(
                    von.x + (ziel.x - von.x) / laenge * weit,
                    von.y + (ziel.y - von.y) / laenge * weit,
                ),
            })
        })
        .collect()
}

/// Je Knoten seine Nachbarn über Verbindungen.
#[must_use]
pub fn nachbarn(lage: &Ebenenlage) -> Vec<Vec<usize>> {
    let mut n = vec![Vec::new(); lage.knoten.len()];
    for v in &lage.verbindungen {
        let (a, b) = (v.a.stelle(), v.b.stelle());
        if let Some(l) = n.get_mut(a) {
            l.push(b);
        }
        if let Some(l) = n.get_mut(b) {
            l.push(a);
        }
    }
    for l in &mut n {
        l.sort_unstable();
        l.dedup();
    }
    n
}

/// Je Knoten, ob er eine „innere“ Größe ist: Sie verbindet mindestens zwei Knoten und ist
/// keinem Teil übergeben. Sie lässt sich ausblenden; ein Ende des Netzes (eine Größe an nur
/// einem Block, etwa eine Last) bleibt stehen.
#[must_use]
pub fn innen(lage: &Ebenenlage) -> Vec<bool> {
    let mut uebergeben = vec![false; lage.knoten.len()];
    for v in &lage.verbindungen {
        if matches!(v.art, Verbindungsart::Uebergabe { .. }) {
            for i in [v.a.stelle(), v.b.stelle()] {
                if let Some(u) = uebergeben.get_mut(i) {
                    *u = true;
                }
            }
        }
    }
    let nachbarn = nachbarn(lage);
    lage.knoten
        .iter()
        .zip(uebergeben)
        .zip(nachbarn)
        .map(|((k, u), n)| !u && n.len() >= 2 && matches!(&k.element, Ebenenelement::Groesse(_)))
        .collect()
}

/// Klasse eines Abzweigs.
#[must_use]
pub const fn abzweig_klasse(art: Abzweigart) -> &'static str {
    match art {
        Abzweigart::Uebergabe => "abzweig uebergabe",
        Abzweigart::Teilgroesse => "abzweig",
    }
}

/// Der Name, auf höchstens `zeichen` Zeichen gekürzt (mit `…`).
#[must_use]
pub fn kurz_auf(name: &str, zeichen: usize) -> String {
    if name.chars().count() > zeichen {
        let mut k: String = name.chars().take(zeichen.saturating_sub(1)).collect();
        k.push('…');
        k
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(x: f64, y: f64, b: f64, h: f64) -> Kasten {
        Kasten {
            x,
            y,
            breite: b,
            hoehe: h,
        }
    }

    #[test]
    fn umfang_und_schnitt() {
        let u = umfang([k(0.0, 0.0, 10.0, 10.0), k(20.0, 5.0, 10.0, 30.0)]);
        assert_eq!(u, Some(k(0.0, 0.0, 30.0, 35.0)));
        assert!(umfang(Vec::new()).is_none());
        assert!(schneidet(
            &k(0.0, 0.0, 10.0, 10.0),
            &k(10.0, 10.0, 5.0, 5.0)
        ));
        assert!(!schneidet(
            &k(0.0, 0.0, 10.0, 10.0),
            &k(11.0, 0.0, 5.0, 5.0)
        ));
        assert!(enthaelt(&k(0.0, 0.0, 10.0, 10.0), punkt(12.0, 5.0), 3.0));
    }

    #[test]
    fn linie_beim_ziehen_gerade() {
        let l = Linie {
            a: 0,
            b: 1,
            art: Linienart::Kante,
            punkte: vec![punkt(0.0, 0.0), punkt(5.0, 0.0), punkt(5.0, 5.0)],
            umfang: k(0.0, 0.0, 5.0, 5.0),
        };
        assert_eq!(l.zug(None, None), "0.0,0.0 5.0,0.0 5.0,5.0");
        assert_eq!(l.zug(Some((1.0, 1.0)), None), "1.0,1.0 5.0,5.0");
    }

    #[test]
    fn kuerzen() {
        assert_eq!(kurz_auf("abcdef", 4), "abc…");
        assert_eq!(kurz_auf("abc", 4), "abc");
    }
}
