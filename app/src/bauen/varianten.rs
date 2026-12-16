//! Der Reiter „Varianten“ in der Mitte von Bauen (V2): alle Variantentabellen der gezeigten
//! Ebene untereinander, jede Zelle so, wie sie im Text steht.
//!
//! - Klick wählt eine Zelle, Doppelklick, Eingabe oder F2 bearbeitet sie im gemeinsamen
//!   Formelfeld (Vorschläge wie im Code, Übernehmen beim Verlassen). Pfeile wandern.
//! - Strg+V auf einer gewählten Zelle fügt einen Block aus der Zwischenablage ein
//!   (Tabulator-getrennt wie aus Excel); was über die letzte Zeile geht, wird neue Zeilen.
//! - Zeilen lassen sich am Namen ziehen (die Reihenfolge hat Bedeutung), Name und Einheit im
//!   Spaltenkopf per Doppelklick ändern.
//! - Große Tabellen zeichnen nur die sichtbaren Zeilen.

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    Befehl, DateiPfad, Ebenenwahl, Katalogaenderung, Ordnerstand, PunktName, Spaltenart,
    Variantenanfrage, Variantenliste, Variantenspalte, Variantentabelle,
};

use crate::aendern::{self, Ziel};
use crate::arbeit::{Abfrage, use_abfrage};
use crate::ebene::zeichnung::Geteilt;
use crate::feld::{Eingabefeld, Umbenennfeld};
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;

use super::formelfeld::{Formelfeld, Formelstelle};

/// Höhe einer Zeile in Bildpunkten (für das Zeichnen nur der sichtbaren Zeilen).
const ZEILENHOEHE: f64 = 30.0;
/// Ab so vielen Zeilen zeichnet eine Tabelle nur, was zu sehen ist.
const VIRTUELL_AB: usize = 200;
/// So viele Zeilen zeichnet eine große Tabelle auf einmal.
const FENSTER: usize = 60;

/// Schlüssel der Abfrage: Ordner, Datei, Stand, Ebene, Arbeitspunkt, nur kurz.
type Schluessel = (
    OrdnerZeiger,
    DateiPfad,
    Ordnerstand,
    Ebenenwahl,
    Option<PunktName>,
    bool,
);

fn hole((ordner, datei, _, ebene, punkt, kurz): Schluessel) -> Result<Variantenliste, String> {
    ordner
        .0
        .bestand()
        .variantentabellen(&Variantenanfrage {
            datei,
            ebene,
            punkt,
            kurz,
        })
        .map_err(|f| f.to_string())
}

/// Die Variantentabellen der gezeigten Ebene; `kurz`: nur Namen und Zahl der Zeilen.
#[must_use]
pub fn use_varianten(kurz: bool) -> Signal<Abfrage<Option<Result<Variantenliste, String>>>> {
    let fenster = use_context::<Fensterzustand>();
    use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let offen = projekt.offen()?;
            let ebene = fenster.ebene.read();
            Some((
                OrdnerZeiger(Arc::clone(&offen.projekt.ordner)),
                offen.datei.clone()?,
                (fenster.stand)(),
                ebene.ort.wahl(),
                ebene.punkt.clone(),
                kurz,
            ))
        },
        |k: Option<Schluessel>| k.map(hole),
    )
}

/// Element-Id der Karte einer Tabelle (zum Hinrollen).
fn karten_id(name: &str) -> String {
    let sauber: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    format!("wn-variante-{sauber}")
}

/// Zeigt den Reiter Varianten und rollt zur Tabelle `name`.
pub fn zeige_tabelle(fenster: Fensterzustand, name: &str) {
    let mut ziel = fenster.code.tabelle;
    ziel.set(Some(name.to_owned()));
    crate::code::wechsle(fenster, crate::code::Mittelansicht::Varianten);
}

/// Rollt zur Karte `name`, sobald sie da ist.
fn rolle_hin(name: &str) {
    let id = karten_id(name);
    let _ = document::eval(&format!(
        "setTimeout(() => {{ const e = document.getElementById({id:?}); if (e) e.scrollIntoView({{block: 'start', behavior: 'smooth'}}); }}, 30);"
    ));
}

/// Eine gewählte Zelle: Tabelle, Zeile, Spalte (Nummern).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Markiert {
    tabelle: String,
    zeile: usize,
    spalte: usize,
}

/// Was die Ansicht über die Tabellen hinweg weiß.
#[derive(Clone, Copy)]
struct Ansicht {
    markiert: Signal<Option<Markiert>>,
    bearbeitet: Signal<Option<Markiert>>,
    gezogen: Signal<Option<(String, String)>>,
}

/// Text, den das Einfügefeld einer Tabelle bekommen soll (Tabelle, Text): webkitgtk
/// fügt in ein Textfeld nicht selbst ein, also reicht das Skript den Text herüber.
#[derive(Clone, Copy)]
struct Feldeinfuegen(Signal<Option<(String, String)>>);

/// Lauscht auf das Einfügen aus der Zwischenablage, solange die Ansicht steht: Text mit
/// Tabulator oder Zeilenende in eine gewählte Zelle wird ein Block.
const EINFUEGEN_SKRIPT: &str = r"
const wurzel = () => document.querySelector('.varianten');
const fang = (e) => {
  const w = wurzel();
  if (!w || !w.contains(document.activeElement)) return;
  const t = (e.clipboardData || window.clipboardData).getData('text/plain');
  const art = document.activeElement ? document.activeElement.tagName : '';
  if (art === 'TEXTAREA') {
    const name = document.activeElement.dataset.tabelle;
    if (!name) return;
    e.preventDefault();
    dioxus.send('\u0001' + name + '\u0002' + t);
    return;
  }
  const feld = art === 'INPUT' || art === 'SELECT';
  if (feld && !/[\t\n]/.test(t.replace(/\r?\n$/, ''))) return;
  e.preventDefault();
  dioxus.send(t);
};
document.addEventListener('paste', fang, true);
await new Promise(() => {});
";

/// Ob die erste Spalte eines Blocks die Zeilennamen trägt: eine Spalte mehr als die
/// Tabelle und vorn nicht nur Zahlen.
fn mit_namen(block: &[Vec<String>], spalten: usize) -> bool {
    !block.is_empty()
        && block.iter().all(|r| r.len() == spalten + 1)
        && block
            .iter()
            .any(|r| r.first().is_some_and(|n| !ist_zahl(n)))
}

/// Zerlegt Text aus der Zwischenablage in Zeilen und Zellen (Tabulator, Zeilenende).
fn zerlege(text: &str) -> Vec<Vec<String>> {
    text.trim_end_matches(['\n', '\r'])
        .lines()
        .map(|z| z.split('\t').map(|c| c.trim().to_owned()).collect())
        .collect()
}

/// Was eine Variantentabelle ist, in einem Satz für Neulinge.
fn erklaerung() -> &'static str {
    t!(
        "Eine Zeile ist eine Variante. Eine Zelle ist eine Zahl, eine Formel oder die Zeile einer anderen Tabelle. Die Reihenfolge der Zeilen zählt: Ziehen am Namen ordnet um.",
        "A row is a variant. A cell is a number, a formula or a row of another table. The order of rows matters: drag a row by its name to reorder."
    )
}

/// Der Reiter Varianten.
#[component]
pub fn Variantenansicht() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let abfrage = use_varianten(false);
    let ansicht = Ansicht {
        markiert: use_signal(|| None),
        bearbeitet: use_signal(|| None),
        gezogen: use_signal(|| None),
    };
    let mut ziel_rollen = fenster.code.tabelle;
    // Der Reiter folgt der Auswahl: Ist genau eine Tabelle gewählt (in der Ebene, im
    // Code, nach „Zu Parametersatz machen“), rollt er zu ihr.
    use_effect(move || {
        let gewaehlt = match fenster.auswahl.read().elemente() {
            [crate::auswahl::Gewaehlt::Auswahl(n)] => Some(n.to_string()),
            _ => None,
        };
        if let Some(n) = gewaehlt {
            ziel_rollen.set(Some(n));
        }
    });
    // Daten für das Einfügen: die zuletzt gelesenen Tabellen.
    let mut zuletzt = use_signal(|| None::<Geteilt<Variantenliste>>);
    // Erst rollen, wenn die Tabelle da ist (eine neue kommt mit dem nächsten Lesen).
    use_effect(move || {
        let Some(name) = ziel_rollen.read().clone() else {
            return;
        };
        let da = zuletzt
            .read()
            .as_ref()
            .is_some_and(|l| l.0.tabellen.iter().any(|t| t.name == name));
        if da {
            rolle_hin(&name);
            ziel_rollen.set(None);
        }
    });
    let mut feldtext = use_context_provider(|| Feldeinfuegen(Signal::new(None))).0;
    use_hook(move || {
        spawn(async move {
            let mut e = document::eval(EINFUEGEN_SKRIPT);
            while let Ok(text) = e.recv::<String>().await {
                if let Some(rest) = text.strip_prefix('\u{1}') {
                    if let Some((name, inhalt)) = rest.split_once('\u{2}') {
                        feldtext.set(Some((name.to_owned(), inhalt.to_owned())));
                    }
                    continue;
                }
                let Some(m) = ansicht.markiert.peek().clone() else {
                    continue;
                };
                let Some(liste) = zuletzt.peek().clone() else {
                    continue;
                };
                einfuegen(&fenster, &liste.0, &m, &text);
            }
        });
    });
    let antwort = abfrage.read();
    let liste = match &*antwort {
        Abfrage::Laeuft | Abfrage::Da(None) => {
            return rsx! { div { class: "varianten", p { class: "leise", {t!("Lese die Tabellen …", "Reading the tables …")} } } };
        }
        Abfrage::Ausgefallen => {
            return rsx! { div { class: "varianten", p { class: "meldung fehler", {t!("Die Tabellen ließen sich nicht lesen.", "The tables could not be read.")} } } };
        }
        Abfrage::Da(Some(Err(f))) => {
            return rsx! { div { class: "varianten", p { class: "meldung fehler", "{f}" } } };
        }
        Abfrage::Da(Some(Ok(l))) => Geteilt(Arc::new(l.clone())),
    };
    drop(antwort);
    if zuletzt.peek().as_ref() != Some(&liste) {
        zuletzt.set(Some(liste.clone()));
    }

    let ziel = Ziel {
        datei: liste.0.datei.clone(),
        ebene: fenster.ebene.peek().ort.wahl(),
    };
    let bearbeitbar = liste.0.bearbeitbar && !fenster.code.sperrt();
    rsx! {
        div { class: if ansicht.gezogen.read().is_some() { "varianten ziehen" } else { "varianten" }, tabindex: "-1",
            onkeydown: move |e: KeyboardEvent| tasten(&e, ansicht, &liste),
            onpointerup: move |_| {
                let mut g = ansicht.gezogen;
                if g.peek().is_some() {
                    g.set(None);
                }
            },
            // Rückfragen vor dem Entfernen (Zeile, Spalte) stehen sonst nur im Bild der Ebene.
            div { class: "varianten-rueckfrage", crate::ebene::leiste::Vorschaukarte {} }
            div { class: "varianten-kopf",
                if liste.0.tabellen.is_empty() {
                    p { class: "leise", {erklaerung()} }
                } else {
                    span { class: "varianten-hilfe", title: "{erklaerung()}", "?" }
                }
                if liste.0.bearbeitbar {
                    NeueTabelle { ziel: ziel.clone() }
                } else {
                    p { class: "meldung warnung", {t!("Diese Ebene steht in einer genutzten Datei; bearbeiten lässt sie sich dort.", "This level is in a used file; edit it there.")} }
                }
            }
            if liste.0.tabellen.is_empty() {
                p { class: "leise", {t!("Diese Ebene hat noch keine Variantentabelle.", "This level has no variant table yet.")} }
            }
            for (i, t) in liste.0.tabellen.iter().enumerate() {
                Tabellenkarte {
                    key: "{t.name}",
                    liste: liste.clone(),
                    nummer: i,
                    ziel: ziel.clone(),
                    bearbeitbar,
                    ansicht_markiert: ansicht.markiert,
                    ansicht_bearbeitet: ansicht.bearbeitet,
                    ansicht_gezogen: ansicht.gezogen,
                }
            }
        }
    }
}

/// Pfeile, Eingabe, F2 und Esc auf der gewählten Zelle.
fn tasten(e: &KeyboardEvent, mut ansicht: Ansicht, liste: &Geteilt<Variantenliste>) {
    if ansicht.bearbeitet.peek().is_some() {
        return;
    }
    let Some(mut m) = ansicht.markiert.peek().clone() else {
        return;
    };
    let Some(t) = liste.0.tabellen.iter().find(|t| t.name == m.tabelle) else {
        return;
    };
    let (zeilen, spalten) = (t.zeilen.len(), t.spalten.len());
    match e.key() {
        Key::ArrowDown if m.zeile + 1 < zeilen => m.zeile += 1,
        Key::ArrowUp if m.zeile > 0 => m.zeile -= 1,
        Key::ArrowRight if m.spalte + 1 < spalten => m.spalte += 1,
        Key::ArrowLeft if m.spalte > 0 => m.spalte -= 1,
        Key::Enter | Key::F2 => {
            e.prevent_default();
            ansicht.bearbeitet.set(Some(m));
            return;
        }
        Key::Escape => {
            ansicht.markiert.set(None);
            return;
        }
        _ => return,
    }
    e.prevent_default();
    ansicht.markiert.set(Some(m));
}

/// Schickt den Block `text` ab der gewählten Zelle.
fn einfuegen(fenster: &Fensterzustand, liste: &Variantenliste, m: &Markiert, text: &str) {
    let Some(t) = liste.tabellen.iter().find(|t| t.name == m.tabelle) else {
        return;
    };
    let zellen = zerlege(text);
    if zellen.is_empty() || !liste.bearbeitbar {
        return;
    }
    let ziel = Ziel {
        datei: liste.datei.clone(),
        ebene: fenster.ebene.peek().ort.wahl(),
    };
    let n = zellen.len();
    let namen = mit_namen(&zellen, t.spalten.len());
    aendern::fuehre(
        *fenster,
        ziel,
        Befehl::Katalog(Katalogaenderung::Einfuegen {
            katalog: t.name.clone(),
            zeile: t.zeilen.get(m.zeile).map(|z| geschrieben(&z.name)),
            spalte: if namen { 0 } else { m.spalte },
            zellen,
            namen,
        }),
        t!(
            format!("{n} Zeilen eingefügt (Strg+Z holt es zurück)"),
            format!("{n} rows pasted (Ctrl+Z brings it back)")
        ),
    );
}

/// „braucht“ kurz: Größen in einem Teil oder einer Skizze (`Rechteck.area`) zählen als
/// das Teil selbst, jedes einmal.
fn braucht_kurz(namen: &[String]) -> String {
    let mut kurz: Vec<&str> = Vec::new();
    for n in namen {
        let k = n.split_once('.').map_or(n.as_str(), |(t, _)| t);
        if !kurz.contains(&k) {
            kurz.push(k);
        }
    }
    kurz.join(", ")
}

/// Ein Zeilenname, wie der Text ihn braucht (mit Anführungszeichen, wenn nötig).
fn geschrieben(name: &str) -> String {
    let einfach = name
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    if einfach {
        name.to_owned()
    } else {
        format!("\"{name}\"")
    }
}

/// Ob der Text einer Zelle eine Zahl ist (mit oder ohne eigene Einheit).
fn ist_zahl(text: &str) -> bool {
    let zahl = text.split('[').next().unwrap_or_default().trim();
    protokoll::dezimalpunkt(zahl).parse::<f64>().is_ok()
}

/// Schickt eine Änderung an einer Tabelle.
fn aendere(fenster: &Fensterzustand, ziel: &Ziel, a: Katalogaenderung, text: &str) {
    aendern::fuehre(*fenster, ziel.clone(), Befehl::Katalog(a), text);
}

/// „+ Variantentabelle“: Name, dann eine leere Tabelle mit einer Zeile.
#[component]
fn NeueTabelle(ziel: Ziel) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut offen = use_signal(|| false);
    let name = use_signal(String::new);
    let anlegen = use_callback(move |()| {
        let n = name.peek().trim().to_owned();
        offen.set(false);
        aendern::fuehre(
            fenster,
            ziel.clone(),
            Befehl::Katalog(Katalogaenderung::Neu {
                name: n,
                spalten: Vec::new(),
            }),
            t!(
                "Variantentabelle angelegt (Strg+Z holt es zurück)",
                "Variant table created (Ctrl+Z brings it back)"
            ),
        );
    });
    if !offen() {
        return rsx! {
            button { r#type: "button", class: "haupt",
                title: t!("Eine leere Tabelle mit zwei Zeilen („Neu“, „Neu2“) anlegen; Spalten kommen mit „+ Spalte“.", "Create an empty table with two rows (“New”, “New2”); columns come with “+ Column”."),
                onclick: move |_| offen.set(true),
                {t!("+ Variantentabelle", "+ Variant table")}
            }
        };
    }
    rsx! {
        div { class: "katalog-neu",
            Eingabefeld { wert: name, platzhalter: t!("Name, etwa Werkstoff", "Name, e.g. Material"), fokus: true,
                onkeydown: move |e: KeyboardEvent| match e.key() {
                    Key::Enter => anlegen(()),
                    Key::Escape => offen.set(false),
                    _ => {}
                },
            }
            button { r#type: "button", class: "haupt", onclick: move |_| anlegen(()), {t!("anlegen", "create")} }
            button { r#type: "button", onclick: move |_| offen.set(false), {t!("abbrechen", "cancel")} }
        }
    }
}

/// Eine Tabelle mit Kopf, Zeilen und Fuß.
#[component]
fn Tabellenkarte(
    liste: Geteilt<Variantenliste>,
    nummer: usize,
    ziel: Ziel,
    bearbeitbar: bool,
    ansicht_markiert: Signal<Option<Markiert>>,
    ansicht_bearbeitet: Signal<Option<Markiert>>,
    ansicht_gezogen: Signal<Option<(String, String)>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let ansicht = Ansicht {
        markiert: ansicht_markiert,
        bearbeitet: ansicht_bearbeitet,
        gezogen: ansicht_gezogen,
    };
    let mut umbenennen = use_signal(|| false);
    let einfuegen_offen = use_signal(|| false);
    let mut oben = use_signal(|| 0usize);
    let Some(t) = liste.0.tabellen.get(nummer) else {
        return rsx! {};
    };
    let name = t.name.clone();
    let n = t.zeilen.len();
    let mit_braucht = t.zeilen.iter().any(|z| !z.braucht.is_empty());
    // Große Tabellen: nur das Fenster um die Rollstelle.
    let virtuell = n > VIRTUELL_AB;
    let (von, bis) = if virtuell {
        let v = oben().min(n.saturating_sub(1));
        (v, (v + FENSTER).min(n))
    } else {
        (0, n)
    };
    #[expect(clippy::cast_precision_loss, reason = "Zeilenzahlen sind klein genug")]
    let (luecke_oben, luecke_unten) = (von as f64 * ZEILENHOEHE, (n - bis) as f64 * ZEILENHOEHE);
    let satz = match (n, t.spalten.len()) {
        (n, 0) => t!(
            format!("{n} Zeilen, ohne Spalten (eine Wahl ohne Werte)"),
            format!("{n} rows, no columns (a pick without values)")
        ),
        (1, _) => t!("1 Zeile".to_owned(), "1 row".to_owned()),
        (n, _) => t!(format!("{n} Zeilen"), format!("{n} rows")),
    };
    let rahmen_stil = if virtuell {
        "max-height: 70vh; overflow-y: auto;".to_owned()
    } else {
        String::new()
    };
    let kopfzeile = t.zeile;
    rsx! {
        section { class: "variante", id: karten_id(&name),
            div { class: "variante-kopf",
                span { class: "variante-zeichen", "▦" }
                if umbenennen() {
                    Umbenennfeld { text: name.clone(), class: "variante-umbenennen",
                        onfertig: {
                            let (alt, ziel) = (name.clone(), ziel.clone());
                            move |neu: String| {
                                umbenennen.set(false);
                                let neu = neu.trim().to_owned();
                                if !neu.is_empty() && neu != alt {
                                    aendern::fuehre(fenster, ziel.clone(), Befehl::Umbenennen { element: format!("auswahl:{alt}"), neu }, t!("Tabelle umbenannt, überall (Strg+Z holt es zurück)", "Table renamed everywhere (Ctrl+Z brings it back)"));
                                }
                            }
                        },
                        onabbruch: move |()| umbenennen.set(false),
                    }
                } else {
                    h3 {
                        title: if bearbeitbar { t!("Doppelklick benennt um", "Double-click renames") } else { "" },
                        ondoubleclick: move |_| { if bearbeitbar { umbenennen.set(true); } },
                        "{name}"
                    }
                }
                span { class: "leise", " · {satz}" }
                if let Some(z) = &t.am_punkt {
                    span { class: "variante-punkt", title: t!("Diese Zeile wählt der Arbeitspunkt", "The working point picks this row"),
                        {t!(format!("Arbeitspunkt: {z}"), format!("Working point: {z}"))}
                    }
                }
                if let Some(v) = &t.bestimmt_von {
                    span { class: "leise", {t!(format!(" · bestimmt von {v}"), format!(" · set by {v}"))} }
                }
                span { class: "dehnen" }
                button { r#type: "button", class: "leise", title: t!("Die Tabelle im Code zeigen", "Show the table in the code"),
                    onclick: move |_| crate::code::springe(fenster, kopfzeile),
                    {t!("im Code", "in code")}
                }
            }
            for m in t.meldungen.iter() {
                p { class: "meldung fehler", "{m}" }
            }
            if !t.lesbar {
                p { class: "meldung warnung",
                    {t!("Der Text dieser Tabelle lässt sich nicht als Tabelle lesen (jede Zeile braucht eine Zelle je Spalte). Bitte im Code richten.", "This table's text cannot be read as a table (each row needs one cell per column). Please fix it in the code.")}
                }
            } else {
                div { class: "punkte-rahmen variante-rahmen", style: "{rahmen_stil}",
                    onscroll: move |e: ScrollEvent| {
                        if virtuell {
                            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "Rollstelle in Zeilen, klein und nicht negativ")]
                            let z = (e.data().scroll_top() / ZEILENHOEHE).max(0.0) as usize;
                            let neu = z.saturating_sub(FENSTER / 4);
                            if neu.abs_diff(*oben.peek()) >= FENSTER / 4 {
                                oben.set(neu);
                            }
                        }
                    },
                    table { class: "punkte-tabelle variante-tabelle",
                        thead {
                            tr {
                                th { class: "punkte-ecke", {t!("Zeile", "Row")} }
                                for (j, s) in t.spalten.iter().enumerate() {
                                    Spaltenkopf { key: "{s.name}", liste: liste.clone(), nummer, spalte: j, ziel: ziel.clone(), bearbeitbar }
                                }
                                if mit_braucht {
                                    th { title: t!("Diese Größen muss eine Frage nur kennen, wenn die Zeile gewählt ist", "A question only needs these quantities when the row is picked"),
                                        {t!("braucht", "needs")}
                                    }
                                }
                                th {}
                            }
                        }
                        tbody {
                            if luecke_oben > 0.0 {
                                tr { class: "luecke", style: "height: {luecke_oben}px;" }
                            }
                            for i in von..bis {
                                Tabellenzeile {
                                    key: "{i}|{t.zeilen.get(i).map(|z| z.name.as_str()).unwrap_or_default()}",
                                    liste: liste.clone(), nummer, zeile: i, ziel: ziel.clone(), bearbeitbar, mit_braucht,
                                    ansicht_markiert: ansicht.markiert,
                                    ansicht_bearbeitet: ansicht.bearbeitet,
                                    ansicht_gezogen: ansicht.gezogen,
                                }
                            }
                            if luecke_unten > 0.0 {
                                tr { class: "luecke", style: "height: {luecke_unten}px;" }
                            }
                        }
                    }
                }
                if bearbeitbar {
                    Tabellenfuss { liste: liste.clone(), nummer, ziel: ziel.clone(), einfuegen_offen }
                }
                if einfuegen_offen() {
                    Einfuegefeld { liste: liste.clone(), nummer, ziel: ziel.clone(), offen: einfuegen_offen }
                }
            }
        }
    }
}

/// Kopf einer Spalte: Beschreibung, Name, Einheit; Doppelklick auf die Einheit wählt eine
/// andere, auf den Namen benennt die Größe um.
#[component]
fn Spaltenkopf(
    liste: Geteilt<Variantenliste>,
    nummer: usize,
    spalte: usize,
    ziel: Ziel,
    bearbeitbar: bool,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut einheit_aendern = use_signal(|| false);
    let mut name_aendern = use_signal(|| false);
    let Some(t) = liste.0.tabellen.get(nummer) else {
        return rsx! {};
    };
    let Some(s) = t.spalten.get(spalte).cloned() else {
        return rsx! {};
    };
    let tabelle = t.name.clone();
    let zahleneinheit = s.zahleneinheit().to_owned();
    let ist_skizze = matches!(s.art, Spaltenart::Skizze(_));
    // Eine Tabelle oder ein Skizzenplatz als Spalte: kein Zahlenwert mit Einheit.
    let ist_tabelle = matches!(s.art, Spaltenart::Tabelle(_) | Spaltenart::Skizze(_));
    let unbekannt = matches!(s.art, Spaltenart::Unbekannt);
    let anzahl = t.spalten.len();
    rsx! {
        th { class: if unbekannt { "variante-spalte unbekannt" } else { "variante-spalte" },
            title: if unbekannt { t!("Weder Größe noch Tabelle dieser Ebene", "Neither a quantity nor a table of this level") } else if ist_skizze { t!("Skizzenplatz: Jede Zeile wählt eine Skizze dieser Ebene", "Sketch slot: each row picks a sketch of this level") } else if ist_tabelle { "" } else { t!("Klick zeigt Beschreibung, Bereich und Einheit der Größe in den Eigenschaften, zum Ändern", "Click shows description, range and unit of the quantity in the properties, to edit them") },
            onclick: {
                let name = s.name.clone();
                move |_| {
                    if !ist_tabelle && !unbekannt {
                        let mut sel = fenster.auswahl;
                        sel.set(crate::auswahl::Auswahl::nur(crate::auswahl::Gewaehlt::Groesse(protokoll::GroesseName::neu(&name))));
                    }
                }
            },
            div { class: "spalte-beschreibung",
                if s.beschreibung.is_empty() { "\u{a0}" } else { "{s.beschreibung}" }
            }
            div { class: "spalte-name",
            if ist_skizze { "⬠ " } else if ist_tabelle { "▦ " }
            if name_aendern() {
                Umbenennfeld { text: s.name.clone(), class: "variante-umbenennen",
                    onfertig: {
                        let (alt, ziel) = (s.name.clone(), ziel.clone());
                        move |neu: String| {
                            name_aendern.set(false);
                            let neu = neu.trim().to_owned();
                            if !neu.is_empty() && neu != alt {
                                let art = if ist_tabelle { "auswahl" } else { "groesse" };
                                aendern::fuehre(fenster, ziel.clone(), Befehl::Umbenennen { element: format!("{art}:{alt}"), neu }, t!("Umbenannt, überall (Strg+Z holt es zurück)", "Renamed everywhere (Ctrl+Z brings it back)"));
                            }
                        }
                    },
                    onabbruch: move |()| name_aendern.set(false),
                }
            } else {
                code {
                    title: if bearbeitbar { t!("Doppelklick benennt die Größe um, überall", "Double-click renames the quantity everywhere") } else { "" },
                    ondoubleclick: move |_| { if bearbeitbar && !ist_skizze { name_aendern.set(true); } },
                    "{s.name}"
                }
            }
            if !ist_tabelle {
                if einheit_aendern() {
                    Umbenennfeld { text: zahleneinheit.clone(), class: "variante-einheit-feld",
                        onfertig: {
                            let (tabelle, sp, ziel, alt) = (tabelle.clone(), s.name.clone(), ziel.clone(), zahleneinheit.clone());
                            move |neu: String| {
                                einheit_aendern.set(false);
                                let neu = neu.trim().to_owned();
                                if neu != alt {
                                    aendere(&fenster, &ziel, Katalogaenderung::Spalteneinheit { katalog: tabelle.clone(), spalte: sp.clone(), einheit: neu }, t!("Einheit der Spalte gesetzt, Zahlen umgerechnet (Strg+Z holt es zurück)", "Column unit set, numbers converted (Ctrl+Z brings it back)"));
                                }
                            }
                        },
                        onabbruch: move |()| einheit_aendern.set(false),
                    }
                } else {
                    span { class: if s.kopfeinheit.is_some() { "variante-einheit eigen" } else { "variante-einheit" },
                        title: if bearbeitbar {
                            t!("Einheit der Zahlen in dieser Spalte; Doppelklick wählt eine andere (die Werte bleiben, die Zahlen werden umgerechnet)", "Unit of the numbers in this column; double-click picks another (values stay, numbers are converted)")
                        } else { "" },
                        ondoubleclick: move |_| { if bearbeitbar { einheit_aendern.set(true); } },
                        if !zahleneinheit.is_empty() { " [{zahleneinheit}]" } else if s.bekannt { " [1]" } else { " [?]" }
                    }
                }
            }
            if bearbeitbar && !ist_tabelle && !unbekannt {
                button { r#type: "button", class: "leise",
                    title: t!("Spalte herauslösen: die Größe wird wieder frei, jeder Punkt bekommt den Wert seiner Zeile", "Detach column: the quantity becomes free again, each point gets the value of its row"),
                    onclick: {
                        let (tabelle, g, ziel) = (tabelle.clone(), s.name.clone(), ziel.clone());
                        move |e: MouseEvent| {
                            e.stop_propagation();
                            aendern::pruefe(fenster, ziel.clone(), Befehl::Katalog(Katalogaenderung::SpalteHerausloesen { katalog: tabelle.clone(), groesse: g.clone() }), t!("Spalte herausgelöst (Strg+Z holt sie zurück)", "Column detached (Ctrl+Z brings it back)"));
                        }
                    },
                    "⇱"
                }
            }
            if bearbeitbar {
                button { r#type: "button", class: "leise entfernen",
                    title: if anzahl == 1 { t!(format!("Spalte {} entfernen; die Tabelle bleibt als Wahl ohne Werte", s.name), format!("Remove column {}; the table stays as a pick without values", s.name)) } else { t!(format!("Spalte {} entfernen (die Größe bleibt)", s.name), format!("Remove column {} (the quantity stays)", s.name)) },
                    onclick: {
                        let (tabelle, g, ziel) = (tabelle.clone(), s.name.clone(), ziel.clone());
                        move |_| aendern::pruefe(fenster, ziel.clone(), Befehl::Katalog(Katalogaenderung::SpalteEntfernen { katalog: tabelle.clone(), groesse: g.clone() }), t!("Spalte entfernt (Strg+Z holt sie zurück)", "Column removed (Ctrl+Z brings it back)"))
                    },
                    "×"
                }
            }
            }
        }
    }
}

/// Eine Zeile: Name (ziehen ordnet um, Doppelklick benennt um), Zellen, „braucht“, Knöpfe.
#[component]
fn Tabellenzeile(
    liste: Geteilt<Variantenliste>,
    nummer: usize,
    zeile: usize,
    ziel: Ziel,
    bearbeitbar: bool,
    mit_braucht: bool,
    ansicht_markiert: Signal<Option<Markiert>>,
    ansicht_bearbeitet: Signal<Option<Markiert>>,
    ansicht_gezogen: Signal<Option<(String, String)>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut gezogen = ansicht_gezogen;
    let mut umbenennen = use_signal(|| false);
    let mut drueber = use_signal(|| false);
    let Some(t) = liste.0.tabellen.get(nummer) else {
        return rsx! {};
    };
    let Some(z) = t.zeilen.get(zeile) else {
        return rsx! {};
    };
    let name = z.name.clone();
    let am_punkt = t.am_punkt.as_deref() == Some(name.as_str());
    let vorige = zeile
        .checked_sub(1)
        .and_then(|i| t.zeilen.get(i))
        .map(|v| v.name.clone());
    let klasse = match (am_punkt, drueber()) {
        (_, true) => "variante-zeile drueber",
        (true, false) => "variante-zeile am-punkt",
        (false, false) => "variante-zeile",
    };
    let namenzeile = z.stelle.zeile;
    rsx! {
        tr { class: klasse,
            onpointerenter: {
                let tabelle = t.name.clone();
                move |_| {
                    if gezogen.peek().as_ref().is_some_and(|(k, _)| *k == tabelle) {
                        drueber.set(true);
                    }
                }
            },
            onpointerleave: move |_| drueber.set(false),
            onpointerup: {
                let (tabelle, name, ziel) = (t.name.clone(), name.clone(), ziel.clone());
                move |_| {
                    drueber.set(false);
                    let Some((k, z)) = gezogen.peek().clone() else { return };
                    gezogen.set(None);
                    if k != tabelle || z == name {
                        return;
                    }
                    // Vor die Zeile, auf der losgelassen wurde: hinter ihre Vorgängerin;
                    // war die gezogene selbst die Vorgängerin, dahinter.
                    let nach = if vorige.as_deref() == Some(z.as_str()) {
                        Some(geschrieben(&name))
                    } else {
                        vorige.as_deref().map(geschrieben)
                    };
                    aendere(&fenster, &ziel, Katalogaenderung::ZeileVerschieben { katalog: tabelle.clone(), zeile: geschrieben(&z), nach }, t!("Zeile verschoben (Strg+Z holt es zurück)", "Row moved (Ctrl+Z brings it back)"));
                }
            },
            th { class: "katalog-name",
                title: if bearbeitbar { t!("Ziehen ordnet um; Doppelklick benennt um; Strg+Doppelklick zeigt den Code", "Drag to reorder; double-click renames; Ctrl+double-click shows the code") } else { t!("Doppelklick zeigt den Code", "Double-click shows the code") },
                ondoubleclick: move |e: MouseEvent| {
                    let m = e.modifiers();
                    if bearbeitbar && !(m.ctrl() || m.meta()) {
                        umbenennen.set(true);
                    } else {
                        crate::code::springe(fenster, namenzeile);
                    }
                },
                onpointerdown: {
                    let (tabelle, name) = (t.name.clone(), name.clone());
                    move |e: PointerEvent| {
                        if bearbeitbar && e.trigger_button() == Some(dioxus::html::input_data::MouseButton::Primary) {
                            e.prevent_default();
                            gezogen.set(Some((tabelle.clone(), name.clone())));
                        }
                    }
                },
                if umbenennen() {
                    Umbenennfeld { text: name.clone(), class: "punkte-umbenennen",
                        onfertig: {
                            let (tabelle, alt, ziel) = (t.name.clone(), name.clone(), ziel.clone());
                            move |neu: String| {
                                umbenennen.set(false);
                                let neu = neu.trim().to_owned();
                                if !neu.is_empty() && neu != alt {
                                    aendere(&fenster, &ziel, Katalogaenderung::ZeileUmbenennen { katalog: tabelle.clone(), zeile: geschrieben(&alt), neu }, t!("Zeile umbenannt, überall, wo sie genannt ist (Strg+Z holt es zurück)", "Row renamed, everywhere it is named (Ctrl+Z brings it back)"));
                                }
                            }
                        },
                        onabbruch: move |()| umbenennen.set(false),
                    }
                } else {
                    span { class: "griff", "⠿" }
                    code { "{name}" }
                }
            }
            for (j, s) in t.spalten.iter().enumerate() {
                Zelle {
                    key: "{j}",
                    liste: liste.clone(), nummer, zeile, spalte: j, ziel: ziel.clone(), bearbeitbar,
                    art: s.clone(),
                    ansicht_markiert, ansicht_bearbeitet,
                }
            }
            if mit_braucht {
                td { class: "leise variante-braucht", title: "{z.braucht.join(\", \")}", {braucht_kurz(&z.braucht)} }
            }
            td { class: "katalog-knoepfe",
                if bearbeitbar {
                    button { r#type: "button", class: "leise", title: t!("Zeile umbenennen", "Rename row"),
                        onclick: move |_| umbenennen.set(true),
                        "✎"
                    }
                    button { r#type: "button", class: "leise", title: t!("Neue Zeile darunter, eine Kopie dieser", "New row below, a copy of this one"),
                        onclick: {
                            let (tabelle, z, ziel) = (t.name.clone(), name.clone(), ziel.clone());
                            move |_| aendere(&fenster, &ziel, Katalogaenderung::ZeileAnlegen { katalog: tabelle.clone(), name: String::new(), werte: Vec::new(), nach: Some(geschrieben(&z)) }, t!("Zeile angelegt (Strg+Z holt es zurück)", "Row created (Ctrl+Z brings it back)"))
                        },
                        "+"
                    }
                    button { r#type: "button", class: "leise entfernen", title: t!("Zeile entfernen; vorher steht da, wer sie wählt", "Remove row; first it says who picks it"),
                        onclick: {
                            let (tabelle, z, ziel) = (t.name.clone(), name.clone(), ziel.clone());
                            move |_| aendern::pruefe(fenster, ziel.clone(), Befehl::Katalog(Katalogaenderung::ZeileEntfernen { katalog: tabelle.clone(), zeile: geschrieben(&z) }), t!("Zeile entfernt (Strg+Z holt sie zurück)", "Row removed (Ctrl+Z brings it back)"))
                        },
                        "×"
                    }
                }
            }
        }
    }
}

/// Eine Zelle: Text wie getippt; gewählt mit Rahmen, bearbeitet im Formelfeld; unter einer
/// Tabellenspalte ein Auswahlfeld der Zeilen.
#[component]
fn Zelle(
    liste: Geteilt<Variantenliste>,
    nummer: usize,
    zeile: usize,
    spalte: usize,
    ziel: Ziel,
    bearbeitbar: bool,
    art: Variantenspalte,
    ansicht_markiert: Signal<Option<Markiert>>,
    ansicht_bearbeitet: Signal<Option<Markiert>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut markiert = ansicht_markiert;
    let mut bearbeitet = ansicht_bearbeitet;
    let Some(t) = liste.0.tabellen.get(nummer) else {
        return rsx! {};
    };
    let Some(z) = t.zeilen.get(zeile) else {
        return rsx! {};
    };
    let Some(c) = z.zellen.get(spalte) else {
        return rsx! { td {} };
    };
    let hier = Markiert {
        tabelle: t.name.clone(),
        zeile,
        spalte,
    };
    let ist_markiert = markiert.read().as_ref() == Some(&hier);
    let ist_bearbeitet = bearbeitet.read().as_ref() == Some(&hier) && bearbeitbar;
    let text = c.text.clone();
    let fehler = !c.meldungen.is_empty();
    let titel = if fehler {
        c.meldungen.join("\n")
    } else {
        String::new()
    };
    let (tabelle, zeilenname, spaltenname) =
        (t.name.clone(), geschrieben(&z.name), art.name.clone());
    if let Spaltenart::Tabelle(zeilen) | Spaltenart::Skizze(zeilen) = &art.art {
        let ist_skizzenplatz = matches!(art.art, Spaltenart::Skizze(_));
        // Bei einem Skizzenplatz: der Umriss der gewählten Skizze als Vorschau.
        let vorschau = matches!(art.art, Spaltenart::Skizze(_))
            .then(|| {
                let gewaehlt = c.text.trim().trim_matches('"');
                liste.0.skizzenbilder.iter().find(|w| w.name == gewaehlt)
            })
            .flatten()
            .map(|w| umriss_pfad(&w.umriss));
        return rsx! {
            td { class: if fehler { "variante-zelle wahl fehler" } else { "variante-zelle wahl" }, title: "{titel}",
                if let Some(d) = vorschau {
                    svg { class: "skizzenvorschau", view_box: "-1.1 -1.1 2.2 2.2", width: "26", height: "26",
                        path { d, fill: "none", stroke: "currentColor", stroke_width: "0.08", stroke_linejoin: "round" }
                    }
                }
                select { disabled: !bearbeitbar,
                    onchange: move |e: FormEvent| {
                        let neu = e.value();
                        if neu == NEUE_SKIZZE || neu == KOPIE_SKIZZE {
                            skizze_fuer_zelle(&fenster, &ziel, &tabelle, &zeilenname, &spaltenname, &text, neu == KOPIE_SKIZZE);
                            return;
                        }
                        if neu != text {
                            aendere(&fenster, &ziel, Katalogaenderung::Zelle { katalog: tabelle.clone(), zeile: zeilenname.clone(), spalte: spaltenname.clone(), wert: geschrieben(&neu) }, t!("Zeile gewählt (Strg+Z holt es zurück)", "Row picked (Ctrl+Z brings it back)"));
                        }
                    },
                    for r in zeilen.iter() {
                        option { key: "{r}", value: "{r}", selected: *r == c.text.trim_matches('"'), "{r}" }
                    }
                    if ist_skizzenplatz && bearbeitbar {
                        option { value: "{NEUE_SKIZZE}", {t!("＋ neue Skizze", "+ new sketch")} }
                        option { value: "{KOPIE_SKIZZE}", {t!("⧉ Kopie der gewählten", "⧉ copy of the picked one")} }
                    }
                }
            }
        };
    }
    // Streuende Zelle (`7850±3%`): Nennwert wie eine Zahl, die Abweichung klein dahinter; in
    // einer Spalte mit Streuung reservieren alle Zahlen den Platz, die Nennwerte stehen gerade.
    let abweichung = crate::format::streuung_suffix(&text);
    let spalte_streut = t.zeilen.iter().any(|r| {
        r.zellen
            .get(spalte)
            .is_some_and(|c| crate::format::streuung_suffix(&c.text).is_some())
    });
    let nenn_text = text
        .split(['±', '+'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let zahl = ist_zahl(&text) || (abweichung.is_some() && ist_zahl(&nenn_text));
    // Zahlen folgen der Sprache (deutsch 2,1); beim Tippen gilt beides.
    let text = if zahl {
        crate::sprache::dezimal(&text)
    } else {
        text
    };
    let mut klasse = String::from("variante-zelle");
    klasse.push_str(if zahl { " zahl" } else { " formel" });
    if ist_markiert {
        klasse.push_str(" markiert");
    }
    if fehler {
        klasse.push_str(" fehler");
    }
    if ist_bearbeitet {
        return rsx! {
            td { class: "{klasse} bearbeitet",
                Zellenfeld { text, ziel, tabelle, zeile: zeilenname, spalte: spaltenname, ansicht_bearbeitet: bearbeitet }
            }
        };
    }
    rsx! {
        td { class: "{klasse}", title: "{titel}",
            onclick: {
                let hier = hier.clone();
                move |_| markiert.set(Some(hier.clone()))
            },
            ondoubleclick: move |_| {
                markiert.set(Some(hier.clone()));
                if bearbeitbar {
                    bearbeitet.set(Some(hier.clone()));
                }
            },
            if spalte_streut && zahl {
                span { class: "nennwert", {crate::sprache::dezimal(&nenn_text)} }
                span { class: "abweichung", {abweichung.clone().unwrap_or_default()} }
            } else {
                "{text}"
            }
            if fehler { span { class: "zelle-fehler", " ⚠" } }
        }
    }
}

/// Das Formelfeld einer Zelle, solange sie bearbeitet wird.
#[component]
fn Zellenfeld(
    text: String,
    ziel: Ziel,
    tabelle: String,
    zeile: String,
    spalte: String,
    ansicht_bearbeitet: Signal<Option<Markiert>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut bearbeitet = ansicht_bearbeitet;
    let wert = use_signal(|| text.clone());
    let stelle = Formelstelle {
        datei: ziel.datei.clone(),
        ebene: ziel.ebene.clone(),
        block: Some(String::new()),
    };
    rsx! {
        Formelfeld { wert, stelle, fokus: true, beim_verlassen: true, alles_markieren: true,
            abbruch: move |()| bearbeitet.set(None),
            verlassen_hinweis: move |()| bearbeitet.set(None),
            los: move |()| {
                let neu = wert.peek().trim().to_owned();
                bearbeitet.set(None);
                if neu.is_empty() || neu == text {
                    return;
                }
                aendere(&fenster, &ziel, Katalogaenderung::Zelle { katalog: tabelle.clone(), zeile: zeile.clone(), spalte: spalte.clone(), wert: neu }, t!("Zelle gesetzt (Strg+Z holt es zurück)", "Cell set (Ctrl+Z brings it back)"));
            },
        }
    }
}

/// Die Tabellen, die `t` als Spalte bekommen kann, mit ihrer ersten Zeile: nicht `t`
/// selbst, keine, die schon Spalte ist, keine, die `t` als Spalte hat, keine ohne Zeilen.
fn andere_tabellen(liste: &Variantenliste, t: &Variantentabelle) -> Vec<(String, String)> {
    let gefaltet = |s: &str| s.to_lowercase();
    liste
        .tabellen
        .iter()
        .filter(|o| gefaltet(&o.name) != gefaltet(&t.name))
        .filter(|o| {
            !t.spalten
                .iter()
                .any(|s| gefaltet(&s.name) == gefaltet(&o.name))
        })
        .filter(|o| {
            !o.spalten
                .iter()
                .any(|s| gefaltet(&s.name) == gefaltet(&t.name))
        })
        .filter_map(|o| o.zeilen.first().map(|z| (o.name.clone(), z.name.clone())))
        .collect()
}

/// Der Name aus dem Feld „+ Spalte“: ohne Tabellenzeichen, das erste Wort.
fn spaltenname(feld: &str) -> String {
    feld.trim()
        .trim_start_matches('▦')
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// Werte der Zusatzeinträge in der Auswahl eines Skizzenplatzes.
const NEUE_SKIZZE: &str = "\u{1}neue";
const KOPIE_SKIZZE: &str = "\u{1}kopie";

/// „Neue Skizze“ oder „Kopie der gewählten“ aus der Zelle eines Skizzenplatzes: legt die
/// Skizze an, setzt sie in die Zelle und lässt sie in den Eigenschaften gewählt (der Name
/// kommt aus der Antwort des Befehls).
fn skizze_fuer_zelle(
    fenster: &Fensterzustand,
    ziel: &Ziel,
    tabelle: &str,
    zeile: &str,
    spalte: &str,
    gewaehlt: &str,
    kopie: bool,
) {
    let befehl = if kopie {
        Befehl::WerkzeugKopieren {
            werkzeug: gewaehlt.trim_matches('"').to_owned(),
        }
    } else {
        Befehl::WerkzeugAnlegen {
            art: protokoll::Werkzeugart::Skizze,
            name: t!("Skizze", "Sketch").to_owned(),
        }
    };
    let (z, tabelle, zeile, spalte) = (
        ziel.clone(),
        tabelle.to_owned(),
        zeile.to_owned(),
        spalte.to_owned(),
    );
    let fenster = *fenster;
    aendern::fuehre_dann(
        fenster,
        ziel.clone(),
        befehl,
        t!(
            "Skizze angelegt und in die Zelle gesetzt (Strg+Z holt sie zurück)",
            "Sketch created and put in the cell (Ctrl+Z brings it back)"
        ),
        move || {
            // Der Befehl hat die neue Skizze gewählt: ihr Name gehört in die Zelle.
            let neu = fenster
                .auswahl
                .peek()
                .elemente()
                .iter()
                .find_map(|g| match g {
                    crate::auswahl::Gewaehlt::Werkzeug(n) => Some(n.clone()),
                    _ => None,
                });
            if let Some(n) = neu {
                aendere(
                    &fenster,
                    &z,
                    Katalogaenderung::Zelle {
                        katalog: tabelle,
                        zeile,
                        spalte,
                        wert: n,
                    },
                    t!(
                        "Skizze in der Zelle (Strg+Z holt es zurück)",
                        "Sketch in the cell (Ctrl+Z brings it back)"
                    ),
                );
            }
        },
    );
}

/// Die Linienzüge eines Umrisses (Feld −1..1) als Pfad für ein kleines SVG.
pub(crate) fn umriss_pfad(umriss: &[Vec<[f64; 2]>]) -> String {
    use std::fmt::Write as _;
    let mut d = String::new();
    for zug in umriss {
        for (n, p) in zug.iter().enumerate() {
            let _ = write!(
                d,
                "{}{:.3},{:.3} ",
                if n == 0 { "M" } else { "L" },
                p[0],
                p[1]
            );
        }
    }
    d
}

/// Ein neuer Skizzenplatz aus der Eingabe: `⬠ Profil "Skizze des Trägers"` (auch mit
/// `Skizze` oder `sketch` statt des Zeichens) gibt den Text des Kopfeintrags
/// `sketch Profil "…"`; `None`, wenn die Eingabe kein Skizzenplatz ist oder ihr der Name fehlt.
fn skizzenplatz_text(feld: &str) -> Option<String> {
    let f = feld.trim();
    let rest = f
        .strip_prefix('⬠')
        .or_else(|| f.strip_prefix("Skizze "))
        .or_else(|| f.strip_prefix("sketch "))?
        .trim();
    // „⬠ Skizze …“ (der Vorschlag ohne Namen) zählt nicht.
    let rest = rest.strip_prefix("Skizze").map_or(rest, str::trim_start);
    let name = rest.split_whitespace().next().filter(|n| *n != "…")?;
    let beschreibung = rest.get(name.len()..).unwrap_or_default().trim();
    Some(if beschreibung.is_empty() {
        format!("sketch {name}")
    } else {
        format!("sketch {name} {beschreibung}")
    })
}

/// Fuß einer Tabelle: „+ Zeile“, „+ Spalte“ mit Suche, Einfügen.
#[component]
fn Tabellenfuss(
    liste: Geteilt<Variantenliste>,
    nummer: usize,
    ziel: Ziel,
    einfuegen_offen: Signal<bool>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut einfuegen_offen = einfuegen_offen;
    let neue_spalte = use_signal(String::new);
    let Some(t) = liste.0.tabellen.get(nummer) else {
        return rsx! {};
    };
    let tabelle = t.name.clone();
    let letzte = t.zeilen.last().map(|z| geschrieben(&z.name));
    let n = t.zeilen.len();
    // Spalte werden kann eine Größe, die noch in keiner Tabelle steht.
    let frei: Vec<(String, String)> = liste
        .0
        .groessen
        .iter()
        .filter(|g| g.in_tabelle.is_none())
        .map(|g| {
            let mut zusatz = g.name.clone();
            if !g.beschreibung.is_empty() {
                zusatz = format!("{zusatz} · {}", g.beschreibung);
            }
            if !g.einheit.is_empty() {
                zusatz = format!("{zusatz} [{}]", g.einheit);
            }
            (g.name.clone(), zusatz)
        })
        .collect();
    // Oder eine andere Tabelle, die noch nicht Spalte ist und diese nicht selbst als
    // Spalte hat (sonst bestimmten sich beide gegenseitig). Ihre Zellen beginnen mit der
    // ersten Zeile.
    let tabellen_frei = andere_tabellen(&liste.0, t);
    let mut frei = frei;
    frei.extend(
        tabellen_frei
            .iter()
            .map(|(name, _)| (name.clone(), format!("▦ {name}"))),
    );
    let mut vorschlaege: Vec<String> = frei.iter().map(|(_, z)| z.clone()).collect();
    // Ein Skizzenplatz: Der Vorschlag nennt die Form, der Name folgt.
    let skizzen = liste.0.skizzen.clone();
    let erste_skizze = skizzen.first().cloned();
    if erste_skizze.is_some() {
        vorschlaege.push("⬠ Skizze …".to_owned());
    }
    let liste_id = format!("{}-spalten", karten_id(&tabelle));
    let anlegen = {
        let (tabelle, ziel) = (tabelle.clone(), ziel.clone());
        move || {
            let mut neue_spalte = neue_spalte;
            // Der Vorschlag trägt Zeichen und Beschreibung („▦ Form“, „F · Last [N]“); der Name
            // ist das erste Wort.
            let platz = skizzenplatz_text(&neue_spalte.peek());
            if let Some(platz) = platz {
                let Some(erste) = erste_skizze.clone() else {
                    return;
                };
                neue_spalte.set(String::new());
                let meldung = t!(
                    format!("Skizzenplatz angelegt, alle Zeilen wählen {erste} (Strg+Z nimmt ihn zurück)"),
                    format!("Sketch slot added, all rows pick {erste} (Ctrl+Z takes it back)")
                )
                .to_owned();
                aendere(
                    &fenster,
                    &ziel,
                    Katalogaenderung::SpalteAnlegen {
                        katalog: tabelle.clone(),
                        groesse: platz,
                        werte: vec![geschrieben(&erste); n],
                    },
                    &meldung,
                );
                return;
            }
            let g = spaltenname(&neue_spalte.peek());
            if g.is_empty() {
                return;
            }
            neue_spalte.set(String::new());
            let als_tabelle = tabellen_frei.iter().find(|(name, _)| *name == g);
            let (werte, meldung) = match als_tabelle {
                Some((_, erste)) => (
                    vec![geschrieben(erste); n],
                    t!(
                        format!(
                            "Tabelle {g} als Spalte angelegt, alle Zellen wählen {erste} (Strg+Z nimmt sie zurück)"
                        ),
                        format!(
                            "Table {g} added as a column, all cells pick {erste} (Ctrl+Z takes it back)"
                        )
                    ),
                ),
                None => (
                    vec!["1".to_owned(); n],
                    t!(
                        "Spalte angelegt, alle Zellen stehen auf 1 und sind einzutragen (Strg+Z nimmt sie zurück)",
                        "Column created, all cells are 1 and need to be filled in (Ctrl+Z takes it back)"
                    )
                    .to_owned(),
                ),
            };
            aendere(
                &fenster,
                &ziel,
                Katalogaenderung::SpalteAnlegen {
                    katalog: tabelle.clone(),
                    groesse: g,
                    werte,
                },
                &meldung,
            );
        }
    };
    rsx! {
        div { class: "katalog-fuss",
            button { r#type: "button", title: t!("Neue Zeile am Ende, eine Kopie der letzten", "New row at the end, a copy of the last one"),
                onclick: {
                    let (tabelle, ziel) = (tabelle.clone(), ziel.clone());
                    move |_| aendere(&fenster, &ziel, Katalogaenderung::ZeileAnlegen { katalog: tabelle.clone(), name: String::new(), werte: Vec::new(), nach: letzte.clone() }, t!("Zeile angelegt (Strg+Z holt es zurück)", "Row created (Ctrl+Z brings it back)"))
                },
                {t!("+ Zeile", "+ Row")}
            }
            Eingabefeld { wert: neue_spalte, class: "katalog-neue-spalte", liste: liste_id.clone(),
                platzhalter: t!("+ Spalte: Größe, Tabelle oder Skizze", "+ Column: quantity, table or sketch"),
                onkeydown: { let anlegen = anlegen.clone(); move |e: KeyboardEvent| { if e.key() == Key::Enter { anlegen(); } } },
                // Ein Klick auf einen Vorschlag setzt genau dessen Text ins Feld: gleich anlegen.
                oneingabe: move |v: String| { if vorschlaege.contains(&v) { anlegen(); } },
            }
            datalist { id: "{liste_id}",
                for (g, zusatz) in frei {
                    option { key: "{g}", value: "{zusatz}" }
                }
            }
            button { r#type: "button", title: t!("Einen Block aus Excel oder einer anderen Tabelle einfügen (Tabulator-getrennt). Strg+V auf einer gewählten Zelle geht auch.", "Paste a block from Excel or another table (tab-separated). Ctrl+V on a selected cell works too."),
                onclick: move |_| { let o = !einfuegen_offen(); einfuegen_offen.set(o); },
                {t!("aus Zwischenablage …", "from clipboard …")}
            }
        }
    }
}

/// Feld zum Einfügen eines Blocks: Ziel wählen, Text hineinkopieren, einfügen.
#[component]
fn Einfuegefeld(
    liste: Geteilt<Variantenliste>,
    nummer: usize,
    ziel: Ziel,
    offen: Signal<bool>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut offen = offen;
    let mut text = use_signal(String::new);
    let mut ab_zeile = use_signal(|| None::<String>);
    let mut ab_spalte = use_signal(|| 0usize);
    let mut feldtext = use_context::<Feldeinfuegen>().0;
    let eigene = liste.0.tabellen.get(nummer).map(|t| t.name.clone());
    use_effect(move || {
        let kommt = feldtext.read().clone();
        if let Some((name, inhalt)) = kommt
            && eigene.as_deref() == Some(name.as_str())
        {
            text.with_mut(|t| t.push_str(&inhalt));
            feldtext.set(None);
        }
    });
    let Some(t) = liste.0.tabellen.get(nummer) else {
        return rsx! {};
    };
    let tabelle = t.name.clone();
    let breite = t.spalten.len();
    let block = zerlege(&text());
    let zeilen = block.len();
    let spalten = block.iter().map(Vec::len).max().unwrap_or(0);
    let namen = mit_namen(&block, breite);
    let start = ab_zeile()
        .and_then(|z| t.zeilen.iter().position(|r| r.name == z))
        .unwrap_or(t.zeilen.len());
    let neue = if namen {
        block
            .iter()
            .filter(|r| {
                r.first()
                    .is_some_and(|n| !t.zeilen.iter().any(|z| z.name == *n))
            })
            .count()
    } else {
        (start + zeilen).saturating_sub(t.zeilen.len())
    };
    let satz = if zeilen == 0 {
        t!(
            "Text hier hineinkopieren (Strg+V), etwa aus Excel.".to_owned(),
            "Paste text here (Ctrl+V), e.g. from Excel.".to_owned()
        )
    } else if namen {
        t!(
            format!(
                "{zeilen} Zeilen mit Namen in der ersten Spalte: Bekannte Zeilen bekommen die Werte, {neue} neue kommen ans Ende."
            ),
            format!(
                "{zeilen} rows with names in the first column: known rows get the values, {neue} new ones go to the end."
            )
        )
    } else {
        t!(
            format!("{zeilen} Zeilen × {spalten} Spalten, davon {neue} neue Zeilen am Ende."),
            format!("{zeilen} rows × {spalten} columns, {neue} of them new rows at the end.")
        )
    };
    rsx! {
        div { class: "variante-einfuegen",
            textarea { class: "mono", rows: "5", "data-tabelle": "{tabelle}",
                onmounted: move |e: MountedEvent| async move { let _ = e.set_focus(true).await; }, placeholder: t!("S460\t210\t460", "S460\t210\t460"),
                value: "{text}",
                oninput: move |e: FormEvent| text.set(e.value()),
            }
            div { class: "katalog-fuss",
                if !namen {
                label { {t!("ab Zeile ", "from row ")}
                    select {
                        onchange: move |e: FormEvent| { let v = e.value(); ab_zeile.set((!v.is_empty()).then_some(v)); },
                        option { value: "", selected: ab_zeile().is_none(), {t!("(neue Zeilen am Ende)", "(new rows at the end)")} }
                        for z in t.zeilen.iter() {
                            option { key: "{z.name}", value: "{z.name}", selected: ab_zeile().as_deref() == Some(z.name.as_str()), "{z.name}" }
                        }
                    }
                }
                label { {t!(" ab Spalte ", " from column ")}
                    select {
                        onchange: move |e: FormEvent| ab_spalte.set(e.value().parse().unwrap_or(0)),
                        for (j, s) in t.spalten.iter().enumerate() {
                            option { key: "{s.name}", value: "{j}", selected: ab_spalte() == j, "{s.name}" }
                        }
                    }
                }
                }
                span { class: "leise", " {satz}" }
                button { r#type: "button", class: "haupt", disabled: zeilen == 0,
                    onclick: move |_| {
                        let zellen = zerlege(&text.peek());
                        offen.set(false);
                        let namen = mit_namen(&zellen, breite);
                        aendere(&fenster, &ziel, Katalogaenderung::Einfuegen { katalog: tabelle.clone(), zeile: ab_zeile.peek().as_deref().map(geschrieben), spalte: if namen { 0 } else { *ab_spalte.peek() }, zellen, namen }, t!("Eingefügt (Strg+Z holt es zurück)", "Pasted (Ctrl+Z brings it back)"));
                    },
                    {t!("einfügen", "paste")}
                }
                button { r#type: "button", onclick: move |_| offen.set(false), {t!("abbrechen", "cancel")} }
            }
        }
    }
}

/// Die Tabellen der Ebene als Liste im Aufbau; Klick zeigt die Tabelle im Reiter.
#[component]
pub fn Variantenbaum() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let abfrage = use_varianten(true);
    let antwort = abfrage.read();
    let Abfrage::Da(Some(Ok(l))) = &*antwort else {
        return rsx! {};
    };
    if l.tabellen.is_empty() {
        return rsx! {};
    }
    let eintraege: Vec<(String, usize, bool)> = l
        .tabellen
        .iter()
        .map(|t| {
            (
                t.name.clone(),
                t.zeilenzahl,
                t.spalten.is_empty() && t.zeilen.is_empty(),
            )
        })
        .collect();
    let anzahl = eintraege.len();
    rsx! {
        h3 { {t!("Varianten", "Variants")} span { class: "anzahl", " {anzahl}" } }
        ul { class: "baum-liste",
            for (name, n, _) in eintraege {
                li { key: "{name}",
                    button { r#type: "button", class: "baum-eintrag",
                        title: t!("Die Tabelle im Reiter Varianten zeigen", "Show the table in the Variants tab"),
                        onclick: {
                            let name = name.clone();
                            move |_| zeige_tabelle(fenster, &name)
                        },
                        "▦ "
                        span { class: "name", "{name}" }
                        span { class: "baum-zusatz", {if n == 1 { t!("1 Zeile", "1 row").to_owned() } else { t!(format!("{n} Zeilen"), format!("{n} rows")) }} }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{braucht_kurz, geschrieben, ist_zahl, skizzenplatz_text, spaltenname, zerlege};

    #[test]
    fn spaltenname_nimmt_das_erste_wort_ohne_tabellenzeichen() {
        assert_eq!(spaltenname("▦ Form"), "Form");
        assert_eq!(spaltenname("F · Last am Ende [N]"), "F");
        assert_eq!(spaltenname(" rho "), "rho");
    }

    #[test]
    fn umriss_wird_zum_pfad() {
        let d = super::umriss_pfad(&[vec![[0.0, 0.0], [1.0, 0.5]], vec![[-1.0, -1.0]]]);
        assert_eq!(d, "M0.000,0.000 L1.000,0.500 M-1.000,-1.000 ");
    }

    #[test]
    fn skizzenplatz_aus_der_eingabe() {
        assert_eq!(
            skizzenplatz_text("⬠ Profil").as_deref(),
            Some("sketch Profil")
        );
        assert_eq!(
            skizzenplatz_text("Skizze Profil \"Träger\"").as_deref(),
            Some("sketch Profil \"Träger\"")
        );
        assert_eq!(skizzenplatz_text("⬠ Skizze …"), None);
        assert_eq!(skizzenplatz_text("Form"), None);
    }

    #[test]
    fn braucht_fasst_teile_zusammen() {
        let n = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            braucht_kurz(&n(&["Rohr.area", "Rohr.inertia_x", "L"])),
            "Rohr, L"
        );
    }

    #[test]
    fn zerlegt_excel_text() {
        assert_eq!(
            zerlege("S460\t210\t460\r\nS690\t210\t690\r\n"),
            vec![vec!["S460", "210", "460"], vec!["S690", "210", "690"]]
        );
    }

    #[test]
    fn erkennt_namen_in_der_ersten_spalte() {
        let mit = zerlege("S460\t210\nS690\t210");
        assert!(super::mit_namen(&mit, 1));
        let ohne = zerlege("1\t210\n2\t210");
        assert!(!super::mit_namen(&ohne, 1));
        assert!(!super::mit_namen(&mit, 2));
    }

    #[test]
    fn zahlen_und_namen() {
        assert!(ist_zahl("235"));
        assert!(ist_zahl("1,5"));
        assert!(ist_zahl("235 [MPa]"));
        assert!(!ist_zahl("pi*d^2/4"));
        assert_eq!(geschrieben("S235"), "S235");
        assert_eq!(geschrieben("6204"), "\"6204\"");
    }
}
