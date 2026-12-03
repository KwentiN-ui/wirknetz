//! Herkunft von Größen und Blöcken aus Teilen und der Baum der Teile eines Modells.
//!
//! Der Browser zerlegt keinen Namen am Punkt: Pfad und Name im Baustein kommen getrennt
//! vom Server.

use serde::{Deserialize, Serialize};

use crate::kennung::{GroesseName, TeilName, TeilPfad};

/// Trennzeichen zwischen den Teilen eines Pfads.
pub const PFAD_TRENNER: char = '.';

/// Schlüssel der aufgeklappten Teile des Blockbilds in der Adresse (`offen=s1`, mehrfach).
pub const OFFEN_SCHLUESSEL: &str = "offen";

/// Woher eine Größe oder ein Block stammt.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Herkunft {
    /// Teile von außen nach innen; leer direkt im Modell.
    pub pfad: Vec<TeilName>,
    /// Name im Baustein, direkt im Modell der Name selbst.
    pub name: String,
}

impl Herkunft {
    /// Herkunft eines Eintrags direkt im Modell.
    #[must_use]
    pub fn direkt(name: impl Into<String>) -> Self {
        Self {
            pfad: Vec::new(),
            name: name.into(),
        }
    }

    /// Das innerste Teil als Pfad, `None` direkt im Modell.
    #[must_use]
    pub fn teil(&self) -> Option<TeilPfad> {
        (!self.pfad.is_empty()).then(|| pfad_aus(&self.pfad))
    }
}

/// Pfad aus den Namen der Teile von außen nach innen.
#[must_use]
pub fn pfad_aus(namen: &[TeilName]) -> TeilPfad {
    let mut text = String::new();
    for (i, n) in namen.iter().enumerate() {
        if i > 0 {
            text.push(PFAD_TRENNER);
        }
        text.push_str(n.als_str());
    }
    TeilPfad::neu(text)
}

/// Eine gleichgesetzte Größe eines Teils: ihr Name im Baustein und die Größe außerhalb.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gleichsetzung {
    /// Name im Baustein, etwa `alpha`.
    pub innen: String,
    /// Die Größe außerhalb, die sie ist.
    pub aussen: GroesseName,
}

/// Ein Teil im Baum der Teile eines Modells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeilInfo {
    /// Pfad von außen bis einschließlich dieses Teils.
    pub pfad: TeilPfad,
    /// Name im Sichtbereich.
    pub name: TeilName,
    /// Name des Bausteins.
    pub baustein: String,
    /// Zahl der Größen, die das Teil selbst anlegt (ohne Kinder und gleichgesetzte).
    pub groessen: usize,
    /// Zahl der Blöcke des Teils selbst.
    pub bloecke: usize,
    /// Gleichgesetzte Größen.
    pub gleichgesetzt: Vec<Gleichsetzung>,
    /// Teile in diesem Teil, in der Reihenfolge der Datei.
    pub kinder: Vec<TeilInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pfad_aus_namen() {
        let h = Herkunft {
            pfad: vec![TeilName::neu("p"), TeilName::neu("s1")],
            name: "sigH1".to_owned(),
        };
        assert_eq!(h.teil(), Some(TeilPfad::neu("p.s1")));
        assert_eq!(Herkunft::direkt("n2").teil(), None);
    }
}
