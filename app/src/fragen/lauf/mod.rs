//! „Verlauf über x“ (über `t`): die gelösten Felder der Frage als Kurven über ihrer
//! Laufgröße, als eigenes Werkzeug rechts (die Mitte zeigt nur eine kleine Vorschau je
//! Verlauf, siehe [`Vorschau`]). Je Laufgröße ein Bild mit den
//! gesuchten Verläufen untereinander, den Bedingungen an Stellen darüber und den Nachweisen für alle
//! Stellen darunter. Das Fadenkreuz nennt die Werte aller Streifen an derselben Stelle.
//!
//! Beim Überfahren einer bekannten Größe (Leiste über den Bildern oder Zeile im Einfluss)
//! erscheinen Geisterkurven für ±10 %;
//! beim Ziehen am Schieber bleiben die Kurven vom Beginn der Geste blass stehen; mit
//! unsicheren Größen oder Bereichen der Frage liegt ein Band um jede Kurve.

pub mod parametrisch;
pub mod szene;

use dioxus::prelude::*;
use protokoll::{Antwort, Bandantwort, Bandherkunft, Frage, Geisterantwort, GroesseName, Laufbild};

use super::{Fragelage, daten};
use crate::arbeit::{Abfrage, Rechnung, use_rechnung_in};
use szene::{Beiwerk, Laufszene};

/// Zustand der Verläufe über x im Fenster.
#[derive(Clone, Copy)]
pub struct Laufzustand {
    /// Die bekannte Größe, deren Geisterkurven gezeigt werden (Zeiger im Einfluss).
    pub geist_ueber: Signal<Option<GroesseName>>,
    /// Die Geisterkurven.
    pub geister: Rechnung<Option<Result<Geisterantwort, String>>>,
    /// Das Band um die Verläufe mit der Frage, für die es gerechnet ist.
    pub band: Rechnung<Option<Result<(Frage, Bandantwort), String>>>,
    /// Die stationäre Antwort derselben Frage (Frage mit Spanne): Wert je gesuchtem
    /// Verlauf über der Zeit, als blasse waagerechte Linie.
    pub stationaer: Rechnung<Option<Result<daten::Stationaer, String>>>,
    /// Die Verläufe beim Beginn einer Geste am Schieber (blass).
    pub alt: Signal<Option<Vec<Laufbild>>>,
    /// Zeiger über einem Bild: Laufgröße und Pixelspalte.
    pub zeiger: Signal<Option<(GroesseName, f64)>>,
    /// Gemessene Breite der Bilder.
    pub breite: Signal<f64>,
    /// Der gezoomte Ausschnitt der x-Achse je Laufgröße.
    pub sicht: Signal<Vec<(GroesseName, (f64, f64))>>,
    /// Der Ausschnitt während eines Ziehens oder Zoomens (noch nicht übernommen).
    pub sicht_vorschau: Signal<Option<(GroesseName, (f64, f64))>>,
    /// Ein Druck im Bild: wo er begann und was dann zu sehen war.
    pub geste: Signal<Option<LaufGeste>>,
    /// Ob der laufende (oder eben beendete) Druck ein Ziehen war und kein Klick.
    pub gezogen: Signal<bool>,
    /// Gezoomte y-Skalen einzelner Streifen: (Laufgröße, Nummer des Streifens, Skala).
    pub y_sicht: Signal<Vec<YSicht>>,
    /// Die y-Skala während eines Ziehens (noch nicht übernommen).
    pub y_vorschau: Signal<Option<YSicht>>,
    /// Ein Druck auf eine y-Achse.
    pub y_geste: Signal<Option<YGeste>>,
    /// Die Wahl im Feld für parametrische Verläufe je Laufgröße: (Laufgröße, X, Y, gleicher
    /// Maßstab).
    pub parametrisch: Signal<Vec<Parawahl>>,
}

/// Die Wahl im parametrischen Feld einer Laufgröße. `None` heißt die Vorgabe.
#[derive(Debug, Clone, PartialEq)]
pub struct Parawahl {
    /// Die Laufgröße des Bilds.
    pub lauf: GroesseName,
    /// X: eine Größe des Bilds (auch die Laufgröße selbst).
    pub x: Option<GroesseName>,
    /// Y.
    pub y: Option<GroesseName>,
    /// Gleicher Maßstab auf beiden Achsen.
    pub gleich: bool,
}

/// Eine y-Skala eines Streifens: Laufgröße, Nummer des Streifens von oben, (unten, oben).
pub type YSicht = (GroesseName, usize, (f64, f64));

/// Ein Druck auf die y-Achse eines Streifens.
#[derive(Debug, Clone, PartialEq)]
pub struct YGeste {
    /// Die Laufgröße des Bilds.
    pub lauf: GroesseName,
    /// Nummer des Streifens von oben.
    pub nr: usize,
    /// Bildschirmzeile beim Drücken.
    pub ab: f64,
    /// Zeile im Streifen beim Drücken (Pixel ab Oberkante).
    pub zeile: f64,
    /// Die Skala beim Drücken.
    pub spanne: (f64, f64),
    /// Umschalt gedrückt: Ziehen verschiebt statt zu zoomen.
    pub schiebt: bool,
    /// Ob schon weiter als die Schwelle gezogen wurde.
    pub bewegt: bool,
}

/// Ein Druck im Bild einer Laufgröße.
#[derive(Debug, Clone, PartialEq)]
pub struct LaufGeste {
    /// Die Laufgröße des Bilds.
    pub lauf: GroesseName,
    /// Pixelspalte beim Drücken.
    pub ab: f64,
    /// Der Ausschnitt beim Drücken.
    pub sicht: (f64, f64),
    /// Ob schon weiter als die Schwelle gezogen wurde.
    pub bewegt: bool,
    /// Der Druck begann auf der Achse: Ziehen zoomt statt zu verschieben.
    pub zoomt: bool,
}

impl Laufzustand {
    /// Leer, ohne Hook.
    #[must_use]
    pub fn neu() -> Self {
        Self {
            geist_ueber: Signal::new(None),
            geister: Rechnung::neu(),
            band: Rechnung::neu(),
            stationaer: Rechnung::neu(),
            alt: Signal::new(None),
            zeiger: Signal::new(None),
            breite: Signal::new(800.0),
            sicht: Signal::new(Vec::new()),
            sicht_vorschau: Signal::new(None),
            geste: Signal::new(None),
            gezogen: Signal::new(false),
            y_sicht: Signal::new(Vec::new()),
            y_vorschau: Signal::new(None),
            y_geste: Signal::new(None),
            parametrisch: Signal::new(Vec::new()),
        }
    }
}

/// Die Verläufe über x unter den Ergebnissen; nichts, wenn die Antwort keine hat.
#[component]
pub fn Laeufe(antwort: Antwort) -> Element {
    let lage = Fragelage::hole();
    let fz = lage.zustand();
    let z = fz.lauf;
    let hat_laeufe = !antwort.laeufe.is_empty();
    let einfluss_da = antwort.einfluss_offen.is_none();
    // Geisterkurven der überfahrenen bekannten Größe.
    use_rechnung_in(
        move || {
            let bekannt = (z.geist_ueber)()?;
            if !(hat_laeufe && einfluss_da) {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            s.frage
                .groessen
                .iter()
                .any(|e| e.groesse == bekannt && matches!(e.rolle, protokoll::Rolle::Bekannt(_)))
                .then(|| {
                    (
                        o.ordner,
                        protokoll::GeisterAnfrage {
                            frage: s.frage,
                            bekannt,
                        },
                        lage.ordnerstand(),
                    )
                })
        },
        daten::geister,
        z.geister,
    );
    // Band: im Hintergrund nach der Antwort, nicht während einer Geste.
    use_rechnung_in(
        move || {
            if !hat_laeufe || (fz.bezug)().is_some() {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((o.ordner, s.frage, lage.ordnerstand()))
        },
        daten::band,
        z.band,
    );
    // Stationäre Antwort für die blasse Linie je Verlauf über der Zeit, nur mit Spanne.
    use_rechnung_in(
        move || {
            if !hat_laeufe || (fz.bezug)().is_some() {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            s.frage.spanne.as_ref()?;
            Some((o.ordner, s.frage, lage.ordnerstand()))
        },
        daten::stationaer,
        z.stationaer,
    );
    // Beginnt eine Geste am Schieber, bleiben die Kurven davor blass stehen, bis sie endet.
    use_effect(move || {
        let geste = (fz.bezug)().is_some();
        let mut alt = z.alt;
        let da = alt.peek().is_some();
        match (geste, da) {
            (true, false) => alt.set(Some(lage.gute().map(|a| a.laeufe).unwrap_or_default())),
            (false, true) => alt.set(None),
            _ => {}
        }
    });
    if !hat_laeufe {
        return rsx! {};
    }
    let v = &antwort.verzeichnis;
    let alt = z.alt.read();
    let geister = z.geister.ergebnis.read();
    let geist: Option<&Geisterantwort> = match (&*geister, (z.geist_ueber)()) {
        (Abfrage::Da(Some(Ok(g))), Some(b)) if g.bekannt == b => Some(g),
        _ => None,
    };
    let frage_jetzt = lage.stand().map(|s| s.frage);
    let band = z.band.ergebnis.read();
    let band: Option<&Result<(Frage, Bandantwort), String>> = match &*band {
        Abfrage::Da(Some(b)) => Some(b),
        _ => None,
    };
    let band_gilt: Option<&Bandantwort> = match band {
        Some(Ok((f, b))) if Some(f) == frage_jetzt.as_ref() && !b.kasten.is_empty() => Some(b),
        _ => None,
    };
    // Die stationären Werte gelten nur für die Frage, für die sie gerechnet sind; während
    // einer Geste bleiben die letzten stehen.
    let stationaer = z.stationaer.ergebnis.read();
    let stationaer: &[(GroesseName, f64)] = match &*stationaer {
        Abfrage::Da(Some(Ok((f, w))))
            if frage_jetzt.as_ref().is_some_and(|j| j.spanne.is_some())
                && ((fz.bezug)().is_some() || Some(f) == frage_jetzt.as_ref()) =>
        {
            w.as_slice()
        }
        _ => &[],
    };
    let breite = (z.breite)();
    let mut breite_signal = z.breite;
    // Die bekannten Größen der Frage: Zeiger darauf zeigt ihre Geisterkurven.
    let bekannte: Vec<GroesseName> = if einfluss_da {
        lage.stand()
            .map(|s| {
                s.frage
                    .groessen
                    .iter()
                    .filter(|e| matches!(e.rolle, protokoll::Rolle::Bekannt(_)))
                    .map(|e| e.groesse.clone())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut geist_ueber = z.geist_ueber;
    let jetzt_ueber = (z.geist_ueber)();
    rsx! {
        section { class: "laeufe",
            onresize: move |e| {
                if let Ok(s) = e.get_content_box_size()
                    && s.width > 0.0
                    && (*breite_signal.peek() - s.width).abs() > 0.5
                {
                    breite_signal.set(s.width);
                }
            },
            if !bekannte.is_empty() {
                div { class: "geist-wahl",
                    span { class: "leise", {t!("Zeiger auf eine Größe zeigt die Verläufe mit ihr ±10 %:", "Point at a quantity to see the plots with it ±10 %:")} }
                    for b in bekannte {
                        span {
                            key: "{b}",
                            class: if jetzt_ueber.as_ref() == Some(&b) { "geist-chip an" } else { "geist-chip" },
                            title: "{szene::benannt(v, &b)}",
                            onmouseenter: {
                                let b = b.clone();
                                move |_| geist_ueber.set(Some(b.clone()))
                            },
                            onmouseleave: move |_| geist_ueber.set(None),
                            if !szene::beschreibung(v, &b).is_empty() {
                                span { class: "beschreibung", "{szene::beschreibung(v, &b)}" }
                            }
                            span { class: "zeichen", "{b}" }
                        }
                    }
                }
            }
            // Die Zeile bleibt stehen, damit das Bild beim Überfahren nicht springt.
            p { class: "geist-legende",
                if let Some(g) = geist {
                    span { class: "muster plus" }
                    "{szene::benannt(v, &g.bekannt)} +10 %"
                    span { class: "muster minus" }
                    "{szene::benannt(v, &g.bekannt)} −10 %"
                } else {
                    " "
                }
            }
            for bild in antwort.laeufe.iter() {
                {
                    let alt_bild = alt.as_ref().and_then(|a| a.iter().find(|b| b.lauf == bild.lauf));
                    let geist_bild = geist.and_then(|g| g.laeufe.iter().find(|l| l.lauf == bild.lauf));
                    let lauf_band = band_gilt
                        .and_then(|b| b.baender.as_ref().ok())
                        .and_then(|l| l.iter().find(|l| l.lauf == bild.lauf));
                    let sicht = sicht_von(&z, bild);
                    let y_sichten = y_sichten_von(&z, &bild.lauf);
                    let beiwerk = Beiwerk {
                        sicht,
                        y_sichten: &y_sichten,
                        alt: alt_bild,
                        geist: geist_bild,
                        band_kurven: lauf_band.map_or(&[], |l| l.kurven.as_slice()),
                        band_nachweise: lauf_band.map_or(&[], |l| l.nachweise.as_slice()),
                        stationaer,
                        skizze_zu: SKIZZE_ZU(),
                    };
                    let s = szene::laufszene(bild, v, breite, &beiwerk);
                    let marke_t = match &*z.zeiger.read() {
                        Some((l, px)) if *l == bild.lauf => s.stelle_bei(*px),
                        _ => None,
                    };
                    let knapp = szene::knappe_buckel(bild);
                    let weitere = weitere_verlaeufe(bild, v);
                    let json_daten = (
                        bild.clone(),
                        v.clone(),
                        lauf_band.cloned().zip(band_gilt.map(|b| b.kasten.clone())),
                    );
                    let json_name = super::export::dateiname(&[
                        t!("verlaeufe_ueber", "plots_over"),
                        bild.lauf.als_str(),
                    ]);
                    rsx! {
                        div { key: "{bild.lauf}", class: "lauf-bild",
                            h3 { {t!(format!("Verlauf über {}", szene::benannt(v, &bild.lauf)), format!("Plot over {}", szene::benannt(v, &bild.lauf)))} }
                            if !weitere.is_empty() {
                                div { class: "geist-wahl",
                                    span { class: "leise", {t!("Weitere Verläufe suchen:", "Also seek plots:")} }
                                    for g in weitere {
                                        button {
                                            key: "{g}",
                                            r#type: "button",
                                            class: "klein",
                                            title: t!("als gesucht in die Frage nehmen", "add to the question as sought"),
                                            onclick: {
                                                let g = g.clone();
                                                move |_| lage.aendere(|s| s.nimm_auf(g.clone(), protokoll::Rolle::Gesucht))
                                            },
                                            "+ {szene::benannt(v, &g)}"
                                        }
                                    }
                                }
                            }
                            LaufSvg { szene: s, lauf: bild.lauf.clone() }
                            Parametrisch { bild: bild.clone(), verzeichnis: v.clone(), marke_t }
                            p { class: "spanne-zeile",
                                if sicht.is_some() || !y_sichten.is_empty() {
                                    button {
                                        r#type: "button",
                                        class: "klein",
                                        title: t!("den ganzen Bereich der x-Achse zeigen", "show the whole range of the x axis"),
                                        onclick: {
                                            let lauf = bild.lauf.clone();
                                            move |_| {
                                                let mut l = z.sicht;
                                                l.write().retain(|(n, _)| *n != lauf);
                                                let mut vs = z.sicht_vorschau;
                                                vs.set(None);
                                                let mut yl = z.y_sicht;
                                                yl.write().retain(|(n, _, _)| *n != lauf);
                                                let mut yv = z.y_vorschau;
                                                yv.set(None);
                                            }
                                        },
                                        {t!("↺ ganzer Bereich", "↺ whole range")}
                                    }
                                }
                                super::export::JsonKnopf {
                                    name: json_name,
                                    daten: move |()| super::export::lauf_json(
                                        &json_daten.0,
                                        &json_daten.1,
                                        json_daten.2.as_ref().map(|(l, k)| (l, k.as_slice())),
                                    ),
                                }
                            }
                            for (i, k) in knapp.into_iter().enumerate() {
                                p { key: "{i}", class: "leise", "⚠ {k}" }
                            }
                        }
                    }
                }
            }
            if let Some(b) = band_gilt {
                Bandsatz { band: b.clone(), verzeichnis: v.clone() }
            } else if let Some(Err(grund)) = band {
                p { class: "leise", {t!(format!("Kein Band um die Verläufe: {grund}"), format!("No band around the plots: {grund}"))} }
            }
            if let Some(grund) = &antwort.einfluss_offen {
                p { class: "leise", {t!(format!("Einfluss und Grenzabstände fehlen hier: {grund}."), format!("Influence and limit margins are missing here: {grund}."))} }
            }
        }
    }
}

/// Der Ausschnitt der x-Achse, der für das Bild gilt: der gerade gezogene, sonst der
/// übernommene; `None` zeigt alles (auch wenn der gemerkte nicht mehr in den Bereich passt).
fn sicht_von(z: &Laufzustand, bild: &Laufbild) -> Option<(f64, f64)> {
    let (a, b) = bild.bereich()?;
    let gewaehlt = (z.sicht_vorschau)()
        .filter(|(l, _)| *l == bild.lauf)
        .map(|(_, s)| s)
        .or_else(|| {
            z.sicht
                .read()
                .iter()
                .find(|(l, _)| *l == bild.lauf)
                .map(|(_, s)| *s)
        })?;
    let (von, bis) = gewaehlt;
    (von.is_finite()
        && bis.is_finite()
        && bis > von
        && von >= a - 1e-12
        && bis <= b + 1e-12
        && bis - von < (b - a) * (1.0 - 1e-9))
        .then_some((von, bis))
}

/// Die gezoomten y-Skalen der Streifen dieser Laufgröße: Nummer und Skala; was gerade
/// gezogen wird, hat Vorrang.
fn y_sichten_von(z: &Laufzustand, lauf: &GroesseName) -> Vec<(usize, (f64, f64))> {
    let mut aus: Vec<(usize, (f64, f64))> = z
        .y_sicht
        .read()
        .iter()
        .filter(|(l, _, _)| l == lauf)
        .map(|(_, n, s)| (*n, *s))
        .collect();
    if let Some((l, n, s)) = (z.y_vorschau)()
        && l == *lauf
    {
        aus.retain(|(k, _)| *k != n);
        aus.push((n, s));
    }
    aus
}

/// Die Verläufe über der Laufgröße des Bilds, die die Frage nicht sucht (das Bild zeigt
/// nur gesuchte), in der Reihenfolge des Modells.
fn weitere_verlaeufe(bild: &Laufbild, v: &protokoll::Verzeichnis) -> Vec<GroesseName> {
    v.groessen
        .iter()
        .filter(|g| {
            matches!(&g.lauf, protokoll::Laufrolle::Verlauf { lauf } if lauf.as_str() == bild.lauf.als_str())
        })
        .filter(|g| bild.kurve(&g.name).is_none())
        .map(|g| g.name.clone())
        .collect()
}

/// Breite und Höhe einer Spur in der Vorschau, in Pixeln.
const SPUR_B: f64 = 96.0;
const SPUR_H: f64 = 22.0;
/// So viele Verläufe zeigt die Vorschau je Laufgröße; der Rest steht im Werkzeug.
const VORSCHAU_HOECHSTENS: usize = 4;

/// SVG-Pfad einer kleinen Spur der Werte `werte` über den Stellen `stellen` (Breite
/// `breite`, Höhe `hoehe`), die Null mit im Blick; Lücken (`NaN`) unterbrechen sie. `None`
/// ohne zwei gültige Punkte.
#[must_use]
pub fn spur(stellen: &[f64], werte: &[f64], breite: f64, hoehe: f64) -> Option<String> {
    use std::fmt::Write as _;
    let punkte = || {
        stellen
            .iter()
            .zip(werte)
            .filter(|(s, w)| s.is_finite() && w.is_finite())
    };
    let (links, rechts) = punkte().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, r), (s, _)| {
        (l.min(*s), r.max(*s))
    });
    let (unten, oben) = punkte().fold((0.0_f64, 0.0_f64), |(u, o), (_, w)| (u.min(*w), o.max(*w)));
    if punkte().count() < 2 || rechts <= links {
        return None;
    }
    let spanne = if oben > unten { oben - unten } else { 1.0 };
    let mut pfad = String::new();
    let mut neu = true;
    for (s, w) in stellen.iter().zip(werte) {
        if !(s.is_finite() && w.is_finite()) {
            neu = true;
            continue;
        }
        let px = (s - links) / (rechts - links) * breite;
        let py = 1.0 + (oben - w) / spanne * (hoehe - 2.0);
        let _ = write!(pfad, "{}{px:.1},{py:.1} ", if neu { "M" } else { "L" });
        neu = false;
    }
    Some(pfad.trim_end().to_owned())
}

/// Kleine Vorschau der Verläufe in der Reihe der Ergebnisse: je Verlauf eine Spur und sein
/// größter Betrag. Ein Klick zeigt das Werkzeug Verläufe rechts.
#[component]
pub fn Vorschau(antwort: Antwort) -> Element {
    let fenster = use_context::<crate::fenster::Fensterzustand>();
    let v = &antwort.verzeichnis;
    rsx! {
        // Nur gesuchte Verläufe; ein Bild nur mit Nachweisen hat hier keine Zeile.
        for bild in antwort.laeufe.iter().filter(|b| !b.kurven.is_empty()) {
            {
                let rest = bild.kurven.len().saturating_sub(VORSCHAU_HOECHSTENS);
                let zeilen: Vec<(String, String, String, Option<String>, String)> = bild
                    .kurven
                    .iter()
                    .take(VORSCHAU_HOECHSTENS)
                    .map(|k| {
                        let groesst = k.groesster_betrag().map_or_else(String::new, |(_, w)| {
                            crate::format::mit_einheit(w, szene::einheit(v, &k.feld), 3)
                        });
                        (
                            k.feld.to_string(),
                            szene::beschreibung(v, &k.feld).to_owned(),
                            szene::benannt(v, &k.feld),
                            spur(&bild.x, &k.werte, SPUR_B, SPUR_H),
                            groesst,
                        )
                    })
                    .collect();
                rsx! {
                    button {
                        key: "{bild.lauf}",
                        r#type: "button",
                        class: "ergebnis lauf-vorschau",
                        title: t!("Die Verläufe rechts im Werkzeug zeigen", "Show the plots in the tool on the right"),
                        onclick: move |_| super::werkzeuge::zeige_verlaeufe(fenster.fragen.werkzeug, fenster.felder),
                        div { class: "ergebnis-name",
                            {t!(format!("Verläufe über {}", szene::benannt(v, &bild.lauf)), format!("Plots over {}", szene::benannt(v, &bild.lauf)))}
                            span { class: "pfeil", " ▸" }
                        }
                        for (feld, beschreibung, name, d, groesst) in zeilen {
                            div { key: "{feld}", class: "vorschau-zeile", title: "{name}",
                                // Beschreibung wird bei Platzmangel gekürzt, das Zeichen nie.
                                span { class: "vorschau-name",
                                    if !beschreibung.is_empty() {
                                        span { class: "beschreibung", "{beschreibung}" }
                                    }
                                    span { class: "zeichen", "{feld}" }
                                }
                                svg { class: "spur", width: "{SPUR_B}", height: "{SPUR_H}", view_box: "0 0 {SPUR_B} {SPUR_H}",
                                    if let Some(d) = d { path { d: "{d}" } }
                                }
                                span { class: "vorschau-wert", title: t!("Der Wert mit dem größten Betrag im Verlauf", "The value of largest magnitude in the plot"),
                                    if !groesst.is_empty() { span { class: "leise", "max " } }
                                    "{groesst}"
                                }
                            }
                        }
                        if rest > 0 {
                            div { class: "leise klein", {t!(format!("und {rest} weitere"), format!("and {rest} more"))} }
                        }
                    }
                }
            }
        }
    }
}

/// Ein Bild als SVG mit Fadenkreuz.
#[component]
fn LaufSvg(szene: Laufszene, lauf: GroesseName) -> Element {
    let z = Fragelage::hole().zustand().lauf;
    let fenster = use_context::<crate::fenster::Fensterzustand>();
    let mut zeiger = z.zeiger;
    let s = &szene;
    let kreuz = match &*zeiger.read() {
        Some((l, px)) if *l == lauf => s.stelle_bei(*px).map(|x| s.kreuz(x)),
        _ => None,
    };
    let (sx0, sx1, bedingungen) = &s.schema;
    let unten = s.unten();
    let rechts = s.breite - szene::RECHTS;
    let lauf_zeiger = lauf.clone();
    // Ob eine Pixelspalte im gezeigten Ausschnitt liegt (gezoomt ragen Dinge heraus).
    let drin = move |x: f64| x >= szene::LINKS - 0.5 && x <= rechts + 0.5;
    let ganz = s.ganzer_bereich();
    let aktuell = s.bereich();
    let innen = (s.breite - szene::LINKS - szene::RECHTS).max(1.0);
    let ist_gezoomt = aktuell.1 - aktuell.0 < (ganz.1 - ganz.0) * (1.0 - 1e-9);
    let (mut geste, mut vorschau, mut sicht, mut gezogen) =
        (z.geste, z.sicht_vorschau, z.sicht, z.gezogen);
    let (mut y_geste, mut y_vorschau, mut y_sicht) = (z.y_geste, z.y_vorschau, z.y_sicht);
    // Den Ausschnitt dieser Laufgröße ersetzen (`None`: wieder alles zeigen).
    let uebernehmen = {
        let lauf = lauf.clone();
        move |neu: Option<(f64, f64)>| {
            let mut liste = sicht.peek().clone();
            liste.retain(|(l, _)| *l != lauf);
            if let Some(n) = neu {
                liste.push((lauf.clone(), n));
            }
            sicht.set(liste);
            vorschau.set(None);
        }
    };
    // Die y-Skala des Streifens `nr` ersetzen (`None`: wieder selbst skalieren).
    let y_uebernehmen = {
        let lauf = lauf.clone();
        move |nr: usize, neu: Option<(f64, f64)>| {
            let mut liste = y_sicht.peek().clone();
            liste.retain(|(l, n, _)| !(*l == lauf && *n == nr));
            if let Some(n) = neu {
                liste.push((lauf.clone(), nr, n));
            }
            y_sicht.set(liste);
            y_vorschau.set(None);
        }
    };
    let beenden = {
        let lauf = lauf.clone();
        let mut uebernehmen = uebernehmen.clone();
        let mut y_uebernehmen = y_uebernehmen.clone();
        move || {
            // Erst herausnehmen: Ein `peek` in der Bedingung bliebe im Block geliehen, und
            // das Übernehmen schreibt dasselbe Signal.
            let y = y_geste.take();
            let y_ausschnitt = y_vorschau.peek().clone();
            if let Some(g) = y
                && g.bewegt
                && let Some((l, n, b)) = y_ausschnitt
                && l == lauf
            {
                y_uebernehmen(n, Some(b));
            }
            let Some(g) = geste.take() else {
                return;
            };
            let ausschnitt = vorschau.peek().clone();
            if g.bewegt
                && let Some((l, b)) = ausschnitt
                && l == lauf
            {
                uebernehmen(Some(b));
            }
        }
    };
    let zoom_x = {
        let mut uebernehmen = uebernehmen.clone();
        move |e: &Event<WheelData>, px: f64| {
            e.prevent_default();
            let breite = aktuell.1 - aktuell.0;
            let x = aktuell.0 + (px - szene::LINKS).clamp(0.0, innen) / innen * breite;
            let f = crate::zeiger::radfaktor(crate::zeiger::radschritte(e.delta()));
            uebernehmen(szene::sicht_gezoomt(aktuell, x, f, ganz));
        }
    };
    let achse_titel = if ist_gezoomt {
        t!(
            "Rad zoomt, Ziehen zoomt, Doppelklick zeigt alles",
            "Wheel zooms, dragging zooms, double-click shows everything"
        )
    } else {
        t!(
            "Rad zoomt, Ziehen zoomt (nach rechts hinein)",
            "Wheel zooms, dragging zooms (to the right zooms in)"
        )
    };
    rsx! {
        div {
            class: "lauf-flaeche",
            onpointerdown: {
                let lauf = lauf.clone();
                move |e: Event<PointerData>| {
                    e.prevent_default();
                    let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                    gezogen.set(false);
                    geste.set(Some(LaufGeste {
                        lauf: lauf.clone(),
                        ab: p.x,
                        sicht: aktuell,
                        bewegt: false,
                        zoomt: false,
                    }));
                }
            },
            onpointermove: {
                let lauf = lauf_zeiger.clone();
                move |e: Event<PointerData>| {
                    let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                    zeiger.set(Some((lauf.clone(), p.x)));
                    // Ziehen an einer y-Achse: Vorschau der Skala bei Bildschirmzeile `y`.
                    let y_lauft = y_geste.peek().clone();
                    if let Some(mut g) = y_lauft {
                        let y = e.client_coordinates().y;
                        if !g.bewegt && (y - g.ab).abs() > crate::zeiger::ZIEH_SCHWELLE {
                            g.bewegt = true;
                            y_geste.set(Some(g.clone()));
                            gezogen.set(true);
                        }
                        if g.bewegt {
                            let dy = y - g.ab;
                            let neu = if g.schiebt {
                                Some(szene::y_verschoben(g.spanne, dy))
                            } else {
                                szene::y_gezoomt(g.spanne, g.zeile, (-dy / ZOOM_PIXEL).exp())
                            };
                            if let Some(n) = neu {
                                y_vorschau.set(Some((g.lauf.clone(), g.nr, n)));
                            }
                        }
                        return;
                    }
                    let laeuft = geste.peek().clone();
                    let Some(mut g) = laeuft else {
                        return;
                    };
                    if g.lauf != lauf {
                        return;
                    }
                    if !g.bewegt && (p.x - g.ab).abs() > crate::zeiger::ZIEH_SCHWELLE {
                        g.bewegt = true;
                        geste.set(Some(g.clone()));
                        gezogen.set(true);
                    }
                    if g.bewegt {
                        let neu = if g.zoomt {
                            let breite = g.sicht.1 - g.sicht.0;
                            let x = g.sicht.0 + (g.ab - szene::LINKS) / innen * breite;
                            let f = ((p.x - g.ab) / ZOOM_PIXEL).exp();
                            szene::sicht_gezoomt(g.sicht, x, f, ganz).unwrap_or(ganz)
                        } else {
                            szene::sicht_verschoben(g.sicht, innen, p.x - g.ab, ganz)
                        };
                        vorschau.set(Some((lauf.clone(), neu)));
                    }
                }
            },
            onpointerup: {
                let mut beenden = beenden.clone();
                move |_| beenden()
            },
            onpointerleave: {
                let mut beenden = beenden.clone();
                move |_| {
                    beenden();
                    zeiger.set(None);
                }
            },
            onwheel: {
                let mut zoom_x = zoom_x.clone();
                move |e: Event<WheelData>| {
                    // Ohne Strg scrollt das Rad die Seite.
                    if e.modifiers().ctrl() {
                        let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                        zoom_x(&e, p.x);
                    }
                }
            },
            title: t!("Ziehen verschiebt den Ausschnitt; Strg+Rad zoomt; zoomen geht auch auf den Achsen (Rad oder Ziehen)", "Drag pans; Ctrl+wheel zooms; the axes zoom too (wheel or dragging)"),
            svg { class: "lauf-svg", width: "{s.breite}", height: "{s.hoehe}", view_box: "0 0 {s.breite} {s.hoehe}",
                g { class: "lauf-schema",
                    line { class: "schema-linie", x1: *sx0, y1: 26, x2: *sx1, y2: 26 }
                    text { class: "streifen-titel", x: szene::LINKS - 10.0, y: 30, text_anchor: "end", {t!("Bedingungen", "Conditions")} }
                    for (i, b) in bedingungen.iter().enumerate().filter(|(_, b)| drin(b.x)) {
                        g { key: "{i}", class: if b.wert_fest { "lauf-bedingung wert-fest" } else { "lauf-bedingung" },
                            line { class: "bedingung-strich", x1: b.x, y1: 17, x2: b.x, y2: 35 }
                            circle { class: "bedingung-marke", cx: b.x, cy: 26, r: 5 }
                            title { "{b.voll}" }
                            // Die Beschriftung des Fadenkreuzes hat Vorrang.
                            if !b.text.inhalt.is_empty()
                                && kreuz.as_ref().is_none_or(|k| b.breite.1 < k.px - 70.0 || b.breite.0 > k.px + 70.0)
                            {
                                text { class: "bedingung-text", x: b.text.x, y: b.text.y, text_anchor: b.text.anker, "{b.text.inhalt}" }
                            }
                        }
                    }
                }
                for (i, k) in s.skizzen.iter().enumerate() {
                    g { key: "k{i}", class: "lauf-skizze",
                        title { "{k.erklaerung}" }
                        text { class: "streifen-titel skizze-kopf", x: szene::LINKS - 10.0, y: k.oben + 12.0, text_anchor: "end",
                            onclick: move |_| { let mut zu = SKIZZE_ZU.write(); *zu = !*zu; },
                            if k.zu { "▸ " } else { "▾ " } "{k.titel}"
                        }
                        if !k.zu {
                            rect { class: "streifen-grund skizze-klick", x: szene::LINKS, y: k.oben, width: (rechts - szene::LINKS).max(0.0), height: k.hoehe,
                                onclick: {
                                    let name = k.skizze.clone();
                                    move |_| {
                                        if (z.gezogen)() {
                                            return;
                                        }
                                        let mut v = fenster.vorwahl;
                                        v.set(crate::fenster::Vorwahl::Bauen);
                                        crate::werkzeuge::oeffne(fenster, protokoll::Werkzeugart::Skizze, name.clone());
                                    }
                                },
                            }
                            rect { class: "streifen-grund", x: szene::LINKS, y: k.oben, width: (rechts - szene::LINKS).max(0.0), height: k.hoehe }
                            defs {
                                clipPath { id: "skizze-{lauf}-{i}",
                                    rect { x: szene::LINKS, y: k.oben, width: (rechts - szene::LINKS).max(0.0), height: k.hoehe }
                                }
                            }
                            if let Some(a) = &k.achse_y {
                                line { class: "null", x1: szene::LINKS, y1: a.null, x2: rechts, y2: a.null }
                                // Die obere Marke steht unter dem Titel der Skizze.
                                for (j, (y, t)) in a.marken.iter().enumerate() {
                                    text { key: "y{j}", class: "skala", x: szene::LINKS - 4.0, y: if j == 0 { y + 20.0 } else { y + 4.0 }, text_anchor: "end", "{t}" }
                                }
                                text { class: "skala", x: szene::LINKS - 4.0, y: a.null + 4.0, text_anchor: "end", "0" }
                            }
                            path { class: "lauf-skizze-flaeche", d: "{k.flaeche}", fill_rule: "evenodd", clip_path: "url(#skizze-{lauf}-{i})" }
                            path { class: "lauf-skizze-kontur", d: "{k.pfad}", clip_path: "url(#skizze-{lauf}-{i})" }
                            if let Some(p) = k.polar.as_ref().filter(|p| p.ist_weg()) {
                                {
                                    let marke = kreuz.as_ref().and_then(|c| p.marke(c.x));
                                    rsx! {
                                        path { class: "lauf-skizze-weg", d: "{p.weg_pfad()}", clip_path: "url(#skizze-{lauf}-{i})" }
                                        if let Some((ex, ey)) = marke {
                                            circle { class: "lauf-skizze-treffer", cx: ex, cy: ey, r: 4 }
                                        }
                                    }
                                }
                            } else if let Some(p) = &k.polar {
                                {
                                    let (mx, my) = p.mitte_px();
                                    let strahl = kreuz.as_ref().and_then(|c| p.strahl(c.x));
                                    rsx! {
                                        circle { class: "lauf-skizze-mitte", cx: mx, cy: my, r: 4 }
                                        if let Some(((ex, ey), _)) = strahl {
                                            line { class: "lauf-skizze-strahl", x1: mx, y1: my, x2: ex, y2: ey }
                                            circle { class: "lauf-skizze-treffer", cx: ex, cy: ey, r: 3 }
                                        }
                                    }
                                }
                            }
                            for (j, x) in k.stellen.iter().enumerate().filter(|(_, x)| drin(**x)) {
                                line { key: "w{j}", class: "lauf-skizze-stelle", x1: *x, y1: k.oben, x2: *x, y2: k.oben + k.hoehe }
                            }
                            for (j, (x, n, links)) in k.punkte.iter().enumerate().filter(|(_, (x, _, _))| drin(*x)) {
                                g { key: "p{j}",
                                    line { class: "lauf-skizze-tick", x1: *x, y1: k.oben + k.hoehe - 6.0, x2: *x, y2: k.oben + k.hoehe }
                                    text { class: "lauf-skizze-name", x: if *links { *x - 3.0 } else { *x + 3.0 }, y: k.oben + k.hoehe - 8.0,
                                        text_anchor: if *links { "end" } else { "start" }, "{n}" }
                                }
                            }
                        }
                    }
                }
                for (i, x) in s.brueche.iter().enumerate().filter(|(_, x)| drin(**x)) {
                    line { key: "b{i}", class: "lauf-bruch", x1: *x, y1: szene::SCHEMA - 8.0, x2: *x, y2: unten }
                }
                for (i, st) in s.streifen.iter().enumerate() {
                    g { key: "s{i}", class: if st.gesucht { "lauf-streifen gesucht" } else { "lauf-streifen" },
                        rect { class: "streifen-grund", x: szene::LINKS, y: st.oben, width: (rechts - szene::LINKS).max(0.0), height: szene::STREIFEN }
                        g { class: "streifen-beschriftung",
                            title { "{st.titel_voll}" }
                            for (j, t) in st.titel.iter().enumerate() {
                                text { key: "t{j}", class: "streifen-titel", x: t.x, y: t.y, text_anchor: t.anker, "{t.inhalt}" }
                            }
                        }
                        if let Some(t) = &st.einheit {
                            text { class: "streifen-einheit", x: t.x, y: t.y, text_anchor: t.anker, "{t.inhalt}" }
                        }
                        for (j, (y, t)) in st.skala.iter().enumerate() {
                            g { key: "k{j}",
                                line { class: "gitter", x1: szene::LINKS, y1: *y, x2: rechts, y2: *y }
                                text { class: "skala", x: szene::LINKS - 4.0, y: y + 4.0, text_anchor: "end", "{t}" }
                            }
                        }
                        defs {
                            clipPath { id: "ausschnitt-{lauf}-{i}",
                                rect { x: szene::LINKS, y: st.oben - 6.0, width: (rechts - szene::LINKS).max(0.0), height: szene::STREIFEN + 12.0 }
                            }
                        }
                        g { clip_path: "url(#ausschnitt-{lauf}-{i})",
                        if let Some(d) = &st.flaeche { path { class: "kurve-flaeche", d: "{d}" } }
                        }
                        if let Some(y) = st.null { line { class: "null", x1: szene::LINKS, y1: y, x2: rechts, y2: y } }
                        if let Some((y, t)) = &st.grenze {
                            line { class: "lauf-grenze", x1: szene::LINKS, y1: *y, x2: rechts, y2: *y }
                            text { class: "grenze-text", x: rechts + 4.0, y: y + 4.0, "{t}" }
                        }
                        if let Some(d) = &st.band { path { class: "lauf-band", d: "{d}", clip_path: "url(#ausschnitt-{lauf}-{i})" } }
                        if let (Some(d), Some(((y0, y1), m))) = (&st.band, &st.jenseits) {
                            defs {
                                clipPath { id: "jenseits-{lauf}-{i}",
                                    rect { x: szene::LINKS, y: *y0, width: (rechts - szene::LINKS).max(0.0), height: (y1 - y0).max(0.0) }
                                }
                            }
                            path { class: "lauf-band jenseits", d: "{d}", clip_path: "url(#jenseits-{lauf}-{i})" }
                            if m.x().is_none_or(drin) { Markenbild { marke: m.clone() } }
                        }
                        // Blasse und Geisterkurven können über den Streifen hinausgehen
                        // (andere Länge, andere Spanne): auf den Streifen beschnitten.
                        if st.alt.is_some() || st.geister.is_some() {
                            defs {
                                clipPath { id: "streifen-{lauf}-{i}",
                                    rect { x: szene::LINKS, y: st.oben - 6.0, width: (rechts - szene::LINKS).max(0.0), height: szene::STREIFEN + 12.0 }
                                }
                            }
                        }
                        if let Some(d) = &st.alt { path { class: "kurve blass", d: "{d}", clip_path: "url(#streifen-{lauf}-{i})" } }
                        if let Some((y, text)) = &st.stationaer {
                            g { class: "stationaer",
                                title { {t!("Stationäre Antwort derselben Frage: Hier kommt der Verlauf zur Ruhe.", "Steady-state answer of the same question: the curve settles here.")} }
                                line { x1: szene::LINKS, y1: *y, x2: rechts, y2: *y }
                                text { x: rechts - 2.0, y: *y - 3.0, text_anchor: "end", "{text}" }
                            }
                        }
                        if let Some((plus, minus)) = &st.geister {
                            path { class: "kurve geist plus", d: "{plus}", clip_path: "url(#streifen-{lauf}-{i})" }
                            path { class: "kurve geist minus", d: "{minus}", clip_path: "url(#streifen-{lauf}-{i})" }
                        }
                        path { class: "kurve", d: "{st.kurve}", clip_path: "url(#ausschnitt-{lauf}-{i})" }
                        for (j, m) in st.marken.iter().enumerate().filter(|(_, m)| m.x().is_none_or(drin) && m.punkt.is_none_or(|(_, y)| y >= st.oben - 2.0 && y <= st.oben + szene::STREIFEN + 2.0)) {
                            Markenbild { key: "m{j}", marke: m.clone() }
                        }
                    }
                }
                line { class: "achse", x1: szene::LINKS, y1: unten, x2: rechts, y2: unten }
                for (i, (x, t)) in s.achse.iter().enumerate() {
                    g { key: "a{i}",
                        line { class: "teilstrich", x1: *x, y1: unten, x2: *x, y2: unten + 5.0 }
                        text { class: "achse-text", x: *x, y: unten + 18.0, text_anchor: "middle", "{t}" }
                    }
                }
                text { class: "achse-titel", x: f64::midpoint(szene::LINKS, rechts), y: s.hoehe - 4.0, text_anchor: "middle",
                    title { "{s.achsentitel.voll}" }
                    "{s.achsentitel.kurz}"
                }
                if let Some(k) = kreuz {
                    g { class: "lauf-kreuz",
                        // Über einer Skizze mit Strahl oder Weg ist die Stelle keine Lage x: die
                        // Linie läuft an ihr vorbei (dort zeigt der Strahl oder die Marke sie).
                        for (j, (y1, y2)) in kreuzstuecke(&s.skizzen, szene::SCHEMA - 10.0, unten).into_iter().enumerate() {
                            line { key: "kl{j}", class: "kreuz", x1: k.px, y1, x2: k.px, y2 }
                        }
                        text { class: "kreuz-stelle", x: k.px, y: szene::SCHEMA - 14.0, text_anchor: "middle", "{k.stelle}" }
                        for (j, (py, t)) in k.werte.iter().enumerate() {
                            g { key: "{j}",
                                circle { class: "kreuz-punkt", cx: k.px, cy: *py, r: 3 }
                                text { class: "kreuz-wert", x: k.px + 6.0, y: py - 5.0, "{t}" }
                            }
                        }
                    }
                }
            }
            // Die Trefferflächen der Achsen: eigene Elemente, damit sie die Ereignisse
            // sicher bekommen (die Zeichnung selbst nimmt keine an).
            div {
                class: "achsen-flaeche achse-x",
                style: "left: 0; top: {unten}px; width: {s.breite}px; height: {szene::ACHSE}px;",
                title: "{achse_titel}",
                onpointerdown: {
                    let lauf = lauf.clone();
                    move |e: Event<PointerData>| {
                        e.stop_propagation();
                        e.prevent_default();
                        let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                        gezogen.set(false);
                        geste.set(Some(LaufGeste {
                            lauf: lauf.clone(),
                            ab: p.x,
                            sicht: aktuell,
                            bewegt: false,
                            zoomt: true,
                        }));
                    }
                },
                onwheel: {
                    let mut zoom_x = zoom_x.clone();
                    move |e: Event<WheelData>| {
                        e.stop_propagation();
                        let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                        zoom_x(&e, p.x);
                    }
                },
                ondoubleclick: {
                    let mut uebernehmen = uebernehmen.clone();
                    move |e: Event<MouseData>| {
                        e.stop_propagation();
                        uebernehmen(None);
                    }
                },
            }
            for (i, st) in s.streifen.iter().enumerate() {
                div {
                    key: "ya{i}",
                    class: "achsen-flaeche achse-y",
                    style: "left: {szene::LINKS - szene::SKALA}px; top: {st.oben}px; width: {szene::SKALA}px; height: {szene::STREIFEN}px;",
                    title: t!("y-Achse: Rad oder Ziehen zoomt, Umschalt+Ziehen verschiebt, Doppelklick stellt zurück", "y axis: wheel or dragging zooms, Shift+drag pans, double-click resets"),
                    onpointerdown: {
                        let lauf = lauf.clone();
                        let spanne = st.spanne;
                        move |e: Event<PointerData>| {
                            e.stop_propagation();
                            e.prevent_default();
                            let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                            gezogen.set(false);
                            y_geste.set(Some(YGeste {
                                lauf: lauf.clone(),
                                nr: i,
                                ab: e.client_coordinates().y,
                                zeile: p.y,
                                spanne,
                                schiebt: e.modifiers().shift(),
                                bewegt: false,
                            }));
                        }
                    },
                    onwheel: {
                        let mut y_uebernehmen = y_uebernehmen.clone();
                        let spanne = st.spanne;
                        move |e: Event<WheelData>| {
                            e.stop_propagation();
                            e.prevent_default();
                            let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                            let f = crate::zeiger::radfaktor(crate::zeiger::radschritte(e.delta()));
                            if let Some(n) = szene::y_gezoomt(spanne, p.y, f) {
                                y_uebernehmen(i, Some(n));
                            }
                        }
                    },
                    ondoubleclick: {
                        let mut y_uebernehmen = y_uebernehmen.clone();
                        move |e: Event<MouseData>| {
                            e.stop_propagation();
                            y_uebernehmen(i, None);
                        }
                    },
                }
            }
        }
    }
}

/// Pixel Ziehen auf der Achse für den Faktor e beim Zoomen.
const ZOOM_PIXEL: f64 = 120.0;

/// Das Feld für parametrische Verläufe unter den Streifen einer Laufgröße: X und Y getrennt
/// aus den gesuchten Verläufen (und der Laufgröße selbst), die Kurve von Y über X. Das
/// Fadenkreuz über den Streifen zeigt hier, wo auf der Kurve die Stelle liegt.
#[component]
fn Parametrisch(
    bild: Laufbild,
    verzeichnis: protokoll::Verzeichnis,
    marke_t: Option<f64>,
) -> Element {
    // Vor allen vorzeitigen Rückgaben, damit die Haken immer in gleicher Zahl laufen.
    let mut zeiger = use_signal(|| None::<(f64, f64)>);
    let z = Fragelage::hole().zustand().lauf;
    let v = &verzeichnis;
    // Zur Wahl: die Laufgröße und die gesuchten Verläufe.
    let mut optionen: Vec<GroesseName> = vec![bild.lauf.clone()];
    optionen.extend(bild.kurven.iter().map(|k| k.feld.clone()));
    if bild.kurven.is_empty() {
        return rsx! {};
    }
    let wahl = z
        .parametrisch
        .read()
        .iter()
        .find(|w| w.lauf == bild.lauf)
        .cloned()
        .unwrap_or(Parawahl {
            lauf: bild.lauf.clone(),
            x: None,
            y: None,
            gleich: false,
        });
    // Vorgabe: die ersten beiden Verläufe, bei einem Verlauf die Laufgröße gegen ihn.
    let vorgabe_x = if bild.kurven.len() >= 2 {
        optionen.get(1)
    } else {
        optionen.first()
    };
    let vorgabe_y = if bild.kurven.len() >= 2 {
        optionen.get(2)
    } else {
        optionen.get(1)
    };
    let waehle = |w: &Option<GroesseName>, vorgabe: Option<&GroesseName>| -> usize {
        w.as_ref()
            .and_then(|n| optionen.iter().position(|o| o == n))
            .or_else(|| vorgabe.and_then(|n| optionen.iter().position(|o| o == n)))
            .unwrap_or(0)
    };
    let ix = waehle(&wahl.x, vorgabe_x);
    let iy = waehle(&wahl.y, vorgabe_y);
    let reihe = |n: &GroesseName| -> Option<&[f64]> {
        if *n == bild.lauf {
            Some(bild.x.as_slice())
        } else {
            bild.kurve(n).map(|k| k.werte.as_slice())
        }
    };
    let (Some(nx), Some(ny)) = (optionen.get(ix), optionen.get(iy)) else {
        return rsx! {};
    };
    let xs = reihe(nx).unwrap_or_default();
    let ys = reihe(ny).unwrap_or_default();
    let breite = (z.breite)().max(szene::BREITE_MIN);
    let hoehe = (breite * 0.55).clamp(240.0, 420.0);
    let s = parametrisch::paraszene(xs, ys, breite, hoehe, wahl.gleich);
    let titel = |n: &GroesseName, breite: f64| {
        crate::diagramm::groessentitel(
            szene::beschreibung(v, n),
            n.als_str(),
            &crate::format::einheit_schoen(szene::einheit(v, n)),
            breite,
        )
    };
    let x_titel = titel(nx, breite - parametrisch::LINKS - parametrisch::RECHTS);
    let y_titel = titel(ny, hoehe - parametrisch::OBEN - parametrisch::UNTEN);
    // Der Zeiger im Feld: der nächste Punkt der Kurve mit seinen Werten und der Stelle.
    let fadenkreuz = s.as_ref().zip(zeiger()).and_then(|(s, (px, py))| {
        let t = s.naechster(px, py, 40.0)?;
        let (x0, x1) = (
            *xs.get(t.index)?,
            *xs.get(t.index + 1).unwrap_or(xs.get(t.index)?),
        );
        let (y0, y1) = (
            *ys.get(t.index)?,
            *ys.get(t.index + 1).unwrap_or(ys.get(t.index)?),
        );
        let (p0, p1) = (
            *bild.x.get(t.index)?,
            *bild.x.get(t.index + 1).unwrap_or(bild.x.get(t.index)?),
        );
        let lerp = |a: f64, b: f64| a + t.anteil * (b - a);
        let mit = |n: &GroesseName, w: f64| {
            format!(
                "{n} = {}",
                crate::format::mit_einheit(w, szene::einheit(v, n), 4)
            )
        };
        let text = format!(
            "{}, {}, {}",
            mit(nx, lerp(x0, x1)),
            mit(ny, lerp(y0, y1)),
            mit(&bild.lauf, lerp(p0, p1))
        );
        Some((t.pixel, text))
    });
    let marke = s.as_ref().zip(marke_t).and_then(|(s, t)| {
        let x = szene::an_stelle(&bild.x, xs, t)?;
        let y = szene::an_stelle(&bild.x, ys, t)?;
        let (a, b) = s.pixel(x, y);
        let drin = a >= parametrisch::LINKS
            && a <= s.rechts()
            && b >= parametrisch::OBEN
            && b <= s.unten();
        drin.then(|| {
            (
                a,
                b,
                format!(
                    "{} = {}",
                    bild.lauf,
                    crate::format::mit_einheit(t, szene::einheit(v, &bild.lauf), 4)
                ),
            )
        })
    });
    let setze = {
        let lauf = bild.lauf.clone();
        move |f: Box<dyn FnOnce(&mut Parawahl)>| {
            let mut liste = z.parametrisch;
            let mut l = liste.write();
            if let Some(w) = l.iter_mut().find(|w| w.lauf == lauf) {
                f(w);
            } else {
                let mut w = Parawahl {
                    lauf: lauf.clone(),
                    x: None,
                    y: None,
                    gleich: false,
                };
                f(&mut w);
                l.push(w);
            }
        }
    };
    let (setze_x, setze_y, setze_gleich) = (setze.clone(), setze.clone(), setze);
    let opts_x = optionen.clone();
    let opts_y = optionen.clone();
    rsx! {
        div { class: "parametrisch",
            h4 {
                {t!(
                    format!("Parametrischer Verlauf über {}", szene::benannt(v, &bild.lauf)),
                    format!("Parametric plot over {}", szene::benannt(v, &bild.lauf))
                )}
            }
            div { class: "geist-wahl",
                label {
                    {t!("X:", "X:")}
                    select {
                        onchange: move |e| {
                            if let Some(n) = e.value().parse::<usize>().ok().and_then(|i| opts_x.get(i).cloned()) {
                                setze_x(Box::new(move |w| w.x = Some(n)));
                            }
                        },
                        for (i, o) in optionen.iter().enumerate() {
                            option { key: "{o}", value: "{i}", selected: i == ix, "{szene::benannt(v, o)}" }
                        }
                    }
                }
                label {
                    {t!("Y:", "Y:")}
                    select {
                        onchange: move |e| {
                            if let Some(n) = e.value().parse::<usize>().ok().and_then(|i| opts_y.get(i).cloned()) {
                                setze_y(Box::new(move |w| w.y = Some(n)));
                            }
                        },
                        for (i, o) in optionen.iter().enumerate() {
                            option { key: "{o}", value: "{i}", selected: i == iy, "{szene::benannt(v, o)}" }
                        }
                    }
                }
                label {
                    title: t!("ein Pixel in x und y gleich viel Einheit (nur sinnvoll bei gleicher Einheit)", "one pixel is the same amount of units in x and y (only meaningful for equal units)"),
                    input {
                        r#type: "checkbox",
                        checked: wahl.gleich,
                        onchange: move |e| {
                            let an = e.checked();
                            setze_gleich(Box::new(move |w| w.gleich = an));
                        },
                    }
                    {t!(" gleicher Maßstab", " equal scale")}
                }
            }
            if let Some(s) = &s {
                div {
                    class: "para-flaeche",
                    onpointermove: move |e| {
                        let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                        zeiger.set(Some((p.x, p.y)));
                    },
                    onpointerleave: move |_| zeiger.set(None),
                svg { class: "para-svg", width: "{s.breite}", height: "{s.hoehe}", view_box: "0 0 {s.breite} {s.hoehe}",
                    rect { class: "streifen-grund", x: parametrisch::LINKS, y: parametrisch::OBEN, width: (s.rechts() - parametrisch::LINKS).max(0.0), height: (s.unten() - parametrisch::OBEN).max(0.0) }
                    for (i, (y, t)) in s.y_achse.iter().enumerate() {
                        g { key: "y{i}",
                            line { class: "gitter", x1: parametrisch::LINKS, y1: *y, x2: s.rechts(), y2: *y }
                            text { class: "skala", x: parametrisch::LINKS - 4.0, y: y + 4.0, text_anchor: "end", "{t}" }
                        }
                    }
                    for (i, (x, t)) in s.x_achse.iter().enumerate() {
                        g { key: "x{i}",
                            line { class: "gitter", x1: *x, y1: parametrisch::OBEN, x2: *x, y2: s.unten() }
                            text { class: "skala", x: *x, y: s.unten() + 15.0, text_anchor: "middle", "{t}" }
                        }
                    }
                    if let Some(y) = s.null_y { line { class: "null", x1: parametrisch::LINKS, y1: y, x2: s.rechts(), y2: y } }
                    if let Some(x) = s.null_x { line { class: "null", x1: x, y1: parametrisch::OBEN, x2: x, y2: s.unten() } }
                    path { class: "para-kurve", d: "{s.pfad}" }
                    if let Some((a, b)) = s.start {
                        circle { class: "para-start", cx: a, cy: b, r: 3.5 }
                    }
                    if let Some((a, b)) = s.ende {
                        circle { class: "para-ende", cx: a, cy: b, r: 3.5 }
                    }
                    if let Some(((a, b), text)) = &fadenkreuz {
                        line { class: "para-kreuz", x1: parametrisch::LINKS, y1: *b, x2: s.rechts(), y2: *b }
                        line { class: "para-kreuz", x1: *a, y1: parametrisch::OBEN, x2: *a, y2: s.unten() }
                        circle { class: "para-punkt", cx: *a, cy: *b, r: 4 }
                        text {
                            class: "para-marke-text",
                            x: if *a > s.breite * 0.6 { a - 8.0 } else { a + 8.0 },
                            y: (b - 8.0).max(parametrisch::OBEN + 12.0),
                            text_anchor: if *a > s.breite * 0.6 { "end" } else { "start" },
                            "{text}"
                        }
                    }
                    if fadenkreuz.is_none() && let Some((a, b, text)) = &marke {
                        circle { class: "para-marke", cx: *a, cy: *b, r: 5 }
                        text { class: "para-marke-text", x: a + 8.0, y: b - 8.0, "{text}" }
                    }
                    text { class: "achse-titel", x: f64::midpoint(parametrisch::LINKS, s.rechts()), y: s.hoehe - 6.0, text_anchor: "middle",
                        title { "{x_titel.voll}" }
                        "{x_titel.kurz}"
                    }
                    text { class: "achse-titel", transform: "translate(14 {f64::midpoint(parametrisch::OBEN, s.unten())}) rotate(-90)", text_anchor: "middle",
                        title { "{y_titel.voll}" }
                        "{y_titel.kurz}"
                    }
                }
                }
                p { class: "leise klein",
                    {t!("● Beginn, ○ Ende der Kurve; der Zeiger im Feld zeigt die Werte an der nächsten Stelle der Kurve, der Zeiger über den Streifen markiert dort die Stelle.", "● start, ○ end of the curve; the pointer in the field shows the values at the nearest point of the curve, the pointer over the strips marks its position here.")}
                }
            } else {
                p { class: "leise", {t!("Keine endlichen Werte für diese Wahl.", "No finite values for this choice.")} }
            }
        }
    }
}

/// Ob die Skizzenstreifen über den Kurven eingeklappt sind (gilt für alle Bilder).
static SKIZZE_ZU: GlobalSignal<bool> = Signal::global(|| false);

/// Eine Marke auf einer Kurve.
#[component]
fn Markenbild(marke: szene::Marke) -> Element {
    let m = &marke;
    rsx! {
        g { class: if m.verletzt { "lauf-marke verletzt" } else { "lauf-marke" },
            if let Some((x, y0, y1)) = m.linie {
                line { class: "marke-linie", x1: x, y1: y0, x2: x, y2: y1 }
            }
            if let Some((x, y)) = m.punkt {
                circle { cx: x, cy: y, r: 4.5 }
            }
            text { x: m.text.x, y: m.text.y, text_anchor: m.text.anker, "{m.text.inhalt}" }
        }
    }
}

/// Der Satz unter den Bildern zum Band: welche Größen über welche Spanne laufen.
#[component]
fn Bandsatz(band: Bandantwort, verzeichnis: protokoll::Verzeichnis) -> Element {
    let v = &verzeichnis;
    let groessen = band
        .kasten
        .iter()
        .map(|k| {
            let woher = match k.herkunft {
                Bandherkunft::Unsicher => t!("unsicher", "uncertain"),
                Bandherkunft::Bereich => t!("Bereich der Frage", "range of the question"),
            };
            let e = szene::einheit(v, &k.groesse);
            format!(
                "{} {} … {} ({woher})",
                szene::benannt(v, &k.groesse),
                crate::format::mit_einheit(k.von, e, 4),
                crate::format::mit_einheit(k.bis, e, 4)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let Ok(laeufe) = &band.baender else {
        return rsx! {};
    };
    let wirkt = |g: &GroesseName| {
        laeufe.iter().any(|l| {
            l.kurven.iter().any(|c| c.wirkende.contains(g))
                || l.nachweise.iter().any(|c| c.wirkende.contains(g))
        })
    };
    let ohne: Vec<String> = band
        .kasten
        .iter()
        .filter(|k| !wirkt(&k.groesse))
        .map(|k| k.groesse.to_string())
        .collect();
    rsx! {
        p { class: "lauf-band-satz",
            span { class: "band-muster" }
            {t!(
                format!("Band: kleinster und größter Wert jedes Verlaufs, wenn diese Größen ihre Spanne durchlaufen: {groessen}."),
                format!("Band: smallest and largest value of each plot while these quantities run through their span: {groessen}.")
            )}
            if !ohne.is_empty() {
                {t!(format!(" {} ändert keinen Verlauf.", ohne.join(", ")), format!(" {} changes no plot.", ohne.join(", ")))}
            }
            span { class: "leise", {t!(" Gerechnet an allen Ecken; ein Extrem im Inneren der Spannen fehlt darin.", " Computed at all corners; an extreme inside the spans is not included.")} }
        }
    }
}

/// Die Stücke der senkrechten Fadenkreuzlinie von `oben` bis `unten` ohne die Streifen der
/// Skizzen, die die Stelle als Winkel oder Bogenlänge zeigen (nicht als Lage `x`).
fn kreuzstuecke(skizzen: &[szene::Skizzenstreifen], oben: f64, unten: f64) -> Vec<(f64, f64)> {
    let mut luecken: Vec<(f64, f64)> = skizzen
        .iter()
        .filter(|k| !k.zu && k.polar.is_some())
        .map(|k| (k.oben, k.oben + k.hoehe))
        .collect();
    luecken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut aus = Vec::new();
    let mut von = oben;
    for (a, b) in luecken {
        if a > von {
            aus.push((von, a));
        }
        von = von.max(b);
    }
    if unten > von {
        aus.push((von, unten));
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::spur;

    #[test]
    fn spur_der_vorschau() {
        // Null bleibt im Blick: ein rein positiver Verlauf endet unten an der Null.
        let d = spur(&[0.0, 1.0, 2.0], &[0.0, 2.0, 1.0], 100.0, 22.0).expect("Spur");
        assert_eq!(d, "M0.0,21.0 L50.0,1.0 L100.0,11.0");
        // Lücken unterbrechen die Spur.
        let d = spur(
            &[0.0, 1.0, 2.0, 3.0],
            &[1.0, f64::NAN, 1.0, 2.0],
            30.0,
            22.0,
        )
        .expect("Spur");
        assert_eq!(d.matches('M').count(), 2);
        // Ohne zwei gültige Punkte keine Spur.
        assert!(spur(&[0.0], &[1.0], 30.0, 22.0).is_none());
    }
}
