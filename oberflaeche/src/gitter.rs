//! Das Gitter der Punkte: die dritte Ansicht neben Ebene und Code (Scheibe 4, Teil B).
//!
//! Zeilen sind Größen (Beschreibung zuerst, dann Formelzeichen und Einheit) und Auswahlen,
//! Spalten die Punkte des Modells. Eine Zelle ändern schickt den Befehl `PunktWerte`; eine
//! leere Zelle heißt, der Punkt nennt die Größe nicht. Rückgängig geht über die Stände wie
//! beim Zeichnen.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use protokoll::{
    Befehl, DateiPfad, GitterAnfrage, Gitterart, Gitterzeile, PunktName, Punktgitter, Punktsetzung,
};

use crate::api;
use crate::ebenenbild::{ELEMENT, Wahl};
use crate::sortierung::{Sortierung, Sortspalte};
use crate::werkbank::{Vorwahl, Werkstand, werkbank_adresse};
use crate::zeichnen::Bearbeiten;

/// Ein Punkt soll Start der Frage werden (aus dem Gitter): Die Frage übernimmt seine
/// Eingänge als bekannt, sobald sie die Punkte kennt.
#[derive(Clone, Copy)]
pub(crate) struct PunktStart(pub(crate) RwSignal<Option<PunktName>>);

/// Schlüssel der Adresse: Punkt, den die Frage beim Öffnen als Start übernimmt.
pub(crate) const UEBERNEHMEN_SCHLUESSEL: &str = "uebernehmen";

/// Eine Zahl, wie sie im Text steht, mit Dezimalkomma wie überall in der Oberfläche.
fn anzeige(text: &str) -> String {
    let zahl = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
    if zahl {
        crate::sprache::dezimal(text)
    } else {
        text.to_owned()
    }
}

/// Eine Zahl ohne angehängte Nullen hinter dem Komma (`6.000` wird `6`, `20.10` wird
/// `20.1`); mit Exponent bleibt sie, wie sie ist.
fn ohne_nullen(text: &str) -> String {
    if text.contains('.') && !text.contains(['e', 'E']) {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text.to_owned()
    }
}

/// Ob die Zeile zum Filter passt (Beschreibung, Formelzeichen, Einheit, Gruppe).
fn passt(z: &Gitterzeile, filter: &str) -> bool {
    let f = filter.trim().to_lowercase();
    if f.is_empty() {
        return true;
    }
    let text = match &z.art {
        Gitterart::Groesse(g) => {
            format!("{} {} {} {}", g.beschreibung, g.name, g.einheit, z.gruppe)
        }
        Gitterart::Auswahl(a) => format!("{} {}", a.name, z.gruppe),
    };
    let text = text.to_lowercase();
    f.split_whitespace().all(|w| text.contains(w))
}

/// Ob sich die Punkte in dieser Zeile unterscheiden (eine leere Zelle zählt als eigener Wert).
fn unterscheidet(z: &Gitterzeile) -> bool {
    let mut texte = z.zellen.iter().map(|c| c.as_ref().map(|c| c.text.as_str()));
    texte
        .next()
        .is_some_and(|erster| texte.any(|t| t != erster))
}

/// Setzt den Fokus auf das Feld mit `data-zelle = schluessel`, wenn es (noch) da ist.
fn fokus_auf(schluessel: &str) {
    use web_sys::wasm_bindgen::JsCast as _;
    let Some(dok) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Ok(Some(e)) = dok.query_selector(&format!("[data-zelle=\"{schluessel}\"]")) else {
        return;
    };
    if let Ok(h) = e.dyn_into::<web_sys::HtmlElement>() {
        let _ = h.focus();
    }
}

/// Das Feld derselben Spalte in der nächsten (oder vorigen) sichtbaren Zeile.
fn nachbar(von: &web_sys::Element, spalte: usize, vor: bool) -> Option<web_sys::HtmlElement> {
    use web_sys::wasm_bindgen::JsCast as _;
    let mut zeile = von.closest("tr").ok()??;
    loop {
        zeile = if vor {
            zeile.next_element_sibling()?
        } else {
            zeile.previous_element_sibling()?
        };
        if zeile.class_list().contains("verborgen") {
            continue;
        }
        if let Ok(Some(f)) = zeile.query_selector(&format!("[data-spalte=\"{spalte}\"]")) {
            return f.dyn_into::<web_sys::HtmlElement>().ok();
        }
    }
}

/// Das Feld derselben Zeile in der Spalte daneben.
fn daneben(von: &web_sys::Element, spalte: usize, rechts: bool) -> Option<web_sys::HtmlElement> {
    use web_sys::wasm_bindgen::JsCast as _;
    let ziel = if rechts {
        spalte.checked_add(1)?
    } else {
        spalte.checked_sub(1)?
    };
    let zeile = von.closest("tr").ok()??;
    zeile
        .query_selector(&format!("[data-spalte=\"{ziel}\"]"))
        .ok()??
        .dyn_into::<web_sys::HtmlElement>()
        .ok()
}

/// Tooltip einer Zelle: Bereich, Rolle, Widerspruch, Stelle im Text.
fn zellentitel(
    ausserhalb: bool,
    folge: bool,
    modellwert: Option<f64>,
    stelle: Option<&str>,
) -> String {
    let mut teile = Vec::new();
    if ausserhalb {
        teile.push(
            t!(
                "Außerhalb des Bereichs der Größe",
                "Outside the quantity's range"
            )
            .to_owned(),
        );
    }
    if let Some(w) = modellwert {
        teile.push(t!(
            format!(
                "Widerspricht dem Modell: Aus den Eingängen des Punkts folgt {}",
                anzeige(&crate::format::zahl(w))
            ),
            format!(
                "Contradicts the model: the point's inputs give {}",
                anzeige(&crate::format::zahl(w))
            )
        ));
    } else if folge {
        teile.push(
            t!(
                "Folgt sonst aus dem Modell (taugt als Startwert)",
                "Otherwise follows from the model (serves as a start value)"
            )
            .to_owned(),
        );
    }
    if let Some(s) = stelle {
        teile.push(s.to_owned());
    }
    teile.join("; ")
}

/// Die Ansicht „Punkte“: Werkzeugzeile, Gitter, Rückmeldung.
#[component]
pub(crate) fn Gitteransicht(datei: Memo<DateiPfad>, wahl: Memo<Option<Wahl>>) -> impl IntoView {
    let werkstand = use_context::<Werkstand>();
    let bearbeiten = use_context::<Bearbeiten>();
    let gitter = Resource::new(
        move || (datei.get(), werkstand.map(|w| w.stand.get())),
        |(datei, _)| api::punktgitter_holen(GitterAnfrage { datei }),
    );
    // Das zuletzt geladene Gitter bleibt stehen, bis das nächste da ist (kein Flackern).
    let geladen = RwSignal::new(None::<Result<Punktgitter, String>>);
    Effect::new(move |_| match gitter.get() {
        Some(Ok(Ok(g))) => geladen.set(Some(Ok(g))),
        Some(Ok(Err(f))) => geladen.set(Some(Err(f.to_string()))),
        Some(Err(f)) => geladen.set(Some(Err(f.to_string()))),
        None => {}
    });
    // Eine abgelehnte Eingabe bleibt nicht in der Zelle stehen: neu laden zeigt die Datei.
    if let Some(b) = bearbeiten {
        Effect::new(move |_| {
            if b.nachricht.with(|n| n.as_ref().is_some_and(|n| n.fehler)) {
                gitter.refetch();
            }
        });
    }
    // Der Fokus überlebt das neue Laden nach einer Änderung (die Tabelle entsteht neu).
    let fokus = GitterFokus(StoredValue::new(None));
    let filter = RwSignal::new(String::new());
    let nur_unterschiede = RwSignal::new(false);
    let taste = move |ev: leptos::ev::KeyboardEvent| {
        let Some(b) = bearbeiten else {
            return;
        };
        if crate::zeichnen::in_eingabe(&ev) || !(ev.ctrl_key() || ev.meta_key()) {
            return;
        }
        match ev.key().as_str() {
            "z" if ev.shift_key() => b.wiederholen(),
            "Z" | "y" => b.wiederholen(),
            "z" => b.rueckgaengig(),
            _ => return,
        }
        ev.prevent_default();
    };
    // Nach einem Knopf (Zeile entfernen, Spalte ×) steht der Fokus oft auf dem Dokument,
    // weil der Knopf mit der Tabelle neu entsteht: Strg+Z wirkt dann trotzdem (K2).
    if bearbeiten.is_some() {
        Effect::new(move |_| {
            let h = window_event_listener(leptos::ev::keydown, move |ev| {
                use web_sys::wasm_bindgen::JsCast as _;
                let auf_dokument = ev
                    .target()
                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                    .is_none_or(|e| e.tag_name() == "BODY" || e.tag_name() == "HTML");
                // Hat die Tabelle der Frage Strg+Z schon genommen, gilt es nicht noch hier.
                if auf_dokument && !ev.default_prevented() {
                    taste(ev);
                }
            });
            on_cleanup(move || h.remove());
        });
    }
    view! {
        <div class="gitter" data-gitter tabindex="-1" on:keydown=taste
            on:beforeinput=move |ev: leptos::ev::InputEvent| {
                let art = ev.input_type();
                if art == "historyUndo" || art == "historyRedo" {
                    ev.prevent_default();
                }
            }>
            <div class="gitter-werkzeuge">
                <input type="search" class="gitter-filter" data-gitter-filter placeholder="Zeilen filtern: Beschreibung, Zeichen, Einheit, Teil"
                    prop:value=move || filter.get() on:input=move |ev| filter.set(event_target_value(&ev))/>
                <label class="schalter" title=t!("Nur Zeilen, in denen sich die Punkte unterscheiden", "Only rows in which the points differ")>
                    <input type="checkbox" data-gitter-unterschiede prop:checked=move || nur_unterschiede.get() on:change=move |ev| nur_unterschiede.set(event_target_checked(&ev))/>
                    {t!(" nur Unterschiede", " differences only")}
                </label>
                {bearbeiten.map(|b| view! {
                    <button type="button" data-gitter-knopf="punkt-neu" title=t!("Einen neuen, leeren Punkt anlegen", "Create a new, empty point") on:click=move |_| {
                        b.fuehre_in(datei.get_untracked(), Befehl::PunktAnlegen { name: String::new(), werte: Vec::new(), wahlen: Vec::new(), ersetzen: false }, t!("Punkt angelegt (Strg+Z holt es zurück)", "Point created (Ctrl+Z brings it back)"));
                    }>{t!("+ Punkt", "+ Point")}</button>
                    <button type="button" title=t!("Rückgängig (Strg+Z)", "Undo (Ctrl+Z)") disabled=move || !b.kann_zurueck() on:click=move |_| b.rueckgaengig()>"↶"</button>
                    <button type="button" title=t!("Wiederholen (Strg+Umschalt+Z)", "Redo (Ctrl+Shift+Z)") disabled=move || !b.kann_vor() on:click=move |_| b.wiederholen()>"↷"</button>
                    <span class="werkzeug-stand" class:sichtbar=move || b.laeuft.get()>{t!("speichert …", "saving …")}</span>
                })}
            </div>
            {bearbeiten.map(|b| view! {
                {move || b.nachricht.get().map(|n| view! {
                    <p class="gitter-nachricht" class:fehler=n.fehler role="status">
                        <span>{n.text}</span>
                        <button type="button" title=t!("schließen", "close") on:click=move |_| b.nachricht.set(None)>"×"</button>
                    </p>
                })}
            })}
            {move || match geladen.get() {
                None => view! { <p class="rest">{t!("Lade die Punkte …", "Loading the points …")}</p> }.into_any(),
                Some(Err(f)) => view! { <p class="fehler">{f}</p> }.into_any(),
                Some(Ok(g)) => view! { <Gittertabelle gitter=g datei wahl filter nur_unterschiede fokus/> }.into_any(),
            }}
        </div>
    }
}

/// Fokus im Gitter über ein neues Laden hinweg.
#[derive(Clone, Copy)]
struct GitterFokus(StoredValue<Option<String>>);

/// Die Tabelle eines geladenen Gitters.
#[component]
fn Gittertabelle(
    gitter: Punktgitter,
    datei: Memo<DateiPfad>,
    wahl: Memo<Option<Wahl>>,
    filter: RwSignal<String>,
    nur_unterschiede: RwSignal<bool>,
    fokus: GitterFokus,
) -> impl IntoView {
    let bearbeiten = use_context::<Bearbeiten>();
    let abfrage = use_query_map();
    let navigate = StoredValue::new(use_navigate());
    let vorwahl = use_context::<crate::werkbank::Vorwahlstand>();
    if let Some(k) = fokus.0.get_value() {
        request_animation_frame(move || fokus_auf(&k));
    }
    let umbenennen = RwSignal::new(None::<String>);
    let weitere = RwSignal::new(Vec::<String>::new());
    let neu_zeile = RwSignal::new(String::new());
    let gehe = move |aendern: Vec<(&'static str, Option<String>)>| {
        let mut q = abfrage.get_untracked();
        for (k, v) in aendern {
            q.remove(k);
            if let Some(v) = v {
                q.insert(k, v);
            }
        }
        let ziel = vorwahl.map_or_else(
            || crate::werkbank::datei_adresse(&datei.get_untracked(), &q),
            |v| v.adresse(&datei.get_untracked(), &q),
        );
        navigate.with_value(|n| {
            n(
                &ziel,
                NavigateOptions {
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        });
    };
    let n = gitter.punkte.len();
    let punkte = std::sync::Arc::new(gitter.punkte.clone());
    let zeilen = std::sync::Arc::new(gitter.zeilen.clone());

    // Kopf: je Punkt Name und Knöpfe.
    let kopf = gitter
        .punkte
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let name = p.name.to_string();
            let zeilen = zeilen.clone();
            let n1 = name.clone();
            let n2 = name.clone();
            let n3 = name.clone();
            let n4 = name.clone();
            let n5 = name.clone();
            let zeile_im_text = p.zeile;
            let kopiere = move |_| {
                let Some(b) = bearbeiten else {
                    return;
                };
                let mut werte = Vec::new();
                let mut wahlen = Vec::new();
                for z in zeilen.iter() {
                    if let Some(Some(c)) = z.zellen.get(i) {
                        match &z.art {
                            Gitterart::Groesse(g) => werte.push((g.name.to_string(), c.text.clone())),
                            Gitterart::Auswahl(a) => wahlen.push((a.name.to_string(), c.text.clone())),
                        }
                    }
                }
                b.fuehre_in(
                    datei.get_untracked(),
                    Befehl::PunktAnlegen { name: n2.clone(), werte, wahlen, ersetzen: false },
                    t!("Punkt kopiert (Strg+Z holt es zurück)", "Point copied (Ctrl+Z brings it back)"),
                );
            };
            view! {
                <th class="gitter-punkt" data-gitter-punkt=name.clone()>
                    {move || if umbenennen.get().as_deref() == Some(n1.as_str()) {
                        let alt = n1.clone();
                        view! {
                            <input type="text" class="gitter-umbenennen" data-gitter-umbenennen value=alt.clone() autofocus
                                on:keydown=move |ev| {
                                    match ev.key().as_str() {
                                        "Enter" => {
                                            let neu = event_target_value(&ev).trim().to_owned();
                                            umbenennen.set(None);
                                            if let Some(b) = bearbeiten.filter(|_| !neu.is_empty() && neu != alt) {
                                                b.fuehre_in(datei.get_untracked(), Befehl::Umbenennen { element: format!("punkt:{alt}"), neu }, t!("Punkt umbenannt (Strg+Z holt es zurück)", "Point renamed (Ctrl+Z brings it back)"));
                                            }
                                        }
                                        "Escape" => umbenennen.set(None),
                                        _ => {}
                                    }
                                }
                                on:blur=move |_| { let _ = umbenennen.try_set(None); }/>
                        }.into_any()
                    } else {
                        let n = n1.clone();
                        view! { <span class="gitter-punktname" title=t!("Doppelklick benennt um", "Double-click renames") on:dblclick=move |_| umbenennen.set(Some(n.clone()))>{n1.clone()}</span> }.into_any()
                    }}
                    <span class="gitter-punktknoepfe">
                        <button type="button" data-gitter-knopf="start" title=t!("Diesen Punkt als Start der Frage nehmen: seine Eingänge werden bekannt (wie „Punkt übernehmen“)", "Use this point as the question's start: its inputs become known (like “Take over point”)") on:click=move |_| {
                            // Über die Adresse: Aus Bauen entsteht die Werkbank neu.
                            let mut q = abfrage.get_untracked();
                            q.remove("ansicht");
                            q.remove("element");
                            q.insert(UEBERNEHMEN_SCHLUESSEL, n3.clone());
                            let ziel = werkbank_adresse(&datei.get_untracked(), &q, Vorwahl::Fragen);
                            navigate.with_value(|nav| nav(&ziel, NavigateOptions::default()));
                        }>{t!("als Start", "as start")}</button>
                        <button type="button" data-gitter-knopf=t!("kopieren", "copy") title=t!("Kopie dieses Punkts anlegen", "Create a copy of this point") on:click=kopiere>{t!("kopieren", "copy")}</button>
                        <button type="button" data-gitter-knopf=t!("umbenennen", "rename") title=t!("umbenennen", "rename") on:click=move |_| umbenennen.set(Some(n4.clone()))>{t!("umbenennen", "rename")}</button>
                        <button type="button" data-gitter-knopf="code" title=t!(format!("Im Code zeigen (Zeile {zeile_im_text})"), format!("Show in code (line {zeile_im_text})")) on:click=move |_| gehe(vec![("ansicht", Some("code".to_owned())), ("zeile", Some(zeile_im_text.to_string()))])>"Code"</button>
                        <button type="button" class=t!("entfernen", "remove") data-gitter-knopf=t!("entfernen", "remove") title=t!("Punkt entfernen (Strg+Z holt ihn zurück)", "Remove point (Ctrl+Z brings it back)") on:click=move |_| {
                            if let Some(b) = bearbeiten {
                                b.fuehre_in(datei.get_untracked(), Befehl::Entfernen(vec![format!("punkt:{n5}")]), t!("Punkt entfernt (Strg+Z holt ihn zurück)", "Point removed (Ctrl+Z brings it back)"));
                            }
                        }>"×"</button>
                    </span>
                </th>
            }
        })
        .collect_view();

    // Zeilen, nach Gruppen.
    let mut gruppe_vorher: Option<String> = None;
    let mut koerper = Vec::new();
    for (zi, z) in gitter.zeilen.iter().enumerate() {
        if gruppe_vorher.as_deref() != Some(z.gruppe.as_str()) {
            gruppe_vorher = Some(z.gruppe.clone());
            let titel = if z.gruppe.is_empty() {
                t!("Oberste Ebene", "Top level").to_owned()
            } else {
                t!(format!("Teil {}", z.gruppe), format!("Part {}", z.gruppe))
            };
            let g = z.gruppe.clone();
            let zeilen = zeilen.clone();
            // Die Gruppe verschwindet, wenn keine ihrer Zeilen sichtbar ist.
            let leer = Memo::new(move |_| {
                let f = filter.get();
                let u = nur_unterschiede.get();
                !zeilen
                    .iter()
                    .filter(|z| z.gruppe == g)
                    .any(|z| passt(z, &f) && (!u || unterscheidet(z)))
            });
            koerper.push(
                view! {
                    <tr class="gitter-gruppe" class:verborgen=move || leer.get()><th colspan=n + 1>{titel}</th></tr>
                }
                .into_any(),
            );
        }
        let sichtbar = {
            let zeilen = zeilen.clone();
            Memo::new(move |_| {
                zeilen.get(zi).is_some_and(|z| {
                    passt(z, &filter.get()) && (!nur_unterschiede.get() || unterscheidet(z))
                })
            })
        };
        let wahlwert = match &z.art {
            Gitterart::Groesse(g) => format!("groesse:{}", g.name),
            Gitterart::Auswahl(a) => format!("auswahl:{}", a.name),
        };
        let w2 = wahlwert.clone();
        let gewaehlt =
            Memo::new(move |_| wahl.with(|w| w.as_ref().map(Wahl::als_wert)) == Some(w2.clone()));
        let kopfzelle = match &z.art {
            Gitterart::Groesse(g) => {
                let einheit = if g.einheit.is_empty() || g.einheit == "1" {
                    String::new()
                } else {
                    format!("[{}]", crate::format::einheit_schoen(&g.einheit))
                };
                let bereich = g.bereich.map(|b| {
                    t!(
                        format!(
                            "Bereich {} bis {}",
                            crate::format::zahl(b.unten),
                            crate::format::zahl(b.oben)
                        ),
                        format!(
                            "Range {} to {}",
                            crate::format::zahl(b.unten),
                            crate::format::zahl(b.oben)
                        )
                    )
                });
                let kurz = g
                    .name
                    .als_str()
                    .rsplit(protokoll::PFAD_TRENNER)
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                view! {
                    <span class="gitter-beschreibung">{if g.beschreibung.is_empty() { kurz.clone() } else { g.beschreibung.clone() }}</span>
                    " "
                    <code class="gitter-zeichen" title=bereich>{kurz}</code>
                    " "
                    <span class="gitter-einheit">{einheit}</span>
                }
                .into_any()
            }
            Gitterart::Auswahl(a) => {
                let kurz = a
                    .name
                    .als_str()
                    .rsplit(protokoll::PFAD_TRENNER)
                    .next()
                    .unwrap_or_default()
                    .to_owned();
                view! {
                    <span class="gitter-beschreibung">{t!("Auswahl ", "Choice ")}</span>
                    <code class="gitter-zeichen">{kurz}</code>
                }
                .into_any()
            }
        };
        let zeile_folgt = z.zellen.iter().flatten().any(|c| c.folge);
        // Jeder Punkt nennt die Größe nicht, aber jeder bestimmt sie schon: Die Zeile ist
        // blass, denn hier fehlt nichts.
        let zeile_bestimmt = n > 0
            && (0..n).all(|i| {
                z.zellen.get(i).is_some_and(Option::is_none)
                    && z.folgt.get(i).copied().flatten().is_some()
            });
        let zeile_nur_folge = zeile_folgt && z.zellen.iter().flatten().all(|c| c.folge);
        let zellen = (0..n)
            .map(|i| {
                let zelle = z.zellen.get(i).cloned().flatten();
                let punkt = punkte.get(i).map(|p| p.name.to_string()).unwrap_or_default();
                let schluessel = format!("{}|{i}", z.art.name());
                let s_fokus = schluessel.clone();
                let titel_code = zelle.as_ref().map(|c| t!(format!("Zeile {}, Spalte {}; Doppelklick zeigt den Code", c.zeile, c.spalte), format!("Line {}, column {}; double-click shows the code", c.zeile, c.spalte)));
                let sprung = zelle.as_ref().map(|c| c.zeile);
                let ausserhalb = zelle.as_ref().is_some_and(|c| c.ausserhalb);
                let folge = zelle.as_ref().is_some_and(|c| c.folge);
                let modellwert = zelle.as_ref().and_then(|c| c.modellwert);
                // Leere Zelle einer Zeile, die in einem anderen Punkt Folge ist: beim
                // Eintragen sagen, dass der Wert sonst aus dem Modell folgt.
                let folge_sonst = zelle.is_none() && zeile_folgt;
                // Leer, aber durch die Eingänge des Punkts schon bestimmt: blass mit dem
                // Wert des Modells; einzutragen bleibt, was leer und ohne Wert ist.
                let bestimmt = if zelle.is_none() {
                    z.folgt.get(i).copied().flatten()
                } else {
                    None
                };
                let bestimmt_text = bestimmt.map(|w| anzeige(&crate::format::zahl(w))).unwrap_or_default();
                let fuehre = move |befehl: Befehl, text: &str| {
                    if let Some(b) = bearbeiten {
                        b.fuehre_in(datei.get_untracked(), befehl, text);
                    }
                };
                let feld = match &z.art {
                    Gitterart::Groesse(g) => {
                        let alt = zelle.as_ref().map(|c| anzeige(&c.text)).unwrap_or_default();
                        let groesse = g.name.to_string();
                        let einheit = g.einheit.clone();
                        let alt2 = alt.clone();
                        view! {
                            <input type="text" class="gitter-wert" class:ausserhalb=ausserhalb class:folge=folge class:widerspricht=modellwert.is_some() class:bestimmt=bestimmt.is_some() data-zelle=schluessel.clone() data-spalte=i
                                placeholder=bestimmt_text.clone()
                                title=if bestimmt.is_some() {
                                    t!(format!("Folgt schon aus den Werten dieses Punkts: {bestimmt_text}. Hier ist nichts einzutragen."), format!("Already follows from this point's values: {bestimmt_text}. Nothing to enter here."))
                                } else {
                                    zellentitel(ausserhalb, folge || folge_sonst, modellwert, titel_code.as_deref())
                                }
                                prop:value=alt.clone()
                                on:focus=move |_| fokus.0.set_value(Some(s_fokus.clone()))
                                on:input:target=move |ev| crate::eingabe::beim_tippen(&ev.target())
                                on:change:target=move |ev| {
                                    // `3 mm` in einer Zeile in m wird zu 0,003; eine Einheit, die
                                    // nicht passt, meldet das Feld und nichts wird gesetzt.
                                    let neu = match crate::eingabe::beim_verlassen(&ev.target(), &einheit) {
                                        crate::eingabe::Umgerechnet::Zahl(t) => t,
                                        crate::eingabe::Umgerechnet::OhneEinheit => ev.target().value().trim().to_owned(),
                                        crate::eingabe::Umgerechnet::Fehler(_) => return,
                                    };
                                    if neu == alt2 {
                                        return;
                                    }
                                    let s = if neu.is_empty() {
                                        Punktsetzung::OhneWert { groesse: groesse.clone() }
                                    } else {
                                        Punktsetzung::Wert { groesse: groesse.clone(), wert: neu }
                                    };
                                    fuehre(Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![s] }, t!("Wert gesetzt (Strg+Z holt ihn zurück)", "Value set (Ctrl+Z brings it back)"));
                                }
                                on:keydown=move |ev| {
                                    use web_sys::wasm_bindgen::JsCast as _;
                                    let Some(e) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) else { return };
                                    match ev.key().as_str() {
                                        "Enter" | "ArrowDown" | "ArrowUp" => {
                                            ev.prevent_default();
                                            let vor = ev.key() != "ArrowUp" && !ev.shift_key();
                                            if let Some(f) = nachbar(&e, i, vor) {
                                                let _ = f.focus();
                                            } else {
                                                let _ = e.blur();
                                            }
                                        }
                                        "Escape" => {
                                            e.set_value(&alt);
                                            let _ = e.blur();
                                        }
                                        // Links und rechts am Rand des Texts: in die Spalte daneben.
                                        "ArrowLeft" | "ArrowRight" => {
                                            let rechts = ev.key() == "ArrowRight";
                                            let laenge = u32::try_from(e.value().encode_utf16().count()).unwrap_or(u32::MAX);
                                            let marke = e.selection_start().ok().flatten();
                                            let ende = e.selection_end().ok().flatten();
                                            let am_rand = marke == ende
                                                && if rechts { marke == Some(laenge) } else { marke == Some(0) };
                                            if am_rand
                                                && let Some(f) = daneben(&e, i, rechts)
                                            {
                                                ev.prevent_default();
                                                let _ = f.focus();
                                            }
                                        }
                                        // Rückgängig gehört den Ständen, nie dem Feld: Das
                                        // eigene Rückgängig des Browsers liefe an der Datei
                                        // vorbei. Eine angefangene Eingabe nimmt es zuerst
                                        // zurück.
                                        "z" | "Z" | "y" if ev.ctrl_key() || ev.meta_key() => {
                                            ev.prevent_default();
                                            if e.value().trim() != alt {
                                                e.set_value(&alt);
                                            } else if let Some(b) = bearbeiten {
                                                if ev.key() == "y" || ev.shift_key() {
                                                    b.wiederholen();
                                                } else {
                                                    b.rueckgaengig();
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                on:dblclick=move |_| {
                                    if let Some(z) = sprung {
                                        gehe(vec![("ansicht", Some("code".to_owned())), ("zeile", Some(z.to_string()))]);
                                    }
                                }/>
                        }
                        .into_any()
                    }
                    Gitterart::Auswahl(a) => {
                        let alt = zelle.as_ref().map(|c| c.text.clone()).unwrap_or_default();
                        let auswahl = a.name.to_string();
                        let optionen = a
                            .zeilen
                            .eintraege()
                            .iter()
                            .map(|zn| {
                                let t = zn.to_string();
                                let sel = t == alt;
                                view! { <option value=t.clone() selected=sel>{t.clone()}</option> }
                            })
                            .collect_view();
                        view! {
                            <select class="gitter-wahl" data-zelle=schluessel.clone() data-spalte=i
                                on:focus=move |_| fokus.0.set_value(Some(s_fokus.clone()))
                                on:change=move |ev| {
                                    let neu = event_target_value(&ev);
                                    let s = if neu.is_empty() {
                                        Punktsetzung::OhneWahl { auswahl: auswahl.clone() }
                                    } else {
                                        Punktsetzung::Wahl { auswahl: auswahl.clone(), zeile: neu }
                                    };
                                    fuehre(Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![s] }, t!("Wahl gesetzt (Strg+Z holt sie zurück)", "Pick set (Ctrl+Z brings it back)"));
                                }>
                                <option value="" selected=alt.is_empty()>"—"</option>
                                {optionen}
                            </select>
                        }
                        .into_any()
                    }
                };
                let modell_text = modellwert.map(|w| view! {
                    <span class="gitter-modellwert" data-modellwert title=t!("Der Punkt ist hier überbestimmt: Aus seinen Eingängen ergibt das Modell diesen Wert. Der Punkt bleibt, wie er ist.", "The point is overdetermined here: from its inputs the model gives this value. The point stays as it is.")>
                        {t!(format!("Modell: {}", anzeige(&crate::format::zahl(w))), format!("Model: {}", anzeige(&crate::format::zahl(w))))}
                    </span>
                });
                view! { <td class="gitter-zelle" class:leer=zelle.is_none() class:folge=folge class:bestimmt=bestimmt.is_some()>{feld}{modell_text}</td> }
            })
            .collect_view();
        let wv = wahlwert.clone();
        koerper.push(
            view! {
                <tr class="gitter-zeile" class:verborgen=move || !sichtbar.get() class:gewaehlt=move || gewaehlt.get() class:folgt=zeile_nur_folge class:bestimmt=zeile_bestimmt data-gitter-zeile=z.art.name().to_owned()>
                    <th class="gitter-groesse" title=t!("Klick wählt die Größe in Ebene und Code", "Click selects the quantity in level and code") on:click=move |_| gehe(vec![(ELEMENT, Some(wv.clone()))])>{kopfzelle}</th>
                    {zellen}
                </tr>
            }
            .into_any(),
        );
    }

    // Weitere Größen (großes Modell): über den Namen dazunehmen.
    let weitere_zeilen = move || {
        weitere
            .get()
            .into_iter()
            .map(|name| {
                let zellen = (0..n)
                    .map(|i| {
                        let punkt = punkte.get(i).map(|p| p.name.to_string()).unwrap_or_default();
                        let groesse = name.clone();
                        view! {
                            <td class="gitter-zelle leer">
                                <input type="text" class="gitter-wert" data-zelle=format!("{name}|{i}") data-spalte=i
                                    on:change=move |ev| {
                                        let neu = event_target_value(&ev).trim().to_owned();
                                        if neu.is_empty() {
                                            return;
                                        }
                                        if let Some(b) = bearbeiten {
                                            b.fuehre_in(datei.get_untracked(), Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![Punktsetzung::Wert { groesse: groesse.clone(), wert: neu }] }, t!("Wert gesetzt (Strg+Z holt ihn zurück)", "Value set (Ctrl+Z brings it back)"));
                                        }
                                    }/>
                            </td>
                        }
                    })
                    .collect_view();
                view! { <tr class="gitter-zeile"><th class="gitter-groesse"><code>{name.clone()}</code></th>{zellen}</tr> }
            })
            .collect_view()
    };
    let hinweis_weitere = (gitter.weitere > 0).then(|| {
        view! {
            <p class="rest gitter-weitere">
                {t!(format!("{} weitere Größen und Auswahlen nennt noch kein Punkt. ", gitter.weitere), format!("{} more quantities and choices are not named by any point yet. ", gitter.weitere))}
                <input type="text" data-gitter-weitere placeholder="Name oder Pfad dazunehmen" prop:value=move || neu_zeile.get()
                    on:input=move |ev| neu_zeile.set(event_target_value(&ev))
                    on:keydown=move |ev| {
                        if ev.key() == "Enter" {
                            let name = neu_zeile.get_untracked().trim().to_owned();
                            if !name.is_empty() {
                                weitere.update(|w| w.push(name));
                                neu_zeile.set(String::new());
                            }
                        }
                    }/>
            </p>
        }
    });
    let leer = gitter.punkte.is_empty().then(|| {
        view! { <p class="rest" data-gitter-leer>{t!("Das Modell hat noch keinen Punkt. „+ Punkt“ legt einen an, oder in einer Frage „als Punkt speichern“.", "The model has no point yet. “+ Point” creates one, or “save as point” in a question.")}</p> }
    });
    let hinweis_stand = crate::antwort::letzter_guter_stand(&gitter.rechenstand);
    let groessen: std::sync::Arc<Vec<String>> = std::sync::Arc::new(
        gitter
            .zeilen
            .iter()
            .filter_map(|z| match &z.art {
                Gitterart::Groesse(g) if z.gruppe.is_empty() => Some(g.name.to_string()),
                _ => None,
            })
            .collect(),
    );
    let kataloge = gitter
        .kataloge
        .iter()
        .cloned()
        .map(|katalog| {
            let erster_punkt = gitter.punkte.first().map(|p| p.name.to_string());
            let groessen = groessen.clone();
            view! { <Katalogtabelle katalog datei erster_punkt groessen/> }
        })
        .collect_view();
    view! {
        <div class="gitter-inhalt" data-gitter-inhalt>
        {hinweis_stand}
        {leer}
        <div class="gitter-rahmen">
            <table class="gitter-tabelle">
                <thead><tr><th class="gitter-ecke">{t!("Größe", "Quantity")}</th>{kopf}</tr></thead>
                <tbody>{koerper}{weitere_zeilen}</tbody>
            </table>
        </div>
        {hinweis_weitere}
        {kataloge}
        {bearbeiten.map(|b| {
            let name = RwSignal::new(String::new());
            let spalten = RwSignal::new(String::new());
            let offen = RwSignal::new(false);
            let anlegen = move || {
                let liste: Vec<String> = spalten
                    .get_untracked()
                    .split([',', ' '])
                    .map(str::trim)
                    .filter(|g| !g.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                let text = if liste.is_empty() { t!("Auswahl angelegt (Strg+Z holt es zurück)", "Choice created (Ctrl+Z brings it back)") } else { t!("Katalog angelegt (Strg+Z holt es zurück)", "Catalog created (Ctrl+Z brings it back)") };
                b.fuehre_in(datei.get_untracked(), Befehl::Katalog(protokoll::Katalogaenderung::Neu { name: name.get_untracked().trim().to_owned(), spalten: liste }), text);
                offen.set(false);
                name.set(String::new());
                spalten.set(String::new());
            };
            view! {
                <div class="katalog-neu">
                    <Show when=move || offen.get() fallback=move || view! {
                        <button type="button" data-katalog-knopf="neu" title=t!("Einen Katalog (Tabelle mit Spalten) oder eine einfache Auswahl anlegen", "Create a catalog (table with columns) or a simple choice") on:click=move |_| offen.set(true)>{t!("+ Katalog oder Auswahl", "+ Catalog or choice")}</button>
                    }>
                        <form on:submit=move |ev: leptos::ev::SubmitEvent| { ev.prevent_default(); anlegen(); }>
                            <input type="text" data-katalog-neu-name placeholder="Name (leer: Katalog)" autofocus prop:value=move || name.get() on:input=move |ev| name.set(event_target_value(&ev))/>
                            <input type="text" data-katalog-neu-spalten placeholder="Spalten: Größen mit Komma; leer: einfache Auswahl" prop:value=move || spalten.get() on:input=move |ev| spalten.set(event_target_value(&ev))/>
                            <button type="submit" data-katalog-knopf="neu-anlegen">{t!("anlegen", "create")}</button>
                            <button type="button" on:click=move |_| offen.set(false)>{t!("abbrechen", "cancel")}</button>
                        </form>
                    </Show>
                </div>
            }
        })}
        </div>
    }
}

/// Die Adresse mit `wahl=auswahl:zeile` statt einer früheren Wahl derselben Auswahl.
fn mit_wahl(
    q: &leptos_router::params::ParamsMap,
    auswahl: &str,
    zeile: &str,
) -> leptos_router::params::ParamsMap {
    let mut q = q.clone();
    let andere: Vec<String> = q
        .get_all("wahl")
        .unwrap_or_default()
        .into_iter()
        .filter(|w| w.split_once(':').is_none_or(|(a, _)| a.trim() != auswahl))
        .collect();
    q.remove("wahl");
    for w in andere {
        q.insert("wahl", w);
    }
    q.insert("wahl", format!("{auswahl}:{zeile}"));
    q
}

fn speicher() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Ob der Katalog zuletzt eingeklappt war.
pub(crate) fn katalog_zu(schluessel: &str) -> bool {
    speicher().is_some_and(|s| s.get_item(schluessel).ok().flatten().is_some())
}

pub(crate) fn merke_katalog_zu(schluessel: &str, zu: bool) {
    if let Some(s) = speicher() {
        let _ = if zu {
            s.set_item(schluessel, "1")
        } else {
            s.remove_item(schluessel)
        };
    }
}

/// Was im Katalog entfernt werden soll: erst kommt eine Rückfrage mit den Folgen.
#[derive(Debug, Clone, PartialEq)]
enum Weg {
    Zeile(String),
    Spalte(String),
}

impl Weg {
    fn aenderung(&self, katalog: &str) -> protokoll::Katalogaenderung {
        match self {
            Self::Zeile(z) => protokoll::Katalogaenderung::ZeileEntfernen {
                katalog: katalog.to_owned(),
                zeile: z.clone(),
            },
            Self::Spalte(g) => protokoll::Katalogaenderung::SpalteEntfernen {
                katalog: katalog.to_owned(),
                groesse: g.clone(),
            },
        }
    }

    fn titel(&self) -> String {
        match self {
            Self::Zeile(z) => t!(format!("Zeile {z}"), format!("Row {z}")),
            Self::Spalte(g) => t!(format!("Spalte {g}"), format!("Column {g}")),
        }
    }

    fn ohne_folgen(&self) -> &'static str {
        match self {
            Self::Zeile(_) => t!(
                "Keine Punkte oder Fragen wählen sie.",
                "No points or questions pick it."
            ),
            Self::Spalte(_) => t!(
                "Kein Block braucht die Größe.",
                "No block needs the quantity."
            ),
        }
    }

    fn erledigt(&self) -> &'static str {
        match self {
            Self::Zeile(_) => t!(
                "Zeile entfernt (Strg+Z holt sie zurück)",
                "Row removed (Ctrl+Z brings it back)"
            ),
            Self::Spalte(_) => t!(
                "Spalte entfernt (Strg+Z holt sie zurück)",
                "Column removed (Ctrl+Z brings it back)"
            ),
        }
    }
}

/// Setzt den Fokus auf das erste Element zu `selektor`; ein Eingabefeld wird markiert,
/// damit Tippen den Wert ersetzt (B1).
fn fokus_selektor(selektor: &str) {
    use web_sys::wasm_bindgen::JsCast as _;
    let Some(e) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.query_selector(selektor).ok().flatten())
    else {
        return;
    };
    if let Some(feld) = e.dyn_ref::<web_sys::HtmlInputElement>() {
        let _ = feld.focus();
        feld.select();
    } else if let Some(h) = e.dyn_ref::<web_sys::HtmlElement>() {
        let _ = h.focus();
    }
}

/// Ein Katalogwert als Text für eine neue Zeile: voll, mit Punkt; ohne Wert `1`.
fn volle_zahl(w: Option<f64>) -> String {
    w.filter(|w| w.is_finite())
        .map_or_else(|| "1".to_owned(), |w| w.to_string())
}

/// Setzt den Fokus auf das Gitter, damit Strg+Z nach einem Knopf wirkt.
fn fokus_ins_gitter() {
    use web_sys::wasm_bindgen::JsCast as _;
    if let Some(e) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.query_selector("[data-gitter]").ok().flatten())
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = e.focus();
    }
}

/// Ein Katalog als Tabelle (Teil D): nur lesen; eine Zeile lässt sich für die Frage wählen.
#[component]
fn Katalogtabelle(
    katalog: protokoll::Gitterkatalog,
    datei: Memo<DateiPfad>,
    /// Der erste Punkt: Aus Bauen in eine leere Frage nimmt die Wahl seine Eingänge mit.
    erster_punkt: Option<String>,
    /// Die Größen des Modells, für eine neue Spalte.
    groessen: std::sync::Arc<Vec<String>>,
) -> impl IntoView {
    let abfrage = use_query_map();
    let navigate = StoredValue::new(use_navigate());
    let frage_neu = use_context::<crate::gespeichert::FrageNeu>();
    let vorwahl = use_context::<crate::werkbank::Vorwahlstand>();
    let name = katalog.auswahl.name.to_string();
    // Teil B: Bearbeiten nur auf der obersten Ebene der Datei.
    let bearbeiten = use_context::<Bearbeiten>().filter(|_| katalog.bearbeitbar);
    let ist_katalog = katalog.auswahl.katalog.is_some();
    let (spaltennamen, zeilen): (Vec<String>, Vec<(String, Vec<f64>)>) =
        match &katalog.auswahl.katalog {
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
    let stellen = std::sync::Arc::new(katalog.stellen.clone());
    let befehl = move |a: protokoll::Katalogaenderung, text: &str| {
        if let Some(b) = bearbeiten {
            b.fuehre_in(datei.get_untracked(), Befehl::Katalog(a), text);
        }
    };
    // In den Code springen: Zeile `n` der Datei.
    let zum_code = move |n: usize| {
        let mut q = abfrage.get_untracked();
        q.insert("ansicht", "code".to_owned());
        q.insert("zeile", n.to_string());
        let ziel = vorwahl.map_or_else(
            || crate::werkbank::datei_adresse(&datei.get_untracked(), &q),
            |v| v.adresse(&datei.get_untracked(), &q),
        );
        navigate.with_value(|nav| {
            nav(
                &ziel,
                NavigateOptions {
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        });
    };
    // Rückfrage vor dem Entfernen einer Zeile: was sie nach sich zieht (Vorschau des Kerns).
    let entfernen_frage = RwSignal::new(None::<(Weg, Result<String, String>)>);
    let umbenennen = RwSignal::new(None::<String>);
    // K6: Nach „+ darunter“ öffnet die neue Zeile gleich ihr Umbenennen.
    // Erst die neu geladene Tabelle hat die Zeile; die alte lässt den Wunsch liegen.
    if let Some(b) = bearbeiten {
        let vorsatz = format!("katalogzeile:{name}:");
        let zellvorsatz = format!("katalogzelle:{name}:");
        let name2 = name.clone();
        let namen: Vec<String> = zeilen.iter().map(|z| z.0.clone()).collect();
        Effect::new(move |_| {
            let neu = b.waehle.with(|w| {
                w.as_ref()
                    .and_then(|w| w.strip_prefix(&vorsatz))
                    .filter(|z| namen.iter().any(|n| n == z))
                    .map(str::to_owned)
            });
            if let Some(z) = neu {
                b.waehle.set(None);
                umbenennen.set(Some(z));
            }
            // A5: nach dem Umbenennen in die erste Zelle der Zeile.
            let zelle = b.waehle.with(|w| {
                w.as_ref()
                    .and_then(|w| w.strip_prefix(&zellvorsatz))
                    .filter(|z| namen.iter().any(|n| n == z))
                    .map(str::to_owned)
            });
            if let Some(z) = zelle {
                b.waehle.set(None);
                fokus_selektor(&format!(
                    "[data-gitter-katalog=\"{name2}\"] [data-katalog-zelle=\"{z}|0\"]"
                ));
            }
        });
    }
    let neue_spalte = RwSignal::new(String::new());
    let katalogname = name.clone();
    let frage_entfernen = move |weg: Weg| {
        let werkstand = use_context::<Werkstand>();
        let Some(w) = werkstand else {
            return;
        };
        let anfrage = protokoll::BefehlAnfrage {
            datei: datei.get_untracked(),
            ebene: protokoll::Ebenenwahl::Oberste,
            stand: w.stand.get_untracked(),
            befehl: Befehl::Katalog(weg.aenderung(&katalogname)),
            nur_vorschau: true,
        };
        leptos::task::spawn_local(async move {
            let antwort = match api::bild_befehl(anfrage).await {
                Ok(Ok(protokoll::Befehlsergebnis::Vorschau { hinweis, .. })) => Ok(hinweis),
                Ok(Ok(protokoll::Befehlsergebnis::Abgelehnt { grund, .. })) => Err(grund),
                Ok(Ok(_)) => Err(t!(
                    "Das geht gerade nicht; bitte noch einmal.",
                    "That does not work right now; please try again."
                )
                .to_owned()),
                Ok(Err(f)) => Err(f.to_string()),
                Err(f) => Err(f.to_string()),
            };
            let _ = entfernen_frage.try_set(Some((weg, antwort)));
        });
    };
    // P5: Steht in Fragen eine Frage, rechnet die Tabelle sie je Zeile (nur aufgeklappt);
    // bis die neuen Zahlen da sind, stehen die alten grau.
    let ergebnis = Zeilenergebnis(RwSignal::new(None));
    let ergebnis_rechnet = RwSignal::new(false);
    let ergebnis_offen = RwSignal::new(true);
    let ergebnis_fehler = RwSignal::new(None::<String>);
    {
        let werkstand = use_context::<Werkstand>();
        let auswahl = katalog.auswahl.name.clone();
        let schluessel = Memo::new(move |_| {
            let in_fragen = vorwahl.is_some_and(|v| v.0.get() == Vorwahl::Fragen);
            let modell = datei.with(DateiPfad::modell);
            let mut f = abfrage.with(|q| api::frage_aus(&modell, q));
            // Die Wahl dieses Katalogs ändert die Zahlen je Zeile nicht.
            f.wahlen.retain(|w| w.auswahl != auswahl);
            (in_fragen && f.sucht_etwas()).then_some(f)
        });
        let auswahl = katalog.auswahl.name.clone();
        let erste_zeile = zeilen.first().map(|z| z.0.clone());
        let auftrag = StoredValue::new(0_u32);
        Effect::new(move |_| {
            let f = schluessel.get();
            let offen = ergebnis_offen.get();
            if let Some(w) = werkstand {
                w.stand.track();
            }
            auftrag.update_value(|a| *a += 1);
            let Some(mut f) = f.filter(|_| offen) else {
                ergebnis.0.set(None);
                ergebnis_fehler.set(None);
                ergebnis_rechnet.set(false);
                return;
            };
            // Mit der gewählten Zeile der Adresse, damit der Verlauf dort beginnt.
            if let Some(w) = abfrage.with_untracked(|q| {
                api::frage_aus(&datei.with_untracked(DateiPfad::modell), q)
                    .wahlen
                    .into_iter()
                    .find(|w| w.auswahl == auswahl)
            }) {
                f.waehle(w);
            } else if let Some(z) = erste_zeile.clone() {
                // Ohne Wahl beginnt der Verlauf bei der ersten Zeile (E5).
                f.waehle(protokoll::Wahl {
                    auswahl: auswahl.clone(),
                    zeile: protokoll::ZeilenName::neu(&z),
                });
            }
            let nr = auftrag.get_value();
            ergebnis_rechnet.set(true);
            let auswahl = auswahl.clone();
            leptos::task::spawn_local(async move {
                let antwort =
                    api::wahlverlauf_rechnen(protokoll::WahlverlaufAnfrage { frage: f, auswahl })
                        .await;
                if auftrag.try_get_value() != Some(nr) {
                    return;
                }
                let (a, fehler) = match antwort {
                    Ok(Ok(a)) => (Some(a), None),
                    Ok(Err(f)) => (None, Some(f.to_string())),
                    Err(f) => (None, Some(f.to_string())),
                };
                let _ = ergebnis.0.try_set(a);
                let _ = ergebnis_fehler.try_set(fehler);
                let _ = ergebnis_rechnet.try_set(false);
            });
        });
    }
    // E6: die erste Zeile, die alle Nachweise hält (Kataloge stehen meist der Größe nach).
    let erste_haltende = Memo::new(move |_| {
        ergebnis.0.with(|e| {
            let e = e.as_ref()?;
            if e.nachweise.is_empty() {
                return None;
            }
            e.punkte
                .iter()
                .find(|p| {
                    p.stand
                        .as_ref()
                        .is_ok_and(|s| s.nachweise.iter().all(|n| n.erfuellt() == Some(true)))
                })
                .map(|p| p.zeile.to_string())
        })
    });
    // Gewählt ist die Zeile, die die Frage in der Adresse nennt.
    let gewaehlt = {
        let name = name.clone();
        Memo::new(move |_| {
            abfrage.with(|q| {
                q.get_all("wahl")
                    .unwrap_or_default()
                    .into_iter()
                    .find_map(|w| {
                        let (a, z) = w.split_once(':')?;
                        (a.trim() == name).then(|| z.trim().to_owned())
                    })
            })
        })
    };
    // A2: Sortieren nur der Anzeige, gemerkt je Katalog.
    let sortier_schluessel = StoredValue::new(format!(
        "wn-katalog-sortierung:{}:{name}",
        datei.get_untracked()
    ));
    let sortierung = RwSignal::new(None::<Sortierung>);
    Effect::new(move |erstes: Option<()>| {
        if erstes.is_none() {
            // Erst im Browser: gemerkte Sortierung lesen (der Server kennt sie nicht).
            sortierung.set(sortier_schluessel.with_value(|k| crate::sortierung::gemerkt(k)));
        }
    });
    let tbody = NodeRef::<leptos::html::Tbody>::new();
    {
        let namen: Vec<String> = zeilen.iter().map(|z| z.0.clone()).collect();
        let spalten = spaltennamen.clone();
        let werte: Vec<Vec<f64>> = zeilen.iter().map(|z| z.1.clone()).collect();
        let geaendert = StoredValue::new(false);
        Effect::new(move |_| {
            let s = sortierung.get();
            let Some(t) = tbody.get() else {
                return;
            };
            if s.is_none() && !geaendert.get_value() {
                return;
            }
            geaendert.set_value(s.is_some());
            let folge = ergebnis.0.with(|e| {
                crate::sortierung::reihenfolge(&namen, s.as_ref(), |i| {
                    match s.as_ref().map(|s| &s.spalte) {
                        Some(Sortspalte::Wert(g)) => {
                            let j = spalten.iter().position(|x| x == g)?;
                            werte.get(i)?.get(j).copied()
                        }
                        Some(Sortspalte::Gesucht(g)) => {
                            let e = e.as_ref()?;
                            let j = e.gesucht.iter().position(|x| x.als_str() == g)?;
                            let p = e.punkte.iter().find(|p| {
                                Some(p.zeile.als_str()) == namen.get(i).map(String::as_str)
                            })?;
                            p.stand.as_ref().ok()?.werte.get(j).copied()
                        }
                        Some(Sortspalte::Nachweis(n)) => {
                            let e = e.as_ref()?;
                            let j = e.nachweise.iter().position(|x| x.name().als_str() == n)?;
                            let p = e.punkte.iter().find(|p| {
                                Some(p.zeile.als_str()) == namen.get(i).map(String::as_str)
                            })?;
                            match p.stand.as_ref().ok()?.nachweise.get(j)? {
                                protokoll::Nachweiswert::Auslastung(a) => Some(*a),
                                protokoll::Nachweiswert::Abstand(d) => Some(-*d),
                                protokoll::Nachweiswert::NichtBewertbar => None,
                            }
                        }
                        Some(Sortspalte::Name) | None => None,
                    }
                })
            });
            let folge: Vec<&str> = folge
                .iter()
                .filter_map(|&i| namen.get(i).map(String::as_str))
                .collect();
            crate::sortierung::ordne_zeilen(&t, &folge);
        });
    }
    let merke_sortierung = move |s: Option<Sortierung>| {
        sortier_schluessel.with_value(|k| crate::sortierung::merke(k, s.as_ref()));
    };
    Effect::new(move |vorher: Option<bool>| {
        let s = sortierung.get();
        // Nicht beim ersten Lauf (da ist noch nichts gelesen) merken.
        if vorher.is_some() {
            merke_sortierung(s);
        }
        true
    });
    let n_spalten = spaltennamen.len();
    let frage_spalte = frage_entfernen.clone();
    let kopf = katalog
        .spalten
        .iter()
        .zip(&spaltennamen)
        .map(|(info, g)| {
            let g2 = g.clone();
            let fe = frage_spalte.clone();
            let (beschreibung, einheit) = info.as_ref().map_or((String::new(), String::new()), |i| {
                (i.beschreibung.clone(), crate::format::einheit_schoen(&i.einheit))
            });
            let sp = Sortspalte::Wert(g.clone());
            let klick = crate::sortierung::kopf_klick(sortierung, sp.clone());
            view! {
                <th class="gitter-katalog-spalte sortierbar" title=t!("Klick sortiert die Anzeige (der Text bleibt)", "Click sorts the display (the text stays)") on:click=klick>
                    <span class="gitter-beschreibung">{beschreibung}</span>
                    " "<code>{g.clone()}</code>
                    {(!einheit.is_empty()).then(|| view! { <span class="gitter-einheit">{format!(" [{einheit}]")}</span> })}
                    <span class="sortiert">{move || sortierung.with(|s| crate::sortierung::zeichen(s.as_ref(), &sp))}</span>
                    {(bearbeiten.is_some() && n_spalten > 1).then(|| {
                        let g2 = g2.clone();
                        let fe = fe.clone();
                        view! {
                            <button type="button" class="leise entfernen" data-katalog-knopf="spalte-entfernen" title=t!(format!("Spalte {g2} entfernen; vorher steht da, welche Blöcke sie brauchen"), format!("Remove column {g2}; first it says which blocks need it"))
                                on:click=move |_| fe(Weg::Spalte(g2.clone()))>"×"</button>
                        }
                    })}
                </th>
            }
        })
        .collect_view();
    // Je Spalte einheitlich geschrieben.
    let spalten_text: Vec<Vec<String>> = (0..n_spalten)
        .map(|j| {
            let werte: Vec<(f64, Option<f64>)> = zeilen
                .iter()
                .map(|z| (z.1.get(j).copied().unwrap_or(f64::NAN), None))
                .collect();
            crate::format::spalte(&werte)
        })
        .collect();
    let koerper = zeilen
        .iter()
        .enumerate()
        .map(|(i, z)| {
            let zeile = z.0.clone();
            let ort = stellen.get(i).cloned();
            let werte = spalten_text
                .iter()
                .enumerate()
                .map(|(j, s)| {
                    let text = s.get(i).map(|t| anzeige(&ohne_nullen(t))).unwrap_or_default();
                    let sprung = ort.as_ref().and_then(|o| o.werte.get(j)).map(|w| w.0);
                    let titel = sprung.map(|n| t!(format!("Zeile {n} im Code; Doppelklick springt dorthin"), format!("Line {n} in code; double-click jumps there"))).unwrap_or_default();
                    match bearbeiten {
                        Some(_) => {
                            let (kn, zn, sn, alt) = (name.clone(), zeile.clone(), spaltennamen.get(j).cloned().unwrap_or_default(), text.clone());
                            view! {
                                <td class="gitter-katalog-wert">
                                    <input type="text" class="gitter-wert" data-katalog-zelle=format!("{zeile}|{j}") title=titel prop:value=text.clone()
                                        on:change=move |ev| {
                                            let neu = event_target_value(&ev).trim().to_owned();
                                            if neu.is_empty() || neu == alt {
                                                return;
                                            }
                                            befehl(protokoll::Katalogaenderung::Zelle { katalog: kn.clone(), zeile: zn.clone(), spalte: sn.clone(), wert: neu }, t!("Wert gesetzt (Strg+Z holt ihn zurück)", "Value set (Ctrl+Z brings it back)"));
                                        }
                                        on:keydown=move |ev| {
                                            if ev.key() == "Enter" {
                                                use web_sys::wasm_bindgen::JsCast as _;
                                                if let Some(e) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
                                                    let _ = e.blur();
                                                }
                                            }
                                        }
                                        on:dblclick=move |_| { if let Some(n) = sprung { zum_code(n); } }/>
                                </td>
                            }.into_any()
                        }
                        None => view! {
                            <td class="gitter-katalog-wert" title=titel on:dblclick=move |_| { if let Some(n) = sprung { zum_code(n); } }>{text}</td>
                        }.into_any(),
                    }
                })
                .collect_view();
            let name_zeile = ort.as_ref().map(|o| o.name.0);
            let kn = name.clone();
            let zn = zeile.clone();
            let zn2 = zeile.clone();
            let zn3 = zeile.clone();
            // B4: die Werte ungekürzt, nicht so, wie die Tabelle sie zeigt.
            let vorlage: Vec<String> = (0..n_spalten)
                .map(|j| volle_zahl(z.1.get(j).copied()))
                .collect();
            let kn2 = name.clone();
            let frage_entfernen = frage_entfernen.clone();
            let namenszelle = move || {
                if umbenennen.get().as_deref() == Some(zn.as_str()) {
                    let (alt, kn) = (zn.clone(), kn.clone());
                    let feld = NodeRef::<leptos::html::Input>::new();
                    Effect::new(move |_| {
                        if let Some(e) = feld.get() {
                            let _ = e.focus();
                            e.select();
                        }
                    });
                    view! {
                        <input type="text" class="gitter-umbenennen" data-katalog-umbenennen value=alt.clone() autofocus node_ref=feld
                            on:keydown=move |ev| match ev.key().as_str() {
                                "Enter" => {
                                    let neu = event_target_value(&ev).trim().to_owned();
                                    umbenennen.set(None);
                                    if !neu.is_empty() && neu != alt {
                                        befehl(protokoll::Katalogaenderung::ZeileUmbenennen { katalog: kn.clone(), zeile: alt.clone(), neu }, t!("Zeile umbenannt, überall, wo sie genannt ist (Strg+Z holt es zurück)", "Row renamed, everywhere it is named (Ctrl+Z brings it back)"));
                                    }
                                }
                                "Escape" => umbenennen.set(None),
                                _ => {}
                            }
                            on:blur=move |_| { let _ = umbenennen.try_set(None); }/>
                    }.into_any()
                } else {
                    let z = zn.clone();
                    let titel = if bearbeiten.is_some() { t!("Doppelklick benennt um; Strg+Doppelklick springt in den Code", "Double-click renames; Ctrl+double-click jumps to the code") } else { t!("Doppelklick springt in den Code", "Double-click jumps to the code") };
                    view! {
                        <code title=titel on:dblclick=move |ev| {
                            if bearbeiten.is_some() && !(ev.ctrl_key() || ev.meta_key()) {
                                umbenennen.set(Some(z.clone()));
                            } else if let Some(n) = name_zeile {
                                zum_code(n);
                            }
                        }>{zn.clone()}</code>
                    }.into_any()
                }
            };
            let zeilenknoepfe = bearbeiten.map(|_| {
                let (kn, zn) = (kn2.clone(), zn2.clone());
                let vorlage = vorlage.clone();
                let frage_entfernen = frage_entfernen.clone();
                let zn3 = zn3.clone();
                view! {
                    <button type="button" class="leise" data-katalog-knopf="zeile-darunter" title=t!("Neue Zeile darunter, mit den Werten dieser Zeile", "New row below, with this row's values")
                        on:click=move |_| befehl(protokoll::Katalogaenderung::ZeileAnlegen { katalog: kn.clone(), name: String::new(), werte: vorlage.clone(), nach: Some(zn.clone()) }, t!("Zeile angelegt (Strg+Z holt es zurück)", "Row created (Ctrl+Z brings it back)"))>{t!("+ darunter", "+ below")}</button>
                    <button type="button" class="leise entfernen" data-katalog-knopf="zeile-entfernen" title=t!("Zeile entfernen; vorher steht da, wer sie wählt", "Remove row; first it says who picks it")
                        on:click=move |_| frage_entfernen(Weg::Zeile(zn3.clone()))>"×"</button>
                }
            });
            let (n1, z1, z2) = (name.clone(), zeile.clone(), zeile.clone());
            let (z4, z5) = (zeile.clone(), zeile.clone());
            let erster = erster_punkt.clone();
            let waehle = move |_| {
                let q = mit_wahl(&abfrage.get_untracked(), &n1, &z1);
                let mut q = q;
                // In Fragen bleibt das Gitter offen (Zeilen vergleichen); aus Bauen geht es
                // in die Frage.
                if vorwahl.is_none_or(|v| v.0.get_untracked() != Vorwahl::Fragen) {
                    q.remove("ansicht");
                    // P6: Eine leere Frage bekommt die Eingänge des ersten Punkts dazu.
                    let modell = datei.with_untracked(DateiPfad::modell);
                    let leer = api::frage_aus(&modell, &q).groessen.is_empty();
                    if leer && let Some(p) = &erster {
                        q.insert(UEBERNEHMEN_SCHLUESSEL, p.clone());
                    }
                }
                if let Some(f) = frage_neu {
                    let _ = f.wartet.try_set(true);
                }
                let ziel = werkbank_adresse(&datei.get_untracked(), &q, Vorwahl::Fragen);
                navigate.with_value(|nav| nav(&ziel, NavigateOptions::default()));
            };
            view! {
                <tr data-katalog-zeile=zeile.clone() class:gewaehlt=move || gewaehlt.get().as_deref() == Some(z2.as_str())
                    class:haelt=move || erste_haltende.get().as_deref() == Some(z4.as_str())
                    title=move || (erste_haltende.get().as_deref() == Some(z5.as_str())).then_some(t!("erste Zeile, die alle Nachweise hält", "first row that passes all checks"))>
                    <th class="gitter-katalog-name">{namenszelle}</th>
                    {werte}
                    {ergebniszellen(ergebnis.0, zeile.clone())}
                    <td class="gitter-katalog-knoepfe">
                        {zeilenknoepfe}
                        <button type="button" class="leise" data-katalog-wahl=zeile.clone()
                            title=t!("Diese Zeile in der Frage wählen", "Pick this row in the question") on:click=waehle>
                            {move || if vorwahl.is_some_and(|v| v.0.get() == Vorwahl::Fragen) { t!("für die Frage", "for the question") } else { t!("in Fragen wählen", "pick in questions") }}
                        </button>
                    </td>
                </tr>
            }
        })
        .collect_view();
    let anzahl = zeilen.len();
    let unterschrift = if bearbeiten.is_some() {
        t!(format!(" · {anzahl} Zeilen"), format!(" · {anzahl} rows"))
    } else if katalog.bearbeitbar {
        t!(
            format!(" · {anzahl} Zeilen, nur lesen"),
            format!(" · {anzahl} rows, read only")
        )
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
    // Unter der Tabelle: Zeile am Ende, Spalte dazu, Rückfrage vor dem Entfernen.
    let fuss = bearbeiten.map(|_| {
        let (k1, k2, k3, k4) = (name.clone(), name.clone(), name.clone(), name.clone());
        let letzte: Vec<String> = (0..n_spalten)
            .map(|j| volle_zahl(zeilen.last().and_then(|z| z.1.get(j).copied())))
            .collect();
        let n_zeilen = anzahl;
        let liste_id = format!("wn-groessen-{name}");
        let optionen = groessen
            .iter()
            .filter(|g| !spaltennamen.contains(g))
            .map(|g| view! { <option value=g.clone()></option> })
            .collect_view();
        view! {
            <div class="katalog-fuss">
                <button type="button" data-katalog-knopf="zeile-ende" title=t!("Neue Zeile am Ende, mit den Werten der letzten", "New row at the end, with the values of the last one")
                    on:click=move |_| befehl(protokoll::Katalogaenderung::ZeileAnlegen { katalog: k1.clone(), name: String::new(), werte: letzte.clone(), nach: None }, t!("Zeile angelegt (Strg+Z holt es zurück)", "Row created (Ctrl+Z brings it back)"))>{t!("+ Zeile", "+ Row")}</button>
                {ist_katalog.then(|| view! {
                    <input type="text" class="katalog-neue-spalte" data-katalog-neue-spalte list=liste_id.clone() placeholder="+ Spalte: Größe"
                        prop:value=move || neue_spalte.get()
                        on:input=move |ev| neue_spalte.set(event_target_value(&ev))
                        on:keydown=move |ev| {
                            if ev.key() == "Enter" {
                                let g = neue_spalte.get_untracked().trim().to_owned();
                                if !g.is_empty() {
                                    neue_spalte.set(String::new());
                                    befehl(protokoll::Katalogaenderung::SpalteAnlegen { katalog: k2.clone(), groesse: g, werte: vec!["1".to_owned(); n_zeilen] }, t!("Spalte angelegt, alle Werte stehen auf 1 und sind einzutragen (Strg+Z nimmt sie zurück)", "Column created, all values are 1 and need to be filled in (Ctrl+Z takes it back)"));
                                    fokus_ins_gitter();
                                }
                            }
                        }/>
                    <datalist id=liste_id.clone()>{optionen}</datalist>
                })}
                {move || entfernen_frage.get().map(|(weg, folgen)| {
                    let (k3, k4, w) = (k3.clone(), k4.clone(), weg.clone());
                    let _ = k4;
                    match folgen {
                        Ok(hinweis) => {
                            let satz = if hinweis.is_empty() { weg.ohne_folgen().to_owned() } else { hinweis };
                            view! {
                                <p class="katalog-rueckfrage" data-katalog-rueckfrage role="status">
                                    {t!(format!("{} entfernen? {satz} ", weg.titel()), format!("Remove {}? {satz} ", weg.titel()))}
                                    <button type="button" data-katalog-knopf="entfernen-ja" on:click=move |_| {
                                        entfernen_frage.set(None);
                                        befehl(w.aenderung(&k3), w.erledigt());
                                        fokus_ins_gitter();
                                    }>{t!("entfernen", "remove")}</button>
                                    <button type="button" on:click=move |_| entfernen_frage.set(None)>{t!("abbrechen", "cancel")}</button>
                                </p>
                            }.into_any()
                        }
                        Err(grund) => view! {
                            <p class="katalog-rueckfrage fehler" data-katalog-rueckfrage role="status">
                                {t!(format!("{} lässt sich nicht entfernen: {grund} ", weg.titel()), format!("{} cannot be removed: {grund} ", weg.titel()))}
                                <button type="button" on:click=move |_| entfernen_frage.set(None)>{t!("schließen", "close")}</button>
                            </p>
                        }.into_any(),
                    }
                })}
            </div>
        }
    });
    // Eingeklappt bleibt eingeklappt, auch nach dem Neuladen (im Speicher des Browsers).
    let schluessel = StoredValue::new(format!("wn-katalog-zu:{}:{name}", datei.get_untracked()));
    let zu = RwSignal::new(false);
    Effect::new(move |_| {
        if schluessel.with_value(|k| katalog_zu(k)) {
            zu.set(true);
        }
    });
    let umgeklappt = move |ev: leptos::ev::Event| {
        use web_sys::wasm_bindgen::JsCast as _;
        let Some(e) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        let offen = e.has_attribute("open");
        zu.set(!offen);
        schluessel.with_value(|k| merke_katalog_zu(k, !offen));
    };
    Effect::new(move |_| ergebnis_offen.set(!zu.get()));
    let ergebnis = ergebnis.0;
    let rechnet = ergebnis_rechnet;
    // Kopf der Ergebnisspalten: die gesuchten Größen, dann die Nachweise.
    let ergebniskopf = move || {
        ergebnis.with(|e| {
            let e = e.as_ref()?;
            let groessen = e
                .gesucht
                .iter()
                .map(|g| {
                    let info = e.verzeichnis.groesse(g);
                    let beschreibung = info.map(|i| i.beschreibung.clone()).unwrap_or_default();
                    let einheit = info
                        .map(|i| crate::format::einheit_schoen(&i.einheit))
                        .filter(|t| !t.is_empty() && t != "1")
                        .map(|t| format!(" [{t}]"))
                        .unwrap_or_default();
                    let sp = Sortspalte::Gesucht(g.to_string());
                    let klick = crate::sortierung::kopf_klick(sortierung, sp.clone());
                    view! {
                        <th class="gitter-katalog-spalte katalog-ergebnis sortierbar" title=t!("gesucht in der Frage; Klick sortiert die Anzeige", "sought in the question; click sorts the display") on:click=klick>
                            <span class="gitter-beschreibung">{beschreibung}</span>" "<code>{g.to_string()}</code>
                            <span class="gitter-einheit">{einheit}</span>
                            <span class="sortiert">{move || sortierung.with(|s| crate::sortierung::zeichen(s.as_ref(), &sp))}</span>
                        </th>
                    }
                })
                .collect_view();
            let nachweise = e
                .nachweise
                .iter()
                .map(|b| {
                    let sp = Sortspalte::Nachweis(b.name().to_string());
                    let klick = crate::sortierung::kopf_klick(sortierung, sp.clone());
                    view! {
                        <th class="gitter-katalog-spalte katalog-ergebnis sortierbar" title=t!("Nachweis: Auslastung (über 100 % verletzt); Klick sortiert die Anzeige", "Check: utilisation (above 100 % fails); click sorts the display") on:click=klick>
                            {b.name().to_string()}
                            <span class="sortiert">{move || sortierung.with(|s| crate::sortierung::zeichen(s.as_ref(), &sp))}</span>
                        </th>
                    }
                })
                .collect_view();
            Some(view! { {groessen}{nachweise} })
        })
    };
    view! {
        <details class="gitter-katalog" data-gitter-katalog=name.clone() prop:open=move || !zu.get() on:toggle=umgeklappt>
            <summary><h3>{format!("{art} {name}")}<span class="rest">{unterschrift}</span>
                <span class="rest katalog-rechnet" class:sichtbar=move || rechnet.get() data-katalog-rechnet>{t!(" · rechnet die Frage je Zeile …", " · computing the question per row …")}</span>
                {move || ergebnis_fehler.get().map(|f| view! { <span class="rest katalog-ohne-ergebnis" data-katalog-ohne-ergebnis title=f.clone()>{t!(format!(" · kein Ergebnis je Zeile: {f}"), format!(" · no result per row: {f}"))}</span> })}
            </h3></summary>
            <div class="gitter-rahmen">
                <table class="gitter-tabelle" class:veraltet=move || rechnet.get()>
                    <thead><tr><th class="gitter-ecke sortierbar" title=t!("Klick sortiert nach dem Zeilennamen (nur die Anzeige)", "Click sorts by row name (display only)") on:click=crate::sortierung::kopf_klick(sortierung, Sortspalte::Name)>{t!("Zeile", "Row")}
                        <span class="sortiert">{move || sortierung.with(|s| crate::sortierung::zeichen(s.as_ref(), &Sortspalte::Name))}</span>
                    </th>{kopf}{ergebniskopf}<th></th></tr></thead>
                    <tbody node_ref=tbody>{koerper}</tbody>
                </table>
            </div>
            {fuss}
        </details>
    }
    .into_any()
}

/// Ergebnis der Frage je Zeile eines Katalogs (P5).
#[derive(Clone, Copy)]
struct Zeilenergebnis(RwSignal<Option<protokoll::WahlverlaufAntwort>>);

/// Die Zellen der Ergebnisspalten einer Katalogzeile.
fn ergebniszellen(
    ergebnis: RwSignal<Option<protokoll::WahlverlaufAntwort>>,
    zeile: String,
) -> impl IntoView {
    move || {
        ergebnis.with(|e| {
            let e = e.as_ref()?;
            let n = e.gesucht.len() + e.nachweise.len();
            let punkt = e.punkte.iter().find(|p| p.zeile.als_str() == zeile);
            let stand = match punkt.map(|p| &p.stand) {
                Some(Ok(s)) => s,
                Some(Err(f)) => {
                    let grund = f.to_string();
                    return Some(
                        (0..n)
                            .map(|_| view! { <td class="gitter-katalog-wert katalog-ergebnis ohne" title=grund.clone()>"–"</td> })
                            .collect_view()
                            .into_any(),
                    );
                }
                None => {
                    return Some(
                        (0..n)
                            .map(|_| view! { <td class="gitter-katalog-wert katalog-ergebnis ohne" title=t!("nicht gerechnet (zu weit von der gewählten Zeile)", "not computed (too far from the picked row)")></td> })
                            .collect_view()
                            .into_any(),
                    );
                }
            };
            // Je Spalte einheitlich geschrieben, wie die Spalten des Katalogs (E4).
            let i = e.punkte.iter().position(|p| p.zeile.als_str() == zeile).unwrap_or(0);
            let werte = (0..stand.werte.len())
                .map(|j| {
                    let spalte: Vec<(f64, Option<f64>)> = e
                        .punkte
                        .iter()
                        .map(|p| {
                            let w = p.stand.as_ref().ok().and_then(|s| s.werte.get(j).copied());
                            (w.unwrap_or(f64::NAN), None)
                        })
                        .collect();
                    let text = crate::format::spalte(&spalte)
                        .get(i)
                        .map(|t| anzeige(&ohne_nullen(t)))
                        .unwrap_or_default();
                    view! { <td class="gitter-katalog-wert katalog-ergebnis">{text}</td> }
                })
                .collect_view();
            let nachweise = stand
                .nachweise
                .iter()
                .map(|w| {
                    let (text, verletzt) = match *w {
                        protokoll::Nachweiswert::Auslastung(a) => {
                            (format!("{} %", anzeige(&crate::format::zahl(a * 100.0))), a > 1.0)
                        }
                        protokoll::Nachweiswert::Abstand(d) => (anzeige(&crate::format::zahl(d)), d < 0.0),
                        protokoll::Nachweiswert::NichtBewertbar => ("–".to_owned(), false),
                    };
                    view! {
                        <td class="gitter-katalog-wert katalog-ergebnis" class:verletzt=verletzt
                            title=if verletzt { t!("Nachweis verletzt", "Check fails") } else { t!("Nachweis erfüllt", "Check passes") }>{text}</td>
                    }
                })
                .collect_view();
            Some(view! { {werte}{nachweise} }.into_any())
        })
    }
}

/// Ein gelöster Wert als Text für den Punkt: auf sechs gültige Stellen, sehr kleine und
/// große Werte mit Exponent.
fn wert_fuer_punkt(w: f64) -> String {
    // Sechs gültige Stellen: mehr trägt keine Rechnung, und der Text bleibt lesbar.
    let w: f64 = format!("{w:.5e}").parse().unwrap_or(w);
    if w == 0.0 || (1e-4..1e6).contains(&w.abs()) {
        format!("{w}")
    } else {
        format!("{w:e}")
    }
}

/// Die Werte eines Punkts aus einer Frage: die bekannten, wie eingegeben, und die gelösten
/// mit Zahl; ohne Zusatzgrößen, die es nur in der Frage gibt.
fn punktwerte(f: &protokoll::Frage, antwort: Option<&protokoll::Antwort>) -> Vec<(String, String)> {
    let zusatz: Vec<&str> = f
        .zusatzgroessen
        .iter()
        .filter_map(|z| z.split_whitespace().next())
        .collect();
    let mut werte: Vec<(String, String)> = f
        .groessen
        .iter()
        .filter(|e| !zusatz.contains(&e.groesse.als_str()))
        .filter_map(|e| match &e.rolle {
            protokoll::Rolle::Bekannt(t) if !t.trim().is_empty() => {
                Some((e.groesse.to_string(), t.trim().to_owned()))
            }
            _ => None,
        })
        .collect();
    for e in antwort.iter().flat_map(|a| &a.ergebnisse) {
        if let protokoll::Fruehergebnis::MitZahl(e) = e {
            let g = e.gesucht.to_string();
            if !zusatz.contains(&g.as_str()) && !werte.iter().any(|(n, _)| *n == g) {
                werte.push((g, wert_fuer_punkt(e.wert)));
            }
        }
    }
    werte
}

/// „als Punkt speichern“ im Ergebniskopf: die bekannten und die gelösten Werte der Frage
/// samt Wahlen als Punkt. Der Name wird gefragt; ein vorhandener Punkt wird nur nach
/// Rückfrage überschrieben.
#[expect(clippy::too_many_lines, reason = "jeder Text steht zweisprachig da")]
#[component]
pub(crate) fn AlsPunktSpeichern() -> impl IntoView {
    let (Some(st), Some(b), Some(datei)) = (
        use_context::<crate::werkzeuge::Antwortstand>(),
        use_context::<Bearbeiten>(),
        use_context::<crate::werkbank::Dateistand>(),
    ) else {
        return ().into_any();
    };
    let abfrage = use_query_map();
    let offen = RwSignal::new(false);
    let name = RwSignal::new(String::new());
    let vorhanden = RwSignal::new(Vec::<String>::new());
    let rueckfrage = RwSignal::new(false);
    let frage =
        move || abfrage.with_untracked(|q| api::frage_aus(&datei.0.get_untracked().modell(), q));
    let oeffne = move |_| {
        let f = frage();
        name.set(
            f.start
                .map_or_else(|| t!("Lösung", "Solution").to_owned(), |s| s.to_string()),
        );
        rueckfrage.set(false);
        offen.set(true);
        leptos::task::spawn_local(async move {
            if let Ok(Ok(l)) = api::punkte_holen(f.modell).await {
                let _ =
                    vorhanden.try_set(l.eintraege().iter().map(|p| p.name.to_string()).collect());
            }
        });
    };
    let speichere = move |ersetzen: bool| {
        let n = name.get_untracked().trim().to_owned();
        if n.is_empty() {
            return;
        }
        if !ersetzen && vorhanden.with_untracked(|v| v.contains(&n)) {
            rueckfrage.set(true);
            return;
        }
        let f = frage();
        let werte = st.antwort.with_untracked(|a| punktwerte(&f, a.as_ref()));
        let wahlen = f
            .wahlen
            .iter()
            .map(|w| (w.auswahl.to_string(), w.zeile.to_string()))
            .collect();
        b.fuehre_in(
            datei.0.get_untracked(),
            Befehl::PunktAnlegen {
                name: n,
                werte,
                wahlen,
                ersetzen,
            },
            if ersetzen {
                t!(
                    "Punkt überschrieben; Werte, die die Frage nicht nennt, bleiben stehen",
                    "Point overwritten; values the question does not name stay"
                )
            } else {
                t!(
                    "Als Punkt gespeichert; er steht im Reiter „Punkte“",
                    "Saved as a point; it is in the “Points” tab"
                )
            },
        );
        offen.set(false);
        rueckfrage.set(false);
    };
    view! {
        <span class="als-punkt">
            {move || if offen.get() {
                view! {
                    <span class="als-punkt-feld">
                        <input type="text" data-als-punkt-name prop:value=move || name.get() autofocus
                            on:input=move |ev| { name.set(event_target_value(&ev)); rueckfrage.set(false); }
                            on:keydown=move |ev| match ev.key().as_str() {
                                "Enter" => speichere(false),
                                "Escape" => offen.set(false),
                                _ => {}
                            }/>
                        {move || if rueckfrage.get() {
                            view! {
                                <span class="als-punkt-rueckfrage">{t!(format!("Punkt {} gibt es schon.", name.get()), format!("Point {} already exists.", name.get()))}</span>
                                <button type="button" data-als-punkt="ueberschreiben" on:click=move |_| speichere(true)>{t!("überschreiben", "overwrite")}</button>
                            }.into_any()
                        } else {
                            view! { <button type="button" data-als-punkt=t!("speichern", "save") on:click=move |_| speichere(false)>{t!("speichern", "save")}</button> }.into_any()
                        }}
                        <button type="button" title=t!("abbrechen (Esc)", "cancel (Esc)") on:click=move |_| offen.set(false)>"×"</button>
                    </span>
                }.into_any()
            } else {
                view! {
                    <button type="button" class="kopf-hinweis leise" data-als-punkt="oeffnen"
                        title=t!("Die bekannten und die gelösten Werte samt Wahlen als Punkt im Modell speichern", "Save the known and solved values with picks as a point in the model")
                        disabled=move || st.antwort.with(Option::is_none)
                        on:click=oeffne>{t!("als Punkt speichern", "save as point")}</button>
                }.into_any()
            }}
        </span>
    }
    .into_any()
}
