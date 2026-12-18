//! Die Skizze `sketch`: ebene Geometrie mit Bedingungen und Maßen, für beliebige
//! geometrische Zusammenhänge des Modells (Achsen `x` nach rechts, `y` nach oben).
//!
//! Gezeichnet wird als SVG aus Rust in Schirmkoordinaten ([`bild`]); die Rechnung zwischen
//! Skizze und Schirm, Maße, Pfade und Raster ([`geometrie`]), Treffer ([`treffer`]) und
//! die Zeilen, die eine Geste ergibt ([`zeichnen`]), sind reine Funktionen. Jede Geste wird
//! ein [`protokoll::Werkzeugbefehl`] über `aendern::fuehre` (rückgängig mit Strg+Z);
//! Ziehen löst live über `ZiehAnfrage`, beim Loslassen gehen nur geänderte Punkte in den
//! Text. Was die Skizze im Fenster behält, steht in [`Skizzensicht`].

#![expect(
    clippy::many_single_char_names,
    reason = "Bild, Lagen, Sicht heißen kurz wie in den reinen Modulen"
)]

pub mod bild;
pub mod geometrie;
pub mod treffer;
pub mod weg;
pub mod zeichnen;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use protokoll::{
    Skizzenbefehl, Skizzenbild, Werkzeugart, Werkzeugbefehl, Werkzeugeigen, Werkzeugergebnis,
    Werkzeuggriff, Werkzeuginhalt, Werkzeuglage, ZiehAnfrage,
};

use super::{Eintrag, Sicht, Werkzeugzustand, melde, sende};
use crate::fenster::Fensterzustand;
use crate::zeiger::{Kamera, Schirmpunkt, Ziehen, radfaktor, radschritte, schirmpunkt};
use bild::Teil;
use geometrie::Skizzenlage;
use zeichnen::{Anker, Bedingungswahl, Wahl, Zeichenart};

/// Die Anmeldung der Skizze.
pub const EINTRAG: Eintrag = Eintrag {
    art: Werkzeugart::Skizze,
    name: || t!("Skizze", "Sketch"),
    symbol: "⬠",
    flaeche: || rsx! { Skizzenflaeche {} },
    leiste: || rsx! { Leiste {} },
    taste: |taste, umschalt| taste_fuer(taste, umschalt).map(super::Taste::Skizze),
};

/// Was die Maus gerade tut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Modus {
    /// Wählen, Punkte ziehen, schwenken.
    #[default]
    Waehlen,
    /// Zeichnen.
    Zeichnen(Zeichenart),
}

/// Eine Handlung an der Auswahl (oder an der ganzen Skizze).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handlung {
    /// Gewählte Elemente zu Hilfslinien machen und zurück.
    Konstruktion,
    /// Eine Bedingung über die Auswahl setzen.
    Bedingung(Bedingungswahl),
    /// Gewähltes entfernen, mit allem, was daran hängt.
    Entfernen,
    /// Die ganze Skizze zeigen.
    Einpassen,
    /// Das gewählte Maß setzen oder an eine Größe binden (Eingabe, Doppelklick).
    Binden,
    /// Aus der Skizze einen Verlauf über einer Laufgröße machen (Formular).
    Abgreifen,
}

impl Handlung {
    /// Ob sie eine Auswahl braucht.
    const fn braucht_auswahl(self) -> bool {
        !matches!(self, Self::Einpassen | Self::Abgreifen)
    }
}

/// Was ein Knopf oder eine Taste auslöst.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taste {
    /// Einen Modus wählen.
    Modus(Modus),
    /// Eine Handlung.
    Handlung(Handlung),
    /// Schwerpunkt und Hauptachsen ein- oder ausblenden.
    Ergebnisse,
    /// Entwurf abbrechen, Auswahl leeren, zurück zu Wählen (Esc).
    Abbrechen,
}

/// Ein Knopf der Leiste: was er tut, Aufschrift, Erklärung, Taste.
struct Knopf {
    wirkung: Taste,
    zeichen: &'static str,
    name: fn() -> &'static str,
    taste: Option<char>,
    gruppe: bool,
}

/// Die Leiste der Skizze; zugleich die Tabelle ihrer Tasten.
const KNOEPFE: &[Knopf] = &[
    Knopf {
        wirkung: Taste::Modus(Modus::Waehlen),
        zeichen: "↖",
        name: || {
            t!(
                "Wählen und ziehen: Punkte ziehen löst live, Ziehen auf freier Fläche wählt im Rahmen, mittlere oder rechte Taste schwenkt (Esc)",
                "Select and drag: dragging points solves live, dragging on empty space selects in a box, middle or right button pans (Esc)"
            )
        },
        taste: None,
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Modus(Modus::Zeichnen(Zeichenart::Punkt)),
        zeichen: "•",
        name: || t!("Punkt setzen (P)", "Place a point (P)"),
        taste: Some('p'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Modus(Modus::Zeichnen(Zeichenart::Linie)),
        zeichen: "╱",
        name: || {
            t!(
                "Linienzug: Punkt für Punkt klicken, auf den ersten Punkt schließt, Doppelklick oder Esc beendet (L)",
                "Polyline: click point by point, clicking the first point closes, double-click or Esc finishes (L)"
            )
        },
        taste: Some('l'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Modus(Modus::Zeichnen(Zeichenart::Bogen)),
        zeichen: "◠",
        name: || {
            t!(
                "Bogen durch drei Punkte: Anfang klicken, Ende klicken, dann mit der Maus die Wölbung legen und klicken (A)",
                "Three-point arc: click the start, click the end, then move the mouse to shape the arc and click (A)"
            )
        },
        taste: Some('a'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Modus(Modus::Zeichnen(Zeichenart::Kreis)),
        zeichen: "○",
        name: || {
            t!(
                "Kreis: Mitte, dann Randpunkt (C)",
                "Circle: centre, then rim point (C)"
            )
        },
        taste: Some('c'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Modus(Modus::Zeichnen(Zeichenart::Weg)),
        zeichen: "↝",
        name: || {
            t!(
                "Weg: vorhandene Punkte der Reihe nach anklicken (durch Linien und Bögen verbunden), Doppelklick oder Esc beendet; über seine Bogenlänge lassen sich Lage, Richtung und Krümmung abgreifen (G)",
                "Path: click existing points one after another (joined by lines and arcs), double-click or Esc finishes; position, direction and curvature can be sampled along its arc length (G)"
            )
        },
        taste: Some('g'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Konstruktion),
        zeichen: "┄",
        name: || {
            t!(
                "Gewählte Elemente zu Hilfslinien machen und zurück (K)",
                "Toggle construction geometry for the selected elements (K)"
            )
        },
        taste: Some('k'),
        gruppe: true,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Horizontal)),
        zeichen: "━",
        name: || {
            t!(
                "Waagrecht: Linien oder zwei Punkte (H)",
                "Horizontal: lines or two points (H)"
            )
        },
        taste: Some('h'),
        gruppe: true,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Vertikal)),
        zeichen: "┃",
        name: || {
            t!(
                "Senkrecht: Linien oder zwei Punkte (V)",
                "Vertical: lines or two points (V)"
            )
        },
        taste: Some('v'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Parallel)),
        zeichen: "∥",
        name: || t!("Parallel: zwei Linien (U)", "Parallel: two lines (U)"),
        taste: Some('u'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Senkrecht)),
        zeichen: "⊥",
        name: || {
            t!(
                "Rechtwinklig: zwei Linien (N)",
                "Perpendicular: two lines (N)"
            )
        },
        taste: Some('n'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Tangential)),
        zeichen: "⌒",
        name: || {
            t!(
                "Tangential: Linie und Kreis oder zwei Kreise (T)",
                "Tangent: line and circle or two circles (T)"
            )
        },
        taste: Some('t'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Gleich)),
        zeichen: "=",
        name: || {
            t!(
                "Gleich lang oder gleicher Radius (E)",
                "Equal length or equal radius (E)"
            )
        },
        taste: Some('e'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Symmetrisch)),
        zeichen: "⇹",
        name: || {
            t!(
                "Symmetrisch: zwei Punkte und die Spiegellinie (S)",
                "Symmetric: two points and the mirror line (S)"
            )
        },
        taste: Some('s'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Mitte)),
        zeichen: "⊹",
        name: || {
            t!(
                "Mittelpunkt: Punkt und Linie (M)",
                "Midpoint: a point and a line (M)"
            )
        },
        taste: Some('m'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Deckend)),
        zeichen: "◉",
        name: || {
            t!(
                "Deckungsgleich: zwei Punkte (O)",
                "Coincident: two points (O)"
            )
        },
        taste: Some('o'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Auf)),
        zeichen: "⊙",
        name: || {
            t!(
                "Punkt auf Linie oder Kreis (I)",
                "Point on line or circle (I)"
            )
        },
        taste: Some('i'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Fest)),
        zeichen: "⚓",
        name: || {
            t!(
                "Punkt an seiner Lage festhalten (X)",
                "Fix a point at its position (X)"
            )
        },
        taste: Some('x'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Abstand)),
        zeichen: "↔",
        name: || {
            t!(
                "Abstand bemaßen, mit dem gemessenen Wert (D)",
                "Dimension a distance with the measured value (D)"
            )
        },
        taste: Some('d'),
        gruppe: true,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::AbstandX)),
        zeichen: "⇔",
        name: || {
            t!(
                "Abstand in x bemaßen: zwei Punkte oder eine Linie (B)",
                "Dimension the distance in x: two points or a line (B)"
            )
        },
        taste: Some('b'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::AbstandY)),
        zeichen: "⇕",
        name: || {
            t!(
                "Abstand in y bemaßen: zwei Punkte oder eine Linie (Y)",
                "Dimension the distance in y: two points or a line (Y)"
            )
        },
        taste: Some('y'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Winkel)),
        zeichen: "∠",
        name: || {
            t!(
                "Winkel zwischen zwei Linien bemaßen (W)",
                "Dimension the angle between two lines (W)"
            )
        },
        taste: Some('w'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Radius)),
        zeichen: "R",
        name: || {
            t!(
                "Radius eines Kreises oder Bogens bemaßen (R)",
                "Dimension the radius of a circle or arc (R)"
            )
        },
        taste: Some('r'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Binden),
        zeichen: "≔",
        name: || {
            t!(
                "Gewähltes Maß setzen oder an eine Größe binden (Eingabe oder Doppelklick aufs Maß)",
                "Set the selected dimension or bind it to a quantity (Enter or double-click the dimension)"
            )
        },
        taste: None,
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Entfernen),
        zeichen: "🗑",
        name: || {
            t!(
                "Gewähltes entfernen, mit allem, was daran hängt (Entf)",
                "Delete the selection with everything attached to it (Del)"
            )
        },
        taste: None,
        gruppe: true,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Einpassen),
        zeichen: "⤢",
        name: || t!("Ganze Skizze zeigen (F)", "Fit the whole sketch (F)"),
        taste: Some('f'),
        gruppe: false,
    },
    Knopf {
        wirkung: Taste::Handlung(Handlung::Abgreifen),
        zeichen: "∿",
        name: || {
            t!(
                "Verlauf abgreifen: Kante, Schnittlänge oder Drehkörper-Größe der Skizze als Größe über einer Laufgröße anlegen",
                "Take a profile: create the edge, cut length or revolved property of the sketch as a quantity over a domain"
            )
        },
        taste: None,
        gruppe: true,
    },
    Knopf {
        wirkung: Taste::Ergebnisse,
        zeichen: "⊕",
        name: || {
            t!(
                "Schwerpunkt und Hauptachsen in der Skizze zeigen",
                "Show centroid and principal axes in the sketch"
            )
        },
        taste: None,
        gruppe: false,
    },
];

/// Warum ein Werkzeug in einer Skizze mit zwei Achseneinheiten nicht geht (`x` und `y` sind
/// dort verschiedene Größen); `None`: Es geht.
#[must_use]
pub fn nicht_bei_zwei_einheiten(wirkung: Taste) -> Option<&'static str> {
    let rund = || {
        t!(
            "Nicht bei zwei Einheiten: Bögen, Kreise und Radien setzen gleiche Längen in x und y voraus.",
            "Not with two units: arcs, circles and radii assume equal lengths in x and y."
        )
    };
    let gemischt = || {
        t!(
            "Nicht bei zwei Einheiten: x und y haben verschiedene Einheiten, Längen, Winkel und Rechtwinkligkeit mischen sie.",
            "Not with two units: x and y have different units, lengths, angles and right angles mix them."
        )
    };
    match wirkung {
        Taste::Modus(Modus::Zeichnen(Zeichenart::Bogen | Zeichenart::Kreis))
        | Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Radius)) => Some(rund()),
        Taste::Handlung(Handlung::Bedingung(
            Bedingungswahl::Senkrecht | Bedingungswahl::Tangential | Bedingungswahl::Winkel,
        )) => Some(gemischt()),
        Taste::Handlung(Handlung::Bedingung(Bedingungswahl::Abstand)) => Some(t!(
            "Nicht bei zwei Einheiten: der Abstand mischt x und y. Nimm den Abstand in x (B) oder in y (Y).",
            "Not with two units: the distance mixes x and y. Use the distance in x (B) or in y (Y)."
        )),
        Taste::Ergebnisse => Some(t!(
            "Nicht bei zwei Einheiten: Schwerpunkt und Hauptachsen mischen x und y.",
            "Not with two units: centroid and principal axes mix x and y."
        )),
        _ => None,
    }
}

/// Die Taste der Skizze zu einer Taste der Tastatur (ohne Strg).
#[must_use]
pub fn taste_fuer(taste: &Key, umschalt: bool) -> Option<Taste> {
    match taste {
        Key::Escape => Some(Taste::Abbrechen),
        Key::Enter => Some(Taste::Handlung(Handlung::Binden)),
        Key::Delete | Key::Backspace => Some(Taste::Handlung(Handlung::Entfernen)),
        Key::Character(c) if !umschalt => {
            let mut zeichen = c.chars();
            let (Some(z), None) = (zeichen.next(), zeichen.next()) else {
                return None;
            };
            let z = z.to_ascii_lowercase();
            KNOEPFE
                .iter()
                .find(|k| k.taste == Some(z))
                .map(|k| k.wirkung)
        }
        _ => None,
    }
}

/// Was die Skizze im Fenster behält (über den Wechsel der Sprache).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skizzensicht {
    /// Die Kamera; `None`: die ganze Skizze einpassen.
    pub kamera: Option<Kamera>,
    /// Schwerpunkt und Hauptachsen in der Skizze zeigen.
    pub ergebnisse_zeigen: bool,
    /// Gewählte Teile.
    pub gewaehlt: Vec<Teil>,
    /// Wählen oder Zeichnen.
    pub modus: Modus,
    /// Die Punkte des Entwurfs, der gerade gezeichnet wird.
    pub entwurf: Vec<Anker>,
}

/// Die Sicht der Skizze, falls die Skizze offen ist.
fn sicht(z: Werkzeugzustand) -> Option<Skizzensicht> {
    z.offen.read().as_ref().map(|o| match &o.sicht {
        Sicht::Skizze(s) => s.clone(),
    })
}

/// Die Sicht der Skizze, ohne die Ansicht daran zu binden.
fn sicht_jetzt(z: Werkzeugzustand) -> Option<Skizzensicht> {
    z.offen.peek().as_ref().map(|o| match &o.sicht {
        Sicht::Skizze(s) => s.clone(),
    })
}

/// Ändert die Sicht der Skizze.
fn sicht_aendern(z: Werkzeugzustand, f: impl FnOnce(&mut Skizzensicht)) {
    z.sicht_aendern(|s| match s {
        Sicht::Skizze(s) => f(s),
    });
}

/// Das geladene Bild der Skizze, die Lagen, die gerade gelten (beim Ziehen die live
/// gelösten), und die Einheit, ohne die Ansicht daran zu binden.
fn bild_jetzt(z: Werkzeugzustand) -> Option<(Skizzenbild, Vec<Skizzenlage>, String, String)> {
    let stand = z.stand.ergebnis.peek();
    let crate::arbeit::Abfrage::Da(Some(super::Ladung::Da(s))) = &*stand else {
        return None;
    };
    let Werkzeuginhalt::Skizze(b) = &s.inhalt;
    let einheit = s.kopf.einheit.clone().unwrap_or_default();
    let einheit_y = s.kopf.einheit_y.clone().unwrap_or_else(|| einheit.clone());
    let l = lagen(b, z.live.peek().as_ref());
    Some((b.clone(), l, einheit, einheit_y))
}

/// Die Lagen: die live gelösten, wenn sie zum Bild passen, sonst die des Bilds.
fn lagen(b: &Skizzenbild, live: Option<&protokoll::ZiehAntwort>) -> Vec<Skizzenlage> {
    match live.and_then(|l| l.lage.as_ref()) {
        Some(Werkzeuglage::Skizze(v)) if v.len() == b.punkte.len() => v.clone(),
        _ => b.punkte.iter().map(|p| p.lage).collect(),
    }
}

/// Ergebnisse an der Lage beim Ziehen (`None`: es wird nicht gezogen).
#[must_use]
pub fn live_ergebnisse(z: Werkzeugzustand) -> Option<Vec<Werkzeugergebnis>> {
    z.live
        .read()
        .as_ref()
        .filter(|l| l.lage.is_some())
        .map(|l| l.ergebnisse.clone())
}

/// Die Länge jedes Wegs der offenen Skizze (Name, Länge in der Einheit der Skizze), mit den
/// Lagen, die gerade gelten (beim Ziehen live).
#[must_use]
pub fn weglaengen(z: Werkzeugzustand) -> Vec<(String, f64)> {
    let Some(stand) = z.geladen() else {
        return Vec::new();
    };
    let Werkzeuginhalt::Skizze(b) = &stand.inhalt;
    let l = lagen(b, z.live.read().as_ref());
    b.wege
        .iter()
        .map(|w| (w.name.clone(), weg::gesamt(&weg::stuecke(b, &l, w))))
        .collect()
}

/// Der Name des gewählten Punkts, wenn genau ein Punkt gewählt ist (Bezugspunkt für
/// Trägheiten in Formeln: `inertia_x(Profil, A)`).
#[must_use]
pub fn gewaehlter_punkt(z: Werkzeugzustand) -> Option<String> {
    let (s, stand) = (sicht(z)?, z.geladen()?);
    let Werkzeuginhalt::Skizze(b) = &stand.inhalt;
    let mut punkte = s.gewaehlt.iter().filter_map(|t| match *t {
        Teil::Punkt(p) => b.punkte.get(p).map(|p| p.name.clone()),
        Teil::Element(_) | Teil::Bedingung(_) | Teil::Weg(_) => None,
    });
    match (punkte.next(), punkte.next()) {
        (Some(p), None) => Some(p),
        _ => None,
    }
}

/// Die Zeilen des Abschnitts, die gewählt sind (für die Meldungen).
#[must_use]
pub fn gewaehlte_zeilen(z: Werkzeugzustand) -> Vec<usize> {
    let (Some(s), Some(stand)) = (sicht(z), z.geladen()) else {
        return Vec::new();
    };
    let Werkzeuginhalt::Skizze(b) = &stand.inhalt;
    s.gewaehlt.iter().filter_map(|t| t.zeile(b)).collect()
}

/// Der Satz nach einer Zeichnung.
fn gezeichnet() -> &'static str {
    t!(
        "Gezeichnet (Strg+Z nimmt es zurück)",
        "Drawn (Ctrl+Z takes it back)"
    )
}

/// Schließt einen Entwurf ab: seine Zeilen gehen in den Text.
fn fertig(fenster: &Fensterzustand, art: Zeichenart, anker: &[Anker], geschlossen: bool) {
    let fenster = *fenster;
    let z = fenster.werkzeug;
    sicht_aendern(z, |s| s.entwurf.clear());
    let Some((b, l, einheit, einheit_y)) = bild_jetzt(z) else {
        return;
    };
    if art == Zeichenart::Weg {
        let punkte: Vec<usize> = anker
            .iter()
            .filter_map(|a| match a {
                Anker::Alt(i) => Some(*i),
                Anker::Neu(_) | Anker::Ursprung => None,
            })
            .collect();
        match weg::zeile(&b, &weg::neuer_name(&b, &[]), &punkte) {
            Ok(zeile) => sende(
                fenster,
                Werkzeugbefehl::ZeilenEinfuegen(vec![zeile]),
                t!(
                    "Weg angelegt (Strg+Z nimmt ihn zurück)",
                    "Path created (Ctrl+Z takes it back)"
                ),
            ),
            Err(text) => melde(fenster, text, true),
        }
        return;
    }
    let zeilen = zeichnen::zeilen_fuer(art, anker, geschlossen, &b, &l, &einheit, &einheit_y);
    if !zeilen.is_empty() {
        sende(
            fenster,
            Werkzeugbefehl::ZeilenEinfuegen(zeilen),
            gezeichnet(),
        );
    }
}

/// Wechselt den Modus: Ein Linienzug mit mindestens zwei Punkten wird abgeschlossen,
/// anderes Halbfertiges fällt weg.
fn setze_modus(fenster: &Fensterzustand, modus: Modus) {
    let fenster = *fenster;
    let z = fenster.werkzeug;
    let Some(s) = sicht_jetzt(z) else {
        return;
    };
    if let Modus::Zeichnen(art @ (Zeichenart::Linie | Zeichenart::Weg)) = s.modus
        && s.entwurf.len() >= 2
    {
        fertig(&fenster, art, &s.entwurf, false);
    }
    sicht_aendern(z, |s| {
        s.entwurf.clear();
        s.modus = modus;
    });
}

/// Die Auswahl nach Art.
fn wahl(gewaehlt: &[Teil]) -> Wahl {
    Wahl {
        punkte: gewaehlt
            .iter()
            .filter_map(|t| match *t {
                Teil::Punkt(p) => Some(p),
                Teil::Element(_) | Teil::Bedingung(_) | Teil::Weg(_) => None,
            })
            .collect(),
        elemente: gewaehlt
            .iter()
            .filter_map(|t| match *t {
                Teil::Element(e) => Some(e),
                Teil::Punkt(_) | Teil::Bedingung(_) | Teil::Weg(_) => None,
            })
            .collect(),
    }
}

/// Zeile und Text des Werts der Bedingung `nr`, wenn sie ein Maß ist.
fn mass_von(b: &Skizzenbild, nr: usize) -> Option<(usize, String)> {
    let c = b.bedingungen.get(nr)?;
    let w = c.werte.first()?;
    Some((c.zeile, w.text.clone()))
}

/// Führt eine Handlung aus.
fn handle(fenster: &Fensterzustand, h: Handlung) -> bool {
    let fenster = *fenster;
    let z = fenster.werkzeug;
    let Some(s) = sicht_jetzt(z) else {
        return false;
    };
    if h.braucht_auswahl() && s.gewaehlt.is_empty() {
        return false;
    }
    let Some((b, l, einheit, einheit_y)) = bild_jetzt(z) else {
        return false;
    };
    match h {
        Handlung::Einpassen => sicht_aendern(z, |s| s.kamera = None),
        Handlung::Abgreifen => super::abgreifen::oeffne(fenster),
        Handlung::Binden => {
            let mass = s.gewaehlt.iter().find_map(|t| match *t {
                Teil::Bedingung(nr) => mass_von(&b, nr),
                Teil::Punkt(_) | Teil::Element(_) | Teil::Weg(_) => None,
            });
            match mass {
                Some((zeile, text)) => super::binden::oeffne(fenster, zeile, text),
                None => melde(
                    fenster,
                    t!(
                        "Erst ein Maß wählen (Klick auf seine Zahl).",
                        "Select a dimension first (click its number)."
                    ),
                    true,
                ),
            }
        }
        Handlung::Entfernen => {
            let zeilen: Vec<usize> = s.gewaehlt.iter().filter_map(|t| t.zeile(&b)).collect();
            sende(
                fenster,
                Werkzeugbefehl::Entfernen(zeilen),
                t!(
                    "Entfernt (Strg+Z holt es zurück)",
                    "Deleted (Ctrl+Z brings it back)"
                ),
            );
            sicht_aendern(z, |s| s.gewaehlt.clear());
        }
        Handlung::Konstruktion => {
            let ersatz: Vec<(usize, String)> = s
                .gewaehlt
                .iter()
                .filter_map(|t| match *t {
                    Teil::Element(e) => {
                        Some((b.elemente.get(e)?.zeile, zeichnen::umgeschaltet(&b, e)?))
                    }
                    Teil::Punkt(_) | Teil::Bedingung(_) | Teil::Weg(_) => None,
                })
                .collect();
            if ersatz.is_empty() {
                melde(
                    fenster,
                    t!(
                        "Erst Linien, Bögen oder Kreise wählen.",
                        "Select lines, arcs or circles first."
                    ),
                    true,
                );
            } else {
                sende(
                    fenster,
                    Werkzeugbefehl::ZeilenErsetzen(ersatz),
                    t!("Hilfslinie umgeschaltet", "Construction toggled"),
                );
                sicht_aendern(z, |s| s.gewaehlt.clear());
            }
        }
        Handlung::Bedingung(w) => {
            match zeichnen::bedingung(w, &wahl(&s.gewaehlt), &b, &l, &einheit, &einheit_y) {
                Ok(zeilen) => {
                    sende(
                        fenster,
                        Werkzeugbefehl::ZeilenEinfuegen(zeilen),
                        t!(
                            "Bedingung gesetzt (Strg+Z nimmt sie zurück)",
                            "Constraint added (Ctrl+Z takes it back)"
                        ),
                    );
                    sicht_aendern(z, |s| s.gewaehlt.clear());
                }
                Err(text) => melde(fenster, text, true),
            }
        }
    }
    true
}

/// Führt eine Taste oder einen Knopf aus; `true`, wenn etwas geschah.
#[must_use]
pub fn taste(fenster: Fensterzustand, t: Taste) -> bool {
    let z = fenster.werkzeug;
    if z.geladen().is_some_and(|g| g.kopf.einheit_y.is_some())
        && let Some(grund) = nicht_bei_zwei_einheiten(t)
    {
        melde(fenster, grund, true);
        return true;
    }
    match t {
        Taste::Modus(m) => {
            setze_modus(&fenster, m);
            true
        }
        Taste::Handlung(h) => handle(&fenster, h),
        Taste::Ergebnisse => {
            sicht_aendern(z, |s| s.ergebnisse_zeigen = !s.ergebnisse_zeigen);
            true
        }
        Taste::Abbrechen => {
            if super::binden::schliesse(fenster) || super::abgreifen::schliesse(fenster) {
                return true;
            }
            let Some(s) = sicht_jetzt(z) else {
                return false;
            };
            match s.modus {
                // Esc beendet den Linienzug (wie ein Doppelklick), sonst zurück zu Wählen.
                Modus::Zeichnen(art @ (Zeichenart::Linie | Zeichenart::Weg))
                    if s.entwurf.len() >= 2 =>
                {
                    fertig(&fenster, art, &s.entwurf, false);
                }
                Modus::Zeichnen(_) if !s.entwurf.is_empty() => {
                    sicht_aendern(z, |s| s.entwurf.clear());
                }
                Modus::Zeichnen(_) => setze_modus(&fenster, Modus::Waehlen),
                Modus::Waehlen => sicht_aendern(z, |s| s.gewaehlt.clear()),
            }
            true
        }
    }
}

/// Die Werkzeugleiste der Skizze (aus derselben Tabelle wie die Tasten).
#[component]
fn Leiste() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Some(s) = sicht(fenster.werkzeug) else {
        return rsx! {};
    };
    let zwei = fenster
        .werkzeug
        .geladen()
        .is_some_and(|g| g.kopf.einheit_y.is_some());
    let knoepfe = KNOEPFE.iter().enumerate().map(|(i, k)| {
        let aktiv = match k.wirkung {
            Taste::Modus(m) => s.modus == m,
            Taste::Ergebnisse => s.ergebnisse_zeigen,
            Taste::Handlung(_) | Taste::Abbrechen => false,
        };
        let grund = zwei.then(|| nicht_bei_zwei_einheiten(k.wirkung)).flatten();
        let aus = grund.is_some()
            || matches!(k.wirkung, Taste::Handlung(h) if h.braucht_auswahl() && s.gewaehlt.is_empty());
        let name = grund.map_or_else(|| (k.name)().to_owned(), ToOwned::to_owned);
        (i, k.gruppe, aktiv, aus, k.zeichen, name, k.wirkung)
    });
    rsx! {
        div { class: "werkzeug-leiste", role: "toolbar",
            for (i, gruppe, aktiv, aus, zeichen, name, wirkung) in knoepfe {
                button {
                    key: "{i}",
                    r#type: "button",
                    class: match (aktiv, gruppe) {
                        (true, true) => "werkzeug-knopf aktiv gruppe",
                        (true, false) => "werkzeug-knopf aktiv",
                        (false, true) => "werkzeug-knopf gruppe",
                        (false, false) => "werkzeug-knopf",
                    },
                    disabled: aus,
                    title: name,
                    onclick: move |_| {
                        let _ = taste(fenster, wirkung);
                        crate::tasten::fokus_zurueck();
                    },
                    "{zeichen}"
                }
            }
        }
    }
}

/// Die Leiste des gewählten Wegs: sein Name zum Umbenennen und seine Länge.
#[component]
fn Wegname(nr: usize, name: String, laenge: f64, einheit: String) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut text = use_signal(|| name.clone());
    let alt = name.clone();
    let uebernehmen = move |()| {
        let neu = text.peek().trim().to_owned();
        if neu == alt || neu.is_empty() {
            text.set(alt.clone());
            return;
        }
        let Some((b, _, _, _)) = bild_jetzt(fenster.werkzeug) else {
            return;
        };
        let (Some(w), true) = (
            b.wege.get(nr),
            crate::werkzeuge::binden::ist_name(&neu)
                && !b.punkte.iter().any(|p| p.name == neu)
                && !b.wege.iter().any(|w| w.name == neu),
        ) else {
            melde(
                fenster,
                t!(
                    "Der Name ist kein Name oder schon vergeben.",
                    "That is not a valid name or it is already taken."
                ),
                true,
            );
            text.set(alt.clone());
            return;
        };
        match weg::zeile(&b, &neu, &w.punkte) {
            Ok(zeile) => {
                sende(
                    fenster,
                    Werkzeugbefehl::ZeilenErsetzen(vec![(w.zeile, zeile)]),
                    t!(
                        "Weg umbenannt: Formeln mit dem alten Namen bitte anpassen",
                        "Path renamed: please update formulas that use the old name"
                    ),
                );
                sicht_aendern(fenster.werkzeug, |s| s.gewaehlt.clear());
            }
            Err(t) => melde(fenster, t, true),
        }
    };
    rsx! {
        div { class: "skizze-weg-leiste",
            span { class: "leise", {t!("Weg", "Path")} }
            crate::feld::Eingabefeld {
                wert: text,
                class: "skizze-weg-name-feld",
                titel: t!("Name des Wegs (Enter übernimmt)", "Name of the path (Enter applies)"),
                onchange: uebernehmen,
            }
            span { class: "leise", "{t!(\"Länge\", \"length\")} {crate::format::zahl(laenge)} {einheit}" }
        }
    }
}

/// Die Anker einer Anmerkung, wie im Text: Wort und Pfeil.
const ANKER: [(&str, &str); 9] = [
    ("nw", "↖"),
    ("n", "↑"),
    ("ne", "↗"),
    ("w", "←"),
    ("center", "●"),
    ("e", "→"),
    ("sw", "↙"),
    ("s", "↓"),
    ("se", "↘"),
];

/// Die Zeile `note P "Text" anker` (ohne Anführungszeichen im Text, ohne Zeilenwechsel).
fn anmerkungszeile(punkt: &str, text: &str, anker: &str) -> String {
    let text: String = text
        .chars()
        .filter(|c| !matches!(c, '"' | '\n' | '\r'))
        .collect();
    format!("note {punkt} \"{}\" {anker}", text.trim())
}

/// Die Leiste des gewählten Punkts: Anmerkung (Text und Anker) setzen, ändern, entfernen.
#[component]
fn Anmerkungsleiste(punkt: String, anmerkung: Option<protokoll::Skizzenanmerkung>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let alt_text = anmerkung
        .as_ref()
        .map(|a| a.text.clone())
        .unwrap_or_default();
    let alt_anker = anmerkung
        .as_ref()
        .map_or_else(|| "ne".to_owned(), |a| a.anker.clone());
    let zeile = anmerkung.as_ref().map(|a| a.zeile);
    let text = use_signal(|| alt_text.clone());
    let mut anker = use_signal(|| alt_anker.clone());
    // Schreibt Text und Anker: leer entfernt die Anmerkung, sonst ersetzt oder fügt sie ein.
    let uebernehmen = {
        let (punkt, alt_text, alt_anker) = (punkt.clone(), alt_text.clone(), alt_anker.clone());
        move |()| {
            let neu = text.peek().replace(['"', '\n', '\r'], "").trim().to_owned();
            let wahl = anker.peek().clone();
            if neu == alt_text && wahl == alt_anker {
                return;
            }
            let befehl = match (zeile, neu.is_empty()) {
                (None, true) => return,
                (Some(z), true) => Werkzeugbefehl::Entfernen(vec![z]),
                (Some(z), false) => {
                    Werkzeugbefehl::ZeilenErsetzen(vec![(z, anmerkungszeile(&punkt, &neu, &wahl))])
                }
                (None, false) => {
                    Werkzeugbefehl::ZeilenEinfuegen(vec![anmerkungszeile(&punkt, &neu, &wahl)])
                }
            };
            sende(fenster, befehl, t!("Anmerkung geändert", "Note changed"));
        }
    };
    let beim_text = uebernehmen.clone();
    let beim_anker = uebernehmen;
    rsx! {
        div { class: "skizze-weg-leiste skizze-anmerkung-leiste",
            span { class: "leise", "{t!(\"Anmerkung an\", \"Note at\")} {punkt}" }
            crate::feld::Eingabefeld {
                wert: text,
                class: "skizze-anmerkung-feld",
                titel: t!(
                    "Text der Anmerkung (Enter übernimmt, leer entfernt sie)",
                    "Note text (Enter applies, empty removes it)"
                ),
                onchange: move |()| beim_text(()),
            }
            div { class: "skizze-anker", role: "group",
                for (wort, pfeil) in ANKER {
                    button {
                        key: "{wort}",
                        r#type: "button",
                        class: if *anker.read() == wort { "skizze-anker-knopf aktiv" } else { "skizze-anker-knopf" },
                        title: "{t!(\"Anker\", \"Anchor\")} {wort}",
                        onclick: {
                            let beim_anker = beim_anker.clone();
                            move |_| {
                                anker.set(wort.to_owned());
                                beim_anker(());
                            }
                        },
                        "{pfeil}"
                    }
                }
            }
        }
    }
}

/// Was der Zeiger gerade zieht.
#[derive(Debug, Clone, PartialEq)]
enum Zug {
    /// Einen Punkt (sein Name).
    Punkt { weg: Ziehen, name: String },
    /// Einen Rahmen zum Wählen (Ziehen auf freier Fläche).
    Rahmen { weg: Ziehen },
    /// Den Ausschnitt.
    Schwenk { weg: Ziehen, kamera: Kamera },
}

/// Die Arbeitsfläche der Skizze.
#[component]
fn Skizzenflaeche() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let z = fenster.werkzeug;
    // Größe der Fläche, aus `onresize` (keine Browser-Messung).
    let mut mass = use_signal(|| (0.0_f64, 0.0_f64));
    let mut zug = use_signal(|| None::<Zug>);
    let mut ueber = use_signal(|| None::<Teil>);
    // Wohin der Zeiger beim Zeichnen gefangen ist.
    let mut zeiger = use_signal(|| None::<Anker>);
    let (Some(stand), Some(s)) = (z.geladen(), sicht(z)) else {
        return rsx! {};
    };
    let Werkzeuginhalt::Skizze(b) = &stand.inhalt;
    let b = b.clone();
    let l = lagen(&b, z.live.read().as_ref());
    let (w, h) = mass();
    let k = s
        .kamera
        .unwrap_or_else(|| geometrie::eingepasst(&b, &l, w, h, stand.kopf.einheit_y.is_some()));
    let vorschau = super::abgreifen::VORSCHAU
        .read()
        .clone()
        .map(|(lauf, achse, bezug)| {
            let nullpunkt = bezug.as_ref().and_then(|n| {
                let i = b.punkte.iter().position(|p| &p.name == n)?;
                let p = l.get(i)?;
                Some(match achse {
                    protokoll::Skizzenachse::X => p[0],
                    protokoll::Skizzenachse::Y => p[1],
                    protokoll::Skizzenachse::Winkel | protokoll::Skizzenachse::Weg => 0.0,
                })
            });
            protokoll::Skizzenabtastung {
                lauf,
                achse,
                bezug,
                nullpunkt: nullpunkt.or(Some(0.0)),
                // Ein Winkelbogen zeigt in der Vorschau den vollen Umlauf.
                spanne: (achse == protokoll::Skizzenachse::Winkel)
                    .then_some((0.0, std::f64::consts::TAU)),
                funktionen: vec![t!("Vorschau", "preview").to_owned()],
                weg: None,
            }
        });
    let schirm: Vec<Schirmpunkt> = l.iter().map(|p| geometrie::zum_schirm(k, *p)).collect();
    let raster = geometrie::raster(k, w, h);
    // Zwei Achseneinheiten: beide Achsen tragen ihre Einheit.
    let achsen_einheiten = stand
        .kopf
        .einheit_y
        .clone()
        .map(|y| (stand.kopf.einheit.clone().unwrap_or_default(), y));
    let (masse, marken) = bild::bedingungsorte(&b, &l, k);
    let gewaehlt = s.gewaehlt.clone();
    let jetzt_ueber = ueber();
    let zeichenart = match s.modus {
        Modus::Zeichnen(a) => Some(a),
        Modus::Waehlen => None,
    };
    let rahmen = match zug.read().as_ref() {
        Some(Zug::Rahmen { weg }) => Some((weg.ab, weg.bis)),
        _ => None,
    };
    let leer = b.punkte.is_empty();

    // Fängt einen Schirmpunkt beim Zeichnen (Alt: ohne Raster).
    let fange = {
        let l = l.clone();
        move |p: Schirmpunkt, ohne_raster: bool| {
            let raster = (!ohne_raster).then(|| {
                [
                    geometrie::rasterschritt(k.zoom()),
                    geometrie::rasterschritt(k.zoom() * k.ystreck()),
                ]
            });
            zeichnen::fange(
                &l,
                geometrie::zur_skizze(k, p),
                treffer::PUNKT_PX / k.zoom(),
                k.ystreck(),
                raster,
            )
        }
    };
    let treffer_bei = {
        let (b, l, masse, marken) = (b.clone(), l.clone(), masse.clone(), marken.clone());
        move |p: Schirmpunkt| treffer::treffer(&b, &l, k, &masse, &marken, p)
    };

    let drueck = {
        let (fange, treffer_bei, b, l) = (fange.clone(), treffer_bei.clone(), b.clone(), l.clone());
        move |e: PointerEvent| {
            let p = schirmpunkt(e.data().as_ref());
            let knopf = e.trigger_button();
            let m = e.modifiers();
            // Wie in der Ebene: mittlere oder rechte Taste schwenkt, die linke wählt.
            if matches!(knopf, Some(MouseButton::Auxiliary | MouseButton::Secondary)) {
                e.prevent_default();
                zug.set(Some(Zug::Schwenk {
                    weg: Ziehen::ab(p),
                    kamera: k,
                }));
                return;
            }
            if knopf != Some(MouseButton::Primary) {
                return;
            }
            // Ab der ersten Handlung steht das Bild still: Neues verschiebt nichts unter der Maus.
            sicht_aendern(z, |s| {
                if s.kamera.is_none() {
                    s.kamera = Some(k);
                }
            });
            if let Some(art) = zeichenart {
                let a = fange(p, m.alt());
                let entwurf = sicht_jetzt(z).map(|s| s.entwurf).unwrap_or_default();
                // Bogen: der dritte Klick muss mit Anfang und Ende einen Bogen ergeben.
                if art == Zeichenart::Bogen
                    && let [p0, p1] = entwurf.as_slice()
                    && let (Some(p0), Some(p1), Some(c)) = (p0.lage(&l), p1.lage(&l), a.lage(&l))
                    && zeichnen::dreipunktbogen(p0, p1, c).is_none()
                {
                    melde(
                        fenster,
                        t!(
                            "Der dritte Punkt liegt auf der Geraden durch Anfang und Ende: Maus zur Seite bewegen, um den Bogen zu wölben.",
                            "The third point lies on the line through start and end: move the mouse sideways to bend the arc."
                        ),
                        true,
                    );
                    return;
                }
                if entwurf.last() == Some(&a) {
                    return;
                }
                // Weg: nur vorhandene Punkte, je zwei Nachbarn durch ein Element verbunden.
                if art == Zeichenart::Weg {
                    let Anker::Alt(neu) = a else {
                        melde(
                            fenster,
                            t!(
                                "Ein Weg läuft über vorhandene Punkte: auf einen Punkt klicken.",
                                "A path runs through existing points: click a point."
                            ),
                            true,
                        );
                        return;
                    };
                    if let Some(Anker::Alt(vor)) = entwurf.last()
                        && let Err(text) = weg::zeile(&b, "W", &[*vor, neu])
                    {
                        melde(fenster, text, true);
                        return;
                    }
                }
                if art == Zeichenart::Linie && entwurf.len() >= 3 && entwurf.first() == Some(&a) {
                    fertig(&fenster, art, &entwurf, true);
                    return;
                }
                let mut neu = entwurf;
                neu.push(a);
                if art.anker() == Some(neu.len()) {
                    fertig(&fenster, art, &neu, false);
                } else {
                    sicht_aendern(z, |s| s.entwurf = neu);
                }
                return;
            }
            let dazu = m.shift() || m.ctrl() || m.meta();
            match treffer_bei(p) {
                // Links ziehen auf freiem Grund spannt einen Rahmen auf (wie in der Ebene).
                None => zug.set(Some(Zug::Rahmen { weg: Ziehen::ab(p) })),
                Some(t) => {
                    sicht_aendern(z, |s| {
                        if dazu {
                            if let Some(i) = s.gewaehlt.iter().position(|x| *x == t) {
                                s.gewaehlt.remove(i);
                            } else {
                                s.gewaehlt.push(t);
                            }
                        } else if !s.gewaehlt.contains(&t) {
                            s.gewaehlt = vec![t];
                        }
                    });
                    if let Teil::Punkt(nr) = t
                        && let Some(punkt) = b.punkte.get(nr)
                    {
                        zug.set(Some(Zug::Punkt {
                            weg: Ziehen::ab(p),
                            name: punkt.name.clone(),
                        }));
                    }
                }
            }
        }
    };
    let treffer_doppelt = treffer_bei.clone();
    let bewege = move |e: PointerEvent| {
        let p = schirmpunkt(e.data().as_ref());
        let laufend = zug.peek().clone();
        let Some(laufend) = laufend else {
            if zeichenart.is_some() {
                let a = Some(fange(p, e.modifiers().alt()));
                if *zeiger.peek() != a {
                    zeiger.set(a);
                }
            } else {
                let t = treffer_bei(p);
                if *ueber.peek() != t {
                    ueber.set(t);
                }
            }
            return;
        };
        match laufend {
            Zug::Schwenk { weg, kamera } => {
                let weg = weg.nach(p);
                if weg.ist_gezogen() {
                    let neu = kamera.geschwenkt(p.x - weg.ab.x, p.y - weg.ab.y);
                    sicht_aendern(z, |s| s.kamera = Some(neu));
                }
                zug.set(Some(Zug::Schwenk { weg, kamera }));
            }
            Zug::Rahmen { weg } => zug.set(Some(Zug::Rahmen { weg: weg.nach(p) })),
            Zug::Punkt { weg, name } => {
                let weg = weg.nach(p);
                if weg.ist_gezogen() {
                    let Some((datei, werkzeug)) = z
                        .offen
                        .peek()
                        .as_ref()
                        .map(|o| (o.datei.clone(), o.name.clone()))
                    else {
                        return;
                    };
                    // Die Kamera bleibt beim Ziehen stehen, auch wenn sie eingepasst war.
                    sicht_aendern(z, |s| s.kamera = Some(k));
                    let mut ziel = z.zug;
                    ziel.set(Some(ZiehAnfrage {
                        datei,
                        werkzeug,
                        werte: z.werte(),
                        griff: Werkzeuggriff::Skizzenpunkt(name.clone()),
                        ziel: geometrie::zur_skizze(k, p),
                    }));
                }
                zug.set(Some(Zug::Punkt { weg, name }));
            }
        }
    };
    let mut lass_los = {
        let (b, schirm) = (b.clone(), schirm.clone());
        move |e: PointerEvent| {
            let Some(laufend) = zug.take() else {
                return;
            };
            match laufend {
                Zug::Schwenk { .. } => {}
                Zug::Rahmen { weg } => {
                    // Mit Umschalt (oder Strg) kommt der Rahmen dazu, sonst ersetzt er die
                    // Auswahl; ein Klick ins Leere leert sie.
                    let m = e.modifiers();
                    let dazu = m.shift() || m.ctrl() || m.meta();
                    let neu = if weg.ist_gezogen() {
                        treffer::im_rahmen(&b, &schirm, weg.ab, weg.bis)
                    } else {
                        Vec::new()
                    };
                    sicht_aendern(z, |s| {
                        if !dazu {
                            s.gewaehlt.clear();
                        }
                        for t in neu {
                            if !s.gewaehlt.contains(&t) {
                                s.gewaehlt.push(t);
                            }
                        }
                    });
                }
                Zug::Punkt { weg, .. } => {
                    if !weg.ist_gezogen() {
                        return;
                    }
                    let mut ziel = z.zug;
                    ziel.set(None);
                    let neu = lagen(&b, z.live.peek().as_ref());
                    let geaendert: Vec<(String, f64, f64)> = b
                        .punkte
                        .iter()
                        .zip(neu)
                        .filter(|(p, n)| geometrie::laenge(geometrie::sub(p.lage, *n)) > 1e-7)
                        .map(|(p, n)| {
                            (p.name.clone(), zeichnen::runde(n[0]), zeichnen::runde(n[1]))
                        })
                        .collect();
                    if geaendert.is_empty() {
                        let mut live = z.live;
                        live.set(None);
                    } else {
                        sende(
                            fenster,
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
        }
    };
    let rad = move |e: WheelEvent| {
        let p = schirmpunkt(e.data().as_ref());
        let faktor = radfaktor(radschritte(e.delta()));
        // Strg: nur die y-Achse einer Kurve mit zwei Einheiten strecken.
        let neu = if e.modifiers().ctrl() {
            k.gestreckt(p, faktor)
        } else {
            k.gezoomt(p, faktor)
        };
        sicht_aendern(z, |s| s.kamera = Some(neu));
    };
    let doppelklick = {
        let (treffer_bei, b) = (treffer_doppelt, b.clone());
        move |e: MouseEvent| {
            if let Some(art @ (Zeichenart::Linie | Zeichenart::Weg)) = zeichenart
                && let Some(s) = sicht_jetzt(z)
                && s.entwurf.len() >= 2
            {
                fertig(&fenster, art, &s.entwurf, false);
                return;
            }
            if zeichenart.is_some() {
                return;
            }
            match treffer_bei(schirmpunkt(e.data().as_ref())) {
                // Doppelklick auf ein Maß: setzen oder binden.
                Some(Teil::Bedingung(nr)) => {
                    if let Some((zeile, text)) = mass_von(&b, nr) {
                        super::binden::oeffne(fenster, zeile, text);
                    }
                }
                // Doppelklick auf freien Grund setzt die Ansicht zurück (wie ⤢).
                None => sicht_aendern(z, |s| s.kamera = None),
                _ => {}
            }
        }
    };
    let entwurf = bild::entwurf(&s.entwurf, zeiger(), zeichenart, &l, k);
    rsx! {
        div {
            class: if zeichenart.is_some() { "skizze-feld zeichnen" } else { "skizze-feld" },
            onresize: move |e| {
                if let Ok(g) = e.get_content_box_size() {
                    let neu = (g.width, g.height);
                    if *mass.peek() != neu {
                        mass.set(neu);
                    }
                }
            },
            onpointerdown: drueck,
            onpointermove: bewege,
            onpointerup: lass_los.clone(),
            // Das Menü des Webviews nicht zeigen: Die rechte Taste schwenkt.
            oncontextmenu: move |e: MouseEvent| e.prevent_default(),
            onpointerleave: move |e| {
                // Ein Rahmen, der über den Rand gezogen wird, wählt bis zum Rand.
                if matches!(zug.peek().as_ref(), Some(Zug::Rahmen { .. })) {
                    lass_los(e);
                    return;
                }
                // Verlässt der Zeiger die Fläche, endet ein Ziehen, ohne zu speichern.
                if zug.peek().is_some() {
                    zug.set(None);
                    let mut ziel = z.zug;
                    ziel.set(None);
                    let mut live = z.live;
                    live.set(None);
                }
                if zeiger.peek().is_some() {
                    zeiger.set(None);
                }
            },
            ondoubleclick: doppelklick,
            onwheel: rad,
            if w > 0.0 {
                svg { width: "100%", height: "100%",
                    {bild::raster(&raster, w, h, achsen_einheiten.as_ref().map(|(x, y)| (x.as_str(), y.as_str())))}
                    {bild::flaeche(&b, &schirm)}
                    {bild::elemente(&b, &schirm, &gewaehlt, jetzt_ueber)}
                    {weg::zeichnung(&b, &l, k, &gewaehlt, jetzt_ueber)}
                    if s.ergebnisse_zeigen {
                        {bild::schwerpunkt(&b, &l, k)}
                    }
                    {bild::lineale(&b, &l, k, w, h, (stand.kopf.einheit.as_deref().unwrap_or_default(), stand.kopf.einheit_y.as_deref().or(stand.kopf.einheit.as_deref()).unwrap_or_default()), vorschau.as_ref())}
                    {bild::bedingungen(&b, &masse, &marken, &gewaehlt, jetzt_ueber)}
                    {bild::punkte(&b, &schirm, &gewaehlt, jetzt_ueber)}
                    {bild::anmerkungen(&b, &schirm)}
                    {entwurf}
                    if let Some((a, e)) = rahmen {
                        rect {
                            class: "skizze-rahmen",
                            x: a.x.min(e.x),
                            y: a.y.min(e.y),
                            width: (a.x - e.x).abs(),
                            height: (a.y - e.y).abs(),
                        }
                    }
                }
            }
            if let Some(u) = b.umgeklappt.clone() {
                p { class: "meldung fehler skizze-umgeklappt", "{u}" }
            }
            if let [Teil::Punkt(nr)] = gewaehlt.as_slice()
                && let Some(p) = b.punkte.get(*nr)
            {
                Anmerkungsleiste {
                    key: "{p.name}",
                    punkt: p.name.clone(),
                    anmerkung: b.anmerkungen.iter().find(|a| a.punkt == *nr).cloned(),
                }
            }
            if let [Teil::Weg(nr)] = gewaehlt.as_slice()
                && let Some(w) = b.wege.get(*nr)
            {
                Wegname { key: "{w.name}", nr: *nr, name: w.name.clone(), laenge: w.laenge, einheit: stand.kopf.einheit.clone().unwrap_or_default() }
            }
            if leer {
                p { class: "leise skizze-leer",
                    {t!(
                        "Die Skizze ist leer: oben ein Zeichenwerkzeug wählen (P, L, A, C).",
                        "The sketch is empty: choose a drawing tool above (P, L, A, C)."
                    )}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Jede Taste der Tabelle ist eindeutig, und Tasten finden ihren Knopf.
    #[test]
    fn tasten_eindeutig() {
        let mut gesehen = Vec::new();
        for k in KNOEPFE {
            if let Some(t) = k.taste {
                assert!(!gesehen.contains(&t), "Taste {t} doppelt");
                gesehen.push(t);
                assert_eq!(
                    taste_fuer(&Key::Character(t.to_string()), false),
                    Some(k.wirkung)
                );
            }
        }
        assert_eq!(taste_fuer(&Key::Escape, false), Some(Taste::Abbrechen));
        assert_eq!(
            taste_fuer(&Key::Delete, false),
            Some(Taste::Handlung(Handlung::Entfernen))
        );
        assert_eq!(
            taste_fuer(&Key::Character("L".to_owned()), false),
            Some(Taste::Modus(Modus::Zeichnen(Zeichenart::Linie)))
        );
    }

    /// Bei zwei Achseneinheiten gehen nur Werkzeuge, die x und y nicht mischen; der Abstand
    /// je Achse geht immer.
    #[test]
    fn zwei_einheiten_sperren_was_x_und_y_mischt() {
        let gesperrt = |w| nicht_bei_zwei_einheiten(w).is_some();
        assert!(gesperrt(Taste::Modus(Modus::Zeichnen(Zeichenart::Bogen))));
        assert!(gesperrt(Taste::Modus(Modus::Zeichnen(Zeichenart::Kreis))));
        for w in [
            Bedingungswahl::Radius,
            Bedingungswahl::Winkel,
            Bedingungswahl::Senkrecht,
            Bedingungswahl::Tangential,
            Bedingungswahl::Abstand,
        ] {
            assert!(gesperrt(Taste::Handlung(Handlung::Bedingung(w))), "{w:?}");
        }
        assert!(gesperrt(Taste::Ergebnisse));
        for w in [
            Bedingungswahl::AbstandX,
            Bedingungswahl::AbstandY,
            Bedingungswahl::Horizontal,
            Bedingungswahl::Fest,
            Bedingungswahl::Parallel,
        ] {
            assert!(!gesperrt(Taste::Handlung(Handlung::Bedingung(w))), "{w:?}");
        }
        assert!(!gesperrt(Taste::Modus(Modus::Zeichnen(Zeichenart::Linie))));
    }
}
