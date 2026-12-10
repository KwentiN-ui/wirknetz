//! Bearbeiten im Bild (GUI Scheibe 2): Befehle an den Server, Rückgängig und Wiederholen,
//! die Rückmeldung und das Formular für eine neue Größe.
//!
//! Jede Geste im Bild wird ein typisierter Befehl ([`protokoll::Befehl`]); der Server lässt
//! ihn den Kern am Text ausführen und speichert nur, wenn kein Fehler entsteht. Der Browser
//! setzt keinen Modelltext zusammen. Rückgängig setzt die geänderten Dateien auf ihren
//! vorigen Text zurück, solange niemand sie inzwischen anders geändert hat.

use leptos::prelude::*;
use protokoll::{
    Aenderung, Art, Befehl, BefehlAnfrage, Befehlsergebnis, Ebenenwahl, Folgevorschlag,
    Groessenangaben,
};

use crate::api;
use crate::ebenenbild::Bildstand;
use crate::werkbank::Werkstand;

/// Rückmeldung nach einem Befehl, unten im Bild.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Nachricht {
    /// Der Satz.
    pub(crate) text: String,
    /// Abgelehnt oder gescheitert.
    pub(crate) fehler: bool,
    /// Befehle, die das Hindernis beheben, als Knöpfe.
    pub(crate) vorschlaege: Vec<Folgevorschlag>,
    /// Zählt die Nachrichten: Eine Erfolgsmeldung verschwindet nach einigen Sekunden,
    /// wenn keine neuere kam.
    pub(crate) nr: u32,
}

/// Rückmeldung nach „Zu Baustein machen“.
pub(crate) const ZU_BAUSTEIN: &str = "Zu Baustein gemacht (Strg+Z holt alles zurück)";

/// Rückmeldung nach „Auflösen“.
pub(crate) const AUFGELOEST: &str = "Aufgelöst (Strg+Z holt das Teil zurück)";

/// Ein Befehl, der erst eine Vorschau zeigt (Zusammenfassen, Auflösen): was geschähe und
/// der Befehl selbst, bis er ausgeführt oder verworfen ist.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Vorschau {
    datei: protokoll::DateiPfad,
    ebene: Ebenenwahl,
    /// Der Befehl.
    pub(crate) befehl: Befehl,
    /// Was der Server dazu sagt.
    pub(crate) text: String,
    /// Der Name, den der Server für ein leeres Namensfeld gewählt hat.
    pub(crate) name: Option<String>,
    /// Die Rückmeldung nach dem Ausführen.
    erledigt: String,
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
    /// Elemente, die eine Ablehnung nennt (etwa die Blöcke, die eine Größe benutzen):
    /// das Bild hebt sie hervor.
    pub(crate) zeige: RwSignal<Vec<String>>,
    /// Die Mehrfachwahl im Bild (`art:name`), für die Eigenschaften.
    pub(crate) mehrfach: RwSignal<Vec<String>>,
    /// Eine fehlende Größe soll angelegt werden: ihr Zeichen und die Befehle, die danach
    /// laufen (im selben Schritt). Das Bild zeigt dafür das Formular.
    pub(crate) anlegen_dann: RwSignal<Option<(String, Vec<Befehl>)>>,
    /// Zählt abgelehnte Befehle; das Bild nimmt dann vorläufige Verschiebungen zurück.
    pub(crate) abgelehnt: RwSignal<u64>,
    /// Ein Befehl wartet nach seiner Vorschau auf Ja oder Nein.
    pub(crate) vorschau: RwSignal<Option<Vorschau>>,
    /// Werkstatt des Symbols und Freilegen nach einem Befehl.
    pub(crate) neben: RwSignal<Neben>,
}

/// Was neben dem Bild offen ist oder ansteht.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Neben {
    /// Die Werkstatt für das Symbol des Bausteins ist offen.
    pub(crate) symbol_offen: bool,
    /// Ein neues Element (`art:name`), das nicht auf anderen liegen soll: Das nächste Bild
    /// rückt es frei.
    pub(crate) frei_legen: Option<String>,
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
            zeige: RwSignal::new(Vec::new()),
            mehrfach: RwSignal::new(Vec::new()),
            anlegen_dann: RwSignal::new(None),
            abgelehnt: RwSignal::new(0),
            vorschau: RwSignal::new(None),
            neben: RwSignal::new(Neben::default()),
        };
        provide_context(b);
        b
    }

    /// Ob das Bild die Ebene eines Bausteins zeigt.
    pub(crate) fn im_baustein(self) -> bool {
        self.bildstand.bild.with_untracked(|b| {
            b.as_ref()
                .is_some_and(|b| matches!(b.kopf.ebene, Ebenenwahl::Baustein(_)))
        })
    }

    /// Wie [`Self::im_baustein`], aber gebunden: folgt dem Bild, wenn es erst später kommt.
    pub(crate) fn im_baustein_gebunden(self) -> bool {
        self.bildstand.bild.with(|b| {
            b.as_ref()
                .is_some_and(|b| matches!(b.kopf.ebene, Ebenenwahl::Baustein(_)))
        })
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
        self.melde_mit(text, fehler, Vec::new());
    }

    fn melde_mit(self, text: impl Into<String>, fehler: bool, vorschlaege: Vec<Folgevorschlag>) {
        let lang = !vorschlaege.is_empty();
        // `try_`: Eine Antwort oder ein Zeitgeber kann nach einem Seitenwechsel kommen, wenn
        // diese Werkbank schon abgebaut ist.
        let Some(nr) = self
            .nachricht
            .try_with_untracked(|n| n.as_ref().map_or(0, |n| n.nr.wrapping_add(1)))
        else {
            return;
        };
        let _ = self.nachricht.try_set(Some(Nachricht {
            text: text.into(),
            fehler,
            vorschlaege,
            nr,
        }));
        if fehler {
            let _ = self.abgelehnt.try_update(|n| *n += 1);
        } else {
            let nachricht = self.nachricht;
            set_timeout(
                move || {
                    if nachricht.try_with_untracked(|n| n.as_ref().is_some_and(|n| n.nr == nr))
                        == Some(true)
                    {
                        let _ = nachricht.try_set(None);
                    }
                },
                // Mit Angeboten bleibt die Nachricht länger stehen.
                std::time::Duration::from_secs(if lang { 15 } else { 6 }),
            );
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

    /// Führt einen Befehl an der obersten Ebene der Datei `datei` aus (etwa aus dem Gitter
    /// der Punkte, das kein Bild braucht).
    pub(crate) fn fuehre_in(self, datei: protokoll::DateiPfad, befehl: Befehl, erledigt: &str) {
        self.sende(
            datei,
            Ebenenwahl::Oberste,
            befehl,
            Richtung::Neu,
            erledigt.to_owned(),
            0,
        );
    }

    /// Fragt den Server, was `befehl` an der Ebene des Bilds täte, ohne zu speichern, und
    /// zeigt es als Vorschau mit Ja und Nein. Eine Ablehnung kommt als Rückmeldung.
    pub(crate) fn pruefe(self, befehl: Befehl, erledigt: &str) {
        let Some(kopf) = self
            .bildstand
            .bild
            .with_untracked(|b| b.as_ref().map(|b| b.kopf.clone()))
        else {
            return;
        };
        if self.werkstand.entwurf.with_untracked(Option::is_some) {
            self.melde(
                t!("Der Code hat ungespeicherte Fehler: erst dort beheben oder den Entwurf verwerfen, dann im Bild weiterbauen.", "The code has unsaved errors: fix them there or discard the draft first, then keep building in the picture."),
                true,
            );
            return;
        }
        let stand = self.werkstand.stand.get_untracked();
        let erledigt = erledigt.to_owned();
        self.nachricht.set(None);
        self.laeuft.set(true);
        leptos::task::spawn_local(async move {
            let antwort = api::bild_befehl(BefehlAnfrage {
                datei: kopf.datei.clone(),
                ebene: kopf.ebene.clone(),
                stand,
                befehl: befehl.clone(),
                nur_vorschau: true,
            })
            .await;
            let _ = self.laeuft.try_set(false);
            match antwort {
                Ok(Ok(Befehlsergebnis::Vorschau { hinweis, name, .. })) => {
                    let _ = self.vorschau.try_set(Some(Vorschau {
                        datei: kopf.datei,
                        ebene: kopf.ebene,
                        befehl,
                        text: hinweis,
                        name,
                        erledigt,
                    }));
                }
                Ok(Ok(Befehlsergebnis::Abgelehnt {
                    grund,
                    vorschlaege,
                    zeige,
                    ..
                })) => {
                    let _ = self.vorschau.try_set(None);
                    let _ = self.zeige.try_set(zeige);
                    self.melde_mit(grund, true, vorschlaege);
                }
                Ok(Ok(Befehlsergebnis::Unveraendert)) => {
                    self.melde(t!("Nichts zu ändern.", "Nothing to change."), false);
                }
                Ok(Ok(Befehlsergebnis::Veraltet { stand })) => {
                    self.werkstand.gesehen(stand);
                    self.melde(
                        t!(
                            "Das Bild war nicht mehr aktuell; bitte noch einmal.",
                            "The picture was out of date; please try again."
                        ),
                        true,
                    );
                }
                Ok(Ok(Befehlsergebnis::NurLesen)) => {
                    self.melde(
                        t!(
                            "Der Server läuft nur lesend: nichts gespeichert.",
                            "The server is read-only: nothing saved."
                        ),
                        true,
                    );
                }
                Ok(Ok(Befehlsergebnis::Gespeichert { .. })) => {}
                Ok(Err(f)) => self.melde(f.to_string(), true),
                Err(f) => self.melde(f.to_string(), true),
            }
        });
    }

    /// Führt den Befehl der Vorschau aus, mit `befehl` statt des gezeigten, wenn gegeben
    /// (etwa mit einem anderen Namen).
    pub(crate) fn vorschau_ausfuehren(self) {
        let Some(v) = self.vorschau.try_update(Option::take).flatten() else {
            return;
        };
        self.sende(v.datei, v.ebene, v.befehl, Richtung::Neu, v.erledigt, 0);
    }

    /// Führt einen Befehl an der Ebene des Bausteins `baustein` aus (etwa: eine Größe zum
    /// Anschluss machen, während das Bild ein Teil zeigt). Seine Datei steht in der Liste
    /// der einsetzbaren Bausteine des Bilds; sonst ist es die Datei des Bilds.
    pub(crate) fn fuehre_im_baustein(self, baustein: &str, befehl: Befehl, erledigt: &str) {
        let Some(kopf) = self
            .bildstand
            .bild
            .with_untracked(|b| b.as_ref().map(|b| b.kopf.clone()))
        else {
            return;
        };
        let datei = kopf
            .einsetzbar
            .iter()
            .find(|w| w.name.als_str() == baustein)
            .and_then(|w| w.aus.clone())
            .unwrap_or(kopf.datei);
        self.sende(
            datei,
            Ebenenwahl::Baustein(protokoll::BausteinName::neu(baustein)),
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
        self.zuruecksetzen(
            letzte,
            Richtung::Zurueck,
            t!("Rückgängig gemacht", "Undone"),
        );
    }

    /// Wiederholt den zuletzt rückgängig gemachten Befehl.
    pub(crate) fn wiederholen(self) {
        let Some(letzte) = self.vor.try_update(Vec::pop).flatten() else {
            return;
        };
        self.zuruecksetzen(letzte, Richtung::Vor, t!("Wiederholt", "Redone"));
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
                t!("Der Code hat ungespeicherte Fehler: erst dort beheben oder den Entwurf verwerfen, dann im Bild weiterbauen.", "The code has unsaved errors: fix them there or discard the draft first, then keep building in the picture."),
                true,
            );
            return;
        }
        let stand = self.werkstand.stand.get_untracked();
        // Eine alte Ablehnung gilt nicht mehr, sobald etwas Neues versucht wird.
        if self
            .nachricht
            .with_untracked(|n| n.as_ref().is_some_and(|n| n.fehler))
        {
            self.nachricht.set(None);
        }
        self.zeige.set(Vec::new());
        self.laeuft.set(true);
        leptos::task::spawn_local(async move {
            let antwort = api::bild_befehl(BefehlAnfrage {
                datei: datei.clone(),
                ebene: ebene.clone(),
                stand,
                befehl: befehl.clone(),
                nur_vorschau: false,
            })
            .await;
            // Die Seite kann inzwischen gewechselt haben (etwa „als Start“ nach Fragen).
            if self.laeuft.try_set(false).is_some() {
                return;
            }
            match antwort {
                Ok(Ok(Befehlsergebnis::Gespeichert {
                    stand,
                    aenderungen,
                    waehle,
                    nachsatz,
                    ..
                })) => {
                    let protokoll::Nachsatz { hinweis, angebote } = *nachsatz;
                    match richtung {
                        Richtung::Neu => {
                            self.zurueck.update(|z| z.push(aenderungen));
                            self.vor.set(Vec::new());
                        }
                        Richtung::Zurueck => self.vor.update(|v| v.push(aenderungen)),
                        Richtung::Vor => self.zurueck.update(|z| z.push(aenderungen)),
                    }
                    if matches!(befehl, Befehl::Zusammenfassen { .. }) {
                        let w = waehle.clone();
                        self.neben.update(|n| n.frei_legen = w);
                    }
                    self.werkstand.gesehen(stand);
                    if waehle.is_some() {
                        self.waehle.set(waehle);
                    }
                    let text = if hinweis.is_empty() {
                        erledigt
                    } else {
                        let erledigt = erledigt.trim_end_matches('.');
                        format!("{erledigt}. {hinweis}")
                    };
                    self.melde_mit(text, false, angebote);
                }
                Ok(Ok(Befehlsergebnis::Veraltet { stand })) => {
                    self.werkstand.gesehen(stand);
                    if versuch == 0 {
                        self.sende(datei, ebene, befehl, richtung, erledigt, 1);
                    } else {
                        self.melde(
                            t!("Die Datei ändert sich gerade von außen; bitte gleich noch einmal.", "The file is being changed from outside; please try again in a moment."),
                            true,
                        );
                    }
                }
                Ok(Ok(Befehlsergebnis::Unveraendert)) => {
                    self.melde(t!("Nichts zu ändern.", "Nothing to change."), false);
                }
                Ok(Ok(Befehlsergebnis::Abgelehnt {
                    grund,
                    vorschlaege,
                    zeige,
                    ..
                })) => {
                    let _ = self.zeige.try_set(zeige);
                    self.melde_mit(grund, true, vorschlaege);
                }
                Ok(Ok(Befehlsergebnis::NurLesen)) => {
                    self.melde(
                        t!(
                            "Der Server läuft nur lesend: nichts gespeichert.",
                            "The server is read-only: nothing saved."
                        ),
                        true,
                    );
                }
                Ok(Ok(Befehlsergebnis::Vorschau { .. })) => {}
                Ok(Err(f)) => self.melde(f.to_string(), true),
                Err(f) => self.melde(f.to_string(), true),
            }
        });
    }
}

/// Ein Vorschlag „Größe x anlegen“ (zuerst `GroesseAnlegen` ohne Einheit und
/// Beschreibung): das Zeichen und die Befehle danach. Solche Vorschläge öffnen das
/// Formular, statt eine Größe ohne Angaben anzulegen.
pub(crate) fn anlegen_vorschlag(befehl: &Befehl) -> Option<(String, Vec<Befehl>)> {
    let Befehl::Mehrere(v) = befehl else {
        return None;
    };
    let (Befehl::GroesseAnlegen { angaben, .. }, rest) = v.split_first()? else {
        return None;
    };
    (angaben.einheit.is_empty() && angaben.beschreibung.is_empty())
        .then(|| (angaben.name.clone(), rest.to_vec()))
}

/// Ob das Ereignis in einem Eingabefeld oder im Code-Editor spielt: Dann gehören Tasten
/// wie Entf und Strg+Z dorthin.
pub(crate) fn in_eingabe(ev: &web_sys::KeyboardEvent) -> bool {
    use web_sys::wasm_bindgen::JsCast as _;
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|e| {
            // Ein Ankreuzfeld nimmt keine Tasten wie Strg+Z: Sie gelten dem Bild.
            let ankreuz = matches!(
                e.get_attribute("type").as_deref(),
                Some("checkbox" | "radio")
            );
            (matches!(e.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT") && !ankreuz)
                || e.closest("[contenteditable], .cm-editor, [data-wn-editor]")
                    .ok()
                    .flatten()
                    .is_some()
        })
}

/// Die Arten zur Wahl im Formular.
pub(crate) fn arten() -> [(Art, &'static str); 4] {
    [
        (
            Art::Folgt,
            t!("folgt aus dem Modell", "follows from the model"),
        ),
        (Art::Waehlbar, t!("wählbar", "design")),
        (Art::Abzudecken, t!("abzudecken", "demand")),
        (Art::Unsicher, t!("unsicher", "uncertain")),
    ]
}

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
    /// Vorgegebenes Formelzeichen (etwa aus einer Formel, in der es fehlt).
    #[prop(optional)]
    zeichen: Option<String>,
) -> impl IntoView {
    let beschreibung = RwSignal::new(String::new());
    let name = RwSignal::new(zeichen.unwrap_or_default());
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
            <strong>{t!("Neue Größe", "New quantity")}</strong>
            <label>{t!("Beschreibung", "Description")}
                <input type="text" node_ref=erstes data-neu="beschreibung" placeholder="etwa Leistung der Pumpe"
                    prop:value=move || beschreibung.get() on:input=move |ev| beschreibung.set(feldwert(&ev))/>
            </label>
            <div class="zeile">
                <label>{t!("Zeichen", "Symbol")}
                    <input type="text" data-neu="name" placeholder="x" size="6"
                        prop:value=move || name.get() on:input=move |ev| name.set(feldwert(&ev))/>
                </label>
                <label>{t!("Einheit", "Unit")}
                    <input type="text" data-neu="einheit" placeholder="1" size="6"
                        prop:value=move || einheit.get() on:input=move |ev| einheit.set(feldwert(&ev))/>
                </label>
            </div>
            <label>{t!("Art", "Kind")}
                <select data-neu="art" on:change=move |ev| art.set(art_aus(&feldwert(&ev)))>
                    {arten().into_iter().map(|(a, t)| view! { <option value=art_wert(a) selected=a == Art::Folgt>{t}</option> }).collect_view()}
                </select>
            </label>
            <div class="knoepfe">
                <button type="submit" data-neu="anlegen">{t!("Anlegen", "Create")}</button>
                <button type="button" on:click=move |_| schliessen.run(())>{t!("Abbrechen", "Cancel")}</button>
            </div>
        </form>
    }
}

/// Wahl eines Bausteins für ein neues Teil an einem Ort im Bild: Suchfeld, darunter die
/// einsetzbaren Bausteine mit ihren Anschlüssen. Enter nimmt den ersten Treffer, Esc
/// bricht ab.
#[component]
pub(crate) fn TeilWahl(
    /// Ort des Formulars im Feld, in Pixeln.
    links: f64,
    oben: f64,
    /// Die einsetzbaren Bausteine.
    bausteine: Vec<protokoll::Bausteinwahl>,
    /// Gewählt: der Baustein und ob gleichnamige Größen übergeben werden.
    waehle: Callback<(String, bool)>,
    schliessen: Callback<()>,
) -> impl IntoView {
    let suche = RwSignal::new(String::new());
    let gleichnamige = RwSignal::new(true);
    let erstes = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(e) = erstes.get() {
            let _ = e.focus();
        }
    });
    let bausteine = StoredValue::new(bausteine);
    let treffer = move || {
        let s = suche.get().trim().to_lowercase();
        bausteine.with_value(|b| {
            b.iter()
                .filter(|w| s.is_empty() || w.name.als_str().to_lowercase().contains(&s))
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    let nimm = move |name: String| {
        waehle.run((name, gleichnamige.get_untracked()));
        schliessen.run(());
    };
    let taste = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Enter" => {
            ev.prevent_default();
            if let Some(w) = treffer().first() {
                nimm(w.name.to_string());
            }
        }
        "Escape" => {
            ev.prevent_default();
            schliessen.run(());
        }
        _ => {}
    };
    let leer = bausteine.with_value(Vec::is_empty);
    view! {
        <form
            class="neue-groesse teil-wahl-form"
            style=format!("left: {links:.0}px; top: {oben:.0}px;")
            on:submit=move |ev| ev.prevent_default()
            on:keydown=taste
            on:pointerdown=|ev| ev.stop_propagation()
            on:dblclick=|ev| ev.stop_propagation()
        >
            <strong>{t!("Neues Teil", "New part")}</strong>
            {if leer {
                view! { <p class="rest">{t!("Kein Baustein zum Einsetzen. Einen Baustein schreibt man im Code (baustein Name … ende) oder holt ihn mit nutze aus einer Bibliothek.", "No component to insert. A component is written in code (component Name … end) or brought in from a library with use.")}</p> }.into_any()
            } else {
                view! {
                    <input type="text" node_ref=erstes data-neu="baustein-suche" placeholder="Baustein suchen"
                        prop:value=move || suche.get() on:input=move |ev| suche.set(feldwert(&ev))/>
                    <ul class="baustein-liste">
                        {move || treffer().into_iter().map(|w| {
                            let name = w.name.to_string();
                            let anschluesse = if w.anschluesse.is_empty() {
                                t!("keine Anschlüsse", "no ports").to_owned()
                            } else {
                                w.anschluesse.join(", ")
                            };
                            let aus = w.aus.as_ref().map(|d| t!(format!(" · aus {d}"), format!(" · from {d}")));
                            let klick = {
                                let name = name.clone();
                                move |_| nimm(name.clone())
                            };
                            view! {
                                <li>
                                    <button type="button" data-baustein=name.clone() on:click=klick>
                                        <span class="name">{name.clone()}</span>
                                        <span class="rest">{anschluesse}{aus}</span>
                                    </button>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <label class="gleichnamig" title=t!("Jeden Anschluss gleich der Größe gleichen Namens auf dieser Ebene setzen (Übergabe).", "Set every port equal to the quantity of the same name on this level (hand-over).")>
                        <input type="checkbox" data-neu="gleichnamige" prop:checked=move || gleichnamige.get() on:change=move |ev| gleichnamige.set(event_target_checked(&ev))/>
                        {t!(" Anschlüsse mit gleichnamigen Größen verbinden", " Connect ports with quantities of the same name")}
                    </label>
                }.into_any()
            }}
            <div class="knoepfe">
                <button type="button" on:click=move |_| schliessen.run(())>{t!("Abbrechen", "Cancel")}</button>
            </div>
        </form>
    }
}
