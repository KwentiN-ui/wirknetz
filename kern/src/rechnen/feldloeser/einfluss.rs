//! Einfluss bei Fragen mit Verläufen (M29, Konzept `konzept_dgl.md` 3.5).
//!
//! **Vorwärts über das ganze diskrete System.** Nach dem Lösen geht der Kern die Teile in
//! ihrer Reihenfolge durch. Jeder Teil hat am gelösten Ort die Jacobi-Matrix `J_y` über
//! seine Unbekannten (Gitter der Pläne, die er löst, und Schwanz) und Ableitungen `J_e` nach
//! seinen Eingängen (bekannte und früher gelöste Größen, Gitter früher gelöster Pläne). Die
//! Ableitung seiner Unbekannten folgt aus `J_y · dy = -J_e · de`; eine Zerlegung der Treppe
//! löst alle rechten Seiten zugleich. Das ist die exakte Ableitung der diskreten Lösung, also
//! konsistent mit dem angezeigten Wert. Grenzen und Bruchstellen (`L`, `a`) wirken über die
//! bezogenen Koordinaten des Gitters (`Geometrie::dp`), Kennstellen über ihren festen Anteil
//! am Bereich: Für `max`/`min` an einem Knoten ist das nach dem Hüllkurvensatz die Ableitung
//! des Verlaufs an der festen Stelle; Orte (`argmax`, `argmin`, `first`) leitet
//! `Rechner::genauer_ort` implizit ab (`dx - dE'/E''` bzw. `dx - dg/g'`).
//!
//! **Grenze.** Der Aufwand wächst mit der Zahl der bekannten Größen (eine rechte Seite je
//! bekannter Größe und Block, eine Zerlegung für alle). Bei Modellen mit sehr vielen
//! bekannten und wenigen gesuchten Kennzahlen wäre die Adjungierte günstiger; vorwärts
//! liefert dafür die Ableitungen des ganzen Verlaufs (Geisterkurven) ohne Mehraufwand.
//!
//! **Waage.** Jede rechte Seite gehört zu einem Paar (bekannte Größe, Block): nur die
//! Zeilen dieses Blocks nach dieser Größe. Die Summe über die Blöcke ist die Wirkung, jeder
//! Summand der Beitrag des Blocks wie bei algebraischen Fragen. Zeilen der Kinematik und
//! Stetigkeit eines Zustands zählen zum Feldblock mit seiner höchsten Ableitung.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use super::{
    Aufbau, Feldinfo, Feldrechnung, Herkunft, Laufplan, Platz, Rechner, Schwanzspalte, Stand,
};
use crate::id::{GroesseId, LaufId};
use crate::rechnen::{Ort, Treppe, loese_linear};
use crate::zusatz::Blockkennung;

/// Warum der Einfluss einer Frage mit Verläufen fehlt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Einflussgrund {
    /// Das diskrete System ist am gelösten Ort singulär (etwa ein Maximum auf zwei gleich
    /// hohen Buckeln oder ein Verlauf, der nicht von allen Unbekannten abhängt).
    Singulaer,
    /// Eine Zeile ließ sich am gelösten Ort nicht ableiten.
    NichtAbleitbar,
    /// Die Rechnung hat den Einfluss nicht verlangt ([`crate::Ort::ohne_einfluss`]).
    NichtVerlangt,
}

impl fmt::Display for Einflussgrund {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Singulaer => schreibe!(
                f,
                "das System der Verläufe ist an der Lösung singulär, der Einfluss ist dort nicht bestimmt",
                "the system of fields is singular at the solution, so the influence is not defined there"
            ),
            Self::NichtAbleitbar => schreibe!(
                f,
                "eine Gleichung der Verläufe lässt sich an der Lösung nicht ableiten",
                "an equation of the fields cannot be differentiated at the solution"
            ),
            Self::NichtVerlangt => schreibe!(
                f,
                "der Einfluss wurde für diese Rechnung nicht verlangt",
                "the influence was not requested for this computation"
            ),
        }
    }
}

/// Ableitungen aller Größen des Orts und aller Gitter nach je einer Saat (bekannte Größe,
/// Block), in `u` der Größen.
#[derive(Debug, Clone)]
pub(crate) struct Feldeinfluss {
    /// Je Saat: dichter Index der bekannten Größe und Block.
    pub(crate) saaten: Vec<(usize, Blockkennung)>,
    /// Je Saat: `du` jeder Größe des Orts (dichter Index).
    pub(crate) du: Vec<Vec<f64>>,
    /// Je Saat: ob die Größe strukturell von der Saat abhängt.
    pub(crate) erreicht: Vec<Vec<bool>>,
    /// Je Plan, je Saat: Ableitung der Gitterwerte (fehlend = 0).
    gitter: HashMap<usize, Vec<Vec<f64>>>,
    /// Extreme mit einem fast gleich hohen zweiten Buckel.
    pub(crate) knapp: Vec<Knappesextrem>,
}

/// Ein Extrem (`max`, `min`) mit einem zweiten Buckel, der fast gleich hoch ist: Schon
/// eine kleine Änderung kann das Extrem auf den anderen Buckel springen lassen. Der Einfluss
/// gilt dann nur einseitig, in Richtung des heutigen Buckels (wie bei einem Fallwechsel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Knappesextrem {
    block: Blockkennung,
    abstand: f64,
}

impl Knappesextrem {
    /// Der Block, der das Extrem liest.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Abstand des zweiten Buckels zum Extrem, bezogen auf den Betrag des Extrems.
    #[must_use]
    pub fn abstand(&self) -> f64 {
        self.abstand
    }
}

/// Ableitung eines gelösten Verlaufs nach einer bekannten Größe, an denselben Stützstellen
/// wie [`super::Feldkurve`] (`Loesung::verlauf`): Ort und Wert jeder Stützstelle und ihre
/// Ableitungen, alles in den Einheiten von Laufgröße und Verlauf. Die Stützstellen wandern
/// mit (eine Grenze wie `L` verschiebt sie): Die Geisterkurve für eine Änderung `d` der
/// bekannten Größe ist `(x + d·dx, w + d·dw)`.
///
/// Je was abgeleitet ist, sagt [`Verlaufsableitung::je_relativ`]: bei positiven Größen je
/// relativer Änderung (`d/d ln p`), bei Größen mit Vorzeichen je Einheit der Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Verlaufsableitung {
    feld: GroesseId,
    lauf: LaufId,
    bekannt: GroesseId,
    je_relativ: bool,
    x: Vec<f64>,
    werte: Vec<f64>,
    dx: Vec<f64>,
    dwerte: Vec<f64>,
}

impl Verlaufsableitung {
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

    /// Die bekannte Größe, nach der abgeleitet ist.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// `true`: je relativer Änderung der bekannten Größe (`d/d ln p`, positive Größe);
    /// `false`: je Einheit der Größe (Größe mit Vorzeichen).
    #[must_use]
    pub fn je_relativ(&self) -> bool {
        self.je_relativ
    }

    /// Stützstellen der Laufgröße (wie die Kurve).
    #[must_use]
    pub fn x(&self) -> &[f64] {
        &self.x
    }

    /// Werte des Verlaufs (wie die Kurve).
    #[must_use]
    pub fn werte(&self) -> &[f64] {
        &self.werte
    }

    /// Ableitung jeder Stützstelle (sie wandert mit Grenzen und Stellen).
    #[must_use]
    pub fn dx(&self) -> &[f64] {
        &self.dx
    }

    /// Ableitung jedes Werts an seiner (mitwandernden) Stützstelle.
    #[must_use]
    pub fn dwerte(&self) -> &[f64] {
        &self.dwerte
    }
}

/// Bezogener Abstand, unter dem ein zweiter Buckel als fast gleich hoch gilt.
pub const KNAPPER_BUCKEL: f64 = 1e-3;

/// Laufender Stand der Vorwärtsrechnung.
struct Vorwaerts {
    bekannt: HashSet<usize>,
    n: usize,
    saaten: Vec<(usize, Blockkennung)>,
    saat_nr: HashMap<(usize, Blockkennung), usize>,
    du: Vec<Vec<f64>>,
    erreicht: Vec<Vec<bool>>,
    /// Je Plan: Ableitung und Erreichbarkeit des Gitters je Saat (fehlend = 0).
    gitter: HashMap<usize, Vec<Vec<f64>>>,
    gitter_erreicht: HashMap<usize, Vec<bool>>,
    knapp: Vec<Knappesextrem>,
}

impl Vorwaerts {
    fn saat(&mut self, k: usize, block: Blockkennung) -> usize {
        if let Some(&s) = self.saat_nr.get(&(k, block)) {
            return s;
        }
        let s = self.saaten.len();
        self.saaten.push((k, block));
        self.saat_nr.insert((k, block), s);
        self.du.push(vec![0.0; self.n]);
        self.erreicht.push(vec![false; self.n]);
        s
    }

    /// Wert und Erreichbarkeit einer Eingangsgröße für eine Saat, in einer Zeile des
    /// Blocks `block`.
    fn skalar(&self, s: usize, i: usize, block: Blockkennung) -> (f64, bool) {
        if self.bekannt.contains(&i) {
            let direkt = self.saaten.get(s) == Some(&(i, block));
            return (if direkt { 1.0 } else { 0.0 }, direkt);
        }
        (
            self.du
                .get(s)
                .and_then(|d| d.get(i))
                .copied()
                .unwrap_or(0.0),
            self.erreicht
                .get(s)
                .and_then(|d| d.get(i))
                .copied()
                .unwrap_or(false),
        )
    }

    fn gitterwert(&self, s: usize, plan: usize, spalte: usize) -> (f64, bool) {
        let wert = self
            .gitter
            .get(&plan)
            .and_then(|g| g.get(s))
            .and_then(|g| g.get(spalte))
            .copied()
            .unwrap_or(0.0);
        let erreicht = self
            .gitter_erreicht
            .get(&plan)
            .and_then(|g| g.get(s))
            .copied()
            .unwrap_or(false);
        (wert, erreicht)
    }
}

/// Spalten und Stand für Ableitungen über gelösten Verläufen.
struct Umgebung {
    aufbau: Aufbau,
    lagen: HashMap<usize, super::Lage>,
    stand: Stand,
    /// Je Spalte ab `quadrat`: was sie ist.
    eingaenge: Vec<Eingang>,
    /// Gitter- und Schwanzspalten der Unbekannten.
    quadrat: usize,
}

/// Eine Eingangsspalte eines Teils mit Verlauf.
#[derive(Debug, Clone, Copy)]
enum Eingang {
    Skalar(usize),
    Gitter {
        plan: usize,
        spalte: usize,
    },
    /// Eine Größe in einer Stelle (Grenze, `a` in `w(a)`, `jump(V, a)`): wirkt über die
    /// Lage des Gitters; zählt zum Block, der die Stelle nennt (Grenzen: zur Zeile).
    Stelle {
        groesse: usize,
        block: Option<Blockkennung>,
    },
}

impl Ort<'_, '_> {
    /// Ableitungen aller Größen nach allen bekannten (je Block) über das diskrete System.
    /// `jacobi` sind die Ableitungen der gewöhnlichen Teile nach `u` (leer für Teile mit
    /// Verlauf), wie für die Exponenten ohne Verläufe.
    ///
    /// # Errors
    /// [`Einflussgrund`], wenn der Einfluss am gelösten Ort nicht bestimmbar ist.
    pub(in crate::rechnen) fn feld_einfluss(
        &self,
        rechnung: &Feldrechnung,
        jacobi: &[Vec<Vec<(usize, f64)>>],
    ) -> Result<Feldeinfluss, Einflussgrund> {
        let frage = self.frage;
        let mut v = Vorwaerts {
            bekannt: frage
                .bekannt_im_ausschnitt()
                .iter()
                .filter_map(|g| self.index.get(g).copied())
                .collect(),
            n: self.werte.len(),
            saaten: Vec::new(),
            saat_nr: HashMap::new(),
            du: Vec::new(),
            erreicht: Vec::new(),
            gitter: HashMap::new(),
            gitter_erreicht: HashMap::new(),
            knapp: Vec::new(),
        };
        let mut geloest: HashSet<usize> = HashSet::new();
        for (t, teil) in frage.teile().iter().enumerate() {
            if let Some(feldteil) = rechnung.teile.get(&t) {
                let (aktiv, eingang): (Vec<usize>, Vec<usize>) =
                    feldteil.plaene.iter().partition(|p| !geloest.contains(*p));
                let unbekannt: Vec<GroesseId> = teil.groessen().collect();
                self.feld_vorwaerts(rechnung, Some(t), &unbekannt, &aktiv, &eingang, &mut v)?;
                geloest.extend(aktiv);
            } else {
                let zeilen = jacobi.get(t).ok_or(Einflussgrund::NichtAbleitbar)?;
                let bloecke: Vec<Blockkennung> = teil.bloecke().collect();
                let unbekannt: Vec<usize> = teil
                    .groessen()
                    .map(|g| self.index.get(&g).copied())
                    .collect::<Option<_>>()
                    .ok_or(Einflussgrund::NichtAbleitbar)?;
                gewoehnlich_vorwaerts(zeilen, &bloecke, &unbekannt, &mut v)?;
            }
        }
        // Verläufe ohne Bedingung (nur algebraisch) hängen nur an Größen.
        let offen: Vec<usize> = (0..rechnung.plaene.len())
            .filter(|p| !geloest.contains(p))
            .filter(|p| {
                rechnung
                    .plaene
                    .get(*p)
                    .is_some_and(|plan| self.gitter.contains_key(&plan.lauf))
            })
            .collect();
        if !offen.is_empty() {
            self.feld_vorwaerts(rechnung, None, &[], &offen, &[], &mut v)?;
        }
        Ok(Feldeinfluss {
            saaten: v.saaten,
            du: v.du,
            erreicht: v.erreicht,
            gitter: v.gitter,
            knapp: v.knapp,
        })
    }

    /// Ein Teil mit Verlauf (oder, ohne `teil_nr`, nur Pläne ohne Bedingung) vorwärts.
    #[expect(
        clippy::too_many_lines,
        reason = "Aufbau, Saaten, rechte Seiten und Übernahme in einem Gang"
    )]
    fn feld_vorwaerts(
        &self,
        rechnung: &Feldrechnung,
        teil_nr: Option<usize>,
        unbekannt: &[GroesseId],
        aktiv: &[usize],
        eingang: &[usize],
        v: &mut Vorwaerts,
    ) -> Result<(), Einflussgrund> {
        let intern = || Einflussgrund::NichtAbleitbar;
        let feldteil = match teil_nr {
            Some(nr) => Some(rechnung.teile.get(&nr).ok_or_else(intern)?),
            None => None,
        };
        let Umgebung {
            aufbau,
            lagen,
            stand,
            eingaenge,
            quadrat,
        } = self.umgebung(rechnung, unbekannt, aktiv, eingang)?;
        let gitterspalten = aufbau.gitter;
        let aktiv_versatz = aufbau.aktiv.clone();
        let fest = &self.gitter;
        let rechner = Rechner {
            rechnung,
            aufbau: &aufbau,
            masse: &self.masse,
            fest,
            lagen: &lagen,
        };
        let auswertung = rechner
            .auswerten(&stand, feldteil, &self.werte, true, false)
            .ok_or_else(intern)?;
        if auswertung.zeilen.len() != quadrat || auswertung.herkunft.len() != quadrat {
            return Err(intern());
        }
        // Extreme mit einem fast gleich hohen zweiten Buckel: Einfluss nur einseitig.
        if let Some(t) = feldteil {
            let mut werte = vec![0.0; rechnung.laenge];
            werte
                .get_mut(..self.werte.len())
                .ok_or_else(intern)?
                .copy_from_slice(&self.werte);
            let mut stapel = Vec::new();
            for (k, kennzahl) in t.kennzahlen.iter().enumerate() {
                let super::Kennzahl::Extrem {
                    plan, formel, art, ..
                } = kennzahl
                else {
                    continue;
                };
                let Some((gitter, geo)) = rechner.gitter(&stand, *plan) else {
                    continue;
                };
                let Some(abstand) = rechner.knapper_buckel(
                    *plan,
                    geo,
                    gitter,
                    formel,
                    *art,
                    &mut werte,
                    &mut stapel,
                ) else {
                    continue;
                };
                if let Some(z) = t.zeilen.iter().find(|z| {
                    z.formel
                        .ableitungen
                        .iter()
                        .any(|(p, _)| *p == Platz::Kennzahl(k))
                }) {
                    v.knapp.push(Knappesextrem {
                        block: z.block,
                        abstand,
                    });
                }
            }
        }
        // Block jeder Zeile.
        let mut zustand_block: HashMap<(usize, usize), Blockkennung> = HashMap::new();
        for &(nr, _) in &aktiv_versatz {
            let plan = rechnung.plaene.get(nr).ok_or_else(intern)?;
            for s in 0..plan.ny() {
                zustand_block.insert((nr, s), zustandsblock(plan, s).ok_or_else(intern)?);
            }
        }
        let bloecke: Vec<Blockkennung> = auswertung
            .herkunft
            .iter()
            .map(|h| match *h {
                Herkunft::Zustand { plan, zustand } => zustand_block.get(&(plan, zustand)).copied(),
                Herkunft::Feldblock { plan, block } => rechnung
                    .plaene
                    .get(plan)
                    .and_then(|p| p.bloecke.get(block))
                    .map(|(id, _)| Blockkennung::Modell(*id)),
                Herkunft::Teil(nummer) => {
                    feldteil.and_then(|t| t.zeilen.get(nummer)).map(|z| z.block)
                }
                Herkunft::Vorlauf => None,
            })
            .collect::<Option<_>>()
            .ok_or_else(intern)?;
        let eingang_von = |c: usize| eingaenge.get(c.checked_sub(quadrat)?).copied();
        // Saaten: Zeilen eines Blocks nach einer bekannten Größe.
        for (zeile, &block) in auswertung.zeilen.iter().zip(&bloecke) {
            for &(c, w) in zeile {
                let (i, b) = match eingang_von(c) {
                    Some(Eingang::Skalar(i)) => (i, block),
                    Some(Eingang::Stelle { groesse, block: b }) => (groesse, b.unwrap_or(block)),
                    Some(Eingang::Gitter { .. }) | None => continue,
                };
                if v.bekannt.contains(&i) && w.is_finite() {
                    v.saat(i, b);
                }
            }
        }
        let m = v.saaten.len();
        let mut treppe = Treppe::neu(gitterspalten, quadrat - gitterspalten);
        let mut erreicht = vec![false; m];
        for ((zeile, &block), &groesse) in auswertung
            .zeilen
            .iter()
            .zip(&bloecke)
            .zip(&auswertung.groessen)
        {
            let mut matrix = Vec::with_capacity(zeile.len());
            let mut rechts = vec![0.0; m];
            for &(c, w) in zeile {
                if !w.is_finite() {
                    return Err(intern());
                }
                if c < quadrat {
                    matrix.push((c, w / groesse));
                    continue;
                }
                let e = eingang_von(c).ok_or_else(intern)?;
                for (s, r) in rechts.iter_mut().enumerate() {
                    let (wert, hin) = match e {
                        Eingang::Skalar(i) => v.skalar(s, i, block),
                        Eingang::Gitter { plan, spalte } => v.gitterwert(s, plan, spalte),
                        Eingang::Stelle { groesse, block: b } => {
                            v.skalar(s, groesse, b.unwrap_or(block))
                        }
                    };
                    *r -= w * wert / groesse;
                    if let Some(x) = erreicht.get_mut(s) {
                        *x |= hin;
                    }
                }
            }
            treppe.zeile_mit(&matrix, rechts).ok_or_else(intern)?;
        }
        let loesungen = if m == 0 {
            Vec::new()
        } else {
            treppe.loese_alle().ok_or(Einflussgrund::Singulaer)?
        };
        // Übernehmen: Gitter, Zustände am Anfang, Schwanz.
        for (s, x) in loesungen.iter().enumerate() {
            let hin = erreicht.get(s).copied().unwrap_or(false);
            for &(nr, versatz) in &aktiv_versatz {
                let plan = rechnung.plaene.get(nr).ok_or_else(intern)?;
                let laenge = self
                    .gitter
                    .get(&plan.lauf)
                    .map(|g| g.werte.len())
                    .ok_or_else(intern)?;
                let stueck = x.get(versatz..versatz + laenge).ok_or_else(intern)?;
                let je_saat = v.gitter.entry(nr).or_default();
                je_saat.resize(m, Vec::new());
                *je_saat.get_mut(s).ok_or_else(intern)? = stueck.to_vec();
                let je_saat = v.gitter_erreicht.entry(nr).or_default();
                je_saat.resize(m, false);
                *je_saat.get_mut(s).ok_or_else(intern)? = hin;
                for (z, g) in plan.zustaende.iter().enumerate() {
                    let i = *self.index.get(g).ok_or_else(intern)?;
                    let dx = *stueck.get(plan.spalte_y(0, z)).ok_or_else(intern)?;
                    self.setze_du(v, s, i, dx, true, hin)?;
                }
            }
            for (j, sp) in aufbau
                .schwanz
                .iter()
                .take(quadrat - gitterspalten)
                .enumerate()
            {
                let d = *x.get(gitterspalten + j).ok_or_else(intern)?;
                match *sp {
                    Schwanzspalte::Skalar { index } => self.setze_du(v, s, index, d, false, hin)?,
                    Schwanzspalte::Sprung { index } => self.setze_du(v, s, index, d, true, hin)?,
                }
            }
        }
        Ok(())
    }

    /// Ableitungen beider Seiten eines Nachweises über Verläufe nach `u` jeder bekannten
    /// Größe, die auf sie wirkt: `(dichter Index, d links, d rechts)`. Für alle Stellen an
    /// der ungünstigsten Stelle (Hüllkurvensatz: Ableitung an der festen Stelle), sonst über
    /// die Kennzahlen. `None`, wenn eine Seite nicht ableitbar ist (etwa der Ort eines
    /// Extrems).
    #[expect(
        clippy::too_many_lines,
        reason = "beide Arten von Seiten und die Umrechnung auf bekannte Größen"
    )]
    pub(in crate::rechnen) fn seiten_einfluss(
        &self,
        rechnung: &Feldrechnung,
        einfluss: &Feldeinfluss,
        links: &crate::ausdruck::Ausdruck,
        rechts: &crate::ausdruck::Ausdruck,
        verhaeltnis: bool,
    ) -> Option<Vec<(usize, f64, f64)>> {
        let modell = self.frage.modell();
        let n_ort = self.werte.len();
        let alle: Vec<usize> = (0..rechnung.plaene.len())
            .filter(|p| {
                rechnung
                    .plaene
                    .get(*p)
                    .is_some_and(|plan| self.gitter.contains_key(&plan.lauf))
            })
            .collect();
        let mut kopie = rechnung.clone();
        let mut uebersetzt = Vec::with_capacity(2);
        let stelle = rechnung.ungunstigste_stelle(
            self.frage,
            &self.gitter,
            &self.werte,
            &self.masse,
            links,
            rechts,
            verhaeltnis,
        );
        if stelle.is_none() {
            for seite in [links, rechts] {
                let basis = kopie.laenge;
                let mut kennzahlen = Vec::new();
                let mut ersetze = |x: &crate::ausdruck::Ausdruck| {
                    let crate::ausdruck::Ausdruck::Feld(k) = x else {
                        return Ok(None);
                    };
                    let kennzahl = kopie.gelesene_kennzahl(modell, n_ort, x, k)?;
                    if let super::Kennzahl::Extrem { art, .. } = &kennzahl
                        && art.ist_ort()
                    {
                        return Err(crate::rechnen::RechenFehler::intern());
                    }
                    let position = basis + kennzahlen.len();
                    kennzahlen.push(kennzahl);
                    Ok(Some(crate::ausdruck::Ausdruck::Groesse(
                        super::platz_id(position).ok_or(crate::rechnen::RechenFehler::intern())?,
                    )))
                };
                let a = super::abbilde(seite, &mut ersetze).ok()?;
                for k in 0..kennzahlen.len() {
                    kopie.index.insert(super::platz_id(basis + k)?, basis + k);
                }
                kopie.laenge = basis + kennzahlen.len();
                let formel = Feldrechnung::formel(&a, &kopie.index, n_ort, |p| {
                    (p >= basis && p < basis + kennzahlen.len()).then(|| Platz::Kennzahl(p - basis))
                })
                .ok()?;
                uebersetzt.push((formel, kennzahlen, basis));
            }
        }
        let Umgebung {
            aufbau,
            lagen,
            stand,
            eingaenge,
            quadrat,
        } = self.umgebung(&kopie, &[], &[], &alle).ok()?;
        let rechner = Rechner {
            rechnung: &kopie,
            aufbau: &aufbau,
            masse: &self.masse,
            fest: &self.gitter,
            lagen: &lagen,
        };
        let mut werte = vec![0.0; kopie.laenge];
        werte.get_mut(..n_ort)?.copy_from_slice(&self.werte);
        let mut stapel = Vec::new();
        let mut gradienten: Vec<super::Gradient> = Vec::with_capacity(2);
        if let Some((nr, i, t)) = stelle {
            let plan = kopie.plaene.get(nr)?;
            let (gitter, geo) = rechner.gitter(&stand, nr)?;
            let punkt = plan.punkt(geo, gitter, i, t)?;
            for seite in [links, rechts] {
                let f =
                    Feldrechnung::punktformel(modell, plan, &kopie.index, n_ort, seite, "").ok()?;
                let (_, g) =
                    rechner.am_punkt(nr, geo, &punkt, &f, &mut werte, &mut stapel, true)?;
                gradienten.push(g);
            }
        } else {
            for (formel, kennzahlen, basis) in &uebersetzt {
                let mut je_kennzahl = Vec::with_capacity(kennzahlen.len());
                for (k, kennzahl) in kennzahlen.iter().enumerate() {
                    let (w, _, g) =
                        rechner.kennzahl(&stand, kennzahl, &mut werte, &mut stapel, true)?;
                    *werte.get_mut(basis + k)? = w;
                    je_kennzahl.push(g);
                }
                let mut g = Vec::new();
                for (platz, d) in formel.ableitungen(&werte, &mut stapel)? {
                    match platz {
                        Platz::Skalar(i) => {
                            if let Some((c, f)) = rechner.schwanz(i, &werte) {
                                g.push((c, d * f));
                            }
                        }
                        Platz::Kennzahl(k) => {
                            g.extend(je_kennzahl.get(k)?.iter().map(|&(c, x)| (c, d * x)));
                        }
                        Platz::Punkt(_) => return None,
                    }
                }
                gradienten.push(g);
            }
        }
        let bekannt = self.bekannte_indizes();
        let mut summen: HashMap<usize, (f64, f64)> = HashMap::new();
        for (seite, g) in gradienten.iter().enumerate() {
            for (k, d) in je_bekannt(einfluss, &bekannt, &eingaenge, quadrat, g)? {
                let eintrag = summen.entry(k).or_insert((0.0, 0.0));
                if seite == 0 {
                    eintrag.0 += d;
                } else {
                    eintrag.1 += d;
                }
            }
        }
        let mut liste: Vec<(usize, f64, f64)> =
            summen.into_iter().map(|(k, (l, r))| (k, l, r)).collect();
        liste.sort_unstable_by_key(|(k, _, _)| *k);
        Some(liste)
    }

    /// Ableitungen des gelösten Verlaufs `feld` nach jeder bekannten Größe, die auf ihn
    /// wirkt, in der Reihenfolge des Ausschnitts. `None`, wenn `feld` kein gelöster Verlauf
    /// ist.
    pub(in crate::rechnen) fn verlauf_ableitungen(
        &self,
        rechnung: &Feldrechnung,
        einfluss: &Feldeinfluss,
        feld: GroesseId,
    ) -> Option<Vec<Verlaufsableitung>> {
        let modell = self.frage.modell();
        let Some(crate::feld::Feldrolle::Feld(l)) = modell.feldrolle(feld) else {
            return None;
        };
        let nr = rechnung.plaene.iter().position(|p| p.lauf == l)?;
        let plan = rechnung.plaene.get(nr)?;
        let o = plan.platz(feld, 0, "").ok()?;
        let Umgebung {
            aufbau,
            lagen,
            stand,
            eingaenge,
            quadrat,
        } = self.umgebung(rechnung, &[], &[], &[nr]).ok()?;
        let rechner = Rechner {
            rechnung,
            aufbau: &aufbau,
            masse: &self.masse,
            fest: &self.gitter,
            lagen: &lagen,
        };
        let (gitter, geo) = rechner.gitter(&stand, nr)?;
        let bekannt = self.bekannte_indizes();
        let (fx, vx) = super::eigene(modell.groesse(plan.x));
        let (fw, vw) = super::eigene(modell.groesse(feld));
        let mut x = Vec::new();
        let mut werte = Vec::new();
        let mut je: HashMap<usize, Kurvenpaar> = HashMap::new();
        let mut probe = |i: usize, t: f64| -> Option<()> {
            let punkt = plan.punkt(geo, gitter, i, t)?;
            let n = x.len();
            x.push((punkt.werte.first()? - vx) / fx);
            werte.push((punkt.werte.get(o)? - vw) / fw);
            for (platz, wahl) in [(0, true), (o, false)] {
                let mut g = Vec::new();
                rechner.kette(
                    nr,
                    geo,
                    &punkt,
                    &[(Platz::Punkt(platz), 1.0)],
                    1.0,
                    &self.werte,
                    &mut g,
                )?;
                for (k, d) in je_bekannt(einfluss, &bekannt, &eingaenge, quadrat, &g)? {
                    let (dx, dw) = je.entry(k).or_default();
                    let liste = if wahl { dx } else { dw };
                    liste.resize(n + 1, 0.0);
                    if let Some(z) = liste.get_mut(n) {
                        *z += d;
                    }
                }
            }
            Some(())
        };
        let n = geo.intervalle();
        for i in 0..n {
            for p in 0..super::KURVENPROBEN {
                probe(i, super::anzahl(p) / super::anzahl(super::KURVENPROBEN))?;
            }
            if geo.netz.bruch_am_knoten(i + 1).is_some() {
                probe(i, 1.0)?;
            }
        }
        let mut liste: Vec<(usize, Kurvenpaar)> = je.into_iter().collect();
        liste.sort_unstable_by_key(|(k, _)| *k);
        liste
            .into_iter()
            .map(|(k, (mut dx, mut dw))| {
                let mass = *self.masse.get(k)?;
                let bekannte = *self.groessen.get(k)?;
                // d/du -> je relativ (Log) oder je Einheit der Größe (Linear).
                let faktor = match mass {
                    crate::rechnen::Mass::Log => 1.0,
                    crate::rechnen::Mass::Linear { breite } => {
                        super::eigene(modell.groesse(bekannte)).0 / breite
                    }
                };
                dx.resize(x.len(), 0.0);
                dw.resize(x.len(), 0.0);
                Some(Verlaufsableitung {
                    feld,
                    lauf: l,
                    bekannt: bekannte,
                    je_relativ: matches!(mass, crate::rechnen::Mass::Log),
                    x: x.clone(),
                    werte: werte.clone(),
                    dx: dx.iter().map(|d| d * faktor / fx).collect(),
                    dwerte: dw.iter().map(|d| d * faktor / fw).collect(),
                })
            })
            .collect()
    }

    /// Ableitungen der Kurve eines Nachweises `links <= rechts` für alle Stellen nach jeder
    /// bekannten Größe, die auf ihn wirkt (Auslastung oder mit `abstand` der Abstand). `None`,
    /// wenn keine Seite einen Verlauf an der Stelle liest (Kennzahlen) oder sich eine Seite
    /// nicht ableiten lässt.
    #[expect(
        clippy::too_many_lines,
        reason = "Seiten, Bewertung und Einfluss gehören zu einer Kurve"
    )]
    pub(in crate::rechnen) fn nachweis_ableitungen(
        &self,
        rechnung: &Feldrechnung,
        einfluss: &Feldeinfluss,
        block: Blockkennung,
        links: &crate::ausdruck::Ausdruck,
        rechts: &crate::ausdruck::Ausdruck,
        abstand: bool,
    ) -> Option<Vec<Nachweisableitung>> {
        let modell = self.frage.modell();
        // Die Laufgröße: die eines Verlaufs, den eine Seite an der Stelle liest.
        let l = links
            .groessen()
            .iter()
            .chain(rechts.groessen().iter())
            .find_map(|g| match modell.feldrolle(*g) {
                Some(crate::feld::Feldrolle::Feld(l)) => Some(l),
                _ => None,
            })?;
        let nr = rechnung.plaene.iter().position(|p| p.lauf == l)?;
        let plan = rechnung.plaene.get(nr)?;
        let n_ort = self.werte.len();
        let formeln: Vec<super::Formel> = [links, rechts]
            .iter()
            .map(|seite| {
                Feldrechnung::punktformel(modell, plan, &rechnung.index, n_ort, seite, "").ok()
            })
            .collect::<Option<_>>()?;
        let Umgebung {
            aufbau,
            lagen,
            stand,
            eingaenge,
            quadrat,
        } = self.umgebung(rechnung, &[], &[], &[nr]).ok()?;
        let rechner = Rechner {
            rechnung,
            aufbau: &aufbau,
            masse: &self.masse,
            fest: &self.gitter,
            lagen: &lagen,
        };
        let (gitter, geo) = rechner.gitter(&stand, nr)?;
        let bekannt = self.bekannte_indizes();
        let (fx, vx) = super::eigene(modell.groesse(plan.x));
        let mut werte = vec![0.0; rechnung.laenge.max(n_ort)];
        werte.get_mut(..n_ort)?.copy_from_slice(&self.werte);
        let mut stapel = Vec::new();
        let mut x = Vec::new();
        let mut kurve = Vec::new();
        let mut je: HashMap<usize, Kurvenpaar> = HashMap::new();
        let mut probe = |i: usize, t: f64| -> Option<()> {
            let punkt = plan.punkt(geo, gitter, i, t)?;
            let n = x.len();
            x.push((punkt.werte.first()? - vx) / fx);
            let mut seiten = Vec::with_capacity(2);
            for f in &formeln {
                let (w, g) = rechner.am_punkt(nr, geo, &punkt, f, &mut werte, &mut stapel, true)?;
                seiten.push((w, je_bekannt(einfluss, &bekannt, &eingaenge, quadrat, &g)?));
            }
            let [(lw, dl), (rw, dr)] = <[_; 2]>::try_from(seiten).ok()?;
            // Ableitung des Werts aus denen der Seiten.
            let (wert, nach_l, nach_r) = if abstand {
                (rw - lw, -1.0, 1.0)
            } else {
                (lw / rw, 1.0 / rw, -lw / (rw * rw))
            };
            if !wert.is_finite() {
                return None;
            }
            kurve.push(wert);
            for (liste, faktor) in [(dl, nach_l), (dr, nach_r)] {
                for (k, d) in liste {
                    let (_, dw) = je.entry(k).or_default();
                    dw.resize(n + 1, 0.0);
                    *dw.get_mut(n)? += faktor * d;
                }
            }
            let mut g = Vec::new();
            rechner.kette(
                nr,
                geo,
                &punkt,
                &[(Platz::Punkt(0), 1.0)],
                1.0,
                &self.werte,
                &mut g,
            )?;
            for (k, d) in je_bekannt(einfluss, &bekannt, &eingaenge, quadrat, &g)? {
                let (dx, _) = je.entry(k).or_default();
                dx.resize(n + 1, 0.0);
                *dx.get_mut(n)? += d;
            }
            Some(())
        };
        let n = geo.intervalle();
        for i in 0..n {
            for p in 0..super::KURVENPROBEN {
                probe(i, super::anzahl(p) / super::anzahl(super::KURVENPROBEN))?;
            }
            if geo.netz.bruch_am_knoten(i + 1).is_some() {
                probe(i, 1.0)?;
            }
        }
        let mut liste: Vec<(usize, Kurvenpaar)> = je.into_iter().collect();
        liste.sort_unstable_by_key(|(k, _)| *k);
        liste
            .into_iter()
            .map(|(k, (mut dx, mut dw))| {
                let mass = *self.masse.get(k)?;
                let bekannte = *self.groessen.get(k)?;
                let faktor = match mass {
                    crate::rechnen::Mass::Log => 1.0,
                    crate::rechnen::Mass::Linear { breite } => {
                        super::eigene(modell.groesse(bekannte)).0 / breite
                    }
                };
                dx.resize(x.len(), 0.0);
                dw.resize(x.len(), 0.0);
                Some(Nachweisableitung {
                    block,
                    lauf: l,
                    bekannt: bekannte,
                    je_relativ: matches!(mass, crate::rechnen::Mass::Log),
                    abstand,
                    x: x.clone(),
                    werte: kurve.clone(),
                    dx: dx.iter().map(|d| d * faktor / fx).collect(),
                    dwerte: dw.iter().map(|d| d * faktor).collect(),
                })
            })
            .collect()
    }

    /// Dichte Indizes der bekannten Größen des Ausschnitts.
    fn bekannte_indizes(&self) -> HashSet<usize> {
        self.frage
            .bekannt_im_ausschnitt()
            .iter()
            .filter_map(|g| self.index.get(g).copied())
            .collect()
    }

    /// Spalten für Ableitungen über gelösten Verläufen: Gitter der Pläne `aktiv` und der
    /// Schwanz (`unbekannt` ohne freie Werte) sind Unbekannte (das Quadrat), dahinter jede
    /// übrige Größe des Orts, die Gitter der Pläne `eingang` und je Größe in einer Stelle
    /// eine eigene Spalte.
    #[expect(
        clippy::too_many_lines,
        reason = "Spalten, Lagen und Geometrie in einem Gang"
    )]
    fn umgebung(
        &self,
        rechnung: &Feldrechnung,
        unbekannt: &[GroesseId],
        aktiv: &[usize],
        eingang: &[usize],
    ) -> Result<Umgebung, Einflussgrund> {
        let intern = || Einflussgrund::NichtAbleitbar;
        // Gitter der aktiven Pläne aus der Lösung.
        let mut stand = Stand {
            gitter: Vec::new(),
            geometrie: HashMap::new(),
        };
        let mut aktiv_versatz = Vec::with_capacity(aktiv.len());
        let mut lagen = HashMap::new();
        let mut freiheiten: HashSet<GroesseId> = HashSet::new();
        let mut schwanz: Vec<Schwanzspalte> = Vec::new();
        // Aktive Pläne stehen auch in `fest`; gelesen werden sie aus dem Stand (Versatz).
        let fest = &self.gitter;
        for &nr in aktiv {
            let plan = rechnung.plaene.get(nr).ok_or_else(intern)?;
            let loesung = fest.get(&plan.lauf).ok_or_else(intern)?;
            aktiv_versatz.push((nr, stand.gitter.len()));
            stand.gitter.extend_from_slice(&loesung.werte);
            let mut lage = loesung.lage.clone();
            lage.netz = Arc::clone(&loesung.geometrie.netz);
            lagen.insert(nr, lage);
            freiheiten.extend(plan.zustaende.iter().copied());
            for s in &plan.spruenge {
                freiheiten.insert(s.freiheit);
                schwanz.push(Schwanzspalte::Sprung {
                    index: *self.index.get(&s.freiheit).ok_or_else(intern)?,
                });
            }
        }
        let gitterspalten = stand.gitter.len();
        for g in unbekannt {
            if !freiheiten.contains(g) {
                schwanz.push(Schwanzspalte::Skalar {
                    index: *self.index.get(g).ok_or_else(intern)?,
                });
            }
        }
        let quadrat = gitterspalten + schwanz.len();
        // Eingänge: alle übrigen Größen des Orts, dann die Gitter fester Pläne.
        let in_schwanz: HashSet<usize> = schwanz.iter().map(|s| s.index()).collect();
        let freie: HashSet<usize> = freiheiten
            .iter()
            .filter_map(|g| self.index.get(g).copied())
            .collect();
        let mut eingaenge: Vec<Eingang> = Vec::new();
        for i in 0..self.werte.len() {
            if !in_schwanz.contains(&i) && !freie.contains(&i) {
                schwanz.push(Schwanzspalte::Skalar { index: i });
                eingaenge.push(Eingang::Skalar(i));
            }
        }
        let mut eingang_versatz = Vec::with_capacity(eingang.len());
        let mut spalte = gitterspalten + schwanz.len();
        for &nr in eingang {
            let plan = rechnung.plaene.get(nr).ok_or_else(intern)?;
            let loesung = fest.get(&plan.lauf).ok_or_else(intern)?;
            eingang_versatz.push((nr, spalte));
            for k in 0..loesung.werte.len() {
                eingaenge.push(Eingang::Gitter {
                    plan: nr,
                    spalte: k,
                });
            }
            spalte += loesung.werte.len();
            let mut lage = loesung.lage.clone();
            lage.netz = Arc::clone(&loesung.geometrie.netz);
            lagen.insert(nr, lage);
        }
        // Größen in Stellen: je (Plan, Stelle, Größe) eine eigene Spalte.
        let namen = self.blocknamen_nach_text(rechnung);
        let mut stellen_spalte: HashMap<(usize, usize, usize), usize> = HashMap::new();
        let mut plaene_mit_lage: Vec<usize> = lagen.keys().copied().collect();
        plaene_mit_lage.sort_unstable();
        for &nr in &plaene_mit_lage {
            let plan = rechnung.plaene.get(nr).ok_or_else(intern)?;
            for (st, a) in plan.stellen.iter().enumerate() {
                let block = plan
                    .stellen_block
                    .get(st)
                    .and_then(|name| namen.get(name))
                    .copied();
                for g in a.groessen() {
                    let i = *self.index.get(&g).ok_or_else(intern)?;
                    if in_schwanz.contains(&i) || stellen_spalte.contains_key(&(nr, st, i)) {
                        continue;
                    }
                    stellen_spalte.insert((nr, st, i), spalte);
                    eingaenge.push(Eingang::Stelle { groesse: i, block });
                    spalte += 1;
                }
            }
        }
        let spalte_von = schwanz
            .iter()
            .enumerate()
            .map(|(j, s)| (s.index(), j))
            .collect();
        let aufbau = Aufbau {
            aktiv: aktiv_versatz,
            gitter: gitterspalten,
            schwanz,
            spalte_von,
            nutzbar: HashMap::new(),
            eingang: eingang_versatz,
        };
        for &nr in &plaene_mit_lage {
            let lage = lagen.get(&nr).ok_or_else(intern)?;
            let schwanz_von = |st: usize, i: usize| {
                let dx_du = self.masse.get(i)?.dx_du(*self.werte.get(i)?);
                if let Some(&c) = stellen_spalte.get(&(nr, st, i)) {
                    return Some((c, dx_du));
                }
                let j = *aufbau.spalte_von.get(&i)?;
                matches!(aufbau.schwanz.get(j)?, Schwanzspalte::Skalar { .. })
                    .then_some((gitterspalten + j, dx_du))
            };
            let geo = rechnung
                .geometrie(nr, lage, &self.werte, &schwanz_von)
                .ok_or_else(intern)?;
            stand.geometrie.insert(nr, geo);
        }
        for (nr, plan) in rechnung.plaene.iter().enumerate() {
            if let (false, Some(g)) = (stand.geometrie.contains_key(&nr), fest.get(&plan.lauf)) {
                stand.geometrie.insert(nr, g.geometrie.clone());
            }
        }
        Ok(Umgebung {
            aufbau,
            lagen,
            stand,
            eingaenge,
            quadrat,
        })
    }

    /// Blöcke der Frage und Feldblöcke nach ihrem Namen im Text (für die Stellen).
    fn blocknamen_nach_text(&self, rechnung: &Feldrechnung) -> HashMap<String, Blockkennung> {
        let mut namen = HashMap::new();
        let feldbloecke = rechnung
            .plaene
            .iter()
            .flat_map(|p| p.bloecke.iter().map(|(id, _)| Blockkennung::Modell(*id)));
        for b in self
            .frage
            .teile()
            .iter()
            .flat_map(crate::Teil::bloecke)
            .chain(feldbloecke)
        {
            namen
                .entry(self.frage.blockname(b).to_string())
                .or_insert(b);
        }
        namen
    }

    /// Trägt `du` (oder `dx`, wenn `linear`) einer Größe für eine Saat ein.
    fn setze_du(
        &self,
        v: &mut Vorwaerts,
        s: usize,
        i: usize,
        d: f64,
        linear: bool,
        hin: bool,
    ) -> Result<(), Einflussgrund> {
        let du = if linear {
            let mass = self.masse.get(i).ok_or(Einflussgrund::NichtAbleitbar)?;
            let x = *self.werte.get(i).ok_or(Einflussgrund::NichtAbleitbar)?;
            let f = mass.dx_du(x);
            if f == 0.0 { 0.0 } else { d / f }
        } else {
            d
        };
        if let Some(ziel) = v.du.get_mut(s).and_then(|z| z.get_mut(i)) {
            *ziel = du;
        }
        if let Some(ziel) = v.erreicht.get_mut(s).and_then(|z| z.get_mut(i)) {
            *ziel = hin;
        }
        Ok(())
    }
}

/// Ein gewöhnlicher Teil vorwärts: dichtes System je Saat.
fn gewoehnlich_vorwaerts(
    zeilen: &[Vec<(usize, f64)>],
    bloecke: &[Blockkennung],
    unbekannt: &[usize],
    v: &mut Vorwaerts,
) -> Result<(), Einflussgrund> {
    let n = unbekannt.len();
    if zeilen.len() != n || bloecke.len() != n {
        return Err(Einflussgrund::NichtAbleitbar);
    }
    let spalte: HashMap<usize, usize> =
        unbekannt.iter().enumerate().map(|(j, &i)| (i, j)).collect();
    for (zeile, &block) in zeilen.iter().zip(bloecke) {
        for &(i, _) in zeile {
            if v.bekannt.contains(&i) {
                v.saat(i, block);
            }
        }
    }
    let mut matrix = vec![vec![0.0; n]; n];
    for (reihe, zeile) in matrix.iter_mut().zip(zeilen) {
        for &(i, d) in zeile {
            if let Some(platz) = spalte.get(&i).and_then(|&j| reihe.get_mut(j)) {
                *platz += d;
            }
        }
    }
    for s in 0..v.saaten.len() {
        let mut rechts = vec![0.0; n];
        let mut hin = false;
        for ((r, zeile), &block) in rechts.iter_mut().zip(zeilen).zip(bloecke) {
            for &(i, d) in zeile {
                if spalte.contains_key(&i) {
                    continue;
                }
                let (wert, h) = v.skalar(s, i, block);
                *r -= d * wert;
                hin |= h;
            }
        }
        if !hin {
            continue;
        }
        let x = if rechts.iter().all(|r| *r == 0.0) {
            vec![0.0; n]
        } else {
            loese_linear(matrix.clone(), rechts).ok_or(Einflussgrund::Singulaer)?
        };
        for (&i, d) in unbekannt.iter().zip(x) {
            if let Some(z) = v.du.get_mut(s).and_then(|z| z.get_mut(i)) {
                *z = d;
            }
            if let Some(z) = v.erreicht.get_mut(s).and_then(|z| z.get_mut(i)) {
                *z = true;
            }
        }
    }
    Ok(())
}

/// Der Feldblock, zu dem Kinematik und Stetigkeit eines Zustands zählen: der erste, der die
/// höchste Ableitung seines Verlaufs liest; sonst der erste Feldblock.
fn zustandsblock(plan: &Laufplan, s: usize) -> Option<Blockkennung> {
    let oben = plan.felder.values().find_map(|info| match *info {
        Feldinfo::Zustand {
            erster,
            ordnung,
            oben,
        } if (erster..erster + usize::from(ordnung)).contains(&s) => Some(1 + plan.ny() + oben),
        _ => None,
    })?;
    plan.bloecke
        .iter()
        .find(|(_, b)| {
            b.formeln()
                .iter()
                .any(|f| f.ableitungen.iter().any(|(p, _)| *p == Platz::Punkt(oben)))
        })
        .or_else(|| plan.bloecke.first())
        .map(|(id, _)| Blockkennung::Modell(*id))
}

/// Ein Gradient über die Eingangsspalten, verkettet auf die bekannten Größen: direkt und
/// über alle Saaten jeder Größe (Ableitungen nach `u`).
fn je_bekannt(
    einfluss: &Feldeinfluss,
    bekannt: &HashSet<usize>,
    eingaenge: &[Eingang],
    quadrat: usize,
    gradient: &[(usize, f64)],
) -> Option<HashMap<usize, f64>> {
    let mut summen: HashMap<usize, f64> = HashMap::new();
    for &(c, w) in gradient {
        match *eingaenge.get(c.checked_sub(quadrat)?)? {
            Eingang::Skalar(i) | Eingang::Stelle { groesse: i, .. } => {
                if bekannt.contains(&i) {
                    *summen.entry(i).or_insert(0.0) += w;
                    continue;
                }
                for (s, &(k, _)) in einfluss.saaten.iter().enumerate() {
                    let hin = einfluss
                        .erreicht
                        .get(s)
                        .and_then(|r| r.get(i))
                        .copied()
                        .unwrap_or(false);
                    if hin {
                        let d = einfluss.du.get(s).and_then(|r| r.get(i)).copied()?;
                        *summen.entry(k).or_insert(0.0) += w * d;
                    }
                }
            }
            Eingang::Gitter { plan, spalte } => {
                // Ohne Eintrag hängt das Gitter von keiner bekannten Größe ab.
                let Some(je_saat) = einfluss.gitter.get(&plan) else {
                    continue;
                };
                for (s, &(k, _)) in einfluss.saaten.iter().enumerate() {
                    if let Some(d) = je_saat.get(s).and_then(|g| g.get(spalte)) {
                        *summen.entry(k).or_insert(0.0) += w * d;
                    }
                }
            }
        }
    }
    Some(summen)
}

/// Ableitung der Kurve eines Nachweises „für alle Stellen“ nach einer bekannten Größe, an
/// denselben Stützstellen wie die Verläufe seiner Laufgröße (`Loesung::verlauf`): die
/// Auslastung `links/rechts` oder, bei Größen mit Vorzeichen, der Abstand
/// `rechts − links` (SI) je Stelle, mit Ableitungen wie [`Verlaufsableitung`]. Abgeleitete
/// Größen in den Seiten (`W` aus `b`, `h`) wirken mit. An einem Knick der Seiten (`abs(M)`
/// bei `M = 0`) ist die Ableitung die einer Seite des Knicks.
#[derive(Debug, Clone, PartialEq)]
pub struct Nachweisableitung {
    block: Blockkennung,
    lauf: LaufId,
    bekannt: GroesseId,
    je_relativ: bool,
    abstand: bool,
    x: Vec<f64>,
    werte: Vec<f64>,
    dx: Vec<f64>,
    dwerte: Vec<f64>,
}

impl Nachweisableitung {
    /// Der Nachweis.
    #[must_use]
    pub fn block(&self) -> Blockkennung {
        self.block
    }

    /// Die Laufgröße, über der er gilt.
    #[must_use]
    pub fn lauf(&self) -> LaufId {
        self.lauf
    }

    /// Die bekannte Größe, nach der abgeleitet ist.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// `true`: je relativer Änderung der bekannten Größe (`d/d ln p`); `false`: je Einheit.
    #[must_use]
    pub fn je_relativ(&self) -> bool {
        self.je_relativ
    }

    /// `true`: Werte sind Abstände `rechts − links` (SI); `false`: Auslastungen.
    #[must_use]
    pub fn abstand(&self) -> bool {
        self.abstand
    }

    /// Stützstellen der Laufgröße (wie die Kurven der Verläufe).
    #[must_use]
    pub fn x(&self) -> &[f64] {
        &self.x
    }

    /// Auslastung oder Abstand je Stützstelle.
    #[must_use]
    pub fn werte(&self) -> &[f64] {
        &self.werte
    }

    /// Ableitung jeder Stützstelle.
    #[must_use]
    pub fn dx(&self) -> &[f64] {
        &self.dx
    }

    /// Ableitung jedes Werts an seiner (mitwandernden) Stützstelle.
    #[must_use]
    pub fn dwerte(&self) -> &[f64] {
        &self.dwerte
    }
}

/// Ableitungen von Ort und Wert je Probe eines Verlaufs.
type Kurvenpaar = (Vec<f64>, Vec<f64>);
