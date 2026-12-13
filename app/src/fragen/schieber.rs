//! Der Schieber unter einem bekannten Wert: Ziehen verschiebt den Arbeitspunkt stufenlos,
//! die Antwort läuft mit (die Rechnungen fasst `arbeit::Schlange` zusammen).
//!
//! Die Skala ist relativ zum Wert beim Beginn der Geste (der Anker steht in der Mitte):
//! für eine positive Größe logarithmisch (Anker durch und mal [`SPANNE`]), für eine Größe
//! mit Vorzeichen linear ([`SPANNE_LINEAR`] mal eine Breite). Alles Rechnen ist rein und
//! getestet; das Bauteil verdrahtet nur Ereignisse.

use dioxus::prelude::*;
use protokoll::{Grenzen, GroesseInfo, GroesseName, Wertart};

use super::Fragelage;

/// Stufen eines Schiebers.
pub const STUFEN: f64 = 1000.0;

/// Faktor, um den ein Schieber den Wert nach jeder Seite über die volle Breite verstellt.
pub const SPANNE: f64 = 2.0;

/// Anteil der Breite, um den ein linearer Schieber nach jeder Seite verstellt.
pub const SPANNE_LINEAR: f64 = 0.1;

/// Skala eines Schiebers um einen Anker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Skala {
    /// Logarithmisch um den Anker.
    Log {
        /// Wert beim Beginn der Geste.
        anker: f64,
        /// Untere Grenze.
        unten: f64,
        /// Obere Grenze, nach oben offen unendlich.
        oben: f64,
    },
    /// Linear um den Anker.
    Linear {
        /// Wert beim Beginn der Geste.
        anker: f64,
        /// Untere Grenze, nach unten offen minus unendlich.
        unten: f64,
        /// Obere Grenze, nach oben offen unendlich.
        oben: f64,
        /// Breite, auf die sich [`SPANNE_LINEAR`] bezieht; positiv.
        breite: f64,
    },
}

impl Skala {
    /// Skala für eine Größe; `None`, wenn der Anker nicht passt (etwa null bei einer
    /// positiven Größe).
    #[must_use]
    pub fn neu(bereich: Option<Grenzen>, wertart: Wertart, anker: f64) -> Option<Self> {
        let unten = bereich.and_then(|b| b.unten);
        let oben = bereich.and_then(|b| b.oben).unwrap_or(f64::INFINITY);
        match (wertart, bereich) {
            (Wertart::MitVorzeichen, Some(b)) => {
                let breite = match b.geschlossen() {
                    Some(g) => g.oben - g.unten,
                    None => b.massbreite().max(anker.abs()),
                };
                (anker.is_finite() && breite > 0.0).then_some(Self::Linear {
                    anker,
                    unten: unten.unwrap_or(f64::NEG_INFINITY),
                    oben,
                    breite,
                })
            }
            (Wertart::MitVorzeichen, None) | (Wertart::Positiv, _) => {
                let unten = unten.unwrap_or(0.0);
                (anker.is_finite() && anker > 0.0 && oben >= unten).then_some(Self::Log {
                    anker,
                    unten,
                    oben,
                })
            }
        }
    }

    /// Lage eines Werts auf der Bahn, ungekappt (0 links, 1 rechts); `None`, wenn er sich
    /// nicht abbilden lässt (etwa null auf einer logarithmischen Bahn).
    #[must_use]
    pub fn lage(self, wert: f64) -> Option<f64> {
        let t = match self {
            Self::Log { anker, .. } => (wert / anker).ln() / SPANNE.ln(),
            Self::Linear { anker, breite, .. } => (wert - anker) / (SPANNE_LINEAR * breite),
        };
        t.is_finite().then_some(0.5 + t / 2.0)
    }

    /// Stellung des Schiebers für einen Wert, zwischen 0 und [`STUFEN`].
    #[must_use]
    pub fn stellung(self, wert: f64) -> f64 {
        (self.lage(wert).unwrap_or(0.5).clamp(0.0, 1.0) * STUFEN).round()
    }

    /// Wert zu einer Stellung, im Bereich der Größe.
    #[must_use]
    pub fn wert(self, stellung: f64) -> f64 {
        let t = (stellung / STUFEN).clamp(0.0, 1.0) * 2.0 - 1.0;
        match self {
            Self::Log { anker, unten, oben } => (anker * SPANNE.powf(t)).clamp(unten, oben),
            Self::Linear {
                anker,
                unten,
                oben,
                breite,
            } => (anker + t * SPANNE_LINEAR * breite).clamp(unten, oben),
        }
    }
}

/// Auf vier geltende Stellen gerundet, damit das Wertfeld lesbar bleibt.
#[must_use]
pub fn gerundet(x: f64) -> f64 {
    format!("{x:.3e}").parse().unwrap_or(x)
}

/// Eine Zahl aus dem Wertfeld (Dezimalkomma erlaubt).
#[must_use]
pub fn zahl(text: &str) -> Option<f64> {
    protokoll::dezimalpunkt(text)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
}

/// Änderung gegen den Beginn der Geste, etwa `+26 %`; `None` ohne Bezug.
#[must_use]
pub fn aenderung(vorher: f64, jetzt: f64) -> Option<String> {
    if vorher == 0.0 || !vorher.is_finite() || !jetzt.is_finite() {
        return None;
    }
    let p = (jetzt / vorher - 1.0) * 100.0;
    Some(if p.abs() < 0.05 {
        "±0 %".to_owned()
    } else {
        format!(
            "{}{} %",
            if p < 0.0 { "−" } else { "+" },
            crate::format::kurz(p.abs())
        )
    })
}

/// Der Schieber unter dem Wertfeld einer bekannten Größe.
#[component]
pub fn Schieber(name: GroesseName, text: String, info: Option<GroesseInfo>) -> Element {
    let lage = Fragelage::hole();
    let mut anker = use_signal(|| None::<f64>);
    let Some(jetzt) = zahl(&text) else {
        return rsx! {};
    };
    let (bereich, wertart) = info
        .as_ref()
        .map_or((None, Wertart::Positiv), |i| (i.bereich, i.wertart));
    // Eine Größe mit Wertemenge rastet auf ihre erlaubten Werte.
    let menge = info.as_ref().map(|i| i.menge.clone()).unwrap_or_default();
    let Some(skala) = Skala::neu(bereich, wertart, anker().unwrap_or(jetzt)) else {
        return rsx! {};
    };
    let stellung = skala.stellung(jetzt);
    let mut bezug = lage.zustand().bezug;
    // Beginn einer Geste: Anker und die Werte der Gesuchten merken.
    let mut beginne = move || {
        if anker.peek().is_none() {
            anker.set(Some(jetzt));
            let werte = lage
                .gute()
                .map(|a| a.mit_zahl().map(|e| (e.gesucht.clone(), e.wert)).collect());
            bezug.set(werte);
        }
    };
    // Nächster Fallwechsel über diese Größe als Marke über dem Schieber (aus der letzten
    // gültigen Antwort; die Skala hält während der Geste ihren Anker).
    let fallmarke = lage
        .gute()
        .and_then(|a| super::faelle::marke(&a, &name, jetzt, |x| skala.lage(x)));
    rsx! {
        div { class: "schieber-bahn",
        if let Some((p, satz)) = fallmarke {
            span { class: "fallmarke", style: "left: {p * 100.0:.1}%", title: "{satz}" }
        }
        input {
            r#type: "range",
            class: "schieber",
            min: "0",
            max: "{STUFEN}",
            step: "1",
            value: "{stellung}",
            title: t!("Ziehen verschiebt den Wert; die Antwort läuft mit", "Dragging moves the value; the answer follows"),
            onmousedown: move |_| beginne(),
            onkeydown: move |_| beginne(),
            oninput: {
                let name = name.clone();
                move |e: Event<FormData>| {
                    beginne();
                    let Ok(s) = e.value().parse::<f64>() else { return; };
                    let Some(a) = *anker.peek() else { return; };
                    let Some(sk) = Skala::neu(bereich, wertart, a) else { return; };
                    let neu = format!("{}", gerundet(super::diskret::gerastet(&menge, sk.wert(s))));
                    let g = name.clone();
                    lage.aendere(move |st| st.setze_wert(&g, neu));
                }
            },
            onchange: move |_| {
                anker.set(None);
                bezug.set(None);
            },
        }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(unten: f64, oben: f64) -> Grenzen {
        Grenzen {
            unten: Some(unten),
            oben: Some(oben),
        }
    }

    #[test]
    fn log_skala_hin_und_zurueck() {
        let Some(s) = Skala::neu(None, Wertart::Positiv, 3.0) else {
            panic!("Skala fehlt");
        };
        assert!((s.stellung(3.0) - STUFEN / 2.0).abs() < 1e-9);
        assert!((s.wert(0.0) - 1.5).abs() < 1e-9);
        assert!((s.wert(STUFEN) - 6.0).abs() < 1e-9);
        assert!((s.wert(s.stellung(3.5)) / 3.5 - 1.0).abs() < 2e-3);
        let Some(b) = Skala::neu(Some(g(0.01, 4.0)), Wertart::Positiv, 3.0) else {
            panic!("Skala fehlt");
        };
        assert!((b.wert(STUFEN) - 4.0).abs() < 1e-9);
        assert!(Skala::neu(None, Wertart::Positiv, 0.0).is_none());
        // Ein Wert jenseits der Bahn liegt außerhalb 0 … 1 (die Fallmarke fällt dann weg).
        assert!(s.lage(30.0).is_some_and(|p| p > 1.0));
        assert_eq!(s.lage(0.0), None);
    }

    #[test]
    fn lineare_skala_mit_vorzeichen() {
        let Some(l) = Skala::neu(Some(g(-2.0, 2.0)), Wertart::MitVorzeichen, -0.3) else {
            panic!("Skala fehlt");
        };
        assert!((l.wert(STUFEN) - 0.1).abs() < 1e-9);
        assert!((l.wert(0.0) + 0.7).abs() < 1e-9);
        let offen = Some(Grenzen {
            unten: Some(0.0),
            oben: None,
        });
        let Some(null) = Skala::neu(offen, Wertart::MitVorzeichen, 0.0) else {
            panic!("Skala fehlt");
        };
        assert!((null.wert(STUFEN) - 0.1).abs() < 1e-9);
        assert!(null.wert(0.0).abs() < 1e-12);
    }

    #[test]
    fn runden_und_aenderung() {
        assert!((gerundet(51234.567) - 51230.0).abs() < 1e-9);
        assert_eq!(zahl("4,5"), Some(4.5));
        assert_eq!(zahl("x"), None);
        assert_eq!(aenderung(2.0, 2.0).as_deref(), Some("±0 %"));
        assert!(aenderung(2.0, 3.0).is_some_and(|t| t.starts_with('+')));
        assert_eq!(aenderung(0.0, 3.0), None);
    }
}
