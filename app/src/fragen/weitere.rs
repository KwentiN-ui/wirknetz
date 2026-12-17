//! Weitere Lösungen: ein ruhiger Hinweis bei der Antwort, wenn der Kern im Hintergrund
//! mindestens eine andere Lösung eines Teils gefunden hat, und die Tabelle dazu.
//!
//! Die Suche ist eine eigene Anfrage nach der Antwort (die Antwort wartet nie darauf). Sie
//! beginnt erst, wenn die Frage kurz ruht, und wird abgebrochen und verworfen, sobald sich
//! Frage oder Ordnerstand ändern. Automatisch läuft nur eine kleine Suche; kommt sie nicht zu
//! Ende, steht stattdessen eine Zeile mit dem Knopf „Jetzt suchen“ (volle Suche mit
//! Fortschritt und Abbrechen).

use std::time::Duration;

use dioxus::prelude::*;
use protokoll::{
    Frage, FrageFehler, GroesseName, Groessenwert, Nebenloesung, Ordnerstand, TeilNebenloesungen,
    Verzeichnis, Vollstaendigkeit, WeitereLoesungenAnfrage, WeitereLoesungenAntwort,
};

use super::{Fragelage, lesen};
use crate::arbeit::{Folge, Fortschritt, im_hintergrund};
use crate::projekt::OrdnerZeiger;

/// Pause der Frage, bevor gesucht wird (beim Ziehen eines Schiebers nicht für jeden
/// Zwischenwert).
const RUHE: Duration = Duration::from_millis(300);

/// Lösungsläufe je Teil der automatischen Suche (der Kern zählt je Teil): Das Raster eines
/// Teils mit wenigen Unbekannten kommt damit aus; Teile mit vielen Unbekannten brauchen mehr
/// und warten auf den Knopf.
const AUTO_LAEUFE: u32 = 128;

/// Schlüssel der Suche: Ordner, Frage und Stand des Ordners.
type Schluessel = (OrdnerZeiger, Frage, Ordnerstand);

/// Was die Suche gerade tut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suchstand {
    /// Nichts: Die Frage sucht nichts oder die Suche ist fertig.
    Ruht,
    /// Die Frage ändert sich noch; die Suche wartet auf Ruhe.
    Wartet,
    /// Die Suche läuft; `voll` ist die große, mit Fortschritt.
    Sucht {
        /// Die große Suche.
        voll: bool,
    },
}

/// Woher das letzte Ergebnis stammt: Ordner, Datei und gespeicherte Frage. Wechselt eines,
/// gilt es nicht mehr und wird sofort geleert.
type Herkunft = (OrdnerZeiger, protokoll::DateiPfad, Option<String>);

/// Zustand der Suche im Fenster (Signale gehören dem Fenster, damit die Antwort einen
/// Neuaufbau der Ansicht überlebt).
#[derive(Clone, Copy)]
pub struct Weiterezustand {
    /// Was die Suche gerade tut.
    pub stand: Signal<Suchstand>,
    /// Das Ergebnis der letzten fertigen Suche; es bleibt (blass) stehen, bis das der
    /// nächsten da ist, damit der Hinweis beim Ziehen eines Schiebers nicht flackert.
    pub letzte: Signal<Option<Box<WeitereLoesungenAntwort>>>,
    /// Ob es auf die große Suche zurückgeht.
    voll_gesucht: Signal<bool>,
    /// Woher `letzte` stammt.
    herkunft: Signal<Option<Herkunft>>,
    /// Ob die Tabelle aufgeklappt ist (bleibt über neue Ergebnisse hinweg).
    pub offen: Signal<bool>,
    /// Für welchen Schlüssel die große Suche verlangt ist.
    voll: Signal<Option<Schluessel>>,
    /// Der Griff der laufenden Suche (Abbruch, Fortschritt).
    fortschritt: Signal<Fortschritt>,
    /// Bisherige Schritte der großen Suche.
    laeufe: Signal<usize>,
}

impl Weiterezustand {
    /// Leer, für ein neues Fenster (kein Hook).
    #[must_use]
    pub fn neu() -> Self {
        Self {
            stand: Signal::new(Suchstand::Ruht),
            letzte: Signal::new(None),
            voll_gesucht: Signal::new(false),
            herkunft: Signal::new(None),
            offen: Signal::new(false),
            voll: Signal::new(None),
            fortschritt: Signal::new(Fortschritt::default()),
            laeufe: Signal::new(0),
        }
    }
}

/// Die Suche selbst, wie der Arbeitsfaden sie ausführt: Der Griff bricht sie ab, und jeder
/// Lauf meldet sich dort (Fortschritt).
///
/// # Errors
/// Wie die Frage selbst: Löst sie nicht, scheitert auch die Suche.
pub fn suche(
    (ordner, frage, _): (OrdnerZeiger, Frage, Ordnerstand),
    laeufe: Option<u32>,
    fortschritt: &Fortschritt,
) -> Result<WeitereLoesungenAntwort, FrageFehler> {
    let anfrage = WeitereLoesungenAnfrage { frage, laeufe };
    let n = std::cell::Cell::new(0);
    ordner.0.bestand().weitere_loesungen(&anfrage, &|| {
        n.set(n.get() + 1);
        !fortschritt.weiter(n.get(), 0)
    })
}

/// Hält die Suche aktuell. Lebt mit der Antwort in der Mitte.
pub fn use_suche(lage: &Fragelage) {
    let lage = *lage;
    let z = lage.zustand().weitere;
    let schluessel = use_memo(move || {
        let o = lage.offen()?;
        let s = lage.stand()?;
        if !s.frage.sucht_etwas() {
            return None;
        }
        let herkunft = (o.ordner.clone(), o.datei, s.gespeichert.clone());
        Some(((o.ordner, s.frage, lage.ordnerstand()), herkunft))
    });
    let folge = use_hook(Folge::default);
    use_effect(move || {
        let k = schluessel();
        let mut stand = z.stand;
        let mut fortschritt = z.fortschritt;
        let mut laeufe = z.laeufe;
        let mut letzte = z.letzte;
        let mut herkunft_alt = z.herkunft;
        // Was noch läuft, ist veraltet: abbrechen, Ergebnis verwerfen.
        fortschritt.peek().brich_ab();
        let marke = folge.neu();
        let Some((k, herkunft)) = k else {
            stand.set(Suchstand::Ruht);
            letzte.set(None);
            herkunft_alt.set(None);
            return;
        };
        // Ein anderes Modell oder eine andere gespeicherte Frage: das alte Ergebnis gilt nicht.
        if herkunft_alt.peek().as_ref() != Some(&herkunft) {
            letzte.set(None);
            herkunft_alt.set(Some(herkunft));
        }
        let voll = *z.voll.read() == Some(k.clone());
        let griff = Fortschritt::default();
        fortschritt.set(griff.clone());
        laeufe.set(0);
        let folge = folge.clone();
        spawn(async move {
            if voll {
                stand.set(Suchstand::Sucht { voll });
            } else {
                stand.set(Suchstand::Wartet);
                tokio::time::sleep(RUHE).await;
                if !folge.ist_neueste(marke) {
                    return;
                }
                stand.set(Suchstand::Sucht { voll });
            }
            if voll {
                let mut empfaenger = griff.empfaenger();
                let folge = folge.clone();
                spawn(async move {
                    while empfaenger.changed().await.is_ok() {
                        if !folge.ist_neueste(marke) {
                            break;
                        }
                        laeufe.set(empfaenger.borrow().0);
                    }
                });
            }
            let grenze = if voll { None } else { Some(AUTO_LAEUFE) };
            let g = griff.clone();
            let antwort = im_hintergrund(move || suche(k, grenze, &g)).await;
            if !folge.ist_neueste(marke) {
                return;
            }
            stand.set(Suchstand::Ruht);
            match antwort {
                Some(Ok(a)) => {
                    z.voll_gesucht.clone().set(voll);
                    letzte.set(Some(Box::new(a)));
                }
                // Löst die Frage nicht (etwa mitten im Ziehen jenseits des Erreichbaren): Das
                // letzte Ergebnis bleibt blass stehen, die Antwort sagt selbst, was los ist.
                Some(Err(_)) | None => {}
            }
        });
    });
}

/// Alle Nebenlösungen über alle Teile.
fn anzahl(a: &WeitereLoesungenAntwort) -> usize {
    a.teile.iter().map(|t| t.nebenloesungen.len()).sum()
}

/// Der Hinweis bei der Antwort: weitere Lösungen (aufklappbar zur Tabelle), „nicht geprüft“
/// mit Knopf, oder die laufende große Suche. Das letzte Ergebnis bleibt blass stehen, solange
/// eine neue Suche wartet oder läuft.
#[component]
pub fn Hinweis() -> Element {
    let lage = Fragelage::hole();
    let z = lage.zustand().weitere;
    let stand = (z.stand)();
    let Some(antwort) = z.letzte.read().clone() else {
        return match stand {
            Suchstand::Sucht { voll: true } => rsx! { Laeuft {} },
            Suchstand::Ruht | Suchstand::Wartet | Suchstand::Sucht { voll: false } => rsx! {},
        };
    };
    let voll_gesucht = (z.voll_gesucht)();
    let blass = stand != Suchstand::Ruht;
    let n = anzahl(&antwort);
    let begrenzt = antwort.begrenzt && !voll_gesucht;
    let mut offen = z.offen;
    rsx! {
        if let Suchstand::Sucht { voll: true } = stand { Laeuft {} }
        if n > 0 {
            details {
                class: if blass { "weitere hinweis blass" } else { "weitere hinweis" },
                open: offen(),
                summary {
                    // Der Zustand liegt im Fenster, nicht im DOM: Er bleibt über neue
                    // Ergebnisse hinweg.
                    onclick: move |e| {
                        e.prevent_default();
                        offen.set(!offen());
                    },
                    {if n == 1 {
                        t!("Es gibt mindestens eine weitere Lösung.", "There is at least one further solution.").to_owned()
                    } else {
                        t!(format!("Es gibt mindestens {n} weitere Lösungen."), format!("There are at least {n} further solutions."))
                    }}
                }
                for (i, teil) in antwort.teile.iter().enumerate() {
                    if !teil.nebenloesungen.is_empty() {
                        Teiltabelle { key: "{i}", teil: teil.clone(), verzeichnis: antwort.verzeichnis.clone() }
                    }
                }
            }
        }
        if !blass && (begrenzt || (antwort.abgebrochen && voll_gesucht)) {
            p { class: "weitere leise",
                {if antwort.abgebrochen {
                    t!("Die Suche nach weiteren Lösungen wurde abgebrochen.", "The search for further solutions was cancelled.").to_owned()
                } else {
                    t!("Weitere Lösungen nicht vollständig geprüft.", "Further solutions not fully checked.").to_owned()
                }}
                button {
                    r#type: "button",
                    class: "klein",
                    onclick: move |_| {
                        let k = {
                            let Some(o) = lage.offen() else { return };
                            let Some(s) = lage.stand() else { return };
                            (o.ordner, s.frage, lage.ordnerstand())
                        };
                        let mut voll = z.voll;
                        voll.set(Some(k));
                    },
                    {if antwort.abgebrochen { t!("Nochmal suchen", "Search again") } else { t!("Jetzt suchen", "Search now") }}
                }
            }
        }
    }
}

/// Die laufende große Suche: Schritte und Abbrechen.
#[component]
fn Laeuft() -> Element {
    let z = Fragelage::hole().zustand().weitere;
    let n = (z.laeufe)();
    rsx! {
        p { class: "weitere leise",
            {t!(format!("Suche weitere Lösungen … {n} Schritte"), format!("Searching further solutions … {n} steps"))}
            button {
                r#type: "button",
                class: "klein",
                onclick: move |_| z.fortschritt.peek().brich_ab(),
                {t!("Abbrechen", "Cancel")}
            }
        }
    }
}

/// Ob zwei Werte sich zeigbar unterscheiden.
fn verschieden(a: f64, b: f64) -> bool {
    (a - b).abs() > 1e-6 * a.abs().max(b.abs()).max(f64::MIN_POSITIVE)
}

/// Wert einer Größe in einer Liste von Werten.
fn finde(werte: &[Groessenwert], g: &GroesseName) -> Option<f64> {
    werte.iter().find(|w| &w.groesse == g).map(|w| w.wert)
}

/// Die Größen, die sich zwischen "jetzt" und einer Nebenlösung unterscheiden: gesuchte
/// zuerst, dann die Unbekannten des Teils.
fn zeilen(teil: &TeilNebenloesungen) -> Vec<(GroesseName, Option<f64>, Vec<Option<f64>>)> {
    let mut aus: Vec<(GroesseName, Option<f64>, Vec<Option<f64>>)> = Vec::new();
    let mut nimm = |jetzt: &[Groessenwert],
                    nebenwerte: &dyn Fn(&Nebenloesung) -> &[Groessenwert]| {
        for w in jetzt {
            let neben: Vec<Option<f64>> = teil
                .nebenloesungen
                .iter()
                .map(|n| finde(nebenwerte(n), &w.groesse))
                .collect();
            if neben
                .iter()
                .any(|x| x.is_none_or(|x| verschieden(x, w.wert)))
                && !aus.iter().any(|(g, ..)| g == &w.groesse)
            {
                aus.push((w.groesse.clone(), Some(w.wert), neben));
            }
        }
    };
    nimm(&teil.jetzt_gesucht, &|n| &n.gesucht);
    nimm(&teil.jetzt, &|n| &n.belegung);
    aus
}

/// Die Tabelle eines Teils: Zeilen sind die Größen, die sich unterscheiden.
#[component]
fn Teiltabelle(teil: TeilNebenloesungen, verzeichnis: Verzeichnis) -> Element {
    let v = &verzeichnis;
    let zeilen = zeilen(&teil);
    let text = |x: Option<f64>, g: &GroesseName| {
        x.map_or_else(|| "–".to_owned(), |x| lesen::wert_text(x, v.groesse(g)))
    };
    rsx! {
        table { class: "weitere-tabelle",
            thead {
                tr {
                    th {}
                    th { {t!("jetzt", "now")} }
                    for (i, n) in teil.nebenloesungen.iter().enumerate() {
                        th { key: "{i}", title: unvollstaendig(&n.vollstaendig),
                            {t!(format!("Lösung {}", i + 2), format!("Solution {}", i + 2))}
                            if n.vollstaendig != Vollstaendigkeit::Vollstaendig { " *" }
                        }
                    }
                }
            }
            tbody {
                for (g , jetzt , neben) in zeilen {
                    tr { key: "{g}",
                        th { {lesen::im_satz(&g, v)} }
                        td { {text(jetzt, &g)} }
                        for (i, x) in neben.into_iter().enumerate() {
                            td { key: "{i}", {text(x, &g)} }
                        }
                    }
                }
                if teil.nebenloesungen.iter().any(|n| !n.faelle.is_empty()) {
                    tr {
                        th { {t!("Fall", "Case")} }
                        td {}
                        for (i, n) in teil.nebenloesungen.iter().enumerate() {
                            td { key: "{i}",
                                {n.faelle.iter().map(|f| format!("{}: {}", f.block, f.fall)).collect::<Vec<_>>().join(", ")}
                            }
                        }
                    }
                }
            }
        }
        if teil.nebenloesungen.iter().any(|n| n.vollstaendig != Vollstaendigkeit::Vollstaendig) {
            p { class: "leise",
                {t!("* nur dieser Teil ist neu gelöst; was danach folgt, ist nicht oder nicht ganz nachgerechnet (Hinweis beim Überfahren).", "* only this part is solved anew; what follows is not or not fully recomputed (hover for details).")}
            }
        }
        if teil.mehr {
            p { class: "leise", {t!("Es gibt noch mehr; gezeigt sind die ersten.", "There are more; the first are shown.")} }
        }
    }
}

/// Warum eine Nebenlösung nicht zu Ende gerechnet ist, als Text für den Titel.
fn unvollstaendig(v: &Vollstaendigkeit) -> String {
    match v {
        Vollstaendigkeit::Vollstaendig => String::new(),
        Vollstaendigkeit::Gescheitert { text } => t!(
            format!("Ein späterer Teil lässt sich von hier aus nicht lösen: {text}"),
            format!("A later part cannot be solved from here: {text}")
        ),
        Vollstaendigkeit::VerlaufDanach => t!(
            "Später folgende Verläufe sind nicht nachgerechnet.",
            "Courses that follow are not recomputed."
        )
        .to_owned(),
        Vollstaendigkeit::Abgebrochen => t!(
            "Die Suche wurde abgebrochen, bevor diese Lösung zu Ende gerechnet war.",
            "The search was cancelled before this solution was completed."
        )
        .to_owned(),
    }
}

/// Zeilen für die Angaben rechts: was die Suche geprüft hat, was nicht.
#[component]
pub fn Angaben() -> Element {
    let lage = Fragelage::hole();
    let Some(antwort) = lage.zustand().weitere.letzte.read().clone() else {
        return rsx! {};
    };
    let v = &antwort.verzeichnis;
    let namen = |l: &[GroesseName]| {
        l.iter()
            .map(|g| lesen::im_satz(g, v))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let n = anzahl(&antwort);
    let laeufe = antwort.laeufe;
    rsx! {
        dl { class: "angaben",
            dt { {t!("Weitere Lösungen", "Further solutions")} }
            dd {
                if n == 0 && !antwort.abgebrochen {
                    {t!(format!("keine weitere gefunden ({laeufe} Läufe)"), format!("none found ({laeufe} runs)"))}
                } else if n == 0 {
                    {t!("Suche abgebrochen, keine gefunden", "search cancelled, none found")}
                } else {
                    {t!(format!("mindestens {n} gefunden ({laeufe} Läufe)"), format!("at least {n} found ({laeufe} runs)"))}
                }
                if antwort.begrenzt { {t!(" · Suche begrenzt", " · search limited")} }
            }
            if !antwort.ohne_bereich.is_empty() {
                dt { {t!("Ohne Bereich", "Without range")} }
                dd {
                    {namen(&antwort.ohne_bereich)}
                    span { class: "leise",
                        {t!(" · nur ±3 Dekaden um die Lösung abgesucht; ein Bereich an der Größe sucht gründlicher", " · searched only ±3 decades around the solution; a range on the quantity searches more thoroughly")}
                    }
                }
            }
            if !antwort.nicht_abgesucht.is_empty() {
                dt { {t!("Nicht abgesucht", "Not searched")} }
                dd {
                    {namen(&antwort.nicht_abgesucht)}
                    span { class: "leise",
                        {t!(" · Teile mit Verläufen werden nicht abgesucht", " · parts with courses are not searched")}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unterschied_ist_relativ() {
        assert!(verschieden(2.0, 8.0));
        assert!(!verschieden(2.0, 2.0 + 1e-9));
        assert!(!verschieden(0.0, 0.0));
    }

    fn w(g: &str, x: f64) -> Groessenwert {
        Groessenwert {
            groesse: GroesseName::neu(g),
            wert: x,
        }
    }

    #[test]
    fn zeilen_lassen_gleiches_weg_und_nennen_gesuchte_zuerst() {
        let teil = TeilNebenloesungen {
            unbekannte: vec![GroesseName::neu("x"), GroesseName::neu("y")],
            jetzt: vec![w("x", 2.0), w("y", 5.0)],
            jetzt_gesucht: vec![w("z", 1.0)],
            nebenloesungen: vec![Nebenloesung {
                belegung: vec![w("x", 8.0), w("y", 5.0)],
                gesucht: vec![w("z", 7.0)],
                faelle: Vec::new(),
                vollstaendig: Vollstaendigkeit::Vollstaendig,
            }],
            mehr: false,
        };
        let z = zeilen(&teil);
        let namen: Vec<_> = z.iter().map(|(g, ..)| g.als_str().to_owned()).collect();
        assert_eq!(namen, ["z", "x"]);
    }
}
