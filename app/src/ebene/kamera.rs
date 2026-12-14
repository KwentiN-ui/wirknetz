//! Zoomen und Schwenken im Ebenenbild direkt im Webview (`kamera.js`), damit das Bild der
//! Hand im selben Bild folgt. Gemessen (auch auf Quentins Rechner): Geht jedes Rad- und
//! Zeigerereignis über Rust, zeigt die Webview die Bewegung erst zwei Bilder später.
//!
//! Rust bleibt die Quelle der Kamera: Das Skript schickt seinen Stand höchstens einmal je
//! Bild über den Kanal von Dioxus, und [`use_schnelle_kamera`] setzt ihn in
//! [`Fensterzustand::kamera`]. Fehlt das Skript (etwa später unter Dioxus Native ohne
//! JavaScript), übernehmen die Rust-Handler im Ebenenbild (`onwheel`, Schwenken im Druck)
//! dasselbe, nur mit dem Verzug.

use std::sync::atomic::{AtomicU64, Ordering};

use dioxus::prelude::*;
use serde_json::json;

use crate::fenster::Fensterzustand;
use crate::zeiger::{Kamera, Schirmpunkt};

/// Das Skript.
const KAMERA: &str = include_str!("kamera.js");

/// Für den Wert von `data-kamera`: eindeutig je Zeichenfläche.
static NAECHSTE: AtomicU64 = AtomicU64::new(1);

/// Hängt die schnelle Kamera an die Zeichenfläche, die das Attribut `data-kamera` mit dem
/// zurückgegebenen Wert trägt.
#[must_use]
pub fn use_schnelle_kamera(fenster: Fensterzustand) -> String {
    let id = use_hook(|| format!("k{}", NAECHSTE.fetch_add(1, Ordering::Relaxed)));
    let feld = id.clone();
    use_hook(move || {
        spawn(async move {
            let mut skript = document::eval(KAMERA);
            if skript.send(json!({ "feld": feld })).is_err() {
                return;
            }
            // Endet nur, wenn der Kanal zu ist; eine unlesbare Nachricht wird übersprungen.
            while let Ok(nachricht) = skript.recv::<serde_json::Value>().await {
                let Ok([x, y, zoom]) = serde_json::from_value::<[f64; 3]>(nachricht) else {
                    continue;
                };
                if ![x, y, zoom].iter().all(|v| v.is_finite()) {
                    continue;
                }
                let neu = Kamera::gesetzt(Schirmpunkt { x, y }, zoom);
                let mut kamera = fenster.kamera;
                if *kamera.peek() != neu {
                    kamera.set(neu);
                }
                // Selbst bewegt: Kein späteres Einpassen springt zurück.
                let mut ebene = fenster.ebene;
                if !ebene.peek().kamera_steht {
                    ebene.with_mut(|s| s.kamera_steht = true);
                }
            }
        });
    });
    id
}
