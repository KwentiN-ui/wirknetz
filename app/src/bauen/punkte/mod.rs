//! Die Punkte als Tabelle: die dritte Ansicht in der Mitte von Bauen (neben Ebene und
//! Code). Zeilen sind Größen (Beschreibung, Zeichen, Einheit) und Auswahlen, Spalten die
//! Punkte des Modells. Eine Zelle ändern schickt `PunktWerte`; eine leere Zelle heißt, der
//! Punkt nennt die Größe nicht. Darunter stehen die Kataloge als Tabellen.

pub mod hilfe;
pub mod katalog;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use dioxus::prelude::*;
use protokoll::{
    Befehl, DateiPfad, Ebenenwahl, GitterAnfrage, Gitterart, Gitterzeile, Gitterzelle,
    Modellgueltigkeit, PunktName, Punktgitter, Punktsetzung,
};

use crate::aendern::{self, Ziel};
use crate::arbeit::{Abfrage, im_hintergrund, use_abfrage};
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::eingabe::{Umgerechnet, in_einheit};
use crate::fenster::{Fensterzustand, Vorwahl};
use crate::projekt::OrdnerZeiger;
use crate::tasten::im_feld;

use hilfe::{anzeige, kurz, nachbar, sichtbar, zellentitel};

/// Das gelesene Gitter einer Datei.
#[derive(Debug, Clone, PartialEq)]
pub struct Gitterstand {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Das Gitter oder warum es fehlt.
    pub gitter: Result<Punktgitter, String>,
}

fn hole(
    (ordner, datei, _): (
        Option<OrdnerZeiger>,
        Option<DateiPfad>,
        protokoll::Ordnerstand,
    ),
) -> Option<Gitterstand> {
    let ordner = ordner?;
    let datei = datei?;
    let gitter = ordner
        .0
        .bestand()
        .punktgitter(&GitterAnfrage {
            datei: datei.clone(),
        })
        .map_err(|f| f.to_string());
    Some(Gitterstand { datei, gitter })
}

/// Felder des Gitters, um den Fokus mit Enter und den Pfeilen zu bewegen.
#[derive(Clone, Default)]
pub struct Felder(Rc<RefCell<HashMap<String, Rc<MountedData>>>>);

impl PartialEq for Felder {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Felder {
    fn merke(&self, schluessel: String, feld: Rc<MountedData>) {
        self.0.borrow_mut().insert(schluessel, feld);
    }

    /// Setzt den Fokus auf das Feld `schluessel`, wenn es da ist.
    fn fokus(&self, schluessel: &str) {
        let feld = self.0.borrow().get(schluessel).cloned();
        if let Some(f) = feld {
            spawn(async move {
                let _ = f.set_focus(true).await;
            });
        }
    }
}

/// Schlüssel eines Felds: Zeile (Name der Größe) und Spalte (Punkt).
fn feldname(zeile: &str, spalte: usize) -> String {
    format!("{zeile}|{spalte}")
}

/// Ziel der Befehle des Gitters: die oberste Ebene der Datei.
fn ziel(datei: &DateiPfad) -> Ziel {
    Ziel {
        datei: datei.clone(),
        ebene: Ebenenwahl::Oberste,
    }
}

/// Übernimmt den Punkt `name` als Start der Frage an `datei` und wechselt zu Fragen; mit
/// `wahl` wählt die Frage dazu eine Zeile eines Katalogs (dann nur, wenn sie noch leer ist).
pub fn in_fragen(
    fenster: Fensterzustand,
    datei: DateiPfad,
    punkt: Option<PunktName>,
    wahl: Option<protokoll::Wahl>,
) {
    let ordner = fenster
        .projekt
        .peek()
        .offen()
        .map(|o| Rc::new(std::sync::Arc::clone(&o.projekt.ordner)));
    let mut fragen = fenster.fragen.fragen;
    let mut vorwahl = fenster.vorwahl;
    let _ = dioxus::dioxus_core::spawn_forever(async move {
        let leer = fragen.peek().von(&datei).frage.groessen.is_empty();
        // Mit einer Wahl übernimmt nur eine leere Frage den Punkt (sonst bliebe, was dasteht).
        let punkt = punkt.filter(|_| wahl.is_none() || leer);
        let info = match (punkt, ordner) {
            (Some(p), Some(o)) => {
                let o = std::sync::Arc::clone(&o);
                let modell = datei.modell();
                im_hintergrund(move || o.bestand().punkte(&modell))
                    .await
                    .and_then(Result::ok)
                    .and_then(|l| l.eintraege().iter().find(|i| i.name == p).cloned())
            }
            _ => None,
        };
        {
            let mut f = fragen.write();
            let stand = f.fuer(&datei);
            if let Some(i) = &info {
                stand.uebernimm_punkt(i);
            }
            if let Some(w) = wahl {
                stand.frage.waehle(w);
            }
        }
        vorwahl.set(Vorwahl::Fragen);
    });
}

/// Die Ansicht „Punkte“: Werkzeuge, Tabelle, Kataloge.
#[component]
pub fn Punkteansicht() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let stand = use_abfrage(
        move || {
            let p = fenster.projekt.read();
            let offen = p.offen();
            (
                offen.map(|o| OrdnerZeiger(std::sync::Arc::clone(&o.projekt.ordner))),
                offen.and_then(|o| o.datei.clone()),
                (fenster.stand)(),
            )
        },
        hole,
    );
    let mut filter = use_signal(String::new);
    let mut nur_unterschiede = use_signal(|| false);
    let felder = use_hook(Felder::default);
    let a = fenster.aendern.read();
    let (kann_zurueck, kann_vor, laeuft) = (
        a.geschichte.kann_zurueck(),
        a.geschichte.kann_vor(),
        a.laeuft,
    );
    drop(a);
    let s = match &*stand.read() {
        Abfrage::Laeuft => {
            return rsx! { p { class: "leise punkte-rand", {t!("Lade die Punkte …", "Loading the points …")} } };
        }
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler punkte-rand", {t!("Die Punkte ließen sich nicht lesen.", "The points could not be read.")} } };
        }
        Abfrage::Da(None) => {
            return rsx! { p { class: "leise punkte-rand", {t!("Keine Datei offen.", "No file open.")} } };
        }
        Abfrage::Da(Some(s)) => s.clone(),
    };
    let datei = s.datei.clone();
    let datei_neu = s.datei.clone();
    rsx! {
        div { class: "punkteansicht",
            div { class: "punkte-werkzeuge",
                input { r#type: "search", class: "punkte-filter",
                    placeholder: t!("Zeilen filtern: Beschreibung, Zeichen, Einheit, Teil", "Filter rows: description, symbol, unit, part"),
                    value: "{filter}",
                    oninput: move |e| filter.set(e.value()),
                    onkeydown: move |e| im_feld(&e),
                }
                label { class: "kreuz", title: t!("Nur Zeilen, in denen sich die Punkte unterscheiden", "Only rows in which the points differ"),
                    input { r#type: "checkbox", checked: nur_unterschiede(),
                        onchange: move |e| nur_unterschiede.set(e.checked()),
                    }
                    {t!("nur Unterschiede", "differences only")}
                }
                button { r#type: "button", title: t!("Einen neuen, leeren Punkt anlegen", "Create a new, empty point"),
                    onclick: {
                        let datei = datei_neu.clone();
                        move |_| aendern::fuehre(fenster, ziel(&datei), Befehl::PunktAnlegen { name: String::new(), werte: Vec::new(), wahlen: Vec::new(), ersetzen: false }, t!("Punkt angelegt (Strg+Z holt es zurück)", "Point created (Ctrl+Z brings it back)"))
                    },
                    {t!("+ Punkt", "+ Point")}
                }
                span { class: "trenner" }
                button { r#type: "button", title: t!("Rückgängig (Strg+Z)", "Undo (Ctrl+Z)"), disabled: !kann_zurueck,
                    onclick: move |_| aendern::rueckgaengig(fenster), "↶"
                }
                button { r#type: "button", title: t!("Wiederholen (Strg+Umschalt+Z)", "Redo (Ctrl+Shift+Z)"), disabled: !kann_vor,
                    onclick: move |_| aendern::wiederholen(fenster), "↷"
                }
                if laeuft {
                    span { class: "leise", {t!("speichert …", "saving …")} }
                }
                // Die Rückmeldung in der Kopfzeile: Sie verdeckt keine Zeile der Tabelle.
                div { class: "punkte-rueckmeldung", crate::ebene::leiste::Rueckmeldung {} }
            }
            div { class: "punkte-meldung",
                crate::ebene::leiste::Vorschaukarte {}
            }
            match s.gitter {
                Err(f) => rsx! { p { class: "meldung fehler punkte-rand", "{f}" } },
                Ok(g) => rsx! {
                    Gittertabelle { datei, gitter: g, filter, nur_unterschiede, felder }
                },
            }
        }
    }
}

/// Satz über einen alten Rechenstand (die Datei hat Fehler).
fn altstand(g: &Punktgitter) -> Option<String> {
    match &g.rechenstand.modell {
        Modellgueltigkeit::Fehlerfrei => None,
        Modellgueltigkeit::LetzterGuterStand { erste, .. } => Some(t!(
            format!(
                "Die Datei hat Fehler; die Werte sind auf dem letzten Stand ohne Fehler gerechnet ({}, Zeile {}: {}).",
                erste.datei, erste.stelle.zeile, erste.satz
            ),
            format!(
                "The file has errors; the values use the last state without errors ({}, line {}: {}).",
                erste.datei, erste.stelle.zeile, erste.satz
            )
        )),
    }
}

/// Die Tabelle eines gelesenen Gitters.
#[component]
fn Gittertabelle(
    datei: DateiPfad,
    gitter: Punktgitter,
    filter: Signal<String>,
    nur_unterschiede: Signal<bool>,
    felder: Felder,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut weitere = use_signal(Vec::<String>::new);
    let mut neu_zeile = use_signal(String::new);
    let f = filter();
    let nur = nur_unterschiede();
    let n = gitter.punkte.len();
    let zu_sehen: Vec<bool> = gitter.zeilen.iter().map(|z| sichtbar(z, &f, nur)).collect();
    // Je Zeile der Name, für die Nachbarn beim Bewegen mit Enter und Pfeilen.
    let namen: Vec<String> = gitter
        .zeilen
        .iter()
        .map(|z| z.art.name().to_owned())
        .collect();
    let abgelehnt = fenster.aendern.read().abgelehnt;
    let auswahl = fenster.auswahl.read().clone();

    let mut koerper: Vec<Element> = Vec::new();
    let mut gruppe_vorher: Option<&str> = None;
    for (zi, z) in gitter.zeilen.iter().enumerate() {
        if gruppe_vorher != Some(z.gruppe.as_str()) {
            gruppe_vorher = Some(z.gruppe.as_str());
            let titel = if z.gruppe.is_empty() {
                t!("Oberste Ebene", "Top level").to_owned()
            } else {
                t!(format!("Teil {}", z.gruppe), format!("Part {}", z.gruppe))
            };
            // Die Gruppe verschwindet, wenn keine ihrer Zeilen zu sehen ist.
            let leer = !gitter
                .zeilen
                .iter()
                .zip(&zu_sehen)
                .any(|(y, s)| *s && y.gruppe == z.gruppe);
            koerper.push(rsx! {
                tr { key: "gruppe:{z.gruppe}", class: if leer { "punkte-gruppe verborgen" } else { "punkte-gruppe" },
                    th { colspan: "{n + 1}", "{titel}" }
                }
            });
        }
        let oben = nachbar(&zu_sehen, zi, false).and_then(|i| namen.get(i).cloned());
        let unten = nachbar(&zu_sehen, zi, true).and_then(|i| namen.get(i).cloned());
        let zeile_rsx = Gitterreihe(GitterreiheProps {
            datei: datei.clone(),
            zeile: z.clone(),
            punkte: gitter.punkte.iter().map(|p| p.name.to_string()).collect(),
            sichtbar: zu_sehen.get(zi).copied().unwrap_or(true),
            gewaehlt: match &z.art {
                Gitterart::Groesse(g) => auswahl.enthaelt(&Gewaehlt::Groesse(g.name.clone())),
                Gitterart::Auswahl(a) => auswahl.enthaelt(&Gewaehlt::Auswahl(a.name.clone())),
            },
            oben,
            unten,
            felder: felder.clone(),
            abgelehnt,
        });
        koerper.push(rsx! {
            Fragment { key: "zeile:{z.art.name()}", {zeile_rsx} }
        });
    }
    let leer = gitter.punkte.is_empty();
    let groessen_oben: Vec<String> = gitter
        .zeilen
        .iter()
        .filter_map(|z| match &z.art {
            Gitterart::Groesse(g) if z.gruppe.is_empty() => Some(g.name.to_string()),
            _ => None,
        })
        .collect();
    let erster_punkt = gitter.punkte.first().map(|p| p.name.clone());
    rsx! {
        div { class: "punkte-inhalt",
            if let Some(t) = altstand(&gitter) {
                p { class: "meldung warnung punkte-rand", "{t}" }
            }
            if leer {
                p { class: "leise punkte-rand",
                    {t!("Das Modell hat noch keinen Punkt. „+ Punkt“ legt einen an, oder in einer Frage „als Punkt speichern“.", "The model has no point yet. “+ Point” creates one, or “save as point” in a question.")}
                }
            }
            div { class: "punkte-rahmen",
                table { class: "punkte-tabelle",
                    thead {
                        tr {
                            th { class: "punkte-ecke", {t!("Größe", "Quantity")} }
                            for (i, p) in gitter.punkte.iter().enumerate() {
                                Punktkopf { key: "{p.name}", datei: datei.clone(), gitter: gitter.clone(), spalte: i }
                            }
                        }
                    }
                    tbody {
                        {koerper.into_iter()}
                        for name in weitere() {
                            tr { key: "weitere:{name}", class: "punkte-zeile",
                                th { class: "punkte-groesse", code { "{name}" } }
                                for (i, p) in gitter.punkte.iter().enumerate() {
                                    td { key: "{i}", class: "punkte-zelle leer",
                                        input { r#type: "text", class: "punkte-wert",
                                            onkeydown: move |e| im_feld(&e),
                                            onchange: {
                                                let (datei, punkt, groesse) = (datei.clone(), p.name.to_string(), name.clone());
                                                move |e: FormEvent| {
                                                    let neu = protokoll::dezimalpunkt(e.value().trim()).into_owned();
                                                    if neu.is_empty() {
                                                        return;
                                                    }
                                                    aendern::fuehre(fenster, ziel(&datei), Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![Punktsetzung::Wert { groesse: groesse.clone(), wert: neu }] }, t!("Wert gesetzt (Strg+Z holt ihn zurück)", "Value set (Ctrl+Z brings it back)"));
                                                }
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if gitter.weitere > 0 {
                p { class: "leise punkte-rand",
                    {t!(format!("{} weitere Größen und Auswahlen nennt noch kein Punkt. ", gitter.weitere), format!("{} more quantities and choices are not named by any point yet. ", gitter.weitere))}
                    input { r#type: "text", placeholder: t!("Name oder Pfad dazunehmen", "Add a name or path"),
                        value: "{neu_zeile}",
                        oninput: move |e| neu_zeile.set(e.value()),
                        onkeydown: move |e: KeyboardEvent| {
                            im_feld(&e);
                            if e.key() == Key::Enter {
                                let name = neu_zeile.peek().trim().to_owned();
                                if !name.is_empty() {
                                    weitere.write().push(name);
                                    neu_zeile.set(String::new());
                                }
                            }
                        },
                    }
                }
            }
            for k in gitter.kataloge.iter() {
                katalog::Katalogtabelle { key: "{k.auswahl.name}", datei: datei.clone(), katalog: k.clone(), erster_punkt: erster_punkt.clone(), groessen: groessen_oben.clone() }
            }
            katalog::KatalogNeu { datei: datei.clone() }
        }
    }
}

/// Der Kopf einer Punktspalte: Name (Doppelklick benennt um) und Knöpfe.
#[component]
fn Punktkopf(datei: DateiPfad, gitter: Punktgitter, spalte: usize) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut umbenennen = use_signal(|| None::<String>);
    let Some(p) = gitter.punkte.get(spalte) else {
        return rsx! {};
    };
    let name = p.name.to_string();
    let zeile_im_text = p.zeile;
    let kopiere = {
        let (datei, name, zeilen) = (datei.clone(), name.clone(), gitter.zeilen.clone());
        move |_| {
            let mut werte = Vec::new();
            let mut wahlen = Vec::new();
            for z in &zeilen {
                if let Some(Some(c)) = z.zellen.get(spalte) {
                    match &z.art {
                        Gitterart::Groesse(g) => werte.push((g.name.to_string(), c.text.clone())),
                        Gitterart::Auswahl(a) => wahlen.push((a.name.to_string(), c.text.clone())),
                    }
                }
            }
            aendern::fuehre(
                fenster,
                ziel(&datei),
                Befehl::PunktAnlegen {
                    name: name.clone(),
                    werte,
                    wahlen,
                    ersetzen: false,
                },
                t!(
                    "Punkt kopiert (Strg+Z holt es zurück)",
                    "Point copied (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    let umbenannt = {
        let (datei, alt) = (datei.clone(), name.clone());
        move |neu: String| {
            umbenennen.set(None);
            let neu = neu.trim().to_owned();
            if !neu.is_empty() && neu != alt {
                aendern::fuehre(
                    fenster,
                    ziel(&datei),
                    Befehl::Umbenennen {
                        element: format!("punkt:{alt}"),
                        neu,
                    },
                    t!(
                        "Punkt umbenannt (Strg+Z holt es zurück)",
                        "Point renamed (Ctrl+Z brings it back)"
                    ),
                );
            }
        }
    };
    let umbenannt = use_callback(umbenannt);
    rsx! {
        th { class: "punkte-punkt",
            if let Some(w) = umbenennen() {
                input { r#type: "text", class: "punkte-umbenennen", value: "{w}",
                    onmounted: move |e| async move { let _ = e.data().set_focus(true).await; },
                    oninput: move |e| umbenennen.set(Some(e.value())),
                    onkeydown: move |e: KeyboardEvent| {
                        im_feld(&e);
                        match e.key() {
                            Key::Enter => umbenannt.call(umbenennen.peek().clone().unwrap_or_default()),
                            Key::Escape => umbenennen.set(None),
                            _ => {}
                        }
                    },
                    onblur: move |_| umbenennen.set(None),
                }
            } else {
                span { class: "punkte-punktname", title: t!("Doppelklick benennt um", "Double-click renames"),
                    ondoubleclick: { let n = name.clone(); move |_| umbenennen.set(Some(n.clone())) },
                    "{name}"
                }
            }
            span { class: "punkte-punktknoepfe",
                button { r#type: "button", class: "leise",
                    title: t!("Diesen Punkt als Start der Frage nehmen: seine Eingänge werden bekannt", "Use this point as the question's start: its inputs become known"),
                    onclick: { let (datei, p) = (datei.clone(), p.name.clone()); move |_| in_fragen(fenster, datei.clone(), Some(p.clone()), None) },
                    {t!("als Start", "as start")}
                }
                button { r#type: "button", class: "leise", title: t!("Kopie dieses Punkts anlegen", "Create a copy of this point"), onclick: kopiere, {t!("kopieren", "copy")} }
                button { r#type: "button", class: "leise", title: t!("umbenennen", "rename"),
                    onclick: { let n = name.clone(); move |_| umbenennen.set(Some(n.clone())) },
                    {t!("umbenennen", "rename")}
                }
                button { r#type: "button", class: "leise",
                    title: t!(format!("Im Code zeigen (Zeile {zeile_im_text})"), format!("Show in code (line {zeile_im_text})")),
                    onclick: move |_| zum_code(fenster, zeile_im_text),
                    "Code"
                }
                button { r#type: "button", class: "leise entfernen", title: t!("Punkt entfernen (Strg+Z holt ihn zurück)", "Remove point (Ctrl+Z brings it back)"),
                    onclick: { let (datei, n) = (datei.clone(), name.clone()); move |_| aendern::fuehre(fenster, ziel(&datei), Befehl::Entfernen(vec![format!("punkt:{n}")]), t!("Punkt entfernt (Strg+Z holt ihn zurück)", "Point removed (Ctrl+Z brings it back)")) },
                    "×"
                }
            }
        }
    }
}

/// Zeigt Zeile `zeile` der offenen Datei im Code.
pub fn zum_code(fenster: Fensterzustand, zeile: usize) {
    crate::code::springe(fenster, zeile);
}

/// Eine Zeile des Gitters: Kopf (Klick wählt die Größe) und je Punkt eine Zelle.
#[component]
fn Gitterreihe(
    datei: DateiPfad,
    zeile: Gitterzeile,
    punkte: Vec<String>,
    sichtbar: bool,
    gewaehlt: bool,
    oben: Option<String>,
    unten: Option<String>,
    felder: Felder,
    abgelehnt: u64,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let n = punkte.len();
    let z = &zeile;
    let zeile_folgt = z.zellen.iter().flatten().any(|c| c.folge);
    // Jeder Punkt nennt die Größe nicht, aber jeder bestimmt sie schon: blass, hier fehlt
    // nichts.
    let bestimmt_ganz = n > 0
        && (0..n).all(|i| {
            z.zellen.get(i).is_some_and(Option::is_none)
                && z.folgt.get(i).copied().flatten().is_some()
        });
    let nur_folge = zeile_folgt && z.zellen.iter().flatten().all(|c| c.folge);
    let mut klasse = String::from("punkte-zeile");
    for (an, k) in [
        (!sichtbar, " verborgen"),
        (gewaehlt, " gewaehlt"),
        (nur_folge, " folgt"),
        (bestimmt_ganz, " bestimmt"),
    ] {
        if an {
            klasse.push_str(k);
        }
    }
    let wahl = match &z.art {
        Gitterart::Groesse(g) => Gewaehlt::Groesse(g.name.clone()),
        Gitterart::Auswahl(a) => Gewaehlt::Auswahl(a.name.clone()),
    };
    let mut auswahl_s = fenster.auswahl;
    let kopf = match &z.art {
        Gitterart::Groesse(g) => {
            let bereich = super::saetze::bereich_text(g.bereich);
            let k = kurz(g.name.als_str()).to_owned();
            let beschreibung = if g.beschreibung.is_empty() {
                k.clone()
            } else {
                g.beschreibung.clone()
            };
            rsx! {
                span { class: "punkte-beschreibung", "{beschreibung}" }
                " "
                code { class: "punkte-zeichen", title: if bereich.is_empty() { String::new() } else { t!(format!("Bereich {bereich}"), format!("Range {bereich}")) }, "{k}" }
            }
        }
        Gitterart::Auswahl(a) => {
            let k = kurz(a.name.als_str()).to_owned();
            rsx! {
                span { class: "punkte-beschreibung", {t!("Auswahl ", "Choice ")} }
                code { class: "punkte-zeichen", "{k}" }
            }
        }
    };
    let name = z.art.name().to_owned();
    rsx! {
        tr { class: "{klasse}",
            th { class: "punkte-groesse", title: t!("Klick wählt die Größe in Ebene und Eigenschaften", "Click selects the quantity in level and properties"),
                onclick: move |_| auswahl_s.set(Auswahl::nur(wahl.clone())),
                {kopf}
            }
            for (i, punkt) in punkte.iter().enumerate() {
                Zelle {
                    key: "{i}|{abgelehnt}|{z.zellen.get(i).cloned().flatten().map(|c| c.text).unwrap_or_default()}",
                    datei: datei.clone(),
                    art: z.art.clone(),
                    punkt: punkt.clone(),
                    spalte: i,
                    zelle: z.zellen.get(i).cloned().flatten(),
                    bestimmt: if z.zellen.get(i).is_some_and(Option::is_none) { z.folgt.get(i).copied().flatten() } else { None },
                    folge_sonst: zeile_folgt,
                    zeile: name.clone(),
                    oben: oben.clone(),
                    unten: unten.clone(),
                    felder: felder.clone(),
                }
            }
        }
    }
}

/// Eine Zelle: ein Wert (Textfeld) oder eine Wahl (Liste).
#[component]
fn Zelle(
    datei: DateiPfad,
    art: Gitterart,
    punkt: String,
    spalte: usize,
    zelle: Option<Gitterzelle>,
    bestimmt: Option<f64>,
    folge_sonst: bool,
    zeile: String,
    oben: Option<String>,
    unten: Option<String>,
    felder: Felder,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let roh = zelle.as_ref().map(|c| c.text.clone()).unwrap_or_default();
    // Werte lesbar mit Einheit (`5,76 mm`); das Feld liest eine Eingabe mit Einheit wieder.
    let einheit_zelle = match &art {
        Gitterart::Groesse(g) => g.einheit.clone(),
        Gitterart::Auswahl(_) => String::new(),
    };
    let lesbar = |w: f64| hilfe::mit_einheit(&w.to_string(), &einheit_zelle);
    let alt = if roh.is_empty() || matches!(art, Gitterart::Auswahl(_)) {
        anzeige(&roh)
    } else {
        hilfe::mit_einheit(&roh, &einheit_zelle)
    };
    let mut wert = use_signal(|| alt.clone());
    // Enter und das folgende `change` schicken denselben Wert nur einmal.
    let mut gesendet = use_signal(|| None::<String>);
    let ausserhalb = zelle.as_ref().is_some_and(|c| c.ausserhalb);
    let folge = zelle.as_ref().is_some_and(|c| c.folge);
    let modellwert = zelle.as_ref().and_then(|c| c.modellwert);
    let mut klasse_td = String::from("punkte-zelle");
    for (an, k) in [
        (zelle.is_none(), " leer"),
        (folge, " folge"),
        (bestimmt.is_some(), " bestimmt"),
    ] {
        if an {
            klasse_td.push_str(k);
        }
    }
    let modell_text = modellwert.map(lesbar);
    let feld = match &art {
        Gitterart::Groesse(g) => {
            let mut klasse = String::from("punkte-wert");
            for (an, k) in [
                (ausserhalb, " ausserhalb"),
                (folge, " folge"),
                (modellwert.is_some(), " widerspricht"),
                (bestimmt.is_some(), " bestimmt"),
            ] {
                if an {
                    klasse.push_str(k);
                }
            }
            let bestimmt_text = bestimmt.map(lesbar).unwrap_or_default();
            let stelle = zelle.as_ref().map(|c| {
                t!(
                    format!(
                        "Zeile {}, Spalte {}; Doppelklick zeigt den Code",
                        c.zeile, c.spalte
                    ),
                    format!(
                        "Line {}, column {}; double-click shows the code",
                        c.zeile, c.spalte
                    )
                )
            });
            let titel = if bestimmt.is_some() {
                t!(
                    format!(
                        "Folgt schon aus den Werten dieses Punkts: {bestimmt_text}. Hier ist nichts einzutragen."
                    ),
                    format!(
                        "Already follows from this point's values: {bestimmt_text}. Nothing to enter here."
                    )
                )
            } else {
                zellentitel(
                    ausserhalb,
                    folge || (zelle.is_none() && folge_sonst),
                    modellwert,
                    stelle.as_deref(),
                )
            };
            let sprung = zelle.as_ref().map(|c| c.zeile);
            let groesse = g.name.to_string();
            let einheit = g.einheit.clone();
            let mut setze = {
                let (datei, punkt, roh) = (datei.clone(), punkt.clone(), roh.clone());
                move || {
                    let eingabe = wert.peek().trim().to_owned();
                    let neu = match in_einheit(&eingabe, &einheit) {
                        Umgerechnet::Zahl(t) => t,
                        Umgerechnet::OhneEinheit => eingabe,
                        Umgerechnet::Fehler(f) => {
                            fenster.aendern.clone().with_mut(|a| a.melde(f, true));
                            return;
                        }
                    };
                    let neu = protokoll::dezimalpunkt(&neu).into_owned();
                    if neu == roh || gesendet.peek().as_deref() == Some(neu.as_str()) {
                        return;
                    }
                    gesendet.set(Some(neu.clone()));
                    let s = if neu.is_empty() {
                        Punktsetzung::OhneWert {
                            groesse: groesse.clone(),
                        }
                    } else {
                        Punktsetzung::Wert {
                            groesse: groesse.clone(),
                            wert: neu,
                        }
                    };
                    aendern::fuehre(
                        fenster,
                        ziel(&datei),
                        Befehl::PunktWerte {
                            punkt: punkt.clone(),
                            aenderungen: vec![s],
                        },
                        t!(
                            "Wert gesetzt (Strg+Z holt ihn zurück)",
                            "Value set (Ctrl+Z brings it back)"
                        ),
                    );
                }
            };
            let setze = use_callback(move |()| setze());
            let schluessel = feldname(&zeile, spalte);
            let felder2 = felder.clone();
            rsx! {
                input { r#type: "text", class: "{klasse}", value: "{wert}", placeholder: "{bestimmt_text}", title: "{titel}",
                    onmounted: move |e| felder2.merke(schluessel.clone(), e.data()),
                    oninput: move |e| wert.set(e.value()),
                    onchange: move |_| setze.call(()),
                    ondoubleclick: move |_| {
                        if let Some(z) = sprung {
                            zum_code(fenster, z);
                        }
                    },
                    onkeydown: {
                        let alt = alt.clone();
                        move |e: KeyboardEvent| {
                            im_feld(&e);
                            let m = e.modifiers();
                            match e.key() {
                                Key::Enter | Key::ArrowDown | Key::ArrowUp => {
                                    e.prevent_default();
                                    let hoch = e.key() == Key::ArrowUp || (e.key() == Key::Enter && m.shift());
                                    let ziel_zeile = if hoch { oben.as_ref() } else { unten.as_ref() };
                                    match ziel_zeile {
                                        Some(z) => felder.fokus(&feldname(z, spalte)),
                                        // Am Rand: übernehmen, der Fokus bleibt.
                                        None => setze.call(()),
                                    }
                                }
                                Key::Escape => wert.set(alt.clone()),
                                Key::Character(c) if (m.ctrl() || m.meta()) && matches!(c.as_str(), "z" | "Z" | "y") => {
                                    // Rückgängig gehört der Datei: Eine angefangene Eingabe
                                    // nimmt es zuerst zurück.
                                    e.prevent_default();
                                    if *wert.peek() != alt {
                                        wert.set(alt.clone());
                                    } else if c == "y" || m.shift() {
                                        aendern::wiederholen(fenster);
                                    } else {
                                        aendern::rueckgaengig(fenster);
                                    }
                                }
                                _ => {}
                            }
                        }
                    },
                }
            }
        }
        Gitterart::Auswahl(a) => {
            let auswahl = a.name.to_string();
            let reihen: Vec<String> = a
                .zeilen
                .eintraege()
                .iter()
                .map(ToString::to_string)
                .collect();
            let schluessel = feldname(&zeile, spalte);
            let felder2 = felder.clone();
            rsx! {
                select { class: "punkte-wahl",
                    onmounted: move |e| felder2.merke(schluessel.clone(), e.data()),
                    onchange: {
                        let (datei, punkt) = (datei.clone(), punkt.clone());
                        move |e: FormEvent| {
                            let neu = e.value();
                            let s = if neu.is_empty() {
                                Punktsetzung::OhneWahl { auswahl: auswahl.clone() }
                            } else {
                                Punktsetzung::Wahl { auswahl: auswahl.clone(), zeile: neu }
                            };
                            aendern::fuehre(
                                fenster,
                                ziel(&datei),
                                Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![s] },
                                t!("Wahl gesetzt (Strg+Z holt sie zurück)", "Pick set (Ctrl+Z brings it back)"),
                            );
                        }
                    },
                    option { value: "", selected: roh.is_empty(), "—" }
                    for r in reihen {
                        option { key: "{r}", value: "{r}", selected: r == roh, "{r}" }
                    }
                }
            }
        }
    };
    rsx! {
        td { class: "{klasse_td}",
            {feld}
            if let Some(m) = modell_text {
                span { class: "punkte-modellwert",
                    title: t!("Der Punkt ist hier überbestimmt: Aus seinen Eingängen ergibt das Modell diesen Wert. Der Punkt bleibt, wie er ist.", "The point is overdetermined here: from its inputs the model gives this value. The point stays as it is."),
                    {t!(format!("Modell: {m}"), format!("Model: {m}"))}
                }
            }
        }
    }
}
