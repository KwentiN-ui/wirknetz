//! Gespeicherte Fragen eines Modells: Abschnitte `question` im Text (Scheibe 4, Teil C). Der
//! Die App sieht eine gespeicherte Frage als die Paare der Adresse, die sie stellen.

use serde::{Deserialize, Serialize};

use crate::bestes::Suchvorgabe;
use crate::datei::DateiPfad;
use crate::frage::{Frage, Rolle};
use crate::kennung::{GroesseName, ModellName};

/// Anfrage der gespeicherten Fragen einer Datei.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FragenAnfrage {
    /// Die Datei.
    pub datei: DateiPfad,
}

/// Ein Vorschlag des Kerns, der ein Hindernis behebt: diese Stelle durch `neu` ersetzen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fragekorrektur {
    /// Als Satz, etwa `„Lx“ durch „L“ ersetzen`.
    pub titel: String,
    /// Zeile der Stelle, ab 1.
    pub zeile: usize,
    /// Spalte der Stelle in Zeichen, ab 1.
    pub spalte: usize,
    /// Länge der Stelle in Zeichen.
    pub laenge: usize,
    /// Was dort steht.
    pub alt: String,
    /// Was hin soll.
    pub neu: String,
}

/// Warum eine gespeicherte Frage nicht stellbar ist, mit den Vorschlägen des Kerns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fragehindernis {
    /// Als Satz.
    pub text: String,
    /// Zeile im Text, ab 1.
    pub zeile: usize,
    /// Vorschläge, der ähnlichste zuerst.
    pub korrekturen: Vec<Fragekorrektur>,
    /// Der Name, an dem es hängt (Größe, Block, Punkt, Auswahl), wenn das Hindernis einen
    /// nennt: Ihn kann die Oberfläche aus der Frage nehmen.
    #[serde(default)]
    pub name: Option<String>,
}

/// Eine gespeicherte Frage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GespeicherteFrage {
    /// Name, ein Wort.
    pub name: String,
    /// Beschreibung hinter dem Namen.
    pub beschreibung: Option<String>,
    /// Zeile des Kopfs `question` im Text, ab 1.
    pub zeile: usize,
    /// Die Paare der Adresse, die die Frage stellen (Frage und Vorgabe der Suche).
    pub abfrage: Vec<(String, String)>,
    /// Ob der Kern sie stellen kann.
    pub stellbar: bool,
    /// Warum nicht.
    pub hindernisse: Vec<Fragehindernis>,
}

impl GespeicherteFrage {
    /// Ob die Frage und Vorgabe aus der Adresse dieselbe sind wie diese gespeicherte; freie
    /// Größen zählen nicht, die Reihenfolge der Größen auch nicht.
    #[must_use]
    pub fn gleich(&self, modell: &ModellName, frage: &Frage, vorgabe: &Suchvorgabe) -> bool {
        let paare = self.abfrage.iter().map(|(k, w)| (k.as_str(), w.as_str()));
        let gespeichert = Frage::aus_abfrage(modell.clone(), paare.clone());
        let gespeichert_vorgabe = Suchvorgabe::aus_abfrage(paare);
        // Der Wert einer Achse am Arbeitspunkt (die gewählte Variante) gehört nicht zur
        // gespeicherten Frage.
        let optimiert: Vec<GroesseName> = vorgabe
            .optimiert
            .iter()
            .map(|o| o.groesse.clone())
            .collect();
        vergleichbar(&gespeichert.ohne_achsenwerte(&optimiert))
            == vergleichbar(&frage.ohne_achsenwerte(&optimiert))
            && gespeichert_vorgabe == *vorgabe
    }
}

/// Die Frage ohne freie Größen, die Größen nach Namen geordnet, Zahlen mit Punkt.
fn vergleichbar(frage: &Frage) -> Frage {
    let mut f = frage.clone();
    f.groessen.retain(|e| !matches!(e.rolle, Rolle::Frei));
    for e in &mut f.groessen {
        if let Rolle::Bekannt(w) = &mut e.rolle {
            // Der Wert einer Größe über einem Bereich ist nur der Arbeitswert der übrigen
            // Werkzeuge; gespeichert ist die Spanne.
            *w = if frage.bereich(&e.groesse).is_some() {
                String::new()
            } else {
                crate::frage::dezimalpunkt(w.trim()).into_owned()
            };
        }
    }
    for b in &mut f.bereiche {
        b.von = crate::frage::dezimalpunkt(b.von.trim()).into_owned();
        b.bis = crate::frage::dezimalpunkt(b.bis.trim()).into_owned();
    }
    f.bereiche.sort_by(|a, b| a.groesse.cmp(&b.groesse));
    f.groessen.sort_by(|a, b| a.groesse.cmp(&b.groesse));
    f.nachweise.sort();
    f.wahlen.sort_by(|a, b| a.auswahl.cmp(&b.auswahl));
    f
}
