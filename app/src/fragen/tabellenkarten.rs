//! Variantentabellen in der Frage (V2 Teil B): je Tabelle eine Karte mit Rollenwahl. Die
//! Rolle „bekannt“ wählt eine Zeile und zeigt ihre Werte; „offen“ lässt die Tabelle aus der
//! Frage. Eine Tabelle, die als Spalte einer anderen steht, ist durch deren Zeile bestimmt
//! und nur zu lesen.
//!
//! Die Rollen „Bereich“ und „optimieren“ (V4) machen die Tabelle zu einer Achse der Frage
//! (`range`/`optimize`) über alle Zeilen oder eine Teilmenge; die Antwort ist dann die
//! Variantentabelle in der Mitte.

use std::collections::HashMap;
use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    Achsenangabe, AuswahlInfo, AuswahlName, Ebenenwahl, Frage, Frageachse, Ordnerstand, PunktInfo,
    Variantenanfrage, Wahl, ZeilenName,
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
    /// Keine Zeile gewählt (alte gespeicherte Frage, kein Punkt): Zustand „Zeile wählen“,
    /// keine Rolle, die die Karte anbietet.
    Offen,
    /// Eine Zeile ist gewählt; ihre Werte gelten.
    Bekannt,
    /// Jede Zeile (oder eine Teilmenge) wird gerechnet (`range`).
    Bereich,
    /// Die beste Zeile wird gesucht (`optimize`), ohne Ziel die erste passende.
    Optimieren,
}

impl Tabellenrolle {
    /// Die Rollen, die die Karte anbietet, in dieser Reihenfolge.
    pub const ALLE: [Self; 3] = [Self::Bekannt, Self::Bereich, Self::Optimieren];

    /// Name auf dem Knopf.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Offen => t!("offen", "open"),
            Self::Bekannt => t!("bekannt", "known"),
            Self::Bereich => t!("Bereich", "range"),
            Self::Optimieren => t!("optimieren", "optimize"),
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
            Self::Bereich => t!(
                "Jede Zeile (oder die gewählten) wird gerechnet; die Antwort ist eine Tabelle mit einer Zeile je Variante.",
                "Each row (or the chosen ones) is computed; the answer is a table with one row per variant."
            ),
            Self::Optimieren => t!(
                "Die beste Zeile wird gesucht (mit dem Ziel aus „Bestes“), ohne Ziel die erste passende. Alle Achsen der Frage suchen dann.",
                "The best row is searched (with the goal from “Best”), without a goal the first fitting one. All axes of the question then search."
            ),
        }
    }

    /// Die Rolle einer Tabelle in der Frage; `vom_punkt`: der Startpunkt wählt sie.
    #[must_use]
    pub fn von(stand: &Fragestand, tabelle: &AuswahlName, vom_punkt: bool) -> Self {
        // Eine Achse zuerst: Die Variantentabelle schreibt die Zeile ihres Arbeitspunkts
        // als Wahl in die Frage.
        if let Some(a) = stand.frage.achse(tabelle.als_str()) {
            return if a.suche {
                Self::Optimieren
            } else {
                Self::Bereich
            };
        }
        if vom_punkt || stand.frage.wahlen.iter().any(|w| &w.auswahl == tabelle) {
            Self::Bekannt
        } else {
            Self::Offen
        }
    }
}

/// Macht `tabelle` zur Achse der Frage (`suche`: `optimize`, sonst `range`) über `zeilen`
/// (leer: alle; `None`: die bisherige Teilmenge). Ihre Wahl weicht. Die anderen Achsen
/// folgen der Art, denn der Kern mischt `range` und `optimize` nicht.
pub fn mit_achse(
    f: &mut Frage,
    tabelle: &AuswahlName,
    suche: bool,
    zeilen: Option<Vec<ZeilenName>>,
) {
    f.wahlen.retain(|w| &w.auswahl != tabelle);
    for a in &mut f.achsen {
        a.suche = suche;
    }
    let neu = |zeilen: Vec<ZeilenName>| Frageachse {
        angabe: Achsenangabe::Tabelle {
            tabelle: tabelle.clone(),
            zeilen,
        },
        suche,
    };
    match f.achsen.iter_mut().find(|a| a.name() == tabelle.als_str()) {
        Some(a) => {
            if let Some(z) = zeilen {
                *a = neu(z);
            }
        }
        None => f.achsen.push(neu(zeilen.unwrap_or_default())),
    }
}

/// Nimmt die Achse `tabelle` aus der Frage.
pub fn ohne_achse(f: &mut Frage, tabelle: &AuswahlName) {
    f.achsen.retain(|a| a.name() != tabelle.als_str());
}

/// Die Zeilenteilmenge der Achse `tabelle` (leer: alle).
fn teilmenge(f: &Frage, tabelle: &AuswahlName) -> Vec<ZeilenName> {
    match f.achse(tabelle.als_str()).map(|a| &a.angabe) {
        Some(Achsenangabe::Tabelle { zeilen, .. }) => zeilen.clone(),
        _ => Vec::new(),
    }
}

/// Schaltet eine Zeile in der Teilmenge um. `alle`: die Zeilen der Tabelle in ihrer
/// Reihenfolge. Die Teilmenge bleibt in Tabellenreihenfolge; sind alle gewählt, ist sie leer.
/// `None`, wenn keine Zeile mehr übrig wäre.
fn umgeschaltet(
    jetzt: &[ZeilenName],
    alle: &[ZeilenName],
    zeile: &ZeilenName,
) -> Option<Vec<ZeilenName>> {
    let drin = |z: &ZeilenName| {
        if jetzt.is_empty() {
            true
        } else {
            jetzt.contains(z)
        }
    };
    let neu: Vec<ZeilenName> = alle
        .iter()
        .filter(|z| if *z == zeile { !drin(z) } else { drin(z) })
        .cloned()
        .collect();
    if neu.is_empty() {
        None
    } else if neu.len() == alle.len() {
        Some(Vec::new())
    } else {
        Some(neu)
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

/// Die Kennung der Karte einer Tabelle im Dokument.
fn karte_id(tabelle: &str) -> String {
    let sauber: String = tabelle
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    format!("wn-frage-tabelle-{sauber}")
}

/// Rollt zur Karte der Tabelle, hebt sie kurz hervor und setzt den Fokus in ihr
/// Zeilenfeld (für „Zeile von … wählen“ aus „Was fehlt“).
pub fn zeige_karte(tabelle: &str) {
    let id = karte_id(tabelle);
    let skript = format!(
        "const k = document.getElementById('{id}'); if (k) {{ k.scrollIntoView({{block: 'center'}}); k.classList.add('hervor'); setTimeout(() => k.classList.remove('hervor'), 1600); const s = k.querySelector('select'); if (s) s.focus(); }}"
    );
    let _ = document::eval(&skript);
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
    // Welche Tabellen auf Gesuchtes wirken (im Ausschnitt der letzten Antwort); ohne
    // Antwort zählen alle als wirkend.
    let wirkend: Option<Vec<AuswahlName>> = Fragelage::hole().gute().map(|g| {
        g.nachbarquellen
            .iter()
            .filter_map(|q| match q {
                protokoll::Wirkungsquelle::Auswahl(a) => Some(a.clone()),
                protokoll::Wirkungsquelle::Groesse(_) => None,
            })
            .collect()
    });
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
                        wirkt: wirkend.as_ref().is_none_or(|w| w.contains(&a.name)) || stand.frage.achse(a.name.als_str()).is_some(),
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
    wirkt: bool,
) -> Element {
    let lage = Fragelage::hole();
    let mut aufgeklappt = use_signal(|| false);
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
            div { class: "tabellenkarte bestimmt", id: karte_id(a.name.als_str()),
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
    if !wirkt && !aufgeklappt() {
        return rsx! {
            button {
                r#type: "button",
                class: "tabellenkarte eingeklappt",
                title: t!("Die Tabelle wirkt in dieser Frage auf keine gesuchte Größe. Klick: trotzdem zeigen", "The table affects no sought quantity in this question. Click: show anyway"),
                onclick: move |_| aufgeklappt.set(true),
                span { class: "tabellenkarte-name", "▸ ▦ {a.name}" }
                span { class: "leise klein", {t!("wirkt nicht auf Gesuchtes", "affects nothing sought")} }
            }
        };
    }
    let achsen = stand.frage.achsen.len();
    rsx! {
        div { class: "tabellenkarte", id: karte_id(a.name.als_str()),
            div { class: "tabellenkarte-kopf",
                span { class: "tabellenkarte-name", title: t!("Variantentabelle", "Variant table"), "▦ {a.name}" }
                span { class: "tabellenkarte-zeilen leise", {zeilenzahl(a.zeilen.gesamt())} }
                div { class: "tabellenkarte-rollen", role: "radiogroup",
                    for r in Tabellenrolle::ALLE {
                        button {
                            key: "{r.name()}",
                            r#type: "button",
                            class: if r == rolle { "an" } else { "" },
                            title: r.erklaerung(),
                            onclick: {
                                let name = name.clone();
                                let erste = erste.clone();
                                let gewaehlt_jetzt = gewaehlt.clone();
                                move |_| {
                                    if r == rolle {
                                        return;
                                    }
                                    let name = name.clone();
                                    match r {
                                        Tabellenrolle::Offen => {}
                                        Tabellenrolle::Bekannt => {
                                            // Die Zeile des Arbeitspunkts bleibt, sonst die erste.
                                            let Some(z) = gewaehlt_jetzt.clone().or_else(|| erste.clone()) else { return };
                                            lage.aendere(move |s| {
                                                ohne_achse(&mut s.frage, &name);
                                                s.waehle(Wahl { auswahl: name, zeile: z });
                                            });
                                        }
                                        Tabellenrolle::Bereich | Tabellenrolle::Optimieren => {
                                            let suche = r == Tabellenrolle::Optimieren;
                                            lage.aendere(move |s| mit_achse(&mut s.frage, &name, suche, None));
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
                Tabellenrolle::Bereich | Tabellenrolle::Optimieren => rsx! {
                    if achsen > 1 {
                        p { class: "leise klein achsenart",
                            {t!("Bereich und optimieren lassen sich noch nicht mischen: Alle Achsen der Frage wechseln gemeinsam.", "Range and optimize cannot be mixed yet: all axes of the question switch together.")}
                        }
                    }
                    Zeilenteilmenge { a: a.clone(), zeilen: teilmenge(&stand.frage, &a.name), suche: rolle == Tabellenrolle::Optimieren }
                },
                Tabellenrolle::Offen => rsx! {
                    p { class: "meldung hinweis", {t!("Zeile wählen: Die Tabelle wirkt auf Gesuchtes, aber die Frage nennt keine Zeile.", "Pick a row: the table affects something sought, but the question names no row.")} }
                    Zeilenwahl { a: a.clone(), text: text.clone(), gerechnet: Arc::clone(&gerechnet), gewaehlt: None }
                },
            }
        }
    }
}

/// Rollen „Bereich“ und „optimieren“: welche Zeilen die Achse durchläuft (Suche, alle,
/// keine, je Zeile ein Haken).
#[component]
fn Zeilenteilmenge(a: AuswahlInfo, zeilen: Vec<ZeilenName>, suche: bool) -> Element {
    let lage = Fragelage::hole();
    let mut filter = use_signal(String::new);
    // „keine“: alle Haken weg, bis einer gesetzt ist (eine leere Achse rechnet der Kern nicht).
    let mut leer = use_signal(|| false);
    let alle: Vec<ZeilenName> = a.zeilen.eintraege().to_vec();
    let rest = a.zeilen.weggelassen();
    let gesamt = a.zeilen.gesamt();
    let f = filter().to_lowercase();
    let gezeigt: Vec<&ZeilenName> = alle
        .iter()
        .filter(|z| f.is_empty() || z.als_str().to_lowercase().contains(&f))
        .collect();
    let ist_leer = leer();
    let drin = |z: &ZeilenName| !ist_leer && (zeilen.is_empty() || zeilen.contains(z));
    let zahl = if ist_leer {
        0
    } else if zeilen.is_empty() {
        gesamt
    } else {
        zeilen.len()
    };
    let name = a.name.clone();
    let setze = move |neu: Vec<ZeilenName>| {
        let name = name.clone();
        leer.set(false);
        lage.aendere(move |s| mit_achse(&mut s.frage, &name, suche, Some(neu)));
    };
    rsx! {
        div { class: "tabellenkarte-teil zeilenteilmenge",
            div { class: "zeilenteilmenge-kopf",
                span { class: "leise klein",
                    if zahl == gesamt {
                        {t!(format!("alle {gesamt} Zeilen"), format!("all {gesamt} rows"))}
                    } else {
                        {t!(format!("{zahl} von {gesamt} Zeilen"), format!("{zahl} of {gesamt} rows"))}
                    }
                }
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: {
                        let mut setze = setze.clone();
                        move |_| setze(Vec::new())
                    },
                    {t!("alle", "all")}
                }
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: move |_| leer.set(true),
                    {t!("keine", "none")}
                }
            }
            if alle.len() > 8 {
                input {
                    r#type: "search",
                    placeholder: t!("Zeilen suchen …", "Search rows …"),
                    value: "{filter}",
                    oninput: move |e| filter.set(e.value()),
                }
            }
            div { class: "zeilenteilmenge-liste",
                for z in gezeigt.into_iter().cloned() {
                    label { key: "{z}",
                        input {
                            r#type: "checkbox",
                            checked: drin(&z),
                            onchange: {
                                let mut setze = setze.clone();
                                let alle = alle.clone();
                                let jetzt = if ist_leer { Vec::new() } else { zeilen.clone() };
                                let z = z.clone();
                                move |_| {
                                    let neu = if ist_leer {
                                        Some(vec![z.clone()])
                                    } else {
                                        umgeschaltet(&jetzt, &alle, &z)
                                    };
                                    if let Some(neu) = neu {
                                        setze(neu);
                                    }
                                }
                            },
                        }
                        span { class: "mono", "{z}" }
                    }
                }
            }
            if rest > 0 {
                span { class: "leise klein", {t!(format!("{rest} weitere Zeilen nicht im Feld; „alle“ nimmt sie mit"), format!("{rest} more rows not in the field; “all” includes them"))} }
            }
            if ist_leer {
                p { class: "meldung hinweis", {t!("Mindestens eine Zeile anhaken; bis dahin rechnet die Frage mit der bisherigen Auswahl.", "Tick at least one row; until then the question uses the previous selection.")} }
            }
            p { class: "leise klein",
                if suche {
                    {t!("Die Antwort sucht in der Mitte die beste Zeile.", "The answer in the middle searches the best row.")}
                } else {
                    {t!("Die Antwort in der Mitte rechnet jede dieser Zeilen.", "The answer in the middle computes each of these rows.")}
                }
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
                if gewaehlt.is_none() {
                    option { key: "{a.name}-leer", value: "", selected: true, {t!("– Zeile wählen –", "– pick a row –")} }
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn n(z: &str) -> ZeilenName {
        ZeilenName::neu(z)
    }

    #[test]
    fn teilmenge_umschalten() {
        let alle = [n("A"), n("B"), n("C")];
        // Alle gewählt (leer): B weg.
        assert_eq!(
            umgeschaltet(&[], &alle, &n("B")),
            Some(vec![n("A"), n("C")])
        );
        // B wieder dazu: alle, also leer.
        assert_eq!(
            umgeschaltet(&[n("A"), n("C")], &alle, &n("B")),
            Some(Vec::new())
        );
        // Die letzte bleibt.
        assert_eq!(umgeschaltet(&[n("A")], &alle, &n("A")), None);
    }

    #[test]
    fn achse_ersetzt_wahl_und_gleicht_art_an() {
        let mut f = Frage::leer(protokoll::ModellName::neu("m"));
        let form = AuswahlName::neu("Form");
        let stoff = AuswahlName::neu("Werkstoff");
        f.waehle(Wahl {
            auswahl: form.clone(),
            zeile: n("Rohr"),
        });
        mit_achse(&mut f, &stoff, false, None);
        mit_achse(&mut f, &form, true, Some(vec![n("Rohr"), n("Kreis")]));
        assert!(f.wahlen.is_empty());
        assert_eq!(f.achsen.len(), 2);
        assert!(f.achsen.iter().all(|a| a.suche), "Art angeglichen");
        assert_eq!(teilmenge(&f, &form), [n("Rohr"), n("Kreis")]);
        // Rolle wechseln behält die Teilmenge.
        mit_achse(&mut f, &form, false, None);
        assert_eq!(teilmenge(&f, &form), [n("Rohr"), n("Kreis")]);
        ohne_achse(&mut f, &form);
        assert_eq!(f.achsen.len(), 1);
    }
}
