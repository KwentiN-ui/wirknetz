//! Anschlüsse mit Art und Knoten beim Bauen ([`crate::anschlussart`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{Ausdruck, Inhalt, ModellBauer, ModellFehler};
use crate::anschlussart::{Anschlussart, Buendel, Knoten, Vereinigung};
use crate::id::{BlockId, GroesseId};

impl ModellBauer {
    /// Legt einen Anschluss mit Art an: je Glied eine Größe `name.glied`, die ein Anschluss
    /// des Bausteins ist. Den Namen hat der Leser geprüft. Gibt den Platz des Bündels.
    ///
    /// # Errors
    /// Der Name ist schon eine Größe oder ein Anschluss; zu viele Größen.
    pub(crate) fn buendel_anlegen(
        &mut self,
        name: &str,
        art: &Arc<Anschlussart>,
        beschreibung: Option<crate::mehrsprachig::Beschreibung>,
    ) -> Result<usize, ModellFehler> {
        if self.modell.groesse_namen.contains_key(name) || self.buendel_platz(name).is_some() {
            return Err(ModellFehler::DoppelteGroesse {
                name: name.to_owned(),
            });
        }
        let mut glieder = Vec::with_capacity(art.glieder().len());
        for glied in art.glieder() {
            let groesse = glied
                .groesse()
                .umbenannt(format!("{name}.{}", glied.name()))
                .mit_anschluss(true);
            let id = self.groesse_anlegen(groesse, None)?;
            // Ein Glied über einer geteilten Laufgröße ist hier ein Verlauf über ihr.
            if let Some(lauf) = glied.lauf() {
                let x = self.geteilter_lauf(lauf, lauf.groesse().name())?;
                self.feld(id, x)?;
            }
            glieder.push(id);
        }
        let platz = self.modell.buendel.len();
        self.modell.buendel_namen.insert(name.to_owned(), platz);
        self.modell.buendel.push(Buendel {
            name: name.to_owned(),
            art: Arc::clone(art),
            glieder,
            teil: None,
            verbunden: false,
            beschreibung,
            an: None,
        });
        Ok(platz)
    }

    /// Der Platz des Bündels mit diesem (gefalteten) Pfadnamen.
    pub(crate) fn buendel_platz(&self, name: &str) -> Option<usize> {
        self.modell.buendel_namen.get(name).copied()
    }

    /// Das Bündel an einem Platz.
    pub(crate) fn buendel_an(&self, platz: usize) -> Option<&Buendel<crate::id::Modellebene>> {
        self.modell.buendel.get(platz)
    }

    /// Merkt eine Verbindung zweier Bündel; die Knoten entstehen mit
    /// [`Self::knoten_absenken`].
    pub(crate) fn verbinde(&mut self, a: usize, b: usize) {
        self.modell.verbindungen.push((a, b));
    }

    /// Bildet aus den gemerkten Verbindungen die Knoten dieser Ebene: Die Glieder ohne
    /// Fluss sind schon dieselbe Größe (die Übergabe hat sie gleichgesetzt); je Flussglied
    /// entsteht ein innerer Block "Summe null". Ein eigener Anschluss (im Baustein) zählt
    /// mit umgekehrtem Vorzeichen. Danach sind die beteiligten Anschlüsse der Teile
    /// verbunden.
    ///
    /// # Errors
    /// Ein Block lässt sich nicht anlegen (kommt bei gleicher Art nicht vor).
    pub(crate) fn knoten_absenken(&mut self) -> Result<(), ModellFehler> {
        let verbindungen = std::mem::take(&mut self.modell.verbindungen);
        if verbindungen.is_empty() {
            return Ok(());
        }
        let mut vereinigung = Vereinigung::neu(self.modell.buendel.len());
        for (a, b) in &verbindungen {
            vereinigung.vereinige(*a, *b);
            // Gemerkt wird (außen, innen): Das Teil von `b` nennt `a` in seiner Zeile.
            let an = self.modell.buendel.get(*a).map(|x| x.name.clone());
            if let Some(innen) = self.modell.buendel.get_mut(*b) {
                innen.an = an;
            }
        }
        // Je Wurzel die Plätze im Knoten, in der Reihenfolge des Anlegens.
        let mut knoten: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (a, b) in &verbindungen {
            for platz in [*a, *b] {
                let liste = knoten.entry(vereinigung.wurzel(platz)).or_default();
                if !liste.contains(&platz) {
                    liste.push(platz);
                }
            }
        }
        for plaetze in knoten.values_mut() {
            plaetze.sort_unstable();
        }
        for plaetze in knoten.values() {
            self.lege_knoten_an(plaetze)?;
        }
        Ok(())
    }

    /// Die Blöcke eines Knotens aus den Bündeln an `plaetze` (aufsteigend).
    fn lege_knoten_an(&mut self, plaetze: &[usize]) -> Result<(), ModellFehler> {
        let teilnehmer: Vec<&Buendel<crate::id::Modellebene>> = plaetze
            .iter()
            .filter_map(|p| self.modell.buendel.get(*p))
            .collect();
        // Der Name des Knotens: der erste Anschluss eines Teils. Ein eigener Anschluss des
        // Bausteins hieße außen wie der Knoten, an dem das Teil hängt.
        let Some(erster) = teilnehmer
            .iter()
            .find(|b| b.teil.is_some())
            .or_else(|| teilnehmer.first())
        else {
            return Ok(());
        };
        let art = Arc::clone(&erster.art);
        let beschrieben = Knoten {
            name: erster.name.clone(),
            teilnehmer: teilnehmer
                .iter()
                .map(|b| (b.name.clone(), b.teil.is_none()))
                .collect(),
        };
        // Je Flussglied die Summe: Teile mit +, der eigene Anschluss mit −.
        let mut summen: Vec<(String, Ausdruck)> = Vec::new();
        for (k, glied) in art.glieder().iter().enumerate() {
            if !glied.ist_fluss() {
                continue;
            }
            let mut summe: Option<Ausdruck> = None;
            for b in &teilnehmer {
                let Some(&g) = b.glieder.get(k) else { continue };
                let term = Ausdruck::Groesse(g);
                let durchgereicht = b.teil.is_none();
                summe = Some(match (summe, durchgereicht) {
                    (None, false) => term,
                    (None, true) => Ausdruck::Neg(Box::new(term)),
                    (Some(s), false) => Ausdruck::Add(Box::new(s), Box::new(term)),
                    (Some(s), true) => Ausdruck::Sub(Box::new(s), Box::new(term)),
                });
            }
            if let Some(summe) = summe {
                summen.push((format!("{}.{}", erster.name, glied.name()), summe));
            }
        }
        for platz in plaetze {
            if let Some(b) = self.modell.buendel.get_mut(*platz)
                && b.teil.is_some()
            {
                b.verbunden = true;
            }
        }
        for (name, summe) in summen {
            let id: BlockId = self.block_geprueft(
                name,
                Inhalt::Gleichung {
                    links: summe,
                    rechts: Ausdruck::Zahl(0.0),
                },
            )?;
            self.modell.knoten.insert(id, beschrieben.clone());
        }
        Ok(())
    }

    /// Übernimmt die Bündel und Knoten einer Vorlage beim Einsetzen des Teils `teil`:
    /// Namen mit der Vorsilbe, Kennungen über `groesse`, `teil_von` und `block`. Gibt den
    /// Platz des ersten übernommenen Bündels.
    pub(crate) fn uebernimm_buendel(
        &mut self,
        netz: &super::Modell<crate::id::Bausteinebene>,
        praefix: &str,
        groesse: &dyn Fn(GroesseId<crate::id::Bausteinebene>) -> Option<GroesseId>,
        teil_von: &dyn Fn(Option<crate::id::TeilId<crate::id::Bausteinebene>>) -> crate::id::TeilId,
        block: &dyn Fn(BlockId<crate::id::Bausteinebene>) -> Option<BlockId>,
    ) -> Result<usize, ModellFehler> {
        let erster = self.modell.buendel.len();
        for b in &netz.buendel {
            let mut neu = b
                .umbenannt(
                    super::pfadname(praefix, &b.name),
                    groesse,
                    Some(teil_von(b.teil)),
                )
                .ok_or(ModellFehler::ZuVieleEintraege)?;
            neu.an = b.an.as_deref().map(|an| super::pfadname(praefix, an));
            self.modell
                .buendel_namen
                .insert(neu.name.clone(), self.modell.buendel.len());
            self.modell.buendel.push(neu);
        }
        for (lokal, k) in &netz.knoten {
            if let Some(id) = block(*lokal) {
                self.modell.knoten.insert(id, k.mit_vorsilbe(praefix));
            }
        }
        Ok(erster)
    }
}
