//! Rechengang einer gesuchten Größe: wie die Zahl entsteht, Schritt für Schritt, die
//! eingesetzte Formel und das Potenzgesetz am Arbeitspunkt (die Näherung, die zeigt, wie
//! jeder Eingang wirkt).

use dioxus::prelude::*;
use protokoll::{
    Antwort, Eingesetzt, FrageFehler, Grund, Gueltigkeit, Naeherung, RechengangAnfrage,
    RechengangAntwort, Schritt, Wirkform,
};

use super::{Fragelage, lesen};
use crate::arbeit::{Abfrage, Rechnung, use_rechnung_in};
use crate::format;
use crate::projekt::OrdnerZeiger;

/// Schlüssel des Rechengangs.
type Schluessel = (OrdnerZeiger, RechengangAnfrage, protokoll::Ordnerstand);

fn rechne((ordner, anfrage, _): Schluessel) -> Result<RechengangAntwort, FrageFehler> {
    ordner.0.bestand().rechengang(&anfrage)
}

/// Das Potenzgesetz am Arbeitspunkt als Text, etwa `b ≈ 75,37 · (S/50e3)^+0,500 ·
/// (L/0,2)^+0,333`. Für eine Größe mit Vorzeichen als Summe.
#[must_use]
pub fn potenzgesetz(ziel: &str, n: &Naeherung) -> String {
    let z = format::knapp;
    let mut text = format!("{ziel} ≈ {}", z(n.z0));
    for t in n.terme.eintraege() {
        let x = &t.groesse;
        let x0 = z(t.x0);
        let e = format::exponent(t.einfluss.wert);
        let stueck = match t.einfluss.form {
            Wirkform::Exponent => format!(" · ({x}/{x0})^{e}"),
            Wirkform::RelativJeEinheit => format!(" · exp({e}·({x} − {x0}))"),
            Wirkform::EinheitenJeRelativ => format!(" {e}·ln({x}/{x0})"),
            Wirkform::Steigung => format!(" {e}·({x} − {x0})"),
        };
        text.push_str(&stueck);
    }
    if n.terme.weggelassen() > 0 {
        text.push_str(" · …");
    }
    text
}

/// Wo eine Formel gilt, als kurzer Zusatz; leer, wenn überall.
#[must_use]
pub fn gilt(g: &Gueltigkeit) -> String {
    match g {
        Gueltigkeit::Allgemein => String::new(),
        Gueltigkeit::AstDesOrts => t!(
            "auf dem Ast des Arbeitspunkts",
            "on the branch of the working point"
        )
        .to_owned(),
        Gueltigkeit::ImFall { .. } => t!(
            "nur im Fall des Arbeitspunkts",
            "only in the case of the working point"
        )
        .to_owned(),
        Gueltigkeit::NaheBezug { bezug, .. } => match bezug {
            Some(p) => t!(
                format!("nur nahe Punkt {p}"),
                format!("only near point {p}")
            ),
            None => t!("nur nahe dem Bezug", "only near the reference").to_owned(),
        },
        Gueltigkeit::FuerDieWahl { wahlen, .. } => {
            let w = wahlen
                .iter()
                .map(|w| format!("{}: {}", w.auswahl, w.zeile))
                .collect::<Vec<_>>()
                .join(", ");
            t!(
                format!("nur für die Wahl {w}"),
                format!("only for the pick {w}")
            )
        }
    }
}

/// Warum ein Schritt numerisch ist.
fn grund(g: Grund) -> String {
    match g {
        Grund::Mehrfach { anzahl } => t!(
            format!("die Größe steht {anzahl}-mal in der Gleichung"),
            format!("the quantity appears {anzahl} times in the equation")
        ),
        Grund::AndererAst => t!(
            "die Lösung liegt auf einem anderen Ast",
            "the solution lies on another branch"
        )
        .to_owned(),
        Grund::ProbeGescheitert => t!(
            "die umgestellte Formel besteht die Probe nicht",
            "the rearranged formula fails the check"
        )
        .to_owned(),
        Grund::Knick => t!(
            "min, max oder abs werden nicht umgestellt",
            "min, max or abs are not rearranged"
        )
        .to_owned(),
        Grund::KeineGleichung => t!(
            "der Block ist keine Gleichung",
            "the block is not an equation"
        )
        .to_owned(),
        Grund::Intern => t!(
            "interner Fehler beim Umstellen",
            "internal error while rearranging"
        )
        .to_owned(),
    }
}

/// Rechengang je gesuchter Größe (eine wählbar).
#[component]
pub fn Rechengaenge(antwort: Antwort) -> Element {
    let lage = Fragelage::hole();
    let gesuchte: Vec<_> = antwort.mit_zahl().map(|e| e.gesucht.clone()).collect();
    let mut gewaehlt = use_signal(|| None::<protokoll::GroesseName>);
    let ziel = gewaehlt()
        .filter(|g| gesuchte.contains(g))
        .or_else(|| gesuchte.first().cloned());
    let rechnung = use_hook(Rechnung::neu);
    use_rechnung_in(
        move || {
            let o = lage.offen()?;
            let s = lage.stand()?;
            // Die gewählte Größe, sonst die erste gesuchte der letzten Antwort.
            let a = lage.gute()?;
            let ziel = gewaehlt()
                .filter(|g| a.mit_zahl().any(|e| &e.gesucht == g))
                .or_else(|| a.mit_zahl().next().map(|e| e.gesucht.clone()))?;
            Some((
                o.ordner,
                RechengangAnfrage {
                    frage: s.frage,
                    ziel,
                },
                lage.ordnerstand(),
            ))
        },
        |k| k.map(rechne),
        rechnung,
    );
    let v = &antwort.verzeichnis;
    let Some(ziel) = ziel else {
        return rsx! { p { class: "leise", {t!("Keine gesuchte Größe mit Zahl.", "No sought quantity with a number.")} } };
    };
    rsx! {
        if gesuchte.len() > 1 {
            div { class: "reiter klein",
                for g in gesuchte.iter().cloned() {
                    button {
                        key: "{g}",
                        r#type: "button",
                        class: if g == ziel { "aktiv" },
                        onclick: {
                            let g = g.clone();
                            move |_| gewaehlt.set(Some(g.clone()))
                        },
                        {lesen::im_satz(&g, v)}
                    }
                }
            }
        }
        match &*rechnung.ergebnis.read() {
            Abfrage::Da(Some(Ok(r))) => rsx! { Gang { gang: r.clone() } },
            Abfrage::Da(Some(Err(f))) => rsx! { p { class: "meldung fehler", "{f}" } },
            Abfrage::Ausgefallen => rsx! { p { class: "meldung fehler", {t!("Die Rechnung brach ab.", "The computation aborted.")} } },
            Abfrage::Da(None) | Abfrage::Laeuft => rsx! { p { class: "leise", {t!("Rechne …", "Computing …")} } },
        }
    }
}

/// Ein Rechengang.
#[component]
fn Gang(gang: RechengangAntwort) -> Element {
    let v = &gang.verzeichnis;
    let wert = |g: &protokoll::GroesseName, x: f64| lesen::wert_text(x, v.groesse(g));
    rsx! {
        section { class: "gang",
            h3 { {t!("Potenzgesetz am Arbeitspunkt", "Power law at the working point")} }
            p { class: "formel", {potenzgesetz(gang.ziel.als_str(), &gang.naeherung)} }
            h3 { {t!("Eingesetzt", "Substituted")} }
            match &gang.eingesetzt {
                Eingesetzt::Geschlossen { formel, gueltigkeit } => rsx! {
                    p { class: "formel", "{gang.ziel} = {formel}" }
                    if !gilt(gueltigkeit).is_empty() { p { class: "leise", {gilt(gueltigkeit)} } }
                },
                Eingesetzt::NichtGeschlossen { .. } => rsx! {
                    p { class: "leise", {t!("Keine geschlossene Formel: Ein Schritt auf dem Weg ist numerisch gelöst (siehe unten).", "No closed formula: a step on the way is solved numerically (see below).")} }
                },
                Eingesetzt::ZuGross { knoten, grenze } => rsx! {
                    p { class: "leise", {t!(format!("Die eingesetzte Formel wäre zu groß ({knoten} Knoten, Grenze {grenze})."), format!("The substituted formula would be too large ({knoten} nodes, limit {grenze})."))} }
                },
                Eingesetzt::ProbeGescheitert => rsx! {
                    p { class: "leise", {t!("Die eingesetzte Formel besteht die Probe am Arbeitspunkt nicht.", "The substituted formula fails the check at the working point.")} }
                },
            }
            h3 { {t!("Schritte", "Steps")} }
            ol { class: "schritte",
                for (i, s) in gang.schritte.eintraege().iter().enumerate() {
                    li { key: "{i}",
                        match s {
                            Schritt::Formel { groesse, wert: x, block, formel, gueltigkeit } => rsx! {
                                span { class: "formel", "{groesse} = {formel}" }
                                span { class: "wert", " = {wert(groesse, *x)}" }
                                span { class: "leise", " ({block}{gilt_klammer(gueltigkeit)})" }
                            },
                            Schritt::Numerisch { groesse, wert: x, block, grund: g } => rsx! {
                                span { class: "formel", "{groesse}" }
                                span { class: "wert", " = {wert(groesse, *x)}" }
                                span { class: "leise", {t!(format!(" numerisch aus {block}: {}", grund(*g)), format!(" numerically from {block}: {}", grund(*g)))} }
                            },
                            Schritt::Gemeinsam { paare } => rsx! {
                                span { class: "leise", {t!("gemeinsam gelöst: ", "solved together: ")} }
                                {paare.iter().map(|p| format!("{} = {} ({})", p.groesse, wert(&p.groesse, p.wert), p.block)).collect::<Vec<_>>().join("; ")}
                            },
                        }
                    }
                }
            }
            if gang.schritte.weggelassen() > 0 {
                p { class: "rest", {t!(format!("{} weitere Schritte", gang.schritte.weggelassen()), format!("{} more steps", gang.schritte.weggelassen()))} }
            }
        }
    }
}

/// Gültigkeit als Zusatz in Klammern (mit Komma davor), leer wenn überall.
fn gilt_klammer(g: &Gueltigkeit) -> String {
    let t = gilt(g);
    if t.is_empty() { t } else { format!(", {t}") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{Einfluss, GroesseName, Liste, Richtung, Term, Wertart};

    #[test]
    fn potenzgesetz_als_text() {
        let n = Naeherung {
            z0: 2.0,
            wertart: Wertart::Positiv,
            terme: Liste::aus([
                Term {
                    groesse: GroesseName::neu("S"),
                    x0: 50e3,
                    einfluss: Einfluss {
                        form: Wirkform::Exponent,
                        wert: 0.5,
                        richtung: Richtung::Steigt,
                    },
                },
                Term {
                    groesse: GroesseName::neu("T"),
                    x0: 20.0,
                    einfluss: Einfluss {
                        form: Wirkform::RelativJeEinheit,
                        wert: -0.01,
                        richtung: Richtung::Faellt,
                    },
                },
            ]),
        };
        let t = potenzgesetz("b", &n);
        assert!(t.starts_with("b ≈ 2"), "{t}");
        assert!(t.contains("(S/"), "{t}");
        assert!(t.contains("exp("), "{t}");
    }
}
