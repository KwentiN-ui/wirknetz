//! Rund um das Bild beim Bearbeiten: die Leiste zum Anlegen, die Formulare (neue Größe,
//! Teil einsetzen, Formel), die Vorschau mit Ja und Nein und die Rückmeldung nach einem
//! Befehl mit ihren Vorschlägen.

use dioxus::prelude::*;
use protokoll::{Groessenangaben, Laufrolle};

use super::aktion::{self, Dialog};
use crate::aendern;
use crate::auswahl::Gewaehlt;
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;

/// Leiste über dem Bild: anlegen, zusammenfassen, löschen, rückgängig.
#[component]
pub fn Bauleiste() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let a = fenster.aendern.read();
    let (zurueck, vor, laeuft) = (
        a.geschichte.kann_zurueck(),
        a.geschichte.kann_vor(),
        a.laeuft,
    );
    drop(a);
    let wahl = fenster.auswahl.read();
    let leer = wahl.ist_leer();
    let ein_teil = match wahl.elemente() {
        [Gewaehlt::Teil(t)] => Some(t.to_string()),
        _ => None,
    };
    drop(wahl);
    let fest_da = fenster
        .ebene
        .read()
        .gezeigt
        .as_ref()
        .is_some_and(|b| aktion::fest_vorhanden(&b.0));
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
                title: t!("Neuer Block (B), rechts benennen und konfigurieren; mit gewählten Größen hängt er an ihnen. Auch: Linie vom Anfasser einer Größe zu einer anderen ziehen", "New block (B), name and configure it on the right; with selected quantities it attaches to them. Also: drag a line from one quantity's handle to another"),
                onclick: move |_| { let _ = aktion::block_aus_wahl(fenster); },
                {t!("+ Block", "+ Block")}
            }
            button { r#type: "button", title: t!("Teil eines Bausteins einsetzen (T)", "Insert a part of a component (T)"),
                onclick: move |_| { let _ = aktion::oeffne(fenster, Dialog::NeuesTeil); },
                {t!("+ Teil", "+ Part")}
            }
            button { r#type: "button",
                title: t!("Neue Variantentabelle; mit gewählten Größen werden sie ihre Spalten", "New variant table; selected quantities become its columns"),
                onclick: move |_| aktion::katalog_anlegen(fenster),
                {t!("+ Varianten", "+ Variants")}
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
            button { r#type: "button", disabled: !fest_da,
                title: t!("Automatisch ausrichten (A): gibt Plätze und Drehungen an die Automatik zurück, die der Auswahl, ohne Auswahl die der ganzen Ebene", "Align automatically (A): gives places and rotations back to the layout, those of the selection, without selection those of the whole level"),
                onclick: move |_| { let _ = aktion::ausrichten(fenster); },
                {t!("Automatisch ausrichten", "Align automatically")}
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
    }
}

/// Das Menü der rechten Maustaste: zu einer Linie „Verbindung lösen“ (oder warum das so
/// nicht geht), zu Elementen „Entfernen“ und „Zu Baustein machen“. `breite` und `hoehe`
/// sind die Maße der Fläche (das Menü bleibt darin).
#[component]
pub fn Kontextmenue(breite: f64, hoehe: f64) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Some(m) = fenster.ebene.read().menue.clone() else {
        return rsx! {};
    };
    let mut ebene = fenster.ebene;
    let mut zu = move || ebene.with_mut(|e| e.menue = None);
    let (x, y) = (
        m.x.min(breite - 280.0).max(0.0),
        m.y.min(hoehe - 140.0).max(0.0),
    );
    let stil = format!("left: {x:.0}px; top: {y:.0}px;");
    let (feste, lose, vorhanden) = {
        let e = fenster.ebene.read();
        e.gezeigt.as_ref().map_or((false, false, false), |b| {
            let (f, l) = aktion::fest_und_lose(&b.0, &fenster.auswahl.read());
            (f, l, aktion::fest_vorhanden(&b.0))
        })
    };
    let inhalt = if m.was.is_none() {
        rsx! {
            button { r#type: "button",
                title: t!("Schreibt die Plätze, die die Automatik gewählt hat, als @ in den Text", "Writes the places the layout chose into the text as @"),
                onclick: move |_| { zu(); let _ = aktion::alle_festhalten(fenster); },
                span { {t!("Alle festhalten", "Pin all")} }
            }
            button { r#type: "button", disabled: !vorhanden,
                title: t!("Gibt alle Plätze und Drehungen an die Automatik zurück", "Gives all places and rotations back to the layout"),
                onclick: move |_| { zu(); let _ = aktion::ausrichten(fenster); },
                span { {t!("Automatisch ausrichten", "Align automatically")} }
                kbd { "A" }
            }
        }
    } else if let Some(Gewaehlt::Kante(k)) = &m.was {
        let titel = super::kante::titel(k);
        let bedeutung = super::kante::bedeutung(k);
        match super::kante::loesen(k) {
            Ok(_) => rsx! {
                p { class: "menue-titel mono", "{titel}" }
                p { class: "menue-satz", "{bedeutung}" }
                button { r#type: "button",
                    onclick: move |_| { zu(); let _ = aktion::loeschen(fenster); },
                    span { {t!("Verbindung lösen", "Remove connection")} }
                    kbd { {t!("Entf", "Del")} }
                }
            },
            Err(grund) => rsx! {
                p { class: "menue-titel mono", "{titel}" }
                p { class: "menue-satz", "{bedeutung}" }
                p { class: "menue-satz leise", "{grund}" }
            },
        }
    } else {
        let n = fenster.auswahl.read().elemente().len();
        let groessen = aktion::gewaehlte_groessen(&fenster).len();
        let gruppe = super::gruppenaktion::lage_der_auswahl(&fenster);
        let zeile = gruppe.zeile.is_some();
        rsx! {
            if gruppe.bloecke.len() > 1 {
                button { r#type: "button",
                    title: t!("Die gewählten Blöcke werden ein Block mit mehreren Zeilen.", "The selected blocks become one block with several lines."),
                    onclick: move |_| { zu(); super::gruppenaktion::zusammenfassen(fenster); },
                    span { {t!("Zusammenfassen", "Merge")} }
                }
            }
            if gruppe.kopf.is_some() && !zeile {
                button { r#type: "button",
                    title: t!("Jede Zeile wird wieder ein eigener Block.", "Each line becomes a block of its own again."),
                    onclick: move |_| { zu(); super::gruppenaktion::aufteilen(fenster); },
                    span { {t!("Aufteilen", "Split")} }
                }
            }
            if let Some((_, _, anzahl)) = gruppe.zeile.clone() {
                if anzahl > 1 {
                    button { r#type: "button",
                        title: t!("Die Zeile wird ein eigener Block hinter diesem.", "The line becomes a block of its own after this one."),
                        onclick: move |_| { zu(); super::gruppenaktion::herausloesen(fenster); },
                        span { {t!("Zeile herauslösen", "Detach line")} }
                    }
                }
            }
            button { r#type: "button", disabled: !lose,
                onclick: move |_| { zu(); let _ = aktion::festhalten(fenster); },
                span { {t!("Platz festhalten", "Pin place")} }
            }
            button { r#type: "button", disabled: !feste,
                onclick: move |_| { zu(); let _ = aktion::freigeben(fenster); },
                span { {t!("Platz freigeben", "Release place")} }
            }
            button { r#type: "button",
                onclick: move |_| { zu(); let _ = aktion::drehen(fenster); },
                span { {t!("Drehen", "Rotate")} }
                kbd { {t!("Strg+R", "Ctrl+R")} }
            }
            button { r#type: "button",
                onclick: move |_| { zu(); let _ = aktion::spiegeln(fenster); },
                span { {t!("Spiegeln", "Mirror")} }
            }
            button { r#type: "button",
                onclick: move |_| { zu(); let _ = aktion::loeschen(fenster); },
                span { {if zeile { t!("Zeile löschen".to_owned(), "Delete line".to_owned()) } else if n > 1 { t!(format!("{n} entfernen"), format!("Remove {n}")) } else { t!("Entfernen", "Remove").to_owned() }} }
                kbd { {t!("Entf", "Del")} }
            }
            button { r#type: "button",
                onclick: move |_| { zu(); let _ = aktion::zu_baustein(fenster); },
                span { {t!("Zu Baustein machen …", "Make component …")} }
                kbd { {t!("Strg+G", "Ctrl+G")} }
            }
            if groessen > 0 {
                button { r#type: "button",
                    title: t!("Die gewählten Größen werden Spalten einer Variantentabelle; ihre Werte im Punkt werden die erste Zeile.", "The selected quantities become columns of a variant table; their values in the point become the first row."),
                    onclick: move |_| { zu(); aktion::zu_parametersatz(fenster); },
                    span { {t!("Zu Parametersatz machen", "Make parameter set")} }
                }
            }
        }
    };
    rsx! {
        div { class: "kontextmenue", role: "menu", style: stil,
            oncontextmenu: move |e: MouseEvent| e.prevent_default(),
            {inhalt}
        }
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
    // Eine alte Rückmeldung gehört nicht ins frisch geöffnete Formular.
    use_hook(|| {
        let mut a = fenster.aendern;
        a.with_mut(|a| a.meldung = None);
    });
    let name = use_signal(|| vorbelegt.name.clone());
    let dann = vorbelegt.dann;
    let lauf = vorbelegt.laufgroesse;
    let von = use_signal(|| if lauf { "0".to_owned() } else { String::new() });
    let bis = use_signal(String::new);
    let einheit = use_signal(|| vorbelegt.einheit.clone());
    let beschreibung = use_signal(|| vorbelegt.beschreibung.clone());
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
            }
            if let Some(m) = fenster.aendern.read().meldung.as_ref().filter(|m| m.fehler) {
                p { class: "fehler-satz", role: "alert", "{m.text}" }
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
        .map(|b| {
            b.0.kopf
                .einsetzbar
                .iter()
                .filter(|w| !w.ist_anschlussart())
                .cloned()
                .collect::<Vec<_>>()
        })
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
                                move |_| aktion::teil_anlegen(fenster, &w, gleichnamige(), None)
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
            aendern::vorschau_bestaetigen(fenster, neu);
            crate::tasten::fokus_zurueck();
        }
    };
    let mut aendern_s = fenster.aendern;
    rsx! {
        div { class: "vorschaukarte", role: "dialog",
            p {
                if v.text.trim().is_empty() {
                    {frage_titel(&v.befehl)}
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
            if let Some(m) = fenster.aendern.read().meldung.as_ref().filter(|m| m.fehler) {
                p { class: "fehler-satz", role: "alert", "{m.text}" }
            }
            div { class: "knoepfe",
                button { r#type: "button", class: "haupt", onclick: { let ja = ja.clone(); move |_| ja() }, {ja_text(&v.befehl)} }
                button { r#type: "button", onclick: move |_| { aendern_s.with_mut(|a| a.vorschau = None); crate::tasten::fokus_zurueck(); }, {t!("Abbrechen", "Cancel")} }
            }
        }
    }
}

/// Die Frage der Vorschau, wenn der Dienst keine Sätze mitgibt: sagt, was geschieht.
fn frage_titel(befehl: &protokoll::Befehl) -> String {
    use protokoll::Befehl;
    match befehl {
        Befehl::Aufloesen { teil } => t!(
            format!("Teil „{teil}“ auflösen? Sein Inhalt kommt auf die Ebene."),
            format!("Dissolve part \"{teil}\"? Its contents move onto the level.")
        ),
        Befehl::Zusammenfassen { .. } => t!(
            "Auswahl zu einem Baustein zusammenfassen?",
            "Combine the selection into one component?"
        )
        .to_owned(),
        _ => t!("Diese Änderung durchführen?", "Make this change?").to_owned(),
    }
}

/// Der Knopf zum Bestätigen: nennt die Tat statt „Ja“.
fn ja_text(befehl: &protokoll::Befehl) -> &'static str {
    use protokoll::Befehl;
    match befehl {
        Befehl::Aufloesen { .. } => t!("Auflösen", "Dissolve"),
        Befehl::Zusammenfassen { .. } => t!("Zusammenfassen", "Combine"),
        _ => t!("Durchführen", "Apply"),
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
    // Eine Ablehnung steht im offenen Formular oder in der offenen Vorschaukarte.
    if m.fehler
        && (matches!(
            fenster.ebene.read().dialog,
            Some(aktion::Dialog::NeueGroesse(_))
        ) || aendern_s.read().vorschau.is_some())
    {
        return rsx! {};
    }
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
