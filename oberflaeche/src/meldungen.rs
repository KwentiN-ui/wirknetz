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
        <Transition fallback=|| view! { <p class="rest">"Lade …"</p> }>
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
        return view! { <p class="rest keine-meldungen">"Keine Meldungen."</p> }.into_any();
    }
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
                Meldungsart::Eigen => ("meldungszeile eigen", "Fehler"),
                Meldungsart::Folge => ("meldungszeile folge", "Folgefehler"),
                Meldungsart::Hinweis => ("meldungszeile hinweis", "Hinweis"),
            };
            view! {
                <li class=klasse>
                    <button type="button" class="springe" on:click=springe data-zeile=zeile>
                        <span class="ort">{format!("{}, Zeile {}, Spalte {}", m.datei, m.stelle.zeile, m.stelle.spalte)}</span>
                        <span class="art">{format!(" · {art}: ")}</span>
                        <span class="satz">{m.satz}</span>
                    </button>
                </li>
            }
        })
        .collect_view();
    view! {
        {ungespeichert.then(|| view! { <p class="rest">"Meldungen des Texts im Editor (nicht gespeichert)"</p> })}
        <ul class="meldungen">{zeilen}</ul>
        <Rest gezeigt=gesamt.min(HOECHSTENS) gesamt/>
    }
    .into_any()
}
