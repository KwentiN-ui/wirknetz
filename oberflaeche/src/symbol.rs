//! Symbole von Bausteinen (Abschnitt `symbol`): zeichnen im Bild der Ebene und im
//! Zeichenfeld des Bausteins.
//!
//! Das Feld reicht von −100 bis 100 in beiden Richtungen, y nach unten. Gezeichnet wird in
//! Feldkoordinaten; wer einbettet, setzt die Verschiebung und den Maßstab.

use leptos::prelude::*;
use protokoll::{Symbolbild, Symbolform, Symboltextstueck};

/// Werte der Größen eines Teils in einer Frage, als Text nach ihrem Namen im Baustein: In
/// Texten des Symbols steht dann `{x}` als Wert statt als Formelzeichen.
pub(crate) type Symbolwerte = std::collections::HashMap<String, String>;

/// Der Text einer Form mit eingesetzten Platzhaltern.
pub(crate) fn text_von(
    stuecke: &[Symboltextstueck],
    name: &str,
    baustein: &str,
    werte: Option<&Symbolwerte>,
) -> String {
    stuecke
        .iter()
        .map(|s| match s {
            Symboltextstueck::Fest(t) => t.as_str(),
            Symboltextstueck::Name => name,
            Symboltextstueck::Baustein => baustein,
            Symboltextstueck::Groesse(g) => werte
                .and_then(|w| w.get(g))
                .map_or(g.as_str(), String::as_str),
        })
        .collect()
}

/// Ob ein Text des Symbols den Namen des Teils zeigt.
pub(crate) fn zeigt_namen(symbol: &Symbolbild) -> bool {
    symbol.formen.iter().any(|f| match f {
        Symbolform::Text { stuecke, .. } => stuecke.contains(&Symboltextstueck::Name),
        _ => false,
    })
}

fn punkte(p: &[(i32, i32)]) -> String {
    p.iter()
        .map(|(x, y)| format!("{x},{y}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Eine Form in Feldkoordinaten; `nr` steht als `data-form` daran.
pub(crate) fn form_view(
    nr: usize,
    form: &Symbolform,
    name: &str,
    baustein: &str,
    werte: Option<&Symbolwerte>,
) -> AnyView {
    match form {
        Symbolform::Rechteck { von, bis, gefuellt } => {
            let (x, y) = (von.0.min(bis.0), von.1.min(bis.1));
            let (b, h) = ((von.0 - bis.0).abs(), (von.1 - bis.1).abs());
            view! { <rect class="symbol-form" class:gefuellt=*gefuellt data-form=nr x=x y=y width=b height=h/> }
                .into_any()
        }
        Symbolform::Ellipse {
            mitte,
            rx,
            ry,
            gefuellt,
        } => view! {
            <ellipse class="symbol-form" class:gefuellt=*gefuellt data-form=nr cx=mitte.0 cy=mitte.1 rx=*rx ry=*ry/>
        }
        .into_any(),
        Symbolform::Linie { punkte: p } => view! {
            <polyline class="symbol-form linie" data-form=nr points=punkte(p)/>
        }
        .into_any(),
        Symbolform::Vieleck { punkte: p, gefuellt } => view! {
            <polygon class="symbol-form" class:gefuellt=*gefuellt data-form=nr points=punkte(p)/>
        }
        .into_any(),
        Symbolform::Text {
            mitte,
            hoehe,
            stuecke,
            ..
        } => view! {
            <text class="symbol-text" data-form=nr x=mitte.0 y=f64::from(mitte.1) + f64::from(*hoehe) * 0.35 font-size=*hoehe text-anchor="middle">
                {text_von(stuecke, name, baustein, werte)}
            </text>
        }
        .into_any(),
    }
}

/// Alle Formen des Symbols in Zeichenreihenfolge.
pub(crate) fn formen_view(
    symbol: &Symbolbild,
    name: &str,
    baustein: &str,
    werte: Option<&Symbolwerte>,
) -> impl IntoView {
    symbol
        .formen
        .iter()
        .enumerate()
        .map(|(nr, f)| form_view(nr, f, name, baustein, werte))
        .collect_view()
}

/// Raster beim Zeichnen, in Einheiten des Felds.
const RASTER: i32 = 10;
/// Ausschnitt der Werkstatt: das Feld mit etwas Rand.
const SICHT: f64 = 115.0;

fn rastere(v: f64) -> i32 {
    let r = f64::from(RASTER);
    let v = ((v / r).round() * r).clamp(-100.0, 100.0);
    // Ganzzahlig und im Feld: der Wandel kann nicht überlaufen.
    format!("{v:.0}").parse().unwrap_or(0)
}

/// Feldpunkt unter dem Zeiger.
fn feld_unter(ev: &leptos::ev::PointerEvent) -> Option<(i32, i32)> {
    use web_sys::wasm_bindgen::JsCast as _;
    let svg = ev.current_target()?.dyn_into::<web_sys::Element>().ok()?;
    let r = svg.get_bounding_client_rect();
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return None;
    }
    let x = -SICHT + (f64::from(ev.client_x()) - r.left()) / r.width() * 2.0 * SICHT;
    let y = -SICHT + (f64::from(ev.client_y()) - r.top()) / r.height() * 2.0 * SICHT;
    Some((rastere(x), rastere(y)))
}

/// Die Form um `d` verschoben; `None`, wenn ein Punkt das Feld verließe.
fn verschoben(form: &Symbolform, (dx, dy): (i32, i32)) -> Option<Symbolform> {
    let p = |(x, y): (i32, i32)| {
        let (nx, ny) = (x + dx, y + dy);
        ((-100..=100).contains(&nx) && (-100..=100).contains(&ny)).then_some((nx, ny))
    };
    Some(match form {
        Symbolform::Rechteck { von, bis, gefuellt } => Symbolform::Rechteck {
            von: p(*von)?,
            bis: p(*bis)?,
            gefuellt: *gefuellt,
        },
        Symbolform::Ellipse {
            mitte,
            rx,
            ry,
            gefuellt,
        } => Symbolform::Ellipse {
            mitte: p(*mitte)?,
            rx: *rx,
            ry: *ry,
            gefuellt: *gefuellt,
        },
        Symbolform::Linie { punkte } => Symbolform::Linie {
            punkte: punkte.iter().map(|q| p(*q)).collect::<Option<_>>()?,
        },
        Symbolform::Vieleck { punkte, gefuellt } => Symbolform::Vieleck {
            punkte: punkte.iter().map(|q| p(*q)).collect::<Option<_>>()?,
            gefuellt: *gefuellt,
        },
        Symbolform::Text {
            mitte,
            hoehe,
            inhalt,
            stuecke,
        } => Symbolform::Text {
            mitte: p(*mitte)?,
            hoehe: *hoehe,
            inhalt: inhalt.clone(),
            stuecke: stuecke.clone(),
        },
    })
}

/// Umriss einer Form (links oben, rechts unten), für die Wahl mit dem Rahmen. Texte grob nach
/// Zeichenzahl und Höhe.
fn umriss(form: &Symbolform) -> ((i32, i32), (i32, i32)) {
    let aus_punkten = |p: &[(i32, i32)]| {
        let x0 = p.iter().map(|q| q.0).min().unwrap_or(0);
        let x1 = p.iter().map(|q| q.0).max().unwrap_or(0);
        let y0 = p.iter().map(|q| q.1).min().unwrap_or(0);
        let y1 = p.iter().map(|q| q.1).max().unwrap_or(0);
        ((x0, y0), (x1, y1))
    };
    match form {
        Symbolform::Rechteck { von, bis, .. } => aus_punkten(&[*von, *bis]),
        Symbolform::Ellipse { mitte, rx, ry, .. } => {
            ((mitte.0 - rx, mitte.1 - ry), (mitte.0 + rx, mitte.1 + ry))
        }
        Symbolform::Linie { punkte } | Symbolform::Vieleck { punkte, .. } => aus_punkten(punkte),
        Symbolform::Text {
            mitte,
            hoehe,
            inhalt,
            ..
        } => {
            let n = i32::try_from(inhalt.chars().count()).unwrap_or(i32::MAX / 8);
            let halb = (n.saturating_mul(*hoehe) * 3 / 10).max(1);
            (
                (mitte.0 - halb, mitte.1 - hoehe / 2),
                (mitte.0 + halb, mitte.1 + hoehe / 2),
            )
        }
    }
}

/// Die Formen, die ganz im Rahmen von `a` bis `b` liegen.
fn im_rahmen(symbol: &Symbolbild, a: (i32, i32), b: (i32, i32)) -> Vec<usize> {
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    symbol
        .formen
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            let ((links, oben), (rechts, unten)) = umriss(f);
            links >= x0 && rechts <= x1 && oben >= y0 && unten <= y1
        })
        .map(|(nr, _)| nr)
        .collect()
}

/// Die Formen `nr` alle um `d` verschoben; `None`, wenn eine das Feld verließe.
fn alle_verschoben(symbol: &Symbolbild, nr: &[usize], d: (i32, i32)) -> Option<Symbolbild> {
    let mut neu = symbol.clone();
    for &n in nr {
        let f = neu.formen.get_mut(n)?;
        *f = verschoben(f, d)?;
    }
    Some(neu)
}

/// Die Griffe einer Form zum Ändern ihrer Größe: die Ecken von Rechteck und Ellipse (um sie
/// herum, im Uhrzeigersinn ab oben links), die Punkte von Linie und Vieleck; Text hat keine.
fn griffe(form: &Symbolform) -> Vec<(i32, i32)> {
    match form {
        Symbolform::Rechteck { von, bis, .. } => {
            let (x0, x1) = (von.0.min(bis.0), von.0.max(bis.0));
            let (y0, y1) = (von.1.min(bis.1), von.1.max(bis.1));
            vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        }
        Symbolform::Ellipse { mitte, rx, ry, .. } => vec![
            (mitte.0 - rx, mitte.1 - ry),
            (mitte.0 + rx, mitte.1 - ry),
            (mitte.0 + rx, mitte.1 + ry),
            (mitte.0 - rx, mitte.1 + ry),
        ],
        Symbolform::Linie { punkte } | Symbolform::Vieleck { punkte, .. } => punkte.clone(),
        Symbolform::Text { .. } => Vec::new(),
    }
}

/// Die Form mit Griff `nr` auf `p`: Bei Rechteck und Ellipse bleibt die gegenüberliegende
/// Ecke stehen. `None`, wenn nichts mehr zu sehen wäre oder sich nichts ändert.
fn mit_griff(form: &Symbolform, nr: usize, p: (i32, i32)) -> Option<Symbolform> {
    let ecken = griffe(form);
    if ecken.get(nr) == Some(&p) {
        return None;
    }
    let neu = match form {
        Symbolform::Rechteck { gefuellt, .. } => {
            let gegen = *ecken.get((nr + 2) % 4)?;
            (gegen.0 != p.0 && gegen.1 != p.1).then_some(Symbolform::Rechteck {
                von: (gegen.0.min(p.0), gegen.1.min(p.1)),
                bis: (gegen.0.max(p.0), gegen.1.max(p.1)),
                gefuellt: *gefuellt,
            })?
        }
        Symbolform::Ellipse { gefuellt, .. } => {
            let gegen = *ecken.get((nr + 2) % 4)?;
            let (rx, ry) = ((gegen.0 - p.0).abs() / 2, (gegen.1 - p.1).abs() / 2);
            (rx > 0 && ry > 0).then_some(Symbolform::Ellipse {
                mitte: (i32::midpoint(gegen.0, p.0), i32::midpoint(gegen.1, p.1)),
                rx,
                ry,
                gefuellt: *gefuellt,
            })?
        }
        Symbolform::Linie { punkte } => {
            let mut punkte = punkte.clone();
            *punkte.get_mut(nr)? = p;
            Symbolform::Linie { punkte }
        }
        Symbolform::Vieleck { punkte, gefuellt } => {
            let mut punkte = punkte.clone();
            *punkte.get_mut(nr)? = p;
            Symbolform::Vieleck {
                punkte,
                gefuellt: *gefuellt,
            }
        }
        Symbolform::Text { .. } => return None,
    };
    Some(neu)
}

/// Ein Zug aus den geklickten Punkten: Linie ab zwei, Vieleck ab drei Punkten.
fn zug(werkzeug: &str, punkte: &[(i32, i32)]) -> Option<Symbolform> {
    match werkzeug {
        "linie" if punkte.len() >= 2 => Some(Symbolform::Linie {
            punkte: punkte.to_vec(),
        }),
        "vieleck" if punkte.len() >= 3 => Some(Symbolform::Vieleck {
            punkte: punkte.to_vec(),
            gefuellt: false,
        }),
        _ => None,
    }
}

/// Eine neue Form aus zwei Punkten nach dem Werkzeug; `None`, wenn sie nichts zeigte.
fn neue_form(werkzeug: &str, a: (i32, i32), b: (i32, i32), text: &str) -> Option<Symbolform> {
    match werkzeug {
        "rechteck" => (a.0 != b.0 && a.1 != b.1).then_some(Symbolform::Rechteck {
            von: a,
            bis: b,
            gefuellt: false,
        }),
        "ellipse" => {
            let (rx, ry) = ((a.0 - b.0).abs() / 2, (a.1 - b.1).abs() / 2);
            (rx > 0 && ry > 0).then_some(Symbolform::Ellipse {
                mitte: (i32::midpoint(a.0, b.0), i32::midpoint(a.1, b.1)),
                rx,
                ry,
                gefuellt: false,
            })
        }
        "linie" => (a != b).then(|| Symbolform::Linie { punkte: vec![a, b] }),
        "text" => {
            let inhalt = if text.trim().is_empty() {
                "{name}".to_owned()
            } else {
                text.to_owned()
            };
            Some(Symbolform::Text {
                mitte: b,
                hoehe: 24,
                stuecke: vorschau_stuecke(&inhalt),
                inhalt,
            })
        }
        _ => None,
    }
}

/// Stücke eines Texts für die Vorschau, bis der Server ihn gelesen hat.
fn vorschau_stuecke(inhalt: &str) -> Vec<Symboltextstueck> {
    let mut aus = Vec::new();
    let mut rest = inhalt;
    while let Some(a) = rest.find('{') {
        let Some(e) = rest.get(a..).and_then(|r| r.find('}')).map(|e| a + e) else {
            break;
        };
        if a > 0 {
            aus.push(Symboltextstueck::Fest(
                rest.get(..a).unwrap_or_default().to_owned(),
            ));
        }
        let name = rest.get(a + 1..e).unwrap_or_default();
        aus.push(match name {
            "name" => Symboltextstueck::Name,
            "component" => Symboltextstueck::Baustein,
            g => Symboltextstueck::Groesse(g.to_owned()),
        });
        rest = rest.get(e + 1..).unwrap_or_default();
    }
    if !rest.is_empty() {
        aus.push(Symboltextstueck::Fest(rest.to_owned()));
    }
    aus
}

/// Ob zwei Symbole gleich sind, ohne die Stücke der Texte (die liest erst der Server).
fn gleich(a: &Symbolbild, b: &Symbolbild) -> bool {
    let ohne = |s: &Symbolbild| {
        let mut s = s.clone();
        for f in &mut s.formen {
            if let Symbolform::Text { stuecke, .. } = f {
                stuecke.clear();
            }
        }
        s
    };
    ohne(a) == ohne(b)
}

/// Laufende Geste in der Werkstatt.
#[derive(Clone, Debug, PartialEq)]
enum Geste {
    /// Eine neue Form aufziehen: Start und jetziger Punkt.
    Ziehen((i32, i32), (i32, i32)),
    /// Gewählte Formen verschieben: Start und jetziger Punkt.
    Schieben((i32, i32), (i32, i32)),
    /// Rahmen aufziehen, der Formen wählt: Start und jetziger Punkt.
    Rahmen((i32, i32), (i32, i32)),
    /// Platz eines Anschlusses verschieben.
    Platz(String, (i32, i32)),
    /// Griff `.1` der Form `.0` ziehen (Größe ändern): jetziger Punkt.
    Griff(usize, usize, (i32, i32)),
}

/// Die Werkstatt für das Symbol des Bausteins der gezeigten Ebene: Formen aufziehen,
/// wählen, verschieben, füllen, entfernen; Anschlüsse auf ihren Platz setzen. Jede Geste
/// speichert den ganzen Abschnitt `symbol` (ein Schritt für Rückgängig).
#[component]
#[expect(clippy::too_many_lines, reason = "eine Werkstatt: Gesten, Seite, Feld")]
pub(crate) fn SymbolWerkstatt(
    /// Das Symbol, wie es gespeichert ist.
    symbol: Signal<Symbolbild>,
    /// Die Anschlüsse des Bausteins.
    anschluesse: Signal<Vec<String>>,
    /// Name des Bausteins (für `{component}`).
    baustein: Signal<String>,
    /// Ein Name für `{name}` in der Werkstatt (etwa das erste Teil des Bausteins).
    teilname: Signal<String>,
    /// Speichert ein neues Symbol.
    setze: Callback<(Symbolbild, &'static str)>,
    schliessen: Callback<()>,
) -> impl IntoView {
    let werkzeug = RwSignal::new("waehlen".to_owned());
    // Die gewählten Formen, aufsteigend. Griffe und Füllen gibt es bei genau einer.
    let gewaehlt = RwSignal::new(Vec::<usize>::new());
    let einzeln =
        move || gewaehlt.with_untracked(|g| (g.len() == 1).then(|| g.first().copied()).flatten());
    let geste = RwSignal::new(None::<Geste>);
    let text = RwSignal::new("{name}".to_owned());
    // Linie und Vieleck Klick für Klick: die bisher geklickten Punkte und der Punkt unter dem
    // Zeiger; Doppelklick oder Eingabe beendet, Esc verwirft.
    let zugpunkte = RwSignal::new(Vec::<(i32, i32)>::new());
    let zeiger = RwSignal::new(None::<(i32, i32)>);
    // Der zuletzt gesendete Stand: Schnelle Gesten (Pfeiltasten) bauen auf ihm auf, bis der
    // Server ihn zurückmeldet.
    let gesendet = StoredValue::new(None::<Symbolbild>);
    // Abgelehnt: der gesendete Stand gilt nicht.
    let bearbeiten = use_context::<crate::zeichnen::Bearbeiten>();
    if let Some(b) = bearbeiten {
        Effect::new(move |alt: Option<u64>| {
            let n = b.abgelehnt.get();
            if alt.is_some_and(|a| a != n) {
                gesendet.set_value(None);
            }
            n
        });
    }
    Effect::new(move |_| {
        let jetzt = symbol.get();
        if gesendet.with_value(|g| g.as_ref().is_some_and(|g| gleich(g, &jetzt))) {
            gesendet.set_value(None);
        }
    });
    let mit = move |f: &dyn Fn(&mut Symbolbild)| {
        let mut s = gesendet
            .get_value()
            .unwrap_or_else(|| symbol.get_untracked());
        f(&mut s);
        gesendet.set_value(Some(s.clone()));
        s
    };
    let unten = move |ev: leptos::ev::PointerEvent| {
        let Some(p) = feld_unter(&ev) else {
            return;
        };
        let w = werkzeug.get_untracked();
        if let Some(name) = w.strip_prefix("platz:") {
            let name = name.to_owned();
            let neu = mit(&|s| {
                s.plaetze.retain(|(n, _)| *n != name);
                s.plaetze.push((name.clone(), p));
            });
            setze.run((neu, t!("Platz gesetzt", "Place set")));
            werkzeug.set("waehlen".to_owned());
            return;
        }
        if w == "waehlen" {
            // Ein Platz oder eine Form unter dem Zeiger (die vorderste zuerst).
            use web_sys::wasm_bindgen::JsCast as _;
            let ziel = ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
            let griff = ziel
                .as_ref()
                .and_then(|e| e.get_attribute("data-griff"))
                .and_then(|n| n.parse::<usize>().ok());
            if let (Some(g), Some(nr)) = (griff, einzeln()) {
                geste.set(Some(Geste::Griff(nr, g, p)));
            } else if let Some(platz) = ziel.as_ref().and_then(|e| e.get_attribute("data-platz")) {
                geste.set(Some(Geste::Platz(platz, p)));
            } else if let Some(nr) = ziel
                .as_ref()
                .and_then(|e| e.get_attribute("data-form"))
                .and_then(|n| n.parse::<usize>().ok())
            {
                if ev.shift_key() || ev.ctrl_key() || ev.meta_key() {
                    // Umschalt/Strg: zur Wahl dazu oder aus ihr heraus.
                    gewaehlt.update(|g| {
                        if let Some(i) = g.iter().position(|n| *n == nr) {
                            g.remove(i);
                        } else {
                            g.push(nr);
                            g.sort_unstable();
                        }
                    });
                    return;
                }
                if !gewaehlt.with_untracked(|g| g.contains(&nr)) {
                    gewaehlt.set(vec![nr]);
                }
                geste.set(Some(Geste::Schieben(p, p)));
            } else {
                if !(ev.shift_key() || ev.ctrl_key() || ev.meta_key()) {
                    gewaehlt.set(Vec::new());
                }
                geste.set(Some(Geste::Rahmen(p, p)));
            }
            return;
        }
        geste.set(Some(Geste::Ziehen(p, p)));
    };
    let bewegt = move |ev: leptos::ev::PointerEvent| {
        let Some(p) = feld_unter(&ev) else {
            return;
        };
        if zeiger.get_untracked() != Some(p) {
            zeiger.set(Some(p));
        }
        geste.update(|g| match g {
            Some(
                Geste::Ziehen(_, b)
                | Geste::Schieben(_, b)
                | Geste::Rahmen(_, b)
                | Geste::Platz(_, b)
                | Geste::Griff(_, _, b),
            ) => *b = p,
            None => {}
        });
    };
    let beende_zug = move || {
        let punkte = zugpunkte.get_untracked();
        if punkte.is_empty() {
            return;
        }
        zugpunkte.set(Vec::new());
        let w = werkzeug.get_untracked();
        if let Some(form) = zug(&w, &punkte) {
            let neu = mit(&|s| s.formen.push(form.clone()));
            let nr = neu.formen.len().saturating_sub(1);
            setze.run((neu, t!("Form gezeichnet", "Shape drawn")));
            gewaehlt.set(vec![nr]);
        } else if let Some(b) = bearbeiten {
            b.melde(
                if w == "vieleck" {
                    t!(
                        "Ein Vieleck braucht mindestens drei Punkte.",
                        "A polygon needs at least three points."
                    )
                } else {
                    t!(
                        "Eine Linie braucht mindestens zwei Punkte.",
                        "A line needs at least two points."
                    )
                },
                true,
            );
        }
    };
    let oben = move |_ev: leptos::ev::PointerEvent| {
        let Some(g) = geste.get_untracked() else {
            return;
        };
        geste.set(None);
        match g {
            Geste::Ziehen(a, b) => {
                let w = werkzeug.get_untracked();
                // Linie und Vieleck Klick für Klick: ein Klick (oder ein Ziehen, während ein
                // Zug läuft) setzt einen Punkt. Eine gezogene Linie ohne Zug ist sofort fertig.
                let im_zug = !zugpunkte.with_untracked(Vec::is_empty);
                if w == "vieleck" || (w == "linie" && (a == b || im_zug)) {
                    zugpunkte.update(|z| {
                        if z.is_empty() && a != b {
                            z.push(a);
                        }
                        if z.last() != Some(&b) {
                            z.push(b);
                        }
                    });
                    return;
                }
                if let Some(form) = neue_form(&w, a, b, &text.get_untracked()) {
                    let neu = mit(&|s| s.formen.push(form.clone()));
                    let nr = neu.formen.len().saturating_sub(1);
                    setze.run((neu, t!("Form gezeichnet", "Shape drawn")));
                    gewaehlt.set(vec![nr]);
                }
            }
            Geste::Schieben(a, b) if a != b => {
                let d = (b.0 - a.0, b.1 - a.1);
                let nr = gewaehlt.get_untracked();
                let Some(bewegt) = symbol.with_untracked(|s| alle_verschoben(s, &nr, d)) else {
                    return;
                };
                let neu = mit(&|s| {
                    for &n in &nr {
                        if let (Some(f), Some(b)) = (s.formen.get_mut(n), bewegt.formen.get(n)) {
                            *f = b.clone();
                        }
                    }
                });
                setze.run((neu, t!("Verschoben", "Moved")));
            }
            Geste::Rahmen(a, b) => {
                if a != b {
                    let drin = symbol.with_untracked(|s| im_rahmen(s, a, b));
                    gewaehlt.update(|g| {
                        g.extend(drin);
                        g.sort_unstable();
                        g.dedup();
                    });
                }
            }
            Geste::Platz(name, b) => {
                let alt = symbol.with_untracked(|s| {
                    s.plaetze.iter().find(|(n, _)| *n == name).map(|(_, o)| *o)
                });
                if alt != Some(b) {
                    let neu = mit(&|s| {
                        if let Some(o) = s.plaetze.iter_mut().find(|(n, _)| *n == name) {
                            o.1 = b;
                        }
                    });
                    setze.run((neu, t!("Platz verschoben", "Place moved")));
                }
            }
            Geste::Griff(nr, g, b) => {
                let Some(form) = symbol
                    .with_untracked(|s| s.formen.get(nr).cloned())
                    .and_then(|f| mit_griff(&f, g, b))
                else {
                    return;
                };
                let neu = mit(&|s| {
                    if let Some(f) = s.formen.get_mut(nr) {
                        *f = form.clone();
                    }
                });
                setze.run((neu, t!("Größe geändert", "Size changed")));
            }
            Geste::Schieben(..) => {}
        }
    };
    let entferne = move || {
        let nr = gewaehlt.get_untracked();
        if nr.is_empty() {
            return;
        }
        let neu = mit(&|s| {
            // Von hinten, damit die Nummern davor gelten.
            for &n in nr.iter().rev() {
                if n < s.formen.len() {
                    s.formen.remove(n);
                }
            }
        });
        gewaehlt.set(Vec::new());
        setze.run((
            neu,
            if nr.len() == 1 {
                t!("Form entfernt", "Shape removed")
            } else {
                t!("Formen entfernt", "Shapes removed")
            },
        ));
    };
    let fuelle = move |an: bool| {
        let nr = gewaehlt.get_untracked();
        if nr.is_empty() {
            return;
        }
        let neu = mit(&|s| {
            for &n in &nr {
                if let Some(
                    Symbolform::Rechteck { gefuellt, .. }
                    | Symbolform::Ellipse { gefuellt, .. }
                    | Symbolform::Vieleck { gefuellt, .. },
                ) = s.formen.get_mut(n)
                {
                    *gefuellt = an;
                }
            }
        });
        setze.run((
            neu,
            if an {
                t!("Gefüllt", "Filled")
            } else {
                t!("Nicht mehr gefüllt", "No longer filled")
            },
        ));
    };
    // Kopie der gewählten Formen, gemeinsam um zwei Raster versetzt (in die erste Richtung, in
    // der alle im Feld bleiben); sie liegen vorn und sind danach gewählt.
    let kopiere = move || {
        let nr = gewaehlt.get_untracked();
        if nr.is_empty() {
            return;
        }
        let Some(kopie) = [
            (2, 2),
            (-2, -2),
            (2, -2),
            (-2, 2),
            (2, 0),
            (-2, 0),
            (0, 2),
            (0, -2),
        ]
        .into_iter()
        .find_map(|(x, y)| {
            symbol.with_untracked(|s| {
                nr.iter()
                    .map(|n| {
                        s.formen
                            .get(*n)
                            .and_then(|f| verschoben(f, (x * RASTER, y * RASTER)))
                    })
                    .collect::<Option<Vec<_>>>()
            })
        }) else {
            // Eine Kopie läge genau auf dem Original: das sähe niemand.
            if let Some(b) = bearbeiten {
                b.melde(
                    t!("Die Wahl füllt das Feld; eine Kopie läge genau auf ihr. Erst verkleinern oder verschieben.", "The selection fills the field; a copy would lie exactly on it. Shrink or move it first."),
                    true,
                );
            }
            return;
        };
        let neu = mit(&|s| s.formen.extend(kopie.iter().cloned()));
        let ende = neu.formen.len();
        setze.run((neu, t!("Kopiert", "Copied")));
        gewaehlt.set((ende - kopie.len()..ende).collect());
    };
    // Reihenfolge: nach vorn ans Ende, nach hinten an den Anfang der Liste.
    // Mehrere gewählte Formen behalten untereinander ihre Reihenfolge.
    let reihe = move |vorn: bool| {
        let nr = gewaehlt.get_untracked();
        if nr.is_empty() {
            return;
        }
        let neu = mit(&|s| {
            let (mut wahl, mut rest) = (Vec::new(), Vec::new());
            for (i, f) in std::mem::take(&mut s.formen).into_iter().enumerate() {
                if nr.contains(&i) {
                    wahl.push(f);
                } else {
                    rest.push(f);
                }
            }
            s.formen = if vorn {
                rest.into_iter().chain(wahl).collect()
            } else {
                wahl.into_iter().chain(rest).collect()
            };
        });
        let ende = neu.formen.len();
        let anzahl = nr.iter().filter(|n| **n < ende).count();
        setze.run((
            neu,
            if vorn {
                t!("Nach vorn", "To front")
            } else {
                t!("Nach hinten", "To back")
            },
        ));
        gewaehlt.set(if vorn {
            (ende - anzahl..ende).collect()
        } else {
            (0..anzahl).collect()
        });
    };
    // Ein erstes Symbol: Rahmen, Name, die Anschlüsse links und rechts verteilt.
    let startsymbol = move || {
        let namen = anschluesse.get_untracked();
        let n = namen.len();
        let links = n.div_ceil(2);
        let ort = |k: usize, m: usize| -> i32 {
            let m = i32::try_from(m).unwrap_or(1).max(1);
            let k = i32::try_from(k).unwrap_or(0);
            rastere(f64::from(-60 + 120 * (k + 1) / (m + 1)))
        };
        let plaetze = namen
            .into_iter()
            .enumerate()
            .map(|(i, name)| {
                if i < links {
                    (name, (-100, ort(i, links)))
                } else {
                    (name, (100, ort(i - links, n - links)))
                }
            })
            .collect();
        let neu = Symbolbild {
            formen: vec![
                Symbolform::Rechteck {
                    von: (-100, -80),
                    bis: (100, 80),
                    gefuellt: false,
                },
                Symbolform::Text {
                    mitte: (0, 0),
                    hoehe: 30,
                    inhalt: "{name}".to_owned(),
                    stuecke: vec![Symboltextstueck::Name],
                },
            ],
            plaetze,
        };
        setze.run((neu, t!("Startsymbol gezeichnet", "Start symbol drawn")));
    };
    let taste = move |ev: leptos::ev::KeyboardEvent| {
        if crate::zeichnen::in_eingabe(&ev) {
            return;
        }
        if matches!(ev.key().as_str(), "Delete" | "Backspace") {
            ev.prevent_default();
            entferne();
        }
        if ev.key() == "Escape" {
            if zugpunkte.with_untracked(Vec::is_empty) {
                schliessen.run(());
            } else {
                zugpunkte.set(Vec::new());
            }
            return;
        }
        if ev.key() == "Enter" && !zugpunkte.with_untracked(Vec::is_empty) {
            ev.prevent_default();
            beende_zug();
            return;
        }
        let schritt = match ev.key().as_str() {
            "ArrowLeft" => Some((-RASTER, 0)),
            "ArrowRight" => Some((RASTER, 0)),
            "ArrowUp" => Some((0, -RASTER)),
            "ArrowDown" => Some((0, RASTER)),
            _ => None,
        };
        let nr = gewaehlt.get_untracked();
        if let Some(d) = schritt.filter(|_| !nr.is_empty()) {
            ev.prevent_default();
            let basis = gesendet
                .get_value()
                .unwrap_or_else(|| symbol.get_untracked());
            let Some(neu) = alle_verschoben(&basis, &nr, d) else {
                return;
            };
            gesendet.set_value(Some(neu.clone()));
            setze.run((neu, t!("Verschoben", "Moved")));
        }
        if (ev.ctrl_key() || ev.meta_key()) && ev.key() == "a" {
            ev.prevent_default();
            gewaehlt.set((0..symbol.with_untracked(|s| s.formen.len())).collect());
        }
        if (ev.ctrl_key() || ev.meta_key()) && ev.key() == "d" {
            ev.prevent_default();
            kopiere();
        }
    };
    let vorschau = move || {
        let g = geste.get()?;
        match g {
            Geste::Ziehen(a, b) => {
                let w = werkzeug.get();
                neue_form(&w, a, b, &text.get_untracked())
                    .map(|f| form_view(usize::MAX, &f, &teilname.get_untracked(), &baustein.get_untracked(), None))
            }
            Geste::Schieben(a, b) => {
                let nr = gewaehlt.get_untracked();
                symbol
                    .with(|s| alle_verschoben(s, &nr, (b.0 - a.0, b.1 - a.1)))
                    .map(|s| {
                        nr.iter()
                            .filter_map(|n| s.formen.get(*n))
                            .map(|f| form_view(usize::MAX, f, &teilname.get_untracked(), &baustein.get_untracked(), None))
                            .collect_view()
                            .into_any()
                    })
            }
            Geste::Rahmen(a, b) => {
                let ecke = (a.0.min(b.0), a.1.min(b.1));
                let groesse = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
                Some(view! { <rect class="symbol-rahmenwahl" data-rahmenwahl="" x=ecke.0 y=ecke.1 width=groesse.0 height=groesse.1/> }.into_any())
            }
            Geste::Platz(_, b) => Some(
                view! { <rect class="symbol-platz vorschau" x=b.0 - 5 y=b.1 - 5 width="10" height="10"/> }
                    .into_any(),
            ),
            Geste::Griff(nr, g, b) => symbol
                .with(|s| s.formen.get(nr).cloned())
                .and_then(|f| mit_griff(&f, g, b))
                .map(|f| form_view(usize::MAX, &f, &teilname.get_untracked(), &baustein.get_untracked(), None)),
        }
    };
    // Der laufende Zug mit dem Punkt unter dem Zeiger.
    let zug_vorschau = move || {
        let mut punkte = zugpunkte.get();
        if punkte.is_empty() {
            return None;
        }
        if let Some(z) = zeiger.get().filter(|z| punkte.last() != Some(z)) {
            punkte.push(z);
        }
        let text = punkte
            .iter()
            .map(|(x, y)| format!("{x},{y}"))
            .collect::<Vec<_>>()
            .join(" ");
        let zu = werkzeug.get() == "vieleck";
        Some(view! {
            {if zu {
                view! { <polygon class="symbol-form zug" data-zug="" points=text/> }.into_any()
            } else {
                view! { <polyline class="symbol-form linie zug" data-zug="" points=text/> }.into_any()
            }}
            {zugpunkte.get().into_iter().map(|(x, y)| view! { <circle class="zug-punkt" cx=x cy=y r="2.5"/> }).collect_view()}
        })
    };
    // Griffe der gewählten Form (nur beim Wählen).
    let griff_ansicht = move || {
        if werkzeug.get() != "waehlen" || geste.with(|g| matches!(g, Some(Geste::Griff(..)))) {
            return None;
        }
        let nr = gewaehlt.with(|g| (g.len() == 1).then(|| g.first().copied()).flatten())?;
        let punkte = symbol.with(|s| s.formen.get(nr).map(griffe))?;
        Some(
            punkte
                .into_iter()
                .enumerate()
                .map(|(i, (x, y))| {
                    view! {
                        <rect class="symbol-griff" data-griff=i x=x - 4 y=y - 4 width="8" height="8">
                            <title>{t!("Ziehen ändert die Größe", "Dragging changes the size")}</title>
                        </rect>
                    }
                })
                .collect_view(),
        )
    };
    let werkzeuge = [
        ("waehlen", t!("Wählen", "Select")),
        ("rechteck", t!("Rechteck", "Rectangle")),
        ("ellipse", "Ellipse"),
        ("linie", t!("Linie", "Line")),
        ("vieleck", t!("Vieleck", "Polygon")),
        ("text", "Text"),
    ];
    view! {
        <div class="symbol-werkstatt" data-symbol-werkstatt tabindex="0" on:keydown=taste on:pointerdown=|ev| ev.stop_propagation() on:dblclick=|ev| ev.stop_propagation()>
            <div class="symbol-kopf">
                <strong>{t!("Symbol von ", "Symbol of ")}{move || baustein.get()}</strong>
                <button type="button" title=t!("schließen (Esc)", "close (Esc)") data-symbol="schliessen" on:click=move |_| schliessen.run(())>"×"</button>
            </div>
            <div class="symbol-werkzeuge">
                {werkzeuge.into_iter().map(|(w, t)| view! {
                    <button type="button" data-symbol-werkzeug=w class:aktiv=move || werkzeug.get() == w on:click=move |_| { zugpunkte.set(Vec::new()); werkzeug.set(w.to_owned()); }>{t}</button>
                }).collect_view()}
                <input type="text" data-symbol-text title=t!("Inhalt eines neuen Texts: {name} ist der Name des Teils, {component} der des Bausteins, {x} eine Größe", "Content of a new text: {name} is the part's name, {component} the component's, {x} a quantity") prop:value=move || text.get() on:input=move |ev| text.set(event_target_value(&ev))/>
            </div>
            <div class="symbol-mitte">
                <svg class="symbol-feld" viewBox=format!("{} {} {} {}", -SICHT, -SICHT, 2.0 * SICHT, 2.0 * SICHT)
                    on:pointerdown=unten on:pointermove=bewegt on:pointerup=oben on:pointerleave=move |_| { geste.set(None); zeiger.set(None); }
                    on:dblclick=move |_| beende_zug()>
                    <rect class="symbol-rahmen" x="-100" y="-100" width="200" height="200"/>
                    <line class="symbol-achse" x1="-100" y1="0" x2="100" y2="0"/>
                    <line class="symbol-achse" x1="0" y1="-100" x2="0" y2="100"/>
                    <g class="symbol">
                        {move || symbol.with(|s| formen_view(s, &teilname.get_untracked(), &baustein.get_untracked(), None).into_any())}
                    </g>
                    {move || {
                        let nr = gewaehlt.get();
                        symbol.with(|s| nr.iter().filter_map(|n| s.formen.get(*n).cloned()).collect::<Vec<_>>())
                            .into_iter()
                            .map(|f| view! {
                                <g class="symbol symbol-wahl">{form_view(usize::MAX, &f, &teilname.get_untracked(), &baustein.get_untracked(), None)}</g>
                            })
                            .collect_view()
                    }}
                    {move || symbol.with(|s| s.plaetze.iter().map(|(n, (x, y))| view! {
                        <g class="symbol-platz-gruppe">
                            <rect class="symbol-platz" data-platz=n.clone() x=x - 5 y=y - 5 width="10" height="10"/>
                            <text class="symbol-platz-name" x=*x y=y - 8 text-anchor="middle">{n.clone()}</text>
                        </g>
                    }).collect_view())}
                    <g class="symbol">{vorschau}{zug_vorschau}</g>
                    {griff_ansicht}
                </svg>
                <div class="symbol-seite">
                    {move || symbol.with(|s| s.formen.is_empty()).then(|| view! {
                        <p><button type="button" data-symbol="start" title=t!("Rahmen, Name und die Anschlüsse links und rechts verteilt; danach frei änderbar", "Frame, name and the ports spread left and right; freely editable afterwards") on:click=move |_| startsymbol()>{t!("Startsymbol zeichnen", "Draw start symbol")}</button></p>
                    })}
                    <svg class="symbol-vorschau" viewBox="-100 -100 200 200" width="120" height="120" data-symbol-vorschau>
                        <g class="symbol">{move || symbol.with(|s| formen_view(s, &teilname.get(), &baustein.get(), None).into_any())}</g>
                        {move || symbol.with(|s| s.plaetze.iter().map(|(_, (x, y))| view! {
                            <rect class="symbol-platz" x=x - 6 y=y - 6 width="12" height="12"/>
                        }).collect_view())}
                    </svg>
                    <p class="rest">{t!("Anschlüsse: anklicken, dann ins Feld klicken.", "Ports: click one, then click into the field.")}</p>
                    {move || {
                        let gesetzt: Vec<String> = symbol.with(|s| s.plaetze.iter().map(|(n, _)| n.clone()).collect());
                        anschluesse.get().into_iter().map(|n| {
                            let hat = gesetzt.contains(&n);
                            let w = format!("platz:{n}");
                            let w2 = w.clone();
                            let n2 = n.clone();
                            view! {
                                <p class="symbol-anschluss">
                                    <button type="button" data-symbol-anschluss=n.clone() class:aktiv=move || werkzeug.get() == w class:gesetzt=hat on:click=move |_| werkzeug.set(w2.clone())>{n.clone()}</button>
                                    {hat.then(|| view! {
                                        <button type="button" class="trennen" title=t!("Platz entfernen: das Bild verteilt ihn wieder selbst", "Remove place: the picture spreads it again by itself") data-platz-weg=n2.clone() on:click=move |_| {
                                            let neu = mit(&|s| s.plaetze.retain(|(m, _)| *m != n2));
                                            setze.run((neu, t!("Platz entfernt", "Place removed")));
                                        }>"×"</button>
                                    })}
                                </p>
                            }
                        }).collect_view()
                    }}
                    {move || anschluesse.with(Vec::is_empty).then(|| view! {
                        <p class="rest">{t!("Der Baustein hat noch keine Anschlüsse (Haken „Anschluss“ an einer Größe).", "The component has no ports yet (tick “Port” on a quantity).")}</p>
                    })}
                    {move || {
                        let nr = gewaehlt.get();
                        if nr.is_empty() {
                            return None;
                        }
                        let fuellbar = symbol.with(|s| nr.iter().any(|n| matches!(s.formen.get(*n), Some(Symbolform::Rechteck { .. } | Symbolform::Ellipse { .. } | Symbolform::Vieleck { .. }))));
                        let voll = symbol.with(|s| nr.iter().filter_map(|n| s.formen.get(*n)).filter(|f| matches!(f, Symbolform::Rechteck { .. } | Symbolform::Ellipse { .. } | Symbolform::Vieleck { .. })).all(|f| matches!(f, Symbolform::Rechteck { gefuellt: true, .. } | Symbolform::Ellipse { gefuellt: true, .. } | Symbolform::Vieleck { gefuellt: true, .. })));
                        let mehrere = nr.len() > 1;
                        let anzahl = nr.len();
                        Some(view! {
                            <div class="symbol-form-wahl">
                                {fuellbar.then(|| view! {
                                    <label><input type="checkbox" data-symbol="gefuellt" prop:checked=voll on:change=move |ev| fuelle(event_target_checked(&ev))/>{t!(" gefüllt", " filled")}</label>
                                })}
                                <span class="symbol-knoepfe">
                                    <button type="button" data-symbol="vorn" title=t!("nach vorn", "to front") on:click=move |_| reihe(true)>{t!("nach vorn", "to front")}</button>
                                    <button type="button" data-symbol="hinten" title=t!("nach hinten", "to back") on:click=move |_| reihe(false)>{t!("nach hinten", "to back")}</button>
                                    <button type="button" data-symbol=t!("kopieren", "copy") title=t!("Kopieren (Strg+D)", "Copy (Ctrl+D)") on:click=move |_| kopiere()>{t!("kopieren", "copy")}</button>
                                </span>
                                <button type="button" class="entfernen" data-symbol="entfernen" on:click=move |_| entferne()>
                                    {if mehrere { t!(format!("{anzahl} Formen entfernen"), format!("Remove {anzahl} shapes")) } else { t!("Form entfernen", "Remove shape").to_owned() }}
                                </button>
                                {mehrere.then(|| view! { <p class="rest" data-symbol-wahl-anzahl=anzahl>{t!(format!("{anzahl} Formen gewählt; Griffe nur bei einer."), format!("{anzahl} shapes selected; handles only with one."))}</p> })}
                            </div>
                        })
                    }}
                </div>
            </div>
            <p class="rest symbol-tipp">{t!("Aufziehen zeichnet; Linie und Vieleck auch Klick für Klick (Doppelklick oder Eingabe beendet, Esc verwirft). Wählen und Ziehen verschiebt (Raster 10); Umschalt+Klick oder ein Rahmen wählt mehrere, Strg+A alle; die Griffe an Ecken und Punkten ändern die Größe, Pfeiltasten schieben, Strg+D kopiert, Entf entfernt. Das Feld reicht von −100 bis 100.", "Dragging draws; line and polygon also click by click (double-click or Enter finishes, Esc discards). Select and drag moves (grid 10); Shift+click or a frame selects several, Ctrl+A all; the handles at corners and points change the size, arrow keys move, Ctrl+D copies, Del removes. The field ranges from −100 to 100.")}</p>
        </div>
    }
}
