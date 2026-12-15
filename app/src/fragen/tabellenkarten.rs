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
    /// Je Zeilenname die Größen, die nur diese Zeile verlangt (ohne was alle brauchen).
    braucht: HashMap<String, Vec<String>>,
    /// Die Umrisse der Skizzen der Ebene (für die Skizzenplätze der Tabelle).
    skizzenbilder: Arc<Vec<protokoll::WerkzeugInfo>>,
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
    /// Ob die Spalte ein Skizzenplatz ist (die Zelle ist der Name einer Skizze).
    skizze: bool,
    /// Beschreibung der Größe (steht vor dem Zeichen); leer ohne.
    beschreibung: String,
}

/// Je Tabelle ihr Text.
pub(super) type Bestimmt = Arc<HashMap<String, Tabellentext>>;

/// Die Tabellen der obersten Ebene, wie sie im Text stehen (liest neu nur, wenn sich das
/// Modell ändert, nicht mit jeder Wahl).
pub(super) fn use_bestimmt() -> Signal<Abfrage<Option<Result<Bestimmt, String>>>> {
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
                        let bilder = Arc::new(l.skizzenbilder);
                        Arc::new(
                            l.tabellen
                                .into_iter()
                                .map(|t| {
                                    let braucht = t
                                        .zeilen
                                        .iter()
                                        .map(|z| (z.name.clone(), z.braucht.clone()))
                                        .collect();
                                    let text = Tabellentext {
                                        skizzenbilder: Arc::clone(&bilder),
                                        braucht,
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
                                                skizze: matches!(
                                                    s.art,
                                                    protokoll::Spaltenart::Skizze(_)
                                                ),
                                                einheit: s.einheit,
                                                beschreibung: s.beschreibung,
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

/// Der Pfad des Umrisses der Skizze, die die Zeile `zeile` der Tabelle `tabelle` an einem
/// Skizzenplatz wählt; `None` ohne Platz oder ohne Umriss.
pub(super) fn skizzenpfad(bestimmt: &Bestimmt, tabelle: &str, zeile: &str) -> Option<String> {
    let t = bestimmt.get(tabelle)?;
    let spalte = t.spalten.iter().position(|s| s.skizze)?;
    let name = t
        .zeilen
        .get(zeile.trim_matches('"'))?
        .get(spalte)?
        .trim()
        .trim_matches('"');
    let w = t.skizzenbilder.iter().find(|w| w.name == name)?;
    Some(crate::bauen::varianten::umriss_pfad(&w.umriss))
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

/// Die Zeilen, die der Startpunkt der Frage wählt.
pub(super) fn start_wahlen(stand: &Fragestand, punkte: &[PunktInfo]) -> Vec<Wahl> {
    stand
        .frage
        .start
        .as_ref()
        .and_then(|s| punkte.iter().find(|p| &p.name == s))
        .map(|p| p.wahlen.clone())
        .unwrap_or_default()
}

/// Größen, die nur manche Zeilen einer Tabelle brauchen und die die gewählte Zeile nicht
/// braucht (Konzept 2b/Auftrag B7): Die Größenliste blendet sie aus, die Karte nennt sie unter
/// „nur für <Zeile>“. Steht die Tabelle unter Bereich oder optimieren, sind alle da.
pub(super) fn nicht_noetig(
    durch: &Bestimmt,
    stand: &Fragestand,
    start: &[Wahl],
) -> std::collections::HashSet<String> {
    let mut verlangt: HashMap<&str, bool> = HashMap::new();
    for (tabelle, t) in durch.iter() {
        let alle: std::collections::HashSet<&str> =
            t.braucht.values().flatten().map(String::as_str).collect();
        if alle.is_empty() {
            continue;
        }
        let achse = stand.frage.achse(tabelle).is_some();
        let zeile = gewaehlte_zeile(stand, start, tabelle);
        for g in alle {
            let noetig = achse
                || match &zeile {
                    None => true,
                    Some(z) => t
                        .braucht
                        .get(z.trim_matches('"'))
                        .is_none_or(|b| b.iter().any(|x| x == g)),
                };
            let e = verlangt.entry(g).or_insert(false);
            *e |= noetig;
        }
    }
    verlangt
        .into_iter()
        .filter(|(_, noetig)| !noetig)
        .map(|(g, _)| g.to_owned())
        .collect()
}

/// Ob eine Zelle die Größe frei lässt (`-`, `12..40`, `0..`, `..50`, `from (1, 2)`): Dann ist
/// die Größe in dieser Zeile eine gewöhnliche, nicht gekapselte Größe.
pub(crate) fn zelle_laesst_frei(zelle: &str) -> bool {
    let z = zelle.trim();
    z == "-" || z.starts_with("from") || (z.contains("..") && !z.contains('±'))
}

/// Spaltengrößen, die die gewählte Zeile ihrer Tabelle frei lässt (unter Bereich oder
/// optimieren: irgendeine Zeile): Sie stehen in der Größenliste wie jede freie Größe.
pub(super) fn freie_spalten(
    durch: &Bestimmt,
    stand: &Fragestand,
    start: &[Wahl],
) -> std::collections::HashSet<String> {
    let mut frei = std::collections::HashSet::new();
    for (tabelle, t) in durch.iter() {
        let achse = stand.frage.achse(tabelle).is_some();
        let zeile = gewaehlte_zeile(stand, start, tabelle);
        for (i, s) in t.spalten.iter().enumerate().filter(|(_, s)| s.groesse) {
            let hier = |c: Option<&Vec<String>>| {
                c.and_then(|z| z.get(i))
                    .is_some_and(|c| zelle_laesst_frei(c))
            };
            let ist_frei = match (&zeile, achse) {
                (Some(z), false) => hier(t.zeilen.get(z.trim_matches('"'))),
                _ => t.zeilen.values().any(|z| hier(Some(z))),
            };
            if ist_frei {
                frei.insert(s.name.clone());
            }
        }
    }
    frei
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
    let start: Vec<Wahl> = start_wahlen(&stand, &punkte);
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
                    Zeilenwahl { a: a.clone(), text: text.clone(), gerechnet: Arc::clone(&gerechnet), gewaehlt, stand: stand.clone() }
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
                    Zeilenwahl { a: a.clone(), text: text.clone(), gerechnet: Arc::clone(&gerechnet), gewaehlt: None, stand: stand.clone() }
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
    stand: Fragestand,
) -> Element {
    let lage = Fragelage::hole();
    let mut bearbeite = use_signal(|| None::<String>);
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
    // Die Größen der Spalten, die „gesucht“ sein können, und welche es sind.
    let groessen: Vec<String> = text
        .spalten
        .iter()
        .filter(|s| s.groesse)
        .map(|s| s.name.clone())
        .collect();
    let gesucht: Vec<String> = stand
        .frage
        .groessen
        .iter()
        .filter(|e| matches!(e.rolle, protokoll::Rolle::Gesucht))
        .map(|e| e.groesse.to_string())
        .collect();
    // Größen, die nur diese Zeile verlangt.
    let nur_fuer: Vec<String> = gewaehlt
        .as_ref()
        .and_then(|z| text.braucht.get(z.als_str().trim_matches('"')).cloned())
        .unwrap_or_default();
    let in_frage: Vec<String> = stand
        .frage
        .groessen
        .iter()
        .map(|e| e.groesse.to_string())
        .collect();
    let bearbeitet = gewaehlt
        .as_ref()
        .zip(bearbeite())
        .is_some_and(|(z, b)| z.als_str() == b);
    let roh: Vec<(String, String)> = gewaehlt
        .as_ref()
        .and_then(|z| text.zeilen.get(z.als_str().trim_matches('"')))
        .map(|z| {
            text.spalten
                .iter()
                .zip(z)
                .map(|(s, c)| (s.name.clone(), c.trim().to_owned()))
                .collect()
        })
        .unwrap_or_default();
    // Formelspalten: Rolle „bekannt“ mit Wert (rückwärts rechnen), nur über die Karte.
    let formel: Vec<(String, Option<String>)> = gewaehlt
        .as_ref()
        .and_then(|z| text.zeilen.get(z.als_str().trim_matches('"')))
        .map(|z| {
            text.spalten
                .iter()
                .zip(z)
                .filter(|(s, c)| {
                    s.groesse && zahl_mit_einheit(c.trim(), &s.zahleneinheit).is_none()
                })
                .map(|(s, _)| {
                    let bekannt = stand.frage.groessen.iter().find_map(|e| {
                        match (&e.rolle, e.groesse.als_str() == s.name) {
                            (protokoll::Rolle::Bekannt(w), true) => Some(w.clone()),
                            _ => None,
                        }
                    });
                    (s.name.clone(), bekannt)
                })
                .collect()
        })
        .unwrap_or_default();
    let eingaben_je_formel = nur_fuer.clone();
    // Streuende Zellen (`210±5`): Die Karte bietet an, die Streuung in der Frage mitzurechnen.
    let streut = text
        .zeilen
        .values()
        .flatten()
        .any(|c| c.contains('±') || c.contains("+-"));
    let name_streuung = a.name.to_string();
    let streuung_aus = stand
        .frage
        .konstanten
        .iter()
        .any(|k| k.als_str() == name_streuung);
    // Skizzenplätze: der Umriss der Skizze, die die gewählte Zeile wählt (Beschreibung und
    // Name des Platzes stehen dort, nicht noch einmal in den Werten).
    let skizzenplaetze: Vec<String> = text
        .spalten
        .iter()
        .filter(|s| s.skizze)
        .map(|s| s.name.clone())
        .collect();
    let skizzenvorschau: Vec<(String, String)> = gewaehlt
        .as_ref()
        .and_then(|z| text.zeilen.get(z.als_str().trim_matches('"')))
        .map(|z| {
            text.spalten
                .iter()
                .zip(z)
                .filter(|(s, _)| s.skizze)
                .filter_map(|(s, c)| {
                    let name = c.trim().trim_matches('"');
                    let w = text.skizzenbilder.iter().find(|w| w.name == name)?;
                    let titel = if s.beschreibung.is_empty() {
                        s.name.clone()
                    } else {
                        s.beschreibung.clone()
                    };
                    Some((
                        format!("{titel}: {name}"),
                        crate::bauen::varianten::umriss_pfad(&w.umriss),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let beschreibungen: Vec<(String, String)> = text
        .spalten
        .iter()
        .map(|s| (s.name.clone(), s.beschreibung.clone()))
        .collect();
    let abwandeln = {
        let (name, gewaehlt, zeilen) = (a.name.clone(), gewaehlt.clone(), zeilen.clone());
        move |_| {
            let Some(z) = gewaehlt.clone() else { return };
            // Freier Name: <Zeile>_2, _3 …
            let mut n = 2;
            let neu = loop {
                let k = format!("{}_{n}", z.als_str().trim_matches('"'));
                if !zeilen.iter().any(|x| x.als_str().trim_matches('"') == k) {
                    break k;
                }
                n += 1;
            };
            let (katalog, kopie) = (name.clone(), neu.clone());
            lage.befehl(
                protokoll::Befehl::Katalog(protokoll::Katalogaenderung::ZeileAbwandeln {
                    katalog: katalog.to_string(),
                    zeile: z.to_string(),
                    name: neu.clone(),
                }),
                t!(
                    format!("Zeile {neu} angelegt: ihre Zellen lassen sich in der Karte ändern (Strg+Z holt sie zurück)"),
                    format!("Row {neu} created: edit its cells in the card (Ctrl+Z brings it back)")
                )
                .to_owned(),
                move || {
                    bearbeite.set(Some(kopie.clone()));
                    let w = Wahl { auswahl: katalog.clone(), zeile: ZeilenName::neu(kopie.clone()) };
                    lage.aendere(move |s| s.waehle(w));
                },
            );
        }
    };
    let name_zelle = a.name.to_string();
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
            if bearbeitet {
                Zellenfelder { katalog: name_zelle.clone(), zeile: gewaehlt.as_ref().map(ToString::to_string).unwrap_or_default(), roh }
                button { r#type: "button", class: "klein", onclick: move |_| bearbeite.set(None), {t!("fertig", "done")} }
            } else {
                for (platz, d) in skizzenvorschau {
                    div { key: "{platz}", class: "tabellenkarte-skizze", title: "{platz}",
                        svg { class: "skizzenvorschau gross", view_box: "-1.1 -1.1 2.2 2.2", width: "72", height: "72",
                            path { d, fill: "none", stroke: "currentColor", stroke_width: "0.06", stroke_linejoin: "round" }
                        }
                        span { class: "mono klein", "{platz}" }
                    }
                }
                Wertetabelle { werte: werte.into_iter().filter(|(n, _, _)| !skizzenplaetze.contains(n)).collect(), gesucht_faehig: groessen, gesucht, beschreibungen, formel: formel.clone() }
                for (g, wert) in formel {
                    if wert.is_some() && !eingaben_je_formel.is_empty() {
                        span { key: "{g}", class: "leise klein",
                            {t!(format!("{g} bekannt, gesucht wird dadurch: {}", eingaben_je_formel.join(", ")), format!("{g} known, sought through it: {}", eingaben_je_formel.join(", ")))}
                        }
                    }
                }
                if streut {
                    label { class: "kreuz tabellenkarte-streuung",
                        title: t!("Die Zellen mit ± streuen: Die Antwort zeigt das Band, das die Streuung der Spalten um die Zeile legt. Ohne Haken rechnet die Frage nur am Nennwert (`fixed`).", "Cells with ± scatter: the answer shows the band the scatter of the columns puts around the row. Unchecked, the question calculates at the nominal value only (`fixed`)."),
                        input { r#type: "checkbox", checked: !streuung_aus,
                            onchange: {
                                let tabelle = name_streuung.clone();
                                move |e: FormEvent| {
                                    let g = protokoll::GroesseName::neu(&tabelle);
                                    let aus = !e.checked();
                                    lage.aendere(move |st| streuung_schalten(st, &g, aus));
                                }
                            },
                        }
                        {t!("Streuung berücksichtigen", "Include scatter")}
                    }
                }
                if gewaehlt.is_some() {
                    div { class: "tabellenkarte-aktionen",
                        button { r#type: "button", class: "klein",
                            title: t!("Legt eine Kopie der Zeile an, wählt sie und öffnet ihre Zellen zum Ändern: Die Abweichung bekommt einen Namen und bleibt vergleichbar.", "Creates a copy of the row, picks it and opens its cells for editing: the deviation gets a name and stays comparable."),
                            onclick: abwandeln,
                            {t!("Zeile abwandeln", "Vary row")}
                        }
                    }
                }
            }
            if !nur_fuer.is_empty() {
                div { class: "tabellenkarte-nurfuer",
                    span { class: "leise klein",
                        {t!(
                            format!("nur für {}:", gewaehlt.as_ref().map(ToString::to_string).unwrap_or_default()),
                            format!("only for {}:", gewaehlt.as_ref().map(ToString::to_string).unwrap_or_default())
                        )}
                    }
                    for g in nur_fuer {
                        if in_frage.contains(&g) {
                            span { key: "{g}", class: "mono klein", " {g}" }
                        } else {
                            button { key: "{g}", r#type: "button", class: "klein",
                                title: t!("in die Frage als bekannt aufnehmen; dann einen Wert eintragen", "add to the question as known, then enter a value"),
                                onclick: {
                                    let g = g.clone();
                                    move |_| {
                                        let g = protokoll::GroesseName::neu(&g);
                                        lage.aendere(move |s| s.nimm_auf(g, protokoll::Rolle::Bekannt(String::new())));
                                    }
                                },
                                {t!(format!("{g} bekannt machen"), format!("make {g} known"))}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Schaltet die Streuung einer Tabelle ab (`fixed Tabelle`: gerechnet wird am Nennwert) oder
/// wieder an.
fn streuung_schalten(s: &mut Fragestand, tabelle: &protokoll::GroesseName, aus: bool) {
    s.frage.konstanten.retain(|k| k != tabelle);
    if aus {
        s.frage.konstanten.push(tabelle.clone());
    }
}

/// Schaltet die Rolle „bekannt“ einer Formelspalte in der Frage: an nimmt sie ohne Wert auf
/// (`known A = …`, Wert folgt im Feld), aus nimmt sie wieder heraus.
fn formel_bekannt_schalten(s: &mut Fragestand, g: &protokoll::GroesseName, an: bool) {
    if an {
        s.nimm_auf(g.clone(), protokoll::Rolle::Bekannt(String::new()));
    } else {
        s.entferne(g);
    }
}

/// Setzt den Wert einer bekannten Formelspalte.
fn formel_wert_setzen(s: &mut Fragestand, g: &protokoll::GroesseName, wert: &str) {
    if let Some(e) = s.frage.groessen.iter_mut().find(|e| &e.groesse == g) {
        e.rolle = protokoll::Rolle::Bekannt(wert.to_owned());
    }
}

/// Der Wert einer Zeile der Karte, wenn die Formelspalte „bekannt“ ist: ein Feld.
#[component]
fn Formelwert(g: String, wert: String) -> Element {
    let lage = Fragelage::hole();
    let text = use_signal(|| wert.clone());
    let name = protokoll::GroesseName::neu(&g);
    rsx! {
        crate::feld::Eingabefeld { wert: text, class: "zelle-feld", platzhalter: t!("Wert", "value"),
            onchange: move |()| {
                let neu = text.peek().trim().to_owned();
                let n = name.clone();
                lage.aendere(move |s| formel_wert_setzen(s, &n, &neu));
            },
        }
    }
}

/// Die Zellen einer Zeile zum Ändern (Zeile abwandeln): je Spalte ein Textfeld mit der Zelle
/// wie im Text; Enter oder Verlassen schreibt sie in die Tabelle.
#[component]
fn Zellenfelder(katalog: String, zeile: String, roh: Vec<(String, String)>) -> Element {
    rsx! {
        table { class: "tabellenkarte-werte bearbeiten",
            for (s, c) in roh {
                tr { key: "{s}",
                    td { class: "mono", "{s}" }
                    td { Zellenfeld { katalog: katalog.clone(), zeile: zeile.clone(), spalte: s.clone(), roh: c } }
                }
            }
        }
    }
}

/// Eine Zelle zum Ändern.
#[component]
fn Zellenfeld(katalog: String, zeile: String, spalte: String, roh: String) -> Element {
    let lage = Fragelage::hole();
    let wert = use_signal(|| roh.clone());
    rsx! {
        crate::feld::Eingabefeld { wert, class: "zelle-feld",
            onchange: move |()| {
                let neu = wert.peek().trim().to_owned();
                if neu == roh || neu.is_empty() {
                    return;
                }
                lage.befehl(
                    protokoll::Befehl::Katalog(protokoll::Katalogaenderung::Zelle {
                        katalog: katalog.clone(),
                        zeile: zeile.clone(),
                        spalte: spalte.clone(),
                        wert: neu,
                    }),
                    t!("Zelle gesetzt (Strg+Z holt es zurück)", "Cell set (Ctrl+Z brings it back)").to_owned(),
                    || {},
                );
            },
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
            let (w, titel) = if s.groesse && zelle_laesst_frei(c) {
                // Die Zeile lässt die Größe frei: Sie steht in der Größenliste, hier nur die Grenzen.
                let grenzen = if c == "-" {
                    String::new()
                } else {
                    format!(" ({c})")
                };
                (format!("{}{grenzen}", t!("frei", "free")), c.to_owned())
            } else if let Some(w) = zahl_mit_einheit(c, &s.zahleneinheit) {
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
/// `None` für alles andere (Formeln, Zeilennamen). Mit `±` steht die Abweichung dabei.
fn zahl_mit_einheit(zelle: &str, einheit: &str) -> Option<String> {
    let (zahl, eigene) = match zelle.split_once('[') {
        Some((z, rest)) => (z.trim(), rest.strip_suffix(']')?.trim()),
        None => (zelle, einheit),
    };
    // Streuende Zellen (`7850±3%`, `210±5`): der Nennwert mit seiner Abweichung.
    let (zahl, streuung) = match zahl.split_once('±').or_else(|| zahl.split_once("+-")) {
        Some((z, d)) => (z.trim(), Some(d.trim())),
        None => (zahl, None),
    };
    protokoll::dezimalpunkt(zahl).parse::<f64>().ok()?;
    let zahl = dezimal(zahl);
    let mut streut = None;
    if let Some(d) = streuung {
        let (d, prozent) = d.strip_suffix('%').map_or((d, false), |d| (d.trim(), true));
        protokoll::dezimalpunkt(d).parse::<f64>().ok()?;
        streut = Some(format!(
            "± {}{}",
            dezimal(d),
            if prozent { " %" } else { "" }
        ));
    }
    let mut text = if eigene.is_empty() || eigene == "1" {
        zahl
    } else {
        format!("{zahl} {}", format::einheit_schoen(eigene))
    };
    // Die Einheit steht am Wert, die Abweichung dahinter.
    if let Some(d) = streut {
        text = format!("{text} {d}");
    }
    Some(text)
}

/// Die Werte einer Zeile als kleine Tabelle.
#[component]
fn Wertetabelle(
    werte: Vec<(String, String, String)>,
    #[props(default)] gesucht_faehig: Vec<String>,
    #[props(default)] gesucht: Vec<String>,
    #[props(default)] beschreibungen: Vec<(String, String)>,
    #[props(default)] formel: Vec<(String, Option<String>)>,
) -> Element {
    let lage = Fragelage::hole();
    if werte.is_empty() {
        return rsx! {};
    }
    rsx! {
        table { class: "tabellenkarte-werte",
            for (s, w, titel) in werte.iter() {
                tr { key: "{s}",
                    td { class: "spaltenname",
                        if let Some((_, b)) = beschreibungen.iter().find(|(n, b)| n == s && !b.is_empty()) {
                            span { class: "beschreibung", "{b} " }
                        }
                        span { class: "mono", "{s}" }
                    }
                    td { class: "zahl", title: "{titel}",
                        if let Some(Some(v)) = formel.iter().find(|(n, _)| n == s).map(|(_, b)| b.clone()) {
                            Formelwert { key: "{s}-wert", g: s.clone(), wert: v }
                        } else {
                            "{w}"
                        }
                    }
                    if formel.iter().any(|(n, _)| n == s) {
                        td {
                            button { r#type: "button",
                                class: if formel.iter().any(|(n, b)| n == s && b.is_some()) { "rollenknopf zeilenrolle bekannt an" } else { "rollenknopf zeilenrolle bekannt" },
                                title: t!("bekannt: der Wert der Formelspalte ist bekannt, die Frage rechnet rückwärts auf das, was die Formel braucht", "known: the value of the formula column is known, the question solves backwards for what the formula needs"),
                                onclick: {
                                    let g = protokoll::GroesseName::neu(s);
                                    let an = !formel.iter().any(|(n, b)| n == s && b.is_some());
                                    move |_| {
                                        let g = g.clone();
                                        lage.aendere(move |st| formel_bekannt_schalten(st, &g, an));
                                    }
                                },
                                {t!("B", "K")}
                            }
                        }
                    }
                    if gesucht_faehig.contains(s) {
                        td {
                            button { r#type: "button",
                                class: if gesucht.contains(s) { "rollenknopf zeilenrolle gesucht an" } else { "rollenknopf zeilenrolle gesucht" },
                                title: t!("gesucht: die Antwort nennt diese Größe der Zeile (auch als Verlauf und Nachweis wählbar)", "sought: the answer lists this quantity of the row (also selectable as course and check)"),
                                onclick: {
                                    let g = protokoll::GroesseName::neu(s);
                                    let an = !gesucht.contains(s);
                                    move |_| {
                                        let g = g.clone();
                                        if an {
                                            lage.aendere(move |st| st.nimm_auf(g, protokoll::Rolle::Gesucht));
                                        } else {
                                            lage.aendere(move |st| st.entferne(&g));
                                        }
                                    }
                                },
                                "?"
                            }
                        }
                    }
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

    #[test]
    fn skizzenpfad_der_gewaehlten_zeile() {
        let mut text = Tabellentext::default();
        text.spalten.push(Kartenspalte {
            name: "Profil".into(),
            skizze: true,
            ..Kartenspalte::default()
        });
        text.zeilen.insert("Rohr".into(), vec!["Rohr".into()]);
        text.skizzenbilder = Arc::new(vec![protokoll::WerkzeugInfo {
            art: protokoll::Werkzeugart::Skizze,
            name: "Rohr".into(),
            beschreibung: None,
            umriss: vec![vec![[0.0, 0.0], [1.0, 1.0]]],
            abgeblendet: false,
        }]);
        let b: Bestimmt = Arc::new(HashMap::from([("Form".to_owned(), text)]));
        assert_eq!(
            skizzenpfad(&b, "Form", "Rohr").as_deref(),
            Some("M0.000,0.000 L1.000,1.000 ")
        );
        assert_eq!(skizzenpfad(&b, "Form", "Kreis"), None);
        assert_eq!(skizzenpfad(&b, "Nix", "Rohr"), None);
    }

    #[test]
    fn streuzelle_steht_mit_einheit_am_wert() {
        assert_eq!(
            zahl_mit_einheit("7850±3%", "kg/m^3")
                .as_deref()
                .map(|t| t.contains("± 3 %")),
            Some(true)
        );
        let t = zahl_mit_einheit("210±5", "").unwrap();
        assert_eq!(t, "210 ± 5");
        let t = zahl_mit_einheit("7850±3%", "kg/m^3").unwrap();
        assert!(t.starts_with("7850") && t.ends_with("± 3 %"), "{t}");
    }

    #[test]
    fn freie_zellen_werden_erkannt() {
        for frei in ["-", "12..40", "0..", "..50", "from (1, 2)"] {
            assert!(zelle_laesst_frei(frei), "{frei}");
        }
        for gesetzt in ["7850", "7850±3%", "pi*d^2/4", "Rohr", "2*105"] {
            assert!(!zelle_laesst_frei(gesetzt), "{gesetzt}");
        }
    }

    #[test]
    fn streuung_aus_ist_fixed_der_tabelle() {
        let mut s = Fragestand::leer(protokoll::ModellName::neu("m"));
        let t = protokoll::GroesseName::neu("Werkstoff");
        streuung_schalten(&mut s, &t, true);
        assert_eq!(s.frage.konstanten, std::slice::from_ref(&t));
        streuung_schalten(&mut s, &t, true);
        assert_eq!(s.frage.konstanten.len(), 1, "nicht doppelt");
        streuung_schalten(&mut s, &t, false);
        assert!(s.frage.konstanten.is_empty());
    }

    /// Größen, die nur manche Zeilen brauchen, sind ausgeblendet, solange die gewählte Zeile
    /// sie nicht braucht; unter einer Achse sind alle da.
    #[test]
    fn nur_fuer_zeile_ausgeblendet() {
        let mut t = Tabellentext::default();
        t.braucht.insert("Kreis".to_owned(), vec!["d".to_owned()]);
        t.braucht
            .insert("Rechteck".to_owned(), vec!["b".to_owned(), "h".to_owned()]);
        let durch: Bestimmt = Arc::new(HashMap::from([("Form".to_owned(), t)]));
        let mut stand = Fragestand::leer(protokoll::ModellName::neu("m"));
        let weg = |stand: &Fragestand| {
            let mut v: Vec<String> = nicht_noetig(&durch, stand, &[]).into_iter().collect();
            v.sort();
            v
        };
        assert!(weg(&stand).is_empty(), "ohne Wahl ist alles nötig");
        stand.frage.waehle(Wahl {
            auswahl: AuswahlName::neu("Form"),
            zeile: n("Kreis"),
        });
        assert_eq!(weg(&stand), ["b", "h"]);
        mit_achse(&mut stand.frage, &AuswahlName::neu("Form"), false, None);
        assert!(weg(&stand).is_empty(), "unter einer Achse sind alle da");
    }

    /// Eine Formelspalte „bekannt“ steht als `known A = …` in der Frage und geht beim
    /// Zurückschalten wieder heraus; der Wert bleibt beim Setzen.
    #[test]
    fn formelspalte_bekannt_schreibt_in_die_frage_und_geht_zurueck() {
        let mut stand = Fragestand::leer(protokoll::ModellName::neu("m"));
        let a = protokoll::GroesseName::neu("A");
        formel_bekannt_schalten(&mut stand, &a, true);
        formel_wert_setzen(&mut stand, &a, "500e-6");
        assert_eq!(
            stand.frage.groessen,
            [protokoll::Eintrag {
                groesse: a.clone(),
                rolle: protokoll::Rolle::Bekannt("500e-6".to_owned())
            }]
        );
        formel_bekannt_schalten(&mut stand, &a, false);
        assert!(stand.frage.groessen.is_empty());
    }
}
