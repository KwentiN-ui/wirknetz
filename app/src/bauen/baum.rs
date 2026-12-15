//! Der Baum der offenen Datei links unter den Dateien: oberste Ebene, Teile (aufklappbar,
//! Kinder erst beim Aufklappen aus `dienst`), Bausteine und Werkzeuge. Ein Klick öffnet die
//! Ebene im Bild.

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    DateiPfad, Dateiuebersicht, EbenenFehler, Liste, Ordnerstand, TeilEintrag, TeilPfad,
    UebersichtAnfrage,
};

use crate::arbeit::{Abfrage, use_abfrage};
use crate::ebene::{Ebenenort, Glied, gehe_zu};
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;

/// Schlüssel der Abfrage: Ordner, Datei, Stand, unter welchem Teil.
type Schluessel = (OrdnerZeiger, DateiPfad, Ordnerstand, Option<TeilPfad>);

fn frage((ordner, datei, _, unter): Schluessel) -> Result<Dateiuebersicht, EbenenFehler> {
    ordner
        .0
        .bestand()
        .uebersicht(&UebersichtAnfrage { datei, unter })
}

/// Die Übersicht der offenen Datei (oder der Kinder des Teils `unter`).
fn use_uebersicht(
    unter: Option<TeilPfad>,
) -> Signal<Abfrage<Option<Result<Dateiuebersicht, EbenenFehler>>>> {
    let fenster = use_context::<Fensterzustand>();
    use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let offen = projekt.offen()?;
            Some((
                OrdnerZeiger(Arc::clone(&offen.projekt.ordner)),
                offen.datei.clone()?,
                (fenster.stand)(),
                unter.clone(),
            ))
        },
        |k: Option<Schluessel>| k.map(frage),
    )
}

/// „12 von 340 gezeigt“, wenn etwas fehlt.
fn rest<T>(l: &Liste<T>) -> Option<String> {
    (l.weggelassen() > 0).then(|| {
        t!(
            format!("{} von {} gezeigt", l.eintraege().len(), l.gesamt()),
            format!("{} of {} shown", l.eintraege().len(), l.gesamt())
        )
    })
}

/// Der Baum der offenen Datei.
#[component]
pub fn Baum() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let uebersicht = use_uebersicht(None);
    let ort = fenster.ebene.read().ort.clone();
    let antwort = uebersicht.read();
    let u = match &*antwort {
        Abfrage::Laeuft | Abfrage::Da(None) => return rsx! {},
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler", {t!("Der Baum ließ sich nicht lesen.", "The tree could not be read.")} } };
        }
        Abfrage::Da(Some(Err(EbenenFehler::KeinGuterStand { .. }))) => {
            return rsx! { p { class: "leise", {t!("Die Datei hat noch keinen fehlerfreien Stand.", "The file has no error-free state yet.")} } };
        }
        Abfrage::Da(Some(Err(f))) => return rsx! { p { class: "meldung fehler", "{f}" } },
        Abfrage::Da(Some(Ok(u))) => u,
    };
    let bausteine = Liste::aus(u.bausteine.iter());
    let oberste = ort == Ebenenort::Oberste;
    rsx! {
        div { class: "baum",
            button {
                r#type: "button",
                class: if oberste { "baum-eintrag offen" } else { "baum-eintrag" },
                onclick: move |_| gehe_zu(fenster, Ebenenort::Oberste),
                {t!("Oberste Ebene", "Top level")}
            }
            if !u.teile.is_empty() {
                h3 { {t!("Teile", "Parts")} span { class: "anzahl", " {u.teile.len()}" } }
                Teilliste { teile: u.teile.clone(), ueber: Vec::new() }
            }
            if !u.bausteine.is_empty() {
                h3 { {t!("Bausteine", "Components")} span { class: "anzahl", " {u.bausteine.len()}" } }
                ul { class: "baum-liste",
                    for b in bausteine.eintraege().iter().copied() {
                        li { key: "{b.name}",
                            button {
                                r#type: "button",
                                class: if ort == Ebenenort::Baustein(b.name.clone()) { "baum-eintrag offen" } else { "baum-eintrag" },
                                title: t!("Den Baustein für sich öffnen", "Open the component on its own"),
                                onclick: {
                                    let name = b.name.clone();
                                    move |_| gehe_zu(fenster, Ebenenort::Baustein(name.clone()))
                                },
                                span { class: "name", "{b.name}" }
                                span { class: "baum-zusatz", {format!("{}×", b.verwendungen)} }
                            }
                        }
                    }
                }
                if let Some(r) = rest(&bausteine) { p { class: "rest", "{r}" } }
            }
            crate::bauen::varianten::Variantenbaum {}
            if !u.fragen.is_empty() {
                h3 { {t!("Fragen", "Questions")} span { class: "anzahl", " {u.fragen.len()}" } }
                ul { class: "baum-liste",
                    for f in u.fragen.iter().cloned() {
                        li { key: "{f.name}",
                            button {
                                r#type: "button",
                                class: "baum-eintrag baum-frage",
                                title: t!("Die gespeicherte Frage in „Fragen“ öffnen", "Open the saved question in “Ask”"),
                                onclick: {
                                    let f = f.clone();
                                    move |_| oeffne_frage(&fenster, &f)
                                },
                                span { class: "name", "{f.name}" }
                                if !f.stellbar { " ⚠" }
                                if let Some(b) = &f.beschreibung {
                                    span { class: "baum-zusatz", "{b}" }
                                }
                            }
                        }
                    }
                }
            }
            if !u.werkzeuge.is_empty() {
                h3 { {t!("Werkzeuge", "Tools")} }
                ul { class: "baum-liste",
                    for w in u.werkzeuge.iter().cloned() {
                        li { key: "{w.name}",
                            button {
                                r#type: "button",
                                class: "baum-eintrag",
                                title: t!("Das Werkzeug öffnen", "Open the tool"),
                                onclick: move |_| crate::werkzeuge::oeffne(fenster, w.art, w.name.clone()),
                                "{crate::werkzeuge::eintrag(w.art).symbol} "
                                span { class: "name", "{w.name}" }
                                span { class: "baum-zusatz", "{(crate::werkzeuge::eintrag(w.art).name)()}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Öffnet die gespeicherte Frage `f` der offenen Datei in der Vorwahl Fragen.
fn oeffne_frage(fenster: &Fensterzustand, f: &protokoll::GespeicherteFrage) {
    let Some(datei) = fenster.projekt.peek().offen().and_then(|o| o.datei.clone()) else {
        return;
    };
    let (paare, name) = (f.abfrage.clone(), f.name.clone());
    crate::fragen::Fragelage::von(*fenster).aendere(move |s| {
        *s = crate::fragen::Fragestand::aus_paaren(datei.modell(), &paare, Some(name));
    });
    let mut vorwahl = fenster.vorwahl;
    vorwahl.set(crate::fenster::Vorwahl::Fragen);
}

/// Teile einer Stufe; `ueber` sind die Glieder bis zu ihr.
#[component]
fn Teilliste(teile: Vec<TeilEintrag>, ueber: Vec<Glied>) -> Element {
    let liste = Liste::aus(teile.iter());
    rsx! {
        ul { class: "baum-liste",
            for t in liste.eintraege().iter().copied() {
                Teilzeile { key: "{t.pfad}", teil: t.clone(), ueber: ueber.clone() }
            }
        }
        if let Some(r) = rest(&liste) { p { class: "rest", "{r}" } }
    }
}

/// Ein Teil im Baum: Klick öffnet seine Ebene, der Pfeil klappt seine Kinder auf.
#[component]
fn Teilzeile(teil: TeilEintrag, ueber: Vec<Glied>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut ebene = fenster.ebene;
    let mut glieder = ueber;
    glieder.push(Glied {
        teil: teil.name.clone(),
        baustein: teil.baustein.clone(),
    });
    let ziel = Ebenenort::teil(glieder.clone());
    let offen = ziel.as_ref().is_some_and(|z| *z == ebene.read().ort);
    let auf = ebene.read().baum_auf.contains(&teil.pfad);
    let pfad = teil.pfad.clone();
    rsx! {
        li {
            div { class: "baum-zeile",
                if teil.kinder > 0 {
                    button {
                        r#type: "button",
                        class: "klappe",
                        title: t!("Teile darin zeigen", "Show parts inside"),
                        onclick: move |_| ebene.with_mut(|e| {
                            if !e.baum_auf.remove(&pfad) {
                                e.baum_auf.insert(pfad.clone());
                            }
                        }),
                        if auf { "▾" } else { "▸" }
                    }
                } else {
                    span { class: "klappe-platz" }
                }
                button {
                    r#type: "button",
                    class: if offen { "baum-eintrag offen" } else { "baum-eintrag" },
                    onclick: move |_| if let Some(z) = ziel.clone() { gehe_zu(fenster, z) },
                    span { class: "name", "{teil.name}" }
                    span { class: "baum-zusatz", "{teil.baustein}" }
                }
            }
            if auf {
                Teilkinder { pfad: teil.pfad.clone(), ueber: glieder }
            }
        }
    }
}

/// Die Kinder eines aufgeklappten Teils, erst jetzt aus `dienst`.
#[component]
fn Teilkinder(pfad: TeilPfad, ueber: Vec<Glied>) -> Element {
    let kinder = use_uebersicht(Some(pfad));
    let antwort = kinder.read();
    match &*antwort {
        Abfrage::Da(Some(Ok(u))) => rsx! { Teilliste { teile: u.teile.clone(), ueber } },
        Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
        Abfrage::Laeuft | Abfrage::Da(None) | Abfrage::Ausgefallen => rsx! {},
    }
}
