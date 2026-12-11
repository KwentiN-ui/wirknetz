//! Die wenigen gemeinsamen Bausteine: Meldung, Rest-Hinweis, Balken, Wörter für Enums.

use leptos::prelude::*;
use protokoll::{
    Art, Blockkennung, FrageFehler, Grenzen, GroesseInfo, GroesseName, Herkunft, PFAD_TRENNER,
    Verzeichnis, Wertart, Zustand,
};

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
            let titel = t!(
                format!("Punkt {p} als Bezug übernehmen"),
                format!("Take point {p} as reference")
            );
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
    fehlt_liste(fehlt, false)
}

/// Ein gewählter Nachweis, den die Antwort weglässt, weil ihm ein Wert fehlt: ein Satz und
/// je fehlender Größe der Knopf, der sie als bekannt aufnimmt.
pub(crate) fn nicht_auswertbar(n: &protokoll::NichtAuswertbar) -> AnyView {
    let knoepfe = fehlt_liste(&n.fehlt, true);
    view! {
        <div class="nicht-auswertbar" data-nicht-auswertbar=n.nachweis.to_string()>
            <p>{t!(format!("{} lässt sich so nicht auswerten; die Antwort gilt ohne ihn.", n.nachweis), format!("{} cannot be evaluated like this; the answer holds without it.", n.nachweis))}</p>
            {knoepfe}
        </div>
    }
    .into_any()
}

pub(crate) fn fehlt_liste(fehlt: &[protokoll::Fehlt], fuer_nachweis: bool) -> Option<AnyView> {
    let anfrage = use_context::<GroessenAnfrage>()?;
    (!fehlt.is_empty()).then(|| {
        fehlt
            .iter()
            .map(|f| {
                // Die kürzesten Möglichkeiten zuerst und höchstens zwei offen; lange Listen
                // gekürzt, der Knopf nimmt trotzdem alle auf.
                // Wählbare und abzudeckende Größen zuerst (die legt man fest), dann kurze.
                let mut sortiert: Vec<&Vec<protokoll::GroesseInfo>> = f.vorschlaege.iter().collect();
                sortiert.sort_by_key(|v| {
                    (
                        v.iter().filter(|g| g.art == protokoll::Art::Folgt).count(),
                        v.len(),
                    )
                });
                let weitere = sortiert.len().saturating_sub(2);
                let knoepfe = sortiert
                    .into_iter()
                    .take(2)
                    .enumerate()
                    .map(|(i, v)| {
                        let namen: Vec<String> = v
                            .iter()
                            .map(|g| {
                                if g.beschreibung.is_empty() {
                                    g.name.to_string()
                                } else {
                                    format!("{} ({})", g.beschreibung, g.name)
                                }
                            })
                            .collect();
                        let text = if namen.len() > 6 {
                            t!(format!(
                                "{} … und {} weitere",
                                namen.iter().take(5).cloned().collect::<Vec<_>>().join(", "),
                                namen.len() - 5
                            ), format!(
                                "{} … and {} more",
                                namen.iter().take(5).cloned().collect::<Vec<_>>().join(", "),
                                namen.len() - 5
                            ))
                        } else {
                            namen.join(", ")
                        };
                        let v = v.clone();
                        view! {
                            {(i > 0).then_some(t!(" oder ", " or "))}
                            <button type="button" class="aufnehmen" on:click=move |_| anfrage.0.set(Some(v.clone()))>{text}</button>
                        }
                    })
                    .collect_view();
                let satz = if fuer_nachweis {
                    let wer = if f.beschreibung.is_empty() {
                        f.gesucht.to_string()
                    } else {
                        format!("{} ({})", f.beschreibung, f.gesucht)
                    };
                    t!(format!("{wer} braucht einen Wert. Als bekannt aufnehmen: "), format!("{wer} needs a value. Add as known: "))
                } else if f.vorschlaege.is_empty() {
                    t!(format!("Keine Gleichung legt {} fest; es fehlt ein Block im Modell.", f.gesucht), format!("No equation fixes {}; a block is missing in the model.", f.gesucht))
                } else {
                    t!(format!("Damit {} eine Zahl bekommt, als bekannt aufnehmen: ", f.gesucht), format!("For {} to get a number, add as known: ", f.gesucht))
                };
                let rest = (weitere > 0).then(|| view! {
                    <span class="rest">{t!(format!(" (noch {weitere} längere Möglichkeit{})", if weitere == 1 { "" } else { t!("en", "s") }), format!(" ({weitere} more, longer option{})", if weitere == 1 { "" } else { t!("en", "s") }))}</span>
                });
                view! { <p class="fehlt">{satz} {knoepfe} {rest}</p> }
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

/// Die Größen, die die Frage gerade optimieren soll (Haken „optimieren“), für die Karte im
/// Bild; der Frage-Bereich hält sie aktuell.
#[derive(Clone, Copy)]
pub struct Optimierte(pub RwSignal<Vec<GroesseName>>);

/// Bitte an den Frage-Bereich, einen Punkt als Startpunkt (Bezug) zu nehmen und neu zu
/// fragen; gesetzt vom Knopf an einem fehlenden Bezug.
#[derive(Clone, Copy)]
pub struct PunktAnfrage(pub RwSignal<Option<protokoll::PunktName>>);

/// Hinweis auf nicht gezeigte Einträge einer begrenzten Liste.
#[component]
pub fn Rest(gezeigt: usize, gesamt: usize) -> impl IntoView {
    (gesamt > gezeigt).then(|| {
        view! { <p class="rest">{t!(format!("{gezeigt} von {gesamt} gezeigt"), format!("{gezeigt} of {gesamt} shown"))}</p> }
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
    view! { <span class="etikett">{t!("Zusatz", "Extra")}</span> }.into_any()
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
        Zustand::Erfuellt => t!("erfüllt", "passes"),
        Zustand::Verletzt => t!("verletzt", "fails"),
    }
}

/// Wort für eine Art.
#[must_use]
pub fn art(a: Art) -> &'static str {
    match a {
        Art::Waehlbar => t!("wählbar", "design"),
        Art::Abzudecken => t!("abzudecken", "demand"),
        Art::Unsicher => t!("unsicher", "uncertain"),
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
        }) if wert.abs() < NULL_IM_BEREICH * b.massbreite() => 0.0,
        _ => wert,
    }
}

/// Anteil der Bereichsbreite, unter dem ein Wert mit Vorzeichen als null gezeigt wird; der
/// Kern löst auf 1e-10 genau.
pub const NULL_IM_BEREICH: f64 = 1e-9;

/// Bereich einer Größe als Text, etwa `-1 … 2`, offen `≥ 0` oder `≤ 50`; leer ohne Bereich.
#[must_use]
pub fn bereich_text(bereich: Option<Grenzen>) -> String {
    // Wie im Modell geschrieben, ohne aufgefüllte Stellen.
    match bereich.map(|b| (b.unten, b.oben)) {
        Some((Some(u), Some(o))) => format!("{u} … {o}"),
        Some((Some(u), None)) => format!("≥ {u}"),
        Some((None, Some(o))) => format!("≤ {o}"),
        Some((None, None)) | None => String::new(),
    }
}

/// Bereich mit eigener Zahlform: `a … b`, offen `≥ a` oder `≤ b`.
#[must_use]
pub fn bereich_mit(b: Grenzen, zahl: impl Fn(f64) -> String) -> String {
    match (b.unten, b.oben) {
        (Some(u), Some(o)) => format!("{} … {}", zahl(u), zahl(o)),
        (Some(u), None) => format!("≥ {}", zahl(u)),
        (None, Some(o)) => format!("≤ {}", zahl(o)),
        (None, None) => String::new(),
    }
}

/// Bereich lesbar mit Einheit, etwa `200 … 215 GPa` (U3); gleiche Einheit nur einmal. Offen
/// `≥ 0 m/s` oder `≤ 50 m/s`.
#[must_use]
pub fn bereich_lesbar(b: Grenzen, einheit: &str) -> String {
    let (unten, oben) = match (b.unten, b.oben) {
        (Some(u), Some(o)) => (u, o),
        (Some(u), None) => return format!("≥ {}", mit_einheit(u, einheit)),
        (None, Some(o)) => return format!("≤ {}", mit_einheit(o, einheit)),
        (None, None) => return String::new(),
    };
    let (u, o) = (mit_einheit(unten, einheit), mit_einheit(oben, einheit));
    match (u.split_once(' '), o.split_once(' ')) {
        (Some((zu, eu)), Some((_, eo))) if eu == eo => format!("{zu} … {o}"),
        // Verschiedene Vorsätze an den Enden (40 mm … 0,2 m): beide in der Einheit des
        // Modells (C8).
        (Some(_), Some(_)) => format!(
            "{} … {} {}",
            crate::format::kurz(unten),
            crate::format::kurz(oben),
            crate::format::einheit_schoen(einheit)
        ),
        _ => format!("{u} … {o}"),
    }
}

/// Wert mit Einheit; `1` und leer werden nicht genannt.
#[must_use]
pub fn mit_einheit(wert: f64, einheit: &str) -> String {
    crate::format::mit_einheit(wert, einheit, 4)
}

/// Bitte an den Frage-Bereich, einer Größe einen Wert zu geben (sie wird dabei bekannt);
/// gesetzt von der Karte einer gewählten Größe im Bild der Ebene.
#[derive(Clone, Copy)]
pub struct WertAnfrage(pub RwSignal<Option<(protokoll::GroesseInfo, String)>>);

/// Bitte an den Frage-Bereich, eine Größe über ihren Bereich laufen zu lassen.
#[derive(Clone, Copy)]
pub struct UeberBereichAnfrage(pub RwSignal<Option<protokoll::GroesseInfo>>);

/// Bitte an den Frage-Bereich, eine Größe zum Optimieren anzuhaken.
#[derive(Clone, Copy)]
pub struct OptimierAnfrage(pub RwSignal<Option<protokoll::GroesseInfo>>);

/// Was mit einem Nachweis geschehen soll.
#[derive(Debug, Clone, PartialEq)]
pub enum NachweisBitte {
    /// In die Frage nehmen.
    Dazu(Box<protokoll::BlockInfo>),
    /// Aus der Frage nehmen (kommt nicht von selbst wieder).
    Weg(protokoll::BlockName),
}

/// Bitte an die Nachweiswahl, einen Nachweis dazu- oder wegzunehmen.
#[derive(Clone, Copy)]
pub struct NachweisAnfrage(pub RwSignal<Option<NachweisBitte>>);
