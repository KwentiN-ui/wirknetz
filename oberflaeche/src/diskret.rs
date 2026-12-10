//! Diskrete Größen in der Oberfläche: Wahl einer Auswahl in der Frage, Nachbarn eines
//! Werts, „Was die Nachbarwahl ändert“. Grundsatz: Eine Wahl stellt man ein wie einen Wert,
//! und man sieht ohne zu probieren, was die Nachbarwahl ändern würde.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Antwort, AuswahlInfo, AuswahlName, FrageFehler, GroesseName, Nachbarn, Nachbarwahl,
    Nachbarzeile, Verzeichnis, Wahl, Wertart, Wertemenge, WirkungAnfrage, WirkungAntwort,
    Wirkungsquelle, ZeilenName, Zustand,
};

use crate::erkunden::Erkunden;
use crate::format::{knapp, zahl};
use crate::teile::{FehlerMeldung, Meldung, MeldungArt, Rest, blockname, groessenname};

/// Schlüssel der aufgeklappten Abschnitte „Was die Nachbarwahl ändert“ im Abfrageteil, Wert
/// der Name der Größe oder Auswahl (mehrfach).
pub(crate) const NACHBAR_SCHLUESSEL: &str = "nachbar";

/// Bitte an den Frage-Bereich, eine Wahl zu setzen und neu zu fragen, wie am Ende einer
/// Schiebergeste; gesetzt vom Auswahlfeld und von den Knöpfen der Nachbarwahl.
#[derive(Clone, Copy)]
pub(crate) struct WahlAnfrage(pub(crate) RwSignal<Option<Wahl>>);

/// Setzt die Wahl einer Auswahl in einer Liste von Wahlen; eine frühere derselben Auswahl
/// wird ersetzt.
pub(crate) fn setze_wahl(wahlen: &mut Vec<Wahl>, wahl: Wahl) {
    match wahlen.iter_mut().find(|w| w.auswahl == wahl.auswahl) {
        Some(w) => *w = wahl,
        None => wahlen.push(wahl),
    }
}

/// Die Zeile einer Auswahl: ausdrücklich gewählt, sonst die des Startpunkts.
pub(crate) fn wirksame_zeile(
    auswahl: &AuswahlName,
    wahlen: &[Wahl],
    vom_punkt: &[Wahl],
) -> Option<ZeilenName> {
    wahlen
        .iter()
        .chain(vom_punkt)
        .find(|w| &w.auswahl == auswahl)
        .map(|w| w.zeile.clone())
}

/// Ein Wert auf die Wertemenge gerastet: ganze Zahl oder nächster Wert der Liste.
#[must_use]
pub(crate) fn gerastet(menge: &Wertemenge, x: f64) -> f64 {
    match menge {
        Wertemenge::Stetig => x,
        Wertemenge::Ganz => x.round(),
        Wertemenge::Liste(werte) => werte
            .iter()
            .copied()
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
            .unwrap_or(x),
    }
}

/// „zwischen 2 und 3“, am Rand nur ein Nachbar; `None`, wenn der Wert erlaubt ist.
#[must_use]
pub(crate) fn nachbarn_text(n: &Nachbarn) -> Option<String> {
    match (n.darunter, n.darueber) {
        (Some(a), Some(b)) if a.total_cmp(&b).is_eq() => None,
        (Some(a), Some(b)) => Some(t!(
            format!("zwischen {} und {}", knapp(a), knapp(b)),
            format!("between {} and {}", knapp(a), knapp(b))
        )),
        (Some(a), None) => Some(t!(
            format!("über dem größten erlaubten Wert {}", knapp(a)),
            format!("above the largest allowed value {}", knapp(a))
        )),
        (None, Some(b)) => Some(t!(
            format!("unter dem kleinsten erlaubten Wert {}", knapp(b)),
            format!("below the smallest allowed value {}", knapp(b))
        )),
        (None, None) => None,
    }
}

/// Je Auswahl des Modells eine Zeile der Frage: Auswahlfeld mit den Zeilennamen, beim
/// Katalog die Werte der Spalten gedämpft daneben. Ein Wechsel fragt sofort neu.
#[component]
pub(crate) fn WahlZeilen(
    auswahlen: Vec<AuswahlInfo>,
    wahlen: RwSignal<Vec<Wahl>>,
    vom_punkt: Signal<Vec<Wahl>>,
) -> impl IntoView {
    let anfrage = use_context::<WahlAnfrage>();
    let zeilen = auswahlen
        .into_iter()
        .map(|a| {
            let name = a.name.clone();
            let gewaehlt = {
                let name = name.clone();
                Memo::new(move |_| {
                    wahlen.with(|w| vom_punkt.with(|p| wirksame_zeile(&name, w, p)))
                })
            };
            let optionen = a
                .zeilen
                .eintraege()
                .iter()
                .map(|z| {
                    let wert = z.to_string();
                    let z = z.clone();
                    let an = move || gewaehlt.with(|g| g.as_ref() == Some(&z));
                    view! { <option value=wert.clone() selected=an>{wert.clone()}</option> }
                })
                .collect_view();
            let katalog = a.clone();
            let werte = move || {
                let z = gewaehlt.get()?;
                let zeile = katalog.katalogzeile(&z)?;
                let tabelle = katalog.katalog.as_ref()?;
                let text = tabelle
                    .spalten
                    .iter()
                    .zip(&zeile.werte)
                    .map(|(s, w)| format!("{s} = {}", knapp(*w)))
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(view! { <span class="rest katalog-werte">{text}</span> })
            };
            let rest = a.zeilen.weggelassen();
            let art = if a.katalog.is_some() { t!("Katalog", "Catalog") } else { t!("Auswahl", "Choice") };
            // Eine Zeile, die es nicht gibt (etwa aus einer getippten Adresse): die
            // vorhandenen Zeilen als Knöpfe, wie die nächsten Werte einer Menge.
            let vorhanden = StoredValue::new(a.zeilen.eintraege().to_vec());
            let wechsel = {
                let name = name.clone();
                move |text: String| {
                    if let Some(anfrage) = anfrage
                        && !text.is_empty()
                    {
                        anfrage.0.set(Some(Wahl {
                            auswahl: name.clone(),
                            zeile: ZeilenName::neu(text),
                        }));
                    }
                }
            };
            let unbekannt = {
                let wechsel = wechsel.clone();
                let name = name.clone();
                move || {
                    let z = gewaehlt.get()?;
                    if vorhanden.with_value(|v| v.contains(&z)) {
                        return None;
                    }
                    let knoepfe = vorhanden
                        .get_value()
                        .into_iter()
                        .map(|x| {
                            let wechsel = wechsel.clone();
                            let t = x.to_string();
                            view! {
                                <button type="button" class="naechster" on:click=move |_| wechsel(t.clone())>{x.to_string()}</button>
                            }
                        })
                        .collect_view();
                    Some(view! {
                        <p class="naechste">{t!(format!("Die Zeile „{z}“ gibt es in {name} nicht. Vorhanden: "), format!("There is no row “{z}” in {name}. Available: "))} {knoepfe}</p>
                    })
                }
            };
            view! {
                <div class="wahl-zeile">
                    <label>
                        <span class="name" title=art>{name.to_string()}</span> ": "
                        <select
                            aria-label=t!(format!("Wahl von {name}"), format!("Pick of {name}"))
                            prop:value=move || gewaehlt.get().map(|z| z.to_string()).unwrap_or_default()
                            on:change:target=move |ev| wechsel(ev.target().value())
                        >
                            <option value="" disabled=true selected=move || gewaehlt.with(Option::is_none)>{t!("– wählen –", "– pick –")}</option>
                            {optionen}
                        </select>
                    </label>
                    " " {werte}
                    {(rest > 0).then(|| view! { <span class="rest">{t!(format!(" ({rest} weitere Zeilen nicht im Feld)"), format!(" ({rest} more rows not in the field)"))}</span> })}
                    {unbekannt}
                </div>
            }
        })
        .collect_view();
    view! { <div class="wahlen">{zeilen}</div> }
}

/// Abschnitt „Was die Nachbarwahl ändert“: je bekannter Größe mit Wertemenge und je
/// Auswahl im Ausschnitt ein aufklappbarer Teil, geladen erst beim Aufklappen.
pub(crate) fn nachbar_abschnitt(antwort: &Antwort) -> Option<AnyView> {
    if antwort.nachbarquellen.is_empty() || antwort.mit_zahl().next().is_none() {
        return None;
    }
    let teile = antwort
        .nachbarquellen
        .iter()
        .map(|q| view! { <NachbarTeil quelle=q.clone() antwort=antwort.clone()/> })
        .collect_view();
    Some(
        view! {
            <h3>{t!("Was die Nachbarwahl ändert", "What picking a neighbour changes")}</h3>
            {teile}
        }
        .into_any(),
    )
}

/// Aufklappen schreibt die Quelle in die Adresse, Zuklappen nimmt sie heraus.
fn mit_nachbar(abfrage: &ParamsMap, quelle: &str, offen: bool) -> ParamsMap {
    let mut neu = ParamsMap::new();
    for (k, v) in abfrage {
        if k.as_ref() == NACHBAR_SCHLUESSEL && v == quelle {
            continue;
        }
        neu.insert(k.to_string(), v.to_owned());
    }
    if offen {
        neu.insert(NACHBAR_SCHLUESSEL, quelle.to_owned());
    }
    neu
}

type Wirkungen = Vec<(
    String,
    Result<Result<WirkungAntwort, FrageFehler>, ServerFnError>,
)>;

type AntwortRessource = Resource<Option<Result<Result<Antwort, FrageFehler>, ServerFnError>>>;

/// Die aufgeklappten Abschnitte der Adresse und ihre Wirkungen; die Arbeitsseite stellt sie
/// bereit, damit die Ressource beim Hydrieren an fester Stelle liegt. Gerechnet wird nur,
/// was offen ist; welche Quelle eine Größe und welche eine Auswahl ist, sagt die Antwort.
#[derive(Clone, Copy)]
pub(crate) struct NachbarStand {
    offen: Memo<Vec<String>>,
    ergebnis: Resource<Wirkungen>,
}

impl NachbarStand {
    pub(crate) fn neu(
        frage: Memo<protokoll::Frage>,
        abfrage: Memo<ParamsMap>,
        antwort: AntwortRessource,
    ) -> Self {
        let offen =
            Memo::new(move |_| abfrage.with(|q| q.get_all(NACHBAR_SCHLUESSEL).unwrap_or_default()));
        let ergebnis = Resource::new(
            move || (frage.get(), offen.get()),
            move |(f, offen)| async move {
                let mut wirkungen = Vec::new();
                if offen.is_empty() || !f.sucht_etwas() {
                    return wirkungen;
                }
                let Some(Ok(Ok(a))) = antwort.await else {
                    return wirkungen;
                };
                for q in a.nachbarquellen {
                    let name = q.to_string();
                    if offen.contains(&name) {
                        let r = crate::api::wirkung_rechnen(WirkungAnfrage {
                            frage: f.clone(),
                            ueber: q,
                        })
                        .await;
                        wirkungen.push((name, r));
                    }
                }
                wirkungen
            },
        );
        Self { offen, ergebnis }
    }
}

/// Ein aufklappbarer Teil für eine Größe oder eine Auswahl.
#[component]
fn NachbarTeil(quelle: Wirkungsquelle, antwort: Antwort) -> impl IntoView {
    let stand = use_context::<NachbarStand>();
    let abfrage = use_query_map();
    let navigate = use_navigate();
    let name = quelle.to_string();
    let offen = {
        let name = name.clone();
        Memo::new(move |_| stand.is_some_and(|s| s.offen.with(|o| o.contains(&name))))
    };
    let umschalten = {
        let name = name.clone();
        let modell = antwort.modell.clone();
        move |ev: leptos::ev::Event| {
            let auf = event_target::<web_sys::HtmlDetailsElement>(&ev).open();
            if auf == offen.get_untracked() {
                return;
            }
            let neu = abfrage.with_untracked(|q| mit_nachbar(q, &name, auf));
            navigate(
                &format!(
                    "{}{}",
                    crate::werkbank::modell_pfad(&modell),
                    neu.to_query_string()
                ),
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        }
    };
    let art = match &quelle {
        Wirkungsquelle::Groesse(_) => t!(
            "nächster erlaubter Wert nach unten und oben",
            "next allowed value below and above"
        ),
        Wirkungsquelle::Auswahl(_) => t!("jede andere Zeile", "every other row"),
    };
    let basis = StoredValue::new(antwort);
    let titel = format!("{name}: {art}");
    view! {
        <details class="nachbarwahl" open=move || offen.get() on:toggle=umschalten>
            <summary>{titel}</summary>
            {move || {
                let stand = stand?;
                let name = name.clone();
                offen.get().then(|| view! {
                    <Transition fallback=|| view! { <p>{t!("Rechne die Nachbarn …", "Computing the neighbours …")}</p> }>
                        {move || {
                            let name = name.clone();
                            Suspend::new(async move {
                                let wirkungen = stand.ergebnis.await;
                                match wirkungen.into_iter().find(|(n, _)| *n == name).map(|(_, r)| r) {
                                    None => ().into_any(),
                                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                                    Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                                    Some(Ok(Ok(w))) => basis.with_value(|a| nachbar_tabelle(&w, a)),
                                }
                            })
                        }}
                    </Transition>
                })
            }}
        </details>
    }
}

/// Je Nachbar eine Zeile: neuer Wert und Änderung je gesuchter Größe mit Zahl, Zustand der
/// Nachweise, ein Knopf übernimmt die Wahl.
fn nachbar_tabelle(w: &WirkungAntwort, a: &Antwort) -> AnyView {
    let v = &a.verzeichnis;
    let gesucht: Vec<(GroesseName, f64)> =
        a.mit_zahl().map(|e| (e.gesucht.clone(), e.wert)).collect();
    let nachweise: Vec<protokoll::Blockkennung> = w
        .zeilen
        .iter()
        .find_map(|z| z.ergebnis.as_ref().ok())
        .map(|n| n.nachweise.iter().map(|x| x.block.clone()).collect())
        .unwrap_or_default();
    let kopf_gesucht = gesucht
        .iter()
        .map(|(g, _)| view! { <th>{groessenname(g, v)}</th> })
        .collect_view();
    let kopf_nachweise = nachweise
        .iter()
        .map(|b| view! { <th>{blockname(b, v.block(b.name()).map(|i| &i.herkunft))}</th> })
        .collect_view();
    let spalten = gesucht.len() + nachweise.len();
    let zeilen = w
        .zeilen
        .iter()
        .map(|z| nachbar_zeile(z, &w.ueber, &gesucht, spalten, &w.verzeichnis, v))
        .collect_view();
    let rest = w.gekuerzt.then(|| {
        view! { <Rest gezeigt=w.zeilen.len() gesamt=w.gesamt/> }
    });
    let leer = w.zeilen.is_empty().then(|| {
        view! { <p class="rest">{t!("Kein Nachbar: Der Wert liegt am Rand der Menge auf beiden Seiten.", "No neighbour: the value lies at the edge of the set on both sides.")}</p> }
    });
    view! {
        <table class="nachbarn">
            <thead><tr><th>{t!("Nachbar", "Neighbour")}</th>{kopf_gesucht}{kopf_nachweise}<th></th></tr></thead>
            <tbody>{zeilen}</tbody>
        </table>
        {rest}
        {leer}
    }
    .into_any()
}

fn nachbar_zeile(
    z: &Nachbarzeile,
    quelle: &Wirkungsquelle,
    gesucht: &[(GroesseName, f64)],
    spalten: usize,
    vz: &Verzeichnis,
    v: &Verzeichnis,
) -> impl IntoView + use<> {
    let (titel, wahl) = match (&z.wahl, quelle) {
        (Nachbarwahl::Wert(x), Wirkungsquelle::Groesse(g)) => (
            format!("{g} = {}", knapp(*x)),
            Uebernahme::Wert(g.clone(), *x),
        ),
        (Nachbarwahl::Zeile(zeile), Wirkungsquelle::Auswahl(a)) => (
            format!("{a}: {zeile}"),
            Uebernahme::Wahl(Wahl {
                auswahl: a.clone(),
                zeile: zeile.clone(),
            }),
        ),
        (Nachbarwahl::Wert(x), _) => (knapp(*x), Uebernahme::Keine),
        (Nachbarwahl::Zeile(zeile), _) => (zeile.to_string(), Uebernahme::Keine),
    };
    let knopf = uebernahme_knopf(wahl, &titel);
    let zellen = match &z.ergebnis {
        Err(f) => {
            view! { <td colspan=spalten.to_string() class="grund">{fehler_satz(f)}</td> }.into_any()
        }
        Ok(n) => {
            let werte = gesucht
                .iter()
                .map(|(g, alt)| {
                    let neu = n.werte.iter().find(|(x, _)| x == g).map(|(_, w)| *w);
                    let mit_vorzeichen = v
                        .groesse(g)
                        .or_else(|| vz.groesse(g))
                        .is_some_and(|i| i.wertart == Wertart::MitVorzeichen);
                    let text = neu.map_or_else(
                        || "–".to_owned(),
                        |neu| format!("{} ({})", zahl(neu), aenderung(*alt, neu, mit_vorzeichen)),
                    );
                    view! { <td class="zahl">{text}</td> }
                })
                .collect_view();
            let nachweise = n
                .nachweise
                .iter()
                .map(|x| {
                    let (klasse, text) = match &x.zustand {
                        Ok(Zustand::Erfuellt) => ("erfuellt", t!("erfüllt", "passes").to_owned()),
                        Ok(Zustand::Verletzt) => ("verletzt", t!("verletzt", "fails").to_owned()),
                        Err(t) => (
                            "",
                            t!(
                                format!("nicht bewertbar: {t}"),
                                format!("not assessable: {t}")
                            ),
                        ),
                    };
                    view! { <td class=klasse>{text}</td> }
                })
                .collect_view();
            view! { {werte}{nachweise} }.into_any()
        }
    };
    view! {
        <tr>
            <td class="name">{titel}</td>
            {zellen}
            <td>{knopf}</td>
        </tr>
    }
}

/// Was der Knopf einer Zeile in die Frage übernimmt.
enum Uebernahme {
    Wert(GroesseName, f64),
    Wahl(Wahl),
    Keine,
}

fn uebernahme_knopf(u: Uebernahme, titel: &str) -> Option<AnyView> {
    let titel = t!(format!("{titel} übernehmen"), format!("apply {titel}"));
    match u {
        Uebernahme::Wert(g, x) => {
            let erkunden = use_context::<Erkunden>()?;
            Some(
                view! {
                    <button type="button" class="uebernehmen" on:click=move |_| erkunden.schritt(g.clone(), x, true)>{titel}</button>
                }
                .into_any(),
            )
        }
        Uebernahme::Wahl(w) => {
            let anfrage = use_context::<WahlAnfrage>()?;
            Some(
                view! {
                    <button type="button" class="uebernehmen" on:click=move |_| anfrage.0.set(Some(w.clone()))>{titel}</button>
                }
                .into_any(),
            )
        }
        Uebernahme::Keine => None,
    }
}

/// Änderung gegenüber dem Wert am Ort: in Prozent, bei einer Größe mit Vorzeichen als
/// Differenz.
fn aenderung(alt: f64, neu: f64, mit_vorzeichen: bool) -> String {
    if mit_vorzeichen || alt == 0.0 {
        let d = neu - alt;
        format!("{}{}", if d >= 0.0 { "+" } else { "" }, zahl(d))
    } else {
        let p = (neu / alt - 1.0) * 100.0;
        format!("{}{:.1} %", if p >= 0.0 { "+" } else { "" }, p)
    }
}

/// Grund, warum die Frage am Nachbarn nicht lösbar ist, als Satz.
fn fehler_satz(f: &FrageFehler) -> String {
    t!(
        format!("Dort nicht lösbar: {f}"),
        format!("Not solvable there: {f}")
    )
}

/// Knöpfe zu einem Wert außerhalb der Menge: die zwei nächsten erlaubten Werte.
pub(crate) fn naechste_werte_knoepfe(f: &FrageFehler) -> Option<AnyView> {
    let FrageFehler::NichtInMenge {
        groesse,
        darunter,
        darueber,
        ..
    } = f
    else {
        return None;
    };
    let erkunden = use_context::<Erkunden>()?;
    let knoepfe = [*darunter, *darueber]
        .into_iter()
        .flatten()
        .map(|x| {
            let g = groesse.clone();
            let titel = format!("{g} = {}", knapp(x));
            view! {
                <button type="button" class="naechster" on:click=move |_| erkunden.schritt(g.clone(), x, true)>{titel}</button>
            }
        })
        .collect_view();
    Some(view! { <p class="naechste">{t!("Nächste erlaubte Werte: ", "Next allowed values: ")} {knoepfe}</p> }.into_any())
}
