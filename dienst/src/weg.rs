//! Wege der Verbindungen im Bild einer Ebene (M18 B-2). Eine Verbindung ist eine gerade
//! Linie von Mitte zu Mitte, solange sie keinen fremden Kasten kreuzt. Sonst führt sie
//! waagrecht aus ihrem Kasten in einen freien senkrechten Gang, darin zur Höhe des anderen
//! Endes und waagrecht hinein. Die Lage setzt verbundene Elemente in dieselbe oder in
//! benachbarte Spalten; zwischen Spalten und neben jeder Spalte liegt ein freier Gang.
//!
//! Gesucht wird in einem Raster, damit der Aufwand je Verbindung nur von den Kästen in
//! ihrer Nähe abhängt. Ohne Zufall: gleiche Lage gibt gleiche Wege.

use std::collections::HashMap;

use protokoll::{Kasten, Wegpunkt};

mod buendel;

/// Seitenlänge einer Zelle des Rasters.
const ZELLE: f64 = 200.0;
/// Abstand, den eine Linie von fremden Kästen hält.
const LUFT: f64 = 4.0;
/// Schrittweite bei der Suche nach einem freien Gang.
const SCHRITT: f64 = 4.0;
/// So weit neben die Kästen wird ein Gang für eine Verbindung in derselben Spalte gesucht.
const SEITLICH: f64 = 240.0;

type Punkt = (f64, f64);

fn mitte(k: &Kasten) -> Punkt {
    (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0)
}

fn zelle(z: f64) -> i64 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "abgerundete Zellnummer einer endlichen Lage"
    )]
    let n = (z / ZELLE).floor() as i64;
    n
}

/// Kästen nach Zellen des Rasters.
struct Raster<'a> {
    kaesten: &'a [Kasten],
    zellen: HashMap<(i64, i64), Vec<usize>>,
}

impl<'a> Raster<'a> {
    fn neu(kaesten: &'a [Kasten]) -> Self {
        let mut zellen: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, k) in kaesten.iter().enumerate() {
            for zx in zelle(k.x - LUFT)..=zelle(k.x + k.breite + LUFT) {
                for zy in zelle(k.y - LUFT)..=zelle(k.y + k.hoehe + LUFT) {
                    zellen.entry((zx, zy)).or_default().push(i);
                }
            }
        }
        Self { kaesten, zellen }
    }

    /// Ob die Strecke `p`–`q` einen Kasten außer `a` und `b` trifft.
    fn trifft(&self, p: Punkt, q: Punkt, a: usize, b: usize) -> bool {
        let (x0, x1) = (p.0.min(q.0), p.0.max(q.0));
        let (y0, y1) = (p.1.min(q.1), p.1.max(q.1));
        for zx in zelle(x0)..=zelle(x1) {
            for zy in zelle(y0)..=zelle(y1) {
                let Some(liste) = self.zellen.get(&(zx, zy)) else {
                    continue;
                };
                for &i in liste {
                    if i != a
                        && i != b
                        && self.kaesten.get(i).is_some_and(|k| strecke_trifft(p, q, k))
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Ob der Linienzug frei von fremden Kästen ist.
    fn frei(&self, zug: &[Punkt], a: usize, b: usize) -> bool {
        zug.windows(2).all(|w| match w {
            [p, q] => !self.trifft(*p, *q, a, b),
            _ => true,
        })
    }
}

/// Ob die Strecke `p`–`q` den um [`LUFT`] vergrößerten Kasten `k` trifft (Liang-Barsky).
fn strecke_trifft(p: Punkt, q: Punkt, k: &Kasten) -> bool {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let mut t0: f64 = 0.0;
    let mut t1: f64 = 1.0;
    let raender = [
        (-dx, p.0 - (k.x - LUFT)),
        (dx, (k.x + k.breite + LUFT) - p.0),
        (-dy, p.1 - (k.y - LUFT)),
        (dy, (k.y + k.hoehe + LUFT) - p.1),
    ];
    for (r, abstand) in raender {
        if r == 0.0 {
            if abstand < 0.0 {
                return false;
            }
        } else {
            let t = abstand / r;
            if r < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Mögliche Gänge, nach Vorrang: zwischen den Enden von der Mitte nach außen; liegen die
/// Enden übereinander, rechts und links neben ihren Kästen, nach außen.
fn gaenge(ka: &Kasten, kb: &Kasten) -> Vec<f64> {
    let links = (ka.x + ka.breite).min(kb.x + kb.breite);
    let rechts = ka.x.max(kb.x);
    let mut liste = Vec::new();
    if rechts - links > 2.0 * LUFT {
        // Die Kästen stehen nebeneinander: Gang dazwischen.
        let halb = f64::midpoint(links, rechts);
        let mut d = 0.0;
        while halb - d > links || halb + d < rechts {
            liste.push(halb + d);
            if d > 0.0 {
                liste.push(halb - d);
            }
            d += SCHRITT;
        }
        // Von Hand gelegt kann der Raum dazwischen belegt sein: auch außen herum.
        aussen(
            &mut liste,
            (ka.x + ka.breite).max(kb.x + kb.breite),
            ka.x.min(kb.x),
        );
    } else {
        // Übereinander (dieselbe Spalte): neben den Kästen.
        let rand_r = (ka.x + ka.breite).max(kb.x + kb.breite) + 2.0 * LUFT;
        let rand_l = ka.x.min(kb.x) - 2.0 * LUFT;
        let mut d = 0.0;
        while d <= SEITLICH {
            liste.push(rand_r + d);
            liste.push(rand_l - d);
            d += SCHRITT;
        }
    }
    liste
}

/// Gänge jenseits von `gross` und diesseits von `klein`, nach außen.
fn aussen(liste: &mut Vec<f64>, gross: f64, klein: f64) {
    let mut d = 0.0;
    while d <= SEITLICH {
        liste.push(gross + 2.0 * LUFT + d);
        liste.push(klein - 2.0 * LUFT - d);
        d += SCHRITT;
    }
}

/// Mögliche waagrechte Gänge (für Lagen von Hand, in denen die Enden nicht in Spalten
/// stehen): zwischen den Kästen, wenn sie übereinander Luft haben, sonst darüber und
/// darunter, nach außen.
fn gaenge_waagrecht(ka: &Kasten, kb: &Kasten) -> Vec<f64> {
    let oben = (ka.y + ka.hoehe).min(kb.y + kb.hoehe);
    let unten = ka.y.max(kb.y);
    let mut liste = Vec::new();
    if unten - oben > 2.0 * LUFT {
        let halb = f64::midpoint(oben, unten);
        let mut d = 0.0;
        while halb - d > oben || halb + d < unten {
            liste.push(halb + d);
            if d > 0.0 {
                liste.push(halb - d);
            }
            d += SCHRITT;
        }
        aussen(
            &mut liste,
            (ka.y + ka.hoehe).max(kb.y + kb.hoehe),
            ka.y.min(kb.y),
        );
    } else {
        let rand_u = (ka.y + ka.hoehe).max(kb.y + kb.hoehe) + 2.0 * LUFT;
        let rand_o = ka.y.min(kb.y) - 2.0 * LUFT;
        let mut d = 0.0;
        while d <= SEITLICH {
            liste.push(rand_u + d);
            liste.push(rand_o - d);
            d += SCHRITT;
        }
    }
    liste
}

/// Abstand zweier senkrechter Stücke im selben Gang, damit sie getrennt zu sehen sind.
const GETRENNT: f64 = 8.0;

/// Ein Ende einer Verbindung an einem Platz am Rand seines Kastens (statt in der Mitte):
/// der Punkt, ob er am linken Rand sitzt, und die Länge seines Stummels.
pub(crate) type Platzende = Option<(Punkt, bool, f64)>;

/// Stummel vor einem Platz: so weit führt die Linie waagrecht hinaus, bevor sie abbiegt.
pub(crate) const STUMMEL: f64 = 3.0 * LUFT;

/// Zeichen eines Platznamens außen am Symbol, ehe er gekürzt wird (wie in der Oberfläche).
pub(crate) const PLATZNAME_ZEICHEN: usize = 16;

/// Breite des Streifens, den der Name eines Platzes außen am Symbol braucht: Kein
/// abbiegendes Stück soll durch ihn laufen.
pub(crate) fn namenszone(name: &str) -> f64 {
    let zeichen = name.chars().count().min(PLATZNAME_ZEICHEN);
    // Namen stehen in 10 px Schrift, etwa 6 px je Zeichen, dazu Abstand zum Platz.
    #[expect(clippy::cast_precision_loss, reason = "höchstens 16 Zeichen")]
    let breite = zeichen as f64 * 6.0 + 8.0;
    breite
}

/// Ob `ziel` (waagrecht) vor dem Platz `e` liegt, jenseits des Teils seines Stummels, über
/// dem der Name steht: So läuft kein abbiegendes Stück über den Namen. Ohne Platz immer.
fn zeigt_nach_aussen(e: Platzende, ziel: f64) -> bool {
    e.is_none_or(|((x, _), links, stummel)| {
        let frei = (stummel - STUMMEL).max(0.0);
        if links {
            ziel < x - frei
        } else {
            ziel > x + frei
        }
    })
}

/// Je Verbindung (Kästen `a`, `b`) die Zwischenpunkte; leer für die gerade Linie. Ein Gang
/// wird bevorzugt, in dem noch kein anderes senkrechtes Stück auf derselben Höhe liegt.
#[cfg(test)]
pub(crate) fn wege(kaesten: &[Kasten], kanten: &[(usize, usize)]) -> Vec<Vec<Wegpunkt>> {
    wege_mit_plaetzen(kaesten, kanten, &[]).wege
}

/// Die Wege aller Verbindungen einer Ebene und die Knotenpunkte gebündelter Stränge.
pub(crate) struct Leitungen {
    /// Je Verbindung die Zwischenpunkte (siehe [`wege_mit_plaetzen`]).
    pub(crate) wege: Vec<Vec<Wegpunkt>>,
    /// Sichtbare Abzweige der Stränge.
    pub(crate) abzweige: Vec<buendel::Knotenpunkt>,
}

/// Senkrechte (`x`, `y0`, `y1`) und waagrechte (`y`, `x0`, `x1`) Stücke, die schon liegen.
#[derive(Default)]
pub(crate) struct Belegt {
    senkrecht: Vec<(f64, f64, f64)>,
    waagrecht: Vec<(f64, f64, f64)>,
}

/// Wie [`wege`]; `enden` nennt je Verbindung die Enden, die an einem Platz am Rand ihres
/// Kastens liegen. Von dort führt die Linie zuerst waagrecht nach außen, und der eigene
/// Kasten gilt dann als Hindernis wie jeder fremde.
///
/// Verbindungen mit Platz, die zur selben Größe (oder zum selben Platz, Ende `b`) führen,
/// laufen gebündelt ([`buendel`]): ein gemeinsamer senkrechter Stamm in einem Kanal
/// zwischen den Kästen, von dem sie an sichtbaren Knotenpunkten abzweigen. Was sich nicht
/// bündeln lässt, sucht sich wie bisher einzeln einen freien Gang.
pub(crate) fn wege_mit_plaetzen(
    kaesten: &[Kasten],
    kanten: &[(usize, usize)],
    enden: &[(Platzende, Platzende)],
) -> Leitungen {
    let raster = Raster::neu(kaesten);
    let mut belegt = Belegt::default();
    let gebuendelt = buendel::buendle(&raster, kanten, enden, &mut belegt);
    let wege = kanten
        .iter()
        .enumerate()
        .map(|(nr, &(a, b))| {
            if let Some(Some(weg)) = gebuendelt.wege.get(nr) {
                return weg.clone();
            }
            let (ende_a, ende_b) = enden.get(nr).copied().unwrap_or((None, None));
            einzeln(&raster, &mut belegt, (a, ende_a), (b, ende_b))
        })
        .collect();
    Leitungen {
        wege,
        abzweige: gebuendelt.abzweige,
    }
}

/// Weg einer einzelnen Verbindung von `a` nach `b` (Kasten und Platzende): gerade, wenn
/// frei, sonst durch einen freien senkrechten oder waagrechten Gang.
fn einzeln(
    raster: &Raster<'_>,
    belegt: &mut Belegt,
    (a, ende_a): (usize, Platzende),
    (b, ende_b): (usize, Platzende),
) -> Vec<Wegpunkt> {
    let (Some(ka), Some(kb)) = (raster.kaesten.get(a), raster.kaesten.get(b)) else {
        return Vec::new();
    };
    // Mit Platz: Start am Ende des Stummels, der eigene Kasten zählt als Hindernis.
    let von = stummelende(ende_a).unwrap_or_else(|| mitte(ka));
    let nach = stummelende(ende_b).unwrap_or_else(|| mitte(kb));
    let ia = if ende_a.is_some() { usize::MAX } else { a };
    let ib = if ende_b.is_some() { usize::MAX } else { b };
    let mit_stummeln = |mitte_punkte: Vec<Wegpunkt>| {
        let mut v = Vec::with_capacity(mitte_punkte.len() + 2);
        if ende_a.is_some() {
            v.push(Wegpunkt { x: von.0, y: von.1 });
        }
        v.extend(mitte_punkte);
        if ende_b.is_some() {
            v.push(Wegpunkt {
                x: nach.0,
                y: nach.1,
            });
        }
        v
    };
    // Ein Platz zeigt nach außen: gerade nur, wenn das andere Ende auf seiner Seite
    // liegt.
    let zeigt = zeigt_nach_aussen;
    // Übergaben (mit Platz) laufen rechtwinklig, damit schon die Form sie von
    // Blocklinien unterscheidet; gerade nur, wenn sie ohnehin waagrecht liegen.
    let mit_platz = ende_a.is_some() || ende_b.is_some();
    let waagrecht_genug = (von.1 - nach.1).abs() < 2.0;
    let gerade_frei = (!mit_platz || waagrecht_genug)
        && zeigt(ende_a, nach.0)
        && zeigt(ende_b, von.0)
        && !raster.trifft(von, nach, ia, ib);
    if gerade_frei {
        if mit_platz {
            let (x0, x1) = (von.0.min(nach.0), von.0.max(nach.0));
            belegt.waagrecht.push((von.1, x0, x1));
        }
        return if mit_platz {
            mit_stummeln(Vec::new())
        } else {
            Vec::new()
        };
    }
    let (y0, y1) = (von.1.min(nach.1), von.1.max(nach.1));
    let zug = |x: f64| [von, (x, von.1), (x, nach.1), nach];
    let frei_von_anderen = |x: f64| {
        !belegt
            .senkrecht
            .iter()
            .any(|&(ux, u0, u1)| (ux - x).abs() < GETRENNT && u0 <= y1 && y0 <= u1)
    };
    // Ein Gang muss vor jedem Platz liegen, nicht hinter seinem Kasten.
    let vor_platz = |x: f64| zeigt(ende_a, x) && zeigt(ende_b, x);
    let kandidaten = gaenge(ka, kb);
    let gang = kandidaten
        .iter()
        .copied()
        .find(|&x| vor_platz(x) && frei_von_anderen(x) && raster.frei(&zug(x), ia, ib))
        .or_else(|| {
            kandidaten
                .iter()
                .copied()
                .find(|&x| vor_platz(x) && raster.frei(&zug(x), ia, ib))
        });
    if let Some(x) = gang {
        belegt.senkrecht.push((x, y0, y1));
        return mit_stummeln(vec![Wegpunkt { x, y: von.1 }, Wegpunkt { x, y: nach.1 }]);
    }
    // Von Hand gelegt: senkrecht hinaus, waagrecht im Gang, senkrecht hinein.
    let zug_w = |y: f64| [von, (von.0, y), (nach.0, y), nach];
    let (x0, x1) = (von.0.min(nach.0), von.0.max(nach.0));
    let frei_w = |y: f64| {
        !belegt
            .waagrecht
            .iter()
            .any(|&(uy, u0, u1)| (uy - y).abs() < GETRENNT && u0 <= x1 && x0 <= u1)
    };
    let waagrecht = gaenge_waagrecht(ka, kb);
    if let Some(y) = waagrecht
        .iter()
        .copied()
        .find(|&y| frei_w(y) && raster.frei(&zug_w(y), ia, ib))
        .or_else(|| {
            waagrecht
                .iter()
                .copied()
                .find(|&y| raster.frei(&zug_w(y), ia, ib))
        })
    {
        belegt.waagrecht.push((y, x0, x1));
        return mit_stummeln(vec![Wegpunkt { x: von.0, y }, Wegpunkt { x: nach.0, y }]);
    }
    let enden = ((von, ende_a), (nach, ende_b));
    let gaenge = (&kandidaten[..], &waagrecht[..]);
    let zwei = mit_platz.then(|| zwei_gaenge(raster, belegt, enden, (ia, ib), gaenge));
    if let Some(w) = zwei.flatten() {
        return mit_stummeln(w);
    }
    // Kein freier Weg: lieber gerade als ein Umweg durch Kästen.
    if mit_platz {
        mit_stummeln(Vec::new())
    } else {
        Vec::new()
    }
}

/// Zeigt ein Platz vom anderen Ende weg, braucht es zwei Gänge: vom Platz waagrecht
/// hinaus in einen senkrechten Gang (`senkrecht`), darin in einen waagrechten
/// (`waagrecht`), hinüber und senkrecht hinein (oder dasselbe vom anderen Ende her). Die
/// Wegpunkte zwischen den Stummeln; `None`, wenn kein Paar von Gängen frei ist.
fn zwei_gaenge(
    raster: &Raster<'_>,
    belegt: &mut Belegt,
    ((von, ende_a), (nach, ende_b)): ((Punkt, Platzende), (Punkt, Platzende)),
    (ia, ib): (usize, usize),
    (senkrecht, waagrecht): (&[f64], &[f64]),
) -> Option<Vec<Wegpunkt>> {
    for &x in senkrecht {
        for &y in waagrecht {
            if zeigt_nach_aussen(ende_a, x)
                && raster.frei(&[von, (x, von.1), (x, y), (nach.0, y), nach], ia, ib)
            {
                belegt.senkrecht.push((x, von.1.min(y), von.1.max(y)));
                belegt.waagrecht.push((y, x.min(nach.0), x.max(nach.0)));
                return Some(vec![
                    Wegpunkt { x, y: von.1 },
                    Wegpunkt { x, y },
                    Wegpunkt { x: nach.0, y },
                ]);
            }
            if zeigt_nach_aussen(ende_b, x)
                && raster.frei(&[von, (von.0, y), (x, y), (x, nach.1), nach], ia, ib)
            {
                belegt.waagrecht.push((y, x.min(von.0), x.max(von.0)));
                belegt.senkrecht.push((x, nach.1.min(y), nach.1.max(y)));
                return Some(vec![
                    Wegpunkt { x: von.0, y },
                    Wegpunkt { x, y },
                    Wegpunkt { x, y: nach.1 },
                ]);
            }
        }
    }
    None
}

/// Wo die Linie an einem Platz abbiegen darf: am Ende seines Stummels.
fn stummelende(e: Platzende) -> Option<Punkt> {
    e.map(|((x, y), links, s)| (if links { x - s } else { x + s }, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(x: f64, y: f64) -> Kasten {
        Kasten {
            x,
            y,
            breite: 100.0,
            hoehe: 40.0,
        }
    }

    #[test]
    fn vom_platz_nach_aussen_nicht_durch_den_eigenen_kasten() {
        // Platz am linken Rand von 0, Ziel rechts daneben: der Weg geht links hinaus und
        // außen herum, nie durch Kasten 0.
        let kaesten = [k(0.0, 0.0), k(300.0, 0.0)];
        let w = wege_mit_plaetzen(
            &kaesten,
            &[(0, 1)],
            &[(Some(((0.0, 20.0), true, STUMMEL)), None)],
        )
        .wege;
        let zug: Vec<(f64, f64)> = std::iter::once((0.0, 20.0))
            .chain(w[0].iter().map(|p| (p.x, p.y)))
            .chain(std::iter::once((350.0, 20.0)))
            .collect();
        assert!(zug.len() > 2, "nicht gerade: {zug:?}");
        let innen = Kasten {
            x: 2.0,
            y: 2.0,
            breite: 96.0,
            hoehe: 36.0,
        };
        for s in zug.windows(2).skip(1) {
            assert!(
                !strecke_trifft(s[0], s[1], &innen),
                "durch den Kasten: {zug:?}"
            );
        }
    }

    #[test]
    fn gerade_wenn_frei_sonst_durch_einen_gang() {
        // Drei Kästen in einer Spalte; 0–2 liefe durch 1, 0–1 ist frei.
        let kaesten = [k(0.0, 0.0), k(0.0, 80.0), k(0.0, 160.0)];
        let w = wege(&kaesten, &[(0, 1), (0, 2)]);
        assert_eq!(w.first(), Some(&Vec::new()));
        let Some([p, q]) = w.get(1).map(Vec::as_slice) else {
            panic!("zwei Zwischenpunkte erwartet: {w:?}");
        };
        assert!(p.x > 100.0 && (p.x - q.x).abs() < 1e-9);
        let mitte = k(0.0, 80.0);
        assert!(!strecke_trifft((p.x, p.y), (q.x, q.y), &mitte));
    }
}
