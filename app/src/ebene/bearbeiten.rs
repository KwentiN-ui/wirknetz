//! Bearbeiten im Bild, als reine Funktionen: aus einer Geste (ziehen, Linie, Rahmen) wird
//! ein [`Befehl`] an `dienst`. Die Ansicht zeigt während des Ziehens nur eine Vorschau und
//! schickt den Befehl beim Loslassen.

use protokoll::{Befehl, Ebenenelement, Ebenenlage, Kasten, Laufrolle};

use super::geometrie::{mitte, punkt};
use super::treffer::Treffer;
use crate::zeiger::Lagepunkt;

/// Ab so vielen Bildpunkten auf dem Schirm gilt ein Druck als Ziehen.
pub const ZIEHSCHWELLE: f64 = 4.0;

/// Rastermaß für Plätze im Bild (Lage-Einheiten).
pub const RASTER: f64 = 10.0;

/// Welche Knoten ein Druck auf `getroffen` verschiebt: die gewählten, wenn er einen von ihnen
/// trifft, sonst nur ihn. Der getroffene steht vorn.
#[must_use]
pub fn ziehknoten(gewaehlt: &std::collections::BTreeSet<usize>, getroffen: usize) -> Vec<usize> {
    let mut v = vec![getroffen];
    if gewaehlt.contains(&getroffen) {
        v.extend(gewaehlt.iter().copied().filter(|n| *n != getroffen));
    }
    v
}

fn eingerastet(v: f64) -> f64 {
    (v / RASTER).round() * RASTER
}

/// Um wie viel die Knoten beim Ziehen von `start` nach `bis` wandern: Die Mitte des ersten
/// landet auf dem Raster, alle anderen wandern um dasselbe Stück mit.
#[must_use]
pub fn ziehversatz(
    lage: &Ebenenlage,
    knoten: &[usize],
    start: Lagepunkt,
    bis: Lagepunkt,
) -> (f64, f64) {
    let Some(k) = knoten.first().and_then(|n| lage.knoten.get(*n)) else {
        return (0.0, 0.0);
    };
    let m = mitte(&k.kasten);
    (
        eingerastet(m.x + bis.x - start.x) - m.x,
        eingerastet(m.y + bis.y - start.y) - m.y,
    )
}

/// Die neuen Plätze (Mitte, ganze Zahlen im Raster) der Knoten nach dem Verschieben um
/// `versatz`: je Knoten seine Nummer und Mitte.
#[must_use]
pub fn neue_plaetze(
    lage: &Ebenenlage,
    knoten: &[usize],
    versatz: (f64, f64),
) -> Vec<(usize, i64, i64)> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Bildkoordinaten, klein und gerundet"
    )]
    let ganz = |v: f64| eingerastet(v) as i64;
    knoten
        .iter()
        .filter_map(|n| {
            let m = mitte(&lage.knoten.get(*n)?.kasten);
            Some((*n, ganz(m.x + versatz.0), ganz(m.y + versatz.1)))
        })
        .collect()
}

/// Wo eine Linie beginnt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quelle {
    /// Am Anfasser einer Größe oder eines Blocks.
    Knoten(usize),
    /// Am Platz `innen` des Teils `teil`.
    Platz {
        /// Nummer des Teils.
        teil: usize,
        /// Name der Größe im Baustein.
        innen: String,
    },
}

/// Was der Zeiger beim Bearbeiten gerade tut.
#[derive(Debug, Clone, PartialEq)]
pub enum Geste {
    /// Eine Linie ziehen.
    Linie {
        /// Ihr Anfang.
        von: Quelle,
        /// Wo der Zeiger steht (Lage).
        bis: Lagepunkt,
    },
    /// Knoten verschieben: Das Bild zeigt nur eine Vorschau, beim Loslassen geht der Platz an
    /// den Dienst.
    Verschieben {
        /// Die Knoten; der erste ist der angefasste (an ihm rastet das Ziehen ein).
        knoten: Vec<usize>,
        /// Wo gedrückt wurde (Lage).
        start: Lagepunkt,
        /// Wo der Zeiger steht (Lage).
        bis: Lagepunkt,
    },
    /// Einen Rahmen aufziehen (mit Umschalt auf freiem Grund): wählt, was er schneidet.
    Rahmen {
        /// Eine Ecke (Lage).
        start: Lagepunkt,
        /// Die andere.
        bis: Lagepunkt,
    },
}

/// Was beim Loslassen geschieht.
#[derive(Debug, Clone, PartialEq)]
#[expect(clippy::large_enum_variant, reason = "kurzlebig: eins je Geste")]
pub enum Ergebnis {
    /// Diesen Befehl ausführen; `text` ist die Rückmeldung.
    Befehl {
        /// Der Befehl.
        befehl: Befehl,
        /// Rückmeldung bei Erfolg.
        text: &'static str,
    },
    /// Ein Block zwischen Verläufen braucht eine Formel: nachfragen.
    Formel {
        /// Die Größen.
        groessen: Vec<String>,
    },
    /// Nichts ausführen, aber erklären, wie es geht.
    Hinweis(&'static str),
    /// Nichts.
    Nichts,
}

/// Eine Linie von `von` endet über `ziel` am Punkt `p` (Lage).
#[must_use]
pub fn linie_los(lage: &Ebenenlage, von: &Quelle, ziel: &Treffer, p: Lagepunkt) -> Ergebnis {
    match von {
        Quelle::Knoten(a) => linie_vom_knoten(lage, *a, ziel),
        Quelle::Platz { teil, innen } => linie_vom_platz(lage, *teil, innen, ziel, p),
    }
}

/// Wie die Knoten heißen und was sie sind.
enum Art<'a> {
    Groesse(&'a protokoll::GroesseInfo),
    Block(String),
    Teil(String, &'a [protokoll::Teilanschluss]),
    Anders,
}

fn art(lage: &Ebenenlage, nr: usize) -> Option<(Art<'_>, &Kasten)> {
    let k = lage.knoten.get(nr)?;
    let a = match &k.element {
        Ebenenelement::Groesse(g) => Art::Groesse(g),
        Ebenenelement::Block(b) => Art::Block(b.name.name().to_string()),
        Ebenenelement::Teil {
            name, anschluesse, ..
        } => Art::Teil(name.to_string(), anschluesse),
        Ebenenelement::Auswahl(_) | Ebenenelement::Werkzeug(_) => Art::Anders,
    };
    Some((a, &k.kasten))
}

fn linie_vom_knoten(lage: &Ebenenlage, a: usize, ziel: &Treffer) -> Ergebnis {
    let Some(b) = ziel.knoten().filter(|b| *b != a) else {
        return if matches!(ziel, Treffer::Grund | Treffer::Kante(_)) {
            Ergebnis::Hinweis(t!(
                "Die Linie auf eine andere Größe ziehen (gibt einen neuen Block) oder auf einen Block (hängt die Größe an).",
                "Drag the line onto another quantity (gives a new block) or onto a block (attaches the quantity)."
            ))
        } else {
            Ergebnis::Nichts
        };
    };
    if let Treffer::Platz { teil, innen } = ziel {
        return linie_vom_platz(lage, *teil, innen, &Treffer::Knoten(a), mitte_von(lage, a));
    }
    let (Some((art_a, _)), Some((art_b, _))) = (art(lage, a), art(lage, b)) else {
        return Ergebnis::Nichts;
    };
    match (art_a, art_b) {
        (Art::Groesse(x), Art::Groesse(y)) => {
            let groessen = vec![x.name.to_string(), y.name.to_string()];
            if [x, y].iter().any(|g| g.lauf != Laufrolle::Keine) {
                // Verläufe kennen keine Abhängigkeit: Der Block braucht eine Formel.
                return Ergebnis::Formel { groessen };
            }
            Ergebnis::Befehl {
                befehl: Befehl::BlockAnlegen {
                    name: String::new(),
                    groessen,
                },
                text: t!(
                    "Block angelegt: eine Abhängigkeit. Rechts lässt er sich benennen und heben.",
                    "Block created: a dependency. On the right it can be named and raised."
                ),
            }
        }
        (Art::Groesse(g), Art::Block(block)) | (Art::Block(block), Art::Groesse(g)) => {
            Ergebnis::Befehl {
                befehl: Befehl::Verbinden {
                    block,
                    groesse: g.name.to_string(),
                    loesen: false,
                },
                text: t!(
                    "Größe an den Block gehängt",
                    "Quantity attached to the block"
                ),
            }
        }
        (Art::Groesse(g), Art::Teil(teil, anschluesse))
        | (Art::Teil(teil, anschluesse), Art::Groesse(g)) => {
            // Auf das Teil statt auf einen Platz: der Platz gleichen Namens, wenn es ihn gibt.
            if anschluesse.iter().any(|a| a.name == g.name.als_str()) {
                Ergebnis::Befehl {
                    befehl: Befehl::Uebergabe {
                        teil,
                        innen: g.name.to_string(),
                        aussen: g.name.to_string(),
                    },
                    text: t!("Übergeben", "Handed over"),
                }
            } else {
                Ergebnis::Hinweis(t!(
                    "Die Linie auf einen Platz am Rand des Teils ziehen: dort wird die Größe übergeben.",
                    "Drag the line onto a place at the part's edge: the quantity is handed over there."
                ))
            }
        }
        _ => Ergebnis::Hinweis(t!(
            "Linien verbinden Größen und Blöcke, und Größen mit den Plätzen am Rand eines Teils.",
            "Lines connect quantities and blocks, and quantities with the places at a part's edge."
        )),
    }
}

fn mitte_von(lage: &Ebenenlage, nr: usize) -> Lagepunkt {
    lage.knoten
        .get(nr)
        .map_or(punkt(0.0, 0.0), |k| mitte(&k.kasten))
}

fn linie_vom_platz(
    lage: &Ebenenlage,
    teil: usize,
    innen: &str,
    ziel: &Treffer,
    p: Lagepunkt,
) -> Ergebnis {
    let Some((Art::Teil(name, _), kt)) = art(lage, teil) else {
        return Ergebnis::Nichts;
    };
    // Auf das eigene Teil losgelassen: nichts tun, auch nicht still umhängen.
    if ziel.knoten() == Some(teil) {
        return Ergebnis::Nichts;
    }
    match ziel {
        Treffer::Platz {
            teil: anderes,
            innen: innen_b,
        } => {
            let Some((Art::Teil(name_b, _), _)) = art(lage, *anderes) else {
                return Ergebnis::Nichts;
            };
            Ergebnis::Befehl {
                befehl: Befehl::TeileVerbinden {
                    a: (name, innen.to_owned()),
                    b: (name_b, innen_b.clone()),
                },
                text: t!("Verbunden", "Connected"),
            }
        }
        Treffer::Knoten(n) | Treffer::Anfasser(n) => match art(lage, *n) {
            Some((Art::Groesse(g), _)) => Ergebnis::Befehl {
                befehl: Befehl::Uebergabe {
                    teil: name,
                    innen: innen.to_owned(),
                    aussen: g.name.to_string(),
                },
                text: t!("Übergeben", "Handed over"),
            },
            _ => Ergebnis::Hinweis(t!(
                "Einen Platz verbindet man mit einer Größe, mit dem Platz eines anderen Teils oder, auf freiem Grund losgelassen, mit einer neuen Größe.",
                "A place is connected to a quantity, to another part's place or, released on free ground, to a new quantity."
            )),
        },
        Treffer::Grund | Treffer::Kante(_) | Treffer::Nadel(_) => {
            // Nahe am eigenen Teil losgelassen: ein Versehen, nichts tun.
            if super::geometrie::enthaelt(kt, p, 8.0) {
                return Ergebnis::Nichts;
            }
            Ergebnis::Befehl {
                befehl: Befehl::UebergabeNeu {
                    teil: name,
                    innen: innen.to_owned(),
                },
                text: t!("Nach außen geführt", "Led outside"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{DateiPfad, EbenenAnfrage, Ebeneninhalt, Ebenenwahl};

    fn lage(text: &str) -> Ebenenlage {
        let datei = DateiPfad::neu("t.wn").unwrap();
        let bestand =
            dienst::Bestand::aus_dateien([(datei.clone(), dienst::Quelle::Text(text.into()))]);
        let anfrage = EbenenAnfrage {
            datei,
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        };
        match bestand.ebene_ganz(&anfrage).unwrap().inhalt {
            Ebeneninhalt::Lage(l) => l,
            anders => panic!("keine Lage: {anders:?}"),
        }
    }

    fn nr(l: &Ebenenlage, wahl: &str) -> usize {
        (0..l.knoten.len())
            .find(|i| {
                l.knoten
                    .get(*i)
                    .and_then(|k| super::super::gewaehlt_von(&k.element).als_wahl())
                    .as_deref()
                    == Some(wahl)
            })
            .unwrap()
    }

    const MODELL: &str = "quantity a [m] 0.. \"A\"\nquantity b [m] 0.. \"B\"\nquantity c [m] 0.. \"C\"\nblock f: b = 2 * a\n";

    #[test]
    fn zwei_groessen_geben_einen_block() {
        let l = lage(MODELL);
        let (a, c) = (nr(&l, "groesse:a"), nr(&l, "groesse:c"));
        let Ergebnis::Befehl { befehl, .. } =
            linie_los(&l, &Quelle::Knoten(a), &Treffer::Knoten(c), punkt(0.0, 0.0))
        else {
            panic!("kein Befehl");
        };
        assert!(matches!(befehl, Befehl::BlockAnlegen { groessen, .. } if groessen == ["a", "c"]));
    }

    #[test]
    fn groesse_an_block_und_hinweis_auf_grund() {
        let l = lage(MODELL);
        let (c, f) = (nr(&l, "groesse:c"), nr(&l, "block:f"));
        assert_eq!(
            linie_los(&l, &Quelle::Knoten(f), &Treffer::Knoten(c), punkt(0.0, 0.0)),
            Ergebnis::Befehl {
                befehl: Befehl::Verbinden {
                    block: "f".into(),
                    groesse: "c".into(),
                    loesen: false
                },
                text: t!(
                    "Größe an den Block gehängt",
                    "Quantity attached to the block"
                ),
            }
        );
        assert!(matches!(
            linie_los(&l, &Quelle::Knoten(c), &Treffer::Grund, punkt(0.0, 0.0)),
            Ergebnis::Hinweis(_)
        ));
        assert_eq!(
            linie_los(&l, &Quelle::Knoten(c), &Treffer::Knoten(c), punkt(0.0, 0.0)),
            Ergebnis::Nichts
        );
    }
}

#[cfg(test)]
mod ziehen_tests {
    use std::collections::BTreeSet;

    use protokoll::{DateiPfad, EbenenAnfrage, Ebenenwahl};

    use super::*;

    fn lage() -> Ebenenlage {
        let datei = DateiPfad::neu("t.wn").unwrap();
        let text = "quantity a [m] 0.. \"A\"\nquantity b [m] 0.. \"B\"\nblock f: b = 2 * a\n";
        let bestand =
            dienst::Bestand::aus_dateien([(datei.clone(), dienst::Quelle::Text(text.into()))]);
        let anfrage = EbenenAnfrage {
            datei,
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        };
        match bestand.ebene_ganz(&anfrage).unwrap().inhalt {
            protokoll::Ebeneninhalt::Lage(l) => l,
            anders => panic!("keine Lage: {anders:?}"),
        }
    }

    #[test]
    fn gewaehlte_ziehen_gemeinsam_sonst_nur_der_getroffene() {
        let gewaehlt = BTreeSet::from([0, 2]);
        assert_eq!(ziehknoten(&gewaehlt, 2), vec![2, 0]);
        assert_eq!(ziehknoten(&gewaehlt, 1), vec![1]);
    }

    #[test]
    fn mitte_des_angefassten_rastet_ein_und_alle_wandern_gleich() {
        let l = lage();
        let m0 = mitte(&l.knoten[0].kasten);
        let start = punkt(m0.x, m0.y);
        let bis = punkt(m0.x + 33.0, m0.y - 14.0);
        let v = ziehversatz(&l, &[0, 1], start, bis);
        assert!(((m0.x + v.0) % RASTER).abs() < 1e-9);
        assert!(((m0.y + v.1) % RASTER).abs() < 1e-9);
        assert!((v.0 - 33.0).abs() <= RASTER / 2.0 && (v.1 + 14.0).abs() <= RASTER / 2.0);
        let plaetze = neue_plaetze(&l, &[0, 1], v);
        assert_eq!(plaetze.len(), 2);
        assert_eq!(plaetze[0].0, 0);
        // Ohne Bewegung bleibt der angefasste Knoten auf seiner Mitte (gerundet).
        assert!(ziehversatz(&l, &[0], start, start).0.abs() <= RASTER / 2.0);
        assert_eq!(ziehversatz(&l, &[], start, bis), (0.0, 0.0));
    }
}
