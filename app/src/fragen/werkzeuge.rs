//! Rechts die Werkzeuge zur Antwort: Einfluss (wer treibt das Ergebnis), Reichweite der
//! Nachweise (wie weit jeder Eingang noch darf), Rechengang und was gerechnet wurde.

use dioxus::prelude::*;
use protokoll::{Antwort, GroesseName, NachweisStand, Verzeichnis};

use super::Fragelage;
use super::lesen;
use crate::format::{self, Aussage, Satzgroesse};

/// Die Reiter rechts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Werkzeug {
    /// Matrix der Einflüsse.
    #[default]
    Einfluss,
    /// Reichweite je Nachweis.
    Reichweite,
    /// Rechengang und Potenzgesetz.
    Rechengang,
    /// Was gerechnet wurde.
    Rechnung,
}

impl Werkzeug {
    /// Alle in der Reihenfolge der Leiste.
    pub const ALLE: [Self; 4] = [
        Self::Einfluss,
        Self::Reichweite,
        Self::Rechengang,
        Self::Rechnung,
    ];

    /// Name auf dem Reiter.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Einfluss => t!("Einfluss", "Influence"),
            Self::Reichweite => t!("Reichweite", "Reach"),
            Self::Rechengang => t!("Rechengang", "Derivation"),
            Self::Rechnung => t!("Rechnung", "Computation"),
        }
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
    let jetzt = reiter();
    let gute = lage.gute();
    rsx! {
        div { class: "reiter",
            for w in Werkzeug::ALLE {
                button {
                    r#type: "button",
                    class: if w == jetzt { "aktiv" },
                    onclick: move |_| reiter.set(w),
                    "{w.name()}"
                }
            }
        }
        match gute {
            None => rsx! { p { class: "leise", {t!("Erscheint mit der ersten Antwort.", "Appears with the first answer.")} } },
            Some(a) => match jetzt {
                Werkzeug::Einfluss => rsx! { Einflussmatrix { antwort: a } },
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
    let m = lesen::einflussmatrix(&antwort);
    if m.zeilen.is_empty() {
        let text = antwort.einfluss_offen.clone().unwrap_or_else(|| {
            t!("Keine Einflüsse: Die Antwort hat keine gesuchte Größe mit Zahl.", "No influences: the answer has no sought quantity with a number.").to_owned()
        });
        return rsx! { p { class: "leise", "{text}" } };
    }
    let maxima = lesen::spaltenmaxima(&m);
    rsx! {
        p { class: "leise klein",
            {t!("Wie stark jede gesuchte Größe auf jeden Eingang reagiert, am Arbeitspunkt: +1 heißt, 1 % mehr Eingang gibt 1 % mehr Ergebnis. Oben steht, was am stärksten treibt.", "How strongly each sought quantity responds to each input at the working point: +1 means 1 % more input gives 1 % more result. The strongest drivers are on top.")}
        }
        table { class: "einfluss",
            thead { tr {
                th { {t!("Eingang", "Input")} }
                for s in m.spalten.iter() {
                    {
                        let (b, z) = lesen::benannt(s, v.groesse(s));
                        rsx! { th { key: "{s}", title: "{b}", "{z}" } }
                    }
                }
            } }
            tbody {
                for (x, zellen) in m.zeilen.iter() {
                    tr { key: "{x}",
                        td { class: "eingang",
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
                    }
                }
            }
        }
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
