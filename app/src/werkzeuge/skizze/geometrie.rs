//! Reine Geometrie der Skizze: Lage und Schirm, Maße, Pfade, Raster. Ohne Dioxus, getestet.
//!
//! Die Skizze rechnet in ihrer eigenen Einheit mit `x` nach rechts und `y` nach oben; der
//! Schirm hat `y` nach unten. [`in_lage`] und [`aus_lage`] kehren `y` um, damit die
//! [`Kamera`] aus `zeiger.rs` unverändert für beide Bilder gilt.

#![expect(
    clippy::many_single_char_names,
    reason = "Punkte und Koordinaten heißen wie in der Zeichnung"
)]

use std::f64::consts::PI;
use std::fmt::Write as _;

use protokoll::{Kasten, Skizzenbedingung, Skizzenbezug, Skizzenbild, Skizzenform};

use crate::format::{einheit_schoen, kurz};
use crate::zeiger::{Kamera, Lagepunkt, Schirmpunkt, Zoombereich};

/// Ein Punkt der Skizze `[x, y]` (y nach oben), in der Einheit der Skizze.
pub type Skizzenlage = [f64; 2];

/// Skizze → Lage der Kamera (y nach unten).
#[must_use]
pub const fn in_lage(p: Skizzenlage) -> Lagepunkt {
    Lagepunkt { x: p[0], y: -p[1] }
}

/// Lage der Kamera → Skizze.
#[must_use]
pub const fn aus_lage(p: Lagepunkt) -> Skizzenlage {
    [p.x, -p.y]
}

/// Skizze → Schirm.
#[must_use]
pub fn zum_schirm(k: Kamera, p: Skizzenlage) -> Schirmpunkt {
    k.zum_schirm(in_lage(p))
}

/// Schirm → Skizze.
#[must_use]
pub fn zur_skizze(k: Kamera, p: Schirmpunkt) -> Skizzenlage {
    aus_lage(k.zur_lage(p))
}

/// `a − b`.
#[must_use]
pub fn sub(a: Skizzenlage, b: Skizzenlage) -> Skizzenlage {
    [a[0] - b[0], a[1] - b[1]]
}

/// Länge eines Vektors.
#[must_use]
pub fn laenge(a: Skizzenlage) -> f64 {
    a[0].hypot(a[1])
}

/// Mitte zweier Punkte.
#[must_use]
pub fn mitte(a: Skizzenlage, b: Skizzenlage) -> Skizzenlage {
    [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])]
}

/// Fußpunkt von `p` auf der Geraden durch `a` und `b`.
#[must_use]
pub fn fusspunkt(p: Skizzenlage, a: Skizzenlage, b: Skizzenlage) -> Skizzenlage {
    let d = sub(b, a);
    let l2 = d[0] * d[0] + d[1] * d[1];
    if l2 <= 0.0 {
        return a;
    }
    let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2;
    [a[0] + t * d[0], a[1] + t * d[1]]
}

/// Der gemessene Wert einer Bemaßung an den Lagen `l` (Winkel in Grad).
#[must_use]
pub fn gemessen(b: &Skizzenbedingung, l: &[Skizzenlage]) -> Option<f64> {
    let p = |i: usize| l.get(i).copied();
    match (b.wort.as_str(), b.bezuege.as_slice()) {
        ("distance", [Skizzenbezug::Punkt(a), Skizzenbezug::Punkt(c)]) => {
            Some(laenge(sub(p(*c)?, p(*a)?)))
        }
        ("distance", [Skizzenbezug::Punkt(q), Skizzenbezug::Gerade(a, c)]) => {
            let q = p(*q)?;
            Some(laenge(sub(q, fusspunkt(q, p(*a)?, p(*c)?))))
        }
        ("distance", [Skizzenbezug::Gerade(a, c), Skizzenbezug::Gerade(d, e)]) => {
            let m = mitte(p(*d)?, p(*e)?);
            Some(laenge(sub(m, fusspunkt(m, p(*a)?, p(*c)?))))
        }
        ("distance_x", [Skizzenbezug::Punkt(a), Skizzenbezug::Punkt(c)]) => {
            Some((p(*c)?[0] - p(*a)?[0]).abs())
        }
        ("distance_y", [Skizzenbezug::Punkt(a), Skizzenbezug::Punkt(c)]) => {
            Some((p(*c)?[1] - p(*a)?[1]).abs())
        }
        ("radius", [Skizzenbezug::Rund { mitte, rand }]) => {
            Some(laenge(sub(p(*rand)?, p(*mitte)?)))
        }
        ("diameter", [Skizzenbezug::Rund { mitte, rand }]) => {
            Some(2.0 * laenge(sub(p(*rand)?, p(*mitte)?)))
        }
        ("angle", [Skizzenbezug::Gerade(a, c), Skizzenbezug::Gerade(d, e)]) => {
            let u = sub(p(*c)?, p(*a)?);
            let v = sub(p(*e)?, p(*d)?);
            Some(
                (u[0] * v[1] - u[1] * v[0])
                    .atan2(u[0] * v[0] + u[1] * v[1])
                    .to_degrees()
                    .abs(),
            )
        }
        _ => None,
    }
}

/// Ob eine Bedingung ein Maß ist (hat einen Wert hinter `=`, nicht `fix`).
#[must_use]
pub fn ist_mass(b: &Skizzenbedingung) -> bool {
    !b.werte.is_empty() && b.wort != "fix"
}

/// Das kleine Zeichen einer Bedingung ohne Maß.
#[must_use]
pub fn zeichen(wort: &str) -> &'static str {
    match wort {
        "horizontal" => "—",
        "vertical" => "|",
        "parallel" => "∥",
        "perpendicular" => "⊥",
        "tangent" => "⌒",
        "equal" => "=",
        "symmetric" => "⋈",
        "midpoint" => "⊹",
        "fix" => "⚓",
        "coincident" => "◉",
        "on" => "∈",
        _ => "?",
    }
}

/// `2[mm]` wie sonst in der Oberfläche als `2 mm`; anderes bleibt.
#[must_use]
pub fn mit_leerzeichen(text: &str) -> String {
    match text.strip_suffix(']').and_then(|r| r.split_once('[')) {
        Some((zahl, einheit)) => format!("{} {}", zahl.trim(), einheit_schoen(einheit.trim())),
        None => text.to_owned(),
    }
}

/// Die Aufschrift eines Maßes: `b = 80` (gebunden mit Wert), `b ≈ 60` (gebunden ohne Wert:
/// gemessen) oder `40 mm` (Zahl).
#[must_use]
pub fn masstext(b: &Skizzenbedingung, l: &[Skizzenlage]) -> String {
    let Some(w) = b.werte.first() else {
        return String::new();
    };
    let vor = match b.wort.as_str() {
        "radius" => "R ",
        "diameter" => "⌀ ",
        _ => "",
    };
    let text = w.text.trim();
    let zahl = text
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == '-');
    match (zahl, w.wert) {
        (true, _) => format!("{vor}{}", mit_leerzeichen(text)),
        (false, Some(v)) => format!("{vor}{text} = {}", kurz(v)),
        (false, None) => match gemessen(b, l) {
            Some(v) => format!("{vor}{text} ≈ {}", kurz(v)),
            None => format!("{vor}{text}"),
        },
    }
}

/// Die Punkte, die eine Bedingung nennt.
#[must_use]
pub fn bezugspunkte(b: &Skizzenbedingung) -> Vec<usize> {
    b.bezuege
        .iter()
        .flat_map(|z| match *z {
            Skizzenbezug::Punkt(p) => vec![p],
            Skizzenbezug::Gerade(a, c) => vec![a, c],
            Skizzenbezug::Rund { mitte, rand } => vec![mitte, rand],
        })
        .collect()
}

/// Punkte, die eine überbestimmte Bedingung nennt (sie werden rot).
#[must_use]
pub fn ueberbestimmte_punkte(b: &Skizzenbild) -> Vec<usize> {
    b.bedingungen
        .iter()
        .filter(|c| c.ueberbestimmt)
        .flat_map(bezugspunkte)
        .collect()
}

/// Ein SVG-Pfadstück für ein Element auf dem Schirm (`s`: Schirmpunkte der Skizzenpunkte).
/// `umgekehrt`: von hinten durchlaufen (für Konturen); `anfang`: mit `M` beginnen.
#[must_use]
pub fn pfadstueck(
    form: Skizzenform,
    s: &[Schirmpunkt],
    umgekehrt: bool,
    anfang: bool,
) -> Option<String> {
    let p = |i: usize| s.get(i).copied();
    let abstand = |a: Schirmpunkt, b: Schirmpunkt| (a.x - b.x).hypot(a.y - b.y);
    let mut d = String::new();
    match form {
        Skizzenform::Linie { anfang: a, ende: e } => {
            let (a, e) = if umgekehrt { (e, a) } else { (a, e) };
            let (pa, pe) = (p(a)?, p(e)?);
            if anfang {
                let _ = write!(d, "M{:.2},{:.2} ", pa.x, pa.y);
            }
            let _ = write!(d, "L{:.2},{:.2} ", pe.x, pe.y);
        }
        Skizzenform::Bogen {
            mitte: m,
            anfang: a,
            ende: e,
        } => {
            let (pm, pa, pe) = (p(m)?, p(a)?, p(e)?);
            let r = abstand(pa, pm);
            // Winkel in der Skizze (y nach oben): auf dem Schirm ist y umgekehrt.
            let wa = (pm.y - pa.y).atan2(pa.x - pm.x);
            let we = (pm.y - pe.y).atan2(pe.x - pm.x);
            let mut delta = we - wa;
            while delta <= 0.0 {
                delta += 2.0 * PI;
            }
            let gross = u8::from(delta > PI);
            // Gegen den Uhrzeiger in der Skizze ist auf dem Schirm (y nach unten) der
            // negative Drehsinn: Flag 0; rückwärts 1.
            let (von, nach, dreh) = if umgekehrt { (pe, pa, 1) } else { (pa, pe, 0) };
            if anfang {
                let _ = write!(d, "M{:.2},{:.2} ", von.x, von.y);
            }
            let _ = write!(
                d,
                "A{r:.2},{r:.2} 0 {gross} {dreh} {:.2},{:.2} ",
                nach.x, nach.y
            );
        }
        Skizzenform::Kreis { mitte: m, rand } => {
            let pm = p(m)?;
            let r = abstand(p(rand)?, pm);
            let _ = write!(
                d,
                "M{:.2},{:.2} A{r:.2},{r:.2} 0 1 1 {:.2},{:.2} A{r:.2},{r:.2} 0 1 1 {:.2},{:.2} ",
                pm.x - r,
                pm.y,
                pm.x + r,
                pm.y,
                pm.x - r,
                pm.y
            );
        }
    }
    Some(d)
}

/// Die gefüllte Fläche: alle Konturen in einem Pfad (Füllregel gerade/ungerade).
#[must_use]
pub fn flaechenpfad(bild: &Skizzenbild, s: &[Schirmpunkt]) -> String {
    let mut d = String::new();
    for k in &bild.konturen {
        for (i, (e, umgekehrt)) in k.kanten.iter().enumerate() {
            if let Some(el) = bild.elemente.get(*e)
                && let Some(stueck) = pfadstueck(el.form, s, *umgekehrt, i == 0)
            {
                d.push_str(&stueck);
            }
        }
        d.push('Z');
    }
    d
}

/// Der Umfang der Skizze in der Lage der Kamera (mit Ursprung, damit die Achsen sichtbar
/// sind; Kreise mit ihrem Radius).
#[must_use]
pub fn umfang(bild: &Skizzenbild, l: &[Skizzenlage]) -> Kasten {
    let mut xs = vec![0.0_f64];
    let mut ys = vec![0.0_f64];
    for p in l {
        xs.push(p[0]);
        ys.push(p[1]);
    }
    for e in &bild.elemente {
        if let Skizzenform::Kreis { mitte, rand }
        | Skizzenform::Bogen {
            mitte,
            anfang: rand,
            ..
        } = e.form
            && let (Some(m), Some(r)) = (l.get(mitte), l.get(rand))
        {
            let r = laenge(sub(*r, *m));
            xs.extend([m[0] - r, m[0] + r]);
            ys.extend([m[1] - r, m[1] + r]);
        }
    }
    let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
    let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (x0, x1, y0, y1) = (min(&xs), max(&xs), min(&ys), max(&ys));
    // In der Lage der Kamera ist y umgekehrt: oben ist −y1.
    Kasten {
        x: x0,
        y: -y1,
        breite: x1 - x0,
        hoehe: y1 - y0,
    }
}

/// Rand beim Einpassen in Pixeln (Platz für Maße).
pub const RAND: f64 = 56.0;

/// Die Kamera, die die ganze Skizze in eine Fläche von `breite` × `hoehe` legt. Mit
/// `je_achse` (zwei Achseneinheiten) füllt jede Achse für sich die Fläche.
#[must_use]
pub fn eingepasst(
    bild: &Skizzenbild,
    l: &[Skizzenlage],
    breite: f64,
    hoehe: f64,
    je_achse: bool,
) -> Kamera {
    let k = umfang(bild, l);
    let k = if k.breite <= 0.0 && k.hoehe <= 0.0 {
        // Leer: ein Feld von 100 Einheiten um den Ursprung.
        Kasten {
            x: -50.0,
            y: -50.0,
            breite: 100.0,
            hoehe: 100.0,
        }
    } else {
        k
    };
    if je_achse {
        Kamera::eingepasst_je_achse(&k, breite, hoehe, RAND, RAND, Zoombereich::SKIZZE)
    } else {
        Kamera::eingepasst_in(&k, breite, hoehe, RAND, Zoombereich::SKIZZE, f64::INFINITY)
    }
}

/// Raster und Achsen auf dem Schirm.
#[derive(Debug, Clone, PartialEq)]
pub struct Raster {
    /// Abstand der Rasterlinien in `x` in der Einheit der Skizze.
    pub schritt: f64,
    /// Abstand der Rasterlinien in `y` (bei zwei Achseneinheiten ein anderer).
    pub schritt_y: f64,
    /// Senkrechte Linien (x auf dem Schirm) mit ihrem Wert.
    pub senkrecht: Vec<(f64, f64)>,
    /// Waagrechte Linien (y auf dem Schirm) mit ihrem Wert.
    pub waagrecht: Vec<(f64, f64)>,
    /// Der Ursprung auf dem Schirm.
    pub ursprung: Schirmpunkt,
}

/// Höchstens so viele Rasterlinien je Richtung.
const RASTER_HOECHSTENS: usize = 400;

/// Abstand des Rasters: 1, 2 oder 5 mal eine Zehnerpotenz, mindestens 24 Pixel beim Zoom
/// `zoom` (Pixel je Einheit).
#[must_use]
pub fn rasterschritt(zoom: f64) -> f64 {
    let roh = 24.0 / zoom;
    let p = 10f64.powf(roh.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|f| f * p)
        .find(|x| *x >= roh)
        .unwrap_or(10.0 * p)
}

/// Das Raster für eine Fläche von `breite` × `hoehe`: Abstand 1, 2 oder 5 mal einer
/// Zehnerpotenz, mindestens 24 Pixel.
#[must_use]
pub fn raster(k: Kamera, breite: f64, hoehe: f64) -> Raster {
    let schritt = rasterschritt(k.zoom());
    let schritt_y = rasterschritt(k.zoom() * k.ystreck());
    let oben_links = zur_skizze(k, Schirmpunkt { x: 0.0, y: 0.0 });
    let unten_rechts = zur_skizze(
        k,
        Schirmpunkt {
            x: breite,
            y: hoehe,
        },
    );
    let linien = |von: f64, bis: f64, schritt: f64, zu: &dyn Fn(f64) -> f64| {
        let mut v = Vec::new();
        // Das Vielfache wird je Linie neu gebildet, damit die Null genau null ist.
        let mut n = (von / schritt).floor();
        while n * schritt <= bis && v.len() < RASTER_HOECHSTENS {
            let x = n * schritt;
            v.push((zu(x), x));
            n += 1.0;
        }
        v
    };
    let senkrecht = linien(oben_links[0], unten_rechts[0], schritt, &|x| {
        zum_schirm(k, [x, 0.0]).x
    });
    let waagrecht = linien(unten_rechts[1], oben_links[1], schritt_y, &|y| {
        zum_schirm(k, [0.0, y]).y
    });
    Raster {
        schritt,
        schritt_y,
        senkrecht,
        waagrecht,
        ursprung: zum_schirm(k, [0.0, 0.0]),
    }
}

#[cfg(test)]
mod tests {
    use protokoll::Masswert;

    use super::*;

    fn nah(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    fn mass(
        art: &str,
        bezuege: Vec<Skizzenbezug>,
        text: &str,
        zahl: Option<f64>,
    ) -> Skizzenbedingung {
        Skizzenbedingung {
            wort: art.to_owned(),
            bezuege,
            werte: vec![Masswert {
                text: text.to_owned(),
                wert: zahl,
            }],
            zeile: 0,
            ueberbestimmt: false,
        }
    }

    #[test]
    fn lage_kehrt_y_um_und_zurueck() {
        let k = Kamera::eingepasst_in(
            &Kasten {
                x: 0.0,
                y: -10.0,
                breite: 10.0,
                hoehe: 10.0,
            },
            200.0,
            200.0,
            0.0,
            Zoombereich::SKIZZE,
            f64::INFINITY,
        );
        let oben = zum_schirm(k, [0.0, 10.0]);
        let unten = zum_schirm(k, [0.0, 0.0]);
        assert!(oben.y < unten.y, "y der Skizze zeigt nach oben");
        let p = zur_skizze(k, zum_schirm(k, [3.0, 4.0]));
        assert!(nah(p[0], 3.0) && nah(p[1], 4.0));
    }

    #[test]
    fn masse_werden_gemessen() {
        let l = [[0.0, 0.0], [3.0, 4.0], [10.0, 0.0], [10.0, 5.0]];
        let d = mass(
            "distance",
            vec![Skizzenbezug::Punkt(0), Skizzenbezug::Punkt(1)],
            "a",
            None,
        );
        assert!(gemessen(&d, &l).is_some_and(|v| nah(v, 5.0)));
        let x = mass(
            "distance_x",
            vec![Skizzenbezug::Punkt(0), Skizzenbezug::Punkt(1)],
            "a",
            None,
        );
        assert!(gemessen(&x, &l).is_some_and(|v| nah(v, 3.0)));
        let w = mass(
            "angle",
            vec![Skizzenbezug::Gerade(0, 2), Skizzenbezug::Gerade(2, 3)],
            "w",
            None,
        );
        assert!(gemessen(&w, &l).is_some_and(|v| nah(v, 90.0)));
        let r = mass(
            "diameter",
            vec![Skizzenbezug::Rund { mitte: 0, rand: 1 }],
            "d",
            None,
        );
        assert!(gemessen(&r, &l).is_some_and(|v| nah(v, 10.0)));
    }

    #[test]
    fn masstext_zeigt_bindung_zahl_und_messung() {
        let l = [[0.0, 0.0], [3.0, 4.0]];
        let bez = vec![Skizzenbezug::Punkt(0), Skizzenbezug::Punkt(1)];
        assert_eq!(
            masstext(&mass("distance", bez.clone(), "40[mm]", None), &l),
            "40 mm"
        );
        assert_eq!(
            masstext(&mass("distance", bez.clone(), "b", Some(80.0)), &l),
            "b = 80"
        );
        assert_eq!(masstext(&mass("distance", bez, "b", None), &l), "b ≈ 5");
    }

    #[test]
    fn bogen_gegen_den_uhrzeiger_ist_auf_dem_schirm_flag_null() {
        // Viertelbogen um 0 von (1,0) nach (0,1), gegen den Uhrzeiger: kleiner Bogen.
        let k = Kamera::default();
        let s: Vec<Schirmpunkt> = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]
            .iter()
            .map(|p| zum_schirm(k, *p))
            .collect();
        let d = pfadstueck(
            Skizzenform::Bogen {
                mitte: 0,
                anfang: 1,
                ende: 2,
            },
            &s,
            false,
            true,
        );
        assert_eq!(
            d.as_deref(),
            Some("M1.00,0.00 A1.00,1.00 0 0 0 0.00,-1.00 ")
        );
        // Von (0,1) nach (1,0) gegen den Uhrzeiger ist der große Bogen.
        let d = pfadstueck(
            Skizzenform::Bogen {
                mitte: 0,
                anfang: 2,
                ende: 1,
            },
            &s,
            false,
            true,
        );
        assert!(d.is_some_and(|d| d.contains(" 0 1 0 ")));
    }

    #[test]
    fn einpassen_nimmt_den_ursprung_mit_und_vergroessert() {
        let bild = Skizzenbild {
            punkte: Vec::new(),
            elemente: Vec::new(),
            bedingungen: Vec::new(),
            konturen: Vec::new(),
            schwerpunkt: None,
            hauptachse: None,
            umgeklappt: None,
            abtastungen: Vec::new(),
            wege: Vec::new(),
            offen: false,
            anmerkungen: Vec::new(),
        };
        let l = [[10.0, 10.0], [20.0, 20.0]];
        let k = umfang(&bild, &l);
        assert!(nah(k.x, 0.0) && nah(k.y, -20.0) && nah(k.breite, 20.0) && nah(k.hoehe, 20.0));
        // 20 mm auf 400 Pixel: groß, nicht bei Zoom 1 gedeckelt.
        let kam = eingepasst(&bild, &l, 400.0 + 2.0 * RAND, 400.0 + 2.0 * RAND, false);
        assert!(nah(kam.zoom(), 20.0));
    }

    #[test]
    fn raster_hat_runde_schritte() {
        let k = Kamera::eingepasst_in(
            &Kasten {
                x: 0.0,
                y: -100.0,
                breite: 100.0,
                hoehe: 100.0,
            },
            500.0,
            500.0,
            0.0,
            Zoombereich::SKIZZE,
            f64::INFINITY,
        );
        // 5 Pixel je Einheit: mindestens 24 Pixel → Schritt 5.
        let r = raster(k, 500.0, 500.0);
        assert!(nah(r.schritt, 5.0));
        assert!(r.senkrecht.len() >= 20 && r.senkrecht.len() <= 22);
    }
}
