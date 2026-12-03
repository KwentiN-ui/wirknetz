//! Typisierte Kennungen und Tabellen.
//!
//! Eine Tabelle ist nur mit dem Kennungstyp ansprechbar, für den sie angelegt ist.
//! Eine `GroesseId` kann also nie versehentlich in der Blocktabelle nachschlagen.
//! Die Zahl hinter einer Kennung bleibt im Crate und kreuzt keine öffentliche Schnittstelle.

use std::fmt;
use std::marker::PhantomData;

mod versiegelt {
    /// Nur Kennungen dieses Crates können eine Tabelle adressieren.
    pub trait Kennung: Copy {
        /// Kennung aus einer laufenden Nummer, `None` wenn die Nummer nicht in `u32` passt.
        fn aus_nummer(nummer: usize) -> Option<Self>;
        /// Laufende Nummer der Kennung.
        fn nummer(self) -> usize;
    }
}

pub(crate) use versiegelt::Kennung;

macro_rules! kennung {
    ($(#[$doku:meta])* $name:ident, $kuerzel:literal) => {
        $(#[$doku])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u32);

        impl Kennung for $name {
            fn aus_nummer(nummer: usize) -> Option<Self> {
                u32::try_from(nummer).ok().map(Self)
            }

            fn nummer(self) -> usize {
                // u32 passt auf allen unterstützten Zielen in usize.
                self.0 as usize
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($kuerzel, "{}"), self.0)
            }
        }
    };
}

kennung!(
    /// Kennung einer Größe in einem [`crate::Modell`].
    GroesseId,
    "G"
);
kennung!(
    /// Kennung eines Blocks in einem [`crate::Modell`].
    BlockId,
    "B"
);
kennung!(
    /// Kennung eines Zusatzblocks in einer [`crate::Frage`], in der Reihenfolge der Angabe.
    ZusatzId,
    "Z"
);
kennung!(
    /// Kennung einer Datenreihe in einem [`crate::Modell`].
    DatenreiheId,
    "D"
);
kennung!(
    /// Kennung einer Auswahl (einer Größe ohne Zahl, deren Wert ein Zeilenname ist) in
    /// einem [`crate::Modell`].
    AuswahlId,
    "A"
);
kennung!(
    /// Kennung eines Teils (einer Verwendung eines Bausteins) in einem [`crate::Modell`].
    TeilId,
    "T"
);

/// Ein Vektor, der nur über seinen Kennungstyp `I` adressiert wird.
#[derive(Clone, PartialEq)]
pub struct TypVec<I, T> {
    daten: Vec<T>,
    kennung: PhantomData<fn(I) -> I>,
}

impl<I: Kennung, T> TypVec<I, T> {
    /// Leere Tabelle.
    #[must_use]
    pub fn neu() -> Self {
        Self {
            daten: Vec::new(),
            kennung: PhantomData,
        }
    }

    /// Hängt einen Eintrag an und gibt seine Kennung zurück, `None` wenn die Tabelle voll ist.
    pub(crate) fn anhaengen(&mut self, wert: T) -> Option<I> {
        let id = I::aus_nummer(self.daten.len())?;
        self.daten.push(wert);
        Some(id)
    }

    /// Eintrag zur Kennung, `None` wenn die Kennung nicht aus dieser Tabelle stammt.
    #[must_use]
    pub fn get(&self, id: I) -> Option<&T> {
        self.daten.get(id.nummer())
    }

    /// Veränderbarer Eintrag zur Kennung.
    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        self.daten.get_mut(id.nummer())
    }

    /// Anzahl der Einträge.
    #[must_use]
    pub fn len(&self) -> usize {
        self.daten.len()
    }

    /// `true`, wenn die Tabelle leer ist.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.daten.is_empty()
    }

    /// Alle Einträge mit ihrer Kennung, in Reihenfolge des Anlegens.
    pub fn iter(&self) -> impl Iterator<Item = (I, &T)> {
        // Jede Nummer < len stammt aus `anhaengen` und passt daher in die Kennung.
        self.daten
            .iter()
            .enumerate()
            .filter_map(|(nummer, wert)| I::aus_nummer(nummer).map(|id| (id, wert)))
    }

    /// Alle Kennungen der Tabelle.
    pub fn ids(&self) -> impl Iterator<Item = I> + '_ {
        self.iter().map(|(id, _)| id)
    }
}

impl<I: Kennung, T: Clone> TypVec<I, T> {
    /// Tabelle mit `anzahl` gleichen Einträgen, `None` wenn `anzahl` nicht adressierbar ist.
    #[must_use]
    pub fn gefuellt(anzahl: usize, wert: T) -> Option<Self> {
        if anzahl > 0 {
            I::aus_nummer(anzahl - 1)?;
        }
        Some(Self {
            daten: vec![wert; anzahl],
            kennung: PhantomData,
        })
    }
}

impl<I: Kennung, T> Default for TypVec<I, T> {
    fn default() -> Self {
        Self::neu()
    }
}

impl<I: Kennung + fmt::Debug, T: fmt::Debug> fmt::Debug for TypVec<I, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabelle_gibt_kennungen_in_reihenfolge() {
        let mut tabelle: TypVec<GroesseId, &str> = TypVec::neu();
        let a = tabelle.anhaengen("a").unwrap();
        let b = tabelle.anhaengen("b").unwrap();
        assert_eq!(tabelle.get(a), Some(&"a"));
        assert_eq!(tabelle.get(b), Some(&"b"));
        assert_eq!(tabelle.ids().collect::<Vec<_>>(), vec![a, b]);
        assert_eq!(format!("{a:?}"), "G0");
    }

    #[test]
    fn fremde_kennung_findet_nichts() {
        let mut gross: TypVec<BlockId, u8> = TypVec::neu();
        for _ in 0..3 {
            gross.anhaengen(0);
        }
        let letzte = gross.ids().last().unwrap();
        let klein: TypVec<BlockId, u8> = TypVec::gefuellt(1, 0).unwrap();
        assert_eq!(klein.get(letzte), None);
    }
}
