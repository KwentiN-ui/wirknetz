//! Bild einer Ebene in der Werkbank (M18 B4): die Lage aus A5 als SVG mit den Formen des
//! gebauten Blockbilds, Verschieben und Zoomen der Sicht, Wahl eines Elements, Doppelklick
//! auf ein Teil öffnet dessen Ebene. Mit einer Frage in der Adresse zeigt das Bild Rollen
//! und Werte der Verwendung am Ort der Adresse. Kein Bearbeiten.
//!
//! Beschreibung vor Formelzeichen: Im Knoten steht das Formelzeichen; die Beschreibung
//! erscheint beim Überfahren, an der gewählten Größe dauerhaft und ab einem Maßstab mit
//! genug Platz unter jeder Größe.

use std::collections::HashMap;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Art, BausteinName, DateiPfad, EbenenAnfrage, Ebenenbild, Ebenenelement, Ebeneninhalt,
    Ebenenknoten, Ebenenlage, Ebenenwahl, Elementwert, Frage, Kasten, Knoten, KnotenArt, TeilPfad,
    UebersichtAnfrage, Verbindungsart, Zustand,
};

use crate::api;
use crate::bild::{auswahl_ansicht, blockform_breit, kurz, kurz_auf};
use crate::teile::{Meldung, MeldungArt};
use crate::werkbank::Werkstand;
use protokoll::zeichen_in;

/// Schlüssel der Adresse für das gewählte Element (`element=groesse:Q`).
pub(crate) const ELEMENT: &str = "element";
/// Ab diesem Maßstab steht die Beschreibung unter jeder Größe.
const BESCHREIBUNG_AB: f64 = 1.3;
/// Fenster, mit dem eine zu große Ebene zuerst gezeigt wird.
const ERSTES_FENSTER: Kasten = Kasten {
    x: 0.0,
    y: 0.0,
    breite: 1600.0,
    hoehe: 1000.0,
};

/// Das gewählte Element einer Ebene, wie es in der Adresse steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wahl {
    Groesse(String),
    Block(String),
    Auswahl(String),
    Teil(String),
}

impl Wahl {
    pub(crate) fn aus_wert(wert: &str) -> Option<Self> {
        let (art, name) = wert.split_once(':')?;
        let name = name.to_owned();
        match art {
            "groesse" => Some(Self::Groesse(name)),
            "block" => Some(Self::Block(name)),
            "auswahl" => Some(Self::Auswahl(name)),
            "teil" => Some(Self::Teil(name)),
            _ => None,
        }
    }

    pub(crate) fn als_wert(&self) -> String {
        match self {
            Self::Groesse(n) => format!("groesse:{n}"),
            Self::Block(n) => format!("block:{n}"),
            Self::Auswahl(n) => format!("auswahl:{n}"),
            Self::Teil(n) => format!("teil:{n}"),
        }
    }

    pub(crate) fn von(element: &Ebenenelement) -> Self {
        match element {
            Ebenenelement::Groesse(g) => Self::Groesse(g.name.to_string()),
            Ebenenelement::Block(b) => Self::Block(b.name.to_string()),
            Ebenenelement::Auswahl(a) => Self::Auswahl(a.name.to_string()),
            Ebenenelement::Teil { name, .. } => Self::Teil(name.to_string()),
        }
    }
}

/// Was die Felder der Werkbank vom Bild der Ebene wissen: das zuletzt geholte Bild.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bildstand {
    pub(crate) bild: RwSignal<Option<Ebenenbild>>,
}

impl Bildstand {
    pub(crate) fn neu() -> Self {
        Self {
            bild: RwSignal::new(None),
        }
    }

    /// Der Knoten des gewählten Elements, wenn er im Bild steht.
    pub(crate) fn knoten(self, wahl: &Wahl) -> Option<Ebenenknoten> {
        self.bild.with(|b| {
            let Ebeneninhalt::Lage(l) = &b.as_ref()?.inhalt else {
                return None;
            };
            l.knoten
                .iter()
                .find(|k| &Wahl::von(&k.element) == wahl)
                .cloned()
        })
    }

    /// Das Element, dessen Zeilen `zeile` enthalten (das engste).
    pub(crate) fn element_auf_zeile(self, zeile: usize) -> Option<Wahl> {
        self.bild.with_untracked(|b| {
            let Ebeneninhalt::Lage(l) = &b.as_ref()?.inhalt else {
                return None;
            };
            l.knoten
                .iter()
                .filter(|k| k.zeilen.erste <= zeile && zeile <= k.zeilen.letzte)
                .min_by_key(|k| k.zeilen.letzte - k.zeilen.erste)
                .map(|k| Wahl::von(&k.element))
        })
    }
}

/// Sicht auf die Lage: Verschiebung in Pixeln und Maßstab.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sicht {
    x: f64,
    y: f64,
    massstab: f64,
}

/// Hinweis beim Überfahren: Text und Lage im Feld.
#[derive(Debug, Clone, PartialEq)]
struct Hinweis {
    text: String,
    x: f64,
    y: f64,
}

/// Hinweistext eines Elements: Beschreibung vor Formelzeichen.
pub(crate) fn hinweis_text(element: &Ebenenelement) -> String {
    match element {
        Ebenenelement::Groesse(g) => crate::code::hinweis(g),
        Ebenenelement::Block(b) => format!("Block {}: {}", b.name, b.formel),
        Ebenenelement::Auswahl(a) => format!("Auswahl {}", a.name),
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            ..
        } => format!("Teil {name}: Baustein {baustein} ({verwendungen} Verwendungen)"),
    }
}

/// Ob eine Größe innen liegt: ohne Art und ohne Übergabe an ein Teil.
fn ist_innen(l: &Ebenenlage, i: usize) -> bool {
    let Some(Ebenenelement::Groesse(g)) = l.knoten.get(i).map(|k| &k.element) else {
        return false;
    };
    g.art == Art::Folgt
        && !l.verbindungen.iter().any(|v| {
            matches!(v.art, Verbindungsart::Uebergabe { .. })
                && (v.a.stelle() == i || v.b.stelle() == i)
        })
}

fn mitte(k: &Kasten) -> (f64, f64) {
    (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0)
}

/// Werte der Verwendung am Ort `ort` (oberste Ebene: Pfad leer), je Knoten.
fn werte_hier(bild: &Ebenenbild, ort: Option<&TeilPfad>) -> Option<HashMap<usize, Elementwert>> {
    let Some(Ok(liste)) = &bild.werte else {
        return None;
    };
    let pfad = match (&bild.kopf.ebene, ort) {
        (Ebenenwahl::Oberste, _) => "",
        (Ebenenwahl::Baustein(_), Some(o)) => o.als_str(),
        (Ebenenwahl::Baustein(_), None) => return None,
    };
    let v = liste.iter().find(|v| v.pfad.als_str() == pfad)?;
    Some(
        v.werte
            .iter()
            .map(|(nr, w)| (nr.stelle(), w.clone()))
            .collect(),
    )
}

fn wert_text(w: &Elementwert, einheit: &str) -> (&'static str, String) {
    match w {
        Elementwert::Bekannt { wert } => (
            "bekannt",
            wert.parse::<f64>().map_or_else(
                |_| format!("{wert} {einheit}"),
                |x| crate::teile::mit_einheit(x, einheit),
            ),
        ),
        Elementwert::Gesucht { wert: Some(x) } => {
            ("gesucht", crate::teile::mit_einheit(*x, einheit))
        }
        Elementwert::Gesucht { wert: None } => ("gesucht", "ohne Wert".to_owned()),
        Elementwert::Nachweis {
            zustand: Some(Zustand::Erfuellt),
        } => ("erfuellt", "erfüllt".to_owned()),
        Elementwert::Nachweis {
            zustand: Some(Zustand::Verletzt),
        } => ("verletzt", "verletzt".to_owned()),
        Elementwert::Nachweis { zustand: None } => ("nachweis", "nicht bewertet".to_owned()),
    }
}

/// Wie das Bild die Adresse ändert.
#[derive(Clone)]
struct Steuer {
    datei: Memo<DateiPfad>,
    abfrage: Memo<ParamsMap>,
    navigate: Navigieren,
    /// Adresse in der Vorwahl der Werkbank.
    vorwahl: Option<crate::werkbank::Vorwahlstand>,
}

/// Navigieren des Routers, geteilt.
type Navigieren = std::sync::Arc<dyn Fn(&str, NavigateOptions) + Send + Sync>;

impl Steuer {
    fn adresse(&self, aendern: &[(&'static str, Option<String>)]) -> String {
        let mut q = self.abfrage.get_untracked();
        for (k, v) in aendern {
            q.remove(k);
            if let Some(v) = v {
                q.insert(*k, v.clone());
            }
        }
        self.hin(&self.datei.get_untracked(), &q)
    }

    fn hin(&self, pfad: &DateiPfad, q: &ParamsMap) -> String {
        self.vorwahl.map_or_else(
            || crate::werkbank::datei_adresse(pfad, q),
            |v| v.adresse(pfad, q),
        )
    }

    fn gehe(&self, aendern: &[(&'static str, Option<String>)], ersetzen: bool) {
        let ziel = self.adresse(aendern);
        (self.navigate)(
            &ziel,
            NavigateOptions {
                replace: ersetzen,
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    }
}

/// Das Bild der Ebene in der Mitte der Werkbank.
#[component]
pub(crate) fn Ebenenansicht(
    datei: Memo<DateiPfad>,
    ebene: Memo<Option<BausteinName>>,
    ort: Memo<Option<TeilPfad>>,
    wahl: Memo<Option<Wahl>>,
) -> impl IntoView {
    let abfrage = use_query_map();
    let werkstand = use_context::<Werkstand>();
    let bildstand = use_context::<Bildstand>();
    let frage = Memo::new(move |_| {
        let f: Frage = abfrage.with(|q| api::frage_aus(&datei.get().modell(), q));
        f.sucht_etwas().then_some(f)
    });
    let bloecke_aus = Memo::new(move |_| abfrage.with(|q| q.get_str("bloecke") == Some("aus")));
    let innen_aus = Memo::new(move |_| abfrage.with(|q| q.get_str("innen") == Some("aus")));
    let fenster = RwSignal::new(None::<Kasten>);
    let bild = Resource::new(
        move || {
            (
                datei.get(),
                ebene.get(),
                frage.get(),
                fenster.get(),
                werkstand.map(|w| w.stand.get()),
            )
        },
        |(datei, ebene, frage, fenster, _)| {
            api::ebene_holen(EbenenAnfrage {
                datei,
                ebene: ebene.map_or(Ebenenwahl::Oberste, Ebenenwahl::Baustein),
                fenster,
                frage,
            })
        },
    );
    // Andere Ebene: wieder ganz und ohne Fenster.
    Effect::new(move |_| {
        datei.track();
        ebene.track();
        fenster.set(None);
    });
    // Das Bild für Eigenschaften und den Wechsel der Reiter; zu groß: Fenster.
    Effect::new(move |_| {
        if let Some(Ok(Ok(b))) = bild.get() {
            if matches!(b.inhalt, Ebeneninhalt::ZuGross { .. }) && fenster.get_untracked().is_none()
            {
                fenster.set(Some(ERSTES_FENSTER));
            }
            if let Some(s) = bildstand {
                s.bild.set(Some(b));
            }
        }
    });
    let steuer = Steuer {
        datei,
        abfrage,
        navigate: std::sync::Arc::new(use_navigate()),
        vorwahl: use_context(),
    };
    let schalter = {
        let steuer = steuer.clone();
        move |schluessel: &'static str, aus: Memo<bool>, text: &'static str| {
            let steuer = steuer.clone();
            view! {
                <label class="schalter">
                    <input
                        type="checkbox"
                        data-schalter=schluessel
                        prop:checked=move || !aus.get()
                        on:change=move |_| {
                            let neu = if aus.get_untracked() { None } else { Some("aus".to_owned()) };
                            steuer.gehe(&[(schluessel, neu)], true);
                        }
                    />
                    {text}
                </label>
            }
        }
    };
    view! {
        <div class="ebene">
            <Transition fallback=|| view! { <p class="rest">"Lade das Bild der Ebene …"</p> }>
                {
                    let steuer = steuer.clone();
                    move || {
                        let steuer = steuer.clone();
                        Suspend::new(async move {
                            match bild.await {
                                Err(f) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                                Ok(Err(f)) => view! { <EbenenFehlerHinweis fehler=f steuer=steuer.clone()/> }.into_any(),
                                Ok(Ok(b)) => view! {
                                    <Ebenenkopf bild=b.clone() ort frage=frage.get_untracked() steuer=steuer.clone()/>
                                    <Inhalt bild=b ort wahl bloecke_aus innen_aus fenster steuer/>
                                }
                                .into_any(),
                            }
                        })
                    }
                }
            </Transition>
            <div class="ebene-schalter">
                {schalter("bloecke", bloecke_aus, " Blöcke")}
                {schalter("innen", innen_aus, " innere Größen")}
            </div>
        </div>
    }
}

/// Pfad der Ebene, Baustein mit Zahl der Verwendungen, Frage und Ort der Werte.
#[component]
fn Ebenenkopf(
    bild: Ebenenbild,
    ort: Memo<Option<TeilPfad>>,
    frage: Option<Frage>,
    steuer: Steuer,
) -> impl IntoView {
    let datei = steuer.datei.get_untracked();
    let modell = datei.modell().to_string();
    let hinweis = crate::antwort::letzter_guter_stand(&bild.rechenstand);
    let ort_jetzt = ort.get_untracked();
    // Pfad: Modell › s1 › s2; jedes Glied öffnet seine Ebene.
    let glieder: Vec<String> = ort_jetzt
        .as_ref()
        .map(|o| {
            o.als_str()
                .split(protokoll::PFAD_TRENNER)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let oben = {
        let steuer = steuer.clone();
        move |_| {
            steuer.gehe(
                &[
                    ("ebene", None),
                    ("ort", None),
                    (ELEMENT, None),
                    ("zeile", None),
                ],
                false,
            );
        }
    };
    let pfad = glieder
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let bis: Vec<&str> = glieder.iter().take(i + 1).map(String::as_str).collect();
            let ziel = TeilPfad::neu(bis.join(&protokoll::PFAD_TRENNER.to_string()));
            let letzter = i + 1 == glieder.len();
            let steuer = steuer.clone();
            let datei = datei.clone();
            let klick = move |_| {
                let ziel = ziel.clone();
                let steuer = steuer.clone();
                let datei = datei.clone();
                leptos::task::spawn_local(async move {
                    if let Some(baustein) = baustein_von(&datei, &ziel).await {
                        steuer.gehe(
                            &[
                                ("ebene", Some(baustein.to_string())),
                                ("ort", Some(ziel.to_string())),
                                (ELEMENT, None),
                                ("zeile", None),
                            ],
                            false,
                        );
                    }
                });
            };
            view! {
                " › "
                {if letzter {
                    view! { <span class="pfad-glied aktuell">{g.clone()}</span> }.into_any()
                } else {
                    view! { <button type="button" class="pfad-glied" on:click=klick>{g.clone()}</button> }.into_any()
                }}
            }
        })
        .collect_view();
    let (titel, wahl_verwendung) = match &bild.kopf.ebene {
        Ebenenwahl::Oberste => (format!("Oberste Ebene von {modell}"), None),
        Ebenenwahl::Baustein(b) => {
            let zahl = bild.kopf.verwendungen.len();
            let worte = match zahl {
                1 => "1 Verwendung".to_owned(),
                n => format!("{n} Verwendungen"),
            };
            let angebot = ort_jetzt.is_none().then(|| {
                let hier = bild.kopf.verwendungen.iter().map(|p| {
                    let href = steuer.adresse(&[("ort", Some(p.to_string()))]);
                    view! { <a href=href class="verwendung">{p.to_string()}</a> " " }
                });
                let fremd = bild
                    .kopf
                    .alle_verwendungen
                    .iter()
                    .filter(|v| v.modell.als_str() != modell.as_str())
                    .filter_map(|v| {
                        let d = DateiPfad::aus_modell(&v.modell).ok()?;
                        let mut q = ParamsMap::new();
                        q.insert("ebene", b.to_string());
                        q.insert("ort", v.pfad.to_string());
                        let href = steuer.hin(&d, &q);
                        Some(view! { <a href=href class="verwendung">{format!("{} › {}", v.modell, v.pfad)}</a> " " })
                    });
                let alle: Vec<AnyView> = hier
                    .map(IntoAny::into_any)
                    .chain(fremd.map(IntoAny::into_any))
                    .collect();
                (!alle.is_empty()).then(|| view! { <span class="verwendungen">"Werte an einer Verwendung: " {alle}</span> })
            });
            (format!("Baustein {b}, {worte}"), angebot.flatten())
        }
    };
    let werte = match (&bild.werte, frage) {
        (Some(Ok(_)), Some(f)) => {
            let gesucht: Vec<String> = f
                .groessen
                .iter()
                .filter(|e| matches!(e.rolle, protokoll::Rolle::Gesucht))
                .map(|e| e.groesse.to_string())
                .collect();
            let wo = ort_jetzt.as_ref().map_or_else(
                || "an der obersten Ebene".to_owned(),
                |o| format!("am Ort {o}"),
            );
            let zeigt = werte_hier(&bild, ort_jetzt.as_ref()).is_some();
            zeigt.then(|| {
                view! { <span class="werte-von">{format!("Werte der Frage (gesucht {}) {wo}", gesucht.join(", "))}</span> }
                    .into_any()
            })
        }
        (Some(Err(f)), Some(_)) => Some(
            view! { <span class="werte-von fehler">{format!("Keine Werte: {f}")}</span> }
                .into_any(),
        ),
        _ => None,
    };
    view! {
        <div class="ebene-kopf">
            <div class="ebene-pfad">
                <button type="button" class="pfad-glied" on:click=oben>{modell.clone()}</button>
                {pfad}
                <span class="ebene-titel" data-ebene-titel="">{titel}</span>
            </div>
            {wahl_verwendung}
            {werte}
            {hinweis.map(|text| view! { <Meldung art=MeldungArt::Fehler text/> })}
        </div>
    }
}

/// Baustein des Teils am Pfad `ziel`, aus der Übersicht seines Elternteils.
async fn baustein_von(datei: &DateiPfad, ziel: &TeilPfad) -> Option<BausteinName> {
    let eltern = ziel
        .als_str()
        .rsplit_once(protokoll::PFAD_TRENNER)
        .map(|(e, _)| TeilPfad::neu(e));
    let u = api::uebersicht_holen(UebersichtAnfrage {
        datei: datei.clone(),
        unter: eltern,
    })
    .await
    .ok()?
    .ok()?;
    u.teile
        .into_iter()
        .find(|t| &t.pfad == ziel)
        .map(|t| t.baustein)
}

/// Die Lage, die Hinweise für zu große Ebenen und die Sicht.
#[component]
fn Inhalt(
    bild: Ebenenbild,
    ort: Memo<Option<TeilPfad>>,
    wahl: Memo<Option<Wahl>>,
    bloecke_aus: Memo<bool>,
    innen_aus: Memo<bool>,
    fenster: RwSignal<Option<Kasten>>,
    steuer: Steuer,
) -> impl IntoView {
    match bild.inhalt.clone() {
        Ebeneninhalt::EbeneZuGross { elemente, grenze } => view! {
            <Meldung art=MeldungArt::Hinweis text=format!("Die Ebene hat {elemente} Elemente, mehr als {grenze}; sie wird nicht gezeichnet.")/>
        }
        .into_any(),
        Ebeneninhalt::ZuGross {
            elemente, grenze, ..
        } => view! {
            <Meldung art=MeldungArt::Hinweis text=format!("Im Ausschnitt stehen {elemente} Elemente, mehr als {grenze}; die Sicht wird kleiner gezeichnet …")/>
        }
        .into_any(),
        Ebeneninhalt::Lage(lage) if lage.knoten.is_empty() && lage.ausserhalb == 0 => {
            let code = move |_| steuer.gehe(&[("ansicht", Some("code".to_owned()))], false);
            view! {
                <div class="leer-hinweis">
                    <Meldung art=MeldungArt::Hinweis text="Die Ebene ist noch leer. Größen und Blöcke entstehen im Code; das Bild folgt jeder gespeicherten Änderung.".to_owned()/>
                    <button type="button" on:click=code>"Im Code beginnen"</button>
                </div>
            }
            .into_any()
        }
        Ebeneninhalt::Lage(lage) => {
            let werte = werte_hier(&bild, ort.get_untracked().as_ref());
            view! { <Lagebild lage werte wahl bloecke_aus innen_aus fenster steuer/> }.into_any()
        }
    }
}

/// Die gezeichnete Lage mit Verschieben, Zoomen, Wahl und Hinweisen.
#[component]
fn Lagebild(
    lage: Ebenenlage,
    werte: Option<HashMap<usize, Elementwert>>,
    wahl: Memo<Option<Wahl>>,
    bloecke_aus: Memo<bool>,
    innen_aus: Memo<bool>,
    fenster: RwSignal<Option<Kasten>>,
    steuer: Steuer,
) -> impl IntoView {
    let sicht = RwSignal::new(Sicht {
        x: 0.0,
        y: 0.0,
        massstab: 1.0,
    });
    let hinweis = RwSignal::new(None::<Hinweis>);
    let feld = NodeRef::<leptos::html::Div>::new();
    let zug = StoredValue::new(None::<(f64, f64, Sicht)>);
    let gefenstert = fenster.get_untracked().is_some();
    // Die ganze Lage ins Feld einpassen und mittig legen. Solange der Nutzer die Sicht
    // nicht selbst verschoben oder gezoomt hat, passt jede Größenänderung des Felds neu
    // ein; so stimmt das Bild auch, wenn es in einem verborgenen Reiter entstand.
    let angefasst = StoredValue::new(false);
    let einpassen = {
        let (breite, hoehe) = (lage.breite.max(1.0), lage.hoehe.max(1.0));
        move || {
            let Some(f) = feld.get_untracked() else {
                return;
            };
            let r = f.get_bounding_client_rect();
            if r.width() < 1.0 || r.height() < 1.0 {
                return;
            }
            let rand = 12.0;
            let m = ((r.width() - 2.0 * rand) / breite)
                .min((r.height() - 2.0 * rand) / hoehe)
                .clamp(0.05, 1.5);
            sicht.set(Sicht {
                x: (r.width() - breite * m) / 2.0,
                y: (r.height() - hoehe * m) / 2.0,
                massstab: m,
            });
        }
    };
    Effect::new(move |_| {
        use web_sys::wasm_bindgen::JsCast as _;
        use web_sys::wasm_bindgen::closure::Closure;
        if gefenstert {
            return;
        }
        let Some(f) = feld.get() else {
            return;
        };
        let rueckruf = Closure::<dyn FnMut()>::new(move || {
            if !angefasst.get_value() {
                einpassen();
            }
        });
        let Ok(beobachter) = web_sys::ResizeObserver::new(rueckruf.as_ref().unchecked_ref()) else {
            return;
        };
        beobachter.observe(&f);
        let halten = send_wrapper::SendWrapper::new((beobachter, rueckruf));
        on_cleanup(move || {
            let (beobachter, _rueckruf) = halten.take();
            beobachter.disconnect();
        });
    });
    let unsichtbar = {
        let l = lage.clone();
        move |i: usize| -> bool {
            let el = l.knoten.get(i).map(|k| &k.element);
            (bloecke_aus.get() && matches!(el, Some(Ebenenelement::Block(_))))
                || (innen_aus.get() && ist_innen(&l, i))
        }
    };
    // Der gewählte Knoten und seine direkten Nachbarn über Verbindungen.
    let gewaehlt_bei = {
        let wahlen: Vec<Wahl> = lage.knoten.iter().map(|k| Wahl::von(&k.element)).collect();
        Memo::new(move |_| {
            wahl.with(|w| w.as_ref().and_then(|w| wahlen.iter().position(|m| m == w)))
        })
    };
    let nachbarn: std::sync::Arc<Vec<Vec<usize>>> = {
        let mut n = vec![Vec::new(); lage.knoten.len()];
        for v in &lage.verbindungen {
            let (a, b) = (v.a.stelle(), v.b.stelle());
            if let Some(l) = n.get_mut(a) {
                l.push(b);
            }
            if let Some(l) = n.get_mut(b) {
                l.push(a);
            }
        }
        std::sync::Arc::new(n)
    };
    let linien = lage
        .verbindungen
        .iter()
        .filter_map(|v| {
            let a = lage.knoten(v.a)?;
            let b = lage.knoten(v.b)?;
            let mut punkte = vec![mitte(&a.kasten)];
            punkte.extend(v.weg.iter().map(|w| (w.x, w.y)));
            punkte.push(mitte(&b.kasten));
            let zug: Vec<String> = punkte.iter().map(|(x, y)| format!("{x},{y}")).collect();
            let klasse = match v.art {
                Verbindungsart::Port => "kante",
                Verbindungsart::Wahl | Verbindungsart::Spalte => "kante wahl",
                Verbindungsart::Uebergabe { .. } => "kante uebergabe",
            };
            let (ia, ib) = (v.a.stelle(), v.b.stelle());
            let weg = unsichtbar.clone();
            Some(view! {
                <polyline
                    class=klasse
                    points=zug.join(" ")
                    class:weg=move || weg(ia) || weg(ib)
                    class:nah=move || gewaehlt_bei.get().is_some_and(|g| g == ia || g == ib)
                />
            })
        })
        .collect_view();
    let stummel = lage
        .stummel
        .iter()
        .filter_map(|s| {
            let k = lage.knoten(s.innen)?;
            let innen = s.innen.stelle();
            let (x0, y0) = mitte(&k.kasten);
            let (x1, y1) = mitte(&s.aussen);
            let laenge = (x1 - x0).hypot(y1 - y0).max(1.0);
            let weit = (k.kasten.breite.max(k.kasten.hoehe)) / 2.0 + 30.0;
            Some(view! {
                <line class="stummel" class:nah=move || gewaehlt_bei.get() == Some(innen) x1=x0 y1=y0 x2=x0 + (x1 - x0) / laenge * weit y2=y0 + (y1 - y0) / laenge * weit/>
            })
        })
        .collect_view();
    let knoten = lage
        .knoten
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let wert = werte.as_ref().and_then(|w| w.get(&i)).cloned();
            let weg = unsichtbar.clone();
            let nachbarn = nachbarn.clone();
            let nah = Signal::derive(move || {
                gewaehlt_bei
                    .get()
                    .is_some_and(|g| g != i && nachbarn.get(g).is_some_and(|l| l.contains(&i)))
            });
            view! {
                <Knotenbild knoten=k.clone() wert wahl sicht hinweis steuer=steuer.clone() weg=Signal::derive(move || weg(i)) nah/>
            }
        })
        .collect_view();
    // Verschieben mit dem Zeiger auf dem Hintergrund, Zoomen mit dem Rad um den Zeiger.
    let fassen = move |ev: leptos::ev::PointerEvent| {
        if ev.button() != 0 {
            return;
        }
        let ziel_ist_grund = ev
            .target()
            .and_then(|t| {
                use web_sys::wasm_bindgen::JsCast as _;
                t.dyn_into::<web_sys::Element>().ok()
            })
            .is_some_and(|e| e.class_list().contains("grund"));
        if ziel_ist_grund {
            angefasst.set_value(true);
            zug.set_value(Some((
                f64::from(ev.client_x()),
                f64::from(ev.client_y()),
                sicht.get_untracked(),
            )));
        }
    };
    let ziehen = move |ev: leptos::ev::PointerEvent| {
        if let Some((x0, y0, s)) = zug.get_value() {
            sicht.set(Sicht {
                x: s.x + f64::from(ev.client_x()) - x0,
                y: s.y + f64::from(ev.client_y()) - y0,
                massstab: s.massstab,
            });
        }
    };
    let neues_fenster = move || {
        if fenster.get_untracked().is_none() {
            return;
        }
        if let Some(f) = feld.get_untracked() {
            let r = f.get_bounding_client_rect();
            let s = sicht.get_untracked();
            fenster.set(Some(Kasten {
                x: (-s.x / s.massstab).max(0.0),
                y: (-s.y / s.massstab).max(0.0),
                breite: r.width() / s.massstab,
                hoehe: r.height() / s.massstab,
            }));
        }
    };
    let loslassen = move |_: leptos::ev::PointerEvent| {
        if zug.get_value().is_some() {
            zug.set_value(None);
            neues_fenster();
        }
    };
    Effect::new(move |_| {
        let hoerer = [
            window_event_listener(leptos::ev::pointermove, ziehen),
            window_event_listener(leptos::ev::pointerup, loslassen),
        ];
        on_cleanup(move || {
            for h in hoerer {
                h.remove();
            }
        });
    });
    let rad = move |ev: leptos::ev::WheelEvent| {
        ev.prevent_default();
        let Some(f) = feld.get_untracked() else {
            return;
        };
        let r = f.get_bounding_client_rect();
        let (px, py) = (
            f64::from(ev.client_x()) - r.left(),
            f64::from(ev.client_y()) - r.top(),
        );
        angefasst.set_value(true);
        let s = sicht.get_untracked();
        let faktor = (-ev.delta_y() * 0.0015).exp();
        let m = (s.massstab * faktor).clamp(0.05, 4.0);
        let k = m / s.massstab;
        sicht.set(Sicht {
            x: px - (px - s.x) * k,
            y: py - (py - s.y) * k,
            massstab: m,
        });
    };
    let zoom = move |faktor: f64| {
        move |_| {
            angefasst.set_value(true);
            let s = sicht.get_untracked();
            sicht.set(Sicht {
                massstab: (s.massstab * faktor).clamp(0.05, 4.0),
                ..s
            });
        }
    };
    let ausserhalb = lage.ausserhalb;
    let legende = legende(&lage);
    view! {
        <div class="ebene-feld" node_ref=feld on:pointerdown=fassen on:wheel=rad>
            <svg class="bild ebene-svg" width="100%" height="100%">
                <rect class="grund" x="0" y="0" width="100%" height="100%"/>
                <g transform=move || { let s = sicht.get(); format!("translate({} {}) scale({})", s.x, s.y, s.massstab) }>
                    {linien}
                    {stummel}
                    {knoten}
                </g>
            </svg>
            <div class="ebene-zoom">
                <button type="button" title="vergrößern" on:click=zoom(1.25)>"+"</button>
                <button type="button" title="verkleinern" on:click=zoom(0.8)>"−"</button>
                {(!gefenstert).then(|| view! {
                    <button type="button" title="ganzes Bild einpassen" data-einpassen="" on:click=move |_| { angefasst.set_value(false); einpassen(); }>"⤢"</button>
                })}
            </div>
            {move || hinweis.get().map(|h| view! {
                <div class="ebene-hinweis" role="tooltip" style=format!("left: {}px; top: {}px;", h.x, h.y)>{h.text}</div>
            })}
        </div>
        {(ausserhalb > 0).then(|| view! { <p class="rest">{format!("{ausserhalb} Elemente außerhalb des Ausschnitts")}</p> })}
        // Die Legende des Blockbilds; ihre Stile hängen an `.bild`.
        <div class="bild ebene-legende">{legende}</div>
    }
}

/// Legende der Formen, die vorkommen, wie im gebauten Blockbild.
fn legende(lage: &Ebenenlage) -> Option<impl IntoView + use<>> {
    let knoten: Vec<Knoten> = lage
        .knoten
        .iter()
        .filter_map(|k| {
            let art = match &k.element {
                Ebenenelement::Block(b) => KnotenArt::Block {
                    name: b.name.clone(),
                    kurz: String::new(),
                    form: b.form,
                },
                Ebenenelement::Auswahl(a) => KnotenArt::Auswahl {
                    name: a.name.clone(),
                    katalog: a.katalog.clone(),
                    gewaehlt: None,
                },
                Ebenenelement::Groesse(_) | Ebenenelement::Teil { .. } => return None,
            };
            Some(Knoten {
                art,
                schicht: 0,
                x: 0.0,
                y: 0.0,
            })
        })
        .collect();
    crate::bild::legende(&knoten)
}

/// Ein Knoten der Ebene mit Wahl, Hinweis und Wert.
#[component]
fn Knotenbild(
    knoten: Ebenenknoten,
    wert: Option<Elementwert>,
    wahl: Memo<Option<Wahl>>,
    sicht: RwSignal<Sicht>,
    hinweis: RwSignal<Option<Hinweis>>,
    steuer: Steuer,
    weg: Signal<bool>,
    nah: Signal<bool>,
) -> impl IntoView {
    let k = knoten.kasten;
    let (cx, cy) = mitte(&k);
    let meine = Wahl::von(&knoten.element);
    let gewaehlt = {
        let meine = meine.clone();
        Memo::new(move |_| wahl.with(|w| w.as_ref() == Some(&meine)))
    };
    let text = hinweis_text(&knoten.element);
    let zeige = {
        let text = text.clone();
        move |ev: leptos::ev::MouseEvent| {
            let s = sicht.get_untracked();
            hinweis.set(Some(Hinweis {
                text: text.clone(),
                x: s.x + (k.x + k.breite) * s.massstab + 6.0,
                y: (s.y + k.y * s.massstab - 4.0).max(0.0),
            }));
            let _ = ev;
        }
    };
    let weg_hinweis = move |_| hinweis.set(None);
    let waehle = {
        let steuer = steuer.clone();
        let meine = meine.clone();
        move |ev: leptos::ev::MouseEvent| {
            ev.stop_propagation();
            steuer.gehe(&[(ELEMENT, Some(meine.als_wert()))], true);
        }
    };
    let einheit = match &knoten.element {
        Ebenenelement::Groesse(g) => g.einheit.clone(),
        _ => String::new(),
    };
    let (wert_klasse, wert_text) = wert.as_ref().map_or(("", None), |w| {
        let (c, t) = wert_text(w, &einheit);
        (c, Some(t))
    });
    let form = match &knoten.element {
        Ebenenelement::Groesse(g) => {
            let beschreibung = g.beschreibung.clone();
            let unter = move || {
                (gewaehlt.get() || sicht.get().massstab >= BESCHREIBUNG_AB)
                    .then(|| beschreibung.clone())
                    .filter(|b| !b.is_empty())
                    .map(|b| view! { <text class="beschreibung" x=cx y=k.y + k.hoehe + 11.0 text-anchor="middle">{kurz(&b)}</text> })
            };
            view! {
                <rect x=k.x + 4.0 y=k.y + 6.0 width=k.breite - 8.0 height=k.hoehe - 12.0 rx=(k.hoehe - 12.0) / 2.0/>
                <text x=cx y=cy + 4.0 text-anchor="middle">{kurz_auf(g.name.als_str(), zeichen_in(k.breite - 8.0))}</text>
                {unter}
            }
            .into_any()
        }
        Ebenenelement::Block(b) => {
            // Die Form füllt den Kasten bis auf den Einzug des Dienstes (5 je Seite).
            let halb = k.breite / 2.0 - 5.0;
            let (_, _, zeichen) = blockform_breit(b.form, cx, cy, String::new(), halb);
            view! {
                {zeichen}
                <text x=cx y=cy + 4.0 text-anchor="middle">{kurz_auf(&b.name.to_string(), zeichen_in(2.0 * halb))}</text>
            }
            .into_any()
        }
        Ebenenelement::Auswahl(a) => auswahl_ansicht(
            &Knoten {
                art: KnotenArt::Auswahl {
                    name: a.name.clone(),
                    katalog: a.katalog.clone(),
                    gewaehlt: None,
                },
                schicht: 0,
                x: cx,
                y: cy,
            },
            &a.name,
            a.katalog.as_ref(),
            None,
        ),
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            ..
        } => {
            let oeffne = {
                let steuer = steuer.clone();
                let baustein = baustein.clone();
                let name = name.clone();
                move |ev: leptos::ev::MouseEvent| {
                    ev.stop_propagation();
                    let ort = steuer
                        .abfrage
                        .with_untracked(|q| q.get_str("ort").map(str::to_owned));
                    let neu = match ort {
                        Some(o) if !o.is_empty() => format!("{o}{}{name}", protokoll::PFAD_TRENNER),
                        _ => name.to_string(),
                    };
                    steuer.gehe(
                        &[
                            ("ebene", Some(baustein.to_string())),
                            ("ort", Some(neu)),
                            (ELEMENT, None),
                            ("zeile", None),
                        ],
                        false,
                    );
                }
            };
            view! {
                <g class="teil-oeffnen" on:dblclick=oeffne>
                    <rect x=k.x y=k.y width=k.breite height=k.hoehe rx="4"/>
                    <text x=cx y=cy - 4.0 text-anchor="middle">{kurz_auf(name.als_str(), zeichen_in(k.breite))}</text>
                    <text class="baustein" x=cx y=cy + 12.0 text-anchor="middle">{format!("{} · {verwendungen}×", kurz_auf(baustein.als_str(), (zeichen_in(k.breite) * 5 / 4).saturating_sub(5)))}</text>
                </g>
            }
            .into_any()
        }
    };
    let art = match &knoten.element {
        Ebenenelement::Groesse(_) => "groesse",
        Ebenenelement::Block(_) => "block",
        Ebenenelement::Auswahl(_) => "auswahl",
        Ebenenelement::Teil { .. } => "teil",
    };
    let wert_view = wert_text.map(|t| {
        view! { <text class="wert" x=cx y=k.y - 3.0 text-anchor="middle">{t}</text> }
    });
    view! {
        <g
            class=format!("knoten {art} {wert_klasse}")
            class:gewaehlt=move || gewaehlt.get()
            class:weg=move || weg.get()
            class:nah=move || nah.get()
            data-element=meine.als_wert()
            on:click=waehle
            on:mouseenter=zeige
            on:mouseleave=weg_hinweis
        >
            {form}
            {wert_view}
        </g>
    }
}

/// Fehler des Bilds einer Ebene mit dem nächsten Schritt: eine fehlende Datei anlegen, eine
/// noch nie fehlerfreie im Code öffnen.
#[component]
fn EbenenFehlerHinweis(fehler: protokoll::EbenenFehler, steuer: Steuer) -> impl IntoView {
    let text = fehler.to_string();
    let code = {
        let steuer = steuer.clone();
        move |_| steuer.gehe(&[("ansicht", Some("code".to_owned()))], false)
    };
    match fehler {
        protokoll::EbenenFehler::UnbekannteDatei { datei } => {
            let meldung = RwSignal::new(None::<String>);
            let anlegen = move |_| {
                let steuer = steuer.clone();
                let pfad = datei.to_string();
                leptos::task::spawn_local(async move {
                    match api::datei_anlegen(protokoll::AnlegeAnfrage { pfad }).await {
                        Ok(Ok(_)) => steuer.gehe(&[("ansicht", Some("code".to_owned()))], true),
                        Ok(Err(f)) => meldung.set(Some(f.to_string())),
                        Err(f) => meldung.set(Some(f.to_string())),
                    }
                });
            };
            view! {
                <div class="leer-hinweis">
                    <Meldung art=MeldungArt::Hinweis text/>
                    <button type="button" class="anlegen" on:click=anlegen>"Datei anlegen und im Code öffnen"</button>
                    {move || meldung.get().map(|t| view! { <Meldung art=MeldungArt::Fehler text=t/> })}
                </div>
            }
            .into_any()
        }
        protokoll::EbenenFehler::KeinGuterStand { .. } => view! {
            <div class="leer-hinweis">
                <Meldung art=MeldungArt::Hinweis text=format!("{text}. Das Bild erscheint, sobald der Text keine Fehler mehr hat.")/>
                <button type="button" on:click=code>"Im Code weiterschreiben"</button>
            </div>
        }
        .into_any(),
        protokoll::EbenenFehler::UnbekannterBaustein { .. } => {
            view! { <Meldung art=MeldungArt::Fehler text/> }.into_any()
        }
    }
}
