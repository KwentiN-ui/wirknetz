//! Weitere Lösungen suchen: Nach einer Lösung sucht [`Loesung::weitere_loesungen`] je
//! nichtlinearem Teil von einem Raster aus nach anderen Lösungen des Teils.
//!
//! Die Aussage ist immer "mindestens": Was nicht gefunden wird, kann es trotzdem geben. Die
//! Suche geht Teil für Teil, nicht über alle Kombinationen; frühere Teile bleiben auf der
//! Lösung, die [`Ort::loese`] gefunden hat. Jede Nebenlösung wird bis zum Ende durchgerechnet,
//! damit die Werte der gesuchten Größen für sie vorliegen.

use super::{
    Blockkennung, Blockname, GroesseId, Loesung, Mass, Ort, RechenFehler, Segmentwahl, Seiten,
    Teil, Teilart, Zeile,
};
use crate::bestes::mehrstart::einheitsraster_dicht;

/// Höchstzahl der Nebenlösungen, die die Auskunft je Teil aufzählt.
pub const GRENZE_NEBENLOESUNGEN: usize = 8;
/// Zwei Ergebnisse eines Teils sind verschieden, wenn sie im Maß der Wertart in der größten
/// Komponente weiter auseinander liegen.
const GLEICH_ORT: f64 = 1e-4;
/// Wie weit das Raster einer Unbekannten ohne beidseitigen Bereich um die gefundene Lösung
/// reicht, in Dekaden.
const DEKADEN_OHNE_BEREICH: f64 = 3.0;

/// Wie viel die Suche kosten darf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suchgrenze {
    /// Höchstzahl der Lösungsläufe eines Teils insgesamt (Starts des Rasters und die Läufe, mit
    /// denen die Nebenlösungen zu Ende gerechnet werden).
    pub laeufe: usize,
}

impl Default for Suchgrenze {
    fn default() -> Self {
        Self { laeufe: 1024 }
    }
}

/// Ein Fall eines Fallblocks, mit Namen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fallnennung {
    /// Der Fallblock.
    pub block: Blockkennung,
    /// Sein Name.
    pub blockname: Blockname,
    /// Nummer des Falls, ab 0.
    pub fall: usize,
    /// Name des Falls.
    pub name: String,
}

/// Warum eine Nebenlösung nicht bis zum Ende durchgerechnet werden konnte.
#[derive(Debug, Clone, PartialEq)]
pub enum Unvollstaendig {
    /// Ein späterer Teil hat von dieser Nebenlösung aus keine Lösung (oder sie ist umgeklappt).
    Fehler(RechenFehler),
    /// Ein späterer Teil rechnet Verläufe; sie werden von Nebenlösungen aus nicht verfolgt.
    VerlaufDanach,
    /// Die Suche wurde abgebrochen, bevor sie zu Ende gerechnet war.
    Abgebrochen,
}

/// Eine weitere Lösung eines Teils.
#[derive(Debug, Clone, PartialEq)]
pub struct Nebenloesung {
    /// Die Unbekannten des Teils mit ihren Werten.
    pub belegung: Vec<(GroesseId, f64)>,
    /// Die gesuchten Größen der Frage mit ihren Werten bei dieser Nebenlösung (bei einer
    /// unvollständigen nur die, die sich rechnen ließen).
    pub gesucht: Vec<(GroesseId, f64)>,
    /// Fälle, die hier anders gelten als bei der Lösung.
    pub faelle: Vec<Fallnennung>,
    /// Segmente von Kennlinien, die hier anders gelten.
    pub segmente: Vec<Segmentwahl>,
    /// `Ok`, wenn alle späteren Teile von hier aus gelöst werden konnten.
    pub vollstaendig: Result<(), Unvollstaendig>,
}

/// Die Nebenlösungen eines Teils.
#[derive(Debug, Clone, PartialEq)]
pub struct TeilNebenloesungen {
    /// Nummer des Teils in [`crate::GepruefteFrage::teile`].
    pub teil: usize,
    /// Die Unbekannten des Teils.
    pub unbekannte: Vec<GroesseId>,
    /// Die Nebenlösungen, höchstens [`GRENZE_NEBENLOESUNGEN`], in der Reihenfolge ihres
    /// Fundes.
    pub nebenloesungen: Vec<Nebenloesung>,
    /// Es gab mehr, als aufgezählt sind.
    pub mehr: bool,
}

/// Was die Suche nach weiteren Lösungen ergab. Sie sagt nie "eindeutig": Ein leeres Ergebnis
/// heißt nur, dass nichts gefunden wurde.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Auskunft {
    /// Die Teile mit Nebenlösungen, in der Reihenfolge des Lösens.
    pub teile: Vec<TeilNebenloesungen>,
    /// Unbekannte ohne beidseitigen Bereich in den abgesuchten Teilen: Das Raster reichte nur
    /// ±3 Dekaden um die gefundene Lösung.
    pub ohne_bereich: Vec<GroesseId>,
    /// Unbekannte der Teile mit Verläufen; sie wurden nicht abgesucht.
    pub nicht_abgesucht: Vec<GroesseId>,
    /// Zahl der Lösungsläufe, die die Suche brauchte.
    pub laeufe: usize,
    /// Die Obergrenze [`Suchgrenze::laeufe`] war erreicht; es kann mehr geben.
    pub begrenzt: bool,
    /// Die Suche wurde abgebrochen; es kann mehr geben.
    pub abgebrochen: bool,
}

/// Was an einem Stand in den Zeilen eines Teils gilt: je Zeile der aktive Fall oder das
/// Segment der Kennlinie.
fn wahl_der_zeilen(zeilen: &[Zeile], werte: &[f64], stapel: &mut Vec<f64>) -> Vec<Option<usize>> {
    zeilen
        .iter()
        .map(|z| match z {
            Zeile::Gleichung(_) => None,
            Zeile::Faelle(_) => z.fall(werte, stapel),
            Zeile::Kennlinie(k) => k.segment(werte),
        })
        .collect()
}

impl Ort<'_, '_> {
    /// Ob alle Zeilen des Teils in seinen Unbekannten affin sind: keine Ableitung nach einer
    /// Unbekannten des Teils hängt noch von einer ab. Fallblöcke und Kennlinien nie.
    fn teil_affin(zeilen: &[Zeile], unbekannt: &[usize]) -> bool {
        use super::Befehl;
        let frei = |p: &super::Programm| {
            !p.befehle
                .iter()
                .any(|b| matches!(b, Befehl::Wert(i) if unbekannt.contains(i)))
        };
        zeilen.iter().all(|z| match z {
            Zeile::Gleichung(g) => g
                .ableitungen
                .iter()
                .filter(|(i, ..)| unbekannt.contains(i))
                .all(|(_, _, dl, dr)| frei(dl) && frei(dr)),
            Zeile::Faelle(_) | Zeile::Kennlinie(_) => false,
        })
    }

    /// Der Name des Falls `fall` des Fallblocks `block`.
    fn fallname(&self, block: Blockkennung, fall: usize) -> String {
        match self.frage.seiten(block) {
            Some(Seiten::Faelle(f)) => f
                .fall(fall)
                .map_or_else(|| format!("{}", fall + 1), |f| f.name().to_owned()),
            _ => format!("{}", fall + 1),
        }
    }
}

/// Ein Fund des Rasters, bevor er zu Ende gerechnet wird.
struct Fund {
    werte: Vec<f64>,
    wahl: Vec<Option<usize>>,
}

impl Loesung<'_, '_> {
    /// Sucht weitere Lösungen: je Teil, der nichtlinear ist (oder einen Fallblock, eine
    /// Kennlinie oder eine Skizze enthält), von einem Raster in den Wertebereichen seiner
    /// Unbekannten aus, im Maß der Wertart, bis zu [`GRENZE_NEBENLOESUNGEN`] verschiedene
    /// Ergebnisse je Teil. Unbekannte ohne beidseitigen Bereich werden nur ±3 Dekaden um die
    /// gefundene Lösung abgesucht und stehen in [`Auskunft::ohne_bereich`]. Teile mit
    /// Verläufen werden nicht abgesucht ([`Auskunft::nicht_abgesucht`]).
    ///
    /// Das kostet bis zu [`Suchgrenze::laeufe`] Lösungsläufe und gehört nicht in jede
    /// Antwort. `abbruch` wird vor jedem Lauf gefragt; `true` beendet die Suche mit dem, was
    /// bis dahin gefunden ist.
    ///
    /// # Errors
    /// [`RechenFehler`], wenn die Zeilen der Frage sich nicht übersetzen lassen (nach einer
    /// gelungenen Lösung nicht zu erwarten).
    #[expect(
        clippy::too_many_lines,
        reason = "ein Durchgang: Raster, Unterscheidung, Zuendrechnen je Teil"
    )]
    pub fn weitere_loesungen(
        &self,
        grenze: Suchgrenze,
        abbruch: &mut dyn FnMut() -> bool,
    ) -> Result<Auskunft, RechenFehler> {
        let frage = self.ort.frage;
        let mut ort = self.ort.clone();
        let rechnung = self.ort.feld.clone();
        let zeilen = ort.zeilen_der_teile(rechnung.as_ref())?;
        let mit_feld = |nr: usize| rechnung.as_ref().is_some_and(|r| r.hat_teil(nr));
        let letzter_feldteil = (0..frage.teile().len()).rfind(|&nr| mit_feld(nr));
        let mut auskunft = Auskunft::default();
        let mut stapel = Vec::new();
        // Eine Skizze bleibt auf dem gezeichneten Ast ([`Ort::lage_treu`]): Ein gespiegeltes
        // oder umgeklapptes Ergebnis ist keine weitere Lösung, die man wählen möchte.
        let lage = self.ort.lage_zeichen();
        'teile: for (nr, teil) in frage.teile().iter().enumerate() {
            if mit_feld(nr) {
                auskunft.nicht_abgesucht.extend(teil.groessen());
                continue;
            }
            let Some(zeilen_teil) = zeilen.get(nr) else {
                return Err(RechenFehler::intern());
            };
            let unbekannt: Vec<usize> = teil
                .groessen()
                .map(|g| ort.index.get(&g).copied().ok_or(RechenFehler::intern()))
                .collect::<Result<_, _>>()?;
            let ast = teil
                .groessen()
                .any(|g| frage.groesse(g).is_some_and(crate::Groesse::ist_ast_treu));
            if !ast && Ort::teil_affin(zeilen_teil, &unbekannt) {
                continue;
            }
            // Die Grenze zählt je Teil (Raster und Zuendrechnen seiner Funde).
            let teil_beginn = auskunft.laeufe;
            let (achsen, ohne_bereich) = ort.achsen(teil, &unbekannt)?;
            for g in ohne_bereich {
                if !auskunft.ohne_bereich.contains(&g) {
                    auskunft.ohne_bereich.push(g);
                }
            }
            let haupt: Vec<f64> = unbekannt
                .iter()
                .map(|&i| ort.werte.get(i).copied().ok_or(RechenFehler::intern()))
                .collect::<Result<_, _>>()?;
            let haupt_wahl = wahl_der_zeilen(zeilen_teil, &ort.werte, &mut stapel);
            let setze = |ort: &mut Ort<'_, '_>, werte: &[f64]| {
                for (&i, &w) in unbekannt.iter().zip(werte) {
                    if let Some(x) = ort.werte.get_mut(i) {
                        *x = w;
                    }
                }
            };
            // Das Raster.
            let mut funde: Vec<Fund> = Vec::new();
            let mut mehr = false;
            for punkt in einheitsraster_dicht(achsen.len()) {
                if abbruch() {
                    auskunft.abgebrochen = true;
                    break;
                }
                if auskunft.laeufe - teil_beginn >= grenze.laeufe {
                    auskunft.begrenzt = true;
                    break;
                }
                auskunft.laeufe += 1;
                let Some(start) = achsen
                    .iter()
                    .zip(&punkt)
                    .map(|(achse, &t)| achse.x(t))
                    .collect::<Option<Vec<f64>>>()
                else {
                    continue;
                };
                setze(&mut ort, &start);
                if ort
                    .newton_art(teil, &Teilart::Gewoehnlich(zeilen_teil))
                    .is_err()
                {
                    continue;
                }
                let werte: Vec<f64> = unbekannt
                    .iter()
                    .map(|&i| ort.werte.get(i).copied().ok_or(RechenFehler::intern()))
                    .collect::<Result<_, _>>()?;
                if !ort.lage_treu(&lage) {
                    continue;
                }
                let wahl = wahl_der_zeilen(zeilen_teil, &ort.werte, &mut stapel);
                let verschieden = |a: &[f64], a_wahl: &[Option<usize>]| {
                    a_wahl != wahl.as_slice()
                        || a.iter().zip(&werte).zip(&achsen).any(|((x, y), achse)| {
                            (achse.mass.u(*x) - achse.mass.u(*y)).abs() > GLEICH_ORT
                        })
                };
                if !verschieden(&haupt, &haupt_wahl)
                    || funde.iter().any(|f| !verschieden(&f.werte, &f.wahl))
                {
                    continue;
                }
                if funde.len() >= GRENZE_NEBENLOESUNGEN {
                    mehr = true;
                    break;
                }
                funde.push(Fund { werte, wahl });
            }
            setze(&mut ort, &haupt);
            if funde.is_empty() {
                if auskunft.abgebrochen {
                    break 'teile;
                }
                continue;
            }
            // Jede Nebenlösung zu Ende rechnen.
            let mut neben = Vec::with_capacity(funde.len());
            for fund in &funde {
                let mut o = ort.clone();
                setze(&mut o, &fund.werte);
                let vollstaendig = if auskunft.abgebrochen {
                    Err(Unvollstaendig::Abgebrochen)
                } else if letzter_feldteil.is_some_and(|l| l > nr) {
                    Err(Unvollstaendig::VerlaufDanach)
                } else {
                    let mut ergebnis = Ok(());
                    for (nr2, teil2) in frage.teile().iter().enumerate().skip(nr + 1) {
                        let Some(zeilen2) = zeilen.get(nr2) else {
                            return Err(RechenFehler::intern());
                        };
                        auskunft.laeufe += 1;
                        if let Err(f) = o.loese_teil(teil2, &Teilart::Gewoehnlich(zeilen2)) {
                            ergebnis = Err(Unvollstaendig::Fehler(f));
                            break;
                        }
                    }
                    ergebnis.and_then(|()| o.pruefe_werkzeuge().map_err(Unvollstaendig::Fehler))
                };
                let gesucht = frage
                    .gesucht()
                    .iter()
                    .filter_map(|&g| o.wert(g).map(|w| (g, w)))
                    .collect();
                let mut faelle = Vec::new();
                let mut segmente = Vec::new();
                for ((block, zeile), (neu, alt)) in teil
                    .bloecke()
                    .zip(zeilen_teil)
                    .zip(fund.wahl.iter().zip(&haupt_wahl))
                {
                    let (Some(neu), true) = (*neu, neu != alt) else {
                        continue;
                    };
                    match zeile {
                        Zeile::Faelle(_) => faelle.push(Fallnennung {
                            block,
                            blockname: frage.blockname(block),
                            fall: neu,
                            name: ort.fallname(block, neu),
                        }),
                        Zeile::Kennlinie(_) => segmente.push(Segmentwahl {
                            block,
                            segment: neu,
                        }),
                        Zeile::Gleichung(_) => {}
                    }
                }
                neben.push(Nebenloesung {
                    belegung: teil.groessen().zip(fund.werte.iter().copied()).collect(),
                    gesucht,
                    faelle,
                    segmente,
                    vollstaendig,
                });
            }
            auskunft.teile.push(TeilNebenloesungen {
                teil: nr,
                unbekannte: teil.groessen().collect(),
                nebenloesungen: neben,
                mehr,
            });
            if auskunft.abgebrochen {
                break 'teile;
            }
        }
        // Weitere Teile nach einem Abbruch oder der Obergrenze werden nicht mehr abgesucht.
        Ok(auskunft)
    }
}

/// Wie eine Unbekannte abgesucht wird.
#[derive(Debug, Clone, Copy)]
struct Achse {
    mass: Mass,
    art: Achsenart,
}

#[derive(Debug, Clone, Copy)]
enum Achsenart {
    /// Beide Grenzen endlich (in `u`): gleichmäßig im Maß.
    Geschlossen { u0: f64, u1: f64 },
    /// Positive Größe von 0 bis `hoch`: die eine Hälfte der Punkte gleichmäßig in `x`, die
    /// andere gleichmäßig in `ln x` von `tief` bis `hoch`.
    VonNull { hoch: f64, tief: f64 },
    /// Eine Seite offen: Streuung um die Lösung `u0` in `u` (logarithmisch ±3 Dekaden, mit
    /// Vorzeichen als Faktor wie bei den weiteren Anläufen), Punkte außerhalb der Grenzen
    /// entfallen.
    Offen { u0: f64, unten: f64, oben: f64 },
}

impl Achse {
    /// Der Wert der Unbekannten zum Rasterpunkt `t` in `(0, 1)`; `None`, wenn er außerhalb
    /// der Grenzen läge.
    fn x(&self, t: f64) -> Option<f64> {
        let mass = self.mass;
        match self.art {
            Achsenart::Geschlossen { u0, u1 } => Some(mass.x(u0 + t * (u1 - u0))),
            Achsenart::VonNull { hoch, tief } => Some(if t < 0.5 {
                hoch * 2.0 * t
            } else {
                let t = 2.0 * t - 1.0;
                (tief.ln() + t * (hoch.ln() - tief.ln())).exp()
            }),
            Achsenart::Offen { u0, unten, oben } => {
                let s = (2.0 * t - 1.0) * DEKADEN_OHNE_BEREICH * std::f64::consts::LN_10;
                let schritt = match mass {
                    Mass::Log => s,
                    Mass::Linear { .. } => s.signum() * s.abs().exp_m1(),
                };
                let u = u0 + schritt;
                (u >= unten && u <= oben).then(|| mass.x(u))
            }
        }
    }
}

impl Ort<'_, '_> {
    /// Das Raster eines Teils: je Unbekannte, wie sie abgesucht wird. Die zweite Liste nennt
    /// die Unbekannten, denen in `x` eine Grenze fehlt (`0..`, `..50`, kein Bereich); das
    /// Raster reicht dort nur ±3 Dekaden um die Lösung. Ein Bereich `0..10` ist beidseitig.
    fn achsen(
        &self,
        teil: &Teil,
        unbekannt: &[usize],
    ) -> Result<(Vec<Achse>, Vec<GroesseId>), RechenFehler> {
        let mut achsen = Vec::with_capacity(unbekannt.len());
        let mut ohne = Vec::new();
        for (g, &i) in teil.groessen().zip(unbekannt) {
            let mass = *self.masse.get(i).ok_or(RechenFehler::intern())?;
            let x = *self.werte.get(i).ok_or(RechenFehler::intern())?;
            let grenzen = self.grenzen.get(i).copied().ok_or(RechenFehler::intern())?;
            let (unten, oben) = grenzen.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
            let art = if unten.is_finite() && oben.is_finite() {
                Achsenart::Geschlossen {
                    u0: unten,
                    u1: oben,
                }
            } else if mass == Mass::Log && oben.is_finite() && unten == f64::NEG_INFINITY {
                let hoch = mass.x(oben);
                let tief = (x * 1e-3).min(hoch * 1e-3);
                Achsenart::VonNull { hoch, tief }
            } else {
                ohne.push(g);
                Achsenart::Offen {
                    u0: mass.u(x),
                    unten,
                    oben,
                }
            };
            achsen.push(Achse { mass, art });
        }
        Ok((achsen, ohne))
    }
}
