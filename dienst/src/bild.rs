//! Lage des Blockbilds eines Ausschnitts.
//!
//! Schichten folgen der Lösungsreihenfolge: bekannte Größen in Schicht 0, jeder Teil eine
//! Schicht nach dem spätesten Teil, von dem er abhängt. In einer Schicht stehen links die
//! Blöcke, rechts die Größen, die sie bestimmen, Block und Größe eines Paars auf einer
//! Zeile. Die Teile einer Schicht sind nach dem Mittel der Zeilen ihrer Vorgänger
//! geordnet (ein Durchlauf). Ein Ring belegt zusammenhängende Zeilen und bekommt einen
//! Kasten. Nachweise stehen in einer letzten Schicht. Aufwand linear in Knoten plus
//! Kanten, ohne Zufall: gleiche Frage, gleiches Bild.

use std::collections::{HashMap, HashSet};

use protokoll::{
    BildRolle, BlockName, Blockbild, GRENZE_BILD, GroesseName, Kante, Kasten, Knoten, KnotenArt,
    KnotenNr, Lage,
};
use wirknetz_kern::{BlockId, GepruefteFrage, GroesseId, Struktur};

/// Breite einer Spalte.
const SPALTE: f64 = 150.0;
/// Höhe einer Zeile.
const ZEILE: f64 = 44.0;
/// Rand der Zeichenfläche.
const RAND: f64 = 12.0;

/// Eine Gruppe einer Schicht: ein Teil (Paare aus Block und Größe) oder ein Nachweis.
struct Gruppe {
    paare: Vec<(BlockId, Option<GroesseId>)>,
    /// Größen außerhalb der Gruppe, von denen sie abhängt.
    vorgaenger: Vec<GroesseId>,
    ring: bool,
}

/// Ports eines Blocks im Bild: Gleichungen aus der Struktur, Nachweise aus dem Modell.
fn ports(struktur: &Struktur<'_>, block: BlockId) -> Vec<GroesseId> {
    let aus_struktur = struktur.groessen_von(block);
    if aus_struktur.is_empty() {
        struktur
            .modell()
            .block(block)
            .map(wirknetz_kern::Block::ports)
            .unwrap_or_default()
    } else {
        aus_struktur.to_vec()
    }
}

/// Blockbild des Ausschnitts, oder die Zahlen, wenn er mehr als [`GRENZE_BILD`] Knoten hat.
/// `None` nur bei verletzter innerer Annahme.
pub(crate) fn blockbild(frage: &GepruefteFrage<'_>, struktur: &Struktur<'_>) -> Option<Blockbild> {
    let paare: usize = frage.teile().iter().map(wirknetz_kern::Teil::len).sum();
    let knoten_zahl = frage.bekannt_im_ausschnitt().len() + 2 * paare + frage.nachweise().len();
    let bloecke = || {
        frage
            .teile()
            .iter()
            .flat_map(wirknetz_kern::Teil::bloecke)
            .chain(frage.nachweise().iter().copied())
    };
    if knoten_zahl > GRENZE_BILD {
        let kanten = bloecke().map(|b| ports(struktur, b).len()).sum();
        return Some(Blockbild::ZuGross {
            knoten: knoten_zahl,
            kanten,
            grenze: GRENZE_BILD,
        });
    }

    let schichten = schichten(frage, struktur)?;
    lage(frage, struktur, &schichten, knoten_zahl).map(Blockbild::Bild)
}

/// Ordnet Teile und Nachweise den Schichten zu.
fn schichten(frage: &GepruefteFrage<'_>, struktur: &Struktur<'_>) -> Option<Vec<Vec<Gruppe>>> {
    // Schicht jeder Größe: bekannte 0, sonst die Schicht ihres Teils.
    let mut schicht_von: HashMap<GroesseId, u32> = frage
        .bekannt_im_ausschnitt()
        .iter()
        .map(|g| (*g, 0))
        .collect();
    let mut schichten: Vec<Vec<Gruppe>> = vec![Vec::new()];
    let mut ordne_ein = |gruppe: Gruppe, schicht_von: &HashMap<GroesseId, u32>, mindestens: u32| {
        let schicht = gruppe
            .vorgaenger
            .iter()
            .filter_map(|g| schicht_von.get(g))
            .max()
            .map_or(1, |s| s + 1)
            .max(mindestens);
        let stelle = usize::try_from(schicht).ok()?;
        while schichten.len() <= stelle {
            schichten.push(Vec::new());
        }
        schichten.get_mut(stelle)?.push(gruppe);
        Some(schicht)
    };
    for teil in frage.teile() {
        let eigene: HashSet<GroesseId> = teil.groessen().collect();
        let mut vorgaenger: Vec<GroesseId> = teil
            .bloecke()
            .flat_map(|b| ports(struktur, b))
            .filter(|g| !eigene.contains(g))
            .collect();
        vorgaenger.sort_unstable();
        vorgaenger.dedup();
        let gruppe = Gruppe {
            paare: teil.paare().iter().map(|(b, g)| (*b, Some(*g))).collect(),
            vorgaenger,
            ring: teil.len() > 1,
        };
        let schicht = ordne_ein(gruppe, &schicht_von, 1)?;
        for g in teil.groessen() {
            schicht_von.insert(g, schicht);
        }
    }
    let letzte = schicht_von.values().copied().max().unwrap_or(0) + 1;
    for &b in frage.nachweise() {
        let gruppe = Gruppe {
            paare: vec![(b, None)],
            vorgaenger: ports(struktur, b),
            ring: false,
        };
        ordne_ein(gruppe, &schicht_von, letzte)?;
    }
    Some(schichten)
}

/// Rechnet die Lage aus den Schichten.
fn lage(
    frage: &GepruefteFrage<'_>,
    struktur: &Struktur<'_>,
    schichten: &[Vec<Gruppe>],
    knoten_zahl: usize,
) -> Option<Lage> {
    let modell = struktur.modell();

    let gesucht: HashSet<GroesseId> = frage.gesucht().iter().copied().collect();
    let mut knoten: Vec<Knoten> = Vec::with_capacity(knoten_zahl);
    let mut nr_von_groesse: HashMap<GroesseId, KnotenNr> = HashMap::new();
    let mut zeile_von: HashMap<GroesseId, usize> = HashMap::new();
    let mut block_knoten: Vec<(BlockId, KnotenNr)> = Vec::new();
    let mut kaesten = Vec::new();
    let mitte_x = |spalte: usize| RAND + to_f64(spalte) * SPALTE + SPALTE / 2.0;
    let mitte_y = |zeile: usize| RAND + to_f64(zeile) * ZEILE + ZEILE / 2.0;
    let neuer_knoten = |knoten: &mut Vec<Knoten>, art, schicht, spalte, zeile| {
        let nr = KnotenNr::aus_stelle(knoten.len())?;
        knoten.push(Knoten {
            art,
            schicht,
            x: mitte_x(spalte),
            y: mitte_y(zeile),
        });
        Some(nr)
    };
    let groesse_art = |g: GroesseId, rolle| {
        modell.name(g).map(|n| KnotenArt::Groesse {
            name: GroesseName::neu(n),
            rolle,
        })
    };

    for (zeile, &g) in frage.bekannt_im_ausschnitt().iter().enumerate() {
        let nr = neuer_knoten(
            &mut knoten,
            groesse_art(g, BildRolle::Bekannt)?,
            0,
            0,
            zeile,
        )?;
        nr_von_groesse.insert(g, nr);
        zeile_von.insert(g, zeile);
    }
    let mut zeilen_gesamt = frage.bekannt_im_ausschnitt().len();
    for (stelle, gruppen) in schichten.iter().enumerate().skip(1) {
        let schicht = u32::try_from(stelle).ok()?;
        let geordnet = ordne(gruppen, &zeile_von);
        let spalte_block = 2 * stelle - 1;
        let mut zeile = 0;
        for gruppe in geordnet {
            let erste = zeile;
            for &(b, g) in &gruppe.paare {
                let name = BlockName::neu(modell.block(b)?.name());
                let nr = neuer_knoten(
                    &mut knoten,
                    KnotenArt::Block { name },
                    schicht,
                    spalte_block,
                    zeile,
                )?;
                block_knoten.push((b, nr));
                if let Some(g) = g {
                    let rolle = if gesucht.contains(&g) {
                        BildRolle::Gesucht
                    } else {
                        BildRolle::Zwischen
                    };
                    let nr = neuer_knoten(
                        &mut knoten,
                        groesse_art(g, rolle)?,
                        schicht,
                        spalte_block + 1,
                        zeile,
                    )?;
                    nr_von_groesse.insert(g, nr);
                    zeile_von.insert(g, zeile);
                }
                zeile += 1;
            }
            if gruppe.ring {
                kaesten.push(Kasten {
                    x: RAND + to_f64(spalte_block) * SPALTE + 4.0,
                    y: RAND + to_f64(erste) * ZEILE + 2.0,
                    breite: 2.0 * SPALTE - 8.0,
                    hoehe: to_f64(zeile - erste) * ZEILE - 4.0,
                });
            }
        }
        zeilen_gesamt = zeilen_gesamt.max(zeile);
    }

    let mut kanten = Vec::new();
    for (b, nr) in block_knoten {
        for g in ports(struktur, b) {
            kanten.push(Kante {
                block: nr,
                groesse: *nr_von_groesse.get(&g)?,
            });
        }
    }
    let spalten = (2 * schichten.len()).saturating_sub(1).max(1);
    Some(Lage {
        breite: 2.0 * RAND + to_f64(spalten) * SPALTE,
        hoehe: 2.0 * RAND + to_f64(zeilen_gesamt.max(1)) * ZEILE,
        knoten,
        kanten,
        kaesten,
    })
}

/// Gruppen einer Schicht nach dem Mittel der Zeilen ihrer Vorgänger, bei Gleichstand nach
/// dem ersten Block; Gruppen ohne Vorgänger nach oben.
fn ordne<'g>(gruppen: &'g [Gruppe], zeile_von: &HashMap<GroesseId, usize>) -> Vec<&'g Gruppe> {
    let mut geordnet: Vec<(f64, BlockId, &Gruppe)> = gruppen
        .iter()
        .filter_map(|gr| {
            let (summe, zahl) = gr
                .vorgaenger
                .iter()
                .filter_map(|g| zeile_von.get(g))
                .fold((0, 0), |(s, z), zeile| (s + zeile, z + 1));
            let mittel = if zahl == 0 {
                0.0
            } else {
                to_f64(summe) / to_f64(zahl)
            };
            gr.paare.first().map(|(b, _)| (mittel, *b, gr))
        })
        .collect();
    geordnet.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    geordnet.into_iter().map(|(_, _, gr)| gr).collect()
}

/// Zeilen und Spalten bleiben unter [`GRENZE_BILD`] und sind in `f64` exakt.
#[expect(
    clippy::cast_precision_loss,
    reason = "Zahlen unter GRENZE_BILD sind in f64 exakt darstellbar"
)]
fn to_f64(n: usize) -> f64 {
    n as f64
}
