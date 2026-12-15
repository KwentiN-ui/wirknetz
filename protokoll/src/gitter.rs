//! Das Gitter der Punkte eines Modells: Zeilen sind Größen und Auswahlen, Spalten die
//! Punkte, jede Zelle ein Paar `name = wert` einer Zeile `punkt` (Scheibe 4, Teil B).

use serde::{Deserialize, Serialize};

use crate::antwort::GroesseInfo;
use crate::datei::{DateiPfad, Rechenstand};
use crate::diskret::AuswahlInfo;
use crate::kennung::PunktName;

/// Anfrage des Gitters einer Datei (ihre oberste Ebene).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitterAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
}

/// Ein Punkt als Spalte des Gitters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gitterpunkt {
    /// Name.
    pub name: PunktName,
    /// Zeile der Zeile `punkt` im Text, ab 1.
    pub zeile: usize,
}

/// Was eine Zeile des Gitters ist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Gitterart {
    /// Eine Größe (Name oder Pfad `s1.n`), mit Beschreibung, Einheit und Bereich.
    Groesse(GroesseInfo),
    /// Eine Auswahl oder ein Katalog, mit seinen Zeilen.
    Auswahl(AuswahlInfo),
}

impl Gitterart {
    /// Name oder Pfad.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Groesse(g) => g.name.als_str(),
            Self::Auswahl(a) => a.name.als_str(),
        }
    }
}

/// Eine Zelle: der Wert eines Punkts für die Größe der Zeile, wie er im Text steht.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gitterzelle {
    /// Der Wert (die Zahl, wie geschrieben) oder der Name der gewählten Zeile.
    pub text: String,
    /// Stelle des Werts im Text: Zeile und Spalte (ab 1, in Zeichen).
    pub zeile: usize,
    /// Spalte, ab 1.
    pub spalte: usize,
    /// Der Wert liegt außerhalb des Bereichs der Größe (das Lesen meldet es).
    pub ausserhalb: bool,
    /// Der Wert folgt im Punkt aus den übrigen (Rolle Folge des Kerns): Er taugt als
    /// Startwert, nicht als bekannt.
    #[serde(default)]
    pub folge: bool,
    /// Der Punkt ist hier überbestimmt und das Modell ergibt aus seinen Eingängen einen
    /// anderen Wert: dieser Wert.
    #[serde(default)]
    pub modellwert: Option<f64>,
}

/// Eine Zeile des Gitters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gitterzeile {
    /// Die Gruppe: leer für die oberste Ebene, sonst der Pfad des Teils (`s1`, `s1.f`).
    pub gruppe: String,
    /// Größe oder Auswahl.
    pub art: Gitterart,
    /// Je Punkt (in der Reihenfolge der Spalten) die Zelle; `None`: Der Punkt nennt sie
    /// nicht.
    pub zellen: Vec<Option<Gitterzelle>>,
    /// Je Punkt: Nennt er die Größe nicht, ist sie aber durch seine Eingänge schon bestimmt,
    /// ihr Wert (das Gitter zeigt ihn blass; einzutragen bleibt, was hier `None` hat). Leer,
    /// wenn nicht gerechnet (Auswahl, Frist um).
    #[serde(default)]
    pub folgt: Vec<Option<f64>>,
    /// Die Größen-Zeilen (Indizes in [`Punktgitter::zeilen`]), die mit dieser Größe in einem
    /// Block stehen (Nachbarn im Netz). Das Gitter verfolgt sie, um zu zeigen, woraus sich eine
    /// Größe ergibt. Leer für Auswahlen.
    #[serde(default)]
    pub verbunden: Vec<usize>,
    /// Je Punkt: leer, oder `Tabelle = Zeile` der Variantentabelle, deren vom Punkt gewählte
    /// Zeile diese Größe nicht braucht (sie steht nur für andere Zeilen da, etwa `d` für den Kreis, wenn der Punkt
    /// das Rechteck wählt). Das Gitter zeigt die Zelle grau. Leer, wenn kein Punkt so wählt.
    #[serde(default)]
    pub nicht_gebraucht: Vec<String>,
    /// Je Punkt: leer, oder `Tabelle = Zeile`, wenn die vom Punkt gewählte Zeile dieser
    /// Tabelle die Größe setzt, obwohl andere Zeilen sie frei lassen (Spalte mit freien
    /// Zellen): Das Gitter zeigt die Zelle grau und nur lesend.
    #[serde(default)]
    pub gesetzt_von: Vec<String>,
}

/// Das Gitter der Punkte einer Datei.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Punktgitter {
    /// Stand, auf dem das Gitter gelesen ist.
    pub rechenstand: Rechenstand,
    /// Die Punkte als Spalten, in der Reihenfolge des Texts.
    pub punkte: Vec<Gitterpunkt>,
    /// Die Zeilen: zuerst die oberste Ebene, dann je Teil; in jeder Gruppe die Größen und
    /// Auswahlen in der Reihenfolge des Modells. Es stehen alle Größen und Auswahlen da,
    /// die ein Punkt nennt, dazu bei kleinen Modellen alle übrigen (leere Zeilen zum Füllen).
    pub zeilen: Vec<Gitterzeile>,
    /// Größen und Auswahlen des Modells, die nicht als Zeile dastehen (großes Modell): Sie
    /// lassen sich über ihren Namen dazunehmen.
    pub weitere: usize,
    /// Die Kataloge des Modells als Tabellen, nur zum Lesen und zum Wählen einer Zeile
    /// für die Frage (Teil D).
    #[serde(default)]
    pub kataloge: Vec<Gitterkatalog>,
}

/// Ein Katalog oder eine einfache Auswahl im Gitter: seine Zeilen und, je Spalte, die
/// Angaben der Größe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gitterkatalog {
    /// Die Auswahl mit der Tabelle (ohne Tabelle: eine einfache Auswahl).
    pub auswahl: AuswahlInfo,
    /// Je Spalte der Tabelle die Größe (Beschreibung, Einheit); `None`, wenn sie sich nicht
    /// beschreiben lässt.
    pub spalten: Vec<Option<GroesseInfo>>,
    /// Je Zeile die Stellen im Text (für den Sprung in den Code), in der Reihenfolge der
    /// Zeilen; leer, wenn sie nicht bekannt sind.
    #[serde(default)]
    pub stellen: Vec<Katalogzeilenort>,
    /// Die Zellen, wie sie im Text stehen: je Zeile (Reihenfolge der Zeilen) je Spalte der
    /// Text, bei einer Formelspalte die Formel. Leer, wenn der Text nicht bekannt ist.
    #[serde(default)]
    pub zellentexte: Vec<Vec<String>>,
    /// Ob er sich im Gitter bearbeiten lässt (er steht auf der obersten Ebene der Datei).
    #[serde(default)]
    pub bearbeitbar: bool,
}

/// Wo eine Zeile eines Katalogs im Text steht.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Katalogzeilenort {
    /// Zeile und Spalte (ab 1) des Zeilennamens.
    pub name: (usize, usize),
    /// Je Spalte Zeile und Spalte (ab 1) des Werts.
    pub werte: Vec<(usize, usize)>,
}

/// Eine Änderung an einem Katalog oder einer Auswahl der obersten Ebene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Katalogaenderung {
    /// Wert einer Zelle setzen (Text wie getippt; Dezimalkomma geht).
    Zelle {
        /// Der Katalog.
        katalog: String,
        /// Die Zeile.
        zeile: String,
        /// Die Spalte (Name ihrer Größe).
        spalte: String,
        /// Der Wert.
        wert: String,
    },
    /// Eine Zeile anlegen, hinter `nach` oder am Ende; leerer Name: der Dienst wählt einen
    /// freien. Stufentabellen `per Katalog` bekommen die Werte der Zeile davor.
    ZeileAnlegen {
        /// Der Katalog.
        katalog: String,
        /// Name der neuen Zeile.
        name: String,
        /// Je Spalte der Wert (einfache Auswahl: keiner).
        werte: Vec<String>,
        /// Hinter dieser Zeile; `None`: am Ende.
        nach: Option<String>,
    },
    /// Eine Zeile entfernen; Punkte, die sie wählen, verlieren ihre Wahl.
    ZeileEntfernen {
        /// Der Katalog.
        katalog: String,
        /// Die Zeile.
        zeile: String,
    },
    /// Eine Zeile umbenennen, überall, wo sie genannt ist.
    ZeileUmbenennen {
        /// Der Katalog.
        katalog: String,
        /// Die Zeile.
        zeile: String,
        /// Der neue Name.
        neu: String,
    },
    /// Eine Spalte anlegen; die Größe muss es geben.
    SpalteAnlegen {
        /// Der Katalog.
        katalog: String,
        /// Die Größe der Spalte.
        groesse: String,
        /// Je Zeile der Wert.
        werte: Vec<String>,
    },
    /// Eine Spalte entfernen.
    SpalteEntfernen {
        /// Der Katalog.
        katalog: String,
        /// Die Größe der Spalte.
        groesse: String,
    },
    /// Eine Spalte aus der Tabelle lösen: die Größe wird wieder eine eigene `quantity`-Zeile,
    /// und jeder Punkt, der eine Zeile der Tabelle wählt, bekommt den Zahlwert dieser Zeile
    /// (bei Formelzellen bleibt der Punkt leer; die Wahl bleibt stehen).
    SpalteHerausloesen {
        /// Der Katalog.
        katalog: String,
        /// Die Größe der Spalte.
        groesse: String,
    },
    /// Eine Zeile abwandeln: Kopie der Zeile unter neuem, freiem Namen direkt darunter.
    ZeileAbwandeln {
        /// Der Katalog.
        katalog: String,
        /// Die Zeile, die kopiert wird.
        zeile: String,
        /// Name der Kopie; leer: der Dienst wählt einen freien (`S235_2`).
        name: String,
    },
    /// Die Einheit im Kopf einer Spalte setzen (`Re [MPa]`); leer nimmt sie weg. Blanke
    /// Zahlen der Spalte werden umgerechnet, damit ihre Werte bleiben.
    Spalteneinheit {
        /// Der Katalog.
        katalog: String,
        /// Die Spalte (Name ihrer Größe).
        spalte: String,
        /// Die neue Einheit; leer: keine im Kopf.
        einheit: String,
    },
    /// Eine Zeile verschieben: hinter `nach`, `None`: an den Anfang.
    ZeileVerschieben {
        /// Der Katalog.
        katalog: String,
        /// Die Zeile.
        zeile: String,
        /// Hinter diese Zeile; `None`: an den Anfang.
        nach: Option<String>,
    },
    /// Einen Block von Zellen einfügen (etwa aus der Zwischenablage), ab der Zeile `zeile`
    /// und der Spalte `spalte` nach rechts und unten; was über die letzte Zeile hinausgeht,
    /// wird zu neuen Zeilen am Ende (mit freiem Namen, Zellen ohne Wert bekommen die der
    /// Zeile davor). Was über die letzte Spalte hinausgeht, fällt weg. Mit `namen` ist die
    /// erste Zelle jeder Zeile ihr Name: Eine Zeile mit diesem Namen bekommt die Werte, ein
    /// neuer Name wird eine neue Zeile am Ende (dann gilt `zeile` nicht).
    Einfuegen {
        /// Der Katalog.
        katalog: String,
        /// Die erste Zeile; `None`: am Ende neue Zeilen.
        zeile: Option<String>,
        /// Nummer der ersten Spalte, ab 0.
        spalte: usize,
        /// Die Zellen je Zeile.
        zellen: Vec<Vec<String>>,
        /// Die erste Zelle jeder Zeile ist ihr Name.
        #[serde(default)]
        namen: bool,
    },
    /// Einen neuen Katalog anlegen (ohne Spalten: eine einfache Auswahl) mit einer Zeile.
    Neu {
        /// Wunschname; leer: der Dienst wählt einen.
        name: String,
        /// Die Größen der Spalten.
        spalten: Vec<String>,
    },
    /// Einen Parametersatz aus Größen machen: eine Variantentabelle mit diesen Größen als
    /// Spalten und einer Zeile je verschiedenem Wertesatz über alle Punkte; jeder Punkt, der
    /// alle Größen nennt, wählt seine Zeile statt die Werte einzeln zu nennen (Punkte, die
    /// nicht alle nennen, wählen nichts).
    Parametersatz {
        /// Wunschname; leer: der Dienst wählt einen.
        name: String,
        /// Die Größen der Spalten.
        groessen: Vec<String>,
        /// Der Punkt, dessen Zeile zuerst steht; ohne: der erste Punkt.
        punkt: Option<String>,
    },
}

/// Höchstzahl der Größen und Auswahlen, bis zu der das Gitter alle als Zeilen zeigt.
pub const GITTER_ALLE_BIS: usize = 300;

/// Eine Änderung an einem Punkt, wie sie eine Zelle des Gitters schickt. Namen sind Namen
/// der obersten Ebene oder Pfade (`s1.n`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Punktsetzung {
    /// Wert einer Größe setzen (als Text, so wie er im Text stehen soll).
    Wert {
        /// Die Größe.
        groesse: String,
        /// Der Wert.
        wert: String,
    },
    /// Wert einer Größe entfernen.
    OhneWert {
        /// Die Größe.
        groesse: String,
    },
    /// Zeile einer Auswahl wählen.
    Wahl {
        /// Die Auswahl.
        auswahl: String,
        /// Die Zeile.
        zeile: String,
    },
    /// Wahl einer Auswahl entfernen.
    OhneWahl {
        /// Die Auswahl.
        auswahl: String,
    },
}

/// Ein Vorschlag für den Einstieg in eine leere Frage (Scheibe 5, H6): nie gespeichert, ein
/// Klick schreibt nur seine Paare in die Adresse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fragevorschlag {
    /// Die Frage in Worten, etwa „Was folgt am Punkt Entwurf?“.
    pub titel: String,
    /// Was sie bekannt nimmt und was sie sucht, in einem Satz.
    pub erklaerung: String,
    /// Die Paare der Adresse.
    pub abfrage: Vec<(String, String)>,
}

/// Was einem Modell für Vorschläge fehlt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Einstiegsluecke {
    /// Kein Punkt (Werte, an denen gerechnet wird).
    KeinPunkt,
    /// Weder Punkt noch Nachweis.
    KeinPunktKeinNachweis,
}

/// Der Einstieg in eine leere Frage: Vorschläge aus Punkten und Nachweisen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Einstieg {
    /// Zwei bis vier Vorschläge, leer wenn es keine gibt.
    pub vorschlaege: Vec<Fragevorschlag>,
    /// Was für Vorschläge fehlt.
    pub luecke: Option<Einstiegsluecke>,
}
