//! Ein Formelfeld mit Vorschlägen wie im Code-Editor: Größen, Funktionen, Schlüsselwörter an
//! der Stelle der Datei, an der das Feld steht (`dienst::Bestand::formel_vorschlaege`).
//!
//! Ohne JavaScript: Die Schreibmarke gilt als am Ende des Felds (dort tippt man fast immer);
//! Pfeiltasten wählen, Eingabe oder Tab übernimmt, Esc schließt die Liste.

use dioxus::prelude::*;
use protokoll::{DateiPfad, Ebenenwahl, Editorvorschlaege, Editorvorschlag, FormelOrt};

use crate::arbeit::{Folge, im_hintergrund};
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;

/// Höchstens so viele Vorschläge in der Liste.
const HOECHSTENS: usize = 8;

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

/// Die Vorschläge, die zum angefangenen Wort am Ende von `text` passen, und die Spalte
/// (ab 0, in Zeichen), ab der das Wort steht.
#[must_use]
pub fn passende(v: &Editorvorschlaege, text: &str) -> (usize, Vec<Editorvorschlag>) {
    let zeichen: Vec<char> = text.chars().collect();
    let start = v.spalte.saturating_sub(1).min(zeichen.len());
    let wort: String = zeichen
        .get(start..)
        .map(|w| w.iter().collect())
        .unwrap_or_default();
    let wort_klein = wort.to_lowercase();
    let liste = v
        .liste
        .iter()
        .filter(|x| x.text != wort && x.text.to_lowercase().starts_with(&wort_klein))
        .take(HOECHSTENS)
        .cloned()
        .collect();
    (start, liste)
}

/// `text` mit dem angefangenen Wort ab `start` durch `vorschlag` ersetzt.
#[must_use]
pub fn eingesetzt(text: &str, start: usize, vorschlag: &str) -> String {
    let vorne: String = text.chars().take(start).collect();
    format!("{vorne}{vorschlag}")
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
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut liste = use_signal(|| (0usize, Vec::<Editorvorschlag>::new()));
    let mut markiert = use_signal(|| 0usize);
    let folge = use_hook(Folge::default);
    let frage = move |text: String| {
        let Some(ordner) = fenster
            .projekt
            .peek()
            .offen()
            .map(|o| std::sync::Arc::clone(&o.projekt.ordner))
        else {
            return;
        };
        let marke = folge.neu();
        let folge = folge.clone();
        let ort = FormelOrt {
            datei: stelle.datei.clone(),
            ebene: stelle.ebene.clone(),
            block: stelle.block.clone(),
            spalte: text.chars().count() + 1,
            text: text.clone(),
        };
        spawn(async move {
            let antwort = im_hintergrund(move || ordner.bestand().formel_vorschlaege(&ort)).await;
            if !folge.ist_neueste(marke) {
                return;
            }
            let neu = antwort.map_or_else(|| (0, Vec::new()), |v| passende(&v, &text));
            liste.set(neu);
            markiert.set(0);
        });
    };
    let mut nimm = move |i: usize| {
        let (start, l) = liste.peek().clone();
        if let Some(v) = l.get(i) {
            let neu = eingesetzt(&wert.peek(), start, &v.text);
            wert.set(neu);
        }
        liste.set((0, Vec::new()));
    };
    let eingabe = use_callback(move |v: String| frage(v));
    let taste = use_callback(move |e: KeyboardEvent| {
        let offen = !liste.peek().1.is_empty();
        let n = liste.peek().1.len();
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
                nimm(jetzt);
            }
            Key::Escape if offen => {
                e.stop_propagation();
                liste.set((0, Vec::new()));
            }
            Key::Enter => {
                e.prevent_default();
                los.call(());
            }
            _ => {}
        }
    });
    let verlassen = use_callback(move |()| liste.set((0, Vec::new())));
    let geaendert = use_callback(move |()| {
        if beim_verlassen {
            los.call(());
        }
    });
    let (_, gezeigt) = liste.read().clone();
    let jetzt = markiert();
    rsx! {
        span { class: "formelfeld",
            Eingabefeld { wert, class: "mono", platzhalter, fokus,
                oneingabe: eingabe, onkeydown: taste, onblur: verlassen, onchange: geaendert }
            if !gezeigt.is_empty() {
                ul { class: "vorschlagsliste", role: "listbox",
                    for (i, v) in gezeigt.into_iter().enumerate() {
                        li { key: "{v.text}",
                            class: if i == jetzt { "an" },
                            // Vor dem `blur` des Felds übernehmen.
                            onmousedown: move |e| {
                                e.prevent_default();
                                nimm(i);
                            },
                            span { class: "mono", "{v.text}" }
                            span { class: "leise", " {v.art}" }
                            if !v.info.is_empty() { span { class: "leise info", " {v.info}" } }
                        }
                    }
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
        }
    }

    #[test]
    fn angefangenes_wort_ersetzen() {
        let vs = Editorvorschlaege {
            spalte: 5,
            laenge: 2,
            liste: vec![v("M_b"), v("Masse"), v("F"), v("M_")],
        };
        let (start, l) = passende(&vs, "F = M_");
        // Spalte 5 zählt ab 1: das Wort beginnt bei Zeichen 4 (ab 0).
        assert_eq!(start, 4);
        assert_eq!(
            l.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(),
            ["M_b"]
        );
        assert_eq!(eingesetzt("F = M_", start, "M_b"), "F = M_b");
        assert_eq!(eingesetzt("ä = ", 4, "x"), "ä = x");
    }
}
