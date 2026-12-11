//! Verläufe über einer Laufgröße (Scheibe 7): gelöste Felder einer Frage als Kurven über `x`
//! oder `t`, mit Kennzahlen, Nachweisen über alle Stellen und den Bedingungen an Stellen.
//!
//! In der Oberfläche heißt das „Verlauf über x“ (bzw. über `t`), zur Unterscheidung vom
//! „Verlauf“ einer gesuchten Größe über einer bekannten ([`crate::VerlaufAntwort`]).

use serde::{Deserialize, Serialize};

use crate::{Blockkennung, GroesseName};

/// Alle Verläufe einer Laufgröße, die die Frage gelöst hat, auf gemeinsamen Stützstellen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufbild {
    /// Die Laufgröße (`x`, `t`); Einheit und Beschreibung im Verzeichnis.
    pub lauf: GroesseName,
    /// Stützstellen in der Einheit der Laufgröße, aufsteigend. An Bruchstellen steht dieselbe
    /// Stelle zweimal (links, rechts), damit Sprünge senkrecht gezeichnet werden.
    pub x: Vec<f64>,
    /// Je Verlauf der Laufgröße eine Kurve, zuerst die gesuchten in der Reihenfolge der
    /// Frage, dann die übrigen in der Reihenfolge des Modells.
    pub kurven: Vec<Laufkurve>,
    /// Kennzahlen aus den Verläufen (`f = max(abs(w))`, `first`, `jump`).
    pub marken: Vec<Laufmarke>,
    /// Nachweise für alle Stellen (`abs(M)/W <= sig_zul`) als Auslastung über der Laufgröße.
    pub nachweise: Vec<Laufnachweis>,
    /// Bedingungen an einzelnen Stellen (`w(0) = 0`): welche Größe wo festliegt.
    pub bedingungen: Vec<Laufbedingung>,
    /// Innere Bruchstellen (Sprünge, Stellen aus `w(a)`), aufsteigend, ohne die Enden.
    pub bruchstellen: Vec<f64>,
}

impl Laufbild {
    /// Untere und obere Grenze des Bereichs.
    #[must_use]
    pub fn bereich(&self) -> Option<(f64, f64)> {
        Some((*self.x.first()?, *self.x.last()?))
    }

    /// Die Kurve eines Verlaufs.
    #[must_use]
    pub fn kurve(&self, feld: &GroesseName) -> Option<&Laufkurve> {
        self.kurven.iter().find(|k| &k.feld == feld)
    }
}

/// Ein Verlauf als Kurve: Werte an den Stützstellen des [`Laufbild`]s.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufkurve {
    /// Der Verlauf (`w`); Einheit und Beschreibung im Verzeichnis.
    pub feld: GroesseName,
    /// `true`, wenn die Frage ihn sucht (`find w`).
    pub gesucht: bool,
    /// Stufe in der Kette der Ableitungen (`der(w) = phi`, `der(phi) = M/(E*I)`): 0 für
    /// einen Verlauf, der selbst nicht Ableitung eines anderen ist, sonst eins mehr als
    /// der abgeleitete. `None`, wenn die Feldblöcke keine Kette ergeben. Die Oberfläche
    /// ordnet danach und zeichnet Bedingungen der Stufen 0 und 1 als Lagerzeichen.
    pub stufe: Option<u8>,
    /// Werte in der Einheit des Verlaufs, so viele wie Stützstellen.
    pub werte: Vec<f64>,
}

impl Laufkurve {
    /// Der Wert mit dem größten Betrag und seine Stelle (Index der Stützstelle).
    #[must_use]
    pub fn groesster_betrag(&self) -> Option<(usize, f64)> {
        self.werte
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, w)| w.is_finite())
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
    }
}

/// Art einer Kennzahl aus einem Verlauf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Markenart {
    /// `max(…)`: größter Wert.
    Groesster,
    /// `min(…)`: kleinster Wert.
    Kleinster,
    /// `argmax(…)`: Ort des größten Werts.
    OrtGroesster,
    /// `argmin(…)`: Ort des kleinsten Werts.
    OrtKleinster,
    /// `first(…)`: erste Stelle, an der eine Bedingung gilt.
    Erste,
    /// `jump(V, a)`: Sprung an einer inneren Stelle.
    Sprung,
}

/// Eine Kennzahl auf einer Kurve: der Block, der sie festlegt, ihre Stelle und, wenn sie
/// eine Größe des Modells ist, deren Wert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufmarke {
    /// Der Block mit der Kennzahl (`Größte Durchbiegung`).
    pub block: Blockkennung,
    /// Die Art.
    pub art: Markenart,
    /// Der Verlauf, auf dem die Marke sitzt; `None`, wenn der Ausdruck mehrere mischt.
    pub feld: Option<GroesseName>,
    /// Die Stelle in der Einheit der Laufgröße.
    pub stelle: f64,
    /// Die Größe, die die Kennzahl trägt (`f` in `f = max(abs(w))`), mit ihrem Wert in ihrer
    /// Einheit; `None`, wenn die Kennzahl in einer längeren Formel steht.
    pub groesse: Option<(GroesseName, f64)>,
}

/// Wie ein Nachweis über alle Stellen bewertet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Laufbewertung {
    /// Auslastung `links / rechts`; erfüllt bis 1.
    Auslastung,
    /// Abstand `rechts - links` in der Einheit der Seiten (SI); erfüllt ab 0.
    Abstand,
}

/// Ein Nachweis für alle Stellen als Kurve über der Laufgröße.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufnachweis {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Auslastung oder Abstand.
    pub bewertung: Laufbewertung,
    /// Bewertung je Stützstelle (`NaN`, wo nicht auswertbar).
    pub werte: Vec<f64>,
    /// Die ungünstigste Stelle aus dem Kern, in der Einheit der Laufgröße.
    pub stelle: Option<f64>,
}

/// Eine Bedingung an einer Stelle (`w(0) = 0`, `der(w)(L) = 0`): legt einen Verlauf oder
/// seine Ableitung dort fest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufbedingung {
    /// Der Block.
    pub block: Blockkennung,
    /// Der festgelegte Verlauf.
    pub feld: GroesseName,
    /// Ordnung der Ableitung (0: der Wert selbst).
    pub ordnung: u8,
    /// Die Stelle in der Einheit der Laufgröße.
    pub stelle: f64,
}
