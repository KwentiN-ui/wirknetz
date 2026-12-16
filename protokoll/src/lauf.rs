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
    /// Je gesuchtem Verlauf der Laufgröße eine Kurve, in der Reihenfolge der Frage. Die
    /// übrigen Verläufe des Modells stehen nicht im Bild. Ein Laufbild ohne gesuchten
    /// Verlauf gibt es nur, wenn ein Nachweis der Frage für alle Stellen gilt.
    pub kurven: Vec<Laufkurve>,
    /// Kennzahlen auf den gezeigten Verläufen (`f = max(abs(w))`, `first`, `jump`).
    pub marken: Vec<Laufmarke>,
    /// Nachweise für alle Stellen (`abs(M)/W <= sig_zul`) als Auslastung über der Laufgröße.
    pub nachweise: Vec<Laufnachweis>,
    /// Bedingungen an einzelnen Stellen (`w(0) = 0`): welche Größe wo festliegt.
    pub bedingungen: Vec<Laufbedingung>,
    /// Innere Bruchstellen (Sprünge, Stellen aus `w(a)`), aufsteigend, ohne die Enden.
    pub bruchstellen: Vec<f64>,
    /// Die Skizzen, die über dieser Laufgröße abgetastet werden (`top(S, z)`), in der Lage
    /// der Antwort: für den Streifen über den Kurven.
    #[serde(default)]
    pub skizzen: Vec<Laufskizze>,
}

/// Eine Skizze im Bild einer Laufgröße (der Streifen über den Kurven): Kontur und Punkte in
/// Koordinaten `[z, y]`, beide in der Einheit der Laufgröße, `z` ab dem Bezugspunkt der
/// Abtastung gezählt, also auf derselben Achse wie die Kurven.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufskizze {
    /// Name der Skizze.
    pub name: String,
    /// Der Bezugspunkt, ab dem `z` zählt (`None`: Ursprung der Skizze). Dieselbe Skizze mit
    /// zwei Bezugspunkten ergibt zwei Streifen.
    #[serde(default)]
    pub bezug: Option<String>,
    /// Die Linienzüge der Elemente ohne Hilfslinien (Bögen und Kreise in Stücken).
    pub umriss: Vec<Vec<[f64; 2]>>,
    /// Die benannten Punkte der Skizze mit ihrer Stelle `z`.
    pub punkte: Vec<(String, f64)>,
    /// Die Funktionen, die über der Laufgröße abtasten.
    pub funktionen: Vec<String>,
    /// Bei einem Winkel als Laufgröße (`ray(S, P, phi)`): der Punkt, von dem die Strahlen
    /// ausgehen. Kontur und Punkte stehen dann als `[x, y]` der Skizze in deren Einheit (kein
    /// `z` ab dem Bezugspunkt); die Antwort zeigt die Skizze unverzerrt mit dem Strahl.
    #[serde(default)]
    pub polar: Option<[f64; 2]>,
    /// Bei einem Weg (`x_at(S.Weg, s)` …) mit der Bogenlänge als Laufgröße: der Weg. Kontur
    /// und Punkte stehen dann wie bei `polar` als `[x, y]` der Skizze in deren Einheit; die
    /// Antwort zeigt die Skizze unverzerrt mit einer Marke auf dem Weg.
    #[serde(default)]
    pub weg: Option<Laufweg>,
    /// Bei einer Skizze mit zwei Einheiten: die Einheit der `y`-Achse. `umriss` steht dann
    /// in dieser Einheit für `y` (nicht in der der Laufgröße); die Antwort skaliert die Höhe
    /// des Streifens auf den Wertebereich und beschriftet die Achse.
    #[serde(default)]
    pub einheit_y: Option<String>,
}

/// Ein Weg der Skizze als Stützstellen für die Marke im Streifen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufweg {
    /// Name des Wegs.
    pub name: String,
    /// Bogenlänge in der Einheit der Laufgröße und Lage `[x, y]` in der Einheit der Skizze,
    /// aufsteigend in der Bogenlänge.
    pub stuetzen: Vec<(f64, [f64; 2])>,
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
    /// Stufe in der Kette der Ableitungen (`der(w) = phi`, `der(phi) = M/(E*I)`): 0 für
    /// einen Verlauf, der selbst nicht Ableitung eines anderen ist, sonst eins mehr als
    /// der abgeleitete. `None`, wenn die Feldblöcke keine Kette ergeben. Die Oberfläche
    /// ordnet die Streifen danach.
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
    /// Bei `max`/`min`: Ein zweiter Buckel ist fast gleich hoch, mit diesem Abstand bezogen
    /// auf den Betrag des Extrems. Der Einfluss gilt dann nur in eine Richtung (springt das
    /// Extrem auf den anderen Buckel, knickt er).
    #[serde(default)]
    pub knapp: Option<f64>,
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

/// Anfrage nach Geisterkurven (Scheibe 7 Teil B): wie sich die Verläufe einer Frage
/// ändern, wenn eine bekannte Größe um 10 % steigt. Auf Anforderung (beim Überfahren der
/// Größe im Einfluss), nicht Teil der Antwort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeisterAnfrage {
    /// Die Frage, wie sie gestellt wurde.
    pub frage: crate::Frage,
    /// Die bekannte Größe, die sich ändert.
    pub bekannt: GroesseName,
}

/// Änderung der Verläufe für +10 % einer bekannten Größe, in erster Näherung; die
/// Geisterkurven für ±10 % sind `(x ± dx, w ± dw)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Geisterantwort {
    /// Die bekannte Größe.
    pub bekannt: GroesseName,
    /// Je Laufbild der Antwort (gleiche Laufgröße, gleiche Stützstellen) die Änderungen.
    pub laeufe: Vec<Geisterbild>,
}

/// Änderungen der Verläufe einer Laufgröße.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Geisterbild {
    /// Die Laufgröße, wie [`Laufbild::lauf`].
    pub lauf: GroesseName,
    /// Je Verlauf, auf den die Größe wirkt, die Änderung an den Stützstellen des
    /// [`Laufbild`]s.
    pub kurven: Vec<Geisterkurve>,
    /// Je Nachweis für alle Stellen, auf den die Größe wirkt, die Änderung seiner Bewertung
    /// (wie [`Laufnachweis::werte`]) an den Stützstellen.
    #[serde(default)]
    pub nachweise: Vec<Geisternachweis>,
}

/// Änderung der Bewertung eines Nachweises für alle Stellen für +10 % der bekannten Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Geisternachweis {
    /// Der Nachweis, wie [`Laufnachweis::block`].
    pub block: Blockkennung,
    /// Verschiebung jeder Stützstelle in der Einheit der Laufgröße.
    pub dx: Vec<f64>,
    /// Änderung der Auslastung (Anteil, nicht %) oder des Abstands (SI) je Stützstelle.
    pub dwerte: Vec<f64>,
}

/// Änderung eines Verlaufs für +10 % der bekannten Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Geisterkurve {
    /// Der Verlauf.
    pub feld: GroesseName,
    /// Verschiebung jeder Stützstelle (wandert mit Grenzen wie `L` und Stellen wie `a`), in
    /// der Einheit der Laufgröße.
    pub dx: Vec<f64>,
    /// Änderung jedes Werts an seiner mitwandernden Stützstelle, in der Einheit des Verlaufs.
    pub dwerte: Vec<f64>,
}

/// Anfrage nach dem Band um die Verläufe (Scheibe 7 Teil B): kleinster und größter Wert
/// jedes Verlaufs, wenn die unsicheren Größen mit Bereich und die Größen über einem
/// Bereich der Frage (`range`) ihre Spannen durchlaufen. Im Hintergrund nach der Antwort.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BandAnfrage {
    /// Die Frage, wie sie gestellt wurde.
    pub frage: crate::Frage,
}

/// Woher eine Größe im Kasten des Bands kommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bandherkunft {
    /// Im Modell `unsicher` mit Bereich.
    Unsicher,
    /// Über einen Bereich der Frage (`range Q = a..b`).
    Bereich,
}

/// Eine Größe, über deren Spanne das Band läuft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bandgroesse {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Unsicher oder über einen Bereich der Frage.
    pub herkunft: Bandherkunft,
    /// Untere Grenze der Spanne in der Einheit der Größe.
    pub von: f64,
    /// Obere Grenze der Spanne in der Einheit der Größe.
    pub bis: f64,
}

/// Das Band um die Verläufe einer Frage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bandantwort {
    /// Der Kasten: alle Größen mit Spanne. Leer, wenn die Frage keine hat (dann auch
    /// keine Bänder).
    pub kasten: Vec<Bandgroesse>,
    /// Die Bänder, oder warum es keine gibt (Satz in der Sprache der Anfrage).
    pub baender: Result<Vec<Laufband>, String>,
}

/// Die Bänder der Verläufe einer Laufgröße.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laufband {
    /// Die Laufgröße, wie [`Laufbild::lauf`].
    pub lauf: GroesseName,
    /// Je Verlauf sein Band.
    pub kurven: Vec<Bandkurve>,
    /// Je Nachweis für alle Stellen sein Band (Auslastung als Anteil, nicht %, oder Abstand
    /// in SI, wie [`Laufnachweis::werte`]).
    #[serde(default)]
    pub nachweise: Vec<Bandnachweis>,
}

/// Das Band eines Nachweises für alle Stellen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bandnachweis {
    /// Der Nachweis, wie [`Laufnachweis::block`].
    pub block: Blockkennung,
    /// Stellen am Arbeitspunkt, aufsteigend.
    pub x: Vec<f64>,
    /// Kleinste Bewertung je Stelle.
    pub unten: Vec<f64>,
    /// Größte Bewertung je Stelle.
    pub oben: Vec<f64>,
    /// Die Größen des Kastens, die diesen Nachweis ändern.
    pub wirkende: Vec<GroesseName>,
}

/// Das Band eines Verlaufs: an Stellen `x` (Arbeitspunkt, Einheit der Laufgröße) der
/// kleinste und größte Wert über alle Ecken des Kastens (Einheit des Verlaufs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bandkurve {
    /// Der Verlauf.
    pub feld: GroesseName,
    /// Stellen am Arbeitspunkt, aufsteigend.
    pub x: Vec<f64>,
    /// Kleinster Wert je Stelle.
    pub unten: Vec<f64>,
    /// Größter Wert je Stelle.
    pub oben: Vec<f64>,
    /// Die Größen des Kastens, die diesen Verlauf ändern.
    pub wirkende: Vec<GroesseName>,
}
