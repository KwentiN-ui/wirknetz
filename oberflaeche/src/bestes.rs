//! Frageart „Bestes“: Ziel, freie Größen und Lastfälle in der Frage, das Ergebnis als
//! Vorschlag über der gewöhnlichen Antwort. Nichts ändert sich, bis man den Vorschlag
//! übernimmt.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    BestesAnfrage, BestesAntwort, BestesErgebnis, BestesFehler, Bindend, Blockkennung, Frage,
    GroesseInfo, GroesseName, Lastfall, Loesbarkeitsgrenze, Nachweiswert, Rand, SUCHE_SCHLUESSEL,
    Suchvorgabe, Vorschlag, Zielrichtung,
};

use crate::api;
use crate::format::{Aussage, Satzgroesse, kurz, satz, zahl};
use crate::teile::{Meldung, MeldungArt, mit_einheit};

/// Ergebnis der Suche, wie es vom Server kommt; `None` ohne Suche.
pub(crate) type Suchergebnis = Option<Result<Result<BestesAntwort, BestesFehler>, ServerFnError>>;

/// Stand der Suche auf der Seite: Vorgabe der Adresse, Ergebnis und die Bitte, einen
/// Vorschlag als Arbeitspunkt zu übernehmen (die Frage setzt sie um).
#[derive(Debug, Clone, Copy)]
pub(crate) struct BestesStand {
    /// Vorgabe aus der Adresse.
    pub(crate) vorgabe: Memo<Suchvorgabe>,
    /// Ergebnis; liegt an fester Stelle der Seite.
    pub(crate) ergebnis: Resource<Suchergebnis>,
    /// Fehler des Baus, für die Eingabe.
    pub(crate) fehler: Memo<Option<BestesFehler>>,
    /// Werte der freien Größen, die die Frage übernehmen soll.
    pub(crate) uebernehmen: RwSignal<Option<Vec<(GroesseName, f64)>>>,
    /// Freie Größen, solange ein Vorschlag steht (Blockbild).
    pub(crate) variiert: Memo<Vec<GroesseName>>,
    /// Bindende Nachweise des Vorschlags (Blockbild).
    pub(crate) bindend: Memo<Vec<Blockkennung>>,
}

impl BestesStand {
    /// Legt den Stand an: Die Suche läuft nur mit `suche=1` und einem Ziel in der Adresse.
    pub(crate) fn neu(frage: Memo<Frage>, abfrage: Memo<ParamsMap>) -> Self {
        let vorgabe = Memo::new(move |_| {
            abfrage.with(|q| Suchvorgabe::aus_abfrage(q.into_iter().map(|(k, v)| (k.as_ref(), v))))
        });
        let suche = Memo::new(move |_| abfrage.with(|q| q.get_str(SUCHE_SCHLUESSEL).is_some()));
        let ergebnis = Resource::new(
            move || (frage.get(), vorgabe.get(), suche.get()),
            |(f, v, suche)| async move {
                let (Some((ziel, richtung)), true) = (v.ziel, suche) else {
                    return None;
                };
                Some(
                    api::bestes_suchen(BestesAnfrage {
                        frage: f,
                        ziel,
                        richtung,
                        frei: v.frei,
                        lastfaelle: v.lastfaelle,
                    })
                    .await,
                )
            },
        );
        let fehler = Memo::new(move |_| match ergebnis.get() {
            Some(Some(Ok(Err(f)))) => Some(f),
            _ => None,
        });
        let antwort = Memo::new(move |_| match ergebnis.get() {
            Some(Some(Ok(Ok(a)))) => Some(a),
            _ => None,
        });
        let variiert = Memo::new(move |_| {
            antwort.with(|a| {
                a.as_ref()
                    .map(|a| {
                        a.ergebnis
                            .vorschlag()
                            .frei
                            .iter()
                            .map(|f| f.groesse.clone())
                            .collect()
                    })
                    .unwrap_or_default()
            })
        });
        let bindend = Memo::new(move |_| {
            antwort.with(|a| match a.as_ref().map(|a| &a.ergebnis) {
                Some(BestesErgebnis::Gefunden { bindend, .. }) => bindend
                    .iter()
                    .filter_map(|b| match b {
                        Bindend::Nachweis { block, .. } => Some(block.clone()),
                        _ => None,
                    })
                    .collect(),
                Some(BestesErgebnis::NichtErfuellbar { verletzt, .. }) => {
                    verletzt.iter().map(|v| v.block.clone()).collect()
                }
                _ => Vec::new(),
            })
        });
        Self {
            vorgabe,
            ergebnis,
            fehler,
            uebernehmen: RwSignal::new(None),
            variiert,
            bindend,
        }
    }
}

/// Adresse der Frage mit der Vorgabe der Suche; mit `suche` steht der Vorschlag.
pub(crate) fn adresse(frage: &Frage, vorgabe: &Suchvorgabe, suche: bool) -> String {
    let mut paare: ParamsMap = frage.als_abfrage().into_iter().collect();
    for (k, w) in vorgabe.als_abfrage() {
        paare.insert(k, w);
    }
    if suche {
        paare.insert(SUCHE_SCHLUESSEL, "1".to_owned());
    }
    format!("/modell/{}{}", frage.modell, paare.to_query_string())
}

/// Die Größe, die ein Fehler des Baus betrifft, damit ihre Zeile ihn zeigt.
pub(crate) fn betroffene_groesse(f: &BestesFehler) -> Option<&GroesseName> {
    match f {
        BestesFehler::FreieNichtBekannt { groesse }
        | BestesFehler::FreieOhneBereich { groesse }
        | BestesFehler::FreieDiskret { groesse }
        | BestesFehler::LastfallBelegtFreie { groesse, .. }
        | BestesFehler::LastfallBelegtUnbekannte { groesse, .. }
        | BestesFehler::LastfallUnlesbar { groesse, .. } => Some(groesse),
        BestesFehler::ZielNichtGesucht { ziel } | BestesFehler::ZielOhneFreie { ziel } => {
            Some(ziel)
        }
        _ => None,
    }
}

/// Der Lastfall, den ein Fehler des Baus nennt.
fn betroffener_lastfall(f: &BestesFehler) -> Option<&str> {
    match f {
        BestesFehler::LastfallBelegtFreie { lastfall, .. }
        | BestesFehler::LastfallBelegtUnbekannte { lastfall, .. }
        | BestesFehler::LastfallUnlesbar { lastfall, .. }
        | BestesFehler::LastfallDoppelt { lastfall }
        | BestesFehler::LastfallNichtLoesbar { lastfall, .. } => Some(lastfall),
        _ => None,
    }
}

/// Angaben zu einer Zusatzgröße aus ihrer Eingabe `Name [Einheit] von..bis "Beschreibung"`,
/// bis der Server sie beim nächsten Laden selbst beschreibt; `None` ohne Namen.
pub(crate) fn zusatzgroesse_info(text: &str) -> Option<GroesseInfo> {
    let text = text.trim();
    let name: String = text
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '[')
        .collect();
    if name.is_empty() {
        return None;
    }
    let einheit = text
        .split_once('[')
        .and_then(|(_, r)| r.split_once(']'))
        .map_or_else(String::new, |(e, _)| e.trim().to_owned());
    let beschreibung = text
        .split_once('"')
        .map_or_else(String::new, |(_, r)| r.trim_end_matches('"').to_owned());
    let bereich = text.split_whitespace().find_map(|w| {
        let (u, o) = w.split_once("..")?;
        Some(protokoll::Bereich {
            unten: u.parse().ok()?,
            oben: o.parse().ok()?,
        })
    });
    Some(GroesseInfo {
        herkunft: protokoll::Herkunft::direkt(&name),
        name: GroesseName::neu(&name),
        einheit,
        art: protokoll::Art::Folgt,
        beschreibung,
        bereich,
        wertart: match bereich {
            Some(b) if b.unten <= 0.0 => protokoll::Wertart::MitVorzeichen,
            _ => protokoll::Wertart::Positiv,
        },
        menge: protokoll::Wertemenge::Stetig,
    })
}

/// Zusatzgrößen der Frage: Eingabe `Name [Einheit] von..bis`; eine neue erscheint als
/// gesuchte Größe in der Tabelle, damit ein zusammengesetztes Ziel wählbar wird.
#[component]
pub(crate) fn ZusatzgroessenWahl(
    zusatzgroessen: RwSignal<Vec<String>>,
    anlegen: impl Fn(GroesseInfo) + Copy + Send + Sync + 'static,
    entfernen: impl Fn(GroesseName) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let stand = use_context::<BestesStand>();
    let eingabe = RwSignal::new(String::new());
    let hinzu = move || {
        let text = eingabe.get_untracked().trim().to_owned();
        let Some(info) = zusatzgroesse_info(&text) else {
            return;
        };
        zusatzgroessen.update(|z| {
            if !z
                .iter()
                .any(|t| zusatzgroesse_info(t).is_some_and(|i| i.name == info.name))
            {
                z.push(text);
            }
        });
        anlegen(info);
        eingabe.set(String::new());
    };
    view! {
        <h3>"Zusatzgrößen"</h3>
        <ul class="zusatzgroessen">
            <For each=move || zusatzgroessen.get() key=Clone::clone let(text)>
                {
                    let name = zusatzgroesse_info(&text).map(|i| i.name);
                    let markiert = {
                        let name = name.clone();
                        move || {
                            stand.is_some_and(|s| {
                                s.fehler.with(|f| {
                                    f.as_ref()
                                        .and_then(betroffene_groesse)
                                        .is_some_and(|g| Some(g) == name.as_ref())
                                })
                            })
                        }
                    };
                    let weg = text.clone();
                    view! {
                        <li class:fehler=markiert>
                            <code>{text.clone()}</code> " "
                            <button type="button" on:click=move |_| {
                                zusatzgroessen.update(|z| z.retain(|t| *t != weg));
                                if let Some(n) = name.clone() {
                                    entfernen(n);
                                }
                            }>"Entfernen"</button>
                        </li>
                    }
                }
            </For>
        </ul>
        <label class="suche zusatzgroesse-eingabe">
            "Zusatzgröße "
            <input
                class="zusatzgroesse"
                aria-label="Zusatzgröße"
                placeholder="Name [Einheit] von..bis, etwa vol [m^3]"
                prop:value=move || eingabe.get()
                on:input:target=move |ev| eingabe.set(ev.target().value())
                on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                    if ev.key() == "Enter" {
                        ev.prevent_default();
                        hinzu();
                    }
                }
            />
            " "
            <button type="button" on:click=move |_| hinzu()>"Zusatzgröße anlegen"</button>
        </label>
    }
}

/// Eingabe der Suche in der Frage: Zeile „Ziel“, Lastfälle und die Fehler des Baus, die
/// keine einzelne Größe betreffen.
#[component]
pub(crate) fn SuchEingabe(
    /// Ziel und Richtung.
    ziel: RwSignal<Option<(GroesseName, Zielrichtung)>>,
    /// Gesuchte Größen der Tabelle, aus denen das Ziel gewählt wird.
    #[prop(into)]
    gesuchte: Signal<Vec<GroesseName>>,
    /// Weitere Lastfälle.
    lastfaelle: RwSignal<Vec<Lastfall>>,
    /// Punkte des Modells mit ihren bekannten, nicht freien Werten, als Lastfall
    /// übernehmbar.
    #[prop(into)]
    punkte: Signal<Vec<Lastfall>>,
) -> impl IntoView {
    let stand = use_context::<BestesStand>();
    let fehler = Memo::new(move |_| stand.and_then(|s| s.fehler.get()));
    let ziel_name =
        move || ziel.with(|z| z.as_ref().map(|(g, _)| g.to_string()).unwrap_or_default());
    let richtung = move || ziel.with(|z| z.as_ref().map_or(Zielrichtung::Kleinstes, |(_, r)| *r));
    let optionen = move || {
        let gewaehlt = ziel_name();
        let mut namen = gesuchte.get();
        // Ein Ziel, das nicht (mehr) gesucht ist, bleibt wählbar; der Fehler sagt es.
        if !gewaehlt.is_empty() && !namen.iter().any(|g| g.als_str() == gewaehlt) {
            namen.push(GroesseName::neu(&gewaehlt));
        }
        namen
            .into_iter()
            .map(|g| {
                let t = g.to_string();
                let ist = t == gewaehlt;
                view! { <option value=t.clone() selected=ist>{t.clone()}</option> }
            })
            .collect_view()
    };
    let setze_ziel = move |text: String| {
        if text.is_empty() {
            ziel.set(None);
        } else {
            let r = richtung();
            ziel.set(Some((GroesseName::neu(&text), r)));
        }
    };
    let setze_richtung = move |text: String| {
        let r = Zielrichtung::aus_wort(&text).unwrap_or(Zielrichtung::Kleinstes);
        ziel.update(|z| {
            if let Some((_, alt)) = z {
                *alt = r;
            }
        });
    };
    // Fehler der Frage zeigt die gewöhnliche Antwort; die einer Größe ihre Zeile.
    let satz_fehler = view! {
        <FehlerSatz passt=|f: &BestesFehler| {
            !matches!(f, BestesFehler::Frage(_)) && betroffene_groesse(f).is_none()
        }/>
    };
    view! {
        <h3>"Bestes suchen"</h3>
        <div class="ziel" class:fehler=move || fehler.with(|f| f.as_ref().is_some_and(|f| {
            matches!(f, BestesFehler::ZielNichtGesucht { .. } | BestesFehler::ZielOhneFreie { .. } | BestesFehler::KeineFreieGroesse)
        }))>
            <label>
                "Ziel "
                <select
                    aria-label="Ziel"
                    prop:value=ziel_name
                    on:change:target=move |ev| setze_ziel(ev.target().value())
                >
                    <option value="" selected=move || ziel.with(Option::is_none)>"– keins –"</option>
                    {optionen}
                </select>
            </label>
            " "
            {move || ziel.with(Option::is_some).then(|| {
                let r = richtung();
                view! {
                    <select
                        aria-label="Richtung des Ziels"
                        prop:value=move || richtung().als_wort()
                        on:change:target=move |ev| setze_richtung(ev.target().value())
                    >
                        <option value=Zielrichtung::Kleinstes.als_wort() selected=r == Zielrichtung::Kleinstes>"kleinstes"</option>
                        <option value=Zielrichtung::Groesstes.als_wort() selected=r == Zielrichtung::Groesstes>"größtes"</option>
                    </select>
                    <span class="rest">" Haken „frei“ an bekannten Größen setzen; die Suche verändert nur sie."</span>
                }
            })}
            {satz_fehler}
        </div>
        {move || ziel.with(Option::is_some).then(|| view! {
            <LastfallWahl lastfaelle punkte fehler/>
        })}
    }
}

/// Liste der Lastfälle mit Eingabe `Name` und `Q=16000, L=26`.
#[component]
fn LastfallWahl(
    lastfaelle: RwSignal<Vec<Lastfall>>,
    punkte: Signal<Vec<Lastfall>>,
    fehler: Memo<Option<BestesFehler>>,
) -> impl IntoView {
    let name = RwSignal::new(String::new());
    let werte = RwSignal::new(String::new());
    let hinzu = move || {
        let text = format!(
            "{}:{}",
            name.get_untracked().trim(),
            werte.get_untracked().replace(';', ",")
        );
        if let Some(l) = Lastfall::aus_wert(&text) {
            lastfaelle.update(|v| {
                v.retain(|x| x.name != l.name);
                v.push(l);
            });
            name.set(String::new());
            werte.set(String::new());
        }
    };
    let als_lastfall = move |l: Lastfall| {
        lastfaelle.update(|v| {
            v.retain(|x| x.name != l.name);
            v.push(l);
        });
    };
    view! {
        <div class="lastfaelle">
            <p class="rest">"Lastfälle: Der Arbeitspunkt ist der erste; jeder weitere ändert bekannte, nicht freie Größen. Die Nachweise gelten in allen."</p>
            <ul>
                <For each=move || lastfaelle.get() key=|l| l.als_wert() let(l)>
                    {
                        let n = l.name.clone();
                        let markiert = {
                            let n = n.clone();
                            move || fehler.with(|f| f.as_ref().and_then(betroffener_lastfall) == Some(n.as_str()))
                        };
                        let werte = l
                            .werte
                            .iter()
                            .map(|(g, w)| format!("{g} = {w}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        view! {
                            <li class="lastfall" class:fehler=markiert>
                                <strong>{l.name.clone()}</strong> ": " {werte} " "
                                <button type="button" on:click=move |_| lastfaelle.update(|v| v.retain(|x| x.name != n))>"Entfernen"</button>
                            </li>
                        }
                    }
                </For>
            </ul>
            <label class="suche">
                "Lastfall "
                <input
                    class="lastfall-name"
                    aria-label="Name des Lastfalls"
                    placeholder="Name"
                    prop:value=move || name.get()
                    on:input:target=move |ev| name.set(ev.target().value())
                />
                " "
                <input
                    class="lastfall-werte"
                    aria-label="Werte des Lastfalls"
                    placeholder="Q=16000, L=26"
                    prop:value=move || werte.get()
                    on:input:target=move |ev| werte.set(ev.target().value())
                    on:keydown=move |ev: leptos::ev::KeyboardEvent| {
                        if ev.key() == "Enter" {
                            ev.prevent_default();
                            hinzu();
                        }
                    }
                />
                " "
                <button type="button" on:click=move |_| hinzu()>"Lastfall anlegen"</button>
            </label>
            {move || {
                let knoepfe = punkte
                    .get()
                    .into_iter()
                    .filter(|l| !l.werte.is_empty())
                    .map(|l| {
                        let titel = format!("Punkt {} als Lastfall", l.name);
                        view! { <button type="button" on:click=move |_| als_lastfall(l.clone())>{titel}</button> }
                    })
                    .collect_view();
                view! { <p class="punkte">{knoepfe}</p> }
            }}
        </div>
    }
}

/// Haken „frei“ einer bekannten Größe, solange ein Ziel steht. Diskrete Größen haben ihn
/// nicht; bei anderen Arten als „wählbar“ steht ein Hinweis daneben.
pub(crate) fn frei_haken(
    info: &GroesseInfo,
    variiert: RwSignal<Vec<GroesseName>>,
    ziel: RwSignal<Option<(GroesseName, Zielrichtung)>>,
) -> impl Fn() -> Option<AnyView> + Clone + Send + Sync + use<> {
    let name = info.name.clone();
    let diskret = !matches!(info.menge, protokoll::Wertemenge::Stetig);
    let waehlbar = info.art == protokoll::Art::Waehlbar;
    move || {
        ziel.with(Option::is_some).then(|| {
            if diskret {
                return view! {
                    <span class="frei-hinweis">"diskrete Größen sucht die Optimierung noch nicht"</span>
                }
                .into_any();
            }
            let (lesen, schreiben) = (name.clone(), name.clone());
            // Hinweis bei anderen Arten als „wählbar“: blass, der Satz im Titel.
            let titel = (!waehlbar).then(|| {
                format!(
                    "{name} ist nicht als wählbar beschrieben; die Suche verändert sie trotzdem, \
                     wenn der Haken sitzt."
                )
            });
            view! {
                <label class="frei-haken" class:nicht-waehlbar=!waehlbar title=titel>
                    <input
                        type="checkbox"
                        aria-label=format!("{name} frei")
                        prop:checked=move || variiert.with(|v| v.contains(&lesen))
                        on:change:target=move |ev| {
                            let an = ev.target().checked();
                            variiert.update(|v| {
                                v.retain(|g| *g != schreiben);
                                if an {
                                    v.push(schreiben.clone());
                                }
                            });
                        }
                    />
                    " frei"
                </label>
            }
            .into_any()
        })
    }
}

/// Satz eines Fehlers des Baus, wenn er diese Größe betrifft.
pub(crate) fn fehler_an_groesse(name: GroesseName) -> impl IntoView {
    view! { <FehlerSatz passt=move |f: &BestesFehler| betroffene_groesse(f) == Some(&name)/> }
}

/// Satz des Fehlers des Baus, wenn `passt` ihn hier haben will. Wartet auf das Ergebnis der
/// Suche in eigener Grenze, damit die Frage darum nicht neu entsteht und das Hydrieren
/// dieselbe Gestalt findet.
#[component]
fn FehlerSatz(
    passt: impl Fn(&BestesFehler) -> bool + Clone + Send + Sync + 'static,
) -> impl IntoView {
    let stand = use_context::<BestesStand>();
    view! {
        <Transition fallback=|| ()>
            {move || {
                let passt = passt.clone();
                Suspend::new(async move {
                    let f = match stand {
                        Some(s) => match s.ergebnis.await {
                            Some(Ok(Err(f))) => Some(f),
                            _ => None,
                        },
                        None => None,
                    };
                    f.filter(|f| passt(f))
                        .map(|f| view! { <p class="fehler-satz">{f.to_string()}</p> })
                })
            }}
        </Transition>
    }
}

/// Der Vorschlag über der gewöhnlichen Antwort.
#[component]
pub(crate) fn VorschlagBereich() -> impl IntoView {
    let Some(stand) = use_context::<BestesStand>() else {
        return ().into_any();
    };
    view! {
        <Transition fallback=|| view! { <p>"Suche …"</p> }>
            {move || Suspend::new(async move {
                match stand.ergebnis.await {
                    None | Some(Ok(Err(_))) => ().into_any(),
                    Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                    Some(Ok(Ok(a))) => vorschlag_ansicht(&a, stand),
                }
            })}
        </Transition>
    }
    .into_any()
}

/// Lastfall im Satz: Mit nur dem Arbeitspunkt wird er nicht genannt.
fn im_lastfall(a: &BestesAntwort, lastfall: &str) -> String {
    if a.lastfaelle.len() > 1 {
        format!(" im Lastfall {lastfall}")
    } else {
        String::new()
    }
}

fn nachweiswert(w: Nachweiswert) -> String {
    match w {
        Nachweiswert::Auslastung(x) => format!("Auslastung {}", kurz(x)),
        Nachweiswert::Abstand(x) => format!("Abstand {}", kurz(x)),
        Nachweiswert::NichtBewertbar => "nicht bewertbar".to_owned(),
    }
}

fn rand_wort(r: Rand) -> &'static str {
    match r {
        Rand::Unten => "unteren",
        Rand::Oben => "oberen",
    }
}

/// Kopf des Vorschlags: Ziel vorher und nachher mit Änderung, Güte und Lösungen.
fn kopf(a: &BestesAntwort, v: &Vorschlag) -> String {
    let einheit = a
        .verzeichnis
        .groesse(&a.ziel)
        .map_or("", |g| g.einheit.as_str());
    if let BestesErgebnis::NichtErfuellbar { .. } = a.ergebnis {
        return format!(
            "Ort kleinster Verletzung: {} {} (Arbeitspunkt {}), {}, {} Lösungen",
            a.ziel,
            mit_einheit(v.ziel_nachher, einheit),
            mit_einheit(v.ziel_vorher, einheit),
            v.guete,
            v.loesungen
        );
    }
    vorschlag_kopf(a, v)
}

/// Satz zum unzulässigen Arbeitspunkt: „Der Arbeitspunkt verletzt Nachweis Durchbiegung
/// (Auslastung 1,31) und Nachweis Beulen (Auslastung 1,05) im Lastfall schwer; der Vorschlag
/// ist der beste zulässige Entwurf von dort aus.“ Je Lastfall eine Gruppe, in der Reihenfolge
/// der Lastfälle.
fn start_satz(a: &BestesAntwort, v: &Vorschlag) -> String {
    let gruppen: Vec<String> = a
        .lastfaelle
        .iter()
        .filter_map(|lf| {
            let namen: Vec<String> = v
                .start_verletzt
                .iter()
                .filter(|x| &x.lastfall == lf)
                .map(|x| format!("{} ({})", x.block, nachweiswert(x.wert)))
                .collect();
            let liste = match namen.split_last() {
                None => return None,
                Some((letzter, [])) => letzter.clone(),
                Some((letzter, davor)) => format!("{} und {letzter}", davor.join(", ")),
            };
            Some(format!("{liste}{}", im_lastfall(a, lf)))
        })
        .collect();
    format!(
        "Der Arbeitspunkt verletzt {}; der Vorschlag ist der beste zulässige Entwurf von dort aus.",
        gruppen.join(" sowie ")
    )
}

/// Kopf eines Vorschlags: Ziel vorher und nachher, die Änderung ohne Wertung.
fn vorschlag_kopf(a: &BestesAntwort, v: &Vorschlag) -> String {
    let einheit = a
        .verzeichnis
        .groesse(&a.ziel)
        .map_or("", |g| g.einheit.as_str());
    let ziel = &a.ziel;
    let aenderung = if v.ziel_vorher == 0.0 {
        String::new()
    } else {
        let p = (v.ziel_nachher / v.ziel_vorher - 1.0) * 100.0;
        format!(" ({}{} %)", if p < 0.0 { "−" } else { "+" }, kurz(p.abs()))
    };
    let loesungen = format!("{} Lösungen", v.loesungen);
    if keine_verbesserung(v) {
        return format!(
            "Keine Verbesserung: {ziel} bleibt bei {}, {}, {} Schritte, {loesungen}",
            mit_einheit(v.ziel_vorher, einheit),
            v.guete,
            v.schritte
        );
    }
    format!(
        "Vorschlag: {ziel} {} → {}{aenderung}, {}, {loesungen}",
        mit_einheit(v.ziel_vorher, einheit),
        mit_einheit(v.ziel_nachher, einheit),
        v.guete
    )
}

/// Ziel praktisch gleich und Ort nicht verschoben.
fn keine_verbesserung(v: &Vorschlag) -> bool {
    let gleich = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1e-300);
    v.zulaessig
        && gleich(v.ziel_vorher, v.ziel_nachher)
        && v.frei.iter().all(|f| gleich(f.vorher, f.nachher))
}

/// Ein Satz je bindendem Ding.
fn bindend_satz(a: &BestesAntwort, b: &Bindend) -> String {
    let ziel_info = a.verzeichnis.groesse(&a.ziel);
    let ziel = Satzgroesse {
        name: &a.ziel,
        einheit: ziel_info.map_or("", |g| g.einheit.as_str()),
        bereich: ziel_info.and_then(|g| g.bereich),
    };
    let preis = |name: &GroesseName, einfluss| {
        satz(Aussage::Wirkung {
            bekannt: Satzgroesse {
                name,
                einheit: "",
                bereich: None,
            },
            gesucht: ziel,
            einfluss,
        })
    };
    match b {
        Bindend::Nachweis {
            block,
            lastfall,
            preis: p,
        } => format!(
            "{block} bindet{}: {}",
            im_lastfall(a, lastfall),
            preis(&GroesseName::neu("Grenze"), *p)
        ),
        Bindend::Rand {
            groesse,
            rand,
            wert,
            preis: p,
        } => {
            let einheit = a
                .verzeichnis
                .groesse(groesse)
                .map_or("", |g| g.einheit.as_str());
            format!(
                "{groesse} liegt am {} Rand {}: {}",
                rand_wort(*rand),
                mit_einheit(*wert, einheit),
                preis(&GroesseName::neu("Rand"), *p)
            )
        }
        Bindend::Fallgrenze {
            block,
            lastfall,
            fall,
            nachbar,
        } => format!(
            "{block} liegt{} am Fallwechsel von {fall} zu {nachbar}; jenseits wird {} nicht besser",
            im_lastfall(a, lastfall),
            a.ziel
        ),
        Bindend::Loesbarkeit { lastfall, grenze } => match grenze {
            Loesbarkeitsgrenze::Bereich { groesse, rand } => format!(
                "Weiter geht es nicht, weil {groesse}{} den {} Rand seines Bereichs erreicht",
                im_lastfall(a, lastfall),
                rand_wort(*rand)
            ),
            Loesbarkeitsgrenze::Fehler(f) => {
                format!("Weiter geht es nicht{}: {f}", im_lastfall(a, lastfall))
            }
        },
    }
}

/// Zeilen der Tabelle der freien Größen: vorher, nachher, Änderung, Rand.
fn freie_zeilen(a: &BestesAntwort, v: &Vorschlag) -> AnyView {
    v.frei
        .iter()
        .map(|f| {
            let einheit = a
                .verzeichnis
                .groesse(&f.groesse)
                .map_or_else(String::new, |g| g.einheit.clone());
            let aenderung = if f.vorher == 0.0 {
                zahl(f.nachher - f.vorher)
            } else {
                let p = (f.nachher / f.vorher - 1.0) * 100.0;
                format!("{}{} %", if p < 0.0 { "−" } else { "+" }, kurz(p.abs()))
            };
            let rand = f
                .am_rand
                .map(|r| format!("am {} Rand", rand_wort(r)))
                .unwrap_or_default();
            view! {
                <tr class:am-rand=f.am_rand.is_some()>
                    <td class="name">{f.groesse.to_string()}</td>
                    <td>{einheit}</td>
                    <td class="zahl">{zahl(f.vorher)}</td>
                    <td class="zahl">{zahl(f.nachher)}</td>
                    <td class="zahl">{aenderung}</td>
                    <td class="rand">{rand}</td>
                </tr>
            }
        })
        .collect_view()
        .into_any()
}

/// Bindende Dinge, verletzte Nachweise und die übrigen Nachweise am Vorschlag.
fn listen(a: &BestesAntwort, v: &Vorschlag) -> AnyView {
    let (bindend, verletzt) = match &a.ergebnis {
        BestesErgebnis::Gefunden { bindend, .. } => (bindend.clone(), Vec::new()),
        BestesErgebnis::NichtErfuellbar { verletzt, .. } => (Vec::new(), verletzt.clone()),
        BestesErgebnis::Schrittgrenze { .. } | BestesErgebnis::Abgebrochen { .. } => {
            (Vec::new(), Vec::new())
        }
    };
    let bindende_bloecke: Vec<&Blockkennung> = bindend
        .iter()
        .filter_map(|b| match b {
            Bindend::Nachweis { block, .. } => Some(block),
            _ => None,
        })
        .chain(verletzt.iter().map(|x| &x.block))
        .collect();
    let bindend_liste = (!bindend.is_empty()).then(|| {
        let saetze = bindend
            .iter()
            .map(|b| view! { <li>{bindend_satz(a, b)}</li> })
            .collect_view();
        view! { <h4>"Was das Ergebnis festhält"</h4> <ul class="bindend">{saetze}</ul> }
    });
    let verletzt_liste = (!verletzt.is_empty()).then(|| {
        let saetze = verletzt
            .iter()
            .map(|x| {
                view! {
                    <li>{format!("{} verletzt{}: {}", x.block, im_lastfall(a, &x.lastfall), nachweiswert(x.wert))}</li>
                }
            })
            .collect_view();
        view! { <h4>"Verletzte Nachweise"</h4> <ul class="verletzt">{saetze}</ul> }
    });
    let weitere: Vec<_> = v
        .nachweise
        .iter()
        .filter(|n| !bindende_bloecke.contains(&&n.block))
        .collect();
    let weitere_liste = (!weitere.is_empty()).then(|| {
        let saetze = weitere
            .iter()
            .map(|n| {
                view! {
                    <li>{format!("{}{}: {}", n.block, im_lastfall(a, &n.lastfall), nachweiswert(n.wert))}</li>
                }
            })
            .collect_view();
        let titel = if a.lastfaelle.len() > 1 {
            "Weitere Nachweise am Vorschlag (je Nachweis der maßgebende Lastfall)"
        } else {
            "Weitere Nachweise am Vorschlag"
        };
        view! { <h4>{titel}</h4> <ul class="weitere">{saetze}</ul> }
    });
    view! { {bindend_liste} {verletzt_liste} {weitere_liste} }.into_any()
}

/// Der Vorschlag: Kopf, Tabelle der freien Größen, bindende Dinge, weitere Nachweise und die
/// Knöpfe „als Arbeitspunkt übernehmen“ und „verwerfen“.
fn vorschlag_ansicht(a: &BestesAntwort, stand: BestesStand) -> AnyView {
    let v = a.ergebnis.vorschlag();
    let (zustand, hinweis, klasse) = match &a.ergebnis {
        BestesErgebnis::Gefunden { .. } => (None, None, "vorschlag"),
        BestesErgebnis::NichtErfuellbar { .. } => (
            Some("Kein zulässiger Entwurf gefunden".to_owned()),
            Some("Gezeigt ist der Ort kleinster Verletzung.".to_owned()),
            "vorschlag unzulaessig",
        ),
        BestesErgebnis::Schrittgrenze { .. } => (
            Some("Nicht zu Ende gerechnet".to_owned()),
            Some(format!(
                "Nach {} Schritten ist die Höchstzahl erreicht; gezeigt ist der beste Stand bisher.",
                v.schritte
            )),
            "vorschlag offen",
        ),
        BestesErgebnis::Abgebrochen { sekunden, .. } => (
            Some("Nicht zu Ende gerechnet".to_owned()),
            Some(format!(
                "Nach {} s abgebrochen, nach {} Schritten; gezeigt ist der beste Stand bisher.",
                kurz(*sekunden),
                v.schritte
            )),
            "vorschlag offen",
        ),
    };
    let zeilen = freie_zeilen(a, v);
    let listen = listen(a, v);
    let werte: Vec<(GroesseName, f64)> = v
        .frei
        .iter()
        .map(|f| (f.groesse.clone(), f.nachher))
        .collect();
    let navigate = use_navigate();
    let abfrage = use_query_map();
    let verwerfen = move |_| {
        let ziel = abfrage.with_untracked(|q| {
            let mut q = q.clone();
            q.remove(SUCHE_SCHLUESSEL);
            q.to_query_string()
        });
        navigate(
            &ziel,
            NavigateOptions {
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    };
    let ohne_verbesserung = keine_verbesserung(v);
    view! {
        <div class=klasse>
            {zustand.map(|z| view! { <p class="zustand">{z}</p> })}
            {(!v.start_verletzt.is_empty() && v.zulaessig).then(|| view! {
                <p class="start-unzulaessig">{start_satz(a, v)}</p>
            })}
            <p class="kopf">{kopf(a, v)}</p>
            {hinweis.map(|h| view! { <p class="rest">{h}</p> })}
            <table class="frei">
                <thead>
                    <tr><th>"freie Größe"</th><th>"Einheit"</th><th>"vorher"</th><th>"nachher"</th><th>"Änderung"</th><th></th></tr>
                </thead>
                <tbody>{zeilen}</tbody>
            </table>
            {listen}
            <p class="knoepfe">
                {(!ohne_verbesserung).then(|| view! {
                    <button type="button" class="uebernehmen" on:click=move |_| stand.uebernehmen.set(Some(werte.clone()))>
                        "als Arbeitspunkt übernehmen"
                    </button>
                })}
                <button type="button" class="verwerfen" on:click=verwerfen>"verwerfen"</button>
            </p>
            <p class="rest">"Die Antwort darunter zeigt weiter den Arbeitspunkt."</p>
        </div>
    }
    .into_any()
}
