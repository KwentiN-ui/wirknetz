//! Finder (Strg+K): ein Suchfeld über der Werkbank, das Größen, Blöcke, Auswahlen und Teile
//! aller Ebenen, Bausteine und Dateien findet. Eingabe wählt den Treffer auf seiner Ebene
//! (die Sicht fährt hin), Umschalt+Eingabe zeigt ihn im Code. In Fragen nehmen „+ gesucht“,
//! „+ bekannt“ und „+ Nachweis“ den Treffer in die Frage auf; Größen in Bausteinen stehen je
//! Verwendung da („s1 › …“). Die Suche ist unscharf: Wörter einzeln in beliebiger
//! Reihenfolge, Umlaute und Trenner egal, kleine Tippfehler verziehen. Leer schlägt der
//! Finder in Fragen vor, was der Frage fehlt oder sich mit ihr auswerten lässt.
//!
//! Beschreibung vor Formelzeichen: Jeder Treffer nennt zuerst die Beschreibung.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::use_navigate;
use leptos_router::params::ParamsMap;
use protokoll::{DateiPfad, Ebenenelement, FindAnfrage, Fund, GroesseInfo, PFAD_TRENNER};

use crate::api;
use crate::ebenenbild::{ELEMENT, Wahl};
use crate::werkbank::{Vorwahl, Vorwahlstand};

/// Pause nach dem letzten Tastendruck, bis gesucht wird.
const TIPP_PAUSE_MS: u64 = 120;

/// Bitte des Finders an die Frage: diese Größe als gesucht aufnehmen.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FinderGesucht(pub(crate) RwSignal<Option<GroesseInfo>>);

/// Ob der Finder offen ist; andere Stellen öffnen ihn damit (etwa der Kopf ohne Frage).
#[derive(Debug, Clone, Copy)]
pub(crate) struct FinderOffen(pub(crate) RwSignal<bool>);

/// Wohin ein Treffer führt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ziel {
    /// Gewählt auf seiner Ebene.
    Ebene,
    /// Im Code, an seiner ersten Zeile.
    Code,
}

/// Titel, Zeichen und Ort eines Treffers für die Liste.
fn beschriftung(f: &Fund) -> (String, String, String, &'static str) {
    let ort_von =
        |ebene: &Option<protokoll::BausteinName>, ort: &Option<protokoll::TeilPfad>| match (
            ebene, ort,
        ) {
            (None, _) => t!("oberste Ebene", "top level").to_owned(),
            (Some(b), Some(o)) => t!(
                format!("{o} › Baustein {b}"),
                format!("{o} › component {b}")
            ),
            (Some(b), None) => t!(format!("in Baustein {b}"), format!("in component {b}")),
        };
    match f {
        Fund::Element {
            ebene,
            element,
            ort: o,
            ..
        } => {
            let ort = |e: &Option<protokoll::BausteinName>| ort_von(e, o);
            match element.as_ref() {
                Ebenenelement::Groesse(g) => {
                    let titel = if g.beschreibung.is_empty() {
                        g.name.to_string()
                    } else {
                        g.beschreibung.clone()
                    };
                    let einheit = if g.einheit.is_empty() || g.einheit == "1" {
                        String::new()
                    } else {
                        format!(" [{}]", g.einheit)
                    };
                    (
                        titel,
                        format!("{}{einheit}", g.name),
                        ort(ebene),
                        t!("Größe", "Quantity"),
                    )
                }
                Ebenenelement::Block(b) => {
                    let art = if b.form == protokoll::BlockForm::Ungleichung {
                        t!("Nachweis", "Check")
                    } else {
                        "Block"
                    };
                    (b.name.to_string(), b.formel.clone(), ort(ebene), art)
                }
                Ebenenelement::Auswahl(a) => (
                    a.name.to_string(),
                    String::new(),
                    ort(ebene),
                    t!("Auswahl", "Choice"),
                ),
                Ebenenelement::Teil { name, baustein, .. } => (
                    name.to_string(),
                    t!(
                        format!("Baustein {baustein}"),
                        format!("Component {baustein}")
                    ),
                    ort(ebene),
                    t!("Teil", "Part"),
                ),

                Ebenenelement::Werkzeug(w) => (
                    w.beschreibung.clone().unwrap_or_else(|| w.name.clone()),
                    w.name.clone(),
                    ort(ebene),
                    (crate::werkzeugrahmen::eintrag(w.art).name)(),
                ),
            }
        }
        Fund::Baustein { name, verwendungen } => (
            name.to_string(),
            t!(
                format!("{verwendungen}× verwendet"),
                format!("used {verwendungen}×")
            ),
            String::new(),
            t!("Baustein", "Component"),
        ),
        Fund::Datei { pfad } => (
            pfad.to_string(),
            String::new(),
            String::new(),
            t!("Datei", "File"),
        ),
    }
}

/// Name in der Frage und Herkunft eines Treffers, wenn er sich fragen lässt: oberste
/// Ebene oder eine bestimmte Verwendung eines Bausteins.
fn in_der_frage(
    ebene: Option<&protokoll::BausteinName>,
    ort: Option<&protokoll::TeilPfad>,
    name: &str,
) -> Option<(String, protokoll::Herkunft)> {
    match (ebene, ort) {
        (None, _) => Some((name.to_owned(), protokoll::Herkunft::direkt(name))),
        (Some(_), Some(o)) => Some((
            format!("{o}{PFAD_TRENNER}{name}"),
            protokoll::Herkunft {
                pfad: o
                    .als_str()
                    .split(PFAD_TRENNER)
                    .map(protokoll::TeilName::neu)
                    .collect(),
                name: name.to_owned(),
            },
        )),
        (Some(_), None) => None,
    }
}

/// Was ein Treffer in Fragen anbietet.
#[derive(Clone)]
enum Aufnahme {
    Groesse(GroesseInfo),
    Nachweis(protokoll::BlockInfo),
}

fn aufnahme(f: &Fund) -> Option<Aufnahme> {
    let Fund::Element {
        ebene,
        element,
        ort,
        ..
    } = f
    else {
        return None;
    };
    match element.as_ref() {
        Ebenenelement::Groesse(g) => {
            let (name, herkunft) = in_der_frage(ebene.as_ref(), ort.as_ref(), g.name.als_str())?;
            let mut g = g.clone();
            g.name = protokoll::GroesseName::neu(name);
            g.herkunft = herkunft;
            Some(Aufnahme::Groesse(g))
        }
        Ebenenelement::Block(b) if b.form == protokoll::BlockForm::Ungleichung => {
            let (name, herkunft) =
                in_der_frage(ebene.as_ref(), ort.as_ref(), b.name.name().als_str())?;
            let mut b = b.clone();
            b.name = protokoll::Blockkennung::Modell(protokoll::BlockName::neu(name));
            b.herkunft = herkunft;
            Some(Aufnahme::Nachweis(b))
        }
        _ => None,
    }
}

/// Der Finder über der Werkbank; öffnet mit Strg+K (Cmd+K) oder dem Knopf im Kopf.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "Tasten, Suche, Sprung und Liste teilen dieselben Signale"
)]
pub(crate) fn Finder(
    datei: Memo<DateiPfad>,
    abfrage: Memo<ParamsMap>,
    /// Offen oder zu; der Knopf im Kopf öffnet ihn.
    offen: RwSignal<bool>,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    // Je Treffer der Grund, wenn er ein Vorschlag des leeren Finders ist.
    let funde = RwSignal::new(Vec::<(Option<String>, Fund)>::new());
    // Eingabe, bevor die Treffer da sind: gilt für den ersten, sobald sie kommen.
    let wartet = StoredValue::new(None::<Ziel>);
    let laeuft = StoredValue::new(false);
    let markiert = RwSignal::new(0_usize);
    let eingabe = NodeRef::<leptos::html::Input>::new();
    let nr = StoredValue::new(0_u32);
    let takt = StoredValue::new(None::<leptos::leptos_dom::helpers::TimeoutHandle>);
    let vorwahl = use_context::<Vorwahlstand>();
    let gesucht = use_context::<FinderGesucht>();
    let bekannt = use_context::<crate::teile::GroessenAnfrage>();
    let nachweis = use_context::<crate::teile::NachweisAnfrage>();
    let navigate = use_navigate();
    let in_fragen_jetzt = move || vorwahl.is_some_and(|v| v.0.get_untracked() == Vorwahl::Fragen);
    // Leer in Fragen: Vorschläge aus dem Zustand der Frage.
    let vorschlagen = move || {
        if !in_fragen_jetzt() {
            funde.set(Vec::new());
            return;
        }
        nr.update_value(|n| *n = n.wrapping_add(1));
        let meine = nr.get_value();
        let d = datei.get_untracked();
        let frage = abfrage.with_untracked(|q| api::frage_aus(&d.modell(), q));
        leptos::task::spawn_local(async move {
            let liste = match api::finder_vorschlaege(d, frage).await {
                Ok(Ok(l)) => l.into_iter().map(|v| (Some(v.grund), v.fund)).collect(),
                Ok(Err(_)) | Err(_) => Vec::new(),
            };
            if nr.try_get_value() == Some(meine) {
                funde.set(liste);
                markiert.set(0);
            }
        });
    };

    // Strg+K öffnet überall in der Werkbank, auch im Editor; Escape schließt.
    Effect::new(move |_| {
        let h = window_event_listener(leptos::ev::keydown, move |ev| {
            let k = ev.key();
            if (ev.ctrl_key() || ev.meta_key()) && (k == "k" || k == "K") {
                ev.prevent_default();
                offen.set(true);
            } else if k == "Escape" && offen.get_untracked() {
                offen.set(false);
            }
        });
        on_cleanup(move || h.remove());
    });
    // Beim Öffnen: Fokus ins Feld, alter Text markiert.
    Effect::new(move |_| {
        if offen.get() {
            if text.with_untracked(|t| t.trim().is_empty()) {
                vorschlagen();
            }
            request_animation_frame(move || {
                if let Some(e) = eingabe.get_untracked() {
                    let _ = e.focus();
                    e.select();
                }
            });
        }
    });
    let suche = move |t: String| {
        if let Some(h) = takt.get_value() {
            h.clear();
        }
        if t.trim().is_empty() {
            laeuft.set_value(false);
            vorschlagen();
            return;
        }
        nr.update_value(|n| *n = n.wrapping_add(1));
        let meine = nr.get_value();
        laeuft.set_value(true);
        let h = set_timeout_with_handle(
            move || {
                let bitte = FindAnfrage {
                    datei: datei.get_untracked(),
                    text: t,
                };
                leptos::task::spawn_local(async move {
                    let liste = match api::finden(bitte).await {
                        Ok(Ok(l)) => l,
                        Ok(Err(_)) | Err(_) => Vec::new(),
                    };
                    if nr.try_get_value() == Some(meine) {
                        laeuft.set_value(false);
                        funde.set(liste.into_iter().map(|f| (None, f)).collect());
                        markiert.set(0);
                    }
                });
            },
            std::time::Duration::from_millis(TIPP_PAUSE_MS),
        )
        .ok();
        takt.set_value(h);
    };
    let gehe = move |f: &Fund, ziel: Ziel| {
        let mut q = abfrage.get_untracked();
        let mut pfad = datei.get_untracked();
        let ebene_vorher = q.get("ebene");
        match f {
            Fund::Element {
                ebene,
                element,
                zeilen,
                ort,
            } => {
                let ebene_neu = ebene.as_ref().map(ToString::to_string);
                if ebene_neu != ebene_vorher || ort.is_some() {
                    q.remove("ort");
                }
                if let Some(o) = ort {
                    q.insert("ort", o.to_string());
                }
                q.remove("ebene");
                if let Some(e) = ebene_neu {
                    q.insert("ebene", e);
                }
                q.remove(ELEMENT);
                q.insert(ELEMENT, Wahl::von(element.as_ref()).als_wert());
                q.remove("ansicht");
                q.remove("zeile");
                if ziel == Ziel::Code {
                    q.insert("ansicht", "code".to_owned());
                    q.insert("zeile", zeilen.erste.to_string());
                }
            }
            Fund::Baustein { name, .. } => {
                q.remove("ort");
                q.remove(ELEMENT);
                q.remove("zeile");
                q.remove("ebene");
                q.insert("ebene", name.to_string());
                q.remove("ansicht");
                if ziel == Ziel::Code {
                    q.insert("ansicht", "code".to_owned());
                }
            }
            Fund::Datei { pfad: p } => {
                pfad = p.clone();
                for k in ["ort", ELEMENT, "zeile", "ebene", "ansicht"] {
                    q.remove(k);
                }
            }
        }
        let ziel = vorwahl.map_or_else(
            || crate::werkbank::datei_adresse(&pfad, &q),
            |v| v.adresse(&pfad, &q),
        );
        navigate(&ziel, NavigateOptions::default());
        offen.set(false);
    };
    let tasten = {
        let gehe = gehe.clone();
        move |ev: leptos::ev::KeyboardEvent| {
            let zahl = funde.with_untracked(Vec::len);
            match ev.key().as_str() {
                "ArrowDown" if zahl > 0 => {
                    ev.prevent_default();
                    markiert.update(|m| *m = (*m + 1) % zahl);
                }
                "ArrowUp" if zahl > 0 => {
                    ev.prevent_default();
                    markiert.update(|m| *m = (*m + zahl - 1) % zahl);
                }
                "Enter" => {
                    ev.prevent_default();
                    let ziel = if ev.shift_key() {
                        Ziel::Code
                    } else {
                        Ziel::Ebene
                    };
                    if laeuft.get_value() {
                        wartet.set_value(Some(ziel));
                        return;
                    }
                    let f = funde.with_untracked(|l| l.get(markiert.get_untracked()).cloned());
                    if let Some((_, f)) = f {
                        gehe(&f, ziel);
                    }
                }
                _ => {}
            }
        }
    };
    // Eine Eingabe, die vor den Treffern kam, gilt dem ersten, sobald sie da sind.
    {
        let gehe = gehe.clone();
        Effect::new(move |_| {
            let erster = funde.with(|l| l.first().map(|(_, f)| f.clone()));
            if let (Some(f), Some(ziel)) = (erster, wartet.get_value()) {
                wartet.set_value(None);
                gehe(&f, ziel);
            }
        });
    }
    let in_fragen = move || vorwahl.is_some_and(|v| v.0.get() == Vorwahl::Fragen);
    let liste = move || {
        let gehe = gehe.clone();
        funde
            .get()
            .into_iter()
            .enumerate()
            .map(|(i, (grund, f))| {
                let (titel, zeichen, ort, art) = beschriftung(&f);
                let knopf = |klasse: &'static str, text: &'static str, titel: &'static str, tun: Box<dyn Fn() + Send + Sync>| {
                    view! {
                        <button
                            type="button"
                            class=format!("finder-aufnehmen {klasse}")
                            title=titel
                            on:click=move |ev| {
                                ev.stop_propagation();
                                tun();
                                offen.set(false);
                            }
                        >{text}</button>
                    }
                };
                let aufnehmen = match aufnahme(&f).filter(|_| in_fragen()) {
                    Some(Aufnahme::Groesse(g)) => {
                        let g2 = g.clone();
                        view! {
                            {gesucht.map(|s| knopf("als-gesucht", t!("+ gesucht", "+ sought"), t!("in die Frage aufnehmen, als gesucht", "add to the question, as sought"), Box::new(move || s.0.set(Some(g.clone())))))}
                            {bekannt.map(|b| knopf("als-bekannt", t!("+ bekannt", "+ known"), t!("in die Frage aufnehmen, als bekannt (Wert aus dem Punkt)", "add to the question, as known (value from the point)"), Box::new(move || b.0.set(Some(vec![g2.clone()])))))}
                        }
                        .into_any()
                    }
                    Some(Aufnahme::Nachweis(b)) => nachweis
                        .map(|n| knopf("als-nachweis", t!("+ Nachweis", "+ check"), t!("als Nachweis in die Frage", "into the question as a check"), Box::new(move || n.0.set(Some(crate::teile::NachweisBitte::Dazu(Box::new(b.clone())))))))
                        .into_any(),
                    None => ().into_any(),
                };
                let grund = grund.map(|g| view! { <span class="finder-grund-text">{g}</span> });
                let (f1, f2) = (f.clone(), f);
                let (g1, g2) = (gehe.clone(), gehe.clone());
                view! {
                    <li
                        class="finder-treffer"
                        class:markiert=move || markiert.get() == i
                        on:mouseenter=move |_| markiert.set(i)
                        on:click=move |_| g1(&f1, Ziel::Ebene)
                    >
                        <span class="finder-art">{art}</span>
                        <span class="finder-titel">{titel}</span>
                        " "
                        <code class="finder-zeichen">{zeichen}</code>
                        <span class="finder-ort">{ort}</span>
                        {grund}
                        <button
                            type="button"
                            class="finder-code"
                            title=t!("im Code zeigen (Umschalt+Eingabe)", "show in code (Shift+Enter)")
                            on:click=move |ev| {
                                ev.stop_propagation();
                                g2(&f2, Ziel::Code);
                            }
                        >"Code"</button>
                        {aufnehmen}
                    </li>
                }
            })
            .collect_view()
    };
    let leer = move || {
        (funde.with(Vec::is_empty) && !text.with(|t| t.trim().is_empty()) && !laeuft.get_value())
            .then(|| view! { <p class="rest finder-leer">{t!("Nichts gefunden.", "Nothing found.")}</p> })
    };
    view! {
        <div class="finder-grund" class:verborgen=move || !offen.get() on:click=move |_| offen.set(false)>
            <div class="finder" role="dialog" aria-label="Finder" on:click=|ev| ev.stop_propagation()>
                // Kein type=search: Die Suchfelder der Frage bleiben die ersten ihrer Art.
                <input
                    type="text"
                    role="searchbox"
                    autocomplete="off"
                    class="finder-eingabe"
                    node_ref=eingabe
                    placeholder=t!("Größe, Block, Nachweis, Baustein oder Datei suchen (Name, Beschreibung, Formel)", "Search quantity, block, check, component or file (name, description, formula)")
                    prop:value=move || text.get()
                    on:input:target=move |ev| {
                        let t = ev.target().value();
                        text.set(t.clone());
                        suche(t);
                    }
                    on:keydown=tasten
                />
                <ul class="finder-liste">{liste}</ul>
                {leer}
                <p class="finder-hilfe rest">{t!("↑↓ wählen · Eingabe: auf der Ebene zeigen · Umschalt+Eingabe: im Code · Esc: schließen", "↑↓ choose · Enter: show on the level · Shift+Enter: in code · Esc: close")}</p>
            </div>
        </div>
    }
}
