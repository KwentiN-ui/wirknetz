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
        .map(|m| {
            let b = utf16_bereich(text, m.stelle.zeile, m.stelle.spalte, m.stelle.laenge);
            let art = match m.art {
                Meldungsart::Eigen => "eigen",
                Meldungsart::Folge => "folge",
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
    let art = crate::teile::art(g.art);
    if g.beschreibung.is_empty() {
        format!("{} [{}], {art}", g.name, g.einheit)
    } else {
        format!("{}: {} [{}], {art}", g.name, g.beschreibung, g.einheit)
    }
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
            Self::Laedt => "lade …".to_owned(),
            Self::Gespeichert => "gespeichert".to_owned(),
            Self::NichtGespeichert { fehler: 1 } => "nicht gespeichert: 1 Fehler".to_owned(),
            Self::NichtGespeichert { fehler } => format!("nicht gespeichert: {fehler} Fehler"),
            Self::Veraltet => "nicht gespeichert: die Datei wurde inzwischen geändert".to_owned(),
            Self::NurLesen => "nicht gespeichert: der Server läuft nur lesend".to_owned(),
            Self::Fehler(f) => format!("nicht gespeichert: {f}"),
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

/// Zustand einer Codeansicht; alle Teile sind Signale oder gespeicherte Werte, daher `Copy`.
#[derive(Clone, Copy)]
struct Editor {
    datei: Memo<DateiPfad>,
    ebene: Memo<Option<BausteinName>>,
    zeile: Memo<Option<usize>>,
    werkstand: Option<Werkstand>,
    zustand: RwSignal<Speicherzustand>,
    /// Stand, auf dem der Text im Editor beruht.
    grundstand: RwSignal<Option<Ordnerstand>>,
    /// Der zuletzt gespeicherte (oder geladene) Text.
    gespeichert: StoredValue<String>,
    /// Der Text im Editor, wie er zuletzt gemeldet wurde.
    getippt: StoredValue<String>,
    gast: NodeRef<leptos::html::Div>,
    ladefehler: RwSignal<Option<String>>,
    uebersicht: StoredValue<Option<Dateiuebersicht>>,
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

    fn zeige(self, text: &str, meldungen: &[Meldung]) {
        self.datei.with_untracked(|d| {
            self.sende("wn-meldungen", &meldungen_json(text, d, meldungen));
        });
    }

    fn entwurf(self, meldungen: Option<Vec<Meldung>>) {
        if let Some(w) = self.werkstand {
            w.entwurf.set(meldungen);
        }
    }

    /// Text vom Server holen. `behalten`: derselbe Editor bleibt (Rückgängig, Schreibmarke);
    /// sonst ein frischer Zustand mit Sprung zur Zeile oder Ebene.
    fn lade(self, behalten: bool) {
        let Some(d) = self.datei.try_get_untracked() else {
            return;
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
            let geholt = match api::text_holen(TextAnfrage { datei: d.clone() }).await {
                Ok(Ok(t)) => t,
                Ok(Err(f)) => return self.ladefehler.set(Some(f.to_string())),
                Err(f) => return self.ladefehler.set(Some(f.to_string())),
            };
            let DateiText {
                stand,
                text,
                meldungen,
                ..
            } = geholt;
            self.ladefehler.set(None);
            if let Some(w) = self.werkstand {
                w.gesehen(stand);
            }
            self.entwurf(None);
            self.grundstand.set(Some(stand));
            self.gespeichert.set_value(text.clone());
            let gleich = self.getippt.with_value(|e| e == &text);
            self.getippt.set_value(text.clone());
            if !(behalten && gleich) {
                let detail = format!("{{\"text\":{},\"behalten\":{behalten}}}", json_text(&text));
                self.sende("wn-text", &detail);
            }
            self.zeige(&text, &meldungen);
            if let Some(u) = &u {
                self.sende("wn-woerter", &woerter_json(&u.groessen));
            }
            let ziel = self.zeile.get_untracked().or_else(|| {
                self.ebene
                    .with_untracked(|e| zeile_der_ebene(u.as_ref(), e.as_ref()))
            });
            self.uebersicht.set_value(u);
            if !behalten && let Some(z) = ziel {
                self.springe(z);
            }
            self.zustand.set(Speicherzustand::Gespeichert);
        });
    }

    /// Setzen nach einer Tipp-Pause; ohne eigenen Fehler wird gespeichert.
    fn setze(self, text: String) {
        let (Some(d), Some(Some(stand))) = (
            self.datei.try_get_untracked(),
            self.grundstand.try_get_untracked(),
        ) else {
            return;
        };
        self.getippt.set_value(text.clone());
        leptos::task::spawn_local(async move {
            let anfrage = SetzAnfrage {
                datei: d.clone(),
                stand,
                text: text.clone(),
            };
            match api::text_setzen(anfrage).await {
                Ok(Ok(Gesetzt::Gespeichert { stand, neu_gelesen })) => {
                    self.grundstand.set(Some(stand));
                    self.gespeichert.set_value(text.clone());
                    if let Some(w) = self.werkstand {
                        w.gesehen(stand);
                    }
                    self.entwurf(None);
                    let eigene: Vec<Meldung> = neu_gelesen
                        .into_iter()
                        .filter(|n| n.datei == d)
                        .flat_map(|n| n.meldungen)
                        .collect();
                    self.zeige(&text, &eigene);
                    self.zustand.set(Speicherzustand::Gespeichert);
                }
                Ok(Ok(Gesetzt::EigeneFehler { meldungen })) => {
                    self.zeige(&text, &meldungen);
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
                    {
                        self.zeige(&text, &p.meldungen);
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
        let Some(Some(grund)) = self.grundstand.try_get_untracked() else {
            return;
        };
        if neu <= grund {
            return;
        }
        let ungespeichert = self
            .gespeichert
            .with_value(|g| self.getippt.with_value(|e| g != e));
        if !ungespeichert {
            self.lade(true);
            return;
        }
        let Some(d) = self.datei.try_get_untracked() else {
            return;
        };
        leptos::task::spawn_local(async move {
            if let Ok(Ok(t)) = api::text_holen(TextAnfrage { datei: d }).await {
                if self.gespeichert.with_value(|g| g == &t.text) {
                    self.grundstand.set(Some(t.stand));
                } else {
                    self.zustand.set(Speicherzustand::Veraltet);
                }
            }
        });
    }

    /// "meinen Text behalten und erneut prüfen": auf den aktuellen Stand setzen.
    fn behalten(self) {
        leptos::task::spawn_local(async move {
            let Some(d) = self.datei.try_get_untracked() else {
                return;
            };
            if let Ok(Ok(t)) = api::text_holen(TextAnfrage { datei: d }).await {
                self.grundstand.set(Some(t.stand));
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
        let z = e.zustand.get();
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
                    "Die Datei wurde geändert, seit dieser Text geladen wurde. "
                    <button type="button" class="neu-laden" on:click=move |_| e.lade(false)>"neu laden"</button>
                    <button type="button" class="behalten" on:click=move |_| e.behalten()>"meinen Text behalten und erneut prüfen"</button>
                </div>
            }
        })
    };
    view! {
        <div class="code-kopf">{move || e.datei.get().to_string()} " · " {kopf}</div>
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
        grundstand: RwSignal::new(None),
        gespeichert: StoredValue::new(String::new()),
        getippt: StoredValue::new(String::new()),
        gast: NodeRef::new(),
        ladefehler: RwSignal::new(None),
        uebersicht: StoredValue::new(None),
    };
    let im_browser = RwSignal::new(false);
    Effect::new(move |_| im_browser.set(true));
    e.folge_spruengen();
    // Andere Datei im selben Editor: neu laden.
    Effect::new(move |vorher: Option<DateiPfad>| {
        let d = datei.get();
        if vorher.as_ref().is_some_and(|v| v != &d) {
            e.lade(false);
        }
        d
    });
    if let Some(w) = e.werkstand {
        Effect::new(move |_| e.neuer_stand(w.stand.get()));
    }
    view! {
        <div class="code">
            <Codekopf e/>
            <Show when=move || im_browser.get() fallback=|| view! { <p class="rest">"Lade den Editor …"</p> }>
                {move || {
                    // Die Zuhörer hängen am Element, bevor es im Dokument steht; der Editor
                    // entsteht erst danach und meldet sich mit wn-bereit.
                    leptos::html::div()
                        .class("editor")
                        .attr("data-wn-editor", "")
                        .node_ref(e.gast)
                        .on(Custom::new("wn-bereit"), move |_: web_sys::Event| e.lade(false))
                        .on(Custom::new("wn-pause"), move |ev: web_sys::Event| e.setze(detail(&ev)))
                        .on(Custom::new("wn-marke"), move |ev: web_sys::Event| {
                            if let (Some(w), Ok(z)) = (e.werkstand, detail(&ev).parse::<usize>()) {
                                w.marke.set(Some(z));
                            }
                        })
                }}
            </Show>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn umrechnung_mit_umlaut_und_zeichen_ausserhalb_der_grundebene() {
        // Zeile 2 enthält ein Ä (1 Einheit) und ein 𝜎 (2 Einheiten, außerhalb der BMP).
        let text = "groesse a [m]\r\nblock Ä: 𝜎 = 2*a\nende";
        // Zeile 1 hat 13 Zeichen, mit dem Zeilenende 14 Einheiten.
        assert_eq!(
            utf16_bereich(text, 2, 1, 5),
            Utf16Bereich { von: 14, bis: 19 }
        );
        // `𝜎` beginnt bei Spalte 10 und ist ein Zeichen lang: zwei Einheiten.
        assert_eq!(
            utf16_bereich(text, 2, 10, 1),
            Utf16Bereich { von: 23, bis: 25 }
        );
        // Danach `= 2*a`: Spalte 12 liegt eine Einheit weiter, als Zeichen zählen.
        assert_eq!(
            utf16_bereich(text, 2, 12, 1),
            Utf16Bereich { von: 26, bis: 27 }
        );
        // Dritte Zeile: 14 + 16 Zeichen in Zeile 2 (+1 für 𝜎) + 1 Zeilenende.
        assert_eq!(
            utf16_bereich(text, 3, 1, 4),
            Utf16Bereich { von: 32, bis: 36 }
        );
        // Hinter dem Text: am Ende.
        assert_eq!(utf16_bereich(text, 9, 1, 1).von, 36);
    }

    #[test]
    fn json_text_maskiert() {
        assert_eq!(json_text("a\"b\\c\nd\u{1}"), "\"a\\\"b\\\\c\\nd\\u0001\"");
    }
}
