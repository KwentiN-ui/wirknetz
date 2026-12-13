//! Sätze zum Ergebnis der Suche nach dem Besten, rein: Kopf (Ziel vorher und nachher), was
//! der Arbeitspunkt verletzt, was die Starts ergaben, was das Ergebnis festhält, Ränder,
//! Änderungen. Der Kern behauptet nie ein globales Optimum; die Sätze auch nicht.

use protokoll::{
    BestesAntwort, BestesErgebnis, Bindend, GroesseName, Guete, Loesbarkeitsgrenze, Nachweiswert,
    Rand, Randherkunft, Vorschlag,
};

use crate::format::{self, Aussage, Satzgroesse};

/// Auslegungsfall im Satz: Mit nur dem Arbeitspunkt wird er nicht genannt.
#[must_use]
pub fn im_auslegungsfall(a: &BestesAntwort, auslegungsfall: &str) -> String {
    if a.auslegungsfaelle.len() > 1 {
        t!(
            format!(" im Auslegungsfall {auslegungsfall}"),
            format!(" in design case {auslegungsfall}")
        )
    } else {
        String::new()
    }
}

/// Auslastung oder Abstand eines Nachweises in Worten.
#[must_use]
pub fn nachweiswert(w: Nachweiswert) -> String {
    match w {
        Nachweiswert::Auslastung(x) => t!(
            format!("Auslastung {}", format::prozent(x)),
            format!("utilisation {}", format::prozent(x))
        ),
        Nachweiswert::Abstand(x) => t!(
            format!("Abstand {}", format::kurz(x)),
            format!("margin {}", format::kurz(x))
        ),
        Nachweiswert::NichtBewertbar => t!("nicht bewertbar", "not assessable").to_owned(),
    }
}

fn rand_wort(r: Rand) -> &'static str {
    match r {
        Rand::Unten => t!("unteren", "lower"),
        Rand::Oben => t!("oberen", "upper"),
    }
}

/// „am oberen Rand des Suchbereichs“ oder „… des Modellbereichs“.
#[must_use]
pub fn rand_text(r: Rand, herkunft: Randherkunft) -> String {
    let von = match herkunft {
        Randherkunft::Modell => t!("Modellbereichs", "model range"),
        Randherkunft::Frage => t!("Suchbereichs", "search range"),
    };
    t!(
        format!("am {} Rand des {von}", rand_wort(r)),
        format!("at the {} edge of the {von}", rand_wort(r))
    )
}

/// Name einer Größe mit Beschreibung davor, etwa „Dehnung (eps)“.
#[must_use]
pub fn benannt(a: &BestesAntwort, name: &GroesseName) -> String {
    super::super::lesen::im_satz(name, &a.verzeichnis)
}

/// Einheit einer Größe der Antwort.
#[must_use]
pub fn einheit_von<'a>(a: &'a BestesAntwort, name: &GroesseName) -> &'a str {
    a.verzeichnis
        .groesse(name)
        .map_or("", |g| g.einheit.as_str())
}

/// Aufzählung „a, b und c“.
#[must_use]
pub fn aufzaehlung(namen: &[String]) -> String {
    match namen.split_last() {
        None => String::new(),
        Some((letzter, [])) => letzter.clone(),
        Some((letzter, davor)) => t!(
            format!("{} und {letzter}", davor.join(", ")),
            format!("{} and {letzter}", davor.join(", "))
        ),
    }
}

/// Änderung in Prozent, „unverändert“ unter einem halben Promille.
#[must_use]
pub fn aenderung(vorher: f64, nachher: f64) -> String {
    if vorher == 0.0 {
        return if nachher == 0.0 {
            t!("unverändert", "unchanged").to_owned()
        } else {
            format::kurz(nachher - vorher)
        };
    }
    let p = (nachher / vorher - 1.0) * 100.0;
    if p.abs() < 0.05 {
        t!("unverändert", "unchanged").to_owned()
    } else {
        format!(
            "{}{} %",
            if p < 0.0 { "−" } else { "+" },
            format::kurz(p.abs())
        )
    }
}

/// Ziel praktisch gleich und Ort nicht verschoben; ohne Wert am Arbeitspunkt nie.
#[must_use]
pub fn keine_verbesserung(v: &Vorschlag) -> bool {
    let gleich = |a: f64, b: f64| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1e-300);
    v.zulaessig
        && v.ziel_vorher.is_some_and(|z| gleich(z, v.ziel_nachher))
        && v.frei
            .iter()
            .all(|f| f.vorher.is_some_and(|x| gleich(x, f.nachher)))
}

/// Kopf des Ergebnisses: Ziel vorher und nachher mit Änderung, Güte und Rechnungen.
#[must_use]
pub fn kopf(a: &BestesAntwort, v: &Vorschlag) -> String {
    let einheit = einheit_von(a, &a.ziel);
    let ziel = benannt(a, &a.ziel);
    let nachher = format::mit_einheit(v.ziel_nachher, einheit, 4);
    if let BestesErgebnis::NichtErfuellbar { .. } = a.ergebnis {
        let vorher = v
            .ziel_vorher
            .map(|x| {
                let x = format::mit_einheit(x, einheit, 4);
                t!(
                    format!(" (Arbeitspunkt {x})"),
                    format!(" (working point {x})")
                )
            })
            .unwrap_or_default();
        return t!(
            format!(
                "Ort kleinster Verletzung: {ziel} {nachher}{vorher}, {}, {} Modellrechnungen",
                v.guete, v.loesungen
            ),
            format!(
                "Location of least violation: {ziel} {nachher}{vorher}, {}, {} model evaluations",
                v.guete, v.loesungen
            )
        );
    }
    // Die Güte steht im Kopf nur, wenn kein Satz zu den Starts sie nennt.
    let loesungen = if starts_satz(a, v).is_some() {
        t!(
            format!("{} Modellrechnungen", v.loesungen),
            format!("{} model evaluations", v.loesungen)
        )
    } else {
        t!(
            format!("{}, {} Modellrechnungen", v.guete, v.loesungen),
            format!("{}, {} model evaluations", v.guete, v.loesungen)
        )
    };
    let Some(vorher) = v.ziel_vorher else {
        return t!(
            format!("Vorschlag: {ziel} {nachher}, {loesungen}"),
            format!("Proposal: {ziel} {nachher}, {loesungen}")
        );
    };
    let vorher_text = format::mit_einheit(vorher, einheit, 4);
    if keine_verbesserung(v) {
        return t!(
            format!("Keine Verbesserung: {ziel} bleibt bei {vorher_text}, {loesungen}"),
            format!("No improvement: {ziel} stays at {vorher_text}, {loesungen}")
        );
    }
    let d = aenderung(vorher, v.ziel_nachher);
    t!(
        format!("Vorschlag: {ziel} {vorher_text} → {nachher} ({d}), {loesungen}"),
        format!("Proposal: {ziel} {vorher_text} → {nachher} ({d}), {loesungen}")
    )
}

/// Satz zum unzulässigen Arbeitspunkt, je Auslegungsfall eine Gruppe; `None`, wenn er
/// zulässig ist.
#[must_use]
pub fn start_satz(a: &BestesAntwort, v: &Vorschlag) -> Option<String> {
    if v.start_verletzt.is_empty() {
        return None;
    }
    let gruppen: Vec<String> = a
        .auslegungsfaelle
        .iter()
        .filter_map(|lf| {
            let namen: Vec<String> = v
                .start_verletzt
                .iter()
                .filter(|x| &x.auslegungsfall == lf)
                .map(|x| format!("{} ({})", x.block, nachweiswert(x.wert)))
                .collect();
            (!namen.is_empty())
                .then(|| format!("{}{}", aufzaehlung(&namen), im_auslegungsfall(a, lf)))
        })
        .collect();
    let liste = gruppen.join(t!(" sowie ", " as well as "));
    Some(t!(
        format!(
            "Der Arbeitspunkt verletzt {liste}; der Vorschlag ist der beste zulässige Entwurf von dort aus."
        ),
        format!(
            "The working point violates {liste}; the proposal is the best feasible design from there."
        )
    ))
}

/// Satz zu den Starts: ob alle beim selben Ziel enden oder wo das nächste Ergebnis liegt;
/// `None` bei einem Start oder ohne zulässiges Ergebnis.
#[must_use]
pub fn starts_satz(a: &BestesAntwort, v: &Vorschlag) -> Option<String> {
    let Guete::BestesVonStarts {
        starts,
        gelaufen,
        zulaessig,
        verschiedene,
    } = v.guete;
    match verschiedene {
        0 => None,
        1 if starts <= 1 => None,
        1 if zulaessig == starts => Some(t!(
            format!("Bestes von {starts} Starts, alle enden beim selben Ziel."),
            format!("Best of {starts} starts, all end at the same goal.")
        )),
        1 => Some(t!(
            format!(
                "Bestes von {starts} Starts ({gelaufen} lösbar, {zulaessig} zulässig), alle zulässigen enden beim selben Ziel."
            ),
            format!(
                "Best of {starts} starts ({gelaufen} solvable, {zulaessig} feasible), all feasible ones end at the same goal."
            )
        )),
        n => {
            let naechstes = v
                .weitere
                .first()
                .map(|x| {
                    let w = format::mit_einheit(*x, einheit_von(a, &a.ziel), 4);
                    t!(
                        format!(", das nächste liegt bei {} = {w}", a.ziel),
                        format!(", the next one is at {} = {w}", a.ziel)
                    )
                })
                .unwrap_or_default();
            Some(t!(
                format!("{n} verschiedene Ergebnisse aus {starts} Starts{naechstes}."),
                format!("{n} different results from {starts} starts{naechstes}.")
            ))
        }
    }
}

/// Sätze zu den Starts, zum Arbeitspunkt außerhalb des Suchbereichs und zu optimierten
/// Größen, die am Ergebnis nicht eindeutig sind.
#[must_use]
pub fn starts_saetze(a: &BestesAntwort, v: &Vorschlag) -> Vec<String> {
    let mut saetze: Vec<String> = starts_satz(a, v).into_iter().collect();
    if !v.start_ausserhalb.is_empty() {
        let namen: Vec<String> = v.start_ausserhalb.iter().map(ToString::to_string).collect();
        let liste = aufzaehlung(&namen);
        saetze.push(t!(
            format!(
                "Der Arbeitspunkt liegt außerhalb des Suchbereichs von {liste}; kein Vergleich mit vorher."
            ),
            format!(
                "The working point lies outside the search range of {liste}; no comparison with before."
            )
        ));
    }
    let bindend: &[Bindend] = match &a.ergebnis {
        BestesErgebnis::Gefunden { bindend, .. } => bindend,
        _ => &[],
    };
    let bindende: Vec<String> = bindend
        .iter()
        .filter_map(|d| match d {
            Bindend::Nachweis { block, .. } => Some(block.to_string()),
            _ => None,
        })
        .collect();
    let rand = bindend.iter().any(|d| matches!(d, Bindend::Rand { .. }));
    let mehrdeutig: Vec<String> = v.mehrdeutig.iter().map(ToString::to_string).collect();
    let alle = !v.mehrdeutig.is_empty() && v.mehrdeutig.len() == v.frei.len();
    if alle && !bindende.is_empty() && !rand {
        // Das Ziel hängt am Nachweis, nicht an den optimierten Größen.
        let optimiert: Vec<String> = v.frei.iter().map(|f| f.groesse.to_string()).collect();
        let koennen = if optimiert.len() == 1 {
            t!("kann", "can")
        } else {
            t!("können", "can")
        };
        let (ziel, durch, frei) = (
            benannt(a, &a.ziel),
            aufzaehlung(&bindende),
            aufzaehlung(&optimiert),
        );
        saetze.push(t!(
            format!(
                "{ziel} ist durch {durch} begrenzt; {frei} {koennen} das nicht weiter verbessern."
            ),
            format!("{ziel} is limited by {durch}; {frei} {koennen} not improve it further.")
        ));
    }
    if !mehrdeutig.is_empty() {
        let gezeigt = if v.ziel_vorher.is_some() {
            t!(
                "gezeigt ist der Ort, der dem Arbeitspunkt am nächsten liegt",
                "shown is the location closest to the working point"
            )
        } else {
            t!(
                "gezeigt ist der Ort des ersten Starts, der dort endete",
                "shown is the location of the first start that ended there"
            )
        };
        let ist = if mehrdeutig.len() == 1 {
            t!("ist", "is")
        } else {
            t!("sind", "are")
        };
        let liste = aufzaehlung(&mehrdeutig);
        saetze.push(t!(
            format!(
                "Die optimierten Größen {ist} dort nicht eindeutig bestimmt ({liste}); {gezeigt}."
            ),
            format!(
                "The optimised quantities {ist} not uniquely determined there ({liste}); {gezeigt}."
            )
        ));
    }
    saetze
}

/// Wirkung eines Preises auf das Ziel als Satz: „1 % mehr {wofuer} gibt …“.
fn preis_satz(antwort: &BestesAntwort, wofuer: &str, einfluss: protokoll::Einfluss) -> String {
    let ziel_info = antwort.verzeichnis.groesse(&antwort.ziel);
    let ziel = Satzgroesse {
        name: &antwort.ziel,
        einheit: ziel_info.map_or("", |g| g.einheit.as_str()),
        bereich: ziel_info.and_then(|g| g.bereich),
        beschreibung: ziel_info.map_or("", |g| g.beschreibung.as_str()),
    };
    let name = GroesseName::neu(wofuer);
    format::satz(Aussage::Wirkung {
        bekannt: Satzgroesse {
            name: &name,
            einheit: "",
            bereich: None,
            beschreibung: "",
        },
        gesucht: ziel,
        einfluss,
    })
}

/// Satz zu einer optimierten Größe am Rand ihres Bereichs.
fn rand_satz(
    antwort: &BestesAntwort,
    groesse: &GroesseName,
    rand: Rand,
    herkunft: Randherkunft,
    wert: f64,
    einfluss: protokoll::Einfluss,
) -> String {
    let woher = match herkunft {
        Randherkunft::Frage => t!(
            "; der Rand kommt aus dem Suchbereich der Frage",
            "; the edge comes from the question's search range"
        ),
        Randherkunft::Modell => t!(
            "; der Rand kommt aus dem Bereich im Modell",
            "; the edge comes from the range in the model"
        ),
    };
    let (name, lage, zahl, wirkung) = (
        benannt(antwort, groesse),
        rand_text(rand, herkunft),
        format::mit_einheit(wert, einheit_von(antwort, groesse), 4),
        preis_satz(antwort, t!("Rand", "edge"), einfluss),
    );
    t!(
        format!("{name} liegt {lage} {zahl}{woher}: {wirkung}"),
        format!("{name} lies {lage} {zahl}{woher}: {wirkung}")
    )
}

/// Satz, wenn die Lösbarkeit des Modells die Suche aufhält.
fn loesbarkeit_satz(lf: &str, grenze: &Loesbarkeitsgrenze) -> String {
    match grenze {
        Loesbarkeitsgrenze::Bereich { groesse, rand } => {
            let seite = rand_wort(*rand);
            t!(
                format!(
                    "Weiter geht es nicht, weil {groesse}{lf} den {seite} Rand seines Bereichs erreicht"
                ),
                format!(
                    "It cannot go further because {groesse}{lf} reaches the {seite} edge of its range"
                )
            )
        }
        Loesbarkeitsgrenze::Fehler(f) => t!(
            format!("Weiter geht es nicht{lf}: {f}"),
            format!("It cannot go further{lf}: {f}")
        ),
    }
}

/// Ein Satz je bindendem Ding.
#[must_use]
pub fn bindend_satz(antwort: &BestesAntwort, bindend: &Bindend) -> String {
    match bindend {
        Bindend::Nachweis {
            block,
            auslegungsfall,
            preis,
        } => {
            let lf = im_auslegungsfall(antwort, auslegungsfall);
            let wirkung = preis_satz(antwort, t!("Grenze", "limit"), *preis);
            t!(
                format!("{block} bindet{lf}: {wirkung}"),
                format!("{block} binds{lf}: {wirkung}")
            )
        }
        Bindend::Rand {
            groesse,
            rand,
            herkunft,
            wert,
            preis,
        } => rand_satz(antwort, groesse, *rand, *herkunft, *wert, *preis),
        Bindend::Fallgrenze {
            block,
            auslegungsfall,
            fall,
            nachbar,
        } => {
            let lf = im_auslegungsfall(antwort, auslegungsfall);
            t!(
                format!(
                    "{block} liegt{lf} am Fallwechsel von {fall} zu {nachbar}; jenseits wird {} nicht besser",
                    antwort.ziel
                ),
                format!(
                    "{block} lies{lf} at the case change from {fall} to {nachbar}; beyond it {} does not get better",
                    antwort.ziel
                )
            )
        }
        Bindend::Loesbarkeit {
            auslegungsfall,
            grenze,
        } => loesbarkeit_satz(&im_auslegungsfall(antwort, auslegungsfall), grenze),
    }
}

/// Zustand eines Ergebnisses, der über dem Kopf steht, und ein Satz dazu; beide `None` für
/// einen gewöhnlichen Fund.
#[must_use]
pub fn zustand(a: &BestesAntwort) -> (Option<String>, Option<String>) {
    let v = a.ergebnis.vorschlag();
    match &a.ergebnis {
        BestesErgebnis::Gefunden { .. } => (None, None),
        BestesErgebnis::NichtErfuellbar { .. } => (
            Some(
                t!(
                    "Kein zulässiger Entwurf gefunden",
                    "No feasible design found"
                )
                .to_owned(),
            ),
            Some(
                t!(
                    "Gezeigt ist der Ort kleinster Verletzung.",
                    "Shown is the location of least violation."
                )
                .to_owned(),
            ),
        ),
        BestesErgebnis::Schrittgrenze { .. } => (
            Some(t!("Nicht zu Ende gerechnet", "Not computed to the end").to_owned()),
            Some(t!(
                format!(
                    "Nach {} Schritten ist die Höchstzahl erreicht; gezeigt ist der beste Stand bisher.",
                    v.schritte
                ),
                format!(
                    "After {} steps the maximum is reached; shown is the best state so far.",
                    v.schritte
                )
            )),
        ),
        BestesErgebnis::Abgebrochen { sekunden, .. } => (
            Some(t!("Nicht zu Ende gerechnet", "Not computed to the end").to_owned()),
            Some(t!(
                format!(
                    "Nach {} s abgebrochen, nach {} Schritten; gezeigt ist der beste Stand bisher.",
                    format::kurz(*sekunden),
                    v.schritte
                ),
                format!(
                    "Stopped after {} s, after {} steps; shown is the best state so far.",
                    format::kurz(*sekunden),
                    v.schritte
                )
            )),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::Freiwert;

    #[test]
    fn aenderung_in_prozent() {
        assert_eq!(aenderung(2.0, 1.0), "−50 %");
        assert_eq!(aenderung(2.0, 2.0005), "unverändert");
        assert_eq!(aenderung(0.0, 0.0), "unverändert");
        assert_eq!(
            aufzaehlung(&["a".into(), "b".into(), "c".into()]),
            "a, b und c"
        );
    }

    #[test]
    fn keine_verbesserung_nur_mit_arbeitspunkt() {
        let mut v = Vorschlag {
            frei: vec![Freiwert {
                groesse: GroesseName::neu("h"),
                vorher: Some(1.0),
                nachher: 1.0,
                am_rand: None,
            }],
            ziel_vorher: Some(3.0),
            ziel_nachher: 3.0,
            zulaessig: true,
            start_verletzt: Vec::new(),
            schritte: 1,
            loesungen: 1,
            guete: Guete::BestesVonStarts {
                starts: 1,
                gelaufen: 1,
                zulaessig: 1,
                verschiedene: 1,
            },
            weitere: Vec::new(),
            mehrdeutig: Vec::new(),
            start_ausserhalb: Vec::new(),
            nachweise: Vec::new(),
        };
        assert!(keine_verbesserung(&v));
        v.ziel_vorher = None;
        assert!(!keine_verbesserung(&v));
    }
}
