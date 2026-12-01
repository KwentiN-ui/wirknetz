//! Erkunden: den Ort der Frage stufenlos verschieben. Der Punkt im Verlauf zieht die Größe
//! der x-Achse, Schieber an den Wertfeldern verstellen die übrigen bekannten Größen.
//!
//! Jede Verstellung ändert die Frage selbst: Wertfeld und Adresse. Während einer Geste
//! wird die Adresse höchstens alle [`TAKT_MS`] ersetzt; die Geste hinterlässt genau einen
//! Eintrag im Verlauf des Browsers. Gespeicherte Punkte und das Modell bleiben unberührt.

use leptos::prelude::*;
use protokoll::{Antwort, Bereich, GroesseName, VerlaufAntwort};

/// Kürzester Abstand zweier Neuberechnungen während einer Geste.
pub(crate) const TAKT_MS: f64 = 100.0;

/// Stufen eines Schiebers.
pub(crate) const STUFEN: f64 = 1000.0;

/// Ein Schritt einer Geste: neuer Wert einer bekannten Größe.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Verstellung {
    /// Die bekannte Größe.
    pub(crate) groesse: GroesseName,
    /// Ihr neuer Wert.
    pub(crate) wert: f64,
    /// `true` beim Loslassen: letzter Schritt der Geste.
    pub(crate) ende: bool,
}

/// Zustand des Erkundens; die Arbeitsseite stellt ihn bereit.
#[derive(Clone, Copy)]
pub(crate) struct Erkunden {
    /// Jüngster Schritt; die Frage setzt ihn um.
    pub(crate) verstellen: RwSignal<Option<Verstellung>>,
    /// `true`, seit verstellt wurde, bis zum nächsten „Fragen“. Dann bleibt bei einem
    /// Fehler der letzte gültige Stand stehen.
    pub(crate) aktiv: RwSignal<bool>,
    /// Verlauf vor der Verstellung einer anderen Größe als der x-Achse, blass gezeigt.
    pub(crate) blass: RwSignal<Option<VerlaufAntwort>>,
    /// Letzter gültiger Verlauf.
    pub(crate) letzter_verlauf: RwSignal<Option<VerlaufAntwort>>,
    /// Letzte gültige Antwort.
    pub(crate) letzte_antwort: RwSignal<Option<Antwort>>,
    /// Ziehen des Arbeitspunkts im Verlauf.
    pub(crate) zug: crate::verlauf::Zug,
}

impl Erkunden {
    pub(crate) fn neu() -> Self {
        Self {
            verstellen: RwSignal::new(None),
            aktiv: RwSignal::new(false),
            blass: RwSignal::new(None),
            letzter_verlauf: RwSignal::new(None),
            letzte_antwort: RwSignal::new(None),
            zug: crate::verlauf::Zug::neu(),
        }
    }

    /// Setzt einen Schritt ab.
    pub(crate) fn schritt(self, groesse: GroesseName, wert: f64, ende: bool) {
        if wert.is_finite() && wert > 0.0 {
            self.verstellen.set(Some(Verstellung {
                groesse,
                wert: gerundet(wert),
                ende,
            }));
        }
    }
}

/// Auf vier geltende Stellen gerundet, damit Adresse und Wertfeld lesbar bleiben.
#[must_use]
pub(crate) fn gerundet(x: f64) -> f64 {
    format!("{x:.3e}").parse().unwrap_or(x)
}

/// Uhrzeit in Millisekunden; im Server nie gerufen (Effekte laufen nur im Browser).
pub(crate) fn jetzt_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0.0
    }
}

/// Logarithmische Skala eines Schiebers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Skala {
    unten: f64,
    oben: f64,
}

impl Skala {
    /// Über den Bereich der Größe, ohne Bereich eine Dekade zu jeder Seite des Ankers.
    #[must_use]
    pub(crate) fn neu(bereich: Option<Bereich>, anker: f64) -> Option<Self> {
        let (unten, oben) = match bereich {
            Some(b) => (b.unten, b.oben),
            None => (anker / 10.0, anker * 10.0),
        };
        (unten.is_finite() && oben.is_finite() && unten > 0.0 && oben > unten)
            .then_some(Self { unten, oben })
    }

    /// Stellung des Schiebers für einen Wert, zwischen 0 und [`STUFEN`].
    #[must_use]
    pub(crate) fn stellung(self, wert: f64) -> f64 {
        let t = (wert.ln() - self.unten.ln()) / (self.oben.ln() - self.unten.ln());
        (t.clamp(0.0, 1.0) * STUFEN).round()
    }

    /// Wert zu einer Stellung.
    #[must_use]
    pub(crate) fn wert(self, stellung: f64) -> f64 {
        let t = (stellung / STUFEN).clamp(0.0, 1.0);
        (self.unten.ln() + t * (self.oben.ln() - self.unten.ln())).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skala_hin_und_zurueck() {
        let s = Skala::neu(None, 50e3).unwrap();
        assert!((s.wert(s.stellung(50e3)) / 50e3 - 1.0).abs() < 1e-9);
        assert!((s.wert(0.0) - 5e3).abs() < 1e-6);
        let b = Skala::neu(
            Some(Bereich {
                unten: 0.01,
                oben: 10.0,
            }),
            1.0,
        )
        .unwrap();
        assert!((b.stellung(100.0) - STUFEN).abs() < 1e-9);
        assert!(Skala::neu(None, 0.0).is_none());
        assert!((gerundet(51234.567) - 51230.0).abs() < 1e-9);
    }
}
