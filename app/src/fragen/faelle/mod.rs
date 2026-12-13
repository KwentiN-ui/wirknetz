//! Abschnitt „Fälle“ der Antwort: je Fallblock der aktive Fall, aufgeklappt alle Fälle (eine
//! Stufentabelle als Tabelle) und die geprüften Vergleiche mit ihren Grenzabständen; je
//! Kennlinie das aktive Segment in einer kleinen Zeichnung, die Stützpunkte auf Wunsch. Eine
//! Fallgrenze sieht aus wie die Grenze eines Nachweises, nur dass dahinter eine andere
//! Gleichung gilt statt einer Verletzung. Wechselt ein Fallblock beim Ziehen seinen Fall,
//! leuchtet seine Zeile kurz auf; der nächste Wechsel über einer Größe steht als Marke über
//! ihrem Schieber.

pub mod lesen;

use dioxus::prelude::*;
use protokoll::{
    Antwort, Blockinhalt, Blockkennung, FallName, Fallstand, Segmentstand, StuetzpunktAnfrage,
    StufenInfo,
};

use super::Fragelage;
use super::daten;
use crate::arbeit::{Abfrage, use_abfrage};
use crate::format;

/// Zustand des Abschnitts im Fenster: aufgeklappte Fallblöcke und die, deren Fall bei der
/// letzten Antwort wechselte.
#[derive(Clone, Copy)]
pub struct Fallzustand {
    /// Aufgeklappte Fallblöcke.
    pub offen: Signal<Vec<Blockkennung>>,
    /// Fallblöcke, deren aktiver Fall bei der letzten Antwort wechselte.
    pub gewechselt: Signal<Vec<Blockkennung>>,
}

impl Fallzustand {
    /// Leer (kein Hook).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            offen: Signal::new(Vec::new()),
            gewechselt: Signal::new(Vec::new()),
        }
    }
}

/// Die Fälle und Kennlinien einer Antwort; nichts, wenn der Ausschnitt keine hat.
#[component]
pub fn Faelle(antwort: Antwort) -> Element {
    let a = &antwort;
    if a.faelle.gesamt() == 0 && a.segmente.gesamt() == 0 {
        return rsx! {};
    }
    let ueberschrift = match (a.faelle.gesamt() > 0, a.segmente.gesamt() > 0) {
        (true, true) => t!("Fälle und Kennlinien", "Cases and curves"),
        (false, true) => t!("Kennlinien", "Curves"),
        (_, false) => t!("Fälle", "Cases"),
    };
    let rest = |gezeigt: usize, gesamt: usize| {
        (gesamt > gezeigt).then(|| {
            t!(
                format!("{gezeigt} von {gesamt} gezeigt"),
                format!("{gezeigt} of {gesamt} shown")
            )
        })
    };
    let rest_faelle = rest(a.faelle.eintraege().len(), a.faelle.gesamt());
    let rest_segmente = rest(a.segmente.eintraege().len(), a.segmente.gesamt());
    rsx! {
        section { class: "faelle",
            h3 { "{ueberschrift}" }
            for f in a.faelle.eintraege().iter().cloned() {
                Fallzeile { key: "{f.block}", fall: f, antwort: antwort.clone() }
            }
            if let Some(r) = rest_faelle { p { class: "rest", "{r}" } }
            for s in a.segmente.eintraege().iter().cloned() {
                Segmentzeile { key: "{s.block}", segment: s, antwort: antwort.clone() }
            }
            if let Some(r) = rest_segmente { p { class: "rest", "{r}" } }
        }
    }
}

/// Ein Fallblock: Kopf mit aktivem Fall und Gleichung, aufgeklappt Fälle und Prüfungen.
#[component]
fn Fallzeile(fall: Fallstand, antwort: Antwort) -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand().faelle;
    let mut offen = z.offen;
    let ist_offen = offen.read().contains(&fall.block);
    let hervor = z.gewechselt.read().contains(&fall.block);
    let info = antwort.verzeichnis.block(fall.block.name()).cloned();
    let block = fall.block.clone();
    rsx! {
        div { class: if hervor { "fall gewechselt" } else { "fall" },
            button {
                r#type: "button",
                class: "fall-kopf",
                title: if ist_offen { t!("zuklappen", "collapse") } else { t!("Fälle und Prüfungen zeigen", "show cases and checks") },
                onclick: move |_| {
                    let b = block.clone();
                    offen.with_mut(|o| {
                        if let Some(i) = o.iter().position(|x| *x == b) {
                            o.remove(i);
                        } else {
                            o.push(b);
                        }
                    });
                },
                span { class: "klappzeichen", if ist_offen { "▾" } else { "▸" } }
                span { class: "zeichen", "{fall.block}" }
                span { class: "leise", ": " }
                span { class: "aktiv", "{fall.aktiv}" }
                span { class: "leise", ", " }
                code { "{fall.gleichung}" }
            }
            if ist_offen {
                if let Some(b) = info {
                    FaelleListe { inhalt: b.inhalt.clone(), aktiv: fall.aktiv.clone() }
                }
                Pruefungen { fall: fall.clone() }
            }
        }
    }
}

/// Die Fälle eines Fallblocks untereinander, der aktive hervorgehoben; eine Stufentabelle als
/// Tabelle.
#[component]
fn FaelleListe(inhalt: Blockinhalt, aktiv: FallName) -> Element {
    let Blockinhalt::Faelle { faelle, stufen } = inhalt else {
        return rsx! {};
    };
    if let Some(t) = stufen {
        // Bei `je Auswahl` gehört die Spalte zur Wahl, die der aktive Fall prüft.
        let spalte = faelle
            .eintraege()
            .iter()
            .find(|f| f.name == aktiv)
            .and_then(|f| match &f.bedingung {
                protokoll::Bedingung::Wenn { ist, .. } => ist
                    .iter()
                    .find_map(|w| t.spalten.iter().position(|s| *s == w.zeile.als_str())),
                protokoll::Bedingung::Sonst => None,
            });
        return rsx! { Stufentabelle { stufen: t, aktiv, spalte } };
    }
    let weitere = faelle.weggelassen();
    rsx! {
        ol { class: "faelle-liste",
            for f in faelle.eintraege().iter().cloned() {
                li {
                    key: "{f.name}",
                    class: if f.name == aktiv { "aktiv" },
                    title: "{lesen::bedingung_text(&f.bedingung)}",
                    span { class: "fallname", "{f.name}" }
                    ": "
                    code { "{f.gleichung}" }
                }
            }
        }
        if weitere > 0 {
            p { class: "rest", {t!(format!("und {weitere} weitere"), format!("and {weitere} more"))} }
        }
    }
}

/// Eine Stufentabelle: Grenze über der Größe, Wert der Zielgröße; die Zeile des aktiven Falls
/// hervorgehoben.
#[component]
fn Stufentabelle(stufen: StufenInfo, aktiv: FallName, spalte: Option<usize>) -> Element {
    let t = &stufen;
    let kopf: Vec<String> = if t.spalten.is_empty() {
        vec![t.ziel.to_string()]
    } else {
        t.spalten
            .iter()
            .map(|s| format!("{} {s}", t.ziel))
            .collect()
    };
    let weitere = t.zeilen.weggelassen();
    rsx! {
        table { class: "stufen",
            thead {
                tr {
                    th { "{t.ueber}" }
                    for (i, k) in kopf.into_iter().enumerate() {
                        th { key: "{i}", class: if spalte == Some(i) { "spalte" }, "{k}" }
                    }
                }
            }
            tbody {
                for (n, z) in t.zeilen.eintraege().iter().enumerate() {
                    tr { key: "{n}", class: if z.fall == aktiv { "aktiv" },
                        td { {z.bis.map_or_else(|| "else".to_owned(), |b| format!("upto {}", format::knapp(b)))} }
                        for (i, w) in z.werte.iter().enumerate() {
                            td {
                                key: "{i}",
                                class: match (spalte == Some(i), z.fall == aktiv) {
                                    (true, true) => "zahl spalte treffer",
                                    (true, false) => "zahl spalte",
                                    (false, _) => "zahl",
                                },
                                code { "{w}" }
                            }
                        }
                    }
                }
            }
        }
        if weitere > 0 {
            p { class: "rest", {t!(format!("und {weitere} weitere"), format!("and {weitere} more"))} }
        }
    }
}

/// Die geprüften Vergleiche wie Nachweise, nicht als Verletzung gefärbt.
#[component]
fn Pruefungen(fall: Fallstand) -> Element {
    let zeilen = lesen::pruefzeilen(&fall);
    let weitere = fall.pruefungen.weggelassen();
    rsx! {
        table { class: "pruefungen",
            thead {
                tr {
                    th { {t!("Fall", "Case")} }
                    th { {t!("Vergleich", "Comparison")} }
                    th { {t!("Stand", "Status")} }
                    th { "" }
                    th { {t!("Grenzabstände", "Limit margins")} }
                }
            }
            tbody {
                for (i, z) in zeilen.into_iter().enumerate() {
                    tr { key: "{i}",
                        td { class: "fallname", "{z.fall}" }
                        td { code { "{z.vergleich}" } }
                        td { class: "zahl", "{z.stand}" }
                        td {
                            match z.trifft {
                                Some(true) => t!("trifft zu", "holds"),
                                Some(false) => t!("trifft nicht zu", "does not hold"),
                                None => t!("nicht bewertbar", "not assessable"),
                            }
                        }
                        td { class: "satz",
                            ul { class: "wechsel",
                                for (j, s) in z.saetze.into_iter().enumerate() { li { key: "{j}", "{s}" } }
                                if z.weitere > 0 {
                                    li { class: "rest", {t!(format!("und {} weitere", z.weitere), format!("and {} more", z.weitere))} }
                                }
                            }
                        }
                    }
                }
            }
        }
        if weitere > 0 {
            p { class: "rest", {t!(format!("und {weitere} weitere Vergleiche"), format!("and {weitere} more comparisons"))} }
        }
    }
}

/// Eine Kennlinie mit ihrem aktiven Segment.
#[component]
fn Segmentzeile(segment: Segmentstand, antwort: Antwort) -> Element {
    let s = &segment;
    let v = &antwort.verzeichnis;
    let kennlinie = v.block(s.block.name()).and_then(|b| match &b.inhalt {
        Blockinhalt::Kennlinie(k) => Some(k.clone()),
        Blockinhalt::Formel | Blockinhalt::Faelle { .. } | Blockinhalt::Katalogspalte { .. } => {
            None
        }
    });
    let x = super::lesen::im_satz(&s.x, v);
    rsx! {
        div { class: "segment",
            p {
                span { class: "zeichen", "{s.block}" }
                {t!(
                    format!(": zwischen {x} = {} und {}", format::kurz(s.von.x), format::kurz(s.bis.x)),
                    format!(": between {x} = {} and {}", format::kurz(s.von.x), format::kurz(s.bis.x))
                )}
                span { class: "rest",
                    {t!(
                        format!(" ({} = {} bis {})", s.y, format::kurz(s.von.y), format::kurz(s.bis.y)),
                        format!(" ({} = {} to {})", s.y, format::kurz(s.von.y), format::kurz(s.bis.y))
                    )}
                }
            }
            if let Some(k) = kennlinie {
                Kennlinie {
                    modell: antwort.modell.clone(),
                    block: s.block.name().clone(),
                    kennlinie: k,
                    segment: Some((s.von, s.bis)),
                }
            }
        }
    }
}

/// Eine Kennlinie als Zeile: Bereich, Punktzahl, kleine Zeichnung (das aktive Segment betont)
/// und die Stützpunkte auf eigene Anfrage.
#[component]
pub fn Kennlinie(
    modell: protokoll::ModellName,
    block: protokoll::BlockName,
    kennlinie: protokoll::KennlinieInfo,
    segment: Option<(protokoll::Stuetzpunkt, protokoll::Stuetzpunkt)>,
) -> Element {
    let lage = Fragelage::hole();
    let k = &kennlinie;
    let (punkte, strecke) = lesen::skizze(k, segment);
    let text = t!(
        format!(
            "{} über {} von {} bis {}, {} Stützpunkte",
            k.y,
            k.x,
            format::kurz(k.bereich.unten),
            format::kurz(k.bereich.oben),
            k.punkte
        ),
        format!(
            "{} over {} from {} to {}, {} support points",
            k.y,
            k.x,
            format::kurz(k.bereich.unten),
            format::kurz(k.bereich.oben),
            k.punkte
        )
    );
    let mut zeigen = use_signal(|| false);
    let anfrage = StuetzpunktAnfrage {
        modell,
        block,
        ab: 0,
    };
    let liste = use_abfrage(
        move || {
            if !zeigen() {
                return None;
            }
            let o = lage.offen()?;
            Some((o.ordner, anfrage.clone(), lage.ordnerstand()))
        },
        |k| k.map(daten::stuetzpunkte),
    );
    let b = lesen::SKIZZE_B;
    let h = lesen::SKIZZE_H;
    rsx! {
        div { class: "kennlinie",
            svg {
                class: "skizze",
                width: "{b}",
                height: "{h}",
                view_box: "0 0 {b} {h}",
                polyline { points: "{punkte}" }
                if let Some([x1, y1, x2, y2]) = strecke {
                    line { class: "aktiv", x1: "{x1}", y1: "{y1}", x2: "{x2}", y2: "{y2}" }
                }
            }
            span { class: "rest", "{text}" }
            button {
                r#type: "button",
                class: "klein",
                onclick: move |_| zeigen.toggle(),
                if zeigen() { {t!("Stützpunkte verbergen", "Hide support points")} } else { {t!("Stützpunkte zeigen", "Show support points")} }
            }
            match &*liste.read() {
                Abfrage::Da(Some(Ok(l))) => rsx! {
                    table { class: "stuetzpunkte",
                        tbody {
                            for (i, p) in l.eintraege().iter().enumerate() {
                                tr { key: "{i}",
                                    td { class: "zahl", {crate::sprache::dezimal(&format::zahl(p.x))} }
                                    td { class: "zahl", {crate::sprache::dezimal(&format::zahl(p.y))} }
                                }
                            }
                        }
                    }
                    if l.weggelassen() > 0 {
                        p { class: "rest", {t!(format!("und {} weitere", l.weggelassen()), format!("and {} more", l.weggelassen()))} }
                    }
                },
                Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
                Abfrage::Da(None) | Abfrage::Laeuft | Abfrage::Ausgefallen => rsx! {},
            }
        }
    }
}

/// Merkt die Fallblöcke, deren Fall von `vorher` zu `jetzt` wechselte (für das kurze
/// Aufleuchten); ohne vorherige Antwort derselben Datei keine.
pub fn merke_wechsel(z: Fallzustand, vorher: Option<&Antwort>, jetzt: &Antwort) {
    let mut g = z.gewechselt;
    let neu = vorher
        .map(|v| lesen::gewechselt(v, jetzt))
        .unwrap_or_default();
    if *g.peek() != neu {
        g.set(neu);
    }
}

/// Die Marke des nächsten Fallwechsels über dem Schieber einer Größe: Lage in 0 … 1 der
/// Schieberbahn und Satz für den Titel.
#[must_use]
pub fn marke(
    antwort: &Antwort,
    g: &protokoll::GroesseName,
    jetzt: f64,
    lage_von: impl Fn(f64) -> Option<f64>,
) -> Option<(f64, String)> {
    let (abstand, satz) = lesen::naechster_wechsel(antwort, g)?;
    let ziel = lesen::wechselstelle(abstand, jetzt)?;
    let p = lage_von(ziel)?;
    (0.0..=1.0).contains(&p).then_some((p, satz))
}
