//! Ein Teil als Formular (Teile als Bündel, Variante A): Ein Klick auf ein Teil zeigt rechts
//! das ganze Bündel seines Bausteins. Eingaben mit den Werten des Punkts, direkt bearbeitbar
//! (wie eine Zelle im Punkte-Gitter); Ergebnisse grau; Nachweise mit Auslastungsbalken;
//! Auswahlen als Auswahlfeld. ☆ an einer Größe macht sie zum Kennwert im Symbol des
//! Bausteins (`text … "{x}"`), der Kurzstatus der Teil-Box zeigt dann ihren Wert.

use leptos::prelude::*;
use leptos_router::NavigateOptions;
use leptos_router::hooks::{use_location, use_navigate, use_query_map};
use protokoll::{
    Art, Befehl, DateiPfad, PunktName, Punktsetzung, Symbolbild, Symbolform, Symboltextstueck,
    Teilfeld, Teilform, TeilformAnfrage, Zustand,
};

use crate::api;
use crate::ebenenbild::PUNKT_SCHLUESSEL;
use crate::werkbank::Werkstand;
use crate::zeichnen::Bearbeiten;

/// So viele Ergebnisse stehen, bevor „alle“ aufklappt.
const ERGEBNISSE_KURZ: usize = 5;

/// So viele Kennwerte (☆) passen in ein Symbol unter den Namen.
const KENNWERTE_HOECHSTENS: usize = 3;

/// Eine Zahl zum Zeigen, mit Dezimalkomma im Deutschen.
fn zahl(w: f64) -> String {
    crate::sprache::dezimal(&crate::format::zahl(w))
}

/// Ein Text aus dem Punkt (Zahl wie geschrieben) zum Zeigen.
fn anzeige(text: &str) -> String {
    crate::gitter::anzeige(text)
}

/// Die Größen, die Texte des Symbols nennen (`{x}`): die Kennwerte des Teils.
fn kennwerte(symbol: Option<&Symbolbild>) -> Vec<String> {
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
fn symbol_mit_kennwert(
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

/// Rahmen, Name des Teils oben und die Anschlüsse links und rechts verteilt.
fn startsymbol(anschluesse: &[String]) -> Symbolbild {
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
pub(crate) fn uebertrag(von: &Teilform, nach: &str) -> Vec<Punktsetzung> {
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

/// Was ein Klick an einem Teil ändert.
#[derive(Clone, Copy)]
struct Formstand {
    datei: Memo<DateiPfad>,
    bearbeiten: Option<Bearbeiten>,
}

impl Formstand {
    /// Setzt Werte im Punkt; ohne Punkt legt es den ersten an.
    fn setze(self, form: &Teilform, aenderungen: Vec<Punktsetzung>, erledigt: &str) {
        let Some(b) = self.bearbeiten else {
            return;
        };
        if aenderungen.is_empty() {
            return;
        }
        let befehl = match &form.punkt {
            Some(p) => Befehl::PunktWerte {
                punkt: p.to_string(),
                aenderungen,
            },
            None => Befehl::PunktAnlegen {
                name: String::new(),
                werte: aenderungen
                    .iter()
                    .filter_map(|a| match a {
                        Punktsetzung::Wert { groesse, wert } => {
                            Some((groesse.clone(), wert.clone()))
                        }
                        _ => None,
                    })
                    .collect(),
                wahlen: aenderungen
                    .iter()
                    .filter_map(|a| match a {
                        Punktsetzung::Wahl { auswahl, zeile } => {
                            Some((auswahl.clone(), zeile.clone()))
                        }
                        _ => None,
                    })
                    .collect(),
                ersetzen: false,
            },
        };
        b.fuehre_in(self.datei.get_untracked(), befehl, erledigt);
    }
}

/// Das Formular eines Teils der obersten Ebene.
#[component]
#[expect(
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    reason = "Kopf, Eingaben, Ergebnisse und Nachweise teilen dieselben Signale; Leptos-Eigenschaften"
)]
pub(crate) fn TeilFormular(
    datei: Memo<DateiPfad>,
    teil: String,
    symbol: Option<Symbolbild>,
    anschluesse: Vec<String>,
    /// Anschlüsse kompakt: verbunden, offen, Text.
    anschluss_kurz: (usize, usize, String),
) -> impl IntoView {
    let abfrage = use_query_map();
    let navigate = StoredValue::new(use_navigate());
    let ort = use_location();
    let werkstand = use_context::<Werkstand>();
    let bearbeiten = use_context::<Bearbeiten>();
    let punkt = Memo::new(move |_| {
        abfrage.with(|q| {
            q.get_str(PUNKT_SCHLUESSEL)
                .filter(|p| !p.is_empty())
                .map(PunktName::neu)
        })
    });
    let stand = Formstand { datei, bearbeiten };
    let teil_q = teil.clone();
    let form = Resource::new(
        move || {
            (
                datei.get(),
                teil_q.clone(),
                punkt.get(),
                werkstand.map(|w| w.stand.get()),
            )
        },
        |(datei, teil, punkt, _)| api::teilform_holen(TeilformAnfrage { datei, teil, punkt }),
    );
    // Das zuletzt geladene Formular bleibt stehen, bis das nächste da ist (kein Flackern).
    let geladen = RwSignal::new(None::<Result<Teilform, String>>);
    Effect::new(move |_| match form.get() {
        Some(Ok(Ok(f))) => geladen.set(Some(Ok(f))),
        Some(Ok(Err(f))) => geladen.set(Some(Err(f.to_string()))),
        Some(Err(f)) => geladen.set(Some(Err(f.to_string()))),
        None => {}
    });
    let waehle_punkt = move |name: String| {
        let mut q = abfrage.get_untracked();
        q.remove(PUNKT_SCHLUESSEL);
        if !name.is_empty() {
            q.insert(PUNKT_SCHLUESSEL, name);
        }
        navigate.with_value(|n| {
            n(
                &format!("{}{}", ort.pathname.get_untracked(), q.to_query_string()),
                NavigateOptions {
                    replace: true,
                    scroll: false,
                    ..NavigateOptions::default()
                },
            );
        });
    };
    let alle = RwSignal::new(false);
    let symbol = StoredValue::new(symbol);
    let anschluesse = StoredValue::new(anschluesse);
    move || {
        let f = match geladen.get() {
            None => {
                return view! { <p class="rest">{t!("Lade das Teil …", "Loading the part …")}</p> }
                    .into_any();
            }
            Some(Err(e)) => return view! { <p class="fehler">{e}</p> }.into_any(),
            Some(Ok(f)) => f,
        };
        let sterne = symbol.with_value(|s| kennwerte(s.as_ref()));
        let stern = {
            let baustein = f.baustein.clone();
            let sterne = sterne.clone();
            move |innen: String| {
                let an = !sterne.contains(&innen);
                let titel = if an {
                    t!(
                        "Als Kennwert in die Teil-Box (schreibt einen Text ins Symbol des Bausteins)",
                        "Show as key value in the part box (writes a text into the component's symbol)"
                    )
                } else {
                    t!(
                        "Kein Kennwert mehr in der Teil-Box",
                        "No longer a key value in the part box"
                    )
                };
                let baustein = baustein.clone();
                let klick = {
                    let innen = innen.clone();
                    move |_| {
                        let Some(b) = bearbeiten else { return };
                        let neu = symbol.with_value(|s| {
                            anschluesse
                                .with_value(|a| symbol_mit_kennwert(s.as_ref(), a, &innen, an))
                        });
                        match neu {
                            Ok(neu) => b.fuehre_im_baustein(
                                &baustein,
                                Befehl::Symbol(neu),
                                if an {
                                    t!("Kennwert im Symbol des Bausteins (gilt für jedes Teil; Strg+Z holt es zurück)", "Key value in the component's symbol (applies to every part; Ctrl+Z brings it back)")
                                } else {
                                    t!("Kennwert aus dem Symbol genommen", "Key value removed from the symbol")
                                },
                            ),
                            Err(t) => b.melde(t, true),
                        }
                    }
                };
                view! {
                    <button type="button" class="stern" class:an=!an data-stern=innen.clone() title=titel on:click=klick
                        disabled=bearbeiten.is_none()>{if an { "☆" } else { "★" }}</button>
                }
            }
        };
        let punkte = f.punkte.clone();
        let gewaehlt = f
            .punkt
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        let punktwahl = (!punkte.is_empty()).then(|| {
            let optionen = punkte
                .iter()
                .map(|p| {
                    let n = p.to_string();
                    view! { <option value=n.clone() selected=n == gewaehlt>{n.clone()}</option> }
                })
                .collect_view();
            view! {
                <label class="teilform-punkt" title=t!("Die Werte gelten an diesem Punkt; Änderungen schreiben in ihn (wie im Punkte-Gitter).", "The values hold at this point; changes write into it (as in the points grid).")>
                    {t!("am Punkt ", "at point ")}
                    <select data-teilform-punkt on:change=move |ev| waehle_punkt(event_target_value(&ev))>{optionen}</select>
                </label>
            }
        });
        let form_s = StoredValue::new(f.clone());
        let geschwister = f
            .geschwister
            .iter()
            .map(|g| {
                let holen = {
                    let g = g.clone();
                    move |_| {
                        let g = g.clone();
                        let teil = form_s.with_value(|f| f.teil.clone());
                        leptos::task::spawn_local(async move {
                            let von_teil = TeilformAnfrage { datei: datei.get_untracked(), teil: g.clone(), punkt: punkt.get_untracked() };
                            if let Ok(Ok(von)) = api::teilform_holen(von_teil).await {
                                let aenderungen = uebertrag(&von, &teil);
                                if let Some(f) = form_s.try_get_value() {
                                    stand.setze(&f, aenderungen, &t!(format!("Werte von {g} geholt (Strg+Z holt die alten zurück)"), format!("Values taken from {g} (Ctrl+Z brings the old ones back)")));
                                }
                            }
                        });
                    }
                };
                let geben = {
                    let g = g.clone();
                    move |_| {
                        form_s.with_value(|f| {
                            stand.setze(f, uebertrag(f, &g), &t!(format!("Werte nach {g} gegeben (Strg+Z holt die alten zurück)"), format!("Values given to {g} (Ctrl+Z brings the old ones back)")));
                        });
                    }
                };
                view! {
                    <button type="button" data-knopf="werte-holen" disabled=bearbeiten.is_none() title=t!(format!("Die Eingaben von {g} im Punkt hierher kopieren"), format!("Copy the inputs of {g} in the point here")) on:click=holen>{t!(format!("Werte von {g} holen"), format!("Take values from {g}"))}</button>
                    <button type="button" data-knopf="werte-geben" disabled=bearbeiten.is_none() title=t!(format!("Die Eingaben dieses Teils im Punkt nach {g} kopieren"), format!("Copy this part's inputs in the point to {g}")) on:click=geben>{t!(format!("Werte nach {g} geben"), format!("Give values to {g}"))}</button>
                }
            })
            .collect_view();
        let eingaben = f
            .eingaben
            .iter()
            .map(|e| eingabezeile(e, form_s, &stand, &stern))
            .collect_view();
        let auswahlen = f
            .auswahlen
            .iter()
            .map(|a| {
                let name = a.auswahl.name.to_string();
                let gewaehlt = a.gewaehlt.clone().unwrap_or_default();
                let optionen = a
                    .auswahl
                    .zeilen
                    .eintraege()
                    .iter()
                    .map(|z| {
                        let z = z.to_string();
                        view! { <option value=z.clone() selected=z == gewaehlt>{z.clone()}</option> }
                    })
                    .collect_view();
                let art = if a.auswahl.katalog.is_some() { t!("Katalog", "catalog") } else { t!("Auswahl", "choice") };
                view! {
                    <tr data-teilform-auswahl=a.innen.clone()>
                        {namenszelle(&a.innen, "", a.auswahl.name.als_str(), Some(("art-auswahl", art)))}
                        <td colspan="2">
                            <select disabled=bearbeiten.is_none() on:change=move |ev| {
                                let zeile = event_target_value(&ev);
                                let s = if zeile.is_empty() { Punktsetzung::OhneWahl { auswahl: name.clone() } } else { Punktsetzung::Wahl { auswahl: name.clone(), zeile } };
                                form_s.with_value(|f| stand.setze(f, vec![s], t!("Zeile gewählt (Strg+Z holt die alte zurück)", "Row picked (Ctrl+Z brings the old one back)")));
                            }>
                                <option value="" selected=gewaehlt.is_empty()>"—"</option>
                                {optionen}
                            </select>
                        </td>
                        <td></td>
                    </tr>
                }
            })
            .collect_view();
        let n_ergebnisse = f.ergebnisse.len();
        let ergebnisse = f
            .ergebnisse
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, e)| {
                let wert = e.wert.map(zahl).or_else(|| e.text.as_deref().map(anzeige));
                let einheit = einheit_text(&e.info.einheit);
                let stern = stern.clone();
                let spaeter = i >= ERGEBNISSE_KURZ;
                view! {
                    <tr class:verborgen=move || spaeter && !alle.get() data-teilform-ergebnis=e.innen.clone()>
                        {namenszelle(&e.innen, &e.info.beschreibung, e.info.name.als_str(), None)}
                        <td class="wert">{wert.unwrap_or_else(|| "—".to_owned())}</td>
                        <td class="einheit">{einheit}</td>
                        <td>{stern(e.innen.clone())}</td>
                    </tr>
                }
            })
            .collect_view();
        let nachweise = f
            .nachweise
            .iter()
            .map(|n| {
                let verletzt = n.zustand == Some(Zustand::Verletzt);
                let breite = n.auslastung.map_or(0.0, |a| (a * 100.0).clamp(0.0, 100.0));
                let text = match (n.auslastung, n.zustand) {
                    (Some(a), _) => crate::format::prozent(a),
                    (None, Some(Zustand::Erfuellt)) => t!("erfüllt", "passes").to_owned(),
                    (None, Some(Zustand::Verletzt)) => t!("verletzt", "fails").to_owned(),
                    (None, None) => t!("nicht bewertet", "not evaluated").to_owned(),
                };
                view! {
                    <tr class:verletzt=verletzt data-teilform-nachweis=n.innen.clone() title=n.formel.clone()>
                        <td class="beschreibung">{n.innen.clone()}</td>
                        <td class="balken"><span class="balken-grund"><span class="balken-wert" style=format!("width: {breite:.0}%")></span></span></td>
                        <td class="wert">{text}</td>
                    </tr>
                }
            })
            .collect_view();
        let hat_nachweise = !f.nachweise.is_empty();
        let hat_auswahlen = !f.auswahlen.is_empty();
        view! {
            <div class="teilform" data-teilform=f.teil.clone()>
                <div class="teilform-kopf">
                    <h3 class="eigenschaft-titel"><span class="name">{f.teil.clone()}</span> <span class="rest">{format!(": {}", f.baustein)}</span></h3>
                    {punktwahl}
                </div>
                {(!f.geschwister.is_empty()).then(|| view! { <p class="teilform-knoepfe">{geschwister}</p> })}
                {(!anschluss_kurz.2.is_empty()).then(|| view! {
                    <h4>{t!("Anschlüsse", "Ports")} <span class="rest">{t!(format!(" {} verbunden · {} offen", anschluss_kurz.0, anschluss_kurz.1), format!(" {} connected · {} open", anschluss_kurz.0, anschluss_kurz.1))}</span></h4>
                    <p class="teilform-anschluesse">{anschluss_kurz.2.clone()}</p>
                })}
                {f.hinweis.clone().map(|h| view! { <p class="rest teilform-hinweis">{h}</p> })}
                <h4>{t!("Eingaben", "Inputs")} <span class="rest">{f.punkt.as_ref().map(|p| t!(format!(" am Punkt {p}"), format!(" at point {p}")))}</span></h4>
                <table class="teilform-tabelle eingaben">{eingaben}{hat_auswahlen.then_some(auswahlen)}</table>
                <h4>{t!("Ergebnisse", "Results")}
                    {(n_ergebnisse > ERGEBNISSE_KURZ).then(|| view! {
                        " " <button type="button" class="klein" data-knopf="ergebnisse-alle" on:click=move |_| alle.update(|a| *a = !*a)>
                            {move || if alle.get() { t!("weniger", "fewer").to_owned() } else { t!(format!("alle {n_ergebnisse}"), format!("all {n_ergebnisse}")) }}
                        </button>
                    })}
                </h4>
                <table class="teilform-tabelle ergebnisse">{ergebnisse}</table>
                {hat_nachweise.then(|| view! {
                    <h4>{t!("Nachweise", "Checks")}</h4>
                    <table class="teilform-tabelle nachweise">{nachweise}</table>
                })}
            </div>
        }
        .into_any()
    }
}

/// Zelle mit Zeichen vorn (mono), Art als Chip und der Beschreibung klein darunter.
fn namenszelle(
    innen: &str,
    beschreibung: &str,
    voll: &str,
    chip: Option<(&'static str, &'static str)>,
) -> impl IntoView + use<> {
    let chip = chip.map(|(klasse, text)| {
        view! { <span class=format!("art-chip {klasse}")>{text}</span> }
    });
    let titel = if beschreibung.is_empty() {
        voll.to_owned()
    } else {
        format!("{beschreibung} ({voll})")
    };
    view! {
        <td class="beschreibung" title=titel>
            <span class="zeichen">{innen.to_owned()}</span> {chip}
            {(!beschreibung.is_empty()).then(|| view! { <span class="klein">{beschreibung.to_owned()}</span> })}
        </td>
    }
}

/// Die Einheit zum Zeigen: dimensionslos ohne.
fn einheit_text(e: &str) -> String {
    if e.trim() == "1" {
        String::new()
    } else {
        e.to_owned()
    }
}

/// Eine Zeile der Eingaben: Beschreibung und Zeichen, Wertfeld, Einheit, Art, ☆.
fn eingabezeile<S, V>(
    e: &Teilfeld,
    form: StoredValue<Teilform>,
    stand: &Formstand,
    stern: &S,
) -> impl IntoView + use<S, V>
where
    S: Fn(String) -> V,
    V: IntoView,
{
    let stand = *stand;
    let alt = e.text.as_deref().map(anzeige).unwrap_or_default();
    let platzhalter = e.wert.map(zahl).unwrap_or_default();
    let chip = match e.info.art {
        Art::Waehlbar => ("art-waehlbar", t!("wählbar", "design")),
        Art::Abzudecken => ("art-abzudecken", t!("Vorgabe", "demand")),
        Art::Unsicher => ("art-unsicher", t!("unsicher", "uncertain")),
        Art::Folgt => ("art-folgt", t!("vorgeben", "give")),
    };
    let groesse = e.info.name.to_string();
    let einheit = e.info.einheit.clone();
    let alt2 = alt.clone();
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
    view! {
        <tr data-teilform-eingabe=e.innen.clone()>
            {namenszelle(&e.innen, &e.info.beschreibung, e.info.name.als_str(), Some(chip))}
            <td class="wertfeld">
                <input type="text" class="teilform-wert" class:folge=e.folge prop:value=alt placeholder=platzhalter title=titel
                    disabled=stand.bearbeiten.is_none()
                    on:input:target=move |ev| crate::eingabe::beim_tippen(&ev.target())
                    on:change:target=move |ev| {
                        let neu = match crate::eingabe::beim_verlassen(&ev.target(), &einheit) {
                            crate::eingabe::Umgerechnet::Zahl(t) => t,
                            crate::eingabe::Umgerechnet::OhneEinheit => ev.target().value().trim().to_owned(),
                            crate::eingabe::Umgerechnet::Fehler(_) => return,
                        };
                        if neu == alt2 {
                            return;
                        }
                        let s = if neu.is_empty() {
                            Punktsetzung::OhneWert { groesse: groesse.clone() }
                        } else {
                            Punktsetzung::Wert { groesse: groesse.clone(), wert: neu }
                        };
                        form.with_value(|f| stand.setze(f, vec![s], t!("Wert gesetzt (Strg+Z holt ihn zurück)", "Value set (Ctrl+Z brings it back)")));
                    }
                    on:keydown=move |ev| {
                        if ev.key() == "Enter" {
                            use web_sys::wasm_bindgen::JsCast as _;
                            if let Some(e) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
                                let _ = e.blur();
                            }
                        }
                    }/>
            </td>
            <td class="einheit">{einheit_text(&e.info.einheit)}</td>
            <td>{stern(e.innen.clone())}</td>
        </tr>
    }
}
