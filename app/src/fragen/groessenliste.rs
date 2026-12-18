//! Die Größen der Frage als dichte Liste: eine Zeile je Größe (Rolle, Name, Wert), oben
//! ein Filter, der zugleich im Modell sucht, und Reiter Alle und je vorkommender Rolle
//! (nur die mit Größen). Nur bekannte Größen, mit denen man spielt, tragen einen Schieber; feste
//! (`fixed`) stehen kompakt ohne ihn. Die Liste hat eine eigene, ziehbare Höhe, damit
//! Punkte und Nachweise darunter erreichbar bleiben.
//!
//! Die Regeln (Reiter, Filter) sind rein und getestet; die Bauteile verdrahten sie.

use std::collections::{HashMap, HashSet};

use dioxus::prelude::*;
use protokoll::{GroesseInfo, GroesseName, Rolle};

use super::bild::werte::Hervor;
use super::daten::{self, Angaben};
use super::lesen;
use super::zahlfeld::Zahlfeld;
use super::zustand::Rollenwahl;
use super::{Fragelage, Fragestand};
use crate::arbeit::{Abfrage, use_abfrage};
use crate::eingabe::{Umgerechnet, in_einheit};
use crate::feld::{Eingabefeld, Feldart};

/// Kleinste und größte Höhe der Liste beim Ziehen, in Pixeln.
const HOEHE_MIN: f64 = 120.0;
const HOEHE_MAX: f64 = 2000.0;

/// Welche Größen die Liste zeigt: alle oder die einer Rolle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sicht {
    /// Alle Größen der Frage.
    #[default]
    Alle,
    /// Nur Größen mit dieser Rolle.
    Rolle(Rollenwahl),
}

impl Sicht {
    /// Ob eine Größe mit dieser Wahl in die Sicht gehört.
    #[must_use]
    pub fn zeigt(self, wahl: Rollenwahl) -> bool {
        match self {
            Self::Alle => true,
            Self::Rolle(r) => r == wahl,
        }
    }

    /// Name auf dem Reiter.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Alle => t!("Alle", "All").to_string(),
            Self::Rolle(r) => {
                let n = r.name();
                let mut z = n.chars();
                z.next()
                    .map(|c| c.to_uppercase().chain(z).collect())
                    .unwrap_or_default()
            }
        }
    }

    /// Erklärung am Reiter.
    #[must_use]
    pub fn titel(self) -> &'static str {
        match self {
            Self::Alle => t!("Alle Größen der Frage", "All quantities of the question"),
            Self::Rolle(r) => r.erklaerung(),
        }
    }
}

/// Die Reiter mit Zahl: „Alle“ immer, je Rolle nur, wenn es Größen mit ihr gibt.
#[must_use]
pub fn reiter(stand: &Fragestand) -> Vec<(Sicht, usize)> {
    let zahl = |s: Sicht| {
        stand
            .frage
            .groessen
            .iter()
            .filter(|e| stand.wahl(&e.groesse).is_some_and(|w| s.zeigt(w)))
            .count()
    };
    std::iter::once(Sicht::Alle)
        .chain(Rollenwahl::ALLE.into_iter().map(Sicht::Rolle))
        .map(|s| (s, zahl(s)))
        .filter(|(s, n)| *s == Sicht::Alle || *n > 0)
        .collect()
}

/// Ob eine Größe zum Filtertext passt: Jedes Wort steht im Namen oder in der Beschreibung
/// (ohne Rücksicht auf Groß- und Kleinschreibung). Leerer Text passt immer.
#[must_use]
pub fn passt(text: &str, name: &str, beschreibung: &str) -> bool {
    let name = name.to_lowercase();
    let beschreibung = beschreibung.to_lowercase();
    text.split_whitespace().all(|w| {
        let w = w.to_lowercase();
        name.contains(&w) || beschreibung.contains(&w)
    })
}

/// Kurzzeichen der Rolle auf dem Knopf der Zeile.
fn kuerzel(wahl: Rollenwahl) -> &'static str {
    match wahl {
        Rollenwahl::Bekannt => t!("B", "K"),
        Rollenwahl::Konstant => t!("K", "F"),
        Rollenwahl::Bereich => "↔",
        Rollenwahl::Optimieren => "⇡",
        Rollenwahl::Streut => "±",
        Rollenwahl::Gesucht => "?",
        Rollenwahl::Frei => "–",
    }
}

/// Klasse der Zeile zur Rolle.
/// Ob die Größe `g` (voller Name) im Ebenenbild gewählt ist.
fn im_bild_gewaehlt(g: &GroesseName) -> bool {
    let fenster = use_context::<crate::fenster::Fensterzustand>();
    let ort = fenster.ebene.read().ort.ort();
    fenster.auswahl.read().elemente().iter().any(|e| {
        matches!(e, crate::auswahl::Gewaehlt::Groesse(n)
            if super::bild::werte::voll(ort.as_ref(), n.als_str()) == g.als_str())
    })
}

const fn klasse(wahl: Rollenwahl, falsch: bool) -> &'static str {
    if falsch {
        return "gz falsch";
    }
    match wahl {
        Rollenwahl::Bekannt => "gz bekannt",
        Rollenwahl::Konstant => "gz konstant",
        Rollenwahl::Bereich | Rollenwahl::Optimieren => "gz bekannt spannweite",
        Rollenwahl::Streut => "gz bekannt streut",
        Rollenwahl::Gesucht => "gz gesucht",
        Rollenwahl::Frei => "gz frei",
    }
}

/// Ein laufender Zug am Griff der Liste: Zeiger und Höhe beim Beginn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listenzug {
    start_y: f64,
    start_hoehe: f64,
}

impl Listenzug {
    /// Die neue Höhe beim Zeiger `y`.
    #[must_use]
    pub fn hoehe(self, y: f64) -> f64 {
        (self.start_hoehe + y - self.start_y).clamp(HOEHE_MIN, HOEHE_MAX)
    }
}

/// Die Größen der Frage: Filter, Reiter, Liste mit Griff, Treffer aus dem Modell.
/// `zug` gehört der ganzen Spalte, die dem Zeiger beim Ziehen folgt.
#[component]
pub fn Groessen(
    stand: Fragestand,
    angaben: Option<Angaben>,
    zug: Signal<Option<Listenzug>>,
) -> Element {
    let lage = Fragelage::hole();
    let mut spalte = lage.zustand().spalte;
    let text = use_signal(String::new);
    let einheitfehler = use_signal(HashMap::<GroesseName, String>::new);
    let mut zu_gruppen = use_signal(HashSet::<String>::new);
    let menue = use_signal(|| None::<GroesseName>);
    let mut liste_el = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let sicht = spalte.read().sicht;
    let hoehe = spalte.read().liste_hoehe;
    let filter = text();
    let reiter = reiter(&stand);
    // Ein Reiter, den es nicht mehr gibt, fällt auf „Alle“ zurück.
    let sicht = if reiter.iter().any(|(s, _)| *s == sicht) {
        sicht
    } else {
        Sicht::Alle
    };
    let leer = stand.frage.groessen.is_empty();

    // Größen einer Variantentabelle (Spalten) stehen in der Karte ihrer Tabelle, Größen, die
    // die gewählte Zeile nicht braucht, sind ausgeblendet.
    let bestimmt = super::tabellenkarten::use_bestimmt();
    let (verborgen, frei) = match (&*bestimmt.read(), angaben.as_ref()) {
        (crate::arbeit::Abfrage::Da(Some(Ok(durch))), Some(a)) => {
            let start = super::tabellenkarten::start_wahlen(&stand, a.punkte.eintraege());
            (
                super::tabellenkarten::nicht_noetig(durch, &stand, &start),
                super::tabellenkarten::freie_spalten(durch, &stand, &start),
            )
        }
        _ => (HashSet::new(), HashSet::new()),
    };
    let info = |g: &GroesseName| angaben.as_ref().and_then(|a| a.groesse(g)).cloned();
    // Was die Liste zeigt: Sicht und Filter, in Gruppen je Teil.
    let gezeigt = |e: &protokoll::Eintrag| {
        if verborgen.contains(e.groesse.als_str())
            // Eine Spalte, die die gewählte Zeile frei lässt, ist eine gewöhnliche Größe.
            || (info(&e.groesse).is_some_and(|i| i.spalte.is_some()) && !frei.contains(e.groesse.als_str()))
        {
            return false;
        }
        let wahl = stand
            .wahl(&e.groesse)
            .unwrap_or_else(|| Rollenwahl::von(&e.rolle));
        let beschreibung = info(&e.groesse).map(|i| i.beschreibung).unwrap_or_default();
        sicht.zeigt(wahl) && passt(&filter, e.groesse.als_str(), &beschreibung)
    };
    let teile = angaben
        .as_ref()
        .map(|a| a.teile.clone())
        .unwrap_or_default();
    let alle_gruppen = super::gruppen::gruppen(&stand, &teile);
    let gruppiert = super::gruppen::gruppiert(&alle_gruppen);
    let zu = zu_gruppen.read().clone();
    let mut zeilen: Vec<(Option<String>, Option<protokoll::Eintrag>)> = Vec::new();
    let mut sichtbar: Vec<GroesseName> = Vec::new();
    // Größenachsen stehen in der Liste, auch bevor die Tabelle ihnen einen Wert gibt (etwa
    // über der Grenze): Dort stellt man ihre Spanne enger.
    let mut eintraege = stand.frage.groessen.clone();
    for a in &stand.frage.achsen {
        if let protokoll::Achsenangabe::Groesse { groesse, .. } = &a.angabe
            && !eintraege.iter().any(|e| &e.groesse == groesse)
        {
            eintraege.push(protokoll::Eintrag {
                groesse: groesse.clone(),
                rolle: Rolle::Bekannt(String::new()),
            });
        }
    }
    for gr in &alle_gruppen {
        let drin: Vec<protokoll::Eintrag> = eintraege
            .iter()
            .filter(|e| teile.gruppe(e.groesse.als_str()) == gr.as_str())
            .filter(|e| gezeigt(e))
            .cloned()
            .collect();
        if drin.is_empty() {
            continue;
        }
        sichtbar.extend(drin.iter().map(|e| e.groesse.clone()));
        if gruppiert {
            zeilen.push((Some(gr.clone()), None));
            if zu.contains(gr) {
                continue;
            }
        }
        zeilen.extend(drin.into_iter().map(|e| (None, Some(e))));
    }
    // Sammelknöpfe für die gezeigten Größen.
    let zeig_bekannt: Vec<GroesseName> = sichtbar
        .iter()
        .filter(|g| stand.wahl(g) == Some(Rollenwahl::Bekannt))
        .cloned()
        .collect();
    let zeig_konstant: Vec<GroesseName> = sichtbar
        .iter()
        .filter(|g| stand.wahl(g) == Some(Rollenwahl::Konstant))
        .cloned()
        .collect();
    let stil = hoehe
        .map(|h| format!("max-height: {h:.0}px;"))
        .unwrap_or_default();
    let punkte = angaben
        .as_ref()
        .map_or_else(|| protokoll::Liste::aus(Vec::new()), |a| a.punkte.clone());

    rsx! {
        div { class: "groessen-kopf",
            Eingabefeld {
                wert: text,
                art: Feldart::Suche,
                class: "breit",
                platzhalter: t!("Größen filtern oder im Modell suchen", "Filter quantities or search the model"),
            }
            if !leer {
                div { class: "sichten", role: "tablist",
                    for (s, n) in reiter.iter().copied() {
                        button {
                            r#type: "button",
                            role: "tab",
                            class: if s == sicht { "aktiv" } else { "" },
                            "aria-selected": s == sicht,
                            title: s.titel(),
                            onclick: move |_| spalte.with_mut(|z| z.sicht = s),
                            span { class: "sicht-name", "{s.name()}" }
                            span { class: "anzahl", "{n}" }
                        }
                    }
                }
            }
        }
        if leer {
            p { class: "rest",
                {t!("Noch keine Größe in der Frage. Oben suchen und aufnehmen: was du wissen willst als gesucht, was feststeht als bekannt mit Wert.", "No quantity in the question yet. Search above and add: what you want to know as sought, what is fixed as known with a value.")}
            }
        } else {
            div { class: "groessen-liste", style: stil,
                onmounted: move |e| liste_el.set(Some(e.data())),
                for (kopf, eintrag) in zeilen {
                    if let Some(gr) = kopf {
                        super::gruppen::Gruppenkopf {
                            key: "gruppe:{gr}",
                            gruppe: gr.clone(),
                            stand: stand.clone(),
                            punkte: punkte.clone(),
                            teile: teile.clone(),
                            zu: zu.contains(&gr),
                            onumklappen: move |()| {
                                let gr = gr.clone();
                                zu_gruppen.with_mut(|z| if !z.remove(&gr) { z.insert(gr); });
                            },
                        }
                    }
                    if let Some(e) = eintrag {
                        Zeile {
                            key: "{e.groesse}",
                            stand: stand.clone(),
                            eintrag: e.clone(),
                            info: info(&e.groesse),
                            gruppe: teile.gruppe(e.groesse.als_str()).to_owned(),
                            nur_spanne: super::zeit::nur_mit_spanne(&stand.frage, angaben.as_ref().and_then(|a| a.zeit.as_ref()), &e.groesse),
                            menue,
                            einheitfehler,
                        }
                    }
                }
                if sichtbar.is_empty() {
                    p { class: "leise leer-zeile",
                        {t!("Keine Größe der Frage passt.", "No quantity of the question matches.")}
                    }
                }
            }
            div {
                class: "groessen-griff",
                title: t!("Ziehen ändert die Höhe der Liste; Doppelklick stellt sie zurück", "Drag to resize the list; double-click resets it"),
                onpointerdown: move |e: Event<PointerData>| {
                    e.prevent_default();
                    let start_y = e.client_coordinates().y;
                    let el = liste_el.peek().clone();
                    spawn(async move {
                        let Some(el) = el else { return; };
                        let Ok(r) = el.get_client_rect().await else { return; };
                        let z = Listenzug { start_y, start_hoehe: r.height() };
                        zug.set(Some(z));
                        crate::zug::folge(
                            move |_, y| {
                                let neu = z.hoehe(y);
                                spalte.with_mut(|s| s.liste_hoehe = Some(neu));
                            },
                            move || zug.set(None),
                        );
                    });
                },
                ondoubleclick: move |_| spalte.with_mut(|z| z.liste_hoehe = None),
            }
            if zeig_bekannt.len() > 1 || zeig_konstant.len() > 1 {
                div { class: "sammel leise",
                    if zeig_bekannt.len() > 1 {
                        button {
                            r#type: "button",
                            class: "klein",
                            title: t!("Alle gezeigten bekannten Größen fest machen: ohne Schieber, nicht im Einfluss", "Make all shown known quantities fixed: no slider, not in Influence"),
                            onclick: move |_| {
                                let namen = zeig_bekannt.clone();
                                lage.aendere(move |s| for g in &namen { s.setze_rolle(g, Rollenwahl::Konstant, None); });
                            },
                            {t!(format!("{} gezeigte konstant", zeig_bekannt.len()), format!("fix {} shown", zeig_bekannt.len()))}
                        }
                    }
                    if zeig_konstant.len() > 1 {
                        button {
                            r#type: "button",
                            class: "klein",
                            title: t!("Alle gezeigten festen Größen wieder mit Schieber", "Give all shown fixed quantities a slider again"),
                            onclick: move |_| {
                                let namen = zeig_konstant.clone();
                                lage.aendere(move |s| for g in &namen { s.setze_rolle(g, Rollenwahl::Bekannt, None); });
                            },
                            {t!(format!("{} gezeigte mit Schieber", zeig_konstant.len()), format!("{} shown with slider", zeig_konstant.len()))}
                        }
                    }
                }
            }
        }
        if !filter.trim().is_empty() {
            Modelltreffer { text }
        }
    }
}

/// Größen des Modells, die noch nicht in der Frage stehen, zum Filtertext: aufnehmen als
/// gesucht, bekannt oder konstant.
#[component]
fn Modelltreffer(text: Signal<String>) -> Element {
    let lage = Fragelage::hole();
    let treffer = use_abfrage(
        move || {
            let t = text();
            if t.trim().is_empty() {
                return None;
            }
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((
                o.ordner,
                daten::suchanfrage(&s.frage, &t),
                lage.ordnerstand(),
            ))
        },
        |k| k.map(daten::suche_groessen),
    );
    let nimm = move |g: GroesseName, wahl: Rollenwahl| {
        lage.aendere(move |s| {
            let rolle = if wahl == Rollenwahl::Gesucht {
                Rolle::Gesucht
            } else {
                Rolle::Bekannt(String::new())
            };
            s.nimm_auf(g.clone(), rolle);
            s.setze_rolle(&g, wahl, None);
        });
    };
    match &*treffer.read() {
        Abfrage::Da(Some(Ok(l))) if !l.eintraege().is_empty() => rsx! {
            div { class: "modelltreffer",
                p { class: "leise", {t!("Aus dem Modell aufnehmen:", "Add from the model:")} }
                ul { class: "treffer",
                    // Eine Laufgröße (Domain) ist weder gegeben noch gesucht: Die Frage gibt ihre Spanne.
                    for g in l.eintraege().iter().filter(|g| matches!(g.lauf, protokoll::Laufrolle::Keine | protokoll::Laufrolle::Verlauf { .. })).cloned() {
                        li { key: "{g.name}",
                            span { class: "treffer-name", title: "{g.beschreibung} ({g.name})",
                                if !g.beschreibung.is_empty() { "{g.beschreibung} " }
                                span { class: "zeichen", "{g.name}" }
                            }
                            for (wahl, wort, titel) in [
                                (Rollenwahl::Gesucht, t!("gesucht", "sought"), t!("das will ich wissen", "I want to know this")),
                                (Rollenwahl::Bekannt, t!("bekannt", "known"), t!("bekannt, mit Schieber zum Spielen", "known, with a slider to play with")),
                                (Rollenwahl::Konstant, t!("konstant", "fixed"), t!("fester Wert, ohne Schieber", "fixed value, no slider")),
                            ]
                            .into_iter()
                            // Spalten einer Variantentabelle liest man; stellen kann man nur die Zeile.
                            .filter(|(w, _, _)| *w == Rollenwahl::Gesucht || g.spalte.as_ref().is_none_or(|sp| sp.formel)) {
                                button {
                                    r#type: "button",
                                    class: "klein",
                                    title: titel,
                                    onclick: {
                                        let n = g.name.clone();
                                        move |_| nimm(n.clone(), wahl)
                                    },
                                    {wort}
                                }
                            }
                        }
                    }
                }
                if l.weggelassen() > 0 {
                    p { class: "rest",
                        {t!(format!("{} von {} gezeigt", l.eintraege().len(), l.gesamt()), format!("{} of {} shown", l.eintraege().len(), l.gesamt()))}
                    }
                }
            }
        },
        Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
        _ => rsx! {},
    }
}

/// Eine Zeile der Liste: Rollenknopf, Name, Wert; darunter Schieber, Spanne oder das
/// Rollenmenü.
#[component]
fn Zeile(
    stand: Fragestand,
    eintrag: protokoll::Eintrag,
    info: Option<GroesseInfo>,
    /// Das Teil, unter dessen Kopf die Zeile steht (leer oben).
    gruppe: String,
    /// Die Frage ist stationär, und die Größe gibt es nur mit Zeitspanne: ausgegraut mit
    /// diesem Grund, nicht als fehlend.
    #[props(default)]
    nur_spanne: bool,
    menue: Signal<Option<GroesseName>>,
    einheitfehler: Signal<HashMap<GroesseName, String>>,
) -> Element {
    let lage = Fragelage::hole();
    let mut hervor = lage.zustand().bild.hervor;
    let g = eintrag.groesse.clone();
    let gewaehlt = im_bild_gewaehlt(&g);
    // Neu im Bild gewählt: die Zeile in die Liste holen.
    let mut knoten = use_signal(|| None::<std::rc::Rc<MountedData>>);
    use_effect(use_reactive!(|gewaehlt| {
        if gewaehlt && let Some(k) = knoten.peek().clone() {
            spawn(async move {
                let _ = k
                    .scroll_to_with_options(ScrollToOptions {
                        behavior: ScrollBehavior::Smooth,
                        vertical: ScrollLogicalPosition::Nearest,
                        horizontal: ScrollLogicalPosition::Nearest,
                    })
                    .await;
            });
        }
    }));
    let wahl = stand
        .wahl(&g)
        .unwrap_or_else(|| Rollenwahl::von(&eintrag.rolle));
    let achse = stand.achsengrenzen(&g).is_some();
    let falsch = !nur_spanne
        && !achse
        && lage.fehler().as_ref().is_some_and(|f| {
            f.betrifft_groesse(&g) && !super::antwort::fehlt_nur_achswert(&stand.frage, f)
        });
    let antwortwert = lage
        .gute()
        .and_then(|a| a.mit_zahl().find(|e| e.gesucht == g).map(|e| e.wert));
    let vorschlag = antwortwert.map(|x| format!("{x}"));
    let grenzen = info.as_ref().and_then(|i| i.bereich);
    let diskret = info.as_ref().is_some_and(|i| !i.menge.ist_stetig());
    let (beschreibung, zeichen) = lesen::benannt(&g, info.as_ref());
    let ganz = if beschreibung.is_empty() {
        zeichen.clone()
    } else {
        format!("{beschreibung} ({zeichen})")
    };
    // Unter dem Kopf eines Teils genügt der Name im Teil (`T` statt `s1.T`, `a.F` am
    // Anschluss `a`).
    let kurz = zeichen
        .strip_prefix(gruppe.as_str())
        .and_then(|k| k.strip_prefix(protokoll::PFAD_TRENNER))
        .unwrap_or(zeichen.as_str())
        .to_owned();
    let offen = menue.read().as_ref() == Some(&g);
    let ist_ziel = stand.vorgabe.ziel.as_ref().is_some_and(|(z, _)| z == &g);
    let optimiert = (!diskret && wahl == Rollenwahl::Optimieren)
        .then(|| stand.optimiert(&g).cloned())
        .flatten();
    let startwert = match &eintrag.rolle {
        Rolle::Bekannt(w) => super::schieber::zahl(w),
        _ => None,
    };
    let meldung = einheitfehler.read().get(&g).cloned();
    let bereich_text =
        lesen::bereich_text(grenzen, info.as_ref().map_or("", |i| i.einheit.as_str()));
    let rollentitel = t!(
        format!("{}\nKlicken zum Ändern.", wahl.erklaerung()),
        format!("{}\nClick to change.", wahl.erklaerung())
    );
    rsx! {
        div { class: format!("{}{}{}", klasse(wahl, falsch), if gewaehlt { " gewaehlt" } else { "" }, if nur_spanne { " ohne-spanne" } else { "" }),
            title: if nur_spanne { t!("Nur mit Zeitspanne: Stationär bestimmt sie kein Block (Anfangswert, Kennwert über der Zeit). Oben bei Zeit „Verlauf“ wählen.", "Only with a time span: in steady state no block determines it (initial value, characteristic over time). Choose “curve” at Time above.") } else { "" },
            onmounted: move |e| knoten.set(Some(e.data())),
            onmouseenter: {
                let g = g.clone();
                move |_| hervor.set(Some(Hervor::Groesse(g.clone())))
            },
            onmouseleave: move |_| hervor.set(None),
            div { class: "gz-zeile",
                button {
                    r#type: "button",
                    class: if offen { "rollenknopf offen" } else { "rollenknopf" },
                    title: rollentitel,
                    onclick: {
                        let g = g.clone();
                        let mut menue = menue;
                        move |_| {
                            let g = g.clone();
                            menue.with_mut(|m| *m = if m.as_ref() == Some(&g) { None } else { Some(g) });
                        }
                    },
                    {kuerzel(wahl)}
                }
                span { class: "gz-name", title: "{ganz}",
                    oncontextmenu: {
                        let g = g.clone();
                        let mut menue = menue;
                        move |e: Event<MouseData>| {
                            e.prevent_default();
                            menue.set(Some(g.clone()));
                        }
                    },
                    if ist_ziel { span { class: "zielmarke", title: t!("Ziel der Suche nach dem Besten", "Goal of the search for the best"), "◎ " } }
                    span { class: "zeichen", "{kurz}" }
                    if !beschreibung.is_empty() { span { class: "beschreibung", "{beschreibung}" } }
                    if nur_spanne { span { class: "leise nur-spanne", {t!("nur mit Zeitspanne", "only with time span")} } }
                }
                match &eintrag.rolle {
                    Rolle::Bekannt(w) if w.is_empty() && achse => rsx! {
                        span { class: "leise", title: t!("Den Wert setzt die gewählte Zeile der Variantentabelle.", "The chosen row of the variant table sets the value."), {t!("aus der Tabelle", "from the table")} }
                    },
                    Rolle::Bekannt(w) => rsx! {
                        Wertfeld { name: g.clone(), text: w.clone(), info: info.clone(), einheitfehler }
                    },
                    Rolle::Gesucht => rsx! {
                        span { class: "berechnet",
                            {antwortwert.map(|x| lesen::wert_text(x, info.as_ref())).unwrap_or_default()}
                        }
                    },
                    Rolle::Frei => rsx! {},
                }
            }
            if offen {
                div { class: "gz-menue",
                    for r in Rollenwahl::ALLE.into_iter().filter(|r| r.passt_zu(diskret)) {
                        button {
                            r#type: "button",
                            class: if r == wahl { "klein aktiv" } else { "klein" },
                            title: r.erklaerung(),
                            onclick: {
                                let (g, v) = (g.clone(), vorschlag.clone());
                                let mut menue = menue;
                                move |_| {
                                    let (g, v) = (g.clone(), v.clone());
                                    menue.set(None);
                                    lage.aendere(move |s| {
                                        if diskret {
                                            // Mit Wertemenge: Bereich und optimieren als Achse.
                                            s.setze_diskrete_rolle(&g, r, v);
                                        } else {
                                            // Stetig: „optimieren“ nimmt sie in die Suche nach dem Besten.
                                            s.setze_stetige_rolle(&g, r, v);
                                            s.belege_spanne(&g, grenzen);
                                        }
                                    });
                                }
                            },
                            "{r.name()}"
                        }
                    }
                    if wahl == Rollenwahl::Gesucht {
                        button {
                            r#type: "button",
                            class: if ist_ziel { "klein aktiv" } else { "klein" },
                            title: t!("Das Ziel der Suche nach dem Besten: diese Größe soll möglichst klein oder groß werden.", "The goal of the search for the best: this quantity should become as small or as large as possible."),
                            onclick: {
                                let g = g.clone();
                                let mut menue = menue;
                                move |_| {
                                    let g = g.clone();
                                    menue.set(None);
                                    lage.aendere(move |s| s.setze_ziel((!ist_ziel).then_some(g)));
                                }
                            },
                            if ist_ziel { {t!("kein Ziel", "no goal")} } else { {t!("als Ziel", "as goal")} }
                        }
                    }
                    button {
                        r#type: "button",
                        class: "klein entfernen",
                        title: t!("Aus der Frage nehmen: Die Größe spielt in dieser Frage keine Rolle mehr.", "Remove from the question: the quantity plays no part in this question any more."),
                        onclick: {
                            let g = g.clone();
                            let mut menue = menue;
                            let mut einheitfehler = einheitfehler;
                            move |_| {
                                let g = g.clone();
                                menue.set(None);
                                einheitfehler.write().remove(&g);
                                lage.aendere(move |s| s.entferne(&g));
                            }
                        },
                        "✕"
                    }
                    if !bereich_text.is_empty() {
                        span { class: "leise gz-bereich", "{bereich_text}" }
                    }
                }
            }
            if let (Rollenwahl::Bekannt | Rollenwahl::Streut, Rolle::Bekannt(w)) = (wahl, &eintrag.rolle) {
                super::schieber::Schieber { name: g.clone(), text: w.clone(), info: info.clone() }
            }
            if let Some(b) = stand.bereich(&g).cloned() {
                Spannenfeld { name: g.clone(), von: b.von, bis: b.bis, streut: wahl == Rollenwahl::Streut, info: info.clone(), einheitfehler }
            }
            if let Some((von, bis)) = stand.achsengrenzen(&g) {
                Spannenfeld { name: g.clone(), von, bis, streut: false, achse: true, info: info.clone(), einheitfehler }
            }
            if let (Some(o), Some(i)) = (optimiert, info.clone()) {
                super::bestes::Suchbereich { info: i, wert: startwert, optimiert: o }
            }
            if let Some(m) = meldung { div { class: "feldmeldung", "{m}" } }
        }
    }
}

/// Die Spanne einer Größe über einem Bereich: von … bis …, beim Verlassen in die Einheit
/// der Größe umgerechnet. Leer heißt: der Bereich im Modell.
#[component]
fn Spannenfeld(
    name: GroesseName,
    von: String,
    bis: String,
    streut: bool,
    /// Eine Achse der Variantentabelle (Größe mit Wertemenge): leer heißt die ganze Menge.
    #[props(default)]
    achse: bool,
    info: Option<GroesseInfo>,
    einheitfehler: Signal<HashMap<GroesseName, String>>,
) -> Element {
    let lage = Fragelage::hole();
    let einheit = info.as_ref().map(|i| i.einheit.clone()).unwrap_or_default();
    let setze = move |s: &mut super::Fragestand, g: &GroesseName, oben: bool, t: String| {
        if achse {
            s.setze_achsengrenze(g, oben, t);
        } else {
            s.setze_grenze(g, oben, t);
        }
    };
    // Außerhalb der Bearbeitung in handlicher Einheit, wie das Wertfeld.
    let feld = |oben: bool, text: String| {
        let (name, einheit) = (name.clone(), einheit.clone());
        let name2 = name.clone();
        let handlich = lesen::handlich(&text, &einheit);
        rsx! {
            Zahlfeld {
                class: "wertfeld spanne",
                roh: text.clone(),
                handlich,
                titel: text,
                platzhalter: match (achse, oben) {
                    (true, true) => t!("bis (Modell)", "to (model)"),
                    (true, false) => t!("von (Modell)", "from (model)"),
                    (false, true) => t!("bis", "to"),
                    (false, false) => t!("von", "from"),
                },
                oneingabe: move |t: String| {
                    let g = name.clone();
                    lage.aendere(move |s| setze(s, &g, oben, t));
                },
                onchange: move |t: String| match in_einheit(&t, &einheit) {
                    Umgerechnet::OhneEinheit => {
                        einheitfehler.write().remove(&name2);
                    }
                    Umgerechnet::Zahl(t) => {
                        einheitfehler.write().remove(&name2);
                        let g = name2.clone();
                        lage.aendere(move |s| setze(s, &g, oben, t));
                    }
                    Umgerechnet::Fehler(satz) => {
                        einheitfehler.write().insert(name2.clone(), satz);
                    }
                },
            }
        }
    };
    rsx! {
        div { class: "spannenzeile",
            title: if achse {
                t!("Die Variantentabelle probiert jeden erlaubten Wert in dieser Spanne; leer heißt: im ganzen Bereich des Modells.", "The variant table tries every allowed value in this span; empty means: over the whole model range.")
            } else if streut {
                t!("Die Größe streut in dieser Spanne (Toleranz, Werkstoffkennwert); die Antwort zeigt, wie weit sie sich dadurch bewegt. Gerechnet wird am Wert darüber.", "The quantity scatters within this span (tolerance, material value); the answer shows how far it moves. Computed at the value above.")
            } else {
                t!("Die Frage läuft über diese Spanne; die übrigen Werkzeuge rechnen am Wert darüber.", "The question runs over this span; the other tools compute at the value above.")
            },
            span { class: "leise", if achse { {t!("Werte", "values")} } else if streut { {t!("streut", "scatters")} } else { {t!("über", "over")} } }
            {feld(false, von)}
            span { "…" }
            {feld(true, bis)}
        }
    }
}

/// Das Wertfeld einer bekannten Größe: Tippen rechnet gleich, beim Verlassen wird eine
/// Zahl mit Einheit (`3 mm`) in die Einheit der Größe umgerechnet.
#[component]
fn Wertfeld(
    name: GroesseName,
    text: String,
    info: Option<GroesseInfo>,
    einheitfehler: Signal<HashMap<GroesseName, String>>,
) -> Element {
    let lage = Fragelage::hole();
    let einheit = info.as_ref().map(|i| i.einheit.clone()).unwrap_or_default();
    let schoen = crate::format::einheit_schoen(&einheit);
    let leer = text.trim().is_empty();
    // Außerhalb der Bearbeitung in handlicher Einheit (50 kN statt 50000 N).
    let handlich = lesen::handlich(&text, &einheit);
    rsx! {
        div { class: "wertzeile",
            Zahlfeld {
                class: if leer { "wertfeld leer" } else { "wertfeld" },
                roh: text.clone(),
                handlich: handlich.clone(),
                titel: text.clone(),
                platzhalter: t!("Wert", "value"),
                oneingabe: {
                    let name = name.clone();
                    move |t: String| {
                        let g = name.clone();
                        lage.aendere(move |s| s.setze_wert(&g, t));
                    }
                },
                onchange: {
                    let (name, einheit) = (name.clone(), einheit.clone());
                    move |t: String| {
                        match in_einheit(&t, &einheit) {
                            Umgerechnet::OhneEinheit => {
                                einheitfehler.write().remove(&name);
                            }
                            Umgerechnet::Zahl(t) => {
                                einheitfehler.write().remove(&name);
                                let g = name.clone();
                                lage.aendere(move |s| s.setze_wert(&g, t));
                            }
                            Umgerechnet::Fehler(satz) => {
                                einheitfehler.write().insert(name.clone(), satz);
                            }
                        }
                    }
                },
            }
            if handlich.is_none() && !(einheit.is_empty() || einheit == "1") {
                span { class: "einheit", "{schoen}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{Eintrag, Frage, ModellName};

    fn g(n: &str) -> GroesseName {
        GroesseName::neu(n)
    }

    fn stand() -> Fragestand {
        let mut s = Fragestand::leer(ModellName::neu("m"));
        s.frage = Frage {
            groessen: vec![
                Eintrag {
                    groesse: g("Q"),
                    rolle: Rolle::Bekannt("1".into()),
                },
                Eintrag {
                    groesse: g("g"),
                    rolle: Rolle::Bekannt("9.81".into()),
                },
                Eintrag {
                    groesse: g("L"),
                    rolle: Rolle::Bekannt("2".into()),
                },
                Eintrag {
                    groesse: g("sig"),
                    rolle: Rolle::Gesucht,
                },
                Eintrag {
                    groesse: g("m"),
                    rolle: Rolle::Frei,
                },
            ],
            ..s.frage
        };
        s.setze_rolle(&g("g"), Rollenwahl::Konstant, None);
        s.setze_rolle(&g("L"), Rollenwahl::Bereich, None);
        s
    }

    #[test]
    fn sichten_teilen_die_rollen() {
        let s = stand();
        let r = reiter(&s);
        // „Alle“ immer, sonst nur Rollen, die vorkommen.
        assert_eq!(r[0], (Sicht::Alle, 5));
        assert!(r.iter().all(|(x, n)| *x == Sicht::Alle || *n > 0));
        assert!(r.contains(&(Sicht::Rolle(Rollenwahl::Bereich), 1)));
        assert!(r.contains(&(Sicht::Rolle(Rollenwahl::Konstant), 1)));
        assert!(
            !r.iter()
                .any(|(x, _)| *x == Sicht::Rolle(Rollenwahl::Streut))
        );
        assert!(!Sicht::Rolle(Rollenwahl::Bekannt).zeigt(Rollenwahl::Konstant));
    }

    #[test]
    fn konstant_ist_bekannt_und_geht_wieder_weg() {
        let mut s = stand();
        assert_eq!(s.wahl(&g("g")), Some(Rollenwahl::Konstant));
        assert_eq!(
            s.eintrag(&g("g")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("9.81".into()))
        );
        s.setze_rolle(&g("g"), Rollenwahl::Bekannt, None);
        assert_eq!(s.wahl(&g("g")), Some(Rollenwahl::Bekannt));
        assert!(s.frage.konstanten.is_empty());
        s.setze_rolle(&g("g"), Rollenwahl::Konstant, None);
        s.entferne(&g("g"));
        assert!(s.frage.konstanten.is_empty());
    }

    #[test]
    fn filter_sucht_jedes_wort_in_name_oder_beschreibung() {
        assert!(passt("", "Q", "Nutzlast"));
        assert!(passt("nutz", "Q", "Nutzlast"));
        assert!(passt("sig_", "sig_y", "Streckgrenze"));
        assert!(passt("rad last", "R", "Radlast je Seite"));
        assert!(!passt("rad seil", "R", "Radlast"));
    }

    #[test]
    fn zug_bleibt_in_grenzen() {
        let z = Listenzug {
            start_y: 100.0,
            start_hoehe: 300.0,
        };
        assert!((z.hoehe(150.0) - 350.0).abs() < 1e-9);
        assert!((z.hoehe(-1000.0) - HOEHE_MIN).abs() < 1e-9);
    }
}
