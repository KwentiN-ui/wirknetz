//! Die Symbol-Werkstatt: das Vektorsymbol des Bausteins der offenen Ebene zeichnen. Formen
//! aufziehen (Rechteck, Ellipse, Linie, Vieleck, Text), wählen, verschieben, Größe an den
//! Griffen ändern, füllen, kopieren, Reihenfolge, entfernen; die Plätze der Anschlüsse
//! setzen. Jede Geste speichert den ganzen Abschnitt `symbol` (`Befehl::Symbol`, ein Schritt
//! für Rückgängig).
//!
//! Wie im Ebenenbild nimmt EINE Fläche alle Zeigerereignisse ab; was getroffen ist, rechnet
//! [`formen::ziel`]. Die Fläche hat eine feste Größe ([`formen::FLAECHE`]), so braucht die
//! Umrechnung in Koordinaten des Felds keine Messung. Der Zustand (Werkzeug, Wahl, Text,
//! laufender Zug) liegt im Ebenenstand des Fensters.

pub mod formen;

use dioxus::prelude::*;
use protokoll::{Befehl, Ebenenwahl, PFAD_TRENNER, Rechenstand, Symbolbild, Symbolform};

use self::formen::{Feld, RASTER, SICHT, Werkstattstand, Werkzeug, Ziel};
use super::Bildlage;
use super::zeichnung::{Geteilt, symbolform};
use crate::aendern;
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;
use crate::zeiger::schirmpunkt;

/// Laufende Geste in der Werkstatt.
#[derive(Clone, Debug, PartialEq)]
enum Geste {
    /// Eine neue Form aufziehen: Start und jetziger Punkt.
    Ziehen(Feld, Feld),
    /// Gewählte Formen verschieben: Start und jetziger Punkt.
    Schieben(Feld, Feld),
    /// Rahmen aufziehen, der Formen wählt: Start und jetziger Punkt.
    Rahmen(Feld, Feld),
    /// Platz eines Anschlusses verschieben.
    Platz(String, Feld),
    /// Griff `.1` der Form `.0` ziehen: jetziger Punkt.
    Griff(usize, usize, Feld),
}

/// Öffnet die Werkstatt oder schließt sie.
pub fn umschalten(fenster: Fensterzustand) {
    let mut ebene = fenster.ebene;
    ebene.with_mut(|e| {
        e.werkstatt = match e.werkstatt {
            Some(_) => None,
            None => Some(Werkstattstand::default()),
        };
    });
}

/// Was die Gesten der Werkstatt brauchen: das gezeigte Bild und die eigenen Signale.
#[derive(Clone)]
struct Werkstatt {
    fenster: Fensterzustand,
    /// Das Symbol im gezeigten Bild.
    gezeigt: Symbolbild,
    /// Stand des gezeigten Bilds.
    stand: Rechenstand,
    /// Wohin der Befehl geht.
    ziel: aendern::Ziel,
    /// Die Anschlüsse des Bausteins.
    anschluesse: Vec<String>,
    geste: Signal<Option<Geste>>,
    zeiger: Signal<Option<Feld>>,
}

impl Werkstatt {
    fn stand(&self) -> Option<Werkstattstand> {
        self.fenster.ebene.peek().werkstatt.clone()
    }

    fn aendere(&self, f: impl FnOnce(&mut Werkstattstand)) {
        let mut ebene = self.fenster.ebene;
        ebene.with_mut(|e| {
            if let Some(w) = e.werkstatt.as_mut() {
                f(w);
            }
        });
    }

    /// Das Symbol, auf dem die nächste Geste aufbaut.
    fn symbol(&self) -> Symbolbild {
        self.stand().map_or_else(
            || self.gezeigt.clone(),
            |w| w.basis(&self.gezeigt, &self.stand),
        )
    }

    /// Ändert das Symbol mit `f` und speichert es.
    fn mit(&self, text: &str, f: impl FnOnce(&mut Symbolbild)) -> Symbolbild {
        let mut s = self.symbol();
        f(&mut s);
        let gesendet = (s.clone(), self.stand.clone());
        self.aendere(|w| w.gesendet = Some(gesendet));
        aendern::fuehre(
            self.fenster,
            self.ziel.clone(),
            Befehl::Symbol(s.clone()),
            text.to_owned(),
        );
        s
    }

    fn melde(&self, text: &str) {
        let mut a = self.fenster.aendern;
        a.with_mut(|a| a.melde(text, true));
    }

    fn feld(e: &PointerEvent) -> (f64, f64) {
        let p = schirmpunkt(e.data().as_ref());
        formen::im_feld(p.x, p.y)
    }

    fn unten(&self, e: &PointerEvent) {
        if e.trigger_button() != Some(dioxus::html::input_data::MouseButton::Primary) {
            return;
        }
        let Some(st) = self.stand() else {
            return;
        };
        let roh = Self::feld(e);
        let p = formen::gerastert(roh);
        let m = e.modifiers();
        let mehr = m.shift() || m.ctrl() || m.meta();
        let mut geste = self.geste;
        match &st.werkzeug {
            Werkzeug::Platz(name) => {
                let name = name.clone();
                self.mit(t!("Platz gesetzt", "Place set"), |s| {
                    formen::setze_platz(s, &name, p);
                });
                self.aendere(|w| w.werkzeug = Werkzeug::Waehlen);
            }
            Werkzeug::Waehlen => match formen::ziel(&self.symbol(), st.einzeln(), roh) {
                Ziel::Griff(g) => {
                    if let Some(nr) = st.einzeln() {
                        geste.set(Some(Geste::Griff(nr, g, p)));
                    }
                }
                Ziel::Platz(name) => geste.set(Some(Geste::Platz(name, p))),
                Ziel::Form(nr) if mehr => self.aendere(|w| w.umschalten(nr)),
                Ziel::Form(nr) => {
                    if !st.gewaehlt.contains(&nr) {
                        self.aendere(|w| w.gewaehlt = vec![nr]);
                    }
                    geste.set(Some(Geste::Schieben(p, p)));
                }
                Ziel::Leer => {
                    if !mehr {
                        self.aendere(|w| w.gewaehlt.clear());
                    }
                    geste.set(Some(Geste::Rahmen(p, p)));
                }
            },
            Werkzeug::Rechteck
            | Werkzeug::Ellipse
            | Werkzeug::Linie
            | Werkzeug::Vieleck
            | Werkzeug::Text => geste.set(Some(Geste::Ziehen(p, p))),
        }
    }

    fn bewegt(&self, e: &PointerEvent) {
        let p = formen::gerastert(Self::feld(e));
        let (mut zeiger, mut geste) = (self.zeiger, self.geste);
        if *zeiger.peek() != Some(p) {
            zeiger.set(Some(p));
        }
        let laeuft = geste.peek().is_some();
        if laeuft {
            geste.with_mut(|g| match g {
                Some(
                    Geste::Ziehen(_, b)
                    | Geste::Schieben(_, b)
                    | Geste::Rahmen(_, b)
                    | Geste::Platz(_, b)
                    | Geste::Griff(_, _, b),
                ) => *b = p,
                None => {}
            });
        }
    }

    fn beende_zug(&self) {
        let Some(st) = self.stand() else {
            return;
        };
        if st.zug.is_empty() {
            return;
        }
        self.aendere(|w| w.zug.clear());
        if let Some(form) = formen::zug(&st.werkzeug, &st.zug) {
            let neu = self.mit(t!("Form gezeichnet", "Shape drawn"), |s| {
                s.formen.push(form);
            });
            let nr = neu.formen.len().saturating_sub(1);
            self.aendere(|w| w.gewaehlt = vec![nr]);
        } else if st.werkzeug == Werkzeug::Vieleck {
            self.melde(t!(
                "Ein Vieleck braucht mindestens drei Punkte.",
                "A polygon needs at least three points."
            ));
        } else {
            self.melde(t!(
                "Eine Linie braucht mindestens zwei Punkte.",
                "A line needs at least two points."
            ));
        }
    }

    fn oben(&self) {
        let mut geste = self.geste;
        let Some(g) = geste.peek().clone() else {
            return;
        };
        geste.set(None);
        let Some(st) = self.stand() else {
            return;
        };
        match g {
            Geste::Ziehen(a, b) => {
                // Linie und Vieleck Klick für Klick: ein Klick (oder ein Ziehen, während ein
                // Zug läuft) setzt einen Punkt. Eine gezogene Linie ohne Zug ist sofort fertig.
                let im_zug = !st.zug.is_empty();
                if st.werkzeug == Werkzeug::Vieleck
                    || (st.werkzeug == Werkzeug::Linie && (a == b || im_zug))
                {
                    self.aendere(|w| {
                        if w.zug.is_empty() && a != b {
                            w.zug.push(a);
                        }
                        if w.zug.last() != Some(&b) {
                            w.zug.push(b);
                        }
                    });
                    return;
                }
                if let Some(form) = formen::neue_form(&st.werkzeug, a, b, &st.text) {
                    let neu = self.mit(t!("Form gezeichnet", "Shape drawn"), |s| {
                        s.formen.push(form);
                    });
                    let nr = neu.formen.len().saturating_sub(1);
                    self.aendere(|w| w.gewaehlt = vec![nr]);
                }
            }
            Geste::Schieben(a, b) if a != b => {
                let d = (b.0 - a.0, b.1 - a.1);
                if let Some(neu) = formen::alle_verschoben(&self.symbol(), &st.gewaehlt, d) {
                    self.mit(t!("Verschoben", "Moved"), |s| *s = neu);
                }
            }
            Geste::Schieben(..) => {}
            Geste::Rahmen(a, b) => {
                if a != b {
                    let drin = formen::im_rahmen(&self.symbol(), a, b);
                    self.aendere(|w| {
                        w.gewaehlt.extend(drin);
                        w.gewaehlt.sort_unstable();
                        w.gewaehlt.dedup();
                    });
                }
            }
            Geste::Platz(name, b) => {
                let alt = self
                    .symbol()
                    .plaetze
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, o)| *o);
                if alt != Some(b) {
                    self.mit(t!("Platz verschoben", "Place moved"), |s| {
                        formen::setze_platz(s, &name, b);
                    });
                }
            }
            Geste::Griff(nr, g, b) => {
                let Some(form) = self
                    .symbol()
                    .formen
                    .get(nr)
                    .and_then(|f| formen::mit_griff(f, g, b))
                else {
                    return;
                };
                self.mit(t!("Größe geändert", "Size changed"), |s| {
                    if let Some(f) = s.formen.get_mut(nr) {
                        *f = form;
                    }
                });
            }
        }
    }

    fn gewaehlt(&self) -> Vec<usize> {
        self.stand().map(|w| w.gewaehlt).unwrap_or_default()
    }

    fn entferne(&self) {
        let nr = self.gewaehlt();
        if nr.is_empty() {
            return;
        }
        let text = if nr.len() == 1 {
            t!("Form entfernt", "Shape removed")
        } else {
            t!("Formen entfernt", "Shapes removed")
        };
        self.mit(text, |s| formen::entferne(s, &nr));
        self.aendere(|w| w.gewaehlt.clear());
    }

    fn fuelle(&self, an: bool) {
        let nr = self.gewaehlt();
        let text = if an {
            t!("Gefüllt", "Filled")
        } else {
            t!("Nicht mehr gefüllt", "No longer filled")
        };
        self.mit(text, |s| formen::fuelle(s, &nr, an));
    }

    fn kopiere(&self) {
        let nr = self.gewaehlt();
        if nr.is_empty() {
            return;
        }
        let mut probe = self.symbol();
        if formen::kopiere(&mut probe, &nr).is_none() {
            self.melde(t!(
                "Die Wahl füllt das Feld; eine Kopie läge genau auf ihr. Erst verkleinern oder verschieben.",
                "The selection fills the field; a copy would lie exactly on it. Shrink or move it first."
            ));
            return;
        }
        let mut neue = Vec::new();
        self.mit(t!("Kopiert", "Copied"), |s| {
            neue = formen::kopiere(s, &nr).unwrap_or_default();
        });
        self.aendere(|w| w.gewaehlt = neue);
    }

    fn reihe(&self, vorn: bool) {
        let nr = self.gewaehlt();
        if nr.is_empty() {
            return;
        }
        let text = if vorn {
            t!("Nach vorn", "To front")
        } else {
            t!("Nach hinten", "To back")
        };
        let mut neue = Vec::new();
        self.mit(text, |s| neue = formen::reihe(s, &nr, vorn));
        self.aendere(|w| w.gewaehlt = neue);
    }

    fn schiebe(&self, d: Feld) -> bool {
        let nr = self.gewaehlt();
        if nr.is_empty() {
            return false;
        }
        if let Some(neu) = formen::alle_verschoben(&self.symbol(), &nr, d) {
            self.mit(t!("Verschoben", "Moved"), |s| *s = neu);
        }
        true
    }

    /// Eine Taste in der Werkstatt; `true`, wenn sie hier etwas tat.
    fn taste(&self, e: &KeyboardEvent) -> bool {
        let Some(st) = self.stand() else {
            return false;
        };
        let m = e.modifiers();
        let strg = m.ctrl() || m.meta();
        let zeichen = match e.key() {
            Key::Character(c) => c.to_lowercase(),
            _ => String::new(),
        };
        match e.key() {
            Key::Escape if !st.zug.is_empty() => self.aendere(|w| w.zug.clear()),
            Key::Escape => umschalten(self.fenster),
            Key::Enter if !st.zug.is_empty() => self.beende_zug(),
            Key::Delete | Key::Backspace if !st.gewaehlt.is_empty() => self.entferne(),
            Key::ArrowLeft => return self.schiebe((-RASTER, 0)),
            Key::ArrowRight => return self.schiebe((RASTER, 0)),
            Key::ArrowUp => return self.schiebe((0, -RASTER)),
            Key::ArrowDown => return self.schiebe((0, RASTER)),
            _ if strg && zeichen == "a" => {
                let n = self.symbol().formen.len();
                self.aendere(|w| w.gewaehlt = (0..n).collect());
            }
            _ if strg && zeichen == "d" => self.kopiere(),
            _ => return false,
        }
        true
    }
}

/// Die Werkstatt über dem Bild, wenn sie offen ist und die Ebene ein Baustein.
#[component]
pub fn SymbolWerkstatt(lage: Geteilt<Bildlage>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let geste = use_signal(|| None::<Geste>);
    let zeiger = use_signal(|| None::<Feld>);
    let mut flaeche = use_signal(|| None::<std::rc::Rc<MountedData>>);
    // Inhalt eines neuen Texts: das gemeinsame Feld hält ihn, der Werkstattstand merkt ihn.
    let text = use_signal(|| {
        fenster
            .ebene
            .peek()
            .werkstatt
            .as_ref()
            .map_or_else(|| "{name}".to_owned(), |w| w.text.clone())
    });
    let Some(st) = fenster.ebene.read().werkstatt.clone() else {
        return rsx! {};
    };
    let b = &lage.0;
    let Ebenenwahl::Baustein(baustein) = &b.kopf.ebene else {
        return rsx! {};
    };
    let baustein = baustein.to_string();
    let teilname = b
        .kopf
        .verwendungen
        .first()
        .and_then(|t| t.als_str().rsplit(PFAD_TRENNER).next().map(str::to_owned))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| baustein.to_lowercase());
    let w = Werkstatt {
        fenster,
        gezeigt: b.kopf.symbol.clone().unwrap_or_default(),
        stand: b.rechenstand.clone(),
        ziel: super::aktion::ziel(b),
        anschluesse: b.kopf.anschluesse.clone(),
        geste,
        zeiger,
    };
    let symbol = w.symbol();
    let (name, bs) = (teilname.as_str(), baustein.as_str());

    // Vorschau der laufenden Geste.
    let vorschau: Option<Element> = match geste() {
        Some(Geste::Ziehen(a, z)) => {
            formen::neue_form(&st.werkzeug, a, z, &st.text).map(|f| symbolform(&f, name, bs, None))
        }
        Some(Geste::Schieben(a, z)) => {
            formen::alle_verschoben(&symbol, &st.gewaehlt, (z.0 - a.0, z.1 - a.1)).map(|s| {
                rsx! {
                    for f in st.gewaehlt.iter().filter_map(|n| s.formen.get(*n)) {
                        {symbolform(f, name, bs, None)}
                    }
                }
            })
        }
        Some(Geste::Rahmen(a, z)) => Some(rsx! {
            rect { class: "symbol-rahmenwahl", x: a.0.min(z.0), y: a.1.min(z.1), width: (a.0 - z.0).abs(), height: (a.1 - z.1).abs() }
        }),
        Some(Geste::Platz(_, z)) => Some(rsx! {
            rect { class: "symbol-platz vorschau", x: z.0 - 5, y: z.1 - 5, width: 10, height: 10 }
        }),
        Some(Geste::Griff(nr, g, z)) => symbol
            .formen
            .get(nr)
            .and_then(|f| formen::mit_griff(f, g, z))
            .map(|f| symbolform(&f, name, bs, None)),
        None => None,
    };
    // Der laufende Zug mit dem Punkt unter dem Zeiger.
    let zug = (!st.zug.is_empty()).then(|| {
        let mut punkte = st.zug.clone();
        if let Some(z) = zeiger().filter(|z| punkte.last() != Some(z)) {
            punkte.push(z);
        }
        let text = punkte
            .iter()
            .map(|(x, y)| format!("{x},{y}"))
            .collect::<Vec<_>>()
            .join(" ");
        let zu = st.werkzeug == Werkzeug::Vieleck;
        rsx! {
            if zu {
                polygon { class: "symbol-form zug", points: "{text}" }
            } else {
                polyline { class: "symbol-form linie zug", points: "{text}" }
            }
            for (x, y) in st.zug.iter().copied() {
                circle { class: "zug-punkt", cx: x, cy: y, r: 2.5 }
            }
        }
    });
    // Griffe der einzeln gewählten Form, beim Wählen.
    let griffe: Vec<Feld> =
        if st.werkzeug == Werkzeug::Waehlen && !matches!(geste(), Some(Geste::Griff(..))) {
            st.einzeln()
                .and_then(|n| symbol.formen.get(n))
                .map(formen::griffe)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
    let gewaehlte: Vec<&Symbolform> = st
        .gewaehlt
        .iter()
        .filter_map(|n| symbol.formen.get(*n))
        .collect();
    let fuellbar: Vec<&&Symbolform> = gewaehlte.iter().filter(|f| formen::fuellbar(f)).collect();
    let voll = !fuellbar.is_empty() && fuellbar.iter().all(|f| formen::ist_gefuellt(f));
    let hat_fuellbare = !fuellbar.is_empty();
    let anzahl = gewaehlte.len();
    let gesetzt: Vec<String> = symbol.plaetze.iter().map(|(n, _)| n.clone()).collect();
    let werkzeuge = [
        (Werkzeug::Waehlen, t!("Wählen", "Select")),
        (Werkzeug::Rechteck, t!("Rechteck", "Rectangle")),
        (Werkzeug::Ellipse, "Ellipse"),
        (Werkzeug::Linie, t!("Linie", "Line")),
        (Werkzeug::Vieleck, t!("Vieleck", "Polygon")),
        (Werkzeug::Text, "Text"),
    ];
    let leer = symbol.formen.is_empty();
    let sicht = format!("{} {} {} {}", -SICHT, -SICHT, 2.0 * SICHT, 2.0 * SICHT);
    let (w1, w2, w3, w4, w5) = (w.clone(), w.clone(), w.clone(), w.clone(), w.clone());
    let (w6, w7, w8, w9, w10) = (w.clone(), w.clone(), w.clone(), w.clone(), w.clone());
    let w11 = w.clone();
    let start = w.anschluesse.clone();
    rsx! {
        div { class: "symbol-werkstatt", tabindex: "-1",
            onmounted: move |e| async move {
                let _ = e.data().set_focus(true).await;
            },
            onkeydown: move |e| {
                if w1.taste(&e) {
                    e.prevent_default();
                    e.stop_propagation();
                }
            },
            div { class: "symbol-kopf",
                strong { {t!(format!("Symbol von {baustein}"), format!("Symbol of {baustein}"))} }
                button { r#type: "button", title: t!("schließen (Esc)", "close (Esc)"),
                    onclick: move |_| umschalten(fenster), "×"
                }
            }
            div { class: "symbol-werkzeuge",
                for (wz, text) in werkzeuge {
                    button { r#type: "button",
                        class: if st.werkzeug == wz { "aktiv" } else { "" },
                        onclick: {
                            let w = w2.clone();
                            move |_| {
                                let wz = wz.clone();
                                w.aendere(|s| { s.zug.clear(); s.werkzeug = wz; });
                            }
                        },
                        "{text}"
                    }
                }
                Eingabefeld { wert: text,
                    titel: t!("Inhalt eines neuen Texts: {name} ist der Name des Teils, {component} der des Bausteins, {x} eine Größe", "Content of a new text: {name} is the part's name, {component} the component's, {x} a quantity"),
                    oneingabe: move |v: String| w3.aendere(|s| s.text = v),
                }
            }
            div { class: "symbol-mitte",
                svg { class: "symbol-feld", view_box: "{sicht}", width: formen::FLAECHE, height: formen::FLAECHE,
                    onmounted: move |e| flaeche.set(Some(e.data())),
                    onpointerdown: move |e| {
                        if let Some(d) = flaeche.peek().clone() {
                            spawn(async move { let _ = d.set_focus(true).await; });
                        }
                        w4.unten(&e);
                    },
                    onpointermove: move |e| w5.bewegt(&e),
                    onpointerup: move |_| w6.oben(),
                    onpointerleave: move |_| {
                        let (mut g, mut z) = (geste, zeiger);
                        g.set(None);
                        z.set(None);
                    },
                    ondoubleclick: move |_| w7.beende_zug(),
                    rect { class: "symbol-rahmen", x: -100, y: -100, width: 200, height: 200 }
                    line { class: "symbol-achse", x1: -100, y1: 0, x2: 100, y2: 0 }
                    line { class: "symbol-achse", x1: 0, y1: -100, x2: 0, y2: 100 }
                    g { class: "symbol",
                        for f in symbol.formen.iter() {
                            {symbolform(f, name, bs, None)}
                        }
                    }
                    g { class: "symbol symbol-wahl",
                        for f in gewaehlte.iter() {
                            {symbolform(f, name, bs, None)}
                        }
                    }
                    for (n, (x, y)) in symbol.plaetze.iter() {
                        g { class: "symbol-platz-gruppe",
                            rect { class: "symbol-platz", x: x - 5, y: y - 5, width: 10, height: 10 }
                            text { class: "symbol-platz-name", x: *x, y: y - 8, text_anchor: "middle", "{n}" }
                        }
                    }
                    g { class: "symbol", {vorschau} {zug} }
                    for (x, y) in griffe {
                        rect { class: "symbol-griff", x: x - 4, y: y - 4, width: 8, height: 8 }
                    }
                }
                div { class: "symbol-seite",
                    if leer {
                        p {
                            button { r#type: "button",
                                title: t!("Rahmen, Name und die Anschlüsse links und rechts verteilt; danach frei änderbar", "Frame, name and the ports spread left and right; freely editable afterwards"),
                                onclick: move |_| {
                                    let neu = crate::bauen::teilform::startsymbol(&start);
                                    w8.mit(t!("Startsymbol gezeichnet", "Start symbol drawn"), |s| *s = neu);
                                },
                                {t!("Startsymbol zeichnen", "Draw start symbol")}
                            }
                        }
                    }
                    svg { class: "symbol-vorschau", view_box: "-100 -100 200 200", width: 120, height: 120,
                        g { class: "symbol",
                            for f in symbol.formen.iter() {
                                {symbolform(f, name, bs, None)}
                            }
                        }
                        for (x, y) in symbol.plaetze.iter().map(|(_, p)| *p) {
                            rect { class: "symbol-platz", x: x - 6, y: y - 6, width: 12, height: 12 }
                        }
                    }
                    if w.anschluesse.is_empty() {
                        p { class: "rest", {t!("Der Baustein hat noch keine Anschlüsse (Haken „Anschluss“ an einer Größe).", "The component has no ports yet (tick “Port” on a quantity).")} }
                    } else {
                        p { class: "rest", {t!("Anschlüsse: anklicken, dann ins Feld klicken.", "Ports: click one, then click into the field.")} }
                    }
                    for n in w.anschluesse.iter().cloned() {
                        p { class: "symbol-anschluss",
                            button { r#type: "button",
                                class: match (st.werkzeug == Werkzeug::Platz(n.clone()), gesetzt.contains(&n)) {
                                    (true, _) => "aktiv",
                                    (false, true) => "gesetzt",
                                    (false, false) => "",
                                },
                                onclick: {
                                    let (w, n) = (w9.clone(), n.clone());
                                    move |_| { let n = n.clone(); w.aendere(|s| s.werkzeug = Werkzeug::Platz(n)); }
                                },
                                "{n}"
                            }
                            if gesetzt.contains(&n) {
                                button { r#type: "button", class: "trennen",
                                    title: t!("Platz entfernen: das Bild verteilt ihn wieder selbst", "Remove place: the picture spreads it again by itself"),
                                    onclick: {
                                        let (w, n) = (w10.clone(), n.clone());
                                        move |_| { w.mit(t!("Platz entfernt", "Place removed"), |s| s.plaetze.retain(|(m, _)| *m != n)); }
                                    },
                                    "×"
                                }
                            }
                        }
                    }
                    if anzahl > 0 {
                        Formwahl { werkstatt: w11.clone(), anzahl, fuellbar: hat_fuellbare, voll }
                    }
                }
            }
            p { class: "rest symbol-tipp",
                {t!("Aufziehen zeichnet; Linie und Vieleck auch Klick für Klick (Doppelklick oder Eingabe beendet, Esc verwirft). Wählen und Ziehen verschiebt (Raster 10); Umschalt+Klick oder ein Rahmen wählt mehrere, Strg+A alle; die Griffe an Ecken und Punkten ändern die Größe, Pfeiltasten schieben, Strg+D kopiert, Entf entfernt. Das Feld reicht von −100 bis 100.", "Dragging draws; line and polygon also click by click (double-click or Enter finishes, Esc discards). Select and drag moves (grid 10); Shift+click or a frame selects several, Ctrl+A all; the handles at corners and points change the size, arrow keys move, Ctrl+D copies, Del removes. The field ranges from −100 to 100.")}
            }
        }
    }
}

impl PartialEq for Werkstatt {
    fn eq(&self, other: &Self) -> bool {
        self.gezeigt == other.gezeigt
            && self.stand == other.stand
            && self.ziel == other.ziel
            && self.anschluesse == other.anschluesse
    }
}

/// Knöpfe für die gewählten Formen.
#[component]
fn Formwahl(werkstatt: Werkstatt, anzahl: usize, fuellbar: bool, voll: bool) -> Element {
    let (w1, w2, w3, w4, w5) = (
        werkstatt.clone(),
        werkstatt.clone(),
        werkstatt.clone(),
        werkstatt.clone(),
        werkstatt,
    );
    rsx! {
        div { class: "symbol-form-wahl",
            if fuellbar {
                label {
                    input { r#type: "checkbox", checked: voll, onchange: move |e| w1.fuelle(e.checked()) }
                    {t!(" gefüllt", " filled")}
                }
            }
            span { class: "symbol-knoepfe",
                button { r#type: "button", onclick: move |_| w2.reihe(true), {t!("nach vorn", "to front")} }
                button { r#type: "button", onclick: move |_| w3.reihe(false), {t!("nach hinten", "to back")} }
                button { r#type: "button", title: t!("Kopieren (Strg+D)", "Copy (Ctrl+D)"), onclick: move |_| w4.kopiere(), {t!("kopieren", "copy")} }
            }
            button { r#type: "button", class: "entfernen", onclick: move |_| w5.entferne(),
                if anzahl > 1 { {t!(format!("{anzahl} Formen entfernen"), format!("Remove {anzahl} shapes"))} } else { {t!("Form entfernen", "Remove shape")} }
            }
            if anzahl > 1 {
                p { class: "rest", {t!(format!("{anzahl} Formen gewählt; Griffe nur bei einer."), format!("{anzahl} shapes selected; handles only with one."))} }
            }
        }
    }
}
