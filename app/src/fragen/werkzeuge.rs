//! Rechts die Werkzeuge zur Antwort: Einfluss (wer treibt das Ergebnis), Verläufe über x
//! (nur, wenn die Antwort welche hat), Reichweite der Nachweise (wie weit jeder Eingang noch
//! darf), Rechengang und was gerechnet wurde.

use dioxus::prelude::*;
use protokoll::{Antwort, GroesseName, NachweisStand, Verzeichnis};

use super::Fragelage;
use super::band::{self, Anteilsziel};
use super::lesen;
use crate::arbeit::Abfrage;
use crate::format::{self, Aussage, Satzgroesse};

/// Die Reiter rechts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Werkzeug {
    /// Matrix der Einflüsse.
    #[default]
    Einfluss,
    /// Die Variantentabelle: angeheftete nebeneinander, das Beste je Wert (nur mit Achsen).
    Varianten,
    /// Die Verläufe über x (über t) mit Bedingungen, Marken, Band und Geisterkurven.
    Verlaeufe,
    /// Reichweite je Nachweis.
    Reichweite,
    /// Rechengang und Potenzgesetz.
    Rechengang,
    /// Was gerechnet wurde.
    Rechnung,
}

impl Werkzeug {
    /// Alle in der Reihenfolge der Leiste.
    pub const ALLE: [Self; 6] = [
        Self::Einfluss,
        Self::Varianten,
        Self::Verlaeufe,
        Self::Reichweite,
        Self::Rechengang,
        Self::Rechnung,
    ];

    /// Name auf dem Reiter.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Einfluss => t!("Einfluss", "Influence"),
            Self::Varianten => t!("Varianten", "Variants"),
            Self::Verlaeufe => t!("Verläufe", "Plots"),
            Self::Reichweite => t!("Reichweite", "Reach"),
            Self::Rechengang => t!("Rechengang", "Derivation"),
            Self::Rechnung => t!("Rechnung", "Computation"),
        }
    }
}

/// Kleinste Breite der Spalte rechts, wenn sie die Verläufe zeigt, in Pixeln: Darunter
/// werden die Bilder zu schmal zum Lesen.
const VERLAEUFE_PX: f64 = 520.0;

/// Zeigt rechts das Werkzeug Verläufe: klappt die Spalte auf und macht sie breit genug.
pub fn zeige_verlaeufe(mut reiter: Signal<Werkzeug>, mut felder: Signal<crate::werkbank::Felder>) {
    reiter.set(Werkzeug::Verlaeufe);
    let f = *felder.peek();
    let rechts = crate::werkbank::Feld::Rechts;
    let px = f64::from(f.groesse(rechts)).max(VERLAEUFE_PX);
    if f.zu(rechts) || f64::from(f.groesse(rechts)) < VERLAEUFE_PX {
        felder.set(f.mit_groesse(rechts, px));
    }
}

/// Eine Größe des Verzeichnisses für einen Satz.
fn satzgroesse<'a>(name: &'a GroesseName, v: &'a Verzeichnis) -> Satzgroesse<'a> {
    let info = v.groesse(name);
    Satzgroesse {
        name,
        einheit: info.map_or("", |i| i.einheit.as_str()),
        bereich: info.and_then(|i| i.bereich),
        beschreibung: info.map_or("", |i| i.beschreibung.as_str()),
    }
}

/// Die Werkzeuge mit ihren Reitern.
#[component]
pub fn Werkzeuge() -> Element {
    let lage = Fragelage::hole();
    let mut reiter = lage.zustand().werkzeug;
    let gute = lage.gute();
    // Den Reiter Verläufe gibt es nur, wenn die Antwort Verläufe hat.
    let mit_laeufen = gute.as_ref().is_some_and(|a| !a.laeufe.is_empty());
    // Den Reiter Varianten nur, wenn die Frage diskrete Achsen hat.
    let mit_achsen = lage.stand().is_some_and(|s| s.frage.hat_achsen());
    let reiter_da = move |w: Werkzeug| match w {
        Werkzeug::Verlaeufe => mit_laeufen,
        Werkzeug::Varianten => mit_achsen,
        _ => true,
    };
    let jetzt = Some(reiter()).filter(|w| reiter_da(*w)).unwrap_or_default();
    rsx! {
        div { class: "reiter",
            for w in Werkzeug::ALLE.into_iter().filter(|w| reiter_da(*w)) {
                button {
                    r#type: "button",
                    class: if w == jetzt { "aktiv" },
                    onclick: move |_| reiter.set(w),
                    "{w.name()}"
                }
            }
        }
        match gute {
            _ if jetzt == Werkzeug::Varianten => rsx! { super::varianten::Variantenwerkzeug {} },
            None => rsx! { p { class: "leise", {t!("Erscheint mit der ersten Antwort.", "Appears with the first answer.")} } },
            Some(a) => match jetzt {
                Werkzeug::Einfluss => rsx! { Einflussmatrix { antwort: a } },
                Werkzeug::Varianten => rsx! { super::varianten::Variantenwerkzeug {} },
                Werkzeug::Verlaeufe => rsx! { super::lauf::Laeufe { antwort: a } },
                Werkzeug::Reichweite => rsx! { Reichweiten { antwort: a } },
                Werkzeug::Rechengang => rsx! { super::rechengang::Rechengaenge { antwort: a } },
                Werkzeug::Rechnung => rsx! { super::antwort::Rechnungsangaben { antwort: a } },
            },
        }
    }
}

/// Wie stark jede gesuchte Größe auf jeden Eingang reagiert.
#[component]
fn Einflussmatrix(antwort: Antwort) -> Element {
    let v = &antwort.verzeichnis;
    let mut m = lesen::einflussmatrix(&antwort);
    // Feste Größen (`fixed`) stehen nicht im Einfluss.
    let konstanten = Fragelage::hole()
        .stand()
        .map(|s| s.frage.konstanten)
        .unwrap_or_default();
    let fest = m.zeilen.len();
    m.zeilen.retain(|(g, _)| !konstanten.contains(g));
    let fest = fest - m.zeilen.len();
    if m.zeilen.is_empty() {
        let text = antwort.einfluss_offen.clone().unwrap_or_else(|| {
            t!(
                "Keine Einflüsse: Die Antwort hat keine gesuchte Größe mit Zahl.",
                "No influences: the answer has no sought quantity with a number."
            )
            .to_owned()
        });
        return rsx! { p { class: "leise", "{text}" } };
    }
    let maxima = lesen::spaltenmaxima(&m);
    let mit_null = m.zeilen.iter().any(|(_, zellen)| {
        zellen
            .iter()
            .flatten()
            .any(|e| e.richtung == protokoll::Richtung::KeinEinfluss)
    });
    let mit_strich = m.zeilen.iter().any(|(_, zellen)| zellen.contains(&None));
    // Anteil an der Streuung (Unschärfe): je unsicherer Größe, für das gewählte Ziel, sonst
    // die erste gesuchte Größe.
    let lage = Fragelage::hole();
    let z = lage.zustand();
    let mut ziel = use_signal(|| None::<Anteilsziel>);
    let ziele: Vec<(Anteilsziel, String)> = m
        .spalten
        .iter()
        .map(|g| {
            (
                Anteilsziel::Gesucht(g.clone()),
                lesen::benannt(g, v.groesse(g)).1,
            )
        })
        .chain(antwort.nachweise.iter().map(|n| {
            (
                Anteilsziel::Nachweis(n.block.name().clone()),
                n.block.name().to_string(),
            )
        }))
        .collect();
    // Nur Ziele, die wirklich streuen (Band mit Breite): sonst wäre die Spalte leer und
    // verschwände nach der Wahl samt Auswahl.
    let ziele: Vec<(Anteilsziel, String)> = match &*z.unschaerfe.ergebnis.read() {
        Abfrage::Da(Some(Ok(u))) => ziele
            .into_iter()
            .filter(|(x, _)| !band::anteile(u, x).is_empty())
            .collect(),
        _ => Vec::new(),
    };
    let gewaehlt = ziel()
        .filter(|z| ziele.iter().any(|(x, _)| x == z))
        .or_else(|| ziele.first().map(|(x, _)| x.clone()));
    let anteil: Vec<(protokoll::GroesseName, f64)> =
        match (&*z.unschaerfe.ergebnis.read(), &gewaehlt) {
            (Abfrage::Da(Some(Ok(u))), Some(g)) => band::anteile(u, g),
            _ => Vec::new(),
        };
    let anteil_von =
        |x: &protokoll::GroesseName| anteil.iter().find(|(g, _)| g == x).map(|(_, a)| *a);
    let mit_anteil = !anteil.is_empty();
    let gewaehlt_index = gewaehlt
        .as_ref()
        .and_then(|g| ziele.iter().position(|(x, _)| x == g))
        .unwrap_or(0);
    rsx! {
        p { class: "leise klein",
            {t!("Wie stark jede gesuchte Größe auf jeden Eingang reagiert, am Arbeitspunkt: +1 heißt, 1 % mehr Eingang gibt 1 % mehr Ergebnis. Oben steht, was am stärksten treibt.", "How strongly each sought quantity responds to each input at the working point: +1 means 1 % more input gives 1 % more result. The strongest drivers are on top.")}
        }
        if fest > 0 {
            p { class: "leise klein",
                {t!(format!("{fest} feste Größen (konstant) ausgeblendet."), format!("{fest} fixed quantities hidden."))}
            }
        }
        div { class: "einfluss-rahmen",
        table { class: "einfluss",
            thead { tr {
                th { {t!("Eingang", "Input")} }
                for s in m.spalten.iter() {
                    {
                        let (b, z) = lesen::benannt(s, v.groesse(s));
                        // Beschreibung über dem Zeichen; bei Platzmangel wird nur sie gekürzt.
                        rsx! {
                            th { key: "{s}", class: "spaltenkopf", title: "{b} {z}",
                                if !b.is_empty() {
                                    div { class: "kopf-beschreibung", "{b}" }
                                }
                                "{z}"
                            }
                        }
                    }
                }
                if mit_anteil {
                    th { class: "anteil",
                        title: t!("Wie breit der Streubereich wäre, wenn nur diese Größe in ihrer Spanne streut, im Verhältnis zum ganzen: hier lohnt es, die Unsicherheit zu verkleinern.", "How wide the scatter range would be if only this quantity scattered within its span, relative to the whole: here it pays to reduce the uncertainty."),
                        div { {t!("Streuanteil am Ergebnis", "Share in the spread of")} }
                        select {
                            onchange: {
                                let ziele = ziele.clone();
                                move |e: Event<FormData>| {
                                    let i: usize = e.value().parse().unwrap_or(0);
                                    ziel.set(ziele.get(i).map(|(x, _)| x.clone()));
                                }
                            },
                            for (i, (_, name)) in ziele.iter().enumerate() {
                                option { key: "{i}", value: "{i}", selected: i == gewaehlt_index, "{name}" }
                            }
                        }
                    }
                }
            } }
            tbody {
                for (x, zellen) in m.zeilen.iter() {
                    tr { key: "{x}",
                        onmouseenter: {
                            let x = x.clone();
                            let mut geist = z.lauf.geist_ueber;
                            move |_| geist.set(Some(x.clone()))
                        },
                        onmouseleave: {
                            let mut geist = z.lauf.geist_ueber;
                            move |_| geist.set(None)
                        },
                        td { class: "eingang",
                            title: t!("Klick: Verlauf über diese Größe unten zeigen", "Click: show the curve over this quantity below"),
                            onclick: {
                                let x = x.clone();
                                move |_| {
                                    let x = x.clone();
                                    lage.aendere(move |s| s.waehle_verlauf(x));
                                }
                            },
                            {
                                let (b, z) = lesen::benannt(x, v.groesse(x));
                                rsx! {
                                    if !b.is_empty() { span { "{b} " } }
                                    span { class: "zeichen", "{z}" }
                                }
                            }
                        }
                        for (i, zelle) in zellen.iter().enumerate() {
                            td { key: "{i}", class: "zelle",
                                if let (Some(e), Some(z), Some(max)) = (zelle, m.spalten.get(i), maxima.get(i)) {
                                    {
                                        let einheit_z = v.groesse(z).map_or("", |g| g.einheit.as_str());
                                        let satz = format::satz(Aussage::Wirkung { bekannt: satzgroesse(x, v), gesucht: satzgroesse(z, v), einfluss: *e });
                                        let text = format::einfluss_text(*e, satzgroesse(x, v), einheit_z);
                                        let klasse = match e.richtung {
                                            protokoll::Richtung::Steigt => "balken steigt",
                                            protokoll::Richtung::Faellt => "balken faellt",
                                            protokoll::Richtung::KeinEinfluss => "balken",
                                        };
                                        rsx! {
                                            div { title: "{satz}",
                                                span { class: "zahl", "{text}" }
                                                span { class: "zellbahn",
                                                    span { class: klasse, style: "width: {lesen::zellbreite(e, *max):.0}%" }
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    span { class: "leise", "–" }
                                }
                            }
                        }
                        if mit_anteil {
                            td { class: "zelle anteil",
                                if let Some(a) = anteil_von(x) {
                                    div {
                                        span { class: "zahl", "{format::kurz(a * 100.0)} %" }
                                        span { class: "zellbahn", span { class: "balken anteil", style: "width: {a * 100.0:.0}%" } }
                                    }
                                } else {
                                    span { class: "leise", "–" }
                                }
                            }
                        }
                    }
                }
                // Streuende Spaltengrößen (`rho` über Werkstoff) sind keine Eingänge der Matrix,
                // tragen aber zum Band bei: eigene Zeile „Tabelle: Beschreibung Zeichen“.
                for (x, a) in anteil.iter().filter(|(g, _)| !m.zeilen.iter().any(|(z, _)| z == g)) {
                    tr { key: "streu-{x}",
                        td { class: "eingang",
                            title: t!("Streut in der gewählten Zeile der Tabelle", "Scatters in the picked row of the table"),
                            {
                                let (b, zeichen) = lesen::benannt(x, v.groesse(x));
                                let tabelle = v.groesse(x).and_then(|g| g.spalte.as_ref()).map(|s| s.tabelle.clone());
                                rsx! {
                                    if let Some(t) = tabelle { span { "{t}: " } }
                                    if !b.is_empty() { span { "{b} " } }
                                    span { class: "zeichen", "{zeichen}" }
                                }
                            }
                        }
                        for i in 0..m.spalten.len() {
                            td { key: "{i}", class: "zelle", span { class: "leise", "–" } }
                        }
                        td { class: "zelle anteil",
                            div {
                                span { class: "zahl", "{format::kurz(a * 100.0)} %" }
                                span { class: "zellbahn", span { class: "balken anteil", style: "width: {a * 100.0:.0}%" } }
                            }
                        }
                    }
                }
            }
        }
        }
        if mit_null {
            p { class: "leise klein",
                {t!("0: Der Eingang hängt mit dem Ergebnis zusammen, sein Einfluss verschwindet aber genau an diesem Punkt (etwa weil das Ergebnis hier null ist, wie bei einer abgeglichenen Brücke). An einem anderen Punkt kann er auftauchen.", "0: the input is linked to the result, but its influence vanishes exactly at this point (for example because the result is zero here, as in a balanced bridge). At another point it can appear.")}
            }
        }
        if mit_strich {
            p { class: "leise klein",
                {t!("–: Kein Weg von diesem Eingang zu dieser Größe; sie hängt an keinem Punkt davon ab.", "–: no path from this input to this quantity; it does not depend on it at any point.")}
            }
        }
        super::diskret::NachbarWirkung { antwort: antwort.clone() }
    }
}

/// Je Nachweis, wie weit jeder Eingang noch gehen darf, bis er bindet (erste Näherung).
#[component]
fn Reichweiten(antwort: Antwort) -> Element {
    let v = &antwort.verzeichnis;
    let bewertete: Vec<_> = antwort
        .nachweise
        .iter()
        .filter_map(|n| match &n.stand {
            NachweisStand::Bewertet(b) => Some((n.block.name().clone(), b.clone())),
            NachweisStand::NichtBewertbar { .. } => None,
        })
        .collect();
    if bewertete.is_empty() {
        return rsx! { p { class: "leise", {t!("Die Frage hat keinen bewerteten Nachweis.", "The question has no assessed check.")} } };
    }
    rsx! {
        for (name, b) in bewertete {
            section { key: "{name}", class: "reichweite",
                h3 { "{name}" }
                ul {
                    for (i, ab) in b.abstaende().eintraege().iter().enumerate() {
                        li { key: "{i}",
                            {format::satz(Aussage::Reichweite {
                                bekannt: satzgroesse(&ab.bekannt, v),
                                nachweis: &name,
                                zustand: b.zustand(),
                                abstand: ab.abstand,
                            })}
                        }
                    }
                }
                if b.abstaende().weggelassen() > 0 {
                    p { class: "rest", {t!(format!("{} weitere", b.abstaende().weggelassen()), format!("{} more", b.abstaende().weggelassen()))} }
                }
            }
        }
    }
}
