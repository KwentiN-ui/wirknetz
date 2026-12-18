//! Codeansicht: der Text der offenen Datei in `CodeMirror` 6, und der Umschalter Ebene /
//! Code / Punkte / Varianten in der Mitte von Bauen.
//!
//! - [`bruecke`]: JavaScript für `CodeMirror` über `eval` (sonst nur noch `ebene::kamera`), mit
//!   schmaler Schnittstelle (Befehle hinein, Ereignisse heraus).
//! - [`anfragen`]: Vorschläge, Auskunft, Korrekturen, Formatieren direkt aus `dienst`.
//! - [`sitzung`]: getippter und gespeicherter Text, Speicherzustand, Entwürfe (rein).
//! - [`ansicht`]: das Bauteil, das alles verdrahtet; [`kurzreferenz`] daneben.
//!
//! Was den Wechsel von Ansicht und Sprache überstehen muss (ungespeicherter Text,
//! Entwürfe), liegt im [`Codestand`] des Fensters.

pub mod ablage;
pub mod anfragen;
pub mod ansicht;
pub mod bruecke;
pub mod folge;
pub mod kurzreferenz;
pub mod sitzung;

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use dioxus::prelude::*;
use protokoll::DateiPfad;

use crate::ebene::Ebenenansicht;
use crate::fenster::{Felderinhalt, Fensterzustand, Vorwahl};
use crate::projekt::Projekt;
use sitzung::{Entwurf, Entwurfsfund, Sitzung};

/// Was die Mitte von Bauen zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mittelansicht {
    /// Das Bild der Ebene.
    #[default]
    Ebene,
    /// Die Punkte der Datei als Tabelle.
    Punkte,
    /// Die Variantentabellen der Ebene.
    Varianten,
}

impl Mittelansicht {
    /// Alle in der Reihenfolge der Reiter.
    pub const ALLE: [Self; 3] = [Self::Ebene, Self::Punkte, Self::Varianten];

    /// Name auf dem Reiter.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Ebene => t!("Ebene", "Level"),
            Self::Punkte => t!("Punkte", "Points"),
            Self::Varianten => t!("Varianten", "Variants"),
        }
    }
}

/// Ungespeicherte Texte je Datei eines Projekts. Gehört zu genau einem Projekt; ein
/// anderes Projekt beginnt leer.
#[derive(Debug, Default)]
pub struct Entwuerfe {
    projekt: Weak<Projekt>,
    je_datei: BTreeMap<DateiPfad, Entwurf>,
}

impl Entwuerfe {
    /// Die Entwürfe des Projekts `projekt` (leer, wenn bisher ein anderes galt).
    pub fn von(&mut self, projekt: &Arc<Projekt>) -> &mut BTreeMap<DateiPfad, Entwurf> {
        if !Weak::ptr_eq(&self.projekt, &Arc::downgrade(projekt)) {
            self.projekt = Arc::downgrade(projekt);
            self.je_datei.clear();
        }
        &mut self.je_datei
    }
}

/// Zustand der Codeansicht im Fenster: übersteht den Wechsel zwischen Ebene und Code,
/// den Wechsel der Sprache und den Wechsel der Datei.
#[derive(Clone, Copy)]
pub struct Codestand {
    /// Was die Mitte von Bauen zeigt.
    pub ansicht: Signal<Mittelansicht>,
    /// Der Text der zuletzt geladenen Datei.
    pub sitzung: Signal<Option<Sitzung>>,
    /// Das Projekt, zu dem `sitzung` gehört.
    pub projekt: Signal<Weak<Projekt>>,
    /// Ungespeicherte Texte von vorhin, je Datei.
    pub entwuerfe: Signal<Entwuerfe>,
    /// Ein Entwurf, den das Laden gefunden hat (Hinweis über dem Editor).
    pub fund: Signal<Option<Entwurfsfund>>,
    /// Kurzreferenz neben dem Code zeigen.
    pub referenz: Signal<bool>,
    /// Platz und Metadaten (`@ x, y`, `{…}`) eingeklappt; gilt für die Sitzung.
    pub metadaten_zu: Signal<bool>,
    /// Zeile, zu der der Editor springen soll, sobald er steht (ab 1).
    pub sprung: Signal<Option<usize>>,
    /// Zeile der Schreibmarke (ab 1).
    pub marke: Signal<Option<usize>>,
    /// Befehle an den gezeigten Editor (der Editor leert die Liste). Liegt hier, damit ein
    /// Speichern, das nach dem Verschwinden der Ansicht fertig wird, nicht ins Leere
    /// schreibt.
    pub befehle: Signal<Vec<bruecke::Editorbefehl>>,
    /// Speichern läuft nacheinander: eines läuft, der neueste Text wartet.
    pub speichern: Signal<Speichern>,
    /// Die Variantentabelle, zu der der Reiter Varianten rollen soll; danach `None`.
    pub tabelle: Signal<Option<String>>,
}

/// Speichern nacheinander, damit jedes auf dem Stand des vorigen aufsetzt.
#[derive(Clone, Default)]
pub struct Speichern {
    /// Ein Speichern läuft.
    pub laeuft: bool,
    /// Datei und Text, die danach gespeichert werden.
    pub wartet: Option<(Arc<Projekt>, DateiPfad, String)>,
}

impl Codestand {
    /// Leer, Mitte zeigt die Ebene.
    #[must_use]
    pub fn neu() -> Self {
        Self {
            ansicht: Signal::new(Mittelansicht::default()),
            sitzung: Signal::new(None),
            projekt: Signal::new(Weak::new()),
            entwuerfe: Signal::new(Entwuerfe::default()),
            fund: Signal::new(None),
            referenz: Signal::new(false),
            metadaten_zu: Signal::new(false),
            sprung: Signal::new(None),
            marke: Signal::new(None),
            befehle: Signal::new(Vec::new()),
            speichern: Signal::new(Speichern::default()),
            tabelle: Signal::new(None),
        }
    }

    /// Ob Befehle an die Dateien gesperrt sind: Der Text im Editor hat Fehler (oder ist
    /// veraltet) und ist nicht gespeichert. Ein Befehl liefe auf dem gespeicherten Text.
    #[must_use]
    pub fn sperrt(&self) -> bool {
        self.sitzung
            .peek()
            .as_ref()
            .is_some_and(|s| s.entwurfsmeldungen().is_some() && s.ungespeichert())
    }

    /// Die Meldungen des ungespeicherten Texts der Datei `datei` (für die Meldungsliste:
    /// Solange der Code Fehler hat, gelten sie statt der gespeicherten), sonst `None`.
    #[must_use]
    pub fn entwurfsmeldungen(&self, datei: &DateiPfad) -> Option<Vec<protokoll::Meldung>> {
        let s = self.sitzung.read();
        let s = s.as_ref().filter(|s| &s.datei == datei)?;
        s.entwurfsmeldungen().map(<[_]>::to_vec)
    }
}

/// Zeigt den Code und springt zur Zeile `zeile` (ab 1), etwa von einer Meldung aus.
pub fn springe(fenster: Fensterzustand, zeile: usize) {
    let mut sprung = fenster.code.sprung;
    let mut vorwahl = fenster.vorwahl;
    sprung.set(Some(zeile));
    vorwahl.set(Vorwahl::Code);
}

/// Wechselt zum Arbeitsbereich Code: Die Schreibmarke steht an der Zeile des zuerst
/// gewählten Elements der Ebene.
pub fn zum_code(fenster: Fensterzustand) {
    let mut vorwahl = fenster.vorwahl;
    if *vorwahl.peek() == Vorwahl::Code {
        return;
    }
    // Nur Bewegungen der Schreibmarke ab jetzt zählen beim Zurückwechseln.
    let mut marke = fenster.code.marke;
    marke.set(None);
    if let Some(z) = zeile_der_auswahl(&fenster) {
        springe(fenster, z);
        return;
    }
    vorwahl.set(Vorwahl::Code);
}

/// Wechselt die Mitte von Bauen zu `nach` (und aus dem Arbeitsbereich Code nach Bauen). Vom
/// Code zur Ebene: Das Element an der Schreibmarke wird gewählt (nur, wenn der Text
/// gespeichert ist; sonst passen die Zeilen des Bilds nicht).
pub fn wechsle(fenster: Fensterzustand, nach: Mittelansicht) {
    let Codestand {
        mut ansicht,
        marke,
        sitzung,
        ..
    } = fenster.code;
    let mut vorwahl = fenster.vorwahl;
    let aus_code = *vorwahl.peek() == Vorwahl::Code;
    if !aus_code && *ansicht.peek() == nach {
        return;
    }
    if aus_code && nach == Mittelansicht::Ebene {
        let gespeichert = sitzung
            .peek()
            .as_ref()
            .is_some_and(|s| s.zustand.gut() && !s.ungespeichert());
        if let Some(z) = *marke.peek()
            && gespeichert
        {
            let mut ebene = fenster.ebene;
            ebene.with_mut(|e| e.aus_code = Some(z));
        }
    }
    ansicht.set(nach);
    if aus_code {
        vorwahl.set(Vorwahl::Bauen);
    }
}

/// Die Zeile des zuerst gewählten Elements, das im gezeigten Bild der offenen Ebene liegt.
fn zeile_der_auswahl(fenster: &Fensterzustand) -> Option<usize> {
    let stand = fenster.ebene.peek();
    let bild = stand.gezeigt.as_ref().filter(|b| b.0.ort == stand.ort)?;
    let offen = fenster.projekt.peek().offen()?.datei.clone()?;
    if bild.0.offen != offen || !bild.0.im_offenen_text() {
        return None;
    }
    // Ungespeicherter Text im Editor: Die Zeilen des Bilds passen nicht mehr sicher.
    let veraendert = fenster
        .code
        .sitzung
        .peek()
        .as_ref()
        .is_some_and(|s| s.datei == offen && s.ungespeichert());
    if veraendert {
        return None;
    }
    let auswahl = fenster.auswahl.peek();
    auswahl.elemente().iter().find_map(|g| bild.0.zeile_von(g))
}

/// Die Mitte von Bauen: Reiter Ebene / Code / Punkte und darunter die gewählte Ansicht.
#[component]
pub fn BauenMitte() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let ansicht = fenster.code.ansicht;
    let jetzt = ansicht();
    let bibliothek = crate::bauen::standard::offene_bibliotheksdatei(&fenster);
    let bearbeiten = bibliothek.is_none();
    rsx! {
        div { class: "bauen-mitte",
            if let Some(d) = bibliothek {
                crate::bauen::standard::Schreibschutz { datei: d }
            }
            div { class: "mitte-reiter", role: "tablist",
                for a in Mittelansicht::ALLE {
                    button {
                        r#type: "button",
                        role: "tab",
                        class: if a == jetzt { "aktiv" } else { "" },
                        "aria-selected": a == jetzt,
                        onclick: move |_| wechsle(fenster, a),
                        {a.name()}
                    }
                }
            }
            div { class: "mitte-inhalt",
                match jetzt {
                    Mittelansicht::Ebene => rsx! { Ebenenansicht { bearbeiten } },
                    Mittelansicht::Punkte => rsx! {
                        crate::bauen::punkte::Punkteansicht {}
                    },
                    Mittelansicht::Varianten => rsx! {
                        crate::bauen::varianten::Variantenansicht {}
                    },
                }
            }
        }
    }
}

/// Der Arbeitsbereich Code: links Modell und Bibliothek, in der Mitte der Text, rechts die
/// Eigenschaften, unten die Meldungen. So lässt sich im Text bauen und nebenbei
/// auswählen, ohne die Ebene zu zeigen.
#[must_use]
pub fn felder() -> Felderinhalt {
    let mut f = crate::bauen::felder();
    f.mitte = rsx! { CodeMitte {} };
    f
}

/// Die Mitte des Arbeitsbereichs Code.
#[component]
fn CodeMitte() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let bearbeiten = crate::bauen::standard::offene_bibliotheksdatei(&fenster).is_none();
    rsx! {
        div { class: "bauen-mitte",
            div { class: "mitte-inhalt",
                folge::Eigenschaftenfolge { bearbeiten }
                ansicht::Codeansicht {}
            }
        }
    }
}
