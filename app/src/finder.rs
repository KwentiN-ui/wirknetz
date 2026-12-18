//! Finder (Strg+K): ein Suchfeld über der Werkbank, das Größen, Blöcke, Auswahlen, Teile und
//! Werkzeuge aller Ebenen, Bausteine und Dateien findet. Eingabe wählt den Treffer auf seiner
//! Ebene (die Sicht fährt hin), Umschalt+Eingabe zeigt ihn im Code. In Fragen nehmen
//! „+ gesucht“, „+ bekannt“ und „+ Nachweis“ den Treffer in die Frage auf; Größen in
//! Bausteinen stehen je Verwendung da („s1 › …“). Leer schlägt der Finder in Fragen vor, was
//! der Frage fehlt oder sich mit ihr auswerten lässt (`dienst::Bestand::vorschlage`).
//!
//! Die Suche selbst ist unscharf und liegt in `dienst` (`Bestand::finde`). Hier steht nur,
//! wie ein Treffer heißt ([`beschriftung`]), wohin er führt ([`ziel_von`]) und was er der
//! Frage anbietet ([`aufnahme`]): reine Funktionen mit Tests; das Bauteil verdrahtet sie.

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    BausteinName, BlockForm, DateiPfad, Ebenenelement, Fund, PFAD_TRENNER, TeilName, TeilPfad,
};

use crate::arbeit::{Abfrage, use_abfrage};
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::ebene::{Ebenenort, Glied};
use crate::feld::{Eingabefeld, Feldart};
use crate::fenster::{Fensterzustand, Vorwahl};
use crate::projekt::OrdnerZeiger;

/// Titel (Beschreibung vor Formelzeichen), Zeichen, Ort und Art eines Treffers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beschriftung {
    /// Was er ist, in Worten (bei Größen die Beschreibung).
    pub titel: String,
    /// Formelzeichen mit Einheit, Formel oder Baustein.
    pub zeichen: String,
    /// Wo er steht.
    pub ort: String,
    /// Größe, Block, Nachweis …
    pub art: &'static str,
}

fn ort_von(ebene: Option<&BausteinName>, ort: Option<&TeilPfad>) -> String {
    match (ebene, ort) {
        (None, _) => t!("oberste Ebene", "top level").to_owned(),
        (Some(b), Some(o)) => t!(
            format!("{o} › Baustein {b}"),
            format!("{o} › component {b}")
        ),
        (Some(b), None) => t!(format!("in Baustein {b}"), format!("in component {b}")),
    }
}

/// Wie ein Treffer in der Liste heißt.
#[must_use]
pub fn beschriftung(f: &Fund) -> Beschriftung {
    match f {
        Fund::Element {
            ebene,
            element,
            ort,
            ..
        } => {
            let wo = ort_von(ebene.as_ref(), ort.as_ref());
            let (titel, zeichen, art) = match element.as_ref() {
                Ebenenelement::Groesse(g) => {
                    let titel = if g.beschreibung.is_empty() {
                        g.name.to_string()
                    } else {
                        g.beschreibung.clone()
                    };
                    let einheit = if g.einheit.is_empty() || g.einheit == "1" {
                        String::new()
                    } else {
                        format!(" [{}]", g.einheit)
                    };
                    (
                        titel,
                        format!("{}{einheit}", g.name),
                        t!("Größe", "Quantity"),
                    )
                }
                Ebenenelement::Block(b) => {
                    let art = if b.form == BlockForm::Ungleichung {
                        t!("Nachweis", "Check")
                    } else {
                        "Block"
                    };
                    (b.name.to_string(), b.formel.clone(), art)
                }
                Ebenenelement::Auswahl(a) => (
                    a.name.to_string(),
                    String::new(),
                    t!("Variantentabelle", "Variant table"),
                ),
                Ebenenelement::Teil { name, baustein, .. } => (
                    name.to_string(),
                    t!(
                        format!("Baustein {baustein}"),
                        format!("Component {baustein}")
                    ),
                    t!("Teil", "Part"),
                ),
                Ebenenelement::Werkzeug(w) => (
                    w.beschreibung.clone().unwrap_or_else(|| w.name.clone()),
                    w.name.clone(),
                    (crate::werkzeuge::eintrag(w.art).name)(),
                ),
            };
            Beschriftung {
                titel,
                zeichen,
                ort: wo,
                art,
            }
        }
        Fund::Baustein { name, verwendungen } => Beschriftung {
            titel: name.to_string(),
            zeichen: t!(
                format!("{verwendungen}× verwendet"),
                format!("used {verwendungen}×")
            ),
            ort: String::new(),
            art: t!("Baustein", "Component"),
        },
        Fund::Datei { pfad } => Beschriftung {
            titel: pfad.to_string(),
            zeichen: String::new(),
            ort: String::new(),
            art: t!("Datei", "File"),
        },
    }
}

/// Wohin ein Treffer führt: eine Ebene (mit dem Weg über die Teile, die erst aufgelöst
/// werden müssen), das gewählte Element darauf und die Zeile im Code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ziel {
    /// Eine Ebene der offenen Datei.
    Ebene {
        /// Der Baustein der Ebene (`None`: oberste).
        baustein: Option<BausteinName>,
        /// Der Weg über die Teile, wenn der Treffer für eine Verwendung steht.
        weg: Option<TeilPfad>,
        /// Was dort gewählt wird.
        element: Option<Gewaehlt>,
        /// Erste Zeile im Code.
        zeile: Option<usize>,
    },
    /// Eine andere Datei.
    Datei(DateiPfad),
}

/// Das Ziel eines Treffers.
#[must_use]
pub fn ziel_von(f: &Fund) -> Ziel {
    match f {
        Fund::Element {
            ebene,
            element,
            zeilen,
            ort,
        } => Ziel::Ebene {
            baustein: ebene.clone(),
            weg: ebene.as_ref().and(ort.clone()),
            element: Some(crate::ebene::gewaehlt_von(element)),
            zeile: Some(zeilen.erste),
        },
        Fund::Baustein { name, .. } => Ziel::Ebene {
            baustein: Some(name.clone()),
            weg: None,
            element: None,
            zeile: None,
        },
        Fund::Datei { pfad } => Ziel::Datei(pfad.clone()),
    }
}

/// Was ein Treffer in Fragen anbietet: der Name in der Frage (mit dem Weg der Verwendung,
/// etwa `s1.lager.F`) und ob es eine Größe oder ein Nachweis ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aufnahme {
    /// Eine Größe: gesucht oder bekannt.
    Groesse(String),
    /// Ein Nachweis.
    Nachweis(String),
}

/// Name in der Frage: oberste Ebene direkt, in einem Baustein nur je Verwendung.
fn name_in_der_frage(
    ebene: Option<&BausteinName>,
    ort: Option<&TeilPfad>,
    name: &str,
) -> Option<String> {
    match (ebene, ort) {
        (None, _) => Some(name.to_owned()),
        (Some(_), Some(o)) => Some(format!("{o}{PFAD_TRENNER}{name}")),
        (Some(_), None) => None,
    }
}

/// Was der Treffer der Frage anbietet, wenn er sich fragen lässt.
#[must_use]
pub fn aufnahme(f: &Fund) -> Option<Aufnahme> {
    let Fund::Element {
        ebene,
        element,
        ort,
        ..
    } = f
    else {
        return None;
    };
    match element.as_ref() {
        // Eine Laufgröße (Domain) ist weder gegeben noch gesucht.
        Ebenenelement::Groesse(g)
            if matches!(
                g.lauf,
                protokoll::Laufrolle::Laufgroesse { .. } | protokoll::Laufrolle::Geteilt
            ) =>
        {
            None
        }
        Ebenenelement::Groesse(g) => {
            name_in_der_frage(ebene.as_ref(), ort.as_ref(), g.name.als_str()).map(Aufnahme::Groesse)
        }
        Ebenenelement::Block(b) if b.form == BlockForm::Ungleichung => {
            name_in_der_frage(ebene.as_ref(), ort.as_ref(), b.name.name().als_str())
                .map(Aufnahme::Nachweis)
        }
        _ => None,
    }
}

/// Die Teile auf dem Weg `weg` (`s1.lager`) mit ihren Bausteinen, aus den Übersichten der
/// Datei; `None`, wenn ein Glied fehlt.
fn glieder(ordner: &dienst::Ordner, datei: &DateiPfad, weg: &TeilPfad) -> Option<Vec<Glied>> {
    let mut glieder = Vec::new();
    let mut unter: Option<TeilPfad> = None;
    for teil in weg.als_str().split(PFAD_TRENNER) {
        let u = ordner
            .bestand()
            .uebersicht(&protokoll::UebersichtAnfrage {
                datei: datei.clone(),
                unter: unter.clone(),
            })
            .ok()?;
        let e = u.teile.iter().find(|t| t.name.als_str() == teil)?;
        glieder.push(Glied {
            teil: TeilName::neu(teil),
            baustein: e.baustein.clone(),
        });
        unter = Some(e.pfad.clone());
    }
    Some(glieder)
}

/// Führt zum Ziel: Datei wechseln, oder Ebene öffnen, Element wählen, Sicht hinfahren
/// (oder in den Code springen).
fn gehe(fenster: &Fensterzustand, ziel: Ziel, in_code: bool) {
    let mut f = *fenster;
    match ziel {
        Ziel::Datei(pfad) => crate::projekt::waehle_datei(f, pfad),
        Ziel::Ebene {
            baustein,
            weg,
            element,
            zeile,
        } => {
            let Some((ordner, datei)) = fenster
                .projekt
                .peek()
                .offen()
                .and_then(|o| Some((Arc::clone(&o.projekt.ordner), o.datei.clone()?)))
            else {
                return;
            };
            let _ = dioxus::dioxus_core::spawn_forever(async move {
                let ort = match (baustein, weg) {
                    (None, _) => Ebenenort::Oberste,
                    (Some(b), None) => Ebenenort::Baustein(b),
                    (Some(b), Some(w)) => {
                        let d = datei.clone();
                        crate::arbeit::im_hintergrund(move || glieder(&ordner, &d, &w))
                            .await
                            .flatten()
                            .and_then(Ebenenort::teil)
                            .unwrap_or(Ebenenort::Baustein(b))
                    }
                };
                // Auf der Ebene suchen nur Bauen (Ebene, Code) und Fragen (Bild unter der
                // Antwort); in Fragen bleibt man, solange man nicht in den Code will.
                crate::ebene::gehe_zu(f, ort);
                if let Some(e) = element {
                    f.auswahl.set(Auswahl::nur(e.clone()));
                    f.ebene.with_mut(|s| s.hinfahren = Some(e));
                }
                match (in_code, zeile) {
                    (true, Some(z)) => crate::code::springe(f, z),
                    (true, None) => f.vorwahl.set(Vorwahl::Code),
                    (false, _) => {
                        let v = *f.vorwahl.peek();
                        if v == Vorwahl::Code {
                            f.vorwahl.set(Vorwahl::Bauen);
                        }
                        if v != Vorwahl::Fragen {
                            f.code.ansicht.set(crate::code::Mittelansicht::Ebene);
                        }
                    }
                }
            });
        }
    }
}

/// Nimmt den Treffer in die Frage an die offene Datei auf.
fn nimm_auf(fenster: &Fensterzustand, a: &Aufnahme, rolle: protokoll::Rolle) {
    let lage = crate::fragen::Fragelage::von(*fenster);
    match a {
        Aufnahme::Groesse(n) => {
            let g = protokoll::GroesseName::neu(n.clone());
            lage.aendere(move |s| s.nimm_auf(g, rolle));
        }
        Aufnahme::Nachweis(n) => {
            let b = protokoll::BlockName::neu(n.clone());
            lage.aendere(move |s| s.nimm_nachweis(b));
        }
    }
}

/// Ein Treffer mit dem Grund, wenn er ein Vorschlag des leeren Finders ist.
type Eintrag = (Option<String>, Fund);

/// Schlüssel der Suche: Ordner, Datei, Stand, Text und (leer, in Fragen) die Frage.
type Schluessel = (
    OrdnerZeiger,
    DateiPfad,
    protokoll::Ordnerstand,
    String,
    Option<protokoll::Frage>,
);

fn suche((ordner, datei, _, text, frage): Schluessel) -> Vec<Eintrag> {
    let b = ordner.0.bestand();
    if text.trim().is_empty() {
        return frage
            .and_then(|q| b.vorschlage(&datei, &q).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|v| (Some(v.grund), v.fund))
            .collect();
    }
    b.finde(&protokoll::FindAnfrage { datei, text })
        .unwrap_or_default()
        .into_iter()
        .map(|f| (None, f))
        .collect()
}

/// Der Knopf in der Kopfleiste, der den Finder öffnet.
#[component]
pub fn FinderKnopf(offen: Signal<bool>) -> Element {
    rsx! {
        button {
            r#type: "button",
            class: "finder-knopf",
            title: t!("Größe, Block, Nachweis, Baustein oder Datei suchen (Strg+K)", "Search quantity, block, check, component or file (Ctrl+K)"),
            onclick: move |_| offen.set(true),
            span { {t!("Suchen …", "Search …")} }
            span { class: "taste", {t!("Strg+K", "Ctrl+K")} }
        }
    }
}

/// Der Finder über der Werkbank (nur, solange `offen`).
#[component]
pub fn Finder(offen: Signal<bool>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let text = use_signal(String::new);
    let mut markiert = use_signal(|| 0_usize);
    let in_fragen = (fenster.vorwahl)() == Vorwahl::Fragen;
    let funde = use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let o = projekt.offen()?;
            let datei = o.datei.clone()?;
            let t = text();
            let frage = (t.trim().is_empty() && (fenster.vorwahl)() == Vorwahl::Fragen)
                .then(|| fenster.fragen.fragen.read().von(&datei).frage);
            Some((
                OrdnerZeiger(Arc::clone(&o.projekt.ordner)),
                datei,
                (fenster.stand)(),
                t,
                frage,
            ))
        },
        |k: Option<Schluessel>| k.map(suche).unwrap_or_default(),
    );
    let liste: Vec<Eintrag> = match &*funde.read() {
        Abfrage::Da(l) => l.clone(),
        Abfrage::Laeuft | Abfrage::Ausgefallen => Vec::new(),
    };
    let laeuft = matches!(*funde.read(), Abfrage::Laeuft);
    let zahl = liste.len();
    let mut schliessen = move || {
        offen.set(false);
        crate::tasten::fokus_zurueck();
    };
    let ziele: Vec<Ziel> = liste.iter().map(|(_, f)| ziel_von(f)).collect();
    let tasten = {
        let ziele = ziele.clone();
        move |e: KeyboardEvent| match e.key() {
            Key::ArrowDown if zahl > 0 => {
                e.prevent_default();
                markiert.set((markiert() + 1) % zahl);
            }
            Key::ArrowUp if zahl > 0 => {
                e.prevent_default();
                markiert.set((markiert() + zahl - 1) % zahl);
            }
            Key::Enter => {
                e.prevent_default();
                if let Some(z) = ziele.get(markiert()) {
                    gehe(&fenster, z.clone(), e.modifiers().shift());
                    schliessen();
                }
            }
            Key::Escape => {
                e.prevent_default();
                schliessen();
            }
            _ => {}
        }
    };
    rsx! {
        div { class: "finder-grund", onclick: move |_| schliessen(),
            div {
                class: "finder",
                role: "dialog",
                onclick: |e| e.stop_propagation(),
                Eingabefeld {
                    wert: text,
                    art: Feldart::Text,
                    class: "finder-eingabe",
                    fokus: true,
                    platzhalter: t!("Größe, Block, Nachweis, Baustein oder Datei suchen (Name, Beschreibung, Formel)", "Search quantity, block, check, component or file (name, description, formula)"),
                    oneingabe: move |_: String| markiert.set(0),
                    onkeydown: tasten,
                }
                ul { class: "finder-liste",
                    for (i, ((grund, fund), ziel)) in liste.into_iter().zip(ziele).enumerate() {
                        FinderTreffer {
                            key: "{i}",
                            fund,
                            grund,
                            ziel,
                            markiert: markiert() == i,
                            in_fragen,
                            onmarkiert: move |()| markiert.set(i),
                            onfertig: move |()| schliessen(),
                        }
                    }
                }
                if zahl == 0 && !laeuft && !text.read().trim().is_empty() {
                    p { class: "rest finder-leer", {t!("Nichts gefunden.", "Nothing found.")} }
                }
                if zahl == 0 && text.read().trim().is_empty() && !in_fragen {
                    p { class: "rest finder-leer", {t!("Name, Beschreibung oder Formel eintippen.", "Type a name, description or formula.")} }
                }
                p { class: "finder-hilfe rest",
                    {t!("↑↓ wählen · Eingabe: auf der Ebene zeigen · Umschalt+Eingabe: im Code · Esc: schließen", "↑↓ choose · Enter: show on the level · Shift+Enter: in code · Esc: close")}
                }
            }
        }
    }
}

/// Eine Zeile der Trefferliste.
#[component]
fn FinderTreffer(
    fund: Fund,
    grund: Option<String>,
    ziel: Ziel,
    markiert: bool,
    in_fragen: bool,
    onmarkiert: EventHandler<()>,
    onfertig: EventHandler<()>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let b = beschriftung(&fund);
    let aufnehmen = aufnahme(&fund).filter(|_| in_fragen);
    let z1 = ziel.clone();
    rsx! {
        li {
            class: if markiert { "finder-treffer markiert" } else { "finder-treffer" },
            onmouseenter: move |_| onmarkiert.call(()),
            onclick: move |_| {
                gehe(&fenster, z1.clone(), false);
                onfertig.call(());
            },
            span { class: "finder-art", "{b.art}" }
            span { class: "finder-titel", "{b.titel}" }
            code { class: "finder-zeichen", "{b.zeichen}" }
            span { class: "finder-ort", "{b.ort}" }
            if let Some(g) = grund {
                span { class: "finder-grund-text", "{g}" }
            }
            button {
                r#type: "button",
                class: "klein",
                title: t!("im Code zeigen (Umschalt+Eingabe)", "show in code (Shift+Enter)"),
                onclick: move |e| {
                    e.stop_propagation();
                    gehe(&fenster, ziel.clone(), true);
                    onfertig.call(());
                },
                "Code"
            }
            match aufnehmen {
                Some(Aufnahme::Groesse(n)) => rsx! {
                    button {
                        r#type: "button",
                        class: "klein",
                        title: t!("in die Frage aufnehmen, als gesucht", "add to the question, as sought"),
                        onclick: {
                            let a = Aufnahme::Groesse(n.clone());
                            move |e: MouseEvent| {
                                e.stop_propagation();
                                nimm_auf(&fenster, &a, protokoll::Rolle::Gesucht);
                                onfertig.call(());
                            }
                        },
                        {t!("+ gesucht", "+ sought")}
                    }
                    button {
                        r#type: "button",
                        class: "klein",
                        title: t!("in die Frage aufnehmen, als bekannt (Wert aus dem Punkt)", "add to the question, as known (value from the point)"),
                        onclick: {
                            let a = Aufnahme::Groesse(n);
                            move |e: MouseEvent| {
                                e.stop_propagation();
                                nimm_auf(&fenster, &a, protokoll::Rolle::Bekannt(String::new()));
                                onfertig.call(());
                            }
                        },
                        {t!("+ bekannt", "+ known")}
                    }
                },
                Some(Aufnahme::Nachweis(n)) => rsx! {
                    button {
                        r#type: "button",
                        class: "klein",
                        title: t!("als Nachweis in die Frage", "into the question as a check"),
                        onclick: move |e| {
                            e.stop_propagation();
                            nimm_auf(&fenster, &Aufnahme::Nachweis(n.clone()), protokoll::Rolle::Gesucht);
                            onfertig.call(());
                        },
                        {t!("+ Nachweis", "+ check")}
                    }
                },
                None => rsx! {},
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{GroesseInfo, GroesseName, Zeilen};

    fn groesse(name: &str, beschreibung: &str) -> Box<Ebenenelement> {
        Box::new(Ebenenelement::Groesse(GroesseInfo {
            name: GroesseName::neu(name),
            einheit: "N".into(),
            beschreibung: beschreibung.to_owned(),
            bereich: None,
            wertart: protokoll::Wertart::Positiv,
            herkunft: protokoll::Herkunft::default(),
            menge: protokoll::Wertemenge::default(),
            anschluss: false,
            lauf: protokoll::Laufrolle::Keine,
            formel: None,
            randbedingung_fuer: Vec::new(),
            glied_von: None,
            spalte: None,
        }))
    }

    fn fund(ebene: Option<&str>, ort: Option<&str>, element: Box<Ebenenelement>) -> Fund {
        Fund::Element {
            ebene: ebene.map(BausteinName::neu),
            element,
            zeilen: Zeilen {
                erste: 7,
                letzte: 7,
            },
            ort: ort.map(TeilPfad::neu),
        }
    }

    #[test]
    fn beschreibung_vor_formelzeichen() {
        crate::sprache::setze(crate::sprache::Sprache::De);
        let b = beschriftung(&fund(None, None, groesse("S", "Seilkraft")));
        assert_eq!(b.titel, "Seilkraft");
        assert_eq!(b.zeichen, "S [N]");
        assert_eq!(b.ort, "oberste Ebene");
    }

    #[test]
    fn groesse_in_einer_verwendung_heisst_mit_weg() {
        let f = fund(Some("Lager"), Some("s1.lager"), groesse("F", ""));
        assert_eq!(
            aufnahme(&f),
            Some(Aufnahme::Groesse("s1.lager.F".to_owned()))
        );
        assert_eq!(
            ziel_von(&f),
            Ziel::Ebene {
                baustein: Some(BausteinName::neu("Lager")),
                weg: Some(TeilPfad::neu("s1.lager")),
                element: Some(Gewaehlt::Groesse(GroesseName::neu("F"))),
                zeile: Some(7),
            }
        );
        // Im Baustein für sich (ohne Verwendung) lässt sie sich nicht fragen.
        assert_eq!(aufnahme(&fund(Some("Lager"), None, groesse("F", ""))), None);
        assert_eq!(
            aufnahme(&fund(None, None, groesse("S", ""))),
            Some(Aufnahme::Groesse("S".to_owned()))
        );
    }

    #[test]
    fn datei_fuehrt_zur_datei() {
        let p = DateiPfad::neu("lager.wn").unwrap();
        assert_eq!(ziel_von(&Fund::Datei { pfad: p.clone() }), Ziel::Datei(p));
    }
}
