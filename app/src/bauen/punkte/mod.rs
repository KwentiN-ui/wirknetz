//! Die Punkte als Tabelle: die dritte Ansicht in der Mitte von Bauen (neben Ebene und
//! Code). Zeilen sind Größen (Beschreibung, Zeichen, Einheit) und Auswahlen, Spalten die
//! Punkte des Modells. Eine Zelle ändern schickt `PunktWerte`; eine leere Zelle heißt, der
//! Punkt nennt die Größe nicht. Darunter stehen die Kataloge als Tabellen.

pub mod hilfe;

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
use crate::feld::{Eingabefeld, Feldart, Umbenennfeld};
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
        if let Ok(mut felder) = self.0.try_borrow_mut() {
            felder.insert(schluessel, feld);
        }
    }

    /// Setzt den Fokus auf das Feld `schluessel`, wenn es da ist.
    fn fokus(&self, schluessel: &str) {
        let feld = self
            .0
            .try_borrow()
            .ok()
            .and_then(|felder| felder.get(schluessel).cloned());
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
    let filter = use_signal(String::new);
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
                Eingabefeld { wert: filter, art: Feldart::Suche, class: "punkte-filter",
                    platzhalter: t!("Zeilen filtern: Beschreibung, Zeichen, Einheit, Teil", "Filter rows: description, symbol, unit, part"),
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
    // Tabellen, deren Spaltenwerte (je Punkt, nur lesen) aufgeklappt sind.
    let mut offen = use_signal(Vec::<String>::new);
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

    // Ist genau eine Größe gewählt, je Punkt, woraus sie sich ergibt.
    let gewaehlte_zeile = {
        let mut treffer = gitter
            .zeilen
            .iter()
            .enumerate()
            .filter(|(_, z)| match &z.art {
                Gitterart::Groesse(g) => auswahl.enthaelt(&Gewaehlt::Groesse(g.name.clone())),
                Gitterart::Auswahl(_) => false,
            });
        match (treffer.next(), treffer.next()) {
            (Some((i, _)), None) => Some(i),
            _ => None,
        }
    };
    let eingaenge: Vec<Vec<Option<hilfe::Eingang>>> = (0..n)
        .map(|s| match gewaehlte_zeile {
            Some(g) => hilfe::eingaenge(&gitter.zeilen, g, s),
            None => Vec::new(),
        })
        .collect();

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
            eingang: eingaenge
                .iter()
                .map(|e| e.get(zi).copied().flatten())
                .collect(),
            aufgeklappt: match &z.art {
                Gitterart::Auswahl(a) if a.katalog.is_some() => {
                    Some(offen.read().iter().any(|o| o == a.name.als_str()))
                }
                _ => None,
            },
            umschalten: {
                let name = z.art.name().to_owned();
                EventHandler::new(move |()| {
                    let mut o = offen.write();
                    if let Some(i) = o.iter().position(|x| *x == name) {
                        o.remove(i);
                    } else {
                        o.push(name.clone());
                    }
                })
            },
        });
        let spaltenzeilen = match &z.art {
            Gitterart::Auswahl(a) if zu_sehen.get(zi).copied().unwrap_or(true) => {
                if offen.read().iter().any(|o| o == a.name.als_str()) {
                    spaltenwerte(&gitter, z, a)
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };
        koerper.push(rsx! {
            Fragment { key: "zeile:{z.art.name()}", {zeile_rsx} }
        });
        koerper.extend(spaltenzeilen);
    }
    let leer = gitter.punkte.is_empty();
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
                    {t!(format!("{} weitere Größen und Variantentabellen nennt noch kein Punkt. ", gitter.weitere), format!("{} more quantities and variant tables are not named by any point yet. ", gitter.weitere))}
                    Eingabefeld { wert: neu_zeile, platzhalter: t!("Name oder Pfad dazunehmen", "Add a name or path"),
                        onkeydown: move |e: KeyboardEvent| {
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
            p { class: "leise punkte-rand",
                {t!("Die Variantentabellen (Werkstoffe, Normteile, Formen) stehen im Reiter Varianten; hier wählt jeder Punkt seine Zeile.", "The variant tables (materials, standard parts, shapes) are in the Variants tab; here each point picks its row.")}
                " "
                button { r#type: "button", class: "leise", onclick: move |_| crate::code::wechsle(fenster, crate::code::Mittelansicht::Varianten), {t!("zu den Varianten", "to the variants")} }
            }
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
                Umbenennfeld { text: w, class: "punkte-umbenennen",
                    onfertig: move |t: String| umbenannt.call(t),
                    onabbruch: move |()| umbenennen.set(None),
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
                    "▶"
                }
                button { r#type: "button", class: "leise", title: t!("Kopie dieses Punkts anlegen", "Create a copy of this point"), onclick: kopiere, "⧉" }
                button { r#type: "button", class: "leise", title: t!("umbenennen", "rename"),
                    onclick: { let n = name.clone(); move |_| umbenennen.set(Some(n.clone())) },
                    "✎"
                }
                button { r#type: "button", class: "leise",
                    title: t!(format!("Im Code zeigen (Zeile {zeile_im_text})"), format!("Show in code (line {zeile_im_text})")),
                    onclick: move |_| zum_code(fenster, zeile_im_text),
                    "{{ }}"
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
    eingang: Vec<Option<hilfe::Eingang>>,
    aufgeklappt: Option<bool>,
    umschalten: EventHandler<()>,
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
                if let Some(auf) = aufgeklappt {
                    button { r#type: "button", class: "leise punkte-pfeil",
                        title: t!("Zeigt die Werte der gewählten Zeile je Punkt (nur lesen)", "Shows the values of the chosen row per point (read only)"),
                        onclick: move |e| {
                            e.stop_propagation();
                            umschalten.call(());
                        },
                        if auf { "▾" } else { "▸" }
                    }
                }
                span { class: "punkte-beschreibung", {t!("Varianten ", "Variants ")} }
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
                    nicht_gebraucht: z.nicht_gebraucht.get(i).cloned().filter(|b| !b.is_empty()).or_else(|| z.gesetzt_von.get(i).cloned()).unwrap_or_default(),
                    gesetzt: z.nicht_gebraucht.get(i).is_none_or(String::is_empty) && z.gesetzt_von.get(i).is_some_and(|b| !b.is_empty()),
                    oben: oben.clone(),
                    unten: unten.clone(),
                    felder: felder.clone(),
                    eingang: eingang.get(i).copied().flatten(),
                }
            }
        }
    }
}

/// Die aufgeklappten Zeilen einer Tabelle: je Spalte eine Zeile mit dem Wert der Zeile, die der
/// Punkt wählt (nur zum Lesen). Ein Klick auf den Namen öffnet die Tabelle in den Varianten.
#[expect(
    clippy::many_single_char_names,
    reason = "kurze lokale Namen in einer Schleife über Spalten und Punkte"
)]
fn spaltenwerte(
    gitter: &Punktgitter,
    zeile: &Gitterzeile,
    a: &protokoll::AuswahlInfo,
) -> Vec<Element> {
    let Some(k) = &a.katalog else {
        return Vec::new();
    };
    let katalog = gitter.kataloge.iter().find(|g| g.auswahl.name == a.name);
    let infos = katalog.map(|g| g.spalten.clone()).unwrap_or_default();
    let texte = katalog.map(|g| g.zellentexte.clone()).unwrap_or_default();
    k.spalten
        .iter()
        .enumerate()
        .map(|(ci, name)| {
            let info = infos.get(ci).cloned().flatten();
            let einheit = info.as_ref().map(|i| i.einheit.clone()).unwrap_or_default();
            let beschreibung = info
                .as_ref()
                .map(|i| i.beschreibung.clone())
                .filter(|b| !b.is_empty())
                .unwrap_or_else(|| kurz(name.als_str()).to_owned());
            let kurzname = kurz(name.als_str()).to_owned();
            let werte: Vec<(String, String)> = (0..gitter.punkte.len())
                .map(|p| {
                    zeile
                        .zellen
                        .get(p)
                        .cloned()
                        .flatten()
                        .and_then(|c| {
                            let zeilenname = c.text;
                            let ri = a
                                .zeilen
                                .eintraege()
                                .iter()
                                .position(|z| z.to_string() == zeilenname)?;
                            let z = a.zeilen.eintraege().get(ri)?;
                            let w = a.katalogzeile(z)?.werte.get(ci).copied()?;
                            let text = texte.get(ri).and_then(|r| r.get(ci)).cloned();
                            Some(if w.is_finite() {
                                let mut t = hilfe::mit_einheit(&w.to_string(), &einheit);
                                // Streuende Zelle: die Abweichung steht beim Nennwert.
                                if let Some(d) = text.as_deref().and_then(crate::format::streuung_suffix) {
                                    t = format!("{t} {d}");
                                }
                                (t.clone(), text.unwrap_or(t))
                            } else {
                                // Formelspalte: die Formel der Zeile, gekürzt.
                                let f = text.unwrap_or_else(|| String::from("ƒ"));
                                let kurz: String = f.chars().take(18).collect();
                                let kurz = if f.chars().count() > 18 { format!("ƒ {kurz}…") } else { format!("ƒ {kurz}") };
                                (kurz, f)
                            })
                        })
                        .unwrap_or_default()
                })
                .collect();
            let tabelle = a.name.clone();
            rsx! {
                tr { key: "spalte:{a.name}:{name}", class: "punkte-zeile punkte-spaltenzeile",
                    th { class: "punkte-groesse punkte-spalte",
                        title: t!("Gehört zur Tabelle; hier nur lesen. Klick öffnet sie in den Varianten.", "Belongs to the table; read only here. Click opens it in the variants."),
                        onclick: move |_| {
                            let fenster = use_context::<Fensterzustand>();
                            let mut sel = fenster.auswahl;
                            sel.set(Auswahl::nur(Gewaehlt::Auswahl(tabelle.clone())));
                            crate::code::wechsle(fenster, crate::code::Mittelansicht::Varianten);
                        },
                        span { class: "punkte-beschreibung", "{beschreibung}" }
                        " "
                        code { class: "punkte-zeichen", "{kurzname}" }
                    }
                    for (i, (w, voll)) in werte.into_iter().enumerate() {
                        td { key: "{i}", class: "punkte-zelle punkte-lesen", title: "{voll}", "{w}" }
                    }
                }
            }
        })
        .collect()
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
    nicht_gebraucht: String,
    gesetzt: bool,
    oben: Option<String>,
    unten: Option<String>,
    felder: Felder,
    eingang: Option<hilfe::Eingang>,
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
    match eingang {
        Some(hilfe::Eingang::Fehlt) => klasse_td.push_str(" eingang-fehlt"),
        Some(hilfe::Eingang::Gegeben) => klasse_td.push_str(" eingang-gegeben"),
        None => {}
    }
    for (an, k) in [
        (zelle.is_none(), " leer"),
        (folge, " folge"),
        (bestimmt.is_some(), " bestimmt"),
        (!nicht_gebraucht.is_empty(), " nicht-gebraucht"),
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
            // Nur zum Lesen (blass, nichts einzutragen): gerundet wie in der Antwort.
            let bestimmt_text = bestimmt.map_or_else(
                || {
                    if nicht_gebraucht.is_empty() {
                        String::new()
                    } else {
                        String::from("–")
                    }
                },
                |w| crate::format::mit_einheit(w, &einheit_zelle, 4),
            );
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
                Eingabefeld { wert, class: klasse, platzhalter: bestimmt_text, titel,
                    onmounted: move |e: MountedEvent| felder2.merke(schluessel.clone(), e.data()),
                    onchange: move |()| setze.call(()),
                    ondoubleclick: move |_| {
                        if let Some(z) = sprung {
                            zum_code(fenster, z);
                        }
                    },
                    onkeydown: {
                        let alt = alt.clone();
                        move |e: KeyboardEvent| {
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
            title: match eingang {
                _ if gesetzt && zelle.is_none() => t!(format!("{nicht_gebraucht} setzt {zeile}; hier nur lesen"), format!("{nicht_gebraucht} sets {zeile}; read only here")),
                _ if !nicht_gebraucht.is_empty() && zelle.is_none() => t!(format!("{nicht_gebraucht} braucht {zeile} nicht"), format!("{nicht_gebraucht} does not need {zeile}")),
                Some(hilfe::Eingang::Fehlt) => t!("Geht in die gewählte Größe ein; hier fehlt noch ein Wert", "Feeds the selected quantity; a value is still missing here").to_owned(),
                Some(hilfe::Eingang::Gegeben) => t!("Geht in die gewählte Größe ein; Wert ist da", "Feeds the selected quantity; value is set").to_owned(),
                None => String::new(),
            },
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
