//! Frageart „Bestes“: Ziel, optimierte Größen und Lastfälle in der Frage, das Ergebnis als
//! Vorschlag über der gewöhnlichen Antwort. Nichts ändert sich, bis man den Vorschlag
//! übernimmt.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Bereich, BestesAnfrage, BestesAntwort, BestesErgebnis, BestesFehler, Bindend, Blockkennung,
    Frage, GroesseInfo, GroesseName, Guete, Lastfall, Loesbarkeitsgrenze, Nachweiswert, Optimiert,
    Rand, Randherkunft, SUCHE_SCHLUESSEL, Suchvorgabe, Vorschlag, Zielrichtung,
};

use crate::api;
use crate::format::{Aussage, Satzgroesse, faktor, kurz, satz, zahl};
use crate::teile::{Meldung, MeldungArt, bereich_text, mit_einheit};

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
    /// Werte der optimierten Größen, die die Frage übernehmen soll.
    pub(crate) uebernehmen: RwSignal<Option<Vec<(GroesseName, f64)>>>,
    /// Optimierte Größen, solange ein Vorschlag steht (Blockbild).
    pub(crate) variiert: Memo<Vec<GroesseName>>,
    /// Bindende Nachweise des Vorschlags (Blockbild).
    pub(crate) bindend: Memo<Vec<Blockkennung>>,
    /// Zahl der Suchen unterwegs (nur im Browser gezählt; der Knopf zeigt es).
    pub(crate) sucht: RwSignal<u32>,
}

impl BestesStand {
    /// Legt den Stand an: Die Suche läuft nur mit `suche=1` und einem Ziel in der Adresse.
    pub(crate) fn neu(frage: Memo<Frage>, abfrage: Memo<ParamsMap>) -> Self {
        let vorgabe = Memo::new(move |_| {
            abfrage.with(|q| Suchvorgabe::aus_abfrage(q.into_iter().map(|(k, v)| (k.as_ref(), v))))
        });
        let suche = Memo::new(move |_| abfrage.with(|q| q.get_str(SUCHE_SCHLUESSEL).is_some()));
        let unterwegs = RwSignal::new(0_u32);
        let ergebnis = Resource::new(
            move || (frage.get(), vorgabe.get(), suche.get()),
            move |(f, v, suche)| async move {
                let (Some((ziel, richtung)), true) = (v.ziel, suche) else {
                    return None;
                };
                // Nur im Browser: beim Rendern auf dem Server sähe das Hydrieren sonst
                // einen anderen Knopf.
                let im_browser = cfg!(feature = "hydrate");
                if im_browser {
                    unterwegs.update(|n| *n += 1);
                }
                let a = api::bestes_suchen(BestesAnfrage {
                    frage: f,
                    ziel,
                    richtung,
                    optimiert: v.optimiert,
                    lastfaelle: v.lastfaelle,
                })
                .await;
                if im_browser {
                    unterwegs.update(|n| *n = n.saturating_sub(1));
                }
                Some(a)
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
            sucht: unterwegs,
        }
    }
}

/// Die Größe, die ein Fehler des Baus betrifft, damit ihre Zeile ihn zeigt.
pub(crate) fn betroffene_groesse(f: &BestesFehler) -> Option<&GroesseName> {
    match f {
        BestesFehler::FreieNichtBekannt { groesse }
        | BestesFehler::FreieOhneBereich { groesse }
        | BestesFehler::SuchbereichUngueltig { groesse, .. }
        | BestesFehler::SuchbereichNichtPositiv { groesse, .. }
        | BestesFehler::SuchbereichAusserhalbModell { groesse, .. }
        | BestesFehler::SuchbereichDoppelt { groesse }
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
        anschluss: false,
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

/// Eine optimierte Größe der Frage mit ihrem Suchbereich, wie eingegeben. Die Felder zählen
/// ihre Verweise, damit Tippen nicht die Liste neu baut.
#[derive(Debug, Clone)]
pub(crate) struct OptZeile {
    /// Die Größe.
    pub(crate) groesse: GroesseName,
    /// Feld „von“.
    pub(crate) von: ArcRwSignal<String>,
    /// Feld „bis“.
    pub(crate) bis: ArcRwSignal<String>,
}

impl OptZeile {
    /// Aus der Vorgabe der Adresse; ohne Suchbereich vorbelegt mit dem Bereich im Modell.
    pub(crate) fn neu(o: &Optimiert, modell: Option<Bereich>) -> Self {
        let (von, bis) = match o.suchbereich.or(modell) {
            Some(b) => (format!("{}", b.unten), format!("{}", b.oben)),
            None => (String::new(), String::new()),
        };
        Self {
            groesse: o.groesse.clone(),
            von: ArcRwSignal::new(von),
            bis: ArcRwSignal::new(bis),
        }
    }

    /// Setzt beide Felder.
    pub(crate) fn setze(&self, b: Bereich) {
        self.von.set(feldzahl(b.unten));
        self.bis.set(feldzahl(b.oben));
    }

    /// Der eingegebene Suchbereich, wenn beide Felder Zahlen sind (verfolgt).
    pub(crate) fn bereich(&self) -> Option<Bereich> {
        self.von.with(|v| self.bis.with(|b| lies_bereich(v, b)))
    }

    /// Für die Adresse: Ein Suchbereich gleich dem Bereich im Modell und einer, der nicht
    /// gelesen werden kann, fallen weg (`variiert=h` wie früher).
    pub(crate) fn optimiert(&self, modell: Option<Bereich>) -> Optimiert {
        let gelesen = lies_bereich(&self.von.get_untracked(), &self.bis.get_untracked());
        Optimiert {
            groesse: self.groesse.clone(),
            suchbereich: gelesen.filter(|b| Some(*b) != modell),
        }
    }
}

/// Beide Felder als Zahlen; `None`, wenn eins leer oder keine Zahl ist.
fn lies_bereich(von: &str, bis: &str) -> Option<Bereich> {
    let lies = |t: &str| {
        t.trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
    };
    Some(Bereich {
        unten: lies(von)?,
        oben: lies(bis)?,
    })
}

/// Was an einem Suchbereich fehlt, bevor gesucht werden kann.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mangel {
    /// Ein Feld ist leer.
    Fehlt,
    /// Ein Feld ist keine Zahl.
    KeineZahl,
    /// „von“ ist nicht kleiner als „bis“.
    Verkehrt,
    /// Eine positive Größe mit „von“ bei null oder darunter.
    NichtPositiv,
    /// Ganz außerhalb des Bereichs im Modell.
    AusserhalbModell(Bereich),
}

/// Prüft einen Suchbereich an der Zeile. `Ok(Some(b))`: Ein Teil liegt außerhalb des
/// Modellbereichs `b`; die Suche bleibt im Schnitt.
pub(crate) fn pruefe_suchbereich(
    von: &str,
    bis: &str,
    info: &GroesseInfo,
) -> Result<Option<Bereich>, Mangel> {
    if von.trim().is_empty() || bis.trim().is_empty() {
        return Err(Mangel::Fehlt);
    }
    let s = lies_bereich(von, bis).ok_or(Mangel::KeineZahl)?;
    if s.unten >= s.oben {
        return Err(Mangel::Verkehrt);
    }
    if info.wertart == protokoll::Wertart::Positiv && s.unten <= 0.0 {
        return Err(Mangel::NichtPositiv);
    }
    let Some(m) = info.bereich else {
        return Ok(None);
    };
    if s.unten.max(m.unten) >= s.oben.min(m.oben) {
        return Err(Mangel::AusserhalbModell(m));
    }
    Ok((s.unten < m.unten || s.oben > m.oben).then_some(m))
}

impl Mangel {
    /// Satz an der Zeile: was zu tun ist.
    pub(crate) fn satz(self, name: &GroesseName) -> String {
        match self {
            Self::Fehlt => format!("Suchbereich für {name} angeben"),
            Self::KeineZahl => {
                format!("Suchbereich für {name}: „von“ und „bis“ als Zahlen angeben")
            }
            Self::Verkehrt => format!("Suchbereich für {name}: „von“ muss kleiner als „bis“ sein"),
            Self::NichtPositiv => {
                format!("Suchbereich für {name}: {name} ist positiv, „von“ muss größer als 0 sein")
            }
            Self::AusserhalbModell(m) => format!(
                "Suchbereich für {name} liegt ganz außerhalb des Modellbereichs {}; dort gilt das \
                 Modell nicht",
                bereich_text(Some(m))
            ),
        }
    }
}

/// Vorschlag für einen Suchbereich um den Wert am Arbeitspunkt: Hälfte bis Doppeltes bei
/// positiven Größen, Wert ± Betrag bei Größen mit Vorzeichen; kein Vorschlag bei 0.
pub(crate) fn bereich_vorschlag(wert: f64, wertart: protokoll::Wertart) -> Option<Bereich> {
    if !wert.is_finite() || wert == 0.0 {
        return None;
    }
    match wertart {
        protokoll::Wertart::Positiv => (wert > 0.0).then(|| Bereich {
            unten: wert / 2.0,
            oben: wert * 2.0,
        }),
        protokoll::Wertart::MitVorzeichen => Some(Bereich {
            unten: wert - wert.abs(),
            oben: wert + wert.abs(),
        }),
    }
}

/// Zahl für ein Eingabefeld: vier geltende Stellen, mit Punkt, ohne Nullen am Ende.
fn feldzahl(x: f64) -> String {
    let text = format!("{x:.3e}");
    text.parse::<f64>().map_or(text, |g| format!("{g}"))
}

/// Name einer Größe mit ihrer Beschreibung daneben (gedämpft, kürzbar); ohne Platz steht sie
/// im Titel. Gekürzt wird nur die Beschreibung, nie der Name.
pub(crate) fn name_mit_beschreibung(name: &GroesseName, beschreibung: &str) -> AnyView {
    let titel = (!beschreibung.is_empty()).then(|| format!("{name}: {beschreibung}"));
    let text = (!beschreibung.is_empty()).then(|| {
        view! { " " <span class="beschreibung">{beschreibung.to_owned()}</span> }
    });
    view! { <span class="groesse-name" title=titel><code>{name.to_string()}</code>{text}</span> }
        .into_any()
}

/// Handlungen, die ein Fehler der Optimierung an einer Größe anbietet.
#[derive(Clone, Copy)]
pub(crate) struct Handlungen {
    /// Suchbereich aus dem Wert am Arbeitspunkt vorschlagen; `None` ohne Wert.
    pub(crate) vorschlagen: Signal<Option<Bereich>>,
    /// Suchbereich setzen.
    pub(crate) setzen: Callback<Bereich>,
    /// Die Größe aus der Optimierung nehmen.
    pub(crate) entfernen: Callback<()>,
    /// Die Größe als gesucht setzen.
    pub(crate) gesucht: Callback<()>,
}

/// Feld „Optimierung“ einer bekannten Größe, solange ein Ziel steht: Haken „optimieren“,
/// darunter Suchbereich „von“ und „bis“, der Bereich des Modells gedämpft daneben und, was
/// fehlt, als Satz mit Knopf.
pub(crate) fn optimieren_zelle(
    info: &GroesseInfo,
    wert: ArcRwSignal<String>,
    variiert: RwSignal<Vec<OptZeile>>,
    ziel: RwSignal<Option<(GroesseName, Zielrichtung)>>,
) -> impl Fn() -> Option<AnyView> + Clone + Send + Sync + use<> {
    let info = info.clone();
    move || {
        // Ohne Ziel nur, wenn die Größe schon optimiert werden soll (etwa aus der Karte im
        // Bild): dann steht der Haken mit dem Suchbereich, das Ziel folgt.
        if ziel.with(Option::is_none)
            && variiert.with(|v| !v.iter().any(|o| o.groesse == info.name))
        {
            return None;
        }
        let name = info.name.clone();
        if !matches!(info.menge, protokoll::Wertemenge::Stetig) {
            return Some(
                view! {
                    <span class="optimieren-hinweis">"diskrete Größen optimiert die Suche noch nicht"</span>
                }
                .into_any(),
            );
        }
        let waehlbar = info.art == protokoll::Art::Waehlbar;
        let titel = (!waehlbar).then(|| {
            format!(
                "{name} ist nicht als wählbar beschrieben; die Suche verändert sie trotzdem, \
                 wenn der Haken sitzt."
            )
        });
        let (lesen, schreiben) = (name.clone(), name.clone());
        let modell = info.bereich;
        let haken = view! {
            <label class="optimieren-haken" class:nicht-waehlbar=!waehlbar title=titel>
                <input
                    type="checkbox"
                    aria-label=format!("{name} optimieren")
                    prop:checked=move || variiert.with(|v| v.iter().any(|o| o.groesse == lesen))
                    on:change:target=move |ev| {
                        let an = ev.target().checked();
                        variiert.update(|v| {
                            v.retain(|o| o.groesse != schreiben);
                            if an {
                                v.push(OptZeile::neu(&Optimiert::ohne_bereich(schreiben.clone()), modell));
                            }
                        });
                    }
                />
                " optimieren"
            </label>
        };
        let felder = {
            let info = info.clone();
            let wert = wert.clone();
            move || {
                let zeile =
                    variiert.with(|v| v.iter().find(|o| o.groesse == info.name).cloned())?;
                Some(suchbereich_felder(&info, &zeile, &wert))
            }
        };
        Some(view! { {haken} {felder} }.into_any())
    }
}

/// Felder „von“ und „bis“ einer optimierten Größe mit Modellbereich, Satz und Knopf.
fn suchbereich_felder(info: &GroesseInfo, zeile: &OptZeile, wert: &ArcRwSignal<String>) -> AnyView {
    let name = info.name.clone();
    let (von, bis) = (zeile.von.clone(), zeile.bis.clone());
    let modell = info.bereich.map_or_else(
        || "Modell: ohne Bereich".to_owned(),
        |b| format!("Modell: {}", bereich_text(Some(b))),
    );
    let pruefung = {
        let (von, bis, info) = (von.clone(), bis.clone(), info.clone());
        Memo::new(move |_| von.with(|v| bis.with(|b| pruefe_suchbereich(v, b, &info))))
    };
    let wertart = info.wertart;
    let vorschlag = {
        let wert = wert.clone();
        Memo::new(move |_| {
            wert.with(|t| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok())
                .and_then(|x| bereich_vorschlag(x, wertart))
        })
    };
    let setze = {
        let (von, bis) = (von.clone(), bis.clone());
        move |b: Bereich| {
            von.set(feldzahl(b.unten));
            bis.set(feldzahl(b.oben));
        }
    };
    let ohne_wert = {
        let wert = wert.clone();
        move || wert.with(|t| t.trim().is_empty())
    };
    let (v_lesen, v_schreiben) = (von.clone(), von);
    let (b_lesen, b_schreiben) = (bis.clone(), bis);
    let fehlt = move || pruefung.with(Result::is_err);
    let n_satz = name.clone();
    view! {
        <span class="suchbereich" class:fehlt=fehlt>
            <label>
                " von "
                <input
                    class="suchbereich-von"
                    aria-label=format!("Suchbereich von {name}, von")
                    size="7"
                    prop:value=move || v_lesen.get()
                    on:input:target=move |ev| v_schreiben.set(ev.target().value())
                />
            </label>
            <label>
                " bis "
                <input
                    class="suchbereich-bis"
                    aria-label=format!("Suchbereich von {name}, bis")
                    size="7"
                    prop:value=move || b_lesen.get()
                    on:input:target=move |ev| b_schreiben.set(ev.target().value())
                />
            </label>
            " " <span class="modellbereich">{modell}</span>
        </span>
        {move || {
            let satz = match pruefung.get() {
                Ok(None) => None,
                Ok(Some(m)) => Some((
                    format!(
                        "Ein Teil des Suchbereichs liegt außerhalb des Modellbereichs {}; die Suche \
                         bleibt im Modellbereich.",
                        bereich_text(Some(m))
                    ),
                    false,
                )),
                Err(m) => Some((m.satz(&n_satz), true)),
            }?;
            let knopf = (satz.1 && pruefung.get() == Err(Mangel::Fehlt)).then(|| match vorschlag.get() {
                Some(b) => {
                    let setze = setze.clone();
                    let titel = format!("{} … {}", crate::format::kurz(b.unten), crate::format::kurz(b.oben));
                    view! {
                        " "
                        <button type="button" class="bereich-vorschlag" title=titel on:click=move |_| setze(b)>
                            "Vorschlag"
                        </button>
                    }
                    .into_any()
                }
                None => view! {
                    <span class="rest">" Ohne Wert am Arbeitspunkt gibt es keinen Vorschlag: „von“ und „bis“ eintippen."</span>
                }
                .into_any(),
            });
            Some(view! {
                <p class="suchbereich-satz" class:fehler-satz=satz.1>{satz.0} {knopf}</p>
            })
        }}
        {move || ohne_wert().then(|| view! { <p class="rest">"Ohne Wert: Start aus dem Raster."</p> })}
    }
    .into_any()
}

/// Warum Suche und Lastfälle nicht mit einer Frage über einen Bereich gehen.
const BEREICH_SPERRE: &str = "Die Frage läuft über einen Bereich; die Suche nach dem Besten und Lastfälle brauchen einen festen Wert jeder bekannten Größe. Erst die Rolle „über Bereich“ zurück auf „bekannt“ stellen.";

/// Was vor dem Suchen fehlt, als Teile des Satzes „Es fehlt: …“.
fn was_fehlt(
    ziel: RwSignal<Option<(GroesseName, Zielrichtung)>>,
    bekannte: Signal<Vec<GroesseInfo>>,
    variiert: RwSignal<Vec<OptZeile>>,
) -> Memo<Vec<String>> {
    Memo::new(move |_| {
        let mut fehlt = Vec::new();
        if ziel.with(Option::is_none) {
            fehlt.push("Ziel".to_owned());
            return fehlt;
        }
        let bekannte = bekannte.get();
        let mut optimiert = 0;
        variiert.with(|v| {
            for o in v {
                let Some(info) = bekannte.iter().find(|i| i.name == o.groesse) else {
                    continue;
                };
                optimiert += 1;
                let geprueft = o
                    .von
                    .with(|von| o.bis.with(|bis| pruefe_suchbereich(von, bis, info)));
                match geprueft {
                    Ok(_) => {}
                    Err(Mangel::Fehlt) => fehlt.push(format!("Suchbereich für {}", o.groesse)),
                    Err(_) => fehlt.push(format!("gültiger Suchbereich für {}", o.groesse)),
                }
            }
        });
        if optimiert == 0 {
            fehlt.insert(
                0,
                "mindestens eine optimierte Größe (Haken „optimieren“ an einer bekannten Größe)"
                    .to_owned(),
            );
        }
        fehlt
    })
}

/// Zeile „Ziel: …“ mit Richtung; ohne Ziel ein Satz, was es bewirkt.
#[component]
fn ZielZeile(
    ziel: RwSignal<Option<(GroesseName, Zielrichtung)>>,
    gesuchte: Signal<Vec<GroesseInfo>>,
    fehler: Memo<Option<BestesFehler>>,
) -> impl IntoView {
    let ziel_name =
        move || ziel.with(|z| z.as_ref().map(|(g, _)| g.to_string()).unwrap_or_default());
    let richtung = move || ziel.with(|z| z.as_ref().map_or(Zielrichtung::Kleinstes, |(_, r)| *r));
    let optionen = move || {
        let gewaehlt = ziel_name();
        let mut infos: Vec<(GroesseName, String)> = gesuchte
            .get()
            .into_iter()
            .map(|i| (i.name, i.beschreibung))
            .collect();
        // Ein Ziel, das nicht (mehr) gesucht ist, bleibt wählbar; der Fehler sagt es.
        if !gewaehlt.is_empty() && !infos.iter().any(|(g, _)| g.als_str() == gewaehlt) {
            infos.push((GroesseName::neu(&gewaehlt), String::new()));
        }
        infos
            .into_iter()
            .map(|(g, b)| {
                let t = g.to_string();
                let ist = t == gewaehlt;
                let text = if b.is_empty() {
                    t.clone()
                } else {
                    format!("{t} ({b})")
                };
                view! { <option value=t.clone() selected=ist>{text}</option> }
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
    let satz_fehler = view! {
        <FehlerSatz passt=|f: &BestesFehler| {
            !matches!(f, BestesFehler::Frage(_)) && betroffene_groesse(f).is_none()
        }/>
    };
    view! {
        <div class="ziel" class:fehler=move || fehler.with(|f| f.as_ref().is_some_and(|f| {
            matches!(f, BestesFehler::ZielNichtGesucht { .. } | BestesFehler::ZielOhneFreie { .. } | BestesFehler::KeineFreieGroesse)
        }))>
            <label>
                "Ziel: "
                <select
                    aria-label="Ziel"
                    prop:value=ziel_name
                    on:change:target=move |ev| setze_ziel(ev.target().value())
                >
                    <option value="" selected=move || ziel.with(Option::is_none)>"keins"</option>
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
                }
            })}
            {move || ziel.with(Option::is_none).then(|| view! {
                <span class="rest">" Mit einem Ziel sucht die Optimierung die besten Werte der Größen, die du optimierst."</span>
            })}
            {satz_fehler}
        </div>
    }
}

/// Abschnitt „Optimierung“ in der Frage: Ziel, optimierte Größen mit Suchbereich, Lastfälle,
/// Knopf „Bestes suchen“ und ein kurzer Hinweis. Ohne Ziel eine Zeile.
#[component]
pub(crate) fn SuchEingabe(
    /// Ziel und Richtung.
    ziel: RwSignal<Option<(GroesseName, Zielrichtung)>>,
    /// Gesuchte Größen der Tabelle, aus denen das Ziel gewählt wird.
    #[prop(into)]
    gesuchte: Signal<Vec<GroesseInfo>>,
    /// Bekannte Größen der Tabelle mit ihren Angaben.
    #[prop(into)]
    bekannte: Signal<Vec<GroesseInfo>>,
    /// Optimierte Größen.
    variiert: RwSignal<Vec<OptZeile>>,
    /// Weitere Lastfälle.
    lastfaelle: RwSignal<Vec<Lastfall>>,
    /// Punkte des Modells mit ihren bekannten, nicht optimierten Werten, als Lastfall
    /// übernehmbar.
    #[prop(into)]
    punkte: Signal<Vec<Lastfall>>,
    /// Startet die Suche.
    suchen: Callback<()>,
    /// Die Frage hat Größen über einem Bereich: Suche und Lastfälle gehen dann nicht.
    #[prop(into)]
    ueber_bereich: Signal<bool>,
) -> impl IntoView {
    let stand = use_context::<BestesStand>();
    let fehler = Memo::new(move |_| stand.and_then(|s| s.fehler.get()));
    let fehlt = was_fehlt(ziel, bekannte, variiert);
    let ziel_zeile = view! { <ZielZeile ziel gesuchte fehler/> };
    let liste = move || {
        (ziel.with(Option::is_some) || variiert.with(|v| !v.is_empty())).then(|| {
            let zeilen = move || {
                let bekannte = bekannte.get();
                variiert
                    .get()
                    .into_iter()
                    .filter_map(|o| {
                        let info = bekannte.iter().find(|i| i.name == o.groesse)?.clone();
                        Some(optimiert_eintrag(&info, &o, variiert))
                    })
                    .collect_view()
            };
            let leer = move || {
                let bekannte = bekannte.get();
                variiert.with(|v| !v.iter().any(|o| bekannte.iter().any(|i| i.name == o.groesse)))
            };
            view! {
                <h4>"Optimierte Größen"</h4>
                <ul class="optimiert">{zeilen}</ul>
                {move || leer().then(|| view! {
                    <p class="rest">"Noch keine: Setze den Haken „optimieren“ an einer bekannten Größe."</p>
                })}
                <h4>"Lastfälle"</h4>
                {move || if ueber_bereich.get() {
                    view! { <p class="rest" data-bestes-gesperrt="">{BEREICH_SPERRE}</p> }.into_any()
                } else {
                    view! { <LastfallWahl lastfaelle punkte fehler/> }.into_any()
                }}
            }
        })
    };
    let laeuft = move || stand.is_some_and(|s| s.sucht.get() > 0);
    let knopf = move || {
        ziel.with(Option::is_some).then(|| {
            view! {
                <p class="suchen">
                    <button
                        type="button"
                        class="bestes-suchen"
                        class:laeuft=laeuft
                        prop:disabled=move || laeuft() || ueber_bereich.get() || fehlt.with(|f| !f.is_empty())
                        on:click=move |_| suchen.run(())
                    >
                        <span class:verborgen=laeuft>"Bestes suchen"</span>
                        <span class="suche-laeuft" class:verborgen=move || !laeuft()>"Suche läuft …"</span>
                    </button>
                    {move || ueber_bereich.get().then(|| view! {
                        <span class="es-fehlt" data-bestes-gesperrt="">{format!(" {BEREICH_SPERRE}")}</span>
                    })}
                    {move || fehlt.with(|f| (!ueber_bereich.get() && !f.is_empty()).then(|| view! {
                        <span class="es-fehlt">{format!(" Es fehlt: {}", f.join(", "))}</span>
                    }))}
                </p>
                <details class="optimierung-hinweis">
                    <summary>"Was die Optimierung tut"</summary>
                    <p>"Ziel: die gesuchte Größe, die möglichst klein oder groß werden soll."</p>
                    <p>"Optimierte Größen: bekannte Größen, die die Suche innerhalb ihres Suchbereichs verändern darf; alle anderen bleiben, wie sie sind. Die Suche startet von einem Raster im Suchbereich und, wenn er Werte hat, vom Arbeitspunkt."</p>
                    <p>"Nachweise: Jeder gewählte Nachweis muss am Ergebnis in jedem Lastfall gelten. Das Ergebnis ist ein Vorschlag; nichts ändert sich, bis du ihn übernimmst."</p>
                </details>
            }
        })
    };
    view! {
        <section class="optimierung">
            <h3>"Optimierung"</h3>
            {ziel_zeile}
            {liste}
            {knopf}
        </section>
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
            <p class="rest">"Der Arbeitspunkt ist der erste Lastfall; jeder weitere ändert bekannte, nicht optimierte Größen. Die Nachweise gelten in allen."</p>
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

/// Eintrag der Liste optimierter Größen: Name mit Beschreibung, Suchbereich oder was fehlt,
/// „entfernen“.
fn optimiert_eintrag(
    info: &GroesseInfo,
    o: &OptZeile,
    variiert: RwSignal<Vec<OptZeile>>,
) -> AnyView {
    let name = o.groesse.clone();
    let (von, bis) = (o.von.clone(), o.bis.clone());
    let info_p = info.clone();
    let einheit = info.einheit.clone();
    let stand = move || {
        let n = info_p.name.clone();
        von.with(|v| {
            bis.with(|b| match pruefe_suchbereich(v, b, &info_p) {
                Ok(_) => (
                    format!("{} … {} {}", v.trim(), b.trim(), einheit)
                        .trim_end()
                        .to_owned(),
                    false,
                ),
                Err(m) => (m.satz(&n), true),
            })
        })
    };
    let weg = name.clone();
    view! {
        <li>
            {name_mit_beschreibung(&name, &info.beschreibung)}
            ": "
            {move || {
                let (text, fehlt) = stand();
                view! { <span class:fehler-satz=fehlt>{text}</span> }
            }}
            " "
            <button type="button" class="entfernen" on:click=move |_| variiert.update(|v| v.retain(|o| o.groesse != weg))>
                "entfernen"
            </button>
        </li>
    }
    .into_any()
}

/// Satz eines Fehlers des Baus, wenn er diese Größe betrifft, mit den Knöpfen, die ihn
/// beheben.
pub(crate) fn fehler_an_groesse(name: GroesseName, handlungen: Handlungen) -> impl IntoView {
    view! {
        <FehlerSatz
            passt=move |f: &BestesFehler| betroffene_groesse(f) == Some(&name)
            handlungen=handlungen
        />
    }
}

/// Knöpfe zu einem Fehler an einer Größe: Suchbereich vorschlagen, aus der Optimierung
/// nehmen, als gesucht setzen.
fn fehler_knoepfe(f: &BestesFehler, h: Handlungen) -> AnyView {
    let vorschlagen = || {
        h.vorschlagen.get_untracked().map(|b| {
            let titel = format!("{} … {}", kurz(b.unten), kurz(b.oben));
            view! {
                " "
                <button type="button" class="bereich-vorschlag" title=titel on:click=move |_| h.setzen.run(b)>
                    "Suchbereich vorschlagen"
                </button>
            }
        })
    };
    let nehmen = || {
        view! {
            " "
            <button type="button" class="aus-optimierung" on:click=move |_| h.entfernen.run(())>
                "aus der Optimierung nehmen"
            </button>
        }
    };
    match f {
        BestesFehler::FreieOhneBereich { .. }
        | BestesFehler::SuchbereichUngueltig { .. }
        | BestesFehler::SuchbereichNichtPositiv { .. } => {
            view! { {vorschlagen()} {nehmen()} }.into_any()
        }
        BestesFehler::SuchbereichAusserhalbModell { .. }
        | BestesFehler::SuchbereichDoppelt { .. }
        | BestesFehler::FreieNichtBekannt { .. }
        | BestesFehler::FreieDiskret { .. } => nehmen().into_any(),
        BestesFehler::ZielNichtGesucht { .. } => view! {
            " "
            <button type="button" class="als-gesucht" on:click=move |_| h.gesucht.run(())>
                "Ziel als gesucht setzen"
            </button>
        }
        .into_any(),
        _ => ().into_any(),
    }
}

/// Satz des Fehlers des Baus, wenn `passt` ihn hier haben will, mit Knöpfen, wenn
/// `handlungen` sie anbietet. Wartet auf das Ergebnis der Suche in eigener Grenze, damit die
/// Frage darum nicht neu entsteht und das Hydrieren dieselbe Gestalt findet.
#[component]
fn FehlerSatz(
    passt: impl Fn(&BestesFehler) -> bool + Clone + Send + Sync + 'static,
    #[prop(optional)] handlungen: Option<Handlungen>,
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
                    f.filter(|f| passt(f)).map(|f| {
                        let knoepfe = handlungen.map(|h| fehler_knoepfe(&f, h));
                        view! { <p class="fehler-satz">{f.to_string()} {knoepfe}</p> }
                    })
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
                    None => view! {
                        <p class="bestes-leer">
                            "Bestes sucht die Werte der Größen, die du optimierst, bei denen ein Ziel am kleinsten oder größten wird und alle Nachweise halten. "
                            <button type="button" data-ziel-festlegen="" on:click=move |_| crate::arbeit::zeige_optimierung()>"Ziel festlegen"</button>
                        </p>
                    }
                    .into_any(),
                    Some(Ok(Err(_))) => ().into_any(),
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
        Nachweiswert::Auslastung(x) => format!("Auslastung {}", crate::format::prozent(x)),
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

/// Name einer Größe der Antwort mit ihrer Beschreibung in Klammern, etwa „eps (Dehnung)“.
fn benannt(a: &BestesAntwort, name: &GroesseName) -> String {
    match a.verzeichnis.groesse(name) {
        Some(g) if !g.beschreibung.is_empty() => format!("{name} ({})", g.beschreibung),
        _ => name.to_string(),
    }
}

/// Einheit einer Größe der Antwort.
fn einheit_von<'a>(a: &'a BestesAntwort, name: &GroesseName) -> &'a str {
    a.verzeichnis
        .groesse(name)
        .map_or("", |g| g.einheit.as_str())
}

/// Aufzählung „a, b und c“.
fn aufzaehlung(namen: &[String]) -> String {
    match namen.split_last() {
        None => String::new(),
        Some((letzter, [])) => letzter.clone(),
        Some((letzter, davor)) => format!("{} und {letzter}", davor.join(", ")),
    }
}

/// Änderung in Prozent, „unverändert“ unter einem halben Promille; ohne Bezug leer.
fn aenderung(vorher: f64, nachher: f64) -> String {
    if vorher == 0.0 {
        return if nachher == 0.0 {
            "unverändert".to_owned()
        } else {
            zahl(nachher - vorher)
        };
    }
    let p = (nachher / vorher - 1.0) * 100.0;
    if p.abs() < 0.05 {
        "unverändert".to_owned()
    } else {
        format!("{}{} %", if p < 0.0 { "−" } else { "+" }, kurz(p.abs()))
    }
}

/// Kopf des Vorschlags: Ziel vorher und nachher mit Änderung, Güte und Lösungen.
fn kopf(a: &BestesAntwort, v: &Vorschlag) -> String {
    let einheit = einheit_von(a, &a.ziel);
    if let BestesErgebnis::NichtErfuellbar { .. } = a.ergebnis {
        let vorher = v
            .ziel_vorher
            .map(|x| format!(" (Arbeitspunkt {})", mit_einheit(x, einheit)))
            .unwrap_or_default();
        return format!(
            "Ort kleinster Verletzung: {} {}{vorher}, {}, {} Modellrechnungen",
            benannt(a, &a.ziel),
            mit_einheit(v.ziel_nachher, einheit),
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

/// Kopf eines Vorschlags: Ziel vorher und nachher, die Änderung ohne Wertung; ohne Wert am
/// Arbeitspunkt nur das Ziel am Vorschlag.
fn vorschlag_kopf(a: &BestesAntwort, v: &Vorschlag) -> String {
    let einheit = einheit_von(a, &a.ziel);
    let ziel = benannt(a, &a.ziel);
    // Die Güte steht im Kopf nur, wenn kein Satz zu den Starts sie nennt.
    let loesungen = if starts_satz(a, v).is_some() {
        format!("{} Modellrechnungen", v.loesungen)
    } else {
        format!("{}, {} Modellrechnungen", v.guete, v.loesungen)
    };
    let nachher = mit_einheit(v.ziel_nachher, einheit);
    let Some(vorher) = v.ziel_vorher else {
        return format!("Vorschlag: {ziel} {nachher}, {loesungen}");
    };
    if keine_verbesserung(v) {
        return format!(
            "Keine Verbesserung: {ziel} bleibt bei {}, {loesungen}",
            mit_einheit(vorher, einheit),
        );
    }
    format!(
        "Vorschlag: {ziel} {} → {nachher} ({}), {loesungen}",
        mit_einheit(vorher, einheit),
        aenderung(vorher, v.ziel_nachher),
    )
}

/// Ziel praktisch gleich und Ort nicht verschoben; ohne Wert am Arbeitspunkt nie.
fn keine_verbesserung(v: &Vorschlag) -> bool {
    let gleich = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1e-300);
    v.zulaessig
        && v.ziel_vorher.is_some_and(|z| gleich(z, v.ziel_nachher))
        && v.frei
            .iter()
            .all(|f| f.vorher.is_some_and(|x| gleich(x, f.nachher)))
}

/// Sätze zu den Starts: ob alle beim selben Ziel enden, ob die optimierten Größen dort
/// eindeutig sind und, bei mehreren Ergebnissen, wo das nächste liegt.
fn starts_saetze(a: &BestesAntwort, v: &Vorschlag) -> Vec<String> {
    let mut saetze: Vec<String> = starts_satz(a, v).into_iter().collect();
    if !v.start_ausserhalb.is_empty() {
        let namen: Vec<String> = v.start_ausserhalb.iter().map(ToString::to_string).collect();
        saetze.push(format!(
            "Der Arbeitspunkt liegt außerhalb des Suchbereichs von {}; kein Vergleich mit vorher.",
            aufzaehlung(&namen)
        ));
    }
    let bindende: Vec<String> = match &a.ergebnis {
        BestesErgebnis::Gefunden { bindend, .. } => bindend
            .iter()
            .filter_map(|b| match b {
                Bindend::Nachweis { block, .. } => Some(block.to_string()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let rand = matches!(&a.ergebnis, BestesErgebnis::Gefunden { bindend, .. }
        if bindend.iter().any(|b| matches!(b, Bindend::Rand { .. })));
    let mehrdeutig: Vec<String> = v.mehrdeutig.iter().map(ToString::to_string).collect();
    let alle = !v.mehrdeutig.is_empty() && v.mehrdeutig.len() == v.frei.len();
    if alle && !bindende.is_empty() && !rand {
        // Das Ziel hängt am Nachweis, nicht an den optimierten Größen.
        let optimiert: Vec<String> = v.frei.iter().map(|f| f.groesse.to_string()).collect();
        let koennen = if optimiert.len() == 1 {
            "kann"
        } else {
            "können"
        };
        saetze.push(format!(
            "{} ist durch {} begrenzt; {} {koennen} das nicht weiter verbessern.",
            benannt(a, &a.ziel),
            aufzaehlung(&bindende),
            aufzaehlung(&optimiert)
        ));
    }
    if !mehrdeutig.is_empty() {
        let gezeigt = if v.ziel_vorher.is_some() {
            "gezeigt ist der Ort, der dem Arbeitspunkt am nächsten liegt"
        } else {
            "gezeigt ist der Ort des ersten Starts, der dort endete"
        };
        let ist = if mehrdeutig.len() == 1 { "ist" } else { "sind" };
        saetze.push(format!(
            "Die optimierten Größen {ist} dort nicht eindeutig bestimmt ({}); {gezeigt}.",
            aufzaehlung(&mehrdeutig)
        ));
    }
    saetze
}

/// Satz zu den Starts: ob alle beim selben Ziel enden oder wo das nächste Ergebnis liegt;
/// `None` bei einem Start oder ohne zulässiges Ergebnis.
fn starts_satz(a: &BestesAntwort, v: &Vorschlag) -> Option<String> {
    let Guete::BestesVonStarts {
        starts,
        gelaufen,
        zulaessig,
        verschiedene,
    } = v.guete;
    match verschiedene {
        0 => None,
        1 if starts <= 1 => None,
        1 if zulaessig == starts => Some(format!(
            "Bestes von {starts} Starts, alle enden beim selben Ziel."
        )),
        1 => Some(format!(
            "Bestes von {starts} Starts ({gelaufen} lösbar, {zulaessig} zulässig), alle \
             zulässigen enden beim selben Ziel."
        )),
        n => {
            let naechstes = v
                .weitere
                .first()
                .map(|x| {
                    format!(
                        ", das nächste liegt bei {} = {}",
                        a.ziel,
                        mit_einheit(*x, einheit_von(a, &a.ziel))
                    )
                })
                .unwrap_or_default();
            Some(format!(
                "{n} verschiedene Ergebnisse aus {starts} Starts{naechstes}."
            ))
        }
    }
}

/// „am oberen Rand des Suchbereichs“ oder „… des Modellbereichs“.
fn rand_text(r: Rand, herkunft: Randherkunft) -> String {
    let von = match herkunft {
        Randherkunft::Modell => "Modellbereichs",
        Randherkunft::Frage => "Suchbereichs",
    };
    format!("am {} Rand des {von}", rand_wort(r))
}

/// Ein Satz je bindendem Ding.
fn bindend_satz(a: &BestesAntwort, b: &Bindend) -> String {
    let ziel_info = a.verzeichnis.groesse(&a.ziel);
    let ziel = Satzgroesse {
        name: &a.ziel,
        einheit: ziel_info.map_or("", |g| g.einheit.as_str()),
        bereich: ziel_info.and_then(|g| g.bereich),
        beschreibung: ziel_info.map_or("", |g| g.beschreibung.as_str()),
    };
    let preis = |name: &GroesseName, einfluss| {
        satz(Aussage::Wirkung {
            bekannt: Satzgroesse {
                name,
                einheit: "",
                bereich: None,
                beschreibung: a
                    .verzeichnis
                    .groesse(name)
                    .map_or("", |g| g.beschreibung.as_str()),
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
            herkunft,
            wert,
            preis: p,
        } => {
            let woher = match herkunft {
                Randherkunft::Frage => "; der Rand kommt aus dem Suchbereich der Frage",
                Randherkunft::Modell => "; der Rand kommt aus dem Bereich im Modell",
            };
            format!(
                "{} liegt {} {}{woher}: {}",
                benannt(a, groesse),
                rand_text(*rand, *herkunft),
                mit_einheit(*wert, einheit_von(a, groesse)),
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

/// Zeilen der Tabelle der optimierten Größen: Name mit Beschreibung, vorher (wenn es einen
/// Arbeitspunkt gab), nachher, Änderung, Rand.
fn freie_zeilen(a: &BestesAntwort, v: &Vorschlag, mit_vorher: bool) -> AnyView {
    v.frei
        .iter()
        .map(|f| {
            let info = a.verzeichnis.groesse(&f.groesse);
            let einheit = info.map_or_else(String::new, |g| g.einheit.clone());
            let beschreibung = info.map_or("", |g| g.beschreibung.as_str());
            let (vorher, aend) = match f.vorher {
                Some(x) => (faktor(x), aenderung(x, f.nachher)),
                None => (String::new(), String::new()),
            };
            let vorher = mit_vorher.then(|| view! { <td class="zahl">{vorher}</td> });
            let aend = mit_vorher.then(|| view! { <td class="zahl">{aend}</td> });
            let rand = f
                .am_rand
                .map(|r| rand_text(r.rand, r.herkunft))
                .unwrap_or_default();
            view! {
                <tr class:am-rand=f.am_rand.is_some()>
                    <td class="name">{name_mit_beschreibung(&f.groesse, beschreibung)}</td>
                    <td>{einheit}</td>
                    {vorher}
                    <td class="zahl">{faktor(f.nachher)}</td>
                    {aend}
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
    let mit_vorher = v.frei.iter().any(|f| f.vorher.is_some());
    let zeilen = freie_zeilen(a, v, mit_vorher);
    let saetze = starts_saetze(a, v)
        .into_iter()
        .map(|t| view! { <p class="starts-satz">{t}</p> })
        .collect_view();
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
            {saetze}
            {hinweis.map(|h| view! { <p class="rest">{h}</p> })}
            <table class="frei">
                <thead>
                    <tr>
                        <th>"optimierte Größe"</th><th>"Einheit"</th>
                        {mit_vorher.then(|| view! { <th>"vorher"</th> })}
                        <th>"nachher"</th>
                        {mit_vorher.then(|| view! { <th>"Änderung"</th> })}
                        <th></th>
                    </tr>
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
            <p class="rest">"Kopf, Einfluss und Verlauf zeigen weiter den Arbeitspunkt, bis du den Vorschlag übernimmst."</p>
        </div>
    }
    .into_any()
}
