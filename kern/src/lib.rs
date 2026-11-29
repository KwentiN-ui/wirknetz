//! Rechenkern von wirknetz.
//!
//! Ein [`Modell`] besteht aus [`Groesse`]n und ungerichteten [`Block`]en. Es entsteht
//! aus dem Textformat ([`lesen::lies_modell`]) oder über den [`ModellBauer`] und ist danach
//! immer gültig: alle Kennungen zeigen auf vorhandene Einträge, Namen sind eindeutig.
//!
//! Die Bibliothek liest und schreibt keine Dateien und gibt nichts auf die Konsole aus.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod antwort;
pub mod ausdruck;
pub mod id;
pub mod lesen;
pub mod modell;
pub mod rechnen;
pub mod struktur;

pub use antwort::{
    AbstandErsterOrdnung, Antwort, AntwortFehler, Beitrag, Ergebnis, Exponent, FAKTOR_NAH_MAX,
    FAKTOR_NAH_MIN, Grenzabstand, Nachweis, NachweisFehler, Reichweite, Richtung,
    SCHWELLE_EINFLUSS, Stuetze, Stuetzen, Unschaerfe, Wirkung, Zustand,
};
pub use ausdruck::{Ausdruck, FormelFehler, Funktion, lies_zahl};
pub use id::{BlockId, GroesseId, TypVec};
pub use lesen::{LeseFehler, LeseUrsache, lies_modell};
pub use modell::{
    Art, Bereich, Block, Groesse, Inhalt, Modell, ModellBauer, ModellFehler, Punkt, StaerkePort,
};
pub use rechnen::{Belegung, HOECHSTE_ANLAEUFE, Loesung, Ort, RechenFehler, Start};
pub use struktur::{Frage, GepruefteFrage, Struktur, StrukturFehler, Teil};
