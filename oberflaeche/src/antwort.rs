//! Bereich 2: Antwort in fester Gestalt, immer in dieser Reihenfolge: Ergebnis, Waage,
//! Stützen, Reichweite, Fälle.

use std::fmt::Write as _;

use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use protokoll::{
    Abstand, AbstandErsterOrdnung, Antwort, Bewertung, Fruehergebnis, Liste, NachweisStand,
    VerlaufWahl, Verzeichnis, Zustand,
};

use crate::arbeit::Hervor;
use crate::faelle::faelle_abschnitt;
use crate::format::{Aussage, Satzgroesse, einfluss_text, form, mass_faktor, satz, wirkung, zahl};
use crate::frueh::{
    heben_abschnitt, kennzeichnung, naeherung_text, nicht_bewertet_satz, ohne_zahl,
};
use crate::rechengang::RechengangBereich;
use crate::teile::{
    Balken, Meldung, MeldungArt, Rest, blockname, gezeigt, groessenname, mit_einheit, mit_pfad_und,
    richtung, zustand,
};
use crate::verlauf::{VerlaufBereich, VerlaufStand, adresse_mit};

fn einheit<'v>(verzeichnis: &'v Verzeichnis, name: &protokoll::GroesseName) -> &'v str {
    verzeichnis.groesse(name).map_or("", |g| g.einheit.as_str())
}

/// Je Wahl der Antwort eine Zeile unter den Einflüssen; ihr Name öffnet den Verlauf über
/// die Zeilen der Auswahl.
fn wahlzeilen(
    antwort: &Antwort,
    gesucht: &protokoll::GroesseName,
    abfrage: Memo<leptos_router::params::ParamsMap>,
) -> impl IntoView + use<> {
    antwort
        .wahlen
        .iter()
        .map(|w| {
            let modell = antwort.modell.clone();
            let (g, a) = (gesucht.clone(), w.auswahl.clone());
            let ziel = {
                let (g, a) = (g.clone(), a.clone());
                move || {
                    crate::wahlverlauf::adresse_wahlverlauf(&modell, &abfrage.get(), Some((&g, &a)))
                }
            };
            let gewaehlt = move || crate::wahlverlauf::ist_gewaehlt(&g, &a);
            view! {
                <tr class="wahl" class:gewaehlt=gewaehlt>
                    <td class="name">
                        <a href=ziel title="Verlauf über die Zeilen zeigen">{w.auswahl.to_string()}</a>
                    </td>
                    <td>"Wahl"</td>
                    <td>"–"</td>
                    <td class="satz">{format!("gewählt: {}; der Verlauf zeigt jede Zeile", w.zeile)}</td>
                </tr>
            }
        })
        .collect_view()
}

/// Eine Größe für einen Satz, mit Einheit und Bereich aus dem Verzeichnis.
fn satzgroesse<'a>(
    verzeichnis: &'a Verzeichnis,
    name: &'a protokoll::GroesseName,
) -> Satzgroesse<'a> {
    Satzgroesse {
        name,
        einheit: einheit(verzeichnis, name),
        bereich: verzeichnis.groesse(name).and_then(|g| g.bereich),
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

/// Kopf einer Waage: der Exponent mit Namen, sonst im Maß des Satzes.
fn waage_mass(e: protokoll::Einfluss, x: Satzgroesse<'_>, einheit_z: &str) -> String {
    match e.form {
        protokoll::Wirkform::Exponent => format!("Exponent {}", wirkung(e)),
        _ => einfluss_text(e, x, einheit_z),
    }
}

/// Der Hinweis über einer Antwort, die auf dem letzten Stand ohne Fehler gerechnet ist, mit
/// der ersten Meldung; `None`, wenn mit dem aktuellen Text gerechnet ist.
#[must_use]
pub fn letzter_guter_stand(rechenstand: &protokoll::Rechenstand) -> Option<String> {
    match &rechenstand.modell {
        protokoll::Modellgueltigkeit::Fehlerfrei => None,
        protokoll::Modellgueltigkeit::LetzterGuterStand { meldungen, erste } => Some(format!(
            "Die Datei hat Fehler; gerechnet ist der letzte Stand ohne Fehler. {}, Zeile {}: {}{}",
            erste.datei,
            erste.stelle.zeile,
            erste.satz,
            if *meldungen > 1 {
                format!(" (und {} weitere Meldungen)", meldungen - 1)
            } else {
                String::new()
            }
        )),
    }
}

/// Die Antwort.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos-Komponenten erhalten ihre Eigenschaften als Wert"
)]
#[component]
pub fn AntwortBereich(antwort: Antwort) -> impl IntoView {
    let v = &antwort.verzeichnis;
    let hinweis = {
        let a = &antwort.ausschnitt;
        let mut text = format!(
            "Ausschnitt: {} Größen, {} Blöcke, {} Newton-Schritte.",
            a.groessen, a.bloecke, a.schritte
        );
        let s = antwort.start_auskunft;
        let mut herkunft = Vec::new();
        if s.aus_werten > 0 {
            herkunft.push(format!("{} aus Werten", s.aus_werten));
        }
        if s.bereichsmitte > 0 {
            herkunft.push(format!("{} aus Bereichsmitte", s.bereichsmitte));
        }
        if s.bei_eins > 0 {
            herkunft.push(format!("{} bei 1", s.bei_eins));
        }
        if s.nach_anlauf > 0 {
            herkunft.push(format!("{} erst nach weiterem Anlauf", s.nach_anlauf));
        }
        if !herkunft.is_empty() {
            let _ = write!(text, " Start der Teile: {}", herkunft.join(", "));
            if s.anlaeufe > 0 {
                let _ = write!(text, "; {} weitere Anläufe", s.anlaeufe);
            }
            text.push('.');
        }
        text
    };
    let ungenutzt = (!antwort.ungenutzte_zusatzbloecke.is_empty()).then(|| {
        let namen: Vec<String> = antwort
            .ungenutzte_zusatzbloecke
            .iter()
            .map(ToString::to_string)
            .collect();
        let text = format!(
            "Zusatzblock {} geht nicht in die Antwort ein: eine Ungleichung, die nicht als Nachweis gewählt ist, oder eine Gleichung außerhalb des Ausschnitts.",
            namen.join(", ")
        );
        view! { <Meldung art=MeldungArt::Hinweis text/> }
    });
    let alter_stand = letzter_guter_stand(&antwort.rechenstand)
        .map(|text| view! { <Meldung art=MeldungArt::Fehler text/> });
    view! {
        {alter_stand}
        <p class="rest">{hinweis}</p>
        {ungenutzt}
        <h3>"Ergebnis"</h3>
        {ergebnis(&antwort)}
        <h3>"Waage"</h3>
        {waage(&antwort)}
        {ohne_zahl_saetze(&antwort, "Waage")}
        <h3>"Stützen"</h3>
        {stuetzen(&antwort)}
        {ohne_zahl_saetze(&antwort, "Stützen")}
        <h3>"Reichweite"</h3>
        {reichweite(&antwort, v)}
        {crate::diskret::nachbar_abschnitt(&antwort)}
        {faelle_abschnitt(&antwort)}
        {heben_abschnitt(&antwort)}
    }
}

fn ergebnis(antwort: &Antwort) -> impl IntoView + use<> {
    let v = &antwort.verzeichnis;
    let abfrage = use_query_map();
    let stand = use_context::<VerlaufStand>();
    antwort
        .ergebnisse
        .iter()
        .map(|f| {
            let e = match f {
                Fruehergebnis::MitZahl(e) => e,
                Fruehergebnis::OhneZahl(o) => return ohne_zahl(o, v),
            };
            let kopf = mit_pfad_und(
                e.gesucht.als_str(),
                v.groesse(&e.gesucht).map(|g| &g.herkunft),
                &format!(
                    " = {}",
                    mit_einheit(gezeigt(e.wert, v.groesse(&e.gesucht)), einheit(v, &e.gesucht))
                ),
            );
            let nachbarn = e
                .nachbarn
                .as_ref()
                .and_then(crate::diskret::nachbarn_text)
                .map(|t| view! { <span class="nachbarn">{format!(" {t}")}</span> });
            let zeilen = e
                .wirkungen
                .eintraege()
                .iter()
                .map(|w| {
                    let wahl = VerlaufWahl {
                        gesucht: e.gesucht.clone(),
                        ueber: w.bekannt.clone(),
                    };
                    let modell = antwort.modell.clone();
                    let ziel = {
                        let wahl = wahl.clone();
                        move || adresse_mit(&modell, &abfrage.get(), Some(&wahl))
                    };
                    let gewaehlt =
                        move || stand.is_some_and(|s| s.wahl.with(|x| x.as_ref() == Some(&wahl)));
                    let name = groessenname(&w.bekannt, v);
                    let text = satz(Aussage::Wirkung {
                        bekannt: satzgroesse(v, &w.bekannt),
                        gesucht: satzgroesse(v, &e.gesucht),
                        einfluss: w.einfluss,
                    });
                    view! {
                        <tr class:gewaehlt=gewaehlt>
                            <td class="name">
                                <a href=ziel title="Verlauf zeigen">{name}</a>
                            </td>
                            <td>{richtung(w.einfluss.richtung)}</td>
                            {einfluss_zelle(w.einfluss, satzgroesse(v, &w.bekannt), einheit(v, &e.gesucht))}
                            <td class="satz">{text}</td>
                        </tr>
                    }
                })
                .collect_view();
            let wahlreihe = wahlzeilen(antwort, &e.gesucht, abfrage);
            let gezeigt = e.wirkungen.eintraege().len();
            let gesamt = e.wirkungen.gesamt();
            view! {
                <p class="ergebnis">{kopf}{nachbarn}</p>
                {kennzeichnung(e, antwort.bezug.as_ref(), v)}
                <table>
                    <thead><tr><th>"über"</th><th>"Richtung"</th><th>"Einfluss"</th><th>"Satz"</th></tr></thead>
                    <tbody>{zeilen}{wahlreihe}</tbody>
                </table>
                <Rest gezeigt gesamt/>
                <crate::wahlverlauf::WahlverlaufBereich modell=antwort.modell.clone() gesucht=e.gesucht.clone()/>
                <VerlaufBereich
                    modell=antwort.modell.clone()
                    gesucht=e.gesucht.clone()
                    naeherung=naeherung_text(e, antwort.bezug.as_ref())
                />
                <RechengangBereich modell=antwort.modell.clone() gesucht=e.gesucht.clone()/>
            }
            .into_any()
        })
        .collect_view()
}

/// Ein Satz je gesuchter Größe ohne Zahl an der Stelle eines Abschnitts, den es für sie
/// nicht gibt.
fn ohne_zahl_saetze(antwort: &Antwort, was: &str) -> impl IntoView + use<> {
    antwort
        .ohne_zahl()
        .map(|o| {
            view! { <p class="rest">{format!("{}: keine {was} ohne Zahl.", o.gesucht)}</p> }
        })
        .collect_view()
}

fn waage(antwort: &Antwort) -> impl IntoView + use<> {
    let hervor = use_context::<Hervor>();
    let v = &antwort.verzeichnis;
    antwort
        .mit_zahl()
        .flat_map(|e| e.wirkungen.eintraege().iter().map(move |w| (e, w)))
        .filter(|(_, w)| !w.waage.eintraege().is_empty())
        .map(|(e, w)| {
            // Beiträge im Maß der Überschrift, damit ihre Summe zu ihr passt.
            let mass = mass_faktor(w.einfluss.form, satzgroesse(v, &w.bekannt).bereich);
            let groesster = w
                .waage
                .eintraege()
                .iter()
                .map(|b| (b.wert * mass).abs())
                .fold(0.0, f64::max);
            let balken = w
                .waage
                .eintraege()
                .iter()
                .map(|b| {
                    let name = b.block.clone();
                    let ist_hervor = {
                        let name = name.clone();
                        Signal::derive(move || {
                            hervor.is_some_and(|h| h.0.with(|x| x.as_ref() == Some(&name)))
                        })
                    };
                    let rein = {
                        let name = name.clone();
                        move |_| {
                            if let Some(h) = hervor {
                                h.0.set(Some(name.clone()));
                            }
                        }
                    };
                    let raus = move |_| {
                        if let Some(h) = hervor {
                            h.0.set(None);
                        }
                    };
                    let anteil = if groesster > 0.0 { (b.wert * mass).abs() / groesster } else { 0.0 };
                    let herkunft = v.block(name.name()).map(|i| i.herkunft.clone());
                    view! {
                        <div on:mouseenter=rein on:mouseleave=raus>
                            <Balken wert=b.wert * mass anteil beschriftung=name.to_string() hervor=ist_hervor zusatz=name.ist_zusatz() herkunft=herkunft/>
                        </div>
                    }
                })
                .collect_view();
            let kopf = view! {
                {groessenname(&e.gesucht, v)} " über " {groessenname(&w.bekannt, v)}
                {format!(": {}", waage_mass(w.einfluss, satzgroesse(v, &w.bekannt), einheit(v, &e.gesucht)))}
            };
            let gezeigt = w.waage.eintraege().len();
            let gesamt = w.waage.gesamt();
            view! {
                <div class="waage">
                    <p class="waage-kopf">{kopf}</p>
                    {balken}
                    <Rest gezeigt gesamt/>
                </div>
            }
        })
        .collect_view()
}

fn stuetzen(antwort: &Antwort) -> impl IntoView + use<> {
    let v = &antwort.verzeichnis;
    antwort
        .stuetzen
        .iter()
        .map(|s| {
            let reihe = s
                .liste
                .eintraege()
                .iter()
                .map(|st| {
                    view! {
                        <li><span class="name">{groessenname(&st.bekannt, v)}</span> {format!(" {}", stuetze_text(st.einfluss, satzgroesse(v, &st.bekannt), einheit(v, &s.gesucht)))}</li>
                    }
                })
                .collect_view();
            let gezeigt = s.liste.eintraege().len();
            let gesamt = s.liste.gesamt();
            // Eine Auswahl stützt als Wahl, nie als Zahl.
            let wahlen = (!s.wahlen.is_empty()).then(|| {
                let text = s
                    .wahlen
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                view! { <p class="wahl-stuetze">{format!("Wahl: {text}")}</p> }
            });
            view! {
                <p>{groessenname(&s.gesucht, v)} ":"</p>
                <ol class="stuetzen">{reihe}</ol>
                {wahlen}
                <Rest gezeigt gesamt/>
            }
        })
        .collect_view()
}

/// Einfluss einer Stütze im Maß ihres Satzes.
fn stuetze_text(e: protokoll::Einfluss, x: Satzgroesse<'_>, einheit_z: &str) -> String {
    einfluss_text(e, x, einheit_z)
}

fn reichweite(antwort: &Antwort, v: &Verzeichnis) -> impl IntoView + use<> {
    if antwort.nachweise.is_empty() && antwort.nicht_bewertet.is_empty() {
        return view! { <p class="rest">"Kein Nachweis gewählt."</p> }.into_any();
    }
    let nicht_bewertet = antwort
        .nicht_bewertet
        .iter()
        .map(|n| view! { <p class="nachweis nicht-bewertet">{nicht_bewertet_satz(n, v)}</p> })
        .collect_view();
    let bewertet = antwort
        .nachweise
        .iter()
        .map(|n| {
            let info = v.block(n.block.name());
            let formel = info.map(|b| b.formel.clone()).unwrap_or_default();
            let name = blockname(&n.block, info.map(|b| &b.herkunft));
            let inhalt = match &n.stand {
                NachweisStand::NichtBewertbar { text } => {
                    view! { <Meldung art=MeldungArt::Fehler text=text.clone()/> }.into_any()
                }
                NachweisStand::Bewertet(b) => bewertung(b, n.block.name(), v),
            };
            view! {
                <div class="nachweis">
                    <p>{name} ": " <code>{formel}</code></p>
                    {inhalt}
                </div>
            }
        })
        .collect_view();
    view! { {bewertet} {nicht_bewertet} }.into_any()
}

/// Kopf und Tabelle eines bewerteten Nachweises: Auslastung oder Abstand, je bekannter
/// Größe der Abstand zur Grenze.
fn bewertung(b: &Bewertung, nachweis: &protokoll::BlockName, v: &Verzeichnis) -> AnyView {
    let (kopf, spalte) = match b {
        Bewertung::Auslastung(r) => (
            format!("Auslastung {}, {}", zahl(r.auslastung), zustand(r.zustand)),
            "Einfluss auf die Auslastung",
        ),
        Bewertung::Abstand(s) => (
            format!(
                "Abstand {}, {} (links {}, rechts {})",
                zahl(s.abstand),
                zustand(s.zustand),
                zahl(s.links),
                zahl(s.rechts)
            ),
            "Einfluss auf den Abstand",
        ),
    };
    let verletzt = b.zustand() == Zustand::Verletzt;
    let tabelle = abstaende(b.abstaende(), b.zustand(), nachweis, v);
    view! {
        <p class:verletzt=verletzt>{kopf}</p>
        <table>
            <thead><tr><th>"über"</th><th>{spalte}</th><th>"bis zur Grenze"</th><th>"Satz"</th></tr></thead>
            <tbody>{tabelle}</tbody>
        </table>
        <Rest gezeigt=b.abstaende().eintraege().len() gesamt=b.abstaende().gesamt()/>
        <p class="rest">"Abstand zur Grenze: Näherung erster Ordnung, als Faktor für positive Größen, als Wert für Größen mit Vorzeichen."</p>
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
                Abstand::Faktor(f) => format!("Faktor {}", zahl(f)),
                Abstand::Wert(x) => format!("Grenze bei {} = {}", a.bekannt, zahl(x)),
                Abstand::Fern => "fern".to_owned(),
                Abstand::KeinEinfluss => "kein Einfluss".to_owned(),
            };
            let text = satz(Aussage::Reichweite {
                bekannt: &a.bekannt,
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
