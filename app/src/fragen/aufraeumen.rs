//! Beim Wechsel nach Fragen: Was es im Modell nicht mehr gibt (in Bauen oder in der
//! Codeansicht gelöscht oder umbenannt), fällt aus der Frage und aus den gespeicherten
//! Fragen heraus, mit einer leisen Rückmeldung, was ging.
//!
//! Die offene Frage ist Zustand des Fensters und wird direkt geändert; die gespeicherten
//! Fragen stehen im Text und gehen über den Befehl `FragenAufraeumen` (ein Schritt für
//! Rückgängig).

use dioxus::prelude::*;
use protokoll::{Befehl, Kennung};

use super::Fragelage;
use crate::arbeit::im_hintergrund;
use crate::fenster::Fensterzustand;

/// Räumt einmal beim Einhängen auf (die Vorwahl Fragen hängt ihre Spalte bei jedem Wechsel
/// neu ein). Ein Hook: oben im Bauteil rufen.
pub fn use_beim_wechsel() {
    let fenster = use_context::<Fensterzustand>();
    use_hook(move || raeume(&fenster));
}

/// Der Name in der Rückmeldung.
fn name(k: &Kennung) -> String {
    match k {
        Kennung::Groesse(g) => g.to_string(),
        Kennung::Block(b) => b.to_string(),
        Kennung::Punkt(p) => p.to_string(),
        Kennung::Auswahl(a) => a.to_string(),
        Kennung::Zeile(w) => w.to_string(),
        Kennung::Modell(_) | Kennung::Reihe(_) => k.to_string(),
    }
}

/// Satz für das, was aus der offenen Frage ging; leer, wenn nichts.
fn satz(weg: &[Kennung]) -> String {
    if weg.is_empty() {
        return String::new();
    }
    let namen: Vec<String> = weg.iter().map(name).collect();
    let liste = namen.join(", ");
    t!(
        format!("Nicht mehr im Modell, aus der Frage genommen: {liste}."),
        format!("No longer in the model, taken out of the question: {liste}.")
    )
}

fn raeume(fenster: &Fensterzustand) {
    let fenster = *fenster;
    // Ungespeicherte Fehler im Code: Das Modell ist nicht das, was der Text werden soll.
    if fenster.code.sperrt() {
        return;
    }
    let lage = Fragelage::von(fenster);
    let Some(stand) = lage.stand_jetzt() else {
        return;
    };
    let Some(o) = fenster.projekt.peek().offen().cloned() else {
        return;
    };
    let Some(datei) = o.datei.clone() else {
        return;
    };
    let ordner = std::sync::Arc::clone(&o.projekt.ordner);
    // Die offene Frage gleich hier (nur Namen nachschlagen): Die erste Antwort rechnet so
    // schon ohne das Verschwundene, statt kurz einen Fehler zu zeigen.
    let weg = ordner.bestand().verschwunden(&stand.frage, &stand.vorgabe);
    if !weg.is_empty() {
        lage.aendere(|s| s.ohne(&weg));
    }
    let text = satz(&weg);
    spawn(async move {
        // Die gespeicherten Fragen brauchen das ganze Modell: im Hintergrund.
        let Some(gespeicherte) =
            im_hintergrund(move || !ordner.bestand().aufzuraeumen(&datei).is_empty()).await
        else {
            return;
        };
        if gespeicherte {
            // Die Rückmeldung des Befehls hängt an, was aus den gespeicherten ging.
            let erledigt = if text.is_empty() {
                t!("Nicht mehr im Modell", "No longer in the model").to_owned()
            } else {
                text
            };
            lage.befehl(Befehl::FragenAufraeumen, erledigt, || {});
        } else if !text.is_empty() {
            let mut aendern = fenster.aendern;
            aendern.with_mut(|a| a.melde(text, false));
        }
    });
}
