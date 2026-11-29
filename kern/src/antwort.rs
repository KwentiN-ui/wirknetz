//! Antwort auf die Frageart "Verhalten" in fester Gestalt: Ergebnis, Waage, Stützen,
//! Reichweite.
//!
//! Eine [`Antwort`] entsteht aus einer [`Loesung`] und enthält nur Kennungen und Zahlen.
//! Darstellung und Texte für Menschen sind Sache von Server und Oberfläche.
//!
//! - **Ergebnis**: je Paar aus gesuchter Größe `z` und bekannter Größe `x` des Ausschnitts
//!   der Exponent `d ln z / d ln x` und seine [`Richtung`].
//! - **Waage**: derselbe Exponent, exakt zerlegt nach den Blöcken, in denen `x` steht.
//! - **Stützen**: je gesuchter Größe die bekannten Größen, nach Betrag des Exponenten.
//! - **Reichweite**: je Nachweis (Ungleichung `links <= rechts`) die Auslastung
//!   `links / rechts` und je bekannter Größe der Abstand zur Grenze in erster Näherung.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::error::Error;
use std::fmt;

use crate::id::{BlockId, GroesseId};
use crate::modell::Inhalt;
use crate::rechnen::Loesung;

/// Ab diesem Betrag hat ein Exponent einen Einfluss; darunter gilt [`Richtung::KeinEinfluss`].
pub const SCHWELLE_EINFLUSS: f64 = 1e-9;

/// Richtung, in die eine Größe einer anderen folgt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Richtung {
    /// Wächst `x`, wächst `z` (Exponent über der Schwelle).
    Steigt,
    /// Wächst `x`, fällt `z` (Exponent unter minus der Schwelle).
    Faellt,
    /// Betrag des Exponenten unter [`SCHWELLE_EINFLUSS`].
    KeinEinfluss,
}

impl Richtung {
    /// Richtung eines Exponenten.
    #[must_use]
    pub fn aus_exponent(exponent: f64) -> Self {
        if exponent > SCHWELLE_EINFLUSS {
            Self::Steigt
        } else if exponent < -SCHWELLE_EINFLUSS {
            Self::Faellt
        } else {
            Self::KeinEinfluss
        }
    }
}

/// Lokaler Exponent mit seiner Richtung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Exponent {
    wert: f64,
    richtung: Richtung,
}

impl Exponent {
    fn neu(wert: f64) -> Self {
        Self {
            wert,
            richtung: Richtung::aus_exponent(wert),
        }
    }

    /// `d ln z / d ln x` am Ort.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Richtung des Exponenten.
    #[must_use]
    pub fn richtung(&self) -> Richtung {
        self.richtung
    }
}

/// Beitrag eines Blocks zum Exponenten (ein Wirkpfad der Waage).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beitrag {
    block: BlockId,
    wert: f64,
}

impl Beitrag {
    /// Der Block, in dem die bekannte Größe steht.
    #[must_use]
    pub fn block(&self) -> BlockId {
        self.block
    }

    /// Sein Anteil am Exponenten. Rückkopplungen über andere Blöcke sind enthalten.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }
}

/// Wirkung einer bekannten Größe auf eine gesuchte: Exponent und Waage.
#[derive(Debug, Clone, PartialEq)]
pub struct Wirkung {
    bekannt: GroesseId,
    exponent: Exponent,
    waage: Vec<Beitrag>,
}

impl Wirkung {
    /// Die bekannte Größe.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// Exponent der gesuchten über die bekannte Größe.
    #[must_use]
    pub fn exponent(&self) -> Exponent {
        self.exponent
    }

    /// Beiträge der Blöcke des Ausschnitts, in denen die bekannte Größe steht, nach Betrag
    /// absteigend. Ihre Summe ist der Exponent.
    #[must_use]
    pub fn waage(&self) -> &[Beitrag] {
        &self.waage
    }
}

/// Ergebnis für eine gesuchte Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Ergebnis {
    gesucht: GroesseId,
    wert: f64,
    wirkungen: Vec<Wirkung>,
}

impl Ergebnis {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Ihr Wert am Ort.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Wirkung jeder bekannten Größe des Ausschnitts, in der Reihenfolge des Ausschnitts.
    #[must_use]
    pub fn wirkungen(&self) -> &[Wirkung] {
        &self.wirkungen
    }

    /// Wirkung einer bestimmten bekannten Größe.
    #[must_use]
    pub fn wirkung(&self, bekannt: GroesseId) -> Option<&Wirkung> {
        self.wirkungen.iter().find(|w| w.bekannt == bekannt)
    }
}

/// Unschärfe einer Stütze. Noch ohne Werte: Der Typ hat keine Variante, eine Stütze trägt
/// daher immer `None`. Er hält den Platz in der Schnittstelle frei.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unschaerfe {}

/// Eine bekannte Größe, auf die sich eine gesuchte stützt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stuetze {
    bekannt: GroesseId,
    exponent: Exponent,
    unschaerfe: Option<Unschaerfe>,
}

impl Stuetze {
    /// Die bekannte Größe.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// Exponent der gesuchten über diese Größe.
    #[must_use]
    pub fn exponent(&self) -> Exponent {
        self.exponent
    }

    /// Unschärfe der bekannten Größe; noch nicht bestimmt, daher immer `None`.
    #[must_use]
    pub fn unschaerfe(&self) -> Option<Unschaerfe> {
        self.unschaerfe
    }
}

/// Stützen einer gesuchten Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Stuetzen {
    gesucht: GroesseId,
    liste: Vec<Stuetze>,
}

impl Stuetzen {
    /// Die gesuchte Größe.
    #[must_use]
    pub fn gesucht(&self) -> GroesseId {
        self.gesucht
    }

    /// Die bekannten Größen des Ausschnitts nach Betrag des Exponenten absteigend; bei
    /// gleichem Betrag in der Reihenfolge des Ausschnitts.
    #[must_use]
    pub fn liste(&self) -> &[Stuetze] {
        &self.liste
    }
}

/// Zustand eines Nachweises am Ort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Zustand {
    /// `links <= rechts`.
    Erfuellt,
    /// `links > rechts`.
    Verletzt,
}

/// Abstand zur Grenze über eine bekannte Größe, in erster Näherung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AbstandErsterOrdnung {
    bekannt: GroesseId,
    exponent: Exponent,
    faktor: Option<f64>,
}

impl AbstandErsterOrdnung {
    /// Die bekannte Größe.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// Exponent der Auslastung über diese Größe.
    #[must_use]
    pub fn exponent(&self) -> Exponent {
        self.exponent
    }

    /// Faktor, mit dem die bekannte Größe zu multiplizieren ist, bis die Auslastung 1
    /// erreicht: `eta^(-1/exponent)`. Das ist eine Näherung erster Ordnung, gültig, solange
    /// der Exponent auf dem Weg dorthin etwa gleich bleibt. `None` bei
    /// [`Richtung::KeinEinfluss`].
    #[must_use]
    pub fn faktor(&self) -> Option<f64> {
        self.faktor
    }
}

/// Reichweite eines Nachweises `links <= rechts` am Ort.
#[derive(Debug, Clone, PartialEq)]
pub struct Reichweite {
    links: f64,
    rechts: f64,
    auslastung: f64,
    zustand: Zustand,
    abstaende: Vec<AbstandErsterOrdnung>,
}

impl Reichweite {
    /// Wert der linken Seite.
    #[must_use]
    pub fn links(&self) -> f64 {
        self.links
    }

    /// Wert der rechten Seite.
    #[must_use]
    pub fn rechts(&self) -> f64 {
        self.rechts
    }

    /// Auslastung `eta = links / rechts`.
    #[must_use]
    pub fn auslastung(&self) -> f64 {
        self.auslastung
    }

    /// Erfüllt oder verletzt.
    #[must_use]
    pub fn zustand(&self) -> Zustand {
        self.zustand
    }

    /// Abstand zur Grenze je bekannter Größe des Ausschnitts, in der Reihenfolge des
    /// Ausschnitts.
    #[must_use]
    pub fn abstaende(&self) -> &[AbstandErsterOrdnung] {
        &self.abstaende
    }

    /// Abstand über eine bestimmte bekannte Größe.
    #[must_use]
    pub fn abstand(&self, bekannt: GroesseId) -> Option<&AbstandErsterOrdnung> {
        self.abstaende.iter().find(|a| a.bekannt == bekannt)
    }
}

/// Ein Nachweis der Frage mit seiner Reichweite oder dem Grund, warum sie fehlt.
#[derive(Debug, Clone, PartialEq)]
pub struct Nachweis {
    block: BlockId,
    reichweite: Result<Reichweite, NachweisFehler>,
}

impl Nachweis {
    /// Der Ungleichungs-Block.
    #[must_use]
    pub fn block(&self) -> BlockId {
        self.block
    }

    /// Reichweite am Ort. Ein Fehler betrifft nur diesen Nachweis.
    ///
    /// # Errors
    /// [`NachweisFehler`], wenn der Nachweis am Ort nicht auswertbar ist.
    pub fn reichweite(&self) -> Result<&Reichweite, &NachweisFehler> {
        self.reichweite.as_ref()
    }
}

/// Grund, warum ein einzelner Nachweis keine Reichweite hat.
#[derive(Debug, Clone, PartialEq)]
pub enum NachweisFehler {
    /// Eine Seite ist am Ort nicht auswertbar oder nicht endlich.
    NichtAuswertbar {
        /// Name des Blocks.
        block: String,
    },
    /// Eine Seite ist nicht positiv; die Auslastung ist dann kein Verhältnis.
    SeiteNichtPositiv {
        /// Name des Blocks.
        block: String,
        /// Wert der linken Seite.
        links: f64,
        /// Wert der rechten Seite.
        rechts: f64,
    },
}

impl fmt::Display for NachweisFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NichtAuswertbar { block } => {
                write!(f, "Nachweis \"{block}\" ist am Ort nicht auswertbar")
            }
            Self::SeiteNichtPositiv {
                block,
                links,
                rechts,
            } => write!(
                f,
                "Nachweis \"{block}\": beide Seiten müssen positiv sein, links {links}, rechts {rechts}"
            ),
        }
    }
}

impl Error for NachweisFehler {}

/// Fehler beim Bilden einer Antwort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AntwortFehler {
    /// Eine innere Annahme ist verletzt (Fehler im Kern, nicht im Modell).
    Intern,
}

impl fmt::Display for AntwortFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Intern => write!(f, "innerer Fehler beim Bilden der Antwort"),
        }
    }
}

impl Error for AntwortFehler {}

/// Antwort auf die Frageart "Verhalten".
#[derive(Debug, Clone, PartialEq)]
pub struct Antwort {
    ergebnisse: Vec<Ergebnis>,
    stuetzen: Vec<Stuetzen>,
    nachweise: Vec<Nachweis>,
}

impl Antwort {
    /// Bildet die Antwort aus einer Lösung. Aufwand: je gesuchter Größe linear in der Zahl
    /// der Einträge bekannter Größen in den Blöcken des Ausschnitts, dazu je Nachweis die
    /// Zahl seiner Ports mal der bekannten Größen des Ausschnitts.
    ///
    /// # Errors
    /// [`AntwortFehler::Intern`], wenn die Lösung nicht zu ihrer Frage passt.
    pub fn aus(loesung: &Loesung<'_, '_>) -> Result<Self, AntwortFehler> {
        let frage = loesung.ort().frage();
        let bekannt = frage.bekannt_im_ausschnitt();
        let mut ergebnisse = Vec::with_capacity(frage.gesucht().len());
        let mut stuetzen = Vec::with_capacity(frage.gesucht().len());
        for &gesucht in frage.gesucht() {
            let mut wirkungen = Vec::with_capacity(bekannt.len());
            for &x in bekannt {
                let exponent = loesung.exponent(gesucht, x).ok_or(AntwortFehler::Intern)?;
                let mut waage: Vec<Beitrag> = loesung
                    .zerlegung(gesucht, x)
                    .ok_or(AntwortFehler::Intern)?
                    .into_iter()
                    .map(|(block, wert)| Beitrag { block, wert })
                    .collect();
                waage.sort_by(|a, b| nach_betrag(a.wert, b.wert));
                wirkungen.push(Wirkung {
                    bekannt: x,
                    exponent: Exponent::neu(exponent),
                    waage,
                });
            }
            let mut liste: Vec<Stuetze> = wirkungen
                .iter()
                .map(|w| Stuetze {
                    bekannt: w.bekannt,
                    exponent: w.exponent,
                    unschaerfe: None,
                })
                .collect();
            liste.sort_by(|a, b| nach_betrag(a.exponent.wert, b.exponent.wert));
            stuetzen.push(Stuetzen { gesucht, liste });
            ergebnisse.push(Ergebnis {
                gesucht,
                wert: loesung.wert(gesucht).ok_or(AntwortFehler::Intern)?,
                wirkungen,
            });
        }
        let nachweise = frage
            .nachweise()
            .iter()
            .map(|&block| {
                Ok(Nachweis {
                    block,
                    reichweite: reichweite(loesung, block)?,
                })
            })
            .collect::<Result<_, AntwortFehler>>()?;
        Ok(Self {
            ergebnisse,
            stuetzen,
            nachweise,
        })
    }

    /// Ergebnis je gesuchter Größe, in der Reihenfolge der Frage.
    #[must_use]
    pub fn ergebnisse(&self) -> &[Ergebnis] {
        &self.ergebnisse
    }

    /// Ergebnis einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn ergebnis(&self, gesucht: GroesseId) -> Option<&Ergebnis> {
        self.ergebnisse.iter().find(|e| e.gesucht == gesucht)
    }

    /// Stützen je gesuchter Größe, in der Reihenfolge der Frage.
    #[must_use]
    pub fn stuetzen(&self) -> &[Stuetzen] {
        &self.stuetzen
    }

    /// Stützen einer bestimmten gesuchten Größe.
    #[must_use]
    pub fn stuetzen_von(&self, gesucht: GroesseId) -> Option<&Stuetzen> {
        self.stuetzen.iter().find(|s| s.gesucht == gesucht)
    }

    /// Nachweise in der Reihenfolge der Frage.
    #[must_use]
    pub fn nachweise(&self) -> &[Nachweis] {
        &self.nachweise
    }

    /// Ein bestimmter Nachweis.
    #[must_use]
    pub fn nachweis(&self, block: BlockId) -> Option<&Nachweis> {
        self.nachweise.iter().find(|n| n.block == block)
    }
}

/// Absteigend nach Betrag; gleiche Beträge behalten ihre Reihenfolge (stabile Sortierung).
fn nach_betrag(a: f64, b: f64) -> Ordering {
    b.abs().total_cmp(&a.abs())
}

/// Reichweite eines Nachweises. Der äußere Fehler ist ein innerer Fehler, der innere
/// betrifft nur diesen Nachweis.
fn reichweite(
    loesung: &Loesung<'_, '_>,
    block: BlockId,
) -> Result<Result<Reichweite, NachweisFehler>, AntwortFehler> {
    let frage = loesung.ort().frage();
    let eintrag = frage.modell().block(block).ok_or(AntwortFehler::Intern)?;
    let Inhalt::Ungleichung { links, rechts } = eintrag.inhalt() else {
        return Err(AntwortFehler::Intern);
    };
    let name = || eintrag.name().to_owned();
    let nicht_auswertbar = || Ok(Err(NachweisFehler::NichtAuswertbar { block: name() }));
    let wert = |g: GroesseId| loesung.wert(g);
    let (Some(l), Some(r)) = (links.wert(&wert), rechts.wert(&wert)) else {
        return nicht_auswertbar();
    };
    if !(l.is_finite() && r.is_finite()) {
        return nicht_auswertbar();
    }
    if l <= 0.0 || r <= 0.0 {
        return Ok(Err(NachweisFehler::SeiteNichtPositiv {
            block: name(),
            links: l,
            rechts: r,
        }));
    }
    let auslastung = l / r;

    // d ln eta / d ln p für jeden Port p.
    let mut je_port: Vec<(GroesseId, f64)> = Vec::new();
    for p in eintrag.ports() {
        let x = loesung.wert(p).ok_or(AntwortFehler::Intern)?;
        let (Some(dl), Some(dr)) = (
            links.ableitung(p).wert(&wert),
            rechts.ableitung(p).wert(&wert),
        ) else {
            return nicht_auswertbar();
        };
        let d = x * (dl / l - dr / r);
        if !d.is_finite() {
            return nicht_auswertbar();
        }
        je_port.push((p, d));
    }
    // Verkettung: unbekannte Ports über ihre Exponenten, bekannte direkt.
    let ziele: HashSet<GroesseId> = frage.ziele().iter().copied().collect();
    let mut abstaende = Vec::with_capacity(frage.bekannt_im_ausschnitt().len());
    for &x in frage.bekannt_im_ausschnitt() {
        let mut summe = 0.0;
        for &(p, d) in &je_port {
            let e = if ziele.contains(&p) {
                loesung.exponent(p, x).ok_or(AntwortFehler::Intern)?
            } else if p == x {
                1.0
            } else {
                0.0
            };
            summe += d * e;
        }
        let exponent = Exponent::neu(summe);
        let faktor = match exponent.richtung {
            Richtung::Steigt | Richtung::Faellt => Some(auslastung.powf(-1.0 / summe)),
            Richtung::KeinEinfluss => None,
        };
        abstaende.push(AbstandErsterOrdnung {
            bekannt: x,
            exponent,
            faktor,
        });
    }
    Ok(Ok(Reichweite {
        links: l,
        rechts: r,
        auslastung,
        zustand: if l <= r {
            Zustand::Erfuellt
        } else {
            Zustand::Verletzt
        },
        abstaende,
    }))
}
