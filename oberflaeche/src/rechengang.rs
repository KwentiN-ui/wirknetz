//! Rechengang einer gesuchten Größe unter ihrer Tabelle: die Schritte ihres Wegs als
//! Formeln oder Sätze, die eingesetzte Formel und die Näherung am Arbeitspunkt.
//! Zugeklappt, bis jemand ihn öffnet; offen steht er im Abfrageteil (`gang=sigH1`).

use std::fmt::Write as _;

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Blockkennung, Eingesetzt, Formel, FormelStueck, Frage, FrageFehler, GANG_SCHLUESSEL,
    GroesseName, Grund, Gueltigkeit, ModellName, Naeherung, RechengangAnfrage, RechengangAntwort,
    Schritt, Term, VerlaufWahl, Verzeichnis, Wertart, Wirkform,
};

use crate::api;
use crate::format::knapp;
use crate::teile::{FehlerMeldung, Meldung, MeldungArt, blockname, groessenname, mit_einheit};
use crate::verlauf::adresse_mit;

/// Höchstzahl der Terme in der Zeile der Näherung.
const TERME_GEZEIGT: usize = 6;

/// Satz zu einer Formel, die nur auf dem Ast des Orts gilt.
const AST: &str = "gilt auf dem Ast dieses Arbeitspunkts";

type Gaenge = Vec<(
    GroesseName,
    Result<Result<RechengangAntwort, FrageFehler>, ServerFnError>,
)>;

/// Die offenen Rechengänge der Adresse und ihre Antworten; die Arbeitsseite stellt sie
/// bereit. Gerechnet wird nur, was offen ist.
#[derive(Clone, Copy)]
pub(crate) struct GangStand {
    offen: Memo<Vec<String>>,
    ergebnis: Resource<Gaenge>,
}

impl GangStand {
    pub(crate) fn neu(frage: Memo<Frage>, abfrage: Memo<ParamsMap>) -> Self {
        let offen =
            Memo::new(move |_| abfrage.with(|q| q.get_all(GANG_SCHLUESSEL).unwrap_or_default()));
        let ergebnis = Resource::new(
            move || (frage.get(), offen.get()),
            |(f, offen)| async move {
                let mut gaenge = Vec::new();
                if f.sucht_etwas() {
                    for ziel in offen {
                        let ziel = GroesseName::neu(ziel);
                        let r = api::rechengang_rechnen(RechengangAnfrage {
                            frage: f.clone(),
                            ziel: ziel.clone(),
                        })
                        .await;
                        gaenge.push((ziel, r));
                    }
                }
                gaenge
            },
        );
        Self { offen, ergebnis }
    }
}

/// Adresse mit geöffnetem oder geschlossenem Rechengang von `ziel`, sonst unverändert.
fn adresse_gang(modell: &ModellName, abfrage: &ParamsMap, ziel: &GroesseName, auf: bool) -> String {
    let mut neu = abfrage.clone();
    let mut offen = neu.get_all(GANG_SCHLUESSEL).unwrap_or_default();
    offen.retain(|z| z != ziel.als_str());
    if auf {
        offen.push(ziel.als_str().to_owned());
    }
    neu.remove(GANG_SCHLUESSEL);
    for z in offen {
        neu.insert(GANG_SCHLUESSEL, z);
    }
    format!(
        "{}{}",
        crate::werkbank::modell_pfad(modell),
        neu.to_query_string()
    )
}

/// Der aufklappbare Rechengang unter der Tabelle einer gesuchten Größe.
#[component]
pub(crate) fn RechengangBereich(modell: ModellName, gesucht: GroesseName) -> impl IntoView {
    let stand = use_context::<GangStand>();
    let abfrage = use_query_map();
    let navigate = use_navigate();
    let ziel = gesucht.clone();
    let ist_offen = Memo::new(move |_| {
        stand.is_some_and(|s| s.offen.with(|o| o.iter().any(|z| z == ziel.als_str())))
    });
    let modell_t = modell.clone();
    let ziel_t = gesucht.clone();
    let umschalten = move |ev: leptos::ev::Event| {
        let auf = event_target::<web_sys::HtmlDetailsElement>(&ev).open();
        if auf == ist_offen.get_untracked() {
            return;
        }
        let adresse = abfrage.with_untracked(|q| adresse_gang(&modell_t, q, &ziel_t, auf));
        navigate(
            &adresse,
            NavigateOptions {
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    };
    view! {
        <details class="rechengang" open=move || ist_offen.get() on:toggle=umschalten>
            <summary>{format!("Rechengang von {gesucht}")}</summary>
            {move || {
                let stand = stand?;
                ist_offen.get().then(|| {
                    let gesucht = gesucht.clone();
                    let modell = modell.clone();
                    view! {
                        <Transition fallback=|| view! { <p>"Rechne den Rechengang …"</p> }>
                            {move || {
                                let gesucht = gesucht.clone();
                                let modell = modell.clone();
                                Suspend::new(async move {
                                    let gaenge = stand.ergebnis.await;
                                    match gaenge.into_iter().find(|(z, _)| *z == gesucht).map(|(_, r)| r) {
                                        None => ().into_any(),
                                        Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                                        Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                                        Some(Ok(Ok(g))) => inhalt(&g, &modell),
                                    }
                                })
                            }}
                        </Transition>
                    }
                })
            }}
        </details>
    }
}

/// Schritte, eingesetzte Formel, Näherung, Text zum Kopieren.
fn inhalt(g: &RechengangAntwort, modell: &ModellName) -> AnyView {
    let v = &g.verzeichnis;
    let zeilen = g
        .schritte
        .eintraege()
        .iter()
        .map(|s| schritt_zeile(s, v))
        .collect_view();
    let mehr = g.schritte.gesamt() - g.schritte.eintraege().len();
    let text = als_text(g);
    let kopieren = {
        let text = text.clone();
        move |_| crate::arbeit::in_zwischenablage(&text)
    };
    view! {
        <p class="gang-legende">
            "Größen: " <span class="bekannt">"bekannt"</span> ", "
            <span class="berechnet">"aus einem früheren Schritt"</span>
            " " <button class="kopieren" on:click=kopieren>"Als Text kopieren"</button>
        </p>
        <div class="gang-rahmen"><table class="gang">
            <tbody>{zeilen}</tbody>
        </table></div>
        {(mehr > 0).then(|| view! { <p class="rest">{format!("… und {mehr} weitere Schritte")}</p> })}
        <p class="eingesetzt">{eingesetzt(g)}</p>
        {naeherung(g, modell)}
        <pre class="gang-text" hidden>{text}</pre>
    }
    .into_any()
}

fn einheit<'v>(v: &'v Verzeichnis, name: &GroesseName) -> &'v str {
    v.groesse(name).map_or("", |g| g.einheit.as_str())
}

fn wert_mit_einheit(v: &Verzeichnis, name: &GroesseName, wert: f64) -> String {
    mit_einheit(
        crate::teile::gezeigt(wert, v.groesse(name)),
        einheit(v, name),
    )
}

fn block(k: &Blockkennung, v: &Verzeichnis) -> AnyView {
    blockname(k, v.block(k.name()).map(|b| &b.herkunft)).into_any()
}

/// Eine Formel mit abgesetzten Größen.
fn formel_ansicht(f: &Formel, v: &Verzeichnis) -> AnyView {
    f.stuecke
        .iter()
        .map(|s| match s {
            FormelStueck::Text(t) => t.clone().into_any(),
            FormelStueck::Bekannt(g) => {
                view! { <span class="bekannt" title="bekannt">{groessenname(g, v)}</span> }
                    .into_any()
            }
            FormelStueck::Berechnet(g) => view! {
                <span class="berechnet" title="aus einem früheren Schritt">{groessenname(g, v)}</span>
            }
            .into_any(),
        })
        .collect_view()
        .into_any()
}

fn schritt_zeile(s: &Schritt, v: &Verzeichnis) -> AnyView {
    match s {
        Schritt::Formel {
            groesse,
            wert,
            block: b,
            formel,
            gueltigkeit,
        } => view! {
            <tr>
                <td class="name">{groessenname(groesse, v)}</td>
                <td class="formel">
                    "= " {formel_ansicht(formel, v)}
                    {gilt(gueltigkeit).map(|t| view! { <span class="ast">{t}</span> })}
                </td>
                <td class="zahl">
                    {wert_mit_einheit(v, groesse, *wert)}
                    <span class="block">{block(b, v)}</span>
                </td>
            </tr>
        }
        .into_any(),
        Schritt::Numerisch {
            groesse,
            wert,
            block: b,
            grund,
        } => view! {
            <tr class="numerisch">
                <td class="name">{groessenname(groesse, v)}</td>
                <td class="formel">{numerisch_satz(groesse, b, *grund)}</td>
                <td class="zahl">
                    {wert_mit_einheit(v, groesse, *wert)}
                    <span class="block">{block(b, v)}</span>
                </td>
            </tr>
        }
        .into_any(),
        Schritt::Gemeinsam { paare } => {
            let namen = paare
                .iter()
                .map(|p| p.groesse.to_string())
                .collect::<Vec<_>>();
            let werte = paare
                .iter()
                .map(|p| {
                    format!(
                        "{} = {}",
                        p.groesse,
                        wert_mit_einheit(v, &p.groesse, p.wert)
                    )
                })
                .collect::<Vec<_>>();
            view! {
                <tr class="numerisch">
                    <td class="name">{namen.join(", ")}</td>
                    <td class="formel">{gemeinsam_satz(s)}</td>
                    <td class="zahl">{werte.join(", ")}</td>
                </tr>
            }
            .into_any()
        }
    }
}

/// Satz zur Gültigkeit einer Formel; keiner, wenn sie allgemein gilt.
fn gilt(g: &Gueltigkeit) -> Option<String> {
    match g {
        Gueltigkeit::Allgemein => None,
        Gueltigkeit::AstDesOrts => Some(AST.to_owned()),
        Gueltigkeit::NaheBezug {
            bezug,
            faelle,
            segmente,
            ast_des_orts,
        } => {
            let um = bezug
                .as_ref()
                .map_or_else(String::new, |p| format!(" (Punkt {p})"));
            let mehr = gilt(&Gueltigkeit::ImFall {
                faelle: faelle.clone(),
                segmente: segmente.clone(),
                ast_des_orts: *ast_des_orts,
            })
            .filter(|_| !faelle.is_empty() || !segmente.is_empty());
            let ast = if *ast_des_orts && mehr.is_none() {
                " und nur auf dem Ast dieses Arbeitspunkts"
            } else {
                ""
            };
            Some(match mehr {
                Some(m) => format!("gilt nahe dem Bezug{um}, {}", m.trim_start_matches("gilt ")),
                None => format!("gilt nahe dem Bezug{um}{ast}"),
            })
        }
        Gueltigkeit::ImFall {
            faelle,
            segmente,
            ast_des_orts,
        } => {
            let teile: Vec<String> = faelle
                .iter()
                .map(|w| format!("im Fall {} von {}", w.fall, w.block.name()))
                .chain(segmente.iter().map(|w| {
                    format!(
                        "im Segment {} bis {} von {}",
                        knapp(w.von),
                        knapp(w.bis),
                        w.block.name()
                    )
                }))
                .collect();
            let ast = if *ast_des_orts {
                " und nur auf dem Ast dieses Arbeitspunkts"
            } else {
                ""
            };
            Some(format!("gilt {}{ast}", teile.join(", ")))
        }
        Gueltigkeit::FuerDieWahl { wahlen, dazu } => {
            let wahl = wahlen
                .iter()
                .map(|w| format!("{} von {}", w.zeile, w.auswahl))
                .collect::<Vec<_>>()
                .join(" und ");
            let satz = format!("gilt für die Wahl {wahl}");
            Some(match gilt(dazu) {
                Some(mehr) => format!("{satz}, {}", mehr.trim_start_matches("gilt ")),
                None => satz,
            })
        }
    }
}

fn mal(anzahl: usize) -> String {
    match anzahl {
        0 => "nicht".to_owned(),
        2 => "zweimal".to_owned(),
        3 => "dreimal".to_owned(),
        4 => "viermal".to_owned(),
        n => format!("{n}-mal"),
    }
}

/// Satz zu einem numerisch gelösten Schritt, etwa „numerisch aus Block Verschiebungssumme,
/// weil atw dort zweimal vorkommt“.
fn numerisch_satz(groesse: &GroesseName, block: &Blockkennung, grund: Grund) -> String {
    let weil = match grund {
        Grund::Mehrfach { anzahl } => format!("weil {groesse} dort {} vorkommt", mal(anzahl)),
        Grund::AndererAst => "weil die Umkehrung nur den Hauptwert gibt und der gelöste Wert auf \
                              einem anderen Ast liegt"
            .to_owned(),
        Grund::ProbeGescheitert => {
            "weil die umgestellte Formel am Arbeitspunkt nicht den gelösten Wert ergibt".to_owned()
        }
        Grund::Knick => {
            format!("weil {groesse} dort in min, max oder abs steht, die nicht umgestellt werden")
        }
        Grund::KeineGleichung => "weil der Block keine Gleichung ist".to_owned(),
        Grund::Intern => "weil das Umstellen intern scheiterte".to_owned(),
    };
    format!("numerisch aus Block {}, {weil}", block.name())
}

fn gemeinsam_satz(s: &Schritt) -> String {
    let Schritt::Gemeinsam { paare } = s else {
        return String::new();
    };
    let bloecke = paare
        .iter()
        .map(|p| p.block.name().to_string())
        .collect::<Vec<_>>();
    format!("gemeinsam numerisch aus den Blöcken {}", bloecke.join(", "))
}

/// Satz eines Schritts als eine Zeile Text.
fn schritt_text(s: &Schritt, v: &Verzeichnis) -> String {
    match s {
        Schritt::Formel {
            groesse,
            wert,
            formel,
            gueltigkeit,
            ..
        } => {
            let ast = gilt(gueltigkeit).map_or_else(String::new, |t| format!(", {t}"));
            format!(
                "{groesse} = {formel}   ({}{ast})",
                wert_mit_einheit(v, groesse, *wert)
            )
        }
        Schritt::Numerisch {
            groesse,
            wert,
            block,
            grund,
        } => format!(
            "{groesse}: {}   ({})",
            numerisch_satz(groesse, block, *grund),
            wert_mit_einheit(v, groesse, *wert)
        ),
        Schritt::Gemeinsam { paare } => {
            let namen = paare
                .iter()
                .map(|p| p.groesse.to_string())
                .collect::<Vec<_>>();
            format!("{}: {}", namen.join(", "), gemeinsam_satz(s))
        }
    }
}

/// Satz zur eingesetzten Formel.
fn eingesetzt_text(g: &RechengangAntwort) -> String {
    let ziel = &g.ziel;
    match &g.eingesetzt {
        Eingesetzt::Geschlossen {
            formel,
            gueltigkeit,
        } => {
            let ast = gilt(gueltigkeit).map_or_else(String::new, |t| format!(" ({t})"));
            format!("Eingesetzt: {ziel} = {formel}{ast}")
        }
        Eingesetzt::NichtGeschlossen { schritt } => {
            let namen = match schritt {
                Schritt::Formel { groesse, .. } | Schritt::Numerisch { groesse, .. } => {
                    groesse.to_string()
                }
                Schritt::Gemeinsam { paare } => paare
                    .iter()
                    .map(|p| p.groesse.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            format!(
                "Keine eingesetzte Formel: Der Weg ist nicht geschlossen, {namen} wird numerisch \
                 gelöst."
            )
        }
        Eingesetzt::ZuGross { knoten, grenze } => format!(
            "Keine eingesetzte Formel: Sie wäre zu groß ({knoten} Knoten, Grenze {grenze})."
        ),
        Eingesetzt::ProbeGescheitert => "Keine eingesetzte Formel: Sie ergibt am Arbeitspunkt \
                                         nicht den gelösten Wert (Rundung über viele Schritte)."
            .to_owned(),
    }
}

fn eingesetzt(g: &RechengangAntwort) -> AnyView {
    match &g.eingesetzt {
        Eingesetzt::Geschlossen {
            formel,
            gueltigkeit,
        } => view! {
            "Eingesetzt: " <span class="name">{groessenname(&g.ziel, &g.verzeichnis)}</span>
            " = " {formel_ansicht(formel, &g.verzeichnis)}
            {gilt(gueltigkeit).map(|t| view! { <span class="ast">{t}</span> })}
        }
        .into_any(),
        Eingesetzt::NichtGeschlossen { .. }
        | Eingesetzt::ZuGross { .. }
        | Eingesetzt::ProbeGescheitert => eingesetzt_text(g).into_any(),
    }
}

/// `x − x0`, mit `+` bei negativem `x0`.
fn differenz(x: &GroesseName, x0: f64) -> String {
    if x0 < 0.0 {
        format!("({x} + {})", knapp(-x0))
    } else {
        format!("({x} − {})", knapp(x0))
    }
}

/// Ein Term der Näherung in ihrer Form.
fn term_text(t: &Term) -> String {
    let (x, x0, w) = (&t.groesse, t.x0, t.einfluss.wert);
    match t.einfluss.form {
        Wirkform::Exponent => format!("({x}/{})^{}", knapp(x0), knapp(w)),
        Wirkform::RelativJeEinheit => format!("exp({}·{})", knapp(w), differenz(x, x0)),
        Wirkform::EinheitenJeRelativ => format!("{}·ln({x}/{})", knapp(w), knapp(x0)),
        Wirkform::Steigung => format!("{}·{}", knapp(w), differenz(x, x0)),
    }
}

/// Zeile der Näherung, etwa `sigH1 ≈ 1305 MPa · (a/0.125)^-1.95 · …`.
fn naeherung_text(g: &RechengangAntwort) -> String {
    let n: &Naeherung = &g.naeherung;
    let z0 = {
        let info = g.verzeichnis.groesse(&g.ziel);
        let wert = knapp(crate::teile::gezeigt(n.z0, info));
        match info.map(|i| i.einheit.as_str()) {
            None | Some("" | "1") => wert,
            Some(e) => format!("{wert} {e}"),
        }
    };
    let terme = n.terme.eintraege();
    let gezeigt: Vec<String> = terme.iter().take(TERME_GEZEIGT).map(term_text).collect();
    let mut zeile = match n.wertart {
        Wertart::Positiv => {
            let mut z = format!("{} ≈ {z0}", g.ziel);
            for t in &gezeigt {
                z.push_str(" · ");
                z.push_str(t);
            }
            z
        }
        Wertart::MitVorzeichen => {
            let mut z = format!("{} ≈ {z0}", g.ziel);
            for t in &gezeigt {
                match t.strip_prefix('-') {
                    Some(rest) => {
                        let _ = write!(z, " − {rest}");
                    }
                    None => {
                        let _ = write!(z, " + {t}");
                    }
                }
            }
            z
        }
    };
    let weitere = n.terme.gesamt().saturating_sub(gezeigt.len());
    if weitere > 0 {
        let _ = write!(zeile, " … und {weitere} weitere");
    }
    zeile
}

fn naeherung(g: &RechengangAntwort, modell: &ModellName) -> impl IntoView + use<> {
    let abfrage = use_query_map();
    let staerkste = g.naeherung.terme.eintraege().first().map(|t| VerlaufWahl {
        gesucht: g.ziel.clone(),
        ueber: t.groesse.clone(),
    });
    let modell = modell.clone();
    view! {
        <p class="naeherung"><code>{naeherung_text(g)}</code></p>
        <p class="rest">
            "Die Näherung gilt nur nahe am Arbeitspunkt."
            {staerkste.map(|w| {
                let text = format!("Verlauf über {}", w.ueber);
                let ziel = move || adresse_mit(&modell, &abfrage.get(), Some(&w));
                view! { " Wie weit sie trägt, zeigt der " <a href=ziel>{text}</a> "." }
            })}
        </p>
    }
}

/// Der Rechengang als Text, eine Zeile je Schritt, dazu eingesetzte Formel und Näherung.
fn als_text(g: &RechengangAntwort) -> String {
    let mut zeilen: Vec<String> = g
        .schritte
        .eintraege()
        .iter()
        .map(|s| schritt_text(s, &g.verzeichnis))
        .collect();
    let mehr = g.schritte.gesamt() - g.schritte.eintraege().len();
    if mehr > 0 {
        zeilen.push(format!("… und {mehr} weitere Schritte"));
    }
    zeilen.push(eingesetzt_text(g));
    zeilen.push(naeherung_text(g));
    zeilen.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{Einfluss, Richtung};

    fn term(x: &str, x0: f64, form: Wirkform, wert: f64) -> Term {
        Term {
            groesse: GroesseName::neu(x),
            x0,
            einfluss: Einfluss {
                form,
                wert,
                richtung: Richtung::Steigt,
            },
        }
    }

    #[test]
    fn terme_in_ihrer_form() {
        assert_eq!(
            term_text(&term("a", 0.125, Wirkform::Exponent, -1.95)),
            "(a/0.125)^-1.95"
        );
        assert_eq!(
            term_text(&term("x", -0.3, Wirkform::Steigung, 2.0)),
            "2·(x + 0.3)"
        );
        assert_eq!(
            term_text(&term("a", 0.125, Wirkform::EinheitenJeRelativ, 0.45)),
            "0.45·ln(a/0.125)"
        );
    }

    #[test]
    fn knappe_zahlen() {
        assert_eq!(knapp(2.0), "2");
        assert_eq!(knapp(0.01), "0.01");
        assert_eq!(knapp(210e9), "210e9");
        assert_eq!(knapp(-1.95), "-1.95");
    }

    #[test]
    fn gang_in_der_adresse() {
        let mut q = ParamsMap::new();
        q.insert("gesucht", "x".to_owned());
        let m = ModellName::neu("m");
        let auf = adresse_gang(&m, &q, &GroesseName::neu("x"), true);
        assert!(auf.contains("gang=x"), "{auf}");
        let mut q2 = q.clone();
        q2.insert(GANG_SCHLUESSEL, "x".to_owned());
        let zu = adresse_gang(&m, &q2, &GroesseName::neu("x"), false);
        assert!(!zu.contains("gang="), "{zu}");
    }
}
