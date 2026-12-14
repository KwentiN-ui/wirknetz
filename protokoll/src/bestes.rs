//! Frageart "Bestes": lokale Optimierung vom Arbeitspunkt aus. Die Optimierung ist die
//! gewöhnliche Frage mit einem Ziel und optimierten Größen; ihr Ergebnis ist ein Vorschlag
//! für einen neuen Arbeitspunkt, der nichts ändert, bis man ihn übernimmt.
//!
//! In der Adresse: `ziel=m_ges:kleinstes`, je optimierte Größe `variiert=h` oder mit
//! Suchbereich `variiert=L:0.1..0.4` (der Schlüssel `frei` gehört der Rolle
//! [`crate::Rolle::Frei`]), je Auslegungsfall
//! `auslegungsfall=schwer:Q=20000,L=28`, und `suche=1`, solange der Vorschlag gezeigt wird.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    AuswahlName, Bereich, Blockkennung, Einfluss, FallName, Frage, FrageFehler, GroesseName,
    Nachweiswert, Rand, Verzeichnis,
};

/// Schlüssel des Ziels im Abfrageteil, Wert `Größe:kleinstes` oder `Größe:groesstes`.
pub const ZIEL_SCHLUESSEL: &str = "ziel";
/// Schlüssel einer optimierten Größe der Suche (mehrfach), Wert `Größe` oder
/// `Größe:von..bis`.
pub const VARIIERT_SCHLUESSEL: &str = "variiert";
/// Schlüssel eines Auslegungsfalls (mehrfach), Wert `Name:Größe=Wert,Größe=Wert`.
pub const AUSLEGUNGSFALL_SCHLUESSEL: &str = "auslegungsfall";

/// Name des Auslegungsfalls, der der Arbeitspunkt selbst ist; er steht immer zuerst, und in ihm
/// zählt das Ziel.
pub const ARBEITSPUNKT: &str = "Arbeitspunkt";

/// Kleinstes oder größtes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Zielrichtung {
    /// Möglichst klein.
    Kleinstes,
    /// Möglichst groß.
    Groesstes,
}

impl Zielrichtung {
    /// Wort in der Adresse.
    #[must_use]
    pub fn als_wort(self) -> &'static str {
        match self {
            Self::Kleinstes => "kleinstes",
            Self::Groesstes => "groesstes",
        }
    }

    /// Richtung aus ihrem Wort in der Adresse.
    #[must_use]
    pub fn aus_wort(w: &str) -> Option<Self> {
        match w {
            "kleinstes" => Some(Self::Kleinstes),
            "groesstes" | "größtes" => Some(Self::Groesstes),
            _ => None,
        }
    }
}

impl fmt::Display for Zielrichtung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Kleinstes => t!("kleinstes", "smallest"),
            Self::Groesstes => t!("größtes", "largest"),
        })
    }
}

/// Ein benannter Auslegungsfall: Werte bekannter, nicht optimierter Größen, die vom Arbeitspunkt
/// abweichen. Werte als Text wie eingegeben.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Auslegungsfall {
    /// Name, etwa `schwer`.
    pub name: String,
    /// Abweichende Werte.
    pub werte: Vec<(GroesseName, String)>,
}

impl Auslegungsfall {
    /// Wert in der Adresse: `schwer:Q=20000,L=28`.
    #[must_use]
    pub fn als_wert(&self) -> String {
        let werte = self
            .werte
            .iter()
            .map(|(g, w)| format!("{g}={w}"))
            .collect::<Vec<_>>()
            .join(",");
        format!("{}:{werte}", self.name)
    }

    /// Auslegungsfall aus seinem Wert in der Adresse; `None` ohne Namen. Paare ohne `=` werden
    /// übergangen.
    #[must_use]
    pub fn aus_wert(w: &str) -> Option<Self> {
        let (name, rest) = w.split_once(':').unwrap_or((w, ""));
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let werte = rest
            .split(',')
            .filter_map(|p| {
                let (g, x) = p.split_once('=')?;
                let g = g.trim();
                (!g.is_empty()).then(|| (GroesseName::neu(g), x.trim().to_owned()))
            })
            .collect();
        Some(Self {
            name: name.to_owned(),
            werte,
        })
    }
}

/// Eine Größe, die die Suche verändern darf, mit ihrem Suchbereich aus der Frage. Ohne
/// Suchbereich gilt der Bereich im Modell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Optimiert {
    /// Die Größe, bekannt in der Frage.
    pub groesse: GroesseName,
    /// Wie weit die Suche gehen darf; wird im Kern geprüft.
    pub suchbereich: Option<Bereich>,
}

impl Optimiert {
    /// Ohne Suchbereich.
    #[must_use]
    pub fn ohne_bereich(groesse: GroesseName) -> Self {
        Self {
            groesse,
            suchbereich: None,
        }
    }

    /// Wert in der Adresse: `L` oder `L:0.1..0.4`.
    #[must_use]
    pub fn als_wert(&self) -> String {
        match self.suchbereich {
            None => self.groesse.to_string(),
            Some(b) => format!("{}:{}..{}", self.groesse, b.unten, b.oben),
        }
    }

    /// Aus dem Wert in der Adresse; `None` ohne Namen. Ein unlesbarer Bereich zählt als
    /// keiner.
    #[must_use]
    pub fn aus_wert(w: &str) -> Option<Self> {
        let (name, rest) = w.split_once(':').unwrap_or((w, ""));
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let suchbereich = rest.split_once("..").and_then(|(u, o)| {
            let (unten, oben) = (u.trim().parse::<f64>().ok()?, o.trim().parse::<f64>().ok()?);
            (unten.is_finite() && oben.is_finite()).then_some(Bereich { unten, oben })
        });
        Some(Self {
            groesse: GroesseName::neu(name),
            suchbereich,
        })
    }
}

/// Was die Suche will: Ziel, Richtung, optimierte Größen, Auslegungsfälle. Steht in der Adresse
/// neben der Frage.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Suchvorgabe {
    /// Ziel und Richtung; ohne Ziel ist die Frage gewöhnlich.
    pub ziel: Option<(GroesseName, Zielrichtung)>,
    /// Optimierte Größen in der Reihenfolge der Angabe, je höchstens einmal.
    pub optimiert: Vec<Optimiert>,
    /// Weitere Auslegungsfälle nach dem Arbeitspunkt.
    pub auslegungsfaelle: Vec<Auslegungsfall>,
}

impl Suchvorgabe {
    /// Liest die Vorgabe aus den Paaren des Abfrageteils; andere Schlüssel werden
    /// übergangen.
    #[must_use]
    pub fn aus_abfrage<'a>(paare: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut v = Self::default();
        for (k, w) in paare {
            match k {
                ZIEL_SCHLUESSEL => {
                    v.ziel = w.split_once(':').and_then(|(g, r)| {
                        let g = g.trim();
                        let r = Zielrichtung::aus_wort(r.trim())?;
                        (!g.is_empty()).then(|| (GroesseName::neu(g), r))
                    });
                }
                VARIIERT_SCHLUESSEL => {
                    if let Some(o) = Optimiert::aus_wert(w)
                        && !v.optimiert.iter().any(|x| x.groesse == o.groesse)
                    {
                        v.optimiert.push(o);
                    }
                }
                AUSLEGUNGSFALL_SCHLUESSEL => v.auslegungsfaelle.extend(Auslegungsfall::aus_wert(w)),
                _ => {}
            }
        }
        v
    }

    /// Die Vorgabe als Paare des Abfrageteils.
    #[must_use]
    pub fn als_abfrage(&self) -> Vec<(&'static str, String)> {
        let mut paare = Vec::new();
        if let Some((g, r)) = &self.ziel {
            paare.push((ZIEL_SCHLUESSEL, format!("{g}:{}", r.als_wort())));
        }
        paare.extend(
            self.optimiert
                .iter()
                .map(|o| (VARIIERT_SCHLUESSEL, o.als_wert())),
        );
        paare.extend(
            self.auslegungsfaelle
                .iter()
                .map(|l| (AUSLEGUNGSFALL_SCHLUESSEL, l.als_wert())),
        );
        paare
    }
}

/// Anfrage nach dem Besten: die gewöhnliche Frage und die Vorgabe der Suche.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BestesAnfrage {
    /// Die Frage; ihre Belegung ist der Arbeitspunkt.
    pub frage: Frage,
    /// Das Ziel, eine gesuchte Größe der Frage.
    pub ziel: GroesseName,
    /// Kleinstes oder größtes.
    pub richtung: Zielrichtung,
    /// Optimierte Größen, bekannt in der Frage, je mit Suchbereich.
    pub optimiert: Vec<Optimiert>,
    /// Weitere Auslegungsfälle; der Arbeitspunkt gilt immer als erster.
    pub auslegungsfaelle: Vec<Auslegungsfall>,
}

/// Woher ein Rand der Suche stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Randherkunft {
    /// Aus dem Bereich der Größe im Modell.
    Modell,
    /// Aus dem Suchbereich der Frage.
    Frage,
}

/// Ein Rand der Suche, an dem eine optimierte Größe liegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Suchrand {
    /// Welcher Rand.
    pub rand: Rand,
    /// Woher er stammt.
    pub herkunft: Randherkunft,
}

/// Eine optimierte Größe vor und nach der Suche.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Freiwert {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Wert am Arbeitspunkt; fehlt, wenn er sie nicht belegt (dann startet die Suche nur
    /// aus dem Raster).
    pub vorher: Option<f64>,
    /// Wert am Vorschlag.
    pub nachher: f64,
    /// Rand der Suche, an dem sie am Vorschlag liegt.
    pub am_rand: Option<Suchrand>,
}

/// Stand eines Nachweises am Vorschlag im maßgebenden Auslegungsfall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vorschlagsnachweis {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Der maßgebende Auslegungsfall: der mit der größten Auslastung oder dem kleinsten Abstand.
    pub auslegungsfall: String,
    /// Auslastung oder Abstand.
    pub wert: Nachweiswert,
}

/// Wofür ein Ergebnis gilt; der Kern behauptet nie ein globales Optimum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Guete {
    /// Das beste aus Suchen von mehreren Starts (Raster im Suchbereich, dazu der
    /// Arbeitspunkt, wenn er die optimierten Größen belegt).
    BestesVonStarts {
        /// Zahl der Starts.
        starts: usize,
        /// Davon gelaufen (lösbar).
        gelaufen: usize,
        /// Davon zulässig geendet.
        zulaessig: usize,
        /// Zahl verschiedener zulässiger Ergebnisse (anderes Ziel oder anderer Ort).
        verschiedene: usize,
    },
}

impl fmt::Display for Guete {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BestesVonStarts { starts, .. } => {
                schreibe!(f, "bestes von {starts} Starts", "best of {starts} starts")
            }
        }
    }
}

/// Ort eines Ergebnisses: freie Größen, Ziel vorher und nachher, Aufwand, Nachweise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vorschlag {
    /// Die optimierten Größen.
    pub frei: Vec<Freiwert>,
    /// Ziel am Arbeitspunkt; fehlt, wenn er die optimierten Größen nicht belegt.
    pub ziel_vorher: Option<f64>,
    /// Ziel am Vorschlag.
    pub ziel_nachher: f64,
    /// `true`, wenn alle Nachweise in allen Auslegungsfällen erfüllt sind.
    pub zulaessig: bool,
    /// Am Arbeitspunkt verletzte Nachweise je Auslegungsfall; leer, wenn er zulässig ist.
    pub start_verletzt: Vec<Verletzt>,
    /// Zahl der Schritte.
    pub schritte: usize,
    /// Zahl der Lösungen des Netzes.
    pub loesungen: u64,
    /// Wofür das Ergebnis gilt.
    pub guete: Guete,
    /// Die weiteren verschiedenen zulässigen Zielwerte, vom besten her geordnet (höchstens
    /// sieben).
    pub weitere: Vec<f64>,
    /// Optimierte Größen, die am besten Ziel nicht eindeutig bestimmt sind: Das Ziel liegt an
    /// mehreren Orten, die sich in ihnen unterscheiden; gezeigt ist der dem Arbeitspunkt
    /// nächste. Leer, wenn der Ort eindeutig ist.
    #[serde(default)]
    pub mehrdeutig: Vec<GroesseName>,
    /// Optimierte Größen, deren Wert am Arbeitspunkt außerhalb ihres Suchbereichs liegt; dann
    /// gibt es kein „vorher“.
    #[serde(default)]
    pub start_ausserhalb: Vec<GroesseName>,
    /// Alle Nachweise am Vorschlag, je im maßgebenden Auslegungsfall.
    pub nachweise: Vec<Vorschlagsnachweis>,
}

/// Woran die Lösbarkeit jenseits des Ergebnisses scheitert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Loesbarkeitsgrenze {
    /// Eine Unbekannte erreicht dort den Rand ihres Bereichs.
    Bereich {
        /// Die Unbekannte.
        groesse: GroesseName,
        /// Welcher Rand.
        rand: Rand,
    },
    /// Ein anderer Grund, als Fehler des Rechnens.
    Fehler(FrageFehler),
}

/// Etwas, das das Ergebnis festhält.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Bindend {
    /// Ein Nachweis an seiner Grenze; Preis: Einfluss seiner Grenze auf das Ziel.
    Nachweis {
        /// Der Nachweis.
        block: Blockkennung,
        /// Der Auslegungsfall.
        auslegungsfall: String,
        /// Einfluss der Grenze auf das Ziel.
        preis: Einfluss,
    },
    /// Eine optimierte Größe am Rand der Suche; Preis: Einfluss des Rands auf das Ziel.
    Rand {
        /// Die optimierte Größe.
        groesse: GroesseName,
        /// Welcher Rand.
        rand: Rand,
        /// Ob der Rand aus dem Modell oder aus dem Suchbereich der Frage stammt.
        herkunft: Randherkunft,
        /// Wert des Rands.
        wert: f64,
        /// Einfluss des Rands auf das Ziel.
        preis: Einfluss,
    },
    /// Ein Fallwechsel, jenseits dessen das Ziel nicht besser wird.
    Fallgrenze {
        /// Der Fallblock.
        block: Blockkennung,
        /// Der Auslegungsfall.
        auslegungsfall: String,
        /// Fall am Ergebnis.
        fall: FallName,
        /// Fall jenseits der Grenze.
        nachbar: FallName,
    },
    /// Jenseits hat das Netz keine Lösung; ohne Preis.
    Loesbarkeit {
        /// Der Auslegungsfall.
        auslegungsfall: String,
        /// Der Grund.
        grenze: Loesbarkeitsgrenze,
    },
}

/// Ein am Ergebnis verletzter Nachweis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verletzt {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Der Auslegungsfall.
    pub auslegungsfall: String,
    /// Auslastung oder Abstand.
    pub wert: Nachweiswert,
}

/// Ergebnis einer Suche.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BestesErgebnis {
    /// Ein lokal bester zulässiger Ort und was ihn festhält.
    Gefunden {
        /// Der Vorschlag.
        vorschlag: Vorschlag,
        /// Was das Ergebnis festhält, je mit Preis.
        bindend: Vec<Bindend>,
    },
    /// Kein Ort in der Nähe erfüllt alle Nachweise: der Ort kleinster Verletzung.
    NichtErfuellbar {
        /// Der Ort kleinster Verletzung.
        vorschlag: Vorschlag,
        /// Die dort verletzten Nachweise.
        verletzt: Vec<Verletzt>,
    },
    /// Nach der Höchstzahl der Schritte nicht zu Ende gerechnet: bester Stand bisher.
    Schrittgrenze {
        /// Der beste Stand.
        vorschlag: Vorschlag,
    },
    /// Nach der Zeitgrenze des Dienstes abgebrochen: bester Stand bisher.
    Abgebrochen {
        /// Der beste Stand.
        vorschlag: Vorschlag,
        /// Die Zeitgrenze in Sekunden.
        sekunden: f64,
    },
}

impl BestesErgebnis {
    /// Der Vorschlag jeder Variante.
    #[must_use]
    pub fn vorschlag(&self) -> &Vorschlag {
        match self {
            Self::Gefunden { vorschlag, .. }
            | Self::NichtErfuellbar { vorschlag, .. }
            | Self::Schrittgrenze { vorschlag }
            | Self::Abgebrochen { vorschlag, .. } => vorschlag,
        }
    }
}

/// Antwort auf eine [`BestesAnfrage`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BestesAntwort {
    /// Stand des Modellordners, auf dem gerechnet ist, und ob das Modell dort Fehler hat
    /// (dann ist mit seinem letzten guten Stand gerechnet).
    pub rechenstand: crate::Rechenstand,
    /// Das Ziel.
    pub ziel: GroesseName,
    /// Kleinstes oder größtes.
    pub richtung: Zielrichtung,
    /// Die Auslegungsfälle, der Arbeitspunkt zuerst.
    pub auslegungsfaelle: Vec<String>,
    /// Das Ergebnis.
    pub ergebnis: BestesErgebnis,
    /// Angaben zu allen genannten Größen und Blöcken.
    pub verzeichnis: Verzeichnis,
}

/// Fehler einer Suche nach dem Besten, je eine Variante je Fehler des Kerns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BestesFehler {
    /// Die Frage selbst ist fehlerhaft.
    Frage(Box<FrageFehler>),
    /// Keine freie Größe angegeben.
    KeineFreieGroesse,
    /// Das Ziel ist keine gesuchte Größe der Frage.
    ZielNichtGesucht {
        /// Das Ziel.
        ziel: GroesseName,
    },
    /// Eine freie Größe ist in der Frage nicht bekannt.
    FreieNichtBekannt {
        /// Die Größe.
        groesse: GroesseName,
    },
    /// Eine optimierte Größe hat weder einen Bereich im Modell noch einen Suchbereich.
    FreieOhneBereich {
        /// Die Größe.
        groesse: GroesseName,
    },
    /// Eine freie Größe hat im Modell einen nach einer Seite offenen Bereich (`0..`) und
    /// keinen Suchbereich.
    FreieBereichOffen {
        /// Die Größe.
        groesse: GroesseName,
    },
    /// Ein Suchbereich ist keiner: eine Grenze nicht endlich oder „von“ nicht kleiner als
    /// „bis“.
    SuchbereichUngueltig {
        /// Die Größe.
        groesse: GroesseName,
        /// Der Suchbereich.
        suchbereich: Bereich,
    },
    /// Der Suchbereich einer positiven Größe reicht bis null oder darunter.
    SuchbereichNichtPositiv {
        /// Die Größe.
        groesse: GroesseName,
        /// Der Suchbereich.
        suchbereich: Bereich,
    },
    /// Suchbereich und Bereich im Modell haben keinen gemeinsamen Teil.
    SuchbereichAusserhalbModell {
        /// Die Größe.
        groesse: GroesseName,
        /// Der Suchbereich.
        suchbereich: Bereich,
        /// Der Bereich im Modell; eine Seite darf offen sein.
        modell: crate::Grenzen,
    },
    /// Eine Größe ist mit verschiedenen Suchbereichen genannt.
    SuchbereichDoppelt {
        /// Die Größe.
        groesse: GroesseName,
    },
    /// Eine freie Größe ist diskret (Wertemenge oder Spalte einer Variantentabelle): Die
    /// stetige Suche nimmt sie nicht, die Variantenanfrage zählt sie als Achse auf.
    FreieIstAchse {
        /// Die Größe.
        groesse: GroesseName,
        /// Die Variantentabelle, wenn die Größe eine ihrer Spalten ist.
        tabelle: Option<AuswahlName>,
    },
    /// Das Ziel hängt von keiner freien Größe ab.
    ZielOhneFreie {
        /// Das Ziel.
        ziel: GroesseName,
    },
    /// Auf dem Weg zum Ziel oder zu einem Nachweis liegen Blöcke unterhalb von Stärke.
    UnterStaerke {
        /// Die Blöcke.
        bloecke: Vec<Blockkennung>,
    },
    /// Der Arbeitspunkt ist nicht lösbar.
    Arbeitspunkt(Box<FrageFehler>),
    /// Ein Nachweis ist am Arbeitspunkt nicht auswertbar.
    NachweisAmArbeitspunkt {
        /// Meldung des Kerns.
        text: String,
    },
    /// Kein Start der Suche war lösbar.
    KeinStartLoesbar {
        /// Zahl der Starts.
        starts: usize,
        /// Fehler des ersten Starts.
        erster: Box<BestesFehler>,
    },
    /// Ein Auslegungsfall belegt eine freie Größe.
    AuslegungsfallBelegtFreie {
        /// Der Auslegungsfall.
        auslegungsfall: String,
        /// Die Größe.
        groesse: GroesseName,
    },
    /// Ein Auslegungsfall belegt eine Größe, die in der Frage nicht bekannt ist.
    AuslegungsfallBelegtUnbekannte {
        /// Der Auslegungsfall.
        auslegungsfall: String,
        /// Die Größe.
        groesse: GroesseName,
    },
    /// Ein Wert eines Auslegungsfalls ist keine Zahl.
    AuslegungsfallUnlesbar {
        /// Der Auslegungsfall.
        auslegungsfall: String,
        /// Die Größe.
        groesse: GroesseName,
        /// Die Eingabe.
        eingabe: String,
    },
    /// Zwei Auslegungsfälle tragen denselben Namen.
    AuslegungsfallDoppelt {
        /// Der Name.
        auslegungsfall: String,
    },
    /// Der Arbeitspunkt ist in einem Auslegungsfall nicht lösbar.
    AuslegungsfallNichtLoesbar {
        /// Der Auslegungsfall.
        auslegungsfall: String,
        /// Der Fehler.
        fehler: Box<FrageFehler>,
    },
    /// Eine innere Annahme ist verletzt.
    Intern {
        /// Beschreibung.
        text: String,
    },
}

impl BestesFehler {
    /// Satz der Fehler eines Auslegungsfalls.
    fn auslegungsfall_satz(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AuslegungsfallBelegtFreie {
                auslegungsfall,
                groesse,
            } => schreibe!(
                f,
                "Auslegungsfall {auslegungsfall} belegt die optimierte Größe {groesse}; ein Auslegungsfall ändert \
                 nur bekannte, nicht optimierte Größen.",
                "Design case {auslegungsfall} sets the optimised quantity {groesse}; a design case only \
                 changes known, non-optimised quantities."
            ),
            Self::AuslegungsfallBelegtUnbekannte {
                auslegungsfall,
                groesse,
            } => schreibe!(
                f,
                "Auslegungsfall {auslegungsfall} belegt {groesse}, das in der Frage nicht bekannt ist.",
                "Design case {auslegungsfall} sets {groesse}, which is not known in the question."
            ),
            Self::AuslegungsfallUnlesbar {
                auslegungsfall,
                groesse,
                eingabe,
            } => schreibe!(
                f,
                "Auslegungsfall {auslegungsfall}: „{eingabe}“ ist keine Zahl für {groesse}.",
                "Design case {auslegungsfall}: “{eingabe}” is not a number for {groesse}."
            ),
            Self::AuslegungsfallDoppelt { auslegungsfall } => {
                schreibe!(
                    f,
                    "Zwei Auslegungsfälle heißen {auslegungsfall}.",
                    "Two design cases are called {auslegungsfall}."
                )
            }
            Self::AuslegungsfallNichtLoesbar {
                auslegungsfall,
                fehler,
            } => schreibe!(
                f,
                "Der Arbeitspunkt ist im Auslegungsfall {auslegungsfall} nicht lösbar: {fehler}",
                "The working point cannot be solved in design case {auslegungsfall}: {fehler}"
            ),
            _ => Ok(()),
        }
    }
}

impl fmt::Display for BestesFehler {
    #[expect(
        clippy::too_many_lines,
        reason = "ein Satz je Fehlerart in beiden Sprachen"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frage(e) => write!(f, "{e}"),
            Self::KeineFreieGroesse => f.write_str(t!(
                "Keine optimierte Größe: Setze den Haken „optimieren“ an einer bekannten Größe.",
                "No optimised quantity: tick “optimise” on a known quantity."
            )),
            Self::ZielNichtGesucht { ziel } => {
                schreibe!(
                    f,
                    "Das Ziel {ziel} ist keine gesuchte Größe der Frage.",
                    "The goal {ziel} is not a sought quantity of the question."
                )
            }
            Self::FreieNichtBekannt { groesse } => {
                schreibe!(
                    f,
                    "{groesse} soll optimiert werden, ist aber keine bekannte Größe der Frage.",
                    "{groesse} is to be optimised but is not a known quantity of the question."
                )
            }
            Self::FreieBereichOffen { groesse } => schreibe!(
                f,
                "Suchbereich für {groesse} angeben: Der Bereich im Modell ist zu einer Seite \
                 offen, und die Suche muss wissen, wie weit sie gehen darf.",
                "Give a search range for {groesse}: the range in the model is open on one \
                 side, and the search must know how far it may go."
            ),
            Self::FreieOhneBereich { groesse } => schreibe!(
                f,
                "Suchbereich für {groesse} angeben: Das Modell nennt keinen Bereich, und die \
                 Suche muss wissen, wie weit sie gehen darf.",
                "Give a search range for {groesse}: the model names no range, and the \
                 search must know how far it may go."
            ),
            Self::SuchbereichUngueltig {
                groesse,
                suchbereich,
            } => schreibe!(
                f,
                "Der Suchbereich von {groesse} ({} bis {}) ist keiner: „von“ muss kleiner als \
                 „bis“ sein.",
                "The search range of {groesse} ({} to {}) is empty: “from” must be less than \
                 “to”.",
                suchbereich.unten,
                suchbereich.oben
            ),
            Self::SuchbereichNichtPositiv {
                groesse,
                suchbereich,
            } => schreibe!(
                f,
                "Der Suchbereich von {groesse} ({} bis {}) reicht bis null oder darunter; \
                 {groesse} ist positiv, „von“ muss größer als null sein.",
                "The search range of {groesse} ({} to {}) reaches zero or below; \
                 {groesse} is positive, “from” must be greater than zero.",
                suchbereich.unten,
                suchbereich.oben
            ),
            Self::SuchbereichAusserhalbModell {
                groesse,
                suchbereich,
                modell,
            } => schreibe!(
                f,
                "Der Suchbereich von {groesse} ({} bis {}) liegt außerhalb des Bereichs im \
                 Modell ({}); dort gilt das Modell nicht.",
                "The search range of {groesse} ({} to {}) lies outside the range in the \
                 model ({}); the model does not hold there.",
                suchbereich.unten,
                suchbereich.oben,
                modell.text(|w| w.to_string())
            ),
            Self::SuchbereichDoppelt { groesse } => {
                schreibe!(
                    f,
                    "{groesse} ist mit verschiedenen Suchbereichen genannt.",
                    "{groesse} is given with different search ranges."
                )
            }
            Self::FreieIstAchse {
                groesse,
                tabelle: Some(tabelle),
            } => schreibe!(
                f,
                "{groesse} kommt aus der Variantentabelle {tabelle}; optimiere die Tabelle, \
                 dann werden ihre Zeilen aufgezählt.",
                "{groesse} comes from the variant table {tabelle}; optimise the table, then \
                 its rows are enumerated."
            ),
            Self::FreieIstAchse {
                groesse,
                tabelle: None,
            } => schreibe!(
                f,
                "{groesse} ist diskret; ihre Werte werden als Achse aufgezählt, nicht stetig \
                 gesucht.",
                "{groesse} is discrete; its values are enumerated as an axis, not searched \
                 continuously."
            ),
            Self::ZielOhneFreie { ziel } => {
                schreibe!(
                    f,
                    "Das Ziel {ziel} hängt von keiner optimierten Größe ab; optimiere eine \
                     Größe, die auf {ziel} wirkt.",
                    "The goal {ziel} depends on no optimised quantity; optimise a \
                     quantity that acts on {ziel}."
                )
            }
            Self::UnterStaerke { bloecke } => {
                let namen = bloecke
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                schreibe!(
                    f,
                    "Auf dem Weg zum Ziel oder zu einem Nachweis liegen Blöcke unterhalb von \
                     Stärke: {namen}. Die Suche braucht dort Formeln.",
                    "On the way to the goal or to a check lie blocks below a \
                     scaling: {namen}. The search needs formulas there."
                )
            }
            Self::Arbeitspunkt(e) => schreibe!(
                f,
                "Der Arbeitspunkt ist nicht lösbar: {e}",
                "The working point cannot be solved: {e}"
            ),
            Self::NachweisAmArbeitspunkt { text } => {
                schreibe!(
                    f,
                    "Ein Nachweis ist am Arbeitspunkt nicht auswertbar: {text}",
                    "A check cannot be evaluated at the working point: {text}"
                )
            }
            Self::AuslegungsfallBelegtFreie { .. }
            | Self::AuslegungsfallBelegtUnbekannte { .. }
            | Self::AuslegungsfallUnlesbar { .. }
            | Self::AuslegungsfallDoppelt { .. }
            | Self::AuslegungsfallNichtLoesbar { .. } => self.auslegungsfall_satz(f),
            Self::KeinStartLoesbar { starts, erster } => schreibe!(
                f,
                "Keiner der {starts} Starts ist lösbar; der erste: {erster}",
                "None of the {starts} starts can be solved; the first: {erster}"
            ),
            Self::Intern { text } => schreibe!(
                f,
                "Innerer Fehler bei der Suche: {text}",
                "Internal error in the search: {text}"
            ),
        }
    }
}

impl std::error::Error for BestesFehler {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vorgabe_hin_und_zurueck() {
        let v = Suchvorgabe {
            ziel: Some((GroesseName::neu("m_ges"), Zielrichtung::Kleinstes)),
            optimiert: vec![
                Optimiert::ohne_bereich(GroesseName::neu("h")),
                Optimiert {
                    groesse: GroesseName::neu("L"),
                    suchbereich: Some(Bereich {
                        unten: 0.1,
                        oben: 0.4,
                    }),
                },
            ],
            auslegungsfaelle: vec![Auslegungsfall {
                name: "schwer".into(),
                werte: vec![
                    (GroesseName::neu("Q"), "20000".into()),
                    (GroesseName::neu("L"), "28".into()),
                ],
            }],
        };
        let paare = v.als_abfrage();
        assert!(paare.contains(&("ziel", "m_ges:kleinstes".to_owned())));
        assert!(paare.contains(&("variiert", "h".to_owned())));
        assert!(paare.contains(&("variiert", "L:0.1..0.4".to_owned())));
        assert!(paare.contains(&("auslegungsfall", "schwer:Q=20000,L=28".to_owned())));
        let zurueck = Suchvorgabe::aus_abfrage(paare.iter().map(|(k, w)| (*k, w.as_str())));
        assert_eq!(zurueck, v);
        assert_eq!(
            Suchvorgabe::aus_abfrage([("ziel", "m_ges:mittleres")]).ziel,
            None
        );
        assert_eq!(Auslegungsfall::aus_wert(":Q=1"), None);
        // Alte Adressen ohne Bereich, unlesbarer Bereich zählt als keiner, doppelt einmal.
        let alt = Suchvorgabe::aus_abfrage([
            ("variiert", "h"),
            ("variiert", "b:x..1"),
            ("variiert", "h:1..2"),
        ]);
        assert_eq!(
            alt.optimiert,
            ["h", "b"].map(|g| Optimiert::ohne_bereich(GroesseName::neu(g)))
        );
        assert_eq!(
            Auslegungsfall::aus_wert("leer").map(|l| l.werte.len()),
            Some(0)
        );
    }

    #[test]
    fn jeder_fehler_ist_ein_satz() {
        let g = || GroesseName::neu("h");
        let sb = || Bereich {
            unten: 0.1,
            oben: 0.4,
        };
        let ff = FrageFehler::Intern { text: "x.".into() };
        let fehler = [
            BestesFehler::Frage(Box::new(ff.clone())),
            BestesFehler::KeineFreieGroesse,
            BestesFehler::ZielNichtGesucht { ziel: g() },
            BestesFehler::FreieNichtBekannt { groesse: g() },
            BestesFehler::FreieOhneBereich { groesse: g() },
            BestesFehler::SuchbereichUngueltig {
                groesse: g(),
                suchbereich: sb(),
            },
            BestesFehler::SuchbereichNichtPositiv {
                groesse: g(),
                suchbereich: sb(),
            },
            BestesFehler::SuchbereichAusserhalbModell {
                groesse: g(),
                suchbereich: sb(),
                modell: crate::Grenzen {
                    unten: Some(0.0),
                    oben: None,
                },
            },
            BestesFehler::FreieBereichOffen { groesse: g() },
            BestesFehler::SuchbereichDoppelt { groesse: g() },
            BestesFehler::FreieIstAchse {
                groesse: g(),
                tabelle: None,
            },
            BestesFehler::FreieIstAchse {
                groesse: g(),
                tabelle: Some(AuswahlName::neu("W")),
            },
            BestesFehler::ZielOhneFreie { ziel: g() },
            BestesFehler::UnterStaerke { bloecke: vec![] },
            BestesFehler::Arbeitspunkt(Box::new(ff.clone())),
            BestesFehler::NachweisAmArbeitspunkt { text: "x.".into() },
            BestesFehler::AuslegungsfallBelegtFreie {
                auslegungsfall: "s".into(),
                groesse: g(),
            },
            BestesFehler::AuslegungsfallBelegtUnbekannte {
                auslegungsfall: "s".into(),
                groesse: g(),
            },
            BestesFehler::AuslegungsfallUnlesbar {
                auslegungsfall: "s".into(),
                groesse: g(),
                eingabe: "x".into(),
            },
            BestesFehler::AuslegungsfallDoppelt {
                auslegungsfall: "s".into(),
            },
            BestesFehler::AuslegungsfallNichtLoesbar {
                auslegungsfall: "s".into(),
                fehler: Box::new(ff.clone()),
            },
            BestesFehler::KeinStartLoesbar {
                starts: 5,
                erster: Box::new(BestesFehler::Arbeitspunkt(Box::new(ff.clone()))),
            },
            BestesFehler::Intern { text: "x.".into() },
        ];
        for f in fehler {
            assert!(
                f.to_string().ends_with(['.', ':', ')']) || matches!(f, BestesFehler::Frage(_)),
                "{f}"
            );
            assert_eq!(hin_und_zurueck(&f), f);
        }
    }

    fn hin_und_zurueck<T: Serialize + for<'de> Deserialize<'de>>(x: &T) -> T {
        serde_json::from_str(&serde_json::to_string(x).unwrap()).unwrap()
    }

    /// Jede Variante des Ergebnisses und der bindenden Dinge geht über die Leitung und kommt
    /// gleich zurück.
    #[test]
    #[expect(clippy::too_many_lines, reason = "eine Variante je Zeile")]
    fn jede_variante_ueber_die_leitung() {
        let g = || GroesseName::neu("h");
        let b = || Blockkennung::Modell(crate::BlockName::neu("Nachweis Beulen"));
        let preis = Einfluss {
            form: crate::Wirkform::Exponent,
            wert: -0.24,
            richtung: crate::Richtung::Faellt,
        };
        let vorschlag = Vorschlag {
            frei: vec![Freiwert {
                groesse: g(),
                vorher: Some(1.2),
                nachher: 1.5,
                am_rand: Some(Suchrand {
                    rand: Rand::Oben,
                    herkunft: Randherkunft::Frage,
                }),
            }],
            ziel_vorher: None,
            ziel_nachher: 4991.0,
            zulaessig: true,
            start_verletzt: vec![Verletzt {
                block: b(),
                auslegungsfall: "schwer".into(),
                wert: Nachweiswert::Auslastung(1.31),
            }],
            schritte: 7,
            loesungen: 10,
            guete: Guete::BestesVonStarts {
                starts: 17,
                gelaufen: 16,
                zulaessig: 15,
                verschiedene: 2,
            },
            weitere: vec![5100.0],
            mehrdeutig: vec![GroesseName::neu("b")],
            start_ausserhalb: Vec::new(),
            nachweise: vec![Vorschlagsnachweis {
                block: b(),
                auslegungsfall: ARBEITSPUNKT.into(),
                wert: Nachweiswert::Auslastung(0.7),
            }],
        };
        let bindend = vec![
            Bindend::Nachweis {
                block: b(),
                auslegungsfall: "schwer".into(),
                preis,
            },
            Bindend::Rand {
                groesse: g(),
                rand: Rand::Oben,
                herkunft: Randherkunft::Modell,
                wert: 1.5,
                preis,
            },
            Bindend::Fallgrenze {
                block: b(),
                auslegungsfall: ARBEITSPUNKT.into(),
                fall: FallName::neu("upto 200"),
                nachbar: FallName::neu("sonst"),
            },
            Bindend::Loesbarkeit {
                auslegungsfall: ARBEITSPUNKT.into(),
                grenze: Loesbarkeitsgrenze::Bereich {
                    groesse: g(),
                    rand: Rand::Unten,
                },
            },
            Bindend::Loesbarkeit {
                auslegungsfall: ARBEITSPUNKT.into(),
                grenze: Loesbarkeitsgrenze::Fehler(FrageFehler::Intern { text: "x".into() }),
            },
        ];
        let ergebnisse = [
            BestesErgebnis::Gefunden {
                vorschlag: vorschlag.clone(),
                bindend,
            },
            BestesErgebnis::NichtErfuellbar {
                vorschlag: vorschlag.clone(),
                verletzt: vec![Verletzt {
                    block: b(),
                    auslegungsfall: ARBEITSPUNKT.into(),
                    wert: Nachweiswert::Abstand(-0.1),
                }],
            },
            BestesErgebnis::Schrittgrenze {
                vorschlag: vorschlag.clone(),
            },
            BestesErgebnis::Abgebrochen {
                vorschlag,
                sekunden: 5.0,
            },
        ];
        for ergebnis in ergebnisse {
            let a = BestesAntwort {
                rechenstand: crate::Rechenstand::ANFANG,
                ziel: GroesseName::neu("m_ges"),
                richtung: Zielrichtung::Groesstes,
                auslegungsfaelle: vec![ARBEITSPUNKT.into(), "schwer".into()],
                ergebnis,
                verzeichnis: Verzeichnis::default(),
            };
            assert_eq!(hin_und_zurueck(&a), a);
        }
        let anfrage = BestesAnfrage {
            frage: Frage::leer(crate::ModellName::neu("kran")),
            ziel: GroesseName::neu("m_ges"),
            richtung: Zielrichtung::Kleinstes,
            optimiert: vec![Optimiert {
                groesse: g(),
                suchbereich: Some(Bereich {
                    unten: 1.0,
                    oben: 1.3,
                }),
            }],
            auslegungsfaelle: vec![Auslegungsfall {
                name: "schwer".into(),
                werte: vec![(GroesseName::neu("Q"), "16000".into())],
            }],
        };
        assert_eq!(hin_und_zurueck(&anfrage), anfrage);
    }
}
