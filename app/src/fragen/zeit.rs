//! Die Zeile „Zeit“ der Frage (K9 C1): Hat das Modell eine geteilte Laufgröße ohne Spanne
//! (`domain Time [s]` aus `@std/time.wn`), wählt jede Frage oben „stationär“ oder „Verlauf“
//! über `0 … t_end` (schreibt oder entfernt `span`). Stationär mit Speichern sagt ein leiser
//! Hinweis, dass sie eingeschwungen sind. Über die Zeit stehen darunter die Anfangswerte
//! mit dem Knopf „aus stationärer Antwort übernehmen“: Start im Gleichgewicht.

use dioxus::prelude::*;
use protokoll::{Bereichsangabe, Frage, GroesseName, Rolle, Zeitangaben};

use super::zahlfeld::Zahlfeld;
use super::{Fragelage, Fragestand, lesen};
use crate::eingabe::{Umgerechnet, in_einheit};

/// Obere Grenze, wenn jemand „Verlauf“ wählt: eine Zeiteinheit, sofort änderbar.
const ENDE_VORGABE: &str = "1";

/// Eine Grenze als Text für `span`: Eine reine Zahl bekommt die Einheit der Laufgröße
/// (`2` wird `2[s]`), eine Zahl mit Einheit oder eine Formel bleibt, wie sie dasteht.
#[must_use]
pub fn grenze_mit_einheit(text: &str, einheit: &str) -> String {
    let text = text.trim();
    let punkt = protokoll::dezimalpunkt(text);
    let zahl = punkt.parse::<f64>().is_ok();
    if zahl && !einheit.is_empty() && einheit != "1" {
        format!("{punkt}[{einheit}]")
    } else {
        text.to_owned()
    }
}

/// Die Grenze ohne die Einheit der Laufgröße zum Bearbeiten (`2[s]` wird `2`).
#[must_use]
pub fn grenze_ohne_einheit(text: &str, einheit: &str) -> String {
    text.trim()
        .strip_suffix(&format!("[{einheit}]"))
        .map_or_else(|| text.trim().to_owned(), |z| z.trim().to_owned())
}

/// Die Spanne `0 … 1`, wie „Verlauf“ sie anlegt.
#[must_use]
pub fn neue_spanne(zeit: &Zeitangaben) -> Bereichsangabe {
    let e = &zeit.lauf.einheit;
    Bereichsangabe {
        groesse: zeit.lauf.name.clone(),
        von: grenze_mit_einheit("0", e),
        bis: grenze_mit_einheit(ENDE_VORGABE, e),
    }
}

/// Ob `g` in dieser Frage nur mit Zeitspanne zu haben ist: Die Frage ist stationär, und
/// nur Blöcke über der Zeit bestimmen die Größe.
#[must_use]
pub fn nur_mit_spanne(frage: &Frage, zeit: Option<&Zeitangaben>, g: &GroesseName) -> bool {
    frage.spanne.is_none() && zeit.is_some_and(|z| z.nur_mit_spanne.contains(g))
}

/// Die Zeile „Zeit“ mit Hinweis und Anfangswerten.
#[component]
pub fn Zeitzeile(stand: Fragestand, zeit: Zeitangaben) -> Element {
    let lage = Fragelage::hole();
    let mut meldung = use_signal(|| None::<String>);
    let mut rechnet = use_signal(|| false);
    let verlauf = stand.frage.spanne.clone();
    let einheit = zeit.lauf.einheit.clone();
    let lauf = &zeit.lauf;
    let (beschreibung, zeichen) = lesen::benannt(&lauf.name, Some(lauf));
    let beschreibung = if beschreibung.is_empty() {
        t!("Zeit", "Time").to_owned()
    } else {
        beschreibung
    };
    let titel = t!(
        format!(
            "{beschreibung} ({zeichen}): Die Frage gibt die Spanne. Stationär fällt die Zeit weg (Ableitungen sind 0, Speicher eingeschwungen); als Verlauf läuft sie von … bis …."
        ),
        format!(
            "{beschreibung} ({zeichen}): the question gives the span. Steady state drops time (derivatives are 0, storages settled); as a curve it runs from … to …."
        ),
    );
    let feld = |oben: bool, text: String| {
        let einheit = einheit.clone();
        let roh = grenze_ohne_einheit(&text, &einheit);
        let setze = move |t: String| {
            let t = match in_einheit(&t, &einheit) {
                Umgerechnet::Zahl(z) => z,
                Umgerechnet::OhneEinheit | Umgerechnet::Fehler(_) => t,
            };
            let t = grenze_mit_einheit(&t, &einheit);
            lage.aendere(move |s| s.setze_spannengrenze(oben, t));
        };
        rsx! {
            Zahlfeld {
                class: "wertfeld spanne",
                roh: roh.clone(),
                handlich: None,
                titel: if oben {
                    t!("Ende der Spanne: Zahl (in der Einheit daneben) oder Formel über Größen, auch gesuchte", "End of the span: number (in the unit beside) or formula over quantities, also sought ones")
                } else {
                    t!("Beginn der Spanne; die Anfangswerte gelten bei 0", "Start of the span; initial values apply at 0")
                },
                platzhalter: if oben { t!("bis", "to") } else { t!("von", "from") },
                onchange: setze,
            }
        }
    };
    let schoen = crate::format::einheit_schoen(&einheit);
    rsx! {
        div { class: "zeitzeile",
            div { class: "zeile",
                span { class: "zeit-name", title: "{titel}",
                    span { class: "beschreibung", "{beschreibung}" }
                    span { class: "zeichen", "{zeichen}" }
                }
                div { class: "umschalter", role: "group",
                    button {
                        r#type: "button",
                        class: if verlauf.is_none() { "klein aktiv" } else { "klein" },
                        "aria-pressed": verlauf.is_none(),
                        title: t!("Ohne Zeit rechnen: Verläufe sind Zahlen, Ableitungen 0 (Gleichgewicht, Arbeitspunkt)", "Compute without time: curves are numbers, derivatives 0 (equilibrium, operating point)"),
                        onclick: move |_| lage.aendere(|s| s.setze_spanne(None)),
                        {t!("stationär", "steady state")}
                    }
                    button {
                        r#type: "button",
                        class: if verlauf.is_some() { "klein aktiv" } else { "klein" },
                        "aria-pressed": verlauf.is_some(),
                        title: t!("Über die Zeit rechnen: Verläufe von … bis …", "Compute over time: curves from … to …"),
                        onclick: {
                            let neu = neue_spanne(&zeit);
                            move |_| {
                                let neu = neu.clone();
                                lage.aendere(move |s| if s.frage.spanne.is_none() { s.setze_spanne(Some(neu)); });
                            }
                        },
                        {t!("Verlauf", "curve")}
                    }
                }
                if let Some(b) = &verlauf {
                    span { class: "spannenzeile",
                        {feld(false, b.von.clone())}
                        span { "…" }
                        {feld(true, b.bis.clone())}
                        span { class: "einheit", "{schoen}" }
                    }
                }
            }
            if verlauf.is_none() && zeit.speicher {
                p { class: "leise zeit-hinweis",
                    title: t!("Ohne Zeit ruht jeder Speicher: Eine Masse nimmt keine Kraft auf, ein Kondensator keinen Strom, eine Spule keine Spannung.", "Without time every storage rests: a mass takes no force, a capacitor no current, an inductor no voltage."),
                    {t!("Speicher sind eingeschwungen.", "Storages are settled.")}
                }
            }
            if verlauf.is_some() && !zeit.anfangswerte.is_empty() {
                div { class: "anfangswerte",
                    div { class: "zeile",
                        span { class: "anfangswerte-titel", {t!("Anfangswerte", "Initial values")} }
                        button {
                            r#type: "button",
                            class: "klein",
                            disabled: rechnet(),
                            title: t!("Die Frage ohne Zeit lösen und ihre Werte als Anfangswerte eintragen: Start im Gleichgewicht, dann wirkt, was sich ändert.", "Solve the question without time and enter its values as initial values: start in equilibrium, then whatever changes acts."),
                            onclick: {
                                let frage = stand.frage.clone();
                                move |_| {
                                    let Some(o) = lage.offen() else { return; };
                                    let frage = frage.clone();
                                    rechnet.set(true);
                                    spawn(async move {
                                        let ergebnis = crate::arbeit::im_hintergrund(move || {
                                            o.ordner.0.bestand().stationaere_anfangswerte(&frage)
                                        })
                                        .await;
                                        rechnet.set(false);
                                        match ergebnis {
                                            Some(Ok(werte)) if !werte.is_empty() => {
                                                meldung.set(None);
                                                lage.aendere(move |s| {
                                                    for (g, w) in werte {
                                                        s.nimm_auf(g, Rolle::Bekannt(format!("{w}")));
                                                    }
                                                });
                                            }
                                            Some(Ok(_)) => meldung.set(Some(t!("Die stationäre Antwort hat keine Werte dafür.", "The steady-state answer has no values for this.").to_owned())),
                                            Some(Err(f)) => meldung.set(Some(t!(format!("Stationär nicht lösbar: {f}"), format!("Not solvable in steady state: {f}")))),
                                            None => meldung.set(Some(t!("Die Rechnung brach ab.", "The computation aborted.").to_owned())),
                                        }
                                    });
                                }
                            },
                            if rechnet() { {t!("rechnet …", "computing …")} } else { {t!("aus stationärer Antwort übernehmen", "take from steady-state answer")} }
                        }
                    }
                    p { class: "leise tipp",
                        {t!("Danach eine Last ändern, um den Sprung aus dem Gleichgewicht zu sehen.", "Then change a load to see the step out of equilibrium.")}
                    }
                    ul { class: "anfangswerte-liste",
                        for a in zeit.anfangswerte.iter() {
                            li { key: "{a.groesse.name}",
                                {
                                    let (b, z) = lesen::benannt(&a.groesse.name, Some(&a.groesse));
                                    let wert = stand.frage.groessen.iter().find(|e| e.groesse == a.groesse.name).map(|e| match &e.rolle {
                                        Rolle::Bekannt(w) if !w.trim().is_empty() => lesen::handlich(w, &a.groesse.einheit).unwrap_or_else(|| w.clone()),
                                        Rolle::Bekannt(_) => t!("ohne Wert", "no value").to_owned(),
                                        Rolle::Gesucht => t!("gesucht", "sought").to_owned(),
                                        Rolle::Frei => t!("frei", "free").to_owned(),
                                    });
                                    rsx! {
                                        if !b.is_empty() { span { class: "beschreibung", "{b}" } }
                                        span { class: "zeichen", "{z}" }
                                        match wert {
                                            Some(w) => rsx! { span { class: "wert", "{w}" } },
                                            None => rsx! {
                                                button {
                                                    r#type: "button",
                                                    class: "klein",
                                                    title: t!("Als bekannt in die Frage aufnehmen", "Add to the question as known"),
                                                    onclick: {
                                                        let g = a.groesse.name.clone();
                                                        move |_| {
                                                            let g = g.clone();
                                                            lage.aendere(move |s| s.nimm_auf(g, Rolle::Bekannt(String::new())));
                                                        }
                                                    },
                                                    {t!("aufnehmen", "add")}
                                                }
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(m) = meldung() {
                        p { class: "feldmeldung", "{m}" }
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
    fn grenzen_bekommen_die_einheit_der_laufgroesse() {
        assert_eq!(grenze_mit_einheit("2", "s"), "2[s]");
        assert_eq!(grenze_mit_einheit("2,5", "s"), "2.5[s]");
        assert_eq!(grenze_mit_einheit("t_end", "s"), "t_end");
        assert_eq!(grenze_mit_einheit("3[min]", "s"), "3[min]");
        assert_eq!(grenze_ohne_einheit("2[s]", "s"), "2");
        assert_eq!(grenze_ohne_einheit("t_end", "s"), "t_end");
    }
}
