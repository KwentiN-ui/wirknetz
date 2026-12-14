//! Die Dateien des Projekts: Liste mit Art und Meldungen, Filter, eine Datei öffnen, eine
//! neue anlegen oder eine umbenennen (Rechtsklick oder F2; ein Pfad mit `/` verschiebt sie,
//! `dienst` stellt jede `import`-Zeile um).
//! Gezeigt werden höchstens [`protokoll::HOECHSTENS`] Einträge mit der Gesamtzahl.

use dioxus::prelude::*;
use protokoll::{DateiEintrag, DateiPfad, Dateiart, Dateiliste, Liste};

use crate::arbeit::{Abfrage, use_abfrage};
use crate::feld::{Eingabefeld, Feldart};
use crate::fenster::Fensterzustand;
use crate::projekt::{OrdnerZeiger, waehle_datei};

/// Die Einträge des Modellordners, deren Pfad `filter` enthält (ohne Rücksicht auf Groß-
/// und Kleinschreibung), begrenzt. Dateien der Standardbibliothek (`@std/…`) zeigt die
/// Bibliothek in Bauen, nicht diese Liste.
#[must_use]
pub fn gefiltert<'a>(dateien: &'a [DateiEintrag], filter: &str) -> Liste<&'a DateiEintrag> {
    let filter = filter.trim().to_lowercase();
    Liste::aus(dateien.iter().filter(|d| {
        d.pfad.bibliothek().is_none()
            && (filter.is_empty() || d.pfad.als_str().to_lowercase().contains(&filter))
    }))
}

/// Der Pfad für eine neue Datei aus dem Eingetippten: ohne Endung kommt `.wn` dazu.
#[must_use]
pub fn mit_endung(name: &str) -> String {
    let mut pfad = name.trim().to_owned();
    if !pfad.is_empty() && !pfad.ends_with(protokoll::ENDUNG) {
        pfad.push_str(protokoll::ENDUNG);
    }
    pfad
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
    let filter = use_signal(String::new);
    // Die Zeile, die gerade umbenannt wird, und die mit offenem Menü.
    let mut umbenennen = use_signal(|| None::<DateiPfad>);
    let mut menue = use_signal(|| None::<DateiPfad>);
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
            Eingabefeld {
                wert: filter,
                class: "dateiwahl-filter",
                art: Feldart::Suche,
                platzhalter: t!("Dateien filtern", "Filter files"),
                fokus: fang,
                onkeydown: move |e: KeyboardEvent| {
                    // F2 benennt die offene Datei um (mit Filter: die erste, die er lässt).
                    if e.key() == Key::F2 {
                        e.prevent_default();
                        let ohne_filter = filter.read().trim().is_empty();
                        let ziel = match &*liste_signal.read() {
                            Abfrage::Da(Some(l)) => {
                                let gezeigt = gefiltert(&l.dateien, &filter.read());
                                let offen_da = fenster
                                    .projekt
                                    .peek()
                                    .offen()
                                    .and_then(|o| o.datei.clone())
                                    .filter(|d| gezeigt.eintraege().iter().any(|e| &e.pfad == d));
                                if ohne_filter { offen_da } else { None }
                                    .or_else(|| gezeigt.eintraege().first().map(|d| d.pfad.clone()))
                            }
                            Abfrage::Da(None) | Abfrage::Laeuft | Abfrage::Ausgefallen => None,
                        };
                        if ziel.is_some() {
                            menue.set(None);
                            umbenennen.set(ziel);
                        }
                    }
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
                    if umbenennen.read().as_ref() == Some(&d.pfad) {
                        li { key: "{d.pfad}", class: "dateiwahl-umbenennen-zeile",
                            Umbenennen { von: d.pfad.clone(), fertig: move |()| umbenennen.set(None) }
                        }
                    } else {
                        li {
                            key: "{d.pfad}",
                            class: if offen.as_ref() == Some(&d.pfad) { "dateiwahl-zeile offen" } else { "dateiwahl-zeile" },
                            button {
                                r#type: "button",
                                title: match &d.art {
                                    Dateiart::Unlesbar { text } => text.clone(),
                                    Dateiart::Modell | Dateiart::Bibliothek => format!(
                                        "{}{}",
                                        d.pfad,
                                        t!(" · Rechtsklick oder F2: umbenennen, verschieben", " · Right-click or F2: rename, move")
                                    ),
                                },
                                onclick: {
                                    let pfad = d.pfad.clone();
                                    move |_| {
                                        menue.set(None);
                                        waehle_datei(fenster, pfad.clone());
                                        if let Some(g) = gewaehlt {
                                            g.call(());
                                        }
                                    }
                                },
                                oncontextmenu: {
                                    let pfad = d.pfad.clone();
                                    move |e: MouseEvent| {
                                        e.prevent_default();
                                        e.stop_propagation();
                                        menue.set(Some(pfad.clone()));
                                    }
                                },
                                onkeydown: {
                                    let pfad = d.pfad.clone();
                                    move |e: KeyboardEvent| {
                                        if e.key() == Key::F2 {
                                            e.prevent_default();
                                            e.stop_propagation();
                                            menue.set(None);
                                            umbenennen.set(Some(pfad.clone()));
                                        }
                                    }
                                },
                                span { class: "dateiwahl-name", "{d.pfad}" }
                                span { class: if d.eigene_fehler > 0 { "fehlerzahl schlecht" } else { "fehlerzahl" }, {fehlertext(d)} }
                                span { class: "dateiwahl-art", {art(&d.art)} }
                            }
                            if menue.read().as_ref() == Some(&d.pfad) {
                                div { class: "kontextmenue dateiwahl-menue", role: "menu",
                                    oncontextmenu: move |e: MouseEvent| e.prevent_default(),
                                    button { r#type: "button",
                                        onclick: {
                                            let pfad = d.pfad.clone();
                                            move |_| {
                                                menue.set(None);
                                                waehle_datei(fenster, pfad.clone());
                                                if let Some(g) = gewaehlt {
                                                    g.call(());
                                                }
                                            }
                                        },
                                        span { {t!("Öffnen", "Open")} }
                                        kbd { "↵" }
                                    }
                                    button { r#type: "button",
                                        onclick: {
                                            let pfad = d.pfad.clone();
                                            move |_| {
                                                menue.set(None);
                                                umbenennen.set(Some(pfad.clone()));
                                            }
                                        },
                                        span { {t!("Umbenennen, verschieben …", "Rename, move …")} }
                                        kbd { "F2" }
                                    }
                                }
                            }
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
            if gezeigt.gesamt() == 0 && filter.read().trim().is_empty() && matches!(&*liste, Abfrage::Da(_)) {
                p { class: "rest", {t!("Keine .wn-Dateien im Ordner.", "No .wn files in the folder.")} }
            }
            NeueDatei { gewaehlt }
        }
    }
}

/// Das Namensfeld einer Zeile beim Umbenennen: vorbelegt mit dem Pfad, Enter benennt um
/// (ein Pfad mit `/` verschiebt), Esc oder Verlassen bricht ab. Ein Fehler (etwa „gibt es
/// schon“) steht darunter, das Feld bleibt offen.
#[component]
fn Umbenennen(von: DateiPfad, fertig: EventHandler<()>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = use_signal(|| von.to_string());
    let mut fehler = use_signal(|| None::<String>);
    let mut laeuft = use_signal(|| false);
    let los = {
        let von = von.clone();
        move || {
            if *laeuft.peek() {
                return;
            }
            let nach = mit_endung(&name.peek());
            if nach.is_empty() || nach == von.als_str() {
                fertig.call(());
                return;
            }
            laeuft.set(true);
            crate::aendern::datei_umbenennen(
                fenster,
                von.clone(),
                nach,
                Some(Box::new(move |grund: Option<String>| {
                    laeuft.set(false);
                    match grund {
                        None => fertig.call(()),
                        Some(g) => fehler.set(Some(g)),
                    }
                })),
            );
        }
    };
    rsx! {
        div { class: "dateiwahl-umbenennen",
            Eingabefeld {
                wert: name,
                fokus: true,
                class: "mono",
                titel: t!(
                    "Neuer Name; mit / in einen Ordner verschieben. Enter: umbenennen, Esc: abbrechen. Jede import-Zeile im Projekt zieht mit.",
                    "New name; use / to move into a folder. Enter: rename, Esc: cancel. Every import line in the project follows."
                ),
                onkeydown: {
                    let mut los = los.clone();
                    move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                los();
                            }
                            Key::Escape => {
                                // Nur das Umbenennen abbrechen, nicht die ganze Liste schließen.
                                e.prevent_default();
                                e.stop_propagation();
                                fertig.call(());
                            }
                            _ => {}
                        }
                    }
                },
            }
            button { r#type: "button", disabled: laeuft(), onclick: move |_| { let mut los = los.clone(); los(); },
                {t!("Umbenennen", "Rename")}
            }
            button { r#type: "button", class: "leise", onclick: move |_| fertig.call(()), "✕" }
        }
        if let Some(f) = fehler() {
            p { class: "meldung fehler", "{f}" }
        }
    }
}

/// Eine neue, leere Datei im Projekt anlegen und öffnen (Bauen, Bild der leeren Ebene: von
/// dort lässt sich alles anlegen, „Im Code beginnen“ steht daneben).
#[component]
fn NeueDatei(gewaehlt: Option<EventHandler<()>>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut name = use_signal(String::new);
    let mut fehler = use_signal(|| None::<String>);
    let anlegen = move || {
        let pfad = mit_endung(&name.peek());
        if pfad.is_empty() {
            return;
        }
        let Some(ordner) = fenster
            .projekt
            .peek()
            .offen()
            .map(|o| std::sync::Arc::clone(&o.projekt.ordner))
        else {
            return;
        };
        let mut f = fenster;
        let _ = dioxus::dioxus_core::spawn_forever(async move {
            let anfrage = protokoll::AnlegeAnfrage { pfad };
            match crate::arbeit::im_hintergrund(move || ordner.lege_an(&anfrage)).await {
                Some(Ok(a)) => {
                    fehler.set(None);
                    name.set(String::new());
                    f.stand.set(a.stand);
                    f.vorwahl.set(crate::fenster::Vorwahl::Bauen);
                    f.code.ansicht.set(crate::code::Mittelansicht::Ebene);
                    waehle_datei(f, a.pfad);
                    if let Some(g) = gewaehlt {
                        g.call(());
                    }
                }
                Some(Err(e)) => fehler.set(Some(e.to_string())),
                None => fehler.set(Some(
                    t!("Anlegen brach ab.", "Creating aborted.").to_owned(),
                )),
            }
        });
    };
    rsx! {
        div { class: "dateiwahl-neu",
            Eingabefeld {
                wert: name,
                platzhalter: t!("neue Datei, etwa lager.wn", "new file, e.g. bearing.wn"),
                titel: t!("Name der neuen Datei; ohne Endung kommt .wn dazu. Ordner mit /", "Name of the new file; without extension .wn is added. Folders with /"),
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Enter {
                        e.prevent_default();
                        anlegen();
                    }
                },
            }
            button {
                r#type: "button",
                disabled: name.read().trim().is_empty(),
                onclick: move |_| anlegen(),
                {t!("Anlegen", "Create")}
            }
        }
        if let Some(f) = fehler() {
            p { class: "meldung fehler", "{f}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neue_datei_bekommt_die_endung() {
        assert_eq!(mit_endung(" lager "), "lager.wn");
        assert_eq!(mit_endung("teile/lager.wn"), "teile/lager.wn");
        assert_eq!(mit_endung("  "), "");
    }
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
