//! Größe und Lage des Fensters über einen Neustart: beim Schließen in die Einstellungen
//! geschrieben, beim Start dem Fenster mitgegeben.
//!
//! Alles in logischen Pixeln (unabhängig von der Skalierung des Bildschirms). Liegt die
//! gemerkte Lage auf keinem Bildschirm mehr (Bildschirm abgesteckt), bleibt das Fenster, wo
//! das System es hinlegt. Text und Prüfung sind reine Funktionen.

use dioxus::desktop::tao::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::{WindowBuilder, use_wry_event_handler, window};
use dioxus::prelude::use_hook;

use crate::einstellungen;

/// Kleinste Größe des Fensters (auch für gemerkte Größen).
pub const KLEINSTE: (f64, f64) = (720.0, 480.0);
/// Größe beim ersten Start.
pub const ERSTE: (f64, f64) = (1400.0, 900.0);

/// Größe und Lage des Fensters, in logischen Pixeln.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fensterlage {
    /// Linke obere Ecke (außen), x.
    pub x: f64,
    /// Linke obere Ecke (außen), y.
    pub y: f64,
    /// Innere Breite.
    pub breite: f64,
    /// Innere Höhe.
    pub hoehe: f64,
    /// Ob das Fenster maximiert war. Größe und Lage sind dann die von davor.
    pub maximiert: bool,
}

impl Fensterlage {
    /// Liest den Wert `x,y,breite,hoehe,maximiert` (maximiert als 0/1). `None` bei
    /// unlesbaren, nicht endlichen oder zu kleinen Werten.
    #[must_use]
    pub fn aus_text(text: &str) -> Option<Self> {
        let mut teile = text.trim().split(',').map(str::trim);
        let mut zahl = || teile.next()?.parse::<f64>().ok().filter(|z| z.is_finite());
        let (x, y, breite, hoehe) = (zahl()?, zahl()?, zahl()?, zahl()?);
        let maximiert = zahl()? != 0.0;
        (breite >= 1.0 && hoehe >= 1.0).then_some(Self {
            x,
            y,
            breite: breite.max(KLEINSTE.0),
            hoehe: hoehe.max(KLEINSTE.1),
            maximiert,
        })
    }

    /// Der Wert für die Einstellungen.
    #[must_use]
    pub fn als_text(&self) -> String {
        format!(
            "{},{},{},{},{}",
            self.x.round(),
            self.y.round(),
            self.breite.round(),
            self.hoehe.round(),
            u8::from(self.maximiert)
        )
    }

    /// Ob die obere Kante (die Titelleiste, an der man das Fenster greift) zu einem guten
    /// Teil auf einem der Bildschirme liegt. Bildschirme als `(x, y, breite, hoehe)`, logisch.
    #[must_use]
    pub fn sichtbar_auf(&self, bildschirme: &[(f64, f64, f64, f64)]) -> bool {
        // Mindestens so viel der Titelleiste muss greifbar sein.
        const GREIFBAR: f64 = 100.0;
        bildschirme.iter().any(|&(bx, by, bb, bh)| {
            let links = self.x.max(bx);
            let rechts = (self.x + self.breite).min(bx + bb);
            rechts - links >= GREIFBAR && self.y >= by && self.y < by + bh - 32.0
        })
    }
}

/// Gibt dem Fenster beim Start die gemerkte Größe und Lage mit (sonst die erste Größe).
#[must_use]
pub fn beim_start(fenster: WindowBuilder, lage: Option<Fensterlage>) -> WindowBuilder {
    let fenster = fenster.with_min_inner_size(LogicalSize::new(KLEINSTE.0, KLEINSTE.1));
    match lage {
        // Erster Start: maximiert; die erste Größe gilt, wenn man das Maximieren aufhebt.
        None => fenster
            .with_inner_size(LogicalSize::new(ERSTE.0, ERSTE.1))
            .with_maximized(true),
        Some(l) => fenster
            .with_inner_size(LogicalSize::new(l.breite, l.hoehe))
            .with_position(LogicalPosition::new(l.x, l.y))
            .with_maximized(l.maximiert),
    }
}

/// Im Fenster: prüft einmal, ob die gemerkte Lage auf einem Bildschirm liegt (sonst in die
/// Mitte des ersten), und merkt Größe und Lage beim Schließen.
pub fn use_fensterlage() {
    use_hook(|| {
        let Some(lage) = einstellungen::lies().fenster else {
            return;
        };
        let w = &window().window;
        let bildschirme: Vec<_> = w
            .available_monitors()
            .map(|m| {
                let f = m.scale_factor();
                let p = m.position().to_logical::<f64>(f);
                let g = m.size().to_logical::<f64>(f);
                (p.x, p.y, g.width, g.height)
            })
            .collect();
        if !bildschirme.is_empty()
            && !lage.sichtbar_auf(&bildschirme)
            && let Some(m) = w
                .primary_monitor()
                .or_else(|| w.available_monitors().next())
        {
            let groesse = w.outer_size();
            let x = mitte(m.position().x, m.size().width, groesse.width);
            let y = mitte(m.position().y, m.size().height, groesse.height);
            w.set_outer_position(PhysicalPosition::new(x, y));
        }
    });
    use_wry_event_handler(|ereignis, _| {
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = ereignis
        {
            merke();
        }
    });
}

/// Lage, die ein Fenster der Länge `fenster` mittig auf einen Bildschirm ab `anfang` mit
/// der Länge `bildschirm` legt (physische Pixel); passt es nicht, an den Anfang.
fn mitte(anfang: i32, bildschirm: u32, fenster: u32) -> i32 {
    let rand = (i64::from(bildschirm) - i64::from(fenster)).max(0) / 2;
    i32::try_from(i64::from(anfang) + rand).unwrap_or(anfang)
}

/// Liest Größe und Lage des Fensters und schreibt sie in die Einstellungen. Maximiert bleiben
/// Größe und Lage die gemerkten von davor.
fn merke() {
    let w = &window().window;
    let f = w.scale_factor();
    let maximiert = w.is_maximized();
    let vorher = einstellungen::lies().fenster;
    let lage = if let (true, Some(v)) = (maximiert, vorher) {
        Fensterlage { maximiert, ..v }
    } else {
        let Ok(p) = w.outer_position() else {
            return;
        };
        let p = p.to_logical::<f64>(f);
        let g = w.inner_size().to_logical::<f64>(f);
        Fensterlage {
            x: p.x,
            y: p.y,
            breite: g.width,
            hoehe: g.height,
            maximiert,
        }
    };
    einstellungen::aendere(|e| e.fenster = Some(lage));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_hin_und_zurueck() {
        let l = Fensterlage {
            x: -8.0,
            y: 30.0,
            breite: 1200.0,
            hoehe: 800.0,
            maximiert: true,
        };
        assert_eq!(Fensterlage::aus_text(&l.als_text()), Some(l));
        assert_eq!(Fensterlage::aus_text("1,2,3"), None);
        assert_eq!(Fensterlage::aus_text("1,2,NaN,4,0"), None);
        // Zu klein wird auf die kleinste Größe gehoben.
        assert_eq!(
            Fensterlage::aus_text("0,0,10,10,0").map(|l| (l.breite, l.hoehe)),
            Some(KLEINSTE)
        );
    }

    #[test]
    fn lage_ausserhalb_aller_bildschirme_ist_nicht_sichtbar() {
        let l = Fensterlage {
            x: 2000.0,
            y: 100.0,
            breite: 1000.0,
            hoehe: 700.0,
            maximiert: false,
        };
        let einer = [(0.0, 0.0, 1920.0, 1080.0)];
        let zwei = [(0.0, 0.0, 1920.0, 1080.0), (1920.0, 0.0, 1920.0, 1080.0)];
        assert!(!l.sichtbar_auf(&einer));
        assert!(l.sichtbar_auf(&zwei));
        // Titelleiste unter dem unteren Rand: nicht greifbar.
        assert!(!Fensterlage { y: 1070.0, ..l }.sichtbar_auf(&zwei));
    }
}
