//! Verlauf: die gesuchten Größen über einer bekannten Größe, als Kurve zur Kurzform.

use serde::{Deserialize, Serialize};

use crate::abgleich::Rand;
use crate::antwort::{Abstand, Verzeichnis};
use crate::fehler::FrageFehler;
use crate::frage::Frage;
use crate::kennung::{Blockkennung, GroesseName};

/// Höchstzahl der Punkte eines Verlaufs.
pub const VERLAUF_PUNKTE: u32 = 201;

/// Anfrage eines Verlaufs: die Frage, die bekannte Größe und wahlweise die Faktoren um den
/// Ort (als Text, wie eingegeben; ohne Angabe 0.1 und 10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerlaufAnfrage {
    /// Die Frage, deren Ort der Verlauf durchläuft.
    pub frage: Frage,
    /// Die bekannte Größe, über der der Verlauf läuft.
    pub ueber: GroesseName,
    /// Unterer und oberer Faktor um den Ort.
    pub faktoren: Option<(String, String)>,
}

/// Ein gelöster Punkt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verlaufspunkt {
    /// Faktor gegenüber dem Ort.
    pub faktor: f64,
    /// Wert der Größe des Verlaufs.
    pub x: f64,
    /// Werte der gesuchten Größen, in der Reihenfolge von [`VerlaufAntwort::gesucht`].
    pub werte: Vec<f64>,
    /// Örtliche Exponenten über `x`, in derselben Reihenfolge.
    pub exponenten: Vec<f64>,
    /// Auslastungen der Nachweise, in der Reihenfolge von [`VerlaufAntwort::nachweise`];
    /// `None`, wo nicht auswertbar.
    pub auslastungen: Vec<Option<f64>>,
}

/// Wie eine Seite des Verlaufs endet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VerlaufEnde {
    /// Alle verlangten Punkte sind gelöst.
    Vollstaendig,
    /// Der Bereich der Größe des Verlaufs hat die Seite beschnitten.
    BereichVonX,
    /// Ein Punkt war nicht lösbar; die Seite endet davor.
    NichtLoesbar {
        /// Faktor des Punkts.
        faktor: f64,
        /// Faktor des letzten gelösten Punkts dieser Seite (1 für den Ort).
        erreicht: f64,
        /// Unbekannte Größen am Rand ihres Bereichs, wo die Seite endet.
        am_rand: Vec<AmRand>,
        /// Fehler des Lösers mit den betroffenen Größen und Blöcken.
        fehler: FrageFehler,
    },
    /// Der Lösungsast endet (etwa an einer Falte); der Verlauf springt nicht auf einen
    /// anderen Ast.
    AstEndet {
        /// Faktor des Punkts, den der Ast nicht mehr erreicht.
        faktor: f64,
        /// Faktor des letzten Punkts auf dem Ast (1 für den Ort).
        erreicht: f64,
        /// Unbekannte Größen am Rand ihres Bereichs, wo der Ast endet.
        am_rand: Vec<AmRand>,
    },
}

/// Eine unbekannte Größe am Rand ihres Bereichs, wo eine Seite des Verlaufs endet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmRand {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Welcher Rand.
    pub rand: Rand,
}

/// Grenze der Tragweite der Kurzform.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Tragweitengrenze {
    /// Bei diesem Faktor erreicht die Abweichung 5 %.
    Bei(f64),
    /// Bis zum Rand des Verlaufs bleibt die Abweichung darunter.
    BisRandDesVerlaufs,
}

/// Wie weit die Kurzform `z0 · (x/x0)^Exponent` einer gesuchten Größe trägt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tragweite {
    /// Die gesuchte Größe.
    pub gesucht: GroesseName,
    /// Exponent am Ort.
    pub exponent: f64,
    /// Grenze unterhalb des Orts.
    pub unten: Tragweitengrenze,
    /// Grenze oberhalb des Orts.
    pub oben: Tragweitengrenze,
}

/// Erste Kreuzung der Auslastung 1 vom Ort aus.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Kreuzung {
    /// Bei diesem Faktor.
    Bei(f64),
    /// Im Verlauf dieser Seite nicht.
    KeinUebergangImVerlauf,
}

/// Der wahre Übergang eines Nachweises, daneben die erste Näherung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Uebergang {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Unterhalb des Orts.
    pub unten: Kreuzung,
    /// Oberhalb des Orts.
    pub oben: Kreuzung,
    /// Abstand erster Ordnung über die Größe des Verlaufs, falls die Antwort einen nennt.
    pub erste_ordnung: Option<Abstand>,
}

/// Der Verlauf einer Frage über einer bekannten Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerlaufAntwort {
    /// Die Größe des Verlaufs.
    pub ueber: GroesseName,
    /// Die gesuchten Größen, Reihenfolge der Werte je Punkt.
    pub gesucht: Vec<GroesseName>,
    /// Die Nachweise, Reihenfolge der Auslastungen je Punkt.
    pub nachweise: Vec<Blockkennung>,
    /// Höchstens [`VERLAUF_PUNKTE`] Punkte, aufsteigend im Faktor.
    pub punkte: Vec<Verlaufspunkt>,
    /// Stelle des Orts in `punkte`.
    pub ort: usize,
    /// Ende unterhalb des Orts.
    pub ende_unten: VerlaufEnde,
    /// Ende oberhalb des Orts.
    pub ende_oben: VerlaufEnde,
    /// Tragweite je gesuchter Größe.
    pub tragweiten: Vec<Tragweite>,
    /// Übergang je Nachweis.
    pub uebergaenge: Vec<Uebergang>,
    /// Angaben zu den genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}

/// Schlüssel der Verlaufswahl im Abfrageteil der Arbeitsseite, Wert `gesucht:über`.
pub const VERLAUF_SCHLUESSEL: &str = "verlauf";

/// Der gewählte Verlauf der Arbeitsseite: eine Zeile "über x" der Ergebnistabelle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerlaufWahl {
    /// Die gesuchte Größe der Zeile.
    pub gesucht: GroesseName,
    /// Die bekannte Größe der Zeile.
    pub ueber: GroesseName,
}

impl VerlaufWahl {
    /// Wert für den Abfrageteil: `gesucht:über`.
    #[must_use]
    pub fn als_wert(&self) -> String {
        format!("{}:{}", self.gesucht, self.ueber)
    }

    /// Liest `gesucht:über`; ohne Doppelpunkt oder mit leerem Teil keine Wahl.
    #[must_use]
    pub fn aus_wert(wert: &str) -> Option<Self> {
        let (gesucht, ueber) = wert.split_once(':')?;
        (!gesucht.is_empty() && !ueber.is_empty()).then(|| Self {
            gesucht: GroesseName::neu(gesucht),
            ueber: GroesseName::neu(ueber),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wahl_hin_und_zurueck() {
        let w = VerlaufWahl {
            gesucht: GroesseName::neu("eps"),
            ueber: GroesseName::neu("S"),
        };
        assert_eq!(w.als_wert(), "eps:S");
        assert_eq!(VerlaufWahl::aus_wert("eps:S"), Some(w));
        assert_eq!(VerlaufWahl::aus_wert("eps"), None);
        assert_eq!(VerlaufWahl::aus_wert(":S"), None);
    }
}
