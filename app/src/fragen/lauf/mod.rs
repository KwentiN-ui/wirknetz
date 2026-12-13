//! „Verlauf über x“ (über `t`): die gelösten Felder der Frage als Kurven über ihrer
//! Laufgröße, in der Mitte unter den Ergebnissen. Je Laufgröße ein Bild mit allen
//! Verläufen untereinander, den Bedingungen an Stellen darüber und den Nachweisen für alle
//! Stellen darunter. Das Fadenkreuz nennt die Werte aller Streifen an derselben Stelle.
//!
//! Beim Überfahren einer bekannten Größe im Einfluss erscheinen Geisterkurven für ±10 %;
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
    let breite = (z.breite)();
    let mut breite_signal = z.breite;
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
            // Die Zeile bleibt stehen, damit das Bild beim Überfahren des Einflusses nicht springt.
            p { class: "geist-legende",
                if let Some(g) = geist {
                    span { class: "muster plus" }
                    "{szene::benannt(v, &g.bekannt)} +10 %"
                    span { class: "muster minus" }
                    "{szene::benannt(v, &g.bekannt)} −10 %"
                } else {
                    span { class: "leise", {t!("Zeiger auf eine Zeile im Einfluss: Verläufe mit dieser Größe ±10 %.", "Pointer on a row in Influence: plots with this quantity ±10 %.")} }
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
                    };
                    let s = szene::laufszene(bild, v, breite, &beiwerk);
                    let knapp = szene::knappe_buckel(bild);
                    rsx! {
                        div { key: "{bild.lauf}", class: "lauf-bild",
                            h3 { {t!(format!("Verlauf über {}", szene::benannt(v, &bild.lauf)), format!("Plot over {}", szene::benannt(v, &bild.lauf)))} }
                            LaufSvg { szene: s, lauf: bild.lauf.clone() }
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

/// Ein Bild als SVG mit Fadenkreuz.
#[component]
fn LaufSvg(szene: Laufszene, lauf: GroesseName) -> Element {
    let z = Fragelage::hole().zustand().lauf;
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
                            text { class: "bedingung-text", x: b.text.x, y: b.text.y, text_anchor: b.text.anker, "{b.text.inhalt}" }
                        }
                    }
                }
                for (i, x) in s.brueche.iter().enumerate() {
                    line { key: "b{i}", class: "lauf-bruch", x1: *x, y1: szene::SCHEMA - 8.0, x2: *x, y2: unten }
                }
                for (i, st) in s.streifen.iter().enumerate() {
                    g { key: "s{i}", class: if st.gesucht { "lauf-streifen gesucht" } else { "lauf-streifen" },
                        rect { class: "streifen-grund", x: szene::LINKS, y: st.oben, width: (rechts - szene::LINKS).max(0.0), height: szene::STREIFEN }
                        for (j, t) in st.titel.iter().enumerate() {
                            text { key: "t{j}", class: "streifen-titel", x: t.x, y: t.y, text_anchor: t.anker, "{t.inhalt}" }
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
                text { class: "achse-titel", x: f64::midpoint(szene::LINKS, rechts), y: s.hoehe - 4.0, text_anchor: "middle", "{s.achsentitel}" }
                if let Some(k) = kreuz {
                    g { class: "lauf-kreuz",
                        line { class: "kreuz", x1: k.px, y1: szene::SCHEMA - 10.0, x2: k.px, y2: unten }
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
