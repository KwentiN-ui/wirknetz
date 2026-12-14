//! Unten der Verlauf: die gesuchten Größen über einer bekannten Größe, je gesuchter ein
//! Streifen über derselben x-Achse. Das Fadenkreuz folgt dem Zeiger über alle Streifen und
//! nennt die Werte dort; ein Klick (oder Ziehen und Loslassen) setzt die bekannte Größe auf
//! diesen Wert, und die Antwort rechnet dort.
//!
//! Gezeichnet wird aus [`szene::Streifenbild`] (rein, getestet); die Ansicht setzt es in SVG
//! um. Das SVG fängt keine Zeigerereignisse: Sie hängen an einer Fläche um die Streifen,
//! deren Koordinaten zugleich die des Bilds sind (Blitz-tauglich, keine Messung im Browser).

mod saetze;
pub mod szene;

use dioxus::prelude::*;
use protokoll::{FrageFehler, GroesseName, Schlauchantwort, VerlaufAnfrage, VerlaufAntwort};

use super::{Fragelage, daten};
use crate::arbeit::{Abfrage, Rechnung, use_rechnung_in};
use crate::feld::Eingabefeld;
use szene::{Beiwerk, Rahmen, Streifenbild};

/// Höchstzahl der Streifen; die übrigen gesuchten Größen nennt ein Satz.
const STREIFEN_HOECHSTENS: usize = 6;
/// So viele Stellen hat ein Streubereich (gleichmäßig aus den Punkten des Verlaufs).
const SCHLAUCH_STELLEN: usize = 13;

/// Der Zeiger über den Streifen: Pixelspalte und ob gerade gezogen wird.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zeiger {
    /// Pixelspalte (gleich für alle Streifen).
    pub px: f64,
    /// Ob die Taste gedrückt ist (beim Loslassen wird gesetzt).
    pub zieht: bool,
}

/// Zustand des Verlaufs im Fenster (überlebt Sprach- und Vorwahlwechsel).
#[derive(Clone, Copy)]
pub struct Verlaufszustand {
    /// Der Verlauf der offenen Frage (`None`: kein Verlauf gewählt).
    pub rechnung: Rechnung<Option<Result<VerlaufAntwort, FrageFehler>>>,
    /// Der letzte gültige Verlauf; scheitert ein neuer, bleibt er blass stehen.
    pub gut: Signal<Option<VerlaufAntwort>>,
    /// Der Verlauf beim Beginn der letzten Geste am Schieber, blass hinter dem neuen.
    pub blass: Signal<Option<VerlaufAntwort>>,
    /// Achsen linear statt logarithmisch.
    pub linear: Signal<bool>,
    /// Streubereich (Schlauch) um die Kurven an.
    pub schlauch_an: Signal<bool>,
    /// Der Streubereich, erst beim Einschalten gerechnet.
    pub schlauch: Rechnung<Option<Result<Schlauchantwort, String>>>,
    /// Zeiger über den Streifen.
    pub zeiger: Signal<Option<Zeiger>>,
    /// Gemessene Breite der Streifen.
    pub breite: Signal<f64>,
}

impl Verlaufszustand {
    /// Leer, ohne Hook (die Signale gehören dem Fenster).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            rechnung: Rechnung::neu(),
            gut: Signal::new(None),
            blass: Signal::new(None),
            linear: Signal::new(false),
            schlauch_an: Signal::new(false),
            schlauch: Rechnung::neu(),
            zeiger: Signal::new(None),
            breite: Signal::new(szene::BREITE_VORGABE),
        }
    }
}

/// Gleichmäßig verteilte Stellen eines Verlaufs für den Streubereich.
fn schlauch_stellen(v: &VerlaufAntwort) -> Vec<f64> {
    let n = v.punkte.len();
    let m = SCHLAUCH_STELLEN.min(n);
    (0..m)
        .filter_map(|i| {
            let j = if m > 1 { i * (n - 1) / (m - 1) } else { 0 };
            v.punkte.get(j).map(|p| p.x)
        })
        .collect()
}

/// Größte halbe Breite des Streubereichs relativ zum Wert, über alle Stellen und gesuchten
/// Größen: Auf Achsen über Zehnerpotenzen sieht man wenige Prozent kaum.
fn schlauch_breite(s: &Schlauchantwort) -> Option<f64> {
    s.punkte
        .iter()
        .flat_map(|(_, k)| k.gesucht.iter())
        .filter_map(|(_, b)| {
            let (lo, hi) = (b.kleinster.as_ref()?.wert, b.groesster.as_ref()?.wert);
            let mitte = b.am_wert.unwrap_or(0.5 * (lo + hi)).abs();
            (mitte > 0.0).then(|| (hi - lo).abs() / (2.0 * mitte))
        })
        .filter(|x| x.is_finite())
        .reduce(f64::max)
}

/// Der Verlauf unten.
#[component]
pub fn VerlaufUnten() -> Element {
    let lage = Fragelage::hole();
    let fz = lage.zustand();
    let z = fz.verlauf;
    use_rechnung_in(
        move || {
            let o = lage.offen()?;
            let s = lage.stand()?;
            let w = s.verlaufswahl()?.clone();
            s.frage.sucht_etwas().then(|| {
                (
                    o.ordner,
                    VerlaufAnfrage {
                        frage: s.frage,
                        ueber: w.ueber,
                        spanne: w.spanne,
                    },
                    lage.ordnerstand(),
                )
            })
        },
        daten::verlauf,
        z.rechnung,
    );
    use_rechnung_in(
        move || {
            if !(z.schlauch_an)() {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            let gut = z.gut.read();
            let v = gut.as_ref()?;
            Some((
                o.ordner,
                protokoll::SchlauchAnfrage {
                    frage: s.frage,
                    ueber: v.ueber.clone(),
                    stellen: schlauch_stellen(v),
                },
                lage.ordnerstand(),
            ))
        },
        daten::schlauch,
        z.schlauch,
    );
    // Jeden gültigen Verlauf merken.
    use_effect(move || {
        let mut gut = z.gut;
        if let Abfrage::Da(Some(Ok(v))) = &*z.rechnung.ergebnis.read() {
            gut.set(Some(v.clone()));
        }
    });
    // Beginnt eine Geste am Schieber, bleibt der Verlauf davor blass stehen.
    let mut geste = use_signal(|| false);
    use_effect(move || {
        let jetzt = (fz.bezug)().is_some();
        if jetzt && !*geste.peek() {
            let mut blass = z.blass;
            blass.set(z.gut.peek().clone());
        }
        if *geste.peek() != jetzt {
            geste.set(jetzt);
        }
    });

    let Some(stand) = lage.stand() else {
        return rsx! {};
    };
    let bekannte = stand.bekannte();
    let wahl = stand.verlaufswahl().cloned();
    let wahlverlauf = stand.wahlverlaufwahl().cloned();
    let auswahlen: Vec<protokoll::AuswahlName> = stand
        .frage
        .wahlen
        .iter()
        .map(|w| w.auswahl.clone())
        .collect();
    let verzeichnis = lage.gute().map(|a| a.verzeichnis).unwrap_or_default();
    rsx! {
        div { class: "verlauf",
            div { class: "verlauf-kopf",
                span { class: "leise", {t!("Verlauf über", "Curve over")} }
                if bekannte.is_empty() && auswahlen.is_empty() {
                    span { class: "leise", {t!(" – die Frage hat noch keine bekannte Größe.", " – the question has no known quantity yet.")} }
                }
                if !bekannte.is_empty() || !auswahlen.is_empty() {
                    select {
                        class: "verlauf-wahl",
                        title: t!("Worüber der Verlauf läuft: eine bekannte Größe oder alle Zeilen einer Auswahl", "What the plot runs over: a known quantity or all rows of a choice"),
                        onchange: {
                            let bekannte = bekannte.clone();
                            let auswahlen = auswahlen.clone();
                            move |e: Event<FormData>| {
                                let wert = e.value();
                                if let Some(a) = wert.strip_prefix('a').and_then(|i| i.parse::<usize>().ok()).and_then(|i| auswahlen.get(i).cloned()) {
                                    lage.aendere(move |s| s.zeige_wahlverlauf(Some(a)));
                                } else {
                                    let g = wert.parse::<usize>().ok().and_then(|i| bekannte.get(i).cloned());
                                    lage.aendere(move |s| {
                                        s.zeige_wahlverlauf(None);
                                        s.zeige_verlauf(g);
                                    });
                                }
                            }
                        },
                        option { value: "-", selected: wahl.is_none() && wahlverlauf.is_none(), {t!("– keiner –", "– none –")} }
                        for (i, g) in bekannte.iter().enumerate() {
                            option {
                                key: "{g}",
                                value: "{i}",
                                selected: wahl.as_ref().is_some_and(|w| &w.ueber == g),
                                {super::lesen::im_satz(g, &verzeichnis)}
                            }
                        }
                        for (i, a) in auswahlen.iter().enumerate() {
                            option {
                                key: "a{a}",
                                value: "a{i}",
                                selected: wahlverlauf.as_ref() == Some(a),
                                {t!(format!("alle Zeilen von {a}"), format!("all rows of {a}"))}
                            }
                        }
                    }
                }
                if wahl.is_some() {
                    Achsenwahl {}
                    Schlauchschalter {}
                }
            }
            if let Some(a) = wahlverlauf.clone() {
                super::diskret::WahlverlaufUnten { auswahl: a }
            } else if wahl.is_some() {
                Streifen {}
            } else if !stand.bekannte().is_empty() {
                p { class: "leise",
                    {t!("Eine bekannte Größe wählen: Alle gesuchten Größen erscheinen dann als Streifen über ihr. Das Fadenkreuz nennt die Werte; ein Klick setzt die Größe dorthin.", "Choose a known quantity: all sought quantities then appear as strips over it. The crosshair names the values; a click sets the quantity there.")}
                }
            }
        }
    }
}

/// Wahl der Achsen: log-log oder linear.
#[component]
fn Achsenwahl() -> Element {
    let mut linear = Fragelage::hole().zustand().verlauf.linear;
    let an = linear();
    rsx! {
        span { class: "achsen-wahl", role: "group",
            button {
                r#type: "button",
                class: if an { "klein" } else { "klein gewaehlt" },
                title: t!("Logarithmische Achsen (wo die Werte positiv sind): ein Potenzgesetz ist eine Gerade, ihre Steigung ist der Exponent.", "Logarithmic axes (where the values are positive): a power law is a straight line, its slope is the exponent."),
                onclick: move |_| linear.set(false),
                "log-log"
            }
            button {
                r#type: "button",
                class: if an { "klein gewaehlt" } else { "klein" },
                title: t!("Lineare Achsen: die Kurve, wie sie im Diagramm auf Papier aussähe.", "Linear axes: the curve as it would look in a chart on paper."),
                onclick: move |_| linear.set(true),
                "linear"
            }
        }
    }
}

/// Schalter für den Streubereich: nur, wenn die Antwort unsichere Größen mit Bereich hat.
#[component]
fn Schlauchschalter() -> Element {
    let fz = Fragelage::hole().zustand();
    let z = fz.verlauf;
    let da = matches!(&*fz.unschaerfe.ergebnis.read(), Abfrage::Da(Some(Ok(u))) if !u.gesamt.kasten.is_empty());
    if !da {
        return rsx! {};
    }
    let mut an = z.schlauch_an;
    let ein = an();
    let rechnet = (z.schlauch.rechnet)();
    let (breite, fehler) = match &*z.schlauch.ergebnis.read() {
        Abfrage::Da(Some(Ok(s))) => (schlauch_breite(s), None),
        Abfrage::Da(Some(Err(f))) => (None, Some(f.clone())),
        _ => (None, None),
    };
    rsx! {
        button {
            r#type: "button",
            class: if ein { "klein gewaehlt" } else { "klein" },
            title: t!("Streubereich um jede Kurve: wie weit sie sich bewegt, wenn die unsicheren Größen ihren Bereich durchlaufen (wird beim Einschalten gerechnet)", "Scatter range around every curve: how far it moves when the uncertain quantities run through their range (computed when switched on)"),
            onclick: move |_| an.set(!ein),
            {t!("Streubereich", "Scatter range")}
        }
        if ein && rechnet {
            span { class: "leise", {t!("rechnet …", "computing …")} }
        } else if let (true, Some(p)) = (ein, breite) {
            span { class: "leise",
                {t!(format!("bis ±{} % um die Kurve", crate::format::kurz(p * 100.0)), format!("up to ±{} % around the curve", crate::format::kurz(p * 100.0)))}
            }
        }
        if let (true, Some(f)) = (ein, fehler) {
            span { class: "leise", "{f}" }
        }
    }
}

/// Die Streifen mit Fadenkreuz, darunter Spanne, Sätze und Zahlen.
#[component]
fn Streifen() -> Element {
    let lage = Fragelage::hole();
    let fz = lage.zustand();
    let z = fz.verlauf;
    let ergebnis = z.rechnung.ergebnis.read();
    let gut = z.gut.read();
    let (fehler, v): (Option<FrageFehler>, Option<&VerlaufAntwort>) = match &*ergebnis {
        Abfrage::Da(Some(Ok(v))) => (None, Some(v)),
        Abfrage::Da(Some(Err(f))) => (Some(f.clone()), gut.as_ref()),
        Abfrage::Da(None) | Abfrage::Laeuft => (None, gut.as_ref()),
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler", {t!("Die Rechnung des Verlaufs brach ab.", "The computation of the curve aborted.")} } };
        }
    };
    let ueber = lage
        .stand()
        .and_then(|s| s.verlaufswahl().map(|w| w.ueber.clone()));
    // Ein Verlauf über eine andere Größe ist nur blass zu gebrauchen, solange der neue rechnet.
    let Some(v) = v.filter(|v| Some(&v.ueber) == ueber.as_ref()) else {
        return rsx! {
            if let Some(f) = fehler { p { class: "meldung fehler", "{f}" } }
            else { p { class: "leise", {t!("Rechne den Verlauf …", "Computing the curve …")} } }
        };
    };
    let veraltet = fehler.is_some();
    let linear = (z.linear)();
    let breite = (z.breite)().max(LINKS_MIN);
    let blass = z.blass.read();
    let bereich = match &*fz.bereich.ergebnis.read() {
        Abfrage::Da(Some(Ok(a))) => {
            a.baender
                .kasten
                .iter()
                .find(|(g, _, _)| *g == v.ueber)
                .map(|(_, von, bis)| {
                    let schlecht = super::band::schlechteste(&a.baender).and_then(|(_, e)| {
                        e.stelle
                            .werte
                            .iter()
                            .find(|(g, _)| *g == v.ueber)
                            .map(|(_, x)| *x)
                    });
                    (*von, *bis, schlecht)
                })
        }
        _ => None,
    };
    let schlauch = z.schlauch.ergebnis.read();
    let schlauch: Option<&Schlauchantwort> = match (&*schlauch, (z.schlauch_an)()) {
        (Abfrage::Da(Some(Ok(s))), true) if s.ueber == v.ueber => Some(s),
        _ => None,
    };
    let gezeigt: Vec<(usize, &GroesseName)> = v
        .gesucht
        .iter()
        .enumerate()
        .take(STREIFEN_HOECHSTENS)
        .collect();
    let weitere = v.gesucht.len().saturating_sub(STREIFEN_HOECHSTENS);
    let hoehe = if gezeigt.len() > 2 { 110.0 } else { 140.0 };
    let letzter = gezeigt.len().saturating_sub(1);
    let bilder: Vec<(GroesseName, Option<Streifenbild>)> = gezeigt
        .iter()
        .enumerate()
        .map(|(i, &(k, g))| {
            let unten = i == letzter;
            let r = Rahmen {
                breite,
                hoehe: hoehe + if unten { szene::UNTEN } else { 0.0 },
                x_beschriftet: unten,
            };
            let beiwerk = Beiwerk {
                blass: blass.as_ref(),
                bereich,
                schlauch: schlauch
                    .map(|s| {
                        s.punkte
                            .iter()
                            .filter_map(|(x, kb)| {
                                let b = kb.gesucht(g)?;
                                Some((*x, b.kleinster.as_ref()?.wert, b.groesster.as_ref()?.wert))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            };
            (g.clone(), szene::streifenbild(v, k, r, linear, &beiwerk))
        })
        .collect();
    // Zeigerlogik am ersten Bild (alle teilen die x-Achse).
    let lage0 = bilder
        .iter()
        .find_map(|(_, b)| b.as_ref().map(|b| b.lage.clone()));
    let zeiger = (z.zeiger)();
    let x_zeiger = zeiger.and_then(|p| lage0.as_ref().and_then(|l| l.x_bei(p.px)));
    let ueber_name = v.ueber.clone();
    let mut zeiger_signal = z.zeiger;
    let mut breite_signal = z.breite;
    let setzen = {
        let lage0 = lage0.clone();
        let ueber_name = ueber_name.clone();
        move |px: f64| {
            let Some(x) = lage0.as_ref().and_then(|l| l.x_bei(px)) else {
                return;
            };
            let text = crate::sprache::dezimal(&format!("{}", super::schieber::gerundet(x)));
            let g = ueber_name.clone();
            lage.aendere(move |s| s.setze_wert(&g, text));
        }
    };
    // Gesuchte, deren Zahl in der Antwort eine Näherung um den Bezug ist: der Verlauf
    // rechnet um denselben Bezug, also trägt ihr Streifen die Kennzeichnung.
    let naeherung = |g: &GroesseName| -> Option<String> {
        let a = lage.gute()?;
        let e = a.mit_zahl().find(|e| &e.gesucht == g)?;
        e.kennzeichnung.ist_naeherung().then(|| {
            let um = a.bezug.as_ref().map_or_else(
                || t!("den Bezug", "the reference").to_owned(),
                |p| t!(format!("den Punkt {p}"), format!("point {p}")),
            );
            t!(
                format!("Näherung um {um}: Die Kurve folgt dem Potenzgesetz der Stärke-Blöcke und wird mit dem Abstand vom Bezug ungenauer."),
                format!("Approximation around {um}: the curve follows the power law of the scaling blocks and gets less accurate with distance from the reference.")
            )
        })
    };
    let einheit_x = v
        .verzeichnis
        .groesse(&v.ueber)
        .map_or(String::new(), |g| g.einheit.clone());
    rsx! {
        if let Some(f) = &fehler {
            p { class: "meldung fehler", "{f}" }
        }
        div {
            class: if veraltet { "streifen-gitter blass" } else { "streifen-gitter" },
            onresize: move |e| {
                if let Ok(s) = e.get_content_box_size()
                    && s.width > 0.0
                    && (*breite_signal.peek() - s.width).abs() > 0.5
                {
                    breite_signal.set(s.width);
                }
            },
            onpointerdown: move |e| {
                e.prevent_default();
                let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                zeiger_signal.set(Some(Zeiger { px: p.x, zieht: true }));
            },
            onpointermove: move |e| {
                let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                let zieht = zeiger_signal.peek().is_some_and(|z| z.zieht);
                zeiger_signal.set(Some(Zeiger { px: p.x, zieht }));
            },
            onpointerup: move |e| {
                let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                if zeiger_signal.peek().is_some_and(|z| z.zieht) {
                    setzen(p.x);
                }
                zeiger_signal.set(Some(Zeiger { px: p.x, zieht: false }));
            },
            onpointerleave: move |_| zeiger_signal.set(None),
            for (i, (g, bild)) in bilder.into_iter().enumerate() {
                div { key: "{g}", class: "streifen",
                    if let Some(t) = naeherung(&g) {
                        span { class: "streifen-naeherung", title: "{t}", {t!("≈ Näherung", "≈ approximation")} }
                    }
                    if let Some(b) = bild {
                        StreifenSvg { nr: i, bild: b, x: x_zeiger, einheit_x: einheit_x.clone(), einheit_y: v.verzeichnis.groesse(&g).map_or(String::new(), |i| i.einheit.clone()), zieht: zeiger.is_some_and(|z| z.zieht) }
                    } else {
                        p { class: "leise",
                            {t!(format!("{g}: Werte nicht positiv, kein logarithmisches Bild (lineare Achsen wählen oder die Zahlen lesen)."), format!("{g}: values not positive, no logarithmic picture (choose linear axes or read the numbers)."))}
                        }
                    }
                    if i == 0 && weitere > 0 {
                        p { class: "leise", {t!(format!("{weitere} weitere gesuchte Größen ohne Streifen (stehen in den Zahlen)."), format!("{weitere} more sought quantities without a strip (listed in the numbers)."))} }
                    }
                }
            }
        }
        for n in v.nicht_bewertet.iter() {
            p { key: "{n.nachweis}", class: "leise",
                {t!(format!("{} ist im Verlauf nicht bewertet: Auf seinem Weg stehen Blöcke ohne Formel.", n.nachweis), format!("{} is not assessed in the curve: blocks without a formula lie on its path.", n.nachweis))}
            }
        }
        Spannenfeld { antwort: v.clone() }
        details { class: "verlauf-details",
            summary { {t!("Legende, Sätze und Zahlen", "Legend, sentences and numbers")} }
            p { class: "leise", {saetze::legende(szene::ueber_menge(v))} }
            for (k, g) in v.gesucht.iter().enumerate() {
                Zahlen { key: "{g}", antwort: v.clone(), k }
            }
        }
    }
}

/// Schmalste Breite der Streifen.
const LINKS_MIN: f64 = 240.0;

/// Ein Streifen als SVG mit Fadenkreuz bei `x`.
#[component]
fn StreifenSvg(
    nr: usize,
    bild: Streifenbild,
    x: Option<f64>,
    einheit_x: String,
    einheit_y: String,
    zieht: bool,
) -> Element {
    let b = &bild;
    let r = b.rahmen;
    let (links, rechts, oben, unten) = (szene::LINKS, r.rechts(), szene::OBEN, r.unten());
    let kreuz = x.and_then(|x| b.lage.punkt(x).map(|p| (x, p)));
    rsx! {
        svg {
            class: "verlauf-svg",
            width: "{r.breite}",
            height: "{r.hoehe}",
            view_box: "0 0 {r.breite} {r.hoehe}",
            if let Some((a, e)) = b.tragweite {
                rect { class: "tragweite", x: a, y: oben, width: (e - a).max(0.0), height: unten - oben }
            }
            for (i, (_, a, e)) in b.verletzt.iter().enumerate() {
                rect { key: "{i}", class: "verletzt", x: *a, y: oben, width: (e - a).max(0.0), height: unten - oben }
            }
            if let Some((a, e, s)) = b.bereich {
                rect { class: "bereich-flaeche", x: a.min(e), y: oben, width: (e - a).abs(), height: unten - oben }
                if let Some(s) = s {
                    line { class: "bereich-marke", x1: s, x2: s, y1: oben, y2: unten }
                }
            }
            for (i, s) in b.senkrecht.iter().enumerate() {
                g { key: "s{i}",
                    line { class: "gitter", x1: s.px, y1: oben, x2: s.px, y2: unten }
                    if !s.text.is_empty() {
                        text { x: s.px, y: unten + 16.0, text_anchor: "middle", "{s.text}" }
                    }
                }
            }
            for (i, s) in b.waagerecht.iter().enumerate() {
                g { key: "w{i}",
                    line { class: "gitter", x1: links, y1: s.px, x2: rechts, y2: s.px }
                    if !s.text.is_empty() {
                        text { x: links - 6.0, y: s.px + 4.0, text_anchor: "end", "{s.text}" }
                    }
                }
            }
            if let Some(y) = b.null {
                line { class: "null", x1: links, y1: y, x2: rechts, y2: y }
            }
            line { class: "achse", x1: links, y1: unten, x2: rechts, y2: unten }
            line { class: "achse", x1: links, y1: oben, x2: links, y2: unten }
            if let Some(t) = &b.x_titel {
                text { x: f64::midpoint(links, rechts), y: r.hoehe - 8.0, text_anchor: "middle",
                    title { "{t.voll}" }
                    "{t.kurz}"
                }
            }
            text { class: "y-titel", x: links, y: oben - 8.0,
                title { "{b.y_titel.voll}" }
                "{b.y_titel.kurz}"
            }
            for (i, m) in b.marken.iter().enumerate() {
                g { key: "m{i}", class: m.art.klasse(),
                    line { x1: m.x, y1: oben, x2: m.x, y2: unten }
                    text { x: m.text_x, y: m.text_y, "{m.text}" }
                }
            }
            defs {
                clipPath { id: "verlauf-flaeche-{nr}",
                    rect { x: links, y: oben, width: (rechts - links).max(0.0), height: (unten - oben).max(0.0) }
                }
            }
            g { clip_path: "url(#verlauf-flaeche-{nr})",
                if let Some(p) = &b.schlauch {
                    polygon { class: "schlauch", points: "{p}" }
                }
                if let Some(p) = &b.blass {
                    polyline { class: "blass", points: "{p}" }
                }
                if let Some(p) = &b.kurzform {
                    polyline { class: "kurzform", points: "{p}" }
                }
                for (i, p) in b.stuecke.iter().enumerate() {
                    polyline { key: "k{i}", class: "modell", points: "{p}" }
                }
                if !b.stufen.is_empty() {
                    polyline { class: "stufenlinie", points: crate::diagramm::punkte(b.stufen.iter().copied()) }
                    for (i, (sx, sy)) in b.stufen.iter().enumerate() {
                        circle { key: "p{i}", class: "stufe", cx: *sx, cy: *sy, r: 3.5 }
                    }
                }
            }
            circle { class: "ort", cx: b.ort.0, cy: b.ort.1, r: 5 }
            if let Some((x, (px, py, y))) = kreuz {
                line { class: "kreuz", x1: px, x2: px, y1: oben, y2: unten }
                circle { class: if zieht { "zug" } else { "kreuz" }, cx: px, cy: py, r: 5 }
                {
                    let text = format!(
                        "{} → {}",
                        crate::format::mit_einheit(x, &einheit_x, 4),
                        crate::format::mit_einheit(y, &einheit_y, 4)
                    );
                    let w = crate::diagramm::textbreite(&text);
                    let tx = if px + 8.0 + w > rechts { px - 8.0 - w } else { px + 8.0 };
                    // Unten an der Linie, wo keine Marke steht; mit hellem Grund lesbar über
                    // der Kurve.
                    let ty = unten - 5.0;
                    rsx! {
                        rect { class: "kreuz-grund", x: tx - 2.0, y: ty - 11.0, width: w + 4.0, height: 14 }
                        text { class: "kreuz-text", x: tx, y: ty, "{text}" }
                    }
                }
            }
        }
    }
}

/// Eingabe der Spanne: Faktoren über eine positive Größe, Werte über eine mit Vorzeichen
/// oder eine Menge. Vorbelegt mit den Enden des gezeigten Verlaufs.
#[component]
fn Spannenfeld(antwort: VerlaufAntwort) -> Element {
    let lage = Fragelage::hole();
    let v = &antwort;
    let menge = szene::ueber_menge(v);
    let werte = szene::mass_x(v) == crate::diagramm::Mass::Linear || menge;
    let ende = |p: Option<&protokoll::Verlaufspunkt>| {
        p.map_or_else(String::new, |p| match p.stelle {
            protokoll::Stelle::Faktor(_) if menge => {
                crate::sprache::dezimal(&format!("{}", super::schieber::gerundet(p.x)))
            }
            protokoll::Stelle::Faktor(f) => {
                crate::sprache::dezimal(&format!("{}", super::schieber::gerundet(f)))
            }
            protokoll::Stelle::Wert(x) => {
                crate::sprache::dezimal(&format!("{}", super::schieber::gerundet(x)))
            }
        })
    };
    let vorgabe = (ende(v.punkte.first()), ende(v.punkte.last()));
    // Neu vorbelegen, sobald ein anderer Verlauf da ist.
    let mut unten = use_signal(|| vorgabe.0.clone());
    let mut oben = use_signal(|| vorgabe.1.clone());
    let mut zuletzt = use_signal(|| vorgabe.clone());
    if *zuletzt.peek() != vorgabe {
        zuletzt.set(vorgabe.clone());
        unten.set(vorgabe.0.clone());
        oben.set(vorgabe.1.clone());
    }
    let ort = v.punkte.get(v.ort).map_or(1.0, |p| p.x);
    let ueber = v.ueber.clone();
    let setzen = move |_| {
        let (a, b) = (
            protokoll::dezimalpunkt(unten.peek().trim()).into_owned(),
            protokoll::dezimalpunkt(oben.peek().trim()).into_owned(),
        );
        let zahl = |t: &str| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok();
        let spanne = match (menge, zahl(&a), zahl(&b)) {
            // Werte einer Menge gehen als Faktoren um den Ort; der Ort bleibt eingeschlossen.
            (true, Some(von), Some(bis)) if ort > 0.0 => protokoll::Spanne::Faktoren {
                unten: format!("{}", (von / ort).min(1.0)),
                oben: format!("{}", (bis / ort).max(1.0)),
            },
            _ if werte && !menge => protokoll::Spanne::Werte { von: a, bis: b },
            _ => protokoll::Spanne::Faktoren { unten: a, oben: b },
        };
        let g = ueber.clone();
        lage.aendere(move |s| {
            if let Some(w) = s.verlauf.as_mut().filter(|w| w.ueber == g) {
                w.spanne = Some(spanne);
            }
        });
    };
    let was = if werte {
        t!(
            format!("Werte von {}", v.ueber),
            format!("Values of {}", v.ueber)
        )
    } else {
        t!(
            format!("Faktoren um den Ort von {}", v.ueber),
            format!("Factors around the location of {}", v.ueber)
        )
    };
    let eigene = lage
        .stand()
        .and_then(|s| s.verlaufswahl().map(|w| w.spanne.is_some()))
        .unwrap_or(false);
    let ueber_zurueck = v.ueber.clone();
    rsx! {
        p { class: "spanne-zeile",
            span { "{was}: " }
            Eingabefeld { wert: unten, class: "spanne", groesse: 8 }
            span { {t!(" bis ", " to ")} }
            Eingabefeld { wert: oben, class: "spanne", groesse: 8 }
            button { r#type: "button", class: "klein", onclick: setzen, {t!("Spanne setzen", "Set span")} }
            if eigene {
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: move |_| {
                        let g = ueber_zurueck.clone();
                        lage.aendere(move |s| {
                            if let Some(w) = s.verlauf.as_mut().filter(|w| w.ueber == g) {
                                w.spanne = None;
                            }
                        });
                    },
                    {t!("Vorgabe", "Default")}
                }
            }
        }
    }
}

/// Sätze und Zahlentabelle der k-ten Gesuchten.
#[component]
fn Zahlen(antwort: VerlaufAntwort, k: usize) -> Element {
    let v = &antwort;
    let Some(g) = v.gesucht.get(k) else {
        return rsx! {};
    };
    let saetze = saetze::saetze(v, k);
    let saetze::Tabelle {
        koepfe,
        zeilen,
        hinweis,
    } = saetze::tabelle(v, k);
    rsx! {
        h4 { "{g}" }
        ul { class: "verlauf-saetze",
            for (i, s) in saetze.into_iter().enumerate() {
                li { key: "{i}", "{s}" }
            }
        }
        div { class: "verlauf-zahlen",
            table {
                thead { tr {
                    for (i, kopf) in koepfe.into_iter().enumerate() {
                        th { key: "{i}", "{kopf}" }
                    }
                } }
                tbody {
                    for (i, zellen) in zeilen {
                        tr { key: "{i}", class: if i == v.ort { "ort" },
                            for (j, zelle) in zellen.into_iter().enumerate() {
                                td { key: "{j}", class: "zahl", "{zelle}" }
                            }
                        }
                    }
                }
            }
        }
        p { class: "leise", "{hinweis}" }
    }
}
