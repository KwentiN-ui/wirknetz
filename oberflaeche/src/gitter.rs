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
        text.replace('.', ",")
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
        teile.push("Außerhalb des Bereichs der Größe".to_owned());
    }
    if let Some(w) = modellwert {
        teile.push(format!(
            "Widerspricht dem Modell: Aus den Eingängen des Punkts folgt {}",
            anzeige(&crate::format::zahl(w))
        ));
    } else if folge {
        teile.push("Folgt sonst aus dem Modell (taugt als Startwert)".to_owned());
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
                <label class="schalter" title="Nur Zeilen, in denen sich die Punkte unterscheiden">
                    <input type="checkbox" data-gitter-unterschiede prop:checked=move || nur_unterschiede.get() on:change=move |ev| nur_unterschiede.set(event_target_checked(&ev))/>
                    " nur Unterschiede"
                </label>
                {bearbeiten.map(|b| view! {
                    <button type="button" data-gitter-knopf="punkt-neu" title="Einen neuen, leeren Punkt anlegen" on:click=move |_| {
                        b.fuehre_in(datei.get_untracked(), Befehl::PunktAnlegen { name: String::new(), werte: Vec::new(), wahlen: Vec::new(), ersetzen: false }, "Punkt angelegt (Strg+Z holt es zurück)");
                    }>"+ Punkt"</button>
                    <button type="button" title="Rückgängig (Strg+Z)" disabled=move || !b.kann_zurueck() on:click=move |_| b.rueckgaengig()>"↶"</button>
                    <button type="button" title="Wiederholen (Strg+Umschalt+Z)" disabled=move || !b.kann_vor() on:click=move |_| b.wiederholen()>"↷"</button>
                    <span class="werkzeug-stand" class:sichtbar=move || b.laeuft.get()>"speichert …"</span>
                })}
            </div>
            {bearbeiten.map(|b| view! {
                {move || b.nachricht.get().map(|n| view! {
                    <p class="gitter-nachricht" class:fehler=n.fehler role="status">
                        <span>{n.text}</span>
                        <button type="button" title="schließen" on:click=move |_| b.nachricht.set(None)>"×"</button>
                    </p>
                })}
            })}
            {move || match geladen.get() {
                None => view! { <p class="rest">"Lade die Punkte …"</p> }.into_any(),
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
                    "Punkt kopiert (Strg+Z holt es zurück)",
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
                                                b.fuehre_in(datei.get_untracked(), Befehl::Umbenennen { element: format!("punkt:{alt}"), neu }, "Punkt umbenannt (Strg+Z holt es zurück)");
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
                        view! { <span class="gitter-punktname" title="Doppelklick benennt um" on:dblclick=move |_| umbenennen.set(Some(n.clone()))>{n1.clone()}</span> }.into_any()
                    }}
                    <span class="gitter-punktknoepfe">
                        <button type="button" data-gitter-knopf="start" title="Diesen Punkt als Start der Frage nehmen: seine Eingänge werden bekannt (wie „Punkt übernehmen“)" on:click=move |_| {
                            // Über die Adresse: Aus Bauen entsteht die Werkbank neu.
                            let mut q = abfrage.get_untracked();
                            q.remove("ansicht");
                            q.remove("element");
                            q.insert(UEBERNEHMEN_SCHLUESSEL, n3.clone());
                            let ziel = werkbank_adresse(&datei.get_untracked(), &q, Vorwahl::Fragen);
                            navigate.with_value(|nav| nav(&ziel, NavigateOptions::default()));
                        }>"als Start"</button>
                        <button type="button" data-gitter-knopf="kopieren" title="Kopie dieses Punkts anlegen" on:click=kopiere>"kopieren"</button>
                        <button type="button" data-gitter-knopf="umbenennen" title="umbenennen" on:click=move |_| umbenennen.set(Some(n4.clone()))>"umbenennen"</button>
                        <button type="button" data-gitter-knopf="code" title=format!("Im Code zeigen (Zeile {zeile_im_text})") on:click=move |_| gehe(vec![("ansicht", Some("code".to_owned())), ("zeile", Some(zeile_im_text.to_string()))])>"Code"</button>
                        <button type="button" class="entfernen" data-gitter-knopf="entfernen" title="Punkt entfernen (Strg+Z holt ihn zurück)" on:click=move |_| {
                            if let Some(b) = bearbeiten {
                                b.fuehre_in(datei.get_untracked(), Befehl::Entfernen(vec![format!("punkt:{n5}")]), "Punkt entfernt (Strg+Z holt ihn zurück)");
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
                "Oberste Ebene".to_owned()
            } else {
                format!("Teil {}", z.gruppe)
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
                    format!(
                        "Bereich {} bis {}",
                        crate::format::zahl(b.unten),
                        crate::format::zahl(b.oben)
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
                    <span class="gitter-beschreibung">"Auswahl "</span>
                    <code class="gitter-zeichen">{kurz}</code>
                }
                .into_any()
            }
        };
        let zeile_folgt = z.zellen.iter().flatten().any(|c| c.folge);
        let zeile_nur_folge = zeile_folgt && z.zellen.iter().flatten().all(|c| c.folge);
        let zellen = (0..n)
            .map(|i| {
                let zelle = z.zellen.get(i).cloned().flatten();
                let punkt = punkte.get(i).map(|p| p.name.to_string()).unwrap_or_default();
                let schluessel = format!("{}|{i}", z.art.name());
                let s_fokus = schluessel.clone();
                let titel_code = zelle.as_ref().map(|c| format!("Zeile {}, Spalte {}; Doppelklick zeigt den Code", c.zeile, c.spalte));
                let sprung = zelle.as_ref().map(|c| c.zeile);
                let ausserhalb = zelle.as_ref().is_some_and(|c| c.ausserhalb);
                let folge = zelle.as_ref().is_some_and(|c| c.folge);
                let modellwert = zelle.as_ref().and_then(|c| c.modellwert);
                // Leere Zelle einer Zeile, die in einem anderen Punkt Folge ist: beim
                // Eintragen sagen, dass der Wert sonst aus dem Modell folgt.
                let folge_sonst = zelle.is_none() && zeile_folgt;
                let fuehre = move |befehl: Befehl, text: &str| {
                    if let Some(b) = bearbeiten {
                        b.fuehre_in(datei.get_untracked(), befehl, text);
                    }
                };
                let feld = match &z.art {
                    Gitterart::Groesse(g) => {
                        let alt = zelle.as_ref().map(|c| anzeige(&c.text)).unwrap_or_default();
                        let groesse = g.name.to_string();
                        let alt2 = alt.clone();
                        view! {
                            <input type="text" class="gitter-wert" class:ausserhalb=ausserhalb class:folge=folge class:widerspricht=modellwert.is_some() data-zelle=schluessel.clone() data-spalte=i
                                title=zellentitel(ausserhalb, folge || folge_sonst, modellwert, titel_code.as_deref())
                                prop:value=alt.clone()
                                on:focus=move |_| fokus.0.set_value(Some(s_fokus.clone()))
                                on:change=move |ev| {
                                    let neu = event_target_value(&ev).trim().to_owned();
                                    if neu == alt2 {
                                        return;
                                    }
                                    let s = if neu.is_empty() {
                                        Punktsetzung::OhneWert { groesse: groesse.clone() }
                                    } else {
                                        Punktsetzung::Wert { groesse: groesse.clone(), wert: neu }
                                    };
                                    fuehre(Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![s] }, "Wert gesetzt (Strg+Z holt ihn zurück)");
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
                                    fuehre(Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![s] }, "Wahl gesetzt (Strg+Z holt sie zurück)");
                                }>
                                <option value="" selected=alt.is_empty()>"—"</option>
                                {optionen}
                            </select>
                        }
                        .into_any()
                    }
                };
                let modell_text = modellwert.map(|w| view! {
                    <span class="gitter-modellwert" data-modellwert title="Der Punkt ist hier überbestimmt: Aus seinen Eingängen ergibt das Modell diesen Wert. Der Punkt bleibt, wie er ist.">
                        {format!("Modell: {}", anzeige(&crate::format::zahl(w)))}
                    </span>
                });
                view! { <td class="gitter-zelle" class:leer=zelle.is_none() class:folge=folge>{feld}{modell_text}</td> }
            })
            .collect_view();
        let wv = wahlwert.clone();
        koerper.push(
            view! {
                <tr class="gitter-zeile" class:verborgen=move || !sichtbar.get() class:gewaehlt=move || gewaehlt.get() class:folgt=zeile_nur_folge data-gitter-zeile=z.art.name().to_owned()>
                    <th class="gitter-groesse" title="Klick wählt die Größe in Ebene und Code" on:click=move |_| gehe(vec![(ELEMENT, Some(wv.clone()))])>{kopfzelle}</th>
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
                                            b.fuehre_in(datei.get_untracked(), Befehl::PunktWerte { punkt: punkt.clone(), aenderungen: vec![Punktsetzung::Wert { groesse: groesse.clone(), wert: neu }] }, "Wert gesetzt (Strg+Z holt ihn zurück)");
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
                {format!("{} weitere Größen und Auswahlen nennt noch kein Punkt. ", gitter.weitere)}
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
        view! { <p class="rest" data-gitter-leer>"Das Modell hat noch keinen Punkt. „+ Punkt“ legt einen an, oder in einer Frage „als Punkt speichern“."</p> }
    });
    let hinweis_stand = crate::antwort::letzter_guter_stand(&gitter.rechenstand);
    let kataloge = gitter
        .kataloge
        .iter()
        .cloned()
        .map(|katalog| {
            let erster_punkt = gitter.punkte.first().map(|p| p.name.to_string());
            view! { <Katalogtabelle katalog datei erster_punkt/> }
        })
        .collect_view();
    view! {
        <div class="gitter-inhalt" data-gitter-inhalt>
        {hinweis_stand}
        {leer}
        <div class="gitter-rahmen">
            <table class="gitter-tabelle">
                <thead><tr><th class="gitter-ecke">"Größe"</th>{kopf}</tr></thead>
                <tbody>{koerper}{weitere_zeilen}</tbody>
            </table>
        </div>
        {hinweis_weitere}
        {kataloge}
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
fn katalog_zu(schluessel: &str) -> bool {
    speicher().is_some_and(|s| s.get_item(schluessel).ok().flatten().is_some())
}

fn merke_katalog_zu(schluessel: &str, zu: bool) {
    if let Some(s) = speicher() {
        let _ = if zu {
            s.set_item(schluessel, "1")
        } else {
            s.remove_item(schluessel)
        };
    }
}

/// Ein Katalog als Tabelle (Teil D): nur lesen; eine Zeile lässt sich für die Frage wählen.
#[component]
fn Katalogtabelle(
    katalog: protokoll::Gitterkatalog,
    datei: Memo<DateiPfad>,
    /// Der erste Punkt: Aus Bauen in eine leere Frage nimmt die Wahl seine Eingänge mit.
    erster_punkt: Option<String>,
) -> impl IntoView {
    let abfrage = use_query_map();
    let navigate = StoredValue::new(use_navigate());
    let frage_neu = use_context::<crate::gespeichert::FrageNeu>();
    let vorwahl = use_context::<crate::werkbank::Vorwahlstand>();
    let name = katalog.auswahl.name.to_string();
    let Some(tabelle) = katalog.auswahl.katalog else {
        return ().into_any();
    };
    // P5: Steht in Fragen eine Frage, rechnet die Tabelle sie je Zeile (nur aufgeklappt);
    // bis die neuen Zahlen da sind, stehen die alten grau.
    let ergebnis = Zeilenergebnis(RwSignal::new(None));
    let ergebnis_rechnet = RwSignal::new(false);
    let ergebnis_offen = RwSignal::new(true);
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
                let _ = ergebnis.0.try_set(match antwort {
                    Ok(Ok(a)) => Some(a),
                    _ => None,
                });
                let _ = ergebnis_rechnet.try_set(false);
            });
        });
    }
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
    let kopf = katalog
        .spalten
        .iter()
        .zip(&tabelle.spalten)
        .map(|(info, g)| {
            let (beschreibung, einheit) = info.as_ref().map_or((String::new(), String::new()), |i| {
                (i.beschreibung.clone(), crate::format::einheit_schoen(&i.einheit))
            });
            view! {
                <th class="gitter-katalog-spalte">
                    <span class="gitter-beschreibung">{beschreibung}</span>
                    " "<code>{g.to_string()}</code>
                    {(!einheit.is_empty()).then(|| view! { <span class="gitter-einheit">{format!(" [{einheit}]")}</span> })}
                </th>
            }
        })
        .collect_view();
    // Je Spalte einheitlich geschrieben.
    let zeilen = tabelle.zeilen.eintraege().to_vec();
    let spalten_text: Vec<Vec<String>> = (0..tabelle.spalten.len())
        .map(|j| {
            let werte: Vec<(f64, Option<f64>)> = zeilen
                .iter()
                .map(|z| (z.werte.get(j).copied().unwrap_or(f64::NAN), None))
                .collect();
            crate::format::spalte(&werte)
        })
        .collect();
    let koerper = zeilen
        .iter()
        .enumerate()
        .map(|(i, z)| {
            let zeile = z.name.to_string();
            let werte = spalten_text
                .iter()
                .map(|s| view! { <td class="gitter-katalog-wert">{s.get(i).map(|t| anzeige(&ohne_nullen(t))).unwrap_or_default()}</td> })
                .collect_view();
            let (n1, z1, z2) = (name.clone(), zeile.clone(), zeile.clone());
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
                <tr data-katalog-zeile=zeile.clone() class:gewaehlt=move || gewaehlt.get().as_deref() == Some(z2.as_str())>
                    <th class="gitter-katalog-name"><code>{zeile.clone()}</code></th>
                    {werte}
                    {ergebniszellen(ergebnis.0, zeile.clone())}
                    <td>
                        <button type="button" class="leise" data-katalog-wahl=zeile.clone()
                            title="Diese Zeile in der Frage wählen" on:click=waehle>
                            {move || if vorwahl.is_some_and(|v| v.0.get() == Vorwahl::Fragen) { "für die Frage" } else { "in Fragen wählen" }}
                        </button>
                    </td>
                </tr>
            }
        })
        .collect_view();
    let anzahl = tabelle.zeilen.eintraege().len();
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
                    view! {
                        <th class="gitter-katalog-spalte katalog-ergebnis" title="gesucht in der Frage">
                            <span class="gitter-beschreibung">{beschreibung}</span>" "<code>{g.to_string()}</code>
                            <span class="gitter-einheit">{einheit}</span>
                        </th>
                    }
                })
                .collect_view();
            let nachweise = e
                .nachweise
                .iter()
                .map(|b| view! { <th class="gitter-katalog-spalte katalog-ergebnis" title="Nachweis: Auslastung">{format!("Nachweis {}", b.name())}</th> })
                .collect_view();
            Some(view! { {groessen}{nachweise} })
        })
    };
    view! {
        <details class="gitter-katalog" data-gitter-katalog=name.clone() prop:open=move || !zu.get() on:toggle=umgeklappt>
            <summary><h3>{format!("Katalog {name}")}<span class="rest">{format!(" · {anzahl} Zeilen, nur lesen; bearbeiten im Code")}</span>
                <span class="rest katalog-rechnet" class:sichtbar=move || rechnet.get() data-katalog-rechnet>" · rechnet die Frage je Zeile …"</span>
            </h3></summary>
            <div class="gitter-rahmen">
                <table class="gitter-tabelle" class:veraltet=move || rechnet.get()>
                    <thead><tr><th class="gitter-ecke">"Zeile"</th>{kopf}{ergebniskopf}<th></th></tr></thead>
                    <tbody>{koerper}</tbody>
                </table>
            </div>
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
                            .map(|_| view! { <td class="gitter-katalog-wert katalog-ergebnis ohne" title="nicht gerechnet (zu weit von der gewählten Zeile)"></td> })
                            .collect_view()
                            .into_any(),
                    );
                }
            };
            let werte = stand
                .werte
                .iter()
                .map(|w| view! { <td class="gitter-katalog-wert katalog-ergebnis">{anzeige(&ohne_nullen(&crate::format::zahl(*w)))}</td> })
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
                            title=if verletzt { "Nachweis verletzt" } else { "Nachweis erfüllt" }>{text}</td>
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
                .map_or_else(|| "Lösung".to_owned(), |s| s.to_string()),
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
                "Punkt überschrieben; Werte, die die Frage nicht nennt, bleiben stehen"
            } else {
                "Als Punkt gespeichert; er steht im Reiter „Punkte“"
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
                                <span class="als-punkt-rueckfrage">{format!("Punkt {} gibt es schon.", name.get())}</span>
                                <button type="button" data-als-punkt="ueberschreiben" on:click=move |_| speichere(true)>"überschreiben"</button>
                            }.into_any()
                        } else {
                            view! { <button type="button" data-als-punkt="speichern" on:click=move |_| speichere(false)>"speichern"</button> }.into_any()
                        }}
                        <button type="button" title="abbrechen (Esc)" on:click=move |_| offen.set(false)>"×"</button>
                    </span>
                }.into_any()
            } else {
                view! {
                    <button type="button" class="kopf-hinweis leise" data-als-punkt="oeffnen"
                        title="Die bekannten und die gelösten Werte samt Wahlen als Punkt im Modell speichern"
                        disabled=move || st.antwort.with(Option::is_none)
                        on:click=oeffne>"als Punkt speichern"</button>
                }.into_any()
            }}
        </span>
    }
    .into_any()
}
