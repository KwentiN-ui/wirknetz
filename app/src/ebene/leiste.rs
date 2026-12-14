//! Rund um das Bild beim Bearbeiten: die Leiste zum Anlegen, die Formulare (neue Größe,
//! Teil einsetzen, Formel), die Vorschau mit Ja und Nein und die Rückmeldung nach einem
//! Befehl mit ihren Vorschlägen.

use dioxus::prelude::*;
use protokoll::{Art, Groessenangaben, Laufrolle};

use super::aktion::{self, Dialog};
use crate::aendern;
use crate::auswahl::Gewaehlt;
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;

/// Die Arten zur Wahl im Formular einer neuen Größe.
fn arten() -> [(Art, &'static str, &'static str); 4] {
    [
        (
            Art::Folgt,
            "folgt",
            t!("folgt aus dem Modell", "follows from the model"),
        ),
        (Art::Waehlbar, "waehlbar", t!("wählbar", "design")),
        (Art::Abzudecken, "abzudecken", t!("abzudecken", "demand")),
        (Art::Unsicher, "unsicher", t!("unsicher", "uncertain")),
    ]
}

/// Leiste über dem Bild: anlegen, zusammenfassen, löschen, rückgängig.
#[component]
pub fn Bauleiste() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut anordnen = use_signal(|| false);
    let a = fenster.aendern.read();
    let (zurueck, vor, laeuft) = (
        a.geschichte.kann_zurueck(),
        a.geschichte.kann_vor(),
        a.laeuft,
    );
    drop(a);
    let wahl = fenster.auswahl.read();
    let groessen = wahl
        .elemente()
        .iter()
        .filter(|g| matches!(g, Gewaehlt::Groesse(_)))
        .count();
    let leer = wahl.ist_leer();
    let ein_teil = match wahl.elemente() {
        [Gewaehlt::Teil(t)] => Some(t.to_string()),
        _ => None,
    };
    drop(wahl);
    let (im_baustein, werkstatt_offen) = {
        let e = fenster.ebene.read();
        (
            e.gezeigt.as_ref().is_some_and(|b| {
                b.0.ort == e.ort && matches!(b.0.kopf.ebene, protokoll::Ebenenwahl::Baustein(_))
            }),
            e.werkstatt.is_some(),
        )
    };
    rsx! {
        div { class: "bauleiste", role: "toolbar",
            button { r#type: "button", title: t!("Neue Größe (N)", "New quantity (N)"),
                onclick: move |_| { let _ = aktion::oeffne(fenster, Dialog::NeueGroesse(aktion::Vorbelegt::default())); },
                {t!("+ Größe", "+ Quantity")}
            }
            button { r#type: "button",
                title: t!("Neue Laufgröße: Zeit t, Ort x … mit Grenzen von..bis; Größen können dann als Verlauf über ihr angelegt werden", "New domain: time t, position x … with bounds from..to; quantities can then be created as a field over it"),
                onclick: move |_| {
                    let v = aktion::Vorbelegt { laufgroesse: true, ..aktion::Vorbelegt::default() };
                    let _ = aktion::oeffne(fenster, Dialog::NeueGroesse(v));
                },
                {t!("+ Laufgröße", "+ Domain")}
            }
            button { r#type: "button",
                title: t!("Block aus den gewählten Größen (B); auch: Linie vom Anfasser einer Größe zu einer anderen ziehen", "Block from the selected quantities (B); also: drag a line from one quantity's handle to another"),
                disabled: groessen == 0,
                onclick: move |_| { let _ = aktion::block_aus_wahl(fenster); },
                {t!("+ Block", "+ Block")}
            }
            button { r#type: "button", title: t!("Teil eines Bausteins einsetzen (T)", "Insert a part of a component (T)"),
                onclick: move |_| { let _ = aktion::oeffne(fenster, Dialog::NeuesTeil); },
                {t!("+ Teil", "+ Part")}
            }
            button { r#type: "button",
                title: t!("Neuer Katalog mit den gewählten Größen als Spalten; ohne gewählte eine Auswahl", "New catalog with the selected quantities as columns; without any, a choice"),
                onclick: move |_| aktion::katalog_anlegen(fenster),
                if groessen > 0 { {t!("+ Katalog", "+ Catalog")} } else { {t!("+ Auswahl", "+ Choice")} }
            }
            button { r#type: "button",
                title: t!("Neue Skizze: ebene Geometrie mit Bedingungen", "New sketch: planar geometry with constraints"),
                onclick: move |_| aktion::skizze_anlegen(fenster),
                {t!("+ Skizze", "+ Sketch")}
            }
            span { class: "trenner" }
            button { r#type: "button", title: t!("Gewähltes zu einem Baustein machen (Strg+G)", "Make the selection a component (Ctrl+G)"),
                disabled: leer,
                onclick: move |_| { let _ = aktion::zu_baustein(fenster); },
                {t!("Zu Baustein", "To component")}
            }
            if let Some(teil) = ein_teil {
                button { r#type: "button", title: t!("Das Teil auflösen: sein Inhalt kommt auf diese Ebene", "Dissolve the part: its content comes onto this level"),
                    onclick: move |_| aktion::aufloesen(fenster, teil.clone()),
                    {t!("Auflösen", "Dissolve")}
                }
            }
            button { r#type: "button", title: t!("Gewähltes entfernen (Entf)", "Remove the selection (Del)"),
                disabled: leer,
                onclick: move |_| { let _ = aktion::loeschen(fenster); },
                {t!("Entfernen", "Remove")}
            }
            span { class: "trenner" }
            button { r#type: "button", class: "zeichen", title: t!("Rückgängig (Strg+Z)", "Undo (Ctrl+Z)"),
                disabled: !zurueck, onclick: move |_| aendern::rueckgaengig(fenster), "↶"
            }
            button { r#type: "button", class: "zeichen", title: t!("Wiederholen (Strg+Y)", "Redo (Ctrl+Y)"),
                disabled: !vor, onclick: move |_| aendern::wiederholen(fenster), "↷"
            }
            if im_baustein {
                button { r#type: "button", class: if werkstatt_offen { "aktiv" } else { "" },
                    title: t!("Das Symbol des Bausteins zeichnen: so erscheinen seine Teile im Bild", "Draw the component's symbol: this is how its parts appear in the picture"),
                    onclick: move |_| super::werkstatt::umschalten(fenster),
                    {t!("Symbol …", "Symbol …")}
                }
            }
            div { class: "menue",
                button { r#type: "button", title: t!("Die Lage der Kästen ordnen", "Arrange the boxes"),
                    onclick: move |_| { let o = !anordnen(); anordnen.set(o); },
                    {t!("Anordnen ▾", "Arrange ▾")}
                }
                if anordnen() {
                    div { class: "menue-liste", role: "menu",
                        button { r#type: "button",
                            title: t!("Überschneidungen lösen und ferne Blöcke zu ihren Größen holen; die übrige Lage bleibt", "Resolve overlaps and bring distant blocks to their quantities; the rest of the layout stays"),
                            onclick: move |_| { anordnen.set(false); aktion::aufraeumen(fenster); },
                            {t!("Aufräumen", "Tidy up")}
                        }
                        button { r#type: "button",
                            title: t!("Die Lage im Text löschen: wirknetz ordnet wieder selbst an (Strg+Z holt sie zurück)", "Delete the layout in the text: wirknetz arranges again by itself (Ctrl+Z brings it back)"),
                            onclick: move |_| { anordnen.set(false); aktion::neu_anordnen(fenster); },
                            {t!("Neu anordnen", "Rearrange")}
                        }
                    }
                }
            }
            span { class: "leise laeuft", {if laeuft { t!("speichert …", "saving …") } else { "" }} }
        }
    }
}

/// Das offene Formular am Bild.
#[component]
pub fn Bilddialog() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let dialog = fenster.ebene.read().dialog.clone();
    match dialog {
        None => rsx! {},
        Some(Dialog::NeueGroesse(v)) => rsx! { NeueGroesse { vorbelegt: v } },
        Some(Dialog::NeuesTeil) => rsx! { NeuesTeil {} },
        Some(Dialog::Formel { groessen, ort }) => rsx! { Formel { groessen, ort } },
    }
}

fn schliessen(fenster: &Fensterzustand) {
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| e.dialog = None);
    crate::tasten::fokus_zurueck();
}

/// Formular einer neuen Größe.
#[component]
fn NeueGroesse(vorbelegt: aktion::Vorbelegt) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = use_signal(|| vorbelegt.name.clone());
    let dann = vorbelegt.dann;
    let lauf = vorbelegt.laufgroesse;
    let von = use_signal(|| if lauf { "0".to_owned() } else { String::new() });
    let bis = use_signal(String::new);
    let einheit = use_signal(|| vorbelegt.einheit.clone());
    let beschreibung = use_signal(|| vorbelegt.beschreibung.clone());
    let mut art = use_signal(|| Art::Folgt);
    let anlegen = use_callback(move |()| {
        let n = name.peek().trim().to_owned();
        if n.is_empty() || (lauf && (von.peek().trim().is_empty() || bis.peek().trim().is_empty()))
        {
            return;
        }
        aktion::groesse_anlegen(
            fenster,
            Groessenangaben {
                name: n,
                einheit: einheit.peek().trim().to_owned(),
                art: *art.peek(),
                bereich: String::new(),
                beschreibung: beschreibung.peek().trim().to_owned(),
                anschluss: false,
                lauf: if lauf {
                    Laufrolle::Laufgroesse {
                        von: von.peek().trim().to_owned(),
                        bis: bis.peek().trim().to_owned(),
                    }
                } else {
                    Laufrolle::Keine
                },
                menge: None,
            },
            dann.clone(),
        );
    });
    let taste = use_callback(move |e: KeyboardEvent| {
        if e.key() == Key::Enter {
            anlegen.call(());
        }
    });
    rsx! {
        div { class: "bilddialog", role: "dialog",
            if lauf {
                h4 { {t!("Neue Laufgröße", "New domain")} }
            } else {
                h4 { {t!("Neue Größe", "New quantity")} }
            }
            label { {t!("Beschreibung", "Description")}
                Eingabefeld { wert: beschreibung,
                    platzhalter: if lauf { t!("etwa Zeit", "e.g. time") } else { t!("etwa Biegemoment", "e.g. bending moment") },
                    fokus: true, onkeydown: taste }
            }
            div { class: "zeile",
                label { {t!("Zeichen", "Symbol")}
                    Eingabefeld { wert: name, class: "mono", platzhalter: "M_b", onkeydown: taste }
                }
                label { {t!("Einheit", "Unit")}
                    Eingabefeld { wert: einheit, class: "mono", platzhalter: "N*m", onkeydown: taste }
                }
            }
            if lauf {
                div { class: "zeile",
                    label { {t!("von", "from")}
                        Eingabefeld { wert: von, class: "mono", platzhalter: "0", onkeydown: taste }
                    }
                    label { {t!("bis", "to")}
                        Eingabefeld { wert: bis, class: "mono", platzhalter: "T", onkeydown: taste }
                    }
                }
            } else {
                label { {t!("Art", "Kind")}
                    select {
                        onchange: move |e| {
                            if let Some((a, _, _)) = arten().into_iter().find(|(_, w, _)| *w == e.value()) {
                                art.set(a);
                            }
                        },
                        for (a, w, text) in arten() {
                            option { value: w, selected: a == art(), "{text}" }
                        }
                    }
                }
            }
            div { class: "knoepfe",
                button { r#type: "button", class: "haupt",
                    disabled: name().trim().is_empty() || (lauf && (von().trim().is_empty() || bis().trim().is_empty())),
                    onclick: move |_| anlegen.call(()),
                    {t!("Anlegen", "Create")}
                }
                button { r#type: "button", onclick: move |_| schliessen(&fenster), {t!("Abbrechen", "Cancel")} }
            }
        }
    }
}

/// Liste der Bausteine zum Einsetzen.
#[component]
fn NeuesTeil() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut gleichnamige = use_signal(|| true);
    let bausteine = fenster
        .ebene
        .read()
        .gezeigt
        .as_ref()
        .map(|b| b.0.kopf.einsetzbar.clone())
        .unwrap_or_default();
    rsx! {
        div { class: "bilddialog", role: "dialog",
            h4 { {t!("Teil einsetzen", "Insert part")} }
            if bausteine.is_empty() {
                p { class: "leise", {t!("Hier lässt sich kein Baustein einsetzen. Bausteine entstehen mit „Zu Baustein“ oder als `component` im Text.", "No component can be inserted here. Components come from “To component” or as `component` in the text.")} }
            }
            ul { class: "bausteinliste",
                for w in bausteine {
                    li { key: "{w.name}",
                        button { r#type: "button",
                            onclick: {
                                let w = w.clone();
                                move |_| aktion::teil_anlegen(fenster, &w, gleichnamige())
                            },
                            span { class: "mono", "{w.name}" }
                            if let Some(d) = &w.aus { span { class: "leise", " {d}" } }
                            span { class: "leise rechts", {w.anschluesse.join(", ")} }
                        }
                    }
                }
            }
            label { class: "kreuz",
                input { r#type: "checkbox", checked: gleichnamige(), onchange: move |e| gleichnamige.set(e.checked()) }
                {t!(" Anschlüsse an gleichnamige Größen hängen", " Attach ports to quantities of the same name")}
            }
            div { class: "knoepfe",
                button { r#type: "button", onclick: move |_| schliessen(&fenster), {t!("Abbrechen", "Cancel")} }
            }
        }
    }
}

/// Formel für einen Block zwischen Verläufen.
#[component]
fn Formel(groessen: Vec<String>, ort: (i32, i32)) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let formel = use_signal(|| match groessen.as_slice() {
        [a, b] => format!("{a} = der({b})"),
        _ => String::new(),
    });
    let setzen = move || {
        let f = formel.peek().trim().to_owned();
        if !f.is_empty() {
            aktion::formelblock(fenster, f, ort);
        }
    };
    rsx! {
        div { class: "bilddialog", role: "dialog",
            h4 { {t!("Block mit Formel", "Block with formula")} }
            p { class: "leise",
                {t!("Zwischen Verläufen gibt es keine Abhängigkeit ohne Formel. Größen: ", "Between fields there is no dependency without a formula. Quantities: ")}
                span { class: "mono", {groessen.join(", ")} }
            }
            Eingabefeld { wert: formel, class: "mono", fokus: true,
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Enter {
                        setzen();
                    }
                },
            }
            div { class: "knoepfe",
                button { r#type: "button", class: "haupt", onclick: move |_| setzen(), {t!("Anlegen", "Create")} }
                button { r#type: "button", onclick: move |_| schliessen(&fenster), {t!("Abbrechen", "Cancel")} }
            }
        }
    }
}

/// Die Vorschau eines Befehls (Zusammenfassen, Auflösen) mit Ja und Nein; beim
/// Zusammenfassen mit dem Namen des Bausteins zum Ändern.
#[component]
pub fn Vorschaukarte() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Some(v) = fenster.aendern.read().vorschau.clone() else {
        return rsx! {};
    };
    let name = use_signal(|| v.name.clone().unwrap_or_default());
    let mit_name = matches!(v.befehl, protokoll::Befehl::Zusammenfassen { .. });
    let ja = {
        let befehl = v.befehl.clone();
        move || {
            let neu = match &befehl {
                protokoll::Befehl::Zusammenfassen { elemente, teil, .. } => {
                    Some(protokoll::Befehl::Zusammenfassen {
                        elemente: elemente.clone(),
                        baustein: name.peek().trim().to_owned(),
                        teil: teil.clone(),
                    })
                }
                _ => None,
            };
            aendern::vorschau_ausfuehren(fenster, neu);
            crate::tasten::fokus_zurueck();
        }
    };
    let mut aendern_s = fenster.aendern;
    rsx! {
        div { class: "vorschaukarte", role: "dialog",
            p {
                if v.text.trim().is_empty() {
                    {t!("Sonst hängt nichts daran. Ausführen?", "Nothing else depends on it. Go ahead?")}
                } else {
                    "{v.text}"
                }
            }
            if mit_name {
                label { {t!("Name des Bausteins", "Component name")}
                    Eingabefeld { wert: name, class: "mono",
                        onkeydown: {
                            let ja = ja.clone();
                            move |e: KeyboardEvent| {
                                if e.key() == Key::Enter {
                                    ja();
                                }
                            }
                        },
                    }
                }
            }
            div { class: "knoepfe",
                button { r#type: "button", class: "haupt", onclick: { let ja = ja.clone(); move |_| ja() }, {t!("Ja, ausführen", "Yes, do it")} }
                button { r#type: "button", onclick: move |_| { aendern_s.with_mut(|a| a.vorschau = None); crate::tasten::fokus_zurueck(); }, {t!("Nein", "No")} }
            }
        }
    }
}

/// Die Rückmeldung nach dem letzten Befehl, mit den Vorschlägen als Knöpfen.
#[component]
pub fn Rueckmeldung() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut aendern_s = fenster.aendern;
    let Some(m) = aendern_s.read().meldung.clone() else {
        return rsx! {};
    };
    rsx! {
        div { class: if m.fehler { "rueckmeldung fehler" } else { "rueckmeldung" }, role: "status",
            span { "{m.text}" }
            for (i, v) in m.vorschlaege.iter().enumerate() {
                button { key: "{i}", r#type: "button",
                    onclick: {
                        let befehl = v.befehl.clone();
                        let ziel = m.ziel.clone();
                        let text = v.text.clone();
                        move |_| {
                            // „Größe x anlegen“ öffnet das Formular, vorbelegt.
                            if let Some(v) = aktion::anlegen_vorschlag(&befehl) {
                                aendern_s.with_mut(|a| a.meldung = None);
                                let _ = aktion::oeffne(fenster, Dialog::NeueGroesse(v));
                                return;
                            }
                            if let Some(z) = ziel.clone() {
                                aendern::fuehre(fenster, z, befehl.clone(), text.clone());
                            }
                        }
                    },
                    "{v.text}"
                }
            }
            button { r#type: "button", class: "klappe", title: t!("Schließen", "Close"),
                onclick: move |_| aendern_s.with_mut(|a| a.meldung = None), "✕"
            }
        }
    }
}
