//! Die gemeinsame Auswahl eines Fensters: was im Ebenenbild, in Eigenschaften und in der
//! Frage markiert ist. Alle Ansichten lesen und setzen dieselbe Auswahl.

use protokoll::{AuswahlName, BausteinName, Blockkennung, GroesseName, TeilName};

/// Ein gewähltes Element.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Gewaehlt {
    /// Eine Größe.
    Groesse(GroesseName),
    /// Ein Block (auch ein Nachweis; welcher es ist, sagt seine `BlockInfo`).
    Block(Blockkennung),
    /// Eine Auswahl oder ein Katalog.
    Auswahl(AuswahlName),
    /// Ein Werkzeug (Skizze …), mit seinem Namen.
    Werkzeug(String),
    /// Ein Teil der Ebene.
    Teil(TeilName),
    /// Ein Baustein (etwa in der Liste der Struktur).
    Baustein(BausteinName),
    /// Eine Linie des Ebenenbilds zwischen zwei Elementen.
    Kante(Kante),
}

/// Eine Linie des Ebenenbilds: ihre beiden Enden, wie sie in der Auswahl heißen, und was
/// sie bedeutet. Sie hat keinen eigenen Namen im Text; sie gilt, solange die Lage eine
/// Verbindung mit diesen Enden und dieser Art zeigt.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Kante {
    /// Erstes Ende (siehe [`Kantenart`]).
    pub a: Box<Gewaehlt>,
    /// Zweites Ende.
    pub b: Box<Gewaehlt>,
    /// Was die Linie bedeutet.
    pub art: Kantenart,
    /// Der Platz von `b`, an dem die Linie endet, wenn `b` ein Teil ist und sie an einem
    /// Platz endet (etwa `spring.b`).
    pub b_platz: Option<String>,
    /// Ob `a` ein Block auf der Leiter ist (Abhängigkeit, Waage, Stärke): Seine Größen
    /// sind eine Liste, aus der man eine streichen kann. Bei einer Formel nicht.
    pub leiter: bool,
}

/// Was eine Linie bedeutet (wie [`protokoll::Verbindungsart`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Kantenart {
    /// `a` (Block, Werkzeug, Größe mit Formel oder Laufgröße) verwendet `b`.
    Port,
    /// Ein Fallblock `a` fragt die Auswahl `b` ab.
    Wahl,
    /// Der Katalog `a` hat die Spalte `b`.
    Spalte,
    /// Dem Teil `a` ist an seinem Platz `innen` die Größe, Auswahl oder ein Platz von `b`
    /// übergeben.
    Uebergabe(String),
    /// Der Block `a` verwendet die Größe `innen` des Teils `b`.
    Teilgroesse(String),
}

/// Die Auswahl: geordnet (das zuerst gewählte zuerst), ohne Doppelte. Sie gehört zur
/// offenen Datei; beim Wechsel der Datei oder des Projekts wird sie geleert.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Auswahl(Vec<Gewaehlt>);

impl Auswahl {
    /// Die gewählten Elemente.
    #[must_use]
    pub fn elemente(&self) -> &[Gewaehlt] {
        &self.0
    }

    /// Ob `g` gewählt ist.
    #[must_use]
    pub fn enthaelt(&self, g: &Gewaehlt) -> bool {
        self.0.contains(g)
    }

    /// Ob nichts gewählt ist.
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.0.is_empty()
    }

    /// Nur `g` (Klick).
    #[must_use]
    pub fn nur(g: Gewaehlt) -> Self {
        Self(vec![g])
    }

    /// `g` dazu oder weg (Umschalt-Klick).
    #[must_use]
    pub fn umgeschaltet(mut self, g: Gewaehlt) -> Self {
        if let Some(i) = self.0.iter().position(|x| x == &g) {
            self.0.remove(i);
        } else {
            self.0.push(g);
        }
        self
    }

    /// Alle aus `neue` dazu (Rahmen mit Umschalt), Reihenfolge erhalten.
    #[must_use]
    pub fn mit(mut self, neue: impl IntoIterator<Item = Gewaehlt>) -> Self {
        for g in neue {
            if !self.0.contains(&g) {
                self.0.push(g);
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(n: &str) -> Gewaehlt {
        Gewaehlt::Groesse(GroesseName::neu(n))
    }

    #[test]
    fn umschalten_und_dazunehmen_ohne_doppelte() {
        let a = Auswahl::nur(g("a"))
            .umgeschaltet(g("b"))
            .mit([g("a"), g("c")]);
        assert_eq!(a.elemente(), &[g("a"), g("b"), g("c")]);
        let a = a.umgeschaltet(g("a"));
        assert_eq!(a.elemente(), &[g("b"), g("c")]);
        assert!(!a.enthaelt(&g("a")) && a.enthaelt(&g("c")));
        assert!(Auswahl::default().ist_leer());
    }
}
