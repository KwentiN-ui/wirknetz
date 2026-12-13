//! Zusätze der Frage in der Spalte links: Zusatzblöcke (Gleichungen, Ungleichungen als
//! Nachweis, Blöcke aus mehreren Zeilen) und Zusatzgrößen, die nur für diese Frage gelten.
//! Ein Zusatzblock aus einer Zeile lässt sich ins Modell übernehmen; dann ist er ein Block der
//! Datei und verlässt die Frage.

use dioxus::prelude::*;
use protokoll::{Befehl, FrageFehler};

use super::{Fragelage, Fragestand};

/// Der Befehl, der einen Zusatzblock aus einer Zeile als Block in die Datei schreibt: eine
/// Ungleichung als Nachweis, sonst als Formelblock. `None` für einen Block aus mehreren
/// Zeilen oder ohne Namen.
#[must_use]
pub fn ins_modell(text: &str) -> Option<Befehl> {
    if protokoll::zusatz_ist_mehrzeilig(text) {
        return None;
    }
    let name = protokoll::zusatz_name(text)?.to_owned();
    let (_, formel) = text.split_once(':')?;
    let formel = formel.trim();
    if protokoll::zusatz_ist_ungleichung(text) {
        let (links, rechts) = if let Some(lr) = formel.split_once("<=") {
            lr
        } else {
            let (l, r) = formel.split_once(">=")?;
            (r, l)
        };
        return Some(Befehl::NachweisAnlegen {
            name,
            links: links.trim().to_owned(),
            rechts: rechts.trim().to_owned(),
            ort: None,
        });
    }
    (!formel.is_empty()).then(|| Befehl::FormelblockAnlegen {
        name,
        formel: formel.to_owned(),
        ort: None,
    })
}

/// Der Abschnitt „Zusätze der Frage“.
#[component]
pub fn Zusaetze(stand: Fragestand) -> Element {
    let mut auf = use_signal(|| false);
    let anzahl = stand.frage.zusatz.len() + stand.frage.zusatzgroessen.len();
    let offen = auf() || anzahl > 0;
    rsx! {
        div { class: "abschnitt",
            button {
                r#type: "button",
                class: "abschnitt-kopf",
                disabled: anzahl > 0,
                title: t!("Blöcke und Größen, die nur für diese Frage gelten", "Blocks and quantities that only apply to this question"),
                onclick: move |_| auf.toggle(),
                span { class: "klappzeichen", if offen { "▾" } else { "▸" } }
                {t!("Zusätze der Frage", "Extras of the question")}
                span { class: "anzahl", " ({anzahl})" }
            }
            if offen {
                Zusatzbloecke { stand: stand.clone() }
                Zusatzgroessen { stand: stand.clone() }
            }
        }
    }
}

/// Zusatzblöcke: Liste mit Nachweis-Wahl für Ungleichungen, Lesefehler am Eintrag, Übernahme
/// ins Modell, Entfernen; darunter die Eingabe.
#[component]
fn Zusatzbloecke(stand: Fragestand) -> Element {
    let lage = Fragelage::hole();
    let mut eingabe = use_signal(String::new);
    let fehler = lage.fehler();
    let mut hinzu = move || {
        let text = eingabe.peek().clone();
        let mut ok = false;
        lage.aendere(|s| ok = s.nimm_zusatz(&text));
        if ok {
            eingabe.set(String::new());
        }
    };
    rsx! {
        p { class: "unterkopf", {t!("Zusatzblöcke", "Extra blocks")} }
        ul { class: "zusatzbloecke",
            for text in stand.frage.zusatz.iter().cloned() {
                Zusatzblock {
                    key: "{text}",
                    nachweis: stand.zusatz_ist_nachweis(&text),
                    fehler: fehler.clone(),
                    text,
                }
            }
        }
        textarea {
            class: "zusatz",
            rows: if protokoll::zusatz_ist_mehrzeilig(&eingabe()) { "5" } else { "2" },
            spellcheck: "false",
            placeholder: t!("Name: Formel, z. B. Verhaeltnis: h = 0.175*b; Ungleichung mit <= wird Nachweis; mehrzeilig wie in der Datei: cases, steps oder curve …", "Name: formula, e.g. Ratio: h = 0.175*b; an inequality with <= can be a check; several lines as in the file: cases, steps or curve …"),
            value: "{eingabe}",
            oninput: move |e| eingabe.set(e.value()),
            onkeydown: move |e: KeyboardEvent| {
                crate::tasten::im_feld(&e);
                // Eingabe legt an; in einem Block aus mehreren Zeilen erst Strg+Eingabe.
                let mehrzeilig = protokoll::zusatz_ist_mehrzeilig(&eingabe.peek());
                if e.key() == Key::Enter && (e.modifiers().ctrl() || !mehrzeilig) {
                    e.prevent_default();
                    hinzu();
                }
            },
        }
        button {
            r#type: "button",
            class: "klein",
            disabled: eingabe().trim().is_empty(),
            onclick: move |_| hinzu(),
            {t!("Zusatzblock hinzufügen", "Add extra block")}
        }
    }
}

/// Ein Zusatzblock in der Liste.
#[component]
fn Zusatzblock(text: String, nachweis: bool, fehler: Option<FrageFehler>) -> Element {
    let lage = Fragelage::hole();
    let name = protokoll::zusatz_name(&text).map(protokoll::BlockName::neu);
    let lesefehler = match &fehler {
        Some(FrageFehler::Zusatzblock {
            eingabe,
            text: meldung,
        }) if *eingabe == text => Some(meldung.clone()),
        _ => None,
    };
    let markiert = lesefehler.is_some()
        || fehler
            .as_ref()
            .zip(name.as_ref())
            .is_some_and(|(f, n)| f.betrifft_block(n));
    let ungleichung = protokoll::zusatz_ist_ungleichung(&text);
    let befehl = ins_modell(&text);
    rsx! {
        li { class: if markiert { "zusatzblock fehler" } else { "zusatzblock" },
            code { class: "zusatztext", "{text}" }
            if let Some(m) = lesefehler { span { class: "lesefehler", "{m}" } }
            div { class: "zeile",
                if ungleichung {
                    label { class: "leise",
                        input {
                            r#type: "checkbox",
                            checked: nachweis,
                            onchange: {
                                let text = text.clone();
                                move |e: Event<FormData>| {
                                    let ja = e.checked();
                                    let text = text.clone();
                                    lage.aendere(move |s| s.zusatz_als_nachweis(&text, ja));
                                }
                            },
                        }
                        {t!(" als Nachweis", " as check")}
                    }
                }
                if let Some(b) = befehl {
                    button {
                        r#type: "button",
                        class: "klein",
                        title: t!("Als Block in die Datei schreiben (oberste Ebene); er verlässt dann die Frage", "Write as a block into the file (top level); it then leaves the question"),
                        onclick: {
                            let text = text.clone();
                            move |_| {
                                let text = text.clone();
                                lage.befehl(
                                    b.clone(),
                                    t!("Ins Modell übernommen.", "Taken over into the model.").to_owned(),
                                    move || {
                                        // Ein Nachweis bleibt in der Frage, jetzt als Block der Datei.
                                        lage.aendere(|s| s.frage.zusatz.retain(|z| *z != text));
                                    },
                                );
                            }
                        },
                        {t!("ins Modell", "into model")}
                    }
                }
                button {
                    r#type: "button",
                    class: "klappe",
                    title: t!("aus der Frage nehmen", "remove from the question"),
                    onclick: {
                        let text = text.clone();
                        move |_| {
                            let text = text.clone();
                            lage.aendere(move |s| s.entferne_zusatz(&text));
                        }
                    },
                    "✕"
                }
            }
        }
    }
}

/// Zusatzgrößen: Liste mit Entfernen, darunter die Eingabe `Name [Einheit] von..bis`. Eine neue
/// steht gesucht in der Frage, damit ein zusammengesetztes Ziel wählbar wird.
#[component]
fn Zusatzgroessen(stand: Fragestand) -> Element {
    let lage = Fragelage::hole();
    let mut eingabe = use_signal(String::new);
    let fehler = lage.fehler();
    let mut hinzu = move || {
        let text = eingabe.peek().clone();
        let mut ok = false;
        lage.aendere(|s| ok = s.nimm_zusatzgroesse(&text).is_some());
        if ok {
            eingabe.set(String::new());
        }
    };
    rsx! {
        p { class: "unterkopf", {t!("Zusatzgrößen", "Extra quantities")} }
        ul { class: "zusatzgroessen",
            for text in stand.frage.zusatzgroessen.iter().cloned() {
                li {
                    key: "{text}",
                    class: if super::zustand::zusatzgroesse_name(&text).zip(fehler.as_ref()).is_some_and(|(n, f)| f.betrifft_groesse(&n)) { "fehler" },
                    code { "{text}" }
                    button {
                        r#type: "button",
                        class: "klappe",
                        title: t!("aus der Frage nehmen", "remove from the question"),
                        onclick: {
                            let text = text.clone();
                            move |_| {
                                let text = text.clone();
                                lage.aendere(move |s| s.entferne_zusatzgroesse(&text));
                            }
                        },
                        "✕"
                    }
                }
            }
        }
        div { class: "zeile",
            input {
                class: "breit",
                spellcheck: "false",
                placeholder: t!("Name [Einheit] von..bis, z. B. vol [m^3] 0..", "Name [unit] from..to, e.g. vol [m^3] 0.."),
                value: "{eingabe}",
                oninput: move |e| eingabe.set(e.value()),
                onkeydown: move |e: KeyboardEvent| {
                    crate::tasten::im_feld(&e);
                    if e.key() == Key::Enter {
                        e.prevent_default();
                        hinzu();
                    }
                },
            }
            button {
                r#type: "button",
                class: "klein",
                disabled: eingabe().trim().is_empty(),
                onclick: move |_| hinzu(),
                {t!("anlegen", "create")}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ins_modell_je_art() {
        assert_eq!(
            ins_modell("Verh: h = 0.175*b"),
            Some(Befehl::FormelblockAnlegen {
                name: "Verh".to_owned(),
                formel: "h = 0.175*b".to_owned(),
                ort: None,
            })
        );
        assert_eq!(
            ins_modell("Grenze: h >= 2*b"),
            Some(Befehl::NachweisAnlegen {
                name: "Grenze".to_owned(),
                links: "2*b".to_owned(),
                rechts: "h".to_owned(),
                ort: None,
            })
        );
        assert_eq!(ins_modell("cases F:\n  a: y = 1 if x <= 2"), None);
        assert_eq!(ins_modell("ohne Doppelpunkt"), None);
    }
}
