//! Der Editor als Bauteil: `CodeMirror` 6 in der Webview, angesprochen über EINEN Kanal
//! (`document::eval`). Neben `ebene::kamera` das einzige Modul der App mit JavaScript.
//!
//! Die Schnittstelle ist schmal und kennt kein JavaScript: Die Codeansicht schickt
//! [`Editorbefehl`]e (Text, Meldungen, Sprung, …) und hört [`Editorereignis`]se (bereit,
//! Tipp-Pause, Schreibmarke, Umbenennen). Was der Editor beim Tippen selbst fragt
//! (Vorschläge, Auskunft, Korrekturen, Formatieren), beantwortet [`super::anfragen`]
//! direkt aus `dienst`. Ein späterer Editor ohne JavaScript (Dioxus Native) ersetzt nur
//! dieses Modul.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use dioxus::prelude::*;
use protokoll::DateiPfad;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::anfragen::{Editoranfrage, beantworte};
use super::sitzung::Editormeldung;
use crate::arbeit::im_hintergrund;
use crate::fenster::Fensterzustand;

/// `CodeMirror` und der Kern der Codeansicht, gebündelt aus `editor/`
/// (`npm run bauen` dort schreibt diese Datei).
const CODEMIRROR: &str = include_str!("codemirror.js");

/// Die Brücke zwischen Editor und dem Kanal von Dioxus.
const BRUECKE: &str = include_str!("bruecke.js");

/// Was die Codeansicht dem Editor sagt.
#[derive(Debug, Clone, PartialEq)]
pub enum Editorbefehl {
    /// Den ganzen Text setzen; `behalten` hält Schreibmarke, Rollstand und Rückgängig.
    Text {
        /// Der Text.
        text: String,
        /// Schreibmarke behalten (neuer Stand derselben Datei).
        behalten: bool,
    },
    /// Die Unterstreichungen.
    Meldungen(Vec<Editormeldung>),
    /// Hinweise beim Überfahren der Namen.
    Woerter(BTreeMap<String, String>),
    /// Zur Zeile springen (ab 1) und sie zeigen.
    Springe(usize),
    /// Text an der Schreibmarke einfügen.
    Einfuegen(String),
    /// Den Text formatieren (und danach melden, als Tipp-Pause).
    Formatieren,
    /// Platz und Metadaten (`@ x, y`, `{…}`) zu `@…` und `{…}` einklappen (`true`) oder zeigen.
    Metadaten(bool),
}

impl Editorbefehl {
    /// Name und Inhalt des Ereignisses am Gastelement (siehe `codeansicht.js`).
    fn ereignis(&self) -> (&'static str, String) {
        let detail = |w: serde_json::Value| w.to_string();
        match self {
            Self::Text { text, behalten } => (
                "wn-text",
                detail(json!({ "text": text, "behalten": behalten })),
            ),
            Self::Meldungen(m) => ("wn-meldungen", detail(json!(m))),
            Self::Woerter(w) => ("wn-woerter", detail(json!(w))),
            Self::Springe(zeile) => ("wn-springe", detail(json!({ "zeile": zeile }))),
            Self::Einfuegen(text) => ("wn-einfuegen", detail(json!({ "text": text }))),
            Self::Formatieren => ("wn-formatieren", String::new()),
            Self::Metadaten(zu) => ("wn-metadaten", detail(json!({ "zu": zu }))),
        }
    }
}

/// Was der Editor meldet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Editorereignis {
    /// Der Editor steht und wartet auf seinen Text.
    Bereit,
    /// Tipp-Pause (oder Strg+S, Formatieren): der ganze Text.
    Pause(String),
    /// Die Schreibmarke steht auf einer neuen Zeile (ab 1).
    Marke(usize),
    /// F2: den Namen `alt` an der Stelle in `neu` umbenennen.
    Umbenennen {
        /// Zeile ab 1.
        zeile: usize,
        /// Spalte ab 1 in Zeichen.
        spalte: usize,
        /// Der alte Name.
        alt: String,
        /// Der neue Name.
        neu: String,
    },
    /// Der Editor ließ sich nicht anlegen.
    Fehlt,
}

/// Nachrichten der Brücke an Rust (siehe Kopf von `bruecke.js`).
#[derive(Debug, Deserialize)]
#[serde(tag = "art", rename_all = "snake_case")]
enum VomEditor {
    Frage {
        nr: u64,
        frage: Editoranfrage,
    },
    Bereit,
    Pause {
        text: String,
    },
    Marke {
        zeile: usize,
    },
    Umbenennen {
        zeile: usize,
        spalte: usize,
        alt: String,
        neu: String,
    },
    Fehlt,
}

/// Erste Nachricht an die Brücke.
#[derive(Serialize)]
struct Anfang<'a> {
    gast: &'a str,
    englisch: bool,
}

/// Nachrichten von Rust an die Brücke.
#[derive(Serialize)]
#[serde(tag = "art", rename_all = "snake_case")]
enum AnDenEditor {
    Antwort { nr: u64, wert: serde_json::Value },
    Befehl { name: &'static str, detail: String },
    Ende,
}

/// Zähler für die Kennung des Gastelements.
static NUMMER: AtomicU64 = AtomicU64::new(1);

/// Der Editor für `datei`. Befehle legt die Codeansicht in `befehle`; der Editor schickt
/// sie ab, sobald er steht, und leert die Liste. Ereignisse kommen über `onereignis`.
#[component]
pub fn Editor(
    datei: DateiPfad,
    befehle: Signal<Vec<Editorbefehl>>,
    onereignis: EventHandler<Editorereignis>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let gast = use_hook(|| format!("wn-code-{}", NUMMER.fetch_add(1, Ordering::Relaxed)));
    let mut kanal = use_signal(|| None::<document::Eval>);
    // Befehle abschicken, sobald der Kanal steht.
    use_effect(move || {
        let Some(eval) = *kanal.read() else {
            return;
        };
        if befehle.read().is_empty() {
            return;
        }
        let liste = std::mem::take(&mut *befehle.write());
        for b in liste {
            let (name, detail) = b.ereignis();
            let _ = eval.send(AnDenEditor::Befehl { name, detail });
        }
    });
    use_drop(move || {
        if let Some(eval) = *kanal.peek() {
            let _ = eval.send(AnDenEditor::Ende);
        }
    });
    let gast_beim_anlegen = gast.clone();
    rsx! {
        div {
            class: "editor",
            id: "{gast}",
            "data-datei": "{datei}",
            // Tasten im Editor bleiben dort (Strg+Z, Entf wirken nicht im Bild).
            onkeydown: move |e| crate::tasten::im_feld(&e),
            onmounted: move |_| {
                if kanal.peek().is_some() {
                    return;
                }
                let skript = format!("if (!window.wnCodeansicht) {{\n{CODEMIRROR}\n}}\n{BRUECKE}");
                let eval = document::eval(&skript);
                let englisch = crate::sprache::aktuell() == wirknetz_sprache::Sprache::En;
                let _ = eval.send(Anfang { gast: &gast_beim_anlegen, englisch });
                kanal.set(Some(eval));
                spawn(async move {
                    let mut empfang = eval;
                    while let Ok(nachricht) = empfang.recv::<VomEditor>().await {
                        let ereignis = match nachricht {
                            VomEditor::Frage { nr, frage } => {
                                beantworte_spaeter(&fenster, eval, nr, frage);
                                continue;
                            }
                            VomEditor::Bereit => Editorereignis::Bereit,
                            VomEditor::Pause { text } => Editorereignis::Pause(text),
                            VomEditor::Marke { zeile } => Editorereignis::Marke(zeile),
                            VomEditor::Umbenennen { zeile, spalte, alt, neu } => {
                                Editorereignis::Umbenennen { zeile, spalte, alt, neu }
                            }
                            VomEditor::Fehlt => Editorereignis::Fehlt,
                        };
                        onereignis.call(ereignis);
                    }
                });
            },
        }
    }
}

/// Beantwortet eine Frage des Editors auf einem Arbeitsfaden; die Antwort geht mit ihrer
/// Nummer zurück (`null`, wenn kein Projekt offen ist).
fn beantworte_spaeter(
    fenster: &Fensterzustand,
    eval: document::Eval,
    nr: u64,
    frage: Editoranfrage,
) {
    let ordner = fenster
        .projekt
        .peek()
        .offen()
        .map(|o| std::sync::Arc::clone(&o.projekt.ordner));
    spawn(async move {
        let wert = match ordner {
            Some(o) => im_hintergrund(move || beantworte(&o.bestand(), &frage))
                .await
                .unwrap_or(serde_json::Value::Null),
            None => serde_json::Value::Null,
        };
        let _ = eval.send(AnDenEditor::Antwort { nr, wert });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn befehle_als_ereignisse() {
        let (name, detail) = Editorbefehl::Text {
            text: "a\"b".to_owned(),
            behalten: true,
        }
        .ereignis();
        assert_eq!(name, "wn-text");
        assert_eq!(detail, r#"{"behalten":true,"text":"a\"b"}"#);
        assert_eq!(
            Editorbefehl::Springe(3).ereignis(),
            ("wn-springe", r#"{"zeile":3}"#.to_owned())
        );
        assert_eq!(Editorbefehl::Formatieren.ereignis().1, "");
    }

    #[test]
    fn nachrichten_der_bruecke_lesen() {
        let n: VomEditor = serde_json::from_str(
            r#"{"art":"umbenennen","zeile":2,"spalte":5,"alt":"a","neu":"b"}"#,
        )
        .unwrap();
        assert!(matches!(n, VomEditor::Umbenennen { zeile: 2, .. }));
        let f: VomEditor = serde_json::from_str(
            r#"{"art":"frage","nr":7,"frage":{"endpunkt":"editor_schluessel","anfrage":null}}"#,
        )
        .unwrap();
        assert!(matches!(
            f,
            VomEditor::Frage {
                nr: 7,
                frage: Editoranfrage::EditorSchluessel
            }
        ));
    }
}
