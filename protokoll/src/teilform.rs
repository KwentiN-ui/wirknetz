//! Ein Teil als Formular (Teile als Bündel, Variante A): alle Größen eines Teils mit ihren
//! Werten an einem Punkt, die Ergebnisse daraus, seine Nachweise mit Auslastung und seine
//! Auswahlen. Ein Baustein ist wie ein Struct, ein Teil wie eine Instanz: Das Formular zeigt
//! das ganze Bündel auf einen Blick.

use serde::{Deserialize, Serialize};

use crate::antwort::{GroesseInfo, Zustand};
use crate::datei::{DateiPfad, Rechenstand};
use crate::diskret::AuswahlInfo;
use crate::kennung::PunktName;

/// Anfrage des Formulars eines Teils.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeilformAnfrage {
    /// Die Datei; das Teil steht auf ihrer obersten Ebene oder tiefer.
    pub datei: DateiPfad,
    /// Pfad des Teils (`s1`, `p.s1`).
    pub teil: String,
    /// Punkt, an dem die Werte gelten; `None`: der erste Punkt der Datei.
    pub punkt: Option<PunktName>,
}

/// Eine Größe des Teils im Formular.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Teilfeld {
    /// Angaben der Größe, mit vollem Namen (`s1.T`).
    pub info: GroesseInfo,
    /// Name im Baustein (`T`).
    pub innen: String,
    /// Wert im Punkt, wie er im Text steht (ohne die Einheit der Größe); `None`: der Punkt
    /// nennt sie nicht.
    pub text: Option<String>,
    /// Wert, den das Modell am Punkt ergibt (gerechnet), wenn es einen gibt.
    pub wert: Option<f64>,
    /// Der Wert im Punkt folgt aus den übrigen (Rolle Folge): taugt als Startwert.
    pub folge: bool,
}

/// Ein Nachweis des Teils am Punkt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Teilnachweis {
    /// Name im Teil (`Flanke Ritzel`, `f.Grenze`).
    pub innen: String,
    /// Voller Name (`s1.Flanke Ritzel`).
    pub voll: String,
    /// Die Ungleichung als Text.
    pub formel: String,
    /// Erfüllt oder verletzt, wenn bewertet.
    pub zustand: Option<Zustand>,
    /// Auslastung `links / rechts`, wenn bewertet und ohne Größe mit Vorzeichen.
    pub auslastung: Option<f64>,
}

/// Eine Auswahl oder ein Katalog des Teils mit der Wahl des Punkts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Teilauswahl {
    /// Die Auswahl, mit vollem Namen (`r1.Reihe`).
    pub auswahl: AuswahlInfo,
    /// Name im Baustein.
    pub innen: String,
    /// Die Zeile, die der Punkt wählt.
    pub gewaehlt: Option<String>,
}

/// Das Formular eines Teils.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Teilform {
    /// Stand, auf dem gerechnet ist.
    pub rechenstand: Rechenstand,
    /// Pfad des Teils.
    pub teil: String,
    /// Sein Baustein.
    pub baustein: String,
    /// Alle Punkte der Datei, in der Reihenfolge des Texts.
    pub punkte: Vec<PunktName>,
    /// Der Punkt, an dem die Werte gelten.
    pub punkt: Option<PunktName>,
    /// Eingaben: Größen mit Art (`demand`, `design`, `uncertain`) und Größen, die ein Punkt
    /// vorgibt (beim Teil selbst oder bei einem anderen Teil desselben Bausteins).
    pub eingaben: Vec<Teilfeld>,
    /// Die übrigen Größen des Teils: Ergebnisse.
    pub ergebnisse: Vec<Teilfeld>,
    /// Nachweise im Teil (auch in seinen Teilen).
    pub nachweise: Vec<Teilnachweis>,
    /// Auswahlen und Kataloge des Teils.
    pub auswahlen: Vec<Teilauswahl>,
    /// Andere Teile desselben Bausteins (Pfade), zum Holen und Geben von Werten.
    pub geschwister: Vec<String>,
    /// Werte im Punkt lassen sich hier ändern (der Punkt steht in dieser Datei).
    pub bearbeitbar: bool,
    /// Warum Ergebnisse oder Nachweise fehlen, wenn sie fehlen.
    pub hinweis: Option<String>,
}
