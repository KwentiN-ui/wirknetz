//! Fehler einer Anfrage, nach Ursache.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::antwort::{Bereich, GroesseInfo, Liste};
use crate::fall::Belegt;
use crate::kennung::{
    BlockName, Blockkennung, FallName, GroesseName, ModellName, PunktName, ReiheName,
};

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
    /// Eine Auswahl.
    Auswahl(crate::AuswahlName),
    /// Eine Zeile einer Auswahl.
    Zeile(crate::Wahl),
}

impl fmt::Display for Kennung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Modell(n) => schreibe!(f, "Modell \"{n}\"", "Model \"{n}\""),
            Self::Groesse(n) => schreibe!(f, "Größe \"{n}\"", "Quantity \"{n}\""),
            Self::Block(n) => write!(f, "Block \"{n}\""),
            Self::Punkt(n) => schreibe!(f, "Punkt \"{n}\"", "Point \"{n}\""),
            Self::Reihe(n) => schreibe!(f, "Datenreihe \"{n}\"", "Data series \"{n}\""),
            Self::Auswahl(n) => schreibe!(f, "Auswahl \"{n}\"", "Choice \"{n}\""),
            Self::Zeile(w) => schreibe!(
                f,
                "Zeile \"{}\" der Auswahl \"{}\"",
                "Row \"{}\" of choice \"{}\"",
                w.zeile,
                w.auswahl
            ),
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

/// Was einer unbestimmten gesuchten Größe fehlt: Vorschläge, welche Größen als bekannt
/// sie festlegen würden, der kleinste zuerst.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fehlt {
    /// Die unbestimmte Größe.
    pub gesucht: GroesseName,
    /// Ihre Beschreibung, leer ohne.
    #[serde(default)]
    pub beschreibung: String,
    /// Je Vorschlag die Größen, die zusammen bekannt sein müssten (mindestens eine).
    pub vorschlaege: Vec<Vec<GroesseInfo>>,
    /// Die Größe gibt es nur mit Zeitspanne: Die Frage ist stationär, und nur Blöcke mit
    /// Stellen- oder Kennwerten über der Zeit bestimmen sie (`s_0`, `s_max`). Abhilfe ist
    /// `span Time = 0..t_end`, nicht ein bekannter Wert.
    #[serde(default)]
    pub nur_mit_spanne: bool,
    /// Variantentabellen, deren Zeile zu wählen ist: Die Größe hängt an einer ihrer
    /// Spalten, und die Frage wählt keine Zeile. Abhilfe ist dann eine Zeile, nicht ein
    /// bekannter Wert.
    #[serde(default)]
    pub zeile_waehlen: Vec<crate::AuswahlName>,
}

/// Fehler einer Anfrage. Jede Variante trägt die betroffenen Kennungen und den deutschen
/// Text aus dem Kern, damit die Oberfläche das Feld markieren kann.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FrageFehler {
    /// Das Modell ist im Dienst, aber nicht geladen.
    ModellNichtGeladen {
        /// Das Modell.
        modell: ModellName,
        /// Grund.
        text: String,
    },
    /// Eine Kennung der Anfrage steht nicht im Modell.
    UnbekannteKennung(Kennung),
    /// Eine bekannte Größe hat noch keinen Wert (leeres Feld).
    WertFehlt {
        /// Die Größe.
        groesse: GroesseName,
        /// Ihre Beschreibung, leer ohne.
        beschreibung: String,
    },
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
        /// Bei einer unbestimmten Frage: was jeder unbestimmten Größe fehlt, mit Vorschlägen
        /// zum Aufnehmen; sonst leer.
        #[serde(default)]
        fehlt: Vec<Fehlt>,
    },
    /// Das Rechnen scheiterte, weil ein bekannter Wert über das Erreichbare hinausgeht; der
    /// Kern nennt, bis wohin er noch lösbar ist.
    NichtErreichbar {
        /// Betroffene Größen und Blöcke.
        betroffen: Betroffen,
        /// Meldung des Kerns.
        text: String,
        /// Das Erreichbare als Daten, etwa für "auf diesen Wert setzen".
        erreichbar: Box<crate::Erreichbarkeit>,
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
    /// Der Löser springt zwischen zwei Fällen eines Fallblocks: Die Lösung des einen liegt im
    /// anderen und umgekehrt. Die gesuchte Stelle liegt im Sprung.
    Fallsprung {
        /// Der Fallblock.
        block: Blockkennung,
        /// Fall am letzten Stand.
        von: FallName,
        /// Fall, in den der nächste Schritt führte.
        nach: FallName,
    },
    /// Kein Fall eines Fallblocks trifft zu.
    KeinFall {
        /// Der Fallblock.
        block: Blockkennung,
        /// Werte der Größen des Blocks an der Stelle.
        werte: Liste<Belegt>,
        /// Der Block hat keinen Fall `else`.
        ohne_sonst: bool,
    },
    /// Eine Größe liegt außerhalb einer Kennlinie, die nicht fortgesetzt wird.
    AusserhalbKennlinie {
        /// Die Kennlinie.
        block: Blockkennung,
        /// Die bekannte Größe.
        groesse: GroesseName,
        /// Ihr Wert.
        wert: f64,
        /// Bereich der Kennlinie für diese Größe.
        bereich: Bereich,
    },
    /// Fallblöcke und Kennlinien im Ausschnitt unterstützt der Abgleich noch nicht.
    FallblockImAbgleich {
        /// Die Fallblöcke und Kennlinien.
        bloecke: Liste<Blockkennung>,
    },
    /// Blöcke unterhalb von Verlauf (Stärke, Waage, Abhängigkeit) im Ausschnitt unterstützt
    /// der Abgleich noch nicht.
    WissensformImAbgleich {
        /// Diese Blöcke.
        bloecke: Liste<Blockkennung>,
    },
    /// Ein Stärke-Block braucht einen Punkt als Bezug, der seine Größen belegt.
    OhneBezug {
        /// Der Stärke-Block.
        block: Blockkennung,
        /// Der Punkt der Frage; `None` ohne Punkt.
        punkt: Option<PunktName>,
        /// Größen des Blocks ohne Wert am Punkt, in der Reihenfolge des Blocks.
        fehlend: Liste<GroesseName>,
        /// Ein Punkt des Modells, der alle Größen des Blocks belegt, falls es einen gibt.
        passend: Option<PunktName>,
    },
    /// Ein bekannter Wert liegt nicht in der Wertemenge seiner Größe.
    NichtInMenge {
        /// Die Größe.
        groesse: GroesseName,
        /// Der Wert.
        wert: f64,
        /// Der nächste erlaubte Wert darunter, falls es ihn gibt.
        darunter: Option<f64>,
        /// Der nächste erlaubte Wert darüber, falls es ihn gibt.
        darueber: Option<f64>,
    },
    /// Eine Auswahl, die der Ausschnitt braucht, hat weder in der Frage noch im Punkt eine
    /// Wahl.
    WahlFehlt {
        /// Die Auswahl.
        auswahl: crate::AuswahlName,
    },
    /// Die Frage wählt eine Zeile einer Variantentabelle, deren Zeile eine andere Tabelle
    /// festlegt (sie ist dort Spalte); gewählt wird dort.
    BestimmteTabelle {
        /// Die festgelegte Tabelle.
        auswahl: crate::AuswahlName,
        /// Die Tabelle, deren Zeile sie festlegt.
        durch: crate::AuswahlName,
    },
    /// Auswahlen und Größen mit Wertemenge im Ausschnitt unterstützt der Abgleich noch
    /// nicht.
    DiskretImAbgleich {
        /// Text des Kerns.
        text: String,
    },
    /// Fehler des Dienstes selbst, nicht der Frage.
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
            | Self::WertFehlt { groesse: g, .. }
            | Self::EingabeIstFormel { groesse: g, .. }
            | Self::WertNichtPositiv { groesse: g, .. }
            | Self::AusserhalbKennlinie { groesse: g, .. }
            | Self::NichtInMenge { groesse: g, .. } => g == name,
            Self::KeinFall { werte, .. } => werte.eintraege().iter().any(|b| &b.groesse == name),
            Self::OhneBezug { fehlend, .. } => fehlend.eintraege().contains(name),
            Self::Struktur { betroffen, .. }
            | Self::NichtErreichbar { betroffen, .. }
            | Self::Rechnen { betroffen, .. }
            | Self::Abgleich { betroffen, .. } => betroffen.groessen.eintraege().contains(name),
            Self::UnbekannteKennung(
                Kennung::Modell(_)
                | Kennung::Block(_)
                | Kennung::Punkt(_)
                | Kennung::Reihe(_)
                | Kennung::Auswahl(_)
                | Kennung::Zeile(_),
            )
            | Self::WahlFehlt { .. }
            | Self::BestimmteTabelle { .. }
            | Self::DiskretImAbgleich { .. }
            | Self::ModellNichtGeladen { .. }
            | Self::Zusatzblock { .. }
            | Self::Fallsprung { .. }
            | Self::FallblockImAbgleich { .. }
            | Self::WissensformImAbgleich { .. }
            | Self::Intern { .. } => false,
        }
    }

    /// `true`, wenn der Fehler diesen Block nennt (des Modells oder Zusatzblock).
    #[must_use]
    pub fn betrifft_block(&self, name: &BlockName) -> bool {
        match self {
            Self::UnbekannteKennung(Kennung::Block(b)) => b == name,
            Self::Struktur { betroffen, .. }
            | Self::NichtErreichbar { betroffen, .. }
            | Self::Rechnen { betroffen, .. }
            | Self::Abgleich { betroffen, .. } => betroffen
                .bloecke
                .eintraege()
                .iter()
                .any(|b| b.name() == name),
            Self::Fallsprung { block, .. }
            | Self::KeinFall { block, .. }
            | Self::AusserhalbKennlinie { block, .. }
            | Self::OhneBezug { block, .. } => block.name() == name,
            Self::FallblockImAbgleich { bloecke } | Self::WissensformImAbgleich { bloecke } => {
                bloecke.eintraege().iter().any(|b| b.name() == name)
            }
            Self::UnbekannteKennung(
                Kennung::Modell(_)
                | Kennung::Groesse(_)
                | Kennung::Punkt(_)
                | Kennung::Reihe(_)
                | Kennung::Auswahl(_)
                | Kennung::Zeile(_),
            )
            | Self::NichtInMenge { .. }
            | Self::WahlFehlt { .. }
            | Self::BestimmteTabelle { .. }
            | Self::DiskretImAbgleich { .. }
            | Self::Zusatzblock { .. }
            | Self::EingabeUnlesbar { .. }
            | Self::WertFehlt { .. }
            | Self::EingabeIstFormel { .. }
            | Self::WertNichtPositiv { .. }
            | Self::ModellNichtGeladen { .. }
            | Self::Intern { .. } => false,
        }
    }
}

impl fmt::Display for FrageFehler {
    #[expect(clippy::too_many_lines, reason = "ein Satz je Fehlerart")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ModellNichtGeladen { modell, text } => {
                schreibe!(
                    f,
                    "Modell \"{modell}\" ist nicht geladen: {text}",
                    "Model \"{modell}\" is not loaded: {text}"
                )
            }
            Self::UnbekannteKennung(kennung) => {
                schreibe!(f, "{kennung} gibt es nicht", "{kennung} does not exist")
            }
            Self::WertFehlt {
                groesse,
                beschreibung,
            } => {
                if beschreibung.is_empty() {
                    schreibe!(f, "{groesse} braucht einen Wert", "{groesse} needs a value")
                } else {
                    schreibe!(
                        f,
                        "{beschreibung} ({groesse}) braucht einen Wert",
                        "{beschreibung} ({groesse}) needs a value"
                    )
                }
            }
            Self::EingabeUnlesbar {
                groesse,
                eingabe,
                text,
            } => schreibe!(
                f,
                "Wert \"{eingabe}\" für {groesse} ist unlesbar: {text}",
                "Value \"{eingabe}\" for {groesse} is unreadable: {text}"
            ),
            Self::EingabeIstFormel {
                groesse, eingabe, ..
            } => schreibe!(
                f,
                "Wert \"{eingabe}\" für {groesse} ist keine Zahl, sondern eine Formel über Größen des Modells",
                "Value \"{eingabe}\" for {groesse} is not a number but a formula over quantities of the model"
            ),
            Self::WertNichtPositiv { groesse, eingabe } => schreibe!(
                f,
                "Wert \"{eingabe}\" für {groesse} muss positiv sein: der Abgleich rechnet mit dem Logarithmus",
                "Value \"{eingabe}\" for {groesse} must be positive: the fit works with the logarithm"
            ),
            Self::Zusatzblock { eingabe, text } => {
                schreibe!(
                    f,
                    "Zusatzblock \"{eingabe}\": {text}",
                    "Extra block \"{eingabe}\": {text}"
                )
            }
            Self::Fallsprung { block, von, nach } => schreibe!(
                f,
                "Keine Lösung: in {block} liegt die Lösung des Falls „{von}“ im Fall „{nach}“ und umgekehrt. Die gesuchte Stelle liegt im Sprung.",
                "No solution: in {block} the solution of case “{von}” lies in case “{nach}” and vice versa. The point sought lies in the jump."
            ),
            Self::KeinFall {
                block,
                werte,
                ohne_sonst,
            } => {
                schreibe!(
                    f,
                    "In {block} trifft kein Fall zu",
                    "No case of {block} applies"
                )?;
                let werte: Vec<String> = werte
                    .eintraege()
                    .iter()
                    .map(|b| format!("{} = {}", b.groesse, b.wert))
                    .collect();
                if !werte.is_empty() {
                    schreibe!(f, " bei {}", " at {}", werte.join(", "))?;
                }
                if *ohne_sonst {
                    f.write_str(t!(
                        ". Der Block hat keinen Fall „else“, der die übrigen Werte abdeckt.",
                        ". The block has no case “else” covering the remaining values."
                    ))
                } else {
                    f.write_str(".")
                }
            }
            Self::AusserhalbKennlinie {
                block,
                groesse,
                wert,
                bereich,
            } => schreibe!(
                f,
                "{groesse} = {wert} liegt außerhalb der Kennlinie {block}, die für {groesse} von {} bis {} reicht.",
                "{groesse} = {wert} lies outside the curve {block}, which covers {groesse} from {} to {}.",
                bereich.unten,
                bereich.oben
            ),
            Self::FallblockImAbgleich { bloecke } => {
                let namen: Vec<String> = bloecke
                    .eintraege()
                    .iter()
                    .map(ToString::to_string)
                    .collect();
                schreibe!(
                    f,
                    "Fallblöcke und Kennlinien im Ausschnitt unterstützt der Abgleich noch nicht: {}",
                    "The fit does not yet support case blocks and curves in the excerpt: {}",
                    namen.join(", ")
                )
            }
            Self::WissensformImAbgleich { bloecke } => schreibe!(
                f,
                "Stärken, Waagen und Abhängigkeiten im Ausschnitt unterstützt der Abgleich noch nicht: {}",
                "The fit does not yet support scalings, balances and dependencies in the excerpt: {}",
                namen(bloecke).join(", ")
            ),
            Self::OhneBezug {
                block,
                punkt,
                fehlend,
                ..
            } => f.write_str(&ohne_bezug(block, punkt.as_ref(), fehlend)),
            Self::NichtInMenge {
                groesse,
                wert,
                darunter,
                darueber,
            } => {
                schreibe!(
                    f,
                    "{groesse} = {wert} ist kein erlaubter Wert",
                    "{groesse} = {wert} is not an allowed value"
                )?;
                match (darunter, darueber) {
                    (Some(a), Some(b)) => schreibe!(
                        f,
                        "; die nächsten sind {a} und {b}",
                        "; the nearest are {a} and {b}"
                    ),
                    (Some(a), None) | (None, Some(a)) => {
                        schreibe!(f, "; der nächste ist {a}", "; the nearest is {a}")
                    }
                    (None, None) => Ok(()),
                }
            }
            Self::WahlFehlt { auswahl } => schreibe!(
                f,
                "Die Auswahl {auswahl} braucht eine Wahl, in der Frage oder im Punkt",
                "The choice {auswahl} needs a pick, in the question or in the point"
            ),
            Self::BestimmteTabelle { auswahl, durch } => schreibe!(
                f,
                "Die Zeile von {auswahl} legt {durch} fest; dort eine Zeile wählen",
                "The row of {auswahl} is set by {durch}; choose a row there"
            ),
            Self::DiskretImAbgleich { text }
            | Self::Struktur { text, .. }
            | Self::NichtErreichbar { text, .. }
            | Self::Rechnen { text, .. }
            | Self::Abgleich { text, .. }
            | Self::Intern { text } => f.write_str(text),
        }
    }
}

/// Die Namen einer Liste als Text.
fn namen<T: fmt::Display>(liste: &Liste<T>) -> Vec<String> {
    liste.eintraege().iter().map(ToString::to_string).collect()
}

/// Satz zu einer Stärke ohne Bezug.
fn ohne_bezug(
    block: &Blockkennung,
    punkt: Option<&PunktName>,
    fehlend: &Liste<GroesseName>,
) -> String {
    let namen = und_liste(&namen(fehlend));
    let satz = t!(
        format!(
            "Der Block {block} ist eine Stärke und braucht einen Punkt als Bezug, der {namen} \
             belegt"
        ),
        format!("The block {block} is a scaling and needs a point as reference that sets {namen}")
    );
    match punkt {
        None => satz,
        Some(p) => t!(
            format!("{satz}; der Punkt {p} belegt nicht alle"),
            format!("{satz}; the point {p} does not set all of them")
        ),
    }
}

/// Namen als Aufzählung: `a`, `a und b`, `a, b und c`.
fn und_liste(namen: &[String]) -> String {
    match namen.split_last() {
        None => String::new(),
        Some((letzter, [])) => letzter.clone(),
        Some((letzter, davor)) => t!(
            format!("{} und {letzter}", davor.join(", ")),
            format!("{} and {letzter}", davor.join(", "))
        ),
    }
}
