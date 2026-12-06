//! Die wenigen gemeinsamen Bausteine: Meldung, Rest-Hinweis, Balken, Wörter für Enums.

use leptos::prelude::*;
use protokoll::{
    Art, Bereich, Blockkennung, FrageFehler, GroesseInfo, GroesseName, Herkunft, PFAD_TRENNER,
    Verzeichnis, Wertart, Zustand,
};

use crate::format::zahl;

/// Art einer Meldung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeldungArt {
    /// Hinweis.
    Hinweis,
    /// Fehler.
    Fehler,
}

/// Eine Meldung im Klartext.
#[component]
pub fn Meldung(art: MeldungArt, text: String) -> impl IntoView {
    let klasse = match art {
        MeldungArt::Hinweis => "meldung hinweis",
        MeldungArt::Fehler => "meldung fehler",
    };
    view! { <p class=klasse role="status">{text}</p> }
}

/// Meldung für einen Fehler der Anfrage.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos-Komponenten erhalten ihre Eigenschaften als Wert"
)]
#[component]
pub fn FehlerMeldung(fehler: FrageFehler) -> impl IntoView {
    // Fehlt einer Stärke der Bezug und hat das Modell einen passenden Punkt, behebt ihn
    // ein Knopf.
    let knopf = match (&fehler, use_context::<PunktAnfrage>()) {
        (
            FrageFehler::OhneBezug {
                passend: Some(p), ..
            },
            Some(anfrage),
        ) => {
            let p = p.clone();
            let titel = format!("Punkt {p} als Bezug übernehmen");
            Some(view! {
                <button type="button" class="bezug" on:click=move |_| anfrage.0.set(Some(p.clone()))>{titel}</button>
            })
        }
        _ => None,
    };
    let naechste = crate::diskret::naechste_werte_knoepfe(&fehler);
    let aufnehmen = fehlt_knoepfe(&fehler);
    view! { <Meldung art=MeldungArt::Fehler text=fehler.to_string()/> {knopf} {naechste} {aufnehmen} }
}

/// Bei einer unbestimmten Frage je unbestimmter Größe die Vorschläge als Knöpfe: ein Klick
/// nimmt die Größen als bekannt in die Frage (mit dem Wert aus dem Startpunkt, falls er ihn
/// hat).
pub(crate) fn fehlt_knoepfe(fehler: &FrageFehler) -> Option<AnyView> {
    let FrageFehler::Struktur { fehlt, .. } = fehler else {
        return None;
    };
    let anfrage = use_context::<GroessenAnfrage>()?;
    (!fehlt.is_empty()).then(|| {
        fehlt
            .iter()
            .map(|f| {
                let knoepfe = f
                    .vorschlaege
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let text = v
                            .iter()
                            .map(|g| {
                                if g.beschreibung.is_empty() {
                                    g.name.to_string()
                                } else {
                                    format!("{} ({})", g.beschreibung, g.name)
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        let v = v.clone();
                        view! {
                            {(i > 0).then_some(" oder ")}
                            <button type="button" class="aufnehmen" on:click=move |_| anfrage.0.set(Some(v.clone()))>{text}</button>
                        }
                    })
                    .collect_view();
                let satz = if f.vorschlaege.is_empty() {
                    format!("Keine Gleichung legt {} fest; es fehlt ein Block im Modell.", f.gesucht)
                } else {
                    format!("Damit {} eine Zahl bekommt, als bekannt aufnehmen: ", f.gesucht)
                };
                view! { <p class="fehlt">{satz} {knoepfe}</p> }
            })
            .collect_view()
            .into_any()
    })
}

/// Bitte an den Frage-Bereich, Größen aus der Frage zu nehmen; gesetzt vom Knopf an den
/// Bekannten ohne Wirkung.
#[derive(Clone, Copy)]
pub struct EntfernAnfrage(pub RwSignal<Option<Vec<GroesseName>>>);

/// Bitte an den Frage-Bereich, Größen als bekannt aufzunehmen; gesetzt von den Knöpfen an
/// einer unbestimmten Frage.
#[derive(Clone, Copy)]
pub struct GroessenAnfrage(pub RwSignal<Option<Vec<protokoll::GroesseInfo>>>);

/// Bitte an den Frage-Bereich, einen Punkt als Startpunkt (Bezug) zu nehmen und neu zu
/// fragen; gesetzt vom Knopf an einem fehlenden Bezug.
#[derive(Clone, Copy)]
pub struct PunktAnfrage(pub RwSignal<Option<protokoll::PunktName>>);

/// Hinweis auf nicht gezeigte Einträge einer begrenzten Liste.
#[component]
pub fn Rest(gezeigt: usize, gesamt: usize) -> impl IntoView {
    (gesamt > gezeigt).then(|| {
        view! { <p class="rest">{format!("{gezeigt} von {gesamt} gezeigt")}</p> }
    })
}

/// Waagerechter Balken einer Waage: steigernde Beiträge nach rechts, senkende nach links.
/// `anteil` ist der Betrag relativ zum größten Beitrag (0 bis 1). `zusatz` setzt das Etikett
/// eines Zusatzblocks hinter die Beschriftung.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Leptos-Komponenten erhalten ihre Eigenschaften als Wert"
)]
#[component]
pub fn Balken(
    wert: f64,
    anteil: f64,
    beschriftung: String,
    hervor: Signal<bool>,
    #[prop(optional)] zusatz: bool,
    herkunft: Option<Herkunft>,
) -> impl IntoView {
    let breite = format!("width: {:.1}%", (anteil.clamp(0.0, 1.0) * 100.0));
    let seite = if wert < 0.0 {
        "balken senkt"
    } else {
        "balken steigt"
    };
    view! {
        <div class="waage-zeile" class:hervor=move || hervor.get()>
            <span class="waage-links">
                {(wert < 0.0).then(|| view! { <span class=seite style=breite.clone()></span> })}
            </span>
            <span class="waage-rechts">
                {(wert >= 0.0).then(|| view! { <span class=seite style=breite.clone()></span> })}
            </span>
            <span class="waage-zahl">{crate::format::exponent(wert)}</span>
            <span class="waage-name">{mit_pfad(&beschriftung, herkunft.as_ref())} {zusatz.then(zusatz_etikett)}</span>
        </div>
    }
}

/// Etikett, das einen Zusatzblock überall von den Blöcken des Modells unterscheidet.
fn zusatz_etikett() -> AnyView {
    view! { <span class="etikett">"Zusatz"</span> }.into_any()
}

/// Name eines Blocks, der Pfad seines Teils abgesetzt; ein Zusatzblock mit dem Etikett
/// „Zusatz“.
#[must_use]
pub fn blockname(k: &Blockkennung, herkunft: Option<&Herkunft>) -> impl IntoView + use<> {
    view! {
        <span class="name">{mit_pfad(k.name().als_str(), herkunft)}</span>
        {k.ist_zusatz().then(|| view! { " " {zusatz_etikett()} })}
    }
}

/// Ein voller Name mit dem Pfad seines Teils abgesetzt (grau `s1.` vor `sigH1`). Der
/// Pfad kommt aus der Herkunft, nie aus dem Namen.
#[must_use]
pub fn mit_pfad(voll: &str, herkunft: Option<&Herkunft>) -> AnyView {
    match herkunft.and_then(|h| h.teil().map(|p| (p, h.name.clone()))) {
        Some((pfad, name)) => view! {
            <span class="pfad">{format!("{pfad}{PFAD_TRENNER}")}</span>{name}
        }
        .into_any(),
        None => voll.to_owned().into_any(),
    }
}

/// Name einer Größe der Antwort, mit Pfad aus dem Verzeichnis.
#[must_use]
pub fn groessenname(name: &GroesseName, verzeichnis: &Verzeichnis) -> AnyView {
    mit_pfad(
        name.als_str(),
        verzeichnis.groesse(name).map(|g| &g.herkunft),
    )
}

/// Wort für einen Zustand.
#[must_use]
pub fn zustand(z: Zustand) -> &'static str {
    match z {
        Zustand::Erfuellt => "erfüllt",
        Zustand::Verletzt => "verletzt",
    }
}

/// Wort für eine Art.
#[must_use]
pub fn art(a: Art) -> &'static str {
    match a {
        Art::Waehlbar => "wählbar",
        Art::Abzudecken => "abzudecken",
        Art::Unsicher => "unsicher",
        Art::Folgt => "",
    }
}

/// Wert einer Größe zum Zeigen: Für eine Größe mit Vorzeichen gilt ein Betrag unter
/// [`NULL_IM_BEREICH`] mal ihrer Bereichsbreite als null (Rauschen der Rechnung, etwa
/// `1e-17` statt `0`).
#[must_use]
pub fn gezeigt(wert: f64, info: Option<&GroesseInfo>) -> f64 {
    match info {
        Some(GroesseInfo {
            wertart: Wertart::MitVorzeichen,
            bereich: Some(b),
            ..
        }) if wert.abs() < NULL_IM_BEREICH * (b.oben - b.unten) => 0.0,
        _ => wert,
    }
}

/// Anteil der Bereichsbreite, unter dem ein Wert mit Vorzeichen als null gezeigt wird; der
/// Kern löst auf 1e-10 genau.
pub const NULL_IM_BEREICH: f64 = 1e-9;

/// Bereich einer Größe als Text, etwa `-1 … 2`; leer ohne Bereich.
#[must_use]
pub fn bereich_text(bereich: Option<Bereich>) -> String {
    // Wie im Modell geschrieben, ohne aufgefüllte Stellen.
    bereich.map_or_else(String::new, |b| format!("{} … {}", b.unten, b.oben))
}

/// Wert mit Einheit; `1` und leer werden nicht genannt.
#[must_use]
pub fn mit_einheit(wert: f64, einheit: &str) -> String {
    if einheit.is_empty() || einheit == "1" {
        zahl(wert)
    } else {
        format!("{} {einheit}", zahl(wert))
    }
}
