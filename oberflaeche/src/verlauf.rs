//! Verlauf einer Zeile "über x" der Ergebnistabelle: Bild mit logarithmischen Achsen für
//! positive Größen und linearen für Größen mit Vorzeichen, darunter die Zahlen. Die Wahl
//! steht im Abfrageteil der Adresse (`verlauf=gesucht:über`), die Spanne wahlweise daneben
//! (`faktoren=0.99:1.01` oder `werte=-0.5:0`).

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Abstand, AmRand, FAKTOREN_SCHLUESSEL, Fallwechsel, FrageFehler, GroesseName, Kreuzung,
    ModellName, Nachweiswert, Rand, Richtung, Spanne, Stelle, Tragweitengrenze, VERLAUF_SCHLUESSEL,
    VerlaufAntwort, VerlaufEnde, VerlaufWahl, Verzeichnis, WERTE_SCHLUESSEL, Wertart,
};

use crate::achsen;
use crate::erkunden::Erkunden;
use crate::format::{self, knapp, kurz, spalte, zahl};
use crate::teile::{FehlerMeldung, Meldung, MeldungArt};

/// Antwort auf die Verlaufsanfrage, wie der Server sie liefert.
pub(crate) type Verlaufsergebnis =
    Option<Result<Result<VerlaufAntwort, FrageFehler>, ServerFnError>>;

/// Die Wahl der Adresse und der Verlauf dazu; die Arbeitsseite stellt beides bereit.
#[derive(Clone, Copy)]
pub(crate) struct VerlaufStand {
    pub(crate) wahl: Memo<Option<VerlaufWahl>>,
    pub(crate) ergebnis: Resource<Verlaufsergebnis>,
}

/// Adresse der Arbeitsseite mit der gegebenen Wahl (oder ohne Wahl), sonst unverändert.
/// Eine neue Wahl beginnt ohne Spanne.
pub(crate) fn adresse_mit(
    modell: &ModellName,
    abfrage: &ParamsMap,
    wahl: Option<&VerlaufWahl>,
) -> String {
    let mut abfrage = abfrage.clone();
    let gleich =
        wahl.is_some_and(|w| abfrage.get_str(VERLAUF_SCHLUESSEL) == Some(w.als_wert().as_str()));
    abfrage.remove(VERLAUF_SCHLUESSEL);
    if !gleich {
        abfrage.remove(FAKTOREN_SCHLUESSEL);
        abfrage.remove(WERTE_SCHLUESSEL);
    }
    if let Some(w) = wahl {
        abfrage.insert(VERLAUF_SCHLUESSEL, w.als_wert());
    }
    format!(
        "{}{}",
        crate::werkbank::modell_pfad(modell),
        abfrage.to_query_string()
    )
}

/// Spanne des Verlaufs aus dem Abfrageteil; Faktoren vor Werten.
#[must_use]
pub(crate) fn spanne_aus(abfrage: &ParamsMap) -> Option<Spanne> {
    [FAKTOREN_SCHLUESSEL, WERTE_SCHLUESSEL]
        .into_iter()
        .find_map(|k| Spanne::aus_abfrage(k, abfrage.get_str(k)?))
}

/// Adresse der Arbeitsseite mit dieser Spanne statt der bisherigen.
fn adresse_spanne(modell: &ModellName, abfrage: &ParamsMap, spanne: &Spanne) -> String {
    let mut abfrage = abfrage.clone();
    abfrage.remove(FAKTOREN_SCHLUESSEL);
    abfrage.remove(WERTE_SCHLUESSEL);
    let (k, w) = spanne.als_abfrage();
    abfrage.insert(k, w);
    format!(
        "{}{}",
        crate::werkbank::modell_pfad(modell),
        abfrage.to_query_string()
    )
}

/// Ziehen des Arbeitspunkts: der gezeigte Punkt während der Geste und die Lage des
/// zuletzt gezeichneten Bilds.
///
/// Gehört zur Arbeitsseite, nicht zum Bild: jede neue Antwort baut das Bild neu, die Geste
/// läuft weiter. Bewegung und Loslassen hört das Fenster.
#[derive(Clone, Copy)]
pub(crate) struct Zug {
    punkt: RwSignal<Option<(f64, f64)>>,
    lage: StoredValue<Option<Lage>>,
    zieht: StoredValue<bool>,
}

impl Zug {
    pub(crate) fn neu() -> Self {
        Self {
            punkt: RwSignal::new(None),
            lage: StoredValue::new(None),
            zieht: StoredValue::new(false),
        }
    }

    /// Ein Schritt der Geste an der Pixelspalte `px` des Bilds.
    fn bewege(self, erkunden: Erkunden, px: f64, ende: bool) {
        let Some((ueber, (x, y))) = self.lage.with_value(|l| {
            l.as_ref()
                .and_then(|l| Some((l.ueber.clone(), l.punkt(px)?)))
        }) else {
            return;
        };
        self.punkt.set((!ende).then_some((x, y)));
        erkunden.schritt(ueber, x, ende);
    }

    /// Nur die Marke unter dem Zeiger, ohne zu rechnen: Gesetzt wird erst beim Loslassen.
    fn zeige(self, px: f64) {
        let p = self
            .lage
            .with_value(|l| l.as_ref().and_then(|l| l.punkt(px)));
        self.punkt.set(p);
    }
}

/// Hört Bewegung und Loslassen im ganzen Fenster, solange der Arbeitspunkt gezogen wird.
/// Ein Klick (oder Loslassen nach Ziehen) setzt den Arbeitspunkt genau einmal und rechnet
/// einmal; beim Ziehen folgt nur die Marke dem Zeiger.
pub(crate) fn ziehen_verfolgen(erkunden: Erkunden) {
    let zug = erkunden.zug;
    let ziehen = move |ev: leptos::ev::PointerEvent| {
        if zug.zieht.get_value()
            && let Some(px) = spalte_im_bild(&ev, false)
        {
            zug.zeige(px);
        }
    };
    let loslassen = move |ev: leptos::ev::PointerEvent| {
        if zug.zieht.get_value() {
            zug.zieht.set_value(false);
            match spalte_im_bild(&ev, false) {
                Some(px) => zug.bewege(erkunden, px, true),
                None => zug.punkt.set(None),
            }
        }
    };
    // Mit der Seite enden auch die Hörer; sonst läsen sie verworfene Signale.
    let hoerer = [
        window_event_listener(leptos::ev::pointermove, ziehen),
        window_event_listener(leptos::ev::pointerup, loslassen),
        window_event_listener(leptos::ev::pointercancel, loslassen),
    ];
    on_cleanup(move || {
        for h in hoerer {
            h.remove();
        }
    });
}

/// Lage des gezeichneten Bilds: Abbildung der x-Achse und die Kurve, aufsteigend in x.
#[derive(Clone)]
struct Lage {
    lx: Achse,
    my: Mass,
    kurve: Vec<(f64, f64)>,
    ueber: GroesseName,
    /// Über einer Größe mit Wertemenge rastet der Punkt auf die Werte der Kurve.
    rastet: bool,
}

impl Lage {
    /// Punkt auf der Kurve zur Pixelspalte, nie über ein Ende der Kurve hinaus.
    fn punkt(&self, px: f64) -> Option<(f64, f64)> {
        let (erster, letzter) = (self.kurve.first()?, self.kurve.last()?);
        if self.rastet {
            return self
                .kurve
                .iter()
                .min_by(|a, b| {
                    (self.lx.px(a.0) - px)
                        .abs()
                        .total_cmp(&(self.lx.px(b.0) - px).abs())
                })
                .copied();
        }
        let x = self
            .lx
            .wert(px.clamp(LINKS, BREITE - RECHTS))
            .clamp(erster.0, letzter.0);
        Some((x, auf_kurve(&self.kurve, x, self.lx.mass, self.my)?))
    }
}

/// Wert der Kurve bei x, linear zwischen Nachbarpunkten im Maß beider Achsen.
fn auf_kurve(kurve: &[(f64, f64)], stelle: f64, mx: Mass, my: Mass) -> Option<f64> {
    let rechts = kurve.partition_point(|p| p.0 < stelle);
    let links = rechts.checked_sub(1).and_then(|j| kurve.get(j));
    match (links, kurve.get(rechts)) {
        (Some(l), Some(r)) if r.0 > l.0 => {
            let anteil = (mx.hin(stelle) - mx.hin(l.0)) / (mx.hin(r.0) - mx.hin(l.0));
            Some(my.her(my.hin(l.1) + anteil * (my.hin(r.1) - my.hin(l.1))))
        }
        (_, Some(r)) => Some(r.1),
        (Some(l), None) => Some(l.1),
        (None, None) => None,
    }
}

/// Pixelspalte des Zeigers im Bild des Verlaufs; mit `nur_im_bild` `None`, wenn der Zeiger
/// nicht über dem Bild steht.
fn spalte_im_bild(ev: &leptos::ev::PointerEvent, nur_im_bild: bool) -> Option<f64> {
    use web_sys::wasm_bindgen::JsCast;
    // Mehrere Streifen teilen die x-Achse; gemessen wird am Bild unter dem Zeiger, sonst
    // am ersten.
    let ziel = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
    let unter = ziel
        .as_ref()
        .and_then(|z| z.closest("svg.verlauf-svg").ok().flatten());
    if nur_im_bild && unter.is_none() {
        return None;
    }
    let svg = match unter {
        Some(s) => s,
        None => document().query_selector("svg.verlauf-svg").ok()??,
    };
    let r = svg.get_bounding_client_rect();
    (r.width() > 0.0).then(|| (f64::from(ev.client_x()) - r.left()) * BREITE / r.width())
}

/// Verlauf als Werkzeug der Fragen-Werkbank: ein Streifen je gesuchter Größe (oder je
/// gewählter), alle über derselben x-Achse. Die x-Größe folgt der Auswahl.
#[component]
pub(crate) fn VerlaufStreifen(modell: ModellName) -> impl IntoView {
    let stand = use_context::<VerlaufStand>();
    let erkunden = use_context::<Erkunden>();
    let auswahl = use_context::<crate::auswahl::Auswahl>();
    let abfrage = use_query_map();
    // Hooks hier oben holen: das Rechnen im Suspend läuft womöglich, nachdem die Ansicht neu
    // gebaut wurde, und fände dort keinen Router mehr.
    let navigate = use_navigate();
    let Some(stand) = stand else {
        return ().into_any();
    };
    let linear = Achsenwahl::holen();
    // Nur Wahl ja/nein baut neu; ein Wechsel der x-Achse behält das Feld und zeigt die
    // alten Streifen, bis die neuen da sind.
    let gewaehlt = Memo::new(move |_| stand.wahl.with(Option::is_some));
    let ueber = move || {
        stand.wahl.with(|w| {
            w.as_ref()
                .map(|w| t!(format!("Über {}", w.ueber), format!("Over {}", w.ueber)))
        })
    };
    (move || {
        if !gewaehlt.get() {
            return view! {
                <p class="leer-hinweis">
                    {t!("Für einen Verlauf eine bekannte Größe wählen: Klick auf einen Eingang in „Einfluss“ ", "For a plot choose a known quantity: click an input in “Influence” ")}
                    {t!("oder auf den Namen einer bekannten Größe in der Frage. Alle gesuchten Größen ", "or the name of a known quantity in the question. All sought quantities ")}
                    {t!("erscheinen dann als Streifen über ihr.", "then appear as strips over it.")}
                </p>
            }
            .into_any();
        }
        let modell = modell.clone();
        let modell_zu = modell.clone();
        let navigate = navigate.clone();
        let schliessen = move || adresse_mit(&modell_zu, &abfrage.get(), None);
        let druecken = move |ev: leptos::ev::PointerEvent| {
            let Some(e) = erkunden else {
                return;
            };
            if ev.button() != 0 {
                return;
            }
            let Some(px) = spalte_im_bild(&ev, true) else {
                return;
            };
            ev.prevent_default();
            e.zug.zieht.set_value(true);
            e.zug.zeige(px);
        };
        let zug = erkunden.map_or_else(Zug::neu, |e| e.zug);
        // Als Memo: Der Verlauf kann vor der Antwort eintreffen (Wechsel aus Bauen); dann
        // zeichnet er nach, sobald die Näherung bekannt ist, aber nicht bei jedem Schritt.
        // Erst nach dem Hydrieren gefüllt (Effekte laufen nur im Browser): Ob die Antwort beim
        // Zeichnen schon da ist, hängt auf Server und Browser vom Zufall ab, die Gestalt darf
        // es nicht.
        let naeherung = RwSignal::new(Vec::<(GroesseName, String)>::new());
        if let Some(e) = erkunden {
            Effect::new(move |_| naeherung.set(naeherungen(e)));
        }
        view! {
            <div class="verlauf streifen-feld" on:pointerdown=druecken>
                <p class="verlauf-kopf">
                    {ueber}
                    " " <a href=schliessen>{t!("schließen", "close")}</a>
                    <crate::unschaerfe::SchlauchSchalter/>
                    <AchsenSchalter linear/>
                </p>
                <AchsenHinweis linear/>
                <Transition fallback=|| view! { <p>{t!("Rechne den Verlauf …", "Computing the plot …")}</p> }>
                    {move || {
                        let modell = modell.clone();
                        let navigate = navigate.clone();
                        Suspend::new(async move {
                            let blass = erkunden.and_then(|e| e.blass.get_untracked());
                            let linear = linear.get();
                            let gewaehlt = auswahl.map(|a| a.groessen()).unwrap_or_default();
                            let ergebnis = stand.ergebnis.await;
                            match ergebnis {
                                None => ().into_any(),
                                Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                                Some(Ok(Err(f))) => {
                                    let letzter = erkunden.and_then(|e| e.letzter_verlauf.get_untracked());
                                    match letzter {
                                        Some(v) => view! {
                                            <FehlerMeldung fehler=f/>
                                            <div class="veraltet">
                                                {streifen(&v, &gewaehlt, naeherung, zug, blass.as_ref(), &modell, abfrage, navigate, linear)}
                                            </div>
                                        }
                                        .into_any(),
                                        None => view! { <FehlerMeldung fehler=f/> }.into_any(),
                                    }
                                }
                                Some(Ok(Ok(v))) => streifen(&v, &gewaehlt, naeherung, zug, blass.as_ref(), &modell, abfrage, navigate, linear),
                            }
                        })
                    }}
                </Transition>
            </div>
        }
        .into_any()
    })
    .into_any()
}

/// Wahl der Achsen über den Streifen, bei log-log mit dem Hinweis, wie man sie liest.
#[component]
fn AchsenSchalter(linear: RwSignal<bool>) -> impl IntoView {
    view! {
        <span class="achsen-wahl" role="group" aria-label=t!("Achsen", "Axes")>
            <button type="button" data-achsen="log" class:aktiv=move || !linear.get()
                title=t!("Logarithmische Achsen (wo die Werte positiv sind): ein Potenzgesetz ist eine Gerade, ihre Steigung ist der Exponent.", "Logarithmic axes (where the values are positive): a power law is a straight line, its slope is the exponent.")
                on:click=move |_| Achsenwahl::setze(linear, false)>"log-log"</button>
            <button type="button" data-achsen="linear" class:aktiv=move || linear.get()
                title=t!("Lineare Achsen: die Kurve, wie sie im Diagramm auf Papier aussähe.", "Linear axes: the curve as it would look in a chart on paper.")
                on:click=move |_| Achsenwahl::setze(linear, true)>"linear"</button>
        </span>
    }
}

/// Hinweis unter dem Kopf des Verlaufs, solange die Achsen logarithmisch sind.
#[component]
fn AchsenHinweis(linear: RwSignal<bool>) -> impl IntoView {
    move || {
        (!linear.get()).then(|| view! {
        <p class="achsen-hinweis">{t!("Doppelt logarithmisch: ein Potenzgesetz y ~ x^n ist eine Gerade, ihre Steigung ist der Exponent n. Gilt für Achsen positiver Größen.", "Log-log: a power law y ~ x^n is a straight line, its slope is the exponent n. Applies to axes of positive quantities.")}</p>
    })
    }
}

/// Je gesuchter Größe mit genäherter Zahl der Satz, woher die Näherung kommt (aus der
/// letzten Antwort; der Verlauf rechnet um denselben Bezug).
fn naeherungen(e: crate::erkunden::Erkunden) -> Vec<(GroesseName, String)> {
    e.letzte_antwort.with(|a| {
        a.as_ref().map_or_else(Vec::new, |a| {
            a.ergebnisse
                .iter()
                .filter_map(|f| match f {
                    protokoll::Fruehergebnis::MitZahl(e) => {
                        crate::frueh::naeherung_text(e, a.bezug.as_ref())
                            .map(|t| (e.gesucht.clone(), t))
                    }
                    protokoll::Fruehergebnis::OhneZahl(_) => None,
                })
                .collect()
        })
    })
}

/// Die Streifen übereinander, darunter Spanne und (eingeklappt) Sätze und Zahlen.
#[expect(
    clippy::too_many_arguments,
    reason = "alles, was ein Streifenbild braucht"
)]
fn streifen(
    v: &VerlaufAntwort,
    gewaehlt: &[GroesseName],
    naeherungen: RwSignal<Vec<(GroesseName, String)>>,
    zug: Zug,
    blass: Option<&VerlaufAntwort>,
    modell: &ModellName,
    abfrage: Memo<ParamsMap>,
    navigate: impl Fn(&str, NavigateOptions) + Clone + Send + Sync + 'static,
    linear: bool,
) -> AnyView {
    let mut ks: Vec<(usize, &GroesseName)> = v
        .gesucht
        .iter()
        .enumerate()
        .filter(|(_, g)| gewaehlt.contains(g))
        .collect();
    if ks.is_empty() {
        ks = v.gesucht.iter().enumerate().collect();
    }
    let mx = if linear { Mass::Linear } else { mass_x(v) };
    let letzter = ks.len().saturating_sub(1);
    // Viele Streifen werden flacher, damit mehrere ins Feld passen.
    let streifenhoehe = if ks.len() > 2 { 110.0 } else { 150.0 };
    // Alle Streifen teilen sich die Höhe des Felds (CSS rechnet die Breite daraus).
    #[expect(clippy::cast_precision_loss, reason = "wenige Streifen")]
    let gitter_stil = format!(
        "--streifen: {}; --einheiten: {}",
        ks.len().max(1),
        ks.len().max(1) as f64 * streifenhoehe + UNTEN
    );
    let bilder = ks
        .iter()
        .enumerate()
        .map(|(i, &(k, g))| {
            let my = if linear {
                Mass::Linear
            } else {
                mass_von(&v.verzeichnis, g)
            };
            let blass = blass.filter(|b| b.ueber == v.ueber).and_then(|b| {
                b.gesucht
                    .iter()
                    .position(|h| h == g)
                    .map(|j| kurve(b, j, mx, my))
            });
            // Streifen übereinander; nur der unterste trägt die x-Achse.
            let unten = i == letzter;
            let r = Rahmen {
                hoehe: streifenhoehe + if unten { UNTEN } else { 0.0 },
                x_beschriftet: unten,
                nr: i,
            };
            view! {
                <div class="streifen">
                    <p class="streifen-titel">
                        {crate::werkzeuge::benannt(g, &v.verzeichnis)}
                        {
                            let g = g.clone();
                            move || naeherungen.with(|n| n.iter().find(|(x, _)| *x == g).map(|(_, t)| t.clone())).map(|t| view! {
                                " " <span class="kennzeichnung" title=t>{t!("≈ Näherung", "≈ approximation")}</span>
                            })
                        }
                    </p>
                    {bild(v, k, zug, blass.as_deref(), r, linear)}
                </div>
            }
        })
        .collect_view();
    let details = ks
        .iter()
        .map(|&(k, g)| {
            let saetze = saetze(v, k);
            view! {
                <h4>{g.to_string()}</h4>
                <ul class="verlauf-saetze">{saetze.into_iter().map(|s| view! { <li>{s}</li> }).collect_view()}</ul>
                {tabelle(v, k)}
            }
        })
        .collect_view();
    // Was im ganzen Verlauf nicht bewertbar ist, steht einmal sichtbar unter den Streifen.
    let nicht_bewertet: Vec<String> = v
        .nicht_bewertet
        .iter()
        .map(|n| crate::frueh::nicht_bewertet_satz(n, &v.verzeichnis))
        .collect();
    let gezeigt: Vec<GroesseName> = ks.iter().map(|(_, g)| (*g).clone()).collect();
    let kennzeichnungen = move || {
        naeherungen.with(|n| {
            gezeigt
                .iter()
                .filter_map(|g| n.iter().find(|(x, _)| x == g).map(|(_, t)| t.clone()))
                .map(|t| view! { <p class="kennzeichnung">{t}</p> })
                .collect_view()
        })
    };
    view! {
        <div class="streifen-gitter" style=gitter_stil>{bilder}</div>
        {kennzeichnungen}
        {nicht_bewertet.into_iter().map(|t| view! { <p class="rest nicht-bewertet">{t}</p> }).collect_view()}
        {spanne_feld(v, modell, abfrage, navigate)}
        <details class="verlauf-details">
            <summary>{t!("Legende, Sätze und Zahlen", "Legend, sentences and numbers")}</summary>
            <p class="rest">{legende(ueber_menge(v))}</p>
            {details}
        </details>
    }
    .into_any()
}

/// Eingabe der Spanne: Faktoren über eine positive Größe, Werte über eine mit Vorzeichen
/// oder eine Menge.
/// Vorbelegt mit den Enden des gezeigten Verlaufs; „Spanne setzen“ schreibt sie in die
/// Adresse.
fn spanne_feld<N>(
    v: &VerlaufAntwort,
    modell: &ModellName,
    abfrage: Memo<ParamsMap>,
    navigate: N,
) -> impl IntoView + use<N>
where
    N: Fn(&str, NavigateOptions) + Clone + Send + Sync + 'static,
{
    // Über einer Menge zählen Werte, keine Faktoren.
    let menge = ueber_menge(v);
    let werte = mass_x(v) == Mass::Linear || menge;
    let enden = move |p: Option<&protokoll::Verlaufspunkt>| {
        p.map_or_else(String::new, |p| match p.stelle {
            Stelle::Faktor(_) if menge => format!("{}", crate::erkunden::gerundet(p.x)),
            Stelle::Faktor(f) => format!("{}", crate::erkunden::gerundet(f)),
            Stelle::Wert(x) => format!("{}", crate::erkunden::gerundet(x)),
        })
    };
    let unten = RwSignal::new(enden(v.punkte.first()));
    let oben = RwSignal::new(enden(v.punkte.last()));
    let modell = modell.clone();
    let ort = v.punkte.get(v.ort).map_or(1.0, |p| p.x);
    let setzen = move |_| {
        let (a, b) = (unten.get_untracked(), oben.get_untracked());
        let spanne = match (
            menge,
            protokoll::dezimalpunkt(&a).trim().parse::<f64>(),
            protokoll::dezimalpunkt(&b).trim().parse::<f64>(),
        ) {
            // Werte einer Menge gehen als Faktoren um den Ort zum Server; der Ort bleibt
            // eingeschlossen.
            (true, Ok(von), Ok(bis)) if ort > 0.0 => Spanne::Faktoren {
                unten: format!("{}", (von / ort).min(1.0)),
                oben: format!("{}", (bis / ort).max(1.0)),
            },
            _ if werte && !menge => Spanne::Werte { von: a, bis: b },
            _ => Spanne::Faktoren { unten: a, oben: b },
        };
        let ziel = abfrage.with_untracked(|q| adresse_spanne(&modell, q, &spanne));
        navigate(
            &ziel,
            NavigateOptions {
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    };
    let (art, was) = if werte {
        (
            t!("Werte", "Values"),
            t!(
                format!("Werte von {}", v.ueber),
                format!("Values of {}", v.ueber)
            ),
        )
    } else {
        (
            t!("Faktoren", "Factors"),
            t!(
                format!("Faktoren um den Ort von {}", v.ueber),
                format!("Factors around the location of {}", v.ueber)
            ),
        )
    };
    view! {
        <p class="spanne">
            {format!("{was}: ")}
            <input class="spanne" aria-label=t!(format!("{art} von"), format!("{art} from")) size="8" prop:value=move || unten.get() on:input:target=move |ev| unten.set(ev.target().value())/>
            {t!(" bis ", " to ")}
            <input class="spanne" aria-label=t!(format!("{art} bis"), format!("{art} to")) size="8" prop:value=move || oben.get() on:input:target=move |ev| oben.set(ev.target().value())/>
            " " <button type="button" on:click=setzen>{t!("Spanne setzen", "Set span")}</button>
        </p>
    }
}

/// Bereich und Einheit der Größe des Verlaufs, Einheit der gesuchten Größe.
fn einheiten<'v>(
    v: &'v VerlaufAntwort,
    gesucht: &GroesseName,
) -> (Option<protokoll::Grenzen>, &'v str, &'v str) {
    let x = v.verzeichnis.groesse(&v.ueber);
    (
        x.and_then(|g| g.bereich),
        x.map_or("", |g| g.einheit.as_str()),
        v.verzeichnis
            .groesse(gesucht)
            .map_or("", |g| g.einheit.as_str()),
    )
}

/// Seitenname für Sätze.
fn seite(oben: bool) -> &'static str {
    if oben {
        t!("Nach oben", "Upwards")
    } else {
        t!("Nach unten", "Downwards")
    }
}

/// Stelle auf der Achse in Worten: „Faktor 1,197“ oder „`x_min` = -0,2567“ (vier Stellen).
fn stelle_text(v: &VerlaufAntwort, s: Stelle) -> String {
    match s {
        Stelle::Faktor(f) => t!(
            format!("Faktor {}", format::faktor(f)),
            format!("factor {}", format::faktor(f))
        ),
        Stelle::Wert(x) => format!("{} = {}", v.ueber, format::faktor(x)),
    }
}

/// Ende einer Seite in Worten; `None`, wenn alle Punkte gelöst sind. `AstEndet` und
/// `NichtLoesbar` sind verschieden benannt: Der Ast hört auf, oder der Löser scheitert.
#[expect(clippy::too_many_lines, reason = "jeder Text steht zweisprachig da")]
fn ende_text(v: &VerlaufAntwort, ende: &VerlaufEnde, oben: bool) -> Option<String> {
    let s = seite(oben);
    match ende {
        VerlaufEnde::Vollstaendig => None,
        VerlaufEnde::BereichVonX => Some(t!(
            format!("{s} endet der Verlauf am Bereich von {}.", v.ueber),
            format!("{s} the plot ends at the range of {}.", v.ueber)
        )),
        VerlaufEnde::NichtLoesbar {
            erreicht,
            fehler:
                FrageFehler::AusserhalbKennlinie {
                    block,
                    groesse,
                    bereich,
                    ..
                },
            ..
        } => Some(t!(
            format!(
                "{s} endet der Verlauf bei {} am Rand der Kennlinie {block}: sie reicht für {groesse} von {} bis {}.",
                stelle_text(v, *erreicht),
                format::faktor(bereich.unten),
                format::faktor(bereich.oben)
            ),
            format!(
                "{s} the plot ends at {} at the edge of the curve {block}: it covers {groesse} from {} to {}.",
                stelle_text(v, *erreicht),
                format::faktor(bereich.unten),
                format::faktor(bereich.oben)
            )
        )),
        VerlaufEnde::NichtLoesbar {
            erreicht,
            fehler: FrageFehler::KeinFall {
                block, ohne_sonst, ..
            },
            ..
        } => Some(t!(
            format!(
                "{s} endet der Verlauf bei {}: dahinter trifft in {block} kein Fall zu{}.",
                stelle_text(v, *erreicht),
                if *ohne_sonst {
                    t!(
                        "; der Block hat keinen Fall „else“",
                        "; the block has no “else” case"
                    )
                } else {
                    ""
                }
            ),
            format!(
                "{s} the plot ends at {}: beyond it no case of {block} holds{}.",
                stelle_text(v, *erreicht),
                if *ohne_sonst {
                    t!(
                        "; der Block hat keinen Fall „else“",
                        "; the block has no “else” case"
                    )
                } else {
                    ""
                }
            )
        )),
        VerlaufEnde::NichtLoesbar {
            stelle,
            erreicht,
            am_rand,
            fehler,
        } => {
            let grund = randgrund(am_rand).map_or_else(String::new, |g| {
                t!(format!(", weil {g}"), format!(", because {g}"))
            });
            Some(t!(
                format!(
                    "{s} gelöst bis {}; der Punkt bei {} ist nicht lösbar{grund}: {fehler}",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                ),
                format!(
                    "{s} solved up to {}; the point at {} is not solvable{grund}: {fehler}",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                )
            ))
        }
        VerlaufEnde::AstEndet {
            stelle,
            erreicht,
            am_rand,
        } => {
            let grund = randgrund(am_rand).map_or_else(String::new, |g| {
                t!(format!(", weil {g}"), format!(", because {g}"))
            });
            Some(t!(
                format!(
                    "{s} endet der Lösungsast bei {}, vor {}{grund}; der Verlauf springt nicht auf einen anderen Ast.",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                ),
                format!(
                    "{s} the solution branch ends at {}, before {}{grund}; the plot does not jump to another branch.",
                    stelle_text(v, *erreicht),
                    stelle_text(v, *stelle)
                )
            ))
        }
    }
}

/// "y den unteren Rand seines Bereichs erreicht", mehrere mit "und"; `None` ohne Größe am Rand.
fn randgrund(am_rand: &[AmRand]) -> Option<String> {
    let teile: Vec<String> = am_rand
        .iter()
        .map(|r| {
            let welcher = match r.rand {
                Rand::Unten => t!("unteren", "lower"),
                Rand::Oben => t!("oberen", "upper"),
            };
            t!(
                format!("{} den {welcher} Rand seines Bereichs erreicht", r.groesse),
                format!("{} reaches the {welcher} edge of its range", r.groesse)
            )
        })
        .collect();
    (!teile.is_empty()).then(|| teile.join(t!(" und ", " and ")))
}

/// Kurzbeschriftung des Endes im Bild.
fn ende_marke(ende: &VerlaufEnde) -> Option<&'static str> {
    match ende {
        VerlaufEnde::Vollstaendig => None,
        VerlaufEnde::BereichVonX => Some(t!("Bereich", "range")),
        VerlaufEnde::NichtLoesbar {
            fehler: FrageFehler::AusserhalbKennlinie { .. },
            ..
        } => Some(t!("Rand der Kennlinie", "edge of the curve")),
        VerlaufEnde::NichtLoesbar {
            fehler: FrageFehler::KeinFall { .. },
            ..
        } => Some(t!("kein Fall", "no case")),
        VerlaufEnde::NichtLoesbar { .. } => Some(t!("nicht lösbar", "not solvable")),
        VerlaufEnde::AstEndet { .. } => Some(t!("Ast endet", "branch ends")),
    }
}

/// Maß eines Nachweises im Verlauf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grenzmass {
    Auslastung,
    Abstand,
}

impl Grenzmass {
    /// Die Grenze in Worten.
    fn grenze(self) -> &'static str {
        match self {
            Self::Auslastung => t!("Auslastung 1", "utilisation 1"),
            Self::Abstand => t!("Abstand null", "margin zero"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Auslastung => t!("Auslastung", "Utilisation"),
            Self::Abstand => t!("Abstand", "Margin"),
        }
    }
}

/// Maß des j-ten Nachweises, nach seinem Wert am Ort.
fn grenzmass(v: &VerlaufAntwort, j: usize) -> Grenzmass {
    match v.punkte.get(v.ort).and_then(|p| p.nachweise.get(j)) {
        Some(Nachweiswert::Abstand(_)) => Grenzmass::Abstand,
        Some(Nachweiswert::Auslastung(_) | Nachweiswert::NichtBewertbar) | None => {
            Grenzmass::Auslastung
        }
    }
}

fn saetze(v: &VerlaufAntwort, k: usize) -> Vec<String> {
    let mut saetze: Vec<String> = Vec::new();
    if let Some(t) = v
        .tragweiten
        .iter()
        .find(|t| v.gesucht.get(k) == Some(&t.gesucht))
    {
        let gesucht = &t.gesucht;
        let satz = if t.einfluss.richtung == Richtung::KeinEinfluss {
            t!(
                format!("{} wirkt in diesem Verlauf nicht auf {gesucht}.", v.ueber),
                format!("{} does not act on {gesucht} in this plot.", v.ueber)
            )
        } else {
            let bereich = match (t.unten, t.oben) {
                (Tragweitengrenze::BisRandDesVerlaufs, Tragweitengrenze::BisRandDesVerlaufs) => {
                    t!("im ganzen Verlauf", "over the whole plot").to_owned()
                }
                (Tragweitengrenze::Bei(u), Tragweitengrenze::BisRandDesVerlaufs) => {
                    t!(
                        format!("von {} bis zum Rand des Verlaufs", stelle_text(v, u)),
                        format!("from {} to the edge of the plot", stelle_text(v, u))
                    )
                }
                (Tragweitengrenze::BisRandDesVerlaufs, Tragweitengrenze::Bei(o)) => {
                    t!(
                        format!("vom Rand des Verlaufs bis {}", stelle_text(v, o)),
                        format!("from the edge of the plot to {}", stelle_text(v, o))
                    )
                }
                (Tragweitengrenze::Bei(u), Tragweitengrenze::Bei(o)) => {
                    t!(
                        format!("von {} bis {}", stelle_text(v, u), stelle_text(v, o)),
                        format!("from {} to {}", stelle_text(v, u), stelle_text(v, o))
                    )
                }
            };
            let wie_weit = match mass_von(&v.verzeichnis, gesucht) {
                Mass::Log => t!("höchstens 5 %", "at most 5 %"),
                Mass::Linear => t!(
                    "höchstens 5 % der Spanne der Kurve",
                    "at most 5 % of the curve's span"
                ),
            };
            let (bereich_x, einheit_x, einheit_z) = einheiten(v, gesucht);
            match t.einfluss.form {
                protokoll::Wirkform::Exponent => t!(
                    format!(
                        "Die Kurzform mit Exponent {} weicht {bereich} {wie_weit} vom Verlauf ab.",
                        kurz(t.einfluss.wert)
                    ),
                    format!(
                        "The short form with exponent {} deviates {bereich} {wie_weit} from the plot.",
                        kurz(t.einfluss.wert)
                    )
                ),
                f => t!(
                    format!(
                        "Die Gerade mit {}{} weicht {bereich} {wie_weit} vom Verlauf ab.",
                        kurz(t.einfluss.wert * format::mass_faktor(f, bereich_x)),
                        format::mass_zusatz(f, bereich_x, einheit_x, einheit_z)
                    ),
                    format!(
                        "The straight line with {}{} deviates {bereich} {wie_weit} from the plot.",
                        kurz(t.einfluss.wert * format::mass_faktor(f, bereich_x)),
                        format::mass_zusatz(f, bereich_x, einheit_x, einheit_z)
                    )
                ),
            }
        };
        saetze.push(satz);
    }
    saetze.extend(uebergang_saetze(v));
    let nummern = v.fallwechsel.len() > VIELE_WECHSEL;
    saetze.extend(v.fallwechsel.iter().enumerate().map(|(i, w)| {
        let text = wechsel_text(v, w, k);
        if nummern {
            format!("({}) {text}", i + 1)
        } else {
            text
        }
    }));
    saetze.extend(ende_text(v, &v.ende_unten, false));
    saetze.extend(ende_text(v, &v.ende_oben, true));
    saetze
}

/// Je Nachweis ein Satz zu seinem Übergang im Verlauf.
fn uebergang_saetze(v: &VerlaufAntwort) -> Vec<String> {
    let mut saetze = Vec::new();
    let menge = ueber_menge(v);
    for (j, u) in v.uebergaenge.iter().enumerate() {
        let mut kreuzungen = Vec::new();
        let mut kippt = Vec::new();
        for k in [u.unten, u.oben] {
            if let Kreuzung::Zwischen { innen, aussen } = k {
                let x0 = v.punkte.get(v.ort).map_or(1.0, |p| p.x);
                kippt.push(kippt_zwischen(innen.x(x0), aussen.x(x0)));
            }
            if let Kreuzung::Bei(s) = k {
                kreuzungen.push(match s {
                    Stelle::Faktor(f) => {
                        let x = x_bei(v, f).map_or_else(String::new, |x| {
                            format!(" ({} = {})", v.ueber, format::faktor(x))
                        });
                        format!("{}{x}", stelle_text(v, s))
                    }
                    Stelle::Wert(_) => stelle_text(v, s),
                });
            }
        }
        if !kreuzungen.is_empty() {
            kippt.insert(
                0,
                t!(
                    format!(
                        "{} bei {}",
                        grenzmass(v, j).grenze(),
                        kreuzungen.join(t!(" und ", " and "))
                    ),
                    format!(
                        "{} at {}",
                        grenzmass(v, j).grenze(),
                        kreuzungen.join(t!(" und ", " and "))
                    )
                ),
            );
        }
        let wahr = if kippt.is_empty() {
            t!("im Verlauf kein Übergang", "no transition in the plot").to_owned()
        } else {
            kippt.join("; ")
        };
        // Über einer Menge ist die erste Näherung stetig gerechnet: als Wert der Größe.
        let x0 = v.punkte.get(v.ort).map(|p| p.x);
        let erste = match (u.erste_ordnung, x0) {
            (Some(Abstand::Faktor(f)), Some(x0)) if menge => t!(
                format!(
                    "; stetig gerechnet bei {} ≈ {}",
                    v.ueber,
                    format::kurz(x0 * f)
                ),
                format!(
                    "; computed continuously at {} ≈ {}",
                    v.ueber,
                    format::kurz(x0 * f)
                )
            ),
            (Some(Abstand::Wert(x)), _) if menge => {
                t!(
                    format!("; stetig gerechnet bei {} ≈ {}", v.ueber, format::kurz(x)),
                    format!(
                        "; computed continuously at {} ≈ {}",
                        v.ueber,
                        format::kurz(x)
                    )
                )
            }
            (Some(_), _) if menge => String::new(),
            _ => match u.erste_ordnung {
                Some(Abstand::Faktor(f)) => t!(
                    format!("; erste Näherung {}", format::faktor(f)),
                    format!("; first approximation {}", format::faktor(f))
                ),
                Some(Abstand::Wert(x)) => {
                    t!(
                        format!("; erste Näherung {} = {}", v.ueber, format::faktor(x)),
                        format!("; first approximation {} = {}", v.ueber, format::faktor(x))
                    )
                }
                Some(Abstand::Fern) => {
                    t!("; erste Näherung: fern", "; first approximation: far").to_owned()
                }
                Some(Abstand::KeinEinfluss) => t!(
                    "; erste Näherung: kein Einfluss",
                    "; first approximation: no influence"
                )
                .to_owned(),
                None => String::new(),
            },
        };
        saetze.push(format!("{}: {wahr}{erste}.", u.block));
    }
    saetze
}

/// Ab so vielen Fallwechseln tragen ihre Linien nur Nummern; die Sätze unter dem Bild
/// nennen sie mit derselben Nummer.
const VIELE_WECHSEL: usize = 4;

/// Beschriftung der Linie eines Fallwechsels: kurz, damit sie an ihrer Linie Platz hat.
fn wechsel_marke(v: &VerlaufAntwort, i: usize, w: &Fallwechsel) -> String {
    if v.fallwechsel.len() > VIELE_WECHSEL {
        format!("({})", i + 1)
    } else if v.fallbloecke.len() > 1 {
        format!("{}: {} → {}", w.block, w.von, w.nach)
    } else {
        format!("{} → {}", w.von, w.nach)
    }
}

/// Werte der k-ten Gesuchten direkt vor und nach einem Fallwechsel, wenn sie springt.
fn sprung(v: &VerlaufAntwort, wechsel: &Fallwechsel, k: usize) -> Option<(f64, f64)> {
    let davor = *v.punkte.get(wechsel.punkt_unten)?.werte.get(k)?;
    let danach = *v.punkte.get(wechsel.punkt_unten + 1)?.werte.get(k)?;
    ((davor - danach).abs() > 1e-6 * davor.abs().max(danach.abs())).then_some((davor, danach))
}

/// Ein Fallwechsel in Worten, mit den Werten davor und danach, wenn die Gesuchte springt.
fn wechsel_text(v: &VerlaufAntwort, wechsel: &Fallwechsel, k: usize) -> String {
    let stelle = match wechsel.stelle {
        Stelle::Faktor(faktor) => {
            let wert = x_bei(v, faktor).map_or_else(String::new, |x| {
                format!(" ({} = {})", v.ueber, format::faktor(x))
            });
            format!("{}{wert}", stelle_text(v, wechsel.stelle))
        }
        Stelle::Wert(_) => stelle_text(v, wechsel.stelle),
    };
    let springt = match (sprung(v, wechsel, k), v.gesucht.get(k)) {
        (Some((davor, danach)), Some(name)) => t!(
            format!(
                "; {name} springt von {} auf {}",
                format::faktor(davor),
                format::faktor(danach)
            ),
            format!(
                "; {name} jumps from {} to {}",
                format::faktor(davor),
                format::faktor(danach)
            )
        ),
        _ => String::new(),
    };
    t!(
        format!(
            "{}: Fallwechsel bei {stelle} von „{}“ zu „{}“{springt}.",
            wechsel.block, wechsel.von, wechsel.nach
        ),
        format!(
            "{}: case change at {stelle} from “{}” to “{}”{springt}.",
            wechsel.block, wechsel.von, wechsel.nach
        )
    )
}

/// Der Wert von x bei einem Faktor um den Ort.
fn x_bei(v: &VerlaufAntwort, faktor: f64) -> Option<f64> {
    v.punkte.get(v.ort).map(|o| o.x * faktor)
}

const BREITE: f64 = 560.0;
const LINKS: f64 = 70.0;
const RECHTS: f64 = 20.0;
const OBEN: f64 = 28.0;
const UNTEN: f64 = 45.0;

/// Höhe eines Bilds und ob es die x-Achse beschriftet. Streifen übereinander teilen eine
/// x-Achse: nur der unterste beschriftet sie.
#[derive(Debug, Clone, Copy)]
struct Rahmen {
    hoehe: f64,
    x_beschriftet: bool,
    /// Nummer des Bilds auf der Seite, für eindeutige Kennungen im SVG.
    nr: usize,
}

impl Rahmen {
    /// Unterkante der Zeichenfläche.
    fn unten(self) -> f64 {
        self.hoehe - if self.x_beschriftet { UNTEN } else { 8.0 }
    }
}

/// Wahl der Achsen im Verlauf: `true` linear, sonst logarithmisch (wo die Werte positiv
/// sind). Gilt für alle Streifen und bleibt im Browser gemerkt.
struct Achsenwahl;

impl Achsenwahl {
    const SCHLUESSEL: &str = "wirknetz.verlauf.linear";

    fn holen() -> RwSignal<bool> {
        let s = RwSignal::new(false);
        // Erst im Browser: Server und erstes Bild zeigen gleich (log-log).
        Effect::new(move |_| {
            let gemerkt = web_sys::window()
                .and_then(|w| w.local_storage().ok().flatten())
                .and_then(|l| l.get_item(Self::SCHLUESSEL).ok().flatten())
                .is_some_and(|t| t == "1");
            if gemerkt {
                s.set(true);
            }
        });
        s
    }

    fn setze(s: RwSignal<bool>, linear: bool) {
        s.set(linear);
        if let Some(l) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = l.set_item(Self::SCHLUESSEL, if linear { "1" } else { "0" });
        }
    }
}

/// Maß einer Achse: logarithmisch für positive Größen, linear für Größen mit Vorzeichen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mass {
    Log,
    Linear,
}

impl Mass {
    /// Wert im Maß der Achse.
    fn hin(self, w: f64) -> f64 {
        match self {
            Self::Log => w.ln(),
            Self::Linear => w,
        }
    }

    /// Wert zurück aus dem Maß der Achse.
    fn her(self, m: f64) -> f64 {
        match self {
            Self::Log => m.exp(),
            Self::Linear => m,
        }
    }

    /// Ob der Wert auf einer Achse dieses Maßes liegen kann.
    fn gilt(self, w: f64) -> bool {
        w.is_finite()
            && match self {
                Self::Log => w > 0.0,
                Self::Linear => true,
            }
    }
}

/// Maß einer Größe nach ihrer Wertart im Verzeichnis.
fn mass_von(v: &Verzeichnis, name: &GroesseName) -> Mass {
    match v.groesse(name).map(|g| g.wertart) {
        Some(Wertart::MitVorzeichen) => Mass::Linear,
        Some(Wertart::Positiv) | None => Mass::Log,
    }
}

/// Maß der x-Achse: linear, wenn die Stellen Werte sind.
fn mass_x(v: &VerlaufAntwort) -> Mass {
    match v.punkte.get(v.ort).map(|p| p.stelle) {
        Some(Stelle::Wert(_)) => Mass::Linear,
        Some(Stelle::Faktor(_)) => Mass::Log,
        None => mass_von(&v.verzeichnis, &v.ueber),
    }
}

/// Ob die Größe des Verlaufs eine Wertemenge hat: dann Punkte statt Linie, Achse mit den
/// Werten, kein Tragweitenband, und der gezogene Punkt rastet.
fn ueber_menge(v: &VerlaufAntwort) -> bool {
    v.verzeichnis
        .groesse(&v.ueber)
        .is_some_and(|g| !g.menge.ist_stetig())
}

/// Abbildung eines Wertebereichs auf eine Strecke in Pixeln, im Maß der Achse.
#[derive(Clone, Copy)]
struct Achse {
    mass: Mass,
    lo: f64,
    hi: f64,
    von: f64,
    bis: f64,
}

impl Achse {
    /// Bereich der Werte mit 5 % Rand; eine lineare y-Achse schließt die Null ein.
    fn neu(
        mass: Mass,
        werte: impl Iterator<Item = f64>,
        mit_null: bool,
        von: f64,
        bis: f64,
    ) -> Option<Self> {
        let (mut lo, mut hi) = werte
            .filter(|w| mass.gilt(*w))
            .map(|w| mass.hin(w))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        if mit_null && mass == Mass::Linear {
            lo = lo.min(0.0);
            hi = hi.max(0.0);
        }
        let rand = if hi > lo {
            (hi - lo) * 0.05
        } else {
            match mass {
                Mass::Log => 0.1,
                Mass::Linear => (lo.abs() * 0.1).max(1e-9),
            }
        };
        Some(Self {
            mass,
            lo: lo - rand,
            hi: hi + rand,
            von,
            bis,
        })
    }

    fn px(self, w: f64) -> f64 {
        self.von + (self.mass.hin(w) - self.lo) / (self.hi - self.lo) * (self.bis - self.von)
    }

    fn unten(self) -> f64 {
        self.mass.her(self.lo)
    }

    fn oben(self) -> f64 {
        self.mass.her(self.hi)
    }

    /// Wert zur Pixelstelle, die Umkehrung von [`Achse::px`].
    fn wert(self, px: f64) -> f64 {
        self.mass
            .her(self.lo + (px - self.von) / (self.bis - self.von) * (self.hi - self.lo))
    }

    fn striche(self) -> Vec<achsen::Teilstrich> {
        match self.mass {
            Mass::Log => achsen::logarithmisch(self.unten(), self.oben()),
            Mass::Linear => achsen::linear(self.unten(), self.oben()),
        }
    }
}

/// Punkte (x, y) der k-ten Gesuchten, die auf den Achsen liegen können, aufsteigend in x.
fn kurve(v: &VerlaufAntwort, k: usize, mx: Mass, my: Mass) -> Vec<(f64, f64)> {
    let mut werte: Vec<(f64, f64)> = v
        .punkte
        .iter()
        .filter_map(|p| p.werte.get(k).map(|y| (p.x, *y)))
        .filter(|(x, y)| mx.gilt(*x) && my.gilt(*y))
        .collect();
    werte.sort_by(|a, b| a.0.total_cmp(&b.0));
    werte
}

/// Maß eines Nachweises an einem Punkt, mit der Grenze bei null und positiven Werten
/// verletzt: `ln` der Auslastung oder der Abstand mit umgekehrtem Vorzeichen.
fn ueberschuss(n: Nachweiswert) -> Option<f64> {
    match n {
        Nachweiswert::Auslastung(a) if a > 0.0 && a.is_finite() => Some(a.ln()),
        Nachweiswert::Abstand(d) if d.is_finite() => Some(-d),
        Nachweiswert::Auslastung(_) | Nachweiswert::Abstand(_) | Nachweiswert::NichtBewertbar => {
            None
        }
    }
}

/// Bereiche von x, in denen ein Nachweis verletzt ist: je Nachweis die Strecken zwischen
/// den Kreuzungen der Grenze, im Maß der x-Achse eingeschätzt.
fn verletzte_strecken(v: &VerlaufAntwort, mx: Mass) -> Vec<(String, f64, f64)> {
    let mut strecken = Vec::new();
    for (j, name) in v.nachweise.iter().enumerate() {
        let mut punkte: Vec<(f64, f64)> = v
            .punkte
            .iter()
            .filter_map(|p| Some((p.x, ueberschuss(*p.nachweise.get(j)?)?)))
            .filter(|(x, _)| mx.gilt(*x))
            .collect();
        punkte.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Über einer Wertemenge gibt es zwischen zwei Werten nichts: die Grenze liegt
        // mittig, wie die Marke „kippt zwischen“.
        let menge = ueber_menge(v);
        let kreuzung = |a: (f64, f64), b: (f64, f64)| {
            let t = if menge { 0.5 } else { -a.1 / (b.1 - a.1) };
            mx.her(mx.hin(a.0) + t * (mx.hin(b.0) - mx.hin(a.0)))
        };
        let mut anfang: Option<f64> = None;
        let mut vorher: Option<(f64, f64)> = None;
        for &p in &punkte {
            let verletzt = p.1 > 0.0;
            match (vorher, anfang, verletzt) {
                (None, _, true) => anfang = Some(p.0),
                (Some(a), None, true) => anfang = Some(kreuzung(a, p)),
                (Some(a), Some(von), false) => {
                    strecken.push((name.to_string(), von, kreuzung(a, p)));
                    anfang = None;
                }
                _ => {}
            }
            vorher = Some(p);
        }
        if let (Some(von), Some(letzter)) = (anfang, vorher) {
            strecken.push((name.to_string(), von, letzter.0));
        }
    }
    strecken
}

fn titel(v: &Verzeichnis, name: &GroesseName) -> String {
    match v.groesse(name).map_or("", |g| g.einheit.as_str()) {
        "" | "1" => name.to_string(),
        e => format!("{name} [{e}]"),
    }
}

/// Das Bild: Gitter, Nulllinie, Tragweite, verletzte Strecken, Übergänge, Kurzform,
/// Verlauf, blasse Kurve vor dem Verstellen, Ort (ziehbar), Enden.
#[expect(
    clippy::too_many_lines,
    reason = "ein Bild aus vielen Schichten, die dieselben Achsen teilen"
)]
fn bild(
    v: &VerlaufAntwort,
    k: usize,
    zug: Zug,
    blass: Option<&[(f64, f64)]>,
    r: Rahmen,
    linear: bool,
) -> AnyView {
    let gesucht = v
        .gesucht
        .get(k)
        .cloned()
        .unwrap_or_else(|| GroesseName::neu(""));
    // Maß der Größen (darin ist der Einfluss die Steigung) und Maß der gezeigten Achsen.
    let (mx0, my0) = (mass_x(v), mass_von(&v.verzeichnis, &gesucht));
    let (mx, my) = if linear {
        (Mass::Linear, Mass::Linear)
    } else {
        (mx0, my0)
    };
    let werte = kurve(v, k, mx, my);
    let alle = || werte.iter().chain(blass.into_iter().flatten());
    let ort = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.werte.get(k).map(|y| (p.x, *y)));
    let (Some(lx), Some(ly), Some((x0, y0))) = (
        Achse::neu(mx, alle().map(|w| w.0), false, LINKS, BREITE - RECHTS),
        Achse::neu(my, alle().map(|w| w.1), true, r.unten(), OBEN),
        ort.filter(|(x, y)| mx.gilt(*x) && my.gilt(*y)),
    ) else {
        return view! {
            <Meldung art=MeldungArt::Hinweis text=t!("Werte nicht positiv: kein logarithmisches Bild, nur die Tabelle.", "Values not positive: no logarithmic picture, only the table.").to_owned()/>
        }
        .into_any();
    };
    let linien = kurvenstuecke(v, k, &werte, lx, ly);
    let steigung = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.einfluesse.get(k))
        .map_or(0.0, |e| e.wert);
    // Kurzform durch den Ort: im Maß der Größen eine Gerade (bei log-log ein Potenzgesetz),
    // auf linearen Achsen eine Kurve, daher in Stücken gezeichnet.
    let kurzform = |x: f64| my0.her(my0.hin(y0) + steigung * (mx0.hin(x) - mx0.hin(x0)));
    let (xa, xb) = (lx.unten(), lx.oben());
    let stuecke: u32 = if (mx, my) == (mx0, my0) { 1 } else { 60 };
    let gerade = (0..=stuecke)
        .map(|i| {
            let t = f64::from(i) / f64::from(stuecke);
            mx.her(mx.hin(xa) + t * (mx.hin(xb) - mx.hin(xa)))
        })
        .filter(|&x| mx0.gilt(x))
        .map(|x| (x, kurzform(x)))
        .filter(|&(_, y)| y.is_finite() && my.gilt(y))
        .map(|(x, y)| format!("{:.1},{:.1}", lx.px(x), ly.px(y)))
        .collect::<Vec<_>>()
        .join(" ");
    let menge = ueber_menge(v);
    let tragweite = (!menge).then(|| tragweite(v, &gesucht, lx, x0, r));
    let unten = r.unten();
    zug.lage.set_value(Some(Lage {
        lx,
        my,
        kurve: werte.clone(),
        ueber: v.ueber.clone(),
        rastet: menge,
    }));
    let (verletzt, blasse_linie, gezogen) = ueberlagerung(v, lx, ly, zug, blass, r);
    let marken = marken(v, lx, x0, &werte, r);
    let raster: Option<Vec<f64>> = menge.then(|| werte.iter().map(|w| w.0).collect());
    let gitter = gitter(lx, ly, raster.as_deref(), r);
    let linien = if menge {
        stufenpunkte(&werte, lx, ly).into_any()
    } else {
        linien.into_any()
    };
    let nulllinie = (my == Mass::Linear).then(|| {
        let y = ly.px(0.0);
        view! { <line class="null" x1=LINKS y1=y x2=BREITE - RECHTS y2=y><title>{t!("Null", "Zero")}</title></line> }
    });
    let x_titel = r.x_beschriftet.then(|| {
        let t = titel(&v.verzeichnis, &v.ueber);
        view! { <text x=(LINKS + BREITE - RECHTS) / 2.0 y=r.hoehe - 8.0 text-anchor="middle">{t}</text> }
    });
    let y_titel = titel(&v.verzeichnis, &gesucht);
    let flaeche = format!("verlauf-flaeche-{}", r.nr);
    let flaeche_url = format!("url(#{flaeche})");
    view! {
        <div class="bild kurve verlauf-bild">
            <svg
                class="verlauf-svg"
                width=BREITE
                height=r.hoehe
                viewBox=format!("0 0 {BREITE} {}", r.hoehe)
                role="img"
                aria-label=t!(format!("Verlauf von {gesucht} über {}", v.ueber), format!("Plot of {gesucht} over {}", v.ueber))
            >
                <defs>
                    <clipPath id=flaeche>
                        <rect x=LINKS y=OBEN width=BREITE - LINKS - RECHTS height=unten - OBEN/>
                    </clipPath>
                </defs>
                {tragweite}
                {verletzt}
                {gitter}
                {nulllinie}
                <line class="achse" x1=LINKS y1=unten x2=BREITE - RECHTS y2=unten/>
                <line class="achse" x1=LINKS y1=OBEN x2=LINKS y2=unten/>
                {x_titel}
                <text x=LINKS y=OBEN - 6.0 text-anchor="start">{y_titel}</text>
                {marken}
                <g clip-path=flaeche_url>
                    {crate::bereich::verlauf_bereich(&v.ueber, move |x| lx.px(x), OBEN, unten)}
                    {schlauch_flaeche(&v.ueber, &gesucht, lx, ly)}
                    {blasse_linie}
                    {(!menge).then(|| view! { <polyline class="kurzform" points=gerade.clone()/> })}
                    {linien}
                </g>
                <circle class="ort" cx=lx.px(x0) cy=ly.px(y0) r="5"><title>{t!(format!("Ort: {} = {}, {gesucht} = {}. Klick (oder Ziehen und Loslassen) in den Verlauf setzt {} dorthin.", v.ueber, zahl(x0), zahl(y0), v.ueber), format!("Location: {} = {}, {gesucht} = {}. Click (or drag and release) in the plot sets {} there.", v.ueber, zahl(x0), zahl(y0), v.ueber))}</title></circle>
                {gezogen}
            </svg>
        </div>
    }
    .into_any()
}

/// Der Schlauch um die Kurve (Teil B): das Band der unsicheren Größen als Fläche,
/// blass, solange ein neuer rechnet. Nichts, solange der Schalter aus ist.
fn schlauch_flaeche(
    ueber: &GroesseName,
    g: &GroesseName,
    lx: Achse,
    ly: Achse,
) -> impl IntoView + use<> {
    let s = use_context::<crate::unschaerfe::Schlauchstand>();
    let (ueber, g) = (ueber.clone(), g.clone());
    move || {
        let s = s?;
        if !s.an.get() {
            return None;
        }
        let band = s.band(&ueber, &g);
        if band.len() < 2 {
            return None;
        }
        let oben = band
            .iter()
            .map(|(x, _, hi)| format!("{:.1},{:.1}", lx.px(*x), ly.px(*hi)));
        let unten = band
            .iter()
            .rev()
            .map(|(x, lo, _)| format!("{:.1},{:.1}", lx.px(*x), ly.px(*lo)));
        let punkte: Vec<String> = oben.chain(unten).collect();
        Some(view! {
            <polygon class="schlauch" class:veraltet=move || s.rechnet.get() data-schlauch-punkte=band.len() points=punkte.join(" ")>
                <title>{t!("Streubereich: so weit bewegt sich die Kurve, wenn die unsicheren Größen ihren Bereich durchlaufen", "Scatter range: this far the curve moves when the uncertain quantities run through their range")}</title>
            </polygon>
        })
    }
}

/// Die Kurve der k-ten Gesuchten; an einem Sprung unterbrochen, ein Kurvenstück je Seite.
fn kurvenstuecke(
    v: &VerlaufAntwort,
    k: usize,
    werte: &[(f64, f64)],
    lx: Achse,
    ly: Achse,
) -> impl IntoView + use<> {
    let spruenge: Vec<f64> = v
        .fallwechsel
        .iter()
        .filter(|w| sprung(v, w, k).is_some())
        .filter_map(|w| v.punkte.get(w.punkt_unten + 1).map(|p| p.x))
        .collect();
    let mut stuecke: Vec<Vec<String>> = vec![Vec::new()];
    for (x, y) in werte {
        if spruenge.contains(x) && stuecke.last().is_some_and(|s| !s.is_empty()) {
            stuecke.push(Vec::new());
        }
        if let Some(s) = stuecke.last_mut() {
            s.push(format!("{:.1},{:.1}", lx.px(*x), ly.px(*y)));
        }
    }
    stuecke
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| view! { <polyline class="modell" points=s.join(" ")/> })
        .collect_view()
}

/// Erklärung unter dem Bild.
fn legende(menge: bool) -> &'static str {
    if menge {
        t!(
            "Punkte: die erlaubten Werte von x, dünn gestrichelt verbunden; zwischen ihnen gibt es keine Werte. Großer Punkt: Ort, waagerecht ziehbar, rastet auf die Werte. Rot getönt: ein Nachweis ist verletzt. Senkrecht: ein Nachweis kippt zwischen zwei Werten. Achsen logarithmisch für positive Größen, linear für Größen mit Vorzeichen.",
            "Points: the allowed values of x, joined by thin dashes; there are no values between them. Large point: location, draggable horizontally, snaps to the values. Red tint: a check fails. Vertical: a check tips between two values. Axes logarithmic for positive quantities, linear for signed quantities."
        )
    } else {
        t!(
            "Linie: Verlauf. Gestrichelt: Kurzform mit dem Einfluss am Ort. Punkt: Ort, waagerecht ziehbar. Hinterlegt: Tragweite der Kurzform. Rot getönt: ein Nachweis ist verletzt. Senkrecht: Grenze eines Nachweises (Auslastung 1 oder Abstand null); blau gestrichelt: Fallwechsel, dort gilt eine andere Gleichung, eine Lücke in der Linie ist ein Sprung. Blass: Verlauf vor dem Verstellen einer anderen Größe. Achsen logarithmisch für positive Größen, linear für Größen mit Vorzeichen.",
            "Line: plot. Dashed: short form with the influence at the location. Point: location, draggable horizontally. Shaded: reach of the short form. Red tint: a check fails. Vertical: limit of a check (utilisation 1 or margin zero); blue dashed: case change, a different equation holds there, a gap in the line is a jump. Faint: plot before another quantity was changed. Axes logarithmic for positive quantities, linear for signed quantities."
        )
    }
}

/// Über einer Größe mit Wertemenge: ein Punkt je erlaubtem Wert, dünn gestrichelt
/// verbunden.
fn stufenpunkte(werte: &[(f64, f64)], lx: Achse, ly: Achse) -> impl IntoView + use<> {
    let linie = werte
        .iter()
        .map(|(x, y)| format!("{:.1},{:.1}", lx.px(*x), ly.px(*y)))
        .collect::<Vec<_>>()
        .join(" ");
    let punkte = werte
        .iter()
        .map(|&(x, y)| {
            view! {
                <circle class="stufe" cx=lx.px(x) cy=ly.px(y) r="3.5">
                    <title>{format!("{} → {}", knapp(x), zahl(y))}</title>
                </circle>
            }
        })
        .collect_view();
    view! { <polyline class="stufenlinie" points=linie/> {punkte} }
}

/// Hinterlegte Tragweite der Kurzform der gesuchten Größe.
fn tragweite(
    v: &VerlaufAntwort,
    gesucht: &GroesseName,
    lx: Achse,
    x0: f64,
    r: Rahmen,
) -> impl IntoView + use<> {
    v.tragweiten.iter().find(|t| &t.gesucht == gesucht).map(|t| {
        let rand = |g: Tragweitengrenze, ende: f64| match g {
            Tragweitengrenze::Bei(s) => lx.px(s.x(x0)),
            Tragweitengrenze::BisRandDesVerlaufs => ende,
        };
        let a = rand(t.unten, LINKS).max(LINKS);
        let b = rand(t.oben, BREITE - RECHTS).min(BREITE - RECHTS);
        view! { <rect class="tragweite" x=a y=OBEN width=(b - a).max(0.0) height=r.unten() - OBEN><title>{t!("Tragweite der Kurzform", "Reach of the short form")}</title></rect> }
    })
}

/// Was über dem Gitter liegt: verletzte Strecken, die blasse Kurve vor dem Verstellen und
/// der Punkt, der gerade gezogen wird.
fn ueberlagerung(
    v: &VerlaufAntwort,
    lx: Achse,
    ly: Achse,
    zug: Zug,
    blass: Option<&[(f64, f64)]>,
    r: Rahmen,
) -> (
    impl IntoView + use<>,
    impl IntoView + use<>,
    impl IntoView + use<>,
) {
    let unten = r.unten();
    let verletzt = verletzte_strecken(v, lx.mass)
        .into_iter()
        .map(|(name, a, b)| {
            let (pa, pb) = (lx.px(a).max(LINKS), lx.px(b).min(BREITE - RECHTS));
            view! {
                <rect class="verletzt" x=pa y=OBEN width=(pb - pa).max(0.0) height=unten - OBEN>
                    <title>{t!(format!("{name} verletzt"), format!("{name} fails"))}</title>
                </rect>
            }
        })
        .collect_view();
    let blasse_linie = blass.map(|b| {
        let punkte = b
            .iter()
            .map(|(x, y)| format!("{:.1},{:.1}", lx.px(*x), ly.px(*y)))
            .collect::<Vec<_>>()
            .join(" ");
        view! { <polyline class="blass" points=punkte><title>{t!("Verlauf vor dem Verstellen", "Plot before the change")}</title></polyline> }
    });
    let ueber_name = v.ueber.clone();
    let gezogen = move || {
        zug.punkt.get().map(|(x, y)| {
            view! {
                <circle class="zug" cx=lx.px(x) cy=ly.px(y) r="6"/>
                <text class="zug" x=lx.px(x) + 8.0 y=ly.px(y) - 8.0>{format!("{ueber_name} = {}", zahl(x))}</text>
            }
        })
    };
    (verletzt, blasse_linie, gezogen)
}

/// Satz zu einem Übergang zwischen zwei erlaubten Werten, der kleinere zuerst.
pub(crate) fn kippt_zwischen(a: f64, b: f64) -> String {
    t!(
        format!("kippt zwischen {} und {}", knapp(a.min(b)), knapp(a.max(b))),
        format!("tips between {} and {}", knapp(a.min(b)), knapp(a.max(b)))
    )
}

/// Senkrechte Linien: Übergang jedes Nachweises mit Namen, Ende jeder unvollständigen Seite.
fn marken(
    v: &VerlaufAntwort,
    lx: Achse,
    x0: f64,
    werte: &[(f64, f64)],
    r: Rahmen,
) -> impl IntoView + use<> {
    let mut marken: Vec<Marke> = v
        .uebergaenge
        .iter()
        .enumerate()
        .flat_map(|(j, u)| {
            [u.unten, u.oben].into_iter().filter_map(move |kr| {
                let name = u.block.to_string();
                match kr {
                    Kreuzung::Bei(s) => Some(Marke {
                        x: lx.px(s.x(x0)),
                        titel: t!(
                            format!(
                                "{name}: {} bei {}",
                                grenzmass(v, j).grenze(),
                                stelle_text(v, s)
                            ),
                            format!(
                                "{name}: {} at {}",
                                grenzmass(v, j).grenze(),
                                stelle_text(v, s)
                            )
                        ),
                        text: name,
                        klasse: "uebergang",
                    }),
                    Kreuzung::Zwischen { innen, aussen } => {
                        let (a, b) = (innen.x(x0), aussen.x(x0));
                        Some(Marke {
                            x: lx.px(lx.mass.her(0.5 * (lx.mass.hin(a) + lx.mass.hin(b)))),
                            titel: format!("{name}: {}", kippt_zwischen(a, b)),
                            text: format!("{name} {}", kippt_zwischen(a, b)),
                            klasse: "uebergang",
                        })
                    }
                    Kreuzung::KeinUebergangImVerlauf => None,
                }
            })
        })
        .collect();
    marken.extend(v.fallwechsel.iter().enumerate().map(|(i, w)| Marke {
        x: lx.px(w.stelle.x(x0)),
        titel: t!(
            format!(
                "{}: Fallwechsel bei {} von „{}“ zu „{}“",
                w.block,
                stelle_text(v, w.stelle),
                w.von,
                w.nach
            ),
            format!(
                "{}: case change at {} from “{}” to “{}”",
                w.block,
                stelle_text(v, w.stelle),
                w.von,
                w.nach
            )
        ),
        text: wechsel_marke(v, i, w),
        klasse: "fallwechsel",
    }));
    for (ende, rand) in [(&v.ende_unten, werte.first()), (&v.ende_oben, werte.last())] {
        if let (Some(text), Some((x, _))) = (ende_marke(ende), rand) {
            marken.push(Marke {
                x: lx.px(*x),
                text: text.to_owned(),
                titel: text.to_owned(),
                klasse: "ende",
            });
        }
    }
    let unten = r.unten();
    staffeln(&mut marken)
        .into_iter()
        .map(|(m, links, y)| {
            view! {
                <g class=m.klasse>
                    <title>{m.titel.clone()}</title>
                    <line x1=m.x y1=OBEN x2=m.x y2=unten/>
                    <text x=links y=y>{m.text.clone()}</text>
                </g>
            }
        })
        .collect_view()
}

/// Eine senkrechte Linie mit Beschriftung am oberen Bildrand.
struct Marke {
    x: f64,
    text: String,
    titel: String,
    klasse: &'static str,
}

/// Ungefähre Breite einer Beschriftung in Pixeln (0.75rem).
fn textbreite(text: &str) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "Länge einer Beschriftung, klein"
    )]
    let zeichen = text.chars().count() as f64;
    zeichen * 6.5
}

/// Legt die Beschriftungen von links nach rechts in Zeilen am oberen Bildrand: rechts der
/// Linie, am rechten Rand links davon; kommt eine der vorigen in derselben Zeile zu nahe,
/// eine Zeile tiefer. Gibt je Marke den linken Rand des Texts und seine Höhe.
fn staffeln(marken: &mut [Marke]) -> Vec<(&Marke, f64, f64)> {
    marken.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut zeilen: Vec<f64> = Vec::new();
    marken
        .iter()
        .map(|m| {
            let breite = textbreite(&m.text);
            let links = if m.x + 3.0 + breite > BREITE - RECHTS {
                m.x - 3.0 - breite
            } else {
                m.x + 3.0
            };
            let zeile = if let Some(i) = zeilen.iter().position(|rechts| links > rechts + 4.0) {
                if let Some(rechts) = zeilen.get_mut(i) {
                    *rechts = links + breite;
                }
                i
            } else {
                zeilen.push(links + breite);
                zeilen.len() - 1
            };
            #[expect(clippy::cast_precision_loss, reason = "wenige Zeilen")]
            let y = OBEN + 12.0 + 13.0 * zeile as f64;
            (m, links, y)
        })
        .collect()
}

fn gitter(lx: Achse, ly: Achse, raster: Option<&[f64]>, r: Rahmen) -> impl IntoView + use<> {
    let unten = r.unten();
    let striche = raster.map_or_else(
        || lx.striche(),
        |r| {
            // Bei vielen Werten nur jeder n-te, damit die Beschriftung lesbar bleibt.
            let jeder = r.len().div_ceil(16).max(1);
            r.iter()
                .step_by(jeder)
                .map(|&wert| achsen::Teilstrich {
                    wert,
                    text: knapp(wert),
                })
                .collect()
        },
    );
    let senkrecht = striche.into_iter().map(move |t| {
        let x = lx.px(t.wert);
        view! {
            <line class="gitter" x1=x y1=OBEN x2=x y2=unten/>
            {r.x_beschriftet.then(|| view! { <text x=x y=unten + 16.0 text-anchor="middle">{t.text.clone()}</text> })}
        }
    });
    let waagerecht = ly.striche().into_iter().map(move |t| {
        let y = ly.px(t.wert);
        view! {
            <line class="gitter" x1=LINKS y1=y x2=BREITE - RECHTS y2=y/>
            <text x=LINKS - 6.0 y=y + 4.0 text-anchor="end">{t.text}</text>
        }
    });
    view! { {senkrecht.collect_view()} {waagerecht.collect_view()} }
}

/// Einflüsse der k-ten Gesuchten je Punkt im Maß ihres Satzes, mit Kopf nach der Form am
/// Ort.
fn einfluss_spalte(v: &VerlaufAntwort, k: usize, gesucht: &GroesseName) -> (Vec<f64>, String) {
    let (bereich_x, einheit_x, einheit_z) = einheiten(v, gesucht);
    let werte = v
        .punkte
        .iter()
        .filter_map(|p| {
            p.einfluesse
                .get(k)
                .map(|e| e.wert * format::mass_faktor(e.form, bereich_x))
        })
        .collect();
    let form_am_ort = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.einfluesse.get(k))
        .map(|e| e.form);
    let kopf = match form_am_ort {
        Some(protokoll::Wirkform::Exponent) | None => t!(
            format!("Exponent über {}", v.ueber),
            format!("Exponent over {}", v.ueber)
        ),
        Some(f) => t!(
            format!(
                "über {} ({})",
                v.ueber,
                format::mass_zusatz(f, bereich_x, einheit_x, einheit_z).trim()
            ),
            format!(
                "over {} ({})",
                v.ueber,
                format::mass_zusatz(f, bereich_x, einheit_x, einheit_z).trim()
            )
        ),
    };
    (werte, kopf)
}

/// Die Zahlen des Verlaufs, markierbar zum Kopieren.
fn tabelle(v: &VerlaufAntwort, k: usize) -> impl IntoView + use<> {
    let gesucht = v
        .gesucht
        .get(k)
        .cloned()
        .unwrap_or_else(|| GroesseName::neu(""));
    let ohne = |werte: Vec<f64>| -> Vec<String> {
        spalte(&werte.into_iter().map(|w| (w, None)).collect::<Vec<_>>())
    };
    let mut spalten = Vec::new();
    let mut koepfe = Vec::new();
    if mass_x(v) == Mass::Log && !ueber_menge(v) {
        spalten.push(ohne(
            v.punkte
                .iter()
                .map(|p| p.stelle.faktor().unwrap_or(f64::NAN))
                .collect(),
        ));
        koepfe.push(t!("Faktor", "Factor").to_owned());
    }
    spalten.push(ohne(v.punkte.iter().map(|p| p.x).collect()));
    spalten.push(ohne(
        v.punkte
            .iter()
            .filter_map(|p| p.werte.get(k).copied())
            .collect(),
    ));
    let (einfluesse, kopf_einfluss) = einfluss_spalte(v, k, &gesucht);
    spalten.push(ohne(einfluesse));
    koepfe.extend([
        titel(&v.verzeichnis, &v.ueber),
        titel(&v.verzeichnis, &gesucht),
        kopf_einfluss,
    ]);
    for (j, n) in v.nachweise.iter().enumerate() {
        let stand: Vec<Option<f64>> = v
            .punkte
            .iter()
            .map(|p| match p.nachweise.get(j) {
                Some(Nachweiswert::Auslastung(a) | Nachweiswert::Abstand(a)) => Some(*a),
                Some(Nachweiswert::NichtBewertbar) | None => None,
            })
            .collect();
        let texte = ohne(stand.iter().map(|a| a.unwrap_or(0.0)).collect());
        spalten.push(
            texte
                .into_iter()
                .zip(stand)
                .map(|(t, a)| if a.is_some() { t } else { "–".to_owned() })
                .collect(),
        );
        koepfe.push(format!("{} {n}", grenzmass(v, j).name()));
    }
    let (jede, gewaehlt) = zeilen_auswahl(v.punkte.len(), v.ort);
    let anzahl = gewaehlt.len();
    let zeilen = gewaehlt
        .into_iter()
        .map(|i| {
            let klasse = (i == v.ort).then_some("ort");
            let zellen = spalten
                .iter()
                .map(|s| view! { <td class="zahl">{s.get(i).cloned().unwrap_or_default()}</td> })
                .collect_view();
            view! { <tr class=klasse>{zellen}</tr> }
        })
        .collect_view();
    let koepfe = koepfe
        .into_iter()
        .map(|t| view! { <th>{t}</th> })
        .collect_view();
    let hinweis = if jede > 1 {
        t!(
            format!(
                "{anzahl} von {} Punkten: jede {jede}. Zeile, dazu Ort und beide Enden; die Zeile des Orts ist hervorgehoben.",
                v.punkte.len()
            ),
            format!(
                "{anzahl} of {} points: every {jede}th row, plus location and both ends; the location's row is highlighted.",
                v.punkte.len()
            )
        )
    } else {
        t!(
            format!("{anzahl} Punkte; die Zeile des Orts ist hervorgehoben."),
            format!("{anzahl} points; the location's row is highlighted.")
        )
    };
    view! {
        <div class="verlauf-zahlen">
            <table>
                <thead><tr>{koepfe}</tr></thead>
                <tbody>{zeilen}</tbody>
            </table>
        </div>
        <p class="rest">{hinweis}</p>
    }
}

/// Höchstzahl der Zeilen der Zahlentabelle; die Kurve zeigt alle Punkte.
const TABELLE_ZEILEN: usize = 41;

/// Zeilen der Tabelle: jede n-te vom Ort aus, dazu Ort und beide Enden, höchstens
/// [`TABELLE_ZEILEN`]. Gibt n und die Indizes aufsteigend.
fn zeilen_auswahl(anzahl: usize, ort: usize) -> (usize, Vec<usize>) {
    if anzahl <= TABELLE_ZEILEN {
        return (1, (0..anzahl).collect());
    }
    // Vom Ort aus je Seite höchstens (anzahl - 1) / jede Zeilen, mit den Enden zusammen
    // höchstens TABELLE_ZEILEN.
    let jede = (anzahl - 1).div_ceil(TABELLE_ZEILEN - 3);
    let indizes = (0..anzahl)
        .filter(|&i| i == 0 || i + 1 == anzahl || i.abs_diff(ort) % jede == 0)
        .collect();
    (jede, indizes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabelle_hoechstens_41_zeilen() {
        for (anzahl, ort) in [
            (201, 100),
            (201, 0),
            (201, 200),
            (150, 37),
            (41, 20),
            (5, 2),
        ] {
            let (_, z) = zeilen_auswahl(anzahl, ort);
            assert!(z.len() <= TABELLE_ZEILEN, "{anzahl}/{ort}: {}", z.len());
            assert!(z.contains(&0) && z.contains(&ort) && z.contains(&(anzahl - 1)));
            assert!(z.windows(2).all(|w| w[0] < w[1]));
        }
        assert_eq!(zeilen_auswahl(201, 100).0, 6);
    }
}
