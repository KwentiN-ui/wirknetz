//! Rechte Spalte der Vorwahl Bauen (M18 B6): was der Kern über das gewählte Element weiß,
//! nur lesend. Beschreibung und Formelzeichen nebeneinander.

use leptos::prelude::*;
use protokoll::{BlockForm, Blockinhalt, Ebenenelement, Ebenenknoten, Wertart, Wertemenge};

use crate::ebenenbild::{Bildstand, Wahl};
use crate::teile::{art, bereich_text};

fn zeile(name: &'static str, wert: String) -> impl IntoView + use<> {
    view! { <tr><th>{name}</th><td>{wert}</td></tr> }
}

fn form_wort(f: BlockForm) -> &'static str {
    match f {
        BlockForm::Abhaengigkeit => "Abhängigkeit (Wissen ohne Zahl)",
        BlockForm::Waage => "Waage (Wissen ohne Zahl)",
        BlockForm::Staerke => "Stärke (Potenzgesetz)",
        BlockForm::Gleichung => "Gleichung",
        BlockForm::Ungleichung => "Ungleichung (Nachweis)",
        BlockForm::Fallblock => "Fallblock",
        BlockForm::Kennlinie => "Kennlinie",
        BlockForm::Katalog => "Katalogspalte",
    }
}

fn menge_text(m: &Wertemenge, wa: Wertart) -> String {
    let menge = match m {
        Wertemenge::Stetig => "stetig".to_owned(),
        Wertemenge::Ganz => "ganzzahlig".to_owned(),
        Wertemenge::Liste(w) => format!(
            "nur {}",
            w.iter()
                .map(|x| crate::format::zahl(*x))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let vorzeichen = match wa {
        Wertart::Positiv => "positiv",
        Wertart::MitVorzeichen => "mit Vorzeichen",
    };
    format!("{menge}, {vorzeichen}")
}

#[expect(clippy::too_many_lines, reason = "eine Ansicht je Art des Elements")]
fn inhalt(k: &Ebenenknoten) -> AnyView {
    let zeilen = if k.zeilen.erste == k.zeilen.letzte {
        format!("{}", k.zeilen.erste)
    } else {
        format!("{} bis {}", k.zeilen.erste, k.zeilen.letzte)
    };
    match &k.element {
        Ebenenelement::Groesse(g) => view! {
            <h3 class="eigenschaft-titel">
                <span class="beschreibung">{g.beschreibung.clone()}</span>
                " " <span class="name">{g.name.to_string()}</span>
            </h3>
            <table class="eigenschaften">
                {zeile("Größe", g.name.to_string())}
                {zeile("Beschreibung", g.beschreibung.clone())}
                {zeile("Einheit", g.einheit.clone())}
                {zeile("Art", match art(g.art) { "" => "folgt aus dem Modell".to_owned(), a => a.to_owned() })}
                {zeile("Bereich", match bereich_text(g.bereich) { b if b.is_empty() => "ohne".to_owned(), b => b })}
                {zeile("Wertemenge", menge_text(&g.menge, g.wertart))}
                {zeile("Zeilen", zeilen)}
            </table>
        }
        .into_any(),
        Ebenenelement::Block(b) => {
            let text = match &b.inhalt {
                Blockinhalt::Formel => b.formel.clone(),
                Blockinhalt::Faelle { faelle, .. } => faelle
                    .eintraege()
                    .iter()
                    .map(|f| format!("{}: {}", f.name, f.gleichung))
                    .collect::<Vec<_>>()
                    .join("\n"),
                Blockinhalt::Kennlinie(k) => format!("{} über {}", k.y, k.x),
                Blockinhalt::Katalogspalte { katalog, spalte } => {
                    format!("Spalte {spalte} aus Katalog {katalog}")
                }
            };
            view! {
                <h3 class="eigenschaft-titel"><span class="name">{b.name.to_string()}</span></h3>
                <table class="eigenschaften">
                    {zeile("Block", b.name.to_string())}
                    {zeile("Wissensform", form_wort(b.form).to_owned())}
                    {zeile("Zeilen", zeilen)}
                </table>
                <pre class="block-inhalt">{text}</pre>
            }
            .into_any()
        }
        Ebenenelement::Auswahl(a) => {
            let werte = a
                .zeilen
                .eintraege()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            view! {
                <h3 class="eigenschaft-titel"><span class="name">{a.name.to_string()}</span></h3>
                <table class="eigenschaften">
                    {zeile(if a.katalog.is_some() { "Katalog" } else { "Auswahl" }, a.name.to_string())}
                    {zeile("Zeilen der Wahl", werte)}
                    {zeile("Zeilen", zeilen)}
                </table>
            }
            .into_any()
        }
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            gleichgesetzt,
            aussen_benutzt,
        } => {
            let benutzt = (!aussen_benutzt.is_empty()).then(|| {
                let namen: Vec<String> = aussen_benutzt.iter().map(ToString::to_string).collect();
                view! {
                    <h4>"Von außen benutzt"</h4>
                    <p class="name">{namen.join(", ")}</p>
                }
            });
            let uebergaben = gleichgesetzt
                .iter()
                .map(|g| view! { <tr><td class="name">{g.innen.clone()}</td><td>"= "<span class="name">{g.aussen.to_string()}</span></td></tr> })
                .collect_view();
            view! {
                <h3 class="eigenschaft-titel"><span class="name">{name.to_string()}</span></h3>
                <table class="eigenschaften">
                    {zeile("Teil", name.to_string())}
                    {zeile("Baustein", baustein.to_string())}
                    {zeile("Verwendungen", verwendungen.to_string())}
                    {zeile("Zeilen", zeilen)}
                </table>
                <h4>"Übergaben"</h4>
                {if gleichgesetzt.is_empty() {
                    view! { <p class="rest">"keine"</p> }.into_any()
                } else {
                    view! { <table class="uebergaben">{uebergaben}</table> }.into_any()
                }}
                {benutzt}
            }
            .into_any()
        }
    }
}

/// Eigenschaften des gewählten Elements.
#[component]
pub(crate) fn Eigenschaften(wahl: Memo<Option<Wahl>>) -> impl IntoView {
    let bildstand = use_context::<Bildstand>();
    move || {
        let Some(w) = wahl.get() else {
            return view! { <p class="rest">"Wähle ein Element im Bild der Ebene."</p> }.into_any();
        };
        match bildstand.and_then(|b| b.knoten(&w)) {
            Some(k) => {
                view! { <div class="eigenschaft" data-eigenschaft=w.als_wert()>{inhalt(&k)}</div> }
                    .into_any()
            }
            None => {
                view! { <p class="rest">{format!("{} steht nicht im Bild.", w.als_wert())}</p> }
                    .into_any()
            }
        }
    }
}
