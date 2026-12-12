//! Frühe Auslegung in der Antwort: Kennzeichnung eines Werts auf Stärke, Ergebnis ohne Zahl
//! mit Tendenzen, „Was fehlt für Zahlen“. Grundsatz: Eine Antwort ist nie genauer als ihr
//! schwächster Block, und man sieht das auf den ersten Blick.

use leptos::prelude::*;
use protokoll::{
    Antwort, BlockForm, BlockInfo, Blockkennung, Ergebnis, GroesseName, NichtBewertet, OhneZahl,
    PunktName, Tendenz, Verzeichnis, Wissensform,
};

use crate::arbeit::Hervor;
use crate::teile::{blockname, groessenname};

/// Wie viele Blöcke ein Satz höchstens nennt; der Rest als „…“.
const GENANNT: usize = 4;

/// Hinweis zu einem Wert, der eine Näherung um den Bezug ist; `None` für einen vollen Verlauf.
pub(crate) fn kennzeichnung(
    e: &Ergebnis,
    bezug: Option<&PunktName>,
    v: &Verzeichnis,
) -> Option<AnyView> {
    let k = &e.kennzeichnung;
    if !k.ist_naeherung() {
        return None;
    }
    let um = bezug.map_or_else(
        || {
            t!(
                "Näherung um den Bezug",
                "Approximation around the reference"
            )
            .to_owned()
        },
        |p| {
            t!(
                format!("Näherung um den Punkt {p}"),
                format!("Approximation around point {p}")
            )
        },
    );
    let form = k.form.name();
    Some(
        view! {
            <p class="kennzeichnung">
                {t!(format!("{um}, über {form}-Blöcke: "), format!("{um}, via {form} blocks: "))}
                {block_liste(&k.bloecke, v)}
            </p>
        }
        .into_any(),
    )
}

/// Satz zum Verlauf eines Werts auf Stärke: Die Kurve ist eine Näherung um den Bezug.
pub(crate) fn naeherung_text(e: &Ergebnis, bezug: Option<&PunktName>) -> Option<String> {
    e.kennzeichnung.ist_naeherung().then(|| {
        let um = bezug.map_or_else(|| t!("den Bezug", "the reference").to_owned(), |p| t!(format!("den Punkt {p}"), format!("point {p}")));
        t!(format!(
            "Näherung um {um}: Die Kurve folgt dem Potenzgesetz der Stärke-Blöcke und wird mit dem Abstand vom Bezug ungenauer."
        ), format!(
            "Approximation around {um}: the curve follows the power law of the scaling blocks and gets less accurate with distance from the reference."
        ))
    })
}

/// Satz zu einem gewählten Nachweis, der nicht bewertbar ist, mit den Blöcken unterhalb von
/// Stärke auf seinem Weg: „Z: nicht bewertbar wegen Widerstandsmoment (Waage)“.
pub(crate) fn nicht_bewertet_satz(n: &NichtBewertet, v: &Verzeichnis) -> String {
    let mut namen: Vec<String> = n
        .wegen
        .iter()
        .take(GENANNT)
        .map(|b| {
            let form = match v.block(b.name()).map(|i| i.form) {
                Some(BlockForm::Waage) => t!(" (Waage)", " (balance)"),
                Some(BlockForm::Abhaengigkeit) => t!(" (Abhängigkeit)", " (dependency)"),
                _ => "",
            };
            format!("{}{form}", b.name())
        })
        .collect();
    if n.wegen.len() > GENANNT {
        namen.push("…".to_owned());
    }
    t!(
        format!(
            "{}: nicht bewertbar wegen {}.",
            n.nachweis.name(),
            namen.join(", ")
        ),
        format!(
            "{}: not assessable because of {}.",
            n.nachweis.name(),
            namen.join(", ")
        )
    )
}

/// Ein Ergebnis ohne Zahl: der Satz, warum, und je bekannter Größe die Tendenz.
pub(crate) fn ohne_zahl(o: &OhneZahl, v: &Verzeichnis) -> AnyView {
    let formen = formen(&o.wegen, v);
    let zeilen = o
        .tendenzen
        .eintraege()
        .iter()
        .map(|t| {
            let (richtung, satz) = tendenz(&t.tendenz, &t.bekannt, &o.gesucht, v);
            view! {
                <tr>
                    <td class="name">{groessenname(&t.bekannt, v)}</td>
                    <td>{richtung}</td>
                    <td class="satz">{satz}</td>
                </tr>
            }
        })
        .collect_view();
    let gezeigt = o.tendenzen.eintraege().len();
    let gesamt = o.tendenzen.gesamt();
    view! {
        <p class="ergebnis ohne-zahl">
            {groessenname(&o.gesucht, v)}
            {t!(": keine Zahl, weil: ", ": no number, because: ")}
            {block_liste(&o.wegen, v)}
            {format!(" ({formen})")}
        </p>
        <table class="tendenzen">
            <thead><tr><th>{t!("über", "over")}</th><th>{t!("Richtung", "Direction")}</th><th>{t!("Satz", "Sentence")}</th></tr></thead>
            <tbody>{zeilen}</tbody>
        </table>
        <crate::teile::Rest gezeigt gesamt/>
        <p class="rest">
            {t!(format!(
                "Waage, Stützen, Rechengang und Verlauf gibt es für {} nicht: Ohne Zahl hat sie keine Ableitung.",
                o.gesucht
            ), format!(
                "Balance, supports, calculation and plot are not available for {}: without a number it has no derivative.",
                o.gesucht
            ))}
        </p>
    }
    .into_any()
}

/// Richtung und Satz einer Tendenz.
fn tendenz(
    t: &Tendenz,
    bekannt: &GroesseName,
    gesucht: &GroesseName,
    v: &Verzeichnis,
) -> (&'static str, AnyView) {
    match t {
        Tendenz::Steigt => (
            t!("steigt", "rises"),
            t!(
                format!("Mehr {bekannt} gibt mehr {gesucht}, wie viel sagt erst eine Stärke."),
                format!("More {bekannt} gives more {gesucht}; how much, only a scaling tells.")
            )
            .into_any(),
        ),
        Tendenz::Faellt => (
            t!("fällt", "falls"),
            t!(
                format!("Mehr {bekannt} gibt weniger {gesucht}, wie viel sagt erst eine Stärke."),
                format!("More {bekannt} gives less {gesucht}; how much, only a scaling tells.")
            )
            .into_any(),
        ),
        Tendenz::KeinEinfluss => (
            t!("kein Einfluss", "no influence"),
            t!(
                format!("{bekannt} wirkt nicht auf {gesucht}."),
                format!("{bekannt} does not act on {gesucht}.")
            )
            .into_any(),
        ),
        Tendenz::Gegenlaeufig { steigend, fallend } => (
            t!("gegenläufig", "opposing"),
            view! {
                {t!("steigt über ", "rises via ")} {block_liste(steigend, v)}
                {t!("; fällt über ", "; falls via ")} {block_liste(fallend, v)}
            }
            .into_any(),
        ),
        Tendenz::Offen { wegen } => (
            t!("offen", "open"),
            view! { {t!("offen wegen ", "open because of ")} {block_liste(wegen, v)} }.into_any(),
        ),
    }
}

/// Abschnitt „Was fehlt für Zahlen“: die Blöcke unterhalb von Stärke mit ihrer heutigen
/// Form; `None`, wenn jede gesuchte Größe eine Zahl hat.
pub(crate) fn heben_abschnitt(antwort: &Antwort) -> Option<AnyView> {
    if antwort.heben.is_empty() {
        return None;
    }
    let v = &antwort.verzeichnis;
    let zeilen = antwort
        .heben
        .iter()
        .map(|b| {
            let info = v.block(b.name());
            view! {
                <li>
                    {block_knopf(b, v)}
                    {info.map(|i| view! { {format!(" ({}): ", i.form.wissensform().name())} {blockinhalt(i)} })}
                </li>
            }
        })
        .collect_view();
    Some(
        view! {
            <h3>{t!("Was fehlt für Zahlen", "What is missing for numbers")}</h3>
            <p class="rest">{t!("Diese Blöcke müssten mindestens eine Stärke sein, damit jede gesuchte Größe eine Zahl bekommt:", "These blocks would need to be at least a scaling for every sought quantity to get a number:")}</p>
            <ul class="heben">{zeilen}</ul>
        }
        .into_any(),
    )
}

/// Inhalt eines Blocks in seiner Wissensform: Waage als `a, b | c` mit dem Satz dazu,
/// Stärke als Potenzprodukt, Abhängigkeit als Liste, sonst die Formel.
pub(crate) fn blockinhalt(info: &BlockInfo) -> AnyView {
    let ohne = |wort: &str| {
        info.formel
            .strip_prefix(wort)
            .unwrap_or(&info.formel)
            .trim()
            .to_owned()
    };
    match info.form {
        BlockForm::Waage => view! {
            <code>{ohne("waage")}</code>
            <span class="rest">{t!(" verschiedene Seiten gleichläufig, dieselbe Seite gegenläufig", " different sides move together, the same side opposite")}</span>
        }
        .into_any(),
        BlockForm::Staerke => view! { <code>{ohne("staerke").replace(" * ", " · ")}</code> }.into_any(),
        BlockForm::Abhaengigkeit => {
            view! { {t!("hängen zusammen: ", "are related: ")} <code>{ohne("abhaengig")}</code> }.into_any()
        }
        BlockForm::Gleichung
        | BlockForm::Ungleichung
        | BlockForm::Fallblock
        | BlockForm::Kennlinie
        | BlockForm::Katalog => view! { <code>{info.formel.clone()}</code> }.into_any(),
    }
}

/// Die Namen der Formen dieser Blöcke, jede einmal, vom schwächsten an.
fn formen(bloecke: &[Blockkennung], v: &Verzeichnis) -> String {
    let mut formen: Vec<Wissensform> = bloecke
        .iter()
        .filter_map(|b| v.block(b.name()).map(|i| i.form.wissensform()))
        .collect();
    formen.sort_unstable();
    formen.dedup();
    formen
        .into_iter()
        .map(Wissensform::name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Blöcke als anklickbare Namen, höchstens [`GENANNT`], dann „…“.
fn block_liste(bloecke: &[Blockkennung], v: &Verzeichnis) -> AnyView {
    let mehr = bloecke.len() > GENANNT;
    let namen = bloecke
        .iter()
        .take(GENANNT)
        .enumerate()
        .map(|(i, b)| view! { {(i > 0).then_some(", ")} {block_knopf(b, v)} })
        .collect_view();
    view! { {namen} {mehr.then_some(", …")} }.into_any()
}

/// Ein Blockname, der beim Darüberfahren oder Klicken den Block im Blockbild hervorhebt.
fn block_knopf(b: &Blockkennung, v: &Verzeichnis) -> AnyView {
    let hervor = use_context::<Hervor>();
    let setze = {
        let b = b.clone();
        move |_| {
            if let Some(h) = hervor {
                h.0.set(Some(b.clone()));
            }
        }
    };
    let raus = move |_| {
        if let Some(h) = hervor {
            h.0.set(None);
        }
    };
    let herkunft = v.block(b.name()).map(|i| i.herkunft.clone());
    view! {
        <span
            class="blockknopf"
            role="button"
            tabindex="0"
            title=t!("im Blockbild hervorheben", "highlight in the block picture")
            on:click=setze.clone()
            on:mouseenter=setze
            on:mouseleave=raus
        >
            {blockname(b, herkunft.as_ref())}
        </span>
    }
    .into_any()
}
