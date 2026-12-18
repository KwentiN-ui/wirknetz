//! Das Bild der Skizze als SVG aus Rust, in Schirmkoordinaten (Striche bleiben beim Zoomen
//! gleich dick). Farben wie im CAD: bestimmt schwarz, frei blau, überbestimmt rot, gewählt
//! orange. Die Formen nehmen keine Zeigerereignisse ab; Treffer rechnet Rust.

#![expect(
    clippy::many_single_char_names,
    reason = "Punkte und Koordinaten heißen wie in der Zeichnung"
)]

use std::collections::HashMap;
use std::f64::consts::PI;

use dioxus::prelude::*;
use protokoll::{Bestimmtheit, Skizzenbezug, Skizzenbild};

use super::geometrie::{
    self, Raster, Skizzenlage, fusspunkt, ist_mass, laenge, masstext, mitte, pfadstueck, sub,
};
use crate::zeiger::{Kamera, Schirmpunkt};

/// Farben als CSS-Variablen (hell/dunkel in `app/stil/app.css`): nur für `style`, nicht
/// für SVG-Attribute, die keine `var()` kennen.
///
/// Farbe: bestimmt.
pub const BESTIMMT: &str = "var(--skizze-bestimmt)";
/// Farbe: frei.
pub const FREI: &str = "var(--akzent)";
/// Farbe: überbestimmt.
pub const UEBER: &str = "var(--senkt)";
/// Farbe: gewählt.
pub const GEWAEHLT: &str = "var(--orange)";
/// Farbe: Maße und Zeichen ohne Besonderes.
const BEDINGUNG: &str = "var(--skizze-bedingung)";

/// Was in der Skizze gewählt oder unter dem Zeiger sein kann (Platz im [`Skizzenbild`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Teil {
    /// Ein Punkt.
    Punkt(usize),
    /// Ein Element (Linie, Bogen, Kreis).
    Element(usize),
    /// Eine Bedingung (Maß oder Zeichen).
    Bedingung(usize),
    /// Ein Weg (`path`).
    Weg(usize),
}

impl Teil {
    /// Die Zeile des Abschnitts zu diesem Teil.
    #[must_use]
    pub fn zeile(self, b: &Skizzenbild) -> Option<usize> {
        match self {
            Self::Punkt(i) => b.punkte.get(i).map(|p| p.zeile),
            Self::Element(i) => b.elemente.get(i).map(|e| e.zeile),
            Self::Bedingung(i) => b.bedingungen.get(i).map(|c| c.zeile),
            Self::Weg(i) => b.wege.get(i).map(|w| w.zeile),
        }
    }
}

/// Farbe eines Elements oder Punkts.
#[must_use]
pub const fn farbe(gewaehlt: bool, ueber: bool, frei: bool) -> &'static str {
    if gewaehlt {
        GEWAEHLT
    } else if ueber {
        UEBER
    } else if frei {
        FREI
    } else {
        BESTIMMT
    }
}

/// Raster, Achsen `x` und `y` und der Ursprung.
///
/// Mit zwei Achseneinheiten (`einheiten`: für `x` und `y`) trägt jede Achse ihre Einheit und
/// Zahlen an den Rasterlinien.
pub(crate) fn raster(
    r: &Raster,
    breite: f64,
    hoehe: f64,
    einheiten: Option<(&str, &str)>,
) -> Element {
    use std::fmt::Write as _;
    let mut d = String::new();
    for (x, _) in &r.senkrecht {
        let _ = write!(d, "M{x:.1},0 V{hoehe:.1} ");
    }
    for (y, _) in &r.waagrecht {
        let _ = write!(d, "M0,{y:.1} H{breite:.1} ");
    }
    let o = r.ursprung;
    let (name_x, name_y) = einheiten.map_or_else(
        || ("x".to_owned(), "y".to_owned()),
        |(ex, ey)| {
            (
                format!("x [{}]", crate::format::einheit_schoen(ex)),
                format!("y [{}]", crate::format::einheit_schoen(ey)),
            )
        },
    );
    // Die Zahlen an den Linien, am unteren und linken Rand der Fläche.
    let zahlen_x: Vec<(f64, String)> = if einheiten.is_some() {
        r.senkrecht
            .iter()
            .map(|(p, v)| (*p, crate::format::kurz(*v)))
            .collect()
    } else {
        Vec::new()
    };
    let zahlen_y: Vec<(f64, String)> = if einheiten.is_some() {
        r.waagrecht
            .iter()
            .map(|(p, v)| (*p, crate::format::kurz(*v)))
            .collect()
    } else {
        Vec::new()
    };
    rsx! {
        path { class: "skizze-raster", d }
        line { class: "skizze-achse", x1: 0, x2: breite, y1: o.y, y2: o.y }
        line { class: "skizze-achse", x1: o.x, x2: o.x, y1: 0, y2: hoehe }
        for (i, (x, t)) in zahlen_x.into_iter().enumerate() {
            text { key: "zx{i}", class: "skizze-achsname", x: x + 2.0, y: (o.y + 11.0).min(hoehe - 4.0), "{t}" }
        }
        for (i, (y, t)) in zahlen_y.into_iter().enumerate() {
            text { key: "zy{i}", class: "skizze-achsname", x: 4.0, y: y - 2.0, "{t}" }
        }
        text { class: "skizze-achsname", x: breite - 8.0, y: o.y - 4.0, text_anchor: "end", "{name_x}" }
        text { class: "skizze-achsname", x: o.x + 5.0, y: 12, "{name_y}" }
        circle { class: "skizze-ursprung", cx: o.x, cy: o.y, r: 3.5 }
    }
}

/// Die gefüllte Fläche der geschlossenen Konturen.
pub(crate) fn flaeche(b: &Skizzenbild, s: &[Schirmpunkt]) -> Element {
    if b.konturen.is_empty() {
        return rsx! {};
    }
    let d = geometrie::flaechenpfad(b, s);
    rsx! { path { class: "skizze-flaeche", d, fill_rule: "evenodd" } }
}

/// Linien, Bögen, Kreise.
pub(crate) fn elemente(
    b: &Skizzenbild,
    s: &[Schirmpunkt],
    gewaehlt: &[Teil],
    ueber: Option<Teil>,
) -> Element {
    let rot = geometrie::ueberbestimmte_punkte(b);
    let striche = b.elemente.iter().enumerate().filter_map(|(i, e)| {
        let d = pfadstueck(e.form, s, false, true)?;
        let f = farbe(
            gewaehlt.contains(&Teil::Element(i)),
            e.bestimmt == Bestimmtheit::Ueberbestimmt
                || e.form.punkte().iter().all(|p| rot.contains(p)),
            e.bestimmt == Bestimmtheit::Frei,
        );
        let dick = if ueber == Some(Teil::Element(i)) {
            3.2
        } else {
            2.0
        };
        let strich = if e.konstruktion { "6 4" } else { "none" };
        Some((i, d, f, dick, strich))
    });
    rsx! {
        for (i, d, f, dick, strich) in striche {
            path {
                key: "{i}",
                class: "skizze-element",
                d,
                fill: "none",
                style: "stroke: {f}",
                stroke_width: dick,
                stroke_dasharray: strich,
                stroke_linecap: "round",
            }
        }
    }
}

/// Die Punkte mit Namen.
pub(crate) fn punkte(
    b: &Skizzenbild,
    s: &[Schirmpunkt],
    gewaehlt: &[Teil],
    ueber: Option<Teil>,
) -> Element {
    let rot = geometrie::ueberbestimmte_punkte(b);
    let liste = b.punkte.iter().enumerate().filter_map(|(i, p)| {
        let q = *s.get(i)?;
        let f = farbe(gewaehlt.contains(&Teil::Punkt(i)), rot.contains(&i), p.frei);
        let r = if ueber == Some(Teil::Punkt(i)) {
            5.5
        } else {
            3.8
        };
        Some((i, q, f, r, p.name.clone()))
    });
    rsx! {
        for (i, q, f, r, name) in liste {
            g { key: "{i}", class: "skizze-punkt",
                circle { cx: q.x, cy: q.y, r, style: "fill: {f}; stroke: var(--grund)", stroke_width: 1.2 }
                text { class: "skizze-punktname", x: q.x + 6.0, y: q.y - 6.0, "{name}" }
            }
        }
    }
}

/// Die Anmerkungen an Punkten: der Text steht auf der Seite des Punkts, die der Anker nennt.
pub(crate) fn anmerkungen(b: &Skizzenbild, s: &[Schirmpunkt]) -> Element {
    let liste = b.anmerkungen.iter().enumerate().filter_map(|(i, a)| {
        let q = *s.get(a.punkt)?;
        let (x, y, aus, basis) = anmerkungsstelle(q, &a.anker);
        Some((i, x, y, aus, basis, a.text.clone()))
    });
    rsx! {
        for (i, x, y, aus, basis, text) in liste {
            text {
                key: "{i}",
                class: "skizze-anmerkung",
                x,
                y,
                text_anchor: aus,
                dominant_baseline: basis,
                "{text}"
            }
        }
    }
}

/// Abstand zwischen Punkt und Anmerkung in Bildpunkten.
const ANMERKUNGSABSTAND: f64 = 8.0;

/// Wo der Text einer Anmerkung steht: `x`, `y`, `text-anchor` und `dominant-baseline`.
/// Der Anker nennt die Seite des Punkts (`ne` = rechts oberhalb, `center` = auf dem Punkt).
#[must_use]
pub fn anmerkungsstelle(q: Schirmpunkt, anker: &str) -> (f64, f64, &'static str, &'static str) {
    let d = ANMERKUNGSABSTAND;
    let kompass = if anker == "center" { "" } else { anker };
    let (rechts, links) = (kompass.contains('e'), kompass.contains('w'));
    let (oben, unten) = (kompass.contains('n'), kompass.contains('s'));
    let (x, aus) = if rechts {
        (q.x + d, "start")
    } else if links {
        (q.x - d, "end")
    } else {
        (q.x, "middle")
    };
    let (y, basis) = if oben {
        (q.y - d, "text-after-edge")
    } else if unten {
        (q.y + d, "text-before-edge")
    } else {
        (q.y, "central")
    };
    (x, y, aus, basis)
}

/// Schwerpunkt als Kreuz, Hauptachsen als Linien.
pub(crate) fn schwerpunkt(b: &Skizzenbild, l: &[Skizzenlage], k: Kamera) -> Element {
    let Some(c) = b.schwerpunkt else {
        return rsx! {};
    };
    let m = geometrie::zum_schirm(k, c);
    let ausdehnung = l.iter().map(|p| laenge(sub(*p, c))).fold(0.0_f64, f64::max) * k.zoom() * 1.15;
    let achsen: Vec<(f64, f64, &str)> = b
        .hauptachse
        .map(|w| {
            [(w, "1"), (w + PI / 2.0, "2")]
                .into_iter()
                // y nach oben: auf dem Schirm geht die Richtung (cos, −sin).
                .map(|(w, n)| (w.cos() * ausdehnung, -w.sin() * ausdehnung, n))
                .collect()
        })
        .unwrap_or_default();
    rsx! {
        g { class: "skizze-schwerpunkt",
            for (dx, dy, n) in achsen {
                line { class: "skizze-hauptachse", x1: m.x - dx, y1: m.y - dy, x2: m.x + dx, y2: m.y + dy }
                text { class: "skizze-achsname", x: m.x + dx + 3.0, y: m.y + dy, "{n}" }
            }
            circle { cx: m.x, cy: m.y, r: 5, fill: "none", style: "stroke: var(--steigt)", stroke_width: 1.5 }
            line { x1: m.x - 9.0, x2: m.x + 9.0, y1: m.y, y2: m.y, style: "stroke: var(--steigt)", stroke_width: 1.5 }
            line { x1: m.x, x2: m.x, y1: m.y - 9.0, y2: m.y + 9.0, style: "stroke: var(--steigt)", stroke_width: 1.5 }
        }
    }
}

/// Eine Maßlinie auf dem Schirm: von `a` nach `e`, Hilfslinien, Aufschrift in der Mitte.
#[derive(Debug, Clone, PartialEq)]
pub struct Masslinie {
    /// Die Bedingung (Platz).
    pub nr: usize,
    /// Anfang.
    pub a: Schirmpunkt,
    /// Ende.
    pub e: Schirmpunkt,
    /// Hilfslinien vom Punkt zur Maßlinie.
    pub hilfen: Vec<(Schirmpunkt, Schirmpunkt)>,
    /// Aufschrift.
    pub text: String,
}

impl Masslinie {
    /// Das Feld der Aufschrift (für Treffer): Mitte, halbe Breite, halbe Höhe.
    #[must_use]
    pub fn feld(&self) -> (Schirmpunkt, f64, f64) {
        let m = Schirmpunkt {
            x: f64::midpoint(self.a.x, self.e.x),
            y: f64::midpoint(self.a.y, self.e.y),
        };
        (
            m,
            f64::midpoint(7.0 * zahl(self.text.chars().count()), 8.0),
            8.0,
        )
    }
}

/// Ein Zeichen einer Bedingung ohne Maß auf dem Schirm (oben links des Kästchens).
#[derive(Debug, Clone, PartialEq)]
pub struct Zeichenmarke {
    /// Die Bedingung (Platz).
    pub nr: usize,
    /// Oben links.
    pub ort: Schirmpunkt,
    /// Das Zeichen.
    pub zeichen: &'static str,
    /// Das Wort der Bedingung.
    pub wort: String,
}

/// Größe eines Zeichenkästchens in Pixeln.
pub const ZEICHEN_GROESSE: f64 = 14.0;

/// Eine Anzahl als Zahl (Anzahlen hier sind klein).
fn zahl(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// Wo Maße und Zeichen der Bedingungen auf dem Schirm stehen. Rein, für Bild und Treffer.
#[must_use]
#[expect(clippy::too_many_lines, reason = "ein Zweig je Maßform")]
pub fn bedingungsorte(
    b: &Skizzenbild,
    l: &[Skizzenlage],
    k: Kamera,
) -> (Vec<Masslinie>, Vec<Zeichenmarke>) {
    let p = |i: usize| l.get(i).copied();
    let bild = |q: Skizzenlage| geometrie::zum_schirm(k, q);
    // Mitte der Skizze: Maße liegen außen.
    let n = zahl(l.len().max(1));
    let schwer = [
        l.iter().map(|q| q[0]).sum::<f64>() / n,
        l.iter().map(|q| q[1]).sum::<f64>() / n,
    ];
    let mut masse = Vec::new();
    let mut marken = Vec::new();
    let mut je_ort: HashMap<(i64, i64), usize> = HashMap::new();
    for (nr, c) in b.bedingungen.iter().enumerate() {
        if ist_mass(c) {
            let text = masstext(c, l);
            let linie = |a: Skizzenlage, e: Skizzenlage, hilfen| Masslinie {
                nr,
                a: bild(a),
                e: bild(e),
                hilfen,
                text: text.clone(),
            };
            let m = match (c.wort.as_str(), c.bezuege.as_slice()) {
                (
                    "distance" | "distance_x" | "distance_y",
                    [Skizzenbezug::Punkt(a), Skizzenbezug::Punkt(e)],
                ) => (|| {
                    let (pa, pe) = (p(*a)?, p(*e)?);
                    let (qa, qe) = match c.wort.as_str() {
                        "distance_x" => {
                            let y = if mitte(pa, pe)[1] < schwer[1] {
                                pa[1].min(pe[1])
                            } else {
                                pa[1].max(pe[1])
                            };
                            ([pa[0], y], [pe[0], y])
                        }
                        "distance_y" => {
                            let x = if mitte(pa, pe)[0] < schwer[0] {
                                pa[0].min(pe[0])
                            } else {
                                pa[0].max(pe[0])
                            };
                            ([x, pa[1]], [x, pe[1]])
                        }
                        _ => (pa, pe),
                    };
                    let (ba, be) = (bild(qa), bild(qe));
                    let d = (be.x - ba.x, be.y - ba.y);
                    let lg = d.0.hypot(d.1).max(1e-9);
                    let mut nrm = (-d.1 / lg, d.0 / lg);
                    let mb = bild(mitte(qa, qe));
                    let sb = bild(schwer);
                    if nrm.0 * (mb.x - sb.x) + nrm.1 * (mb.y - sb.y) < 0.0 {
                        nrm = (-nrm.0, -nrm.1);
                    }
                    let abstand = 22.0;
                    let oa = Schirmpunkt {
                        x: ba.x + nrm.0 * abstand,
                        y: ba.y + nrm.1 * abstand,
                    };
                    let oe = Schirmpunkt {
                        x: be.x + nrm.0 * abstand,
                        y: be.y + nrm.1 * abstand,
                    };
                    Some(Masslinie {
                        nr,
                        a: oa,
                        e: oe,
                        hilfen: vec![(bild(pa), oa), (bild(pe), oe)],
                        text: text.clone(),
                    })
                })(),
                ("distance", [Skizzenbezug::Punkt(q), Skizzenbezug::Gerade(a, e)]) => (|| {
                    let q = p(*q)?;
                    Some(linie(fusspunkt(q, p(*a)?, p(*e)?), q, Vec::new()))
                })(
                ),
                ("distance", [Skizzenbezug::Gerade(a, e), Skizzenbezug::Gerade(g, h)]) => (|| {
                    let m2 = mitte(p(*g)?, p(*h)?);
                    Some(linie(fusspunkt(m2, p(*a)?, p(*e)?), m2, Vec::new()))
                })(
                ),
                ("radius" | "diameter", [Skizzenbezug::Rund { mitte: m, rand }]) => (|| {
                    let (pm, pr) = (p(*m)?, p(*rand)?);
                    let r = laenge(sub(pr, pm));
                    // Schräg nach rechts oben, damit es nicht auf einer Kante liegt.
                    let w = PI / 4.0;
                    let aussen = [pm[0] + r * w.cos(), pm[1] + r * w.sin()];
                    let von = if c.wort == "diameter" {
                        [pm[0] - r * w.cos(), pm[1] - r * w.sin()]
                    } else {
                        pm
                    };
                    Some(linie(von, aussen, Vec::new()))
                })(
                ),
                ("angle", [Skizzenbezug::Gerade(a, e), Skizzenbezug::Gerade(g, h)]) => (|| {
                    Some(linie(
                        mitte(p(*a)?, p(*e)?),
                        mitte(p(*g)?, p(*h)?),
                        Vec::new(),
                    ))
                })(
                ),
                _ => None,
            };
            masse.extend(m);
            continue;
        }
        // Zeichen ohne Maß: zwei Punkte (horizontal A B) in ihrer Mitte, an jeder Geraden
        // ihre Mitte, sonst am Punkt oder an der Mitte des Kreises.
        let orte: Vec<Skizzenlage> = match c.bezuege.as_slice() {
            [Skizzenbezug::Punkt(a), Skizzenbezug::Punkt(e)] if c.wort != "coincident" => p(*a)
                .zip(p(*e))
                .map(|(a, e)| mitte(a, e))
                .into_iter()
                .collect(),
            bezuege => bezuege
                .iter()
                .filter_map(|z| match *z {
                    Skizzenbezug::Gerade(a, e) => Some(mitte(p(a)?, p(e)?)),
                    Skizzenbezug::Punkt(q) => p(q),
                    Skizzenbezug::Rund { mitte: m, .. } => p(m),
                })
                .take(if c.wort == "symmetric" || c.wort == "midpoint" {
                    1
                } else {
                    2
                })
                .collect(),
        };
        for o in orte {
            let q = bild(o);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "nur ein grobes Raster der Orte"
            )]
            let schluessel = ((q.x / 4.0).round() as i64, (q.y / 4.0).round() as i64);
            let schon = je_ort.entry(schluessel).or_insert(0);
            let versatz = 16.0 * zahl(*schon);
            *schon += 1;
            marken.push(Zeichenmarke {
                nr,
                ort: Schirmpunkt {
                    x: q.x + 8.0 + versatz,
                    y: q.y - 16.0,
                },
                zeichen: geometrie::zeichen(&c.wort),
                wort: c.wort.clone(),
            });
        }
    }
    (masse, marken)
}

/// Farbe einer Bedingung.
fn bedingungsfarbe(
    b: &Skizzenbild,
    nr: usize,
    gewaehlt: &[Teil],
    ueber: Option<Teil>,
) -> &'static str {
    if gewaehlt.contains(&Teil::Bedingung(nr)) {
        GEWAEHLT
    } else if b.bedingungen.get(nr).is_some_and(|c| c.ueberbestimmt) {
        UEBER
    } else if ueber == Some(Teil::Bedingung(nr)) {
        FREI
    } else {
        BEDINGUNG
    }
}

/// Pfeilspitze an `spitze`, aus Richtung `von` (als Pfad, ohne SVG-Marker).
fn pfeil(spitze: Schirmpunkt, von: Schirmpunkt) -> String {
    let (dx, dy) = (spitze.x - von.x, spitze.y - von.y);
    let l = dx.hypot(dy).max(1e-9);
    let (ux, uy) = (dx / l, dy / l);
    let (lx, ly) = (
        spitze.x - ux * 7.0 - uy * 3.0,
        spitze.y - uy * 7.0 + ux * 3.0,
    );
    let (rx, ry) = (
        spitze.x - ux * 7.0 + uy * 3.0,
        spitze.y - uy * 7.0 - ux * 3.0,
    );
    format!(
        "M{:.1},{:.1} L{lx:.1},{ly:.1} L{rx:.1},{ry:.1} Z",
        spitze.x, spitze.y
    )
}

/// Maße und Zeichen der Bedingungen.
pub(crate) fn bedingungen(
    b: &Skizzenbild,
    masse: &[Masslinie],
    marken: &[Zeichenmarke],
    gewaehlt: &[Teil],
    ueber: Option<Teil>,
) -> Element {
    let masse = masse.iter().map(|m| {
        let f = bedingungsfarbe(b, m.nr, gewaehlt, ueber);
        let (mitte, hb, hh) = m.feld();
        let pfeile = format!("{} {}", pfeil(m.a, m.e), pfeil(m.e, m.a));
        (m.clone(), f, mitte, hb, hh, pfeile)
    });
    let marken = marken
        .iter()
        .map(|z| (z.clone(), bedingungsfarbe(b, z.nr, gewaehlt, ueber)));
    rsx! {
        for (i, (m, f, mitte, hb, hh, pfeile)) in masse.enumerate() {
            g {
                key: "m{i}",
                class: if gewaehlt.contains(&Teil::Bedingung(m.nr)) { "skizze-mass gewaehlt" } else { "skizze-mass" },
                for (p, q) in m.hilfen.iter().copied() {
                    line { class: "skizze-masshilfe", x1: p.x, y1: p.y, x2: q.x, y2: q.y }
                }
                line { class: "skizze-masslinie", x1: m.a.x, y1: m.a.y, x2: m.e.x, y2: m.e.y }
                path { class: "skizze-pfeil", d: pfeile }
                rect { class: "skizze-massfeld", x: mitte.x - hb, y: mitte.y - hh, width: 2.0 * hb, height: 2.0 * hh, rx: 3, style: "stroke: {f}" }
                text { class: "skizze-masstext", x: mitte.x, y: mitte.y + 4.0, style: "fill: {f}", "{m.text}" }
            }
        }
        for (i, (z, f)) in marken.enumerate() {
            g { key: "z{i}", class: "skizze-zeichen",
                title { "{z.wort}" }
                rect { x: z.ort.x, y: z.ort.y, width: ZEICHEN_GROESSE, height: ZEICHEN_GROESSE, rx: 3, style: "stroke: {f}" }
                text { x: z.ort.x + ZEICHEN_GROESSE / 2.0, y: z.ort.y + 11.0, style: "fill: {f}", "{z.zeichen}" }
            }
        }
    }
}

/// Der Entwurf in Arbeit: gestrichelte Vorschau bis zum Zeiger, gefangene Punkte als Ring.
pub(crate) fn entwurf(
    entwurf: &[super::zeichnen::Anker],
    zeiger: Option<super::zeichnen::Anker>,
    art: Option<super::zeichnen::Zeichenart>,
    l: &[Skizzenlage],
    k: Kamera,
) -> Element {
    use super::zeichnen::{Anker, Zeichenart, bogenpunkte};
    use std::fmt::Write as _;
    let Some(art) = art else {
        return rsx! {};
    };
    let mut anker: Vec<Skizzenlage> = entwurf.iter().filter_map(|a| a.lage(l)).collect();
    if let Some(z) = zeiger.and_then(|z| z.lage(l)) {
        anker.push(z);
    }
    let schirm = |p: Skizzenlage| geometrie::zum_schirm(k, p);
    let zug = |punkte: &[Skizzenlage]| {
        let mut d = String::new();
        for (i, p) in punkte.iter().enumerate() {
            let q = schirm(*p);
            let _ = write!(
                d,
                "{}{:.1},{:.1} ",
                if i == 0 { "M" } else { "L" },
                q.x,
                q.y
            );
        }
        d
    };
    let d = match art {
        Zeichenart::Punkt => String::new(),
        Zeichenart::Linie | Zeichenart::Weg => zug(&anker),
        // Anfang und Ende als Strecke, mit dem dritten Punkt der Bogen durch ihn.
        Zeichenart::Bogen => match anker.as_slice() {
            [a, b] => zug(&[*a, *b]),
            [a, b, c, ..] => zug(&bogenpunkte(*a, *b, *c)),
            _ => String::new(),
        },
        Zeichenart::Kreis => match anker.as_slice() {
            [m, r, ..] => {
                let mm = schirm(*m);
                let rad = laenge(sub(*r, *m)) * k.zoom();
                format!(
                    "M{:.1},{:.1} a{rad:.1},{rad:.1} 0 1,0 {:.1},0 a{rad:.1},{rad:.1} 0 1,0 {:.1},0",
                    mm.x - rad,
                    mm.y,
                    2.0 * rad,
                    -2.0 * rad
                )
            }
            _ => String::new(),
        },
    };
    let gesetzt: Vec<Schirmpunkt> = anker
        .iter()
        .take(entwurf.len())
        .map(|p| schirm(*p))
        .collect();
    let fang = zeiger.and_then(|z| {
        let auf_punkt = matches!(z, Anker::Alt(_) | Anker::Ursprung);
        z.lage(l).map(|p| (schirm(p), auf_punkt))
    });
    rsx! {
        g { class: "skizze-entwurf",
            path { d }
            for (i, q) in gesetzt.into_iter().enumerate() {
                circle { key: "{i}", cx: q.x, cy: q.y, r: 3 }
            }
            if let Some((q, auf_punkt)) = fang {
                circle { class: "skizze-fang", cx: q.x, cy: q.y, r: if auf_punkt { 7 } else { 4 } }
            }
        }
    }
}

/// Ein Lineal: Name, Tooltip, Anfang, Ende, Nullpunkt, Platz, Achse, Mittelpunkt (Winkel).
type Lineal = (
    String,
    String,
    f64,
    f64,
    f64,
    f64,
    protokoll::Skizzenachse,
    Option<Skizzenlage>,
);

/// Die Lineale der Laufgrößen, die die Skizze abtasten (`top(S, z)`): je eines am Rand der
/// Fläche entlang der Achse, mit Anfang, Ende und Name; die Kontur außerhalb der Spanne ist
/// blass. Mehrere Laufgrößen stehen untereinander (x) oder nebeneinander (y).
#[expect(
    clippy::too_many_lines,
    reason = "Lineale für x, y und Winkel nebeneinander"
)]
pub(crate) fn lineale(
    b: &Skizzenbild,
    l: &[Skizzenlage],
    k: Kamera,
    breite: f64,
    hoehe: f64,
    (einheit, einheit_y): (&str, &str),
    vorschau: Option<&protokoll::Skizzenabtastung>,
) -> Element {
    use protokoll::Skizzenachse as A;
    // Ein Weg trägt Marken der Bogenlänge (`weg::zeichnung`), kein Lineal.
    let alle: Vec<&protokoll::Skizzenabtastung> = b
        .abtastungen
        .iter()
        .chain(vorschau)
        .filter(|a| a.achse != A::Weg)
        .collect();
    // Der Mittelpunkt eines Winkelbogens in Koordinaten der Skizze.
    let mitte = |a: &protokoll::Skizzenabtastung| -> Option<Skizzenlage> {
        let n = a.bezug.as_ref()?;
        let i = b.punkte.iter().position(|p| &p.name == n)?;
        l.get(i).copied()
    };
    let eintraege: Vec<Lineal> = alle
        .into_iter()
        .enumerate()
        .map(|(i, a)| {
            let koord = |p: &Skizzenlage| match a.achse {
                A::X | A::Winkel | A::Weg => p[0],
                A::Y => p[1],
            };
            // Ohne gebildete Grenzen: die Ausdehnung der Skizze.
            let (von, bis) = a.spanne.unwrap_or_else(|| {
                l.iter()
                    .map(koord)
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                        (a.min(v), b.max(v))
                    })
            });
            let null = a.nullpunkt.unwrap_or(0.0);
            let name = a.lauf.clone();
            let tipp = a.funktionen.join(", ");
            #[expect(clippy::cast_precision_loss, reason = "wenige Lineale")]
            let platz = 16.0 + 24.0 * i as f64;
            (name, tipp, von, bis, null, platz, a.achse, mitte(a))
        })
        .collect();
    if eintraege.is_empty() {
        return rsx! {};
    }
    let mit_blank = |e: &str| {
        if e.is_empty() {
            String::new()
        } else {
            format!(" {e}")
        }
    };
    let (einheit, einheit_y) = (mit_blank(einheit), mit_blank(einheit_y));
    rsx! {
        g { class: "skizze-lineale",
            for (i, (name, tipp, von, bis, null, platz, achse, mitte)) in eintraege.into_iter().enumerate() {
                {
                    let (a, e, n) = match achse {
                        A::Winkel | A::Weg => (0.0, 0.0, 0.0),
                        A::X => (
                            geometrie::zum_schirm(k, [von, 0.0]).x,
                            geometrie::zum_schirm(k, [bis, 0.0]).x,
                            geometrie::zum_schirm(k, [null, 0.0]).x,
                        ),
                        A::Y => (
                            geometrie::zum_schirm(k, [0.0, von]).y,
                            geometrie::zum_schirm(k, [0.0, bis]).y,
                            geometrie::zum_schirm(k, [0.0, null]).y,
                        ),
                    };
                    let beschriftung = if achse == A::Winkel {
                        format!(
                            "{name} = {}° … {}°",
                            crate::format::zahl(von.to_degrees()),
                            crate::format::zahl(bis.to_degrees())
                        )
                    } else {
                        let einheit = if achse == A::Y { &einheit_y } else { &einheit };
                        format!(
                            "{name} = {} … {}{einheit}",
                            crate::format::zahl(von - null),
                            crate::format::zahl(bis - null)
                        )
                    };
                    rsx! {
                        g { key: "{i}",
                            title { "{tipp}" }
                            match achse {
                                A::Winkel | A::Weg => winkelbogen(k, mitte, von, bis, platz, &beschriftung),
                                A::X => rsx! {
                                    // Außerhalb der Spanne blass.
                                    rect { class: "skizze-ausserhalb", x: 0, y: 0, width: a.min(e).max(0.0), height: hoehe }
                                    rect { class: "skizze-ausserhalb", x: a.max(e).min(breite), y: 0, width: (breite - a.max(e)).max(0.0), height: hoehe }
                                    line { class: "skizze-lineal", x1: a, x2: e, y1: hoehe - platz, y2: hoehe - platz }
                                    line { class: "skizze-lineal", x1: a, x2: a, y1: hoehe - platz - 5.0, y2: hoehe - platz + 5.0 }
                                    line { class: "skizze-lineal", x1: e, x2: e, y1: hoehe - platz - 5.0, y2: hoehe - platz + 5.0 }
                                    polygon { class: "skizze-lineal-null", points: "{n},{hoehe - platz} {n - 4.0},{hoehe - platz + 8.0} {n + 4.0},{hoehe - platz + 8.0}" }
                                    text { class: "skizze-lineal-text", x: a.min(e) + 4.0, y: hoehe - platz - 7.0, "{beschriftung}" }
                                },
                                A::Y => rsx! {
                                    rect { class: "skizze-ausserhalb", x: 0, y: 0, width: breite, height: a.min(e).max(0.0) }
                                    rect { class: "skizze-ausserhalb", x: 0, y: a.max(e).min(hoehe), width: breite, height: (hoehe - a.max(e)).max(0.0) }
                                    line { class: "skizze-lineal", y1: a, y2: e, x1: breite - platz, x2: breite - platz }
                                    line { class: "skizze-lineal", y1: a, y2: a, x1: breite - platz - 5.0, x2: breite - platz + 5.0 }
                                    line { class: "skizze-lineal", y1: e, y2: e, x1: breite - platz - 5.0, x2: breite - platz + 5.0 }
                                    polygon { class: "skizze-lineal-null", points: "{breite - platz},{n} {breite - platz + 8.0},{n - 4.0} {breite - platz + 8.0},{n + 4.0}" }
                                    text { class: "skizze-lineal-text", x: breite - platz - 7.0, y: a.min(e) - 4.0, text_anchor: "end", "{beschriftung}" }
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Der Winkelbogen um einen Punkt (`ray(S, P, phi)`): ein Kreisbogen von `von` bis `bis`
/// (Bogenmaß, gegen den Uhrzeiger ab der x-Achse) mit Strichen an den Enden, der Linie des
/// Winkels null und der Beschriftung. `platz` staffelt mehrere Bögen nach außen.
fn winkelbogen(
    k: Kamera,
    mitte: Option<Skizzenlage>,
    von: f64,
    bis: f64,
    platz: f64,
    beschriftung: &str,
) -> Element {
    let Some(m) = mitte else {
        return rsx! {};
    };
    let c = geometrie::zum_schirm(k, m);
    let r = 28.0 + platz;
    // Auf dem Schirm zeigt y nach unten: gegen den Uhrzeiger heißt Vorzeichen von sin umdrehen.
    let punkt = |w: f64, radius: f64| (c.x + radius * w.cos(), c.y - radius * w.sin());
    let (x0, y0) = punkt(von, r);
    let (x1, y1) = punkt(bis, r);
    let spanne = bis - von;
    let voll = spanne.abs() >= std::f64::consts::TAU - 1e-9;
    let gross = i32::from(spanne.abs() > std::f64::consts::PI);
    let bogen = if voll {
        format!(
            "M {x0} {y0} A {r} {r} 0 1 0 {xm} {ym} A {r} {r} 0 1 0 {x0} {y0}",
            xm = c.x - r * von.cos(),
            ym = c.y + r * von.sin()
        )
    } else {
        format!("M {x0} {y0} A {r} {r} 0 {gross} 0 {x1} {y1}")
    };
    let (ax, ay) = punkt(von, r + 5.0);
    let (ex, ey) = punkt(bis, r + 5.0);
    let (ix, iy) = punkt(von, r - 5.0);
    let (jx, jy) = punkt(bis, r - 5.0);
    let (nx, ny) = (c.x + r + 12.0, c.y);
    rsx! {
        line { class: "skizze-lineal", x1: c.x, y1: c.y, x2: nx, y2: ny, stroke_dasharray: "2 3" }
        path { class: "skizze-lineal", d: "{bogen}", fill: "none" }
        line { class: "skizze-lineal", x1: ix, y1: iy, x2: ax, y2: ay }
        if !voll {
            line { class: "skizze-lineal", x1: jx, y1: jy, x2: ex, y2: ey }
        }
        text { class: "skizze-lineal-text", x: c.x + r + 6.0, y: c.y - 6.0, "{beschriftung}" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anker_nennt_die_seite_des_punkts() {
        let q = Schirmpunkt { x: 100.0, y: 50.0 };
        let (x, y, aus, _) = anmerkungsstelle(q, "ne");
        assert!(x > 100.0 && y < 50.0 && aus == "start");
        let (x, y, aus, _) = anmerkungsstelle(q, "sw");
        assert!(x < 100.0 && y > 50.0 && aus == "end");
        let (x, y, aus, _) = anmerkungsstelle(q, "center");
        assert!((x - 100.0).abs() < 1e-9 && (y - 50.0).abs() < 1e-9 && aus == "middle");
        let (x, _, aus, _) = anmerkungsstelle(q, "n");
        assert!((x - 100.0).abs() < 1e-9 && aus == "middle");
        let (x, y, ..) = anmerkungsstelle(q, "se");
        assert!(x > 100.0 && y > 50.0);
    }
}
