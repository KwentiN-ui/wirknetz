//! Blöcke mit mehreren Zeilen im Bild bearbeiten (G2 Teil C): Zusammenfassen, Aufteilen,
//! Zeile herauslösen und Zeilen löschen. Jede Aktion wird ein Befehl und damit ein Schritt
//! für Rückgängig.

use dioxus::prelude::*;
use protokoll::{Befehl, BlockInfo, Ebenenelement};

use super::Bildlage;
use super::aktion::{gezeigt, ziel};
use crate::aendern;
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::fenster::Fensterzustand;

/// Der Block mit mehreren Zeilen am Knoten `n`.
fn gruppe_an(b: &Bildlage, n: usize) -> Option<&BlockInfo> {
    match &b.lage.knoten.get(n)?.element {
        Ebenenelement::Block(i) if i.ist_gruppe() => Some(i),
        _ => None,
    }
}

/// Was die Auswahl für die Menüeinträge hergibt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gruppenlage {
    /// Namen der gewählten Blöcke (einzeilig oder mit mehreren Zeilen), ohne Zeilen.
    pub bloecke: Vec<String>,
    /// Der gewählte Kopf eines Blocks mit mehreren Zeilen.
    pub kopf: Option<String>,
    /// Die gewählte Zeile: Gruppe, Nummer, Zahl der Zeilen der Gruppe.
    pub zeile: Option<(String, usize, usize)>,
}

/// Liest die Auswahl am gezeigten Bild.
#[must_use]
pub fn lage_der_auswahl(fenster: &Fensterzustand) -> Gruppenlage {
    let Some(b) = gezeigt(fenster) else {
        return Gruppenlage::default();
    };
    lage_in(&fenster.auswahl.peek(), &b.0)
}

/// Wie [`lage_der_auswahl`], für ein Bild und eine Auswahl.
#[must_use]
pub fn lage_in(auswahl: &Auswahl, b: &Bildlage) -> Gruppenlage {
    let mut l = Gruppenlage::default();
    for g in auswahl.elemente() {
        let Some((n, zeile)) = b.knoten_von(g) else {
            continue;
        };
        let Some(k) = b.lage.knoten.get(n) else {
            continue;
        };
        let Ebenenelement::Block(info) = &k.element else {
            continue;
        };
        if let Some(z) = zeile {
            l.zeile = Some((info.name.name().to_string(), z, info.zeilen.len()));
        } else {
            l.bloecke.push(info.name.name().to_string());
            if info.ist_gruppe() {
                l.kopf = Some(info.name.name().to_string());
            }
        }
    }
    l
}

/// Die Befehle, die gewählte Zeilen löschen: je Zeile `ZeileEntfernen` (von hinten nach
/// vorn), oder, wenn alle Zeilen einer Gruppe gewählt sind, ihr Kopf als Ganzes. Dazu die
/// Zeilen, die damit erledigt sind.
#[must_use]
pub fn zeilen_loeschen(
    auswahl: &Auswahl,
    b: &Bildlage,
) -> (Vec<Befehl>, Vec<Gewaehlt>, Vec<Gewaehlt>) {
    let mut je_gruppe: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut zeilen = Vec::new();
    for g in auswahl.elemente() {
        if let Some((n, Some(z))) = b.knoten_von(g) {
            zeilen.push(g.clone());
            match je_gruppe.iter_mut().find(|(k, _)| *k == n) {
                Some((_, v)) => v.push(z),
                None => je_gruppe.push((n, vec![z])),
            }
        }
    }
    let mut befehle = Vec::new();
    let mut ganze = Vec::new();
    for (n, mut nummern) in je_gruppe {
        let Some(info) = gruppe_an(b, n) else {
            continue;
        };
        nummern.sort_unstable();
        nummern.dedup();
        if nummern.len() >= info.zeilen.len() {
            if let Some(kopf) = b.namen.get(n) {
                ganze.push(kopf.clone());
            }
            continue;
        }
        for z in nummern.into_iter().rev() {
            befehle.push(Befehl::ZeileEntfernen {
                block: info.name.name().to_string(),
                nummer: z,
            });
        }
    }
    (befehle, ganze, zeilen)
}

/// Ein Name für die neue Gruppe, den noch nichts im Bild trägt.
fn freier_name(b: &Bildlage) -> String {
    let belegt = |n: &str| {
        b.lage.knoten.iter().any(|k| match &k.element {
            Ebenenelement::Block(i) => i.name.name().als_str() == n,
            Ebenenelement::Groesse(g) => g.name.als_str() == n,
            _ => false,
        })
    };
    let mut name = String::from("Gruppe");
    let mut i = 2;
    while belegt(&name) {
        name = format!("Gruppe{i}");
        i += 1;
    }
    name
}

/// „Zusammenfassen“: die gewählten Blöcke werden ein Block mit mehreren Zeilen; sein Name
/// steht danach rechts zum Tippen bereit.
pub fn zusammenfassen(fenster: Fensterzustand) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let l = lage_in(&fenster.auswahl.peek(), &b.0);
    if l.bloecke.len() < 2 {
        return;
    }
    crate::bauen::block::name_fokus_setzen();
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::BloeckeZusammenfassen {
            bloecke: l.bloecke,
            name: freier_name(&b.0),
        },
        t!(
            "Zusammengefasst: rechts den Namen eintragen (Strg+Z nimmt es zurück)",
            "Merged: enter the name on the right (Ctrl+Z takes it back)"
        ),
    );
}

/// „Aufteilen“: der gewählte Kopf wird wieder einzelne Blöcke, einer je Zeile.
pub fn aufteilen(fenster: Fensterzustand) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let Some(block) = lage_in(&fenster.auswahl.peek(), &b.0).kopf else {
        return;
    };
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::GruppeAufteilen { block },
        t!(
            "Aufgeteilt in einzelne Blöcke (Strg+Z nimmt es zurück)",
            "Split into single blocks (Ctrl+Z takes it back)"
        ),
    );
}

/// „Zeile herauslösen“: die gewählte Zeile wird ein eigener Block.
pub fn herausloesen(fenster: Fensterzustand) {
    let Some(b) = gezeigt(&fenster) else {
        return;
    };
    let Some((block, nummer, _)) = lage_in(&fenster.auswahl.peek(), &b.0).zeile else {
        return;
    };
    aendern::fuehre(
        fenster,
        ziel(&b.0),
        Befehl::ZeileHerausloesen { block, nummer },
        t!(
            "Zeile herausgelöst: sie ist jetzt ein eigener Block (Strg+Z nimmt es zurück)",
            "Line detached: it is now a block of its own (Ctrl+Z takes it back)"
        ),
    );
}
