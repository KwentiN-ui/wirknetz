//! Meldungsfeld der Werkbank (M18 B6b): alle Meldungen des offenen Modells, auch die der
//! Dateien, die es nutzt. Solange der Text im Editor wegen Fehlern nicht gespeichert ist,
//! stehen hier dessen Meldungen. Klick springt zu Datei und Stelle.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use protokoll::{DateiPfad, Meldung, MeldungsAnfrage, Meldungsart};

use crate::api;
use crate::teile::{Meldung as MeldungZeile, MeldungArt, Rest};
use crate::werkbank::{Werkstand, adresser};

/// Ob das Meldungsfeld leer ist: dann klappt die Werkbank die untere Zeile zu. Gesetzt nur
/// im Browser (in einem Effect), damit Server und Hydrieren gleich zeichnen.
#[derive(Clone, Copy)]
pub struct MeldungenLeer(pub RwSignal<bool>);

/// Höchstzahl gezeigter Meldungen.
const HOECHSTENS: usize = protokoll::HOECHSTENS;

/// Das Meldungsfeld für die offene Datei.
#[component]
pub fn Meldungsfeld(datei: Memo<DateiPfad>) -> impl IntoView {
    let werkstand = use_context::<Werkstand>();
    let gespeichert = Resource::new(
        move || (datei.get(), werkstand.map(|w| w.stand.get())),
        |(modell, _)| async move {
            match api::meldungen_holen(MeldungsAnfrage { modell }).await {
                Ok(Ok(m)) => Ok(m.meldungen),
                Ok(Err(f)) => Err(f.to_string()),
                Err(f) => Err(f.to_string()),
            }
        },
    );
    let entwurf = move || werkstand.and_then(|w| w.entwurf.get());
    view! {
        <Transition fallback=|| view! { <p class="rest">{t!("Lade …", "Loading …")}</p> }>
            {move || Suspend::new(async move {
                let liste = match entwurf() {
                    Some(m) => Ok((m, true)),
                    None => gespeichert.await.map(|m| (m, false)),
                };
                match liste {
                    Err(f) => view! { <MeldungZeile art=MeldungArt::Fehler text=f/> }.into_any(),
                    Ok((m, ungespeichert)) => view! { <Liste meldungen=m ungespeichert datei/> }.into_any(),
                }
            })}
        </Transition>
    }
}

#[component]
fn Liste(meldungen: Vec<Meldung>, ungespeichert: bool, datei: Memo<DateiPfad>) -> impl IntoView {
    let ist_leer = meldungen.is_empty();
    if let Some(l) = use_context::<MeldungenLeer>() {
        Effect::new(move |_| {
            let _ = l.0.try_set(ist_leer);
        });
    }
    if meldungen.is_empty() {
        return view! { <p class="rest keine-meldungen">{t!("Keine Meldungen.", "No messages.")}</p> }.into_any();
    }
    // Hinweise vom Bauen stehen für sich, leise und einklappbar, nach den Fehlern.
    let (bau, meldungen): (Vec<Meldung>, Vec<Meldung>) =
        meldungen.into_iter().partition(|m| m.bau.is_some());
    let gesamt = meldungen.len();
    let navigate = use_navigate();
    let hin = adresser();
    let abfrage = use_query_map();
    let werkstand = use_context::<Werkstand>();
    let zeilen = meldungen
        .into_iter()
        .take(HOECHSTENS)
        .map(|m| {
            let navigate = navigate.clone();
            let hin = hin.clone();
            let ziel = m.datei.clone();
            let zeile = m.stelle.zeile;
            let springe = move |_| {
                if datei.get_untracked() == ziel {
                    if let Some(w) = werkstand {
                        w.sprung.set(Some(zeile));
                    }
                } else {
                    let mut q = abfrage.get_untracked();
                    q.remove("ebene");
                    q.remove("ort");
                    q.insert("zeile", zeile.to_string());
                    navigate(&hin(&ziel, &q), NavigateOptions::default());
                }
            };
            let (klasse, art) = match m.art {
                Meldungsart::Eigen => ("meldungszeile eigen", t!("Fehler", "Error")),
                Meldungsart::Folge => ("meldungszeile folge", t!("Folgefehler", "Follow-on error")),
                Meldungsart::Hinweis => ("meldungszeile hinweis", t!("Hinweis", "Hint")),
            };
            view! {
                <li class=klasse>
                    <button type="button" class="springe" on:click=springe data-zeile=zeile>
                        <span class="ort">{t!(format!("{}, Zeile {}, Spalte {}", m.datei, m.stelle.zeile, m.stelle.spalte), format!("{}, line {}, column {}", m.datei, m.stelle.zeile, m.stelle.spalte))}</span>
                        <span class="art">{format!(" · {art}: ")}</span>
                        <span class="satz">{m.satz}</span>
                    </button>
                </li>
            }
        })
        .collect_view();
    let oben = if gesamt == 0 {
        view! { <p class="rest keine-meldungen">{t!("Keine Fehler.", "No errors.")}</p> }.into_any()
    } else {
        view! {
            <ul class="meldungen">{zeilen}</ul>
            <Rest gezeigt=gesamt.min(HOECHSTENS) gesamt/>
        }
        .into_any()
    };
    view! {
        {ungespeichert.then(|| view! { <p class="rest">{t!("Meldungen des Texts im Editor (nicht gespeichert)", "Messages of the text in the editor (not saved)")}</p> })}
        {oben}
        {(!bau.is_empty()).then(|| view! { <Bauhinweise liste=bau datei/> })}
    }
    .into_any()
}

/// Schlüssel im Speicher des Browsers: Die Hinweise vom Bauen sind aufgeklappt.
const BAU_OFFEN: &str = "wn-bauhinweise-offen";

/// Die Hinweise vom Bauen (Scheibe 5, Teil C): eine leise Gruppe, zu Beginn eingeklappt;
/// der Zustand bleibt über das Neuladen. Klick wählt das Element in Ebene und Code.
#[component]
fn Bauhinweise(liste: Vec<Meldung>, datei: Memo<DateiPfad>) -> impl IntoView {
    let gesamt = liste.len();
    // Die lauten zuerst, dann die leisen (oft richtig).
    let mut liste = liste;
    liste.sort_by_key(|m| m.bau.as_ref().is_some_and(|b| b.art.leise()));
    let leise = liste
        .iter()
        .filter(|m| m.bau.as_ref().is_some_and(|b| b.art.leise()))
        .count();
    let laut = gesamt - leise;
    let offen = RwSignal::new(false);
    Effect::new(move |_| {
        if crate::gitter::katalog_zu(BAU_OFFEN) {
            offen.set(true);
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
        let jetzt = e.has_attribute("open");
        offen.set(jetzt);
        crate::gitter::merke_katalog_zu(BAU_OFFEN, jetzt);
    };
    let navigate = use_navigate();
    let hin = adresser();
    let abfrage = use_query_map();
    let werkstand = use_context::<Werkstand>();
    let zeilen = liste
        .into_iter()
        .take(HOECHSTENS)
        .map(|m| {
            let navigate = navigate.clone();
            let hin = hin.clone();
            let ziel = m.datei.clone();
            let zeile = m.stelle.zeile;
            let bau = m.bau.clone().unwrap_or_else(|| protokoll::Bauhinweis {
                element: String::new(),
                baustein: None,
                art: protokoll::Bauhinweisart::GroesseOhneVerwendung,
            });
            let leise = bau.art.leise();
            let element = bau.element.clone();
            let springe = move |_| {
                let mut q = abfrage.get_untracked();
                q.remove("ort");
                q.remove(crate::ebenenbild::ELEMENT);
                // Ein Baustein ohne Verwendung: seine Ebene öffnen; sonst das Element in
                // seiner Ebene wählen.
                if let Some(b) = bau.element.strip_prefix("baustein:") {
                    q.insert("ebene", b.to_owned());
                } else {
                    if let Some(b) = &bau.baustein {
                        q.insert("ebene", b.clone());
                    } else {
                        q.remove("ebene");
                    }
                    q.insert(crate::ebenenbild::ELEMENT, bau.element.clone());
                }
                if datei.get_untracked() == ziel {
                    q.remove("zeile");
                    navigate(&hin(&ziel, &q), NavigateOptions { replace: true, scroll: false, ..NavigateOptions::default() });
                    if let Some(w) = werkstand {
                        w.sprung.set(Some(zeile));
                    }
                } else {
                    q.insert("zeile", zeile.to_string());
                    navigate(&hin(&ziel, &q), NavigateOptions::default());
                }
            };
            view! {
                <li class="meldungszeile bauhinweis" class:leise=leise>
                    <button type="button" class="springe" on:click=springe data-zeile=zeile data-bauhinweis=element>
                        <span class="ort">{t!(format!("{}, Zeile {}", m.datei, m.stelle.zeile), format!("{}, line {}", m.datei, m.stelle.zeile))}</span>
                        <span class="art">" · "</span>
                        <span class="satz">{m.satz}</span>
                    </button>
                </li>
            }
        })
        .collect_view();
    // C1: getrennt zählen; die leisen (oft richtig) sollen die lauten nicht verdecken.
    let titel = {
        let mut teile = Vec::new();
        if laut > 0 {
            teile.push(if laut == 1 {
                t!("1 Hinweis vom Bauen", "1 building hint").to_owned()
            } else {
                t!(
                    format!("{laut} Hinweise vom Bauen"),
                    format!("{laut} building hints")
                )
            });
        }
        if leise > 0 {
            teile.push(if laut == 0 {
                t!(
                    format!("Hinweise vom Bauen: {leise} nur an einem Block, oft gewollt"),
                    format!("Building hints: {leise} only at one block, often intended")
                )
            } else {
                t!(
                    format!("{leise} nur an einem Block"),
                    format!("{leise} only at one block")
                )
            });
        }
        teile.join(" · ")
    };
    view! {
        <details class="bauhinweise" class:nur-leise=laut == 0 data-bauhinweise=gesamt data-bauhinweise-laut=laut prop:open=move || offen.get() on:toggle=umgeklappt>
            <summary title=t!("Was beim Bauen auffällt, aber kein Fehler ist: Größen, die nichts nennt, Größen an nur einem Block, Bausteine ohne Teil.", "What stands out while building but is no error: quantities nothing names, quantities at only one block, components without a part.")>{titel}</summary>
            <ul class="meldungen">{zeilen}</ul>
            <Rest gezeigt=gesamt.min(HOECHSTENS) gesamt/>
        </details>
    }
}
