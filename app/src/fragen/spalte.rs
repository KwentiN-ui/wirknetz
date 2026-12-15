//! Die Spalte links: die Frage selbst. Oben die gespeicherten Fragen, dann die Größen mit
//! Rolle und Wert, die Punkte und die Nachweise.

use dioxus::prelude::*;
use protokoll::{Befehl, GespeicherteFrage, Liste, PunktInfo, Rolle};

use super::abschnitt::{Abschnitt, Art};
use super::daten::{self, Angaben};
use super::{Fragelage, Fragestand};
use crate::arbeit::{Abfrage, use_abfrage};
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
    // Beim Wechsel nach Fragen: Verschwundenes aus der Frage nehmen.
    super::aufraeumen::use_beim_wechsel();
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
    // Die Angaben der Größen teilt die Suchleiste über der Antwort.
    use_effect(move || {
        let infos = match &*angaben.read() {
            Abfrage::Da(Some(Ok(a))) => a.groessen.clone(),
            _ => Vec::new(),
        };
        let mut ziel = lage.zustand().infos;
        if *ziel.peek() != infos {
            ziel.set(infos);
        }
    });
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
    // Zug am Griff der Größenliste: die ganze Spalte folgt dem Zeiger.
    let zug = use_signal(|| None::<super::groessenliste::Listenzug>);
    let faelle = stand.vorgabe.auslegungsfaelle.len();
    rsx! {
        div { class: if zug().is_some() { "frage zieht" } else { "frage" },
            Gespeicherte {}
            if let Some(z) = angaben.as_ref().and_then(|a| a.zeit.clone()) {
                super::zeit::Zeitzeile { stand: stand.clone(), zeit: z }
            }
            super::ziel::Zielzeile { stand: stand.clone(), angaben: angaben.clone() }
            super::groessenliste::Groessen { stand: stand.clone(), angaben: angaben.clone(), zug }
            if let Some(a) = &angaben {
                Punkte { stand: stand.clone(), punkte: a.punkte.clone() }
                super::tabellenkarten::Tabellenkarten { stand: stand.clone(), auswahlen: a.auswahlen.clone(), punkte: a.punkte.eintraege().to_vec() }
            }
            Nachweise { stand: stand.clone(), angaben: angaben.clone() }
            Abschnitt {
                art: Art::Auslegungsfaelle,
                titel: t!("Auslegungsfälle", "Design cases").to_owned(),
                anzahl: Some(faelle),
                standard: false,
                hinweis: t!("Weitere Auslegungsfälle für „Bestes suchen“: Die Nachweise gelten in allen.", "Further design cases for “Search best”: the checks hold in all of them.").to_owned(),
                if let Some(a) = &angaben {
                    super::bestes::Auslegungsfaelle { stand: stand.clone(), punkte: a.punkte.clone() }
                }
            }
            super::zusatz::Zusaetze { stand: stand.clone() }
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
    // „zurückholen“ nach „leeren“, solange die Frage an dieselbe Datei leer geblieben ist.
    let zurueck = stand.ist_leer()
        && stand.gespeichert.is_none()
        && lage
            .zustand()
            .geleert
            .read()
            .as_ref()
            .zip(lage.offen())
            .is_some_and(|((d, _), o)| *d == o.datei);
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
                if zurueck {
                    button {
                        r#type: "button",
                        class: "klein",
                        title: t!("Die Frage von vor dem Leeren zurückholen", "Bring back the question from before clearing"),
                        onclick: move |_| {
                            let mut geleert = lage.zustand().geleert;
                            if let Some((_, alt)) = geleert.take() {
                                lage.aendere(move |s| *s = alt);
                            }
                        },
                        {t!("↶ zurückholen", "↶ bring back")}
                    }
                } else {
                    button {
                        r#type: "button",
                        class: "klein",
                        disabled: stand.ist_leer() && stand.gespeichert.is_none(),
                        title: t!("Neue Frage: alle Größen, Nachweise und Wahlen heraus (zurückholen geht danach)", "New question: take out all quantities, checks and picks (you can bring it back afterwards)"),
                        onclick: {
                            let modell = stand.frage.modell.clone();
                            move |_| {
                                let modell = modell.clone();
                                let (Some(o), Some(alt)) = (lage.offen(), lage.stand_jetzt()) else {
                                    return;
                                };
                                let mut geleert = lage.zustand().geleert;
                                geleert.set(Some((o.datei, alt)));
                                lage.aendere(move |s| *s = Fragestand::leer(modell));
                            }
                        },
                        {t!("leeren", "clear")}
                    }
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
                daten::suchanfrage(&s.frage, &t),
                lage.ordnerstand(),
            ))
        },
        |k| k.map(daten::suche_nachweise),
    );
    // Nachweise, die sich mit der Frage zusätzlich auswerten lassen: ein Klick nimmt sie auf
    // (nicht von selbst: die Frage ändert sich nur auf Klick).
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
                for (gruppe, namen) in gruppiert(stand.frage.nachweise.clone(), |n: &protokoll::BlockName| n.to_string()) {
                    if let Some(g) = gruppe {
                        li { key: "{g}", class: "nachweisgruppe",
                            details {
                                summary {
                                    span { class: "zeichen", "{g}" }
                                    span { class: "leise", " · {namen.len()}" }
                                }
                                ul { class: "gewaehlt",
                                    for n in namen.iter().cloned() {
                                        li { key: "{n}",
                                            span { class: "zeichen", title: "{formel(&n)}", "{kurzer_name(&n)}" }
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
                            }
                            button {
                                r#type: "button",
                                class: "klappe",
                                title: t!("alle Zeilen aus der Frage nehmen", "remove all lines from the question"),
                                onclick: {
                                    let namen = namen.clone();
                                    move |_| {
                                        let namen = namen.clone();
                                        lage.aendere(move |s| {
                                            for n in &namen {
                                                s.entferne_nachweis(n);
                                            }
                                        });
                                    }
                                },
                                "✕"
                            }
                        }
                    } else {
                        for n in namen.iter().cloned() {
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
                }
            }
            if !weitere.is_empty() {
                div { class: "passend",
                    span { class: "leise", {t!("Lassen sich auswerten: ", "Can be evaluated: ")} }
                    for (gruppe, bloecke) in gruppiert(weitere.clone(), |b: &protokoll::BlockInfo| b.name.name().to_string()) {
                        if let Some(g) = gruppe {
                            details { key: "{g}", class: "nachweisgruppe",
                                summary {
                                    span { class: "zeichen", "{g}" }
                                    span { class: "leise", " · {bloecke.len()}" }
                                }
                                for b in bloecke.iter().cloned() {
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
                                        "+ {kurzer_name(b.name.name())}"
                                    }
                                }
                                button {
                                    r#type: "button",
                                    class: "klein",
                                    title: t!("Haken für alle Zeilen der Gruppe", "tick all lines of the group"),
                                    onclick: {
                                        let namen: Vec<protokoll::BlockName> = bloecke.iter().map(|b| b.name.name().clone()).collect();
                                        move |_| {
                                            let namen = namen.clone();
                                            lage.aendere(move |s| {
                                                for n in namen {
                                                    s.nimm_nachweis(n);
                                                }
                                            });
                                        }
                                    },
                                    {t!("✓ alle", "✓ all")}
                                }
                            }
                        } else {
                            for b in bloecke.iter().cloned() {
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

/// Teilt Nachweise nach Gruppen: Zeilen eines Blocks mit mehreren Zeilen heißen
/// `Gruppe: Zeile` und stehen unter ihrer Gruppe (`Some`), alle anderen einzeln (`None`).
/// Die Reihenfolge des ersten Auftretens bleibt.
fn gruppiert<T: Clone>(
    eintraege: Vec<T>,
    name: impl Fn(&T) -> String,
) -> Vec<(Option<String>, Vec<T>)> {
    let mut aus: Vec<(Option<String>, Vec<T>)> = Vec::new();
    for e in eintraege {
        let n = name(&e);
        let gruppe = n.split_once(": ").map(|(g, _)| g.to_owned());
        match gruppe {
            Some(g) => match aus
                .iter_mut()
                .find(|(k, _)| k.as_deref() == Some(g.as_str()))
            {
                Some((_, v)) => v.push(e),
                None => aus.push((Some(g), vec![e])),
            },
            None => match aus.iter_mut().find(|(k, _)| k.is_none()) {
                Some((_, v)) => v.push(e),
                None => aus.push((None, vec![e])),
            },
        }
    }
    aus
}

/// Der Zeilenname eines Nachweises `Gruppe: Zeile` ohne die Gruppe.
fn kurzer_name(n: &protokoll::BlockName) -> String {
    let t = n.to_string();
    t.split_once(": ").map_or(t.clone(), |(_, z)| z.to_owned())
}
