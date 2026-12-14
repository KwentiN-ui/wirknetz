//! Diskrete Größen und Auswahlen in der Frage: je Auswahl eine Wahl in der Spalte, die
//! nächsten erlaubten Werte bei einem Wert außerhalb der Menge, „Was die Nachbarwahl
//! ändert“ im Einfluss und unten der Verlauf über alle Zeilen einer Auswahl.
//!
//! Grundsatz: Eine Wahl stellt man ein wie einen Wert, und man sieht ohne zu probieren, was
//! die Nachbarwahl ändern würde.

pub mod wahlbild;

pub use wahlbild::gerastet;

use dioxus::prelude::*;
use protokoll::{
    Antwort, AuswahlInfo, AuswahlName, FrageFehler, GroesseName, Nachbarwahl as Nachbar, Wahl,
    WahlverlaufAntwort, Wertart, WirkungAntwort, Wirkungsquelle, ZeilenName, Zustand,
};

use super::zustand::Fragestand;
use super::{Fragelage, daten};
use crate::arbeit::{Abfrage, Fortschritt, Rechnung, use_abfrage, use_rechnung_in};
use crate::format::knapp;
use crate::sprache::dezimal;

/// Zustand des Verlaufs über eine Auswahl im Fenster.
#[derive(Clone, Copy)]
pub struct Wahlzustand {
    /// Der Verlauf über die Zeilen.
    pub wahlverlauf: Rechnung<Option<Result<WahlverlaufAntwort, daten::Wahlfehler>>>,
    /// Gemessene Breite des Bilds.
    pub breite: Signal<f64>,
}

impl Wahlzustand {
    /// Leer, ohne Hook.
    #[must_use]
    pub fn neu() -> Self {
        Self {
            wahlverlauf: Rechnung::neu(),
            breite: Signal::new(700.0),
        }
    }
}

/// Je Auswahl des Modells eine Wahl der Frage: Auswahlfeld mit den Zeilennamen, beim
/// Katalog die Werte der Spalten daneben. Ein Wechsel fragt sofort neu.
#[component]
pub fn WahlZeilen(stand: Fragestand, auswahlen: Vec<AuswahlInfo>) -> Element {
    if auswahlen.is_empty() {
        return rsx! {};
    }
    let lage = Fragelage::hole();
    rsx! {
        crate::fragen::abschnitt::Abschnitt {
            art: crate::fragen::abschnitt::Art::Wahlen,
            titel: t!("Diskrete Wahlen", "Discrete picks").to_owned(),
            anzahl: Some(auswahlen.len()),
            div { class: "wahlen",
                for a in auswahlen.iter() {
                    {
                        let gewaehlt: Option<ZeilenName> = stand.frage.wahlen.iter().find(|w| w.auswahl == a.name).map(|w| w.zeile.clone());
                        let im_feld = gewaehlt.as_ref().is_none_or(|z| a.zeilen.eintraege().contains(z));
                        let werte = gewaehlt.as_ref().and_then(|z| {
                            let zeile = a.katalogzeile(z)?;
                            let tabelle = a.katalog.as_ref()?;
                            Some(tabelle.spalten.iter().zip(&zeile.werte)
                                .map(|(s, w)| format!("{s} = {}", dezimal(&knapp(*w))))
                                .collect::<Vec<_>>().join(", "))
                        });
                        let rest = a.zeilen.weggelassen();
                        // Bei gekürzter Liste steht die gewählte Zeile womöglich nur nicht im Feld.
                        let vorhanden = im_feld || rest > 0;
                        let ausserhalb = (!im_feld && rest > 0).then(|| gewaehlt.clone()).flatten();
                        let art = if a.katalog.is_some() { t!("Katalog", "Catalog") } else { t!("Auswahl", "Choice") };
                        let name = a.name.clone();
                        let zeilen: Vec<ZeilenName> = a.zeilen.eintraege().to_vec();
                        rsx! {
                            div { key: "{a.name}", class: "wahl-zeile",
                                label {
                                    span { class: "name", title: art, "{a.name}" }
                                    select {
                                        aria_label: t!(format!("Wahl von {}", a.name), format!("Pick of {}", a.name)),
                                        onchange: {
                                            let name = name.clone();
                                            move |e: Event<FormData>| {
                                                let text = e.value();
                                                if text.is_empty() { return; }
                                                let w = Wahl { auswahl: name.clone(), zeile: ZeilenName::neu(text) };
                                                lage.aendere(move |s| s.waehle(w));
                                            }
                                        },
                                        option { value: "", disabled: true, selected: gewaehlt.is_none(), {t!("– wählen –", "– pick –")} }
                                        for z in zeilen.iter() {
                                            option { key: "{z}", value: "{z}", selected: gewaehlt.as_ref() == Some(z), "{z}" }
                                        }
                                        if let Some(z) = ausserhalb {
                                            option { key: "{z}", value: "{z}", selected: true, "{z}" }
                                        }
                                    }
                                }
                                if let Some(w) = werte { span { class: "leise katalog-werte", "{w}" } }
                                if rest > 0 {
                                    span { class: "leise", {t!(format!(" ({rest} weitere Zeilen nicht im Feld)"), format!(" ({rest} more rows not in the field)"))} }
                                }
                                if !vorhanden {
                                    p { class: "meldung hinweis",
                                        {t!(format!("Die Zeile „{}“ gibt es in {name} nicht.", gewaehlt.clone().unwrap_or_else(|| ZeilenName::neu(""))), format!("There is no row “{}” in {name}.", gewaehlt.clone().unwrap_or_else(|| ZeilenName::neu(""))))}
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

/// Knöpfe zu einem Wert außerhalb der Wertemenge: die zwei nächsten erlaubten Werte.
#[component]
pub fn NaechsteWerte(fehler: FrageFehler) -> Element {
    let FrageFehler::NichtInMenge {
        groesse,
        darunter,
        darueber,
        ..
    } = &fehler
    else {
        return rsx! {};
    };
    let lage = Fragelage::hole();
    let werte: Vec<f64> = [*darunter, *darueber].into_iter().flatten().collect();
    rsx! {
        p { class: "naechste",
            {t!("Nächste erlaubte Werte: ", "Next allowed values: ")}
            for (i, x) in werte.into_iter().enumerate() {
                button {
                    key: "{i}",
                    r#type: "button",
                    onclick: {
                        let g = groesse.clone();
                        move |_| {
                            let g = g.clone();
                            lage.aendere(move |s| s.setze_wert(&g, format!("{x}")));
                        }
                    },
                    "{groesse} = {dezimal(&knapp(x))}"
                }
            }
        }
    }
}

/// „Was die Nachbarwahl ändert“: je bekannter Größe mit Wertemenge und je Auswahl der
/// Frage ein aufklappbarer Teil, gerechnet erst beim Aufklappen.
#[component]
pub fn NachbarWirkung(antwort: Antwort) -> Element {
    if antwort.nachbarquellen.is_empty() || antwort.mit_zahl().next().is_none() {
        return rsx! {};
    }
    rsx! {
        h3 { class: "werkzeug-titel", {t!("Was die Nachbarwahl ändert", "What picking a neighbour changes")} }
        for q in antwort.nachbarquellen.iter() {
            NachbarTeil { key: "{q}", quelle: q.clone(), antwort: antwort.clone() }
        }
    }
}

/// Ein aufklappbarer Teil für eine Größe oder eine Auswahl.
#[component]
fn NachbarTeil(quelle: Wirkungsquelle, antwort: Antwort) -> Element {
    let lage = Fragelage::hole();
    let mut offen = use_signal(|| false);
    let q = quelle.clone();
    let wirkung = use_abfrage(
        move || {
            if !offen() {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((
                o.ordner,
                protokoll::WirkungAnfrage {
                    frage: s.frage,
                    ueber: q.clone(),
                },
                lage.ordnerstand(),
            ))
        },
        daten::wirkung,
    );
    let art = match &quelle {
        Wirkungsquelle::Groesse(_) => t!(
            "nächster erlaubter Wert nach unten und oben",
            "next allowed value below and above"
        ),
        Wirkungsquelle::Auswahl(_) => t!("jede andere Zeile", "every other row"),
    };
    rsx! {
        div { class: "nachbarwahl",
            button {
                r#type: "button",
                class: "aufklapper",
                aria_expanded: "{offen()}",
                onclick: move |_| offen.toggle(),
                if offen() { "▼ " } else { "▶ " }
                "{quelle}: {art}"
            }
            if offen() {
                match &*wirkung.read() {
                    Abfrage::Da(Some(Ok(w))) => rsx! { Nachbartabelle { wirkung: w.clone(), antwort: antwort.clone() } },
                    Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
                    Abfrage::Ausgefallen => rsx! { p { class: "meldung fehler", {t!("Die Rechnung brach ab.", "The computation aborted.")} } },
                    Abfrage::Laeuft | Abfrage::Da(None) => rsx! { p { class: "leise", {t!("Rechne die Nachbarn …", "Computing the neighbours …")} } },
                }
            }
        }
    }
}

/// Je Nachbar eine Zeile: neuer Wert und Änderung je gesuchter Größe, Zustand der
/// Nachweise, ein Knopf übernimmt die Wahl.
#[component]
fn Nachbartabelle(wirkung: WirkungAntwort, antwort: Antwort) -> Element {
    let lage = Fragelage::hole();
    let w = &wirkung;
    let v = &antwort.verzeichnis;
    let gesucht: Vec<(GroesseName, f64)> = antwort
        .mit_zahl()
        .map(|e| (e.gesucht.clone(), e.wert))
        .collect();
    let nachweise: Vec<String> = w
        .zeilen
        .iter()
        .find_map(|z| z.ergebnis.as_ref().ok())
        .map(|n| {
            n.nachweise
                .iter()
                .map(|x| x.block.name().to_string())
                .collect()
        })
        .unwrap_or_default();
    let spalten = gesucht.len() + nachweise.len();
    let mit_vorzeichen = |g: &GroesseName| {
        v.groesse(g)
            .or_else(|| w.verzeichnis.groesse(g))
            .is_some_and(|i| i.wertart == Wertart::MitVorzeichen)
    };
    if w.zeilen.is_empty() {
        return rsx! { p { class: "leise", {t!("Kein Nachbar: Der Wert liegt am Rand der Menge auf beiden Seiten.", "No neighbour: the value lies at the edge of the set on both sides.")} } };
    }
    rsx! {
        div { class: "einfluss-rahmen",
            table { class: "nachbarn",
                thead { tr {
                    th { {t!("Nachbar", "Neighbour")} }
                    for (g, _) in gesucht.iter() { th { key: "{g}", "{g}" } }
                    for n in nachweise.iter() { th { key: "{n}", "{n}" } }
                    th {}
                } }
                tbody {
                    for (i, z) in w.zeilen.iter().enumerate() {
                        {
                            let (titel, nimm): (String, Option<Uebernahme>) = match (&z.wahl, &w.ueber) {
                                (Nachbar::Wert(x), Wirkungsquelle::Groesse(g)) => (format!("{g} = {}", dezimal(&knapp(*x))), Some(Uebernahme::Wert(g.clone(), *x))),
                                (Nachbar::Zeile(zeile), Wirkungsquelle::Auswahl(a)) => (zeile.to_string(), Some(Uebernahme::Wahl(Wahl { auswahl: a.clone(), zeile: zeile.clone() }))),
                                (Nachbar::Wert(x), _) => (dezimal(&knapp(*x)), None),
                                (Nachbar::Zeile(zeile), _) => (zeile.to_string(), None),
                            };
                            rsx! {
                                tr { key: "{i}",
                                    td { class: "name", "{titel}" }
                                    match &z.ergebnis {
                                        Err(f) => rsx! { td { colspan: "{spalten}", class: "leise", {t!(format!("Dort nicht lösbar: {f}"), format!("Not solvable there: {f}"))} } },
                                        Ok(n) => rsx! {
                                            for (g, alt) in gesucht.iter() {
                                                td { key: "{g}", class: "zahl",
                                                    {n.werte.iter().find(|(x, _)| x == g).map_or_else(|| "–".to_owned(), |(_, neu)| format!("{} ({})", dezimal(&crate::format::zahl(*neu)), wahlbild::aenderung(*alt, *neu, mit_vorzeichen(g))))}
                                                }
                                            }
                                            for (j, x) in n.nachweise.iter().enumerate() {
                                                match &x.zustand {
                                                    Ok(Zustand::Erfuellt) => rsx! { td { key: "n{j}", class: "erfuellt", {t!("erfüllt", "passes")} } },
                                                    Ok(Zustand::Verletzt) => rsx! { td { key: "n{j}", class: "verletzt", {t!("verletzt", "fails")} } },
                                                    Err(t) => rsx! { td { key: "n{j}", class: "leise", {t!(format!("nicht bewertbar: {t}"), format!("not assessable: {t}"))} } },
                                                }
                                            }
                                        },
                                    }
                                    td {
                                        if let Some(u) = nimm {
                                            button {
                                                r#type: "button",
                                                class: "klein",
                                                onclick: move |_| {
                                                    let u = u.clone();
                                                    lage.aendere(move |s| match u {
                                                        Uebernahme::Wert(g, x) => s.setze_wert(&g, format!("{x}")),
                                                        Uebernahme::Wahl(w) => s.waehle(w),
                                                    });
                                                },
                                                {t!("übernehmen", "apply")}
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
        if w.gekuerzt {
            p { class: "leise", {t!(format!("{} von {} Zeilen gezeigt.", w.zeilen.len(), w.gesamt), format!("{} of {} rows shown.", w.zeilen.len(), w.gesamt))} }
        }
    }
}

/// Was der Knopf einer Nachbarzeile in die Frage übernimmt.
#[derive(Clone)]
enum Uebernahme {
    Wert(GroesseName, f64),
    Wahl(Wahl),
}

/// Unten: der Verlauf über alle Zeilen einer Auswahl, eine Säule je Zeile und Streifen je
/// gesuchter Größe. Ein Klick auf eine Spalte wählt die Zeile.
#[component]
pub fn WahlverlaufUnten(auswahl: AuswahlName) -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand().diskret;
    let a = auswahl.clone();
    // Fortschritt je Zeile und Abbruch (lange Kataloge); `neu` rechnet nach einem Abbruch
    // noch einmal.
    let fortschritt = use_hook(Fortschritt::default);
    let mut neu = use_signal(|| 0_u32);
    let mut stand = use_signal(|| (0_usize, 0_usize));
    {
        let f = fortschritt.clone();
        use_hook(move || {
            let mut rx = f.empfaenger();
            spawn(async move {
                while rx.changed().await.is_ok() {
                    let (fertig, alle) = *rx.borrow_and_update();
                    // Höchstens etwa hundert Schritte neu zeichnen, gleich wie lang der Katalog.
                    let alt = *stand.peek();
                    if alle != alt.1
                        || fertig == alle
                        || (fertig - alt.0.min(fertig)) * 100 >= alle.max(1)
                    {
                        stand.set((fertig, alle));
                    }
                }
            });
        });
    }
    let griff = fortschritt.clone();
    use_rechnung_in(
        move || {
            let s = lage.stand()?;
            if !s.frage.sucht_etwas() {
                return None;
            }
            let o = lage.offen()?;
            Some((
                o.ordner,
                protokoll::WahlverlaufAnfrage {
                    frage: s.frage,
                    auswahl: a.clone(),
                },
                lage.ordnerstand(),
                griff.clone(),
                neu(),
            ))
        },
        daten::wahlverlauf,
        z.wahlverlauf,
    );
    let ergebnis = z.wahlverlauf.ergebnis.read();
    let rechnet = (z.wahlverlauf.rechnet)();
    let mut breite = z.breite;
    let (fertig, alle) = stand();
    let lang = rechnet && alle >= LANG_AB;
    let inhalt = match &*ergebnis {
        Abfrage::Da(Some(Ok(w))) if w.auswahl == auswahl => {
            rsx! { Wahlverlaufbild { antwort: w.clone(), breite: breite() } }
        }
        Abfrage::Da(Some(Err(daten::Wahlfehler::Abgebrochen))) => rsx! {
            p { class: "leise",
                {t!(format!("Abgebrochen nach {fertig} von {alle} Zeilen. "), format!("Cancelled after {fertig} of {alle} rows. "))}
                button { r#type: "button", onclick: move |_| neu += 1, {t!("Neu rechnen", "Compute again")} }
            }
        },
        Abfrage::Da(Some(Err(daten::Wahlfehler::Fehler(f)))) => {
            rsx! { p { class: "meldung fehler", "{f}" } }
        }
        Abfrage::Ausgefallen => {
            rsx! { p { class: "meldung fehler", {t!("Die Rechnung brach ab.", "The computation aborted.")} } }
        }
        _ => {
            rsx! { p { class: "leise", {t!("Rechne den Verlauf über alle Zeilen …", "Computing the plot over all rows …")} } }
        }
    };
    let abbrechen = fortschritt.clone();
    rsx! {
        if lang {
            div { class: "fortschritt",
                progress { max: "{alle}", value: "{fertig}" }
                span { class: "leise", {t!(format!("Zeile {fertig} von {alle}"), format!("Row {fertig} of {alle}"))} }
                button { r#type: "button", onclick: move |_| abbrechen.brich_ab(), {t!("Abbrechen", "Cancel")} }
            }
        }
        div { class: if rechnet { "wahlverlauf rechnet" } else { "wahlverlauf" },
            onresize: move |e| {
                if let Ok(s) = e.get_content_box_size()
                    && s.width > 0.0
                    && (*breite.peek() - s.width).abs() > 0.5
                {
                    breite.set(s.width);
                }
            },
            {inhalt}
        }
    }
}

/// Ab so vielen Zeilen zeigt der Verlauf über eine Auswahl Fortschritt und „Abbrechen“.
const LANG_AB: usize = 40;

/// Das Säulenbild mit Tabelle.
#[component]
fn Wahlverlaufbild(antwort: WahlverlaufAntwort, breite: f64) -> Element {
    let lage = Fragelage::hole();
    let v = &antwort.verzeichnis;
    let b = wahlbild::wahlbild(&antwort, v, breite);
    let rechts = b.breite - wahlbild::RECHTS;
    let unten = b.hoehe - wahlbild::FUSS;
    let auswahl = antwort.auswahl.clone();
    let erste = antwort.erste_haltende.clone();
    let hat_nachweise = !antwort.nachweise.is_empty();
    rsx! {
        if let Some(zeile) = erste {
            p { class: "erste-haltende",
                {t!("Erste Zeile, die alle Nachweise erfüllt: ", "First row that passes all checks: ")}
                strong { class: "mono", "{zeile}" }
                if !b.spalten.iter().any(|sp| sp.gewaehlt && sp.zeile == zeile) {
                    button { r#type: "button",
                        onclick: {
                            let w = Wahl { auswahl: auswahl.clone(), zeile: zeile.clone() };
                            move |_| {
                                let w = w.clone();
                                lage.aendere(move |s| s.waehle(w));
                            }
                        },
                        {t!("wählen", "pick")}
                    }
                }
            }
        } else if hat_nachweise {
            p { class: "erste-haltende keine", {t!("Keine Zeile erfüllt alle Nachweise.", "No row passes all checks.")} }
        }
        svg { class: "wahlverlauf-svg", width: "{b.breite}", height: "{b.hoehe}", view_box: "0 0 {b.breite} {b.hoehe}",
            for (j, sp) in b.spalten.iter().enumerate() {
                g { key: "z{j}", class: if sp.gewaehlt { "zeile gewaehlt" } else { "zeile" },
                    onclick: {
                        let w = Wahl { auswahl: auswahl.clone(), zeile: sp.zeile.clone() };
                        move |_| {
                            let w = w.clone();
                            lage.aendere(move |s| s.waehle(w));
                        }
                    },
                    title { "{sp.titel}" }
                    rect { class: "zeile-flaeche", x: sp.flaeche.0, y: 0, width: sp.flaeche.1, height: b.hoehe }
                    if sp.beschriftet {
                        text { class: "zeile-name", x: sp.x, y: unten + 16.0, text_anchor: "middle", "{sp.zeile}" }
                    }
                }
            }
            for (i, s) in b.streifen.iter().enumerate() {
                g { key: "s{i}",
                    {
                        let mitte = s.oben + wahlbild::STREIFEN / 2.0 - crate::format::anzahl_f64(s.titel.len().saturating_sub(1)) * 7.0;
                        rsx! {
                            g { class: "streifen-beschriftung",
                                title { "{s.titel_voll}" }
                                for (j, z) in s.titel.iter().enumerate() {
                                    text { key: "t{j}", class: "streifen-titel", x: wahlbild::LINKS - 40.0, y: mitte + crate::format::anzahl_f64(j) * 14.0, text_anchor: "end", "{z}" }
                                }
                            }
                            if !s.einheit.is_empty() {
                                text { class: "streifen-einheit", x: wahlbild::LINKS - 40.0, y: mitte + crate::format::anzahl_f64(s.titel.len()) * 14.0, text_anchor: "end", "[{s.einheit}]" }
                            }
                        }
                    }
                    for (j, (y, t)) in s.skala.iter().enumerate() {
                        g { key: "k{j}",
                            line { class: "gitter", x1: wahlbild::LINKS, y1: *y, x2: rechts, y2: *y }
                            text { class: "skala", x: wahlbild::LINKS - 4.0, y: y + 4.0, text_anchor: "end", "{t}" }
                        }
                    }
                    line { class: "null", x1: wahlbild::LINKS, y1: s.null, x2: rechts, y2: s.null }
                    for (j, (sa, sp)) in s.saeulen.iter().zip(&b.spalten).enumerate() {
                        rect {
                            key: "{j}",
                            class: match (sp.gewaehlt, sp.verletzt, sa.ohne) {
                                (_, _, true) => "saeule ohne",
                                (true, true, _) => "saeule gewaehlt verletzt",
                                (true, false, _) => "saeule gewaehlt",
                                (false, true, _) => "saeule verletzt",
                                (false, false, _) => "saeule",
                            },
                            x: sa.rechteck.0, y: sa.rechteck.1, width: sa.rechteck.2, height: sa.rechteck.3,
                        }
                    }
                }
            }
        }
        if b.weggelassen > 0 {
            p { class: "leise", {t!(format!("{} weitere gesuchte Größen ohne Streifen.", b.weggelassen), format!("{} more sought quantities without a strip.", b.weggelassen))} }
        }
        p { class: "leise klein", {t!("Eine Säule je Zeile in der Reihenfolge des Katalogs. Kräftig: die gewählte Zeile. Rot: ein Nachweis ist verletzt. Klick wählt die Zeile.", "One bar per row in catalog order. Strong: the picked row. Red: a check fails. Clicking picks the row.")} }
        if antwort.gesamt > antwort.punkte.len() {
            p { class: "leise", {t!(format!("{} von {} Zeilen gezeigt (die der gewählten nächsten).", antwort.punkte.len(), antwort.gesamt), format!("{} of {} rows shown (those nearest the picked one).", antwort.punkte.len(), antwort.gesamt))} }
        }
        Wahltabelle { antwort: antwort.clone() }
    }
}

/// Zahlen je Zeile: gesuchte Größen, Stand der Nachweise oder der Grund ohne Lösung.
#[component]
fn Wahltabelle(antwort: WahlverlaufAntwort) -> Element {
    let a = &antwort;
    let spalten = a.gesucht.len() + a.nachweise.len();
    rsx! {
        details { class: "verlauf-details",
            summary { {t!("Zahlen", "Numbers")} }
            div { class: "verlauf-zahlen",
                table {
                    thead { tr {
                        th { {t!("Zeile", "Row")} }
                        for g in a.gesucht.iter() { th { key: "{g}", "{g}" } }
                        for n in a.nachweise.iter() { th { key: "{n.name()}", "{n.name()}" } }
                    } }
                    tbody {
                        for (i, p) in a.punkte.iter().enumerate() {
                            tr { key: "{i}",
                                class: match (i == a.ort, a.erste_haltende.as_ref() == Some(&p.zeile)) {
                                    (true, true) => "ort erste",
                                    (true, false) => "ort",
                                    (false, true) => "erste",
                                    (false, false) => "",
                                },
                                title: if a.erste_haltende.as_ref() == Some(&p.zeile) { t!("erste Zeile, die alle Nachweise erfüllt", "first row that passes all checks") } else { "" },
                                td { "{p.zeile}" }
                                match &p.stand {
                                    Ok(s) => rsx! {
                                        for (j, w) in s.werte.iter().enumerate() { td { key: "w{j}", class: "zahl", {dezimal(&crate::format::zahl(*w))} } }
                                        for (j, n) in s.nachweise.iter().enumerate() {
                                            {
                                                let (text, schlecht) = wahlbild::nachweis_text(*n);
                                                rsx! { td { key: "n{j}", class: if schlecht { "verletzt" } else { "" }, "{text}" } }
                                            }
                                        }
                                    },
                                    Err(f) => rsx! { td { colspan: "{spalten}", class: "leise", {t!(format!("keine Lösung: {f}"), format!("no solution: {f}"))} } },
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
