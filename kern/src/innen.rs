//! Stelle eines inneren Fehlers: wo im Kern eine Annahme nicht hielt. Ein innerer Fehler
//! ist immer ein Fehler in wirknetz, nie im Modell; die Stelle macht die Meldung
//! nachvollziehbar, statt nur „innerer Fehler“ zu sagen.

use std::fmt;
use std::panic::Location;

/// Datei und Zeile im Kern, an der ein innerer Fehler entstand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Innen(&'static Location<'static>);

impl Innen {
    /// Die Stelle des Aufrufs.
    #[must_use]
    #[track_caller]
    pub fn hier() -> Self {
        Self(Location::caller())
    }
}

impl fmt::Display for Innen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let datei = self.0.file().replace('\\', "/");
        let datei = datei.rsplit_once("src/").map_or(datei.as_str(), |(_, d)| d);
        write!(f, "{datei}:{}", self.0.line())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nennt_datei_und_zeile() {
        let text = Innen::hier().to_string();
        assert!(text.starts_with("innen.rs:"), "{text}");
    }
}
