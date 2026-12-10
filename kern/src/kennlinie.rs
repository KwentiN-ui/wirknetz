//! Kennlinien: ein Zusammenhang `y(x)` aus Stützpunkten, linear verbunden.
//!
//! In der Modelldatei:
//! ```text
//! curve Feder: F over s
//!   0:    0
//!   0.01: 120
//!   0.02: 300
//! ```
//! Ein Block über `y` und `x`, ungerichtet wie jede Gleichung: Er bestimmt `y` aus `x` oder
//! `x` aus `y`. Die Stellen steigen streng, mindestens zwei Stützpunkte. Außerhalb der
//! Stellen hat die Kennlinie keinen Wert; sie wird nicht fortgesetzt. Ein Segment ist das
//! Stück zwischen zwei benachbarten Stützpunkten; gesucht wird es durch Halbieren, also
//! logarithmisch in der Zahl der Punkte. An einer Stützstelle gilt das Segment darüber,
//! an der letzten das letzte. Ist die Kennlinie nicht monoton, kann `x` aus `y` mehrere
//! Lösungen haben; der Löser liefert die vom Start aus gefundene.

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use crate::id::{Ebene, GroesseId, Modellebene};

/// Eine Kennlinie `y(x)` aus Stützpunkten. Die Stützpunkte sind geteilt, eine Kopie kostet
/// nichts.
#[derive(Debug, Clone, PartialEq)]
pub struct Kennlinie<E: Ebene = Modellebene> {
    y: GroesseId<E>,
    x: GroesseId<E>,
    stellen: Arc<[f64]>,
    werte: Arc<[f64]>,
    /// Kleinster und größter Stützwert.
    wertebereich: (f64, f64),
}

/// Warum Stützpunkte keine Kennlinie ergeben.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KennlinieFehler {
    /// Weniger als zwei Stützpunkte.
    ZuWenigPunkte {
        /// Zahl der Punkte.
        anzahl: usize,
    },
    /// Eine Stelle ist nicht größer als die davor; die Nummer zählt ab 0.
    NichtSteigend {
        /// Nummer des Punkts.
        punkt: usize,
        /// Seine Stelle.
        stelle: f64,
        /// Die Stelle davor.
        vorher: f64,
    },
    /// Eine Stelle oder ein Wert ist nicht endlich; die Nummer zählt ab 0.
    NichtEndlich {
        /// Nummer des Punkts.
        punkt: usize,
    },
}

impl fmt::Display for KennlinieFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZuWenigPunkte { anzahl } => schreibe!(
                f,
                "eine Kennlinie braucht mindestens zwei Stützpunkte, hier {anzahl}",
                "a curve needs at least two points, here {anzahl}"
            ),
            Self::NichtSteigend {
                punkt,
                stelle,
                vorher,
            } => schreibe!(
                f,
                "Stützpunkt {}: Stelle {stelle} ist nicht größer als {vorher} davor, die Stellen müssen steigen",
                "point {}: position {stelle} is not greater than {vorher} before it, the positions must increase",
                punkt + 1
            ),
            Self::NichtEndlich { punkt } => {
                schreibe!(
                    f,
                    "Stützpunkt {}: Zahl ist nicht endlich",
                    "point {}: number is not finite",
                    punkt + 1
                )
            }
        }
    }
}

impl Error for KennlinieFehler {}

impl<E: Ebene> Kennlinie<E> {
    /// Kennlinie `y(x)` aus Stützpunkten `(x, y)`.
    ///
    /// # Errors
    /// [`KennlinieFehler`] bei weniger als zwei Punkten, nicht streng steigenden Stellen
    /// oder nicht endlichen Zahlen.
    pub fn neu(
        y: GroesseId<E>,
        x: GroesseId<E>,
        punkte: &[(f64, f64)],
    ) -> Result<Self, KennlinieFehler> {
        if punkte.len() < 2 {
            return Err(KennlinieFehler::ZuWenigPunkte {
                anzahl: punkte.len(),
            });
        }
        let mut vorher: Option<f64> = None;
        for (punkt, &(stelle, wert)) in punkte.iter().enumerate() {
            if !(stelle.is_finite() && wert.is_finite()) {
                return Err(KennlinieFehler::NichtEndlich { punkt });
            }
            if let Some(vorher) = vorher
                && stelle <= vorher
            {
                return Err(KennlinieFehler::NichtSteigend {
                    punkt,
                    stelle,
                    vorher,
                });
            }
            vorher = Some(stelle);
        }
        let wertebereich = punkte
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                (a.min(p.1), b.max(p.1))
            });
        Ok(Self {
            y,
            x,
            stellen: punkte.iter().map(|p| p.0).collect(),
            werte: punkte.iter().map(|p| p.1).collect(),
            wertebereich,
        })
    }

    /// Die Größe, die die Kennlinie angibt.
    #[must_use]
    pub fn y(&self) -> GroesseId<E> {
        self.y
    }

    /// Die Größe, über der die Kennlinie steht.
    #[must_use]
    pub fn x(&self) -> GroesseId<E> {
        self.x
    }

    /// Stellen der Stützpunkte, streng steigend.
    #[must_use]
    pub fn stellen(&self) -> &[f64] {
        &self.stellen
    }

    /// Werte der Stützpunkte.
    #[must_use]
    pub fn werte(&self) -> &[f64] {
        &self.werte
    }

    /// Erste und letzte Stelle.
    #[must_use]
    pub fn bereich(&self) -> (f64, f64) {
        (
            self.stellen.first().copied().unwrap_or(f64::NAN),
            self.stellen.last().copied().unwrap_or(f64::NAN),
        )
    }

    /// Kleinster und größter Stützwert.
    #[must_use]
    pub fn wertebereich(&self) -> (f64, f64) {
        self.wertebereich
    }

    /// Zahl der Segmente, eins weniger als Stützpunkte.
    #[must_use]
    pub fn segmente(&self) -> usize {
        self.stellen.len().saturating_sub(1)
    }

    /// Nummer des Segments an der Stelle `x`, ab 0; `None` außerhalb der Stellen oder für
    /// `NaN`. Logarithmisch in der Zahl der Punkte.
    #[must_use]
    pub fn segment(&self, x: f64) -> Option<usize> {
        let (erste, letzte) = self.bereich();
        if !(erste <= x && x <= letzte) {
            return None;
        }
        // Zahl der Stellen <= x, mindestens 1; das Segment beginnt an der letzten davon.
        let bis = self.stellen.partition_point(|&s| s <= x);
        Some(bis.saturating_sub(1).min(self.segmente().saturating_sub(1)))
    }

    /// Die Stützpunkte `(x, y)` an beiden Enden eines Segments.
    #[must_use]
    pub fn enden(&self, segment: usize) -> Option<((f64, f64), (f64, f64))> {
        let x0 = *self.stellen.get(segment)?;
        let x1 = *self.stellen.get(segment + 1)?;
        let y0 = *self.werte.get(segment)?;
        let y1 = *self.werte.get(segment + 1)?;
        Some(((x0, y0), (x1, y1)))
    }

    /// Steigung `dy/dx` eines Segments.
    #[must_use]
    pub fn steigung(&self, segment: usize) -> Option<f64> {
        let ((x0, y0), (x1, y1)) = self.enden(segment)?;
        Some((y1 - y0) / (x1 - x0))
    }

    /// Wert `y(x)`; `None` außerhalb der Stellen.
    #[must_use]
    pub fn wert(&self, x: f64) -> Option<f64> {
        let segment = self.segment(x)?;
        let ((x0, y0), _) = self.enden(segment)?;
        Some(y0 + self.steigung(segment)? * (x - x0))
    }

    /// Dieselbe Kennlinie mit Stellen und Werten in anderen Einheiten (beim Gleichsetzen in
    /// einem Teil). Die Faktoren sind positiv, die Stellen steigen weiter.
    #[must_use]
    pub(crate) fn umgerechnet(
        &self,
        x: crate::einheit::Umrechnung,
        y: crate::einheit::Umrechnung,
    ) -> Self {
        let (unten, oben) = self.wertebereich;
        Self {
            y: self.y,
            x: self.x,
            stellen: self.stellen.iter().map(|s| x.wert(*s)).collect(),
            werte: self.werte.iter().map(|w| y.wert(*w)).collect(),
            wertebereich: (y.wert(unten), y.wert(oben)),
        }
    }

    /// Dieselbe Kennlinie mit umbenannten Größen.
    pub(crate) fn umbenannt<F: Ebene>(
        &self,
        neu: &dyn Fn(GroesseId<E>) -> Option<GroesseId<F>>,
    ) -> Option<Kennlinie<F>> {
        Some(Kennlinie {
            y: neu(self.y)?,
            x: neu(self.x)?,
            stellen: Arc::clone(&self.stellen),
            werte: Arc::clone(&self.werte),
            wertebereich: self.wertebereich,
        })
    }
}

/// Welches Segment einer Kennlinie am Ort gilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Segmentwahl {
    /// Die Kennlinie.
    pub block: crate::zusatz::Blockkennung,
    /// Nummer des Segments, ab 0.
    pub segment: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Kennung as _;

    fn feder() -> Kennlinie {
        Kennlinie::neu(
            GroesseId::aus_nummer(0).unwrap(),
            GroesseId::aus_nummer(1).unwrap(),
            &[(0.0, 0.0), (0.01, 120.0), (0.02, 300.0)],
        )
        .unwrap()
    }

    #[test]
    fn segmente_und_werte() {
        let k = feder();
        assert_eq!(k.segment(-0.001), None);
        assert_eq!(k.segment(0.0), Some(0));
        assert_eq!(k.segment(0.01), Some(1));
        assert_eq!(k.segment(0.02), Some(1));
        assert_eq!(k.segment(0.0201), None);
        assert_eq!(k.segment(f64::NAN), None);
        assert!((k.wert(0.015).unwrap() - 210.0).abs() < 1e-9);
        assert!((k.steigung(1).unwrap() - 18_000.0).abs() < 1e-6);
    }

    #[test]
    fn fehler() {
        let (y, x): (GroesseId, GroesseId) = (
            GroesseId::aus_nummer(0).unwrap(),
            GroesseId::aus_nummer(1).unwrap(),
        );
        assert_eq!(
            Kennlinie::neu(y, x, &[(0.0, 1.0)]),
            Err(KennlinieFehler::ZuWenigPunkte { anzahl: 1 })
        );
        assert!(matches!(
            Kennlinie::neu(y, x, &[(0.0, 1.0), (0.0, 2.0)]),
            Err(KennlinieFehler::NichtSteigend { punkt: 1, .. })
        ));
    }
}
