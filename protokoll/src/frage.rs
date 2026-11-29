//! Anfragen des Browsers.

use serde::{Deserialize, Serialize};

use crate::antwort::Art;
use crate::kennung::{BlockName, GroesseName, ModellName, PunktName};

/// Rolle einer Größe in einer Frage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rolle {
    /// Bekannt mit diesem Wert, als Text so wie eingegeben (etwa `50e3`).
    Bekannt(String),
    /// Gesucht.
    Gesucht,
    /// Gewählt, aber weder bekannt noch gesucht; geht nicht in die Frage ein.
    Frei,
}

/// Eine Größe der Frage mit ihrer Rolle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eintrag {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Ihre Rolle.
    pub rolle: Rolle,
}

/// Eine Frage an ein Modell, Frageart "Verhalten".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frage {
    /// Das Modell.
    pub modell: ModellName,
    /// Gewählte Größen mit Rolle, in der Reihenfolge der Tabelle.
    pub groessen: Vec<Eintrag>,
    /// Ungleichungs-Blöcke, die als Nachweise ausgewertet werden.
    pub nachweise: Vec<BlockName>,
    /// Punkt, dessen Werte als Startwerte der Unbekannten dienen.
    pub start: Option<PunktName>,
}

/// Schlüssel im Abfrageteil der Adresse.
const BEKANNT: &str = "bekannt";
const GESUCHT: &str = "gesucht";
const FREI: &str = "frei";
const NACHWEIS: &str = "nachweis";
const START: &str = "start";

impl Frage {
    /// Leere Frage an ein Modell.
    #[must_use]
    pub fn leer(modell: ModellName) -> Self {
        Self {
            modell,
            groessen: Vec::new(),
            nachweise: Vec::new(),
            start: None,
        }
    }

    /// `true`, wenn die Frage etwas sucht und damit gestellt werden kann: eine gesuchte
    /// Größe oder ein Nachweis.
    #[must_use]
    pub fn sucht_etwas(&self) -> bool {
        !self.nachweise.is_empty()
            || self.groessen.iter().any(|e| match e.rolle {
                Rolle::Gesucht => true,
                Rolle::Bekannt(_) | Rolle::Frei => false,
            })
    }

    /// Die Frage als Schlüssel-Wert-Paare für den Abfrageteil der Adresse, ohne Modell
    /// (das steht im Pfad). Bekannte Größen als `bekannt=S:50e3`.
    #[must_use]
    pub fn als_abfrage(&self) -> Vec<(&'static str, String)> {
        let mut paare: Vec<(&'static str, String)> = self
            .groessen
            .iter()
            .map(|e| match &e.rolle {
                Rolle::Bekannt(wert) => (BEKANNT, format!("{}:{wert}", e.groesse)),
                Rolle::Gesucht => (GESUCHT, e.groesse.to_string()),
                Rolle::Frei => (FREI, e.groesse.to_string()),
            })
            .collect();
        paare.extend(self.nachweise.iter().map(|b| (NACHWEIS, b.to_string())));
        if let Some(start) = &self.start {
            paare.push((START, start.to_string()));
        }
        paare
    }

    /// Liest die Frage aus den Paaren des Abfrageteils. Unbekannte Schlüssel werden
    /// übergangen; ob die Namen im Modell stehen, prüft der Server.
    #[must_use]
    pub fn aus_abfrage<'a>(
        modell: ModellName,
        paare: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        let mut frage = Self::leer(modell);
        for (schluessel, wert) in paare {
            let eintrag = |rolle| Eintrag {
                groesse: GroesseName::neu(wert),
                rolle,
            };
            match schluessel {
                BEKANNT => {
                    let (name, zahl) = wert.split_once(':').unwrap_or((wert, ""));
                    frage.groessen.push(Eintrag {
                        groesse: GroesseName::neu(name),
                        rolle: Rolle::Bekannt(zahl.to_owned()),
                    });
                }
                GESUCHT => frage.groessen.push(eintrag(Rolle::Gesucht)),
                FREI => frage.groessen.push(eintrag(Rolle::Frei)),
                NACHWEIS => frage.nachweise.push(BlockName::neu(wert)),
                START => frage.start = Some(PunktName::neu(wert)),
                _ => {}
            }
        }
        frage
    }
}

/// Suche nach Größen oder Nachweis-Blöcken eines Modells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuchAnfrage {
    /// Das Modell.
    pub modell: ModellName,
    /// Suchtext; Groß- und Kleinschreibung zählt nicht.
    pub text: String,
    /// Nur Größen dieser Art; bei der Suche nach Blöcken ohne Bedeutung.
    pub art: Option<Art>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_hin_und_zurueck() {
        let frage = Frage {
            modell: ModellName::neu("messgeraet"),
            groessen: vec![
                Eintrag {
                    groesse: GroesseName::neu("S"),
                    rolle: Rolle::Bekannt("50e3".into()),
                },
                Eintrag {
                    groesse: GroesseName::neu("eps"),
                    rolle: Rolle::Gesucht,
                },
                Eintrag {
                    groesse: GroesseName::neu("m"),
                    rolle: Rolle::Frei,
                },
            ],
            nachweise: vec![BlockName::neu("Spannungs nachweis, 1")],
            start: Some(PunktName::neu("Bezug")),
        };
        let paare = frage.als_abfrage();
        let zurueck = Frage::aus_abfrage(
            ModellName::neu("messgeraet"),
            paare.iter().map(|(k, v)| (*k, v.as_str())),
        );
        assert_eq!(zurueck, frage);
    }
}
