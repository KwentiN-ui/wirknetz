//! Codeansicht: der Text der offenen Datei in `CodeMirror` 6, und der Umschalter Ebene /
//! Code / Punkte in der Mitte von Bauen.
//!
//! - [`bruecke`]: das einzige Modul der App mit JavaScript (`CodeMirror` über `eval`), mit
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
pub mod kurzreferenz;
pub mod sitzung;

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use dioxus::prelude::*;
use protokoll::DateiPfad;

use crate::ebene::Ebenenansicht;
use crate::fenster::Fensterzustand;
use crate::projekt::Projekt;
use sitzung::{Entwurf, Entwurfsfund, Sitzung};

/// Was die Mitte von Bauen zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mittelansicht {
    /// Das Bild der Ebene.
    #[default]
    Ebene,
    /// Der Text der Datei.
    Code,
    /// Die Punkte der Datei als Tabelle.
    Punkte,
}

impl Mittelansicht {
    /// Alle in der Reihenfolge der Reiter.
    pub const ALLE: [Self; 3] = [Self::Ebene, Self::Code, Self::Punkte];

    /// Name auf dem Reiter.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Ebene => t!("Ebene", "Level"),
            Self::Code => t!("Code", "Code"),
            Self::Punkte => t!("Punkte", "Points"),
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
            sprung: Signal::new(None),
            marke: Signal::new(None),
            befehle: Signal::new(Vec::new()),
            speichern: Signal::new(Speichern::default()),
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
    let Codestand {
        mut ansicht,
        mut sprung,
        ..
    } = fenster.code;
    sprung.set(Some(zeile));
    ansicht.set(Mittelansicht::Code);
}

/// Die Mitte von Bauen: Reiter Ebene / Code / Punkte und darunter die gewählte Ansicht.
#[component]
pub fn BauenMitte() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut ansicht = fenster.code.ansicht;
    let jetzt = ansicht();
    // Ein Punkt am Reiter Code, solange dort Text nicht gespeichert ist.
    let ungespeichert = fenster
        .code
        .sitzung
        .read()
        .as_ref()
        .is_some_and(|s| !s.zustand.gut() || s.ungespeichert());
    rsx! {
        div { class: "bauen-mitte",
            div { class: "mitte-reiter", role: "tablist",
                for a in Mittelansicht::ALLE {
                    button {
                        r#type: "button",
                        role: "tab",
                        class: if a == jetzt { "aktiv" } else { "" },
                        "aria-selected": a == jetzt,
                        onclick: move |_| ansicht.set(a),
                        {a.name()}
                        if a == Mittelansicht::Code && ungespeichert {
                            span {
                                class: "ungespeichert",
                                title: t!("Text nicht gespeichert", "Text not saved"),
                                " •"
                            }
                        }
                    }
                }
            }
            div { class: "mitte-inhalt",
                match jetzt {
                    Mittelansicht::Ebene => rsx! { Ebenenansicht { bearbeiten: true } },
                    Mittelansicht::Code => rsx! { ansicht::Codeansicht {} },
                    Mittelansicht::Punkte => rsx! {
                        p { class: "leer", {t!("Die Punkte-Tabelle folgt.", "The points table follows.")} }
                    },
                }
            }
        }
    }
}
