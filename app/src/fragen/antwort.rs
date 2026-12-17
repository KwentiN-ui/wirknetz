//! Die Antwort in der Mitte, quer gelegt, damit darunter das Bild Platz behält: eine Reihe
//! Karten mit den gesuchten Werten und einer Vorschau der Verläufe (die ganzen Verläufe
//! stehen rechts im Werkzeug), eine Reihe Karten mit den Nachweisen und ihrer Auslastung,
//! dann was an der Frage fehlt oder zu viel ist. Ohne Frage stehen hier die
//! Einstiege (gespeicherte Fragen, Vorschläge). Rechts, was gerechnet wurde.

use dioxus::prelude::*;
use protokoll::{Antwort, Fehlt, FrageFehler, Modellgueltigkeit, Rolle};

use super::bild::werte::Hervor;
use super::lesen::{self, Ergebniswert, Nachweisanzeige};
use super::{Fragelage, Fragestand, daten};
use crate::arbeit::{Abfrage, use_abfrage, use_rechnung_in};

/// Die Antwort in der Mitte.
#[component]
pub fn AntwortMitte() -> Element {
    let lage = Fragelage::hole();
    let fenster = use_context::<crate::fenster::Fensterzustand>();
    let z = lage.zustand();
    use_rechnung_in(
        move || {
            let o = lage.offen()?;
            let s = lage.stand()?;
            Some((o.ordner, s.frage, lage.ordnerstand()))
        },
        |k| k.and_then(daten::antwort),
        z.antwort,
    );
    super::band::use_nachladen(&lage);
    super::bestes::use_suche(&lage);
    super::weitere::use_suche(&lage);
    // Jede gültige Antwort merken: Scheitert die nächste, bleibt sie blass stehen.
    use_effect(move || {
        let mut gute = z.gute;
        if let Abfrage::Da(Some(Ok(a))) = &*z.antwort.ergebnis.read()
            && let Some(o) = lage.offen()
        {
            // Fallblöcke, die gegen die letzte gültige Antwort derselben Datei wechselten.
            let vorher = gute
                .peek()
                .clone()
                .filter(|(d, _)| *d == o.datei)
                .map(|(_, v)| v);
            super::faelle::merke_wechsel(z.faelle, vorher.as_ref(), a);
            // Bekommt die Antwort Verläufe, die sie eben noch nicht hatte, gehen sie rechts
            // im Werkzeug auf (sonst sähe man sie nur als Vorschau).
            let hatte_laeufe = vorher.as_ref().is_some_and(|v| !v.laeufe.is_empty());
            if !a.laeufe.is_empty() && !hatte_laeufe {
                super::werkzeuge::zeige_verlaeufe(z.werkzeug, fenster.felder);
            }
            gute.set(Some((o.datei, a.clone())));
        } else if let Abfrage::Da(None) = &*z.antwort.ergebnis.read() {
            // Die Frage sucht nichts (mehr): die alte Antwort gilt nicht mehr. Nur ein
            // Fehler lässt die letzte gültige blass stehen.
            if gute.peek().is_some() {
                gute.set(None);
            }
        }
    });
    let Some(stand) = lage.stand() else {
        return rsx! { p { class: "leer", {t!("Links eine Datei wählen.", "Choose a file on the left.")} } };
    };
    if !stand.frage.sucht_etwas() {
        return rsx! {
            div { class: "antwort",
                if stand.ist_leer() {
                    Einstieg {}
                } else {
                    p { class: "meldung hinweis",
                        {t!("Die Frage sucht noch nichts: links eine Größe auf „gesucht“ stellen oder einen Nachweis aufnehmen.", "The question seeks nothing yet: set a quantity on the left to “sought” or add a check.")}
                    }
                }
            }
        };
    }
    let ergebnis = z.antwort.ergebnis.read();
    let rechnet = (z.antwort.rechnet)();
    let gute = lage.gute();
    let (fehler, gezeigt): (Option<&FrageFehler>, Option<&Antwort>) = match &*ergebnis {
        Abfrage::Da(Some(Ok(a))) => (None, Some(a)),
        Abfrage::Da(Some(Err(f))) => (Some(f), gute.as_ref()),
        Abfrage::Da(None) | Abfrage::Laeuft => (None, gute.as_ref()),
        Abfrage::Ausgefallen => {
            return rsx! { p { class: "meldung fehler", {t!("Die Rechnung brach ab.", "The computation aborted.")} } };
        }
    };
    // Fehlt der Frage nur der Wert einer Achse (die Variantentabelle hat noch keine Zeile
    // gesetzt, etwa über der Grenze), sagt die Tabelle, was zu tun ist.
    let wartet_auf_achse = fehler.is_some_and(|f| fehlt_nur_achswert(&stand.frage, f));
    let (fehler, gezeigt) = if wartet_auf_achse {
        (None, None)
    } else {
        (fehler, gezeigt)
    };
    let veraltet = fehler.is_some() && gezeigt.is_some();
    rsx! {
        div { class: "antwort",
            div { class: "antwort-zustand",
                if rechnet {
                    span { class: "rechnet", {t!("rechnet …", "computing …")} }
                }
                if veraltet {
                    span { class: "veraltet", {t!("keine Lösung für die Eingabe; gezeigt ist der letzte gültige Stand", "no solution for the input; the last valid state is shown")} }
                }
            }
            if super::bestes::sucht_bestes(&stand) {
                super::bestes::Suchleiste { stand: stand.clone() }
            }
            super::bestes::VorschlagOben {}
            if stand.frage.hat_achsen() {
                super::varianten::Variantentabelle {}
            }
            if let Some(f) = fehler {
                Fehleranzeige { fehler: f.clone(), stand: stand.clone() }
            }
            if let Some(a) = gezeigt {
                div { class: if veraltet { "antwort-inhalt blass" } else { "antwort-inhalt" },
                    Antwortinhalt { antwort: a.clone() }
                }
            } else if fehler.is_none() && !wartet_auf_achse {
                p { class: "leer", {t!("Rechne …", "Computing …")} }
            }
        }
    }
}

/// Ob jeder fehlenden Größe nur ein Achsenwert fehlt: Die Frage hat Achsen, und jede
/// unbestimmte Größe wäre mit den Achsen allein bestimmt.
pub(super) fn fehlt_nur_achswert(frage: &protokoll::Frage, f: &FrageFehler) -> bool {
    let FrageFehler::Struktur { fehlt, .. } = f else {
        return false;
    };
    frage.hat_achsen()
        && !fehlt.is_empty()
        && fehlt.iter().all(|x| {
            x.vorschlaege
                .iter()
                .any(|v| v.iter().all(|g| frage.achse(g.name.als_str()).is_some()))
        })
}

/// Ergebnisse, Nachweise und Hinweise einer Antwort.
#[component]
fn Antwortinhalt(antwort: Antwort) -> Element {
    let lage = Fragelage::hole();
    let bezug = (lage.zustand().bezug)();
    let a = &antwort;
    let aenderung = |g: &protokoll::GroesseName| -> Option<String> {
        let vorher = bezug.as_ref()?.iter().find(|(n, _)| n == g)?.1;
        let jetzt = a.mit_zahl().find(|e| &e.gesucht == g)?.wert;
        super::schieber::aenderung(vorher, jetzt)
    };
    let ergebnisse = lesen::ergebnisse(a);
    let nachweise = lesen::nachweise(a);
    // Überfahren hebt die Größe oder den Nachweis im Bild darunter hervor.
    let mut hervor = lage.zustand().bild.hervor;
    let altstand = match &a.rechenstand.modell {
        Modellgueltigkeit::Fehlerfrei => None,
        Modellgueltigkeit::LetzterGuterStand { meldungen, erste } => Some(t!(
            format!(
                "Der Text hat {meldungen} Fehler (zuerst: {}); gerechnet mit dem letzten fehlerfreien Stand.",
                erste.satz
            ),
            format!(
                "The text has {meldungen} errors (first: {}); computed with the last error-free state.",
                erste.satz
            )
        )),
    };
    // Verlangt die Frage einen Startpunkt und kam der Kern nur über einen weiteren Anlauf oder
    // ohne dessen Startwerte zur Lösung, ist die gezeigte nicht die gewählte.
    let s = &a.start_auskunft;
    let start_verfehlt = a
        .start
        .as_ref()
        .filter(|_| s.ohne_startwerte > 0 || s.nach_anlauf > 0)
        .map(|p| {
            t!(
                format!("Startpunkt {p} wurde nicht erreicht, gezeigt ist eine andere Lösung."),
                format!("Start point {p} was not reached; a different solution is shown.")
            )
        });
    rsx! {
        if let Some(t) = altstand { p { class: "meldung hinweis", "{t}" } }
        if let Some(t) = start_verfehlt { p { class: "meldung hinweis start-verfehlt", "{t}" } }
        super::band::BereichKopf {}
        // Ergebnisse, Vorschau der Verläufe und Nachweise als eine Reihe Karten.
        div { class: "antwort-reihe",
        section { class: "ergebnisse",
            for e in ergebnisse {
                div { key: "{e.name}", class: "ergebnis",
                    onmouseenter: {
                        let n = e.name.clone();
                        move |_| hervor.set(Some(Hervor::Groesse(n.clone())))
                    },
                    onmouseleave: move |_| hervor.set(None),
                    if let Some(d) = aenderung(&e.name) { span { class: "aenderung", "{d}" } }
                    div { class: "ergebnis-name",
                        if !e.beschreibung.is_empty() { span { "{e.beschreibung} " } }
                        span { class: "zeichen", "{e.name}" }
                    }
                    match e.wert {
                        Ergebniswert::Zahl { text, naeherung } => rsx! {
                            div { class: "ergebnis-wert",
                                title: if naeherung { t!("Näherung um den Bezugspunkt: auf dem Weg liegt eine Stärke", "Approximation around the reference point: a strength lies on the path") },
                                if naeherung { "≈ " }
                                "{text}"
                            }
                        },
                        Ergebniswert::Tendenzen(saetze) => rsx! {
                            div { class: "ergebnis-tendenz",
                                span { class: "leise", {t!("keine Zahl (frühe Auslegung): ", "no number (early design): ")} }
                                {saetze.join("; ")}
                            }
                        },
                    }
                    if let Some(n) = &e.nachbarn { div { class: "ergebnis-nachbarn leise", "{n}" } }
                    super::band::KopfBand { name: e.name.clone() }
                    super::band::KopfVonBis { name: e.name.clone() }
                }
            }
            super::lauf::Vorschau { antwort: antwort.clone() }
        }
        if !nachweise.is_empty() {
            section { class: "nachweise",
                for n in nachweise {
                    div { key: "{n.name}", class: "nachweis-block",
                    onmouseenter: {
                        let b = n.name.clone();
                        move |_| hervor.set(Some(Hervor::Block(b.clone())))
                    },
                    onmouseleave: move |_| hervor.set(None),
                    div {
                        class: match (n.verletzt, n.massgebend) {
                            (true, _) => "nachweis verletzt",
                            (false, true) => "nachweis massgebend",
                            (false, false) => "nachweis",
                        },
                        title: "{n.formel}",
                        span { class: "nachweis-name", "{n.name}" }
                        match &n.anzeige {
                            Nachweisanzeige::Auslastung(x) => rsx! {
                                span { class: "bahn",
                                    span { class: "balken", style: "width: {lesen::balkenbreite(*x):.1}%" }
                                    span { class: "grenze" }
                                }
                            },
                            Nachweisanzeige::Abstand(_) | Nachweisanzeige::Offen(_) => rsx! { span { class: "bahn leer" } },
                        }
                        span { class: "nachweis-stand", "{n.text()}" }
                        span { class: "nachweis-marke",
                            if n.verletzt { {t!("verletzt", "fails")} }
                            else if n.massgebend { {t!("maßgebend", "governing")} }
                        }
                        if let Nachweisanzeige::Offen(grund) = &n.anzeige {
                            span { class: "nachweis-grund leise", "{grund}" }
                        }
                    }
                    super::band::NachweisBand { name: n.name.clone() }
                    super::band::NachweisStelle { name: n.name.clone() }
                    }
                }
            }
        }
        }
        super::weitere::Hinweis {}
        super::faelle::Faelle { antwort: antwort.clone() }
        Hinweise { antwort: antwort.clone() }
        ul { class: "hinweise", super::band::OhneWert {} }
    }
}

/// Was an der Frage fehlt oder zu viel ist, mit Knöpfen, die es beheben.
#[component]
fn Hinweise(antwort: Antwort) -> Element {
    let lage = Fragelage::hole();
    let a = &antwort;
    let v = &a.verzeichnis;
    let u = &a.ueberzaehlig;
    let widersprueche: Vec<(String, String)> = u
        .stellen
        .iter()
        .filter_map(|s| lesen::widerspruch(&s.stand).map(|t| (s.block.name().to_string(), t)))
        .collect();
    let passt = u.stellen.len() - widersprueche.len();
    let leer = a.unbestimmt.is_empty()
        && u.is_empty()
        && a.nicht_auswertbar.is_empty()
        && a.nicht_bewertet.is_empty()
        && a.ungenutzte_zusatzbloecke.is_empty()
        && a.einfluss_offen.is_none()
        && a.abtasthinweise.is_empty();
    if leer {
        return rsx! {};
    }
    rsx! {
        section { class: "hinweise",
            h3 { {t!("Zur Frage", "About the question")} }
            if !a.unbestimmt.is_empty() {
                FehltListe { fehlt: a.unbestimmt.clone() }
            }
            for n in a.nicht_auswertbar.iter() {
                div { key: "{n.nachweis}", class: "hinweis",
                    p { {t!(format!("Der Nachweis {} lässt sich so nicht auswerten:", n.nachweis), format!("The check {} cannot be evaluated like this:", n.nachweis))} }
                    FehltListe { fehlt: n.fehlt.clone() }
                }
            }
            for n in a.nicht_bewertet.iter() {
                p { key: "{n.nachweis}", class: "hinweis",
                    {t!(
                        format!("{} ist nicht bewertet: Auf seinem Weg stehen Blöcke ohne Formel ({}).", n.nachweis, n.wegen.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")),
                        format!("{} is not assessed: blocks without a formula lie on its path ({}).", n.nachweis, n.wegen.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))
                    )}
                }
            }
            for (block, text) in widersprueche {
                p { key: "{block}", class: "hinweis widerspruch",
                    {t!(format!("Überbestimmt mit Widerspruch an {block}: {text}."), format!("Overdetermined with a contradiction at {block}: {text}."))}
                }
            }
            if passt > 0 {
                p { class: "hinweis leise",
                    {t!(format!("Überbestimmt an {passt} Stelle(n); die Werte passen zusammen."), format!("Overdetermined at {passt} place(s); the values agree."))}
                }
            }
            if !u.nicht_gebraucht.is_empty() {
                div { class: "hinweis leise",
                    {t!("Bekannt, wirkt aber auf nichts Gesuchtes: ", "Known, but affects nothing sought: ")}
                    for g in u.nicht_gebraucht.iter().cloned() {
                        button {
                            key: "{g}",
                            r#type: "button",
                            class: "klein",
                            title: t!("aus der Frage nehmen", "remove from the question"),
                            onclick: {
                                let g = g.clone();
                                move |_| lage.aendere(|s| s.setze_rolle(&g, super::zustand::Rollenwahl::Frei, None))
                            },
                            {format!("{} ✕", lesen::im_satz(&g, v))}
                        }
                    }
                }
            }
            if !a.ungenutzte_zusatzbloecke.is_empty() {
                p { class: "hinweis leise",
                    {t!("Zusatzblöcke ohne Wirkung auf die Antwort: ", "Extra blocks without effect on the answer: ")}
                    {a.ungenutzte_zusatzbloecke.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")}
                }
            }
            if let Some(t) = &a.einfluss_offen {
                p { class: "hinweis leise", "{t}" }
            }
            for (i, h) in a.abtasthinweise.iter().enumerate() {
                p { key: "{i}", class: "hinweis",
                    "{h.text} "
                    if !h.zeile.is_empty() {
                    button {
                        r#type: "button",
                        class: "klein",
                        onclick: {
                            let h = h.clone();
                            move |_| {
                                let befehl = protokoll::Befehl::Werkzeug {
                                    werkzeug: h.skizze.clone(),
                                    befehl: protokoll::Werkzeugbefehl::ZeilenEinfuegen(vec![h.zeile.clone()]),
                                };
                                lage.befehl(befehl, t!("Bedingung angelegt.", "Constraint added.").to_owned(), || {});
                            }
                        },
                        {t!(format!("`{}` anlegen", h.zeile), format!("Add `{}`", h.zeile))}
                    }
                    }
                }
            }
        }
    }
}

/// Was unbestimmten Größen fehlt, je Vorschlag ein Knopf, der die Größen bekannt aufnimmt.
#[component]
fn FehltListe(fehlt: Vec<Fehlt>) -> Element {
    let lage = Fragelage::hole();
    // Werte der letzten Antwort: Wer eine eben berechnete Größe bekannt gibt, rechnet am
    // selben Punkt weiter.
    let werte: Vec<(protokoll::GroesseName, f64)> = lage
        .gute()
        .map(|a| a.mit_zahl().map(|e| (e.gesucht.clone(), e.wert)).collect())
        .unwrap_or_default();
    rsx! {
        ul { class: "fehlt",
            for f in fehlt {
                li { key: "{f.gesucht}", class: if f.nur_mit_spanne { "leise nur-spanne" } else { "" },
                    {
                        let wer = if f.beschreibung.is_empty() { f.gesucht.to_string() } else { format!("{} ({})", f.beschreibung, f.gesucht) };
                        if f.nur_mit_spanne {
                            t!(format!("{wer} gibt es nur mit Zeitspanne: links bei Zeit „Verlauf“ wählen."), format!("{wer} exists only with a time span: choose “curve” at Time on the left."))
                        } else {
                            t!(format!("Für {wer} fehlt eine Angabe."), format!("{wer} lacks an input."))
                        }
                    }
                    if !f.vorschlaege.is_empty() {
                        span { class: "leise", {t!(" Bekannt geben:", " Make known:")} }
                    }
                    for t in f.zeile_waehlen.iter() {
                        button {
                            key: "zeile-{t}",
                            r#type: "button",
                            class: "klein",
                            title: t!("Zur Karte der Tabelle links springen", "Jump to the table's card on the left"),
                            onclick: {
                                let t = t.to_string();
                                move |_| super::tabellenkarten::zeige_karte(&t)
                            },
                            {t!(format!("Zeile von {t} wählen"), format!("Pick a row of {t}"))}
                        }
                    }
                    for (i, vorschlag) in f.vorschlaege.iter().enumerate() {
                        button {
                            key: "{i}",
                            r#type: "button",
                            class: "klein",
                            onclick: {
                                let namen: Vec<(protokoll::GroesseName, String)> = vorschlag
                                    .iter()
                                    .map(|g| {
                                        let w = werte.iter().find(|(n, _)| *n == g.name).map(|(_, x)| format!("{x}")).unwrap_or_default();
                                        (g.name.clone(), w)
                                    })
                                    .collect();
                                move |_| {
                                    let namen = namen.clone();
                                    lage.aendere(move |s| {
                                        for (n, w) in namen {
                                            s.nimm_auf(n, Rolle::Bekannt(w));
                                        }
                                    });
                                }
                            },
                            {vorschlag.iter().map(|g| if g.beschreibung.is_empty() { g.name.to_string() } else { format!("{} ({})", g.beschreibung, g.name) }).collect::<Vec<_>>().join(" + ")}
                        }
                    }
                }
            }
        }
    }
}

/// Der Fehler der neuesten Antwort mit dem Knopf, der ihn behebt, wo es einen gibt.
#[component]
fn Fehleranzeige(fehler: FrageFehler, stand: Fragestand) -> Element {
    let lage = Fragelage::hole();
    let text = fehler.to_string();
    let knopf = match &fehler {
        FrageFehler::Struktur { fehlt, .. } if !fehlt.is_empty() => {
            // Die Liste sagt dasselbe wie der Satz des Kerns, nur mit Knöpfen; der Satz
            // steht im Titel.
            // Fehlt nur, was es stationär nicht gibt, ist das kein Fehler der Frage.
            let nur_zeit = fehlt.iter().all(|f| f.nur_mit_spanne);
            return rsx! {
                div { class: if nur_zeit { "meldung hinweis" } else { "meldung fehler" }, title: "{text}",
                    if !nur_zeit { p { {t!("Die Frage ist noch nicht bestimmt.", "The question is not determined yet.")} } }
                    FehltListe { fehlt: fehlt.clone() }
                }
            };
        }
        FrageFehler::OhneBezug {
            passend: Some(p), ..
        } => {
            let punkt = p.clone();
            let titel = t!(
                format!("Punkt {p} als Bezug nehmen"),
                format!("Use point {p} as reference")
            );
            Some(rsx! {
                button {
                    r#type: "button",
                    onclick: move |_| {
                        let punkt = punkt.clone();
                        lage.aendere(move |s| s.frage.start = Some(punkt));
                    },
                    "{titel}"
                }
            })
        }
        FrageFehler::EingabeIstFormel {
            groesse, zusatz, ..
        } => {
            let (g, z) = (groesse.clone(), zusatz.clone());
            Some(rsx! {
                button {
                    r#type: "button",
                    title: "{zusatz}",
                    onclick: move |_| {
                        let (g, z) = (g.clone(), z.clone());
                        lage.aendere(move |s| {
                            s.setze_rolle(&g, super::zustand::Rollenwahl::Frei, None);
                            if !s.frage.zusatz.contains(&z) {
                                s.frage.zusatz.push(z);
                            }
                        });
                    },
                    {t!("als Zusatzblock der Frage übernehmen", "take over as extra block of the question")}
                }
            })
        }
        FrageFehler::NichtErreichbar { erreichbar, .. } => {
            // Der Umkehrpunkt (wo die Unbekannten stehen, wenn es nicht weitergeht) und ein
            // Knopf, der den bekannten Wert auf das Erreichbare setzt.
            let e = (**erreichbar).clone();
            let einheit = e.verlangt.einheit.clone();
            let wert = if einheit.is_empty() || einheit == "1" {
                super::zustand::rund(e.erreichbar)
            } else {
                format!("{}[{einheit}]", super::zustand::rund(e.erreichbar))
            };
            let bei = e
                .bei
                .iter()
                .map(|w| {
                    format!(
                        "{} = {}",
                        w.groesse,
                        crate::format::mit_einheit(w.wert, &w.einheit, 4)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            let ziel = e.verlangt.groesse.clone();
            let knopf_text = t!(
                format!(
                    "{} auf {} setzen",
                    e.verlangt.groesse,
                    crate::format::mit_einheit(e.erreichbar, &einheit, 4)
                ),
                format!(
                    "set {} to {}",
                    e.verlangt.groesse,
                    crate::format::mit_einheit(e.erreichbar, &einheit, 4)
                )
            );
            Some(rsx! {
                if !bei.is_empty() {
                    p { class: "leise", {t!(format!("Umkehrpunkt bei {bei}"), format!("Turning point at {bei}"))} }
                }
                button {
                    r#type: "button",
                    title: t!("Setzt den bekannten Wert auf den größten Wert, bei dem die Frage noch lösbar ist", "Sets the known value to the largest value at which the question is still solvable"),
                    onclick: move |_| {
                        let (g, w) = (ziel.clone(), wert.clone());
                        lage.aendere(move |s| s.setze_wert(&g, w));
                    },
                    "{knopf_text}"
                }
            })
        }
        FrageFehler::NichtInMenge { .. } => {
            Some(rsx! { super::diskret::NaechsteWerte { fehler: fehler.clone() } })
        }
        _ => None,
    };
    let _ = stand;
    rsx! {
        div { class: "meldung fehler",
            p { "{text}" }
            {knopf}
        }
    }
}

/// Ohne Frage: gespeicherte Fragen und Vorschläge des Kerns als Einstieg.
#[component]
fn Einstieg() -> Element {
    let lage = Fragelage::hole();
    let einstieg = use_abfrage(
        move || {
            let o = lage.offen()?;
            Some((o.ordner, o.datei, lage.ordnerstand()))
        },
        |k| k.map(daten::einstieg),
    );
    let einstieg = einstieg.read();
    let vorschlaege = match &*einstieg {
        Abfrage::Da(Some(Ok(e))) => e.vorschlaege.clone(),
        Abfrage::Da(Some(Err(_)) | None) | Abfrage::Laeuft | Abfrage::Ausgefallen => Vec::new(),
    };
    let luecke = match &*einstieg {
        Abfrage::Da(Some(Ok(e))) => e.luecke,
        _ => None,
    };
    rsx! {
        div { class: "einstieg",
            h2 { {t!("Was willst du wissen?", "What do you want to know?")} }
            p { class: "leise",
                {t!("Links Größen suchen und aufnehmen: was du wissen willst als gesucht, was feststeht als bekannt mit Wert. Oder hier einsteigen:", "Search and add quantities on the left: what you want to know as sought, what is fixed as known with a value. Or start here:")}
            }
            div { class: "vorschlaege",
                for (i, v) in vorschlaege.into_iter().enumerate() {
                    button {
                        key: "{i}",
                        r#type: "button",
                        class: "vorschlag",
                        onclick: {
                            let paare = v.abfrage.clone();
                            move |_| {
                                let paare = paare.clone();
                                lage.aendere(move |s| {
                                    *s = Fragestand::aus_paaren(s.frage.modell.clone(), &paare, None);
                                });
                            }
                        },
                        span { class: "vorschlag-titel", "{v.titel}" }
                        span { class: "vorschlag-text", "{v.erklaerung}" }
                    }
                }
            }
            match luecke {
                Some(protokoll::Einstiegsluecke::KeinPunkt) => rsx! {
                    p { class: "leise", {t!("Für Vorschläge braucht das Modell einen Punkt (Werte, an denen gerechnet wird).", "For suggestions the model needs a point (values to compute at).")} }
                },
                Some(protokoll::Einstiegsluecke::KeinPunktKeinNachweis) => rsx! {
                    p { class: "leise", {t!("Für Vorschläge braucht das Modell einen Punkt oder einen Nachweis.", "For suggestions the model needs a point or a check.")} }
                },
                None => rsx! {},
            }
        }
    }
}

/// Rechts: was gerechnet wurde (Ausschnitt, Startwerte, Bezug, Wahlen).
#[component]
pub fn Rechnungsangaben(antwort: Antwort) -> Element {
    let a = &antwort;
    let s = &a.start_auskunft;
    let (heben, alle) = lesen::heben(a, 20);
    let lage = Fragelage::hole();
    let mut hervor = lage.zustand().bild.hervor;
    rsx! {
        dl { class: "angaben",
            dt { {t!("Ausschnitt", "Excerpt")} }
            dd { {t!(
                format!("{} Größen, {} Blöcke, {} Schritte", a.ausschnitt.groessen, a.ausschnitt.bloecke, a.ausschnitt.schritte),
                format!("{} quantities, {} blocks, {} steps", a.ausschnitt.groessen, a.ausschnitt.bloecke, a.ausschnitt.schritte)
            )} }
            dt { {t!("Startwerte", "Start values")} }
            dd {
                match &a.start {
                    Some(p) => t!(format!("aus Punkt {p}"), format!("from point {p}")),
                    None => t!("vom Kern gewählt", "chosen by the core").to_owned(),
                }
                {t!(
                    format!(" · {} Teile aus Werten, {} aus der Bereichsmitte, {} bei 1", s.aus_werten, s.bereichsmitte, s.bei_eins),
                    format!(" · {} parts from values, {} from mid-range, {} at 1", s.aus_werten, s.bereichsmitte, s.bei_eins)
                )}
                if s.anlaeufe > 0 {
                    {t!(format!(" · {} weitere Anläufe", s.anlaeufe), format!(" · {} further attempts", s.anlaeufe))}
                }
                if s.ohne_startwerte > 0 {
                    {t!(format!(" · {} Teile ohne die Startwerte gelöst", s.ohne_startwerte), format!(" · {} parts solved without the start values", s.ohne_startwerte))}
                }
            }
            if let Some(b) = &a.bezug {
                dt { {t!("Bezug", "Reference")} }
                dd { "{b}" }
            }
            if !a.wahlen.is_empty() {
                dt { {t!("Wahlen", "Picks")} }
                dd { {a.wahlen.iter().map(|w| format!("{}: {}", w.auswahl, w.zeile)).collect::<Vec<_>>().join(", ")} }
            }
        }
        super::weitere::Angaben {}
        if !heben.is_empty() {
            h3 { {t!("Was fehlt für Zahlen", "What is missing for numbers")} }
            p { class: "leise", {t!("Diese Blöcke müssten mindestens eine Stärke sein, damit jede gesuchte Größe eine Zahl bekommt:", "These blocks would need to be at least a scaling for every sought quantity to get a number:")} }
            ul { class: "heben",
                for z in heben {
                    li { key: "{z.name}",
                        onmouseenter: {
                            let b = z.name.clone();
                            move |_| hervor.set(Some(Hervor::Block(b.clone())))
                        },
                        onmouseleave: move |_| hervor.set(None),
                        title: t!("Überfahren hebt den Block im Bild hervor", "Hover to highlight the block in the picture"),
                        span { class: "zeichen", "{z.name}" }
                        if !z.form.is_empty() { span { class: "leise", " ({z.form}): " } }
                        code { "{z.inhalt}" }
                    }
                }
            }
            if alle > 20 {
                p { class: "leise", {t!(format!("20 von {alle} gezeigt"), format!("20 of {alle} shown"))} }
            }
        }
    }
}
