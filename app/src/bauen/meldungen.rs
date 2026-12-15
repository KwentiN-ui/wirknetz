//! Das Meldungsfeld unten in Bauen: alle Meldungen des offenen Modells, auch die der Dateien,
//! die es nutzt, begrenzt mit Gesamtzahl. Zu eigenen Fehlern der offenen Datei stehen die
//! Korrekturen des Kerns als Knöpfe (ein Klick schreibt sie, Strg+Z nimmt sie zurück). Die
//! Hinweise vom Bauen stehen eingeklappt darunter; ein Klick wählt ihr Element im Bild.

use dioxus::prelude::*;
use protokoll::{
    Aenderung, Befehl, DateiPfad, Ebenenwahl, Editorkorrektur, Meldung, MeldungsAnfrage,
    Meldungsart, PruefAnfrage, TextAnfrage,
};

use crate::aendern::{self, Ziel};
use crate::arbeit::{Abfrage, use_abfrage};
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::ebene::Ebenenort;
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;

/// Höchstzahl gezeigter Meldungen je Gruppe.
const HOECHSTENS: usize = protokoll::HOECHSTENS;

/// Was das Feld zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct Meldungsstand {
    /// Die offene Datei.
    pub datei: DateiPfad,
    /// Ihr Text (für Korrekturen: Sie gelten nur, solange er so ist).
    pub text: String,
    /// Fehler und Hinweise, ohne die vom Bauen.
    pub meldungen: Vec<Meldung>,
    /// Die Hinweise vom Bauen, laute zuerst.
    pub bau: Vec<Meldung>,
    /// Korrekturen zu Meldungen der offenen Datei.
    pub korrekturen: Vec<Editorkorrektur>,
    /// Meldungen der Projektdatei `wirknetz.toml`.
    pub projekt: Vec<protokoll::Projektmeldung>,
}

/// Teilt die Meldungen in Fehler/Hinweise und Hinweise vom Bauen (laute zuerst).
#[must_use]
pub fn teile(meldungen: Vec<Meldung>) -> (Vec<Meldung>, Vec<Meldung>) {
    let (mut bau, rest): (Vec<Meldung>, Vec<Meldung>) =
        meldungen.into_iter().partition(|m| m.bau.is_some());
    bau.sort_by_key(|m| m.bau.as_ref().is_some_and(|b| b.art.leise()));
    (rest, bau)
}

/// Die Korrekturen, die zu `m` gehören (gleiche Datei, Zeile und Spalte).
#[must_use]
pub fn korrekturen_zu<'a>(
    m: &Meldung,
    offen: &DateiPfad,
    alle: &'a [Editorkorrektur],
) -> Vec<&'a Editorkorrektur> {
    if &m.datei != offen {
        return Vec::new();
    }
    alle.iter()
        .filter(|k| k.zeile == m.stelle.zeile && k.spalte == m.stelle.spalte)
        .collect()
}

/// Was ein Hinweis vom Bauen wählt: die Ebene und das Element darin.
#[must_use]
pub fn ziel_des_hinweises(b: &protokoll::Bauhinweis) -> (Ebenenort, Option<Gewaehlt>) {
    if let Some(baustein) = b.element.strip_prefix("baustein:") {
        return (
            Ebenenort::Baustein(protokoll::BausteinName::neu(baustein)),
            None,
        );
    }
    let ort = b.baustein.as_deref().map_or(Ebenenort::Oberste, |n| {
        Ebenenort::Baustein(protokoll::BausteinName::neu(n))
    });
    (ort, Gewaehlt::aus_wahl(&b.element))
}

pub(crate) fn hole(
    (ordner, datei, _): (
        Option<OrdnerZeiger>,
        Option<DateiPfad>,
        protokoll::Ordnerstand,
    ),
) -> Option<Meldungsstand> {
    let ordner = ordner?;
    let datei = datei?;
    let bestand = ordner.0.bestand();
    let meldungen = bestand
        .meldungen(&MeldungsAnfrage {
            modell: datei.clone(),
        })
        .ok()?
        .meldungen;
    let text = bestand
        .text(&TextAnfrage {
            datei: datei.clone(),
        })
        .map(|t| t.text)
        .unwrap_or_default();
    let eigene = meldungen
        .iter()
        .any(|m| m.datei == datei && m.bau.is_none());
    let korrekturen = if eigene {
        bestand.editor_korrekturen(&PruefAnfrage {
            datei: datei.clone(),
            text: text.clone(),
        })
    } else {
        Vec::new()
    };
    let (meldungen, bau) = teile(meldungen);
    Some(Meldungsstand {
        datei,
        text,
        meldungen,
        bau,
        korrekturen,
        projekt: bestand.projekt().meldungen.clone(),
    })
}

/// Das Meldungsfeld.
#[component]
pub fn Meldungsfeld() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let stand = use_abfrage(
        move || {
            let p = fenster.projekt.read();
            let offen = p.offen();
            (
                offen.map(|o| OrdnerZeiger(std::sync::Arc::clone(&o.projekt.ordner))),
                offen.and_then(|o| o.datei.clone()),
                (fenster.stand)(),
            )
        },
        hole,
    );
    let s = match &*stand.read() {
        Abfrage::Laeuft => return rsx! { p { class: "leise", {t!("Lade …", "Loading …")} } },
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler", {t!("Die Meldungen ließen sich nicht lesen.", "The messages could not be read.")} } };
        }
        Abfrage::Da(None) => {
            return rsx! { p { class: "leise", {t!("Keine Datei offen.", "No file open.")} } };
        }
        Abfrage::Da(Some(s)) => s.clone(),
    };
    // Hat der Code ungespeicherte Fehler, gelten seine Meldungen (die Datei ist noch die alte).
    let entwurf = fenster.code.entwurfsmeldungen(&s.datei);
    let mut s = s;
    if let Some(m) = entwurf.clone() {
        // Wie im Editor: alle Meldungen des Entwurfs, auch die vom Bauen.
        let (meldungen, bau) = teile(m);
        s.meldungen = meldungen;
        s.bau = bau;
        s.korrekturen = Vec::new();
    }
    if s.meldungen.is_empty() && s.bau.is_empty() && s.projekt.is_empty() {
        return rsx! { p { class: "leise", {t!("Keine Meldungen.", "No messages.")} } };
    }
    let gesamt = s.meldungen.len();
    let mut bibliothek = fenster.bibliothek;
    rsx! {
        if !s.projekt.is_empty() {
            ul { class: "meldungen",
                for (i, m) in s.projekt.iter().enumerate() {
                    li { key: "toml{i}", class: "meldungszeile eigen",
                        button { r#type: "button", class: "springe",
                            title: t!("Die Bibliotheken im Reiter Bibliothek zeigen", "Show the libraries in the Library tab"),
                            onclick: move |_| bibliothek.with_mut(|b| b.reiter = super::bibliothek::Linksreiter::Bibliothek),
                            span { class: "ort", {t!(
                                format!("{}, Zeile {}, Spalte {}", protokoll::PROJEKTDATEI, m.stelle.zeile, m.stelle.spalte),
                                format!("{}, line {}, column {}", protokoll::PROJEKTDATEI, m.stelle.zeile, m.stelle.spalte)
                            )} }
                            span { class: "art", {t!(" · Fehler: ", " · Error: ")} }
                            span { class: "satz", "{m.satz}" }
                        }
                    }
                }
            }
        }
        if entwurf.is_some() {
            p { class: "meldung warnung", {t!("Der Code hat ungespeicherte Fehler; die Meldungen gelten für den Entwurf.", "The code has unsaved errors; the messages are for the draft.")} }
        }
        if gesamt == 0 {
            if s.projekt.is_empty() {
                p { class: "leise", {t!("Keine Fehler.", "No errors.")} }
            }
        } else {
            ul { class: "meldungen",
                for (i, m) in s.meldungen.iter().take(HOECHSTENS).enumerate() {
                    Meldungszeile { key: "{i}", m: m.clone(), offen: s.datei.clone(), text: s.text.clone(),
                        korrekturen: korrekturen_zu(m, &s.datei, &s.korrekturen).into_iter().cloned().collect::<Vec<_>>() }
                }
            }
            if gesamt > HOECHSTENS {
                p { class: "leise", {t!(format!("{HOECHSTENS} von {gesamt} gezeigt"), format!("{HOECHSTENS} of {gesamt} shown"))} }
            }
        }
        if !s.bau.is_empty() {
            Bauhinweise { liste: s.bau.clone() }
        }
    }
}

/// Eine Meldung mit ihren Korrekturen. Ein Klick auf eine Meldung einer anderen Datei öffnet
/// diese.
#[component]
pub(crate) fn Meldungszeile(
    m: Meldung,
    offen: DateiPfad,
    text: String,
    korrekturen: Vec<Editorkorrektur>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let (klasse, art) = match m.art {
        Meldungsart::Eigen => ("meldungszeile eigen", t!("Fehler", "Error")),
        Meldungsart::Folge => ("meldungszeile folge", t!("Folgefehler", "Follow-on error")),
        Meldungsart::Hinweis => ("meldungszeile hinweis", t!("Hinweis", "Hint")),
    };
    let fremd = m.datei != offen;
    let ziel = m.datei.clone();
    let zeile = m.stelle.zeile;
    rsx! {
        li { class: klasse,
            button { r#type: "button", class: "springe",
                title: if fremd { t!("Diese Datei öffnen", "Open this file") } else { t!("Im Code zeigen", "Show in code") },
                onclick: move |_| {
                    if fremd {
                        crate::projekt::waehle_datei(fenster, ziel.clone());
                    } else {
                        crate::code::springe(fenster, zeile);
                    }
                },
                span { class: "ort", {t!(
                    format!("{}, Zeile {}, Spalte {}", m.datei, m.stelle.zeile, m.stelle.spalte),
                    format!("{}, line {}, column {}", m.datei, m.stelle.zeile, m.stelle.spalte)
                )} }
                span { class: "art", " · {art}: " }
                span { class: "satz", "{m.satz}" }
            }
            for (i, k) in korrekturen.into_iter().enumerate() {
                button { key: "{i}", r#type: "button", class: "klein korrektur",
                    title: t!("Korrektur in die Datei schreiben (Strg+Z nimmt sie zurück)", "Write the correction into the file (Ctrl+Z takes it back)"),
                    onclick: {
                        let (datei, vorher) = (offen.clone(), text.clone());
                        let titel = k.titel.clone();
                        move |_| {
                            // Die Korrektur gilt nur für den Text, zu dem sie gerechnet ist:
                            // Zurücksetzen prüft, dass er noch so dasteht.
                            aendern::fuehre(
                                fenster,
                                Ziel { datei: datei.clone(), ebene: Ebenenwahl::Oberste },
                                Befehl::Zuruecksetzen(vec![Aenderung {
                                    datei: datei.clone(),
                                    vorher: k.text.clone(),
                                    nachher: vorher.clone(),
                                }]),
                                titel.clone(),
                            );
                        }
                    },
                    "{k.titel}"
                }
            }
        }
    }
}

/// Die Hinweise vom Bauen: eine leise Gruppe, zu Beginn eingeklappt. Klick wählt das Element
/// in seiner Ebene.
#[component]
fn Bauhinweise(liste: Vec<Meldung>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut offen = use_signal(|| false);
    let gesamt = liste.len();
    let zaehle = |art: fn(&protokoll::Bauhinweisart) -> bool| {
        liste
            .iter()
            .filter(|m| m.bau.as_ref().is_some_and(|b| art(&b.art)))
            .count()
    };
    let leise = zaehle(protokoll::Bauhinweisart::leise);
    let ohne_beschreibung = zaehle(|a| matches!(a, protokoll::Bauhinweisart::BeschreibungFehlt));
    let einem_block = leise - ohne_beschreibung;
    let laut = gesamt - leise;
    let titel = bautitel(laut, einem_block, ohne_beschreibung);
    rsx! {
        div { class: if laut == 0 { "bauhinweise nur-leise" } else { "bauhinweise" },
            button { r#type: "button", class: "aufklapper",
                title: t!("Was beim Bauen auffällt, aber kein Fehler ist: Größen, die nichts nennt, Größen an nur einem Block, Größen ohne Beschreibung, Bausteine ohne Teil.", "What stands out while building but is no error: quantities nothing names, quantities at only one block, quantities without a description, components without a part."),
                onclick: move |_| offen.toggle(),
                if offen() { "▾ " } else { "▸ " }
                "{titel}"
            }
            if offen() {
                ul { class: "meldungen",
                    for (i, m) in liste.into_iter().take(HOECHSTENS).enumerate() {
                        li { key: "{i}", class: if m.bau.as_ref().is_some_and(|b| b.art.leise()) { "meldungszeile bauhinweis leise" } else { "meldungszeile bauhinweis" },
                            button { r#type: "button", class: "springe",
                                onclick: {
                                    let (datei, bau) = (m.datei.clone(), m.bau.clone());
                                    move |_| {
                                        let Some(b) = &bau else { return };
                                        let jetzt = fenster.projekt.peek().offen().and_then(|o| o.datei.clone());
                                        if jetzt.as_ref() != Some(&datei) {
                                            crate::projekt::waehle_datei(fenster, datei.clone());
                                        }
                                        let (ort, element) = ziel_des_hinweises(b);
                                        crate::ebene::gehe_zu(fenster, ort);
                                        if let Some(g) = element {
                                            let mut auswahl = fenster.auswahl;
                                            auswahl.set(Auswahl::nur(g));
                                        }
                                    }
                                },
                                span { class: "ort", {t!(format!("{}, Zeile {}", m.datei, m.stelle.zeile), format!("{}, line {}", m.datei, m.stelle.zeile))} }
                                span { class: "art", " · " }
                                span { class: "satz", "{m.satz}" }
                            }
                        }
                    }
                }
                if gesamt > HOECHSTENS {
                    p { class: "leise", {t!(format!("{HOECHSTENS} von {gesamt} gezeigt"), format!("{HOECHSTENS} of {gesamt} shown"))} }
                }
            }
        }
    }
}

/// Der Titel der eingeklappten Gruppe: laute Hinweise, dann die leisen nach Art.
#[must_use]
fn bautitel(laut: usize, einem_block: usize, ohne_beschreibung: usize) -> String {
    let mut teile = Vec::new();
    if laut > 0 {
        teile.push(if laut == 1 {
            t!("1 Hinweis vom Bauen", "1 building hint").to_owned()
        } else {
            t!(
                format!("{laut} Hinweise vom Bauen"),
                format!("{laut} building hints")
            )
        });
    }
    if einem_block > 0 {
        teile.push(t!(
            format!("{einem_block} nur an einem Block, oft gewollt"),
            format!("{einem_block} only at one block, often intended")
        ));
    }
    if ohne_beschreibung > 0 {
        teile.push(t!(
            format!("{ohne_beschreibung} ohne Beschreibung"),
            format!("{ohne_beschreibung} without description")
        ));
    }
    let titel = teile.join(" · ");
    if laut == 0 {
        t!(
            format!("Hinweise vom Bauen: {titel}"),
            format!("Building hints: {titel}")
        )
    } else {
        titel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{Bauhinweis, Bauhinweisart, Textstelle};

    fn meldung(zeile: usize, bau: Option<Bauhinweisart>) -> Meldung {
        Meldung {
            datei: DateiPfad::neu("a.wn").unwrap(),
            stelle: Textstelle {
                zeile,
                spalte: 3,
                laenge: 1,
            },
            art: Meldungsart::Eigen,
            satz: String::new(),
            bau: bau.map(|art| Bauhinweis {
                element: "groesse:x".into(),
                baustein: Some("Rohr".into()),
                art,
            }),
        }
    }

    #[test]
    fn bauhinweise_getrennt_und_korrekturen_je_stelle() {
        let (fehler, bau) = teile(vec![
            meldung(1, None),
            meldung(2, Some(Bauhinweisart::GroesseOhneVerwendung)),
        ]);
        assert_eq!((fehler.len(), bau.len()), (1, 1));
        let k = |zeile| Editorkorrektur {
            zeile,
            spalte: 3,
            laenge: 1,
            titel: String::new(),
            text: String::new(),
        };
        let alle = [k(1), k(2)];
        let offen = DateiPfad::neu("a.wn").unwrap();
        assert_eq!(korrekturen_zu(&fehler[0], &offen, &alle).len(), 1);
        let anders = DateiPfad::neu("b.wn").unwrap();
        assert!(korrekturen_zu(&fehler[0], &anders, &alle).is_empty());
        let (ort, g) = ziel_des_hinweises(bau[0].bau.as_ref().unwrap());
        assert_eq!(
            ort,
            Ebenenort::Baustein(protokoll::BausteinName::neu("Rohr"))
        );
        assert_eq!(g, Gewaehlt::aus_wahl("groesse:x"));
    }
}
