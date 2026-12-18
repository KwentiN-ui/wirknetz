//! Wege der Skizze (`path Weg A B C`) im Sketcher: Geometrie nach Bogenlänge, die Zeichnung
//! mit Pfeil, Name und Marken der Bogenlänge, der Treffer auf den Namen und das Zeichnen
//! eines neuen Wegs (Punkte der Reihe nach anklicken).
//!
//! Die Geometrie rechnet hier noch einmal aus den gezeichneten Lagen (die Skizze zieht live,
//! das Bild des Kerns hinkt dem Ziehen hinterher); der Kern rechnet dieselben Formeln für die
//! Gleichungen (`kern/src/werkzeug/weg.rs`).

use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;

use dioxus::prelude::*;
use protokoll::{Skizzenbild, Skizzenform, Skizzenweg};

use super::geometrie::{self, Skizzenlage};
use crate::zeiger::{Kamera, Schirmpunkt};

/// Ein Stück des Wegs mit seiner Geometrie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Art {
    /// Strecke von `a` nach `e`.
    Gerade {
        /// Anfang.
        a: Skizzenlage,
        /// Ende.
        e: Skizzenlage,
    },
    /// Bogen um `m` mit Radius `r`: Winkel `w0` am Anfang, Drehung `dw` (links positiv).
    Bogen {
        /// Mitte.
        m: Skizzenlage,
        /// Radius.
        r: f64,
        /// Winkel am Anfang des Stücks.
        w0: f64,
        /// Drehung über das Stück.
        dw: f64,
    },
}

/// Ein Stück mit seiner Länge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stueck {
    /// Länge in der Einheit der Skizze.
    pub laenge: f64,
    /// Form.
    pub art: Art,
}

/// Die Stücke eines Wegs aus den gezeichneten Lagen `l`.
#[must_use]
pub fn stuecke(b: &Skizzenbild, l: &[Skizzenlage], w: &Skizzenweg) -> Vec<Stueck> {
    w.stuecke
        .iter()
        .filter_map(|&(i, vorwaerts)| {
            let e = b.elemente.get(i)?;
            match e.form {
                Skizzenform::Linie { anfang, ende } => {
                    let (a, e) = if vorwaerts {
                        (anfang, ende)
                    } else {
                        (ende, anfang)
                    };
                    let (a, e) = (*l.get(a)?, *l.get(e)?);
                    Some(Stueck {
                        laenge: geometrie::laenge(geometrie::sub(e, a)),
                        art: Art::Gerade { a, e },
                    })
                }
                Skizzenform::Bogen {
                    mitte,
                    anfang,
                    ende,
                } => {
                    let (m, a, e) = (*l.get(mitte)?, *l.get(anfang)?, *l.get(ende)?);
                    let r = geometrie::laenge(geometrie::sub(a, m));
                    let wa = (a[1] - m[1]).atan2(a[0] - m[0]);
                    let we = (e[1] - m[1]).atan2(e[0] - m[0]);
                    let mut sektor = we - wa;
                    while sektor <= 0.0 {
                        sektor += TAU;
                    }
                    let (w0, dw) = if vorwaerts {
                        (wa, sektor)
                    } else {
                        (we, -sektor)
                    };
                    Some(Stueck {
                        laenge: r * sektor,
                        art: Art::Bogen { m, r, w0, dw },
                    })
                }
                Skizzenform::Kreis { .. } => None,
            }
        })
        .collect()
}

/// Die Länge des Wegs.
#[must_use]
pub fn gesamt(st: &[Stueck]) -> f64 {
    st.iter().map(|s| s.laenge).sum()
}

/// Lage und Richtung der Tangente (Winkel) an der Bogenlänge `s` (außerhalb: der nächste Rand).
#[must_use]
pub fn stelle(st: &[Stueck], s: f64) -> Option<(Skizzenlage, f64)> {
    let ganz = gesamt(st);
    let s = s.clamp(0.0, ganz);
    let mut anfang = 0.0;
    for (i, k) in st.iter().enumerate() {
        let ende = anfang + k.laenge;
        if s <= ende || i + 1 == st.len() {
            let t = (s - anfang).clamp(0.0, k.laenge);
            return Some(match k.art {
                Art::Gerade { a, e } => {
                    let u = if k.laenge > 0.0 { t / k.laenge } else { 0.0 };
                    (
                        [a[0] + (e[0] - a[0]) * u, a[1] + (e[1] - a[1]) * u],
                        (e[1] - a[1]).atan2(e[0] - a[0]),
                    )
                }
                Art::Bogen { m, r, w0, dw } => {
                    let vz = dw.signum();
                    let w = w0 + vz * t / r;
                    ([m[0] + r * w.cos(), m[1] + r * w.sin()], w + vz * PI / 2.0)
                }
            });
        }
        anfang = ende;
    }
    None
}

/// Der Linienzug des Wegs (Bögen in Stücken) in Koordinaten der Skizze.
#[must_use]
pub fn zug(st: &[Stueck]) -> Vec<Skizzenlage> {
    let mut aus: Vec<Skizzenlage> = Vec::new();
    let mut anfang = 0.0;
    for k in st {
        let n = match k.art {
            Art::Gerade { .. } => 1,
            // Alle 7,5° ein Stück, mindestens zwei.
            Art::Bogen { dw, .. } => (0..48)
                .take_while(|i| f64::from(*i) * PI / 24.0 < dw.abs())
                .count()
                .max(2),
        };
        for i in 0..=n {
            #[expect(clippy::cast_precision_loss, reason = "wenige Stützstellen")]
            let u = i as f64 / n as f64;
            if let Some((p, _)) = stelle(st, anfang + k.laenge * u)
                && (i > 0 || aus.is_empty())
            {
                aus.push(p);
            }
        }
        anfang += k.laenge;
    }
    aus
}

/// Eine glatte Schrittweite (1, 2, 5 · 10^k) von mindestens `mindest`.
#[must_use]
pub fn teilung(mindest: f64) -> f64 {
    if !mindest.is_finite() || mindest <= 0.0 {
        return 1.0;
    }
    let zehn = 10f64.powf(mindest.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|f| f * zehn)
        .find(|&s| s >= mindest * (1.0 - 1e-9))
        .unwrap_or(10.0 * zehn)
}

/// Mindestabstand der Marken auf dem Schirm in Pixeln.
const MARKENABSTAND_PX: f64 = 56.0;

/// Die Zahl einer Marke mit so vielen Nachkommastellen, wie der Schritt braucht.
fn markenzahl(s: f64, schritt: f64) -> String {
    let stellen = if schritt >= 1.0 || !schritt.is_finite() || schritt <= 0.0 {
        0
    } else {
        // Schritt 0,05 → zwei Stellen: so viele Zehnerschritte nach unten, wie nötig.
        (0_usize..6)
            .find(|n| schritt * 10f64.powi(i32::try_from(*n).unwrap_or(6)) >= 1.0 - 1e-9)
            .unwrap_or(6)
    };
    format!("{s:.stellen$}")
}

/// Wo der Name des Wegs steht (Schirm): in der Mitte des Wegs, seitlich versetzt.
#[must_use]
pub fn namensort(st: &[Stueck], k: Kamera) -> Option<Schirmpunkt> {
    let (p, winkel) = stelle(st, gesamt(st) / 2.0)?;
    let q = geometrie::zum_schirm(k, p);
    // Die Normale links vom Weg, auf dem Schirm (y nach unten).
    let (nx, ny) = (-winkel.sin(), -winkel.cos());
    Some(Schirmpunkt {
        x: q.x + nx * 24.0,
        y: q.y + ny * 24.0,
    })
}

/// Treffer auf den Namen des Wegs `w` an `z` (Schirm).
#[must_use]
pub fn trifft(b: &Skizzenbild, l: &[Skizzenlage], k: Kamera, nr: usize, z: Schirmpunkt) -> bool {
    let Some(w) = b.wege.get(nr) else {
        return false;
    };
    let st = stuecke(b, l, w);
    let Some(o) = namensort(&st, k) else {
        return false;
    };
    let zeichen = f64::from(u32::try_from(w.name.chars().count()).unwrap_or(0));
    let halb = 4.5 * zeichen + 10.0;
    (z.x - o.x).abs() <= halb && (z.y - o.y).abs() <= 11.0
}

/// Die Wege, gezeichnet über den Elementen: hervorgehoben mit Pfeil, Name und Marken der
/// Bogenlänge.
pub(crate) fn zeichnung(
    b: &Skizzenbild,
    l: &[Skizzenlage],
    k: Kamera,
    gewaehlt: &[super::bild::Teil],
    ueber: Option<super::bild::Teil>,
) -> Element {
    use super::bild::Teil;
    let eintraege: Vec<_> = b
        .wege
        .iter()
        .enumerate()
        .filter_map(|(nr, w)| {
            let st = stuecke(b, l, w);
            let linie = zug(&st);
            if linie.len() < 2 {
                return None;
            }
            let mut d = String::new();
            for (i, p) in linie.iter().enumerate() {
                let q = geometrie::zum_schirm(k, *p);
                let _ = write!(
                    d,
                    "{}{:.2},{:.2} ",
                    if i == 0 { "M" } else { "L" },
                    q.x,
                    q.y
                );
            }
            // Pfeil am Ende.
            let ganz = gesamt(&st);
            let (ende, winkel) = stelle(&st, ganz)?;
            let spitze = geometrie::zum_schirm(k, ende);
            let (dx, dy) = (winkel.cos(), -winkel.sin());
            let (nx, ny) = (-dy, dx);
            let pfeil = format!(
                "{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}",
                spitze.x,
                spitze.y,
                spitze.x - 11.0 * dx + 5.0 * nx,
                spitze.y - 11.0 * dy + 5.0 * ny,
                spitze.x - 11.0 * dx - 5.0 * nx,
                spitze.y - 11.0 * dy - 5.0 * ny,
            );
            // Marken in glatten Schritten der Bogenlänge.
            let schritt = teilung(MARKENABSTAND_PX / k.zoom().max(1e-12));
            let mut marken: Vec<(f64, f64, f64, f64, String)> = Vec::new();
            let mut s = 0.0;
            while s <= ganz * (1.0 + 1e-9) && marken.len() < 200 {
                if let Some((p, w)) = stelle(&st, s) {
                    let q = geometrie::zum_schirm(k, p);
                    let (nx, ny) = (w.sin(), w.cos());
                    marken.push((q.x, q.y, nx, ny, markenzahl(s, schritt)));
                }
                s += schritt;
            }
            let name = namensort(&st, k)?;
            let an = gewaehlt.contains(&Teil::Weg(nr));
            let drueber = ueber == Some(Teil::Weg(nr));
            Some((
                nr,
                w.name.clone(),
                d,
                pfeil,
                marken,
                name,
                an,
                drueber,
                ganz,
            ))
        })
        .collect();
    if eintraege.is_empty() {
        return rsx! {};
    }
    rsx! {
        g { class: "skizze-wege",
            for (nr, name, d, pfeil, marken, ort, an, drueber, ganz) in eintraege {
                g { key: "{nr}", class: if an { "skizze-weg gewaehlt" } else if drueber { "skizze-weg ueber" } else { "skizze-weg" },
                    title { "{name}: {crate::format::zahl(ganz)}" }
                    path { class: "skizze-weg-linie", d }
                    polygon { class: "skizze-weg-pfeil", points: pfeil }
                    for (i, (x, y, nx, ny, text)) in marken.into_iter().enumerate() {
                        g { key: "m{i}",
                            line { class: "skizze-weg-marke", x1: x - 4.0 * nx, y1: y - 4.0 * ny, x2: x + 4.0 * nx, y2: y + 4.0 * ny }
                            text { class: "skizze-weg-zahl", x: x + 7.0 * nx, y: y + 7.0 * ny + 3.0, "{text}" }
                        }
                    }
                    text { class: "skizze-weg-name", x: ort.x, y: ort.y + 4.0, text_anchor: "middle", "{name}" }
                }
            }
        }
    }
}

/// Die Zeile `path Name A B C` für die Punkte (Namen) des Entwurfs; zwischen zwei Punkten,
/// die mehrere Elemente verbinden, nennt `(M)` den Bogen. `None`, wenn zwei Punkte nicht
/// verbunden sind (Text mit dem Grund).
///
/// # Errors
/// Der Satz, warum der Weg nicht geht.
pub fn zeile(b: &Skizzenbild, name: &str, punkte: &[usize]) -> Result<String, String> {
    let [erster, _, ..] = punkte else {
        return Err(t!(
            "Ein Weg braucht mindestens zwei Punkte.",
            "A path needs at least two points."
        )
        .to_owned());
    };
    let name_von = |i: usize| b.punkte.get(i).map(|p| p.name.clone()).unwrap_or_default();
    let mut text = format!("path {name} {}", name_von(*erster));
    for paar in punkte.windows(2) {
        let [a, e] = paar else { continue };
        let treffer: Vec<Skizzenform> = b
            .elemente
            .iter()
            .map(|el| el.form)
            .filter(|f| match *f {
                Skizzenform::Linie { anfang, ende } | Skizzenform::Bogen { anfang, ende, .. } => {
                    (anfang, ende) == (*a, *e) || (ende, anfang) == (*a, *e)
                }
                Skizzenform::Kreis { .. } => false,
            })
            .collect();
        match treffer.as_slice() {
            [] => {
                return Err(format!(
                    "{} {} → {}",
                    t!(
                        "Keine Linie und kein Bogen verbindet",
                        "No line or arc connects"
                    ),
                    name_von(*a),
                    name_von(*e)
                ));
            }
            [Skizzenform::Bogen { mitte, .. }, _, ..]
            | [_, Skizzenform::Bogen { mitte, .. }, ..]
                if treffer.len() > 1 =>
            {
                // Mehrere Elemente: der Bogen steht mit seiner Mitte in Klammern.
                let _ = write!(text, " ({}) {}", name_von(*mitte), name_von(*e));
            }
            _ => {
                let _ = write!(text, " {}", name_von(*e));
            }
        }
    }
    Ok(text)
}

/// Ein freier Wegname: `Weg`, `Weg2`, …
#[must_use]
pub fn neuer_name(b: &Skizzenbild, punkte_und_wege: &[String]) -> String {
    let belegt = |n: &str| {
        b.wege.iter().any(|w| w.name == n)
            || b.punkte.iter().any(|p| p.name == n)
            || punkte_und_wege.iter().any(|p| p == n)
    };
    if !belegt("Weg") {
        return "Weg".to_owned();
    }
    (2..1000)
        .map(|i| format!("Weg{i}"))
        .find(|n| !belegt(n))
        .unwrap_or_else(|| "Weg".to_owned())
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use protokoll::{Bestimmtheit, Skizzenelement, Skizzenpunkt};

    use super::*;

    fn punkt(n: &str, x: f64, y: f64) -> Skizzenpunkt {
        Skizzenpunkt {
            name: n.into(),
            lage: [x, y],
            zeile: 0,
            frei: false,
        }
    }

    fn element(form: Skizzenform) -> Skizzenelement {
        Skizzenelement {
            form,
            konstruktion: false,
            zeile: 0,
            bestimmt: Bestimmtheit::Bestimmt,
        }
    }

    /// Strecke 100, Viertelkreis r = 50, Strecke 100 (wie `kern/tests/weg.rs`).
    fn bahn() -> (Skizzenbild, Vec<Skizzenlage>) {
        let l = vec![
            [0.0, 0.0],
            [100.0, 0.0],
            [100.0, 50.0],
            [150.0, 50.0],
            [150.0, 150.0],
        ];
        let b = Skizzenbild {
            punkte: ["O", "A", "M", "B", "C"]
                .iter()
                .zip(&l)
                .map(|(n, p)| punkt(n, p[0], p[1]))
                .collect(),
            elemente: vec![
                element(Skizzenform::Linie { anfang: 0, ende: 1 }),
                element(Skizzenform::Bogen {
                    mitte: 2,
                    anfang: 1,
                    ende: 3,
                }),
                element(Skizzenform::Linie { anfang: 3, ende: 4 }),
            ],
            bedingungen: Vec::new(),
            konturen: Vec::new(),
            schwerpunkt: None,
            hauptachse: None,
            umgeklappt: None,
            abtastungen: Vec::new(),
            offen: false,
            anmerkungen: Vec::new(),
            wege: vec![Skizzenweg {
                name: "Weg".into(),
                zeile: 0,
                punkte: vec![0, 1, 3, 4],
                stuecke: vec![(0, true), (1, true), (2, true)],
                laenge: 0.0,
            }],
        };
        (b, l)
    }

    /// Länge, Lage und Richtung gegen die Handrechnung (wie im Kern).
    #[test]
    fn bahn_gegen_handrechnung() {
        let (b, l) = bahn();
        let st = stuecke(&b, &l, &b.wege[0]);
        let ganz = 200.0 + 25.0 * PI;
        assert!((gesamt(&st) - ganz).abs() < 1e-9);
        let (p, w) = stelle(&st, 50.0).unwrap();
        assert!((p[0] - 50.0).abs() < 1e-9 && p[1].abs() < 1e-9 && w.abs() < 1e-9);
        // Mitte des Bogens: 100 + 25π/2 → Winkel π/8 vom Start, r = 50.
        let (p, w) = stelle(&st, 100.0 + 25.0 * PI / 2.0).unwrap();
        let a = -FRAC_PI_2 + PI / 4.0;
        assert!((p[0] - (100.0 + 50.0 * a.cos())).abs() < 1e-9);
        assert!((p[1] - (50.0 + 50.0 * a.sin())).abs() < 1e-9);
        assert!((w - PI / 4.0).abs() < 1e-9);
        let (p, w) = stelle(&st, ganz).unwrap();
        assert!((p[0] - 150.0).abs() < 1e-9 && (p[1] - 150.0).abs() < 1e-9);
        assert!((w - FRAC_PI_2).abs() < 1e-9);
    }

    /// Die Zeile für den Weg nennt die Punkte der Reihe nach; unverbundene gehen nicht.
    #[test]
    fn zeile_aus_punkten() {
        let (b, _) = bahn();
        assert_eq!(zeile(&b, "Weg", &[0, 1, 3, 4]).unwrap(), "path Weg O A B C");
        assert!(zeile(&b, "Weg", &[0, 4]).is_err());
        assert!(zeile(&b, "Weg", &[0]).is_err());
    }

    #[test]
    fn glatte_teilung() {
        assert!((teilung(0.3) - 0.5).abs() < 1e-12);
        assert!((teilung(7.0) - 10.0).abs() < 1e-12);
        assert!((teilung(20.0) - 20.0).abs() < 1e-12);
    }
}
