//! Verlauf: die gesuchten Größen über einer bekannten Größe, als Kurve zur Kurzform.

use serde::{Deserialize, Serialize};

use crate::abgleich::Rand;
use crate::antwort::{Abstand, Einfluss, Verzeichnis};
use crate::fehler::FrageFehler;
use crate::frage::Frage;
use crate::kennung::{Blockkennung, FallName, GroesseName};

/// Höchstzahl der Punkte eines Verlaufs.
pub const VERLAUF_PUNKTE: u32 = 201;

/// Spanne eines Verlaufs, als Text wie eingegeben.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spanne {
    /// Faktoren um den Ort, nur über eine positive Größe.
    Faktoren {
        /// Unterer Faktor.
        unten: String,
        /// Oberer Faktor.
        oben: String,
    },
    /// Werte im Bereich, die den Ort umschließen, nur über eine Größe mit Vorzeichen.
    Werte {
        /// Unterer Wert.
        von: String,
        /// Oberer Wert.
        bis: String,
    },
}

/// Schlüssel der Spanne im Abfrageteil der Arbeitsseite, Wert `unten:oben`.
pub const FAKTOREN_SCHLUESSEL: &str = "faktoren";
/// Schlüssel der Spanne als Werte im Abfrageteil der Arbeitsseite, Wert `von:bis`.
pub const WERTE_SCHLUESSEL: &str = "werte";

impl Spanne {
    /// Schlüssel und Wert für den Abfrageteil.
    #[must_use]
    pub fn als_abfrage(&self) -> (&'static str, String) {
        match self {
            Self::Faktoren { unten, oben } => (FAKTOREN_SCHLUESSEL, format!("{unten}:{oben}")),
            Self::Werte { von, bis } => (WERTE_SCHLUESSEL, format!("{von}:{bis}")),
        }
    }

    /// Liest `unten:oben` zum Schlüssel; anderer Schlüssel oder ohne Doppelpunkt keine
    /// Spanne. Negative Werte haben ihr Minuszeichen, der erste Doppelpunkt trennt.
    #[must_use]
    pub fn aus_abfrage(schluessel: &str, wert: &str) -> Option<Self> {
        let (a, b) = wert.split_once(':')?;
        let (a, b) = (a.trim().to_owned(), b.trim().to_owned());
        if a.is_empty() || b.is_empty() {
            return None;
        }
        match schluessel {
            FAKTOREN_SCHLUESSEL => Some(Self::Faktoren { unten: a, oben: b }),
            WERTE_SCHLUESSEL => Some(Self::Werte { von: a, bis: b }),
            _ => None,
        }
    }
}

/// Anfrage eines Verlaufs: die Frage, die bekannte Größe und wahlweise die Spanne (ohne
/// Angabe Faktoren 0.1 und 10 über eine positive Größe, der ganze Bereich über eine mit
/// Vorzeichen).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerlaufAnfrage {
    /// Die Frage, deren Ort der Verlauf durchläuft.
    pub frage: Frage,
    /// Die bekannte Größe, über der der Verlauf läuft.
    pub ueber: GroesseName,
    /// Die Spanne.
    pub spanne: Option<Spanne>,
}

/// Anfrage des Verlaufs auf dem Ast einer Nebenlösung: dieselbe Frage und Spanne, der Ort
/// startet bei den Werten der Nebenlösung ([`crate::Nebenloesung::belegung`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NebenastAnfrage {
    /// Der Verlauf wie für den Hauptast.
    pub verlauf: VerlaufAnfrage,
    /// Die Unbekannten der Nebenlösung mit ihren Werten.
    pub belegung: Vec<crate::Groessenwert>,
}

/// Stelle auf der Achse eines Verlaufs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Stelle {
    /// Faktor gegenüber dem Ort, im Verlauf über eine positive Größe.
    Faktor(f64),
    /// Wert der Größe des Verlaufs, im Verlauf über eine Größe mit Vorzeichen.
    Wert(f64),
}

impl Stelle {
    /// Der Faktor, wenn die Stelle einer ist.
    #[must_use]
    pub fn faktor(self) -> Option<f64> {
        match self {
            Self::Faktor(f) => Some(f),
            Self::Wert(_) => None,
        }
    }

    /// Wert von x an der Stelle, mit dem Wert `x0` am Ort.
    #[must_use]
    pub fn x(self, x0: f64) -> f64 {
        match self {
            Self::Faktor(f) => x0 * f,
            Self::Wert(x) => x,
        }
    }
}

/// Stand eines Nachweises an einem Punkt des Verlaufs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Nachweiswert {
    /// Auslastung `links / rechts`.
    Auslastung(f64),
    /// Abstand eines Nachweises mit einer Größe mit Vorzeichen; erfüllt bei ≥ 0.
    Abstand(f64),
    /// Nicht bewertbar.
    NichtBewertbar,
}

impl Nachweiswert {
    /// Ob der Nachweis erfüllt ist; `None`, wenn er nicht bewertbar ist.
    #[must_use]
    pub fn erfuellt(self) -> Option<bool> {
        match self {
            Self::Auslastung(a) => Some(a <= 1.0),
            Self::Abstand(d) => Some(d >= 0.0),
            Self::NichtBewertbar => None,
        }
    }
}

/// Ein gelöster Punkt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verlaufspunkt {
    /// Stelle auf der Achse.
    pub stelle: Stelle,
    /// Wert der Größe des Verlaufs.
    pub x: f64,
    /// Werte der gesuchten Größen, in der Reihenfolge von [`VerlaufAntwort::gesucht`].
    pub werte: Vec<f64>,
    /// Örtliche Einflüsse von `x`, in derselben Reihenfolge.
    pub einfluesse: Vec<Einfluss>,
    /// Stand der Nachweise, in der Reihenfolge von [`VerlaufAntwort::nachweise`].
    pub nachweise: Vec<Nachweiswert>,
    /// Aktiver Fall je Fallblock, in der Reihenfolge von [`VerlaufAntwort::fallbloecke`].
    pub faelle: Vec<FallName>,
}

/// Ein Fallblock wechselt an dieser Stelle den Fall. `von` gilt unterhalb, `nach` oberhalb.
/// Die Punkte direkt davor und danach stehen im Verlauf; springt eine gesuchte Größe, hat
/// sie dort zwei verschiedene Werte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fallwechsel {
    /// Stelle des Wechsels.
    pub stelle: Stelle,
    /// Der Fallblock.
    pub block: Blockkennung,
    /// Fall unterhalb der Stelle.
    pub von: FallName,
    /// Fall oberhalb der Stelle.
    pub nach: FallName,
    /// Index in [`VerlaufAntwort::punkte`] des Punkts direkt unterhalb; der Punkt direkt
    /// oberhalb hat den nächsten Index.
    pub punkt_unten: usize,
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
        /// Stelle des Punkts.
        stelle: Stelle,
        /// Stelle des letzten gelösten Punkts dieser Seite (der Ort, wenn keiner).
        erreicht: Stelle,
        /// Unbekannte Größen am Rand ihres Bereichs, wo die Seite endet.
        am_rand: Vec<AmRand>,
        /// Fehler des Lösers mit den betroffenen Größen und Blöcken.
        fehler: FrageFehler,
    },
    /// Der Lösungsast endet (etwa an einer Falte); der Verlauf springt nicht auf einen
    /// anderen Ast.
    AstEndet {
        /// Stelle des Punkts, den der Ast nicht mehr erreicht.
        stelle: Stelle,
        /// Stelle des letzten Punkts auf dem Ast (der Ort, wenn keiner).
        erreicht: Stelle,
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
    /// An dieser Stelle erreicht die Abweichung 5 % (positive gesuchte Größe) oder 5 %
    /// der Spanne der Kurve (Größe mit Vorzeichen).
    Bei(Stelle),
    /// Bis zum Rand des Verlaufs bleibt die Abweichung darunter.
    BisRandDesVerlaufs,
}

/// Wie weit die Kurzform einer gesuchten Größe trägt: `z0 · (x/x0)^Exponent` zwischen
/// positiven Größen, sonst eine Gerade im Maß der Achsen (ln oder Wert).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tragweite {
    /// Die gesuchte Größe.
    pub gesucht: GroesseName,
    /// Einfluss am Ort.
    pub einfluss: Einfluss,
    /// Grenze unterhalb des Orts.
    pub unten: Tragweitengrenze,
    /// Grenze oberhalb des Orts.
    pub oben: Tragweitengrenze,
}

/// Erste Kreuzung der Grenze (Auslastung 1 oder Abstand null) vom Ort aus.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Kreuzung {
    /// An dieser Stelle.
    Bei(Stelle),
    /// Über einer Größe mit Wertemenge: zwischen dem letzten erlaubten Wert auf der Seite
    /// des Orts und dem ersten jenseits davon.
    Zwischen {
        /// Der letzte Wert auf der Seite des Orts.
        innen: Stelle,
        /// Der erste Wert jenseits.
        aussen: Stelle,
    },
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
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Die Größe des Verlaufs.
    pub ueber: GroesseName,
    /// Die gesuchten Größen, Reihenfolge der Werte je Punkt.
    pub gesucht: Vec<GroesseName>,
    /// Die Nachweise, Reihenfolge ihrer Werte je Punkt.
    pub nachweise: Vec<Blockkennung>,
    /// Gewählte Nachweise ohne Werte, weil eine gesuchte Größe keine Zahl hat.
    pub nicht_bewertet: Vec<crate::NichtBewertet>,
    /// Höchstens [`VERLAUF_PUNKTE`] Punkte, aufsteigend in x.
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
    /// Die Fallblöcke des Ausschnitts, Reihenfolge ihrer Fälle je Punkt; höchstens
    /// [`crate::HOECHSTENS`].
    pub fallbloecke: Vec<Blockkennung>,
    /// Fallwechsel, aufsteigend in der Stelle; höchstens [`crate::HOECHSTENS`].
    pub fallwechsel: Vec<Fallwechsel>,
    /// Angaben zu den genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}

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

    #[test]
    fn spanne_hin_und_zurueck() {
        for s in [
            Spanne::Faktoren {
                unten: "0.99".into(),
                oben: "1.01".into(),
            },
            Spanne::Werte {
                von: "-0.5".into(),
                bis: "0.2".into(),
            },
        ] {
            let (k, w) = s.als_abfrage();
            assert_eq!(Spanne::aus_abfrage(k, &w), Some(s));
        }
        assert_eq!(Spanne::aus_abfrage("werte", "-1"), None);
        assert_eq!(Spanne::aus_abfrage("anders", "1:2"), None);
    }
}

/// Anfrage eines Verlaufs über eine Auswahl: die Frage mit jeder Zeile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WahlverlaufAnfrage {
    /// Die Frage, deren Ort der Verlauf durchläuft.
    pub frage: Frage,
    /// Die Auswahl des Ausschnitts.
    pub auswahl: crate::AuswahlName,
}

/// Stand der Frage mit einer Zeile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wahlstand {
    /// Werte der gesuchten Größen, in der Reihenfolge von [`WahlverlaufAntwort::gesucht`].
    pub werte: Vec<f64>,
    /// Stand der Nachweise, in der Reihenfolge von [`WahlverlaufAntwort::nachweise`].
    pub nachweise: Vec<Nachweiswert>,
}

/// Eine Zeile im Verlauf über eine Auswahl.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wahlpunkt {
    /// Die Zeile.
    pub zeile: crate::ZeilenName,
    /// Die gelöste Frage mit dieser Zeile, sonst der Grund.
    pub stand: Result<Wahlstand, FrageFehler>,
}

/// Verlauf über eine Auswahl: ein Punkt je Zeile in Katalogreihenfolge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WahlverlaufAntwort {
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Die Auswahl.
    pub auswahl: crate::AuswahlName,
    /// Die gesuchten Größen.
    pub gesucht: Vec<GroesseName>,
    /// Die Nachweise.
    pub nachweise: Vec<Blockkennung>,
    /// Höchstens [`crate::HOECHSTENS`] Zeilen, die der gewählten nächsten.
    pub punkte: Vec<Wahlpunkt>,
    /// Zahl aller Zeilen.
    pub gesamt: usize,
    /// Nummer der gewählten Zeile in [`WahlverlaufAntwort::punkte`].
    pub ort: usize,
    /// Die erste Zeile (in Katalogreihenfolge, über alle Zeilen, nicht nur
    /// [`WahlverlaufAntwort::punkte`]), mit der alle Nachweise erfüllt sind; `None` ohne
    /// Nachweise oder wenn keine es schafft.
    #[serde(default)]
    pub erste_haltende: Option<crate::ZeilenName>,
    /// Angaben zu allen genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}
