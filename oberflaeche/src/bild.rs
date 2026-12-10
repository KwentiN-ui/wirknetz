//! Bereich 3: Blockbild als SVG. Die Lage kommt fertig vom Server; aufgeklappte Teile
//! stehen in der Adresse (`offen=s1`, mehrfach).

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    BildRolle, BlockForm, Knoten, KnotenArt, ModellName, OFFEN_SCHLUESSEL, Rahmen, TeilPfad,
};

use crate::arbeit::Hervor;
use crate::teile::{Meldung, MeldungArt};

/// Längste Beschriftung in Zeichen; der volle Name steht im Titel des Knotens.
const BESCHRIFTUNG: usize = 18;

pub(crate) fn kurz(name: &str) -> String {
    kurz_auf(name, BESCHRIFTUNG)
}

/// Der Name, auf höchstens `zeichen` Zeichen gekürzt (mit `…`).
pub(crate) fn kurz_auf(name: &str, zeichen: usize) -> String {
    if name.chars().count() > zeichen {
        let mut k: String = name.chars().take(zeichen.saturating_sub(1)).collect();
        k.push('…');
        k
    } else {
        name.to_owned()
    }
}

/// Aufgeklappte Teile aus dem Abfrageteil.
#[must_use]
pub(crate) fn offen_aus(abfrage: &ParamsMap) -> Vec<TeilPfad> {
    abfrage
        .get_all(OFFEN_SCHLUESSEL)
        .unwrap_or_default()
        .into_iter()
        .map(TeilPfad::neu)
        .collect()
}

/// Adresse mit dem Teil auf- oder zugeklappt, sonst unverändert. Zuklappen schließt auch
/// die Teile darin, damit ein späteres Aufklappen nicht unerwartet tief öffnet.
fn adresse_offen(modell: &ModellName, abfrage: &ParamsMap, pfad: &TeilPfad, auf: bool) -> String {
    let mut offen = offen_aus(abfrage);
    let innen = format!("{pfad}.");
    offen.retain(|p| p != pfad && (auf || !p.to_string().starts_with(&innen)));
    if auf {
        offen.push(pfad.clone());
    }
    let mut abfrage = abfrage.clone();
    abfrage.remove(OFFEN_SCHLUESSEL);
    for p in offen {
        abfrage.insert(OFFEN_SCHLUESSEL, p.to_string());
    }
    format!(
        "{}{}",
        crate::werkbank::modell_pfad(modell),
        abfrage.to_query_string()
    )
}

/// Zeichnet das Blockbild oder nennt den Grund, warum es fehlt.
#[component]
pub fn Blockbild(modell: ModellName, bild: protokoll::Blockbild) -> impl IntoView {
    let lage = match bild {
        protokoll::Blockbild::ZuGross {
            knoten,
            kanten,
            grenze,
            ..
        } => {
            return view! {
                <Meldung
                    art=MeldungArt::Hinweis
                    text=t!(format!("Der Ausschnitt hat {knoten} Knoten und {kanten} Kanten, mehr als {grenze}: kein Bild. Zugeklappte Teile zählen als ein Knoten."), format!("The view has {knoten} nodes and {kanten} edges, more than {grenze}: no picture. Collapsed parts count as one node."))
                />
            }
            .into_any();
        }
        protokoll::Blockbild::Bild(lage) => lage,
    };
    let hervor = use_context::<Hervor>();
    let abfrage = use_query_map();
    let navigate = use_navigate();
    let klappe = move |pfad: TeilPfad, auf: bool| {
        let navigate = navigate.clone();
        let modell = modell.clone();
        move || {
            let ziel = abfrage.with_untracked(|q| adresse_offen(&modell, q, &pfad, auf));
            navigate(
                &ziel,
                NavigateOptions {
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        }
    };
    let rahmen = lage
        .rahmen
        .iter()
        .map(|r| rahmen_ansicht(r, &klappe))
        .collect_view();
    let kaesten = lage
        .kaesten
        .iter()
        .map(|k| view! { <rect class="ring" x=k.x y=k.y width=k.breite height=k.hoehe rx="6"/> })
        .collect_view();
    let kanten = lage
        .kanten
        .iter()
        .filter_map(|k| Some((lage.knoten(k.block)?, lage.knoten(k.groesse)?)))
        .map(|(b, g)| view! { <line class="kante" x1=b.x y1=b.y x2=g.x y2=g.y/> })
        .collect_view();
    let knoten = lage
        .knoten
        .iter()
        .map(|k| knoten_ansicht(k, hervor, &klappe))
        .collect_view();
    let legende = legende(&lage.knoten);
    let marken = use_context::<crate::bestes::BestesStand>();
    let such_legende = move || {
        let m = marken?;
        let frei = m.variiert.with(|v| !v.is_empty());
        let bindend = m.bindend.with(|b| !b.is_empty());
        (frei || bindend).then(|| {
            view! {
                <p class="legende">
                    {t!("Vorschlag: ", "Proposal: ")}
                    {frei.then(|| view! {
                        <svg width="26" height="14" class="groesse bekannt variiert"><rect x="1" y="1" width="24" height="12" rx="6"/></svg>
                        {t!(" optimiert (die Suche verändert sie) ", " optimised (the search changes them) ")}
                    })}
                    {bindend.then(|| view! {
                        <svg width="26" height="14" class="block bindend"><rect x="1" y="1" width="24" height="12"/></svg>
                        {t!(" bindender Nachweis", " binding check")}
                    })}
                </p>
            }
        })
    };
    view! {
        <div class="bild">
            {legende}
            {such_legende}
            <svg
                class="blockbild"
                width=lage.breite
                height=lage.hoehe
                style=format!("--eigen: {}px; --eigen-b: {}; --eigen-h: {}", lage.breite, lage.breite, lage.hoehe)
                viewBox=format!("0 0 {} {}", lage.breite, lage.hoehe)
                role="img"
                aria-label=t!("Blockbild des Ausschnitts", "Block picture of the view")
            >
                {rahmen}
                {kaesten}
                {kanten}
                {knoten}
            </svg>
        </div>
    }
    .into_any()
}

/// Rahmen eines aufgeklappten Teils; sein Kopf klappt es zu.
fn rahmen_ansicht<K, F>(r: &Rahmen, klappe: &K) -> impl IntoView + use<K, F>
where
    K: Fn(TeilPfad, bool) -> F,
    F: Fn() + Clone + 'static,
{
    let k = r.kasten;
    let zu = klappe(r.pfad.clone(), false);
    let zu_taste = zu.clone();
    view! {
        <g class="rahmen">
            <rect x=k.x y=k.y width=k.breite height=k.hoehe rx="8"/>
            <g
                class="rahmen-kopf"
                role="button"
                tabindex="0"
                aria-label=t!(format!("Teil {} zuklappen", r.pfad), format!("Collapse part {}", r.pfad))
                on:click=move |_| zu()
                on:keydown=move |ev| if ev.key() == "Enter" { zu_taste() }
            >
                <title>{t!(format!("Teil {} (Baustein {}): zuklappen", r.pfad, r.baustein), format!("Part {} (component {}): collapse", r.pfad, r.baustein))}</title>
                <text x=k.x + 8.0 y=k.y + 16.0>{format!("▾ {}: {}", r.name, r.baustein)}</text>
            </g>
        </g>
    }
}

/// Umriss eines Blocks nach seiner Form: Fallblock mit abgeschrägten Ecken, Kennlinie mit
/// runden Ecken und kleinem Knick, sonst ein Rechteck. Gibt Klasse, Titel und Umriss.
pub(crate) fn blockform(
    form: BlockForm,
    x: f64,
    y: f64,
    titel: String,
) -> (&'static str, String, AnyView) {
    blockform_breit(form, x, y, titel, 65.0)
}

/// Wie [`blockform`], mit der halben Breite `h` der Form.
pub(crate) fn blockform_breit(
    form: BlockForm,
    x: f64,
    y: f64,
    titel: String,
    h: f64,
) -> (&'static str, String, AnyView) {
    match form {
        BlockForm::Fallblock => (
            "fall",
            t!(
                format!("{titel} (Fallblock)"),
                format!("{titel} (case block)")
            ),
            view! {
                <polygon points=format!(
                    "{},{} {},{} {},{} {},{} {},{} {},{}",
                    x - h, y, x - h + 10.0, y - 14.0, x + h - 10.0, y - 14.0,
                    x + h, y, x + h - 10.0, y + 14.0, x - h + 10.0, y + 14.0
                )/>
            }
            .into_any(),
        ),
        BlockForm::Kennlinie => (
            "kennlinie",
            t!(format!("{titel} (Kennlinie)"), format!("{titel} (curve)")),
            view! {
                <rect x=x - h y=y - 14.0 width=2.0 * h height="28" rx="8"/>
                <polyline class="knick" points=format!(
                    "{},{} {},{} {},{}",
                    x - h + 4.0, y + 8.0, x - h + 10.0, y + 4.0, x - h + 16.0, y - 8.0
                )/>
            }
            .into_any(),
        ),
        // Unterhalb von Verlauf: eigene Zeichen; Waage und Abhängigkeit fehlen für Zahlen
        // und sind hervorgehoben (Klasse heben).
        BlockForm::Waage => (
            "waage heben",
            t!(
                format!("{titel} (Waage, fehlt für Zahlen)"),
                format!("{titel} (balance, missing for numbers)")
            ),
            view! {
                <rect x=x - h y=y - 14.0 width=2.0 * h height="28" rx="14"/>
                <line class="teiler" x1=x - h + 6.0 y1=y - 14.0 x2=x - h + 6.0 y2=y + 14.0/>
                <line class="teiler" x1=x + h - 6.0 y1=y - 14.0 x2=x + h - 6.0 y2=y + 14.0/>
            }
            .into_any(),
        ),
        BlockForm::Abhaengigkeit => (
            "abhaengig heben",
            t!(
                format!("{titel} (Abhängigkeit, fehlt für Zahlen)"),
                format!("{titel} (dependency, missing for numbers)")
            ),
            view! { <ellipse cx=x cy=y rx=h + 2.0 ry="16"/> }.into_any(),
        ),
        BlockForm::Staerke => (
            "staerke",
            t!(
                format!("{titel} (Stärke, Näherung um den Bezug)"),
                format!("{titel} (scaling, approximation around the reference)")
            ),
            view! {
                <rect x=x - h y=y - 14.0 width=2.0 * h height="28"/>
                <rect class="innen" x=x - h + 4.0 y=y - 10.0 width=2.0 * h - 8.0 height="20"/>
            }
            .into_any(),
        ),
        BlockForm::Gleichung | BlockForm::Ungleichung | BlockForm::Katalog => (
            "",
            titel,
            view! { <rect x=x - h y=y - 14.0 width=2.0 * h height="28"/> }.into_any(),
        ),
    }
}

/// Legende, sobald eine Form neben der Gleichung vorkommt; je Form ein Zeichen.
pub(crate) fn legende(knoten: &[Knoten]) -> Option<impl IntoView + use<>> {
    let besondere = |f: BlockForm| {
        knoten
            .iter()
            .any(|k| matches!(&k.art, KnotenArt::Block { form, .. } if *form == f))
    };
    let fall = besondere(BlockForm::Fallblock) || besondere(BlockForm::Kennlinie);
    let katalog = knoten.iter().any(|k| {
        matches!(
            &k.art,
            KnotenArt::Auswahl {
                katalog: Some(_),
                ..
            }
        )
    });
    let auswahl = knoten
        .iter()
        .any(|k| matches!(&k.art, KnotenArt::Auswahl { katalog: None, .. }));
    let frueh = besondere(BlockForm::Staerke)
        || besondere(BlockForm::Waage)
        || besondere(BlockForm::Abhaengigkeit);
    (fall || frueh || katalog || auswahl).then(|| {
        view! {
            <p class="legende">
                <svg width="26" height="14" class="block"><rect x="1" y="1" width="24" height="12"/></svg>
                {t!(" Gleichung ", " Equation ")}
                {fall.then(|| view! {
                    <svg width="26" height="14" class="block fall"><polygon points="1,7 5,1 21,1 25,7 21,13 5,13"/></svg>
                    {t!(" Fallblock ", " Case block ")}
                    <svg width="26" height="14" class="block kennlinie"><rect x="1" y="1" width="24" height="12" rx="4"/><polyline class="knick" points="4,10 8,8 12,3"/></svg>
                    {t!(" Kennlinie ", " Curve ")}
                })}
                {frueh.then(|| view! {
                    <svg width="26" height="14" class="block staerke"><rect x="1" y="1" width="24" height="12"/><rect class="innen" x="3" y="3" width="20" height="8"/></svg>
                    {t!(" Stärke ", " Scaling ")}
                    <svg width="26" height="14" class="block waage heben"><rect x="1" y="1" width="24" height="12" rx="6"/><line class="teiler" x1="6" y1="1" x2="6" y2="13"/><line class="teiler" x1="20" y1="1" x2="20" y2="13"/></svg>
                    {t!(" Waage ", " Balance ")}
                    <svg width="26" height="14" class="block abhaengig heben"><ellipse cx="13" cy="7" rx="12" ry="6"/></svg>
                    {t!(" Abhängigkeit (hervorgehoben: fehlt für Zahlen)", " Dependency (highlighted: missing for numbers)")}
                })}
                {katalog.then(|| view! {
                    <svg width="26" height="14" class="auswahl katalog"><rect x="1" y="1" width="24" height="12" rx="2"/><line x1="1" y1="5" x2="25" y2="5"/><line x1="9" y1="5" x2="9" y2="13"/></svg>
                    {t!(" Katalog (gewählte Zeile hervorgehoben) ", " Catalog (chosen row highlighted) ")}
                })}
                {auswahl.then(|| view! {
                    <svg width="26" height="14" class="auswahl"><polygon points="1,1 20,1 25,7 20,13 1,13"/></svg>
                    {t!(" Auswahl ", " Choice ")}
                })}
            </p>
        }
    })
}

/// Höhe einer Zeile der Katalogtabelle im Bild, wie der Server sie setzt.
const KATALOG_ZEILE: f64 = 15.0;

/// Eine Auswahl: ein Katalog als Kasten mit kleiner Tabelle (gewählte Zeile hervorgehoben),
/// sonst ein Fähnchen mit der Wahl.
pub(crate) fn auswahl_ansicht(
    k: &Knoten,
    name: &protokoll::AuswahlName,
    katalog: Option<&protokoll::Katalogtabelle>,
    gewaehlt: Option<&protokoll::ZeilenName>,
) -> AnyView {
    let wahl = gewaehlt.map_or_else(
        || t!("keine Wahl", "no pick").to_owned(),
        ToString::to_string,
    );
    let Some(tabelle) = katalog else {
        return view! {
            <g class="auswahl">
                <title>{t!(format!("Auswahl {name}: {wahl}"), format!("Choice {name}: {wahl}"))}</title>
                <polygon points=format!(
                    "{},{} {},{} {},{} {},{} {},{}",
                    k.x - 65.0, k.y - 14.0, k.x + 55.0, k.y - 14.0, k.x + 65.0, k.y,
                    k.x + 55.0, k.y + 14.0, k.x - 65.0, k.y + 14.0
                )/>
                <text x=k.x - 4.0 y=k.y + 4.0 text-anchor="middle">{kurz(&format!("{name}: {wahl}"))}</text>
            </g>
        }
        .into_any();
    };
    let zeilen = tabelle.zeilen.eintraege();
    let hoehe = (crate::format::anzahl_f64(zeilen.len() + 2) * KATALOG_ZEILE).max(44.0);
    let oben = k.y - 0.5 * hoehe;
    let links = k.x - 65.0;
    let breite_name = 34.0;
    let spalten = tabelle.spalten.len().max(1);
    let breite_spalte = (130.0 - breite_name) / crate::format::anzahl_f64(spalten);
    let zeile_y = |i: usize| oben + KATALOG_ZEILE * (crate::format::anzahl_f64(i) + 1.0);
    let kopf = tabelle
        .spalten
        .iter()
        .enumerate()
        .map(|(j, s)| {
            let x = links + breite_name + breite_spalte * (crate::format::anzahl_f64(j) + 0.5);
            view! { <text class="kopf" x=x y=zeile_y(1) - 4.0 text-anchor="middle">{kurz(s.als_str())}</text> }
        })
        .collect_view();
    let reihen = zeilen
        .iter()
        .enumerate()
        .map(|(i, z)| {
            let y = zeile_y(i + 2);
            let ist = gewaehlt == Some(&z.name);
            let werte = z
                .werte
                .iter()
                .enumerate()
                .map(|(j, w)| {
                    let x = links + breite_name + breite_spalte * (crate::format::anzahl_f64(j) + 0.5);
                    view! { <text x=x y=y - 4.0 text-anchor="middle">{crate::format::knapp(*w)}</text> }
                })
                .collect_view();
            view! {
                <g class="zeile" class:gewaehlt=ist>
                    {ist.then(|| view! { <rect class="markiert" x=links + 1.0 y=y - KATALOG_ZEILE + 1.0 width="128" height=KATALOG_ZEILE - 1.0/> })}
                    <text x=links + 3.0 y=y - 4.0>{z.name.to_string()}</text>
                    {werte}
                </g>
            }
        })
        .collect_view();
    let rest = tabelle.zeilen.weggelassen();
    view! {
        <g class="auswahl katalog">
            <title>{t!(format!("Katalog {name}: gewählt {wahl}"), format!("Catalog {name}: picked {wahl}"))}</title>
            <rect x=links y=oben width="130" height=hoehe rx="3"/>
            <text class="titel" x=k.x y=oben + KATALOG_ZEILE - 4.0 text-anchor="middle">{kurz(name.als_str())}</text>
            <line x1=links y1=zeile_y(1) x2=links + 130.0 y2=zeile_y(1)/>
            {kopf}
            {reihen}
            {(rest > 0).then(|| view! { <text class="rest" x=k.x y=oben + hoehe - 3.0 text-anchor="middle">{t!(format!("… {rest} weitere"), format!("… {rest} more"))}</text> })}
        </g>
    }
    .into_any()
}

/// Eine Größe; frei markiert, solange ein Vorschlag steht.
#[expect(
    clippy::too_many_lines,
    reason = "Beschreibung, Zeichen und Wert eines Knotens hängen an derselben Antwort"
)]
fn groesse_ansicht(
    k: &Knoten,
    name: &protokoll::GroesseName,
    n: &str,
    rolle: BildRolle,
) -> AnyView {
    let klasse = match rolle {
        BildRolle::Bekannt => "groesse bekannt",
        BildRolle::Gesucht => "groesse gesucht",
        BildRolle::Zwischen => "groesse",
    };
    let frei = {
        let name = name.clone();
        let marken = use_context::<crate::bestes::BestesStand>();
        move || marken.is_some_and(|m| m.variiert.with(|v| v.contains(&name)))
    };
    // Beschreibung vor Formelzeichen und der Wert darüber, aus der letzten Antwort (in der
    // Werkbank; ohne sie nur das Zeichen).
    let st = use_context::<crate::werkzeuge::Antwortstand>();
    let abfrage = leptos_router::hooks::use_query_map();
    let info = {
        let name = name.clone();
        move || {
            st.and_then(|st| {
                st.antwort
                    .try_with(|a| {
                        a.as_ref()
                            .and_then(|a| a.verzeichnis.groesse(&name).cloned())
                    })
                    .flatten()
            })
        }
    };
    let beschreibung = {
        let info = info.clone();
        move || info().map(|g| g.beschreibung).filter(|b| !b.is_empty())
    };
    let wert = {
        let name = name.clone();
        move || {
            let gesucht = st.and_then(|st| {
                st.antwort
                    .try_with(|a| {
                        a.as_ref().and_then(|a| {
                            a.ergebnisse
                                .iter()
                                .filter_map(protokoll::Fruehergebnis::mit_zahl)
                                .find(|e| e.gesucht == name)
                                .map(|e| e.wert)
                        })
                    })
                    .flatten()
            });
            let x = gesucht.or_else(|| {
                abfrage
                    .try_with(|q| {
                        q.get_all("bekannt")
                            .unwrap_or_default()
                            .into_iter()
                            .find_map(|b| {
                                let (n, w) = b.split_once(':')?;
                                (n == name.als_str())
                                    .then(|| protokoll::dezimalpunkt(w).parse::<f64>().ok())
                                    .flatten()
                            })
                    })
                    .flatten()
            })?;
            Some(crate::werkzeuge::wert_text(x, info().as_ref()))
        }
    };
    // Erst im Browser nach dem Hydrieren: Die Antwort kann auf dem Server eine andere sein,
    // die Gestalt beim Hydrieren muss gleich bleiben.
    let bereit = RwSignal::new(false);
    Effect::new(move |_| {
        let _ = bereit.try_set(true);
    });
    let (kx, ky) = (k.x, k.y);
    let zeichen = kurz(n);
    let schrift = move || {
        let b = if bereit.try_get().unwrap_or(false) {
            beschreibung()
        } else {
            None
        };
        match b {
            Some(b) => view! {
                <text x=kx y=ky - 1.0 text-anchor="middle" class="beschreibung">{kurz_auf(&b, 16)}</text>
                <text x=kx y=ky + 9.0 text-anchor="middle" class="zeichen">{zeichen.clone()}</text>
            }
            .into_any(),
            None => view! { <text x=kx y=ky + 4.0 text-anchor="middle">{zeichen.clone()}</text> }
                .into_any(),
        }
    };
    let wert = move || {
        if bereit.try_get().unwrap_or(false) {
            wert()
        } else {
            None
        }
    };
    view! {
        <g class=klasse class:variiert=frei>
            <title>{name.to_string()}</title>
            <rect x=k.x - 45.0 y=k.y - 13.0 width="90" height="26" rx="13"/>
            {schrift}
            <text x=k.x y=k.y - 16.0 text-anchor="middle" class="wert">{wert}</text>
        </g>
    }
    .into_any()
}

/// Ein Knoten: Größe, Block oder zugeklapptes Teil (ein Klick klappt es auf).
#[expect(clippy::too_many_lines, reason = "jeder Text steht zweisprachig da")]
fn knoten_ansicht<K, F>(k: &Knoten, hervor: Option<Hervor>, klappe: &K) -> AnyView
where
    K: Fn(TeilPfad, bool) -> F,
    F: Fn() + Clone + 'static,
{
    match &k.art {
        KnotenArt::Groesse {
            name,
            kurz: n,
            rolle,
        } => groesse_ansicht(k, name, n, *rolle),
        KnotenArt::Block {
            name,
            kurz: n,
            form,
        } => {
            let ist = {
                let name = name.clone();
                move || hervor.is_some_and(|h| h.0.with(|x| x.as_ref() == Some(&name)))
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
            let (klasse, titel) = if name.ist_zusatz() {
                (
                    "block zusatz",
                    t!(format!("Zusatzblock {name}"), format!("Extra block {name}")),
                )
            } else {
                ("block", name.to_string())
            };
            let (form_klasse, titel, zeichen) = blockform(*form, k.x, k.y, titel);
            let bindet = {
                let name = name.clone();
                let marken = use_context::<crate::bestes::BestesStand>();
                move || marken.is_some_and(|m| m.bindend.with(|b| b.contains(&name)))
            };
            view! {
                <g class=format!("{klasse} {form_klasse}") class:hervor=ist class:bindend=bindet on:mouseenter=rein on:mouseleave=raus>
                    <title>{titel}</title>
                    {zeichen}
                    <text x=k.x y=k.y + 4.0 text-anchor="middle">{kurz(n)}</text>
                </g>
            }
            .into_any()
        }
        KnotenArt::Auswahl {
            name,
            katalog,
            gewaehlt,
        } => auswahl_ansicht(k, name, katalog.as_ref(), gewaehlt.as_ref()),
        KnotenArt::Teil {
            pfad,
            name,
            baustein,
            bloecke,
            groessen,
        } => {
            let auf = klappe(pfad.clone(), true);
            let auf_taste = auf.clone();
            let beteiligt = *bloecke > 0;
            let titel = if beteiligt {
                t!(
                    format!(
                        "Teil {pfad} (Baustein {baustein}): {bloecke} Blöcke und {groessen} Größen des Ausschnitts. Aufklappen."
                    ),
                    format!(
                        "Part {pfad} (component {baustein}): {bloecke} blocks and {groessen} quantities of the view. Expand."
                    )
                )
            } else {
                t!(
                    format!(
                        "Teil {pfad} (Baustein {baustein}): {groessen} bekannte Größen. Aufklappen."
                    ),
                    format!(
                        "Part {pfad} (component {baustein}): {groessen} known quantities. Expand."
                    )
                )
            };
            view! {
                    <g
                        class=if beteiligt { "teil beteiligt" } else { "teil" }
                        role="button"
                        tabindex="0"
                        aria-label=t!(format!("Teil {pfad} aufklappen"), format!("Expand part {pfad}"))
                        on:click=move |_| auf()
                        on:keydown=move |ev| if ev.key() == "Enter" { auf_taste() }
                    >
                        <title>{titel}</title>
                        <rect x=k.x - 65.0 y=k.y - 17.0 width="130" height="34" rx="4"/>
                        <text x=k.x y=k.y - 2.0 text-anchor="middle">{format!("▸ {}", kurz(name.als_str()))}</text>
                        <text class="baustein" x=k.x y=k.y + 11.0 text-anchor="middle">{kurz(baustein)}</text>
                    </g>
                }
                .into_any()
        }
    }
}
