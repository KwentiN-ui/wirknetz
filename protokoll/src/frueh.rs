//! Frühe Auslegung: wie genau eine Antwort gilt. Eine Antwort ist nie genauer als ihr
//! schwächster Block, und das steht auf der Leitung, nicht erst in der Oberfläche.

use serde::{Deserialize, Serialize};

use crate::antwort::{BlockForm, Ergebnis, Liste};
use crate::kennung::{Blockkennung, GroesseName};

/// Wie genau ein Block einen Zusammenhang kennt, vom schwächsten zum stärksten Wissen. Die
/// Reihenfolge der Varianten ist die Ordnung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Wissensform {
    /// Die Größen hängen zusammen, mehr ist nicht bekannt (`depends`).
    Abhaengigkeit,
    /// Bekannt ist, welche Größen gleich- und welche gegenläufig wirken (`balance`).
    Richtung,
    /// Bekannt sind die Exponenten eines Potenzgesetzes um einen Bezug (`scaling`).
    Staerke,
    /// Der volle Verlauf: Gleichung, Ungleichung, Fallblock oder Kennlinie.
    Verlauf,
}

impl Wissensform {
    /// Name der Form, wie ihn die Oberfläche zeigt.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Abhaengigkeit => "Abhängigkeit",
            Self::Richtung => "Waage",
            Self::Staerke => "Stärke",
            Self::Verlauf => "Verlauf",
        }
    }
}

impl BlockForm {
    /// Die Wissensform dieser Blockform.
    #[must_use]
    pub fn wissensform(self) -> Wissensform {
        match self {
            Self::Abhaengigkeit => Wissensform::Abhaengigkeit,
            Self::Waage => Wissensform::Richtung,
            Self::Staerke => Wissensform::Staerke,
            Self::Gleichung
            | Self::Ungleichung
            | Self::Fallblock
            | Self::Kennlinie
            | Self::Katalog => Wissensform::Verlauf,
        }
    }
}

/// Wie genau ein Wert gilt: die schwächste Wissensform der Blöcke, von denen er abhängt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kennzeichnung {
    /// Die schwächste Wissensform auf dem Weg; mit Zahl Stärke oder Verlauf.
    pub form: Wissensform,
    /// Die Blöcke dieser Form auf dem Weg, in Lösungsreihenfolge; leer bei Verlauf.
    pub bloecke: Vec<Blockkennung>,
}

impl Kennzeichnung {
    /// Ein Wert, der nur aus vollen Verläufen folgt.
    #[must_use]
    pub fn verlauf() -> Self {
        Self {
            form: Wissensform::Verlauf,
            bloecke: Vec::new(),
        }
    }

    /// `true`, wenn der Wert eine Näherung um den Bezug der Frage ist.
    #[must_use]
    pub fn ist_naeherung(&self) -> bool {
        self.form < Wissensform::Verlauf
    }
}

/// Richtung, in die eine gesuchte Größe einer bekannten folgt, ohne Zahl.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tendenz {
    /// Alle Wege steigen: Wächst die bekannte Größe, wächst die gesuchte.
    Steigt,
    /// Alle Wege fallen.
    Faellt,
    /// Wege beider Vorzeichen; welcher überwiegt, sagt erst eine Stärke.
    Gegenlaeufig {
        /// Blöcke auf einem steigenden Weg, in Lösungsreihenfolge.
        steigend: Vec<Blockkennung>,
        /// Blöcke auf einem fallenden Weg, in Lösungsreihenfolge.
        fallend: Vec<Blockkennung>,
    },
    /// Ein Weg führt über eine Abhängigkeit, einen am Punkt nicht auswertbaren Verlauf oder
    /// eine nicht aufgelöste Schleife.
    Offen {
        /// Genau diese Blöcke, in Lösungsreihenfolge.
        wegen: Vec<Blockkennung>,
    },
    /// Kein Weg von der bekannten zur gesuchten Größe.
    KeinEinfluss,
}

/// Tendenz einer gesuchten Größe zu einer bekannten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tendenzzeile {
    /// Die bekannte Größe.
    pub bekannt: GroesseName,
    /// Die Tendenz.
    pub tendenz: Tendenz,
}

/// Eine gesuchte Größe ohne Zahl: Auf ihrem Weg liegt ein Block unterhalb von Stärke.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OhneZahl {
    /// Die gesuchte Größe.
    pub gesucht: GroesseName,
    /// Warum sie keine Zahl hat: die Blöcke unterhalb von Stärke auf ihrem Weg.
    pub wegen: Vec<Blockkennung>,
    /// Tendenz je bekannter Größe der Frage, in deren Reihenfolge.
    pub tendenzen: Liste<Tendenzzeile>,
}

/// Ein gewählter Nachweis, den die Antwort nicht bewertet, weil auf seinem Weg Blöcke
/// unterhalb von Stärke liegen. Nachweise mit einem Weg ohne solche Blöcke bewertet die
/// Antwort, auch wenn eine andere gesuchte Größe keine Zahl hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NichtBewertet {
    /// Der gewählte Nachweis.
    pub nachweis: Blockkennung,
    /// Die Blöcke unterhalb von Stärke auf seinem Weg, in Lösungsreihenfolge.
    pub wegen: Vec<Blockkennung>,
}

/// Ergebnis einer gesuchten Größe: mit Zahl oder ohne.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Fruehergebnis {
    /// Eine Zahl mit Kennzeichnung.
    MitZahl(Ergebnis),
    /// Keine Zahl, aber eine Tendenz je bekannter Größe.
    OhneZahl(OhneZahl),
}

impl Fruehergebnis {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> &GroesseName {
        match self {
            Self::MitZahl(e) => &e.gesucht,
            Self::OhneZahl(o) => &o.gesucht,
        }
    }

    /// Das Ergebnis mit Zahl, sonst `None`.
    #[must_use]
    pub fn mit_zahl(&self) -> Option<&Ergebnis> {
        match self {
            Self::MitZahl(e) => Some(e),
            Self::OhneZahl(_) => None,
        }
    }

    /// Das Ergebnis ohne Zahl, sonst `None`.
    #[must_use]
    pub fn ohne_zahl(&self) -> Option<&OhneZahl> {
        match self {
            Self::MitZahl(_) => None,
            Self::OhneZahl(o) => Some(o),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wissensform_ordnung_und_blockform() {
        assert!(Wissensform::Abhaengigkeit < Wissensform::Richtung);
        assert!(Wissensform::Richtung < Wissensform::Staerke);
        assert!(Wissensform::Staerke < Wissensform::Verlauf);
        assert_eq!(BlockForm::Waage.wissensform(), Wissensform::Richtung);
        assert_eq!(BlockForm::Kennlinie.wissensform(), Wissensform::Verlauf);
        assert!(!Kennzeichnung::verlauf().ist_naeherung());
    }
}
