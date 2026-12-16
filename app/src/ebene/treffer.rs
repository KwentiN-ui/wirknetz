//! Trefferprüfung im Ebenenbild: Was liegt unter dem Zeiger? Gerechnet in Rust aus dem
//! Lagepunkt in der Lage, nicht über Ereignisziele des Browsers, damit es auch ohne Webview
//! (Dioxus Native) trägt.

use protokoll::{Ebenenelement, Ebenenlage};

use super::geometrie::{abstand, enthaelt, punkt};
use crate::zeiger::Lagepunkt;

/// Halbe Seitenlänge, in Bildpunkten des Bildschirms, in der ein Platz oder Anfasser
/// getroffen ist.
const GREIFWEITE: f64 = 7.0;

/// Was unter dem Zeiger liegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Treffer {
    /// Freier Grund.
    Grund,
    /// Ein Knoten (Nummer in der Lage).
    Knoten(usize),
    /// Der Platz `innen` am Rand des Teils `teil`.
    Platz {
        /// Nummer des Teils.
        teil: usize,
        /// Name der Größe im Baustein.
        innen: String,
    },
    /// Der Anfasser am rechten Rand einer Größe oder eines Blocks (Linie ziehen).
    Anfasser(usize),
    /// Eine Linie (Nummer ihrer Verbindung in der Lage), nur beim Bearbeiten.
    Kante(usize),
    /// Die Nadel an der Ecke eines gewählten, festen Knotens: ein Klick gibt ihn frei.
    Nadel(usize),
}

impl Treffer {
    /// Der getroffene Knoten, wenn einer.
    #[must_use]
    pub const fn knoten(&self) -> Option<usize> {
        match self {
            Self::Grund | Self::Kante(_) => None,
            Self::Knoten(n) | Self::Anfasser(n) | Self::Nadel(n) | Self::Platz { teil: n, .. } => {
                Some(*n)
            }
        }
    }
}

/// Wo die Nadel eines festen Knotens sitzt: an der rechten oberen Ecke seines Kastens.
#[must_use]
pub fn nadelplatz(k: &protokoll::Kasten) -> Lagepunkt {
    punkt(k.x + k.breite, k.y)
}

/// Die Nadel unter `p` (Lage), wenn eine: nur gewählte Knoten mit festem Platz tragen eine.
#[must_use]
pub fn nadel_bei(
    lage: &Ebenenlage,
    gewaehlt: &std::collections::BTreeSet<usize>,
    p: Lagepunkt,
    massstab: f64,
) -> Option<usize> {
    let weite = GREIFWEITE / massstab.max(0.01);
    gewaehlt.iter().copied().find(|n| {
        lage.knoten
            .get(*n)
            .is_some_and(|k| k.platz_fest && abstand(nadelplatz(&k.kasten), p) <= weite)
    })
}

/// Wo der Anfasser eines Knotens sitzt (nur Größen und Blöcke haben einen).
#[must_use]
pub fn anfasser(lage: &Ebenenlage, nr: usize) -> Option<Lagepunkt> {
    let k = lage.knoten.get(nr)?;
    matches!(
        k.element,
        Ebenenelement::Groesse(_) | Ebenenelement::Block(_)
    )
    .then(|| {
        punkt(
            k.kasten.x + k.kasten.breite - 3.0,
            k.kasten.y + k.kasten.hoehe / 2.0,
        )
    })
}

/// Der Teil eines Knotens mit mehreren Zeilen, auf den ein Klick fällt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gruppenteil {
    /// Das Dreieck am Kopf: ein- oder ausklappen.
    Dreieck,
    /// Der Kopf: die Gruppe.
    Kopf,
    /// Die Zeile mit dieser Nummer.
    Zeile(usize),
}

/// Der Teil eines Knotens mit `zeilen` Zeilen im Kasten `k`, auf den der Lagepunkt `p` fällt;
/// eingeklappt (`zu`) gibt es keine Zeilen.
#[must_use]
pub fn gruppenteil(k: &protokoll::Kasten, p: Lagepunkt, zu: bool, zeilen: usize) -> Gruppenteil {
    let y = p.y - k.y;
    if y < protokoll::GRUPPE_KOPF {
        return if p.x - k.x < 20.0 {
            Gruppenteil::Dreieck
        } else {
            Gruppenteil::Kopf
        };
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "abgerundete, nicht negative Zeilennummer"
    )]
    let nr = ((y - protokoll::GRUPPE_KOPF) / protokoll::GRUPPE_ZEILE).floor() as usize;
    if zu || nr >= zeilen {
        Gruppenteil::Kopf
    } else {
        Gruppenteil::Zeile(nr)
    }
}

/// Die Zeile der Spalte einer Variantentabelle mit `spalten` Spalten im Kasten `k`, auf die der
/// Lagepunkt `p` fällt; `None` auf Name, Zeile am Punkt und außerhalb der Spaltenzeilen.
#[must_use]
pub fn tabellenzeile(k: &protokoll::Kasten, p: Lagepunkt, spalten: usize) -> Option<usize> {
    let y = p.y - k.y - (protokoll::spaltenzeile_dy(0) - protokoll::TABELLENZEILE / 2.0);
    if y < 0.0 || p.x < k.x || p.x > k.x + k.breite {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "abgerundete, nicht negative Zeilennummer"
    )]
    let nr = (y / protokoll::TABELLENZEILE).floor() as usize;
    (nr < spalten).then_some(nr)
}

/// Was im Lagepunkt `p` (Lage) liegt, beim Maßstab `massstab` (Bildschirm je Lage). `mit_griffen`:
/// Plätze und Anfasser zählen (nur beim Bearbeiten). `sichtbar` sagt, welche Knoten
/// gezeichnet sind (ausgeblendete trifft man nicht).
#[must_use]
pub fn treffer(
    lage: &Ebenenlage,
    p: Lagepunkt,
    massstab: f64,
    mit_griffen: bool,
    sichtbar: impl Fn(usize) -> bool,
) -> Treffer {
    let weite = GREIFWEITE / massstab.max(0.01);
    if mit_griffen {
        // Plätze und Anfasser liegen auf dem Rand: vor den Kästen prüfen.
        for (nr, k) in lage.knoten.iter().enumerate().rev() {
            if !sichtbar(nr) || !enthaelt(&k.kasten, p, weite) {
                continue;
            }
            if let Ebenenelement::Teil { anschluesse, .. } = &k.element {
                let getroffen = k.plaetze.iter().zip(anschluesse).find(|(platz, _)| {
                    (platz.x - p.x).abs() <= weite && (platz.y - p.y).abs() <= weite
                });
                if let Some((_, a)) = getroffen {
                    return Treffer::Platz {
                        teil: nr,
                        innen: a.name.clone(),
                    };
                }
            }
            if anfasser(lage, nr).is_some_and(|a| abstand(a, p) <= weite) {
                return Treffer::Anfasser(nr);
            }
        }
    }
    // Der zuletzt gezeichnete liegt oben.
    lage.knoten
        .iter()
        .enumerate()
        .rev()
        .find(|(nr, k)| sichtbar(*nr) && enthaelt(&k.kasten, p, 0.0))
        .map_or(Treffer::Grund, |(nr, _)| Treffer::Knoten(nr))
}

/// Die Knoten, deren Kasten der Rahmen von `a` nach `b` (Lage) schneidet.
#[must_use]
pub fn im_rahmen(
    lage: &Ebenenlage,
    a: Lagepunkt,
    b: Lagepunkt,
    sichtbar: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let rahmen = protokoll::Kasten {
        x: a.x.min(b.x),
        y: a.y.min(b.y),
        breite: (a.x - b.x).abs(),
        hoehe: (a.y - b.y).abs(),
    };
    lage.knoten
        .iter()
        .enumerate()
        .filter(|(nr, k)| sichtbar(*nr) && super::geometrie::schneidet(&k.kasten, &rahmen))
        .map(|(nr, _)| nr)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{DateiPfad, EbenenAnfrage, Ebenenwahl};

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
    fn knoten_griff_und_grund() {
        let l = lage();
        assert_eq!(l.knoten.len(), 3);
        let k = &l.knoten.first().unwrap().kasten;
        let mitte = punkt(k.x + k.breite / 2.0, k.y + k.hoehe / 2.0);
        assert_eq!(treffer(&l, mitte, 1.0, false, |_| true), Treffer::Knoten(0));
        // Ausgeblendet trifft man nicht.
        assert_eq!(treffer(&l, mitte, 1.0, false, |n| n != 0), Treffer::Grund);
        let griff = anfasser(&l, 0).unwrap();
        assert_eq!(
            treffer(&l, griff, 1.0, true, |_| true),
            Treffer::Anfasser(0)
        );
        assert_eq!(treffer(&l, griff, 1.0, false, |_| true), Treffer::Knoten(0));
        let weit = punkt(k.x - 1000.0, k.y - 1000.0);
        assert_eq!(treffer(&l, weit, 1.0, true, |_| true), Treffer::Grund);
        let alle = im_rahmen(&l, punkt(-1e5, -1e5), punkt(1e5, 1e5), |_| true);
        assert_eq!(alle, vec![0, 1, 2]);
        assert!(im_rahmen(&l, weit, weit, |_| true).is_empty());
    }

    #[test]
    fn nadel_nur_an_gewaehlten_festen_knoten() {
        let mut l = lage();
        let ecke = nadelplatz(&l.knoten[0].kasten);
        let wahl = std::collections::BTreeSet::from([0]);
        assert_eq!(nadel_bei(&l, &wahl, ecke, 1.0), None);
        l.knoten[0].platz_fest = true;
        assert_eq!(nadel_bei(&l, &wahl, ecke, 1.0), Some(0));
        assert_eq!(
            nadel_bei(&l, &std::collections::BTreeSet::new(), ecke, 1.0),
            None
        );
    }

    #[test]
    fn zeile_einer_tabellenspalte_aus_dem_lagepunkt() {
        let k = protokoll::Kasten {
            x: 100.0,
            y: 50.0,
            breite: 160.0,
            hoehe: 120.0,
        };
        let auf = |c: usize| punkt(130.0, 50.0 + protokoll::spaltenzeile_dy(c));
        // Die Mitte der Zeile jeder Spalte trifft ihre Spalte, Name und Wahl darüber keine.
        for c in 0..3 {
            assert_eq!(tabellenzeile(&k, auf(c), 3), Some(c));
        }
        assert_eq!(tabellenzeile(&k, punkt(130.0, 50.0 + 20.0), 3), None);
        // Unter der letzten Spalte und neben dem Kasten auch nicht.
        assert_eq!(tabellenzeile(&k, auf(3), 3), None);
        assert_eq!(
            tabellenzeile(&k, punkt(90.0, 50.0 + protokoll::spaltenzeile_dy(0)), 3),
            None
        );
    }
}
