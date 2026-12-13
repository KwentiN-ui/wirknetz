//! Was der Editor beim Tippen selbst fragt (Vorschläge, Auskunft, Korrekturen,
//! Formatieren, Schlüsselwörter) und wie `dienst` es beantwortet. Dieselben Anfragen, die
//! in der Leptos-Oberfläche als `/api/editor_…` über HTTP gingen; hier ein direkter Aufruf
//! auf einem Arbeitsfaden.

use dienst::Bestand;
use protokoll::{EditorOrt, PruefAnfrage};
use serde::Deserialize;

/// Eine Anfrage des Editors. Der Name des Endpunkts ist der aus `codeansicht.js`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "endpunkt", content = "anfrage", rename_all = "snake_case")]
pub enum Editoranfrage {
    /// Vorschläge an der Schreibmarke.
    EditorVorschlaege(EditorOrt),
    /// Auskunft über den Namen an einer Stelle.
    EditorAuskunft(EditorOrt),
    /// Korrekturen zu den Meldungen eines Texts.
    EditorKorrekturen(PruefAnfrage),
    /// Ersetzungen, die den Text formatieren.
    EditorFormatieren(PruefAnfrage),
    /// Die Schlüsselwörter für die Hervorhebung.
    EditorSchluessel,
}

/// Beantwortet `anfrage` auf dem Bestand (läuft auf einem Arbeitsfaden). Die Antwort geht
/// als JSON an den Editor; ein Fehler beim Umwandeln wird `null` (der Editor zeigt dann
/// nichts).
#[must_use]
pub fn beantworte(bestand: &Bestand, anfrage: &Editoranfrage) -> serde_json::Value {
    let wert = match anfrage {
        Editoranfrage::EditorVorschlaege(ort) => {
            serde_json::to_value(bestand.editor_vorschlaege(ort))
        }
        Editoranfrage::EditorAuskunft(ort) => serde_json::to_value(bestand.editor_auskunft(ort)),
        Editoranfrage::EditorKorrekturen(a) => serde_json::to_value(bestand.editor_korrekturen(a)),
        Editoranfrage::EditorFormatieren(a) => serde_json::to_value(bestand.editor_formatieren(a)),
        Editoranfrage::EditorSchluessel => serde_json::to_value(dienst::editor_schluessel()),
    };
    wert.unwrap_or(serde_json::Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anfragen_des_editors_lesen() {
        // So schickt codeansicht.js die Anfragen (siehe app/src/code/bruecke.js).
        let schluessel: Editoranfrage =
            serde_json::from_str(r#"{"endpunkt":"editor_schluessel","anfrage":null}"#).unwrap();
        assert_eq!(schluessel, Editoranfrage::EditorSchluessel);
        let ort: Editoranfrage = serde_json::from_str(
            r#"{"endpunkt":"editor_vorschlaege","anfrage":{"datei":"a.wn","text":"x","zeile":1,"spalte":2}}"#,
        )
        .unwrap();
        assert!(matches!(ort, Editoranfrage::EditorVorschlaege(o) if o.spalte == 2));
        let format: Editoranfrage = serde_json::from_str(
            r#"{"endpunkt":"editor_formatieren","anfrage":{"datei":"a.wn","text":"x"}}"#,
        )
        .unwrap();
        assert!(matches!(format, Editoranfrage::EditorFormatieren(_)));
    }
}
