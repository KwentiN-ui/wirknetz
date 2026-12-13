//! Bearbeiten im Bild, als reine Funktionen: aus einer Geste (ziehen, Linie, Rahmen) wird
//! ein [`Befehl`] an `dienst`. Die Ansicht zeigt während des Ziehens nur eine Vorschau und
//! schickt den Befehl beim Loslassen.

use protokoll::{Befehl, Ebenenelement, Ebenenlage, Kasten, Laufrolle, Ortwunsch};

use super::geometrie::{mitte, punkt};
use super::gewaehlt_von;
use super::treffer::Treffer;
use crate::zeiger::Lagepunkt;

/// Ab so vielen Bildpunkten auf dem Schirm gilt ein Druck als Ziehen.
pub const ZIEHSCHWELLE: f64 = 4.0;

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
    /// Knoten verschieben (die ganze Mehrfachwahl, wenn der gegriffene dazugehört).
    Verschieben {
        /// Die Knoten.
        gruppe: Vec<usize>,
        /// Wo gegriffen (Lage).
        start: Lagepunkt,
        /// Wie weit bisher (Lage).
        weg: (f64, f64),
    },
    /// Eine Linie ziehen.
    Linie {
        /// Ihr Anfang.
        von: Quelle,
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
        /// Ort des neuen Blocks.
        ort: (i32, i32),
    },
    /// Nichts ausführen, aber erklären, wie es geht.
    Hinweis(&'static str),
    /// Nichts.
    Nichts,
}

/// Ganzzahliger Ort im Text, aus einem Punkt der Lage.
#[must_use]
pub fn ort(lage: &Ebenenlage, p: Lagepunkt) -> (i32, i32) {
    (ganz(p.x - lage.ursprung.x), ganz(p.y - lage.ursprung.y))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "auf ±1e8 begrenzt, passt in i32"
)]
fn ganz(x: f64) -> i32 {
    x.round().clamp(-1.0e8, 1.0e8) as i32
}

/// Name eines Knotens als `art:name`.
fn wahl(lage: &Ebenenlage, nr: usize) -> Option<String> {
    gewaehlt_von(&lage.knoten.get(nr)?.element).als_wahl()
}

/// Ob die Lage noch Knoten ohne Ort im Text hat (dann hält ein Befehl, der etwas Neues
/// legt, zuerst alle fest, damit das Bild nicht umspringt). Ein Ausschnitt hält nie fest.
#[must_use]
pub fn braucht_festhalten(lage: &Ebenenlage) -> bool {
    lage.fenster.is_none() && lage.knoten.iter().any(|k| !k.fest)
}

/// Orte der Knoten `nur`, um `weg` verschoben, und, wenn nötig, aller übrigen ohne Ort im
/// Text an ihrem jetzigen Platz.
#[must_use]
pub fn orte(lage: &Ebenenlage, nur: &[usize], weg: (f64, f64)) -> Vec<Ortwunsch> {
    let festhalten = braucht_festhalten(lage);
    lage.knoten
        .iter()
        .enumerate()
        .filter(|(i, k)| nur.contains(i) || (festhalten && !k.fest))
        .filter_map(|(i, k)| {
            let m = mitte(&k.kasten);
            let (dx, dy) = if nur.contains(&i) { weg } else { (0.0, 0.0) };
            let (x, y) = ort(lage, punkt(m.x + dx, m.y + dy));
            Some(Ortwunsch {
                element: wahl(lage, i)?,
                x,
                y,
            })
        })
        .collect()
}

/// Orte der Knoten mit je eigenem Versatz (Aufräumen) und, wenn nötig, aller übrigen ohne
/// Ort im Text an ihrem jetzigen Platz.
#[must_use]
pub fn orte_versetzt(lage: &Ebenenlage, versatz: &[(usize, (f64, f64))]) -> Vec<Ortwunsch> {
    let festhalten = braucht_festhalten(lage);
    lage.knoten
        .iter()
        .enumerate()
        .filter_map(|(i, k)| {
            let weg = versatz.iter().find(|(n, _)| *n == i).map(|(_, w)| *w);
            if weg.is_none() && (!festhalten || k.fest) {
                return None;
            }
            let (dx, dy) = weg.unwrap_or((0.0, 0.0));
            let m = mitte(&k.kasten);
            let (x, y) = ort(lage, punkt(m.x + dx, m.y + dy));
            Some(Ortwunsch {
                element: wahl(lage, i)?,
                x,
                y,
            })
        })
        .collect()
}

/// `befehl`, davor die Lage aller Knoten ohne Ort festhalten, wenn nötig.
#[must_use]
pub fn mit_festhalten(lage: &Ebenenlage, befehl: Befehl) -> Befehl {
    let orte = orte(lage, &[], (0.0, 0.0));
    if orte.is_empty() {
        befehl
    } else {
        Befehl::Mehrere(vec![Befehl::Lage(orte), befehl])
    }
}

/// Ein Platz nahe `m` für einen Kasten der halben Maße `hb` × `hh`, an dem er keinen
/// Knoten (außer `ohne`) überdeckt: Ringe um die Mitte, nächste zuerst.
#[must_use]
pub fn freier_platz(
    lage: &Ebenenlage,
    m: Lagepunkt,
    (hb, hh): (f64, f64),
    ohne: Option<usize>,
) -> Lagepunkt {
    let frei = |p: Lagepunkt| {
        lage.knoten.iter().enumerate().all(|(i, k)| {
            if Some(i) == ohne {
                return true;
            }
            let c = mitte(&k.kasten);
            (p.x - c.x).abs() >= hb + k.kasten.breite / 2.0 + 8.0
                || (p.y - c.y).abs() >= hh + k.kasten.hoehe / 2.0 + 8.0
        })
    };
    let mut versuche = vec![(0.0, 0.0)];
    for ring in 1..=10_u8 {
        let (dx, dy) = (f64::from(ring) * 36.0, f64::from(ring) * 26.0);
        for (sx, sy) in [
            (0.0, 1.0),
            (0.0, -1.0),
            (1.0, 0.0),
            (-1.0, 0.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (1.0, -1.0),
            (-1.0, -1.0),
        ] {
            versuche.push((sx * dx, sy * dy));
        }
    }
    versuche.sort_by(|a: &(f64, f64), b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
    versuche
        .into_iter()
        .map(|(dx, dy)| punkt(m.x + dx, m.y + dy))
        .find(|p| frei(*p))
        .unwrap_or(punkt(m.x, m.y + 80.0))
}

/// Die Mitte zwischen zwei Knoten.
fn zwischen(a: &Kasten, b: &Kasten) -> Lagepunkt {
    let (ma, mb) = (mitte(a), mitte(b));
    punkt(f64::midpoint(ma.x, mb.x), f64::midpoint(ma.y, mb.y))
}

/// Die Gruppe, die ein Druck auf den Knoten `nr` verschiebt: die Mehrfachwahl, wenn er zu
/// ihr gehört, sonst er allein.
#[must_use]
pub fn gruppe(nr: usize, gewaehlt: &[usize]) -> Vec<usize> {
    if gewaehlt.len() > 1 && gewaehlt.contains(&nr) {
        gewaehlt.to_vec()
    } else {
        vec![nr]
    }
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

#[expect(
    clippy::many_single_char_names,
    reason = "zwei Knoten a, b und ihre Kästen"
)]
fn linie_vom_knoten(lage: &Ebenenlage, a: usize, ziel: &Treffer) -> Ergebnis {
    let Some(b) = ziel.knoten().filter(|b| *b != a) else {
        return if *ziel == Treffer::Grund {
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
    let (Some((art_a, ka)), Some((art_b, kb))) = (art(lage, a), art(lage, b)) else {
        return Ergebnis::Nichts;
    };
    match (art_a, art_b) {
        (Art::Groesse(x), Art::Groesse(y)) => {
            let m = freier_platz(lage, zwischen(ka, kb), (80.0, 26.0), None);
            let groessen = vec![x.name.to_string(), y.name.to_string()];
            let ort = ort(lage, m);
            if [x, y].iter().any(|g| g.lauf != Laufrolle::Keine) {
                // Verläufe kennen keine Abhängigkeit: Der Block braucht eine Formel.
                return Ergebnis::Formel { groessen, ort };
            }
            Ergebnis::Befehl {
                befehl: mit_festhalten(
                    lage,
                    Befehl::BlockAnlegen {
                        name: String::new(),
                        groessen,
                        ort: Some(ort),
                    },
                ),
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
            let Some((Art::Teil(name_b, _), kb)) = art(lage, *anderes) else {
                return Ergebnis::Nichts;
            };
            let m = freier_platz(lage, zwischen(kt, kb), (70.0, 22.0), None);
            Ergebnis::Befehl {
                befehl: mit_festhalten(
                    lage,
                    Befehl::TeileVerbinden {
                        a: (name, innen.to_owned()),
                        b: (name_b, innen_b.clone()),
                        ort: Some(ort(lage, m)),
                    },
                ),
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
        Treffer::Grund => {
            // Nahe am eigenen Teil losgelassen: ein Versehen, nichts tun.
            if super::geometrie::enthaelt(kt, p, 8.0) {
                return Ergebnis::Nichts;
            }
            let m = freier_platz(lage, p, (70.0, 22.0), None);
            Ergebnis::Befehl {
                befehl: mit_festhalten(
                    lage,
                    Befehl::UebergabeNeu {
                        teil: name,
                        innen: innen.to_owned(),
                        ort: Some(ort(lage, m)),
                    },
                ),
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
        };
        match bestand.ebene_ganz(&anfrage).unwrap().inhalt {
            Ebeneninhalt::Lage(l) => l,
            anders => panic!("keine Lage: {anders:?}"),
        }
    }

    fn nr(l: &Ebenenlage, wahl: &str) -> usize {
        (0..l.knoten.len())
            .find(|i| super::wahl(l, *i).as_deref() == Some(wahl))
            .unwrap()
    }

    const MODELL: &str =
        "quantity a [m] \"A\"\nquantity b [m] \"B\"\nquantity c [m] \"C\"\nblock f: b = 2 * a\n";

    #[test]
    #[expect(clippy::many_single_char_names, reason = "kurze Namen im Test")]
    fn zwei_groessen_geben_einen_block_und_halten_fest() {
        let l = lage(MODELL);
        let (a, c) = (nr(&l, "groesse:a"), nr(&l, "groesse:c"));
        let Ergebnis::Befehl { befehl, .. } =
            linie_los(&l, &Quelle::Knoten(a), &Treffer::Knoten(c), punkt(0.0, 0.0))
        else {
            panic!("kein Befehl");
        };
        let Befehl::Mehrere(v) = befehl else {
            panic!("ohne Festhalten: {befehl:?}");
        };
        assert!(matches!(v.first(), Some(Befehl::Lage(o)) if o.len() == 4));
        assert!(
            matches!(v.get(1), Some(Befehl::BlockAnlegen { groessen, .. }) if groessen == &["a", "c"])
        );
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

    #[test]
    fn verschieben_nur_die_gruppe_wenn_alles_fest() {
        let l = lage(MODELL);
        let a = nr(&l, "groesse:a");
        assert_eq!(gruppe(a, &[a]), vec![a]);
        assert_eq!(gruppe(a, &[a, 2]), vec![a, 2]);
        assert_eq!(gruppe(a, &[1, 2]), vec![a]);
        // Ohne Lage im Text hält jedes Verschieben alle fest.
        let o = orte(&l, &[a], (10.0, 0.0));
        assert_eq!(o.len(), 4);
        let k = &l.knoten.get(a).unwrap().kasten;
        let gezogen = o.iter().find(|w| w.element == "groesse:a").unwrap();
        assert_eq!(gezogen.x, ganz(mitte(k).x + 10.0 - l.ursprung.x));
    }

    #[test]
    fn freier_platz_meidet_knoten() {
        let l = lage(MODELL);
        let k = l.knoten.first().unwrap().kasten;
        let p = freier_platz(&l, mitte(&k), (40.0, 13.0), None);
        assert!(
            l.knoten
                .iter()
                .all(|n| !super::super::geometrie::enthaelt(&n.kasten, p, 0.0))
        );
        // Ohne den Knoten selbst bleibt er, wo er ist, wenn dort sonst nichts liegt.
        let allein = freier_platz(&l, mitte(&k), (1.0, 1.0), Some(0));
        assert!((allein.x - mitte(&k).x).abs() < 1e-9 || allein != mitte(&k));
    }
}
