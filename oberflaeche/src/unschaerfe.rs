//! Unschärfe der Antwort (Scheibe 6, Teil B): Wie sicher ist die Antwort, wenn die
//! unsicheren bekannten Größen ihren Bereich durchlaufen? Das Band wird nach der Antwort
//! nachgeladen; die Antwort wartet nie darauf. Ohne unsichere Größen bleibt alles wie
//! zuvor, kein leeres Feld.

use std::fmt::Write as _;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};
use protokoll::{
    Art, BlockName, Frage, GroesseName, Kastenbaender, Kastenguete, Kastenstelle, Rolle,
    UnschaerfeAnfrage, Unschaerfeantwort, Verzeichnis, Zielband, Zielmass,
};

use crate::api;
use crate::erkunden::Erkunden;

/// Die Unschärfe zur letzten gültigen Antwort.
#[derive(Clone, Copy)]
pub(crate) struct Unschaerfestand {
    /// Letzte Unschärfe; bleibt stehen (blass), solange die neue rechnet.
    pub(crate) antwort: RwSignal<Option<Unschaerfeantwort>>,
    /// Die Unschärfe gehört nicht zur gezeigten Antwort, oder sie rechnet.
    pub(crate) veraltet: RwSignal<bool>,
    /// Fehler der letzten Rechnung, in Worten.
    pub(crate) fehler: RwSignal<Option<String>>,
}

/// Wartezeit nach der letzten Antwort, bevor die Unschärfe rechnet (beim Ziehen kommen
/// viele Antworten kurz nacheinander).
const RUHE_MS: u64 = 350;

/// Ob die Frage eine bekannte unsichere Größe hat (nach dem Verzeichnis der Antwort).
fn hat_unsichere(frage: &Frage, v: &Verzeichnis) -> bool {
    frage.groessen.iter().any(|e| {
        matches!(e.rolle, Rolle::Bekannt(_))
            && v.groesse(&e.groesse)
                .is_some_and(|g| g.art == Art::Unsicher)
    })
}

impl Unschaerfestand {
    /// Stellt den Stand bereit und rechnet nach jeder neuen gültigen Antwort nach (nur im
    /// Browser).
    pub(crate) fn bereitstellen(erkunden: Erkunden) {
        let st = Self {
            antwort: RwSignal::new(None),
            veraltet: RwSignal::new(false),
            fehler: RwSignal::new(None),
        };
        provide_context(st);
        let auftrag = StoredValue::new(0_u32);
        Effect::new(move |_| {
            let unsicher = erkunden.letzte_antwort.with(|a| {
                let a = a.as_ref()?;
                let f = erkunden.gueltige_frage.get_value()?;
                hat_unsichere(&f, &a.verzeichnis).then_some(f)
            });
            auftrag.update_value(|n| *n += 1);
            let nr = auftrag.get_value();
            let Some(frage) = unsicher else {
                st.antwort.set(None);
                st.veraltet.set(false);
                st.fehler.set(None);
                return;
            };
            st.veraltet.set(true);
            set_timeout(
                move || {
                    if auftrag.try_get_value() != Some(nr) {
                        return;
                    }
                    leptos::task::spawn_local(async move {
                        let r = api::unschaerfe_rechnen(UnschaerfeAnfrage { frage }).await;
                        if auftrag.try_get_value() != Some(nr) {
                            return;
                        }
                        match r {
                            Ok(Ok(u)) => {
                                let _ = st.antwort.try_set(Some(u));
                                let _ = st.fehler.try_set(None);
                            }
                            Ok(Err(f)) => {
                                let _ = st.fehler.try_set(Some(f.to_string()));
                            }
                            Err(f) => {
                                let _ = st.fehler.try_set(Some(f.to_string()));
                            }
                        }
                        let _ = st.veraltet.try_set(false);
                    });
                },
                std::time::Duration::from_millis(RUHE_MS),
            );
        });
    }
}

/// Ein Wert einer Größe als Text mit Einheit.
fn wert(v: &Verzeichnis, g: &GroesseName, x: f64) -> String {
    let info = v.groesse(g);
    crate::teile::mit_einheit(
        crate::teile::gezeigt(x, info),
        info.map_or("", |i| i.einheit.as_str()),
    )
}

/// Beschreibung, sonst Formelzeichen (Beschreibung vor Formelzeichen).
fn wort(v: &Verzeichnis, g: &GroesseName) -> String {
    v.groesse(g)
        .map(|i| i.beschreibung.clone())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| g.to_string())
}

/// „Elastizitätsmodul bei 200 `GPa` und zulässige Spannung bei 230 `MPa`“: die wirkenden
/// Größen einer Stelle.
pub(crate) fn stelle_satz(s: &Kastenstelle, v: &Verzeichnis) -> String {
    let teile: Vec<String> = s
        .werte
        .iter()
        .filter(|(g, _)| s.wirkende.contains(g))
        .map(|(g, x)| format!("{} bei {}", wort(v, g), wert(v, g, *x)))
        .collect();
    match teile.as_slice() {
        [] => "an keiner bestimmten Stelle".to_owned(),
        [eins] => eins.clone(),
        [vorn @ .., letzt] => format!("{} und {letzt}", vorn.join(", ")),
    }
}

/// Wie das Band gefunden ist, in Worten (Tooltip am Band).
pub(crate) fn guete_satz(band: &Zielband, alle: &Kastenbaender) -> String {
    let mut s = if band.sicher() {
        "Beide Enden liegen an Ecken des Bereichs; alle Ecken sind gerechnet.".to_owned()
    } else {
        let starts = [&band.kleinster, &band.groesster]
            .iter()
            .filter_map(|e| match e.as_ref()?.guete {
                Kastenguete::Gesucht { starts } => Some(starts),
                Kastenguete::AlleEcken => None,
            })
            .max()
            .unwrap_or(0);
        format!(
            "Ein Ende liegt im Inneren des Bereichs, gefunden mit einer Suche ({starts} Startpunkte); ein Wert etwas weiter draußen ist nicht ausgeschlossen."
        )
    };
    if alle.abgebrochen {
        let _ = write!(
            s,
            " Nach {} Rechnungen abgebrochen: das Band ist das bisher gefundene.",
            alle.rechnungen
        );
    }
    if let Some((_, grund)) = &alle.nicht_rechenbar {
        let _ = write!(
            s,
            " An einer Stelle des Bereichs nicht rechenbar ({grund}); das Band gilt für den Rest."
        );
    }
    s
}

/// Lage einer Zahl auf einem Strich von `von` bis `bis`, in `[0, 1]`.
fn lage(x: f64, von: f64, bis: f64) -> f64 {
    if bis > von {
        ((x - von) / (bis - von)).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// Band einer gesuchten Größe im Ergebniskopf: "(11,8 bis 13,1)" und ein schmaler Strich
/// mit Marke am Wert. Nichts ohne unsichere Größe.
#[component]
pub(crate) fn KopfBand(name: GroesseName) -> impl IntoView {
    let Some(st) = use_context::<Unschaerfestand>() else {
        return ().into_any();
    };
    (move || {
        st.antwort.with(|u| {
            let u = u.as_ref()?;
            let band = u.gesamt.gesucht(&name)?;
            let (k, g) = (band.kleinster.as_ref()?, band.groesster.as_ref()?);
            let v = &u.verzeichnis;
            let am = band.am_wert.unwrap_or(k.wert);
            let text = format!("({} bis {})", wert(v, &name, k.wert), wert(v, &name, g.wert));
            let titel = format!(
                "Band der Unschärfe: so weit bewegt sich {}, wenn die unsicheren Größen ihren Bereich durchlaufen. Kleinster Wert bei {}, größter bei {}. {}",
                wort(v, &name),
                stelle_satz(&k.stelle, v),
                stelle_satz(&g.stelle, v),
                guete_satz(band, &u.gesamt)
            );
            let marke = format!("{:.1}", 2.0 + 56.0 * lage(am, k.wert, g.wert));
            Some(view! {
                <span class="kopf-band" class:veraltet=move || st.veraltet.get() class:unsicher=!band.sicher() title=titel data-band-von=k.wert.to_string() data-band-bis=g.wert.to_string()>
                    <svg class="band-strich" width="60" height="8" viewBox="0 0 60 8" aria-hidden="true">
                        <line class="strich" x1="2" x2="58" y1="4" y2="4"/>
                        <line class="marke" x1=marke.clone() x2=marke y1="0" y2="8"/>
                    </svg>
                    <span class="band-text">{text}</span>
                </span>
            })
        })
    })
    .into_any()
}

/// Das Band eines Nachweises als Lage auf dem Auslastungsbalken (Breite = 1,5): von und
/// bis in `[0, 1]`; `None` ohne Band oder bei einem Abstand.
pub(crate) fn nachweis_streifen(st: Unschaerfestand, name: &BlockName) -> Option<(f64, f64)> {
    st.antwort.with(|u| {
        let b = u.as_ref()?.gesamt.nachweis(name)?;
        if b.mass != Zielmass::Auslastung {
            return None;
        }
        let von = (b.kleinster.as_ref()?.wert / 1.5).clamp(0.0, 1.0);
        let bis = (b.groesster.as_ref()?.wert / 1.5).clamp(0.0, 1.0);
        Some((von, bis))
    })
}

/// Setzt die Werte einer Stelle als bekannte Werte der Frage: ein neuer Eintrag im
/// Verlauf des Browsers, Zurück führt zur Frage davor.
pub(crate) fn zur_stelle() -> impl Fn(&Kastenstelle) + Clone + 'static {
    let abfrage = use_query_map();
    let ort = use_location();
    let navigate = StoredValue::new(use_navigate());
    move |s: &Kastenstelle| {
        let mut q = abfrage.get_untracked();
        let alt = q.get_all("bekannt").unwrap_or_default();
        q.remove("bekannt");
        for b in alt {
            let name = b.split_once(':').map_or(b.as_str(), |(n, _)| n);
            match s.werte.iter().find(|(g, _)| g.als_str() == name) {
                Some((g, x)) => q.insert("bekannt", format!("{g}:{x}")),
                None => q.insert("bekannt", b.clone()),
            }
        }
        let ziel = format!("{}{}", ort.pathname.get_untracked(), q.to_query_string());
        navigate.with_value(|n| {
            n(
                &ziel,
                NavigateOptions {
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        });
    }
}

/// Der Satz unter einem Nachweis: "hält nur am Wert: kippt, wenn …" mit Klick, der die
/// Stelle als Arbeitspunkt setzt; "hält im ganzen Band" leise.
#[component]
pub(crate) fn NachweisSatz(name: BlockName) -> impl IntoView {
    let Some(st) = use_context::<Unschaerfestand>() else {
        return ().into_any();
    };
    let gehe = zur_stelle();
    (move || {
        st.antwort.with(|u| {
            let u = u.as_ref()?;
            let z = u.zustand(&name)?;
            let band = u.gesamt.nachweis(&name)?;
            let titel = guete_satz(band, &u.gesamt);
            let schlecht = band.schlechtestes().map(|e| e.wert);
            let zahl = |x: f64| match band.mass {
                Zielmass::Auslastung => format!("{} %", crate::format::kurz(x * 100.0)),
                Zielmass::Abstand | Zielmass::Wert => crate::format::kurz(x),
            };
            Some(match z {
                protokoll::Bandzustand::HaeltImBand => view! {
                    <p class="nachweis-band haelt" data-bandzustand="haelt" title=titel>
                        {format!("hält im ganzen Band der unsicheren Größen (schlechtestens {})", schlecht.map(zahl).unwrap_or_default())}
                    </p>
                }
                .into_any(),
                protokoll::Bandzustand::HaeltNicht => view! {
                    <p class="nachweis-band" data-bandzustand="haelt-nicht" title=titel>
                        {format!("hält schon am Wert nicht; im Band schlechtestens {}", schlecht.map(zahl).unwrap_or_default())}
                    </p>
                }
                .into_any(),
                protokoll::Bandzustand::HaeltNurAmWert { kippt } => {
                    let satz = format!("kippt, wenn {}", stelle_satz(kippt, &u.verzeichnis));
                    let kippt = kippt.clone();
                    let gehe = gehe.clone();
                    view! {
                        <p class="nachweis-band nur-am-wert" data-bandzustand="nur-am-wert" title=titel>
                            <b>"hält nur am Wert: "</b>
                            <button type="button" class="link" data-zur-stelle="" title="Diese Werte in die Frage übernehmen (Zurück im Browser führt zurück)"
                                on:click=move |_| gehe(&kippt)>{satz}</button>
                            {schlecht.map(|x| format!(" (dort {})", zahl(x)))}
                        </p>
                    }
                    .into_any()
                }
            })
        })
    })
    .into_any()
}

/// Unsichere Größen ohne Bereich: ein ruhiger Satz mit Knopf zum Bauen der Größe.
#[component]
pub(crate) fn OhneBereich() -> impl IntoView {
    let Some(st) = use_context::<Unschaerfestand>() else {
        return ().into_any();
    };
    let abfrage = use_query_map();
    let datei = use_context::<crate::werkbank::Dateistand>();
    let navigate = StoredValue::new(use_navigate());
    (move || {
        st.antwort.with(|u| {
            let u = u.as_ref()?;
            let datei = datei?;
            if u.ohne_bereich.is_empty() {
                return None;
            }
            let v = &u.verzeichnis;
            let knoepfe = u
                .ohne_bereich
                .iter()
                .map(|groesse| {
                    let name = groesse.to_string();
                    let w = wort(v, groesse);
                    let kennung = name.clone();
                    let geh = move |_| {
                        // In Bauen, mit der Größe gewählt: ihr Eigenschaftenfeld nimmt den Bereich.
                        let mut q = abfrage.get_untracked();
                        q.remove("ansicht");
                        q.remove(crate::ebenenbild::ELEMENT);
                        q.insert(crate::ebenenbild::ELEMENT, format!("groesse:{kennung}"));
                        let ziel = crate::werkbank::werkbank_adresse(
                            &datei.0.get_untracked(),
                            &q,
                            crate::werkbank::Vorwahl::Bauen,
                        );
                        navigate.with_value(|n| n(&ziel, NavigateOptions::default()));
                    };
                    view! { <button type="button" class="leise" data-ohne-bereich=name on:click=geh>{w}</button> }
                })
                .collect_view();
            Some(view! {
                <p class="rest unschaerfe-ohne-bereich" data-unschaerfe-ohne-bereich="">
                    "Unsicher, aber ohne Bereich (tragen nichts zum Band bei): " {knoepfe}
                </p>
            })
        })
    })
    .into_any()
}
