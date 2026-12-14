//! Absenken von Kennzahlen und laufenden Integralen auf innere Größen (M28 Teil C).
//!
//! Der Löser für Verläufe kennt in Feldblöcken nur Verläufe und gewöhnliche Größen. Steht
//! dort eine Zahl aus einem Verlauf (`der(w) = phi*max(V)/V0`), wird sie eine innere Größe
//! mit eigenem Block (`max(V) = max(V)`); die Struktur zählt sie wie jede Unbekannte mit
//! Bedingung. Ebenso eine Kennzahl in einer anderen (`max(w - w(L))`). Ein laufendes
//! Integral `integral(q, a, x)` wird ein innerer Verlauf `I` mit `der(I) = q` und
//! `I(a) = 0`.
//!
//! Innere Größen und Blöcke tragen den Text ihrer Formel als Namen, stehen nicht im Bild
//! der Ebene und nicht im geschriebenen Text; gleiche Formeln teilen sich eine Größe.

use crate::ausdruck::{Ausdruck, Feldknoten, Ordnung};
use crate::einheit::{self, Unstimmigkeit};
use crate::feld::{Blockart, Feldrolle};
use crate::id::{BlockId, GroesseId};

use super::{Groesse, Inhalt, ModellBauer, ModellFehler};

/// Was an einem Knoten abgesenkt wird.
enum Senke {
    /// Eine Zahl aus einem Verlauf: innere Größe mit Block `k = Knoten`.
    Zahl,
    /// `integral(q, a, x)`: innerer Verlauf mit `der(I) = q`, `I(a) = 0`.
    Laufend {
        lauf: GroesseId,
        integrand: Ausdruck,
        unten: Ausdruck,
    },
}

/// Kinder eines Ausdrucks zum Ändern.
pub(super) fn kinder_mut(a: &mut Ausdruck) -> Vec<&mut Ausdruck> {
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => Vec::new(),
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            vec![&mut **x]
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => vec![&mut **x, &mut **y],
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => vec![&mut **links, &mut **rechts, &mut **dann, &mut **sonst],
        Ausdruck::Feld(k) => k.teile_mut(),
    }
}

/// Ohne Umrechnung: der innere Ausdruck.
fn roh(a: &Ausdruck) -> &Ausdruck {
    match a {
        Ausdruck::Umgerechnet { innen, .. } => roh(innen),
        andere => andere,
    }
}

impl ModellBauer {
    /// Die Laufgröße, wenn `a` sie allein ist.
    fn laufgroesse(&self, a: &Ausdruck) -> Option<GroesseId> {
        match roh(a) {
            Ausdruck::Groesse(g) => match self.modell.laeufe.rolle(*g) {
                Some(Feldrolle::Laufgroesse(_)) => Some(*g),
                _ => None,
            },
            _ => None,
        }
    }

    /// Was an diesem Knoten abgesenkt wird; `None` für Ableitungen und Sprünge.
    fn senke_art(&self, k: &Feldknoten) -> Option<Senke> {
        match k {
            Feldknoten::Integral {
                verlauf,
                grenzen: Some((unten, oben)),
            } => match self.laufgroesse(oben) {
                Some(lauf) => Some(Senke::Laufend {
                    lauf,
                    integrand: verlauf.clone(),
                    unten: unten.clone(),
                }),
                None => Some(Senke::Zahl),
            },
            Feldknoten::Stelle { .. }
            | Feldknoten::Kennwert { .. }
            | Feldknoten::Integral { grenzen: None, .. }
            | Feldknoten::Erste { .. } => Some(Senke::Zahl),
            Feldknoten::Ableitung { .. } | Feldknoten::Sprung { .. } => None,
        }
    }

    /// Ob der Block ohne seine Zahlen aus Verläufen für alle Stellen gilt.
    fn ist_feldblock(&self, inhalt: &Inhalt) -> bool {
        let mut probe = inhalt.clone();
        if let Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } =
            &mut probe
        {
            for seite in [links, rechts] {
                self.platzhalter(seite);
            }
        }
        let laeufe = &self.modell.laeufe;
        matches!(
            crate::feld::blockart(&probe, &|g| laeufe.rolle(g), &|g| format!("{g:?}")),
            Ok(Blockart::Feldblock(_))
        )
    }

    /// Ersetzt Zahlen aus Verläufen durch `1` und laufende Integrale durch die Laufgröße.
    fn platzhalter(&self, a: &mut Ausdruck) {
        if let Ausdruck::Feld(k) = a {
            match self.senke_art(k) {
                Some(Senke::Zahl) => {
                    *a = Ausdruck::Zahl(1.0);
                    return;
                }
                Some(Senke::Laufend { lauf, .. }) => {
                    *a = Ausdruck::Groesse(lauf);
                    return;
                }
                None => {}
            }
        }
        for kind in kinder_mut(a) {
            self.platzhalter(kind);
        }
    }

    /// Senkt die Zahlen aus Verläufen in einem Feldblock und Kennzahlen in Kennzahlen ab.
    pub(super) fn senke(&mut self, inhalt: Inhalt) -> Result<Inhalt, ModellFehler> {
        if self.modell.laeufe.is_empty() {
            return Ok(inhalt);
        }
        let feldblock = self.ist_feldblock(&inhalt);
        let mut inhalt = inhalt;
        if let Inhalt::Gleichung { links, rechts } | Inhalt::Ungleichung { links, rechts } =
            &mut inhalt
        {
            self.senke_in(links, feldblock, false)?;
            self.senke_in(rechts, feldblock, false)?;
        }
        Ok(inhalt)
    }

    fn senke_in(
        &mut self,
        a: &mut Ausdruck,
        feldblock: bool,
        in_kennzahl: bool,
    ) -> Result<(), ModellFehler> {
        if let Ausdruck::Feld(k) = a {
            match self.senke_art(k) {
                Some(Senke::Laufend {
                    lauf,
                    integrand,
                    unten,
                }) => {
                    let id = self.laufendes_integral(a, lauf, integrand, &unten)?;
                    *a = Ausdruck::Groesse(id);
                    return Ok(());
                }
                Some(Senke::Zahl) if feldblock || in_kennzahl => {
                    let id = self.innere_zahl(a)?;
                    *a = Ausdruck::Groesse(id);
                    return Ok(());
                }
                Some(Senke::Zahl) | None => {
                    for kind in k.teile_mut() {
                        self.senke_in(kind, false, true)?;
                    }
                    return Ok(());
                }
            }
        }
        for kind in kinder_mut(a) {
            self.senke_in(kind, feldblock, in_kennzahl)?;
        }
        Ok(())
    }

    /// Name eines Ausdrucks im Text.
    fn text(&self, a: &Ausdruck) -> String {
        let groessen = &self.modell.groessen;
        let name = |g: GroesseId| groessen.get(g).map(Groesse::name);
        a.schreibe(&name).to_string()
    }

    /// Einheit (SI-Basisform) eines Ausdrucks.
    fn si_einheit(&self, name: &str, a: &Ausdruck) -> Result<String, ModellFehler> {
        let groessen = &self.modell.groessen;
        let einheit = |g: GroesseId| groessen.get(g).and_then(Groesse::gelesene_einheit);
        let namen = |g: GroesseId| groessen.get(g).map(Groesse::name);
        let laeufe = &self.modell.laeufe;
        let lauf = |g: GroesseId| {
            let l = laeufe.rolle(g)?.lauf();
            laeufe.lauf(l).map(crate::feld::Lauf::groesse)
        };
        let pruefer = einheit::Pruefer {
            einheit: &einheit,
            name: &namen,
            lauf: &lauf,
        };
        let fehler = |u| ModellFehler::DimensionUnstimmig {
            block: name.to_owned(),
            fall: None,
            unstimmigkeit: Box::new(u),
        };
        let dim = pruefer.dimension(a).map_err(fehler)?;
        let text = dim.map_or_else(|| "1".to_owned(), |d| d.basisform());
        einheit::lies(&text).map_err(|_| fehler(Unstimmigkeit::ZuGross))?;
        Ok(text)
    }

    /// Eine schon abgesenkte innere Größe dieses Namens.
    fn vorhandene_innere(&self, name: &str) -> Option<GroesseId> {
        let id = *self.modell.groesse_namen.get(name)?;
        self.modell
            .groessen
            .get(id)
            .is_some_and(Groesse::ist_innen)
            .then_some(id)
    }

    /// Legt einen inneren Block an (durch [`Self::block_geprueft`], also selbst wieder
    /// abgesenkt) und merkt ihn als abgesenkt.
    fn innerer_block(&mut self, name: String, inhalt: Inhalt) -> Result<BlockId, ModellFehler> {
        let id = self.block_geprueft(name, inhalt)?;
        self.modell.abgesenkt.insert(id);
        Ok(id)
    }

    /// Innere Größe `k` mit Block `k = knoten`.
    fn innere_zahl(&mut self, knoten: &Ausdruck) -> Result<GroesseId, ModellFehler> {
        let name = self.text(knoten);
        if let Some(id) = self.vorhandene_innere(&name) {
            return Ok(id);
        }
        let einheit = self.si_einheit(&name, knoten)?;
        let id = self.innengroesse(Groesse::neu(name.clone(), einheit))?;
        self.innerer_block(
            name,
            Inhalt::Gleichung {
                links: Ausdruck::Groesse(id),
                rechts: knoten.clone(),
            },
        )?;
        Ok(id)
    }

    /// Innerer Verlauf `I` mit `der(I) = q` und `I(a) = 0`.
    fn laufendes_integral(
        &mut self,
        knoten: &Ausdruck,
        lauf: GroesseId,
        integrand: Ausdruck,
        unten: &Ausdruck,
    ) -> Result<GroesseId, ModellFehler> {
        let name = self.text(knoten);
        if let Some(id) = self.vorhandene_innere(&name) {
            return Ok(id);
        }
        let einheit = self.si_einheit(&name, knoten)?;
        let id = self.innengroesse(Groesse::neu(name.clone(), einheit))?;
        self.feld(id, lauf)?;
        let ordnung = Ordnung::neu(1).ok_or(ModellFehler::ZuVieleEintraege)?;
        let ableitung = Ausdruck::Feld(Box::new(Feldknoten::Ableitung {
            feld: id,
            ordnung,
            nach: None,
        }));
        self.innerer_block(
            format!("der({name})"),
            Inhalt::Gleichung {
                links: ableitung,
                rechts: integrand,
            },
        )?;
        let anfang = Ausdruck::Feld(Box::new(Feldknoten::Stelle {
            verlauf: Ausdruck::Groesse(id),
            an: unten.clone(),
        }));
        let unten_text = self.text(unten);
        self.innerer_block(
            format!("{name}({unten_text})"),
            Inhalt::Gleichung {
                links: anfang,
                rechts: Ausdruck::Zahl(0.0),
            },
        )?;
        Ok(id)
    }
}
