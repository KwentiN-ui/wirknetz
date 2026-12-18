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
use crate::feld::{self, Blockart, Feldbedarf, Feldfreiheit, Feldrolle, Systemfehler, Teilnetz};
use crate::id::{AuswahlId, BlockId, GroesseId};
use crate::modell::{Block, Inhalt, Modell};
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
        /// Die Verläufe, deren höchste Ableitung keine Gleichung festlegt.
        felder: Vec<String>,
        /// Die Gleichungen, die stattdessen eine Größe ohne Ableitung festlegen.
        bloecke: Vec<String>,
        /// Die Größen, die diese Gleichungen ohne Ableitung festlegen.
        festgelegt: Vec<String>,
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
            "über {lauf} {} für alle Stellen: {} von {} haben keine eigene Gleichung",
            "over {lauf} {} for all positions: {} of {} have no equation of their own",
            if fehlen == 1 {
                t!("fehlt eine Gleichung", "an equation is missing").to_owned()
            } else {
                t!(
                    format!("fehlen {fehlen} Gleichungen"),
                    format!("{fehlen} equations are missing")
                )
            },
            fehlen,
            aufzaehlung(felder)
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
            Self::IndexHoeher {
                lauf,
                felder,
                bloecke,
                festgelegt,
            } => schreibe!(
                f,
                "über {lauf} gibt es keine eigene Gleichung für {0}: \"{1}\" legt {2} schon ohne Ableitung fest, deshalb wäre {0} erst durch Ableiten dieser Gleichung bestimmt (Index über 1). Schreibe die abgeleitete Gleichung selbst hin, sodass {0} darin vorkommt, und lasse \"{1}\" weg oder ersetze sie",
                "over {lauf} no equation of its own determines {0}: \"{1}\" already fixes {2} without a derivative, so {0} would only be determined by differentiating that equation (index above 1). Write the differentiated equation yourself so that {0} appears in it, and drop or replace \"{1}\"",
                aufzaehlung(felder),
                aufzaehlung(bloecke),
                aufzaehlung(festgelegt)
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
pub(super) fn ports<F>(
    modell: &Modell,
    id: BlockId,
    block: &Block,
    eigene: Vec<GroesseId>,
    fest: &F,
) -> Vec<GroesseId>
where
    F: Fn(AuswahlId) -> Option<usize>,
{
    let system = modell.feldsystem();
    match system.blockart(id) {
        Blockart::Gewoehnlich => eigene,
        Blockart::Feldblock(_) => Vec::new(),
        Blockart::Bezug(_) => {
            let mut menge: BTreeSet<GroesseId> = eigene
                .into_iter()
                .filter(|g| modell.feldrolle(*g).is_none())
                .collect();
            let bedarf = bedarf_von_fest(modell, Blockkennung::Modell(id), fest);
            menge.extend(system.freiheiten_von(&bedarf));
            menge.extend(system.skalare_von(&bedarf));
            let _ = block;
            menge.into_iter().collect()
        }
    }
}

/// Was ein Block an Verläufen liest oder bestimmt: Teilnetze mit ihren Stufen.
pub(crate) fn bedarf_von(modell: &Modell, block: Blockkennung) -> Feldbedarf {
    match block {
        Blockkennung::Modell(b) => modell.feldsystem().bedarf_von_block(b),
        Blockkennung::Zusatz(_) => Feldbedarf::default(),
    }
}

/// Wie [`bedarf_von`], bei festen Wahlen `fest` ohne die Stufen, die nur Fälle brauchen,
/// die diese Wahlen ausschließen.
pub(crate) fn bedarf_von_fest<F>(modell: &Modell, block: Blockkennung, fest: &F) -> Feldbedarf
where
    F: Fn(AuswahlId) -> Option<usize>,
{
    beschnitten(modell, &bedarf_von(modell, block), fest)
}

/// Der Bedarf ohne die Stufen, die nur über Fälle gebraucht werden, die die festen Wahlen
/// `fest` ausschließen: Ein Fallblock nennt dann nur die Verläufe seiner möglichen Fälle
/// (`I = Rechteck.I_1` bei `Form = Rechteck` braucht nicht die Stufe von `Kreis.I_1`).
pub(crate) fn beschnitten<F>(modell: &Modell, bedarf: &Feldbedarf, fest: &F) -> Feldbedarf
where
    F: Fn(AuswahlId) -> Option<usize>,
{
    let ports = |b: BlockId| -> Vec<GroesseId> {
        let Some(block) = modell.block(b) else {
            return Vec::new();
        };
        if let Inhalt::Faelle(faelle) = block.inhalt()
            && let Some(nummern) = faelle.moegliche(fest)
        {
            let (mut alle, nur) = faelle.groessen_der_faelle(&nummern);
            alle.extend(nur);
            return alle;
        }
        block.ports()
    };
    modell.feldsystem().beschnitten(bedarf, &ports)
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
/// durch die freien Werte und unbekannten Größen der Stufen ersetzt, die sie bestimmen.
/// Gibt die neuen Ziele (ohne Verläufe) und was die Frage an Verläufen braucht.
pub(super) fn ziele<F>(
    modell: &Modell,
    bekannt: &HashSet<GroesseId>,
    gesucht: &[GroesseId],
    fest: &F,
) -> Result<(Vec<GroesseId>, Feldbedarf), Box<Verlaufsfehler>>
where
    F: Fn(AuswahlId) -> Option<usize>,
{
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    if let Some(&g) = bekannt.iter().find(|g| modell.feldrolle(**g).is_some()) {
        return Err(Box::new(Verlaufsfehler::Bekannt { name: name(g) }));
    }
    let mut ziele = Vec::with_capacity(gesucht.len());
    let mut felder = Vec::new();
    for &g in gesucht {
        match modell.feldrolle(g) {
            None => ziele.push(g),
            Some(Feldrolle::Laufgroesse(_)) => {
                return Err(Box::new(Verlaufsfehler::LaufGesucht { name: name(g) }));
            }
            Some(Feldrolle::Feld(_)) => felder.push(g),
        }
    }
    let bedarf = beschnitten(
        modell,
        &modell.feldsystem().bedarf_von_feldern(felder),
        fest,
    );
    ziele.extend(bedarf_ziele(modell, bekannt, &bedarf));
    Ok((ziele, bedarf))
}

/// Die Ziele, die ein Bedarf an Verläufen mitbringt: die freien Werte und unbekannten
/// Größen seiner Stufen.
pub(super) fn bedarf_ziele(
    modell: &Modell,
    bekannt: &HashSet<GroesseId>,
    bedarf: &Feldbedarf,
) -> Vec<GroesseId> {
    let system = modell.feldsystem();
    let mut ziele = system.freiheiten_von(bedarf);
    ziele.extend(
        system
            .skalare_von(bedarf)
            .into_iter()
            .filter(|g| !bekannt.contains(g)),
    );
    ziele
}

/// Ob die freien Werte eines gebrauchten Teilnetzes auf mehrere Teile verteilt sind: Der
/// Löser rechnet ein Teilnetz in einem Plan, den ein Teil ganz festlegen muss.
pub(super) fn verteilt(modell: &Modell, bedarf: &Feldbedarf, teile: &[super::Teil]) -> bool {
    let system = modell.feldsystem();
    let mut teil_von: std::collections::HashMap<GroesseId, usize> =
        std::collections::HashMap::new();
    for (i, t) in teile.iter().enumerate() {
        for g in t.groessen() {
            teil_von.insert(g, i);
        }
    }
    bedarf.netze().any(|(netz, stufen)| {
        let mut teile_hier = system
            .freiheiten_in(netz, stufen)
            .into_iter()
            .filter_map(|f| teil_von.get(&f).copied());
        teile_hier
            .next()
            .is_some_and(|erster| teile_hier.any(|t| t != erster))
    })
}

/// Name der Laufgröße eines Teilnetzes für Meldungen.
fn laufname(modell: &Modell, netz: Teilnetz) -> String {
    modell
        .feldsystem()
        .netz(netz)
        .and_then(|s| modell.laeufe().lauf(s.lauf()))
        .map_or_else(
            || format!("{netz:?}"),
            |x| modell.name_oder_kennung(x.groesse()),
        )
}

/// Prüft die Feldblöcke der Teilnetze, die die Frage braucht, und je Laufgröße das
/// Teilnetz ohne Verlauf (Feldblöcke, die keinen Verlauf nennen).
pub(super) fn pruefe_systeme(
    modell: &Modell,
    bedarf: &Feldbedarf,
) -> Result<(), Box<Verlaufsfehler>> {
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    let namen = |gs: &[GroesseId]| gs.iter().map(|g| name(*g)).collect::<Vec<_>>();
    let system = modell.feldsystem();
    let mut netze: Vec<Teilnetz> = bedarf.netze().map(|(n, _)| n).collect();
    let leere: Vec<Teilnetz> = netze
        .iter()
        .filter_map(|n| system.netz(*n))
        .filter_map(|s| system.leeres_netz(s.lauf()))
        .collect();
    netze.extend(leere);
    netze.sort_unstable();
    netze.dedup();
    for n in netze {
        let lauf = laufname(modell, n);
        let Some(fehler) = system.netz(n).and_then(|s| s.fehler()) else {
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
            Systemfehler::IndexHoeher {
                felder,
                bloecke,
                festgelegt,
            } => Verlaufsfehler::IndexHoeher {
                lauf,
                felder: namen(felder),
                bloecke: bloecke
                    .iter()
                    .map(|b| modell.blockname_oder_kennung(*b))
                    .collect(),
                festgelegt: namen(festgelegt),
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

/// Der Block mit Randwert, den die Zuordnung einer unbekannten Zahl des Verlaufssystems
/// gegeben hat, falls es einer ist (`v0 = v(0)`, nicht `I = b*h^3/12`).
fn randwert_der_zahl<'m>(
    modell: &'m Modell,
    komponente: &Komponente,
    zu: Option<usize>,
) -> Option<(BlockId, &'m Block)> {
    let Blockkennung::Modell(b) = *komponente.bloecke.get(zu?)? else {
        return None;
    };
    let block = modell.block(b)?;
    feld::liest_stellen(block.inhalt()).then_some((b, block))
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
    let netz = freiheit.netz();
    let laufsystem = system.netz(netz)?;
    let komponente: &Komponente = &lage.komponente;
    let name = |g: GroesseId| modell.name_oder_kennung(g);
    let lauf = laufname(modell, netz);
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
        } else if laufsystem.skalare().contains(&g) {
            // Eine unbekannte Zahl des Verlaufssystems (`a` in `x'' = a`) braucht selbst eine
            // Bedingung. Hat die Zuordnung ihr einen Randwert zugeteilt (`v0 = v(0)`), ist
            // der gegeben und deckt sie ab; eine Gleichung für die Zahl allein
            // (`I = b*h^3/12`) deckt sie ohne Bedingung ab.
            if let Some((b, block)) = randwert_der_zahl(modell, komponente, zu) {
                offene_skalare.push(name(g));
                gegeben.push(Blockname::Modell(modell.blockname_oder_kennung(b)));
                genannt.extend(block.ports());
            } else if zu.is_none() {
                offene_skalare.push(name(g));
            }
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
    // Nur die Stufen, die die Frage braucht: die freien Werte des Teilnetzes in der Lage.
    let frei_hier: Vec<GroesseId> = komponente
        .groessen
        .iter()
        .copied()
        .filter(|g| laufsystem.freiheiten().contains(g))
        .collect();
    let felder_hier: HashSet<GroesseId> = frei_hier
        .iter()
        .filter_map(|g| system.freiheit(*g))
        .map(Feldfreiheit::feld)
        .collect();
    let mut ohne = Vec::new();
    let mut weitere = Vec::new();
    for &(feld, ordnung) in laufsystem.felder() {
        if ordnung == 0 || !felder_hier.contains(&feld) {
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
        braucht: frei_hier.len() + offene_skalare.len(),
        gegeben,
        ohne,
        weitere,
        groessen: offene_skalare,
    })
}
