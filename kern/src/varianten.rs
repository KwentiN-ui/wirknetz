//! Varianten: Eine Frage über diskrete Achsen (Zeilen von Variantentabellen, Werte von
//! Größen mit [`Wertemenge`]) rechnet jede Kombination und gibt eine [`Variantenliste`].
//!
//! - `range Form, Werkstoff` ([`Variantenauftrag::Bereich`]): je Kombination die gelöste
//!   Frage, in Aufzählreihenfolge (Tabellenreihenfolge, die letzte Achse läuft am
//!   schnellsten), höchstens [`GRENZE_VARIANTEN`] Kombinationen.
//! - `optimize Werkstoff, n_R = 1..4, h` ([`Variantenauftrag::Suche`]): je Kombination die
//!   stetige Suche über die übrigen optimierten Größen (ohne solche eine gewöhnliche
//!   Lösung), alle Auslegungsfälle wie bei [`crate::BestesFrage`], höchstens
//!   [`GRENZE_AUFZAEHLEN`] Kombinationen. Die Liste ist eine Rangliste.
//!
//! Je Kombination wird die Frage mit ihren Zeilen neu geprüft und ausgedünnt, wenn eine
//! Zeile Fälle ausschließt (wie [`crate::GepruefteFrage::mit_wahl`]); fehlt einer Zeile
//! etwas, steht die Kombination mit diesem Grund in der Liste und die anderen rechnen.
//! Jede Kombination startet von der Lösung der vorigen (Warmstart), sonst vom
//! Arbeitspunkt. Gerechnet wird in Schritten ([`Variantensuche::schritt`], eine
//! Kombination je Schritt) mit Abbruch; der Kern bleibt ohne Fäden und ohne Uhr, gleiche
//! Frage gibt gleiche Liste.

use std::cmp::Ordering;
use std::error::Error;
use std::fmt;

use crate::bestes::{
    Auslegungsfall, Bestes, BestesFehler, BestesFrage, Bindend, Mehrstart, Suche, Variiert, Ziel,
    Zielrichtung,
};
use crate::fall::Fallwahl;
use crate::id::{AuswahlId, GroesseId};
use crate::modell::{Modell, Wertemenge};
use crate::rechnen::{Belegung, Loesung, Ort, RechenFehler};
use crate::struktur::{GepruefteFrage, Struktur, StrukturFehler};
use crate::verlauf::{Nachweiswert, nachweis_mit_verletzung};
use crate::zusatz::Blockkennung;

/// Höchstzahl der Kombinationen einer Frage über einen Bereich diskreter Achsen (`range`).
pub const GRENZE_VARIANTEN: usize = 20_000;
/// Höchstzahl der Kombinationen, die die Suche nach dem Besten vollständig aufzählt
/// (`optimize` mit diskreten Achsen).
pub const GRENZE_AUFZAEHLEN: usize = 2_000;
/// Größte Verletzung eines Nachweises (im Maß von [`Nachweisstand::verletzung`]), bis zu
/// der er als erfüllt gilt: Rundung an einer bindenden Grenze.
pub const TOLERANZ_ZULAESSIG: f64 = 1e-9;

/// Was eine diskrete Achse durchläuft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Achsenart {
    /// Die Zeilen einer Variantentabelle.
    Tabelle(AuswahlId),
    /// Die Werte einer Größe mit [`Wertemenge`] (`integer`, `from …`).
    Groesse(GroesseId),
}

/// Warum sich eine diskrete Achse nicht bilden lässt.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AchsenFehler {
    /// Die Größe hat keine Wertemenge, sie ist stetig.
    NichtDiskret {
        /// Name der Größe.
        name: String,
    },
    /// Eine ganze Größe ohne geschlossenen Bereich und ohne Spanne in der Frage.
    OhneBereich {
        /// Name der Größe.
        name: String,
    },
    /// Die Teilmenge ist leer: Die Spanne enthält keinen erlaubten Wert.
    Leer {
        /// Name der Achse.
        name: String,
    },
    /// Eine Zeile steht zweimal in der Teilmenge.
    ZeileDoppelt {
        /// Name der Tabelle.
        tabelle: String,
        /// Name der Zeile.
        zeile: String,
    },
    /// Eine Zeilennummer gibt es in der Tabelle nicht.
    UnbekannteZeile {
        /// Name der Tabelle.
        tabelle: String,
        /// Nummer der Zeile.
        zeile: usize,
    },
    /// Die Spanne einer ganzen Größe enthält mehr Werte, als eine Liste fassen soll.
    ZuVieleWerte {
        /// Name der Größe.
        name: String,
        /// Zahl der Werte (gesättigt).
        anzahl: usize,
    },
    /// Die Tabelle ist eine Spalte einer anderen: Ihre Zeile legt die Zeile der äußeren
    /// fest, aufgezählt wird nur die äußere.
    Bestimmt {
        /// Name der Tabelle.
        name: String,
        /// Name der Tabelle, die sie festlegt.
        durch: String,
    },
    /// Die Achse gibt es im Modell nicht.
    Unbekannt,
}

impl fmt::Display for AchsenFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NichtDiskret { name } => schreibe!(
                f,
                "\"{name}\" ist stetig; als Achse taugen Tabellen und Größen mit `integer` \
                 oder `from …`",
                "\"{name}\" is continuous; tables and quantities with `integer` or \
                 `from …` can be axes"
            ),
            Self::OhneBereich { name } => schreibe!(
                f,
                "\"{name}\" hat keinen geschlossenen Bereich; gib eine Spanne an, z. B. \
                 {name} = 1..8",
                "\"{name}\" has no closed range; give a span, e.g. {name} = 1..8"
            ),
            Self::Leer { name } => schreibe!(
                f,
                "die Spanne von \"{name}\" enthält keinen erlaubten Wert",
                "the span of \"{name}\" contains no allowed value"
            ),
            Self::ZeileDoppelt { tabelle, zeile } => schreibe!(
                f,
                "Zeile {zeile} von {tabelle} steht zweimal da",
                "row {zeile} of {tabelle} is given twice"
            ),
            Self::UnbekannteZeile { tabelle, zeile } => schreibe!(
                f,
                "{tabelle} hat keine Zeile Nummer {zeile}",
                "{tabelle} has no row number {zeile}"
            ),
            Self::ZuVieleWerte { name, anzahl } => schreibe!(
                f,
                "die Spanne von \"{name}\" hat {anzahl} Werte, höchstens {GRENZE_VARIANTEN} \
                 gehen",
                "the span of \"{name}\" has {anzahl} values, at most {GRENZE_VARIANTEN} are \
                 allowed"
            ),
            Self::Bestimmt { name, durch } => schreibe!(
                f,
                "\"{name}\" ist durch die Zeile von \"{durch}\" festgelegt; zähle \"{durch}\" \
                 auf",
                "\"{name}\" is determined by the row of \"{durch}\"; enumerate \"{durch}\" \
                 instead"
            ),
            Self::Unbekannt => schreibe!(
                f,
                "die Achse gibt es im Modell nicht",
                "the axis does not exist in the model"
            ),
        }
    }
}

impl Error for AchsenFehler {}

/// Eine diskrete Achse: eine nicht leere Teilmenge der Zeilen einer Tabelle oder der Werte
/// einer Größe mit Wertemenge, in Tabellen- bzw. aufsteigender Reihenfolge.
#[derive(Debug, Clone, PartialEq)]
pub struct DiskreteAchse {
    art: Achsenart,
    name: String,
    /// Zeilennummern einer Tabelle, nicht leer, ohne Doppelte.
    zeilen: Vec<usize>,
    /// Werte einer Größe, nicht leer, streng steigend.
    werte: Vec<f64>,
}

/// Ein Wert auf einer diskreten Achse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Achswert {
    /// Eine Zeile der Tabelle, nach Nummer.
    Zeile(usize),
    /// Ein Wert der Größe.
    Wert(f64),
}

impl DiskreteAchse {
    /// Die Achse über Zeilen einer Tabelle: `zeilen` in der angegebenen Reihenfolge, ohne
    /// Angabe alle Zeilen in Tabellenreihenfolge.
    ///
    /// # Errors
    /// [`AchsenFehler`] für eine unbekannte Tabelle oder Zeile, eine leere Teilmenge, eine
    /// doppelte Zeile oder eine Tabelle, die eine andere festlegt ([`Modell::bestimmt_durch`]).
    pub fn tabelle(
        modell: &Modell,
        auswahl: AuswahlId,
        zeilen: Option<Vec<usize>>,
    ) -> Result<Self, AchsenFehler> {
        let tabelle = modell.auswahl(auswahl).ok_or(AchsenFehler::Unbekannt)?;
        let name = tabelle.name().to_owned();
        // Nur freie Tabellen sind Achsen; die inneren folgen aus ihren Zeilen.
        if let Some(aussen) = modell.bestimmt_durch(auswahl) {
            return Err(AchsenFehler::Bestimmt {
                name,
                durch: modell.auswahlname_oder_kennung(aussen),
            });
        }
        let zeilen = zeilen.unwrap_or_else(|| (0..tabelle.zeilen().len()).collect());
        if zeilen.is_empty() {
            return Err(AchsenFehler::Leer { name });
        }
        for (i, &z) in zeilen.iter().enumerate() {
            let Some(zeile) = tabelle.zeilenname(z) else {
                return Err(AchsenFehler::UnbekannteZeile {
                    tabelle: name,
                    zeile: z,
                });
            };
            if zeilen.iter().take(i).any(|&v| v == z) {
                return Err(AchsenFehler::ZeileDoppelt {
                    zeile: zeile.to_owned(),
                    tabelle: name,
                });
            }
        }
        Ok(Self {
            art: Achsenart::Tabelle(auswahl),
            name,
            zeilen,
            werte: Vec::new(),
        })
    }

    /// Die Achse über die erlaubten Werte einer Größe in `spanne` (beide Enden
    /// eingeschlossen) und im Bereich des Modells; ohne Spanne die ganze Menge.
    ///
    /// # Errors
    /// [`AchsenFehler`] für eine stetige Größe, eine ganze ohne geschlossenen Bereich, eine
    /// leere Teilmenge oder zu viele Werte.
    pub fn groesse(
        modell: &Modell,
        groesse: GroesseId,
        spanne: Option<(f64, f64)>,
    ) -> Result<Self, AchsenFehler> {
        let g = modell.groesse(groesse).ok_or(AchsenFehler::Unbekannt)?;
        let name = modell.name_oder_kennung(groesse);
        let bereich = g.bereich();
        let drin = |x: f64| {
            bereich.is_none_or(|b| b.enthaelt(x))
                && spanne.is_none_or(|(von, bis)| (von..=bis).contains(&x))
        };
        let werte: Vec<f64> = match g.wertemenge() {
            Wertemenge::Stetig => return Err(AchsenFehler::NichtDiskret { name }),
            Wertemenge::Liste(werte) => werte.iter().copied().filter(|&x| drin(x)).collect(),
            Wertemenge::Ganz => {
                let geschlossen = bereich.and_then(|b| b.geschlossen());
                let (von, bis) = match (spanne, geschlossen) {
                    (Some((v, b)), Some((mv, mb))) => (v.max(mv), b.min(mb)),
                    (Some(s), None) => s,
                    (None, Some(m)) => m,
                    (None, None) => return Err(AchsenFehler::OhneBereich { name }),
                };
                let (von, bis) = (von.ceil(), bis.floor());
                if !(von.is_finite() && bis.is_finite()) {
                    return Err(AchsenFehler::OhneBereich { name });
                }
                if bis < von {
                    Vec::new()
                } else {
                    let anzahl = bis - von + 1.0;
                    if anzahl > grenze_f64() {
                        return Err(AchsenFehler::ZuVieleWerte {
                            name,
                            anzahl: als_anzahl(anzahl),
                        });
                    }
                    let mut werte = Vec::new();
                    let mut x = von;
                    while x <= bis {
                        if drin(x) {
                            werte.push(x);
                        }
                        x += 1.0;
                    }
                    werte
                }
            }
        };
        if werte.is_empty() {
            return Err(AchsenFehler::Leer { name });
        }
        Ok(Self {
            art: Achsenart::Groesse(groesse),
            name,
            zeilen: Vec::new(),
            werte,
        })
    }

    /// Die Achse über die Werte der Reihe `from (…)` einer Zelle: eine stetige Größe, die in
    /// der gewählten Zeile nur diese Werte annehmen darf.
    ///
    /// # Errors
    /// [`AchsenFehler`] für eine unbekannte Größe oder eine leere Reihe.
    pub fn reihe(
        modell: &Modell,
        groesse: GroesseId,
        werte: Vec<f64>,
    ) -> Result<Self, AchsenFehler> {
        modell.groesse(groesse).ok_or(AchsenFehler::Unbekannt)?;
        let name = modell.name_oder_kennung(groesse);
        if werte.is_empty() {
            return Err(AchsenFehler::Leer { name });
        }
        Ok(Self {
            art: Achsenart::Groesse(groesse),
            name,
            zeilen: Vec::new(),
            werte,
        })
    }

    /// Tabelle oder Größe.
    #[must_use]
    pub fn art(&self) -> Achsenart {
        self.art
    }

    /// Name der Tabelle oder Größe.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Zahl der Werte, mindestens einer.
    #[must_use]
    pub fn len(&self) -> usize {
        match self.art {
            Achsenart::Tabelle(_) => self.zeilen.len(),
            Achsenart::Groesse(_) => self.werte.len(),
        }
    }

    /// Immer `false`: Eine Achse hat mindestens einen Wert.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Der `i`-te Wert der Achse.
    #[must_use]
    pub fn wert(&self, i: usize) -> Option<Achswert> {
        match self.art {
            Achsenart::Tabelle(_) => self.zeilen.get(i).copied().map(Achswert::Zeile),
            Achsenart::Groesse(_) => self.werte.get(i).copied().map(Achswert::Wert),
        }
    }

    /// Alle Werte der Achse in ihrer Reihenfolge.
    #[must_use]
    pub fn werte(&self) -> Vec<Achswert> {
        (0..self.len()).filter_map(|i| self.wert(i)).collect()
    }

    /// Stelle eines Werts in der Reihenfolge der Achse.
    #[must_use]
    pub fn stelle(&self, wert: Achswert) -> Option<usize> {
        match wert {
            Achswert::Zeile(z) => self.zeilen.iter().position(|&v| v == z),
            Achswert::Wert(x) => self.werte.iter().position(|&v| v.total_cmp(&x).is_eq()),
        }
    }

    /// Setzt den Wert der Achse in die Belegung.
    fn setze(&self, wert: Achswert, belegung: &mut Belegung) {
        match (self.art, wert) {
            (Achsenart::Tabelle(a), Achswert::Zeile(z)) => belegung.waehle(a, z),
            (Achsenart::Groesse(g), Achswert::Wert(x)) => belegung.setze(g, x),
            (Achsenart::Tabelle(_), Achswert::Wert(_))
            | (Achsenart::Groesse(_), Achswert::Zeile(_)) => {}
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "die Grenze ist klein")]
fn grenze_f64() -> f64 {
    GRENZE_VARIANTEN as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "nur für die Meldung, gesättigt"
)]
fn als_anzahl(x: f64) -> usize {
    if x >= usize::MAX as f64 {
        usize::MAX
    } else {
        x as usize
    }
}

/// Was die Kombinationen rechnen.
#[derive(Debug, Clone, PartialEq)]
pub enum Variantenauftrag {
    /// Je Kombination die gelöste Frage (`range` über diskrete Achsen).
    Bereich,
    /// Je Kombination das Beste (`optimize` mit diskreten Achsen).
    Suche {
        /// Das Ziel; ohne Ziel gilt die erste zulässige Kombination in Aufzählreihenfolge
        /// ("erste passende Zeile").
        ziel: Option<Ziel>,
        /// Die stetigen optimierten Größen; nur mit Ziel.
        frei: Vec<Variiert>,
        /// Weitere Auslegungsfälle, ohne den Arbeitspunkt (wie
        /// [`crate::Fragestellung::auslegungsfaelle`]).
        auslegungsfaelle: Vec<Auslegungsfall>,
    },
}

impl Variantenauftrag {
    fn grenze(&self) -> usize {
        match self {
            Self::Bereich => GRENZE_VARIANTEN,
            Self::Suche { .. } => GRENZE_AUFZAEHLEN,
        }
    }

    fn ziel(&self) -> Option<Ziel> {
        match self {
            Self::Bereich => None,
            Self::Suche { ziel, .. } => *ziel,
        }
    }
}

/// Warum eine Variantensuche nicht beginnt.
#[derive(Debug, Clone, PartialEq)]
pub enum VariantenFehler {
    /// Keine Achse angegeben.
    KeineAchse,
    /// Eine Achse steht zweimal da.
    AchseDoppelt {
        /// Name der Achse.
        name: String,
    },
    /// Eine Größenachse ist in der Frage nicht bekannt.
    NichtBekannt {
        /// Name der Größe.
        name: String,
    },
    /// Das Produkt der Achsen liegt über der Grenze.
    ZuViele {
        /// Zahl der Kombinationen (gesättigt).
        anzahl: usize,
        /// Die Grenze ([`GRENZE_VARIANTEN`] oder [`GRENZE_AUFZAEHLEN`]).
        grenze: usize,
        /// Je Achse Name und Zahl der Werte.
        achsen: Vec<(String, usize)>,
    },
    /// Stetige optimierte Größen ohne Ziel.
    OhneZiel,
    /// Das Ziel ist keine gesuchte Größe der Frage.
    ZielNichtGesucht {
        /// Name der Größe.
        name: String,
    },
}

impl fmt::Display for VariantenFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeineAchse => schreibe!(f, "keine diskrete Achse", "no discrete axis"),
            Self::AchseDoppelt { name } => schreibe!(
                f,
                "die Achse \"{name}\" steht zweimal da",
                "the axis \"{name}\" is given twice"
            ),
            Self::NichtBekannt { name } => schreibe!(
                f,
                "\"{name}\" ist in der Frage nicht bekannt",
                "\"{name}\" is not known in the question"
            ),
            Self::ZuViele {
                anzahl,
                grenze,
                achsen,
            } => {
                let produkt = achsen
                    .iter()
                    .map(|(n, k)| format!("{n} ({k})"))
                    .collect::<Vec<_>>()
                    .join(" × ");
                schreibe!(
                    f,
                    "{produkt} = {anzahl} Kombinationen, höchstens {grenze} werden \
                     durchgerechnet; wähle weniger Zeilen oder engere Spannen",
                    "{produkt} = {anzahl} combinations, at most {grenze} are computed; \
                     choose fewer rows or narrower spans"
                )
            }
            Self::OhneZiel => schreibe!(
                f,
                "stetige optimierte Größen brauchen ein Ziel (`goal`)",
                "continuous optimised quantities need a goal (`goal`)"
            ),
            Self::ZielNichtGesucht { name } => schreibe!(
                f,
                "Ziel {name} ist keine gesuchte Größe der Frage",
                "goal {name} is not a sought quantity of the question"
            ),
        }
    }
}

impl Error for VariantenFehler {}

/// Ein Nachweis einer Kombination: sein Wert im maßgebenden Auslegungsfall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nachweisstand {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Auslastung oder Abstand im maßgebenden Auslegungsfall.
    pub wert: Nachweiswert,
    /// Der maßgebende Auslegungsfall (der mit der größten Verletzung), ab 0; 0 ist der
    /// Arbeitspunkt.
    pub auslegungsfall: usize,
    /// Verletzung ohne Einheit, positiv heißt verletzt: `ln` der Auslastung oder
    /// `(links - rechts) / max(|links|, |rechts|)`. `None`, wenn nicht bewertbar.
    pub verletzung: Option<f64>,
    /// Ob der Nachweis auch über dem Band der unsicheren Größen der Kombination hält
    /// (`uncertain` oder streuende Zellen der gewählten Zeilen, `210±5`): `Some(true)` hält
    /// im ganzen Band, `Some(false)` hält nur am Nennwert oder gar nicht. `None` ohne
    /// unsichere Größen oder wenn das Band nicht zu rechnen war.
    pub sicher: Option<bool>,
}

impl Nachweisstand {
    /// Ob der Nachweis hält (bis [`TOLERANZ_ZULAESSIG`]); `false`, wenn nicht bewertbar.
    #[must_use]
    pub fn haelt(&self) -> bool {
        self.verletzung.is_some_and(|v| v <= TOLERANZ_ZULAESSIG)
    }
}

/// Was eine Kombination ergab.
#[derive(Debug, Clone, PartialEq)]
pub struct Variantenstand {
    frei: Vec<(GroesseId, f64)>,
    werte: Vec<(GroesseId, f64)>,
    nachweise: Vec<Nachweisstand>,
    faelle: Vec<Fallwahl>,
    ziel: Option<f64>,
    bindend: Vec<Bindend>,
}

impl Variantenstand {
    /// Die Werte der stetig optimierten Größen (leer ohne solche).
    #[must_use]
    pub fn frei(&self) -> &[(GroesseId, f64)] {
        &self.frei
    }

    /// Wert jeder gesuchten Größe im Arbeitspunkt, in der Reihenfolge der Frage.
    #[must_use]
    pub fn werte(&self) -> &[(GroesseId, f64)] {
        &self.werte
    }

    /// Wert einer gesuchten Größe.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.werte
            .iter()
            .find(|(g, _)| *g == groesse)
            .map(|(_, w)| *w)
    }

    /// Je Nachweis der Frage sein Stand, in ihrer Reihenfolge.
    #[must_use]
    pub fn nachweise(&self) -> &[Nachweisstand] {
        &self.nachweise
    }

    /// Aktiver Fall jedes Fallblocks im Arbeitspunkt.
    #[must_use]
    pub fn faelle(&self) -> &[Fallwahl] {
        &self.faelle
    }

    /// Wert des Ziels, wenn die Frage eins hat.
    #[must_use]
    pub fn ziel(&self) -> Option<f64> {
        self.ziel
    }

    /// Was die stetige Suche festhält (leer ohne stetige Suche oder ohne Ergebnis).
    #[must_use]
    pub fn bindend(&self) -> &[Bindend] {
        &self.bindend
    }

    /// Größte Verletzung über alle Nachweise und Auslegungsfälle; `None`, wenn ein Nachweis
    /// nicht bewertbar ist. Ohne Nachweis minus unendlich.
    #[must_use]
    pub fn groesste_verletzung(&self) -> Option<f64> {
        self.nachweise
            .iter()
            .try_fold(f64::NEG_INFINITY, |m, n| n.verletzung.map(|v| m.max(v)))
    }

    /// Ob alle Nachweise in allen Auslegungsfällen halten.
    #[must_use]
    pub fn zulaessig(&self) -> bool {
        self.nachweise.iter().all(Nachweisstand::haelt)
    }

    /// Die verletzten (oder nicht bewertbaren) Nachweise.
    pub fn verletzt(&self) -> impl Iterator<Item = &Nachweisstand> + '_ {
        self.nachweise.iter().filter(|n| !n.haelt())
    }
}

/// Warum eine Kombination kein Ergebnis hat.
#[derive(Debug, Clone, PartialEq)]
pub enum Variantengrund {
    /// Die Frage ist mit diesen Zeilen nicht bestimmt (etwa: eine Zeile braucht eine
    /// Größe, die die Frage nicht kennt).
    Struktur(StrukturFehler),
    /// Die Frage ist mit diesen Werten nicht lösbar.
    Rechnen(RechenFehler),
    /// Die stetige Suche lief nicht.
    Suche(BestesFehler),
    /// Die Frage nennt die Größe einer Spalte als bekannt, die Zelle der Zeile ist aber
    /// schon eine Zahl: Die Zeile bestimmt die Größe und die Frage ebenfalls.
    Ueberbestimmt {
        /// Die Größe der Spalte.
        groesse: String,
        /// Die Tabelle.
        tabelle: String,
        /// Die Zeile.
        zeile: String,
    },
}

impl fmt::Display for Variantengrund {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Struktur(s) => s.fmt(f),
            Self::Rechnen(r) => r.fmt(f),
            Self::Suche(s) => s.fmt(f),
            Self::Ueberbestimmt {
                groesse,
                tabelle,
                zeile,
            } => schreibe!(
                f,
                "überbestimmt: {tabelle} = {zeile} legt {groesse} schon fest, die Frage nennt es auch",
                "over-determined: {tabelle} = {zeile} already fixes {groesse}, and the question names it too"
            ),
        }
    }
}

/// Eine Kombination und was sie ergab.
#[derive(Debug, Clone, PartialEq)]
pub struct Variante {
    nummer: usize,
    wahl: Vec<Achswert>,
    ergebnis: Result<Variantenstand, Variantengrund>,
}

impl Variante {
    /// Nummer in Aufzählreihenfolge, ab 0.
    #[must_use]
    pub fn nummer(&self) -> usize {
        self.nummer
    }

    /// Je Achse ihr Wert, in der Reihenfolge der Achsen.
    #[must_use]
    pub fn wahl(&self) -> &[Achswert] {
        &self.wahl
    }

    /// Was die Kombination ergab.
    ///
    /// # Errors
    /// Der Grund, wenn sie kein Ergebnis hat.
    pub fn ergebnis(&self) -> Result<&Variantenstand, &Variantengrund> {
        self.ergebnis.as_ref()
    }

    /// Ob die Kombination ein Ergebnis hat und alle Nachweise halten.
    #[must_use]
    pub fn zulaessig(&self) -> bool {
        self.ergebnis.as_ref().is_ok_and(Variantenstand::zulaessig)
    }
}

/// Die Antwort über diskrete Achsen.
#[derive(Debug, Clone, PartialEq)]
pub struct Variantenliste {
    achsen: Vec<DiskreteAchse>,
    auftrag: Variantenauftrag,
    varianten: Vec<Variante>,
    kombinationen: usize,
    abgebrochen: bool,
}

impl Variantenliste {
    /// Die Achsen, in der Reihenfolge der Frage.
    #[must_use]
    pub fn achsen(&self) -> &[DiskreteAchse] {
        &self.achsen
    }

    /// Bereich oder Suche.
    #[must_use]
    pub fn auftrag(&self) -> &Variantenauftrag {
        &self.auftrag
    }

    /// Die gerechneten Kombinationen. Über einen Bereich und bei der Suche ohne Ziel in
    /// Aufzählreihenfolge; bei der Suche mit Ziel als Rangliste: die zulässigen nach dem
    /// Ziel, dann die unzulässigen nach kleinster größter Verletzung, dann die ohne
    /// Ergebnis; bei Gleichstand die Aufzählreihenfolge.
    #[must_use]
    pub fn varianten(&self) -> &[Variante] {
        &self.varianten
    }

    /// Zahl aller Kombinationen, auch der nicht gerechneten.
    #[must_use]
    pub fn kombinationen(&self) -> usize {
        self.kombinationen
    }

    /// Ob die Rechnung abgebrochen wurde.
    #[must_use]
    pub fn abgebrochen(&self) -> bool {
        self.abgebrochen
    }

    /// Ob jede Kombination gerechnet wurde ("vollständig aufgezählt").
    #[must_use]
    pub fn vollstaendig(&self) -> bool {
        !self.abgebrochen && self.varianten.len() == self.kombinationen
    }

    /// Die beste Kombination der Suche: mit Ziel die beste zulässige, ohne Ziel die erste
    /// zulässige in Aufzählreihenfolge. `None` über einen Bereich und wenn keine zulässig
    /// ist (dann nennt [`Variantenliste::kleinste_verletzung`] die nächste).
    #[must_use]
    pub fn beste(&self) -> Option<&Variante> {
        match self.auftrag {
            Variantenauftrag::Bereich => None,
            Variantenauftrag::Suche { .. } => self.varianten.iter().find(|v| v.zulaessig()),
        }
    }

    /// Die unzulässige Kombination mit der kleinsten größten Verletzung (bei Gleichstand
    /// die frühere).
    #[must_use]
    pub fn kleinste_verletzung(&self) -> Option<&Variante> {
        self.varianten
            .iter()
            .filter(|v| !v.zulaessig())
            .filter_map(|v| Some((v, v.ergebnis.as_ref().ok()?.groesste_verletzung()?)))
            .min_by(|(a, x), (b, y)| x.total_cmp(y).then(a.nummer.cmp(&b.nummer)))
            .map(|(v, _)| v)
    }

    /// Je Wert der Achse `achse` die beste zulässige Kombination über die übrigen Achsen
    /// (mit Ziel nach dem Ziel, sonst die erste in Aufzählreihenfolge); `None` für einen
    /// Wert ohne zulässige Kombination. Leer für eine unbekannte Achse.
    #[must_use]
    pub fn beste_je_wert(&self, achse: usize) -> Vec<(Achswert, Option<&Variante>)> {
        let Some(a) = self.achsen.get(achse) else {
            return Vec::new();
        };
        let ziel = self.auftrag.ziel();
        a.werte()
            .into_iter()
            .map(|w| {
                let beste = self
                    .varianten
                    .iter()
                    .filter(|v| v.wahl.get(achse) == Some(&w) && v.zulaessig())
                    .min_by(|x, y| vergleich_zulaessig(ziel, x, y));
                (w, beste)
            })
            .collect()
    }

    /// Die Belegung einer Kombination: `basis` (der Arbeitspunkt der Frage) mit ihren
    /// Zeilen, Werten und den Werten der stetig optimierten Größen. Ein Ort für die
    /// gewöhnliche Frage, an dem alle Werkzeuge diese Variante zeigen.
    #[must_use]
    pub fn belegung(&self, variante: &Variante, basis: &Belegung) -> Belegung {
        let mut b = basis.clone();
        for (achse, &w) in self.achsen.iter().zip(&variante.wahl) {
            achse.setze(w, &mut b);
        }
        if let Ok(stand) = &variante.ergebnis {
            for &(g, x) in &stand.frei {
                b.setze(g, x);
            }
        }
        b
    }
}

/// Vergleich zweier zulässiger Kombinationen: nach dem Ziel, dann der Nummer.
fn vergleich_zulaessig(ziel: Option<Ziel>, erste: &Variante, zweite: &Variante) -> Ordering {
    let wert = |v: &Variante| v.ergebnis.as_ref().ok().and_then(|s| s.ziel);
    let nach_ziel = match (ziel, wert(erste), wert(zweite)) {
        (Some(ziel), Some(links), Some(rechts)) => match ziel.richtung {
            Zielrichtung::Kleinstes => links.total_cmp(&rechts),
            Zielrichtung::Groesstes => rechts.total_cmp(&links),
        },
        _ => Ordering::Equal,
    };
    nach_ziel.then(erste.nummer.cmp(&zweite.nummer))
}

/// Ordnung der Rangliste.
fn rangfolge(ziel: Option<Ziel>, a: &Variante, b: &Variante) -> Ordering {
    let klasse = |v: &Variante| match &v.ergebnis {
        Ok(s) if s.zulaessig() => 0,
        Ok(_) => 1,
        Err(_) => 2,
    };
    let verletzung = |v: &Variante| {
        v.ergebnis
            .as_ref()
            .ok()
            .and_then(Variantenstand::groesste_verletzung)
            .unwrap_or(f64::INFINITY)
    };
    klasse(a).cmp(&klasse(b)).then_with(|| match klasse(a) {
        0 => vergleich_zulaessig(ziel, a, b),
        1 => verletzung(a)
            .total_cmp(&verletzung(b))
            .then(a.nummer.cmp(&b.nummer)),
        _ => a.nummer.cmp(&b.nummer),
    })
}

/// Zwischenstand oder Ende einer Variantensuche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variantenschritt {
    /// Es läuft: so viele Kombinationen sind fertig, von so vielen.
    Laeuft {
        /// Fertige Kombinationen.
        fertig: usize,
        /// Alle Kombinationen.
        alle: usize,
    },
    /// Alle Kombinationen sind gerechnet.
    Fertig,
}

/// Die Rechnung über alle Kombinationen diskreter Achsen, in Schritten.
#[derive(Debug, Clone)]
pub struct Variantensuche<'m> {
    basis: GepruefteFrage<'m>,
    /// Die zuletzt geprüfte Fassung der Frage; gilt für Kombinationen, deren Zeilen keine
    /// Fälle anders ausschließen.
    aktuell: GepruefteFrage<'m>,
    /// Die Größen, die `aktuell` nicht als bekannt führt, weil die Zeilen sie selbst setzen.
    gestrichen: Vec<GroesseId>,
    struktur: Option<Struktur<'m>>,
    arbeitspunkt: Belegung,
    achsen: Vec<DiskreteAchse>,
    auftrag: Variantenauftrag,
    kombinationen: usize,
    varianten: Vec<Variante>,
    /// Je Auslegungsfall die zuletzt gelöste Belegung (Warmstart).
    warm: Vec<Belegung>,
    /// Die Werte der stetig optimierten Größen der vorigen Kombination.
    warm_frei: Option<Vec<(GroesseId, f64)>>,
}

impl<'m> Variantensuche<'m> {
    /// Bereitet die Rechnung vor. `frage` ist die geprüfte Frage am Arbeitspunkt
    /// `arbeitspunkt` (wie für [`Ort::neu`]); ihre festen Wahlen der Achsentabellen
    /// überschreibt jede Kombination. Eine Größenachse muss in der Frage bekannt sein.
    ///
    /// # Errors
    /// [`VariantenFehler`] ohne Achse, für eine doppelte oder nicht bekannte, über der
    /// Grenze des Auftrags, für stetige optimierte Größen ohne Ziel oder ein Ziel, das
    /// nicht gesucht ist.
    pub fn neu(
        frage: &GepruefteFrage<'m>,
        arbeitspunkt: &Belegung,
        achsen: Vec<DiskreteAchse>,
        auftrag: Variantenauftrag,
    ) -> Result<Self, VariantenFehler> {
        if achsen.is_empty() {
            return Err(VariantenFehler::KeineAchse);
        }
        for (i, a) in achsen.iter().enumerate() {
            if achsen.iter().take(i).any(|b| b.art == a.art) {
                return Err(VariantenFehler::AchseDoppelt {
                    name: a.name.clone(),
                });
            }
            if let Achsenart::Groesse(g) = a.art
                && !frage.bekannt().contains(&g)
            {
                return Err(VariantenFehler::NichtBekannt {
                    name: a.name.clone(),
                });
            }
        }
        if let Variantenauftrag::Suche { ziel, frei, .. } = &auftrag {
            match ziel {
                None if !frei.is_empty() => return Err(VariantenFehler::OhneZiel),
                Some(z) if !frage.gesucht().contains(&z.groesse) => {
                    return Err(VariantenFehler::ZielNichtGesucht {
                        name: frage.name_oder_kennung(z.groesse),
                    });
                }
                _ => {}
            }
        }
        let kombinationen = achsen
            .iter()
            .try_fold(1_usize, |p, a| p.checked_mul(a.len()));
        let grenze = auftrag.grenze();
        let kombinationen = match kombinationen {
            Some(k) if k <= grenze => k,
            k => {
                return Err(VariantenFehler::ZuViele {
                    anzahl: k.unwrap_or(usize::MAX),
                    grenze,
                    achsen: achsen.iter().map(|a| (a.name.clone(), a.len())).collect(),
                });
            }
        };
        Ok(Self {
            basis: frage.clone(),
            aktuell: frage.clone(),
            gestrichen: Vec::new(),
            struktur: None,
            arbeitspunkt: arbeitspunkt.clone(),
            achsen,
            auftrag,
            kombinationen,
            varianten: Vec::new(),
            warm: Vec::new(),
            warm_frei: None,
        })
    }

    /// Zahl aller Kombinationen.
    #[must_use]
    pub fn kombinationen(&self) -> usize {
        self.kombinationen
    }

    /// Zahl der fertigen Kombinationen.
    #[must_use]
    pub fn fertig(&self) -> usize {
        self.varianten.len()
    }

    /// `true`, wenn alle Kombinationen gerechnet sind.
    #[must_use]
    pub fn ist_fertig(&self) -> bool {
        self.varianten.len() >= self.kombinationen
    }

    /// Rechnet die nächste Kombination.
    pub fn schritt(&mut self) -> Variantenschritt {
        let nummer = self.varianten.len();
        if nummer >= self.kombinationen {
            return Variantenschritt::Fertig;
        }
        let wahl = self.wahl(nummer);
        let ergebnis = self.rechne(&wahl);
        self.varianten.push(Variante {
            nummer,
            wahl,
            ergebnis,
        });
        if self.ist_fertig() {
            Variantenschritt::Fertig
        } else {
            Variantenschritt::Laeuft {
                fertig: self.varianten.len(),
                alle: self.kombinationen,
            }
        }
    }

    /// Rechnet alle Kombinationen.
    #[must_use]
    pub fn loese(mut self) -> Variantenliste {
        while self.schritt() != Variantenschritt::Fertig {}
        self.ergebnis()
    }

    /// Beendet die Rechnung: die Liste der bisher gerechneten Kombinationen, als
    /// abgebrochen gekennzeichnet, wenn noch welche fehlen.
    #[must_use]
    pub fn abbrechen(self) -> Variantenliste {
        let abgebrochen = !self.ist_fertig();
        let mut liste = self.ergebnis();
        liste.abgebrochen = abgebrochen;
        liste
    }

    /// Die Liste nach dem bisherigen Stand (geordnet wie am Ende).
    #[must_use]
    pub fn ergebnis(&self) -> Variantenliste {
        let mut varianten = self.varianten.clone();
        if let Variantenauftrag::Suche { ziel: Some(z), .. } = &self.auftrag {
            let z = Some(*z);
            varianten.sort_by(|a, b| rangfolge(z, a, b));
        }
        Variantenliste {
            achsen: self.achsen.clone(),
            auftrag: self.auftrag.clone(),
            varianten,
            kombinationen: self.kombinationen,
            abgebrochen: false,
        }
    }

    /// Die Werte der Achsen der Kombination mit dieser Nummer; die letzte Achse läuft am
    /// schnellsten.
    fn wahl(&self, nummer: usize) -> Vec<Achswert> {
        let mut rest = nummer;
        let mut wahl: Vec<Achswert> = self
            .achsen
            .iter()
            .rev()
            .filter_map(|a| {
                let i = rest % a.len();
                rest /= a.len();
                a.wert(i)
            })
            .collect();
        wahl.reverse();
        wahl
    }

    /// Die Fassung der Frage für diese Zeilen: die aktuelle, wenn keine Zeile Fälle anders
    /// ausschließt, sonst neu geprüft.
    fn frage_fuer(
        &mut self,
        tabellen: &[(AuswahlId, usize)],
        gestrichen: &[GroesseId],
    ) -> Result<(), StrukturFehler> {
        if self.gestrichen == gestrichen
            && tabellen
                .iter()
                .all(|&(a, z)| self.aktuell.gilt_mit_wahl(a, z))
        {
            return Ok(());
        }
        let struktur = self
            .struktur
            .get_or_insert_with(|| Struktur::neu(self.basis.modell()));
        self.aktuell = self
            .basis
            .mit_wahlen_in(Some(struktur), tabellen, gestrichen)?;
        self.gestrichen = gestrichen.to_vec();
        Ok(())
    }

    /// Eine bekannte Größe einer Spalte mit Formelzelle (rückwärts rechnen), deren Zelle in
    /// der gewählten Zeile eine Zahl ist, überbestimmt die Kombination. In einer Spalte ohne
    /// Formelzelle gilt die Angabe nur für die Zeilen, die die Größe frei lassen; die anderen
    /// rechnen mit ihrem Wert: ihre Größen stehen dann in der zweiten Liste.
    fn pruefe_ueberbestimmt(
        &self,
        tabellen: &[(AuswahlId, usize)],
        angegeben: &[GroesseId],
    ) -> Result<Vec<GroesseId>, Variantengrund> {
        let modell = self.basis.modell();
        let mut gestrichen = Vec::new();
        for &(t, zeile) in tabellen {
            let Some(katalog) = modell.kataloge().iter().find(|k| k.auswahl() == t) else {
                continue;
            };
            let Some(auswahl) = modell.auswahl(t) else {
                continue;
            };
            for &(g, _) in katalog.spalten() {
                if !angegeben.contains(&g) || modell.zelle_ist_konstant(g, zeile) != Some(true) {
                    continue;
                }
                let formel = (0..auswahl.zeilen().len())
                    .any(|z| modell.zelle_ist_konstant(g, z) == Some(false));
                if !formel {
                    gestrichen.push(g);
                    continue;
                }
                let name = |n: Option<&str>| n.unwrap_or_default().to_owned();
                return Err(Variantengrund::Ueberbestimmt {
                    groesse: name(modell.name(g)),
                    tabelle: name(Some(auswahl.name())),
                    zeile: name(auswahl.zeilen().get(zeile).map(String::as_str)),
                });
            }
        }
        gestrichen.sort_unstable();
        gestrichen.dedup();
        Ok(gestrichen)
    }

    /// Die Größen, zu denen die Frage etwas angibt: bekannt oder optimiert.
    fn angegeben(&self) -> Vec<GroesseId> {
        let mut alle = self.basis.bekannt().to_vec();
        if let Variantenauftrag::Suche { frei, .. } = &self.auftrag {
            alle.extend(frei.iter().map(|v| v.groesse));
        }
        alle
    }

    /// Rechnet eine Kombination.
    fn rechne(&mut self, wahl: &[Achswert]) -> Result<Variantenstand, Variantengrund> {
        let tabellen: Vec<(AuswahlId, usize)> = self
            .achsen
            .iter()
            .zip(wahl)
            .filter_map(|(a, w)| match (a.art, *w) {
                (Achsenart::Tabelle(t), Achswert::Zeile(z)) => Some((t, z)),
                _ => None,
            })
            .collect();
        let angegeben = self.angegeben();
        let gestrichen = self.pruefe_ueberbestimmt(&tabellen, &angegeben)?;
        self.frage_fuer(&tabellen, &gestrichen)
            .map_err(Variantengrund::Struktur)?;
        let mut start = self.arbeitspunkt.clone();
        for (a, &w) in self.achsen.iter().zip(wahl) {
            a.setze(w, &mut start);
        }
        match self.auftrag.clone() {
            Variantenauftrag::Bereich => self.loese_faelle(&start, wahl, &[], None),
            Variantenauftrag::Suche {
                ziel,
                frei,
                auslegungsfaelle,
            } => match ziel {
                Some(ziel) if !frei.is_empty() => {
                    let frei: Vec<Variiert> = frei
                        .into_iter()
                        .filter(|v| !gestrichen.contains(&v.groesse))
                        .map(|v| crate::frage::in_zeilengrenzen(self.basis.modell(), &tabellen, v))
                        .collect();
                    if frei.is_empty() {
                        return self.loese_faelle(&start, wahl, &auslegungsfaelle, Some(ziel));
                    }
                    self.suche(&start, ziel, &frei, &auslegungsfaelle)
                }
                _ => self.loese_faelle(&start, wahl, &auslegungsfaelle, ziel),
            },
        }
    }

    /// Ohne stetige Suche: je Auslegungsfall eine Lösung vom Warmstart aus, sonst vom
    /// Arbeitspunkt.
    fn loese_faelle(
        &mut self,
        start: &Belegung,
        wahl: &[Achswert],
        auslegungsfaelle: &[Auslegungsfall],
        ziel: Option<Ziel>,
    ) -> Result<Variantenstand, Variantengrund> {
        let mut belegungen = Vec::with_capacity(auslegungsfaelle.len() + 1);
        belegungen.push(start.clone());
        for fall in auslegungsfaelle {
            let mut b = start.clone();
            for &(g, x) in &fall.werte {
                b.setze(g, x);
            }
            belegungen.push(b);
        }
        let frage = &self.aktuell;
        let mut loesungen = Vec::with_capacity(belegungen.len());
        for (i, b) in belegungen.iter().enumerate() {
            // Warmstart: die Lösung der vorigen Kombination mit den bekannten Werten und
            // Zeilen dieser.
            let warm = self.warm.get(i).map(|w| {
                let mut w = w.clone();
                for (g, x) in b.iter() {
                    if frage.bekannt().contains(&g) {
                        w.setze(g, x);
                    }
                }
                for (a, x) in b.wahlen() {
                    w.waehle(a, x);
                }
                for (a, &v) in self.achsen.iter().zip(wahl) {
                    a.setze(v, &mut w);
                }
                w
            });
            let versuch = |von: &Belegung| Ort::neu(frage, von).and_then(Ort::loese);
            let loesung = match warm.as_ref().map(versuch) {
                Some(Ok(l)) => l,
                Some(Err(_)) | None => versuch(b).map_err(Variantengrund::Rechnen)?,
            };
            loesungen.push(loesung);
        }
        let stand = stand_aus(frage, &loesungen, ziel, Vec::new(), Vec::new())?;
        let warm: Vec<Belegung> = loesungen.iter().map(Loesung::belegung).collect();
        drop(loesungen);
        self.warm = warm;
        Ok(stand)
    }

    /// Mit stetigen optimierten Größen: die Suche nach dem Besten in dieser Kombination,
    /// erst von der Lösung der vorigen Kombination aus, und wenn das nicht zulässig endet,
    /// vom Raster der Starts ([`Mehrstart`]).
    fn suche(
        &mut self,
        start: &Belegung,
        ziel: Ziel,
        frei: &[Variiert],
        auslegungsfaelle: &[Auslegungsfall],
    ) -> Result<Variantenstand, Variantengrund> {
        let frage = &self.aktuell;
        let mut bf =
            BestesFrage::neu(frage, ziel, frei, start.clone()).map_err(Variantengrund::Suche)?;
        if !auslegungsfaelle.is_empty() {
            let mut alle = Vec::with_capacity(auslegungsfaelle.len() + 1);
            alle.push(Auslegungsfall::neu(crate::frage::ARBEITSPUNKT, Vec::new()));
            alle.extend(auslegungsfaelle.iter().cloned());
            bf = bf
                .mit_auslegungsfaellen(alle)
                .map_err(Variantengrund::Suche)?;
        }
        let vom_nachbarn = self
            .warm_frei
            .as_ref()
            .and_then(|w| Suche::neu(&bf.clone().mit_start(w)).ok())
            .map(Suche::loese)
            .filter(|b| b.ort().zulaessig());
        let bestes: Bestes = match vom_nachbarn {
            Some(b) => b,
            None => {
                Mehrstart::neu(&bf)
                    .and_then(Mehrstart::loese)
                    .map_err(Variantengrund::Suche)?
                    .bestes
            }
        };
        let ort = bestes.ort();
        let loesungen = std::iter::once(ort.belegung())
            .chain(ort.weitere_auslegungsfaelle())
            .map(|b| Ort::neu(frage, b).and_then(Ort::loese))
            .collect::<Result<Vec<_>, _>>()
            .map_err(Variantengrund::Rechnen)?;
        let bindend = match &bestes {
            Bestes::Gefunden(g) => g.bindend.clone(),
            Bestes::NichtErfuellbar(_) | Bestes::Schrittgrenze(_) => Vec::new(),
        };
        let frei_werte = ort.frei().to_vec();
        let stand = stand_aus(frage, &loesungen, Some(ziel), frei_werte.clone(), bindend)?;
        drop(loesungen);
        self.warm_frei = Some(frei_werte);
        Ok(stand)
    }
}

/// Trägt je Nachweis ein, ob er über dem Band der unsicheren Größen der Kombination hält.
/// Ohne unsichere Größen rechnet das nichts.
fn sicherheit_im_band(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    nachweise: &mut [Nachweisstand],
) {
    if crate::unschaerfe::Unsichere::der_frage(frage, belegung, None)
        .kasten
        .is_empty()
    {
        return;
    }
    let Ok(antwort) = crate::unschaerfe::unschaerfe(frage, belegung) else {
        return;
    };
    for n in nachweise {
        n.sicher = antwort
            .zustand(n.block)
            .map(|z| z == crate::unschaerfe::Bandzustand::HaeltImBand);
    }
}

/// Der Stand aus den Lösungen, eine je Auslegungsfall (die erste ist der Arbeitspunkt):
/// Werte, Fälle und Ziel im ersten, je Nachweis der Fall mit der größten Verletzung.
fn stand_aus(
    frage: &GepruefteFrage<'_>,
    loesungen: &[Loesung<'_, '_>],
    ziel: Option<Ziel>,
    frei: Vec<(GroesseId, f64)>,
    bindend: Vec<Bindend>,
) -> Result<Variantenstand, Variantengrund> {
    let intern = || Variantengrund::Rechnen(RechenFehler::intern());
    let erste = loesungen.first().ok_or_else(intern)?;
    let werte: Vec<(GroesseId, f64)> = frage
        .gesucht_einzeln()
        .iter()
        .map(|&g| Some((g, erste.wert(g)?)))
        .collect::<Option<_>>()
        .ok_or_else(intern)?;
    let mut nachweise: Vec<Nachweisstand> = Vec::with_capacity(frage.nachweise().len());
    for (fall, l) in loesungen.iter().enumerate() {
        for (k, &block) in frage.nachweise().iter().enumerate() {
            let (wert, verletzung) = nachweis_mit_verletzung(frage, block, l);
            let neu = Nachweisstand {
                block,
                wert,
                auslegungsfall: fall,
                verletzung,
                sicher: None,
            };
            match nachweise.get_mut(k) {
                None => nachweise.push(neu),
                Some(alt) => {
                    let schlimmer = match (alt.verletzung, verletzung) {
                        (Some(a), Some(v)) => v > a,
                        (Some(_), None) => true,
                        (None, _) => false,
                    };
                    if schlimmer {
                        *alt = neu;
                    }
                }
            }
        }
    }
    sicherheit_im_band(frage, &erste.belegung(), &mut nachweise);
    let ziel = match ziel {
        Some(z) => Some(
            werte
                .iter()
                .find(|(g, _)| *g == z.groesse)
                .map(|(_, x)| *x)
                .ok_or_else(intern)?,
        ),
        None => None,
    };
    Ok(Variantenstand {
        frei,
        werte,
        nachweise,
        faelle: erste.faelle().to_vec(),
        ziel,
        bindend,
    })
}
