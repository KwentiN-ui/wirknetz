//! Rechnen am Ort: Werte lösen und lokale Exponenten bestimmen.
//!
//! Ablauf: Eine [`GepruefteFrage`] und eine [`Belegung`] (bekannte Werte und Startwerte)
//! ergeben einen [`Ort`]. Der Ort garantiert einen endlichen, positiven Wert für jede
//! Größe seines Ausschnitts. [`Ort::loese`] löst die Teile der Frage nacheinander und
//! bestimmt die Exponenten; das Ergebnis ist eine [`Loesung`].
//!
//! **Skalierung.** Unbekannte werden in `ln x` geführt. Eine Zeile `links = rechts` mit
//! gleichem Vorzeichen beider Seiten wird als `ln(links/rechts) = 0` gerechnet, sonst
//! wird durch `max(|links|, |rechts|)` geteilt. So arbeiten Größen von 1e-9 bis 1e11
//! gemeinsam, und die Jacobi-Matrix enthält direkt die lokalen Exponenten.
//! Größen mit Wert null oder negativem Wert werden vorerst mit Fehler abgelehnt.
//!
//! **Newton je Teil.** Exakte Jacobi-Matrix aus den symbolischen Ableitungen, Schritt
//! durch Halbieren gedämpft, bis der Rest kleiner wird.
//!
//! **Exponenten** `d ln(gesucht) / d ln(bekannt)`: je gesuchter Größe eine adjungierte
//! Lösung rückwärts über die Teile (`J_u^T λ = e_gesucht`, dann `-λ^T J_bekannt`).
//! Es entsteht nie eine volle Inverse; gelöst werden nur die kleinen Blöcke der Teile.
//!
//! Formeln werden für die innere Schleife in Programme in umgekehrter polnischer
//! Notation übersetzt, die über eine dichte Belegung des Ausschnitts rechnen.

use std::collections::{BinaryHeap, HashMap, HashSet};
use std::error::Error;
use std::fmt;

use crate::ausdruck::{Ausdruck, Funktion};
use crate::id::{BlockId, GroesseId};
use crate::modell::{Inhalt, Punkt};
use crate::struktur::{GepruefteFrage, Teil};

/// Höchstzahl der Newton-Schritte je Teil.
const HOECHSTE_SCHRITTE: usize = 200;
/// Höchstzahl der Halbierungen eines Schritts.
const HOECHSTE_HALBIERUNGEN: usize = 60;
/// Ein Teil gilt als gelöst, wenn jede skalierte Zeile kleiner ist.
const TOLERANZ: f64 = 1e-13;
/// Ein Schritt in `ln x` wird auf diese Länge begrenzt (Faktor e^3 je Schritt).
const HOECHSTER_SCHRITT: f64 = 3.0;

/// Werte für einige Größen, etwa aus einem Punkt oder einer früheren Lösung.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Belegung {
    werte: HashMap<GroesseId, f64>,
}

impl Belegung {
    /// Leere Belegung.
    #[must_use]
    pub fn neu() -> Self {
        Self::default()
    }

    /// Belegung mit den Werten eines Punkts.
    #[must_use]
    pub fn aus_punkt(punkt: &Punkt) -> Self {
        Self {
            werte: punkt.werte().iter().copied().collect(),
        }
    }

    /// Setzt oder ersetzt einen Wert.
    pub fn setze(&mut self, groesse: GroesseId, wert: f64) {
        self.werte.insert(groesse, wert);
    }

    /// Wert einer Größe.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.werte.get(&groesse).copied()
    }

    /// Alle Werte, ohne feste Reihenfolge.
    pub fn iter(&self) -> impl Iterator<Item = (GroesseId, f64)> + '_ {
        self.werte.iter().map(|(g, w)| (*g, *w))
    }
}

/// Fehler beim Rechnen am Ort.
#[derive(Debug, Clone, PartialEq)]
pub enum RechenFehler {
    /// Eine Größe des Ausschnitts hat keinen Wert (bekannt) oder keinen Startwert (gesucht).
    FehlenderWert {
        /// Name der Größe.
        name: String,
    },
    /// Ein Wert ist nicht endlich.
    NichtEndlich {
        /// Name der Größe.
        name: String,
    },
    /// Ein Wert ist null oder negativ; das Rechnen in `ln x` braucht positive Werte.
    NichtPositiv {
        /// Name der Größe.
        name: String,
        /// Der Wert.
        wert: f64,
    },
    /// Ein Block des Ausschnitts ist keine Gleichung.
    KeineGleichung {
        /// Name des Blocks.
        block: String,
    },
    /// Die Formeln eines Teils lassen sich am Startwert nicht auswerten.
    NichtAuswertbar {
        /// Namen der Blöcke des Teils.
        bloecke: Vec<String>,
    },
    /// Die Jacobi-Matrix eines Teils ist singulär.
    Singulaer {
        /// Namen der Blöcke des Teils.
        bloecke: Vec<String>,
    },
    /// Newton findet für einen Teil keine Lösung.
    KeineKonvergenz {
        /// Namen der Blöcke des Teils.
        bloecke: Vec<String>,
        /// Größter verbliebener skalierter Rest.
        rest: f64,
    },
    /// Eine innere Annahme ist verletzt (Fehler im Kern, nicht im Modell).
    Intern,
}

impl fmt::Display for RechenFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FehlenderWert { name } => write!(f, "Größe \"{name}\" hat keinen Wert"),
            Self::NichtEndlich { name } => write!(f, "Wert von \"{name}\" ist nicht endlich"),
            Self::NichtPositiv { name, wert } => write!(
                f,
                "Wert {wert} von \"{name}\" ist nicht positiv; vorerst rechnet der Kern nur mit positiven Werten"
            ),
            Self::KeineGleichung { block } => write!(f, "Block \"{block}\" ist keine Gleichung"),
            Self::NichtAuswertbar { bloecke } => write!(
                f,
                "Formeln nicht auswertbar am Startwert: {}",
                bloecke.join(", ")
            ),
            Self::Singulaer { bloecke } => {
                write!(f, "Jacobi-Matrix singulär in: {}", bloecke.join(", "))
            }
            Self::KeineKonvergenz { bloecke, rest } => write!(
                f,
                "keine Lösung gefunden (Rest {rest:.1e}) in: {}",
                bloecke.join(", ")
            ),
            Self::Intern => write!(f, "innerer Fehler beim Rechnen"),
        }
    }
}

impl Error for RechenFehler {}

/// Ein Befehl eines Programms in umgekehrter polnischer Notation.
#[derive(Debug, Clone, Copy)]
enum Befehl {
    Zahl(f64),
    Wert(usize),
    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Pot,
    Fkt(Funktion),
    Abs,
}

/// Eine übersetzte Formel über die dichte Belegung des Ausschnitts.
#[derive(Debug, Clone)]
struct Programm {
    befehle: Vec<Befehl>,
}

impl Programm {
    fn aus(ausdruck: &Ausdruck, index: &HashMap<GroesseId, usize>) -> Result<Self, RechenFehler> {
        let mut befehle = Vec::new();
        Self::schreibe(ausdruck, index, &mut befehle)?;
        Ok(Self { befehle })
    }

    /// Betragsprogramm: Summe der Beträge aller Summanden, Produkte der Beträge.
    /// Es misst die Größenordnung einer Seite auch dann, wenn ihr Wert null ist
    /// oder sich große Summanden fast aufheben.
    fn betrag(
        ausdruck: &Ausdruck,
        index: &HashMap<GroesseId, usize>,
    ) -> Result<Self, RechenFehler> {
        let mut befehle = Vec::new();
        Self::schreibe_betrag(ausdruck, index, &mut befehle)?;
        Ok(Self { befehle })
    }

    fn schreibe_betrag(
        ausdruck: &Ausdruck,
        index: &HashMap<GroesseId, usize>,
        ziel: &mut Vec<Befehl>,
    ) -> Result<(), RechenFehler> {
        let zwei = |a: &Ausdruck, b: &Ausdruck, befehl, ziel: &mut Vec<Befehl>| {
            Self::schreibe_betrag(a, index, ziel)?;
            Self::schreibe_betrag(b, index, ziel)?;
            ziel.push(befehl);
            Ok(())
        };
        match ausdruck {
            Ausdruck::Zahl(x) => ziel.push(Befehl::Zahl(x.abs())),
            Ausdruck::Groesse(_) | Ausdruck::Fkt(..) => {
                Self::schreibe(ausdruck, index, ziel)?;
                ziel.push(Befehl::Abs);
            }
            Ausdruck::Neg(a) => Self::schreibe_betrag(a, index, ziel)?,
            Ausdruck::Add(a, b) | Ausdruck::Sub(a, b) => zwei(a, b, Befehl::Add, ziel)?,
            Ausdruck::Mul(a, b) => zwei(a, b, Befehl::Mul, ziel)?,
            Ausdruck::Div(a, b) => zwei(a, b, Befehl::Div, ziel)?,
            Ausdruck::Pot(a, b) => {
                // Basis als Betrag, Exponent mit seinem Wert.
                Self::schreibe_betrag(a, index, ziel)?;
                Self::schreibe(b, index, ziel)?;
                ziel.push(Befehl::Pot);
            }
        }
        Ok(())
    }

    /// Rekursion über den Baum; seine Tiefe ist durch den Leser begrenzt.
    fn schreibe(
        ausdruck: &Ausdruck,
        index: &HashMap<GroesseId, usize>,
        ziel: &mut Vec<Befehl>,
    ) -> Result<(), RechenFehler> {
        let zwei = |a: &Ausdruck, b: &Ausdruck, befehl, ziel: &mut Vec<Befehl>| {
            Self::schreibe(a, index, ziel)?;
            Self::schreibe(b, index, ziel)?;
            ziel.push(befehl);
            Ok(())
        };
        match ausdruck {
            Ausdruck::Zahl(x) => ziel.push(Befehl::Zahl(*x)),
            Ausdruck::Groesse(g) => {
                ziel.push(Befehl::Wert(*index.get(g).ok_or(RechenFehler::Intern)?));
            }
            Ausdruck::Neg(a) => {
                Self::schreibe(a, index, ziel)?;
                ziel.push(Befehl::Neg);
            }
            Ausdruck::Add(a, b) => zwei(a, b, Befehl::Add, ziel)?,
            Ausdruck::Sub(a, b) => zwei(a, b, Befehl::Sub, ziel)?,
            Ausdruck::Mul(a, b) => zwei(a, b, Befehl::Mul, ziel)?,
            Ausdruck::Div(a, b) => zwei(a, b, Befehl::Div, ziel)?,
            Ausdruck::Pot(a, b) => zwei(a, b, Befehl::Pot, ziel)?,
            Ausdruck::Fkt(f, a) => {
                Self::schreibe(a, index, ziel)?;
                ziel.push(Befehl::Fkt(*f));
            }
        }
        Ok(())
    }

    /// Wert über die dichte Belegung; `stapel` wird wiederverwendet.
    fn wert(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<f64> {
        stapel.clear();
        for befehl in &self.befehle {
            let neu = match *befehl {
                Befehl::Zahl(x) => x,
                Befehl::Wert(i) => *werte.get(i)?,
                Befehl::Neg => -stapel.pop()?,
                Befehl::Abs => stapel.pop()?.abs(),
                Befehl::Fkt(f) => f.wert(stapel.pop()?),
                Befehl::Add | Befehl::Sub | Befehl::Mul | Befehl::Div | Befehl::Pot => {
                    let b = stapel.pop()?;
                    let a = stapel.pop()?;
                    match *befehl {
                        Befehl::Add => a + b,
                        Befehl::Sub => a - b,
                        Befehl::Mul => a * b,
                        Befehl::Div => a / b,
                        Befehl::Pot => a.powf(b),
                        Befehl::Zahl(_)
                        | Befehl::Wert(_)
                        | Befehl::Neg
                        | Befehl::Fkt(_)
                        | Befehl::Abs => {
                            return None;
                        }
                    }
                }
            };
            stapel.push(neu);
        }
        let ergebnis = stapel.pop()?;
        stapel.is_empty().then_some(ergebnis)
    }
}

/// Eine Gleichung des Ausschnitts, übersetzt.
#[derive(Debug, Clone)]
struct Zeile {
    links: Programm,
    rechts: Programm,
    /// Größenordnung der Seiten (Beträge der Summanden), siehe [`Programm::betrag`].
    betrag_links: Programm,
    betrag_rechts: Programm,
    /// Ableitungen von `links` und `rechts` nach jeder Größe der Zeile (dichter Index).
    ableitungen: Vec<(usize, Programm, Programm)>,
}

/// Form, in der eine Zeile an einer Belegung gerechnet wird.
#[derive(Debug, Clone, Copy)]
enum Form {
    /// Beide Seiten mit gleichem Vorzeichen: Rest `ln(links / rechts)`. Gut skaliert über
    /// viele Größenordnungen, für Produkte und Potenzen linear in `ln x`.
    Log { links: f64, rechts: f64 },
    /// Sonst: Rest `(links - rechts) / skala`, `skala` aus den Beträgen der Summanden
    /// beider Seiten. Sie sättigt nicht, wenn eine Seite null oder fast null ist.
    Skaliert { skala: f64 },
}

/// Rest einer Zeile an einer Belegung.
#[derive(Debug, Clone, Copy)]
struct Rest {
    wert: f64,
    form: Form,
    /// Zeilenskala am Punkt des Rests: `max(|links|, |rechts|, Beträge der Summanden)`.
    /// Sie wird innerhalb eines Newton-Schritts festgehalten, siehe [`Zeile::fester_rest`].
    skala: f64,
    /// `links - rechts` am Punkt des Rests.
    differenz: f64,
    /// Rundungsrauschen des Rests: unter diesem Betrag ist er nicht mehr sicher von null
    /// zu unterscheiden (etwa bei der Differenz großer Zahlen).
    rauschen: f64,
}

impl Zeile {
    fn rest(&self, werte: &[f64], stapel: &mut Vec<f64>) -> Option<Rest> {
        let l = self.links.wert(werte, stapel)?;
        let r = self.rechts.wert(werte, stapel)?;
        let bl = self.betrag_links.wert(werte, stapel)?;
        let br = self.betrag_rechts.wert(werte, stapel)?;
        let quotient = l / r;
        let groesste = bl.max(br).max(l.abs()).max(r.abs());
        let skala = if groesste > 0.0 { groesste } else { 1.0 };
        let differenz = l - r;
        let rest = if quotient > 0.0 && quotient.is_finite() {
            Rest {
                wert: quotient.ln(),
                form: Form::Log {
                    links: l,
                    rechts: r,
                },
                skala,
                differenz,
                rauschen: f64::EPSILON * (bl / l.abs() + br / r.abs()),
            }
        } else {
            Rest {
                wert: differenz / skala,
                form: Form::Skaliert { skala },
                skala,
                differenz,
                rauschen: f64::EPSILON * (bl + br) / skala,
            }
        };
        (rest.wert.is_finite() && rest.rauschen.is_finite()).then_some(rest)
    }

    /// `links - rechts` an einem neuen Punkt, geteilt durch die festgehaltene Skala `skala`
    /// eines früheren Punkts. Damit vergleicht die Schrittweitenregel alten und neuen Rest
    /// mit demselben Maß; eine mitwandernde Skala ließe richtige Schritte wie Stillstand
    /// aussehen, solange ein Summand dominiert.
    fn fester_rest(&self, werte: &[f64], skala: f64, stapel: &mut Vec<f64>) -> Option<f64> {
        let l = self.links.wert(werte, stapel)?;
        let r = self.rechts.wert(werte, stapel)?;
        let wert = (l - r) / skala;
        wert.is_finite().then_some(wert)
    }

    /// Ableitungen des Rests nach `ln x` jeder Größe, in der Form von `rest`.
    fn ln_ableitungen(
        &self,
        werte: &[f64],
        rest: &Rest,
        stapel: &mut Vec<f64>,
    ) -> Option<Vec<(usize, f64)>> {
        self.ableitungen
            .iter()
            .map(|(i, dl, dr)| {
                let x = *werte.get(*i)?;
                let dl = dl.wert(werte, stapel)?;
                let dr = dr.wert(werte, stapel)?;
                let d = match rest.form {
                    Form::Log { links, rechts } => x * (dl / links - dr / rechts),
                    Form::Skaliert { skala } => x * (dl - dr) / skala,
                };
                d.is_finite().then_some((*i, d))
            })
            .collect()
    }
}

/// Ein Ort: eine geprüfte Frage mit einem endlichen, positiven Wert für jede Größe ihres
/// Ausschnitts (bekannte Werte und Startwerte der Unbekannten).
#[derive(Debug, Clone)]
pub struct Ort<'f, 'm> {
    frage: &'f GepruefteFrage<'m>,
    groessen: Vec<GroesseId>,
    index: HashMap<GroesseId, usize>,
    werte: Vec<f64>,
}

impl<'f, 'm> Ort<'f, 'm> {
    /// Prüft die Belegung gegen den Ausschnitt der Frage.
    ///
    /// # Errors
    /// [`RechenFehler::FehlenderWert`], [`RechenFehler::NichtEndlich`] oder
    /// [`RechenFehler::NichtPositiv`] für die erste Größe ohne brauchbaren Wert.
    pub fn neu(frage: &'f GepruefteFrage<'m>, belegung: &Belegung) -> Result<Self, RechenFehler> {
        let modell = frage.modell();
        let groessen: Vec<GroesseId> = frage.groessen_im_ausschnitt().collect();
        let mut werte = Vec::with_capacity(groessen.len());
        for &g in &groessen {
            let name = || modell.name_oder_kennung(g);
            let wert = belegung
                .wert(g)
                .ok_or_else(|| RechenFehler::FehlenderWert { name: name() })?;
            if !wert.is_finite() {
                return Err(RechenFehler::NichtEndlich { name: name() });
            }
            if wert <= 0.0 {
                return Err(RechenFehler::NichtPositiv { name: name(), wert });
            }
            werte.push(wert);
        }
        let index = groessen.iter().enumerate().map(|(i, g)| (*g, i)).collect();
        Ok(Self {
            frage,
            groessen,
            index,
            werte,
        })
    }

    /// Die Frage dieses Orts.
    #[must_use]
    pub fn frage(&self) -> &'f GepruefteFrage<'m> {
        self.frage
    }

    /// Wert einer Größe des Ausschnitts.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.index
            .get(&groesse)
            .and_then(|i| self.werte.get(*i))
            .copied()
    }

    /// Alle Werte des Ausschnitts als Belegung, etwa als Startwerte einer weiteren Frage.
    #[must_use]
    pub fn belegung(&self) -> Belegung {
        Belegung {
            werte: self
                .groessen
                .iter()
                .copied()
                .zip(self.werte.iter().copied())
                .collect(),
        }
    }

    fn blocknamen(&self, teil: &Teil) -> Vec<String> {
        let modell = self.frage.modell();
        teil.bloecke()
            .map(|b| modell.blockname_oder_kennung(b))
            .collect()
    }

    fn zeile(&self, block: BlockId) -> Result<Zeile, RechenFehler> {
        let modell = self.frage.modell();
        let eintrag = modell.block(block).ok_or(RechenFehler::Intern)?;
        let Inhalt::Gleichung { links, rechts } = eintrag.inhalt() else {
            return Err(RechenFehler::KeineGleichung {
                block: eintrag.name().to_owned(),
            });
        };
        let ableitungen = eintrag
            .ports()
            .into_iter()
            .map(|g| {
                let i = *self.index.get(&g).ok_or(RechenFehler::Intern)?;
                Ok((
                    i,
                    Programm::aus(&links.ableitung(g), &self.index)?,
                    Programm::aus(&rechts.ableitung(g), &self.index)?,
                ))
            })
            .collect::<Result<Vec<_>, RechenFehler>>()?;
        Ok(Zeile {
            betrag_links: Programm::betrag(links, &self.index)?,
            betrag_rechts: Programm::betrag(rechts, &self.index)?,
            links: Programm::aus(links, &self.index)?,
            rechts: Programm::aus(rechts, &self.index)?,
            ableitungen,
        })
    }

    /// Löst alle Teile der Frage nacheinander und bestimmt die Exponenten.
    ///
    /// # Errors
    /// [`RechenFehler`], wenn ein Teil nicht auswertbar, singulär oder nicht lösbar ist.
    pub fn loese(mut self) -> Result<Loesung<'f, 'm>, RechenFehler> {
        let frage = self.frage;
        let mut zeilen: Vec<Vec<Zeile>> = Vec::with_capacity(frage.teile().len());
        for teil in frage.teile() {
            zeilen.push(
                teil.bloecke()
                    .map(|b| self.zeile(b))
                    .collect::<Result<_, _>>()?,
            );
        }
        let mut schritte = 0;
        for (teil, teil_zeilen) in frage.teile().iter().zip(&zeilen) {
            schritte += self.newton(teil, teil_zeilen)?;
        }
        let empfindlichkeit = self.exponenten(&zeilen)?;
        Ok(Loesung {
            ort: self,
            empfindlichkeit,
            schritte,
        })
    }

    fn reste(&self, zeilen: &[Zeile], stapel: &mut Vec<f64>) -> Option<Vec<Rest>> {
        zeilen.iter().map(|z| z.rest(&self.werte, stapel)).collect()
    }

    /// Jacobi-Matrix der Unbekannten eines Teils nach `ln x`; `spalte` ordnet dem dichten
    /// Index jeder Unbekannten ihre Spalte zu.
    fn jacobi_matrix(
        &self,
        zeilen: &[Zeile],
        reste: &[Rest],
        spalte: &HashMap<usize, usize>,
        stapel: &mut Vec<f64>,
    ) -> Option<Vec<Vec<f64>>> {
        let mut matrix = vec![vec![0.0; spalte.len()]; zeilen.len()];
        for ((zeile, rest), reihe) in zeilen.iter().zip(reste).zip(&mut matrix) {
            for (i, d) in zeile.ln_ableitungen(&self.werte, rest, stapel)? {
                if let Some(&j) = spalte.get(&i)
                    && let Some(platz) = reihe.get_mut(j)
                {
                    *platz = d;
                }
            }
        }
        Some(matrix)
    }

    /// Newton in `ln x` für einen Teil. Gibt die Zahl der Schritte zurück.
    fn newton(&mut self, teil: &Teil, zeilen: &[Zeile]) -> Result<usize, RechenFehler> {
        let unbekannt: Vec<usize> = teil
            .groessen()
            .map(|g| self.index.get(&g).copied().ok_or(RechenFehler::Intern))
            .collect::<Result<_, _>>()?;
        let spalte: HashMap<usize, usize> =
            unbekannt.iter().enumerate().map(|(j, i)| (*i, j)).collect();
        let mut stapel = Vec::new();
        let mut reste =
            self.reste(zeilen, &mut stapel)
                .ok_or_else(|| RechenFehler::NichtAuswertbar {
                    bloecke: self.blocknamen(teil),
                })?;
        for schritt in 0..HOECHSTE_SCHRITTE {
            let groesster = groesster_betrag(reste.iter().map(|r| r.wert));
            if geloest(&reste) {
                return Ok(schritt);
            }
            let matrix = self
                .jacobi_matrix(zeilen, &reste, &spalte, &mut stapel)
                .ok_or_else(|| RechenFehler::NichtAuswertbar {
                    bloecke: self.blocknamen(teil),
                })?;
            let rechts: Vec<f64> = reste.iter().map(|r| -r.wert).collect();
            let mut delta =
                loese_linear(matrix, rechts).ok_or_else(|| RechenFehler::Singulaer {
                    bloecke: self.blocknamen(teil),
                })?;
            let laenge = groesster_betrag(delta.iter().copied());
            // Anteil des vollen Newton-Schritts, der nach dem Begrenzen bleibt. Er geht in
            // die geforderte Abnahme ein, sonst scheitert ein begrenzter Schritt weit weg
            // von der Lösung an einer zu strengen Bedingung.
            let anteil = if laenge > HOECHSTER_SCHRITT {
                HOECHSTER_SCHRITT / laenge
            } else {
                1.0
            };
            if laenge > HOECHSTER_SCHRITT {
                for d in &mut delta {
                    *d *= HOECHSTER_SCHRITT / laenge;
                }
            }
            // Gedämpfter Schritt: halbieren, bis der Rest kleiner wird.
            let vorher: Vec<f64> = unbekannt
                .iter()
                .map(|&i| self.werte.get(i).copied().ok_or(RechenFehler::Intern))
                .collect::<Result<_, _>>()?;
            // Abstiegsprüfung mit den Zeilenskalen des alten Punkts.
            let skalen: Vec<f64> = reste.iter().map(|r| r.skala).collect();
            let alt: f64 = reste.iter().map(|r| (r.differenz / r.skala).powi(2)).sum();
            // Ist der Schritt begrenzt, wird zuerst der volle Newton-Schritt versucht: Bei
            // Potenzgesetzen ist er in `ln x` exakt, und ein Startwert viele Größenordnungen
            // daneben kostet sonst einen begrenzten Schritt je Faktor e^3.
            let voll = (anteil < 1.0).then(|| 1.0 / anteil);
            let halbierungen =
                std::iter::successors(Some(1.0_f64), |f| Some(f * 0.5)).take(HOECHSTE_HALBIERUNGEN);
            let mut angenommen = None;
            for faktor in voll.into_iter().chain(halbierungen) {
                for ((&i, &x0), &d) in unbekannt.iter().zip(&vorher).zip(&delta) {
                    *self.werte.get_mut(i).ok_or(RechenFehler::Intern)? = x0 * (faktor * d).exp();
                }
                let neu_fest: Option<f64> = zeilen
                    .iter()
                    .zip(&skalen)
                    .map(|(z, &skala)| {
                        z.fester_rest(&self.werte, skala, &mut stapel)
                            .map(|w| w * w)
                    })
                    .sum();
                // Voller Newton-Schritt: Armijo. Begrenzter Schritt weit weg von der Lösung:
                // kein Anstieg genügt, denn sein Fortschritt kann unter der Auflösung des
                // dominierenden Summanden liegen.
                let begrenzt = anteil < 1.0 && faktor <= 1.0;
                let abstieg = neu_fest.is_some_and(|neu| {
                    neu < alt * (1.0 - 1e-4 * faktor * anteil) || (begrenzt && neu <= alt)
                });
                if abstieg && let Some(neu) = self.reste(zeilen, &mut stapel) {
                    angenommen = Some(neu);
                    break;
                }
            }
            let Some(neu) = angenommen else {
                // Kein Abstieg mehr möglich: zurück zum letzten Stand.
                for (&i, &x0) in unbekannt.iter().zip(&vorher) {
                    *self.werte.get_mut(i).ok_or(RechenFehler::Intern)? = x0;
                }
                if im_rauschen(&reste) {
                    return Ok(schritt);
                }
                return Err(RechenFehler::KeineKonvergenz {
                    bloecke: self.blocknamen(teil),
                    rest: groesster,
                });
            };
            reste = neu;
        }
        let rest = groesster_betrag(reste.iter().map(|r| r.wert));
        if im_rauschen(&reste) {
            return Ok(HOECHSTE_SCHRITTE);
        }
        Err(RechenFehler::KeineKonvergenz {
            bloecke: self.blocknamen(teil),
            rest,
        })
    }

    /// Ableitungen jeder Zeile nach `ln x` am gelösten Ort, einmal für alle Ziele.
    #[expect(clippy::type_complexity, reason = "je Teil, je Zeile: dünne Reihe")]
    fn ln_jacobi(
        &self,
        zeilen: &[Vec<Zeile>],
    ) -> Result<Vec<Vec<Vec<(usize, f64)>>>, RechenFehler> {
        let mut stapel = Vec::new();
        let mut jacobi: Vec<Vec<Vec<(usize, f64)>>> = Vec::with_capacity(zeilen.len());
        for (teil, teil_zeilen) in self.frage.teile().iter().zip(zeilen) {
            let mut je_zeile = Vec::with_capacity(teil_zeilen.len());
            for zeile in teil_zeilen {
                let rest = zeile.rest(&self.werte, &mut stapel);
                let ableitungen = rest
                    .and_then(|r| zeile.ln_ableitungen(&self.werte, &r, &mut stapel))
                    .ok_or_else(|| RechenFehler::NichtAuswertbar {
                        bloecke: self.blocknamen(teil),
                    })?;
                je_zeile.push(ableitungen);
            }
            jacobi.push(je_zeile);
        }
        Ok(jacobi)
    }

    /// Exponenten je Ziel (gesuchte Größen und unbekannte Ports der Nachweise) über eine
    /// adjungierte Lösung rückwärts über die Teile.
    fn exponenten(&self, zeilen: &[Vec<Zeile>]) -> Result<Empfindlichkeit, RechenFehler> {
        let frage = self.frage;
        let jacobi = self.ln_jacobi(zeilen)?;
        // Teil jeder Unbekannten (dichter Index); `None` für bekannte Größen.
        let mut teil_von: Vec<Option<usize>> = vec![None; self.werte.len()];
        for (t, teil) in frage.teile().iter().enumerate() {
            for g in teil.groessen() {
                let i = *self.index.get(&g).ok_or(RechenFehler::Intern)?;
                *teil_von.get_mut(i).ok_or(RechenFehler::Intern)? = Some(t);
            }
        }
        let bekannt: HashSet<GroesseId> = frage.bekannt().iter().copied().collect();
        // Fortlaufende Nummer jeder Zeile über alle Teile; Zeilen je bekannter Größe.
        let mut erste_zeile = Vec::with_capacity(jacobi.len());
        let mut zeilenbloecke = Vec::new();
        let mut zeilen_von_bekannt: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
        // Zeilen mit einer bekannten Größe; nur dort braucht die Waage die Adjungierte.
        let mut mit_bekannten: Vec<bool> = Vec::new();
        for (teil, teil_jacobi) in frage.teile().iter().zip(&jacobi) {
            erste_zeile.push(zeilenbloecke.len());
            for (block, ableitungen) in teil.bloecke().zip(teil_jacobi) {
                let nummer = zeilenbloecke.len();
                zeilenbloecke.push(block);
                let mut hat_bekannte = false;
                for &(i, d) in ableitungen {
                    if teil_von.get(i).copied().flatten().is_none() {
                        zeilen_von_bekannt.entry(i).or_default().push((nummer, d));
                        hat_bekannte = true;
                    }
                }
                mit_bekannten.push(hat_bekannte);
            }
        }

        // Transponierte Matrix jedes Teils, einmal für alle Ziele.
        let mut teile = Vec::with_capacity(jacobi.len());
        for (teil, teil_jacobi) in frage.teile().iter().zip(&jacobi) {
            let spalten: Vec<usize> = teil
                .groessen()
                .map(|g| self.index.get(&g).copied().ok_or(RechenFehler::Intern))
                .collect::<Result<_, _>>()?;
            let mut matrix = vec![vec![0.0; teil_jacobi.len()]; spalten.len()];
            for (e, ableitungen) in teil_jacobi.iter().enumerate() {
                for &(i, d) in ableitungen {
                    if let Some(j) = spalten.iter().position(|&s| s == i)
                        && let Some(platz) = matrix.get_mut(j).and_then(|r| r.get_mut(e))
                    {
                        *platz = d;
                    }
                }
            }
            teile.push(AdjungierterTeil { spalten, matrix });
        }

        let mut rueckwaerts = Rueckwaerts {
            jacobi: &jacobi,
            teile: &teile,
            teil_von: &teil_von,
            erste_zeile: &erste_zeile,
            mit_bekannten: &mit_bekannten,
            rechts: vec![0.0; self.werte.len()],
            vorgemerkt: vec![false; teile.len()],
            beruehrt: Vec::new(),
        };
        let singulaer = |t: usize| RechenFehler::Singulaer {
            bloecke: frage
                .teile()
                .get(t)
                .map(|teil| self.blocknamen(teil))
                .unwrap_or_default(),
        };
        let mut ergebnis = HashMap::new();
        let mut adjungierte = HashMap::new();
        for &gesucht in frage.ziele() {
            let z = *self.index.get(&gesucht).ok_or(RechenFehler::Intern)?;
            let (gradient, lambda_je_zeile) = rueckwaerts.ziel(z, &singulaer)?;
            // Dünn: nur bekannte Größen, die über einen Block auf das Ziel wirken.
            let mut exponenten: Vec<(usize, f64)> = gradient.into_iter().collect();
            exponenten.sort_unstable_by_key(|(i, _)| *i);
            ergebnis.insert(gesucht, exponenten);
            adjungierte.insert(gesucht, lambda_je_zeile);
        }
        Ok(Empfindlichkeit {
            bekannt,
            exponenten: ergebnis,
            adjungierte,
            zeilenbloecke,
            zeilen_von_bekannt,
        })
    }
}

/// Ein Teil für die adjungierte Lösung: Spalten (dichter Index der Unbekannten) und
/// transponierte Jacobi-Matrix am gelösten Ort.
struct AdjungierterTeil {
    spalten: Vec<usize>,
    matrix: Vec<Vec<f64>>,
}

impl AdjungierterTeil {
    /// Löst `matrix * lambda = b`; ein einzelner Block ohne Elimination.
    fn loese(&self, b: Vec<f64>) -> Option<Vec<f64>> {
        if let ([reihe], [bi]) = (self.matrix.as_slice(), b.as_slice())
            && let [a] = reihe.as_slice()
        {
            let l = bi / a;
            return (*a != 0.0 && l.is_finite()).then(|| vec![l]);
        }
        loese_linear(self.matrix.clone(), b)
    }
}

/// Adjungierte Lösung rückwärts über die Teile, für ein Ziel nach dem anderen. Die dichten
/// Arbeitsfelder werden nach jedem Ziel nur an den berührten Stellen zurückgesetzt, der
/// Aufwand je Ziel ist daher die Größe seines Vorgängerbereichs.
struct Rueckwaerts<'a> {
    jacobi: &'a [Vec<Vec<(usize, f64)>>],
    teile: &'a [AdjungierterTeil],
    teil_von: &'a [Option<usize>],
    erste_zeile: &'a [usize],
    mit_bekannten: &'a [bool],
    rechts: Vec<f64>,
    vorgemerkt: Vec<bool>,
    beruehrt: Vec<usize>,
}

impl Rueckwaerts<'_> {
    /// Gradient von `ln z` nach `ln x` der bekannten Größen (dichter Index) und die
    /// Adjungierte je Zeilennummer, nur für Zeilen mit bekannten Größen.
    #[expect(clippy::type_complexity, reason = "zwei dünne Tabellen, nur im Modul")]
    fn ziel(
        &mut self,
        z: usize,
        singulaer: &dyn Fn(usize) -> RechenFehler,
    ) -> Result<(HashMap<usize, f64>, HashMap<usize, f64>), RechenFehler> {
        let mut gradient: HashMap<usize, f64> = HashMap::new();
        let mut lambda_je_zeile: HashMap<usize, f64> = HashMap::new();
        // Teile mit rechter Seite ungleich null, der späteste zuerst: Ein Teil erhält
        // Beiträge nur von späteren Teilen, die dann schon verarbeitet sind.
        let mut offen: BinaryHeap<usize> = BinaryHeap::new();
        let tz = hol_teil(self.teil_von, z)?;
        *self.rechts.get_mut(z).ok_or(RechenFehler::Intern)? = 1.0;
        self.beruehrt.push(z);
        *self.vorgemerkt.get_mut(tz).ok_or(RechenFehler::Intern)? = true;
        offen.push(tz);
        while let Some(t) = offen.pop() {
            let teil = self.teile.get(t).ok_or(RechenFehler::Intern)?;
            let teil_jacobi = self.jacobi.get(t).ok_or(RechenFehler::Intern)?;
            let b: Vec<f64> = teil
                .spalten
                .iter()
                .map(|&i| self.rechts.get(i).copied().ok_or(RechenFehler::Intern))
                .collect::<Result<_, _>>()?;
            if b.iter().all(|x| *x == 0.0) {
                continue;
            }
            let lambda = teil.loese(b).ok_or_else(|| singulaer(t))?;
            let erste = *self.erste_zeile.get(t).ok_or(RechenFehler::Intern)?;
            lambda_je_zeile.extend(
                lambda
                    .iter()
                    .enumerate()
                    .map(|(e, l)| (erste + e, *l))
                    .filter(|(nummer, _)| {
                        self.mit_bekannten.get(*nummer).copied().unwrap_or(false)
                    }),
            );
            for (l, ableitungen) in lambda.iter().zip(teil_jacobi) {
                for &(i, d) in ableitungen {
                    match self.teil_von.get(i).copied().flatten() {
                        Some(u) if u == t => {}
                        Some(u) => {
                            *self.rechts.get_mut(i).ok_or(RechenFehler::Intern)? -= l * d;
                            self.beruehrt.push(i);
                            let platz = self.vorgemerkt.get_mut(u).ok_or(RechenFehler::Intern)?;
                            if !*platz {
                                *platz = true;
                                offen.push(u);
                            }
                        }
                        None => *gradient.entry(i).or_insert(0.0) -= l * d,
                    }
                }
            }
        }
        for i in self.beruehrt.drain(..) {
            if let Some(x) = self.rechts.get_mut(i) {
                *x = 0.0;
            }
            if let Some(u) = self.teil_von.get(i).copied().flatten()
                && let Some(v) = self.vorgemerkt.get_mut(u)
            {
                *v = false;
            }
        }
        Ok((gradient, lambda_je_zeile))
    }
}

/// Teil einer Unbekannten.
fn hol_teil(teil_von: &[Option<usize>], i: usize) -> Result<usize, RechenFehler> {
    teil_von
        .get(i)
        .copied()
        .flatten()
        .ok_or(RechenFehler::Intern)
}

/// Exponenten und die Daten ihrer Zerlegung nach Blöcken.
#[derive(Debug, Clone)]
struct Empfindlichkeit {
    /// Bekannte Größen der Frage.
    bekannt: HashSet<GroesseId>,
    /// Je Ziel: Exponenten über die bekannten Größen, die strukturell auf es wirken, als
    /// (dichter Index, Exponent), aufsteigend nach Index. Alle übrigen haben 0.
    exponenten: HashMap<GroesseId, Vec<(usize, f64)>>,
    /// Je Ziel: Adjungierte je Zeilennummer, nur für Zeilen mit einer bekannten Größe;
    /// fehlende Zeilen haben den Wert 0.
    adjungierte: HashMap<GroesseId, HashMap<usize, f64>>,
    /// Block jeder Zeilennummer.
    zeilenbloecke: Vec<BlockId>,
    /// Je bekannter Größe (dichter Index): Zeilennummern und Ableitung des Rests nach `ln x`.
    zeilen_von_bekannt: HashMap<usize, Vec<(usize, f64)>>,
}

/// Die Lösung einer Frage am Ort: Werte aller Größen des Ausschnitts und die lokalen
/// Exponenten jeder gesuchten über jede bekannte Größe.
#[derive(Debug, Clone)]
pub struct Loesung<'f, 'm> {
    ort: Ort<'f, 'm>,
    empfindlichkeit: Empfindlichkeit,
    schritte: usize,
}

impl<'f, 'm> Loesung<'f, 'm> {
    /// Der gelöste Ort.
    #[must_use]
    pub fn ort(&self) -> &Ort<'f, 'm> {
        &self.ort
    }

    /// Wert einer Größe des Ausschnitts.
    #[must_use]
    pub fn wert(&self, groesse: GroesseId) -> Option<f64> {
        self.ort.wert(groesse)
    }

    /// Lokaler Exponent `d ln(gesucht) / d ln(bekannt)`.
    ///
    /// `gesucht` ist ein Ziel der Frage (eine gesuchte Größe oder ein unbekannter Port eines
    /// Nachweises, siehe [`GepruefteFrage::ziele`]). `None`, wenn `gesucht` kein Ziel oder
    /// `bekannt` nicht bekannt ist. Eine bekannte Größe außerhalb des Ausschnitts hat den
    /// Exponenten 0.
    #[must_use]
    pub fn exponent(&self, gesucht: GroesseId, bekannt: GroesseId) -> Option<f64> {
        let e = &self.empfindlichkeit;
        let liste = e.exponenten.get(&gesucht)?;
        if !e.bekannt.contains(&bekannt) {
            return None;
        }
        let wert = self
            .ort
            .index
            .get(&bekannt)
            .and_then(|i| liste.binary_search_by_key(i, |(j, _)| *j).ok())
            .and_then(|k| liste.get(k))
            .map_or(0.0, |(_, w)| *w);
        Some(wert)
    }

    /// Die bekannten Größen, die strukturell auf das Ziel wirken, mit ihrem Exponenten, in
    /// der Reihenfolge des Ausschnitts. `None`, wenn `ziel` kein Ziel der Frage ist.
    pub(crate) fn wirkungen(&self, ziel: GroesseId) -> Option<Vec<(GroesseId, f64)>> {
        self.empfindlichkeit
            .exponenten
            .get(&ziel)?
            .iter()
            .map(|&(i, w)| Some((*self.ort.groessen.get(i)?, w)))
            .collect()
    }

    /// Position einer Größe in der Reihenfolge des Ausschnitts.
    pub(crate) fn rang(&self, groesse: GroesseId) -> Option<usize> {
        self.ort.index.get(&groesse).copied()
    }

    /// Zerlegung des Exponenten von `gesucht` über `bekannt` nach den Blöcken des
    /// Ausschnitts, in denen `bekannt` steht: Beitrag von Block B ist
    /// `-(Adjungierte von gesucht, Zeile B) * d Rest_B / d ln(bekannt)`. Die Summe ist der
    /// Exponent. Das Produkt hängt nicht von der Skalierung der Zeile ab, weil die
    /// Adjungierte mit dem Kehrwert skaliert.
    ///
    /// Nur Blöcke, von denen `gesucht` abhängt. Reihenfolge wie im Ausschnitt. `None`, wenn
    /// `gesucht` kein Ziel ist; leer, wenn `bekannt` nicht im Ausschnitt vorkommt.
    pub(crate) fn zerlegung(
        &self,
        gesucht: GroesseId,
        bekannt: GroesseId,
    ) -> Option<Vec<(BlockId, f64)>> {
        let e = &self.empfindlichkeit;
        let lambda = e.adjungierte.get(&gesucht)?;
        let Some(zeilen) = self
            .ort
            .index
            .get(&bekannt)
            .and_then(|i| e.zeilen_von_bekannt.get(i))
        else {
            return Some(Vec::new());
        };
        zeilen
            .iter()
            .filter_map(|&(nummer, d)| Some((*lambda.get(&nummer)?, nummer, d)))
            .map(|(l, nummer, d)| Some((*e.zeilenbloecke.get(nummer)?, -l * d)))
            .collect()
    }

    /// Alle Werte des Ausschnitts als Belegung, etwa als Startwerte einer weiteren Frage.
    #[must_use]
    pub fn belegung(&self) -> Belegung {
        self.ort.belegung()
    }

    /// Summe der Newton-Schritte über alle Teile.
    #[must_use]
    pub fn schritte(&self) -> usize {
        self.schritte
    }
}

fn groesster_betrag(werte: impl Iterator<Item = f64>) -> f64 {
    werte.fold(0.0, |m, x| m.max(x.abs()))
}

/// Jede Zeile ist kleiner als die Toleranz oder liegt im Rundungsrauschen.
fn geloest(reste: &[Rest]) -> bool {
    reste
        .iter()
        .all(|r| r.wert.abs() < TOLERANZ.max(4.0 * r.rauschen))
}

/// Wie [`geloest`], mit mehr Spielraum, wenn kein Abstieg mehr möglich ist.
fn im_rauschen(reste: &[Rest]) -> bool {
    reste
        .iter()
        .all(|r| r.wert.abs() < (1e3 * TOLERANZ).max(64.0 * r.rauschen))
}

/// Löst `a x = b` durch Gauß-Elimination mit Spaltenpivot. `None` bei singulärer Matrix
/// oder unpassenden Maßen. Ohne Indexzugriff, der paniken kann.
fn loese_linear(mut a: Vec<Vec<f64>>, b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    if a.len() != n || a.iter().any(|r| r.len() != n) {
        return None;
    }
    // Erweiterte Matrix [a | b].
    for (reihe, bi) in a.iter_mut().zip(b) {
        reihe.push(bi);
    }
    let groesste = a
        .iter()
        .flat_map(|r| r.iter().take(n))
        .fold(0.0_f64, |m, x| m.max(x.abs()));
    if groesste == 0.0 {
        return None;
    }
    for k in 0..n {
        let rest = a.get_mut(k..)?;
        let (p, _) = rest
            .iter()
            .enumerate()
            .map(|(p, r)| (p, r.get(k).map_or(0.0, |x| x.abs())))
            .max_by(|x, y| x.1.total_cmp(&y.1))?;
        if p != 0 {
            let teil = rest.get_mut(..=p)?;
            if let Some((erste, uebrige)) = teil.split_first_mut()
                && let Some(letzte) = uebrige.last_mut()
            {
                std::mem::swap(erste, letzte);
            }
        }
        let (kopf, unten) = rest.split_first_mut()?;
        let pivot = *kopf.get(k)?;
        if pivot.abs() <= 1e-14 * groesste {
            return None;
        }
        for reihe in unten {
            let faktor = reihe.get(k)? / pivot;
            if faktor != 0.0 {
                for (x, y) in reihe.iter_mut().zip(kopf.iter()).skip(k) {
                    *x -= faktor * y;
                }
            }
        }
    }
    // Rückwärts einsetzen.
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let reihe = a.get(k)?;
        let summe: f64 = reihe
            .iter()
            .zip(&x)
            .skip(k + 1)
            .take(n - k - 1)
            .map(|(aij, xj)| aij * xj)
            .sum();
        let wert = (reihe.get(n)? - summe) / reihe.get(k)?;
        *x.get_mut(k)? = wert;
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauss_loest_mit_pivot() {
        let a = vec![
            vec![0.0, 2.0, 1.0],
            vec![-1.0, -1.0, 1.0],
            vec![2.0, 2.0, -1.0],
        ];
        let x = loese_linear(a.clone(), vec![3.0, -1.0, 3.0]).unwrap();
        for (reihe, b) in a.iter().zip([3.0, -1.0, 3.0]) {
            let ax: f64 = reihe.iter().zip(&x).map(|(p, q)| p * q).sum();
            assert!((ax - b).abs() < 1e-12);
        }
        assert!(loese_linear(vec![vec![1.0, 2.0], vec![2.0, 4.0]], vec![1.0, 2.0]).is_none());
        assert!(loese_linear(vec![vec![1.0]], vec![1.0, 2.0]).is_none());
    }
}
