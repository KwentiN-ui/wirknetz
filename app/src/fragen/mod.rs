//! Die Vorwahl Fragen: links die Frage, in der Mitte die Antwort, rechts die Werkzeuge,
//! unten der Verlauf.
//!
//! Die Frage ist ein typisierter Zustand im Fenster ([`Fragen`], je Datei ein
//! [`Fragestand`]); er liegt mit der Antwort im [`Fragenzustand`] des Fensters, damit er
//! Sprach- und Vorwahlwechsel überlebt. Gerechnet wird in der Mitte (die nie zuklappt) über
//! `arbeit::use_rechnung_in` (höchstens eine Rechnung und eine wartende), damit Tippen und
//! Ziehen die Oberfläche nie aufhalten. `fenster.rs` ruft nur [`felder`].

mod abschnitt;
mod antwort;
mod aufraeumen;
mod band;
mod bestes;
mod bild;
pub mod daten;
mod diskret;
mod export;
mod faelle;
mod groessenliste;
mod gruppen;
pub(crate) mod lauf;
mod lesen;
mod rechengang;
mod schieber;
mod spalte;
mod tabellenkarten;
mod varianten;
mod verlauf;
pub mod weitere;
mod werkzeuge;
mod zahlfeld;
mod zeit;
mod ziel;
mod zusatz;
mod zustand;

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{Antwort, DateiPfad, FrageFehler};

pub use zustand::{Fragen, Fragestand, Rollenwahl};

use crate::arbeit::{Abfrage, Rechnung};
use crate::fenster::{Felderinhalt, Fensterzustand};
use crate::projekt::OrdnerZeiger;

/// Zustand der Vorwahl Fragen im Fenster: die Fragen je Datei und die Antwort auf die
/// Frage an die offene Datei.
#[derive(Clone, Copy)]
pub struct Fragenzustand {
    /// Die Fragen je Datei.
    pub fragen: Signal<Fragen>,
    /// Die Antwort auf die Frage an die offene Datei (`None`: die Frage sucht nichts).
    pub antwort: Rechnung<Option<Result<Antwort, FrageFehler>>>,
    /// Die letzte gültige Antwort mit ihrer Datei; scheitert eine neue, bleibt sie blass
    /// stehen.
    pub gute: Signal<Option<(DateiPfad, Antwort)>>,
    /// Der rechte Reiter (Werkzeug).
    pub werkzeug: Signal<werkzeuge::Werkzeug>,
    /// Werte der Gesuchten beim Beginn einer Geste am Schieber; die Antwort zeigt die
    /// Änderung dagegen. `None` außerhalb einer Geste.
    pub bezug: Signal<Option<Vec<(protokoll::GroesseName, f64)>>>,
    /// Unschärfe der letzten gültigen Antwort (`None`: keine unsichere bekannte Größe).
    pub unschaerfe: Rechnung<Option<Result<protokoll::Unschaerfeantwort, String>>>,
    /// Antwort über die Bereiche der Frage (`None`: keine Größe über einem Bereich).
    pub bereich: Rechnung<Option<Result<protokoll::Bereichsantwort, String>>>,
    /// Der Verlauf unten.
    pub verlauf: verlauf::Verlaufszustand,
    /// Die Verläufe über x.
    pub lauf: lauf::Laufzustand,
    /// Der Verlauf über eine Auswahl.
    pub diskret: diskret::Wahlzustand,
    /// Die Fälle der Antwort (aufgeklappt, eben gewechselt).
    pub faelle: faelle::Fallzustand,
    /// Die Suche nach dem Besten.
    pub bestes: bestes::Bestesstand,
    /// Angaben zu den Größen der Frage (aus der Spalte links), für Prüfungen der Suchleiste.
    pub infos: Signal<Vec<protokoll::GroesseInfo>>,
    /// Die Variantentabelle (Frage über diskrete Achsen).
    pub varianten: varianten::Variantenstand,
    /// Reiter und Abschnitte der linken Spalte.
    pub spalte: Signal<abschnitt::Spaltenzustand>,
    /// Die Frage vor dem letzten „Frage leeren“, mit ihrer Datei: „zurückholen“ setzt sie
    /// wieder ein, solange die Frage leer geblieben ist.
    pub geleert: Signal<Option<(DateiPfad, Fragestand)>>,
    /// Die Frage im Ebenenbild unter der Antwort.
    pub bild: bild::Bildzustand,
    /// Die Suche nach weiteren Lösungen.
    pub weitere: weitere::Weiterezustand,
}

impl Fragenzustand {
    /// Leer, für ein neues Fenster. Kein Hook: legt die Signale im Besitz des Aufrufers an
    /// (`Fenster`).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            fragen: Signal::new(Fragen::default()),
            antwort: Rechnung::neu(),
            gute: Signal::new(None),
            werkzeug: Signal::new(werkzeuge::Werkzeug::default()),
            bezug: Signal::new(None),
            unschaerfe: Rechnung::neu(),
            bereich: Rechnung::neu(),
            verlauf: verlauf::Verlaufszustand::neu(),
            lauf: lauf::Laufzustand::neu(),
            diskret: diskret::Wahlzustand::neu(),
            faelle: faelle::Fallzustand::neu(),
            bestes: bestes::Bestesstand::neu(),
            infos: Signal::new(Vec::new()),
            varianten: varianten::Variantenstand::neu(),
            spalte: Signal::new(abschnitt::Spaltenzustand::default()),
            geleert: Signal::new(None),
            bild: bild::Bildzustand::neu(),
            weitere: weitere::Weiterezustand::neu(),
        }
    }

    /// Vergisst, was zu Dateien des alten Projekts gehört: die Fragen je Datei, die letzte
    /// gute Antwort, Hervorhebungen im Bild, Gestenbezug und den Auftrag der Suche nach dem
    /// Besten. (Die Rückmeldung der Befehle gehört `aendern` und wird dort zurückgesetzt.)
    /// Reiter und Abschnitte der Spalte bleiben.
    pub fn projekt_gewechselt(self) {
        let Self {
            mut fragen,
            mut gute,
            mut geleert,
            mut bezug,
            bestes,
            bild,
            ..
        } = self;
        let mut auftrag = bestes.auftrag;
        let (mut betont, mut hervor) = (bild.betont, bild.hervor);
        fragen.set(Fragen::default());
        gute.set(None);
        geleert.set(None);
        betont.set(None);
        hervor.set(None);
        bezug.set(None);
        auftrag.set(None);
    }
}

/// Die offene Datei mit ihrem Ordner, falls eine offen ist.
#[derive(Clone, PartialEq)]
pub struct Offen {
    /// Der Ordner des Projekts.
    pub ordner: OrdnerZeiger,
    /// Die Datei.
    pub datei: DateiPfad,
}

/// Zugang der Ansichten zur Frage: liest und ändert den Zustand im Fenster.
#[derive(Clone, Copy)]
pub struct Fragelage {
    fenster: Fensterzustand,
}

impl Fragelage {
    /// Aus dem Kontext des Fensters (ein Hook: oben im Bauteil rufen).
    #[must_use]
    pub fn hole() -> Self {
        Self {
            fenster: use_context::<Fensterzustand>(),
        }
    }

    /// Aus dem Fensterzustand, ohne Hook (etwa für den Finder, der in die Frage aufnimmt).
    #[must_use]
    pub fn von(fenster: Fensterzustand) -> Self {
        Self { fenster }
    }

    /// Der Zustand der Vorwahl Fragen.
    #[must_use]
    pub fn zustand(self) -> Fragenzustand {
        self.fenster.fragen
    }

    /// Stand des Ordners (liest das Signal: die Ansicht folgt ihm).
    #[must_use]
    pub fn ordnerstand(self) -> protokoll::Ordnerstand {
        (self.fenster.stand)()
    }

    /// Die Frage an die offene Datei, ohne die Ansicht an die Signale zu binden.
    #[must_use]
    pub fn stand_jetzt(self) -> Option<Fragestand> {
        let datei = self.fenster.projekt.peek().offen()?.datei.clone()?;
        Some(self.fenster.fragen.fragen.peek().von(&datei))
    }

    /// Wechselt nach Bauen mit `g` gewählt (etwa um dort den Bereich einer Größe
    /// einzutragen).
    pub fn zeige_in_bauen(self, g: protokoll::GroesseName) {
        let mut f = self.fenster;
        f.auswahl.set(crate::auswahl::Auswahl::nur(
            crate::auswahl::Gewaehlt::Groesse(g),
        ));
        f.vorwahl.set(crate::fenster::Vorwahl::Bauen);
    }

    /// Die offene Datei (liest das Signal).
    #[must_use]
    pub fn offen(self) -> Option<Offen> {
        let projekt = self.fenster.projekt.read();
        let o = projekt.offen()?;
        Some(Offen {
            ordner: OrdnerZeiger(Arc::clone(&o.projekt.ordner)),
            datei: o.datei.clone()?,
        })
    }

    /// Die Frage an die offene Datei (liest die Signale).
    #[must_use]
    pub fn stand(self) -> Option<Fragestand> {
        let o = self.offen()?;
        Some(self.fenster.fragen.fragen.read().von(&o.datei))
    }

    /// Ändert die Frage an die offene Datei.
    pub fn aendere(self, f: impl FnOnce(&mut Fragestand)) {
        let Some(datei) = self
            .fenster
            .projekt
            .peek()
            .offen()
            .and_then(|o| o.datei.clone())
        else {
            return;
        };
        let mut fragen = self.fenster.fragen.fragen;
        f(fragen.write().fuer(&datei));
    }

    /// Die letzte gültige Antwort auf eine Frage an die offene Datei.
    #[must_use]
    pub fn gute(self) -> Option<Antwort> {
        let o = self.offen()?;
        // Sucht die Frage nichts, gibt es keine Antwort: nichts Altes zeigen.
        if !self.stand().is_some_and(|s| s.frage.sucht_etwas()) {
            return None;
        }
        self.fenster
            .fragen
            .gute
            .read()
            .as_ref()
            .filter(|(d, _)| *d == o.datei)
            .map(|(_, a)| a.clone())
    }

    /// Der Fehler der neuesten Antwort, falls sie scheiterte.
    #[must_use]
    pub fn fehler(self) -> Option<FrageFehler> {
        match &*self.fenster.fragen.antwort.ergebnis.read() {
            Abfrage::Da(Some(Err(f))) => Some(f.clone()),
            Abfrage::Da(Some(Ok(_)) | None) | Abfrage::Laeuft | Abfrage::Ausgefallen => None,
        }
    }

    /// Führt einen Befehl auf der obersten Ebene der offenen Datei aus, über
    /// [`crate::aendern`]: mit Rückgängig, Rückmeldung wie im Bauen, und danach fragen alle
    /// Ansichten neu (neuer Stand des Ordners). `danach` läuft nur, wenn er gespeichert wurde.
    pub fn befehl(
        self,
        befehl: protokoll::Befehl,
        erfolg: String,
        danach: impl FnOnce() + 'static,
    ) {
        let Some(o) = self.offen() else {
            return;
        };
        let ziel = crate::aendern::Ziel {
            datei: o.datei,
            ebene: protokoll::Ebenenwahl::Oberste,
        };
        crate::aendern::fuehre_dann(self.fenster, ziel, befehl, erfolg, danach);
    }

    /// Wie [`Fragelage::befehl`]; `danach` bekommt, was der Dienst als gewählt meldet
    /// (`punkt:Name` beim Anlegen eines Punkts).
    pub fn befehl_mit_wahl(
        self,
        befehl: protokoll::Befehl,
        erfolg: String,
        danach: impl FnOnce(Option<String>) + 'static,
    ) {
        let Some(o) = self.offen() else {
            return;
        };
        let ziel = crate::aendern::Ziel {
            datei: o.datei,
            ebene: protokoll::Ebenenwahl::Oberste,
        };
        crate::aendern::fuehre_dann_mit_wahl(self.fenster, ziel, befehl, erfolg, danach);
    }
}

/// Die Felder der Vorwahl Fragen (ohne Hooks; `fenster.rs` ruft das bedingt).
#[must_use]
pub fn felder() -> Felderinhalt {
    Felderinhalt {
        titel_links: t!("Frage", "Question").to_owned(),
        links: rsx! { spalte::FrageSpalte {} },
        mitte: rsx! {
            bild::FragenMitte { antwort: rsx! { antwort::AntwortMitte {} } }
        },
        titel_rechts: t!("Werkzeuge", "Tools").to_owned(),
        rechts: rsx! { werkzeuge::Werkzeuge {} },
        titel_unten: t!("Verlauf", "Curve").to_owned(),
        unten: rsx! { verlauf::VerlaufUnten {} },
    }
}
