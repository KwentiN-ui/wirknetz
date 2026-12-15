//! Typisierte Kennungen und Tabellen.
//!
//! Eine Tabelle ist nur mit dem Kennungstyp ansprechbar, für den sie angelegt ist.
//! Eine `GroesseId` kann also nie versehentlich in der Blocktabelle nachschlagen.
//! Die Zahl hinter einer Kennung bleibt im Crate und kreuzt keine öffentliche Schnittstelle.

use std::fmt;
use std::marker::PhantomData;

mod versiegelt {
    /// Nur die Ebenen dieses Crates.
    pub trait Versiegelt {}

    /// Nur Kennungen dieses Crates können eine Tabelle adressieren.
    pub trait Kennung: Copy {
        /// Kennung aus einer laufenden Nummer, `None` wenn die Nummer nicht in `u32` passt.
        fn aus_nummer(nummer: usize) -> Option<Self>;
        /// Laufende Nummer der Kennung.
        fn nummer(self) -> usize;
    }
}

pub(crate) use versiegelt::Kennung;

/// Die Ebene, zu der eine Kennung gehört: das aufgelöste Modell ([`Modellebene`]) oder die
/// Beschreibung eines Bausteins ([`Bausteinebene`]). Kennungen verschiedener Ebenen sind
/// verschiedene Typen; eine Kennung aus einer Beschreibung schlägt also nie im Modell nach.
///
/// ```compile_fail,E0308
/// use wirknetz_kern::{lies_modell, GroesseId, Bausteinebene};
/// let modell = lies_modell("baustein S\ngroesse a [1]\nende\ngroesse a [1]").unwrap();
/// let innen: GroesseId<Bausteinebene> = modell
///     .bausteine()
///     .iter()
///     .find_map(|(_, b)| b.beschreibung().groesse_id("a"))
///     .unwrap();
/// // Eine Kennung der Beschreibung im Modell: übersetzt nicht.
/// let _ = modell.groesse(innen);
/// ```
pub trait Ebene:
    versiegelt::Versiegelt
    + Copy
    + fmt::Debug
    + Default
    + PartialEq
    + Eq
    + std::hash::Hash
    + PartialOrd
    + Ord
    + Send
    + Sync
    + 'static
{
    /// Vorsilbe der Kurzform einer Kennung (`{:?}`).
    const VORSILBE: &'static str;
}

/// Ebene des aufgelösten Modells: alle Teile eingesetzt. Vorgabe aller Kennungen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Modellebene;

/// Ebene der Beschreibung eines Bausteins: seine eigenen Größen, Blöcke und Teile,
/// unaufgelöst (siehe [`crate::Baustein`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Bausteinebene;

impl versiegelt::Versiegelt for Modellebene {}
impl versiegelt::Versiegelt for Bausteinebene {}

impl Ebene for Modellebene {
    const VORSILBE: &'static str = "";
}

impl Ebene for Bausteinebene {
    const VORSILBE: &'static str = "b";
}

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

macro_rules! ebenenkennung {
    ($(#[$doku:meta])* $name:ident, $kuerzel:literal) => {
        $(#[$doku])*
        ///
        /// Die Ebene `E` trennt Kennungen des Modells von denen einer Beschreibung
        /// ([`Ebene`]); ohne Angabe ist es das Modell.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name<E: Ebene = Modellebene>(u32, PhantomData<fn() -> E>);

        impl<E: Ebene> Kennung for $name<E> {
            fn aus_nummer(nummer: usize) -> Option<Self> {
                u32::try_from(nummer).ok().map(|n| Self(n, PhantomData))
            }

            fn nummer(self) -> usize {
                // u32 passt auf allen unterstützten Zielen in usize.
                self.0 as usize
            }
        }

        impl<E: Ebene> fmt::Debug for $name<E> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!("{}", $kuerzel, "{}"), E::VORSILBE, self.0)
            }
        }
    };
}

ebenenkennung!(
    /// Kennung einer Größe in einem [`crate::Modell`].
    GroesseId,
    "G"
);
ebenenkennung!(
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
ebenenkennung!(
    /// Kennung einer Auswahl (einer Größe ohne Zahl, deren Wert ein Zeilenname ist) in
    /// einem [`crate::Modell`].
    AuswahlId,
    "A"
);
ebenenkennung!(
    /// Kennung eines Teils (einer Verwendung eines Bausteins) in einem [`crate::Modell`].
    TeilId,
    "T"
);
ebenenkennung!(
    /// Kennung eines Werkzeugs (`sketch …`) in einem [`crate::Modell`]: sein Platz in
    /// [`crate::Modell::werkzeuge`].
    WerkzeugId,
    "W"
);
ebenenkennung!(
    /// Kennung einer Gruppe (`block Name:` mit mehreren Zeilen) in einem [`crate::Modell`]:
    /// ihr Platz in [`crate::Modell::gruppen`].
    GruppenId,
    "GR"
);
/// `auf` für Kennungen, die beim Ablegen einer Vorlage als Beschreibung die Ebene wechseln.
macro_rules! ebenenwechsel {
    ($($name:ident),*) => {$(
        impl<E: Ebene> $name<E> {
            /// Dieselbe Nummer auf einer anderen Ebene; nur im Crate, beim Ablegen einer
            /// Vorlage als Beschreibung.
            #[must_use]
            pub(crate) fn auf<F: Ebene>(self) -> $name<F> {
                $name(self.0, PhantomData)
            }
        }
    )*};
}

ebenenkennung!(
    /// Kennung einer Laufgröße (`domain x [m] 0..L`) in einem [`crate::Modell`].
    LaufId,
    "L"
);
ebenenwechsel!(GroesseId, BlockId, AuswahlId, TeilId, LaufId);
kennung!(
    /// Kennung eines Bausteins in einem [`crate::Modell`], in der Reihenfolge, in der der
    /// Leser die Bausteine liest (siehe [`crate::Modell::bausteine`]).
    BausteinId,
    "K"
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

    /// Alle Einträge veränderbar, in Reihenfolge des Anlegens.
    pub(crate) fn werte_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.daten.iter_mut()
    }

    /// Alle Kennungen der Tabelle.
    pub fn ids(&self) -> impl Iterator<Item = I> + '_ {
        self.iter().map(|(id, _)| id)
    }

    /// Dieselben Einträge, je einer umgewandelt, unter einem anderen Kennungstyp mit
    /// denselben Nummern. `None`, wenn `f` einen Eintrag nicht umwandeln kann.
    pub(crate) fn umgewandelt<J: Kennung, U>(
        self,
        f: impl FnMut(T) -> Option<U>,
    ) -> Option<TypVec<J, U>> {
        Some(TypVec {
            daten: self.daten.into_iter().map(f).collect::<Option<_>>()?,
            kennung: PhantomData,
        })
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
