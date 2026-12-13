//! Rahmen für Werkzeugblöcke (GUI Scheibe 8): Blöcke, die in einem eigenen Werkzeug
//! bearbeitet werden (die Skizze ist das erste; Konzept `konzept_dgl.md`, 4.5).
//!
//! **Register.** Jede [`Werkzeugart`] hat genau einen [`Registereintrag`] ([`eintrag`]):
//! Name, Symbol, die Knöpfe ihrer Werkzeugleiste und die Leptos-Komponente ihrer
//! Arbeitsfläche. Der `match` in [`eintrag`] ist vollständig: Ein neues Werkzeug ist ein
//! neuer Zweig dort plus ein Modul mit seiner Arbeitsfläche, sonst nichts.
//!
//! **Rahmen.** Für alle Werkzeuge gemeinsam ([`Werkzeugansicht`]): Kopf mit Titel, Einheit
//! und Beschreibung, Wertquelle (Zeichnung oder eine gespeicherte Frage), Rückgängig und
//! Wiederholen über den Text, die Werkzeugleiste aus dem Register, Bindung an
//! Modellgrößen (Doppelklick auf einen Wert öffnet [`Bindung`]), Meldungen an Zeilen und
//! die Ergebnisliste (Beschreibung vor dem Formelzeichen). Die Arbeitsfläche bekommt alles
//! über den [`Werkzeugkontext`] und schickt Befehle und Ziehen nur über ihn.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use protokoll::{
    Befehl, DateiPfad, Groessenangaben, Meldungsart, UebersichtAnfrage, WerkzeugAnfrage,
    Werkzeugart, Werkzeugbefehl, Werkzeugergebnis, Werkzeuggriff, Werkzeugstand, Wertquelle,
    ZiehAnfrage, ZiehAntwort,
};

use crate::api;
use crate::format::mit_einheit;
use crate::werkbank::{Vorwahlstand, Werkstand};
use crate::zeichnen::Bearbeiten;

/// Schlüssel der Adresse: der Name des offenen Werkzeugs. Nicht `werkzeug`: den nutzt der
/// Reiter des rechten Felds (Einfluss, Bestes …); beide in einem Schlüssel machten aus
/// dem gewählten Reiter einen Werkzeugnamen („bestes“) und umgekehrt.
pub(crate) const WERKZEUG_SCHLUESSEL: &str = "werkzeugname";
/// Schlüssel der Adresse: die Wertquelle (Name einer gespeicherten Frage).
pub(crate) const WERTE_SCHLUESSEL: &str = "werkzeugwerte";
/// Schlüssel der Adresse: die Wertquelle, wenn sie ein Punkt ist (sein Name).
pub(crate) const WERTPUNKT_SCHLUESSEL: &str = "werkzeugpunkt";

/// Die Wahl der Wertquelle im Feld „Werte aus“: `frage:Name`, `punkt:Name` oder leer.
fn wahlwert(quelle: &Wertquelle) -> String {
    match quelle {
        Wertquelle::Zeichnung => String::new(),
        Wertquelle::Frage(f) => format!("frage:{f}"),
        Wertquelle::Punkt(p) => format!("punkt:{p}"),
    }
}

/// Wie ein Knopf der Werkzeugleiste wirkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Knopfart {
    /// Ein Modus, der bleibt, bis ein anderer gewählt ist (Linie zeichnen …).
    Modus,
    /// Eine Handlung an der Auswahl (Bedingung setzen …); nur, wenn die Arbeitsfläche sie
    /// als möglich meldet.
    Handlung,
    /// Ein Schalter, der an oder aus ist (Hilfslinie …).
    Schalter,
}

/// Ein Knopf der Werkzeugleiste.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Knopf {
    /// Kennung, unter der die Arbeitsfläche ihn kennt.
    pub(crate) id: &'static str,
    /// Aufschrift (kurz, oft ein Zeichen).
    pub(crate) zeichen: &'static str,
    /// Name und Erklärung für den Hinweis.
    pub(crate) name: fn() -> &'static str,
    /// Taste (Kleinbuchstabe), die ihn auslöst.
    pub(crate) taste: Option<&'static str>,
    /// Modus, Handlung oder Schalter.
    pub(crate) art: Knopfart,
    /// Beginnt eine neue Gruppe in der Leiste.
    pub(crate) gruppe: bool,
}

/// Ein Werkzeug im Register.
#[derive(Clone, Copy)]
pub(crate) struct Registereintrag {
    /// Welches Werkzeug.
    pub(crate) art: Werkzeugart,
    /// Sein Name („Skizze“).
    pub(crate) name: fn() -> &'static str,
    /// Sein Symbol (ein Zeichen) für Baum, Reiter und Ebene.
    pub(crate) symbol: &'static str,
    /// Die Knöpfe seiner Werkzeugleiste; der erste Modus ist der Anfang.
    pub(crate) knoepfe: &'static [Knopf],
    /// Seine Arbeitsfläche.
    pub(crate) flaeche: fn(Werkzeugkontext) -> AnyView,
}

/// Der Eintrag eines Werkzeugs im Register. Vollständig: Ein neues Werkzeug ist hier ein
/// neuer Zweig.
pub(crate) fn eintrag(art: Werkzeugart) -> Registereintrag {
    match art {
        Werkzeugart::Skizze => crate::skizze::EINTRAG,
    }
}

/// Was die Arbeitsfläche eines Werkzeugs vom Rahmen bekommt.
#[derive(Clone, Copy)]
pub(crate) struct Werkzeugkontext {
    /// Die Datei.
    pub(crate) datei: Memo<DateiPfad>,
    /// Der Name des Werkzeugs.
    pub(crate) name: Memo<String>,
    /// Der letzte Stand vom Server.
    pub(crate) stand: RwSignal<Option<Werkzeugstand>>,
    /// Die Wertquelle.
    pub(crate) werte: Memo<Wertquelle>,
    /// Die Lage beim Ziehen, bis der Server den neuen Text gelesen hat.
    pub(crate) live: RwSignal<Option<ZiehAntwort>>,
    /// Der gewählte Modus (Kennung eines Knopfs).
    pub(crate) modus: RwSignal<&'static str>,
    /// Die Schalter, die an sind.
    pub(crate) schalter: RwSignal<Vec<&'static str>>,
    /// Eine Handlung wurde ausgelöst: Kennung und Zähler (jedes Auslösen zählt).
    pub(crate) handlung: RwSignal<Option<(&'static str, u32)>>,
    /// Die Handlungen, die an der Auswahl gerade möglich sind (meldet die Fläche).
    pub(crate) moeglich: RwSignal<Vec<&'static str>>,
    /// Die gewählten Zeilen des Abschnitts (Fläche meldet, Rahmen hebt Meldungen hervor).
    pub(crate) gewaehlt: RwSignal<Vec<usize>>,
    /// Der Bindungsdialog ist für diese Zeile offen (Platz des Werts in ihr, Wert).
    pub(crate) binden: RwSignal<Option<(usize, String)>>,
    /// Zählt Ziehschritte, damit eine späte Antwort keine neuere überschreibt.
    zug: StoredValue<u32>,
    /// Ein Ziehschritt ist unterwegs; der letzte Wunsch wartet.
    unterwegs: StoredValue<bool>,
    wartet: StoredValue<Option<(Werkzeuggriff, [f64; 2])>>,
}

impl Werkzeugkontext {
    /// Schickt einen Befehl an das Werkzeug (rückgängig wie jeder Befehl).
    pub(crate) fn sende(self, befehl: Werkzeugbefehl, erledigt: &str) {
        let Some(b) = use_context::<Bearbeiten>() else {
            return;
        };
        b.fuehre_in(
            self.datei.get_untracked(),
            Befehl::Werkzeug {
                werkzeug: self.name.get_untracked(),
                befehl,
            },
            erledigt,
        );
    }

    /// Schickt mehrere Befehle in einem Schritt.
    pub(crate) fn sende_alle(self, befehle: Vec<Befehl>, erledigt: &str) {
        let Some(b) = use_context::<Bearbeiten>() else {
            return;
        };
        b.fuehre_in(
            self.datei.get_untracked(),
            Befehl::Mehrere(befehle),
            erledigt,
        );
    }

    /// Ein Befehl an dieses Werkzeug als [`Befehl`], für [`Werkzeugkontext::sende_alle`].
    pub(crate) fn befehl(self, befehl: Werkzeugbefehl) -> Befehl {
        Befehl::Werkzeug {
            werkzeug: self.name.get_untracked(),
            befehl,
        }
    }

    /// Zieht am Griff: löst live auf dem Server. Höchstens ein Schritt ist unterwegs; was
    /// währenddessen kommt, ersetzt den wartenden Wunsch.
    pub(crate) fn ziehe(self, griff: Werkzeuggriff, ziel: [f64; 2]) {
        if self.unterwegs.get_value() {
            self.wartet.set_value(Some((griff, ziel)));
            return;
        }
        self.unterwegs.set_value(true);
        let nr = self.zug.get_value().wrapping_add(1);
        self.zug.set_value(nr);
        let anfrage = ZiehAnfrage {
            datei: self.datei.get_untracked(),
            werkzeug: self.name.get_untracked(),
            werte: self.werte.get_untracked(),
            griff,
            ziel,
        };
        leptos::task::spawn_local(async move {
            let antwort = api::werkzeug_ziehen(anfrage).await;
            self.unterwegs.set_value(false);
            if let Ok(Ok(a)) = antwort
                && a.lage.is_some()
                && self.zug.try_get_value() == Some(nr)
            {
                let _ = self.live.try_set(Some(a));
            }
            if let Some((g, z)) = self.wartet.try_update_value(Option::take).flatten() {
                self.ziehe(g, z);
            }
        });
    }

    /// Das Ziehen ist vorbei (losgelassen): wartende Wünsche verfallen.
    pub(crate) fn ziehen_vorbei(self) {
        self.wartet.set_value(None);
        self.zug.update_value(|z| *z = z.wrapping_add(1));
    }

    /// Ob ein Schalter an ist.
    pub(crate) fn an(self, id: &str) -> bool {
        self.schalter.with(|s| s.contains(&id))
    }

    /// Die Einheit des Werkzeugs.
    pub(crate) fn einheit(self) -> String {
        self.stand
            .with_untracked(|s| s.as_ref().and_then(|s| s.kopf.einheit.clone()))
            .unwrap_or_default()
    }
}

/// Die Adresse mit offenem Werkzeug `name` (oder ohne, bei `None`).
pub(crate) fn adresse_mit(
    vorwahl: Option<Vorwahlstand>,
    datei: &DateiPfad,
    abfrage: &leptos_router::params::ParamsMap,
    name: Option<&str>,
) -> String {
    let mut q = abfrage.clone();
    q.remove(WERKZEUG_SCHLUESSEL);
    q.remove("ansicht");
    if let Some(n) = name {
        q.insert(WERKZEUG_SCHLUESSEL, n.to_owned());
        q.insert("ansicht", "werkzeug".to_owned());
    }
    vorwahl.map_or_else(
        || crate::werkbank::datei_adresse(datei, &q),
        |v| v.adresse(datei, &q),
    )
}

/// Ein Wert mit Einheit für die Ergebnisliste.
fn wert_text(wert: Option<f64>, einheit: &str) -> String {
    wert.map_or_else(|| "–".to_owned(), |w| mit_einheit(w, einheit, 4))
}

/// Die offene Ansicht eines Werkzeugs (Reiter der Werkbank).
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "Laden, Tasten und der Rahmen gehören zusammen"
)]
pub(crate) fn Werkzeugansicht(datei: Memo<DateiPfad>) -> impl IntoView {
    let abfrage = use_query_map();
    let navigate = use_navigate();
    let werkstand = use_context::<Werkstand>();
    let bearbeiten = use_context::<Bearbeiten>();
    let vorwahl = use_context::<Vorwahlstand>();
    let name = Memo::new(move |_| abfrage.with(|q| q.get(WERKZEUG_SCHLUESSEL).unwrap_or_default()));
    let werte = Memo::new(move |_| {
        abfrage.with(|q| {
            let nicht_leer = |k| q.get(k).filter(|w: &String| !w.is_empty());
            nicht_leer(WERTE_SCHLUESSEL).map_or_else(
                || {
                    nicht_leer(WERTPUNKT_SCHLUESSEL)
                        .map_or(Wertquelle::Zeichnung, Wertquelle::Punkt)
                },
                Wertquelle::Frage,
            )
        })
    });
    let stand = RwSignal::new(None::<Werkzeugstand>);
    let fehler = RwSignal::new(None::<String>);
    let kontext = Werkzeugkontext {
        datei,
        name,
        stand,
        werte,
        live: RwSignal::new(None),
        modus: RwSignal::new(""),
        schalter: RwSignal::new(Vec::new()),
        handlung: RwSignal::new(None),
        moeglich: RwSignal::new(Vec::new()),
        gewaehlt: RwSignal::new(Vec::new()),
        binden: RwSignal::new(None),
        zug: StoredValue::new(0),
        unterwegs: StoredValue::new(false),
        wartet: StoredValue::new(None),
    };
    provide_context(kontext);
    // Laden bei jedem neuen Stand des Ordners, anderem Werkzeug oder anderer Wertquelle.
    let ladung = StoredValue::new(0_u32);
    Effect::new(move |_| {
        let wunsch = WerkzeugAnfrage {
            datei: datei.get(),
            werkzeug: name.get(),
            werte: werte.get(),
        };
        if let Some(w) = werkstand {
            w.stand.track();
        }
        if wunsch.werkzeug.is_empty() {
            return;
        }
        let nr = ladung.get_value().wrapping_add(1);
        ladung.set_value(nr);
        leptos::task::spawn_local(async move {
            let antwort = api::werkzeug_oeffnen(wunsch).await;
            if ladung.try_get_value() != Some(nr) {
                return;
            }
            match antwort {
                Ok(Ok(Some(s))) => {
                    let _ = fehler.try_set(None);
                    let _ = kontext.live.try_set(None);
                    let _ = stand.try_set(Some(s));
                }
                Ok(Ok(None)) => {
                    let _ = fehler.try_set(Some(
                        t!(
                            "Dieses Werkzeug gibt es in der Datei nicht (mehr), oder die Datei hat noch keinen fehlerfreien Stand.",
                            "This tool does not exist in the file (any more), or the file has no error-free state yet."
                        )
                        .to_owned(),
                    ));
                }
                Ok(Err(f)) => {
                    let _ = fehler.try_set(Some(f.to_string()));
                }
                Err(f) => {
                    let _ = fehler.try_set(Some(f.to_string()));
                }
            }
        });
    });
    let art = Memo::new(move |_| stand.with(|s| s.as_ref().map(|s| s.kopf.art)));
    // Der erste Modus der Art ist der Anfang.
    Effect::new(move |_| {
        if let Some(a) = art.get() {
            let erster = eintrag(a)
                .knoepfe
                .iter()
                .find(|k| k.art == Knopfart::Modus)
                .map_or("", |k| k.id);
            kontext.modus.set(erster);
        }
    });
    // Tasten der Leiste und Rückgängig.
    let tasten = window_event_listener(leptos::ev::keydown, move |ev| {
        if crate::zeichnen::in_eingabe(&ev) || ev.alt_key() {
            return;
        }
        let Some(a) = art.get_untracked() else {
            return;
        };
        // Nur, wenn die Werkzeugansicht sichtbar ist.
        if abfrage.with_untracked(|q| q.get_str("ansicht") != Some("werkzeug")) {
            return;
        }
        let taste = ev.key().to_lowercase();
        if ev.ctrl_key() || ev.meta_key() {
            if let Some(b) = bearbeiten {
                match taste.as_str() {
                    "z" if ev.shift_key() => b.wiederholen(),
                    "z" => b.rueckgaengig(),
                    "y" => b.wiederholen(),
                    _ => return,
                }
                ev.prevent_default();
            }
            return;
        }
        if let Some(k) = eintrag(a)
            .knoepfe
            .iter()
            .find(|k| k.taste == Some(taste.as_str()))
        {
            ev.prevent_default();
            druecke(kontext, *k);
        }
    });
    on_cleanup(move || tasten.remove());

    // Umbenennen im Kopf: Der Kern benennt Kopf und alle Verweise um. Ist der Befehl durch,
    // wählt das Bild der Ebene das Werkzeug unter neuem Namen (`element=werkzeug:Neu`);
    // dann folgt auch die Adresse des Werkzeugs.
    let umbenannt = StoredValue::new(None::<(String, u64)>);
    if let Some(b) = bearbeiten {
        let navigate = navigate.clone();
        Effect::new(move |_| {
            let gewaehlt = abfrage.with(|q| q.get(crate::ebenenbild::ELEMENT));
            let Some((neu, abgelehnt)) = umbenannt.get_value() else {
                return;
            };
            if b.abgelehnt.get() != abgelehnt {
                umbenannt.set_value(None);
                return;
            }
            if gewaehlt.as_deref() == Some(format!("werkzeug:{neu}").as_str()) {
                umbenannt.set_value(None);
                let ziel = abfrage.with_untracked(|q| {
                    adresse_mit(vorwahl, &datei.get_untracked(), q, Some(&neu))
                });
                navigate(&ziel, NavigateOptions::default());
            }
        });
    }
    let benenne = move |neu: String| {
        let alt = name.get_untracked();
        let neu = neu.trim().to_owned();
        let Some(b) = bearbeiten else {
            return;
        };
        if neu.is_empty() || neu == alt || umbenannt.with_value(Option::is_some) {
            return;
        }
        umbenannt.set_value(Some((neu.clone(), b.abgelehnt.get_untracked())));
        b.fuehre_in(
            datei.get_untracked(),
            Befehl::Umbenennen {
                element: format!("werkzeug:{alt}"),
                neu,
            },
            t!(
                "Umbenannt, auch überall, wo der Name vorkommt",
                "Renamed, also everywhere the name occurs"
            ),
        );
    };

    let schliessen = {
        let navigate = navigate.clone();
        move |_| {
            let ziel =
                abfrage.with_untracked(|q| adresse_mit(vorwahl, &datei.get_untracked(), q, None));
            navigate(&ziel, NavigateOptions::default());
        }
    };
    let wertwahl = {
        let navigate = navigate.clone();
        move |ev: leptos::ev::Event| {
            let w = event_target_value(&ev);
            let mut q = abfrage.get_untracked();
            q.remove(WERTE_SCHLUESSEL);
            q.remove(WERTPUNKT_SCHLUESSEL);
            if let Some(f) = w.strip_prefix("frage:") {
                q.insert(WERTE_SCHLUESSEL, f.to_owned());
            } else if let Some(p) = w.strip_prefix("punkt:") {
                q.insert(WERTPUNKT_SCHLUESSEL, p.to_owned());
            }
            let ziel = vorwahl.map_or_else(
                || crate::werkbank::datei_adresse(&datei.get_untracked(), &q),
                |v| v.adresse(&datei.get_untracked(), &q),
            );
            navigate(&ziel, NavigateOptions::default());
        }
    };

    view! {
        <div class="werkzeug-ansicht" data-werkzeugansicht=move || name.get()>
            {move || fehler.get().map(|f| view! { <p class="meldung fehler">{f}</p> })}
            {move || stand.with(|s| s.as_ref().map(|s| (s.kopf.clone(), s.fragen.clone(), s.punkte.clone(), s.werte.clone(), s.frei, s.inhalt.ueberbestimmt())))
                .map(|(kopf, fragen, punkte, quelle, frei, ueber)| {
                let e = eintrag(kopf.art);
                let gewaehlt = wahlwert(&quelle);
                let freiheit = match frei {
                    _ if ueber => view! { <span class="werkzeug-frei ueber" title=t!("Eine Bedingung folgt schon aus den anderen oder widerspricht ihnen; sie ist rot", "A constraint already follows from the others or contradicts them; it is red")>{t!("überbestimmt", "over-constrained")}</span> }.into_any(),
                    0 => view! { <span class="werkzeug-frei bestimmt" title=t!("Alle Freiheitsgrade sind durch Bedingungen festgelegt", "All degrees of freedom are fixed by constraints")>{t!("voll bestimmt", "fully constrained")}</span> }.into_any(),
                    n => view! { <span class="werkzeug-frei offen" title=t!("So viele Freiheitsgrade sind noch offen; freie Elemente sind blau", "This many degrees of freedom are still open; free elements are blue")>{t!(format!("{n} frei"), format!("{n} free"))}</span> }.into_any(),
                };
                view! {
                    <div class="werkzeug-kopf">
                        <span class="werkzeug-symbol" aria-hidden="true">{e.symbol}</span>
                        <span class="werkzeug-art" data-wort=e.art.wort()>{(e.name)()}</span>
                        <input type="text" class="werkzeug-name" data-werkzeug-name="" size=kopf.name.chars().count().max(4)
                            title=t!("Name: Enter benennt um, auch überall, wo er vorkommt", "Name: Enter renames, also everywhere it occurs")
                            prop:value=kopf.name.clone()
                            on:change=move |ev| benenne(event_target_value(&ev))
                            on:keydown=move |ev: leptos::ev::KeyboardEvent| if ev.key() == "Enter" { ev.prevent_default(); benenne(event_target_value(&ev)); }/>
                        {kopf.einheit.clone().map(|u| view! { <span class="einheit">{format!("[{u}]")}</span> })}
                        {kopf.beschreibung.clone().map(|b| view! { <span class="werkzeug-beschreibung">{b}</span> })}
                        {freiheit}
                        <label class="werkzeug-werte" title=t!("Werte der gebundenen Größen: aus einer gespeicherten Frage, aus einem Punkt oder keine (dann zeigen die Maße, was gezeichnet ist)", "Values of the bound quantities: from a saved question, from a point or none (then the dimensions show what is drawn)")>
                            {t!("Werte aus ", "Values from ")}
                            <select data-werkzeug-werte="" on:change=wertwahl.clone()>
                                <option value="" selected=gewaehlt.is_empty()>{t!("der Zeichnung", "the drawing")}</option>
                                {(!fragen.is_empty()).then(|| view! {
                                    <optgroup label=t!("Fragen", "Questions")>
                                        {fragen.into_iter().map(|f| {
                                            let wert = wahlwert(&Wertquelle::Frage(f.clone()));
                                            let sel = wert == gewaehlt;
                                            view! { <option value=wert selected=sel>{t!(format!("Frage „{f}“"), format!("question “{f}”"))}</option> }
                                        }).collect_view()}
                                    </optgroup>
                                })}
                                {(!punkte.is_empty()).then(|| view! {
                                    <optgroup label=t!("Punkte", "Points")>
                                        {punkte.into_iter().map(|p| {
                                            let wert = wahlwert(&Wertquelle::Punkt(p.clone()));
                                            let sel = wert == gewaehlt;
                                            view! { <option value=wert selected=sel>{t!(format!("Punkt „{p}“"), format!("point “{p}”"))}</option> }
                                        }).collect_view()}
                                    </optgroup>
                                })}
                            </select>
                        </label>
                        <span class="werkzeug-luecke"></span>
                        {bearbeiten.map(|b| view! {
                            <button type="button" class="werkzeug-knopf" title=t!("Rückgängig (Strg+Z)", "Undo (Ctrl+Z)") disabled=move || !b.kann_zurueck() on:click=move |_| b.rueckgaengig()>"↶"</button>
                            <button type="button" class="werkzeug-knopf" title=t!("Wiederholen (Strg+Y)", "Redo (Ctrl+Y)") disabled=move || !b.kann_vor() on:click=move |_| b.wiederholen()>"↷"</button>
                        })}
                        <button type="button" class="werkzeug-knopf" data-werkzeug-schliessen="" title=t!("Werkzeug schließen, zurück zur Ebene", "Close the tool, back to the level") on:click=schliessen.clone()>"×"</button>
                    </div>
                    <Leiste kontext eintrag=e/>
                }
            })}
            <div class="werkzeug-mitte">
                <div class="werkzeug-flaeche">
                    {move || art.get().map(|a| (eintrag(a).flaeche)(kontext))}
                    {move || bearbeiten.and_then(|b| b.nachricht.get()).map(|n| view! {
                        <div class="ebene-nachricht" class:fehler=n.fehler role="status">
                            <span>{n.text}</span>
                            <button type="button" title=t!("schließen", "close") on:click=move |_| { if let Some(b) = bearbeiten { b.nachricht.set(None); } }>"×"</button>
                        </div>
                    })}
                    <Bindung kontext/>
                </div>
                <Seitenfeld kontext/>
            </div>
        </div>
    }
}

/// Ein Knopf wurde gedrückt (Klick oder Taste).
fn druecke(kontext: Werkzeugkontext, k: Knopf) {
    match k.art {
        Knopfart::Modus => kontext.modus.set(k.id),
        Knopfart::Schalter => kontext.schalter.update(|s| {
            if let Some(i) = s.iter().position(|x| *x == k.id) {
                s.remove(i);
            } else {
                s.push(k.id);
            }
        }),
        Knopfart::Handlung => {
            if kontext.moeglich.with_untracked(|m| m.contains(&k.id)) {
                let n = kontext
                    .handlung
                    .with_untracked(|h| h.map_or(0, |(_, n)| n.wrapping_add(1)));
                kontext.handlung.set(Some((k.id, n)));
            }
        }
    }
}

/// Die Werkzeugleiste aus dem Register.
#[component]
fn Leiste(kontext: Werkzeugkontext, eintrag: Registereintrag) -> impl IntoView {
    view! {
        <div class="werkzeug-leiste" role="toolbar">
            {eintrag.knoepfe.iter().map(|k| {
                let k = *k;
                let titel = match k.taste {
                    Some(t) => format!("{} ({})", (k.name)(), t.to_uppercase()),
                    None => (k.name)().to_owned(),
                };
                let aktiv = move || match k.art {
                    Knopfart::Modus => kontext.modus.get() == k.id,
                    Knopfart::Schalter => kontext.schalter.with(|s| s.contains(&k.id)),
                    Knopfart::Handlung => false,
                };
                let aus = move || k.art == Knopfart::Handlung && !kontext.moeglich.with(|m| m.contains(&k.id));
                view! {
                    {k.gruppe.then(|| view! { <span class="werkzeug-trenner"></span> })}
                    <button type="button" class="werkzeug-knopf" class:aktiv=aktiv disabled=aus title=titel data-knopf=k.id on:click=move |_| druecke(kontext, k)>{k.zeichen}</button>
                }
            }).collect_view()}
        </div>
    }
}

/// Rechts: Ergebnisse, gebundene Größen, Meldungen.
#[component]
fn Seitenfeld(kontext: Werkzeugkontext) -> impl IntoView {
    let ergebnisse = Memo::new(move |_| {
        kontext
            .live
            .with(|l| l.as_ref().map(|l| l.ergebnisse.clone()))
            .unwrap_or_else(|| {
                kontext
                    .stand
                    .with(|s| s.as_ref().map(|s| s.ergebnisse.clone()).unwrap_or_default())
            })
    });
    let zeile_von = move |e: &Werkzeugergebnis| {
        let wert = wert_text(e.wert, &e.einheit);
        let nutzer = (!e.nutzer.is_empty()).then(|| {
            t!(
                format!("genutzt in: {}", e.nutzer.join(", ")),
                format!("used in: {}", e.nutzer.join(", "))
            )
        });
        view! {
            <tr data-ergebnis=e.funktion.clone() class:genutzt=!e.nutzer.is_empty() title=nutzer>
                <td class="beschreibung">{e.beschreibung.clone()}</td>
                <td class="zeichen">{e.zeichen.clone()}</td>
                <td class="wert">{wert}</td>
            </tr>
        }
    };
    view! {
        <aside class="werkzeug-seite">
            <h4>{t!("Ergebnisse", "Results")}</h4>
            {move || {
                let liste = ergebnisse.get();
                if liste.is_empty() {
                    view! { <p class="rest">{t!("Noch keine: Ergebnisse gibt es, sobald eine Kontur geschlossen ist.", "None yet: results appear once a contour is closed.")}</p> }.into_any()
                } else {
                    view! {
                        <table class="werkzeug-ergebnisse"><tbody>{liste.iter().map(zeile_von).collect_view()}</tbody></table>
                        <p class="rest klein">{t!("In Formeln als Funktion: area(Name), inertia_y(Name) …", "In formulas as a function: area(Name), inertia_y(Name) …")}</p>
                    }.into_any()
                }
            }}
            {move || kontext.stand.with(|s| s.as_ref().map(|s| s.bindungen.clone())).filter(|b| !b.is_empty()).map(|b| view! {
                <h4>{t!("Gebunden an", "Bound to")}</h4>
                <table class="werkzeug-bindungen"><tbody>
                    {b.into_iter().map(|g| view! {
                        <tr data-bindung=g.name.clone()>
                            <td class="beschreibung">{g.beschreibung.clone()}</td>
                            <td class="zeichen">{g.name.clone()}</td>
                            <td class="wert">{g.wert.map_or_else(|| t!("frei", "free").to_owned(), |w| mit_einheit(w, &g.einheit, 4))}</td>
                        </tr>
                    }).collect_view()}
                </tbody></table>
            })}
            {move || kontext.stand.with(|s| s.as_ref().and_then(|s| s.unerfuellbar.clone())).map(|u| view! {
                <p class="meldung fehler">{u}</p>
            })}
            {move || {
                let meldungen = kontext.stand.with(|s| s.as_ref().map(|s| s.meldungen.clone()).unwrap_or_default());
                (!meldungen.is_empty()).then(|| view! {
                    <h4>{t!("Meldungen", "Messages")}</h4>
                    <ul class="werkzeug-meldungen">
                        {meldungen.into_iter().map(|m| {
                            let zeile = m.zeile;
                            let hervor = move || zeile.is_some_and(|z| kontext.gewaehlt.with(|g| g.contains(&z)));
                            let klasse = match m.art {
                                Meldungsart::Hinweis => "hinweis",
                                Meldungsart::Eigen | Meldungsart::Folge => "fehler",
                            };
                            view! { <li class=klasse class:hervor=hervor>{m.text}</li> }
                        }).collect_view()}
                    </ul>
                })
            }}
        </aside>
    }
}

/// Dialog: einen Wert an eine Modellgröße binden, eine Zahl setzen oder eine neue Größe
/// anlegen und binden.
#[component]
fn Bindung(kontext: Werkzeugkontext) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let groessen = RwSignal::new(Vec::<protokoll::GroesseInfo>::new());
    let beschreibung = RwSignal::new(String::new());
    let feld = NodeRef::<leptos::html::Input>::new();
    // Beim Öffnen: Text vorbelegen, Größen der Datei holen.
    Effect::new(move |_| {
        let Some((_, wert)) = kontext.binden.get() else {
            return;
        };
        text.set(wert);
        beschreibung.set(String::new());
        let datei = kontext.datei.get_untracked();
        leptos::task::spawn_local(async move {
            if let Ok(Ok(u)) = api::uebersicht_holen(UebersichtAnfrage { datei, unter: None }).await
            {
                let _ = groessen.try_set(
                    u.groessen
                        .into_iter()
                        .filter(|g| !g.name.als_str().contains('.'))
                        .collect(),
                );
            }
        });
        request_animation_frame(move || {
            if let Some(f) = feld.get_untracked() {
                let _ = f.focus();
                f.select();
            }
        });
    });
    let schliessen = move || kontext.binden.set(None);
    let ist_name = move |t: &str| {
        let t = t.trim();
        t.chars().next().is_some_and(char::is_alphabetic)
            && t.chars().all(|c| c.is_alphanumeric() || c == '_')
    };
    let neu = Memo::new(move |_| {
        let t = text.get();
        ist_name(&t) && !groessen.with(|g| g.iter().any(|g| g.name.als_str() == t.trim()))
    });
    let setzen = move || {
        let Some((zeile, _)) = kontext.binden.get_untracked() else {
            return;
        };
        let wert = text.get_untracked().trim().to_owned();
        if wert.is_empty() {
            return;
        }
        if neu.get_untracked() {
            let angaben = Groessenangaben {
                name: wert.clone(),
                einheit: kontext.einheit(),
                art: protokoll::Art::Folgt,
                bereich: String::new(),
                beschreibung: beschreibung.get_untracked(),
                anschluss: false,
                lauf: protokoll::Laufrolle::Keine,
                menge: None,
            };
            kontext.sende_alle(
                vec![
                    Befehl::GroesseAnlegen { angaben, ort: None },
                    kontext.befehl(Werkzeugbefehl::WertSetzen { zeile, wert }),
                ],
                t!("Größe angelegt und gebunden", "Quantity created and bound"),
            );
        } else {
            kontext.sende(
                Werkzeugbefehl::WertSetzen { zeile, wert },
                t!("Wert gesetzt", "Value set"),
            );
        }
        schliessen();
    };
    let taste = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Enter" => {
            ev.prevent_default();
            setzen();
        }
        "Escape" => {
            ev.prevent_default();
            schliessen();
        }
        _ => {}
    };
    view! {
        <Show when=move || kontext.binden.with(Option::is_some)>
            <form class="werkzeug-binden neue-groesse" on:submit=move |ev| { ev.prevent_default(); setzen(); } on:keydown=taste on:pointerdown=|ev| ev.stop_propagation()>
                <strong>{t!("Maß binden", "Bind dimension")}</strong>
                <label>{t!("Größe, Formel oder Zahl mit Einheit", "Quantity, formula or number with unit")}
                    <input type="text" node_ref=feld list="werkzeug-groessen" data-binden="wert"
                        prop:value=move || text.get() on:input=move |ev| text.set(event_target_value(&ev))/>
                </label>
                <datalist id="werkzeug-groessen">
                    {move || groessen.get().into_iter().take(200).map(|g| view! {
                        <option value=g.name.to_string()>{format!("{} [{}]", g.beschreibung, g.einheit)}</option>
                    }).collect_view()}
                </datalist>
                <Show when=move || neu.get()>
                    <label>{t!("Neue Größe: Beschreibung", "New quantity: description")}
                        <input type="text" data-binden="beschreibung" placeholder=t!("z. B. Wanddicke", "e.g. wall thickness")
                            prop:value=move || beschreibung.get() on:input=move |ev| beschreibung.set(event_target_value(&ev))/>
                    </label>
                </Show>
                <div class="knoepfe">
                    <button type="submit" data-binden="los">{move || if neu.get() { t!("Anlegen und binden", "Create and bind") } else { t!("Setzen", "Set") }}</button>
                    <button type="button" on:click=move |_| schliessen()>{t!("Abbrechen", "Cancel")}</button>
                </div>
            </form>
        </Show>
    }
}
