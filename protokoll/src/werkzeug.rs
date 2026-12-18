//! Werkzeugblöcke in der Oberfläche (GUI Scheibe 8): Abschnitte, deren Inhalt nicht als
//! Formel, sondern in einem eigenen Werkzeug bearbeitet wird (die Skizze `sketch` ist das
//! erste; Konzept `konzept_dgl.md`, 4.5).
//!
//! Die Nachrichten sind für alle Werkzeuge dieselben: **Öffnen** ([`WerkzeugAnfrage`] →
//! [`Werkzeugstand`]), **Befehl anwenden** ([`crate::Befehl::Werkzeug`] mit einem
//! [`Werkzeugbefehl`]) und **Ziehen** ([`ZiehAnfrage`] → [`ZiehAntwort`]). Was je Werkzeug
//! verschieden ist, steckt in einem `enum` je [`Werkzeugart`] im gemeinsamen Umschlag:
//! [`Werkzeuginhalt`], [`Werkzeugeigen`], [`Werkzeuggriff`], [`Werkzeuglage`]. Ein neues
//! Werkzeug bekommt in jedem dieser `enum`s einen Zweig; der Compiler zeigt jede Stelle.

use serde::{Deserialize, Serialize};

use crate::{DateiPfad, Meldungsart};

/// Die Werkzeuge, die es gibt (Spiegel der festen Liste des Kerns).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Werkzeugart {
    /// Die ebene Skizze `sketch`.
    Skizze,
}

impl Werkzeugart {
    /// Alle Werkzeuge in fester Reihenfolge.
    pub const ALLE: [Self; 1] = [Self::Skizze];

    /// Das Schlüsselwort, mit dem der Abschnitt beginnt.
    #[must_use]
    pub const fn wort(self) -> &'static str {
        match self {
            Self::Skizze => "sketch",
        }
    }

    /// Das Werkzeug zu einem Schlüsselwort.
    #[must_use]
    pub fn von(wort: &str) -> Option<Self> {
        Self::ALLE.into_iter().find(|a| a.wort() == wort)
    }
}

/// Ein Werkzeug einer Datei, für Baum und Übersicht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WerkzeugEintrag {
    /// Welches Werkzeug.
    pub art: Werkzeugart,
    /// Sein Name.
    pub name: String,
    /// Seine Beschreibung.
    pub beschreibung: Option<String>,
}

/// Woher die Werte der Modellgrößen kommen, an die ein Werkzeug gebunden ist (etwa die
/// Bemaßung `distance A B = b`). Ohne Werte gilt die Zeichnung: Gebundene Maße sind frei
/// und zeigen, was gezeichnet ist.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Wertquelle {
    /// Keine Werte: die Zeichnung, wie sie im Text steht.
    #[default]
    Zeichnung,
    /// Die bekannten Werte einer gespeicherten Frage der Datei (ihr Name).
    Frage(String),
    /// Die Werte eines Punkts der Datei (sein Name).
    Punkt(String),
}

/// Ein Werkzeug öffnen: Inhalt, Freiheitsgrade, Ergebnisse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WerkzeugAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Der Name des Werkzeugs.
    pub werkzeug: String,
    /// Woher die Werte gebundener Größen kommen.
    #[serde(default)]
    pub werte: Wertquelle,
}

/// Der Kopf eines Werkzeugs: `<wort> Name [Einheit] "Beschreibung"`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Werkzeugkopf {
    /// Welches Werkzeug.
    pub art: Werkzeugart,
    /// Der Name.
    pub name: String,
    /// Die Einheit, wie sie dasteht (bei zwei Einheiten die für `x`).
    pub einheit: Option<String>,
    /// Die zweite Einheit einer Skizze mit zwei Achseneinheiten (`[m, N/m]`): die für `y`.
    #[serde(default)]
    pub einheit_y: Option<String>,
    /// Die Beschreibung.
    pub beschreibung: Option<String>,
    /// Die Zeile des Kopfs in der Datei, ab 1.
    pub zeile: usize,
    /// Zu jeder Zeile des Abschnitts (ab 0, ohne Kopf, `end`, Leer- und Kommentarzeilen)
    /// ihre Zeile in der Datei (ab 1): für den Sprung in den Code.
    pub zeilen: Vec<usize>,
}

/// Ein Ergebnis des Werkzeugs, das Formeln als `f(Name)` nutzen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Werkzeugergebnis {
    /// Die Funktion (`area`).
    pub funktion: String,
    /// Was es ist, in der Sprache der Anfrage („Fläche“).
    pub beschreibung: String,
    /// Kurzes Formelzeichen zum Lesen (`A`, `I_y`).
    pub zeichen: String,
    /// Der Wert in `einheit`, wenn er sich bilden lässt.
    pub wert: Option<f64>,
    /// Die Einheit.
    pub einheit: String,
    /// Größen des Modells, die das Ergebnis nutzen (`I` in `I = inertia_x(Profil)`).
    #[serde(default)]
    pub nutzer: Vec<String>,
}

/// Eine Meldung des Kerns zu einer Zeile des Werkzeugs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Werkzeugmeldung {
    /// Die Zeile im Abschnitt (ab 0); `None` für den Kopf.
    pub zeile: Option<usize>,
    /// Fehler oder Hinweis.
    pub art: Meldungsart,
    /// Der Satz.
    pub text: String,
}

/// Eine Modellgröße, die ein Werkzeug nennt, mit ihrem Wert aus der [`Wertquelle`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Werkzeugbindung {
    /// Der Name der Größe.
    pub name: String,
    /// Ihre Einheit.
    pub einheit: String,
    /// Ihre Beschreibung.
    pub beschreibung: String,
    /// Ihr Wert (in `einheit`), wenn die Wertquelle einen hat.
    pub wert: Option<f64>,
}

/// Alles, was die Oberfläche zum Bearbeiten eines Werkzeugs braucht.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Werkzeugstand {
    /// Der Kopf.
    pub kopf: Werkzeugkopf,
    /// Der Inhalt, je Werkzeug.
    pub inhalt: Werkzeuginhalt,
    /// Die Ergebnisse mit Werten.
    pub ergebnisse: Vec<Werkzeugergebnis>,
    /// Meldungen zu Zeilen des Abschnitts.
    pub meldungen: Vec<Werkzeugmeldung>,
    /// Die gebundenen Modellgrößen.
    pub bindungen: Vec<Werkzeugbindung>,
    /// Wie viele Freiheitsgrade nach allen Bedingungen offen sind (0: bestimmt).
    pub frei: usize,
    /// Die gespeicherten Fragen der Datei, aus denen Werte kommen können.
    pub fragen: Vec<String>,
    /// Die Punkte der Datei, aus denen Werte kommen können.
    #[serde(default)]
    pub punkte: Vec<String>,
    /// Die Wertquelle, mit der gerechnet ist.
    pub werte: Wertquelle,
    /// Die Werte ließen sich nicht erfüllen (die Lage ist die Zeichnung): warum.
    pub unerfuellbar: Option<String>,
}

/// Der Inhalt eines Werkzeugs, je Werkzeug.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Werkzeuginhalt {
    /// Eine Skizze.
    Skizze(Skizzenbild),
}

impl Werkzeuginhalt {
    /// Ob eine Bedingung schon aus den anderen folgt oder ihnen widerspricht (rot).
    #[must_use]
    pub fn ueberbestimmt(&self) -> bool {
        match self {
            Self::Skizze(b) => {
                b.bedingungen.iter().any(|c| c.ueberbestimmt)
                    || b.elemente
                        .iter()
                        .any(|e| e.bestimmt == Bestimmtheit::Ueberbestimmt)
            }
        }
    }
}

impl Werkzeuginhalt {
    /// Welches Werkzeug.
    #[must_use]
    pub const fn art(&self) -> Werkzeugart {
        match self {
            Self::Skizze(_) => Werkzeugart::Skizze,
        }
    }
}

/// Wie bestimmt ein Element ist (Farbe wie im CAD).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bestimmtheit {
    /// Ganz bestimmt (schwarz).
    Bestimmt,
    /// Noch beweglich (blau).
    Frei,
    /// Widerspricht anderen Bedingungen (rot).
    Ueberbestimmt,
}

/// Ein Punkt der Skizze.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenpunkt {
    /// Name.
    pub name: String,
    /// Lage `[x, y]` in der Einheit der Skizze, gelöst mit den Werten der Wertquelle.
    pub lage: [f64; 2],
    /// Zeile im Abschnitt.
    pub zeile: usize,
    /// Noch beweglich.
    pub frei: bool,
}

/// Die Form eines Elements; Punkte als Platz in [`Skizzenbild::punkte`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Skizzenform {
    /// Strecke.
    Linie {
        /// Anfang.
        anfang: usize,
        /// Ende.
        ende: usize,
    },
    /// Bogen um `mitte` von `anfang` nach `ende`, gegen den Uhrzeiger.
    Bogen {
        /// Mitte.
        mitte: usize,
        /// Anfang.
        anfang: usize,
        /// Ende.
        ende: usize,
    },
    /// Kreis um `mitte` durch `rand`.
    Kreis {
        /// Mitte.
        mitte: usize,
        /// Randpunkt.
        rand: usize,
    },
}

impl Skizzenform {
    /// Die Punkte in der Reihenfolge der Zeile.
    #[must_use]
    pub fn punkte(self) -> Vec<usize> {
        match self {
            Self::Linie { anfang, ende } => vec![anfang, ende],
            Self::Bogen {
                mitte,
                anfang,
                ende,
            } => vec![mitte, anfang, ende],
            Self::Kreis { mitte, rand } => vec![mitte, rand],
        }
    }
}

/// Ein Element der Skizze.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenelement {
    /// Seine Form.
    pub form: Skizzenform,
    /// Hilfslinie: zählt nicht zur Fläche.
    pub konstruktion: bool,
    /// Zeile im Abschnitt.
    pub zeile: usize,
    /// Wie bestimmt.
    pub bestimmt: Bestimmtheit,
}

/// Worauf sich eine Bedingung bezieht; Punkte als Platz in [`Skizzenbild::punkte`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Skizzenbezug {
    /// Ein Punkt.
    Punkt(usize),
    /// Die Gerade durch zwei Punkte.
    Gerade(usize, usize),
    /// Kreis oder Bogen: Mitte und ein Randpunkt.
    Rund {
        /// Mitte.
        mitte: usize,
        /// Randpunkt.
        rand: usize,
    },
}

/// Ein Wert hinter `=` einer Bedingung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Masswert {
    /// Der Text, wie er dasteht (`b`, `40[mm]`, `2*t`).
    pub text: String,
    /// Sein Wert in den Einheiten der Größen, die er nennt, wenn er sich mit der
    /// Wertquelle bilden lässt.
    pub wert: Option<f64>,
}

/// Eine Bedingung der Skizze.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenbedingung {
    /// Ihr Wort (`horizontal`, `distance` …).
    pub wort: String,
    /// Ihre Bezüge.
    pub bezuege: Vec<Skizzenbezug>,
    /// Die Werte hinter `=`.
    pub werte: Vec<Masswert>,
    /// Zeile im Abschnitt.
    pub zeile: usize,
    /// Widerspricht anderen Bedingungen.
    pub ueberbestimmt: bool,
}

/// Eine geschlossene Kontur: Elemente (Platz in [`Skizzenbild::elemente`]) mit Richtung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenkontur {
    /// Die Kanten: Element und `true`, wenn es umgekehrt durchlaufen wird.
    pub kanten: Vec<(usize, bool)>,
    /// Ein Loch.
    pub loch: bool,
}

/// Die Skizze mit gelösten Lagen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenbild {
    /// Die Punkte.
    pub punkte: Vec<Skizzenpunkt>,
    /// Die Elemente.
    pub elemente: Vec<Skizzenelement>,
    /// Die Bedingungen.
    pub bedingungen: Vec<Skizzenbedingung>,
    /// Die geschlossenen Konturen (leer ohne Fläche).
    pub konturen: Vec<Skizzenkontur>,
    /// Schwerpunkt `[x, y]`.
    pub schwerpunkt: Option<[f64; 2]>,
    /// Winkel der ersten Hauptachse gegen `y`, im Bogenmaß.
    pub hauptachse: Option<f64>,
    /// Die gelöste Lage klappt die Skizze um (der Satz des Kerns).
    pub umgeklappt: Option<String>,
    /// Die Laufgrößen, über denen Größen des Modells diese Skizze abtasten (`top(S, z)`),
    /// je Laufgröße, Achse und Bezugspunkt einmal.
    #[serde(default)]
    pub abtastungen: Vec<Skizzenabtastung>,
    /// Die benannten Wege (`path Weg A B C`) der Skizze.
    #[serde(default)]
    pub wege: Vec<Skizzenweg>,
    /// Die Skizze hat einen offenen Linienzug (ein gezeichneter Graph).
    #[serde(default)]
    pub offen: bool,
    /// Die Anmerkungen an Punkten (`note P "Text" ne`).
    #[serde(default)]
    pub anmerkungen: Vec<Skizzenanmerkung>,
}

/// Eine Anmerkung an einem Punkt der Skizze.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenanmerkung {
    /// Der Punkt (Platz in [`Skizzenbild::punkte`]).
    pub punkt: usize,
    /// Der Text.
    pub text: String,
    /// Der Anker: `n`, `ne`, `e`, `se`, `s`, `sw`, `w`, `nw` oder `center`.
    pub anker: String,
    /// Zeile im Abschnitt.
    pub zeile: usize,
}

/// Ein benannter Weg der Skizze: Punkte der Reihe nach, dazwischen je ein Element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenweg {
    /// Name des Wegs.
    pub name: String,
    /// Zeile im Abschnitt.
    pub zeile: usize,
    /// Die Punkte der Reihe nach (Platz in [`Skizzenbild::punkte`]).
    pub punkte: Vec<usize>,
    /// Die Stücke zwischen je zwei Punkten: Element (Platz in [`Skizzenbild::elemente`]) und
    /// `true`, wenn der Weg es von `anfang` nach `ende` durchläuft.
    pub stuecke: Vec<(usize, bool)>,
    /// Die gezeichnete Länge in der Einheit der Skizze.
    pub laenge: f64,
}

/// Die Achse der Zeichnung, entlang der eine Laufgröße die Skizze abtastet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Skizzenachse {
    /// Die x-Achse.
    X,
    /// Die y-Achse.
    Y,
    /// Der Winkel um einen Punkt (`ray`): gegen den Uhrzeiger ab der x-Achse, im Bogenmaß.
    Winkel,
    /// Die Bogenlänge eines Wegs (`x_at(S.Weg, s)` …).
    Weg,
}

/// Eine Laufgröße, die die Skizze abtastet: für das Lineal im Sketcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skizzenabtastung {
    /// Name der Laufgröße.
    pub lauf: String,
    /// Die Achse, entlang der sie läuft.
    pub achse: Skizzenachse,
    /// Der Punkt, ab dem die Stelle zählt; `None`: ab dem Ursprung der Skizze.
    pub bezug: Option<String>,
    /// Wo die Laufgröße null ist, in Koordinaten der Skizze (der Bezugspunkt oder der
    /// Ursprung); `None`, wenn der Bezugspunkt nicht in der Skizze steht.
    pub nullpunkt: Option<f64>,
    /// Anfang und Ende der Spanne der Laufgröße in Koordinaten der Skizze (Einheit der
    /// Skizze, mit dem Bezugspunkt eingerechnet); `None`, wenn sich eine Grenze mit der
    /// Wertquelle nicht bilden lässt (das Lineal zeigt dann die Ausdehnung der Skizze).
    pub spanne: Option<(f64, f64)>,
    /// Die Funktionen, die über ihr abtasten (`top`, `revolve_inertia` …).
    pub funktionen: Vec<String>,
    /// Bei [`Skizzenachse::Weg`]: der Name des Wegs.
    #[serde(default)]
    pub weg: Option<String>,
}

/// Ein Befehl an ein Werkzeug (Umschlag in [`crate::Befehl::Werkzeug`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Werkzeugbefehl {
    /// Zeilen einfügen, wie sie im Abschnitt stehen; der Kern legt jede an ihre Gruppe.
    ZeilenEinfuegen(Vec<String>),
    /// Zeilen entfernen (im Abschnitt, ab 0). Was nur von ihnen lebt (Bedingungen an einem
    /// Punkt, verwaiste Punkte), entfernt das Werkzeug mit.
    Entfernen(Vec<usize>),
    /// Zeilen durch neue ersetzen (im Abschnitt, ab 0), ohne mitzuentfernen; die neue Zeile
    /// kommt an den Platz ihrer Gruppe (etwa `construction line A B` für `line A B`).
    ZeilenErsetzen(Vec<(usize, String)>),
    /// Den Wert hinter `=` einer Zeile setzen: eine Bemaßung an eine Größe binden (`b`) oder
    /// ihr eine Zahl geben (`40[mm]`).
    WertSetzen {
        /// Zeile im Abschnitt.
        zeile: usize,
        /// Der neue Wert.
        wert: String,
    },
    /// Ein Befehl, den nur ein Werkzeug kennt.
    Eigen(Werkzeugeigen),
}

/// Befehle je Werkzeug.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Werkzeugeigen {
    /// Skizze.
    Skizze(Skizzenbefehl),
}

/// Befehle, die nur die Skizze kennt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Skizzenbefehl {
    /// Die Zeichenlage von Punkten setzen (nach dem Ziehen): Name, `y`, `z`.
    Lagen(Vec<(String, f64, f64)>),
    /// Die Achseneinheiten im Kopf setzen: die für `x` und, wenn es eine gibt, die für `y`
    /// (`None`: eine einzige Einheit). Der Kern lehnt ab, was die Skizze dann nicht mehr
    /// lesen kann.
    Einheiten {
        /// Einheit für `x` (bei einer einzigen Einheit die der Skizze).
        x: String,
        /// Einheit für `y`.
        y: Option<String>,
    },
}

/// Was beim Ziehen gefasst ist, je Werkzeug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Werkzeuggriff {
    /// Ein Punkt der Skizze (sein Name).
    Skizzenpunkt(String),
}

/// Ziehen: live lösen, ohne zu speichern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZiehAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Der Name des Werkzeugs.
    pub werkzeug: String,
    /// Woher die Werte gebundener Größen kommen.
    pub werte: Wertquelle,
    /// Was gezogen wird.
    pub griff: Werkzeuggriff,
    /// Wohin, in der Einheit des Werkzeugs.
    pub ziel: [f64; 2],
}

/// Die neue Lage eines Werkzeugs beim Ziehen, je Werkzeug.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Werkzeuglage {
    /// Die Lagen aller Punkte der Skizze in der Reihenfolge von [`Skizzenbild::punkte`].
    Skizze(Vec<[f64; 2]>),
}

/// Antwort auf das Ziehen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZiehAntwort {
    /// Die neue Lage; `None`, wenn keine Lage alle Bedingungen erfüllt (der Griff bleibt).
    pub lage: Option<Werkzeuglage>,
    /// Die Ergebnisse an der neuen Lage.
    pub ergebnisse: Vec<Werkzeugergebnis>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Wörter sind die des Kerns; die Oberfläche öffnet Werkzeuge über sie.
    #[test]
    fn woerter_eindeutig() {
        for a in Werkzeugart::ALLE {
            assert_eq!(Werkzeugart::von(a.wort()), Some(a));
        }
    }
}
