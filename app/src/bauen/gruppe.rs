//! Ein Block mit mehreren Zeilen bearbeiten (G2 Teil B): Name der Gruppe, darunter die Liste
//! der Zeilen mit Namensfeld, Formelfeld, den Meldungen der Zeile, Knöpfen zum Umsortieren
//! und Entfernen, am Ende „+ Zeile“. Jede Eingabe ist ein Befehl an den Dienst und ein
//! Schritt für Rückgängig; es ändert sich genau die Zeile der Datei.

use dioxus::prelude::*;
use protokoll::{Befehl, BlockInfo, Blockzeile, Meldung};

use super::eigenschaften::{Karte, Namensfeld, fuehre};
use super::formelfeld::{Formelfeld, Formelstelle};
use super::meldungen::{Meldungszeile, hole, korrekturen_zu};
use crate::aendern::fuehre_dann;
use crate::arbeit::{Abfrage, use_abfrage};
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;

/// Der Zeilenname aus dem Feld: leer heißt, die Zeile trägt keinen.
fn zeilenname(text: &str) -> Option<String> {
    let t = text.trim();
    (!t.is_empty()).then(|| t.to_owned())
}

/// Ob die Meldung zur Zeile gehört: Sie steht in dieser Zeile der Datei, oder ihr Satz nennt
/// den Block der Zeile (`Block "Gruppe: Zeile"`; der Kern setzt manche Meldungen an den Kopf
/// der Gruppe).
fn gehoert_zur_zeile(m: &Meldung, z: &Blockzeile) -> bool {
    (z.zeile != 0 && m.stelle.zeile == z.zeile) || m.satz.contains(&format!("\"{}\"", z.block))
}

/// Das Formular eines Blocks mit mehreren Zeilen.
#[component]
pub fn GruppeBearbeiten(karte: Karte, blk: BlockInfo) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = blk.name.to_string();
    let meldungen = use_abfrage(
        move || {
            let p = fenster.projekt.read();
            let offen = p.offen();
            (
                offen.map(|o| OrdnerZeiger(std::sync::Arc::clone(&o.projekt.ordner))),
                offen.and_then(|o| o.datei.clone()),
                (fenster.stand)(),
            )
        },
        hole,
    );
    let stand = match &*meldungen.read() {
        Abfrage::Da(Some(s)) => Some(s.clone()),
        _ => None,
    };
    let n = blk.zeilen.len();
    let entfernen = {
        let (karte, name) = (karte.clone(), name.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::Entfernen(vec![format!("block:{name}")]),
                t!(
                    "Block entfernt (Strg+Z holt ihn zurück)",
                    "Block removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    rsx! {
        div { class: "bearbeiten gruppe-bearbeiten",
            label { class: "eigenschaft-feld", span { {t!("Name", "Name")} }
                Namensfeld { karte: karte.clone(), art: "block", name: name.clone() }
            }
            p { class: "rest",
                {t!(format!("{n} Gleichungen in einem Block."), format!("{n} equations in one block."))}
            }
            ul { class: "zeilenliste",
                for (i, z) in blk.zeilen.iter().enumerate() {
                    {
                        let eigene: Vec<Meldung> = stand
                            .as_ref()
                            .map(|s| {
                                s.meldungen
                                    .iter()
                                    .filter(|m| m.datei == s.datei && gehoert_zur_zeile(m, z))
                                    .cloned()
                                    .collect()
                            })
                            .unwrap_or_default();
                        rsx! {
                            Zeilenkarte {
                                key: "{z.block}",
                                karte: karte.clone(),
                                gruppe: name.clone(),
                                nummer: i,
                                anzahl: n,
                                z: z.clone(),
                                meldungen: eigene,
                                stand_datei: stand.as_ref().map(|s| s.datei.clone()),
                                stand_text: stand.as_ref().map(|s| s.text.clone()).unwrap_or_default(),
                                korrekturen: stand.as_ref().map(|s| s.korrekturen.clone()).unwrap_or_default(),
                            }
                        }
                    }
                }
            }
            ZeileNeu { karte: karte.clone(), block: name.clone(), an: n }
            button { r#type: "button", class: "entfernen", onclick: entfernen, {t!("Block entfernen", "Remove block")} }
        }
    }
}

/// Eine Zeile der Liste.
#[component]
fn Zeilenkarte(
    karte: Karte,
    gruppe: String,
    nummer: usize,
    anzahl: usize,
    z: Blockzeile,
    meldungen: Vec<Meldung>,
    stand_datei: Option<protokoll::DateiPfad>,
    stand_text: String,
    korrekturen: Vec<protokoll::Editorkorrektur>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = use_signal(|| z.name.clone().unwrap_or_default());
    let formel = use_signal(|| z.formel.clone());
    let mut gesendet = use_signal(|| (name.peek().clone(), formel.peek().clone()));
    let senden = use_callback({
        let (karte, gruppe) = (karte.clone(), gruppe.clone());
        move |()| {
            let jetzt = (
                name.peek().trim().to_owned(),
                formel.peek().trim().to_owned(),
            );
            if jetzt == *gesendet.peek() || jetzt.1.is_empty() {
                return;
            }
            gesendet.set(jetzt.clone());
            fuehre(
                fenster,
                &karte,
                Befehl::ZeileAendern {
                    block: gruppe.clone(),
                    nummer,
                    name: zeilenname(&jetzt.0),
                    inhalt: jetzt.1,
                },
                t!("Zeile geändert", "Line changed"),
            );
        }
    });
    let bewege = {
        let (karte, gruppe) = (karte.clone(), gruppe.clone());
        move |nach: usize| {
            fuehre(
                fenster,
                &karte,
                Befehl::ZeileVerschieben {
                    block: gruppe.clone(),
                    von: nummer,
                    nach,
                },
                t!("Zeile verschoben", "Line moved"),
            );
        }
    };
    let (hoch, runter) = (bewege.clone(), bewege);
    let loeschen = {
        let (karte, gruppe) = (karte.clone(), gruppe.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::ZeileEntfernen {
                    block: gruppe.clone(),
                    nummer,
                },
                t!(
                    "Zeile entfernt (Strg+Z holt sie zurück)",
                    "Line removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    let stelle = Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: Some(z.block.to_string()),
    };
    let beschreibung = z
        .groessen
        .iter()
        .filter(|g| !g.beschreibung.is_empty())
        .map(|g| format!("{}: {}", g.name, g.beschreibung))
        .collect::<Vec<_>>()
        .join("\n");
    rsx! {
        li { class: "zeilenkarte",
            div { class: "zeilenkopf",
                Eingabefeld { wert: name, class: "name-feld mono zeilenname-feld",
                    platzhalter: t!("Name", "Name"),
                    onchange: move |()| senden.call(()),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Enter {
                            e.prevent_default();
                            senden.call(());
                        }
                    },
                }
                button { r#type: "button", class: "klein", disabled: nummer == 0,
                    title: t!("Nach oben", "Move up"),
                    onclick: move |_| hoch(nummer.saturating_sub(1)), "▲" }
                button { r#type: "button", class: "klein", disabled: nummer + 1 >= anzahl,
                    title: t!("Nach unten", "Move down"),
                    onclick: move |_| runter(nummer + 1), "▼" }
                button { r#type: "button", class: "klein", disabled: anzahl < 2,
                    title: t!("Zeile entfernen", "Remove line"),
                    onclick: loeschen, "✕" }
            }
            span { class: "formel-zeile", title: "{beschreibung}",
                Formelfeld { wert: formel, stelle, los: move |()| senden.call(()), beim_verlassen: true }
            }
            if !meldungen.is_empty() {
                ul { class: "meldungen",
                    for (i, m) in meldungen.iter().enumerate() {
                        Meldungszeile { key: "{i}", m: m.clone(), offen: stand_datei.clone().unwrap_or_else(|| m.datei.clone()), text: stand_text.clone(),
                            korrekturen: korrekturen_zu(m, &m.datei, &korrekturen).into_iter().cloned().collect::<Vec<_>>() }
                    }
                }
            }
        }
    }
}

/// „+ Zeile“: öffnet eine leere Zeile mit Namens- und Formelfeld; mit einer Formel darin
/// wird sie vor die Zeile Nr. `an` geschrieben (an einem einzeiligen Block wird er dabei
/// mehrzeilig).
#[component]
pub fn ZeileNeu(karte: Karte, block: String, an: usize) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut offen = use_signal(|| false);
    let mut name = use_signal(String::new);
    let formel = use_signal(String::new);
    let senden = use_callback({
        let (karte, block) = (karte.clone(), block.clone());
        move |()| {
            let f = formel.peek().trim().to_owned();
            if f.is_empty() || !*offen.peek() || fenster.aendern.peek().laeuft {
                return;
            }
            // Bei einer Ablehnung bleibt die Eingabe stehen (samt Meldung darunter);
            // nur ein gespeicherter Befehl schließt die Zeile.
            fuehre_dann(
                fenster,
                karte.ziel(),
                Befehl::ZeileEinfuegen {
                    block: block.clone(),
                    an,
                    name: zeilenname(&name.peek()),
                    inhalt: f,
                },
                t!("Zeile hinzugefügt", "Line added"),
                move || offen.set(false),
            );
        }
    });
    let stelle = Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: Some(block.clone()),
    };
    // Eine Ablehnung zeigt sich hier, wo die Eingabe steht, nicht nur unter dem Bild.
    let fehler = fenster
        .aendern
        .read()
        .meldung
        .as_ref()
        .filter(|m| m.fehler)
        .map(|m| m.text.clone());
    rsx! {
        if offen() {
            div { class: "zeilenkarte zeile-neu",
                Eingabefeld { wert: name, class: "name-feld mono zeilenname-feld",
                    platzhalter: t!("Name", "Name") }
                span { class: "formel-zeile",
                    Formelfeld { wert: formel, stelle, los: move |()| senden.call(()), fokus: true, beim_verlassen: true,
                        abbruch: move |()| offen.set(false),
                        platzhalter: t!("z. B. y = 2*x", "e.g. y = 2*x").to_owned() }
                }
                if let Some(m) = fehler {
                    p { class: "meldungen fehler", role: "alert", "{m}" }
                }
            }
        } else {
            button { r#type: "button", class: "zeile-plus",
                title: t!(
                    "Fügt dem Block eine weitere Formel hinzu: Ein Block kann mehrere Beziehungen bündeln.",
                    "Adds another formula to this block: a block can bundle several relations."
                ),
                onclick: move |_| {
                    name.set(String::new());
                    let mut a = fenster.aendern;
                    a.with_mut(|a| a.meldung = None);
                    offen.set(true);
                },
                {t!("+ Formel", "+ formula")}
            }
        }
    }
}
