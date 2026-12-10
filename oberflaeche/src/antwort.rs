//! Bereich 2: Antwort in fester Gestalt, immer in dieser Reihenfolge: Ergebnis, Waage,
//! Stützen, Reichweite, Fälle.

use leptos::prelude::*;
use protokoll::{Abstand, AbstandErsterOrdnung, Bewertung, Liste, Verzeichnis, Zustand};

use crate::format::{Aussage, Satzgroesse, einfluss_text, form, satz, zahl};
use crate::teile::{Rest, groessenname, zustand};

fn einheit<'v>(verzeichnis: &'v Verzeichnis, name: &protokoll::GroesseName) -> &'v str {
    verzeichnis.groesse(name).map_or("", |g| g.einheit.as_str())
}

/// Eine Größe für einen Satz, mit Einheit und Bereich aus dem Verzeichnis.
pub(crate) fn satzgroesse<'a>(
    verzeichnis: &'a Verzeichnis,
    name: &'a protokoll::GroesseName,
) -> Satzgroesse<'a> {
    Satzgroesse {
        name,
        einheit: einheit(verzeichnis, name),
        bereich: verzeichnis.groesse(name).and_then(|g| g.bereich),
        beschreibung: verzeichnis
            .groesse(name)
            .map_or("", |g| g.beschreibung.as_str()),
    }
}

/// Wert eines Einflusses im Maß seines Satzes, die Form als Titel.
fn einfluss_zelle(
    e: protokoll::Einfluss,
    x: Satzgroesse<'_>,
    einheit_z: &str,
) -> impl IntoView + use<> {
    view! { <td class="zahl" title=form(e.form)>{einfluss_text(e, x, einheit_z)}</td> }
}

/// Der Hinweis über einer Antwort, die auf dem letzten Stand ohne Fehler gerechnet ist, mit
/// der ersten Meldung; `None`, wenn mit dem aktuellen Text gerechnet ist.
#[must_use]
pub fn letzter_guter_stand(rechenstand: &protokoll::Rechenstand) -> Option<String> {
    match &rechenstand.modell {
        protokoll::Modellgueltigkeit::Fehlerfrei => None,
        protokoll::Modellgueltigkeit::LetzterGuterStand { meldungen, erste } => Some(t!(
            format!(
                "Die Datei hat Fehler; gerechnet ist der letzte Stand ohne Fehler. {}, Zeile {}: {}{}",
                erste.datei,
                erste.stelle.zeile,
                erste.satz,
                if *meldungen > 1 {
                    t!(
                        format!(" (und {} weitere Meldungen)", meldungen - 1),
                        format!(" (and {} more messages)", meldungen - 1)
                    )
                } else {
                    String::new()
                }
            ),
            format!(
                "The file has errors; the result uses the last state without errors. {}, line {}: {}{}",
                erste.datei,
                erste.stelle.zeile,
                erste.satz,
                if *meldungen > 1 {
                    t!(
                        format!(" (und {} weitere Meldungen)", meldungen - 1),
                        format!(" (and {} more messages)", meldungen - 1)
                    )
                } else {
                    String::new()
                }
            )
        )),
    }
}

/// Kopf und Tabelle eines bewerteten Nachweises: Auslastung oder Abstand, je bekannter
/// Größe der Abstand zur Grenze.
pub(crate) fn bewertung(
    b: &Bewertung,
    nachweis: &protokoll::BlockName,
    v: &Verzeichnis,
) -> AnyView {
    let (kopf, spalte) = match b {
        Bewertung::Auslastung(r) => (
            t!(
                format!("Auslastung {}, {}", zahl(r.auslastung), zustand(r.zustand)),
                format!("Utilisation {}, {}", zahl(r.auslastung), zustand(r.zustand))
            ),
            t!("Einfluss auf die Auslastung", "Influence on utilisation"),
        ),
        Bewertung::Abstand(s) => (
            t!(
                format!(
                    "Abstand {}, {} (links {}, rechts {})",
                    zahl(s.abstand),
                    zustand(s.zustand),
                    zahl(s.links),
                    zahl(s.rechts)
                ),
                format!(
                    "Margin {}, {} (left {}, right {})",
                    zahl(s.abstand),
                    zustand(s.zustand),
                    zahl(s.links),
                    zahl(s.rechts)
                )
            ),
            t!("Einfluss auf den Abstand", "Influence on the margin"),
        ),
    };
    let verletzt = b.zustand() == Zustand::Verletzt;
    let tabelle = abstaende(b.abstaende(), b.zustand(), nachweis, v);
    view! {
        <p class:verletzt=verletzt>{kopf}</p>
        <table>
            <thead><tr><th>{t!("über", "over")}</th><th>{spalte}</th><th>{t!("bis zur Grenze", "to the limit")}</th><th>{t!("Satz", "Sentence")}</th></tr></thead>
            <tbody>{tabelle}</tbody>
        </table>
        <Rest gezeigt=b.abstaende().eintraege().len() gesamt=b.abstaende().gesamt()/>
        <p class="rest">{t!("Abstand zur Grenze: Näherung erster Ordnung, als Faktor für positive Größen, als Wert für Größen mit Vorzeichen.", "Distance to the limit: first-order approximation, as a factor for positive quantities, as a value for signed quantities.")}</p>
    }
    .into_any()
}

fn abstaende(
    liste: &Liste<AbstandErsterOrdnung>,
    zustand: Zustand,
    nachweis: &protokoll::BlockName,
    v: &Verzeichnis,
) -> impl IntoView + use<> {
    liste
        .eintraege()
        .iter()
        .map(|a| {
            let grenze = match a.abstand {
                Abstand::Faktor(f) => {
                    t!(format!("Faktor {}", zahl(f)), format!("factor {}", zahl(f)))
                }
                Abstand::Wert(x) => t!(
                    format!("Grenze bei {} = {}", a.bekannt, zahl(x)),
                    format!("limit at {} = {}", a.bekannt, zahl(x))
                ),
                Abstand::Fern => t!("fern", "far").to_owned(),
                Abstand::KeinEinfluss => t!("kein Einfluss", "no influence").to_owned(),
            };
            let text = satz(Aussage::Reichweite {
                bekannt: satzgroesse(v, &a.bekannt),
                nachweis,
                zustand,
                abstand: a.abstand,
            });
            view! {
                <tr>
                    <td class="name">{groessenname(&a.bekannt, v)}</td>
                    {einfluss_zelle(a.einfluss, satzgroesse(v, &a.bekannt), "")}
                    <td class="zahl">{grenze}</td>
                    <td class="satz">{text}</td>
                </tr>
            }
        })
        .collect_view()
}
