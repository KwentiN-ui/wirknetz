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
                    let beiwerk = Beiwerk {
                        alt: alt_bild,
                        geist: geist_bild,
                        band_kurven: lauf_band.map_or(&[], |l| l.kurven.as_slice()),
                        band_nachweise: lauf_band.map_or(&[], |l| l.nachweise.as_slice()),
                        stationaer,
                        skizze_zu: SKIZZE_ZU(),
                    };
                    let s = szene::laufszene(bild, v, breite, &beiwerk);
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
                            p { class: "spanne-zeile",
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
    rsx! {
        div {
            class: "lauf-flaeche",
            onpointermove: move |e| {
                let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                zeiger.set(Some((lauf_zeiger.clone(), p.x)));
            },
            onpointerleave: move |_| zeiger.set(None),
            svg { class: "lauf-svg", width: "{s.breite}", height: "{s.hoehe}", view_box: "0 0 {s.breite} {s.hoehe}",
                g { class: "lauf-schema",
                    line { class: "schema-linie", x1: *sx0, y1: 26, x2: *sx1, y2: 26 }
                    text { class: "streifen-titel", x: szene::LINKS - 10.0, y: 30, text_anchor: "end", {t!("Bedingungen", "Conditions")} }
                    for (i, b) in bedingungen.iter().enumerate() {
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
                            for (j, x) in k.stellen.iter().enumerate() {
                                line { key: "w{j}", class: "lauf-skizze-stelle", x1: *x, y1: k.oben, x2: *x, y2: k.oben + k.hoehe }
                            }
                            for (j, (x, n, links)) in k.punkte.iter().enumerate() {
                                g { key: "p{j}",
                                    line { class: "lauf-skizze-tick", x1: *x, y1: k.oben + k.hoehe - 6.0, x2: *x, y2: k.oben + k.hoehe }
                                    text { class: "lauf-skizze-name", x: if *links { *x - 3.0 } else { *x + 3.0 }, y: k.oben + k.hoehe - 8.0,
                                        text_anchor: if *links { "end" } else { "start" }, "{n}" }
                                }
                            }
                        }
                    }
                }
                for (i, x) in s.brueche.iter().enumerate() {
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
                        if let Some(d) = &st.flaeche { path { class: "kurve-flaeche", d: "{d}" } }
                        if let Some(y) = st.null { line { class: "null", x1: szene::LINKS, y1: y, x2: rechts, y2: y } }
                        if let Some((y, t)) = &st.grenze {
                            line { class: "lauf-grenze", x1: szene::LINKS, y1: *y, x2: rechts, y2: *y }
                            text { class: "grenze-text", x: rechts + 4.0, y: y + 4.0, "{t}" }
                        }
                        if let Some(d) = &st.band { path { class: "lauf-band", d: "{d}" } }
                        if let (Some(d), Some(((y0, y1), m))) = (&st.band, &st.jenseits) {
                            defs {
                                clipPath { id: "jenseits-{lauf}-{i}",
                                    rect { x: szene::LINKS, y: *y0, width: (rechts - szene::LINKS).max(0.0), height: (y1 - y0).max(0.0) }
                                }
                            }
                            path { class: "lauf-band jenseits", d: "{d}", clip_path: "url(#jenseits-{lauf}-{i})" }
                            Markenbild { marke: m.clone() }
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
                        path { class: "kurve", d: "{st.kurve}" }
                        for (j, m) in st.marken.iter().enumerate() {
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
