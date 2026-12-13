//! Ein Teil als Formular (Teile als Bündel): Ein Klick auf ein Teil der obersten Ebene zeigt
//! rechts das Bündel seines Bausteins. Eingaben mit den Werten des Punkts, direkt
//! bearbeitbar (wie eine Zelle der Punkte-Tabelle); Ergebnisse grau; Nachweise mit
//! Auslastungsbalken; Auswahlen als Liste. ☆ an einer Größe macht sie zum Kennwert im Symbol
//! des Bausteins (`text … "{x}"`); die Teil-Box zeigt dann ihren Wert.

use dioxus::prelude::*;
use protokoll::{
    Art, Befehl, DateiPfad, PunktName, Punktsetzung, Symbolbild, Symbolform, Symboltextstueck,
    Teilfeld, Teilform, TeilformAnfrage, Zustand,
};

use super::eigenschaften::Karte;
use super::punkte::hilfe::anzeige;
use crate::aendern::{self, Ziel};
use crate::arbeit::{Abfrage, im_hintergrund, use_abfrage};
use crate::eingabe::{Umgerechnet, in_einheit};
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;
use crate::tasten::im_feld;

/// So viele Ergebnisse stehen, bevor „alle“ aufklappt.
const ERGEBNISSE_KURZ: usize = 5;

/// So viele Kennwerte (☆) passen in ein Symbol unter den Namen.
const KENNWERTE_HOECHSTENS: usize = 3;

/// Der Punkt, an dem die Formulare der Teile gelten (Kontext der Eigenschaften: Er bleibt
/// über neue Bilder hinweg gewählt). `None`: der erste Punkt der Datei.
#[derive(Clone, Copy)]
pub struct Teilpunkt(pub Signal<Option<PunktName>>);

/// Eine Zahl zum Zeigen, mit dem Dezimalzeichen der Sprache.
fn zahl(w: f64) -> String {
    crate::sprache::dezimal(&crate::format::zahl(w))
}

/// Die Größen, die Texte des Symbols nennen (`{x}`): die Kennwerte des Teils.
#[must_use]
pub fn kennwerte(symbol: Option<&Symbolbild>) -> Vec<String> {
    symbol
        .iter()
        .flat_map(|s| &s.formen)
        .flat_map(|f| match f {
            Symbolform::Text { stuecke, .. } => stuecke
                .iter()
                .filter_map(|s| match s {
                    Symboltextstueck::Groesse(g) => Some(g.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

/// Das Symbol mit `innen` als Kennwert dazu oder (`an` falsch) ohne ihn. Ohne Symbol entsteht
/// erst das Startsymbol (Rahmen, Name, Anschlüsse links und rechts).
///
/// # Errors
/// Wenn schon [`KENNWERTE_HOECHSTENS`] Kennwerte im Symbol stehen: ein Satz dazu.
pub fn symbol_mit_kennwert(
    symbol: Option<&Symbolbild>,
    anschluesse: &[String],
    innen: &str,
    an: bool,
) -> Result<Symbolbild, String> {
    let mut neu = symbol.cloned().unwrap_or_else(|| startsymbol(anschluesse));
    let nennt = |f: &Symbolform| {
        matches!(f, Symbolform::Text { stuecke, .. }
            if stuecke.iter().any(|s| matches!(s, Symboltextstueck::Groesse(g) if g == innen)))
    };
    if !an {
        neu.formen.retain(|f| !nennt(f));
        return Ok(neu);
    }
    let schon = kennwerte(Some(&neu)).len();
    if schon >= KENNWERTE_HOECHSTENS {
        return Err(t!(
            format!("Schon {KENNWERTE_HOECHSTENS} Kennwerte im Symbol: erst einen ☆ abwählen."),
            format!("Already {KENNWERTE_HOECHSTENS} key values in the symbol: unstar one first.")
        ));
    }
    // Unter dem Namen in der Mitte, einer unter dem anderen.
    let y = 28 + 20 * i32::try_from(schon).unwrap_or(0);
    neu.formen.push(Symbolform::Text {
        mitte: (0, y),
        hoehe: 16,
        inhalt: format!("{innen} = {{{innen}}}"),
        stuecke: vec![
            Symboltextstueck::Fest(format!("{innen} = ")),
            Symboltextstueck::Groesse(innen.to_owned()),
        ],
    });
    Ok(neu)
}

/// Rahmen, Name des Teils in der Mitte und die Anschlüsse links und rechts verteilt.
#[must_use]
pub fn startsymbol(anschluesse: &[String]) -> Symbolbild {
    let n = anschluesse.len();
    let links = n.div_ceil(2);
    let ort = |k: usize, m: usize| -> i32 {
        let m = i32::try_from(m).unwrap_or(1).max(1);
        let k = i32::try_from(k).unwrap_or(0);
        (-60 + 120 * (k + 1) / (m + 1)) / 10 * 10
    };
    Symbolbild {
        formen: vec![
            Symbolform::Rechteck {
                von: (-100, -80),
                bis: (100, 80),
                gefuellt: false,
            },
            Symbolform::Text {
                mitte: (0, 0),
                hoehe: 26,
                inhalt: "{name}".to_owned(),
                stuecke: vec![Symboltextstueck::Name],
            },
        ],
        plaetze: anschluesse
            .iter()
            .enumerate()
            .map(|(i, name)| {
                if i < links {
                    (name.clone(), (-100, ort(i, links)))
                } else {
                    (name.clone(), (100, ort(i - links, n - links)))
                }
            })
            .collect(),
    }
}

/// Die Eingaben eines Teils als Setzungen für ein anderes (`von` → `nach`): Werte, die der
/// Punkt beim einen nennt, beim anderen unter demselben Namen; Wahlen ebenso.
#[must_use]
pub fn uebertrag(von: &Teilform, nach: &str) -> Vec<Punktsetzung> {
    let pfad = |innen: &str| format!("{nach}{}{innen}", protokoll::PFAD_TRENNER);
    let mut liste: Vec<Punktsetzung> = von
        .eingaben
        .iter()
        .filter(|f| !f.folge)
        .filter_map(|f| {
            f.text.as_ref().map(|t| Punktsetzung::Wert {
                groesse: pfad(&f.innen),
                wert: t.clone(),
            })
        })
        .collect();
    liste.extend(von.auswahlen.iter().filter_map(|a| {
        a.gewaehlt.as_ref().map(|z| Punktsetzung::Wahl {
            auswahl: pfad(&a.innen),
            zeile: z.clone(),
        })
    }));
    liste
}

/// Der Befehl, der `aenderungen` in den Punkt des Formulars schreibt; ohne Punkt legt er den
/// ersten an.
#[must_use]
pub fn setzbefehl(punkt: Option<&PunktName>, aenderungen: Vec<Punktsetzung>) -> Befehl {
    if let Some(p) = punkt {
        Befehl::PunktWerte {
            punkt: p.to_string(),
            aenderungen,
        }
    } else {
        {
            let mut werte = Vec::new();
            let mut wahlen = Vec::new();
            for a in aenderungen {
                match a {
                    Punktsetzung::Wert { groesse, wert } => werte.push((groesse, wert)),
                    Punktsetzung::Wahl { auswahl, zeile } => wahlen.push((auswahl, zeile)),
                    Punktsetzung::OhneWert { .. } | Punktsetzung::OhneWahl { .. } => {}
                }
            }
            Befehl::PunktAnlegen {
                name: String::new(),
                werte,
                wahlen,
                ersetzen: false,
            }
        }
    }
}

/// Schreibt `aenderungen` in den Punkt des Formulars.
fn setze(
    fenster: &Fensterzustand,
    form: &Teilform,
    datei: &DateiPfad,
    aenderungen: Vec<Punktsetzung>,
    erledigt: &str,
) {
    if aenderungen.is_empty() {
        return;
    }
    aendern::fuehre(
        *fenster,
        Ziel {
            datei: datei.clone(),
            ebene: protokoll::Ebenenwahl::Oberste,
        },
        setzbefehl(form.punkt.as_ref(), aenderungen),
        erledigt,
    );
}

fn hole(
    (ordner, datei, teil, punkt, _): (
        Option<OrdnerZeiger>,
        DateiPfad,
        String,
        Option<PunktName>,
        protokoll::Ordnerstand,
    ),
) -> Option<Result<Teilform, String>> {
    let ordner = ordner?;
    Some(
        ordner
            .0
            .bestand()
            .teilform(&TeilformAnfrage { datei, teil, punkt })
            .map_err(|f| f.to_string()),
    )
}

/// Das Formular eines Teils der obersten Ebene.
#[component]
pub fn TeilFormular(
    karte: Karte,
    teil: String,
    baustein: String,
    symbol: Option<Symbolbild>,
    anschluesse: Vec<String>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Teilpunkt(mut punkt) = use_context::<Teilpunkt>();
    let mut alle = use_signal(|| false);
    let datei = karte.datei();
    let anfrage = {
        let (datei, teil) = (datei.clone(), teil.clone());
        move || {
            let p = fenster.projekt.read();
            (
                p.offen()
                    .map(|o| OrdnerZeiger(std::sync::Arc::clone(&o.projekt.ordner))),
                datei.clone(),
                teil.clone(),
                punkt(),
                (fenster.stand)(),
            )
        }
    };
    let form = use_abfrage(anfrage, hole);
    let f = match &*form.read() {
        Abfrage::Laeuft => {
            return rsx! { p { class: "rest", {t!("Lade das Teil …", "Loading the part …")} } };
        }
        Abfrage::Ausgefallen | Abfrage::Da(None) => {
            return rsx! { p { class: "fehler", {t!("Das Teil ließ sich nicht lesen.", "The part could not be read.")} } };
        }
        Abfrage::Da(Some(Err(e))) => return rsx! { p { class: "fehler", "{e}" } },
        Abfrage::Da(Some(Ok(f))) => f.clone(),
    };
    let sterne = kennwerte(symbol.as_ref());
    let ziel_baustein = karte.ziel_im_baustein(&baustein);
    let stern = use_callback(move |(innen, an): (String, bool)| {
        match symbol_mit_kennwert(symbol.as_ref(), &anschluesse, &innen, an) {
            Ok(neu) => aendern::fuehre(
                fenster,
                ziel_baustein.clone(),
                Befehl::Symbol(neu),
                if an {
                    t!(
                        "Kennwert im Symbol des Bausteins (gilt für jedes Teil; Strg+Z holt es zurück)",
                        "Key value in the component's symbol (applies to every part; Ctrl+Z brings it back)"
                    )
                } else {
                    t!(
                        "Kennwert aus dem Symbol genommen",
                        "Key value removed from the symbol"
                    )
                },
            ),
            Err(t) => fenster.aendern.clone().with_mut(|a| a.melde(t, true)),
        }
    });
    let gewaehlt = f
        .punkt
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_default();
    let n_ergebnisse = f.ergebnisse.len();
    let bearbeitbar = f.bearbeitbar;
    rsx! {
        div { class: "teilform",
            div { class: "teilform-kopf",
                h3 { class: "eigenschaft-titel", span { class: "name", "{f.teil}" } span { class: "rest", ": {f.baustein}" } }
                if !f.punkte.is_empty() {
                    label { class: "teilform-punkt", title: t!("Die Werte gelten an diesem Punkt; Änderungen schreiben in ihn (wie in der Punkte-Tabelle).", "The values hold at this point; changes write into it (as in the points table)."),
                        {t!("am Punkt ", "at point ")}
                        select {
                            onchange: move |e: FormEvent| {
                                let v = e.value();
                                punkt.set((!v.is_empty()).then(|| PunktName::neu(&v)));
                            },
                            for p in f.punkte.iter() {
                                option { key: "{p}", value: "{p}", selected: p.to_string() == gewaehlt, "{p}" }
                            }
                        }
                    }
                }
            }
            if !f.geschwister.is_empty() {
                p { class: "teilform-knoepfe",
                    for g in f.geschwister.iter().cloned() {
                        Geschwister { key: "{g}", form: f.clone(), datei: datei.clone(), geschwister: g, bearbeitbar }
                    }
                }
            }
            if let Some(h) = &f.hinweis {
                p { class: "rest teilform-hinweis", "{h}" }
            }
            h4 { {t!("Eingaben", "Inputs")}
                if let Some(p) = &f.punkt { span { class: "rest", {t!(format!(" am Punkt {p}"), format!(" at point {p}"))} } }
            }
            table { class: "teilform-tabelle",
                tbody {
                    for e in f.eingaben.iter() {
                        Eingabezeile { key: "{e.innen}|{e.text.clone().unwrap_or_default()}", feld: e.clone(), form: f.clone(), datei: datei.clone(), stern: sterne.contains(&e.innen), los_stern: stern, bearbeitbar }
                    }
                    for a in f.auswahlen.iter() {
                        tr { key: "auswahl:{a.innen}",
                            Namenszelle { innen: a.innen.clone(), beschreibung: String::new(), voll: a.auswahl.name.to_string(),
                                chip: Some(("art-auswahl", if a.auswahl.katalog.is_some() { t!("Katalog", "catalog") } else { t!("Auswahl", "choice") })) }
                            td { colspan: "2",
                                select { disabled: !bearbeitbar,
                                    onchange: {
                                        let (name, f2, datei) = (a.auswahl.name.to_string(), f.clone(), datei.clone());
                                        move |e: FormEvent| {
                                            let zeile = e.value();
                                            let s = if zeile.is_empty() { Punktsetzung::OhneWahl { auswahl: name.clone() } } else { Punktsetzung::Wahl { auswahl: name.clone(), zeile } };
                                            setze(&fenster, &f2, &datei, vec![s], t!("Zeile gewählt (Strg+Z holt die alte zurück)", "Row picked (Ctrl+Z brings the old one back)"));
                                        }
                                    },
                                    option { value: "", selected: a.gewaehlt.is_none(), "—" }
                                    for z in a.auswahl.zeilen.eintraege().iter().map(ToString::to_string) {
                                        option { key: "{z}", value: "{z}", selected: a.gewaehlt.as_deref() == Some(z.as_str()), "{z}" }
                                    }
                                }
                            }
                            td {}
                        }
                    }
                }
            }
            h4 { {t!("Ergebnisse", "Results")}
                if n_ergebnisse > ERGEBNISSE_KURZ {
                    " "
                    button { r#type: "button", class: "klein", onclick: move |_| { let a = !alle(); alle.set(a); },
                        if alle() { {t!("weniger", "fewer")} } else { {t!(format!("alle {n_ergebnisse}"), format!("all {n_ergebnisse}"))} }
                    }
                }
            }
            table { class: "teilform-tabelle ergebnisse",
                tbody {
                    for (i, e) in f.ergebnisse.iter().enumerate() {
                        if i < ERGEBNISSE_KURZ || alle() {
                            tr { key: "{e.innen}",
                                Namenszelle { innen: e.innen.clone(), beschreibung: e.info.beschreibung.clone(), voll: e.info.name.to_string(), chip: None }
                                td { class: "wert", {e.wert.map(zahl).or_else(|| e.text.as_deref().map(anzeige)).unwrap_or_else(|| "—".to_owned())} }
                                td { class: "einheit", {einheit_text(&e.info.einheit)} }
                                td { Stern { innen: e.innen.clone(), an: sterne.contains(&e.innen), los: stern, bearbeitbar } }
                            }
                        }
                    }
                }
            }
            if !f.nachweise.is_empty() {
                h4 { {t!("Nachweise", "Checks")} }
                table { class: "teilform-tabelle nachweise",
                    tbody {
                        for n in f.nachweise.iter() {
                            tr { key: "{n.innen}", class: if n.zustand == Some(Zustand::Verletzt) { "verletzt" } else { "" }, title: "{n.formel}",
                                td { class: "beschreibung", "{n.innen}" }
                                td { class: "balken", span { class: "balken-grund", span { class: "balken-wert", style: "width: {n.auslastung.map_or(0.0, |a| (a * 100.0).clamp(0.0, 100.0)):.0}%" } } }
                                td { class: "wert",
                                    {match (n.auslastung, n.zustand) {
                                        (Some(a), _) => crate::format::prozent(a),
                                        (None, Some(Zustand::Erfuellt)) => t!("erfüllt", "passes").to_owned(),
                                        (None, Some(Zustand::Verletzt)) => t!("verletzt", "fails").to_owned(),
                                        (None, None) => t!("nicht bewertet", "not evaluated").to_owned(),
                                    }}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Knöpfe „Werte von … holen“ und „Werte nach … geben“ für ein anderes Teil desselben
/// Bausteins.
#[component]
fn Geschwister(
    form: Teilform,
    datei: DateiPfad,
    geschwister: String,
    bearbeitbar: bool,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let g = geschwister;
    let holen = {
        let (form, datei, g) = (form.clone(), datei.clone(), g.clone());
        move |_| {
            let Some(ordner) = fenster
                .projekt
                .peek()
                .offen()
                .map(|o| std::sync::Arc::clone(&o.projekt.ordner))
            else {
                return;
            };
            let anfrage = TeilformAnfrage {
                datei: datei.clone(),
                teil: g.clone(),
                punkt: form.punkt.clone(),
            };
            let (form, datei, g) = (form.clone(), datei.clone(), g.clone());
            let _ = dioxus::dioxus_core::spawn_forever(async move {
                let von = im_hintergrund(move || ordner.bestand().teilform(&anfrage)).await;
                if let Some(Ok(von)) = von {
                    setze(
                        &fenster,
                        &form,
                        &datei,
                        uebertrag(&von, &form.teil),
                        &t!(
                            format!("Werte von {g} geholt (Strg+Z holt die alten zurück)"),
                            format!("Values taken from {g} (Ctrl+Z brings the old ones back)")
                        ),
                    );
                }
            });
        }
    };
    let geben = {
        let (form, datei, g) = (form.clone(), datei.clone(), g.clone());
        move |_| {
            setze(
                &fenster,
                &form,
                &datei,
                uebertrag(&form, &g),
                &t!(
                    format!("Werte nach {g} gegeben (Strg+Z holt die alten zurück)"),
                    format!("Values given to {g} (Ctrl+Z brings the old ones back)")
                ),
            );
        }
    };
    rsx! {
        button { r#type: "button", class: "klein", disabled: !bearbeitbar,
            title: t!(format!("Die Eingaben von {g} im Punkt hierher kopieren"), format!("Copy the inputs of {g} in the point here")),
            onclick: holen, {t!(format!("Werte von {g} holen"), format!("Take values from {g}"))}
        }
        button { r#type: "button", class: "klein", disabled: !bearbeitbar,
            title: t!(format!("Die Eingaben dieses Teils im Punkt nach {g} kopieren"), format!("Copy this part's inputs in the point to {g}")),
            onclick: geben, {t!(format!("Werte nach {g} geben"), format!("Give values to {g}"))}
        }
    }
}

/// Zelle mit Zeichen vorn (mono), Art als Chip und der Beschreibung klein darunter.
#[component]
fn Namenszelle(
    innen: String,
    beschreibung: String,
    voll: String,
    chip: Option<(&'static str, &'static str)>,
) -> Element {
    let titel = if beschreibung.is_empty() {
        voll.clone()
    } else {
        format!("{beschreibung} ({voll})")
    };
    rsx! {
        td { class: "beschreibung", title: "{titel}",
            span { class: "zeichen", "{innen}" }
            if let Some((klasse, text)) = chip {
                " "
                span { class: "art-chip {klasse}", "{text}" }
            }
            if !beschreibung.is_empty() {
                span { class: "klein", "{beschreibung}" }
            }
        }
    }
}

/// ☆ oder ★: Kennwert im Symbol des Bausteins.
#[component]
fn Stern(innen: String, an: bool, los: Callback<(String, bool)>, bearbeitbar: bool) -> Element {
    let titel = if an {
        t!(
            "Kein Kennwert mehr in der Teil-Box",
            "No longer a key value in the part box"
        )
    } else {
        t!(
            "Als Kennwert in die Teil-Box (schreibt einen Text ins Symbol des Bausteins)",
            "Show as key value in the part box (writes a text into the component's symbol)"
        )
    };
    rsx! {
        button { r#type: "button", class: if an { "stern an" } else { "stern" }, title: titel, disabled: !bearbeitbar,
            onclick: move |_| los.call((innen.clone(), !an)),
            if an { "★" } else { "☆" }
        }
    }
}

/// Die Einheit zum Zeigen: dimensionslos ohne.
fn einheit_text(e: &str) -> String {
    if e.trim() == "1" {
        String::new()
    } else {
        crate::format::einheit_schoen(e)
    }
}

/// Eine Zeile der Eingaben: Beschreibung und Zeichen, Wertfeld, Einheit, ☆.
#[component]
fn Eingabezeile(
    feld: Teilfeld,
    form: Teilform,
    datei: DateiPfad,
    stern: bool,
    los_stern: Callback<(String, bool)>,
    bearbeitbar: bool,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let e = &feld;
    let roh = e.text.clone().unwrap_or_default();
    let alt = anzeige(&roh);
    let mut wert = use_signal(|| alt.clone());
    let platzhalter = e.wert.map(zahl).unwrap_or_default();
    let chip = match e.info.art {
        Art::Waehlbar => ("art-waehlbar", t!("wählbar", "design")),
        Art::Abzudecken => ("art-abzudecken", t!("Vorgabe", "demand")),
        Art::Unsicher => ("art-unsicher", t!("unsicher", "uncertain")),
        Art::Folgt => ("art-folgt", t!("vorgeben", "give")),
    };
    let titel = if e.folge {
        t!(
            "Folgt am Punkt schon aus den übrigen Werten (taugt als Startwert)",
            "Already follows from the other values at the point (serves as a start value)"
        )
        .to_owned()
    } else if e.text.is_none() && e.wert.is_some() {
        t!(
            format!("Der Punkt nennt sie nicht; aus seinen Werten folgt {platzhalter}"),
            format!("The point does not name it; its values give {platzhalter}")
        )
    } else {
        e.info.name.to_string()
    };
    // Enter und das folgende `change` schicken denselben Wert nur einmal.
    let mut gesendet = use_signal(|| None::<String>);
    let mut setze_wert = {
        let (groesse, einheit) = (e.info.name.to_string(), e.info.einheit.clone());
        move || {
            let eingabe = wert.peek().trim().to_owned();
            let neu = match in_einheit(&eingabe, &einheit) {
                Umgerechnet::Zahl(t) => t,
                Umgerechnet::OhneEinheit => eingabe,
                Umgerechnet::Fehler(f) => {
                    fenster.aendern.clone().with_mut(|a| a.melde(f, true));
                    return;
                }
            };
            let neu = protokoll::dezimalpunkt(&neu).into_owned();
            if neu == roh || gesendet.peek().as_deref() == Some(neu.as_str()) {
                return;
            }
            gesendet.set(Some(neu.clone()));
            let s = if neu.is_empty() {
                Punktsetzung::OhneWert {
                    groesse: groesse.clone(),
                }
            } else {
                Punktsetzung::Wert {
                    groesse: groesse.clone(),
                    wert: neu,
                }
            };
            setze(
                &fenster,
                &form,
                &datei,
                vec![s],
                t!(
                    "Wert gesetzt (Strg+Z holt ihn zurück)",
                    "Value set (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    let setze_wert = use_callback(move |()| setze_wert());
    rsx! {
        tr {
            Namenszelle { innen: e.innen.clone(), beschreibung: e.info.beschreibung.clone(), voll: e.info.name.to_string(), chip: Some(chip) }
            td { class: "wertfeld",
                input { r#type: "text", class: if e.folge { "teilform-wert folge" } else { "teilform-wert" },
                    value: "{wert}", placeholder: "{platzhalter}", title: "{titel}", disabled: !bearbeitbar,
                    oninput: move |ev| wert.set(ev.value()),
                    onchange: move |_| setze_wert.call(()),
                    onkeydown: move |ev: KeyboardEvent| {
                        im_feld(&ev);
                        match ev.key() {
                            Key::Enter => setze_wert.call(()),
                            Key::Escape => wert.set(alt.clone()),
                            _ => {}
                        }
                    },
                }
            }
            td { class: "einheit", {einheit_text(&e.info.einheit)} }
            td { Stern { innen: e.innen.clone(), an: stern, los: los_stern, bearbeitbar } }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kennwert_an_und_ab() {
        let ports = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let mit = symbol_mit_kennwert(None, &ports, "T", true).unwrap();
        assert_eq!(kennwerte(Some(&mit)), vec!["T".to_owned()]);
        assert_eq!(mit.plaetze.len(), 3);
        // Zwei links, einer rechts.
        assert_eq!(mit.plaetze[0].1.0, -100);
        assert_eq!(mit.plaetze[2].1.0, 100);
        let ohne = symbol_mit_kennwert(Some(&mit), &ports, "T", false).unwrap();
        assert!(kennwerte(Some(&ohne)).is_empty());
        let mut voll = mit;
        for g in ["U", "V"] {
            voll = symbol_mit_kennwert(Some(&voll), &ports, g, true).unwrap();
        }
        assert!(symbol_mit_kennwert(Some(&voll), &ports, "W", true).is_err());
    }

    #[test]
    fn ohne_punkt_legt_einen_an() {
        let s = vec![
            Punktsetzung::Wert {
                groesse: "s1.T".into(),
                wert: "2".into(),
            },
            Punktsetzung::OhneWert {
                groesse: "s1.U".into(),
            },
        ];
        match setzbefehl(None, s.clone()) {
            Befehl::PunktAnlegen { werte, wahlen, .. } => {
                assert_eq!(werte, vec![("s1.T".to_owned(), "2".to_owned())]);
                assert!(wahlen.is_empty());
            }
            anders => panic!("{anders:?}"),
        }
        assert!(matches!(
            setzbefehl(Some(&PunktName::neu("P")), s),
            Befehl::PunktWerte { .. }
        ));
    }
}
