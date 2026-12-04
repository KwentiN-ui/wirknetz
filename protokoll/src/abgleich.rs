//! Datenreihen und Abgleich: Anfrage und Ergebnis auf der Leitung.
//!
//! Das Ergebnis ist ein Vorschlag (Regel 6): Je freier Größe stehen Wert und Halt, dazu die
//! Freiheiten, also die Kombinationen, die die Daten festlegen oder offen lassen.

use serde::{Deserialize, Serialize};

use crate::antwort::{GroesseInfo, Liste, Verzeichnis};
use crate::frage::Frage;
use crate::kennung::{GroesseName, ModellName, ReiheName};

/// Ein Wert einer Datenreihe mit seiner wirksamen Unschärfe (eigene, sonst die der Spalte).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Zelle {
    /// Der Wert.
    pub wert: f64,
    /// Absolute halbe Breite, `None` ohne Angabe.
    pub unschaerfe: Option<f64>,
}

/// Eine Datenreihe: Spalten und die ersten Zeilen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Datenreihe {
    /// Name.
    pub name: ReiheName,
    /// Die Spalten, Größen des Modells.
    pub spalten: Vec<GroesseInfo>,
    /// Zeilen mit je einer Zelle pro Spalte, höchstens [`crate::HOECHSTENS`].
    pub zeilen: Liste<Vec<Zelle>>,
}

/// Eine Größe der Art "unsicher", als freie Größe vorgeschlagen, mit einem Startwert:
/// Mitte ihres Bereichs (geometrisch), ohne Bereich 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartVorschlag {
    /// Die Größe.
    pub groesse: GroesseInfo,
    /// Vorgeschlagener Startwert.
    pub start: f64,
}

/// Rolle einer Spalte im Abgleich.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SpaltenRolle {
    /// Wird je Zeile als bekannt gesetzt.
    Eingestellt,
    /// Wird mit dem Modell verglichen.
    Gemessen,
}

const REIHE: &str = "reihe";
const EINGESTELLT: &str = "eingestellt";
const GEMESSEN: &str = "gemessen";
const FEST: &str = "fest";
const FREI: &str = "frei";

/// Anfrage eines Abgleichs. Zahlen als Text, wie eingegeben.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbgleichAnfrage {
    /// Das Modell.
    pub modell: ModellName,
    /// Die Datenreihe, `None` solange keine gewählt ist.
    pub reihe: Option<ReiheName>,
    /// Rolle je Spalte.
    pub rollen: Vec<(GroesseName, SpaltenRolle)>,
    /// Feste Größen mit Wert.
    pub fest: Vec<(GroesseName, String)>,
    /// Freie Größen mit Startwert.
    pub frei: Vec<(GroesseName, String)>,
}

impl AbgleichAnfrage {
    /// Leere Anfrage an ein Modell.
    #[must_use]
    pub fn leer(modell: ModellName) -> Self {
        Self {
            modell,
            reihe: None,
            rollen: Vec::new(),
            fest: Vec::new(),
            frei: Vec::new(),
        }
    }

    /// `true`, wenn eine Reihe gewählt und eine Größe frei ist; erst dann wird gerechnet.
    #[must_use]
    pub fn kann_rechnen(&self) -> bool {
        self.reihe.is_some() && !self.frei.is_empty()
    }

    /// Die Anfrage als Schlüssel-Wert-Paare für den Abfrageteil der Adresse, ohne Modell.
    #[must_use]
    pub fn als_abfrage(&self) -> Vec<(&'static str, String)> {
        let mut paare: Vec<(&'static str, String)> = Vec::new();
        if let Some(reihe) = &self.reihe {
            paare.push((REIHE, reihe.to_string()));
        }
        paare.extend(self.rollen.iter().map(|(g, r)| match r {
            SpaltenRolle::Eingestellt => (EINGESTELLT, g.to_string()),
            SpaltenRolle::Gemessen => (GEMESSEN, g.to_string()),
        }));
        paare.extend(self.fest.iter().map(|(g, w)| (FEST, format!("{g}:{w}"))));
        paare.extend(self.frei.iter().map(|(g, w)| (FREI, format!("{g}:{w}"))));
        paare
    }

    /// Liest die Anfrage aus den Paaren des Abfrageteils. Unbekannte Schlüssel werden
    /// übergangen; ob die Namen im Modell stehen, prüft der Server.
    #[must_use]
    pub fn aus_abfrage<'a>(
        modell: ModellName,
        paare: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        let mut anfrage = Self::leer(modell);
        let mit_wert = |wert: &str| {
            let (name, zahl) = wert.split_once(':').unwrap_or((wert, ""));
            (GroesseName::neu(name), zahl.to_owned())
        };
        for (schluessel, wert) in paare {
            match schluessel {
                REIHE => anfrage.reihe = Some(ReiheName::neu(wert)),
                EINGESTELLT => anfrage
                    .rollen
                    .push((GroesseName::neu(wert), SpaltenRolle::Eingestellt)),
                GEMESSEN => anfrage
                    .rollen
                    .push((GroesseName::neu(wert), SpaltenRolle::Gemessen)),
                FEST => anfrage.fest.push(mit_wert(wert)),
                FREI => anfrage.frei.push(mit_wert(wert)),
                _ => {}
            }
        }
        anfrage
    }
}

/// Rand eines Bereichs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rand {
    /// Untere Grenze.
    Unten,
    /// Obere Grenze.
    Oben,
}

/// Wie fest die Daten eine freie Größe halten.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Halt {
    /// Standardabweichung in `ln` unter 0,3.
    Fest {
        /// Standardabweichung in `ln`.
        sigma_ln: f64,
    },
    /// Standardabweichung in `ln` von 0,3 oder mehr.
    Schwach {
        /// Standardabweichung in `ln`.
        sigma_ln: f64,
    },
    /// Die Daten legen die Größe nicht fest.
    Unbestimmt,
    /// Festgelegt, aber ohne schätzbare Streuung (keine Unschärfen, zu wenige Messwerte).
    OhneStreuung,
    /// Der Abgleich endet am Rand ihres Bereichs.
    AmRand {
        /// Welcher Rand.
        rand: Rand,
    },
}

/// Ergebnis einer freien Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FreiesErgebnis {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Angegebener Startwert.
    pub start: f64,
    /// Abgeglichener Wert (Vorschlag).
    pub wert: f64,
    /// Halt durch die Daten.
    pub halt: Halt,
}

/// Ob die Daten eine Kombination der freien Größen festlegen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Festlegung {
    /// Festgelegt.
    Bestimmt {
        /// Standardabweichung in `ln` entlang der Kombination.
        sigma_ln: f64,
    },
    /// Nicht festgelegt, am Start geblieben.
    Unbestimmt,
    /// Festgelegt, Streuung nicht schätzbar.
    OhneStreuung,
}

/// Eine Kombination der freien Größen in `ln` (Eigenrichtung).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Freiheit {
    /// Anteile je freier Größe, ein Einheitsvektor; der betragsgrößte ist positiv.
    pub anteile: Vec<(GroesseName, f64)>,
    /// Festlegung.
    pub festlegung: Festlegung,
}

/// Lage eines Modellwerts zur Unschärfe seiner Messung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Stand {
    /// Innerhalb der Unschärfe.
    Innerhalb,
    /// Außerhalb der Unschärfe.
    Ausserhalb,
    /// Die Messung hat keine Unschärfe.
    OhneUnschaerfe,
}

/// Vergleich eines Messwerts mit dem Modell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vergleich {
    /// Zeile der Reihe, ab 1.
    pub zeile: usize,
    /// Die gemessene Größe.
    pub groesse: GroesseName,
    /// Messwert.
    pub messung: f64,
    /// Wert des Modells.
    pub modell: f64,
    /// `Modell / Messung - 1`.
    pub abweichung: f64,
    /// Lage zur Unschärfe.
    pub stand: Stand,
}

/// Ein Punkt im Bild Messung gegen Modell.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Kurvenpunkt {
    /// Wert der eingestellten Größe.
    pub x: f64,
    /// Messwert.
    pub messung: f64,
    /// Unschärfe der Messung.
    pub unschaerfe: Option<f64>,
    /// Wert des Modells.
    pub modell: f64,
}

/// Bild einer gemessenen Spalte über der ersten eingestellten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kurve {
    /// Größe auf der waagerechten Achse; `None` ohne eingestellte Spalte, dann die Zeile.
    pub x: Option<GroesseName>,
    /// Größe auf der senkrechten Achse.
    pub y: GroesseName,
    /// Höchstens [`crate::GRENZE_BILD`] Punkte, nach `x` geordnet, gleichmäßig ausgedünnt.
    pub punkte: Vec<Kurvenpunkt>,
    /// Zahl aller Punkte.
    pub gesamt: usize,
}

/// Eine Größe außerhalb der freien, deren Bereich den Abgleich aufgehalten hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Begrenzung {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Der Rand.
    pub rand: Rand,
}

/// Ergebnis eines Abgleichs, ein Vorschlag mit seinen Freiheiten.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbgleichAntwort {
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Je freier Größe Start, Wert und Halt.
    pub freie: Vec<FreiesErgebnis>,
    /// Kombinationen der freien Größen, am festesten zuerst.
    pub freiheiten: Vec<Freiheit>,
    /// Je Zeile und gemessener Spalte, zeilenweise.
    pub vergleiche: Liste<Vergleich>,
    /// Je gemessener Spalte ein Bild über der ersten eingestellten.
    pub kurven: Vec<Kurve>,
    /// Wurzel des mittleren quadratischen Rests in `ln`.
    pub rms_ln: f64,
    /// Summe der normierten Restquadrate.
    pub summe_normiert: f64,
    /// Zahl der Auswertungen der ganzen Reihe.
    pub auswertungen: usize,
    /// `true`, wenn die Messungen Unschärfen haben.
    pub gewichtet: bool,
    /// Bereiche anderer Größen, die den Abgleich aufgehalten haben.
    pub begrenzt_durch: Vec<Begrenzung>,
    /// Eingestellte Spalten, die auf keine gemessene wirken; ihre Werte gehen nicht ein.
    pub wirkungslos: Vec<GroesseName>,
    /// Die Frage mit den abgeglichenen Werten: feste und freie Größen bekannt, die erste
    /// eingestellte Spalte mit dem Wert der letzten Zeile, die gemessenen gesucht.
    pub als_frage: Frage,
    /// Angaben zu allen genannten Größen.
    pub verzeichnis: Verzeichnis,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_hin_und_zurueck() {
        let anfrage = AbgleichAnfrage {
            modell: ModellName::neu("m"),
            reihe: Some(ReiheName::neu("Feld")),
            rollen: vec![
                (GroesseName::neu("last"), SpaltenRolle::Eingestellt),
                (GroesseName::neu("U"), SpaltenRolle::Gemessen),
            ],
            fest: vec![(GroesseName::neu("L"), "0.2".to_owned())],
            frei: vec![(GroesseName::neu("E"), "3e9".to_owned())],
        };
        let paare = anfrage.als_abfrage();
        let zurueck = AbgleichAnfrage::aus_abfrage(
            ModellName::neu("m"),
            paare.iter().map(|(k, v)| (*k, v.as_str())),
        );
        assert_eq!(zurueck, anfrage);
    }
}
