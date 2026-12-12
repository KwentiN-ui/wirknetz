//! Seite `/`: Startseite (M18 B7) mit Modellen, Bibliotheksdateien und Dateien mit Fehlern.

use leptos::prelude::*;
use leptos_router::params::ParamsMap;
use protokoll::{DateiEintrag, Dateiart};

use crate::api::dateien_holen;
use crate::teile::{Meldung, MeldungArt};
use crate::werkbank::datei_adresse;

fn fehlertext(e: &DateiEintrag) -> String {
    match &e.art {
        Dateiart::Unlesbar { text } => {
            t!(format!("unlesbar: {text}"), format!("unreadable: {text}"))
        }
        Dateiart::Modell | Dateiart::Bibliothek => match (e.eigene_fehler, e.folgefehler) {
            (0, 0) => String::new(),
            (eigen, 0) => t!(format!("{eigen} Fehler"), format!("{eigen} errors")),
            (0, folge) => t!(
                format!("{folge} Folgefehler"),
                format!("{folge} follow-on errors")
            ),
            (eigen, folge) => t!(
                format!("{eigen} Fehler, {folge} Folgefehler"),
                format!("{eigen} errors, {folge} follow-on errors")
            ),
        },
    }
}

fn zeile(e: &DateiEintrag, mit_fragen: bool) -> impl IntoView + use<> {
    let bauen = datei_adresse(&e.pfad, &ParamsMap::new());
    let fragen = crate::werkbank::modell_pfad(&e.pfad.modell());
    let fehler = fehlertext(e);
    view! {
        <tr data-datei=e.pfad.to_string()>
            <td class="datei-spalte"><a href=bauen.clone() class="bauen" title=t!("Öffnen zum Bauen", "Open to build")>{e.pfad.to_string()}</a></td>
            <td class="fehler-text">{fehler}</td>
            <td class="aktionen">
                <a href=bauen class="knopf-klein">{t!("Bauen", "Build")}</a>
                {mit_fragen.then(|| view! { <a href=fragen class="fragen knopf-klein">{t!("Fragen", "Ask")}</a> })}
            </td>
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
                view! { <p class="rest">{t!("Keine.", "None.")}</p> }.into_any()
            } else {
                view! { <table class="dateitabelle"><tbody>{zeilen}</tbody></table> }.into_any()
            }}
        </section>
    }
}

/// Die Startseite.
#[component]
pub fn Startseite() -> impl IntoView {
    let liste = Resource::new(|| (), |()| dateien_holen());
    view! {
        <crate::Kopfleiste/>
        <div class="blatt">
        <h1>{t!("Modellordner", "Model folder")}</h1>
        <div class="start-neu">
            <crate::baum::NeueDatei knopf=t!("Neues Modell", "New model") platzhalter="name.wn"/>
        </div>
        <Suspense fallback=|| view! { <p>{t!("Lade …", "Loading …")}</p> }>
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
                                {abschnitt(t!("Modelle", "Models"), "modelle", &modelle, true)}
                                {abschnitt(t!("Bibliotheken", "Libraries"), "bibliotheken", &bibliotheken, false)}
                                {abschnitt(t!("Dateien mit Fehlern", "Files with errors"), "fehlerhaft", &fehlerhaft, false)}
                            </div>
                        }
                        .into_any()
                    }
                }
            })}
        </Suspense>
        </div>
    }
}
