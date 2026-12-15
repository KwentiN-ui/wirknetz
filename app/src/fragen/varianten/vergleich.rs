//! Das Werkzeug „Varianten“ rechts: die angehefteten Zeilen nebeneinander (Unterschiede
//! hervorgehoben, je Spalte Arbeitspunkt, als Punkt speichern, lösen) und je Achse ein
//! Säulenbild „das Beste je Wert“ aus [`Variantenantwort::beste_je_wert`].

use dioxus::prelude::*;
use protokoll::{Achsenwert, Befehl, Nachweiswert, Rolle, Variantenantwort, Variantenzeile};

use super::tabelle::{self, Spalte};
use super::{Fragelage, setze_variante};
use crate::format;

/// Text einer Zelle für den Vergleich.
fn zelltext(a: &Variantenantwort, zeile: &Variantenzeile, spalte: Spalte) -> String {
    let erg = zeile.ergebnis.as_ref().ok();
    let groesse = |name: Option<&protokoll::GroesseName>, wert: Option<f64>| match (name, wert) {
        (Some(name), Some(wert)) if wert.is_finite() => {
            super::super::lesen::wert_text(wert, a.verzeichnis.groesse(name))
        }
        _ => "–".to_owned(),
    };
    match spalte {
        Spalte::Achse(i) => zeile
            .wahl
            .get(i)
            .map(tabelle::achsentext)
            .unwrap_or_default(),
        Spalte::Frei(i) => groesse(a.frei.get(i), erg.and_then(|e| e.frei.get(i).copied())),
        Spalte::Gesucht(i) => groesse(a.gesucht.get(i), erg.and_then(|e| e.werte.get(i).copied())),
        Spalte::Ziel => erg
            .and_then(|e| e.ziel)
            .map_or_else(|| "–".to_owned(), format::kurz),
        Spalte::Nachweis(i) => match erg.and_then(|e| e.nachweise.get(i)).map(|n| n.wert) {
            Some(Nachweiswert::Auslastung(wert)) => format::prozent(wert),
            Some(Nachweiswert::Abstand(wert)) => format::kurz(wert),
            Some(Nachweiswert::NichtBewertbar) | None => "–".to_owned(),
        },
    }
}

/// Name eines neuen Punkts aus den Achsenwerten: `Variante_S355_3`.
fn punktname(z: &Variantenzeile) -> String {
    let teile: Vec<String> = z
        .wahl
        .iter()
        .map(|w| {
            tabelle::achsentext(w)
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '_' })
                .collect()
        })
        .collect();
    format!("Variante_{}", teile.join("_"))
}

/// Das Werkzeug „Varianten“.
#[component]
pub fn Variantenwerkzeug() -> Element {
    let lage = Fragelage::hole();
    let v = lage.zustand().varianten;
    let Some(s) = lage.stand() else {
        return rsx! {};
    };
    let Some(a) = v.gezeigt(&s) else {
        return rsx! { p { class: "leise", {t!("Erscheint mit der Variantentabelle.", "Appears with the variant table.")} } };
    };
    let ziel = s
        .vorgabe
        .ziel
        .as_ref()
        .filter(|_| s.frage.achsen.iter().any(|x| x.suche))
        .map(|(g, _)| g.to_string());
    rsx! {
        Vergleich { antwort: a.clone(), ziel: ziel.clone() }
        Saeulen { antwort: a, mit_ziel: ziel.is_some() }
    }
}

/// Die angehefteten Zeilen nebeneinander.
#[component]
fn Vergleich(antwort: Variantenantwort, ziel: Option<String>) -> Element {
    let lage = Fragelage::hole();
    let v = lage.zustand().varianten;
    let mut gewaehlt = v.gewaehlt;
    let a = &antwort;
    let datei = lage.offen().map(|o| o.datei);
    let zeilen: Vec<Variantenzeile> = v
        .angeheftete(datei.as_ref())
        .iter()
        .filter_map(|w| a.varianten.iter().find(|z| z.wahl == *w).cloned())
        .collect();
    if zeilen.is_empty() {
        return rsx! {
            section { class: "vergleich",
                h3 { {t!("Vergleich", "Comparison")} }
                p { class: "leise",
                    {t!("Zeilen der Variantentabelle mit ○ anheften: Sie bleiben oben stehen und erscheinen hier nebeneinander.", "Pin rows of the variant table with ○: they stay on top and appear here side by side.")}
                }
            }
        };
    }
    let spalten = tabelle::spalten(a, ziel.as_deref());
    let stand = lage.stand();
    let verzeichnis = lage.gute().map(|g| g.verzeichnis);
    let namen: Vec<String> = zeilen
        .iter()
        .map(|z| {
            z.wahl
                .iter()
                .map(tabelle::achsentext)
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .collect();
    rsx! {
        section { class: "vergleich",
            h3 { {t!("Vergleich", "Comparison")} }
            p { class: "leise klein", {t!("Was sich zwischen den angehefteten unterscheidet, ist hervorgehoben.", "What differs between the pinned rows is highlighted.")} }
            div { class: "einfluss-rahmen",
                table { class: "vergleich-tabelle",
                    tbody {
                        tr { class: "vergleich-namen",
                            th {}
                            for (i, name) in namen.iter().enumerate() {
                                td { key: "{i}", class: "vergleich-name", "{name}" }
                            }
                        }
                        for s in spalten.iter().copied() {
                            {
                                let texte: Vec<String> = zeilen.iter().map(|z| zelltext(a, z, s)).collect();
                                let anders = texte.iter().any(|t| Some(t) != texte.first());
                                rsx! {
                                    tr { key: "{s.schluessel(a)}", class: if anders { "anders" },
                                        th {
                                            {
                                                let (b, z) = super::kopftext(a, s, ziel.as_deref(), verzeichnis.as_ref());
                                                rsx! {
                                                    if !b.is_empty() { span { class: "leise", "{b} " } }
                                                    "{z}"
                                                }
                                            }
                                        }
                                        for (i, t) in texte.iter().enumerate() {
                                            td { key: "{i}", class: "zahl", "{t}" }
                                        }
                                    }
                                }
                            }
                        }
                        tr { class: "knoepfe",
                            th {}
                            for z in zeilen.iter().cloned() {
                                td { key: "{z.nummer}",
                                    button {
                                        r#type: "button",
                                        class: "klein",
                                        title: t!("diese Variante als Arbeitspunkt", "this variant as working point"),
                                        onclick: {
                                            let w = z.wahl.clone();
                                            move |_| {
                                                if let Some(d) = lage.offen().map(|o| o.datei) {
                                                    gewaehlt.set(Some((d, w.clone())));
                                                }
                                            }
                                        },
                                        {t!("zeigen", "show")}
                                    }
                                    if z.ergebnis.is_ok() && let Some(st) = stand.clone() {
                                        button {
                                            r#type: "button",
                                            class: "klein",
                                            title: t!("Werte und Wahlen dieser Variante als Punkt in die Datei schreiben", "Write the values and picks of this variant as a point into the file"),
                                            onclick: {
                                                let (a, z) = (antwort.clone(), z.clone());
                                                move |_| speichere(&lage, &st, &a, &z)
                                            },
                                            {t!("+ Punkt", "+ point")}
                                        }
                                    }
                                    button {
                                        r#type: "button",
                                        class: "klein",
                                        title: t!("lösen", "unpin"),
                                        onclick: {
                                            let w = z.wahl.clone();
                                            move |_| {
                                                if let Some(d) = lage.offen().map(|o| o.datei) {
                                                    v.hefte(d, w.clone());
                                                }
                                            }
                                        },
                                        "✕"

                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Schreibt eine Variante als Punkt: die bekannten Werte der Frage mit den Werten der
/// Variante und ihre Wahlen.
fn speichere(lage: &Fragelage, s: &super::Fragestand, a: &Variantenantwort, z: &Variantenzeile) {
    let mut st = s.clone();
    setze_variante(&mut st, a, z);
    let werte: Vec<(String, String)> = st
        .frage
        .groessen
        .iter()
        .filter_map(|e| match &e.rolle {
            Rolle::Bekannt(w) if !w.trim().is_empty() => Some((e.groesse.to_string(), rund(w))),
            Rolle::Bekannt(_) | Rolle::Gesucht | Rolle::Frei => None,
        })
        .collect();
    let wahlen: Vec<(String, String)> = st
        .frage
        .wahlen
        .iter()
        .map(|w| (w.auswahl.to_string(), w.zeile.to_string()))
        .collect();
    let name = punktname(z);
    lage.befehl(
        Befehl::PunktAnlegen {
            name: name.clone(),
            werte,
            wahlen,
            ersetzen: false,
        },
        t!(
            format!("Punkt {name} gespeichert."),
            format!("Point {name} saved.")
        ),
        || {},
    );
}

/// Eine Zahl für den Modelltext auf zwölf Stellen: `0.8000000000000018` wird `0.8`. Kein
/// reiner Zahlentext bleibt, wie er ist.
fn rund(w: &str) -> String {
    match w.trim().parse::<f64>() {
        Ok(x) if x.is_finite() => format!("{x:.11e}")
            .parse::<f64>()
            .map_or_else(|_| w.to_owned(), |r| format!("{r}")),
        _ => w.to_owned(),
    }
}

/// Eine Säule: Wert der Achse, Platz der besten Zeile mit diesem Wert, Länge in Prozent,
/// Text und Erklärung.
struct Saeule {
    wert: String,
    zeile: Option<usize>,
    breite: f64,
    text: String,
    titel: String,
}

/// Die Säulen einer Achse: mit Ziel das beste Ziel je Wert (bezogen auf das größte), ohne
/// Ziel der Anteil zulässiger Kombinationen je Wert.
fn saeulen(a: &Variantenantwort, achse: usize, mit_ziel: bool) -> Vec<Saeule> {
    let Some(x) = a.achsen.get(achse) else {
        return Vec::new();
    };
    let beste = a.beste_je_wert.get(achse);
    let ziel_von = |p: Option<usize>| {
        p.and_then(|p| a.varianten.get(p))
            .and_then(|z| z.ergebnis.as_ref().ok())
            .and_then(|e| e.ziel)
    };
    let groesstes = (0..x.werte.len())
        .filter_map(|j| ziel_von(beste.and_then(|b| b.get(j).copied().flatten())))
        .map(f64::abs)
        .fold(0.0_f64, f64::max);
    x.werte
        .iter()
        .enumerate()
        .map(|(j, w)| {
            let wert = tabelle::achsentext(w);
            let platz = beste.and_then(|b| b.get(j).copied().flatten());
            let mit_wert: Vec<&Variantenzeile> = a
                .varianten
                .iter()
                .filter(|z| z.wahl.get(achse) == Some(w))
                .collect();
            let zulaessig = mit_wert
                .iter()
                .filter(|z| tabelle::klasse(z) == tabelle::Klasse::Zulaessig)
                .count();
            let leer_titel = if mit_wert.is_empty() {
                t!("nicht gerechnet (abgebrochen)", "not computed (cancelled)").to_owned()
            } else {
                let ohne = mit_wert.iter().filter(|z| z.ergebnis.is_err()).count();
                t!(
                    format!(
                        "keine zulässige Kombination mit {wert}: {} unzulässig, {ohne} ohne Lösung",
                        mit_wert.len() - ohne
                    ),
                    format!(
                        "no feasible combination with {wert}: {} infeasible, {ohne} without solution",
                        mit_wert.len() - ohne
                    )
                )
            };
            if mit_ziel {
                match ziel_von(platz) {
                    Some(z) => Saeule {
                        breite: if groesstes > 0.0 { z.abs() / groesstes * 100.0 } else { 0.0 },
                        text: format::kurz(z),
                        titel: t!(
                            format!("beste zulässige Kombination mit {wert}; Klick: als Arbeitspunkt"),
                            format!("best feasible combination with {wert}; click: as working point")
                        ),
                        wert,
                        zeile: platz,
                    },
                    None => Saeule { wert, zeile: None, breite: 0.0, text: "–".to_owned(), titel: leer_titel },
                }
            } else {
                let n = mit_wert.len();
                let anteil = if n > 0 { format::anzahl_f64(zulaessig) / format::anzahl_f64(n) } else { 0.0 };
                let erste = a.varianten.iter().position(|z| {
                    z.wahl.get(achse) == Some(w) && tabelle::klasse(z) == tabelle::Klasse::Zulaessig
                });
                Saeule {
                    breite: anteil * 100.0,
                    text: format!("{zulaessig}/{n}"),
                    titel: if zulaessig > 0 {
                        t!(
                            format!("{zulaessig} von {n} Kombinationen mit {wert} zulässig; Klick: die erste davon als Arbeitspunkt"),
                            format!("{zulaessig} of {n} combinations with {wert} feasible; click: the first as working point")
                        )
                    } else {
                        leer_titel
                    },
                    wert,
                    zeile: erste,
                }
            }
        })
        .collect()
}

/// Je Achse ein Säulenbild.
#[component]
fn Saeulen(antwort: Variantenantwort, mit_ziel: bool) -> Element {
    let lage = Fragelage::hole();
    let mut gewaehlt = lage.zustand().varianten.gewaehlt;
    let a = &antwort;
    let datei = lage.offen().map(|o| o.datei);
    let arbeit: Option<Vec<Achsenwert>> = (gewaehlt)()
        .filter(|(d, _)| Some(d) == datei.as_ref())
        .map(|(_, w)| w)
        .or_else(|| super::arbeitszeile(a, None).map(|z| z.wahl.clone()));
    rsx! {
        section { class: "saeulen",
            h3 {
                if mit_ziel { {t!("Das Beste je Wert", "The best per value")} } else { {t!("Zulässig je Wert", "Feasible per value")} }
            }
            p { class: "leise klein",
                if mit_ziel {
                    {t!("Je Wert einer Achse das Ziel der besten zulässigen Kombination mit diesem Wert. Leere Säule: kein zulässiger Wert (Maus darüber nennt den Grund).", "For each value of an axis the goal of the best feasible combination with that value. Empty bar: no feasible value (hover for the reason).")}
                } else {
                    {t!("Je Wert einer Achse, wie viele Kombinationen mit ihm zulässig sind.", "For each value of an axis, how many combinations with it are feasible.")}
                }
            }
            for (i, x) in a.achsen.iter().enumerate() {
                div { key: "{x.name}", class: "saeulenbild",
                    div { class: "saeulen-titel", "{x.name}" }
                    for (j, s) in saeulen(a, i, mit_ziel).into_iter().enumerate() {
                        {
                            let zeile = s.zeile.and_then(|p| a.varianten.get(p)).map(|z| z.wahl.clone());
                            let aktiv = zeile.is_some() && zeile == arbeit;
                            let leer = zeile.is_none();
                            let klasse = match (leer, aktiv) {
                                (true, _) => "saeule leer",
                                (false, true) => "saeule aktiv",
                                (false, false) => "saeule",
                            };
                            rsx! {
                                button {
                                    key: "{j}",
                                    r#type: "button",
                                    class: klasse,
                                    title: "{s.titel}",
                                    aria_disabled: "{leer}",
                                    onclick: move |_| {
                                        if let (Some(w), Some(d)) = (zeile.clone(), lage.offen().map(|o| o.datei)) {
                                            gewaehlt.set(Some((d, w)));
                                        }
                                    },
                                    span { class: "saeule-wert", "{s.wert}" }
                                    span { class: "saeule-bahn",
                                        span { class: "saeule-balken", style: "width: {s.breite:.0}%" }
                                    }
                                    span { class: "saeule-text", "{s.text}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn punktwerte_ohne_rauschen() {
        assert_eq!(super::rund("0.8000000000000018"), "0.8");
        assert_eq!(super::rund("0.005757585914120929"), "0.00575758591412");
        assert_eq!(super::rund("12"), "12");
        assert_eq!(super::rund("20e3[N]"), "20e3[N]");
    }
}
