//! Die Spalte links: die Frage selbst. Oben die gespeicherten Fragen, dann die Größen mit
//! Rolle und Wert, die Punkte und die Nachweise.

use std::collections::HashMap;

use dioxus::prelude::*;
use protokoll::{
    Art, Befehl, GespeicherteFrage, GroesseInfo, GroesseName, Liste, PunktInfo, Rolle,
};

use super::abschnitt::Reiter;
use super::daten::{self, Angaben};
use super::lesen;
use super::zahlfeld::Zahlfeld;
use super::zustand::Rollenwahl;
use super::{Fragelage, Fragestand};
use crate::arbeit::{Abfrage, use_abfrage};
use crate::eingabe::{Umgerechnet, in_einheit};
use crate::feld::{Eingabefeld, Feldart};

/// „12 von 340 gezeigt“, wenn etwas fehlt.
fn rest<T>(l: &Liste<T>) -> Option<String> {
    (l.weggelassen() > 0).then(|| {
        t!(
            format!("{} von {} gezeigt", l.eintraege().len(), l.gesamt()),
            format!("{} of {} shown", l.eintraege().len(), l.gesamt())
        )
    })
}

/// Die Spalte links: die Frage (die Datei wählt die Kopfleiste).
#[component]
pub fn FrageSpalte() -> Element {
    rsx! { FrageInhalt {} }
}

/// Die Frage: gespeicherte Fragen, Größen, Punkte, Nachweise.
#[component]
fn FrageInhalt() -> Element {
    let lage = Fragelage::hole();
    let angaben = use_abfrage(
        move || {
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((o.ordner, daten::Gestalt::von(&s.frage), lage.ordnerstand()))
        },
        |k| k.map(daten::angaben),
    );
    let Some(stand) = lage.stand() else {
        return rsx! { p { class: "leer", {t!("Oben eine Datei wählen (Strg+O).", "Choose a file above (Ctrl+O).")} } };
    };
    let angaben = match &*angaben.read() {
        Abfrage::Da(Some(Ok(a))) => Some(a.clone()),
        Abfrage::Da(Some(Err(f))) => {
            return rsx! { p { class: "meldung fehler", "{f}" } };
        }
        Abfrage::Da(None) | Abfrage::Laeuft | Abfrage::Ausgefallen => None,
    };
    let mut spalte = lage.zustand().spalte;
    let reiter = spalte.read().reiter;
    let sucht = stand.vorgabe.ziel.is_some();
    rsx! {
        div { class: "frage",
            div { class: "spalten-reiter", role: "tablist",
                for (r, name, titel) in [
                    (Reiter::Frage, t!("Frage", "Question"), t!("Größen, Punkte, Nachweise und Zusätze der Frage", "Quantities, points, checks and extras of the question")),
                    (Reiter::Bestes, t!("Bestes", "Best"), t!("Werte suchen, bei denen ein Ziel am kleinsten oder größten wird und alle Nachweise gelten", "Search values at which a goal becomes smallest or largest and all checks hold")),
                ] {
                    button {
                        r#type: "button",
                        role: "tab",
                        class: if r == reiter { "aktiv" } else { "" },
                        "aria-selected": r == reiter,
                        title: titel,
                        onclick: move |_| spalte.with_mut(|s| s.reiter = r),
                        {name}
                        if r == Reiter::Bestes && sucht {
                            span { class: "reiter-marke", title: t!("Ein Ziel ist gesetzt", "A goal is set"), " •" }
                        }
                    }
                }
            }
            crate::ebene::leiste::Rueckmeldung {}
            match reiter {
                Reiter::Frage => rsx! {
                    Gespeicherte {}
                    Groessensuche {}
                    if let Some(a) = &angaben {
                        Groessentabelle { stand: stand.clone(), angaben: a.clone() }
                        Punkte { stand: stand.clone(), punkte: a.punkte.clone() }
                        super::diskret::WahlZeilen { stand: stand.clone(), auswahlen: a.auswahlen.clone() }
                    }
                    Nachweise { stand: stand.clone(), angaben: angaben.clone() }
                    super::zusatz::Zusaetze { stand: stand.clone() }
                },
                Reiter::Bestes => rsx! {
                    if let Some(a) = &angaben {
                        super::bestes::BestesEingabe { stand: stand.clone(), groessen: a.groessen.clone(), punkte: a.punkte.clone() }
                    } else {
                        p { class: "leer", {t!("Lese die Frage …", "Reading the question …")} }
                    }
                },
            }
        }
    }
}

/// Die gespeicherten Fragen der Datei: wechseln, speichern, zurück zur gespeicherten.
#[component]
fn Gespeicherte() -> Element {
    let lage = Fragelage::hole();
    let liste = use_abfrage(
        move || {
            let o = lage.offen()?;
            Some((o.ordner, o.datei, lage.ordnerstand()))
        },
        |k| k.map(daten::gespeicherte),
    );
    let mut formular = use_signal(|| false);
    let mut umbenennen = use_signal(|| false);
    let Some(stand) = lage.stand() else {
        return rsx! {};
    };
    let fragen: Vec<GespeicherteFrage> = match &*liste.read() {
        Abfrage::Da(Some(Ok(l))) => l.clone(),
        Abfrage::Da(Some(Err(_)) | None) | Abfrage::Laeuft | Abfrage::Ausgefallen => Vec::new(),
    };
    let geaendert = stand.geaendert(&fragen);
    let offen = stand
        .gespeichert
        .as_ref()
        .and_then(|n| fragen.iter().find(|f| &f.name == n))
        .cloned();
    let modell = stand.frage.modell.clone();
    let oeffne = {
        let fragen = fragen.clone();
        move |name: String| {
            let modell = modell.clone();
            match fragen.iter().find(|f| f.name == name) {
                Some(f) => {
                    let paare = f.abfrage.clone();
                    lage.aendere(move |s| *s = Fragestand::aus_paaren(modell, &paare, Some(name)));
                }
                None => lage.aendere(move |s| *s = Fragestand::leer(modell)),
            }
        }
    };
    let gewaehlt = stand.gespeichert.clone().unwrap_or_default();
    // Umbenennen und Entfernen nur für eine Frage, die es in der Datei gibt (nach
    // Rückgängig kann der gemerkte Name fehlen).
    let vorhanden = fragen.iter().any(|f| f.name == gewaehlt);
    rsx! {
        div { class: "gespeichert",
            div { class: "zeile",
                select {
                    class: "breit",
                    title: t!("Gespeicherte Fragen der Datei (Abschnitte „question“)", "Saved questions of the file (“question” sections)"),
                    value: "{gewaehlt}",
                    onchange: {
                        let oeffne = oeffne.clone();
                        move |e: Event<FormData>| oeffne(e.value())
                    },
                    option { value: "", {t!("— neue Frage —", "— new question —")} }
                    for f in fragen.iter() {
                        option {
                            key: "{f.name}",
                            value: "{f.name}",
                            selected: f.name == gewaehlt,
                            {match &f.beschreibung {
                                Some(b) => format!("{}: {b}", f.name),
                                None => f.name.clone(),
                            }}
                            if !f.stellbar { " ⚠" }
                        }
                    }
                }
                button {
                    r#type: "button",
                    disabled: stand.ist_leer(),
                    onclick: move |_| formular.set(!formular()),
                    {t!("speichern …", "save …")}
                }
                if vorhanden {
                    button {
                        r#type: "button",
                        class: "klein",
                        title: t!("Die gespeicherte Frage umbenennen", "Rename the saved question"),
                        onclick: move |_| umbenennen.set(!umbenennen()),
                        "✎"
                    }
                    button {
                        r#type: "button",
                        class: "klein",
                        title: t!("Die gespeicherte Frage aus der Datei entfernen (Strg+Z holt sie zurück)", "Remove the saved question from the file (Ctrl+Z brings it back)"),
                        onclick: {
                            let name = gewaehlt.clone();
                            move |_| {
                                let befehl = Befehl::Entfernen(vec![format!("frage:{name}")]);
                                lage.befehl(
                                    befehl,
                                    t!(
                                        format!("Frage „{name}“ entfernt (Strg+Z holt sie zurück)."),
                                        format!("Question “{name}” removed (Ctrl+Z brings it back).")
                                    ),
                                    move || lage.aendere(|s| s.gespeichert = None),
                                );
                            }
                        },
                        "✕"
                    }
                }
            }
            if umbenennen() && vorhanden {
                div { class: "zeile",
                    crate::feld::Umbenennfeld {
                        text: gewaehlt.clone(),
                        class: "breit",
                        onfertig: {
                            let alt = gewaehlt.clone();
                            move |neu: String| {
                                umbenennen.set(false);
                                let neu = neu.trim().replace(char::is_whitespace, "_");
                                if neu.is_empty() || neu == alt {
                                    return;
                                }
                                let befehl = Befehl::Umbenennen {
                                    element: format!("frage:{alt}"),
                                    neu: neu.clone(),
                                };
                                let text = t!(
                                    format!("Frage „{alt}“ heißt jetzt „{neu}“."),
                                    format!("Question “{alt}” is now “{neu}”.")
                                );
                                lage.befehl(befehl, text, move || lage.aendere(move |s| s.gespeichert = Some(neu)));
                            }
                        },
                        onabbruch: move |()| umbenennen.set(false),
                    }
                }
            }
            if geaendert == Some(true) {
                div { class: "zeile leise",
                    span { class: "geaendert", {t!("geändert", "changed")} }
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: {
                            let oeffne = oeffne.clone();
                            let g = gewaehlt.clone();
                            move |_| oeffne(g.clone())
                        },
                        {t!("zurück zur gespeicherten", "back to the saved one")}
                    }
                }
            }
            if let Some(f) = offen.filter(|f| !f.hindernisse.is_empty()) {
                Hindernisse { frage: f }
            }
            if formular() {
                Speichern { stand: stand.clone(), fragen: fragen.clone(), formular }
            }
        }
    }
}

/// Warum eine gespeicherte Frage nicht stellbar ist, mit den Korrekturen des Kerns.
#[component]
fn Hindernisse(frage: GespeicherteFrage) -> Element {
    let lage = Fragelage::hole();
    rsx! {
        ul { class: "hindernisse meldung fehler",
            for (i, h) in frage.hindernisse.iter().enumerate() {
                li { key: "{i}",
                    {t!(format!("Zeile {}: {}", h.zeile, h.text), format!("Line {}: {}", h.zeile, h.text))}
                    for (j, k) in h.korrekturen.iter().enumerate() {
                        button {
                            key: "{j}",
                            r#type: "button",
                            class: "klein",
                            onclick: {
                                let k = k.clone();
                                move |_| {
                                    let befehl = Befehl::Ersetzen {
                                        zeile: k.zeile,
                                        spalte: k.spalte,
                                        laenge: k.laenge,
                                        alt: k.alt.clone(),
                                        neu: k.neu.clone(),
                                    };
                                    lage.befehl(befehl, t!("Korrigiert.", "Corrected.").to_owned(), || {});
                                }
                            },
                            "{k.titel}"
                        }
                    }
                }
            }
        }
    }
}

/// Formular „Frage speichern“: Name, Beschreibung, Rückfrage vor dem Überschreiben.
#[component]
fn Speichern(stand: Fragestand, fragen: Vec<GespeicherteFrage>, formular: Signal<bool>) -> Element {
    let lage = Fragelage::hole();
    let vorgabe = stand.gespeichert.clone().unwrap_or_default();
    let alte = fragen
        .iter()
        .find(|f| f.name == vorgabe)
        .and_then(|f| f.beschreibung.clone())
        .unwrap_or_default();
    let name = use_signal(move || vorgabe);
    let beschreibung = use_signal(move || alte);
    let wort = name().trim().replace(char::is_whitespace, "_");
    let vergeben = fragen.iter().any(|f| f.name == wort);
    let mut speichere = move |ersetzen: bool| {
        let wort = name.peek().trim().replace(char::is_whitespace, "_");
        if wort.is_empty() {
            return;
        }
        let paare = lage.stand().map(|s| s.paare()).unwrap_or_default();
        let befehl = Befehl::FrageSpeichern {
            name: wort.clone(),
            beschreibung: beschreibung.peek().trim().to_owned(),
            abfrage: paare,
            ersetzen,
        };
        let w2 = wort.clone();
        lage.befehl(
            befehl,
            t!(
                format!("Frage „{wort}“ gespeichert."),
                format!("Question “{wort}” saved.")
            ),
            move || lage.aendere(|s| s.gespeichert = Some(w2)),
        );
        formular.set(false);
    };
    rsx! {
        div { class: "formular",
            label {
                {t!("Name (ein Wort)", "Name (one word)")}
                Eingabefeld { wert: name }
            }
            label {
                {t!("Beschreibung", "Description")}
                Eingabefeld { wert: beschreibung }
            }
            div { class: "zeile",
                if vergeben {
                    span { class: "leise", {t!(format!("„{wort}“ gibt es schon."), format!("“{wort}” already exists."))} }
                    button { r#type: "button", class: "primaer", onclick: move |_| speichere(true), {t!("überschreiben", "overwrite")} }
                } else {
                    button { r#type: "button", class: "primaer", disabled: wort.is_empty(), onclick: move |_| speichere(false), {t!("Frage speichern", "Save question")} }
                }
                button { r#type: "button", onclick: move |_| formular.set(false), {t!("abbrechen", "cancel")} }
            }
        }
    }
}

/// Eine Art für die Suche aus dem Wert der Auswahl.
fn art_aus(wert: &str) -> Option<Art> {
    match wert {
        "waehlbar" => Some(Art::Waehlbar),
        "abzudecken" => Some(Art::Abzudecken),
        "unsicher" => Some(Art::Unsicher),
        "folgt" => Some(Art::Folgt),
        _ => None,
    }
}

/// Größen suchen und aufnehmen.
#[component]
fn Groessensuche() -> Element {
    let lage = Fragelage::hole();
    let mut text = use_signal(String::new);
    let mut art = use_signal(|| None::<Art>);
    let treffer = use_abfrage(
        move || {
            let t = text();
            if t.trim().is_empty() {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((
                o.ordner,
                daten::suchanfrage(&s.frage, &t, art()),
                lage.ordnerstand(),
            ))
        },
        |k| k.map(daten::suche_groessen),
    );
    let mut nimm = move |g: GroesseName, rolle: Rolle| {
        lage.aendere(move |s| s.nimm_auf(g, rolle));
        text.set(String::new());
    };
    rsx! {
        div { class: "suche",
            div { class: "zeile",
                Eingabefeld {
                    wert: text,
                    art: Feldart::Suche,
                    class: "breit",
                    platzhalter: t!("Größe suchen: Name oder Beschreibung", "Search quantity: name or description"),
                }
                select {
                    title: t!("Nur Größen dieser Art", "Only quantities of this kind"),
                    onchange: move |e: Event<FormData>| art.set(art_aus(&e.value())),
                    option { value: "", {t!("jede Art", "any kind")} }
                    option { value: "waehlbar", {t!("wählbar", "choosable")} }
                    option { value: "unsicher", {t!("unsicher", "uncertain")} }
                    option { value: "abzudecken", {t!("abzudecken", "to cover")} }
                    option { value: "folgt", {t!("folgt", "follows")} }
                }
            }
            match &*treffer.read() {
                Abfrage::Da(Some(Ok(l))) => rsx! {
                    ul { class: "treffer",
                        for g in l.eintraege().iter().cloned() {
                            li { key: "{g.name}",
                                span { class: "treffer-name",
                                    if !g.beschreibung.is_empty() { "{g.beschreibung} " }
                                    span { class: "zeichen", "{g.name}" }
                                }
                                button {
                                    r#type: "button",
                                    class: "klein",
                                    title: t!("als gesucht aufnehmen: das will ich wissen", "add as sought: I want to know this"),
                                    onclick: {
                                        let n = g.name.clone();
                                        move |_| nimm(n.clone(), Rolle::Gesucht)
                                    },
                                    {t!("gesucht", "sought")}
                                }
                                button {
                                    r#type: "button",
                                    class: "klein",
                                    title: t!("als bekannt aufnehmen: das steht fest", "add as known: this is fixed"),
                                    onclick: {
                                        let n = g.name.clone();
                                        move |_| nimm(n.clone(), Rolle::Bekannt(String::new()))
                                    },
                                    {t!("bekannt", "known")}
                                }
                            }
                        }
                        if l.eintraege().is_empty() {
                            li { class: "leise", {t!("Keine passende Größe.", "No matching quantity.")} }
                        }
                    }
                    if let Some(r) = rest(l) { p { class: "rest", "{r}" } }
                },
                Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
                Abfrage::Da(None) | Abfrage::Laeuft | Abfrage::Ausgefallen => rsx! {},
            }
        }
    }
}

/// Die Größen der Frage mit Rolle und Wert.
#[component]
fn Groessentabelle(stand: Fragestand, angaben: Angaben) -> Element {
    let lage = Fragelage::hole();
    // Meldungen zur Einheit je Größe (nach dem Verlassen des Felds).
    let mut einheitfehler = use_signal(HashMap::<GroesseName, String>::new);
    let mut zu_gruppen = use_signal(std::collections::HashSet::<String>::new);
    let fehler = lage.fehler();
    let gute = lage.gute();
    if stand.frage.groessen.is_empty() {
        return rsx! {
            p { class: "rest",
                {t!("Noch keine Größe in der Frage. Oben suchen und aufnehmen: was du wissen willst als gesucht, was feststeht als bekannt mit Wert.", "No quantity in the question yet. Search above and add: what you want to know as sought, what is fixed as known with a value.")}
            }
        };
    }
    let antwortwert = |g: &GroesseName| -> Option<f64> {
        gute.as_ref()?
            .mit_zahl()
            .find(|e| &e.gesucht == g)
            .map(|e| e.wert)
    };
    // Gruppen je Teil (sobald eine Größe in einem Teil steht): Kopf vor der ersten Größe
    // jeder Gruppe, zugeklappte Gruppen ohne ihre Größen.
    let alle_gruppen = super::gruppen::gruppen(&stand);
    let gruppiert = super::gruppen::gruppiert(&alle_gruppen);
    let zu = zu_gruppen.read().clone();
    let zeilen: Vec<(Option<String>, Option<protokoll::Eintrag>)> = alle_gruppen
        .iter()
        .flat_map(|gr| {
            let kopf = gruppiert.then(|| (Some(gr.clone()), None));
            let eintraege: Vec<(Option<String>, Option<protokoll::Eintrag>)> =
                if gruppiert && zu.contains(gr) {
                    Vec::new()
                } else {
                    stand
                        .frage
                        .groessen
                        .iter()
                        .filter(|e| super::gruppen::gruppe_von(e.groesse.als_str()) == gr.as_str())
                        .map(|e| (None, Some(e.clone())))
                        .collect()
                };
            kopf.into_iter().chain(eintraege)
        })
        .collect();
    rsx! {
        div { class: "groessen",
            for (kopf, eintrag) in zeilen {
                if let Some(gr) = kopf {
                    super::gruppen::Gruppenkopf {
                        key: "gruppe:{gr}",
                        gruppe: gr.clone(),
                        stand: stand.clone(),
                        punkte: angaben.punkte.clone(),
                        zu: zu.contains(&gr),
                        onumklappen: move |()| {
                            let gr = gr.clone();
                            zu_gruppen.with_mut(|z| if !z.remove(&gr) { z.insert(gr); });
                        },
                    }
                }
                if let Some(e) = eintrag {
                {
                    let info = angaben.groesse(&e.groesse).cloned();
                    let wahl = stand.wahl(&e.groesse).unwrap_or_else(|| Rollenwahl::von(&e.rolle));
                    let spanne = stand.bereich(&e.groesse).cloned();
                    let falsch = fehler.as_ref().is_some_and(|f| f.betrifft_groesse(&e.groesse));
                    let vorschlag = antwortwert(&e.groesse).map(|x| format!("{x}"));
                    let berechnet = match wahl {
                        Rollenwahl::Gesucht => antwortwert(&e.groesse).map(|x| lesen::wert_text(x, info.as_ref())),
                        Rollenwahl::Bekannt | Rollenwahl::Bereich | Rollenwahl::Frei => None,
                    };
                    let g = e.groesse.clone();
                    let meldung = einheitfehler.read().get(&g).cloned();
                    let klasse = match (wahl, falsch) {
                        (_, true) => "groesse falsch",
                        (Rollenwahl::Gesucht, false) => "groesse gesucht",
                        (Rollenwahl::Bekannt, false) => "groesse bekannt",
                        (Rollenwahl::Frei, false) => "groesse frei",
                        (Rollenwahl::Bereich, false) => "groesse bekannt spannweite",
                    };
                    let grenzen = info.as_ref().and_then(|i| i.bereich);
                    rsx! {
                        div { key: "{g}", class: klasse,
                            div { class: "groesse-kopf",
                                span { class: "groesse-name",
                                    Benennung { name: g.clone(), info: info.clone() }
                                }
                                button {
                                    r#type: "button",
                                    class: "klappe",
                                    title: t!("aus der Frage nehmen", "remove from the question"),
                                    onclick: {
                                        let g = g.clone();
                                        move |_| {
                                            let g = g.clone();
                                            einheitfehler.write().remove(&g);
                                            lage.aendere(move |s| s.entferne(&g));
                                        }
                                    },
                                    "✕"
                                }
                            }
                            div { class: "groesse-zeile",
                                select {
                                    class: "rolle",
                                    value: wahl.kennwort(),
                                    onchange: {
                                        let g = g.clone();
                                        move |ev: Event<FormData>| {
                                            let Some(neu) = Rollenwahl::aus_kennwort(&ev.value()) else { return; };
                                            let (g, v) = (g.clone(), vorschlag.clone());
                                            lage.aendere(move |s| {
                                                s.setze_rolle(&g, neu, v);
                                                s.belege_spanne(&g, grenzen);
                                            });
                                        }
                                    },
                                    for r in Rollenwahl::ALLE {
                                        option { value: r.kennwort(), selected: r == wahl, "{r.name()}" }
                                    }
                                }
                                match &e.rolle {
                                    Rolle::Bekannt(w) => rsx! {
                                        Wertfeld { name: g.clone(), text: w.clone(), info: info.clone(), einheitfehler }
                                    },
                                    Rolle::Gesucht => rsx! {
                                        span { class: "berechnet", {berechnet.unwrap_or_default()} }
                                    },
                                    Rolle::Frei => rsx! {},
                                }
                            }
                            if let Rolle::Bekannt(w) = &e.rolle {
                                super::schieber::Schieber { name: g.clone(), text: w.clone(), info: info.clone() }
                            }
                            if let Some(b) = spanne {
                                Spannenfeld { name: g.clone(), von: b.von, bis: b.bis, info: info.clone(), einheitfehler }
                            }
                            if wahl == Rollenwahl::Bekannt {
                                {
                                    let bereich = lesen::bereich_text(info.as_ref().and_then(|i| i.bereich), info.as_ref().map_or("", |i| i.einheit.as_str()));
                                    rsx! { if !bereich.is_empty() { div { class: "bereich leise", "{bereich}" } } }
                                }
                            }
                            if let Some(m) = meldung { div { class: "feldmeldung", "{m}" } }
                        }
                    }
                }
                }
            }
        }
    }
}

/// Die Spanne einer Größe über einem Bereich: von … bis …, beim Verlassen in die Einheit
/// der Größe umgerechnet. Leer heißt: der Bereich im Modell.
#[component]
fn Spannenfeld(
    name: GroesseName,
    von: String,
    bis: String,
    info: Option<GroesseInfo>,
    einheitfehler: Signal<HashMap<GroesseName, String>>,
) -> Element {
    let lage = Fragelage::hole();
    let einheit = info.as_ref().map(|i| i.einheit.clone()).unwrap_or_default();
    // Außerhalb der Bearbeitung in handlicher Einheit, wie das Wertfeld.
    let feld = |oben: bool, text: String| {
        let (name, einheit) = (name.clone(), einheit.clone());
        let name2 = name.clone();
        let handlich = super::lesen::handlich(&text, &einheit);
        rsx! {
            Zahlfeld {
                class: "wertfeld spanne",
                roh: text.clone(),
                handlich,
                titel: text,
                platzhalter: if oben { t!("bis", "to") } else { t!("von", "from") },
                oneingabe: move |t: String| {
                    let g = name.clone();
                    lage.aendere(move |s| s.setze_grenze(&g, oben, t));
                },
                onchange: move |t: String| match in_einheit(&t, &einheit) {
                    Umgerechnet::OhneEinheit => {
                        einheitfehler.write().remove(&name2);
                    }
                    Umgerechnet::Zahl(t) => {
                        einheitfehler.write().remove(&name2);
                        let g = name2.clone();
                        lage.aendere(move |s| s.setze_grenze(&g, oben, t));
                    }
                    Umgerechnet::Fehler(satz) => {
                        einheitfehler.write().insert(name2.clone(), satz);
                    }
                },
            }
        }
    };
    rsx! {
        div { class: "spannenzeile",
            title: t!("Die Frage läuft über diese Spanne; die übrigen Werkzeuge rechnen am Wert darüber.", "The question runs over this span; the other tools compute at the value above."),
            span { class: "leise", {t!("über", "over")} }
            {feld(false, von)}
            span { "…" }
            {feld(true, bis)}
        }
    }
}

/// Beschreibung vor Formelzeichen.
#[component]
fn Benennung(name: GroesseName, info: Option<GroesseInfo>) -> Element {
    let (beschreibung, zeichen) = lesen::benannt(&name, info.as_ref());
    rsx! {
        if !beschreibung.is_empty() { span { class: "beschreibung", "{beschreibung}" } }
        span { class: "zeichen", "{zeichen}" }
    }
}

/// Das Wertfeld einer bekannten Größe: Tippen rechnet gleich, beim Verlassen wird eine
/// Zahl mit Einheit (`3 mm`) in die Einheit der Größe umgerechnet.
#[component]
fn Wertfeld(
    name: GroesseName,
    text: String,
    info: Option<GroesseInfo>,
    einheitfehler: Signal<HashMap<GroesseName, String>>,
) -> Element {
    let lage = Fragelage::hole();
    let einheit = info.as_ref().map(|i| i.einheit.clone()).unwrap_or_default();
    let schoen = crate::format::einheit_schoen(&einheit);
    let leer = text.trim().is_empty();
    // Außerhalb der Bearbeitung in handlicher Einheit (50 kN statt 50000 N).
    let handlich = super::lesen::handlich(&text, &einheit);
    rsx! {
        div { class: "wertzeile",
            Zahlfeld {
                class: if leer { "wertfeld leer" } else { "wertfeld" },
                roh: text.clone(),
                handlich: handlich.clone(),
                titel: text.clone(),
                platzhalter: t!("Wert", "value"),
                oneingabe: {
                    let name = name.clone();
                    move |t: String| {
                        let g = name.clone();
                        lage.aendere(move |s| s.setze_wert(&g, t));
                    }
                },
                onchange: {
                    let (name, einheit) = (name.clone(), einheit.clone());
                    move |t: String| {
                        match in_einheit(&t, &einheit) {
                            Umgerechnet::OhneEinheit => {
                                einheitfehler.write().remove(&name);
                            }
                            Umgerechnet::Zahl(t) => {
                                einheitfehler.write().remove(&name);
                                let g = name.clone();
                                lage.aendere(move |s| s.setze_wert(&g, t));
                            }
                            Umgerechnet::Fehler(satz) => {
                                einheitfehler.write().insert(name.clone(), satz);
                            }
                        }
                    }
                },
            }
            if handlich.is_none() && !(einheit.is_empty() || einheit == "1") {
                span { class: "einheit", "{schoen}" }
            }
        }
    }
}

/// Die Punkte des Modells: übernehmen, Startpunkt, als Punkt speichern.
#[component]
fn Punkte(stand: Fragestand, punkte: Liste<PunktInfo>) -> Element {
    let lage = Fragelage::hole();
    let mut neu = use_signal(|| false);
    let mut punktname = use_signal(String::new);
    let start = stand.frage.start.clone();
    let startpunkt = start
        .as_ref()
        .and_then(|p| punkte.eintraege().iter().find(|x| &x.name == p))
        .cloned();
    let abweichend = startpunkt.as_ref().is_some_and(|p| stand.weicht_ab_von(p));
    let bekannte: Vec<(String, String)> = stand
        .frage
        .groessen
        .iter()
        .filter_map(|e| match &e.rolle {
            Rolle::Bekannt(w) if !w.trim().is_empty() => Some((e.groesse.to_string(), w.clone())),
            Rolle::Bekannt(_) | Rolle::Gesucht | Rolle::Frei => None,
        })
        .collect();
    let wahlen: Vec<(String, String)> = stand
        .frage
        .wahlen
        .iter()
        .map(|w| (w.auswahl.to_string(), w.zeile.to_string()))
        .collect();
    let rest_text = rest(&punkte);
    rsx! {
        super::abschnitt::Abschnitt {
            art: super::abschnitt::Art::Punkte,
            titel: t!("Punkte", "Points").to_owned(),
            anzahl: Some(punkte.gesamt()),
            div { class: "punkte",
                for p in punkte.eintraege().iter().cloned() {
                    button {
                        key: "{p.name}",
                        r#type: "button",
                        class: if start.as_ref() == Some(&p.name) { "klein aktiv" } else { "klein" },
                        title: t!("Werte und Wahlen des Punkts übernehmen; er wird Startpunkt", "Take over the point's values and picks; it becomes the start point"),
                        onclick: {
                            let p = p.clone();
                            move |_| {
                                let p = p.clone();
                                lage.aendere(move |s| s.uebernimm_punkt(&p));
                            }
                        },
                        {t!(format!("übernehmen: {}", p.name), format!("take over: {}", p.name))}
                    }
                }
                if let Some(r) = rest_text { span { class: "rest", "{r}" } }
            }
            p { class: "leise",
                match &start {
                    Some(p) => t!(format!("Startwerte aus Punkt {p}"), format!("Start values from point {p}")),
                    None => t!("Startwerte wählt der Kern (Bereichsmitte, sonst 1)", "The core picks start values (middle of range, else 1)").to_owned(),
                }
                if start.is_some() {
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| lage.aendere(|s| s.frage.start = None),
                        {t!("ohne Startpunkt", "without start point")}
                    }
                }
            }
            if let (true, Some(p)) = (abweichend, startpunkt) {
                p { class: "leise",
                    {t!(format!("abweichend von Punkt {}", p.name), format!("differs from point {}", p.name))}
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| {
                            let p = p.clone();
                            lage.aendere(move |s| s.uebernimm_punkt(&p));
                        },
                        {t!("zurück zum Punkt", "back to the point")}
                    }
                }
            }
            if !neu() {
                    button {
                        r#type: "button",
                        class: "klein",
                        disabled: bekannte.is_empty(),
                        title: t!("Die bekannten Werte und Wahlen als neuen Punkt in die Datei schreiben", "Write the known values and picks as a new point into the file"),
                        onclick: move |_| {
                            punktname.set(String::new());
                            neu.set(true);
                        },
                        {t!("als Punkt speichern …", "save as point …")}
                    }
            } else {
                    div { class: "zeile",
                        Eingabefeld {
                            wert: punktname,
                            platzhalter: t!("Name des Punkts", "Name of the point"),
                            fokus: true,
                        }
                        button {
                            r#type: "button",
                            class: "primaer",
                            onclick: move |_| {
                                let name = punktname.peek().trim().replace(char::is_whitespace, "_");
                                let befehl = Befehl::PunktAnlegen {
                                    name: name.clone(),
                                    werte: bekannte.clone(),
                                    wahlen: wahlen.clone(),
                                    ersetzen: false,
                                };
                                lage.befehl(befehl, t!("Punkt gespeichert.", "Point saved.").to_owned(), || {});
                                neu.set(false);
                            },
                            {t!("speichern", "save")}
                        }
                        button { r#type: "button", onclick: move |_| neu.set(false), {t!("abbrechen", "cancel")} }
                    }
            }
        }
    }
}

/// Die Nachweise der Frage: gewählte mit ✕, darunter suchen und aufnehmen.
#[component]
fn Nachweise(stand: Fragestand, angaben: Option<Angaben>) -> Element {
    let lage = Fragelage::hole();
    let mut text = use_signal(String::new);
    let mut alle = use_signal(|| false);
    let treffer = use_abfrage(
        move || {
            let t = text();
            if t.trim().is_empty() && !alle() {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((
                o.ordner,
                daten::suchanfrage(&s.frage, &t, None),
                lage.ordnerstand(),
            ))
        },
        |k| k.map(daten::suche_nachweise),
    );
    // Nachweise, die sich mit der Frage zusätzlich auswerten lassen: ein Klick nimmt sie auf
    // (die alte Oberfläche nahm sie bei jeder neuen Gestalt von selbst auf; hier ändert sich
    // die Frage nur auf Klick).
    let passend = use_abfrage(
        move || {
            let s = lage.stand()?;
            let fragt = s
                .frage
                .groessen
                .iter()
                .any(|e| e.rolle == protokoll::Rolle::Gesucht);
            if !fragt && s.frage.nachweise.is_empty() {
                return None;
            }
            Some((lage.offen()?.ordner, s.frage.clone(), lage.ordnerstand()))
        },
        |k| k.map(daten::passende_nachweise),
    );
    let weitere: Vec<protokoll::BlockInfo> = match &*passend.read() {
        Abfrage::Da(Some(Ok(l))) => l
            .iter()
            .filter(|b| !stand.frage.nachweise.contains(b.name.name()))
            .cloned()
            .collect(),
        Abfrage::Da(Some(Err(_)) | None) | Abfrage::Laeuft | Abfrage::Ausgefallen => Vec::new(),
    };
    let formel = |n: &protokoll::BlockName| -> String {
        angaben
            .as_ref()
            .and_then(|a| a.nachweise.iter().find(|b| b.name.name() == n))
            .map(|b| b.formel.clone())
            .unwrap_or_default()
    };
    rsx! {
        super::abschnitt::Abschnitt {
            art: super::abschnitt::Art::Nachweise,
            titel: t!("Nachweise", "Checks").to_owned(),
            anzahl: Some(stand.frage.nachweise.len()),
            ul { class: "gewaehlt",
                for n in stand.frage.nachweise.iter().cloned() {
                    li { key: "{n}",
                        span { class: "zeichen", title: "{formel(&n)}", "{n}" }
                        button {
                            r#type: "button",
                            class: "klappe",
                            title: t!("aus der Frage nehmen", "remove from the question"),
                            onclick: {
                                let n = n.clone();
                                move |_| {
                                    let n = n.clone();
                                    lage.aendere(move |s| s.entferne_nachweis(&n));
                                }
                            },
                            "✕"
                        }
                    }
                }
            }
            if !weitere.is_empty() {
                div { class: "passend",
                    span { class: "leise", {t!("Lassen sich auswerten: ", "Can be evaluated: ")} }
                    for b in weitere.iter().cloned() {
                        button {
                            key: "{b.name}",
                            r#type: "button",
                            class: "klein",
                            title: "{b.formel}",
                            onclick: {
                                let n = b.name.name().clone();
                                move |_| {
                                    let n = n.clone();
                                    lage.aendere(move |s| s.nimm_nachweis(n));
                                }
                            },
                            "+ {b.name}"
                        }
                    }
                    if weitere.len() > 1 {
                        button {
                            r#type: "button",
                            class: "klein",
                            title: t!("alle diese Nachweise in die Frage", "all these checks into the question"),
                            onclick: {
                                let namen: Vec<protokoll::BlockName> = weitere.iter().map(|b| b.name.name().clone()).collect();
                                move |_| {
                                    let namen = namen.clone();
                                    lage.aendere(move |s| {
                                        for n in namen {
                                            s.nimm_nachweis(n);
                                        }
                                    });
                                }
                            },
                            {t!("alle dazu", "add all")}
                        }
                    }
                }
            }
            div { class: "zeile",
                Eingabefeld {
                    wert: text,
                    art: Feldart::Suche,
                    class: "breit",
                    platzhalter: t!("Nachweis suchen: Name oder Formel", "Search check: name or formula"),
                }
                button {
                    r#type: "button",
                    class: if alle() { "klein aktiv" } else { "klein" },
                    onclick: move |_| alle.set(!alle()),
                    {t!("alle", "all")}
                }
            }
            match &*treffer.read() {
                Abfrage::Da(Some(Ok(l))) => rsx! {
                    ul { class: "treffer",
                        for b in l.eintraege().iter().cloned() {
                            li { key: "{b.name}",
                                span { class: "treffer-name",
                                    span { class: "zeichen", "{b.name}" }
                                    span { class: "leise formel", " {b.formel}" }
                                }
                                button {
                                    r#type: "button",
                                    class: "klein",
                                    onclick: {
                                        let n = b.name.name().clone();
                                        move |_| {
                                            let n = n.clone();
                                            lage.aendere(move |s| s.nimm_nachweis(n));
                                            text.set(String::new());
                                        }
                                    },
                                    {t!("aufnehmen", "add")}
                                }
                            }
                        }
                        if l.eintraege().is_empty() {
                            li { class: "leise", {t!("Kein passender Nachweis.", "No matching check.")} }
                        }
                    }
                    if let Some(r) = rest(l) { p { class: "rest", "{r}" } }
                },
                Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
                Abfrage::Da(None) | Abfrage::Laeuft | Abfrage::Ausgefallen => rsx! {},
            }
        }
    }
}
