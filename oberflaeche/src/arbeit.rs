//! Seite `/modell/<name>`: Frage, Antwort, Blockbild. Die Frage steht vollständig im
//! Abfrageteil der Adresse.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};
use protokoll::{
    Art, BlockInfo, BlockName, Eintrag, Frage, FrageFehler, GroesseInfo, ModellName, PunktInfo,
    Rolle, SuchAnfrage, VERLAUF_SCHLUESSEL, VerlaufAnfrage, VerlaufWahl,
};

use crate::antwort::AntwortBereich;
use crate::api::{self, Startdaten};
use crate::bild::Blockbild;
use crate::teile::{FehlerMeldung, Meldung, MeldungArt, Rest, art};
use crate::verlauf::VerlaufStand;

/// Rolle in der Tabelle; der Wert einer bekannten Größe steht im eigenen Feld.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wahl {
    Bekannt,
    Gesucht,
    Frei,
}

impl Wahl {
    fn als_text(self) -> &'static str {
        match self {
            Self::Bekannt => "bekannt",
            Self::Gesucht => "gesucht",
            Self::Frei => "frei",
        }
    }

    fn aus_text(text: &str) -> Self {
        match text {
            "bekannt" => Self::Bekannt,
            "gesucht" => Self::Gesucht,
            _ => Self::Frei,
        }
    }
}

/// Eine Zeile der Tabelle mit eigenen Signalen, damit Tippen nicht die Tabelle neu baut.
///
/// Die Signale zählen ihre Verweise (`ArcRwSignal`) und hängen an keinem Besitzer. Zeilen
/// entstehen in Klick-Handlern unter Suchtreffern; ein besitzergebundenes Signal würde mit
/// der nächsten Trefferliste verworfen, und „Fragen“ läse danach ein totes Signal.
#[derive(Debug, Clone)]
struct Zeile {
    info: GroesseInfo,
    wahl: ArcRwSignal<Wahl>,
    wert: ArcRwSignal<String>,
}

impl Zeile {
    fn neu(info: GroesseInfo, rolle: &Rolle) -> Self {
        let (wahl, wert) = match rolle {
            Rolle::Bekannt(w) => (Wahl::Bekannt, w.clone()),
            Rolle::Gesucht => (Wahl::Gesucht, String::new()),
            Rolle::Frei => (Wahl::Frei, String::new()),
        };
        Self {
            info,
            wahl: ArcRwSignal::new(wahl),
            wert: ArcRwSignal::new(wert),
        }
    }

    fn eintrag(&self) -> Eintrag {
        Eintrag {
            groesse: self.info.name.clone(),
            rolle: match self.wahl.get_untracked() {
                Wahl::Bekannt => Rolle::Bekannt(self.wert.get_untracked()),
                Wahl::Gesucht => Rolle::Gesucht,
                Wahl::Frei => Rolle::Frei,
            },
        }
    }
}

/// Block, auf den gerade gezeigt wird; Waage und Blockbild heben ihn hervor.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hervor(pub(crate) RwSignal<Option<BlockName>>);

/// Die Arbeitsseite.
#[component]
pub fn Arbeitsseite() -> impl IntoView {
    let params = use_params_map();
    let abfrage = use_query_map();
    let modell =
        Memo::new(move |_| ModellName::neu(params.with(|p| p.get("name").unwrap_or_default())));
    let frage = Memo::new(move |_| abfrage.with(|q| api::frage_aus(&modell.get(), q)));

    // Angaben zu den Größen der Adresse werden nur beim Öffnen des Modells geladen;
    // danach führt die Seite die Tabelle selbst.
    let stand = Resource::new(
        move || modell.get(),
        move |_| api::arbeitsstand(frage.get_untracked()),
    );
    let antwort = Resource::new(
        move || frage.get(),
        |f| async move {
            if f.sucht_etwas() {
                Some(api::frage_stellen(f).await)
            } else {
                None
            }
        },
    );
    let hervor = Hervor(RwSignal::new(None));
    provide_context(hervor);
    // Gewählter Verlauf: ändert nur den Abfrageteil, nicht die Frage; die Antwort bleibt.
    let wahl = Memo::new(move |_| {
        abfrage.with(|q| {
            q.get_str(VERLAUF_SCHLUESSEL)
                .and_then(VerlaufWahl::aus_wert)
        })
    });
    let ergebnis = Resource::new(
        move || (frage.get(), wahl.get()),
        |(f, w)| async move {
            match w {
                Some(w) if f.sucht_etwas() => Some(
                    api::verlauf_rechnen(VerlaufAnfrage {
                        frage: f,
                        ueber: w.ueber,
                        faktoren: None,
                    })
                    .await,
                ),
                Some(_) | None => None,
            }
        },
    );
    provide_context(VerlaufStand { wahl, ergebnis });
    // Letzter Fehler der Frage, damit die Tabelle das betroffene Feld markiert.
    let letzter_fehler = Memo::new(move |_| match antwort.get() {
        Some(Some(Ok(Err(f)))) => Some(f),
        _ => None,
    });

    view! {
        <h1>{move || format!("Modell {}", modell.get())}</h1>
        <p><a href=move || format!("/modell/{}/abgleich", modell.get())>"Abgleich mit einer Datenreihe"</a></p>
        <div class="arbeit">
            <section class="bereich">
                <h2>"Frage"</h2>
                <Suspense fallback=|| view! { <p>"Lade …"</p> }>
                    {move || Suspend::new(async move {
                        match stand.await {
                            Err(f) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                            Ok(Err(f)) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                            Ok(Ok(s)) => view! {
                                <FrageBereich stand=s frage=frage.get_untracked() fehler=letzter_fehler/>
                            }
                            .into_any(),
                        }
                    })}
                </Suspense>
            </section>
            <section class="bereich">
                <h2>"Antwort"</h2>
                <Suspense fallback=|| view! { <p>"Rechne …"</p> }>
                    {move || Suspend::new(async move {
                        match antwort.await {
                            None => view! {
                                <Meldung art=MeldungArt::Hinweis text="Noch keine Frage: eine Größe als gesucht oder einen Nachweis wählen.".to_owned()/>
                            }
                            .into_any(),
                            Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                            Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                            Some(Ok(Ok(a))) => view! { <AntwortBereich antwort=a/> }.into_any(),
                        }
                    })}
                </Suspense>
            </section>
            <section class="bereich">
                <h2>"Blockbild"</h2>
                <Suspense fallback=|| view! { <p>"Rechne …"</p> }>
                    {move || Suspend::new(async move {
                        match antwort.await {
                            Some(Ok(Ok(a))) => view! { <Blockbild bild=a.blockbild/> }.into_any(),
                            None | Some(Err(_) | Ok(Err(_))) => view! {
                                <Meldung art=MeldungArt::Hinweis text="Das Bild erscheint mit der Antwort.".to_owned()/>
                            }
                            .into_any(),
                        }
                    })}
                </Suspense>
            </section>
        </div>
    }
}

/// Bereich 1: Größen suchen und wählen, Punkte übernehmen, Nachweise wählen, fragen.
#[component]
fn FrageBereich(
    stand: Startdaten,
    frage: Frage,
    fehler: Memo<Option<FrageFehler>>,
) -> impl IntoView {
    let modell = frage.modell.clone();
    let zeilen = RwSignal::new(
        stand
            .groessen
            .iter()
            .cloned()
            .zip(frage.groessen.iter())
            .map(|(info, e)| Zeile::neu(info, &e.rolle))
            .collect::<Vec<_>>(),
    );
    let nachweise = RwSignal::new(stand.nachweise.clone());
    let start = RwSignal::new(frage.start.clone());
    let punkte = StoredValue::new(stand.punkte.clone());

    let navigate = use_navigate();
    let fragen = {
        let modell = modell.clone();
        move |ev: leptos::ev::SubmitEvent| {
            ev.prevent_default();
            let frage = Frage {
                modell: modell.clone(),
                groessen: zeilen.with_untracked(|z| z.iter().map(Zeile::eintrag).collect()),
                nachweise: nachweise.with_untracked(|n| n.iter().map(|b| b.name.clone()).collect()),
                start: start.get_untracked(),
            };
            navigate(&api::adresse(&frage), NavigateOptions::default());
        }
    };

    let hinzufuegen = move |info: GroesseInfo| {
        zeilen.update(|z| {
            if !z.iter().any(|zeile| zeile.info.name == info.name) {
                z.push(Zeile::neu(info, &Rolle::Gesucht));
            }
        });
    };
    let punkt_uebernehmen = move |punkt: PunktInfo| {
        zeilen.update(|z| {
            for pw in punkt.werte.eintraege() {
                let text = format!("{}", pw.wert);
                if let Some(zeile) = z.iter().find(|zeile| zeile.info.name == pw.groesse.name) {
                    zeile.wahl.set(Wahl::Bekannt);
                    zeile.wert.set(text);
                } else {
                    z.push(Zeile::neu(pw.groesse.clone(), &Rolle::Bekannt(text)));
                }
            }
        });
        start.set(Some(punkt.name.clone()));
    };

    view! {
        <form on:submit=fragen class="frage">
            <GroessenSuche modell=modell.clone() waehle=hinzufuegen/>
            <table class="gewaehlt">
                <thead>
                    <tr>
                        <th>"Größe"</th>
                        <th>"Beschreibung"</th>
                        <th>"Einheit"</th>
                        <th>"Rolle"</th>
                        <th>"Wert"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    <For each=move || zeilen.get() key=|z| z.info.name.clone() let(zeile)>
                        <GroessenZeile zeile=zeile.clone() fehler entfernen=move |name| zeilen.update(|z| z.retain(|zeile| zeile.info.name != name))/>
                    </For>
                </tbody>
            </table>
            {move || zeilen.with(Vec::is_empty).then(|| view! { <p class="rest">"Noch keine Größe gewählt."</p> })}
            <div class="punkte">
                {punkte.with_value(|p| {
                    let gezeigt = p.eintraege().len();
                    let gesamt = p.gesamt();
                    let knoepfe = p
                        .eintraege()
                        .iter()
                        .cloned()
                        .map(|punkt| {
                            let titel = format!("Punkt übernehmen: {}", punkt.name);
                            view! {
                                <button type="button" on:click=move |_| punkt_uebernehmen(punkt.clone())>{titel}</button>
                            }
                        })
                        .collect_view();
                    view! { {knoepfe} <Rest gezeigt gesamt/> }
                })}
                <span class="start">
                    {move || match start.get() {
                        Some(p) => format!("Startwerte aus Punkt {p}"),
                        None => "Startwerte wählt der Kern (Bereichsmitte, sonst 1)".to_owned(),
                    }}
                </span>
                {move || start.get().map(|_| view! {
                    <button type="button" on:click=move |_| start.set(None)>"ohne Startpunkt"</button>
                })}
            </div>
            <NachweisWahl modell=modell.clone() nachweise fehler/>
            <button type="submit" class="fragen">"Fragen"</button>
        </form>
    }
}

/// Eine Zeile der Tabelle gewählter Größen.
#[component]
fn GroessenZeile(
    zeile: Zeile,
    fehler: Memo<Option<FrageFehler>>,
    entfernen: impl Fn(protokoll::GroesseName) + 'static,
) -> impl IntoView {
    let name = zeile.info.name.clone();
    let markiert = {
        let name = name.clone();
        move || fehler.with(|f| f.as_ref().is_some_and(|f| f.betrifft_groesse(&name)))
    };
    let wahl = zeile.wahl.clone();
    let wert = zeile.wert.clone();
    let feld = format!("wert-{name}");
    let (wahl_zeigen, wahl_setzen, wahl_feld) = (wahl.clone(), wahl.clone(), wahl);
    view! {
        <tr class:fehler=markiert>
            <td class="name">{name.to_string()}</td>
            <td>{zeile.info.beschreibung.clone()} " " <span class="art">{art(zeile.info.art)}</span></td>
            <td>{zeile.info.einheit.clone()}</td>
            <td>
                <select
                    aria-label=format!("Rolle von {name}")
                    prop:value=move || wahl_zeigen.get().als_text()
                    on:change:target=move |ev| wahl_setzen.set(Wahl::aus_text(&ev.target().value()))
                >
                    <option value="bekannt">"bekannt"</option>
                    <option value="gesucht">"gesucht"</option>
                    <option value="frei">"frei"</option>
                </select>
            </td>
            <td>
                {move || (wahl_feld.get() == Wahl::Bekannt).then(|| {
                    let (lesen, schreiben) = (wert.clone(), wert.clone());
                    view! {
                        <input
                            id=feld.clone()
                            class="wert"
                            aria-label=format!("Wert von {name}")
                            prop:value=move || lesen.get()
                            on:input:target=move |ev| schreiben.set(ev.target().value())
                        />
                    }
                })}
            </td>
            <td>
                <button type="button" on:click={
                    let name = zeile.info.name.clone();
                    move |_| entfernen(name.clone())
                }>"Entfernen"</button>
            </td>
        </tr>
    }
}

fn art_aus_text(text: &str) -> Option<Art> {
    match text {
        "waehlbar" => Some(Art::Waehlbar),
        "abzudecken" => Some(Art::Abzudecken),
        "unsicher" => Some(Art::Unsicher),
        "folgt" => Some(Art::Folgt),
        _ => None,
    }
}

/// Suchfeld für Größen mit höchstens 50 Treffern.
#[component]
pub(crate) fn GroessenSuche(
    modell: ModellName,
    waehle: impl Fn(GroesseInfo) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let art_filter = RwSignal::new(None::<Art>);
    let treffer = Resource::new(
        move || (text.get(), art_filter.get()),
        move |(t, art)| {
            let modell = modell.clone();
            async move {
                if t.trim().is_empty() {
                    None
                } else {
                    Some(
                        api::groessen_suchen(SuchAnfrage {
                            modell,
                            text: t,
                            art,
                        })
                        .await,
                    )
                }
            }
        },
    );
    view! {
        <label class="suche">
            "Größe suchen "
            <input type="search" prop:value=move || text.get() on:input:target=move |ev| text.set(ev.target().value())/>
            " "
            <select
                aria-label="Art der Größe"
                on:change:target=move |ev| art_filter.set(art_aus_text(&ev.target().value()))
            >
                <option value="">"jede Art"</option>
                <option value="waehlbar">"wählbar"</option>
                <option value="abzudecken">"abzudecken"</option>
                <option value="unsicher">"unsicher"</option>
                <option value="folgt">"folgt aus dem Modell"</option>
            </select>
        </label>
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                match treffer.await {
                    None => ().into_any(),
                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                    Some(Ok(Ok(liste))) => {
                        let gezeigt = liste.eintraege().len();
                        let gesamt = liste.gesamt();
                        let eintraege = liste
                            .eintraege()
                            .iter()
                            .cloned()
                            .map(|info| {
                                let titel = format!("{} [{}] {}", info.name, info.einheit, info.beschreibung);
                                view! {
                                    <li><button type="button" on:click=move |_| waehle(info.clone())>{titel}</button></li>
                                }
                            })
                            .collect_view();
                        view! { <ul class="treffer">{eintraege}</ul> <Rest gezeigt gesamt/> }.into_any()
                    }
                }
            })}
        </Transition>
    }
}

/// Nachweise: Suche über Ungleichungs-Blöcke und die gewählten.
#[component]
fn NachweisWahl(
    modell: ModellName,
    nachweise: RwSignal<Vec<BlockInfo>>,
    fehler: Memo<Option<FrageFehler>>,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let treffer = Resource::new(
        move || text.get(),
        move |t| {
            let modell = modell.clone();
            async move {
                if t.trim().is_empty() {
                    None
                } else {
                    Some(
                        api::nachweise_suchen(SuchAnfrage {
                            modell,
                            text: t,
                            art: None,
                        })
                        .await,
                    )
                }
            }
        },
    );
    let waehle = move |info: BlockInfo| {
        nachweise.update(|n| {
            if !n.iter().any(|b| b.name == info.name) {
                n.push(info);
            }
        });
    };
    view! {
        <h3>"Nachweise"</h3>
        <ul class="nachweise">
            <For each=move || nachweise.get() key=|b| b.name.clone() let(b)>
                {
                    let name = b.name.clone();
                    let markiert = {
                        let name = name.clone();
                        move || fehler.with(|f| f.as_ref().is_some_and(|f| f.betrifft_block(&name)))
                    };
                    view! {
                        <li class:fehler=markiert>
                            <span class="name">{b.name.to_string()}</span> ": " <code>{b.formel.clone()}</code> " "
                            <button type="button" on:click=move |_| nachweise.update(|n| n.retain(|x| x.name != name))>"Entfernen"</button>
                        </li>
                    }
                }
            </For>
        </ul>
        <label class="suche">
            "Nachweis suchen "
            <input type="search" prop:value=move || text.get() on:input:target=move |ev| text.set(ev.target().value())/>
        </label>
        <Transition fallback=|| ()>
            {move || Suspend::new(async move {
                match treffer.await {
                    None => ().into_any(),
                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                    Some(Ok(Ok(liste))) => {
                        let gezeigt = liste.eintraege().len();
                        let gesamt = liste.gesamt();
                        let eintraege = liste
                            .eintraege()
                            .iter()
                            .cloned()
                            .map(|info| {
                                let titel = format!("{}: {}", info.name, info.formel);
                                view! {
                                    <li><button type="button" on:click=move |_| waehle(info.clone())>{titel}</button></li>
                                }
                            })
                            .collect_view();
                        view! { <ul class="treffer">{eintraege}</ul> <Rest gezeigt gesamt/> }.into_any()
                    }
                }
            })}
        </Transition>
    }
}
