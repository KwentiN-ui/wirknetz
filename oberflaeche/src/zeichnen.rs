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
    Groessenangaben, Laufrolle,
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
pub(crate) fn zu_baustein() -> &'static str {
    t!(
        "Zu Baustein gemacht: an Stelle der Auswahl steht ein Teil; Doppelklick öffnet seinen Baustein (Strg+Z holt alles zurück)",
        "Made into a component: a part stands in place of the selection; double-click opens its component (Ctrl+Z brings everything back)"
    )
}

/// Rückmeldung nach „Auflösen“.
pub(crate) fn aufgeloest() -> &'static str {
    t!(
        "Aufgelöst (Strg+Z holt das Teil zurück)",
        "Dissolved (Ctrl+Z brings the part back)"
    )
}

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
    /// Ein Startwert wird angelegt: der Wert, den seine neue Größe in der Frage bekommen
    /// soll; nach dem Speichern `name:wert` für die Adresse (Name vom Server).
    pub(crate) startwert: Option<String>,
    /// Nach dem Speichern eines Startwerts: `name:wert`, den die Ebene als bekannt in die
    /// Adresse schreibt.
    pub(crate) startwert_bekannt: Option<String>,
}

impl Bearbeiten {
    /// Nach dem Speichern eines Startwerts: `name:wert` für die Adresse, mit dem Namen,
    /// den der Server gewählt hat.
    fn nach_startwert(self, befehl: &Befehl, waehle: Option<&str>) {
        if !matches!(befehl, Befehl::StartwertAnlegen { .. }) {
            return;
        }
        let name = waehle
            .and_then(|w| w.strip_prefix("groesse:"))
            .map(str::to_owned);
        self.neben.update(|n| {
            let wert = n.startwert.take();
            n.startwert_bekannt = name.zip(wert).map(|(g, w)| format!("{g}:{w}"));
        });
    }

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
                    self.neben.update(|n| n.startwert = None);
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
                    self.nach_startwert(&befehl, waehle.as_deref());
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

/// Was eine Größe ist, als Wert im Formular: `""` eine Zahl, [`LAUF_WERT`] eine
/// Laufgröße (Domain), sonst der Name der Laufgröße, über der sie verläuft.
pub(crate) const LAUF_WERT: &str = "@lauf";

/// Der Wert der Rolle im Formular.
pub(crate) fn rolle_wert(r: &Laufrolle) -> String {
    match r {
        Laufrolle::Keine => String::new(),
        Laufrolle::Laufgroesse { .. } => LAUF_WERT.to_owned(),
        Laufrolle::Verlauf { lauf } => lauf.clone(),
    }
}

/// Die Rolle aus dem Wert im Formular und den Grenzen.
pub(crate) fn rolle_aus(wert: &str, von: &str, bis: &str) -> Laufrolle {
    match wert {
        "" => Laufrolle::Keine,
        LAUF_WERT => Laufrolle::Laufgroesse {
            von: von.trim().to_owned(),
            bis: bis.trim().to_owned(),
        },
        lauf => Laufrolle::Verlauf {
            lauf: lauf.to_owned(),
        },
    }
}

/// Auswahl „Was ist die Größe?“: eine Zahl, eine Laufgröße (Domain) oder ein Verlauf über
/// einer der Laufgrößen `laeufe`. `selbst` ist der Name der Größe (nicht über sich selbst).
pub(crate) fn rollen_optionen(
    laeufe: &[String],
    selbst: &str,
    gewaehlt: &str,
) -> impl IntoView + use<> {
    let mut optionen = vec![
        (String::new(), t!("eine Zahl", "a number").to_owned()),
        (
            LAUF_WERT.to_owned(),
            t!(
                "Laufgröße (Domain), z. B. Zeit t oder Ort x",
                "domain, e.g. time t or position x"
            )
            .to_owned(),
        ),
    ];
    optionen.extend(laeufe.iter().filter(|l| l.as_str() != selbst).map(|l| {
        (
            l.clone(),
            t!(format!("Verlauf über {l}"), format!("field over {l}")),
        )
    }));
    let gewaehlt = gewaehlt.to_owned();
    optionen
        .into_iter()
        .map(|(w, t)| {
            let an = w == gewaehlt;
            view! { <option value=w selected=an>{t}</option> }
        })
        .collect_view()
}

/// Ein Satz unter der Auswahl der Rolle: was eine Laufgröße oder ein Verlauf im Modell
/// tut und wie man ihn benutzt.
pub(crate) fn rollen_hinweis(wert: &str, name: &str) -> Option<String> {
    let n = if name.trim().is_empty() {
        "x"
    } else {
        name.trim()
    };
    match wert {
        "" => None,
        LAUF_WERT => Some(t!(
            format!(
                "Über {n} laufen Verläufe, zwischen den Grenzen. Danach eine Größe als „Verlauf über {n}“ anlegen."
            ),
            format!(
                "Fields run over {n}, between the bounds. Then create a quantity as “field over {n}”."
            )
        )),
        lauf => Some(t!(
            format!(
                "Ein Verlauf hat an jeder Stelle von {lauf} einen Wert. In Formeln: der({n}) ist die Ableitung nach {lauf}, {n}(0) der Wert am Anfang, max({n}) der größte."
            ),
            format!(
                "A field has a value at every point of {lauf}. In formulas: der({n}) is the derivative with respect to {lauf}, {n}(0) the value at the start, max({n}) the largest."
            )
        )),
    }
}

/// Wert eines Eingabefelds aus dem Ereignis.
fn feldwert(ev: &leptos::ev::Event) -> String {
    event_target_value(ev)
}

/// Formular für eine neue Größe an einem Ort im Bild: Beschreibung zuerst, dann
/// Formelzeichen und Einheit. Enter legt an, Esc bricht ab.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "ein Formular: Felder, Rolle, Grenzen und Hinweis nebeneinander lesbar"
)]
pub(crate) fn NeueGroesse(
    /// Ort des Formulars im Feld, in Pixeln.
    links: f64,
    oben: f64,
    anlegen: Callback<Groessenangaben>,
    schliessen: Callback<()>,
    /// Vorgegebenes Formelzeichen (etwa aus einer Formel, in der es fehlt).
    #[prop(optional)]
    zeichen: Option<String>,
    /// Als Laufgröße (Domain) beginnen.
    #[prop(optional)]
    als_lauf: bool,
) -> impl IntoView {
    let beschreibung = RwSignal::new(String::new());
    let name = RwSignal::new(zeichen.unwrap_or_default());
    let einheit = RwSignal::new(String::new());
    let art = RwSignal::new(Art::Folgt);
    // Laufgrößen der Ebene: Über sie kann die neue Größe verlaufen.
    let laeufe = use_context::<Bildstand>()
        .map(Bildstand::laufgroessen)
        .unwrap_or_default();
    let rolle = RwSignal::new(if als_lauf {
        LAUF_WERT.to_owned()
    } else {
        String::new()
    });
    let von = RwSignal::new("0".to_owned());
    let bis = RwSignal::new(String::new());
    let ist_lauf = move || rolle.with(|r| r == LAUF_WERT);
    let ist_zahl = move || rolle.with(String::is_empty);
    let erstes = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(e) = erstes.get() {
            let _ = e.focus();
        }
    });
    let los = move || {
        let r = rolle_aus(
            &rolle.get_untracked(),
            &von.get_untracked(),
            &bis.get_untracked(),
        );
        anlegen.run(Groessenangaben {
            name: name.get_untracked(),
            einheit: einheit.get_untracked(),
            art: if r == Laufrolle::Keine {
                art.get_untracked()
            } else {
                Art::Folgt
            },
            bereich: String::new(),
            beschreibung: beschreibung.get_untracked(),
            anschluss: false,
            lauf: r,
            menge: None,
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
            <strong>{move || if ist_lauf() { t!("Neue Laufgröße (Domain)", "New domain") } else { t!("Neue Größe", "New quantity") }}</strong>
            <label>{t!("Beschreibung", "Description")}
                <input type="text" node_ref=erstes data-neu="beschreibung" placeholder=t!("z. B. Leistung der Pumpe", "e.g. power of the pump")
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
            <label>{t!("Ist", "Is")}
                <select data-neu="rolle" on:change=move |ev| rolle.set(feldwert(&ev))>
                    {rollen_optionen(&laeufe, "", &rolle.get_untracked())}
                </select>
            </label>
            {move || ist_lauf().then(|| view! {
                <div class="zeile">
                    <label>{t!("von", "from")}
                        <input type="text" data-neu="von" placeholder="0" size="6"
                            prop:value=move || von.get() on:input=move |ev| von.set(feldwert(&ev))/>
                    </label>
                    <label>{t!("bis", "to")}
                        <input type="text" data-neu="bis" placeholder=t!("T oder 10", "T or 10") size="6"
                            prop:value=move || bis.get() on:input=move |ev| bis.set(feldwert(&ev))/>
                    </label>
                </div>
            })}
            {move || ist_zahl().then(|| view! {
                <label>{t!("Art", "Kind")}
                    <select data-neu="art" on:change=move |ev| art.set(art_aus(&feldwert(&ev)))>
                        {arten().into_iter().map(|(a, t)| view! { <option value=art_wert(a) selected=a == art.get_untracked()>{t}</option> }).collect_view()}
                    </select>
                </label>
            })}
            {move || rollen_hinweis(&rolle.get(), &name.get()).map(|h| view! { <p class="rest rollen-hinweis" data-neu="hinweis">{h}</p> })}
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
    /// Wie viele Elemente im Bild gewählt sind; mit `aus_wahl` bietet die Wahl an, aus
    /// ihnen einen neuen Baustein zu machen (an ihrer Stelle steht dann ein Teil).
    #[prop(optional)]
    gewaehlt: usize,
    /// Macht aus der Auswahl einen neuen Baustein (erst mit Vorschau).
    #[prop(optional)]
    aus_wahl: Option<Callback<()>>,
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
            {aus_wahl.filter(|_| gewaehlt > 0).map(|aus_wahl| teil_aus_wahl_knopf(gewaehlt, aus_wahl, schliessen))}
            {if leer {
                let text = if gewaehlt > 0 && aus_wahl.is_some() {
                    t!("Sonst gibt es noch keinen Baustein zum Einsetzen.", "Otherwise there is no component to insert yet.")
                } else {
                    t!("Noch kein Baustein zum Einsetzen. Größen und Blöcke wählen (Umschalt+Klick oder Rahmen ziehen), dann T oder Strg+G: sie wandern in einen neuen Baustein, an ihrer Stelle steht ein Teil. Im Code: component Name … end, aus einer anderen Datei mit use.", "No component to insert yet. Select quantities and blocks (Shift+click or drag a frame), then T or Ctrl+G: they move into a new component and a part takes their place. In code: component Name … end, from another file with use.")
                };
                view! { <p class="rest" data-neu="kein-baustein">{text}</p> }.into_any()
            } else {
                view! {
                    <input type="text" node_ref=erstes data-neu="baustein-suche" placeholder=t!("Baustein suchen", "Search component")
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

/// Knopf der Teilwahl: aus den gewählten Elementen ein Teil machen (neuer Baustein).
fn teil_aus_wahl_knopf(
    gewaehlt: usize,
    aus_wahl: Callback<()>,
    schliessen: Callback<()>,
) -> impl IntoView {
    let text = if gewaehlt == 1 {
        t!(
            "Aus dem gewählten Element ein Teil machen …",
            "Make a part from the selected element …"
        )
        .to_owned()
    } else {
        t!(
            format!("Aus den {gewaehlt} gewählten Elementen ein Teil machen …"),
            format!("Make a part from the {gewaehlt} selected elements …")
        )
    };
    view! {
        <button type="button" class="aus-wahl" data-knopf="teil-aus-wahl"
            title=t!("Die gewählten Größen und Blöcke wandern in einen neuen Baustein; an ihrer Stelle steht ein Teil, Verbindungen nach außen werden Anschlüsse. Erst kommt eine Vorschau (Strg+G).", "The selected quantities and blocks move into a new component; a part takes their place, connections to the outside become ports. A preview comes first (Ctrl+G).")
            on:click=move |_| { schliessen.run(()); aus_wahl.run(()); }>
            <span class="name">{text}</span>
            <span class="rest">{t!("neuer Baustein aus der Auswahl (Strg+G)", "new component from the selection (Ctrl+G)")}</span>
        </button>
    }
}

/// Bereich der neuen Größe eines Startwerts: Ohne Bereich nimmt wirknetz nur positive
/// Werte. Null öffnet nach oben (`0..`), ein negativer Wert bekommt Platz um sich.
fn startwert_bereich(zahl: Option<f64>) -> String {
    match zahl {
        Some(x) if x < 0.0 => {
            let rand = (x.abs() * 10.0).max(10.0);
            format!("{}..{}", -rand, rand)
        }
        Some(x) if x > 0.0 => String::new(),
        Some(_) => "0..".to_owned(),
        None => String::new(),
    }
}

/// Startwert eines Verlaufs festlegen: Ein Verlauf ist in der Frage nie als Ganzes
/// bekannt; bekannt ist sein Wert am Anfang. Der Knopf legt in einem Schritt die Größe
/// `v0` und den Block `v(0) = v0` an und setzt `v0` in der Frage als bekannt mit dem Wert.
#[component]
pub(crate) fn StartwertAnlegen(
    /// Der Verlauf.
    info: protokoll::GroesseInfo,
) -> impl IntoView {
    let protokoll::GroesseInfo {
        name,
        einheit,
        lauf,
        ..
    } = info;
    let protokoll::Laufrolle::Verlauf { lauf } = lauf else {
        return None;
    };
    let b = use_context::<Bearbeiten>()?;
    let bildstand = use_context::<Bildstand>()?;
    // Nur in den Fragen (dort gibt es die Bitte um einen Wert) wird der Startwert bekannt.
    let in_frage = use_context::<crate::teile::WertAnfrage>().is_some();
    let name = name.to_string();
    let anfang = bildstand
        .untere_grenze(&lauf)
        .unwrap_or_else(|| "0".to_owned());
    let start_name = format!("{name}0");
    let schon = bildstand.hat_namen(&t!(
        format!("Startwert {name}"),
        format!("Initial value {name}")
    ));
    let wert = RwSignal::new(String::new());
    let fehler = RwSignal::new(false);
    let los = {
        let (name, lauf, anfang, start_name, einheit) = (
            name.clone(),
            lauf.clone(),
            anfang.clone(),
            start_name.clone(),
            einheit.clone(),
        );
        move || {
            let w = wert.get_untracked().trim().replace(',', ".");
            // Nur eine Zahl (oder leer: dann bleibt der Wert offen).
            let zahl = w.parse::<f64>().ok().filter(|x| x.is_finite());
            if !w.is_empty() && zahl.is_none() {
                fehler.set(true);
                return;
            }
            fehler.set(false);
            let bereich = startwert_bereich(zahl);
            let angaben = Groessenangaben {
                name: start_name.clone(),
                einheit: einheit.clone(),
                art: Art::Folgt,
                bereich,
                beschreibung: t!(
                    format!("Startwert von {name} bei {lauf} = {anfang}"),
                    format!("Initial value of {name} at {lauf} = {anfang}")
                ),
                anschluss: false,
                lauf: Laufrolle::Keine,
                menge: None,
            };
            // Den Wert schreibt die Ebene nach dem Speichern als bekannt in die Adresse,
            // unter dem Namen, den der Server gewählt hat.
            let neu = (in_frage && zahl.is_some()).then(|| w.clone());
            b.neben.update(|n| n.startwert = neu);
            b.fuehre(
                Befehl::StartwertAnlegen {
                    feld: name.clone(),
                    anfang: anfang.clone(),
                    angaben,
                },
                &t!(
                    format!("Startwert angelegt: {name}({anfang}) = {start_name}"),
                    format!("Initial value created: {name}({anfang}) = {start_name}")
                ),
            );
        }
    };
    let los2 = los.clone();
    Some(view! {
        <div class="startwert" data-startwert="">
            <p class="rest">{t!(
                format!("Ein Verlauf ist nicht als Ganzes bekannt. Bekannt ist sein Wert am Anfang: {name}({anfang})."),
                format!("A field is not known as a whole. What is known is its value at the start: {name}({anfang}).")
            )}</p>
            {(!schon).then(|| view! {
                <div class="karte-wert">
                    <label>
                        {format!("{name}({anfang}) = ")}
                        <input type="text" inputmode="decimal" data-startwert-wert="" size="6"
                            prop:value=move || wert.get()
                            on:input=move |ev| wert.set(event_target_value(&ev))
                            on:keydown=move |ev| if ev.key() == "Enter" { los2() }/>
                        " " {crate::format::einheit_schoen(&einheit)}
                    </label>
                    <button type="button" data-startwert-knopf="" title=t!(
                        format!("Legt die Größe {start_name} und den Block {name}({anfang}) = {start_name} an und setzt {start_name} in der Frage als bekannt"),
                        format!("Creates the quantity {start_name} and the block {name}({anfang}) = {start_name} and sets {start_name} as known in the question")
                    ) on:click=move |_| los()>{t!("Startwert festlegen", "Set initial value")}</button>
                </div>
                {move || fehler.get().then(|| view! { <p class="fehler-satz">{t!("Bitte eine Zahl eingeben, z. B. 0 oder 1,5", "Please enter a number, e.g. 0 or 1.5")}</p> })}
            })}
        </div>
    })
}

/// Dimension der Einheit einer Größe (leer heißt `1`).
fn dimension_von(g: &protokoll::GroesseInfo) -> Option<wirknetz_einheit::Dimension> {
    let text = g.einheit.trim();
    let text = if text.is_empty() { "1" } else { text };
    wirknetz_einheit::lies(text).ok().map(|e| e.dimension())
}

/// Ob ein Block mit diesen Größen eine Formel braucht: Verläufe und Laufgrößen kennen
/// keine Abhängigkeit (`depends`), nur Formeln.
pub(crate) fn braucht_formel(groessen: &[protokoll::GroesseInfo]) -> bool {
    groessen.iter().any(|g| g.lauf != Laufrolle::Keine)
}

/// Eine Formel aus der Ableitung, wenn die Einheiten passen: `a = der(b)` oder
/// `a = der(b, 2)`, wenn `b` ein Verlauf ist und `a` die Einheit von `b` durch die der
/// Laufgröße (hoch eins oder zwei) hat.
fn ableitung_zwischen(
    a: &protokoll::GroesseInfo,
    b: &protokoll::GroesseInfo,
    alle: &[protokoll::GroesseInfo],
) -> Option<String> {
    let Laufrolle::Verlauf { lauf } = &b.lauf else {
        return None;
    };
    // Links ein Verlauf derselben Laufgröße oder eine Zahl (`a = der(v)`: die Ableitung
    // ist an jeder Stelle gleich), nie die Laufgröße selbst.
    match &a.lauf {
        Laufrolle::Laufgroesse { .. } => return None,
        Laufrolle::Verlauf { lauf: anderer } if anderer != lauf => return None,
        _ => {}
    }
    let l = alle.iter().find(|g| g.name.als_str() == lauf)?;
    let (da, db, dl) = (dimension_von(a)?, dimension_von(b)?, dimension_von(l)?);
    let einmal = db.durch(&dl)?;
    if da == einmal {
        return Some(format!("{} = der({})", a.name, b.name));
    }
    (da == einmal.durch(&dl)?).then(|| format!("{} = der({}, 2)", a.name, b.name))
}

/// Vorschlag für die Formel eines neuen Blocks mit Verläufen (`beteiligt`, in der
/// Reihenfolge der Wahl): eine Ableitung, wenn die Einheiten sie nahelegen
/// (`v = der(x)`), eine Gleichsetzung bei gleicher Einheit, sonst keiner. Bei einer
/// einzigen Größe sucht er unter den übrigen `alle` der Ebene einen Partner.
pub(crate) fn formel_vorschlag(
    beteiligt: &[protokoll::GroesseInfo],
    alle: &[protokoll::GroesseInfo],
) -> Option<String> {
    let erste = beteiligt.first()?;
    let paar = |a: &protokoll::GroesseInfo, b: &protokoll::GroesseInfo| {
        ableitung_zwischen(a, b, alle).or_else(|| ableitung_zwischen(b, a, alle))
    };
    if let [a, b] = beteiligt {
        if let Some(f) = paar(a, b) {
            return Some(f);
        }
        let gleich = dimension_von(a).is_some() && dimension_von(a) == dimension_von(b);
        // Gleichsetzen nur bei gleicher Rolle (zwei Zahlen oder zwei Verläufe derselben
        // Laufgröße), nie mit einer Laufgröße.
        let lauf = |g: &protokoll::GroesseInfo| matches!(g.lauf, Laufrolle::Laufgroesse { .. });
        if gleich && a.lauf == b.lauf && !lauf(a) {
            return Some(format!("{} = {}", a.name, b.name));
        }
    }
    if beteiligt.len() == 1 {
        return alle
            .iter()
            // Allein gewählt: nur andere Verläufe als Partner, keine Zahl wie `v0`.
            .filter(|g| g.name != erste.name && matches!(g.lauf, Laufrolle::Verlauf { .. }))
            .find_map(|g| paar(erste, g));
    }
    None
}

/// Eingabe der Formel eines neuen Blocks. Ein Vorschlag aus den Einheiten steht nur grau
/// im leeren Feld und darunter als „Vorschlag“: Tab oder ein Klick übernimmt ihn, von
/// selbst steht nichts im Feld, was der Nutzer nicht geschrieben hat.
#[component]
pub(crate) fn FormelMitVorschlag(
    /// Die Formel, wie sie im Feld steht.
    formel: RwSignal<String>,
    /// Vorschlag aus den Einheiten, wenn es einen gibt.
    vorschlag: Option<String>,
    /// Enter im Feld.
    los: Callback<()>,
    /// `data-feld` des Felds.
    kennung: &'static str,
    /// Das Feld, etwa für den Fokus.
    #[prop(optional)]
    feld: Option<NodeRef<leptos::html::Input>>,
) -> impl IntoView {
    let feld = feld.unwrap_or_default();
    let platzhalter = vorschlag
        .clone()
        .unwrap_or_else(|| t!("z. B. v = der(x)", "e.g. v = der(x)").to_owned());
    let uebernehmen = {
        let vorschlag = vorschlag.clone();
        move || {
            if let Some(v) = &vorschlag {
                formel.set(v.clone());
                if let Some(e) = feld.get_untracked() {
                    let _ = e.focus();
                }
            }
        }
    };
    let uebernehmen2 = uebernehmen.clone();
    let mit_vorschlag = vorschlag.is_some();
    let (datei, ebene) = formelort();
    let taste = move |ev: leptos::ev::KeyboardEvent| match ev.key().as_str() {
        "Tab" if mit_vorschlag && formel.with_untracked(|f| f.trim().is_empty()) => {
            ev.prevent_default();
            uebernehmen();
        }
        "Enter" => {
            ev.prevent_default();
            los.run(());
        }
        _ => {}
    };
    view! {
        <input type="text" node_ref=feld data-feld=kennung data-neu=kennung placeholder=platzhalter
            data-wn-formel="" data-datei=datei data-ebene=ebene data-block="" autocomplete="off" spellcheck="false"
            prop:value=move || formel.get()
            on:input=move |ev| formel.set(feldwert(&ev))
            on:keydown=taste/>
        {vorschlag.map(|v| view! {
            <p class="formel-vorschlag" data-formel-vorschlag="">
                {t!("Vorschlag aus den Einheiten: ", "Suggestion from the units: ")}
                <button type="button" class="vorschlag-knopf" title=t!("Vorschlag ins Feld übernehmen (Tab)", "Put the suggestion into the field (Tab)") on:click=move |_| uebernehmen2()><code>{v}</code></button>
                {t!(" (Tab oder Klick übernimmt)", " (Tab or click adopts)")}
            </p>
        })}
    }
}

/// Ein Block mit Formel, wo eine Abhängigkeit nicht geht (Verläufe): das Formular mit
/// einem Vorschlag aus den Einheiten, etwa `v = der(x)`.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos-Komponenten erhalten ihre Eigenschaften als Wert"
)]
#[component]
pub(crate) fn NeuerFormelblock(
    /// Ort des Formulars im Feld, in Pixeln.
    links: f64,
    oben: f64,
    /// Die beteiligten Größen, wie im Bild (`v(t)`), für den Satz unter der Formel.
    zeichen: Vec<String>,
    /// Vorschlag für die Formel aus den Einheiten.
    vorschlag: Option<String>,
    /// Verläufe sind beteiligt (dann geht nur eine Formel, keine Abhängigkeit).
    #[prop(optional)]
    mit_verlaeufen: bool,
    anlegen: Callback<String>,
    schliessen: Callback<()>,
) -> impl IntoView {
    let formel = RwSignal::new(String::new());
    let feld = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(e) = feld.get() {
            let _ = e.focus();
        }
    });
    let los = move || {
        let f = formel.get_untracked();
        if !f.trim().is_empty() {
            anlegen.run(f);
            schliessen.run(());
        }
    };
    let taste = move |ev: leptos::ev::KeyboardEvent| {
        if ev.key() == "Escape" {
            ev.prevent_default();
            schliessen.run(());
        }
    };
    let satz = if mit_verlaeufen {
        t!(
            format!(
                "Mit Verläufen braucht ein Block eine Formel ({}). der(x) ist die Ableitung nach der Laufgröße, x(0) der Wert am Anfang.",
                zeichen.join(", ")
            ),
            format!(
                "With fields a block needs a formula ({}). der(x) is the derivative along the domain, x(0) the value at the start.",
                zeichen.join(", ")
            )
        )
    } else {
        t!(
            "Eine Gleichung oder ein Nachweis, z. B. sig = F/A, A = area(Profil) oder sig <= sig_zul. Fehlt eine Größe, bietet die Meldung an, sie anzulegen.",
            "An equation or a check, e.g. sig = F/A, A = area(Profile) or sig <= sig_max. If a quantity is missing, the message offers to create it."
        )
        .to_owned()
    };
    view! {
        <form
            class="neue-groesse neuer-formelblock"
            style=format!("left: {links:.0}px; top: {oben:.0}px;")
            on:submit=move |ev| { ev.prevent_default(); los(); }
            on:keydown=taste
            on:pointerdown=|ev| ev.stop_propagation()
            on:dblclick=|ev| ev.stop_propagation()
        >
            <strong>{t!("Neuer Block", "New block")}</strong>
            <label>{t!("Formel", "Formula")}
                <FormelMitVorschlag formel vorschlag los=Callback::new(move |()| los()) kennung="formel" feld/>
            </label>
            <p class="rest">{satz}</p>
            <div class="knoepfe">
                <button type="submit" data-neu="anlegen">{t!("Anlegen", "Create")}</button>
                <button type="button" on:click=move |_| schliessen.run(())>{t!("Abbrechen", "Cancel")}</button>
            </div>
        </form>
    }
}

/// Datei und Ebene für ein Formelfeld mit Vorschlägen wie im Code-Editor (`data-datei`,
/// `data-ebene`; siehe `oberflaeche/editor/src/formel.js`): die des gezeigten Bilds, ohne
/// Bild die Datei der Werkbank auf oberster Ebene.
pub(crate) fn formelort() -> (Signal<String>, Signal<String>) {
    let bild = use_context::<Bildstand>();
    let datei_werkbank = use_context::<crate::werkbank::Dateistand>();
    let kopf = move || {
        bild.and_then(|b| {
            b.bild.with(|b| {
                b.as_ref().map(|b| {
                    let ebene = match &b.kopf.ebene {
                        Ebenenwahl::Oberste => String::new(),
                        Ebenenwahl::Baustein(n) => n.als_str().to_owned(),
                    };
                    (b.kopf.datei.als_str().to_owned(), ebene)
                })
            })
        })
    };
    let datei = Signal::derive(move || {
        kopf()
            .map(|(d, _)| d)
            .or_else(|| datei_werkbank.map(|d| d.0.get().als_str().to_owned()))
            .unwrap_or_default()
    });
    let ebene = Signal::derive(move || kopf().map(|(_, e)| e).unwrap_or_default());
    (datei, ebene)
}
