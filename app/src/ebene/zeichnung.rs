//! Zeichnen der Knoten des Ebenenbilds als SVG aus Rust: Größe, Block, Auswahl/Katalog,
//! Teil (Kasten mit Plätzen oder Symbol) und Werkzeug, wie in der Leptos-Oberfläche
//! (`OMEdit` als Vorbild). Die Bauteile bekommen nur Werte; was gewählt ist und wo der Zeiger
//! steht, rechnet das Bild. Ereignisse hängen nicht an den Formen: Treffer prüft
//! [`super::treffer`].

use std::fmt::Write as _;
use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    Art, AuswahlInfo, BlockForm, BlockInfo, Ebenenelement, GroesseInfo, Kasten, Laufrolle,
    Symbolbild, Symbolform, Symboltextstueck, Teilanschluss, WerkzeugInfo, zeichen_in,
};

use super::Bildlage;
use super::geometrie::{kurz_auf, mitte, punkt};
use crate::zeiger::Lagepunkt;

/// Höhe einer Zeile der Katalogtabelle im Bild, wie der Dienst sie setzt.
const KATALOG_ZEILE: f64 = 15.0;
/// Längste Beschriftung eines Katalogs in Zeichen.
const BESCHRIFTUNG: usize = 18;

/// Ein geteilter Wert, gleich, wenn es derselbe ist (für Eigenschaften von Bauteilen, die
/// sonst bei jedem Zeichnen tief verglichen würden).
#[derive(Debug)]
pub struct Geteilt<T>(pub Arc<T>);

impl<T> Clone for Geteilt<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> PartialEq for Geteilt<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Wie ein Knoten gerade dasteht.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "unabhängige Merkmale eines Knotens"
)]
pub struct Knotenzustand {
    /// Gewählt.
    pub gewaehlt: bool,
    /// Teil einer Mehrfachwahl (mehr als ein Element).
    pub markiert: bool,
    /// Nachbar des gewählten über eine Verbindung.
    pub nah: bool,
    /// Beim Bearbeiten: Griffe zeigen (Anfasser, Zeichen für fehlende Beschreibung).
    pub bearbeitbar: bool,
    /// Beim Bearbeiten: kein Block und kein Teil nennt die Größe.
    pub ohne_verwendung: bool,
    /// Vorläufige Verschiebung beim Ziehen.
    pub versatz: Option<(f64, f64)>,
    /// Weit herausgezoomt: nur der Umriss, ohne Schrift (spart Knoten im Bild).
    pub einfach: bool,
    /// Eine Ablehnung nennt das Element (`aendern.zeige`): hervorgehoben.
    pub hervorgehoben: bool,
}

/// Ampel eines Nachweises (Klasse am Kasten).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ampel {
    /// Erfüllt mit Abstand.
    Gut,
    /// Knapp erfüllt.
    Knapp,
    /// Verletzt.
    Verletzt,
}

impl Ampel {
    const fn klasse(self) -> &'static str {
        match self {
            Self::Gut => " ampel-gut",
            Self::Knapp => " ampel-knapp",
            Self::Verletzt => " ampel-verletzt",
        }
    }
}

/// Was eine Frage an einem Knoten zeigt (die Vorwahl Fragen füllt es).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Knotenwert {
    /// Der Wert, fertig formatiert, unter dem Kasten.
    pub text: String,
    /// Rolle in der Frage (Marke am Kasten).
    pub rolle: Option<protokoll::Rolle>,
    /// Ampel eines Nachweises.
    pub ampel: Option<Ampel>,
    /// Hinweis beim Überfahren (etwa ein Wirkungssatz).
    pub titel: Option<String>,
}

/// Werte einer Frage je Element der offenen Ebene.
pub type Knotenwerte = std::collections::HashMap<crate::auswahl::Gewaehlt, Knotenwert>;

/// Klasse eines Knotens nach Art.
fn artklasse(element: &Ebenenelement) -> &'static str {
    match element {
        Ebenenelement::Groesse(g) => match g.art {
            Art::Waehlbar => "groesse art-waehlbar",
            Art::Abzudecken => "groesse art-abzudecken",
            Art::Unsicher => "groesse art-unsicher",
            Art::Folgt => "groesse art-folgt",
        },
        Ebenenelement::Block(b) if b.form == BlockForm::Ungleichung => "block nachweis",
        Ebenenelement::Block(_) => "block",
        Ebenenelement::Auswahl(_) => "auswahl",
        Ebenenelement::Teil { .. } => "teil",
        Ebenenelement::Werkzeug(_) => "werkzeug",
    }
}

/// Ein Knoten der Lage.
#[component]
pub fn Knotenbild(
    lage: Geteilt<Bildlage>,
    nr: usize,
    zustand: Knotenzustand,
    #[props(default)] wert: Option<Knotenwert>,
) -> Element {
    let Some(knoten) = lage.0.lage.knoten.get(nr) else {
        return rsx! {};
    };
    let k = knoten.kasten;
    let mut klasse = format!("knoten {}", artklasse(&knoten.element));
    for (an, wort) in [
        (zustand.gewaehlt, " gewaehlt"),
        (zustand.markiert, " markiert"),
        (zustand.nah, " nah"),
        (zustand.hervorgehoben, " hervorgehoben"),
        (zustand.bearbeitbar, " bearbeitbar"),
        (
            zustand.ohne_verwendung && zustand.bearbeitbar,
            " ohne-verwendung",
        ),
    ] {
        if an {
            klasse.push_str(wort);
        }
    }
    if let Some(a) = wert.as_ref().and_then(|w| w.ampel) {
        klasse.push_str(a.klasse());
    }
    let transform = zustand
        .versatz
        .map(|(x, y)| format!("translate({x:.1} {y:.1})"));
    if zustand.einfach {
        return rsx! {
            g { class: klasse, transform,
                rect { class: "umriss", x: k.x, y: k.y, width: k.breite, height: k.hoehe, rx: 4 }
            }
        };
    }
    let form = match &knoten.element {
        Ebenenelement::Groesse(g) => groesse(g, k, zustand.bearbeitbar),
        Ebenenelement::Block(b) => block(b, k),
        Ebenenelement::Auswahl(a) => auswahl(a, k),
        Ebenenelement::Werkzeug(w) => werkzeug(w, k),
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            anschluesse,
            aussen_benutzt,
            symbol,
            nachweise,
            ..
        } => teil(&Teilbild {
            name: name.als_str(),
            baustein: baustein.als_str(),
            verwendungen: *verwendungen,
            anschluesse,
            aussen_benutzt,
            symbol: symbol.as_ref(),
            nachweise: *nachweise,
            kasten: k,
            plaetze: &knoten.plaetze,
        }),
    };
    let anfasser = (zustand.bearbeitbar
        && matches!(
            knoten.element,
            Ebenenelement::Groesse(_) | Ebenenelement::Block(_)
        ))
    .then(|| {
        rsx! {
            circle { class: "anfasser", cx: k.x + k.breite - 3.0, cy: k.y + k.hoehe / 2.0, r: 5 }
        }
    });
    let wertbild = wert.map(|w| {
        let rolle = match &w.rolle {
            Some(protokoll::Rolle::Bekannt(_)) => Some(("rolle bekannt", "▶")),
            Some(protokoll::Rolle::Gesucht) => Some(("rolle gesucht", "?")),
            Some(protokoll::Rolle::Frei) => Some(("rolle frei", "○")),
            None => None,
        };
        rsx! {
            if let Some(t) = &w.titel {
                title { "{t}" }
            }
            if let Some((c, z)) = rolle {
                text { class: c, x: k.x - 4.0, y: k.y + 4.0, text_anchor: "end", "{z}" }
            }
            if !w.text.is_empty() {
                text { class: "knotenwert", x: k.x + k.breite / 2.0, y: k.y + k.hoehe + 12.0, text_anchor: "middle", "{w.text}" }
            }
        }
    });
    rsx! {
        g { class: klasse, transform,
            {form}
            {anfasser}
            {wertbild}
        }
    }
}

/// Eine Größe: Beschreibung vor Formelzeichen (Beschreibung groß, Zeichen klein darunter).
fn groesse(g: &GroesseInfo, k: Kasten, bearbeitbar: bool) -> Element {
    let m = mitte(&k);
    let platz = zeichen_in(k.breite - 8.0);
    let zeichen = g.lauf.zeichen(g.name.als_str());
    // Mit Formel (`quantity A [m^2] = Formel`): `A = Formel` statt eines eigenen Blocks.
    let zeichen = match &g.formel {
        Some(f) => format!("{zeichen} = {f}"),
        None => zeichen,
    };
    let rollenklasse = match g.lauf {
        Laufrolle::Keine => "",
        Laufrolle::Laufgroesse { .. } => "laufgroesse",
        Laufrolle::Verlauf { .. } => "verlauf",
    };
    let rund = if matches!(g.lauf, Laufrolle::Laufgroesse { .. }) {
        3
    } else {
        10
    };
    let rollenbild = rollenbild(&g.lauf, punkt(k.x + 12.0, m.y));
    let ohne_beschreibung = (bearbeitbar && g.beschreibung.trim().is_empty()).then(|| {
        rsx! {
            text { class: "ohne-beschreibung", x: k.x + 5.0, y: k.y + 15.0, "?" }
        }
    });
    rsx! {
        rect { class: rollenklasse, x: k.x + 4.0, y: k.y + 2.0, width: k.breite - 8.0, height: k.hoehe - 4.0, rx: rund }
        {rollenbild}
        if g.beschreibung.is_empty() {
            text { x: m.x, y: m.y + 4.0, text_anchor: "middle", {kurz_auf(&zeichen, platz)} }
        } else {
            text { x: m.x, y: m.y - 1.0, text_anchor: "middle", {kurz_auf(&g.beschreibung, platz)} }
            text { class: "zeichen", x: m.x, y: m.y + 11.0, text_anchor: "middle", {kurz_auf(&zeichen, platz)} }
        }
        if g.anschluss {
            rect { class: "anschluss-marke", x: k.x, y: m.y - 5.0, width: 9, height: 10 }
        }
        {ohne_beschreibung}
    }
}

/// Kleines Bild für Verlauf (Welle) und Laufgröße (Pfeil) links in der Größe.
fn rollenbild(rolle: &Laufrolle, p: Lagepunkt) -> Option<Element> {
    let d = match rolle {
        Laufrolle::Keine => return None,
        Laufrolle::Verlauf { .. } => format!("M{:.1},{:.1} q2,-7 4,0 t4,0", p.x - 4.0, p.y),
        Laufrolle::Laufgroesse { .. } => format!(
            "M{:.1},{:.1} h8 m-3,-3 l3,3 l-3,3 M{:.1},{:.1} v6",
            p.x - 4.0,
            p.y,
            p.x - 4.0,
            p.y - 3.0
        ),
    };
    Some(rsx! { path { class: "rollenbild", d } })
}

/// Ein Block: die Form nach seiner Wissensform füllt den Kasten bis auf den Einzug des
/// Dienstes (5 je Seite), darin der Name.
fn block(b: &BlockInfo, k: Kasten) -> Element {
    let m = mitte(&k);
    let h = k.breite / 2.0 - 5.0;
    let name = b.name.to_string();
    rsx! {
        {blockform(b.form, m, h)}
        text { x: m.x, y: m.y + 4.0, text_anchor: "middle", {kurz_auf(&name, zeichen_in(2.0 * h))} }
    }
}

/// Umriss eines Blocks nach seiner Form um die Mitte `m` mit der halben Breite `h`:
/// Fallblock mit abgeschrägten Ecken, Kennlinie mit runden Ecken und Knick, Waage,
/// Abhängigkeit (Ellipse), Stärke (doppelter Rahmen), sonst ein Rechteck.
pub(crate) fn blockform(form: BlockForm, m: Lagepunkt, h: f64) -> Element {
    let (x, y) = (m.x, m.y);
    match form {
        BlockForm::Fallblock => rsx! {
            g { class: "fall",
                polygon { points: format!(
                    "{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
                    x - h, y, x - h + 10.0, y - 14.0, x + h - 10.0, y - 14.0,
                    x + h, y, x + h - 10.0, y + 14.0, x - h + 10.0, y + 14.0
                ) }
            }
        },
        BlockForm::Kennlinie => rsx! {
            g { class: "kennlinie",
                rect { x: x - h, y: y - 14.0, width: 2.0 * h, height: 28, rx: 8 }
                polyline { class: "knick", points: format!(
                    "{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
                    x - h + 4.0, y + 8.0, x - h + 10.0, y + 4.0, x - h + 16.0, y - 8.0
                ) }
            }
        },
        BlockForm::Waage => rsx! {
            g { class: "waage heben",
                rect { x: x - h, y: y - 14.0, width: 2.0 * h, height: 28, rx: 14 }
                line { class: "teiler", x1: x - h + 6.0, y1: y - 14.0, x2: x - h + 6.0, y2: y + 14.0 }
                line { class: "teiler", x1: x + h - 6.0, y1: y - 14.0, x2: x + h - 6.0, y2: y + 14.0 }
            }
        },
        BlockForm::Abhaengigkeit => rsx! {
            g { class: "abhaengig heben", ellipse { cx: x, cy: y, rx: h + 2.0, ry: 16 } }
        },
        BlockForm::Staerke => rsx! {
            g { class: "staerke",
                rect { x: x - h, y: y - 14.0, width: 2.0 * h, height: 28 }
                rect { class: "innen", x: x - h + 4.0, y: y - 10.0, width: 2.0 * h - 8.0, height: 20 }
            }
        },
        BlockForm::Gleichung | BlockForm::Ungleichung | BlockForm::Katalog => rsx! {
            rect { x: x - h, y: y - 14.0, width: 2.0 * h, height: 28 }
        },
    }
}

/// Eine Auswahl als Fähnchen, ein Katalog als Kasten mit kleiner Tabelle.
fn auswahl(a: &AuswahlInfo, k: Kasten) -> Element {
    let m = mitte(&k);
    let name = a.name.to_string();
    let Some(tabelle) = &a.katalog else {
        return rsx! {
            g { class: "auswahl",
                polygon { points: format!(
                    "{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
                    m.x - 65.0, m.y - 14.0, m.x + 55.0, m.y - 14.0, m.x + 65.0, m.y,
                    m.x + 55.0, m.y + 14.0, m.x - 65.0, m.y + 14.0
                ) }
                text { x: m.x - 4.0, y: m.y + 4.0, text_anchor: "middle",
                    {kurz_auf(&format!("{name}: {}", t!("keine Wahl", "no pick")), BESCHRIFTUNG)}
                }
            }
        };
    };
    let zeilen = tabelle.zeilen.eintraege();
    let anzahl = |n: usize| f64::from(u32::try_from(n).unwrap_or(u32::MAX));
    let hoehe = (anzahl(zeilen.len() + 2) * KATALOG_ZEILE).max(44.0);
    let oben = m.y - 0.5 * hoehe;
    let links = m.x - 65.0;
    let breite_name = 34.0;
    let breite_spalte = (130.0 - breite_name) / anzahl(tabelle.spalten.len().max(1));
    let zeile_y = |i: usize| oben + KATALOG_ZEILE * (anzahl(i) + 1.0);
    let spalte_x = |j: usize| links + breite_name + breite_spalte * (anzahl(j) + 0.5);
    let rest = tabelle.zeilen.weggelassen();
    rsx! {
        g { class: "auswahl katalog",
            rect { x: links, y: oben, width: 130, height: hoehe, rx: 3 }
            text { class: "titel", x: m.x, y: oben + KATALOG_ZEILE - 4.0, text_anchor: "middle", {kurz_auf(&name, BESCHRIFTUNG)} }
            line { x1: links, y1: zeile_y(1), x2: links + 130.0, y2: zeile_y(1) }
            for (j, s) in tabelle.spalten.iter().enumerate() {
                text { class: "kopf", x: spalte_x(j), y: zeile_y(1) - 4.0, text_anchor: "middle", {kurz_auf(s.als_str(), BESCHRIFTUNG)} }
            }
            for (i, z) in zeilen.iter().enumerate() {
                g { class: "zeile",
                    text { x: links + 3.0, y: zeile_y(i + 2) - 4.0, "{z.name}" }
                    for (j, w) in z.werte.iter().enumerate() {
                        text { x: spalte_x(j), y: zeile_y(i + 2) - 4.0, text_anchor: "middle", {crate::format::knapp(*w)} }
                    }
                }
            }
            if rest > 0 {
                text { class: "rest", x: m.x, y: oben + hoehe - 3.0, text_anchor: "middle",
                    {t!(format!("… {rest} weitere"), format!("… {rest} more"))}
                }
            }
        }
    }
}

/// Ein Werkzeug (Skizze): sein Umriss im Kasten, darunter der Name.
fn werkzeug(w: &WerkzeugInfo, k: Kasten) -> Element {
    let rand = 10.0;
    let halb = (k.breite.min(k.hoehe - 16.0) / 2.0 - rand).max(4.0);
    let (mx, my) = (k.x + k.breite / 2.0, k.y + (k.hoehe - 16.0) / 2.0);
    let mut d = String::new();
    for zug in &w.umriss {
        for (n, p) in zug.iter().enumerate() {
            let _ = write!(
                d,
                "{}{:.1},{:.1} ",
                if n == 0 { "M" } else { "L" },
                mx + p[0] * halb,
                my + p[1] * halb
            );
        }
    }
    let zeichen = match w.art {
        protokoll::Werkzeugart::Skizze => "⬠",
    };
    rsx! {
        g { class: "werkzeug-knoten",
            rect { x: k.x, y: k.y, width: k.breite, height: k.hoehe, rx: 4 }
            path { class: "werkzeug-umriss", d }
            text { x: k.x + k.breite / 2.0, y: k.y + k.hoehe - 5.0, text_anchor: "middle",
                {format!("{zeichen} {}", kurz_auf(&w.name, zeichen_in(k.breite).saturating_sub(2)))}
            }
        }
    }
}

/// Was das Zeichnen eines Teils braucht.
struct Teilbild<'a> {
    name: &'a str,
    baustein: &'a str,
    verwendungen: usize,
    anschluesse: &'a [Teilanschluss],
    aussen_benutzt: &'a [protokoll::GroesseName],
    symbol: Option<&'a Symbolbild>,
    nachweise: usize,
    kasten: Kasten,
    plaetze: &'a [protokoll::Platzlage],
}

impl Teilbild<'_> {
    /// Ob der Platz benutzt ist: übergeben, oder ein Block hier nennt `teil.name`.
    fn benutzt(&self, a: &Teilanschluss) -> bool {
        a.aussen.is_some()
            || self.aussen_benutzt.iter().any(|g| {
                g.als_str()
                    .strip_prefix(self.name)
                    .and_then(|r| r.strip_prefix(protokoll::PFAD_TRENNER))
                    == Some(a.name.as_str())
            })
    }

    /// Mitte und Seite des Platzes `i`.
    fn platz(&self, i: usize) -> (f64, f64, bool) {
        self.plaetze.get(i).map_or_else(
            || protokoll::anschlussplatz(&self.kasten, i, self.anschluesse.len()),
            |p| (p.x, p.y, p.links),
        )
    }
}

/// Ein Teil: Kasten mit Name, Baustein und Plätzen am Rand, oder das Symbol seines
/// Bausteins mit den Namen der Plätze außen.
#[expect(
    clippy::many_single_char_names,
    reason = "Geometrie: Kasten, Mitte, Maße"
)]
fn teil(t: &Teilbild<'_>) -> Element {
    let k = t.kasten;
    let m = mitte(&k);
    let aussen = t.symbol.is_some();
    let marke = (t.nachweise > 0).then(|| match t.nachweise {
        1 => t!("1 Nachweis", "1 check").to_owned(),
        n => t!(format!("{n} Nachweise"), format!("{n} checks")),
    });
    let plaetze = t.anschluesse.iter().enumerate().map(|(i, a)| {
        let (x, y, links) = t.platz(i);
        let mut klasse = "platz".to_owned();
        if !t.benutzt(a) {
            klasse.push_str(" offen");
        }
        if !a.anschluss {
            klasse.push_str(" gestrichelt");
        }
        let platz = if aussen {
            16
        } else {
            zeichen_in((k.breite / 2.0 - 10.0).max(20.0)) * 5 / 4
        };
        let (nx, anker) = if links == aussen {
            (x - 8.0, "end")
        } else {
            (x + 8.0, "start")
        };
        let ny = if aussen { y - 5.0 } else { y + 3.5 };
        rsx! {
            g { class: klasse,
                rect { class: "platz-marke", x: x - 4.0, y: y - 4.0, width: 8, height: 8 }
                text { class: "platz-name", x: nx, y: ny, text_anchor: anker, {kurz_auf(&a.name, platz)} }
            }
        }
    });
    if let Some(symbol) = t.symbol {
        let massstab = k.breite / 200.0;
        let zeigt = zeigt_namen(symbol);
        let freie = t.anschluesse.iter().any(|a| a.symbolort.is_none());
        return rsx! {
            g { class: "teil-oeffnen mit-symbol",
                rect { class: if freie { "symbol-flaeche mit-freien" } else { "symbol-flaeche" }, x: k.x, y: k.y, width: k.breite, height: k.hoehe }
                g { class: "symbol", transform: format!("translate({:.1} {:.1}) scale({massstab:.4})", m.x, m.y),
                    {symbolformen(symbol, t.name, t.baustein)}
                }
                if !zeigt || marke.is_some() {
                    text { class: "symbol-name", x: m.x, y: k.y + k.hoehe + 12.0, text_anchor: "middle",
                        if !zeigt { {kurz_auf(t.name, zeichen_in(k.breite) + 4)} }
                        if let Some(text) = &marke {
                            tspan { class: "teil-nachweise", if zeigt { "{text}" } else { " · {text}" } }
                        }
                    }
                }
                {plaetze}
            }
        };
    }
    let (y_name, y_baustein) = if t.anschluesse.is_empty() {
        (m.y - 4.0, m.y + 12.0)
    } else {
        (k.y + 16.0, k.y + 30.0)
    };
    let abzug = if t.nachweise > 0 { 19 } else { 5 };
    let baustein = kurz_auf(
        t.baustein,
        (zeichen_in(k.breite) * 5 / 4).saturating_sub(abzug),
    );
    rsx! {
        g { class: "teil-oeffnen",
            rect { x: k.x, y: k.y, width: k.breite, height: k.hoehe, rx: 4 }
            text { x: m.x, y: y_name, text_anchor: "middle", {kurz_auf(t.name, zeichen_in(k.breite))} }
            text { class: "baustein", x: m.x, y: y_baustein, text_anchor: "middle",
                "{baustein} · {t.verwendungen}×"
                if let Some(text) = &marke {
                    tspan { class: "teil-nachweise", " · {text}" }
                }
            }
            {plaetze}
        }
    }
}

/// Ob ein Text des Symbols den Namen des Teils zeigt.
#[must_use]
pub fn zeigt_namen(symbol: &Symbolbild) -> bool {
    symbol.formen.iter().any(|f| match f {
        Symbolform::Text { stuecke, .. } => stuecke.contains(&Symboltextstueck::Name),
        _ => false,
    })
}

/// Der Text einer Form mit eingesetzten Platzhaltern (ohne Frage: Größen als Zeichen).
#[must_use]
pub fn symboltext(stuecke: &[Symboltextstueck], name: &str, baustein: &str) -> String {
    stuecke
        .iter()
        .map(|s| match s {
            Symboltextstueck::Fest(t) | Symboltextstueck::Groesse(t) => t.as_str(),
            Symboltextstueck::Name => name,
            Symboltextstueck::Baustein => baustein,
        })
        .collect()
}

fn punkte(p: &[(i32, i32)]) -> String {
    p.iter()
        .map(|(x, y)| format!("{x},{y}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Die Formen eines Symbols in Feldkoordinaten (−100..100), in Zeichenreihenfolge.
pub(crate) fn symbolformen(symbol: &Symbolbild, name: &str, baustein: &str) -> Element {
    rsx! {
        for form in symbol.formen.iter() {
            {symbolform(form, name, baustein)}
        }
    }
}

/// Eine Form des Symbols.
pub(crate) fn symbolform(form: &Symbolform, name: &str, baustein: &str) -> Element {
    match form {
        Symbolform::Rechteck { von, bis, gefuellt } => rsx! {
            rect {
                class: if *gefuellt { "symbol-form gefuellt" } else { "symbol-form" },
                x: von.0.min(bis.0), y: von.1.min(bis.1),
                width: (von.0 - bis.0).abs(), height: (von.1 - bis.1).abs(),
            }
        },
        Symbolform::Ellipse {
            mitte,
            rx,
            ry,
            gefuellt,
        } => rsx! {
            ellipse { class: if *gefuellt { "symbol-form gefuellt" } else { "symbol-form" }, cx: mitte.0, cy: mitte.1, rx: *rx, ry: *ry }
        },
        Symbolform::Linie { punkte: p } => rsx! {
            polyline { class: "symbol-form linie", points: punkte(p) }
        },
        Symbolform::Vieleck {
            punkte: p,
            gefuellt,
        } => rsx! {
            polygon { class: if *gefuellt { "symbol-form gefuellt" } else { "symbol-form" }, points: punkte(p) }
        },
        Symbolform::Text {
            mitte,
            hoehe,
            stuecke,
            ..
        } => rsx! {
            text { class: "symbol-text", x: mitte.0, y: f64::from(mitte.1) + f64::from(*hoehe) * 0.35, font_size: *hoehe, text_anchor: "middle",
                {symboltext(stuecke, name, baustein)}
            }
        },
    }
}
