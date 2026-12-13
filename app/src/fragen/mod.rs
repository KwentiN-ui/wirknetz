//! Die Vorwahl Fragen: links die Frage, in der Mitte die Antwort, rechts die Werkzeuge,
//! unten der Verlauf.
//!
//! Die Frage ist ein typisierter Zustand im Fenster ([`Fragen`], je Datei ein
//! [`Fragestand`]); alle Ansichten lesen sie über [`Fragelage`]. Gerechnet wird über
//! `arbeit::use_rechnung` (höchstens eine Rechnung und eine wartende), damit Tippen und
//! Ziehen die Oberfläche nie aufhalten.

mod antwort;
mod daten;
mod lesen;
mod spalte;
mod zustand;

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{Antwort, DateiPfad, FrageFehler};

pub use zustand::{Fragen, Fragestand};

use crate::arbeit::{Abfrage, Rechnung, use_abfrage, use_rechnung};
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;
use crate::werkbank::Werkbank;
use daten::Angaben;

/// Die offene Datei mit ihrem Ordner, falls eine offen ist.
#[derive(Clone, PartialEq)]
pub struct Offen {
    /// Der Ordner des Projekts.
    pub ordner: OrdnerZeiger,
    /// Die Datei.
    pub datei: DateiPfad,
}

/// Was die Ansichten der Vorwahl Fragen teilen.
#[derive(Clone, Copy)]
pub struct Fragelage {
    /// Die offene Datei.
    pub offen: Memo<Option<Offen>>,
    /// Die Frage an die offene Datei.
    pub stand: Memo<Option<Fragestand>>,
    /// Die Antwort auf die Frage (`None`: die Frage sucht nichts).
    pub antwort: Rechnung<Option<Result<Antwort, FrageFehler>>>,
    /// Die letzte gültige Antwort; scheitert eine neue, bleibt sie blass stehen.
    pub gute: Signal<Option<Antwort>>,
    /// Angaben zu den Größen, Nachweisen und Punkten der Frage.
    pub angaben: Signal<Abfrage<Option<Result<Angaben, FrageFehler>>>>,
    /// Rückmeldung des letzten Befehls (Speichern, Punkt anlegen): `Ok` Erfolg, `Err` Grund.
    pub rueckmeldung: Signal<Option<Result<String, String>>>,
    /// Die Fragen des Fensters (gehören dem Fensterzustand).
    fragen: Signal<Fragen>,
    /// Stand des Ordners (gehört dem Fensterzustand).
    ordnerstand: Signal<protokoll::Ordnerstand>,
}

impl Fragelage {
    /// Ändert die Frage an die offene Datei.
    pub fn aendere(self, f: impl FnOnce(&mut Fragestand)) {
        let Some(o) = self.offen.peek().clone() else {
            return;
        };
        let mut fragen = self.fragen;
        f(fragen.write().fuer(&o.datei));
    }

    /// Der Fehler der neuesten Antwort, falls sie scheiterte.
    #[must_use]
    pub fn fehler(self) -> Option<FrageFehler> {
        match &*self.antwort.ergebnis.read() {
            Abfrage::Da(Some(Err(f))) => Some(f.clone()),
            Abfrage::Da(Some(Ok(_)) | None) | Abfrage::Laeuft | Abfrage::Ausgefallen => None,
        }
    }

    /// Führt einen Befehl an der offenen Datei aus und meldet das Ergebnis; danach fragen
    /// alle Ansichten neu (neuer Stand des Ordners).
    pub fn befehl(self, befehl: protokoll::Befehl, erfolg: String, danach: impl FnOnce() + 'static) {
        let Some(o) = self.offen.peek().clone() else {
            return;
        };
        let mut stand = self.ordnerstand;
        let mut rueckmeldung = self.rueckmeldung;
        spawn(async move {
            let ordner = o.ordner.clone();
            let ergebnis =
                crate::arbeit::im_hintergrund(move || daten::befehl(&ordner, o.datei, befehl))
                    .await;
            match ergebnis.map(daten::ergebnis_text) {
                Some(Ok(neu)) => {
                    if let Some(n) = neu {
                        stand.set(n);
                    }
                    danach();
                    rueckmeldung.set(Some(Ok(erfolg)));
                }
                Some(Err(grund)) => rueckmeldung.set(Some(Err(grund))),
                None => rueckmeldung.set(Some(Err(t!(
                    "Der Befehl brach ab.",
                    "The command aborted."
                )
                .to_owned()))),
            }
        });
    }
}

/// Die Arbeitsfläche der Vorwahl Fragen.
#[component]
pub fn FragenWerkbank() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let offen = use_memo(move || {
        let projekt = fenster.projekt.read();
        let o = projekt.offen()?;
        Some(Offen {
            ordner: OrdnerZeiger(Arc::clone(&o.projekt.ordner)),
            datei: o.datei.clone()?,
        })
    });
    let stand = use_memo(move || {
        let o = offen()?;
        Some(fenster.fragen.read().von(&o.datei))
    });
    let antwort = use_rechnung(
        move || {
            let o = offen()?;
            let s = stand()?;
            Some((o.ordner, s.frage, (fenster.stand)()))
        },
        |k| k.and_then(daten::antwort),
    );
    let angaben = use_abfrage(
        move || {
            let o = offen()?;
            let s = stand()?;
            Some((o.ordner, daten::Gestalt::von(&s.frage), (fenster.stand)()))
        },
        |k| k.map(daten::angaben),
    );
    let mut gute = use_signal(|| None);
    use_effect(move || {
        if let Abfrage::Da(Some(Ok(a))) = &*antwort.ergebnis.read() {
            gute.set(Some(a.clone()));
        }
    });
    // Eine andere Datei: die alte Antwort gehört nicht mehr dazu.
    use_effect(move || {
        let _ = offen.read();
        gute.set(None);
    });
    use_context_provider(|| Fragelage {
        offen,
        stand,
        antwort,
        gute,
        angaben,
        rueckmeldung: Signal::new(None),
        fragen: fenster.fragen,
        ordnerstand: fenster.stand,
    });
    rsx! {
        Werkbank {
            felder: fenster.felder,
            titel_links: t!("Frage", "Question").to_owned(),
            links: rsx! { spalte::FrageSpalte {} },
            mitte: rsx! { antwort::AntwortMitte {} },
            titel_rechts: t!("Rechnung", "Computation").to_owned(),
            rechts: rsx! { antwort::Rechnungsangaben {} },
            titel_unten: t!("Verlauf", "Curve").to_owned(),
            unten: rsx! {
                p { class: "leise",
                    {t!("Ein Verlauf über eine bekannte Größe folgt mit dem nächsten Schritt.", "A curve over a known quantity follows in the next step.")}
                }
            },
        }
    }
}
