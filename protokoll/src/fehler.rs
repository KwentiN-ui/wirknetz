//! Fehler einer Anfrage, nach Ursache.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::antwort::Liste;
use crate::kennung::{BlockName, Blockkennung, GroesseName, ModellName, PunktName, ReiheName};

/// Eine Kennung aus der Anfrage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kennung {
    /// Ein Modell.
    Modell(ModellName),
    /// Eine Größe.
    Groesse(GroesseName),
    /// Ein Block.
    Block(BlockName),
    /// Ein Punkt.
    Punkt(PunktName),
    /// Eine Datenreihe.
    Reihe(ReiheName),
}

impl fmt::Display for Kennung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Modell(n) => write!(f, "Modell \"{n}\""),
            Self::Groesse(n) => write!(f, "Größe \"{n}\""),
            Self::Block(n) => write!(f, "Block \"{n}\""),
            Self::Punkt(n) => write!(f, "Punkt \"{n}\""),
            Self::Reihe(n) => write!(f, "Datenreihe \"{n}\""),
        }
    }
}

/// Größen und Blöcke, die ein Fehler betrifft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Betroffen {
    /// Größen.
    pub groessen: Liste<GroesseName>,
    /// Blöcke, mit Herkunft (Modell oder Zusatzblock).
    pub bloecke: Liste<Blockkennung>,
}

/// Fehler einer Anfrage. Jede Variante trägt die betroffenen Kennungen und den deutschen
/// Text aus dem Kern, damit die Oberfläche das Feld markieren kann.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FrageFehler {
    /// Das Modell ist auf dem Server, aber nicht geladen.
    ModellNichtGeladen {
        /// Das Modell.
        modell: ModellName,
        /// Grund.
        text: String,
    },
    /// Eine Kennung der Anfrage steht nicht im Modell.
    UnbekannteKennung(Kennung),
    /// Die Eingabe einer Größe ist keine lesbare Zahl.
    EingabeUnlesbar {
        /// Die Größe.
        groesse: GroesseName,
        /// Die Eingabe.
        eingabe: String,
        /// Meldung des Kerns.
        text: String,
    },
    /// Die Frage ist so nicht lösbar aufgebaut (unbestimmt, überzählig, ...).
    Struktur {
        /// Betroffene Größen und Blöcke.
        betroffen: Betroffen,
        /// Meldung des Kerns.
        text: String,
    },
    /// Das Rechnen am Ort scheiterte.
    Rechnen {
        /// Betroffene Größen und Blöcke.
        betroffen: Betroffen,
        /// Meldung des Kerns.
        text: String,
    },
    /// Die Eingabe einer bekannten Größe ist keine Zahl, aber eine Formel über Größen des
    /// Modells. Die Oberfläche bietet an, sie als Zusatzblock zu übernehmen und die Größe
    /// frei zu setzen.
    EingabeIstFormel {
        /// Die Größe.
        groesse: GroesseName,
        /// Die Eingabe.
        eingabe: String,
        /// Der vorgeschlagene Zusatzblock, etwa `Formel h: h = 0.175*b`.
        zusatz: String,
    },
    /// Ein fester Wert oder Startwert ist lesbar, aber nicht positiv und endlich. Der Abgleich
    /// rechnet in `ln`.
    WertNichtPositiv {
        /// Die Größe.
        groesse: GroesseName,
        /// Die Eingabe.
        eingabe: String,
    },
    /// Die Angaben eines Abgleichs passen nicht zusammen (Rollen, freie Größen, Unschärfen).
    Abgleich {
        /// Betroffene Größen.
        betroffen: Betroffen,
        /// Meldung des Kerns.
        text: String,
    },
    /// Ein Zusatzblock der Frage ist nicht lesbar oder passt nicht (Name doppelt, Name
    /// eines Modellblocks, Größe unbekannt, kein Vergleich).
    Zusatzblock {
        /// Die Eingabe des Zusatzblocks, wie in der Frage.
        eingabe: String,
        /// Meldung des Kerns.
        text: String,
    },
    /// Fehler des Servers selbst, nicht der Frage.
    Intern {
        /// Meldung.
        text: String,
    },
}

impl FrageFehler {
    /// `true`, wenn der Fehler diese Größe nennt. Damit markiert die Oberfläche das Feld.
    #[must_use]
    pub fn betrifft_groesse(&self, name: &GroesseName) -> bool {
        match self {
            Self::UnbekannteKennung(Kennung::Groesse(g))
            | Self::EingabeUnlesbar { groesse: g, .. }
            | Self::EingabeIstFormel { groesse: g, .. }
            | Self::WertNichtPositiv { groesse: g, .. } => g == name,
            Self::Struktur { betroffen, .. }
            | Self::Rechnen { betroffen, .. }
            | Self::Abgleich { betroffen, .. } => betroffen.groessen.eintraege().contains(name),
            Self::UnbekannteKennung(
                Kennung::Modell(_) | Kennung::Block(_) | Kennung::Punkt(_) | Kennung::Reihe(_),
            )
            | Self::ModellNichtGeladen { .. }
            | Self::Zusatzblock { .. }
            | Self::Intern { .. } => false,
        }
    }

    /// `true`, wenn der Fehler diesen Block nennt (des Modells oder Zusatzblock).
    #[must_use]
    pub fn betrifft_block(&self, name: &BlockName) -> bool {
        match self {
            Self::UnbekannteKennung(Kennung::Block(b)) => b == name,
            Self::Struktur { betroffen, .. }
            | Self::Rechnen { betroffen, .. }
            | Self::Abgleich { betroffen, .. } => betroffen
                .bloecke
                .eintraege()
                .iter()
                .any(|b| b.name() == name),
            Self::UnbekannteKennung(
                Kennung::Modell(_) | Kennung::Groesse(_) | Kennung::Punkt(_) | Kennung::Reihe(_),
            )
            | Self::Zusatzblock { .. }
            | Self::EingabeUnlesbar { .. }
            | Self::EingabeIstFormel { .. }
            | Self::WertNichtPositiv { .. }
            | Self::ModellNichtGeladen { .. }
            | Self::Intern { .. } => false,
        }
    }
}

impl fmt::Display for FrageFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ModellNichtGeladen { modell, text } => {
                write!(f, "Modell \"{modell}\" ist nicht geladen: {text}")
            }
            Self::UnbekannteKennung(kennung) => write!(f, "{kennung} gibt es nicht"),
            Self::EingabeUnlesbar {
                groesse,
                eingabe,
                text,
            } => write!(f, "Wert \"{eingabe}\" für {groesse} ist unlesbar: {text}"),
            Self::EingabeIstFormel {
                groesse, eingabe, ..
            } => write!(
                f,
                "Wert \"{eingabe}\" für {groesse} ist keine Zahl, sondern eine Formel über Größen des Modells"
            ),
            Self::WertNichtPositiv { groesse, eingabe } => write!(
                f,
                "Wert \"{eingabe}\" für {groesse} muss positiv sein: der Abgleich rechnet mit dem Logarithmus"
            ),
            Self::Zusatzblock { eingabe, text } => {
                write!(f, "Zusatzblock \"{eingabe}\": {text}")
            }
            Self::Struktur { text, .. }
            | Self::Rechnen { text, .. }
            | Self::Abgleich { text, .. }
            | Self::Intern { text } => f.write_str(text),
        }
    }
}
