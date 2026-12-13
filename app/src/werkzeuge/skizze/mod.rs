//! Die Skizze `sketch`: ebene Geometrie mit Bedingungen und Maßen, für beliebige
//! geometrische Zusammenhänge des Modells (Achsen `x` nach rechts, `y` nach oben).
//!
//! Gezeichnet wird als SVG aus Rust in Schirmkoordinaten ([`bild`]); die Rechnung zwischen
//! Skizze und Schirm, Maße, Pfade und Raster sind reine Funktionen ([`geometrie`]). Die
//! Kamera ist die aus `zeiger.rs` (mit dem Zoombereich der Skizze); was die Skizze im
//! Fenster behält, steht in [`Skizzensicht`].

pub mod bild;
pub mod geometrie;

use dioxus::prelude::*;
use protokoll::{Werkzeugart, Werkzeugergebnis, Werkzeuginhalt};

use super::{Eintrag, Sicht, Werkzeugzustand};
use crate::fenster::Fensterzustand;
use crate::zeiger::{Kamera, Schirmpunkt, Ziehen, radfaktor, radschritte, schirmpunkt};
use bild::Teil;
use geometrie::Skizzenlage;

/// Die Anmeldung der Skizze.
pub const EINTRAG: Eintrag = Eintrag {
    art: Werkzeugart::Skizze,
    name: || t!("Skizze", "Sketch"),
    symbol: "⬠",
    flaeche: || rsx! { Skizzenflaeche {} },
    leiste: || rsx! { Leiste {} },
};

/// Was die Skizze im Fenster behält (über den Wechsel der Sprache).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skizzensicht {
    /// Die Kamera; `None`: die ganze Skizze einpassen.
    pub kamera: Option<Kamera>,
    /// Schwerpunkt und Hauptachsen in der Skizze zeigen.
    pub ergebnisse_zeigen: bool,
    /// Gewählte Teile.
    pub gewaehlt: Vec<Teil>,
}

/// Die Sicht der Skizze, falls die Skizze offen ist.
fn sicht(z: Werkzeugzustand) -> Option<Skizzensicht> {
    z.offen.read().as_ref().map(|o| match &o.sicht {
        Sicht::Skizze(s) => s.clone(),
    })
}

/// Ändert die Sicht der Skizze.
fn sicht_aendern(z: Werkzeugzustand, f: impl FnOnce(&mut Skizzensicht)) {
    z.sicht_aendern(|s| match s {
        Sicht::Skizze(s) => f(s),
    });
}

/// Ergebnisse an der Lage beim Ziehen (`None`: es wird nicht gezogen).
#[must_use]
pub fn live_ergebnisse(_z: Werkzeugzustand) -> Option<Vec<Werkzeugergebnis>> {
    None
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

/// Die Werkzeugleiste der Skizze.
#[component]
fn Leiste() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let z = fenster.werkzeug;
    let Some(s) = sicht(z) else {
        return rsx! {};
    };
    rsx! {
        div { class: "werkzeug-leiste", role: "toolbar",
            button {
                r#type: "button",
                class: "werkzeug-knopf",
                title: t!("Ganze Skizze zeigen (F)", "Fit the whole sketch (F)"),
                onclick: move |_| sicht_aendern(z, |s| s.kamera = None),
                "⤢"
            }
            button {
                r#type: "button",
                class: if s.ergebnisse_zeigen { "werkzeug-knopf aktiv" } else { "werkzeug-knopf" },
                title: t!(
                    "Schwerpunkt und Hauptachsen in der Skizze zeigen",
                    "Show centroid and principal axes in the sketch"
                ),
                onclick: move |_| sicht_aendern(z, |s| s.ergebnisse_zeigen = !s.ergebnisse_zeigen),
                "⊕"
            }
        }
    }
}

/// Ein laufender Druck auf der Fläche.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Druck {
    /// Weg des Zeigers.
    ziehen: Ziehen,
    /// Kamera beim Drücken (zum Schwenken).
    kamera: Kamera,
}

/// Die Arbeitsfläche der Skizze.
#[component]
fn Skizzenflaeche() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let z = fenster.werkzeug;
    // Größe der Fläche, aus `onresize` (keine Browser-Messung).
    let mut mass = use_signal(|| (0.0_f64, 0.0_f64));
    let mut druck = use_signal(|| None::<Druck>);
    let (Some(stand), Some(s)) = (z.geladen(), sicht(z)) else {
        return rsx! {};
    };
    let Werkzeuginhalt::Skizze(b) = &stand.inhalt;
    let lagen: Vec<Skizzenlage> = b.punkte.iter().map(|p| p.lage).collect();
    let (w, h) = mass();
    let k = s
        .kamera
        .unwrap_or_else(|| geometrie::eingepasst(b, &lagen, w, h));
    let schirm: Vec<Schirmpunkt> = lagen.iter().map(|p| geometrie::zum_schirm(k, *p)).collect();
    let raster = geometrie::raster(k, w, h);
    let (masse, marken) = bild::bedingungsorte(b, &lagen, k);
    let gewaehlt = s.gewaehlt.clone();

    let drueck = move |e: PointerEvent| {
        if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
            return;
        }
        druck.set(Some(Druck {
            ziehen: Ziehen::ab(schirmpunkt(e.data().as_ref())),
            kamera: k,
        }));
    };
    let bewege = move |e: PointerEvent| {
        let Some(d) = *druck.peek() else {
            return;
        };
        let p = schirmpunkt(e.data().as_ref());
        let zug = d.ziehen.nach(p);
        if zug.ist_gezogen() {
            let neu = d.kamera.geschwenkt(p.x - zug.ab.x, p.y - zug.ab.y);
            sicht_aendern(z, |s| s.kamera = Some(neu));
        }
        druck.set(Some(Druck { ziehen: zug, ..d }));
    };
    let rad = move |e: WheelEvent| {
        let p = schirmpunkt(e.data().as_ref());
        let neu = k.gezoomt(p, radfaktor(radschritte(e.delta())));
        sicht_aendern(z, |s| s.kamera = Some(neu));
    };
    rsx! {
        div {
            class: "skizze-feld",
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
            onpointerup: move |_| druck.set(None),
            onpointerleave: move |_| druck.set(None),
            onwheel: rad,
            if w > 0.0 {
                svg { width: "100%", height: "100%",
                    {bild::raster(&raster, w, h)}
                    {bild::flaeche(b, &schirm)}
                    {bild::elemente(b, &schirm, &gewaehlt, None)}
                    {bild::bedingungen(b, &masse, &marken, &gewaehlt, None)}
                    {bild::punkte(b, &schirm, &gewaehlt, None)}
                    if s.ergebnisse_zeigen {
                        {bild::schwerpunkt(b, &lagen, k)}
                    }
                }
            }
            if let Some(u) = b.umgeklappt.clone() {
                p { class: "meldung fehler skizze-umgeklappt", "{u}" }
            }
        }
    }
}
