//! Übergaben: welche Größen und Auswahlen ein Teil mit denen seiner Ebene gleichsetzt.
//!
//! Im Bild ist eine Übergabe `part s1: Stufe (n = n1)` die Linie vom Anschluss `n` des
//! Teils `s1` zur Größe `n1` der Ebene; hängen zwei Teile an derselben Größe, ist diese
//! Größe das Netz zwischen ihnen. [`Modell::uebergaben`] gibt beide Richtungen: je Teil
//! seine Übergaben als Paare von Kennungen mit der Stelle im Text, und je Größe der Ebene
//! die Teile und Größen, die an ihr hängen. Die Übergaben ändern
//! [`crate::quelltext::Quelltext::verbinde`], [`crate::quelltext::Quelltext::verbinde_teile`]
//! und [`crate::quelltext::Quelltext::trenne`].

use std::collections::HashMap;

use super::{Baustein, Modell, TypVec};
use crate::ausdruck::gefaltet;
use crate::id::{
    AuswahlId, BausteinId, Bausteinebene, Ebene, GroesseId, Kennung, Modellebene, TeilId,
};
use crate::textstelle::Stelle;

/// Was übergeben wird: eine Größe oder eine Auswahl (auch ein Katalog) der Ebene `E`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Uebergeben<E: Ebene> {
    /// Eine Größe.
    Groesse(GroesseId<E>),
    /// Eine Auswahl oder ein Katalog.
    Auswahl(AuswahlId<E>),
}

/// Eine Übergabe eines Teils: das Paar `innen = außen` seiner Zeile `part`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Uebergabe<E: Ebene = Modellebene> {
    /// Die Größe oder Auswahl in der Beschreibung des Bausteins.
    pub innen: Uebergeben<Bausteinebene>,
    /// Die Größe oder Auswahl der Ebene des Teils, der sie gleichgesetzt ist (auch eine
    /// Größe eines anderen Teils, `n = s1.n`).
    pub aussen: Uebergeben<E>,
    /// Stelle des Paars im Text (für ein Teil in einem Teil: im Baustein, der es
    /// einsetzt); `None`, wenn das Modell nicht aus einem Text stammt.
    pub stelle: Option<Stelle>,
}

/// Ein Teil, das an einer Größe der Ebene hängt, mit der Größe in seinem Baustein.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anhang<E: Ebene = Modellebene> {
    /// Das Teil.
    pub teil: TeilId<E>,
    /// Die Größe in der Beschreibung seines Bausteins.
    pub innen: GroesseId<Bausteinebene>,
}

/// Die Übergaben eines Netzes ([`Modell::uebergaben`]).
#[derive(Debug, Clone)]
pub struct Uebergaben<E: Ebene = Modellebene> {
    je_teil: HashMap<TeilId<E>, Vec<Uebergabe<E>>>,
    je_groesse: HashMap<GroesseId<E>, Vec<Anhang<E>>>,
}

impl<E: Ebene> Uebergaben<E> {
    /// Die Übergaben eines Teils in der Reihenfolge seiner Zeile.
    #[must_use]
    pub fn teil(&self, teil: TeilId<E>) -> &[Uebergabe<E>] {
        self.je_teil.get(&teil).map_or(&[], Vec::as_slice)
    }

    /// Die Teile, die an dieser Größe hängen, mit der Größe in ihrem Baustein, in der
    /// Reihenfolge der Teile. Zwei oder mehr Einträge: Die Größe ist ein Netz zwischen
    /// Anschlüssen.
    #[must_use]
    pub fn groesse(&self, groesse: GroesseId<E>) -> &[Anhang<E>] {
        self.je_groesse.get(&groesse).map_or(&[], Vec::as_slice)
    }
}

impl<E: Ebene> Modell<E> {
    fn uebergaben_mit(&self, bausteine: &TypVec<BausteinId, Baustein>) -> Uebergaben<E> {
        let mut je_teil: HashMap<TeilId<E>, Vec<Uebergabe<E>>> = HashMap::new();
        let mut je_groesse: HashMap<GroesseId<E>, Vec<Anhang<E>>> = HashMap::new();
        for (id, teil) in self.teile.iter() {
            let Some(netz) = bausteine.get(teil.baustein_id).map(Baustein::beschreibung) else {
                continue;
            };
            let stelle = |name: &str| {
                let name = gefaltet(name);
                self.fundorte
                    .uebergaben(id.nummer())
                    .iter()
                    .find(|(n, _)| n.as_ref() == name.as_ref())
                    .map(|(_, s)| *s)
            };
            let mut liste =
                Vec::with_capacity(teil.gleichgesetzt.len() + teil.gleichgesetzte_wahlen.len());
            for (name, aussen) in &teil.gleichgesetzt {
                let Some(innen) = netz.groesse_id(name) else {
                    continue;
                };
                liste.push(Uebergabe {
                    innen: Uebergeben::Groesse(innen),
                    aussen: Uebergeben::Groesse(*aussen),
                    stelle: stelle(name),
                });
                je_groesse
                    .entry(*aussen)
                    .or_default()
                    .push(Anhang { teil: id, innen });
            }
            for (name, aussen) in &teil.gleichgesetzte_wahlen {
                let Some(innen) = netz.auswahl_id(name) else {
                    continue;
                };
                liste.push(Uebergabe {
                    innen: Uebergeben::Auswahl(innen),
                    aussen: Uebergeben::Auswahl(*aussen),
                    stelle: stelle(name),
                });
            }
            liste.sort_by_key(|u| u.stelle);
            if !liste.is_empty() {
                je_teil.insert(id, liste);
            }
        }
        Uebergaben {
            je_teil,
            je_groesse,
        }
    }
}

impl Modell {
    /// Die Übergaben aller Teile des Modells (auch der Teile in Teilen): je Teil seine
    /// Paare, je Größe die Teile, die an ihr hängen. Einmal über das ganze Modell
    /// gerechnet, linear in der Zahl der Teile und Übergaben.
    #[must_use]
    pub fn uebergaben(&self) -> Uebergaben {
        self.uebergaben_mit(&self.bausteine)
    }

    /// Dasselbe für die Beschreibung des Bausteins `component`: die Übergaben seiner Teile
    /// an seine Größen. `None` ohne diesen Baustein.
    #[must_use]
    pub fn uebergaben_im_baustein(
        &self,
        baustein: BausteinId,
    ) -> Option<Uebergaben<Bausteinebene>> {
        Some(
            self.bausteine
                .get(baustein)?
                .beschreibung()
                .uebergaben_mit(&self.bausteine),
        )
    }
}
