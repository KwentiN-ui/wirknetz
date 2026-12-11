//! Löser für Verläufe über einer Laufgröße (M27, Konzept `konzept_dgl.md` 3.1–3.3).
//!
//! **Diskretisierung.** Jede Laufgröße bekommt ein festes Gitter: Bruchstellen (Grenzen,
//! Stellen aus `w(a)`, `jump(V, a)` und Integralgrenzen) teilen den Bereich in Abschnitte,
//! jeder Abschnitt hat [`INTERVALLE_JE_ABSCHNITT`] gleiche Intervalle in bezogenen
//! Koordinaten (`x = p_k + t (p_{k+1} - p_k)`). Bewegt sich eine Bruchstelle (`L`, `a`
//! unbekannt), wandert das Gitter mit; die Lösung hängt glatt von ihr ab.
//!
//! Jeder Verlauf mit Ableitung `n` hat die Zustände `w, w', …, w^(n-1)`; ein Verlauf ohne
//! Ableitung ist algebraisch. In jedem Intervall gilt Gauß-Kollokation mit drei Stufen
//! (implizites Runge-Kutta in Gesamtform): Unbekannte sind die Zustände am Knoten, die
//! Steigungen je Stufe und die algebraischen Verläufe je Stufe. Gleichungen: an jeder
//! Stufe `K_{w^(m)} = Y_{w^(m+1)}` und jeder Feldblock, am Intervallende die Stetigkeit
//! `y_{i+1} = y_i + h Σ b_j K_j` (mit der Sprunghöhe an einer Sprungstelle). Gerechnet wird
//! in SI; die Formeln der Blöcke stehen schon in SI.
//!
//! **Ein Newton.** Ein Teil mit Bedingungen an einen Verlauf löst Gitter, freie Werte
//! (Zustände am Anfang, Sprunghöhen) und seine skalaren Unbekannten gemeinsam; das lineare
//! System löst [`super::treppe::Treppe`]. Spätere Teile lesen das gelöste Gitter fest.
//!
//! **Kennzahlen.** Stellenwerte am Knoten (rechter Grenzwert, am Ende linker), Maximum und
//! Minimum über die Nullstellen der Ableitung je Intervall (Ableitung nach dem
//! Hüllkurvensatz), Integrale per Gauß-Quadratur, `first` per Nullstelle im Intervall.
#![expect(
    clippy::many_single_char_names,
    reason = "Formelzeichen der Kollokation (t, h, y, k, z, l, r)"
)]

use std::collections::{HashMap, HashSet};

use super::{Mass, Ort, Programm, RechenFehler, Treppe};
use crate::ausdruck::{Ausdruck, Feldknoten, Kennart, Schwelle};
use crate::feld::{Blockart, Feldfreiheit, Feldrolle, Spaeter, Verlaufsgrund};
use crate::id::{BlockId, GroesseId, Kennung, LaufId};
use crate::modell::{Groesse, Inhalt};
use crate::struktur::{GepruefteFrage, Seiten, Teil};
use crate::zusatz::Blockkennung;

/// Intervalle je Abschnitt zwischen zwei Bruchstellen.
pub(crate) const INTERVALLE_JE_ABSCHNITT: usize = 32;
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
/// Rest unter diesem Betrag, wenn kein Abstieg mehr möglich ist: im Rauschen.
const REST_RAUSCHEN: f64 = 1e-9;
/// Proben je Intervall für die Suche nach Extremen und ersten Stellen.
const PROBEN: usize = 8;
/// Halbierungen bei der Suche nach einer Nullstelle.
const BISEKTIONEN: usize = 60;
/// Relative Toleranz, unter der zwei Stellen zusammenfallen.
const GLEICHE_STELLE: f64 = 1e-12;

// ---------------------------------------------------------------------------------------
// Kollokation

/// Gauß-Stellen für drei Stufen auf `[0, 1]`.
fn stellen() -> [f64; STUFEN] {
    let w = 15.0_f64.sqrt() / 10.0;
    [0.5 - w, 0.5, 0.5 + w]
}

/// Lagrange-Basis über den Gauß-Stellen bei `t`: Wert `l`, Ableitung `dl`, Integral ab 0
/// `int` (die Zeile `A` der Butcher-Tafel bei `t = c_q`, die Gewichte `b` bei `t = 1`).
#[derive(Debug, Clone, Copy)]
struct Basis {
    l: [f64; STUFEN],
    dl: [f64; STUFEN],
    int: [f64; STUFEN],
}

fn basis(t: f64) -> Basis {
    let [c0, c1, c2] = stellen();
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

/// Alles über eine Laufgröße, was das Gitter braucht.
#[derive(Debug, Clone)]
struct Laufplan {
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
    /// Feldblöcke als `links - rechts`.
    bloecke: Vec<(BlockId, Formel)>,
    /// Stellen: 0 = untere Grenze, 1 = obere, dann weitere.
    stellen: Vec<Ausdruck>,
    /// Block, der eine Stelle zuerst nennt (für Meldungen).
    stellen_block: Vec<String>,
    spruenge: Vec<Sprungplan>,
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
            None => Err(RechenFehler::Intern),
        }
    }
}

/// Lage des Gitters einer Laufgröße an einem Stand.
#[derive(Debug, Clone)]
struct Geometrie {
    /// Bruchstellen aufsteigend.
    p: Vec<f64>,
    /// Ableitung jeder Bruchstelle nach den Schwanzspalten (nur beim Lösen).
    dp: Vec<Vec<(usize, f64)>>,
}

impl Geometrie {
    fn intervalle(&self) -> usize {
        self.p.len().saturating_sub(1) * INTERVALLE_JE_ABSCHNITT
    }

    fn spanne(&self) -> f64 {
        match (self.p.first(), self.p.last()) {
            (Some(a), Some(b)) => b - a,
            _ => 0.0,
        }
    }

    /// Abschnitt `k`, Platz `j` darin, `x_i` und `h` des Intervalls `i`.
    fn intervall(&self, i: usize) -> Option<(usize, usize, f64, f64)> {
        let k = i / INTERVALLE_JE_ABSCHNITT;
        let j = i % INTERVALLE_JE_ABSCHNITT;
        let a = *self.p.get(k)?;
        let b = *self.p.get(k + 1)?;
        let m = anzahl(INTERVALLE_JE_ABSCHNITT);
        let h = (b - a) / m;
        Some((k, j, a + anzahl(j) * h, h))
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
    /// Je Bruchstelle die Stelle, deren Ausdruck sie trägt.
    traeger: Vec<usize>,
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

    /// `true` für Kennzahlen, deren Wert ein Ort ist.
    fn ist_ort(&self) -> bool {
        match self {
            Self::Extrem { art, .. } => art.ist_ort(),
            Self::Erste { .. } => true,
            Self::Stelle { .. } | Self::Integral { .. } | Self::Sprung { .. } => false,
        }
    }
}

/// Eine Zeile eines Teils mit Verlauf: `links - rechts` über Größen und Kennzahlen.
#[derive(Debug, Clone)]
struct Teilzeile {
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
    /// Je Platz: (lokale Gitterspalte, Faktor).
    spalten: Vec<Vec<(usize, f64)>>,
    /// Je Platz: Ableitung nach der Intervallbreite `h`.
    dh: Vec<f64>,
    /// Je Platz: Ableitung nach `t`.
    ddt: Vec<f64>,
    /// Abschnitt, Ableitungen von `x` nach den Bruchstellen `k` und `k + 1`.
    abschnitt: usize,
    dx_dp: (f64, f64),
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
            Feldknoten::Ableitung { feld, ordnung } => Some((*feld, ordnung.get())),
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
    ) -> Result<Self, RechenFehler> {
        let modell = frage.modell();
        let system = modell.feldsystem();
        let mut index = ort_index.clone();
        let mut laenge = ort_index.len();
        let mut plaene = Vec::new();
        for &l in frage.laeufe() {
            let laufsystem = system.system(l).ok_or(RechenFehler::Intern)?;
            let lauf = modell.laeufe().lauf(l).ok_or(RechenFehler::Intern)?;
            let mut felder = HashMap::new();
            let mut zustaende = Vec::new();
            let mut oben = Vec::new();
            let mut alg = 0;
            for &(feld, ordnung) in laufsystem.felder() {
                if ordnung == 0 {
                    felder.insert(feld, Feldinfo::Alg(alg));
                    alg += 1;
                } else {
                    let erster = zustaende.len();
                    for m in 0..ordnung {
                        let id = laufsystem
                            .freiheiten()
                            .iter()
                            .copied()
                            .find(|&id| {
                                system.freiheit(id)
                                    == Some(Feldfreiheit::Zustand {
                                        lauf: l,
                                        feld,
                                        ableitung: m,
                                    })
                            })
                            .ok_or(RechenFehler::Intern)?;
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
                lauf: l,
                name: modell.name_oder_kennung(lauf.groesse()),
                x: lauf.groesse(),
                felder,
                zustaende,
                oben,
                alg,
                basis: laenge,
                bloecke: Vec::new(),
                stellen: vec![lauf.von().clone(), lauf.bis().clone()],
                stellen_block: vec![String::new(), String::new()],
                spruenge: Vec::new(),
            };
            for o in 0..plan.breite() {
                index.insert(
                    platz_id(laenge + o).ok_or(RechenFehler::Intern)?,
                    laenge + o,
                );
            }
            laenge += plan.breite();
            for &b in laufsystem.feldbloecke() {
                let block = modell.block(b).ok_or(RechenFehler::Intern)?;
                let name = modell.blockname_oder_kennung(b);
                let (links, rechts) = match block.inhalt() {
                    Inhalt::Gleichung { links, rechts } => (links, rechts),
                    Inhalt::Faelle(_) => return Err(spaeter(&name, Spaeter::Faelle)),
                    Inhalt::Kennlinie(_) => return Err(spaeter(&name, Spaeter::Kennlinie)),
                    _ => return Err(RechenFehler::Intern),
                };
                let rest = Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()));
                let formel =
                    Self::punktformel(modell, &plan, &index, ort_index.len(), &rest, &name)?;
                plan.bloecke.push((b, formel));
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
        for (nr, teil) in frage.teile().iter().enumerate() {
            let hat_bezug = teil.bloecke().any(|b| match b {
                Blockkennung::Modell(b) => matches!(system.blockart(b), Blockart::Bezug(_)),
                Blockkennung::Zusatz(_) => false,
            });
            if hat_bezug {
                let feldteil = aus.uebersetze_teil(frage, teil, ort_index.len())?;
                aus.teile.insert(nr, feldteil);
            }
        }
        Ok(aus)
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
        let mut gefunden: Vec<(LaufId, Ausdruck, Option<GroesseId>)> = Vec::new();
        let mut suche = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
            let Ausdruck::Feld(k) = x else {
                return Ok(None);
            };
            let Some(l) = lauf_in(modell, x) else {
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
                | Feldknoten::Ableitung { .. } => {}
            }
            Ok(Some(x.clone()))
        };
        abbilde(a, &mut suche)?;
        let system = modell.feldsystem();
        for (l, an, sprung) in gefunden {
            let Some(p) = self.plaene.iter().position(|p| p.lauf == l) else {
                continue;
            };
            let plan = self.plaene.get_mut(p).ok_or(RechenFehler::Intern)?;
            if an.groessen().contains(&plan.x) {
                return Err(spaeter(name, Spaeter::LaufendesIntegral));
            }
            let stelle = if let Some(s) = plan.stellen.iter().position(|s| *s == an) {
                s
            } else {
                plan.stellen.push(an);
                plan.stellen_block.push(name.to_owned());
                plan.stellen.len() - 1
            };
            if let Some(feld) = sprung {
                let nr = sprung_nr.entry(feld).or_insert(0);
                let freiheit = system
                    .system(l)
                    .ok_or(RechenFehler::Intern)?
                    .freiheiten()
                    .iter()
                    .copied()
                    .filter(|&id| {
                        system.freiheit(id)
                            == Some(Feldfreiheit::Sprung {
                                lauf: l,
                                feld,
                                block,
                            })
                    })
                    .nth(*nr)
                    .ok_or(RechenFehler::Intern)?;
                *nr += 1;
                let Some(Feldinfo::Zustand { erster, .. }) = plan.felder.get(&feld).copied() else {
                    return Err(RechenFehler::Intern);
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
                    Some(_) => return Err(RechenFehler::Intern),
                    None => None,
                };
                if let Some(o) = lokal {
                    let id = platz_id(plan.basis + o).ok_or(RechenFehler::Intern)?;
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
            let p = *index.get(&g).ok_or(RechenFehler::Intern)?;
            let ziel = if p < n_ort {
                Platz::Skalar(p)
            } else {
                platz(p).ok_or(RechenFehler::Intern)?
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
            let (links, rechts) = match frage.seiten(block).ok_or(RechenFehler::Intern)? {
                Seiten::Gleichung(l, r) => (l.clone(), r.clone()),
                Seiten::Staerke(ports) => {
                    let bezug = super::bezugswerte(frage, block, ports)?;
                    super::staerke_gleichung(&bezug)
                }
                Seiten::Katalogspalte { .. }
                | Seiten::Faelle(_)
                | Seiten::Kennlinie(_)
                | Seiten::Ungleichung(..)
                | Seiten::Keine => return Err(spaeter(&name, Spaeter::Faelle)),
            };
            let rest = Ausdruck::Sub(Box::new(links), Box::new(rechts));
            let mut fehler = None;
            let mut sprung_nr: HashMap<GroesseId, usize> = HashMap::new();
            let mut ersetze = |x: &Ausdruck| -> Result<Option<Ausdruck>, RechenFehler> {
                let Ausdruck::Feld(k) = x else {
                    return Ok(None);
                };
                let l = lauf_in(modell, x).ok_or(RechenFehler::Intern)?;
                let plan_nr = self
                    .plaene
                    .iter()
                    .position(|p| p.lauf == l)
                    .ok_or(RechenFehler::Intern)?;
                let plan = self.plaene.get(plan_nr).ok_or(RechenFehler::Intern)?;
                let stelle_von = |an: &Ausdruck| {
                    plan.stellen
                        .iter()
                        .position(|s| s == an)
                        .ok_or(RechenFehler::Intern)
                };
                let formel =
                    |a: &Ausdruck| Self::punktformel(modell, plan, &self.index, n_ort, a, &name);
                let kennzahl = match &**k {
                    Feldknoten::Stelle { verlauf, an } => Kennzahl::Stelle {
                        plan: plan_nr,
                        formel: formel(verlauf)?,
                        stelle: stelle_von(an)?,
                    },
                    Feldknoten::Kennwert { art, verlauf } => Kennzahl::Extrem {
                        plan: plan_nr,
                        formel: formel(verlauf)?,
                        art: *art,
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
                    } => Kennzahl::Erste {
                        plan: plan_nr,
                        formel: formel(&Ausdruck::Sub(
                            Box::new(links.clone()),
                            Box::new(rechts.clone()),
                        ))?,
                        schwelle: *schwelle,
                    },
                    Feldknoten::Sprung { feld, .. } => {
                        let Blockkennung::Modell(b) = block else {
                            return Err(RechenFehler::Intern);
                        };
                        let nr = sprung_nr.entry(*feld).or_insert(0);
                        let system = modell.feldsystem();
                        let freiheit = system
                            .system(l)
                            .ok_or(RechenFehler::Intern)?
                            .freiheiten()
                            .iter()
                            .copied()
                            .filter(|&id| {
                                system.freiheit(id)
                                    == Some(Feldfreiheit::Sprung {
                                        lauf: l,
                                        feld: *feld,
                                        block: b,
                                    })
                            })
                            .nth(*nr)
                            .ok_or(RechenFehler::Intern)?;
                        *nr += 1;
                        Kennzahl::Sprung {
                            plan: plan_nr,
                            freiheit,
                        }
                    }
                    Feldknoten::Ableitung { .. } => {
                        fehler = Some(RechenFehler::Intern);
                        return Ok(Some(x.clone()));
                    }
                };
                let position = basis + kennzahlen.len();
                kennzahlen.push(kennzahl);
                Ok(Some(Ausdruck::Groesse(
                    platz_id(position).ok_or(RechenFehler::Intern)?,
                )))
            };
            roh.push(abbilde(&rest, &mut ersetze)?);
            if let Some(f) = fehler {
                return Err(f);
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
            let id = platz_id(basis + k).ok_or(RechenFehler::Intern)?;
            self.index.insert(id, basis + k);
        }
        self.laenge = basis + kennzahlen.len();
        let anzahl_kennzahlen = kennzahlen.len();
        let zeilen = roh
            .iter()
            .zip(bedingungen)
            .map(|(a, bedingung)| {
                Ok(Teilzeile {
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
    pub(crate) fn offene_plaene(&self, fest: &HashMap<LaufId, Gitterloesung>) -> Vec<usize> {
        self.plaene
            .iter()
            .enumerate()
            .filter(|(_, p)| !fest.contains_key(&p.lauf))
            .map(|(nr, _)| nr)
            .collect()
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
        let (abschnitt, j, xi, h) = geo.intervall(i)?;
        let b = basis(t);
        let breite = self.breite();
        let mut werte = vec![0.0; breite];
        let mut spalten = vec![Vec::new(); breite];
        let mut dh = vec![0.0; breite];
        let mut ddt = vec![0.0; breite];
        let m = anzahl(INTERVALLE_JE_ABSCHNITT);
        let anteil = (anzahl(j) + t) / m;
        *werte.get_mut(0)? = xi + t * h;
        *ddt.get_mut(0)? = h;
        let wert = |s: usize| gitter.get(s).copied();
        for s in 0..self.ny() {
            let y = wert(self.spalte_y(i, s))?;
            let mut summe = 0.0;
            let mut steigung = 0.0;
            let platz_spalten = spalten.get_mut(1 + s)?;
            platz_spalten.push((self.spalte_y(i, s), 1.0));
            for q in 0..STUFEN {
                let spalte = self.spalte_k(i, q, s);
                let k = wert(spalte)?;
                let int = *b.int.get(q)?;
                summe += int * k;
                steigung += b.l.get(q)? * k;
                platz_spalten.push((spalte, h * int));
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
                let spalte = self.spalte_k(i, q, oben);
                let k = wert(spalte)?;
                summe += b.l.get(q)? * k;
                steigung += b.dl.get(q)? * k;
                spalten.get_mut(platz)?.push((spalte, *b.l.get(q)?));
            }
            *werte.get_mut(platz)? = summe;
            *ddt.get_mut(platz)? = steigung;
        }
        for a in 0..self.alg {
            let platz = 1 + self.ny() + self.nf() + a;
            let mut summe = 0.0;
            let mut steigung = 0.0;
            for q in 0..STUFEN {
                let spalte = self.spalte_z(i, q, a);
                let z = wert(spalte)?;
                summe += b.l.get(q)? * z;
                steigung += b.dl.get(q)? * z;
                spalten.get_mut(platz)?.push((spalte, *b.l.get(q)?));
            }
            *werte.get_mut(platz)? = summe;
            *ddt.get_mut(platz)? = steigung;
        }
        Some(Punkt {
            werte,
            spalten,
            dh,
            ddt,
            abschnitt,
            dx_dp: (1.0 - anteil, anteil),
        })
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

    /// Ableitung nach `t` am Punkt.
    fn nach_t(&self, werte: &[f64], punkt: &Punkt, stapel: &mut Vec<f64>) -> Option<f64> {
        let mut summe = 0.0;
        for (p, d) in self.ableitungen(werte, stapel)? {
            if let Platz::Punkt(o) = p {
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
    fest: &'r HashMap<LaufId, Gitterloesung>,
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

    /// Gitterwerte und Geometrie eines Plans am Stand.
    fn gitter<'s>(&'s self, stand: &'s Stand, nr: usize) -> Option<(&'s [f64], &'s Geometrie)> {
        let plan = self.plan(nr)?;
        let geo = stand.geometrie.get(&nr)?;
        if let Some(v) = self.versatz(nr) {
            let n = plan.gitterspalten(geo.intervalle());
            Some((stand.gitter.get(v..v + n)?, geo))
        } else {
            Some((self.fest.get(&plan.lauf)?.werte.as_slice(), geo))
        }
    }

    /// Platz einer Bruchstelle, aktiv oder fest.
    fn bruchstelle(&self, nr: usize, stelle: usize) -> Option<usize> {
        let plan = self.plan(nr)?;
        let lage = match self.lagen.get(&nr) {
            Some(l) => l,
            None => &self.fest.get(&plan.lauf)?.lage,
        };
        lage.platz.get(stelle).copied()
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
        let versatz = self.versatz(nr);
        let m = anzahl(INTERVALLE_JE_ABSCHNITT);
        let mut d_pk = 0.0;
        let mut d_pk1 = 0.0;
        for &(platz, wert) in d {
            match platz {
                Platz::Punkt(o) => {
                    if let Some(v) = versatz {
                        for &(s, c) in punkt.spalten.get(o)? {
                            ziel.push((v + s, faktor * wert * c));
                        }
                    }
                    let dh = *punkt.dh.get(o)?;
                    d_pk -= wert * dh / m;
                    d_pk1 += wert * dh / m;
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
            let d = formel.ableitungen(werte, stapel)?;
            self.kette(nr, geo, punkt, &d, 1.0, werte, &mut gradient)?;
        }
        Some((wert, gradient))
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
        let n = geo.intervalle();
        let massstab_punkt = plan.massstaebe(geo, gitter);
        let betrag_von = |formel: &Formel, werte: &mut [f64], stapel: &mut Vec<f64>| {
            setze_punkt(werte, plan.basis, &massstab_punkt)?;
            formel.betrag.wert(werte, stapel)
        };
        match kennzahl {
            Kennzahl::Stelle { formel, stelle, .. } => {
                let k = self.bruchstelle(nr, *stelle)?;
                let (i, t) = if k * INTERVALLE_JE_ABSCHNITT >= n {
                    (n.checked_sub(1)?, 1.0)
                } else {
                    (k * INTERVALLE_JE_ABSCHNITT, 0.0)
                };
                let punkt = plan.punkt(geo, gitter, i, t)?;
                let (wert, g) =
                    self.am_punkt(nr, geo, &punkt, formel, werte, stapel, mit_gradient)?;
                let massstab = betrag_von(formel, werte, stapel)?.max(wert.abs());
                Some((wert, massstab, g))
            }
            Kennzahl::Extrem { formel, art, .. } => {
                let (i, t, _) = self.extrem(nr, geo, gitter, formel, *art, werte, stapel)?;
                let punkt = plan.punkt(geo, gitter, i, t)?;
                if art.ist_ort() {
                    let x = *punkt.werte.first()?;
                    return Some((x, geo.spanne().abs().max(x.abs()), Vec::new()));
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
                let gewichte = basis(1.0).int;
                let c = stellen();
                let m = anzahl(INTERVALLE_JE_ABSCHNITT);
                let mut summe = 0.0;
                let mut gradient = Vec::new();
                for i in (unten * INTERVALLE_JE_ABSCHNITT)..(oben * INTERVALLE_JE_ABSCHNITT) {
                    let (_, _, _, h) = geo.intervall(i)?;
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
                            for (kk, dh) in [(k, -1.0 / m), (k + 1, 1.0 / m)] {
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
                formel, schwelle, ..
            } => {
                let (i, t) = self.erste(nr, geo, gitter, formel, *schwelle, werte, stapel)?;
                let punkt = plan.punkt(geo, gitter, i, t)?;
                let x = *punkt.werte.first()?;
                Some((x, geo.spanne().abs().max(x.abs()), Vec::new()))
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
            let e = formel.wert(werte, stapel)?;
            let d = formel.nach_t(werte, &punkt, stapel)?;
            Some((vorzeichen * e, vorzeichen * d))
        };
        for i in 0..geo.intervalle() {
            let mut kandidaten = vec![0.0, 1.0];
            let mut vorher: Option<(f64, f64)> = None;
            for p in 0..=PROBEN {
                let t = anzahl(p) / anzahl(PROBEN);
                let (_, d) = wert_bei(i, t, werte, stapel)?;
                if let Some((t0, d0)) = vorher
                    && d0 > 0.0
                    && d <= 0.0
                {
                    // Steigung von + nach -: ein Maximum dazwischen.
                    let (mut a, mut b) = (t0, t);
                    for _ in 0..BISEKTIONEN {
                        let mitte = 0.5 * (a + b);
                        let (_, dm) = wert_bei(i, mitte, werte, stapel)?;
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
            for t in kandidaten {
                let (e, _) = wert_bei(i, t, werte, stapel)?;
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
        };
        let c = stellen();
        let gewichte = basis(1.0).int;
        for &(nr, versatz) in &self.aufbau.aktiv {
            let plan = self.plan(nr)?;
            let (gitter, geo) = self.gitter(stand, nr)?;
            let massstab = plan.massstaebe(geo, gitter);
            // Größenordnung jedes Feldblocks aus den Maßstäben der Plätze.
            setze_punkt(&mut werte, plan.basis, &massstab)?;
            let block_groesse: Vec<f64> = plan
                .bloecke
                .iter()
                .map(|(_, f)| f.betrag.wert(&werte, &mut stapel).map(fest))
                .collect::<Option<_>>()?;
            let n = geo.intervalle();
            let m = anzahl(INTERVALLE_JE_ABSCHNITT);
            for i in 0..n {
                let (_, _, _, h) = geo.intervall(i)?;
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
                    }
                    // Feldblöcke.
                    for ((_, formel), &groesse) in plan.bloecke.iter().zip(&block_groesse) {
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
                    if knoten % INTERVALLE_JE_ABSCHNITT == 0 && knoten < n {
                        let k = knoten / INTERVALLE_JE_ABSCHNITT;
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
                        let k = i / INTERVALLE_JE_ABSCHNITT;
                        for (kk, dh) in [(k, -1.0 / m), (k + 1, 1.0 / m)] {
                            for &(spalte, cc) in geo.dp.get(kk)? {
                                g.push((spalte, -summe * dh * cc));
                            }
                        }
                    }
                    aus.zeilen.push(g);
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
        for zeile in teil
            .zeilen
            .iter()
            .filter(|z| !nur_bedingungen || z.bedingung)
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
        }
        Some(aus)
    }
}

fn fest(v: f64) -> f64 {
    if v > 0.0 && v.is_finite() { v } else { 1.0 }
}

impl Feldrechnung {
    /// Lage der Bruchstellen eines Plans an den Werten des Orts: aufsteigend, gleiche
    /// zusammengelegt.
    fn lage(
        &self,
        nr: usize,
        werte: &dyn Fn(GroesseId) -> Option<f64>,
    ) -> Result<(Lage, Vec<f64>), RechenFehler> {
        let plan = self.plaene.get(nr).ok_or(RechenFehler::Intern)?;
        let wert_von = |a: &Ausdruck| {
            a.wert(&|g| werte(g))
                .filter(|w| w.is_finite())
                .ok_or(RechenFehler::Intern)
        };
        let von = wert_von(plan.stellen.first().ok_or(RechenFehler::Intern)?)?;
        let bis = wert_von(plan.stellen.get(1).ok_or(RechenFehler::Intern)?)?;
        if bis <= von {
            return Err(RechenFehler::Verlauf(Verlaufsgrund::BereichLeer {
                lauf: plan.name.clone(),
                von,
                bis,
            }));
        }
        let spanne = bis - von;
        let mut stellen: Vec<(usize, f64)> = Vec::with_capacity(plan.stellen.len());
        for (s, a) in plan.stellen.iter().enumerate() {
            let w = wert_von(a)?;
            let innen = plan.spruenge.iter().any(|sp| sp.stelle == s);
            let rand = GLEICHE_STELLE * spanne;
            let ausserhalb = if innen {
                w <= von + rand || w >= bis - rand
            } else {
                w < von - rand || w > bis + rand
            };
            if ausserhalb {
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
        let mut traeger: Vec<usize> = Vec::new();
        let mut p: Vec<f64> = Vec::new();
        for (s, w) in stellen {
            let neu = p
                .last()
                .is_none_or(|&letzte| w - letzte > GLEICHE_STELLE * spanne);
            if neu {
                p.push(w);
                traeger.push(s);
            }
            // Die Grenzen tragen ihre Bruchstelle selbst.
            if s <= 1
                && let Some(t) = traeger.last_mut()
            {
                *t = s;
                if let Some(letzte) = p.last_mut() {
                    *letzte = w;
                }
            }
            *platz.get_mut(s).ok_or(RechenFehler::Intern)? = traeger.len() - 1;
        }
        Ok((Lage { platz, traeger }, p))
    }

    /// Geometrie aus einer Lage: Bruchstellen und ihre Ableitungen nach dem Schwanz.
    fn geometrie(
        &self,
        nr: usize,
        lage: &Lage,
        ort_werte: &[f64],
        schwanz: &dyn Fn(usize) -> Option<(usize, f64)>,
    ) -> Option<Geometrie> {
        let plan = self.plaene.get(nr)?;
        let wert = |g: GroesseId| self.index.get(&g).and_then(|&i| ort_werte.get(i)).copied();
        let mut p = Vec::with_capacity(lage.traeger.len());
        let mut dp = Vec::with_capacity(lage.traeger.len());
        for &s in &lage.traeger {
            let a = plan.stellen.get(s)?;
            p.push(a.wert(&wert).filter(|w| w.is_finite())?);
            let mut d = Vec::new();
            for g in a.groessen() {
                let i = *self.index.get(&g)?;
                if let Some((spalte, dx_du)) = schwanz(i) {
                    let ab = a.ableitung(g).wert(&wert)?;
                    if ab != 0.0 {
                        d.push((spalte, ab * dx_du));
                    }
                }
            }
            dp.push(d);
        }
        p.windows(2)
            .all(|w| matches!(w, [a, b] if b > a))
            .then_some(Geometrie { p, dp })
    }
}

impl Ort<'_, '_> {
    /// Löst einen Teil mit Bedingungen an Verläufe (oder, ohne `teil_nr`, nur die Gitter
    /// der Pläne `nur`). `geloest` sind die Größen, die schon Werte haben.
    #[expect(
        clippy::too_many_lines,
        reason = "Aufbau, Newton mit Dämpfung und Übernahme in einem Gang"
    )]
    pub(super) fn loese_feldteil(
        &mut self,
        rechnung: &Feldrechnung,
        teil_nr: Option<usize>,
        teil: Option<&Teil>,
        nur: &[usize],
        geloest: &HashSet<GroesseId>,
    ) -> Result<usize, RechenFehler> {
        let feldteil = match teil_nr {
            Some(nr) => Some(rechnung.teile.get(&nr).ok_or(RechenFehler::Intern)?),
            None => None,
        };
        let blockname = |b: Blockkennung| self.frage.blockname(b).to_string();
        let unbekannt: Vec<GroesseId> = teil.map(|t| t.groessen().collect()).unwrap_or_default();
        let unbekannt_menge: HashSet<GroesseId> = unbekannt.iter().copied().collect();
        // Aktive Pläne: gelesen und noch ohne Gitter.
        let mut plaene: Vec<usize> = feldteil.map(|t| t.plaene.clone()).unwrap_or_default();
        plaene.extend(nur);
        plaene.sort_unstable();
        plaene.dedup();
        let mut aktiv = Vec::new();
        let mut gitter = 0;
        let mut lagen: HashMap<usize, Lage> = HashMap::new();
        let mut freiheiten: HashSet<GroesseId> = HashSet::new();
        let mut schwanz: Vec<Schwanzspalte> = Vec::new();
        let index = self.index.clone();
        let ort_wert =
            |werte: &[f64], g: GroesseId| index.get(&g).and_then(|&i| werte.get(i)).copied();
        for &nr in &plaene {
            let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::Intern)?;
            if self.gitter.contains_key(&plan.lauf) {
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
            let (lage, _) = rechnung.lage(nr, &|g| ort_wert(werte, g))?;
            let intervalle = lage.traeger.len().saturating_sub(1) * INTERVALLE_JE_ABSCHNITT;
            aktiv.push((nr, gitter));
            gitter += plan.gitterspalten(intervalle);
            for &z in &plan.zustaende {
                if !unbekannt_menge.contains(&z) {
                    return Err(RechenFehler::Intern);
                }
                freiheiten.insert(z);
            }
            for s in &plan.spruenge {
                let index = *self.index.get(&s.freiheit).ok_or(RechenFehler::Intern)?;
                if !unbekannt_menge.contains(&s.freiheit) {
                    return Err(RechenFehler::Intern);
                }
                freiheiten.insert(s.freiheit);
                schwanz.push(Schwanzspalte::Sprung { index });
            }
            lagen.insert(nr, lage);
        }
        for &g in &unbekannt {
            if !freiheiten.contains(&g) {
                let index = *self.index.get(&g).ok_or(RechenFehler::Intern)?;
                schwanz.push(Schwanzspalte::Skalar { index });
            }
        }
        let spalte_von: HashMap<usize, usize> = schwanz
            .iter()
            .enumerate()
            .map(|(j, s)| (s.index(), j))
            .collect();
        let aufbau = Aufbau {
            aktiv,
            gitter,
            schwanz,
            spalte_von,
        };
        // Orte als Kennzahl dürfen nicht von Unbekannten dieses Teils abhängen.
        if let Some(t) = feldteil {
            for (k, kennzahl) in t.kennzahlen.iter().enumerate() {
                if !kennzahl.ist_ort() {
                    continue;
                }
                let aktiv_plan = aufbau.aktiv.iter().any(|(p, _)| *p == kennzahl.plan());
                let (Kennzahl::Extrem { formel, .. } | Kennzahl::Erste { formel, .. }) = kennzahl
                else {
                    continue;
                };
                let mit_unbekannter = formel.ableitungen.iter().any(
                    |(p, _)| matches!(p, Platz::Skalar(i) if aufbau.spalte_von.contains_key(i)),
                );
                let im_teil = t.zeilen.iter().any(|z| {
                    z.formel
                        .ableitungen
                        .iter()
                        .any(|(p, _)| *p == Platz::Kennzahl(k))
                });
                if (aktiv_plan || mit_unbekannter) && im_teil {
                    let block = teil
                        .and_then(|t| t.bloecke().next())
                        .map(blockname)
                        .unwrap_or_default();
                    return Err(spaeter(&block, Spaeter::OrtAlsBedingung));
                }
            }
        }
        // Startwerte: Zustände am Anfang überall, Steigungen null.
        let mut stand = Stand {
            gitter: vec![0.0; aufbau.gitter],
            geometrie: HashMap::new(),
        };
        for &(nr, versatz) in &aufbau.aktiv {
            let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::Intern)?;
            let lage = lagen.get(&nr).ok_or(RechenFehler::Intern)?;
            let intervalle = lage.traeger.len().saturating_sub(1) * INTERVALLE_JE_ABSCHNITT;
            for (s, z) in plan.zustaende.iter().enumerate() {
                let y0 = ort_wert(&self.werte, *z).ok_or(RechenFehler::Intern)?;
                for i in 0..=intervalle {
                    *stand
                        .gitter
                        .get_mut(versatz + plan.spalte_y(i, s))
                        .ok_or(RechenFehler::Intern)? = y0;
                }
            }
        }
        let fest = std::mem::take(&mut self.gitter);
        // Vorlauf: das Gitter aus den Startwerten am Anfang einmal durchrechnen (Teil und
        // Schwanz fest). Ein konstanter Start macht Kennzahlen wie `max(abs(w))` sonst
        // gleichgültig gegen alles außer dem ersten Knoten.
        let mut projektion = false;
        if !aufbau.aktiv.is_empty() && feldteil.is_some() {
            let mut ziele = Vec::new();
            for &(nr, versatz) in &aufbau.aktiv {
                let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::Intern)?;
                for (s, z) in plan.zustaende.iter().enumerate() {
                    let y0 = ort_wert(&self.werte, *z).ok_or(RechenFehler::Intern)?;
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
            // Dann die Rand- und Übergangsbedingungen mit festen skalaren Unbekannten,
            // wenn genau deren Zahl an Zeilen ohne Bedingung übrig bleibt (etwa `f =
            // max(abs(w))` für `h`): So startet der volle Newton von einem Verlauf, der die
            // Ränder schon erfüllt.
            if let Some(t) = feldteil {
                let skalare = aufbau
                    .schwanz
                    .iter()
                    .filter(|s| matches!(s, Schwanzspalte::Skalar { .. }))
                    .count();
                let andere = t.zeilen.iter().filter(|z| !z.bedingung).count();
                if skalare > 0 && andere == skalare {
                    let sicherung = stand.clone();
                    if self
                        .feld_newton(
                            rechnung,
                            &aufbau,
                            &lagen,
                            &fest,
                            Some(t),
                            teil,
                            &mut stand,
                            Some(&[]),
                            false,
                        )
                        .is_err()
                    {
                        stand = sicherung;
                    } else {
                        projektion = true;
                    }
                }
            }
        }
        let ergebnis = self.feld_newton(
            rechnung, &aufbau, &lagen, &fest, feldteil, teil, &mut stand, None, projektion,
        );
        self.gitter = fest;
        let schritte = ergebnis?;
        // Übernehmen: Zustände am Anfang in die freien Werte, Gitter speichern.
        for &(nr, versatz) in &aufbau.aktiv {
            let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::Intern)?;
            let geo = stand
                .geometrie
                .get(&nr)
                .ok_or(RechenFehler::Intern)?
                .clone();
            let lage = lagen.get(&nr).ok_or(RechenFehler::Intern)?.clone();
            // Zusammengelegte Stellen müssen beisammen geblieben sein.
            let werte = &self.werte;
            let (neu, _) = rechnung.lage(nr, &|g| ort_wert(werte, g))?;
            if neu.platz != lage.platz {
                return Err(RechenFehler::Verlauf(Verlaufsgrund::StellenVerschoben {
                    lauf: plan.name.clone(),
                }));
            }
            let n = plan.gitterspalten(geo.intervalle());
            let werte_gitter = stand
                .gitter
                .get(versatz..versatz + n)
                .ok_or(RechenFehler::Intern)?
                .to_vec();
            for (s, z) in plan.zustaende.iter().enumerate() {
                let i = *self.index.get(z).ok_or(RechenFehler::Intern)?;
                *self.werte.get_mut(i).ok_or(RechenFehler::Intern)? = *werte_gitter
                    .get(plan.spalte_y(0, s))
                    .ok_or(RechenFehler::Intern)?;
            }
            self.gitter.insert(
                plan.lauf,
                Gitterloesung {
                    lage,
                    geometrie: Geometrie {
                        p: geo.p,
                        dp: vec![Vec::new(); lage_len(&neu)],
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
        fest: &HashMap<LaufId, Gitterloesung>,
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
            let mut treppe = Treppe::neu(aufbau.gitter, aufbau.schwanz.len());
            for ((zeile, r), s) in auswertung.zeilen.iter().zip(&reste).zip(&skalen) {
                let skaliert: Vec<(usize, f64)> = zeile.iter().map(|&(c, w)| (c, w / s)).collect();
                treppe.zeile(&skaliert, -r).ok_or(RechenFehler::Intern)?;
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
                            .ok_or(RechenFehler::Intern)?
                            .schritt(*x0, d),
                    };
                    *self.werte.get_mut(s.index()).ok_or(RechenFehler::Intern)? = neu;
                }
                if faktor >= 1.0 && relativ <= SCHRITT_GELOEST {
                    self.geometrie_setzen(rechnung, aufbau, lagen, fest, stand)
                        .ok_or(RechenFehler::Intern)?;
                    return Ok(schritt + 1);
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
                    *self.werte.get_mut(s.index()).ok_or(RechenFehler::Intern)? = *x0;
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

    /// Setzt die Geometrie aller gelesenen Pläne am jetzigen Stand.
    fn geometrie_setzen(
        &self,
        rechnung: &Feldrechnung,
        aufbau: &Aufbau,
        lagen: &HashMap<usize, Lage>,
        fest: &HashMap<LaufId, Gitterloesung>,
        stand: &mut Stand,
    ) -> Option<()> {
        stand.geometrie.clear();
        for (nr, plan) in rechnung.plaene.iter().enumerate() {
            if let Some(lage) = lagen.get(&nr) {
                let schwanz = |i: usize| {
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
            } else if let Some(g) = fest.get(&plan.lauf) {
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
    }
    for (j, s) in aufbau.schwanz.iter().enumerate() {
        if nur_skalare && matches!(s, Schwanzspalte::Sprung { .. }) {
            continue;
        }
        a.reste.push(0.0);
        a.groessen.push(1.0);
        a.zeilen.push(vec![(aufbau.gitter + j, 1.0)]);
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
        fest: &'r HashMap<LaufId, Gitterloesung>,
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
    fn fester_stand(&self, fest: &HashMap<LaufId, Gitterloesung>) -> Stand {
        let mut geometrie = HashMap::new();
        for (nr, plan) in self.plaene.iter().enumerate() {
            if let Some(g) = fest.get(&plan.lauf) {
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
        fest: &HashMap<LaufId, Gitterloesung>,
        ort_werte: &[f64],
        feld: GroesseId,
    ) -> Option<Feldkurve> {
        let modell = frage.modell();
        let Some(Feldrolle::Feld(l)) = modell.feldrolle(feld) else {
            return None;
        };
        let nr = self.plaene.iter().position(|p| p.lauf == l)?;
        let plan = self.plaene.get(nr)?;
        let loesung = fest.get(&l)?;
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
            if (i + 1) % INTERVALLE_JE_ABSCHNITT == 0 {
                proben(i, 1.0)?;
            }
        }
        let _ = ort_werte;
        Some(Feldkurve {
            feld,
            lauf: l,
            x,
            werte,
        })
    }

    /// Wert eines Ausdrucks mit Kennzahlen über gelösten Verläufen (Nachweis mit Bezug)
    /// oder, für einen Ausdruck über Verläufe, die ungünstigste Stelle von `links - rechts`
    /// bzw. `links / rechts`: `(links, rechts, Stelle in der Einheit der Laufgröße)`.
    #[expect(
        clippy::too_many_arguments,
        reason = "Frage, Gitter, Belegung und beide Seiten eines Nachweises"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "Kennzahlen und ungünstigste Stelle in einem Zug"
    )]
    pub(crate) fn seiten(
        &self,
        frage: &GepruefteFrage<'_>,
        fest: &HashMap<LaufId, Gitterloesung>,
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
        };
        let lagen = HashMap::new();
        let stand = self.fester_stand(fest);
        if let Some(l) = lauf_in(
            modell,
            &Ausdruck::Add(Box::new(links.clone()), Box::new(rechts.clone())),
        ) && !hat_kennzahl(links)
            && !hat_kennzahl(rechts)
        {
            // Für alle Stellen: ungünstigste Stelle suchen.
            let nr = self.plaene.iter().position(|p| p.lauf == l)?;
            let plan = self.plaene.get(nr)?;
            let lg = fest.get(&l)?;
            let mass_ausdruck = if verhaeltnis {
                Ausdruck::Div(Box::new(links.clone()), Box::new(rechts.clone()))
            } else {
                Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()))
            };
            let f = Feldrechnung::punktformel(modell, plan, &self.index, n_ort, &mass_ausdruck, "")
                .ok()?;
            let fl = Feldrechnung::punktformel(modell, plan, &self.index, n_ort, links, "").ok()?;
            let fr =
                Feldrechnung::punktformel(modell, plan, &self.index, n_ort, rechts, "").ok()?;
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
                let l = lauf_in(modell, x).ok_or(RechenFehler::Intern)?;
                let plan_nr = kopie
                    .plaene
                    .iter()
                    .position(|p| p.lauf == l)
                    .ok_or(RechenFehler::Intern)?;
                let plan = kopie.plaene.get(plan_nr).ok_or(RechenFehler::Intern)?;
                let stelle_von = |an: &Ausdruck| {
                    plan.stellen
                        .iter()
                        .position(|s| s == an)
                        .ok_or(RechenFehler::Intern)
                };
                let formel = |a: &Ausdruck| {
                    Feldrechnung::punktformel(modell, plan, &kopie.index, n_ort, a, "")
                };
                let kennzahl = match &**k {
                    Feldknoten::Stelle { verlauf, an } => Kennzahl::Stelle {
                        plan: plan_nr,
                        formel: formel(verlauf)?,
                        stelle: stelle_von(an)?,
                    },
                    Feldknoten::Kennwert { art, verlauf } => Kennzahl::Extrem {
                        plan: plan_nr,
                        formel: formel(verlauf)?,
                        art: *art,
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
                    } => Kennzahl::Erste {
                        plan: plan_nr,
                        formel: formel(&Ausdruck::Sub(
                            Box::new(links.clone()),
                            Box::new(rechts.clone()),
                        ))?,
                        schwelle: *schwelle,
                    },
                    Feldknoten::Sprung { .. } | Feldknoten::Ableitung { .. } => {
                        return Err(RechenFehler::Intern);
                    }
                };
                let position = basis + kennzahlen.len();
                kennzahlen.push(kennzahl);
                Ok(Some(Ausdruck::Groesse(
                    platz_id(position).ok_or(RechenFehler::Intern)?,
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
