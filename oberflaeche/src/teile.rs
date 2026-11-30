//! Die wenigen gemeinsamen Bausteine: Meldung, Rest-Hinweis, Balken, Wörter für Enums.

use leptos::prelude::*;
use protokoll::{Art, Blockkennung, FrageFehler, Richtung, Zustand};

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
    view! { <Meldung art=MeldungArt::Fehler text=fehler.to_string()/> }
}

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
#[component]
pub fn Balken(
    wert: f64,
    anteil: f64,
    beschriftung: String,
    hervor: Signal<bool>,
    #[prop(optional)] zusatz: bool,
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
            <span class="waage-name">{beschriftung} {zusatz.then(zusatz_etikett)}</span>
        </div>
    }
}

/// Etikett, das einen Zusatzblock überall von den Blöcken des Modells unterscheidet.
fn zusatz_etikett() -> AnyView {
    view! { <span class="etikett">"Zusatz"</span> }.into_any()
}

/// Name eines Blocks, für einen Zusatzblock mit dem Etikett „Zusatz“.
#[must_use]
pub fn blockname(k: &Blockkennung) -> impl IntoView + use<> {
    view! {
        <span class="name">{k.name().to_string()}</span>
        {k.ist_zusatz().then(|| view! { " " {zusatz_etikett()} })}
    }
}

/// Wort für eine Richtung.
#[must_use]
pub fn richtung(r: Richtung) -> &'static str {
    match r {
        Richtung::Steigt => "steigt",
        Richtung::Faellt => "fällt",
        Richtung::KeinEinfluss => "kein Einfluss",
    }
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

/// Wert mit Einheit.
#[must_use]
pub fn mit_einheit(wert: f64, einheit: &str) -> String {
    if einheit.is_empty() || einheit == "1" {
        zahl(wert)
    } else {
        format!("{} {einheit}", zahl(wert))
    }
}
