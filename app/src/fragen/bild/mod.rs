//! Die Frage im Ebenenbild (Teil 5): unter der Antwort die offene Ebene mit Rolle und Wert
//! je Knoten, Ampeln an den Nachweisen und den Marken eines Vorschlags von „Bestes“. Die
//! Leiste darüber zählt die Rollen und nimmt die gewählte Größe als gesucht oder bekannt
//! auf (Schnellwahl über die gemeinsame Auswahl).
//!
//! Die Werte rechnet der Dienst zum Bild (`EbenenAnfrage::frage`); das Bild selbst zeichnet
//! [`crate::ebene::Ebenenansicht`], hier wird nur zugeordnet.

pub mod werte;

use dioxus::prelude::*;
use protokoll::{
    BlockName, DateiPfad, EbenenAnfrage, Ebenenbild, Ebeneninhalt, Elementwert, Frage, GroesseName,
    Ordnerstand, Rolle,
};

use super::Fragelage;
use super::zustand::Rollenwahl;
use crate::arbeit::{Abfrage, Rechnung, use_rechnung_in};
use crate::auswahl::Gewaehlt;
use crate::ebene::{Ebenenansicht, Ebenenort, Knotenwerte};
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;

/// Schlüssel der Werte zum Bild.
type Schluessel = (OrdnerZeiger, DateiPfad, Ordnerstand, Ebenenort, Frage);

/// Das Bild der Ebene mit den Werten der Frage (`None`: kein gutes Bild).
fn hole((ordner, datei, _, ort, frage): Schluessel) -> Option<Ebenenbild> {
    ordner
        .0
        .bestand()
        .ebene_ganz(&EbenenAnfrage {
            datei,
            ebene: ort.wahl(),
            fenster: None,
            frage: Some(frage),
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        })
        .ok()
}

/// Kleinste Höhe des Bilds beim Ziehen am Trenner, in Pixeln.
pub const BILD_MIN_PX: f64 = 220.0;
/// So viel Höhe bleibt der Antwort mindestens, in Pixeln.
pub const ANTWORT_MIN_PX: f64 = 120.0;

/// Höhe des Bilds nach dem Ziehen am Trenner: Nach oben ziehen macht das Bild größer. Das
/// Bild bleibt mindestens [`BILD_MIN_PX`] hoch und lässt der Antwort [`ANTWORT_MIN_PX`]
/// (geht beides nicht, gewinnt das Bild). `gesamt`: Höhe der Mitte.
#[must_use]
pub fn gezogen(start_hoehe: f64, start_y: f64, jetzt_y: f64, gesamt: f64) -> f64 {
    let hoechstens = (gesamt - ANTWORT_MIN_PX).max(BILD_MIN_PX);
    (start_hoehe + start_y - jetzt_y).clamp(BILD_MIN_PX, hoechstens)
}

/// Ob die Frage im Bild unter der Antwort steht und wie hoch (Zustand im Fenster).
#[derive(Clone, Copy)]
pub struct Bildzustand {
    /// Bild gezeigt.
    pub an: Signal<bool>,
    /// Vom Nutzer gezogene Höhe des Bilds in Pixeln (`None`: Aufteilung nach Inhalt).
    pub hoehe: Signal<Option<f64>>,
    /// Die Rollenzahl, deren Knoten hervortreten (ein zweiter Klick nimmt es zurück).
    pub betont: Signal<Option<werte::Rollengruppe>>,
    /// Was in der Antwort gerade überfahren wird.
    pub hervor: Signal<Option<werte::Hervor>>,
    /// Die Werte zum Bild.
    rechnung: Rechnung<Option<Ebenenbild>>,
}

impl Bildzustand {
    /// Gezeigt, noch ohne Werte.
    #[must_use]
    pub fn neu() -> Self {
        Self {
            an: Signal::new(true),
            hoehe: Signal::new(None),
            betont: Signal::new(None),
            hervor: Signal::new(None),
            rechnung: Rechnung::neu(),
        }
    }
}

/// Ein laufender Zug am Trenner: Zeiger und Höhen beim Beginn.
#[derive(Clone, Copy, PartialEq)]
struct Zug {
    start_y: f64,
    start_hoehe: f64,
    /// Höhe der ganzen Mitte.
    gesamt: f64,
}

/// Die Mitte der Fragen: Antwort oben, Trenner, Bild unten. Am Trenner zieht man die
/// Aufteilung; sie bleibt im Fenster.
#[component]
pub fn FragenMitte(antwort: Element) -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand().bild;
    let mut hoehe = z.hoehe;
    // Mitte und Bild, gemessen erst beim Beginn eines Zugs (Größenereignisse steigen in
    // Dioxus von den Kindern auf und taugen hier nicht zum Messen).
    let mut mitte_el = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let mut bild_el = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let mut zug = use_signal(|| None::<Zug>);
    let an = (z.an)();
    let ziehtitel = t!(
        "Ziehen ändert die Höhe des Bilds; Doppelklick teilt wieder nach Inhalt auf",
        "Drag to resize the picture; double-click to split by content again"
    );
    let klasse = match (an, hoehe().is_some(), zug().is_some()) {
        (true, true, true) => "fragen-mitte gezogen zieht",
        (true, true, false) => "fragen-mitte gezogen",
        _ => "fragen-mitte",
    };
    let stil = match hoehe() {
        Some(h) if an => format!("--bild-hoehe: {h:.0}px;"),
        _ => String::new(),
    };
    rsx! {
        div { class: klasse, style: stil,
            onmounted: move |e| mitte_el.set(Some(e.data())),
            div { class: "fragen-antwort", {antwort} }
            if an {
                div {
                    class: "trenner-bild",
                    title: ziehtitel,
                    onpointerdown: move |e: Event<PointerData>| {
                        e.prevent_default();
                        let start_y = e.client_coordinates().y;
                        let (m, b) = (mitte_el.peek().clone(), bild_el.peek().clone());
                        spawn(async move {
                            let (Some(m), Some(b)) = (m, b) else { return; };
                            let (Ok(m), Ok(b)) = (m.get_client_rect().await, b.get_client_rect().await) else {
                                return;
                            };
                            let zg = Zug {
                                start_y,
                                start_hoehe: b.height(),
                                gesamt: m.height(),
                            };
                            zug.set(Some(zg));
                            crate::zug::folge(
                                move |_, y| {
                                    let neu = gezogen(zg.start_hoehe, zg.start_y, y, zg.gesamt);
                                    if hoehe.peek().is_none_or(|h| (h - neu).abs() > 0.5) {
                                        hoehe.set(Some(neu));
                                    }
                                },
                                move || zug.set(None),
                            );
                        });
                    },
                    ondoubleclick: move |_| hoehe.set(None),
                }
            }
            div { class: "frage-bild-huelle",
                onmounted: move |e| bild_el.set(Some(e.data())),
                FrageBild {}
            }
        }
    }
}

/// Die Ebene unter der Antwort, mit Leiste.
#[component]
pub fn FrageBild() -> Element {
    let lage = Fragelage::hole();
    let fenster = use_context::<Fensterzustand>();
    let z = lage.zustand().bild;
    use_rechnung_in(
        move || {
            let o = lage.offen()?;
            // Auch eine unfertige Frage zeigt ihre Rollen im Bild: Der Dienst markiert
            // bekannt, gesucht und „nicht in der Frage“ ohne Antwort.
            let s = lage.stand()?;
            Some((
                o.ordner,
                o.datei,
                lage.ordnerstand(),
                fenster.ebene.read().ort.clone(),
                s.frage,
            ))
        },
        |k| k.and_then(hole),
        z.rechnung,
    );
    let werte = use_memo(move || {
        let ort = fenster.ebene.read().ort.ort();
        let mut marken = super::bestes::marken(&lage);
        marken.konstant = lage
            .stand()
            .map(|s| s.frage.konstanten.into_iter().collect())
            .unwrap_or_default();
        let mut w = match &*z.rechnung.ergebnis.read() {
            Abfrage::Da(Some(bild)) => match &bild.inhalt {
                Ebeneninhalt::Lage(l) => werte::knotenwerte(
                    l,
                    werte::werte_hier(bild, ort.as_ref()),
                    ort.as_ref(),
                    &marken,
                ),
                _ => Knotenwerte::new(),
            },
            _ => Knotenwerte::new(),
        };
        werte::betone(&mut w, (z.betont)(), z.hervor.read().as_ref(), ort.as_ref());
        // Mit Spanne: kleine Kurven statt Zahlen an Verläufen über der Zeit.
        if lage.stand().is_some_and(|s| s.frage.spanne.is_some())
            && let Some(a) = lage.gute()
        {
            werte::kurven(&mut w, &a, ort.as_ref());
        }
        w
    });
    let mut an = z.an;
    rsx! {
        div { class: if an() { "frage-bild" } else { "frage-bild zu" },
            div { class: "frage-bild-leiste",
                button {
                    r#type: "button",
                    class: "klein",
                    title: t!("Die Ebene mit den Rollen und Werten der Frage zeigen oder verbergen", "Show or hide the level with the question's roles and values"),
                    onclick: move |_| an.toggle(),
                    if an() { "▾ " } else { "▸ " }
                    {t!("Im Bild", "In the picture")}
                }
                if an() {
                    Rollenzahlen { werte, betont: z.betont }
                    Schnellwahl {}
                }
            }
            if an() {
                div { class: "frage-bild-flaeche",
                    Ebenenansicht { werte: Some(ReadSignal::from(werte)) }
                }
            }
        }
    }
}

/// Wie viele Größen welche Rolle haben, und was die Marken des Vorschlags bedeuten. Ein Klick
/// auf eine Zahl hebt ihre Knoten im Bild hervor, ein zweiter nimmt es zurück.
#[component]
fn Rollenzahlen(werte: Memo<Knotenwerte>, betont: Signal<Option<werte::Rollengruppe>>) -> Element {
    use werte::Rollengruppe as R;
    let z = werte::zaehle(&werte.read());
    let teile: Vec<(R, &str, String, &str)> = [
        (R::Gesucht, z.gesucht, "rollenzahl gesucht", t!(format!("? {} gesucht", z.gesucht), format!("? {} sought", z.gesucht)), t!("Gesucht: die Antwort nennt ihren Wert", "Sought: the answer gives its value")),
        (R::Bekannt, z.bekannt, "rollenzahl bekannt", t!(format!("▶ {} bekannt", z.bekannt), format!("▶ {} known", z.bekannt)), t!("Bekannt: ihr Wert steht in der Frage", "Known: its value is in the question")),
        (R::Konstant, z.konstant, "rollenzahl konstant", t!(format!("■ {} konstant", z.konstant), format!("■ {} fixed", z.konstant)), t!("Konstant: fester Wert der Frage, ohne Schieber", "Fixed: given value of the question, no slider")),
        (R::Nachweise, z.nachweise, "rollenzahl nachweis", t!(format!("{} Nachweise", z.nachweise), format!("{} checks", z.nachweise)), t!("Nachweise der Frage mit Ampel", "Checks of the question with traffic light")),
        (R::Mitgerechnet, z.mitgerechnet, "rollenzahl mitgerechnet", t!(format!("{} mitgerechnet", z.mitgerechnet), format!("{} computed along", z.mitgerechnet)), t!("Liegen auf dem Weg zur Antwort und bekommen dabei einen Wert, ohne dass die Frage sie nennt", "Lie on the way to the answer and get a value there without the question naming them")),
        (R::Nicht, z.nicht, "rollenzahl nicht", t!(format!("{} nicht in der Frage", z.nicht), format!("{} not in the question", z.nicht)), t!("Gestrichelt: anklicken, dann hier aufnehmen", "Dashed: click one, then add it here")),
        (R::Variiert, z.variiert, "rollenzahl variiert", t!(format!("{} optimiert", z.variiert), format!("{} optimised", z.variiert)), t!("Die Suche nach dem Besten verändert diese Größen (Rolle „optimieren“)", "The search for the best changes these quantities (role “optimize”)")),
        (R::Bindend, z.bindend, "rollenzahl bindend", t!(format!("{} bindend", z.bindend), format!("{} binding", z.bindend)), t!("Diese Nachweise begrenzen den Vorschlag", "These checks limit the proposal")),
    ]
    .into_iter()
    .filter(|(_, n, ..)| *n > 0)
    .map(|(r, _, k, text, titel)| (r, k, text, titel))
    .collect();
    let an = betont();
    let klick = t!(
        " · Klick hebt sie im Bild hervor",
        " · click to highlight them in the picture"
    );
    rsx! {
        for (r, k, text, titel) in teile {
            button {
                r#type: "button",
                class: if an == Some(r) { format!("{k} an") } else { k.to_owned() },
                title: "{titel}{klick}",
                onclick: move |_| betont.set(if *betont.peek() == Some(r) { None } else { Some(r) }),
                "{text}"
            }
        }
    }
}

/// Schnellwahl für das gewählte Element: eine Größe als gesucht oder bekannt aufnehmen
/// oder aus der Frage nehmen, einen Nachweis aufnehmen oder herausnehmen.
#[component]
fn Schnellwahl() -> Element {
    let lage = Fragelage::hole();
    let fenster = use_context::<Fensterzustand>();
    let z = lage.zustand().bild;
    let Some(stand) = lage.stand() else {
        return rsx! {};
    };
    let gewaehlt = match fenster.auswahl.read().elemente() {
        [g] => g.clone(),
        _ => return rsx! {},
    };
    let ort = fenster.ebene.read().ort.ort();
    match gewaehlt {
        Gewaehlt::Groesse(g) => {
            let name = GroesseName::neu(werte::voll(ort.as_ref(), g.als_str()));
            let wahl = stand.wahl(&name);
            // Ein Wert für „bekannt“: was die Größe zuletzt bekam.
            let zwischen = match &*z.rechnung.ergebnis.read() {
                Abfrage::Da(Some(bild)) => wert_von(bild, ort.as_ref(), &g),
                _ => None,
            };
            let setze = move |r: Option<Rolle>| {
                let n = name.clone();
                move |_| {
                    let (n, r) = (n.clone(), r.clone());
                    lage.aendere(move |s| match r {
                        Some(r) => s.nimm_auf(n, r),
                        None => s.entferne(&n),
                    });
                }
            };
            // Eine Spaltengröße einer Variantentabelle ist keine Stellgröße: Sie liest man
            // (gesucht), die Zeile stellt man.
            let ist_spalte = fenster
                .ebene
                .read()
                .gezeigt
                .as_ref()
                .and_then(|l| {
                    l.0.namen
                        .iter()
                        .position(|n| *n == Gewaehlt::Groesse(g.clone()))
                        .and_then(|i| l.0.lage.knoten.get(i))
                })
                .is_some_and(|k| {
                    matches!(&k.element, protokoll::Ebenenelement::Groesse(i) if i.spalte.as_ref().is_some_and(|sp| !sp.formel))
                });
            // Eine Laufgröße (Domain) ist weder gegeben noch gesucht: keine Schnellwahl.
            let ist_lauf = fenster
                .ebene
                .read()
                .gezeigt
                .as_ref()
                .and_then(|l| {
                    l.0.namen
                        .iter()
                        .position(|n| *n == Gewaehlt::Groesse(g.clone()))
                        .and_then(|i| l.0.lage.knoten.get(i))
                })
                .is_some_and(|k| {
                    matches!(&k.element, protokoll::Ebenenelement::Groesse(i)
                        if matches!(i.lauf, protokoll::Laufrolle::Laufgroesse { .. } | protokoll::Laufrolle::Geteilt))
                });
            if ist_lauf {
                return rsx! {};
            }
            let gesucht = wahl == Some(Rollenwahl::Gesucht);
            let bekannt = matches!(
                wahl,
                Some(
                    Rollenwahl::Bekannt
                        | Rollenwahl::Konstant
                        | Rollenwahl::Bereich
                        | Rollenwahl::Streut
                        | Rollenwahl::Optimieren
                )
            );
            // Konstant, Bereich und streuend sind Arten von bekannt: Der Knopf nennt die Art.
            let bekannt_text = match wahl {
                Some(w) if bekannt => format!("▶ {}", w.name()),
                _ => t!("▶ bekannt", "▶ known").to_owned(),
            };
            let klasse = |an: bool| if an { "klein aktiv" } else { "klein" };
            rsx! {
                span { class: "schnellwahl", role: "group",
                    title: t!("Rolle der gewählten Größe in der Frage", "Role of the selected quantity in the question"),
                    span { class: "zeichen", "{g}" }
                    button { r#type: "button", class: klasse(gesucht), aria_pressed: gesucht,
                        title: Rollenwahl::Gesucht.erklaerung(),
                        onclick: setze(Some(Rolle::Gesucht)), {t!("? gesucht", "? sought")} }
                    if !ist_spalte {
                        button { r#type: "button", class: klasse(bekannt), aria_pressed: bekannt,
                            title: wahl.filter(|_| bekannt).unwrap_or(Rollenwahl::Bekannt).erklaerung(),
                            onclick: setze(Some(Rolle::Bekannt(zwischen.unwrap_or_default()))), "{bekannt_text}" }
                    }
                    if wahl == Some(Rollenwahl::Frei) {
                        button { r#type: "button", class: "klein aktiv", aria_pressed: true, title: Rollenwahl::Frei.erklaerung(), {Rollenwahl::Frei.name()} }
                    }
                    button { r#type: "button", class: klasse(wahl.is_none()), aria_pressed: wahl.is_none(),
                        title: t!("Aus der Frage nehmen", "Remove from the question"),
                        onclick: setze(None), {t!("✕ nicht in der Frage", "✕ not in the question")} }
                }
            }
        }
        Gewaehlt::Block(b) => {
            let name = BlockName::neu(werte::voll(ort.as_ref(), b.name().als_str()));
            if b.ist_zusatz() {
                return rsx! {};
            }
            let drin = stand.frage.nachweise.contains(&name);
            let ist_nachweis = matches!(
                fenster.ebene.read().gezeigt.as_ref().and_then(|l| {
                    l.0.namen.iter().position(|n| *n == Gewaehlt::Block(b.clone())).and_then(|i| l.0.lage.knoten.get(i))
                }).map(|k| &k.element),
                Some(protokoll::Ebenenelement::Block(info)) if info.form == protokoll::BlockForm::Ungleichung
            );
            if !ist_nachweis {
                return rsx! {};
            }
            rsx! {
                span { class: "schnellwahl",
                    span { class: "zeichen", "{b}" }
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: move |_| {
                            let n = name.clone();
                            lage.aendere(move |s| if drin { s.entferne_nachweis(&n) } else { s.nimm_nachweis(n) });
                        },
                        if drin { {t!("Nachweis aus der Frage", "remove check")} } else { {t!("als Nachweis aufnehmen", "add as check")} }
                    }
                }
            }
        }
        _ => rsx! {},
    }
}

/// Der Wert, den die Größe `g` (Name auf der Ebene) beim Lösen bekam, als Text.
fn wert_von(
    bild: &Ebenenbild,
    ort: Option<&protokoll::TeilPfad>,
    g: &GroesseName,
) -> Option<String> {
    let Ebeneninhalt::Lage(l) = &bild.inhalt else {
        return None;
    };
    let i = l.knoten.iter().position(
        |k| matches!(&k.element, protokoll::Ebenenelement::Groesse(info) if &info.name == g),
    )?;
    let h = werte::werte_hier(bild, ort)?;
    h.werte
        .iter()
        .find(|(nr, _)| nr.stelle() == i)
        .and_then(|(_, w)| match w {
            Elementwert::Zwischen { wert } | Elementwert::Gesucht { wert: Some(wert) } => {
                Some(super::zustand::rund(*wert))
            }
            _ => None,
        })
}

#[cfg(test)]
mod tests {
    use super::{ANTWORT_MIN_PX, BILD_MIN_PX, gezogen};

    #[test]
    fn ziehen_am_trenner_zwischen_antwort_und_bild() {
        // Nach oben ziehen macht das Bild größer.
        assert!((gezogen(300.0, 500.0, 400.0, 900.0) - 400.0).abs() < 1e-9);
        // Unten begrenzt auf die Mindesthöhe des Bilds.
        assert!((gezogen(300.0, 500.0, 800.0, 900.0) - BILD_MIN_PX).abs() < 1e-9);
        // Oben bleibt Platz für die Antwort.
        assert!((gezogen(300.0, 500.0, -500.0, 900.0) - (900.0 - ANTWORT_MIN_PX)).abs() < 1e-9);
        // Ist die Mitte zu klein für beides, gewinnt das Bild.
        assert!((gezogen(300.0, 500.0, 0.0, 200.0) - BILD_MIN_PX).abs() < 1e-9);
    }
}
