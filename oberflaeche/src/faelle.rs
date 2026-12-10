//! Abschnitt „Fälle“ der Antwort: je Fallblock der aktive Fall mit den geprüften Vergleichen,
//! je Kennlinie das aktive Segment. Eine Fallgrenze sieht aus wie die Grenze eines
//! Nachweises, nur dass dahinter eine andere Gleichung gilt statt einer Verletzung.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use protokoll::{
    Abstand, Antwort, Bedingung, Bewertung, BlockInfo, Blockinhalt, Blockkennung, FALL_SCHLUESSEL,
    FallName, Fallpruefung, Fallstand, GroesseName, KennlinieInfo, ModellName, NachweisStand,
    Segmentstand, StuetzpunktAnfrage, StufenInfo, Verzeichnis, Zustand,
};

use crate::api;
use crate::format::{faktor, knapp, kurz, zahl};
use crate::teile::{FehlerMeldung, Meldung, MeldungArt, Rest, blockname, groessenname};

/// Fallblöcke, deren aktiver Fall bei der letzten Antwort des Erkundens wechselte; ihre
/// Zeile wird kurz hervorgehoben.
#[derive(Clone, Copy)]
pub(crate) struct Fallwechsel(pub(crate) RwSignal<Vec<Blockkennung>>);

/// Fallblöcke, deren aktiver Fall von `vorher` zu `jetzt` wechselte.
#[must_use]
pub(crate) fn gewechselt(vorher: &Antwort, jetzt: &Antwort) -> Vec<Blockkennung> {
    jetzt
        .faelle
        .eintraege()
        .iter()
        .filter(|f| {
            vorher
                .faelle
                .eintraege()
                .iter()
                .any(|v| v.block == f.block && v.aktiv != f.aktiv)
        })
        .map(|f| f.block.clone())
        .collect()
}

/// Was das Überschreiten der Grenze eines geprüften Vergleichs bewirkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Folge<'a> {
    /// Der Vergleich gehört zum aktiven Fall: dieser endet.
    Endet(&'a FallName),
    /// Der Vergleich ist der einzige nicht erfüllte eines früheren Falls: dieser wird aktiv.
    Zu(&'a FallName),
    /// Einer von mehreren nicht erfüllten Vergleichen eines früheren Falls: allein wechselt
    /// nichts.
    Teil(&'a FallName),
}

fn erfuellt(p: &Fallpruefung) -> Option<bool> {
    match &p.stand {
        NachweisStand::Bewertet(b) => Some(b.zustand() == Zustand::Erfuellt),
        NachweisStand::NichtBewertbar { .. } => None,
    }
}

/// Folge jeder Prüfung eines Fallstands.
fn folgen(f: &Fallstand) -> Vec<(&Fallpruefung, Folge<'_>)> {
    let alle = f.pruefungen.eintraege();
    alle.iter()
        .map(|p| {
            let folge = if p.fall == f.aktiv {
                Folge::Endet(&p.fall)
            } else {
                let offen = alle
                    .iter()
                    .filter(|q| q.fall == p.fall && erfuellt(q) != Some(true))
                    .count();
                if offen == 1 {
                    Folge::Zu(&p.fall)
                } else {
                    Folge::Teil(&p.fall)
                }
            };
            (p, folge)
        })
        .collect()
}

/// Satz zu einem Grenzabstand eines Vergleichs, keiner ohne Einfluss oder bei „fern“.
fn wechselsatz(bekannt: &GroesseName, folge: Folge<'_>, abstand: Abstand) -> Option<String> {
    let bei = match abstand {
        Abstand::Faktor(f) => t!(
            format!("bei {bekannt} mal {}", faktor(f)),
            format!("at {bekannt} times {}", faktor(f))
        ),
        Abstand::Wert(x) => t!(
            format!("bei {bekannt} = {}", kurz(x)),
            format!("at {bekannt} = {}", kurz(x))
        ),
        Abstand::Fern | Abstand::KeinEinfluss => return None,
    };
    Some(match folge {
        Folge::Endet(fall) => t!(
            format!("„{fall}“ endet {bei} (erste Näherung)"),
            format!("“{fall}” ends {bei} (first approximation)")
        ),
        Folge::Zu(fall) => t!(
            format!("Wechsel zu „{fall}“ {bei} (erste Näherung)"),
            format!("switch to “{fall}” {bei} (first approximation)")
        ),
        Folge::Teil(fall) => {
            t!(
                format!("Vergleich von „{fall}“ trifft zu {bei}; der Fall braucht noch weitere"),
                format!("comparison of “{fall}” holds {bei}; the case needs further ones")
            )
        }
    })
}

/// Nächster Fallwechsel über eine bekannte Größe: Abstand (Faktor oder Wert) und ein Satz
/// für den Titel der Marke am Schieber.
#[must_use]
pub(crate) fn naechster_wechsel(
    antwort: &Antwort,
    groesse: &GroesseName,
) -> Option<(Abstand, String)> {
    let mut bester: Option<(f64, Abstand, String)> = None;
    for f in antwort.faelle.eintraege() {
        for (p, folge) in folgen(f) {
            if matches!(folge, Folge::Teil(_)) {
                continue;
            }
            let NachweisStand::Bewertet(b) = &p.stand else {
                continue;
            };
            for a in b
                .abstaende()
                .eintraege()
                .iter()
                .filter(|a| &a.bekannt == groesse)
            {
                let mass = match a.abstand {
                    Abstand::Faktor(x) if x > 0.0 => x.ln().abs(),
                    // Werte untereinander vergleichbar: Abstand in Einheiten der Größe.
                    Abstand::Wert(x) => x.abs(),
                    Abstand::Faktor(_) | Abstand::Fern | Abstand::KeinEinfluss => continue,
                };
                let Some(satz) = wechselsatz(groesse, folge, a.abstand) else {
                    continue;
                };
                if bester.as_ref().is_none_or(|(m, ..)| mass < *m) {
                    bester = Some((mass, a.abstand, format!("{}: {satz}", f.block)));
                }
            }
        }
    }
    bester.map(|(_, a, s)| (a, s))
}

fn adresse_fall(modell: &ModellName, abfrage: &ParamsMap, block: &str, auf: bool) -> String {
    let mut neu = abfrage.clone();
    let mut offen = neu.get_all(FALL_SCHLUESSEL).unwrap_or_default();
    offen.retain(|b| b != block);
    if auf {
        offen.push(block.to_owned());
    }
    neu.remove(FALL_SCHLUESSEL);
    for b in offen {
        neu.insert(FALL_SCHLUESSEL, b);
    }
    format!(
        "{}{}",
        crate::werkbank::modell_pfad(modell),
        neu.to_query_string()
    )
}

/// Der Abschnitt „Fälle“; nichts, wenn der Ausschnitt weder Fallblock noch Kennlinie hat.
pub(crate) fn faelle_abschnitt(antwort: &Antwort) -> Option<AnyView> {
    if antwort.faelle.gesamt() == 0 && antwort.segmente.gesamt() == 0 {
        return None;
    }
    let ueberschrift = match (antwort.faelle.gesamt() > 0, antwort.segmente.gesamt() > 0) {
        (true, true) => t!("Fälle und Kennlinien", "Cases and curves"),
        (false, true) => t!("Kennlinien", "Curves"),
        (_, false) => t!("Fälle", "Cases"),
    };
    let v = &antwort.verzeichnis;
    let zeilen = antwort
        .faelle
        .eintraege()
        .iter()
        .map(|f| fallzeile(&antwort.modell, f, v))
        .collect_view();
    let segmente = antwort
        .segmente
        .eintraege()
        .iter()
        .map(|s| segmentzeile(&antwort.modell, s, v))
        .collect_view();
    Some(
        view! {
            <h3>{ueberschrift}</h3>
            <div class="faelle">
                {zeilen}
                <Rest gezeigt=antwort.faelle.eintraege().len() gesamt=antwort.faelle.gesamt()/>
                {segmente}
                <Rest gezeigt=antwort.segmente.eintraege().len() gesamt=antwort.segmente.gesamt()/>
            </div>
        }
        .into_any(),
    )
}

fn fallzeile(modell: &ModellName, f: &Fallstand, v: &Verzeichnis) -> AnyView {
    let abfrage = use_query_map();
    let navigate = use_navigate();
    let wechsel = use_context::<Fallwechsel>();
    let name = f.block.name().als_str().to_owned();
    let ist_offen = {
        let name = name.clone();
        Memo::new(move |_| {
            abfrage.with(|q| {
                q.get_all(FALL_SCHLUESSEL)
                    .unwrap_or_default()
                    .contains(&name)
            })
        })
    };
    let modell = modell.clone();
    let umschalten = move |ev: leptos::ev::Event| {
        let auf = event_target::<web_sys::HtmlDetailsElement>(&ev).open();
        if auf == ist_offen.get_untracked() {
            return;
        }
        let adresse = abfrage.with_untracked(|q| adresse_fall(&modell, q, &name, auf));
        navigate(
            &adresse,
            NavigateOptions {
                scroll: false,
                ..NavigateOptions::default()
            },
        );
    };
    let block = f.block.clone();
    let hervor = move || wechsel.is_some_and(|w| w.0.with(|b| b.contains(&block)));
    let info = v.block(f.block.name());
    let kopf = view! {
        {blockname(&f.block, info.map(|b| &b.herkunft))}
        ": "
        <span class="aktiv">{f.aktiv.to_string()}</span>
        ", "
        <code>{f.gleichung.clone()}</code>
    };
    let liste = info.map(|b| faelle_liste(b, &f.aktiv));
    let pruefungen = pruefungstabelle(f);
    view! {
        <details class="fall" class:gewechselt=hervor open=move || ist_offen.get() on:toggle=umschalten>
            <summary>{kopf}</summary>
            {liste}
            {pruefungen}
        </details>
    }
    .into_any()
}

/// Die Fälle eines Fallblocks untereinander, der aktive hervorgehoben.
pub(crate) fn faelle_liste(info: &BlockInfo, aktiv: &FallName) -> Option<AnyView> {
    let Blockinhalt::Faelle { faelle, stufen } = &info.inhalt else {
        return None;
    };
    if let Some(t) = stufen {
        // Bei `je Auswahl` gehört die Spalte zur Wahl, die der aktive Fall prüft.
        let spalte = faelle
            .eintraege()
            .iter()
            .find(|f| &f.name == aktiv)
            .and_then(|f| match &f.bedingung {
                Bedingung::Wenn { ist, .. } => ist
                    .iter()
                    .find_map(|w| t.spalten.iter().position(|s| *s == w.zeile.als_str())),
                Bedingung::Sonst => None,
            });
        return Some(stufentabelle(t, aktiv, spalte));
    }
    let zeilen = faelle
        .eintraege()
        .iter()
        .map(|fall| {
            let ist = &fall.name == aktiv;
            let bedingung = match &fall.bedingung {
                Bedingung::Sonst => t!("sonst", "else").to_owned(),
                Bedingung::Wenn { vergleiche, ist } => t!(format!(
                    "wenn {}",
                    ist.iter()
                        .map(|w| t!(format!("{} ist {}", w.auswahl, w.zeile), format!("{} is {}", w.auswahl, w.zeile)))
                        .chain(vergleiche.iter().map(ToString::to_string))
                        .collect::<Vec<_>>()
                        .join(t!(" und ", " and "))
                ), format!(
                    "if {}",
                    ist.iter()
                        .map(|w| t!(format!("{} ist {}", w.auswahl, w.zeile), format!("{} is {}", w.auswahl, w.zeile)))
                        .chain(vergleiche.iter().map(ToString::to_string))
                        .collect::<Vec<_>>()
                        .join(t!(" und ", " and "))
                )),
            };
            view! {
                <li class:aktiv=ist title=bedingung>
                    <span class="fallname">{fall.name.to_string()}</span> ": " <code>{fall.gleichung.clone()}</code>
                </li>
            }
        })
        .collect_view();
    Some(
        view! {
            <ol class="faelle-liste">{zeilen}</ol>
            <Rest gezeigt=faelle.eintraege().len() gesamt=faelle.gesamt()/>
        }
        .into_any(),
    )
}

/// Eine Stufentabelle als kleine Tabelle: Grenze über der Größe, Wert der Zielgröße; die
/// Zeile des aktiven Falls hervorgehoben.
fn stufentabelle(t: &StufenInfo, aktiv: &FallName, spalte: Option<usize>) -> AnyView {
    let zeilen = t
        .zeilen
        .eintraege()
        .iter()
        .map(|z| {
            let ist = &z.fall == aktiv;
            let grenze = z
                .bis
                .map_or_else(|| t!("sonst", "else").to_owned(), |b| t!(format!("bis {}", knapp(b)), format!("up to {}", knapp(b))));
            let werte = z
                .werte
                .iter()
                .enumerate()
                .map(|(i, w)| {
                    let hier = spalte == Some(i);
                    view! { <td class="zahl" class:spalte=hier class:treffer=hier && ist><code>{w.clone()}</code></td> }
                })
                .collect_view();
            view! {
                <tr class:aktiv=ist>
                    <td>{grenze}</td>
                    {werte}
                </tr>
            }
        })
        .collect_view();
    // Ohne Spalten eine Spalte der Zielgröße; mit `je Auswahl` eine je Zeile der Auswahl.
    let kopf = if t.spalten.is_empty() {
        vec![t.ziel.to_string()]
    } else {
        t.spalten
            .iter()
            .map(|s| format!("{} {s}", t.ziel))
            .collect()
    }
    .into_iter()
    .enumerate()
    .map(|(i, k)| view! { <th class:spalte=spalte == Some(i)>{k}</th> })
    .collect_view();
    view! {
        <table class="stufen">
            <thead>
                <tr><th>{t.ueber.to_string()}</th>{kopf}</tr>
            </thead>
            <tbody>{zeilen}</tbody>
        </table>
        <Rest gezeigt=t.zeilen.eintraege().len() gesamt=t.zeilen.gesamt()/>
    }
    .into_any()
}

fn stand_text(p: &Fallpruefung) -> (String, String) {
    match &p.stand {
        NachweisStand::Bewertet(Bewertung::Auslastung(r)) => (
            t!(
                format!("Auslastung {}", zahl(r.auslastung)),
                format!("utilisation {}", zahl(r.auslastung))
            ),
            trifft(r.zustand).to_owned(),
        ),
        NachweisStand::Bewertet(Bewertung::Abstand(s)) => (
            t!(
                format!("Abstand {}", zahl(s.abstand)),
                format!("margin {}", zahl(s.abstand))
            ),
            trifft(s.zustand).to_owned(),
        ),
        NachweisStand::NichtBewertbar { text } => (
            text.clone(),
            t!("nicht bewertbar", "not assessable").to_owned(),
        ),
    }
}

fn trifft(z: Zustand) -> &'static str {
    match z {
        Zustand::Erfuellt => t!("trifft zu", "holds"),
        Zustand::Verletzt => t!("trifft nicht zu", "does not hold"),
    }
}

/// Grenzabstände je geprüftem Vergleich, die gezeigt werden.
const GEZEIGT: usize = 6;

/// Wie nah eine Grenze liegt: `|ln Faktor|` oder der Abstand des Werts; ohne Grenze `None`.
fn naehe(a: Abstand) -> Option<f64> {
    match a {
        Abstand::Faktor(f) if f > 0.0 => Some(f.ln().abs()),
        Abstand::Wert(x) => Some(x.abs()),
        Abstand::Faktor(_) | Abstand::Fern | Abstand::KeinEinfluss => None,
    }
}

/// Die geprüften Vergleiche wie Nachweise, nicht als Verletzung gefärbt.
fn pruefungstabelle(f: &Fallstand) -> AnyView {
    // Wahlen (`Auswahl ist Zeile`): geprüft ohne Abstand.
    let wahlen = f
        .wahlpruefungen
        .iter()
        .map(|w| {
            let text = if w.trifft_zu {
                t!("trifft zu", "holds")
            } else {
                t!("trifft nicht zu", "does not hold")
            };
            view! {
                <tr class="wahlpruefung">
                    <td class="fallname">{w.fall.to_string()}</td>
                    <td><code>{t!(format!("{} ist {}", w.wahl.auswahl, w.wahl.zeile), format!("{} is {}", w.wahl.auswahl, w.wahl.zeile))}</code></td>
                    <td class="zahl">{t!("Wahl", "Pick")}</td>
                    <td>{text}</td>
                    <td class="satz"></td>
                </tr>
            }
        })
        .collect_view();
    let zeilen = folgen(f)
        .into_iter()
        .map(|(p, folge)| {
            let (stand, zutreffen) = stand_text(p);
            // Die nächsten Grenzen zuerst, höchstens GEZEIGT; der Rest als Zahl.
            let mut naechste: Vec<(f64, String)> = match &p.stand {
                NachweisStand::Bewertet(b) => b
                    .abstaende()
                    .eintraege()
                    .iter()
                    .filter_map(|a| {
                        Some((
                            naehe(a.abstand)?,
                            wechselsatz(&a.bekannt, folge, a.abstand)?,
                        ))
                    })
                    .collect(),
                NachweisStand::NichtBewertbar { .. } => Vec::new(),
            };
            naechste.sort_by(|a, b| a.0.total_cmp(&b.0));
            let weitere = naechste.len().saturating_sub(GEZEIGT);
            let saetze = naechste
                .into_iter()
                .take(GEZEIGT)
                .map(|(_, s)| view! { <li>{s}</li> })
                .collect_view();
            let weitere = (weitere > 0)
                .then(|| view! { <li class="rest">{t!(format!("und {weitere} weitere"), format!("and {weitere} more"))}</li> });
            view! {
                <tr>
                    <td class="fallname">{p.fall.to_string()}</td>
                    <td><code>{p.vergleich.to_string()}</code></td>
                    <td class="zahl">{stand}</td>
                    <td>{zutreffen}</td>
                    <td class="satz"><ul class="wechsel">{saetze}{weitere}</ul></td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <table class="pruefungen">
            <thead><tr><th>{t!("Fall", "Case")}</th><th>{t!("Vergleich", "Comparison")}</th><th>{t!("Stand", "Status")}</th><th>""</th><th>{t!("Grenzabstände", "Limit margins")}</th></tr></thead>
            <tbody>{wahlen}{zeilen}</tbody>
        </table>
        <Rest gezeigt=f.pruefungen.eintraege().len() gesamt=f.pruefungen.gesamt()/>
    }
    .into_any()
}

fn segmentzeile(modell: &ModellName, s: &Segmentstand, v: &Verzeichnis) -> AnyView {
    let info = v.block(s.block.name());
    let skizze = info.and_then(|b| match &b.inhalt {
        Blockinhalt::Kennlinie(k) => Some(kennlinie_ansicht(
            modell,
            s.block.name().als_str().to_owned(),
            k,
            Some(s),
        )),
        Blockinhalt::Formel | Blockinhalt::Faelle { .. } | Blockinhalt::Katalogspalte { .. } => {
            None
        }
    });
    view! {
        <div class="segment">
            <p>
                {blockname(&s.block, info.map(|b| &b.herkunft))}
                {t!(": zwischen ", ": between ")} {groessenname(&s.x, v)} " = " {knapp(s.von.x)} {t!(" und ", " and ")} {knapp(s.bis.x)}
                <span class="rest">{t!(format!(" ({} = {} bis {})", s.y, knapp(s.von.y), knapp(s.bis.y)), format!(" ({} = {} to {})", s.y, knapp(s.von.y), knapp(s.bis.y)))}</span>
            </p>
            {skizze}
        </div>
    }
    .into_any()
}

/// Eine Kennlinie als Zeile: Bereich, Punktzahl, kleine Zeichnung (das aktive Segment
/// betont) und die Stützpunkte auf eigene Anfrage.
#[expect(clippy::too_many_lines, reason = "jeder Text steht zweisprachig da")]
pub(crate) fn kennlinie_ansicht(
    modell: &ModellName,
    block: String,
    k: &KennlinieInfo,
    segment: Option<&Segmentstand>,
) -> AnyView {
    const B: f64 = 160.0;
    const H: f64 = 40.0;
    let (x0, x1) = (k.bereich.unten, k.bereich.oben);
    let (y0, y1) = (k.wertebereich.unten, k.wertebereich.oben);
    let sx = move |x: f64| {
        if x1 > x0 {
            2.0 + (x - x0) / (x1 - x0) * (B - 4.0)
        } else {
            B / 2.0
        }
    };
    let sy = move |y: f64| {
        if y1 > y0 {
            H - 2.0 - (y - y0) / (y1 - y0) * (H - 4.0)
        } else {
            H / 2.0
        }
    };
    let punkte = k
        .skizze
        .iter()
        .map(|p| format!("{:.1},{:.1}", sx(p.x), sy(p.y)))
        .collect::<Vec<_>>()
        .join(" ");
    let aktiv = segment.map(|s| {
        view! {
            <line class="aktiv" x1=sx(s.von.x) y1=sy(s.von.y) x2=sx(s.bis.x) y2=sy(s.bis.y)/>
        }
    });
    let text = t!(
        format!(
            "{} über {} von {} bis {}, {} Stützpunkte",
            k.y,
            k.x,
            knapp(x0),
            knapp(x1),
            k.punkte
        ),
        format!(
            "{} over {} from {} to {}, {} support points",
            k.y,
            k.x,
            knapp(x0),
            knapp(x1),
            k.punkte
        )
    );
    let zeigen = RwSignal::new(false);
    let anfrage = StuetzpunktAnfrage {
        modell: modell.clone(),
        block: protokoll::BlockName::neu(block),
        ab: 0,
    };
    let punkte_liste = Resource::new(
        move || zeigen.get(),
        move |an| {
            let anfrage = anfrage.clone();
            async move {
                if an {
                    Some(api::stuetzpunkte_holen(anfrage).await)
                } else {
                    None
                }
            }
        },
    );
    view! {
        <div class="kennlinie">
            <svg class="skizze" width=B height=H viewBox=format!("0 0 {B} {H}") role="img" aria-label=text.clone()>
                <polyline points=punkte/>
                {aktiv}
            </svg>
            <span class="rest">{text}</span>
            " "
            <button type="button" on:click=move |_| zeigen.update(|z| *z = !*z)>
                {move || if zeigen.get() { t!("Stützpunkte verbergen", "Hide support points") } else { t!("Stützpunkte zeigen", "Show support points") }}
            </button>
            <Transition fallback=|| ()>
                {move || Suspend::new(async move {
                    match punkte_liste.await {
                        None => ().into_any(),
                        Some(Err(f)) => view! { <Meldung art=MeldungArt::Fehler text=f.to_string()/> }.into_any(),
                        Some(Ok(Err(f))) => view! { <FehlerMeldung fehler=f/> }.into_any(),
                        Some(Ok(Ok(liste))) => {
                            let punkte = liste
                                .eintraege()
                                .iter()
                                .map(|p| view! { <tr><td class="zahl">{zahl(p.x)}</td><td class="zahl">{zahl(p.y)}</td></tr> })
                                .collect_view();
                            let weitere = liste.weggelassen();
                            view! {
                                <table class="stuetzpunkte"><tbody>{punkte}</tbody></table>
                                {(weitere > 0).then(|| view! { <p class="rest">{t!(format!("und {weitere} weitere"), format!("and {weitere} more"))}</p> })}
                            }
                            .into_any()
                        }
                    }
                })}
            </Transition>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saetze_zum_wechsel() {
        let bw = GroesseName::neu("bw");
        let fall = FallName::neu("bis 100");
        assert_eq!(
            wechselsatz(&bw, Folge::Zu(&fall), Abstand::Faktor(2.3141)).as_deref(),
            Some("Wechsel zu „bis 100“ bei bw mal 2,314 (erste Näherung)")
        );
        assert_eq!(
            wechselsatz(&bw, Folge::Endet(&fall), Abstand::Wert(-0.5)).as_deref(),
            Some("„bis 100“ endet bei bw = -0,5 (erste Näherung)")
        );
        assert_eq!(wechselsatz(&bw, Folge::Zu(&fall), Abstand::Fern), None);
    }
}
