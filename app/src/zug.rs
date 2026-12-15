//! Ziehen an Trennern: Das Webview selbst hört auf Fensterebene zu.
//!
//! Hörte nur ein Element auf `pointermove` und `pointerleave`, brach das Ziehen ab, sobald der
//! Zeiger über eine Kante oder ein Kind lief, das Ereignisse für sich behielt (oder das
//! Element kurz verließ), obwohl die Taste noch gedrückt war. [`folge`] hängt deshalb im
//! Fang-Durchlauf von `window` an: Kein Element kann die Ereignisse mehr abfangen. Das Ziehen
//! endet nur bei `pointerup`, `pointercancel` oder wenn keine Taste mehr gedrückt ist.

use dioxus::prelude::*;

/// Das Skript: schickt `[x, y]` je Bewegung (höchstens einmal je Bild) und am Ende `null`.
const SKRIPT: &str = r"
let wartet = false;
let letzte = null;
const senden = () => {
    wartet = false;
    if (letzte) { dioxus.send(letzte); letzte = null; }
};
const ende = () => {
    window.removeEventListener('pointermove', bewegt, true);
    window.removeEventListener('pointerup', ende, true);
    window.removeEventListener('pointercancel', ende, true);
    senden();
    dioxus.send(null);
};
const bewegt = (e) => {
    // Taste schon los (etwa außerhalb des Fensters losgelassen): Zug beenden.
    if (e.buttons === 0) { ende(); return; }
    letzte = [e.clientX, e.clientY];
    if (!wartet) { wartet = true; requestAnimationFrame(senden); }
};
window.addEventListener('pointermove', bewegt, true);
window.addEventListener('pointerup', ende, true);
window.addEventListener('pointercancel', ende, true);
";

/// Folgt dem Zeiger bis zum Loslassen: `bewegt` bekommt `(x, y)` in Fensterpixeln, danach
/// einmal `ende`.
pub fn folge(mut bewegt: impl FnMut(f64, f64) + 'static, ende: impl FnOnce() + 'static) {
    spawn(async move {
        let mut skript = document::eval(SKRIPT);
        while let Ok(nachricht) = skript.recv::<Option<[f64; 2]>>().await {
            match nachricht {
                Some([x, y]) if x.is_finite() && y.is_finite() => bewegt(x, y),
                Some(_) => {}
                None => break,
            }
        }
        ende();
    });
}
