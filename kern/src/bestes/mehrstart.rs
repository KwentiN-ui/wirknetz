//! Suche von mehreren Starts aus: ein festes Raster im Suchbereich der optimierten Größen,
//! dazu der Arbeitspunkt, wenn er Werte für sie hat. Von jedem Start aus läuft eine
//! gewöhnliche [`Suche`]; das Ergebnis ist das beste über alle Starts.
//!
//! Das Raster liegt im Maß der Wertart (logarithmisch für positive Größen) auf den Mitten
//! gleich breiter Zellen, nie auf einem Rand. Je Größe gibt es so viele Punkte, dass höchstens
//! [`GRENZE_STARTS`] Starts entstehen, höchstens [`PUNKTE_JE_GROESSE`]; reicht das nicht für
//! zwei Punkte je Größe, nimmt die Suche die ersten [`GRENZE_STARTS`] Punkte einer
//! Halton-Folge. Alles ist deterministisch.

use super::{Bestes, BestesFehler, BestesFrage, Gefunden, Suche, Suchstand, Verletzt, suchgrenzen};
use crate::id::GroesseId;
use crate::rechnen::Mass;

/// Höchstzahl der Starts aus dem Raster (ohne den Arbeitspunkt).
pub const GRENZE_STARTS: usize = 64;
/// Höchstzahl der Rasterpunkte je optimierter Größe.
pub const PUNKTE_JE_GROESSE: usize = 5;
/// Zwei zulässige Ergebnisse sind verschieden, wenn ihr Ziel relativ weiter auseinander
/// liegt ...
const GLEICH_RELATIV: f64 = 1e-6;
/// ... oder ihr Ort im Maß der Wertart (größte Komponente).
const GLEICH_ORT: f64 = 1e-4;
/// Höchstzahl der verschiedenen Ergebnisse, die das Ergebnis aufzählt.
pub const GRENZE_ERGEBNISSE: usize = 8;

/// Woher ein Start stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Startart {
    /// Der Arbeitspunkt der Frage.
    Arbeitspunkt,
    /// Ein Punkt des Rasters, ab 0.
    Raster(usize),
}

/// Was ein einzelner Start ergab.
#[derive(Debug, Clone, PartialEq)]
pub enum Startausgang {
    /// Die Suche lief und endete so.
    Ergebnis(Bestes),
    /// Der Start war nicht lösbar oder ein Nachweis dort nicht auswertbar; übersprungen.
    Uebersprungen(BestesFehler),
}

/// Ein Ort, an dem eine oder mehrere Suchen zulässig endeten.
#[derive(Debug, Clone, PartialEq)]
pub struct Tal {
    /// Der Ort.
    pub ort: super::Suchort,
    /// Zahl der Starts, die hier endeten.
    pub starts: usize,
}

/// Ob ein Zielwert an einem Ort oder an mehreren erreicht wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Eindeutigkeit {
    /// An einem Ort (alle Starts mit diesem Ziel endeten dort).
    Eindeutig,
    /// An mehreren Orten: Die optimierten Größen sind dort nicht eindeutig bestimmt, etwa
    /// weil zwei nur als Produkt eingehen.
    MehrereOrte {
        /// Zahl der Orte, auch der nicht aufgezählten.
        orte: usize,
    },
}

/// Ein Zielwert, an dem Suchen zulässig endeten, mit seinen Orten.
#[derive(Debug, Clone, PartialEq)]
pub struct Zielwert {
    /// Das Ziel (der Wert des ersten Starts, der hier endete).
    pub ziel: f64,
    /// Die Orte, höchstens [`GRENZE_ERGEBNISSE`], in der Reihenfolge der Starts.
    pub orte: Vec<Tal>,
    /// Zahl der Starts mit diesem Ziel.
    pub starts: usize,
    /// Ein Ort oder mehrere.
    pub eindeutigkeit: Eindeutigkeit,
}

/// Ergebnis der Suche von mehreren Starts aus.
#[derive(Debug, Clone, PartialEq)]
pub struct Mehrergebnis {
    /// Das beste Ergebnis: das beste zulässige Ziel über alle Starts, sonst der Ort kleinster
    /// Verletzung. Liegt das beste Ziel an mehreren Orten, der dem Arbeitspunkt nächste (im
    /// Maß der Wertart), ohne Arbeitspunkt der des frühesten Starts.
    pub bestes: Bestes,
    /// Der Start, von dem aus es gefunden wurde.
    pub von: Startart,
    /// Je Start, in der Reihenfolge von [`Mehrstart::starts`], was er ergab; fehlt hinten,
    /// was nach einem Abbruch nicht mehr lief.
    pub ausgaenge: Vec<(Startart, Startausgang)>,
    /// Zahl der Starts insgesamt, auch der nicht gelaufenen.
    pub starts: usize,
    /// Die verschiedenen zulässigen Zielwerte ([`GLEICH_RELATIV`]), das beste zuerst,
    /// höchstens [`GRENZE_ERGEBNISSE`], je mit den Orten, an denen sie erreicht wurden
    /// (verschieden ab [`GLEICH_ORT`] im Maß der Wertart). Mehr als einer heißt: mehrere
    /// lokale Optima.
    pub ergebnisse: Vec<Zielwert>,
    /// Zahl der verschiedenen zulässigen Zielwerte, auch der nicht aufgezählten.
    pub verschiedene: usize,
    /// Die Werte am Arbeitspunkt, wenn er ein Start war: Ort vor der Suche und dort verletzte
    /// Nachweise.
    pub arbeitspunkt: Option<(super::Suchort, Vec<Verletzt>)>,
}

impl Mehrergebnis {
    /// Zahl der Starts, die liefen (nicht übersprungen).
    #[must_use]
    pub fn gelaufen(&self) -> usize {
        self.ausgaenge
            .iter()
            .filter(|(_, a)| matches!(a, Startausgang::Ergebnis(_)))
            .count()
    }

    /// Zahl der Starts mit zulässigem Ergebnis.
    #[must_use]
    pub fn zulaessig(&self) -> usize {
        self.ausgaenge
            .iter()
            .filter(|(_, a)| match a {
                Startausgang::Ergebnis(b) => b.ort().zulaessig(),
                Startausgang::Uebersprungen(_) => false,
            })
            .count()
    }
}

/// Zwischenstand oder Ende der Suche von mehreren Starts aus.
#[derive(Debug, Clone, PartialEq)]
pub enum Mehrstand {
    /// Es läuft der Start mit dieser Nummer (ab 0) von so vielen.
    Laeuft {
        /// Nummer des laufenden Starts.
        start: usize,
        /// Zahl der Starts.
        starts: usize,
    },
    /// Alle Starts sind gelaufen.
    Fertig(Box<Result<Mehrergebnis, BestesFehler>>),
}

/// Suche von mehreren Starts aus, Schritt für Schritt getrieben wie [`Suche`].
#[derive(Debug, Clone)]
pub struct Mehrstart<'f, 'm> {
    frage: BestesFrage<'f, 'm>,
    masse: Vec<Mass>,
    starts: Vec<(Startart, Vec<(GroesseId, f64)>)>,
    naechster: usize,
    laufend: Option<(Startart, Suche<'f, 'm>)>,
    ausgaenge: Vec<(Startart, Startausgang)>,
    arbeitspunkt: Option<(super::Suchort, Vec<Verletzt>)>,
    ende: Option<Result<Mehrergebnis, BestesFehler>>,
}

impl<'f, 'm> Mehrstart<'f, 'm> {
    /// Legt die Starts an: den Arbeitspunkt, wenn er alle optimierten Größen belegt, dann das
    /// Raster.
    ///
    /// # Errors
    /// Wie beim Bau der Frage, wenn eine optimierte Größe keinen Bereich hat (nur bei einer
    /// Frage, die das nicht schon geprüft hat).
    pub fn neu(frage: &BestesFrage<'f, 'm>) -> Result<Self, BestesFehler> {
        let mut starts = Vec::new();
        let ap: Option<Vec<(GroesseId, f64)>> = frage
            .frei
            .iter()
            .map(|&g| frage.arbeitspunkt.wert(g).map(|x| (g, x)))
            .collect();
        if let Some(ap) = ap {
            starts.push((Startart::Arbeitspunkt, ap));
        }
        let (raster, masse) = raster(frage)?;
        starts.extend(
            raster
                .into_iter()
                .enumerate()
                .map(|(i, p)| (Startart::Raster(i), p)),
        );
        Ok(Self {
            frage: frage.clone(),
            masse,
            starts,
            naechster: 0,
            laufend: None,
            ausgaenge: Vec::new(),
            arbeitspunkt: None,
            ende: None,
        })
    }

    /// Die Starts mit den Werten der optimierten Größen.
    #[must_use]
    pub fn starts(&self) -> &[(Startart, Vec<(GroesseId, f64)>)] {
        &self.starts
    }

    /// Treibt alle Starts bis zum Ende.
    ///
    /// # Errors
    /// [`BestesFehler::KeinStartLoesbar`], wenn kein Start lief.
    pub fn loese(mut self) -> Result<Mehrergebnis, BestesFehler> {
        loop {
            if let Mehrstand::Fertig(e) = self.schritt() {
                return *e;
            }
        }
    }

    /// Ein Schritt: beginnt den nächsten Start oder treibt den laufenden um einen Schritt.
    pub fn schritt(&mut self) -> Mehrstand {
        if let Some(e) = &self.ende {
            return Mehrstand::Fertig(Box::new(e.clone()));
        }
        let starts = self.starts.len();
        if let Some((art, suche)) = &mut self.laufend {
            let art = *art;
            if let Suchstand::Fertig(b) = suche.schritt() {
                self.ausgaenge.push((art, Startausgang::Ergebnis(b)));
                self.laufend = None;
            }
            return Mehrstand::Laeuft {
                start: self.naechster.saturating_sub(1),
                starts,
            };
        }
        let Some((art, werte)) = self.starts.get(self.naechster).cloned() else {
            let ausgaenge = std::mem::take(&mut self.ausgaenge);
            let arbeitspunkt = self.arbeitspunkt.take();
            let ende = self.auswerten(ausgaenge, arbeitspunkt);
            self.ende = Some(ende.clone());
            return Mehrstand::Fertig(Box::new(ende));
        };
        self.naechster += 1;
        let mut frage = self.frage.clone();
        for &(g, x) in &werte {
            frage.arbeitspunkt.setze(g, x);
        }
        match Suche::neu(&frage) {
            Ok(suche) => {
                if art == Startart::Arbeitspunkt {
                    self.arbeitspunkt = Some((suche.bester(), suche.start_verletzt().to_vec()));
                }
                self.laufend = Some((art, suche));
            }
            Err(e) => self.ausgaenge.push((art, Startausgang::Uebersprungen(e))),
        }
        Mehrstand::Laeuft {
            start: self.naechster - 1,
            starts,
        }
    }

    /// Bricht ab: Der laufende Start zählt mit seinem besten Stand als
    /// [`Bestes::Schrittgrenze`], nicht begonnene Starts fehlen. Lief noch keiner, wird
    /// vorher der erste lösbare begonnen (eine Lösung je Start), damit es einen Stand gibt.
    ///
    /// # Errors
    /// [`BestesFehler::KeinStartLoesbar`], wenn kein Start lösbar ist.
    pub fn abbrechen(mut self) -> Result<Mehrergebnis, BestesFehler> {
        while self.laufend.is_none()
            && self.ende.is_none()
            && !self
                .ausgaenge
                .iter()
                .any(|(_, a)| matches!(a, Startausgang::Ergebnis(_)))
        {
            self.schritt();
        }
        if let Some(e) = self.ende {
            return e;
        }
        if let Some((art, suche)) = self.laufend.take() {
            let b = Bestes::Schrittgrenze(Gefunden {
                ort: suche.bester(),
                ziel_vorher: suche.ziel_vorher,
                schritte: suche.schritte,
                loesungen: suche.loesungen,
                bindend: Vec::new(),
            });
            self.ausgaenge.push((art, Startausgang::Ergebnis(b)));
        }
        let ausgaenge = std::mem::take(&mut self.ausgaenge);
        let arbeitspunkt = self.arbeitspunkt.take();
        self.auswerten(ausgaenge, arbeitspunkt)
    }

    /// Das beste Ergebnis der bisher fertigen Starts; `None`, solange keiner fertig ist.
    #[must_use]
    pub fn bester(&self) -> Option<(Startart, &Bestes)> {
        let mut bester: Option<(Startart, &Bestes, (bool, f64))> = None;
        for (art, a) in &self.ausgaenge {
            let Startausgang::Ergebnis(b) = a else {
                continue;
            };
            let w = self.wertung(b);
            if bester.as_ref().is_none_or(|(_, _, alt)| besser(w, *alt)) {
                bester = Some((*art, b, w));
            }
        }
        bester.map(|(a, b, _)| (a, b))
    }

    /// Zulässig zuerst, dann das Ziel in Richtung, sonst die Verletzung; kleiner ist besser.
    fn wertung(&self, b: &Bestes) -> (bool, f64) {
        let ort = b.ort();
        if ort.zulaessig() {
            (true, self.frage.ziel.richtung.vorzeichen() * ort.ziel())
        } else {
            (false, ort.groesste_verletzung())
        }
    }

    /// Größter Abstand zweier Orte im Maß der Wertart.
    fn abstand(&self, a: &super::Suchort, b: &super::Suchort) -> f64 {
        a.frei()
            .iter()
            .zip(b.frei())
            .zip(&self.masse)
            .map(|((&(_, x), &(_, y)), m)| (m.u(x) - m.u(y)).abs())
            .fold(0.0, f64::max)
    }

    /// Wählt das beste Ergebnis und sammelt die verschiedenen.
    fn auswerten(
        &self,
        ausgaenge: Vec<(Startart, Startausgang)>,
        arbeitspunkt: Option<(super::Suchort, Vec<Verletzt>)>,
    ) -> Result<Mehrergebnis, BestesFehler> {
        let starts = self.starts.len();
        let richtung = self.frage.ziel.richtung.vorzeichen();
        // Zulässige Enden je Zielwert, je Ort mit der Zahl der Starts.
        let mut werte: Vec<Zielwert> = Vec::new();
        let mut unzulaessig: Option<(Startart, &Bestes, f64)> = None;
        for (art, a) in &ausgaenge {
            let Startausgang::Ergebnis(b) = a else {
                continue;
            };
            let ort = b.ort();
            if !ort.zulaessig() {
                let v = ort.groesste_verletzung();
                if unzulaessig.as_ref().is_none_or(|(_, _, alt)| v < *alt) {
                    unzulaessig = Some((*art, b, v));
                }
                continue;
            }
            let Some(w) = werte.iter_mut().find(|w| gleich(w.ziel, ort.ziel())) else {
                werte.push(Zielwert {
                    ziel: ort.ziel(),
                    orte: vec![Tal {
                        ort: ort.clone(),
                        starts: 1,
                    }],
                    starts: 1,
                    eindeutigkeit: Eindeutigkeit::Eindeutig,
                });
                continue;
            };
            w.starts += 1;
            match w
                .orte
                .iter_mut()
                .find(|t| self.abstand(&t.ort, ort) <= GLEICH_ORT)
            {
                Some(t) => t.starts += 1,
                None => w.orte.push(Tal {
                    ort: ort.clone(),
                    starts: 1,
                }),
            }
        }
        for w in &mut werte {
            if w.orte.len() > 1 {
                w.eindeutigkeit = Eindeutigkeit::MehrereOrte { orte: w.orte.len() };
            }
            w.orte.truncate(GRENZE_ERGEBNISSE);
        }
        // Stabil sortiert: bei gleichem Ziel der frühere Start zuerst.
        werte.sort_by(|a, b| (richtung * a.ziel).total_cmp(&(richtung * b.ziel)));
        let verschiedene = werte.len();
        // Das beste Ziel; liegt es an mehreren Orten, der dem Arbeitspunkt nächste (ohne
        // Arbeitspunkt der früheste Start), damit der Vorschlag nicht springt.
        let ap = self
            .starts
            .first()
            .filter(|(art, _)| *art == Startart::Arbeitspunkt)
            .map(|(_, w)| w.as_slice());
        let sieger = match werte.first() {
            Some(bestes) => {
                let mut sieger: Option<(Startart, &Bestes, f64)> = None;
                for (art, a) in &ausgaenge {
                    let Startausgang::Ergebnis(b) = a else {
                        continue;
                    };
                    let ort = b.ort();
                    if !ort.zulaessig() || !gleich(ort.ziel(), bestes.ziel) {
                        continue;
                    }
                    let d = ap.map_or(0.0, |ap| self.abstand_zu(ort, ap));
                    if sieger.as_ref().is_none_or(|(_, _, alt)| d < *alt) {
                        sieger = Some((*art, b, d));
                    }
                }
                sieger
            }
            None => unzulaessig,
        };
        werte.truncate(GRENZE_ERGEBNISSE);
        let Some((von, gewinner, _)) = sieger else {
            let erster = ausgaenge
                .into_iter()
                .find_map(|(_, a)| match a {
                    Startausgang::Uebersprungen(e) => Some(e),
                    Startausgang::Ergebnis(_) => None,
                })
                .unwrap_or(BestesFehler::intern());
            return Err(BestesFehler::KeinStartLoesbar {
                starts,
                erster: Box::new(erster),
            });
        };
        Ok(Mehrergebnis {
            bestes: gewinner.clone(),
            von,
            ausgaenge,
            starts,
            ergebnisse: werte,
            verschiedene,
            arbeitspunkt,
        })
    }

    /// Größter Abstand eines Orts zu Werten der optimierten Größen im Maß der Wertart.
    fn abstand_zu(&self, a: &super::Suchort, werte: &[(GroesseId, f64)]) -> f64 {
        a.frei()
            .iter()
            .zip(werte)
            .zip(&self.masse)
            .map(|((&(_, x), &(_, y)), m)| (m.u(x) - m.u(y)).abs())
            .fold(0.0, f64::max)
    }
}

/// `true`, wenn Wertung `a` echt besser ist als `b`.
fn besser(a: (bool, f64), b: (bool, f64)) -> bool {
    (a.0 && !b.0) || (a.0 == b.0 && a.1 < b.1)
}

fn gleich(a: f64, b: f64) -> bool {
    (a - b).abs() <= GLEICH_RELATIV * a.abs().max(b.abs())
}

/// Punkte je Größe für `d` Größen: das größte `n` mit `n^d <= GRENZE_STARTS`, höchstens
/// [`PUNKTE_JE_GROESSE`].
fn punkte_je_groesse(d: usize) -> usize {
    let mut n = 1;
    while n < PUNKTE_JE_GROESSE
        && u32::try_from(d)
            .ok()
            .and_then(|d| (n + 1).checked_pow(d))
            .is_some_and(|p| p <= GRENZE_STARTS)
    {
        n += 1;
    }
    n
}

/// Radikalinverse von `k` zur Basis `basis` (Halton).
fn radikalinverse(mut k: usize, basis: usize) -> f64 {
    let mut f = 1.0;
    let mut r = 0.0;
    #[expect(clippy::cast_precision_loss, reason = "kleine ganze Zahlen")]
    let b = basis as f64;
    while k > 0 {
        f /= b;
        #[expect(clippy::cast_precision_loss, reason = "kleine ganze Zahlen")]
        let ziffer = (k % basis) as f64;
        r += f * ziffer;
        k /= basis;
    }
    r
}

/// Die ersten `n` Primzahlen.
fn primzahlen(n: usize) -> Vec<usize> {
    let mut p = Vec::with_capacity(n);
    let mut k = 2;
    while p.len() < n {
        if p.iter().all(|q| k % q != 0) {
            p.push(k);
        }
        k += 1;
    }
    p
}

/// Rasterpunkte in `(0, 1)^d`.
pub(crate) fn einheitsraster(d: usize) -> Vec<Vec<f64>> {
    raster_mit(d, punkte_je_groesse(d))
}

/// Dichteres Raster für kleine Teile der Suche nach weiteren Lösungen: Das Budget von
/// [`GRENZE_STARTS`] Punkten wird ausgeschöpft (eine Größe 32 Punkte, zwei 8 je Achse, drei
/// 4 je Achse, darüber Halton).
pub(crate) fn einheitsraster_dicht(d: usize) -> Vec<Vec<f64>> {
    let n = match d {
        1 => GRENZE_STARTS / 2,
        2 => 8,
        3 => 4,
        _ => 1,
    };
    raster_mit(d, n)
}

/// Raster mit `n` Punkten je Achse auf den Mitten gleich breiter Zellen; mit `n < 2` die
/// ersten [`GRENZE_STARTS`] Punkte einer Halton-Folge.
fn raster_mit(d: usize, n: usize) -> Vec<Vec<f64>> {
    if n < 2 {
        let basen = primzahlen(d);
        return (1..=GRENZE_STARTS)
            .map(|k| basen.iter().map(|&b| radikalinverse(k, b)).collect())
            .collect();
    }
    #[expect(clippy::cast_precision_loss, reason = "höchstens 32 Punkte je Größe")]
    let mitte = |i: usize| (i as f64 + 0.5) / n as f64;
    let mut punkte = vec![Vec::with_capacity(d)];
    for _ in 0..d {
        punkte = punkte
            .into_iter()
            .flat_map(|p| {
                (0..n).map(move |i| {
                    let mut q = p.clone();
                    q.push(mitte(i));
                    q
                })
            })
            .collect();
    }
    punkte
}

/// Das Raster der Starts als Werte der optimierten Größen, dazu das Maß jeder Größe.
type Raster = (Vec<Vec<(GroesseId, f64)>>, Vec<Mass>);

fn raster(frage: &BestesFrage<'_, '_>) -> Result<Raster, BestesFehler> {
    let mut achsen = Vec::with_capacity(frage.frei.len());
    for (&g, &suchbereich) in frage.frei.iter().zip(&frage.suchbereiche) {
        let groesse = frage.frage.groesse(g).ok_or(BestesFehler::intern())?;
        let ((x0, _), (x1, _)) = suchgrenzen(groesse.bereich(), suchbereich, || {
            frage.frage.name_oder_kennung(g)
        })?;
        let mass = Mass::von(Some(groesse));
        achsen.push((g, mass, mass.u(x0), mass.u(x1)));
    }
    let punkte = einheitsraster(achsen.len())
        .into_iter()
        .map(|p| {
            achsen
                .iter()
                .zip(p)
                .map(|(&(g, mass, u0, u1), t)| (g, mass.x(u0 + t * (u1 - u0))))
                .collect()
        })
        .collect();
    Ok((punkte, achsen.iter().map(|&(_, m, ..)| m).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punkte_je_groesse_bis_64() {
        let n: Vec<usize> = (1..=8).map(punkte_je_groesse).collect();
        assert_eq!(n, [5, 5, 4, 2, 2, 2, 1, 1]);
        for d in 1..=8 {
            let r = einheitsraster(d);
            assert!(r.len() <= GRENZE_STARTS, "{d}: {}", r.len());
            assert!(r.iter().flatten().all(|&t| t > 0.0 && t < 1.0));
        }
        assert_eq!(einheitsraster(2).len(), 25);
        assert_eq!(einheitsraster(7).len(), 64);
    }
}
