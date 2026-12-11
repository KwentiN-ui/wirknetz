//! Erkunden: den Ort der Frage stufenlos verschieben. Der Punkt im Verlauf zieht die Größe
//! der x-Achse, Schieber an den Wertfeldern verstellen die übrigen bekannten Größen.
//!
//! Jede Verstellung ändert die Frage selbst: Wertfeld und Adresse. Während einer Geste
//! wird die Adresse höchstens alle [`TAKT_MS`] ersetzt; die Geste hinterlässt genau einen
//! Eintrag im Verlauf des Browsers. Gespeicherte Punkte und das Modell bleiben unberührt.
//! Ist der Stand beim Loslassen nicht lösbar, springt die Frage auf den letzten gültigen
//! Wert der Geste zurück; der Grund bleibt als Hinweis stehen.

use leptos::prelude::*;
use protokoll::{
    Antwort, Frage, FrageFehler, Grenzen, GroesseName, Rolle, VerlaufAntwort, Wertart,
};

/// Kürzester Abstand zweier Neuberechnungen während einer Geste.
pub(crate) const TAKT_MS: f64 = 100.0;

/// Stufen eines Schiebers.
pub(crate) const STUFEN: f64 = 1000.0;

/// Faktor, um den ein Schieber den Wert nach jeder Seite über die volle Breite verstellt.
pub(crate) const SPANNE: f64 = 2.0;

/// Anteil der Bereichsbreite, um den ein linearer Schieber (Größe mit Vorzeichen) den Wert
/// nach jeder Seite über die volle Breite verstellt.
pub(crate) const SPANNE_LINEAR: f64 = 0.1;

/// Pause, nach der eine Folge von Tastendrücken am Schieber als losgelassen gilt.
pub(crate) const TASTEN_PAUSE_MS: u64 = 600;

/// Eine Geste endete auf einem nicht lösbaren Stand.
#[derive(Debug, Clone)]
pub(crate) struct Gescheitert {
    /// Die verstellte Größe oder Auswahl mit dem Wert oder der Zeile, bei dem es scheiterte,
    /// etwa `n_R = 9` oder `Werkstoff = S460`.
    pub(crate) bei: String,
    /// Der Grund.
    pub(crate) fehler: FrageFehler,
    /// Letzter gültiger Stand, auf den die Frage zurücksprang (`Wert n_R = 2`,
    /// `Wahl Werkstoff: S235`); ohne ihn bleibt sie stehen.
    pub(crate) zurueck: Option<String>,
}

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
    /// Frage der letzten gültigen Antwort.
    pub(crate) gueltige_frage: StoredValue<Option<Frage>>,
    /// Jüngste eingetroffene Antwort: ihre Frage und, falls sie scheiterte, der Grund.
    pub(crate) eingetroffen: RwSignal<Option<(Frage, Option<FrageFehler>)>>,
    /// Ende der letzten Geste, bis seine Antwort eingetroffen ist.
    pub(crate) offen: StoredValue<Option<(GroesseName, f64)>>,
    /// Hinweis nach einer Geste, die auf einem nicht lösbaren Stand endete.
    pub(crate) gescheitert: RwSignal<Option<Gescheitert>>,
    /// Werte der Gesuchten beim Beginn der laufenden Geste; der Kopf zeigt die Änderung
    /// dagegen, bis kurz nach dem Loslassen.
    pub(crate) bezug: RwSignal<Option<Vec<(GroesseName, f64)>>>,
    /// Verläufe über x beim Beginn der laufenden Geste; die Ansicht „Verlauf über x“ zeigt
    /// sie blass hinter den neuen, bis losgelassen wird.
    pub(crate) lauf_bezug: RwSignal<Option<Vec<protokoll::Laufbild>>>,
    /// Nummer der jüngsten Geste und ob sie läuft; das verzögerte Löschen des Bezugs trifft
    /// so keine neue Geste.
    bezug_nr: StoredValue<(u32, bool)>,
}

/// Wie lange die Änderung im Kopf nach dem Loslassen stehen bleibt.
const BEZUG_NACHLAUF_MS: u64 = 2500;

impl Erkunden {
    pub(crate) fn neu() -> Self {
        Self {
            verstellen: RwSignal::new(None),
            aktiv: RwSignal::new(false),
            blass: RwSignal::new(None),
            letzter_verlauf: RwSignal::new(None),
            letzte_antwort: RwSignal::new(None),
            zug: crate::verlauf::Zug::neu(),
            gueltige_frage: StoredValue::new(None),
            eingetroffen: RwSignal::new(None),
            offen: StoredValue::new(None),
            gescheitert: RwSignal::new(None),
            bezug: RwSignal::new(None),
            lauf_bezug: RwSignal::new(None),
            bezug_nr: StoredValue::new((0, false)),
        }
    }

    /// Setzt einen Schritt ab. Ob der Wert zur Größe passt (positiv oder im Bereich), prüft
    /// der Server; Skala und Kurve liefern nur passende.
    pub(crate) fn schritt(self, groesse: GroesseName, wert: f64, ende: bool) {
        if wert.is_finite() {
            self.merke_bezug(ende);
            self.verstellen.set(Some(Verstellung {
                groesse,
                wert: gerundet(wert),
                ende,
            }));
        }
    }
}

impl Erkunden {
    /// Beginn einer Geste: Werte der Gesuchten merken. Ende: kurz danach vergessen.
    fn merke_bezug(self, ende: bool) {
        let (nr, in_geste) = self.bezug_nr.get_value();
        if !in_geste {
            let werte: Vec<(GroesseName, f64)> = self.letzte_antwort.with_untracked(|a| {
                a.iter()
                    .flat_map(Antwort::mit_zahl)
                    .map(|e| (e.gesucht.clone(), e.wert))
                    .collect()
            });
            self.bezug.set(Some(werte));
            let laeufe = self
                .letzte_antwort
                .with_untracked(|a| a.as_ref().map(|a| a.laeufe.clone()))
                .filter(|l| !l.is_empty());
            self.lauf_bezug.set(laeufe);
        }
        let nr = if in_geste { nr } else { nr.wrapping_add(1) };
        self.bezug_nr.set_value((nr, !ende));
        if ende {
            self.lauf_bezug.set(None);
            let bezug = self.bezug;
            let zaehler = self.bezug_nr;
            set_timeout(
                move || {
                    if zaehler.try_get_value() == Some((nr, false)) {
                        let _ = bezug.try_set(None);
                    }
                },
                std::time::Duration::from_millis(BEZUG_NACHLAUF_MS),
            );
        }
    }

    /// Änderung einer Gesuchten gegen den Beginn der Geste, etwa `+26 %`; ohne Geste `None`.
    pub(crate) fn aenderung(self, groesse: &GroesseName, jetzt: f64) -> Option<String> {
        let vorher = self.bezug.with(|b| {
            b.as_ref()?
                .iter()
                .find(|(n, _)| n == groesse)
                .map(|(_, w)| *w)
        })?;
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

/// Wert einer bekannten Größe in der Frage.
#[must_use]
pub(crate) fn bekannter_wert(frage: &Frage, groesse: &GroesseName) -> Option<f64> {
    frage
        .groessen
        .iter()
        .find(|e| &e.groesse == groesse)
        .and_then(|e| match &e.rolle {
            Rolle::Bekannt(w) => w.trim().parse().ok(),
            Rolle::Gesucht | Rolle::Frei => None,
        })
}

/// `true`, wenn zwei Werte bis auf Rundung gleich sind.
#[must_use]
pub(crate) fn gleich(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

/// Skala eines Schiebers, relativ zum Wert beim Beginn der Geste: der Anker steht in der
/// Mitte. Für eine positive Größe logarithmisch, die Enden sind Anker durch und mal
/// [`SPANNE`]; für eine Größe mit Vorzeichen linear, die Enden liegen [`SPANNE_LINEAR`] mal
/// einer Breite neben dem Anker: der Bereichsbreite, bei einem zu einer Seite offenen Bereich
/// (`0..`) dem Betrag des Ankers, mindestens der Maßbreite ([`Grenzen::massbreite`]). Werte
/// außerhalb des Bereichs werden auf ihn begrenzt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Skala {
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
    #[must_use]
    pub(crate) fn neu(bereich: Option<Grenzen>, wertart: Wertart, anker: f64) -> Option<Self> {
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

    /// Stellung des Schiebers für einen Wert, zwischen 0 und [`STUFEN`].
    #[must_use]
    pub(crate) fn stellung(self, wert: f64) -> f64 {
        let t = match self {
            Self::Log { anker, .. } => (wert / anker).ln() / SPANNE.ln(),
            Self::Linear { anker, breite, .. } => (wert - anker) / (SPANNE_LINEAR * breite),
        };
        ((0.5 + t / 2.0).clamp(0.0, 1.0) * STUFEN).round()
    }

    /// Wert zu einer Stellung, im Bereich der Größe.
    #[must_use]
    pub(crate) fn wert(self, stellung: f64) -> f64 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skala_hin_und_zurueck() {
        let s = Skala::neu(None, Wertart::Positiv, 3.0).unwrap();
        assert!((s.stellung(3.0) - STUFEN / 2.0).abs() < 1e-9);
        assert!((s.wert(STUFEN / 2.0) - 3.0).abs() < 1e-9);
        assert!((s.wert(0.0) - 1.5).abs() < 1e-9);
        assert!((s.wert(STUFEN) - 6.0).abs() < 1e-9);
        assert!((s.wert(s.stellung(3.5)) / 3.5 - 1.0).abs() < 2e-3);
        let b = Skala::neu(
            Some(Grenzen {
                unten: Some(0.01),
                oben: Some(4.0),
            }),
            Wertart::Positiv,
            3.0,
        )
        .unwrap();
        assert!((b.wert(STUFEN) - 4.0).abs() < 1e-9);
        assert!(Skala::neu(None, Wertart::Positiv, 0.0).is_none());
        // Mit Vorzeichen linear: ±10 % der Bereichsbreite, null als Anker erlaubt.
        let l = Skala::neu(
            Some(Grenzen {
                unten: Some(-2.0),
                oben: Some(2.0),
            }),
            Wertart::MitVorzeichen,
            -0.3,
        )
        .unwrap();
        assert!((l.wert(STUFEN) - 0.1).abs() < 1e-9);
        assert!((l.wert(0.0) + 0.7).abs() < 1e-9);
        assert!((l.stellung(-0.3) - STUFEN / 2.0).abs() < 1e-9);
        let null = Skala::neu(
            Some(Grenzen {
                unten: Some(-2.0),
                oben: Some(2.0),
            }),
            Wertart::MitVorzeichen,
            0.0,
        )
        .unwrap();
        assert!((null.wert(STUFEN) - 0.4).abs() < 1e-9);
        let rand = Skala::neu(
            Some(Grenzen {
                unten: Some(-2.0),
                oben: Some(2.0),
            }),
            Wertart::MitVorzeichen,
            1.9,
        )
        .unwrap();
        assert!((rand.wert(STUFEN) - 2.0).abs() < 1e-9);
        // Nach oben offen (`0..`): bei 0 ±10 % der Maßbreite 1, nie unter null; bei 20 ±10 %
        // des Ankers.
        let ab_null = Some(Grenzen {
            unten: Some(0.0),
            oben: None,
        });
        let null = Skala::neu(ab_null, Wertart::MitVorzeichen, 0.0).unwrap();
        assert!((null.wert(STUFEN) - 0.1).abs() < 1e-9);
        assert!(null.wert(0.0).abs() < 1e-12);
        let zwanzig = Skala::neu(ab_null, Wertart::MitVorzeichen, 20.0).unwrap();
        assert!((zwanzig.wert(STUFEN) - 22.0).abs() < 1e-9);
        assert!((zwanzig.wert(0.0) - 18.0).abs() < 1e-9);
        assert!((gerundet(51234.567) - 51230.0).abs() < 1e-9);
    }
}
