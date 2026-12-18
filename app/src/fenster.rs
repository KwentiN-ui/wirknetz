//! Ein Fenster der App: sein Zustand und sein Aufbau (Kopfleiste über der Arbeitsfläche).
//!
//! Vorwahl, offene Datei, Auswahl und alles Weitere, was die Ansicht zeigt, ist ein
//! typisierter Zustand je Fenster ([`Fensterzustand`]). Er liegt über dem Wechsel
//! der Sprache, der alles darunter neu zeichnet: Was einen Sprachwechsel überleben soll,
//! gehört hierher, nicht in lokale Signale einer Ansicht.

use dioxus::prelude::*;
use protokoll::Ordnerstand;

use crate::auswahl::Auswahl;
use crate::ebene::Ebenenstand;
use crate::projekt::{Projektzustand, Startziel, oeffne, waehle_ordner};
use crate::sprache::{SPRACHE, Sprachwahl};
use crate::start::Startseite;
use crate::werkbank::{Felder, Werkbank};
use crate::zeiger::Kamera;

/// Die zwei Vorwahlen der Werkbank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Vorwahl {
    /// Das Modell bauen: Ebene, Punkte, Varianten.
    #[default]
    Bauen,
    /// Fragen an das Modell stellen.
    Fragen,
    /// Der Text der Datei: eigener Arbeitsbereich neben Bauen und Fragen.
    Code,
}

impl Vorwahl {
    /// Alle in der Reihenfolge der Leiste.
    pub const ALLE: [Self; 3] = [Self::Bauen, Self::Fragen, Self::Code];

    /// Name auf dem Knopf.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Bauen => t!("Bauen", "Build"),
            Self::Fragen => t!("Fragen", "Ask"),
            Self::Code => t!("Code", "Code"),
        }
    }
}

/// Der Zustand eines Fensters. Die Signale gehören dem Fenster; Ansichten bekommen sie
/// über den Kontext.
#[derive(Clone, Copy)]
pub struct Fensterzustand {
    /// Projekt und offene Datei.
    pub projekt: Signal<Projektzustand>,
    /// Stand des Ordners im offenen Projekt; steigt bei jeder Änderung, auch von außen.
    /// Abfragen nehmen ihn in ihren Schlüssel und fragen dann neu.
    pub stand: Signal<Ordnerstand>,
    /// Gewählte Vorwahl.
    pub vorwahl: Signal<Vorwahl>,
    /// Aufteilung der Arbeitsfläche.
    pub felder: Signal<Felder>,
    /// Was gewählt ist; gehört zur offenen Datei (leer nach Wechsel von Datei oder Projekt).
    pub auswahl: Signal<Auswahl>,
    /// Kamera des Ebenenbilds; gehört zur offenen Datei (zurückgesetzt beim Wechsel).
    pub kamera: Signal<Kamera>,
    /// Offene Ebene und was ihr Bild behält (gemerkte Kameras, Schalter, Baum); gehört
    /// zur offenen Datei. Gehört dem Bauen-Strang, Fragen liest es nur.
    pub ebene: Signal<Ebenenstand>,
    /// Die Fragen je Datei und die Antwort auf die offene (Vorwahl Fragen).
    pub fragen: crate::fragen::Fragenzustand,
    /// Befehle an das Projekt: Rückgängig/Wiederholen, Rückmeldung, Vorschau
    /// ([`crate::aendern`]). Gemeinsam für alle Vorwahlen.
    pub aendern: Signal<crate::aendern::Aenderungsstand>,
    /// Codeansicht und Umschalter der Mitte von Bauen; ungespeicherter Text je Datei
    /// ([`crate::code`]). Bleibt beim Wechsel der Datei (die Codeansicht prüft selbst, zu
    /// welcher Datei und welchem Projekt ihr Text gehört).
    pub code: crate::code::Codestand,
    /// Das offene Werkzeug (Skizze …) mit seinem Stand; gehört zur offenen Datei. Ist eines
    /// offen, zeigt Bauen das Werkzeug statt der Ebene ([`crate::werkzeuge`]).
    pub werkzeug: crate::werkzeuge::Werkzeugzustand,
    /// Die Bibliothek links in Bauen: Reiter, Suche, ein gezogener Baustein.
    pub bibliothek: Signal<crate::bauen::bibliothek::Bibliothekstand>,
    /// Wo der Zeiger beim Ziehen eines Bausteins steht (Fensterkoordinaten); eigenes
    /// Signal, damit eine Bewegung nur den Geist neu zeichnet.
    pub zugpunkt: Signal<Option<(f64, f64)>>,
}

impl Fensterzustand {
    /// Leer, ohne Projekt. Kein Hook: legt die Signale im Besitz des Aufrufers an.
    #[must_use]
    pub fn neu() -> Self {
        Self {
            projekt: Signal::new(Projektzustand::Keins),
            stand: Signal::new(Ordnerstand::ANFANG),
            vorwahl: Signal::new(Vorwahl::default()),
            felder: Signal::new(Felder::default()),
            auswahl: Signal::new(Auswahl::default()),
            kamera: Signal::new(Kamera::default()),
            ebene: Signal::new(Ebenenstand::default()),
            fragen: crate::fragen::Fragenzustand::neu(),
            aendern: Signal::new(crate::aendern::Aenderungsstand::default()),
            code: crate::code::Codestand::neu(),
            werkzeug: crate::werkzeuge::Werkzeugzustand::neu(),
            bibliothek: Signal::new(crate::bauen::bibliothek::Bibliothekstand::default()),
            zugpunkt: Signal::new(None),
        }
    }

    /// Setzt zurück, was zur offenen Datei gehört (Auswahl, Kamera, Ebene). `projekt.rs` ruft das
    /// bei jedem Wechsel der Datei oder des Projekts.
    pub fn datei_gewechselt(self) {
        let Self {
            mut auswahl,
            mut kamera,
            mut ebene,
            mut aendern,
            werkzeug,
            ..
        } = self;
        let mut werkzeug_offen = werkzeug.offen;
        werkzeug_offen.set(None);
        auswahl.set(Auswahl::default());
        kamera.set(Kamera::default());
        ebene.set(Ebenenstand::default());
        // Die Geschichte bleibt: Rückgängig prüft den Text jeder Datei selbst.
        aendern.with_mut(|a| {
            a.meldung = None;
            a.vorschau = None;
            a.zeige.clear();
        });
    }
}

impl Fensterzustand {
    /// Setzt zurück, was zum offenen Projekt gehört: alles von [`Self::datei_gewechselt`]
    /// und dazu Rückgängig/Wiederholen (die Schritte nennen Dateien des alten Projekts).
    /// `projekt.rs` ruft das beim Öffnen eines Projekts, die Kopfleiste beim Schließen.
    pub fn projekt_gewechselt(self) {
        self.datei_gewechselt();
        // Fragen gelten je Datei; eine gleichnamige Datei im neuen Projekt ist eine andere.
        self.fragen.projekt_gewechselt();
        let mut aendern = self.aendern;
        aendern.with_mut(|a| {
            a.geschichte = crate::aendern::Geschichte::default();
            a.meldung = None;
            a.laeuft = false;
        });
    }
}

/// Was eine Vorwahl in die vier Felder der Werkbank legt.
pub struct Felderinhalt {
    /// Titel links.
    pub titel_links: String,
    /// Inhalt links.
    pub links: Element,
    /// Das Modell in der Mitte.
    pub mitte: Element,
    /// Titel rechts.
    pub titel_rechts: String,
    /// Inhalt rechts.
    pub rechts: Element,
    /// Titel unten.
    pub titel_unten: String,
    /// Inhalt unten.
    pub unten: Element,
}

/// Womit das erste Fenster startet (aus der Befehlszeile oder dem zuletzt offenen Ordner).
#[derive(Clone)]
pub struct Start(pub Option<Startziel>);

/// Das Fenster: Stil, Kopfleiste, Startseite oder Arbeitsfläche. Der Wechsel der Sprache
/// zeichnet alles darunter neu; der Zustand des Fensters bleibt, weil er hier oben liegt.
#[component]
pub fn Fenster() -> Element {
    // Einen Zustand von oben (die Rauchprobe in `app/examples/`) übernehmen, sonst einen neuen.
    let zustand = use_hook(|| {
        try_consume_context::<Fensterzustand>()
            .unwrap_or_else(|| provide_context(Fensterzustand::neu()))
    });
    // Die Dateiliste unter dem Dateinamen in der Kopfleiste (Klick oder Strg+O). Liegt
    // hier oben, damit Strg+O überall im Fenster wirkt.
    let mut dateien_auf = use_signal(|| false);
    // Der Finder (Strg+K), ebenso überall im Fenster.
    let mut finder_auf = use_signal(|| false);
    // Das Wurzel-Element, das die Tasten fängt (Fokus zurück nach einem Formular).
    let mut wurzel = use_context_provider(|| crate::tasten::Wurzel(Signal::new(None)));
    use_hook(move || {
        if let Some(ziel) = try_consume_context::<Start>().and_then(|s| s.0) {
            oeffne(zustand, ziel);
        }
    });
    // Klick oder Tab in ein Textfeld markiert seinen Inhalt (Tippen überschreibt).
    crate::feld::use_vorauswahl();
    // Größe und Lage des Fensters: beim Start prüfen, beim Schließen merken.
    crate::fensterlage::use_fensterlage();
    // Datei, Vorwahl, Ebene und Frage für den nächsten Start merken.
    crate::sitzung::use_sitzung_merken(zustand);
    // Hell oder dunkel: Titelleiste und Thema des Systems.
    crate::thema::use_thema();
    let klasse = if crate::thema::dunkel() {
        "app dunkel"
    } else {
        "app"
    };
    // Die Höhe der unteren Leiste merkt sich jede Vorwahl für sich.
    let mut vorher = use_signal(|| *zustand.vorwahl.peek());
    use_effect(move || {
        let jetzt = (zustand.vorwahl)();
        let davor = *vorher.peek();
        if davor != jetzt {
            vorher.set(jetzt);
            // Nur Fragen hat unten die Verläufe; Bauen und Code teilen sich die Meldungen.
            if (davor == Vorwahl::Fragen) == (jetzt == Vorwahl::Fragen) {
                return;
            }
            let mut felder = zustand.felder;
            felder.with_mut(Felder::tausche_unten);
        }
    });
    // Fenstertitel: Datei und Projekt.
    use_effect(move || {
        let titel = match &*zustand.projekt.read() {
            Projektzustand::Offen(o) => match &o.datei {
                Some(d) => format!("{d} – {} – wirknetz", o.projekt.name()),
                None => format!("{} – wirknetz", o.projekt.name()),
            },
            Projektzustand::Keins
            | Projektzustand::Oeffnet { .. }
            | Projektzustand::Fehler { .. } => "wirknetz".to_owned(),
        };
        dioxus::desktop::window().set_title(&titel);
    });
    let sprache = SPRACHE();
    let offen = zustand.projekt.read().offen().is_some();
    // Ein `key` wirkt nur in einer Liste: Als Liste aus einem Eintrag baut der Wechsel der
    // Sprache alles darunter wirklich neu (ein einzelnes Element mit `key` behielt seine
    // Kinder, und Bauteile ohne geänderte Eigenschaften zeigten die alte Sprache).
    rsx! {
        for sprache in std::iter::once(sprache) {
        div { key: "{sprache.kuerzel()}", class: klasse, lang: sprache.kuerzel(),
            // Fokussierbar, damit Tasten wie Strg+O hier ankommen, wo im Fenster auch geklickt
            // wurde.
            tabindex: "-1",
            onmounted: move |e| async move {
                let daten = e.data();
                wurzel.0.set(Some(std::rc::Rc::clone(&daten)));
                let _ = daten.set_focus(true).await;
            },
            onkeydown: move |e| {
                let m = e.modifiers();
                let Some(k) = crate::tasten::kuerzel(
                    &e.key(),
                    m.ctrl() || m.meta(),
                    m.shift(),
                    m.alt(),
                    *zustand.vorwahl.peek(),
                    zustand.werkzeug.offene_art(),
                ) else {
                    return;
                };
                let getan = match k {
                    crate::tasten::Kuerzel::DateiWaehlen => {
                        if offen {
                            dateien_auf.toggle();
                        }
                        offen
                    }
                    crate::tasten::Kuerzel::Finden => {
                        if offen {
                            dateien_auf.set(false);
                            finder_auf.set(true);
                        }
                        offen
                    }
                    crate::tasten::Kuerzel::Abbrechen if finder_auf() => {
                        finder_auf.set(false);
                        true
                    }
                    crate::tasten::Kuerzel::Rueckgaengig => {
                        crate::aendern::rueckgaengig(zustand);
                        true
                    }
                    crate::tasten::Kuerzel::Wiederholen => {
                        crate::aendern::wiederholen(zustand);
                        true
                    }
                    crate::tasten::Kuerzel::Abbrechen if dateien_auf() => {
                        dateien_auf.set(false);
                        true
                    }
                    // Ist die Dateiliste offen, schließt Esc sie, nicht das Werkzeug.
                    crate::tasten::Kuerzel::Werkzeug(_) if dateien_auf() && e.key() == Key::Escape => {
                        dateien_auf.set(false);
                        true
                    }
                    crate::tasten::Kuerzel::Werkzeug(t) => crate::werkzeuge::taste(zustand, t),
                    andere => crate::ebene::aktion::taste(zustand, andere),
                };
                if getan {
                    e.prevent_default();
                }
            },
            style { {crate::STIL} }
            Kopfleiste { dateien_auf, finder_auf }
            if offen && finder_auf() {
                crate::finder::Finder { offen: finder_auf }
            }
            if offen {
                {
                    // Jede Vorwahl liefert ihre Felder aus ihrem eigenen Modul.
                    let f = match (zustand.vorwahl)() {
                        Vorwahl::Bauen if zustand.werkzeug.ist_offen() => crate::werkzeuge::felder(),
                        Vorwahl::Bauen => crate::bauen::felder(),
                        Vorwahl::Fragen => crate::fragen::felder(),
                        Vorwahl::Code => crate::code::felder(),
                    };
                    rsx! {
                        Werkbank {
                            felder: zustand.felder,
                            titel_links: f.titel_links,
                            links: f.links,
                            mitte: f.mitte,
                            titel_rechts: f.titel_rechts,
                            rechts: f.rechts,
                            titel_unten: f.titel_unten,
                            unten: f.unten,
                        }
                        // Ablehnungen und Hinweise schweben über allem: Sie schieben nichts.
                        div { class: "rueckmeldung-schwebend", crate::ebene::leiste::Rueckmeldung {} }
                    }
                }
            } else {
                Startseite {}
            }
        }
        }
    }
}

/// Die Kopfleiste: Marke, Projekt, offene Datei (mit der Dateiliste darunter), Vorwahl,
/// rechts Hell/Dunkel und die Sprache.
#[component]
fn Kopfleiste(dateien_auf: Signal<bool>, finder_auf: Signal<bool>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut vorwahl = fenster.vorwahl;
    let mut projekt = fenster.projekt;
    let jetzt = vorwahl();
    let offen = projekt.read().offen().cloned();
    // Ein Punkt am Reiter Code, solange dort Text nicht gespeichert ist.
    let ungespeichert = fenster
        .code
        .sitzung
        .read()
        .as_ref()
        .is_some_and(|s| !s.zustand.gut() || s.ungespeichert());
    rsx! {
        header { class: "kopf", role: "banner",
            span { class: "marke", Logo {} "wirknetz" }
            if let Some(o) = &offen {
                button {
                    r#type: "button",
                    class: "projekt-knopf",
                    title: "{o.projekt.wurzel.display()}",
                    onclick: move |_| waehle_ordner(fenster),
                    {format!("📁 {}", o.projekt.name())}
                }
                button {
                    r#type: "button",
                    class: "klappe",
                    title: t!("Projekt schließen", "Close project"),
                    onclick: move |_| {
                        fenster.projekt_gewechselt();
                        projekt.set(Projektzustand::Keins);
                    },
                    "✕"
                }
                Dateiknopf { auf: dateien_auf }
                nav { class: "vorwahl",
                    for v in Vorwahl::ALLE {
                        button {
                            r#type: "button",
                            class: if v == jetzt { "aktiv" },
                            onclick: move |_| {
                                if v == Vorwahl::Code {
                                    crate::code::zum_code(fenster);
                                } else if jetzt == Vorwahl::Code && v == Vorwahl::Bauen {
                                    // Zurück nach Bauen wählt das Element an der Schreibmarke.
                                    let ansicht = *fenster.code.ansicht.peek();
                                    crate::code::wechsle(fenster, ansicht);
                                } else {
                                    vorwahl.set(v);
                                }
                            },
                            "{v.name()}"
                            if v == Vorwahl::Code && ungespeichert {
                                span {
                                    class: "ungespeichert",
                                    title: t!("Text nicht gespeichert", "Text not saved"),
                                    " •"
                                }
                            }
                        }
                    }
                }
            }
            span { class: "kopf-rest" }
            crate::arbeit::Rechenanzeige {}
            if offen.is_some() {
                crate::finder::FinderKnopf { offen: finder_auf }
            }
            crate::aktualisierung::Aktualisierung {}
            crate::thema::Themawahl {}
            Sprachwahl {}
        }
    }
}

/// Die Welle des Logos (aus `app/symbole/wirknetz.svg`, gerundet, jeder zweite Punkt).
const LOGO_WELLE: &str = "M9,17.5 10.15,18.21 11.3,20.27 12.45,23.48 13.6,27.52 14.75,32 15.9,36.48 17.05,40.52 18.2,43.73 19.35,45.8 20.5,46.53 21.65,45.87 22.8,43.91 23.95,40.92 25.1,37.26 26.25,33.37 27.4,29.71 28.55,26.62 29.7,24.34 30.85,22.96 32,22.5 33.15,22.96 34.3,24.34 35.45,26.62 36.6,29.71 37.75,33.37 38.9,37.26 40.05,40.92 41.2,43.91 42.35,45.87 43.5,46.53 44.65,45.8 45.8,43.73 46.95,40.52 48.1,36.48 49.25,32 50.4,27.52 51.55,23.48 52.7,20.27 53.85,18.21 55,17.5";

/// Das Logo der App, aus denselben Formen wie `app/symbole/wirknetz.svg`. Die Farben kommen
/// aus CSS-Variablen (`--logo-*`), im Dunkelmodus hell auf dunkel umgekehrt.
#[component]
fn Logo() -> Element {
    rsx! {
        svg { class: "logo", view_box: "0 0 64 64", width: "20", height: "20", "aria-hidden": "true",
            rect { class: "logo-grund", width: "64", height: "64", rx: "14" }
            path { class: "logo-welle", d: LOGO_WELLE }
            circle { class: "logo-grund", cx: "43.5", cy: "46.53", r: "10.5" }
            circle { class: "logo-punkt", cx: "43.5", cy: "46.53", r: "7" }
        }
    }
}

/// Der Name der offenen Datei mit ihrer Fehlerzahl; ein Klick (oder Strg+O) klappt die
/// Dateiliste mit Filter darunter auf. Der einzige Ort, an dem man die Datei wechselt.
#[component]
fn Dateiknopf(auf: Signal<bool>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let liste = crate::dateiwahl::use_dateiliste();
    let datei = fenster.projekt.read().offen().and_then(|o| o.datei.clone());
    let fehler = match (&*liste.read(), &datei) {
        (crate::arbeit::Abfrage::Da(Some(l)), Some(d)) => l
            .dateien
            .iter()
            .find(|e| &e.pfad == d)
            .map(|e| (e.eigene_fehler, crate::dateiwahl::fehlertext(e))),
        _ => None,
    };
    let name = datei.as_ref().map_or_else(
        || t!("Datei wählen", "Choose file").to_owned(),
        ToString::to_string,
    );
    rsx! {
        div { class: "datei-wahl",
            button {
                r#type: "button",
                class: if auf() { "datei-knopf auf" } else { "datei-knopf" },
                title: t!("Datei wechseln (Strg+O)", "Switch file (Ctrl+O)"),
                onclick: move |_| auf.toggle(),
                span { class: "datei-name", "{name}" }
                if let Some((eigene, text)) = fehler.filter(|(_, t)| !t.is_empty()) {
                    span { class: if eigene > 0 { "fehlerzahl schlecht" } else { "fehlerzahl" }, "{text}" }
                }
                span { class: "datei-pfeil", "▾" }
            }
            if auf() {
                div { class: "datei-decke", onclick: move |_| auf.set(false) }
                div { class: "datei-liste",
                    crate::dateiwahl::Dateiwahl { fang: true, gewaehlt: move |()| auf.set(false) }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dioxus::dioxus_core::{ScopeId, VirtualDom};
    use protokoll::{Aenderung, Befehl, DateiPfad, Ebenenwahl, GroesseName, Rolle};

    use super::*;
    use crate::aendern::{Richtung, Ziel};
    use crate::auswahl::Gewaehlt;

    fn leer() -> Element {
        rsx! {}
    }

    /// Ein Fensterzustand ohne Fenster: Signale brauchen nur eine laufende Dioxus-Umgebung.
    fn im_fenster(pruefe: impl FnOnce(Fensterzustand)) {
        let mut dom = VirtualDom::new(leer);
        dom.rebuild_in_place();
        dom.in_scope(ScopeId::ROOT, || pruefe(Fensterzustand::neu()));
    }

    fn datei() -> DateiPfad {
        DateiPfad::neu("modell.wn").unwrap()
    }

    /// Füllt alles, was zur offenen Datei oder zum Projekt gehört.
    fn fuelle(f: &Fensterzustand) {
        let Fensterzustand {
            mut auswahl,
            mut ebene,
            mut aendern,
            fragen,
            ..
        } = *f;
        auswahl.set(Auswahl::nur(Gewaehlt::Groesse(GroesseName::neu("a"))));
        ebene.with_mut(|e| e.bloecke_aus = true);
        aendern.with_mut(|a| {
            a.geschichte.gespeichert(
                Richtung::Neu,
                vec![Aenderung {
                    datei: datei(),
                    vorher: "alt".into(),
                    nachher: "neu".into(),
                }],
            );
            a.melde("erledigt", false);
        });
        let mut fragen_je_datei = fragen.fragen;
        fragen_je_datei.with_mut(|x| {
            x.fuer(&datei())
                .nimm_auf(GroesseName::neu("a"), Rolle::Gesucht);
        });
    }

    #[test]
    fn dateiwechsel_behaelt_geschichte_und_fragen() {
        im_fenster(|f| {
            fuelle(&f);
            f.datei_gewechselt();
            assert!(f.auswahl.peek().ist_leer());
            assert!(!f.ebene.peek().bloecke_aus);
            assert!(f.aendern.peek().meldung.is_none());
            // Rückgängig über Dateien: Die Schritte bleiben, `dienst` prüft den Text je Datei.
            assert!(f.aendern.peek().geschichte.kann_zurueck());
            assert!(!f.fragen.fragen.peek().von(&datei()).ist_leer());
        });
    }

    #[test]
    fn projektwechsel_raeumt_alles_der_dateien_weg() {
        im_fenster(|f| {
            fuelle(&f);
            f.projekt_gewechselt();
            assert!(f.auswahl.peek().ist_leer());
            assert!(!f.ebene.peek().bloecke_aus);
            let a = f.aendern.peek();
            assert!(!a.geschichte.kann_zurueck());
            assert!(a.meldung.is_none());
            // Eine gleichnamige Datei im neuen Projekt bekommt nicht die alte Frage.
            assert!(f.fragen.fragen.peek().von(&datei()).ist_leer());
        });
    }

    #[test]
    fn code_mit_fehlern_sperrt_befehle_an_die_dateien() {
        im_fenster(|f| {
            let mut s = crate::code::sitzung::Sitzung::geladen(
                datei(),
                Ordnerstand::ANFANG,
                "quantity a [m] 0..\n".to_owned(),
                Vec::new(),
                std::collections::BTreeMap::new(),
            );
            "quantity a [m\n".clone_into(&mut s.getippt);
            let _ = s.gesetzt(
                "quantity a [m\n",
                Ok(protokoll::Gesetzt::EigeneFehler {
                    meldungen: Vec::new(),
                }),
            );
            let mut sitzung = f.code.sitzung;
            sitzung.set(Some(s));
            assert!(f.code.sperrt());
            let ziel = Ziel {
                datei: datei(),
                ebene: Ebenenwahl::Oberste,
            };
            let befehl = Befehl::Entfernen(vec!["groesse:a".into()]);
            crate::aendern::fuehre(f, ziel, befehl, "entfernt");
            let a = f.aendern.peek();
            let m = a.meldung.as_ref().expect("Rückmeldung zur Sperre");
            assert!(m.fehler);
            assert!(!a.laeuft, "kein Befehl darf losgehen");
            drop(a);
            // Gespeichert (oder verworfen) gibt die Dateien wieder frei.
            sitzung.with_mut(|s| {
                if let Some(s) = s {
                    s.gespeichert.clone_from(&s.getippt);
                }
            });
            assert!(!f.code.sperrt());
        });
    }
}
