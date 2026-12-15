//! Variantentabellen in der Frage (V2 Teil B): je Tabelle eine Karte mit Rollenwahl. Die
//! Rolle „bekannt“ wählt eine Zeile und zeigt ihre Werte; „offen“ lässt die Tabelle aus der
//! Frage. Eine Tabelle, die als Spalte einer anderen steht, ist durch deren Zeile bestimmt
//! und nur zu lesen.
//!
//! Erweiterbar: Weitere Rollen (Bereich, optimieren über eine Zeilenteilmenge, V4) kommen
//! als weitere Zweige von [`Tabellenrolle`] dazu; die Karte zeigt je Rolle ihren Teil.

use std::collections::HashMap;
use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    AuswahlInfo, AuswahlName, Ebenenwahl, Ordnerstand, PunktInfo, Variantenanfrage, Wahl,
    ZeilenName,
};

use super::Fragelage;
use super::zustand::Fragestand;
use crate::arbeit::{Abfrage, use_abfrage};
use crate::fenster::Fensterzustand;
use crate::format::{self, knapp};
use crate::projekt::OrdnerZeiger;
use crate::sprache::dezimal;

/// Die Rolle einer Variantentabelle in der Frage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tabellenrolle {
    /// Nicht in der Frage: keine Zeile gewählt.
    Offen,
    /// Eine Zeile ist gewählt; ihre Werte gelten.
    Bekannt,
}

impl Tabellenrolle {
    /// Die Rollen, die die Karte anbietet, in dieser Reihenfolge.
    pub const ALLE: [Self; 2] = [Self::Bekannt, Self::Offen];

    /// Name auf dem Knopf.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Offen => t!("offen", "open"),
            Self::Bekannt => t!("bekannt", "known"),
        }
    }

    /// Erklärung im Tooltip.
    #[must_use]
    pub fn erklaerung(self) -> &'static str {
        match self {
            Self::Offen => t!(
                "Die Tabelle steht nicht in der Frage.",
                "The table is not part of the question."
            ),
            Self::Bekannt => t!(
                "Eine Zeile ist gewählt: Ihre Werte gelten in der Frage.",
                "A row is picked: its values hold in the question."
            ),
        }
    }

    /// Die Rolle einer Tabelle in der Frage; `vom_punkt`: der Startpunkt wählt sie.
    #[must_use]
    pub fn von(stand: &Fragestand, tabelle: &AuswahlName, vom_punkt: bool) -> Self {
        if vom_punkt || stand.frage.wahlen.iter().any(|w| &w.auswahl == tabelle) {
            Self::Bekannt
        } else {
            Self::Offen
        }
    }
}

type Schluessel = (OrdnerZeiger, protokoll::DateiPfad, Ordnerstand);

/// Was die Karten aus dem Text einer Tabelle brauchen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tabellentext {
    /// Die äußere Tabelle, in deren Spalten sie steht.
    bestimmt_von: Option<String>,
    /// Die Spalten (Größen und Tabellen).
    spalten: Vec<Kartenspalte>,
    /// Je Zeilenname die Zellen, wie sie im Text stehen.
    zeilen: HashMap<String, Vec<String>>,
}

/// Eine Spalte, wie die Karte sie braucht.
#[derive(Debug, Clone, PartialEq, Default)]
struct Kartenspalte {
    /// Name der Größe oder Tabelle.
    name: String,
    /// Die Einheit blanker Zahlen (im Kopf, sonst die der Größe); leer ohne.
    zahleneinheit: String,
    /// Die Einheit der Größe (in ihr kommen gerechnete Werte).
    einheit: String,
    /// Ob die Spalte eine Größe ist (sonst eine Tabelle).
    groesse: bool,
}

/// Je Tabelle ihr Text.
type Bestimmt = Arc<HashMap<String, Tabellentext>>;

/// Die Tabellen der obersten Ebene, wie sie im Text stehen (liest neu nur, wenn sich das
/// Modell ändert, nicht mit jeder Wahl).
fn use_bestimmt() -> Signal<Abfrage<Option<Result<Bestimmt, String>>>> {
    let fenster = use_context::<Fensterzustand>();
    use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let offen = projekt.offen()?;
            Some((
                OrdnerZeiger(Arc::clone(&offen.projekt.ordner)),
                offen.datei.clone()?,
                (fenster.stand)(),
            ))
        },
        |k: Option<Schluessel>| {
            k.map(|(ordner, datei, _)| {
                ordner
                    .0
                    .bestand()
                    .variantentabellen(&Variantenanfrage {
                        datei,
                        ebene: Ebenenwahl::Oberste,
                        punkt: None,
                        kurz: false,
                    })
                    .map(|l| {
                        Arc::new(
                            l.tabellen
                                .into_iter()
                                .map(|t| {
                                    let text = Tabellentext {
                                        bestimmt_von: t.bestimmt_von,
                                        spalten: t
                                            .spalten
                                            .into_iter()
                                            .map(|s| Kartenspalte {
                                                zahleneinheit: s.zahleneinheit().to_owned(),
                                                groesse: matches!(
                                                    s.art,
                                                    protokoll::Spaltenart::Groesse
                                                ),
                                                einheit: s.einheit,
                                                name: s.name,
                                            })
                                            .collect(),
                                        zeilen: t
                                            .zeilen
                                            .into_iter()
                                            .map(|z| {
                                                (
                                                    z.name,
                                                    z.zellen.into_iter().map(|c| c.text).collect(),
                                                )
                                            })
                                            .collect(),
                                    };
                                    (t.name, text)
                                })
                                .collect(),
                        )
                    })
                    .map_err(|f| f.to_string())
            })
        },
    )
}

/// Je Größe einer Formelspalte ihr gerechneter Wert (in der Einheit der Größe).
type Gerechnet = Arc<HashMap<String, f64>>;

/// Schlüssel der gerechneten Formelzellen: die Frage und die Größen der Formelspalten.
type Zellenschluessel = (
    OrdnerZeiger,
    protokoll::Frage,
    Ordnerstand,
    Vec<protokoll::GroesseName>,
);

/// Rechnet die Formelspalten aller Tabellen für die Zeilen, die die Frage wählt.
fn use_zellenwerte(
    bestimmt: Signal<Abfrage<Option<Result<Bestimmt, String>>>>,
) -> Signal<Abfrage<Option<Result<Gerechnet, String>>>> {
    let lage = Fragelage::hole();
    use_abfrage(
        move || -> Option<Zellenschluessel> {
            let Abfrage::Da(Some(Ok(texte))) = &*bestimmt.read() else {
                return None;
            };
            let mut namen: Vec<protokoll::GroesseName> = texte
                .values()
                .flat_map(|t| {
                    t.spalten.iter().enumerate().filter(move |(i, s)| {
                        s.groesse
                            && t.zeilen.values().any(|z| {
                                z.get(*i).is_some_and(|c| {
                                    zahl_mit_einheit(c.trim(), &s.zahleneinheit).is_none()
                                })
                            })
                    })
                })
                .map(|(_, s)| protokoll::GroesseName::neu(&s.name))
                .collect();
            if namen.is_empty() {
                return None;
            }
            namen.sort_by(|a, b| a.als_str().cmp(b.als_str()));
            namen.dedup();
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((o.ordner, s.frage, lage.ordnerstand(), namen))
        },
        |k| {
            k.map(|(ordner, frage, _, namen)| {
                ordner
                    .0
                    .bestand()
                    .zellenwerte(&frage, &namen)
                    .map(|w| {
                        Arc::new(
                            w.into_iter()
                                .map(|(g, x)| (g.als_str().to_owned(), x))
                                .collect(),
                        )
                    })
                    .map_err(|f| f.to_string())
            })
        },
    )
}

/// Die Karten aller Variantentabellen der Frage.
#[component]
pub fn Tabellenkarten(
    stand: Fragestand,
    auswahlen: Vec<AuswahlInfo>,
    punkte: Vec<PunktInfo>,
) -> Element {
    let bestimmt = use_bestimmt();
    let gerechnet = use_zellenwerte(bestimmt);
    if auswahlen.is_empty() {
        return rsx! {};
    }
    let durch: Bestimmt = match &*bestimmt.read() {
        Abfrage::Da(Some(Ok(m))) => Arc::clone(m),
        _ => Arc::default(),
    };
    let gerechnet: Gerechnet = match &*gerechnet.read() {
        Abfrage::Da(Some(Ok(w))) => Arc::clone(w),
        _ => Arc::default(),
    };
    // Erst die wählbaren Tabellen, danach die durch eine andere bestimmten.
    let mut auswahlen = auswahlen;
    auswahlen.sort_by_key(|a| {
        durch
            .get(a.name.als_str())
            .is_some_and(|t| t.bestimmt_von.is_some())
    });
    // Die Zeilen, die der Startpunkt der Frage wählt.
    let start: Vec<Wahl> = stand
        .frage
        .start
        .as_ref()
        .and_then(|s| punkte.iter().find(|p| &p.name == s))
        .map(|p| p.wahlen.clone())
        .unwrap_or_default();
    let punktname = stand.frage.start.as_ref().map(ToString::to_string);
    rsx! {
        crate::fragen::abschnitt::Abschnitt {
            art: crate::fragen::abschnitt::Art::Wahlen,
            titel: t!("Varianten", "Variants").to_owned(),
            anzahl: Some(auswahlen.len()),
            div { class: "tabellenkarten",
                for a in auswahlen.iter() {
                    Tabellenkarte {
                        key: "{a.name}",
                        stand: stand.clone(),
                        a: a.clone(),
                        text: durch.get(a.name.als_str()).cloned().unwrap_or_default(),
                        gerechnet: Arc::clone(&gerechnet),
                        bestimmt: durch.get(a.name.als_str()).and_then(|t| t.bestimmt_von.clone()).map(|aussen| {
                            let zeile = gewaehlte_zeile(&stand, &start, &aussen);
                            let wert = zeile.as_ref().and_then(|z| {
                                let o = durch.get(&aussen)?;
                                let i = o.spalten.iter().position(|s| s.name.eq_ignore_ascii_case(a.name.als_str()))?;
                                o.zeilen.get(z)?.get(i).cloned()
                            });
                            (aussen, wert)
                        }),
                        vom_punkt: start.iter().find(|w| w.auswahl == a.name).zip(punktname.clone()).map(|(w, p)| (p, w.zeile.clone())),
                    }
                }
            }
        }
    }
}

/// Die Karte einer Tabelle: Kopf mit Name und Rolle, darunter der Teil der Rolle.
#[component]
fn Tabellenkarte(
    stand: Fragestand,
    a: AuswahlInfo,
    text: Tabellentext,
    gerechnet: Gerechnet,
    bestimmt: Option<(String, Option<String>)>,
    vom_punkt: Option<(String, ZeilenName)>,
) -> Element {
    let lage = Fragelage::hole();
    let rolle = Tabellenrolle::von(&stand, &a.name, vom_punkt.is_some());
    let eigene: Option<ZeilenName> = stand
        .frage
        .wahlen
        .iter()
        .find(|w| w.auswahl == a.name)
        .map(|w| w.zeile.clone());
    // Ohne eigene Wahl gilt die Zeile des Startpunkts; „offen“ geht dann nicht.
    let punkt = vom_punkt.filter(|_| eigene.is_none());
    let gewaehlt = eigene.or_else(|| punkt.as_ref().map(|(_, z)| z.clone()));
    let name = a.name.clone();
    let erste = a.zeilen.eintraege().first().cloned();
    if let Some((aussen, zeile)) = bestimmt {
        let werte = zeile
            .as_ref()
            .map(|z| zellen(&text, z.trim_matches('"'), &gerechnet))
            .unwrap_or_default();
        return rsx! {
            div { class: "tabellenkarte bestimmt",
                div { class: "tabellenkarte-kopf",
                    span { class: "tabellenkarte-name", "▦ {a.name}" }
                    if let Some(z) = &zeile {
                        span { class: "tabellenkarte-zeile mono", "{z}" }
                    }
                }
                p { class: "leise klein",
                    {t!(
                        format!("bestimmt durch {aussen}"),
                        format!("determined by {aussen}")
                    )}
                }
                Wertetabelle { werte }
            }
        };
    }
    rsx! {
        div { class: "tabellenkarte",
            div { class: "tabellenkarte-kopf",
                span { class: "tabellenkarte-name", title: t!("Variantentabelle", "Variant table"), "▦ {a.name}" }
                span { class: "tabellenkarte-zeilen leise", {zeilenzahl(a.zeilen.gesamt())} }
                div { class: "tabellenkarte-rollen", role: "radiogroup",
                    for r in Tabellenrolle::ALLE {
                        button {
                            key: "{r.name()}",
                            r#type: "button",
                            class: if r == rolle { "an" } else { "" },
                            disabled: r == Tabellenrolle::Offen && punkt.is_some(),
                            title: if r == Tabellenrolle::Offen && punkt.is_some() { t!("Der Startpunkt wählt eine Zeile; ohne Startpunkt lässt sich die Tabelle aus der Frage nehmen.", "The start point picks a row; without a start point the table can be left out of the question.") } else { r.erklaerung() },
                            onclick: {
                                let name = name.clone();
                                let erste = erste.clone();
                                move |_| {
                                    if r == rolle {
                                        return;
                                    }
                                    let name = name.clone();
                                    match r {
                                        Tabellenrolle::Offen => lage.aendere(move |s| s.ohne_wahl(&name)),
                                        Tabellenrolle::Bekannt => {
                                            let Some(z) = erste.clone() else { return };
                                            lage.aendere(move |s| s.waehle(Wahl { auswahl: name, zeile: z }));
                                        }
                                    }
                                }
                            },
                            {r.name()}
                        }
                    }
                }
            }
            match rolle {
                Tabellenrolle::Bekannt => rsx! {
                    Zeilenwahl { a: a.clone(), text: text.clone(), gerechnet: Arc::clone(&gerechnet), gewaehlt }
                    if let Some((p, _)) = &punkt {
                        p { class: "leise klein", {t!(format!("aus Punkt {p}"), format!("from point {p}"))} }
                    }
                },
                Tabellenrolle::Offen => rsx! {},
            }
        }
    }
}

fn zeilenzahl(n: usize) -> String {
    if n == 1 {
        t!("1 Zeile", "1 row").to_owned()
    } else {
        t!(format!("{n} Zeilen"), format!("{n} rows"))
    }
}

/// Rolle „bekannt“: die Zeile wählen, darunter ihre Werte.
#[component]
fn Zeilenwahl(
    a: AuswahlInfo,
    text: Tabellentext,
    gerechnet: Gerechnet,
    gewaehlt: Option<ZeilenName>,
) -> Element {
    let lage = Fragelage::hole();
    let zeilen: Vec<ZeilenName> = a.zeilen.eintraege().to_vec();
    let rest = a.zeilen.weggelassen();
    let im_feld = gewaehlt.as_ref().is_none_or(|z| zeilen.contains(z));
    // Bei gekürzter Liste steht die gewählte Zeile womöglich nur nicht im Feld.
    let ausserhalb = (!im_feld && rest > 0).then(|| gewaehlt.clone()).flatten();
    let fehlt = !im_feld && rest == 0;
    // Die Zellen wie im Text (Formeln, Zeilen anderer Tabellen); ohne Text die Zahlen.
    let werte: Vec<(String, String, String)> = gewaehlt
        .as_ref()
        .map(|z| {
            let aus_text = zellen(&text, z.als_str(), &gerechnet);
            if !aus_text.is_empty() {
                return aus_text;
            }
            let (Some(zeile), Some(tabelle)) = (a.katalogzeile(z), a.katalog.as_ref()) else {
                return Vec::new();
            };
            tabelle
                .spalten
                .iter()
                .zip(&zeile.werte)
                .map(|(s, w)| (s.to_string(), zellwert(*w), String::new()))
                .collect()
        })
        .unwrap_or_default();
    let name = a.name.clone();
    rsx! {
        div { class: "tabellenkarte-teil",
            select {
                aria_label: t!(format!("Zeile von {}", a.name), format!("Row of {}", a.name)),
                onchange: move |e: Event<FormData>| {
                    let text = e.value();
                    if text.is_empty() { return; }
                    let w = Wahl { auswahl: name.clone(), zeile: ZeilenName::neu(text) };
                    lage.aendere(move |s| s.waehle(w));
                },
                for z in zeilen.iter() {
                    option { key: "{z}", value: "{z}", selected: gewaehlt.as_ref() == Some(z), "{z}" }
                }
                if let Some(z) = ausserhalb {
                    option { key: "{z}", value: "{z}", selected: true, "{z}" }
                }
            }
            if rest > 0 {
                span { class: "leise klein", {t!(format!(" {rest} weitere Zeilen nicht im Feld"), format!(" {rest} more rows not in the field"))} }
            }
            if fehlt {
                p { class: "meldung hinweis",
                    {t!(
                        format!("Die Zeile „{}“ gibt es in {} nicht.", gewaehlt.clone().map(|z| z.to_string()).unwrap_or_default(), a.name),
                        format!("There is no row “{}” in {}.", gewaehlt.clone().map(|z| z.to_string()).unwrap_or_default(), a.name)
                    )}
                }
            }
            Wertetabelle { werte }
        }
    }
}

/// Spalte, Wert und Tooltip einer Zeile: Zahlen wie überall („2 mm“, Einheit des Kopfs,
/// sonst der Größe), Formelzellen mit ihrem gerechneten Wert (die Formel im Tooltip), Zeilen
/// anderer Tabellen wie sie dastehen.
fn zellen(
    text: &Tabellentext,
    zeile: &str,
    gerechnet: &Gerechnet,
) -> Vec<(String, String, String)> {
    let Some(z) = text
        .zeilen
        .get(zeile)
        .or_else(|| text.zeilen.get(zeile.trim_matches('"')))
    else {
        return Vec::new();
    };
    text.spalten
        .iter()
        .zip(z)
        .map(|(s, c)| {
            let c = c.trim();
            let (w, titel) = if let Some(w) = zahl_mit_einheit(c, &s.zahleneinheit) {
                (w, String::new())
            } else if !s.groesse {
                (c.trim_matches('"').to_owned(), String::new())
            } else if let Some(x) = gerechnet.get(&s.name) {
                (format::mit_einheit(*x, &s.einheit, 4), c.to_owned())
            } else {
                (c.to_owned(), String::new())
            };
            (s.name.clone(), w, titel)
        })
        .collect()
}

/// Eine Zahl, blank (in `einheit`) oder mit eigener Einheit (`1.5[m]`), lesbar: `1,5 m`;
/// `None` für alles andere (Formeln, Zeilennamen).
fn zahl_mit_einheit(zelle: &str, einheit: &str) -> Option<String> {
    let (zahl, eigene) = match zelle.split_once('[') {
        Some((z, rest)) => (z.trim(), rest.strip_suffix(']')?.trim()),
        None => (zelle, einheit),
    };
    protokoll::dezimalpunkt(zahl).parse::<f64>().ok()?;
    let zahl = dezimal(zahl);
    Some(if eigene.is_empty() || eigene == "1" {
        zahl
    } else {
        format!("{zahl} {}", format::einheit_schoen(eigene))
    })
}

/// Die Werte einer Zeile als kleine Tabelle.
#[component]
fn Wertetabelle(werte: Vec<(String, String, String)>) -> Element {
    if werte.is_empty() {
        return rsx! {};
    }
    rsx! {
        table { class: "tabellenkarte-werte",
            for (s, w, titel) in werte.iter() {
                tr { key: "{s}",
                    td { class: "mono", "{s}" }
                    td { class: "zahl", title: "{titel}", "{w}" }
                }
            }
        }
    }
}

/// Die Zeile, die die Frage (oder ihr Startpunkt) in der Tabelle `tabelle` wählt.
fn gewaehlte_zeile(stand: &Fragestand, start: &[Wahl], tabelle: &str) -> Option<String> {
    stand
        .frage
        .wahlen
        .iter()
        .chain(start)
        .find(|w| w.auswahl.als_str().eq_ignore_ascii_case(tabelle))
        .map(|w| w.zeile.to_string())
}

/// Wert einer Zelle in der Karte: eine Zahl in der Schreibweise der Sprache; eine
/// Formelzelle (ohne festen Wert) als „Formel“.
fn zellwert(w: f64) -> String {
    if w.is_finite() {
        dezimal(&knapp(w))
    } else {
        t!("aus Formel", "from formula").to_owned()
    }
}
