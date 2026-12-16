//! Ableitungen von Verläufen, die eine Formel gibt (A4 Teil 3).
//!
//! `der(f)` und `der(f, 2)` eines Verlaufs, der durch genau eine Gleichung `f = Formel`
//! oder einen Fallblock gegeben ist (auch die inneren Verläufe der Abtastfunktionen wie
//! `ray(S, M, phi)`), wird ein innerer Verlauf `der(f)` mit eigenem Block: die Formel,
//! symbolisch nach der Laufgröße abgeleitet, je Fall. Andere Verläufe in der Formel gehen
//! per Kettenregel als ihre eigene Ableitung ein (selbst so ein innerer Verlauf, oder
//! `der(g)` für einen Verlauf, den eine Differenzialgleichung gibt). Wo eine Formel
//! Stellen- oder Kennwerte enthält, bleibt es bei der Ableitung des Lösers.
//!
//! Das Ableiten geschieht beim Fertigstellen, vor dem Umrechnen in SI: Die Formeln stehen
//! noch in den Größen selbst, die Ableitung ist die der physikalischen Größe nach der
//! Laufgröße, und der innere Verlauf hat die SI-Einheit von `f` durch `x^n`.

use std::collections::HashMap;

use crate::ausdruck::{Ausdruck, Feldknoten, Ordnung};
use crate::fall::Faelle;
use crate::feld::Feldrolle;
use crate::id::{BlockId, GroesseId};

use super::absenken::kinder_mut;
use super::{Groesse, Inhalt, ModellBauer, ModellFehler};

/// Wie ein Verlauf durch Formeln gegeben ist.
#[derive(Clone)]
enum Formel {
    Eine(Ausdruck),
    Faelle(Faelle),
}

/// Ein Verlauf mit Fällen, von dem `der` gebraucht wird: Nach dem Lösen darf er an den
/// Grenzen der Fälle nicht springen, sonst gäbe es keine Ableitung.
#[derive(Debug, Clone)]
pub(crate) struct FormelAbleitung {
    pub(crate) feld: GroesseId,
    pub(crate) lauf: GroesseId,
    /// Der Block mit den Fällen.
    pub(crate) block: BlockId,
}

/// Was beim Ableiten bekannt ist.
#[derive(Default)]
struct Stand {
    /// Verläufe, die allein eine Formel gibt (auch die schon abgeleiteten).
    formeln: HashMap<GroesseId, Formel>,
    /// Der Block, in dem ein solcher Verlauf von Hand steht.
    bloecke: HashMap<GroesseId, BlockId>,
    /// Zu `(f, n)` der innere Verlauf `der(f, n)`.
    abgeleitet: HashMap<(GroesseId, u8), GroesseId>,
    /// Zu einem inneren Verlauf sein `(f, n)`.
    herkunft: HashMap<GroesseId, (GroesseId, u8)>,
}

impl ModellBauer {
    /// Ersetzt `der(f, n)` von Verläufen mit Formel durch innere Verläufe (siehe oben).
    pub(super) fn ableiten_algebraisch(&mut self) {
        if self.modell.laeufe.is_empty() {
            return;
        }
        let (formeln, bloecke) = self.algebraische_verlaeufe();
        let mut stand = Stand {
            formeln,
            bloecke,
            ..Stand::default()
        };
        if stand.formeln.is_empty() {
            return;
        }
        let ids: Vec<_> = self.modell.bloecke.iter().map(|(id, _)| id).collect();
        for id in ids {
            let Some(block) = self.modell.bloecke.get(id) else {
                continue;
            };
            let mut inhalt = block.inhalt.clone();
            let mut geaendert = false;
            for formel in super::zeit::formeln_mut(&mut inhalt) {
                geaendert |= self.ersetze_ableitungen(formel, &mut stand);
            }
            if geaendert && let Some(block) = self.modell.bloecke.get_mut(id) {
                block.inhalt = inhalt;
            }
        }
    }

    /// Die Verläufe mit genau einem Block `f = Formel` (oder Fällen mit `f` links), ohne
    /// Teile über Verläufe in der Formel und ohne `f` darin.
    fn algebraische_verlaeufe(&self) -> (HashMap<GroesseId, Formel>, HashMap<GroesseId, BlockId>) {
        let mut gefunden: HashMap<GroesseId, Vec<(BlockId, Formel)>> = HashMap::new();
        let ist_feld = |a: &Ausdruck| match a {
            Ausdruck::Groesse(g) => {
                matches!(self.modell.laeufe.rolle(*g), Some(Feldrolle::Feld(_))).then_some(*g)
            }
            _ => None,
        };
        for (id, block) in self.modell.bloecke.iter() {
            match &block.inhalt {
                Inhalt::Gleichung { links, rechts } => {
                    if let Some(f) = ist_feld(links) {
                        gefunden
                            .entry(f)
                            .or_default()
                            .push((id, Formel::Eine(rechts.clone())));
                    }
                }
                Inhalt::Faelle(faelle) => {
                    let ziele: Vec<_> = faelle
                        .faelle()
                        .iter()
                        .map(|f| ist_feld(f.links()))
                        .collect();
                    if let Some(Some(f)) = ziele.first().copied()
                        && ziele.iter().all(|z| *z == Some(f))
                    {
                        gefunden
                            .entry(f)
                            .or_default()
                            .push((id, Formel::Faelle(faelle.clone())));
                    }
                }
                _ => {}
            }
        }
        let mut kandidaten: HashMap<GroesseId, (BlockId, Formel)> = gefunden
            .into_iter()
            .filter_map(|(f, mut formeln)| {
                if formeln.len() != 1 {
                    return None;
                }
                let (block, formel) = formeln.pop()?;
                let rein = |a: &Ausdruck| !a.hat_feldknoten() && a.vorkommen(f) == 0;
                let ok = match &formel {
                    Formel::Eine(a) => rein(a),
                    Formel::Faelle(fs) => fs.faelle().iter().all(|fall| rein(fall.rechts())),
                };
                ok.then_some((f, (block, formel)))
            })
            .collect();
        // Nur wenn jeder Verlauf in der Formel selbst so gegeben ist (die Laufgröße zählt
        // nicht): Ein Verlauf, den eine Differenzialgleichung oder ein Anschluss bestimmt,
        // bleibt beim Löser (`u = a.v - b.v`, `C*der(u) = i`).
        loop {
            let ungeeignet: Vec<GroesseId> = kandidaten
                .iter()
                .filter(|(_, (_, formel))| {
                    let rechte: Vec<&Ausdruck> = match formel {
                        Formel::Eine(a) => vec![a],
                        Formel::Faelle(fs) => {
                            fs.faelle().iter().map(crate::fall::Fall::rechts).collect()
                        }
                    };
                    rechte.iter().flat_map(|a| a.groessen()).any(|q| {
                        matches!(self.modell.laeufe.rolle(q), Some(Feldrolle::Feld(_)))
                            && !kandidaten.contains_key(&q)
                    })
                })
                .map(|(f, _)| *f)
                .collect();
            if ungeeignet.is_empty() {
                break;
            }
            for f in ungeeignet {
                kandidaten.remove(&f);
            }
        }
        let bloecke = kandidaten.iter().map(|(f, (b, _))| (*f, *b)).collect();
        let formeln = kandidaten.into_iter().map(|(f, (_, x))| (f, x)).collect();
        (formeln, bloecke)
    }

    /// Ersetzt in `a` jede Ableitung eines Verlaufs mit Formel. `true`, wenn etwas
    /// ersetzt wurde.
    fn ersetze_ableitungen(&mut self, a: &mut Ausdruck, stand: &mut Stand) -> bool {
        let mut geaendert = false;
        for kind in kinder_mut(a) {
            geaendert |= self.ersetze_ableitungen(kind, stand);
        }
        if let Ausdruck::Feld(k) = a
            && let Feldknoten::Ableitung { feld, ordnung, .. } = &**k
            && stand.formeln.contains_key(feld)
            && let Ok(id) = self.ableiten_n(*feld, ordnung.get(), stand)
        {
            *a = Ausdruck::Groesse(id);
            geaendert = true;
        }
        geaendert
    }

    /// Der innere Verlauf `der(f, n)`, angelegt beim ersten Gebrauch.
    #[expect(
        clippy::many_single_char_names,
        reason = "f, n, x, l wie in der Rechnung"
    )]
    fn ableiten_n(
        &mut self,
        f: GroesseId,
        n: u8,
        stand: &mut Stand,
    ) -> Result<GroesseId, ModellFehler> {
        if let Some(id) = stand.abgeleitet.get(&(f, n)) {
            return Ok(*id);
        }
        let Some(Feldrolle::Feld(l)) = self.modell.laeufe.rolle(f) else {
            return Err(ModellFehler::ZuVieleEintraege);
        };
        let x = self
            .modell
            .laeufe
            .lauf(l)
            .map(crate::feld::Lauf::groesse)
            .ok_or(ModellFehler::ZuVieleEintraege)?;
        // Die Formel des Verlaufs davor (`f` selbst für `n = 1`).
        let davor = if n == 1 {
            f
        } else {
            self.ableiten_n(f, n - 1, stand)?
        };
        let formel = stand.formeln.get(&davor).cloned();
        let formel = formel.ok_or(ModellFehler::ZuVieleEintraege)?;
        let name_f = self
            .modell
            .groessen
            .get(f)
            .map(Groesse::name)
            .ok_or(ModellFehler::ZuVieleEintraege)?
            .to_owned();
        let name = if n == 1 {
            format!("der({name_f})")
        } else {
            format!("der({name_f}, {n})")
        };
        if let Some(id) = self.vorhandene_innere(&name) {
            stand.abgeleitet.insert((f, n), id);
            return Ok(id);
        }
        let quotient = Ausdruck::Div(
            Box::new(Ausdruck::Groesse(f)),
            Box::new(Ausdruck::Pot(
                Box::new(Ausdruck::Groesse(x)),
                Box::new(Ausdruck::Zahl(f64::from(n))),
            )),
        );
        let einheit = self.si_einheit(&name, &quotient)?;
        let id = self.innengroesse(Groesse::neu(name.clone(), einheit))?;
        self.feld(id, x)?;
        stand.abgeleitet.insert((f, n), id);
        stand.herkunft.insert(id, (f, n));
        if n == 1
            && matches!(formel, Formel::Faelle(_))
            && let Some(block) = stand.bloecke.get(&f)
        {
            self.modell.formelableitungen.push(FormelAbleitung {
                feld: f,
                lauf: x,
                block: *block,
            });
        }
        let neue = match formel {
            Formel::Eine(a) => Formel::Eine(self.nach_laufgroesse(&a, x, stand)?),
            Formel::Faelle(fs) => Formel::Faelle(fs.mit_gleichungen(|fall| {
                Ok::<_, ModellFehler>((
                    Ausdruck::Groesse(id),
                    self.nach_laufgroesse(fall.rechts(), x, stand)?,
                ))
            })?),
        };
        let inhalt = match &neue {
            Formel::Eine(a) => Inhalt::Gleichung {
                links: Ausdruck::Groesse(id),
                rechts: a.clone(),
            },
            Formel::Faelle(fs) => Inhalt::Faelle(fs.clone()),
        };
        stand.formeln.insert(id, neue);
        let block = self.block_anlegen(name, inhalt, None, false)?;
        self.modell.abgesenkt.insert(block);
        Ok(id)
    }

    /// Die Ableitung von `a` nach der Laufgröße `x`: Summe über alle Größen in `a`, die
    /// von `x` abhängen, aus der partiellen Ableitung mal der Ableitung der Größe.
    fn nach_laufgroesse(
        &mut self,
        a: &Ausdruck,
        x: GroesseId,
        stand: &mut Stand,
    ) -> Result<Ausdruck, ModellFehler> {
        let mut summe: Option<Ausdruck> = None;
        for q in a.groessen() {
            let dq = if q == x {
                None
            } else {
                match self.modell.laeufe.rolle(q) {
                    Some(Feldrolle::Feld(_)) => Some(self.ableitung_des_verlaufs(q, stand)?),
                    _ => continue,
                }
            };
            let teil = a.ableitung(q);
            if matches!(teil, Ausdruck::Zahl(z) if z == 0.0) {
                continue;
            }
            let term = match dq {
                None => teil,
                Some(d) => Ausdruck::Mul(Box::new(teil), Box::new(d)),
            };
            summe = Some(match summe {
                None => term,
                Some(s) => Ausdruck::Add(Box::new(s), Box::new(term)),
            });
        }
        Ok(summe.unwrap_or(Ausdruck::Zahl(0.0)).vereinfacht())
    }

    /// Die Ableitung eines Verlaufs in einer Formel: der innere Verlauf, wenn eine Formel
    /// ihn gibt, sonst `der(q)` des Lösers.
    fn ableitung_des_verlaufs(
        &mut self,
        q: GroesseId,
        stand: &mut Stand,
    ) -> Result<Ausdruck, ModellFehler> {
        let (quelle, n) = stand.herkunft.get(&q).copied().unwrap_or((q, 0));
        if stand.formeln.contains_key(&quelle) || n > 0 {
            let id = self.ableiten_n(quelle, n + 1, stand)?;
            return Ok(Ausdruck::Groesse(id));
        }
        let ordnung = Ordnung::neu(1).ok_or(ModellFehler::ZuVieleEintraege)?;
        Ok(Ausdruck::Feld(Box::new(Feldknoten::Ableitung {
            feld: q,
            ordnung,
            nach: None,
        })))
    }
}
