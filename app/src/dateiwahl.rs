//! Die Dateien des Projekts: Liste mit Art und Meldungen, Filter, eine Datei öffnen.
//! Gezeigt werden höchstens [`protokoll::HOECHSTENS`] Einträge mit der Gesamtzahl.

use dioxus::prelude::*;
use protokoll::{DateiEintrag, Dateiart, Dateiliste, Liste};

use crate::arbeit::{Abfrage, use_abfrage};
use crate::fenster::Fensterzustand;
use crate::projekt::{OrdnerZeiger, waehle_datei};

/// Die Einträge, deren Pfad `filter` enthält (ohne Rücksicht auf Groß- und Kleinschreibung),
/// begrenzt.
#[must_use]
pub fn gefiltert<'a>(dateien: &'a [DateiEintrag], filter: &str) -> Liste<&'a DateiEintrag> {
    let filter = filter.trim().to_lowercase();
    Liste::aus(
        dateien
            .iter()
            .filter(|d| filter.is_empty() || d.pfad.als_str().to_lowercase().contains(&filter)),
    )
}

/// Kurzer Name der Art.
fn art(a: &Dateiart) -> &'static str {
    match a {
        Dateiart::Modell => t!("Modell", "model"),
        Dateiart::Bibliothek => t!("Bibliothek", "library"),
        Dateiart::Unlesbar { .. } => t!("unlesbar", "unreadable"),
    }
}

/// Die Meldungen einer Datei als kurzer Text; leer ohne Meldungen.
#[must_use]
pub fn fehlertext(d: &DateiEintrag) -> String {
    match (d.eigene_fehler, d.folgefehler) {
        (0, 0) => String::new(),
        (e, 0) => format!("{e} {}", t!("Fehler", "errors")),
        (0, f) => format!("{f} {}", t!("Folgefehler", "follow-up errors")),
        (e, f) => format!(
            "{e} {} · {f} {}",
            t!("Fehler", "errors"),
            t!("Folgefehler", "follow-up")
        ),
    }
}

/// Die Dateiliste des offenen Projekts, neu bei jedem Stand.
#[must_use]
pub fn use_dateiliste() -> Signal<Abfrage<Option<Dateiliste>>> {
    let fenster = use_context::<Fensterzustand>();
    use_abfrage(
        move || {
            let ordner = fenster
                .projekt
                .read()
                .offen()
                .map(|o| OrdnerZeiger(std::sync::Arc::clone(&o.projekt.ordner)));
            (ordner, (fenster.stand)())
        },
        |(ordner, _)| ordner.map(|o| o.0.bestand().dateiliste()),
    )
}

/// Die Dateiliste: Filter oben, Zeilen darunter. `gewaehlt` hört, wenn eine Datei geöffnet
/// wurde (die Kopfleiste schließt dann ihre Liste); `fang` setzt den Filter beim Öffnen in
/// den Fokus.
#[component]
pub fn Dateiwahl(
    #[props(default)] gewaehlt: Option<EventHandler<()>>,
    #[props(default)] fang: bool,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let liste_signal = use_dateiliste();
    let mut filter = use_signal(String::new);
    let offen = fenster.projekt.read().offen().and_then(|o| o.datei.clone());
    let liste = liste_signal.read();
    let dateien = match &*liste {
        Abfrage::Da(Some(l)) => &l.dateien[..],
        Abfrage::Da(None) | Abfrage::Laeuft => &[],
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler", {t!("Dateiliste nicht lesbar", "File list unavailable")} } };
        }
    };
    let gezeigt = gefiltert(dateien, &filter.read());
    rsx! {
        div { class: "dateiwahl",
            input {
                class: "dateiwahl-filter",
                r#type: "search",
                placeholder: t!("Dateien filtern", "Filter files"),
                value: "{filter}",
                oninput: move |e| filter.set(e.value()),
                onmounted: move |e| async move {
                    if fang {
                        let _ = e.data().set_focus(true).await;
                    }
                },
                onkeydown: move |e| {
                    // Enter öffnet die erste Datei, die der Filter übrig lässt.
                    if e.key() == Key::Enter {
                        let erste = match &*liste_signal.read() {
                            Abfrage::Da(Some(l)) => gefiltert(&l.dateien, &filter.read())
                                .eintraege()
                                .first()
                                .map(|d| d.pfad.clone()),
                            Abfrage::Da(None) | Abfrage::Laeuft | Abfrage::Ausgefallen => None,
                        };
                        if let Some(pfad) = erste {
                            waehle_datei(fenster, pfad);
                            if let Some(g) = gewaehlt {
                                g.call(());
                            }
                        }
                    }
                },
            }
            ul { class: "dateiwahl-liste",
                for d in gezeigt.eintraege().iter().copied() {
                    li {
                        key: "{d.pfad}",
                        class: if offen.as_ref() == Some(&d.pfad) { "dateiwahl-zeile offen" } else { "dateiwahl-zeile" },
                        button {
                            r#type: "button",
                            title: match &d.art { Dateiart::Unlesbar { text } => text.clone(), Dateiart::Modell | Dateiart::Bibliothek => d.pfad.to_string() },
                            onclick: {
                                let pfad = d.pfad.clone();
                                move |_| {
                                    waehle_datei(fenster, pfad.clone());
                                    if let Some(g) = gewaehlt {
                                        g.call(());
                                    }
                                }
                            },
                            span { class: "dateiwahl-name", "{d.pfad}" }
                            span { class: if d.eigene_fehler > 0 { "fehlerzahl schlecht" } else { "fehlerzahl" }, {fehlertext(d)} }
                            span { class: "dateiwahl-art", {art(&d.art)} }
                        }
                    }
                }
            }
            if gezeigt.weggelassen() > 0 {
                p { class: "rest",
                    {format!("{} {} {}", gezeigt.eintraege().len(), t!("von", "of"), gezeigt.gesamt())}
                    {t!(" gezeigt; der Filter grenzt ein.", " shown; the filter narrows it down.")}
                }
            }
            if dateien.is_empty() && matches!(&*liste, Abfrage::Da(_)) {
                p { class: "rest", {t!("Keine .wn-Dateien im Ordner.", "No .wn files in the folder.")} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::DateiPfad;

    fn eintrag(pfad: &str) -> DateiEintrag {
        DateiEintrag {
            pfad: DateiPfad::neu(pfad).unwrap(),
            art: Dateiart::Modell,
            eigene_fehler: 0,
            folgefehler: 0,
        }
    }

    #[test]
    fn filter_ohne_gross_klein_und_begrenzt() {
        let viele: Vec<_> = (0..200).map(|i| eintrag(&format!("m{i}.wn"))).collect();
        let l = gefiltert(&viele, "");
        assert_eq!(l.eintraege().len(), protokoll::HOECHSTENS);
        assert_eq!(l.gesamt(), 200);
        let mit = [eintrag("Kran.wn"), eintrag("lager/welle.wn")];
        assert_eq!(gefiltert(&mit, " kRAN ").gesamt(), 1);
        assert_eq!(gefiltert(&mit, "lager/").gesamt(), 1);
    }
}
