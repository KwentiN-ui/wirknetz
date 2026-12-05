//! Seite `/`: Startseite (M18 B7) mit Modellen, Bibliotheksdateien und Dateien mit Fehlern.

use leptos::prelude::*;
use leptos_router::params::ParamsMap;
use protokoll::{DateiEintrag, Dateiart};

use crate::api::dateien_holen;
use crate::teile::{Meldung, MeldungArt};
use crate::werkbank::datei_adresse;

fn fehlertext(e: &DateiEintrag) -> String {
    match &e.art {
        Dateiart::Unlesbar { text } => format!("unlesbar: {text}"),
        Dateiart::Modell | Dateiart::Bibliothek => match (e.eigene_fehler, e.folgefehler) {
            (0, 0) => String::new(),
            (eigen, 0) => format!("{eigen} Fehler"),
            (0, folge) => format!("{folge} Folgefehler"),
            (eigen, folge) => format!("{eigen} Fehler, {folge} Folgefehler"),
        },
    }
}

fn zeile(e: &DateiEintrag, mit_fragen: bool) -> impl IntoView + use<> {
    let bauen = datei_adresse(&e.pfad, &ParamsMap::new());
    let fragen = crate::werkbank::modell_pfad(&e.pfad.modell());
    let fehler = fehlertext(e);
    view! {
        <tr data-datei=e.pfad.to_string()>
            <td><a href=bauen class="bauen">{e.pfad.to_string()}</a></td>
            <td>{mit_fragen.then(|| view! { <a href=fragen class="fragen">"Fragen"</a> })}</td>
            <td class="fehler-text">{fehler}</td>
        </tr>
    }
}

fn abschnitt(
    titel: &'static str,
    klasse: &'static str,
    dateien: &[&DateiEintrag],
    mit_fragen: bool,
) -> impl IntoView + use<> {
    let zeilen = dateien.iter().map(|e| zeile(e, mit_fragen)).collect_view();
    let leer = dateien.is_empty();
    view! {
        <section class=klasse>
            <h2>{titel}</h2>
            {if leer {
                view! { <p class="rest">"Keine."</p> }.into_any()
            } else {
                view! { <table><tbody>{zeilen}</tbody></table> }.into_any()
            }}
        </section>
    }
}

/// Die Startseite.
#[component]
pub fn Startseite() -> impl IntoView {
    let liste = Resource::new(|| (), |()| dateien_holen());
    view! {
        <h1>"Modellordner"</h1>
        <div class="start-neu">
            <crate::baum::NeueDatei knopf="Neues Modell" platzhalter="name.wn"/>
        </div>
        <Suspense fallback=|| view! { <p>"Lade …"</p> }>
            {move || Suspend::new(async move {
                match liste.await {
                    Err(f) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Ok(l) => {
                        let modelle: Vec<&DateiEintrag> = l
                            .dateien
                            .iter()
                            .filter(|e| e.art == Dateiart::Modell)
                            .collect();
                        let bibliotheken: Vec<&DateiEintrag> = l
                            .dateien
                            .iter()
                            .filter(|e| e.art == Dateiart::Bibliothek)
                            .collect();
                        let fehlerhaft: Vec<&DateiEintrag> = l
                            .dateien
                            .iter()
                            .filter(|e| {
                                e.eigene_fehler > 0
                                    || e.folgefehler > 0
                                    || matches!(e.art, Dateiart::Unlesbar { .. })
                            })
                            .collect();
                        view! {
                            <div class="startseite">
                                {abschnitt("Modelle", "modelle", &modelle, true)}
                                {abschnitt("Bibliotheken", "bibliotheken", &bibliotheken, false)}
                                {abschnitt("Dateien mit Fehlern", "fehlerhaft", &fehlerhaft, false)}
                            </div>
                        }
                        .into_any()
                    }
                }
            })}
        </Suspense>
    }
}
