//! Sprache der Oberfläche und der Meldungen von wirknetz.
//!
//! Jeder Text, den ein Mensch liest, steht an seiner Stelle in beiden Sprachen: das Makro
//! [`de_en!`] verlangt immer das Paar aus deutschem und englischem Text. Fehlt eine
//! Übersetzung, baut der Code nicht. Kommt eine Sprache dazu, scheitert das Makro, bis jede
//! Stelle sie trägt.

#![forbid(unsafe_code)]

use std::cell::Cell;
use std::sync::OnceLock;

/// Die Sprache, in der wirknetz mit dem Menschen spricht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Sprache {
    /// Deutsch. Gilt, wenn nichts anderes bekannt ist (ältestes Verhalten).
    #[default]
    De,
    /// Englisch.
    En,
}

impl Sprache {
    /// Alle Sprachen in der Reihenfolge der Auswahl.
    pub const ALLE: [Self; 2] = [Self::De, Self::En];

    /// Kürzel nach BCP 47, so wie es in den Einstellungen steht.
    #[must_use]
    pub const fn kuerzel(self) -> &'static str {
        match self {
            Self::De => "de",
            Self::En => "en",
        }
    }

    /// Kurzer Name für den Umschalter.
    #[must_use]
    pub const fn knopf(self) -> &'static str {
        match self {
            Self::De => "DE",
            Self::En => "EN",
        }
    }

    /// Liest ein Kürzel wie `de`, `de-AT` oder `EN_us`; `None` für jede andere Sprache.
    #[must_use]
    pub fn aus_kuerzel(kuerzel: &str) -> Option<Self> {
        let haupt = kuerzel.trim().split(['-', '_']).next()?;
        if haupt.eq_ignore_ascii_case("de") {
            Some(Self::De)
        } else if haupt.eq_ignore_ascii_case("en") {
            Some(Self::En)
        } else {
            None
        }
    }
}

thread_local! {
    static FADEN: Cell<Option<Sprache>> = const { Cell::new(None) };
}

/// Woher [`jetzt`] die Sprache nimmt, wenn kein [`mit`] sie vorgibt: die App trägt
/// hier ihre gewählte Sprache ein.
static QUELLE: OnceLock<fn() -> Sprache> = OnceLock::new();

/// Trägt die Quelle der Sprache für [`jetzt`] ein. Nur der erste Aufruf gilt; die Quelle darf
/// selbst nicht [`jetzt`] fragen.
pub fn quelle_setzen(quelle: fn() -> Sprache) {
    let _ = QUELLE.set(quelle);
}

/// Die Sprache, in der Meldungen gerade geschrieben werden (für Code ohne Anfragekontext,
/// etwa Protokoll, Dienst und Kern): innerhalb von [`mit`] dessen Sprache, sonst die der
/// eingetragenen [`quelle_setzen`], sonst Deutsch.
#[must_use]
pub fn jetzt() -> Sprache {
    FADEN
        .with(Cell::get)
        .or_else(|| QUELLE.get().map(|quelle| quelle()))
        .unwrap_or_default()
}

/// Führt `arbeit` mit der Sprache `sprache` für [`jetzt`] auf diesem Faden aus; danach gilt
/// wieder die vorige, auch wenn `arbeit` abbricht.
pub fn mit<T>(sprache: Sprache, arbeit: impl FnOnce() -> T) -> T {
    struct Zurueck(Option<Sprache>);
    impl Drop for Zurueck {
        fn drop(&mut self) {
            FADEN.with(|f| f.set(self.0));
        }
    }
    let _zurueck = Zurueck(FADEN.with(|f| f.replace(Some(sprache))));
    arbeit()
}

/// Ein fester Text in beiden Sprachen, für Tabellen in `const`. Beide Felder sind Pflicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    /// Deutsch.
    pub de: &'static str,
    /// Englisch.
    pub en: &'static str,
}

impl Text {
    /// Der Text in der Sprache.
    #[must_use]
    pub const fn in_sprache(self, sprache: Sprache) -> &'static str {
        match sprache {
            Sprache::De => self.de,
            Sprache::En => self.en,
        }
    }
}

/// Ein Wert, der von der Sprache abhängt, in jeder Sprache einmal gebildet: für Meldungen,
/// die der Dienst aufhebt und in beiden Sprachen ausgibt. Fehlt eine Sprache, baut
/// der Code nicht.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Beide<T> {
    de: T,
    en: T,
}

impl<T> Beide<T> {
    /// Bildet den Wert je Sprache: `bilde` läuft einmal je Sprache innerhalb von [`mit`].
    pub fn bilde(mut bilde: impl FnMut() -> T) -> Self {
        Self {
            de: mit(Sprache::De, &mut bilde),
            en: mit(Sprache::En, &mut bilde),
        }
    }

    /// Derselbe Wert für jede Sprache (etwa ein Text, der nicht vom Dienst stammt).
    #[must_use]
    pub fn gleich(wert: T) -> Self
    where
        T: Clone,
    {
        Self {
            de: wert.clone(),
            en: wert,
        }
    }

    /// Der Wert in der Sprache.
    #[must_use]
    pub const fn in_sprache(&self, sprache: Sprache) -> &T {
        match sprache {
            Sprache::De => &self.de,
            Sprache::En => &self.en,
        }
    }

    /// Der Wert in der Sprache von [`jetzt`].
    #[must_use]
    pub fn jetzt(&self) -> &T {
        self.in_sprache(jetzt())
    }

    /// Der Wert in der Sprache von [`jetzt`], ohne den anderen.
    #[must_use]
    pub fn in_jetzt(self) -> T {
        match jetzt() {
            Sprache::De => self.de,
            Sprache::En => self.en,
        }
    }
}

/// Wählt den Text der Sprache: `de_en!(sprache; "Speichern", "Save")`. Beide Texte sind
/// Pflicht; es wird nur der gewählte ausgewertet, `format!` darf also in beiden stehen.
#[macro_export]
macro_rules! de_en {
    ($sprache:expr; $de:expr, $en:expr $(,)?) => {
        match $sprache {
            $crate::Sprache::De => $de,
            $crate::Sprache::En => $en,
        }
    };
}

#[cfg(test)]
mod tests {
    use super::Sprache;

    #[test]
    fn faden_sprache_gilt_nur_innerhalb() {
        assert_eq!(super::jetzt(), Sprache::De);
        let innen = super::mit(
            Sprache::En,
            || super::de_en!(super::jetzt(); "innen", "inside"),
        );
        assert_eq!(innen, "inside");
        assert_eq!(super::jetzt(), Sprache::De);
    }

    #[test]
    fn beide_bildet_je_sprache() {
        let beide = super::Beide::bilde(|| super::de_en!(super::jetzt(); "ja", "yes"));
        assert_eq!(*beide.in_sprache(Sprache::De), "ja");
        assert_eq!(*beide.in_sprache(Sprache::En), "yes");
        assert_eq!(super::mit(Sprache::En, || *beide.jetzt()), "yes");
    }
}
