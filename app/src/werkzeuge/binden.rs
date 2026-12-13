//! Einen Wert des Werkzeugs (etwa ein Maß der Skizze) setzen oder an eine Modellgröße
//! binden: eine Zahl mit Einheit, eine Formel aus Größen der Datei oder eine neue Größe, die
//! im selben Schritt angelegt wird.

use dioxus::prelude::*;
use protokoll::{Befehl, Ebenenwahl, Groessenangaben, Laufrolle, Werkzeugbefehl};

use crate::bauen::formelfeld::{Formelfeld, Formelstelle};
use crate::fenster::Fensterzustand;
use crate::tasten::im_feld;

/// Ein Wert, der gesetzt werden soll: die Zeile im Werkzeug und was dort jetzt steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bindewunsch {
    /// Die Zeile des Werts im Werkzeug.
    pub zeile: usize,
    /// Der Text des Werts (`80`, `b`, `2*t` …).
    pub text: String,
}

/// Öffnet den Dialog für den Wert in `zeile`.
pub fn oeffne(fenster: Fensterzustand, zeile: usize, text: String) {
    let mut offen = fenster.werkzeug.offen;
    offen.with_mut(|o| {
        if let Some(o) = o {
            o.binden = Some(Bindewunsch { zeile, text });
        }
    });
}

/// Schließt den Dialog; `true`, wenn er offen war.
#[must_use = "`false`: Es war nichts offen."]
pub fn schliesse(fenster: Fensterzustand) -> bool {
    let mut offen = fenster.werkzeug.offen;
    let war = offen.peek().as_ref().is_some_and(|o| o.binden.is_some());
    if war {
        offen.with_mut(|o| {
            if let Some(o) = o {
                o.binden = None;
            }
        });
        crate::tasten::fokus_zurueck();
    }
    war
}

/// Ob `text` ein bloßer Name ist (dann ist er eine Größe, vielleicht eine neue).
#[must_use]
pub fn ist_name(text: &str) -> bool {
    let t = text.trim();
    t.chars().next().is_some_and(char::is_alphabetic)
        && t.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Ob `text` eine neue Größe nennt, die es in `groessen` noch nicht gibt.
#[must_use]
pub fn ist_neu(text: &str, groessen: &[String]) -> bool {
    ist_name(text) && !groessen.iter().any(|g| g == text.trim())
}

/// Der Dialog, solange ein Wert gesetzt werden soll. `groessen`: die Größen der Datei.
#[component]
pub fn Bindedialog(groessen: Vec<String>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let offen = fenster.werkzeug.offen.read().clone();
    let Some((o, w)) = offen.and_then(|o| o.binden.clone().map(|w| (o, w))) else {
        return rsx! {};
    };
    // Ein Dialog je Zeile: ein Doppelklick auf ein anderes Maß beginnt neu.
    rsx! {
        for w in std::iter::once(w) {
            Formular {
                key: "{w.zeile}",
                wunsch: w.clone(),
                datei: o.datei.clone(),
                werkzeug: o.name.clone(),
                groessen: groessen.clone(),
            }
        }
    }
}

/// Das Formular zu einem Wert.
#[component]
fn Formular(
    wunsch: Bindewunsch,
    datei: protokoll::DateiPfad,
    werkzeug: String,
    groessen: Vec<String>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let text = use_signal(|| wunsch.text.clone());
    let mut beschreibung = use_signal(String::new);
    let neu = ist_neu(&text(), &groessen);
    let einheit = fenster
        .werkzeug
        .geladen()
        .and_then(|s| s.kopf.einheit.clone())
        .unwrap_or_default();
    let setzen = {
        let (datei, werkzeug, groessen) = (datei.clone(), werkzeug, groessen.clone());
        use_callback(move |()| {
            let wert = text.peek().trim().to_owned();
            if wert.is_empty() {
                return;
            }
            let setze = Befehl::Werkzeug {
                werkzeug: werkzeug.clone(),
                befehl: Werkzeugbefehl::WertSetzen {
                    zeile: wunsch.zeile,
                    wert: wert.clone(),
                },
            };
            let (befehl, erledigt) = if ist_neu(&wert, &groessen) {
                let angaben = Groessenangaben {
                    name: wert,
                    einheit: einheit.clone(),
                    art: protokoll::Art::Folgt,
                    bereich: String::new(),
                    beschreibung: beschreibung.peek().trim().to_owned(),
                    anschluss: false,
                    lauf: Laufrolle::Keine,
                    menge: None,
                };
                (
                    Befehl::Mehrere(vec![Befehl::GroesseAnlegen { angaben, ort: None }, setze]),
                    t!(
                        "Größe angelegt und gebunden (Strg+Z nimmt beides zurück)",
                        "Quantity created and bound (Ctrl+Z takes both back)"
                    ),
                )
            } else {
                (
                    setze,
                    t!(
                        "Wert gesetzt (Strg+Z nimmt ihn zurück)",
                        "Value set (Ctrl+Z takes it back)"
                    ),
                )
            };
            crate::aendern::fuehre(
                fenster,
                crate::aendern::Ziel {
                    datei: datei.clone(),
                    ebene: Ebenenwahl::Oberste,
                },
                befehl,
                erledigt,
            );
            let _ = schliesse(fenster);
        })
    };
    let stelle = Formelstelle {
        datei,
        ebene: Ebenenwahl::Oberste,
        block: Some(String::new()),
    };
    rsx! {
        div { class: "bilddialog werkzeug-binden", role: "dialog",
            h4 { {t!("Maß setzen oder binden", "Set or bind dimension")} }
            label { {t!("Größe, Formel oder Zahl mit Einheit", "Quantity, formula or number with unit")}
                Formelfeld { wert: text, stelle, los: move |()| setzen.call(()), fokus: true,
                    platzhalter: t!("z. B. b, 2*t oder 80 [mm]", "e.g. b, 2*t or 80 [mm]").to_owned() }
            }
            if neu {
                label { {t!("Neue Größe: Beschreibung", "New quantity: description")}
                    // Ohne `value`: Das Feld beginnt leer und gehört beim Tippen dem Browser
                    // (ein gesteuertes Feld verliert bei schnellem Tippen Zeichen).
                    input { r#type: "text",
                        placeholder: t!("z. B. Wanddicke", "e.g. wall thickness"),
                        oninput: move |e| beschreibung.set(e.value()),
                        onkeydown: move |e: KeyboardEvent| {
                            im_feld(&e);
                            if e.key() == Key::Enter {
                                e.prevent_default();
                                setzen.call(());
                            }
                        },
                    }
                }
            }
            div { class: "knoepfe",
                button { r#type: "button", class: "haupt", disabled: text().trim().is_empty(),
                    onclick: move |_| setzen.call(()),
                    if neu { {t!("Anlegen und binden", "Create and bind")} } else { {t!("Setzen", "Set")} }
                }
                button { r#type: "button", onclick: move |_| { let _ = schliesse(fenster); },
                    {t!("Abbrechen (Esc)", "Cancel (Esc)")}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neue_groesse_nur_fuer_unbekannte_namen() {
        let da = vec!["b".to_owned(), "t".to_owned()];
        assert!(ist_neu("h_innen", &da));
        assert!(!ist_neu("b", &da));
        assert!(!ist_neu("2*t", &da));
        assert!(!ist_neu("80 [mm]", &da));
        assert!(!ist_neu("", &da));
    }
}
