//! Die Bibliothek links in Bauen (wie der Library Browser in OMEdit): alle Bausteine, die
//! sich in der offenen Ebene einsetzen lassen, nach Datei gruppiert, mit Symbolvorschau,
//! Beschreibung (Kommentarzeilen über `component`) und Suche. Ziehen eines Bausteins ins
//! Ebenenbild setzt ein Teil ein; `dienst` ergänzt dabei die Zeile, die die Datei holt.
//!
//! Das Ziehen ist reine Rechnung in Rust über Zeigerereignisse (kein HTML-Drag-and-drop,
//! damit es auch unter Dioxus Native geht): Der Druck auf einen Eintrag merkt den
//! Baustein ([`Bibliothekstand::zug`]); die Werkbank meldet jede Bewegung
//! ([`bewegt`]) und jedes Loslassen ([`ende`]); das Ebenenbild nimmt den Baustein beim
//! Loslassen über sich ab ([`abgelegt`]).
//!
//! Neben den Bausteinen stehen die Anschlussarten (`connector Flange … end`) mit runder
//! Marke in ihrer Farbe: Einsetzen (Ziehen, Doppelklick, Knopf) schreibt in der Ebene eines
//! Bausteins `port a: Flange` und holt die Art mit `import`.

use std::collections::HashSet;

use dioxus::prelude::*;
use protokoll::{Bausteinwahl, DateiPfad, Symbolbild};

use crate::ebene::aktion;
use crate::ebene::zeichnung::symbolformen;
use crate::fenster::Fensterzustand;
use crate::zeiger::ZIEH_SCHWELLE;

/// Welcher Reiter links in Bauen offen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Linksreiter {
    /// Der Baum der offenen Datei.
    #[default]
    Aufbau,
    /// Die Bausteine zum Einsetzen.
    Bibliothek,
}

/// Ein Baustein, der gerade gezogen wird.
#[derive(Debug, Clone, PartialEq)]
pub struct Bausteinzug {
    /// Der Baustein.
    pub wahl: Bausteinwahl,
    /// Wo der Druck begann (Fensterkoordinaten).
    ab: (f64, f64),
    /// Ob der Zeiger schon über die Schwelle ging (erst dann ist es ein Ziehen).
    pub aktiv: bool,
}

/// Zustand der Bibliothek je Fenster (überlebt den Sprachwechsel).
#[derive(Debug, Clone, PartialEq)]
pub struct Bibliothekstand {
    /// Offener Reiter links.
    pub reiter: Linksreiter,
    /// Suchtext.
    pub suche: String,
    /// Zugeklappte Dateigruppen.
    pub zu: HashSet<String>,
    /// Anschlüsse beim Einsetzen an gleichnamige Größen hängen.
    pub gleichnamige: bool,
    /// Der Baustein, der gerade gezogen wird.
    pub zug: Option<Bausteinzug>,
}

impl Default for Bibliothekstand {
    fn default() -> Self {
        Self {
            reiter: Linksreiter::default(),
            suche: String::new(),
            zu: HashSet::new(),
            gleichnamige: true,
            zug: None,
        }
    }
}

/// Eine Gruppe der Bibliothek: eine Datei und ihre Bausteine.
#[derive(Debug, Clone, PartialEq)]
pub struct Gruppe {
    /// Die Datei.
    pub datei: DateiPfad,
    /// Ob es die Datei der offenen Ebene ist.
    pub hier: bool,
    /// Die passenden Bausteine.
    pub bausteine: Vec<Bausteinwahl>,
}

/// Ob `w` zum Suchtext `suche` passt: jedes Wort kommt im Namen, der Beschreibung, den
/// Anschlüssen, dem Dateinamen oder (bei einer Anschlussart) den Gliedern oder dem Wort
/// „Anschlussart“ vor (ohne Groß und Klein).
#[must_use]
pub fn passt(w: &Bausteinwahl, suche: &str) -> bool {
    let glieder: Vec<String> = w
        .anschlussart
        .iter()
        .flatten()
        .map(|g| format!("{} {}", g.name, g.beschreibung))
        .collect();
    let art = if w.ist_anschlussart() {
        "anschlussart anschluss connector port"
    } else {
        ""
    };
    let heu = format!(
        "{} {} {} {} {} {art}",
        w.name,
        w.beschreibung,
        w.anschluesse.join(" "),
        w.aus.as_ref().map(ToString::to_string).unwrap_or_default(),
        glieder.join(" ")
    )
    .to_lowercase();
    suche
        .to_lowercase()
        .split_whitespace()
        .all(|wort| heu.contains(wort))
}

/// Die Bausteine nach Datei gruppiert: zuerst die Datei der Ebene (`hier`), dann die
/// übrigen nach Pfad; in jeder Gruppe erst die Anschlussarten, dann die Bausteine, je nach
/// Namen. Leere Gruppen fallen weg.
#[must_use]
pub fn gruppen(einsetzbar: &[Bausteinwahl], hier: &DateiPfad, suche: &str) -> Vec<Gruppe> {
    let mut gruppen: Vec<Gruppe> = Vec::new();
    for w in einsetzbar.iter().filter(|w| passt(w, suche)) {
        let datei = w.aus.clone().unwrap_or_else(|| hier.clone());
        let ist_hier = w.aus.is_none();
        match gruppen.iter_mut().find(|g| g.datei == datei) {
            Some(g) => g.bausteine.push(w.clone()),
            None => gruppen.push(Gruppe {
                datei,
                hier: ist_hier,
                bausteine: vec![w.clone()],
            }),
        }
    }
    gruppen.sort_by(|a, b| (!a.hier, &a.datei).cmp(&(!b.hier, &b.datei)));
    for g in &mut gruppen {
        g.bausteine.sort_by(|a, b| {
            (!a.ist_anschlussart(), &a.name).cmp(&(!b.ist_anschlussart(), &b.name))
        });
    }
    gruppen
}

/// Die Werkbank meldet eine Zeigerbewegung (Fensterkoordinaten).
pub fn bewegt(fenster: Fensterzustand, x: f64, y: f64) {
    let mut stand = fenster.bibliothek;
    let mut punkt = fenster.zugpunkt;
    let Some(z) = stand.peek().zug.clone() else {
        return;
    };
    if !z.aktiv {
        if (x - z.ab.0).hypot(y - z.ab.1) < ZIEH_SCHWELLE {
            return;
        }
        stand.with_mut(|s| {
            if let Some(z) = &mut s.zug {
                z.aktiv = true;
            }
        });
    }
    punkt.set(Some((x, y)));
}

/// Die Werkbank meldet das Loslassen (oder dass der Zeiger sie verlässt): Der Zug endet.
pub fn ende(fenster: Fensterzustand) {
    let mut stand = fenster.bibliothek;
    let mut punkt = fenster.zugpunkt;
    if stand.peek().zug.is_some() {
        stand.with_mut(|s| s.zug = None);
    }
    if punkt.peek().is_some() {
        punkt.set(None);
    }
}

/// Das Ebenenbild meldet ein Loslassen über sich: Läuft ein Zug, setzt es den Baustein ein
/// und gibt `true`.
#[must_use]
pub fn abgelegt(fenster: Fensterzustand, platz: Option<(i32, i32)>) -> bool {
    let zug = fenster.bibliothek.peek().zug.clone();
    match zug {
        Some(z) if z.aktiv => {
            let gleichnamige = fenster.bibliothek.peek().gleichnamige;
            ende(fenster);
            aktion::teil_anlegen(fenster, &z.wahl, gleichnamige, platz);
            true
        }
        _ => false,
    }
}

/// Ob gerade ein Baustein gezogen wird (über der Schwelle).
#[must_use]
pub fn zieht(fenster: &Fensterzustand) -> bool {
    fenster
        .bibliothek
        .read()
        .zug
        .as_ref()
        .is_some_and(|z| z.aktiv)
}

/// Das Symbol eines Bausteins für die Vorschau: sein eigenes oder ein Rahmen mit Namen.
fn vorschau(w: &Bausteinwahl) -> Symbolbild {
    w.symbol
        .clone()
        .filter(|s| !s.formen.is_empty())
        .unwrap_or_else(|| super::teilform::startsymbol(&w.anschluesse))
}

/// Die kleine Vorschau eines Symbols; für eine Anschlussart ihre runde Marke in der Farbe
/// der Art (hohl mit Fluss, wie ein offener Anschluss im Bild).
#[component]
fn Symbolvorschau(wahl: Bausteinwahl, gross: bool) -> Element {
    let (b, h) = if gross { (88, 70) } else { (40, 32) };
    // Farben als CSS-Variablen (hell/dunkel): darum `style`, SVG-Attribute kennen kein `var()`.
    if let Some(glieder) = &wahl.anschlussart {
        let farbe = crate::ebene::geometrie::artfarbe(wahl.name.als_str());
        let fluss = glieder.iter().any(|g| g.fluss);
        let fuellung = if fluss {
            "var(--grund)".to_owned()
        } else {
            farbe.clone()
        };
        return rsx! {
            svg { class: "bib-symbol bib-art", width: b, height: h, view_box: "-115 -95 230 190",
                line { x1: -100, y1: 0, x2: -45, y2: 0, style: "stroke: {farbe}", stroke_width: 10 }
                circle { cx: 0, cy: 0, r: 42, style: "fill: {fuellung}; stroke: {farbe}", stroke_width: 14 }
                circle { cx: 0, cy: 0, r: 12, style: "fill: {farbe}" }
            }
        };
    }
    let symbol = vorschau(&wahl);
    let name = wahl.name.to_string();
    rsx! {
        svg { class: "bib-symbol ebene-svg", width: b, height: h, view_box: "-115 -95 230 190",
            g { class: "symbol",
                {symbolformen(&symbol, &name, &name, None, protokoll::Drehung::default())}
                for (_, (x, y)) in symbol.plaetze.iter() {
                    circle { class: "bib-platz", cx: *x, cy: *y, r: 9 }
                }
            }
        }
    }
}

/// Der Reiter links in Bauen: Aufbau oder Bibliothek.
#[component]
pub fn Links() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut stand = fenster.bibliothek;
    let reiter = stand.read().reiter;
    rsx! {
        div { class: "reiter",
            for (r, name) in [(Linksreiter::Aufbau, t!("Aufbau", "Structure")), (Linksreiter::Bibliothek, t!("Bibliothek", "Library"))] {
                button {
                    r#type: "button",
                    class: if r == reiter { "aktiv" },
                    onclick: move |_| stand.with_mut(|s| s.reiter = r),
                    "{name}"
                }
            }
        }
        match reiter {
            Linksreiter::Aufbau => rsx! { super::baum::Baum {} },
            Linksreiter::Bibliothek => rsx! { Bibliothek {} },
        }
    }
}

/// Die Bibliothek: Suche, Gruppen je Datei, Einträge zum Ziehen.
#[component]
pub fn Bibliothek() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut stand = fenster.bibliothek;
    let suche = use_signal(|| stand.peek().suche.clone());
    use_effect(move || {
        let s = suche();
        if stand.peek().suche != s {
            stand.with_mut(|b| b.suche = s);
        }
    });
    let gewaehlt = use_signal(|| None::<String>);
    let ebene = fenster.ebene.read();
    let Some(bild) = ebene.gezeigt.as_ref() else {
        return rsx! {
            p { class: "leise", {t!("Erscheint, sobald das Bild einer Ebene offen ist.", "Appears once a level picture is open.")} }
        };
    };
    let kopf = &bild.0.kopf;
    let im_baustein = matches!(kopf.ebene, protokoll::Ebenenwahl::Baustein(_));
    let hier = kopf.datei.clone();
    let alle = kopf.einsetzbar.clone();
    drop(ebene);
    let s = stand.read();
    let suchtext = s.suche.clone();
    let zu = s.zu.clone();
    let gleichnamige = s.gleichnamige;
    let ziehend = s
        .zug
        .as_ref()
        .filter(|z| z.aktiv)
        .map(|z| z.wahl.name.to_string());
    drop(s);
    let gruppen = gruppen(&alle, &hier, &suchtext);
    let sucht = !suchtext.trim().is_empty();
    let leer = gruppen.is_empty();
    let sicht = super::bibliotheken::projektsicht(&fenster);
    let eingetragen: Vec<String> = sicht
        .as_ref()
        .map(|s| {
            s.datei
                .bibliotheken
                .iter()
                .map(|b| b.name.to_string())
                .collect()
        })
        .unwrap_or_default();
    let (bibliotheken, eigene) = nach_bibliothek(gruppen, &eingetragen);
    let menue = use_signal(|| None::<String>);
    let details = gewaehlt().and_then(|n| alle.iter().find(|w| w.name.als_str() == n).cloned());
    rsx! {
        div { class: "bibliothek",
            crate::feld::Eingabefeld { wert: suche, class: "bib-suche", platzhalter: t!("Bausteine und Anschlussarten suchen …", "Search components and connectors …") }
            if alle.is_empty() {
                p { class: "leise", {t!("Hier lässt sich kein Baustein einsetzen. Bausteine entstehen mit „Zu Baustein“ oder als `component` im Text; Dateien mit Bausteinen im Projektordner erscheinen hier.", "No component can be inserted here. Components come from “To component” or as `component` in the text; files with components in the project folder appear here.")} }
            } else if leer {
                p { class: "leise", {t!("Kein Baustein passt zur Suche.", "No component matches the search.")} }
            }
            div { class: "bib-gruppen",
                for b in bibliotheken {
                    {
                        let info = sicht.as_ref().and_then(|s| s.datei.bibliotheken.iter().find(|e| e.name.als_str() == b.name));
                        bibliotheksgruppe(&fenster, b, info, &zu, sucht, gewaehlt, ziehend.as_deref(), gleichnamige, menue)
                    }
                }
                for g in eigene {
                    {dateigruppe(&fenster, g, &zu, sucht, gewaehlt, ziehend.as_deref(), gleichnamige)}
                }
            }
            if let Some(sicht) = sicht {
                super::bibliotheken::Projektbibliotheken { sicht }
            }
            if let Some(w) = details {
                div { class: "bib-details",
                    Symbolvorschau { wahl: w.clone(), gross: true }
                    div { class: "bib-details-text",
                        div { class: "mono stark", "{w.name}" }
                        if w.ist_anschlussart() {
                            div { class: "leise klein", {t!("Anschlussart", "Connector kind")} }
                        }
                        if !w.beschreibung.is_empty() { p { class: "bib-beschreibung", "{w.beschreibung}" } }
                        if let Some(glieder) = &w.anschlussart {
                            {artglieder(glieder)}
                            p { class: "leise klein",
                                if im_baustein {
                                    {t!(format!("Einsetzen schreibt „port a: {}“ in diesen Baustein.", w.name), format!("Inserting writes “port a: {}” into this component.", w.name))}
                                } else {
                                    {t!("Für eigene Bausteine: In der Ebene eines Bausteins einsetzen (ziehen oder Knopf); dort entsteht „port a: …“ samt import-Zeile.", "For your own components: insert in a component's level (drag or button); that writes “port a: …” plus the import line.")}
                                }
                            }
                            if im_baustein {
                                button { r#type: "button", class: "haupt",
                                    onclick: {
                                        let w = w.clone();
                                        move |_| aktion::teil_anlegen(fenster, &w, gleichnamige, None)
                                    },
                                    {t!("Als Anschluss einsetzen", "Insert as connector")}
                                }
                            }
                        } else {
                            p { class: "leise klein",
                                {t!("Anschlüsse: ", "Ports: ")}
                                span { class: "mono", if w.anschluesse.is_empty() { "–" } else { {w.anschluesse.join(", ")} } }
                            }
                            button { r#type: "button", class: "haupt",
                                onclick: {
                                    let w = w.clone();
                                    move |_| aktion::teil_anlegen(fenster, &w, gleichnamige, None)
                                },
                                {t!("Einsetzen", "Insert")}
                            }
                        }
                    }
                }
            }
            label { class: "kreuz klein",
                input { r#type: "checkbox", checked: gleichnamige, onchange: move |e| stand.with_mut(|s| s.gleichnamige = e.checked()) }
                {t!(" Anschlüsse an gleichnamige Größen hängen", " Attach ports to quantities of the same name")}
            }
            p { class: "leise klein", {t!("Ins Bild ziehen setzt ein Teil ein; Doppelklick auch. Eine Anschlussart (runde Marke) wird in einem Baustein zum Anschluss.", "Drag into the picture to insert a part; double-click works too. A connector kind (round mark) becomes a port in a component.")} }
        }
    }
}

/// Klappt die Gruppe `schluessel` auf oder zu.
fn klappe(mut stand: Signal<Bibliothekstand>, schluessel: &str) {
    stand.with_mut(|s| {
        if !s.zu.remove(schluessel) {
            s.zu.insert(schluessel.to_owned());
        }
    });
}

/// Eine Bibliothek in der Liste: die Standardbibliothek oder eine aus `wirknetz.toml`, mit
/// ihren Dateien nach Bereich (erster Ordner unter `@name/`, leer für Dateien direkt darin).
#[derive(Debug, Clone, PartialEq)]
pub struct Bibliotheksgruppe {
    /// Der Name ohne `@`.
    pub name: String,
    /// Bereiche in der Reihenfolge der Pfade.
    pub bereiche: Vec<(String, Vec<Gruppe>)>,
}

impl Bibliotheksgruppe {
    fn anzahl(&self) -> usize {
        self.bereiche
            .iter()
            .flat_map(|(_, g)| g)
            .map(|g| g.bausteine.len())
            .sum()
    }
}

/// Teilt die Gruppen in Bibliotheken und die Dateien des Projekts. Die Reihenfolge: die
/// Standardbibliothek (wenn sie Bausteine hat), dann jede eingetragene Bibliothek in der
/// Reihenfolge von `wirknetz.toml` (auch ohne passenden Baustein, damit sie sich entfernen
/// lässt). Bausteine einer Bibliothek, die nicht (mehr) eingetragen ist, fallen weg.
#[must_use]
pub fn nach_bibliothek(
    gruppen: Vec<Gruppe>,
    eingetragen: &[String],
) -> (Vec<Bibliotheksgruppe>, Vec<Gruppe>) {
    let mut bibliotheken: Vec<Bibliotheksgruppe> = eingetragen
        .iter()
        .map(|n| Bibliotheksgruppe {
            name: n.clone(),
            bereiche: Vec::new(),
        })
        .collect();
    let mut eigene = Vec::new();
    for g in gruppen {
        let Some(name) = g.datei.bibliothek().map(ToOwned::to_owned) else {
            eigene.push(g);
            continue;
        };
        // Aus dem letzten guten Stand einer Datei, deren Bibliothek nicht mehr eingetragen
        // ist: nicht anbieten.
        if name != protokoll::STD_NAME && !eingetragen.contains(&name) {
            continue;
        }
        let bereich = g
            .datei
            .in_bibliothek()
            .split_once('/')
            .map(|(b, _)| b.to_owned())
            .unwrap_or_default();
        let bibliothek = if let Some(i) = bibliotheken.iter().position(|b| b.name == name) {
            i
        } else {
            bibliotheken.push(Bibliotheksgruppe {
                name,
                bereiche: Vec::new(),
            });
            bibliotheken.len() - 1
        };
        let Some(b) = bibliotheken.get_mut(bibliothek) else {
            continue;
        };
        match b.bereiche.iter_mut().find(|(x, _)| *x == bereich) {
            Some((_, liste)) => liste.push(g),
            None => b.bereiche.push((bereich, vec![g])),
        }
    }
    for b in &mut bibliotheken {
        b.bereiche.sort_by(|a, b| a.0.cmp(&b.0));
    }
    let rang = |b: &Bibliotheksgruppe| {
        if b.name == protokoll::STD_NAME {
            (0, 0)
        } else {
            (
                1,
                eingetragen
                    .iter()
                    .position(|n| *n == b.name)
                    .unwrap_or(usize::MAX),
            )
        }
    };
    bibliotheken.sort_by_key(rang);
    (bibliotheken, eigene)
}

/// Eine Bibliothek: Kopf mit Schloss und Namen, für eine eingetragene ein Menü (aus dem
/// Projekt entfernen, Ordner als Projekt öffnen), darunter Bereiche und Dateien.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "dieselben Zustände wie dateigruppe, durchgereicht; ein Kopf mit Menü und die Bereiche"
)]
fn bibliotheksgruppe(
    fenster: &Fensterzustand,
    b: Bibliotheksgruppe,
    info: Option<&protokoll::Projektbibliothek>,
    zu: &HashSet<String>,
    sucht: bool,
    gewaehlt: Signal<Option<String>>,
    ziehend: Option<&str>,
    gleichnamige: bool,
    mut menue: Signal<Option<String>>,
) -> Element {
    let fenster = *fenster;
    let stand = fenster.bibliothek;
    let schluessel = format!("@{}", b.name);
    let offen = sucht || !zu.contains(&schluessel);
    let anzahl = b.anzahl();
    let ist_std = b.name == protokoll::STD_NAME;
    let (titel, kopfname) = if ist_std {
        (
            t!(
                format!(
                    "Mitgeliefert mit wirknetz {}, schreibgeschützt; import \"@std/…\"",
                    env!("CARGO_PKG_VERSION")
                ),
                format!(
                    "Shipped with wirknetz {}, read-only; import \"@std/…\"",
                    env!("CARGO_PKG_VERSION")
                )
            ),
            t!("Standardbibliothek", "Standard library").to_owned(),
        )
    } else {
        let ordner = info.as_ref().map(|i| i.ordner.clone()).unwrap_or_default();
        (
            t!(
                format!("{ordner}\nschreibgeschützt; import \"@{}/…\"", b.name),
                format!("{ordner}\nread-only; import \"@{}/…\"", b.name)
            ),
            format!("@{}", b.name),
        )
    };
    let menue_offen = menue.read().as_deref() == Some(b.name.as_str());
    rsx! {
        div { key: "{schluessel}", class: if ist_std { "bib-gruppe bib-std" } else { "bib-gruppe bib-std bib-eigene" },
            div { class: "bib-datei-zeile",
                button { r#type: "button", class: "bib-datei bib-std-kopf", title: titel,
                    onclick: {
                        let k = schluessel.clone();
                        move |_| klappe(stand, &k)
                    },
                    span { class: "klappe-zeichen", if offen { "▾" } else { "▸" } }
                    span { class: "schloss", "🔒" }
                    span { class: "name", "{kopfname}" }
                    span { class: "baum-zusatz", "{anzahl}" }
                }
                if let Some(i) = info.cloned() {
                    button { r#type: "button", class: "bib-menue-knopf klein",
                        title: t!("Bibliothek: entfernen oder als Projekt öffnen", "Library: remove or open as project"),
                        onclick: {
                            let n = b.name.clone();
                            move |_| {
                                let jetzt = menue.peek().clone();
                                menue.set(if jetzt.as_deref() == Some(n.as_str()) { None } else { Some(n.clone()) });
                            }
                        },
                        "⋯"
                    }
                    if menue_offen {
                        div { class: "bib-menue",
                            button { r#type: "button", class: "klein",
                                title: t!("Nur der Eintrag in wirknetz.toml fällt weg; die Dateien bleiben", "Only the entry in wirknetz.toml goes; the files stay"),
                                onclick: {
                                    let n = i.name.clone();
                                    move |_| {
                                        menue.set(None);
                                        super::bibliotheken::trage_aus(fenster, &n);
                                    }
                                },
                                {t!("Aus dem Projekt entfernen", "Remove from project")}
                            }
                            button { r#type: "button", class: "klein",
                                title: i.ordner.clone(),
                                onclick: {
                                    let o = i.ordner.clone();
                                    move |_| {
                                        menue.set(None);
                                        super::bibliotheken::als_projekt(fenster, &o);
                                    }
                                },
                                {t!("Ordner als Projekt öffnen", "Open folder as project")}
                            }
                        }
                    }
                }
            }
            if offen {
                if b.bereiche.is_empty() && !ist_std {
                    p { class: "leise klein bib-unter",
                        {t!("Keine Bausteine, die sich hier einsetzen lassen.", "No components that can be inserted here.")}
                    }
                }
                for (bereich, dateien) in b.bereiche {
                    {
                        let k = format!("{schluessel}/{bereich}");
                        let bereich_offen = sucht || !zu.contains(&k);
                        let anzahl: usize = dateien.iter().map(|g| g.bausteine.len()).sum();
                        rsx! {
                            div { key: "{k}", class: "bib-unter",
                                if !bereich.is_empty() {
                                    button { r#type: "button", class: "bib-datei bib-bereich",
                                        onclick: {
                                            let k = k.clone();
                                            move |_| klappe(stand, &k)
                                        },
                                        span { class: "klappe-zeichen", if bereich_offen { "▾" } else { "▸" } }
                                        span { class: "name", "{bereich}" }
                                        span { class: "baum-zusatz", "{anzahl}" }
                                    }
                                }
                                if bereich_offen || bereich.is_empty() {
                                    div { class: if bereich.is_empty() { "" } else { "bib-unter" },
                                        for g in dateien {
                                            {dateigruppe(&fenster, g, zu, sucht, gewaehlt, ziehend, gleichnamige)}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Eine Datei mit ihren Bausteinen; eine Datei der Bibliothek zeigt nur ihren Namen und
/// bietet „Beispiel öffnen“.
fn dateigruppe(
    fenster: &Fensterzustand,
    g: Gruppe,
    zu: &HashSet<String>,
    sucht: bool,
    gewaehlt: Signal<Option<String>>,
    ziehend: Option<&str>,
    gleichnamige: bool,
) -> Element {
    let fenster = *fenster;
    let stand = fenster.bibliothek;
    let schluessel = g.datei.to_string();
    let offen = sucht || !zu.contains(&schluessel);
    let in_bibliothek = g.datei.bibliothek().is_some();
    // In der Bibliothek steht der Ordner schon darüber: nur der Name der Datei.
    let name = if in_bibliothek {
        g.datei
            .in_bibliothek()
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .trim_end_matches(protokoll::ENDUNG)
            .to_owned()
    } else {
        g.datei.to_string()
    };
    let titel = if g.hier {
        t!(
            format!("{name} (diese Datei)"),
            format!("{name} (this file)")
        )
    } else {
        name
    };
    let hinweis = if g.hier {
        t!("Bausteine dieser Datei", "Components of this file").to_owned()
    } else if in_bibliothek {
        t!(
            format!(
                "{}: Beim Einsetzen kommt die Zeile dazu, die diese Datei holt",
                g.datei
            ),
            format!(
                "{}: Inserting adds the line that imports this file",
                g.datei
            )
        )
    } else {
        t!(
            "Beim Einsetzen kommt die Zeile dazu, die diese Datei holt",
            "Inserting adds the line that imports this file"
        )
        .to_owned()
    };
    let anzahl = g.bausteine.len();
    let datei = g.datei.clone();
    rsx! {
        div { key: "{schluessel}", class: "bib-gruppe",
            div { class: "bib-datei-zeile",
                button { r#type: "button", class: "bib-datei", title: hinweis,
                    onclick: {
                        let k = schluessel.clone();
                        move |_| klappe(stand, &k)
                    },
                    span { class: "klappe-zeichen", if offen { "▾" } else { "▸" } }
                    span { class: "name", "{titel}" }
                    span { class: "baum-zusatz", "{anzahl}" }
                }
                if in_bibliothek {
                    button { r#type: "button", class: "bib-oeffnen klein",
                        title: t!("Öffnet die Datei schreibgeschützt: Bausteine, Beispielmodell und Fragen", "Opens the file read-only: components, example model and questions"),
                        onclick: move |_| super::standard::oeffne(fenster, datei.clone()),
                        {t!("Beispiel öffnen", "Open example")}
                    }
                }
            }
            if offen {
                for w in g.bausteine {
                    {eintrag(&fenster, &w, gewaehlt, ziehend, gleichnamige)}
                }
            }
        }
    }
}

/// Ein Eintrag der Bibliothek.
fn eintrag(
    fenster: &Fensterzustand,
    w: &Bausteinwahl,
    mut gewaehlt: Signal<Option<String>>,
    ziehend: Option<&str>,
    gleichnamige: bool,
) -> Element {
    let fenster = *fenster;
    let mut stand = fenster.bibliothek;
    let name = w.name.to_string();
    let erste = w.beschreibung.lines().next().unwrap_or_default().to_owned();
    let titel = if w.beschreibung.is_empty() {
        name.clone()
    } else {
        format!("{name}\n{}", w.beschreibung)
    };
    let mut klasse = String::from("bib-eintrag");
    if gewaehlt.read().as_deref() == Some(name.as_str()) {
        klasse.push_str(" gewaehlt");
    }
    if ziehend == Some(name.as_str()) {
        klasse.push_str(" zieht");
    }
    let anschluesse = w.anschluesse.len();
    let (zusatz, zusatz_titel) = match &w.anschlussart {
        Some(glieder) => (
            t!("Anschlussart", "connector").to_owned(),
            glieder
                .iter()
                .map(|g| {
                    let fluss = if g.fluss { "flow " } else { "" };
                    format!("{fluss}{} [{}]", g.name, g.einheit)
                })
                .collect::<Vec<_>>()
                .join(", "),
        ),
        None => (
            format!("{anschluesse} ⇄"),
            t!("Anschlüsse", "Ports").to_owned(),
        ),
    };
    rsx! {
        div { key: "{name}", class: klasse, role: "button", tabindex: 0, title: titel,
            onpointerdown: {
                let w = w.clone();
                move |e: PointerEvent| {
                    if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
                        return;
                    }
                    e.prevent_default();
                    let p = e.client_coordinates();
                    stand.with_mut(|s| s.zug = Some(Bausteinzug { wahl: w.clone(), ab: (p.x, p.y), aktiv: false }));
                }
            },
            onclick: {
                let n = name.clone();
                move |_| gewaehlt.set(Some(n.clone()))
            },
            ondoubleclick: {
                let w = w.clone();
                move |_| aktion::teil_anlegen(fenster, &w, gleichnamige, None)
            },
            onkeydown: {
                let w = w.clone();
                move |e: KeyboardEvent| {
                    if e.key() == Key::Enter {
                        aktion::teil_anlegen(fenster, &w, gleichnamige, None);
                    }
                }
            },
            Symbolvorschau { wahl: w.clone(), gross: false }
            div { class: "bib-text",
                div { class: "bib-kopf",
                    span { class: "mono name", "{name}" }
                    if w.speicher {
                        span { class: "bib-uhr", title: t!("Speicher: ändert sich über die Zeit (leitet einen Verlauf über Time ab); stationär eingeschwungen", "Storage: changes over time (differentiates a curve over Time); settled in steady state"), "◷" }
                    }
                    span { class: "baum-zusatz", title: zusatz_titel, "{zusatz}" }
                }
                if !erste.is_empty() { div { class: "bib-zeile leise", "{erste}" } }
            }
        }
    }
}

/// Die Glieder einer Anschlussart als kleine Tabelle: Name, Einheit, Fluss, Beschreibung.
fn artglieder(glieder: &[protokoll::Artglied]) -> Element {
    rsx! {
        table { class: "bib-glieder klein",
            for g in glieder.iter() {
                tr { key: "{g.name}",
                    td { class: "mono", if g.fluss { span { class: "leise", "flow " } } "{g.name}" }
                    td { class: "mono leise", "[{g.einheit}]" }
                    td { "{g.beschreibung}" }
                }
            }
        }
    }
}

/// Was dem Zeiger beim Ziehen folgt.
#[component]
pub fn Geist() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Some((x, y)) = (fenster.zugpunkt)() else {
        return rsx! {};
    };
    let Some(w) = fenster.bibliothek.peek().zug.clone().filter(|z| z.aktiv) else {
        return rsx! {};
    };
    rsx! {
        div { class: "bib-geist", style: "left: {x + 12.0}px; top: {y + 10.0}px;",
            Symbolvorschau { wahl: w.wahl.clone(), gross: false }
            span { class: "mono", "{w.wahl.name}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::BausteinName;

    fn wahl(name: &str, aus: Option<&str>, beschreibung: &str) -> Bausteinwahl {
        Bausteinwahl {
            name: BausteinName::neu(name),
            anschluesse: vec!["T".into(), "n".into()],
            aus: aus.map(|a| DateiPfad::neu(a).unwrap()),
            beschreibung: beschreibung.into(),
            symbol: None,
            anschlussart: None,
            speicher: false,
        }
    }

    #[test]
    fn anschlussarten_zuerst_und_ueber_glieder_suchbar() {
        let hier = DateiPfad::neu("m.wn").unwrap();
        let mut flange = wahl("Flange", Some("@std/mechanik/translation.wn"), "");
        flange.anschluesse.clear();
        flange.anschlussart = Some(vec![protokoll::Artglied {
            name: "F".into(),
            einheit: "N".into(),
            fluss: true,
            beschreibung: "Kraft in den Baustein".into(),
        }]);
        let alle = [
            wahl("Spring", Some("@std/mechanik/translation.wn"), ""),
            flange,
        ];
        let namen = |s: &str| -> Vec<String> {
            gruppen(&alle, &hier, s)
                .into_iter()
                .flat_map(|g| g.bausteine)
                .map(|w| w.name.to_string())
                .collect()
        };
        assert_eq!(namen(""), ["Flange", "Spring"]);
        assert_eq!(namen("kraft"), ["Flange"]);
        assert_eq!(namen("anschlussart"), ["Flange"]);
    }

    #[test]
    fn gruppen_nach_datei_diese_zuerst() {
        let hier = DateiPfad::neu("modell.wn").unwrap();
        let alle = [
            wahl("Welle", Some("b/lager.wn"), "Welle mit Lagern"),
            wahl("Zahnrad", None, ""),
            wahl("Lager", Some("b/lager.wn"), "Wälzlager nach Katalog"),
            wahl("Stufe", Some("a.wn"), "Stirnradstufe"),
        ];
        let g = gruppen(&alle, &hier, "");
        let namen: Vec<(String, Vec<String>)> = g
            .iter()
            .map(|g| {
                (
                    g.datei.to_string(),
                    g.bausteine.iter().map(|w| w.name.to_string()).collect(),
                )
            })
            .collect();
        assert_eq!(
            namen,
            vec![
                ("modell.wn".into(), vec!["Zahnrad".into()]),
                ("a.wn".into(), vec!["Stufe".into()]),
                ("b/lager.wn".into(), vec!["Lager".into(), "Welle".into()]),
            ]
        );
        assert!(g[0].hier && !g[1].hier);
    }

    #[test]
    fn bibliotheken_nach_bereich_std_zuerst() {
        let alle = [
            wahl("Feder", Some("@std/mechanik/translation.wn"), ""),
            wahl("Widerstand", Some("@std/elektrik/grundlagen.wn"), ""),
            wahl("Masse", Some("@std/mechanik/translation.wn"), ""),
            wahl("Lager", Some("lager.wn"), ""),
            wahl("Welle", None, ""),
            wahl("Ventil", Some("@werk/ventil.wn"), ""),
            wahl("Alt", Some("@ausgetragen/alt.wn"), ""),
        ];
        let hier = DateiPfad::neu("m.wn").unwrap();
        let (bibliotheken, eigene) =
            nach_bibliothek(gruppen(&alle, &hier, ""), &["leer".into(), "werk".into()]);
        let namen: Vec<&str> = bibliotheken.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(namen, ["std", "leer", "werk"]);
        let bereiche: Vec<&str> = bibliotheken[0]
            .bereiche
            .iter()
            .map(|(b, _)| b.as_str())
            .collect();
        assert_eq!(bereiche, ["elektrik", "mechanik"]);
        assert_eq!(bibliotheken[0].bereiche[1].1[0].bausteine.len(), 2);
        assert_eq!(bibliotheken[2].anzahl(), 1);
        assert!(bibliotheken[1].bereiche.is_empty());
        let dateien: Vec<&str> = eigene.iter().map(|g| g.datei.als_str()).collect();
        assert_eq!(dateien, ["m.wn", "lager.wn"]);
    }

    #[test]
    fn suche_ueber_name_beschreibung_und_datei() {
        let hier = DateiPfad::neu("modell.wn").unwrap();
        let alle = [
            wahl("Welle", Some("lager.wn"), "Welle mit Lagern"),
            wahl("Stufe", Some("getriebe.wn"), "Stirnradstufe"),
        ];
        let namen = |s: &str| -> Vec<String> {
            gruppen(&alle, &hier, s)
                .into_iter()
                .flat_map(|g| g.bausteine)
                .map(|w| w.name.to_string())
                .collect()
        };
        assert_eq!(namen("stirnrad"), vec!["Stufe".to_owned()]);
        assert_eq!(namen("LAGER welle"), vec!["Welle".to_owned()]);
        assert_eq!(namen("getriebe"), vec!["Stufe".to_owned()]);
        assert!(namen("kupplung").is_empty());
    }
}
