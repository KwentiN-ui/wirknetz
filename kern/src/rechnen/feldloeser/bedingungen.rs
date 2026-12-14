//! Prüft Bedingungen an einer Stelle gegen die Gleichungen (vor dem Lösen).
//!
//! An einer Stelle hängen die Zustände (`x`, `der(x)`, …), die höchsten Ableitungen und
//! die algebraischen Verläufe über die Feldblöcke zusammen. Feldblöcke und die Bedingungen
//! an dieser Stelle müssen dort je einen eigenen Wert festlegen (bipartites Matching über
//! die Plätze, die jede Formel liest). Geht das nicht, legen manche Bedingungen dieselben
//! Werte doppelt fest: `x(0)` und `der(x, 2)(0)` für `m der(x, 2) + c x = 0` bestimmen
//! beide nur `x(0)`, `der(x)(0)` bleibt offen. Das diskrete System der Kollokation ist dann
//! trotzdem lösbar (die Stufen am Knoten erfüllen die Gleichung nicht genau), liefert aber
//! eine beliebige Zahl; deshalb meldet der Löser es vorher. Die Prüfung ist strukturell:
//! Sie hängt nicht von Werten ab und meldet nichts, was andere Werte lösen könnten.

use std::collections::HashSet;

use super::{Feldinfo, Feldrechnung, Feldteil, Kennzahl, Laufplan, Platz};
use crate::ausdruck::Ausdruck;
use crate::feld::{DoppelteBedingungen, Randstelle, Verlaufsgrund};
use crate::rechnen::{Ort, RechenFehler};

/// Eine Bedingung an einer Stelle: Zeile im Teil, gelesene Plätze.
type Bedingungszeile = (usize, Vec<usize>);

/// Größtes Matching zwischen Zeilen und Spalten (Kuhn). Je Zeile die Spalte oder `None`.
fn zuordnen(zeilen: &[Vec<usize>], spalten: usize) -> (Vec<Option<usize>>, Vec<Option<usize>>) {
    fn erweitere(
        z: usize,
        zeilen: &[Vec<usize>],
        besucht: &mut [bool],
        spalte_zu: &mut [Option<usize>],
        zeile_zu: &mut [Option<usize>],
    ) -> bool {
        for &s in zeilen.get(z).map_or(&[][..], Vec::as_slice) {
            let Some(b) = besucht.get_mut(s) else {
                continue;
            };
            if *b {
                continue;
            }
            *b = true;
            let frei = match spalte_zu.get(s).copied().flatten() {
                None => true,
                Some(andere) => erweitere(andere, zeilen, besucht, spalte_zu, zeile_zu),
            };
            if frei {
                if let Some(p) = spalte_zu.get_mut(s) {
                    *p = Some(z);
                }
                if let Some(p) = zeile_zu.get_mut(z) {
                    *p = Some(s);
                }
                return true;
            }
        }
        false
    }
    let mut zeile_zu = vec![None; zeilen.len()];
    let mut spalte_zu = vec![None; spalten];
    for z in 0..zeilen.len() {
        let mut besucht = vec![false; spalten];
        erweitere(z, zeilen, &mut besucht, &mut spalte_zu, &mut zeile_zu);
    }
    (zeile_zu, spalte_zu)
}

/// Eine Stelle, wie sie dasteht (Zahl, Zahl mit Einheit, Größe).
fn stelle_text(a: &Ausdruck, modell: &crate::Modell) -> Option<String> {
    match a {
        Ausdruck::Zahl(z) => Some(format!("{z}")),
        Ausdruck::ZahlMitEinheit { zahl, einheit, .. } => Some(format!("{zahl}[{einheit}]")),
        Ausdruck::Umgerechnet { innen, .. } => stelle_text(innen, modell),
        Ausdruck::Groesse(g) => modell.groesse(*g).map(|g| g.name().to_owned()),
        _ => None,
    }
}

impl Laufplan {
    /// Verlauf und Ableitung eines Platzes am Punkt (ohne die Laufgröße, ab 0).
    fn platz_feld(&self, spalte: usize) -> Option<(crate::id::GroesseId, u8)> {
        let ny = self.ny();
        let nf = self.nf();
        self.felder.iter().find_map(|(&g, info)| match *info {
            Feldinfo::Zustand {
                erster,
                ordnung,
                oben,
            } => {
                if spalte >= erster && spalte < erster + usize::from(ordnung) && spalte < ny {
                    u8::try_from(spalte - erster).ok().map(|m| (g, m))
                } else if spalte == ny + oben {
                    Some((g, ordnung))
                } else {
                    None
                }
            }
            Feldinfo::Alg(a) => (spalte == ny + nf + a).then_some((g, 0)),
        })
    }
}

/// Plätze am Punkt (ab 0, ohne Laufgröße), die eine Formel liest; `None`, wenn sie eine
/// Kennzahl liest oder (mit `unbekannt`) eine Unbekannte des Teils.
fn gelesen(
    ableitungen: &[(Platz, crate::rechnen::Programm)],
    unbekannt: Option<&HashSet<usize>>,
) -> Option<Vec<usize>> {
    let mut plaetze = Vec::new();
    for (platz, _) in ableitungen {
        match *platz {
            Platz::Punkt(0) => {}
            Platz::Punkt(o) => plaetze.push(o - 1),
            Platz::Skalar(i) if unbekannt.is_none_or(|u| !u.contains(&i)) => {}
            Platz::Skalar(_) | Platz::Kennzahl(_) => return None,
        }
    }
    plaetze.sort_unstable();
    plaetze.dedup();
    Some(plaetze)
}

/// Was die Zuordnung an einer Stelle ergeben hat.
#[derive(Clone, Copy)]
struct Lage<'a> {
    plan: &'a Laufplan,
    stelle: usize,
    /// Zahl der Feldblöcke (die ersten Zeilen).
    nb: usize,
    zeilen: &'a [Vec<usize>],
    doppelt: &'a [bool],
    ueberbestimmt: &'a [bool],
    offen: &'a [bool],
}

impl Ort<'_, '_> {
    /// Prüft einen Teil, dessen Bedingungen alle an einer Stelle stehen (siehe Modul).
    /// `unbekannt`: dichte Indizes der Unbekannten des Teils.
    pub(super) fn pruefe_bedingungen(
        &self,
        rechnung: &Feldrechnung,
        teil: &Feldteil,
        unbekannt: &HashSet<usize>,
    ) -> Result<(), RechenFehler> {
        match self.doppelte_bedingungen(rechnung, teil, unbekannt) {
            Some(grund) => Err(RechenFehler::Verlauf(grund)),
            None => Ok(()),
        }
    }

    /// Die erste Stelle, an der Bedingungen dieselben Werte doppelt festlegen.
    fn doppelte_bedingungen(
        &self,
        rechnung: &Feldrechnung,
        teil: &Feldteil,
        unbekannt: &HashSet<usize>,
    ) -> Option<Verlaufsgrund> {
        // Stellenwerte: Plan, Stelle, gelesene Plätze.
        let kenn: Vec<Option<(usize, usize, Vec<usize>)>> = teil
            .kennzahlen
            .iter()
            .map(|k| match k {
                Kennzahl::Stelle {
                    plan,
                    formel,
                    stelle,
                } => gelesen(&formel.ableitungen, Some(unbekannt)).map(|p| (*plan, *stelle, p)),
                _ => None,
            })
            .collect();
        // Bedingungen, die nur Stellenwerte an einer Stelle und bekannte Größen lesen, je
        // Plan und Stelle.
        let mut gruppen: Vec<((usize, usize), Vec<Bedingungszeile>)> = Vec::new();
        'zeilen: for (i, z) in teil.zeilen.iter().enumerate() {
            if !z.bedingung {
                continue;
            }
            let mut ziel = None;
            let mut plaetze = Vec::new();
            for (platz, _) in &z.formel.ableitungen {
                match *platz {
                    Platz::Kennzahl(k) => match kenn.get(k).and_then(Option::as_ref) {
                        Some((p, s, liest)) if ziel.is_none_or(|z| z == (*p, *s)) => {
                            ziel = Some((*p, *s));
                            plaetze.extend(liest);
                        }
                        _ => continue 'zeilen,
                    },
                    Platz::Skalar(i) if !unbekannt.contains(&i) => {}
                    _ => continue 'zeilen,
                }
            }
            let Some(ziel) = ziel else {
                continue;
            };
            plaetze.sort_unstable();
            plaetze.dedup();
            match gruppen.iter_mut().find(|(g, _)| *g == ziel) {
                Some((_, liste)) => liste.push((i, plaetze)),
                None => gruppen.push((ziel, vec![(i, plaetze)])),
            }
        }
        gruppen
            .iter()
            .find_map(|((nr, stelle), bed)| self.doppelt_an(rechnung, teil, *nr, *stelle, bed))
    }

    /// Prüft die Bedingungen `bed` (Zeile im Teil, gelesene Plätze) an einer Stelle eines
    /// Plans zusammen mit seinen Feldblöcken.
    fn doppelt_an(
        &self,
        rechnung: &Feldrechnung,
        teil: &Feldteil,
        nr: usize,
        stelle: usize,
        bed: &[Bedingungszeile],
    ) -> Option<Verlaufsgrund> {
        let plan = rechnung.plaene.get(nr)?;
        let ny = plan.ny();
        if ny == 0 || plan.spruenge.iter().any(|s| s.stelle == stelle) {
            return None;
        }
        // Zeilen: Feldblöcke (alle Formeln ihrer Fälle), dann die Bedingungen.
        let mut zeilen = Vec::with_capacity(plan.bloecke.len() + bed.len());
        for (_, bf) in &plan.bloecke {
            let mut plaetze = Vec::new();
            for f in bf.formeln() {
                plaetze.extend(gelesen(&f.ableitungen, None)?);
            }
            plaetze.sort_unstable();
            plaetze.dedup();
            zeilen.push(plaetze);
        }
        let nb = zeilen.len();
        let spalten = plan.breite() - 1;
        // Die Feldblöcke allein müssen sich zuordnen lassen, sonst prüft hier nichts.
        let (nur_bloecke, _) = zuordnen(&zeilen, spalten);
        if nur_bloecke.iter().any(Option::is_none) {
            return None;
        }
        zeilen.extend(bed.iter().map(|(_, p)| p.clone()));
        let (zeile_zu, spalte_zu) = zuordnen(&zeilen, spalten);
        if zeile_zu.iter().all(Option::is_some) {
            return None;
        }
        // Offen (nur wenn hier so viele Bedingungen stehen wie Zustände): von freien
        // Spalten über Zeilen, die sie lesen, zu deren Spalten.
        let mut offen = vec![false; spalten];
        if bed.len() == ny {
            let mut stapel: Vec<usize> = (0..spalten)
                .filter(|&s| spalte_zu.get(s).copied().flatten().is_none())
                .collect();
            while let Some(s) = stapel.pop() {
                if std::mem::replace(offen.get_mut(s)?, true) {
                    continue;
                }
                for (z, liest) in zeilen.iter().enumerate() {
                    if liest.contains(&s)
                        && let Some(t) = zeile_zu.get(z).copied().flatten()
                        && !offen.get(t).copied().unwrap_or(true)
                    {
                        stapel.push(t);
                    }
                }
            }
        }
        // Doppelt: von freien Zeilen über ihre Spalten zu den Zeilen, denen diese gehören.
        let mut doppelt = vec![false; zeilen.len()];
        let mut ueberbestimmt = vec![false; spalten];
        let mut stapel: Vec<usize> = (0..zeilen.len())
            .filter(|&z| zeile_zu.get(z).copied().flatten().is_none())
            .collect();
        while let Some(z) = stapel.pop() {
            if std::mem::replace(doppelt.get_mut(z)?, true) {
                continue;
            }
            for &s in zeilen.get(z)? {
                *ueberbestimmt.get_mut(s)? = true;
                if let Some(w) = spalte_zu.get(s).copied().flatten()
                    && !doppelt.get(w).copied().unwrap_or(true)
                {
                    stapel.push(w);
                }
            }
        }
        let lage = Lage {
            plan,
            stelle,
            nb,
            zeilen: &zeilen,
            doppelt: &doppelt,
            ueberbestimmt: &ueberbestimmt,
            offen: &offen,
        };
        Some(self.beschreibe(&lage, teil, bed))
    }

    /// Die Meldung zu einer Stelle mit doppelten Bedingungen.
    fn beschreibe(
        &self,
        lage: &Lage<'_>,
        teil: &Feldteil,
        bed: &[Bedingungszeile],
    ) -> Verlaufsgrund {
        let Lage {
            plan,
            stelle,
            nb,
            zeilen,
            doppelt,
            ueberbestimmt,
            offen,
        } = *lage;
        let ny = plan.ny();
        let modell = self.frage.modell();
        let ort = plan
            .stellen
            .get(stelle)
            .and_then(|a| stelle_text(a, modell));
        let wert = |s: usize| -> Option<String> {
            let (g, m) = plan.platz_feld(s)?;
            let name = modell.groesse(g)?.name();
            let bei = ort.clone().unwrap_or_else(|| "…".to_owned());
            Some(match m {
                0 => format!("{name}({bei})"),
                1 => format!("der({name})({bei})"),
                m => format!("der({name}, {m})({bei})"),
            })
        };
        let bedingungen: Vec<String> = bed
            .iter()
            .enumerate()
            .filter(|(k, _)| doppelt.get(nb + k).copied().unwrap_or(false))
            .filter_map(|(_, (i, _))| teil.zeilen.get(*i))
            .map(|z| self.frage.blockname(z.block).to_string())
            .collect();
        // Werte über den Zuständen, die eine doppelte Bedingung selbst liest.
        let mut abgeleitet = Vec::new();
        for (i, liest) in zeilen.iter().enumerate().skip(nb) {
            if doppelt.get(i).copied().unwrap_or(false) {
                for &s in liest {
                    if s >= ny
                        && ueberbestimmt.get(s).copied().unwrap_or(false)
                        && let Some(w) = wert(s)
                        && !abgeleitet.contains(&w)
                    {
                        abgeleitet.push(w);
                    }
                }
            }
        }
        let ueber: Vec<String> = if abgeleitet.is_empty() {
            Vec::new()
        } else {
            plan.bloecke
                .iter()
                .enumerate()
                .filter(|(i, _)| doppelt.get(*i).copied().unwrap_or(false))
                .map(|(_, (b, _))| modell.blockname_oder_kennung(*b))
                .collect()
        };
        let offen: Vec<String> = (0..ny)
            .filter(|&s| offen.get(s).copied().unwrap_or(false))
            .filter_map(wert)
            .collect();
        let stelle = match stelle {
            0 => Randstelle::Anfang,
            1 => Randstelle::Ende,
            _ => Randstelle::Innen(ort.unwrap_or_default()),
        };
        Verlaufsgrund::BedingungenDoppelt(Box::new(DoppelteBedingungen {
            lauf: plan.name.clone(),
            stelle,
            bedingungen,
            ueber,
            abgeleitet,
            offen,
        }))
    }
}
