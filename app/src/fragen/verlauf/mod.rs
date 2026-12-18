//! Unten der Verlauf: die gesuchten Größen über einer bekannten Größe, je gesuchter ein
//! Streifen über derselben x-Achse. Das Fadenkreuz folgt dem Zeiger über alle Streifen und
//! nennt die Werte dort; ein Klick setzt die bekannte Größe auf diesen Wert, und die
//! Antwort rechnet dort. Wie in einem Plot zum Anfassen ändert man den Ausschnitt der
//! x-Achse direkt: Ziehen im Bild verschiebt ihn, Ziehen an der x-Achse (oder das Rad dort,
//! im Bild mit Strg) zoomt, ein Doppelklick auf die Achse stellt die Vorgabe wieder her. Der
//! Verlauf wird dann für den neuen Ausschnitt gerechnet.
//!
//! Gezeichnet wird aus [`szene::Streifenbild`] (rein, getestet); die Ansicht setzt es in SVG
//! um. Das SVG fängt keine Zeigerereignisse: Sie hängen an einer Fläche um die Streifen,
//! deren Koordinaten zugleich die des Bilds sind (Blitz-tauglich, keine Messung im Browser).

pub mod saetze;
pub mod szene;

use dioxus::prelude::*;
use protokoll::{FrageFehler, GroesseName, Schlauchantwort, VerlaufAnfrage, VerlaufAntwort};

use super::{Fragelage, daten};
use crate::arbeit::{Abfrage, Rechnung, Zwischen, use_rechnung_in, use_rechnung_in_abbrechbar};
use crate::diagramm::Achse;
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
    /// Ob die Taste gedrückt ist (beim Loslassen ohne Ziehen wird gesetzt).
    pub zieht: bool,
    /// Ob der Zeiger über der Beschriftung der x-Achse steht (dort zoomt Ziehen).
    pub auf_achse: bool,
}

/// Ein Druck auf die Streifen: Klick (setzt den Wert), Verschieben oder Zoomen des
/// Ausschnitts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geste {
    /// An der x-Achse gedrückt: Ziehen zoomt; sonst verschiebt es.
    pub zoomt: bool,
    /// Pixelspalte beim Drücken.
    pub ab: f64,
    /// Die x-Achse beim Drücken.
    pub lx: Achse,
    /// Rechte Kante der Zeichenfläche.
    pub rechts: f64,
    /// Ob über die Schwelle gezogen wurde (dann kein Klick mehr).
    pub bewegt: bool,
}

/// Ein Druck auf die y-Achse eines Streifens: Ziehen zoomt um die gedrückte Zeile,
/// mit Umschalt verschiebt es.
#[derive(Debug, Clone, PartialEq)]
pub struct YGeste {
    /// Schlüssel des Streifens (Verlauf, Größe, Maß).
    pub schluessel: String,
    /// Die y-Achse des Streifens beim Drücken.
    pub ly: Achse,
    /// Pixelzeile im Streifen beim Drücken.
    pub zeile: f64,
    /// Bildschirmzeile beim ersten Ziehen (`None`: noch nicht gezogen).
    pub ab: Option<f64>,
    /// Mit Umschalt gedrückt: Ziehen verschiebt statt zu zoomen.
    pub schiebt: bool,
}

/// Zustand des Verlaufs im Fenster (überlebt Sprach- und Vorwahlwechsel).
#[derive(Clone, Copy)]
pub struct Verlaufszustand {
    /// Der Verlauf der offenen Frage (`None`: kein Verlauf gewählt).
    pub rechnung: Rechnung<Option<Result<VerlaufAntwort, FrageFehler>>>,
    /// Die Verläufe auf den Ästen anderer Lösungen (gestrichelt), im Hintergrund nachgeladen,
    /// wenn die Suche am Ort weitere Lösungen fand.
    pub aeste: Rechnung<Option<Vec<(String, VerlaufAntwort)>>>,
    /// Die letzten Äste, die gerechnet waren: blass stehen sie, bis neue da sind (beim Ziehen
    /// am Schieber), und werden erst geleert, wenn die Suche nichts mehr findet.
    pub aeste_gut: Signal<Vec<(String, VerlaufAntwort)>>,
    /// Griff der laufenden Rechnung des Verlaufs: Zwischenstände und Abbruch.
    pub zwischen: Signal<Zwischen<VerlaufAntwort>>,
    /// Der Verlauf, wie er sich gerade aufbaut (nur, solange er rechnet).
    pub teil: Signal<Option<VerlaufAntwort>>,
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
    /// Gemessene Höhe der Streifen (unten liegt die Beschriftung der x-Achse).
    pub hoehe: Signal<f64>,
    /// Der laufende Druck auf die Streifen.
    pub geste: Signal<Option<Geste>>,
    /// Der Ausschnitt während des Ziehens (erst beim Loslassen in die Frage).
    pub vorschau: Signal<Option<(f64, f64)>>,
    /// Feste y-Ausschnitte je Streifen (Schlüssel, von, bis); nur im Fenster, nicht in der
    /// Frage.
    pub y_sicht: Signal<Vec<(String, (f64, f64))>>,
    /// Der laufende Druck auf eine y-Achse.
    pub y_geste: Signal<Option<YGeste>>,
    /// Der y-Ausschnitt während des Ziehens.
    pub y_vorschau: Signal<Option<(String, (f64, f64))>>,
}

impl Verlaufszustand {
    /// Leer, ohne Hook (die Signale gehören dem Fenster).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            rechnung: Rechnung::neu(),
            aeste: Rechnung::neu(),
            aeste_gut: Signal::new(Vec::new()),
            zwischen: Signal::new(Zwischen::default()),
            teil: Signal::new(None),
            gut: Signal::new(None),
            blass: Signal::new(None),
            linear: Signal::new(false),
            schlauch_an: Signal::new(false),
            schlauch: Rechnung::neu(),
            zeiger: Signal::new(None),
            breite: Signal::new(szene::BREITE_VORGABE),
            hoehe: Signal::new(0.0),
            geste: Signal::new(None),
            vorschau: Signal::new(None),
            y_sicht: Signal::new(Vec::new()),
            y_geste: Signal::new(None),
            y_vorschau: Signal::new(None),
        }
    }
}

/// Höchstzahl der Äste anderer Lösungen im Verlauf.
const AESTE_HOECHSTENS: usize = 3;

/// Die Nebenlösungen, deren Ast der Verlauf zeigt: vollständig durchgerechnete, benannt wie in
/// der Tabelle der weiteren Lösungen ("Lösung 2" …), mit ihrer Belegung als Start.
fn aeste_der_suche(
    a: &protokoll::WeitereLoesungenAntwort,
) -> Vec<(String, Vec<protokoll::Groessenwert>)> {
    a.teile
        .iter()
        .flat_map(|teil| teil.nebenloesungen.iter().enumerate())
        .filter(|(_, n)| n.vollstaendig == protokoll::Vollstaendigkeit::Vollstaendig)
        .take(AESTE_HOECHSTENS)
        .map(|(i, n)| {
            (
                t!(format!("Lösung {}", i + 2), format!("Solution {}", i + 2)),
                n.belegung.clone(),
            )
        })
        .collect()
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
    // Der Verlauf baut sich auf: erst grob, dann feiner, wo er sich stark ändert. Jeder
    // Zwischenstand kommt über den Griff in `teil`; eine neue Anfrage bricht die laufende ab.
    use_rechnung_in_abbrechbar(
        move || {
            let o = lage.offen()?;
            let s = lage.stand()?;
            let w = s.verlaufswahl()?.clone();
            let spanne = s.verlaufsspanne();
            s.frage.sucht_etwas().then(|| {
                (
                    o.ordner,
                    VerlaufAnfrage {
                        frage: s.frage,
                        ueber: w.ueber,
                        spanne,
                    },
                    lage.ordnerstand(),
                    z.zwischen.peek().clone(),
                )
            })
        },
        daten::verlauf,
        z.rechnung,
        // Ein abgebrochener Verlauf ist ein Bruchstück und gehört nicht in die Ablage.
        |k, _| k.as_ref().is_none_or(|k| !k.3.abgebrochen()),
        |k| {
            if let Some(k) = k {
                k.3.brich_ab();
            }
        },
    );
    use_future(move || async move {
        let mut teil = z.teil;
        let mut empfaenger = z.zwischen.peek().empfaenger();
        while empfaenger.changed().await.is_ok() {
            let stand = empfaenger.borrow_and_update().clone();
            teil.set(stand);
        }
    });
    // Äste anderer Lösungen: erst, wenn die Suche ruht und am Ort weitere Lösungen kennt;
    // ändert sich die Frage, fällt der Schlüssel weg und die Äste verschwinden.
    use_rechnung_in(
        move || {
            let o = lage.offen()?;
            let s = lage.stand()?;
            let w = s.verlaufswahl()?.clone();
            let spanne = s.verlaufsspanne();
            if (fz.weitere.stand)() != super::weitere::Suchstand::Ruht {
                return None;
            }
            let antwort = fz.weitere.letzte.read();
            let aeste = aeste_der_suche(antwort.as_deref()?);
            if aeste.is_empty() || !s.frage.sucht_etwas() {
                return None;
            }
            let verlauf = VerlaufAnfrage {
                frage: s.frage,
                ueber: w.ueber,
                spanne,
            };
            Some((
                o.ordner,
                aeste
                    .into_iter()
                    .map(|(n, belegung)| {
                        (
                            n,
                            protokoll::NebenastAnfrage {
                                verlauf: verlauf.clone(),
                                belegung,
                            },
                        )
                    })
                    .collect(),
                lage.ordnerstand(),
            ))
        },
        daten::verlauf_aeste,
        z.aeste,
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
    // Gerechnete Äste merken; leeren, wenn die Suche ruht und keine Nebenlösung mehr kennt.
    use_effect(move || {
        let mut gut = z.aeste_gut;
        if let Abfrage::Da(Some(v)) = &*z.aeste.ergebnis.read() {
            gut.set(v.clone());
        }
    });
    use_effect(move || {
        let mut gut = z.aeste_gut;
        let ruht = (fz.weitere.stand)() == super::weitere::Suchstand::Ruht;
        let keine = fz
            .weitere
            .letzte
            .read()
            .as_deref()
            .is_none_or(|a| aeste_der_suche(a).is_empty());
        if ruht && keine && !gut.peek().is_empty() {
            gut.set(Vec::new());
        }
    });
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
                        title: t!("Worüber der Verlauf läuft: eine bekannte Größe oder alle Zeilen einer Variantentabelle", "What the plot runs over: a known quantity or all rows of a variant table"),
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

/// Schalter für den Streubereich: nur, wenn die Frage streuende Größen hat.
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
            title: t!("Streubereich um jede Kurve: wie weit sie sich bewegt, wenn die streuenden Größen ihre Spanne durchlaufen (wird beim Einschalten gerechnet)", "Scatter range around every curve: how far it moves when the scattering quantities run through their span (computed when switched on)"),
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

/// Die Streifen mit Fadenkreuz, darunter die Bedienzeile mit dem JSON-Export.
#[component]
fn Streifen() -> Element {
    let lage = Fragelage::hole();
    let fz = lage.zustand();
    let z = fz.verlauf;
    let ergebnis = z.rechnung.ergebnis.read();
    let gut = z.gut.read();
    // Solange er rechnet, zeigt der Plot den Stand, den die Rechnung bisher hat.
    let teil = z.teil.read();
    let rechnet = (z.rechnung.rechnet)();
    let baut_auf = rechnet && teil.is_some();
    let (fehler, v): (Option<FrageFehler>, Option<&VerlaufAntwort>) = match &*ergebnis {
        _ if baut_auf => (None, teil.as_ref()),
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
    // Der Ausschnitt der x-Achse: beim Ziehen die Vorschau, sonst der der Frage.
    let gewaehlt = lage
        .stand()
        .and_then(|s| s.verlaufswahl().and_then(|w| w.sicht))
        .map(|s| (s.von, s.bis));
    let sicht = (z.vorschau)().or(gewaehlt);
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
    let aeste_ergebnis = z.aeste.ergebnis.read();
    let aeste_gut = z.aeste_gut.read();
    // Frisch nur, wenn die Suche ruht und der Ast zu dieser Frage gerechnet ist; sonst
    // stehen die letzten Äste blass da.
    let ruht = (fz.weitere.stand)() == super::weitere::Suchstand::Ruht;
    let (aeste, aeste_blass): (Vec<(String, &VerlaufAntwort)>, bool) = match &*aeste_ergebnis {
        Abfrage::Da(Some(a)) if ruht && !a.is_empty() => {
            (a.iter().map(|(n, a)| (n.clone(), a)).collect(), false)
        }
        _ => (
            aeste_gut.iter().map(|(n, a)| (n.clone(), a)).collect(),
            true,
        ),
    };
    let schlauch = z.schlauch.ergebnis.read();
    let schlauch: Option<&Schlauchantwort> = match (&*schlauch, (z.schlauch_an)()) {
        (Abfrage::Da(Some(Ok(s))), true) if s.ueber == v.ueber => Some(s),
        _ => None,
    };
    let json_daten = (v.clone(), schlauch.cloned());
    let json_name = super::export::dateiname(&[
        t!("verlauf", "plot"),
        &v.gesucht
            .iter()
            .map(GroesseName::als_str)
            .collect::<Vec<_>>()
            .join("_"),
        t!("ueber", "over"),
        v.ueber.als_str(),
    ]);
    let gezeigt: Vec<(usize, &GroesseName)> = v
        .gesucht
        .iter()
        .enumerate()
        .take(STREIFEN_HOECHSTENS)
        .collect();
    let weitere = v.gesucht.len().saturating_sub(STREIFEN_HOECHSTENS);
    let hoehe = if gezeigt.len() > 2 { 110.0 } else { 140.0 };
    let letzter = gezeigt.len().saturating_sub(1);
    let y_gewaehlt = z.y_sicht.read().clone();
    let bilder: Vec<(GroesseName, Option<Streifenbild>)> = gezeigt
        .iter()
        .enumerate()
        .map(|(i, &(k, g))| {
            let unten = i == letzter;
            let schluessel = y_schluessel(&v.ueber, g, linear);
            let r = Rahmen {
                breite,
                hoehe: hoehe + if unten { szene::UNTEN } else { 0.0 },
                x_beschriftet: unten,
            };
            let beiwerk = Beiwerk {
                blass: blass.as_ref(),
                aeste: aeste.clone(),
                aeste_blass,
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
                sicht,
                sicht_y: (z.y_vorschau)()
                    .filter(|(k, _)| *k == schluessel)
                    .map(|(_, b)| b)
                    .or_else(|| {
                        y_gewaehlt
                            .iter()
                            .find(|(k, _)| *k == schluessel)
                            .map(|(_, b)| *b)
                    }),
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
    let mut hoehe_signal = z.hoehe;
    let mut geste_signal = z.geste;
    let mut vorschau = z.vorschau;
    let mut y_sicht = z.y_sicht;
    let mut y_geste = z.y_geste;
    let mut y_vorschau = z.y_vorschau;
    // Ziehen an einer y-Achse: Vorschau des Ausschnitts bei Bildschirmzeile `y`.
    let mut y_bewegen = move |y: f64| {
        let Some(mut g) = y_geste.peek().clone() else {
            return;
        };
        let ab = *g.ab.get_or_insert(y);
        y_geste.set(Some(g.clone()));
        let dy = y - ab;
        let roh = if g.schiebt {
            szene::y_verschoben(g.ly, dy)
        } else {
            szene::y_gezoomt(g.ly, g.zeile, (-dy / ZOOM_PIXEL).exp())
        };
        if Achse::fest(g.ly.mass, roh.0, roh.1, 0.0, 1.0).is_some() {
            y_vorschau.set(Some((g.schluessel, roh)));
        }
    };
    let mut y_loslassen = move || {
        y_geste.set(None);
        if let Some((k, b)) = y_vorschau.take() {
            let mut liste = y_sicht.peek().clone();
            liste.retain(|(h, _)| *h != k);
            liste.push((k, b));
            y_sicht.set(liste);
        }
    };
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
    // Über einer positiven Größe (oder einer Wertemenge) rechnet der Kern in Faktoren um den
    // Ort; der Ausschnitt bleibt im Bereich der Größe.
    let faktoren = szene::ueber_menge(v) || szene::mass_x(v) == crate::diagramm::Mass::Log;
    let (g_unten, g_oben) = v
        .verzeichnis
        .groesse(&v.ueber)
        .and_then(|g| g.bereich)
        .map_or((None, None), |g| (g.unten, g.oben));
    let begrenze = move |mass, roh: (f64, f64)| {
        let (mut a, b) = szene::begrenzt(mass, roh, g_unten, g_oben)?;
        if faktoren && a <= 0.0 {
            a = b * 1e-3;
        }
        Some((a, b))
    };
    let ausschnitt = move |g: Geste, px: f64| {
        let roh = if g.zoomt {
            szene::gezoomt(g.lx, g.rechts, g.ab, ((px - g.ab) / ZOOM_PIXEL).exp())
        } else {
            szene::verschoben(g.lx, g.rechts, px - g.ab)
        };
        begrenze(g.lx.mass, roh)
    };
    let uebernehmen = {
        let g = ueber_name.clone();
        move |b: Option<(f64, f64)>| {
            let g = g.clone();
            let sicht = b.map(|(von, bis)| super::zustand::Sicht { von, bis, faktoren });
            lage.aendere(move |s| s.setze_sicht(&g, sicht));
        }
    };
    // Ende eines Drucks: nach Ziehen den Ausschnitt in die Frage, sonst (im Bild) setzen.
    let loslassen = {
        let uebernehmen = uebernehmen.clone();
        move |px: Option<f64>| {
            let Some(g) = geste_signal.take() else {
                return;
            };
            if g.bewegt {
                if let Some(b) = vorschau.take() {
                    uebernehmen(Some(b));
                }
            } else if let (false, Some(px)) = (g.zoomt, px) {
                setzen(px);
            }
        }
    };
    let auf_achse = move |y: f64| {
        let h = *hoehe_signal.peek();
        h > 0.0 && y > h - szene::UNTEN
    };
    let lx0 = lage0.as_ref().map(|l| (l.lx, l.rechts));
    let klasse = match (*z.geste.read(), zeiger) {
        (Some(g), _) if g.bewegt && !g.zoomt => "streifen-gitter schiebt",
        (Some(g), _) if g.zoomt => "streifen-gitter auf-achse",
        (None, Some(p)) if p.auf_achse => "streifen-gitter auf-achse",
        _ => "streifen-gitter",
    };
    let klasse = if veraltet {
        format!("{klasse} blass")
    } else {
        klasse.to_owned()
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
    let punkte_jetzt = v.punkte.len();
    rsx! {
        if let Some(f) = &fehler {
            p { class: "meldung fehler", "{f}" }
        }
        if baut_auf {
            p { class: "leise",
                {t!(
                    format!("Der Verlauf baut sich auf ({punkte_jetzt} Punkte bisher) …"),
                    format!("The curve is being built up ({punkte_jetzt} points so far) …")
                )}
            }
        }
        div {
            class: "{klasse}",
            onresize: move |e| {
                if let Ok(s) = e.get_content_box_size() {
                    if s.width > 0.0 && (*breite_signal.peek() - s.width).abs() > 0.5 {
                        breite_signal.set(s.width);
                    }
                    if (*hoehe_signal.peek() - s.height).abs() > 0.5 {
                        hoehe_signal.set(s.height);
                    }
                }
            },
            onpointerdown: move |e| {
                e.prevent_default();
                let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                let achse = auf_achse(p.y);
                if let Some((lx, rechts)) = lx0 {
                    geste_signal.set(Some(Geste { zoomt: achse, ab: p.x, lx, rechts, bewegt: false }));
                }
                zeiger_signal.set(Some(Zeiger { px: p.x, zieht: !achse, auf_achse: achse }));
            },
            onpointermove: move |e| {
                if y_geste.peek().is_some() {
                    y_bewegen(e.client_coordinates().y);
                    return;
                }
                let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                let laeuft = *geste_signal.peek();
                if let Some(mut g) = laeuft {
                    if !g.bewegt && (p.x - g.ab).abs() > crate::zeiger::ZIEH_SCHWELLE {
                        g.bewegt = true;
                        geste_signal.set(Some(g));
                    }
                    if g.bewegt {
                        vorschau.set(ausschnitt(g, p.x));
                    }
                }
                let zieht = laeuft.is_some_and(|g| !g.bewegt && !g.zoomt);
                zeiger_signal.set(Some(Zeiger { px: p.x, zieht, auf_achse: auf_achse(p.y) }));
            },
            onpointerup: {
                let mut loslassen = loslassen.clone();
                move |e: Event<PointerData>| {
                    if y_geste.peek().is_some() {
                        y_loslassen();
                        return;
                    }
                    let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                    loslassen(Some(p.x));
                    zeiger_signal.set(Some(Zeiger { px: p.x, zieht: false, auf_achse: auf_achse(p.y) }));
                }
            },
            onpointerleave: {
                let mut loslassen = loslassen.clone();
                move |_| {
                    y_loslassen();
                    loslassen(None);
                    zeiger_signal.set(None);
                }
            },
            ondoubleclick: {
                let uebernehmen = uebernehmen.clone();
                move |e: Event<MouseData>| {
                    let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                    if auf_achse(p.y) {
                        uebernehmen(None);
                    }
                }
            },
            onwheel: {
                let uebernehmen = uebernehmen.clone();
                move |e: Event<WheelData>| {
                    let p = crate::zeiger::schirmpunkt(e.data().as_ref());
                    if !(auf_achse(p.y) || e.modifiers().ctrl()) {
                        return;
                    }
                    e.prevent_default();
                    let Some((lx, rechts)) = lx0 else { return; };
                    let px = p.x.clamp(szene::LINKS, rechts);
                    let faktor = crate::zeiger::radfaktor(crate::zeiger::radschritte(e.delta()));
                    if let Some(b) = begrenze(lx.mass, szene::gezoomt(lx, rechts, px, faktor)) {
                        uebernehmen(Some(b));
                    }
                }
            },
            for (i, (g, bild)) in bilder.into_iter().enumerate() {
                div { key: "{g}", class: "streifen",
                    if let Some(t) = naeherung(&g) {
                        span { class: "streifen-naeherung", title: "{t}", {t!("≈ Näherung", "≈ approximation")} }
                    }
                    if let Some(b) = bild.as_ref() {
                        {
                            let ly = b.lage.ly;
                            let schluessel = y_schluessel(&ueber_name, &g, linear);
                            let hoehe_achse = b.rahmen.unten();
                            let (k1, k2, k3) = (schluessel.clone(), schluessel.clone(), schluessel.clone());
                            rsx! {
                                div {
                                    class: "y-achse",
                                    style: "height: {hoehe_achse}px; width: {szene::LINKS}px;",
                                    title: t!("Ziehen zoomt die y-Achse, Umschalt+Ziehen verschiebt, Rad zoomt, Doppelklick stellt zurück", "Drag zooms the y axis, Shift+drag pans, wheel zooms, double-click resets"),
                                    onpointerdown: move |e| {
                                        e.stop_propagation();
                                        e.prevent_default();
                                        let zeile = crate::zeiger::schirmpunkt(e.data().as_ref()).y;
                                        y_geste.set(Some(YGeste {
                                            schluessel: k1.clone(),
                                            ly,
                                            zeile,
                                            ab: None,
                                            schiebt: e.modifiers().shift(),
                                        }));
                                    },
                                    onpointermove: move |e| {
                                        e.stop_propagation();
                                        y_bewegen(e.client_coordinates().y);
                                    },
                                    onpointerup: move |e| {
                                        e.stop_propagation();
                                        y_loslassen();
                                    },
                                    ondoubleclick: move |e| {
                                        e.stop_propagation();
                                        let mut liste = y_sicht.peek().clone();
                                        liste.retain(|(h, _)| *h != k2);
                                        y_sicht.set(liste);
                                    },
                                    onwheel: move |e: Event<WheelData>| {
                                        e.stop_propagation();
                                        e.prevent_default();
                                        let zeile = crate::zeiger::schirmpunkt(e.data().as_ref()).y;
                                        let f = crate::zeiger::radfaktor(crate::zeiger::radschritte(e.delta()));
                                        let roh = szene::y_gezoomt(ly, zeile, f);
                                        if Achse::fest(ly.mass, roh.0, roh.1, 0.0, 1.0).is_some() {
                                            let mut liste = y_sicht.peek().clone();
                                            liste.retain(|(h, _)| *h != k3);
                                            liste.push((k3.clone(), roh));
                                            y_sicht.set(liste);
                                        }
                                    },
                                }
                            }
                        }
                    }
                    if let Some(b) = bild {
                        StreifenSvg { nr: i, bild: b, x: x_zeiger, einheit_x: einheit_x.clone(), einheit_y: v.verzeichnis.groesse(&g).map_or(String::new(), |i| i.einheit.clone()), zieht: zeiger.is_some_and(|z| z.zieht) }
                    } else {
                        p { class: "leise",
                            {t!(format!("{g}: Werte nicht positiv, kein logarithmisches Bild (lineare Achsen wählen oder als JSON exportieren)."), format!("{g}: values not positive, no logarithmic picture (choose linear axes or export as JSON)."))}
                        }
                    }
                    if i == 0 && weitere > 0 {
                        p { class: "leise", {t!(format!("{weitere} weitere gesuchte Größen ohne Streifen (stehen im JSON-Export)."), format!("{weitere} more sought quantities without a strip (included in the JSON export)."))} }
                    }
                }
            }
        }
        for n in v.nicht_bewertet.iter() {
            p { key: "{n.nachweis}", class: "leise",
                {t!(format!("{} ist im Verlauf nicht bewertet: Auf seinem Weg stehen Blöcke ohne Formel.", n.nachweis), format!("{} is not assessed in the curve: blocks without a formula lie on its path.", n.nachweis))}
            }
        }
        p { class: "spanne-zeile leise",
            {t!("Klick setzt den Wert · Ziehen verschiebt · Ziehen an der x- oder y-Achse oder Rad dort (Strg+Rad im Bild) zoomt (y: Umschalt+Ziehen verschiebt) · Doppelklick auf die Achse stellt zurück", "Click sets the value · drag pans · drag on the x or y axis or wheel there (Ctrl+wheel in the plot) zooms (y: Shift+drag pans) · double-click on the axis resets")}
            if (z.rechnung.rechnet)() {
                span { {t!(" · rechnet …", " · computing …")} }
            }
            if gewaehlt.is_some() || !y_gewaehlt.is_empty() {
                " "
                button {
                    r#type: "button",
                    class: "klein",
                    title: t!("Den Verlauf wieder über die Vorgabe des Kerns zeigen (wie Doppelklick auf die x-Achse)", "Show the curve over the core's default span again (like double-clicking the x axis)"),
                    onclick: {
                        let uebernehmen = uebernehmen.clone();
                        move |_| {
                            y_sicht.set(Vec::new());
                            if gewaehlt.is_some() {
                                uebernehmen(None);
                            }
                        }
                    },
                    {t!("↺ Vorgabe", "↺ Default")}
                }
            }
            " "
            super::export::JsonKnopf {
                name: json_name,
                daten: move |()| super::export::verlauf_json(&json_daten.0, json_daten.1.as_ref()),
            }
        }
    }
}

/// Schlüssel des y-Ausschnitts eines Streifens: gilt nur für diesen Verlauf und dieses Maß.
fn y_schluessel(ueber: &GroesseName, g: &GroesseName, linear: bool) -> String {
    format!("{ueber}/{g}/{linear}")
}

/// So viele Pixel Ziehen an der x-Achse zoomen um den Faktor e (nach rechts hinein).
const ZOOM_PIXEL: f64 = 120.0;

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
            for (i, h) in b.leer.iter().enumerate() {
                text { key: "l{i}", class: "leer-grund", x: h.x, y: h.y, text_anchor: "middle",
                    title { "{h.titel}" }
                    for (j, z) in h.zeilen.iter().enumerate() {
                        tspan { key: "{j}", x: h.x, dy: if j == 0 { 0.0 } else { 14.0 }, "{z}" }
                    }
                }
            }
            for (i, m) in b.marken.iter().enumerate() {
                g { key: "m{i}", class: m.art.klasse(),
                    title { "{m.titel}" }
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
                for (j, a) in b.aeste.iter().enumerate() {
                    for (i, p) in a.stuecke.iter().enumerate() {
                        polyline { key: "a{j}-{i}", class: if a.blass { "modell ast blass-ast" } else { "modell ast" }, points: "{p}" }
                    }
                }
                if !b.stufen.is_empty() {
                    polyline { class: "stufenlinie", points: crate::diagramm::punkte(b.stufen.iter().copied()) }
                    for (i, (sx, sy)) in b.stufen.iter().enumerate() {
                        circle { key: "p{i}", class: "stufe", cx: *sx, cy: *sy, r: 3.5 }
                    }
                }
            }
            if (links - 0.5..=rechts + 0.5).contains(&b.ort.0) {
                circle { class: "ort", cx: b.ort.0, cy: b.ort.1, r: 5 }
            }
            for (j, a) in b.aeste.iter().enumerate() {
                if (links - 0.5..=rechts + 0.5).contains(&a.ort.0) {
                    g { key: "ao{j}", class: "ast-ort",
                        title { "{a.name}" }
                        circle { cx: a.ort.0, cy: a.ort.1, r: 3.5 }
                        text { x: a.ort.0 + 6.0, y: a.ort.1 - 6.0, "{a.name}" }
                    }
                }
            }
            for (i, u) in b.umkehr.iter().enumerate() {
                g { key: "u{i}", class: "umkehr",
                    title { "{u.titel}" }
                    circle { cx: u.px.0, cy: u.px.1, r: 4 }
                    text {
                        x: if u.oben { u.px.0 + 8.0 } else { u.px.0 - 8.0 },
                        y: oben + 14.0,
                        text_anchor: if u.oben { "start" } else { "end" },
                        "{u.text}"
                    }
                }
            }
            if let Some((x, (px, py, y))) = kreuz {
                line { class: "kreuz", x1: px, x2: px, y1: oben, y2: unten }
                circle { class: if zieht { "zug" } else { "kreuz" }, cx: px, cy: py, r: 5 }
                {
                    let mut text = format!(
                        "{} → {}",
                        crate::format::mit_einheit(x, &einheit_x, 4),
                        crate::format::mit_einheit(y, &einheit_y, 4)
                    );
                    // Die anderen Lösungen an derselben Stelle (nur, wo ihr Ast reicht).
                    if !b.lage.aeste.is_empty() {
                        text.push_str(t!(" (Lösung 1)", " (solution 1)"));
                        for (n, w) in &b.lage.aeste {
                            if let Some(y2) = crate::diagramm::auf_kurve(w, x, b.lage.mx, b.lage.my) {
                                text.push_str(&[" · ", n.as_str(), ": ", &crate::format::mit_einheit(y2, &einheit_y, 4)].concat());
                            }
                        }
                    }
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
