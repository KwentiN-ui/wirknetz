//! Einen Block bearbeiten: Name, die Leiter der Wissensformen (Abhängigkeit, Waage, Stärke,
//! Formel) mit dem Editor der offenen Stufe, ein Block aus Zeilen als Text (Stufen,
//! Kennlinie, Fälle), entfernen. [`Blocktext`] dient auch Auswahlen und Katalogen.

use dioxus::prelude::*;
use protokoll::{Befehl, BlockForm, BlockInfo, Blockstufe, Laufrolle, TextAnfrage, Zeilen};

use super::eigenschaften::{Karte, Namensfeld, fuehre};
use super::formelfeld::{Formelfeld, Formelstelle};
use super::stufen::{
    Stufe, Vorlage, blockname_im_kopf, exponenten, formel_vorschlag, textstueck, waage_aus,
};
use crate::arbeit::im_hintergrund;
use crate::feld::{Eingabefeld, Feldart, Wertfeld};
use crate::fenster::Fensterzustand;

thread_local! {
    /// Bis wann der nächste Block in den Eigenschaften seine Formel mit Fokus öffnet, mit
    /// der Vorlage dafür (nach „Block mit ihr anlegen“ oder einem Block zwischen Verläufen;
    /// bis das neue Bild da ist, baut sich die Karte mehrmals auf).
    static FORMEL_FOKUS: std::cell::RefCell<Option<(std::time::Instant, String)>> =
        const { std::cell::RefCell::new(None) };
    /// Bis wann der nächste Block den Fokus in sein Namensfeld legt (nach „+ Block“).
    static NAME_FOKUS: std::cell::Cell<Option<std::time::Instant>> =
        const { std::cell::Cell::new(None) };
}

/// Wie lange ein Fokuswunsch für den nächsten Block gilt.
const FOKUS_SEKUNDEN: f64 = 4.0;

/// Der nächste Block öffnet seine Formel mit Fokus, vorbelegt mit `vorlage` (leer: aus
/// seinen Größen).
pub fn formel_fokus_setzen(vorlage: String) {
    NAME_FOKUS.with(|f| f.set(None));
    FORMEL_FOKUS.with(|f| *f.borrow_mut() = Some((std::time::Instant::now(), vorlage)));
}

/// Ob ein neuer Block seine Formel gleich mit Fokus öffnen soll, mit der Vorlage.
fn formel_fokus_gewuenscht() -> Option<String> {
    FORMEL_FOKUS.with(|f| {
        f.borrow()
            .as_ref()
            .filter(|(t, _)| t.elapsed().as_secs_f64() < FOKUS_SEKUNDEN)
            .map(|(_, v)| v.clone())
    })
}

/// Der nächste Block legt den Fokus in sein Namensfeld, der Name ist markiert.
pub fn name_fokus_setzen() {
    FORMEL_FOKUS.with(|f| *f.borrow_mut() = None);
    NAME_FOKUS.with(|f| f.set(Some(std::time::Instant::now())));
}

/// Ob das Namensfeld eines neuen Blocks den Fokus nehmen soll.
fn name_fokus_gewuenscht() -> bool {
    NAME_FOKUS.with(|f| {
        f.get()
            .is_some_and(|t| t.elapsed().as_secs_f64() < FOKUS_SEKUNDEN)
    })
}

/// Der Name ist getippt: Ein Neuaufbau der Karte holt den Fokus nicht mehr zurück.
fn name_fokus_erledigt() {
    NAME_FOKUS.with(|f| f.set(None));
}

/// Ein Block mit mehreren Zeilen, nur zum Lesen: die Zeilen mit Namen und Formel. Bearbeiten
/// kommt mit der Liste der Zeilen (G2 Teil B).
#[component]
pub fn GruppeLesen(blk: BlockInfo) -> Element {
    let n = blk.zeilen.len();
    rsx! {
        div { class: "gruppe-lesen",
            p { class: "hinweis",
                {t!(format!("{n} Gleichungen in einem Block."), format!("{n} equations in one block."))}
            }
            ul {
                for z in blk.zeilen.iter() {
                    li { key: "{z.block}",
                        if let Some(name) = &z.name {
                            span { class: "zeilenname", "{name}: " }
                        }
                        code { "{z.formel}" }
                    }
                }
            }
        }
    }
}

/// Das Formular eines Blocks.
#[component]
pub fn BlockBearbeiten(karte: Karte, blk: BlockInfo, zeilen: Zeilen) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let name = blk.name.to_string();
    let jetzt = Stufe::von(blk.form);
    // Eine Formel ist die oberste Stufe (für die Exponenten beim Senken).
    let stufe = Blockstufe::aus_text(&blk.formel)
        .or_else(|| (jetzt == Some(Stufe::Formel)).then(|| Blockstufe::Text(blk.formel.clone())));
    let groessen: Vec<String> = Blockstufe::aus_text(&blk.formel)
        .map(|s| s.groessen())
        .unwrap_or_default();
    // Nach „Block mit ihr anlegen“ oder einem Block zwischen Verläufen steht der Fokus gleich
    // in der Formel; nach „+ Block“ im Namen.
    let vorlage = if jetzt == Some(Stufe::Formel) {
        None
    } else {
        formel_fokus_gewuenscht()
    };
    let gewuenscht = vorlage.is_some();
    let name_fokus = !gewuenscht && name_fokus_gewuenscht();
    let mut formel_offen = use_signal(|| jetzt == Some(Stufe::Formel) || gewuenscht);
    // „Formel“ geklickt: Das Feld erscheint mit dem Fokus, Tippen geht hinein.
    let mut formel_geklickt = use_signal(|| false);
    let mut formel = use_signal(|| {
        if jetzt == Some(Stufe::Formel) {
            blk.formel.clone()
        } else {
            vorlage.clone().unwrap_or_default()
        }
    });
    let setze = {
        let (karte, name) = (karte.clone(), name.clone());
        move |s: Blockstufe, text: &str| {
            fuehre(
                fenster,
                &karte,
                Befehl::Inhalt {
                    block: name.clone(),
                    stufe: s,
                },
                text,
            );
        }
    };
    let offen = formel_offen();
    // Blau ist der Reiter, dessen Editor offen ist: „Formel“ öffnet erst das Feld und ändert
    // den Block beim Übernehmen; bis dahin ist die alte Stufe nur noch erreicht.
    let aktiv = |s: Stufe| {
        if s == Stufe::Formel {
            offen
        } else {
            Some(s) == jetzt && !offen
        }
    };
    let erreicht = |s: Stufe| {
        let unter = jetzt.is_some_and(|j| (s as u8) < (j as u8));
        unter || (s != Stufe::Formel && Some(s) == jetzt && offen)
    };
    let klick = {
        let (setze, groessen, stufe) = (setze.clone(), groessen.clone(), stufe.clone());
        move |s: Stufe| {
            if Some(s) == jetzt {
                return;
            }
            let exp = exponenten(stufe.as_ref());
            let senken = jetzt.is_some_and(|j| (s as u8) < (j as u8));
            let nach = if senken {
                t!("Gesenkt", "Lowered")
            } else {
                t!("Gehoben", "Raised")
            };
            match s {
                Stufe::Abhaengigkeit => setze(
                    Blockstufe::Abhaengigkeit(groessen.clone()),
                    &t!(
                        format!("{nach}: Abhängigkeit (Strg+Z holt das Wissen zurück)"),
                        format!("{nach}: dependency (Ctrl+Z brings the knowledge back)")
                    ),
                ),
                Stufe::Waage => {
                    let waage = exp.as_deref().and_then(waage_aus).unwrap_or_else(|| {
                        let (l, r) = groessen.split_at(groessen.len().min(1));
                        Blockstufe::Waage {
                            links: l.to_vec(),
                            rechts: r.to_vec(),
                        }
                    });
                    setze(
                        waage,
                        &t!(
                            format!("{nach}: Waage. Die Seiten unten prüfen."),
                            format!("{nach}: balance. Check the sides below.")
                        ),
                    );
                }
                Stufe::Staerke => {
                    let v =
                        exp.unwrap_or_else(|| groessen.iter().map(|g| (g.clone(), 1.0)).collect());
                    setze(
                        Blockstufe::Staerke(v),
                        &t!(
                            format!("{nach}: Stärke. Die Exponenten unten prüfen."),
                            format!("{nach}: scaling. Check the exponents below.")
                        ),
                    );
                }
                Stufe::Formel => {
                    if formel.peek().is_empty() {
                        let vorschlag = exp
                            .as_deref()
                            .and_then(|v| formel_vorschlag(v, |_| false))
                            .or_else(|| groessen.first().map(|g| format!("{g} = ")));
                        if let Some(v) = vorschlag {
                            formel.set(v);
                        }
                    }
                    formel_offen.set(true);
                    formel_geklickt.set(true);
                }
            }
        }
    };
    // Zuletzt übergeben (anfangs die Formel im Modell): Eingabe, Knopf und Verlassen senden
    // dieselbe Formel nur einmal.
    let mut formel_gesendet = use_signal(|| {
        if jetzt == Some(Stufe::Formel) {
            formel.peek().clone()
        } else {
            String::new()
        }
    });
    let formel_los = use_callback({
        let setze = setze.clone();
        move |()| {
            if formel.peek().trim() == formel_gesendet.peek().trim() {
                return;
            }
            formel_gesendet.set(formel.peek().clone());
            setze(
                Blockstufe::Text(formel.peek().clone()),
                t!("Formel gespeichert", "Formula saved"),
            );
        }
    });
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
    // Ein Block `A: A = Formel` zu einer Größe A ohne Formel geht in ihre Zeile.
    let in_groesse = blk.form == BlockForm::Gleichung
        && blk
            .formel
            .split_once('=')
            .is_some_and(|(links, _)| links.trim() == name)
        && karte.groessen().iter().any(|g| {
            g.name.als_str() == name
                && g.formel.is_none()
                && !matches!(g.lauf, Laufrolle::Laufgroesse { .. })
        });
    let in_groesse_klick = {
        let (karte, name) = (karte.clone(), name.clone());
        move |_| {
            fuehre(
                fenster,
                &karte,
                Befehl::BlockAlsFormel {
                    block: name.clone(),
                },
                t!(
                    "Formel steht jetzt bei der Größe",
                    "The formula is now on the quantity"
                ),
            );
        }
    };
    let stelle = Formelstelle {
        datei: karte.datei(),
        ebene: karte.ebene(),
        block: Some(name.clone()),
    };
    let tabelle = matches!(blk.form, BlockForm::Fallblock | BlockForm::Kennlinie);
    rsx! {
        div { class: "bearbeiten",
            label { class: "eigenschaft-feld", span { {t!("Name", "Name")} }
                Namensfeld { karte: karte.clone(), art: "block", name: name.clone(),
                    fokus: name_fokus, ongetippt: move |()| name_fokus_erledigt() }
            }
            if in_groesse {
                p {
                    button { r#type: "button",
                        title: t!(
                            format!("Schreibt die Formel in die Zeile der Größe: quantity {name} [...] = …; der Block verschwindet aus dem Bild"),
                            format!("Writes the formula into the quantity's line: quantity {name} [...] = …; the block disappears from the picture")
                        ),
                        onclick: in_groesse_klick,
                        {t!("In die Größe schreiben", "Write into the quantity")}
                    }
                }
            }
            if jetzt.is_some() {
                div { class: "leiter", role: "group",
                    for s in Stufe::ALLE {
                        button { r#type: "button",
                            class: if aktiv(s) { "stufe aktiv" } else if erreicht(s) { "stufe erreicht" } else { "stufe" },
                            title: s.hilfe(),
                            onclick: {
                                let mut klick = klick.clone();
                                move |_| klick(s)
                            },
                            "{s.name()}"
                        }
                    }
                }
            }
            // Offen ist nur der Editor des blauen Reiters.
            if !(offen && jetzt != Some(Stufe::Formel)) {
                Stufeneditor { karte: karte.clone(), name: name.clone(), stufe: stufe.clone() }
            }
            if offen {
                label { class: "eigenschaft-feld formel",
                    span { {t!("Formel", "Formula")} }
                    span { class: "formel-zeile",
                        Formelfeld { wert: formel, stelle, los: formel_los, fokus: gewuenscht || formel_geklickt(), beim_verlassen: true,
                            platzhalter: t!("z. B. P = M*om oder tau <= tau_zul", "e.g. P = M*om or tau <= tau_zul").to_owned() }
                        button { r#type: "button", onclick: move |_| formel_los.call(()), {t!("übernehmen", "apply")} }
                    }
                }
            }
            if blk.form != BlockForm::Katalog {
                Blocktext { karte: karte.clone(), name: name.clone(), zeilen, groessen: groessen.clone(), tabelle, auswahl: false }
            }
            button { r#type: "button", class: "entfernen", onclick: entfernen, {t!("Block entfernen", "Remove block")} }
        }
    }
}

/// Der Editor der Stufe: Größen einer Abhängigkeit, Seiten einer Waage, Exponenten einer
/// Stärke.
#[component]
fn Stufeneditor(karte: Karte, name: String, stufe: Option<Blockstufe>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let setze = {
        let (karte, name) = (karte.clone(), name.clone());
        move |s: Blockstufe, text: &str| {
            fuehre(
                fenster,
                &karte,
                Befehl::Inhalt {
                    block: name.clone(),
                    stufe: s,
                },
                text,
            );
        }
    };
    match stufe {
        Some(Blockstufe::Abhaengigkeit(v)) => rsx! {
            p { class: "rest", {t!("Weitere Größen: im Bild eine Linie vom Punkt am Rand einer Größe zum Block ziehen.", "Further quantities: in the picture, drag a line from the dot at a quantity's edge to the block.")} }
            div { class: "chips",
                for g in v {
                    span { key: "{g}", class: "chip", span { class: "name", "{g}" }
                        button { r#type: "button", title: t!("vom Block lösen", "detach from the block"),
                            onclick: {
                                let (karte, name, g) = (karte.clone(), name.clone(), g.clone());
                                move |_| fuehre(fenster, &karte, Befehl::Verbinden { block: name.clone(), groesse: g.clone(), loesen: true }, t!("Gelöst", "Detached"))
                            },
                            "×"
                        }
                    }
                }
            }
        },
        Some(Blockstufe::Waage { links, rechts }) => {
            let seite = |eigene: &[String], links_ist: bool| -> Element {
                rsx! {
                    div { class: "seite",
                        for g in eigene.iter().cloned() {
                            button { key: "{g}", r#type: "button", class: "chip", title: t!("auf die andere Seite", "to the other side"),
                                onclick: {
                                    let (mut l, mut r, setze, g) = (links.clone(), rechts.clone(), setze.clone(), g.clone());
                                    move |_| {
                                        let (eigene, andere) = if links_ist { (&mut l, &mut r) } else { (&mut r, &mut l) };
                                        eigene.retain(|x| *x != g);
                                        andere.push(g.clone());
                                        setze(Blockstufe::Waage { links: l.clone(), rechts: r.clone() }, t!("Seite gewechselt", "Side switched"));
                                    }
                                },
                                "{g} ⇄"
                            }
                        }
                    }
                }
            };
            rsx! {
                p { class: "rest", {t!("Links und rechts steigen gemeinsam; auf derselben Seite gleicht eine Größe die andere aus. Klick wechselt die Seite.", "Left and right rise together; on the same side one quantity balances the other. Click switches the side.")} }
                div { class: "waage",
                    {seite(&links, true)}
                    div { class: "strich" }
                    {seite(&rechts, false)}
                }
            }
        }
        Some(Blockstufe::Staerke(v)) => rsx! {
            p { class: "rest", {t!("Exponent je Größe: Das Produkt der Potenzen bleibt gleich. 1 heißt verhältnisgleich, −1 umgekehrt.", "Exponent per quantity: the product of the powers stays constant. 1 means proportional, −1 inversely.")} }
            for (i, (g, e)) in v.clone().into_iter().enumerate() {
                label { key: "{g}", class: "eigenschaft-feld",
                    span { class: "name", "{g}" }
                    Wertfeld { text: super::stufen::kurz(e), class: "mono kurz",
                        onwert: {
                            let (v, setze) = (v.clone(), setze.clone());
                            move |w: String| {
                                if let Ok(x) = protokoll::dezimalpunkt(w.trim()).parse::<f64>() {
                                    let mut neu = v.clone();
                                    if let Some(p) = neu.get_mut(i) {
                                        p.1 = x;
                                    }
                                    setze(Blockstufe::Staerke(neu), t!("Exponent geändert", "Exponent changed"));
                                }
                            }
                        },
                    }
                }
            }
        },
        Some(Blockstufe::Text(_)) | None => rsx! {},
    }
}

/// Einen Block (oder mit `auswahl` eine Auswahl, einen Katalog) als Text schreiben, Kopf und
/// Zeilen wie in der Datei. Bei Blöcken aus Zeilen offen, sonst eingeklappt.
#[component]
pub fn Blocktext(
    karte: Karte,
    name: String,
    zeilen: Zeilen,
    groessen: Vec<String>,
    tabelle: bool,
    auswahl: bool,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut text = use_signal(String::new);
    let mut angefasst = use_signal(|| false);
    let mut veraltet = use_signal(|| false);
    let mut geladen = use_signal(|| false);
    let mut offen = use_signal(|| tabelle);
    // Den Text des Blocks aus der Datei holen, sobald der Bereich offen ist.
    let datei = karte.datei();
    let name_laden = name.clone();
    use_effect(move || {
        if !offen() || *geladen.peek() {
            return;
        }
        let Some(ordner) = fenster
            .projekt
            .peek()
            .offen()
            .map(|o| std::sync::Arc::clone(&o.projekt.ordner))
        else {
            return;
        };
        geladen.set(true);
        let anfrage = TextAnfrage {
            datei: datei.clone(),
        };
        let name_laden = name_laden.clone();
        spawn(async move {
            let Some(Ok(t)) = im_hintergrund(move || ordner.bestand().text(&anfrage)).await else {
                geladen.set(false);
                return;
            };
            // Was der Nutzer schon geschrieben hat, bleibt.
            if *angefasst.peek() {
                return;
            }
            let stueck = textstueck(&t.text, zeilen.erste, zeilen.letzte);
            // Das Bild kann hinter der Datei herhinken: nur der eigene Text.
            if blockname_im_kopf(&stueck) == Some(name_laden.as_str()) {
                text.set(stueck);
            } else {
                veraltet.set(true);
            }
        });
    });
    let uebernehmen = {
        let name = name.clone();
        move || {
            let t = text.peek().clone();
            if auswahl {
                fuehre(
                    fenster,
                    &karte,
                    Befehl::Auswahltext {
                        auswahl: name.clone(),
                        text: t,
                    },
                    t!("Zeilen geschrieben", "Rows written"),
                );
            } else {
                fuehre(
                    fenster,
                    &karte,
                    Befehl::Blocktext {
                        block: name.clone(),
                        text: t,
                    },
                    t!("Block geschrieben", "Block written"),
                );
            }
        }
    };
    let u2 = uebernehmen.clone();
    let u3 = uebernehmen;
    let vorlagen: &[Vorlage] = if auswahl {
        &Vorlage::AUSWAHL
    } else {
        &Vorlage::BLOCK
    };
    let titel = if tabelle || auswahl {
        t!("Zeilen bearbeiten", "Edit rows")
    } else {
        t!(
            "Als Tabelle, Kennlinie oder Fälle schreiben",
            "Write as table, curve or cases"
        )
    };
    rsx! {
        div { class: "blocktext",
            button { r#type: "button", class: "aufklapper", onclick: move |_| offen.toggle(),
                if offen() { "▾ " } else { "▸ " }
                "{titel}"
            }
            if offen() {
                div { class: "vorlagen",
                    span { class: "rest", {t!("Vorlage:", "Template:")} }
                    for v in vorlagen.iter().copied() {
                        button { r#type: "button", class: "klein",
                            onclick: {
                                let (name, groessen) = (name.clone(), groessen.clone());
                                move |_| {
                                    angefasst.set(true);
                                    text.set(v.text(&name, &groessen));
                                }
                            },
                            "{v.name()}"
                        }
                    }
                }
                if veraltet() {
                    p { class: "rest", {t!("Das Bild ist älter als die Datei; das Element nach dem Speichern neu wählen.", "The picture is older than the file; pick the element again after saving.")} }
                }
                Eingabefeld { wert: text, art: Feldart::Mehrzeilig(7), class: "mono",
                    oneingabe: move |_| angefasst.set(true),
                    onkeydown: move |e: KeyboardEvent| {
                        let m = e.modifiers();
                        if e.key() == Key::Enter && (m.ctrl() || m.meta()) {
                            e.prevent_default();
                            u2();
                        }
                    },
                }
                div { class: "blocktext-fuss",
                    span { class: "rest",
                        if auswahl {
                            {t!("Je Zeile ein Name und die Werte der Spalten, wie in der Datei; Strg+Eingabe übernimmt.", "Per row a name and the column values, as in the file; Ctrl+Enter applies.")}
                        } else {
                            {t!("Wie in der Datei; Strg+Eingabe übernimmt.", "As in the file; Ctrl+Enter applies.")}
                        }
                    }
                    button { r#type: "button", class: "haupt", onclick: move |_| u3(), {t!("übernehmen", "apply")} }
                }
            }
        }
    }
}
