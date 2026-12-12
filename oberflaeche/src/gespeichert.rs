//! Gespeicherte Fragen (Scheibe 4, Teil C): Abschnitte `question` im Text. Im Fragefeld oben
//! steht, welche gespeicherte Frage offen ist und ob die Frage davon abweicht („geändert“
//! mit „speichern“ und „zurück zur gespeicherten“); ohne offene steht dort „Frage
//! speichern“, bei leerer Frage die gespeicherten als Einstieg. Im Baum stehen sie unter
//! ihrem Modell. Nichts wird von selbst gespeichert.
//!
//! Eine gespeicherte Frage öffnen heißt: ihre Paare in die Adresse schreiben (die Adresse
//! bleibt zum Weitergeben brauchbar) und die Tabelle der Frage neu aufbauen, weil sie die
//! Adresse sonst nur beim Öffnen des Modells liest.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Befehl, DateiPfad, FragenAnfrage, GESPEICHERT_SCHLUESSEL, GespeicherteFrage, Suchvorgabe,
};

use crate::api;
use crate::werkbank::{Vorwahl, Werkstand};
use crate::zeichnen::Bearbeiten;

/// Schlüssel der Adresse, die zur Frage und zur Suche gehören; was sonst dort steht
/// (Ansicht, Ebene, Auswahl), bleibt beim Öffnen einer gespeicherten Frage.
fn fragepaar(k: &str) -> bool {
    protokoll::FRAGE_SCHLUESSEL.contains(&k)
        || [
            protokoll::ZIEL_SCHLUESSEL,
            protokoll::VARIIERT_SCHLUESSEL,
            protokoll::AUSLEGUNGSFALL_SCHLUESSEL,
            protokoll::SUCHE_SCHLUESSEL,
            protokoll::VERLAUF_SCHLUESSEL,
        ]
        .contains(&k)
}

/// Alle Paare der Adresse als Text.
fn alle_paare(q: &ParamsMap) -> Vec<(String, String)> {
    q.into_iter()
        .map(|(k, w)| (k.to_string(), w.to_string()))
        .collect()
}

/// Die Paare der Frage und der Suche aus der Adresse, wie sie gespeichert werden.
fn paare_der_adresse(q: &ParamsMap) -> Vec<(String, String)> {
    alle_paare(q)
        .into_iter()
        .filter(|(k, _)| {
            fragepaar(k) && k != protokoll::SUCHE_SCHLUESSEL && k != protokoll::VERLAUF_SCHLUESSEL
        })
        .collect()
}

/// Frage und Vorgabe der Suche aus der Adresse.
fn frage_der_adresse(
    modell: &protokoll::ModellName,
    q: &ParamsMap,
) -> (protokoll::Frage, Suchvorgabe) {
    let paare = alle_paare(q);
    let roh = || paare.iter().map(|(k, w)| (k.as_str(), w.as_str()));
    (
        protokoll::Frage::aus_abfrage(modell.clone(), roh()),
        Suchvorgabe::aus_abfrage(roh()),
    )
}

/// Neu aufbauen der Tabelle der Frage nach dem Öffnen einer gespeicherten Frage: Die
/// Werkbank stellt ihn bereit, der Stand der Frage zählt `zaehler` mit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FrageNeu {
    /// Zählt jedes Öffnen; die Tabelle der Frage lädt dann neu.
    pub(crate) zaehler: RwSignal<u32>,
    /// Ein Öffnen ist unterwegs: Sobald die Adresse die neue Frage trägt, zählt
    /// [`FrageNeu::zaehler`] hoch.
    pub(crate) wartet: RwSignal<bool>,
}

impl FrageNeu {
    pub(crate) fn neu() -> Self {
        Self {
            zaehler: RwSignal::new(0),
            wartet: RwSignal::new(false),
        }
    }

    /// Ruft der Stand der Frage auf, wenn sich Frage oder Vorgabe in der Adresse ändern.
    pub(crate) fn adresse_geaendert(self) {
        if self.wartet.get_untracked() {
            self.wartet.set(false);
            self.zaehler.update(|z| *z += 1);
        }
    }
}

/// Die Adresse, die die gespeicherte Frage `f` der Datei `datei` stellt: Ansicht und
/// Ebene bleiben, Frage und Suche kommen aus `f`, die Vorwahl ist Fragen.
fn adresse_fuer(datei: &DateiPfad, f: &GespeicherteFrage, jetzt: &ParamsMap) -> String {
    let mut q = ParamsMap::new();
    for (k, w) in alle_paare(jetzt) {
        if !fragepaar(&k) && k != GESPEICHERT_SCHLUESSEL {
            q.insert(k, w);
        }
    }
    for (k, w) in &f.abfrage {
        q.insert(k.clone(), w.clone());
    }
    q.insert(GESPEICHERT_SCHLUESSEL.to_owned(), f.name.clone());
    crate::werkbank::werkbank_adresse(datei, &q, Vorwahl::Fragen)
}

/// Öffnet einen Vorschlag des Einstiegs: seine Paare in die Adresse, nichts gespeichert;
/// die Tabelle der Frage baut neu auf.
fn oeffne_vorschlag(
    navigate: &impl Fn(&str, NavigateOptions),
    neu: Option<FrageNeu>,
    datei: &DateiPfad,
    v: &protokoll::Fragevorschlag,
    jetzt: &ParamsMap,
) {
    let mut q = ParamsMap::new();
    for (k, w) in alle_paare(jetzt) {
        if !fragepaar(&k) && k != GESPEICHERT_SCHLUESSEL {
            q.insert(k, w);
        }
    }
    for (k, w) in &v.abfrage {
        q.insert(k.clone(), w.clone());
    }
    if let Some(neu) = neu {
        neu.wartet.set(jetzt.get_str("vorwahl") != Some("bauen"));
    }
    navigate(
        &crate::werkbank::werkbank_adresse(datei, &q, Vorwahl::Fragen),
        NavigateOptions::default(),
    );
}

/// Öffnet die gespeicherte Frage: Adresse schreiben und, wenn sich die Frage damit ändert,
/// die Tabelle neu aufbauen.
fn oeffne(
    navigate: &impl Fn(&str, NavigateOptions),
    neu: Option<FrageNeu>,
    datei: &DateiPfad,
    f: &GespeicherteFrage,
    jetzt: &ParamsMap,
) {
    let modell = datei.modell();
    let (frage, vorgabe) = frage_der_adresse(&modell, jetzt);
    let in_fragen = jetzt.get_str("vorwahl") != Some("bauen");
    if !f.gleich(&modell, &frage, &vorgabe)
        && let Some(neu) = neu
    {
        neu.wartet.set(in_fragen);
    }
    navigate(&adresse_fuer(datei, f, jetzt), NavigateOptions::default());
}

/// Die gespeicherten Fragen der Datei, neu bei jedem Stand.
fn fragen_der_datei(datei: Memo<DateiPfad>) -> RwSignal<Vec<GespeicherteFrage>> {
    let werkstand = use_context::<Werkstand>();
    let liste = Resource::new(
        move || (datei.get(), werkstand.map(|w| w.stand.get())),
        |(datei, _)| api::fragen_holen(FragenAnfrage { datei }),
    );
    // Die letzte Liste bleibt stehen, bis die nächste da ist; ohne guten Stand bleibt sie.
    let geladen = RwSignal::new(Vec::new());
    Effect::new(move |_| {
        if let Some(Ok(Ok(l))) = liste.get() {
            geladen.set(l);
        }
    });
    geladen
}

/// Oben im Fragefeld: offene gespeicherte Frage mit „geändert“, sonst „Frage speichern“,
/// bei leerer Frage die gespeicherten als Einstieg.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "drei Zustände des Kopfs (offen, speichern, Einstieg) teilen Signale"
)]
pub(crate) fn FrageKopf() -> impl IntoView {
    let Some(datei) = use_context::<crate::werkbank::Dateistand>().map(|d| d.0) else {
        return ().into_any();
    };
    let bearbeiten = use_context::<Bearbeiten>();
    let frage_neu = use_context::<FrageNeu>();
    let ort = leptos_router::hooks::use_location();
    let fragen = fragen_der_datei(datei);
    let abfrage = use_query_map();
    let navigate = use_navigate();
    let offen_name = Memo::new(move |_| {
        abfrage.with(|q| q.get_str(GESPEICHERT_SCHLUESSEL).map(ToOwned::to_owned))
    });
    let offen = Memo::new(move |_| {
        let n = offen_name.get()?;
        fragen.with(|l| l.iter().find(|f| f.name == n).cloned())
    });
    let geaendert = Memo::new(move |_| {
        let Some(f) = offen.get() else {
            return false;
        };
        let modell = datei.with(DateiPfad::modell);
        let (frage, vorgabe) = abfrage.with(|q| frage_der_adresse(&modell, q));
        !f.gleich(&modell, &frage, &vorgabe)
    });
    let leer = Memo::new(move |_| {
        let modell = datei.with(DateiPfad::modell);
        !abfrage
            .with(|q| frage_der_adresse(&modell, q))
            .0
            .sucht_etwas()
    });
    // Nach einer Korrektur im Text: die geänderte Frage neu öffnen, sobald die Liste sie
    // bringt (sonst stünde „geändert“ da, obwohl nur der Text besser wurde).
    let nachladen = RwSignal::new(None::<String>);
    {
        let navigate = navigate.clone();
        Effect::new(move |_| {
            let Some(n) = nachladen.get() else {
                return;
            };
            let Some(f) = fragen.with(|l| l.iter().find(|f| f.name == n).cloned()) else {
                return;
            };
            let jetzt = abfrage.get_untracked();
            let (frage, vorgabe) = frage_der_adresse(&datei.get_untracked().modell(), &jetzt);
            if !f.gleich(&datei.get_untracked().modell(), &frage, &vorgabe) {
                nachladen.set(None);
                oeffne(&navigate, frage_neu, &datei.get_untracked(), &f, &jetzt);
            }
        });
    }
    // Eine Rückmeldung gilt bis zur nächsten Änderung an der Frage.
    if let Some(b) = bearbeiten {
        let modell = Memo::new(move |_| datei.with(DateiPfad::modell));
        let paare = Memo::new(move |_| abfrage.with(paare_der_adresse));
        Effect::new(move |vorher: Option<()>| {
            // Lesen, nicht nur `track`: Ein Memo, das nie gelesen wurde, meldet keine Änderung.
            paare.with(|_| ());
            modell.with(|_| ());
            if vorher.is_some() {
                let _ = b.nachricht.try_set(None);
            }
        });
    }
    // Formular „Frage speichern“: Name, Beschreibung, Rückfrage vor dem Überschreiben.
    let formular = RwSignal::new(false);
    let name = RwSignal::new(String::new());
    let beschreibung = RwSignal::new(String::new());
    let rueckfrage = RwSignal::new(false);
    let speichere = {
        let navigate = navigate.clone();
        move |name_neu: String, beschreibung_neu: String, ersetzen: bool| {
            let Some(b) = bearbeiten else {
                return;
            };
            let paare = abfrage.with_untracked(paare_der_adresse);
            b.fuehre_in(
                datei.get_untracked(),
                Befehl::FrageSpeichern {
                    name: name_neu.clone(),
                    beschreibung: beschreibung_neu,
                    abfrage: paare,
                    ersetzen,
                },
                &t!(
                    format!("Frage „{name_neu}“ gespeichert."),
                    format!("Question “{name_neu}” saved.")
                ),
            );
            // Die Adresse nennt die gespeicherte Frage gleich; scheitert das Speichern,
            // findet sie sie nicht und zeigt wieder „Frage speichern“.
            let mut q = abfrage.get_untracked();
            q.insert(GESPEICHERT_SCHLUESSEL.to_owned(), name_neu);
            let pfad = ort.pathname.get_untracked();
            navigate(
                &format!("{pfad}{}", q.to_query_string()),
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
            formular.set(false);
            rueckfrage.set(false);
        }
    };
    let anlegen = {
        let speichere = speichere.clone();
        Callback::new(move |ersetzen: bool| {
            let n = name
                .get_untracked()
                .trim()
                .replace(char::is_whitespace, "_");
            if n.is_empty() {
                return;
            }
            let vergeben = fragen.with_untracked(|l| l.iter().any(|f| f.name == n));
            if vergeben && !ersetzen {
                rueckfrage.set(true);
                return;
            }
            speichere(n, beschreibung.get_untracked(), true);
        })
    };
    let ueberschreiben = {
        let speichere = speichere.clone();
        move |_| {
            if let Some(f) = offen.get_untracked() {
                speichere(f.name, f.beschreibung.unwrap_or_default(), true);
            }
        }
    };
    let zurueck = {
        let navigate = navigate.clone();
        move |_| {
            if let Some(f) = offen.get_untracked() {
                oeffne(
                    &navigate,
                    frage_neu,
                    &datei.get_untracked(),
                    &f,
                    &abfrage.get_untracked(),
                );
            }
        }
    };
    let einstieg = {
        let navigate = navigate.clone();
        move |f: GespeicherteFrage| {
            oeffne(
                &navigate,
                frage_neu,
                &datei.get_untracked(),
                &f,
                &abfrage.get_untracked(),
            );
        }
    };
    let wechsel = einstieg.clone();
    // Ohne gespeicherte Frage: Vorschläge aus Punkten und Nachweisen (H6), nur geholt,
    // wenn sie zu sehen sind, und neu bei jedem Stand.
    let vorschlaege = RwSignal::new(None::<protokoll::Einstieg>);
    {
        let werkstand = use_context::<Werkstand>();
        let auftrag = StoredValue::new(0_u32);
        Effect::new(move |_| {
            let zeigen = leer.get() && fragen.with(Vec::is_empty);
            let d = datei.get();
            if let Some(w) = werkstand {
                w.stand.track();
            }
            if !zeigen {
                return;
            }
            auftrag.update_value(|a| *a += 1);
            let nr = auftrag.get_value();
            leptos::task::spawn_local(async move {
                if let Ok(Ok(e)) = api::einstieg_holen(FragenAnfrage { datei: d }).await
                    && auftrag.try_get_value() == Some(nr)
                {
                    let _ = vorschlaege.try_set(Some(e));
                }
            });
        });
    }
    let vorschlag_oeffnen = {
        let navigate = navigate.clone();
        move |v: protokoll::Fragevorschlag| {
            oeffne_vorschlag(
                &navigate,
                frage_neu,
                &datei.get_untracked(),
                &v,
                &abfrage.get_untracked(),
            );
        }
    };
    let zu_den_punkten = {
        let navigate = navigate.clone();
        move |_| {
            let mut q = abfrage.get_untracked();
            q.insert("ansicht".to_owned(), "punkte".to_owned());
            navigate(
                &crate::werkbank::werkbank_adresse(&datei.get_untracked(), &q, Vorwahl::Fragen),
                NavigateOptions::default(),
            );
        }
    };
    let nachricht = move || {
        let b = bearbeiten?;
        b.nachricht.get().map(|n| {
            view! {
                <p class="gespeichert-nachricht" class:fehler=n.fehler role="status">
                    {n.text.clone()}
                    {(!n.fehler).then(|| view! {
                        <button type="button" class="rueckgaengig" data-gespeichert-knopf="rueckgaengig"
                            title=t!("Die letzte Änderung an der Datei zurücknehmen", "Undo the last change to the file")
                            on:click=move |_| b.rueckgaengig()>{t!("rückgängig", "undo")}</button>
                    })}
                    <button type="button" title=t!("schließen", "close") on:click=move |_| b.nachricht.set(None)>"×"</button>
                </p>
            }
        })
    };

    view! {
        <div class="gespeichert" data-gespeichert-kopf>
            {move || offen.get().map(|f| {
                let ueberschreiben = ueberschreiben.clone();
                let zurueck = zurueck.clone();
                view! {
                    <div class="gespeichert-offen" data-gespeichert=f.name.clone() class:nicht-stellbar=!f.stellbar>
                        <span class="gespeichert-titel">
                            <span class="art">{t!("Gespeicherte Frage ", "Saved question ")}</span>
                            <strong>{f.name.clone()}</strong>
                            {f.beschreibung.clone().map(|b| view! { <span class="rest">{format!(": {b}")}</span> })}
                        </span>
                        <Show when=move || geaendert.get()>
                            <span class="geaendert" data-gespeichert-geaendert title=t!("Die Frage weicht von der gespeicherten ab", "The question differs from the saved one")>{t!("geändert", "changed")}</span>
                            <button type="button" data-gespeichert-knopf=t!("speichern", "save") on:click=ueberschreiben.clone()>{t!("speichern", "save")}</button>
                            <button type="button" data-gespeichert-knopf="zurueck" on:click=zurueck.clone()>{t!("zurück zur gespeicherten", "back to the saved one")}</button>
                        </Show>
                        {(!f.stellbar).then(|| view! { <Hindernisse frage=f.clone() datei=datei nachladen=nachladen/> })}
                    </div>
                }
            })}
            {move || (offen.get().is_none() && !leer.get()).then(|| {
                view! {
                    <Show
                        when=move || formular.get()
                        fallback=move || view! {
                            <button type="button" class="frage-speichern" data-gespeichert-knopf="neu"
                                on:click=move |_| {
                                    rueckfrage.set(false);
                                    // Ein freier Name als Vorschlag, damit „speichern“ gleich geht.
                                    if name.get_untracked().trim().is_empty() {
                                        let vergeben = |n: &str| fragen.with_untracked(|l| l.iter().any(|f| f.name == n));
                                        let frei = std::iter::once(t!("Frage", "Question").to_owned())
                                            .chain((2..1000).map(|i| t!(format!("Frage{i}"), format!("Question{i}"))))
                                            .find(|n| !vergeben(n))
                                            .unwrap_or_default();
                                        name.set(frei);
                                    }
                                    formular.set(true);
                                }>{t!("Frage speichern", "Save question")}</button>
                        }
                    >
                        <form class="frage-speichern-form" on:submit=move |ev: leptos::ev::SubmitEvent| { ev.prevent_default(); anlegen.run(false); }>
                            <input type="text" data-frage-name placeholder=t!("Name (ein Wort)", "Name (one word)") autofocus
                                prop:value=move || name.get()
                                on:input=move |ev| { name.set(event_target_value(&ev)); rueckfrage.set(false); }/>
                            <input type="text" data-frage-beschreibung placeholder=t!("Beschreibung (was sie fragt)", "Description (what it asks)")
                                prop:value=move || beschreibung.get()
                                on:input=move |ev| beschreibung.set(event_target_value(&ev))/>
                            <button type="submit" data-gespeichert-knopf="anlegen">{t!("speichern", "save")}</button>
                            <Show when=move || name.with(|n| n.trim().contains(char::is_whitespace))>
                                <span class="rueckfrage" data-frage-name-hinweis>{move || t!(format!("Fragen heißen mit einem Wort: „{}“", name.get().trim().replace(char::is_whitespace, "_")), format!("Questions are named with one word: “{}”", name.get().trim().replace(char::is_whitespace, "_")))}</span>
                            </Show>
                            <Show when=move || name.with(|n| n.trim().is_empty())>
                                <span class="rueckfrage" data-frage-name-hinweis>{t!("Die Frage braucht einen Namen.", "The question needs a name.")}</span>
                            </Show>
                            <button type="button" on:click=move |_| formular.set(false)>{t!("abbrechen", "cancel")}</button>
                            <Show when=move || rueckfrage.get()>
                                <span class="rueckfrage">{move || t!(format!("„{}“ gibt es schon. ", name.get().trim()), format!("“{}” already exists. ", name.get().trim()))}</span>
                                <button type="button" data-gespeichert-knopf="ueberschreiben" on:click=move |_| anlegen.run(true)>{t!("überschreiben", "overwrite")}</button>
                            </Show>
                        </form>
                    </Show>
                }
            })}
            {move || (offen.get().is_none() && leer.get() && fragen.with(|l| !l.is_empty())).then(|| {
                let einstieg = einstieg.clone();
                view! {
                    <div class="frage-einstieg" data-frage-einstieg>
                        <p class="einstieg-titel">{t!("Was kann ich dieses Modell fragen?", "What can I ask this model?")}</p>
                        <ul>
                            {fragen.get().into_iter().map(|f| {
                                let einstieg = einstieg.clone();
                                let f2 = f.clone();
                                view! {
                                    <li class:nicht-stellbar=!f.stellbar>
                                        <button type="button" data-frage-oeffnen=f.name.clone() on:click=move |_| einstieg(f2.clone())>
                                            {f.name.clone()}
                                        </button>
                                        {f.beschreibung.clone().map(|b| view! { <span class="rest">{format!(" {b}")}</span> })}
                                        {(!f.stellbar).then(|| view! { <span class="marke" title=t!("nicht stellbar", "cannot be asked")>{t!(" ⚠ nicht stellbar", " ⚠ cannot be asked")}</span> })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        <p class="rest">{t!("… oder unten eine eigene Frage stellen.", "… or ask your own question below.")}</p>
                    </div>
                }
            })}
            {move || (offen.get().is_none() && leer.get() && fragen.with(Vec::is_empty)).then(|| {
                let e = vorschlaege.get()?;
                let oeffnen = vorschlag_oeffnen.clone();
                let zu_den_punkten = zu_den_punkten.clone();
                Some(match e.luecke {
                    Some(luecke) => {
                        let satz = match luecke {
                            protokoll::Einstiegsluecke::KeinPunkt => t!("Für Vorschläge fehlt ein Punkt: Werte, an denen das Modell gerechnet wird.", "Suggestions need a point: values at which the model is computed."),
                            protokoll::Einstiegsluecke::KeinPunktKeinNachweis => t!("Für Vorschläge fehlt ein Punkt (Werte, an denen das Modell gerechnet wird); Nachweise hat es auch noch keine.", "Suggestions need a point (values at which the model is computed); it has no checks yet either."),
                        };
                        view! {
                            <div class="frage-einstieg" data-frage-einstieg="luecke">
                                <p class="rest">{satz}" "
                                    <button type="button" data-einstieg-knopf="punkte" on:click=zu_den_punkten>{t!("zu den Punkten", "to the points")}</button>
                                </p>
                            </div>
                        }.into_any()
                    }
                    None if e.vorschlaege.is_empty() => ().into_any(),
                    None => view! {
                        <div class="frage-einstieg" data-frage-einstieg="vorschlaege">
                            <p class="einstieg-titel">{t!("Was kann ich dieses Modell fragen?", "What can I ask this model?")}</p>
                            <ul>
                                {e.vorschlaege.into_iter().map(|v| {
                                    let oeffnen = oeffnen.clone();
                                    let v2 = v.clone();
                                    view! {
                                        <li>
                                            <button type="button" data-frage-vorschlag=v.titel.clone() title=t!("Stellt diese Frage; gespeichert wird nichts", "Asks this question; nothing is saved") on:click=move |_| oeffnen(v2.clone())>
                                                {v.titel.clone()}
                                            </button>
                                            <span class="rest">{format!(" {}", v.erklaerung)}</span>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                            <p class="rest">{t!("… oder unten eine eigene Frage stellen.", "… or ask your own question below.")}</p>
                        </div>
                    }.into_any(),
                })
            })}
            {move || {
                // Wechsel zu einer anderen gespeicherten Frage, solange eine Frage steht (bei
                // leerer Frage zeigt der Einstieg sie schon als Liste).
                let jetzt = offen_name.get();
                let andere: Vec<GespeicherteFrage> = fragen.with(|l| {
                    l.iter().filter(|f| Some(&f.name) != jetzt.as_ref()).cloned().collect()
                });
                (!leer.get() && !andere.is_empty()).then(|| {
                    let wechsel = wechsel.clone();
                    let liste = andere.clone();
                    view! {
                        <label class="frage-wechsel">
                            <span>{t!("Andere Frage:", "Other question:")}</span>
                            <select data-frage-wechsel
                                title=t!("Eine andere gespeicherte Frage dieses Modells öffnen", "Open another saved question of this model")
                                on:change=move |ev| {
                                    let el = event_target::<web_sys::HtmlSelectElement>(&ev);
                                    let n = el.value();
                                    el.set_value("");
                                    if let Some(f) = liste.iter().find(|f| f.name == n) {
                                        wechsel(f.clone());
                                    }
                                }>
                                <option value="" selected>{t!("wählen …", "choose …")}</option>
                                {andere.into_iter().map(|f| {
                                    let text = f.beschreibung.as_ref().map_or_else(|| f.name.clone(), |b| format!("{}: {b}", f.name));
                                    view! { <option value=f.name.clone()>{text}</option> }
                                }).collect_view()}
                            </select>
                        </label>
                    }
                })
            }}
            {nachricht}
        </div>
    }
    .into_any()
}

/// Was einer nicht stellbaren Frage fehlt, mit den Vorschlägen des Kerns als Knöpfe.
#[component]
fn Hindernisse(
    frage: GespeicherteFrage,
    datei: Memo<DateiPfad>,
    /// Nach einer Korrektur die Frage neu aus dem Text öffnen.
    nachladen: RwSignal<Option<String>>,
) -> impl IntoView {
    let bearbeiten = use_context::<Bearbeiten>();
    let frage_neu = use_context::<FrageNeu>();
    let abfrage = use_query_map();
    let navigate = StoredValue::new(use_navigate());
    let ort = leptos_router::hooks::use_location();
    let fname = frage.name.clone();
    // Den Namen aus der Frage in der Adresse nehmen; danach „geändert“ mit „speichern“.
    let heraus = move |name: String| {
        let mut q = ParamsMap::new();
        for (k, w) in alle_paare(&abfrage.get_untracked()) {
            let genannt = if fragepaar(&k) {
                let kopf = w.split([':', '=']).next().unwrap_or_default().trim();
                kopf == name
            } else {
                false
            };
            if !genannt {
                q.insert(k, w);
            }
        }
        if let Some(n) = frage_neu {
            n.wartet.set(true);
        }
        let ziel = format!("{}{}", ort.pathname.get_untracked(), q.to_query_string());
        navigate.with_value(|nav| {
            nav(
                &ziel,
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        });
    };
    view! {
        <div class="frage-hindernisse" data-frage-hindernisse>
            <p>{t!("Diese Frage lässt sich so nicht stellen; das Modell bleibt benutzbar:", "This question cannot be asked like this; the model stays usable:")}</p>
            <ul>
                {frage.hindernisse.into_iter().map(|h| view! {
                    <li>
                        {t!(format!("Zeile {}: {}", h.zeile, h.text), format!("Line {}: {}", h.zeile, h.text))}
                        {h.name.clone().map(|n| {
                                                        view! {
                                <button type="button" class="korrektur" data-frage-heraus=n.clone()
                                    title=t!("Den Namen aus der Frage nehmen; danach „speichern“", "Remove the name from the question; then “save”")
                                    on:click=move |_| heraus(n.clone())>{t!("aus der Frage nehmen", "remove from the question")}</button>
                            }
                        })}
                        {h.korrekturen.into_iter().map(|k| {
                            let titel = k.titel.clone();
                            let fname = fname.clone();
                            view! {
                                <button type="button" class="korrektur" data-frage-korrektur=k.neu.clone() on:click=move |_| {
                                    nachladen.set(Some(fname.clone()));
                                    if let Some(b) = bearbeiten {
                                        b.fuehre_in(
                                            datei.get_untracked(),
                                            Befehl::Ersetzen {
                                                zeile: k.zeile,
                                                spalte: k.spalte,
                                                laenge: k.laenge,
                                                alt: k.alt.clone(),
                                                neu: k.neu.clone(),
                                            },
                                            &t!(format!("{} erledigt.", k.titel), format!("{} done.", k.titel)),
                                        );
                                    }
                                }>{titel}</button>
                            }
                        }).collect_view()}
                    </li>
                }).collect_view()}
            </ul>
        </div>
    }
}

/// Eine gespeicherte Frage im Baum: Klick stellt sie, dazu umbenennen und entfernen.
#[component]
#[expect(
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    reason = "ein Knoten mit Umbenennen; Komponenten bekommen ihre Werte"
)]
pub(crate) fn Frageknoten(datei: DateiPfad, frage: GespeicherteFrage) -> impl IntoView {
    let bearbeiten = use_context::<Bearbeiten>();
    let frage_neu = use_context::<FrageNeu>();
    let abfrage = use_query_map();
    let navigate = use_navigate();
    let href = {
        let datei = datei.clone();
        let f = frage.clone();
        move || abfrage.with(|q| adresse_fuer(&datei, &f, q))
    };
    let klick = {
        let datei = datei.clone();
        let f = frage.clone();
        move |ev: leptos::ev::MouseEvent| {
            if ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.button() != 0 {
                return;
            }
            ev.prevent_default();
            oeffne(&navigate, frage_neu, &datei, &f, &abfrage.get_untracked());
        }
    };
    let umbenennen = RwSignal::new(false);
    let neu_name = RwSignal::new(frage.name.clone());
    let benenne = {
        let datei = datei.clone();
        let alt = frage.name.clone();
        move || {
            // Enter und das Verlassen des Felds rufen beide; nur einmal umbenennen.
            if umbenennen.try_get_untracked() != Some(true) {
                return;
            }
            umbenennen.set(false);
            let Some(neu) = neu_name.try_get_untracked() else {
                return;
            };
            let neu = neu.trim().to_owned();
            if neu.is_empty() || neu == alt {
                return;
            }
            if let Some(b) = bearbeiten {
                b.fuehre_in(
                    datei.clone(),
                    Befehl::Umbenennen {
                        element: format!("frage:{alt}"),
                        neu: neu.clone(),
                    },
                    &t!(
                        format!("Frage „{alt}“ heißt jetzt „{neu}“."),
                        format!("Question “{alt}” is now “{neu}”.")
                    ),
                );
            }
        }
    };
    let entferne = {
        let datei = datei.clone();
        let name = frage.name.clone();
        move |_| {
            if let Some(b) = bearbeiten {
                b.fuehre_in(
                    datei.clone(),
                    Befehl::Entfernen(vec![format!("frage:{name}")]),
                    &t!(
                        format!("Frage „{name}“ entfernt (Strg+Z holt sie zurück)."),
                        format!("Question “{name}” removed (Ctrl+Z brings it back).")
                    ),
                );
            }
        }
    };
    let titel = if frage.stellbar {
        frage.beschreibung.clone().unwrap_or_default()
    } else {
        frage
            .hindernisse
            .iter()
            .map(|h| h.text.clone())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let name = frage.name.clone();
    view! {
        <li class="baum-frage" role="treeitem" data-frage=frage.name.clone() class:nicht-stellbar=!frage.stellbar>
            <span class="baum-zeile">
                <span class="art">{t!("Frage ", "Question ")}</span>
                <Show
                    when=move || umbenennen.get()
                    fallback={
                        let name = name.clone();
                        let titel = titel.clone();
                        let href = href.clone();
                        let klick = klick.clone();
                        move || view! { <a href=href.clone() title=titel.clone() on:click=klick.clone()>{name.clone()}</a> }
                    }
                >
                    <input type="text" class="baum-umbenennen" data-frage-umbenennen
                        prop:value=move || neu_name.get()
                        on:input=move |ev| neu_name.set(event_target_value(&ev))
                        on:keydown={
                            let benenne = benenne.clone();
                            move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
                                "Enter" => benenne(),
                                "Escape" => umbenennen.set(false),
                                _ => {}
                            }
                        }
                        on:blur={
                            let benenne = benenne.clone();
                            move |_| benenne()
                        }/>
                </Show>
                {(!frage.stellbar).then(|| view! { <span class="marke" title=t!("nicht stellbar", "cannot be asked")>" ⚠"</span> })}
                {frage.beschreibung.clone().map(|b| view! { <span class="rest">{format!(" · {b}")}</span> })}
                {bearbeiten.map(|_| view! {
                    <span class="baum-knoepfe">
                        <button type="button" data-frage-knopf=t!("umbenennen", "rename") title=t!("umbenennen", "rename") on:click=move |_| umbenennen.set(true)>"✎"</button>
                        <button type="button" data-frage-knopf=t!("entfernen", "remove") title=t!("entfernen", "remove") on:click=entferne.clone()>"×"</button>
                    </span>
                })}
            </span>
        </li>
    }
}
