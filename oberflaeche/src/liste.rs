//! Seite `/`: Modellliste.

use leptos::prelude::*;
use protokoll::{LadeFehler, ModellZustand};

use crate::api::modellliste;
use crate::teile::{Meldung, MeldungArt, Rest};

/// Liste der Modelle des Servers.
#[component]
pub fn Modellliste() -> impl IntoView {
    let liste = Resource::new(|| (), |()| modellliste());
    view! {
        <h1>"Modelle"</h1>
        <Suspense fallback=|| view! { <p>"Lade …"</p> }>
            {move || Suspend::new(async move {
                match liste.await {
                    Err(f) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Ok(liste) => {
                        let gezeigt = liste.eintraege().len();
                        let gesamt = liste.gesamt();
                        let zeilen = liste
                            .eintraege()
                            .iter()
                            .map(|e| {
                                let name = e.name.to_string();
                                match &e.zustand {
                                    ModellZustand::Geladen { groessen, bloecke, punkte } => view! {
                                        <tr>
                                            <td><a href=format!("/modell/{name}")>{name.clone()}</a></td>
                                            <td>"geladen"</td>
                                            <td class="zahl">{*groessen}</td>
                                            <td class="zahl">{*bloecke}</td>
                                            <td class="zahl">{*punkte}</td>
                                        </tr>
                                    }
                                    .into_any(),
                                    ModellZustand::Fehlerhaft(f) => {
                                        let text = match f {
                                            LadeFehler::Datei { text } => text.clone(),
                                            LadeFehler::Lesen { zeile, text } => {
                                                format!("Zeile {zeile}: {text}")
                                            }
                                            LadeFehler::StaerkeMitVorzeichen {
                                                zeile,
                                                block,
                                                groesse,
                                            } => format!(
                                                "Zeile {zeile}: Der Stärke-Block {block} enthält {groesse}, eine Größe mit Vorzeichen; ein Potenzgesetz verbindet nur positive Größen"
                                            ),
                                        };
                                        view! {
                                            <tr class="fehler">
                                                <td>{name}</td>
                                                <td colspan="4">{format!("fehlerhaft, {text}")}</td>
                                            </tr>
                                        }
                                        .into_any()
                                    }
                                }
                            })
                            .collect_view();
                        view! {
                            <table>
                                <thead>
                                    <tr>
                                        <th>"Modell"</th>
                                        <th>"Zustand"</th>
                                        <th>"Größen"</th>
                                        <th>"Blöcke"</th>
                                        <th>"Punkte"</th>
                                    </tr>
                                </thead>
                                <tbody>{zeilen}</tbody>
                            </table>
                            <Rest gezeigt gesamt/>
                        }
                        .into_any()
                    }
                }
            })}
        </Suspense>
    }
}
