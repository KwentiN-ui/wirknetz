//! Die eingebettete Standardbibliothek: Die Dateien aus `bibliothek/` an der Wurzel des
//! Repos liegen im Bestand unter `@std/…` (siehe `build.rs`). Sie sind schreibgeschützt;
//! „Als Kopie übernehmen“ ([`crate::Ordner::uebernimm_kopie`]) holt eine Datei in den
//! Modellordner. Eigene Bibliotheken aus der Projektdatei `wirknetz.toml` liest die Platte
//! (`wirknetz-platte`) und gibt ihre Dateien unter `@name/…` wie Dateien des Modellordners
//! in den Bestand; der Dienst selbst liest keine Dateien.

use protokoll::DateiPfad;

include!(concat!(env!("OUT_DIR"), "/standardbibliothek.rs"));

/// Der Name der eingebetteten Standardbibliothek.
pub(crate) const STD: &str = "std";

/// Woher die Dateien einer Bibliothek kommen.
enum Bibliotheksquelle {
    /// In die App eingebettet: Pfad unter `@name/` und Text.
    Eingebettet(&'static [(&'static str, &'static str)]),
}

/// Die Bibliotheken, die der Dienst kennt: Name und Quelle.
const BIBLIOTHEKEN: [(&str, Bibliotheksquelle); 1] =
    [(STD, Bibliotheksquelle::Eingebettet(DATEIEN))];

/// Alle Dateien aller Bibliotheken mit ihrem Pfad im Bestand (`@std/…`) und Text.
pub(crate) fn dateien() -> impl Iterator<Item = (DateiPfad, &'static str)> {
    BIBLIOTHEKEN.iter().flat_map(|(name, quelle)| match quelle {
        Bibliotheksquelle::Eingebettet(liste) => liste.iter().filter_map(move |(pfad, text)| {
            Some((DateiPfad::neu(&format!("@{name}/{pfad}")).ok()?, *text))
        }),
    })
}
