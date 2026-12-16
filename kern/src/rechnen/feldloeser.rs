//! Löser für Verläufe über einer Laufgröße (M27/M28, Konzept `konzept_dgl.md` 3.1–3.3).
//!
//! **Diskretisierung.** Bruchstellen (Grenzen, Stellen aus `w(a)`, `jump(V, a)` und
//! Integralgrenzen, Fallwechsel `if x < a`, Stützstellen einer Kennlinie über `x`,
//! Kennstellen) teilen den Bereich in Abschnitte; jeder Abschnitt hat ein eigenes [`Netz`]
//! von Intervallen in bezogenen Koordinaten (`x = p_k + τ (p_{k+1} - p_k)`). Bewegt sich eine
//! Bruchstelle (`L`, `a` unbekannt), wandert das Gitter mit; die Lösung hängt glatt von ihr
//! ab.
//!
//! Jeder Verlauf mit Ableitung `n` hat die Zustände `w, w', …, w^(n-1)`; ein Verlauf ohne
//! Ableitung ist algebraisch. In jedem Intervall gilt Gauß-Kollokation mit drei Stufen
//! (implizites Runge-Kutta in Gesamtform): Unbekannte sind die Zustände am Knoten, die
//! Steigungen je Stufe und die algebraischen Verläufe je Stufe. Gleichungen: an jeder
//! Stufe `K_{w^(m)} = Y_{w^(m+1)}` und jeder Feldblock (Fälle und Kennlinien je Abschnitt
//! mit ihrer Formel), am Intervallende die Stetigkeit `y_{i+1} = y_i + h Σ b_j K_j` (mit der
//! Sprunghöhe an einer Sprungstelle). Gerechnet wird in SI; die Formeln der Blöcke stehen
//! schon in SI.
//!
//! **Ein Newton.** Ein Teil mit Bedingungen an einen Verlauf löst Gitter, freie Werte
//! (Zustände am Anfang, Sprunghöhen) und seine skalaren Unbekannten gemeinsam; das lineare
//! System löst [`super::treppe::Treppe`]. Spätere Teile lesen das gelöste Gitter fest.
//!
//! **Anpassung (M28).** Startnetz [`START_JE_ABSCHNITT`] Intervalle je Abschnitt. Nach dem
//! Lösen schätzt der Rest der Kollokation zwischen den Kollokationsstellen den Fehler je
//! Intervall; Intervalle über [`GENAUIGKEIT`] werden geteilt, das Gitter übertragen und neu
//! gelöst. Danach rücken die **Kennstellen** (Orte von `max`/`min`/`argmax`/`argmin` und
//! `first`) als Knoten an ihren Ort: Suche auf dem Polynom, dann Newton-Schritte aus den
//! Knotenwerten (`dE/dx = 0` bzw. `links - rechts = 0`, höchste Ableitungen aus den
//! Feldblöcken am Knoten), bis der Schritt unter [`KENNSTELLE_GENAU`] des Bereichs liegt.
//!
//! **Anfangswertprobleme (M28 Teil B).** Stehen alle Bedingungen eines Teils am Anfang,
//! marschiert der Löser vorwärts (Modul `marsch`): Radau IIA, je Schritt ein kleiner Newton
//! über die Stufen, Schrittweite aus Schritt gegen zwei halbe. Das Netz trägt sein
//! [`Verfahren`]; alles, was ein Gitter liest, nimmt dessen Stufen und Basis.
//!
//! **Kennzahlen.** Stellenwerte am Knoten (rechter Grenzwert, am Ende linker), Maximum und
//! Minimum über die Nullstellen der Ableitung je Intervall oder am Kennknoten (Ableitung
//! nach dem Hüllkurvensatz), Integrale per Gauß-Quadratur, `first` am Kennknoten oder per
//! Nullstelle im Intervall.
#![expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen der Kollokation (t, h, y, k, z, l, r)"
)]

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod bedingungen;
mod einfluss;
mod marsch;

pub(super) use einfluss::Feldeinfluss;
pub use einfluss::{
    Einflussgrund, KNAPPER_BUCKEL, Knappesextrem, Nachweisableitung, Verlaufsableitung,
};

use super::{Mass, Ort, Programm, RechenFehler, Start, Treppe};
use crate::ausdruck::{Ausdruck, Feldknoten, Kennart, Schwelle};
use crate::fall::Vergleichsart;
use crate::feld::{Blockart, Feldfreiheit, Feldrolle, Spaeter, Teilnetz, Verlaufsgrund};
use crate::id::{AuswahlId, BlockId, GroesseId, Kennung, LaufId};
use crate::modell::{Groesse, Inhalt};
use crate::struktur::{GepruefteFrage, Seiten, Teil};
use crate::zusatz::Blockkennung;

/// Intervalle je Abschnitt zwischen zwei Bruchstellen im Startnetz.
const START_JE_ABSCHNITT: usize = 8;
/// Stufen der Gauß-Kollokation.
const STUFEN: usize = 3;
/// Erste Kennung der Plätze für Verlaufswerte in übersetzten Formeln.
const PLATZ_BASIS: usize = 3_000_000_000;
/// Höchstzahl der Newton-Schritte eines Teils mit Verlauf.
const HOECHSTE_SCHRITTE: usize = 100;
/// Höchstzahl der Halbierungen eines Schritts.
const HOECHSTE_HALBIERUNGEN: usize = 50;
/// Ein voller Schritt kleiner als dieser Anteil der Maßstäbe: gelöst.
const SCHRITT_GELOEST: f64 = 1e-12;
/// Rest unter diesem Betrag (skaliert): gelöst.
const REST_GELOEST: f64 = 1e-14;
/// Rest unter diesem Betrag und nach einem Schritt nicht unter [`STAGNATION_ANTEIL`] des
/// vorigen Rests: gelöst (Rauschen der Gleitkommazahlen).
const REST_STAGNATION: f64 = 1e-12;
const STAGNATION_ANTEIL: f64 = 0.5;
/// Rest unter diesem Betrag, wenn kein Abstieg mehr möglich ist: im Rauschen.
const REST_RAUSCHEN: f64 = 1e-9;
/// Proben je Intervall für die Suche nach Extremen und ersten Stellen.
const PROBEN: usize = 8;
/// Halbierungen bei der Suche nach einer Nullstelle.
const BISEKTIONEN: usize = 48;
/// Ziel der geschätzten relativen Genauigkeit jedes Verlaufs.
const GENAUIGKEIT: f64 = 1e-8;
/// Höchstzahl der Intervalle eines Netzes; darüber meldet der Löser die erreichte
/// Genauigkeit.
const HOECHSTE_INTERVALLE: usize = 100_000;
/// Höchstzahl der Runden der Netzanpassung.
const HOECHSTE_ANPASSUNGEN: usize = 12;
/// Intervalle schmaler als dieser Anteil der Spanne einer Laufgröße zählen als aufgelöst: An
/// einer Wurzelstelle (senkrechte Tangente eines Kreisastes) ändert sich der Wert dort um
/// mehr als das Ziel, wenn sich die Stelle um die Rundung der Zahl ändert; schmaler zu teilen
/// bringt nichts mehr und trägt zu keinem Integral und keinem Wert bei, der sich noch
/// unterscheiden lässt.
const AUFLOESUNG: f64 = 1e-14;
/// Ab dieser Runde der Netzanpassung zerfällt ein noch zu ungenaues Intervall nach der
/// Ordnung ½ des Fehlers statt nach der Ordnung vier: Was nach drei Runden noch zu ungenau
/// ist, hat meist eine Wurzelstelle am Rand (Kreisast mit senkrechter Tangente).
const WURZEL_AB_RUNDE: usize = 3;
/// Stellen je Intervall, an denen der Rest der Kollokation die Genauigkeit schätzt (an den
/// Kollokationsstellen ist er null, an den Rändern am größten).
const PRUEFSTELLEN: [f64; 4] = [0.0, 0.27, 0.73, 1.0];
/// Prüfstellen für Radau-Netze (Stufen bei 0,155, 0,645 und 1).
const PRUEFSTELLEN_RADAU: [f64; 3] = [0.0, 0.4, 0.85];
/// Höchstzahl der Teile, in die ein Intervall in einer Runde zerfällt.
const HOECHSTE_TEILUNG: usize = 16;
/// Eine Kennstelle steht, wenn ihr Newton-Schritt unter diesem Anteil des Bereichs liegt.
const KENNSTELLE_GENAU: f64 = 1e-10;
/// Relative Toleranz, unter der zwei Stellen zusammenfallen.
const GLEICHE_STELLE: f64 = 1e-12;
/// Schritte, Genauigkeit und Zusatz auf der Diagonalen beim Abstimmen der Startwerte
/// ([`Ort::stimme_zahlen_ab`]).
const ABSTIMM_SCHRITTE: usize = 30;
const ABSTIMM_GENAU: f64 = 1e-13;
const ABSTIMM_ZUSATZ: f64 = 1e-12;
/// Höchste Zahl an Aufteilungen in innere und äußere Zeilen, die [`Ort::teile_auf`] versucht.
const AUFTEILUNGEN: usize = 24;
/// Schritte und Genauigkeit (bezogen auf den Betrag der Formel) beim Nachziehen der
/// algebraischen Verläufe an einem Punkt ([`Rechner::ziehe_nach`]).
const NACHZIEH_SCHRITTE: usize = 30;
const NACHZIEH_GENAU: f64 = 1e-13;

// ---------------------------------------------------------------------------------------
// Kollokation

/// Kollokationsverfahren eines Netzes. Gauß (Ordnung 6 an den Knoten, A-stabil) für
/// Randwertprobleme, Radau IIA (Ordnung 5, L-stabil, letzte Stufe am Intervallende) für
/// Anfangswertprobleme, die Schritt für Schritt vorwärts gelöst werden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verfahren {
    Gauss,
    Radau,
}

impl Verfahren {
    /// Stufen auf `[0, 1]`.
    fn stellen(self) -> [f64; STUFEN] {
        match self {
            Self::Gauss => {
                let w = 15.0_f64.sqrt() / 10.0;
                [0.5 - w, 0.5, 0.5 + w]
            }
            Self::Radau => {
                let w = 6.0_f64.sqrt() / 10.0;
                [0.4 - w, 0.4 + w, 1.0]
            }
        }
    }

    /// Stellen je Intervall, an denen der Rest der Kollokation die Genauigkeit schätzt (an
    /// den Stufen ist er null).
    fn pruefstellen(self) -> &'static [f64] {
        match self {
            Self::Gauss => &PRUEFSTELLEN,
            Self::Radau => &PRUEFSTELLEN_RADAU,
        }
    }

    /// Lagrange-Basis über den Stufen bei `t`.
    fn basis(self, t: f64) -> Basis {
        let [c0, c1, c2] = self.stellen();
        let eine = |c: f64, a: f64, b: f64| {
            let d = (c - a) * (c - b);
            (
                (t - a) * (t - b) / d,
                (2.0 * t - a - b) / d,
                (t * t * t / 3.0 - (a + b) * t * t / 2.0 + a * b * t) / d,
            )
        };
        let (l0, d0, i0) = eine(c0, c1, c2);
        let (l1, d1, i1) = eine(c1, c0, c2);
        let (l2, d2, i2) = eine(c2, c0, c1);
        Basis {
            l: [l0, l1, l2],
            dl: [d0, d1, d2],
            int: [i0, i1, i2],
        }
    }
}

/// Lagrange-Basis über den Stufen bei `t`: Wert `l`, Ableitung `dl`, Integral ab 0
/// `int` (die Zeile `A` der Butcher-Tafel bei `t = c_q`, die Gewichte `b` bei `t = 1`).
#[derive(Debug, Clone, Copy)]
struct Basis {
    l: [f64; STUFEN],
    dl: [f64; STUFEN],
    int: [f64; STUFEN],
}

// ---------------------------------------------------------------------------------------
// Plätze und Formeln

fn platz_id(position: usize) -> Option<GroesseId> {
    GroesseId::aus_nummer(PLATZ_BASIS + position)
}

/// Was ein Verlauf im Gitter ist.
#[derive(Debug, Clone, Copy)]
enum Feldinfo {
    /// Mit Ableitung `ordnung`: Zustände ab `erster`, `oben` = Nummer unter den Verläufen
    /// mit Ableitung (Platz der höchsten Ableitung).
    Zustand {
        erster: usize,
        ordnung: u8,
        oben: usize,
    },
    /// Ohne Ableitung: Nummer unter den algebraischen Verläufen.
    Alg(usize),
}

/// Ableitung einer Formel nach einem Platz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Platz {
    /// Ein Wert am Punkt, lokaler Platz der Laufgröße.
    Punkt(usize),
    /// Eine Größe des Orts (dichter Index).
    Skalar(usize),
    /// Eine Kennzahl eines Teils (Nummer im Teil).
    Kennzahl(usize),
}

/// Eine übersetzte Formel mit Betrag und Ableitungen.
#[derive(Debug, Clone)]
struct Formel {
    wert: Programm,
    betrag: Programm,
    ableitungen: Vec<(Platz, Programm)>,
}

/// Ein Sprung `jump(V, a)`: freie Sprunghöhe, Zustand, Stelle.
#[derive(Debug, Clone)]
struct Sprungplan {
    freiheit: GroesseId,
    zustand: usize,
    stelle: usize,
}

/// Was eine Kennstelle sucht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kennziel {
    /// Größten (`true`) oder kleinsten Wert der Formel.
    Extrem(bool),
    /// Erste Stelle, an der `formel` (links - rechts) die Schwelle erfüllt.
    Erste(Schwelle),
}

/// Eine Kennstelle: Ort eines Extrems oder einer ersten Stelle. Sie wird ein Knoten des
/// Netzes, damit Wert und Ort so genau sind wie die Knotenwerte.
#[derive(Debug, Clone)]
struct Kennstelle {
    ziel: Kennziel,
    /// Ausdruck, aus dem die Formel stammt (zum Zusammenlegen gleicher Kennstellen).
    quelle: Ausdruck,
    formel: Formel,
    /// Block, der sie zuerst nennt (für Meldungen).
    block: String,
}

/// Ein Vergleich einer Fallbedingung über Punktplätze.
#[derive(Debug, Clone)]
struct Punktvergleich {
    links: Formel,
    art: Vergleichsart,
    rechts: Formel,
}

/// Ein Feldblock: eine Formel, oder je Abschnitt eine (Fälle über der Laufgröße, Segmente
/// einer Kennlinie). Die Wechsel sind Bruchstellen; gewählt wird in der Mitte des
/// Abschnitts.
#[derive(Debug, Clone)]
enum Blockformel {
    Eine(Formel),
    /// Je Fall: ob seine Wahlen zutreffen, seine Vergleiche, seine Formel. Es gilt der erste
    /// zutreffende.
    Faelle(Vec<(bool, Vec<Punktvergleich>, Formel)>),
    /// Stützstellen in SI und je Segment `y - (y0 + m (x - x0))`.
    Kennlinie {
        stellen: Vec<f64>,
        formeln: Vec<Formel>,
    },
}

impl Blockformel {
    fn formeln(&self) -> Vec<&Formel> {
        match self {
            Self::Eine(f) => vec![f],
            Self::Faelle(faelle) => faelle.iter().map(|(_, _, f)| f).collect(),
            Self::Kennlinie { formeln, .. } => formeln.iter().collect(),
        }
    }
}

/// Wer eine Bruchstelle trägt.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Traeger {
    /// Eine Stelle des Plans (Ausdruck).
    Stelle(usize),
    /// Eine Kennstelle bei festem Anteil des Bereichs.
    Kenn { nr: usize, anteil: f64 },
}

/// Alles über eine Laufgröße, was das Gitter braucht.
#[derive(Debug, Clone)]
struct Laufplan {
    /// Das Teilnetz: Schlüssel des Plans und seines gelösten Gitters.
    netz: Teilnetz,
    lauf: LaufId,
    name: String,
    /// Größe der Laufgröße.
    x: GroesseId,
    felder: HashMap<GroesseId, Feldinfo>,
    /// Freier Wert je Zustand (Wert am Anfang).
    zustaende: Vec<GroesseId>,
    /// Je Verlauf mit Ableitung: Zustand der höchsten Ableitung darunter.
    oben: Vec<usize>,
    /// Anzahl algebraischer Verläufe.
    alg: usize,
    /// Erste Position der Punktplätze in der erweiterten Belegung.
    basis: usize,
    /// Feldblöcke als `links - rechts`, je Abschnitt gewählt.
    bloecke: Vec<(BlockId, Blockformel)>,
    /// Stellen: 0 = untere Grenze, 1 = obere, dann weitere.
    stellen: Vec<Ausdruck>,
    /// Block, der eine Stelle zuerst nennt (für Meldungen).
    stellen_block: Vec<String>,
    /// Je Stelle: ein Knick (Fallwechsel, Stützstelle einer Kennlinie), der außerhalb des
    /// Bereichs nicht stört.
    stellen_knick: Vec<bool>,
    spruenge: Vec<Sprungplan>,
    kennstellen: Vec<Kennstelle>,
}

impl Laufplan {
    fn ny(&self) -> usize {
        self.zustaende.len()
    }

    fn nf(&self) -> usize {
        self.oben.len()
    }

    fn breite(&self) -> usize {
        1 + self.ny() + self.nf() + self.alg
    }

    /// Spalten je Intervall: Zustände am Knoten, Steigungen und algebraische Werte je Stufe.
    fn je_intervall(&self) -> usize {
        self.ny() + STUFEN * (self.ny() + self.alg)
    }

    fn spalte_y(&self, i: usize, s: usize) -> usize {
        i * self.je_intervall() + s
    }

    fn spalte_k(&self, i: usize, q: usize, s: usize) -> usize {
        i * self.je_intervall() + self.ny() + q * self.ny() + s
    }

    fn spalte_z(&self, i: usize, q: usize, a: usize) -> usize {
        i * self.je_intervall() + self.ny() * (1 + STUFEN) + q * self.alg + a
    }

    fn gitterspalten(&self, intervalle: usize) -> usize {
        intervalle * self.je_intervall() + self.ny()
    }

    /// Lokaler Platz eines Verlaufs in der Ableitung `m`.
    fn platz(&self, feld: GroesseId, m: u8, block: &str) -> Result<usize, RechenFehler> {
        let spaeter = || {
            RechenFehler::Verlauf(Verlaufsgrund::KommtSpaeter {
                block: block.to_owned(),
                was: Spaeter::HoehereAbleitung,
            })
        };
        match self.felder.get(&feld).copied() {
            Some(Feldinfo::Zustand {
                erster,
                ordnung,
                oben,
            }) => match m.cmp(&ordnung) {
                std::cmp::Ordering::Less => Ok(1 + erster + usize::from(m)),
                std::cmp::Ordering::Equal => Ok(1 + self.ny() + oben),
                std::cmp::Ordering::Greater => Err(spaeter()),
            },
            Some(Feldinfo::Alg(a)) if m == 0 => Ok(1 + self.ny() + self.nf() + a),
            Some(Feldinfo::Alg(_)) => Err(spaeter()),
            None => Err(RechenFehler::intern()),
        }
    }
}

/// Das Netz einer Laufgröße: je Abschnitt die Anteile seiner Knoten (`0 = τ_0 < … < τ_m =
/// 1`). Ein Knoten liegt bei `x = p_k + τ (p_{k+1} - p_k)`; bewegt sich eine Bruchstelle,
/// wandert er mit.
#[derive(Debug, Clone, PartialEq)]
struct Netz {
    anteile: Vec<Vec<f64>>,
    /// Je Intervall: Abschnitt, `τ` am Anfang, `Δτ`.
    flach: Vec<(usize, f64, f64)>,
    /// Erstes Intervall je Abschnitt, zuletzt die Zahl der Intervalle.
    start: Vec<usize>,
    verfahren: Verfahren,
}

impl Netz {
    /// `je` gleiche Intervalle in jedem von `abschnitte` Abschnitten.
    fn gleich(abschnitte: usize, je: usize) -> Self {
        let je = je.max(1);
        let teile: Vec<f64> = (0..=je).map(|j| anzahl(j) / anzahl(je)).collect();
        Self::aus(vec![teile; abschnitte], Verfahren::Gauss)
    }

    fn aus(anteile: Vec<Vec<f64>>, verfahren: Verfahren) -> Self {
        let mut flach = Vec::new();
        let mut start = Vec::with_capacity(anteile.len() + 1);
        for (k, a) in anteile.iter().enumerate() {
            start.push(flach.len());
            for w in a.windows(2) {
                if let [t0, t1] = w {
                    flach.push((k, *t0, t1 - t0));
                }
            }
        }
        start.push(flach.len());
        Self {
            anteile,
            flach,
            start,
            verfahren,
        }
    }

    fn intervalle(&self) -> usize {
        self.flach.len()
    }

    /// Knoten der Bruchstelle `k` (der Anfang ihres Abschnitts, die letzte am Ende).
    fn knoten(&self, k: usize) -> Option<usize> {
        self.start.get(k).copied()
    }

    /// Teilt jedes Intervall, dessen geschätzter Fehler über dem Ziel liegt, in gleiche
    /// Teile; ihre Zahl folgt aus der Ordnung vier des Fehlers zwischen den Knoten.
    fn verfeinere(&self, fehler: &[f64], wurzel: bool) -> Option<Self> {
        let mut anteile = Vec::with_capacity(self.anteile.len());
        for k in 0..self.anteile.len() {
            let mut a = vec![0.0];
            for i in self.knoten(k)?..self.knoten(k + 1)? {
                let &(_, t0, dt) = self.flach.get(i)?;
                let teile = teilung(*fehler.get(i)?, wurzel);
                for j in 1..=teile {
                    a.push(if j == teile {
                        t0 + dt
                    } else {
                        t0 + dt * anzahl(j) / anzahl(teile)
                    });
                }
            }
            if let Some(letzte) = a.last_mut() {
                *letzte = 1.0;
            }
            anteile.push(a);
        }
        Some(Self::aus(anteile, self.verfahren))
    }

    /// Bruchstelle, die am Knoten liegt (innen: Anfang eines Abschnitts).
    fn bruch_am_knoten(&self, knoten: usize) -> Option<usize> {
        self.start.iter().position(|&s| s == knoten)
    }
}

/// In wie viele Teile ein Intervall mit dem geschätzten Fehler `e` zerfällt; `wurzel` nach
/// der Ordnung ½ statt vier ([`WURZEL_AB_RUNDE`]).
fn teilung(e: f64, wurzel: bool) -> usize {
    if e.is_nan() || e > GENAUIGKEIT {
        let ziel = if e.is_finite() {
            let ordnung = if wurzel { 2.0 } else { 0.25 };
            1.2 * (e / GENAUIGKEIT).powf(ordnung)
        } else {
            anzahl(HOECHSTE_TEILUNG)
        };
        let mut n = 2;
        while anzahl(n) < ziel && n < HOECHSTE_TEILUNG {
            n += 1;
        }
        n
    } else {
        1
    }
}

/// Ein Intervall des Netzes an einem Stand.
#[derive(Debug, Clone, Copy)]
struct Intervall {
    abschnitt: usize,
    /// Anfang und Breite.
    x: f64,
    h: f64,
    /// Anteil am Anfang und Breite in bezogenen Koordinaten.
    tau: f64,
    dtau: f64,
}

/// Lage des Gitters einer Laufgröße an einem Stand.
#[derive(Debug, Clone)]
struct Geometrie {
    /// Bruchstellen aufsteigend.
    p: Vec<f64>,
    /// Ableitung jeder Bruchstelle nach den Schwanzspalten (nur beim Lösen).
    dp: Vec<Vec<(usize, f64)>>,
    netz: Arc<Netz>,
}

impl Geometrie {
    fn intervalle(&self) -> usize {
        self.netz.intervalle()
    }

    fn spanne(&self) -> f64 {
        match (self.p.first(), self.p.last()) {
            (Some(a), Some(b)) => b - a,
            _ => 0.0,
        }
    }

    fn intervall(&self, i: usize) -> Option<Intervall> {
        let &(k, tau, dtau) = self.netz.flach.get(i)?;
        let a = *self.p.get(k)?;
        let b = *self.p.get(k + 1)?;
        Some(Intervall {
            abschnitt: k,
            x: a + tau * (b - a),
            h: dtau * (b - a),
            tau,
            dtau,
        })
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "kleine Zählwerte (Intervalle) als Zahl"
)]
fn anzahl(n: usize) -> f64 {
    n as f64
}

/// Die Ordnung der Bruchstellen einer Laufgröße: je Stelle ihr Platz.
#[derive(Debug, Clone)]
struct Lage {
    /// Platz jeder Stelle des Plans unter den Bruchstellen.
    platz: Vec<usize>,
    /// Je Kennstelle ihre Bruchstelle, wenn sie ein Knoten ist.
    kenn: Vec<Option<usize>>,
    /// Je Bruchstelle, wer sie trägt.
    traeger: Vec<Traeger>,
    netz: Arc<Netz>,
}

impl Lage {
    /// Anteile der Kennstellen, die Knoten sind.
    fn kennanteile(&self) -> Vec<Option<f64>> {
        self.kenn
            .iter()
            .map(|b| match b.and_then(|b| self.traeger.get(b)) {
                Some(Traeger::Kenn { anteil, .. }) => Some(*anteil),
                _ => None,
            })
            .collect()
    }
}

/// Ein gelöstes Gitter.
#[derive(Debug, Clone)]
pub(crate) struct Gitterloesung {
    lage: Lage,
    geometrie: Geometrie,
    werte: Vec<f64>,
}

/// Eine Kennzahl, die eine Zeile aus einem Verlauf liest.
#[derive(Debug, Clone)]
enum Kennzahl {
    Stelle {
        plan: usize,
        formel: Formel,
        stelle: usize,
    },
    Extrem {
        plan: usize,
        formel: Formel,
        art: Kennart,
        kennstelle: Option<usize>,
    },
    Integral {
        plan: usize,
        formel: Formel,
        von: usize,
        bis: usize,
    },
    Erste {
        plan: usize,
        formel: Formel,
        schwelle: Schwelle,
        kennstelle: Option<usize>,
    },
    Sprung {
        plan: usize,
        freiheit: GroesseId,
    },
}

impl Kennzahl {
    fn plan(&self) -> usize {
        match self {
            Self::Stelle { plan, .. }
            | Self::Extrem { plan, .. }
            | Self::Integral { plan, .. }
            | Self::Erste { plan, .. }
            | Self::Sprung { plan, .. } => *plan,
        }
    }
}

/// Eine Zeile eines Teils mit Verlauf: `links - rechts` über Größen und Kennzahlen.
#[derive(Debug, Clone)]
struct Teilzeile {
    /// Block, aus dem die Zeile stammt.
    block: Blockkennung,
    formel: Formel,
    /// Eine Rand- oder Übergangsbedingung: liest nur Stellenwerte und Sprünge.
    bedingung: bool,
}

/// Ein übersetzter Teil mit Bedingungen an Verläufe.
#[derive(Debug, Clone)]
struct Feldteil {
    zeilen: Vec<Teilzeile>,
    kennzahlen: Vec<Kennzahl>,
    /// Position der ersten Kennzahl in der erweiterten Belegung.
    basis: usize,
    /// Pläne, die der Teil liest.
    plaene: Vec<usize>,
}

/// Alles, was eine Frage mit Verläufen zum Rechnen braucht; einmal je Ort übersetzt.
#[derive(Debug, Clone)]
pub(crate) struct Feldrechnung {
    plaene: Vec<Laufplan>,
    /// Erweiterter Index: Größen des Orts, Punktplätze, Kennzahlen.
    index: HashMap<GroesseId, usize>,
    /// Länge der erweiterten Belegung.
    laenge: usize,
    /// Übersetzte Teile mit Verlauf, nach Nummer des Teils.
    teile: HashMap<usize, Feldteil>,
}

/// Ein Wert an einer Stelle im Intervall mit seinen Ableitungen nach den Gitterspalten.
#[derive(Debug, Clone)]
struct Punkt {
    /// Werte der Plätze (x, Zustände, höchste Ableitungen, algebraische).
    werte: Vec<f64>,
    /// Intervall, Breite und Basis am Punkt (für die Gitterspalten der Plätze).
    intervall: usize,
    h: f64,
    basis: Basis,
    /// Je Platz: Ableitung nach der Intervallbreite `h`.
    dh: Vec<f64>,
    /// Je Platz: Ableitung nach `t`.
    ddt: Vec<f64>,
    /// Abschnitt, Breite in bezogenen Koordinaten, Ableitungen von `x` nach den Bruchstellen
    /// `k` und `k + 1`.
    abschnitt: usize,
    dtau: f64,
    dx_dp: (f64, f64),
}

/// Gitterspalten eines Platzes am Punkt: höchstens ein Knoten und die Stufen.
#[derive(Debug, Clone, Copy)]
struct Spalten {
    liste: [(usize, f64); STUFEN + 1],
    n: usize,
}

impl Spalten {
    fn schiebe(&mut self, spalte: usize, faktor: f64) {
        if let Some(e) = self.liste.get_mut(self.n) {
            *e = (spalte, faktor);
            self.n += 1;
        }
    }

    fn iter(&self) -> impl Iterator<Item = &(usize, f64)> {
        self.liste.iter().take(self.n)
    }
}

/// Gradient über die Spalten des Systems.
type Gradient = Vec<(usize, f64)>;

/// Was beim Lösen eines Teils aktiv ist.
#[derive(Debug, Clone)]
struct Aufbau {
    /// Aktive Pläne mit der ersten Spalte ihres Gitters.
    aktiv: Vec<(usize, usize)>,
    gitter: usize,
    /// Schwanzspalten: Sprunghöhen (Freiheit) und skalare Unbekannte (dichter Index).
    schwanz: Vec<Schwanzspalte>,
    /// Dichter Index jeder Schwanzgröße auf ihre Spalte.
    spalte_von: HashMap<usize, usize>,
    /// Je aktivem Plan: welche Kennstellen beim Lösen Knoten werden können (ihre Größen sind
    /// bekannt oder Unbekannte dieses Teils).
    nutzbar: HashMap<usize, Vec<bool>>,
    /// Nur für Ableitungen (Einfluss): feste Pläne, deren Gitter als Eingang zählt, mit
    /// der ersten Spalte ihres Gitters hinter dem Schwanz.
    eingang: Vec<(usize, usize)>,
    /// Bedingungen (Nummer der Zeile im Teil), die beim Projizieren zu den äußeren Zeilen
    /// zählen ([`Ort::teile_auf`]).
    aussen: HashSet<usize>,
}

#[derive(Debug, Clone, Copy)]
enum Schwanzspalte {
    /// Sprunghöhe, linear.
    Sprung { index: usize },
    /// Skalare Unbekannte in `u`.
    Skalar { index: usize },
}

impl Schwanzspalte {
    fn index(self) -> usize {
        match self {
            Self::Sprung { index } | Self::Skalar { index } => index,
        }
    }
}

/// Stand eines Teils beim Lösen: Werte des Gitters und der Orte.
#[derive(Debug, Clone)]
struct Stand {
    /// Gitterwerte der aktiven Pläne hintereinander.
    gitter: Vec<f64>,
    /// Geometrie und Lage je Plan (aktiv aus dem Stand, fest aus der Lösung).
    geometrie: HashMap<usize, Geometrie>,
}

/// Ausgewertete Zeilen eines Teils.
#[derive(Debug, Clone)]
struct Auswertung {
    reste: Vec<f64>,
    groessen: Vec<f64>,
    zeilen: Vec<Gradient>,
    /// Woher jede Zeile stammt (für die Waage des Einflusses).
    herkunft: Vec<Herkunft>,
}

/// Herkunft einer Zeile des diskreten Systems.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Herkunft {
    /// Kinematik oder Stetigkeit eines Zustands eines Plans.
    Zustand { plan: usize, zustand: usize },
    /// Ein Feldblock an einer Stufe (Nummer im Plan).
    Feldblock { plan: usize, block: usize },
    /// Eine Zeile des Teils (Nummer im Teil).
    Teil(usize),
    /// Eine Zeile des Vorlaufs.
    Vorlauf,
}

// ---------------------------------------------------------------------------------------
// Übersetzen

fn spaeter(block: &str, was: Spaeter) -> RechenFehler {
    RechenFehler::Verlauf(Verlaufsgrund::KommtSpaeter {
        block: block.to_owned(),
        was,
    })
}

/// Bildet einen Ausdruck Knoten für Knoten ab; `f` entscheidet zuerst.
fn abbilde(
    a: &Ausdruck,
    f: &mut dyn FnMut(&Ausdruck) -> Result<Option<Ausdruck>, RechenFehler>,
) -> Result<Ausdruck, RechenFehler> {
    if let Some(neu) = f(a)? {
        return Ok(neu);
    }
    let mut b = |x: &Ausdruck| abbilde(x, f).map(Box::new);
    Ok(match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_)
        | Ausdruck::Feld(_) => a.clone(),
        Ausdruck::Neg(x) => Ausdruck::Neg(b(x)?),
        Ausdruck::Add(x, y) => Ausdruck::Add(b(x)?, b(y)?),
        Ausdruck::Sub(x, y) => Ausdruck::Sub(b(x)?, b(y)?),
        Ausdruck::Mul(x, y) => Ausdruck::Mul(b(x)?, b(y)?),
        Ausdruck::Div(x, y) => Ausdruck::Div(b(x)?, b(y)?),
        Ausdruck::Pot(x, y) => Ausdruck::Pot(b(x)?, b(y)?),
        Ausdruck::Fkt(fk, x) => Ausdruck::Fkt(*fk, b(x)?),
        Ausdruck::Extrem(e, x, y) => Ausdruck::Extrem(*e, b(x)?, b(y)?),
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => Ausdruck::Zweig {
            links: b(links)?,
            rechts: b(rechts)?,
            dann: b(dann)?,
            sonst: b(sonst)?,
        },
        Ausdruck::Umgerechnet {
            innen,
            faktor,
            versatz,
        } => Ausdruck::Umgerechnet {
            innen: b(innen)?,
            faktor: *faktor,
            versatz: *versatz,
        },
    })
}

/// Das Teilnetz der Verläufe in einem Ausdruck (ohne Verlauf das der gelesenen Laufgröße).
fn netz_in(modell: &crate::Modell, a: &Ausdruck) -> Option<Teilnetz> {
    modell.feldsystem().netz_in(modell.laeufe(), a)
}

/// Die Laufgröße der Verläufe in einem Ausdruck.
fn lauf_in(modell: &crate::Modell, a: &Ausdruck) -> Option<LaufId> {
    let mut gefunden = None;
    let mut suche = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
        let g = match x {
            Ausdruck::Groesse(g) => Some(*g),
            Ausdruck::Feld(k) => match &**k {
                Feldknoten::Ableitung { feld, .. } | Feldknoten::Sprung { feld, .. } => Some(*feld),
                _ => None,
            },
            _ => None,
        };
        if gefunden.is_none()
            && let Some(rolle) = g.and_then(|g| modell.feldrolle(g))
        {
            gefunden = Some(rolle.lauf());
        }
        if let Ausdruck::Feld(k) = x {
            for t in k.teile() {
                if gefunden.is_none() {
                    gefunden = lauf_in(modell, t);
                }
            }
        }
        Ok(None)
    };
    let _ = abbilde(a, &mut suche);
    gefunden
}

/// Was ein Fallvergleich für die Laufgröße bedeutet.
enum Knick {
    /// `x < a` (auch umgekehrt): ein Wechsel bei `a`.
    An(Ausdruck),
    /// Ein Vergleich ohne `x` und ohne Verlauf: überall gleich.
    Ohne,
}

/// Die Stelle eines Fallvergleichs über der Laufgröße `x`; `None` für einen Vergleich über
/// einen Verlauf oder mit `x` in einem Ausdruck.
fn knickstelle(
    modell: &crate::Modell,
    x: GroesseId,
    links: &Ausdruck,
    rechts: &Ausdruck,
) -> Option<Knick> {
    let ist_x = |a: &Ausdruck| punktziel(a) == Some((x, 0));
    let frei = |a: &Ausdruck| !a.groessen().contains(&x) && lauf_in(modell, a).is_none();
    if ist_x(links) && frei(rechts) {
        Some(Knick::An(rechts.clone()))
    } else if ist_x(rechts) && frei(links) {
        Some(Knick::An(links.clone()))
    } else if frei(links) && frei(rechts) {
        Some(Knick::Ohne)
    } else {
        None
    }
}

/// Ein Verlaufswert in SI an einem Punktplatz: `w`, `der(w, n)` oder die Laufgröße, auch
/// mit Umrechnung in SI.
fn punktziel(a: &Ausdruck) -> Option<(GroesseId, u8)> {
    let innen = match a {
        Ausdruck::Umgerechnet { innen, .. } => &**innen,
        andere => andere,
    };
    match innen {
        Ausdruck::Groesse(g) => Some((*g, 0)),
        Ausdruck::Feld(k) => match &**k {
            Feldknoten::Ableitung { feld, ordnung, .. } => Some((*feld, ordnung.get())),
            _ => None,
        },
        _ => None,
    }
}

impl Feldrechnung {
    /// Übersetzt die Verläufe einer Frage. `n_ort` ist die Zahl der Größen des Orts.
    #[expect(
        clippy::too_many_lines,
        reason = "Pläne, Stellen, Sprünge und Teile in einem Gang über die Frage"
    )]
    pub(crate) fn neu(
        frage: &GepruefteFrage<'_>,
        ort_index: &HashMap<GroesseId, usize>,
        wahl: &dyn Fn(AuswahlId) -> Option<usize>,
    ) -> Result<Self, RechenFehler> {
        let modell = frage.modell();
        let system = modell.feldsystem();
        let mut index = ort_index.clone();
        let mut laenge = ort_index.len();
        let mut plaene = Vec::new();
        for (netz, stufen) in frage.bedarf().netze() {
            let netzsystem = system.netz(netz).ok_or(RechenFehler::intern())?;
            let l = netzsystem.lauf();
            // Nur die Stufen, die die Frage braucht: Verläufe dahinter rechnet sie nicht.
            let ausschnitt = system
                .ausschnitt(netz, stufen)
                .ok_or(RechenFehler::intern())?;
            let lauf = modell.laeufe().lauf(l).ok_or(RechenFehler::intern())?;
            let spanne = lauf.spanne().ok_or_else(|| {
                RechenFehler::Verlauf(Verlaufsgrund::OhneSpanne {
                    lauf: modell.name_oder_kennung(lauf.groesse()),
                })
            })?;
            let mut felder = HashMap::new();
            let mut zustaende = Vec::new();
            let mut oben = Vec::new();
            let mut alg = 0;
            for &(feld, ordnung) in ausschnitt.felder() {
                if ordnung == 0 {
                    felder.insert(feld, Feldinfo::Alg(alg));
                    alg += 1;
                } else {
                    let erster = zustaende.len();
                    for m in 0..ordnung {
                        let id = netzsystem
                            .freiheiten()
                            .iter()
                            .copied()
                            .find(|&id| {
                                system.freiheit(id)
                                    == Some(Feldfreiheit::Zustand {
                                        netz,
                                        feld,
                                        ableitung: m,
                                    })
                            })
                            .ok_or(RechenFehler::intern())?;
                        zustaende.push(id);
                    }
                    felder.insert(
                        feld,
                        Feldinfo::Zustand {
                            erster,
                            ordnung,
                            oben: oben.len(),
                        },
                    );
                    oben.push(erster + usize::from(ordnung) - 1);
                }
            }
            let mut plan = Laufplan {
                netz,
                lauf: l,
                name: modell.name_oder_kennung(lauf.groesse()),
                x: lauf.groesse(),
                felder,
                zustaende,
                oben,
                alg,
                basis: laenge,
                bloecke: Vec::new(),
                stellen: vec![spanne.von().clone(), spanne.bis().clone()],
                stellen_block: vec![String::new(), String::new()],
                stellen_knick: vec![false, false],
                spruenge: Vec::new(),
                kennstellen: Vec::new(),
            };
            for o in 0..plan.breite() {
                index.insert(
                    platz_id(laenge + o).ok_or(RechenFehler::intern())?,
                    laenge + o,
                );
            }
            laenge += plan.breite();
            for &b in ausschnitt.feldbloecke() {
                let block = modell.block(b).ok_or(RechenFehler::intern())?;
                let name = modell.blockname_oder_kennung(b);
                let n_ort = ort_index.len();
                let formel = |plan: &Laufplan, a: &Ausdruck| {
                    Self::punktformel(modell, plan, &index, n_ort, a, &name)
                };
                let differenz = |l: &Ausdruck, r: &Ausdruck| {
                    Ausdruck::Sub(Box::new(l.clone()), Box::new(r.clone()))
                };
                let blockformel = match block.inhalt() {
                    Inhalt::Gleichung { links, rechts } => {
                        Blockformel::Eine(formel(&plan, &differenz(links, rechts))?)
                    }
                    Inhalt::Faelle(faelle) => {
                        let mut liste = Vec::with_capacity(faelle.faelle().len());
                        let moeglich = frage
                            .moegliche_faelle(Blockkennung::Modell(b))
                            .map(|(_, nummern)| nummern);
                        for (nummer, fall) in faelle.faelle().iter().enumerate() {
                            let trifft = fall
                                .bedingung()
                                .wahl_trifft(&|a| wahl(a))
                                .ok_or(RechenFehler::intern())?
                                && moeglich.as_ref().is_none_or(|m| m.contains(&nummer));
                            if !trifft {
                                // Gilt am Ort nie; bei fester Wahl gehören seine Größen
                                // nicht zur Frage.
                                liste.push((
                                    trifft,
                                    Vec::new(),
                                    formel(&plan, &Ausdruck::Zahl(0.0))?,
                                ));
                                continue;
                            }
                            let mut vergleiche = Vec::new();
                            for v in fall.bedingung().vergleiche() {
                                let stelle = knickstelle(modell, plan.x, &v.links, &v.rechts)
                                    .ok_or_else(|| spaeter(&name, Spaeter::Faelle))?;
                                if let Knick::An(an) = stelle {
                                    plan.stelle(an, &name, true);
                                }
                                vergleiche.push(Punktvergleich {
                                    links: formel(&plan, &v.links)?,
                                    art: v.art,
                                    rechts: formel(&plan, &v.rechts)?,
                                });
                            }
                            let f = formel(&plan, &differenz(fall.links(), fall.rechts()))?;
                            liste.push((trifft, vergleiche, f));
                        }
                        Blockformel::Faelle(liste)
                    }
                    Inhalt::Kennlinie(k) => {
                        if k.x() != plan.x {
                            return Err(spaeter(&name, Spaeter::Kennlinie));
                        }
                        let mut formeln = Vec::with_capacity(k.segmente());
                        for seg in 0..k.segmente() {
                            let ((x0, y0), _) = k.enden(seg).ok_or(RechenFehler::intern())?;
                            let m = k.steigung(seg).ok_or(RechenFehler::intern())?;
                            let gerade = Ausdruck::Add(
                                Box::new(Ausdruck::Zahl(y0)),
                                Box::new(Ausdruck::Mul(
                                    Box::new(Ausdruck::Zahl(m)),
                                    Box::new(Ausdruck::Sub(
                                        Box::new(Ausdruck::Groesse(plan.x)),
                                        Box::new(Ausdruck::Zahl(x0)),
                                    )),
                                )),
                            );
                            formeln.push(formel(
                                &plan,
                                &differenz(&Ausdruck::Groesse(k.y()), &gerade),
                            )?);
                        }
                        for &x in k.stellen() {
                            plan.stelle(Ausdruck::Zahl(x), &name, true);
                        }
                        Blockformel::Kennlinie {
                            stellen: k.stellen().to_vec(),
                            formeln,
                        }
                    }
                    _ => return Err(RechenFehler::intern()),
                };
                plan.bloecke.push((b, blockformel));
            }
            plaene.push(plan);
        }
        let mut aus = Self {
            plaene,
            index,
            laenge,
            teile: HashMap::new(),
        };
        // Stellen und Sprünge aus allen Blöcken mit Bezug: Teile und Nachweise.
        let mut bezug: Vec<Blockkennung> = frage.teile().iter().flat_map(Teil::bloecke).collect();
        bezug.extend(frage.nachweise().iter().copied());
        for &block in &bezug {
            let Blockkennung::Modell(b) = block else {
                continue;
            };
            if !matches!(system.blockart(b), Blockart::Bezug(_)) {
                continue;
            }
            let name = modell.blockname_oder_kennung(b);
            let mut sprung_nr: HashMap<GroesseId, usize> = HashMap::new();
            for formel in formeln_von(frage, block) {
                aus.sammle_stellen(frage, b, &name, formel, &mut sprung_nr)?;
            }
        }
        // Teile mit Bezug.
        let n_ort = ort_index.len();
        for (nr, teil) in frage.teile().iter().enumerate() {
            let hat_bezug = teil.bloecke().any(|b| match b {
                Blockkennung::Modell(b) => matches!(system.blockart(b), Blockart::Bezug(_)),
                Blockkennung::Zusatz(_) => false,
            });
            if hat_bezug {
                let feldteil = aus.uebersetze_teil(frage, teil, n_ort)?;
                aus.teile.insert(nr, feldteil);
            }
        }
        // Kennstellen der Nachweise, damit ihre Werte und Orte Knoten sind.
        for &block in frage.nachweise() {
            let Blockkennung::Modell(b) = block else {
                continue;
            };
            if !matches!(
                system.blockart(b),
                Blockart::Bezug(_) | Blockart::Feldblock(_)
            ) {
                continue;
            }
            if let Some(Seiten::Ungleichung(links, rechts)) = frage.seiten(block) {
                let name = modell.blockname_oder_kennung(b);
                aus.melde_nachweis(modell, n_ort, &name, links, rechts)?;
            }
        }
        Ok(aus)
    }

    /// Ungünstigste Stelle eines Nachweises für alle Stellen als Kennstelle: das Extrem
    /// der Seite mit Verlauf, wenn die andere keinen hat (bei fester anderer Seite liegt
    /// das größte `links / rechts` wie das größte `links - rechts` beim größten `links`
    /// bzw. kleinsten `rechts`). Liest eine Seite beide, sucht [`Self::seiten`] ohne Knoten.
    fn ungunst(
        modell: &crate::Modell,
        links: &Ausdruck,
        rechts: &Ausdruck,
    ) -> Option<(Kennziel, Ausdruck)> {
        match (lauf_in(modell, links), lauf_in(modell, rechts)) {
            (Some(_), None) => Some((Kennziel::Extrem(true), links.clone())),
            (None, Some(_)) => Some((Kennziel::Extrem(false), rechts.clone())),
            _ => None,
        }
    }

    /// Legt die Kennstellen eines Nachweises an: je `max`/`min`/`argmax`/`argmin`/`first`,
    /// und ohne Kennzahlen die ungünstigste Stelle.
    fn melde_nachweis(
        &mut self,
        modell: &crate::Modell,
        n_ort: usize,
        name: &str,
        links: &Ausdruck,
        rechts: &Ausdruck,
    ) -> Result<(), RechenFehler> {
        let mut gesucht: Vec<(Kennziel, Ausdruck)> = Vec::new();
        if hat_kennzahl(links) || hat_kennzahl(rechts) {
            let mut suche = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
                if let Ausdruck::Feld(k) = x {
                    match &**k {
                        Feldknoten::Kennwert { art, verlauf } => {
                            gesucht
                                .push((Kennziel::Extrem(art.sucht_groesstes()), verlauf.clone()));
                        }
                        Feldknoten::Erste {
                            links,
                            schwelle,
                            rechts,
                        } => gesucht.push((
                            Kennziel::Erste(*schwelle),
                            Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone())),
                        )),
                        Feldknoten::Stelle { .. }
                        | Feldknoten::Integral { .. }
                        | Feldknoten::Sprung { .. }
                        | Feldknoten::Abtastung { .. }
                        | Feldknoten::Ableitung { .. } => {}
                    }
                    return Ok(Some(x.clone()));
                }
                Ok(None)
            };
            abbilde(links, &mut suche)?;
            abbilde(rechts, &mut suche)?;
        } else if let Some(u) = Self::ungunst(modell, links, rechts) {
            gesucht.push(u);
        }
        for (ziel, quelle) in gesucht {
            let Some(n) = netz_in(modell, &quelle) else {
                continue;
            };
            let Some(plan) = self.plaene.iter_mut().find(|p| p.netz == n) else {
                continue;
            };
            if plan.kennstelle(ziel, &quelle).is_some() {
                continue;
            }
            let formel = Self::punktformel(modell, plan, &self.index, n_ort, &quelle, name)?;
            plan.kennstellen.push(Kennstelle {
                ziel,
                quelle,
                formel,
                block: name.to_owned(),
            });
        }
        Ok(())
    }

    /// Sammelt Stellen und Sprünge eines Bezugsblocks in die Pläne.
    fn sammle_stellen(
        &mut self,
        frage: &GepruefteFrage<'_>,
        block: BlockId,
        name: &str,
        a: &Ausdruck,
        sprung_nr: &mut HashMap<GroesseId, usize>,
    ) -> Result<(), RechenFehler> {
        let modell = frage.modell();
        let mut gefunden: Vec<(Teilnetz, Ausdruck, Option<GroesseId>)> = Vec::new();
        let mut suche = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
            let Ausdruck::Feld(k) = x else {
                return Ok(None);
            };
            let Some(l) = netz_in(modell, x) else {
                return Ok(Some(x.clone()));
            };
            match &**k {
                Feldknoten::Stelle { an, .. } => gefunden.push((l, an.clone(), None)),
                Feldknoten::Sprung { feld, an } => gefunden.push((l, an.clone(), Some(*feld))),
                Feldknoten::Integral {
                    grenzen: Some((a, b)),
                    ..
                } => {
                    gefunden.push((l, a.clone(), None));
                    gefunden.push((l, b.clone(), None));
                }
                Feldknoten::Integral { grenzen: None, .. }
                | Feldknoten::Kennwert { .. }
                | Feldknoten::Erste { .. }
                | Feldknoten::Abtastung { .. }
                | Feldknoten::Ableitung { .. } => {}
            }
            Ok(Some(x.clone()))
        };
        abbilde(a, &mut suche)?;
        let system = modell.feldsystem();
        for (l, an, sprung) in gefunden {
            let Some(p) = self.plaene.iter().position(|p| p.netz == l) else {
                continue;
            };
            let plan = self.plaene.get_mut(p).ok_or(RechenFehler::intern())?;
            if an.groessen().contains(&plan.x) {
                return Err(spaeter(name, Spaeter::LaufendesIntegral));
            }
            let stelle = plan.stelle(an, name, false);
            if let Some(feld) = sprung {
                let nr = sprung_nr.entry(feld).or_insert(0);
                let freiheit = system
                    .netz(l)
                    .ok_or(RechenFehler::intern())?
                    .freiheiten()
                    .iter()
                    .copied()
                    .filter(|&id| {
                        system.freiheit(id)
                            == Some(Feldfreiheit::Sprung {
                                netz: l,
                                feld,
                                block,
                            })
                    })
                    .nth(*nr)
                    .ok_or(RechenFehler::intern())?;
                *nr += 1;
                let Some(Feldinfo::Zustand { erster, .. }) = plan.felder.get(&feld).copied() else {
                    return Err(RechenFehler::intern());
                };
                if !plan.spruenge.iter().any(|s| s.freiheit == freiheit) {
                    plan.spruenge.push(Sprungplan {
                        freiheit,
                        zustand: erster,
                        stelle,
                    });
                }
            }
        }
        Ok(())
    }

    /// Übersetzt einen Ausdruck über Verläufe einer Laufgröße in eine Formel über Punktplätze.
    fn punktformel(
        modell: &crate::Modell,
        plan: &Laufplan,
        index: &HashMap<GroesseId, usize>,
        n_ort: usize,
        a: &Ausdruck,
        block: &str,
    ) -> Result<Formel, RechenFehler> {
        let mut ersetze = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
            if let Some((g, m)) = punktziel(x) {
                let lokal = match modell.feldrolle(g) {
                    Some(Feldrolle::Laufgroesse(l)) if l == plan.lauf => Some(0),
                    Some(Feldrolle::Feld(l)) if l == plan.lauf => Some(plan.platz(g, m, block)?),
                    Some(_) => return Err(RechenFehler::intern()),
                    None => None,
                };
                if let Some(o) = lokal {
                    let id = platz_id(plan.basis + o).ok_or(RechenFehler::intern())?;
                    return Ok(Some(Ausdruck::Groesse(id)));
                }
            }
            if matches!(x, Ausdruck::Feld(_)) {
                return Err(spaeter(block, Spaeter::Verschachtelt));
            }
            Ok(None)
        };
        let uebersetzt = abbilde(a, &mut ersetze)?;
        Self::formel(&uebersetzt, index, n_ort, |p| {
            (p >= plan.basis && p < plan.basis + plan.breite())
                .then(|| Platz::Punkt(p - plan.basis))
        })
    }

    /// Formel mit Ableitungen nach jeder Größe; `platz` ordnet Positionen außerhalb des
    /// Orts ihren Platz zu.
    fn formel(
        a: &Ausdruck,
        index: &HashMap<GroesseId, usize>,
        n_ort: usize,
        platz: impl Fn(usize) -> Option<Platz>,
    ) -> Result<Formel, RechenFehler> {
        let mut ableitungen = Vec::new();
        for g in a.groessen() {
            let p = *index.get(&g).ok_or(RechenFehler::intern())?;
            let ziel = if p < n_ort {
                Platz::Skalar(p)
            } else {
                platz(p).ok_or(RechenFehler::intern())?
            };
            ableitungen.push((ziel, Programm::aus(&a.ableitung(g), index)?));
        }
        Ok(Formel {
            wert: Programm::aus(a, index)?,
            betrag: Programm::betrag(a, index)?,
            ableitungen,
        })
    }

    /// Übersetzt die Zeilen eines Teils mit Bezug auf Verläufe.
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Art von Zeile im Teil")]
    fn uebersetze_teil(
        &mut self,
        frage: &GepruefteFrage<'_>,
        teil: &Teil,
        n_ort: usize,
    ) -> Result<Feldteil, RechenFehler> {
        let modell = frage.modell();
        let basis = self.laenge;
        let mut kennzahlen: Vec<Kennzahl> = Vec::new();
        let mut roh: Vec<Ausdruck> = Vec::new();
        let mut bedingungen: Vec<bool> = Vec::new();
        for block in teil.bloecke() {
            let vorher = kennzahlen.len();
            let name = frage.blockname(block).to_string();
            let (links, rechts) = match frage.seiten(block).ok_or(RechenFehler::intern())? {
                Seiten::Gleichung(l, r) => (l.clone(), r.clone()),
                Seiten::Staerke(ports) => {
                    let bezug = super::bezugswerte(frage, block, ports)?;
                    super::staerke_gleichung(&bezug)
                }
                // Ein Fallblock, dessen Fall die festen Wahlen der Frage bestimmen (etwa
                // Randbedingungen je Lagerung), ist am Ort die Gleichung dieses Falls.
                Seiten::Faelle(_) => {
                    let fall = frage
                        .moegliche_faelle(block)
                        .and_then(|(faelle, nummern)| match nummern.as_slice() {
                            [n] => faelle.fall(*n),
                            _ => None,
                        })
                        .filter(|f| f.bedingung().vergleiche().is_empty())
                        .ok_or_else(|| spaeter(&name, Spaeter::Faelle))?;
                    (fall.links().clone(), fall.rechts().clone())
                }
                Seiten::Katalogspalte { .. }
                | Seiten::Kennlinie(_)
                | Seiten::Ungleichung(..)
                | Seiten::Keine => return Err(spaeter(&name, Spaeter::Faelle)),
            };
            let rest = Ausdruck::Sub(Box::new(links), Box::new(rechts));
            let mut fehler = None;
            let mut sprung_nr: HashMap<GroesseId, usize> = HashMap::new();
            let mut neue_kenn: Vec<(usize, Kennstelle)> = Vec::new();
            let mut ersetze = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
                let Ausdruck::Feld(k) = x else {
                    return Ok(None);
                };
                let l = netz_in(modell, x).ok_or(RechenFehler::intern())?;
                let plan_nr = self
                    .plaene
                    .iter()
                    .position(|p| p.netz == l)
                    .ok_or(RechenFehler::intern())?;
                let plan = self.plaene.get(plan_nr).ok_or(RechenFehler::intern())?;
                let stelle_von = |an: &Ausdruck| {
                    plan.stellen
                        .iter()
                        .position(|s| s == an)
                        .ok_or(RechenFehler::intern())
                };
                let formel =
                    |a: &Ausdruck| Self::punktformel(modell, plan, &self.index, n_ort, a, &name);
                let kennzahl = match &**k {
                    Feldknoten::Stelle { verlauf, an } => Kennzahl::Stelle {
                        plan: plan_nr,
                        formel: formel(verlauf)?,
                        stelle: stelle_von(an)?,
                    },
                    Feldknoten::Kennwert { art, verlauf } => {
                        let f = formel(verlauf)?;
                        let ziel = Kennziel::Extrem(art.sucht_groesstes());
                        let nr = melde_kennstelle(
                            plan,
                            plan_nr,
                            &mut neue_kenn,
                            ziel,
                            verlauf,
                            &f,
                            &name,
                        );
                        Kennzahl::Extrem {
                            plan: plan_nr,
                            formel: f,
                            art: *art,
                            kennstelle: Some(nr),
                        }
                    }
                    Feldknoten::Integral { verlauf, grenzen } => {
                        let (von, bis) = match grenzen {
                            Some((a, b)) => (stelle_von(a)?, stelle_von(b)?),
                            None => (0, 1),
                        };
                        Kennzahl::Integral {
                            plan: plan_nr,
                            formel: formel(verlauf)?,
                            von,
                            bis,
                        }
                    }
                    Feldknoten::Erste {
                        links,
                        schwelle,
                        rechts,
                    } => {
                        let quelle =
                            Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()));
                        let f = formel(&quelle)?;
                        let ziel = Kennziel::Erste(*schwelle);
                        let nr = melde_kennstelle(
                            plan,
                            plan_nr,
                            &mut neue_kenn,
                            ziel,
                            &quelle,
                            &f,
                            &name,
                        );
                        Kennzahl::Erste {
                            plan: plan_nr,
                            formel: f,
                            schwelle: *schwelle,
                            kennstelle: Some(nr),
                        }
                    }
                    Feldknoten::Sprung { feld, .. } => {
                        let Blockkennung::Modell(b) = block else {
                            return Err(RechenFehler::intern());
                        };
                        let nr = sprung_nr.entry(*feld).or_insert(0);
                        let system = modell.feldsystem();
                        let freiheit = system
                            .netz(l)
                            .ok_or(RechenFehler::intern())?
                            .freiheiten()
                            .iter()
                            .copied()
                            .filter(|&id| {
                                system.freiheit(id)
                                    == Some(Feldfreiheit::Sprung {
                                        netz: l,
                                        feld: *feld,
                                        block: b,
                                    })
                            })
                            .nth(*nr)
                            .ok_or(RechenFehler::intern())?;
                        *nr += 1;
                        Kennzahl::Sprung {
                            plan: plan_nr,
                            freiheit,
                        }
                    }
                    Feldknoten::Ableitung { .. } | Feldknoten::Abtastung { .. } => {
                        fehler = Some(RechenFehler::intern());
                        return Ok(Some(x.clone()));
                    }
                };
                let position = basis + kennzahlen.len();
                kennzahlen.push(kennzahl);
                Ok(Some(Ausdruck::Groesse(
                    platz_id(position).ok_or(RechenFehler::intern())?,
                )))
            };
            roh.push(abbilde(&rest, &mut ersetze)?);
            if let Some(f) = fehler {
                return Err(f);
            }
            for (plan_nr, k) in neue_kenn {
                self.plaene
                    .get_mut(plan_nr)
                    .ok_or(RechenFehler::intern())?
                    .kennstellen
                    .push(k);
            }
            let eigene = kennzahlen.get(vorher..).unwrap_or_default();
            bedingungen.push(
                !eigene.is_empty()
                    && eigene
                        .iter()
                        .all(|k| matches!(k, Kennzahl::Stelle { .. } | Kennzahl::Sprung { .. })),
            );
        }
        for k in 0..kennzahlen.len() {
            let id = platz_id(basis + k).ok_or(RechenFehler::intern())?;
            self.index.insert(id, basis + k);
        }
        self.laenge = basis + kennzahlen.len();
        let anzahl_kennzahlen = kennzahlen.len();
        let zeilen = roh
            .iter()
            .zip(bedingungen)
            .zip(teil.bloecke())
            .map(|((a, bedingung), block)| {
                Ok(Teilzeile {
                    block,
                    formel: Self::formel(a, &self.index, n_ort, |p| {
                        (p >= basis && p < basis + anzahl_kennzahlen)
                            .then(|| Platz::Kennzahl(p - basis))
                    })?,
                    bedingung,
                })
            })
            .collect::<Result<_, RechenFehler>>()?;
        let mut plaene: Vec<usize> = kennzahlen.iter().map(Kennzahl::plan).collect();
        plaene.sort_unstable();
        plaene.dedup();
        Ok(Feldteil {
            zeilen,
            kennzahlen,
            basis,
            plaene,
        })
    }

    /// Ob ein Teil Bedingungen an Verläufe hat.
    pub(crate) fn hat_teil(&self, nr: usize) -> bool {
        self.teile.contains_key(&nr)
    }

    /// Pläne ohne gelöstes Gitter.
    pub(crate) fn offene_plaene(&self, fest: &HashMap<Teilnetz, Gitterloesung>) -> Vec<usize> {
        self.plaene
            .iter()
            .enumerate()
            .filter(|(_, p)| !fest.contains_key(&p.netz))
            .map(|(nr, _)| nr)
            .collect()
    }
}

/// Nummer der Kennstelle `ziel` über `quelle` im Plan; neu angelegte sammelt `neue`.
fn melde_kennstelle(
    plan: &Laufplan,
    plan_nr: usize,
    neue: &mut Vec<(usize, Kennstelle)>,
    ziel: Kennziel,
    quelle: &Ausdruck,
    formel: &Formel,
    block: &str,
) -> usize {
    if let Some(nr) = plan.kennstelle(ziel, quelle) {
        return nr;
    }
    let eigene = neue.iter().filter(|(p, _)| *p == plan_nr);
    if let Some(nr) = eigene
        .clone()
        .position(|(_, k)| k.ziel == ziel && k.quelle == *quelle)
    {
        return plan.kennstellen.len() + nr;
    }
    let nr = plan.kennstellen.len() + eigene.count();
    neue.push((
        plan_nr,
        Kennstelle {
            ziel,
            quelle: quelle.clone(),
            formel: formel.clone(),
            block: block.to_owned(),
        },
    ));
    nr
}

impl Laufplan {
    /// Nummer der Stelle `an`, neu angelegt, wenn es sie noch nicht gibt. Eine Stelle, die
    /// auch anders als als Knick vorkommt, ist kein Knick.
    fn stelle(&mut self, an: Ausdruck, block: &str, knick: bool) -> usize {
        if let Some(s) = self.stellen.iter().position(|s| *s == an) {
            if !knick && let Some(k) = self.stellen_knick.get_mut(s) {
                *k = false;
            }
            return s;
        }
        self.stellen.push(an);
        self.stellen_block.push(block.to_owned());
        self.stellen_knick.push(knick);
        self.stellen.len() - 1
    }

    /// Je Feldblock und Abschnitt die Nummer der Formel, die dort gilt.
    fn waehle(
        &self,
        geo: &Geometrie,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<Vec<Vec<usize>>> {
        let abschnitte = geo.p.len().checked_sub(1)?;
        let mut aus = Vec::with_capacity(self.bloecke.len());
        for (_, b) in &self.bloecke {
            let mut je = Vec::with_capacity(abschnitte);
            for k in 0..abschnitte {
                let mitte = 0.5 * (geo.p.get(k)? + geo.p.get(k + 1)?);
                let nr = match b {
                    Blockformel::Eine(_) => 0,
                    Blockformel::Faelle(faelle) => {
                        *werte.get_mut(self.basis)? = mitte;
                        let mut gefunden = None;
                        'faelle: for (nr, (trifft, vergleiche, _)) in faelle.iter().enumerate() {
                            if !trifft {
                                continue;
                            }
                            for v in vergleiche {
                                let l = v.links.wert.wert(werte, stapel)?;
                                let r = v.rechts.wert.wert(werte, stapel)?;
                                if !v.art.gilt(l, r) {
                                    continue 'faelle;
                                }
                            }
                            gefunden = Some(nr);
                            break;
                        }
                        gefunden?
                    }
                    Blockformel::Kennlinie { stellen, .. } => {
                        let (erste, letzte) = (*stellen.first()?, *stellen.last()?);
                        if !(erste <= mitte && mitte <= letzte) {
                            return None;
                        }
                        stellen
                            .partition_point(|&s| s <= mitte)
                            .saturating_sub(1)
                            .min(stellen.len().checked_sub(2)?)
                    }
                };
                je.push(nr);
            }
            aus.push(je);
        }
        Some(aus)
    }

    /// Formel des Feldblocks `b` im Abschnitt `k`.
    fn blockformel(&self, b: usize, k: usize, wahl: &[Vec<usize>]) -> Option<&Formel> {
        let nr = *wahl.get(b)?.get(k)?;
        match &self.bloecke.get(b)?.1 {
            Blockformel::Eine(f) => Some(f),
            Blockformel::Faelle(faelle) => faelle.get(nr).map(|(_, _, f)| f),
            Blockformel::Kennlinie { formeln, .. } => formeln.get(nr),
        }
    }

    /// Nummer einer vorhandenen Kennstelle.
    fn kennstelle(&self, ziel: Kennziel, quelle: &Ausdruck) -> Option<usize> {
        self.kennstellen
            .iter()
            .position(|k| k.ziel == ziel && k.quelle == *quelle)
    }
}

/// Die Formeln eines Blocks der Frage (Gleichungs- und Ungleichungsseiten).
fn formeln_von<'a>(frage: &'a GepruefteFrage<'_>, block: Blockkennung) -> Vec<&'a Ausdruck> {
    match frage.seiten(block) {
        Some(Seiten::Gleichung(l, r) | Seiten::Ungleichung(l, r)) => vec![l, r],
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------
// Auswerten am Punkt

impl Laufplan {
    /// Werte und Ableitungen der Plätze im Intervall `i` bei `t`.
    fn punkt(&self, geo: &Geometrie, gitter: &[f64], i: usize, t: f64) -> Option<Punkt> {
        let iv = geo.intervall(i)?;
        let (abschnitt, xi, h) = (iv.abschnitt, iv.x, iv.h);
        let b = geo.netz.verfahren.basis(t);
        let breite = self.breite();
        let mut werte = vec![0.0; breite];
        let mut dh = vec![0.0; breite];
        let mut ddt = vec![0.0; breite];
        let anteil = iv.tau + t * iv.dtau;
        *werte.get_mut(0)? = xi + t * h;
        *ddt.get_mut(0)? = h;
        let wert = |s: usize| gitter.get(s).copied();
        for s in 0..self.ny() {
            let y = wert(self.spalte_y(i, s))?;
            let mut summe = 0.0;
            let mut steigung = 0.0;
            for q in 0..STUFEN {
                let k = wert(self.spalte_k(i, q, s))?;
                summe += b.int.get(q)? * k;
                steigung += b.l.get(q)? * k;
            }
            *werte.get_mut(1 + s)? = y + h * summe;
            *dh.get_mut(1 + s)? = summe;
            *ddt.get_mut(1 + s)? = h * steigung;
        }
        for (f, &oben) in self.oben.iter().enumerate() {
            let platz = 1 + self.ny() + f;
            let mut summe = 0.0;
            let mut steigung = 0.0;
            for q in 0..STUFEN {
                let k = wert(self.spalte_k(i, q, oben))?;
                summe += b.l.get(q)? * k;
                steigung += b.dl.get(q)? * k;
            }
            *werte.get_mut(platz)? = summe;
            *ddt.get_mut(platz)? = steigung;
        }
        for a in 0..self.alg {
            let platz = 1 + self.ny() + self.nf() + a;
            let mut summe = 0.0;
            let mut steigung = 0.0;
            for q in 0..STUFEN {
                let z = wert(self.spalte_z(i, q, a))?;
                summe += b.l.get(q)? * z;
                steigung += b.dl.get(q)? * z;
            }
            *werte.get_mut(platz)? = summe;
            *ddt.get_mut(platz)? = steigung;
        }
        Some(Punkt {
            werte,
            intervall: i,
            h,
            basis: b,
            dh,
            ddt,
            abschnitt,
            dtau: iv.dtau,
            dx_dp: (1.0 - anteil, anteil),
        })
    }

    /// Gitterspalten eines Platzes am Punkt mit ihren Faktoren (lokal im Gitter des Plans).
    fn spalten(&self, punkt: &Punkt, o: usize) -> Spalten {
        let mut aus = Spalten {
            liste: [(0, 0.0); STUFEN + 1],
            n: 0,
        };
        let i = punkt.intervall;
        let b = &punkt.basis;
        let ny = self.ny();
        if (1..=ny).contains(&o) {
            let s = o - 1;
            aus.schiebe(self.spalte_y(i, s), 1.0);
            for (q, int) in b.int.iter().enumerate() {
                aus.schiebe(self.spalte_k(i, q, s), punkt.h * int);
            }
        } else if let Some(&oben) = o.checked_sub(1 + ny).and_then(|f| self.oben.get(f)) {
            for (q, l) in b.l.iter().enumerate() {
                aus.schiebe(self.spalte_k(i, q, oben), *l);
            }
        } else if let Some(a) = o.checked_sub(1 + ny + self.nf()).filter(|&a| a < self.alg) {
            for (q, l) in b.l.iter().enumerate() {
                aus.schiebe(self.spalte_z(i, q, a), *l);
            }
        }
        aus
    }

    /// Maßstab jedes Platzes am Stand (für die Beträge der Zeilen).
    fn massstaebe(&self, geo: &Geometrie, gitter: &[f64]) -> Vec<f64> {
        let n = geo.intervalle();
        let spanne = geo.spanne().abs();
        let mut zustand = vec![0.0_f64; self.ny()];
        for i in 0..=n {
            for (s, z) in zustand.iter_mut().enumerate() {
                if let Some(y) = gitter.get(self.spalte_y(i, s)) {
                    *z = z.max(y.abs());
                }
            }
        }
        let mut oben = vec![0.0_f64; self.nf()];
        let mut alg = vec![0.0_f64; self.alg];
        for i in 0..n {
            for q in 0..STUFEN {
                for (f, o) in oben.iter_mut().enumerate() {
                    if let Some(&s) = self.oben.get(f)
                        && let Some(k) = gitter.get(self.spalte_k(i, q, s))
                    {
                        *o = o.max(k.abs());
                    }
                }
                for (a, z) in alg.iter_mut().enumerate() {
                    if let Some(v) = gitter.get(self.spalte_z(i, q, a)) {
                        *z = z.max(v.abs());
                    }
                }
            }
        }
        let fest = |v: f64| if v > 0.0 && v.is_finite() { v } else { 1.0 };
        let mut aus = Vec::with_capacity(self.breite());
        aus.push(fest(
            geo.p
                .iter()
                .fold(0.0_f64, |m, p| m.max(p.abs()))
                .max(spanne),
        ));
        aus.extend(zustand.iter().map(|&z| fest(z)));
        for (f, o) in oben.iter().enumerate() {
            let s = self.oben.get(f).and_then(|&s| zustand.get(s)).copied();
            let je_spanne = s.map_or(0.0, |s| if spanne > 0.0 { s / spanne } else { 0.0 });
            aus.push(fest(o.max(je_spanne)));
        }
        aus.extend(alg.iter().map(|&z| fest(z)));
        aus
    }
}

impl Laufplan {
    /// Intervall und `t` der Stelle `x` in einem Gitter; an einer Bruchstelle das Intervall
    /// rechts davon (der Wert nach einem Sprung), am Ende das letzte.
    fn suche(geo: &Geometrie, x: f64) -> Option<(usize, f64)> {
        let abschnitte = geo.p.len().checked_sub(1)?;
        let k = geo
            .p
            .partition_point(|&q| q <= x)
            .saturating_sub(1)
            .min(abschnitte.checked_sub(1)?);
        let a = *geo.p.get(k)?;
        let b = *geo.p.get(k + 1)?;
        let tau = if b > a { (x - a) / (b - a) } else { 0.0 };
        let anfang = geo.netz.knoten(k)?;
        let ende = geo.netz.knoten(k + 1)?;
        let teil = geo.netz.flach.get(anfang..ende)?;
        let letztes = teil.len().checked_sub(1)?;
        let j = teil
            .partition_point(|&(_, t0, dt)| t0 + dt <= tau)
            .min(letztes);
        let &(_, t0, dt) = teil.get(j)?;
        let t = if dt > 0.0 { (tau - t0) / dt } else { 0.0 };
        Some((anfang + j, t.clamp(0.0, 1.0)))
    }

    /// Überträgt ein gelöstes Gitter auf eine andere Geometrie (anderes Netz, andere
    /// Bruchstellen): Knoten und Stufen lesen das Polynom des alten Intervalls an ihrem Ort
    /// (Zustände), seine Steigung und die algebraischen Werte.
    fn ueberfuehre(
        &self,
        alt: &Geometrie,
        alt_gitter: &[f64],
        neu: &Geometrie,
    ) -> Option<Vec<f64>> {
        let n = neu.intervalle();
        let mut aus = vec![0.0; self.gitterspalten(n)];
        for i in 0..=n {
            let x = if i < n {
                neu.intervall(i)?.x
            } else {
                let iv = neu.intervall(n.checked_sub(1)?)?;
                iv.x + iv.h
            };
            let (ia, t) = Self::suche(alt, x)?;
            let p = self.punkt(alt, alt_gitter, ia, t)?;
            for s in 0..self.ny() {
                *aus.get_mut(self.spalte_y(i, s))? = *p.werte.get(1 + s)?;
            }
        }
        for i in 0..n {
            let iv = neu.intervall(i)?;
            for (q, &cq) in neu.netz.verfahren.stellen().iter().enumerate() {
                let (ia, t) = Self::suche(alt, iv.x + cq * iv.h)?;
                let p = self.punkt(alt, alt_gitter, ia, t)?;
                let h = alt.intervall(ia)?.h;
                for s in 0..self.ny() {
                    *aus.get_mut(self.spalte_k(i, q, s))? =
                        if h > 0.0 { p.ddt.get(1 + s)? / h } else { 0.0 };
                }
                for a in 0..self.alg {
                    *aus.get_mut(self.spalte_z(i, q, a))? =
                        *p.werte.get(1 + self.ny() + self.nf() + a)?;
                }
            }
        }
        Some(aus)
    }
}

/// Netz zu neuen Bruchstellen `p`: Die Knoten des alten Netzes bleiben, wo sie liegen; einer
/// zu nah an einer neuen Bruchstelle (unter einem Viertel seines Intervalls) fällt weg.
fn netz_fuer(alt: &Geometrie, p: &[f64]) -> Option<Netz> {
    let n = alt.intervalle();
    let mut knoten: Vec<(f64, f64)> = Vec::with_capacity(n + 1);
    let mut vorher = f64::INFINITY;
    for i in 0..n {
        let iv = alt.intervall(i)?;
        knoten.push((iv.x, vorher.min(iv.h)));
        vorher = iv.h;
    }
    let letztes = alt.intervall(n.checked_sub(1)?)?;
    knoten.push((letztes.x + letztes.h, letztes.h));
    let mut anteile = Vec::with_capacity(p.len().saturating_sub(1));
    for w in p.windows(2) {
        let [a, b] = w else {
            return None;
        };
        let mut teil = vec![0.0];
        for &(x, h) in &knoten {
            if x - a > 0.25 * h && b - x > 0.25 * h {
                teil.push((x - a) / (b - a));
            }
        }
        teil.push(1.0);
        anteile.push(teil);
    }
    Some(Netz::aus(anteile, alt.netz.verfahren))
}

/// Erweiterte Belegung mit den Werten eines Punkts.
fn setze_punkt(werte: &mut [f64], basis: usize, punkt: &[f64]) -> Option<()> {
    let ziel = werte.get_mut(basis..basis + punkt.len())?;
    ziel.copy_from_slice(punkt);
    Some(())
}

impl Formel {
    fn wert(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<f64> {
        let w = self.wert.wert(werte, stapel)?;
        w.is_finite().then_some(w)
    }

    /// Ableitungen nach den Plätzen und Größen.
    fn ableitungen(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<Vec<(Platz, f64)>> {
        self.ableitungen
            .iter()
            .map(|(p, prog)| {
                let d = prog.wert(werte, stapel)?;
                d.is_finite().then_some((*p, d))
            })
            .collect()
    }

    /// Wie [`Self::ableitungen`], aber nur die Plätze, die `gefragt` zulässt: Eine feste
    /// skalare Größe geht in keine Spalte ein, ihre (oft lange) Ableitung zu rechnen ist
    /// verschenkt (A4b: die zweite Ableitung von `ray` hat Programme über tausend Befehle).
    fn ableitungen_von(
        &self,
        werte: &[f64],
        stapel: &mut Vec<f64>,
        gefragt: impl Fn(Platz) -> bool,
    ) -> Option<Vec<(Platz, f64)>> {
        let mut aus = Vec::with_capacity(self.ableitungen.len());
        for (p, prog) in &self.ableitungen {
            if gefragt(*p) {
                let d = prog.wert(werte, stapel)?;
                if !d.is_finite() {
                    return None;
                }
                aus.push((*p, d));
            }
        }
        Some(aus)
    }

    /// Ableitung nach `t` am Punkt.
    fn nach_t(&self, werte: &[f64], punkt: &Punkt, stapel: &mut Vec<f64>) -> Option<f64> {
        let mut summe = 0.0;
        for (p, prog) in &self.ableitungen {
            if let Platz::Punkt(o) = *p {
                let d = prog.wert(werte, stapel)?;
                if !d.is_finite() {
                    return None;
                }
                summe += d * punkt.ddt.get(o)?;
            }
        }
        Some(summe)
    }
}

// ---------------------------------------------------------------------------------------
// Lösen

/// Kontext einer Auswertung: Ort, Rechnung, Aufbau.
struct Rechner<'r> {
    rechnung: &'r Feldrechnung,
    aufbau: &'r Aufbau,
    masse: &'r [Mass],
    /// Gelöste Gitter fester Pläne.
    fest: &'r HashMap<Teilnetz, Gitterloesung>,
    /// Lage der Bruchstellen je aktivem Plan.
    lagen: &'r HashMap<usize, Lage>,
}

impl Rechner<'_> {
    fn plan(&self, nr: usize) -> Option<&Laufplan> {
        self.rechnung.plaene.get(nr)
    }

    /// Erste Spalte des Gitters eines aktiven Plans.
    fn versatz(&self, nr: usize) -> Option<usize> {
        self.aufbau
            .aktiv
            .iter()
            .find(|(p, _)| *p == nr)
            .map(|(_, v)| *v)
    }

    /// Erste Spalte des Gitters eines Plans unter den Spalten der Ableitungen: aktiv oder
    /// (nur beim Einfluss) Eingang.
    fn spalten_versatz(&self, nr: usize) -> Option<usize> {
        self.versatz(nr).or_else(|| {
            self.aufbau
                .eingang
                .iter()
                .find(|(p, _)| *p == nr)
                .map(|(_, v)| *v)
        })
    }

    /// Gitterwerte und Geometrie eines Plans am Stand.
    fn gitter<'s>(&'s self, stand: &'s Stand, nr: usize) -> Option<(&'s [f64], &'s Geometrie)> {
        let plan = self.plan(nr)?;
        let geo = stand.geometrie.get(&nr)?;
        if let Some(v) = self.versatz(nr) {
            let n = plan.gitterspalten(geo.intervalle());
            Some((stand.gitter.get(v..v + n)?, geo))
        } else {
            Some((self.fest.get(&plan.netz)?.werte.as_slice(), geo))
        }
    }

    /// Platz einer Bruchstelle, aktiv oder fest.
    fn bruchstelle(&self, nr: usize, stelle: usize) -> Option<usize> {
        let plan = self.plan(nr)?;
        let lage = match self.lagen.get(&nr) {
            Some(l) => l,
            None => &self.fest.get(&plan.netz)?.lage,
        };
        lage.platz.get(stelle).copied()
    }

    /// Knoten einer Kennstelle, wenn sie einer ist.
    fn kennknoten(&self, nr: usize, kennstelle: Option<usize>, geo: &Geometrie) -> Option<usize> {
        let plan = self.plan(nr)?;
        let lage = match self.lagen.get(&nr) {
            Some(l) => l,
            None => &self.fest.get(&plan.netz)?.lage,
        };
        let b = (*lage.kenn.get(kennstelle?)?)?;
        geo.netz.knoten(b)
    }

    /// Neuer Anteil einer Kennstelle am gelösten Stand eines aktiven Plans. `None`: kein
    /// Knoten (Extrem auf einer Stelle oder am Rand, `first` gilt schon am Anfang). Liegt
    /// das gesuchte Extrem oder die erste Stelle bei ihrem Knoten, rückt ein Newton-Schritt
    /// aus den Knotenwerten sie nach (`dE/dx = 0` bzw. `links - rechts = 0`).
    ///
    /// # Errors
    /// [`Verlaufsgrund::NieErfuellt`], wenn `first` nirgends gilt.
    #[expect(
        clippy::too_many_lines,
        reason = "Suche, Newton-Schritt am Knoten und Einordnung in einem Gang"
    )]
    fn kennstelle_neu(
        &self,
        stand: &Stand,
        nr: usize,
        k: usize,
        ort_werte: &[f64],
    ) -> Result<Option<f64>, RechenFehler> {
        let plan = self.plan(nr).ok_or(RechenFehler::intern())?;
        let kenn = plan.kennstellen.get(k).ok_or(RechenFehler::intern())?;
        let lage = self.lagen.get(&nr).ok_or(RechenFehler::intern())?;
        let (gitter, geo) = self.gitter(stand, nr).ok_or(RechenFehler::intern())?;
        let n = geo.intervalle();
        let spanne = geo.spanne();
        let von = *geo.p.first().ok_or(RechenFehler::intern())?;
        let mut werte = vec![0.0; self.rechnung.laenge];
        werte
            .get_mut(..ort_werte.len())
            .ok_or(RechenFehler::intern())?
            .copy_from_slice(ort_werte);
        let mut stapel = Vec::new();
        let gesucht = match kenn.ziel {
            Kennziel::Extrem(groesstes) => {
                let art = if groesstes {
                    Kennart::Max
                } else {
                    Kennart::Min
                };
                self.extrem(nr, geo, gitter, &kenn.formel, art, &mut werte, &mut stapel)
                    .map(|(i, t, _)| (i, t))
            }
            Kennziel::Erste(schwelle) => {
                let e = self.erste(
                    nr,
                    geo,
                    gitter,
                    &kenn.formel,
                    schwelle,
                    &mut werte,
                    &mut stapel,
                );
                if e.is_none() {
                    return Err(RechenFehler::Verlauf(Verlaufsgrund::NieErfuellt {
                        block: kenn.block.clone(),
                    }));
                }
                e
            }
        };
        let Some((i, t)) = gesucht else {
            return Ok(None);
        };
        let jetzt = lage
            .kenn
            .get(k)
            .copied()
            .flatten()
            .and_then(|b| match lage.traeger.get(b) {
                Some(Traeger::Kenn { anteil, .. }) => Some((geo.netz.knoten(b)?, *anteil)),
                _ => None,
            });
        if let Some((kn, anteil)) = jetzt
            && i + 1 >= kn
            && i <= kn
            && kn > 0
            && kn < n
        {
            // Newton-Schritt aus den Knotenwerten.
            let links = geo.intervall(kn - 1).ok_or(RechenFehler::intern())?;
            let rechts = geo.intervall(kn).ok_or(RechenFehler::intern())?;
            let neigung = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
                let punkt = plan.punkt(geo, gitter, i, t)?;
                setze_punkt(werte, plan.basis, &punkt.werte)?;
                let h = geo.intervall(i)?.h;
                Some((
                    *punkt.werte.first()?,
                    kenn.formel.nach_t(werte, &punkt, stapel)? / h,
                ))
            };
            let knoten = self.am_knoten(nr, geo, gitter, kn, &kenn.formel, &mut werte, &mut stapel);
            let (g, dg) = match (kenn.ziel, knoten) {
                (Kennziel::Extrem(_), Some((_, abl))) => {
                    let (xl, sl) = neigung(kn - 1, 0.75, &mut werte, &mut stapel)
                        .ok_or(RechenFehler::intern())?;
                    let (xr, sr) =
                        neigung(kn, 0.25, &mut werte, &mut stapel).ok_or(RechenFehler::intern())?;
                    (abl, (sr - sl) / (xr - xl))
                }
                (Kennziel::Erste(_), Some((wert, abl))) => (wert, abl),
                (_, None) => return Ok(Some(anteil)),
            };
            let mut d = -g / dg;
            if !d.is_finite() {
                return Ok(Some(anteil));
            }
            let grenze = 0.5 * links.h.min(rechts.h);
            d = d.clamp(-grenze, grenze);
            // Bezogen auf den Bereich, bei langen Bereichen auf die Umgebung des Knotens.
            if d.abs() <= KENNSTELLE_GENAU * spanne.min(100.0 * (links.h + rechts.h)) {
                return Ok(Some(anteil));
            }
            return Ok(Some(anteil + d / spanne));
        }
        // Anderswo: an einer Bruchstelle oder am Rand kein Knoten.
        let knoten = if t <= 0.0 {
            Some(i)
        } else if t >= 1.0 {
            Some(i + 1)
        } else {
            None
        };
        if knoten.is_some_and(|kn| kn == 0 || kn >= n || geo.netz.bruch_am_knoten(kn).is_some()) {
            return Ok(None);
        }
        let punkt = plan
            .punkt(geo, gitter, i, t)
            .ok_or(RechenFehler::intern())?;
        let x = *punkt.werte.first().ok_or(RechenFehler::intern())?;
        Ok(Some((x - von) / spanne))
    }

    /// Spalte einer Größe im Schwanz und `dx/du` (Sprünge linear).
    fn schwanz(&self, index: usize, werte: &[f64]) -> Option<(usize, f64)> {
        let spalte = *self.aufbau.spalte_von.get(&index)?;
        let s = self.aufbau.schwanz.get(spalte)?;
        let faktor = match s {
            Schwanzspalte::Sprung { .. } => 1.0,
            Schwanzspalte::Skalar { index } => self.masse.get(*index)?.dx_du(*werte.get(*index)?),
        };
        Some((self.aufbau.gitter + spalte, faktor))
    }

    /// Verkettet `d` (Ableitungen einer Formel am Punkt) in den Gradienten, mal `faktor`.
    #[expect(
        clippy::too_many_arguments,
        reason = "Punkt, Plan, Geometrie und Ableitungen gehören zu einer Kette"
    )]
    fn kette(
        &self,
        nr: usize,
        geo: &Geometrie,
        punkt: &Punkt,
        d: &[(Platz, f64)],
        faktor: f64,
        werte: &[f64],
        ziel: &mut Gradient,
    ) -> Option<()> {
        let versatz = self.spalten_versatz(nr);
        let mut d_pk = 0.0;
        let mut d_pk1 = 0.0;
        for &(platz, wert) in d {
            match platz {
                Platz::Punkt(o) => {
                    if let Some(v) = versatz {
                        for &(s, c) in self.plan(nr)?.spalten(punkt, o).iter() {
                            ziel.push((v + s, faktor * wert * c));
                        }
                    }
                    let dh = *punkt.dh.get(o)?;
                    d_pk -= wert * dh * punkt.dtau;
                    d_pk1 += wert * dh * punkt.dtau;
                    if o == 0 {
                        d_pk += wert * punkt.dx_dp.0;
                        d_pk1 += wert * punkt.dx_dp.1;
                    }
                }
                Platz::Skalar(i) => {
                    if let Some((s, dx_du)) = self.schwanz(i, werte) {
                        ziel.push((s, faktor * wert * dx_du));
                    }
                }
                Platz::Kennzahl(_) => return None,
            }
        }
        for (k, dk) in [(punkt.abschnitt, d_pk), (punkt.abschnitt + 1, d_pk1)] {
            if dk != 0.0 {
                for &(s, c) in geo.dp.get(k)? {
                    ziel.push((s, faktor * dk * c));
                }
            }
        }
        Some(())
    }

    /// Wert und Gradient einer Formel am Punkt.
    #[expect(
        clippy::too_many_arguments,
        reason = "Punkt, Plan, Geometrie und Belegung gehören zu einer Auswertung"
    )]
    fn am_punkt(
        &self,
        nr: usize,
        geo: &Geometrie,
        punkt: &Punkt,
        formel: &Formel,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
        mit_gradient: bool,
    ) -> Option<(f64, Gradient)> {
        let plan = self.plan(nr)?;
        setze_punkt(werte, plan.basis, &punkt.werte)?;
        let wert = formel.wert(werte, stapel)?;
        let mut gradient = Vec::new();
        if mit_gradient {
            // Feste skalare Größen gehen in keine Spalte ein ([`Self::schwanz`]).
            let d = formel.ableitungen_von(werte, stapel, |p| match p {
                Platz::Skalar(i) => self.aufbau.spalte_von.contains_key(&i),
                Platz::Punkt(_) | Platz::Kennzahl(_) => true,
            })?;
            self.kette(nr, geo, punkt, &d, 1.0, werte, &mut gradient)?;
        }
        Some((wert, gradient))
    }

    /// Ort eines Extrems (`dE/dx = 0`) oder einer ersten Stelle (`g = 0`) am gefundenen
    /// Punkt `(i, t)`, um einen Newton-Schritt aus den Werten daneben verbessert, mit dem
    /// Gradienten über die Spalten (implizite Ableitung: `dξ = dx - dE'/E''` bzw.
    /// `dx - dg/g'`). Am Rand des Bereichs und an einer Bruchstelle, die kein Kennknoten ist
    /// (Knick), bleibt der Ort der Punkt selbst.
    fn genauer_ort(
        &self,
        ort: &Ortsuche<'_>,
        i: usize,
        t: f64,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
        mit_gradient: bool,
    ) -> Option<(f64, Gradient)> {
        let (nr, geo, gitter) = (ort.nr, ort.geo, ort.gitter);
        let plan = self.plan(nr)?;
        let n = geo.intervalle();
        let punkt = plan.punkt(geo, gitter, i, t)?;
        let x = *punkt.werte.first()?;
        let mut gradient = Vec::new();
        if mit_gradient {
            self.kette(
                nr,
                geo,
                &punkt,
                &[(Platz::Punkt(0), 1.0)],
                1.0,
                werte,
                &mut gradient,
            )?;
        }
        // Nachbarn links und rechts.
        let knoten =
            (t <= ORT_EPS || t >= 1.0 - ORT_EPS).then_some(if t <= ORT_EPS { i } else { i + 1 });
        let nachbarn = if knoten.is_none() {
            Some(((i, t - ORT_EPS), (i, t + ORT_EPS)))
        } else {
            let k = if t <= ORT_EPS { i } else { i + 1 };
            let kennknoten = self.kennknoten(nr, ort.kennstelle, geo);
            let knick = geo.netz.bruch_am_knoten(k).is_some() && kennknoten != Some(k);
            (k > 0 && k < n && !knick).then(|| ((k - 1, 1.0 - ORT_EPS), (k, ORT_EPS)))
        };
        let Some(((il, tl), (ir, tr))) = nachbarn else {
            return Some((x, gradient));
        };
        let wert_bei = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
            let p = plan.punkt(geo, gitter, i, t)?;
            setze_punkt(werte, plan.basis, &p.werte)?;
            let e = ort.formel.wert(werte, stapel)?;
            let mut g = Vec::new();
            if mit_gradient {
                let d = ort.formel.ableitungen(werte, stapel)?;
                self.kette(nr, geo, &p, &d, 1.0, werte, &mut g)?;
            }
            Some((*p.werte.first()?, e, g))
        };
        let (xl, el, gl) = wert_bei(il, tl, werte, stapel)?;
        let (_, e0, g0) = wert_bei(i, t, werte, stapel)?;
        let (xr, er, gr) = wert_bei(ir, tr, werte, stapel)?;
        let (dl, dr) = (x - xl, xr - x);
        if !(dl > 0.0 && dr > 0.0) {
            return Some((x, gradient));
        }
        // Ableitungen aus drei Punkten (ungleiche Abstände).
        let a_r = dl / (dr * (dl + dr));
        let a_l = -dr / (dl * (dl + dr));
        let a_0 = (dr - dl) / (dl * dr);
        let strich = a_r * er + a_0 * e0 + a_l * el;
        let zwei = 2.0 * (dl * (er - e0) - dr * (e0 - el)) / (dl * dr * (dl + dr));
        let (rest, nenner) = if ort.extrem {
            (strich, zwei)
        } else {
            (e0, strich)
        };
        // Extrem am Knoten: Steigung, zweite Ableitung und Gradient aus den Feldblöcken.
        // Die Kollokationspolynome links und rechts haben dort verschiedene Steigungen, ihre
        // Differenzen taugen nicht für die zweite Ableitung.
        if ort.extrem
            && let Some(k) = knoten
            && let Some((rest, nenner, d)) =
                self.steigung_am_knoten(nr, geo, gitter, k, ort.formel, werte, stapel)
        {
            let korrektur = -rest / nenner;
            let grenze = 0.5 * geo.intervall(i)?.h;
            if !korrektur.is_finite() || korrektur.abs() > grenze {
                return Some((x, gradient));
            }
            if mit_gradient {
                let am_knoten = Self::knotenpunkt(plan, geo, gitter, k)?;
                self.kette(nr, geo, &am_knoten, &d, -1.0 / nenner, werte, &mut gradient)?;
            }
            return Some((x + korrektur, gradient));
        }
        // Am Knoten Wert und Ableitung aus den Feldblöcken (genauer als die Stufen).
        let (rest, nenner) = match knoten
            .and_then(|k| self.am_knoten(nr, geo, gitter, k, ort.formel, werte, stapel))
        {
            Some((_, abl)) if ort.extrem => (abl, nenner),
            Some((w, abl)) => (w, abl),
            None => (rest, nenner),
        };
        let korrektur = -rest / nenner;
        let grenze = 0.5 * geo.intervall(i)?.h;
        if !korrektur.is_finite() || korrektur.abs() > grenze {
            return Some((x, gradient));
        }
        if mit_gradient {
            let f = -1.0 / nenner;
            if ort.extrem {
                for (g, a) in [(gl, a_l), (g0, a_0), (gr, a_r)] {
                    gradient.extend(g.into_iter().map(|(s, w)| (s, f * a * w)));
                }
            } else {
                gradient.extend(g0.into_iter().map(|(s, w)| (s, f * w)));
            }
        }
        Some((x + korrektur, gradient))
    }

    /// Intervall und `t` der Stelle, an der eine Kennzahl liest: die Stelle eines
    /// Stellenwerts, das Extrem, die erste Stelle; an einem Kennknoten der Knoten selbst.
    /// `None` für Integrale und Sprünge.
    fn kennpunkt(
        &self,
        stand: &Stand,
        kennzahl: &Kennzahl,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<(usize, f64)> {
        let nr = kennzahl.plan();
        let (gitter, geo) = self.gitter(stand, nr)?;
        let n = geo.intervalle();
        match kennzahl {
            Kennzahl::Stelle { stelle, .. } => {
                let k = self.bruchstelle(nr, *stelle)?;
                let knoten = geo.netz.knoten(k)?;
                if knoten >= n {
                    Some((n.checked_sub(1)?, 1.0))
                } else {
                    Some((knoten, 0.0))
                }
            }
            Kennzahl::Extrem {
                formel,
                art,
                kennstelle,
                ..
            } => {
                let (i, t, _) = self.extrem(nr, geo, gitter, formel, *art, werte, stapel)?;
                am_kennknoten(self.kennknoten(nr, *kennstelle, geo), n, i, t)
            }
            Kennzahl::Erste {
                formel,
                schwelle,
                kennstelle,
                ..
            } => {
                let (i, t) = self.erste(nr, geo, gitter, formel, *schwelle, werte, stapel)?;
                am_kennknoten(self.kennknoten(nr, *kennstelle, geo), n, i, t)
            }
            Kennzahl::Integral { .. } | Kennzahl::Sprung { .. } => None,
        }
    }

    /// Wert, Maßstab und Gradient einer Kennzahl.
    #[expect(clippy::too_many_lines, reason = "eine Auswertung je Art der Kennzahl")]
    fn kennzahl(
        &self,
        stand: &Stand,
        kennzahl: &Kennzahl,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
        mit_gradient: bool,
    ) -> Option<(f64, f64, Gradient)> {
        let nr = kennzahl.plan();
        let plan = self.plan(nr)?;
        let (gitter, geo) = self.gitter(stand, nr)?;
        let massstab_punkt = plan.massstaebe(geo, gitter);
        let betrag_von = |formel: &Formel, werte: &mut [f64], stapel: &mut Vec<f64>| {
            setze_punkt(werte, plan.basis, &massstab_punkt)?;
            formel.betrag.wert(werte, stapel)
        };
        match kennzahl {
            Kennzahl::Stelle { formel, .. } => {
                let (i, t) = self.kennpunkt(stand, kennzahl, werte, stapel)?;
                let punkt = plan.punkt(geo, gitter, i, t)?;
                let (wert, g) =
                    self.am_punkt(nr, geo, &punkt, formel, werte, stapel, mit_gradient)?;
                let massstab = betrag_von(formel, werte, stapel)?.max(wert.abs());
                Some((wert, massstab, g))
            }
            Kennzahl::Extrem {
                formel,
                art,
                kennstelle,
                ..
            } => {
                let (i, t) = self.kennpunkt(stand, kennzahl, werte, stapel)?;
                let punkt = plan.punkt(geo, gitter, i, t)?;
                if art.ist_ort() {
                    let ort = Ortsuche {
                        nr,
                        geo,
                        gitter,
                        formel,
                        extrem: true,
                        kennstelle: *kennstelle,
                    };
                    let (x, g) = self.genauer_ort(&ort, i, t, werte, stapel, mit_gradient)?;
                    return Some((x, geo.spanne().abs().max(x.abs()), g));
                }
                let (wert, g) =
                    self.am_punkt(nr, geo, &punkt, formel, werte, stapel, mit_gradient)?;
                let massstab = betrag_von(formel, werte, stapel)?.max(wert.abs());
                Some((wert, massstab, g))
            }
            Kennzahl::Integral {
                formel, von, bis, ..
            } => {
                let a = self.bruchstelle(nr, *von)?;
                let b = self.bruchstelle(nr, *bis)?;
                let (unten, oben, vorzeichen) = if a <= b { (a, b, 1.0) } else { (b, a, -1.0) };
                let gewichte = geo.netz.verfahren.basis(1.0).int;
                let c = geo.netz.verfahren.stellen();
                let mut summe = 0.0;
                let mut gradient = Vec::new();
                for i in geo.netz.knoten(unten)?..geo.netz.knoten(oben)? {
                    let iv = geo.intervall(i)?;
                    let h = iv.h;
                    for (&bq, &cq) in gewichte.iter().zip(&c) {
                        let punkt = plan.punkt(geo, gitter, i, cq)?;
                        setze_punkt(werte, plan.basis, &punkt.werte)?;
                        let e = formel.wert(werte, stapel)?;
                        summe += h * bq * e;
                        if mit_gradient {
                            let d = formel.ableitungen(werte, stapel)?;
                            self.kette(
                                nr,
                                geo,
                                &punkt,
                                &d,
                                vorzeichen * h * bq,
                                werte,
                                &mut gradient,
                            )?;
                            // Breite des Intervalls nach den Bruchstellen.
                            let k = punkt.abschnitt;
                            for (kk, dh) in [(k, -iv.dtau), (k + 1, iv.dtau)] {
                                for &(s, cc) in geo.dp.get(kk)? {
                                    gradient.push((s, vorzeichen * bq * e * dh * cc));
                                }
                            }
                        }
                    }
                }
                let wert = vorzeichen * summe;
                let massstab =
                    (betrag_von(formel, werte, stapel)? * geo.spanne().abs()).max(wert.abs());
                Some((wert, massstab, gradient))
            }
            Kennzahl::Erste {
                formel, kennstelle, ..
            } => {
                let (i, t) = self.kennpunkt(stand, kennzahl, werte, stapel)?;
                let ort = Ortsuche {
                    nr,
                    geo,
                    gitter,
                    formel,
                    extrem: false,
                    kennstelle: *kennstelle,
                };
                let (x, g) = self.genauer_ort(&ort, i, t, werte, stapel, mit_gradient)?;
                Some((x, geo.spanne().abs().max(x.abs()), g))
            }
            Kennzahl::Sprung { freiheit, .. } => {
                let index = *self.rechnung.index.get(freiheit)?;
                let wert = *werte.get(index)?;
                let zustand = plan
                    .spruenge
                    .iter()
                    .find(|s| s.freiheit == *freiheit)?
                    .zustand;
                let massstab = massstab_punkt.get(1 + zustand)?.max(wert.abs());
                let mut gradient = Vec::new();
                if mit_gradient && let Some((s, f)) = self.schwanz(index, werte) {
                    gradient.push((s, f));
                }
                Some((wert, massstab, gradient))
            }
        }
    }

    /// Bezogener Abstand des zweithöchsten Buckels (lokales Extrem an anderer Stelle, auch am
    /// Rand) zum Extrem, wenn er unter [`KNAPPER_BUCKEL`] liegt; sonst `None`.
    #[expect(
        clippy::too_many_arguments,
        reason = "Plan, Gitter, Formel und Belegung gehören zu einer Suche"
    )]
    fn knapper_buckel(
        &self,
        nr: usize,
        geo: &Geometrie,
        gitter: &[f64],
        formel: &Formel,
        art: Kennart,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<f64> {
        let plan = self.plan(nr)?;
        let (bi, bt, bestes) = self.extrem(nr, geo, gitter, formel, art, werte, stapel)?;
        let vorzeichen = if art.sucht_groesstes() { 1.0 } else { -1.0 };
        let x_von = |i: usize, t: f64| Some(geo.intervall(i)?.x + t * geo.intervall(i)?.h);
        let x_bestes = x_von(bi, bt)?;
        let nahe = 1e-6 * geo.spanne().abs();
        let wert_bei = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
            let punkt = plan.punkt(geo, gitter, i, t)?;
            setze_punkt(werte, plan.basis, &punkt.werte)?;
            Some(vorzeichen * formel.wert(werte, stapel)?)
        };
        let steigung_bei = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
            let punkt = plan.punkt(geo, gitter, i, t)?;
            setze_punkt(werte, plan.basis, &punkt.werte)?;
            Some(vorzeichen * formel.nach_t(werte, &punkt, stapel)?)
        };
        let n = geo.intervalle();
        let mut zweites = f64::NEG_INFINITY;
        let mut merke = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
            let x = x_von(i, t)?;
            if (x - x_bestes).abs() > nahe {
                zweites = zweites.max(wert_bei(i, t, werte, stapel)?);
            }
            Some(())
        };
        // Ränder, wenn die Steigung nach außen zeigt.
        if steigung_bei(0, 0.0, werte, stapel)? < 0.0 {
            merke(0, 0.0, werte, stapel)?;
        }
        let letztes = n.checked_sub(1)?;
        if steigung_bei(letztes, 1.0, werte, stapel)? > 0.0 {
            merke(letztes, 1.0, werte, stapel)?;
        }
        // Innen: Steigung wechselt von + nach -.
        for i in 0..n {
            let mut vorher: Option<(f64, f64)> = None;
            for p in 0..=PROBEN {
                let t = anzahl(p) / anzahl(PROBEN);
                let d = steigung_bei(i, t, werte, stapel)?;
                if let Some((t0, d0)) = vorher
                    && d0 > 0.0
                    && d <= 0.0
                {
                    let (mut a, mut b) = (t0, t);
                    for _ in 0..BISEKTIONEN {
                        let mitte = 0.5 * (a + b);
                        if steigung_bei(i, mitte, werte, stapel)? > 0.0 {
                            a = mitte;
                        } else {
                            b = mitte;
                        }
                    }
                    merke(i, 0.5 * (a + b), werte, stapel)?;
                }
                vorher = Some((t, d));
            }
        }
        let oben = vorzeichen * bestes;
        let abstand = (oben - zweites) / oben.abs().max(f64::MIN_POSITIVE);
        (zweites.is_finite() && abstand <= KNAPPER_BUCKEL).then_some(abstand.max(0.0))
    }

    /// Intervall und `t` des größten (oder kleinsten) Werts einer Formel.
    #[expect(
        clippy::too_many_arguments,
        reason = "Plan, Gitter, Formel und Belegung gehören zu einer Suche"
    )]
    fn extrem(
        &self,
        nr: usize,
        geo: &Geometrie,
        gitter: &[f64],
        formel: &Formel,
        art: Kennart,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<(usize, f64, f64)> {
        let plan = self.plan(nr)?;
        let vorzeichen = if art.sucht_groesstes() { 1.0 } else { -1.0 };
        let mut bestes: Option<(usize, f64, f64)> = None;
        let wert_bei = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
            let punkt = plan.punkt(geo, gitter, i, t)?;
            setze_punkt(werte, plan.basis, &punkt.werte)?;
            Some(vorzeichen * formel.wert(werte, stapel)?)
        };
        let steigung_bei = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
            let punkt = plan.punkt(geo, gitter, i, t)?;
            setze_punkt(werte, plan.basis, &punkt.werte)?;
            Some(vorzeichen * formel.nach_t(werte, &punkt, stapel)?)
        };
        // Erst nur Werte an den Proben: Ein Intervall kommt in Frage, wenn sein größter
        // Probenwert plus die größte Änderung zwischen zwei Proben das beste erreicht.
        let n = geo.intervalle();
        let mut grob = Vec::with_capacity(n);
        let mut oben = f64::NEG_INFINITY;
        for i in 0..n {
            let mut groesster = f64::NEG_INFINITY;
            let mut schwankung = 0.0_f64;
            let mut vorher: Option<f64> = None;
            for p in 0..=PROBEN {
                let e = wert_bei(i, anzahl(p) / anzahl(PROBEN), werte, stapel)?;
                groesster = groesster.max(e);
                if let Some(v) = vorher {
                    schwankung = schwankung.max((e - v).abs());
                }
                vorher = Some(e);
            }
            oben = oben.max(groesster);
            grob.push(groesster + schwankung);
        }
        let mut kandidaten = Vec::with_capacity(4);
        for (i, &grenze) in grob.iter().enumerate() {
            if grenze < oben {
                continue;
            }
            kandidaten.clear();
            kandidaten.extend([0.0, 1.0]);
            let mut vorher: Option<(f64, f64)> = None;
            for p in 0..=PROBEN {
                let t = anzahl(p) / anzahl(PROBEN);
                let d = steigung_bei(i, t, werte, stapel)?;
                if let Some((t0, d0)) = vorher
                    && d0 > 0.0
                    && d <= 0.0
                {
                    // Steigung von + nach -: ein Maximum dazwischen.
                    let (mut a, mut b) = (t0, t);
                    for _ in 0..BISEKTIONEN {
                        let mitte = 0.5 * (a + b);
                        let dm = steigung_bei(i, mitte, werte, stapel)?;
                        if dm > 0.0 {
                            a = mitte;
                        } else {
                            b = mitte;
                        }
                    }
                    kandidaten.push(0.5 * (a + b));
                }
                vorher = Some((t, d));
            }
            for &t in &kandidaten {
                let e = wert_bei(i, t, werte, stapel)?;
                if bestes.is_none_or(|(_, _, b)| e > b) {
                    bestes = Some((i, t, e));
                }
            }
        }
        bestes.map(|(i, t, e)| (i, t, vorzeichen * e))
    }

    /// Intervall und `t` der ersten Stelle, an der `formel` (links - rechts) die Schwelle
    /// erfüllt.
    #[expect(
        clippy::too_many_arguments,
        reason = "Plan, Gitter, Formel und Belegung gehören zu einer Suche"
    )]
    fn erste(
        &self,
        nr: usize,
        geo: &Geometrie,
        gitter: &[f64],
        formel: &Formel,
        schwelle: Schwelle,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<(usize, f64)> {
        let plan = self.plan(nr)?;
        let gilt = |d: f64| match schwelle {
            Schwelle::AbGleich => d >= 0.0,
            Schwelle::Ueber => d > 0.0,
            Schwelle::BisGleich => d <= 0.0,
            Schwelle::Unter => d < 0.0,
        };
        let wert_bei = |i: usize, t: f64, werte: &mut [f64], stapel: &mut Vec<f64>| {
            let punkt = plan.punkt(geo, gitter, i, t)?;
            setze_punkt(werte, plan.basis, &punkt.werte)?;
            formel.wert(werte, stapel)
        };
        if gilt(wert_bei(0, 0.0, werte, stapel)?) {
            return Some((0, 0.0));
        }
        for i in 0..geo.intervalle() {
            let mut t0 = 0.0;
            for p in 1..=PROBEN {
                let t = anzahl(p) / anzahl(PROBEN);
                if gilt(wert_bei(i, t, werte, stapel)?) {
                    let (mut a, mut b) = (t0, t);
                    for _ in 0..BISEKTIONEN {
                        let mitte = 0.5 * (a + b);
                        if gilt(wert_bei(i, mitte, werte, stapel)?) {
                            b = mitte;
                        } else {
                            a = mitte;
                        }
                    }
                    return Some((i, b));
                }
                t0 = t;
            }
        }
        None
    }

    /// Wert und Ableitung nach der Laufgröße einer Formel am Knoten `knoten`, aus den
    /// Zuständen am Knoten (dort gilt die hohe Ordnung der Kollokation). Höchste Ableitungen
    /// und algebraische Werte folgen aus den Feldblöcken am Knoten statt aus der
    /// Extrapolation der Stufen, ihre Ableitungen aus den abgeleiteten Feldblöcken (gleiche
    /// Jacobi-Matrix). `None`, wenn die Feldblöcke am Knoten nicht eindeutig lösbar sind.
    #[expect(
        clippy::too_many_arguments,
        reason = "Plan, Gitter, Knoten, Formel und Belegung gehören zu einer Auswertung"
    )]
    fn am_knoten(
        &self,
        nr: usize,
        geo: &Geometrie,
        gitter: &[f64],
        knoten: usize,
        formel: &Formel,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<(f64, f64)> {
        let plan = self.plan(nr)?;
        let punkt = Self::knotenpunkt(plan, geo, gitter, knoten)?;
        let (wert, ableitung, ..) = Self::steigung_bei(
            plan,
            geo,
            punkt.abschnitt,
            punkt.werte,
            formel,
            werte,
            stapel,
        )?;
        Some((wert, ableitung))
    }

    /// Der Punkt am Knoten `knoten` (am letzten Knoten das Ende des letzten Intervalls).
    fn knotenpunkt(
        plan: &Laufplan,
        geo: &Geometrie,
        gitter: &[f64],
        knoten: usize,
    ) -> Option<Punkt> {
        let n = geo.intervalle();
        if knoten >= n {
            plan.punkt(geo, gitter, n.checked_sub(1)?, 1.0)
        } else {
            plan.punkt(geo, gitter, knoten, 0.0)
        }
    }

    /// Wert und Ableitung nach der Laufgröße einer Formel aus Laufgröße und Zuständen `p`
    /// (die ersten `1 + ny` Plätze) im Abschnitt `abschnitt`: höchste Ableitungen und
    /// algebraische Werte aus den Feldblöcken, ihre Ableitungen aus den abgeleiteten
    /// Feldblöcken. Dazu die Ableitung jedes Platzes nach der Laufgröße.
    fn steigung_bei(
        plan: &Laufplan,
        geo: &Geometrie,
        abschnitt: usize,
        mut p: Vec<f64>,
        formel: &Formel,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<(f64, f64, Vec<f64>, Vec<usize>)> {
        let anfang = 1 + plan.ny();
        let m = plan.nf() + plan.alg;
        if plan.bloecke.len() != m {
            return None;
        }
        let wahl = plan.waehle(geo, werte, stapel)?;
        let bloecke: Vec<&Formel> = (0..m)
            .map(|b| plan.blockformel(b, abschnitt, &wahl))
            .collect::<Option<_>>()?;
        let jacobi = |werte: &[f64], stapel: &mut Vec<f64>| -> Option<Vec<Vec<f64>>> {
            let mut a = vec![vec![0.0; m]; m];
            for (f, zeile) in bloecke.iter().zip(a.iter_mut()) {
                for (platz, d) in f.ableitungen(werte, stapel)? {
                    if let Platz::Punkt(o) = platz
                        && o >= anfang
                        && let Some(z) = zeile.get_mut(o - anfang)
                    {
                        *z += d;
                    }
                }
            }
            Some(a)
        };
        // Newton für höchste Ableitungen und algebraische Werte am Knoten.
        for _ in 0..20 {
            setze_punkt(werte, plan.basis, &p)?;
            let rest: Vec<f64> = bloecke
                .iter()
                .map(|f| f.wert.wert(werte, stapel))
                .collect::<Option<_>>()?;
            let a = jacobi(werte, stapel)?;
            let d = super::loese_linear(a, rest.iter().map(|r| -r).collect())?;
            let mut groesster = 0.0_f64;
            for (j, dj) in d.iter().enumerate() {
                let v = p.get_mut(anfang + j)?;
                groesster = groesster.max(dj.abs() / v.abs().max(f64::MIN_POSITIVE));
                *v += dj;
            }
            if groesster <= 1e-14 || d.iter().all(|x| *x == 0.0) {
                break;
            }
        }
        setze_punkt(werte, plan.basis, &p)?;
        // Ableitung jedes Platzes nach x: x' = 1, Zustände aus dem nächsten Zustand oder der
        // höchsten Ableitung, höchste Ableitungen und algebraische Werte aus den
        // abgeleiteten Feldblöcken.
        let mut strich = vec![0.0; plan.breite()];
        *strich.first_mut()? = 1.0;
        for s in 0..plan.ny() {
            let v = match plan.oben.iter().position(|&o| o == s) {
                Some(f) => *p.get(anfang + f)?,
                None => *p.get(2 + s)?,
            };
            *strich.get_mut(1 + s)? = v;
        }
        let a = jacobi(werte, stapel)?;
        let mut rechts = Vec::with_capacity(m);
        let mut skalare = Vec::new();
        for f in &bloecke {
            let mut summe = 0.0;
            for (platz, d) in f.ableitungen(werte, stapel)? {
                match platz {
                    Platz::Punkt(o) if o < anfang => summe += d * strich.get(o)?,
                    Platz::Skalar(i) => skalare.push(i),
                    _ => {}
                }
            }
            rechts.push(-summe);
        }
        let d = super::loese_linear(a, rechts)?;
        for (j, dj) in d.iter().enumerate() {
            *strich.get_mut(anfang + j)? = *dj;
        }
        let wert = formel.wert(werte, stapel)?;
        let mut ableitung = 0.0;
        for (platz, d) in formel.ableitungen(werte, stapel)? {
            match platz {
                Platz::Punkt(o) => ableitung += d * strich.get(o)?,
                Platz::Skalar(i) => skalare.push(i),
                Platz::Kennzahl(_) => {}
            }
        }
        skalare.sort_unstable();
        skalare.dedup();
        Some((wert, ableitung, strich, skalare))
    }

    /// Steigung `S = dE/dx` einer Formel am Knoten (aus den Feldblöcken wie
    /// [`Self::am_knoten`]), ihre Ableitung nach der Laufgröße und ihre Ableitungen nach den
    /// Plätzen, von denen sie abhängt: Laufgröße und Zustände am Knoten sowie Größen des Orts
    /// (bezogene Differenzen, die Feldblöcke liefern die höchsten Ableitungen). Ohne
    /// Ableitungen der Kollokationspolynome, die am Knoten springen.
    #[expect(
        clippy::too_many_arguments,
        reason = "Plan, Gitter, Knoten, Formel und Belegung gehören zu einer Auswertung"
    )]
    fn steigung_am_knoten(
        &self,
        nr: usize,
        geo: &Geometrie,
        gitter: &[f64],
        knoten: usize,
        formel: &Formel,
        werte: &mut [f64],
        stapel: &mut Vec<f64>,
    ) -> Option<Knotensteigung> {
        const SCHRITT: f64 = 1e-5;
        let plan = self.plan(nr)?;
        let punkt = Self::knotenpunkt(plan, geo, gitter, knoten)?;
        let anfang = 1 + plan.ny();
        let massstab = plan.massstaebe(geo, gitter);
        let mut steigung = |p: Vec<f64>, werte: &mut [f64]| {
            Self::steigung_bei(plan, geo, punkt.abschnitt, p, formel, werte, stapel)
        };
        let (_, s0, strich, skalare) = steigung(punkt.werte.clone(), werte)?;
        let mut zweite = 0.0;
        let mut d = Vec::new();
        for o in 0..anfang {
            let h = SCHRITT * massstab.get(o)?;
            let mut p = punkt.werte.clone();
            *p.get_mut(o)? += h;
            let (_, plus, ..) = steigung(p.clone(), werte)?;
            *p.get_mut(o)? -= 2.0 * h;
            let (_, minus, ..) = steigung(p, werte)?;
            let ds = (plus - minus) / (2.0 * h);
            zweite += ds * strich.get(o)?;
            d.push((Platz::Punkt(o), ds));
        }
        for i in skalare {
            let alt = *werte.get(i)?;
            let h = SCHRITT * if alt == 0.0 { 1.0 } else { alt.abs() };
            *werte.get_mut(i)? = alt + h;
            let plus = steigung(punkt.werte.clone(), werte).map(|s| s.1);
            *werte.get_mut(i)? = alt - h;
            let minus = steigung(punkt.werte.clone(), werte).map(|s| s.1);
            *werte.get_mut(i)? = alt;
            d.push((Platz::Skalar(i), (plus? - minus?) / (2.0 * h)));
        }
        Some((s0, zweite, d))
    }

    /// Geschätzter relativer Fehler je Intervall eines aktiven Plans: Rest der Kollokation
    /// an Stellen zwischen den Kollokationsstellen. Für `der(w^(m)) = w^(m+1)` und Blöcke mit
    /// höchster Ableitung ist es der Fehler, den der Rest über die Intervallbreite in den
    /// Zustand trägt (`h · Rest / Maßstab`), für algebraische Blöcke der bezogene Rest.
    fn fehler(&self, stand: &Stand, nr: usize, ort_werte: &[f64]) -> Option<Vec<f64>> {
        let plan = self.plan(nr)?;
        let (gitter, geo) = self.gitter(stand, nr)?;
        let massstab = plan.massstaebe(geo, gitter);
        let mut werte = vec![0.0; self.rechnung.laenge];
        werte.get_mut(..ort_werte.len())?.copy_from_slice(ort_werte);
        let mut stapel = Vec::new();
        setze_punkt(&mut werte, plan.basis, &massstab)?;
        let oben_anfang = 1 + plan.ny();
        let oben_ende = oben_anfang + plan.nf();
        let mut bloecke = Vec::with_capacity(plan.bloecke.len());
        for (_, b) in &plan.bloecke {
            let mut betrag = 0.0_f64;
            // Verhältnis Steigung zu Zustand der höchsten Ableitungen im Block.
            let mut je_h: Option<f64> = None;
            for f in b.formeln() {
                betrag = betrag.max(f.betrag.wert(&werte, &mut stapel)?);
                for (p, _) in &f.ableitungen {
                    if let Platz::Punkt(o) = *p
                        && (oben_anfang..oben_ende).contains(&o)
                    {
                        let f_nr = o - oben_anfang;
                        let s = *plan.oben.get(f_nr)?;
                        let k = massstab.get(o)? / massstab.get(1 + s)?;
                        je_h = Some(je_h.map_or(k, |v| v.max(k)));
                    }
                }
            }
            bloecke.push((fest(betrag), je_h));
        }
        let wahl = plan.waehle(geo, &mut werte, &mut stapel)?;
        let n = geo.intervalle();
        let mut aus = Vec::with_capacity(n);
        let aufgeloest = AUFLOESUNG * geo.spanne();
        for i in 0..n {
            let iv = geo.intervall(i)?;
            let h = iv.h;
            let mut e = 0.0_f64;
            if h <= aufgeloest {
                aus.push(0.0);
                continue;
            }
            for &t in geo.netz.verfahren.pruefstellen() {
                let punkt = plan.punkt(geo, gitter, i, t)?;
                for s in 0..plan.ny() {
                    if plan.oben.contains(&s) || h <= 0.0 {
                        continue;
                    }
                    let d = punkt.ddt.get(1 + s)? / h - punkt.werte.get(2 + s)?;
                    e = e.max(d.abs() * h / massstab.get(1 + s)?);
                }
                setze_punkt(&mut werte, plan.basis, &punkt.werte)?;
                for (b, &(betrag, je_h)) in bloecke.iter().enumerate() {
                    let f = plan.blockformel(b, iv.abschnitt, &wahl)?;
                    let r = f.wert.wert(&werte, &mut stapel)?;
                    let faktor = je_h.map_or(1.0, |k| h * k);
                    e = e.max(r.abs() / betrag * faktor);
                }
            }
            aus.push(if e.is_finite() { e } else { f64::NAN });
        }
        Some(aus)
    }

    /// Wertet alle Zeilen am Stand aus: Gitterzeilen der aktiven Pläne, dann die Zeilen
    /// des Teils. Reste roh (`links - rechts`), dazu die Größenordnung jeder Zeile.
    #[expect(
        clippy::too_many_lines,
        reason = "Kollokation, Stetigkeit und Bedingungen in einem Gang"
    )]
    fn auswerten(
        &self,
        stand: &Stand,
        teil: Option<&Feldteil>,
        ort_werte: &[f64],
        mit_gradient: bool,
        nur_bedingungen: bool,
    ) -> Option<Auswertung> {
        let mut werte = vec![0.0; self.rechnung.laenge];
        werte.get_mut(..ort_werte.len())?.copy_from_slice(ort_werte);
        // Sprunghöhen aktiver Pläne stehen im Ort (Schwanz).
        let mut stapel = Vec::new();
        let mut aus = Auswertung {
            reste: Vec::new(),
            groessen: Vec::new(),
            zeilen: Vec::new(),
            herkunft: Vec::new(),
        };
        for &(nr, versatz) in &self.aufbau.aktiv {
            let plan = self.plan(nr)?;
            let (gitter, geo) = self.gitter(stand, nr)?;
            let c = geo.netz.verfahren.stellen();
            let gewichte = geo.netz.verfahren.basis(1.0).int;
            let massstab = plan.massstaebe(geo, gitter);
            // Größenordnung jedes Feldblocks aus den Maßstäben der Plätze.
            setze_punkt(&mut werte, plan.basis, &massstab)?;
            let mut block_groesse = Vec::with_capacity(plan.bloecke.len());
            for (_, b) in &plan.bloecke {
                let mut groesste = 0.0_f64;
                for f in b.formeln() {
                    groesste = groesste.max(f.betrag.wert(&werte, &mut stapel)?);
                }
                block_groesse.push(fest(groesste));
            }
            let wahl = plan.waehle(geo, &mut werte, &mut stapel)?;
            let n = geo.intervalle();
            for i in 0..n {
                let iv = geo.intervall(i)?;
                let h = iv.h;
                for (q, &cq) in c.iter().enumerate() {
                    let punkt = plan.punkt(geo, gitter, i, cq)?;
                    // Kinematik: K_{w^(m)} = Y_{w^(m+1)}.
                    for s in 0..plan.ny() {
                        if plan.oben.contains(&s) {
                            continue;
                        }
                        let k = *gitter.get(plan.spalte_k(i, q, s))?;
                        let y = *punkt.werte.get(2 + s)?;
                        aus.reste.push(k - y);
                        aus.groessen.push(*massstab.get(2 + s)?);
                        let mut g = Vec::new();
                        if mit_gradient {
                            g.push((versatz + plan.spalte_k(i, q, s), 1.0));
                            self.kette(
                                nr,
                                geo,
                                &punkt,
                                &[(Platz::Punkt(2 + s), 1.0)],
                                -1.0,
                                &werte,
                                &mut g,
                            )?;
                        }
                        aus.zeilen.push(g);
                        aus.herkunft.push(Herkunft::Zustand {
                            plan: nr,
                            zustand: s,
                        });
                    }
                    // Feldblöcke.
                    for (b, &groesse) in block_groesse.iter().enumerate() {
                        let formel = plan.blockformel(b, iv.abschnitt, &wahl)?;
                        let (wert, g) = self.am_punkt(
                            nr,
                            geo,
                            &punkt,
                            formel,
                            &mut werte,
                            &mut stapel,
                            mit_gradient,
                        )?;
                        aus.reste.push(wert);
                        aus.groessen.push(groesse);
                        aus.zeilen.push(g);
                        aus.herkunft
                            .push(Herkunft::Feldblock { plan: nr, block: b });
                    }
                }
                // Stetigkeit und Sprünge am Ende des Intervalls.
                let knoten = i + 1;
                for s in 0..plan.ny() {
                    let y0 = *gitter.get(plan.spalte_y(i, s))?;
                    let y1 = *gitter.get(plan.spalte_y(knoten, s))?;
                    let mut summe = 0.0;
                    for (q, &bq) in gewichte.iter().enumerate() {
                        summe += bq * gitter.get(plan.spalte_k(i, q, s))?;
                    }
                    let mut rest = y1 - y0 - h * summe;
                    let mut g = Vec::new();
                    if knoten < n
                        && let Some(k) = geo.netz.bruch_am_knoten(knoten)
                    {
                        for sprung in plan.spruenge.iter().filter(|sp| sp.zustand == s) {
                            if self.bruchstelle(nr, sprung.stelle)? == k {
                                let index = *self.rechnung.index.get(&sprung.freiheit)?;
                                rest -= *werte.get(index)?;
                                if mit_gradient {
                                    let (spalte, f) = self.schwanz(index, &werte)?;
                                    g.push((spalte, -f));
                                }
                            }
                        }
                    }
                    aus.reste.push(rest);
                    aus.groessen.push(*massstab.get(1 + s)?);
                    if mit_gradient {
                        g.push((versatz + plan.spalte_y(knoten, s), 1.0));
                        g.push((versatz + plan.spalte_y(i, s), -1.0));
                        for (q, &bq) in gewichte.iter().enumerate() {
                            g.push((versatz + plan.spalte_k(i, q, s), -h * bq));
                        }
                        let k = iv.abschnitt;
                        for (kk, dh) in [(k, -iv.dtau), (k + 1, iv.dtau)] {
                            for &(spalte, cc) in geo.dp.get(kk)? {
                                g.push((spalte, -summe * dh * cc));
                            }
                        }
                    }
                    aus.zeilen.push(g);
                    aus.herkunft.push(Herkunft::Zustand {
                        plan: nr,
                        zustand: s,
                    });
                }
            }
        }
        let Some(teil) = teil else {
            return Some(aus);
        };
        // Kennzahlen, dann die Zeilen des Teils.
        let mut gradienten = Vec::with_capacity(teil.kennzahlen.len());
        let mut massstaebe = Vec::with_capacity(teil.kennzahlen.len());
        for (k, kennzahl) in teil.kennzahlen.iter().enumerate() {
            let (wert, massstab, g) =
                self.kennzahl(stand, kennzahl, &mut werte, &mut stapel, mit_gradient)?;
            *werte.get_mut(teil.basis + k)? = wert;
            massstaebe.push(massstab);
            gradienten.push(g);
        }
        let mut betraege = werte.clone();
        for (k, m) in massstaebe.iter().enumerate() {
            *betraege.get_mut(teil.basis + k)? = *m;
        }
        for (nummer, zeile) in
            teil.zeilen.iter().enumerate().filter(|(n, z)| {
                !nur_bedingungen || (z.bedingung && !self.aufbau.aussen.contains(n))
            })
        {
            let rest = zeile.formel.wert(&werte, &mut stapel)?;
            let betrag = zeile.formel.betrag.wert(&betraege, &mut stapel)?;
            aus.reste.push(rest);
            aus.groessen.push(fest(betrag.max(rest.abs())));
            let mut g = Vec::new();
            if mit_gradient {
                for (platz, d) in zeile.formel.ableitungen(&werte, &mut stapel)? {
                    match platz {
                        Platz::Skalar(i) => {
                            if let Some((s, f)) = self.schwanz(i, &werte) {
                                g.push((s, d * f));
                            }
                        }
                        Platz::Kennzahl(k) => {
                            for &(s, c) in gradienten.get(k)? {
                                g.push((s, d * c));
                            }
                        }
                        Platz::Punkt(_) => return None,
                    }
                }
            }
            aus.zeilen.push(g);
            aus.herkunft.push(Herkunft::Teil(nummer));
        }
        Some(aus)
    }
}

impl Laufplan {
    /// Die Feldblöcke ohne höchste Ableitung, je einem algebraischen Verlauf zugeordnet, den
    /// sie lesen: `(Block, Nummer des algebraischen Verlaufs)`. Diese Paare lassen sich an
    /// einem Punkt für sich auflösen ([`Rechner::ziehe_nach`]).
    fn algebraische_paare(&self) -> Vec<(usize, usize)> {
        let erster = 1 + self.ny() + self.nf();
        let oben = 1 + self.ny()..erster;
        // Je Block ohne höchste Ableitung: die algebraischen Verläufe, die er liest.
        let kanten: Vec<Option<Vec<usize>>> = self
            .bloecke
            .iter()
            .map(|(_, b)| {
                let mut liest = Vec::new();
                for f in b.formeln() {
                    for (platz, _) in &f.ableitungen {
                        let Platz::Punkt(p) = platz else { continue };
                        if oben.contains(p) {
                            return None;
                        }
                        if let Some(a) = p.checked_sub(erster)
                            && !liest.contains(&a)
                        {
                            liest.push(a);
                        }
                    }
                }
                Some(liest)
            })
            .collect();
        // Größte Zuordnung über verlängernde Wege.
        let mut block_von: Vec<Option<usize>> = vec![None; self.alg];
        for b in 0..self.bloecke.len() {
            let mut besucht = vec![false; self.alg];
            verlaengere(b, &kanten, &mut besucht, &mut block_von);
        }
        let mut paare: Vec<(usize, usize)> = block_von
            .iter()
            .enumerate()
            .filter_map(|(a, b)| b.map(|b| (b, a)))
            .collect();
        paare.sort_unstable();
        paare
    }
}

impl Rechner<'_> {
    /// Zieht die algebraischen Verläufe der aktiven Pläne nach: An jeder Stufe werden die
    /// Feldblöcke ohne Ableitung (`I = pi/64*d^4`, Fälle über der Laufgröße) nach ihren
    /// Verläufen aufgelöst, zu den Zuständen und Größen des Stands. Danach sind diese Blöcke
    /// erfüllt, und ein Schritt des Newton misst sich nur an den übrigen Zeilen: Ein Verlauf
    /// im Nenner (`der(phi) = -M/(E*I)`) folgt einem geänderten Maß genau statt nur linear.
    /// Stufen, an denen das nicht gelingt, bleiben, wie sie sind.
    fn ziehe_nach(&self, stand: &mut Stand, ort_werte: &[f64]) -> Option<()> {
        let mut werte = vec![0.0; self.rechnung.laenge];
        werte.get_mut(..ort_werte.len())?.copy_from_slice(ort_werte);
        let mut stapel = Vec::new();
        for &(nr, versatz) in &self.aufbau.aktiv {
            let plan = self.plan(nr)?;
            let paare = plan.algebraische_paare();
            if paare.is_empty() {
                continue;
            }
            let erster = 1 + plan.ny() + plan.nf();
            let mut neu: Vec<(usize, f64)> = Vec::new();
            {
                let (gitter, geo) = self.gitter(stand, nr)?;
                let c = geo.netz.verfahren.stellen();
                let wahl = plan.waehle(geo, &mut werte, &mut stapel)?;
                for i in 0..geo.intervalle() {
                    let iv = geo.intervall(i)?;
                    let mut formeln = Vec::with_capacity(paare.len());
                    for &(b, _) in &paare {
                        formeln.push(plan.blockformel(b, iv.abschnitt, &wahl)?);
                    }
                    for (q, &cq) in c.iter().enumerate() {
                        let punkt = plan.punkt(geo, gitter, i, cq)?;
                        setze_punkt(&mut werte, plan.basis, &punkt.werte)?;
                        let geloest = loese_am_punkt(
                            &formeln,
                            &paare,
                            plan.basis,
                            erster,
                            &mut werte,
                            &mut stapel,
                        );
                        if geloest.is_some() {
                            for &(_, a) in &paare {
                                neu.push((
                                    versatz + plan.spalte_z(i, q, a),
                                    *werte.get(plan.basis + erster + a)?,
                                ));
                            }
                        }
                    }
                }
            }
            for (spalte, wert) in neu {
                *stand.gitter.get_mut(spalte)? = wert;
            }
        }
        Some(())
    }
}

/// Ein verlängernder Weg für [`Laufplan::algebraische_paare`]: sucht dem Block `b` einen
/// algebraischen Verlauf, den er liest, und räumt dafür nötigenfalls andere Blöcke um.
fn verlaengere(
    b: usize,
    kanten: &[Option<Vec<usize>>],
    besucht: &mut [bool],
    block_von: &mut [Option<usize>],
) -> bool {
    let Some(Some(liest)) = kanten.get(b) else {
        return false;
    };
    for &a in liest {
        if besucht.get(a).copied().unwrap_or(true) {
            continue;
        }
        if let Some(v) = besucht.get_mut(a) {
            *v = true;
        }
        let frei = match block_von.get(a).copied().flatten() {
            None => true,
            Some(anderer) => verlaengere(anderer, kanten, besucht, block_von),
        };
        if frei {
            if let Some(ziel) = block_von.get_mut(a) {
                *ziel = Some(b);
            }
            return true;
        }
    }
    false
}
/// Löst die Formeln `formeln` (je Paar eine) am Punkt nach den algebraischen Verläufen der
/// `paare` auf; ihre Werte stehen in `werte` ab `basis + erster` (`erster`: ihr erster
/// lokaler Platz). `None`, wenn der Newton am Punkt
/// nicht in [`NACHZIEH_SCHRITTE`] Schritten aufgeht.
fn loese_am_punkt(
    formeln: &[&Formel],
    paare: &[(usize, usize)],
    basis: usize,
    erster: usize,
    werte: &mut [f64],
    stapel: &mut Vec<f64>,
) -> Option<()> {
    let m = paare.len();
    for _ in 0..NACHZIEH_SCHRITTE {
        let mut a = vec![vec![0.0; m]; m];
        let mut rest = Vec::with_capacity(m);
        let mut geloest = true;
        for (formel, reihe) in formeln.iter().zip(a.iter_mut()) {
            let r = formel.wert(werte, stapel)?;
            let betrag = fest(formel.betrag.wert(werte, stapel)?);
            geloest &= r.abs() <= NACHZIEH_GENAU * betrag;
            // Nur die Ableitungen nach den gesuchten Verläufen; die nach festen Größen sind
            // lang und gehen hier nicht ein.
            let d = formel.ableitungen_von(werte, stapel, |p| match p {
                Platz::Punkt(p) => paare.iter().any(|&(_, alg)| p == erster + alg),
                Platz::Skalar(_) | Platz::Kennzahl(_) => false,
            })?;
            for (platz, d) in d {
                if let Platz::Punkt(p) = platz
                    && let Some(k) = paare.iter().position(|&(_, alg)| p == erster + alg)
                {
                    *reihe.get_mut(k)? += d;
                }
            }
            rest.push(-r);
        }
        if geloest {
            return Some(());
        }
        let schritt = super::loese_linear(a, rest)?;
        for (&(_, alg), d) in paare.iter().zip(schritt) {
            let ziel = werte.get_mut(basis + erster + alg)?;
            *ziel += d;
            if !ziel.is_finite() {
                return None;
            }
        }
    }
    None
}

/// Schritt in `t` für die Ableitungen am Ort einer Kennzahl.
const ORT_EPS: f64 = 1e-4;

/// Steigung einer Formel am Knoten, ihre Ableitung nach der Laufgröße und ihre Ableitungen
/// nach den Plätzen ([`Rechner::steigung_am_knoten`]).
type Knotensteigung = (f64, f64, Vec<(Platz, f64)>);

/// Was [`Rechner::genauer_ort`] über eine Kennzahl braucht.
struct Ortsuche<'a> {
    nr: usize,
    geo: &'a Geometrie,
    gitter: &'a [f64],
    formel: &'a Formel,
    /// `true`: Extrem (`dE/dx = 0`), sonst erste Stelle (`g = 0`).
    extrem: bool,
    kennstelle: Option<usize>,
}

/// Liegt `(i, t)` an einem Kennknoten (in einem seiner beiden Intervalle), der Knoten selbst.
fn am_kennknoten(knoten: Option<usize>, n: usize, i: usize, t: f64) -> Option<(usize, f64)> {
    match knoten {
        Some(kn) if i + 1 >= kn && i <= kn => {
            if kn >= n {
                Some((n.checked_sub(1)?, 1.0))
            } else {
                Some((kn, 0.0))
            }
        }
        _ => Some((i, t)),
    }
}

fn fest(v: f64) -> f64 {
    if v > 0.0 && v.is_finite() { v } else { 1.0 }
}

impl Feldrechnung {
    /// Lage der Bruchstellen eines Plans an den Werten des Orts: aufsteigend, gleiche
    /// zusammengelegt. `kenn` gibt je Kennstelle ihren Anteil am Bereich, wenn sie ein
    /// Knoten sein soll; fällt sie auf eine Stelle, ist sie keiner.
    #[expect(
        clippy::too_many_lines,
        reason = "Stellen, Kennstellen und Plätze in einem Gang"
    )]
    fn lage(
        &self,
        nr: usize,
        werte: &dyn Fn(GroesseId) -> Option<f64>,
        kenn: &[Option<f64>],
    ) -> Result<(Lage, Vec<f64>), RechenFehler> {
        let plan = self.plaene.get(nr).ok_or(RechenFehler::intern())?;
        let wert_von = |a: &Ausdruck| {
            a.wert(&|g| werte(g))
                .filter(|w| w.is_finite())
                .ok_or(RechenFehler::intern())
        };
        let von = wert_von(plan.stellen.first().ok_or(RechenFehler::intern())?)?;
        let bis = wert_von(plan.stellen.get(1).ok_or(RechenFehler::intern())?)?;
        if bis <= von {
            return Err(RechenFehler::Verlauf(Verlaufsgrund::BereichLeer {
                lauf: plan.name.clone(),
                von,
                bis,
            }));
        }
        let spanne = bis - von;
        let rand = GLEICHE_STELLE * spanne;
        let mut stellen: Vec<(usize, f64)> = Vec::with_capacity(plan.stellen.len());
        for (s, a) in plan.stellen.iter().enumerate() {
            let w = wert_von(a)?;
            let innen = plan.spruenge.iter().any(|sp| sp.stelle == s);
            let knick = plan.stellen_knick.get(s).copied().unwrap_or(false);
            let ausserhalb = if innen {
                w <= von + rand || w >= bis - rand
            } else {
                w < von - rand || w > bis + rand
            };
            if ausserhalb && !knick {
                return Err(RechenFehler::Verlauf(Verlaufsgrund::StelleAusserhalb {
                    block: plan.stellen_block.get(s).cloned().unwrap_or_default(),
                    stelle: w,
                    von,
                    bis,
                }));
            }
            stellen.push((s, w.clamp(von, bis)));
        }
        stellen.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut platz = vec![0; plan.stellen.len()];
        let mut traeger: Vec<Traeger> = Vec::new();
        let mut p: Vec<f64> = Vec::new();
        for (s, w) in stellen {
            let neu = p.last().is_none_or(|&letzte| w - letzte > rand);
            if neu {
                p.push(w);
                traeger.push(Traeger::Stelle(s));
            }
            // Die Grenzen tragen ihre Bruchstelle selbst.
            if s <= 1
                && let Some(t) = traeger.last_mut()
            {
                *t = Traeger::Stelle(s);
                if let Some(letzte) = p.last_mut() {
                    *letzte = w;
                }
            }
            *platz.get_mut(s).ok_or(RechenFehler::intern())? = traeger.len() - 1;
        }
        // Kennstellen zwischen die Stellen einsortieren.
        let mut kennliste: Vec<(usize, f64, f64)> = kenn
            .iter()
            .enumerate()
            .filter_map(|(k, a)| a.map(|a| (k, a, von + a * spanne)))
            .filter(|&(_, _, x)| x > von + rand && x < bis - rand)
            .filter(|&(_, _, x)| p.iter().all(|&q| (q - x).abs() > rand))
            .collect();
        kennliste.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut kplatz: Vec<Option<usize>> = vec![None; kenn.len()];
        let mut zusammen: Vec<(Traeger, f64)> =
            traeger.iter().copied().zip(p.iter().copied()).collect();
        for (k, anteil, x) in kennliste {
            let gleich = zusammen
                .iter()
                .position(|&(t, q)| matches!(t, Traeger::Kenn { .. }) && (q - x).abs() <= rand);
            if gleich.is_none() {
                let ort = zusammen.partition_point(|&(_, q)| q < x);
                zusammen.insert(ort, (Traeger::Kenn { nr: k, anteil }, x));
            }
            *kplatz.get_mut(k).ok_or(RechenFehler::intern())? = Some(k);
        }
        // Plätze nach dem Einsortieren.
        let traeger: Vec<Traeger> = zusammen.iter().map(|&(t, _)| t).collect();
        let p: Vec<f64> = zusammen.iter().map(|&(_, q)| q).collect();
        for (s, pl) in platz.iter_mut().enumerate() {
            *pl = traeger
                .iter()
                .position(|t| *t == Traeger::Stelle(s))
                .or_else(|| {
                    // Zusammengelegte Stelle: die Bruchstelle an ihrem Ort.
                    let w = plan.stellen.get(s).and_then(|a| wert_von(a).ok())?;
                    p.iter()
                        .position(|&q| (q - w.clamp(von, bis)).abs() <= rand)
                })
                .ok_or(RechenFehler::intern())?;
        }
        for (k, kp) in kplatz.iter_mut().enumerate() {
            if kp.is_some() {
                let x = kenn.get(k).copied().flatten().map(|a| von + a * spanne);
                *kp = x.and_then(|x| {
                    zusammen.iter().position(|&(t, q)| {
                        matches!(t, Traeger::Kenn { .. }) && (q - x).abs() <= rand
                    })
                });
            }
        }
        let netz = Arc::new(Netz::gleich(
            traeger.len().saturating_sub(1),
            START_JE_ABSCHNITT,
        ));
        Ok((
            Lage {
                platz,
                kenn: kplatz,
                traeger,
                netz,
            },
            p,
        ))
    }

    /// Geometrie aus einer Lage: Bruchstellen und ihre Ableitungen nach dem Schwanz.
    /// `schwanz(stelle, groesse)` gibt Spalte und `dx/du` einer Größe in einer Stelle.
    fn geometrie(
        &self,
        nr: usize,
        lage: &Lage,
        ort_werte: &[f64],
        schwanz: &dyn Fn(usize, usize) -> Option<(usize, f64)>,
    ) -> Option<Geometrie> {
        let plan = self.plaene.get(nr)?;
        let wert = |g: GroesseId| self.index.get(&g).and_then(|&i| ort_werte.get(i)).copied();
        let stelle = |s: usize| -> Option<(f64, Vec<(usize, f64)>)> {
            let a = plan.stellen.get(s)?;
            let x = a.wert(&wert).filter(|w| w.is_finite())?;
            let mut d = Vec::new();
            for g in a.groessen() {
                let i = *self.index.get(&g)?;
                if let Some((spalte, dx_du)) = schwanz(s, i) {
                    let ab = a.ableitung(g).wert(&wert)?;
                    if ab != 0.0 {
                        d.push((spalte, ab * dx_du));
                    }
                }
            }
            Some((x, d))
        };
        let (von, d_von) = stelle(0)?;
        let (bis, d_bis) = stelle(1)?;
        let mut p = Vec::with_capacity(lage.traeger.len());
        let mut dp = Vec::with_capacity(lage.traeger.len());
        for &t in &lage.traeger {
            match t {
                Traeger::Stelle(s) => {
                    let (x, d) = stelle(s)?;
                    p.push(x);
                    dp.push(d);
                }
                Traeger::Kenn { anteil, .. } => {
                    p.push(von + anteil * (bis - von));
                    let mut d: Vec<(usize, f64)> = d_von
                        .iter()
                        .map(|&(c, v)| (c, (1.0 - anteil) * v))
                        .collect();
                    d.extend(d_bis.iter().map(|&(c, v)| (c, anteil * v)));
                    dp.push(d);
                }
            }
        }
        p.windows(2)
            .all(|w| matches!(w, [a, b] if b > a))
            .then_some(Geometrie {
                p,
                dp,
                netz: Arc::clone(&lage.netz),
            })
    }
}

impl Ort<'_, '_> {
    /// Löst einen Teil mit Bedingungen an Verläufe (oder, ohne `teil_nr`, nur die Gitter
    /// der Pläne `nur`). `geloest` sind die Größen, die schon Werte haben.
    pub(super) fn loese_feldteil(
        &mut self,
        rechnung: &Feldrechnung,
        teil_nr: Option<usize>,
        teil: Option<&Teil>,
        nur: &[usize],
        geloest: &HashSet<GroesseId>,
    ) -> Result<usize, RechenFehler> {
        // Warm aus der Vorlage (voriger Lösung); scheitert das, kalt wie ohne.
        if let Some(vorlage) = self.vorlage.clone() {
            let sicherung = self.werte.clone();
            if let Ok(s) =
                self.loese_feldteil_mit(rechnung, teil_nr, teil, nur, geloest, Some(&vorlage))
            {
                return Ok(s);
            }
            self.werte = sicherung;
        }
        self.loese_feldteil_mit(rechnung, teil_nr, teil, nur, geloest, None)
    }

    /// Wie [`Self::loese_feldteil`], mit oder ohne Vorlage.
    #[expect(
        clippy::too_many_lines,
        reason = "Aufbau, Newton mit Dämpfung und Übernahme in einem Gang"
    )]
    fn loese_feldteil_mit(
        &mut self,
        rechnung: &Feldrechnung,
        teil_nr: Option<usize>,
        teil: Option<&Teil>,
        nur: &[usize],
        geloest: &HashSet<GroesseId>,
        vorlage: Option<&HashMap<Teilnetz, Gitterloesung>>,
    ) -> Result<usize, RechenFehler> {
        let feldteil = match teil_nr {
            Some(nr) => Some(rechnung.teile.get(&nr).ok_or(RechenFehler::intern())?),
            None => None,
        };
        let unbekannt: Vec<GroesseId> = teil.map(|t| t.groessen().collect()).unwrap_or_default();
        let unbekannt_menge: HashSet<GroesseId> = unbekannt.iter().copied().collect();
        if let Some(t) = feldteil {
            self.stimme_zahlen_ab(rechnung, t, &unbekannt, true);
        }
        if let Some(t) = feldteil {
            let dicht: HashSet<usize> = unbekannt
                .iter()
                .filter_map(|g| self.index.get(g).copied())
                .collect();
            self.pruefe_bedingungen(rechnung, t, &dicht)?;
        }
        // Aktive Pläne: gelesen und noch ohne Gitter.
        let mut plaene: Vec<usize> = feldteil.map(|t| t.plaene.clone()).unwrap_or_default();
        plaene.extend(nur);
        plaene.sort_unstable();
        plaene.dedup();
        let mut aktiv = Vec::new();
        let mut gitter = 0;
        let mut warm: Vec<(usize, Vec<f64>)> = Vec::new();
        let mut lagen: HashMap<usize, Lage> = HashMap::new();
        let mut freiheiten: HashSet<GroesseId> = HashSet::new();
        let mut schwanz: Vec<Schwanzspalte> = Vec::new();
        let index = self.index.clone();
        let ort_wert =
            |werte: &[f64], g: GroesseId| index.get(&g).and_then(|&i| werte.get(i)).copied();
        for &nr in &plaene {
            let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
            if self.gitter.contains_key(&plan.netz) {
                // Fest: Stellen dürfen nicht von Unbekannten dieses Teils abhängen.
                if plan
                    .stellen
                    .iter()
                    .any(|s| s.groessen().iter().any(|g| unbekannt_menge.contains(g)))
                {
                    let block = plan.stellen_block.iter().rev().find(|b| !b.is_empty());
                    return Err(spaeter(
                        block.map_or("", String::as_str),
                        Spaeter::StelleSpaeter,
                    ));
                }
                continue;
            }
            // Stellen eines aktiven Plans brauchen Werte: bekannt, gelöst oder in diesem Teil.
            for (s, a) in plan.stellen.iter().enumerate() {
                if a.groessen()
                    .iter()
                    .any(|g| !geloest.contains(g) && !unbekannt_menge.contains(g))
                {
                    return Err(spaeter(
                        plan.stellen_block.get(s).map_or("", String::as_str),
                        Spaeter::StelleSpaeter,
                    ));
                }
            }
            let werte = &self.werte;
            let alt = vorlage.and_then(|v| v.get(&plan.netz));
            let kenn: Vec<Option<f64>> = match alt {
                Some(v) => v.lage.kennanteile(),
                None => vec![None; plan.kennstellen.len()],
            };
            let (mut lage, _) = rechnung.lage(nr, &|g| ort_wert(werte, g), &kenn)?;
            if let Some(v) = alt {
                // Gleiche Ordnung der Bruchstellen: Netz und Werte der Vorlage.
                if lage.platz != v.lage.platz
                    || lage.kenn != v.lage.kenn
                    || lage.traeger.len() != v.lage.traeger.len()
                    || v.geometrie.netz.verfahren != Verfahren::Gauss
                    || v.werte.len() != plan.gitterspalten(v.geometrie.intervalle())
                {
                    return Err(RechenFehler::intern());
                }
                lage.netz = Arc::clone(&v.geometrie.netz);
                warm.push((gitter, v.werte.clone()));
            }
            let intervalle = lage.netz.intervalle();
            aktiv.push((nr, gitter));
            gitter += plan.gitterspalten(intervalle);
            for &z in &plan.zustaende {
                if !unbekannt_menge.contains(&z) {
                    return Err(RechenFehler::intern());
                }
                freiheiten.insert(z);
            }
            for s in &plan.spruenge {
                let index = *self.index.get(&s.freiheit).ok_or(RechenFehler::intern())?;
                if !unbekannt_menge.contains(&s.freiheit) {
                    return Err(RechenFehler::intern());
                }
                freiheiten.insert(s.freiheit);
                schwanz.push(Schwanzspalte::Sprung { index });
            }
            lagen.insert(nr, lage);
        }
        for &g in &unbekannt {
            if !freiheiten.contains(&g) {
                let index = *self.index.get(&g).ok_or(RechenFehler::intern())?;
                schwanz.push(Schwanzspalte::Skalar { index });
            }
        }
        let spalte_von: HashMap<usize, usize> = schwanz
            .iter()
            .enumerate()
            .map(|(j, s)| (s.index(), j))
            .collect();
        // Kennstellen, deren Größen beim Lösen Werte haben.
        let bekannt: HashSet<usize> = geloest
            .iter()
            .chain(&unbekannt)
            .filter_map(|g| self.index.get(g).copied())
            .collect();
        let mut nutzbar = HashMap::new();
        for &(nr, _) in &aktiv {
            let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
            let liste = plan
                .kennstellen
                .iter()
                .map(|k| {
                    k.formel.ableitungen.iter().all(|(p, _)| match p {
                        Platz::Skalar(i) => bekannt.contains(i),
                        Platz::Punkt(_) | Platz::Kennzahl(_) => true,
                    })
                })
                .collect();
            nutzbar.insert(nr, liste);
        }
        let mut aufbau = Aufbau {
            aktiv,
            gitter,
            schwanz,
            spalte_von,
            nutzbar,
            eingang: Vec::new(),
            aussen: HashSet::new(),
        };
        // Startwerte: Zustände am Anfang überall, Steigungen null.
        let mut stand = Stand {
            gitter: vec![0.0; aufbau.gitter],
            geometrie: HashMap::new(),
        };
        for &(nr, versatz) in &aufbau.aktiv {
            let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
            let lage = lagen.get(&nr).ok_or(RechenFehler::intern())?;
            let intervalle = lage.netz.intervalle();
            for (s, z) in plan.zustaende.iter().enumerate() {
                let y0 = ort_wert(&self.werte, *z).ok_or(RechenFehler::intern())?;
                for i in 0..=intervalle {
                    *stand
                        .gitter
                        .get_mut(versatz + plan.spalte_y(i, s))
                        .ok_or(RechenFehler::intern())? = y0;
                }
            }
            // Algebraische Verläufe starten mit dem Startwert ihrer Größe statt mit null:
            // sonst steht ein Divisor wie `EI` im ersten Rest als `0/0`.
            for (feld, info) in &plan.felder {
                let Feldinfo::Alg(a) = info else { continue };
                let groesse = self.frage.groesse(*feld);
                let start = groesse
                    .and_then(Groesse::start)
                    .or_else(|| groesse.and_then(Groesse::bereich).map(|b| b.mitte()))
                    .filter(|v| v.is_finite() && *v != 0.0)
                    .unwrap_or(1.0);
                for i in 0..intervalle {
                    for q in 0..STUFEN {
                        if let Some(z) = stand.gitter.get_mut(versatz + plan.spalte_z(i, q, *a)) {
                            *z = start;
                        }
                    }
                }
            }
        }
        let fest = std::mem::take(&mut self.gitter);
        // Alle Bedingungen am Anfang: vorwärts Schritt für Schritt (Radau IIA).
        if let (Some(nr), Some(t)) = (
            marsch::anfangswertproblem(rechnung, feldteil, &aufbau, &lagen),
            feldteil,
        ) {
            let ergebnis = self.marschiere(
                rechnung,
                nr,
                t,
                teil,
                &mut aufbau,
                &mut lagen,
                &fest,
                &mut stand,
            );
            self.gitter = fest;
            let schritte = ergebnis?;
            return self.uebernimm(rechnung, &aufbau, &lagen, &stand, schritte);
        }
        // Vorlauf: das Gitter aus den Startwerten am Anfang einmal durchrechnen (Teil und
        // Schwanz fest). Ein konstanter Start macht Kennzahlen wie `max(abs(w))` sonst
        // gleichgültig gegen alles außer dem ersten Knoten.
        let mut projektion = false;
        let ist_warm = vorlage.is_some();
        if ist_warm {
            if warm.len() != aufbau.aktiv.len() {
                self.gitter = fest;
                return Err(RechenFehler::intern());
            }
            for (versatz, werte) in &warm {
                let ziel = stand.gitter.get_mut(*versatz..*versatz + werte.len());
                let Some(ziel) = ziel else {
                    self.gitter = fest;
                    return Err(RechenFehler::intern());
                };
                ziel.copy_from_slice(werte);
            }
        }
        if !ist_warm && !aufbau.aktiv.is_empty() && feldteil.is_some() {
            let mut ziele = Vec::new();
            for &(nr, versatz) in &aufbau.aktiv {
                let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
                for (s, z) in plan.zustaende.iter().enumerate() {
                    let y0 = ort_wert(&self.werte, *z).ok_or(RechenFehler::intern())?;
                    ziele.push((versatz + plan.spalte_y(0, s), y0));
                }
            }
            let sicherung = stand.clone();
            if self
                .feld_newton(
                    rechnung,
                    &aufbau,
                    &lagen,
                    &fest,
                    None,
                    teil,
                    &mut stand,
                    Some(&ziele),
                    false,
                )
                .is_err()
            {
                stand = sicherung;
            }
            // Dann die Rand- und Übergangsbedingungen mit festen skalaren Unbekannten: So
            // startet der Newton von einem Verlauf, der die Ränder schon erfüllt, und führt
            // danach nur die skalaren Unbekannten, der Verlauf folgt ihnen genau
            // (Projektion). Bleiben dafür zu wenige Zeilen ohne Bedingung (ein gesuchtes Maß
            // zu `f = w(a)` mit bekanntem `f`), zählen so viele Bedingungen zu den äußeren
            // Zeilen, wie fehlen.
            if let Some(t) = feldteil {
                projektion =
                    self.teile_auf(rechnung, &mut aufbau, &lagen, &fest, t, teil, &mut stand);
            }
        }
        let vor_newton = projektion.then(|| (stand.clone(), self.werte.clone()));
        let mut ergebnis = self.feld_newton(
            rechnung, &aufbau, &lagen, &fest, feldteil, teil, &mut stand, None, projektion,
        );
        if let Ok(s) = ergebnis {
            ergebnis = self
                .passe_an(
                    rechnung,
                    &mut aufbau,
                    &mut lagen,
                    &fest,
                    feldteil,
                    teil,
                    &mut stand,
                    projektion,
                )
                .map(|t| s + t);
        }
        // Führt die Projektion nicht zum Ziel: noch einmal alles in einem Newton.
        if ergebnis.is_err()
            && let Some((stand_vorher, werte_vorher)) = vor_newton
        {
            let mut zweiter = stand_vorher;
            self.werte = werte_vorher;
            aufbau.aussen.clear();
            let mut versuch = self.feld_newton(
                rechnung,
                &aufbau,
                &lagen,
                &fest,
                feldteil,
                teil,
                &mut zweiter,
                None,
                false,
            );
            if let Ok(s) = versuch {
                versuch = self
                    .passe_an(
                        rechnung,
                        &mut aufbau,
                        &mut lagen,
                        &fest,
                        feldteil,
                        teil,
                        &mut zweiter,
                        false,
                    )
                    .map(|t| s + t);
            }
            if versuch.is_ok() {
                stand = zweiter;
                ergebnis = versuch;
            }
        }
        self.gitter = fest;
        let schritte = ergebnis?;
        self.uebernimm(rechnung, &aufbau, &lagen, &stand, schritte)
    }

    /// Teilt die Zeilen eines Teils in innere (sie legen mit festen skalaren Unbekannten den
    /// Verlauf fest) und äußere (sie bestimmen die skalaren Unbekannten) und löst die inneren
    /// einmal. `true`, wenn das gelingt: Der Newton kann dann projizieren. Innen sind die
    /// Bedingungen; gibt es mehr Bedingungen, als der Verlauf Freiheiten hat, zählen die
    /// überzähligen nach außen ([`Aufbau::aussen`]): zuerst die, die eine Größe lesen
    /// (`f = w(a)`), und nur eine Auswahl, mit der sich die inneren lösen lassen.
    #[expect(
        clippy::too_many_arguments,
        reason = "Rechnung, Aufbau, Lagen und Stand eines Teils wie im Newton"
    )]
    fn teile_auf(
        &mut self,
        rechnung: &Feldrechnung,
        aufbau: &mut Aufbau,
        lagen: &HashMap<usize, Lage>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        feldteil: &Feldteil,
        teil: Option<&Teil>,
        stand: &mut Stand,
    ) -> bool {
        let skalare = aufbau
            .schwanz
            .iter()
            .filter(|s| matches!(s, Schwanzspalte::Skalar { .. }))
            .count();
        let andere = feldteil.zeilen.iter().filter(|z| !z.bedingung).count();
        if skalare == 0 || andere > skalare {
            return false;
        }
        let fehlen = skalare - andere;
        // Bedingungen, die nach außen zählen können: erst die mit einer Größe.
        let liest_groesse = |z: &Teilzeile| {
            z.formel
                .ableitungen
                .iter()
                .any(|(p, _)| matches!(p, Platz::Skalar(_)))
        };
        let mut kandidaten: Vec<usize> = Vec::new();
        for mit in [true, false] {
            kandidaten.extend(
                feldteil
                    .zeilen
                    .iter()
                    .enumerate()
                    .filter(|(_, z)| z.bedingung && liest_groesse(z) == mit)
                    .map(|(n, _)| n),
            );
        }
        if fehlen > kandidaten.len() {
            return false;
        }
        let mut wahl: Vec<usize> = (0..fehlen).collect();
        for _ in 0..AUFTEILUNGEN {
            aufbau.aussen = wahl
                .iter()
                .filter_map(|&k| kandidaten.get(k).copied())
                .collect();
            let sicherung = stand.clone();
            if self
                .feld_newton(
                    rechnung,
                    aufbau,
                    lagen,
                    fest,
                    Some(feldteil),
                    teil,
                    stand,
                    Some(&[]),
                    false,
                )
                .is_ok()
            {
                return true;
            }
            *stand = sicherung;
            if !naechste_auswahl(&mut wahl, kandidaten.len()) {
                break;
            }
        }
        aufbau.aussen.clear();
        false
    }

    /// Bringt die Startwerte der skalaren Unbekannten eines Teils mit den Zeilen in Einklang,
    /// die keinen Verlauf lesen (Maße einer Skizze, `L = l1 + l2`): der kleinste Schritt in
    /// `u`, der diese Zeilen schließt. Die Stellen über der Laufgröße liegen dann schon beim
    /// Start so zueinander wie in der Lösung: Eine Ecke der Skizze am Ende des Gebiets fällt
    /// mit dem Ende zusammen, statt davor oder dahinter einen Abschnitt ohne Material
    /// aufzumachen, in dem ein Verlauf im Nenner null wäre. Gelingt das nicht, bleiben die
    /// Startwerte, wie sie sind.
    fn stimme_zahlen_ab(
        &mut self,
        rechnung: &Feldrechnung,
        teil: &Feldteil,
        unbekannt: &[GroesseId],
        beim_start: bool,
    ) {
        let spalten: Vec<usize> = unbekannt
            .iter()
            .filter_map(|g| self.index.get(g).copied())
            .collect();
        let zeilen: Vec<&Formel> = teil
            .zeilen
            .iter()
            .map(|z| &z.formel)
            .filter(|f| {
                !f.ableitungen.is_empty()
                    && f.ableitungen
                        .iter()
                        .all(|(p, _)| matches!(p, Platz::Skalar(_)))
            })
            .collect();
        if zeilen.is_empty() || spalten.is_empty() {
            return;
        }
        // Beim Start geben zuerst nur die Unbekannten nach, deren Startwert nichts bedeutet
        // (Mitte des Bereichs, eins, ein Anlauf): Die mit einem Wert aus dem Punkt oder der
        // Zeichnung bleiben stehen, ein Maß geht zur Zeichnung statt die Zeichnung zum Maß.
        if beim_start {
            let frei: Vec<usize> = spalten
                .iter()
                .copied()
                .filter(|&i| !matches!(self.herkunft.get(i), Some(Start::Belegung)))
                .collect();
            if !frei.is_empty() && frei.len() < spalten.len() {
                let sicherung = self.werte.clone();
                if self.zahlen_newton(rechnung, &zeilen, &frei).is_none() {
                    self.werte = sicherung;
                }
            }
        }
        let sicherung = self.werte.clone();
        if self.zahlen_newton(rechnung, &zeilen, &spalten).is_none() {
            self.werte = sicherung;
        }
    }

    /// Gauß-Newton mit kleinstem Schritt für [`Self::stimme_zahlen_ab`]; `None`, wenn die
    /// Zeilen sich nicht schließen lassen.
    fn zahlen_newton(
        &mut self,
        rechnung: &Feldrechnung,
        zeilen: &[&Formel],
        spalten: &[usize],
    ) -> Option<()> {
        let mut stapel = Vec::new();
        let mut begrenzend = Vec::new();
        for _ in 0..ABSTIMM_SCHRITTE {
            let mut werte = vec![0.0; rechnung.laenge];
            werte
                .get_mut(..self.werte.len())?
                .copy_from_slice(&self.werte);
            // Jede Zeile durch die Norm ihrer Ableitung in `u`: Ihr Rest ist dann die Länge
            // des Schritts, der sie schließt.
            let mut j: Vec<Vec<f64>> = Vec::with_capacity(zeilen.len());
            let mut r: Vec<f64> = Vec::with_capacity(zeilen.len());
            for formel in zeilen {
                let rest = formel.wert(&werte, &mut stapel)?;
                let mut reihe = vec![0.0; spalten.len()];
                for (platz, d) in formel.ableitungen(&werte, &mut stapel)? {
                    let Platz::Skalar(i) = platz else { return None };
                    if let Some(k) = spalten.iter().position(|&s| s == i) {
                        let x = *self.werte.get(i)?;
                        *reihe.get_mut(k)? += d * self.masse.get(i)?.dx_du(x);
                    }
                }
                let norm = reihe.iter().map(|v| v * v).sum::<f64>().sqrt();
                if norm == 0.0 {
                    // Nur Bekanntes: nichts abzustimmen.
                    continue;
                }
                j.push(reihe.into_iter().map(|v| v / norm).collect());
                r.push(rest / norm);
            }
            if r.iter().all(|v| v.abs() <= ABSTIMM_GENAU) {
                return Some(());
            }
            // Kleinster Schritt: `d = Jᵀ (J Jᵀ)⁻¹ (−r)`; doppelte Zeilen (überzählige
            // Bedingungen einer Skizze) fängt der kleine Zusatz auf der Diagonalen.
            let a: Vec<Vec<f64>> = j
                .iter()
                .enumerate()
                .map(|(p, ja)| {
                    j.iter()
                        .enumerate()
                        .map(|(q, jb)| {
                            let skalar: f64 = ja.iter().zip(jb).map(|(x, y)| x * y).sum();
                            if p == q {
                                skalar + ABSTIMM_ZUSATZ
                            } else {
                                skalar
                            }
                        })
                        .collect()
                })
                .collect();
            let lambda = super::loese_linear(a, r.iter().map(|v| -v).collect())?;
            let mut delta = vec![0.0; spalten.len()];
            for (reihe, l) in j.iter().zip(&lambda) {
                for (d, v) in delta.iter_mut().zip(reihe) {
                    *d += v * l;
                }
            }
            self.kuerze(spalten, &mut delta, &mut begrenzend);
            for (&i, d) in spalten.iter().zip(&delta) {
                let x0 = *self.werte.get(i)?;
                let neu = self.masse.get(i)?.schritt(x0, *d);
                if !neu.is_finite() {
                    return None;
                }
                *self.werte.get_mut(i)? = neu;
            }
        }
        None
    }

    /// Übernimmt ein gelöstes Gitter: Zustände am Anfang in die freien Werte, Gitter
    /// speichern.
    fn uebernimm(
        &mut self,
        rechnung: &Feldrechnung,
        aufbau: &Aufbau,
        lagen: &HashMap<usize, Lage>,
        stand: &Stand,
        schritte: usize,
    ) -> Result<usize, RechenFehler> {
        let index = self.index.clone();
        let ort_wert =
            |werte: &[f64], g: GroesseId| index.get(&g).and_then(|&i| werte.get(i)).copied();
        for &(nr, versatz) in &aufbau.aktiv {
            let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
            let geo = stand
                .geometrie
                .get(&nr)
                .ok_or(RechenFehler::intern())?
                .clone();
            let lage = lagen.get(&nr).ok_or(RechenFehler::intern())?.clone();
            // Zusammengelegte Stellen müssen beisammen geblieben sein.
            let werte = &self.werte;
            let (neu, _) = rechnung.lage(nr, &|g| ort_wert(werte, g), &lage.kennanteile())?;
            if neu.platz != lage.platz {
                return Err(RechenFehler::Verlauf(Verlaufsgrund::StellenVerschoben {
                    lauf: plan.name.clone(),
                }));
            }
            let n = plan.gitterspalten(geo.intervalle());
            let werte_gitter = stand
                .gitter
                .get(versatz..versatz + n)
                .ok_or(RechenFehler::intern())?
                .to_vec();
            for (s, z) in plan.zustaende.iter().enumerate() {
                let i = *self.index.get(z).ok_or(RechenFehler::intern())?;
                *self.werte.get_mut(i).ok_or(RechenFehler::intern())? = *werte_gitter
                    .get(plan.spalte_y(0, s))
                    .ok_or(RechenFehler::intern())?;
            }
            self.gitter.insert(
                plan.netz,
                Gitterloesung {
                    lage,
                    geometrie: Geometrie {
                        p: geo.p,
                        dp: vec![Vec::new(); lage_len(&neu)],
                        netz: geo.netz,
                    },
                    werte: werte_gitter,
                },
            );
        }
        Ok(schritte)
    }

    /// Newton über Gitter und Schwanz.
    #[expect(
        clippy::too_many_arguments,
        reason = "Rechnung, Aufbau, Lagen und Stand eines Teils"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "Schritt, Begrenzung und Dämpfung wie im gewöhnlichen Newton"
    )]
    fn feld_newton(
        &mut self,
        rechnung: &Feldrechnung,
        aufbau: &Aufbau,
        lagen: &HashMap<usize, Lage>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        feldteil: Option<&Feldteil>,
        teil: Option<&Teil>,
        stand: &mut Stand,
        vorlauf: Option<&[(usize, f64)]>,
        projektion: bool,
    ) -> Result<usize, RechenFehler> {
        // Mit Teil und Vorlauf: nur die Bedingungen, Schwanz fest.
        let nur_bedingungen = vorlauf.is_some() && feldteil.is_some();
        let namen = teil.map(|t| self.blocknamen(t)).unwrap_or_default();
        let bloecke = || namen.clone();
        let schwanz_indizes: Vec<usize> = aufbau
            .schwanz
            .iter()
            .filter_map(|s| match s {
                Schwanzspalte::Skalar { index } => Some(*index),
                Schwanzspalte::Sprung { .. } => None,
            })
            .collect();
        let mut letzte_begrenzung = Vec::new();
        let mut vorheriger: Option<f64> = None;
        for schritt in 0..HOECHSTE_SCHRITTE {
            self.geometrie_setzen(rechnung, aufbau, lagen, fest, stand)
                .ok_or_else(|| RechenFehler::NichtAuswertbar {
                    bloecke: bloecke(),
                    werte: Vec::new(),
                })?;
            let rechner = Rechner {
                rechnung,
                aufbau,
                masse: &self.masse,
                fest,
                lagen,
            };
            if schritt == 0 {
                rechner.ziehe_nach(stand, &self.werte);
            }
            let mut auswertung = rechner
                .auswerten(stand, feldteil, &self.werte, true, nur_bedingungen)
                .ok_or_else(|| RechenFehler::NichtAuswertbar {
                    bloecke: bloecke(),
                    werte: Vec::new(),
                })?;
            if let Some(ziele) = vorlauf {
                mit_vorlauf(&mut auswertung, stand, ziele, aufbau, nur_bedingungen);
            }
            let skalen: Vec<f64> = auswertung.groessen.clone();
            let reste: Vec<f64> = auswertung
                .reste
                .iter()
                .zip(&skalen)
                .map(|(r, s)| r / s)
                .collect();
            let groesster = reste.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
            if groesster <= REST_GELOEST {
                return Ok(schritt);
            }
            // Der Rest steht im Rauschen der Gleitkommazahlen, und ein Schritt bringt ihn nicht
            // mehr merklich herunter (Kennzahl mit `max`/`abs`): gelöst. Weiter zu rechnen
            // hieße Liniensuchen mit Schrittweiten gegen null.
            if groesster <= REST_STAGNATION
                && vorheriger.is_some_and(|v: f64| groesster > STAGNATION_ANTEIL * v)
            {
                return Ok(schritt);
            }
            vorheriger = Some(groesster);
            let mut treppe = Treppe::neu(aufbau.gitter, aufbau.schwanz.len());
            for ((zeile, r), s) in auswertung.zeilen.iter().zip(&reste).zip(&skalen) {
                let skaliert: Vec<(usize, f64)> = zeile.iter().map(|&(c, w)| (c, w / s)).collect();
                treppe.zeile(&skaliert, -r).ok_or(RechenFehler::intern())?;
            }
            let mut delta = treppe
                .loese()
                .ok_or_else(|| RechenFehler::Singulaer { bloecke: bloecke() })?;
            // Bereiche der skalaren Unbekannten.
            let mut d_skalar: Vec<f64> = aufbau
                .schwanz
                .iter()
                .enumerate()
                .filter(|(_, s)| matches!(s, Schwanzspalte::Skalar { .. }))
                .map(|(j, _)| delta.get(aufbau.gitter + j).copied().unwrap_or(0.0))
                .collect();
            let vorher_skalar = d_skalar.clone();
            let (rand, begrenzung) =
                self.kuerze(&schwanz_indizes, &mut d_skalar, &mut letzte_begrenzung);
            let anteil = rand * begrenzung;
            for d in &mut delta {
                *d *= anteil;
            }
            // Am Rand festgehaltene Größen bleiben stehen.
            let mut k = 0;
            for (j, s) in aufbau.schwanz.iter().enumerate() {
                if matches!(s, Schwanzspalte::Skalar { .. }) {
                    if vorher_skalar.get(k).is_some_and(|v| *v != 0.0)
                        && d_skalar.get(k).is_some_and(|v| *v == 0.0)
                        && let Some(d) = delta.get_mut(aufbau.gitter + j)
                    {
                        *d = 0.0;
                    }
                    k += 1;
                }
            }
            // Relative Größe des Schritts.
            let relativ = self.relativer_schritt(rechnung, aufbau, stand, &delta);
            let alt: f64 = reste.iter().map(|r| r * r).sum();
            let gitter_vorher = stand.gitter.clone();
            let schwanz_vorher: Vec<f64> = aufbau
                .schwanz
                .iter()
                .map(|s| self.werte.get(s.index()).copied().unwrap_or(0.0))
                .collect();
            let mut angenommen = false;
            let mut faktor = 1.0;
            for _ in 0..HOECHSTE_HALBIERUNGEN {
                for ((g, g0), d) in stand.gitter.iter_mut().zip(&gitter_vorher).zip(&delta) {
                    *g = g0 + faktor * d;
                }
                for (j, (s, x0)) in aufbau.schwanz.iter().zip(&schwanz_vorher).enumerate() {
                    let d = faktor * delta.get(aufbau.gitter + j).copied().unwrap_or(0.0);
                    let neu = match s {
                        Schwanzspalte::Sprung { .. } => x0 + d,
                        Schwanzspalte::Skalar { index } => self
                            .masse
                            .get(*index)
                            .ok_or(RechenFehler::intern())?
                            .schritt(*x0, d),
                    };
                    *self
                        .werte
                        .get_mut(s.index())
                        .ok_or(RechenFehler::intern())? = neu;
                }
                if faktor >= 1.0 && relativ <= SCHRITT_GELOEST {
                    self.geometrie_setzen(rechnung, aufbau, lagen, fest, stand)
                        .ok_or(RechenFehler::intern())?;
                    return Ok(schritt + 1);
                }
                // Ein gekürzter Schritt in `u` lässt Zeilen ohne Verlauf (Maße einer Skizze)
                // leicht auseinanderlaufen; die Stellen über der Laufgröße sollen aber so
                // zueinander liegen wie beim Start.
                if vorlauf.is_none()
                    && let (Some(f), Some(t)) = (feldteil, teil)
                {
                    let unbekannt: Vec<GroesseId> = t.groessen().collect();
                    self.stimme_zahlen_ab(rechnung, f, &unbekannt, false);
                }
                // Projektion: Gitter und Bedingungen zu den neuen skalaren Werten neu lösen.
                // Der Schritt der skalaren Unbekannten ist der volle Newton-Schritt (Schur-
                // Komplement); das Gitter folgt ihm exakt statt linear.
                if projektion
                    && self
                        .feld_newton(
                            rechnung,
                            aufbau,
                            lagen,
                            fest,
                            feldteil,
                            teil,
                            stand,
                            Some(&[]),
                            false,
                        )
                        .is_err()
                {
                    faktor *= 0.5;
                    continue;
                }
                let neu = self
                    .geometrie_setzen(rechnung, aufbau, lagen, fest, stand)
                    .and_then(|()| {
                        let rechner = Rechner {
                            rechnung,
                            aufbau,
                            masse: &self.masse,
                            fest,
                            lagen,
                        };
                        rechner.ziehe_nach(stand, &self.werte);
                        let mut a = rechner.auswerten(
                            stand,
                            feldteil,
                            &self.werte,
                            false,
                            nur_bedingungen,
                        )?;
                        if let Some(ziele) = vorlauf {
                            mit_vorlauf(&mut a, stand, ziele, aufbau, nur_bedingungen);
                        }
                        Some(a)
                    })
                    .map(|a| {
                        a.reste
                            .iter()
                            .zip(&skalen)
                            .map(|(r, s)| (r / s).powi(2))
                            .sum::<f64>()
                    })
                    .filter(|m: &f64| m.is_finite());
                if neu.is_some_and(|neu| neu < alt * (1.0 - 1e-4 * faktor)) {
                    angenommen = true;
                    break;
                }
                faktor *= 0.5;
            }
            if !angenommen {
                stand.gitter.clone_from(&gitter_vorher);
                for (s, x0) in aufbau.schwanz.iter().zip(&schwanz_vorher) {
                    *self
                        .werte
                        .get_mut(s.index())
                        .ok_or(RechenFehler::intern())? = *x0;
                }
                self.geometrie_setzen(rechnung, aufbau, lagen, fest, stand);
                if groesster <= REST_RAUSCHEN {
                    return Ok(schritt);
                }
                return Err(RechenFehler::KeineKonvergenz {
                    bloecke: bloecke(),
                    rest: groesster,
                    am_rand: self.namen_am_rand(&letzte_begrenzung),
                });
            }
        }
        Err(RechenFehler::KeineKonvergenz {
            bloecke: bloecke(),
            rest: f64::NAN,
            am_rand: self.namen_am_rand(&letzte_begrenzung),
        })
    }

    /// Passt die Netze der aktiven Pläne an, bis der geschätzte Fehler jedes Intervalls unter
    /// [`GENAUIGKEIT`] liegt (verfeinern) und jede nutzbare Kennstelle als Knoten an ihrem Ort
    /// steht; nach jeder Änderung wird das gelöste Gitter übertragen und neu gelöst.
    #[expect(
        clippy::too_many_arguments,
        reason = "Rechnung, Aufbau, Lagen und Stand eines Teils wie im Newton"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "Verfeinern, Kennstellen, Übertragen und neu Lösen in einer Runde"
    )]
    fn passe_an(
        &mut self,
        rechnung: &Feldrechnung,
        aufbau: &mut Aufbau,
        lagen: &mut HashMap<usize, Lage>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        feldteil: Option<&Feldteil>,
        teil: Option<&Teil>,
        stand: &mut Stand,
        projektion: bool,
    ) -> Result<usize, RechenFehler> {
        let mut schritte = 0;
        for runde in 0..=HOECHSTE_ANPASSUNGEN {
            let rechner = rechnung.rechner(aufbau, &self.masse, fest, lagen);
            // Je geänderter Plan: neue Lage und Bruchstellen (None: gleiche Lage).
            let mut neue: Vec<(usize, Lage, Option<Vec<f64>>)> = Vec::new();
            for &(nr, _) in &aufbau.aktiv {
                let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
                let lage = lagen.get(&nr).ok_or(RechenFehler::intern())?;
                let fehler = rechner
                    .fehler(stand, nr, &self.werte)
                    .ok_or(RechenFehler::intern())?;
                let groesster =
                    fehler.iter().fold(
                        0.0_f64,
                        |m, e| {
                            if e.is_nan() { f64::INFINITY } else { m.max(*e) }
                        },
                    );
                if groesster > GENAUIGKEIT {
                    let netz = lage
                        .netz
                        .verfeinere(&fehler, runde >= WURZEL_AB_RUNDE)
                        .ok_or(RechenFehler::intern())?;
                    if runde == HOECHSTE_ANPASSUNGEN || netz.intervalle() > HOECHSTE_INTERVALLE {
                        return Err(RechenFehler::Verlauf(Verlaufsgrund::Ungenau {
                            lauf: plan.name.clone(),
                            erreicht: groesster,
                            intervalle: lage.netz.intervalle(),
                        }));
                    }
                    let mut neu = lage.clone();
                    neu.netz = Arc::new(netz);
                    neue.push((nr, neu, None));
                    continue;
                }
                // Kennstellen nachrücken.
                let alt = lage.kennanteile();
                let nutzbar = aufbau.nutzbar.get(&nr);
                let mut anteile = Vec::with_capacity(alt.len());
                for k in 0..alt.len() {
                    if nutzbar.is_some_and(|n| n.get(k).copied().unwrap_or(false)) {
                        anteile.push(rechner.kennstelle_neu(stand, nr, k, &self.werte)?);
                    } else {
                        anteile.push(None);
                    }
                }
                if anteile != alt {
                    if runde == HOECHSTE_ANPASSUNGEN {
                        // Die Kennstellen bleiben, wo sie sind: Ihre Werte kommen aus der
                        // Suche auf dem genauen Netz.
                        continue;
                    }
                    let werte = &self.werte;
                    let index = &self.index;
                    let (mut neu, p) = rechnung.lage(
                        nr,
                        &|g| index.get(&g).and_then(|&i| werte.get(i)).copied(),
                        &anteile,
                    )?;
                    let alt_geo = stand.geometrie.get(&nr).ok_or(RechenFehler::intern())?;
                    neu.netz = Arc::new(netz_fuer(alt_geo, &p).ok_or(RechenFehler::intern())?);
                    neue.push((nr, neu, Some(p)));
                }
            }
            if neue.is_empty() {
                return Ok(schritte);
            }
            // Gitter auf die neuen Lagen übertragen.
            let alt_aufbau = aufbau.clone();
            let alt_stand = stand.clone();
            let mut ziele: HashMap<usize, Geometrie> = HashMap::new();
            for (nr, neu, p) in neue {
                let alt_geo = alt_stand.geometrie.get(&nr).ok_or(RechenFehler::intern())?;
                ziele.insert(
                    nr,
                    Geometrie {
                        p: p.unwrap_or_else(|| alt_geo.p.clone()),
                        dp: Vec::new(),
                        netz: Arc::clone(&neu.netz),
                    },
                );
                lagen.insert(nr, neu);
            }
            let mut versatz = 0;
            for (nr, v) in &mut aufbau.aktiv {
                let plan = rechnung.plaene.get(*nr).ok_or(RechenFehler::intern())?;
                *v = versatz;
                versatz += plan.gitterspalten(
                    lagen
                        .get(nr)
                        .ok_or(RechenFehler::intern())?
                        .netz
                        .intervalle(),
                );
            }
            aufbau.gitter = versatz;
            stand.gitter = vec![0.0; versatz];
            for (&(nr, alt_v), &(_, neu_v)) in alt_aufbau.aktiv.iter().zip(&aufbau.aktiv) {
                let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
                let alt_geo = alt_stand.geometrie.get(&nr).ok_or(RechenFehler::intern())?;
                let alt_n = plan.gitterspalten(alt_geo.intervalle());
                let alt_gitter = alt_stand
                    .gitter
                    .get(alt_v..alt_v + alt_n)
                    .ok_or(RechenFehler::intern())?;
                let neu = match ziele.get(&nr) {
                    Some(ziel) => plan
                        .ueberfuehre(alt_geo, alt_gitter, ziel)
                        .ok_or(RechenFehler::intern())?,
                    None => alt_gitter.to_vec(),
                };
                stand
                    .gitter
                    .get_mut(neu_v..neu_v + neu.len())
                    .ok_or(RechenFehler::intern())?
                    .copy_from_slice(&neu);
            }
            let uebertragen = stand.clone();
            let schwanz: Vec<f64> = aufbau
                .schwanz
                .iter()
                .map(|s| self.werte.get(s.index()).copied().unwrap_or(0.0))
                .collect();
            match self.feld_newton(
                rechnung, aufbau, lagen, fest, feldteil, teil, stand, None, false,
            ) {
                Ok(s) => schritte += s,
                Err(_) if projektion => {
                    *stand = uebertragen;
                    for (s, x) in aufbau.schwanz.iter().zip(&schwanz) {
                        *self
                            .werte
                            .get_mut(s.index())
                            .ok_or(RechenFehler::intern())? = *x;
                    }
                    schritte += self.feld_newton(
                        rechnung, aufbau, lagen, fest, feldteil, teil, stand, None, true,
                    )?;
                }
                Err(f) => return Err(f),
            }
        }
        Err(RechenFehler::intern())
    }

    /// Setzt die Geometrie aller gelesenen Pläne am jetzigen Stand.
    fn geometrie_setzen(
        &self,
        rechnung: &Feldrechnung,
        aufbau: &Aufbau,
        lagen: &HashMap<usize, Lage>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        stand: &mut Stand,
    ) -> Option<()> {
        stand.geometrie.clear();
        for (nr, plan) in rechnung.plaene.iter().enumerate() {
            if let Some(lage) = lagen.get(&nr) {
                let schwanz = |_: usize, i: usize| {
                    let spalte = *aufbau.spalte_von.get(&i)?;
                    match aufbau.schwanz.get(spalte)? {
                        Schwanzspalte::Skalar { index } => Some((
                            aufbau.gitter + spalte,
                            self.masse.get(*index)?.dx_du(*self.werte.get(*index)?),
                        )),
                        Schwanzspalte::Sprung { .. } => None,
                    }
                };
                let geo = rechnung.geometrie(nr, lage, &self.werte, &schwanz)?;
                stand.geometrie.insert(nr, geo);
            } else if let Some(g) = fest.get(&plan.netz) {
                stand.geometrie.insert(nr, g.geometrie.clone());
            }
        }
        Some(())
    }

    /// Größter Schritt bezogen auf die Maßstäbe der Spalten.
    fn relativer_schritt(
        &self,
        rechnung: &Feldrechnung,
        aufbau: &Aufbau,
        stand: &Stand,
        delta: &[f64],
    ) -> f64 {
        let mut groesster = 0.0_f64;
        for &(nr, versatz) in &aufbau.aktiv {
            let (Some(plan), Some(geo)) = (rechnung.plaene.get(nr), stand.geometrie.get(&nr))
            else {
                return f64::INFINITY;
            };
            let n = plan.gitterspalten(geo.intervalle());
            let Some(gitter) = stand.gitter.get(versatz..versatz + n) else {
                return f64::INFINITY;
            };
            let massstab = plan.massstaebe(geo, gitter);
            let spanne = geo.spanne().abs();
            for i in 0..=geo.intervalle() {
                for s in 0..plan.ny() {
                    let z = massstab.get(1 + s).copied().unwrap_or(1.0);
                    let mut spalten = vec![(plan.spalte_y(i, s), z)];
                    if i < geo.intervalle() {
                        for q in 0..STUFEN {
                            spalten
                                .push((plan.spalte_k(i, q, s), z / spanne.max(f64::MIN_POSITIVE)));
                        }
                    }
                    for (spalte, mass) in spalten {
                        if let Some(d) = delta.get(versatz + spalte) {
                            groesster = groesster.max(d.abs() / mass);
                        }
                    }
                }
                if i < geo.intervalle() {
                    for q in 0..STUFEN {
                        for a in 0..plan.alg {
                            let z = massstab
                                .get(1 + plan.ny() + plan.nf() + a)
                                .copied()
                                .unwrap_or(1.0);
                            if let Some(d) = delta.get(versatz + plan.spalte_z(i, q, a)) {
                                groesster = groesster.max(d.abs() / z);
                            }
                        }
                    }
                }
            }
        }
        for (j, s) in aufbau.schwanz.iter().enumerate() {
            let Some(d) = delta.get(aufbau.gitter + j) else {
                continue;
            };
            let mass = match s {
                Schwanzspalte::Skalar { .. } => 1.0,
                Schwanzspalte::Sprung { index } => {
                    self.werte.get(*index).map_or(1.0, |w| fest(w.abs()))
                }
            };
            groesster = groesster.max(d.abs() / mass);
        }
        groesster
    }
}

/// Die nächste Auswahl von `wahl.len()` aus `n` Nummern (aufsteigend, in der Ordnung der
/// Wörterbücher); `false` nach der letzten.
fn naechste_auswahl(wahl: &mut [usize], n: usize) -> bool {
    let k = wahl.len();
    for i in (0..k).rev() {
        let hoechste = n - (k - i);
        let Some(&w) = wahl.get(i) else { return false };
        if w < hoechste {
            for (versatz, ziel) in wahl.iter_mut().skip(i).enumerate() {
                *ziel = w + 1 + versatz;
            }
            return true;
        }
    }
    false
}

/// Zeilen des Vorlaufs: Zustände am Anfang auf ihre Startwerte, Schwanz fest.
fn mit_vorlauf(
    a: &mut Auswertung,
    stand: &Stand,
    ziele: &[(usize, f64)],
    aufbau: &Aufbau,
    nur_skalare: bool,
) {
    for &(spalte, ziel) in ziele {
        let wert = stand.gitter.get(spalte).copied().unwrap_or(ziel);
        a.reste.push(wert - ziel);
        a.groessen.push(fest(ziel.abs()));
        a.zeilen.push(vec![(spalte, 1.0)]);
        a.herkunft.push(Herkunft::Vorlauf);
    }
    for (j, s) in aufbau.schwanz.iter().enumerate() {
        if nur_skalare && matches!(s, Schwanzspalte::Sprung { .. }) {
            continue;
        }
        a.reste.push(0.0);
        a.groessen.push(1.0);
        a.zeilen.push(vec![(aufbau.gitter + j, 1.0)]);
        a.herkunft.push(Herkunft::Vorlauf);
    }
}

fn lage_len(lage: &Lage) -> usize {
    lage.traeger.len()
}

// ---------------------------------------------------------------------------------------
// Auskunft aus der Lösung

/// Ein gelöster Verlauf als Kurve: Stützstellen der Laufgröße und Werte, beide in der
/// Einheit ihrer Größe. An einem Sprung steht die Stelle zweimal (links und rechts).
#[derive(Debug, Clone, PartialEq)]
pub struct Feldkurve {
    feld: GroesseId,
    lauf: LaufId,
    x: Vec<f64>,
    werte: Vec<f64>,
}

impl Feldkurve {
    /// Der Verlauf.
    #[must_use]
    pub fn feld(&self) -> GroesseId {
        self.feld
    }

    /// Die Laufgröße.
    #[must_use]
    pub fn lauf(&self) -> LaufId {
        self.lauf
    }

    /// Stützstellen in der Einheit der Laufgröße, aufsteigend.
    #[must_use]
    pub fn x(&self) -> &[f64] {
        &self.x
    }

    /// Werte in der Einheit des Verlaufs.
    #[must_use]
    pub fn werte(&self) -> &[f64] {
        &self.werte
    }
}

/// Die genaue Stelle einer Kennzahl über einem gelösten Verlauf (`max`, `min`, `argmax`,
/// `argmin`, `first`, Stellenwert `w(a)`): so, wie der Löser sie als Knoten gesetzt hat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kennort {
    lauf: LaufId,
    ort: f64,
    wert: f64,
}

impl Kennort {
    /// Die Laufgröße.
    #[must_use]
    pub fn lauf(&self) -> LaufId {
        self.lauf
    }

    /// Die Stelle in der Einheit der Laufgröße (wie [`Feldkurve::x`]).
    #[must_use]
    pub fn ort(&self) -> f64 {
        self.ort
    }

    /// Der Wert an der Stelle in SI (wie [`crate::Loesung::wert`]): bei `max`/`min` der
    /// Kennwert, bei `argmax`/`argmin` und Stellenwerten der Verlauf dort, bei `first` die
    /// linke Seite der Bedingung dort.
    #[must_use]
    pub fn wert_si(&self) -> f64 {
        self.wert
    }
}

/// Umrechnung SI → eigene Einheit einer Größe.
fn eigene(groesse: Option<&Groesse>) -> (f64, f64) {
    groesse
        .and_then(Groesse::gelesene_einheit)
        .map_or((1.0, 0.0), |e| (e.faktor(), e.versatz()))
}

/// Proben je Intervall für die Kurve.
const KURVENPROBEN: usize = 4;

impl Feldrechnung {
    fn rechner<'r>(
        &'r self,
        aufbau: &'r Aufbau,
        masse: &'r [Mass],
        fest: &'r HashMap<Teilnetz, Gitterloesung>,
        lagen: &'r HashMap<usize, Lage>,
    ) -> Rechner<'r> {
        Rechner {
            rechnung: self,
            aufbau,
            masse,
            fest,
            lagen,
        }
    }

    /// Stand nur aus festen Gittern.
    fn fester_stand(&self, fest: &HashMap<Teilnetz, Gitterloesung>) -> Stand {
        let mut geometrie = HashMap::new();
        for (nr, plan) in self.plaene.iter().enumerate() {
            if let Some(g) = fest.get(&plan.netz) {
                geometrie.insert(nr, g.geometrie.clone());
            }
        }
        Stand {
            gitter: Vec::new(),
            geometrie,
        }
    }

    /// Der gelöste Verlauf `feld` als Kurve.
    pub(crate) fn kurve(
        &self,
        frage: &GepruefteFrage<'_>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        ort_werte: &[f64],
        feld: GroesseId,
    ) -> Option<Feldkurve> {
        let modell = frage.modell();
        let n = modell.feldsystem().netz_von(feld)?;
        let nr = self.plaene.iter().position(|p| p.netz == n)?;
        let plan = self.plaene.get(nr)?;
        let loesung = fest.get(&n)?;
        let o = plan.platz(feld, 0, "").ok()?;
        let (fx, vx) = eigene(modell.groesse(plan.x));
        let (fw, vw) = eigene(modell.groesse(feld));
        let geo = &loesung.geometrie;
        let mut x = Vec::new();
        let mut werte = Vec::new();
        let n = geo.intervalle();
        let mut proben = |i: usize, t: f64| -> Option<()> {
            let punkt = plan.punkt(geo, &loesung.werte, i, t)?;
            x.push((punkt.werte.first()? - vx) / fx);
            werte.push((punkt.werte.get(o)? - vw) / fw);
            Some(())
        };
        for i in 0..n {
            for p in 0..KURVENPROBEN {
                proben(i, anzahl(p) / anzahl(KURVENPROBEN))?;
            }
            if geo.netz.bruch_am_knoten(i + 1).is_some() {
                proben(i, 1.0)?;
            }
        }
        let _ = ort_werte;
        Some(Feldkurve {
            feld,
            lauf: plan.lauf,
            x,
            werte,
        })
    }

    /// Ein gelöster Verlauf an Anteilen `s` seines Bereichs (`x = Anfang + s·Spanne`), in
    /// den Einheiten von Laufgröße und Verlauf: Stellen und Werte. An einer Bruchstelle der
    /// Wert rechts davon. `None`, wenn `feld` kein gelöster Verlauf der Frage ist.
    pub(crate) fn an_anteilen(
        &self,
        frage: &GepruefteFrage<'_>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        feld: GroesseId,
        anteile: &[f64],
    ) -> Option<(Vec<f64>, Vec<f64>)> {
        let modell = frage.modell();
        let n = modell.feldsystem().netz_von(feld)?;
        let plan = self.plaene.iter().find(|p| p.netz == n)?;
        let loesung = fest.get(&n)?;
        let o = plan.platz(feld, 0, "").ok()?;
        let (fx, vx) = eigene(modell.groesse(plan.x));
        let (fw, vw) = eigene(modell.groesse(feld));
        let geo = &loesung.geometrie;
        let (anfang, ende) = (*geo.p.first()?, *geo.p.last()?);
        let mut x = Vec::with_capacity(anteile.len());
        let mut werte = Vec::with_capacity(anteile.len());
        for &s in anteile {
            let (i, t) = Laufplan::suche(geo, anfang + s * (ende - anfang))?;
            let punkt = plan.punkt(geo, &loesung.werte, i, t)?;
            x.push((punkt.werte.first()? - vx) / fx);
            werte.push((punkt.werte.get(o)? - vw) / fw);
        }
        Some((x, werte))
    }

    /// Bewertung eines Nachweises für alle Stellen (`links <= rechts`, eine Seite liest einen
    /// Verlauf an der Stelle) an Anteilen des Bereichs seiner Laufgröße: Auslastung
    /// `links / rechts` oder mit `abstand` der Abstand `rechts − links` (SI). Liefert die
    /// Laufgröße, die Stellen (ihre Einheit) und die Bewertungen. `None`, wenn keine Seite
    /// einen gelösten Verlauf an der Stelle liest (Kennzahlen wie `max`).
    #[expect(
        clippy::too_many_arguments,
        reason = "Lösung, Seiten und Anteile wie `seiten`"
    )]
    pub(crate) fn nachweis_an_anteilen(
        &self,
        frage: &GepruefteFrage<'_>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        ort_werte: &[f64],
        links: &Ausdruck,
        rechts: &Ausdruck,
        abstand: bool,
        anteile: &[f64],
    ) -> Option<(LaufId, Vec<f64>, Vec<f64>)> {
        let modell = frage.modell();
        let n = links
            .groessen()
            .iter()
            .chain(rechts.groessen().iter())
            .find_map(|g| modell.feldsystem().netz_von(*g))?;
        let plan = self.plaene.iter().find(|p| p.netz == n)?;
        let l = plan.lauf;
        let lg = fest.get(&n)?;
        let n_ort = ort_werte.len();
        let fl = Feldrechnung::punktformel(modell, plan, &self.index, n_ort, links, "").ok()?;
        let fr = Feldrechnung::punktformel(modell, plan, &self.index, n_ort, rechts, "").ok()?;
        let mut werte = vec![0.0; self.laenge.max(n_ort)];
        werte.get_mut(..n_ort)?.copy_from_slice(ort_werte);
        let mut stapel = Vec::new();
        let (fx, vx) = eigene(modell.groesse(plan.x));
        let geo = &lg.geometrie;
        let (anfang, ende) = (*geo.p.first()?, *geo.p.last()?);
        let mut x = Vec::with_capacity(anteile.len());
        let mut kurve = Vec::with_capacity(anteile.len());
        for &s in anteile {
            let (i, t) = Laufplan::suche(geo, anfang + s * (ende - anfang))?;
            let punkt = plan.punkt(geo, &lg.werte, i, t)?;
            setze_punkt(&mut werte, plan.basis, &punkt.werte)?;
            let lw = fl.wert(&werte, &mut stapel)?;
            let rw = fr.wert(&werte, &mut stapel)?;
            x.push((punkt.werte.first()? - vx) / fx);
            kurve.push(if abstand { rw - lw } else { lw / rw });
        }
        Some((l, x, kurve))
    }

    /// Genaue Stelle und Wert einer Kennzahl über den gelösten Verläufen. `None` für
    /// Integrale, Sprünge, Ableitungen und Kennzahlen, die die Frage nicht löst.
    pub(crate) fn kennort(
        &self,
        frage: &GepruefteFrage<'_>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        ort_werte: &[f64],
        masse: &[Mass],
        knoten: &Feldknoten,
    ) -> Option<Kennort> {
        let modell = frage.modell();
        let n_ort = ort_werte.len();
        let ausdruck = Ausdruck::Feld(Box::new(knoten.clone()));
        let kennzahl = self
            .gelesene_kennzahl(modell, n_ort, &ausdruck, knoten)
            .ok()?;
        let nr = kennzahl.plan();
        let plan = self.plaene.get(nr)?;
        let loesung = fest.get(&plan.netz)?;
        // Was am Ort als Wert gilt.
        let lese = match knoten {
            Feldknoten::Stelle { verlauf, .. } | Feldknoten::Kennwert { verlauf, .. } => verlauf,
            Feldknoten::Erste { links, .. } => links,
            Feldknoten::Integral { .. }
            | Feldknoten::Sprung { .. }
            | Feldknoten::Abtastung { .. }
            | Feldknoten::Ableitung { .. } => {
                return None;
            }
        };
        let formel = Feldrechnung::punktformel(modell, plan, &self.index, n_ort, lese, "").ok()?;
        let aufbau = Aufbau {
            aktiv: Vec::new(),
            gitter: 0,
            schwanz: Vec::new(),
            spalte_von: HashMap::new(),
            nutzbar: HashMap::new(),
            eingang: Vec::new(),
            aussen: HashSet::new(),
        };
        let lagen = HashMap::new();
        let stand = self.fester_stand(fest);
        let rechner = self.rechner(&aufbau, masse, fest, &lagen);
        let mut werte = vec![0.0; self.laenge];
        werte.get_mut(..n_ort)?.copy_from_slice(ort_werte);
        let mut stapel = Vec::new();
        let (i, t) = rechner.kennpunkt(&stand, &kennzahl, &mut werte, &mut stapel)?;
        let punkt = plan.punkt(&loesung.geometrie, &loesung.werte, i, t)?;
        setze_punkt(&mut werte, plan.basis, &punkt.werte)?;
        let wert = formel.wert(&werte, &mut stapel)?;
        let (fx, vx) = eigene(modell.groesse(plan.x));
        Some(Kennort {
            lauf: plan.lauf,
            ort: (punkt.werte.first()? - vx) / fx,
            wert,
        })
    }

    /// Bei einem Nachweis für alle Stellen eines Verlaufs (keine Kennzahl, ein Verlauf
    /// beteiligt): Plan, Intervall und `t` der ungünstigsten Stelle (größtes `links/rechts`
    /// oder `links - rechts`), am Kennknoten genau dort. `None` sonst.
    #[expect(
        clippy::too_many_arguments,
        reason = "Frage, Lösung und beide Seiten gehören zu einer Suche"
    )]
    pub(crate) fn ungunstigste_stelle(
        &self,
        frage: &GepruefteFrage<'_>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        ort_werte: &[f64],
        masse: &[Mass],
        links: &Ausdruck,
        rechts: &Ausdruck,
        verhaeltnis: bool,
    ) -> Option<(usize, usize, f64)> {
        let modell = frage.modell();
        let l = netz_in(
            modell,
            &Ausdruck::Add(Box::new(links.clone()), Box::new(rechts.clone())),
        )?;
        if hat_kennzahl(links) || hat_kennzahl(rechts) {
            return None;
        }
        let n_ort = ort_werte.len();
        let aufbau = Aufbau {
            aktiv: Vec::new(),
            gitter: 0,
            schwanz: Vec::new(),
            spalte_von: HashMap::new(),
            nutzbar: HashMap::new(),
            eingang: Vec::new(),
            aussen: HashSet::new(),
        };
        let lagen = HashMap::new();
        let nr = self.plaene.iter().position(|p| p.netz == l)?;
        let plan = self.plaene.get(nr)?;
        let lg = fest.get(&l)?;
        let mass_ausdruck = if verhaeltnis {
            Ausdruck::Div(Box::new(links.clone()), Box::new(rechts.clone()))
        } else {
            Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()))
        };
        let f =
            Feldrechnung::punktformel(modell, plan, &self.index, n_ort, &mass_ausdruck, "").ok()?;
        let rechner = self.rechner(&aufbau, masse, fest, &lagen);
        let mut werte = vec![0.0; self.laenge];
        werte.get_mut(..n_ort)?.copy_from_slice(ort_werte);
        let mut stapel = Vec::new();
        let (i, t, _) = rechner.extrem(
            nr,
            &lg.geometrie,
            &lg.werte,
            &f,
            Kennart::Max,
            &mut werte,
            &mut stapel,
        )?;
        let kenn = Feldrechnung::ungunst(modell, links, rechts)
            .and_then(|(ziel, quelle)| plan.kennstelle(ziel, &quelle));
        let (i, t) = am_kennknoten(
            rechner.kennknoten(nr, kenn, &lg.geometrie),
            lg.geometrie.intervalle(),
            i,
            t,
        )?;
        Some((nr, i, t))
    }

    /// Wert eines Ausdrucks mit Kennzahlen über gelösten Verläufen (Nachweis mit Bezug)
    /// oder, für einen Ausdruck über Verläufe, die ungünstigste Stelle von `links - rechts`
    /// bzw. `links / rechts`: `(links, rechts, Stelle in der Einheit der Laufgröße)`.
    #[expect(
        clippy::too_many_arguments,
        reason = "Frage, Gitter, Belegung und beide Seiten eines Nachweises"
    )]
    pub(crate) fn seiten(
        &self,
        frage: &GepruefteFrage<'_>,
        fest: &HashMap<Teilnetz, Gitterloesung>,
        ort_werte: &[f64],
        masse: &[Mass],
        links: &Ausdruck,
        rechts: &Ausdruck,
        verhaeltnis: bool,
    ) -> Option<(f64, f64, Option<f64>)> {
        let modell = frage.modell();
        let mut kopie = self.clone();
        let n_ort = ort_werte.len();
        let aufbau = Aufbau {
            aktiv: Vec::new(),
            gitter: 0,
            schwanz: Vec::new(),
            spalte_von: HashMap::new(),
            nutzbar: HashMap::new(),
            eingang: Vec::new(),
            aussen: HashSet::new(),
        };
        let lagen = HashMap::new();
        let stand = self.fester_stand(fest);
        if let Some((nr, i, t)) =
            self.ungunstigste_stelle(frage, fest, ort_werte, masse, links, rechts, verhaeltnis)
        {
            let plan = self.plaene.get(nr)?;
            let lg = fest.get(&plan.netz)?;
            let fl = Feldrechnung::punktformel(modell, plan, &self.index, n_ort, links, "").ok()?;
            let fr =
                Feldrechnung::punktformel(modell, plan, &self.index, n_ort, rechts, "").ok()?;
            let mut werte = vec![0.0; self.laenge];
            werte.get_mut(..n_ort)?.copy_from_slice(ort_werte);
            let mut stapel = Vec::new();
            let punkt = plan.punkt(&lg.geometrie, &lg.werte, i, t)?;
            setze_punkt(&mut werte, plan.basis, &punkt.werte)?;
            let l_wert = fl.wert(&werte, &mut stapel)?;
            let r_wert = fr.wert(&werte, &mut stapel)?;
            let (fx, vx) = eigene(modell.groesse(plan.x));
            return Some((l_wert, r_wert, Some((punkt.werte.first()? - vx) / fx)));
        }
        // Mit Kennzahlen: als Zeile übersetzen und auswerten.
        let mut werte_seiten = Vec::with_capacity(2);
        for seite in [links, rechts] {
            let basis = kopie.laenge;
            let mut kennzahlen = Vec::new();
            let mut ersetze = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
                let Ausdruck::Feld(k) = x else {
                    return Ok(None);
                };
                let kennzahl = kopie.gelesene_kennzahl(modell, n_ort, x, k)?;
                let position = basis + kennzahlen.len();
                kennzahlen.push(kennzahl);
                Ok(Some(Ausdruck::Groesse(
                    platz_id(position).ok_or(RechenFehler::intern())?,
                )))
            };
            let uebersetzt = abbilde(seite, &mut ersetze).ok()?;
            for k in 0..kennzahlen.len() {
                kopie.index.insert(platz_id(basis + k)?, basis + k);
            }
            kopie.laenge = basis + kennzahlen.len();
            let mut werte = vec![0.0; kopie.laenge];
            werte.get_mut(..n_ort)?.copy_from_slice(ort_werte);
            let mut stapel = Vec::new();
            let rechner = kopie.rechner(&aufbau, masse, fest, &lagen);
            for (k, kennzahl) in kennzahlen.iter().enumerate() {
                let (w, _, _) =
                    rechner.kennzahl(&stand, kennzahl, &mut werte, &mut stapel, false)?;
                *werte.get_mut(basis + k)? = w;
            }
            let wert = uebersetzt
                .wert(&|g: GroesseId| kopie.index.get(&g).and_then(|&i| werte.get(i)).copied())?;
            werte_seiten.push(wert);
        }
        match werte_seiten.as_slice() {
            [l, r] => Some((*l, *r, None)),
            _ => None,
        }
    }

    /// Eine Kennzahl über einem gelösten Verlauf zum Auswerten, ohne neue Kennstellen
    /// anzulegen (vorhandene werden genutzt). `x` ist der Feldknoten als Ausdruck.
    fn gelesene_kennzahl(
        &self,
        modell: &crate::Modell,
        n_ort: usize,
        x: &Ausdruck,
        k: &Feldknoten,
    ) -> Result<Kennzahl, RechenFehler> {
        let l = netz_in(modell, x).ok_or(RechenFehler::intern())?;
        let plan_nr = self
            .plaene
            .iter()
            .position(|p| p.netz == l)
            .ok_or(RechenFehler::intern())?;
        let plan = self.plaene.get(plan_nr).ok_or(RechenFehler::intern())?;
        let stelle_von = |an: &Ausdruck| {
            plan.stellen
                .iter()
                .position(|s| s == an)
                .ok_or(RechenFehler::intern())
        };
        let formel =
            |a: &Ausdruck| Feldrechnung::punktformel(modell, plan, &self.index, n_ort, a, "");
        let kennzahl = match k {
            Feldknoten::Stelle { verlauf, an } => Kennzahl::Stelle {
                plan: plan_nr,
                formel: formel(verlauf)?,
                stelle: stelle_von(an)?,
            },
            Feldknoten::Kennwert { art, verlauf } => Kennzahl::Extrem {
                plan: plan_nr,
                formel: formel(verlauf)?,
                art: *art,
                kennstelle: plan.kennstelle(Kennziel::Extrem(art.sucht_groesstes()), verlauf),
            },
            Feldknoten::Integral { verlauf, grenzen } => {
                let (von, bis) = match grenzen {
                    Some((a, b)) => (stelle_von(a)?, stelle_von(b)?),
                    None => (0, 1),
                };
                Kennzahl::Integral {
                    plan: plan_nr,
                    formel: formel(verlauf)?,
                    von,
                    bis,
                }
            }
            Feldknoten::Erste {
                links,
                schwelle,
                rechts,
            } => {
                let quelle = Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()));
                Kennzahl::Erste {
                    plan: plan_nr,
                    formel: formel(&quelle)?,
                    schwelle: *schwelle,
                    kennstelle: plan.kennstelle(Kennziel::Erste(*schwelle), &quelle),
                }
            }
            Feldknoten::Sprung { .. }
            | Feldknoten::Abtastung { .. }
            | Feldknoten::Ableitung { .. } => {
                return Err(RechenFehler::intern());
            }
        };
        Ok(kennzahl)
    }
}

/// Ob ein Ausdruck eine Kennzahl (Stellenwert, Kennwert, Integral, first, jump) enthält.
fn hat_kennzahl(a: &Ausdruck) -> bool {
    let mut gefunden = false;
    let mut suche = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
        if let Ausdruck::Feld(k) = x
            && !matches!(**k, Feldknoten::Ableitung { .. })
        {
            gefunden = true;
        }
        Ok(None)
    };
    let _ = abbilde(a, &mut suche);
    gefunden
}
