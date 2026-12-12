//! Seite `/datei/<pfad>`: die Werkbank mit vier Feldern (M18 B1). Links der Baum, in der
//! Mitte Code (und mit B-2 das Bild der Ebene), rechts eine hohe Spalte, unten eine breite
//! Zeile. Breiten ziehbar, jedes Feld zuklappbar; die Breiten merkt sich der Browser, alles
//! andere steht in der Adresse.
//!
//! Schlüssel der Adresse: `vorwahl=bauen|fragen`, `ansicht=ebene|code|frage` (fehlt: Ebene,
//! in Fragen mit der Frage darüber; `frage` ist der Rechenweg), `ebene=<Baustein>` (fehlt: oberste Ebene),
//! `ort=<Pfad der Verwendung>`, `zeile=<n>` (Sprung im Code), dazu die Schlüssel der Frage.
//!
//! Die Vorwahl Fragen eines Modells hat die alte Adresse `/modell/<name>?…` (M18 B5): dort
//! zeigt dieselbe Werkbank Frage und Antwort rechts, den Verlauf unten und den Rechenweg
//! als Reiter der Mitte.

use std::fmt::Write as _;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_params_map, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{BausteinName, DateiPfad, Meldung, ModellName, Ordnerstand, TeilPfad};

use crate::api;
use crate::arbeit::{FrageBild, Fragestand, VerlaufZeile};
use crate::baum::Baum;
use crate::code::Codeansicht;
use crate::ebenenbild::{Bildstand, ELEMENT, Ebenenansicht, Wahl};
use crate::eigenschaften::Eigenschaften;
use crate::meldungen::Meldungsfeld;
use crate::teile::{Meldung as MeldungZeile, MeldungArt};

/// Abstand der Abfrage des Stands.
const STAND_TAKT_MS: u64 = 3000;

/// Was alle Felder der Werkbank teilen: der zuletzt gesehene Stand des Ordners, die Zeile
/// der Schreibmarke im Code und die Meldungen eines noch nicht gespeicherten Texts.
#[derive(Debug, Clone, Copy)]
pub struct Werkstand {
    /// Zuletzt gesehener Stand; steigt durch eigenes Speichern oder die Abfrage.
    pub stand: RwSignal<Ordnerstand>,
    /// Zeile der Schreibmarke im Code (ab 1).
    pub marke: RwSignal<Option<usize>>,
    /// Sprung im offenen Code zu dieser Zeile; jedes Setzen springt, auch zur selben Zeile.
    pub sprung: RwSignal<Option<usize>>,
    /// Meldungen des Texts im Editor, solange er wegen Fehlern nicht gespeichert ist.
    pub entwurf: RwSignal<Option<Vec<Meldung>>>,
}

impl Werkstand {
    fn neu() -> Self {
        Self {
            stand: RwSignal::new(Ordnerstand::ANFANG),
            marke: RwSignal::new(None),
            sprung: RwSignal::new(None),
            entwurf: RwSignal::new(None),
        }
    }

    /// Ein Stand wurde gesehen (eigenes Speichern oder Abfrage); nur ein neuerer zählt.
    pub fn gesehen(&self, stand: Ordnerstand) {
        if self.stand.get_untracked() < stand {
            self.stand.set(stand);
        }
    }

    /// Fragt den Stand alle paar Sekunden und bei Fokus des Fensters ab. Nur im Browser.
    fn beobachte(self) {
        let frage = move || {
            leptos::task::spawn_local(async move {
                if let Ok(s) = api::stand_holen().await {
                    self.gesehen(s);
                }
            });
        };
        Effect::new(move |_| {
            frage();
            let takt =
                set_interval_with_handle(frage, std::time::Duration::from_millis(STAND_TAKT_MS))
                    .ok();
            let fokus = window_event_listener(leptos::ev::focus, move |_| frage());
            on_cleanup(move || {
                if let Some(t) = takt {
                    t.clear();
                }
                fokus.remove();
            });
        });
    }
}

/// Zeichen, die im Pfad der Adresse kodiert werden: alles außer Buchstaben, Ziffern und
/// `-._~/` sowie den Zeichen, die ein Pfadglied ohnehin tragen darf.
fn bleibt_im_pfad(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-._~/!$&'()*+,;=@".contains(c)
}

/// Pfad einer Datei für die Adresse, je Glied prozentkodiert (UTF-8).
#[must_use]
pub fn pfad_kodiert(pfad: &DateiPfad) -> String {
    kodiert(pfad.als_str())
}

fn kodiert(text: &str) -> String {
    let mut aus = String::new();
    for c in text.chars() {
        if bleibt_im_pfad(c) {
            aus.push(c);
        } else {
            let mut puffer = [0_u8; 4];
            for b in c.encode_utf8(&mut puffer).bytes() {
                let _ = write!(aus, "%{b:02X}");
            }
        }
    }
    aus
}

/// Pfad der Seite eines Modells: `/modell/<name>`, der Name als ein Pfadglied kodiert (ein
/// Modell im Unterordner `federn/reihe` steht als `federn%2Freihe` darin).
#[must_use]
pub fn modell_pfad(modell: &ModellName) -> String {
    let mut aus = String::from("/modell/");
    for c in modell.als_str().chars() {
        if c != '/' && bleibt_im_pfad(c) {
            aus.push(c);
        } else {
            let mut puffer = [0_u8; 4];
            for b in c.encode_utf8(&mut puffer).bytes() {
                let _ = write!(aus, "%{b:02X}");
            }
        }
    }
    aus
}

/// Pfad der Datei aus dem Parameter der Adresse. Der Router liefert ihn auf dem Server ganz
/// dekodiert, im Browser nach `decodeURI`, das `#` und `?` kodiert lässt; beides gibt
/// denselben Pfad.
#[must_use]
pub fn pfad_aus_adresse(param: &str) -> Option<DateiPfad> {
    let text = param.replace("%23", "#").replace("%3F", "?");
    DateiPfad::neu(&text).ok()
}

/// Adresse der Werkbank für eine Datei mit diesen Schlüsseln.
#[must_use]
pub fn datei_adresse(pfad: &DateiPfad, abfrage: &ParamsMap) -> String {
    format!("/datei/{}{}", pfad_kodiert(pfad), abfrage.to_query_string())
}

/// Adresse der Werkbank für eine Datei in dieser Vorwahl. Fragen an ein Modell gehen über
/// `/modell/<name>`, alles andere über `/datei/<pfad>`.
#[must_use]
pub fn werkbank_adresse(pfad: &DateiPfad, abfrage: &ParamsMap, vorwahl: Vorwahl) -> String {
    let mut q = abfrage.clone();
    q.remove("vorwahl");
    let modell = pfad.modell();
    let eigene_seite = DateiPfad::aus_modell(&modell).ok().as_ref() == Some(pfad);
    match vorwahl {
        Vorwahl::Fragen if eigene_seite => {
            format!("{}{}", modell_pfad(&modell), q.to_query_string())
        }
        Vorwahl::Fragen => {
            q.insert("vorwahl", "fragen".to_owned());
            datei_adresse(pfad, &q)
        }
        Vorwahl::Bauen => datei_adresse(pfad, &q),
    }
}

/// Die geltende Vorwahl, für Adressen, die in ihr bleiben. Die Werkbank stellt sie bereit.
#[derive(Debug, Clone, Copy)]
pub struct Vorwahlstand(pub Memo<Vorwahl>);

impl Vorwahlstand {
    /// Adresse einer Datei in der geltenden Vorwahl.
    #[must_use]
    pub fn adresse(&self, pfad: &DateiPfad, abfrage: &ParamsMap) -> String {
        werkbank_adresse(pfad, abfrage, self.0.get_untracked())
    }
}

/// Adresse einer Datei in der Vorwahl des Zusammenhangs (ohne Werkbank: Bauen). Beim Anlegen
/// einer Komponente aufrufen, nicht in einem Ereignis.
pub(crate) fn adresser() -> impl Fn(&DateiPfad, &ParamsMap) -> String + Clone + Send + Sync {
    let v = use_context::<Vorwahlstand>();
    move |pfad, q| v.map_or_else(|| datei_adresse(pfad, q), |v| v.adresse(pfad, q))
}

/// Reiter der Mitte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ansicht {
    Ebene,
    Code,
    Frage,
    /// Das Gitter der Punkte.
    Punkte,
    /// Verlauf über x: die gelösten Felder der Frage über ihrer Laufgröße.
    Lauf,
    /// Ein offenes Werkzeug (Skizze …), Name in der Adresse.
    Werkzeug,
}

impl Ansicht {
    /// In beiden Vorwahlen zuerst die Ebene: in Fragen mit der Frage darüber (ihre
    /// Elemente hervorgehoben, Werte daran), auf der Karte, die der Nutzer vom Bauen kennt.
    fn standard(_vorwahl: Vorwahl) -> Self {
        Self::Ebene
    }

    fn aus_abfrage(abfrage: &ParamsMap, vorwahl: Vorwahl) -> Self {
        match (abfrage.get_str("ansicht"), vorwahl) {
            (Some("code"), _) => Self::Code,
            (Some("punkte"), _) => Self::Punkte,
            (Some("werkzeug"), _)
                if abfrage
                    .get_str(crate::werkzeugrahmen::WERKZEUG_SCHLUESSEL)
                    .is_some() =>
            {
                Self::Werkzeug
            }
            (Some("ebene"), _) | (Some("frage" | "lauf"), Vorwahl::Bauen) => Self::Ebene,
            (Some("frage"), Vorwahl::Fragen) => Self::Frage,
            (Some("lauf"), Vorwahl::Fragen) => Self::Lauf,
            (Some(_) | None, v) => Self::standard(v),
        }
    }

    const fn wert(self) -> &'static str {
        match self {
            Self::Ebene => "ebene",
            Self::Code => "code",
            Self::Frage => "frage",
            Self::Punkte => "punkte",
            Self::Lauf => "lauf",
            Self::Werkzeug => "werkzeug",
        }
    }
}

/// Die Datei der Werkbank, für Teile, die nicht am Bild hängen (etwa „als Punkt speichern“).
#[derive(Clone, Copy)]
pub(crate) struct Dateistand(pub(crate) Memo<DateiPfad>);

/// Vorwahl der Werkbank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vorwahl {
    /// Modell bauen: Code, Eigenschaften, Meldungen.
    Bauen,
    /// Fragen stellen: Frage, Antwort, Verlauf.
    Fragen,
}

impl Vorwahl {
    fn aus_abfrage(abfrage: &ParamsMap, standard: Self) -> Self {
        match abfrage.get_str("vorwahl") {
            Some("fragen") => Self::Fragen,
            Some("bauen") => Self::Bauen,
            _ => standard,
        }
    }
}

/// Ein Feld der Werkbank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feld {
    Links,
    Rechts,
    Unten,
}

/// Breiten der Felder in Pixeln und welche zugeklappt sind; im Browser gemerkt.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Masse {
    links: f64,
    rechts: f64,
    unten: f64,
    links_zu: bool,
    rechts_zu: bool,
    unten_zu: bool,
}

impl Masse {
    /// Anfang je Vorwahl und Fenstergröße: in Fragen bekommt das Bild in der Mitte den
    /// meisten Platz; Frage und Antwort je etwa ein Viertel der Breite, der Verlauf gut ein
    /// Drittel der Höhe, sobald einer gewählt ist.
    fn anfang(vorwahl: Vorwahl, fenster: (f64, f64)) -> Self {
        let (breite, hoehe) = fenster;
        match vorwahl {
            Vorwahl::Bauen => Self {
                links: 240.0,
                rechts: 320.0,
                unten: 180.0,
                links_zu: false,
                rechts_zu: false,
                unten_zu: false,
            },
            Vorwahl::Fragen => Self {
                links: (breite * 0.25).clamp(280.0, 440.0),
                rechts: (breite * 0.26).clamp(280.0, 500.0),
                unten: (hoehe * 0.36).clamp(200.0, 420.0),
                links_zu: false,
                rechts_zu: false,
                unten_zu: false,
            },
        }
    }

    /// Schlüssel im Speicher des Browsers, je Vorwahl.
    const fn schluessel(vorwahl: Vorwahl) -> &'static str {
        match vorwahl {
            Vorwahl::Bauen => "wirknetz.felder",
            Vorwahl::Fragen => "wirknetz.felder.fragen4",
        }
    }
    const ZU: f64 = 28.0;

    fn als_text(&self) -> String {
        format!(
            "{} {} {} {} {} {}",
            self.links,
            self.rechts,
            self.unten,
            u8::from(self.links_zu),
            u8::from(self.rechts_zu),
            u8::from(self.unten_zu)
        )
    }

    fn aus_text(text: &str) -> Option<Self> {
        let mut teile = text.split(' ');
        let mut zahl = || teile.next()?.parse::<f64>().ok().filter(|z| z.is_finite());
        let m = Self {
            links: zahl()?.clamp(120.0, 900.0),
            rechts: zahl()?.clamp(160.0, 1200.0),
            unten: zahl()?.clamp(60.0, 900.0),
            links_zu: zahl()? > 0.5,
            rechts_zu: zahl()? > 0.5,
            unten_zu: zahl()? > 0.5,
        };
        Some(m)
    }

    /// Gitter der Werkbank; `unten_leer` klappt die untere Zeile zu, solange sie nichts zu
    /// zeigen hat (Fragen ohne gewählten Verlauf).
    fn stil(&self, unten_leer: bool) -> String {
        let breite = |zu: bool, w: f64| if zu { Self::ZU } else { w };
        format!(
            "grid-template-columns: {}px 6px minmax(0, 1fr) 6px {}px; grid-template-rows: minmax(0, 1fr) 6px {}px;",
            breite(self.links_zu, self.links),
            breite(self.rechts_zu, self.rechts),
            breite(self.unten_zu || unten_leer, self.unten)
        )
    }

    /// Bild groß: alle Seitenfelder zu; noch einmal stellt den Zustand davor wieder her.
    fn bild_gross(&mut self, vorher: &mut Option<(bool, bool, bool)>) {
        let alle_zu = self.links_zu && self.rechts_zu && self.unten_zu;
        if alle_zu {
            let (l, r, u) = vorher.take().unwrap_or((false, false, false));
            self.links_zu = l;
            self.rechts_zu = r;
            self.unten_zu = u;
        } else {
            *vorher = Some((self.links_zu, self.rechts_zu, self.unten_zu));
            self.links_zu = true;
            self.rechts_zu = true;
            self.unten_zu = true;
        }
    }

    fn zu(&self, feld: Feld) -> bool {
        match feld {
            Feld::Links => self.links_zu,
            Feld::Rechts => self.rechts_zu,
            Feld::Unten => self.unten_zu,
        }
    }

    fn umschalten(&mut self, feld: Feld) {
        match feld {
            Feld::Links => self.links_zu = !self.links_zu,
            Feld::Rechts => self.rechts_zu = !self.rechts_zu,
            Feld::Unten => self.unten_zu = !self.unten_zu,
        }
    }
}

/// Innere Größe des Browserfensters; auf dem Server eine übliche.
fn fenstermass() -> (f64, f64) {
    let w = web_sys::window();
    let zahl = |v: Option<web_sys::wasm_bindgen::JsValue>, sonst: f64| {
        v.and_then(|v| v.as_f64()).unwrap_or(sonst)
    };
    (
        zahl(w.as_ref().and_then(|w| w.inner_width().ok()), 1600.0),
        zahl(w.as_ref().and_then(|w| w.inner_height().ok()), 1000.0),
    )
}

fn speicher() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Laufendes Ziehen an einem Trenner: Feld, Lage des Zeigers und Maß beim Anfang.
#[derive(Debug, Clone, Copy)]
struct Zug {
    feld: Feld,
    zeiger: f64,
    mass: f64,
}

/// Die Felder mit ziehbaren Trennern.
#[component]
fn Felder(
    #[prop(into)] links: ViewFn,
    #[prop(into)] mitte: ViewFn,
    #[prop(into)] rechts: ViewFn,
    #[prop(into)] unten: ViewFn,
    titel_links: Signal<&'static str>,
    titel_rechts: Signal<&'static str>,
    titel_unten: Signal<&'static str>,
    /// Die untere Zeile hat nichts zu zeigen und steht nur als Kopf da.
    unten_leer: Signal<bool>,
    vorwahl: Memo<Vorwahl>,
) -> impl IntoView {
    // Auf dem Server ohne Fenster: eine übliche Größe; im Browser gleich ersetzt.
    let masse = RwSignal::new(Masse::anfang(vorwahl.get_untracked(), (1600.0, 1000.0)));
    let vor_gross = StoredValue::new(None::<(bool, bool, bool)>);
    let zug = StoredValue::new(None::<Zug>);
    Effect::new(move |_| {
        let v = vorwahl.get();
        let m = speicher()
            .and_then(|s| s.get_item(Masse::schluessel(v)).ok().flatten())
            .and_then(|t| Masse::aus_text(&t))
            .unwrap_or_else(|| Masse::anfang(v, fenstermass()));
        masse.set(m);
    });
    let merke = move || {
        if let Some(s) = speicher() {
            let _ = s.set_item(
                Masse::schluessel(vorwahl.get_untracked()),
                &masse.get_untracked().als_text(),
            );
        }
    };
    let ziehen = move |ev: leptos::ev::PointerEvent| {
        let Some(z) = zug.get_value() else {
            return;
        };
        let (zeiger, vorzeichen) = match z.feld {
            Feld::Links => (f64::from(ev.client_x()), 1.0),
            Feld::Rechts => (f64::from(ev.client_x()), -1.0),
            Feld::Unten => (f64::from(ev.client_y()), -1.0),
        };
        let neu = z.mass + vorzeichen * (zeiger - z.zeiger);
        masse.update(|m| match z.feld {
            Feld::Links => m.links = neu.clamp(120.0, 900.0),
            Feld::Rechts => m.rechts = neu.clamp(160.0, 1200.0),
            Feld::Unten => m.unten = neu.clamp(60.0, 900.0),
        });
    };
    let loslassen = move |_: leptos::ev::PointerEvent| {
        if zug.get_value().is_some() {
            zug.set_value(None);
            merke();
        }
    };
    Effect::new(move |_| {
        let hoerer = [
            window_event_listener(leptos::ev::pointermove, ziehen),
            window_event_listener(leptos::ev::pointerup, loslassen),
            window_event_listener(leptos::ev::pointercancel, loslassen),
        ];
        on_cleanup(move || {
            for h in hoerer {
                h.remove();
            }
        });
    });
    let fasse = move |feld: Feld| {
        move |ev: leptos::ev::PointerEvent| {
            let m = masse.get_untracked();
            if m.zu(feld) {
                return;
            }
            ev.prevent_default();
            let (zeiger, mass) = match feld {
                Feld::Links => (f64::from(ev.client_x()), m.links),
                Feld::Rechts => (f64::from(ev.client_x()), m.rechts),
                Feld::Unten => (f64::from(ev.client_y()), m.unten),
            };
            zug.set_value(Some(Zug { feld, zeiger, mass }));
        }
    };
    let klappe = move |feld: Feld| {
        move |_| {
            masse.update(|m| m.umschalten(feld));
            merke();
        }
    };
    let zu = move |feld: Feld| move || masse.get().zu(feld);
    let gross = move || {
        masse.update(|m| vor_gross.update_value(|v| m.bild_gross(v)));
        merke();
    };
    let ist_gross = move || masse.with(|m| m.links_zu && m.rechts_zu && m.unten_zu);
    let zeichen = move |feld: Feld| {
        move || {
            let zu = masse.get().zu(feld);
            match (feld, zu) {
                (Feld::Links, false) | (Feld::Rechts, true) => "◀",
                (Feld::Links, true) | (Feld::Rechts, false) => "▶",
                (Feld::Unten, false) => "▼",
                (Feld::Unten, true) => "▲",
            }
        }
    };
    view! {
        <div class="werkbank" style=move || masse.get().stil(unten_leer.get())>
            <section class="feld links" class:zu=zu(Feld::Links) data-feld="links">
                <div class="feld-kopf">
                    <span class="feld-titel">{titel_links}</span>
                    <button type="button" class="klappe" title=t!("Feld zu- oder aufklappen", "Collapse or expand panel") on:click=klappe(Feld::Links)>{zeichen(Feld::Links)}</button>
                </div>
                <div class="feld-inhalt">{links.run()}</div>
            </section>
            <div class="trenner senkrecht" data-trenner="links" on:pointerdown=fasse(Feld::Links)></div>
            <section class="feld mitte" data-feld="mitte" on:dblclick=move |ev| {
                // Doppelklick auf die Reiterleiste: Bild groß.
                use web_sys::wasm_bindgen::JsCast as _;
                let auf_reitern = ev
                    .target()
                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                    .is_some_and(|e| e.closest("nav.reiter").ok().flatten().is_some());
                if auf_reitern {
                    gross();
                }
            }>
                <button
                    type="button"
                    class="bild-gross"
                    data-bild-gross=""
                    class:aktiv=ist_gross
                    title=t!("Bild groß: Seitenfelder zu- und wieder aufklappen (auch Doppelklick auf die Reiter)", "Large picture: collapse and expand the side panels (also double-click on the tabs)")
                    on:click=move |_| gross()
                >
                    {move || if ist_gross() { t!("⇲ zurück", "⇲ back") } else { t!("⛶ Bild groß", "⛶ Large picture") }}
                </button>
                {mitte.run()}
            </section>
            <div class="trenner senkrecht" data-trenner="rechts" on:pointerdown=fasse(Feld::Rechts)></div>
            <section class="feld rechts" class:zu=zu(Feld::Rechts) data-feld="rechts">
                <div class="feld-kopf">
                    <button type="button" class="klappe" title=t!("Feld zu- oder aufklappen", "Collapse or expand panel") on:click=klappe(Feld::Rechts)>{zeichen(Feld::Rechts)}</button>
                    <span class="feld-titel">{titel_rechts}</span>
                </div>
                <div class="feld-inhalt">{rechts.run()}</div>
            </section>
            <div class="trenner waagrecht" data-trenner="unten" on:pointerdown=fasse(Feld::Unten)></div>
            <section class="feld unten" class:zu=zu(Feld::Unten) class:leer=move || unten_leer.get() data-feld="unten">
                <div class="feld-kopf">
                    <span class="feld-titel">{titel_unten}</span>
                    <button type="button" class="klappe" class:verborgen=move || unten_leer.get() title=t!("Feld zu- oder aufklappen", "Collapse or expand panel") on:click=klappe(Feld::Unten)>{zeichen(Feld::Unten)}</button>
                </div>
                <div class="feld-inhalt">{unten.run()}</div>
            </section>
        </div>
    }
}

/// Die Werkbank einer Datei.
#[component]
pub fn Werkbankseite() -> impl IntoView {
    let params = use_params_map();
    let abfrage = use_query_map();
    let pfad =
        Memo::new(move |_| params.with(|p| p.get("pfad").and_then(|t| pfad_aus_adresse(&t))));
    // Nur der Wechsel zwischen gültig und ungültig baut die Werkbank neu, nicht der
    // Wechsel der Datei.
    view! {
        <Show
            when=move || pfad.with(Option::is_some)
            fallback=|| view! {
                <crate::Kopfleiste/>
                <div class="blatt"><MeldungZeile art=MeldungArt::Fehler text=t!("Kein gültiger Dateipfad in der Adresse", "No valid file path in the address").to_owned()/></div>
            }
        >
            {move || pfad.get_untracked().map(|start| view! { <Werkbank start pfad abfrage standard=Vorwahl::Bauen/> })}
        </Show>
    }
}

/// Seite `/modell/<name>`: die Werkbank der Datei `<name>.wn` in der Vorwahl Fragen.
#[component]
pub fn Modellseite() -> impl IntoView {
    let params = use_params_map();
    let abfrage = use_query_map();
    let pfad = Memo::new(move |_| {
        params
            .with(|p| p.get("name"))
            .and_then(|n| DateiPfad::aus_modell(&ModellName::neu(n)).ok())
    });
    view! {
        <Show
            when=move || pfad.with(Option::is_some)
            fallback=|| view! {
                <crate::Kopfleiste/>
                <div class="blatt"><MeldungZeile art=MeldungArt::Fehler text=t!("Kein gültiger Modellname in der Adresse", "No valid model name in the address").to_owned()/></div>
            }
        >
            {move || pfad.get_untracked().map(|start| view! { <Werkbank start pfad abfrage standard=Vorwahl::Fragen/> })}
        </Show>
    }
}

#[component]
fn Werkbank(
    start: DateiPfad,
    pfad: Memo<Option<DateiPfad>>,
    abfrage: Memo<ParamsMap>,
    /// Vorwahl ohne Schlüssel in der Adresse.
    standard: Vorwahl,
) -> impl IntoView {
    let werkstand = Werkstand::neu();
    provide_context(werkstand);
    werkstand.beobachte();
    let datei = Memo::new(move |_| pfad.get().unwrap_or_else(|| start.clone()));
    let vorwahl = Memo::new(move |_| abfrage.with(|q| Vorwahl::aus_abfrage(q, standard)));
    let vorwahlstand = Vorwahlstand(vorwahl);
    provide_context(vorwahlstand);
    provide_context(crate::gespeichert::FrageNeu::neu());
    // Vor dem Stand der Frage: Er rechnet nach jedem Befehl neu.
    let bildstand = Bildstand::neu();
    provide_context(bildstand);
    crate::zeichnen::Bearbeiten::bereitstellen(werkstand, bildstand);
    Fragestand::bereitstellen(
        Memo::new(move |_| datei.get().modell()),
        Memo::new(move |_| vorwahl.get() == Vorwahl::Fragen),
    );
    // Eine Auswahl für alle Werkzeuge der Antwort; die x-Achse des Verlaufs folgt ihr.
    let antwortstand = use_context::<crate::werkzeuge::Antwortstand>();
    crate::auswahl::Auswahl::bereitstellen(
        antwortstand
            .as_ref()
            .map(crate::werkzeuge::verlauf_folgt_auswahl),
    );
    crate::werkzeuge::Werkzeugwahl::bereitstellen(abfrage);
    provide_context(crate::finder::FinderGesucht(RwSignal::new(None)));
    provide_context(crate::gitter::PunktStart(RwSignal::new(None)));
    provide_context(Dateistand(datei));
    let finder_offen = RwSignal::new(false);
    provide_context(crate::finder::FinderOffen(finder_offen));
    // Links in Fragen: die Frage, daneben als Reiter der Baum.
    let links_baum = RwSignal::new(false);
    let ebene = Memo::new(move |_| abfrage.with(|q| q.get("ebene").map(BausteinName::neu)));
    let zeile = Memo::new(move |_| {
        abfrage.with(|q| q.get_str("zeile").and_then(|z| z.parse::<usize>().ok()))
    });
    let ort = Memo::new(move |_| abfrage.with(|q| q.get("ort").map(TeilPfad::neu)));
    let wahl = Memo::new(move |_| abfrage.with(|q| q.get_str(ELEMENT).and_then(Wahl::aus_wert)));
    let ansicht = Memo::new(move |_| abfrage.with(|q| Ansicht::aus_abfrage(q, vorwahl.get())));
    // Ein Reiter wird erst gebaut, wenn er zum ersten Mal gezeigt wird, und bleibt dann
    // stehen. In Bauen stehen Ebene und Code von Anfang an (der Code folgt der Schreibmarke).
    // In Fragen zeichnet der Server die Ebene nicht: Ihre Ressource entstünde dort in
    // anderer Reihenfolge als beim Hydrieren (die Werkzeuge der Antwort legen eigene an),
    // und das Hydrieren bräche ab. Der Effekt darunter baut sie gleich danach im Browser.
    let besucht = RwSignal::new({
        let a = ansicht.get_untracked();
        let bauen = vorwahl.get_untracked() == Vorwahl::Bauen;
        [
            bauen,
            bauen || a == Ansicht::Code,
            a == Ansicht::Frage,
            a == Ansicht::Punkte,
            a == Ansicht::Lauf,
            a == Ansicht::Werkzeug,
        ]
    });
    Effect::new(move |_| {
        let i = match ansicht.get() {
            Ansicht::Ebene => 0,
            Ansicht::Code => 1,
            Ansicht::Frage => 2,
            Ansicht::Punkte => 3,
            Ansicht::Lauf => 4,
            Ansicht::Werkzeug => 5,
        };
        if besucht.with_untracked(|b| b.get(i) == Some(&false)) {
            besucht.update(|b| {
                if let Some(x) = b.get_mut(i) {
                    *x = true;
                }
            });
        }
    });
    let da = move |i: usize| Memo::new(move |_| besucht.with(|b| b.get(i) == Some(&true)));
    let (ebene_da, code_da, frage_da, punkte_da, lauf_da) = (da(0), da(1), da(2), da(3), da(4));
    let werkzeug_da = da(5);
    let werkzeug_name =
        Memo::new(move |_| abfrage.with(|q| q.get(crate::werkzeugrahmen::WERKZEUG_SCHLUESSEL)));
    let navigate = leptos_router::hooks::use_navigate();
    // Wechsel des Reiters: die Auswahl geht mit. Zum Code springt die Schreibmarke auf die
    // Zeile des gewählten Elements; zurück zum Bild wird das Element unter der
    // Schreibmarke gewählt.
    let wechsle = move |ziel: Ansicht| {
        {
            if ansicht.get_untracked() == ziel {
                return;
            }
            let mut q = abfrage.get_untracked();
            q.remove("ansicht");
            if ziel != Ansicht::standard(vorwahl.get_untracked()) {
                q.insert("ansicht", ziel.wert().to_owned());
            }
            match ziel {
                Ansicht::Frage | Ansicht::Punkte | Ansicht::Lauf | Ansicht::Werkzeug => {}
                Ansicht::Code => {
                    // Steht die Schreibmarke schon im gewählten Element, bleibt sie dort.
                    let marke = werkstand.marke.get_untracked();
                    if let Some(z) = wahl
                        .get_untracked()
                        .and_then(|w| bildstand.knoten(&w))
                        .filter(|k| {
                            !marke.is_some_and(|m| (k.zeilen.erste..=k.zeilen.letzte).contains(&m))
                        })
                        .map(|k| k.zeilen.erste)
                    {
                        request_animation_frame(move || werkstand.sprung.set(Some(z)));
                    }
                }
                Ansicht::Ebene => {
                    if let Some(w) = werkstand
                        .marke
                        .get_untracked()
                        .and_then(|z| bildstand.element_auf_zeile(z))
                    {
                        q.remove(ELEMENT);
                        q.insert(ELEMENT, w.als_wert());
                    }
                }
            }
            navigate(
                &vorwahlstand.adresse(&datei.get_untracked(), &q),
                NavigateOptions::default(),
            );
        }
    };
    let reiter = {
        let wechsle = wechsle.clone();
        move |ziel: Ansicht| {
            let wechsle = wechsle.clone();
            move |_| wechsle(ziel)
        }
    };
    let zum_werkzeug = reiter(Ansicht::Werkzeug);
    let ist_ansicht = move |a: Ansicht| move || ansicht.get() == a;
    // Die Karten der Verläufe im Ergebniskopf öffnen „Verlauf über x“.
    provide_context(crate::lauf::LaufZeigen(Callback::new(move |()| {
        wechsle(Ansicht::Lauf);
    })));
    // Titel des Reiters „Verlauf über x“, solange die Antwort Verläufe hat; die Karten im
    // Ergebniskopf setzen ihn (die Antwort steht erst unterhalb der Werkbank bereit).
    let lauf_reiter = crate::lauf::LaufReiter(RwSignal::new(None));
    provide_context(lauf_reiter);
    let hat_lauf = Memo::new(move |_| lauf_reiter.0.with(Option::is_some));
    let lauf_titel = move || {
        lauf_reiter
            .0
            .get()
            .unwrap_or_else(|| crate::lauf::reitertitel(None))
    };
    // Wechsel der Datei: der Entwurf gehört zur alten.
    Effect::new(move |_| {
        datei.track();
        werkstand.entwurf.set(None);
    });

    // Wechsel der Vorwahl: Frage, Ebene und Auswahl bleiben, der Reiter folgt der Vorwahl.
    let vorwahl_link = move |v: Vorwahl| {
        move || {
            let mut q = abfrage.get();
            q.remove("ansicht");
            werkbank_adresse(&datei.get(), &q, v)
        }
    };
    let ist = move |v: Vorwahl| move || vorwahl.get() == v;
    let titel_links = Signal::derive(move || match vorwahl.get() {
        Vorwahl::Bauen => t!("Modell", "Model"),
        Vorwahl::Fragen => t!("Frage", "Question"),
    });
    let titel_rechts = Signal::derive(move || match vorwahl.get() {
        Vorwahl::Bauen => t!("Eigenschaften", "Properties"),
        Vorwahl::Fragen => t!("Antwort", "Answer"),
    });
    // Fragen ohne gewählten Verlauf: die untere Zeile ist nur ein Kopf mit dem Hinweis.
    let verlauf_wahl = use_context::<crate::verlauf::VerlaufStand>().map(|v| v.wahl);
    let wahlverlauf = use_context::<crate::wahlverlauf::WahlverlaufStand>();
    let meldungen_leer = crate::meldungen::MeldungenLeer(RwSignal::new(false));
    provide_context(meldungen_leer);
    let unten_leer = Signal::derive(move || match vorwahl.get() {
        Vorwahl::Fragen => {
            !verlauf_wahl.is_some_and(|w| w.with(Option::is_some))
                && !wahlverlauf.is_some_and(|w| w.gewaehlt())
        }
        Vorwahl::Bauen => meldungen_leer.0.get(),
    });
    let titel_unten = Signal::derive(move || match vorwahl.get() {
        Vorwahl::Bauen if unten_leer.get() => t!("Meldungen: keine", "Messages: none"),
        Vorwahl::Bauen => t!("Meldungen", "Messages"),
        Vorwahl::Fragen if unten_leer.get() => {
            t!(
                "Verlauf: einen Eingang in „Einfluss“ oder eine bekannte Größe der Frage anklicken",
                "Plot: click an input in “Influence” or a known quantity of the question"
            )
        }
        Vorwahl::Fragen => t!("Verlauf", "Plot"),
    });

    view! {
        <crate::Kopfleiste>
            <crate::baum::Dateiwahl datei/>
            <nav class="vorwahl" aria-label=t!("Vorwahl", "Mode")>
                <a href=vorwahl_link(Vorwahl::Bauen) class:aktiv=ist(Vorwahl::Bauen) data-vorwahl="bauen">{t!("Bauen", "Build")}</a>
                <a href=vorwahl_link(Vorwahl::Fragen) class:aktiv=ist(Vorwahl::Fragen) data-vorwahl="fragen">{t!("Fragen", "Ask")}</a>
            </nav>
            <button type="button" class="finder-knopf" title=t!("Größen, Blöcke, Bausteine und Dateien finden", "Find quantities, blocks, components and files") on:click=move |_| finder_offen.set(true)>
                {t!("Suchen …", "Search …")} <kbd>{t!("Strg+K", "Ctrl+K")}</kbd>
            </button>
        </crate::Kopfleiste>
        <crate::finder::Finder datei abfrage offen=finder_offen/>
        <Show when=move || vorwahl.get() == Vorwahl::Fragen>
            <crate::werkzeuge::MitErsterAntwort>
                <crate::werkzeuge::Ergebniskopf/>
            </crate::werkzeuge::MitErsterAntwort>
        </Show>
        <Felder
            titel_links
            titel_rechts
            titel_unten
            unten_leer
            vorwahl
            links=move || {
                view! {
                    {move || match vorwahl.get() {
                        Vorwahl::Bauen => view! { <Baum datei/> }.into_any(),
                        Vorwahl::Fragen => view! {
                            <nav class="reiter klein" aria-label=t!("Links", "Left")>
                                <button type="button" class="reiter-knopf" class:aktiv=move || !links_baum.get() data-links="frage" on:click=move |_| links_baum.set(false)>{t!("Frage", "Question")}</button>
                                <button type="button" class="reiter-knopf" class:aktiv=move || links_baum.get() data-links="modell" title=t!("Fragen, Skizzen, Bausteine und Teile der offenen Datei", "Questions, sketches, components and parts of the open file") on:click=move |_| links_baum.set(true)>{t!("Modell", "Model")}</button>
                            </nav>
                            <div class="reiter-inhalt frage-links" class:verborgen=move || links_baum.get()>
                                <crate::arbeit::FrageTabelle/>
                            </div>
                            <div class="reiter-inhalt" class:verborgen=move || !links_baum.get()>
                                <Baum datei/>
                            </div>
                        }
                        .into_any(),
                    }}
                }
                .into_any()
            }
            mitte=move || {
                view! {
                    <nav class="reiter" aria-label=t!("Ansicht", "View")>
                        <button type="button" class="reiter-knopf" class:aktiv=ist_ansicht(Ansicht::Ebene) data-ansicht="ebene" on:click=reiter(Ansicht::Ebene)>{t!("Ebene", "Level")}</button>
                        <button type="button" class="reiter-knopf" class:aktiv=ist_ansicht(Ansicht::Code) data-ansicht="code" on:click=reiter(Ansicht::Code)>"Code"</button>
                        <button type="button" class="reiter-knopf" class:aktiv=ist_ansicht(Ansicht::Punkte) data-ansicht="punkte" title=t!("Die Punkte des Modells als Gitter: Zeilen sind Größen, Spalten Punkte", "The model's points as a grid: rows are quantities, columns points") on:click=reiter(Ansicht::Punkte)>{t!("Punkte", "Points")}</button>
                        {let zum_werkzeug = zum_werkzeug.clone(); move || werkzeug_name.get().map(|n| view! {
                            <button type="button" class="reiter-knopf reiter-werkzeug" class:aktiv=ist_ansicht(Ansicht::Werkzeug) data-ansicht="werkzeug" title=t!("Das offene Werkzeug", "The open tool") on:click=zum_werkzeug.clone()>{format!("⬠ {n}")}</button>
                        })}
                        <button type="button" class="reiter-knopf" class:aktiv=ist_ansicht(Ansicht::Frage) class:verborgen=move || vorwahl.get() != Vorwahl::Fragen data-ansicht="frage" title=t!("Rechenweg der Frage: von den Bekannten links Schritt für Schritt zu den Gesuchten", "Solution path of the question: from the known ones on the left step by step to the sought ones") on:click=reiter(Ansicht::Frage)>{t!("Rechenweg", "Solution path")}</button>
                        <button type="button" class="reiter-knopf" class:aktiv=ist_ansicht(Ansicht::Lauf) class:verborgen=move || vorwahl.get() != Vorwahl::Fragen || !(hat_lauf.get() || ansicht.get() == Ansicht::Lauf) data-ansicht="lauf" title=t!("Die gelösten Verläufe der Frage über ihrer Laufgröße, untereinander auf einer Achse", "The solved plots of the question over their domain, stacked on one axis") on:click=reiter(Ansicht::Lauf)>{lauf_titel}</button>
                    </nav>
                    <div class="reiter-inhalt" class:verborgen=move || ansicht.get() != Ansicht::Ebene>
                        <Show when=move || ebene_da.get()>
                            <Ebenenansicht datei ebene ort wahl/>
                        </Show>
                    </div>
                    <div class="reiter-inhalt" class:verborgen=move || ansicht.get() != Ansicht::Code>
                        <Show when=move || code_da.get()>
                            <Codeansicht datei ebene zeile/>
                        </Show>
                    </div>
                    <div class="reiter-inhalt" class:verborgen=move || ansicht.get() != Ansicht::Punkte>
                        <Show when=move || punkte_da.get()>
                            <crate::gitter::Gitteransicht datei wahl/>
                        </Show>
                    </div>
                    <div class="reiter-inhalt" class:verborgen=move || ansicht.get() != Ansicht::Werkzeug>
                        <Show when=move || werkzeug_da.get() && werkzeug_name.with(Option::is_some)>
                            <crate::werkzeugrahmen::Werkzeugansicht datei/>
                        </Show>
                    </div>
                    <div class="reiter-inhalt lauf-reiter" class:verborgen=move || ansicht.get() != Ansicht::Lauf>
                        <Show when=move || lauf_da.get()>
                            <crate::werkzeuge::MitErsterAntwort>
                                <crate::lauf::Laufansicht/>
                            </crate::werkzeuge::MitErsterAntwort>
                        </Show>
                    </div>
                    <div class="reiter-inhalt frage-bild" class:verborgen=move || ansicht.get() != Ansicht::Frage>
                        <Show when=move || frage_da.get()>
                            <FrageBildZoom/>
                        </Show>
                    </div>
                }
                .into_any()
            }
            rechts=move || {
                view! {
                    {move || match vorwahl.get() {
                        Vorwahl::Bauen => view! { <Eigenschaften wahl/> }.into_any(),
                        Vorwahl::Fragen => view! {
                            <crate::werkzeuge::MitErsterAntwort>
                                <crate::werkzeuge::Werkzeugfeld/>
                            </crate::werkzeuge::MitErsterAntwort>
                        }
                        .into_any(),
                    }}
                }
                .into_any()
            }
            unten=move || {
                view! {
                    {move || match vorwahl.get() {
                        Vorwahl::Bauen => view! { <Meldungsfeld datei/> }.into_any(),
                        Vorwahl::Fragen => view! { <VerlaufZeile/> }.into_any(),
                    }}
                }
                .into_any()
            }
        />
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pfad_mit_umlaut_und_leerzeichen_geht_durch_die_adresse() {
        let pfad = DateiPfad::neu("bibliothek/Stufe mit Übersetzung #2.wn").unwrap();
        let kodiert = pfad_kodiert(&pfad);
        assert_eq!(
            kodiert,
            "bibliothek/Stufe%20mit%20%C3%9Cbersetzung%20%232.wn"
        );
        // Server: der Router dekodiert ganz.
        assert_eq!(
            pfad_aus_adresse("bibliothek/Stufe mit Übersetzung #2.wn"),
            Some(pfad.clone())
        );
        // Browser: decodeURI lässt `%23` stehen.
        assert_eq!(
            pfad_aus_adresse("bibliothek/Stufe mit Übersetzung %232.wn"),
            Some(pfad.clone())
        );
        let mut q = ParamsMap::new();
        q.insert("ebene", "Stufe ä".to_owned());
        assert_eq!(
            datei_adresse(&pfad, &q),
            "/datei/bibliothek/Stufe%20mit%20%C3%9Cbersetzung%20%232.wn?ebene=Stufe%20%C3%A4"
        );
    }

    #[test]
    fn masse_ueberstehen_den_speicher() {
        let m = Masse {
            links: 300.0,
            rechts: 410.5,
            unten: 200.0,
            links_zu: true,
            rechts_zu: false,
            unten_zu: true,
        };
        assert_eq!(Masse::aus_text(&m.als_text()), Some(m));
        assert_eq!(Masse::aus_text("1 2"), None);
        assert_eq!(Masse::aus_text("NaN 1 1 0 0 0"), None);
    }
}

/// Bild der Frage (Rechenweg) mit derselben Kamera wie die Ebene: anfangs eingepasst; das
/// Rad zoomt um den Zeiger, Ziehen auf dem Grund verschiebt, +/− zoomen um die Mitte, ⤢
/// passt wieder ein, ▣ zeigt das ganze Bild.
#[component]
fn FrageBildZoom() -> impl IntoView {
    // Lage der Leinwand im Feld (x, y in Pixeln, Maßstab); `None`: eingepasst.
    let sicht = RwSignal::new(None::<(f64, f64, f64)>);
    let feld = NodeRef::<leptos::html::Div>::new();
    // Ziehen: Start des Zeigers und Sicht bei Beginn; `bewegt` verhindert danach den Klick.
    let zug = StoredValue::new(None::<(f64, f64, (f64, f64, f64))>);
    let bewegt = StoredValue::new(false);
    let svg_von = move || {
        feld.get_untracked()?
            .query_selector("svg.blockbild")
            .ok()
            .flatten()
    };
    // Die Sicht, wie sie gerade aussieht (auch eingepasst, aus der Lage des Bilds).
    let jetzt = move || {
        sicht.get_untracked().or_else(|| {
            let f = feld.get_untracked()?;
            let svg = svg_von()?;
            let eigen: f64 = svg.get_attribute("width")?.parse().ok()?;
            let (r, c) = (svg.get_bounding_client_rect(), f.get_bounding_client_rect());
            (eigen > 0.0).then(|| (r.left() - c.left(), r.top() - c.top(), r.width() / eigen))
        })
    };
    let zoome_um = move |px: f64, py: f64, faktor: f64| {
        if let Some((x, y, m)) = jetzt() {
            let neu = (m * faktor).clamp(0.05, 4.0);
            let k = neu / m;
            sicht.set(Some((px - (px - x) * k, py - (py - y) * k, neu)));
        }
    };
    let mitte = move || {
        feld.get_untracked().map_or((0.0, 0.0), |f| {
            let r = f.get_bounding_client_rect();
            (r.width() / 2.0, r.height() / 2.0)
        })
    };
    let rad = move |ev: leptos::ev::WheelEvent| {
        let Some(f) = feld.get_untracked() else {
            return;
        };
        ev.prevent_default();
        let r = f.get_bounding_client_rect();
        zoome_um(
            f64::from(ev.client_x()) - r.left(),
            f64::from(ev.client_y()) - r.top(),
            (-ev.delta_y() * 0.0015).exp(),
        );
    };
    let fassen = move |ev: leptos::ev::PointerEvent| {
        use web_sys::wasm_bindgen::JsCast as _;
        if ev.button() != 0 {
            return;
        }
        let bedienbar = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|e| {
                e.closest("a, button, input, select, textarea, .bild-zoom")
                    .ok()
                    .flatten()
                    .is_some()
            });
        if bedienbar {
            return;
        }
        if let Some(s) = jetzt() {
            bewegt.set_value(false);
            zug.set_value(Some((
                f64::from(ev.client_x()),
                f64::from(ev.client_y()),
                s,
            )));
        }
    };
    let ziehen = move |ev: leptos::ev::PointerEvent| {
        if let Some((x0, y0, (x, y, m))) = zug.get_value() {
            let (dx, dy) = (f64::from(ev.client_x()) - x0, f64::from(ev.client_y()) - y0);
            if !bewegt.get_value() && dx.hypot(dy) < 3.0 {
                return;
            }
            bewegt.set_value(true);
            sicht.set(Some((x + dx, y + dy, m)));
        }
    };
    let loslassen = move |_: leptos::ev::PointerEvent| zug.set_value(None);
    let ganz = move || {
        let f = feld.get_untracked()?;
        let svg = svg_von()?;
        let b: f64 = svg.get_attribute("width")?.parse().ok()?;
        let h: f64 = svg.get_attribute("height")?.parse().ok()?;
        let r = f.get_bounding_client_rect();
        let m = ((r.width() - 8.0) / b)
            .min((r.height() - 8.0) / h)
            .clamp(0.05, 4.0);
        (b > 0.0 && h > 0.0).then(|| ((r.width() - b * m) / 2.0, (r.height() - h * m) / 2.0, m))
    };
    view! {
        <div class="bild-zoom">
            <button type="button" title="vergrößern (auch Rad)" on:click=move |_| { let (x, y) = mitte(); zoome_um(x, y, 1.25); }>"+"</button>
            <button type="button" title="verkleinern (auch Rad)" on:click=move |_| { let (x, y) = mitte(); zoome_um(x, y, 0.8); }>"−"</button>
            <button type="button" title="lesbar einpassen" on:click=move |_| sicht.set(None)>"⤢"</button>
            <button type="button" title="ganzes Bild ins Feld" data-ganz="" on:click=move |_| {
                if let Some(s) = ganz() {
                    sicht.set(Some(s));
                }
            }>"▣"</button>
        </div>
        <div
            class="bild-gezoomt"
            class:eingepasst=move || sicht.get().is_none()
            class:frei=move || sicht.get().is_some()
            node_ref=feld
            on:wheel=rad
            on:pointerdown=fassen
            on:pointermove=ziehen
            on:pointerup=loslassen
            on:pointerleave=loslassen
            // Nach dem Verschieben ist das Loslassen kein Klick auf das Bild.
            on:click:capture=move |ev| {
                if bewegt.get_value() {
                    bewegt.set_value(false);
                    ev.prevent_default();
                    ev.stop_propagation();
                }
            }
        >
            <div
                class="bild-leinwand"
                style=move || {
                    sicht.get().map_or_else(String::new, |(x, y, m)| {
                        format!("transform: translate({x:.1}px, {y:.1}px) scale({m:.4})")
                    })
                }
            >
                <FrageBild/>
            </div>
        </div>
    }
}
