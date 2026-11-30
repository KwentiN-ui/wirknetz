//! Bereich 3: Blockbild als SVG. Die Lage kommt fertig vom Server.

use leptos::prelude::*;
use protokoll::{BildRolle, KnotenArt};

use crate::arbeit::Hervor;
use crate::teile::{Meldung, MeldungArt};

/// Längste Beschriftung in Zeichen; der volle Name steht im Titel des Knotens.
const BESCHRIFTUNG: usize = 18;

fn kurz(name: &str) -> String {
    if name.chars().count() > BESCHRIFTUNG {
        let mut k: String = name.chars().take(BESCHRIFTUNG - 1).collect();
        k.push('…');
        k
    } else {
        name.to_owned()
    }
}

/// Zeichnet das Blockbild oder nennt den Grund, warum es fehlt.
#[component]
pub fn Blockbild(bild: protokoll::Blockbild) -> impl IntoView {
    let lage = match bild {
        protokoll::Blockbild::ZuGross {
            knoten,
            kanten,
            grenze,
        } => {
            return view! {
                <Meldung
                    art=MeldungArt::Hinweis
                    text=format!("Der Ausschnitt hat {knoten} Knoten und {kanten} Kanten, mehr als {grenze}: kein Bild.")
                />
            }
            .into_any();
        }
        protokoll::Blockbild::Bild(lage) => lage,
    };
    let hervor = use_context::<Hervor>();
    let kaesten = lage
        .kaesten
        .iter()
        .map(|k| view! { <rect class="ring" x=k.x y=k.y width=k.breite height=k.hoehe rx="6"/> })
        .collect_view();
    let kanten = lage
        .kanten
        .iter()
        .filter_map(|k| Some((lage.knoten(k.block)?, lage.knoten(k.groesse)?)))
        .map(|(b, g)| view! { <line class="kante" x1=b.x y1=b.y x2=g.x y2=g.y/> })
        .collect_view();
    let knoten = lage
        .knoten
        .iter()
        .map(|k| match &k.art {
            KnotenArt::Groesse { name, rolle } => {
                let klasse = match rolle {
                    BildRolle::Bekannt => "groesse bekannt",
                    BildRolle::Gesucht => "groesse gesucht",
                    BildRolle::Zwischen => "groesse",
                };
                view! {
                    <g class=klasse>
                        <title>{name.to_string()}</title>
                        <rect x=k.x - 45.0 y=k.y - 13.0 width="90" height="26" rx="13"/>
                        <text x=k.x y=k.y + 4.0 text-anchor="middle">{kurz(name.als_str())}</text>
                    </g>
                }
                .into_any()
            }
            KnotenArt::Block { name } => {
                let ist = {
                    let name = name.clone();
                    move || hervor.is_some_and(|h| h.0.with(|x| x.as_ref() == Some(&name)))
                };
                let rein = {
                    let name = name.clone();
                    move |_| {
                        if let Some(h) = hervor {
                            h.0.set(Some(name.clone()));
                        }
                    }
                };
                let raus = move |_| {
                    if let Some(h) = hervor {
                        h.0.set(None);
                    }
                };
                let (klasse, titel) = if name.ist_zusatz() {
                    ("block zusatz", format!("Zusatzblock {name}"))
                } else {
                    ("block", name.to_string())
                };
                view! {
                    <g class=klasse class:hervor=ist on:mouseenter=rein on:mouseleave=raus>
                        <title>{titel}</title>
                        <rect x=k.x - 65.0 y=k.y - 14.0 width="130" height="28"/>
                        <text x=k.x y=k.y + 4.0 text-anchor="middle">{kurz(name.name().als_str())}</text>
                    </g>
                }
                .into_any()
            }
        })
        .collect_view();
    view! {
        <div class="bild">
            <svg
                width=lage.breite
                height=lage.hoehe
                viewBox=format!("0 0 {} {}", lage.breite, lage.hoehe)
                role="img"
                aria-label="Blockbild des Ausschnitts"
            >
                {kaesten}
                {kanten}
                {knoten}
            </svg>
        </div>
    }
    .into_any()
}
