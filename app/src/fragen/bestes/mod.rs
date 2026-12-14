//! Bestes: die Suche nach den Werten optimierter Größen, bei denen ein Ziel am kleinsten
//! oder größten wird und alle Nachweise in allen Auslegungsfällen gelten. Links die Vorgabe
//! (Ziel, optimierte Größen mit Suchbereich, Auslegungsfälle, Knopf), in der Mitte der
//! Vorschlag über der Antwort. Gesucht wird nur auf Knopfdruck; der Kern startet von einem
//! Raster im Suchbereich und vom Arbeitspunkt. Nichts ändert sich, bis man den Vorschlag
//! übernimmt.

pub mod saetze;
pub mod vorgabe;

use dioxus::prelude::*;
use protokoll::{
    Auslegungsfall, Bereich, BestesAnfrage, BestesAntwort, BestesErgebnis, BestesFehler, Bindend,
    DateiPfad, GroesseInfo, GroesseName, Liste, Optimiert, PunktInfo, Rolle, Zielrichtung,
};

use super::{Fragelage, Fragestand, daten};
use crate::arbeit::{Abfrage, Rechnung, use_rechnung_in};
use crate::eingabe::{Umgerechnet, in_einheit};
use crate::format;

/// Ergebnis einer Suche mit der Anfrage, auf die es antwortet.
pub type Suchergebnis = Option<(BestesAnfrage, Result<BestesAntwort, BestesFehler>)>;

/// Zustand der Suche im Fenster.
#[derive(Clone, Copy)]
pub struct Bestesstand {
    /// Die Suche, die gezeigt werden soll (gesetzt vom Knopf), mit ihrer Datei.
    pub auftrag: Signal<Option<(DateiPfad, BestesAnfrage)>>,
    /// Ihr Ergebnis.
    pub rechnung: Rechnung<Suchergebnis>,
}

impl Bestesstand {
    /// Leer (kein Hook).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            auftrag: Signal::new(None),
            rechnung: Rechnung::neu(),
        }
    }
}

/// Rechnet die Suche im Hintergrund, solange ein Auftrag steht (ein Hook: im Bauteil der
/// Mitte rufen, das nie zuklappt).
pub fn use_suche(lage: &Fragelage) {
    let lage = *lage;
    let b = lage.zustand().bestes;
    use_rechnung_in(
        move || {
            let o = lage.offen()?;
            let (datei, anfrage) = (b.auftrag)()?;
            (datei == o.datei).then(|| (o.ordner, anfrage, lage.ordnerstand()))
        },
        |k| k.map(daten::bestes),
        b.rechnung,
    );
}

/// Der Vorschlag der Suche, wenn eine an die offene Datei steht.
fn gezeigt(lage: &Fragelage) -> Option<(BestesAnfrage, Result<BestesAntwort, BestesFehler>)> {
    let b = lage.zustand().bestes;
    let o = lage.offen()?;
    let (datei, auftrag) = (b.auftrag)()?;
    if datei != o.datei {
        return None;
    }
    match &*b.rechnung.ergebnis.read() {
        Abfrage::Da(Some((a, e))) if *a == auftrag => Some((a.clone(), e.clone())),
        _ => None,
    }
}

/// Die Marken des gezeigten Vorschlags im Ebenenbild: was er verändert, was ihn begrenzt.
pub fn marken(lage: &Fragelage) -> super::bild::werte::Marken {
    let mut m = super::bild::werte::Marken::default();
    let Some((_, Ok(a))) = gezeigt(lage) else {
        return m;
    };
    let bindend: &[Bindend] = match &a.ergebnis {
        BestesErgebnis::Gefunden { bindend, .. } => bindend,
        _ => &[],
    };
    m.variiert = a
        .ergebnis
        .vorschlag()
        .frei
        .iter()
        .map(|f| f.groesse.clone())
        .collect();
    m.bindend = bindend
        .iter()
        .filter_map(|b| match b {
            Bindend::Nachweis { block, .. } => Some(block.clone()),
            _ => None,
        })
        .collect();
    m
}

/// Der Fehler der gezeigten Suche, falls sie scheiterte.
fn fehler(lage: &Fragelage) -> Option<BestesFehler> {
    gezeigt(lage).and_then(|(_, e)| e.err())
}

/// Zahlfeld einer Grenze: zeigt den Wert mit Dezimalzeichen der Sprache, nimmt beim
/// Verlassen eine Zahl, auch mit Einheit (`3 mm`). Leer heißt keine Zahl.
#[component]
fn Grenzfeld(
    wert: Option<f64>,
    einheit: String,
    platzhalter: String,
    setze: EventHandler<Option<f64>>,
) -> Element {
    let mut text = use_signal(|| None::<String>);
    let mut fehler = use_signal(|| None::<String>);
    // Außerhalb der Bearbeitung in handlicher Einheit wie das Wertfeld (200 GPa).
    let mut fokus = use_signal(|| false);
    let gezeigt = text().unwrap_or_else(|| {
        wert.map(|x| {
            let roh = vorgabe::feldtext(x);
            let handlich = (!fokus())
                .then(|| super::lesen::handlich(&roh, &einheit))
                .flatten();
            handlich.unwrap_or_else(|| crate::sprache::dezimal(&roh))
        })
        .unwrap_or_default()
    });
    rsx! {
        input {
            class: if fehler().is_some() { "grenzfeld falsch" } else { "grenzfeld" },
            value: "{gezeigt}",
            placeholder: "{platzhalter}",
            title: fehler().unwrap_or_default(),
            onfocus: move |_| fokus.set(true),
            onblur: move |_| fokus.set(false),
            oninput: move |e| text.set(Some(e.value())),
            onkeydown: move |e: KeyboardEvent| crate::tasten::im_feld(&e),
            onchange: move |e: Event<FormData>| {
                let t = e.value();
                let zahl = match in_einheit(&t, &einheit) {
                    Umgerechnet::Zahl(z) => protokoll::dezimalpunkt(&z).trim().parse::<f64>().ok(),
                    Umgerechnet::OhneEinheit => protokoll::dezimalpunkt(&t).trim().parse::<f64>().ok(),
                    Umgerechnet::Fehler(satz) => {
                        fehler.set(Some(satz));
                        return;
                    }
                };
                if t.trim().is_empty() || zahl.is_some_and(f64::is_finite) {
                    fehler.set(None);
                    text.set(None);
                    setze.call(zahl);
                } else {
                    fehler.set(Some(t!("keine Zahl", "not a number").to_owned()));
                }
            },
        }
    }
}

/// Die Vorgabe der Suche in der Spalte links.
#[component]
pub fn BestesEingabe(
    stand: Fragestand,
    groessen: Vec<GroesseInfo>,
    punkte: Liste<PunktInfo>,
) -> Element {
    rsx! {
        div { class: "bestes-eingabe",
            p { class: "leise klein-text",
                {t!("Bestes sucht die Werte der optimierten Größen, bei denen das Ziel am kleinsten oder größten wird und alle Nachweise der Frage gelten. Der Vorschlag erscheint in der Mitte.", "Best searches the values of the optimised quantities at which the goal becomes smallest or largest and all checks of the question hold. The proposal appears in the middle.")}
            }
            Ziel { stand: stand.clone(), groessen: groessen.clone() }
            if stand.vorgabe.ziel.is_some() {
                Optimierte { stand: stand.clone(), groessen: groessen.clone() }
                Auslegungsfaelle { stand: stand.clone(), punkte }
                Suchknopf { stand: stand.clone(), groessen }
            }
        }
    }
}

/// Ziel und Richtung.
#[component]
fn Ziel(stand: Fragestand, groessen: Vec<GroesseInfo>) -> Element {
    let lage = Fragelage::hole();
    let gesuchte: Vec<(GroesseName, String)> = stand
        .frage
        .groessen
        .iter()
        .filter(|e| matches!(e.rolle, Rolle::Gesucht))
        .map(|e| {
            let info = groessen.iter().find(|i| i.name == e.groesse);
            let (b, n) = super::lesen::benannt(&e.groesse, info);
            let text = if b.is_empty() {
                n
            } else {
                format!("{b} ({n})")
            };
            (e.groesse.clone(), text)
        })
        .collect();
    let ziel = stand.vorgabe.ziel.clone();
    let gewaehlt = ziel
        .as_ref()
        .map(|(g, _)| g.to_string())
        .unwrap_or_default();
    let falsch = fehler(&lage).is_some_and(|f| {
        matches!(
            f,
            BestesFehler::ZielNichtGesucht { .. }
                | BestesFehler::ZielOhneFreie { .. }
                | BestesFehler::KeineFreieGroesse
        )
    });
    rsx! {
        div { class: if falsch { "zeile ziel fehler" } else { "zeile ziel" },
            span { class: "leise", {t!("Ziel", "Goal")} }
            select {
                class: "breit",
                onchange: move |e: Event<FormData>| {
                    let v = e.value();
                    lage.aendere(move |s| s.setze_ziel((!v.is_empty()).then(|| GroesseName::neu(v))));
                },
                option { value: "", selected: ziel.is_none(), {t!("– keins –", "– none –")} }
                for (g, text) in gesuchte {
                    option { key: "{g}", value: "{g}", selected: gewaehlt == g.als_str(), "{text}" }
                }
                if !gewaehlt.is_empty() && !stand.frage.groessen.iter().any(|e| e.groesse.als_str() == gewaehlt && matches!(e.rolle, Rolle::Gesucht)) {
                    option { value: "{gewaehlt}", selected: true, {t!(format!("{gewaehlt} (nicht gesucht)"), format!("{gewaehlt} (not sought)"))} }
                }
            }
            if let Some((_, r)) = ziel {
                select {
                    onchange: move |e: Event<FormData>| {
                        let r = Zielrichtung::aus_wort(&e.value()).unwrap_or(Zielrichtung::Kleinstes);
                        lage.aendere(move |s| s.setze_richtung(r));
                    },
                    option { value: "kleinstes", selected: r == Zielrichtung::Kleinstes, {t!("kleinstes", "smallest")} }
                    option { value: "groesstes", selected: r == Zielrichtung::Groesstes, {t!("größtes", "largest")} }
                }
            }
        }
        if stand.vorgabe.ziel.is_none() {
            p { class: "leise klein-text",
                {t!("Ziel: eine gesuchte Größe, die möglichst klein oder groß werden soll.", "Goal: a sought quantity that should become as small or as large as possible.")}
            }
        }
    }
}

/// Die bekannten Größen der Frage mit Haken „optimieren“ und Suchbereich.
#[component]
fn Optimierte(stand: Fragestand, groessen: Vec<GroesseInfo>) -> Element {
    let bekannte: Vec<(GroesseInfo, Option<f64>)> = stand
        .frage
        .groessen
        .iter()
        .filter_map(|e| match &e.rolle {
            Rolle::Bekannt(w) if stand.bereich(&e.groesse).is_none() => {
                let info = groessen.iter().find(|i| i.name == e.groesse)?.clone();
                // Eine Auswahl wird nicht optimiert.
                if !matches!(info.menge, protokoll::Wertemenge::Stetig) {
                    return None;
                }
                Some((info, super::schieber::zahl(w)))
            }
            _ => None,
        })
        .collect();
    rsx! {
        p { class: "unterkopf", {t!("Optimierte Größen", "Optimised quantities")} }
        if bekannte.is_empty() {
            p { class: "leise klein-text", {t!("Noch keine bekannte Größe in der Frage.", "No known quantity in the question yet.")} }
        }
        ul { class: "optimierte",
            for (info, wert) in bekannte {
                Optimierzeile {
                    key: "{info.name}",
                    optimiert: stand.optimiert(&info.name).cloned(),
                    info,
                    wert,
                }
            }
        }
    }
}

/// Eine bekannte Größe: Haken, Name, bei Haken der Suchbereich mit Prüfung.
#[component]
fn Optimierzeile(info: GroesseInfo, wert: Option<f64>, optimiert: Option<Optimiert>) -> Element {
    let lage = Fragelage::hole();
    let name = info.name.clone();
    let an = optimiert.is_some();
    let eigen = optimiert.and_then(|o| o.suchbereich);
    let wirksam = vorgabe::wirksam(eigen, &info);
    let geprueft = an.then(|| vorgabe::pruefe(eigen, &info));
    let vorschlag = wert.and_then(|x| vorgabe::bereich_vorschlag(x, info.wertart));
    let suchfehler = fehler(&lage).filter(|f| vorgabe::betroffene_groesse(f) == Some(&name));
    let einheit = info.einheit.clone();
    let setze = move |oben: bool| {
        let name = name.clone();
        move |x: Option<f64>| {
            let name = name.clone();
            lage.aendere(move |s| {
                let alt = s.optimiert(&name).and_then(|o| o.suchbereich).or(wirksam);
                let neu = match (alt, x) {
                    (_, None) => None,
                    (Some(b), Some(x)) if oben => Some(Bereich { oben: x, ..b }),
                    (Some(b), Some(x)) => Some(Bereich { unten: x, ..b }),
                    (None, Some(x)) => Some(Bereich { unten: x, oben: x }),
                };
                s.setze_suchbereich(&name, neu);
            });
        }
    };
    let n2 = info.name.clone();
    let n3 = info.name.clone();
    let modell = info
        .bereich
        .map(|b| super::lesen::bereich_text(Some(b), &info.einheit));
    rsx! {
        li { class: if suchfehler.is_some() { "optimierzeile fehler" } else { "optimierzeile" },
            label {
                input {
                    r#type: "checkbox",
                    checked: an,
                    onchange: move |e: Event<FormData>| {
                        let ja = e.checked();
                        let n = n2.clone();
                        lage.aendere(move |s| s.optimiere(&n, ja, None));
                    },
                }
                if !info.beschreibung.is_empty() { span { " {info.beschreibung} " } }
                span { class: "zeichen", "{info.name}" }
            }
            if an {
                div { class: "zeile suchbereich",
                    Grenzfeld { wert: wirksam.map(|b| b.unten), einheit: einheit.clone(), platzhalter: t!("von", "from").to_owned(), setze: setze(false) }
                    span { "…" }
                    Grenzfeld { wert: wirksam.map(|b| b.oben), einheit: einheit.clone(), platzhalter: t!("bis", "to").to_owned(), setze: setze(true) }
                    if wirksam.is_none_or(|b| super::lesen::handlich(&vorgabe::feldtext(b.unten), &einheit).is_none()) {
                        span { class: "leise", "{format::einheit_schoen(&einheit)}" }
                    }
                }
                if let Some(m) = &modell {
                    p { class: "leise klein-text", {t!(format!("Modellbereich {m}"), format!("model range {m}"))} }
                }
                match geprueft {
                    Some(Err(m)) => rsx! {
                        p { class: "fehler-satz klein-text", {m.satz(&info.name)}
                            if let Some(b) = vorschlag {
                                button {
                                    r#type: "button",
                                    class: "klein",
                                    title: "{format::kurz(b.unten)} … {format::kurz(b.oben)}",
                                    onclick: move |_| {
                                        let n = n3.clone();
                                        lage.aendere(move |s| s.setze_suchbereich(&n, Some(b)));
                                    },
                                    {t!("Suchbereich vorschlagen", "Propose search range")}
                                }
                            }
                        }
                    },
                    Some(Ok(Some(_))) => rsx! {
                        p { class: "leise klein-text", {t!("Teils außerhalb des Modellbereichs; gesucht wird im Schnitt.", "Partly outside the model range; the search stays in the overlap.")} }
                    },
                    Some(Ok(None)) | None => rsx! {},
                }
                if let Some(f) = &suchfehler {
                    p { class: "fehler-satz klein-text", "{f}" }
                }
            }
        }
    }
}

/// Liste der Auslegungsfälle mit Eingabe und Punkten als Auslegungsfall.
#[component]
fn Auslegungsfaelle(stand: Fragestand, punkte: Liste<PunktInfo>) -> Element {
    let lage = Fragelage::hole();
    let mut name = use_signal(String::new);
    let mut werte = use_signal(String::new);
    let falsch = fehler(&lage);
    let falsch_name = falsch
        .as_ref()
        .and_then(vorgabe::betroffener_auslegungsfall)
        .map(ToOwned::to_owned);
    let mut hinzu = move || {
        let text = format!("{}:{}", name.peek().trim(), werte.peek().replace(';', ","));
        if let Some(l) = Auslegungsfall::aus_wert(&text) {
            lage.aendere(move |s| s.nimm_auslegungsfall(l));
            name.set(String::new());
            werte.set(String::new());
        }
    };
    let aus_punkten: Vec<Auslegungsfall> = punkte
        .eintraege()
        .iter()
        .filter_map(|p| vorgabe::punkt_als_auslegungsfall(&stand, p))
        .filter(|l| {
            !stand
                .vorgabe
                .auslegungsfaelle
                .iter()
                .any(|x| x.name == l.name)
        })
        .collect();
    rsx! {
        p { class: "unterkopf", {t!("Auslegungsfälle", "Design cases")} }
        p { class: "leise klein-text",
            {t!("Der Arbeitspunkt ist der erste; jeder weitere ändert bekannte, nicht optimierte Größen. Die Nachweise gelten in allen.", "The working point is the first; each further one changes known, non-optimised quantities. The checks hold in all of them.")}
        }
        ul { class: "auslegungsfaelle",
            for l in stand.vorgabe.auslegungsfaelle.iter().cloned() {
                li {
                    key: "{l.name}",
                    class: if falsch_name.as_deref() == Some(l.name.as_str()) { "fehler" },
                    strong { "{l.name}" }
                    span { {format!(": {}", l.werte.iter().map(|(g, w)| format!("{g} = {}", crate::sprache::dezimal(w))).collect::<Vec<_>>().join(", "))} }
                    button {
                        r#type: "button",
                        class: "klappe",
                        title: t!("entfernen", "remove"),
                        onclick: {
                            let n = l.name.clone();
                            move |_| {
                                let n = n.clone();
                                lage.aendere(move |s| s.entferne_auslegungsfall(&n));
                            }
                        },
                        "✕"
                    }
                }
            }
        }
        if let Some(f) = falsch.filter(|f| vorgabe::betroffener_auslegungsfall(f).is_some()) {
            p { class: "fehler-satz klein-text", "{f}" }
        }
        div { class: "zeile",
            input {
                class: "schmal",
                placeholder: t!("Name", "Name"),
                value: "{name}",
                oninput: move |e| name.set(e.value()),
                onkeydown: move |e: KeyboardEvent| crate::tasten::im_feld(&e),
            }
            input {
                class: "breit",
                placeholder: "Q=16000, L=26",
                value: "{werte}",
                oninput: move |e| werte.set(e.value()),
                onkeydown: move |e: KeyboardEvent| {
                    crate::tasten::im_feld(&e);
                    if e.key() == Key::Enter {
                        e.prevent_default();
                        hinzu();
                    }
                },
            }
            button {
                r#type: "button",
                class: "klein",
                disabled: name().trim().is_empty(),
                onclick: move |_| hinzu(),
                {t!("anlegen", "create")}
            }
        }
        if !aus_punkten.is_empty() {
            div { class: "punkte",
                for l in aus_punkten {
                    button {
                        key: "{l.name}",
                        r#type: "button",
                        class: "klein",
                        title: "{l.als_wert()}",
                        onclick: {
                            let l = l.clone();
                            move |_| {
                                let l = l.clone();
                                lage.aendere(move |s| s.nimm_auslegungsfall(l));
                            }
                        },
                        {t!(format!("Punkt {} als Fall", l.name), format!("point {} as case", l.name))}
                    }
                }
            }
        }
    }
}

/// Der Knopf „Bestes suchen“ mit dem, was noch fehlt.
#[component]
fn Suchknopf(stand: Fragestand, groessen: Vec<GroesseInfo>) -> Element {
    let lage = Fragelage::hole();
    let b = lage.zustand().bestes;
    let fehlt = vorgabe::was_fehlt(&stand, &groessen);
    let ueber_bereich = !stand.frage.bereiche.is_empty();
    let laeuft = (b.rechnung.rechnet)();
    let anfrage = stand.bestes_anfrage();
    let gesperrt = laeuft || ueber_bereich || !fehlt.is_empty() || anfrage.is_none();
    rsx! {
        div { class: "zeile suchen",
            button {
                r#type: "button",
                class: "primaer",
                disabled: gesperrt,
                onclick: move |_| {
                    let Some(o) = lage.offen() else { return; };
                    let mut auftrag = b.auftrag;
                    auftrag.set(anfrage.clone().map(|a| (o.datei, a)));
                },
                if laeuft { {t!("Suche läuft …", "Searching …")} } else { {t!("Bestes suchen", "Search best")} }
            }
        }
        if ueber_bereich {
            p { class: "leise klein-text",
                {t!("Die Frage läuft über einen Bereich; die Suche braucht einen festen Wert jeder bekannten Größe. Erst „über Bereich“ zurück auf „bekannt“ stellen.", "The question runs over a range; the search needs a fixed value of every known quantity. First set “over range” back to “known”.")}
            }
        } else if !fehlt.is_empty() {
            p { class: "leise klein-text", {t!(format!("Es fehlt: {}", fehlt.join(", ")), format!("Missing: {}", fehlt.join(", ")))} }
        }
    }
}

/// Der Vorschlag über der Antwort, solange eine Suche steht.
#[component]
pub fn VorschlagOben() -> Element {
    let lage = Fragelage::hole();
    let b = lage.zustand().bestes;
    let Some(o) = lage.offen() else {
        return rsx! {};
    };
    let Some((datei, auftrag)) = (b.auftrag)() else {
        return rsx! {};
    };
    if datei != o.datei {
        return rsx! {};
    }
    let laeuft = (b.rechnung.rechnet)();
    let gezeigt = gezeigt(&lage);
    let veraltet = lage
        .stand()
        .and_then(|s| s.bestes_anfrage())
        .is_some_and(|a| a != auftrag);
    let mut auftrag_s = b.auftrag;
    rsx! {
        section { class: "vorschlag-oben",
            div { class: "zeile",
                h3 { {t!("Bestes", "Best")} }
                if laeuft { span { class: "rechnet", {t!("Suche läuft …", "Searching …")} } }
                if veraltet && !laeuft {
                    span { class: "veraltet", {t!("Die Frage hat sich seit der Suche geändert.", "The question changed since the search.")} }
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| {
                            if let Some(a) = lage.stand_jetzt().and_then(|s| s.bestes_anfrage()) {
                                auftrag_s.set(Some((o.datei.clone(), a)));
                            }
                        },
                        {t!("neu suchen", "search again")}
                    }
                }
                button {
                    r#type: "button",
                    class: "klappe",
                    title: t!("verwerfen", "discard"),
                    onclick: move |_| auftrag_s.set(None),
                    "✕"
                }
            }
            match gezeigt {
                None => rsx! {},
                Some((_, Err(f))) => rsx! {
                    if vorgabe::betroffene_groesse(&f).is_none() && vorgabe::betroffener_auslegungsfall(&f).is_none() {
                        p { class: "meldung fehler", "{f}" }
                    } else {
                        p { class: "meldung fehler", {t!(format!("{f} (links an der Vorgabe markiert)"), format!("{f} (marked on the left)"))} }
                    }
                },
                Some((_, Ok(a))) => rsx! { Vorschlag { antwort: a } },
            }
        }
    }
}

/// Ein Ergebnis der Suche: Kopf, Sätze, Tabelle der optimierten Größen, was festhält,
/// weitere Nachweise und die Knöpfe.
#[component]
fn Vorschlag(antwort: BestesAntwort) -> Element {
    let lage = Fragelage::hole();
    let a = &antwort;
    let v = a.ergebnis.vorschlag();
    let (zustand, hinweis) = saetze::zustand(a);
    let mit_vorher = v.frei.iter().any(|f| f.vorher.is_some());
    let (bindend, verletzt): (Vec<Bindend>, Vec<protokoll::Verletzt>) = match &a.ergebnis {
        BestesErgebnis::Gefunden { bindend, .. } => (bindend.clone(), Vec::new()),
        BestesErgebnis::NichtErfuellbar { verletzt, .. } => (Vec::new(), verletzt.clone()),
        BestesErgebnis::Schrittgrenze { .. } | BestesErgebnis::Abgebrochen { .. } => {
            (Vec::new(), Vec::new())
        }
    };
    let bindende: Vec<&protokoll::Blockkennung> = bindend
        .iter()
        .filter_map(|b| match b {
            Bindend::Nachweis { block, .. } => Some(block),
            _ => None,
        })
        .chain(verletzt.iter().map(|x| &x.block))
        .collect();
    let weitere: Vec<String> = v
        .nachweise
        .iter()
        .filter(|n| !bindende.contains(&&n.block))
        .map(|n| {
            format!(
                "{}{}: {}",
                n.block,
                saetze::im_auslegungsfall(a, &n.auslegungsfall),
                saetze::nachweiswert(n.wert)
            )
        })
        .collect();
    let werte: Vec<(GroesseName, f64)> = v
        .frei
        .iter()
        .map(|f| (f.groesse.clone(), f.nachher))
        .collect();
    let besser = !saetze::keine_verbesserung(v);
    let mut auftrag = lage.zustand().bestes.auftrag;
    let klasse = match a.ergebnis {
        BestesErgebnis::Gefunden { .. } => "vorschlag",
        BestesErgebnis::NichtErfuellbar { .. } => "vorschlag unzulaessig",
        BestesErgebnis::Schrittgrenze { .. } | BestesErgebnis::Abgebrochen { .. } => {
            "vorschlag offen"
        }
    };
    rsx! {
        div { class: "{klasse}",
            if let Some(z) = zustand { p { class: "vorschlag-zustand", "{z}" } }
            if v.zulaessig {
                if let Some(s) = saetze::start_satz(a, v) { p { class: "leise", "{s}" } }
            }
            p { class: "vorschlag-kopf", {saetze::kopf(a, v)} }
            for (i, s) in saetze::starts_saetze(a, v).into_iter().enumerate() {
                p { key: "{i}", class: "leise", "{s}" }
            }
            if let Some(h) = hinweis { p { class: "leise", "{h}" } }
            table { class: "frei",
                thead {
                    tr {
                        th { {t!("optimierte Größe", "optimised quantity")} }
                        if mit_vorher { th { {t!("vorher", "before")} } }
                        th { {t!("nachher", "after")} }
                        if mit_vorher { th { {t!("Änderung", "change")} } }
                        th { "" }
                    }
                }
                tbody {
                    for f in v.frei.iter() {
                        tr { key: "{f.groesse}", class: if f.am_rand.is_some() { "am-rand" },
                            td { {saetze::benannt(a, &f.groesse)} }
                            if mit_vorher {
                                td { class: "zahl", {f.vorher.map(|x| format::mit_einheit(x, saetze::einheit_von(a, &f.groesse), 4)).unwrap_or_default()} }
                            }
                            td { class: "zahl", {format::mit_einheit(f.nachher, saetze::einheit_von(a, &f.groesse), 4)} }
                            if mit_vorher {
                                td { class: "zahl", {f.vorher.map(|x| saetze::aenderung(x, f.nachher)).unwrap_or_default()} }
                            }
                            td { class: "leise", {f.am_rand.map(|r| saetze::rand_text(r.rand, r.herkunft)).unwrap_or_default()} }
                        }
                    }
                }
            }
            if !bindend.is_empty() {
                h4 { {t!("Was das Ergebnis festhält", "What holds the result")} }
                ul { class: "bindend",
                    for (i, b) in bindend.iter().enumerate() { li { key: "{i}", {saetze::bindend_satz(a, b)} } }
                }
            }
            if !verletzt.is_empty() {
                h4 { {t!("Verletzte Nachweise", "Failing checks")} }
                ul { class: "verletzt",
                    for (i, x) in verletzt.iter().enumerate() {
                        li { key: "{i}",
                            {t!(
                                format!("{} verletzt{}: {}", x.block, saetze::im_auslegungsfall(a, &x.auslegungsfall), saetze::nachweiswert(x.wert)),
                                format!("{} fails{}: {}", x.block, saetze::im_auslegungsfall(a, &x.auslegungsfall), saetze::nachweiswert(x.wert))
                            )}
                        }
                    }
                }
            }
            if !weitere.is_empty() {
                h4 {
                    if a.auslegungsfaelle.len() > 1 {
                        {t!("Weitere Nachweise am Vorschlag (je der maßgebende Auslegungsfall)", "Further checks at the proposal (governing design case each)")}
                    } else {
                        {t!("Weitere Nachweise am Vorschlag", "Further checks at the proposal")}
                    }
                }
                ul { class: "weitere",
                    for (i, w) in weitere.into_iter().enumerate() { li { key: "{i}", "{w}" } }
                }
            }
            div { class: "zeile knoepfe",
                if besser {
                    button {
                        r#type: "button",
                        class: "primaer",
                        onclick: move |_| {
                            let werte = werte.clone();
                            lage.aendere(move |s| s.uebernimm_vorschlag(&werte));
                            auftrag.set(None);
                        },
                        {t!("als Arbeitspunkt übernehmen", "apply as working point")}
                    }
                }
                button { r#type: "button", onclick: move |_| auftrag.set(None), {t!("verwerfen", "discard")} }
            }
            p { class: "leise klein-text",
                {t!("Antwort, Einfluss und Verlauf zeigen weiter den Arbeitspunkt, bis du den Vorschlag übernimmst.", "Answer, influence and curve keep showing the working point until you apply the proposal.")}
            }
        }
    }
}
