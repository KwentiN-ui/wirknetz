//! Rechengang (M11): wie sich eine gesuchte Größe am Ort aus den bekannten zusammensetzt.
//! Eine eigene Anfrage, damit die Antwort auf die Frage nicht langsamer wird.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::antwort::{Einfluss, Liste, Verzeichnis, Wertart};
use crate::fall::{Fallwahl, Segmentwahl};
use crate::frage::Frage;
use crate::kennung::{Blockkennung, GroesseName, PunktName};

/// Schlüssel der aufgeklappten Rechengänge im Abfrageteil der Arbeitsseite, Wert der Name
/// der gesuchten Größe (mehrfach).
pub const GANG_SCHLUESSEL: &str = "gang";

/// Anfrage des Rechengangs einer gesuchten Größe der Frage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RechengangAnfrage {
    /// Die Frage.
    pub frage: Frage,
    /// Die gesuchte Größe.
    pub ziel: GroesseName,
}

/// Ein Stück einer Formel: Text oder eine Größe, die bekannt oder berechnet ist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormelStueck {
    /// Zeichen, Zahlen und Funktionsnamen zwischen den Größen.
    Text(String),
    /// Eine bekannte Größe der Frage.
    Bekannt(GroesseName),
    /// Eine Größe, die ein früherer Schritt berechnet.
    Berechnet(GroesseName),
}

/// Eine Formel in der Schreibweise des Kerns, in Stücken, damit die Oberfläche Größen
/// hervorheben kann, ohne die Formel zu zerlegen.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Formel {
    /// Die Stücke in Reihenfolge.
    pub stuecke: Vec<FormelStueck>,
}

impl fmt::Display for Formel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for s in &self.stuecke {
            match s {
                FormelStueck::Text(t) => f.write_str(t)?,
                FormelStueck::Bekannt(g) | FormelStueck::Berechnet(g) => write!(f, "{g}")?,
            }
        }
        Ok(())
    }
}

/// Wo eine umgestellte oder eingesetzte Formel gilt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Gueltigkeit {
    /// Überall, wo sie einen Wert hat.
    Allgemein,
    /// Nur auf dem Ast des Orts (Vorzeichen einer Wurzel oder Hauptwert einer
    /// Winkelfunktion gewählt).
    AstDesOrts,
    /// Nur im Fall oder Segment des Orts; außerhalb gilt eine andere Gleichung.
    ImFall {
        /// Die Fälle, in der Reihenfolge des Rechengangs.
        faelle: Vec<Fallwahl>,
        /// Die Segmente von Kennlinien, in der Reihenfolge des Rechengangs.
        segmente: Vec<Segmentwahl>,
        /// Zusätzlich nur auf dem Ast des Orts.
        ast_des_orts: bool,
    },
    /// Nur nahe dem Bezug der Frage: Die Formel stammt aus einem Stärke-Block oder enthält
    /// einen solchen Schritt; das Potenzgesetz ist eine Näherung um den Bezug.
    NaheBezug {
        /// Der Bezug, der Punkt der Frage.
        bezug: Option<PunktName>,
        /// Zusätzlich nur in diesen Fällen.
        faelle: Vec<Fallwahl>,
        /// Zusätzlich nur in diesen Segmenten.
        segmente: Vec<Segmentwahl>,
        /// Zusätzlich nur auf dem Ast des Orts.
        ast_des_orts: bool,
    },
    /// Nur für die Wahl des Orts: Die Formel stammt aus einer Katalogspalte oder enthält
    /// einen solchen Schritt; mit einer anderen Zeile gilt ein anderer Wert.
    FuerDieWahl {
        /// Die Wahlen, in der Reihenfolge des Rechengangs, mindestens eine.
        wahlen: Vec<crate::Wahl>,
        /// Was außerdem gilt; nie selbst `FuerDieWahl`.
        dazu: Box<Gueltigkeit>,
    },
}

/// Warum ein Schritt nicht als Formel umgestellt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Grund {
    /// Die Größe kommt mehrmals in der Gleichung vor.
    Mehrfach {
        /// Wie oft.
        anzahl: usize,
    },
    /// Die Umkehrung gibt nur den Hauptwert; der gelöste Wert liegt auf einem anderen Ast.
    AndererAst,
    /// Die umgestellte Formel ergibt am Ort nicht den gelösten Wert.
    ProbeGescheitert,
    /// Die Größe steht in `min`, `max` oder `abs`; diese werden nicht umgestellt.
    Knick,
    /// Der Block ist keine Gleichung.
    KeineGleichung,
    /// Interner Fehler beim Umstellen.
    Intern,
}

/// Eine Größe eines gemeinsamen Schritts mit ihrem Block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paar {
    /// Der Block.
    pub block: Blockkennung,
    /// Die ihm zugeordnete Größe.
    pub groesse: GroesseName,
    /// Ihr Wert am Ort.
    pub wert: f64,
}

/// Ein Schritt des Rechengangs, in Lösereihenfolge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Schritt {
    /// Nach der Größe umgestellt: `quantity = formel`.
    Formel {
        /// Die berechnete Größe.
        groesse: GroesseName,
        /// Ihr Wert am Ort.
        wert: f64,
        /// Der Block.
        block: Blockkennung,
        /// Die Formel über bekannte Größen und Größen früherer Schritte.
        formel: Formel,
        /// Wo sie gilt.
        gueltigkeit: Gueltigkeit,
    },
    /// Numerisch aus einem Block gelöst.
    Numerisch {
        /// Die Größe.
        groesse: GroesseName,
        /// Ihr Wert am Ort.
        wert: f64,
        /// Der Block.
        block: Blockkennung,
        /// Warum keine Formel.
        grund: Grund,
    },
    /// Mehrere Größen gemeinsam numerisch aus mehreren Blöcken.
    Gemeinsam {
        /// Die Paare.
        paare: Vec<Paar>,
    },
}

/// Die eingesetzte Formel der gesuchten Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Eingesetzt {
    /// Nur über bekannte Größen.
    Geschlossen {
        /// Die Formel.
        formel: Formel,
        /// Wo sie gilt.
        gueltigkeit: Gueltigkeit,
    },
    /// Ein Schritt auf dem Weg ist numerisch oder gemeinsam; der erste davon.
    NichtGeschlossen {
        /// Der Schritt.
        schritt: Schritt,
    },
    /// Die Formel hätte zu viele Knoten.
    ZuGross {
        /// Zahl der Knoten.
        knoten: u64,
        /// Grenze des Kerns.
        grenze: u64,
    },
    /// Die eingesetzte Formel besteht die Probe am Ort nicht.
    ProbeGescheitert,
}

/// Ein Term der Näherung: der Einfluss einer bekannten Größe am Ort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Term {
    /// Die bekannte Größe.
    pub groesse: GroesseName,
    /// Ihr Wert am Ort.
    pub x0: f64,
    /// Ihr Einfluss in seiner Form.
    pub einfluss: Einfluss,
}

/// Näherung der gesuchten Größe am Ort: für eine positive `z0 · Π (x/x0)^e · exp(Σ r·(x −
/// x0))`, für eine mit Vorzeichen `z0 + Σ w·ln(x/x0) + Σ s·(x − x0)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Naeherung {
    /// Wert am Ort.
    pub z0: f64,
    /// Wertart der gesuchten Größe; sie bestimmt die Form.
    pub wertart: Wertart,
    /// Terme nach Betrag des bezogenen Einflusses.
    pub terme: Liste<Term>,
}

/// Rechengang einer gesuchten Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RechengangAntwort {
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Die gesuchte Größe.
    pub ziel: GroesseName,
    /// Schritte ihres Wegs in Lösereihenfolge, ihr eigener zuletzt.
    pub schritte: Liste<Schritt>,
    /// Die eingesetzte Formel.
    pub eingesetzt: Eingesetzt,
    /// Die Näherung am Ort.
    pub naeherung: Naeherung,
    /// Angaben zu den genannten Größen und Blöcken (Einheit, Herkunft).
    pub verzeichnis: Verzeichnis,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formel_als_text() {
        let f = Formel {
            stuecke: vec![
                FormelStueck::Bekannt(GroesseName::neu("m")),
                FormelStueck::Text("*".into()),
                FormelStueck::Berechnet(GroesseName::neu("g")),
            ],
        };
        assert_eq!(f.to_string(), "m*g");
    }
}
