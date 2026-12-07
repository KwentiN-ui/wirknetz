//! Bearbeiten im Bild (GUI Scheibe 2): Befehle an den Server, Rückgängig und Wiederholen,
//! die Rückmeldung und das Formular für eine neue Größe.
//!
//! Jede Geste im Bild wird ein typisierter Befehl ([`protokoll::Befehl`]); der Server lässt
//! ihn den Kern am Text ausführen und speichert nur, wenn kein Fehler entsteht. Der Browser
//! setzt keinen Modelltext zusammen. Rückgängig setzt die geänderten Dateien auf ihren
//! vorigen Text zurück, solange niemand sie inzwischen anders geändert hat.

use leptos::prelude::*;
use protokoll::{
    Aenderung, Art, Befehl, BefehlAnfrage, Befehlsergebnis, Ebenenwahl, Groessenangaben,
};

use crate::api;
use crate::ebenenbild::Bildstand;
use crate::werkbank::Werkstand;

/// Rückmeldung nach einem Befehl, unten im Bild.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Nachricht {
    /// Der Satz.
    pub(crate) text: String,
    /// Abgelehnt oder gescheitert.
    pub(crate) fehler: bool,
}

/// Wie ein Befehl in die Geschichte eingeht.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Richtung {
    Neu,
    Zurueck,
    Vor,
}

/// Zustand des Bearbeitens einer Werkbank: Geschichte, laufender Befehl, Rückmeldung.
#[derive(Clone, Copy)]
pub(crate) struct Bearbeiten {
    werkstand: Werkstand,
    bildstand: Bildstand,
    zurueck: RwSignal<Vec<Vec<Aenderung>>>,
    vor: RwSignal<Vec<Vec<Aenderung>>>,
    /// Die letzte Rückmeldung.
    pub(crate) nachricht: RwSignal<Option<Nachricht>>,
    /// Ein Befehl läuft.
    pub(crate) laeuft: RwSignal<bool>,
    /// Was nach dem Befehl gewählt sein soll (`art:name`); das Bild übernimmt es in die
    /// Adresse und setzt es zurück.
    pub(crate) waehle: RwSignal<Option<String>>,
    /// Zählt abgelehnte Befehle; das Bild nimmt dann vorläufige Verschiebungen zurück.
    pub(crate) abgelehnt: RwSignal<u64>,
}

impl Bearbeiten {
    /// Legt den Zustand an und stellt ihn bereit.
    pub(crate) fn bereitstellen(werkstand: Werkstand, bildstand: Bildstand) -> Self {
        let b = Self {
            werkstand,
            bildstand,
            zurueck: RwSignal::new(Vec::new()),
            vor: RwSignal::new(Vec::new()),
            nachricht: RwSignal::new(None),
            laeuft: RwSignal::new(false),
            waehle: RwSignal::new(None),
            abgelehnt: RwSignal::new(0),
        };
        provide_context(b);
        b
    }

    /// Ob es etwas rückgängig zu machen gibt.
    pub(crate) fn kann_zurueck(self) -> bool {
        self.zurueck.with(|z| !z.is_empty())
    }

    /// Ob es etwas zu wiederholen gibt.
    pub(crate) fn kann_vor(self) -> bool {
        self.vor.with(|v| !v.is_empty())
    }

    /// Zeigt eine Rückmeldung; ein Fehler nimmt vorläufige Verschiebungen zurück.
    pub(crate) fn melde(self, text: impl Into<String>, fehler: bool) {
        self.nachricht.set(Some(Nachricht {
            text: text.into(),
            fehler,
        }));
        if fehler {
            self.abgelehnt.update(|n| *n += 1);
        }
    }

    /// Führt einen Befehl an der Ebene des gezeigten Bilds aus; `erledigt` ist die
    /// Rückmeldung bei Erfolg.
    pub(crate) fn fuehre(self, befehl: Befehl, erledigt: &str) {
        let Some(kopf) = self
            .bildstand
            .bild
            .with_untracked(|b| b.as_ref().map(|b| b.kopf.clone()))
        else {
            return;
        };
        self.sende(
            kopf.datei,
            kopf.ebene,
            befehl,
            Richtung::Neu,
            erledigt.to_owned(),
            0,
        );
    }

    /// Macht den letzten Befehl rückgängig.
    pub(crate) fn rueckgaengig(self) {
        let Some(letzte) = self.zurueck.try_update(Vec::pop).flatten() else {
            return;
        };
        self.zuruecksetzen(letzte, Richtung::Zurueck, "Rückgängig gemacht");
    }

    /// Wiederholt den zuletzt rückgängig gemachten Befehl.
    pub(crate) fn wiederholen(self) {
        let Some(letzte) = self.vor.try_update(Vec::pop).flatten() else {
            return;
        };
        self.zuruecksetzen(letzte, Richtung::Vor, "Wiederholt");
    }

    fn zuruecksetzen(self, aenderungen: Vec<Aenderung>, richtung: Richtung, text: &str) {
        let Some(datei) = aenderungen.first().map(|a| a.datei.clone()) else {
            return;
        };
        self.sende(
            datei,
            Ebenenwahl::Oberste,
            Befehl::Zuruecksetzen(aenderungen),
            richtung,
            text.to_owned(),
            0,
        );
    }

    fn sende(
        self,
        datei: protokoll::DateiPfad,
        ebene: Ebenenwahl,
        befehl: Befehl,
        richtung: Richtung,
        erledigt: String,
        versuch: u8,
    ) {
        if self.werkstand.entwurf.with_untracked(Option::is_some) {
            self.melde(
                "Der Code hat ungespeicherte Fehler: erst dort beheben oder den Entwurf verwerfen, dann im Bild weiterbauen.",
                true,
            );
            return;
        }
        let stand = self.werkstand.stand.get_untracked();
        self.laeuft.set(true);
        leptos::task::spawn_local(async move {
            let antwort = api::bild_befehl(BefehlAnfrage {
                datei: datei.clone(),
                ebene: ebene.clone(),
                stand,
                befehl: befehl.clone(),
            })
            .await;
            let _ = self.laeuft.try_set(false);
            match antwort {
                Ok(Ok(Befehlsergebnis::Gespeichert {
                    stand,
                    aenderungen,
                    waehle,
                    ..
                })) => {
                    match richtung {
                        Richtung::Neu => {
                            self.zurueck.update(|z| z.push(aenderungen));
                            self.vor.set(Vec::new());
                        }
                        Richtung::Zurueck => self.vor.update(|v| v.push(aenderungen)),
                        Richtung::Vor => self.zurueck.update(|z| z.push(aenderungen)),
                    }
                    self.werkstand.gesehen(stand);
                    if waehle.is_some() {
                        self.waehle.set(waehle);
                    }
                    self.melde(erledigt, false);
                }
                Ok(Ok(Befehlsergebnis::Veraltet { stand })) => {
                    self.werkstand.gesehen(stand);
                    if versuch == 0 {
                        self.sende(datei, ebene, befehl, richtung, erledigt, 1);
                    } else {
                        self.melde(
                            "Die Datei ändert sich gerade von außen; bitte gleich noch einmal.",
                            true,
                        );
                    }
                }
                Ok(Ok(Befehlsergebnis::Unveraendert)) => {
                    self.melde("Nichts zu ändern.", false);
                }
                Ok(Ok(Befehlsergebnis::Abgelehnt { grund, .. })) => self.melde(grund, true),
                Ok(Ok(Befehlsergebnis::NurLesen)) => {
                    self.melde("Der Server läuft nur lesend: nichts gespeichert.", true);
                }
                Ok(Err(f)) => self.melde(f.to_string(), true),
                Err(f) => self.melde(f.to_string(), true),
            }
        });
    }
}

/// Ob das Ereignis in einem Eingabefeld oder im Code-Editor spielt: Dann gehören Tasten
/// wie Entf und Strg+Z dorthin.
pub(crate) fn in_eingabe(ev: &web_sys::KeyboardEvent) -> bool {
    use web_sys::wasm_bindgen::JsCast as _;
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|e| {
            matches!(e.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                || e.closest("[contenteditable], .cm-editor, [data-wn-editor]")
                    .ok()
                    .flatten()
                    .is_some()
        })
}

/// Die Arten zur Wahl im Formular.
pub(crate) const ARTEN: [(Art, &str); 4] = [
    (Art::Folgt, "folgt aus dem Modell"),
    (Art::Waehlbar, "wählbar"),
    (Art::Abzudecken, "abzudecken"),
    (Art::Unsicher, "unsicher"),
];

/// Wert einer Art im Formular.
pub(crate) fn art_wert(a: Art) -> &'static str {
    match a {
        Art::Folgt => "folgt",
        Art::Waehlbar => "waehlbar",
        Art::Abzudecken => "abzudecken",
        Art::Unsicher => "unsicher",
    }
}

/// Art aus dem Wert im Formular.
pub(crate) fn art_aus(wert: &str) -> Art {
    match wert {
        "waehlbar" => Art::Waehlbar,
        "abzudecken" => Art::Abzudecken,
        "unsicher" => Art::Unsicher,
        _ => Art::Folgt,
    }
}

/// Wert eines Eingabefelds aus dem Ereignis.
fn feldwert(ev: &leptos::ev::Event) -> String {
    event_target_value(ev)
}

/// Formular für eine neue Größe an einem Ort im Bild: Beschreibung zuerst, dann
/// Formelzeichen und Einheit. Enter legt an, Esc bricht ab.
#[component]
pub(crate) fn NeueGroesse(
    /// Ort des Formulars im Feld, in Pixeln.
    links: f64,
    oben: f64,
    anlegen: Callback<Groessenangaben>,
    schliessen: Callback<()>,
) -> impl IntoView {
    let beschreibung = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let einheit = RwSignal::new(String::new());
    let art = RwSignal::new(Art::Folgt);
    let erstes = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(e) = erstes.get() {
            let _ = e.focus();
        }
    });
    let los = move || {
        anlegen.run(Groessenangaben {
            name: name.get_untracked(),
            einheit: einheit.get_untracked(),
            art: art.get_untracked(),
            bereich: String::new(),
            beschreibung: beschreibung.get_untracked(),
            anschluss: false,
        });
        schliessen.run(());
    };
    let taste = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Enter" => {
            ev.prevent_default();
            los();
        }
        "Escape" => {
            ev.prevent_default();
            schliessen.run(());
        }
        _ => {}
    };
    view! {
        <form
            class="neue-groesse"
            style=format!("left: {links:.0}px; top: {oben:.0}px;")
            on:submit=move |ev| { ev.prevent_default(); los(); }
            on:keydown=taste
            on:pointerdown=|ev| ev.stop_propagation()
            on:dblclick=|ev| ev.stop_propagation()
        >
            <strong>"Neue Größe"</strong>
            <label>"Beschreibung"
                <input type="text" node_ref=erstes data-neu="beschreibung" placeholder="etwa Leistung der Pumpe"
                    prop:value=move || beschreibung.get() on:input=move |ev| beschreibung.set(feldwert(&ev))/>
            </label>
            <div class="zeile">
                <label>"Zeichen"
                    <input type="text" data-neu="name" placeholder="x" size="6"
                        prop:value=move || name.get() on:input=move |ev| name.set(feldwert(&ev))/>
                </label>
                <label>"Einheit"
                    <input type="text" data-neu="einheit" placeholder="1" size="6"
                        prop:value=move || einheit.get() on:input=move |ev| einheit.set(feldwert(&ev))/>
                </label>
            </div>
            <label>"Art"
                <select data-neu="art" on:change=move |ev| art.set(art_aus(&feldwert(&ev)))>
                    {ARTEN.iter().map(|(a, t)| view! { <option value=art_wert(*a) selected=*a == Art::Folgt>{*t}</option> }).collect_view()}
                </select>
            </label>
            <div class="knoepfe">
                <button type="submit" data-neu="anlegen">"Anlegen"</button>
                <button type="button" on:click=move |_| schliessen.run(())>"Abbrechen"</button>
            </div>
        </form>
    }
}
