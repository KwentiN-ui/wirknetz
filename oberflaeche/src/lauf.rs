//! Verlauf über x (Scheibe 7): gelöste Felder einer Frage als Kurven über ihrer Laufgröße.
//!
//! Zwei Teile: eine Karte je gesuchtem Verlauf im Ergebniskopf (kleine Kurve, Größtwert)
//! und die Ansicht in der Mitte: alle Verläufe einer Laufgröße untereinander über einer
//! gemeinsamen Achse wie Schnittgrößenverläufe, darüber eine schematische Linie mit den
//! Bedingungen an Stellen, darunter die Nachweise für alle Stellen als Auslastung. Ein
//! Fadenkreuz zeigt die Werte aller Verläufe an derselben Stelle.
//!
//! Begriff: „Verlauf über x“ (über `t`) ist die Kurve eines Felds über seiner Laufgröße;
//! „Verlauf“ allein bleibt die Kurve einer gesuchten Größe über einer bekannten.

use std::fmt::Write as _;

use leptos::prelude::*;
use protokoll::{
    Antwort, BandAnfrage, Bandantwort, Bandherkunft, Frage, GeisterAnfrage, Geisterantwort,
    GroesseName, Laufbedingung, Laufbewertung, Laufbild, Laufkurve, Laufmarke, Markenart,
    Verzeichnis,
};

use crate::format::mit_einheit;
use crate::werkzeuge::Antwortstand;

/// Öffnet die Ansicht „Verlauf über x“ in der Mitte; die Werkbank stellt es bereit.
#[derive(Clone, Copy)]
pub(crate) struct LaufZeigen(pub(crate) Callback<()>);

/// Titel des Reiters „Verlauf über x“, `None` ohne Verläufe; die Werkbank stellt ihn
/// bereit, [`LaufKarten`] setzt ihn aus der Antwort.
#[derive(Clone, Copy)]
pub(crate) struct LaufReiter(pub(crate) RwSignal<Option<String>>);

/// Breite des Bilds in Einheiten der viewBox.
const BREITE: f64 = 800.0;
/// Rand links für die Beschriftung der Streifen.
const LINKS: f64 = 190.0;
/// Platz der Skala links vom Streifen.
const SKALA: f64 = 44.0;
/// Rand rechts.
const RECHTS: f64 = 64.0;
/// Höhe eines Streifens.
const STREIFEN: f64 = 92.0;
/// Abstand zwischen zwei Streifen.
const LUECKE: f64 = 14.0;
/// Höhe der schematischen Linie oben.
const SCHEMA: f64 = 66.0;
/// Höhe der Achse unten.
const ACHSE: f64 = 40.0;

/// Titel des Reiters: „Verlauf über x“, bei mehreren Laufgrößen „Verläufe über x, t“.
pub(crate) fn reitertitel(a: Option<&Antwort>) -> String {
    let namen: Vec<String> = a
        .map(|a| a.laeufe.iter().map(|l| l.lauf.to_string()).collect())
        .unwrap_or_default();
    match namen.as_slice() {
        [] => t!("Verlauf über x", "Plot over x").to_owned(),
        [n] => t!(format!("Verlauf über {n}"), format!("Plot over {n}")),
        _ => t!(
            format!("Verläufe über {}", namen.join(", ")),
            format!("Plots over {}", namen.join(", "))
        ),
    }
}

fn einheit<'v>(v: &'v Verzeichnis, n: &GroesseName) -> &'v str {
    v.groesse(n).map_or("", |g| g.einheit.as_str())
}

/// Beschreibung vor dem Zeichen: „Durchbiegung w“, ohne Beschreibung nur „w“.
fn benannt_text(v: &Verzeichnis, n: &GroesseName) -> String {
    match v.groesse(n).map(|g| g.beschreibung.as_str()) {
        Some(b) if !b.is_empty() => format!("{b} {n}"),
        _ => n.to_string(),
    }
}

fn wert(v: &Verzeichnis, n: &GroesseName, x: f64) -> String {
    mit_einheit(x, einheit(v, n), 4)
}

/// Pfad einer Kurve; Lücken (`NaN`) unterbrechen ihn, an doppelten Stellen fällt er
/// senkrecht.
fn pfad(x: &[f64], y: &[f64], px: impl Fn(f64) -> f64, py: impl Fn(f64) -> f64) -> String {
    let mut d = String::new();
    let mut neu = true;
    for (xi, yi) in x.iter().zip(y) {
        if !yi.is_finite() {
            neu = true;
            continue;
        }
        let befehl = if neu { 'M' } else { 'L' };
        let _ = write!(d, "{befehl}{:.1},{:.1} ", px(*xi), py(*yi));
        neu = false;
    }
    d
}

/// Kleinster und größter Wert über mehreren Reihen, immer mit der Null.
fn spanne<'a>(reihen: impl Iterator<Item = &'a [f64]>) -> (f64, f64) {
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for r in reihen {
        for v in r.iter().filter(|v| v.is_finite()) {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if hi - lo <= f64::EPSILON * hi.abs().max(lo.abs()).max(1e-300) {
        // Flach (auch ganz null): eine Einheit Luft um die Null.
        let m = hi.abs().max(lo.abs()).max(1.0);
        return (lo - m, hi + m);
    }
    // Luft nur auf der Seite, auf der der Verlauf von der Null weg reicht.
    let luft = 0.08 * (hi - lo);
    (
        if lo < 0.0 { lo - luft } else { lo },
        if hi > 0.0 { hi + luft } else { hi },
    )
}

/// Einheit mit Vorsatz für einen Streifen, passend zum größten Betrag (`m` → `mm`,
/// `N*m` → `kN*m`), und der Faktor, mit dem die Werte in sie umgerechnet werden.
fn mit_vorsatz(einheit: &str, groesst: f64) -> (f64, String) {
    if !crate::format::MIT_VORSATZ.contains(&einheit)
        || !groesst.is_finite()
        || groesst == 0.0
        || (0.1..1e4).contains(&groesst)
    {
        return (1.0, einheit.to_owned());
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Zehnerpotenz eines endlichen Werts, klein"
    )]
    let hoch = ((groesst.log10() / 3.0).floor() as i32 * 3).clamp(-12, 12);
    let vorsatz = match hoch {
        -12 => "p",
        -9 => "n",
        -6 => "µ",
        -3 => "m",
        3 => "k",
        6 => "M",
        9 => "G",
        12 => "T",
        _ => return (1.0, einheit.to_owned()),
    };
    (10f64.powi(-hoch), format!("{vorsatz}{einheit}"))
}

/// Wert einer Reihe an der Stelle `x` (linear; an einer doppelten Stelle der linke Wert).
fn an_stelle(xs: &[f64], ys: &[f64], x: f64) -> Option<f64> {
    let i = xs.partition_point(|v| *v < x);
    if i == 0 {
        return ys.first().copied().filter(|v| v.is_finite());
    }
    if i >= xs.len() {
        return ys.last().copied().filter(|v| v.is_finite());
    }
    let (x0, x1, y0, y1) = (*xs.get(i - 1)?, *xs.get(i)?, *ys.get(i - 1)?, *ys.get(i)?);
    let y = if x1 > x0 {
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    } else {
        y0
    };
    y.is_finite().then_some(y)
}

/// Sprung einer Reihe an einer doppelten Stelle: rechts minus links.
fn sprung(xs: &[f64], ys: &[f64], x: f64) -> Option<f64> {
    let i = xs.windows(2).position(|w| match w {
        [a, b] => a.to_bits() == b.to_bits() && (a - x).abs() <= 1e-9 * x.abs().max(1.0),
        _ => false,
    })?;
    Some(ys.get(i + 1)? - ys.get(i)?)
}

/// Karten im Ergebniskopf: je gesuchtem Verlauf eine kleine Kurve mit Größtwert. Ein Klick
/// öffnet die Ansicht „Verlauf über x“.
#[component]
pub(crate) fn LaufKarten() -> impl IntoView {
    let Some(st) = use_context::<Antwortstand>() else {
        return ().into_any();
    };
    let zeigen = use_context::<LaufZeigen>();
    if let Some(reiter) = use_context::<LaufReiter>() {
        Effect::new(move |_| {
            let titel = st.antwort.with(|a| {
                a.as_ref()
                    .filter(|a| !a.laeufe.is_empty())
                    .map(|a| reitertitel(Some(a)))
            });
            if reiter.0.get_untracked() != titel {
                reiter.0.set(titel);
            }
        });
    }
    (move || {
        let a = st.antwort.get()?;
        let v = a.verzeichnis.clone();
        Some(
            a.laeufe
                .iter()
                .flat_map(|bild| {
                    bild.kurven
                        .iter()
                        .filter(|k| k.gesucht)
                        .map(|k| karte(bild, k, &v, zeigen))
                        .collect::<Vec<_>>()
                })
                .collect_view(),
        )
    })
    .into_any()
}

#[expect(
    clippy::many_single_char_names,
    reason = "Koordinaten x, y wie in den Nachbarn"
)]
fn karte(bild: &Laufbild, k: &Laufkurve, v: &Verzeichnis, zeigen: Option<LaufZeigen>) -> AnyView {
    let (w, h) = (96.0, 28.0);
    let (lo, hi) = spanne(std::iter::once(k.werte.as_slice()));
    let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
    let sx = |x: f64| 2.0 + (w - 4.0) * (x - x0) / (x1 - x0).max(f64::MIN_POSITIVE);
    let sy = |y: f64| h - 2.0 - (h - 4.0) * (y - lo) / (hi - lo);
    let d = pfad(&bild.x, &k.werte, sx, sy);
    let null = sy(0.0);
    let gross = k.groesster_betrag();
    let groesst = gross.map(|(_, y)| wert(v, &k.feld, y)).unwrap_or_default();
    let punkt = gross.and_then(|(i, y)| Some((sx(*bild.x.get(i)?), sy(y))));
    let name = benannt_text(v, &k.feld);
    let lauf = bild.lauf.to_string();
    let titel = t!(
        format!("{name} über {lauf}; Klick öffnet die Ansicht „Verlauf über {lauf}“"),
        format!("{name} over {lauf}; click opens the view “Plot over {lauf}”")
    );
    view! {
        <button
            type="button"
            class="kopf-wert lauf-karte"
            data-lauf-karte=k.feld.to_string()
            title=titel
            on:click=move |_| {
                if let Some(z) = zeigen {
                    z.0.run(());
                }
            }
        >
            <span class="kopf-name">{crate::werkzeuge::benannt(&k.feld, v)}</span>
            <svg class="lauf-klein" width=w height=h viewBox=format!("0 0 {w} {h}") aria-hidden="true">
                <line class="null" x1="2" y1=null x2=w - 2.0 y2=null/>
                <path class="kurve" d=d/>
                {punkt.map(|(cx, cy)| view! { <circle class="marke" cx=cx cy=cy r="2.5"/> })}
            </svg>
            <span class="kopf-zahl lauf-groesst" data-groesst="">
                <span class="lauf-art">{t!("größter Betrag ", "peak ")}</span>{groesst}
            </span>
        </button>
    }
    .into_any()
}

/// Statt der Waage, wenn der Kern für eine Frage mit Verläufen keinen Einfluss bestimmen
/// konnte: warum.
#[component]
pub(crate) fn EinflussOffen() -> impl IntoView {
    let Some(st) = use_context::<Antwortstand>() else {
        return ().into_any();
    };
    (move || {
        let grund = st
            .antwort
            .with(|a| a.as_ref().and_then(|a| a.einfluss_offen.clone()))?;
        Some(view! {
            <p class="lauf-einfluss-offen" data-einfluss-offen="">
                {t!(
                    format!("Einfluss und Grenzabstände fehlen hier: {grund}."),
                    format!("Influence and limit margins are missing here: {grund}.")
                )}
            </p>
        })
    })
    .into_any()
}

/// Die Ansicht „Verlauf über x“: je Laufgröße ein Bild mit allen Verläufen untereinander.
#[component]
pub(crate) fn Laufansicht() -> impl IntoView {
    let Some(st) = use_context::<Antwortstand>() else {
        return ().into_any();
    };
    let erkunden = use_context::<crate::erkunden::Erkunden>();
    let geister = geister_ressource(st.antwort);
    // Erst nach dem Hydrieren lesen (Effekte laufen nur im Browser): Die Ressource gibt es
    // auf dem Server nicht, ein Lesen im Bild ergäbe dort eine andere Gestalt.
    let geist = RwSignal::new(None::<Geisterantwort>);
    Effect::new(move |_| geist.set(geister.get().flatten()));
    // Band um die Verläufe: im Hintergrund nach der Antwort, gezeigt nur zur selben Frage.
    let (band_frage, band_ressource) = band_ressource(st.antwort);
    let band = RwSignal::new(None::<Bandstand>);
    Effect::new(move |_| band.set(band_ressource.get().flatten()));
    view! {
        <div class="lauf-ansicht" class:veraltet=move || st.veraltet.get()>
            {move || {
                let Some(a) = st.antwort.get() else {
                    return view! { <p class="rest">{t!("Die Verläufe erscheinen mit der ersten Antwort.", "The plots appear with the first answer.")}</p> }.into_any();
                };
                if a.laeufe.is_empty() {
                    return view! { <p class="rest">{t!(
                        "Diese Frage hat keine Verläufe. Ein Verlauf entsteht, wenn das Modell eine Laufgröße hat (domain x …) und die Frage nach einem Feld wie w sucht.",
                        "This question has no plots over a domain. One appears when the model has a domain (domain x …) and the question seeks a field such as w."
                    )}</p> }.into_any();
                }
                // Beim Ziehen einer bekannten Größe: die Kurven vom Beginn der Geste, blass.
                let vorher = erkunden.and_then(|e| e.lauf_bezug.get()).unwrap_or_default();
                // Beim Überfahren einer bekannten Größe im Einfluss: Geisterkurven ±10 %.
                let geist = geist.get();
                let band = band.get().filter(|(f, _)| band_frage.with(|z| z.as_ref() == Some(f))).map(|(_, b)| b);
                a.laeufe
                    .iter()
                    .map(|bild| {
                        let alt = vorher.iter().find(|b| b.lauf == bild.lauf).cloned();
                        let geist = geist.as_ref().and_then(|g| {
                            let b = g.laeufe.iter().find(|l| l.lauf == bild.lauf)?;
                            Some((g.bekannt.clone(), b.clone()))
                        });
                        let band = band.as_ref().and_then(|b| Bandteil::aus(b, &bild.lauf));
                        view! { <LaufBildAnsicht bild=bild.clone() alt geist band v=a.verzeichnis.clone()/> }
                    })
                    .collect_view()
                    .into_any()
            }}
        </div>
    }
    .into_any()
}

/// Geisterkurven der bekannten Größe unter dem Zeiger (Zeile im Einfluss), solange die
/// Antwort Verläufe hat; ohne Zeiger `None`.
fn geister_ressource(antwort: RwSignal<Option<Antwort>>) -> LocalResource<Option<Geisterantwort>> {
    let auswahl = use_context::<crate::auswahl::Auswahl>();
    let abfrage = leptos_router::hooks::use_query_map();
    let ziel = Memo::new(move |_| {
        let bekannt = auswahl?.zeiger.get()?;
        let modell = antwort.with(|a| {
            a.as_ref()
                .filter(|a| !a.laeufe.is_empty() && a.einfluss_offen.is_none())
                .map(|a| a.modell.clone())
        })?;
        let frage = abfrage.with(|q| crate::api::frage_aus(&modell, q));
        frage
            .groessen
            .iter()
            .any(|e| e.groesse == bekannt && matches!(e.rolle, protokoll::Rolle::Bekannt(_)))
            .then_some((frage, bekannt))
    });
    LocalResource::new(move || {
        let ziel = ziel.get();
        async move {
            let (frage, bekannt) = ziel?;
            crate::api::geister_holen(GeisterAnfrage { frage, bekannt })
                .await
                .ok()?
                .ok()
        }
    })
}

/// Das Band um die Verläufe zur Frage der Antwort, solange keine Geste läuft: die Frage,
/// für die gerechnet wird (`None` ohne Verläufe oder während einer Geste), und die
/// Ressource mit Frage und Antwort.
fn band_ressource(
    antwort: RwSignal<Option<Antwort>>,
) -> (Memo<Option<Frage>>, LocalResource<Option<Bandstand>>) {
    let erkunden = use_context::<crate::erkunden::Erkunden>();
    let abfrage = leptos_router::hooks::use_query_map();
    let ziel = Memo::new(move |_| {
        if erkunden.is_some_and(|e| e.lauf_bezug.with(Option::is_some)) {
            return None;
        }
        let modell = antwort.with(|a| {
            a.as_ref()
                .filter(|a| !a.laeufe.is_empty())
                .map(|a| a.modell.clone())
        })?;
        Some(abfrage.with(|q| crate::api::frage_aus(&modell, q)))
    });
    let ressource = LocalResource::new(move || {
        let frage = ziel.get();
        async move {
            let frage = frage?;
            let antwort = crate::api::band_holen(BandAnfrage {
                frage: frage.clone(),
            })
            .await
            .ok()?
            .ok()?;
            Some((frage, antwort))
        }
    });
    (ziel, ressource)
}

/// Ein geholtes Band mit der Frage, für die es gerechnet ist.
type Bandstand = (Frage, Bandantwort);

/// Was ein Laufbild vom Band braucht: der Kasten (für den Satz unter dem Bild) und die
/// Bänder seiner Laufgröße, oder warum es keine gibt.
#[derive(Clone, PartialEq)]
struct Bandteil {
    kasten: Vec<protokoll::Bandgroesse>,
    kurven: Result<Vec<protokoll::Bandkurve>, String>,
    nachweise: Result<Vec<protokoll::Bandnachweis>, String>,
}

impl Bandteil {
    /// `None` ohne Kasten (die Frage hat nichts Unsicheres und keinen Bereich).
    fn aus(b: &Bandantwort, lauf: &GroesseName) -> Option<Self> {
        if b.kasten.is_empty() {
            return None;
        }
        Some(Self {
            kasten: b.kasten.clone(),
            kurven: b.baender.as_ref().map_err(Clone::clone).map(|l| {
                l.iter()
                    .find(|l| &l.lauf == lauf)
                    .map(|l| l.kurven.clone())
                    .unwrap_or_default()
            }),
            nachweise: b.baender.as_ref().map_err(Clone::clone).map(|l| {
                l.iter()
                    .find(|l| &l.lauf == lauf)
                    .map(|l| l.nachweise.clone())
                    .unwrap_or_default()
            }),
        })
    }
}

/// Ein Band im Streifen: Stellen (Einheit der Laufgröße), unten und oben (skaliert wie der
/// Streifen).
#[derive(Clone)]
struct Band {
    x: Vec<f64>,
    unten: Vec<f64>,
    oben: Vec<f64>,
}

/// Geisterkurven ±10 % aus den Änderungen `dx`, `dwerte` an den Stützstellen `x` mit
/// Werten `werte`, skaliert mit `faktor`; `None`, wenn die Längen nicht passen.
fn geist_aus(x: &[f64], werte: &[f64], dx: &[f64], dwerte: &[f64], faktor: f64) -> Option<Geist> {
    if dx.len() != x.len() || dwerte.len() != werte.len() {
        return None;
    }
    let seite = |vz: f64| {
        let xs = x.iter().zip(dx).map(|(x, d)| x + vz * d).collect();
        let ys = werte
            .iter()
            .zip(dwerte)
            .map(|(w, d)| (w + vz * d) * faktor)
            .collect();
        (xs, ys)
    };
    Some([seite(1.0), seite(-1.0)])
}

/// Eine Geisterkurve im Streifen: Stützstellen (Einheit der Laufgröße) und Werte (skaliert
/// wie der Streifen), für +10 % und −10 %.
type Geist = [(Vec<f64>, Vec<f64>); 2];

/// Ein Streifen der Ansicht: Kurve eines Verlaufs oder Auslastung eines Nachweises.
#[derive(Clone)]
struct Streifen {
    /// Beschriftung links.
    titel: String,
    /// Einheit der Werte (Auslastung: `%`).
    einheit: String,
    /// Werte an den Stützstellen.
    werte: Vec<f64>,
    /// Werte vor der Geste, blass.
    alt: Option<Vec<f64>>,
    /// Geisterkurven für ±10 % der überfahrenen bekannten Größe.
    geister: Option<Geist>,
    /// Band über die unsicheren Größen und Bereiche der Frage.
    band: Option<Band>,
    /// Gesucht: kräftiger gezeichnet.
    gesucht: bool,
    /// Grenzlinie (Auslastung 100 %, Abstand 0).
    grenze: Option<f64>,
    /// Kennung für Skripte.
    kennung: String,
    /// Der Verlauf, falls es einer ist (für Marken).
    feld: Option<GroesseName>,
    /// Ungünstigste Stelle eines Nachweises.
    stelle: Option<f64>,
}

impl Streifen {
    /// Kleinster und größter Wert der Skala: Kurve, Kurve vor der Geste, Grenze und Band
    /// (Geister nicht: die Skala springt nicht beim Überfahren).
    fn spanne(&self) -> (f64, f64) {
        let (lo, hi) = spanne(
            std::iter::once(self.werte.as_slice())
                .chain(self.alt.as_deref())
                .chain(self.grenze.as_ref().map(std::slice::from_ref))
                .chain(
                    self.band
                        .iter()
                        .flat_map(|b| [b.unten.as_slice(), b.oben.as_slice()]),
                ),
        );
        // Geht das Band eines Nachweises über die Grenze, Luft darüber, damit der rote Teil
        // deutlich zu sehen ist (Auslastung mindestens bis 110 %).
        match (self.grenze, &self.band) {
            (Some(g), Some(b)) if self.einheit == "%" => {
                let groesst = b
                    .oben
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold(g, f64::max);
                if groesst > g {
                    (lo, hi.max(groesst + 0.25 * (groesst - lo)).max(1.1 * g))
                } else {
                    (lo, hi)
                }
            }
            (Some(g), Some(b)) => {
                let kleinst = b
                    .unten
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold(g, f64::min);
                if kleinst < g {
                    (lo.min(kleinst - 0.25 * (hi - kleinst)), hi)
                } else {
                    (lo, hi)
                }
            }
            _ => (lo, hi),
        }
    }
}

#[component]
fn LaufBildAnsicht(
    bild: Laufbild,
    alt: Option<Laufbild>,
    geist: Option<(GroesseName, protokoll::Geisterbild)>,
    band: Option<Bandteil>,
    v: Verzeichnis,
) -> impl IntoView {
    let bandkurven: &[protokoll::Bandkurve] = band
        .as_ref()
        .and_then(|b| b.kurven.as_deref().ok())
        .unwrap_or_default();
    let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
    let breite = BREITE - LINKS - RECHTS;
    let px = move |x: f64| LINKS + breite * (x - x0) / (x1 - x0).max(f64::MIN_POSITIVE);
    let lauf_einheit = einheit(&v, &bild.lauf).to_owned();

    // Streifen: Verläufe nach Stufe absteigend (V, M, phi, w), ohne Stufe am Ende; dann die
    // Nachweise.
    let mut kurven: Vec<&Laufkurve> = bild.kurven.iter().collect();
    kurven.sort_by_key(|k| std::cmp::Reverse(k.stufe.map_or(-1, i16::from)));
    let mut streifen: Vec<Streifen> = kurven
        .iter()
        .map(|k| {
            // Werte in einer Einheit mit passendem Vorsatz, wie in den Karten.
            let groesst = k.groesster_betrag().map_or(0.0, |(_, y)| y.abs());
            let (faktor, einheit) = mit_vorsatz(einheit(&v, &k.feld), groesst);
            let skaliert = |w: &[f64]| w.iter().map(|y| y * faktor).collect::<Vec<_>>();
            Streifen {
                titel: benannt_text(&v, &k.feld),
                einheit,
                werte: skaliert(&k.werte),
                alt: alt
                    .as_ref()
                    .and_then(|a| a.kurve(&k.feld))
                    .filter(|_| alt.as_ref().is_some_and(|a| a.x.len() == bild.x.len()))
                    .map(|a| skaliert(&a.werte)),
                geister: geist
                    .as_ref()
                    .and_then(|(_, g)| g.kurven.iter().find(|d| d.feld == k.feld))
                    .and_then(|d| geist_aus(&bild.x, &k.werte, &d.dx, &d.dwerte, faktor)),
                band: bandkurven
                    .iter()
                    .find(|b| b.feld == k.feld)
                    .filter(|b| b.unten.len() == b.x.len() && b.oben.len() == b.x.len())
                    .map(|b| Band {
                        x: b.x.clone(),
                        unten: skaliert(&b.unten),
                        oben: skaliert(&b.oben),
                    }),
                gesucht: k.gesucht,
                grenze: None,
                kennung: k.feld.to_string(),
                feld: Some(k.feld.clone()),
                stelle: None,
            }
        })
        .collect();
    let bandnachweise: &[protokoll::Bandnachweis] = band
        .as_ref()
        .and_then(|b| b.nachweise.as_deref().ok())
        .unwrap_or_default();
    for n in &bild.nachweise {
        let (faktor, einheit, grenze) = match n.bewertung {
            Laufbewertung::Auslastung => (100.0, "%".to_owned(), 100.0),
            Laufbewertung::Abstand => (1.0, String::new(), 0.0),
        };
        let skaliert = |w: &[f64]| w.iter().map(|y| y * faktor).collect::<Vec<_>>();
        streifen.push(Streifen {
            titel: n.block.name().to_string(),
            einheit,
            werte: skaliert(&n.werte),
            alt: None,
            geister: geist
                .as_ref()
                .and_then(|(_, g)| g.nachweise.iter().find(|d| d.block == n.block))
                .and_then(|d| geist_aus(&bild.x, &n.werte, &d.dx, &d.dwerte, faktor)),
            band: bandnachweise
                .iter()
                .find(|b| b.block == n.block)
                .filter(|b| b.unten.len() == b.x.len() && b.oben.len() == b.x.len())
                .map(|b| Band {
                    x: b.x.clone(),
                    unten: skaliert(&b.unten),
                    oben: skaliert(&b.oben),
                }),
            gesucht: false,
            grenze: Some(grenze),
            kennung: format!("nachweis:{}", n.block.name()),
            feld: None,
            stelle: n.stelle,
        });
    }
    let hoehe = SCHEMA + anzahl(streifen.len()) * (STREIFEN + LUECKE) + ACHSE;
    let oben = |i: usize| SCHEMA + anzahl(i) * (STREIFEN + LUECKE);

    // Zeiger: Stelle unter dem Fadenkreuz.
    let zeiger = RwSignal::new(None::<f64>);
    let svg_ref = NodeRef::<leptos::svg::Svg>::new();
    let bewege = move |ev: leptos::ev::PointerEvent| {
        let Some(svg) = svg_ref.get() else {
            return;
        };
        let r = svg.get_bounding_client_rect();
        if r.width() <= 0.0 {
            return;
        }
        let vx = (f64::from(ev.client_x()) - r.left()) * BREITE / r.width();
        let x = x0 + (vx - LINKS) / breite * (x1 - x0);
        zeiger.set((x0..=x1).contains(&x).then_some(x));
    };

    let bruch = bild
        .bruchstellen
        .iter()
        .map(|b| {
            let x = px(*b);
            view! { <line class="lauf-bruch" x1=x y1=SCHEMA - 8.0 x2=x y2=hoehe - ACHSE/> }
        })
        .collect_view();

    let schema = schema(&bild, &v, px);
    // Legende der Geisterkurven: welche Größe, welche Linie.
    let legende = geist.as_ref().map(|(g, _)| {
        let name = benannt_text(&v, g);
        let x = BREITE - RECHTS;
        view! {
            <g class="geist-legende" data-geist-legende=g.to_string()>
                <line class="kurve geist plus" x1=x - 250.0 y1="10" x2=x - 226.0 y2="10"/>
                <text class="geist-text" x=x - 222.0 y="14">{t!(format!("{name} +10 %"), format!("{name} +10 %"))}</text>
                <line class="kurve geist minus" x1=x - 110.0 y1="10" x2=x - 86.0 y2="10"/>
                <text class="geist-text" x=x - 82.0 y="14">{t!(format!("{name} −10 %"), format!("{name} −10 %"))}</text>
            </g>
        }
    });

    let streifen_ansicht = streifen
        .iter()
        .enumerate()
        .map(|(i, s)| streifen_bild(s, oben(i), &bild, &v, px))
        .collect_view();

    // Achse unten.
    let unten = hoehe - ACHSE;
    let teile = crate::achsen::linear(x0, x1)
        .into_iter()
        .map(|t| {
            let x = px(t.wert);
            view! {
                <line class="teilstrich" x1=x y1=unten x2=x y2=unten + 5.0/>
                <text class="achse-text" x=x y=unten + 18.0 text-anchor="middle">{t.text}</text>
            }
        })
        .collect_view();
    let achsentitel = {
        let e = crate::format::einheit_schoen(&lauf_einheit);
        let n = benannt_text(&v, &bild.lauf);
        if e.is_empty() || e == "1" {
            n
        } else {
            format!("{n} [{e}]")
        }
    };

    // Fadenkreuz mit Werten aller Streifen.
    let xs = bild.x.clone();
    let st2 = streifen.clone();
    let lauf_name = bild.lauf.clone();
    let v2 = v.clone();
    let kreuz = move || {
        let x = zeiger.get()?;
        let sx = px(x);
        let werte = st2
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let y = an_stelle(&xs, &s.werte, x)?;
                let (lo, hi) = s.spanne();
                let py = oben(i) + STREIFEN - STREIFEN * (y - lo) / (hi - lo);
                let mut text = mit_einheit(y, &s.einheit, 4);
                // Mit Band: die Spanne an dieser Stelle dahinter.
                if let Some(b) = &s.band
                    && let (Some(u), Some(o)) = (an_stelle(&b.x, &b.unten, x), an_stelle(&b.x, &b.oben, x))
                {
                    let _ = write!(text, " ({} … {})", mit_einheit(u, "", 3), mit_einheit(o, "", 3));
                }
                Some(view! {
                    <circle class="kreuz-punkt" cx=sx cy=py r="3"/>
                    <text class="kreuz-wert" x=sx + 6.0 y=py - 5.0 data-kreuz=s.kennung.clone()>{text}</text>
                })
            })
            .collect_view();
        let stelle = format!(
            "{lauf_name} = {}",
            mit_einheit(x, einheit(&v2, &lauf_name), 4)
        );
        Some(view! {
            <g class="lauf-kreuz">
                <line class="kreuz" x1=sx y1=SCHEMA - 10.0 x2=sx y2=hoehe - ACHSE/>
                <text class="kreuz-stelle" x=sx y=SCHEMA - 14.0 text-anchor="middle" data-kreuz-stelle="">{stelle}</text>
                {werte}
            </g>
        })
    };

    let bandsatz = band.as_ref().map(|b| bandsatz(b, &v));
    let aria = t!(
        format!("Verläufe über {}", bild.lauf),
        format!("Plots over {}", bild.lauf)
    );
    view! {
        <div class="lauf-bild" data-lauf=bild.lauf.to_string()>
            <svg
                node_ref=svg_ref
                class="lauf-svg"
                width="100%"
                viewBox=format!("0 0 {BREITE} {hoehe}")
                role="img"
                aria-label=aria
                on:pointermove=bewege
                on:pointerleave=move |_| zeiger.set(None)
            >
                {schema}
                {legende}
                {bruch}
                {streifen_ansicht}
                <line class="achse" x1=LINKS y1=unten x2=BREITE - RECHTS y2=unten/>
                {teile}
                <text class="achse-titel" x=(LINKS + BREITE - RECHTS) / 2.0 y=hoehe - 4.0 text-anchor="middle">{achsentitel}</text>
                {kreuz}
            </svg>
            {bandsatz}
        </div>
    }
}

/// Der Satz unter dem Bild zum Band: welche Größen über welche Spanne laufen, oder warum
/// es kein Band gibt.
fn bandsatz(b: &Bandteil, v: &Verzeichnis) -> AnyView {
    let groessen = b
        .kasten
        .iter()
        .map(|k| {
            let woher = match k.herkunft {
                Bandherkunft::Unsicher => t!("unsicher", "uncertain"),
                Bandherkunft::Bereich => t!("Bereich der Frage", "range of the question"),
            };
            format!(
                "{} {} … {} ({woher})",
                benannt_text(v, &k.groesse),
                wert(v, &k.groesse, k.von),
                wert(v, &k.groesse, k.bis)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    match &b.kurven {
        Ok(kurven) if !kurven.is_empty() => {
            // Größen, die keinen Verlauf ändern, eigens nennen: Ihr Band ist nur die Kurve.
            let ohne: Vec<String> = b
                .kasten
                .iter()
                .filter(|k| {
                    !kurven.iter().any(|c| c.wirkende.contains(&k.groesse))
                        && !b
                            .nachweise
                            .as_ref()
                            .is_ok_and(|n| n.iter().any(|c| c.wirkende.contains(&k.groesse)))
                })
                .map(|k| k.groesse.to_string())
                .collect();
            let ohne = (!ohne.is_empty()).then(|| {
                let n = ohne.join(", ");
                t!(
                    format!(" {n} ändert keinen Verlauf."),
                    format!(" {n} changes no plot.")
                )
            });
            view! {
                <p class="lauf-band-satz" data-band-satz="">
                    <span class="band-muster"></span>
                    {t!(
                        format!("Band: kleinster und größter Wert jedes Verlaufs, wenn diese Größen ihre Spanne durchlaufen: {groessen}."),
                        format!("Band: smallest and largest value of each plot while these quantities run through their span: {groessen}.")
                    )}
                    {ohne}
                    <span class="leise">{t!(
                        " Gerechnet an allen Ecken; ein Extrem im Inneren der Spannen fehlt darin.",
                        " Computed at all corners; an extreme inside the spans is not included."
                    )}</span>
                </p>
            }
            .into_any()
        }
        Ok(_) => ().into_any(),
        Err(grund) => view! {
            <p class="lauf-band-satz fehler" data-band-fehler="">
                {t!(format!("Kein Band um die Verläufe: {grund}."), format!("No band around the plots: {grund}."))}
            </p>
        }
        .into_any(),
    }
}

/// Werte mit Einheit in einer Formel wie überall in der Oberfläche: `0[1/s]` wird `0`,
/// `20[kN]` wird `20 kN`.
fn einheiten_schoen(formel: &str) -> String {
    let mut aus = String::with_capacity(formel.len());
    let mut rest = formel;
    while let Some(auf) = rest.find('[') {
        let (vor, nach) = rest.split_at(auf);
        let Some(zu) = nach.find(']') else {
            break;
        };
        let einheit = nach.get(1..zu).unwrap_or_default();
        // Die Zahl unmittelbar davor (Ziffern, Punkt, Exponent).
        let zahl_anfang = vor
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
            .last()
            .map_or(vor.len(), |(i, _)| i);
        let zahl = vor.get(zahl_anfang..).unwrap_or_default();
        aus.push_str(vor);
        match zahl.parse::<f64>() {
            Ok(w) if w == 0.0 => {}
            Ok(_) => {
                aus.push(' ');
                aus.push_str(&crate::format::einheit_schoen(einheit));
            }
            // Keine Zahl davor (etwa ein Index): unverändert.
            Err(_) => aus.push_str(nach.get(..=zu).unwrap_or_default()),
        }
        rest = nach.get(zu + 1..).unwrap_or_default();
    }
    aus.push_str(rest);
    aus
}

/// Die schematische Linie mit den Bedingungen an Stellen: an jeder Stelle eine neutrale
/// Marke (gefüllt, wenn ein Wert festliegt; offen, wenn nur Ableitungen), daneben die
/// Bedingungen als Formeln. Keine Lagerzeichen: Die Laufgröße kann ein Ort, eine Zeit oder
/// etwas anderes sein, die Bedingung ein Lager, ein Anfangswert oder eine Temperatur.
fn schema(bild: &Laufbild, v: &Verzeichnis, px: impl Fn(f64) -> f64) -> AnyView {
    let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
    let y = 26.0;
    // Bedingungen nach Stelle gruppiert.
    let mut gruppen: Vec<(f64, Vec<&Laufbedingung>)> = Vec::new();
    for b in &bild.bedingungen {
        match gruppen
            .iter_mut()
            .find(|(s, _)| (s - b.stelle).abs() <= 1e-9 * (x1 - x0).abs().max(1e-300))
        {
            Some((_, l)) => l.push(b),
            None => gruppen.push((b.stelle, vec![b])),
        }
    }
    let zeichen = gruppen
        .into_iter()
        .map(|(stelle, liste)| {
            let x = px(stelle);
            let wert_fest = liste.iter().any(|b| b.ordnung == 0);
            // Text zur Mitte hin: an der linken Hälfte nach rechts, sonst nach links.
            let links = (stelle - x0).abs() <= (x1 - stelle).abs();
            let namen: Vec<String> = liste
                .iter()
                .map(|b| {
                    if b.ordnung == 0 {
                        b.feld.to_string()
                    } else {
                        format!("{}{}", b.feld, "′".repeat(usize::from(b.ordnung)))
                    }
                })
                .collect();
            let formeln: Vec<String> = liste
                .iter()
                .map(|b| {
                    v.block(b.block.name())
                        .map(|i| einheiten_schoen(&i.formel))
                        .filter(|f| !f.is_empty())
                        .unwrap_or_else(|| b.block.name().to_string())
                })
                .collect();
            let titel = liste
                .iter()
                .zip(&formeln)
                .map(|(b, f)| format!("{}: {f}", b.block.name()))
                .collect::<Vec<_>>()
                .join("\n");
            let (anker, tx) = if links { ("start", x + 2.0) } else { ("end", x - 2.0) };
            view! {
                <g class="lauf-bedingung" class:wert-fest=wert_fest data-bedingung=namen.join(",") data-stelle=stelle.to_string()>
                    <title>{titel}</title>
                    <line class="bedingung-strich" x1=x y1=y - 9.0 x2=x y2=y + 9.0/>
                    <circle class="bedingung-marke" cx=x cy=y r="5"/>
                    <text class="bedingung-text" x=tx y=y + 24.0 text-anchor=anker>{formeln.join(", ")}</text>
                </g>
            }
        })
        .collect_view();
    view! {
        <g class="lauf-schema">
            <line class="schema-linie" x1=px(x0) y1=y x2=px(x1) y2=y/>
            <text class="streifen-titel" x=LINKS - 10.0 y=y + 4.0 text-anchor="end">{t!("Bedingungen", "Conditions")}</text>
            {zeichen}
        </g>
    }
    .into_any()
}

#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "ein Streifen mit Kurve, Skala, Grenze und Marken; Koordinaten x, y"
)]
fn streifen_bild(
    s: &Streifen,
    oben: f64,
    bild: &Laufbild,
    v: &Verzeichnis,
    px: impl Fn(f64) -> f64 + Copy,
) -> AnyView {
    let (lo, hi) = s.spanne();
    let py = move |y: f64| oben + STREIFEN - STREIFEN * (y - lo) / (hi - lo);
    let d = pfad(&bild.x, &s.werte, px, py);
    let alt = s
        .alt
        .as_ref()
        .map(|a| view! { <path class="kurve blass" data-blass="" d=pfad(&bild.x, a, px, py)/> });
    // Geisterkurven bleiben im Streifen (die Skala springt nicht beim Überfahren), wandern
    // aber über das Ende hinaus, wenn eine Grenze wie L wächst.
    let geister = s.geister.as_ref().map(|[plus, minus]| {
        let id = format!("geist-{}-{}", bild.lauf, s.kennung.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
        let ausschnitt = format!("url(#{id})");
        view! {
            <clipPath id=id.clone()>
                <rect x=LINKS - 4.0 y=oben - 6.0 width=BREITE - LINKS + 4.0 height=STREIFEN + 12.0/>
            </clipPath>
            <g clip-path=ausschnitt>
                <path class="kurve geist plus" data-geist="plus" d=pfad(&plus.0, &plus.1, px, py)/>
                <path class="kurve geist minus" data-geist="minus" d=pfad(&minus.0, &minus.1, px, py)/>
            </g>
        }
    });
    // Band als Fläche: unten hin, oben zurück.
    let band = s.band.as_ref().and_then(|b| {
        let hin = pfad(&b.x, &b.unten, px, py);
        let rx: Vec<f64> = b.x.iter().rev().copied().collect();
        let ro: Vec<f64> = b.oben.iter().rev().copied().collect();
        let zurueck = pfad(&rx, &ro, px, py);
        let ganz = b.unten.iter().chain(&b.oben).all(|v| v.is_finite());
        (ganz && !hin.is_empty()).then(|| {
            let d = format!("{hin}L{}Z", zurueck.trim_start_matches('M'));
            // Bei einem Nachweis: der Teil jenseits der Grenze rot, mit der schlechtesten
            // Stelle des Bands.
            let jenseits = s.grenze.and_then(|g| {
                let auslastung = s.einheit == "%";
                let schlimm = if auslastung { &b.oben } else { &b.unten };
                let (i, w) = schlimm
                    .iter()
                    .copied()
                    .enumerate()
                    .filter(|(_, w)| if auslastung { *w > g } else { *w < g })
                    .max_by(|a, c| {
                        if auslastung { a.1.total_cmp(&c.1) } else { c.1.total_cmp(&a.1) }
                    })?;
                let x = *b.x.get(i)?;
                let yg = py(g).clamp(oben - 6.0, oben + STREIFEN + 6.0);
                let (y0, y1) = if auslastung { (oben - 6.0, yg) } else { (yg, oben + STREIFEN + 6.0) };
                let id = format!("jenseits-{}-{}", bild.lauf, s.kennung.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
                let text = t!(
                    format!("Band bis {} bei {} = {}", mit_einheit(w, &s.einheit, 3), bild.lauf, mit_einheit(x, einheit(v, &bild.lauf), 3)),
                    format!("band up to {} at {} = {}", mit_einheit(w, &s.einheit, 3), bild.lauf, mit_einheit(x, einheit(v, &bild.lauf), 3))
                );
                // An der Stelle selbst, mit Marke; Text zur Mitte des Streifens hin.
                let (mx, my) = (px(x), py(w));
                let links_haelfte = mx < (LINKS + BREITE - RECHTS) / 2.0;
                let (tx, anker) = if links_haelfte { (mx + 9.0, "start") } else { (mx - 9.0, "end") };
                Some(view! {
                    <clipPath id=id.clone()>
                        <rect x=LINKS y=y0 width=BREITE - LINKS - RECHTS height=(y1 - y0).max(0.0)/>
                    </clipPath>
                    <path class="lauf-band jenseits" data-band-jenseits=s.kennung.clone() d=d.clone() clip-path=format!("url(#{id})")/>
                    <g class="band-jenseits-marke" data-marke="band-jenseits">
                        <circle cx=mx cy=my r="4"/>
                        <text class="band-jenseits-text" x=tx y=my + 4.0 text-anchor=anker>{text}</text>
                    </g>
                })
            });
            view! {
                <path class="lauf-band" data-band=s.kennung.clone() d=d.clone()/>
                {jenseits}
            }
        })
    });
    // Fläche zur Null wie bei Schnittgrößen.
    let flaeche = {
        let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
        let null = py(0.0).clamp(oben, oben + STREIFEN);
        let rand = format!("L{:.1},{null:.1} L{:.1},{null:.1} Z", px(x1), px(x0));
        let innen = d.trim_start_matches('M');
        (!innen.is_empty() && !s.werte.iter().any(|v| !v.is_finite()))
            .then(|| view! { <path class="kurve-flaeche" d=format!("M{:.1},{null:.1} L{innen}{rand}", px(x0))/> })
    };
    let null = (lo < 0.0 && hi > 0.0).then(|| {
        let y = py(0.0);
        view! { <line class="null" x1=LINKS y1=y x2=BREITE - RECHTS y2=y/> }
    });
    let grenze = s.grenze.map(|g| {
        let y = py(g);
        let text = mit_einheit(g, &s.einheit, 3);
        view! {
            <line class="lauf-grenze" x1=LINKS y1=y x2=BREITE - RECHTS y2=y/>
            <text class="grenze-text" x=BREITE - RECHTS + 4.0 y=y + 4.0>{text}</text>
        }
    });
    // Ungünstigste Stelle eines Nachweises.
    let stelle = s.stelle.and_then(|x| {
        let y = an_stelle(&bild.x, &s.werte, x)?;
        let text = t!(
            format!(
                "{} bei {} = {}",
                mit_einheit(y, &s.einheit, 3),
                bild.lauf,
                mit_einheit(x, einheit(v, &bild.lauf), 3)
            ),
            format!(
                "{} at {} = {}",
                mit_einheit(y, &s.einheit, 3),
                bild.lauf,
                mit_einheit(x, einheit(v, &bild.lauf), 3)
            )
        );
        let verletzt = s.grenze.is_some_and(|g| match s.einheit.as_str() {
            "%" => y > g,
            _ => y < g,
        });
        // Über dem Punkt, außer am oberen Rand oder auf der Grenzlinie: dann darunter.
        let auf_grenze = s.grenze.is_some_and(|g| (py(y) - 7.0 - py(g)).abs() < 12.0);
        let ty = if py(y) - oben < 18.0 || auf_grenze {
            py(y) + 17.0
        } else {
            py(y) - 7.0
        };
        Some(view! {
            <g class="lauf-marke nachweis-marke" class:verletzt=verletzt data-marke="ungünstigste">
                <circle cx=px(x) cy=py(y) r="4.5"/>
                <text x=px(x) + 8.0 y=ty>{text}</text>
                <title>{t!("ungünstigste Stelle", "least favourable location")}</title>
            </g>
        })
    });
    let marken = s.feld.as_ref().map(|f| {
        bild.marken
            .iter()
            .filter(|m| m.feld.as_ref() == Some(f))
            .map(|m| marke(m, bild, s, v, px, py))
            .collect_view()
    });
    let e = crate::format::einheit_schoen(&s.einheit);
    let einheit_text = (!e.is_empty() && e != "1").then(|| format!("[{e}]"));
    // Beschriftung in Zeilen, damit lange Beschreibungen nicht aus dem Rand laufen.
    let zeilen = zeilen(&s.titel, 20);
    let zeilen_n = zeilen.len();
    let mitte = oben + STREIFEN / 2.0 - (anzahl(zeilen.len()) - 1.0) * 7.5;
    let titel = zeilen
        .into_iter()
        .enumerate()
        .map(|(i, z)| view! { <tspan x=LINKS - SKALA y=mitte - 2.0 + anzahl(i) * 15.0>{z}</tspan> })
        .collect_view();
    // Runde Teilstriche mit Beschriftung, die Null immer dabei, wenn sie im Bereich liegt.
    let striche: Vec<crate::achsen::Teilstrich> = crate::achsen::linear(lo, hi)
        .into_iter()
        .filter(|t| t.wert >= lo && t.wert <= hi)
        .collect();
    // Höchstens vier beschriftete Striche; ausgedünnt um die Null herum.
    let jeder = striche.len().div_ceil(4).max(1);
    let null_strich = striche
        .iter()
        .position(|t| t.wert.abs() < f64::MIN_POSITIVE)
        .unwrap_or(0);
    let skala = striche
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i.abs_diff(null_strich) % jeder == 0)
        .map(|(_, t)| t)
        .map(|t| {
            let y = py(t.wert);
            view! {
                <line class="gitter" x1=LINKS y1=y x2=BREITE - RECHTS y2=y/>
                <text class="skala" x=LINKS - 4.0 y=y + 4.0 text-anchor="end">{t.text}</text>
            }
        })
        .collect_view();
    view! {
        <g class="lauf-streifen" class:gesucht=s.gesucht data-streifen=s.kennung.clone()>
            <rect class="streifen-grund" x=LINKS y=oben width=BREITE - LINKS - RECHTS height=STREIFEN/>
            <text class="streifen-titel" text-anchor="end">{titel}</text>
            <text class="streifen-einheit" x=LINKS - SKALA y=mitte + anzahl(zeilen_n) * 15.0 - 1.0 text-anchor="end">{einheit_text}</text>
            {skala}
            {flaeche}
            {null}
            {grenze}
            {band}
            {alt}
            {geister}
            <path class="kurve" d=d/>
            {stelle}
            {marken}
        </g>
    }
    .into_any()
}

#[expect(
    clippy::many_single_char_names,
    reason = "Koordinaten x, y wie in den Nachbarn"
)]
fn marke(
    m: &Laufmarke,
    bild: &Laufbild,
    s: &Streifen,
    v: &Verzeichnis,
    px: impl Fn(f64) -> f64,
    py: impl Fn(f64) -> f64,
) -> AnyView {
    let x = m.stelle;
    let lauf_wert = mit_einheit(x, einheit(v, &bild.lauf), 3);
    let block = m.block.name().to_string();
    match m.art {
        Markenart::Sprung => {
            let Some(d) = sprung(&bild.x, &s.werte, x) else {
                return ().into_any();
            };
            let y = an_stelle(&bild.x, &s.werte, x).unwrap_or(0.0);
            let text = format!("Δ{} = {}", s.kennung, mit_einheit(d, &s.einheit, 3));
            view! {
                <g class="lauf-marke sprung-marke" data-marke="sprung">
                    <title>{format!("{block}: {} {} = {lauf_wert}", t!("Sprung bei", "jump at"), bild.lauf)}</title>
                    <text x=px(x) + 6.0 y=py(y) + 14.0>{text}</text>
                </g>
            }
            .into_any()
        }
        Markenart::Erste | Markenart::OrtGroesster | Markenart::OrtKleinster => {
            let y = an_stelle(&bild.x, &s.werte, x).unwrap_or(0.0);
            let name = m
                .groesse
                .as_ref()
                .map_or_else(|| block.clone(), |(g, _)| g.to_string());
            let text = format!("{name} = {lauf_wert}");
            view! {
                <g class="lauf-marke" data-marke=name.clone()>
                    <title>{block.clone()}</title>
                    <line class="marke-linie" x1=px(x) y1=py(y) x2=px(x) y2=py(0.0)/>
                    <circle cx=px(x) cy=py(y) r="4"/>
                    <text x=px(x) + 7.0 y=py(y) - 6.0>{text}</text>
                </g>
            }
            .into_any()
        }
        Markenart::Groesster | Markenart::Kleinster => {
            let y = an_stelle(&bild.x, &s.werte, x).unwrap_or(0.0);
            let text = match &m.groesse {
                Some((g, w)) => t!(
                    format!("{g} = {} bei {} = {lauf_wert}", wert(v, g, *w), bild.lauf),
                    format!("{g} = {} at {} = {lauf_wert}", wert(v, g, *w), bild.lauf)
                ),
                None => format!("{block}: {} = {lauf_wert}", bild.lauf),
            };
            // Ein zweiter Buckel fast gleich hoch: Der Einfluss gilt nur in eine Richtung.
            let knapp = m.knapp.map(|d| {
                let prozent = crate::format::kurz(d * 100.0);
                t!(
                    format!("Ein zweiter Buckel ist nur {prozent} % niedriger: Wächst er, springt die Stelle dorthin, und der Einfluss gilt nur in eine Richtung."),
                    format!("A second hump is only {prozent} % lower: if it grows, the location jumps there, and the influence holds in one direction only.")
                )
            });
            let text = if knapp.is_some() {
                format!("{text} ⚠")
            } else {
                text
            };
            let name = m
                .groesse
                .as_ref()
                .map_or_else(|| block.clone(), |(g, _)| g.to_string());
            // Beschriftung zur Mitte hin, damit sie nicht aus dem Bild läuft.
            let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
            let rechts = x > f64::midpoint(x0, x1);
            let tx = if rechts { px(x) - 7.0 } else { px(x) + 7.0 };
            let anker = if rechts { "end" } else { "start" };
            let ty = if y >= 0.0 { py(y) - 7.0 } else { py(y) + 15.0 };
            view! {
                <g class="lauf-marke" data-marke=name>
                    <title>{format!("{block}: {}", v.block(m.block.name()).map(|b| b.formel.clone()).unwrap_or_default())}{knapp.map(|k| format!("\n{k}"))}</title>
                    <circle cx=px(x) cy=py(y) r="4.5"/>
                    <text x=tx y=ty text-anchor=anker>{text}</text>
                </g>
            }
            .into_any()
        }
    }
}

/// Bricht einen Text an Leerzeichen in Zeilen von höchstens etwa `breite` Zeichen.
fn zeilen(text: &str, breite: usize) -> Vec<String> {
    let mut aus: Vec<String> = Vec::new();
    for wort in text.split_whitespace() {
        match aus.last_mut() {
            Some(z) if z.chars().count() + 1 + wort.chars().count() <= breite => {
                z.push(' ');
                z.push_str(wort);
            }
            _ => aus.push(wort.to_owned()),
        }
    }
    aus
}

/// Eine kleine Anzahl als Zahl für Koordinaten.
fn anzahl(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::einheiten_schoen;

    #[test]
    fn einheiten_in_formeln() {
        assert_eq!(einheiten_schoen("omega(0) = 0[1/s]"), "omega(0) = 0");
        assert_eq!(einheiten_schoen("w(0) = 0"), "w(0) = 0");
        assert_eq!(
            einheiten_schoen("V(0) = 20[kN]"),
            format!("V(0) = 20 {}", crate::format::einheit_schoen("kN"))
        );
        assert_eq!(einheiten_schoen("a[i] = 1"), "a[i] = 1");
    }
}
