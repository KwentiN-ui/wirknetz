//! Die Zielzeile oben in der Fragenspalte: „Ziel [Größe] [kleinstes ▾]“. Das Ziel gehört zur
//! Suche nach dem Besten (`goal`); leer heißt kein Ziel. Die Größe tippt oder wählt man aus den
//! gesuchten Größen der Frage (Suchfeld mit Vorschlägen, auch bei vielen Größen), Rechtsklick
//! auf eine gesuchte Größe in der Liste bietet „als Ziel“.

use dioxus::prelude::*;
use protokoll::{BestesFehler, GroesseName, Rolle, Zielrichtung};

use super::daten::Angaben;
use super::{Fragelage, Fragestand};
use crate::feld::Eingabefeld;

/// Die gesuchten Größen der Frage mit Beschreibung: mögliche Ziele.
#[must_use]
pub fn kandidaten(stand: &Fragestand, angaben: Option<&Angaben>) -> Vec<(GroesseName, String)> {
    stand
        .frage
        .groessen
        .iter()
        .filter(|e| matches!(e.rolle, Rolle::Gesucht))
        .map(|e| {
            let beschreibung = angaben
                .and_then(|a| a.groesse(&e.groesse))
                .map(|i| i.beschreibung.clone())
                .unwrap_or_default();
            (e.groesse.clone(), beschreibung)
        })
        .collect()
}

/// Der Name im Feld als Ziel: der Name einer der `kandidaten`, ohne Rücksicht auf Leerraum;
/// leer heißt „kein Ziel“, sonst `Err`.
///
/// # Errors
/// Der Text nennt keine gesuchte Größe der Frage.
pub fn lies_ziel(
    text: &str,
    kandidaten: &[(GroesseName, String)],
) -> Result<Option<GroesseName>, ()> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    kandidaten
        .iter()
        .find(|(g, _)| g.als_str() == t)
        .map(|(g, _)| Some(g.clone()))
        .ok_or(())
}

/// Die Zielzeile.
#[component]
pub fn Zielzeile(stand: Fragestand, angaben: Option<Angaben>) -> Element {
    let lage = Fragelage::hole();
    let kandidaten = kandidaten(&stand, angaben.as_ref());
    let ziel = stand.vorgabe.ziel.clone();
    let aktuell = ziel
        .as_ref()
        .map(|(g, _)| g.to_string())
        .unwrap_or_default();
    let mut text = use_signal(|| aktuell.clone());
    let mut falsch = use_signal(|| false);
    // Ändert sich das Ziel von außen (Rechtsklick, gespeicherte Frage, Rückgängig), folgt das Feld.
    {
        let aktuell = aktuell.clone();
        use_effect(use_reactive!(|aktuell| {
            if *text.peek() != aktuell {
                text.set(aktuell);
            }
            falsch.set(false);
        }));
    }
    let kern_falsch = super::bestes::fehler(&lage).is_some_and(|f| {
        matches!(
            f,
            BestesFehler::ZielNichtGesucht { .. }
                | BestesFehler::ZielOhneFreie { .. }
                | BestesFehler::KeineFreieGroesse
        )
    });
    let liste_id = "ziel-vorschlaege";
    let richtung = ziel.as_ref().map(|(_, r)| *r);
    let uebernehmen = {
        let kandidaten = kandidaten.clone();
        move || match lies_ziel(&text.peek(), &kandidaten) {
            Ok(g) => {
                falsch.set(false);
                lage.aendere(move |s| s.setze_ziel(g));
            }
            Err(()) => falsch.set(true),
        }
    };
    rsx! {
        div { class: if falsch() || kern_falsch { "zeile ziel fehler" } else { "zeile ziel" },
            title: t!("Das Ziel der Suche nach dem Besten: eine gesuchte Größe, die möglichst klein oder groß werden soll. Leer: kein Ziel (dann gilt die erste Zeile, die alles erfüllt).", "The goal of the search for the best: a sought quantity that should become as small or as large as possible. Empty: no goal (then the first row that meets everything counts)."),
            span { class: "leise", {t!("Ziel", "Goal")} }
            Eingabefeld {
                wert: text,
                class: "breit",
                liste: liste_id,
                platzhalter: if kandidaten.is_empty() {
                    t!("erst eine Größe auf „gesucht“ stellen", "first set a quantity to “sought”")
                } else {
                    t!("gesuchte Größe …", "sought quantity …")
                },
                gesperrt: kandidaten.is_empty() && ziel.is_none(),
                // Ein Klick auf einen Vorschlag setzt genau dessen Namen ins Feld: gleich übernehmen.
                oneingabe: {
                    let mut uebernehmen = uebernehmen.clone();
                    let kandidaten = kandidaten.clone();
                    move |v: String| {
                        if kandidaten.iter().any(|(g, _)| g.als_str() == v) {
                            uebernehmen();
                        }
                    }
                },
                onchange: {
                    let mut uebernehmen = uebernehmen.clone();
                    move |()| uebernehmen()
                },
            }
            datalist { id: liste_id,
                for (g, b) in kandidaten.iter() {
                    option { key: "{g}", value: "{g}", label: "{b}" }
                }
            }
            if let Some(r) = richtung {
                select {
                    title: t!("Soll das Ziel möglichst klein oder möglichst groß werden?", "Should the goal become as small or as large as possible?"),
                    onchange: move |e: Event<FormData>| {
                        let r = Zielrichtung::aus_wort(&e.value()).unwrap_or(Zielrichtung::Kleinstes);
                        lage.aendere(move |s| s.setze_richtung(r));
                    },
                    option { value: "kleinstes", selected: r == Zielrichtung::Kleinstes, {t!("kleinstes", "smallest")} }
                    option { value: "groesstes", selected: r == Zielrichtung::Groesstes, {t!("größtes", "largest")} }
                }
            }
        }
        if falsch() {
            p { class: "fehler-satz klein-text",
                {t!("Das Ziel muss eine gesuchte Größe der Frage sein.", "The goal must be a sought quantity of the question.")}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(n: &str) -> GroesseName {
        GroesseName::neu(n)
    }

    #[test]
    fn ziel_lesen() {
        let k = vec![(g("m"), "Masse".to_owned()), (g("K"), String::new())];
        assert_eq!(lies_ziel("", &k), Ok(None));
        assert_eq!(lies_ziel("  m ", &k), Ok(Some(g("m"))));
        assert_eq!(lies_ziel("x", &k), Err(()));
    }

    #[test]
    fn zielzeile_schreibt_goal() {
        let mut s = Fragestand::leer(protokoll::ModellName::neu("m"));
        s.nimm_auf(g("m"), Rolle::Gesucht);
        let k = kandidaten(&s, None);
        s.setze_ziel(lies_ziel("m", &k).unwrap());
        s.setze_richtung(Zielrichtung::Groesstes);
        assert!(
            s.paare()
                .iter()
                .any(|(k, w)| k == "ziel" && w.starts_with("m:")),
            "{:?}",
            s.paare()
        );
        s.setze_ziel(lies_ziel("", &k).unwrap());
        assert!(s.vorgabe.ziel.is_none());
    }
}
