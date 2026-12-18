//! Die Randbedingungen eines Verlaufs: die Größen, deren Kurzform ihn an einer Stelle liest
//! (`quantity x0 [m] = x(0)`), und die Blöcke, die es tun (`w(L) = 0[m]`,
//! `der(w)(0) = 0`), als Liste zum Bearbeiten und Entfernen, und eine Zeile, die eine neue
//! anlegt.
//!
//! Die rechte Seite ist eine Formel, keine Zahl: Werte kommen aus Größen und Fragen. Steht
//! dort ein neuer Name, legt derselbe Schritt die Größe mit der passenden Einheit an und
//! schreibt die Bedingung als ihre Kurzform; eine vorhandene Größe ohne Formel bekommt sie
//! ebenso. Sonst entsteht ein Block.

use dioxus::prelude::*;
use protokoll::{Befehl, BlockInfo, Blockstufe, GroesseInfo, Groessenangaben, Laufrolle};

use super::eigenschaften::{Karte, fuehre};
use super::formelfeld::{Formelfeld, Formelstelle};
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::fenster::Fensterzustand;

/// So hohe Ableitungen bietet die neue Zeile an.
const HOECHSTE_ABLEITUNG: u8 = 3;

/// Die linke Seite einer Randbedingung: `w(a)`, `der(w)(a)` oder `der(w, n)(a)`.
#[must_use]
pub fn randstelle(feld: &str, ordnung: u8, stelle: &str) -> String {
    match ordnung {
        0 => format!("{feld}({stelle})"),
        1 => format!("der({feld})({stelle})"),
        n => format!("der({feld}, {n})({stelle})"),
    }
}

/// Ob `text` ein einfacher Name ist (Buchstabe, dann Buchstaben, Ziffern, `_`).
fn ist_name(text: &str) -> bool {
    let mut z = text.chars();
    z.next().is_some_and(char::is_alphabetic) && z.all(|c| c.is_alphanumeric() || c == '_')
}

/// Ob eine Einheit als ein Faktor gilt (ohne `*`, `/`, Leerraum): `m`, `s^2`.
fn einfach(einheit: &str) -> bool {
    !einheit.contains(['*', '/', ' ', '(', ')', '·'])
}

/// Basis und Exponent einer einfachen Einheit: `s^2` → (`s`, 2), `s` → (`s`, 1).
fn potenz(einheit: &str) -> Option<(&str, i32)> {
    match einheit.split_once('^') {
        Some((b, e)) => Some((b, e.parse().ok()?)),
        None => Some((einheit, 1)),
    }
}

/// Die Einheit der `ordnung`-ten Ableitung eines Verlaufs der Einheit `feld` nach einer
/// Laufgröße der Einheit `lauf`: `m/s` nach `s` einmal → `m/s^2`.
#[must_use]
pub fn ableitungseinheit(feld: &str, lauf: &str, ordnung: u8) -> String {
    let feld = if feld.trim().is_empty() {
        "1"
    } else {
        feld.trim()
    };
    let lauf = if lauf.trim().is_empty() {
        "1"
    } else {
        lauf.trim()
    };
    if ordnung == 0 || lauf == "1" {
        return feld.to_owned();
    }
    let n = i32::from(ordnung);
    let hoch = |b: &str, e: i32| {
        if e == 1 {
            b.to_owned()
        } else {
            format!("{b}^{e}")
        }
    };
    // `m` durch `m`: kürzt sich.
    if einfach(feld)
        && einfach(lauf)
        && let (Some((b1, e1)), Some((b2, e2))) = (potenz(feld), potenz(lauf))
        && b1 == b2
    {
        let e = e1 - e2 * n;
        return match e {
            0 => "1".to_owned(),
            e if e > 0 => hoch(b1, e),
            e => format!("1/{}", hoch(b1, -e)),
        };
    }
    // `m/s` durch `s`: der Nenner wächst, statt eine zweite Teilung anzuhängen.
    if let Some((oben, unten)) = feld.rsplit_once('/')
        && einfach(unten)
        && einfach(lauf)
        && let (Some((b1, e1)), Some((b2, e2))) = (potenz(unten), potenz(lauf))
        && b1 == b2
    {
        return format!("{oben}/{}", hoch(b1, e1 + e2 * n));
    }
    let nenner = if einfach(lauf) {
        match potenz(lauf) {
            Some((b, e)) => hoch(b, e * n),
            None => format!("({lauf})^{n}"),
        }
    } else if n == 1 {
        format!("({lauf})")
    } else {
        format!("({lauf})^{n}")
    };
    if feld == "1" {
        format!("1/{nenner}")
    } else if feld.contains('/') {
        format!("({feld})/{nenner}")
    } else {
        format!("{feld}/{nenner}")
    }
}

/// Vorschlag für den Namen der rechten Seite: `v0` am Anfang, `v_L` am Ende, mit Ableitung
/// `dv0`, `d2v_L`; frei unter `vergeben`.
#[must_use]
pub fn namensvorschlag(
    feld: &str,
    ordnung: u8,
    stelle: &str,
    anfang: &str,
    vergeben: &[String],
) -> String {
    let stamm = match ordnung {
        0 => feld.to_owned(),
        1 => format!("d{feld}"),
        n => format!("d{n}{feld}"),
    };
    let stelle = stelle.trim();
    let basis = if stelle == anfang.trim() {
        format!("{stamm}0")
    } else if ist_name(stelle) {
        format!("{stamm}_{stelle}")
    } else {
        format!("{stamm}_r")
    };
    if !vergeben.contains(&basis) {
        return basis;
    }
    (2..=vergeben.len() + 2)
        .map(|i| format!("{basis}_{i}"))
        .find(|n| !vergeben.contains(n))
        .unwrap_or(basis)
}

/// Führt `befehl` aus und lässt danach den Verlauf `feld` gewählt: Das Formular mit seinen
/// Randbedingungen bleibt stehen.
fn fuehre_beim_verlauf(
    fenster: &Fensterzustand,
    karte: &Karte,
    feld: &str,
    befehl: Befehl,
    erledigt: &str,
) {
    let g = Gewaehlt::Groesse(protokoll::GroesseName::neu(feld));
    let mut auswahl = fenster.auswahl;
    crate::aendern::fuehre_dann(*fenster, karte.ziel(), befehl, erledigt, move || {
        auswahl.set(Auswahl::nur(g));
    });
}

/// Welche Stelle die neue Zeile nimmt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stellenwahl {
    Anfang,
    Ende,
    Andere,
}

/// Der Abschnitt „Randbedingungen“ im Formular eines Verlaufs.
#[component]
pub fn Randbedingungen(karte: Karte, g: GroesseInfo) -> Element {
    let Laufrolle::Verlauf { lauf } = g.lauf.clone() else {
        return rsx! {};
    };
    let feld = g.name.to_string();
    let (von, bis, lauf_einheit) = karte
        .groessen()
        .into_iter()
        .find(|l| l.name.als_str() == lauf)
        .and_then(|l| match l.lauf {
            Laufrolle::Laufgroesse { von, bis } => Some((von, bis, l.einheit)),
            _ => None,
        })
        .unwrap_or_else(|| ("0".to_owned(), String::new(), String::new()));
    let liste: Vec<BlockInfo> = karte.randbedingungen(&feld);
    let groessen: Vec<GroesseInfo> = karte.randgroessen(&feld);
    rsx! {
        div { class: "randbedingungen",
            h4 { {t!("Randbedingungen", "Boundary conditions")} }
            p { class: "rest", {t!(
                format!("Bedingungen an einzelnen Stellen von {lauf}: der Wert oder eine Ableitung am Rand oder dazwischen. Rechts steht eine Größe oder Formel, keine feste Zahl im Formular."),
                format!("Conditions at single points of {lauf}: the value or a derivative at a bound or in between. The right side is a quantity or formula, not a fixed number in the form.")
            )} }
            if liste.is_empty() && groessen.is_empty() {
                p { class: "rest leer", {t!("Noch keine Randbedingung.", "No boundary condition yet.")} }
            }
            for r in groessen {
                Randgroesse { key: "{karte.nummer()}-g-{r.name}", karte: karte.clone(), feld: feld.clone(), g: r }
            }
            for b in liste {
                Randzeile { key: "{karte.nummer()}-{b.name}", karte: karte.clone(), feld: feld.clone(), blk: b }
            }
            NeueRandbedingung {
                key: "{karte.nummer()}-{feld}",
                karte: karte.clone(),
                feld: feld.clone(),
                einheit: g.einheit.clone(),
                lauf_einheit,
                von,
                bis,
            }
        }
    }
}

/// Eine vorhandene Randbedingung: der Block mit seiner Formel zum Bearbeiten, wählen,
/// entfernen.
#[component]
fn Randzeile(karte: Karte, feld: String, blk: BlockInfo) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = blk.name.to_string();
    let alt = blk.formel.clone();
    let formel = use_signal(|| blk.formel.clone());
    let geaendert = *formel.read() != alt;
    let stelle = Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: Some(name.clone()),
    };
    let speichern = use_callback({
        let (karte, name, feld) = (karte.clone(), name.clone(), feld.clone());
        move |()| {
            let text = formel.peek().trim().to_owned();
            if text.is_empty() {
                return;
            }
            fuehre_beim_verlauf(
                &fenster,
                &karte,
                &feld,
                Befehl::Inhalt {
                    block: name.clone(),
                    stufe: Blockstufe::Text(text),
                },
                t!("Randbedingung gespeichert", "Boundary condition saved"),
            );
        }
    });
    let entfernen = {
        let (karte, name, feld) = (karte.clone(), name.clone(), feld.clone());
        move |_| {
            fuehre_beim_verlauf(
                &fenster,
                &karte,
                &feld,
                Befehl::Entfernen(vec![format!("block:{name}")]),
                t!(
                    "Randbedingung entfernt (Strg+Z holt sie zurück)",
                    "Boundary condition removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    let waehlen = {
        let kennung = blk.name.clone();
        move |_| {
            let mut auswahl = fenster.auswahl;
            auswahl.set(Auswahl::nur(Gewaehlt::Block(kennung.clone())));
        }
    };
    rsx! {
        div { class: "randzeile",
            button { r#type: "button", class: "blockname",
                title: t!(format!("Block {name} wählen"), format!("Select block {name}")),
                onclick: waehlen, "{name}"
            }
            span { class: "formel-zeile",
                Formelfeld { wert: formel, stelle, los: speichern }
                if geaendert {
                    button { r#type: "button", title: t!("Formel übernehmen (Eingabe)", "Apply formula (Enter)"),
                        onclick: move |_| speichern.call(()), {t!("übernehmen", "apply")}
                    }
                }
                button { r#type: "button", class: "weg",
                    title: t!("Randbedingung entfernen", "Remove boundary condition"),
                    onclick: entfernen, "✕"
                }
            }
        }
    }
}

/// Eine Randbedingung als Kurzform einer Größe (`quantity x0 [m] = x(0)`): die Formel zum
/// Bearbeiten, die Größe zum Wählen; entfernen nimmt die Formel weg, die Größe bleibt.
#[component]
fn Randgroesse(karte: Karte, feld: String, g: GroesseInfo) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = g.name.to_string();
    let alt = g.formel.clone().unwrap_or_default();
    let formel = use_signal(|| alt.clone());
    let geaendert = *formel.read() != alt;
    let stelle = Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: Some(String::new()),
    };
    let speichern = use_callback({
        let (karte, name, feld) = (karte.clone(), name.clone(), feld.clone());
        move |()| {
            let text = formel.peek().trim().to_owned();
            if text.is_empty() {
                return;
            }
            fuehre_beim_verlauf(
                &fenster,
                &karte,
                &feld,
                Befehl::Groessenformel {
                    name: name.clone(),
                    formel: text,
                },
                t!("Randbedingung gespeichert", "Boundary condition saved"),
            );
        }
    });
    let entfernen = {
        let (karte, name, feld) = (karte.clone(), name.clone(), feld.clone());
        move |_| {
            fuehre_beim_verlauf(
                &fenster,
                &karte,
                &feld,
                Befehl::Groessenformel {
                    name: name.clone(),
                    formel: String::new(),
                },
                &t!(
                    format!(
                        "Randbedingung entfernt, die Größe {name} bleibt (Strg+Z holt sie zurück)"
                    ),
                    format!(
                        "Boundary condition removed, the quantity {name} stays (Ctrl+Z brings it back)"
                    )
                ),
            );
        }
    };
    let waehlen = {
        let kennung = g.name.clone();
        move |_| {
            let mut auswahl = fenster.auswahl;
            auswahl.set(Auswahl::nur(Gewaehlt::Groesse(kennung.clone())));
        }
    };
    let beschreibung = if g.beschreibung.is_empty() {
        name.clone()
    } else {
        format!("{name} · {}", g.beschreibung)
    };
    rsx! {
        div { class: "randzeile",
            button { r#type: "button", class: "blockname",
                title: t!(format!("Größe {name} wählen"), format!("Select quantity {name}")),
                onclick: waehlen, "{beschreibung}"
            }
            span { class: "formel-zeile",
                span { class: "name", "{name}" } " = "
                Formelfeld { wert: formel, stelle, los: speichern }
                if geaendert {
                    button { r#type: "button", title: t!("Formel übernehmen (Eingabe)", "Apply formula (Enter)"),
                        onclick: move |_| speichern.call(()), {t!("übernehmen", "apply")}
                    }
                }
                button { r#type: "button", class: "weg",
                    title: t!(format!("Randbedingung entfernen (die Größe {name} bleibt)"), format!("Remove boundary condition (the quantity {name} stays)")),
                    onclick: entfernen, "✕"
                }
            }
        }
    }
}

/// Die Zeile, die eine neue Randbedingung anlegt: was (Wert oder Ableitung), wo (Anfang,
/// Ende oder eine Stelle als Formel), und die rechte Seite als Formel.
#[component]
fn NeueRandbedingung(
    karte: Karte,
    feld: String,
    einheit: String,
    lauf_einheit: String,
    von: String,
    bis: String,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let namen: Vec<String> = karte
        .groessen()
        .iter()
        .map(|g| g.name.to_string())
        .collect();
    let mut ordnung = use_signal(|| 0u8);
    let mut stellenwahl = use_signal(|| Stellenwahl::Anfang);
    let andere = use_signal(String::new);
    let stelle = match stellenwahl() {
        Stellenwahl::Anfang => von.clone(),
        Stellenwahl::Ende => bis.clone(),
        Stellenwahl::Andere => andere.read().trim().to_owned(),
    };
    let vorschlag = namensvorschlag(&feld, ordnung(), &stelle, &von, &namen);
    let mut rechts = use_signal(|| vorschlag.clone());
    // Folgt die rechte Seite noch dem Vorschlag, wandert sie mit Stelle und Ableitung mit.
    let mut letzter_vorschlag = use_signal(|| vorschlag.clone());
    if *letzter_vorschlag.peek() != vorschlag {
        if *rechts.peek() == *letzter_vorschlag.peek() {
            rechts.set(vorschlag.clone());
        }
        letzter_vorschlag.set(vorschlag.clone());
    }
    let r = rechts.read().trim().to_owned();
    let neue_einheit = ableitungseinheit(&einheit, &lauf_einheit, ordnung());
    let neu = (ist_name(&r) && !namen.contains(&r)).then(|| r.clone());
    // Eine vorhandene Zahl-Größe ohne Formel nimmt die Bedingung als ihre Kurzform auf.
    let vorhanden = karte
        .groessen()
        .into_iter()
        .any(|g| g.name.als_str() == r && g.formel.is_none() && g.lauf == Laufrolle::Keine)
        .then(|| r.clone());
    let links = randstelle(
        &feld,
        ordnung(),
        if stelle.is_empty() { "…" } else { &stelle },
    );
    let ergebnis = match (&neu, &vorhanden) {
        (Some(n), _) => t!(
            format!("Legt die Größe {n} an: quantity {n} [{neue_einheit}] = {links}"),
            format!("Creates the quantity {n}: quantity {n} [{neue_einheit}] = {links}")
        ),
        (None, Some(n)) => t!(
            format!("Schreibt die Bedingung in die Zeile von {n}: quantity {n} = {links}"),
            format!("Writes the condition into the line of {n}: quantity {n} = {links}")
        ),
        (None, None) => t!(
            format!("Legt den Block {links} = {r} an"),
            format!("Creates the block {links} = {r}")
        ),
    };
    let fehlt_stelle = stelle.is_empty();
    let formelstelle = Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: None,
    };
    let anlegen = use_callback({
        let (karte, feld, links, neue_einheit) = (
            karte.clone(),
            feld.clone(),
            links.clone(),
            neue_einheit.clone(),
        );
        let (stelle, neu, vorhanden) = (stelle.clone(), neu.clone(), vorhanden.clone());
        move |()| {
            let rechts_text = rechts.peek().trim().to_owned();
            if stelle.is_empty() || rechts_text.is_empty() {
                return;
            }
            if neu.is_none()
                && let Some(n) = &vorhanden
            {
                fuehre_beim_verlauf(
                    &fenster,
                    &karte,
                    &feld,
                    Befehl::Groessenformel {
                        name: n.clone(),
                        formel: links.clone(),
                    },
                    &t!(
                        format!("Randbedingung angelegt: {n} = {links}"),
                        format!("Boundary condition created: {n} = {links}")
                    ),
                );
                return;
            }
            let neu = neu.as_ref().map(|n| Groessenangaben {
                name: n.clone(),
                einheit: neue_einheit.clone(),
                bereich: String::new(),
                beschreibung: t!(
                    format!("Randwert {links}"),
                    format!("Boundary value {links}")
                ),
                anschluss: false,
                lauf: Laufrolle::Keine,
                menge: None,
            });
            fuehre(
                fenster,
                &karte,
                Befehl::RandbedingungAnlegen {
                    feld: feld.clone(),
                    ordnung: *ordnung.peek(),
                    stelle: stelle.clone(),
                    rechts: rechts_text.clone(),
                    neu,
                },
                &t!(
                    format!("Randbedingung angelegt: {links} = {rechts_text}"),
                    format!("Boundary condition created: {links} = {rechts_text}")
                ),
            );
        }
    });
    let ende_titel = if bis.is_empty() {
        "…".to_owned()
    } else {
        bis.clone()
    };
    rsx! {
        div { class: "rand-neu",
            div { class: "zeile",
                select { class: "mono",
                    title: t!("Wert oder Ableitung", "Value or derivative"),
                    onchange: move |e| ordnung.set(e.value().parse().unwrap_or(0)),
                    for n in 0..=HOECHSTE_ABLEITUNG {
                        option { value: "{n}", selected: n == ordnung(),
                            {match n {
                                0 => feld.clone(),
                                1 => format!("der({feld})"),
                                n => format!("der({feld}, {n})"),
                            }}
                        }
                    }
                }
                span { class: "mono", "(" }
                select { class: "mono",
                    title: t!("An welcher Stelle", "At which point"),
                    onchange: move |e| stellenwahl.set(match e.value().as_str() {
                        "ende" => Stellenwahl::Ende,
                        "andere" => Stellenwahl::Andere,
                        _ => Stellenwahl::Anfang,
                    }),
                    option { value: "anfang", selected: stellenwahl() == Stellenwahl::Anfang, "{von}" }
                    if !bis.is_empty() {
                        option { value: "ende", selected: stellenwahl() == Stellenwahl::Ende, "{ende_titel}" }
                    }
                    option { value: "andere", selected: stellenwahl() == Stellenwahl::Andere, {t!("Stelle …", "point …")} }
                }
                if stellenwahl() == Stellenwahl::Andere {
                    span { title: t!("Die Stelle als Formel in der Einheit der Laufgröße", "The point as a formula in the unit of the domain"),
                        Formelfeld { wert: andere, fokus: true,
                            stelle: Formelstelle { datei: karte.datei(), ebene: karte.ebene(), block: Some(String::new()) },
                            los: move |()| {},
                            platzhalter: t!("z. B. L/2", "e.g. L/2").to_owned() }
                    }
                }
                span { class: "mono", ") =" }
            }
            div { class: "zeile",
                span { class: "formel-zeile",
                    Formelfeld { wert: rechts, stelle: formelstelle, los: anlegen,
                        platzhalter: t!("Größe oder Formel, z. B. v0", "quantity or formula, e.g. v0").to_owned(),
                    }
                    button { r#type: "button", disabled: fehlt_stelle || r.is_empty(),
                        title: "{ergebnis}",
                        onclick: move |_| anlegen.call(()),
                        {t!("anlegen", "create")}
                    }
                }
            }
            if let Some(n) = &neu {
                p { class: "rest", {t!(
                    format!("{n} ist neu: quantity {n} [{neue_einheit}] = {links}. Ihren Wert gibt die Frage."),
                    format!("{n} is new: quantity {n} [{neue_einheit}] = {links}. The question gives its value.")
                )} }
            } else if let Some(n) = &vorhanden {
                p { class: "rest", {t!(
                    format!("Die Bedingung kommt in die Zeile von {n}: quantity {n} = {links}."),
                    format!("The condition goes into the line of {n}: quantity {n} = {links}.")
                )} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn einheit_der_ableitung() {
        assert_eq!(ableitungseinheit("m/s", "s", 0), "m/s");
        assert_eq!(ableitungseinheit("m/s", "s", 1), "m/s^2");
        assert_eq!(ableitungseinheit("m", "s", 2), "m/s^2");
        assert_eq!(ableitungseinheit("mm", "m", 1), "mm/m");
        assert_eq!(ableitungseinheit("m", "m", 1), "1");
        assert_eq!(ableitungseinheit("m", "m", 2), "1/m");
        assert_eq!(ableitungseinheit("N*m", "m", 2), "N*m/m^2");
        assert_eq!(ableitungseinheit("", "s", 1), "1/s");
        assert_eq!(ableitungseinheit("m", "", 1), "m");
        assert_eq!(ableitungseinheit("kg/(m*s)", "s", 1), "(kg/(m*s))/s");
        for (f, l, n) in [
            ("m/s", "s", 1),
            ("N*m", "m", 2),
            ("kg/(m*s)", "s", 1),
            ("", "s", 3),
        ] {
            let e = ableitungseinheit(f, l, n);
            assert!(wirknetz_einheit::lies(&e).is_ok(), "{e}");
        }
    }

    #[test]
    fn namen_fuer_die_rechte_seite() {
        let leer: Vec<String> = Vec::new();
        assert_eq!(namensvorschlag("v", 0, "0", "0", &leer), "v0");
        assert_eq!(namensvorschlag("w", 1, "L", "0", &leer), "dw_L");
        assert_eq!(namensvorschlag("w", 2, "L/2", "0", &leer), "d2w_r");
        assert_eq!(
            namensvorschlag("v", 0, "0", "0", &["v0".to_owned()]),
            "v0_2"
        );
        assert_eq!(randstelle("w", 2, "L"), "der(w, 2)(L)");
    }
}
