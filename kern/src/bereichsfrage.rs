//! Frage über einen Bereich: Bekannte Größen tragen statt eines Werts eine Spanne
//! (`range Q = 1000..5000` im Abschnitt `question`), und die Antwort nennt je Nachweis die
//! schlechteste Stelle im Kasten dieser Spannen.
//!
//! Gedacht für abzudeckende Größen (Nutzlast, Spannweite), erlaubt für jede bekannte Größe.
//! Gerechnet wird mit [`crate::kasten`]; die [`Bereichsantwort`] liest dessen Ergebnis als
//! Antwort auf die Frage. Unsichere Größen bleiben dabei an ihrem Wert: Die Unschärfe an
//! einer Stelle gibt [`crate::unschaerfe`] für die gewöhnliche Frage dieser Stelle
//! ([`crate::Fragestellung::an_stelle`]).

use crate::id::GroesseId;
use crate::kasten::{
    GRENZE_RECHNUNGEN, KastenFehler, Kastenergebnis, Kastenextrem, Kastengroesse, Kastensuche,
    Kastenziel, Zielband, Zielmass, erfuellt,
};
use crate::rechnen::Belegung;
use crate::struktur::GepruefteFrage;
use crate::zusatz::Blockkennung;

/// Ein Nachweis über dem Bereich: seine schlechteste und seine beste Stelle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nachweisstellen<'a> {
    /// Der Nachweis.
    pub block: Blockkennung,
    /// Ob die Werte Auslastungen (größer ist schlechter) oder Abstände (kleiner ist
    /// schlechter) sind.
    pub mass: Zielmass,
    /// Die schlechteste Stelle: größte Auslastung oder kleinster Abstand, mit den Werten
    /// der Bereichsgrößen dort.
    pub schlechteste: &'a Kastenextrem,
    /// Die beste Stelle.
    pub beste: &'a Kastenextrem,
    /// Ob der Nachweis an der schlechtesten gerechneten Stelle erfüllt ist.
    pub haelt: bool,
}

/// Die Antwort auf eine Frage über einen Bereich.
#[derive(Debug, Clone, PartialEq)]
pub struct Bereichsantwort {
    ergebnis: Kastenergebnis,
}

impl Bereichsantwort {
    /// Liest das Ergebnis einer [`Kastensuche`] über den Bereichen der Frage als Antwort;
    /// für Aufrufer, die die Suche selbst in Schritten rechnen.
    #[must_use]
    pub fn aus(ergebnis: Kastenergebnis) -> Self {
        Self { ergebnis }
    }

    /// Je Nachweis der Frage seine schlechteste und beste Stelle, in der Reihenfolge der
    /// Frage. Ein Nachweis, der an keiner gerechneten Stelle bewertbar war, fehlt.
    #[must_use]
    pub fn nachweise(&self) -> Vec<Nachweisstellen<'_>> {
        self.ergebnis
            .ziele()
            .iter()
            .filter_map(|band| {
                let Kastenziel::Nachweis(block) = band.ziel() else {
                    return None;
                };
                let schlechteste = band.schlechtestes()?;
                Some(Nachweisstellen {
                    block,
                    mass: band.mass(),
                    schlechteste,
                    beste: band.bestes()?,
                    haelt: erfuellt(band.mass(), schlechteste.wert())?,
                })
            })
            .collect()
    }

    /// Schlechteste und beste Stelle eines Nachweises.
    #[must_use]
    pub fn nachweis(&self, block: impl Into<Blockkennung>) -> Option<Nachweisstellen<'_>> {
        let block = block.into();
        self.nachweise().into_iter().find(|n| n.block == block)
    }

    /// Kleinster und größter Wert einer gesuchten Größe über dem Bereich, je mit Stelle.
    #[must_use]
    pub fn gesucht(&self, groesse: GroesseId) -> Option<&Zielband> {
        self.ergebnis.groesse(groesse)
    }

    /// Das ganze Ergebnis: alle Bänder, der Kasten, nicht rechenbare Stellen, Abbruch.
    #[must_use]
    pub fn ergebnis(&self) -> &Kastenergebnis {
        &self.ergebnis
    }
}

/// Die Antwort auf die Frage über die Bereiche `bereiche`
/// ([`crate::Fragestellung::bereiche`]) an der Belegung der Frage, mit
/// [`GRENZE_RECHNUNGEN`]. In Schritten: [`Kastensuche`] mit denselben Angaben, danach
/// [`Bereichsantwort::from`].
///
/// # Errors
/// [`KastenFehler`] wie [`Kastensuche::neu`].
pub fn bereichsantwort(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    bereiche: &[Kastengroesse],
) -> Result<Bereichsantwort, KastenFehler> {
    Ok(Bereichsantwort::aus(
        Kastensuche::neu(frage, belegung, bereiche, GRENZE_RECHNUNGEN)?.loese(),
    ))
}
