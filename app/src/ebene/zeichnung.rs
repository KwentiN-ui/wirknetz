//! Zeichnen der Knoten des Ebenenbilds als SVG aus Rust: Größe, Block, Auswahl/Katalog,
//! Teil (Kasten mit Plätzen oder Symbol) und Werkzeug (`OMEdit` als Vorbild). Die Bauteile bekommen nur Werte; was gewählt ist und wo der Zeiger
//! steht, rechnet das Bild. Ereignisse hängen nicht an den Formen: Treffer prüft
//! [`super::treffer`].

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    AuswahlInfo, BlockForm, BlockInfo, Blockzeile, Ebenenelement, Elementwert, GroesseInfo, Kasten,
    Laufrolle, Symbolbild, Symbolform, Symboltextstueck, Teilanschluss, Teilnachweise,
    Verwendungswerte, WerkzeugInfo, Zustand, zeichen_in,
};
use protokoll::{GRUPPE_KOPF, GRUPPE_ZEILE};

use super::Bildlage;
use super::geometrie::{kurz_auf, mitte, punkt};
use crate::zeiger::Lagepunkt;

/// Höhe einer Zeile der Katalogtabelle im Bild, wie der Dienst sie setzt.
const KATALOG_ZEILE: f64 = 15.0;
/// Längste Beschriftung eines Katalogs in Zeichen.
const BESCHRIFTUNG: usize = 18;

/// Wie die Zeilen eines Blocks mit mehreren Zeilen gerade dastehen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Zeilenzustand {
    /// Zeilen, die die gewählte oder überfahrene Größe nennt: betont.
    pub betont: BTreeSet<usize>,
    /// Gewählte Zeilen.
    pub gewaehlt: BTreeSet<usize>,
    /// Eingeklappt: nur der Kopf mit der Zahl der Gleichungen.
    pub zu: bool,
}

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
    /// Weitere Marken der Frage (Klassen am Knoten).
    pub marken: Fragemarken,
    /// An einem Teil: die Größen darin mit Rolle in der Frage und die Werte für sein Symbol.
    pub teil: Option<Teilfrage>,
    /// Ein Verlauf über der Zeit (Frage mit Spanne): kleine Kurve statt der Zahl, ein
    /// SVG-Pfad im Feld [`KURVE_B`] × [`KURVE_H`].
    pub kurve: Option<String>,
    /// Bei einem Block mit mehreren Zeilen: je Zeile mit einem Nachweis der Frage ihre
    /// Nummer, Ampel und Wert.
    pub zeilen: Vec<(usize, Option<Ampel>, String)>,
    /// Bei einer Variantentabelle: je Spalte mit Rolle in der Frage ihre Nummer und Rolle
    /// (Marke an der Zeile der Spalte).
    pub spalten: Vec<(usize, protokoll::Rolle)>,
    /// Bei einer Auswahl im Bild der Frage: die Zeile, die die Frage wählt, und was sie an
    /// den weiteren Spalten wählt (das Bild der Ebene selbst kennt die Frage nicht).
    pub wahl: Option<(Option<protokoll::ZeilenName>, Vec<Option<String>>)>,
}

/// Breite und Höhe der kleinen Kurve am Knoten oder Platz (Pixel).
pub const KURVE_B: f64 = 44.0;
/// Höhe der kleinen Kurve.
pub const KURVE_H: f64 = 12.0;

/// Rolle einer Größe in einem Teil, wie die Frage sie nennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Innenrolle {
    /// Gesucht.
    Gesucht,
    /// Bekannt.
    Bekannt,
    /// Bekannt mit festem Wert (`fixed`).
    Konstant,
}

impl Innenrolle {
    /// Zeichen wie an einer Größe auf der Ebene.
    #[must_use]
    pub const fn zeichen(self) -> &'static str {
        match self {
            Self::Gesucht => "?",
            Self::Bekannt => "▶",
            Self::Konstant => "■",
        }
    }

    const fn klasse(self) -> &'static str {
        match self {
            Self::Gesucht => "gesucht",
            Self::Bekannt => "bekannt",
            Self::Konstant => "konstant",
        }
    }

    fn wort(self) -> &'static str {
        match self {
            Self::Gesucht => t!("gesucht", "sought"),
            Self::Bekannt => t!("bekannt", "known"),
            Self::Konstant => t!("konstant", "fixed"),
        }
    }
}

/// Eine Größe in einem Teil mit Rolle in der Frage.
#[derive(Debug, Clone, PartialEq)]
pub struct Innengroesse {
    /// Name wie auf der Ebene (`r1.R`): so wählt ein Klick sie.
    pub name: protokoll::GroesseName,
    /// Name im Teil (`R`).
    pub innen: String,
    /// Rolle.
    pub rolle: Innenrolle,
    /// Wert als Text (leer: noch keiner).
    pub wert: String,
    /// Hervorgehoben aus der Leiste oder der Antwort.
    pub betont: bool,
    /// Kleine Kurve statt des Werts (Verlauf über der Zeit), wie [`Knotenwert::kurve`].
    pub kurve: Option<String>,
}

/// Was die Frage an einem Teil zeigt: die Größen darin mit Rolle und die Werte im Symbol.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Teilfrage {
    /// Werte der Größen im Teil als Text, nach dem Namen im Baustein (`{x}` im Symbol).
    pub symbolwerte: Symbolwerte,
    /// Die Größen mit Rolle, gesuchte zuerst.
    pub rollen: Vec<Innengroesse>,
}

impl Teilfrage {
    /// Ob eine Größe im Teil diese Rolle hat.
    #[must_use]
    pub fn hat(&self, rolle: Innenrolle) -> bool {
        self.rollen.iter().any(|r| r.rolle == rolle)
    }
}

/// So viele Größen mit Rolle stehen unter einem Teil; die übrigen fasst eine Zeile zusammen.
const INNEN_ZEILEN: usize = 4;
/// Abstand der Zeilen unter einem Teil.
const INNEN_ABSTAND: f64 = 14.0;

/// Marken einer Frage am Knoten, je eine Klasse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "unabhängige Marken, je eine Klasse"
)]
pub struct Fragemarken {
    /// Eine Größe, die die Frage nicht einbezieht (`frage-nicht`).
    pub nicht: bool,
    /// Auf dem Weg zur Antwort mitgerechnet (`frage-mitgerechnet`).
    pub mitgerechnet: bool,
    /// Optimierte Größe der Frage oder vom Vorschlag verändert (`variiert`).
    pub variiert: bool,
    /// Ein Nachweis, der den Vorschlag begrenzt (`bindend`).
    pub bindend: bool,
    /// Hervorgehoben aus der Leiste oder der Antwort (`betont`; die übrigen treten zurück).
    pub betont: bool,
    /// Bekannt mit festem Wert (`fixed`, `frage-konstant`).
    pub konstant: bool,
    /// Das Ziel der Suche nach dem Besten (`goal`, `frage-ziel`).
    pub ziel: bool,
}

impl Fragemarken {
    /// Die Klassen, jede mit führendem Leerzeichen.
    #[must_use]
    pub fn klassen(self) -> String {
        [
            (self.nicht, " frage-nicht"),
            (self.mitgerechnet, " frage-mitgerechnet"),
            (self.variiert, " variiert"),
            (self.bindend, " bindend"),
            (self.betont, " betont"),
            (self.konstant, " frage-konstant"),
            (self.ziel, " frage-ziel"),
        ]
        .iter()
        .filter(|(an, _)| *an)
        .map(|(_, k)| *k)
        .collect()
    }
}

/// Werte einer Frage je Element der offenen Ebene.
pub type Knotenwerte = std::collections::HashMap<crate::auswahl::Gewaehlt, Knotenwert>;

/// Werte der Größen eines Teils als Text, nach ihrem Namen im Baustein: In Texten des
/// Symbols steht `{x}` dann als Wert statt als Formelzeichen.
pub type Symbolwerte = HashMap<String, String>;

/// Kurzstatus der Teile an einem Punkt (Bauen, oberste Ebene, ohne Frage): die Werte der
/// Kennwerte im Symbol und die Nachweise je Teil.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Kurzstatus {
    /// Wert und Einheit je Größe, mit dem Namen wie auf der Ebene (`s1.T`).
    werte: HashMap<String, (Elementwert, String)>,
    /// Nachweise je Teil (Name auf der Ebene).
    nachweise: HashMap<String, Teilnachweise>,
}

impl Kurzstatus {
    /// Aus der Antwort von `dienst` ([`protokoll::Ebenenbild::am_punkt`]).
    #[must_use]
    pub fn aus(v: &Verwendungswerte) -> Self {
        Self {
            werte: v
                .in_teilen
                .iter()
                .map(|(n, w, e)| (n.to_string(), (w.clone(), e.clone())))
                .collect(),
            nachweise: v
                .nachweise_in_teilen
                .iter()
                .map(|(n, t)| (n.to_string(), t.clone()))
                .collect(),
        }
    }

    /// Die Werte der Größen im Teil `teil` als Text, nach dem Namen im Baustein.
    #[must_use]
    pub fn symbolwerte(&self, teil: &str) -> Symbolwerte {
        self.werte
            .iter()
            .filter_map(|(voll, (w, e))| {
                let innen = voll
                    .strip_prefix(teil)?
                    .strip_prefix(protokoll::PFAD_TRENNER)?;
                Some((innen.to_owned(), werttext(w, e)?))
            })
            .collect()
    }

    /// Die Nachweise im Teil `teil` am Punkt.
    #[must_use]
    pub fn nachweise(&self, teil: &str) -> Option<&Teilnachweise> {
        self.nachweise.get(teil)
    }
}

/// Ein Wert zum Zeigen im Symbol, mit Einheit; `None`, wenn es keinen gibt.
#[must_use]
pub fn werttext(w: &Elementwert, einheit: &str) -> Option<String> {
    let zahl = |x: f64| crate::sprache::dezimal(&crate::format::mit_einheit(x, einheit, 4));
    match w {
        Elementwert::Bekannt { wert } => Some(
            protokoll::dezimalpunkt(wert)
                .trim()
                .parse::<f64>()
                .map_or_else(|_| wert.clone(), zahl),
        ),
        Elementwert::Gesucht { wert: Some(x) } | Elementwert::Zwischen { wert: x } => {
            Some(zahl(*x))
        }
        Elementwert::Nachweis {
            zustand: Some(z),
            auslastung,
        } => {
            let wort = match z {
                Zustand::Erfuellt => t!("erfüllt", "holds"),
                Zustand::Verletzt => t!("nicht erfüllt", "fails"),
            };
            Some(auslastung.map_or_else(
                || wort.to_owned(),
                |a| format!("{wort} · {}", crate::format::prozent(a)),
            ))
        }
        Elementwert::Gesucht { wert: None }
        | Elementwert::Nachweis { zustand: None, .. }
        | Elementwert::ImAusschnitt => None,
    }
}

/// Marke an einem Teil mit Nachweisen: am Punkt die größte Auslastung (`!` wenn einer
/// verletzt ist), sonst wie viele es gibt. Zweiter Wert: ob einer verletzt ist.
#[must_use]
pub fn teilmarke(nachweise: usize, am_punkt: Option<&Teilnachweise>) -> Option<(String, bool)> {
    if nachweise == 0 {
        return None;
    }
    let verletzt = am_punkt.is_some_and(|t| t.verletzt > 0);
    let zeichen = if verletzt { "!" } else { "✓" };
    let text = match am_punkt {
        Some(Teilnachweise {
            hoechste: Some(h), ..
        }) => format!("{zeichen} max. {}", crate::format::prozent(*h)),
        Some(t) if t.verletzt > 0 => t!(
            format!("! {} verletzt", t.verletzt),
            format!("! {} failing", t.verletzt)
        ),
        Some(_) => t!("✓ erfüllt", "✓ passes").to_owned(),
        None if nachweise == 1 => t!("1 Nachweis", "1 check").to_owned(),
        None => t!(
            format!("{nachweise} Nachweise"),
            format!("{nachweise} checks")
        ),
    };
    Some((text, verletzt))
}

/// Klasse eines Knotens nach seinem Element.
fn artklasse(element: &Ebenenelement) -> &'static str {
    match element {
        Ebenenelement::Groesse(_) => "groesse",
        Ebenenelement::Block(b) if b.ist_gruppe() => "block gruppe",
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
    /// Bei einem Block mit mehreren Zeilen: welche Zeilen betont und gewählt sind.
    #[props(default)]
    zeilen: Zeilenzustand,
    /// Wählt eine Größe in einem Teil (Klick auf ihre Rolle unter dem Teil).
    #[props(default)]
    wahl: Option<Callback<protokoll::GroesseName>>,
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
    if let Some(w) = wert.as_ref() {
        if let Some(a) = w.ampel {
            klasse.push_str(a.klasse());
        }
        klasse.push_str(&w.marken.klassen());
        if let Some(t) = &w.teil {
            if t.hat(Innenrolle::Gesucht) {
                klasse.push_str(" teil-gesucht");
            } else if !t.rollen.is_empty() {
                klasse.push_str(" teil-bekannt");
            } else {
                klasse.push_str(" teil-ohne-rollen");
            }
        }
    }
    if zustand.einfach {
        return rsx! {
            g { class: klasse,
                rect { class: "umriss", x: k.x, y: k.y, width: k.breite, height: k.hoehe, rx: 4 }
            }
        };
    }
    let form = match &knoten.element {
        Ebenenelement::Groesse(g) => groesse(g, k, zustand.bearbeitbar),
        Ebenenelement::Block(b) if b.ist_gruppe() => gruppe(b, k, &zeilen, wert.as_ref()),
        Ebenenelement::Block(b) => block(b, k),
        Ebenenelement::Auswahl(a) => auswahl(a, k, &zeilen, wert.as_ref()),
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
            drehung: knoten.drehung,
            am_punkt: lage.0.am_punkt.as_ref(),
            frage_werte: wert
                .as_ref()
                .and_then(|w| w.teil.as_ref())
                .map(|t| &t.symbolwerte),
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
    let innen = wert
        .as_ref()
        .and_then(|w| {
            let t = w.teil.as_ref()?;
            // Unter dem Teil stehen schon Name und Nachweise (Symbol ohne Namen, Marke) oder
            // der Wert der Nachweise.
            let belegt = match &knoten.element {
                Ebenenelement::Teil {
                    symbol: Some(s),
                    nachweise,
                    ..
                } => !zeigt_namen(s) || *nachweise > 0,
                _ => false,
            } || !w.text.is_empty();
            let y = match &knoten.element {
                // Gleich unter dem Gezeichneten des Symbols, nicht unter dem ganzen Kasten:
                // So gehören die Zeilen sichtbar zu diesem Teil.
                Ebenenelement::Teil {
                    symbol: Some(s), ..
                } if !belegt => mitte(&k).y + f64::from(symbol_unten(s)) * k.breite / 200.0 + 13.0,
                _ => k.y + k.hoehe + 12.0 + if belegt { INNEN_ABSTAND } else { 0.0 },
            };
            Some(innenrollen(t, k, y, wahl))
        })
        .flatten();
    let wertbild = wert.map(|w| {
        let rolle = match &w.rolle {
            Some(protokoll::Rolle::Bekannt(_)) if w.marken.konstant => {
                Some(("rolle konstant", "■"))
            }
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
            for (nr, r) in &w.spalten {
                {
                    let (c, z) = match r {
                        protokoll::Rolle::Bekannt(_) => ("rolle bekannt", "▶"),
                        protokoll::Rolle::Gesucht => ("rolle gesucht", "?"),
                        protokoll::Rolle::Frei => ("rolle frei", "○"),
                    };
                    rsx! {
                        text { key: "r{nr}", class: c, x: k.x - 4.0, y: k.y + protokoll::spaltenzeile_dy(*nr) - 2.0, text_anchor: "end", "{z}" }
                    }
                }
            }
            if let Some(d) = &w.kurve {
                path { class: "funkenkurve", transform: "translate({k.x + k.breite / 2.0 - KURVE_B / 2.0} {k.y + k.hoehe + 3.0})", d: "{d}" }
            } else if !w.text.is_empty() {
                text { class: "knotenwert", x: k.x + k.breite / 2.0, y: k.y + k.hoehe + 12.0, text_anchor: "middle", "{w.text}" }
            }
        }
    });
    let uhr = matches!(knoten.element, Ebenenelement::Teil { speicher: true, .. }).then(|| {
        // Rechts oben am Gezeichneten des Symbols, sonst in der Ecke des Kastens.
        let (x, y) = match &knoten.element {
            Ebenenelement::Teil {
                symbol: Some(s), ..
            } => {
                let m = mitte(&k);
                let (rx, oy) = symbol_rechts_oben(s, knoten.drehung);
                let massstab = k.breite / 200.0;
                (m.x + rx * massstab + 9.0, m.y + oy * massstab - 1.0)
            }
            _ => (k.x + k.breite - 2.0, k.y + 13.0),
        };
        rsx! {
            text { class: "uhrzeichen", x, y, text_anchor: "end",
                title { {t!("Speicher: ändert sich über die Zeit; stationär eingeschwungen", "Storage: changes over time; settled in steady state")} }
                "◷"
            }
        }
    });
    rsx! {
        g { class: klasse,
            {form}
            {uhr}
            {anfasser}
            {wertbild}
            {innen}
        }
    }
}

/// Die Größen eines Teils mit Rolle in der Frage, als Zeilen unter dem Teil ab der Grundlinie
/// `y`. Ein Klick wählt die Größe (`wahl`); Werte, die schon im Symbol stehen, fehlen hier.
fn innenrollen(
    t: &Teilfrage,
    k: Kasten,
    y: f64,
    wahl: Option<Callback<protokoll::GroesseName>>,
) -> Option<Element> {
    if t.rollen.is_empty() {
        return None;
    }
    let x = k.x + k.breite / 2.0;
    let zeilen = t
        .rollen
        .iter()
        .take(INNEN_ZEILEN)
        .enumerate()
        .map(|(i, r)| {
            let im_symbol = t.symbolwerte.contains_key(&r.innen);
            let text = if r.wert.is_empty() || im_symbol || r.kurve.is_some() {
                format!("{} {}", r.rolle.zeichen(), r.innen)
            } else {
                format!("{} {} = {}", r.rolle.zeichen(), r.innen, r.wert)
            };
            let titel = t!(
                format!("{}: {} · Klick wählt die Größe", r.name, r.rolle.wort()),
                format!(
                    "{}: {} · click to choose the quantity",
                    r.name,
                    r.rolle.wort()
                )
            );
            let klasse = if r.betont {
                format!("innenrolle {} betont", r.rolle.klasse())
            } else {
                format!("innenrolle {}", r.rolle.klasse())
            };
            let name = r.name.clone();
            #[expect(clippy::cast_precision_loss, reason = "wenige Zeilen")]
            let yi = y + INNEN_ABSTAND * i as f64;
            rsx! {
                text {
                    class: klasse,
                    x,
                    y: yi,
                    text_anchor: "middle",
                    onpointerdown: move |e: PointerEvent| {
                        // Nicht das Teil wählen oder das Bild schwenken.
                        e.stop_propagation();
                        if let Some(w) = wahl {
                            w.call(name.clone());
                        }
                    },
                    title { "{titel}" }
                    "{text}"
                }
                if let Some(d) = &r.kurve {
                    // Rechts neben dem Namen; die Breite des Texts grob aus seiner Länge.
                    path {
                        class: "funkenkurve",
                        transform: "translate({x + 3.2 * crate::format::anzahl_f64(text.chars().count()) + 4.0} {yi - KURVE_H + 2.0})",
                        d: "{d}",
                    }
                }
            }
        });
    let rest = t.rollen.len().saturating_sub(INNEN_ZEILEN);
    let rest_titel = t
        .rollen
        .iter()
        .skip(INNEN_ZEILEN)
        .map(|r| format!("{} {}", r.rolle.zeichen(), r.innen))
        .collect::<Vec<_>>()
        .join("\n");
    #[expect(clippy::cast_precision_loss, reason = "wenige Zeilen")]
    let y_rest = y + INNEN_ABSTAND * INNEN_ZEILEN as f64;
    Some(rsx! {
        g { class: "innenrollen",
            {zeilen}
            if rest > 0 {
                text { class: "innenrolle rest", x, y: y_rest, text_anchor: "middle",
                    title { "{rest_titel}" }
                    {t!(format!("+ {rest} weitere"), format!("+ {rest} more"))}
                }
            }
        }
    })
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
        Laufrolle::Laufgroesse { .. } | Laufrolle::Geteilt => "laufgroesse",
        Laufrolle::Verlauf { .. } => "verlauf",
    };
    let rund = if matches!(g.lauf, Laufrolle::Laufgroesse { .. } | Laufrolle::Geteilt) {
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
        Laufrolle::Laufgroesse { .. } | Laufrolle::Geteilt => format!(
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
        {blockform(b.form, m, h, halbe_hoehe(&k))}
        text { x: m.x, y: m.y + 4.0, text_anchor: "middle", {kurz_auf(&name, zeichen_in(2.0 * h))} }
    }
}

/// Ein Block mit mehreren Zeilen: Kopf mit Dreieck und Name, darunter je Zeile der Name klein
/// und die Formel; eingeklappt nur „n Gleichungen“. Die Zeilen tragen ihre Formel und die
/// Beschreibungen ihrer Größen als Hinweis.
#[expect(
    clippy::many_single_char_names,
    reason = "Geometrie: Kasten, Zustand, Zeile, Höhe"
)]
fn gruppe(b: &BlockInfo, k: Kasten, z: &Zeilenzustand, wert: Option<&Knotenwert>) -> Element {
    let name = b.name.to_string();
    let zeichen = zeichen_in(k.breite);
    let dreieck = if z.zu {
        format!(
            "{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
            k.x + 8.0,
            k.y + 8.0,
            k.x + 8.0,
            k.y + 18.0,
            k.x + 15.0,
            k.y + 13.0
        )
    } else {
        format!(
            "{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
            k.x + 7.0,
            k.y + 9.0,
            k.x + 17.0,
            k.y + 9.0,
            k.x + 12.0,
            k.y + 16.0
        )
    };
    let n = b.zeilen.len();
    let zeilen: Vec<Element> = if z.zu {
        vec![rsx! {
            text { class: "zeilenzahl", x: k.x + 10.0, y: k.y + GRUPPE_KOPF + 12.0,
                {if n == 1 { t!("1 Gleichung".to_owned(), "1 equation".to_owned()) } else { t!(format!("{n} Gleichungen"), format!("{n} equations")) }}
            }
        }]
    } else {
        b.zeilen
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let y = k.y + GRUPPE_KOPF + GRUPPE_ZEILE * f64::from(u32::try_from(i).unwrap_or(0));
                let mut klasse = String::from("zeilenhg");
                if z.betont.contains(&i) {
                    klasse.push_str(" betont");
                }
                if z.gewaehlt.contains(&i) {
                    klasse.push_str(" gewaehlt");
                }
                let vorn = r.name.as_ref().map(|n| format!("{n}: ")).unwrap_or_default();
                // Ein Nachweis der Frage: Ampel und Wert stehen rechts in der Zeile.
                let nachweis = wert.and_then(|w| w.zeilen.iter().find(|(nr, _, _)| *nr == i));
                let zeichen = match nachweis {
                    Some((_, _, t)) => zeichen.saturating_sub(t.chars().count() + 2),
                    None => zeichen,
                };
                let text = kurz_auf(&format!("{vorn}{}", r.formel), zeichen);
                let hinweis = zeilenhinweis(r);
                rsx! {
                    g { class: "zeile",
                        rect { class: klasse, x: k.x + 3.0, y: y, width: k.breite - 6.0, height: GRUPPE_ZEILE }
                        if let Some((_, a, t)) = nachweis {
                            text {
                                class: format!("zeilenwert{}", a.map_or("", |a| a.klasse())),
                                x: k.x + k.breite - 8.0,
                                y: y + 12.0,
                                style: "text-anchor: end",
                                "{t}"
                            }
                        }
                        if r.name.is_some() {
                            text { class: "zeilenname", x: k.x + 10.0, y: y + 12.0,
                                title { "{hinweis}" }
                                tspan { class: "zeilenname", "{vorn}" }
                                tspan { {kurz_auf(&r.formel, zeichen.saturating_sub(vorn.chars().count()))} }
                            }
                        } else {
                            text { x: k.x + 10.0, y: y + 12.0,
                                title { "{hinweis}" }
                                "{text}"
                            }
                        }
                    }
                }
            })
            .collect()
    };
    rsx! {
        rect { class: "gruppenrahmen", x: k.x, y: k.y, width: k.breite, height: k.hoehe, rx: 3 }
        line { class: "gruppenkopf", x1: k.x, y1: k.y + GRUPPE_KOPF, x2: k.x + k.breite, y2: k.y + GRUPPE_KOPF }
        polygon { class: "gruppendreieck", points: dreieck }
        text { class: "gruppenname", x: k.x + 24.0, y: k.y + 17.0,
            {kurz_auf(&name, zeichen.saturating_sub(3))}
        }
        {zeilen.into_iter()}
    }
}

/// Hinweis zu einer Zeile: ihre Formel und zu jedem Formelzeichen die Beschreibung der Größe.
fn zeilenhinweis(r: &Blockzeile) -> String {
    let mut s = r.formel.clone();
    for g in &r.groessen {
        s.push('\n');
        s.push_str(g.name.als_str());
        if !g.beschreibung.is_empty() {
            s.push_str(": ");
            s.push_str(&g.beschreibung);
        }
    }
    s
}

/// Halbe Höhe der Form eines Blocks im Kasten `k`: mindestens 14, mit vielen Linien (der
/// Dienst macht den Kasten dann höher) entsprechend mehr.
fn halbe_hoehe(k: &Kasten) -> f64 {
    (k.hoehe / 2.0 - 6.0).max(14.0)
}

/// Umriss eines Blocks nach seiner Form um die Mitte `m` mit der halben Breite `h` und der
/// halben Höhe `v`: Fallblock mit abgeschrägten Ecken, Kennlinie mit runden Ecken und
/// Knick, Waage, Abhängigkeit (Ellipse), Stärke (doppelter Rahmen), sonst ein Rechteck.
#[expect(
    clippy::many_single_char_names,
    reason = "Geometrie: Mitte, halbe Maße"
)]
pub(crate) fn blockform(form: BlockForm, m: Lagepunkt, h: f64, v: f64) -> Element {
    let (x, y) = (m.x, m.y);
    match form {
        BlockForm::Fallblock => rsx! {
            g { class: "fall",
                polygon { points: format!(
                    "{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
                    x - h, y, x - h + 10.0, y - v, x + h - 10.0, y - v,
                    x + h, y, x + h - 10.0, y + v, x - h + 10.0, y + v
                ) }
            }
        },
        BlockForm::Kennlinie => rsx! {
            g { class: "kennlinie",
                rect { x: x - h, y: y - v, width: 2.0 * h, height: 2.0 * v, rx: 8 }
                polyline { class: "knick", points: format!(
                    "{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
                    x - h + 4.0, y + 8.0, x - h + 10.0, y + 4.0, x - h + 16.0, y - 8.0
                ) }
            }
        },
        BlockForm::Waage => rsx! {
            g { class: "waage heben",
                rect { x: x - h, y: y - v, width: 2.0 * h, height: 2.0 * v, rx: 14 }
                line { class: "teiler", x1: x - h + 6.0, y1: y - v, x2: x - h + 6.0, y2: y + v }
                line { class: "teiler", x1: x + h - 6.0, y1: y - v, x2: x + h - 6.0, y2: y + v }
            }
        },
        BlockForm::Abhaengigkeit => rsx! {
            g { class: "abhaengig heben", ellipse { cx: x, cy: y, rx: h + 2.0, ry: v + 2.0 } }
        },
        BlockForm::Staerke => rsx! {
            g { class: "staerke",
                rect { x: x - h, y: y - v, width: 2.0 * h, height: 2.0 * v }
                rect { class: "innen", x: x - h + 4.0, y: y - v + 4.0, width: 2.0 * h - 8.0, height: 2.0 * v - 8.0 }
            }
        },
        BlockForm::Gleichung | BlockForm::Ungleichung | BlockForm::Katalog => rsx! {
            rect { x: x - h, y: y - v, width: 2.0 * h, height: 2.0 * v }
        },
    }
}

/// Eine Auswahl als Fähnchen, ein Katalog als Kasten mit kleiner Tabelle.
fn auswahl(
    a: &AuswahlInfo,
    k: Kasten,
    zeilen_zustand: &Zeilenzustand,
    wert: Option<&Knotenwert>,
) -> Element {
    // In einer Frage gilt die Zeile, die sie wählt, nicht die des Punkts.
    let mut a = a.clone();
    if let Some((zeile, weitere)) = wert.and_then(|w| w.wahl.as_ref()) {
        a.am_punkt.clone_from(zeile);
        for (w, z) in a.weitere.iter_mut().zip(weitere) {
            w.am_punkt.clone_from(z);
        }
    }
    let a = &a;
    let m = mitte(&k);
    let name = a.name.to_string();
    if a.katalog.is_none() && a.weitere.is_empty() {
        // Ohne Spalten: dieselbe Form, Name und die Zeile am Punkt.
        let wahl = a.am_punkt.as_ref().map_or_else(
            || {
                let n = a.zeilen.gesamt();
                t!(format!("{n} Zeilen"), format!("{n} rows"))
            },
            ToString::to_string,
        );
        return rsx! {
            g { class: "auswahl katalog",
                rect { x: k.x, y: k.y, width: k.breite, height: k.hoehe, rx: 3 }
                text { class: "titel", x: m.x, y: k.y + 15.0, text_anchor: "middle", {kurz_auf(&format!("▦ {name}"), BESCHRIFTUNG)} }
                text { class: if a.am_punkt.is_some() { "wahl" } else { "rest" }, x: m.x, y: k.y + 31.0, text_anchor: "middle", {kurz_auf(&wahl, BESCHRIFTUNG)} }
            }
        };
    }
    // Eine Variantentabelle zeigt nur Name, Zeile am Punkt und Spalten; die ganze
    // Tabelle steht im Reiter Varianten (Doppelklick).
    let oben = k.y;
    let links = k.x;
    let breite = k.breite;
    let zeile = |i: f64| oben + KATALOG_ZEILE * i;
    let wahl = a.am_punkt.as_ref().map_or_else(
        || {
            let n = a.zeilen.gesamt();
            t!(format!("{n} Zeilen"), format!("{n} rows"))
        },
        ToString::to_string,
    );
    // Je Spalte eine Zeile: Name links, der Wert der Zeile am Punkt rechts.
    let zeile_am_punkt = a.am_punkt.as_ref().and_then(|z| a.katalogzeile(z));
    // Erst die Größenspalten mit ihrem Wert, dann Skizzenplätze und innere Tabellen mit der
    // Skizze oder Zeile, die die Zeile am Punkt wählt.
    let zeilen_namen: Vec<(String, Option<String>)> = a
        .katalog
        .iter()
        .flat_map(|t| t.spalten.iter())
        .enumerate()
        .map(|(i, s)| {
            let wert = zeile_am_punkt
                .and_then(|z| z.werte.get(i))
                .filter(|w| w.is_finite())
                .map(|w| format!("{w}"));
            (s.to_string(), wert)
        })
        .chain(a.weitere.iter().map(|w| {
            let zeichen = match w.art {
                protokoll::Weiterart::Skizzenplatz => "⬠",
                protokoll::Weiterart::Tabelle => "▦",
            };
            (format!("{zeichen} {}", w.name), w.am_punkt.clone())
        }))
        .collect();
    let spaltenzeilen = zeilen_namen.iter().enumerate().map(|(i, (s, wert))| {
        #[expect(clippy::cast_precision_loss, reason = "wenige Spalten")]
        let y = zeile(3.1 + i as f64);
        let mut klasse = String::from("zeilenhg");
        if zeilen_zustand.betont.contains(&i) {
            klasse.push_str(" betont");
        }
        if zeilen_zustand.gewaehlt.contains(&i) {
            klasse.push_str(" gewaehlt");
        }
        rsx! {
            rect { key: "{s}", class: klasse, x: links + 3.0, y: protokoll::spaltenzeile_dy(i) + oben - protokoll::TABELLENZEILE / 2.0, width: breite - 6.0, height: protokoll::TABELLENZEILE }
            text { class: "kopf", x: links + 8.0, y, text_anchor: "start", {kurz_auf(s, BESCHRIFTUNG / 2)} }
            if let Some(w) = wert {
                text { class: "wahl", x: links + breite - 8.0, y, text_anchor: "end", {kurz_auf(w, BESCHRIFTUNG / 2)} }
            }
        }
    });
    rsx! {
        g { class: "auswahl katalog",
            rect { x: links, y: oben, width: breite, height: k.hoehe, rx: 3 }
            text { class: "titel", x: m.x, y: zeile(1.0), text_anchor: "middle", {kurz_auf(&format!("▦ {name}"), BESCHRIFTUNG)} }
            text { class: if a.am_punkt.is_some() { "wahl" } else { "rest" }, x: m.x, y: zeile(2.1), text_anchor: "middle", {kurz_auf(&wahl, BESCHRIFTUNG)} }
            {spaltenzeilen}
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
    /// Drehung des Symbols (Schaltpläne).
    drehung: protokoll::Drehung,
    /// Kurzstatus am Punkt (Bauen, oberste Ebene).
    am_punkt: Option<&'a Kurzstatus>,
    /// Werte im Symbol aus der Frage (gehen vor dem Kurzstatus).
    frage_werte: Option<&'a Symbolwerte>,
}

impl Teilbild<'_> {
    /// Ob der Platz benutzt ist: übergeben, oder ein Block hier nennt `teil.name`.
    fn benutzt(&self, a: &Teilanschluss) -> bool {
        // Ein Anschluss mit Fluss ist benutzt, sobald er in einem Knoten hängt, auch
        // wenn erst ein anderes Teil ihn nennt.
        if let Some(art) = &a.art
            && art.fluss
        {
            return !art.offen;
        }
        a.aussen.is_some()
            || self.aussen_benutzt.iter().any(|g| {
                g.als_str()
                    .strip_prefix(self.name)
                    .and_then(|r| r.strip_prefix(protokoll::PFAD_TRENNER))
                    == Some(a.name.as_str())
            })
    }

    /// Mitte und Seite des Platzes `i`; ob er oben oder unten am gedrehten Symbol sitzt.
    fn platz(&self, i: usize) -> (f64, f64, bool, bool) {
        self.plaetze.get(i).map_or_else(
            || {
                let (x, y, links) =
                    protokoll::anschlussplatz(&self.kasten, i, self.anschluesse.len());
                (x, y, links, false)
            },
            |p| (p.x, p.y, p.links, p.senkrecht),
        )
    }
}

/// Für einen Anschluss mit Art: Stil (Farbe der Art), Titel mit Art und Gliedern; die
/// Klasse bekommt `mit-art`. Sonst leer.
fn artplatz(a: &Teilanschluss, klasse: &mut String) -> (String, Option<String>) {
    let Some(art) = &a.art else {
        return (String::new(), None);
    };
    klasse.push_str(" mit-art");
    let glieder = art.glieder.join(", ");
    let titel = if art.offen {
        t!(
            format!(
                "{} ({}: {glieder}) ist offen: nichts verbunden, der Fluss ist eine Größe der Frage",
                a.name, art.name
            ),
            format!(
                "{} ({}: {glieder}) is open: nothing connected, the flow is a quantity of the question",
                a.name, art.name
            )
        )
    } else {
        format!("{} ({}: {glieder})", a.name, art.name)
    };
    (
        format!("--art: {}", super::geometrie::artfarbe(&art.name)),
        Some(titel),
    )
}

/// Ein Teil: Kasten mit Name, Baustein und Plätzen am Rand, oder das Symbol seines
/// Bausteins mit den Namen der Plätze außen.
#[expect(
    clippy::many_single_char_names,
    clippy::too_many_lines,
    reason = "Geometrie: Kasten, Mitte, Maße; Plätze mit und ohne Drehung in einem Bild"
)]
fn teil(t: &Teilbild<'_>) -> Element {
    let k = t.kasten;
    let m = mitte(&k);
    let aussen = t.symbol.is_some();
    let (marke, verletzt) = teilmarke(t.nachweise, t.am_punkt.and_then(|a| a.nachweise(t.name)))
        .map_or((None, false), |(m, v)| (Some(m), v));
    let marke_klasse = if verletzt {
        "teil-nachweise verletzt"
    } else {
        "teil-nachweise"
    };
    let plaetze = t.anschluesse.iter().enumerate().map(|(i, a)| {
        let (x, y, links, senkrecht) = t.platz(i);
        let mut klasse = "platz".to_owned();
        if !t.benutzt(a) {
            klasse.push_str(" offen");
        }
        if !a.anschluss {
            klasse.push_str(" gestrichelt");
        }
        let (stil, titel) = artplatz(a, &mut klasse);
        let platz = if aussen {
            16
        } else {
            zeichen_in((k.breite / 2.0 - 10.0).max(20.0)) * 5 / 4
        };
        let (nx, anker) = if senkrecht {
            (x + 6.0, "start")
        } else if links == aussen {
            (x - 8.0, "end")
        } else {
            (x + 8.0, "start")
        };
        // Oben oder unten am gedrehten Symbol: rechts neben der Linie, außerhalb.
        let ny = if senkrecht {
            if y < m.y { y - 6.0 } else { y + 14.0 }
        } else if aussen {
            y - 5.0
        } else {
            y + 3.5
        };
        rsx! {
            g { class: klasse, style: stil,
                if let Some(titel) = titel {
                    title { "{titel}" }
                }
                if a.art.is_some() {
                    circle { class: "platz-marke", cx: x, cy: y, r: 4.5 }
                } else {
                    rect { class: "platz-marke", x: x - 4.0, y: y - 4.0, width: 8, height: 8 }
                }
                text { class: "platz-name", x: nx, y: ny, text_anchor: anker, {kurz_auf(&a.name, platz)} }
            }
        }
    });
    if let Some(symbol) = t.symbol {
        let massstab = k.breite / 200.0;
        let zeigt = zeigt_namen(symbol);
        let freie = t.anschluesse.iter().any(|a| a.symbolort.is_none());
        let werte = t
            .frage_werte
            .cloned()
            .or_else(|| t.am_punkt.map(|a| a.symbolwerte(t.name)));
        return rsx! {
            g { class: "teil-oeffnen mit-symbol",
                rect { class: if freie { "symbol-flaeche mit-freien" } else { "symbol-flaeche" }, x: k.x, y: k.y, width: k.breite, height: k.hoehe }
                g { class: "symbol", transform: format!("translate({:.1} {:.1}) scale({massstab:.4}){}", m.x, m.y, t.drehung.svg()),
                    {symbolformen(symbol, t.name, t.baustein, werte.as_ref(), t.drehung)}
                }
                if !zeigt || marke.is_some() {
                    text { class: "symbol-name", x: m.x, y: k.y + k.hoehe + 12.0, text_anchor: "middle",
                        if !zeigt { {kurz_auf(t.name, zeichen_in(k.breite) + 4)} }
                        if let Some(text) = &marke {
                            tspan { class: marke_klasse, if zeigt { "{text}" } else { " · {text}" } }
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
                    tspan { class: marke_klasse, " · {text}" }
                }
            }
            {plaetze}
        }
    }
}

/// Die unterste Kante des Gezeichneten eines Symbols in Feldkoordinaten (−100..100).
#[must_use]
pub fn symbol_unten(symbol: &Symbolbild) -> i32 {
    symbol
        .formen
        .iter()
        .map(|f| match f {
            Symbolform::Rechteck { von, bis, .. } => von.1.max(bis.1),
            Symbolform::Ellipse { mitte, ry, .. } => mitte.1 + ry,
            Symbolform::Linie { punkte } | Symbolform::Vieleck { punkte, .. } => {
                punkte.iter().map(|p| p.1).max().unwrap_or(0)
            }
            Symbolform::Text { mitte, hoehe, .. } => mitte.1 + hoehe / 2,
        })
        .max()
        .unwrap_or(0)
}

/// Rechte und obere Kante des Körpers eines Symbols nach seiner Drehung (Feldeinheiten um
/// die Mitte): ohne Texte und ohne Zuleitungen, die Linien zu einem Platz am Rand des Felds.
fn symbol_rechts_oben(symbol: &Symbolbild, drehung: protokoll::Drehung) -> (f64, f64) {
    let zuleitung = |f: &&Symbolform| match f {
        Symbolform::Linie { punkte } => {
            let plaetze: Vec<_> = symbol.plaetze.iter().map(|(_, o)| *o).collect();
            punkte.iter().any(|p| plaetze.contains(p))
        }
        _ => false,
    };
    let koerper: Vec<&Symbolform> = symbol
        .formen
        .iter()
        .filter(|f| !matches!(f, Symbolform::Text { .. }))
        .collect();
    let ohne_zuleitung: Vec<&Symbolform> =
        koerper.iter().copied().filter(|f| !zuleitung(f)).collect();
    let formen = if ohne_zuleitung.is_empty() {
        koerper
    } else {
        ohne_zuleitung
    };
    formen
        .into_iter()
        .flat_map(|f| {
            let ((x0, y0), (x1, y1)) = super::werkstatt::formen::umriss(f);
            [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]
        })
        .map(|(x, y)| drehung.wende((f64::from(x), f64::from(y))))
        .fold(None, |a: Option<(f64, f64)>, (x, y)| {
            Some(a.map_or((x, y), |(r, o)| (r.max(x), o.min(y))))
        })
        .unwrap_or((0.0, 0.0))
}

/// Ob ein Text des Symbols den Namen des Teils zeigt.
#[must_use]
pub fn zeigt_namen(symbol: &Symbolbild) -> bool {
    symbol.formen.iter().any(|f| match f {
        Symbolform::Text { stuecke, .. } => stuecke.contains(&Symboltextstueck::Name),
        _ => false,
    })
}

/// Der Text einer Form mit eingesetzten Platzhaltern: Größen mit ihrem Wert aus `werte`,
/// ohne Wert als Zeichen.
#[must_use]
pub fn symboltext(
    stuecke: &[Symboltextstueck],
    name: &str,
    baustein: &str,
    werte: Option<&Symbolwerte>,
) -> String {
    stuecke
        .iter()
        .map(|s| match s {
            Symboltextstueck::Fest(t) => t.as_str(),
            Symboltextstueck::Groesse(g) => werte
                .and_then(|w| w.get(g))
                .map_or(g.as_str(), String::as_str),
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

/// Die Formen eines Symbols in Feldkoordinaten (−100..100), in Zeichenreihenfolge. Unter
/// einer Drehung (die Gruppe darum dreht) bleiben Texte aufrecht und rücken neben die Form.
pub(crate) fn symbolformen(
    symbol: &Symbolbild,
    name: &str,
    baustein: &str,
    werte: Option<&Symbolwerte>,
    drehung: protokoll::Drehung,
) -> Element {
    rsx! {
        for form in symbol.formen.iter() {
            if drehung.ist_keine() {
                {symbolform(form, name, baustein, werte)}
            } else {
                {gedrehte_form(form, name, baustein, werte, drehung)}
            }
        }
    }
}

/// Eine Form unter einer Drehung: Texte drehen zurück (aufrecht) und hängen sich seitlich an,
/// wenn sie nach der Drehung neben der Mitte stehen.
fn gedrehte_form(
    form: &Symbolform,
    name: &str,
    baustein: &str,
    werte: Option<&Symbolwerte>,
    drehung: protokoll::Drehung,
) -> Element {
    let Symbolform::Text {
        mitte,
        hoehe,
        stuecke,
        ..
    } = form
    else {
        return symbolform(form, name, baustein, werte);
    };
    let (cx, cy) = (f64::from(mitte.0), f64::from(mitte.1));
    let (wx, wy) = drehung.wende((cx, cy));
    let anker = if wx.abs() > wy.abs() + 1.0 {
        if wx > 0.0 { "start" } else { "end" }
    } else {
        "middle"
    };
    // Rückdrehung um den Mittelpunkt des Texts: erst zurückdrehen, dann zurückspiegeln.
    let spiegel = if drehung.gespiegelt {
        " scale(-1 1)"
    } else {
        ""
    };
    let zurueck = format!(
        "translate({cx} {cy}){spiegel} rotate({}) translate({} {})",
        -i32::from(drehung.viertel % 4) * 90,
        -cx,
        -cy
    );
    rsx! {
        text { class: "symbol-text", transform: zurueck, x: cx, y: cy + f64::from(*hoehe) * 0.35, font_size: *hoehe, text_anchor: anker,
            {symboltext(stuecke, name, baustein, werte)}
        }
    }
}

/// Eine Form des Symbols.
pub(crate) fn symbolform(
    form: &Symbolform,
    name: &str,
    baustein: &str,
    werte: Option<&Symbolwerte>,
) -> Element {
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
                {symboltext(stuecke, name, baustein, werte)}
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{GroesseName, TeilName, TeilPfad};

    #[test]
    fn kennwerte_am_punkt_im_symboltext() {
        let status = Kurzstatus::aus(&Verwendungswerte {
            pfad: TeilPfad::neu(""),
            werte: Vec::new(),
            zeilenwerte: Vec::new(),
            in_teilen: vec![
                (
                    GroesseName::neu("s1.T"),
                    Elementwert::Gesucht { wert: Some(12.5) },
                    String::new(),
                ),
                (
                    GroesseName::neu("s10.T"),
                    Elementwert::Gesucht { wert: Some(99.0) },
                    String::new(),
                ),
            ],
            nachweise_in_teilen: vec![(
                TeilName::neu("s1"),
                Teilnachweise {
                    anzahl: 2,
                    verletzt: 1,
                    hoechste: Some(1.2),
                    massgebend: "Grenze".into(),
                },
            )],
        });
        let werte = status.symbolwerte("s1");
        assert_eq!(werte.len(), 1, "s10 gehört nicht zu s1");
        let stuecke = [
            Symboltextstueck::Fest("T = ".into()),
            Symboltextstueck::Groesse("T".into()),
        ];
        let mit = symboltext(&stuecke, "s1", "Stufe", Some(&werte));
        assert!(mit.starts_with("T = 12"), "{mit}");
        assert_eq!(symboltext(&stuecke, "s1", "Stufe", None), "T = T");
        let (marke, verletzt) = teilmarke(2, status.nachweise("s1")).unwrap_or_default();
        assert!(verletzt && marke.starts_with('!'), "{marke}");
        assert_eq!(teilmarke(0, status.nachweise("s1")), None);
    }
}
