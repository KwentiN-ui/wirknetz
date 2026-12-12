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
        .map(|(g, x)| {
            t!(
                format!("{} bei {}", wort(v, g), wert(v, g, *x)),
                format!("{} at {}", wort(v, g), wert(v, g, *x))
            )
        })
        .collect();
    match teile.as_slice() {
        [] => t!("an keiner bestimmten Stelle", "at no particular point").to_owned(),
        [eins] => eins.clone(),
        [vorn @ .., letzt] => t!(
            format!("{} und {letzt}", vorn.join(", ")),
            format!("{} and {letzt}", vorn.join(", "))
        ),
    }
}

/// Wie das Band gefunden ist, in Worten (Tooltip am Band).
pub(crate) fn guete_satz(band: &Zielband, alle: &Kastenbaender) -> String {
    let mut s = if band.sicher() {
        t!(
            "Beide Enden liegen an Ecken des Bereichs; alle Ecken sind gerechnet.",
            "Both ends lie at corners of the range; all corners are computed."
        )
        .to_owned()
    } else {
        let starts = [&band.kleinster, &band.groesster]
            .iter()
            .filter_map(|e| match e.as_ref()?.guete {
                Kastenguete::Gesucht { starts } => Some(starts),
                Kastenguete::AlleEcken => None,
            })
            .max()
            .unwrap_or(0);
        t!(
            format!(
                "Ein Ende liegt im Inneren des Bereichs, gefunden mit einer Suche ({starts} Startpunkte); ein Wert etwas weiter draußen ist nicht ausgeschlossen."
            ),
            format!(
                "One end lies inside the range, found by a search ({starts} start points); a value somewhat further out is not ruled out."
            )
        )
    };
    if alle.abgebrochen {
        let _ = t!(
            write!(
                s,
                " Nach {} Rechnungen abgebrochen: der Streubereich ist der bisher gefundene.",
                alle.rechnungen
            ),
            write!(
                s,
                " Stopped after {} computations: the scatter range is the one found so far.",
                alle.rechnungen
            )
        );
    }
    if let Some((_, grund)) = &alle.nicht_rechenbar {
        let _ = t!(
            write!(
                s,
                " An einer Stelle des Bereichs nicht rechenbar ({grund}); der Streubereich gilt für den Rest."
            ),
            write!(
                s,
                " Not computable at one point of the range ({grund}); the scatter range holds for the rest."
            )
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
            // Gleiche Enden (die Größe hängt an keiner unsicheren): kein Band (U2).
            if (g.wert - k.wert).abs() <= 1e-9 * g.wert.abs().max(k.wert.abs()) {
                return None;
            }
            let text = t!(format!("streut {} bis {}", wert(v, &name, k.wert), wert(v, &name, g.wert)), format!("scatters {} to {}", wert(v, &name, k.wert), wert(v, &name, g.wert)));
            let titel = t!(format!(
                "Streubereich: so weit bewegt sich {}, wenn die unsicheren Größen ihren Bereich durchlaufen. Kleinster Wert bei {}, größter bei {}. {}",
                wort(v, &name),
                stelle_satz(&k.stelle, v),
                stelle_satz(&g.stelle, v),
                guete_satz(band, &u.gesamt)
            ), format!(
                "Scatter range: this far {} moves when the uncertain quantities run through their range. Smallest value at {}, largest at {}. {}",
                wort(v, &name),
                stelle_satz(&k.stelle, v),
                stelle_satz(&g.stelle, v),
                guete_satz(band, &u.gesamt)
            ));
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
        // Bis zur nächsten Änderung der Frage sagt der Kopf, wo man steht (U8).
        q.insert(AN_STELLE_SCHLUESSEL, "1".to_owned());
        let alt = q.get_all("bekannt").unwrap_or_default();
        q.remove("bekannt");
        for b in alt {
            let name = b.split_once(':').map_or(b.as_str(), |(n, _)| n);
            match s.werte.iter().find(|(g, _)| g.als_str() == name) {
                Some((g, x)) => q.insert("bekannt", format!("{g}:{}", crate::bereich::rund(*x))),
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

/// Der Satz unter einem Nachweis: "nur am Wert erfüllt: kippt, wenn …" mit Klick, der die
/// Stelle als Arbeitspunkt setzt; "erfüllt im ganzen Band" leise.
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
                        {t!(format!("erfüllt im ganzen Streubereich (schlechtestens {})", schlecht.map(zahl).unwrap_or_default()), format!("holds over the whole scatter range (worst {})", schlecht.map(zahl).unwrap_or_default()))}
                    </p>
                }
                .into_any(),
                protokoll::Bandzustand::HaeltNicht => view! {
                    <p class="nachweis-band" data-bandzustand="haelt-nicht" title=titel>
                        {t!(format!("schon am Wert nicht erfüllt; im Streubereich schlechtestens {}", schlecht.map(zahl).unwrap_or_default()), format!("fails already at the value; worst in the scatter range {}", schlecht.map(zahl).unwrap_or_default()))}
                    </p>
                }
                .into_any(),
                protokoll::Bandzustand::HaeltNurAmWert { kippt } => {
                    let satz = t!(format!("kippt, wenn {}", stelle_satz(kippt, &u.verzeichnis)), format!("tips when {}", stelle_satz(kippt, &u.verzeichnis)));
                    let kippt = kippt.clone();
                    let gehe = gehe.clone();
                    // Liegt dort ein Katalogwert zwischen den Zeilen, gibt es keinen Sprung.
                    let teil = if kippt.anspringbar() {
                        view! {
                            <button type="button" class="link" data-zur-stelle="" title=t!("Diese Werte in die Frage übernehmen (Zurück im Browser führt zurück)", "Take these values into the question (Back in the browser returns)")
                                on:click=move |_| gehe(&kippt)>{satz}</button>
                        }
                        .into_any()
                    } else {
                        view! { <span data-zur-stelle-nicht="" title=t!("Ein Katalogwert liegt dort zwischen den Zeilen des Katalogs; als gewöhnliche Frage lässt sich das nicht stellen.", "A catalog value lies there between the catalog's rows; it cannot be asked as an ordinary question.")>{satz}</span> }
                            .into_any()
                    };
                    view! {
                        <p class="nachweis-band nur-am-wert" data-bandzustand="nur-am-wert" title=titel>
                            <b>{t!("erfüllt am eingetragenen Wert, nicht im ganzen Streubereich: ", "holds at the entered value, not over the whole scatter range: ")}</b>
                            {teil}
                            {schlecht.map(|x| t!(format!(" (dort {})", zahl(x)), format!(" (there {})", zahl(x))))}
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
                        fokus_auf_bereich(20);
                    };
                    view! { <button type="button" class="leise" data-ohne-bereich=name on:click=geh>{w}</button> }
                })
                .collect_view();
            Some(view! {
                <p class="rest unschaerfe-ohne-bereich" data-unschaerfe-ohne-bereich="">
                    {t!("Unsicher, aber ohne Bereich mit beiden Grenzen (tragen nichts zur Streuung bei): ", "Uncertain, but without a range with both limits (add nothing to the scatter): ")} {knoepfe}
                </p>
            })
        })
    })
    .into_any()
}

/// Wessen Unschärfe die Spalte „Anteil“ im Einfluss zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Anteilsziel {
    /// Eine gesuchte Größe.
    Gesucht(GroesseName),
    /// Ein Nachweis.
    Nachweis(BlockName),
}

fn breite(b: &Zielband) -> Option<f64> {
    Some(b.groesster.as_ref()?.wert - b.kleinster.as_ref()?.wert)
}

fn band_von<'a>(k: &'a Kastenbaender, ziel: &Anteilsziel) -> Option<&'a Zielband> {
    match ziel {
        Anteilsziel::Gesucht(g) => k.gesucht(g),
        Anteilsziel::Nachweis(n) => k.nachweis(n),
    }
}

/// Je unsicherer Größe ihr Anteil an der Breite des Bands von `ziel`: die Breite, wenn nur
/// sie läuft, geteilt durch die Breite, wenn alle laufen. Mit nur einer unsicheren Größe
/// trägt sie alles.
pub(crate) fn anteile(u: &Unschaerfeantwort, ziel: &Anteilsziel) -> Vec<(GroesseName, f64)> {
    let Some(gesamt) = band_von(&u.gesamt, ziel).and_then(breite) else {
        return Vec::new();
    };
    if gesamt <= 0.0 {
        return Vec::new();
    }
    if u.einzeln.is_empty() {
        return u
            .gesamt
            .kasten
            .iter()
            .map(|(g, _, _)| (g.clone(), 1.0))
            .collect();
    }
    u.einzeln
        .iter()
        .filter_map(|(g, k)| {
            let b = band_von(k, ziel).and_then(breite)?;
            Some((g.clone(), (b / gesamt).clamp(0.0, 1.0)))
        })
        .collect()
}

/// Schlüssel der Adresse: Schlauch im Verlauf an (`1`).
pub(crate) const SCHLAUCH_SCHLUESSEL: &str = "schlauch";
/// So viele Stellen hat ein Schlauch (gleichmäßig aus den Punkten des Verlaufs).
const SCHLAUCH_STELLEN: usize = 13;

/// Der Schlauch um den gezeigten Verlauf: erst beim Einschalten gerechnet.
#[derive(Clone, Copy)]
pub(crate) struct Schlauchstand {
    /// Letzter Schlauch; bleibt blass stehen, solange der neue rechnet.
    pub(crate) antwort: RwSignal<Option<protokoll::Schlauchantwort>>,
    /// Ein neuer Schlauch rechnet.
    pub(crate) rechnet: RwSignal<bool>,
    /// Fehler, in Worten.
    pub(crate) fehler: RwSignal<Option<String>>,
    /// Der Schalter steht in der Adresse.
    pub(crate) an: Memo<bool>,
}

impl Schlauchstand {
    /// Stellt den Stand bereit; rechnet nach, wenn der Schalter an ist und ein neuer
    /// Verlauf eintrifft (nur im Browser).
    pub(crate) fn bereitstellen(erkunden: Erkunden) {
        let abfrage = use_query_map();
        let an = Memo::new(move |_| abfrage.with(|q| q.get_str(SCHLAUCH_SCHLUESSEL) == Some("1")));
        let st = Self {
            antwort: RwSignal::new(None),
            rechnet: RwSignal::new(false),
            fehler: RwSignal::new(None),
            an,
        };
        provide_context(st);
        let auftrag = StoredValue::new(0_u32);
        Effect::new(move |_| {
            let an = an.get();
            let verlauf = erkunden.letzter_verlauf.with(|v| {
                v.as_ref().map(|v| {
                    let n = v.punkte.len();
                    let stellen: Vec<f64> = (0..SCHLAUCH_STELLEN.min(n))
                        .filter_map(|i| {
                            let j = if SCHLAUCH_STELLEN.min(n) > 1 {
                                i * (n - 1) / (SCHLAUCH_STELLEN.min(n) - 1)
                            } else {
                                0
                            };
                            v.punkte.get(j).map(|p| p.x)
                        })
                        .collect();
                    (v.ueber.clone(), stellen)
                })
            });
            auftrag.update_value(|n| *n += 1);
            let nr = auftrag.get_value();
            let (Some((ueber, stellen)), true) = (verlauf, an) else {
                st.rechnet.set(false);
                return;
            };
            let Some(frage) = erkunden.gueltige_frage.get_value() else {
                return;
            };
            st.rechnet.set(true);
            set_timeout(
                move || {
                    if auftrag.try_get_value() != Some(nr) {
                        return;
                    }
                    leptos::task::spawn_local(async move {
                        let r = api::schlauch_rechnen(protokoll::SchlauchAnfrage {
                            frage,
                            ueber,
                            stellen,
                        })
                        .await;
                        if auftrag.try_get_value() != Some(nr) {
                            return;
                        }
                        match r {
                            Ok(Ok(s)) => {
                                let _ = st.antwort.try_set(Some(s));
                                let _ = st.fehler.try_set(None);
                            }
                            Ok(Err(f)) => {
                                let _ = st.fehler.try_set(Some(f.to_string()));
                            }
                            Err(f) => {
                                let _ = st.fehler.try_set(Some(f.to_string()));
                            }
                        }
                        let _ = st.rechnet.try_set(false);
                    });
                },
                std::time::Duration::from_millis(RUHE_MS),
            );
        });
    }

    /// Je Stelle `(x, kleinster, größter)` der gesuchten Größe `g` über `ueber`.
    pub(crate) fn band(&self, ueber: &GroesseName, g: &GroesseName) -> Vec<(f64, f64, f64)> {
        self.antwort.with(|s| {
            s.as_ref()
                .filter(|s| s.ueber == *ueber)
                .map(|s| {
                    s.punkte
                        .iter()
                        .filter_map(|(x, k)| {
                            let b = k.gesucht(g)?;
                            Some((*x, b.kleinster.as_ref()?.wert, b.groesster.as_ref()?.wert))
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
    }
}

/// Schalter „Schlauch“ im Kopf des Verlaufs: nur, wenn die Antwort unsichere Größen mit
/// Bereich hat. Der Zustand steht in der Adresse.
impl Schlauchstand {
    /// Größte halbe Breite des Schlauchs relativ zum Wert am jeweiligen Punkt, über alle
    /// Punkte und gesuchten Größen; `None` ohne Schlauch.
    fn breite(self) -> Option<f64> {
        self.antwort.with(|a| {
            a.as_ref()?
                .punkte
                .iter()
                .flat_map(|(_, k)| k.gesucht.iter())
                .filter_map(|(_, b)| {
                    let (lo, hi) = (b.kleinster.as_ref()?.wert, b.groesster.as_ref()?.wert);
                    let mitte = b.am_wert.unwrap_or(0.5 * (lo + hi)).abs();
                    (mitte > 0.0).then(|| (hi - lo).abs() / (2.0 * mitte))
                })
                .filter(|x| x.is_finite())
                .reduce(f64::max)
        })
    }
}

#[component]
pub(crate) fn SchlauchSchalter() -> impl IntoView {
    let (Some(u), Some(s)) = (
        use_context::<Unschaerfestand>(),
        use_context::<Schlauchstand>(),
    ) else {
        return ().into_any();
    };
    let abfrage = use_query_map();
    let ort = use_location();
    let navigate = StoredValue::new(use_navigate());
    let umschalten = move |_| {
        let mut q = abfrage.get_untracked();
        if s.an.get_untracked() {
            q.remove(SCHLAUCH_SCHLUESSEL);
        } else {
            q.insert(SCHLAUCH_SCHLUESSEL, "1".to_owned());
        }
        let ziel = format!("{}{}", ort.pathname.get_untracked(), q.to_query_string());
        navigate.with_value(|n| {
            n(
                &ziel,
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        });
    };
    (move || {
        let da = u
            .antwort
            .with(|a| a.as_ref().is_some_and(|a| !a.gesamt.kasten.is_empty()));
        da.then(|| {
            view! {
                " "
                <button type="button" class="schlauch-schalter" data-schlauch="" class:an=move || s.an.get()
                    aria-pressed=move || if s.an.get() { "true" } else { "false" }
                    title=t!("Streubereich um jede Kurve: wie weit sie sich bewegt, wenn die unsicheren Größen ihren Bereich durchlaufen (wird beim Einschalten gerechnet)", "Scatter range around every curve: how far it moves when the uncertain quantities run through their range (computed when switched on)")
                    on:click=umschalten>{t!("Streubereich", "Scatter range")}</button>
                {move || (s.an.get() && s.rechnet.get()).then(|| view! { <span class="rest schlauch-rechnet" data-schlauch-rechnet="">{t!(" rechnet den Streubereich …", " computing the scatter range …")}</span> })}
                // Auf einer Achse über Zehnerpotenzen sieht man wenige Prozent kaum: die
                // Breite als Zahl (S1).
                {move || (s.an.get() && !s.rechnet.get()).then(|| s.breite()).flatten().map(|p| view! {
                    <span class="rest schlauch-breite" data-schlauch-breite=format!("{p:.4}")>
                        {t!(format!(" bis ±{} % um die Kurve", crate::format::kurz(p * 100.0)), format!(" up to ±{} % around the curve", crate::format::kurz(p * 100.0)))}
                    </span>
                })}
                {move || s.fehler.get().filter(|_| s.an.get()).map(|f| view! { <span class="rest">{t!(format!(" Streubereich: {f}"), format!(" Scatter range: {f}"))}</span> })}
            }
        })
    })
    .into_any()
}

/// Schlüssel der Adresse: die Frage steht an der schlechtesten Stelle des Streubereichs
/// (nach „kippt, wenn …“). Ändert sich die Frage, fällt er weg.
pub(crate) const AN_STELLE_SCHLUESSEL: &str = "an_stelle";

/// Ein Wort im Kopf nach dem Sprung an die schlechteste Stelle (U8).
#[component]
pub(crate) fn AnStelle() -> impl IntoView {
    let abfrage = use_query_map();
    move || {
        abfrage
            .with(|q| q.get_str(AN_STELLE_SCHLUESSEL).is_some())
            .then(|| view! {
                <span class="kopf-an-stelle" data-an-stelle="" title=t!("Die unsicheren Größen stehen auf den Werten, an denen der Nachweis kippt. Zurück im Browser führt zur Frage davor.", "The uncertain quantities are set to the values at which the check tips. Back in the browser returns to the question before.")>
                    {t!("an der schlechtesten Stelle des Streubereichs", "at the worst point of the scatter range")}
                </span>
            })
    }
}

/// „(bis 102 %)“ neben der Auslastung eines Nachweises, wenn sein Band weiter reicht (U6).
#[component]
pub(crate) fn NachweisBis(name: BlockName) -> impl IntoView {
    let st = use_context::<Unschaerfestand>();
    move || {
        let st = st?;
        st.antwort.with(|u| {
            let b = u.as_ref()?.gesamt.nachweis(&name)?;
            let s = b.schlechtestes()?.wert;
            let am = b.am_wert?;
            if (s - am).abs() < 5e-4 {
                return None;
            }
            let text = match b.mass {
                Zielmass::Auslastung => t!(
                    format!(" (bis {} %)", crate::format::kurz(s * 100.0)),
                    format!(" (up to {} %)", crate::format::kurz(s * 100.0))
                ),
                Zielmass::Abstand | Zielmass::Wert => t!(
                    format!(" (bis {})", crate::format::kurz(s)),
                    format!(" (up to {})", crate::format::kurz(s))
                ),
            };
            Some(view! { <span class="nachweis-bis" data-nachweis-bis="">{text}</span> })
        })
    }
}

/// Setzt den Fokus in das Feld Bereich der Eigenschaften, sobald es da ist (U5); versucht
/// es `noch` Mal im Abstand von 100 ms.
fn fokus_auf_bereich(noch: u32) {
    use web_sys::wasm_bindgen::JsCast as _;
    let feld = document()
        .query_selector("[data-bearbeiten=groesse] input[data-feld=bereich]")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok());
    match feld {
        Some(f) => {
            let _ = f.focus();
        }
        None if noch > 0 => set_timeout(
            move || fokus_auf_bereich(noch - 1),
            std::time::Duration::from_millis(100),
        ),
        None => {}
    }
}
