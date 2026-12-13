//! Codeansicht (M18 B3): die ganze Datei der Ebene in `CodeMirror` 6, Prüfen nach einer
//! Tipp-Pause, Speichern ohne eigenen Fehler, Hinweis bei veraltetem Stand.
//!
//! Der Editor ist JavaScript (`/editor.js`, gebündelt aus `oberflaeche/editor`); er spricht
//! mit dieser Komponente nur über DOM-Ereignisse an seinem Gastelement. Das Gastelement
//! entsteht nur im Browser, nach dem Hydrieren, damit die Ereignisse nicht vor den
//! Zuhörern kommen.

use std::fmt::Write as _;

use leptos::ev::Custom;
use leptos::prelude::*;
use protokoll::{
    BausteinName, DateiPfad, DateiText, Dateiuebersicht, Gesetzt, GroesseInfo, Meldung,
    Meldungsart, Ordnerstand, PruefAnfrage, SetzAnfrage, TextAnfrage, UebersichtAnfrage,
};

use crate::api;
use crate::teile::{Meldung as MeldungZeile, MeldungArt};
use crate::werkbank::Werkstand;

/// Bereich im Dokument des Editors in UTF-16-Einheiten, wie `CodeMirror` zählt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utf16Bereich {
    /// Anfang.
    pub von: usize,
    /// Ende (ausschließlich).
    pub bis: usize,
}

/// Rechnet eine Stelle des Kerns (Zeile ab 1, Spalte ab 1 und Länge in Zeichen) in einen
/// Bereich des Editors um (UTF-16-Einheiten ab Dokumentanfang). Ein Zeilenende zählt wie
/// im Editor als eine Einheit, auch `\r\n`. Liegt die Stelle hinter dem Text, endet der
/// Bereich am Textende. Die einzige Stelle, an der Zeichen und UTF-16 umgerechnet werden.
#[must_use]
pub fn utf16_bereich(text: &str, zeile: usize, spalte: usize, laenge: usize) -> Utf16Bereich {
    let mut anfang = 0;
    let mut zeilentext = "";
    let mut gefunden = false;
    for (i, z) in text.split('\n').enumerate() {
        let z = z.strip_suffix('\r').unwrap_or(z);
        if i + 1 == zeile {
            zeilentext = z;
            gefunden = true;
            break;
        }
        anfang += z.encode_utf16().count() + 1;
    }
    if !gefunden {
        return Utf16Bereich {
            von: anfang.saturating_sub(1),
            bis: anfang.saturating_sub(1),
        };
    }
    let einheiten = |zeichen: usize| -> usize {
        zeilentext
            .chars()
            .take(zeichen)
            .map(char::len_utf16)
            .sum::<usize>()
    };
    let von = anfang + einheiten(spalte.saturating_sub(1));
    let bis = anfang + einheiten(spalte.saturating_sub(1) + laenge);
    Utf16Bereich { von, bis }
}

/// Text als JSON-Zeichenkette (mit Anführungszeichen).
#[must_use]
pub fn json_text(text: &str) -> String {
    let mut aus = String::with_capacity(text.len() + 2);
    aus.push('"');
    for c in text.chars() {
        match c {
            '"' => aus.push_str("\\\""),
            '\\' => aus.push_str("\\\\"),
            '\n' => aus.push_str("\\n"),
            '\r' => aus.push_str("\\r"),
            '\t' => aus.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(aus, "\\u{:04x}", u32::from(c));
            }
            c => aus.push(c),
        }
    }
    aus.push('"');
    aus
}

/// Die Meldungen der Datei `datei` als JSON für den Editor, Stellen in UTF-16 des Texts.
fn meldungen_json(text: &str, datei: &DateiPfad, meldungen: &[Meldung]) -> String {
    let teile: Vec<String> = meldungen
        .iter()
        .filter(|m| &m.datei == datei)
        // Leise Hinweise vom Bauen (oft richtig) bleiben aus dem Editor.
        .filter(|m| !m.bau.as_ref().is_some_and(|b| b.art.leise()))
        .map(|m| {
            let b = utf16_bereich(text, m.stelle.zeile, m.stelle.spalte, m.stelle.laenge);
            let art = match m.art {
                Meldungsart::Eigen => "eigen",
                Meldungsart::Folge => "folge",
                Meldungsart::Hinweis => "hinweis",
            };
            format!(
                "{{\"von\":{},\"bis\":{},\"art\":\"{art}\",\"satz\":{}}}",
                b.von,
                b.bis,
                json_text(&m.satz)
            )
        })
        .collect();
    format!("[{}]", teile.join(","))
}

/// Hinweis beim Überfahren eines Größennamens: Beschreibung, Einheit, Art.
#[must_use]
pub fn hinweis(g: &GroesseInfo) -> String {
    let mut text = if g.beschreibung.is_empty() {
        format!("{} [{}]", g.name, g.einheit)
    } else {
        format!("{}: {} [{}]", g.name, g.beschreibung, g.einheit)
    };
    let art = crate::teile::art(g.art);
    if !art.is_empty() {
        text.push_str(", ");
        text.push_str(art);
    }
    text
}

fn woerter_json(groessen: &[GroesseInfo]) -> String {
    let teile: Vec<String> = groessen
        .iter()
        .map(|g| format!("{}:{}", json_text(g.name.als_str()), json_text(&hinweis(g))))
        .collect();
    format!("{{{}}}", teile.join(","))
}

/// Wie es um den Text im Editor steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Speicherzustand {
    /// Noch nichts geladen.
    Laedt,
    /// Der Text im Editor ist der gespeicherte.
    Gespeichert,
    /// Der Text hat eigene Fehler und ist nicht gespeichert.
    NichtGespeichert {
        /// Zahl der eigenen Fehler in dieser Datei.
        fehler: usize,
    },
    /// Seit dem Laden hat sich der Ordner geändert; der Text im Editor ist nicht
    /// gespeichert.
    Veraltet,
    /// Der Server läuft nur lesend.
    NurLesen,
    /// Übertragung oder Schreiben gescheitert.
    Fehler(String),
}

impl Speicherzustand {
    fn text(&self) -> String {
        match self {
            Self::Laedt => t!("lade …", "loading …").to_owned(),
            Self::Gespeichert => t!("gespeichert", "saved").to_owned(),
            Self::NichtGespeichert { fehler: 1 } => {
                t!("nicht gespeichert: 1 Fehler", "not saved: 1 error").to_owned()
            }
            Self::NichtGespeichert { fehler } => t!(
                format!("nicht gespeichert: {fehler} Fehler"),
                format!("not saved: {fehler} errors")
            ),
            Self::Veraltet => t!(
                "nicht gespeichert: die Datei wurde inzwischen geändert",
                "not saved: the file has changed meanwhile"
            )
            .to_owned(),
            Self::NurLesen => t!(
                "nicht gespeichert: der Server läuft nur lesend",
                "not saved: the server is read-only"
            )
            .to_owned(),
            Self::Fehler(f) => t!(format!("nicht gespeichert: {f}"), format!("not saved: {f}")),
        }
    }
}

/// Sendet ein Ereignis mit JSON-Text an den Editor.
fn sende(gast: &web_sys::HtmlElement, name: &str, detail: &str) {
    let init = web_sys::CustomEventInit::new();
    init.set_detail(&web_sys::wasm_bindgen::JsValue::from_str(detail));
    if let Ok(e) = web_sys::CustomEvent::new_with_event_init_dict(name, &init) {
        let _ = gast.dispatch_event(&e);
    }
}

/// Der Text eines Ereignisses des Editors (`detail`).
fn detail(e: &web_sys::Event) -> String {
    use web_sys::wasm_bindgen::JsCast as _;
    e.dyn_ref::<web_sys::CustomEvent>()
        .and_then(|c| c.detail().as_string())
        .unwrap_or_default()
}

/// Erste Zeile der Ebene im Text: der Baustein oder, für die oberste Ebene, nichts.
fn zeile_der_ebene(u: Option<&Dateiuebersicht>, ebene: Option<&BausteinName>) -> Option<usize> {
    let ebene = ebene?;
    u?.bausteine
        .iter()
        .find(|b| &b.name == ebene)
        .map(|b| b.zeilen.erste)
}

/// Worauf der Text im Editor beruht: die Datei, zu der er gehört, und der Stand, auf dem er
/// geladen oder zuletzt gespeichert wurde. Der Editor setzt Text nur in diese Datei; erst
/// wenn der Text einer anderen Datei im Editor steht, wechselt der Grund.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Grund {
    datei: DateiPfad,
    stand: Ordnerstand,
}

/// Zustand einer Codeansicht; alle Teile sind Signale oder gespeicherte Werte, daher `Copy`.
#[derive(Clone, Copy)]
struct Editor {
    /// Die Datei der Adresse; der Editor lädt sie, sobald sie wechselt.
    datei: Memo<DateiPfad>,
    ebene: Memo<Option<BausteinName>>,
    zeile: Memo<Option<usize>>,
    werkstand: Option<Werkstand>,
    zustand: RwSignal<Speicherzustand>,
    /// Datei und Stand des Texts im Editor; `None`, solange noch nichts geladen ist.
    grund: RwSignal<Option<Grund>>,
    /// Der zuletzt gespeicherte (oder geladene) Text der Datei des Grunds.
    gespeichert: StoredValue<String>,
    /// Der Text im Editor, wie er zuletzt gemeldet wurde.
    getippt: StoredValue<String>,
    /// Nummer des letzten Ladeauftrags; nur dessen Antwort zählt.
    auftrag: StoredValue<u64>,
    gast: NodeRef<leptos::html::Div>,
    ladefehler: RwSignal<Option<String>>,
    uebersicht: StoredValue<Option<Dateiuebersicht>>,
    /// Ein Entwurf aus dem Speicher des Browsers, der beim Laden gefunden wurde.
    fund: RwSignal<Option<Entwurfsfund>>,
    /// Die Kurzreferenz steht neben dem Code.
    referenz: RwSignal<bool>,
    /// Der Text im Editor ist leer (nur Leerraum).
    leer: RwSignal<bool>,
    /// Befehle an den Ordner (Umbenennen mit F2), mit Rückgängig im Bild.
    bearbeiten: Option<crate::zeichnen::Bearbeiten>,
    /// Die letzte Rückmeldung der Befehle kam von hier (F2): der Kopf zeigt sie.
    von_hier: RwSignal<bool>,
}

/// Ein im Browser gemerkter, nicht gespeicherter Text einer Datei.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entwurf {
    /// Der gespeicherte Text, auf dem der Entwurf beruht.
    pub basis: String,
    /// Der Text im Editor.
    pub text: String,
}

/// Was beim Laden mit einem gemerkten Entwurf geschah.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entwurfsfund {
    /// Die Datei ist unverändert: der Entwurf steht wieder im Editor.
    Wiederhergestellt,
    /// Die Datei hat sich seitdem geändert: der Entwurf wird nur angeboten.
    Angeboten(String),
}

/// Schlüssel eines Entwurfs im Speicher des Browsers.
fn entwurf_schluessel(datei: &DateiPfad) -> String {
    format!("wirknetz.entwurf:{datei}")
}

fn speicher() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Merkt den Entwurf einer Datei im Browser, damit Neuladen oder Wegklicken ihn nicht
/// verliert.
fn entwurf_merken(datei: &DateiPfad, entwurf: &Entwurf) {
    if let Some(s) = speicher() {
        let k = entwurf_schluessel(datei);
        let _ = s.set_item(&format!("{k}.basis"), &entwurf.basis);
        let _ = s.set_item(&format!("{k}.text"), &entwurf.text);
    }
}

/// Vergisst den Entwurf einer Datei.
fn entwurf_vergessen(datei: &DateiPfad) {
    if let Some(s) = speicher() {
        let k = entwurf_schluessel(datei);
        let _ = s.remove_item(&format!("{k}.basis"));
        let _ = s.remove_item(&format!("{k}.text"));
    }
}

/// Der gemerkte Entwurf einer Datei.
fn entwurf_holen(datei: &DateiPfad) -> Option<Entwurf> {
    let s = speicher()?;
    let k = entwurf_schluessel(datei);
    Some(Entwurf {
        basis: s.get_item(&format!("{k}.basis")).ok()??,
        text: s.get_item(&format!("{k}.text")).ok()??,
    })
}

/// Was mit einem gemerkten Entwurf beim Laden der Datei geschieht: `None`, wenn er nichts
/// Neues enthält; sonst wiederherstellen, wenn die Datei seitdem unverändert ist, sonst nur
/// anbieten.
#[must_use]
pub fn entwurf_beim_laden(entwurf: &Entwurf, datei_text: &str) -> Option<bool> {
    if entwurf.text == datei_text {
        return None;
    }
    Some(entwurf.basis == datei_text)
}

impl Editor {
    fn sende(self, name: &str, detail: &str) {
        if let Some(gast) = self.gast.get_untracked() {
            sende(&gast, name, detail);
        }
    }

    fn springe(self, zeile: usize) {
        self.sende("wn-springe", &format!("{{\"zeile\":{zeile}}}"));
    }

    fn zeige(self, datei: &DateiPfad, text: &str, meldungen: &[Meldung]) {
        self.sende("wn-meldungen", &meldungen_json(text, datei, meldungen));
    }

    fn entwurf(self, meldungen: Option<Vec<Meldung>>) {
        if let Some(w) = self.werkstand {
            w.entwurf.set(meldungen);
        }
    }

    /// Ob der Text im Editor (noch) zu `datei` gehört.
    fn gehoert_zu(self, datei: &DateiPfad) -> bool {
        self.grund
            .try_with_untracked(|g| g.as_ref().is_some_and(|g| &g.datei == datei))
            .unwrap_or(false)
    }

    /// Text der Datei der Adresse vom Server holen. `behalten`: derselbe Editor bleibt
    /// (Rückgängig, Schreibmarke); sonst ein frischer Zustand mit Sprung zur Zeile oder
    /// Ebene. Eine Antwort zählt nur, wenn sie zum letzten Auftrag und zur Datei der
    /// Adresse gehört; eine spätere Antwort für eine andere Datei wird verworfen.
    fn lade(self, behalten: bool) {
        let Some(d) = self.datei.try_get_untracked() else {
            return;
        };
        let Some(nr) = self.auftrag.try_update_value(|n| {
            *n += 1;
            *n
        }) else {
            return;
        };
        let gilt = move |datei: &DateiPfad| {
            self.auftrag.try_get_value() == Some(nr)
                && self.datei.try_with_untracked(|a| a == datei) == Some(true)
        };
        leptos::task::spawn_local(async move {
            let u = match api::uebersicht_holen(UebersichtAnfrage {
                datei: d.clone(),
                unter: None,
            })
            .await
            {
                Ok(Ok(u)) => Some(u),
                Ok(Err(_)) | Err(_) => None,
            };
            let geholt = api::text_holen(TextAnfrage { datei: d.clone() }).await;
            if !gilt(&d) {
                return;
            }
            let DateiText {
                datei,
                stand,
                text,
                meldungen,
            } = match geholt {
                Ok(Ok(t)) => t,
                Ok(Err(f)) => return self.ladefehler.set(Some(f.to_string())),
                Err(f) => return self.ladefehler.set(Some(f.to_string())),
            };
            if datei != d {
                return;
            }
            self.ladefehler.set(None);
            let gleich = self.gehoert_zu(&datei) && self.getippt.with_value(|e| e == &text);
            if !(behalten && gleich) {
                // Der Editor meldet beim Ersetzen noch ausstehenden Text der alten Datei;
                // der geht mit dem alten Grund in die alte Datei.
                let detail = format!("{{\"text\":{},\"behalten\":{behalten}}}", json_text(&text));
                self.sende("wn-text", &detail);
            }
            self.grund.set(Some(Grund {
                datei: datei.clone(),
                stand,
            }));
            self.gespeichert.set_value(text.clone());
            self.getippt.set_value(text.clone());
            if let Some(w) = self.werkstand {
                w.gesehen(stand);
            }
            self.entwurf(None);
            self.zeige(&datei, &text, &meldungen);
            if let Some(u) = &u {
                self.sende("wn-woerter", &woerter_json(&u.groessen));
            }
            let ziel = self.zeile.get_untracked().or_else(|| {
                self.ebene
                    .with_untracked(|e| zeile_der_ebene(u.as_ref(), e.as_ref()))
            });
            self.uebersicht.set_value(u);
            let leer = text.trim().is_empty();
            self.leer.set(leer);
            if leer && !behalten {
                self.referenz.set(true);
            }
            if !behalten && let Some(z) = ziel {
                self.springe(z);
            }
            self.zustand.set(Speicherzustand::Gespeichert);
            if !behalten {
                self.entwurf_pruefen(&datei, &text);
            }
        });
    }

    /// Nach dem Laden: ein gemerkter Entwurf dieser Datei kommt zurück in den Editor, wenn
    /// die Datei seitdem unverändert ist; sonst wird er angeboten.
    fn entwurf_pruefen(self, datei: &DateiPfad, text: &str) {
        let Some(e) = entwurf_holen(datei) else {
            self.fund.set(None);
            return;
        };
        match entwurf_beim_laden(&e, text) {
            None => {
                entwurf_vergessen(datei);
                self.fund.set(None);
            }
            Some(true) => {
                self.wiederherstellen(e.text);
                self.fund.set(Some(Entwurfsfund::Wiederhergestellt));
            }
            Some(false) => self.fund.set(Some(Entwurfsfund::Angeboten(e.text))),
        }
    }

    /// Fügt Text an der Schreibmarke ein (auf eigener Zeile, wenn die Zeile nicht leer ist).
    fn einfuegen(self, text: &str) {
        self.sende("wn-einfuegen", &format!("{{\"text\":{}}}", json_text(text)));
    }

    /// Ersetzt den leeren Text durch das Gerüst eines Modells.
    fn geruest(self) {
        self.wiederherstellen(crate::sprache::text(protokoll::kurzreferenz::GERUEST).to_owned());
    }

    /// Setzt einen Entwurf in den Editor und prüft ihn wie getippten Text.
    fn wiederherstellen(self, text: String) {
        let detail = format!("{{\"text\":{},\"behalten\":true}}", json_text(&text));
        self.sende("wn-text", &detail);
        self.setze(text);
    }

    /// Verwirft den Entwurf: der gespeicherte Text kommt zurück.
    fn verwerfen(self) {
        if let Some(Some(g)) = self.grund.try_get_untracked() {
            entwurf_vergessen(&g.datei);
        }
        self.fund.set(None);
        self.lade(false);
    }

    /// `true`, wenn der Text im Editor nicht gespeichert ist.
    fn ungespeichert(self) -> bool {
        self.gespeichert
            .try_with_value(|g| self.getippt.with_value(|e| g != e))
            .unwrap_or(false)
    }

    /// Setzen nach einer Tipp-Pause in die Datei des Grunds; ohne eigenen Fehler wird
    /// gespeichert. Die Antwort ändert den Zustand nur, solange der Editor noch diese Datei
    /// zeigt.
    fn setze(self, text: String) {
        let Some(Some(grund)) = self.grund.try_get_untracked() else {
            return;
        };
        self.getippt.set_value(text.clone());
        self.leer.set(text.trim().is_empty());
        self.von_hier.set(false);
        leptos::task::spawn_local(async move {
            let d = grund.datei.clone();
            let anfrage = SetzAnfrage {
                datei: d.clone(),
                stand: grund.stand,
                text: text.clone(),
            };
            // Erst im Browser merken: geht die Antwort verloren oder wird nicht gespeichert,
            // bleibt der Text erhalten.
            let basis = self.gespeichert.try_get_value().unwrap_or_default();
            if basis != text {
                entwurf_merken(
                    &d,
                    &Entwurf {
                        basis,
                        text: text.clone(),
                    },
                );
            }
            let antwort = api::text_setzen(anfrage).await;
            if let Ok(Ok(Gesetzt::Gespeichert { .. })) = &antwort {
                entwurf_vergessen(&d);
            }
            if let Ok(Ok(Gesetzt::Gespeichert { stand, .. })) = &antwort
                && let Some(w) = self.werkstand
            {
                w.gesehen(*stand);
            }
            if !self.gehoert_zu(&d) {
                return;
            }
            match antwort {
                Ok(Ok(Gesetzt::Gespeichert { stand, neu_gelesen })) => {
                    self.grund.set(Some(Grund {
                        datei: d.clone(),
                        stand,
                    }));
                    self.gespeichert.set_value(text.clone());
                    self.entwurf(None);
                    let eigene: Vec<Meldung> = neu_gelesen
                        .into_iter()
                        .filter(|n| n.datei == d)
                        .flat_map(|n| n.meldungen)
                        .collect();
                    self.zeige(&d, &text, &eigene);
                    self.zustand.set(Speicherzustand::Gespeichert);
                }
                Ok(Ok(Gesetzt::EigeneFehler { meldungen })) => {
                    self.zeige(&d, &text, &meldungen);
                    let fehler = meldungen
                        .iter()
                        .filter(|m| m.datei == d && m.art == Meldungsart::Eigen)
                        .count();
                    self.entwurf(Some(meldungen));
                    self.zustand
                        .set(Speicherzustand::NichtGespeichert { fehler });
                }
                Ok(Ok(Gesetzt::Veraltet { .. })) => {
                    self.zustand.set(Speicherzustand::Veraltet);
                    if let Ok(p) = api::text_pruefen(PruefAnfrage {
                        datei: d.clone(),
                        text: text.clone(),
                    })
                    .await
                        && self.gehoert_zu(&d)
                    {
                        self.zeige(&d, &text, &p.meldungen);
                        self.entwurf(Some(p.meldungen));
                    }
                }
                Ok(Ok(Gesetzt::NurLesen)) => self.zustand.set(Speicherzustand::NurLesen),
                Ok(Err(f)) => self.zustand.set(Speicherzustand::Fehler(f.to_string())),
                Err(f) => self.zustand.set(Speicherzustand::Fehler(f.to_string())),
            }
        });
    }

    /// Ein neuer Stand des Ordners. Ohne Ungespeichertes im Editor wird der Text übernommen.
    /// Mit Ungespeichertem: Hat sich diese Datei nicht geändert, gilt der neue Stand still;
    /// sonst Hinweis. Getippter Text wird nie still ersetzt.
    fn neuer_stand(self, neu: Ordnerstand) {
        let Some(Some(grund)) = self.grund.try_get_untracked() else {
            return;
        };
        if neu <= grund.stand || !self.datei.with_untracked(|d| d == &grund.datei) {
            return;
        }
        let ungespeichert = self
            .gespeichert
            .with_value(|g| self.getippt.with_value(|e| g != e));
        if !ungespeichert {
            self.lade(true);
            return;
        }
        leptos::task::spawn_local(async move {
            let d = grund.datei;
            if let Ok(Ok(t)) = api::text_holen(TextAnfrage { datei: d.clone() }).await
                && t.datei == d
                && self.gehoert_zu(&d)
            {
                if self.gespeichert.with_value(|g| g == &t.text) {
                    self.grund.set(Some(Grund {
                        datei: d,
                        stand: t.stand,
                    }));
                } else {
                    self.zustand.set(Speicherzustand::Veraltet);
                }
            }
        });
    }

    /// F2 im Editor (`Zeile\tSpalte\tAlt\tNeu`): den Namen an der Stelle in allen Dateien
    /// umbenennen. Der Editor hat den Text eben zum Speichern gemeldet; solange er nicht
    /// gespeichert ist, wird kurz gewartet. Den neuen Text holt danach der neue Stand.
    fn umbenennen(self, detail: String, versuch: u8) {
        let Some(b) = self.bearbeiten else {
            return;
        };
        self.von_hier.set(true);
        let mut teile = detail.split('\t');
        let (Some(Ok(zeile)), Some(Ok(spalte)), Some(alt), Some(neu)) = (
            teile.next().map(str::parse::<usize>),
            teile.next().map(str::parse::<usize>),
            teile.next(),
            teile.next(),
        ) else {
            return;
        };
        if self.ungespeichert() {
            let fehlerhaft = matches!(
                self.zustand.try_get_untracked(),
                Some(Speicherzustand::NichtGespeichert { .. } | Speicherzustand::Veraltet)
            );
            if fehlerhaft || versuch >= 20 {
                b.melde(
                    t!("Umbenennen geht erst, wenn der Text gespeichert ist: erst die Fehler im Code beheben.", "Renaming works only once the text is saved: fix the errors in the code first."),
                    true,
                );
            } else {
                set_timeout(
                    move || self.umbenennen(detail, versuch + 1),
                    std::time::Duration::from_millis(150),
                );
            }
            return;
        }
        let Some(Some(grund)) = self.grund.try_get_untracked() else {
            return;
        };
        b.fuehre_in(
            grund.datei,
            protokoll::Befehl::UmbenennenAn {
                zeile,
                spalte,
                neu: neu.to_owned(),
            },
            &t!(format!(
                "„{alt}“ heißt jetzt „{neu}“, überall im Ordner (Strg+Z im Bild holt es zurück)."
            ), format!(
                "“{alt}” is now “{neu}”, everywhere in the folder (Ctrl+Z in the picture brings it back)."
            )),
        );
    }

    /// "meinen Text behalten und erneut prüfen": auf den aktuellen Stand setzen.
    fn behalten(self) {
        let Some(Some(grund)) = self.grund.try_get_untracked() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let d = grund.datei;
            if let Ok(Ok(t)) = api::text_holen(TextAnfrage { datei: d.clone() }).await
                && t.datei == d
                && self.gehoert_zu(&d)
            {
                self.grund.set(Some(Grund {
                    datei: d,
                    stand: t.stand,
                }));
                self.gespeichert.set_value(t.text);
                self.setze(self.getippt.get_value());
            }
        });
    }

    /// Springt, wenn sich Ebene oder Zeile in der Adresse ändern (dieselbe Datei), und auf
    /// Wunsch des Meldungsfelds.
    fn folge_spruengen(self) {
        if let Some(w) = self.werkstand {
            Effect::new(move |_| {
                if let Some(z) = w.sprung.get() {
                    self.springe(z);
                }
            });
        }
        Effect::new(
            move |vorher: Option<(Option<BausteinName>, Option<usize>)>| {
                let jetzt = (self.ebene.get(), self.zeile.get());
                if vorher.is_some_and(|v| v != jetzt) {
                    let ziel = jetzt.1.or_else(|| {
                        self.uebersicht
                            .with_value(|u| zeile_der_ebene(u.as_ref(), jetzt.0.as_ref()))
                    });
                    if let Some(z) = ziel {
                        self.springe(z);
                    }
                }
                jetzt
            },
        );
    }
}

/// Kopfzeile der Codeansicht mit Speicherzustand und Hinweis bei veraltetem Stand.
#[component]
fn Codekopf(e: Editor) -> impl IntoView {
    let kopf = move || {
        // Solange der Editor noch den Text einer anderen Datei zeigt, steht hier "lade".
        let wechselt = e
            .grund
            .with(|g| g.as_ref().is_some_and(|g| e.datei.with(|d| d != &g.datei)));
        let z = if wechselt {
            Speicherzustand::Laedt
        } else {
            e.zustand.get()
        };
        let klasse = match z {
            Speicherzustand::Gespeichert => "speicher gut",
            Speicherzustand::Laedt => "speicher",
            Speicherzustand::NichtGespeichert { .. }
            | Speicherzustand::Veraltet
            | Speicherzustand::NurLesen
            | Speicherzustand::Fehler(_) => "speicher schlecht",
        };
        view! { <span class=klasse data-speicher=format!("{z:?}")>{z.text()}</span> }
    };
    let veraltet = move || {
        (e.zustand.get() == Speicherzustand::Veraltet).then(|| {
            view! {
                <div class="veraltet-hinweis" role="status">
                    {t!("Die Datei wurde geändert, seit dieser Text geladen wurde. ", "The file has changed since this text was loaded. ")}
                    <button type="button" class="neu-laden" on:click=move |_| e.lade(false)>{t!("neu laden", "reload")}</button>
                    <button type="button" class=t!("behalten", "keep") on:click=move |_| e.behalten()>{t!("meinen Text behalten und erneut prüfen", "keep my text and check again")}</button>
                </div>
            }
        })
    };
    let fund = move || {
        e.fund.get().map(|f| match f {
            Entwurfsfund::Wiederhergestellt => view! {
                <div class="entwurf-hinweis" role="status">
                    {t!("Ungespeicherter Entwurf von vorhin wiederhergestellt. ", "Unsaved draft from earlier restored. ")}
                    <button type="button" on:click=move |_| e.fund.set(None)>{t!("behalten", "keep")}</button>
                    <button type="button" class=t!("verwerfen", "discard") on:click=move |_| e.verwerfen()>{t!("verwerfen, gespeicherten Text zeigen", "discard, show saved text")}</button>
                </div>
            }
            .into_any(),
            Entwurfsfund::Angeboten(text) => view! {
                <div class="entwurf-hinweis" role="status">
                    {t!("Es gibt einen ungespeicherten Entwurf von vorhin; die Datei wurde seitdem geändert. ", "There is an unsaved draft from earlier; the file has changed since. ")}
                    <button type="button" on:click=move |_| {
                        e.fund.set(None);
                        e.wiederherstellen(text.clone());
                    }>{t!("Entwurf öffnen", "Open draft")}</button>
                    <button type="button" class=t!("verwerfen", "discard") on:click=move |_| e.verwerfen()>{t!("verwerfen", "discard")}</button>
                </div>
            }
            .into_any(),
        })
    };
    let leer = move || {
        e.leer.get().then(|| {
            view! {
                <div class="leer-hinweis" role="status">
                    {t!("Die Datei ist leer. Ein Modell besteht aus Größen, Blöcken (Gleichungen, Nachweisen) und Punkten; rechts steht die Kurzreferenz. ", "The file is empty. A model consists of quantities, blocks (equations, checks) and points; the quick reference is on the right. ")}
                    <button type="button" class="geruest" on:click=move |_| e.geruest()>{t!("Gerüst eines Modells einfügen", "Insert a model skeleton")}</button>
                </div>
            }
        })
    };
    view! {
        <div class="code-kopf">
            {move || e.datei.get().to_string()} " · " {kopf}
            <button
                type="button"
                class="format-knopf"
                title=t!("Text formatieren: Einrückung, Spalten, Leerraum (auch Umschalt+Alt+F, Strg+S und beim Verlassen des Editors)", "Format text: indentation, columns, whitespace (also Shift+Alt+F, Ctrl+S and when leaving the editor)")
                on:click=move |_| e.sende("wn-formatieren", "")
            >{t!("Formatieren", "Format")}</button>
            <button
                type="button"
                class="referenz-knopf"
                class:aktiv=move || e.referenz.get()
                title=t!("Kurzreferenz des Textformats ein- oder ausblenden", "Show or hide the quick reference of the text format")
                on:click=move |_| e.referenz.update(|r| *r = !*r)
            >{t!("Kurzreferenz", "Quick reference")}</button>
        </div>
        {move || {
            e.von_hier.get().then_some(())?;
            e.bearbeiten.and_then(|b| b.nachricht.get()).map(|n| view! {
                <div class="code-nachricht" class:fehler=n.fehler role="status">
                    <span>{n.text}</span>
                    <button type="button" title=t!("schließen", "close") on:click=move |_| {
                        if let Some(b) = e.bearbeiten {
                            b.nachricht.set(None);
                        }
                    }>"×"</button>
                </div>
            })
        }}
        {leer}
        {fund}
        {veraltet}
        {move || e.ladefehler.get().map(|text| view! { <MeldungZeile art=MeldungArt::Fehler text/> })}
    }
}

/// Die Codeansicht einer Datei. Beim Öffnen springt sie zu `zeile` oder, ohne Zeile, zum
/// Abschnitt der Ebene `ebene`.
#[component]
pub fn Codeansicht(
    datei: Memo<DateiPfad>,
    ebene: Memo<Option<BausteinName>>,
    zeile: Memo<Option<usize>>,
) -> impl IntoView {
    let e = Editor {
        datei,
        ebene,
        zeile,
        werkstand: use_context::<Werkstand>(),
        zustand: RwSignal::new(Speicherzustand::Laedt),
        grund: RwSignal::new(None),
        gespeichert: StoredValue::new(String::new()),
        getippt: StoredValue::new(String::new()),
        auftrag: StoredValue::new(0),
        gast: NodeRef::new(),
        ladefehler: RwSignal::new(None),
        uebersicht: StoredValue::new(None),
        fund: RwSignal::new(None),
        referenz: RwSignal::new(false),
        leer: RwSignal::new(false),
        bearbeiten: use_context::<crate::zeichnen::Bearbeiten>(),
        von_hier: RwSignal::new(false),
    };
    // Verlassen der Seite mit ungespeichertem Text: der Browser fragt nach. Der Entwurf
    // liegt ohnehin im Speicher des Browsers und kommt beim nächsten Öffnen zurück.
    Effect::new(move |_| {
        let h = window_event_listener(leptos::ev::beforeunload, move |ev| {
            if e.ungespeichert() {
                ev.prevent_default();
                ev.set_return_value("");
            }
        });
        on_cleanup(move || h.remove());
    });
    let im_browser = RwSignal::new(false);
    Effect::new(move |_| im_browser.set(true));
    e.folge_spruengen();
    // Andere Datei im selben Editor: neu laden.
    Effect::new(move |vorher: Option<DateiPfad>| {
        let d = datei.get();
        if vorher.as_ref().is_some_and(|v| v != &d) {
            e.zustand.set(Speicherzustand::Laedt);
            e.lade(false);
        }
        d
    });
    if let Some(w) = e.werkstand {
        Effect::new(move |_| e.neuer_stand(w.stand.get()));
    }
    let einfuegen = Callback::new(move |t: String| e.einfuegen(&t));
    view! {
        <div class="code">
            <Codekopf e/>
            <div class="code-rumpf">
            <Show when=move || im_browser.get() fallback=|| view! { <p class="rest">{t!("Lade den Editor …", "Loading the editor …")}</p> }>
                {move || {
                    // Die Zuhörer hängen am Element, bevor es im Dokument steht; der Editor
                    // entsteht erst danach und meldet sich mit wn-bereit.
                    leptos::html::div()
                        .class("editor")
                        .attr("data-wn-editor", "")
                        // Für Vorschläge, Auskunft und Korrekturen, die der Editor selbst holt.
                        .attr("data-datei", move || {
                            e.grund
                                .try_with(|g| g.as_ref().map(|g| g.datei.to_string()))
                                .flatten()
                                .or_else(|| e.datei.try_get().map(|d| d.to_string()))
                                .unwrap_or_default()
                        })
                        .node_ref(e.gast)
                        .on(Custom::new("wn-bereit"), move |_: web_sys::Event| e.lade(false))
                        .on(Custom::new("wn-pause"), move |ev: web_sys::Event| e.setze(detail(&ev)))
                        .on(Custom::new("wn-umbenennen"), move |ev: web_sys::Event| e.umbenennen(detail(&ev), 0))
                        .on(Custom::new("wn-marke"), move |ev: web_sys::Event| {
                            if let (Some(w), Ok(z)) = (e.werkstand, detail(&ev).parse::<usize>()) {
                                w.marke.set(Some(z));
                            }
                        })
                }}
            </Show>
            <Show when=move || e.referenz.get()>
                <crate::kurzreferenz::Kurzreferenz einfuegen/>
            </Show>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn umrechnung_mit_umlaut_und_zeichen_ausserhalb_der_grundebene() {
        // Zeile 2 enthält ein Ä (1 Einheit) und ein 𝜎 (2 Einheiten, außerhalb der BMP).
        let text = "quantity a [m]\r\nblock Ä: 𝜎 = 2*a\nend";
        // Zeile 1 hat 14 Zeichen, mit dem Zeilenende 15 Einheiten.
        assert_eq!(
            utf16_bereich(text, 2, 1, 5),
            Utf16Bereich { von: 15, bis: 20 }
        );
        // `𝜎` beginnt bei Spalte 10 und ist ein Zeichen lang: zwei Einheiten.
        assert_eq!(
            utf16_bereich(text, 2, 10, 1),
            Utf16Bereich { von: 24, bis: 26 }
        );
        // Danach `= 2*a`: Spalte 12 liegt eine Einheit weiter, als Zeichen zählen.
        assert_eq!(
            utf16_bereich(text, 2, 12, 1),
            Utf16Bereich { von: 27, bis: 28 }
        );
        // Dritte Zeile: 15 + 16 Zeichen in Zeile 2 (+1 für 𝜎) + 1 Zeilenende.
        assert_eq!(
            utf16_bereich(text, 3, 1, 3),
            Utf16Bereich { von: 33, bis: 36 }
        );
        // Hinter dem Text: am Ende.
        assert_eq!(utf16_bereich(text, 9, 1, 1).von, 36);
    }

    #[test]
    fn entwurf_kommt_nur_auf_unveraendertem_stand_zurueck() {
        let e = Entwurf {
            basis: "alt".to_owned(),
            text: "alt und mehr".to_owned(),
        };
        assert_eq!(entwurf_beim_laden(&e, "alt"), Some(true));
        assert_eq!(entwurf_beim_laden(&e, "anders"), Some(false));
        assert_eq!(entwurf_beim_laden(&e, "alt und mehr"), None);
    }

    #[test]
    fn json_text_maskiert() {
        assert_eq!(json_text("a\"b\\c\nd\u{1}"), "\"a\\\"b\\\\c\\nd\\u0001\"");
    }
}
