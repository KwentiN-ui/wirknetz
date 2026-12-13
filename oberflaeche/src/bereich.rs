//! Frage über einen Bereich (Scheibe 6, Teil C): Bekannte Größen durchlaufen eine Spanne
//! von … bis …; die Antwort nennt je gesuchter Größe kleinsten und größten Wert und je
//! Nachweis die schlechteste Stelle, mit „dorthin“ in die gewöhnliche Frage an dieser
//! Stelle. Wie die Unschärfe wird sie nach der Antwort nachgeladen und hält sie nie auf;
//! die übrigen Werkzeuge rechnen am Arbeitswert.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};
use protokoll::{
    BereichAnfrage, Bereichsantwort, BlockName, Frage, GroesseName, Kastenextrem, Kastenstelle,
    Zielband, Zielmass,
};

use crate::api;
use crate::erkunden::Erkunden;
use crate::unschaerfe::{guete_satz, stelle_satz};

/// Die Antwort über die Bereiche zur letzten gültigen Antwort.
#[derive(Clone, Copy)]
pub(crate) struct Bereichsstand {
    /// Letzte Antwort; bleibt stehen (blass), solange die neue rechnet.
    pub(crate) antwort: RwSignal<Option<Bereichsantwort>>,
    /// Die Antwort gehört nicht zur gezeigten Frage, oder sie rechnet.
    pub(crate) veraltet: RwSignal<bool>,
    /// Fehler der letzten Rechnung, in Worten.
    pub(crate) fehler: RwSignal<Option<String>>,
    /// Die Frage hat Größen über einem Bereich.
    pub(crate) aktiv: RwSignal<bool>,
}

/// Wartezeit nach der letzten Antwort, bevor über den Bereich gerechnet wird.
const RUHE_MS: u64 = 300;

/// Schlüssel der Adresse: die Frage steht an der schlechtesten Stelle eines Bereichs
/// (nach „dorthin“). Ändert sich die Frage, fällt er weg.
pub(crate) const DORT_SCHLUESSEL: &str = "dort";

impl Bereichsstand {
    /// Stellt den Stand bereit und rechnet nach jeder neuen gültigen Antwort einer Frage
    /// mit Bereichen nach (nur im Browser).
    pub(crate) fn bereitstellen(erkunden: Erkunden) {
        let st = Self {
            antwort: RwSignal::new(None),
            veraltet: RwSignal::new(false),
            fehler: RwSignal::new(None),
            aktiv: RwSignal::new(false),
        };
        provide_context(st);
        let auftrag = StoredValue::new(0_u32);
        Effect::new(move |_| {
            let frage = erkunden.letzte_antwort.with(|a| {
                a.as_ref()?;
                erkunden
                    .gueltige_frage
                    .get_value()
                    .filter(|f: &Frage| !f.bereiche.is_empty())
            });
            auftrag.update_value(|n| *n += 1);
            let nr = auftrag.get_value();
            let Some(frage) = frage else {
                st.antwort.set(None);
                st.veraltet.set(false);
                st.fehler.set(None);
                st.aktiv.set(false);
                return;
            };
            st.aktiv.set(true);
            st.veraltet.set(true);
            set_timeout(
                move || {
                    if auftrag.try_get_value() != Some(nr) {
                        return;
                    }
                    leptos::task::spawn_local(async move {
                        let r = api::bereich_rechnen(BereichAnfrage { frage }).await;
                        if auftrag.try_get_value() != Some(nr) {
                            return;
                        }
                        match r {
                            Ok(Ok(a)) => {
                                let _ = st.antwort.try_set(Some(a));
                                let _ = st.fehler.try_set(None);
                            }
                            Ok(Err(f)) => {
                                let _ = st.antwort.try_set(None);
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
fn wert(a: &Bereichsantwort, g: &GroesseName, x: f64) -> String {
    let info = a.verzeichnis.groesse(g);
    crate::teile::mit_einheit(
        crate::teile::gezeigt(x, info),
        info.map_or("", |i| i.einheit.as_str()),
    )
}

/// Beschreibung, sonst Formelzeichen.
fn wort(a: &Bereichsantwort, g: &GroesseName) -> String {
    a.verzeichnis
        .groesse(g)
        .map(|i| i.beschreibung.clone())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| g.to_string())
}

/// Die Zahl eines Nachweises: Auslastung in Prozent, sonst der Abstand.
fn nachweiszahl(band: &Zielband, x: f64) -> String {
    match band.mass {
        Zielmass::Auslastung => format!("{} %", crate::format::kurz(x * 100.0)),
        Zielmass::Abstand | Zielmass::Wert => crate::format::kurz(x),
    }
}

/// Ob ein Nachweis an einem Wert hält.
fn haelt_bei(band: &Zielband, x: f64) -> bool {
    match band.mass {
        Zielmass::Auslastung => x <= 1.0,
        Zielmass::Abstand => x >= 0.0,
        Zielmass::Wert => true,
    }
}

/// Die schlechteste Stelle über allen Nachweisen: zuerst eine verletzte, unter mehreren
/// die mit der größten Auslastung (Abstände zählen nach ihnen).
pub(crate) fn schlechteste(a: &Bereichsantwort) -> Option<(&BlockName, &Kastenextrem)> {
    let mut beste: Option<(&BlockName, &Kastenextrem, (bool, f64))> = None;
    for (k, band) in &a.baender.nachweise {
        let Some(e) = band.schlechtestes() else {
            continue;
        };
        let rang = (
            !haelt_bei(band, e.wert),
            match band.mass {
                Zielmass::Auslastung => e.wert,
                Zielmass::Abstand | Zielmass::Wert => f64::NEG_INFINITY,
            },
        );
        if beste.as_ref().is_none_or(|(_, _, r)| rang > *r) {
            beste = Some((k.name(), e, rang));
        }
    }
    beste.map(|(n, e, _)| (n, e))
}

/// Setzt die Werte einer Stelle als bekannte Werte und nimmt alle Bereiche aus der Frage:
/// die gewöhnliche Frage an dieser Stelle, als neuer Eintrag im Verlauf des Browsers.
fn dorthin() -> impl Fn(&Kastenstelle) + Clone + 'static {
    let abfrage = use_query_map();
    let ort = use_location();
    let navigate = StoredValue::new(use_navigate());
    move |s: &Kastenstelle| {
        let mut q = abfrage.get_untracked();
        q.remove(protokoll::BEREICH_SCHLUESSEL);
        q.insert(DORT_SCHLUESSEL, "1".to_owned());
        let alt = q.get_all("bekannt").unwrap_or_default();
        q.remove("bekannt");
        for b in alt {
            let name = b.split_once(':').map_or(b.as_str(), |(n, _)| n);
            match s.werte.iter().find(|(g, _)| g.als_str() == name) {
                Some((g, x)) => q.insert("bekannt", format!("{g}:{}", rund(*x))),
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

/// Ein Wert einer Stelle für die Frage: sechs geltende Stellen (C7), Punkt als Dezimal-
/// zeichen.
pub(crate) fn rund(x: f64) -> String {
    let r: f64 = format!("{x:.5e}").parse().unwrap_or(x);
    format!("{r}")
}

/// Alle Werte einer Stelle („Nutzlast bei 12,5 t und Spannweite bei 25 m“).
fn alle_werte(s: &Kastenstelle, a: &Bereichsantwort) -> String {
    let alle = Kastenstelle {
        werte: s.werte.clone(),
        wirkende: s.werte.iter().map(|(g, _)| g.clone()).collect(),
        katalogwerte: s.katalogwerte.clone(),
    };
    stelle_satz(&alle, &a.verzeichnis)
}

/// Knopf „dorthin“; an einer Stelle, an der eine Katalogspalte zwischen den Zeilen liegt,
/// nur ein Satz: Der Text kennt dafür keine Schreibweise.
fn sprung(
    s: &Kastenstelle,
    kennung: &str,
    titel: String,
    gehe: impl Fn(&Kastenstelle) + Clone + 'static,
) -> AnyView {
    // An keiner bestimmten Stelle (keine Größe wirkt): kein Sprung (R2).
    if s.wirkende.is_empty() {
        return ().into_any();
    }
    if s.anspringbar() {
        let s = s.clone();
        view! {
            <button type="button" class="leise" data-dorthin=kennung.to_owned() title=titel on:click=move |_| gehe(&s)>{t!("dorthin", "go there")}</button>
        }
        .into_any()
    } else {
        view! {
            <span class="rest" data-dorthin-nicht="" title=t!("Ein Katalogwert liegt dort zwischen den Zeilen des Katalogs; als gewöhnliche Frage lässt sich das nicht stellen.", "A catalog value lies there between the catalog's rows; it cannot be asked as an ordinary question.")>
                {t!("(Katalogwert zwischen den Zeilen, kein Sprung)", "(catalog value between rows, no jump)")}
            </span>
        }
        .into_any()
    }
}

/// Kopfzeile der Frage über einen Bereich: welche Größen welche Spanne durchlaufen, ob
/// noch gerechnet wird, und wo die schlechteste Stelle liegt.
#[component]
pub(crate) fn BereichKopf() -> impl IntoView {
    let Some(st) = use_context::<Bereichsstand>() else {
        return ().into_any();
    };
    let gehe = dorthin();
    (move || {
        if !st.aktiv.get() {
            return None;
        }
        if let Some(f) = st.fehler.get() {
            return Some(
                view! {
                    <p class="bereich-kopf fehler-satz" data-bereich-kopf="fehler">
                        {t!(format!("Über den Bereich nicht rechenbar: {f}"), format!("Not computable over the range: {f}"))}
                    </p>
                }
                .into_any(),
            );
        }
        st.antwort.with(|a| {
            let Some(a) = a.as_ref() else {
                return Some(
                    view! { <p class="bereich-kopf rest" data-bereich-kopf="rechnet">{t!("rechnet über den Bereich …", "computing over the range …")}</p> }
                        .into_any(),
                );
            };
            let spannen: Vec<String> = a
                .baender
                .kasten
                .iter()
                .map(|(g, von, bis)| format!("{} {} … {}", wort(a, g), wert(a, g, *von), wert(a, g, *bis)))
                .collect();
            let schlecht = schlechteste(a).map(|(n, e)| {
                let band = a.baender.nachweis(n);
                let haelt = band.is_none_or(|b| haelt_bei(b, e.wert));
                let zahl = band.map(|b| nachweiszahl(b, e.wert)).unwrap_or_default();
                let s = e.stelle.clone();
                let gehe = gehe.clone();
                let titel = t!(format!(
                    "{} — {}. Klick: die gewöhnliche Frage an dieser Stelle (Zurück im Browser führt zurück).",
                    alle_werte(&e.stelle, a),
                    band.map(|b| guete_satz(b, &a.baender)).unwrap_or_default()
                ), format!(
                    "{} — {}. Click: the ordinary question at this point (Back in the browser returns).",
                    alle_werte(&e.stelle, a),
                    band.map(|b| guete_satz(b, &a.baender)).unwrap_or_default()
                ));
                view! {
                    <span class="bereich-schlechteste" class:verletzt=!haelt>
                        {t!(format!("Im ganzen Bereich: {n} {} {zahl} an der schlechtesten Stelle ({})", if haelt { t!("erfüllt, mit", "holds, with") } else { t!("nicht erfüllt:", "fails:") }, stelle_satz(&e.stelle, &a.verzeichnis)), format!("Over the whole range: {n} {} {zahl} at the worst point ({})", if haelt { t!("erfüllt, mit", "holds, with") } else { t!("nicht erfüllt:", "fails:") }, stelle_satz(&e.stelle, &a.verzeichnis)))}
                    </span>
                    " "
                    {sprung(&s, "kopf", titel, gehe)}
                }
            });
            // Unsichere Größen streuen an jeder Stelle des Bereichs noch dazu (C2).
            let streut = use_context::<crate::unschaerfe::Unschaerfestand>().is_some_and(|u| {
                u.antwort
                    .with(|a| a.as_ref().is_some_and(|a| !a.gesamt.kasten.is_empty()))
            });
            Some(
                view! {
                    <div class="bereich-kopf" class:veraltet=move || st.veraltet.get() data-bereich-kopf="">
                        <p class="bereich-urteil">{schlecht}</p>
                        <p class="rest">
                            {t!("über Bereich: ", "over range: ")} {spannen.join(", ")}
                            {t!("; die Zahlen oben gelten am Arbeitswert.", "; the numbers above hold at the working value.")}
                            {streut.then_some(t!(" Die Streuung der unsicheren Größen kommt an jeder Stelle noch dazu; die schlechteste Stelle sagt, wo sie am meisten kostet.", " The scatter of the uncertain quantities adds at every point; the worst point tells where it costs most."))}
                        </p>
                    </div>
                }
                .into_any(),
            )
        })
    })
    .into_any()
}

/// „von … bis …“ einer gesuchten Größe über den Bereich, im Ergebniskopf.
#[component]
pub(crate) fn KopfVonBis(name: GroesseName) -> impl IntoView {
    let Some(st) = use_context::<Bereichsstand>() else {
        return ().into_any();
    };
    (move || {
        st.antwort.with(|a| {
            let a = a.as_ref()?;
            let band = a.baender.gesucht(&name)?;
            let (k, g) = (band.kleinster.as_ref()?, band.groesster.as_ref()?);
            // Gleiche Enden (hängt an keiner Größe des Bereichs): nichts zeigen (R3).
            if (g.wert - k.wert).abs() <= 1e-9 * g.wert.abs().max(k.wert.abs()) {
                return None;
            }
            let titel = t!(format!(
                "Über den Bereich: kleinster Wert bei {}, größter bei {}. {}",
                stelle_satz(&k.stelle, &a.verzeichnis),
                stelle_satz(&g.stelle, &a.verzeichnis),
                guete_satz(band, &a.baender)
            ), format!(
                "Over the range: smallest value at {}, largest at {}. {}",
                stelle_satz(&k.stelle, &a.verzeichnis),
                stelle_satz(&g.stelle, &a.verzeichnis),
                guete_satz(band, &a.baender)
            ));
            Some(view! {
                <span class="kopf-von-bis" class:veraltet=move || st.veraltet.get() class:unsicher=!band.sicher() title=titel
                    data-von=k.wert.to_string() data-bis=g.wert.to_string()>
                    {t!(format!("im Bereich {} bis {}", wert(a, &name, k.wert), wert(a, &name, g.wert)), format!("in the range {} to {}", wert(a, &name, k.wert), wert(a, &name, g.wert)))}
                </span>
            })
        })
    })
    .into_any()
}

/// Der Satz unter einem Nachweis: wo er über dem Bereich am schlechtesten steht, mit
/// „dorthin“.
#[component]
pub(crate) fn NachweisStelle(name: BlockName) -> impl IntoView {
    let Some(st) = use_context::<Bereichsstand>() else {
        return ().into_any();
    };
    let gehe = dorthin();
    (move || {
        st.antwort.with(|a| {
            let a = a.as_ref()?;
            let band = a.baender.nachweis(&name)?;
            let e = band.schlechtestes()?;
            let haelt = haelt_bei(band, e.wert);
            let titel = format!(
                "{}. {}",
                alle_werte(&e.stelle, a),
                guete_satz(band, &a.baender)
            );
            let satz = if haelt {
                t!(format!(
                    "erfüllt im ganzen Bereich; am schlechtesten {} ({})",
                    nachweiszahl(band, e.wert),
                    stelle_satz(&e.stelle, &a.verzeichnis)
                ), format!(
                    "holds over the whole range; worst {} ({})",
                    nachweiszahl(band, e.wert),
                    stelle_satz(&e.stelle, &a.verzeichnis)
                ))
            } else {
                t!(format!(
                    "nicht im ganzen Bereich erfüllt: am schlechtesten {} ({})",
                    nachweiszahl(band, e.wert),
                    stelle_satz(&e.stelle, &a.verzeichnis)
                ), format!(
                    "does not hold over the whole range: worst {} ({})",
                    nachweiszahl(band, e.wert),
                    stelle_satz(&e.stelle, &a.verzeichnis)
                ))
            };
            let s = e.stelle.clone();
            let gehe = gehe.clone();
            let knopf = sprung(
                &s,
                &name.to_string(),
                t!("Die gewöhnliche Frage an dieser Stelle öffnen (Zurück im Browser führt zurück)", "Open the ordinary question at this point (Back in the browser returns)").to_owned(),
                gehe,
            );
            Some(view! {
                <p class="nachweis-bereich" class:verletzt=!haelt class:veraltet=move || st.veraltet.get()
                    data-nachweis-bereich=if haelt { "haelt" } else { "verletzt" } title=titel>
                    {satz} " " {knopf}
                </p>
            })
        })
    })
    .into_any()
}

/// Ob ein Nachweis über dem Bereich hält und sein schlechtester Wert als Text (für den
/// Knoten im Bild, C1); `None` ohne Frage über einen Bereich.
pub(crate) fn nachweis_im_bereich(name: &BlockName) -> Option<(bool, String)> {
    let st = use_context::<Bereichsstand>()?;
    st.antwort
        .try_with(|a| {
            let band = a.as_ref()?.baender.nachweis(name)?;
            let e = band.schlechtestes()?;
            Some((haelt_bei(band, e.wert), nachweiszahl(band, e.wert)))
        })
        .flatten()
}

/// Ein Wort im Kopf nach „dorthin“.
#[component]
pub(crate) fn Dort() -> impl IntoView {
    let abfrage = use_query_map();
    move || {
        abfrage
            .with(|q| q.get_str(DORT_SCHLUESSEL).is_some())
            .then(|| view! {
                <span class="kopf-an-stelle" data-dort="" title=t!("Die Größen des Bereichs stehen auf den Werten der schlechtesten Stelle. Zurück im Browser führt zur Frage über den Bereich.", "The range quantities are set to the values of the worst point. Back in the browser returns to the question over the range.")>
                    {t!("an der schlechtesten Stelle des Bereichs", "at the worst point of the range")}
                </span>
            })
    }
}

/// Im Verlauf über einer Größe des Bereichs: die Spanne als Fläche und die schlechteste
/// Stelle als Marke. `px` rechnet einen Wert der x-Achse in Bildpunkte.
pub(crate) fn verlauf_bereich<P>(
    ueber: &GroesseName,
    px: P,
    oben: f64,
    unten: f64,
) -> impl IntoView + use<P>
where
    P: Fn(f64) -> f64 + Send + Sync + 'static,
{
    let st = use_context::<Bereichsstand>();
    let ueber = ueber.clone();
    move || {
        let st = st?;
        st.antwort.with(|a| {
            let a = a.as_ref()?;
            let (_, von, bis) = a.baender.kasten.iter().find(|(g, _, _)| *g == ueber)?;
            let (x1, x2) = (px(*von), px(*bis));
            let marke = schlechteste(a).and_then(|(n, e)| {
                let x = e.stelle.werte.iter().find(|(g, _)| *g == ueber)?.1;
                let p = px(x);
                Some(view! {
                    <line class="bereich-marke" data-bereich-marke=x.to_string() x1=p x2=p y1=oben y2=unten>
                        <title>{t!(format!("schlechteste Stelle ({n}) bei {}", wert(a, &ueber, x)), format!("worst point ({n}) at {}", wert(a, &ueber, x)))}</title>
                    </line>
                })
            });
            Some(view! {
                <rect class="bereich-flaeche" data-bereich-flaeche="" x=x1.min(x2) y=oben width=(x2 - x1).abs() height=unten - oben>
                    <title>{t!(format!("Bereich der Frage: {} … {}", wert(a, &ueber, *von), wert(a, &ueber, *bis)), format!("Range of the question: {} … {}", wert(a, &ueber, *von), wert(a, &ueber, *bis)))}</title>
                </rect>
                {marke}
            })
        })
    }
}
