//! Verläufe in der Strukturanalyse (Konzept 3.4).
//!
//! Feldblöcke gehen nicht in den Graphen ein: Sie bestimmen die Verläufe ihrer
//! Laufgröße bis auf deren freie Werte ([`crate::feld::Feldfreiheit`]). Die freien Werte
//! stehen als Kennungen hinter den Größen des Modells im Graphen; jeder Block mit Bezug
//! auf die Laufgröße hängt von ihnen und von allen gewöhnlichen Größen der Feldblöcke und
//! Grenzen ab. So zählt die vorhandene Zuordnung (Dulmage-Mendelsohn) die Bedingungen mit,
//! und ein Verlauf mit unbekannter Größe darin (Knicklast) braucht eine Bedingung mehr.

use std::collections::{BTreeSet, HashSet};
use std::fmt;

use super::{Komponente, Unterbestimmt};
use crate::feld::{self, Blockart, Feldfreiheit, Feldrolle, Systemfehler};
use crate::id::{BlockId, GroesseId, LaufId};
use crate::modell::{Block, Modell};
use crate::zusatz::{Blockkennung, Blockname};

/// Was an Verläufen einer Frage nicht stimmt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verlaufsfehler {
    /// Ein Verlauf oder eine Laufgröße steht unter `known`: Bekannt sind nur Zahlen.
    Bekannt {
        /// Der Name.
        name: String,
    },
    /// Eine Laufgröße steht unter `find`; gesucht werden Verläufe über ihr.
    LaufGesucht {
        /// Der Name.
        name: String,
    },
    /// Verläufe ohne eigene Gleichung für alle Stellen.
    FelderOhneGleichung {
        /// Die Laufgröße.
        lauf: String,
        /// Die Verläufe, von denen `fehlen` keine Gleichung haben.
        felder: Vec<String>,
        /// Wie viele Gleichungen fehlen.
        fehlen: usize,
    },
    /// Mehr Gleichungen für alle Stellen als Verläufe.
    ZuVieleGleichungen {
        /// Die Laufgröße.
        lauf: String,
        /// Blöcke ohne eigenen Verlauf.
        bloecke: Vec<String>,
    },
    /// Die Gleichungen legen die höchsten Ableitungen nicht fest (Index über 1).
    IndexHoeher {
        /// Die Laufgröße.
        lauf: String,
        /// Die betroffenen Verläufe.
        felder: Vec<String>,
    },
    /// `jump` an einem Verlauf ohne Ableitung.
    SprungOhneZustand {
        /// Die Laufgröße.
        lauf: String,
        /// Der Verlauf.
        feld: String,
        /// Der Block.
        block: String,
    },
    /// Zu wenig Bedingungen für den Verlauf.
    Unbestimmt {
        /// Die Laufgröße.
        lauf: String,
        /// Wie viele Bedingungen der Verlauf braucht (Zustände und Sprünge, dazu eine je
        /// unbekannter Größe, die nur über ihn bestimmt wird).
        braucht: usize,
        /// Die Bedingungen, die es gibt.
        gegeben: Vec<Blockname>,
        /// Verläufe mit Ableitung, die keine Bedingung nennt.
        ohne: Vec<String>,
        /// Verläufe mit Ableitung, die schon eine Bedingung nennt.
        weitere: Vec<String>,
        /// Unbekannte Größen in den Gleichungen des Verlaufs, die eine Bedingung mehr
        /// brauchen (etwa die Knicklast).
        groessen: Vec<String>,
    },
}

/// Namen als `a, b und c`.
fn aufzaehlung(namen: &[String]) -> String {
    match namen {
        [] => String::new(),
        [einer] => einer.clone(),
        [vorne @ .., letzter] => {
            let und = t!("und", "and");
            format!("{} {und} {letzter}", vorne.join(", "))
        }
    }
}

/// Verläufe ohne Gleichung für alle Stellen: alle Kandidaten und wie viele fehlen, dazu
/// dass ein Start- oder Randwert keine solche Gleichung ist.
fn schreibe_ohne_gleichung(
    f: &mut fmt::Formatter<'_>,
    lauf: &str,
    felder: &[String],
    fehlen: usize,
) -> fmt::Result {
    if felder.len() <= fehlen {
        schreibe!(
            f,
            "über {lauf} fehlt eine Gleichung für alle Stellen für {}",
            "over {lauf} an equation for all positions is missing for {}",
            aufzaehlung(felder)
        )?;
    } else {
        schreibe!(
            f,
            "über {lauf} {} für alle Stellen: {} Verläufe ({}), aber nur {} Gleichungen über {lauf}",
            "over {lauf} {} for all positions: {} fields ({}), but only {} equations over {lauf}",
            if fehlen == 1 {
                t!("fehlt eine Gleichung", "an equation is missing").to_owned()
            } else {
                t!(
                    format!("fehlen {fehlen} Gleichungen"),
                    format!("{fehlen} equations are missing")
                )
            },
            felder.len(),
            aufzaehlung(felder),
            felder.len() - fehlen
        )?;
    }
    schreibe!(
        f,
        ". Ein Start- oder Randwert wie {}(0) = … gilt nur an einer Stelle und ersetzt keine Gleichung für alle Stellen",
        ". A start or boundary value such as {}(0) = … holds at one point only and does not replace an equation for all positions",
        felder.first().map_or("x", String::as_str)
    )
}

impl fmt::Display for Verlaufsfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bekannt { name } => schreibe!(
                f,
                "\"{name}\" ist ein Verlauf oder eine Laufgröße und kann nicht bekannt sein; bekannt sind Zahlen wie {name}(0) über einen Block",
                "\"{name}\" is a field or domain and cannot be known; known are numbers such as {name}(0) through a block"
            ),
            Self::LaufGesucht { name } => schreibe!(
                f,
                "\"{name}\" ist eine Laufgröße; gesucht werden Verläufe über ihr",
                "\"{name}\" is a domain; look for the fields over it"
            ),
            Self::FelderOhneGleichung {
                lauf,
                felder,
                fehlen,
            } => schreibe_ohne_gleichung(f, lauf, felder, *fehlen),
            Self::ZuVieleGleichungen { lauf, bloecke } => schreibe!(
                f,
                "über {lauf} gibt es mehr Gleichungen für alle Stellen als Verläufe: {} zu viel",
                "over {lauf} there are more equations for all positions than fields: {} too many",
                aufzaehlung(bloecke)
            ),
            Self::IndexHoeher { lauf, felder } => schreibe!(
                f,
                "über {lauf} legen die Gleichungen {} nur über eine Bindung fest, die man ableiten müsste (Index über 1); schreibe die Ableitung als eigene Gleichung",
                "over {lauf} the equations fix {} only through a constraint that would have to be differentiated (index above 1); write the derivative as an equation of its own",
                aufzaehlung(felder)
            ),
            Self::SprungOhneZustand { lauf, feld, block } => schreibe!(
                f,
                "Block \"{block}\": {feld} über {lauf} hat keine Ableitung und kann nicht springen",
                "block \"{block}\": {feld} over {lauf} has no derivative and cannot jump"
            ),
            Self::Unbestimmt {
                lauf,
                braucht,
                gegeben,
                ohne,
                weitere,
                groessen,
            } => {
                let namen: Vec<String> = gegeben.iter().map(ToString::to_string).collect();
                let n = gegeben.len();
                schreibe!(
                    f,
                    "der Verlauf über {lauf} braucht {braucht} Bedingungen, gegeben sind {n}",
                    "the field over {lauf} needs {braucht} conditions, {n} are given"
                )?;
                if !namen.is_empty() {
                    write!(f, " ({})", namen.join(", "))?;
                }
                write!(f, ". ")?;
                match (ohne.is_empty(), weitere.is_empty()) {
                    (false, false) => schreibe!(
                        f,
                        "Es fehlt eine Bedingung an {} oder eine weitere an {}",
                        "A condition on {} or another one on {} is missing",
                        aufzaehlung(ohne),
                        aufzaehlung(weitere)
                    )?,
                    (false, true) => schreibe!(
                        f,
                        "Es fehlt eine Bedingung an {}",
                        "A condition on {} is missing",
                        aufzaehlung(ohne)
                    )?,
                    (true, false) => schreibe!(
                        f,
                        "Es fehlt eine weitere Bedingung an {}",
                        "Another condition on {} is missing",
                        aufzaehlung(weitere)
                    )?,
                    (true, true) => {}
                }
                if !groessen.is_empty() {
                    schreibe!(
                        f,
                        "; {} steht nur in den Gleichungen des Verlaufs und braucht eine eigene Bedingung",
                        "; {} appears only in the equations of the field and needs a condition of its own",
                        aufzaehlung(groessen)
                    )?;
                }
                Ok(())
            }
        }
    }
}

/// Die Größen eines Blocks im Strukturgraphen. Feldblöcke haben keine; ein Block mit
/// Bezug hat statt seiner Verläufe deren freie Werte und die gewöhnlichen Größen ihrer
/// Feldblöcke und Grenzen.
pub(super) fn ports(
    modell: &Modell,
    id: BlockId,
    block: &Block,
    eigene: Vec<GroesseId>,
) -> Vec<GroesseId> {
    let system = modell.feldsystem();
    match system.blockart(id) {
        Blockart::Gewoehnlich => eigene,
        Blockart::Feldblock(_) => Vec::new(),
        Blockart::Bezug(laeufe) => {
            let mut menge: BTreeSet<GroesseId> = eigene
                .into_iter()
                .filter(|g| modell.feldrolle(*g).is_none())
                .collect();
            for l in laeufe {
                if let Some(s) = system.system(l) {
                    menge.extend(s.freiheiten());
                    menge.extend(s.skalare());
                }
            }
            let _ = block;
            menge.into_iter().collect()
        }
    }
}

/// Die Laufgrößen, deren Verläufe ein Block liest oder bestimmt.
pub(crate) fn laeufe_von(modell: &Modell, block: Blockkennung) -> Vec<LaufId> {
    match block {
        Blockkennung::Modell(b) => match modell.feldsystem().blockart(b) {
            Blockart::Gewoehnlich => Vec::new(),
            Blockart::Feldblock(l) => vec![l],
            Blockart::Bezug(ls) => ls,
        },
        Blockkennung::Zusatz(_) => Vec::new(),
    }
}

/// Der Name eines freien Werts für Meldungen: `w`, `der(w)`, `jump(V)`.
pub(crate) fn freiheitsname(modell: &Modell, id: GroesseId) -> Option<String> {
    let freiheit = modell.feldsystem().freiheit(id)?;
    let feld = modell.name(freiheit.feld()).unwrap_or_default();
    Some(match freiheit {
        Feldfreiheit::Zustand { ableitung: 0, .. } => feld.to_owned(),
        Feldfreiheit::Zustand { ableitung: 1, .. } => format!("der({feld})"),
        Feldfreiheit::Zustand { ableitung, .. } => format!("der({feld}, {ableitung})"),
        Feldfreiheit::Sprung { .. } => format!("jump({feld})"),
    })
}

/// Prüft die Frage auf Verläufe: Bekannte dürfen keine sein; gesuchte Verläufe werden
/// durch die freien Werte und unbekannten Größen ihrer Laufgröße ersetzt. Gibt die neuen
/// Ziele (ohne Verläufe) und die Laufgrößen, die die Frage braucht.
pub(super) fn ziele(
    modell: &Modell,
    bekannt: &HashSet<GroesseId>,
    gesucht: &[GroesseId],
) -> Result<(Vec<GroesseId>, Vec<LaufId>), Box<Verlaufsfehler>> {
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    if let Some(&g) = bekannt.iter().find(|g| modell.feldrolle(**g).is_some()) {
        return Err(Box::new(Verlaufsfehler::Bekannt { name: name(g) }));
    }
    let mut ziele = Vec::with_capacity(gesucht.len());
    let mut laeufe = Vec::new();
    for &g in gesucht {
        match modell.feldrolle(g) {
            None => ziele.push(g),
            Some(Feldrolle::Laufgroesse(_)) => {
                return Err(Box::new(Verlaufsfehler::LaufGesucht { name: name(g) }));
            }
            Some(Feldrolle::Feld(l)) => {
                if !laeufe.contains(&l) {
                    laeufe.push(l);
                }
            }
        }
    }
    for &l in &laeufe {
        ziele.extend(lauf_ziele(modell, bekannt, l));
    }
    Ok((ziele, laeufe))
}

/// Die Ziele, die ein Verlauf mitbringt: seine freien Werte und unbekannten Größen.
pub(super) fn lauf_ziele(
    modell: &Modell,
    bekannt: &HashSet<GroesseId>,
    lauf: LaufId,
) -> Vec<GroesseId> {
    modell
        .feldsystem()
        .system(lauf)
        .map(|s| {
            s.freiheiten()
                .iter()
                .chain(s.skalare().iter().filter(|g| !bekannt.contains(g)))
                .copied()
                .collect()
        })
        .unwrap_or_default()
}

/// Prüft die Feldblöcke der Laufgrößen, die die Frage braucht.
pub(super) fn pruefe_systeme(
    modell: &Modell,
    laeufe: &[LaufId],
) -> Result<(), Box<Verlaufsfehler>> {
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    let namen = |gs: &[GroesseId]| gs.iter().map(|g| name(*g)).collect::<Vec<_>>();
    for &l in laeufe {
        let lauf = modell
            .laeufe()
            .lauf(l)
            .map_or_else(|| format!("{l:?}"), |x| name(x.groesse()));
        let Some(fehler) = modell.feldsystem().system(l).and_then(|s| s.fehler()) else {
            continue;
        };
        return Err(Box::new(match fehler {
            Systemfehler::FelderOhneGleichung { felder, fehlen } => {
                Verlaufsfehler::FelderOhneGleichung {
                    lauf,
                    felder: namen(felder),
                    fehlen: *fehlen,
                }
            }
            Systemfehler::ZuVieleGleichungen { bloecke } => Verlaufsfehler::ZuVieleGleichungen {
                lauf,
                bloecke: bloecke
                    .iter()
                    .map(|b| modell.blockname_oder_kennung(*b))
                    .collect(),
            },
            Systemfehler::IndexHoeher { felder } => Verlaufsfehler::IndexHoeher {
                lauf,
                felder: namen(felder),
            },
            Systemfehler::SprungOhneZustand { feld, block } => Verlaufsfehler::SprungOhneZustand {
                lauf,
                feld: name(*feld),
                block: modell.blockname_oder_kennung(*block),
            },
        }));
    }
    Ok(())
}

/// Aus einer unterbestimmten Lage die Auskunft über die Bedingungen eines Verlaufs, wenn
/// freie Werte unbestimmt sind; sonst `None`.
pub(super) fn unbestimmt(
    modell: &Modell,
    gesucht: &[GroesseId],
    frei: &[GroesseId],
    lage: &Unterbestimmt,
) -> Option<Verlaufsfehler> {
    let system = modell.feldsystem();
    let freiheit = gesucht
        .iter()
        .chain(frei)
        .find_map(|g| system.freiheit(*g))?;
    let l = freiheit.lauf();
    let laufsystem = system.system(l)?;
    let komponente: &Komponente = &lage.komponente;
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    let lauf = modell
        .laeufe()
        .lauf(l)
        .map_or_else(|| format!("{l:?}"), |x| name(x.groesse()));
    // Gegeben: die Blöcke, die freien Werten dieser Laufgröße zugeordnet sind.
    let mut gegeben = Vec::new();
    let mut genannt: HashSet<GroesseId> = HashSet::new();
    let mut offene_skalare = Vec::new();
    // Zahlen ohne Gleichung: ein Kennwertblock (`f = max(abs(w))`), den die Zuordnung einem
    // freien Wert gegeben hat, legt in Worten eher diese Zahl fest als eine Bedingung.
    let mut ohne_gleichung: HashSet<GroesseId> = komponente
        .groessen
        .iter()
        .enumerate()
        .filter(|&(v, g)| {
            !laufsystem.freiheiten().contains(g)
                && lage.groesse_zu.get(v).copied().flatten().is_none()
        })
        .map(|(_, &g)| g)
        .collect();
    for (v, &g) in komponente.groessen.iter().enumerate() {
        let ist_freiheit = laufsystem.freiheiten().contains(&g);
        let zu = lage.groesse_zu.get(v).copied().flatten();
        if ist_freiheit {
            if let Some(Blockkennung::Modell(b)) =
                zu.and_then(|e| komponente.bloecke.get(e)).copied()
                && let Some(block) = modell.block(b)
            {
                let definiert = (!feld::liest_stellen(block.inhalt()))
                    .then(|| {
                        block
                            .ports()
                            .into_iter()
                            .find(|p| ohne_gleichung.contains(p))
                    })
                    .flatten();
                if let Some(s) = definiert {
                    ohne_gleichung.remove(&s);
                } else {
                    gegeben.push(Blockname::Modell(modell.blockname_oder_kennung(b)));
                }
                genannt.extend(block.ports());
            }
        } else if zu.is_none() && laufsystem.skalare().contains(&g) {
            offene_skalare.push(name(g));
        }
    }
    // Auch Bedingungen, die einer anderen Größe zugeordnet sind, nennen Verläufe.
    for b in &komponente.bloecke {
        if let Blockkennung::Modell(b) = b
            && laufsystem.bezuege().contains(b)
            && let Some(block) = modell.block(*b)
        {
            genannt.extend(block.ports());
        }
    }
    let mut ohne = Vec::new();
    let mut weitere = Vec::new();
    for &(feld, ordnung) in laufsystem.felder() {
        if ordnung == 0 {
            continue;
        }
        if genannt.contains(&feld) {
            weitere.push(name(feld));
        } else {
            ohne.push(name(feld));
        }
    }
    Some(Verlaufsfehler::Unbestimmt {
        lauf,
        braucht: laufsystem.braucht() + offene_skalare.len(),
        gegeben,
        ohne,
        weitere,
        groessen: offene_skalare,
    })
}
