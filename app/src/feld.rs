//! Das EINE Eingabefeld der App: Text, Zahl mit Einheit und Formel benutzen es.
//!
//! # Warum ein eigenes Feld
//!
//! In Dioxus 0.7 ist `value` ein „flüchtiges“ Attribut (`dioxus-html`, `value: String
//! volatile`): Jedes Neuzeichnen des Elements schreibt es in das Feld, auch wenn es sich nicht
//! geändert hat (`node.value = …`, sobald es vom Inhalt im Feld abweicht). In der Webview kommen
//! Tasten und Neuzeichnen über getrennte Wege. Tippt man schneller, als eine Runde
//! „Ereignis → Rust → Neuzeichnen“ dauert, schreibt ein verspätetes Neuzeichnen einen älteren
//! Stand zurück, und die Zeichen dazwischen sind weg („Grenze abc def“ wurde „G def“).
//!
//! # Wie dieses Feld es vermeidet
//!
//! Beim Tippen gehört der Text dem Feld. Das Element zeichnet ein eigenes inneres Bauteil, das
//! `wert` NICHT liest. Seine Eigenschaften sind nur der Text „von außen“ (`anfang` mit
//! Generation), die Attribute und Kopien ohne Reaktivität; Dioxus zeichnet es nur neu, wenn sich
//! davon etwas ändert. Tippen schreibt `wert`, zeichnet die Eltern und das äußere Bauteil neu,
//! aber nie das Element: Kein verspätetes Neuzeichnen kann einen alten Text zurückschreiben.
//!
//! Ändert jemand `wert` von außen (Esc setzt zurück, Vorschlag übernommen, Feld geleert), ist
//! `wert` nicht mehr der Text, den das Feld zuletzt gemeldet hat. Dann bekommt das Element den
//! neuen Text (neue Generation, auch wenn der Text gleich dem alten `anfang` ist). Fokus bleibt,
//! die Schreibmarke steht am Ende. Ändern sich nur Attribute (Platzhalter, gesperrt), schreibt
//! das Neuzeichnen den zuletzt gemeldeten Text, also nichts Veraltetes.
//! Die Regel ist die reine Funktion [`Feldstand::abgleich`].
//!
//! Ohne JavaScript und ohne Messungen, also auch unter Dioxus Native (Blitz) gültig.

use dioxus::prelude::*;

use crate::tasten::im_feld;

/// Skript für das ganze Fenster: Klickt man in ein einzeiliges Textfeld, das noch keinen Fokus
/// hat, oder springt mit Tab hinein, ist sein Inhalt markiert, und Tippen überschreibt ihn.
/// Ein weiterer Klick in das schon aktive Feld setzt die Schreibmarke wie gewohnt; wer beim
/// ersten Klick einen Teil markiert (ziehen), behält diese Markierung.
///
/// Muster: Markieren beim Fokus, und das erste `mouseup` danach darf die Markierung nicht
/// aufheben (die Webview setzt die Schreibmarke sonst an die Klickstelle). Fokus aus Skripten
/// (Vorschlag übernommen, Fokus zurück nach einer Aktion) markiert nichts, nur Maus und Tab.
/// Gilt für alle `input` vom Typ Text oder Suche, auch die ohne [`Eingabefeld`]; mehrzeilige
/// Felder bleiben, wie sie sind.
const VORAUSWAHL_SKRIPT: &str = r"(() => {
  if (window.__wnVorauswahl) return;
  window.__wnVorauswahl = true;
  const textfeld = (f) => f instanceof HTMLInputElement
    && (f.type === 'text' || f.type === 'search') && !f.readOnly && !f.disabled;
  let geklickt = null;
  let tab = false;
  document.addEventListener('mousedown', (e) => {
    const f = e.target;
    geklickt = e.button === 0 && textfeld(f) && document.activeElement !== f ? f : null;
  }, true);
  document.addEventListener('keydown', (e) => { if (e.key === 'Tab') tab = true; }, true);
  document.addEventListener('keyup', (e) => { if (e.key === 'Tab') tab = false; }, true);
  document.addEventListener('focusin', (e) => {
    const f = e.target;
    if (textfeld(f) && (f === geklickt || tab)) f.select();
    tab = false;
  }, true);
  document.addEventListener('mouseup', (e) => {
    const f = geklickt;
    geklickt = null;
    if (!f || document.activeElement !== f) return;
    if (f.selectionStart === f.selectionEnd) f.select();
    e.preventDefault();
  }, true);
})();";

/// Hängt [`VORAUSWAHL_SKRIPT`] einmal ins Fenster (im obersten Bauteil aufrufen).
pub fn use_vorauswahl() {
    use_hook(|| {
        let _ = document::eval(VORAUSWAHL_SKRIPT);
    });
}

/// Was das Feld über seinen Text weiß. Rein, damit die Regel ohne Fenster prüfbar ist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Feldstand {
    /// Der Text, den das Feld zuletzt gemeldet hat (oder mit dem es aufgebaut wurde).
    gemeldet: String,
    /// Der Text, den das Element zuletzt von Rust bekommen hat.
    anfang: String,
    /// Zählt die Änderungen von außen.
    generation: u64,
}

impl Feldstand {
    /// Ein Feld, das mit `text` beginnt.
    #[must_use]
    pub fn neu(text: &str) -> Self {
        Self {
            gemeldet: text.to_owned(),
            anfang: text.to_owned(),
            generation: 0,
        }
    }

    /// Das Feld hat `text` gemeldet (Tippen). Baut nie neu auf.
    pub fn gemeldet(&mut self, text: &str) {
        text.clone_into(&mut self.gemeldet);
    }

    /// Gleicht mit dem Wert der Eltern ab. Weicht er vom zuletzt gemeldeten Text ab, kam er
    /// von außen: Das Element bekommt ihn (`true`). Sonst bleibt alles, wie es ist.
    pub fn abgleich(&mut self, wert: &str) -> bool {
        if self.gemeldet == wert {
            return false;
        }
        wert.clone_into(&mut self.gemeldet);
        wert.clone_into(&mut self.anfang);
        self.generation = self.generation.wrapping_add(1);
        true
    }

    /// Ändern sich die Attribute des Elements, zeichnet es neu und schreibt dabei seinen
    /// Text: Dann soll es der zuletzt gemeldete sein, nicht ein älterer.
    pub fn attribute_geaendert(&mut self) {
        self.anfang.clone_from(&self.gemeldet);
    }

    /// Der Text, den das Element bekommt.
    #[must_use]
    pub fn anfang(&self) -> &str {
        &self.anfang
    }

    /// Ändert sich genau bei einer Änderung von außen.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// Art des einzeiligen Felds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Feldart {
    /// Gewöhnlicher Text (auch Zahlen mit Einheit und Formeln).
    #[default]
    Text,
    /// Suchfeld (mit Löschkreuz der Webview).
    Suche,
    /// Mehrzeilig (`textarea`) mit so vielen Zeilen.
    Mehrzeilig(u32),
}

/// Die Attribute des Elements (ohne Text und Ereignisse).
#[derive(Debug, Clone, PartialEq, Default)]
struct Feldattribute {
    art: Feldart,
    id: String,
    class: String,
    platzhalter: String,
    titel: String,
    liste: String,
    groesse: Option<u32>,
    gesperrt: bool,
    fokus: bool,
}

/// Die Ereignisse, die die Eltern hören. Liegen in einem `CopyValue`, damit neue Rückrufe der
/// Eltern das Element nicht neu zeichnen.
#[derive(Clone, Copy, Default)]
struct Rueckrufe {
    oneingabe: Option<EventHandler<String>>,
    onchange: Option<EventHandler<()>>,
    onkeydown: Option<EventHandler<KeyboardEvent>>,
    onblur: Option<EventHandler<()>>,
    ondoubleclick: Option<EventHandler<MouseEvent>>,
    onmounted: Option<EventHandler<MountedEvent>>,
}

/// Was äußeres und inneres Bauteil teilen. Gleichheit = dieselben Speicherplätze.
#[derive(Clone, Copy, PartialEq)]
struct Feldkern {
    stand: CopyValue<Feldstand>,
    attribute: CopyValue<Feldattribute>,
    rueckrufe: CopyValue<Rueckrufe>,
}

/// Eingabefeld, sicher gegen schnelles Tippen (siehe Moduldoku). Für Text, Zahl mit Einheit,
/// Formel; mit `art: Feldart::Mehrzeilig(n)` als `textarea`.
///
/// `wert` ist der Text, beide Richtungen: Tippen schreibt hinein, ein Schreiben von außen
/// ersetzt den Text im Feld. Tasten im Feld wirken nicht auf das Bild (`tasten::im_feld`).
#[component]
pub fn Eingabefeld(
    wert: Signal<String>,
    #[props(default)] art: Feldart,
    /// Id des Elements (für Skripte wie die Schreibmarke im Formelfeld); leer: keine.
    #[props(default, into)]
    id: String,
    #[props(default, into)] class: String,
    #[props(default, into)] platzhalter: String,
    #[props(default, into)] titel: String,
    /// Id einer `datalist` mit Vorschlägen.
    #[props(default, into)]
    liste: String,
    #[props(default)] groesse: Option<u32>,
    #[props(default)] gesperrt: bool,
    /// Beim Einhängen den Fokus nehmen.
    #[props(default)]
    fokus: bool,
    /// Nach jeder Eingabe, mit dem neuen Text (`wert` ist dann schon gesetzt).
    oneingabe: Option<EventHandler<String>>,
    /// Feld verlassen oder Eingabe bestätigt (das `change` des Browsers).
    onchange: Option<EventHandler<()>>,
    onkeydown: Option<EventHandler<KeyboardEvent>>,
    onblur: Option<EventHandler<()>>,
    ondoubleclick: Option<EventHandler<MouseEvent>>,
    onmounted: Option<EventHandler<MountedEvent>>,
) -> Element {
    let attribute = Feldattribute {
        art,
        id,
        class,
        platzhalter,
        titel,
        liste,
        groesse,
        gesperrt,
        fokus,
    };
    let kern = use_hook(|| Feldkern {
        stand: CopyValue::new(Feldstand::neu(&wert.peek())),
        attribute: CopyValue::new(attribute.clone()),
        rueckrufe: CopyValue::new(Rueckrufe::default()),
    });
    let mut rueckrufe = kern.rueckrufe;
    rueckrufe.set(Rueckrufe {
        oneingabe,
        onchange,
        onkeydown,
        onblur,
        ondoubleclick,
        onmounted,
    });
    // Liest `wert` reaktiv: Ändert er sich, zeichnet DIESES Bauteil neu, das Element nur bei
    // einer Änderung von außen.
    let w = wert.read();
    let mut stand = kern.stand;
    let mut s = stand.write();
    let mut gemerkt = kern.attribute;
    if *gemerkt.peek() != attribute {
        gemerkt.set(attribute.clone());
        s.attribute_geaendert();
    }
    s.abgleich(&w);
    let anfang = s.anfang().to_owned();
    let generation = s.generation();
    drop(s);
    drop(w);
    rsx! {
        Feldelement { wert, kern, anfang, generation, attribute }
    }
}

/// Das Element selbst. Liest kein Signal: Es zeichnet nur neu, wenn sich seine Eigenschaften
/// ändern (Text von außen, Generation, Attribute).
#[component]
fn Feldelement(
    wert: Signal<String>,
    kern: Feldkern,
    anfang: String,
    generation: u64,
    attribute: Feldattribute,
) -> Element {
    let _ = generation;
    let r = move || *kern.rueckrufe.peek();
    let fokus = attribute.fokus;
    let eingabe = move |e: FormEvent| {
        let text = e.value();
        let mut stand = kern.stand;
        stand.write().gemeldet(&text);
        if *wert.peek() != text {
            wert.set(text.clone());
        }
        if let Some(h) = r().oneingabe {
            h.call(text);
        }
    };
    let eingehaengt = move |e: MountedEvent| {
        if let Some(h) = r().onmounted {
            h.call(e.clone());
        }
        async move {
            if fokus {
                let _ = e.data().set_focus(true).await;
            }
        }
    };
    let taste = move |e: KeyboardEvent| {
        im_feld(&e);
        if let Some(h) = r().onkeydown {
            h.call(e);
        }
    };
    let verlassen = move |_| {
        if let Some(h) = r().onblur {
            h.call(());
        }
    };
    let Feldattribute {
        art,
        id,
        class,
        platzhalter,
        titel,
        liste,
        groesse,
        gesperrt,
        ..
    } = attribute;
    match art {
        Feldart::Mehrzeilig(zeilen) => rsx! {
            textarea { id: (!id.is_empty()).then_some(id), class: "{class}", rows: "{zeilen}", value: "{anfang}",
                placeholder: "{platzhalter}", title: "{titel}", disabled: gesperrt, spellcheck: "false",
                onmounted: eingehaengt,
                oninput: eingabe,
                onchange: move |_| {
                    if let Some(h) = r().onchange {
                        h.call(());
                    }
                },
                onkeydown: taste,
                onblur: verlassen,
            }
        },
        Feldart::Text | Feldart::Suche => rsx! {
            input { r#type: if art == Feldart::Suche { "search" } else { "text" },
                id: (!id.is_empty()).then_some(id),
                class: "{class}", value: "{anfang}",
                placeholder: "{platzhalter}", title: "{titel}",
                list: (!liste.is_empty()).then_some(liste),
                size: groesse.map(|g| g.to_string()), disabled: gesperrt,
                autocomplete: "off", spellcheck: "false",
                onmounted: eingehaengt,
                oninput: eingabe,
                onchange: move |_| {
                    if let Some(h) = r().onchange {
                        h.call(());
                    }
                },
                onkeydown: taste,
                onblur: verlassen,
                ondoubleclick: move |e| {
                    if let Some(h) = r().ondoubleclick {
                        h.call(e);
                    }
                },
            }
        },
    }
}

/// Feld für einen Wert, der aus den Daten kommt und erst beim Verlassen oder mit Eingabe
/// zurückgeht (etwa eine Zahl in einer Tabelle). Hält den getippten Text selbst; ändert sich
/// `text` (neue Daten), zeigt das Feld ihn. `onwert` bekommt den Text bei `change`.
/// Lehnen die Eltern den Wert ab und bleibt `text` gleich, zeigt das Feld weiter den getippten
/// Text (der Fehler steht in der Rückmeldung); Esc oder neue Daten setzen es zurück.
#[component]
pub fn Wertfeld(
    text: String,
    onwert: EventHandler<String>,
    #[props(default, into)] class: String,
    #[props(default, into)] platzhalter: String,
    #[props(default, into)] titel: String,
    #[props(default)] groesse: Option<u32>,
    #[props(default)] gesperrt: bool,
    onkeydown: Option<EventHandler<KeyboardEvent>>,
) -> Element {
    let mut wert = use_signal(|| text.clone());
    let alt = text.clone();
    use_effect(use_reactive!(|text| wert.set(text)));
    rsx! {
        Eingabefeld { wert, class, platzhalter, titel, groesse, gesperrt,
            onchange: move |()| onwert.call(wert.peek().clone()),
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Escape {
                    wert.set(alt.clone());
                }
                if let Some(h) = onkeydown {
                    h.call(e);
                }
            },
        }
    }
}

/// Feld zum Umbenennen an Ort und Stelle: beginnt mit `text`, hat sofort den Fokus. Eingabe
/// ruft `onfertig` mit dem getippten Text, Esc oder Verlassen `onabbruch`.
#[component]
pub fn Umbenennfeld(
    text: String,
    onfertig: EventHandler<String>,
    onabbruch: EventHandler<()>,
    #[props(default, into)] class: String,
) -> Element {
    let wert = use_signal(|| text.clone());
    rsx! {
        Eingabefeld { wert, class, fokus: true,
            onkeydown: move |e: KeyboardEvent| match e.key() {
                Key::Enter => {
                    e.prevent_default();
                    onfertig.call(wert.peek().clone());
                }
                Key::Escape => onabbruch.call(()),
                _ => {}
            },
            onblur: move |()| onabbruch.call(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tippen_baut_nie_neu_auf() {
        let mut s = Feldstand::neu("");
        for t in ["G", "Gr", "Gre", "Gren"] {
            s.gemeldet(t);
            assert!(!s.abgleich(t));
        }
        assert_eq!(s.generation(), 0);
        assert_eq!(s.anfang(), "");
        // Ändern sich danach nur Attribute, bekommt das Element den gemeldeten Text.
        s.attribute_geaendert();
        assert_eq!(s.anfang(), "Gren");
    }

    #[test]
    fn verspaeteter_wert_der_eltern_baut_nicht_zurueck() {
        // Das Feld meldet schneller, als die Eltern neu zeichnen: Die Eltern sehen beim
        // Neuzeichnen schon den neuesten Text, nie einen älteren.
        let mut s = Feldstand::neu("");
        s.gemeldet("a");
        s.gemeldet("ab");
        assert!(!s.abgleich("ab"));
    }

    #[test]
    fn wert_von_aussen_baut_neu_auf() {
        let mut s = Feldstand::neu("alt");
        s.gemeldet("altx");
        // Gleich dem alten `anfang`, trotzdem von außen: neue Generation.
        assert!(s.abgleich("alt"));
        assert_eq!(s.anfang(), "alt");
        assert_eq!(s.generation(), 1);
        // Danach wieder Tippen: kein Neuaufbau.
        s.gemeldet("alt1");
        assert!(!s.abgleich("alt1"));
        assert_eq!(s.generation(), 1);
    }
}
