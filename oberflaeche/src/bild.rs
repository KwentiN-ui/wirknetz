//! Bausteine des Bilds, die die Ebene nutzt: gekürzte Namen, Umrisse der Blockformen, die
//! Legende der Formen und Auswahl oder Katalog als Knoten.

use leptos::prelude::*;
use protokoll::{BlockForm, Knoten, KnotenArt};

/// Längste Beschriftung in Zeichen; der volle Name steht im Titel des Knotens.
const BESCHRIFTUNG: usize = 18;

pub(crate) fn kurz(name: &str) -> String {
    kurz_auf(name, BESCHRIFTUNG)
}

/// Der Name, auf höchstens `zeichen` Zeichen gekürzt (mit `…`).
pub(crate) fn kurz_auf(name: &str, zeichen: usize) -> String {
    if name.chars().count() > zeichen {
        let mut k: String = name.chars().take(zeichen.saturating_sub(1)).collect();
        k.push('…');
        k
    } else {
        name.to_owned()
    }
}

/// Umriss eines Blocks nach seiner Form, mit der halben Breite `h`: Fallblock mit
/// abgeschrägten Ecken, Kennlinie mit runden Ecken und kleinem Knick, sonst ein Rechteck.
/// Gibt Klasse, Titel und Umriss.
pub(crate) fn blockform_breit(
    form: BlockForm,
    x: f64,
    y: f64,
    titel: String,
    h: f64,
) -> (&'static str, String, AnyView) {
    match form {
        BlockForm::Fallblock => (
            "fall",
            t!(
                format!("{titel} (Fallblock)"),
                format!("{titel} (case block)")
            ),
            view! {
                <polygon points=format!(
                    "{},{} {},{} {},{} {},{} {},{} {},{}",
                    x - h, y, x - h + 10.0, y - 14.0, x + h - 10.0, y - 14.0,
                    x + h, y, x + h - 10.0, y + 14.0, x - h + 10.0, y + 14.0
                )/>
            }
            .into_any(),
        ),
        BlockForm::Kennlinie => (
            "kennlinie",
            t!(format!("{titel} (Kennlinie)"), format!("{titel} (curve)")),
            view! {
                <rect x=x - h y=y - 14.0 width=2.0 * h height="28" rx="8"/>
                <polyline class="knick" points=format!(
                    "{},{} {},{} {},{}",
                    x - h + 4.0, y + 8.0, x - h + 10.0, y + 4.0, x - h + 16.0, y - 8.0
                )/>
            }
            .into_any(),
        ),
        // Unterhalb von Verlauf: eigene Zeichen; Waage und Abhängigkeit fehlen für Zahlen
        // und sind hervorgehoben (Klasse heben).
        BlockForm::Waage => (
            "waage heben",
            t!(
                format!("{titel} (Waage, fehlt für Zahlen)"),
                format!("{titel} (balance, missing for numbers)")
            ),
            view! {
                <rect x=x - h y=y - 14.0 width=2.0 * h height="28" rx="14"/>
                <line class="teiler" x1=x - h + 6.0 y1=y - 14.0 x2=x - h + 6.0 y2=y + 14.0/>
                <line class="teiler" x1=x + h - 6.0 y1=y - 14.0 x2=x + h - 6.0 y2=y + 14.0/>
            }
            .into_any(),
        ),
        BlockForm::Abhaengigkeit => (
            "abhaengig heben",
            t!(
                format!("{titel} (Abhängigkeit, fehlt für Zahlen)"),
                format!("{titel} (dependency, missing for numbers)")
            ),
            view! { <ellipse cx=x cy=y rx=h + 2.0 ry="16"/> }.into_any(),
        ),
        BlockForm::Staerke => (
            "staerke",
            t!(
                format!("{titel} (Stärke, Näherung um den Bezug)"),
                format!("{titel} (scaling, approximation around the reference)")
            ),
            view! {
                <rect x=x - h y=y - 14.0 width=2.0 * h height="28"/>
                <rect class="innen" x=x - h + 4.0 y=y - 10.0 width=2.0 * h - 8.0 height="20"/>
            }
            .into_any(),
        ),
        BlockForm::Gleichung | BlockForm::Ungleichung | BlockForm::Katalog => (
            "",
            titel,
            view! { <rect x=x - h y=y - 14.0 width=2.0 * h height="28"/> }.into_any(),
        ),
    }
}

/// Legende, sobald eine Form neben der Gleichung vorkommt; je Form ein Zeichen.
pub(crate) fn legende(knoten: &[Knoten]) -> Option<impl IntoView + use<>> {
    let besondere = |f: BlockForm| {
        knoten
            .iter()
            .any(|k| matches!(&k.art, KnotenArt::Block { form, .. } if *form == f))
    };
    let fall = besondere(BlockForm::Fallblock) || besondere(BlockForm::Kennlinie);
    let katalog = knoten.iter().any(|k| {
        matches!(
            &k.art,
            KnotenArt::Auswahl {
                katalog: Some(_),
                ..
            }
        )
    });
    let auswahl = knoten
        .iter()
        .any(|k| matches!(&k.art, KnotenArt::Auswahl { katalog: None, .. }));
    let frueh = besondere(BlockForm::Staerke)
        || besondere(BlockForm::Waage)
        || besondere(BlockForm::Abhaengigkeit);
    (fall || frueh || katalog || auswahl).then(|| {
        view! {
            <p class="legende">
                <svg width="26" height="14" class="block"><rect x="1" y="1" width="24" height="12"/></svg>
                {t!(" Gleichung ", " Equation ")}
                {fall.then(|| view! {
                    <svg width="26" height="14" class="block fall"><polygon points="1,7 5,1 21,1 25,7 21,13 5,13"/></svg>
                    {t!(" Fallblock ", " Case block ")}
                    <svg width="26" height="14" class="block kennlinie"><rect x="1" y="1" width="24" height="12" rx="4"/><polyline class="knick" points="4,10 8,8 12,3"/></svg>
                    {t!(" Kennlinie ", " Curve ")}
                })}
                {frueh.then(|| view! {
                    <svg width="26" height="14" class="block staerke"><rect x="1" y="1" width="24" height="12"/><rect class="innen" x="3" y="3" width="20" height="8"/></svg>
                    {t!(" Stärke ", " Scaling ")}
                    <svg width="26" height="14" class="block waage heben"><rect x="1" y="1" width="24" height="12" rx="6"/><line class="teiler" x1="6" y1="1" x2="6" y2="13"/><line class="teiler" x1="20" y1="1" x2="20" y2="13"/></svg>
                    {t!(" Waage ", " Balance ")}
                    <svg width="26" height="14" class="block abhaengig heben"><ellipse cx="13" cy="7" rx="12" ry="6"/></svg>
                    {t!(" Abhängigkeit (hervorgehoben: fehlt für Zahlen)", " Dependency (highlighted: missing for numbers)")}
                })}
                {katalog.then(|| view! {
                    <svg width="26" height="14" class="auswahl katalog"><rect x="1" y="1" width="24" height="12" rx="2"/><line x1="1" y1="5" x2="25" y2="5"/><line x1="9" y1="5" x2="9" y2="13"/></svg>
                    {t!(" Katalog (gewählte Zeile hervorgehoben) ", " Catalog (chosen row highlighted) ")}
                })}
                {auswahl.then(|| view! {
                    <svg width="26" height="14" class="auswahl"><polygon points="1,1 20,1 25,7 20,13 1,13"/></svg>
                    {t!(" Auswahl ", " Choice ")}
                })}
            </p>
        }
    })
}

/// Höhe einer Zeile der Katalogtabelle im Bild, wie der Server sie setzt.
const KATALOG_ZEILE: f64 = 15.0;

/// Eine Auswahl: ein Katalog als Kasten mit kleiner Tabelle (gewählte Zeile hervorgehoben),
/// sonst ein Fähnchen mit der Wahl.
pub(crate) fn auswahl_ansicht(
    k: &Knoten,
    name: &protokoll::AuswahlName,
    katalog: Option<&protokoll::Katalogtabelle>,
    gewaehlt: Option<&protokoll::ZeilenName>,
) -> AnyView {
    let wahl = gewaehlt.map_or_else(
        || t!("keine Wahl", "no pick").to_owned(),
        ToString::to_string,
    );
    let Some(tabelle) = katalog else {
        return view! {
            <g class="auswahl">
                <title>{t!(format!("Auswahl {name}: {wahl}"), format!("Choice {name}: {wahl}"))}</title>
                <polygon points=format!(
                    "{},{} {},{} {},{} {},{} {},{}",
                    k.x - 65.0, k.y - 14.0, k.x + 55.0, k.y - 14.0, k.x + 65.0, k.y,
                    k.x + 55.0, k.y + 14.0, k.x - 65.0, k.y + 14.0
                )/>
                <text x=k.x - 4.0 y=k.y + 4.0 text-anchor="middle">{kurz(&format!("{name}: {wahl}"))}</text>
            </g>
        }
        .into_any();
    };
    let zeilen = tabelle.zeilen.eintraege();
    let hoehe = (crate::format::anzahl_f64(zeilen.len() + 2) * KATALOG_ZEILE).max(44.0);
    let oben = k.y - 0.5 * hoehe;
    let links = k.x - 65.0;
    let breite_name = 34.0;
    let spalten = tabelle.spalten.len().max(1);
    let breite_spalte = (130.0 - breite_name) / crate::format::anzahl_f64(spalten);
    let zeile_y = |i: usize| oben + KATALOG_ZEILE * (crate::format::anzahl_f64(i) + 1.0);
    let kopf = tabelle
        .spalten
        .iter()
        .enumerate()
        .map(|(j, s)| {
            let x = links + breite_name + breite_spalte * (crate::format::anzahl_f64(j) + 0.5);
            view! { <text class="kopf" x=x y=zeile_y(1) - 4.0 text-anchor="middle">{kurz(s.als_str())}</text> }
        })
        .collect_view();
    let reihen = zeilen
        .iter()
        .enumerate()
        .map(|(i, z)| {
            let y = zeile_y(i + 2);
            let ist = gewaehlt == Some(&z.name);
            let werte = z
                .werte
                .iter()
                .enumerate()
                .map(|(j, w)| {
                    let x = links + breite_name + breite_spalte * (crate::format::anzahl_f64(j) + 0.5);
                    view! { <text x=x y=y - 4.0 text-anchor="middle">{crate::format::knapp(*w)}</text> }
                })
                .collect_view();
            view! {
                <g class="zeile" class:gewaehlt=ist>
                    {ist.then(|| view! { <rect class="markiert" x=links + 1.0 y=y - KATALOG_ZEILE + 1.0 width="128" height=KATALOG_ZEILE - 1.0/> })}
                    <text x=links + 3.0 y=y - 4.0>{z.name.to_string()}</text>
                    {werte}
                </g>
            }
        })
        .collect_view();
    let rest = tabelle.zeilen.weggelassen();
    view! {
        <g class="auswahl katalog">
            <title>{t!(format!("Katalog {name}: gewählt {wahl}"), format!("Catalog {name}: picked {wahl}"))}</title>
            <rect x=links y=oben width="130" height=hoehe rx="3"/>
            <text class="titel" x=k.x y=oben + KATALOG_ZEILE - 4.0 text-anchor="middle">{kurz(name.als_str())}</text>
            <line x1=links y1=zeile_y(1) x2=links + 130.0 y2=zeile_y(1)/>
            {kopf}
            {reihen}
            {(rest > 0).then(|| view! { <text class="rest" x=k.x y=oben + hoehe - 3.0 text-anchor="middle">{t!(format!("… {rest} weitere"), format!("… {rest} more"))}</text> })}
        </g>
    }
    .into_any()
}
