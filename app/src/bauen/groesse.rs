//! Eine Größe bearbeiten: Zeichen, Beschreibung, Einheit, Rolle (Zahl, Laufgröße, Verlauf),
//! Formel, Bereich, Wertemenge, Anschluss, Katalog, Nachweis, entfernen. Dazu der
//! Hinweis vom Bauen („Kein Block nennt diese Größe“) und die Randbedingungen eines Verlaufs.

use dioxus::prelude::*;
use protokoll::{Befehl, GroesseInfo, Groessenangaben, Katalogaenderung, Laufrolle};

use super::eigenschaften::{Feld, Karte, Namensfeld, fuehre};
use super::formelfeld::{Formelfeld, Formelstelle};
use super::stufen::{Mengenwahl, Rollenwahl, braucht_formel, verlauf_vorschlag};
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;

/// Die Stelle eines Formelfelds für einen neuen Block auf der Ebene der Karte.
fn neue_stelle(karte: &Karte) -> Formelstelle {
    Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: Some(String::new()),
    }
}

/// Hinweis vom Bauen an einer Größe als ein Satz, mit dem naheliegenden Schritt.
#[component]
pub fn BauSatz(karte: Karte, name: String) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let bau = karte.bau();
    let ohne = bau.ohne_verwendung.contains(&name);
    let block = bau
        .in_einem_block
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, b)| (b.clone(), false))
        .or_else(|| {
            bau.nur_aus_katalog
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, k)| (k.clone(), true))
        });
    if ohne {
        let alle = karte.groessen();
        let selbst: Vec<GroesseInfo> = alle
            .iter()
            .filter(|g| g.name.als_str() == name)
            .cloned()
            .collect();
        if braucht_formel(&selbst) {
            let vorschlag = verlauf_vorschlag(&selbst, &alle);
            return rsx! { Formelblocksatz { karte, vorschlag } };
        }
        return rsx! {
            p { class: "bau-satz",
                {t!("Kein Block und kein Teil nennt diese Größe; sie wirkt noch nicht. ", "No block and no part names this quantity; it has no effect yet. ")}
                button { r#type: "button",
                    title: t!("Legt einen Block mit dieser Größe an; weitere Größen hängt man per Linie an.", "Creates a block with this quantity; further quantities are attached by a line."),
                    onclick: move |_| {
                        super::block::formel_fokus_setzen(String::new());
                        fuehre(
                            fenster,
                            &karte,
                            Befehl::BlockAnlegen { name: String::new(), groessen: vec![name.clone()] },
                            t!("Block angelegt. Weitere Größen per Linie vom Rand anhängen.", "Block created. Attach further quantities by a line from the edge."),
                        );
                    },
                    {t!("Block mit ihr anlegen", "Create block with it")}
                }
            }
        };
    }
    let Some((blk, katalog)) = block else {
        return rsx! {};
    };
    let satz = if katalog {
        t!(
            format!(
                "Die Größe kommt nur aus dem Katalog {blk} und steht sonst nirgends. Das ist oft gewollt, z. B. für einen Wert zum Ablesen."
            ),
            format!(
                "The quantity comes only from the catalog {blk} and appears nowhere else. That is often intended, e.g. for a value to read off."
            )
        )
    } else {
        t!(
            format!(
                "Nur der Block „{blk}“ nennt diese Größe: Sie hängt an nichts sonst. Das ist oft gewollt, z. B. für ein Ergebnis zum Ablesen."
            ),
            format!(
                "Only block “{blk}” names this quantity: it is attached to nothing else. That is often intended, e.g. for a result to read off."
            )
        )
    };
    rsx! { p { class: "bau-satz", "{satz}" } }
}

/// Ein Verlauf, den noch kein Block nennt: Block mit Formel anlegen, mit einem Vorschlag aus
/// den Einheiten (etwa `v = der(x)`).
#[component]
fn Formelblocksatz(karte: Karte, vorschlag: Option<String>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let formel = use_signal(|| vorschlag.clone().unwrap_or_default());
    let stelle = neue_stelle(&karte);
    let los = use_callback(move |()| {
        let f = formel.peek().trim().to_owned();
        if f.is_empty() {
            return;
        }
        fuehre(
            fenster,
            &karte,
            Befehl::FormelblockAnlegen {
                name: String::new(),
                formel: f,
            },
            t!("Block mit Formel angelegt", "Block with formula created"),
        );
    });
    rsx! {
        div { class: "bau-satz",
            p { {t!("Kein Block nennt diesen Verlauf; er wirkt noch nicht. Ein Block mit Verläufen braucht eine Formel:", "No block names this field; it has no effect yet. A block with fields needs a formula:")} }
            div { class: "formel-zeile",
                Formelfeld { wert: formel, stelle, los, platzhalter: "v = der(x)".to_owned() }
                button { r#type: "button", onclick: move |_| los(()), {t!("Block anlegen", "Create block")} }
            }
        }
    }
}

/// Das Formular einer Größe.
#[component]
pub fn GroesseBearbeiten(karte: Karte, g: GroesseInfo) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = g.name.to_string();
    let anschluss = g.anschluss;
    let beschreibung = use_signal(|| g.beschreibung.clone());
    let einheit = use_signal(|| g.einheit.clone());
    let bereich = use_signal(|| {
        g.bereich
            .map(|x| x.text(|w| w.to_string()))
            .unwrap_or_default()
    });
    let mut rolle = use_signal(|| Rollenwahl::von(&g.lauf));
    let (von0, bis0) = match &g.lauf {
        Laufrolle::Laufgroesse { von, bis } => (von.clone(), bis.clone()),
        Laufrolle::Keine | Laufrolle::Geteilt | Laufrolle::Verlauf { .. } => {
            ("0".to_owned(), String::new())
        }
    };
    let von = use_signal(|| von0);
    let bis = use_signal(|| bis0);
    let (mengenwahl0, liste0) = Mengenwahl::von(&g.menge);
    let mut mengenwahl = use_signal(|| mengenwahl0);
    let liste = use_signal(|| liste0);
    let laeufe = karte.laufgroessen();
    let ist_lauf = rolle() == Rollenwahl::Lauf;

    let aendern = use_callback({
        let (karte, name) = (karte.clone(), name.clone());
        move |()| {
            // Eine Liste wartet, bis sie lesbar ist.
            let Some(menge) = mengenwahl.peek().menge(&liste.peek()) else {
                return;
            };
            let lauf = rolle.peek().rolle(&von.peek(), &bis.peek());
            // Eine Laufgröße ohne beide Grenzen wartet, bis sie eingetragen sind.
            if matches!(&lauf, Laufrolle::Laufgroesse { von, bis } if von.is_empty() || bis.is_empty())
            {
                return;
            }
            // Eine Laufgröße hat keinen Bereich außer ihren Grenzen.
            let zahl = !matches!(lauf, Laufrolle::Laufgroesse { .. });
            let bereich = bereich.peek().trim().to_owned();
            // Ganze Zahlen ohne Bereich warten auf den Bereich (der Hinweis sagt es).
            if zahl && menge == protokoll::Wertemenge::Ganz && bereich.is_empty() {
                return;
            }
            fuehre(
                fenster,
                &karte,
                Befehl::GroesseAendern {
                    name: name.clone(),
                    angaben: Groessenangaben {
                        name: name.clone(),
                        einheit: einheit.peek().trim().to_owned(),
                        bereich: if zahl { bereich } else { String::new() },
                        beschreibung: beschreibung.peek().trim().to_owned(),
                        anschluss,
                        menge: zahl.then_some(menge),
                        lauf,
                    },
                },
                t!("Größe geändert", "Quantity changed"),
            );
        }
    });
    let los = aendern;

    // Die Formel der Kurzform `quantity A [m^2] = Formel`.
    let hat_formel = g.formel.is_some();
    let formel = use_signal(|| g.formel.clone().unwrap_or_default());
    // Zuletzt übergeben: Eingabe und danach Verlassen senden nur einmal; eine abgelehnte
    // Formel bleibt im Feld und kommt erst geändert wieder.
    let mut formel_gesendet = use_signal(|| g.formel.clone().unwrap_or_default());
    let formel_setzen = use_callback({
        let (karte, name) = (karte.clone(), name.clone());
        move |()| {
            let f = formel.peek().clone();
            if f.trim() == formel_gesendet.peek().trim() {
                return;
            }
            formel_gesendet.set(f.clone());
            let leer = f.trim().is_empty();
            fuehre(
                fenster,
                &karte,
                Befehl::Groessenformel {
                    name: name.clone(),
                    formel: f,
                },
                if leer {
                    t!("Formel entfernt", "Formula removed")
                } else {
                    t!("Formel gesetzt", "Formula set")
                },
            );
        }
    });
    let als_block = {
        let (karte, name) = (karte.clone(), name.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::FormelAlsBlock {
                    groesse: name.clone(),
                },
                t!(
                    "Als eigener Block geschrieben, z. B. für Fälle oder einen Nachweis",
                    "Written as a block of its own, e.g. for cases or a check"
                ),
            );
        }
    };
    let anschluss_um = {
        let (karte, name) = (karte.clone(), name.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::Anschluss {
                    groessen: vec![name.clone()],
                    an: !anschluss,
                },
                if anschluss {
                    t!(
                        "Kein Anschluss mehr (Strg+Z holt ihn zurück)",
                        "No longer a port (Ctrl+Z brings it back)"
                    )
                } else {
                    t!(
                        "Ist jetzt Anschluss: am Rand jedes Teils sichtbar",
                        "Is now a port: visible at the edge of every part"
                    )
                },
            );
        }
    };
    let mut rechts = use_signal(String::new);
    let nachweis = {
        let (karte, name) = (karte.clone(), name.clone());
        move || {
            let r = rechts.peek().trim().to_owned();
            if r.is_empty() {
                return;
            }
            fuehre(
                fenster,
                &karte,
                Befehl::NachweisAnlegen {
                    name: String::new(),
                    links: name.clone(),
                    rechts: r,
                },
                t!("Nachweis angelegt", "Check created"),
            );
            rechts.set(String::new());
        }
    };
    let mut nachweis2 = nachweis.clone();
    let mut nachweis3 = nachweis;
    let entfernen = {
        let (karte, name) = (karte.clone(), name.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::Entfernen(vec![format!("groesse:{name}")]),
                t!(
                    "Größe entfernt (Strg+Z holt sie zurück)",
                    "Quantity removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    let liste_unlesbar =
        mengenwahl() == Mengenwahl::Liste && mengenwahl().menge(&liste.read()).is_none();
    let ganz_ohne_bereich = mengenwahl() == Mengenwahl::Ganz && bereich.read().trim().is_empty();
    let hinweis = rolle.read().hinweis(&name);
    let stelle = Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: Some(String::new()),
    };
    let verlauf = matches!(g.lauf, Laufrolle::Verlauf { .. });
    rsx! {
        div { class: "bearbeiten",
            label { class: "eigenschaft-feld", span { {t!("Zeichen", "Symbol")} }
                Namensfeld { karte: karte.clone(), art: "groesse", name: name.clone() }
            }
            Feld { titel: t!("Beschreibung", "Description"), wert: beschreibung, platzhalter: t!("wofür die Größe steht", "what the quantity stands for"), los }
            Feld { titel: t!("Einheit", "Unit"), wert: einheit, platzhalter: "1", los, mono: true }
            label { class: "eigenschaft-feld",
                span { {t!("Ist", "Is")} }
                select {
                    onchange: move |e| { rolle.set(Rollenwahl::aus_wert(&e.value())); aendern.call(()); },
                    for (r, text) in Rollenwahl::optionen(&laeufe, &name) {
                        option { value: "{r.wert()}", selected: r == rolle(), "{text}" }
                    }
                }
            }
            if ist_lauf {
                div { class: "lauf-grenzen",
                    Feld { titel: t!("von", "from"), wert: von, platzhalter: "0", los, mono: true }
                    Feld { titel: t!("bis", "to"), wert: bis, platzhalter: t!("T oder 10", "T or 10"), los, mono: true }
                }
            }
            if let Some(h) = hinweis { p { class: "rest", "{h}" } }
            if verlauf { super::rand::Randbedingungen { karte: karte.clone(), g: g.clone() } }
            if !ist_lauf {
                div { class: "eigenschaft-feld formel",
                    title: t!("Kurz für einen gleichnamigen Block: quantity A [m^2] = Formel. Leer: keine Formel.", "Short for a block of the same name: quantity A [m^2] = formula. Empty: no formula."),
                    span { {t!("Formel", "Formula")} }
                    span { class: "formel-zeile",
                        span { class: "name", "{name}" } " = "
                        Formelfeld { wert: formel, stelle, los: formel_setzen, beim_verlassen: true, platzhalter: t!("z. B. pi*d^2/4", "e.g. pi*d^2/4").to_owned() }
                    }
                    if hat_formel {
                        button { r#type: "button", class: "als-block", title: t!("Schreibt die Formel als eigenen Block block A: A = …; für Fälle, Stufen oder mehr", "Writes the formula as a block of its own block A: A = …; for cases, steps or more"),
                            onclick: als_block, {t!("als Block", "as block")}
                        }
                    }
                }
                Feld { titel: t!("Bereich", "Range"), wert: bereich, platzhalter: t!("von..bis, z. B. 0.02..0.1 oder offen 0..", "from..to, e.g. 0.02..0.1 or open 0.."), los, mono: true }
                label { class: "eigenschaft-feld",
                    span { {t!("Wertemenge", "Value set")} }
                    select {
                        onchange: move |e| {
                            if let Some(m) = Mengenwahl::ALLE.into_iter().find(|m| m.wert() == e.value()) {
                                mengenwahl.set(m);
                                aendern.call(());
                            }
                        },
                        for m in Mengenwahl::ALLE {
                            option { value: m.wert(), selected: m == mengenwahl(), "{m.text()}" }
                        }
                    }
                }
                if mengenwahl() == Mengenwahl::Liste {
                    Feld { titel: t!("Werte", "Values"), wert: liste, platzhalter: t!("z. B. 1, 2, 5, 10", "e.g. 1, 2, 5, 10"), los, mono: true }
                }
                if liste_unlesbar {
                    p { class: "rest", {t!("Die Liste braucht steigende Zahlen mit Komma dazwischen, z. B. 1, 2, 5.", "The list needs rising numbers separated by commas, e.g. 1, 2, 5.")} }
                }
                if ganz_ohne_bereich {
                    p { class: "rest", {t!("Ganze Zahlen brauchen einen Bereich, z. B. 1..10.", "Whole numbers need a range, e.g. 1..10.")} }
                }
            }
            if karte.im_baustein() {
                label { class: "eigenschaft-feld kreuz",
                    title: t!("Ein Anschluss ist eine Größe, die der Baustein nach außen zeigt: ein Platz am Rand jedes Teils. Von außen ist jede Größe erreichbar; ein Anschluss ist nur hervorgehoben und steht zuerst in der Vervollständigung.", "A port is a quantity the component shows to the outside: a place at the edge of every part. From outside every quantity is reachable; a port is only emphasised and listed first in completion."),
                    span { {t!("Anschluss", "Port")} }
                    input { r#type: "checkbox", checked: anschluss, onchange: anschluss_um }
                    span { class: "rest", {t!("am Rand jedes Teils zeigen", "show at the edge of every part")} }
                }
            }
            if !ist_lauf { GroesseImKatalog { karte: karte.clone(), name: name.clone(), spalte: g.spalte.clone() } }
            div { class: "eigenschaft-feld formel nachweis-neu",
                span { {t!("Nachweis", "Check")} }
                span { class: "formel-zeile",
                    span { class: "name", "{name}" } " ≤ "
                    Eingabefeld { wert: rechts, class: "mono", platzhalter: t!("Grenze, z. B. tau_zul", "Limit, e.g. tau_zul"),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter {
                                e.prevent_default();
                                nachweis2();
                            }
                        },
                    }
                    button { r#type: "button", onclick: move |_| nachweis3(), {t!("anlegen", "create")} }
                }
            }
            button { r#type: "button", class: "entfernen", onclick: entfernen, {t!("Größe entfernen", "Remove quantity")} }
        }
    }
}

/// Ein Glied eines Anschlusses mit Art (`a.s` von `port a: Flange`): nur zum Lesen. Einheit,
/// Bereich und Beschreibung kommen aus der Art; ein eigener Haken „Anschluss“ würde die Art
/// zerreißen, außen zeigt jedes Teil nur den Platz `a`.
#[component]
pub fn GliedEinesAnschlusses(von: protokoll::Gliedvon, g: GroesseInfo) -> Element {
    let glieder = von
        .glieder
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        div { class: "bearbeiten",
            p { class: "eigenschaft-feld",
                span { {t!("Zeichen", "Symbol")} }
                span { class: "name", "{g.name}" }
            }
            p { class: "eigenschaft-feld",
                span { {t!("Beschreibung", "Description")} }
                span { "{g.beschreibung}" }
            }
            p { class: "eigenschaft-feld",
                span { {t!("Einheit", "Unit")} }
                span { class: "mono", "[{g.einheit}]" }
            }
            p { class: "eigenschaft-feld",
                span { {t!("Anschluss", "Port")} }
                span { {t!(
                    format!("Teil von Anschluss {} ({})", von.anschluss, von.art),
                    format!("part of port {} ({})", von.anschluss, von.art)
                )} }
            }
            p { class: "rest", {t!(
                format!(
                    "Jedes Teil zeigt außen einen Platz {} für alle Glieder ({glieder}). Einheit, Bereich und Beschreibung kommen aus connector {}; ändern lässt sich das dort, den Anschluss selbst in der Zeile port {}: {}.",
                    von.anschluss, von.art, von.anschluss, von.art
                ),
                format!(
                    "Every part shows one place {} for all members ({glieder}). Unit, range and description come from connector {}; change them there, and the port itself in the line port {}: {}.",
                    von.anschluss, von.art, von.anschluss, von.art
                )
            )} }
        }
    }
}

/// Was eine Größe mit den Katalogen der Ebene zu tun hat: aus welchem sie kommt, oder in
/// welchen (bestehenden oder neuen) sie als Spalte gehen kann.
#[component]
fn GroesseImKatalog(
    karte: Karte,
    name: String,
    spalte: Option<protokoll::Spaltenauskunft>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let kataloge = karte.kataloge();
    if let Some(sp) = spalte {
        let tabelle = sp.tabelle.clone();
        let satz = if sp.formel {
            t!(
                format!(
                    "Gehört zur Variantentabelle {}: Je Zeile gibt sie eine Formel vor, nur die Eingaben dazu stellt man. Stellen kann man nur die Zeile.",
                    sp.tabelle
                ),
                format!(
                    "Belongs to the variant table {}: each row gives a formula, only its inputs are set. Only the row can be set.",
                    sp.tabelle
                )
            )
        } else {
            t!(
                format!(
                    "Gehört zur Variantentabelle {}: Ihr Wert ist der der gewählten Zeile und lässt sich nicht einzeln überschreiben. Stellen kann man nur die Zeile.",
                    sp.tabelle
                ),
                format!(
                    "Belongs to the variant table {}: its value is that of the chosen row and cannot be overridden on its own. Only the row can be set.",
                    sp.tabelle
                )
            )
        };
        return rsx! {
            p { class: "eigenschaft-feld",
                span { {t!("Gehört zu", "Belongs to")} }
                button { r#type: "button", class: "leise",
                    title: t!("Öffnet die Tabelle im Reiter Varianten", "Opens the table in the Variants tab"),
                    onclick: move |_| {
                        let mut sel = fenster.auswahl;
                        sel.set(crate::auswahl::Auswahl::nur(crate::auswahl::Gewaehlt::Auswahl(protokoll::AuswahlName::neu(&tabelle))));
                        crate::code::wechsle(fenster, crate::code::Mittelansicht::Varianten);
                    },
                    "▦ {sp.tabelle}"
                }
            }
            p { class: "rest", "{satz}" }
        };
    }
    if let Some(k) = kataloge.iter().find(|k| k.spalten.contains(&name)) {
        return rsx! {
            p { class: "rest", {t!(
                format!("Kommt aus der Variantentabelle {}: Ihr Wert ist der der gewählten Zeile. Die Zeilen bearbeitet man im Reiter Varianten.", k.name),
                format!("Comes from the variant table {}: its value is that of the chosen row. Rows are edited in the Variants tab.", k.name)
            )} }
        };
    }
    let optionen: Vec<(String, String)> = kataloge
        .iter()
        .map(|k| {
            let titel = t!(
                format!("Variantentabelle {}", k.name),
                format!("variant table {}", k.name)
            );
            (k.name.clone(), titel)
        })
        .collect();
    let aufnehmen = move |z: String| {
        if z.is_empty() {
            return;
        }
        if z == "+neu" {
            fuehre(
                fenster,
                &karte,
                Befehl::Katalog(Katalogaenderung::Neu {
                    name: String::new(),
                    spalten: vec![name.clone()],
                }),
                t!(
                    "Variantentabelle angelegt: die Zeilen im Reiter Varianten eintragen (Strg+Z holt es zurück)",
                    "Variant table created: enter the rows in the Variants tab (Ctrl+Z brings it back)"
                ),
            );
            return;
        }
        let Some(k) = kataloge.iter().find(|k| k.name == z) else {
            return;
        };
        let text = t!(
            "Spalte angelegt, alle Werte stehen auf 1 und sind einzutragen (Strg+Z nimmt sie zurück)",
            "Column created, all values are 1 and need entering (Ctrl+Z takes it back)"
        );
        // Auch eine Tabelle ohne Spalten nimmt die Größe als erste Spalte.
        let befehl = Befehl::Katalog(Katalogaenderung::SpalteAnlegen {
            katalog: k.name.clone(),
            groesse: name.clone(),
            werte: vec!["1".to_owned(); k.zeilen.len()],
        });
        fuehre(fenster, &karte, befehl, text);
    };
    rsx! {
        label { class: "eigenschaft-feld",
            title: t!("Die Größe als Spalte einer Variantentabelle: Ihr Wert kommt dann aus der gewählten Zeile, z. B. die Streckgrenze aus dem Werkstoff.", "The quantity as a column of a variant table: its value then comes from the chosen row, e.g. the yield strength from the material."),
            span { {t!("Varianten", "Variants")} }
            select { onchange: move |e| aufnehmen(e.value()),
                option { value: "", selected: true, {t!("Wert aus einer Variantentabelle …", "Value from a variant table …")} }
                for (wert, titel) in optionen {
                    option { value: "{wert}", "{titel}" }
                }
                option { value: "+neu", {t!("neue Variantentabelle", "new variant table")} }
            }
        }
    }
}
