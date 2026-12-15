//! Die Eigenschaften folgen der Schreibmarke im Code: Steht sie in den Zeilen eines
//! Elements, wird es gewählt, und die rechte Spalte zeigt seine Karte. Nur bei
//! gespeichertem, fehlerfreiem Text (sonst passen die Zeilen des Bilds nicht), erst nach
//! einer kurzen Pause der Schreibmarke, und ohne den Fokus des Editors anzurühren.

use std::time::Duration;

use dioxus::prelude::*;

use crate::arbeit::{Abfrage, Folge, im_hintergrund, use_abfrage};
use crate::auswahl::Auswahl;
use crate::ebene::{Bildantwort, Schluessel, hole, kurzstatus_punkt};
use crate::fenster::Fensterzustand;

/// Pause der Schreibmarke, bevor die Eigenschaften nachziehen.
const PAUSE: Duration = Duration::from_millis(150);

/// Zeichnet nichts; hält das Bild der offenen Ebene für die Eigenschaften aktuell und wählt
/// das Element an der Schreibmarke. Lebt nur, solange die Codeansicht gezeigt ist.
#[component]
pub fn Eigenschaftenfolge(bearbeiten: bool) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let antwort = use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let offen = projekt.offen()?;
            let ebene = fenster.ebene.read();
            Some((
                crate::projekt::OrdnerZeiger(std::sync::Arc::clone(&offen.projekt.ordner)),
                offen.datei.clone()?,
                (fenster.stand)(),
                ebene.ort.clone(),
                kurzstatus_punkt(bearbeiten, &ebene.ort, ebene.punkt.as_ref()),
                ebene.eingeklappt.iter().cloned().collect(),
            ))
        },
        |k: Option<Schluessel>| k.map(|k| (k.2, hole(k))),
    );
    // Die Schreibmarke, nach einer Pause.
    let folge = use_hook(Folge::default);
    let mut ruhig = use_signal(|| None::<usize>);
    use_effect(move || {
        let Some(zeile) = (fenster.code.marke)() else {
            return;
        };
        let nr = folge.neu();
        let folge = folge.clone();
        spawn(async move {
            im_hintergrund(|| std::thread::sleep(PAUSE)).await;
            if folge.ist_neueste(nr) {
                ruhig.set(Some(zeile));
            }
        });
    });
    // Wählen, sobald Bild und Schreibmarke zusammenpassen.
    use_effect(move || {
        let zeile = ruhig();
        let antwort = antwort.read();
        let Abfrage::Da(Some((stand, Bildantwort::Lage(lage)))) = &*antwort else {
            return;
        };
        let sitzung = fenster.code.sitzung.read();
        let offen = fenster.projekt.read().offen().and_then(|o| o.datei.clone());
        let passt = *stand == (fenster.stand)()
            && offen.as_ref() == Some(&lage.0.offen)
            && lage.0.im_offenen_text()
            && sitzung.as_ref().is_some_and(|s| {
                Some(&s.datei) == offen.as_ref() && s.zustand.gut() && !s.ungespeichert()
            });
        if !passt {
            return;
        }
        let mut ebene = fenster.ebene;
        if ebene.peek().gezeigt.as_ref() != Some(lage) {
            ebene.with_mut(|e| e.gezeigt = Some(lage.clone()));
        }
        let Some(g) = zeile.and_then(|z| lage.0.an_zeile(z)) else {
            return;
        };
        let mut auswahl = fenster.auswahl;
        if !auswahl.peek().enthaelt(&g) {
            auswahl.set(Auswahl::nur(g));
        }
    });
    rsx! {}
}
