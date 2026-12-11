//! Seite `/modell/<name>/abgleich`: Datenreihe wählen, Rollen und Größen festlegen,
//! abgleichen. Die Anfrage steht vollständig im Abfrageteil der Adresse.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};
use protokoll::{
    AbgleichAnfrage, Art, Datenreihe, FrageFehler, GroesseInfo, GroesseName, ModellName, PunktInfo,
    ReiheName, SpaltenRolle,
};

use crate::abgleich_ergebnis::{AbgleichBild, ErgebnisBereich};
use crate::api::{self, Abgleichstand};
use crate::arbeit::GroessenSuche;
use crate::format::{spalte, zahl};
use crate::teile::{FehlerMeldung, Meldung, MeldungArt, Rest, art};

/// Eine feste oder freie Größe der Tabelle. Die Signale zählen ihre Verweise und hängen an
/// keinem Besitzer, denn Zeilen entstehen in Klick-Handlern unter Suchtreffern (siehe
/// Arbeitsseite).
#[derive(Debug, Clone)]
struct Wahl {
    info: GroesseInfo,
    frei: ArcRwSignal<bool>,
    wert: ArcRwSignal<String>,
}

impl Wahl {
    fn neu(info: GroesseInfo, frei: bool, wert: String) -> Self {
        Self {
            info,
            frei: ArcRwSignal::new(frei),
            wert: ArcRwSignal::new(wert),
        }
    }
}

/// Text für einen Wert im Eingabefeld: kurz, aber ohne Verlust; sehr große und sehr
/// kleine Beträge mit Exponent.
fn als_eingabe(wert: f64) -> String {
    let betrag = wert.abs();
    if betrag != 0.0 && !(1e-3..1e5).contains(&betrag) {
        format!("{wert:e}")
    } else {
        format!("{wert}")
    }
}

/// Spalten einer Reihe mit Rollen: aus der Adresse, sonst die erste eingestellt, die
/// übrigen gemessen.
fn rollen_fuer(
    reihe: &Datenreihe,
    aus_adresse: &[(GroesseName, SpaltenRolle)],
) -> Vec<(GroesseInfo, SpaltenRolle)> {
    reihe
        .spalten
        .iter()
        .enumerate()
        .map(|(i, info)| {
            let rolle = aus_adresse.iter().find(|(g, _)| *g == info.name).map_or(
                if i == 0 {
                    SpaltenRolle::Eingestellt
                } else {
                    SpaltenRolle::Gemessen
                },
                |(_, r)| *r,
            );
            (info.clone(), rolle)
        })
        .collect()
}

/// Die Abgleichseite.
#[component]
pub fn Abgleichseite() -> impl IntoView {
    let params = use_params_map();
    let adresse = use_query_map();
    let modell =
        Memo::new(move |_| ModellName::neu(params.with(|p| p.get("name").unwrap_or_default())));
    let anfrage = Memo::new(move |_| adresse.with(|q| api::abgleich_aus(&modell.get(), q)));

    let stand = Resource::new(
        move || modell.get(),
        move |_| api::abgleich_vorbereiten(anfrage.get_untracked()),
    );
    let antwort = Resource::new(
        move || anfrage.get(),
        |a| async move {
            if a.kann_rechnen() {
                Some(api::abgleich_rechnen(a).await)
            } else {
                None
            }
        },
    );
    let letzter_fehler = Memo::new(move |_| match antwort.get() {
        Some(Some(Ok(Err(f)))) => Some(f),
        _ => None,
    });

    view! {
        <crate::Kopfleiste/>
        <div class="blatt">
        <h1>{move || t!(format!("Abgleich, Modell {}", modell.get()), format!("Fit, model {}", modell.get()))}</h1>
        <p><a href=move || crate::werkbank::modell_pfad(&modell.get())>{t!("zur Frage an das Modell", "to the question on the model")}</a></p>
        <div class="arbeit">
            <section class="bereich">
                <h2>{t!("Eingabe", "Input")}</h2>
                <Suspense fallback=|| view! { <p>{t!("Lade …", "Loading …")}</p> }>
                    {move || Suspend::new(async move {
                        match stand.await {
                            Err(f) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                            Ok(Err(f)) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                            Ok(Ok(s)) => view! {
                                <EingabeBereich stand=s anfrage=anfrage.get_untracked() fehler=letzter_fehler/>
                            }
                            .into_any(),
                        }
                    })}
                </Suspense>
            </section>
            <section class="bereich">
                <h2>{t!("Vorschlag", "Proposal")}</h2>
                <Suspense fallback=|| view! { <p>{t!("Gleiche ab …", "Fitting …")}</p> }>
                    {move || Suspend::new(async move {
                        match antwort.await {
                            None => view! {
                                <Meldung art=MeldungArt::Hinweis text=t!("Noch kein Abgleich: eine Datenreihe und mindestens eine freie Größe wählen.", "No fit yet: choose a data series and at least one free quantity.").to_owned()/>
                            }
                            .into_any(),
                            Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                            Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                            Some(Ok(Ok(a))) => view! { <ErgebnisBereich antwort=a/> }.into_any(),
                        }
                    })}
                </Suspense>
            </section>
            <section class="bereich">
                <h2>{t!("Messung und Modell", "Measurement and model")}</h2>
                <Suspense fallback=|| view! { <p>{t!("Gleiche ab …", "Fitting …")}</p> }>
                    {move || Suspend::new(async move {
                        match antwort.await {
                            Some(Ok(Ok(a))) => view! { <AbgleichBild antwort=a/> }.into_any(),
                            None | Some(Err(_) | Ok(Err(_))) => view! {
                                <Meldung art=MeldungArt::Hinweis text=t!("Das Bild erscheint mit dem Abgleich.", "The plot appears with the fit.").to_owned()/>
                            }
                            .into_any(),
                        }
                    })}
                </Suspense>
            </section>
        </div>
        </div>
    }
}

/// Bereich 1: Reihe, Rollen der Spalten, feste und freie Größen.
#[component]
fn EingabeBereich(
    stand: Abgleichstand,
    anfrage: AbgleichAnfrage,
    fehler: Memo<Option<FrageFehler>>,
) -> impl IntoView {
    let modell = anfrage.modell.clone();
    let reihen = StoredValue::new(stand.reihen.eintraege().to_vec());
    let reihe = RwSignal::new(
        anfrage
            .reihe
            .clone()
            .filter(|r| reihen.with_value(|alle| alle.iter().any(|x| x.name == *r))),
    );
    let rollen = RwSignal::new(reihe.with_untracked(|r| {
        r.as_ref()
            .and_then(|r| reihen.with_value(|alle| alle.iter().find(|x| x.name == *r).cloned()))
            .map(|x| rollen_fuer(&x, &anfrage.rollen))
            .unwrap_or_default()
    }));
    let waehle_reihe = move |name: String| {
        let neu = (!name.is_empty()).then(|| ReiheName::neu(name));
        let spalten = neu
            .as_ref()
            .and_then(|r| reihen.with_value(|alle| alle.iter().find(|x| x.name == *r).cloned()))
            .map(|x| rollen_fuer(&x, &[]))
            .unwrap_or_default();
        rollen.set(spalten);
        reihe.set(neu);
    };

    let wahlen = RwSignal::new({
        let mut w: Vec<Wahl> = Vec::new();
        for (info, (_, text)) in stand.fest.iter().zip(&anfrage.fest) {
            w.push(Wahl::neu(info.clone(), false, text.clone()));
        }
        for (info, (_, text)) in stand.frei.iter().zip(&anfrage.frei) {
            w.push(Wahl::neu(info.clone(), true, text.clone()));
        }
        w
    });
    let ist_spalte =
        move |name: &GroesseName| rollen.with_untracked(|r| r.iter().any(|(i, _)| i.name == *name));

    let hinzufuegen = move |info: GroesseInfo| {
        wahlen.update(|w| {
            if !w.iter().any(|x| x.info.name == info.name) {
                w.push(Wahl::neu(info, false, String::new()));
            }
        });
    };
    let punkt_uebernehmen = move |punkt: PunktInfo| {
        wahlen.update(|w| {
            for pw in &punkt.werte {
                // Spalten kommen aus der Reihe. Unsichere Größen werden als frei
                // vorgeschlagen, nicht aus dem Punkt festgesetzt. Abzudeckende Größen
                // (Lasten) stellt im Versuch die Reihe ein; aus dem Punkt fest gesetzt,
                // schnitten sie die eingestellte Spalte stillschweigend ab.
                if ist_spalte(&pw.groesse.name)
                    || matches!(pw.groesse.art, Art::Unsicher | Art::Abzudecken)
                {
                    continue;
                }
                let text = als_eingabe(pw.wert);
                match w.iter().find(|x| x.info.name == pw.groesse.name) {
                    // Eine freie Größe bleibt frei; der Punkt setzt nur feste Werte.
                    Some(x) if !x.frei.get_untracked() => x.wert.set(text),
                    Some(_) => {}
                    None => w.push(Wahl::neu(pw.groesse.clone(), false, text)),
                }
            }
        });
    };
    let vorschlaege = StoredValue::new(stand.vorschlaege.clone());
    let punkte = StoredValue::new(stand.punkte.clone());

    let navigate = use_navigate();
    let abgleichen = {
        let modell = modell.clone();
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let (fest, frei): (Vec<Wahl>, Vec<Wahl>) = wahlen
                .get_untracked()
                .into_iter()
                .partition(|w| !w.frei.get_untracked());
            let paare = |liste: Vec<Wahl>| -> Vec<(GroesseName, String)> {
                liste
                    .into_iter()
                    .map(|w| (w.info.name.clone(), w.wert.get_untracked()))
                    .collect()
            };
            let anfrage = AbgleichAnfrage {
                modell: modell.clone(),
                reihe: reihe.get_untracked(),
                rollen: rollen
                    .get_untracked()
                    .into_iter()
                    .map(|(i, r)| (i.name, r))
                    .collect(),
                fest: paare(fest),
                frei: paare(frei),
            };
            navigate(&api::abgleich_adresse(&anfrage), NavigateOptions::default());
        }
    };

    // Schon aufgeführt: die Spalten der Reihe und die festen und freien Größen.
    let gelistet = Signal::derive(move || {
        let mut namen: Vec<GroesseName> =
            rollen.with(|r| r.iter().map(|(i, _)| i.name.clone()).collect());
        wahlen.with(|w| namen.extend(w.iter().map(|x| x.info.name.clone())));
        namen
    });

    view! {
        <form on:submit=abgleichen class="frage">
            <label class="suche">
                {t!("Datenreihe ", "Data series ")}
                <select
                    aria-label=t!("Datenreihe", "Data series")
                    prop:value=move || reihe.get().map(|r| r.to_string()).unwrap_or_default()
                    on:change:target=move |ev| waehle_reihe(ev.target().value())
                >
                    <option value="">{t!("– wählen –", "– choose –")}</option>
                    {reihen.with_value(|alle| {
                        alle.iter()
                            .map(|r| {
                                let name = r.name.to_string();
                                let text = t!(format!("{} ({} Zeilen)", r.name, r.zeilen.gesamt()), format!("{} ({} rows)", r.name, r.zeilen.gesamt()));
                                view! { <option value=name>{text}</option> }
                            })
                            .collect_view()
                    })}
                </select>
            </label>
            <Rest gezeigt=stand.reihen.eintraege().len() gesamt=stand.reihen.gesamt()/>
            {move || {
                reihe.get().and_then(|r| reihen.with_value(|alle| alle.iter().find(|x| x.name == r).cloned()))
                    .map(|r| view! { <Spalten reihe=r rollen/> })
            }}
            <h3>{t!("Feste und freie Größen", "Fixed and free quantities")}</h3>
            <GroessenSuche modell=modell.clone() gelistet waehle=hinzufuegen/>
            <table class="gewaehlt">
                <thead>
                    <tr>
                        <th>{t!("Größe", "Quantity")}</th>
                        <th>{t!("Beschreibung", "Description")}</th>
                        <th>{t!("Einheit", "Unit")}</th>
                        <th>{t!("Rolle", "Role")}</th>
                        <th>{t!("Wert / Start", "Value / start")}</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    <For each=move || wahlen.get() key=|w| w.info.name.clone() let(w)>
                        <WahlZeile wahl=w fehler entfernen=move |name| wahlen.update(|w| w.retain(|x| x.info.name != name))/>
                    </For>
                </tbody>
            </table>
            {move || wahlen.with(Vec::is_empty).then(|| view! { <p class="rest">{t!("Noch keine Größe gewählt.", "No quantity chosen yet.")}</p> })}
            <div class="punkte">
                {punkte.with_value(|p| {
                    let gezeigt = p.eintraege().len();
                    let gesamt = p.gesamt();
                    let knoepfe = p
                        .eintraege()
                        .iter()
                        .cloned()
                        .map(|punkt| {
                            let titel = t!(format!("Punkt übernehmen: {}", punkt.name), format!("Take over point: {}", punkt.name));
                            view! {
                                <button type="button" on:click=move |_| punkt_uebernehmen(punkt.clone())>{titel}</button>
                            }
                        })
                        .collect_view();
                    view! { {knoepfe} <Rest gezeigt gesamt/> }
                })}
            </div>
            <div class="punkte">
                {move || {
                    let offen: Vec<_> = vorschlaege.with_value(|v| {
                        v.eintraege()
                            .iter()
                            .filter(|s| {
                                !ist_spalte(&s.groesse.name)
                                    && wahlen.with(|w| !w.iter().any(|x| x.info.name == s.groesse.name))
                            })
                            .cloned()
                            .collect()
                    });
                    (!offen.is_empty()).then(|| {
                        let knoepfe = offen
                            .into_iter()
                            .map(|s| {
                                let titel = t!(format!("als frei übernehmen: {} (Start {})", s.groesse.name, zahl(s.start)), format!("take as free: {} (start {})", s.groesse.name, zahl(s.start)));
                                view! {
                                    <button type="button" on:click=move |_| {
                                        let s = s.clone();
                                        wahlen.update(|w| w.push(Wahl::neu(s.groesse, true, als_eingabe(s.start))));
                                    }>{titel}</button>
                                }
                            })
                            .collect_view();
                        view! { <span class="start">{t!("Unsicher, also als frei vorgeschlagen:", "Uncertain, so proposed as free:")}</span> {knoepfe} }
                    })
                }}
            </div>
            <button type="submit" class="fragen">{t!("Abgleichen", "Fit")}</button>
        </form>
    }
}

/// Spalten der gewählten Reihe mit ihrer Rolle und die ersten Zeilen.
#[component]
fn Spalten(reihe: Datenreihe, rollen: RwSignal<Vec<(GroesseInfo, SpaltenRolle)>>) -> impl IntoView {
    let kopf = reihe
        .spalten
        .iter()
        .map(|s| {
            let name = s.name.clone();
            let titel = if s.einheit.is_empty() || s.einheit == "1" {
                s.name.to_string()
            } else {
                format!("{} [{}]", s.name, s.einheit)
            };
            let wert = {
                let name = name.clone();
                move || {
                    rollen.with(
                        |r| match r.iter().find(|(i, _)| i.name == name).map(|(_, r)| *r) {
                            Some(SpaltenRolle::Gemessen) => "gemessen",
                            _ => "eingestellt",
                        },
                    )
                }
            };
            let setzen = move |text: String| {
                let rolle = if text == "gemessen" {
                    SpaltenRolle::Gemessen
                } else {
                    SpaltenRolle::Eingestellt
                };
                rollen.update(|r| {
                    if let Some(x) = r.iter_mut().find(|(i, _)| i.name == name) {
                        x.1 = rolle;
                    }
                });
            };
            view! {
                <th>
                    <span class="name">{titel.clone()}</span>
                    <br/>
                    <select
                        aria-label=t!(format!("Rolle von {titel}"), format!("Role of {titel}"))
                        prop:value=wert
                        on:change:target=move |ev| setzen(ev.target().value())
                    >
                        <option value="eingestellt">{t!("eingestellt", "set")}</option>
                        <option value="gemessen">{t!("gemessen", "measured")}</option>
                    </select>
                </th>
            }
        })
        .collect_view();
    // Je Spalte einheitliche Zehnerpotenz und Nachkommastellen.
    let breite = reihe
        .zeilen
        .eintraege()
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    let spalten: Vec<Vec<String>> = (0..breite)
        .map(|j| {
            let zellen: Vec<(f64, Option<f64>)> = reihe
                .zeilen
                .eintraege()
                .iter()
                .filter_map(|zeile| zeile.get(j))
                .map(|z| (z.wert, z.unschaerfe))
                .collect();
            spalte(&zellen)
        })
        .collect();
    let zeilen = (0..reihe.zeilen.eintraege().len())
        .map(|i| {
            let zellen = spalten
                .iter()
                .map(|texte| {
                    let text = texte.get(i).cloned().unwrap_or_default();
                    view! { <td class="zahl">{text}</td> }
                })
                .collect_view();
            view! { <tr>{zellen}</tr> }
        })
        .collect_view();
    let gezeigt = reihe.zeilen.eintraege().len();
    let gesamt = reihe.zeilen.gesamt();
    view! {
        <div class="reihe">
            <table>
                <thead><tr>{kopf}</tr></thead>
                <tbody>{zeilen}</tbody>
            </table>
            <Rest gezeigt gesamt/>
        </div>
    }
}

/// Eine feste oder freie Größe.
#[component]
fn WahlZeile(
    wahl: Wahl,
    fehler: Memo<Option<FrageFehler>>,
    entfernen: impl Fn(GroesseName) + 'static,
) -> impl IntoView {
    let name = wahl.info.name.clone();
    let markiert = {
        let name = name.clone();
        move || fehler.with(|f| f.as_ref().is_some_and(|f| f.betrifft_groesse(&name)))
    };
    let (frei_zeigen, frei_setzen) = (wahl.frei.clone(), wahl.frei.clone());
    let (wert_lesen, wert_schreiben) = (wahl.wert.clone(), wahl.wert.clone());
    view! {
        <tr class:fehler=markiert>
            <td class="name">{crate::teile::mit_pfad(name.als_str(), Some(&wahl.info.herkunft))}</td>
            <td>{wahl.info.beschreibung.clone()} " " <span class="art">{art(wahl.info.art)}</span></td>
            <td>{wahl.info.einheit.clone()}</td>
            <td>
                <select
                    aria-label=t!(format!("Rolle von {name}"), format!("Role of {name}"))
                    prop:value=move || if frei_zeigen.get() { "frei" } else { "fest" }
                    on:change:target=move |ev| frei_setzen.set(ev.target().value() == "frei")
                >
                    <option value="fest">{t!("fest", "fixed")}</option>
                    <option value="frei">{t!("frei", "free")}</option>
                </select>
            </td>
            <td>
                <input
                    class="wert"
                    aria-label=t!(format!("Wert von {name}"), format!("Value of {name}"))
                    prop:value=move || wert_lesen.get()
                    on:input:target=move |ev| wert_schreiben.set(ev.target().value())
                />
            </td>
            <td>
                <button type="button" on:click={
                    let name = name.clone();
                    move |_| entfernen(name.clone())
                }>{t!("Entfernen", "Remove")}</button>
            </td>
        </tr>
    }
}
