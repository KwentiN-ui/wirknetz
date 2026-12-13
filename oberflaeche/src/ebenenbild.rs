//! Bild einer Ebene in der Werkbank (M18 B4): die Lage aus A5 als SVG mit den Formen des
//! gebauten Blockbilds, Verschieben und Zoomen der Sicht, Wahl eines Elements, Doppelklick
//! auf ein Teil öffnet dessen Ebene. Mit einer Frage in der Adresse zeigt das Bild Rollen
//! und Werte der Verwendung am Ort der Adresse. Kein Bearbeiten.
//!
//! Beschreibung vor Formelzeichen: Im Knoten steht das Formelzeichen; die Beschreibung
//! erscheint beim Überfahren, an der gewählten Größe dauerhaft und ab einem Maßstab mit
//! genug Platz unter jeder Größe.

use std::collections::HashMap;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Art, BausteinName, DateiPfad, EbenenAnfrage, Ebenenbild, Ebenenelement, Ebeneninhalt,
    Ebenenknoten, Ebenenlage, Ebenenwahl, Elementwert, Frage, Kasten, Knoten, KnotenArt, PunktName,
    TeilPfad, UebersichtAnfrage, Verbindungsart, Zustand,
};

use crate::api;
use crate::bild::{auswahl_ansicht, blockform_breit, kurz_auf};
use crate::teile::{Meldung, MeldungArt};
use crate::werkbank::Werkstand;
use crate::zeichnen::zu_baustein;
use protokoll::zeichen_in;
use protokoll::{Befehl, Ortwunsch};

/// Schlüssel der Adresse für das gewählte Element (`element=groesse:Q`).
pub(crate) const ELEMENT: &str = "element";
/// Kleinster Maßstab beim Einpassen: Darunter wird die Schrift (12 px) unlesbar. Passt das
/// Bild so nicht ins Feld, zeigt eine Übersichtskarte, wo die Sicht liegt.
const LESBAR: f64 = 0.9;
/// Unter diesem Maßstab entfällt die Beschriftung; die Kästen bleiben als Übersicht.
const OHNE_SCHRIFT: f64 = 0.45;
/// Breite der Übersichtskarte in Pixeln.
const KARTE_BREITE: f64 = 140.0;
/// Fenster, mit dem eine zu große Ebene zuerst gezeigt wird.
const ERSTES_FENSTER: Kasten = Kasten {
    x: 0.0,
    y: 0.0,
    breite: 1600.0,
    hoehe: 1000.0,
};

/// Das gewählte Element einer Ebene, wie es in der Adresse steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wahl {
    Groesse(String),
    Block(String),
    Auswahl(String),
    Teil(String),
    Werkzeug(String),
}

impl Wahl {
    pub(crate) fn aus_wert(wert: &str) -> Option<Self> {
        let (art, name) = wert.split_once(':')?;
        let name = name.to_owned();
        match art {
            "groesse" => Some(Self::Groesse(name)),
            "block" => Some(Self::Block(name)),
            "auswahl" => Some(Self::Auswahl(name)),
            "teil" => Some(Self::Teil(name)),
            "werkzeug" => Some(Self::Werkzeug(name)),
            _ => None,
        }
    }

    pub(crate) fn als_wert(&self) -> String {
        match self {
            Self::Groesse(n) => format!("groesse:{n}"),
            Self::Block(n) => format!("block:{n}"),
            Self::Auswahl(n) => format!("auswahl:{n}"),
            Self::Teil(n) => format!("teil:{n}"),
            Self::Werkzeug(n) => format!("werkzeug:{n}"),
        }
    }

    pub(crate) fn von(element: &Ebenenelement) -> Self {
        match element {
            Ebenenelement::Groesse(g) => Self::Groesse(g.name.to_string()),
            Ebenenelement::Block(b) => Self::Block(b.name.to_string()),
            Ebenenelement::Auswahl(a) => Self::Auswahl(a.name.to_string()),
            Ebenenelement::Teil { name, .. } => Self::Teil(name.to_string()),
            Ebenenelement::Werkzeug(w) => Self::Werkzeug(w.name.clone()),
        }
    }
}

/// Was die Felder der Werkbank vom Bild der Ebene wissen: das zuletzt geholte Bild.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bildstand {
    pub(crate) bild: RwSignal<Option<Ebenenbild>>,
}

/// Eine Auswahl oder ein Katalog der Ebene, kurz: für die Eigenschaften einer Größe.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Katalogkurz {
    /// Name.
    pub name: String,
    /// Spaltengrößen; leer bei einer einfachen Auswahl.
    pub spalten: Vec<String>,
    /// Zeilennamen.
    pub zeilen: Vec<String>,
    /// Ob es ein Katalog ist (sonst eine einfache Auswahl).
    pub katalog: bool,
}

impl Bildstand {
    pub(crate) fn neu() -> Self {
        Self {
            bild: RwSignal::new(None),
        }
    }

    /// Der Knoten des gewählten Elements, wenn er im Bild steht.
    pub(crate) fn knoten(self, wahl: &Wahl) -> Option<Ebenenknoten> {
        self.bild.with(|b| {
            let Ebeneninhalt::Lage(l) = &b.as_ref()?.inhalt else {
                return None;
            };
            l.knoten
                .iter()
                .find(|k| &Wahl::von(&k.element) == wahl)
                .cloned()
        })
    }

    /// Die Laufgrößen (Domains) dieser Ebene, in der Reihenfolge des Bilds: Über sie
    /// können Verläufe laufen.
    /// Die Auswahlen und Kataloge der gezeigten Ebene.
    pub(crate) fn kataloge(self) -> Vec<Katalogkurz> {
        self.bild.with_untracked(|b| {
            let Some(Ebeneninhalt::Lage(l)) = b.as_ref().map(|b| &b.inhalt) else {
                return Vec::new();
            };
            l.knoten
                .iter()
                .filter_map(|k| match &k.element {
                    Ebenenelement::Auswahl(a) => Some(Katalogkurz {
                        name: a.name.to_string(),
                        spalten: a.katalog.as_ref().map_or_else(Vec::new, |t| {
                            t.spalten.iter().map(ToString::to_string).collect()
                        }),
                        zeilen: a
                            .zeilen
                            .eintraege()
                            .iter()
                            .map(ToString::to_string)
                            .collect(),
                        katalog: a.katalog.is_some(),
                    }),
                    _ => None,
                })
                .collect()
        })
    }

    pub(crate) fn laufgroessen(self) -> Vec<String> {
        self.bild.with_untracked(|b| {
            let Some(Ebeneninhalt::Lage(l)) = b.as_ref().map(|b| &b.inhalt) else {
                return Vec::new();
            };
            l.knoten
                .iter()
                .filter_map(|k| match &k.element {
                    Ebenenelement::Groesse(g)
                        if matches!(g.lauf, protokoll::Laufrolle::Laufgroesse { .. }) =>
                    {
                        Some(g.name.to_string())
                    }
                    _ => None,
                })
                .collect()
        })
    }

    /// Alle Größen dieser Ebene mit Einheit und Rolle.
    pub(crate) fn groessen(self) -> Vec<protokoll::GroesseInfo> {
        self.bild.with_untracked(|b| {
            let Some(Ebeneninhalt::Lage(l)) = b.as_ref().map(|b| &b.inhalt) else {
                return Vec::new();
            };
            l.knoten
                .iter()
                .filter_map(|k| match &k.element {
                    Ebenenelement::Groesse(g) => Some(g.clone()),
                    _ => None,
                })
                .collect()
        })
    }

    /// Die untere Grenze der Laufgröße `lauf` als Text (`0`), wenn sie im Bild steht.
    pub(crate) fn untere_grenze(self, lauf: &str) -> Option<String> {
        self.bild.with_untracked(|b| {
            let Some(Ebeneninhalt::Lage(l)) = b.as_ref().map(|b| &b.inhalt) else {
                return None;
            };
            l.knoten.iter().find_map(|k| match &k.element {
                Ebenenelement::Groesse(g) if g.name.als_str() == lauf => match &g.lauf {
                    protokoll::Laufrolle::Laufgroesse { von, .. } => Some(von.clone()),
                    _ => None,
                },
                _ => None,
            })
        })
    }

    /// Ob im Bild ein Element dieses Namens steht (Größe oder Block).
    pub(crate) fn hat_namen(self, name: &str) -> bool {
        self.bild.with_untracked(|b| {
            let Some(Ebeneninhalt::Lage(l)) = b.as_ref().map(|b| &b.inhalt) else {
                return false;
            };
            l.knoten.iter().any(|k| match &k.element {
                Ebenenelement::Groesse(g) => g.name.als_str() == name,
                Ebenenelement::Block(bl) => bl.name.name().als_str() == name,
                _ => false,
            })
        })
    }

    /// Das Element, dessen Zeilen `zeile` enthalten (das engste).
    pub(crate) fn element_auf_zeile(self, zeile: usize) -> Option<Wahl> {
        self.bild.with_untracked(|b| {
            let Ebeneninhalt::Lage(l) = &b.as_ref()?.inhalt else {
                return None;
            };
            l.knoten
                .iter()
                .filter(|k| k.zeilen.erste <= zeile && zeile <= k.zeilen.letzte)
                .min_by_key(|k| k.zeilen.letzte - k.zeilen.erste)
                .map(|k| Wahl::von(&k.element))
        })
    }
}

/// Sicht auf die Lage: Verschiebung in Pixeln und Maßstab.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sicht {
    x: f64,
    y: f64,
    massstab: f64,
}

/// Kärtchen beim Überfahren: das Element, sein Wert in der Frage und die Lage im Feld.
#[derive(Debug, Clone, PartialEq)]
struct Hinweis {
    element: Ebenenelement,
    wert: Option<Elementwert>,
    x: f64,
    y: f64,
}

/// Inhalt des Kärtchens: Beschreibung vor Formelzeichen, Einheit, Art, Bereich, Formel,
/// Übergaben und der Wert in der Frage.
#[expect(
    clippy::too_many_lines,
    reason = "eine Ansicht je Art des Elements, nebeneinander lesbarer als verteilt"
)]
fn kaertchen(element: &Ebenenelement, wert: Option<&Elementwert>) -> AnyView {
    let einheit = match element {
        Ebenenelement::Groesse(g) => g.einheit.clone(),
        _ => String::new(),
    };
    let wert_zeile = wert.map(|w| {
        let text = match w {
            Elementwert::ImAusschnitt => t!(
                "wird für die Antwort mitgerechnet",
                "is computed along for the answer"
            )
            .to_owned(),
            Elementwert::Zwischen { .. } => {
                t!(
                    format!("mitgerechnet: {}", wert_text(w, &einheit).1),
                    format!("computed along: {}", wert_text(w, &einheit).1)
                )
            }
            Elementwert::Bekannt { .. }
            | Elementwert::Gesucht { .. }
            | Elementwert::Nachweis { .. } => {
                let (klasse, t) = wert_text(w, &einheit);
                let rolle = match klasse {
                    "bekannt" => t!("bekannt", "known"),
                    "gesucht" => t!("gesucht", "sought"),
                    _ => t!("Nachweis", "Check"),
                };
                format!("{rolle}: {t}")
            }
        };
        view! { <p class="kaertchen-wert">{text}</p> }
    });
    let inhalt = match element {
        Ebenenelement::Werkzeug(w) => {
            let art = crate::werkzeugrahmen::eintrag(w.art);
            view! {
                <p class="kaertchen-titel"><strong>{w.beschreibung.clone().unwrap_or_else(|| w.name.clone())}</strong> " " <code>{w.name.clone()}</code></p>
                <p class="kaertchen-angaben">{format!("{} {}", art.symbol, (art.name)())} " · " {t!("Doppelklick öffnet", "Double-click opens")}</p>
            }
            .into_any()
        }
        Ebenenelement::Groesse(g) => {
            let titel = if g.beschreibung.is_empty() {
                g.name.to_string()
            } else {
                g.beschreibung.clone()
            };
            let mut angaben = Vec::new();
            match &g.lauf {
                protokoll::Laufrolle::Keine => {}
                protokoll::Laufrolle::Laufgroesse { von, bis } => angaben.push(t!(
                    format!("Laufgröße von {von} bis {bis}"),
                    format!("Domain from {von} to {bis}")
                )),
                protokoll::Laufrolle::Verlauf { lauf } => angaben.push(t!(
                    format!("Verlauf über {lauf}"),
                    format!("Field over {lauf}")
                )),
            }
            if !g.einheit.is_empty() && g.einheit != "1" {
                angaben.push(t!(
                    format!("Einheit {}", crate::format::einheit_schoen(&g.einheit)),
                    format!("Unit {}", crate::format::einheit_schoen(&g.einheit))
                ));
            }
            let art = crate::teile::art(g.art);
            angaben.push(if art.is_empty() {
                t!("folgt aus dem Modell", "follows from the model").to_owned()
            } else {
                art.to_owned()
            });
            if let Some(b) = g.bereich {
                let text = crate::teile::bereich_mit(b, crate::format::kurz);
                angaben.push(t!(format!("Bereich {text}"), format!("Range {text}")));
            }
            view! {
                <p class="kaertchen-titel"><strong>{titel}</strong> " " <code>{g.lauf.zeichen(g.name.als_str())}</code></p>
                <p class="kaertchen-angaben">{angaben.join(" · ")}</p>
            }
            .into_any()
        }
        Ebenenelement::Block(b) => {
            let art = match b.form {
                protokoll::BlockForm::Ungleichung => t!("Nachweis", "Check"),
                protokoll::BlockForm::Fallblock => t!("Fallblock", "Case block"),
                protokoll::BlockForm::Kennlinie => t!("Kennlinie", "Curve"),
                protokoll::BlockForm::Katalog => t!("Katalog", "Catalog"),
                protokoll::BlockForm::Staerke => t!("Stärke", "Scaling"),
                protokoll::BlockForm::Waage => t!("Waage", "Balance"),
                protokoll::BlockForm::Abhaengigkeit => t!("Abhängigkeit", "Dependency"),
                protokoll::BlockForm::Gleichung => t!("Gleichung", "Equation"),
            };
            view! {
                <p class="kaertchen-titel"><strong>{b.name.to_string()}</strong> " " <span class="rest">{art}</span></p>
                <p><code>{b.formel.clone()}</code></p>
            }
            .into_any()
        }
        Ebenenelement::Auswahl(a) => {
            let art = if a.katalog.is_some() {
                t!("Katalog", "Catalog")
            } else {
                t!("Auswahl", "Choice")
            };
            view! {
                <p class="kaertchen-titel"><strong>{a.name.to_string()}</strong> " " <span class="rest">{art}</span></p>
            }
            .into_any()
        }
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            gleichgesetzt,
            aussen_benutzt,
            anschluesse,
            ..
        } => {
            // Übergaben an Plätze stehen bei den Plätzen; nur die übrigen (etwa Auswahlen)
            // hier.
            let paare = gleichgesetzt
                .iter()
                .filter(|g| !anschluesse.iter().any(|a| a.name == g.innen))
                .map(|g| view! { <li><code>{g.innen.clone()}</code> " = " <code>{g.aussen.to_string()}</code></li> })
                .collect_view();
            let plaetze = anschluesse
                .iter()
                .map(|a| {
                    let rechts = a.aussen.as_ref().map_or_else(
                        || t!(" offen", " open").to_owned(),
                        |g| format!(" = {g}"),
                    );
                    view! { <li class:gestrichelt=!a.anschluss><code>{a.name.clone()}</code>{rechts}</li> }
                })
                .collect_view();
            let plaetze_titel = (!anschluesse.is_empty()).then(|| {
                view! { <p class="rest">{t!("Anschlüsse:", "Ports:")}</p> }
            });
            // Größen des Teils, die Blöcke hier verwenden, mit ihrem Wert in der Frage.
            let teilwerte = use_context::<TeilWerte>();
            let benutzt = aussen_benutzt
                .iter()
                .map(|n| {
                    let w = teilwerte.and_then(|t| t.0.with_value(|m| m.get(n.als_str()).cloned()));
                    let wert = w.map(|(w, e)| {
                        let (_, t) = wert_text(&w, &e);
                        if t.is_empty() {
                            String::new()
                        } else {
                            format!(" = {t}")
                        }
                    });
                    view! { <li><code>{n.to_string()}</code>{wert}</li> }
                })
                .collect_view();
            let benutzt_titel = (!aussen_benutzt.is_empty())
                .then(|| view! { <p class="rest">{t!("Hier benutzt:", "Used here:")}</p> });
            let leer = (gleichgesetzt.is_empty()
                && aussen_benutzt.is_empty()
                && anschluesse.is_empty())
            .then(|| {
                view! { <p class="rest">{t!("Keine Größe übergeben: alle Anschlüsse offen.", "No quantity handed over: all ports open.")}</p> }
            });
            view! {
                <p class="kaertchen-titel"><strong>{name.to_string()}</strong> " " <span class="rest">{t!(format!("Teil aus Baustein {baustein}, {verwendungen}× verwendet"), format!("Part from component {baustein}, used {verwendungen}×"))}</span></p>
                {plaetze_titel}
                <ul class="kaertchen-liste">{plaetze}</ul>
                <ul class="kaertchen-liste">{paare}</ul>
                {benutzt_titel}
                <ul class="kaertchen-liste">{benutzt}</ul>
                {leer}
                <p class="rest">{t!("Doppelklick öffnet die Ebene des Teils.", "Double-click opens the part's level.")}</p>
            }
            .into_any()
        }
    };
    view! { {inhalt} {wert_zeile} }.into_any()
}

/// Mitte eines Platzes am Rand eines Teils und ob er links sitzt.
type Platz = (f64, f64, bool);

/// Ob eine Größe innen liegt: ohne Art und ohne Übergabe an ein Teil.
fn ist_innen(l: &Ebenenlage, i: usize) -> bool {
    let Some(Ebenenelement::Groesse(g)) = l.knoten.get(i).map(|k| &k.element) else {
        return false;
    };
    g.art == Art::Folgt
        && !l.verbindungen.iter().any(|v| {
            matches!(v.art, Verbindungsart::Uebergabe { .. })
                && (v.a.stelle() == i || v.b.stelle() == i)
        })
}

fn mitte(k: &Kasten) -> (f64, f64) {
    (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0)
}

/// Kleinster Kasten um alle; `None` ohne Kästen.
fn umfang(kaesten: &[Kasten]) -> Option<Kasten> {
    let x0 = kaesten.iter().map(|k| k.x).reduce(f64::min)?;
    let y0 = kaesten.iter().map(|k| k.y).reduce(f64::min)?;
    let x1 = kaesten.iter().map(|k| k.x + k.breite).reduce(f64::max)?;
    let y1 = kaesten.iter().map(|k| k.y + k.hoehe).reduce(f64::max)?;
    Some(Kasten {
        x: x0,
        y: y0,
        breite: (x1 - x0).max(1.0),
        hoehe: (y1 - y0).max(1.0),
    })
}

/// Werte der Verwendung am Ort `ort` (oberste Ebene: Pfad leer), je Knoten.
/// Werte der Größen in Teilen, die Blöcke der Ebene benutzen, nach ihrem Namen auf der
/// Ebene; für das Kärtchen eines Teils.
#[derive(Clone, Copy)]
struct TeilWerte(StoredValue<HashMap<String, (Elementwert, String)>>);

/// Schlüssel der Adresse beim Bauen: der Punkt, an dem das Teil-Formular und der Kurzstatus
/// der Teile gelten; ohne ihn der erste Punkt der Datei.
pub(crate) const PUNKT_SCHLUESSEL: &str = "punkt";

/// Nachweise der Frage je Teil der Ebene, nach Teilname; für die Marke am Teil.
#[derive(Clone, Copy)]
struct TeilNachweise(
    StoredValue<HashMap<String, protokoll::Teilnachweise>>,
    /// Ohne Frage: der Kurzstatus an einem Punkt (Bauen), nicht die Nachweise einer Frage.
    bool,
);

/// In Fragen: das Element, dessen Karte offen ist. Ein Klick wählt nur; die Karte geht erst
/// mit Doppelklick oder Rechtsklick auf, damit sie beim Wählen nicht im Weg steht.
#[derive(Clone, Copy)]
struct KarteOffen(RwSignal<Option<Wahl>>);

fn teilnachweise_hier(
    bild: &Ebenenbild,
    ort: Option<&TeilPfad>,
) -> HashMap<String, protokoll::Teilnachweise> {
    if bild.werte.is_none()
        && let Some(v) = &bild.am_punkt
    {
        return v
            .nachweise_in_teilen
            .iter()
            .map(|(n, t)| (n.to_string(), t.clone()))
            .collect();
    }
    let Some(Ok(liste)) = &bild.werte else {
        return HashMap::new();
    };
    let pfad = match (&bild.kopf.ebene, ort) {
        (Ebenenwahl::Oberste, _) => "",
        (Ebenenwahl::Baustein(_), Some(o)) => o.als_str(),
        (Ebenenwahl::Baustein(_), None) => return HashMap::new(),
    };
    liste
        .iter()
        .find(|v| v.pfad.als_str() == pfad)
        .map(|v| {
            v.nachweise_in_teilen
                .iter()
                .map(|(n, t)| (n.to_string(), t.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn teilwerte_hier(
    bild: &Ebenenbild,
    ort: Option<&TeilPfad>,
) -> HashMap<String, (Elementwert, String)> {
    if bild.werte.is_none()
        && let Some(v) = &bild.am_punkt
    {
        return v
            .in_teilen
            .iter()
            .map(|(n, w, e)| (n.to_string(), (w.clone(), e.clone())))
            .collect();
    }
    let Some(Ok(liste)) = &bild.werte else {
        return HashMap::new();
    };
    let pfad = match (&bild.kopf.ebene, ort) {
        (Ebenenwahl::Oberste, _) => "",
        (Ebenenwahl::Baustein(_), Some(o)) => o.als_str(),
        (Ebenenwahl::Baustein(_), None) => return HashMap::new(),
    };
    liste
        .iter()
        .find(|v| v.pfad.als_str() == pfad)
        .map(|v| {
            v.in_teilen
                .iter()
                .map(|(n, w, e)| (n.to_string(), (w.clone(), e.clone())))
                .collect()
        })
        .unwrap_or_default()
}

fn werte_hier(bild: &Ebenenbild, ort: Option<&TeilPfad>) -> Option<HashMap<usize, Elementwert>> {
    let Some(Ok(liste)) = &bild.werte else {
        return None;
    };
    let pfad = match (&bild.kopf.ebene, ort) {
        (Ebenenwahl::Oberste, _) => "",
        (Ebenenwahl::Baustein(_), Some(o)) => o.als_str(),
        (Ebenenwahl::Baustein(_), None) => return None,
    };
    let v = liste.iter().find(|v| v.pfad.als_str() == pfad)?;
    Some(
        v.werte
            .iter()
            .map(|(nr, w)| (nr.stelle(), w.clone()))
            .collect(),
    )
}

fn wert_text(w: &Elementwert, einheit: &str) -> (&'static str, String) {
    match w {
        Elementwert::Bekannt { wert } => (
            "bekannt",
            wert.parse::<f64>().map_or_else(
                |_| format!("{wert} {einheit}"),
                |x| crate::teile::mit_einheit(x, einheit),
            ),
        ),
        Elementwert::Gesucht { wert: Some(x) } => {
            ("gesucht", crate::teile::mit_einheit(*x, einheit))
        }
        Elementwert::Gesucht { wert: None } => ("gesucht", t!("ohne Wert", "no value").to_owned()),
        Elementwert::Nachweis {
            zustand: Some(z),
            auslastung,
        } => {
            let (klasse, wort) = match z {
                Zustand::Erfuellt => ("erfuellt", t!("erfüllt", "holds")),
                Zustand::Verletzt => ("verletzt", t!("nicht erfüllt", "fails")),
            };
            (
                klasse,
                auslastung.map_or_else(
                    || wort.to_owned(),
                    |a| format!("{wort} · {} %", crate::format::kurz(a * 100.0)),
                ),
            )
        }
        Elementwert::Nachweis { zustand: None, .. } => {
            ("nachweis", t!("nicht bewertet", "not assessed").to_owned())
        }
        Elementwert::ImAusschnitt => ("im-ausschnitt", String::new()),
        Elementwert::Zwischen { wert } => (
            "im-ausschnitt zwischen",
            crate::teile::mit_einheit(*wert, einheit),
        ),
    }
}

/// Wie das Bild die Adresse ändert.
#[derive(Clone)]
struct Steuer {
    datei: Memo<DateiPfad>,
    abfrage: Memo<ParamsMap>,
    navigate: Navigieren,
    /// Adresse in der Vorwahl der Werkbank.
    vorwahl: Option<crate::werkbank::Vorwahlstand>,
}

/// Navigieren des Routers, geteilt.
type Navigieren = std::sync::Arc<dyn Fn(&str, NavigateOptions) + Send + Sync>;

impl Steuer {
    fn adresse(&self, aendern: &[(&'static str, Option<String>)]) -> String {
        let mut q = self.abfrage.get_untracked();
        for (k, v) in aendern {
            q.remove(k);
            if let Some(v) = v {
                q.insert(*k, v.clone());
            }
        }
        self.hin(&self.datei.get_untracked(), &q)
    }

    fn hin(&self, pfad: &DateiPfad, q: &ParamsMap) -> String {
        self.vorwahl.map_or_else(
            || crate::werkbank::datei_adresse(pfad, q),
            |v| v.adresse(pfad, q),
        )
    }

    fn gehe(&self, aendern: &[(&'static str, Option<String>)], ersetzen: bool) {
        let ziel = self.adresse(aendern);
        (self.navigate)(
            &ziel,
            NavigateOptions {
                replace: ersetzen,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    }
}

/// Das Bild der Ebene in der Mitte der Werkbank.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "Bild, Fenster und Schalter teilen dieselben Signale"
)]
pub(crate) fn Ebenenansicht(
    datei: Memo<DateiPfad>,
    ebene: Memo<Option<BausteinName>>,
    ort: Memo<Option<TeilPfad>>,
    wahl: Memo<Option<Wahl>>,
) -> impl IntoView {
    let abfrage = use_query_map();
    let werkstand = use_context::<Werkstand>();
    let bildstand = use_context::<Bildstand>();
    // Die Frage der Adresse; mit `fragebild=aus` zeigt das Bild nur den Aufbau (ohne
    // Rollen und Werte der Frage).
    let fragebild_aus = Memo::new(move |_| abfrage.with(|q| q.get_str("fragebild") == Some("aus")));
    let hat_frage = Memo::new(move |_| {
        abfrage.with(|q| api::frage_aus(&datei.get().modell(), q).sucht_etwas())
    });
    let frage = Memo::new(move |_| {
        if fragebild_aus.get() {
            return None;
        }
        let f: Frage = abfrage.with(|q| api::frage_aus(&datei.get().modell(), q));
        f.sucht_etwas().then_some(f)
    });
    let bloecke_aus = Memo::new(move |_| abfrage.with(|q| q.get_str("bloecke") == Some("aus")));
    let innen_aus = Memo::new(move |_| abfrage.with(|q| q.get_str("innen") == Some("aus")));
    let fenster = RwSignal::new(None::<Kasten>);
    // Mit Fenster: um welches Element es liegen soll (gewählt oder erste gesuchte Größe).
    let um = RwSignal::new(None::<String>);
    // Ohne Frage: der Punkt des Kurzstatus der Teile (leer: der erste Punkt der Datei).
    let punkt = Memo::new(move |_| {
        abfrage.with(|q| q.get_str(PUNKT_SCHLUESSEL).unwrap_or_default().to_owned())
    });
    let bild = Resource::new(
        move || {
            (
                datei.get(),
                ebene.get(),
                frage.get(),
                fenster.get(),
                werkstand.map(|w| w.stand.get()),
                um.get(),
                punkt.get(),
            )
        },
        |(datei, ebene, frage, fenster, _, um, punkt)| {
            let punkt = (frage.is_none() && ebene.is_none()).then(|| PunktName::neu(&punkt));
            api::ebene_holen(EbenenAnfrage {
                datei,
                ebene: ebene.map_or(Ebenenwahl::Oberste, Ebenenwahl::Baustein),
                fenster,
                frage,
                um,
                punkt,
            })
        },
    );
    // Die Sicht, die der Nutzer selbst gewählt hat (verschoben, gezoomt, ▣): Sie bleibt,
    // wenn das Bild mit einer geänderten Frage neu kommt.
    // Mit dem Ursprung der Lage, in dem sie galt: Ein neues Element links oder oben
    // verschiebt die Lage, die Sicht folgt, damit nichts springt.
    let gemerkt = StoredValue::new(None::<(Sicht, (f64, f64))>);
    // Andere Ebene: wieder ganz und ohne Fenster.
    Effect::new(move |_| {
        datei.track();
        ebene.track();
        fenster.set(None);
        um.set(None);
        gemerkt.set_value(None);
    });
    Effect::new(move |_| {
        fenster.track();
        gemerkt.set_value(None);
    });
    // Ziel des Fensters: das gewählte Element, sonst die erste gesuchte Größe.
    let ziel_im_fenster = move || {
        wahl.get_untracked().map(|w| w.als_wert()).or_else(|| {
            frage.with_untracked(|f| {
                f.as_ref().and_then(|f| {
                    f.groessen
                        .iter()
                        .find(|e| matches!(e.rolle, protokoll::Rolle::Gesucht))
                        .map(|e| format!("groesse:{}", e.groesse))
                })
            })
        })
    };
    // Mit Fenster: eine Wahl, die nicht im Fenster liegt, holt das Fenster zu sich.
    Effect::new(move |_| {
        let Some(w) = wahl.get() else {
            return;
        };
        if fenster.get_untracked().is_none() {
            return;
        }
        let drin = bildstand.is_some_and(|s| s.knoten(&w).is_some());
        if !drin {
            um.set(Some(w.als_wert()));
        }
    });
    // Das Bild für Eigenschaften und den Wechsel der Reiter; zu groß: Fenster.
    Effect::new(move |_| {
        if let Some(Ok(Ok(b))) = bild.get() {
            if matches!(b.inhalt, Ebeneninhalt::ZuGross { .. }) && fenster.get_untracked().is_none()
            {
                um.set(ziel_im_fenster());
                fenster.set(Some(ERSTES_FENSTER));
            }
            if let Some(s) = bildstand {
                s.bild.set(Some(b));
            }
        }
    });
    let steuer = Steuer {
        datei,
        abfrage,
        navigate: std::sync::Arc::new(use_navigate()),
        vorwahl: use_context(),
    };
    // Ein Befehl aus dem Bild hat ein neues Element angelegt oder umbenannt: es wählen.
    if let Some(b) = use_context::<crate::zeichnen::Bearbeiten>() {
        let steuer = steuer.clone();
        Effect::new(move |_| {
            // Wünsche an das Gitter (`katalogzeile:…`) bleiben liegen.
            if let Some(w) = b
                .waehle
                .get()
                .filter(|w| !w.starts_with("katalogzeile:") && !w.starts_with("katalogzelle:"))
            {
                b.waehle.set(None);
                // Ein neuer Startwert: in der Frage bekannt mit seinem Wert (die Adresse ist
                // die Quelle der Frage).
                let bekannt = b.neben.try_update(|n| n.startwert_bekannt.take()).flatten();
                match bekannt {
                    Some(eintrag) => {
                        let mut q = steuer.abfrage.get_untracked();
                        q.replace(ELEMENT, w);
                        q.insert("bekannt", eintrag);
                        let ziel = steuer.hin(&steuer.datei.get_untracked(), &q);
                        (steuer.navigate)(
                            &ziel,
                            NavigateOptions {
                                replace: true,
                                scroll: false,
                                ..NavigateOptions::default()
                            },
                        );
                    }
                    None => steuer.gehe(&[(ELEMENT, Some(w))], true),
                }
            }
        });
    }
    let schalter = {
        let steuer = steuer.clone();
        move |schluessel: &'static str, aus: Memo<bool>, text: &'static str| {
            let steuer = steuer.clone();
            view! {
                <label class="schalter">
                    <input
                        type="checkbox"
                        data-schalter=schluessel
                        prop:checked=move || !aus.get()
                        on:change=move |_| {
                            let neu = if aus.get_untracked() { None } else { Some("aus".to_owned()) };
                            steuer.gehe(&[(schluessel, neu)], true);
                        }
                    />
                    {text}
                </label>
            }
        }
    };
    // Die Werkstatt des Symbols liegt außerhalb des Bilds: Sie behält Werkzeug und Wahl,
    // wenn das Bild nach dem Speichern neu kommt.
    let werkstatt_bearbeiten = use_context::<crate::zeichnen::Bearbeiten>();
    let werkstatt_bild = use_context::<Bildstand>();
    let werkstatt_offen = Memo::new(move |_| {
        werkstatt_bearbeiten.is_some_and(|b| b.neben.with(|n| n.symbol_offen))
            && werkstatt_bild.is_some_and(|st| {
                st.bild.with(|b| {
                    b.as_ref()
                        .is_some_and(|b| matches!(b.kopf.ebene, Ebenenwahl::Baustein(_)))
                })
            })
    });
    view! {
        <div class="ebene">
            <Transition fallback=|| view! { <p class="rest">{t!("Lade das Bild der Ebene …", "Loading the level picture …")}</p> }>
                {
                    let steuer = steuer.clone();
                    move || {
                        let steuer = steuer.clone();
                        Suspend::new(async move {
                            match bild.await {
                                Err(f) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                                Ok(Err(f)) => view! { <EbenenFehlerHinweis fehler=f steuer=steuer.clone()/> }.into_any(),
                                Ok(Ok(b)) => view! {
                                    <Ebenenkopf bild=b.clone() ort frage=frage.get_untracked() steuer=steuer.clone()/>
                                    <Inhalt bild=b ort wahl bloecke_aus innen_aus fenster um gemerkt steuer/>
                                }
                                .into_any(),
                            }
                        })
                    }
                }
            </Transition>
            {move || werkstatt_bearbeiten.filter(|_| werkstatt_offen.get()).map(|b| {
                let kopf = move || werkstatt_bild.and_then(|st| st.bild.with(|b| b.as_ref().map(|b| b.kopf.clone())));
                let symbol = Signal::derive(move || kopf().and_then(|k| k.symbol).unwrap_or_default());
                let anschluesse = Signal::derive(move || kopf().map(|k| k.anschluesse).unwrap_or_default());
                let baustein = Signal::derive(move || match kopf().map(|k| k.ebene) {
                    Some(Ebenenwahl::Baustein(n)) => n.to_string(),
                    _ => String::new(),
                });
                let teilname = Signal::derive(move || {
                    kopf()
                        .and_then(|k| k.verwendungen.first().map(|t| t.als_str().rsplit(protokoll::PFAD_TRENNER).next().unwrap_or_default().to_owned()))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| baustein.get().to_lowercase())
                });
                view! {
                    <crate::symbol::SymbolWerkstatt symbol anschluesse baustein teilname
                        setze=Callback::new(move |(s, text): (protokoll::Symbolbild, &'static str)| b.fuehre(Befehl::Symbol(s), text))
                        schliessen=Callback::new(move |()| b.neben.update(|n| n.symbol_offen = false))
                    />
                }
            })}
            <div class="ebene-schalter">
                {schalter("bloecke", bloecke_aus, t!(" Blöcke", " Blocks"))}
                {schalter("innen", innen_aus, t!(" innere Größen", " inner quantities"))}
                {
                    let schalter = schalter.clone();
                    move || hat_frage.get().then(|| {
                        view! { <span title=t!("Rollen und Werte der Frage im Bild zeigen; aus: nur der Aufbau", "Show the question's roles and values in the picture; off: only the structure")>{schalter("fragebild", fragebild_aus, t!(" Frage", " Question"))}</span> }
                    })
                }
            </div>
        </div>
    }
}

/// Pfad der Ebene, Baustein mit Zahl der Verwendungen, Frage und Ort der Werte.
#[component]
fn Ebenenkopf(
    bild: Ebenenbild,
    ort: Memo<Option<TeilPfad>>,
    frage: Option<Frage>,
    steuer: Steuer,
) -> impl IntoView {
    let datei = steuer.datei.get_untracked();
    let modell = datei.modell().to_string();
    let hinweis = crate::antwort::letzter_guter_stand(&bild.rechenstand);
    let ort_jetzt = ort.get_untracked();
    // Pfad: Modell › s1 › s2; jedes Glied öffnet seine Ebene.
    let glieder: Vec<String> = ort_jetzt
        .as_ref()
        .map(|o| {
            o.als_str()
                .split(protokoll::PFAD_TRENNER)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let oben = {
        let steuer = steuer.clone();
        move |_| {
            steuer.gehe(
                &[
                    ("ebene", None),
                    ("ort", None),
                    (ELEMENT, None),
                    ("zeile", None),
                ],
                false,
            );
        }
    };
    let pfad = glieder
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let bis: Vec<&str> = glieder.iter().take(i + 1).map(String::as_str).collect();
            let ziel = TeilPfad::neu(bis.join(&protokoll::PFAD_TRENNER.to_string()));
            let letzter = i + 1 == glieder.len();
            let steuer = steuer.clone();
            let datei = datei.clone();
            let klick = move |_| {
                let ziel = ziel.clone();
                let steuer = steuer.clone();
                let datei = datei.clone();
                leptos::task::spawn_local(async move {
                    if let Some(baustein) = baustein_von(&datei, &ziel).await {
                        steuer.gehe(
                            &[
                                ("ebene", Some(baustein.to_string())),
                                ("ort", Some(ziel.to_string())),
                                (ELEMENT, None),
                                ("zeile", None),
                            ],
                            false,
                        );
                    }
                });
            };
            view! {
                " › "
                {if letzter {
                    view! { <span class="pfad-glied aktuell">{g.clone()}</span> }.into_any()
                } else {
                    view! { <button type="button" class="pfad-glied" on:click=klick>{g.clone()}</button> }.into_any()
                }}
            }
        })
        .collect_view();
    let (titel, wahl_verwendung) = match &bild.kopf.ebene {
        Ebenenwahl::Oberste => (
            t!(
                format!("Oberste Ebene von {modell}"),
                format!("Top level of {modell}")
            ),
            None,
        ),
        Ebenenwahl::Baustein(b) => {
            let zahl = bild.kopf.verwendungen.len();
            let worte = match zahl {
                1 => t!("1 Verwendung", "1 use").to_owned(),
                n => t!(format!("{n} Verwendungen"), format!("{n} uses")),
            };
            let angebot = ort_jetzt.is_none().then(|| {
                let hier = bild.kopf.verwendungen.iter().map(|p| {
                    let href = steuer.adresse(&[("ort", Some(p.to_string()))]);
                    view! { <a href=href class="verwendung">{p.to_string()}</a> " " }
                });
                let fremd = bild
                    .kopf
                    .alle_verwendungen
                    .iter()
                    .filter(|v| v.modell.als_str() != modell.as_str())
                    .filter_map(|v| {
                        let d = DateiPfad::aus_modell(&v.modell).ok()?;
                        let mut q = ParamsMap::new();
                        q.insert("ebene", b.to_string());
                        q.insert("ort", v.pfad.to_string());
                        let href = steuer.hin(&d, &q);
                        Some(view! { <a href=href class="verwendung">{format!("{} › {}", v.modell, v.pfad)}</a> " " })
                    });
                let alle: Vec<AnyView> = hier
                    .map(IntoAny::into_any)
                    .chain(fremd.map(IntoAny::into_any))
                    .collect();
                (!alle.is_empty()).then(|| view! { <span class="verwendungen">{t!("Werte an einer Verwendung: ", "Values at a use: ")} {alle}</span> })
            });
            (
                t!(
                    format!("Baustein {b}, {worte}"),
                    format!("Component {b}, {worte}")
                ),
                angebot.flatten(),
            )
        }
    };
    let werte = match (&bild.werte, frage) {
        (Some(Ok(_)), Some(f)) => {
            let gesucht: Vec<String> = f
                .groessen
                .iter()
                .filter(|e| matches!(e.rolle, protokoll::Rolle::Gesucht))
                .map(|e| e.groesse.to_string())
                .collect();
            let wo = ort_jetzt.as_ref().map_or_else(
                || t!("an der obersten Ebene", "at the top level").to_owned(),
                |o| t!(format!("am Ort {o}"), format!("at location {o}")),
            );
            let zeigt = werte_hier(&bild, ort_jetzt.as_ref()).is_some();
            zeigt.then(|| {
                view! { <span class="werte-von">{t!(format!("Werte der Frage (gesucht {}) {wo}", gesucht.join(", ")), format!("Values of the question (sought {}) {wo}", gesucht.join(", ")))}</span> }
                    .into_any()
            })
        }
        (Some(Err(f)), Some(_)) => {
            // Kurz: der ganze Text steht im Kopf der Antwort und hier beim Überfahren.
            let ganz = t!(format!("Keine Werte: {f}"), format!("No values: {f}"));
            let kurz = if ganz.chars().count() > 120 {
                format!("{} …", ganz.chars().take(118).collect::<String>())
            } else {
                ganz.clone()
            };
            Some(view! { <span class="werte-von fehler" title=ganz>{kurz}</span> }.into_any())
        }
        _ => None,
    };
    view! {
        <div class="ebene-kopf">
            <div class="ebene-pfad">
                <button type="button" class="pfad-glied" on:click=oben>{modell.clone()}</button>
                {pfad}
                <span class="ebene-titel" data-ebene-titel="">{titel}</span>
            </div>
            {wahl_verwendung}
            {werte}
            {hinweis.map(|text| view! { <Meldung art=MeldungArt::Fehler text/> })}
        </div>
    }
}

/// Baustein des Teils am Pfad `ziel`, aus der Übersicht seines Elternteils.
async fn baustein_von(datei: &DateiPfad, ziel: &TeilPfad) -> Option<BausteinName> {
    let eltern = ziel
        .als_str()
        .rsplit_once(protokoll::PFAD_TRENNER)
        .map(|(e, _)| TeilPfad::neu(e));
    let u = api::uebersicht_holen(UebersichtAnfrage {
        datei: datei.clone(),
        unter: eltern,
    })
    .await
    .ok()?
    .ok()?;
    u.teile
        .into_iter()
        .find(|t| &t.pfad == ziel)
        .map(|t| t.baustein)
}

/// Die Lage, die Hinweise für zu große Ebenen und die Sicht.
#[component]
fn Inhalt(
    bild: Ebenenbild,
    ort: Memo<Option<TeilPfad>>,
    wahl: Memo<Option<Wahl>>,
    bloecke_aus: Memo<bool>,
    innen_aus: Memo<bool>,
    fenster: RwSignal<Option<Kasten>>,
    um: RwSignal<Option<String>>,
    gemerkt: StoredValue<Option<(Sicht, (f64, f64))>>,
    steuer: Steuer,
) -> impl IntoView {
    match bild.inhalt.clone() {
        Ebeneninhalt::EbeneZuGross { elemente, grenze } => view! {
            <Meldung art=MeldungArt::Hinweis text=t!(format!("Die Ebene hat {elemente} Elemente, mehr als {grenze}; sie wird nicht gezeichnet."), format!("The level has {elemente} elements, more than {grenze}; it is not drawn."))/>
        }
        .into_any(),
        Ebeneninhalt::ZuGross {
            elemente, grenze, ..
        } => view! {
            <Meldung art=MeldungArt::Hinweis text=t!(format!("Im Ausschnitt stehen {elemente} Elemente, mehr als {grenze}; die Sicht wird kleiner gezeichnet …"), format!("The view holds {elemente} elements, more than {grenze}; the view is drawn smaller …"))/>
        }
        .into_any(),
        Ebeneninhalt::Lage(lage) if lage.knoten.is_empty() && lage.ausserhalb == 0 => {
            let in_fragen = steuer
                .vorwahl
                .is_some_and(|v| v.0.get_untracked() == crate::werkbank::Vorwahl::Fragen);
            let code = {
                let steuer = steuer.clone();
                move |_| steuer.gehe(&[("ansicht", Some("code".to_owned()))], false)
            };
            let bearbeiten = use_context::<crate::zeichnen::Bearbeiten>().filter(|_| !in_fragen);
            let formular = RwSignal::new(false);
            let teil_formular = RwSignal::new(false);
            let einsetzbar = bild.kopf.einsetzbar.clone();
            let hat_einsetzbare = !einsetzbar.is_empty();
            // Eine Bibliotheksdatei: oben nichts, aber Bausteine zum Öffnen.
            let bausteine = bild.kopf.bausteine.clone();
            let mit_bausteinen = !bausteine.is_empty();
            let liste = {
                let steuer = steuer.clone();
                (mit_bausteinen).then(|| {
                    let knoepfe = bausteine
                        .into_iter()
                        .map(|name| {
                            let steuer = steuer.clone();
                            let n = name.to_string();
                            view! {
                                <button type="button" class="baustein-oeffnen" data-baustein=n.clone() on:click=move |_| steuer.gehe(&[("ebene", Some(n.clone())), ("ort", None), (ELEMENT, None), ("zeile", None)], false)>
                                    {t!("Baustein ", "Open component ")}{name.to_string()}{t!(" öffnen", "")}
                                </button>
                            }
                        })
                        .collect_view();
                    view! {
                        <div class="bausteine-der-datei">
                            <Meldung art=MeldungArt::Hinweis text=t!("Diese Datei legt oben nichts an; sie enthält Bausteine. Öffne einen, um ihn im Bild zu bearbeiten.", "This file creates nothing at the top; it contains components. Open one to edit it in the picture.").to_owned()/>
                            <div class="knoepfe">{knoepfe}</div>
                        </div>
                    }
                })
            };
            let text = if mit_bausteinen {
                t!("Oben in dieser Datei steht nichts. Hier lässt sich eine Größe anlegen; die Bausteine sind darüber erreichbar.", "Nothing is at the top of this file. A quantity can be created here; the components are reachable above.")
            } else if bearbeiten.is_some() {
                t!("Die Ebene ist noch leer. Lege die erste Größe an (oder beginne im Code); danach: Doppelklick ins Bild legt weitere an, eine Linie vom Punkt am Rand einer Größe zu einer anderen zieht einen Block.", "The level is still empty. Create the first quantity (or start in code); then: double-click in the picture creates more, a line from the dot at a quantity's edge to another one draws a block.")
            } else {
                t!("Die Ebene ist noch leer. Größen und Blöcke entstehen im Code; das Bild folgt jeder gespeicherten Änderung.", "The level is still empty. Quantities and blocks are written in code; the picture follows every saved change.")
            };
            view! {
                {liste}
                <div class="leer-hinweis">
                    <Meldung art=MeldungArt::Hinweis text=text.to_owned()/>
                    {bearbeiten.map(|_| view! {
                        <button type="button" data-knopf="erste-groesse" on:click=move |_| formular.set(true)>{t!("Erste Größe anlegen", "Create first quantity")}</button>
                    })}
                    {bearbeiten.filter(|_| hat_einsetzbare).map(|_| view! {
                        <button type="button" data-knopf="erstes-teil" on:click=move |_| teil_formular.set(true)>{t!("Erstes Teil einsetzen", "Insert first part")}</button>
                    })}
                    <button type="button" on:click=code>{t!("Im Code beginnen", "Start in code")}</button>
                </div>
                // Eine Ablehnung des ersten Befehls: Die Leiste unten im Bild gibt es noch nicht.
                {bearbeiten.map(|b| move || b.nachricht.get().filter(|n| n.fehler).map(|n| view! {
                    <div class="leer-fehler" data-leer-fehler=""><Meldung art=MeldungArt::Fehler text=n.text/></div>
                }))}
                {move || (formular.get()).then_some(bearbeiten).flatten().map(|b| view! {
                    <div class="erste-groesse"><crate::zeichnen::NeueGroesse links=24.0 oben=120.0
                        anlegen=Callback::new(move |angaben| {
                            b.fuehre(Befehl::GroesseAnlegen { angaben, ort: Some((0, 0)) }, t!("Größe angelegt", "Quantity created"));
                        })
                        schliessen=Callback::new(move |()| formular.set(false))
                    /></div>
                })}
                {move || (teil_formular.get()).then_some(bearbeiten).flatten().map(|b| {
                    let dateien: HashMap<String, Option<DateiPfad>> = einsetzbar
                        .iter()
                        .map(|w| (w.name.to_string(), w.aus.clone()))
                        .collect();
                    view! {
                        <div class="erste-groesse"><crate::zeichnen::TeilWahl links=24.0 oben=120.0 bausteine=einsetzbar.clone()
                            waehle=Callback::new(move |(baustein, gleichnamige): (String, bool)| {
                                let datei = dateien.get(&baustein).cloned().flatten();
                                b.fuehre(
                                    Befehl::TeilAnlegen { baustein, name: String::new(), gleichnamige, ort: Some((0, 0)), datei },
                                    t!("Teil eingesetzt. Doppelklick öffnet seinen Baustein; Platz am Rand ins Leere ziehen führt eine Größe nach außen.", "Part inserted. Double-click opens its component; dragging a place at the edge into empty space leads a quantity outside."),
                                );
                            })
                            schliessen=Callback::new(move |()| teil_formular.set(false))
                        /></div>
                    }
                })}
            }
            .into_any()
        }
        Ebeneninhalt::Lage(lage) => {
            let werte = werte_hier(&bild, ort.get_untracked().as_ref());
            provide_context(TeilWerte(StoredValue::new(teilwerte_hier(
                &bild,
                ort.get_untracked().as_ref(),
            ))));
            provide_context(TeilNachweise(
                StoredValue::new(teilnachweise_hier(&bild, ort.get_untracked().as_ref())),
                bild.werte.is_none(),
            ));
            let ohne_verwendung = bild.bau.ohne_verwendung.clone();
            view! { <Lagebild lage werte wahl bloecke_aus innen_aus fenster um gemerkt steuer ohne_verwendung/> }.into_any()
        }
    }
}

/// Die gezeichnete Lage mit Verschieben, Zoomen, Wahl und Hinweisen.
#[component]
fn Lagebild(
    lage: Ebenenlage,
    werte: Option<HashMap<usize, Elementwert>>,
    wahl: Memo<Option<Wahl>>,
    bloecke_aus: Memo<bool>,
    innen_aus: Memo<bool>,
    fenster: RwSignal<Option<Kasten>>,
    um: RwSignal<Option<String>>,
    gemerkt: StoredValue<Option<(Sicht, (f64, f64))>>,
    steuer: Steuer,
    /// Größen ohne Verwendung (Hinweis vom Bauen): leise Marke beim Bearbeiten.
    ohne_verwendung: Vec<String>,
) -> impl IntoView {
    // Mit Fenster beginnt die Sicht an seiner linken oberen Ecke; eine selbst gewählte
    // Sicht bleibt über ein neues Bild derselben Ebene hinweg.
    let ursprung_jetzt = (lage.ursprung.x, lage.ursprung.y);
    let vorher = gemerkt.get_value().map(|(s, (ux, uy))| Sicht {
        x: s.x + (ux - ursprung_jetzt.0) * s.massstab,
        y: s.y + (uy - ursprung_jetzt.1) * s.massstab,
        ..s
    });
    let sicht = RwSignal::new(vorher.unwrap_or(Sicht {
        x: lage.fenster.map_or(0.0, |f| -f.x),
        y: lage.fenster.map_or(0.0, |f| -f.y),
        massstab: 1.0,
    }));
    // Größe des Felds in Pixeln, für die Übersichtskarte.
    let feldmass = RwSignal::new((0.0_f64, 0.0_f64));
    let mit_frage = werte.is_some();
    // In Fragen trägt die gewählte Größe eine Karte, mit der man die Frage im Bild stellt.
    let in_fragen = steuer
        .vorwahl
        .is_some_and(|v| v.0.get_untracked() == crate::werkbank::Vorwahl::Fragen);
    let karten_knoten = StoredValue::new(
        lage.knoten
            .iter()
            .map(|k| (k.element.clone(), k.kasten))
            .collect::<Vec<_>>(),
    );
    let karten_werte = StoredValue::new(werte.clone().unwrap_or_default());
    let karte_offen = KarteOffen(RwSignal::new(None));
    if in_fragen {
        provide_context(karte_offen);
    }
    let gewaehlt_nr = Memo::new(move |_| {
        let w = wahl.get()?;
        if karte_offen.0.with(|k| k.as_ref() != Some(&w)) {
            return None;
        }
        karten_knoten.with_value(|k| k.iter().position(|(e, _)| Wahl::von(e) == w))
    });
    // Mit einer Frage: welche Knoten in ihr vorkommen (bekannt, gesucht, Nachweis oder im
    // Ausschnitt). Der Rest wird blass.
    // Teile, durch die die Frage läuft (eine ihrer Größen oder Nachweise liegt darin),
    // gehören dazu.
    let frage_namen: Vec<String> = if mit_frage {
        steuer.abfrage.with_untracked(|q| {
            let f = api::frage_aus(&steuer.datei.get_untracked().modell(), q);
            f.groessen
                .iter()
                .map(|e| e.groesse.to_string())
                .chain(f.nachweise.iter().map(ToString::to_string))
                .collect()
        })
    } else {
        Vec::new()
    };
    let ort_hier = steuer
        .abfrage
        .with_untracked(|q| q.get_str("ort").map(str::to_owned));
    let durch_teil = |e: &Ebenenelement| match e {
        Ebenenelement::Teil { name, .. } => {
            let voll = format!(
                "{}{}",
                in_frage_name(ort_hier.as_deref(), name.als_str()),
                protokoll::PFAD_TRENNER
            );
            frage_namen.iter().any(|n| n.starts_with(&voll))
        }
        _ => false,
    };
    let in_frage: std::sync::Arc<Vec<bool>> = std::sync::Arc::new(
        lage.knoten
            .iter()
            .enumerate()
            .map(|(i, k)| {
                werte.as_ref().is_some_and(|w| w.contains_key(&i)) || durch_teil(&k.element)
            })
            .collect(),
    );
    // Mit Frage: Rolle je Knoten, gezählt für die Leiste über dem Bild. Ein Klick auf eine
    // Zahl hebt diese Knoten hervor (`betont`), ein zweiter nimmt es zurück.
    let rollen: Vec<Option<Fragerolle>> = lage
        .knoten
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let blass = mit_frage && !in_frage.get(i).copied().unwrap_or(false);
            Fragerolle::von(&k.element, werte.as_ref().and_then(|w| w.get(&i)), blass)
        })
        .collect();
    let betont = RwSignal::new(None::<Fragerolle>);
    let leiste = mit_frage.then(|| {
        let knoepfe = Fragerolle::ALLE
            .iter()
            .filter_map(|&r| {
                let n = rollen.iter().filter(|x| **x == Some(r)).count();
                (n > 0).then(|| {
                    view! {
                        <button type="button" class=format!("rollenzahl rolle-{}", r.wort()) data-rollenzahl=r.wort()
                            class:an=move || betont.get() == Some(r)
                            title=t!(format!("{}. Klick: im Bild hervorheben", r.erklaerung()), format!("{}. Click: highlight in the picture", r.erklaerung()))
                            on:click=move |_| betont.update(|b| *b = if *b == Some(r) { None } else { Some(r) })>
                            {r.leiste(n)}
                        </button>
                    }
                })
            })
            .collect_view();
        view! { <div class="ebene-rollen" data-ebene-rollen="">{knoepfe}</div> }
    });
    // Mit Frage und Vorschlag von „Bestes“: was seine Marken im Bild bedeuten.
    let vorschlag_legende = {
        let marken = use_context::<crate::bestes::BestesStand>().filter(|_| mit_frage);
        move || {
            let m = marken?;
            let frei = m.variiert.with(|v| !v.is_empty());
            let bindend = m.bindend.with(|b| !b.is_empty());
            (frei || bindend).then(|| {
                view! {
                    <p class="legende ebene-vorschlag" data-ebene-vorschlag="">
                        {t!("Vorschlag: ", "Proposal: ")}
                        {frei.then(|| view! {
                            <svg width="26" height="14" class="variiert"><rect x="1" y="1" width="24" height="12" rx="3"/></svg>
                            {t!(" optimiert (die Suche verändert sie) ", " optimised (the search changes them) ")}
                        })}
                        {bindend.then(|| view! {
                            <svg width="26" height="14" class="bindend"><rect x="1" y="1" width="24" height="12"/></svg>
                            {t!(" bindender Nachweis", " binding check")}
                        })}
                    </p>
                }
            })
        }
    };
    // In Fragen: Schnellwahl unter einer Größe, die nicht in der Frage ist.
    let schnell = (mit_frage && in_fragen).then(|| {
        let s = Schnellwahl(RwSignal::new(None));
        provide_context(s);
        s
    });
    // Was das Einpassen zeigen soll: mit Frage ihre Knoten, sonst alles.
    let fokus_kaesten: StoredValue<Vec<Kasten>> = StoredValue::new(
        lage.knoten
            .iter()
            .enumerate()
            .filter(|(i, _)| !mit_frage || in_frage.get(*i).copied().unwrap_or(false))
            .map(|(_, k)| k.kasten)
            .collect(),
    );
    // Die Ziele der Frage (gesuchte Größen, Nachweise, Teile mit solchen): Passt der Fokus
    // lesbar nicht ins Feld, bleiben sie sichtbar (D1), statt dass die Sicht links beginnt.
    let ziel: Option<Kasten> = if mit_frage {
        let k: Vec<Kasten> = lage
            .knoten
            .iter()
            .enumerate()
            .filter(|(i, k)| {
                matches!(
                    werte.as_ref().and_then(|w| w.get(i)),
                    Some(Elementwert::Gesucht { .. } | Elementwert::Nachweis { .. })
                ) || durch_teil(&k.element)
            })
            .map(|(_, k)| k.kasten)
            .collect();
        umfang(&k)
    } else {
        None
    };
    let fokus = fokus_kaesten.with_value(|k| umfang(k)).unwrap_or(Kasten {
        x: 0.0,
        y: 0.0,
        breite: lage.breite.max(1.0),
        hoehe: lage.hoehe.max(1.0),
    });
    let hinweis = RwSignal::new(None::<Hinweis>);
    let feld = NodeRef::<leptos::html::Div>::new();
    let zug = StoredValue::new(None::<(f64, f64, Sicht)>);
    let gefenstert = fenster.get_untracked().is_some();
    // Bearbeiten im Bild (Scheibe 2): nur in Bauen.
    let bearbeiten = use_context::<crate::zeichnen::Bearbeiten>().filter(|_| !in_fragen);
    let zeichnen = Zeichnen::neu(&lage, gefenstert);
    // Nach „Zu Baustein machen“: liegt das neue Teil auf anderen, rückt es frei.
    if let Some(b) = bearbeiten {
        Effect::new(move |_| {
            let Some(w) = b.neben.with(|n| n.frei_legen.clone()) else {
                return;
            };
            let nr = zeichnen
                .daten
                .with_value(|d| d.iter().position(|k| k.wahl == w));
            if let Some(nr) = nr {
                b.neben.update(|n| n.frei_legen = None);
                zeichnen.lege_frei(nr, b);
            }
        });
    }
    // Die ganze Lage ins Feld einpassen und mittig legen. Solange der Nutzer die Sicht
    // nicht selbst verschoben oder gezoomt hat, passt jede Größenänderung des Felds neu
    // ein; so stimmt das Bild auch, wenn es in einem verborgenen Reiter entstand.
    let angefasst = StoredValue::new(vorher.is_some());
    Effect::new(move |_| {
        let s = sicht.get();
        let _ = gemerkt.try_set_value(
            angefasst
                .try_get_value()
                .unwrap_or(false)
                .then_some((s, ursprung_jetzt)),
        );
    });
    // Einpassen: lesbar, das heißt nie kleiner als [`LESBAR`]; passt der Fokus so nicht
    // ins Feld, beginnt die Sicht links oben an ihm. `ganz` passt alles ein, auch kleiner.
    let einpassen_auf = {
        let ganz_kasten = Kasten {
            x: 0.0,
            y: 0.0,
            breite: lage.breite.max(1.0),
            hoehe: lage.hoehe.max(1.0),
        };
        move |ganz: bool| {
            let Some(f) = feld.get_untracked() else {
                return;
            };
            let r = f.get_bounding_client_rect();
            if r.width() < 1.0 || r.height() < 1.0 {
                return;
            }
            feldmass.set((r.width(), r.height()));
            let k = if ganz { ganz_kasten } else { fokus };
            let rand = 12.0;
            // Beim Bearbeiten liegt oben die Werkzeugleiste: dort keine Knoten.
            let oben = if bearbeiten.is_some() { 46.0 } else { rand };
            let hoch = r.height() - oben - rand;
            let passend = ((r.width() - 2.0 * rand) / k.breite)
                .min(hoch / k.hoehe)
                .clamp(0.05, 1.2);
            let m = if ganz { passend } else { passend.max(LESBAR) };
            let lage_in = |feld: f64, von: f64, mass: f64| {
                if mass * m <= feld - 2.0 * rand {
                    (feld - mass * m) / 2.0 - von * m
                } else {
                    rand - von * m
                }
            };
            let mut x = lage_in(r.width(), k.x, k.breite);
            if !ganz
                && let Some(z) = ziel
                && x + (z.x + z.breite) * m > r.width() - rand
            {
                // Rechts liegen die Ziele außerhalb: so weit schieben, dass sie ganz zu sehen
                // sind, aber ihr linker Rand nicht hinaus.
                x = (r.width() - rand - (z.x + z.breite) * m).max(rand - z.x * m);
            }
            // Senkrecht: mittig auf die Knoten, die waagrecht im Feld liegen. Die Spalten
            // eines Schichtenbilds stehen mittig übereinander; links oben wäre oft leer.
            let links = -x / m;
            let rechts = (r.width() - x) / m;
            let sichtbar: Vec<Kasten> = if ganz {
                Vec::new()
            } else {
                fokus_kaesten.with_value(|alle| {
                    alle.iter()
                        .filter(|b| b.x + b.breite >= links && b.x <= rechts)
                        .copied()
                        .collect()
                })
            };
            let senkrecht = umfang(&sichtbar).unwrap_or(k);
            let y = if senkrecht.hoehe * m <= hoch {
                oben + (hoch - senkrecht.hoehe * m) / 2.0 - senkrecht.y * m
            } else {
                oben + hoch / 2.0 - (senkrecht.y + senkrecht.hoehe / 2.0) * m
            };
            sicht.set(Sicht { x, y, massstab: m });
        }
    };
    let einpassen = move || einpassen_auf(false);
    Effect::new(move |_| {
        use web_sys::wasm_bindgen::JsCast as _;
        use web_sys::wasm_bindgen::closure::Closure;
        if gefenstert {
            return;
        }
        let Some(f) = feld.get() else {
            return;
        };
        let rueckruf = Closure::<dyn FnMut()>::new(move || {
            if angefasst.get_value() {
                if let Some(f) = feld.get_untracked() {
                    let r = f.get_bounding_client_rect();
                    feldmass.set((r.width(), r.height()));
                }
            } else {
                einpassen();
            }
        });
        let Ok(beobachter) = web_sys::ResizeObserver::new(rueckruf.as_ref().unchecked_ref()) else {
            return;
        };
        beobachter.observe(&f);
        let halten = send_wrapper::SendWrapper::new((beobachter, rueckruf));
        on_cleanup(move || {
            let (beobachter, _rueckruf) = halten.take();
            beobachter.disconnect();
        });
    });
    let unsichtbar = {
        let l = lage.clone();
        move |i: usize| -> bool {
            let el = l.knoten.get(i).map(|k| &k.element);
            (bloecke_aus.get() && matches!(el, Some(Ebenenelement::Block(_))))
                || (innen_aus.get() && ist_innen(&l, i))
        }
    };
    // Der gewählte Knoten und seine direkten Nachbarn über Verbindungen.
    let gewaehlt_bei = {
        let wahlen: Vec<Wahl> = lage.knoten.iter().map(|k| Wahl::von(&k.element)).collect();
        Memo::new(move |_| {
            wahl.with(|w| w.as_ref().and_then(|w| wahlen.iter().position(|m| m == w)))
        })
    };
    // Ein gewähltes Element außerhalb der Sicht (etwa aus dem Finder): die Sicht fährt hin.
    // Kommt das Bild nur neu (etwa weil ein Schieber der Frage einen Wert ändert) und
    // bringt die Sicht des Nutzers mit, bleibt sie: Die Wahl ist dieselbe wie vorher.
    {
        let kaesten: Vec<Kasten> = lage.knoten.iter().map(|k| k.kasten).collect();
        let mitgebracht = vorher.is_some();
        Effect::new(move |vorige: Option<Option<usize>>| {
            // Auch nach dem Einhängen des Felds (ein neues Element kommt mit neuem Bild).
            let f = feld.get();
            let jetzt = gewaehlt_bei.get();
            let Some(i) = jetzt else {
                return jetzt;
            };
            if mitgebracht && vorige.is_none_or(|v| v == jetzt) {
                return jetzt;
            }
            let (Some(k), Some(f)) = (kaesten.get(i).copied(), f) else {
                return jetzt;
            };
            let r = f.get_bounding_client_rect();
            if r.width() < 1.0 || r.height() < 1.0 {
                return jetzt;
            }
            // Ohne eigene Sicht erst einpassen (sonst prüfte das die vorläufige Sicht).
            if !angefasst.get_value() {
                einpassen();
            }
            let s = sicht.get_untracked();
            let (x0, y0) = (s.x + k.x * s.massstab, s.y + k.y * s.massstab);
            let (x1, y1) = (x0 + k.breite * s.massstab, y0 + k.hoehe * s.massstab);
            let oben = if bearbeiten.is_some() { 46.0 } else { 0.0 };
            if x0 >= 0.0 && y0 >= oben && x1 <= r.width() && y1 <= r.height() {
                return jetzt;
            }
            let m = s.massstab.max(LESBAR);
            let (cx, cy) = mitte(&k);
            angefasst.set_value(true);
            sicht.set(Sicht {
                x: r.width() / 2.0 - cx * m,
                y: r.height() / 2.0 - cy * m,
                massstab: m,
            });
            jetzt
        });
    }
    let nachbarn: std::sync::Arc<Vec<Vec<usize>>> = {
        let mut n = vec![Vec::new(); lage.knoten.len()];
        for v in &lage.verbindungen {
            let (a, b) = (v.a.stelle(), v.b.stelle());
            if let Some(l) = n.get_mut(a) {
                l.push(b);
            }
            if let Some(l) = n.get_mut(b) {
                l.push(a);
            }
        }
        std::sync::Arc::new(n)
    };
    // Plätze am Rand jedes Teils (der Dienst legt sie auf die Seite ihrer Linie).
    let plaetze: std::sync::Arc<HashMap<usize, Vec<Platz>>> = std::sync::Arc::new(
        lage.knoten
            .iter()
            .enumerate()
            .filter(|(_, k)| !k.plaetze.is_empty())
            .map(|(i, k)| (i, k.plaetze.iter().map(|p| (p.x, p.y, p.links)).collect()))
            .collect(),
    );
    // Der Knoten unter dem Zeiger: seine Linien leuchten (welche Linie wohin führt).
    let ueber = RwSignal::new(None::<usize>);
    let linien = lage
        .verbindungen
        .iter()
        .filter_map(|v| {
            let a = lage.knoten(v.a)?;
            let b = lage.knoten(v.b)?;
            // Übergaben und Teilgrößen enden an ihrem Platz am Rand des Teils; der Weg des
            // Dienstes führt von dort nach außen.
            let (pa, pb) =
                protokoll::platzenden((&a.element, &a.plaetze), (&b.element, &b.plaetze), &v.art);
            let ma = pa.map_or_else(|| mitte(&a.kasten), |p| (p.x, p.y));
            let mb = pb.map_or_else(|| mitte(&b.kasten), |p| (p.x, p.y));
            let mut punkte = vec![ma];
            punkte.extend(v.weg.iter().map(|w| (w.x, w.y)));
            punkte.push(mb);
            let zug: Vec<String> = punkte.iter().map(|(x, y)| format!("{x},{y}")).collect();
            let original = zug.join(" ");
            let versatz = zeichnen.versatz;
            let (na, nb) = (v.a.stelle(), v.b.stelle());
            // Beim Ziehen eines Endes: gerade Linie zwischen den verschobenen Mitten.
            let zug = move || {
                versatz.with(|v| {
                    let (da, db) = (v.get(&na).copied(), v.get(&nb).copied());
                    if da.is_none() && db.is_none() {
                        return original.clone();
                    }
                    let (ax, ay) = da.map_or(ma, |d| (ma.0 + d.0, ma.1 + d.1));
                    let (bx, by) = db.map_or(mb, |d| (mb.0 + d.0, mb.1 + d.1));
                    format!("{ax},{ay} {bx},{by}")
                })
            };
            let klasse = match v.art {
                Verbindungsart::Port | Verbindungsart::Teilgroesse { .. } => "kante",
                Verbindungsart::Wahl | Verbindungsart::Spalte => "kante wahl",
                Verbindungsart::Uebergabe { .. } => "kante uebergabe",
            };
            let (ia, ib) = (v.a.stelle(), v.b.stelle());
            let weg = unsichtbar.clone();
            let beide = in_frage.get(ia).copied().unwrap_or(false)
                && in_frage.get(ib).copied().unwrap_or(false);
            Some(view! {
                <polyline
                    class=klasse
                    class:in-frage=beide
                    class:abseits=mit_frage && !beide
                    points=zug
                    class:weg=move || weg(ia) || weg(ib)
                    class:nah=move || gewaehlt_bei.get().is_some_and(|g| g == ia || g == ib)
                    class:leuchtet=move || ueber.get().is_some_and(|u| u == ia || u == ib)
                />
            })
        })
        .collect_view();
    // Blöcke ausgeblendet: Die Größen eines Blocks hängen direkt aneinander (je Paar eine
    // gerade Linie zwischen den Mitten), damit der Zusammenhang sichtbar bleibt.
    let direkt = {
        let mut paare: std::collections::BTreeMap<(usize, usize), Vec<String>> =
            std::collections::BTreeMap::new();
        for (b, k) in lage.knoten.iter().enumerate() {
            let Ebenenelement::Block(info) = &k.element else {
                continue;
            };
            let mut groessen: Vec<usize> = lage
                .verbindungen
                .iter()
                .filter(|v| {
                    matches!(
                        v.art,
                        Verbindungsart::Port | Verbindungsart::Teilgroesse { .. }
                    )
                })
                .filter_map(|v| {
                    let (x, y) = (v.a.stelle(), v.b.stelle());
                    let andere = if x == b {
                        y
                    } else if y == b {
                        x
                    } else {
                        return None;
                    };
                    // Größen der Ebene und Teile (eine Größe in einem Teil).
                    matches!(
                        lage.knoten.get(andere).map(|k| &k.element),
                        Some(Ebenenelement::Groesse(_) | Ebenenelement::Teil { .. })
                    )
                    .then_some(andere)
                })
                .collect();
            groessen.sort_unstable();
            groessen.dedup();
            for (n, &x) in groessen.iter().enumerate() {
                for &y in groessen.iter().skip(n + 1) {
                    paare.entry((x, y)).or_default().push(info.name.to_string());
                }
            }
        }
        paare
            .into_iter()
            .filter_map(|((ia, ib), bloecke)| {
                let ma = mitte(&lage.knoten.get(ia)?.kasten);
                let mb = mitte(&lage.knoten.get(ib)?.kasten);
                let versatz = zeichnen.versatz;
                let zug = move || {
                    versatz.with(|v| {
                        let (da, db) = (v.get(&ia).copied(), v.get(&ib).copied());
                        let (ax, ay) = da.map_or(ma, |d| (ma.0 + d.0, ma.1 + d.1));
                        let (bx, by) = db.map_or(mb, |d| (mb.0 + d.0, mb.1 + d.1));
                        format!("{ax},{ay} {bx},{by}")
                    })
                };
                let weg = unsichtbar.clone();
                let beide = in_frage.get(ia).copied().unwrap_or(false)
                    && in_frage.get(ib).copied().unwrap_or(false);
                Some(view! {
                    <polyline class="kante direkt" data-direkt="" points=zug
                        class:in-frage=beide
                        class:abseits=mit_frage && !beide
                        class:weg=move || !bloecke_aus.get() || weg(ia) || weg(ib)
                        class:nah=move || gewaehlt_bei.get().is_some_and(|g| g == ia || g == ib)
                        class:leuchtet=move || ueber.get().is_some_and(|u| u == ia || u == ib)>
                        <title>{bloecke.join(", ")}</title>
                    </polyline>
                })
            })
            .collect_view()
    };
    // Knotenpunkte gebündelter Stränge; beim Ziehen laufen die Linien gerade, dann fort.
    let ziehen = zeichnen.versatz;
    let abzweige = lage
        .abzweige
        .iter()
        .map(|a| {
            let klasse = match a.art {
                protokoll::Abzweigart::Uebergabe => "abzweig uebergabe",
                protokoll::Abzweigart::Teilgroesse => "abzweig",
            };
            view! {
                <circle class=klasse class:abseits=mit_frage cx=a.ort.x cy=a.ort.y r="3" class:weg=move || ziehen.with(|v| !v.is_empty())/>
            }
        })
        .collect_view();
    let stummel = lage
        .stummel
        .iter()
        .filter_map(|s| {
            let k = lage.knoten(s.innen)?;
            let innen = s.innen.stelle();
            let (x0, y0) = mitte(&k.kasten);
            let (x1, y1) = mitte(&s.aussen);
            let laenge = (x1 - x0).hypot(y1 - y0).max(1.0);
            let weit = (k.kasten.breite.max(k.kasten.hoehe)) / 2.0 + 30.0;
            Some(view! {
                <line class="stummel" class:nah=move || gewaehlt_bei.get() == Some(innen) x1=x0 y1=y0 x2=x0 + (x1 - x0) / laenge * weit y2=y0 + (y1 - y0) / laenge * weit/>
            })
        })
        .collect_view();
    // Zeiger im Feld in Koordinaten der Lage.
    let lage_von = move |cx: i32, cy: i32| -> Option<(f64, f64)> {
        let f = feld.get_untracked()?;
        let r = f.get_bounding_client_rect();
        let s = sicht.get_untracked();
        Some((
            (f64::from(cx) - r.left() - s.x) / s.massstab,
            (f64::from(cy) - r.top() - s.y) / s.massstab,
        ))
    };
    let greife = bearbeiten.map(|_| {
        Callback::new(move |(nr, ev): (usize, leptos::ev::PointerEvent)| {
            if ev.button() != 0 {
                return;
            }
            ev.stop_propagation();
            let Some(p) = lage_von(ev.client_x(), ev.client_y()) else {
                return;
            };
            let am_anfasser = ev
                .target()
                .and_then(|t| {
                    use web_sys::wasm_bindgen::JsCast as _;
                    t.dyn_into::<web_sys::Element>().ok()
                })
                .is_some_and(|e| e.has_attribute("data-anfasser"));
            let am_platz = ev
                .target()
                .and_then(|t| {
                    use web_sys::wasm_bindgen::JsCast as _;
                    t.dyn_into::<web_sys::Element>().ok()
                })
                .and_then(|e| e.closest("[data-anschluss]").ok().flatten())
                .and_then(|e| e.get_attribute("data-anschluss"));
            if let Some(innen) = am_platz {
                ev.prevent_default();
                zeichnen.gummi_ende.set_value(None);
                zeichnen.griff.set_value(Some(Griff::Platz {
                    teil: nr,
                    innen,
                    start: p,
                }));
                zeichnen.gummi.set(Some((p, p)));
            } else if am_anfasser {
                ev.prevent_default();
                zeichnen.griff.set_value(Some(Griff::Linie { von: nr }));
                zeichnen.gummi.set(Some((zeichnen.mitte(nr), p)));
            } else {
                let gruppe: Vec<usize> = zeichnen.markiert.with_untracked(|m| {
                    if m.contains(&nr) && m.len() > 1 {
                        m.iter().copied().collect()
                    } else {
                        vec![nr]
                    }
                });
                zeichnen.griff.set_value(Some(Griff::Knoten {
                    gruppe,
                    start: p,
                    bewegt: false,
                }));
            }
        })
    });
    // Die gemeinsame Auswahl der Werkbank (Tabelle der Frage, Einfluss, Verlauf …): Ein
    // Klick auf eine Größe oder einen Nachweis wählt sie dort mit.
    let werkbank_auswahl = use_context::<crate::auswahl::Auswahl>();
    let klick = bearbeiten.map(|_| {
        let steuer = steuer.clone();
        Callback::new(
            move |(nr, ev, werkbank): (usize, leptos::ev::MouseEvent, Option<String>)| {
                if zeichnen.gerade_gezogen.get_value() {
                    zeichnen.gerade_gezogen.set_value(false);
                    return;
                }
                if ev.shift_key() || ev.ctrl_key() || ev.meta_key() {
                    zeichnen.markiert.update(|m| {
                        if !m.remove(&nr) {
                            m.insert(nr);
                        }
                    });
                    if let (Some(a), Some(g)) = (
                        werkbank_auswahl,
                        werkbank
                            .as_deref()
                            .and_then(crate::auswahl::Gewaehlt::aus_wert),
                    ) {
                        a.klick(g, true);
                    }
                    return;
                }
                zeichnen.markiert.set(std::iter::once(nr).collect());
                if let Some(w) = zeichnen.wahlwert(nr) {
                    match werkbank {
                        Some(a) => steuer.gehe(
                            &[
                                (ELEMENT, Some(w)),
                                (crate::auswahl::AUSWAHL_SCHLUESSEL, Some(a)),
                            ],
                            true,
                        ),
                        None => steuer.gehe(&[(ELEMENT, Some(w))], true),
                    }
                }
            },
        )
    });
    // Die Wahl in der Adresse (auch aus dem Finder oder dem Code) ist die Mehrfachwahl,
    // solange sie nicht schon darin liegt.
    Effect::new(move |_| match gewaehlt_bei.get() {
        Some(i) if !zeichnen.markiert.with_untracked(|m| m.contains(&i)) => {
            zeichnen.markiert.set(std::iter::once(i).collect());
        }
        None => zeichnen.markiert.set(std::collections::BTreeSet::new()),
        Some(_) => {}
    });
    if let Some(b) = bearbeiten {
        Effect::new(move |_| {
            b.abgelehnt.track();
            zeichnen.versatz.set(HashMap::new());
        });
        // Die Mehrfachwahl für die Eigenschaften.
        Effect::new(move |_| {
            let liste: Vec<String> = zeichnen
                .markiert
                .with(|m| m.iter().filter_map(|i| zeichnen.wahlwert(*i)).collect());
            let _ = b.mehrfach.try_set(liste);
        });
        on_cleanup(move || {
            let _ = b.mehrfach.try_set(Vec::new());
        });
        // Was eine Ablehnung nennt, kommt zur Wahl dazu (sichtbar hervorgehoben).
        Effect::new(move |_| {
            let zeige = b.zeige.get();
            if zeige.is_empty() {
                return;
            }
            let dazu: Vec<usize> = zeichnen.daten.with_value(|d| {
                d.iter()
                    .enumerate()
                    .filter(|(_, k)| zeige.contains(&k.wahl))
                    .map(|(i, _)| i)
                    .collect()
            });
            zeichnen.markiert.update(|m| m.extend(dazu));
        });
    }
    let in_frage_knoten = in_frage.clone();
    let plaetze_knoten = plaetze.clone();
    let knoten = lage
        .knoten
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let wert = werte.as_ref().and_then(|w| w.get(&i)).cloned();
            let weg = unsichtbar.clone();
            let nachbarn = nachbarn.clone();
            let nah = Signal::derive(move || {
                gewaehlt_bei
                    .get()
                    .is_some_and(|g| g != i && nachbarn.get(g).is_some_and(|l| l.contains(&i)))
            });
            let durch = in_frage_knoten.get(i).copied().unwrap_or(false);
            let blass = mit_frage && !durch;
            let unverwendet = matches!(&k.element, Ebenenelement::Groesse(g) if ohne_verwendung.iter().any(|n| n == g.name.als_str()));
            // Ein Teil, durch das die Frage läuft, ist hervorgehoben.
            let wert = wert.or_else(|| {
                (durch && matches!(k.element, Ebenenelement::Teil { .. }))
                    .then_some(Elementwert::ImAusschnitt)
            });
            view! {
                <Knotenbild knoten=k.clone() wert blass wahl sicht feldmass hinweis steuer=steuer.clone() weg=Signal::derive(move || weg(i)) nah
                    nr=i
                    versatz=Signal::derive(move || zeichnen.versatz.with(|v| v.get(&i).copied().unwrap_or((0.0, 0.0))))
                    markiert=Signal::derive(move || zeichnen.markiert.with(|m| m.len() > 1 && m.contains(&i)))
                    greife
                    klick
                    plaetze=plaetze_knoten.get(&i).cloned().unwrap_or_default()
                    ohne_verwendung=unverwendet
                />
            }
        })
        .collect_view();
    // Verschieben mit dem Zeiger auf dem Hintergrund, Zoomen mit dem Rad um den Zeiger.
    let fassen = move |ev: leptos::ev::PointerEvent| {
        if ev.button() != 0 {
            return;
        }
        let ziel_ist_grund = ev
            .target()
            .and_then(|t| {
                use web_sys::wasm_bindgen::JsCast as _;
                t.dyn_into::<web_sys::Element>().ok()
            })
            .is_some_and(|e| e.class_list().contains("grund"));
        if ziel_ist_grund && bearbeiten.is_some() && ev.shift_key() {
            if let Some(p) = lage_von(ev.client_x(), ev.client_y()) {
                zeichnen.griff.set_value(Some(Griff::Rahmen { start: p }));
            }
            return;
        }
        if ziel_ist_grund {
            angefasst.set_value(true);
            zug.set_value(Some((
                f64::from(ev.client_x()),
                f64::from(ev.client_y()),
                sicht.get_untracked(),
            )));
        }
    };
    let ziehen = move |ev: leptos::ev::PointerEvent| {
        if zeichnen.griff.with_value(Option::is_some) {
            if let Some(p) = lage_von(ev.client_x(), ev.client_y()) {
                zeichnen.bewege(p, sicht.get_untracked().massstab);
            }
            return;
        }
        if let Some((x0, y0, s)) = zug.get_value() {
            sicht.set(Sicht {
                x: s.x + f64::from(ev.client_x()) - x0,
                y: s.y + f64::from(ev.client_y()) - y0,
                massstab: s.massstab,
            });
        }
    };
    let neues_fenster = move || {
        if fenster.get_untracked().is_none() {
            return;
        }
        if let Some(f) = feld.get_untracked() {
            let r = f.get_bounding_client_rect();
            let s = sicht.get_untracked();
            um.set(None);
            fenster.set(Some(Kasten {
                x: (-s.x / s.massstab).max(0.0),
                y: (-s.y / s.massstab).max(0.0),
                breite: r.width() / s.massstab,
                hoehe: r.height() / s.massstab,
            }));
        }
    };
    let loslassen = move |ev: leptos::ev::PointerEvent| {
        if let (Some(b), Some(griff)) = (
            bearbeiten,
            zeichnen.griff.try_update_value(Option::take).flatten(),
        ) {
            zeichnen.lasse_los(griff, &ev, b);
            return;
        }
        if zug.get_value().is_some() {
            zug.set_value(None);
            neues_fenster();
        }
    };
    Effect::new(move |_| {
        let hoerer = [
            window_event_listener(leptos::ev::pointermove, ziehen),
            window_event_listener(leptos::ev::pointerup, loslassen),
        ];
        on_cleanup(move || {
            for h in hoerer {
                h.remove();
            }
        });
    });
    let rad = move |ev: leptos::ev::WheelEvent| {
        ev.prevent_default();
        let Some(f) = feld.get_untracked() else {
            return;
        };
        let r = f.get_bounding_client_rect();
        let (px, py) = (
            f64::from(ev.client_x()) - r.left(),
            f64::from(ev.client_y()) - r.top(),
        );
        angefasst.set_value(true);
        let s = sicht.get_untracked();
        let faktor = (-ev.delta_y() * 0.0015).exp();
        let m = (s.massstab * faktor).clamp(0.05, 4.0);
        let k = m / s.massstab;
        sicht.set(Sicht {
            x: px - (px - s.x) * k,
            y: py - (py - s.y) * k,
            massstab: m,
        });
    };
    let zoom = move |faktor: f64| {
        move |_| {
            angefasst.set_value(true);
            let s = sicht.get_untracked();
            sicht.set(Sicht {
                massstab: (s.massstab * faktor).clamp(0.05, 4.0),
                ..s
            });
        }
    };
    // Doppelklick auf den Hintergrund: neue Größe dort.
    let doppelklick = move |ev: leptos::ev::MouseEvent| {
        if bearbeiten.is_none() {
            return;
        }
        let grund = ev
            .target()
            .and_then(|t| {
                use web_sys::wasm_bindgen::JsCast as _;
                t.dyn_into::<web_sys::Element>().ok()
            })
            .is_some_and(|e| e.class_list().contains("grund"));
        if grund && let Some(p) = lage_von(ev.client_x(), ev.client_y()) {
            zeichnen.neu_an.set(Some(p));
        }
    };
    // Letzte Zeigerstelle im Feld (Lagekoordinaten): dort entsteht eine Größe per Taste N.
    let zeiger = StoredValue::new(None::<(f64, f64)>);
    let zeiger_merken = move |ev: leptos::ev::PointerEvent| {
        use web_sys::wasm_bindgen::JsCast as _;
        zeiger.set_value(lage_von(ev.client_x(), ev.client_y()));
        let nr = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|e| e.closest("g.knoten[data-nr]").ok().flatten())
            .and_then(|e| e.get_attribute("data-nr"))
            .and_then(|n| n.parse::<usize>().ok());
        if ueber.get_untracked() != nr {
            ueber.set(nr);
        }
    };
    // Ein freier Platz für eine neue Größe nahe `p`.
    let frei_fuer_groesse = move |p: (f64, f64)| zeichnen.freier_platz_fuer(p, 70.0, 22.0);
    // Mitte der Sicht in der Lage: dort entsteht eine Größe per Knopf oder Taste N.
    let mitte_der_sicht = move || {
        let s = sicht.get_untracked();
        let (w, h) = feldmass.get_untracked();
        ((w / 2.0 - s.x) / s.massstab, (h / 3.0 - s.y) / s.massstab)
    };
    let block_aus_wahl = move || {
        let Some(b) = bearbeiten else {
            return;
        };
        let (namen, mitte) = zeichnen.gewaehlte_groessen();
        if namen.len() < 2 {
            // Ohne Wahl (oder mit einer Größe) ein Block mit freier Formel, etwa
            // `A = area(Profil)`: in der Mitte der Sicht oder neben der gewählten Größe.
            let nahe = if namen.is_empty() {
                mitte_der_sicht()
            } else {
                (mitte.0 + 90.0, mitte.1)
            };
            zeichnen
                .formel_an
                .set(Some((zeichnen.freier_platz(nahe), namen)));
            return;
        }
        // Neben die Größen, aber nicht auf andere Knoten.
        let ort = zeichnen.freier_platz((mitte.0 + 90.0, mitte.1));
        zeichnen.block_zwischen(namen, ort, b);
    };
    // Die gewählten Elemente in einen neuen Baustein; an ihrer Stelle ein Teil (Strg+G, „+ Teil“
    // mit Auswahl, Knopf „Zu Baustein“). Erst eine Vorschau mit dem Namen zum Ändern.
    let baustein_aus_wahl = move || {
        let Some(b) = bearbeiten else {
            return;
        };
        let elemente: Vec<String> = zeichnen
            .markiert
            .get_untracked()
            .iter()
            .filter_map(|i| zeichnen.wahlwert(*i))
            .collect();
        if elemente.is_empty() {
            b.melde(
                t!("Für einen neuen Baustein erst Größen und Blöcke wählen (Umschalt+Klick oder Rahmen ziehen).", "For a new component first select quantities and blocks (Shift+click or drag a frame)."),
                false,
            );
            return;
        }
        zeichnen.teil_an.set(None);
        b.pruefe(
            Befehl::Zusammenfassen {
                elemente,
                baustein: String::new(),
                teil: String::new(),
            },
            zu_baustein(),
        );
    };
    let entferne_wahl = {
        let steuer = steuer.clone();
        move || {
            let Some(b) = bearbeiten else {
                return;
            };
            let namen: Vec<String> = zeichnen
                .markiert
                .get_untracked()
                .iter()
                .filter_map(|i| zeichnen.wahlwert(*i))
                .collect();
            if namen.is_empty() {
                return;
            }
            let text = if namen.len() == 1 {
                t!(
                    "Entfernt (Strg+Z holt es zurück)",
                    "Removed (Ctrl+Z brings it back)"
                )
                .to_owned()
            } else {
                t!(
                    format!("{} Elemente entfernt (Strg+Z holt sie zurück)", namen.len()),
                    format!("{} elements removed (Ctrl+Z brings them back)", namen.len())
                )
            };
            b.fuehre(Befehl::Entfernen(namen), &text);
            steuer.gehe(&[(ELEMENT, None)], true);
        }
    };
    if let Some(b) = bearbeiten {
        let entferne_wahl = entferne_wahl.clone();
        let taste = move |ev: leptos::ev::KeyboardEvent| {
            if crate::zeichnen::in_eingabe(&ev) {
                return;
            }
            // Nur, wenn das Bild zu sehen ist (nicht hinter dem Reiter Code).
            let sichtbar = feld
                .get_untracked()
                .is_some_and(|f| f.get_client_rects().length() > 0);
            if !sichtbar {
                return;
            }
            let strg = ev.ctrl_key() || ev.meta_key();
            match ev.key().as_str() {
                "z" | "Z" if strg && !ev.shift_key() => {
                    ev.prevent_default();
                    b.rueckgaengig();
                }
                "z" | "Z" | "y" | "Y" if strg => {
                    ev.prevent_default();
                    b.wiederholen();
                }
                "Delete" | "Backspace" if !strg => {
                    ev.prevent_default();
                    entferne_wahl();
                }
                "n" | "N" if !strg && !ev.alt_key() => {
                    ev.prevent_default();
                    let p = zeiger.get_value().unwrap_or_else(mitte_der_sicht);
                    zeichnen.neu_an.set(Some(frei_fuer_groesse(p)));
                }
                "g" | "G" if strg && !ev.alt_key() && !ev.shift_key() => {
                    ev.prevent_default();
                    baustein_aus_wahl();
                }
                "b" | "B" if !strg && !ev.alt_key() => {
                    ev.prevent_default();
                    block_aus_wahl();
                }
                "t" | "T" if !strg && !ev.alt_key() => {
                    ev.prevent_default();
                    let p = zeiger.get_value().unwrap_or_else(mitte_der_sicht);
                    zeichnen.neu_an.set(None);
                    zeichnen
                        .teil_an
                        .set(Some(zeichnen.freier_platz_fuer(p, 90.0, 40.0)));
                }
                "Escape" => {
                    zeichnen.neu_an.set(None);
                    zeichnen.teil_an.set(None);
                    zeichnen.griff.set_value(None);
                    zeichnen.gummi.set(None);
                    zeichnen.rahmen.set(None);
                    zeichnen.markiert.set(std::collections::BTreeSet::new());
                }
                _ => {}
            }
        };
        Effect::new(move |_| {
            let h = window_event_listener(leptos::ev::keydown, taste.clone());
            on_cleanup(move || h.remove());
        });
    }
    let nachbarn_aufraeumen = nachbarn.clone();
    let werkzeugleiste = bearbeiten.map(|b| {
        let entferne_wahl = entferne_wahl.clone();
        let fest = zeichnen.daten.with_value(|d| d.iter().any(|k| k.fest));
        let groessen_gewaehlt = move || {
            zeichnen.markiert.with(|m| {
                zeichnen.daten.with_value(|d| {
                    m.iter()
                        .filter(|i| d.get(**i).is_some_and(|k| k.art == Knotenart::Groesse))
                        .count()
                })
            })
        };
        view! {
            <div class="ebene-werkzeug" on:pointerdown=|ev| ev.stop_propagation() on:dblclick=|ev| ev.stop_propagation()>
                <button type="button" data-werkzeug="groesse" title=t!("Neue Größe (Taste N, oder Doppelklick auf eine freie Stelle)", "New quantity (key N, or double-click on a free spot)") on:click=move |_| { zeichnen.neu_lauf.set(false); zeichnen.neu_an.set(Some(frei_fuer_groesse(mitte_der_sicht()))); }>{t!("+ Größe", "+ Quantity")}</button>
                <button type="button" data-werkzeug="laufgroesse" title=t!("Neue Laufgröße (Domain): Zeit t, Ort x … mit Grenzen von..bis. Größen können dann als Verlauf über ihr angelegt werden.", "New domain: time t, position x … with bounds from..to. Quantities can then be created as a field over it.") on:click=move |_| { zeichnen.neu_lauf.set(true); zeichnen.neu_an.set(Some(frei_fuer_groesse(mitte_der_sicht()))); }>{t!("+ Laufgröße", "+ Domain")}</button>
                <button type="button" data-werkzeug="teil" title=t!("Neues Teil eines Bausteins (Taste T)", "New part of a component (key T)") on:click=move |_| { zeichnen.neu_an.set(None); zeichnen.neu_lauf.set(false); zeichnen.teil_an.set(Some(zeichnen.freier_platz_fuer(mitte_der_sicht(), 90.0, 40.0))); }>{t!("+ Teil", "+ Part")}</button>
                <button type="button" data-werkzeug="zu-baustein" title=t!("Die gewählten Größen und Blöcke wandern in einen neuen Baustein; an ihrer Stelle steht ein Teil, Verbindungen nach außen werden Anschlüsse. Erst kommt eine Vorschau (Strg+G).", "The selected quantities and blocks move into a new component; a part takes their place, connections to the outside become ports. A preview comes first (Ctrl+G).") prop:disabled=move || zeichnen.markiert.with(std::collections::BTreeSet::is_empty) on:click=move |_| baustein_aus_wahl()>{t!("Zu Baustein", "To component")}</button>
                <button type="button" data-werkzeug="block" title=t!("Neuer Block (Taste B): ohne Wahl mit einer Formel wie A = area(Profil); aus zwei oder mehr gewählten Größen eine Abhängigkeit. Oder: vom Punkt am Rand einer Größe eine Linie zur anderen ziehen.", "New block (key B): without a selection with a formula like A = area(Profile); from two or more selected quantities a dependency. Or: drag a line from the dot at a quantity's edge to another.") on:click=move |_| block_aus_wahl()>"+ Block"</button>
                <button type="button" data-werkzeug="auswahl"
                    title=move || { if groessen_gewaehlt() > 0 { t!("Katalog mit den gewählten Größen als Spalten: je Zeile ein Satz Werte, z. B. Normteile oder Werkstoffe. Rechts die Zeilen eintragen.", "Catalog with the selected quantities as columns: one set of values per row, e.g. standard parts or materials. Enter the rows on the right.") } else { t!("Neue Auswahl: eine Größe ohne Zahl, ihr Wert ist einer ihrer Zeilennamen. Mit gewählten Größen wird es ein Katalog.", "New choice: a quantity without a number, its value is one of its row names. With selected quantities it becomes a catalog.") } }
                    on:click=move |_| {
                        let (spalten, _) = zeichnen.gewaehlte_groessen();
                        let katalog = !spalten.is_empty();
                        b.fuehre(
                            zeichnen.mit_festhalten(Befehl::Katalog(protokoll::Katalogaenderung::Neu { name: String::new(), spalten })),
                            if katalog { t!("Katalog angelegt: rechts die Zeilen eintragen (Strg+Z holt es zurück)", "Catalog created: enter the rows on the right (Ctrl+Z brings it back)") } else { t!("Auswahl angelegt: rechts Name und Zeilen eintragen (Strg+Z holt es zurück)", "Choice created: enter name and rows on the right (Ctrl+Z brings it back)") },
                        );
                    }>{move || if groessen_gewaehlt() > 0 { t!("+ Katalog", "+ Catalog") } else { t!("+ Auswahl", "+ Choice") }}</button>
                {move || (!b.im_baustein_gebunden()).then(|| view! {
                    <button type="button" data-werkzeug="skizze" title=t!("Neue Skizze: ebene Geometrie mit Bedingungen; Maße, Abstände, Koordinaten und Flächenwerte stehen dem Modell zur Verfügung. Doppelklick auf den Knoten öffnet sie", "New sketch: planar geometry with constraints; dimensions, distances, coordinates and area values are available to the model. Double-click the node to open it") on:click=move |_| b.fuehre(Befehl::WerkzeugAnlegen { art: protokoll::Werkzeugart::Skizze, name: t!("Skizze", "Sketch").to_owned() }, t!("Skizze angelegt (Doppelklick öffnet sie)", "Sketch created (double-click opens it)"))>{t!("+ Skizze", "+ Sketch")}</button>
                })}
                <button type="button" data-werkzeug="entfernen" title=t!("Gewählte entfernen (Entf)", "Remove selected (Del)") prop:disabled=move || zeichnen.markiert.with(std::collections::BTreeSet::is_empty) on:click=move |_| entferne_wahl()>{t!("Entfernen", "Remove")}</button>
                <span class="trenner"></span>
                <button type="button" data-werkzeug="zurueck" title=t!("Rückgängig (Strg+Z)", "Undo (Ctrl+Z)") prop:disabled=move || !b.kann_zurueck() on:click=move |_| b.rueckgaengig()>"↶"</button>
                <button type="button" data-werkzeug="vor" title=t!("Wiederholen (Strg+Umschalt+Z)", "Redo (Ctrl+Shift+Z)") prop:disabled=move || !b.kann_vor() on:click=move |_| b.wiederholen()>"↷"</button>
                <span class="trenner"></span>
                <button type="button" data-werkzeug="aufraeumen" title=t!("Überschneidungen lösen und ferne Blöcke zu ihren Größen holen; die übrige Lage bleibt", "Resolve overlaps and bring distant blocks to their quantities; the rest of the layout stays") on:click={
                    let nachbarn = nachbarn_aufraeumen.clone();
                    move |_| zeichnen.aufraeumen(b, &nachbarn)
                }>{t!("Aufräumen", "Tidy up")}</button>
                {move || b.im_baustein_gebunden().then(|| view! {
                    <button type="button" data-werkzeug="symbol" title=t!("Das Symbol des Bausteins zeichnen: so erscheinen seine Teile im Bild", "Draw the component's symbol: this is how its parts appear in the picture") class:aktiv=move || b.neben.with(|n| n.symbol_offen) on:click=move |_| b.neben.update(|n| n.symbol_offen = !n.symbol_offen)>"Symbol …"</button>
                })}
                {fest.then(|| view! {
                    <button type="button" data-werkzeug="anordnen" title=t!("Die Lage im Text löschen: der Server ordnet wieder selbst an (Strg+Z holt sie zurück)", "Delete the layout in the text: the server arranges again by itself (Ctrl+Z brings it back)") on:click=move |_| b.fuehre(Befehl::NeuAnordnen, t!("Neu angeordnet (Strg+Z holt die Lage zurück)", "Rearranged (Ctrl+Z brings the layout back)"))>{t!("Lage verwerfen, neu anordnen", "Discard layout, rearrange")}</button>
                })}
                <span class="werkzeug-stand" class:sichtbar=move || b.laeuft.get()>{t!("speichert …", "saving …")}</span>
            </div>
            {move || b.nachricht.get().map(|n| view! {
                <div class="ebene-nachricht" class:fehler=n.fehler role="status" on:pointerdown=|ev| ev.stop_propagation()>
                    <span>{n.text}</span>
                    {n.vorschlaege.into_iter().map(|v| {
                        let befehl = v.befehl.clone();
                        let klick = move |_| match crate::zeichnen::anlegen_vorschlag(&befehl) {
                            Some(dann) => {
                                b.nachricht.set(None);
                                b.anlegen_dann.set(Some(dann));
                            }
                            None => b.fuehre(befehl.clone(), t!("Erledigt (Strg+Z holt es zurück)", "Done (Ctrl+Z brings it back)")),
                        };
                        view! {
                            <button type="button" class="vorschlag" data-vorschlag=v.text.clone() on:click=klick>{v.text.clone()}</button>
                        }
                    }).collect_view()}
                    <button type="button" title=t!("schließen", "close") on:click=move |_| b.nachricht.set(None)>"×"</button>
                </div>
            })}
            {move || b.vorschau.get().map(|v| {
                let name_feld = match &v.befehl {
                    Befehl::Zusammenfassen { elemente, baustein, .. } => {
                        let elemente = elemente.clone();
                        // Vorbelegt mit dem Namen, den der Server gewählt hat; beim Hineinklicken
                        // markiert, damit Tippen ihn ersetzt.
                        let wert = if baustein.trim().is_empty() {
                            v.name.clone().unwrap_or_default()
                        } else {
                            baustein.clone()
                        };
                        Some(view! {
                            <label class="eigenschaft-feld"><span>{t!("Name des Bausteins", "Name of the component")}</span>
                                <input type="text" data-feld="baustein-name" placeholder=t!("frei gewählt", "chosen freely") prop:value=wert
                                    on:focus=|ev| {
                                        use web_sys::wasm_bindgen::JsCast as _;
                                        if let Some(feld) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                            feld.select();
                                        }
                                    }
                                    on:change=move |ev| {
                                        b.pruefe(
                                            Befehl::Zusammenfassen {
                                                elemente: elemente.clone(),
                                                baustein: event_target_value(&ev),
                                                teil: String::new(),
                                            },
                                            zu_baustein(),
                                        );
                                    }/>
                            </label>
                        })
                    }
                    _ => None,
                };
                let titel = match &v.befehl {
                    Befehl::Aufloesen { .. } => t!("Teil auflösen?", "Dissolve part?"),
                    _ => t!("Zu Baustein machen?", "Make component?"),
                };
                view! {
                    <div class="ebene-vorschau" data-vorschau role="dialog" on:pointerdown=|ev| ev.stop_propagation()>
                        <p><strong>{titel}</strong></p>
                        <p data-vorschau-text>{v.text.clone()}</p>
                        {name_feld}
                        <p>
                            <button type="button" data-knopf="vorschau-ja" on:click=move |_| b.vorschau_ausfuehren()>{t!("Ausführen", "Execute")}</button>
                            " "
                            <button type="button" data-knopf="vorschau-nein" on:click=move |_| b.vorschau.set(None)>{t!("Abbrechen", "Cancel")}</button>
                        </p>
                    </div>
                }
            })}
            <p class="ebene-tipp">{t!("Doppelklick: neue Größe · T: neues Teil · Strg+G: Auswahl zu Baustein · Punkt am Rand ziehen: verbinden · Platz am Teil ziehen: übergeben · Ziehen: verschieben · Umschalt: mehrere wählen · Entf · Strg+Z", "Double-click: new quantity · T: new part · Ctrl+G: selection to component · drag edge dot: connect · drag place at part: hand over · drag: move · Shift: select several · Del · Ctrl+Z")}</p>
        }
    });
    let ausserhalb = lage.ausserhalb;
    let legende = legende(&lage);
    // Übersichtskarte, sobald die Sicht nicht alles zeigt (nicht bei einem Fenster einer
    // großen Ebene: dort kennt der Browser nur das Fenster).
    let karte = (!gefenstert).then(|| {
        let (lb, lh) = (lage.breite.max(1.0), lage.hoehe.max(1.0));
        let km = KARTE_BREITE / lb;
        let kh = (lh * km).clamp(30.0, 160.0);
        let km = km.min(kh / lh);
        let kaesten = lage
            .knoten
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let hell = mit_frage && !in_frage.get(i).copied().unwrap_or(false);
                view! {
                    <rect class="karte-kasten" class:abseits=hell x=k.kasten.x * km y=k.kasten.y * km width=(k.kasten.breite * km).max(1.0) height=(k.kasten.hoehe * km).max(1.0)/>
                }
            })
            .collect_view();
        let sichtbar_ganz = move || {
            let s = sicht.get();
            let (w, h) = feldmass.get();
            // Im schmalen Feld verdeckte die Karte zu viel.
            (w > 0.0 && (w < 420.0 || h < 260.0))
                || w > 0.0
                && s.x >= -1.0
                && s.y >= -1.0
                && s.x + lb * s.massstab <= w + 1.0
                && s.y + lh * s.massstab <= h + 1.0
        };
        let rahmen = move || {
            let s = sicht.get();
            let (w, h) = feldmass.get();
            let x = (-s.x / s.massstab) * km;
            let y = (-s.y / s.massstab) * km;
            format!(
                "x: {x:.1}px; y: {y:.1}px; width: {:.1}px; height: {:.1}px;",
                w / s.massstab * km,
                h / s.massstab * km
            )
        };
        // Klick oder Ziehen auf der Karte legt die Mitte der Sicht dorthin.
        let karte_zug = StoredValue::new(false);
        let hin = move |ev: &leptos::ev::PointerEvent| {
            use web_sys::wasm_bindgen::JsCast as _;
            let Some(el) = ev
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            else {
                return;
            };
            let r = el.get_bounding_client_rect();
            let lx = (f64::from(ev.client_x()) - r.left()) / km;
            let ly = (f64::from(ev.client_y()) - r.top()) / km;
            let (w, h) = feldmass.get_untracked();
            angefasst.set_value(true);
            let s = sicht.get_untracked();
            sicht.set(Sicht {
                x: w / 2.0 - lx * s.massstab,
                y: h / 2.0 - ly * s.massstab,
                massstab: s.massstab,
            });
        };
        view! {
            <svg
                class="ebene-karte"
                class:verborgen=sichtbar_ganz
                width=KARTE_BREITE.min(lb * km)
                height=lh * km
                on:pointerdown=move |ev| { ev.stop_propagation(); karte_zug.set_value(true); hin(&ev); }
                on:pointermove=move |ev| if karte_zug.get_value() { hin(&ev); }
                on:pointerup=move |_| karte_zug.set_value(false)
                on:pointerleave=move |_| karte_zug.set_value(false)
            >
                <title>{t!("Übersicht: Klick oder Ziehen verschiebt die Sicht", "Overview: click or drag moves the view")}</title>
                {kaesten}
                <rect class="karte-sicht" style=rahmen/>
            </svg>
        }
    });
    let schnell_abfrage = steuer.abfrage;
    view! {
        {leiste}
        {vorschlag_legende}
        <div class="ebene-feld" class:bearbeitbar=bearbeiten.is_some() node_ref=feld on:pointerdown=fassen on:pointermove=zeiger_merken on:pointerleave=move |_| { zeiger.set_value(None); ueber.set(None); } on:wheel=rad on:dblclick=doppelklick>
            <svg
                class="bild ebene-svg"
                class:mit-frage=mit_frage
                data-betont=move || betont.get().map(Fragerolle::wort)
                class:ohne-schrift=move || sicht.get().massstab < OHNE_SCHRIFT
                width="100%"
                height="100%"
            >
                <rect class="grund" x="0" y="0" width="100%" height="100%"/>
                <g transform=move || { let s = sicht.get(); format!("translate({} {}) scale({})", s.x, s.y, s.massstab) }>
                    {linien}
                    {direkt}
                    {abzweige}
                    {stummel}
                    {knoten}
                    {move || zeichnen.gummi.get().map(|((x1, y1), (x2, y2))| view! { <line class="gummi" x1=x1 y1=y1 x2=x2 y2=y2/> })}
                    {move || zeichnen.rahmen.get().map(|r| view! { <rect class="gummi-rahmen" x=r.x y=r.y width=r.breite height=r.hoehe/> })}
                </g>
            </svg>
            {werkzeugleiste}
            {move || {
                let b = bearbeiten?;
                let (zeichen, dann) = b.anlegen_dann.get()?;
                let (w, h) = feldmass.get_untracked();
                // Größen, die derselbe Schritt schon anlegt (mehrere fehlten), sind noch nicht
                // im Bild: ihren Platz meiden.
                let weitere: Vec<(f64, f64)> = dann
                    .iter()
                    .filter_map(|b| match b {
                        // Auch den Block meiden, der danach entsteht (etwa A = area(Profil)).
                        Befehl::GroesseAnlegen { ort: Some((x, y)), .. }
                        | Befehl::FormelblockAnlegen { ort: Some((x, y)), .. } => Some((
                            f64::from(*x) + zeichnen.ursprung.0,
                            f64::from(*y) + zeichnen.ursprung.1,
                        )),
                        _ => None,
                    })
                    .collect();
                let p = zeichnen.freier_platz_neben(mitte_der_sicht(), 70.0, 22.0, &weitere);
                Some(view! {
                    <crate::zeichnen::NeueGroesse links=((w - 260.0) / 2.0).max(0.0) oben=((h - 220.0) / 2.0).max(0.0) zeichen
                        anlegen=Callback::new(move |angaben| {
                            // Flach: Lage festhalten, Größe anlegen, dann der Rest.
                            let orte = zeichnen.orte(&[]);
                            let mut alle = Vec::new();
                            if !orte.is_empty() {
                                alle.push(Befehl::Lage(orte));
                            }
                            alle.push(Befehl::GroesseAnlegen { angaben, ort: Some(zeichnen.ort(p)) });
                            alle.extend(dann.iter().cloned());
                            b.fuehre(Befehl::Mehrere(alle), t!("Größe angelegt und Formel gesetzt", "Quantity created and formula set"));
                        })
                        schliessen=Callback::new(move |()| b.anlegen_dann.set(None))
                    />
                })
            }}
            {move || zeichnen.neu_an.get().and_then(|p| {
                let s = sicht.get_untracked();
                let (w, h) = feldmass.get_untracked();
                let links = (s.x + p.0 * s.massstab).clamp(0.0, (w - 260.0).max(0.0));
                let oben = (s.y + p.1 * s.massstab).clamp(0.0, (h - 220.0).max(0.0));
                let b = bearbeiten?;
                let als_lauf = zeichnen.neu_lauf.get();
                Some(view! {
                    <crate::zeichnen::NeueGroesse links oben als_lauf
                        anlegen=Callback::new(move |angaben| {
                            b.fuehre(zeichnen.mit_festhalten(Befehl::GroesseAnlegen { angaben, ort: Some(zeichnen.ort(p)) }), t!("Größe angelegt", "Quantity created"));
                        })
                        schliessen=Callback::new(move |()| { zeichnen.neu_an.set(None); zeichnen.neu_lauf.set(false); })
                    />
                })
            })}
            {move || zeichnen.formel_an.get().and_then(|(p, namen)| {
                let b = bearbeiten?;
                let s = sicht.get_untracked();
                let (w, h) = feldmass.get_untracked();
                let links = (s.x + p.0 * s.massstab).clamp(0.0, (w - 300.0).max(0.0));
                let oben = (s.y + p.1 * s.massstab).clamp(0.0, (h - 200.0).max(0.0));
                let infos = zeichnen.infos(&namen);
                let vorschlag = zeichnen
                    .groessen
                    .with_value(|alle| crate::zeichnen::formel_vorschlag(&infos, alle));
                let zeichen = infos.iter().map(|g| g.lauf.zeichen(g.name.als_str())).collect();
                let mit_verlaeufen = crate::zeichnen::braucht_formel(&infos);
                Some(view! {
                    <crate::zeichnen::NeuerFormelblock links oben zeichen vorschlag mit_verlaeufen
                        anlegen=Callback::new(move |formel| {
                            b.fuehre(
                                zeichnen.mit_festhalten(Befehl::FormelblockAnlegen { name: String::new(), formel, ort: Some(zeichnen.ort(p)) }),
                                t!("Block mit Formel angelegt. Rechts lässt sie sich ändern.", "Block with formula created. It can be changed on the right."),
                            );
                        })
                        schliessen=Callback::new(move |()| zeichnen.formel_an.set(None))
                    />
                })
            })}
            {move || zeichnen.teil_an.get().and_then(|p| {
                let b = bearbeiten?;
                let s = sicht.get_untracked();
                let (w, h) = feldmass.get_untracked();
                let links = (s.x + p.0 * s.massstab).clamp(0.0, (w - 290.0).max(0.0));
                let oben = (s.y + p.1 * s.massstab).clamp(0.0, (h - 320.0).max(0.0));
                let bausteine = use_context::<Bildstand>()
                    .and_then(|st| st.bild.with_untracked(|b| b.as_ref().map(|b| b.kopf.einsetzbar.clone())))
                    .unwrap_or_default();
                let dateien: HashMap<String, Option<DateiPfad>> = bausteine
                    .iter()
                    .map(|w| (w.name.to_string(), w.aus.clone()))
                    .collect();
                Some(view! {
                    <crate::zeichnen::TeilWahl links oben bausteine
                        waehle=Callback::new(move |(baustein, gleichnamige): (String, bool)| {
                            let datei = dateien.get(&baustein).cloned().flatten();
                            b.fuehre(
                                zeichnen.mit_festhalten(Befehl::TeilAnlegen {
                                    baustein,
                                    name: String::new(),
                                    gleichnamige,
                                    ort: Some(zeichnen.ort(p)),
                                    datei,
                                }),
                                t!("Teil eingesetzt. Doppelklick öffnet seinen Baustein; rechts lässt es sich umbenennen.", "Part inserted. Double-click opens its component; it can be renamed on the right."),
                            );
                        })
                        schliessen=Callback::new(move |()| zeichnen.teil_an.set(None))
                        gewaehlt=zeichnen.markiert.with_untracked(std::collections::BTreeSet::len)
                        aus_wahl=Callback::new(move |()| baustein_aus_wahl())
                    />
                })
            })}
            <div class="ebene-zoom">
                <button type="button" title=t!("vergrößern", "zoom in") on:click=zoom(1.25)>"+"</button>
                <button type="button" title=t!("verkleinern", "zoom out") on:click=zoom(0.8)>"−"</button>
                {(!gefenstert).then(|| view! {
                    <button type="button" title=t!("lesbar einpassen (mit Frage: auf ihre Elemente)", "fit readably (with a question: to its elements)") data-einpassen="" on:click=move |_| { angefasst.set_value(false); einpassen(); }>"⤢"</button>
                    <button type="button" title=t!("ganzes Bild, auch klein", "whole picture, even if small") data-ganz="" on:click=move |_| { angefasst.set_value(true); einpassen_auf(true); }>"▣"</button>
                })}
            </div>
            {karte}
            {move || hinweis.get().filter(|h| !(in_fragen && wahl.with(|w| w.as_ref() == Some(&Wahl::von(&h.element))))).map(|h| view! {
                <div class="ebene-hinweis kaertchen" role="tooltip" style=format!("left: {}px; top: {}px;", h.x, h.y)>
                    {kaertchen(&h.element, h.wert.as_ref())}
                </div>
            })}
            {move || {
                if !in_fragen {
                    return None;
                }
                let i = gewaehlt_nr.get()?;
                let (element, kasten) = karten_knoten.with_value(|k| k.get(i).cloned())?;
                let wert = karten_werte.with_value(|w| w.get(&i).cloned());
                // Rechts neben dem Knoten, sonst links; folgt dem Verschieben und Zoomen.
                let lage = Signal::derive(move || {
                    let s = sicht.get();
                    let (w, h) = feldmass.get();
                    let rechts = s.x + (kasten.x + kasten.breite) * s.massstab + 8.0;
                    let x = if w > 0.0 && rechts + 300.0 > w {
                        (s.x + kasten.x * s.massstab - 308.0).max(0.0)
                    } else {
                        rechts
                    };
                    // Die Karte bleibt ganz im Feld, auch wenn ihr Knoten draußen liegt.
                    let x = if w > 0.0 { x.clamp(0.0, (w - 300.0).max(0.0)) } else { x };
                    let y = (s.y + kasten.y * s.massstab - 4.0).clamp(0.0, (h - 240.0).max(0.0));
                    (x, y)
                });
                let ort = steuer.abfrage.with_untracked(|q| q.get_str("ort").map(str::to_owned));
                Some(view! { <FrageKarte element wert lage ort steuer=steuer.clone()/> })
            }}
            {move || {
                let s = schnell?;
                let i = s.0.get()?;
                let (element, kasten) = karten_knoten.with_value(|k| k.get(i).cloned())?;
                let Ebenenelement::Groesse(g) = element else {
                    return None;
                };
                // Eine Laufgröße ist kein Wert der Frage; ein Verlauf ist nie als Ganzes
                // bekannt (seinen Startwert legt die Karte fest).
                if matches!(g.lauf, protokoll::Laufrolle::Laufgroesse { .. }) {
                    return None;
                }
                let zahl = g.lauf == protokoll::Laufrolle::Keine;
                let ort = schnell_abfrage.with_untracked(|q| q.get_str("ort").map(str::to_owned));
                let mut info = g.clone();
                info.herkunft = herkunft_am(ort.as_deref(), g.name.als_str());
                info.name = protokoll::GroesseName::neu(in_frage_name(ort.as_deref(), g.name.als_str()));
                let gesucht = use_context::<crate::finder::FinderGesucht>();
                let bekannt = use_context::<crate::teile::GroessenAnfrage>();
                let i_b = info.clone();
                // Unter dem Kasten, mittig; folgt dem Verschieben und Zoomen.
                let lage = move || {
                    let v = sicht.get();
                    format!(
                        "left: {}px; top: {}px;",
                        v.x + (kasten.x + kasten.breite / 2.0) * v.massstab,
                        v.y + (kasten.y + kasten.hoehe - 2.0) * v.massstab,
                    )
                };
                Some(view! {
                    <div class="schnellwahl" data-schnellwahl=g.name.to_string() style=lage
                        on:pointerdown=|ev| ev.stop_propagation()
                        on:dblclick=|ev| ev.stop_propagation()
                        on:mouseleave=move |_| s.0.set(None)>
                        <button type="button" class="rolle-gesucht" data-schnell="gesucht" title=t!("als gesuchte Größe in die Frage", "into the question as a sought quantity")
                            on:click=move |_| { s.0.set(None); if let Some(g) = gesucht { g.0.set(Some(info.clone())); } }>{t!("? gesucht", "? sought")}</button>
                        {zahl.then(|| view! {
                            <button type="button" class="rolle-bekannt" data-schnell="bekannt" title=t!("als bekannt in die Frage, mit dem Wert aus dem Punkt", "into the question as known, with the value from the point")
                                on:click=move |_| { s.0.set(None); if let Some(b) = bekannt { b.0.set(Some(vec![i_b.clone()])); } }>{t!("= bekannt", "= known")}</button>
                        })}
                    </div>
                })
            }}
        </div>
        {(ausserhalb > 0).then(|| view! { <p class="rest">{t!(format!("{ausserhalb} Elemente außerhalb des Ausschnitts"), format!("{ausserhalb} elements outside the view"))}</p> })}
        // Die Legende des Blockbilds; ihre Stile hängen an `.bild`.
        <div class="bild ebene-legende">{legende}
            {mit_frage.then(|| view! {
                <span class="legende-balken" data-legende-balken="" title=t!("Balken unter einem Nachweis (über einem Teil: sein schlechtester): gefüllt bis zur Auslastung, der Strich ist die Grenze 100 %; rot heißt verletzt", "Bar under a check (over a part: its worst): filled up to the utilisation, the line is the limit 100 %; red means failing")>
                    <svg width="34" height="10" viewBox="0 0 34 10" aria-hidden="true"><rect x="1" y="2" width="32" height="6" rx="1" fill="#eef0f3" stroke="#c9ced6" stroke-width="0.5"/><rect x="1" y="2" width="16" height="6" rx="1" fill="#2e7d32"/><line x1="22.3" x2="22.3" y1="0" y2="10" stroke="#222" stroke-width="1.2"/></svg>
                    {t!(" Auslastung (Strich: Grenze)", " Utilisation (line: limit)")}
                </span>
                <span class="legende-balken" title=t!("Unsichere Größe: ihr Wert streut, ohne dass wir ihn festlegen; mit Bereich zeigt die Antwort, wie weit sie sich dann bewegt", "Uncertain quantity: its value scatters without us fixing it; with a range the answer shows how far it then moves")>
                    <svg width="26" height="12" viewBox="0 0 26 12" aria-hidden="true"><rect x="1" y="1" width="24" height="10" rx="4" fill="#fff" stroke="#e37400" stroke-width="1.8" stroke-dasharray="5 3"/></svg>
                    {t!(" unsicher", " uncertain")}
                </span>
            })}
        </div>
    }
}

/// Legende der Formen, die vorkommen, wie im gebauten Blockbild.
fn legende(lage: &Ebenenlage) -> Option<impl IntoView + use<>> {
    let knoten: Vec<Knoten> = lage
        .knoten
        .iter()
        .filter_map(|k| {
            let art = match &k.element {
                Ebenenelement::Block(b) => KnotenArt::Block {
                    name: b.name.clone(),
                    kurz: String::new(),
                    form: b.form,
                },
                Ebenenelement::Auswahl(a) => KnotenArt::Auswahl {
                    name: a.name.clone(),
                    katalog: a.katalog.clone(),
                    gewaehlt: None,
                },
                Ebenenelement::Groesse(_)
                | Ebenenelement::Teil { .. }
                | Ebenenelement::Werkzeug(_) => return None,
            };
            Some(Knoten {
                art,
                schicht: 0,
                x: 0.0,
                y: 0.0,
            })
        })
        .collect();
    crate::bild::legende(&knoten)
}

/// Art eines Knotens beim Bearbeiten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Knotenart {
    Groesse,
    Block,
    Teil,
    Andere,
}

/// Was das Bearbeiten über einen Knoten wissen muss.
#[derive(Debug, Clone)]
struct Knotendaten {
    wahl: String,
    art: Knotenart,
    name: String,
    mitte: (f64, f64),
    kasten: Kasten,
    fest: bool,
}

/// Was der Zeiger gerade hält.
#[derive(Debug, Clone)]
enum Griff {
    /// Knoten verschieben (die ganze Mehrfachwahl, wenn der Knoten darin liegt).
    Knoten {
        gruppe: Vec<usize>,
        start: (f64, f64),
        bewegt: bool,
    },
    /// Linie vom Anfasser eines Knotens.
    Linie { von: usize },
    /// Linie vom Platz `innen` am Rand des Teils `teil` (Nummer des Knotens).
    Platz {
        teil: usize,
        innen: String,
        start: (f64, f64),
    },
    /// Rahmen aufziehen (Umschalt auf dem Hintergrund).
    Rahmen { start: (f64, f64) },
}

/// Eine Strecke in der Lage: von, nach.
type Strecke = ((f64, f64), (f64, f64));

/// Bildpunkt des Texts: ganze Zahl, geklemmt.
#[expect(
    clippy::cast_possible_truncation,
    reason = "gerundet und auf einen kleinen Bereich geklemmt"
)]
fn bildpunkt(x: f64) -> i32 {
    x.round().clamp(-1.0e8, 1.0e8) as i32
}

/// Ein Block mit Verläufen, der auf seine Formel wartet: Ort in der Lage und die Größen.
type Formelwunsch = ((f64, f64), Vec<String>);

/// Zustand des Bearbeitens eines gezeichneten Bilds.
#[derive(Clone, Copy)]
struct Zeichnen {
    versatz: RwSignal<HashMap<usize, (f64, f64)>>,
    markiert: RwSignal<std::collections::BTreeSet<usize>>,
    griff: StoredValue<Option<Griff>>,
    gummi: RwSignal<Option<Strecke>>,
    rahmen: RwSignal<Option<Kasten>>,
    neu_an: RwSignal<Option<(f64, f64)>>,
    /// Die neue Größe an `neu_an` beginnt als Laufgröße (Knopf „+ Laufgröße“).
    neu_lauf: RwSignal<bool>,
    /// Ort, an dem ein neues Teil entsteht (die Wahl des Bausteins ist offen).
    teil_an: RwSignal<Option<(f64, f64)>>,
    /// Ein Block mit Verläufen wartet auf seine Formel: Ort in der Lage und die Größen.
    formel_an: RwSignal<Option<Formelwunsch>>,
    /// Die Größen der Ebene mit Einheit und Rolle, für den Vorschlag einer Formel.
    groessen: StoredValue<Vec<protokoll::GroesseInfo>>,
    gerade_gezogen: StoredValue<bool>,
    /// Letzte Stelle der Gummilinie (Lage), für eine Größe, die beim Loslassen auf freiem
    /// Grund entsteht.
    gummi_ende: StoredValue<Option<(f64, f64)>>,
    daten: StoredValue<Vec<Knotendaten>>,
    /// Namen der Plätze je Teil (Nummer des Knotens).
    plaetze: StoredValue<HashMap<usize, Vec<String>>>,
    ursprung: (f64, f64),
    /// Ein Knoten, den die Suche nach einem freien Platz übergeht (er selbst rückt).
    ohne: StoredValue<Option<usize>>,
    /// Nicht alle Elemente haben einen Ort im Text: Vor jedem Befehl mit Ort werden alle
    /// festgehalten, sonst ordnete der Dienst den Rest um das Neue herum neu.
    festhalten: bool,
}

impl Zeichnen {
    fn neu(lage: &Ebenenlage, gefenstert: bool) -> Self {
        let daten: Vec<Knotendaten> = lage
            .knoten
            .iter()
            .map(|k| {
                let (art, name) = match &k.element {
                    Ebenenelement::Groesse(g) => (Knotenart::Groesse, g.name.to_string()),
                    Ebenenelement::Block(b) => (Knotenart::Block, b.name.to_string()),
                    Ebenenelement::Auswahl(a) => (Knotenart::Andere, a.name.to_string()),
                    Ebenenelement::Teil { name, .. } => (Knotenart::Teil, name.to_string()),
                    Ebenenelement::Werkzeug(w) => (Knotenart::Andere, w.name.clone()),
                };
                Knotendaten {
                    wahl: Wahl::von(&k.element).als_wert(),
                    art,
                    name,
                    mitte: mitte(&k.kasten),
                    kasten: k.kasten,
                    fest: k.fest,
                }
            })
            .collect();
        let festhalten = !gefenstert && daten.iter().any(|d| !d.fest);
        Self {
            versatz: RwSignal::new(HashMap::new()),
            markiert: RwSignal::new(std::collections::BTreeSet::new()),
            griff: StoredValue::new(None),
            gummi: RwSignal::new(None),
            rahmen: RwSignal::new(None),
            neu_an: RwSignal::new(None),
            neu_lauf: RwSignal::new(false),
            teil_an: RwSignal::new(None),
            formel_an: RwSignal::new(None),
            groessen: StoredValue::new(
                lage.knoten
                    .iter()
                    .filter_map(|k| match &k.element {
                        Ebenenelement::Groesse(g) => Some(g.clone()),
                        _ => None,
                    })
                    .collect(),
            ),
            gerade_gezogen: StoredValue::new(false),
            gummi_ende: StoredValue::new(None),
            daten: StoredValue::new(daten),
            plaetze: StoredValue::new(
                lage.knoten
                    .iter()
                    .enumerate()
                    .filter_map(|(i, k)| match &k.element {
                        Ebenenelement::Teil { anschluesse, .. } => {
                            Some((i, anschluesse.iter().map(|a| a.name.clone()).collect()))
                        }
                        _ => None,
                    })
                    .collect(),
            ),
            ursprung: (lage.ursprung.x, lage.ursprung.y),
            ohne: StoredValue::new(None),
            festhalten,
        }
    }

    fn mitte(self, nr: usize) -> (f64, f64) {
        self.daten
            .with_value(|d| d.get(nr).map(|k| k.mitte))
            .unwrap_or((0.0, 0.0))
    }

    fn wahlwert(self, nr: usize) -> Option<String> {
        self.daten.with_value(|d| d.get(nr).map(|k| k.wahl.clone()))
    }

    fn knoten(self, nr: usize) -> Option<Knotendaten> {
        self.daten.with_value(|d| d.get(nr).cloned())
    }

    /// Ort im Text zu einem Punkt der Lage.
    fn ort(self, p: (f64, f64)) -> (i32, i32) {
        (
            bildpunkt(p.0 - self.ursprung.0),
            bildpunkt(p.1 - self.ursprung.1),
        )
    }

    /// Orte aller Knoten (mit vorläufiger Verschiebung), die `nur` nennt, und, wenn nötig,
    /// aller übrigen ohne Ort im Text.
    fn orte(self, nur: &[usize]) -> Vec<Ortwunsch> {
        let versatz = self.versatz.get_untracked();
        self.daten.with_value(|d| {
            d.iter()
                .enumerate()
                .filter(|(i, k)| nur.contains(i) || (self.festhalten && !k.fest))
                .map(|(i, k)| {
                    let (dx, dy) = versatz.get(&i).copied().unwrap_or((0.0, 0.0));
                    let (x, y) = self.ort((k.mitte.0 + dx, k.mitte.1 + dy));
                    Ortwunsch {
                        element: k.wahl.clone(),
                        x,
                        y,
                    }
                })
                .collect()
        })
    }

    /// Überschneidungen lösen, die Handlage sonst lassen: Paare, die sich (mit etwas Luft)
    /// überdecken, rücken entlang der kürzeren Richtung auseinander, bis keine mehr
    /// übrig ist. Schickt die Lage der verschobenen Knoten.
    #[expect(clippy::too_many_lines, reason = "jeder Text steht zweisprachig da")]
    fn aufraeumen(self, b: crate::zeichnen::Bearbeiten, nachbarn: &[Vec<usize>]) {
        const LUFT: f64 = 14.0;
        type Punkte = Vec<(f64, f64)>;
        let (mut mitten, masse): (Punkte, Punkte) = self.daten.with_value(|d| {
            d.iter()
                .map(|k| (k.mitte, (k.kasten.breite, k.kasten.hoehe)))
                .unzip()
        });
        let start = mitten.clone();
        // Ein Block weit weg von seinen Größen rückt zu ihrem Schwerpunkt.
        let bloecke: Vec<usize> = self.daten.with_value(|d| {
            d.iter()
                .enumerate()
                .filter(|(_, k)| k.art == Knotenart::Block)
                .map(|(i, _)| i)
                .collect()
        });
        for i in bloecke {
            let um: Vec<(f64, f64)> = nachbarn
                .get(i)
                .into_iter()
                .flatten()
                .filter_map(|n| start.get(*n).copied())
                .collect();
            if um.len() < 2 {
                continue;
            }
            #[expect(clippy::cast_precision_loss, reason = "wenige Nachbarn")]
            let n = um.len() as f64;
            let schwer = (
                um.iter().map(|p| p.0).sum::<f64>() / n,
                um.iter().map(|p| p.1).sum::<f64>() / n,
            );
            if let Some(p) = mitten.get_mut(i)
                && (p.0 - schwer.0).hypot(p.1 - schwer.1) > 220.0
            {
                *p = schwer;
            }
        }
        for _ in 0..200 {
            let mut bewegt = false;
            for i in 0..mitten.len() {
                for j in (i + 1)..mitten.len() {
                    let (Some(&a), Some(&c), Some(&ma), Some(&mc)) =
                        (mitten.get(i), mitten.get(j), masse.get(i), masse.get(j))
                    else {
                        continue;
                    };
                    let ux = f64::midpoint(ma.0, mc.0) + LUFT - (a.0 - c.0).abs();
                    let uy = f64::midpoint(ma.1, mc.1) + LUFT - (a.1 - c.1).abs();
                    if ux <= 0.0 || uy <= 0.0 {
                        continue;
                    }
                    bewegt = true;
                    // Die kürzere Überdeckung lösen; bei gleicher Lage rückt der frühere zurück.
                    let (dx, dy) = if ux < uy {
                        let s = if a.0 <= c.0 { -1.0 } else { 1.0 };
                        (s * ux / 2.0, 0.0)
                    } else {
                        let s = if a.1 <= c.1 { -1.0 } else { 1.0 };
                        (0.0, s * uy / 2.0)
                    };
                    if let Some(p) = mitten.get_mut(i) {
                        p.0 += dx;
                        p.1 += dy;
                    }
                    if let Some(p) = mitten.get_mut(j) {
                        p.0 -= dx;
                        p.1 -= dy;
                    }
                }
            }
            if !bewegt {
                break;
            }
        }
        let mut versatz = HashMap::new();
        let mut verschoben = Vec::new();
        for (i, (neu, alt)) in mitten.iter().zip(&start).enumerate() {
            let (dx, dy) = (neu.0 - alt.0, neu.1 - alt.1);
            if dx.hypot(dy) > 0.5 {
                versatz.insert(i, (dx, dy));
                verschoben.push(i);
            }
        }
        if verschoben.is_empty() {
            b.melde(
                t!(
                    "Nichts zu tun: nichts überdeckt sich, jeder Block liegt bei seinen Größen.",
                    "Nothing to do: nothing overlaps, every block lies near its quantities."
                ),
                false,
            );
            return;
        }
        self.versatz.set(versatz);
        let n = verschoben.len();
        b.fuehre(
            Befehl::Lage(self.orte(&verschoben)),
            &t!(
                format!("Aufgeräumt: {n} Knoten gerückt (Strg+Z holt die Lage zurück)"),
                format!("Tidied up: {n} nodes moved (Ctrl+Z brings the layout back)")
            ),
        );
    }

    /// `befehl`, davor die Lage aller Knoten festhalten, wenn nötig.
    fn mit_festhalten(self, befehl: Befehl) -> Befehl {
        let orte = self.orte(&[]);
        if orte.is_empty() {
            befehl
        } else {
            Befehl::Mehrere(vec![Befehl::Lage(orte), befehl])
        }
    }

    /// Der Zeiger bewegt sich auf `p` (Lage).
    fn bewege(self, p: (f64, f64), massstab: f64) {
        let Some(griff) = self.griff.get_value() else {
            return;
        };
        match griff {
            Griff::Knoten {
                gruppe,
                start,
                bewegt,
            } => {
                let (dx, dy) = (p.0 - start.0, p.1 - start.1);
                if !bewegt && dx.hypot(dy) * massstab < 4.0 {
                    return;
                }
                if !bewegt {
                    self.griff.set_value(Some(Griff::Knoten {
                        gruppe: gruppe.clone(),
                        start,
                        bewegt: true,
                    }));
                }
                self.versatz.update(|v| {
                    for i in &gruppe {
                        v.insert(*i, (dx, dy));
                    }
                });
            }
            Griff::Linie { von } => self.gummi.set(Some((self.mitte(von), p))),
            Griff::Platz { start, .. } => {
                self.gummi_ende.set_value(Some(p));
                self.gummi.set(Some((start, p)));
            }
            Griff::Rahmen { start } => self.rahmen.set(Some(Kasten {
                x: start.0.min(p.0),
                y: start.1.min(p.1),
                breite: (p.0 - start.0).abs(),
                hoehe: (p.1 - start.1).abs(),
            })),
        }
    }

    /// Der Zeiger lässt los: Befehl aus der Geste.
    fn lasse_los(
        self,
        griff: Griff,
        ev: &leptos::ev::PointerEvent,
        b: crate::zeichnen::Bearbeiten,
    ) {
        match griff {
            Griff::Knoten {
                gruppe,
                bewegt: true,
                ..
            } => {
                self.gerade_gezogen.set_value(true);
                b.fuehre(
                    Befehl::Lage(self.orte(&gruppe)),
                    t!("Lage gespeichert", "Layout saved"),
                );
            }
            Griff::Knoten { .. } => {}
            Griff::Linie { von } => {
                self.gummi.set(None);
                // Auf einen Platz am Rand eines Teils: Übergabe an ihn.
                if let Some((teil, innen)) = platz_unter(ev.client_x(), ev.client_y())
                    && let Some(start) = self.knoten(von)
                {
                    self.verbinde_platz(teil, &innen, Some(start), None, None, b);
                    return;
                }
                let ziel = knoten_unter(ev.client_x(), ev.client_y());
                self.verbinde(von, ziel, b);
            }
            Griff::Platz { teil, innen, .. } => {
                self.gummi.set(None);
                let (x, y) = (ev.client_x(), ev.client_y());
                // Auf das eigene Teil (oder einen seiner Plätze) losgelassen: nichts tun,
                // auch nicht still umhängen.
                if platz_unter(x, y).is_some_and(|(t, _)| t == teil)
                    || knoten_unter(x, y) == Some(teil)
                {
                    return;
                }
                let anderer = platz_unter(x, y);
                let ziel = knoten_unter(x, y)
                    .filter(|n| *n != teil)
                    .and_then(|n| self.knoten(n));
                let leer = self
                    .gummi_ende
                    .get_value()
                    .filter(|_| ziel.is_none() && anderer.is_none());
                let im_eigenen = leer.zip(self.knoten(teil)).is_some_and(|((x, y), t)| {
                    let k = t.kasten;
                    x >= k.x - 8.0
                        && x <= k.x + k.breite + 8.0
                        && y >= k.y - 8.0
                        && y <= k.y + k.hoehe + 8.0
                });
                if im_eigenen {
                    return;
                }
                self.verbinde_platz(teil, &innen, ziel, anderer, leer, b);
            }
            Griff::Rahmen { .. } => {
                if let Some(r) = self.rahmen.get_untracked() {
                    let drin: std::collections::BTreeSet<usize> = self.daten.with_value(|d| {
                        d.iter()
                            .enumerate()
                            .filter(|(_, k)| {
                                k.kasten.x < r.x + r.breite
                                    && r.x < k.kasten.x + k.kasten.breite
                                    && k.kasten.y < r.y + r.hoehe
                                    && r.y < k.kasten.y + k.kasten.hoehe
                            })
                            .map(|(i, _)| i)
                            .collect()
                    });
                    self.markiert.update(|m| m.extend(drin));
                }
                self.rahmen.set(None);
            }
        }
    }

    /// Linie von `von` nach `ziel`: zwei Größen geben einen neuen Block, Größe und Block
    /// hängen zusammen.
    /// Ein Platz nahe `mitte` (Bildkoordinaten), an dem ein neuer Block keinen Knoten
    /// überdeckt: abwechselnd darunter und darüber, in Schritten einer Blockhöhe.
    fn freier_platz(self, mitte: (f64, f64)) -> (f64, f64) {
        self.freier_platz_fuer(mitte, 80.0, 26.0)
    }

    /// Wie [`Self::freier_platz`] für einen Kasten der halben Maße `halb_b` × `halb_h`.
    fn freier_platz_fuer(self, mitte: (f64, f64), halb_b: f64, halb_h: f64) -> (f64, f64) {
        self.freier_platz_neben(mitte, halb_b, halb_h, &[])
    }

    /// Liegt der Knoten `nr` auf einem anderen, rückt er an den nächsten freien Platz
    /// (ein eigener Schritt: Lage nur dieses Knotens).
    fn lege_frei(self, nr: usize, b: crate::zeichnen::Bearbeiten) {
        let Some(k) = self.knoten(nr) else {
            return;
        };
        let (hb, hh) = (k.kasten.breite / 2.0, k.kasten.hoehe / 2.0);
        let mitte = self.mitte(nr);
        let liegt_auf = (0..self.daten.with_value(Vec::len)).any(|i| {
            i != nr
                && self.knoten(i).is_some_and(|o| {
                    let (mx, my) = self.mitte(i);
                    (mitte.0 - mx).abs() < hb + o.kasten.breite / 2.0 + 4.0
                        && (mitte.1 - my).abs() < hh + o.kasten.hoehe / 2.0 + 4.0
                })
        });
        if !liegt_auf {
            return;
        }
        let ziel = self.freier_platz_ohne(nr, mitte, hb, hh);
        let (x, y) = self.ort(ziel);
        b.fuehre(
            Befehl::Lage(vec![Ortwunsch {
                element: k.wahl,
                x,
                y,
            }]),
            t!("Frei gelegt", "Placed freely"),
        );
    }

    /// Wie [`Self::freier_platz_fuer`], ohne den Knoten `ausser` selbst.
    fn freier_platz_ohne(
        self,
        ausser: usize,
        mitte: (f64, f64),
        halb_b: f64,
        halb_h: f64,
    ) -> (f64, f64) {
        self.ohne.set_value(Some(ausser));
        let p = self.freier_platz_neben(mitte, halb_b, halb_h, &[]);
        self.ohne.set_value(None);
        p
    }

    /// Wie [`Self::freier_platz_fuer`], dazu frei von Größen, die noch nicht im Bild sind,
    /// aber im selben Schritt an `weitere` (Mitten in der Lage) entstehen.
    fn freier_platz_neben(
        self,
        mitte: (f64, f64),
        halb_b: f64,
        halb_h: f64,
        weitere: &[(f64, f64)],
    ) -> (f64, f64) {
        let frei = |p: (f64, f64)| {
            weitere.iter().all(|w| {
                (p.0 - w.0).abs() >= 2.0 * halb_b + 8.0 || (p.1 - w.1).abs() >= 2.0 * halb_h + 8.0
            }) && (0..self.daten.with_value(Vec::len)).all(|i| {
                if self.ohne.get_value() == Some(i) {
                    return true;
                }
                let Some(k) = self.knoten(i) else {
                    return true;
                };
                let (mx, my) = self.mitte(i);
                let (hb, hh) = (k.kasten.breite / 2.0, k.kasten.hoehe / 2.0);
                (p.0 - mx).abs() >= halb_b + hb + 8.0 || (p.1 - my).abs() >= halb_h + hh + 8.0
            })
        };
        // Ringe um die Mitte, nächste Plätze zuerst: der neue Knoten bleibt nahe seinen
        // Größen, statt weit nach oben oder unten zu rutschen.
        let mut plaetze: Vec<(f64, f64)> = vec![(0.0, 0.0)];
        for ring in 1..=10_i32 {
            let (dx, dy) = (f64::from(ring) * 36.0, f64::from(ring) * 26.0);
            for (sx, sy) in [
                (0.0, 1.0),
                (0.0, -1.0),
                (1.0, 0.0),
                (-1.0, 0.0),
                (1.0, 1.0),
                (-1.0, 1.0),
                (1.0, -1.0),
                (-1.0, -1.0),
            ] {
                plaetze.push((sx * dx, sy * dy));
            }
        }
        plaetze.sort_by(|a, b| (a.0.hypot(a.1)).total_cmp(&b.0.hypot(b.1)));
        plaetze
            .into_iter()
            .map(|(dx, dy)| (mitte.0 + dx, mitte.1 + dy))
            .find(|p| frei(*p))
            .unwrap_or((mitte.0, mitte.1 + 80.0))
    }

    fn verbinde(self, von: usize, ziel: Option<usize>, b: crate::zeichnen::Bearbeiten) {
        let (Some(start), Some(ende)) = (
            self.knoten(von),
            ziel.filter(|n| *n != von).and_then(|n| self.knoten(n)),
        ) else {
            if ziel.is_none() {
                b.melde(
                    t!("Die Linie auf eine andere Größe ziehen (gibt einen neuen Block) oder auf einen Block (hängt die Größe an).", "Drag the line onto another quantity (gives a new block) or onto a block (attaches the quantity)."),
                    false,
                );
            }
            return;
        };
        match (start.art, ende.art) {
            (Knotenart::Groesse, Knotenart::Groesse) => {
                let mitte = self.freier_platz((
                    f64::midpoint(start.mitte.0, ende.mitte.0),
                    f64::midpoint(start.mitte.1, ende.mitte.1),
                ));
                self.block_zwischen(vec![start.name, ende.name], mitte, b);
            }
            (Knotenart::Groesse, Knotenart::Block) | (Knotenart::Block, Knotenart::Groesse) => {
                let (groesse, block) = if start.art == Knotenart::Block {
                    (ende, start)
                } else {
                    (start, ende)
                };
                b.fuehre(
                    Befehl::Verbinden {
                        block: block.name,
                        groesse: groesse.name,
                        loesen: false,
                    },
                    t!("Größe an den Block gehängt", "Quantity attached to the block"),
                );
            }
            (Knotenart::Groesse, Knotenart::Teil) | (Knotenart::Teil, Knotenart::Groesse) => {
                // Auf das Teil statt auf einen Platz: der Platz gleichen Namens, wenn es ihn
                // gibt.
                let (groesse, teil, nr) = if start.art == Knotenart::Teil {
                    (ende, start, von)
                } else {
                    (start, ende, ziel.unwrap_or(von))
                };
                let gleich = self.plaetze.with_value(|p| {
                    p.get(&nr)
                        .is_some_and(|namen| namen.contains(&groesse.name))
                });
                if gleich {
                    b.fuehre(
                        Befehl::Uebergabe {
                            teil: teil.name,
                            innen: groesse.name.clone(),
                            aussen: groesse.name,
                        },
                        t!("Übergeben", "Handed over"),
                    );
                } else {
                    b.melde(
                        t!("Die Linie auf einen Platz am Rand des Teils ziehen: dort wird die Größe übergeben.", "Drag the line onto a place at the part's edge: the quantity is handed over there."),
                        false,
                    );
                }
            }
            _ => b.melde(
                t!("Linien verbinden Größen und Blöcke, und Größen mit den Plätzen am Rand eines Teils.", "Lines connect quantities and blocks, and quantities with the places at a part's edge."),
                false,
            ),
        }
    }

    /// Linie zwischen dem Platz `innen` des Teils `teil` und: einer Größe (Übergabe), dem
    /// Platz eines anderen Teils (beide an eine Größe), freiem Grund an `leer` (neue Größe
    /// dort, übergeben).
    fn verbinde_platz(
        self,
        teil: usize,
        innen: &str,
        ziel: Option<Knotendaten>,
        anderer: Option<(usize, String)>,
        leer: Option<(f64, f64)>,
        b: crate::zeichnen::Bearbeiten,
    ) {
        let Some(t) = self.knoten(teil) else {
            return;
        };
        // Auf das eigene Teil losgelassen: nichts tun (auch nicht still umhängen).
        if anderer.as_ref().is_some_and(|(nr, _)| *nr == teil)
            || ziel
                .as_ref()
                .is_some_and(|z| z.art == Knotenart::Teil && z.name == t.name)
        {
            return;
        }
        if let Some((nr, innen_b)) = anderer {
            let Some(tb) = self.knoten(nr) else {
                return;
            };
            let mitte = self.freier_platz_fuer(
                (
                    f64::midpoint(t.mitte.0, tb.mitte.0),
                    f64::midpoint(t.mitte.1, tb.mitte.1),
                ),
                70.0,
                22.0,
            );
            b.fuehre(
                self.mit_festhalten(Befehl::TeileVerbinden {
                    a: (t.name, innen.to_owned()),
                    b: (tb.name, innen_b),
                    ort: Some(self.ort(mitte)),
                }),
                t!("Verbunden", "Connected"),
            );
            return;
        }
        match ziel {
            Some(g) if g.art == Knotenart::Groesse => b.fuehre(
                Befehl::Uebergabe {
                    teil: t.name,
                    innen: innen.to_owned(),
                    aussen: g.name,
                },
                t!("Übergeben", "Handed over"),
            ),
            Some(_) => b.melde(
                t!("Einen Platz verbindet man mit einer Größe, mit dem Platz eines anderen Teils oder, auf freiem Grund losgelassen, mit einer neuen Größe.", "A place is connected to a quantity, to another part's place or, released on free ground, to a new quantity."),
                false,
            ),
            None => {
                let Some(p) = leer else {
                    return;
                };
                let p = self.freier_platz_fuer(p, 70.0, 22.0);
                b.fuehre(
                    self.mit_festhalten(Befehl::UebergabeNeu {
                        teil: t.name,
                        innen: innen.to_owned(),
                        ort: Some(self.ort(p)),
                    }),
                    t!("Nach außen geführt", "Led outside"),
                );
            }
        }
    }

    /// Die Angaben dieser Größen der Ebene, in der Reihenfolge der Namen.
    fn infos(self, namen: &[String]) -> Vec<protokoll::GroesseInfo> {
        self.groessen.with_value(|alle| {
            namen
                .iter()
                .filter_map(|n| alle.iter().find(|g| g.name.als_str() == n).cloned())
                .collect()
        })
    }

    /// Ein Block zwischen diesen Größen: mit Verläufen öffnet sich das Formular für die
    /// Formel (Verläufe kennen keine Abhängigkeit), sonst entsteht eine Abhängigkeit.
    fn block_zwischen(self, namen: Vec<String>, mitte: (f64, f64), b: crate::zeichnen::Bearbeiten) {
        if crate::zeichnen::braucht_formel(&self.infos(&namen)) {
            self.formel_an.set(Some((mitte, namen)));
            return;
        }
        b.fuehre(
            self.mit_festhalten(Befehl::BlockAnlegen {
                name: String::new(),
                groessen: namen,
                ort: Some(self.ort(mitte)),
            }),
            t!(
                "Block angelegt: eine Abhängigkeit. Rechts lässt er sich benennen und heben.",
                "Block created: a dependency. On the right it can be named and raised."
            ),
        );
    }

    /// Größen der Mehrfachwahl (Namen) und ihre Mitte.
    fn gewaehlte_groessen(self) -> (Vec<String>, (f64, f64)) {
        let wahl = self.markiert.get_untracked();
        self.daten.with_value(|daten| {
            let groessen: Vec<&Knotendaten> = wahl
                .iter()
                .filter_map(|i| daten.get(*i))
                .filter(|k| k.art == Knotenart::Groesse)
                .collect();
            #[expect(clippy::cast_precision_loss, reason = "wenige Knoten")]
            let anzahl = groessen.len().max(1) as f64;
            let x = groessen.iter().map(|k| k.mitte.0).sum::<f64>() / anzahl;
            let y = groessen.iter().map(|k| k.mitte.1).sum::<f64>() / anzahl;
            (groessen.iter().map(|k| k.name.clone()).collect(), (x, y))
        })
    }
}

/// Platz am Rand eines Teils unter dem Zeiger: Nummer des Teils und Name des Platzes.
#[expect(
    clippy::cast_precision_loss,
    reason = "Bildschirmpunkte sind klein genug für f32"
)]
fn platz_unter(x: i32, y: i32) -> Option<(usize, String)> {
    let e = document().element_from_point(x as f32, y as f32)?;
    let platz = e.closest("[data-anschluss]").ok().flatten()?;
    let innen = platz.get_attribute("data-anschluss")?;
    let nr = platz
        .closest("[data-nr]")
        .ok()
        .flatten()?
        .get_attribute("data-nr")?
        .parse()
        .ok()?;
    Some((nr, innen))
}

/// Nummer des Knotens unter dem Zeiger.
#[expect(
    clippy::cast_precision_loss,
    reason = "Bildschirmpunkte sind klein genug für f32"
)]
fn knoten_unter(x: i32, y: i32) -> Option<usize> {
    let e = document().element_from_point(x as f32, y as f32)?;
    e.closest("[data-nr]")
        .ok()
        .flatten()?
        .get_attribute("data-nr")?
        .parse()
        .ok()
}

/// Ein Knoten der Ebene mit Wahl, Hinweis und Wert.
#[component]
fn Knotenbild(
    knoten: Ebenenknoten,
    wert: Option<Elementwert>,
    /// Mit Frage: nicht in ihr.
    blass: bool,
    wahl: Memo<Option<Wahl>>,
    sicht: RwSignal<Sicht>,
    feldmass: RwSignal<(f64, f64)>,
    hinweis: RwSignal<Option<Hinweis>>,
    steuer: Steuer,
    weg: Signal<bool>,
    nah: Signal<bool>,
    /// Nummer im Bild.
    nr: usize,
    /// Vorläufige Verschiebung beim Ziehen.
    versatz: Signal<(f64, f64)>,
    /// In der Mehrfachwahl.
    markiert: Signal<bool>,
    /// Beim Bearbeiten: Zeiger gedrückt auf dem Knoten (oder seinem Anfasser).
    greife: Option<Callback<(usize, leptos::ev::PointerEvent)>>,
    /// Beim Bearbeiten: Klick mit der Umschalttaste oder nach dem Ziehen.
    klick: Option<Callback<(usize, leptos::ev::MouseEvent, Option<String>)>>,
    /// Bei einem Teil: Mitte und Seite (links) jedes Platzes am Rand.
    #[prop(optional)]
    plaetze: Vec<(f64, f64, bool)>,
    /// Kein Block und kein Teil nennt die Größe (Hinweis vom Bauen): gestrichelter Rand.
    #[prop(optional)]
    ohne_verwendung: bool,
) -> impl IntoView {
    let k = knoten.kasten;
    let (cx, cy) = mitte(&k);
    let meine = Wahl::von(&knoten.element);
    // Gewählt hier oder in der gemeinsamen Auswahl der Werkbank (eine Größe aus der Tabelle
    // der Frage, aus Einfluss …), mit dem vollen Namen am Ort der Ebene.
    let in_werkbank = {
        let ort = steuer
            .abfrage
            .with_untracked(|q| q.get_str("ort").map(str::to_owned));
        match &knoten.element {
            Ebenenelement::Groesse(g) => Some(crate::auswahl::Gewaehlt::Groesse(
                protokoll::GroesseName::neu(in_frage_name(ort.as_deref(), g.name.als_str())),
            )),
            _ => None,
        }
    };
    let werkbank_auswahl = use_context::<crate::auswahl::Auswahl>();
    let karte_auf = use_context::<KarteOffen>();
    let gewaehlt = {
        let meine = meine.clone();
        Memo::new(move |_| {
            wahl.with(|w| w.as_ref() == Some(&meine))
                || werkbank_auswahl
                    .zip(in_werkbank.as_ref())
                    .is_some_and(|(a, g)| a.liste.with(|l| l.contains(g)))
        })
    };
    let zeige = {
        let element = knoten.element.clone();
        let wert = wert.clone();
        move |_: leptos::ev::MouseEvent| {
            let s = sicht.get_untracked();
            let (w, _) = feldmass.get_untracked();
            let rechts = s.x + (k.x + k.breite) * s.massstab + 8.0;
            // Rechts kein Platz für das Kärtchen (bis 300 px breit): links davon.
            let x = if w > 0.0 && rechts + 300.0 > w {
                (s.x + k.x * s.massstab - 308.0).max(0.0)
            } else {
                rechts
            };
            hinweis.set(Some(Hinweis {
                element: element.clone(),
                wert: wert.clone(),
                x,
                y: (s.y + k.y * s.massstab - 4.0).max(0.0),
            }));
        }
    };
    let weg_hinweis = move |_| hinweis.set(None);
    // Ein Nachweis der Frage (oder eine Größe) wird mit dem Klick auch in der Auswahl der
    // Werkbank gewählt: das Werkzeug Nachweise und der Kopf zeigen ihn dann aufgeklappt.
    let werkbank_wahl = match (&knoten.element, &wert) {
        (Ebenenelement::Block(b), Some(Elementwert::Nachweis { .. })) => {
            let ort = steuer
                .abfrage
                .with_untracked(|q| q.get_str("ort").map(str::to_owned));
            Some(
                crate::auswahl::Gewaehlt::Nachweis(protokoll::BlockName::neu(in_frage_name(
                    ort.as_deref(),
                    b.name.name().als_str(),
                )))
                .als_wert(),
            )
        }
        // Eine Größe: dieselbe Auswahl wie ein Klick auf ihren Namen in der Tabelle der
        // Frage (Verlauf, Kopf, Wirkungen zeigen sie dann).
        (Ebenenelement::Groesse(g), _) => {
            let ort = steuer
                .abfrage
                .with_untracked(|q| q.get_str("ort").map(str::to_owned));
            Some(
                crate::auswahl::Gewaehlt::Groesse(protokoll::GroesseName::neu(in_frage_name(
                    ort.as_deref(),
                    g.name.als_str(),
                )))
                .als_wert(),
            )
        }
        // Ein Teil mit Nachweisen der Frage: sein maßgebender (höchste Auslastung).
        (Ebenenelement::Teil { name, .. }, _) => use_context::<TeilNachweise>()
            .filter(|t| !t.1)
            .and_then(|t| t.0.with_value(|m| m.get(name.als_str()).cloned()))
            .filter(|t| !t.massgebend.is_empty())
            .map(|t| {
                let ort = steuer
                    .abfrage
                    .with_untracked(|q| q.get_str("ort").map(str::to_owned));
                let teil = in_frage_name(ort.as_deref(), name.als_str());
                crate::auswahl::Gewaehlt::Nachweis(protokoll::BlockName::neu(format!(
                    "{teil}{}{}",
                    protokoll::PFAD_TRENNER,
                    t.massgebend
                )))
                .als_wert()
            }),
        _ => None,
    };
    // Der volle Name des Nachweises der Frage (für die Unschärfe, Teil B).
    let nachweis_voll: Option<protokoll::BlockName> = match (&knoten.element, &wert) {
        (Ebenenelement::Block(_), Some(Elementwert::Nachweis { .. })) => werkbank_wahl
            .as_deref()
            .and_then(|w| w.strip_prefix("n:"))
            .map(protokoll::BlockName::neu),
        _ => None,
    };
    let unschaerfe = use_context::<crate::unschaerfe::Unschaerfestand>();
    let nur_am_wert = {
        let n = nachweis_voll.clone();
        move || {
            let (Some(u), Some(n)) = (unschaerfe, n.as_ref()) else {
                return false;
            };
            u.antwort
                .try_with(|a| {
                    matches!(
                        a.as_ref().and_then(|a| a.zustand(n)),
                        Some(protokoll::Bandzustand::HaeltNurAmWert { .. })
                    )
                })
                .unwrap_or(false)
        }
    };
    let waehle = {
        let steuer = steuer.clone();
        let meine = meine.clone();
        move |ev: leptos::ev::MouseEvent| {
            ev.stop_propagation();
            if let Some(k) = klick {
                k.run((nr, ev, werkbank_wahl.clone()));
                return;
            }
            match &werkbank_wahl {
                Some(n) => steuer.gehe(
                    &[
                        (ELEMENT, Some(meine.als_wert())),
                        (crate::auswahl::AUSWAHL_SCHLUESSEL, Some(n.clone())),
                    ],
                    true,
                ),
                None => steuer.gehe(&[(ELEMENT, Some(meine.als_wert()))], true),
            }
        }
    };
    // Der Anfasser am rechten Rand: von ihm aus zieht man eine Linie zu einer Größe oder
    // einem Block.
    let anfasser = (greife.is_some()
        && matches!(
            knoten.element,
            Ebenenelement::Groesse(_) | Ebenenelement::Block(_)
        ))
    .then(|| {
        view! {
            <circle class="anfasser" data-anfasser="" cx=k.x + k.breite - 3.0 cy=cy r="5">
                <title>{t!("Ziehen: zu einer anderen Größe (neuer Block) oder zu einem Block (anhängen)", "Drag: to another quantity (new block) or to a block (attach)")}</title>
            </circle>
        }
    });
    // Beim Bearbeiten: eine Größe ohne Beschreibung trägt ein Zeichen (Beschreibung vor
    // Formelzeichen); Klick wählt sie, die Eigenschaften nehmen die Beschreibung auf.
    let ohne_beschreibung = (greife.is_some()
        && matches!(&knoten.element, Ebenenelement::Groesse(g) if g.beschreibung.trim().is_empty()))
    .then(|| {
        view! {
            <text class="ohne-beschreibung" data-ohne-beschreibung="" x=k.x + 5.0 y=k.y + 15.0>"?"
                <title>{t!("Beschreibung fehlt: in den Eigenschaften eintragen", "Description missing: enter it in the properties")}</title>
            </text>
        }
    });
    let einheit = match &knoten.element {
        Ebenenelement::Groesse(g) => g.einheit.clone(),
        _ => String::new(),
    };
    let (wert_klasse, wert_text) = wert.as_ref().map_or(("", None), |w| {
        let (c, t) = wert_text(w, &einheit);
        (c, (!t.is_empty()).then_some(t))
    });
    let form = match &knoten.element {
        Ebenenelement::Werkzeug(w) => {
            let oeffne = {
                let steuer = steuer.clone();
                let name = w.name.clone();
                move |ev: leptos::ev::MouseEvent| {
                    ev.stop_propagation();
                    steuer.gehe(
                        &[
                            ("ansicht", Some("werkzeug".to_owned())),
                            (
                                crate::werkzeugrahmen::WERKZEUG_SCHLUESSEL,
                                Some(name.clone()),
                            ),
                        ],
                        false,
                    );
                }
            };
            // Der Umriss im Kasten, darunter der Name.
            let rand = 10.0;
            let halb = (k.breite.min(k.hoehe - 16.0) / 2.0 - rand).max(4.0);
            let (mx, my) = (k.x + k.breite / 2.0, k.y + (k.hoehe - 16.0) / 2.0);
            let mut d = String::new();
            for zug in &w.umriss {
                for (n, p) in zug.iter().enumerate() {
                    let _ = std::fmt::Write::write_fmt(
                        &mut d,
                        format_args!(
                            "{}{:.1},{:.1} ",
                            if n == 0 { "M" } else { "L" },
                            mx + p[0] * halb,
                            my + p[1] * halb
                        ),
                    );
                }
            }
            let art = crate::werkzeugrahmen::eintrag(w.art);
            view! {
                <g class="werkzeug-knoten" data-werkzeug-knoten=w.name.clone() on:dblclick=oeffne>
                    <rect x=k.x y=k.y width=k.breite height=k.hoehe rx="4"/>
                    <path class="werkzeug-umriss" d=d/>
                    <text x=k.x + k.breite / 2.0 y=k.y + k.hoehe - 5.0 text-anchor="middle">{format!("{} {}", art.symbol, kurz_auf(&w.name, zeichen_in(k.breite) - 2))}</text>
                    <title>{format!("{} {}: {}", (art.name)(), w.name, t!("Doppelklick öffnet das Werkzeug", "Double-click opens the tool"))}</title>
                </g>
            }
            .into_any()
        }
        // Beschreibung vor Formelzeichen: die Beschreibung groß, das Zeichen klein darunter.
        Ebenenelement::Groesse(g) => {
            let platz = zeichen_in(k.breite - 8.0);
            // Verlauf `x(t)` und Laufgröße `t ∈ 0 … T`: das Zeichen mit seiner Rolle, davor
            // ein kleines Bild (Welle für den Verlauf, Pfeil für die Laufgröße).
            let zeichen = g.lauf.zeichen(g.name.als_str());
            // Mit Formel (`quantity A [m^2] = Formel`): `A = Formel` statt eines eigenen
            // Blocks.
            let zeichen = match &g.formel {
                Some(f) => format!("{zeichen} = {f}"),
                None => zeichen,
            };
            let formel_titel = g.formel.as_ref().map(|_| {
                view! { <title>{t!(
                    format!("{zeichen}: Formel der Größe, in den Eigenschaften bearbeiten"),
                    format!("{zeichen}: formula of the quantity, edit it in the properties")
                )}</title> }
            });
            let zeilen = if g.beschreibung.is_empty() {
                view! { <text x=cx y=cy + 4.0 text-anchor="middle">{kurz_auf(&zeichen, platz)}</text> }.into_any()
            } else {
                view! {
                    <text x=cx y=cy - 1.0 text-anchor="middle">{kurz_auf(&g.beschreibung, platz)}</text>
                    <text class="zeichen" x=cx y=cy + 11.0 text-anchor="middle">{kurz_auf(&zeichen, platz)}</text>
                }
                .into_any()
            };
            let rollenbild = rollenbild(&g.lauf, k.x + 12.0, cy);
            let rollenklasse = match g.lauf {
                protokoll::Laufrolle::Keine => "",
                protokoll::Laufrolle::Laufgroesse { .. } => "laufgroesse",
                protokoll::Laufrolle::Verlauf { .. } => "verlauf",
            };
            let marke = g.anschluss.then(|| view! {
                <rect class="anschluss-marke" data-anschluss-marke="" x=k.x y=cy - 5.0 width="9" height="10">
                    <title>{t!("Anschluss: am Rand jedes Teils dieses Bausteins sichtbar", "Port: visible at the edge of every part of this component")}</title>
                </rect>
            });
            view! {
                <rect class=rollenklasse x=k.x + 4.0 y=k.y + 2.0 width=k.breite - 8.0 height=k.hoehe - 4.0 rx=if rollenklasse == "laufgroesse" { "3" } else { "10" }/>
                {rollenbild}
                {zeilen}
                {marke}
                {formel_titel}
            }
            .into_any()
        }
        Ebenenelement::Block(b) => {
            // Die Form füllt den Kasten bis auf den Einzug des Dienstes (5 je Seite).
            let halb = k.breite / 2.0 - 5.0;
            let (_, _, zeichen) = blockform_breit(b.form, cx, cy, String::new(), halb);
            view! {
                {zeichen}
                <text x=cx y=cy + 4.0 text-anchor="middle">{kurz_auf(&b.name.to_string(), zeichen_in(2.0 * halb))}</text>
            }
            .into_any()
        }
        Ebenenelement::Auswahl(a) => auswahl_ansicht(
            &Knoten {
                art: KnotenArt::Auswahl {
                    name: a.name.clone(),
                    katalog: a.katalog.clone(),
                    gewaehlt: None,
                },
                schicht: 0,
                x: cx,
                y: cy,
            },
            &a.name,
            a.katalog.as_ref(),
            None,
        ),
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            anschluesse,
            aussen_benutzt,
            symbol,
            nachweise,
            ..
        } => {
            let n = anschluesse.len();
            // Marke: Das Teil enthält Nachweise (U4), damit keiner übersehen wird. Ohne Symbol in
            // der Zeile des Bausteins (der Dienst macht den Kasten breit genug), mit Symbol in der
            // Zeile unter ihm, hinter dem Namen: nie außerhalb, wo sie auf Nachbarn läge.
            // In einer Frage zeigt sie die höchste Auslastung der Nachweise der Frage im Teil
            // (rot, wenn einer verletzt ist), sonst nur, dass es welche gibt.
            let am_punkt = use_context::<TeilNachweise>().is_some_and(|t| t.1);
            let in_frage = use_context::<TeilNachweise>()
                .and_then(|t| t.0.with_value(|m| m.get(name.als_str()).cloned()));
            let marke_text = (*nachweise > 0).then(|| match &in_frage {
                // Kurzstatus (Bauen): Ampel mit der größten Auslastung am Punkt.
                Some(protokoll::Teilnachweise {
                    hoechste: Some(h),
                    verletzt,
                    ..
                }) if am_punkt => format!(
                    "{} max. {}",
                    if *verletzt > 0 { "!" } else { "✓" },
                    crate::format::prozent(*h)
                ),
                Some(protokoll::Teilnachweise {
                    hoechste: Some(h), ..
                }) => format!("max. {}", crate::format::prozent(*h)),
                Some(t) if t.verletzt > 0 => t!(
                    format!("{} verletzt", t.verletzt),
                    format!("{} failing", t.verletzt)
                ),
                Some(_) => t!("erfüllt", "passes").to_owned(),
                None if *nachweise == 1 => t!("1 Nachweis", "1 check").to_owned(),
                None => t!(
                    format!("{nachweise} Nachweise"),
                    format!("{nachweise} checks")
                ),
            });
            let verletzt = in_frage.as_ref().is_some_and(|t| t.verletzt > 0);
            let ist_in_frage = in_frage.is_some();
            let marke_titel = match &in_frage {
                Some(t) if am_punkt => t!(format!(
                    "Am Punkt: {} von {} Nachweisen in diesem Teil verletzt{}. Klick zeigt das Teil als Formular.",
                    t.verletzt,
                    t.anzahl,
                    t.hoechste.map_or_else(String::new, |h| format!(", höchste Auslastung {}: {}", crate::format::prozent(h), t.massgebend)),
                ), format!(
                    "At the point: {} of {} checks in this part fail{}. Click shows the part as a form.",
                    t.verletzt,
                    t.anzahl,
                    t.hoechste.map_or_else(String::new, |h| format!(", highest utilisation {}: {}", crate::format::prozent(h), t.massgebend)),
                )),
                Some(t) => t!(format!(
                    "{} von {} Nachweisen der Frage in diesem Teil verletzt{}; Doppelklick öffnet ihn.",
                    t.verletzt,
                    t.anzahl,
                    t.hoechste.map_or_else(String::new, |h| t!(format!(", höchste Auslastung {}: {}", crate::format::prozent(h), t.massgebend), format!(", highest utilisation {}: {}", crate::format::prozent(h), t.massgebend))),
                ), format!(
                    "{} of {} checks of the question in this part fail{}; double-click opens it.",
                    t.verletzt,
                    t.anzahl,
                    t.hoechste.map_or_else(String::new, |h| t!(format!(", höchste Auslastung {}: {}", crate::format::prozent(h), t.massgebend), format!(", highest utilisation {}: {}", crate::format::prozent(h), t.massgebend))),
                )),
                None => t!("Der Baustein dieses Teils enthält Nachweise (Ungleichungen); Doppelklick öffnet ihn.", "The component of this part contains checks (inequalities); double-click opens it.").to_owned(),
            };
            let nachweis_marke = marke_text.clone().filter(|_| symbol.is_none()).map(|text| {
                let titel = marke_titel.clone();
                view! {
                    <tspan class="teil-nachweise" class:verletzt=verletzt class:in-frage=ist_in_frage class:am-punkt=am_punkt data-teil-nachweise=*nachweise>{format!(" · {text}")}
                        <title>{titel}</title>
                    </tspan>
                }
            });
            // In einer Frage: die Werte der Größen des Teils am Ort der Frage, nach ihrem Namen
            // im Baustein (R7): an den Plätzen und für `{x}` in Texten des Symbols.
            let im_teil: HashMap<String, (&'static str, String)> = use_context::<TeilWerte>()
                .map(|t| {
                    t.0.with_value(|m| {
                        m.iter()
                            .filter_map(|(voll, (w, e))| {
                                let innen = voll
                                    .strip_prefix(name.als_str())?
                                    .strip_prefix(protokoll::PFAD_TRENNER)?;
                                let (klasse, t) = self::wert_text(w, e);
                                (!t.is_empty()).then(|| (innen.to_owned(), (klasse, t)))
                            })
                            .collect()
                    })
                })
                .unwrap_or_default();
            let werte_im_teil: crate::symbol::Symbolwerte = im_teil
                .iter()
                .map(|(n, (_, t))| (n.clone(), t.clone()))
                .collect();
            // Mit Symbol stehen die Namen der Plätze außen, damit sie es nicht verdecken.
            let aussen = symbol.is_some();
            let freie_plaetze = anschluesse.iter().any(|a| a.symbolort.is_none());
            // Benutzt: übergeben, oder ein Block hier nennt `teil.name`.
            let benutzt = |a: &protokoll::Teilanschluss| {
                a.aussen.is_some()
                    || aussen_benutzt.iter().any(|g| {
                        g.als_str()
                            .strip_prefix(name.als_str())
                            .and_then(|r| r.strip_prefix(protokoll::PFAD_TRENNER))
                            == Some(a.name.as_str())
                    })
            };
            // Am Symbol steht der Wert unter dem Namen des Platzes; liegt der nächste Platz
            // derselben Seite zu nah, bliebe er über dessen Namen: dann nur im Tipp.
            let lage_von = |i: usize| {
                plaetze
                    .get(i)
                    .copied()
                    .unwrap_or_else(|| protokoll::anschlussplatz(&k, i, n))
            };
            let zu_eng = |i: usize| {
                let (_, y, links) = lage_von(i);
                aussen
                    && (0..n).any(|j| {
                        let (_, yj, lj) = lage_von(j);
                        j != i && lj == links && yj > y && yj - y < 26.0
                    })
            };
            let plaetze = anschluesse
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    let (x, y, links) = lage_von(i);
                    let eng = zu_eng(i);
                    let tipp = {
                        let mut t = if a.beschreibung.is_empty() {
                            a.name.clone()
                        } else {
                            format!("{} {}", a.beschreibung, a.name)
                        };
                        if !a.einheit.is_empty() && a.einheit != "1" {
                            t = format!("{t} [{}]", a.einheit);
                        }
                        t = match &a.aussen {
                            Some(g) => t!(format!("{t}, übergeben: {} = {g}", a.name), format!("{t}, handed over: {} = {g}", a.name)),
                            None if benutzt(a) => t!(format!("{t}, von einem Block hier benutzt"), format!("{t}, used by a block here")),
                            None => t!(format!(
                                "{t}, offen: Linie zu einer Größe oder einem anderen Platz ziehen"
                            ), format!(
                                "{t}, open: drag a line to a quantity or another place"
                            )),
                        };
                        if let Some(w) = werte_im_teil.get(&a.name) {
                            t = t!(format!("{t}. In der Frage: {w}"), format!("{t}. In the question: {w}"));
                        }
                        if !a.anschluss {
                            t.push_str(t!(". Kein Anschluss des Bausteins, wird aber von außen benutzt (gestrichelt).", ". Not a port of the component, but used from outside (dashed)."));
                        }
                        t
                    };
                    // Der Wert steht außen am Platz: ohne Symbol über der abgehenden Linie (die
                    // Namen stehen innen), mit Symbol darunter (die Namen stehen darüber).
                    // Übergeben: Die Größe der Ebene zeigt den Wert schon; hier stünde er doppelt
                    // (bleibt im Tipp).
                    let wert_am_platz = im_teil.get(&a.name).filter(|_| a.aussen.is_none() && !am_punkt && !eng).map(|(k, w)| {
                        let klasse = format!("platz-wert {k}");
                        let wx = if links { x - 8.0 } else { x + 8.0 };
                        let wy = if aussen { y + 13.0 } else { y - 5.0 };
                        view! {
                            <text class=klasse data-platz-wert="" x=wx y=wy text-anchor=if links { "end" } else { "start" }>{w.clone()}</text>
                        }
                    });
                    // Außen (am Symbol) ist Raum für längere Namen.
                    let platz = if aussen {
                        16
                    } else {
                        zeichen_in((k.breite / 2.0 - 10.0).max(20.0)) * 5 / 4
                    };
                    view! {
                        <g class="platz" class:offen=!benutzt(a) class:gestrichelt=!a.anschluss data-anschluss=a.name.clone()>
                            <rect class="platz-marke" x=x - 4.0 y=y - 4.0 width="8" height="8"/>
                            <text class="platz-name" x=if links == aussen { x - 8.0 } else { x + 8.0 } y=if aussen { y - 5.0 } else { y + 3.5 } text-anchor=if links == aussen { "end" } else { "start" }>{kurz_auf(&a.name, platz)}</text>
                            {wert_am_platz}
                            <title>{tipp}</title>
                        </g>
                    }
                })
                .collect_view();
            // Mit Plätzen steht der Kopf oben, sonst in der Mitte.
            let (y_name, y_baustein) = if n > 0 {
                (k.y + 16.0, k.y + 30.0)
            } else {
                (cy - 4.0, cy + 12.0)
            };
            let oeffne = {
                let steuer = steuer.clone();
                let baustein = baustein.clone();
                let name = name.clone();
                move |ev: leptos::ev::MouseEvent| {
                    ev.stop_propagation();
                    let ort = steuer
                        .abfrage
                        .with_untracked(|q| q.get_str("ort").map(str::to_owned));
                    let neu = match ort {
                        Some(o) if !o.is_empty() => format!("{o}{}{name}", protokoll::PFAD_TRENNER),
                        _ => name.to_string(),
                    };
                    steuer.gehe(
                        &[
                            ("ebene", Some(baustein.to_string())),
                            ("ort", Some(neu)),
                            (ELEMENT, None),
                            ("zeile", None),
                        ],
                        false,
                    );
                }
            };
            if let Some(symbol) = symbol {
                // Mit Symbol: das Feld füllt den Kasten; der Name steht darunter, wenn kein
                // Text des Symbols ihn zeigt.
                let massstab = k.breite / 200.0;
                let zeigt = crate::symbol::zeigt_namen(symbol);
                view! {
                    <g class="teil-oeffnen mit-symbol" on:dblclick=oeffne>
                        <rect class="symbol-flaeche" class:mit-freien=freie_plaetze x=k.x y=k.y width=k.breite height=k.hoehe/>
                        <g class="symbol" transform=format!("translate({} {}) scale({massstab})", k.x + k.breite / 2.0, k.y + k.hoehe / 2.0)>
                            {crate::symbol::formen_view(symbol, name.als_str(), baustein.als_str(), (!werte_im_teil.is_empty()).then_some(&werte_im_teil))}
                        </g>
                        {(!zeigt || marke_text.is_some()).then(|| view! {
                            <text class="symbol-name" x=cx y=k.y + k.hoehe + 12.0 text-anchor="middle">
                                {(!zeigt).then(|| kurz_auf(name.als_str(), zeichen_in(k.breite) + 4))}
                                {marke_text.map(|t| view! {
                                    <tspan class="teil-nachweise" class:verletzt=verletzt class:in-frage=ist_in_frage class:am-punkt=am_punkt data-teil-nachweise=*nachweise>{if zeigt { t } else { format!(" · {t}") }}<title>{marke_titel}</title></tspan>
                                })}
                            </text>
                        })}
                        {plaetze}
                    </g>
                }
                .into_any()
            } else {
                view! {
                <g class="teil-oeffnen" on:dblclick=oeffne>
                    <rect x=k.x y=k.y width=k.breite height=k.hoehe rx="4"/>
                    <text x=cx y=y_name text-anchor="middle">{kurz_auf(name.als_str(), zeichen_in(k.breite))}</text>
                    <text class="baustein" x=cx y=y_baustein text-anchor="middle">{format!("{} · {verwendungen}×", kurz_auf(baustein.als_str(), (zeichen_in(k.breite) * 5 / 4).saturating_sub(if *nachweise > 0 { 19 } else { 5 })))}{nachweis_marke}</text>
                    {plaetze}
                </g>
            }
            .into_any()
            }
        }
    };
    let art = match &knoten.element {
        Ebenenelement::Groesse(g) => match g.art {
            Art::Waehlbar => "groesse art-waehlbar",
            Art::Abzudecken => "groesse art-abzudecken",
            Art::Unsicher => "groesse art-unsicher",
            Art::Folgt => "groesse art-folgt",
        },
        Ebenenelement::Block(b) if b.form == protokoll::BlockForm::Ungleichung => "block nachweis",
        Ebenenelement::Block(_) => "block",
        Ebenenelement::Auswahl(_) => "auswahl",
        Ebenenelement::Teil { .. } => "teil",
        Ebenenelement::Werkzeug(_) => "werkzeug",
    };
    let bis = nachweis_voll
        .clone()
        .map(|n| view! { <crate::unschaerfe::NachweisBis name=n/> });
    // Über einen Bereich: der schlechteste Wert dazu, rot, wenn er dort nicht hält (C1).
    let im_bereich = {
        let n = nachweis_voll.clone();
        move || n.as_ref().and_then(crate::bereich::nachweis_im_bereich)
    };
    let bereich_verletzt = {
        let f = im_bereich.clone();
        move || f().is_some_and(|(haelt, _)| !haelt)
    };
    let bereich_bis = {
        let f = im_bereich.clone();
        move || {
            f().map(|(_, t)| {
                t!(
                    format!(" (im Bereich bis {t})"),
                    format!(" (in the range up to {t})")
                )
            })
        }
    };
    // Mit Frage: die Rolle als Marke an der linken oberen Ecke des Kastens (? gesucht,
    // = bekannt, + nicht in der Frage).
    let rolle = Fragerolle::von(&knoten.element, wert.as_ref(), blass);
    let rolle_klasse = rolle.map_or(String::new(), |r| format!(" rolle-{}", r.wort()));
    let rollenmarke = rolle.and_then(Fragerolle::zeichen).map(|z| {
        let (x, y) = (k.x + 7.0, k.y + 4.0);
        view! {
            <g class="rollenmarke" data-rollenmarke=z>
                <circle cx=x cy=y r="6.5"/>
                <text x=x y=y + 3.5 text-anchor="middle">{z}</text>
            </g>
        }
    });
    // Schnellwahl: über einer Größe, die nicht in der Frage ist, erscheint sie darunter.
    let schnell = use_context::<Schnellwahl>().filter(|_| rolle == Some(Fragerolle::Nicht));
    // Mit Frage: die Marken eines Vorschlags von „Bestes“ (optimierte Größe, bindender
    // Nachweis) und das Hervorheben eines Blocks, auf den Waage oder Stärke zeigen. Beides
    // mit dem vollen Namen am Ort der Ebene.
    let ort_voll = steuer
        .abfrage
        .with_untracked(|q| q.get_str("ort").map(str::to_owned));
    let block_voll: Option<protokoll::Blockkennung> = match &knoten.element {
        Ebenenelement::Block(b) => {
            let voll = protokoll::BlockName::neu(in_frage_name(
                ort_voll.as_deref(),
                b.name.name().als_str(),
            ));
            Some(match &b.name {
                protokoll::Blockkennung::Modell(_) => protokoll::Blockkennung::Modell(voll),
                protokoll::Blockkennung::Zusatz(_) => protokoll::Blockkennung::Zusatz(voll),
            })
        }
        _ => None,
    };
    let groesse_voll: Option<protokoll::GroesseName> = match &knoten.element {
        Ebenenelement::Groesse(g) => Some(protokoll::GroesseName::neu(in_frage_name(
            ort_voll.as_deref(),
            g.name.als_str(),
        ))),
        _ => None,
    };
    let marken = use_context::<crate::bestes::BestesStand>().filter(|_| wert.is_some());
    let variiert = {
        let g = groesse_voll.clone();
        move || {
            marken
                .zip(g.as_ref())
                .is_some_and(|(m, g)| m.variiert.with(|v| v.contains(g)))
        }
    };
    let bindend = {
        let b = block_voll.clone();
        move || {
            marken
                .zip(b.as_ref())
                .is_some_and(|(m, b)| m.bindend.with(|v| v.contains(b)))
        }
    };
    let hervor = use_context::<crate::arbeit::Hervor>().filter(|_| block_voll.is_some());
    let ist_hervor = {
        let b = block_voll.clone();
        move || hervor.is_some_and(|h| h.0.with(|x| x.is_some() && x.as_ref() == b.as_ref()))
    };
    let wert_view = wert_text.map(|t| {
        view! { <text class="wert" x=cx y=k.y - 3.0 text-anchor="middle">{t}<tspan>{bis}</tspan><tspan class="im-bereich">{bereich_bis}</tspan></text> }
    });
    // Auslastung am Nachweis: ein schmaler Balken unter dem Kasten, wie im Werkzeug
    // Nachweise (Grenze bei 1 = zwei Drittel der Breite).
    let balken = match &wert {
        Some(Elementwert::Nachweis {
            zustand,
            auslastung: Some(a),
        }) => Some({
            let y = k.y + k.hoehe + 2.0;
            let band = nachweis_voll.clone().zip(unschaerfe).map(|(n, u)| {
                let breite = (k.breite - 12.0).max(10.0);
                let x = k.x + 6.0;
                move || {
                    crate::unschaerfe::nachweis_streifen(u, &n).map(|(von, bis)| {
                        view! { <rect class="band" x=x + von * breite y=y width=((bis - von) * breite).max(1.0) height="6" rx="1"/> }
                    })
                }
            });
            view! {
                {auslastungsbalken(k, y, *a, *zustand == Some(Zustand::Verletzt))}
                <g class="auslastung-band">{band}</g>
            }
            .into_any()
        }),
        _ => match &knoten.element {
            // Ein Teil fasst seine Nachweise zusammen: der Balken des schlechtesten, über dem
            // Kasten (darunter steht beim Symbol der Name).
            Ebenenelement::Teil { name, .. } => use_context::<TeilNachweise>()
                .and_then(|t| t.0.with_value(|m| m.get(name.als_str()).cloned()))
                .and_then(|t| {
                    t.hoechste
                        .map(|h| auslastungsbalken(k, k.y - 9.0, h, t.verletzt > 0).into_any())
                }),
            _ => None,
        },
    };
    view! {
        <g
            class=format!("knoten {art} {wert_klasse}{rolle_klasse}")
            class:abseits=blass
            class:gewaehlt=move || gewaehlt.get()
            class:markiert=move || markiert.get()
            class:weg=move || weg.get()
            class:nah=move || nah.get()
            class:bearbeitbar=greife.is_some()
            class:ohne-verwendung=ohne_verwendung && greife.is_some()
            class:nur-am-wert=nur_am_wert
            class:bereich-verletzt=bereich_verletzt
            class:variiert=variiert
            class:bindend=bindend
            class:hervor=ist_hervor
            data-ohne-verwendung=(ohne_verwendung && greife.is_some()).then_some("")
            data-element=meine.als_wert()
            data-nr=nr
            transform=move || {
                let (x, y) = versatz.get();
                if x == 0.0 && y == 0.0 { String::new() } else { format!("translate({x} {y})") }
            }
            on:click=waehle.clone()
            on:dblclick={
                let meine = meine.clone();
                move |ev: leptos::ev::MouseEvent| {
                    if let Some(k) = karte_auf {
                        ev.stop_propagation();
                        k.0.set(Some(meine.clone()));
                    }
                }
            }
            on:contextmenu={
                let meine = meine.clone();
                move |ev: leptos::ev::MouseEvent| {
                    if let Some(k) = karte_auf {
                        ev.prevent_default();
                        if !gewaehlt.get_untracked() {
                            waehle(ev);
                        }
                        k.0.set(Some(meine.clone()));
                    }
                }
            }
            on:mouseenter=move |ev| {
                if let Some(s) = schnell {
                    s.0.set(Some(nr));
                }
                if let Some(h) = hervor {
                    h.0.set(block_voll.clone());
                }
                zeige(ev);
            }
            on:mouseleave=move |ev: leptos::ev::MouseEvent| {
                // Zur Schnellwahl darunter hinüber: sie bleibt.
                let zur_wahl = ev
                    .related_target()
                    .and_then(|t| {
                        use web_sys::wasm_bindgen::JsCast as _;
                        t.dyn_into::<web_sys::Element>().ok()
                    })
                    .and_then(|e| e.closest(".schnellwahl").ok().flatten())
                    .is_some();
                if let Some(s) = schnell.filter(|_| !zur_wahl) {
                    s.0.set(None);
                }
                if let Some(h) = hervor {
                    h.0.set(None);
                }
                weg_hinweis(ev);
            }
            on:pointerdown=move |ev| {
                if let Some(g) = greife {
                    g.run((nr, ev));
                }
            }
        >
            {form}
            {wert_view}
            {balken}
            {anfasser}
            {ohne_beschreibung}
            {rollenmarke}
        </g>
    }
}

/// Schmaler Auslastungsbalken auf der Höhe `y` am Kasten `k` (Grenze bei 1 = zwei Drittel der Breite).
fn auslastungsbalken(
    k: protokoll::Kasten,
    y: f64,
    auslastung: f64,
    verletzt: bool,
) -> impl IntoView {
    let breite = (k.breite - 12.0).max(10.0);
    let x = k.x + 6.0;
    let voll = (auslastung / 1.5).clamp(0.0, 1.0) * breite;
    let grenze = x + breite * 2.0 / 3.0;
    view! {
        <g class="auslastung-balken" class:verletzt=verletzt data-auslastung=format!("{auslastung:.4}")>
            <rect class="grund" x=x y=y width=breite height="6" rx="1"/>
            <rect class="fuellung" x=x y=y width=voll height="6" rx="1"/>
            <line class="grenze" x1=grenze x2=grenze y1=y - 1.5 y2=y + 7.5/>
            <title>{t!(format!("Auslastung {} % (Grenze bei 100 %)", crate::format::kurz(auslastung * 100.0)), format!("Utilisation {} % (limit at 100 %)", crate::format::kurz(auslastung * 100.0)))}</title>
        </g>
    }
}

/// Fehler des Bilds einer Ebene mit dem nächsten Schritt: eine fehlende Datei anlegen, eine
/// noch nie fehlerfreie im Code öffnen.
#[component]
fn EbenenFehlerHinweis(fehler: protokoll::EbenenFehler, steuer: Steuer) -> impl IntoView {
    let text = fehler.to_string();
    let code = {
        let steuer = steuer.clone();
        move |_| steuer.gehe(&[("ansicht", Some("code".to_owned()))], false)
    };
    match fehler {
        protokoll::EbenenFehler::UnbekannteDatei { datei } => {
            let meldung = RwSignal::new(None::<String>);
            let anlegen = move |_| {
                let steuer = steuer.clone();
                let pfad = datei.to_string();
                leptos::task::spawn_local(async move {
                    match api::datei_anlegen(protokoll::AnlegeAnfrage { pfad }).await {
                        Ok(Ok(_)) => steuer.gehe(&[("ansicht", Some("code".to_owned()))], true),
                        Ok(Err(f)) => meldung.set(Some(f.to_string())),
                        Err(f) => meldung.set(Some(f.to_string())),
                    }
                });
            };
            view! {
                <div class="leer-hinweis">
                    <Meldung art=MeldungArt::Hinweis text/>
                    <button type="button" class="anlegen" on:click=anlegen>{t!("Datei anlegen und im Code öffnen", "Create file and open in code")}</button>
                    {move || meldung.get().map(|t| view! { <Meldung art=MeldungArt::Fehler text=t/> })}
                </div>
            }
            .into_any()
        }
        protokoll::EbenenFehler::KeinGuterStand { .. } => view! {
            <div class="leer-hinweis">
                <Meldung art=MeldungArt::Hinweis text=t!(format!("{text}. Das Bild erscheint, sobald der Text keine Fehler mehr hat."), format!("{text}. The picture appears once the text has no more errors."))/>
                <button type="button" on:click=code>{t!("Im Code weiterschreiben", "Continue writing in code")}</button>
            </div>
        }
        .into_any(),
        protokoll::EbenenFehler::UnbekannterBaustein { .. }
        | protokoll::EbenenFehler::UnbekanntesTeil { .. } => {
            view! { <Meldung art=MeldungArt::Fehler text/> }.into_any()
        }
    }
}

/// Name in der Frage: in einem Baustein mit dem Pfad der Verwendung davor.
/// Was ein Knoten in der Frage ist; trägt die Marke am Knoten und zählt in der Leiste über
/// dem Bild. Nur Größen und Nachweise haben eine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fragerolle {
    Gesucht,
    Bekannt,
    Nachweis,
    /// Auf dem Weg zur Antwort mitgerechnet, ohne dass die Frage sie nennt.
    Mitgerechnet,
    /// Eine Größe, die die Frage (noch) nicht einbezieht.
    Nicht,
}

impl Fragerolle {
    const ALLE: [Self; 5] = [
        Self::Gesucht,
        Self::Bekannt,
        Self::Nachweis,
        Self::Mitgerechnet,
        Self::Nicht,
    ];

    fn von(element: &Ebenenelement, wert: Option<&Elementwert>, blass: bool) -> Option<Self> {
        match (element, wert) {
            (Ebenenelement::Groesse(_), Some(Elementwert::Gesucht { .. })) => Some(Self::Gesucht),
            (Ebenenelement::Groesse(_), Some(Elementwert::Bekannt { .. })) => Some(Self::Bekannt),
            (
                Ebenenelement::Groesse(_),
                Some(Elementwert::Zwischen { .. } | Elementwert::ImAusschnitt),
            ) => Some(Self::Mitgerechnet),
            (Ebenenelement::Groesse(_), None) if blass => Some(Self::Nicht),
            (Ebenenelement::Block(_), Some(Elementwert::Nachweis { .. })) => Some(Self::Nachweis),
            _ => None,
        }
    }

    /// Wort für Klassen und Daten im Bild.
    fn wort(self) -> &'static str {
        match self {
            Self::Gesucht => "gesucht",
            Self::Bekannt => "bekannt",
            Self::Nachweis => "nachweis",
            Self::Mitgerechnet => "mitgerechnet",
            Self::Nicht => "nicht",
        }
    }

    /// Zeichen der Marke am Knoten.
    fn zeichen(self) -> Option<&'static str> {
        match self {
            Self::Gesucht => Some("?"),
            Self::Bekannt => Some("="),
            Self::Nicht => Some("+"),
            Self::Nachweis | Self::Mitgerechnet => None,
        }
    }

    /// Text in der Leiste über dem Bild.
    fn leiste(self, n: usize) -> String {
        match self {
            Self::Gesucht => t!(format!("? {n} gesucht"), format!("? {n} sought")),
            Self::Bekannt => t!(format!("= {n} bekannt"), format!("= {n} known")),
            Self::Nachweis if n == 1 => t!("1 Nachweis", "1 check").to_owned(),
            Self::Nachweis => t!(format!("{n} Nachweise"), format!("{n} checks")),
            Self::Mitgerechnet => t!(format!("{n} mitgerechnet"), format!("{n} computed along")),
            Self::Nicht => t!(
                format!("+ {n} nicht in der Frage"),
                format!("+ {n} not in the question")
            ),
        }
    }

    fn erklaerung(self) -> &'static str {
        match self {
            Self::Gesucht => t!(
                "Gesucht: die Antwort nennt ihren Wert",
                "Sought: the answer gives its value"
            ),
            Self::Bekannt => t!(
                "Bekannt: ihr Wert steht in der Frage",
                "Known: its value is in the question"
            ),
            Self::Nachweis => t!("Nachweise der Frage", "Checks of the question"),
            Self::Mitgerechnet => {
                t!(
                    "Mitgerechnet: liegt auf dem Weg zur Antwort und bekommt dabei einen Wert, ohne dass die Frage sie nennt",
                    "Computed along: lies on the way to the answer and gets a value there without the question naming it"
                )
            }
            Self::Nicht => t!(
                "Nicht in der Frage: beim Überfahren als gesucht oder bekannt aufnehmen",
                "Not in the question: add as sought or known on hover"
            ),
        }
    }
}

/// In Fragen: die Größe (Nummer im Bild), über der der Zeiger steht und die nicht in der
/// Frage ist; unter ihr erscheint die Schnellwahl „gesucht / bekannt“.
#[derive(Clone, Copy)]
struct Schnellwahl(RwSignal<Option<usize>>);

fn in_frage_name(ort: Option<&str>, name: &str) -> String {
    match ort {
        Some(o) if !o.is_empty() => format!("{o}{}{name}", protokoll::PFAD_TRENNER),
        _ => name.to_owned(),
    }
}

/// Herkunft eines Namens am Ort: die Teile des Pfads, dann der Name im Baustein.
fn herkunft_am(ort: Option<&str>, name: &str) -> protokoll::Herkunft {
    protokoll::Herkunft {
        pfad: ort
            .filter(|o| !o.is_empty())
            .map(|o| {
                o.split(protokoll::PFAD_TRENNER)
                    .map(protokoll::TeilName::neu)
                    .collect()
            })
            .unwrap_or_default(),
        name: name.to_owned(),
    }
}

/// Karte einer gewählten Größe oder eines Nachweises in Fragen: was über sie bekannt ist und
/// was sie in der Frage ist und sein soll (gesucht, bekannt mit Wert, optimieren, heraus;
/// Nachweis dazu oder weg). Die Rolle liest sie aus der Frage der Adresse, so stimmt sie auch
/// nach jedem Klick und bei einer unbestimmten Frage. So lässt sich die Frage im Bild stellen
/// wie in der Tabelle.
#[component]
fn FrageKarte(
    element: Ebenenelement,
    wert: Option<Elementwert>,
    /// Lage im Feld in Pixeln.
    lage: Signal<(f64, f64)>,
    ort: Option<String>,
    steuer: Steuer,
) -> impl IntoView {
    let ort = ort.as_deref();
    let karte_offen = use_context::<KarteOffen>();
    let schliessen = {
        let steuer = steuer.clone();
        move |_| match karte_offen {
            Some(k) => k.0.set(None),
            None => steuer.gehe(&[(ELEMENT, None)], true),
        }
    };
    // Esc schließt die Karte, solange kein Finder offen ist (der schließt mit Esc sich).
    {
        let steuer = steuer.clone();
        Effect::new(move |_| {
            let steuer = steuer.clone();
            let h = window_event_listener(leptos::ev::keydown, move |ev| {
                let im_finder = ev
                    .target()
                    .and_then(|t| {
                        use web_sys::wasm_bindgen::JsCast as _;
                        t.dyn_into::<web_sys::Element>().ok()
                    })
                    .and_then(|e| e.closest(".finder-grund").ok().flatten())
                    .is_some();
                let finder_offen = im_finder
                    || document()
                        .query_selector(".finder-grund:not(.verborgen)")
                        .ok()
                        .flatten()
                        .is_some();
                if ev.key() == "Escape" && !ev.default_prevented() && !finder_offen {
                    match karte_offen {
                        Some(k) => k.0.set(None),
                        None => steuer.gehe(&[(ELEMENT, None)], true),
                    }
                }
            });
            on_cleanup(move || h.remove());
        });
    }
    let abfrage = steuer.abfrage;
    let datei = steuer.datei;
    let frage =
        Memo::new(move |_| abfrage.with(|q| api::frage_aus(&datei.get_untracked().modell(), q)));
    let knoepfe: AnyView = match &element {
        Ebenenelement::Groesse(g) => {
            let mut info = g.clone();
            info.herkunft = herkunft_am(ort, g.name.als_str());
            info.name = protokoll::GroesseName::neu(in_frage_name(ort, g.name.als_str()));
            let gesucht = use_context::<crate::finder::FinderGesucht>();
            let bekannt = use_context::<crate::teile::GroessenAnfrage>();
            let wert_bitte = use_context::<crate::teile::WertAnfrage>();
            let entfernen = use_context::<crate::teile::EntfernAnfrage>();
            let optimieren = use_context::<crate::teile::OptimierAnfrage>();
            let ueber_bereich = use_context::<crate::teile::UeberBereichAnfrage>();
            let ist_bereich = {
                let name = info.name.clone();
                Memo::new(move |_| frage.with(|f| f.bereich(&name).is_some()))
            };
            // Rolle in der Frage der Adresse.
            let rolle = {
                let name = info.name.clone();
                Memo::new(move |_| {
                    frage.with(|f| {
                        f.groessen
                            .iter()
                            .find(|e| e.groesse == name)
                            .map(|e| e.rolle.clone())
                    })
                })
            };
            let ist_gesucht = move || matches!(rolle.get(), Some(protokoll::Rolle::Gesucht));
            let ist_bekannt = move || matches!(rolle.get(), Some(protokoll::Rolle::Bekannt(_)));
            let optimierte = use_context::<crate::teile::Optimierte>();
            let optimiert = {
                let name = info.name.clone();
                move || {
                    optimierte.is_some_and(|o| o.0.try_with(|v| v.contains(&name)).unwrap_or(false))
                        || abfrage.with(|q| {
                            q.get_all("variiert")
                                .unwrap_or_default()
                                .iter()
                                .any(|v| v == name.als_str())
                        })
                }
            };
            let ohne_ziel = move || abfrage.with(|q| q.get_str("ziel").is_none());
            let stetig_waehlbar =
                matches!(info.menge, protokoll::Wertemenge::Stetig) && info.art == Art::Waehlbar;
            // Wertfeld: der bekannte Wert der Frage, sonst der Wert im Bild (etwa eine
            // gesuchte Größe mit Zahl als Vorschlag).
            let anfang = match rolle.get_untracked() {
                Some(protokoll::Rolle::Bekannt(w)) => w,
                _ => match &wert {
                    Some(
                        Elementwert::Gesucht { wert: Some(x) } | Elementwert::Zwischen { wert: x },
                    ) => format!("{x}"),
                    _ => String::new(),
                },
            };
            let feld = RwSignal::new(crate::sprache::dezimal(&anfang));
            Effect::new(move |_| {
                if let Some(protokoll::Rolle::Bekannt(w)) = rolle.get() {
                    let _ = feld.try_set(crate::sprache::dezimal(&w));
                }
            });
            let i_wert = info.clone();
            // Meldung, wenn die eingetippte Einheit nicht zur Größe passt.
            let einheit_falsch = RwSignal::new(None::<String>);
            let setze = move || {
                // `3 mm` bei einer Größe in m wird zu 0,003.
                match crate::eingabe::in_einheit(&feld.get_untracked(), &i_wert.einheit) {
                    crate::eingabe::Umgerechnet::Zahl(t) => feld.set(t),
                    crate::eingabe::Umgerechnet::Fehler(satz) => {
                        einheit_falsch.set(Some(satz));
                        return;
                    }
                    crate::eingabe::Umgerechnet::OhneEinheit => {}
                }
                einheit_falsch.set(None);
                let t = feld.get_untracked().trim().replace(',', ".");
                if !t.is_empty()
                    && let Some(w) = wert_bitte
                {
                    w.0.set(Some((i_wert.clone(), t)));
                }
            };
            let setze2 = setze.clone();
            let i_g = info.clone();
            let i_b = info.clone();
            let i_o = info.clone();
            let n_e = info.name.clone();
            let i_u = info.clone();
            let mit_bereich =
                ueber_bereich.is_some() && !matches!(info.menge, protokoll::Wertemenge::Liste(_));
            let rollentext = move || match rolle.get() {
                Some(protokoll::Rolle::Bekannt(_)) if ist_bereich.get() => {
                    t!("in der Frage: über Bereich", "in the question: over range")
                }
                Some(protokoll::Rolle::Bekannt(_)) => {
                    t!("in der Frage: bekannt", "in the question: known")
                }
                Some(protokoll::Rolle::Gesucht) => {
                    t!("in der Frage: gesucht", "in the question: sought")
                }
                Some(protokoll::Rolle::Frei) => t!("in der Frage: frei", "in the question: free"),
                None => t!("nicht in der Frage", "not in the question"),
            };
            // Verlauf und Laufgröße sind in der Frage nie als Ganzes bekannt: Der Verlauf
            // bekommt seinen Startwert, die Laufgröße ist nur der Rahmen.
            let zahl = info.lauf == protokoll::Laufrolle::Keine;
            let ist_lauf = matches!(info.lauf, protokoll::Laufrolle::Laufgroesse { .. });
            let startwert = matches!(info.lauf, protokoll::Laufrolle::Verlauf { .. })
                .then(|| view! { <crate::zeichnen::StartwertAnlegen info=info.clone()/> });
            let lauf_satz = ist_lauf.then(|| view! {
                <p class="rest">{t!("Eine Laufgröße ist der Rahmen der Verläufe, kein Wert der Frage. Ihre Grenzen stehen in den Eigenschaften.", "A domain is the frame of the fields, not a value of the question. Its bounds are in the properties.")}</p>
            });
            let mit_bereich = mit_bereich && zahl;
            let stetig_waehlbar = stetig_waehlbar && zahl;
            view! {
                <p class="karte-rolle" data-karte-rolle="">{rollentext}</p>
                {startwert}
                {lauf_satz}
                <div class="karte-wert" style:display=if zahl { "" } else { "none" }>
                    <label>
                        {t!("Wert ", "Value ")}
                        <input
                            type="text"
                            inputmode="decimal"
                            data-karte-wert=""
                            placeholder=t!("als bekannt", "as known")
                            prop:value=move || feld.get()
                            on:input:target=move |ev| {
                                einheit_falsch.set(None);
                                feld.set(ev.target().value());
                            }
                            on:keydown=move |ev| if ev.key() == "Enter" { setze() }
                        />
                        " " {crate::format::einheit_schoen(&info.einheit)}
                    </label>
                    <button type="button" data-karte="bekannt-wert" on:click=move |_| setze2()>{t!("setzen", "set")}</button>
                </div>
                {move || einheit_falsch.get().map(|satz| view! { <p class="fehler-satz" data-karte-einheit="">{satz}</p> })}
                <div class="karte-knoepfe">
                    {(!ist_lauf).then(|| view! {
                        <button type="button" data-karte="gesucht" class:aktiv=ist_gesucht on:click=move |_| {
                            if let Some(g) = gesucht { g.0.set(Some(i_g.clone())); }
                        }>{t!("gesucht", "sought")}</button>
                    })}
                    {zahl.then(|| view! {
                        <button type="button" data-karte="bekannt" class:aktiv=ist_bekannt title=t!("als bekannt, mit dem Wert aus dem Punkt", "as known, with the value from the point") on:click=move |_| {
                            if let Some(b) = bekannt { b.0.set(Some(vec![i_b.clone()])); }
                        }>{t!("bekannt", "known")}</button>
                    })}
                    {mit_bereich.then(|| view! {
                        <button type="button" data-karte="bereich" class:aktiv=move || ist_bereich.get()
                            title=t!("bekannt über einer Spanne von … bis …: die Antwort nennt kleinsten und größten Wert und je Nachweis die schlechteste Stelle", "known over a span from … to …: the answer gives the smallest and largest value and the worst point per check")
                            on:click=move |_| {
                                if let Some(u) = ueber_bereich { u.0.set(Some(i_u.clone())); }
                            }>{t!("über Bereich", "over range")}</button>
                    })}
                    {(stetig_waehlbar && optimieren.is_some()).then(|| view! {
                        <button type="button" data-karte=t!("optimieren", "optimise") class:aktiv=optimiert.clone() on:click=move |_| {
                            if let Some(o) = optimieren { o.0.set(Some(i_o.clone())); }
                        }>{t!("optimieren", "optimise")}</button>
                    })}
                    {move || rolle.get().is_some().then(|| {
                        let n_e = n_e.clone();
                        view! {
                            <button type="button" data-karte="heraus"
                                title=t!("Die Größe ist dann weder bekannt noch gesucht; die Antwort rechnet sie mit, wo sie aus dem Modell folgt.", "The quantity is then neither known nor sought; the answer still computes it where it follows from the model.")
                                on:click=move |_| {
                                if let Some(e) = entfernen { e.0.set(Some(vec![n_e.clone()])); }
                            }>{t!("aus der Frage nehmen", "remove from the question")}</button>
                        }
                    })}
                </div>
                {move || (stetig_waehlbar && optimiert() && ohne_ziel()).then(|| view! {
                    <p class="karte-hinweis">{t!("Zum Optimieren fehlt noch ein Ziel: links unter „Optimierung“.", "A goal is still missing for optimising: on the left under “Optimisation”.")}</p>
                })}
            }
            .into_any()
        }
        Ebenenelement::Block(b) if b.form == protokoll::BlockForm::Ungleichung => {
            let anfrage = use_context::<crate::teile::NachweisAnfrage>();
            let voll = protokoll::BlockName::neu(in_frage_name(ort, b.name.name().als_str()));
            let mut info = b.clone();
            info.herkunft = herkunft_am(ort, b.name.name().als_str());
            info.name = protokoll::Blockkennung::Modell(voll.clone());
            let drin = {
                let voll = voll.clone();
                Memo::new(move |_| frage.with(|f| f.nachweise.contains(&voll)))
            };
            let antwortstand = use_context::<crate::werkzeuge::Antwortstand>();
            let voll_fehlt = voll.clone();
            view! {
                <p class="karte-rolle" data-karte-rolle="">
                    {move || if drin.get() { t!("in der Frage: Nachweis", "in the question: check") } else { t!("nicht in der Frage", "not in the question") }}
                </p>
                <div class="karte-knoepfe">
                    {move || if drin.get() {
                        let voll = voll.clone();
                        view! {
                            <button type="button" data-karte="nachweis-weg" on:click=move |_| {
                                if let Some(a) = anfrage { a.0.set(Some(crate::teile::NachweisBitte::Weg(voll.clone()))); }
                            }>{t!("Nachweis aus der Frage nehmen", "remove check from the question")}</button>
                        }.into_any()
                    } else {
                        let info = info.clone();
                        view! {
                            <button type="button" data-karte="nachweis-dazu" on:click=move |_| {
                                if let Some(a) = anfrage { a.0.set(Some(crate::teile::NachweisBitte::Dazu(Box::new(info.clone())))); }
                            }>{t!("Nachweis in die Frage", "Check into the question")}</button>
                        }.into_any()
                    }}
                </div>
                {move || {
                    let st = antwortstand?;
                    let n = st.antwort.try_with(|a| {
                        a.as_ref().and_then(|a| a.nicht_auswertbar.iter().find(|n| n.nachweis == voll_fehlt).cloned())
                    })??;
                    Some(crate::teile::nicht_auswertbar(&n))
                }}
            }
            .into_any()
        }
        _ => ().into_any(),
    };
    view! {
        <div class="frage-karte kaertchen" data-frage-karte="" style=move || { let (x, y) = lage.get(); format!("left: {x}px; top: {y}px;") }>
            <button type="button" class="karte-zu" title=t!("schließen", "close") on:click=schliessen>"×"</button>
            {kaertchen(&element, wert.as_ref())}
            {knoepfe}
        </div>
    }
}

/// Das kleine Bild vor dem Zeichen einer Größe mit Rolle, Mitte bei (`x`, `y`): eine Welle
/// für einen Verlauf, ein Pfeil (die Achse) für eine Laufgröße; nichts für eine Zahl.
fn rollenbild(rolle: &protokoll::Laufrolle, x: f64, y: f64) -> Option<impl IntoView + use<>> {
    let (d, titel) = match rolle {
        protokoll::Laufrolle::Keine => return None,
        protokoll::Laufrolle::Verlauf { lauf } => (
            format!("M{:.1},{:.1} q2,-7 4,0 t4,0", x - 4.0, y),
            t!(
                format!("Verlauf über {lauf}: ein Wert an jeder Stelle"),
                format!("Field over {lauf}: a value at every point")
            ),
        ),
        protokoll::Laufrolle::Laufgroesse { von, bis } => (
            format!(
                "M{:.1},{:.1} h8 m-3,-3 l3,3 l-3,3 M{:.1},{:.1} v6",
                x - 4.0,
                y,
                x - 4.0,
                y - 3.0
            ),
            t!(
                format!("Laufgröße (Domain) von {von} bis {bis}: Verläufe laufen über sie"),
                format!("Domain from {von} to {bis}: fields run over it")
            ),
        ),
    };
    Some(view! {
        <path class="rollenbild" data-rollenbild="" d=d><title>{titel}</title></path>
    })
}
