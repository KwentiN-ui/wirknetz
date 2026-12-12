//! Baum der Werkbank (M18 B2): die offene Datei mit Fehlerzahl, darunter ihre Fragen,
//! Werkzeuge, Bausteine und, bei Modellen, die Teile. Kinder kommen erst beim Aufklappen vom
//! Server. Die Datei wechselt und anlegt man in der [`Dateiwahl`] der Kopfleiste (Strg+O),
//! dem einzigen Ort dafür.
//!
//! Aufgeklappt wird nur im Browser (Klick oder Effekt nach dem Hydrieren); was der Server
//! rendert, ist die Dateiliste allein.

use std::collections::HashSet;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    AnlegeAnfrage, BausteinEintrag, DateiEintrag, DateiPfad, Dateiart, Dateiuebersicht,
    TeilEintrag, TeilPfad, UebersichtAnfrage,
};

use crate::api;
use crate::teile::{Meldung, MeldungArt};
use crate::werkbank::{Werkstand, adresser};

/// Welche Einträge aufgeklappt sind (`datei` oder `datei|teilpfad`); übersteht das
/// Neuzeichnen des Baums bei einem neuen Stand.
#[derive(Debug, Clone, Copy)]
struct Auf(RwSignal<HashSet<String>>);

impl Auf {
    fn ist(self, schluessel: &str) -> bool {
        self.0.with_untracked(|a| a.contains(schluessel))
    }

    fn setze(self, schluessel: &str, auf: bool) {
        self.0.update_untracked(|a| {
            if auf {
                a.insert(schluessel.to_owned());
            } else {
                a.remove(schluessel);
            }
        });
    }
}

/// Inhalt eines aufgeklappten Eintrags.
#[derive(Debug, Clone)]
enum Kinder {
    Laedt,
    Da(Dateiuebersicht),
    Fehler(String),
}

fn hole(datei: DateiPfad, unter: Option<TeilPfad>, ziel: RwSignal<Option<Kinder>>) {
    ziel.set(Some(Kinder::Laedt));
    leptos::task::spawn_local(async move {
        let kinder = match api::uebersicht_holen(UebersichtAnfrage { datei, unter }).await {
            Ok(Ok(u)) => Kinder::Da(u),
            Ok(Err(f)) => Kinder::Fehler(f.to_string()),
            Err(f) => Kinder::Fehler(f.to_string()),
        };
        let _ = ziel.try_set(Some(kinder));
    });
}

/// Schlüssel der Adresse, die ein Sprung im Baum behält: die Ansicht. Die Vorwahl behält
/// die Adresse selbst ([`adresser`]).
const BLEIBEN: [&str; 1] = ["ansicht"];

fn adresse(
    hin: &impl Fn(&DateiPfad, &ParamsMap) -> String,
    datei: &DateiPfad,
    schluessel: &[(&str, &str)],
    jetzt: &ParamsMap,
) -> String {
    let mut q = ParamsMap::new();
    for k in BLEIBEN {
        if let Some(v) = jetzt.get_str(k) {
            q.insert(k.to_owned(), v.to_owned());
        }
    }
    for (k, v) in schluessel {
        // Leer: der Schlüssel fällt weg (etwa die Ansicht: dann das Bild).
        if v.is_empty() {
            q.remove(k);
        } else {
            q.insert((*k).to_owned(), (*v).to_owned());
        }
    }
    hin(datei, &q)
}

fn fehlerzahl(e: &DateiEintrag) -> Option<String> {
    match (&e.art, e.eigene_fehler, e.folgefehler) {
        (Dateiart::Unlesbar { .. }, _, _) => Some(t!("unlesbar", "unreadable").to_owned()),
        (_, 0, 0) => None,
        (_, eigen, 0) => Some(t!(format!("{eigen} Fehler"), format!("{eigen} errors"))),
        (_, 0, folge) => Some(t!(
            format!("{folge} Folgefehler"),
            format!("{folge} follow-on errors")
        )),
        (_, eigen, folge) => Some(t!(
            format!("{eigen} Fehler, {folge} Folgefehler"),
            format!("{eigen} errors, {folge} follow-on errors")
        )),
    }
}

/// Der Baum der offenen Datei `datei`: ihre Fragen, Werkzeuge, Bausteine und Teile. Andere
/// Dateien öffnet die [`Dateiwahl`] in der Kopfleiste.
#[component]
pub fn Baum(datei: Memo<DateiPfad>) -> impl IntoView {
    let werkstand = use_context::<Werkstand>();
    provide_context(Auf(RwSignal::new(HashSet::new())));
    let liste = Resource::new(
        move || werkstand.map(|w| w.stand.get()),
        |_| api::dateien_holen(),
    );
    view! {
        <Transition fallback=|| view! { <p class="rest">{t!("Lade …", "Loading …")}</p> }>
            {move || Suspend::new(async move {
                match liste.await {
                    Err(f) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Ok(l) => {
                        let dateien = l.dateien;
                        view! {
                            <ul class="baum" role="tree">
                                {move || {
                                    match datei.with(|d| dateien.iter().find(|e| &e.pfad == d).cloned()) {
                                        Some(e) => view! { <Dateiknoten eintrag=e offen=datei/> }.into_any(),
                                        // Gerade angelegt, die Liste kommt noch.
                                        None => view! { <li class="baum-datei offen"><span class="baum-zeile">{datei.get().to_string()}</span><p class="rest">{t!("Lade …", "Loading …")}</p></li> }.into_any(),
                                    }
                                }}
                            </ul>
                        }
                        .into_any()
                    }
                }
            })}
        </Transition>
    }
}

#[component]
fn Dateiknoten(eintrag: DateiEintrag, offen: Memo<DateiPfad>) -> impl IntoView {
    let pfad = eintrag.pfad.clone();
    let kinder = RwSignal::new(None::<Kinder>);
    let auf = use_context::<Auf>();
    let schluessel = pfad.to_string();
    let lesbar = !matches!(eintrag.art, Dateiart::Unlesbar { .. });
    let ist_offen = {
        let pfad = pfad.clone();
        move || offen.with(|o| o == &pfad)
    };
    // Die offene Datei ist aufgeklappt, nach dem Hydrieren.
    {
        let pfad = pfad.clone();
        let ist_offen = ist_offen.clone();
        let schluessel = schluessel.clone();
        Effect::new(move |_| {
            let gemerkt = auf.is_some_and(|a| a.ist(&schluessel));
            if lesbar && (ist_offen() || gemerkt) && kinder.get_untracked().is_none() {
                hole(pfad.clone(), None, kinder);
            }
        });
    }
    let umschalten = {
        let pfad = pfad.clone();
        move |_| {
            let zu = kinder.get_untracked().is_some();
            if let Some(a) = auf {
                a.setze(&schluessel, !zu);
            }
            if zu {
                kinder.set(None);
            } else {
                hole(pfad.clone(), None, kinder);
            }
        }
    };
    let art = match eintrag.art {
        Dateiart::Modell => t!("Modell", "Model"),
        Dateiart::Bibliothek => t!("Bibliothek", "Library"),
        Dateiart::Unlesbar { .. } => t!("unlesbar", "unreadable"),
    };
    let href = {
        let pfad = pfad.clone();
        let abfrage = use_query_map();
        let hin = adresser();
        move || abfrage.with(|q| adresse(&hin, &pfad, &[], q))
    };
    let fehler = fehlerzahl(&eintrag);
    let schlecht = eintrag.eigene_fehler > 0 || !lesbar;
    let unter = {
        let pfad = pfad.clone();
        move || {
            kinder.get().map(|k| match k {
                Kinder::Laedt => {
                    view! { <p class="rest">{t!("Lade …", "Loading …")}</p> }.into_any()
                }
                Kinder::Fehler(f) => view! { <p class="rest">{f}</p> }.into_any(),
                Kinder::Da(u) => view! { <Inhalt datei=pfad.clone() uebersicht=u/> }.into_any(),
            })
        }
    };
    view! {
        <li class="baum-datei" role="treeitem" data-datei=pfad.to_string() class:offen=ist_offen>
            <span class="baum-zeile">
                {lesbar.then(|| view! {
                    <button type="button" class="aufklappen" aria-label=t!("aufklappen", "expand") on:click=umschalten>
                        {move || if kinder.get().is_some() { "▾" } else { "▸" }}
                    </button>
                })}
                <a href=href title=art>{pfad.to_string()}</a>
                {fehler.map(|f| view! { <span class="fehlerzahl" class:schlecht=schlecht>{f}</span> })}
            </span>
            {unter}
        </li>
    }
}

/// Bausteine und Teile einer Datei oder die Kinder eines Teils.
#[component]
fn Inhalt(datei: DateiPfad, uebersicht: Dateiuebersicht) -> impl IntoView {
    let bausteine = uebersicht
        .bausteine
        .into_iter()
        .map(|b| view! { <Bausteinknoten datei=datei.clone() baustein=b/> })
        .collect_view();
    let teile = uebersicht
        .teile
        .into_iter()
        .map(|t| view! { <Teilknoten datei=datei.clone() teil=t/> })
        .collect_view();
    let fragen = uebersicht
        .fragen
        .into_iter()
        .map(|f| view! { <crate::gespeichert::Frageknoten datei=datei.clone() frage=f/> })
        .collect_view();
    let werkzeuge = uebersicht
        .werkzeuge
        .into_iter()
        .map(|w| view! { <Werkzeugknoten datei=datei.clone() werkzeug=w/> })
        .collect_view();
    view! { <ul role="group">{fragen}{werkzeuge}{bausteine}{teile}</ul> }
}

/// Ein Werkzeug der Datei (Skizze …): öffnet es in der Mitte.
#[component]
fn Werkzeugknoten(datei: DateiPfad, werkzeug: protokoll::WerkzeugEintrag) -> impl IntoView {
    let e = crate::werkzeugrahmen::eintrag(werkzeug.art);
    let href = {
        let abfrage = use_query_map();
        let vorwahl = use_context::<crate::werkbank::Vorwahlstand>();
        let name = werkzeug.name.clone();
        move || {
            abfrage.with(|q| crate::werkzeugrahmen::adresse_mit(vorwahl, &datei, q, Some(&name)))
        }
    };
    view! {
        <li class="baum-werkzeug" role="treeitem" data-werkzeug=werkzeug.name.clone()>
            <span class="baum-zeile">
                <span class="art">{format!("{} {} ", e.symbol, (e.name)())}</span>
                <a href=href>{werkzeug.name.clone()}</a>
                {werkzeug.beschreibung.map(|b| view! { <span class="rest">{format!(" · {b}")}</span> })}
            </span>
        </li>
    }
}

#[component]
fn Bausteinknoten(datei: DateiPfad, baustein: BausteinEintrag) -> impl IntoView {
    let href = {
        let abfrage = use_query_map();
        let name = baustein.name.clone();
        let hin = adresser();
        move || abfrage.with(|q| adresse(&hin, &datei, &[("ebene", name.als_str())], q))
    };
    let verwendungen = match baustein.verwendungen {
        0 => t!("keine Verwendung", "no use").to_owned(),
        1 => t!("1 Verwendung", "1 use").to_owned(),
        n => t!(format!("{n} Verwendungen"), format!("{n} uses")),
    };
    view! {
        <li class="baum-baustein" role="treeitem" data-baustein=baustein.name.to_string()>
            <span class="baum-zeile">
                <span class="art">{t!("Baustein ", "Component ")}</span>
                <a href=href>{baustein.name.to_string()}</a>
                <span class="rest">{format!(" · {verwendungen}")}</span>
            </span>
        </li>
    }
}

#[component]
fn Teilknoten(datei: DateiPfad, teil: TeilEintrag) -> impl IntoView {
    let kinder = RwSignal::new(None::<Kinder>);
    let auf = use_context::<Auf>();
    let schluessel = format!("{datei}|{}", teil.pfad);
    let href = {
        let abfrage = use_query_map();
        let hin = adresser();
        let datei = datei.clone();
        let (baustein, pfad) = (teil.baustein.clone(), teil.pfad.clone());
        move || {
            abfrage.with(|q| {
                adresse(
                    &hin,
                    &datei,
                    &[("ebene", baustein.als_str()), ("ort", pfad.als_str())],
                    q,
                )
            })
        }
    };
    if auf.is_some_and(|a| a.ist(&schluessel)) {
        hole(datei.clone(), Some(teil.pfad.clone()), kinder);
    }
    let umschalten = {
        let datei = datei.clone();
        let pfad = teil.pfad.clone();
        move |_| {
            let zu = kinder.get_untracked().is_some();
            if let Some(a) = auf {
                a.setze(&schluessel, !zu);
            }
            if zu {
                kinder.set(None);
            } else {
                hole(datei.clone(), Some(pfad.clone()), kinder);
            }
        }
    };
    let unter = {
        let datei = datei.clone();
        move || {
            kinder.get().map(|k| match k {
                Kinder::Laedt => view! { <p class="rest">{t!("Lade …", "Loading …")}</p> }.into_any(),
                Kinder::Fehler(f) => view! { <p class="rest">{f}</p> }.into_any(),
                Kinder::Da(u) => view! {
                    <ul role="group">
                        {u.teile.into_iter().map(|t| view! { <Teilknoten datei=datei.clone() teil=t/> }).collect_view()}
                    </ul>
                }
                .into_any(),
            })
        }
    };
    view! {
        <li class="baum-teil" role="treeitem" data-teil=teil.pfad.to_string()>
            <span class="baum-zeile">
                {(teil.kinder > 0).then(|| view! {
                    <button type="button" class="aufklappen" aria-label=t!("aufklappen", "expand") on:click=umschalten>
                        {move || if kinder.get().is_some() { "▾" } else { "▸" }}
                    </button>
                })}
                <a href=href>{teil.name.to_string()}</a>
                <span class="rest">{format!(": {}", teil.baustein)}</span>
            </span>
            {unter}
        </li>
    }
}

/// "Neue Datei": Name eingeben, anlegen, im Code öffnen.
#[component]
pub(crate) fn NeueDatei(
    /// Aufschrift des Knopfs; ohne „Neue Datei“.
    #[prop(optional)]
    knopf: Option<&'static str>,
    /// Vorschlag im Namensfeld.
    #[prop(default = "ordner/name.wn")]
    platzhalter: &'static str,
) -> impl IntoView {
    let knopf = knopf.unwrap_or_else(|| t!("Neue Datei", "New file"));
    let offen = RwSignal::new(false);
    let feld = NodeRef::<leptos::html::Input>::new();
    // Nach dem Aufklappen gleich tippen können.
    Effect::new(move |_| {
        if offen.get()
            && let Some(f) = feld.get()
        {
            let _ = f.focus();
        }
    });
    let name = RwSignal::new(String::new());
    let fehler = RwSignal::new(None::<String>);
    let werkstand = use_context::<Werkstand>();
    let navigate = use_navigate();
    let abfrage = use_query_map();
    let anlegen = move || {
        let mut pfad = name.get_untracked().trim().to_owned();
        if !pfad.is_empty() && !pfad.ends_with(protokoll::ENDUNG) {
            pfad.push_str(protokoll::ENDUNG);
        }
        let navigate = navigate.clone();
        leptos::task::spawn_local(async move {
            match api::datei_anlegen(AnlegeAnfrage { pfad }).await {
                Ok(Ok(a)) => {
                    fehler.set(None);
                    offen.set(false);
                    name.set(String::new());
                    if let Some(w) = werkstand {
                        w.gesehen(a.stand);
                    }
                    navigate(
                        &adresse(
                            &crate::werkbank::datei_adresse,
                            &a.pfad,
                            // Das Bild der leeren Ebene: Von dort lässt sich alles anlegen,
                            // „Im Code beginnen“ steht daneben.
                            &[("ansicht", "")],
                            &abfrage.get_untracked(),
                        ),
                        NavigateOptions::default(),
                    );
                }
                Ok(Err(f)) => fehler.set(Some(f.to_string())),
                Err(f) => fehler.set(Some(f.to_string())),
            }
        });
    };
    let anlegen_klick = {
        let anlegen = anlegen.clone();
        move |_| anlegen()
    };
    view! {
        <div class="neue-datei">
            <Show
                when=move || offen.get()
                fallback=move || view! {
                    <button type="button" class="neue-datei-knopf" on:click=move |_| offen.set(true)>{knopf}</button>
                }
            >
                <input
                    type="text"
                    class="neue-datei-name"
                    node_ref=feld
                    placeholder=platzhalter
                    prop:value=move || name.get()
                    on:input=move |ev| name.set(event_target_value(&ev))
                    on:keydown={
                        let anlegen = anlegen.clone();
                        move |ev: leptos::ev::KeyboardEvent| {
                            if ev.key() == "Enter" {
                                anlegen();
                            } else if ev.key() == "Escape" {
                                offen.set(false);
                            }
                        }
                    }
                />
                <button type="button" class="anlegen primaer" on:click=anlegen_klick.clone()>{t!("anlegen", "create")}</button>
            </Show>
            {move || fehler.get().map(|f| view! { <Meldung art=MeldungArt::Fehler text=f/> })}
        </div>
    }
}

/// Eine Zeile der Dateiwahl: Pfad, Art, Fehlerzahl.
fn dateiwahl_zeile(
    e: &DateiEintrag,
    href: String,
    ist_offen: bool,
    i: usize,
    markiert: RwSignal<usize>,
    offen: RwSignal<bool>,
) -> impl IntoView + use<> {
    let art = match e.art {
        Dateiart::Modell => t!("Modell", "Model"),
        Dateiart::Bibliothek => t!("Bibliothek", "Library"),
        Dateiart::Unlesbar { .. } => t!("unlesbar", "unreadable"),
    };
    let schlecht = e.eigene_fehler > 0 || matches!(e.art, Dateiart::Unlesbar { .. });
    let fehler = fehlerzahl(e);
    view! {
        <li class="dateiwahl-zeile" class:offen=ist_offen class:markiert=move || markiert.get() == i data-datei=e.pfad.to_string()
            on:mouseenter=move |_| if markiert.get_untracked() != i { markiert.set(i); }>
            <a href=href on:click=move |_| offen.set(false)>
                <span class="dateiwahl-name">{e.pfad.to_string()}</span>
                <span class="dateiwahl-art">{art}</span>
                {fehler.map(|f| view! { <span class="fehlerzahl" class:schlecht=schlecht>{f}</span> })}
            </a>
        </li>
    }
}

/// Höchstens so viele Dateien zeigt die Dateiwahl auf einmal; mehr findet das Filterfeld.
const DATEIWAHL_HOECHSTENS: usize = 100;

/// Die Dateiwahl in der Kopfleiste: der einzige Ort, an dem man die Datei wechselt. Der Knopf
/// trägt den Namen der offenen Datei; Klick oder Strg+O öffnet die Liste des Modellordners
/// mit Filter, Fehlerzahl und „Neue Datei“. Pfeiltasten und Eingabe wählen, Esc schließt.
/// Der Wechsel behält Vorwahl und Ansicht.
#[expect(
    clippy::too_many_lines,
    reason = "Knopf, Liste, Tasten und Fuß einer Auswahl, zusammen lesbar"
)]
#[component]
pub(crate) fn Dateiwahl(datei: Memo<DateiPfad>) -> impl IntoView {
    let offen = RwSignal::new(false);
    let filter = RwSignal::new(String::new());
    let markiert = RwSignal::new(0_usize);
    let liste = RwSignal::new(None::<Result<Vec<DateiEintrag>, String>>);
    let feld = NodeRef::<leptos::html::Input>::new();
    let abfrage = use_query_map();
    let hin = adresser();
    let navigate = use_navigate();
    let knopf = NodeRef::<leptos::html::Button>::new();
    // Nummer der letzten Anfrage: eine ältere Antwort überschreibt keine neuere.
    let nr = StoredValue::new(0_u64);
    // Schließen und den Fokus zurück auf den Knopf (etwa nach Esc aus dem Editor).
    let schliessen = move || {
        offen.set(false);
        if let Some(k) = knopf.get_untracked() {
            let _ = k.focus();
        }
    };
    // Bei jedem Öffnen die Liste frisch holen (Fehlerzahlen ändern sich beim Bauen).
    Effect::new(move |_| {
        if offen.get() {
            filter.set(String::new());
            markiert.set(0);
            liste.set(None);
            nr.update_value(|n| *n += 1);
            let meine = nr.get_value();
            leptos::task::spawn_local(async move {
                let l = match api::dateien_holen().await {
                    Ok(l) => Ok(l.dateien),
                    Err(f) => Err(f.to_string()),
                };
                if nr.try_get_value() == Some(meine) {
                    let _ = liste.try_set(Some(l));
                }
            });
            request_animation_frame(move || {
                if let Some(f) = feld.get_untracked() {
                    let _ = f.focus();
                }
            });
        }
    });
    // Eine andere Datei ist offen (auch nach „Neue Datei“): Liste zu.
    Effect::new(move |alt: Option<DateiPfad>| {
        let jetzt = datei.get();
        if alt.is_some_and(|a| a != jetzt) {
            offen.set(false);
        }
        jetzt
    });
    // Die markierte Zeile bleibt sichtbar (Pfeiltasten in langen Listen).
    Effect::new(move |_| {
        markiert.track();
        if !offen.get() {
            return;
        }
        request_animation_frame(move || {
            use web_sys::wasm_bindgen::JsCast as _;
            let doc = document();
            let liste_el = doc.query_selector(".dateiwahl-liste").ok().flatten();
            let zeile = doc
                .query_selector(".dateiwahl-zeile.markiert")
                .ok()
                .flatten()
                .and_then(|z| z.dyn_into::<web_sys::HtmlElement>().ok());
            if let (Some(l), Some(z)) = (liste_el, zeile) {
                let (oben, hoehe) = (z.offset_top(), z.offset_height());
                if oben < l.scroll_top() {
                    l.set_scroll_top(oben);
                } else if oben + hoehe > l.scroll_top() + l.client_height() {
                    l.set_scroll_top(oben + hoehe - l.client_height());
                }
            }
        });
    });
    // Strg+O öffnet und schließt, überall in der Werkbank; Esc schließt. Was der Editor
    // schon selbst behandelt (Strg+O am Mac), bleibt beim Editor.
    Effect::new(move |_| {
        let h = window_event_listener(leptos::ev::keydown, move |ev| {
            if ev.default_prevented() {
                return;
            }
            if (ev.ctrl_key() || ev.meta_key())
                && !ev.shift_key()
                && !ev.alt_key()
                && ev.key().eq_ignore_ascii_case("o")
            {
                ev.prevent_default();
                if offen.get_untracked() {
                    schliessen();
                } else {
                    offen.set(true);
                }
            } else if ev.key() == "Escape" && offen.get_untracked() {
                ev.prevent_default();
                schliessen();
            }
        });
        on_cleanup(move || h.remove());
    });
    let treffer = Memo::new(move |_| {
        let f = filter.get().to_lowercase();
        liste.with(|l| match l {
            Some(Ok(d)) => d
                .iter()
                .filter(|e| f.is_empty() || e.pfad.to_string().to_lowercase().contains(&f))
                .cloned()
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
    });
    let ziel = {
        let hin = hin.clone();
        move |pfad: &DateiPfad| abfrage.with_untracked(|q| adresse(&hin, pfad, &[], q))
    };
    let taste = {
        let ziel = ziel.clone();
        move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
            "ArrowDown" => {
                ev.prevent_default();
                let n = treffer.with_untracked(Vec::len).min(DATEIWAHL_HOECHSTENS);
                markiert.update(|m| *m = (*m + 1).min(n.saturating_sub(1)));
            }
            "ArrowUp" => {
                ev.prevent_default();
                markiert.update(|m| *m = m.saturating_sub(1));
            }
            "Enter" if !ev.is_composing() => {
                ev.prevent_default();
                let wahl = treffer
                    .with_untracked(|t| t.get(markiert.get_untracked()).map(|e| e.pfad.clone()));
                if let Some(p) = wahl {
                    offen.set(false);
                    navigate(&ziel(&p), NavigateOptions::default());
                }
            }
            _ => {}
        }
    };
    let zeilen = move || {
        let jetzt = datei.get();
        let alle = treffer.get();
        let gesamt = alle.len();
        let zeilen = alle
            .into_iter()
            .take(DATEIWAHL_HOECHSTENS)
            .enumerate()
            .map(|(i, e)| {
                let href = ziel(&e.pfad);
                dateiwahl_zeile(&e, href, e.pfad == jetzt, i, markiert, offen)
            })
            .collect_view();
        let rest = gesamt.saturating_sub(DATEIWAHL_HOECHSTENS);
        view! {
            {(gesamt > 0).then(|| view! { <ul class="dateiwahl-liste">{zeilen}</ul> })}
            {(rest > 0).then(|| view! { <p class="rest">{t!(format!("… und {rest} weitere: Filter eingeben"), format!("… and {rest} more: type to filter"))}</p> })}
            {(gesamt == 0 && liste.with(|l| matches!(l, Some(Ok(_))))).then(|| view! { <p class="rest">{t!("Keine Datei passt.", "No file matches.")}</p> })}
        }
    };
    view! {
        <button type="button" class="datei-name" data-dateiwahl="" node_ref=knopf class:aktiv=move || offen.get()
            aria-haspopup="dialog" aria-expanded=move || if offen.get() { "true" } else { "false" }
            title=t!("Datei wechseln oder anlegen (Strg+O)", "Switch or create a file (Ctrl+O)")
            on:click=move |_| offen.update(|o| *o = !*o)>
            <span class="datei-text">{move || datei.get().to_string()}</span>
            <span class="pfeil" aria-hidden="true">"▾"</span>
        </button>
        <Show when=move || offen.get()>
            <div class="dateiwahl-grund" on:click=move |_| schliessen()></div>
            <div class="dateiwahl" role="dialog" aria-modal="true" aria-label=t!("Datei wechseln", "Switch file")>
                <div class="dateiwahl-kopf">
                    <input type="search" class="dateiwahl-filter" node_ref=feld
                        placeholder=t!("Datei filtern …", "Filter files …")
                        aria-label=t!("Datei filtern", "Filter files")
                        prop:value=move || filter.get()
                        on:input=move |ev| { filter.set(event_target_value(&ev)); markiert.set(0); }
                        on:keydown=taste.clone()/>
                </div>
                {let zeilen = zeilen.clone(); move || match liste.get() {
                    None => view! { <p class="rest dateiwahl-laedt">{t!("Lade …", "Loading …")}</p> }.into_any(),
                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f/> }.into_any(),
                    Some(Ok(_)) => zeilen().into_any(),
                }}
                <div class="dateiwahl-fuss">
                    <NeueDatei/>
                    <a href="/" class="alle-modelle" on:click=move |_| offen.set(false)>{t!("Startseite", "Start page")}</a>
                </div>
            </div>
        </Show>
    }
}
