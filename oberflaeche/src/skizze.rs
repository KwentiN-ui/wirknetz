//! Die Skizze als erstes Werkzeug (GUI Scheibe 8): Arbeitsfläche im Rahmen von
//! [`crate::werkzeugrahmen`].
//!
//! Gezeichnet wird in SVG mit Bildschirmkoordinaten (Striche bleiben beim Zoomen gleich
//! dick); `y` läuft nach rechts, `z` nach oben. Farben wie im CAD: bestimmt schwarz, frei
//! blau, überbestimmt rot. Die Fläche ist gefüllt (Löcher frei), Schwerpunkt und
//! Hauptachsen stehen in der Skizze. Ziehen eines Punkts löst live auf dem Server; beim
//! Loslassen gehen nur die geänderten Punkte in den Text. Doppelklick auf ein Maß bindet
//! es an eine Größe des Modells.

#![expect(
    clippy::many_single_char_names,
    reason = "Punkte und Koordinaten heißen wie in der Zeichnung"
)]

use std::f64::consts::PI;
use std::fmt::Write as _;

use leptos::prelude::*;
use protokoll::{
    Bestimmtheit, Skizzenbedingung, Skizzenbefehl, Skizzenbezug, Skizzenbild, Skizzenform,
    Werkzeugart, Werkzeugbefehl, Werkzeugeigen, Werkzeuggriff, Werkzeuginhalt, Werkzeuglage,
};

mod zeichnen;

use crate::format::kurz;
use crate::werkzeugrahmen::{Knopf, Knopfart, Registereintrag, Werkzeugkontext};
use zeichnen::{Anker, Bedingungswahl, Wahl, Zeichenart};

/// Der Eintrag der Skizze im Register.
pub(crate) const EINTRAG: Registereintrag = Registereintrag {
    art: Werkzeugart::Skizze,
    name: || t!("Skizze", "Sketch"),
    symbol: "⬠",
    knoepfe: KNOEPFE,
    flaeche: |k| view! { <Skizzenflaeche kontext=k/> }.into_any(),
};

/// Die Knöpfe der Werkzeugleiste.
const KNOEPFE: &[Knopf] = &[
    Knopf {
        id: "waehlen",
        zeichen: "↖",
        name: || {
            t!(
                "Wählen und ziehen: Punkte ziehen löst live, Doppelklick auf ein Maß bindet es",
                "Select and drag: dragging points solves live, double-click a dimension to bind it"
            )
        },
        taste: Some("escape"),
        art: Knopfart::Modus,
        gruppe: false,
    },
    Knopf {
        id: "punkt",
        zeichen: "•",
        name: || t!("Punkt setzen (P)", "Place a point (P)"),
        taste: Some("p"),
        art: Knopfart::Modus,
        gruppe: false,
    },
    Knopf {
        id: "linie",
        zeichen: "╱",
        name: || {
            t!(
                "Linienzug: Punkt für Punkt klicken, auf den ersten Punkt schließt, Doppelklick oder Esc beendet (L)",
                "Polyline: click point by point, clicking the first point closes, double-click or Esc finishes (L)"
            )
        },
        taste: Some("l"),
        art: Knopfart::Modus,
        gruppe: false,
    },
    Knopf {
        id: "bogen",
        zeichen: "◠",
        name: || {
            t!(
                "Bogen durch drei Punkte: Anfang klicken, Ende klicken, dann mit der Maus die Wölbung legen und klicken (A)",
                "Three-point arc: click the start, click the end, then move the mouse to shape the arc and click (A)"
            )
        },
        taste: Some("a"),
        art: Knopfart::Modus,
        gruppe: false,
    },
    Knopf {
        id: "kreis",
        zeichen: "○",
        name: || {
            t!(
                "Kreis: Mitte, dann Randpunkt (C)",
                "Circle: centre, then rim point (C)"
            )
        },
        taste: Some("c"),
        art: Knopfart::Modus,
        gruppe: false,
    },
    Knopf {
        id: "konstruktion",
        zeichen: "┄",
        name: || {
            t!(
                "Gewählte Elemente zu Hilfslinien machen und zurück (K)",
                "Toggle construction geometry for the selected elements (K)"
            )
        },
        taste: Some("k"),
        art: Knopfart::Handlung,
        gruppe: true,
    },
    Knopf {
        id: "horizontal",
        zeichen: "━",
        name: || {
            t!(
                "Waagrecht: Linien oder zwei Punkte (H)",
                "Horizontal: lines or two points (H)"
            )
        },
        taste: Some("h"),
        art: Knopfart::Handlung,
        gruppe: true,
    },
    Knopf {
        id: "vertical",
        zeichen: "┃",
        name: || {
            t!(
                "Senkrecht: Linien oder zwei Punkte (V)",
                "Vertical: lines or two points (V)"
            )
        },
        taste: Some("v"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "parallel",
        zeichen: "∥",
        name: || t!("Parallel: zwei Linien (U)", "Parallel: two lines (U)"),
        taste: Some("u"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "perpendicular",
        zeichen: "⊥",
        name: || {
            t!(
                "Rechtwinklig: zwei Linien (N)",
                "Perpendicular: two lines (N)"
            )
        },
        taste: Some("n"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "tangent",
        zeichen: "⌒",
        name: || {
            t!(
                "Tangential: Linie und Kreis oder zwei Kreise (T)",
                "Tangent: line and circle or two circles (T)"
            )
        },
        taste: Some("t"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "equal",
        zeichen: "=",
        name: || {
            t!(
                "Gleich lang oder gleicher Radius (E)",
                "Equal length or equal radius (E)"
            )
        },
        taste: Some("e"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "symmetric",
        zeichen: "⇹",
        name: || {
            t!(
                "Symmetrisch: zwei Punkte und die Spiegellinie (S)",
                "Symmetric: two points and the mirror line (S)"
            )
        },
        taste: Some("s"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "coincident",
        zeichen: "◉",
        name: || {
            t!(
                "Deckungsgleich: zwei Punkte (O)",
                "Coincident: two points (O)"
            )
        },
        taste: Some("o"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "on",
        zeichen: "⊙",
        name: || {
            t!(
                "Punkt auf Linie oder Kreis (I)",
                "Point on line or circle (I)"
            )
        },
        taste: Some("i"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "fix",
        zeichen: "⚓",
        name: || {
            t!(
                "Punkt an seiner Lage festhalten (X)",
                "Fix a point at its position (X)"
            )
        },
        taste: Some("x"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "distance",
        zeichen: "↔",
        name: || {
            t!(
                "Abstand bemaßen, mit dem gemessenen Wert (D); Doppelklick auf das Maß bindet es an eine Größe",
                "Dimension a distance with the measured value (D); double-click the dimension to bind it to a quantity"
            )
        },
        taste: Some("d"),
        art: Knopfart::Handlung,
        gruppe: true,
    },
    Knopf {
        id: "angle",
        zeichen: "∠",
        name: || {
            t!(
                "Winkel zwischen zwei Linien bemaßen (W)",
                "Dimension the angle between two lines (W)"
            )
        },
        taste: Some("w"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "radius",
        zeichen: "R",
        name: || {
            t!(
                "Radius eines Kreises oder Bogens bemaßen (R)",
                "Dimension the radius of a circle or arc (R)"
            )
        },
        taste: Some("r"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "entfernen",
        zeichen: "🗑",
        name: || {
            t!(
                "Gewähltes entfernen, mit allem, was daran hängt",
                "Delete the selection with everything attached to it"
            )
        },
        taste: Some("delete"),
        art: Knopfart::Handlung,
        gruppe: true,
    },
    Knopf {
        id: "einpassen",
        zeichen: "⤢",
        name: || t!("Ganze Skizze zeigen", "Fit the whole sketch"),
        taste: Some("f"),
        art: Knopfart::Handlung,
        gruppe: false,
    },
    Knopf {
        id: "ergebnisse",
        zeichen: "⊕",
        name: || {
            t!(
                "Schwerpunkt und Hauptachsen in der Skizze zeigen",
                "Show centroid and principal axes in the sketch"
            )
        },
        taste: None,
        art: Knopfart::Schalter,
        gruppe: false,
    },
];

/// Farben wie im CAD.
const BESTIMMT: &str = "#1d1d1f";
const FREI: &str = "#1565c0";
const UEBER: &str = "#c62828";
const GEWAEHLT: &str = "#e37400";

/// Was in der Skizze gewählt sein kann.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Teil {
    Punkt(usize),
    Element(usize),
    Bedingung(usize),
}

/// Ausschnitt: Bildpunkt = Ursprung + Lage · Maßstab (z nach oben).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sicht {
    ox: f64,
    oy: f64,
    m: f64,
}

impl Sicht {
    fn bild(self, p: [f64; 2]) -> (f64, f64) {
        (self.ox + p[0] * self.m, self.oy - p[1] * self.m)
    }

    fn lage(self, x: f64, y: f64) -> [f64; 2] {
        [(x - self.ox) / self.m, (self.oy - y) / self.m]
    }
}

/// Was der Zeiger gerade zieht.
#[derive(Debug, Clone)]
enum Zug {
    /// Einen Punkt (Platz, Name); `bewegt`, sobald er sich bewegt hat.
    Punkt {
        nr: usize,
        name: String,
        bewegt: bool,
    },
    /// Einen Rahmen zum Wählen (Umschalt + Ziehen auf freier Fläche), in Bildpunkten des
    /// Felds.
    Rahmen {
        start: (f64, f64),
        jetzt: (f64, f64),
    },
    /// Den Ausschnitt.
    Schwenk {
        x: f64,
        y: f64,
        sicht: Sicht,
        bewegt: bool,
    },
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn laenge(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

/// Fußpunkt von `p` auf der Geraden durch `a` und `b`.
fn fusspunkt(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let d = sub(b, a);
    let l2 = d[0] * d[0] + d[1] * d[1];
    if l2 <= 0.0 {
        return a;
    }
    let t = ((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2;
    [a[0] + t * d[0], a[1] + t * d[1]]
}

/// Die Lagen, die gerade gelten: beim Ziehen die live gelösten, sonst die des Stands.
fn lagen(kontext: Werkzeugkontext, bild: &Skizzenbild) -> Vec<[f64; 2]> {
    kontext
        .live
        .with(|l| match l.as_ref().and_then(|l| l.lage.as_ref()) {
            Some(Werkzeuglage::Skizze(v)) if v.len() == bild.punkte.len() => Some(v.clone()),
            _ => None,
        })
        .unwrap_or_else(|| bild.punkte.iter().map(|p| p.lage).collect())
}

/// Der gemessene Wert einer Bemaßung an der Lage (Winkel in Grad).
fn gemessen(b: &Skizzenbedingung, l: &[[f64; 2]]) -> Option<f64> {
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
            let mitte = mitte(p(*d)?, p(*e)?);
            Some(laenge(sub(mitte, fusspunkt(mitte, p(*a)?, p(*c)?))))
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

fn mitte(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])]
}

/// Ob eine Bedingung ein Maß ist (hat einen Wert hinter `=`, nicht `fix`).
fn ist_mass(b: &Skizzenbedingung) -> bool {
    !b.werte.is_empty() && b.wort != "fix"
}

/// Das kleine Zeichen einer Bedingung ohne Maß.
fn zeichen(wort: &str) -> &'static str {
    match wort {
        "horizontal" => "—",
        "vertical" => "|",
        "parallel" => "∥",
        "perpendicular" => "⊥",
        "tangent" => "⌒",
        "equal" => "=",
        "symmetric" => "⋈",
        "fix" => "⚓",
        "coincident" => "◉",
        "on" => "∈",
        _ => "?",
    }
}

/// Die Aufschrift eines Maßes: `b = 80`, `b ≈ 60` (ohne Wert: gemessen) oder `40[mm]`.
fn masstext(b: &Skizzenbedingung, l: &[[f64; 2]]) -> String {
    let Some(w) = b.werte.first() else {
        return String::new();
    };
    let vor = match b.wort.as_str() {
        "radius" => "R ",
        "diameter" => "⌀ ",
        _ => "",
    };
    let zahl = w
        .text
        .trim()
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == '-');
    match (zahl, w.wert) {
        (true, _) => format!("{vor}{}", mit_leerzeichen(w.text.trim())),
        (false, Some(v)) => format!("{vor}{} = {}", w.text.trim(), kurz(v)),
        (false, None) => match gemessen(b, l) {
            Some(v) => format!("{vor}{} ≈ {}", w.text.trim(), kurz(v)),
            None => format!("{vor}{}", w.text.trim()),
        },
    }
}

/// `2[mm]` wie sonst in der Oberfläche als `2 mm`; anderes bleibt.
fn mit_leerzeichen(text: &str) -> String {
    match text.strip_suffix(']').and_then(|r| r.split_once('[')) {
        Some((zahl, einheit)) => format!(
            "{} {}",
            zahl.trim(),
            crate::format::einheit_schoen(einheit.trim())
        ),
        None => text.to_owned(),
    }
}

/// Ein SVG-Pfad für ein Element (`umgekehrt`: von hinten durchlaufen, für Konturen).
fn pfadstueck(
    form: Skizzenform,
    l: &[[f64; 2]],
    s: Sicht,
    umgekehrt: bool,
    anfang: bool,
) -> Option<String> {
    let p = |i: usize| l.get(i).copied().map(|q| s.bild(q));
    let mut d = String::new();
    match form {
        Skizzenform::Linie { anfang: a, ende: e } => {
            let (a, e) = if umgekehrt { (e, a) } else { (a, e) };
            let ((ax, ay), (ex, ey)) = (p(a)?, p(e)?);
            if anfang {
                let _ = write!(d, "M{ax:.2},{ay:.2} ");
            }
            let _ = write!(d, "L{ex:.2},{ey:.2} ");
        }
        Skizzenform::Bogen {
            mitte: m,
            anfang: a,
            ende: e,
        } => {
            let (lm, la, le) = (l.get(m)?, l.get(a)?, l.get(e)?);
            let r = laenge(sub(*la, *lm)) * s.m;
            let wa = (la[1] - lm[1]).atan2(la[0] - lm[0]);
            let we = (le[1] - lm[1]).atan2(le[0] - lm[0]);
            let mut delta = we - wa;
            while delta <= 0.0 {
                delta += 2.0 * PI;
            }
            let gross = u8::from(delta > PI);
            // Das Bild kehrt z um, Drehsinn auf dem Schirm bleibt: gegen den Uhrzeiger ist
            // im SVG (y nach unten) der negative Drehsinn, Flag 0.
            let (von, nach, dreh) = if umgekehrt { (e, a, 1) } else { (a, e, 0) };
            let ((vx, vy), (nx, ny)) = (p(von)?, p(nach)?);
            if anfang {
                let _ = write!(d, "M{vx:.2},{vy:.2} ");
            }
            let _ = write!(d, "A{r:.2},{r:.2} 0 {gross} {dreh} {nx:.2},{ny:.2} ");
        }
        Skizzenform::Kreis { mitte: m, rand } => {
            let (mx, my) = p(m)?;
            let r = laenge(sub(*l.get(rand)?, *l.get(m)?)) * s.m;
            let _ = write!(
                d,
                "M{:.2},{my:.2} A{r:.2},{r:.2} 0 1 1 {:.2},{my:.2} A{r:.2},{r:.2} 0 1 1 {:.2},{my:.2} ",
                mx - r,
                mx + r,
                mx - r
            );
        }
    }
    Some(d)
}

/// Die gefüllte Fläche: alle Konturen in einem Pfad (gerade/ungerade).
fn flaechenpfad(bild: &Skizzenbild, l: &[[f64; 2]], s: Sicht) -> String {
    let mut d = String::new();
    for k in &bild.konturen {
        for (i, (e, umgekehrt)) in k.kanten.iter().enumerate() {
            if let Some(el) = bild.elemente.get(*e)
                && let Some(stueck) = pfadstueck(el.form, l, s, *umgekehrt, i == 0)
            {
                d.push_str(&stueck);
            }
        }
        d.push('Z');
    }
    d
}

/// Die Punkte, die eine Bedingung nennt.
fn bezugspunkte(b: &Skizzenbedingung) -> Vec<usize> {
    b.bezuege
        .iter()
        .flat_map(|z| match *z {
            Skizzenbezug::Punkt(p) => vec![p],
            Skizzenbezug::Gerade(a, c) => vec![a, c],
            Skizzenbezug::Rund { mitte, rand } => vec![mitte, rand],
        })
        .collect()
}

/// Die Arbeitsfläche der Skizze.
#[component]
fn Skizzenflaeche(kontext: Werkzeugkontext) -> impl IntoView {
    let bild = Memo::new(move |_| {
        kontext.stand.with(|s| {
            s.as_ref().map(|s| match &s.inhalt {
                Werkzeuginhalt::Skizze(b) => b.clone(),
            })
        })
    });
    let feld = NodeRef::<leptos::html::Div>::new();
    let sicht = RwSignal::new(None::<Sicht>);
    let auswahl = RwSignal::new(Vec::<Teil>::new());
    let ueber = RwSignal::new(None::<Teil>);
    let zug = StoredValue::new(None::<Zug>);
    let rahmen = RwSignal::new(None::<((f64, f64), (f64, f64))>);
    let masz = RwSignal::new((800.0_f64, 500.0_f64));
    // Der Entwurf, der gerade gezeichnet wird, und wo der Zeiger gefangen ist.
    let entwurf = RwSignal::new(Vec::<Anker>::new());
    let zeiger = RwSignal::new(None::<Anker>);
    let zeichenart = Memo::new(move |_| kontext.modus.with(|m| Zeichenart::aus_modus(m)));
    let melde = move |text: String| {
        if let Some(b) = use_context::<crate::zeichnen::Bearbeiten>() {
            b.melde(text, true);
        }
    };
    // Einen Entwurf abschließen: seine Zeilen gehen in den Text.
    let fertig = move |geschlossen: bool| {
        let anker = entwurf.get_untracked();
        entwurf.set(Vec::new());
        let Some(art) = zeichenart.get_untracked() else {
            return;
        };
        let zeilen = bild.with_untracked(|b| {
            b.as_ref().map_or_else(Vec::new, |b| {
                let l = lagen(kontext, b);
                zeichnen::zeilen_fuer(art, &anker, geschlossen, b, &l, &kontext.einheit())
            })
        });
        if !zeilen.is_empty() {
            kontext.sende(
                Werkzeugbefehl::ZeilenEinfuegen(zeilen),
                t!(
                    "Gezeichnet (Strg+Z nimmt es zurück)",
                    "Drawn (Ctrl+Z takes it back)"
                ),
            );
        }
    };
    // Wechsel des Modus schließt einen Linienzug ab; anderes Halbfertiges fällt weg.
    Effect::new(move |vorher: Option<Option<Zeichenart>>| {
        let jetzt = zeichenart.get();
        if vorher.is_some() {
            if vorher.flatten() == Some(Zeichenart::Linie)
                && entwurf.with_untracked(|e| e.len() >= 2)
            {
                // Der Modus ist schon umgestellt: mit der Art des Entwurfs abschließen.
                let anker = entwurf.get_untracked();
                entwurf.set(Vec::new());
                let zeilen = bild.with_untracked(|b| {
                    b.as_ref().map_or_else(Vec::new, |b| {
                        let l = lagen(kontext, b);
                        zeichnen::zeilen_fuer(
                            Zeichenart::Linie,
                            &anker,
                            false,
                            b,
                            &l,
                            &kontext.einheit(),
                        )
                    })
                });
                if !zeilen.is_empty() {
                    kontext.sende(
                        Werkzeugbefehl::ZeilenEinfuegen(zeilen),
                        t!(
                            "Gezeichnet (Strg+Z nimmt es zurück)",
                            "Drawn (Ctrl+Z takes it back)"
                        ),
                    );
                }
            } else {
                entwurf.set(Vec::new());
            }
            zeiger.set(None);
        }
        jetzt
    });

    let feldmass = move || {
        feld.get_untracked().map(|f| {
            let r = f.get_bounding_client_rect();
            (
                r.width().max(100.0),
                r.height().max(100.0),
                r.left(),
                r.top(),
            )
        })
    };
    // Ganze Skizze in den Ausschnitt.
    let einpassen = move || {
        let Some((w, h, _, _)) = feldmass() else {
            return;
        };
        masz.set((w, h));
        let lagen: Vec<[f64; 2]> = bild.with_untracked(|b| {
            b.as_ref()
                .map(|b| b.punkte.iter().map(|p| p.lage).collect())
                .unwrap_or_default()
        });
        let (mut y0, mut y1, mut z0, mut z1) = (-10.0_f64, 10.0_f64, -10.0_f64, 10.0_f64);
        if let Some(erste) = lagen.first() {
            (y0, y1, z0, z1) = (erste[0], erste[0], erste[1], erste[1]);
            for p in &lagen {
                y0 = y0.min(p[0]);
                y1 = y1.max(p[0]);
                z0 = z0.min(p[1]);
                z1 = z1.max(p[1]);
            }
        }
        let breite = (y1 - y0).max(1.0);
        let hoehe = (z1 - z0).max(1.0);
        let m = ((w - 120.0) / breite).min((h - 120.0) / hoehe).max(1e-3);
        sicht.set(Some(Sicht {
            ox: w / 2.0 - f64::midpoint(y0, y1) * m,
            oy: h / 2.0 + f64::midpoint(z0, z1) * m,
            m,
        }));
    };
    // Beim ersten Bild einpassen, und wenn andere Werte die Skizze neu bemaßen.
    let neu_einpassen = StoredValue::new(false);
    Effect::new(move |vorher: Option<protokoll::Wertquelle>| {
        let w = kontext.werte.get();
        if vorher.is_some_and(|v| v != w) {
            neu_einpassen.set_value(true);
        }
        w
    });
    Effect::new(move |_| {
        let da = bild.with(|b| b.as_ref().map(|b| b.punkte.len()));
        if da.is_some() && (sicht.with_untracked(Option::is_none) || neu_einpassen.get_value()) {
            neu_einpassen.set_value(false);
            request_animation_frame(einpassen);
        }
    });
    // Handlungen der Leiste.
    Effect::new(move |_| {
        let mut moeglich = vec!["einpassen"];
        if auswahl.with(|a| !a.is_empty()) {
            moeglich.extend([
                "entfernen",
                "konstruktion",
                "horizontal",
                "vertical",
                "parallel",
                "perpendicular",
                "tangent",
                "equal",
                "symmetric",
                "coincident",
                "on",
                "fix",
                "distance",
                "angle",
                "radius",
            ]);
        }
        kontext.moeglich.set(moeglich);
        let zeilen = bild.with(|b| {
            b.as_ref().map_or_else(Vec::new, |b| {
                auswahl.with(|a| a.iter().filter_map(|t| zeile_von(b, *t)).collect())
            })
        });
        kontext.gewaehlt.set(zeilen);
    });
    Effect::new(move |vorher: Option<Option<(&'static str, u32)>>| {
        let h = kontext.handlung.get();
        if vorher.is_some() && h != vorher.flatten() {
            match h.map(|(id, _)| id) {
                Some("einpassen") => einpassen(),
                Some("entfernen") => {
                    let zeilen = kontext.gewaehlt.get_untracked();
                    if !zeilen.is_empty() {
                        kontext.sende(
                            Werkzeugbefehl::Entfernen(zeilen),
                            t!(
                                "Entfernt (Strg+Z holt es zurück)",
                                "Deleted (Ctrl+Z brings it back)"
                            ),
                        );
                        auswahl.set(Vec::new());
                    }
                }
                Some("konstruktion") => {
                    let ersatz: Vec<(usize, String)> = bild.with_untracked(|b| {
                        b.as_ref().map_or_else(Vec::new, |b| {
                            auswahl.with_untracked(|a| {
                                a.iter()
                                    .filter_map(|t| match *t {
                                        Teil::Element(e) => Some((
                                            b.elemente.get(e)?.zeile,
                                            zeichnen::umgeschaltet(b, e)?,
                                        )),
                                        _ => None,
                                    })
                                    .collect()
                            })
                        })
                    });
                    if ersatz.is_empty() {
                        melde(
                            t!(
                                "Erst Linien, Bögen oder Kreise wählen.",
                                "Select lines, arcs or circles first."
                            )
                            .to_owned(),
                        );
                    } else {
                        kontext.sende(
                            Werkzeugbefehl::ZeilenErsetzen(ersatz),
                            t!("Hilfslinie umgeschaltet", "Construction toggled"),
                        );
                        auswahl.set(Vec::new());
                    }
                }
                Some(id) => {
                    if let Some(w) = Bedingungswahl::aus_knopf(id) {
                        let wahl = auswahl.with_untracked(|a| Wahl {
                            punkte: a
                                .iter()
                                .filter_map(|t| match *t {
                                    Teil::Punkt(p) => Some(p),
                                    _ => None,
                                })
                                .collect(),
                            elemente: a
                                .iter()
                                .filter_map(|t| match *t {
                                    Teil::Element(e) => Some(e),
                                    _ => None,
                                })
                                .collect(),
                        });
                        let einheit = kontext.einheit();
                        let ergebnis = bild.with_untracked(|b| {
                            b.as_ref().map(|b| {
                                let l = lagen(kontext, b);
                                zeichnen::bedingung(w, &wahl, b, &l, &einheit)
                            })
                        });
                        match ergebnis {
                            Some(Ok(zeilen)) => {
                                kontext.sende(
                                    Werkzeugbefehl::ZeilenEinfuegen(zeilen),
                                    t!(
                                        "Bedingung gesetzt (Strg+Z nimmt sie zurück)",
                                        "Constraint added (Ctrl+Z takes it back)"
                                    ),
                                );
                                auswahl.set(Vec::new());
                            }
                            Some(Err(text)) => melde(text),
                            None => {}
                        }
                    }
                }
                None => {}
            }
        }
        h
    });
    // Escape: Auswahl leeren (der Modus „wählen“ kommt vom Rahmen).
    Effect::new(move |_| {
        if kontext.modus.get() == "waehlen" {
            auswahl.set(Vec::new());
        }
    });
    // Eine Ablehnung nimmt die gezogene Lage zurück.
    if let Some(b) = use_context::<crate::zeichnen::Bearbeiten>() {
        Effect::new(move |vorher: Option<u64>| {
            let n = b.abgelehnt.get();
            if vorher.is_some() {
                kontext.live.set(None);
            }
            n
        });
    }

    let lage_von = move |cx: i32, cy: i32| -> Option<([f64; 2], (f64, f64))> {
        let (_, _, l, o) = feldmass()?;
        let s = sicht.get_untracked()?;
        let (x, y) = (f64::from(cx) - l, f64::from(cy) - o);
        Some((s.lage(x, y), (x, y)))
    };
    let teil_unter = |ev: &leptos::ev::PointerEvent| -> Option<Teil> {
        use web_sys::wasm_bindgen::JsCast as _;
        let mut el = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        while let Some(e) = el {
            if let Some(v) = e.get_attribute("data-teil") {
                let (art, nr) = v.split_once(':')?;
                let nr: usize = nr.parse().ok()?;
                return match art {
                    "p" => Some(Teil::Punkt(nr)),
                    "e" => Some(Teil::Element(nr)),
                    "b" => Some(Teil::Bedingung(nr)),
                    _ => None,
                };
            }
            el = e.parent_element();
        }
        None
    };
    let fassen = move |ev: leptos::ev::PointerEvent| {
        if ev.button() > 1 {
            return;
        }
        let Some(f) = feld.get_untracked() else {
            return;
        };
        let teil = teil_unter(&ev);
        if ev.button() == 0
            && let Some(art) = zeichenart.get_untracked()
        {
            let Some((lage, _)) = lage_von(ev.client_x(), ev.client_y()) else {
                return;
            };
            let Some(s) = sicht.get_untracked() else {
                return;
            };
            let raster = (!ev.alt_key()).then(|| zeichnen::rasterschritt(s.m));
            let a = bild.with_untracked(|b| {
                let l = b.as_ref().map(|b| lagen(kontext, b)).unwrap_or_default();
                zeichnen::fange(&l, lage, 8.0 / s.m, raster)
            });
            let jetzt = entwurf.get_untracked();
            // Bogen: der dritte Klick muss mit Anfang und Ende einen Bogen ergeben.
            if art == Zeichenart::Bogen && jetzt.len() == 2 {
                let l = bild
                    .with_untracked(|b| b.as_ref().map(|b| lagen(kontext, b)).unwrap_or_default());
                let lagen3 = (
                    jetzt.first().and_then(|x| x.lage(&l)),
                    jetzt.get(1).and_then(|x| x.lage(&l)),
                    a.lage(&l),
                );
                if let (Some(p), Some(q), Some(c)) = lagen3
                    && zeichnen::dreipunktbogen(p, q, c).is_none()
                {
                    melde(t!(
                        "Der dritte Punkt liegt auf der Geraden durch Anfang und Ende: Maus zur Seite bewegen, um den Bogen zu wölben.",
                        "The third point lies on the line through start and end: move the mouse sideways to bend the arc."
                    )
                    .to_owned());
                    return;
                }
            }
            if jetzt.last() == Some(&a) {
                return;
            }
            if art == Zeichenart::Linie && jetzt.len() >= 3 && jetzt.first() == Some(&a) {
                fertig(true);
                return;
            }
            entwurf.update(|e| e.push(a));
            if art.anker() == Some(entwurf.with_untracked(Vec::len)) {
                fertig(false);
            }
            return;
        }
        // Gefangen wird der Zeiger nur zum Ziehen (Punkt, Ausschnitt): Sonst landete der
        // Doppelklick auf einem Maß beim Feld statt beim Maß.
        if ev.button() == 1 || matches!(teil, None | Some(Teil::Punkt(_))) {
            let _ = f.set_pointer_capture(ev.pointer_id());
        }
        if ev.button() == 0
            && teil.is_none()
            && ev.shift_key()
            && let Some((_, p)) = lage_von(ev.client_x(), ev.client_y())
        {
            zug.set_value(Some(Zug::Rahmen { start: p, jetzt: p }));
            rahmen.set(Some((p, p)));
            return;
        }
        if ev.button() == 1 || teil.is_none() {
            if let Some(s) = sicht.get_untracked() {
                zug.set_value(Some(Zug::Schwenk {
                    x: f64::from(ev.client_x()),
                    y: f64::from(ev.client_y()),
                    sicht: s,
                    bewegt: false,
                }));
            }
            return;
        }
        let Some(teil) = teil else {
            return;
        };
        if ev.shift_key() || ev.ctrl_key() {
            auswahl.update(|a| {
                if let Some(i) = a.iter().position(|t| *t == teil) {
                    a.remove(i);
                } else {
                    a.push(teil);
                }
            });
        } else if !auswahl.with_untracked(|a| a.contains(&teil)) {
            auswahl.set(vec![teil]);
        }
        if let Teil::Punkt(nr) = teil
            && let Some(name) = bild.with_untracked(|b| {
                b.as_ref()
                    .and_then(|b| b.punkte.get(nr).map(|p| p.name.clone()))
            })
        {
            zug.set_value(Some(Zug::Punkt {
                nr,
                name,
                bewegt: false,
            }));
        }
    };
    let bewegen = move |ev: leptos::ev::PointerEvent| {
        let Some(z) = zug.get_value() else {
            ueber.set(teil_unter(&ev));
            if zeichenart.get_untracked().is_some()
                && let (Some((lage, _)), Some(s)) = (
                    lage_von(ev.client_x(), ev.client_y()),
                    sicht.get_untracked(),
                )
            {
                let raster = (!ev.alt_key()).then(|| zeichnen::rasterschritt(s.m));
                let a = bild.with_untracked(|b| {
                    let l = b.as_ref().map(|b| lagen(kontext, b)).unwrap_or_default();
                    zeichnen::fange(&l, lage, 8.0 / s.m, raster)
                });
                zeiger.set(Some(a));
            }
            return;
        };
        match z {
            Zug::Rahmen { start, .. } => {
                if let Some((_, p)) = lage_von(ev.client_x(), ev.client_y()) {
                    zug.set_value(Some(Zug::Rahmen { start, jetzt: p }));
                    rahmen.set(Some((start, p)));
                }
            }
            Zug::Schwenk { x, y, sicht: s, .. } => {
                let (dx, dy) = (f64::from(ev.client_x()) - x, f64::from(ev.client_y()) - y);
                if dx.abs() + dy.abs() > 2.0 {
                    zug.set_value(Some(Zug::Schwenk {
                        x,
                        y,
                        sicht: s,
                        bewegt: true,
                    }));
                    sicht.set(Some(Sicht {
                        ox: s.ox + dx,
                        oy: s.oy + dy,
                        m: s.m,
                    }));
                }
            }
            Zug::Punkt { nr, name, .. } => {
                if let Some((ziel, _)) = lage_von(ev.client_x(), ev.client_y()) {
                    zug.set_value(Some(Zug::Punkt {
                        nr,
                        name: name.clone(),
                        bewegt: true,
                    }));
                    kontext.ziehe(Werkzeuggriff::Skizzenpunkt(name), ziel);
                }
            }
        }
    };
    let loslassen = move |_ev: leptos::ev::PointerEvent| {
        let Some(z) = zug.try_update_value(Option::take).flatten() else {
            return;
        };
        match z {
            Zug::Rahmen { start, jetzt } => {
                rahmen.set(None);
                let neu = sicht.get_untracked().map_or_else(Vec::new, |s| {
                    bild.with_untracked(|b| {
                        b.as_ref().map_or_else(Vec::new, |b| {
                            im_rahmen(b, &lagen(kontext, b), s, start, jetzt)
                        })
                    })
                });
                auswahl.update(|a| {
                    for t in neu {
                        if !a.contains(&t) {
                            a.push(t);
                        }
                    }
                });
            }
            Zug::Schwenk { bewegt: false, .. } => auswahl.set(Vec::new()),
            Zug::Schwenk { .. } | Zug::Punkt { bewegt: false, .. } => {}
            Zug::Punkt { .. } => {
                kontext.ziehen_vorbei();
                let geaendert: Vec<(String, f64, f64)> = bild.with_untracked(|b| {
                    let Some(b) = b.as_ref() else {
                        return Vec::new();
                    };
                    let neu = lagen(kontext, b);
                    b.punkte
                        .iter()
                        .zip(neu)
                        .filter(|(p, n)| laenge(sub(p.lage, *n)) > 1e-7)
                        .map(|(p, n)| (p.name.clone(), runde(n[0]), runde(n[1])))
                        .collect()
                });
                if geaendert.is_empty() {
                    kontext.live.set(None);
                } else {
                    kontext.sende(
                        Werkzeugbefehl::Eigen(Werkzeugeigen::Skizze(Skizzenbefehl::Lagen(
                            geaendert,
                        ))),
                        t!(
                            "Gezogen (Strg+Z holt die Lage zurück)",
                            "Dragged (Ctrl+Z restores the position)"
                        ),
                    );
                }
            }
        }
    };
    let rad = move |ev: leptos::ev::WheelEvent| {
        ev.prevent_default();
        let (Some((_, _, l, o)), Some(s)) = (feldmass(), sicht.get_untracked()) else {
            return;
        };
        let (px, py) = (f64::from(ev.client_x()) - l, f64::from(ev.client_y()) - o);
        let faktor = (-ev.delta_y() * 0.0015).exp();
        let m = (s.m * faktor).clamp(1e-4, 1e5);
        let k = m / s.m;
        sicht.set(Some(Sicht {
            ox: px - (px - s.ox) * k,
            oy: py - (py - s.oy) * k,
            m,
        }));
    };
    let doppelklick = move |ev: leptos::ev::MouseEvent| {
        use web_sys::wasm_bindgen::JsCast as _;
        if zeichenart.get_untracked() == Some(Zeichenart::Linie) {
            if entwurf.with_untracked(|e| e.len() >= 2) {
                fertig(false);
            }
            return;
        }
        let mut el = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        while let Some(e) = el {
            if let Some(v) = e.get_attribute("data-mass") {
                if let Ok(nr) = v.parse::<usize>()
                    && let Some((zeile, text)) = bild.with_untracked(|b| {
                        b.as_ref().and_then(|b| {
                            b.bedingungen.get(nr).map(|c| {
                                (
                                    c.zeile,
                                    c.werte.first().map(|w| w.text.clone()).unwrap_or_default(),
                                )
                            })
                        })
                    })
                {
                    kontext.binden.set(Some((zeile, text)));
                }
                return;
            }
            el = e.parent_element();
        }
    };
    // Größe des Felds verfolgen.
    Effect::new(move |_| {
        if let Some((w, h, _, _)) = feld.get().and_then(|_| feldmass()) {
            masz.set((w, h));
        }
    });

    view! {
        <div class="skizze-feld" class:zeichnen=move || zeichenart.get().is_some() node_ref=feld on:pointerdown=fassen on:pointermove=bewegen on:pointerup=loslassen on:pointercancel=loslassen on:wheel=rad on:dblclick=doppelklick>
            {move || {
                let b = bild.get()?;
                let s = sicht.get()?;
                let (w, h) = masz.get();
                let l = lagen(kontext, &b);
                let gewaehlt = auswahl.get();
                let hover = ueber.get();
                Some(view! {
                    <svg class="skizze-bild" width=w height=h>
                        <defs>
                            <marker id="skizze-pfeil" viewBox="0 0 10 10" refX="10" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse">
                                <path d="M0,1 L10,5 L0,9 z" fill="#5f6368"/>
                            </marker>
                        </defs>
                        {raster(s, w, h)}
                        <path class="skizze-flaeche" d=flaechenpfad(&b, &l, s) fill-rule="evenodd"/>
                        {elemente(&b, &l, s, &gewaehlt, hover)}
                        {kontext.an("ergebnisse").then(|| schwerpunkt(&b, &l, s))}
                        {bedingungen(&b, &l, s, &gewaehlt, hover)}
                        {punkte(&b, &l, s, &gewaehlt, hover)}
                        {entwurfsbild(&entwurf.get(), zeiger.get(), zeichenart.get(), &l, s)}
                        {rahmen.get().map(|(a, b)| view! {
                            <rect class="skizze-rahmen" x=a.0.min(b.0) y=a.1.min(b.1) width=(a.0 - b.0).abs() height=(a.1 - b.1).abs()/>
                        })}
                    </svg>
                })
            }}
            {move || bild.with(|b| b.as_ref().and_then(|b| b.umgeklappt.clone())).map(|u| view! {
                <p class="skizze-umgeklappt meldung fehler">{u}</p>
            })}
            {move || bild.with(|b| b.as_ref().is_some_and(|b| b.punkte.is_empty())).then(|| view! {
                <p class="skizze-leer rest">{t!("Die Skizze ist leer.", "The sketch is empty.")}</p>
            })}
        </div>
    }
}

/// Was ganz im Rahmen (Bildpunkte `a`, `b`) liegt: Punkte und Elemente, deren Punkte alle
/// darin liegen.
fn im_rahmen(
    bild: &Skizzenbild,
    l: &[[f64; 2]],
    s: Sicht,
    a: (f64, f64),
    b: (f64, f64),
) -> Vec<Teil> {
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    let drin = |i: usize| {
        l.get(i).is_some_and(|p| {
            let (x, y) = s.bild(*p);
            (x0..=x1).contains(&x) && (y0..=y1).contains(&y)
        })
    };
    let punkte = (0..bild.punkte.len()).filter(|&i| drin(i)).map(Teil::Punkt);
    let elemente = bild
        .elemente
        .iter()
        .enumerate()
        .filter(|(_, e)| e.form.punkte().iter().all(|&i| drin(i)))
        .map(|(i, _)| Teil::Element(i));
    punkte.chain(elemente).collect()
}

/// Der Entwurf in Arbeit: gestrichelte Vorschau bis zum Zeiger, gefangene Punkte als Ring.
fn entwurfsbild(
    entwurf: &[Anker],
    zeiger: Option<Anker>,
    art: Option<Zeichenart>,
    l: &[[f64; 2]],
    s: Sicht,
) -> Option<impl IntoView + use<>> {
    let art = art?;
    let mut anker: Vec<[f64; 2]> = entwurf.iter().filter_map(|a| a.lage(l)).collect();
    if let Some(z) = zeiger.and_then(|z| z.lage(l)) {
        anker.push(z);
    }
    let bilder: Vec<(f64, f64)> = anker.iter().map(|p| s.bild(*p)).collect();
    let mut d = String::new();
    match art {
        Zeichenart::Punkt => {}
        Zeichenart::Linie => {
            for (i, (x, y)) in bilder.iter().enumerate() {
                let _ = write!(d, "{}{x:.1},{y:.1} ", if i == 0 { "M" } else { "L" });
            }
        }
        Zeichenart::Bogen => {
            // Anfang und Ende als Strecke, mit dem dritten Punkt der Bogen durch ihn.
            let weg = match anker.as_slice() {
                [a, b] => vec![*a, *b],
                [a, b, c, ..] => zeichnen::bogenpunkte(*a, *b, *c),
                _ => Vec::new(),
            };
            for (i, p) in weg.iter().enumerate() {
                let (x, y) = s.bild(*p);
                let _ = write!(d, "{}{x:.1},{y:.1} ", if i == 0 { "M" } else { "L" });
            }
        }
        Zeichenart::Kreis => {
            if let (Some(m), Some(r)) = (anker.first(), anker.get(1)) {
                let (mx, my) = s.bild(*m);
                let rad = (r[0] - m[0]).hypot(r[1] - m[1]) * s.m;
                let _ = write!(
                    d,
                    "M{:.1},{my:.1} a{rad:.1},{rad:.1} 0 1,0 {:.1},0 a{rad:.1},{rad:.1} 0 1,0 {:.1},0 ",
                    mx - rad,
                    2.0 * rad,
                    -2.0 * rad
                );
            }
        }
    }
    let gefangen = zeiger.map(|z| (matches!(z, Anker::Alt(_) | Anker::Ursprung), z.lage(l)));
    Some(view! {
        <g class="skizze-entwurf">
            <path d=d/>
            {bilder.iter().take(entwurf.len()).map(|(x, y)| view! { <circle cx=*x cy=*y r="3"/> }).collect_view()}
            {gefangen.and_then(|(alt, p)| p.map(|p| {
                let (x, y) = s.bild(p);
                view! { <circle class="skizze-fang" class:auf-punkt=alt cx=x cy=y r=if alt { "7" } else { "4" }/> }
            }))}
        </g>
    })
}

/// Eine Anzahl als Zahl (Anzahlen hier sind klein).
fn zahl(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

/// Rundet eine Lage für den Text (der Kern rundet auf 1e-6).
fn runde(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

/// Die Zeile des Abschnitts zu einem gewählten Teil.
fn zeile_von(b: &Skizzenbild, t: Teil) -> Option<usize> {
    match t {
        Teil::Punkt(i) => b.punkte.get(i).map(|p| p.zeile),
        Teil::Element(i) => b.elemente.get(i).map(|e| e.zeile),
        Teil::Bedingung(i) => b.bedingungen.get(i).map(|c| c.zeile),
    }
}

/// Raster und Achsen.
fn raster(s: Sicht, w: f64, h: f64) -> impl IntoView {
    // Abstand 1, 2 oder 5 mal einer Zehnerpotenz, mindestens 24 Bildpunkte.
    let roh = 24.0 / s.m;
    let p = 10f64.powf(roh.log10().floor());
    let schritt = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|f| f * p)
        .find(|x| *x >= roh)
        .unwrap_or(10.0 * p);
    let [y0, z1] = s.lage(0.0, 0.0);
    let [y1, z0] = s.lage(w, h);
    let mut d = String::new();
    let mut y = (y0 / schritt).floor() * schritt;
    let mut n = 0;
    while y <= y1 && n < 400 {
        let (x, _) = s.bild([y, 0.0]);
        let _ = write!(d, "M{x:.1},0 V{h:.1} ");
        y += schritt;
        n += 1;
    }
    let mut z = (z0 / schritt).floor() * schritt;
    while z <= z1 && n < 800 {
        let (_, yy) = s.bild([0.0, z]);
        let _ = write!(d, "M0,{yy:.1} H{w:.1} ");
        z += schritt;
        n += 1;
    }
    let (ax, ay) = s.bild([0.0, 0.0]);
    view! {
        <path class="skizze-raster" d=d/>
        <line class="skizze-achse" x1="0" x2=w y1=ay y2=ay/>
        <line class="skizze-achse" x1=ax x2=ax y1="0" y2=h/>
        <text class="skizze-achsname" x=w - 14.0 y=ay - 4.0>"y"</text>
        <text class="skizze-achsname" x=ax + 4.0 y="12">"z"</text>
        <g class="skizze-ursprung" data-ursprung="">
            <title>{t!(
                "Ursprung (0, 0): Zeichenwerkzeuge fangen hier und legen einen festen Punkt an, gegen den man bemaßen kann",
                "Origin (0, 0): drawing tools snap here and add a fixed point to dimension against"
            )}</title>
            <circle cx=ax cy=ay r="3.5"/>
        </g>
    }
}

/// Farbe eines Elements oder Punkts.
fn farbe(gewaehlt: bool, ueber: bool, frei: bool) -> &'static str {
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

/// Punkte, die eine überbestimmte Bedingung nennt.
fn ueberbestimmte_punkte(b: &Skizzenbild) -> Vec<usize> {
    b.bedingungen
        .iter()
        .filter(|c| c.ueberbestimmt)
        .flat_map(bezugspunkte)
        .collect()
}

fn elemente(
    b: &Skizzenbild,
    l: &[[f64; 2]],
    s: Sicht,
    gewaehlt: &[Teil],
    hover: Option<Teil>,
) -> impl IntoView + use<> {
    let ueber = ueberbestimmte_punkte(b);
    b.elemente
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let d = pfadstueck(e.form, l, s, false, true).unwrap_or_default();
            let rot = e.form.punkte().iter().all(|p| ueber.contains(p));
            let f = farbe(
                gewaehlt.contains(&Teil::Element(i)),
                rot,
                e.bestimmt == Bestimmtheit::Frei,
            );
            let dick = if hover == Some(Teil::Element(i)) { 3.2 } else { 2.0 };
            let strich = if e.konstruktion { "6 4" } else { "none" };
            view! {
                <g class="skizze-element" data-teil=format!("e:{i}") data-zeile=e.zeile>
                    <path d=d.clone() fill="none" stroke="transparent" stroke-width="12"/>
                    <path d=d fill="none" stroke=f stroke-width=dick stroke-dasharray=strich stroke-linecap="round"/>
                </g>
            }
        })
        .collect_view()
}

fn punkte(
    b: &Skizzenbild,
    l: &[[f64; 2]],
    s: Sicht,
    gewaehlt: &[Teil],
    hover: Option<Teil>,
) -> impl IntoView + use<> {
    let ueber = ueberbestimmte_punkte(b);
    b.punkte
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let (x, y) = s.bild(*l.get(i)?);
            let f = farbe(
                gewaehlt.contains(&Teil::Punkt(i)),
                ueber.contains(&i),
                p.frei,
            );
            let r = if hover == Some(Teil::Punkt(i)) {
                5.5
            } else {
                3.8
            };
            Some(view! {
                <g class="skizze-punkt" data-teil=format!("p:{i}") data-punkt=p.name.clone()>
                    <circle cx=x cy=y r="10" fill="transparent"/>
                    <circle cx=x cy=y r=r fill=f stroke="#fff" stroke-width="1.2"/>
                    <text class="skizze-punktname" x=x + 6.0 y=y - 6.0>{p.name.clone()}</text>
                </g>
            })
        })
        .collect_view()
}

/// Schwerpunkt als Kreuz, Hauptachsen als Linien.
fn schwerpunkt(b: &Skizzenbild, l: &[[f64; 2]], s: Sicht) -> Option<impl IntoView + use<>> {
    let c = b.schwerpunkt?;
    let (x, y) = s.bild(c);
    let ausdehnung = l.iter().map(|p| laenge(sub(*p, c))).fold(0.0_f64, f64::max) * s.m * 1.15;
    let achsen = b.hauptachse.map(|w| {
        [(w, "1"), (w + PI / 2.0, "2")]
            .into_iter()
            .map(|(w, n)| {
                // z nach oben: im Bild geht die Richtung (cos, −sin).
                let (dx, dy) = (w.cos() * ausdehnung, -w.sin() * ausdehnung);
                view! {
                    <line class="skizze-hauptachse" x1=x - dx y1=y - dy x2=x + dx y2=y + dy/>
                    <text class="skizze-achsname haupt" x=x + dx + 3.0 y=y + dy>{n}</text>
                }
            })
            .collect_view()
    });
    Some(view! {
        <g class="skizze-schwerpunkt" data-schwerpunkt="">
            {achsen}
            <circle cx=x cy=y r="5" fill="none" stroke="#2e7d32" stroke-width="1.5"/>
            <line x1=x - 9.0 x2=x + 9.0 y1=y y2=y stroke="#2e7d32" stroke-width="1.5"/>
            <line x1=x x2=x y1=y - 9.0 y2=y + 9.0 stroke="#2e7d32" stroke-width="1.5"/>
        </g>
    })
}

/// Maßlinie mit Pfeilen von `a` nach `e` (Bildpunkte) und Aufschrift.
#[expect(
    clippy::too_many_arguments,
    reason = "eine Maßlinie hat so viele Angaben"
)]
fn masslinie(
    nr: usize,
    zeile: usize,
    a: (f64, f64),
    e: (f64, f64),
    hilfen: Vec<((f64, f64), (f64, f64))>,
    text: String,
    farbe: &'static str,
    titel: String,
) -> AnyView {
    let (mx, my) = (f64::midpoint(a.0, e.0), f64::midpoint(a.1, e.1));
    let breite = 7.0 * zahl(text.chars().count()) + 8.0;
    view! {
        <g class="skizze-mass" data-teil=format!("b:{nr}") data-mass=nr data-zeile=zeile>
            <title>{titel}</title>
            {hilfen.into_iter().map(|(p, q)| view! { <line class="skizze-masshilfe" x1=p.0 y1=p.1 x2=q.0 y2=q.1/> }).collect_view()}
            <line class="skizze-masslinie" x1=a.0 y1=a.1 x2=e.0 y2=e.1 marker-start="url(#skizze-pfeil)" marker-end="url(#skizze-pfeil)"/>
            <rect class="skizze-massfeld" x=mx - breite / 2.0 y=my - 9.0 width=breite height="16" rx="3" stroke=farbe/>
            <text class="skizze-masstext" x=mx y=my + 3.5 fill=farbe>{text}</text>
        </g>
    }
    .into_any()
}

/// Maße und Zeichen der Bedingungen.
#[expect(clippy::too_many_lines, reason = "ein Zweig je Maßform")]
fn bedingungen(
    b: &Skizzenbild,
    l: &[[f64; 2]],
    s: Sicht,
    gewaehlt: &[Teil],
    hover: Option<Teil>,
) -> impl IntoView + use<> {
    let p = |i: usize| l.get(i).copied();
    // Mitte der Skizze: Maße liegen außen.
    let n = zahl(l.len().max(1));
    let schwer = [
        l.iter().map(|q| q[0]).sum::<f64>() / n,
        l.iter().map(|q| q[1]).sum::<f64>() / n,
    ];
    let mut zeichen_je_ort: std::collections::HashMap<(String, String), usize> =
        std::collections::HashMap::new();
    let mut ansichten = Vec::new();
    for (nr, c) in b.bedingungen.iter().enumerate() {
        let f = if gewaehlt.contains(&Teil::Bedingung(nr)) {
            GEWAEHLT
        } else if c.ueberbestimmt {
            UEBER
        } else if hover == Some(Teil::Bedingung(nr)) {
            FREI
        } else {
            "#3c4043"
        };
        let titel = format!(
            "{} {}",
            c.wort,
            t!(
                "(Doppelklick: an eine Größe binden)",
                "(double-click: bind to a quantity)"
            )
        );
        if ist_mass(c) {
            let text = masstext(c, l);
            let abstand = 22.0;
            let v = match (c.wort.as_str(), c.bezuege.as_slice()) {
                (
                    "distance" | "distance_x" | "distance_y",
                    [Skizzenbezug::Punkt(a), Skizzenbezug::Punkt(e)],
                ) => (|| {
                    let (pa, pe) = (p(*a)?, p(*e)?);
                    let (qa, qe) = match c.wort.as_str() {
                        "distance_x" => {
                            let z = if mitte(pa, pe)[1] < schwer[1] {
                                pa[1].min(pe[1])
                            } else {
                                pa[1].max(pe[1])
                            };
                            ([pa[0], z], [pe[0], z])
                        }
                        "distance_y" => {
                            let y = if mitte(pa, pe)[0] < schwer[0] {
                                pa[0].min(pe[0])
                            } else {
                                pa[0].max(pe[0])
                            };
                            ([y, pa[1]], [y, pe[1]])
                        }
                        _ => (pa, pe),
                    };
                    let (ba, be) = (s.bild(qa), s.bild(qe));
                    let d = (be.0 - ba.0, be.1 - ba.1);
                    let lg = d.0.hypot(d.1).max(1e-9);
                    let mut nrm = (-d.1 / lg, d.0 / lg);
                    let mb = s.bild(mitte(qa, qe));
                    let sb = s.bild(schwer);
                    if nrm.0 * (mb.0 - sb.0) + nrm.1 * (mb.1 - sb.1) < 0.0 {
                        nrm = (-nrm.0, -nrm.1);
                    }
                    let (oa, oe) = (
                        (ba.0 + nrm.0 * abstand, ba.1 + nrm.1 * abstand),
                        (be.0 + nrm.0 * abstand, be.1 + nrm.1 * abstand),
                    );
                    let ua = s.bild(pa);
                    let ue = s.bild(pe);
                    Some(masslinie(
                        nr,
                        c.zeile,
                        oa,
                        oe,
                        vec![(ua, oa), (ue, oe)],
                        text.clone(),
                        f,
                        titel.clone(),
                    ))
                })(),
                ("distance", [Skizzenbezug::Punkt(q), Skizzenbezug::Gerade(a, e)]) => (|| {
                    let q = p(*q)?;
                    let fp = fusspunkt(q, p(*a)?, p(*e)?);
                    Some(masslinie(
                        nr,
                        c.zeile,
                        s.bild(fp),
                        s.bild(q),
                        Vec::new(),
                        text.clone(),
                        f,
                        titel.clone(),
                    ))
                })(
                ),
                ("distance", [Skizzenbezug::Gerade(a, e), Skizzenbezug::Gerade(g, h)]) => (|| {
                    let m2 = mitte(p(*g)?, p(*h)?);
                    let fp = fusspunkt(m2, p(*a)?, p(*e)?);
                    Some(masslinie(
                        nr,
                        c.zeile,
                        s.bild(fp),
                        s.bild(m2),
                        Vec::new(),
                        text.clone(),
                        f,
                        titel.clone(),
                    ))
                })(
                ),
                ("radius" | "diameter", [Skizzenbezug::Rund { mitte: m, rand }]) => (|| {
                    let (pm, pr) = (p(*m)?, p(*rand)?);
                    let r = laenge(sub(pr, pm));
                    // Schräg nach rechts oben, damit es nicht auf einer Kante liegt.
                    let w = PI / 4.0;
                    let rand = [pm[0] + r * w.cos(), pm[1] + r * w.sin()];
                    let von = if c.wort == "diameter" {
                        [pm[0] - r * w.cos(), pm[1] - r * w.sin()]
                    } else {
                        pm
                    };
                    Some(masslinie(
                        nr,
                        c.zeile,
                        s.bild(von),
                        s.bild(rand),
                        Vec::new(),
                        text.clone(),
                        f,
                        titel.clone(),
                    ))
                })(
                ),
                ("angle", [Skizzenbezug::Gerade(a, e), Skizzenbezug::Gerade(g, h)]) => (|| {
                    let m1 = mitte(p(*a)?, p(*e)?);
                    let m2 = mitte(p(*g)?, p(*h)?);
                    Some(masslinie(
                        nr,
                        c.zeile,
                        s.bild(m1),
                        s.bild(m2),
                        Vec::new(),
                        text.clone(),
                        f,
                        titel.clone(),
                    ))
                })(
                ),
                _ => None,
            };
            if let Some(v) = v {
                ansichten.push(v);
            }
            continue;
        }
        // Zeichen ohne Maß: zwei Punkte (horizontal A B) in ihrer Mitte, an jeder Geraden
        // ihre Mitte, sonst am Punkt oder an der Mitte des Kreises.
        let orte: Vec<[f64; 2]> = match c.bezuege.as_slice() {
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
                .take(if c.wort == "symmetric" { 1 } else { 2 })
                .collect(),
        };
        for o in orte {
            let (x, y) = s.bild(o);
            let schluessel = (format!("{:.0}", x / 4.0), format!("{:.0}", y / 4.0));
            let schon = zeichen_je_ort.entry(schluessel).or_insert(0);
            let versatz = 16.0 * zahl(*schon);
            *schon += 1;
            let (gx, gy) = (x + 8.0 + versatz, y - 16.0);
            ansichten.push(
                view! {
                    <g class="skizze-zeichen" data-teil=format!("b:{nr}") data-zeile=c.zeile data-bedingung=c.wort.clone()>
                        <title>{c.wort.clone()}</title>
                        <rect x=gx y=gy width="14" height="14" rx="3" stroke=f/>
                        <text x=gx + 7.0 y=gy + 11.0 fill=f>{zeichen(&c.wort)}</text>
                    </g>
                }
                .into_any(),
            );
        }
    }
    ansichten.collect_view()
}
