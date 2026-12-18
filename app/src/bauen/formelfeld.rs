//! Ein Formelfeld mit Vorschlägen wie im Code-Editor: Größen, Funktionen, Schlüsselwörter an
//! der Stelle der Datei, an der das Feld steht (`dienst::Bestand::formel_vorschlaege`).
//!
//! In der offenen Klammer einer Funktion (`der(|`) steht über der Liste die Signatur mit dem
//! Argument an der Schreibmarke und seiner Beschreibung, die Liste nennt, was zu diesem
//! Argument passt (in `der(…)` die Verläufe). Eine Funktion kommt mit ihren Klammern ins
//! Feld, die Marke dazwischen.
//!
//! Die Schreibmarke liest ein kleines Skript am Element (`selectionStart`); ohne Antwort gilt
//! sie als am Ende des Felds. Pfeiltasten wählen, Eingabe oder Tab übernimmt, Esc schließt
//! Liste und Signatur.

use std::sync::atomic::{AtomicU64, Ordering};

use dioxus::prelude::*;
use protokoll::{
    DateiPfad, Ebenenwahl, Editorsignatur, Editorvorschlaege, Editorvorschlag, FormelOrt,
};

use crate::arbeit::{Folge, im_hintergrund};
use crate::feld::{Eingabefeld, Feldart};
use crate::fenster::Fensterzustand;

/// Höchstens so viele Vorschläge in der Liste.
const HOECHSTENS: usize = 8;

/// Zählt die Formelfelder für ihre Element-Ids.
static FELDNUMMER: AtomicU64 = AtomicU64::new(0);

/// Wo ein Formelfeld in der Datei steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formelstelle {
    /// Die Datei der Ebene.
    pub datei: DateiPfad,
    /// Die Ebene.
    pub ebene: Ebenenwahl,
    /// Der Block, dessen Inhalt das Feld ist. Leer (`Some("")`): ein Feld nur mit einer
    /// Formel; `None`: ein neuer Block `Name: Formel`.
    pub block: Option<String>,
}

/// Was unter dem Feld steht: Signatur und Liste, mit dem Wort, das ein Vorschlag ersetzt.
#[derive(Debug, Clone, Default, PartialEq)]
struct Hilfe {
    /// Spalte (ab 0, in Zeichen), ab der das angefangene Wort steht.
    start: usize,
    /// Die Schreibmarke (ab 0, in Zeichen), bis zu der ein Vorschlag ersetzt.
    marke: usize,
    liste: Vec<Editorvorschlag>,
    signatur: Option<Editorsignatur>,
}

impl Hilfe {
    fn leer(&self) -> bool {
        self.liste.is_empty() && self.signatur.is_none()
    }
}

/// Die Vorschläge, die zum angefangenen Wort vor der Marke `marke` (ab 0, in Zeichen) in
/// `text` passen, und die Spalte (ab 0, in Zeichen), ab der das Wort steht.
#[must_use]
pub fn passende(v: &Editorvorschlaege, text: &str, marke: usize) -> (usize, Vec<Editorvorschlag>) {
    let zeichen: Vec<char> = text.chars().collect();
    let marke = marke.min(zeichen.len());
    let (_, zeilenanfang) = zeile_und_anfang(&zeichen, marke);
    let start = (zeilenanfang + v.spalte.saturating_sub(1)).min(marke);
    let wort: String = zeichen
        .get(start..marke)
        .map(|w| w.iter().collect())
        .unwrap_or_default();
    let wort_klein = wort.to_lowercase();
    let liste = v
        .liste
        .iter()
        // Ein Aufruf `top(Skizze, )` wird nach seinem Namen gefunden.
        .filter(|x| {
            x.text != wort
                && x.text
                    .split('(')
                    .next()
                    .unwrap_or_default()
                    .to_lowercase()
                    .starts_with(&wort_klein)
        })
        .take(HOECHSTENS)
        .cloned()
        .collect();
    (start, liste)
}

/// Die Zeile (ab 1) der Stelle `marke` und die Stelle (in Zeichen), an der diese Zeile beginnt.
fn zeile_und_anfang(zeichen: &[char], marke: usize) -> (usize, usize) {
    let vor = zeichen.get(..marke).unwrap_or(zeichen);
    let zeile = vor.iter().filter(|&&z| z == '\n').count() + 1;
    let anfang = vor.iter().rposition(|&z| z == '\n').map_or(0, |i| i + 1);
    (zeile, anfang)
}

/// `text` mit dem angefangenen Wort zwischen `start` und `marke` (in Zeichen) durch
/// `vorschlag` ersetzt, und die neue Marke. Eine Funktion bekommt ihre Klammern (wenn nicht
/// schon eine folgt), die Marke steht dann dazwischen.
#[must_use]
pub fn eingesetzt(
    text: &str,
    start: usize,
    marke: usize,
    vorschlag: &Editorvorschlag,
) -> (String, usize) {
    let start = start.saturating_sub(vorschlag.davor);
    let vorne: String = text.chars().take(start).collect();
    let hinten: String = text.chars().skip(marke.max(start)).collect();
    let mut neu = format!("{vorne}{}", vorschlag.text);
    let mut neue_marke = neu.chars().count();
    if vorschlag.davor > 0 {
        // Der Aufruf steht fertig da, die Marke vor der letzten Klammer.
        neue_marke -= 1;
    }
    if vorschlag.klammer && !hinten.trim_start().starts_with('(') {
        neu.push_str("()");
        neue_marke += 1;
    }
    neu.push_str(&hinten);
    (neu, neue_marke)
}

/// Eine Stelle in UTF-16 (wie `selectionStart`) als Stelle in Zeichen.
fn zeichen_bis(text: &str, utf16: usize) -> usize {
    let mut n = 0;
    for (i, z) in text.chars().enumerate() {
        if n >= utf16 {
            return i;
        }
        n += z.len_utf16();
    }
    text.chars().count()
}

/// Eine Stelle in Zeichen als Stelle in UTF-16.
fn utf16_bis(text: &str, zeichen: usize) -> usize {
    text.chars().take(zeichen).map(char::len_utf16).sum()
}

/// Liest die Schreibmarke des Elements `id` (ab 0, in Zeichen von `text`); `None`, wenn
/// das Skript nicht antwortet oder das Feld einen anderen Text hat.
async fn lies_marke(id: &str, text: &str) -> Option<usize> {
    let skript = format!(
        "await new Promise((r) => setTimeout(r, 0));\
         const f = document.getElementById({id:?});\
         return f ? [f.value, f.selectionStart] : null;"
    );
    let (wert, marke) = document::eval(&skript)
        .join::<Option<(String, usize)>>()
        .await
        .ok()
        .flatten()?;
    (wert == text).then(|| zeichen_bis(text, marke))
}

/// Setzt die Schreibmarke des Elements `id`, sobald es `text` zeigt.
fn setze_marke(id: &str, text: &str, marke: usize) {
    let pos = utf16_bis(text, marke);
    let skript = format!(
        "const id = {id:?}, text = {text:?};\
         let n = 0;\
         const los = () => {{\
           const f = document.getElementById(id);\
           if (f && f.value === text) {{ f.focus(); f.setSelectionRange({pos}, {pos}); }}\
           else if (n++ < 30) setTimeout(los, 10);\
         }};\
         los();"
    );
    let _ = document::eval(&skript);
}

/// Ein Formelfeld. `wert` hält den Text; `los` übernimmt (Eingabe ohne offene Liste).
///
/// `beim_verlassen`: `los` läuft auch, wenn das Feld geändert verlassen wird (wie die übrigen
/// Felder der Eigenschaften); sonst ginge der Text beim Wegklicken still verloren. `los` muss
/// dann selbst erkennen, ob der Text schon übernommen ist (Eingabe und danach Verlassen).
#[component]
pub fn Formelfeld(
    wert: Signal<String>,
    stelle: Formelstelle,
    los: EventHandler<()>,
    #[props(default)] platzhalter: String,
    #[props(default)] fokus: bool,
    #[props(default)] beim_verlassen: bool,
    /// Esc (ohne offene Vorschlagsliste): Eingabe verwerfen.
    abbruch: Option<EventHandler<()>>,
    /// Das Feld hat den Fokus verloren (nach einem etwaigen `los` durch `change`).
    verlassen_hinweis: Option<EventHandler<()>>,
    /// Beim Einhängen fokussieren und den ganzen Text markieren (Überschreiben ohne Löschen).
    #[props(default)]
    alles_markieren: bool,
    /// Mehrzeilig (Textfeld mit so vielen Zeilen): Eingabe macht eine neue Zeile.
    zeilen: Option<u32>,
    /// Der Text ist der ganze Block samt Kopfzeile (siehe [`FormelOrt::ganz`]).
    #[props(default)]
    ganz: bool,
    /// Zusätzliche Tasten vor der Vorschlagsliste (zum Beispiel Strg+Eingabe).
    onkeydown: Option<EventHandler<KeyboardEvent>>,
    /// Jede Eingabe (nach dem Tippen).
    oneingabe: Option<EventHandler<String>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let id = use_hook(|| {
        format!(
            "wn-formelfeld-{}",
            FELDNUMMER.fetch_add(1, Ordering::Relaxed)
        )
    });
    let mut hilfe = use_signal(Hilfe::default);
    let mut markiert = use_signal(|| 0usize);
    let folge = use_hook(Folge::default);
    // Fragt nach Vorschlägen für `text`; `marke` (ab 0, in Zeichen) wenn bekannt, sonst
    // liest sie das Skript.
    let frage = use_callback({
        let id = id.clone();
        move |(text, marke): (String, Option<usize>)| {
            let Some(ordner) = fenster
                .projekt
                .peek()
                .offen()
                .map(|o| std::sync::Arc::clone(&o.projekt.ordner))
            else {
                return;
            };
            let nr = folge.neu();
            let folge = folge.clone();
            let stelle = stelle.clone();
            let id = id.clone();
            spawn(async move {
                let marke = match marke {
                    Some(m) => m,
                    None => lies_marke(&id, &text)
                        .await
                        .unwrap_or_else(|| text.chars().count()),
                };
                let zeichen: Vec<char> = text.chars().collect();
                let (zeile, anfang) = zeile_und_anfang(&zeichen, marke);
                let ort = FormelOrt {
                    datei: stelle.datei.clone(),
                    ebene: stelle.ebene.clone(),
                    block: stelle.block.clone(),
                    zeile,
                    spalte: marke.min(zeichen.len()) - anfang + 1,
                    text: text.clone(),
                    ganz,
                };
                let antwort =
                    im_hintergrund(move || ordner.bestand().formel_vorschlaege(&ort)).await;
                if !folge.ist_neueste(nr) {
                    return;
                }
                let neu = antwort.map_or_else(Hilfe::default, |v| {
                    let (start, liste) = passende(&v, &text, marke);
                    Hilfe {
                        start,
                        marke,
                        liste,
                        signatur: v.signatur,
                    }
                });
                hilfe.set(neu);
                markiert.set(0);
            });
        }
    });
    let nimm = use_callback({
        let id = id.clone();
        move |i: usize| {
            let h = hilfe.peek().clone();
            hilfe.set(Hilfe::default());
            let Some(v) = h.liste.get(i) else {
                return;
            };
            let (neu, marke) = eingesetzt(&wert.peek(), h.start, h.marke, v);
            wert.set(neu.clone());
            setze_marke(&id, &neu, marke);
            // In der neuen Klammer gleich Signatur und passende Argumente zeigen.
            frage.call((neu, Some(marke)));
        }
    });
    let eingabe = use_callback(move |v: String| {
        if let Some(h) = oneingabe {
            h.call(v.clone());
        }
        frage.call((v, None));
    });
    let taste = use_callback(move |e: KeyboardEvent| {
        let offen = !hilfe.peek().liste.is_empty();
        // Eingabe und Tab gehören der Liste, solange sie offen ist.
        let der_liste = offen && matches!(e.key(), Key::Enter | Key::Tab);
        if let (Some(h), false) = (onkeydown, der_liste) {
            h.call(e.clone());
        }
        let n = hilfe.peek().liste.len();
        let jetzt = *markiert.peek();
        match e.key() {
            Key::ArrowDown if offen => {
                e.prevent_default();
                markiert.set((jetzt + 1) % n.max(1));
            }
            Key::ArrowUp if offen => {
                e.prevent_default();
                markiert.set((jetzt + n.max(1) - 1) % n.max(1));
            }
            Key::Enter | Key::Tab if offen => {
                e.prevent_default();
                nimm.call(jetzt);
            }
            Key::Escape if !hilfe.peek().leer() => {
                e.stop_propagation();
                hilfe.set(Hilfe::default());
            }
            Key::Escape if abbruch.is_some() => {
                e.stop_propagation();
                if let Some(a) = abbruch {
                    a.call(());
                }
            }
            Key::Enter if zeilen.is_none() => {
                e.prevent_default();
                los.call(());
            }
            // Die Marke wandert: Signatur und Liste gelten für die neue Stelle.
            Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::Home
            | Key::End => {
                frage.call((wert.peek().clone(), None));
            }
            _ => {}
        }
    });
    let verlassen = use_callback(move |()| {
        hilfe.set(Hilfe::default());
        if let Some(h) = verlassen_hinweis {
            h.call(());
        }
    });
    use_hook({
        let id = id.clone();
        move || {
            if alles_markieren {
                let _ = document::eval(&format!(
                    "setTimeout(() => {{ const e = document.getElementById('{id}'); if (e) {{ e.focus(); e.select(); }} }}, 0);"
                ));
            }
        }
    });
    let geaendert = use_callback(move |()| {
        if beim_verlassen {
            los.call(());
        }
    });
    let Hilfe {
        liste: gezeigt,
        signatur,
        ..
    } = hilfe.read().clone();
    let jetzt = markiert();
    rsx! {
        span { class: "formelfeld",
            Eingabefeld { wert, id: id.clone(), class: "mono", platzhalter, fokus,
                art: zeilen.map_or(Feldart::Text, Feldart::Mehrzeilig),
                oneingabe: eingabe, onkeydown: taste, onblur: verlassen, onchange: geaendert }
            if signatur.is_some() || !gezeigt.is_empty() {
                div { class: "formelhilfe",
                    if let Some(s) = signatur {
                        Signaturanzeige { signatur: s }
                    }
                    if !gezeigt.is_empty() {
                        ul { class: "vorschlagsliste", role: "listbox",
                            for (i, v) in gezeigt.into_iter().enumerate() {
                                li { key: "{v.text}",
                                    class: if i == jetzt { "an" },
                                    // Vor dem `blur` des Felds übernehmen.
                                    onmousedown: move |e| {
                                        e.prevent_default();
                                        nimm.call(i);
                                    },
                                    span { class: "mono", "{v.text}" }
                                    if v.klammer { span { class: "mono leise", "()" } }
                                    span { class: "leise", " {v.art}" }
                                    if !v.info.is_empty() { span { class: "leise info", " {v.info}" } }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Die Signatur wie in VS Code: alle Formen der Funktion, die passende hervorgehoben und in
/// ihr das Argument an der Marke; darunter, was dieses Argument ist.
#[component]
pub fn Signaturanzeige(signatur: Editorsignatur) -> Element {
    let aktiv = signatur.form;
    let argument = signatur.argument;
    let beschreibung = signatur
        .formen
        .get(aktiv)
        .and_then(|f| f.argumente.get(argument))
        .cloned();
    let name = signatur.funktion.clone();
    rsx! {
        div { class: "signatur", onmousedown: move |e| e.prevent_default(),
            for (i, form) in signatur.formen.into_iter().enumerate() {
                div { key: "{i}", class: if i == aktiv { "form an" } else { "form" },
                    span { class: "mono",
                        "{name}("
                        for (j, a) in form.argumente.iter().enumerate() {
                            if j > 0 { ", " }
                            span { class: if i == aktiv && j == argument { "argument an" } else { "argument" },
                                "{a.name}"
                            }
                        }
                        ")"
                    }
                    span { class: "leise", " · {form.beschreibung}" }
                }
            }
            if let Some(a) = beschreibung {
                div { class: "argumenttext",
                    span { class: "mono argument an", "{a.name}" }
                    span { class: "leise", " ({a.art}): " }
                    "{a.beschreibung}"
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Editorvorschlag {
        Editorvorschlag {
            text: text.to_owned(),
            art: String::new(),
            info: String::new(),
            klammer: false,
            davor: 0,
        }
    }

    #[test]
    fn angefangenes_wort_ersetzen() {
        let vs = Editorvorschlaege {
            spalte: 5,
            laenge: 2,
            liste: vec![v("M_b"), v("Masse"), v("F"), v("M_")],
            signatur: None,
        };
        let (start, l) = passende(&vs, "F = M_", 6);
        // Spalte 5 zählt ab 1: das Wort beginnt bei Zeichen 4 (ab 0).
        assert_eq!(start, 4);
        assert_eq!(
            l.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(),
            ["M_b"]
        );
        assert_eq!(eingesetzt("F = M_", start, 6, &v("M_b")).0, "F = M_b");
        assert_eq!(eingesetzt("ä = ", 4, 4, &v("x")), ("ä = x".to_owned(), 5));
    }

    #[test]
    fn funktion_mit_klammern_und_marke_dazwischen() {
        let der = Editorvorschlag {
            klammer: true,
            davor: 0,
            ..v("der")
        };
        assert_eq!(
            eingesetzt("v = de", 4, 6, &der),
            ("v = der()".to_owned(), 8)
        );
        // Mitten im Text: der Rest bleibt hinter der Klammer.
        assert_eq!(
            eingesetzt("v = de + a", 4, 6, &der),
            ("v = der() + a".to_owned(), 8)
        );
        // Folgt schon eine Klammer, keine zweite.
        assert_eq!(
            eingesetzt("v = de(w)", 4, 6, &der),
            ("v = der(w)".to_owned(), 7)
        );
    }

    #[test]
    fn marke_in_utf16() {
        assert_eq!(zeichen_bis("ä𝜑b", 3), 2);
        assert_eq!(utf16_bis("ä𝜑b", 2), 3);
    }
}

#[cfg(test)]
mod davor_tests {
    use super::*;

    #[test]
    fn aufruf_ersetzt_den_pfad_mit() {
        let v = Editorvorschlag {
            text: "top(Welle, )".into(),
            art: String::new(),
            info: String::new(),
            klammer: false,
            davor: 6,
        };
        // `d = Welle.to`: das Wort `to` steht ab 10; der Aufruf ersetzt `Welle.to`.
        let (neu, marke) = eingesetzt("d = Welle.to", 10, 12, &v);
        assert_eq!(neu, "d = top(Welle, )");
        assert_eq!(marke, neu.chars().count() - 1);
    }
}
