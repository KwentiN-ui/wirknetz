//! Band eines ganzen Verlaufs über einem Kasten (M29 Teil 3): an festen Anteilen des
//! Bereichs der kleinste und größte Wert über alle Ecken des Kastens, für die Oberfläche
//! (Unschärfe oder Bereich als Hülle um die Kurve).
//!
//! Die Anteile bleiben mit dem Bauteil verbunden: Ändert der Kasten die Länge, liest jede
//! Ecke dieselbe Stelle des Bauteils (Mitte bleibt Mitte). Gerechnet wird über die Ecken
//! der Größen, die den Verlauf berühren (eine Ableitung von Stelle oder Wert am
//! Arbeitspunkt nicht null, auch wenn eine Größe nur Stützstellen verschiebt). Bei Verläufen, die monoton von jeder Größe abhängen, ist die Hülle damit genau. Ein
//! Extrem im Inneren des Kastens findet das Band nicht; die Bänder der Kennzahlen
//! ([`crate::unschaerfe`], [`crate::bereichsfrage`]) suchen dort.

use std::fmt;

use crate::id::{GroesseId, LaufId};
use crate::kasten::Kastengroesse;
use crate::rechnen::{Belegung, Ort, RechenFehler, Vorlage};
use crate::struktur::GepruefteFrage;
use crate::zusatz::Blockkennung;

/// Höchstens so viele Ecken rechnet ein Band (2^8: acht wirkende Größen).
pub const GRENZE_BANDECKEN: usize = 256;

/// Warum es kein Band gibt.
#[derive(Debug, Clone, PartialEq)]
pub enum Verlaufsbandfehler {
    /// Die Größe ist kein Verlauf, den die Frage löst.
    KeinVerlauf,
    /// Zu viele wirkende Größen im Kasten.
    ZuVieleEcken {
        /// Zahl der Ecken.
        anzahl: usize,
    },
    /// Eine Ecke (oder der Arbeitspunkt) ist nicht rechenbar.
    NichtRechenbar {
        /// Die Werte der Ecke.
        ecke: Vec<(GroesseId, f64)>,
        /// Der Fehler.
        fehler: RechenFehler,
    },
}

impl fmt::Display for Verlaufsbandfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeinVerlauf => schreibe!(
                f,
                "die Größe ist kein Verlauf, den die Frage löst",
                "the quantity is not a field the question solves"
            ),
            Self::ZuVieleEcken { anzahl } => schreibe!(
                f,
                "das Band bräuchte {anzahl} Ecken, höchstens {GRENZE_BANDECKEN} gehen",
                "the band would need {anzahl} corners, at most {GRENZE_BANDECKEN} are possible"
            ),
            Self::NichtRechenbar { fehler, .. } => schreibe!(
                f,
                "eine Ecke des Kastens ist nicht rechenbar: {fehler}",
                "a corner of the box cannot be computed: {fehler}"
            ),
        }
    }
}

impl std::error::Error for Verlaufsbandfehler {}

/// Band eines Verlaufs über einem Kasten, an `anteil.len()` Stellen.
#[derive(Debug, Clone, PartialEq)]
pub struct Verlaufsband {
    feld: GroesseId,
    lauf: LaufId,
    anteil: Vec<f64>,
    x: Vec<f64>,
    am_wert: Vec<f64>,
    unten: Vec<f64>,
    oben: Vec<f64>,
    wirkende: Vec<GroesseId>,
    ecken: usize,
}

impl Verlaufsband {
    /// Der Verlauf.
    #[must_use]
    pub fn feld(&self) -> GroesseId {
        self.feld
    }

    /// Seine Laufgröße.
    #[must_use]
    pub fn lauf(&self) -> LaufId {
        self.lauf
    }

    /// Anteile des Bereichs, gleich verteilt von 0 bis 1.
    #[must_use]
    pub fn anteil(&self) -> &[f64] {
        &self.anteil
    }

    /// Stellen am Arbeitspunkt (Einheit der Laufgröße).
    #[must_use]
    pub fn x(&self) -> &[f64] {
        &self.x
    }

    /// Werte am Arbeitspunkt (Einheit des Verlaufs).
    #[must_use]
    pub fn am_wert(&self) -> &[f64] {
        &self.am_wert
    }

    /// Kleinster Wert je Stelle über die Ecken.
    #[must_use]
    pub fn unten(&self) -> &[f64] {
        &self.unten
    }

    /// Größter Wert je Stelle über die Ecken.
    #[must_use]
    pub fn oben(&self) -> &[f64] {
        &self.oben
    }

    /// Größen des Kastens, über deren Ecken das Band läuft: die den Verlauf berühren.
    #[must_use]
    pub fn wirkende(&self) -> &[GroesseId] {
        &self.wirkende
    }

    /// Zahl der gerechneten Ecken.
    #[must_use]
    pub fn ecken(&self) -> usize {
        self.ecken
    }
}

/// Das Band des Verlaufs `feld` über dem Kasten an `punkte` (mindestens 2) gleich
/// verteilten Anteilen seines Bereichs: am Arbeitspunkt `belegung` und an jeder Ecke der
/// wirkenden Größen gelöst (warm aus der Lösung am Arbeitspunkt).
///
/// # Errors
/// [`Verlaufsbandfehler`], wenn `feld` kein gelöster Verlauf ist, zu viele Größen wirken
/// oder eine Ecke nicht rechenbar ist (nie ein Band aus einem Teil der Ecken).
pub fn verlaufsband(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    kasten: &[Kastengroesse],
    feld: GroesseId,
    punkte: usize,
) -> Result<Verlaufsband, Verlaufsbandfehler> {
    let punkte = punkte.max(2);
    #[expect(
        clippy::cast_precision_loss,
        reason = "Punktzahl klein, exakt als f64 darstellbar"
    )]
    let anteil: Vec<f64> = (0..punkte)
        .map(|i| i as f64 / (punkte - 1) as f64)
        .collect();
    verlaufsbaender(frage, belegung, kasten, &[feld], &[], &anteil, None)?
        .verlaeufe
        .pop()
        .ok_or(Verlaufsbandfehler::KeinVerlauf)
}

/// Band eines Nachweises für alle Stellen über einem Kasten: Auslastung oder Abstand an
/// den Anteilen, am Arbeitspunkt und als Hülle über die Ecken.
#[derive(Debug, Clone, PartialEq)]
pub struct Nachweisband {
    block: Blockkennung,
    lauf: LaufId,
    abstand: bool,
    x: Vec<f64>,
    am_wert: Vec<f64>,
    unten: Vec<f64>,
    oben: Vec<f64>,
    wirkende: Vec<GroesseId>,
}

impl Nachweisband {
    /// Der Nachweis.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Seine Laufgröße.
    #[must_use]
    pub fn lauf(&self) -> LaufId {
        self.lauf
    }

    /// `true`: Werte sind Abstände `rechts − links` (SI, erfüllt ab 0); `false`:
    /// Auslastungen (erfüllt bis 1).
    #[must_use]
    pub fn abstand(&self) -> bool {
        self.abstand
    }

    /// Stellen am Arbeitspunkt (Einheit der Laufgröße).
    #[must_use]
    pub fn x(&self) -> &[f64] {
        &self.x
    }

    /// Werte am Arbeitspunkt.
    #[must_use]
    pub fn am_wert(&self) -> &[f64] {
        &self.am_wert
    }

    /// Kleinster Wert je Stelle über die Ecken.
    #[must_use]
    pub fn unten(&self) -> &[f64] {
        &self.unten
    }

    /// Größter Wert je Stelle über die Ecken.
    #[must_use]
    pub fn oben(&self) -> &[f64] {
        &self.oben
    }

    /// Größen des Kastens, die den Nachweis ändern.
    #[must_use]
    pub fn wirkende(&self) -> &[GroesseId] {
        &self.wirkende
    }
}

/// Bänder von Verläufen und Nachweisen über demselben Kasten ([`verlaufsbaender`]).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Verlaufsbaender {
    /// Je verlangtem Verlauf sein Band, in der Reihenfolge der Anfrage.
    pub verlaeufe: Vec<Verlaufsband>,
    /// Je verlangtem Nachweis für alle Stellen sein Band; Nachweise über Kennzahlen
    /// (`f <= L/300`) fehlen.
    pub nachweise: Vec<Nachweisband>,
}

/// Wirkende Größen des Kastens aus Ableitungen `(bekannt, Ableitungen)`; ohne Ableitungen
/// alle.
fn wirkende_aus<'a>(
    kasten: &[Kastengroesse],
    ableitungen: Option<impl Iterator<Item = (GroesseId, &'a [f64], &'a [f64])> + Clone>,
) -> Vec<GroesseId> {
    let alle = kasten.iter().map(Kastengroesse::groesse);
    match ableitungen {
        Some(a) => alle
            .filter(|&g| {
                a.clone()
                    .any(|(b, dx, dw)| b == g && dx.iter().chain(dw).any(|d| *d != 0.0))
            })
            .collect(),
        None => alle.collect(),
    }
}

/// Die Bänder mehrerer Verläufe und Nachweise über demselben Kasten an den Anteilen
/// `anteil` (aus `0..=1`, aufsteigend) des Bereichs ihrer Laufgröße: jede Ecke wird nur
/// einmal gelöst und liefert alle. Gerechnet wird über die Ecken der Größen, die einen von
/// ihnen berühren; `wirkende` nennt je Band die, die es berühren (die übrigen Ecken ändern
/// es nicht). `vorlage` startet den Arbeitspunkt warm (Lösung derselben Frage).
///
/// # Errors
/// Wie [`verlaufsband`]; [`Verlaufsbandfehler::KeinVerlauf`], wenn einer der Verläufe
/// nicht gelöst ist oder `anteil` leer ist.
pub fn verlaufsbaender(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    kasten: &[Kastengroesse],
    felder: &[GroesseId],
    nachweise: &[Blockkennung],
    anteil: &[f64],
    vorlage: Option<&Vorlage>,
) -> Result<Verlaufsbaender, Verlaufsbandfehler> {
    if anteil.is_empty() {
        return Err(Verlaufsbandfehler::KeinVerlauf);
    }
    let nicht_rechenbar = |ecke: Vec<(GroesseId, f64)>| {
        move |fehler: RechenFehler| Verlaufsbandfehler::NichtRechenbar { ecke, fehler }
    };
    let loesung = Ort::neu(frage, belegung)
        .map(|o| match vorlage {
            Some(v) => o.mit_vorlage(v),
            None => o,
        })
        .and_then(Ort::loese)
        .map_err(nicht_rechenbar(Vec::new()))?;
    let mut aus = Verlaufsbaender::default();
    for &feld in felder {
        let lauf = loesung
            .verlauf(feld)
            .ok_or(Verlaufsbandfehler::KeinVerlauf)?
            .lauf();
        let (x, am_wert) = loesung
            .verlauf_an_anteilen(feld, anteil)
            .ok_or(Verlaufsbandfehler::KeinVerlauf)?;
        let ableitungen = loesung.verlauf_ableitungen(feld);
        let wirkende = wirkende_aus(
            kasten,
            ableitungen
                .as_ref()
                .map(|v| v.iter().map(|a| (a.bekannt(), a.dx(), a.dwerte()))),
        );
        aus.verlaeufe.push(Verlaufsband {
            feld,
            lauf,
            anteil: anteil.to_vec(),
            x,
            unten: am_wert.clone(),
            oben: am_wert.clone(),
            am_wert,
            wirkende,
            ecken: 0,
        });
    }
    for &block in nachweise {
        let Some(n) = loesung.nachweis_an_anteilen(block, anteil) else {
            continue;
        };
        let ableitungen = loesung.nachweis_ableitungen(block);
        let wirkende = wirkende_aus(
            kasten,
            ableitungen
                .as_ref()
                .map(|v| v.iter().map(|a| (a.bekannt(), a.dx(), a.dwerte()))),
        );
        aus.nachweise.push(Nachweisband {
            block,
            lauf: n.lauf,
            abstand: n.abstand,
            x: n.x,
            unten: n.werte.clone(),
            oben: n.werte.clone(),
            am_wert: n.werte,
            wirkende,
        });
    }
    // Die Ecken laufen über alle Größen, die irgendeines der Bänder berühren.
    let wirkende: Vec<&Kastengroesse> = kasten
        .iter()
        .filter(|k| {
            let g = k.groesse();
            aus.verlaeufe.iter().any(|b| b.wirkende.contains(&g))
                || aus.nachweise.iter().any(|b| b.wirkende.contains(&g))
        })
        .collect();
    let zahl = |n: usize| u32::try_from(n).ok().and_then(|n| 1_usize.checked_shl(n));
    let ecken = zahl(wirkende.len())
        .filter(|&n| n <= GRENZE_BANDECKEN)
        .ok_or(Verlaufsbandfehler::ZuVieleEcken {
            anzahl: zahl(wirkende.len()).unwrap_or(usize::MAX),
        })?;
    huelle_ueber_ecken(
        frage,
        belegung,
        &wirkende,
        ecken,
        anteil,
        &loesung.vorlage(),
        &mut aus,
    )?;
    // Je Verlauf zählen die Ecken seiner eigenen wirkenden Größen.
    for band in &mut aus.verlaeufe {
        band.ecken = zahl(band.wirkende.len()).unwrap_or(usize::MAX);
    }
    Ok(aus)
}

/// Rechnet jede Ecke der `wirkende`n Größen (warm aus `vorlage`, ohne Einfluss) und
/// erweitert die Hüllen aller Bänder in `aus`.
fn huelle_ueber_ecken(
    frage: &GepruefteFrage<'_>,
    belegung: &Belegung,
    wirkende: &[&Kastengroesse],
    ecken: usize,
    anteil: &[f64],
    vorlage: &Vorlage,
    aus: &mut Verlaufsbaender,
) -> Result<(), Verlaufsbandfehler> {
    let huelle = |werte: &[f64], unten: &mut [f64], oben: &mut [f64]| {
        for ((w, u), o) in werte.iter().zip(unten).zip(oben) {
            *u = u.min(*w);
            *o = o.max(*w);
        }
    };
    for maske in 0..ecken {
        let ecke: Vec<(GroesseId, f64)> = wirkende
            .iter()
            .enumerate()
            .map(|(j, k)| {
                let wert = if maske >> j & 1 == 1 {
                    k.bis()
                } else {
                    k.von()
                };
                (k.groesse(), wert)
            })
            .collect();
        let mut b = belegung.clone();
        for &(g, w) in &ecke {
            b.setze(g, w);
        }
        let an_ecke = Ort::neu(frage, &b)
            .map(|o| o.mit_vorlage(vorlage).ohne_einfluss())
            .and_then(Ort::loese)
            .map_err(|fehler| Verlaufsbandfehler::NichtRechenbar {
                ecke: ecke.clone(),
                fehler,
            })?;
        for band in &mut aus.verlaeufe {
            let werte = an_ecke
                .verlauf_an_anteilen(band.feld, anteil)
                .ok_or(Verlaufsbandfehler::KeinVerlauf)?
                .1;
            huelle(&werte, &mut band.unten, &mut band.oben);
        }
        for band in &mut aus.nachweise {
            let werte = an_ecke
                .nachweis_an_anteilen(band.block, anteil)
                .ok_or(Verlaufsbandfehler::KeinVerlauf)?
                .werte;
            huelle(&werte, &mut band.unten, &mut band.oben);
        }
    }
    Ok(())
}
