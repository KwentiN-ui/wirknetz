//! Kennungen auf der Leitung: die Namen aus dem Modell, je Art ein eigener Typ.

use std::fmt;

use serde::{Deserialize, Serialize};

macro_rules! name {
    ($(#[$doku:meta])* $typ:ident) => {
        $(#[$doku])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $typ(String);

        impl $typ {
            /// Kennung aus einem Namen. Ob es ihn gibt, prüft erst der Server.
            #[must_use]
            pub fn neu(name: impl Into<String>) -> Self {
                Self(name.into())
            }

            /// Der Name.
            #[must_use]
            pub fn als_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $typ {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

name!(
    /// Name eines Modells (Dateiname ohne `.wn`).
    ModellName
);
name!(
    /// Name einer Größe eines Modells.
    GroesseName
);
name!(
    /// Name eines Blocks eines Modells.
    BlockName
);
/// Ein Block, wie die Antwort ihn nennt: ein Block des Modells oder ein Zusatzblock der
/// Frage. Die Namen beider Arten sind in einer Frage verschieden.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Blockkennung {
    /// Ein Block des Modells.
    Modell(BlockName),
    /// Ein Zusatzblock der Frage.
    Zusatz(BlockName),
}

impl Blockkennung {
    /// Der Name.
    #[must_use]
    pub fn name(&self) -> &BlockName {
        match self {
            Self::Modell(n) | Self::Zusatz(n) => n,
        }
    }

    /// `true` für einen Zusatzblock der Frage.
    #[must_use]
    pub fn ist_zusatz(&self) -> bool {
        match self {
            Self::Modell(_) => false,
            Self::Zusatz(_) => true,
        }
    }
}

impl fmt::Display for Blockkennung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

name!(
    /// Name einer Auswahl (oder eines Katalogs) eines Modells.
    AuswahlName
);
name!(
    /// Name einer Zeile einer Auswahl, etwa `S235`.
    ZeilenName
);
name!(
    /// Name eines Punkts eines Modells.
    PunktName
);
name!(
    /// Name einer Datenreihe eines Modells.
    ReiheName
);
name!(
    /// Name eines Bausteins, etwa `Stufe`.
    BausteinName
);
name!(
    /// Name eines Teils in seinem Sichtbereich, etwa `s1`.
    TeilName
);
name!(
    /// Pfad eines Teils von außen nach innen, wie der Server ihn bildet (`p.s1`). Kennung
    /// eines Teils auf der Leitung und in der Adresse (`offen`).
    TeilPfad
);
name!(
    /// Name eines Falls in seinem Fallblock, wie der Kern ihn bildet: `bis 200`, `sonst`,
    /// `wenn epsb < 1`.
    FallName
);
