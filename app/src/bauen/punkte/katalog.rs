//! Kataloge und einfache Auswahlen als Tabellen unter dem Punktegitter: Werte ändern,
//! Zeilen umbenennen, anlegen und entfernen (mit Vorschau der Folgen), Spalten dazu, eine
//! Zeile für die Frage wählen. Sortieren ändert nur die Anzeige.

use dioxus::prelude::*;
use protokoll::{
    AuswahlName, Befehl, DateiPfad, Gitterkatalog, Katalogaenderung, PunktName, Wahl, ZeilenName,
};

use super::hilfe::{Sortierung, anzeige, ohne_nullen, reihenfolge, volle_zahl, weiter, zeichen};
use super::{in_fragen, ziel, zum_code};
use crate::aendern;
use crate::fenster::Fensterzustand;
use crate::tasten::im_feld;

/// Schickt eine Änderung am Katalog.
fn aendere(fenster: &Fensterzustand, datei: &DateiPfad, a: Katalogaenderung, text: &str) {
    aendern::fuehre(*fenster, ziel(datei), Befehl::Katalog(a), text);
}

/// Fragt erst, was das Entfernen nach sich zieht (Vorschau mit Ja und Nein).
fn entfernen_pruefen(fenster: &Fensterzustand, datei: &DateiPfad, a: Katalogaenderung) {
    let text = match &a {
        Katalogaenderung::SpalteEntfernen { .. } => t!(
            "Spalte entfernt (Strg+Z holt sie zurück)",
            "Column removed (Ctrl+Z brings it back)"
        ),
        _ => t!(
            "Zeile entfernt (Strg+Z holt sie zurück)",
            "Row removed (Ctrl+Z brings it back)"
        ),
    };
    aendern::pruefe(*fenster, ziel(datei), Befehl::Katalog(a), text);
}

/// Ein Katalog als Tabelle.
#[component]
pub fn Katalogtabelle(
    datei: DateiPfad,
    katalog: Gitterkatalog,
    /// Der erste Punkt: Eine leere Frage übernimmt seine Eingänge mit der Wahl.
    erster_punkt: Option<PunktName>,
    /// Die Größen der obersten Ebene, für eine neue Spalte.
    groessen: Vec<String>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut offen = use_signal(|| true);
    let mut sortierung = use_signal(|| None::<Sortierung>);
    let mut umbenennen = use_signal(|| None::<(String, String)>);
    let mut neue_spalte = use_signal(String::new);
    let name = katalog.auswahl.name.to_string();
    let bearbeitbar = katalog.bearbeitbar;
    let ist_katalog = katalog.auswahl.katalog.is_some();
    let (spalten, zeilen): (Vec<String>, Vec<(String, Vec<f64>)>) = match &katalog.auswahl.katalog {
        Some(t) => (
            t.spalten.iter().map(ToString::to_string).collect(),
            t.zeilen
                .eintraege()
                .iter()
                .map(|z| (z.name.to_string(), z.werte.clone()))
                .collect(),
        ),
        None => (
            Vec::new(),
            katalog
                .auswahl
                .zeilen
                .eintraege()
                .iter()
                .map(|z| (z.to_string(), Vec::new()))
                .collect(),
        ),
    };
    let n_spalten = spalten.len();
    let einheiten: Vec<String> = (0..n_spalten)
        .map(|j| {
            katalog
                .spalten
                .get(j)
                .and_then(|i| i.as_ref().map(|i| i.einheit.clone()))
                .unwrap_or_default()
        })
        .collect();
    let namen: Vec<String> = zeilen.iter().map(|z| z.0.clone()).collect();
    let werte: Vec<Vec<f64>> = zeilen.iter().map(|z| z.1.clone()).collect();
    let folge = reihenfolge(&namen, &werte, sortierung());
    // Je Spalte einheitlich geschrieben.
    let spalten_text: Vec<Vec<String>> = (0..n_spalten)
        .map(|j| {
            let w: Vec<(f64, Option<f64>)> = werte
                .iter()
                .map(|z| (z.get(j).copied().unwrap_or(f64::NAN), None))
                .collect();
            crate::format::spalte(&w)
        })
        .collect();
    let gewaehlt = fenster
        .fragen
        .fragen
        .read()
        .von(&datei)
        .frage
        .wahlen
        .iter()
        .find(|w| w.auswahl.als_str() == name)
        .map(|w| w.zeile.to_string());
    let anzahl = zeilen.len();
    let unterschrift = if bearbeitbar {
        t!(format!(" · {anzahl} Zeilen"), format!(" · {anzahl} rows"))
    } else {
        t!(
            format!(
                " · {anzahl} Zeilen, aus einem Baustein oder einer genutzten Datei: bearbeiten dort"
            ),
            format!(" · {anzahl} rows, from a component or a used file: edit there")
        )
    };
    let art = if ist_katalog {
        t!("Katalog", "Catalog")
    } else {
        t!("Auswahl", "Choice")
    };
    let letzte: Vec<String> = (0..n_spalten)
        .map(|j| volle_zahl(zeilen.last().and_then(|z| z.1.get(j).copied())))
        .collect();
    let neue_moeglich: Vec<String> = groessen
        .iter()
        .filter(|g| !spalten.contains(g))
        .cloned()
        .collect();
    let sort = sortierung();
    rsx! {
        div { class: "punkte-katalog",
            div { class: "katalog-kopf",
                button { r#type: "button", class: "klappe", onclick: move |_| { let o = !offen(); offen.set(o); },
                    if offen() { "▾" } else { "▸" }
                }
                h3 { "{art} {name}" }
                span { class: "leise", "{unterschrift}" }
            }
            if offen() {
                div { class: "punkte-rahmen",
                    table { class: "punkte-tabelle katalog",
                        thead {
                            tr {
                                th { class: "punkte-ecke sortierbar", title: t!("Klick sortiert nach dem Zeilennamen (nur die Anzeige)", "Click sorts by row name (display only)"),
                                    onclick: move |_| { let s = weiter(*sortierung.peek(), None); sortierung.set(s); },
                                    {t!("Zeile", "Row")} "{zeichen(sort, None)}"
                                }
                                for (j, g) in spalten.iter().enumerate() {
                                    th { key: "{g}", class: "sortierbar", title: t!("Klick sortiert die Anzeige (der Text bleibt)", "Click sorts the display (the text stays)"),
                                        onclick: move |_| { let s = weiter(*sortierung.peek(), Some(j)); sortierung.set(s); },
                                        Spaltenkopf { info: katalog.spalten.get(j).cloned().flatten(), name: g.clone() }
                                        "{zeichen(sort, Some(j))}"
                                        if bearbeitbar && n_spalten > 1 {
                                            button { r#type: "button", class: "leise entfernen",
                                                title: t!(format!("Spalte {g} entfernen; vorher steht da, welche Blöcke sie brauchen"), format!("Remove column {g}; first it says which blocks need it")),
                                                onclick: {
                                                    let (datei, k, g) = (datei.clone(), name.clone(), g.clone());
                                                    move |e: MouseEvent| {
                                                        e.stop_propagation();
                                                        entfernen_pruefen(&fenster, &datei, Katalogaenderung::SpalteEntfernen { katalog: k.clone(), groesse: g.clone() });
                                                    }
                                                },
                                                "×"
                                            }
                                        }
                                    }
                                }
                                th {}
                            }
                        }
                        tbody {
                            for i in folge.iter().copied() {
                                if let Some((zeile, zw)) = zeilen.get(i) {
                                    tr { key: "{zeile}", class: if gewaehlt.as_deref() == Some(zeile.as_str()) { "gewaehlt" } else { "" },
                                        th { class: "katalog-name",
                                            if umbenennen().is_some_and(|(z, _)| &z == zeile) {
                                                input { r#type: "text", class: "punkte-umbenennen",
                                                    value: "{umbenennen().map(|u| u.1).unwrap_or_default()}",
                                                    onmounted: move |e| async move { let _ = e.data().set_focus(true).await; },
                                                    oninput: { let z = zeile.clone(); move |e: FormEvent| umbenennen.set(Some((z.clone(), e.value()))) },
                                                    onkeydown: {
                                                        let (datei, k, alt) = (datei.clone(), name.clone(), zeile.clone());
                                                        move |e: KeyboardEvent| {
                                                            im_feld(&e);
                                                            match e.key() {
                                                                Key::Enter => {
                                                                    let neu = umbenennen.peek().as_ref().map(|u| u.1.trim().to_owned()).unwrap_or_default();
                                                                    umbenennen.set(None);
                                                                    if !neu.is_empty() && neu != alt {
                                                                        aendere(&fenster, &datei, Katalogaenderung::ZeileUmbenennen { katalog: k.clone(), zeile: alt.clone(), neu }, t!("Zeile umbenannt, überall, wo sie genannt ist (Strg+Z holt es zurück)", "Row renamed, everywhere it is named (Ctrl+Z brings it back)"));
                                                                    }
                                                                }
                                                                Key::Escape => umbenennen.set(None),
                                                                _ => {}
                                                            }
                                                        }
                                                    },
                                                    onblur: move |_| umbenennen.set(None),
                                                }
                                            } else {
                                                code {
                                                    title: if bearbeitbar { t!("Doppelklick benennt um; Strg+Doppelklick zeigt den Code", "Double-click renames; Ctrl+double-click shows the code") } else { t!("Doppelklick zeigt den Code", "Double-click shows the code") },
                                                    ondoubleclick: {
                                                        let z = zeile.clone();
                                                        let sprung = katalog.stellen.get(i).map(|o| o.name.0);
                                                        move |e: MouseEvent| {
                                                            let m = e.modifiers();
                                                            if bearbeitbar && !(m.ctrl() || m.meta()) {
                                                                umbenennen.set(Some((z.clone(), z.clone())));
                                                            } else if let Some(n) = sprung {
                                                                zum_code(fenster, n);
                                                            }
                                                        }
                                                    },
                                                    "{zeile}"
                                                }
                                            }
                                        }
                                        for j in 0..n_spalten {
                                            Katalogzelle {
                                                key: "{j}|{spalten_text.get(j).and_then(|s| s.get(i)).cloned().unwrap_or_default()}",
                                                datei: datei.clone(),
                                                katalog: name.clone(),
                                                zeile: zeile.clone(),
                                                spalte: spalten.get(j).cloned().unwrap_or_default(),
                                                text: zw.get(j).copied().filter(|w| w.is_finite()).map_or_else(
                                                    || spalten_text.get(j).and_then(|s| s.get(i)).map(|t| anzeige(&ohne_nullen(t))).unwrap_or_default(),
                                                    |w| super::hilfe::mit_einheit(&w.to_string(), &einheiten.get(j).cloned().unwrap_or_default()),
                                                ),
                                                roh: zw.get(j).map(ToString::to_string).unwrap_or_default(),
                                                einheit: einheiten.get(j).cloned().unwrap_or_default(),
                                                sprung: katalog.stellen.get(i).and_then(|o| o.werte.get(j)).map(|w| w.0),
                                                bearbeitbar,
                                            }
                                        }
                                        td { class: "katalog-knoepfe",
                                            if bearbeitbar {
                                                button { r#type: "button", class: "leise", title: t!("Neue Zeile darunter, mit den Werten dieser Zeile", "New row below, with this row's values"),
                                                    onclick: {
                                                        let (datei, k, z) = (datei.clone(), name.clone(), zeile.clone());
                                                        let vorlage: Vec<String> = (0..n_spalten).map(|j| volle_zahl(zw.get(j).copied())).collect();
                                                        move |_| aendere(&fenster, &datei, Katalogaenderung::ZeileAnlegen { katalog: k.clone(), name: String::new(), werte: vorlage.clone(), nach: Some(z.clone()) }, t!("Zeile angelegt (Strg+Z holt es zurück)", "Row created (Ctrl+Z brings it back)"))
                                                    },
                                                    {t!("+ darunter", "+ below")}
                                                }
                                                button { r#type: "button", class: "leise entfernen", title: t!("Zeile entfernen; vorher steht da, wer sie wählt", "Remove row; first it says who picks it"),
                                                    onclick: {
                                                        let (datei, k, z) = (datei.clone(), name.clone(), zeile.clone());
                                                        move |_| entfernen_pruefen(&fenster, &datei, Katalogaenderung::ZeileEntfernen { katalog: k.clone(), zeile: z.clone() })
                                                    },
                                                    "×"
                                                }
                                            }
                                            button { r#type: "button", class: "leise", title: t!("Diese Zeile in der Frage wählen", "Pick this row in the question"),
                                                onclick: {
                                                    let (datei, k, z, p) = (datei.clone(), name.clone(), zeile.clone(), erster_punkt.clone());
                                                    move |_| in_fragen(fenster, datei.clone(), p.clone(), Some(Wahl { auswahl: AuswahlName::neu(&k), zeile: ZeilenName::neu(&z) }))
                                                },
                                                {t!("in Fragen wählen", "pick in questions")}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if bearbeitbar {
                    div { class: "katalog-fuss",
                        button { r#type: "button", title: t!("Neue Zeile am Ende, mit den Werten der letzten", "New row at the end, with the values of the last one"),
                            onclick: {
                                let (datei, k) = (datei.clone(), name.clone());
                                move |_| aendere(&fenster, &datei, Katalogaenderung::ZeileAnlegen { katalog: k.clone(), name: String::new(), werte: letzte.clone(), nach: None }, t!("Zeile angelegt (Strg+Z holt es zurück)", "Row created (Ctrl+Z brings it back)"))
                            },
                            {t!("+ Zeile", "+ Row")}
                        }
                        if ist_katalog {
                            input { r#type: "text", class: "katalog-neue-spalte", list: "groessen-{name}",
                                placeholder: t!("+ Spalte: Größe", "+ Column: quantity"),
                                value: "{neue_spalte}",
                                oninput: move |e| neue_spalte.set(e.value()),
                                onkeydown: {
                                    let (datei, k) = (datei.clone(), name.clone());
                                    move |e: KeyboardEvent| {
                                        im_feld(&e);
                                        if e.key() == Key::Enter {
                                            let g = neue_spalte.peek().trim().to_owned();
                                            if !g.is_empty() {
                                                neue_spalte.set(String::new());
                                                aendere(&fenster, &datei, Katalogaenderung::SpalteAnlegen { katalog: k.clone(), groesse: g, werte: vec!["1".to_owned(); anzahl] }, t!("Spalte angelegt, alle Werte stehen auf 1 und sind einzutragen (Strg+Z nimmt sie zurück)", "Column created, all values are 1 and need to be filled in (Ctrl+Z takes it back)"));
                                            }
                                        }
                                    }
                                },
                            }
                            datalist { id: "groessen-{name}",
                                for g in neue_moeglich {
                                    option { key: "{g}", value: "{g}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Kopf einer Katalogspalte: Beschreibung und Zeichen (die Einheit steht an den Werten).
#[component]
fn Spaltenkopf(info: Option<protokoll::GroesseInfo>, name: String) -> Element {
    let beschreibung = info.map(|i| i.beschreibung).unwrap_or_default();
    rsx! {
        span { class: "punkte-beschreibung", "{beschreibung}" }
        " "
        code { "{name}" }
    }
}

/// Ein Wert eines Katalogs.
#[component]
fn Katalogzelle(
    datei: DateiPfad,
    katalog: String,
    zeile: String,
    spalte: String,
    text: String,
    /// Der Wert in der Einheit der Spalte, wie ihn der Kern liest.
    roh: String,
    einheit: String,
    sprung: Option<usize>,
    bearbeitbar: bool,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut wert = use_signal(|| text.clone());
    let titel = sprung
        .map(|n| {
            t!(
                format!("Zeile {n} im Code; Doppelklick zeigt sie"),
                format!("Line {n} in code; double-click shows it")
            )
        })
        .unwrap_or_default();
    if !bearbeitbar {
        return rsx! {
            td { class: "katalog-wert", title: "{titel}",
                ondoubleclick: move |_| { if let Some(n) = sprung { zum_code(fenster, n); } },
                "{text}"
            }
        };
    }
    rsx! {
        td { class: "katalog-wert",
            input { r#type: "text", class: "punkte-wert", title: "{titel}", value: "{wert}",
                oninput: move |e| wert.set(e.value()),
                onkeydown: {
                    let alt = text.clone();
                    move |e: KeyboardEvent| {
                        im_feld(&e);
                        if e.key() == Key::Escape {
                            wert.set(alt.clone());
                        }
                    }
                },
                ondoubleclick: move |_| { if let Some(n) = sprung { zum_code(fenster, n); } },
                onchange: move |_| {
                    let eingabe = wert.peek().trim().to_owned();
                    let neu = match crate::eingabe::in_einheit(&eingabe, &einheit) {
                        crate::eingabe::Umgerechnet::Zahl(t) => t,
                        crate::eingabe::Umgerechnet::OhneEinheit => eingabe,
                        crate::eingabe::Umgerechnet::Fehler(f) => {
                            fenster.aendern.clone().with_mut(|a| a.melde(f, true));
                            return;
                        }
                    };
                    let neu = protokoll::dezimalpunkt(&neu).into_owned();
                    let gleich = neu.parse::<f64>().ok().zip(roh.parse::<f64>().ok()).is_some_and(|(a, b)| (a - b).abs() <= 1e-12 * a.abs().max(b.abs()));
                    if neu.is_empty() || neu == roh || gleich {
                        return;
                    }
                    aendere(&fenster, &datei, Katalogaenderung::Zelle { katalog: katalog.clone(), zeile: zeile.clone(), spalte: spalte.clone(), wert: neu }, t!("Wert gesetzt (Strg+Z holt ihn zurück)", "Value set (Ctrl+Z brings it back)"));
                },
            }
        }
    }
}

/// Einen Katalog oder eine einfache Auswahl anlegen.
#[component]
pub fn KatalogNeu(datei: DateiPfad) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut offen = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut spalten = use_signal(String::new);
    let mut anlegen = move |datei: &DateiPfad| {
        let liste: Vec<String> = spalten
            .peek()
            .split([',', ' '])
            .map(str::trim)
            .filter(|g| !g.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        let text = if liste.is_empty() {
            t!(
                "Auswahl angelegt (Strg+Z holt es zurück)",
                "Choice created (Ctrl+Z brings it back)"
            )
        } else {
            t!(
                "Katalog angelegt (Strg+Z holt es zurück)",
                "Catalog created (Ctrl+Z brings it back)"
            )
        };
        let n = name.peek().trim().to_owned();
        aendere(
            &fenster,
            datei,
            Katalogaenderung::Neu {
                name: n,
                spalten: liste,
            },
            text,
        );
        offen.set(false);
        name.set(String::new());
        spalten.set(String::new());
    };
    if !offen() {
        return rsx! {
            div { class: "katalog-neu",
                button { r#type: "button", title: t!("Einen Katalog (Tabelle mit Spalten) oder eine einfache Auswahl anlegen", "Create a catalog (table with columns) or a simple choice"),
                    onclick: move |_| offen.set(true),
                    {t!("+ Katalog oder Auswahl", "+ Catalog or choice")}
                }
            }
        };
    }
    rsx! {
        div { class: "katalog-neu",
            input { r#type: "text", placeholder: t!("Name (leer: Katalog)", "Name (empty: catalog)"), value: "{name}",
                onmounted: move |e| async move { let _ = e.data().set_focus(true).await; },
                oninput: move |e| name.set(e.value()),
                onkeydown: { let d = datei.clone(); move |e: KeyboardEvent| { im_feld(&e); if e.key() == Key::Enter { anlegen(&d); } } },
            }
            input { r#type: "text", class: "breit", placeholder: t!("Spalten: Größen mit Komma; leer: einfache Auswahl", "Columns: quantities separated by commas; empty: simple choice"), value: "{spalten}",
                oninput: move |e| spalten.set(e.value()),
                onkeydown: { let d = datei.clone(); move |e: KeyboardEvent| { im_feld(&e); if e.key() == Key::Enter { anlegen(&d); } } },
            }
            button { r#type: "button", class: "haupt", onclick: { let d = datei.clone(); move |_| anlegen(&d) }, {t!("anlegen", "create")} }
            button { r#type: "button", onclick: move |_| offen.set(false), {t!("abbrechen", "cancel")} }
        }
    }
}
