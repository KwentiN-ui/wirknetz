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
name!(
    /// Name eines Punkts eines Modells.
    PunktName
);
name!(
    /// Name einer Datenreihe eines Modells.
    ReiheName
);
