//! Kurzreferenz des Textformats neben dem Code. Die Inhalte (und das Gerüst für eine leere
//! Datei) stehen in `protokoll::kurzreferenz`, gemeinsam mit der Desktop-App.

use leptos::prelude::*;
use protokoll::kurzreferenz::ABSCHNITTE;

/// Die Kurzreferenz; `einfuegen` setzt den Text eines Eintrags an die Schreibmarke.
#[component]
pub(crate) fn Kurzreferenz(einfuegen: Callback<String>) -> impl IntoView {
    let abschnitte = ABSCHNITTE
        .iter()
        .map(|(titel, eintraege)| {
            let liste = eintraege
                .iter()
                .map(|e| {
                    let text = e.text;
                    view! {
                        <li>
                            <div class="ref-kopf">
                                <b>{crate::sprache::text(e.titel)}</b>
                                <button type="button" class="ref-einfuegen" title=t!("an der Schreibmarke einfügen", "insert at the cursor") on:click=move |_| einfuegen.run(text.to_owned())>{t!("einfügen", "insert")}</button>
                            </div>
                            <p>{crate::sprache::text(e.satz)}</p>
                            <pre>{text}</pre>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <details open>
                    <summary>{crate::sprache::text(*titel)}</summary>
                    <ul>{liste}</ul>
                </details>
            }
        })
        .collect_view();
    view! {
        <aside class="kurzreferenz" aria-label=t!("Kurzreferenz des Textformats", "Quick reference of the text format")>
            {abschnitte}
        </aside>
    }
}
