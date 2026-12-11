//! Unschärfe einer Antwort: Wie weit bewegen sich die Ergebnisse, wenn die unsicheren
//! bekannten Größen ihren Bereich durchlaufen?
//!
//! Eine bekannte Größe der Art `uncertain` mit Bereich im Modell
//! (`quantity mu [1] uncertain 0.1..0.2`) ist in der Frage bekannt mit ihrem Wert; ihr
//! Bereich ist die Spanne, in der der wahre Wert liegen kann. Die [`Unschaerfesuche`]
//! rechnet über dem Kasten aller dieser Bereiche ([`crate::kasten`]) je gesuchter Größe
//! und je Nachweis das Band und dazu je unsicherer Größe das Band, wenn nur sie läuft
//! (ihr Anteil). Ein eigener Aufruf: Die [`crate::Antwort`] selbst rechnet nichts davon
//! und wird nicht langsamer; [`crate::Antwort::mit_unschaerfe`] trägt die Anteile in ihre
//! Stützen ein.

use crate::antwort::Unschaerfe;
use crate::id::GroesseId;
use crate::kasten::{
    KastenFehler, Kastenergebnis, Kastengroesse, Kastenstand, Kastenstelle, Kastensuche,
    Kastenziel, Zielband, erfuellt, spaltenwert,
};
use crate::modell::Art;
use crate::rechnen::Belegung;
use crate::struktur::GepruefteFrage;
use crate::zusatz::Blockkennung;

/// Ob ein Nachweis über dem Band der unsicheren Größen hält.
#[derive(Debug, Clone, PartialEq)]
pub enum Bandzustand {
    /// Er hält am Wert und an jeder gerechneten Stelle des Bands.
    HaeltImBand,
    /// Er hält am Wert der Frage, kippt aber im Band.
    HaeltNurAmWert {
        /// Die schlechteste Stelle im Band; dort ist er verletzt.
        kippt: Kastenstelle,
    },
    /// Er hält schon am Wert der Frage nicht.
    HaeltNicht,
}

/// Die unsicheren Vorgaben einer Frage (bekannte Größen und Katalogspalten, die im
/// Ausschnitt den Wert der gewählten Zeile liefern), nach dem, was sie zum Band beitragen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Unsichere {
    /// Der Kasten: je unsicherer bekannter Größe mit Bereich ihre Spanne (der Bereich,
    /// erweitert um den Wert der Frage, wenn er außerhalb liegt).
    pub kasten: Vec<Kastengroesse>,
    /// Unsichere bekannte Größen ohne Bereich mit beiden Grenzen (keiner oder ein offener
    /// wie `0..`): Sie tragen nichts zum Band bei.
    pub ohne_bereich: Vec<GroesseId>,
    /// Größen, deren Wert in der Frage außerhalb ihres Bereichs liegt: Die Spanne einer
    /// bekannten Größe ist um den Wert erweitert; eine Katalogspalte steht nicht im Kasten
    /// (mit dem Zeilenwert außerhalb ihres Bereichs ist die Frage nicht rechenbar).
    pub ausserhalb: Vec<GroesseId>,
}

impl Unsichere {
    /// Die unsicheren bekannten Größen der Frage an der Belegung. `ohne` läuft nicht mit
    /// (die Achse eines Verlaufs).
    #[must_use]
    pub fn der_frage(
        frage: &GepruefteFrage<'_>,
        belegung: &Belegung,
        ohne: Option<GroesseId>,
    ) -> Self {
        let mut unsichere = Self::default();
        for &g in frage.bekannt() {
            let Some(groesse) = frage.groesse(g) else {
                continue;
            };
            if groesse.art() != Some(Art::Unsicher) || ohne == Some(g) {
                continue;
            }
            let Some((bereich, (unten, oben))) = groesse
                .bereich()
                .and_then(|b| b.geschlossen().map(|grenzen| (b, grenzen)))
            else {
                unsichere.ohne_bereich.push(g);
                continue;
            };
            let Ok(mut spanne) = Kastengroesse::neu(g, unten, oben) else {
                continue;
            };
            if let Some(wert) = belegung.wert(g)
                && !bereich.enthaelt(wert)
            {
                spanne = spanne.erweitert_um(wert);
                unsichere.ausserhalb.push(g);
            }
            unsichere.kasten.push(spanne);
        }
        // Eine unsichere Katalogspalte ist keine bekannte Größe, aber eine Vorgabe: Sie
        // läuft um den Wert der gewählten Zeile.
        for g in frage.unbekannte() {
            let Some(groesse) = frage.groesse(g) else {
                continue;
            };
            if groesse.art() != Some(Art::Unsicher) || ohne == Some(g) {
                continue;
            }
            let Some(wert) = spaltenwert(frage, belegung, g) else {
                continue;
            };
            let Some((bereich, (unten, oben))) = groesse
                .bereich()
                .and_then(|b| b.geschlossen().map(|grenzen| (b, grenzen)))
            else {
                unsichere.ohne_bereich.push(g);
                continue;
            };
            // Der Bereich begrenzt die Spalte als Unbekannte: Mit einem Zeilenwert außerhalb
            // ist schon die Frage nicht rechenbar, die Spanne lässt sich nicht erweitern.
            if !bereich.enthaelt(wert) {
                unsichere.ausserhalb.push(g);
                continue;
            }
            if let Ok(spanne) = Kastengroesse::neu(g, unten, oben) {
                unsichere.kasten.push(spanne);
            }
        }
        unsichere
    }
}

/// Die Unschärfe einer Antwort.
#[derive(Debug, Clone, PartialEq)]
pub struct Unschaerfeantwort {
    gesamt: Kastenergebnis,
    /// Je unsicherer Größe das Ergebnis, wenn nur sie läuft; leer bei nur einer Größe.
    einzeln: Vec<(GroesseId, Kastenergebnis)>,
    ohne_bereich: Vec<GroesseId>,
    ausserhalb: Vec<GroesseId>,
}

impl Unschaerfeantwort {
    /// Das Ergebnis über dem ganzen Kasten: die Bänder aller gesuchten Größen und
    /// Nachweise, wie sie zustande kamen, nicht rechenbare Stellen, Abbruch.
    #[must_use]
    pub fn gesamt(&self) -> &Kastenergebnis {
        &self.gesamt
    }

    /// Das Band einer gesuchten Größe.
    #[must_use]
    pub fn band(&self, gesucht: GroesseId) -> Option<&Zielband> {
        self.gesamt.groesse(gesucht)
    }

    /// Das Band eines Nachweises (Auslastung oder Abstand).
    #[must_use]
    pub fn nachweisband(&self, block: impl Into<Blockkennung>) -> Option<&Zielband> {
        self.gesamt.nachweis(block)
    }

    /// Ob ein Nachweis im Band hält; `None`, wenn er am Wert der Frage nicht bewertbar
    /// ist oder kein Band hat.
    #[must_use]
    pub fn zustand(&self, block: impl Into<Blockkennung>) -> Option<Bandzustand> {
        let band = self.gesamt.nachweis(block)?;
        if !erfuellt(band.mass(), band.am_wert()?)? {
            return Some(Bandzustand::HaeltNicht);
        }
        let schlechtestes = band.schlechtestes()?;
        Some(if erfuellt(band.mass(), schlechtestes.wert())? {
            Bandzustand::HaeltImBand
        } else {
            Bandzustand::HaeltNurAmWert {
                kippt: schlechtestes.stelle().clone(),
            }
        })
    }

    /// Die unsicheren Größen, die das Band aufspannen, mit ihren Spannen.
    #[must_use]
    pub fn unsichere(&self) -> &[Kastengroesse] {
        self.gesamt.kasten()
    }

    /// Das Ergebnis, wenn nur die unsichere Größe `uncertain` läuft: ihr Anteil an jedem
    /// Band, mit Stellen und Güte.
    #[must_use]
    pub fn nur(&self, unsicher: GroesseId) -> Option<&Kastenergebnis> {
        if let Some((_, ergebnis)) = self.einzeln.iter().find(|(g, _)| *g == unsicher) {
            return Some(ergebnis);
        }
        // Nur eine Größe im Kasten: Ihr Anteil ist das ganze Band.
        let allein = self.gesamt.kasten().len() == 1
            && !self.gesamt.ohne_wirkung().contains(&unsicher)
            && self.gesamt.kasten().iter().any(|k| k.groesse() == unsicher);
        allein.then_some(&self.gesamt)
    }

    /// Der Anteil einer unsicheren Größe an der Bandbreite eines Ziels: das Band, wenn nur
    /// sie läuft. `None`, wenn sie nicht im Kasten ist, nicht auf das Ziel wirkt oder das
    /// Ziel kein Band hat.
    #[must_use]
    pub fn anteil(&self, ziel: Kastenziel, unsicher: GroesseId) -> Option<Unschaerfe> {
        let band = self.nur(unsicher)?.ziel(ziel)?.band()?;
        Some(Unschaerfe::neu(
            (
                band.kleinster().wert(),
                band.kleinster().stelle().wert(unsicher)?,
            ),
            (
                band.groesster().wert(),
                band.groesster().stelle().wert(unsicher)?,
            ),
        ))
    }

    /// Unsichere bekannte Größen ohne Bereich: Sie tragen nichts bei; die Oberfläche
    /// bietet dort an, einen Bereich zu setzen ([`crate::quelltext::Quelltext::setze_bereich`]).
    #[must_use]
    pub fn ohne_bereich(&self) -> &[GroesseId] {
        &self.ohne_bereich
    }

    /// Größen, deren Wert in der Frage außerhalb ihres Bereichs liegt: Das Band ist um
    /// den Wert erweitert. Eine unsichere Katalogspalte, deren Zeilenwert außerhalb liegt,
    /// steht auch hier; mit ihr ist die Frage nicht rechenbar.
    #[must_use]
    pub fn ausserhalb(&self) -> &[GroesseId] {
        &self.ausserhalb
    }
}

/// Die Suche nach der Unschärfe, in Schritten.
#[derive(Debug, Clone)]
pub struct Unschaerfesuche<'f, 'm> {
    gesamt: Kastensuche<'f, 'm>,
    einzeln: Vec<(GroesseId, Kastensuche<'f, 'm>)>,
    ohne_bereich: Vec<GroesseId>,
    ausserhalb: Vec<GroesseId>,
    grenze: u64,
}

impl<'f, 'm> Unschaerfesuche<'f, 'm> {
    /// Bereitet die Suche vor: der Kasten der unsicheren bekannten Größen mit Bereich
    /// ([`Unsichere::der_frage`]) an der Belegung der Frage. `grenze` ist die Obergrenze
    /// der Rechnungen insgesamt ([`crate::kasten::GRENZE_RECHNUNGEN`] als Vorgabe).
    ///
    /// # Errors
    /// [`KastenFehler::ZuVieleKombinationen`] und [`KastenFehler::KeinWert`] für diskrete
    /// unsichere Größen.
    pub fn neu(
        frage: &'f GepruefteFrage<'m>,
        belegung: &Belegung,
        grenze: u64,
    ) -> Result<Self, KastenFehler> {
        let unsichere = Unsichere::der_frage(frage, belegung, None);
        let gesamt = Kastensuche::neu(frage, belegung, &unsichere.kasten, grenze)?;
        let wirkend: Vec<Kastengroesse> = unsichere
            .kasten
            .iter()
            .filter(|k| frage.bekannt_im_ausschnitt().contains(&k.groesse()))
            .copied()
            .collect();
        let einzeln = if wirkend.len() < 2 {
            Vec::new()
        } else {
            wirkend
                .iter()
                .map(|k| {
                    Ok((
                        k.groesse(),
                        Kastensuche::neu(frage, belegung, &[*k], grenze)?,
                    ))
                })
                .collect::<Result<_, KastenFehler>>()?
        };
        Ok(Self {
            gesamt,
            einzeln,
            ohne_bereich: unsichere.ohne_bereich,
            ausserhalb: unsichere.ausserhalb,
            grenze,
        })
    }

    /// Rechnungen bisher, über alle Kästen.
    #[must_use]
    pub fn rechnungen(&self) -> u64 {
        self.gesamt.rechnungen()
            + self
                .einzeln
                .iter()
                .map(|(_, s)| s.rechnungen())
                .sum::<u64>()
    }

    /// Rechnet ein Stück weiter: erst der ganze Kasten, dann jede Größe allein.
    pub fn schritt(&mut self) -> Kastenstand {
        let gesamt = self.rechnungen();
        let grenze = self.grenze;
        let suchen =
            std::iter::once(&mut self.gesamt).chain(self.einzeln.iter_mut().map(|e| &mut e.1));
        let mut geplant = 0;
        let mut laeuft = false;
        for suche in suchen {
            if laeuft || suche.ist_fertig() {
                geplant += suche.geplant();
                continue;
            }
            // Was die anderen Kästen von der Obergrenze übrig lassen.
            suche.begrenze(grenze.saturating_sub(gesamt - suche.rechnungen()));
            suche.schritt();
            geplant += suche.geplant();
            laeuft = true;
        }
        if laeuft {
            let gerechnet = self.rechnungen();
            Kastenstand::Laeuft {
                gerechnet,
                geplant: geplant.max(gerechnet),
            }
        } else {
            Kastenstand::Fertig
        }
    }

    /// Rechnet bis zum Ende oder bis zur Obergrenze.
    #[must_use]
    pub fn loese(mut self) -> Unschaerfeantwort {
        while self.schritt() != Kastenstand::Fertig {}
        self.ergebnis()
    }

    /// Das Ergebnis nach dem bisherigen Stand; vor [`Kastenstand::Fertig`] das bisher
    /// Beste, als abgebrochen gekennzeichnet.
    #[must_use]
    pub fn ergebnis(&self) -> Unschaerfeantwort {
        Unschaerfeantwort {
            gesamt: self.gesamt.ergebnis(),
            einzeln: self
                .einzeln
                .iter()
                .map(|(g, s)| (*g, s.ergebnis()))
                .collect(),
            ohne_bereich: self.ohne_bereich.clone(),
            ausserhalb: self.ausserhalb.clone(),
        }
    }
}

/// Die Unschärfe der Antwort auf die Frage an der Belegung, mit
/// [`crate::kasten::GRENZE_RECHNUNGEN`].
///
/// # Errors
/// [`KastenFehler`] wie [`Unschaerfesuche::neu`].
pub fn unschaerfe(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
) -> Result<Unschaerfeantwort, KastenFehler> {
    Ok(Unschaerfesuche::neu(frage, belegung, crate::kasten::GRENZE_RECHNUNGEN)?.loese())
}

/// Das Band an einer Stützstelle eines Verlaufs.
#[derive(Debug, Clone, PartialEq)]
pub struct Schlauchpunkt {
    /// Der Wert der Größe, über der der Verlauf läuft.
    pub x: f64,
    /// Die Bänder an dieser Stelle über dem Kasten der unsicheren Größen.
    pub ergebnis: Kastenergebnis,
}

/// Der Schlauch um einen Verlauf: das Band der Unschärfe je Stützstelle, in Schritten.
/// Die Stützstellen wählt der Aufrufer, in der Regel weniger als der Verlauf Punkte hat.
#[derive(Debug, Clone)]
pub struct Schlauchsuche<'f, 'm> {
    suchen: Vec<(f64, Kastensuche<'f, 'm>)>,
}

impl<'f, 'm> Schlauchsuche<'f, 'm> {
    /// Bereitet den Schlauch vor: je Wert aus `stellen` der bekannten Größe `over` eine
    /// Suche über dem Kasten der unsicheren Größen (ohne `over` selbst). `grenze` ist
    /// die Obergrenze der Rechnungen je Stützstelle.
    ///
    /// # Errors
    /// [`KastenFehler`] wie [`Kastensuche::neu`].
    pub fn neu(
        frage: &'f GepruefteFrage<'m>,
        belegung: &Belegung,
        ueber: GroesseId,
        stellen: &[f64],
        grenze: u64,
    ) -> Result<Self, KastenFehler> {
        let kasten = Unsichere::der_frage(frage, belegung, Some(ueber)).kasten;
        let suchen = stellen
            .iter()
            .map(|&x| {
                let mut hier = belegung.clone();
                hier.setze(ueber, x);
                Ok((x, Kastensuche::neu(frage, &hier, &kasten, grenze)?))
            })
            .collect::<Result<_, KastenFehler>>()?;
        Ok(Self { suchen })
    }

    /// Rechnet ein Stück weiter, Stützstelle für Stützstelle.
    pub fn schritt(&mut self) -> Kastenstand {
        let mut geplant = 0;
        let mut gerechnet = 0;
        let mut laeuft = false;
        for (_, suche) in &mut self.suchen {
            if !laeuft && !suche.ist_fertig() {
                suche.schritt();
                laeuft = true;
            }
            geplant += suche.geplant();
            gerechnet += suche.rechnungen();
        }
        if laeuft {
            Kastenstand::Laeuft { gerechnet, geplant }
        } else {
            Kastenstand::Fertig
        }
    }

    /// Rechnet bis zum Ende oder bis zur Obergrenze.
    #[must_use]
    pub fn loese(mut self) -> Vec<Schlauchpunkt> {
        while self.schritt() != Kastenstand::Fertig {}
        self.ergebnis()
    }

    /// Die Stützstellen nach dem bisherigen Stand.
    #[must_use]
    pub fn ergebnis(&self) -> Vec<Schlauchpunkt> {
        self.suchen
            .iter()
            .map(|(x, suche)| Schlauchpunkt {
                x: *x,
                ergebnis: suche.ergebnis(),
            })
            .collect()
    }
}
