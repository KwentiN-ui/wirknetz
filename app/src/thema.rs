//! Hell oder dunkel: die Wahl (Hell, Dunkel, System) und der Umschalter in der Kopfleiste.
//!
//! Die Farben stehen als CSS-Variablen in `app/stil/app.css`; dunkel setzt nur die Klasse
//! `dunkel` am Fenster. „System“ folgt dem Thema des Betriebssystems, auch wenn es sich
//! während der Laufzeit ändert. Die Wahl steht in den Einstellungen.

use dioxus::desktop::tao::event::{Event, WindowEvent};
use dioxus::desktop::tao::window::Theme;
use dioxus::desktop::{use_wry_event_handler, window};
use dioxus::prelude::*;

use crate::einstellungen;

/// Was der Mensch gewählt hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Thema {
    /// Immer hell.
    Hell,
    /// Immer dunkel.
    Dunkel,
    /// Wie das Betriebssystem.
    #[default]
    System,
}

impl Thema {
    /// Alle, in der Reihenfolge des Umschalters.
    pub const ALLE: [Self; 3] = [Self::Hell, Self::Dunkel, Self::System];

    /// Der Wert in den Einstellungen.
    #[must_use]
    pub const fn kuerzel(self) -> &'static str {
        match self {
            Self::Hell => "hell",
            Self::Dunkel => "dunkel",
            Self::System => "system",
        }
    }

    /// Liest den Wert aus den Einstellungen.
    #[must_use]
    pub fn aus_kuerzel(text: &str) -> Option<Self> {
        Self::ALLE.into_iter().find(|t| t.kuerzel() == text.trim())
    }

    /// Ob dunkel gezeichnet wird, wenn das System `system_dunkel` meldet.
    #[must_use]
    pub const fn ist_dunkel(self, system_dunkel: bool) -> bool {
        match self {
            Self::Hell => false,
            Self::Dunkel => true,
            Self::System => system_dunkel,
        }
    }

    /// Das Thema, das dem Fenster (Titelleiste) vorgegeben wird; `None` = wie das System.
    const fn fensterthema(self) -> Option<Theme> {
        match self {
            Self::Hell => Some(Theme::Light),
            Self::Dunkel => Some(Theme::Dark),
            Self::System => None,
        }
    }

    fn zeichen(self) -> &'static str {
        match self {
            Self::Hell => "☀",
            Self::Dunkel => "☾",
            Self::System => "◐",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Hell => t!("Hell", "Light"),
            Self::Dunkel => t!("Dunkel", "Dark"),
            Self::System => t!("Wie das System", "Follow system"),
        }
    }
}

/// Die gewählte Einstellung.
pub static THEMA: GlobalSignal<Thema> = Signal::global(|| einstellungen::lies().thema);

/// Ob das System gerade dunkel ist (vom Fenster gelesen, folgt Änderungen).
static SYSTEM_DUNKEL: GlobalSignal<bool> = Signal::global(|| false);

/// Ob das Fenster jetzt dunkel gezeichnet wird.
#[must_use]
pub fn dunkel() -> bool {
    THEMA().ist_dunkel(SYSTEM_DUNKEL())
}

/// Wechselt das Thema: Signal, Titelleiste und Einstellungen.
pub fn waehle(thema: Thema) {
    *THEMA.write() = thema;
    window().window.set_theme(thema.fensterthema());
    // Nach `set_theme(None)` meldet das Fenster wieder das Thema des Systems.
    *SYSTEM_DUNKEL.write() = window().window.theme() == Theme::Dark;
    einstellungen::aendere(|e| e.thema = thema);
}

/// Im Fenster: Titelleiste nach der Wahl, Thema des Systems lesen und verfolgen.
pub fn use_thema() {
    use_hook(|| {
        let w = &window().window;
        let thema = *THEMA.peek();
        if thema != Thema::System {
            w.set_theme(thema.fensterthema());
        }
        // Bei vorgegebenem Thema meldet das Fenster dieses; für „System“ zählt es nicht.
        *SYSTEM_DUNKEL.write() = thema == Thema::System && w.theme() == Theme::Dark;
    });
    use_wry_event_handler(|ereignis, _| {
        if let Event::WindowEvent {
            event: WindowEvent::ThemeChanged(neu),
            ..
        } = ereignis
            && *THEMA.peek() == Thema::System
        {
            *SYSTEM_DUNKEL.write() = *neu == Theme::Dark;
        }
    });
}

/// Der Umschalter Hell / Dunkel / System in der Kopfleiste.
#[component]
pub fn Themawahl() -> Element {
    let jetzt = THEMA();
    rsx! {
        span { class: "sprachwahl themawahl", role: "group", title: t!("Darstellung", "Appearance"),
            for th in Thema::ALLE {
                button {
                    r#type: "button",
                    class: if th == jetzt { "gewaehlt" },
                    title: th.name(),
                    aria_label: th.name(),
                    aria_pressed: th == jetzt,
                    onclick: move |_| waehle(th),
                    "{th.zeichen()}"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kuerzel_hin_und_zurueck() {
        for t in Thema::ALLE {
            assert_eq!(Thema::aus_kuerzel(t.kuerzel()), Some(t));
        }
        assert_eq!(Thema::aus_kuerzel("lila"), None);
    }

    #[test]
    fn system_folgt_dem_system() {
        assert!(Thema::System.ist_dunkel(true));
        assert!(!Thema::System.ist_dunkel(false));
        assert!(Thema::Dunkel.ist_dunkel(false));
        assert!(!Thema::Hell.ist_dunkel(true));
    }
}
