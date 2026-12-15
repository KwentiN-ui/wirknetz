//! Freiheitsgrade eines Werkzeugs: welche inneren Unbekannten seine Gleichungen noch frei
//! lassen und welche Gleichungen von früheren abhängen (überbestimmt oder doppelt).
//!
//! Die Gleichungen eines Werkzeugs haben die Form `g(innen) = h(Modell)`: Ihre Ableitung
//! nach den inneren Unbekannten hängt nicht von den Werten des Modells ab. Der Rang der
//! Jacobi-Matrix an der Zeichenlage sagt deshalb für jede Belegung des Modells, was frei
//! bleibt. Gezählt wird mit Gauß-Jordan, Zeile für Zeile in der Reihenfolge der
//! Gleichungen: Eine Zeile, die die früheren schon aufspannen, ist abhängig. Eine
//! Unbekannte ist frei, wenn ein Vektor des Kerns sie bewegt.

use crate::ausdruck::Ausdruck;
use crate::id::{BlockId, GroesseId};
use crate::modell::{Groesse, Inhalt, Modell};
use crate::textstelle::Element;

use super::Werkzeugeintrag;

/// Unter diesem Betrag (nach Normierung jeder Zeile auf ihren größten Eintrag) gilt ein
/// Eintrag als null.
const NULL: f64 = 1e-9;

/// Was die Gleichungen eines Werkzeugs an der Zeichenlage festlegen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Werkzeugfreiheit {
    /// Die inneren Unbekannten, die sich noch bewegen lassen, in der Reihenfolge von
    /// [`Werkzeugeintrag::groessen`].
    pub freie: Vec<GroesseId>,
    /// Zahl der freien Richtungen (Unbekannte minus Rang).
    pub frei: usize,
    /// Die Blöcke, die von früheren Blöcken abhängen: überbestimmt (sie widersprechen ihnen
    /// oder wiederholen sie).
    pub abhaengige: Vec<BlockId>,
}

impl Werkzeugfreiheit {
    /// Ob das Werkzeug genau bestimmt ist.
    #[must_use]
    pub fn ist_bestimmt(&self) -> bool {
        self.frei == 0 && self.abhaengige.is_empty()
    }
}

impl Werkzeugeintrag {
    /// Die Freiheitsgrade dieses Werkzeugs an seiner Zeichenlage im Modell `modell`.
    #[must_use]
    pub fn freiheit(&self, modell: &Modell) -> Werkzeugfreiheit {
        let wert = |id: GroesseId| -> Option<f64> {
            Some(modell.groesse(id).and_then(Groesse::start).unwrap_or(1.0))
        };
        // Eine Bedingung, die an eine Größe des Modells gebunden ist (`distance A B = h`),
        // gibt keinen Wert vor: Die Größe lässt sich aus den übrigen berechnen. Sie zählt
        // deshalb nie als überbestimmt; feste Werte werden zuerst gezählt.
        let mut gebunden: Vec<BlockId> = Vec::new();
        let mut zeilen: Vec<(BlockId, Vec<f64>)> = Vec::new();
        let mut spaeter: Vec<(BlockId, Vec<f64>)> = Vec::new();
        for &b in &self.bloecke {
            let Some(Inhalt::Gleichung { links, rechts }) =
                modell.block(b).map(crate::modell::Block::inhalt)
            else {
                continue;
            };
            let rest = Ausdruck::Sub(Box::new(links.clone()), Box::new(rechts.clone()));
            let ist_gebunden = rest.groessen().iter().any(|g| !self.groessen.contains(g));
            let zeile: Vec<f64> = self
                .groessen
                .iter()
                .map(|&g| {
                    rest.ableitung(g)
                        .wert(&wert)
                        .filter(|x| x.is_finite())
                        .unwrap_or(0.0)
                })
                .collect();
            if ist_gebunden {
                gebunden.push(b);
                spaeter.push((b, zeile));
            } else {
                zeilen.push((b, zeile));
            }
        }
        zeilen.extend(spaeter);
        let (pivots, mut abhaengige) = gauss_jordan(zeilen, self.groessen.len());
        abhaengige.retain(|b| !gebunden.contains(b));
        let ist_pivot = |s: usize| pivots.iter().any(|(p, _)| *p == s);
        let freie_spalten: Vec<usize> = (0..self.groessen.len())
            .filter(|&s| !ist_pivot(s))
            .collect();
        let bewegt = |s: usize| -> bool {
            if freie_spalten.contains(&s) {
                return true;
            }
            pivots
                .iter()
                .find(|(p, _)| *p == s)
                .is_some_and(|(_, zeile)| {
                    freie_spalten
                        .iter()
                        .any(|&f| zeile.get(f).is_some_and(|x| x.abs() > NULL))
                })
        };
        Werkzeugfreiheit {
            freie: self
                .groessen
                .iter()
                .enumerate()
                .filter(|&(s, _)| bewegt(s))
                .map(|(_, &g)| g)
                .collect(),
            frei: freie_spalten.len(),
            abhaengige,
        }
    }

    /// Die Zeilen im Abschnitt (ab 0) der abhängigen Blöcke, ohne Doppelte, in der
    /// Reihenfolge von `freiheit.abhaengige`.
    #[must_use]
    pub fn abhaengige_zeilen(&self, freiheit: &Werkzeugfreiheit) -> Vec<usize> {
        let mut zeilen = Vec::new();
        for b in &freiheit.abhaengige {
            let zeile = self
                .bloecke
                .iter()
                .zip(&self.blockzeilen)
                .find(|(id, _)| *id == b)
                .and_then(|(_, z)| *z);
            if let Some(z) = zeile
                && !zeilen.contains(&z)
            {
                zeilen.push(z);
            }
        }
        zeilen
    }
}

impl Modell {
    /// Die Hinweise zu Werkzeugen, die noch frei beweglich oder überbestimmt sind.
    pub(crate) fn hinweise_an_werkzeugen(&self) -> Vec<crate::bild::Hinweis> {
        let mut hinweise = Vec::new();
        for eintrag in self.werkzeuge() {
            let freiheit = eintrag.freiheit(self);
            let name_stelle = eintrag
                .groessen
                .first()
                .and_then(|&g| self.stelle(Element::Groesse(g)))
                .map(|f| f.name);
            if freiheit.frei > 0
                && let Some(stelle) = name_stelle
            {
                hinweise.push(crate::bild::Hinweis {
                    stelle,
                    ursache: crate::bild::Hinweisursache::WerkzeugFrei {
                        werkzeug: eintrag.kopf.name.clone(),
                        frei: eintrag.block.freie_namen(eintrag, &freiheit, self),
                        anzahl: freiheit.frei,
                    },
                });
            }
            for &b in &freiheit.abhaengige {
                let (Some(block), Some(fundort)) = (self.block(b), self.stelle(Element::Block(b)))
                else {
                    continue;
                };
                let vorne = format!("{}: ", eintrag.kopf.name);
                let bedingung = block.name().strip_prefix(&vorne).unwrap_or(block.name());
                hinweise.push(crate::bild::Hinweis {
                    stelle: fundort.name,
                    ursache: crate::bild::Hinweisursache::WerkzeugUeberbestimmt {
                        werkzeug: eintrag.kopf.name.clone(),
                        bedingung: bedingung.to_owned(),
                    },
                });
            }
        }
        hinweise
    }
}

/// Reduziert die Zeilen nacheinander. Gibt die Basis (Pivotspalte, reduzierte Zeile) und
/// die Kennungen der abhängigen Zeilen zurück.
fn gauss_jordan<K: Copy>(
    zeilen: Vec<(K, Vec<f64>)>,
    spalten: usize,
) -> (Vec<(usize, Vec<f64>)>, Vec<K>) {
    let mut basis: Vec<(usize, Vec<f64>)> = Vec::new();
    let mut abhaengige = Vec::new();
    for (kennung, mut zeile) in zeilen {
        let groesste = zeile.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        if groesste <= 0.0 {
            abhaengige.push(kennung);
            continue;
        }
        for x in &mut zeile {
            *x /= groesste;
        }
        for (p, b) in &basis {
            let f = zeile.get(*p).copied().unwrap_or(0.0);
            if f != 0.0 {
                for (x, y) in zeile.iter_mut().zip(b) {
                    *x -= f * y;
                }
            }
        }
        let pivot = zeile
            .iter()
            .enumerate()
            .take(spalten)
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(s, x)| (s, *x));
        let Some((p, x)) = pivot.filter(|(_, x)| x.abs() > NULL) else {
            abhaengige.push(kennung);
            continue;
        };
        for y in &mut zeile {
            *y /= x;
        }
        for (_, b) in &mut basis {
            let f = b.get(p).copied().unwrap_or(0.0);
            if f != 0.0 {
                for (y, z) in b.iter_mut().zip(&zeile) {
                    *y -= f * z;
                }
            }
        }
        basis.push((p, zeile));
    }
    (basis, abhaengige)
}

#[cfg(test)]
mod tests {
    use super::gauss_jordan;

    #[test]
    fn rang_und_abhaengige() {
        let zeilen = vec![
            (0, vec![1.0, 0.0, 0.0]),
            (1, vec![0.0, 2.0, 2.0]),
            (2, vec![3.0, 4.0, 4.0]),
        ];
        let (basis, abhaengige) = gauss_jordan(zeilen, 3);
        assert_eq!(basis.len(), 2);
        assert_eq!(abhaengige, vec![2]);
    }
}
