//! Rechte Spalte der Vorwahl Bauen (M18 B6): was der Kern über das gewählte Element weiß,
//! nur lesend. Beschreibung und Formelzeichen nebeneinander.

use leptos::prelude::*;
use protokoll::{BlockForm, Blockinhalt, Ebenenelement, Ebenenknoten, Wertart, Wertemenge};

use crate::ebenenbild::{Bildstand, Wahl};
use crate::teile::{art, bereich_text};
use crate::zeichnen::{Bearbeiten, art_aus, art_wert, arten};
use protokoll::{Befehl, BlockInfo, Blockstufe, GroesseInfo, Groessenangaben};

fn zeile(name: &'static str, wert: String) -> impl IntoView + use<> {
    view! { <tr><th>{name}</th><td>{wert}</td></tr> }
}

fn form_wort(f: BlockForm) -> &'static str {
    match f {
        BlockForm::Abhaengigkeit => t!(
            "Abhängigkeit (Wissen ohne Zahl)",
            "Dependency (knowledge without numbers)"
        ),
        BlockForm::Waage => t!(
            "Waage (Wissen ohne Zahl)",
            "Balance (knowledge without numbers)"
        ),
        BlockForm::Staerke => t!("Stärke (Potenzgesetz)", "Scaling (power law)"),
        BlockForm::Gleichung => t!("Gleichung", "Equation"),
        BlockForm::Ungleichung => t!("Ungleichung (Nachweis)", "Inequality (check)"),
        BlockForm::Fallblock => t!("Fallblock", "Case block"),
        BlockForm::Kennlinie => t!("Kennlinie", "Curve"),
        BlockForm::Katalog => t!("Katalogspalte", "Catalog column"),
    }
}

fn menge_text(m: &Wertemenge, wa: Wertart) -> String {
    let menge = match m {
        Wertemenge::Stetig => t!("stetig", "continuous").to_owned(),
        Wertemenge::Ganz => t!("ganzzahlig", "integer").to_owned(),
        Wertemenge::Liste(w) => t!(
            format!(
                "nur {}",
                w.iter()
                    .map(|x| crate::format::zahl(*x))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!(
                "only {}",
                w.iter()
                    .map(|x| crate::format::zahl(*x))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        ),
    };
    let vorzeichen = match wa {
        Wertart::Positiv => t!("positiv", "positive"),
        Wertart::MitVorzeichen => t!("mit Vorzeichen", "signed"),
    };
    format!("{menge}, {vorzeichen}")
}

#[expect(clippy::too_many_lines, reason = "eine Ansicht je Art des Elements")]
fn inhalt(k: &Ebenenknoten) -> AnyView {
    let zeilen = if k.zeilen.erste == k.zeilen.letzte {
        format!("{}", k.zeilen.erste)
    } else {
        t!(
            format!("{} bis {}", k.zeilen.erste, k.zeilen.letzte),
            format!("{} to {}", k.zeilen.erste, k.zeilen.letzte)
        )
    };
    match &k.element {
        Ebenenelement::Werkzeug(w) => {
            let art = crate::werkzeugrahmen::eintrag(w.art);
            view! {
                <h3 class="eigenschaft-titel">
                    <span class="beschreibung">{w.beschreibung.clone().unwrap_or_default()}</span>
                    " " <span class="name">{w.name.clone()}</span>
                </h3>
                <table class="eigenschaften">
                    {zeile((art.name)(), w.name.clone())}
                    {zeile(t!("Zeilen", "Lines"), zeilen)}
                </table>
                <p class="rest">{t!("Doppelklick auf den Knoten öffnet das Werkzeug.", "Double-click the node to open the tool.")}</p>
            }
            .into_any()
        }
        Ebenenelement::Groesse(g) => view! {
            <h3 class="eigenschaft-titel">
                <span class="beschreibung">{g.beschreibung.clone()}</span>
                " " <span class="name">{g.name.to_string()}</span>
            </h3>
            <table class="eigenschaften">
                {zeile(t!("Größe", "Quantity"), g.name.to_string())}
                {zeile(t!("Beschreibung", "Description"), g.beschreibung.clone())}
                {zeile(t!("Einheit", "Unit"), g.einheit.clone())}
                {zeile(t!("Art", "Kind"), match art(g.art) { "" => t!("folgt aus dem Modell", "follows from the model").to_owned(), a => a.to_owned() })}
                {zeile(t!("Bereich", "Range"), match bereich_text(g.bereich) { b if b.is_empty() => t!("ohne", "none").to_owned(), b => b })}
                {zeile(t!("Wertemenge", "Value set"), menge_text(&g.menge, g.wertart))}
                {g.anschluss.then(|| zeile(t!("Anschluss", "Port"), t!("ja, am Rand jedes Teils", "yes, at the edge of every part").to_owned()))}
                {zeile(t!("Zeilen", "Lines"), zeilen)}
            </table>
        }
        .into_any(),
        Ebenenelement::Block(b) => {
            let text = match &b.inhalt {
                Blockinhalt::Formel => b.formel.clone(),
                Blockinhalt::Faelle { faelle, .. } => faelle
                    .eintraege()
                    .iter()
                    .map(|f| format!("{}: {}", f.name, f.gleichung))
                    .collect::<Vec<_>>()
                    .join("\n"),
                Blockinhalt::Kennlinie(k) => t!(format!("{} über {}", k.y, k.x), format!("{} over {}", k.y, k.x)),
                Blockinhalt::Katalogspalte { katalog, spalte } => {
                    t!(format!("Spalte {spalte} aus Katalog {katalog}"), format!("Column {spalte} from catalog {katalog}"))
                }
            };
            view! {
                <h3 class="eigenschaft-titel"><span class="name">{b.name.to_string()}</span></h3>
                <table class="eigenschaften">
                    {zeile("Block", b.name.to_string())}
                    {zeile(t!("Wissensform", "Form of knowledge"), form_wort(b.form).to_owned())}
                    {zeile(t!("Zeilen", "Lines"), zeilen)}
                </table>
                <pre class="block-inhalt">{text}</pre>
            }
            .into_any()
        }
        Ebenenelement::Auswahl(a) => {
            let werte = a
                .zeilen
                .eintraege()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            view! {
                <h3 class="eigenschaft-titel"><span class="name">{a.name.to_string()}</span></h3>
                <table class="eigenschaften">
                    {zeile(if a.katalog.is_some() { t!("Katalog", "Catalog") } else { t!("Auswahl", "Choice") }, a.name.to_string())}
                    {zeile(t!("Zeilen der Wahl", "Rows of the pick"), werte)}
                    {zeile(t!("Zeilen", "Lines"), zeilen)}
                </table>
            }
            .into_any()
        }
        Ebenenelement::Teil {
            name,
            baustein,
            verwendungen,
            gleichgesetzt,
            aussen_benutzt,
            anschluesse,
            ..
        } => {
            let bearbeiten = use_context::<Bearbeiten>();
            let plaetze = anschluesse
                .iter()
                .map(|a| {
                    let trennen = bearbeiten.filter(|_| a.aussen.is_some()).map(|b| {
                        let teil = name.to_string();
                        let innen = a.name.clone();
                        view! {
                            <button type="button" class="trennen" data-trennen=innen.clone() title=t!("Übergabe lösen", "Release the hand-over")
                                on:click=move |_| b.fuehre(Befehl::Trennen { teil: teil.clone(), innen: innen.clone() }, t!("Getrennt", "Separated"))>"×"</button>
                        }
                    });
                    let rechts = a.aussen.as_ref().map_or_else(
                        || view! { <span class="rest">{t!("offen", "open")}</span> }.into_any(),
                        |g| view! { "= "<span class="name">{g.to_string()}</span> " " {trennen} }.into_any(),
                    );
                    let art = if a.anschluss { t!("Anschluss", "Port") } else { t!("kein Anschluss, von außen benutzt", "no port, used from outside") };
                    view! {
                        <tr class:gestrichelt=!a.anschluss data-platz=a.name.clone() title=art>
                            <td class="name">{a.name.clone()}</td>
                            <td>{a.beschreibung.clone()}</td>
                            <td>{rechts}</td>
                        </tr>
                    }
                })
                .collect_view();
            let anschluesse_view = (!anschluesse.is_empty()).then(|| view! {
                <h4>{t!("Anschlüsse", "Ports")}</h4>
                <table class="uebergaben plaetze">{plaetze}</table>
            });
            let gleichgesetzt: Vec<_> = gleichgesetzt
                .iter()
                .filter(|g| !anschluesse.iter().any(|a| a.name == g.innen))
                .cloned()
                .collect();
            let benutzt = (!aussen_benutzt.is_empty()).then(|| {
                let namen: Vec<String> = aussen_benutzt.iter().map(ToString::to_string).collect();
                view! {
                    <h4>{t!("Von außen benutzt", "Used from outside")}</h4>
                    <p class="name">{namen.join(", ")}</p>
                }
            });
            let uebergaben = gleichgesetzt
                .iter()
                .map(|g| view! { <tr><td class="name">{g.innen.clone()}</td><td>"= "<span class="name">{g.aussen.to_string()}</span></td></tr> })
                .collect_view();
            view! {
                <h3 class="eigenschaft-titel"><span class="name">{name.to_string()}</span></h3>
                <table class="eigenschaften">
                    {zeile(t!("Teil", "Part"), name.to_string())}
                    {zeile(t!("Baustein", "Component"), baustein.to_string())}
                    {zeile(t!("Verwendungen", "Uses"), verwendungen.to_string())}
                    {zeile(t!("Zeilen", "Lines"), zeilen)}
                </table>
                {anschluesse_view}
                {(!gleichgesetzt.is_empty()).then(|| view! {
                    <h4>{t!("Weitere Übergaben", "Further hand-overs")}</h4>
                    <table class="uebergaben">{uebergaben}</table>
                })}
                {(anschluesse.is_empty() && gleichgesetzt.is_empty()).then(|| view! {
                    <p class="rest">{t!("Der Baustein hat keine Anschlüsse, und nichts ist übergeben.", "The component has no ports, and nothing is handed over.")}</p>
                })}
                {benutzt}
            }
            .into_any()
        }
    }
}

/// Eigenschaften des gewählten Elements.
#[component]
#[expect(
    clippy::too_many_lines,
    reason = "eine Abzweigung je Art des gewählten Elements, nebeneinander lesbar"
)]
pub(crate) fn Eigenschaften(wahl: Memo<Option<Wahl>>) -> impl IntoView {
    let bildstand = use_context::<Bildstand>();
    // Ob „Wie es im Text steht“ offen ist; übersteht das Neuzeichnen nach jeder Änderung.
    let text_offen = RwSignal::new(false);
    move || {
        if let Some(b) = use_context::<Bearbeiten>() {
            let liste = b.mehrfach.get();
            if liste.len() > 1 {
                let n = liste.len();
                let im_baustein = b.im_baustein();
                let groessen: Vec<String> = liste
                    .iter()
                    .filter_map(|w| w.strip_prefix("groesse:").map(str::to_owned))
                    .collect();
                let anschluss_knoepfe = (im_baustein && !groessen.is_empty()).then(|| {
                    let an = groessen.clone();
                    let ab = groessen.clone();
                    let k = groessen.len();
                    view! {
                        <p>
                            <button type="button" data-knopf="anschluesse-an" on:click=move |_| b.fuehre(Befehl::Anschluss { groessen: an.clone(), an: true }, t!("Zu Anschlüssen gemacht", "Made into ports"))>{t!(format!("{k} Größen zu Anschlüssen machen"), format!("Make {k} quantities ports"))}</button>
                            " "
                            <button type="button" data-knopf="anschluesse-ab" on:click=move |_| b.fuehre(Befehl::Anschluss { groessen: ab.clone(), an: false }, t!("Keine Anschlüsse mehr", "No ports any more"))>{t!("keine Anschlüsse", "no ports")}</button>
                        </p>
                    }
                });
                let zu_baustein = {
                    let liste = liste.clone();
                    move |_| {
                        b.pruefe(
                            Befehl::Zusammenfassen {
                                elemente: liste.clone(),
                                baustein: String::new(),
                                teil: String::new(),
                            },
                            crate::zeichnen::zu_baustein(),
                        );
                    }
                };
                let weg = move |_| {
                    b.fuehre(
                        Befehl::Entfernen(liste.clone()),
                        t!(
                            "Entfernt (Strg+Z holt alles zurück)",
                            "Removed (Ctrl+Z brings everything back)"
                        ),
                    );
                };
                return view! {
                    <div class="bearbeiten" data-bearbeiten="mehrere">
                        <p><strong>{t!(format!("{n} Elemente gewählt"), format!("{n} elements chosen"))}</strong></p>
                        <p class="rest">{t!("Ziehen verschiebt alle; Umschalt+Klick nimmt eines dazu oder heraus; Taste B macht aus den gewählten Größen einen Block.", "Dragging moves all; Shift+click adds or removes one; key B makes a block from the chosen quantities.")}</p>
                        {anschluss_knoepfe}
                        <p><button type="button" data-knopf="zu-baustein" title=t!("Die gewählten Elemente wandern in einen neuen Baustein; an ihrer Stelle steht ein Teil. Erst kommt eine Vorschau.", "The chosen elements move into a new component; a part takes their place. A preview comes first.") on:click=zu_baustein>{t!("Zu Baustein machen …", "Make component …")}</button></p>
                        <button type="button" class="entfernen" data-knopf="entfernen" on:click=weg>{t!(format!("{n} entfernen"), format!("remove {n}"))}</button>
                    </div>
                }
                .into_any();
            }
        }
        let Some(w) = wahl.get() else {
            let bilanz = bildstand.and_then(ebenenbilanz);
            return view! {
                <p class="rest">{t!("Wähle ein Element im Bild der Ebene.", "Pick an element in the level picture.")}</p>
                {bilanz.map(|t| view! { <p class="bilanz" data-bilanz="">{t}</p> })}
            }
            .into_any();
        };
        match bildstand.and_then(|b| b.knoten(&w)) {
            Some(k) => {
                let bearbeiten = use_context::<Bearbeiten>();
                let teil = match (&k.element, bearbeiten) {
                    (Ebenenelement::Groesse(g), Some(b)) => {
                        let satz = bildstand.and_then(|s| bau_satz(s, g.name.als_str(), b));
                        view! { {satz}<GroesseBearbeiten g=g.clone() b/> }.into_any()
                    }
                    (Ebenenelement::Block(blk), Some(b)) => {
                        view! { <BlockBearbeiten blk=blk.clone() zeilen=k.zeilen b/> }.into_any()
                    }
                    (
                        Ebenenelement::Teil {
                            name,
                            baustein,
                            anschluesse,
                            ..
                        },
                        Some(b),
                    ) => view! {
                        <TeilBearbeiten name=name.to_string() baustein=baustein.to_string() anschluesse=anschluesse.clone() b/>
                    }
                    .into_any(),
                    (Ebenenelement::Werkzeug(w), Some(b)) => {
                        view! { <WerkzeugBearbeiten name=w.name.clone() b/> }.into_any()
                    }
                    (Ebenenelement::Auswahl(a), Some(b)) => {
                        view! { <AuswahlBearbeiten a=a.clone() zeilen=k.zeilen b/> }.into_any()
                    }
                    _ => ().into_any(),
                };
                // Was das Formular schon zeigt, steht nur noch eingeklappt darunter.
                let doppelt = bearbeiten.is_some()
                    && match &k.element {
                        Ebenenelement::Groesse(_) | Ebenenelement::Auswahl(_) => true,
                        Ebenenelement::Block(b) => matches!(b.inhalt, Blockinhalt::Formel),
                        _ => false,
                    };
                let info = if doppelt {
                    view! {
                        <details class="im-text" prop:open=move || text_offen.get()
                            on:toggle=move |ev| {
                                use web_sys::wasm_bindgen::JsCast as _;
                                if let Some(d) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                    text_offen.set(d.has_attribute("open"));
                                }
                            }>
                            <summary>{t!("Wie es im Text steht", "As written in the text")}</summary>
                            {inhalt(&k)}
                        </details>
                    }
                    .into_any()
                } else {
                    inhalt(&k)
                };
                // Ein Teil der obersten Ebene: das ganze Bündel als Formular (Werte am Punkt).
                let oberste_datei = bildstand.and_then(|s| {
                    s.bild.with_untracked(|b| {
                        b.as_ref()
                            .filter(|b| b.kopf.ebene == protokoll::Ebenenwahl::Oberste)
                            .map(|b| b.kopf.datei.clone())
                    })
                });
                let formular = match (&k.element, oberste_datei) {
                    (
                        Ebenenelement::Teil {
                            name,
                            symbol,
                            anschluesse,
                            ..
                        },
                        Some(d),
                    ) => {
                        let datei = Memo::new(move |_| d.clone());
                        let ports: Vec<String> = anschluesse
                            .iter()
                            .filter(|a| a.anschluss)
                            .map(|a| a.name.clone())
                            .collect();
                        // Kompakt: was übergeben ist, dann was offen bleibt.
                        let verbunden: Vec<String> = anschluesse
                            .iter()
                            .filter_map(|a| a.aussen.as_ref().map(|g| format!("{} = {g}", a.name)))
                            .collect();
                        let offen: Vec<String> = anschluesse
                            .iter()
                            .filter(|a| a.aussen.is_none())
                            .map(|a| a.name.clone())
                            .collect();
                        let kurz = (verbunden.len(), offen.len(), {
                            let mut t = verbunden.join(" · ");
                            if !offen.is_empty() {
                                if !t.is_empty() {
                                    t.push_str(" · ");
                                }
                                t.push_str(&t!(
                                    format!("{} offen", offen.join(", ")),
                                    format!("{} open", offen.join(", "))
                                ));
                            }
                            t
                        });
                        Some(view! {
                            <crate::teilform::TeilFormular datei teil=name.to_string() symbol=symbol.clone() anschluesse=ports anschluss_kurz=kurz/>
                        })
                    }
                    _ => None,
                };
                if formular.is_some() {
                    // Das Bündel zuerst; Anschlüsse und Baustein-Angaben eingeklappt darunter.
                    return view! {
                        <div class="eigenschaft" data-eigenschaft=w.als_wert()>
                            {formular}
                            {teil}
                            <details class="im-text teil-angaben">
                                <summary>{t!("Anschlüsse und Baustein im Einzelnen", "Ports and component in detail")}</summary>
                                {info}
                            </details>
                        </div>
                    }
                    .into_any();
                }
                view! { <div class="eigenschaft" data-eigenschaft=w.als_wert()>{teil}{info}</div> }
                    .into_any()
            }
            None => {
                view! { <p class="rest">{t!(format!("{} steht nicht im Bild.", w.als_wert()), format!("{} is not in the picture.", w.als_wert()))}</p> }
                    .into_any()
            }
        }
    }
}

thread_local! {
    /// Der nächste Block in den Eigenschaften öffnet seine Formel mit Fokus (C4).
    static FORMEL_FOKUS: std::cell::Cell<f64> = const { std::cell::Cell::new(f64::NEG_INFINITY) };
}

/// Die Bilanz der gezeigten Ebene als Satz.
fn ebenenbilanz(s: Bildstand) -> Option<String> {
    s.bild.with(|b| {
        let b = b.as_ref()?;
        let im_baustein = matches!(b.kopf.ebene, protokoll::Ebenenwahl::Baustein(_));
        b.bau
            .bilanz
            .map(|z| bilanz_satz(z, im_baustein) + &werkzeug_anteil(&b.bau.werkzeuge))
    })
}

/// Was die Werkzeuge zur Bilanz beitragen, als Nachsatz („Davon … in der Skizze Profil.“).
fn werkzeug_anteil(anteile: &[protokoll::Werkzeuganteil]) -> String {
    anteile
        .iter()
        .filter(|a| a.groessen + a.gleichungen > 0)
        .map(|a| {
            let art = crate::werkzeugrahmen::eintrag(a.art);
            t!(
                format!(
                    " Davon {} Größen und {} Gleichungen in der {} {}.",
                    a.groessen,
                    a.gleichungen,
                    (art.name)(),
                    a.name
                ),
                format!(
                    " Of these, {} quantities and {} equations are in the {} {}.",
                    a.groessen,
                    a.gleichungen,
                    (art.name)().to_lowercase(),
                    a.name
                )
            )
        })
        .collect()
}

/// Die Bilanz einer Ebene als ein Satz: Größen, Gleichungen, Werte vorzugeben.
fn bilanz_satz(z: protokoll::Bilanz, im_baustein: bool) -> String {
    let wer = if im_baustein {
        t!("Dieser Baustein für sich", "This component on its own")
    } else {
        t!("Diese Ebene samt ihrer Teile", "This level with its parts")
    };
    let zahl = |n: usize, eins: &str, viele: &str| {
        if n == 1 {
            format!("1 {eins}")
        } else {
            format!("{n} {viele}")
        }
    };
    let nachweise = if z.nachweise == 0 {
        String::new()
    } else {
        t!(
            format!(
                " und {}",
                zahl(
                    z.nachweise,
                    t!("Nachweis", "check"),
                    t!("Nachweise", "checks")
                )
            ),
            format!(
                " and {}",
                zahl(
                    z.nachweise,
                    t!("Nachweis", "Check"),
                    t!("Nachweise", "checks")
                )
            )
        )
    };
    let folge = match z.vorzugeben {
        0 => t!("nichts ist vorzugeben.", "nothing needs to be given.").to_owned(),
        1 => t!("1 Wert ist vorzugeben.", "1 value needs to be given.").to_owned(),
        n if n > 1 => t!(
            format!("{n} Werte sind vorzugeben."),
            format!("{n} values need to be given.")
        ),
        n => t!(
            format!(
                "{} mehr als Größen: Etwas ist doppelt bestimmt.",
                zahl(
                    n.unsigned_abs(),
                    t!("Gleichung", "equation"),
                    t!("Gleichungen", "equations")
                )
            ),
            format!(
                "{} more than quantities: something is determined twice.",
                zahl(
                    n.unsigned_abs(),
                    t!("Gleichung", "equation"),
                    t!("Gleichungen", "equations")
                )
            )
        ),
    };
    format!(
        "{wer}: {}, {}{nachweise}; {folge}",
        zahl(
            z.groessen,
            t!("Größe", "quantity"),
            t!("Größen", "quantities")
        ),
        zahl(
            z.gleichungen,
            t!("Gleichung", "equation"),
            t!("Gleichungen", "equations")
        ),
    )
}

/// Ein Verlauf, den noch kein Block nennt: Block mit Formel anlegen (Verläufe kennen keine
/// Abhängigkeit), mit einem Vorschlag aus den Einheiten, etwa `v = der(x)`.
fn formelblock_satz(selbst: &[GroesseInfo], alle: &[GroesseInfo], b: Bearbeiten) -> AnyView {
    let vorschlag = crate::zeichnen::formel_vorschlag(selbst, alle);
    let formel = RwSignal::new(String::new());
    let los = move || {
        let Some(f) = formel.try_get_untracked().filter(|f| !f.trim().is_empty()) else {
            return;
        };
        b.fuehre(
            Befehl::FormelblockAnlegen {
                name: String::new(),
                formel: f,
                ort: None,
            },
            t!("Block mit Formel angelegt", "Block with formula created"),
        );
    };
    view! {
        <div class="bau-satz" data-bau-satz="ohne-verwendung">
            <p>{t!("Kein Block nennt diesen Verlauf; er wirkt noch nicht. Ein Block mit Verläufen braucht eine Formel:", "No block names this field; it has no effect yet. A block with fields needs a formula:")}</p>
            <div class="formel-zeile">
                <crate::zeichnen::FormelMitVorschlag formel vorschlag los=Callback::new(move |()| los()) kennung="neue-formel"/>
                <button type="button" data-bau-knopf="formelblock" on:click=move |_| los()>{t!("Block anlegen", "Create block")}</button>
            </div>
        </div>
    }
    .into_any()
}

/// Hinweis vom Bauen an einer Größe als ein Satz, mit dem naheliegenden Schritt.
fn bau_satz(s: Bildstand, name: &str, b: Bearbeiten) -> Option<AnyView> {
    let (ohne, block) = s.bild.with(|bild| {
        let bau = &bild.as_ref()?.bau;
        Some((
            bau.ohne_verwendung.iter().any(|n| n == name),
            bau.in_einem_block
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, blk)| (blk.clone(), false))
                .or_else(|| {
                    bau.nur_aus_katalog
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, k)| (k.clone(), true))
                }),
        ))
    })?;
    if ohne {
        let alle = s.groessen();
        let selbst: Vec<GroesseInfo> = alle
            .iter()
            .filter(|g| g.name.als_str() == name)
            .cloned()
            .collect();
        if crate::zeichnen::braucht_formel(&selbst) {
            return Some(formelblock_satz(&selbst, &alle, b));
        }
        let mit_block = name.to_owned();
        return Some(
            view! {
                <p class="bau-satz" data-bau-satz="ohne-verwendung">
                    {t!("Kein Block und kein Teil nennt diese Größe; sie wirkt noch nicht.", "No block and no part names this quantity; it has no effect yet.")}
                    <button type="button" data-bau-knopf="block" title=t!("Legt einen Block mit dieser Größe an; weitere Größen hängt man per Linie an.", "Creates a block with this quantity; further quantities are attached by a line.") on:click=move |_| {
                        FORMEL_FOKUS.with(|f| f.set(crate::erkunden::jetzt_ms()));
                        b.fuehre(
                            Befehl::BlockAnlegen { name: String::new(), groessen: vec![mit_block.clone()], ort: None },
                            t!("Block angelegt. Weitere Größen per Linie vom Rand anhängen.", "Block created. Attach further quantities by a line from the edge."),
                        );
                    }>{t!("Block mit ihr anlegen", "Create block with it")}</button>
                </p>
            }
            .into_any(),
        );
    }
    block.map(|(blk, katalog)| {
        let satz = if katalog {
            t!(format!("Die Größe kommt nur aus dem Katalog {blk} und steht sonst nirgends. Das ist oft gewollt, z. B. für einen Wert zum Ablesen."), format!("The quantity comes only from the catalog {blk} and appears nowhere else. That is often intended, e.g. for a value to read off."))
        } else {
            t!(format!("Nur der Block „{blk}“ nennt diese Größe: Sie hängt an nichts sonst. Das ist oft gewollt, z. B. für ein Ergebnis zum Ablesen."), format!("Only block “{blk}” names this quantity: it is attached to nothing else. That is often intended, e.g. for a result to read off."))
        };
        view! {
            <p class="bau-satz" data-bau-satz="in-einem-block">
                {satz}
            </p>
        }
        .into_any()
    })
}

/// Ein Werkzeug bearbeiten: sein Name (Kopf und alle Verweise folgen).
#[component]
fn WerkzeugBearbeiten(name: String, b: Bearbeiten) -> impl IntoView {
    view! {
        <div class="bearbeiten" data-bearbeiten="werkzeug">
            <label class="eigenschaft-feld"><span>"Name"</span><Namensfeld art="werkzeug" name b/></label>
        </div>
    }
}

/// Name eines Elements, änderbar: Enter oder Verlassen des Felds benennt um, überall.
#[component]
fn Namensfeld(art: &'static str, name: String, b: Bearbeiten) -> impl IntoView {
    let alt = name.clone();
    let wert = RwSignal::new(name);
    let los = move || {
        // Nach dem Umbenennen wird das Feld neu gebaut; ein spätes change-Ereignis des
        // alten Felds (Blur beim Entfernen) findet seine Signale nicht mehr.
        let Some(neu) = wert.try_get_untracked() else {
            return;
        };
        if neu.trim().is_empty() || neu.trim() == alt {
            return;
        }
        b.fuehre(
            Befehl::Umbenennen {
                element: format!("{art}:{alt}"),
                neu: neu.trim().to_owned(),
            },
            t!(
                "Umbenannt, auch überall, wo der Name vorkommt",
                "Renamed, also everywhere the name occurs"
            ),
        );
    };
    let los2 = los.clone();
    view! {
        <input type="text" class="name-feld" data-feld-name=art
            prop:value=move || wert.get()
            on:input=move |ev| wert.set(event_target_value(&ev))
            on:change=move |_| los()
            on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); los2(); }
        />
    }
}

/// Die Wertemenge aus der Wahl im Feld; `None`, solange eine Liste nicht lesbar ist.
fn menge_aus(art: &str, liste: &str) -> Option<Wertemenge> {
    match art {
        "ganz" => Some(Wertemenge::Ganz),
        "liste" => {
            let werte = liste
                .split(',')
                .map(|w| w.trim().parse::<f64>().ok())
                .collect::<Option<Vec<f64>>>()?;
            let steigend = werte.windows(2).all(|p| matches!(p, [a, b] if a < b));
            (!werte.is_empty() && steigend).then_some(Wertemenge::Liste(werte))
        }
        _ => Some(Wertemenge::Stetig),
    }
}

/// Eine Größe bearbeiten: Name, Beschreibung, Einheit, Art, Bereich; einen Nachweis an
/// ihr anlegen; entfernen.
#[component]
fn GroesseBearbeiten(g: GroesseInfo, b: Bearbeiten) -> impl IntoView {
    let name = g.name.to_string();
    let startwert = matches!(g.lauf, protokoll::Laufrolle::Verlauf { .. })
        .then(|| view! { <crate::zeichnen::StartwertAnlegen info=g.clone()/> });
    let anschluss = g.anschluss;
    let im_baustein = use_context::<Bildstand>().is_some_and(|s| {
        s.bild.with_untracked(|b| {
            b.as_ref()
                .is_some_and(|b| matches!(b.kopf.ebene, protokoll::Ebenenwahl::Baustein(_)))
        })
    });
    let schalter = im_baustein.then(|| {
        let name = name.clone();
        let umschalten = move |_| {
            b.fuehre(
                Befehl::Anschluss {
                    groessen: vec![name.clone()],
                    an: !anschluss,
                },
                if anschluss {
                    t!("Kein Anschluss mehr (Strg+Z holt ihn zurück)", "No longer a port (Ctrl+Z brings it back)")
                } else {
                    t!("Ist jetzt Anschluss: am Rand jedes Teils sichtbar", "Is now a port: visible at the edge of every part")
                },
            );
        };
        view! {
            <label class="eigenschaft-feld anschluss-schalter" title=t!("Ein Anschluss ist eine Größe, die der Baustein nach außen zeigt: ein Platz am Rand jedes Teils, an den man von außen eine Größe übergibt.", "A port is a quantity the component shows to the outside: a place at the edge of every part, where a quantity is handed in from outside.")>
                <span>{t!("Anschluss", "Port")}</span>
                <input type="checkbox" data-feld="anschluss" prop:checked=anschluss on:change=umschalten/>
                <span class="rest">{t!("am Rand jedes Teils zeigen", "show at the edge of every part")}</span>
            </label>
        }
    });
    let beschreibung = RwSignal::new(g.beschreibung.clone());
    let einheit = RwSignal::new(g.einheit.clone());
    let art = RwSignal::new(g.art);
    let bereich = RwSignal::new(
        g.bereich
            .map(|x| x.text(|w| w.to_string()))
            .unwrap_or_default(),
    );
    // Rolle für Verläufe: Zahl, Laufgröße mit Grenzen oder Verlauf über einer Laufgröße.
    let rolle = RwSignal::new(crate::zeichnen::rolle_wert(&g.lauf));
    let (von0, bis0) = match &g.lauf {
        protokoll::Laufrolle::Laufgroesse { von, bis } => (von.clone(), bis.clone()),
        _ => ("0".to_owned(), String::new()),
    };
    let von = RwSignal::new(von0);
    let bis = RwSignal::new(bis0);
    // Wertemenge: stetig, ganzzahlig (`integer`) oder aus einer Liste (`from 1, 2, 5`).
    let (menge_art0, liste0) = match &g.menge {
        Wertemenge::Stetig => ("stetig", String::new()),
        Wertemenge::Ganz => ("ganz", String::new()),
        Wertemenge::Liste(w) => (
            "liste",
            w.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        ),
    };
    let menge_art = RwSignal::new(menge_art0.to_owned());
    let liste = RwSignal::new(liste0);
    let laeufe = use_context::<Bildstand>()
        .map(Bildstand::laufgroessen)
        .unwrap_or_default();
    let ist_lauf = move || {
        rolle
            .try_with(|r| r == crate::zeichnen::LAUF_WERT)
            .unwrap_or(false)
    };
    let aendern = {
        let name = name.clone();
        move || {
            let (
                Some(einheit),
                Some(art),
                Some(bereich),
                Some(beschreibung),
                Some(r),
                Some(v),
                Some(bi),
                Some(ma),
                Some(li),
            ) = (
                einheit.try_get_untracked(),
                art.try_get_untracked(),
                bereich.try_get_untracked(),
                beschreibung.try_get_untracked(),
                rolle.try_get_untracked(),
                von.try_get_untracked(),
                bis.try_get_untracked(),
                menge_art.try_get_untracked(),
                liste.try_get_untracked(),
            )
            else {
                return;
            };
            // Eine Liste wartet, bis sie lesbar ist.
            let Some(menge) = menge_aus(&ma, &li) else {
                return;
            };

            let lauf = crate::zeichnen::rolle_aus(&r, &v, &bi);
            // Eine Laufgröße ohne beide Grenzen wartet, bis sie eingetragen sind.
            if matches!(&lauf, protokoll::Laufrolle::Laufgroesse { von, bis } if von.is_empty() || bis.is_empty())
            {
                return;
            }
            // Eine Laufgröße hat keine Art und keinen Bereich außer ihren Grenzen; ein
            // Verlauf behält beide.
            let zahl = !matches!(lauf, protokoll::Laufrolle::Laufgroesse { .. });
            // Ganze Zahlen ohne Bereich warten auf den Bereich (der Hinweis sagt es).
            if zahl && menge == Wertemenge::Ganz && bereich.trim().is_empty() {
                return;
            }
            b.fuehre(
                Befehl::GroesseAendern {
                    name: name.clone(),
                    angaben: Groessenangaben {
                        name: name.clone(),
                        einheit,
                        art: if zahl { art } else { protokoll::Art::Folgt },
                        bereich: if zahl { bereich } else { String::new() },
                        beschreibung,
                        anschluss,
                        menge: zahl.then_some(menge),
                        lauf,
                    },
                },
                t!("Größe geändert", "Quantity changed"),
            );
        }
    };
    let aendern_art = aendern.clone();
    let aendern_rolle = aendern.clone();
    let aendern_menge = aendern.clone();
    let feld = move |titel: &'static str,
                     schluessel: &'static str,
                     s: RwSignal<String>,
                     hilfe: &'static str| {
        let aendern = aendern.clone();
        view! {
            <label class="eigenschaft-feld">
                <span>{titel}</span>
                <input type="text" data-feld=schluessel placeholder=hilfe
                    prop:value=move || s.get()
                    on:input=move |ev| s.set(event_target_value(&ev))
                    on:change=move |_| aendern()
                />
            </label>
        }
    };
    let rechts = RwSignal::new(String::new());
    let nachweis = {
        let name = name.clone();
        move || {
            let Some(r) = rechts.try_get_untracked() else {
                return;
            };
            if r.trim().is_empty() {
                return;
            }
            b.fuehre(
                Befehl::NachweisAnlegen {
                    name: String::new(),
                    links: name.clone(),
                    rechts: r,
                    ort: None,
                },
                t!("Nachweis angelegt", "Check created"),
            );
            rechts.try_set(String::new());
        }
    };
    let nachweis2 = nachweis.clone();
    // Die Formel der Kurzform `quantity A [m^2] = Formel`: setzen, ändern, leer wegnehmen.
    let hat_formel = g.formel.is_some();
    let formel = RwSignal::new(g.formel.clone().unwrap_or_default());
    let formel_setzen = {
        let name = name.clone();
        move || {
            let Some(f) = formel.try_get_untracked() else {
                return;
            };
            b.fuehre(
                Befehl::Groessenformel {
                    name: name.clone(),
                    formel: f.clone(),
                },
                if f.trim().is_empty() {
                    t!("Formel entfernt", "Formula removed")
                } else {
                    t!("Formel gesetzt", "Formula set")
                },
            );
        }
    };
    let formel_setzen2 = formel_setzen.clone();
    let als_block = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::FormelAlsBlock {
                    groesse: name.clone(),
                },
                t!(
                    "Als eigener Block geschrieben, z. B. für Fälle oder einen Nachweis",
                    "Written as a block of its own, e.g. for cases or a check"
                ),
            );
        }
    };
    // Vorschläge wie im Code-Editor: die rechte Seite wie die Formel eines neuen Blocks.
    let (formel_datei, formel_ebene) = crate::zeichnen::formelort();
    let formel_zeile = view! {
        <div class="eigenschaft-feld groessen-formel" data-groessen-formel="" style:display=move || if ist_lauf() { "none" } else { "" }
            title=t!("Kurz für einen gleichnamigen Block: quantity A [m^2] = Formel. Leer: keine Formel.", "Short for a block of the same name: quantity A [m^2] = formula. Empty: no formula.")>
            <span>{t!("Formel", "Formula")}</span>
            <span class="formel-zeile">
                <span class="name">{name.clone()}</span>" = "
                <input type="text" data-feld="formel" placeholder=t!("z. B. pi*d^2/4", "e.g. pi*d^2/4")
                    data-wn-formel="" data-datei=formel_datei data-ebene=formel_ebene data-block="" autocomplete="off" spellcheck="false"
                    prop:value=move || formel.get()
                    on:input=move |ev| formel.set(event_target_value(&ev))
                    on:change=move |_| formel_setzen()
                    on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); formel_setzen2(); }
                />
                {hat_formel.then(|| view! {
                    <button type="button" data-knopf="formel-als-block" title=t!("Schreibt die Formel als eigenen Block block A: A = …; für Fälle, Stufen oder mehr", "Writes the formula as a block of its own block A: A = …; for cases, steps or more") on:click=als_block>{t!("als Block", "as block")}</button>
                })}
            </span>
        </div>
    };
    let entfernen = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::Entfernen(vec![format!("groesse:{name}")]),
                t!(
                    "Größe entfernt (Strg+Z holt sie zurück)",
                    "Quantity removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    view! {
        <div class="bearbeiten" data-bearbeiten="groesse">
            <label class="eigenschaft-feld"><span>{t!("Zeichen", "Symbol")}</span><Namensfeld art="groesse" name=name.clone() b/></label>
            {feld(t!("Beschreibung", "Description"), "beschreibung", beschreibung, t!("wofür die Größe steht", "what the quantity stands for"))}
            {feld(t!("Einheit", "Unit"), "einheit", einheit, "1")}
            <label class="eigenschaft-feld">
                <span>{t!("Ist", "Is")}</span>
                <select data-feld="rolle" on:change=move |ev| { rolle.try_set(event_target_value(&ev)); aendern_rolle(); }>
                    {crate::zeichnen::rollen_optionen(&laeufe, &name, &rolle.get_untracked())}
                </select>
            </label>
            {
                let von_feld = feld(t!("von", "from"), "von", von, "0");
                let bis_feld = feld(t!("bis", "to"), "bis", bis, t!("T oder 10", "T or 10"));
                view! { <div class="lauf-grenzen" style:display=move || if ist_lauf() { "" } else { "none" }>{von_feld}{bis_feld}</div> }
            }
            {
                let name = name.clone();
                move || crate::zeichnen::rollen_hinweis(&rolle.try_get().unwrap_or_default(), &name).map(|h| view! { <p class="rest rollen-hinweis">{h}</p> })
            }
            // Ein Verlauf bekommt seinen Startwert gleich beim Bauen, nicht erst in der Frage.
            {startwert}
            {formel_zeile}
            <label class="eigenschaft-feld" style:display=move || if ist_lauf() { "none" } else { "" }>
                <span>{t!("Art", "Kind")}</span>
                <select data-feld="art" on:change=move |ev| { art.try_set(art_aus(&event_target_value(&ev))); aendern_art(); }>
                    {arten().into_iter().map(|(a, t)| view! { <option value=art_wert(a) selected=a == g.art>{t}</option> }).collect_view()}
                </select>
            </label>
            {
                let bereich_feld = feld(t!("Bereich", "Range"), "bereich", bereich, t!("von..bis, z. B. 0.02..0.1 oder offen 0..", "from..to, e.g. 0.02..0.1 or open 0.."));
                view! { <div style:display=move || if ist_lauf() { "none" } else { "" }>{bereich_feld}</div> }
            }
            {
                let liste_feld = feld(t!("Werte", "Values"), "liste", liste, t!("z. B. 1, 2, 5, 10", "e.g. 1, 2, 5, 10"));
                view! {
                    <div style:display=move || if ist_lauf() { "none" } else { "" }>
                        <label class="eigenschaft-feld">
                            <span>{t!("Wertemenge", "Value set")}</span>
                            <select data-feld="menge" on:change=move |ev| { menge_art.try_set(event_target_value(&ev)); aendern_menge(); }>
                                <option value="stetig" selected=menge_art0 == "stetig">{t!("jeder Wert", "any value")}</option>
                                <option value="ganz" selected=menge_art0 == "ganz">{t!("ganze Zahlen (integer)", "whole numbers (integer)")}</option>
                                <option value="liste" selected=menge_art0 == "liste">{t!("aus einer Liste (from)", "from a list (from)")}</option>
                            </select>
                        </label>
                        <div style:display=move || if menge_art.try_with(|m| m == "liste").unwrap_or(false) { "" } else { "none" }>{liste_feld}</div>
                        {move || (menge_art.try_with(|m| m == "liste").unwrap_or(false) && liste.try_with(|l| menge_aus("liste", l).is_none()).unwrap_or(false)).then(|| view! {
                            <p class="rest">{t!("Die Liste braucht steigende Zahlen mit Komma dazwischen, z. B. 1, 2, 5.", "The list needs rising numbers separated by commas, e.g. 1, 2, 5.")}</p>
                        })}
                        {move || (menge_art.try_with(|m| m == "ganz").unwrap_or(false) && bereich.try_with(|b| b.trim().is_empty()).unwrap_or(false)).then(|| view! {
                            <p class="rest">{t!("Ganze Zahlen brauchen einen Bereich, z. B. 1..10.", "Whole numbers need a range, e.g. 1..10.")}</p>
                        })}
                    </div>
                }
            }
            // Unsicher ohne Bereich: Die Antwort kann ihre Unschärfe nicht zeigen (Scheibe 6).
            {move || (art.try_get() == Some(protokoll::Art::Unsicher) && bereich.try_with(|b| b.trim().is_empty()).unwrap_or(false)).then(|| view! {
                <p class="rest unsicher-ohne-bereich" data-unsicher-ohne-bereich="">
                    {t!("Unsicher, aber ohne Bereich: Erst mit von..bis zeigt die Antwort, wie weit sie sich bewegt, wenn diese Größe streut.", "Uncertain, but without a range: only with from..to does the answer show how far it moves when this quantity scatters.")}
                </p>
            })}
            {schalter}
            {
                let katalog = view! { <GroesseImKatalog name=name.clone() b/> };
                view! { <div style:display=move || if ist_lauf() { "none" } else { "" }>{katalog}</div> }
            }
            <div class="eigenschaft-feld nachweis-neu">
                <span>{t!("Nachweis", "Check")}</span>
                <span class="name">{name.clone()}</span>" ≤ "
                <input type="text" data-feld="nachweis" placeholder=t!("Grenze, z. B. tau_zul", "Limit, e.g. tau_zul")
                    prop:value=move || rechts.get()
                    on:input=move |ev| rechts.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); nachweis(); }
                />
                <button type="button" data-knopf="nachweis" on:click=move |_| nachweis2()>{t!("anlegen", "create")}</button>
            </div>
            <button type="button" class="entfernen" data-knopf="entfernen" on:click=entfernen>{t!("Größe entfernen", "Remove quantity")}</button>
        </div>
    }
}

/// Ein Teil bearbeiten: Name; Größen, die von außen benutzt werden, aber kein Anschluss
/// sind, im Baustein zum Anschluss machen; entfernen.
#[component]
fn TeilBearbeiten(
    name: String,
    baustein: String,
    anschluesse: Vec<protokoll::Teilanschluss>,
    b: Bearbeiten,
) -> impl IntoView {
    let gestrichelt: Vec<String> = anschluesse
        .iter()
        .filter(|a| !a.anschluss)
        .map(|a| a.name.clone())
        .collect();
    let ohne = anschluesse.iter().all(|a| !a.anschluss);
    let zu_anschluessen = (!gestrichelt.is_empty()).then(|| {
        let baustein = baustein.clone();
        let n = gestrichelt.len();
        let text = if n == 1 {
            t!(format!("{} im Baustein zum Anschluss machen", gestrichelt.join("")), format!("make {} a port in the component", gestrichelt.join("")))
        } else {
            t!(format!("{n} benutzte Größen im Baustein zu Anschlüssen machen"), format!("make {n} used quantities ports in the component"))
        };
        let klick = move |_| {
            b.fuehre_im_baustein(
                &baustein,
                Befehl::Anschluss {
                    groessen: gestrichelt.clone(),
                    an: true,
                },
                t!("Im Baustein zu Anschlüssen gemacht (gilt für jedes Teil)", "Made into ports in the component (applies to every part)"),
            );
        };
        view! {
            <button type="button" data-knopf="zu-anschluessen" title=t!("Gestrichelte Plätze: Größen, die von außen benutzt werden, ohne dass der Baustein sie als Anschluss zeigt.", "Dashed places: quantities used from outside without the component showing them as a port.") on:click=klick>{text}</button>
        }
    });
    let hinweis = ohne.then(|| {
        view! {
            <p class="rest">{t!("Der Baustein zeigt noch keine Anschlüsse. Doppelklick auf das Teil öffnet ihn; dort macht der Haken „Anschluss“ an einer Größe sie zum Platz am Rand.", "The component shows no ports yet. Double-click the part to open it; there the “Port” tick on a quantity makes it a place at the edge.")}</p>
        }
    });
    let aufloesen = {
        let teil = name.clone();
        move |_| {
            b.pruefe(
                Befehl::Aufloesen { teil: teil.clone() },
                crate::zeichnen::aufgeloest(),
            );
        }
    };
    let entfernen = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::Entfernen(vec![format!("teil:{name}")]),
                t!(
                    "Teil entfernt (Strg+Z holt es zurück)",
                    "Part removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    view! {
        <div class="bearbeiten" data-bearbeiten="teil">
            <label class="eigenschaft-feld"><span>"Name"</span><Namensfeld art="teil" name=name.clone() b/></label>
            {zu_anschluessen}
            {hinweis}
            <p><button type="button" data-knopf="aufloesen" title=t!("Der Inhalt des Teils kommt auf diese Ebene, das Teil fällt weg. Erst kommt eine Vorschau.", "The part's content comes to this level, the part goes away. A preview comes first.") on:click=aufloesen>{t!("Auflösen …", "Dissolve …")}</button></p>
            <button type="button" class="entfernen" data-knopf="entfernen" on:click=entfernen>{t!("Teil entfernen", "Remove part")}</button>
        </div>
    }
}

/// Stufe der Leiter für eine Wissensform.
/// Exponenten aus einer Waage (links +1, rechts −1) oder einer Stärke.
fn exponenten(stufe: Option<&Blockstufe>) -> Option<Vec<(String, f64)>> {
    match stufe? {
        Blockstufe::Waage { links, rechts } => Some(
            links
                .iter()
                .map(|g| (g.clone(), 1.0))
                .chain(rechts.iter().map(|g| (g.clone(), -1.0)))
                .collect(),
        ),
        Blockstufe::Staerke(v) => Some(v.clone()),
        // Eine Formel, die ein Produkt von Potenzen ist, gibt ihre Exponenten.
        Blockstufe::Text(t) => crate::potenz::exponenten(t),
        Blockstufe::Abhaengigkeit(_) => None,
    }
}

/// Waage aus Exponenten: positive links, negative rechts; `None`, wenn eine Seite leer
/// bliebe.
fn waage_aus(v: &[(String, f64)]) -> Option<Blockstufe> {
    let links: Vec<String> = v
        .iter()
        .filter(|(_, e)| *e > 0.0)
        .map(|(g, _)| g.clone())
        .collect();
    let rechts: Vec<String> = v
        .iter()
        .filter(|(_, e)| *e < 0.0)
        .map(|(g, _)| g.clone())
        .collect();
    (!links.is_empty() && !rechts.is_empty()).then_some(Blockstufe::Waage { links, rechts })
}

/// Formel aus einem Potenzgesetz: nach der letzten Größe mit negativem Exponenten (sonst
/// der letzten) aufgelöst, mit einem Beiwert `k`, den man überschreibt. Etwa aus
/// `p * s^-1 * sig^-1 * D` wird `sig = k*p*D/s`.
fn formel_vorschlag(v: &[(String, f64)], folgt: impl Fn(&str) -> bool) -> Option<String> {
    // Am liebsten nach einer Größe, die aus dem Modell folgt.
    let (ziel, e_ziel) = v
        .iter()
        .rev()
        .find(|(g, e)| *e < 0.0 && folgt(g))
        .or_else(|| v.iter().rev().find(|(g, _)| folgt(g)))
        .or_else(|| v.iter().rev().find(|(_, e)| *e < 0.0))
        .or_else(|| v.last())
        .cloned()?;
    if e_ziel == 0.0 {
        return None;
    }
    let potenz = |g: &str, e: f64| {
        if (e - 1.0).abs() < 1e-12 {
            g.to_owned()
        } else {
            format!("{g}^{}", kurz(e))
        }
    };
    let mut oben = vec!["k".to_owned()];
    let mut unten = Vec::new();
    for (g, e) in v.iter().filter(|(g, _)| *g != ziel) {
        let f = -e / e_ziel;
        if f > 0.0 {
            oben.push(potenz(g, f));
        } else if f < 0.0 {
            unten.push(potenz(g, -f));
        }
    }
    let rechts = match unten.len() {
        0 => oben.join("*"),
        1 => format!("{}/{}", oben.join("*"), unten.join("*")),
        _ => format!("{}/({})", oben.join("*"), unten.join("*")),
    };
    Some(format!("{ziel} = {rechts}"))
}

/// Zahl kurz (`2`, `0.5`, `-0.75`).
fn kurz(x: f64) -> String {
    let t = format!("{x}");
    t.strip_suffix(".0").map_or(t.clone(), str::to_owned)
}

fn stufe_von(form: BlockForm) -> Option<usize> {
    match form {
        BlockForm::Abhaengigkeit => Some(0),
        BlockForm::Waage => Some(1),
        BlockForm::Staerke => Some(2),
        BlockForm::Gleichung | BlockForm::Ungleichung => Some(3),
        BlockForm::Fallblock | BlockForm::Kennlinie | BlockForm::Katalog => None,
    }
}

/// Größen eines Blocks unterhalb der Formel; bei einer Formel die Namen darin, soweit
/// sie Größen der Ebene sind, weiß der Browser nicht: dann leer.
fn groessen_von(blk: &BlockInfo) -> Vec<String> {
    Blockstufe::aus_text(&blk.formel)
        .map(|s| s.groessen())
        .unwrap_or_default()
}

/// Die Zeilen `zeilen` aus `text`, ohne die gemeinsame Einrückung.
fn textstueck(text: &str, zeilen: protokoll::Zeilen) -> String {
    let stueck: Vec<&str> = text
        .lines()
        .skip(zeilen.erste.saturating_sub(1))
        .take(zeilen.letzte.saturating_add(1).saturating_sub(zeilen.erste))
        .collect();
    let einzug = stueck
        .iter()
        .filter(|z| !z.trim().is_empty())
        .map(|z| z.len() - z.trim_start().len())
        .min()
        .unwrap_or(0);
    stueck
        .iter()
        .map(|z| z.get(einzug..).unwrap_or(z.trim_start()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Der Name im Kopf eines Blocks (erste Zeile, die kein Kommentar ist).
fn blockname_im_kopf(text: &str) -> Option<&str> {
    let zeile = text
        .lines()
        .map(str::trim)
        .find(|z| !z.is_empty() && !z.starts_with('#'))?;
    let name = zeile
        .split_once(':')?
        .0
        .trim()
        .split_once(char::is_whitespace)?
        .1
        .trim();
    (!name.is_empty()).then_some(name)
}

/// Vorlagen für einen Block aus Zeilen: Stufentabelle, Kennlinie, Fälle; `y` und `x` aus
/// den Größen des Blocks, wo bekannt.
fn blockvorlage(art: &str, name: &str, groessen: &[String]) -> String {
    let y = groessen.last().map_or("y", String::as_str);
    let x = groessen
        .first()
        .filter(|x| *x != y)
        .map_or("x", String::as_str);
    match art {
        "steps" => format!("steps {name}: {y} over {x}\n    upto 1: 0\n    upto 2: 1\n"),
        "curve" => format!("curve {name}: {y} over {x}\n    0: 0\n    1: 1\n    2: 4\n"),
        "choice" => format!("choice {name}: A, B, C\n"),
        "catalog" => {
            let spalten = if groessen.is_empty() {
                "d, m".to_owned()
            } else {
                groessen.join(", ")
            };
            let n = groessen.len().max(2);
            let eins = vec!["1"; n].join(", ");
            let zwei = vec!["2"; n].join(", ");
            format!("catalog {name}: {spalten}\n    Z1: {eins}\n    Z2: {zwei}\n")
        }
        _ => format!("cases {name}:\n    if {x} < 1: {y} = 0\n    else:   {y} = 1\n"),
    }
}

/// Einen Block als Text schreiben, Kopf und Zeilen wie in der Datei: Stufentabelle,
/// Kennlinie oder Fälle, für die es kein eigenes Formular gibt. Bei solchen Blöcken offen.
/// Mit `auswahl` dasselbe für eine Auswahl oder einen Katalog (`choice`, `catalog`).
#[component]
fn Blocktext(
    name: String,
    zeilen: protokoll::Zeilen,
    groessen: Vec<String>,
    tabelle: bool,
    #[prop(optional)] auswahl: bool,
    b: Bearbeiten,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let geladen = RwSignal::new(false);
    let angefasst = RwSignal::new(false);
    let veraltet = RwSignal::new(false);
    let name_laden = name.clone();
    let offen = RwSignal::new(tabelle);
    let datei = use_context::<Bildstand>().and_then(|s| {
        s.bild
            .with_untracked(|b| b.as_ref().map(|b| b.kopf.datei.clone()))
    });
    // Den Text des Blocks aus der Datei holen, sobald der Bereich offen ist.
    Effect::new(move |_| {
        let name_laden = name_laden.clone();
        if !offen.get() || geladen.get_untracked() {
            return;
        }
        let Some(d) = datei.clone() else {
            return;
        };
        geladen.set(true);
        leptos::task::spawn_local(async move {
            match crate::api::text_holen(protokoll::TextAnfrage { datei: d }).await {
                Ok(Ok(t)) => {
                    // Was der Nutzer schon geschrieben hat, bleibt.
                    if angefasst.try_get_untracked() == Some(false) {
                        let stueck = textstueck(&t.text, zeilen);
                        // Das Bild kann hinter der Datei herhinken: nur der eigene Text.
                        if blockname_im_kopf(&stueck) == Some(name_laden.as_str()) {
                            text.try_set(stueck);
                        } else {
                            veraltet.try_set(true);
                        }
                    }
                }
                _ => {
                    geladen.try_set(false);
                }
            }
        });
    });
    let uebernehmen = {
        let name = name.clone();
        move || {
            let Some(t) = text.try_get_untracked() else {
                return;
            };
            if auswahl {
                b.fuehre(
                    Befehl::Auswahltext {
                        auswahl: name.clone(),
                        text: t,
                    },
                    t!("Zeilen geschrieben", "Rows written"),
                );
            } else {
                b.fuehre(
                    Befehl::Blocktext {
                        block: name.clone(),
                        text: t,
                    },
                    t!("Block geschrieben", "Block written"),
                );
            }
        }
    };
    let uebernehmen2 = uebernehmen.clone();
    let vorlage = move |art: &'static str, titel: &'static str| {
        let name = name.clone();
        let groessen = groessen.clone();
        view! {
            <button type="button" data-vorlage=art on:click=move |_| { angefasst.set(true); text.set(blockvorlage(art, &name, &groessen)); }>{titel}</button>
        }
    };
    view! {
        <details class="blocktext" data-blocktext="" prop:open=move || offen.get()
            on:toggle=move |ev| {
                use web_sys::wasm_bindgen::JsCast as _;
                if let Some(e) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                    offen.set(e.has_attribute("open"));
                }
            }>
            <summary>{if tabelle || auswahl { t!("Zeilen bearbeiten", "Edit rows") } else { t!("Als Tabelle, Kennlinie oder Fälle schreiben", "Write as table, curve or cases") }}</summary>
            <div class="vorlagen">
                <span class="rest">{t!("Vorlage:", "Template:")}</span>
                {if auswahl {
                    view! {
                        {vorlage("choice", t!("Auswahl", "Choice"))}
                        {vorlage("catalog", t!("Katalog", "Catalog"))}
                    }
                    .into_any()
                } else {
                    view! {
                        {vorlage("steps", t!("Stufen", "Steps"))}
                        {vorlage("curve", t!("Kennlinie", "Curve"))}
                        {vorlage("cases", t!("Fälle", "Cases"))}
                    }
                    .into_any()
                }}
            </div>
            {move || veraltet.get().then(|| view! { <p class="rest">{t!("Das Bild ist älter als die Datei; nach dem Speichern im Code neu wählen.", "The picture is older than the file; pick the element again after saving the code.")}</p> })}
            <textarea data-feld="blocktext" rows="7" spellcheck="false"
                prop:value=move || text.get()
                on:input:target=move |ev| { angefasst.set(true); text.set(ev.target().value()); }
                on:keydown=move |ev: leptos::ev::KeyboardEvent| if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) { ev.prevent_default(); uebernehmen(); }
            ></textarea>
            <div class="blocktext-fuss">
                <span class="rest">{if auswahl { t!("Je Zeile ein Name und die Werte der Spalten, wie in der Datei; Strg+Eingabe übernimmt.", "Per row a name and the column values, as in the file; Ctrl+Enter applies.") } else { t!("Wie in der Datei; Strg+Eingabe übernimmt.", "As in the file; Ctrl+Enter applies.") }}</span>
                <button type="button" class="primaer" data-knopf="blocktext" on:click=move |_| uebernehmen2()>{t!("übernehmen", "apply")}</button>
            </div>
        </details>
    }
}

/// Einen Block bearbeiten: Name, Leiter der Wissensformen mit dem Editor der Stufe,
/// entfernen.
#[component]
fn BlockBearbeiten(blk: BlockInfo, zeilen: protokoll::Zeilen, b: Bearbeiten) -> impl IntoView {
    let name = blk.name.to_string();
    let jetzt = stufe_von(blk.form);
    // Eine Formel ist die oberste Stufe (für die Exponenten beim Senken).
    let stufe = Blockstufe::aus_text(&blk.formel)
        .or_else(|| (jetzt == Some(3)).then(|| Blockstufe::Text(blk.formel.clone())));
    let groessen = groessen_von(&blk);
    let bildstand = use_context::<Bildstand>();
    // C4: Nach „Block mit ihr anlegen“ steht der Fokus gleich in der Formel.
    // Gilt einige Sekunden: Bis das neue Bild da ist, baut sich die Spalte mehrmals auf.
    let formel_gewuenscht =
        jetzt != Some(3) && FORMEL_FOKUS.with(|f| f.get() + 4000.0 > crate::erkunden::jetzt_ms());
    let formel_offen = RwSignal::new(jetzt == Some(3) || formel_gewuenscht);
    let formel_feld = NodeRef::<leptos::html::Input>::new();
    if formel_gewuenscht {
        Effect::new(move |_| {
            if let Some(e) = formel_feld.get() {
                let _ = e.focus();
            }
        });
    }
    let formel = RwSignal::new(if jetzt == Some(3) {
        blk.formel.clone()
    } else {
        String::new()
    });
    let setze = {
        let name = name.clone();
        move |s: Blockstufe, text: &str| {
            b.fuehre(
                Befehl::Inhalt {
                    block: name.clone(),
                    stufe: s,
                },
                text,
            );
        }
    };
    let leiter = {
        let setze = setze.clone();
        let groessen = groessen.clone();
        let namen = [
            t!("Abhängigkeit", "Dependency"),
            t!("Waage", "Balance"),
            t!("Stärke", "Scaling"),
            t!("Formel", "Formula"),
        ];
        let hilfe = [
            t!(
                "Diese Größen hängen zusammen; mehr ist nicht bekannt.",
                "These quantities are related; nothing more is known."
            ),
            t!(
                "Welche Größen gemeinsam steigen und welche einander ausgleichen.",
                "Which quantities rise together and which balance each other."
            ),
            t!(
                "Wie stark jede Größe wirkt: Exponent eines Potenzgesetzes.",
                "How strongly each quantity acts: exponent of a power law."
            ),
            t!(
                "Der volle Zusammenhang als Gleichung oder Nachweis.",
                "The full relation as an equation or check."
            ),
        ];
        // Blau ist der Reiter, dessen Editor offen ist: „Formel“ öffnet erst das Feld und
        // ändert den Block beim Übernehmen; bis dahin ist die alte Stufe nur noch erreicht.
        let aktiv = move |i: usize| {
            if i == 3 {
                formel_offen.get()
            } else {
                Some(i) == jetzt && !formel_offen.get()
            }
        };
        let erreicht = move |i: usize| {
            jetzt.is_some_and(|j| i < j) || (i != 3 && Some(i) == jetzt && formel_offen.get())
        };
        namen
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let setze = setze.clone();
                let groessen = groessen.clone();
                let stufe = stufe.clone();
                let klick = move |_| {
                    if Some(i) == jetzt {
                        return;
                    }
                    // Eine leere Liste füllt der Server mit den Größen des Blocks (etwa
                    // beim Senken einer Formel).
                    let exp = exponenten(stufe.as_ref());
                    let senken = jetzt.is_some_and(|j| i < j);
                    let nach = if senken { t!("Gesenkt", "Lowered") } else { t!("Gehoben", "Raised") };
                    match i {
                        0 => setze(Blockstufe::Abhaengigkeit(groessen.clone()), &t!(format!("{nach}: Abhängigkeit (Strg+Z holt das Wissen zurück)"), format!("{nach}: dependency (Ctrl+Z brings the knowledge back)"))),
                        1 => {
                            let waage = exp.as_deref().and_then(waage_aus).unwrap_or_else(|| {
                                let (l, r) = groessen.split_at(groessen.len().min(1));
                                Blockstufe::Waage { links: l.to_vec(), rechts: r.to_vec() }
                            });
                            setze(waage, &t!(format!("{nach}: Waage. Die Seiten unten prüfen."), format!("{nach}: balance. Check the sides below.")));
                        }
                        2 => {
                            let v = exp.unwrap_or_else(|| groessen.iter().map(|g| (g.clone(), 1.0)).collect());
                            setze(Blockstufe::Staerke(v), &t!(format!("{nach}: Stärke. Die Exponenten unten prüfen."), format!("{nach}: scaling. Check the exponents below.")));
                        }
                        _ => {
                            if formel.with_untracked(String::is_empty) {
                                let folgt = |g: &str| {
                                    bildstand
                                        .and_then(|bs| bs.knoten(&Wahl::aus_wert(&format!("groesse:{g}"))?))
                                        .is_some_and(|k| matches!(&k.element, Ebenenelement::Groesse(gi) if gi.art == protokoll::Art::Folgt))
                                };
                                let vorschlag = exp.as_deref().and_then(|v| formel_vorschlag(v, folgt)).or_else(|| {
                                    groessen.first().map(|g| format!("{g} = "))
                                });
                                if let Some(v) = vorschlag {
                                    formel.set(v);
                                }
                            }
                            formel_offen.set(true);
                        }
                    }
                };
                view! {
                    <button type="button" class="stufe" class:aktiv=move || aktiv(i) class:erreicht=move || erreicht(i) data-stufe=i title=hilfe.get(i).copied().unwrap_or_default() on:click=klick>{*t}</button>
                }
            })
            .collect_view()
    };
    let editor = match stufe.clone() {
        Some(Blockstufe::Abhaengigkeit(v)) => {
            let name = name.clone();
            let chips = v
                .into_iter()
                .map(|g| {
                    let name = name.clone();
                    let g2 = g.clone();
                    view! {
                        <span class="chip"><span class="name">{g.clone()}</span>
                            <button type="button" title=t!("vom Block lösen", "detach from the block") on:click=move |_| b.fuehre(Befehl::Verbinden { block: name.clone(), groesse: g2.clone(), loesen: true }, t!("Gelöst", "Detached"))>"×"</button>
                        </span>
                    }
                })
                .collect_view();
            view! {
                <p class="rest">{t!("Weitere Größen: im Bild eine Linie vom Punkt am Rand einer Größe zum Block ziehen.", "Further quantities: in the picture, drag a line from the dot at a quantity's edge to the block.")}</p>
                <div class="chips">{chips}</div>
            }
            .into_any()
        }
        Some(Blockstufe::Waage { links, rechts }) => {
            let seite = |eigene: Vec<String>, andere: Vec<String>, links_ist: bool| {
                let setze = setze.clone();
                eigene
                    .iter()
                    .map(|g| {
                        let setze = setze.clone();
                        let (eigene, andere) = (eigene.clone(), andere.clone());
                        let g2 = g.clone();
                        let wechsel = move |_| {
                            let neu_eigene: Vec<String> = eigene.iter().filter(|x| **x != g2).cloned().collect();
                            let mut neu_andere = andere.clone();
                            neu_andere.push(g2.clone());
                            let (l, r) = if links_ist { (neu_eigene, neu_andere) } else { (neu_andere, neu_eigene) };
                            setze(Blockstufe::Waage { links: l, rechts: r }, t!("Seite gewechselt", "Side switched"));
                        };
                        view! { <button type="button" class="chip" data-waage=g.clone() title=t!("auf die andere Seite", "to the other side") on:click=wechsel>{g.clone()}" ⇄"</button> }
                    })
                    .collect_view()
            };
            view! {
                <p class="rest">{t!("Links und rechts steigen gemeinsam; auf derselben Seite gleicht eine Größe die andere aus. Klick wechselt die Seite.", "Left and right rise together; on the same side one quantity balances the other. Click switches the side.")}</p>
                <div class="waage">
                    <div class="seite">{seite(links.clone(), rechts.clone(), true)}</div>
                    <div class="strich"></div>
                    <div class="seite">{seite(rechts, links, false)}</div>
                </div>
            }
            .into_any()
        }
        Some(Blockstufe::Staerke(v)) => {
            let werte = RwSignal::new(v);
            let setze = setze.clone();
            let zeilen = move || {
                let setze = setze.clone();
                werte
                    .get()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (g, e))| {
                        let setze = setze.clone();
                        view! {
                            <label class="eigenschaft-feld"><span class="name">{g}</span>
                                <input type="number" step="any" data-exponent=i prop:value=e.to_string()
                                    on:change=move |ev| {
                                        if let Ok(x) = protokoll::dezimalpunkt(&event_target_value(&ev)).parse::<f64>() {
                                            werte.try_update(|w| if let Some(p) = w.get_mut(i) { p.1 = x; });
                                            if let Some(w) = werte.try_get_untracked() {
                                                setze(Blockstufe::Staerke(w), t!("Exponent geändert", "Exponent changed"));
                                            }
                                        }
                                    }
                                />
                            </label>
                        }
                    })
                    .collect_view()
            };
            view! {
                <p class="rest">{t!("Exponent je Größe: Das Produkt der Potenzen bleibt gleich. 1 heißt verhältnisgleich, −1 umgekehrt.", "Exponent per quantity: the product of the powers stays constant. 1 means proportional, −1 inversely.")}</p>
                {zeilen}
            }
            .into_any()
        }
        _ => ().into_any(),
    };
    let formel_editor = {
        let setze = setze.clone();
        let setze2 = setze.clone();
        let (datei, ebene) = crate::zeichnen::formelort();
        let block = name.clone();
        move || {
            let block = block.clone();
            let setze = setze.clone();
            let setze2 = setze2.clone();
            formel_offen.get().then(|| view! {
                <label class="eigenschaft-feld formel">
                    <span>{t!("Formel", "Formula")}</span>
                    <input type="text" data-feld="formel" node_ref=formel_feld placeholder=t!("z. B. P = M*om oder tau <= tau_zul", "e.g. P = M*om or tau <= tau_zul")
                        data-wn-formel="" data-datei=datei data-ebene=ebene data-block=block autocomplete="off" spellcheck="false"
                        prop:value=move || formel.get()
                        on:input=move |ev| formel.set(event_target_value(&ev))
                        on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); if let Some(f) = formel.try_get_untracked() { setze(Blockstufe::Text(f), t!("Formel gespeichert", "Formula saved")); } }
                    />
                    <button type="button" data-knopf="formel" on:click=move |_| if let Some(f) = formel.try_get_untracked() { setze2(Blockstufe::Text(f), t!("Formel gespeichert", "Formula saved")); }>{t!("übernehmen", "apply")}</button>
                </label>
            })
        }
    };
    let entfernen = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::Entfernen(vec![format!("block:{name}")]),
                t!(
                    "Block entfernt (Strg+Z holt ihn zurück)",
                    "Block removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    // Ein Block `A: A = Formel` zu einer Größe A ohne Formel geht in ihre Zeile.
    let in_groesse = (blk.form == BlockForm::Gleichung
        && blk
            .formel
            .split_once('=')
            .is_some_and(|(links, _)| links.trim() == name)
        && bildstand.is_some_and(|s| {
            s.groessen()
                .iter()
                .any(|g| g.name.als_str() == name && g.formel.is_none() && !matches!(g.lauf, protokoll::Laufrolle::Laufgroesse { .. }))
        }))
    .then(|| {
        let name = name.clone();
        view! {
            <p class="in-groesse">
                <button type="button" data-knopf="block-als-formel" title=t!(
                    format!("Schreibt die Formel in die Zeile der Größe: quantity {name} [...] = …; der Block verschwindet aus dem Bild"),
                    format!("Writes the formula into the quantity's line: quantity {name} [...] = …; the block disappears from the picture")
                ) on:click=move |_| b.fuehre(
                    Befehl::BlockAlsFormel { block: name.clone() },
                    t!("Formel steht jetzt bei der Größe", "The formula is now on the quantity"),
                )>{t!("In die Größe schreiben", "Write into the quantity")}</button>
            </p>
        }
    });
    view! {
        <div class="bearbeiten" data-bearbeiten="block">
            <label class="eigenschaft-feld"><span>"Name"</span><Namensfeld art="block" name=name.clone() b/></label>
            {in_groesse}
            {jetzt.is_some().then(|| view! { <div class="leiter" role="group" aria-label=t!("Wissensform", "Form of knowledge")>{leiter}</div> })}
            // Offen ist nur der Editor des blauen Reiters.
            <div class="stufen-editor" style:display=move || (formel_offen.get() && jetzt != Some(3)).then_some("none")>{editor}</div>
            {formel_editor}
            {(blk.form != BlockForm::Katalog).then(|| view! { <Blocktext name=name.clone() zeilen groessen=groessen.clone() tabelle=matches!(blk.form, BlockForm::Fallblock | BlockForm::Kennlinie) b/> })}
            <button type="button" class="entfernen" data-knopf="entfernen" on:click=entfernen>{t!("Block entfernen", "Remove block")}</button>
        </div>
    }
}

/// Ein Zeilenname, wie er in der Datei steht: in Anführungszeichen, wenn er kein
/// Bezeichner ist (`"6204"`, `"M10x1,5"`).
fn zeilenname_im_text(z: &str) -> String {
    let mut zeichen = z.chars();
    let bezeichner = zeichen
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && zeichen.all(|c| c.is_alphanumeric() || c == '_');
    if bezeichner {
        z.to_owned()
    } else {
        format!("\"{z}\"")
    }
}

/// Der Text eines Katalogs aus einer einfachen Auswahl mit `groesse` als einziger Spalte;
/// jede Zeile bekommt den Wert 1.
fn katalog_aus_auswahl(name: &str, zeilen: &[String], groesse: &str) -> String {
    use std::fmt::Write as _;
    let mut text = format!("catalog {name}: {groesse}\n");
    for z in zeilen {
        let _ = writeln!(text, "    {}: 1", zeilenname_im_text(z));
    }
    text
}

/// Der erste freie Zeilenname `Z1`, `Z2` … neben `zeilen`.
fn freie_zeile(zeilen: &[String]) -> String {
    (1..=zeilen.len() + 1)
        .map(|i| format!("Z{i}"))
        .find(|z| !zeilen.contains(z))
        .unwrap_or_default()
}

/// Was eine Größe mit den Katalogen der Ebene zu tun hat: aus welchem sie kommt, oder in
/// welchen (bestehenden oder neuen) sie als Spalte gehen kann.
#[component]
fn GroesseImKatalog(name: String, b: Bearbeiten) -> impl IntoView {
    let kataloge = use_context::<Bildstand>()
        .map(Bildstand::kataloge)
        .unwrap_or_default();
    if let Some(k) = kataloge.iter().find(|k| k.spalten.contains(&name)) {
        return view! {
            <p class="rest" data-groesse-katalog=k.name.clone()>
                {t!(format!("Kommt aus dem Katalog {}: Ihr Wert ist der der gewählten Zeile. Die Zeilen bearbeitet man beim Katalog.", k.name), format!("Comes from the catalog {}: its value is that of the chosen row. Rows are edited at the catalog.", k.name))}
            </p>
        }
        .into_any();
    }
    let optionen = kataloge
        .iter()
        .map(|k| {
            let titel = if k.katalog {
                t!(format!("Katalog {}", k.name), format!("catalog {}", k.name))
            } else {
                t!(
                    format!("Auswahl {} (wird Katalog)", k.name),
                    format!("choice {} (becomes a catalog)", k.name)
                )
            };
            view! { <option value=k.name.clone()>{titel}</option> }
        })
        .collect_view();
    let aufnehmen = move |z: String| {
        if z.is_empty() {
            return;
        }
        if z == "+neu" {
            b.fuehre(
                Befehl::Katalog(protokoll::Katalogaenderung::Neu {
                    name: String::new(),
                    spalten: vec![name.clone()],
                }),
                t!(
                    "Katalog angelegt: rechts die Zeilen eintragen (Strg+Z holt es zurück)",
                    "Catalog created: enter the rows on the right (Ctrl+Z brings it back)"
                ),
            );
            return;
        }
        let Some(k) = kataloge.iter().find(|k| k.name == z) else {
            return;
        };
        let text = t!(
            "Spalte angelegt, alle Werte stehen auf 1 und sind einzutragen (Strg+Z nimmt sie zurück)",
            "Column created, all values are 1 and need to be filled in (Ctrl+Z takes it back)"
        );
        if k.katalog {
            b.fuehre(
                Befehl::Katalog(protokoll::Katalogaenderung::SpalteAnlegen {
                    katalog: k.name.clone(),
                    groesse: name.clone(),
                    werte: vec!["1".to_owned(); k.zeilen.len()],
                }),
                text,
            );
        } else {
            b.fuehre(
                Befehl::Auswahltext {
                    auswahl: k.name.clone(),
                    text: katalog_aus_auswahl(&k.name, &k.zeilen, &name),
                },
                text,
            );
        }
    };
    view! {
        <div class="eigenschaft-feld katalog-wahl" title=t!("Die Größe als Spalte eines Katalogs: Ihr Wert kommt dann aus der gewählten Zeile, z. B. die Streckgrenze aus dem Werkstoff.", "The quantity as a column of a catalog: its value then comes from the chosen row, e.g. the yield strength from the material.")>
            <span>{t!("Katalog", "Catalog")}</span>
            <select data-feld="katalog" on:change=move |ev| aufnehmen(event_target_value(&ev))>
                <option value="" selected=true>{t!("Wert aus einem Katalog …", "Value from a catalog …")}</option>
                {optionen}
                <option value="+neu">{t!("neuer Katalog", "new catalog")}</option>
            </select>
        </div>
    }
    .into_any()
}

/// Eine Auswahl oder einen Katalog bearbeiten: Name, Zeilen als Text, eine Zeile dazu,
/// entfernen.
#[component]
fn AuswahlBearbeiten(
    a: protokoll::AuswahlInfo,
    zeilen: protokoll::Zeilen,
    b: Bearbeiten,
) -> impl IntoView {
    let name = a.name.to_string();
    let spalten: Vec<String> = a.katalog.as_ref().map_or_else(Vec::new, |t| {
        t.spalten.iter().map(ToString::to_string).collect()
    });
    let reihen: Vec<String> = a
        .zeilen
        .eintraege()
        .iter()
        .map(ToString::to_string)
        .collect();
    let ist_katalog = a.katalog.is_some();
    let satz = if ist_katalog {
        t!(
            format!(
                "Katalog: {}, je Zeile ein Wert für {}. Ein Punkt oder eine Frage wählt eine Zeile.",
                if reihen.len() == 1 {
                    "1 Zeile".to_owned()
                } else {
                    format!("{} Zeilen", reihen.len())
                },
                spalten.join(", ")
            ),
            format!(
                "Catalog: {}, each with a value for {}. A point or a question picks a row.",
                if reihen.len() == 1 {
                    "1 row".to_owned()
                } else {
                    format!("{} rows", reihen.len())
                },
                spalten.join(", ")
            )
        )
    } else {
        t!(
            format!(
                "Auswahl ohne Zahl: {}. Mit Spalten wird sie ein Katalog (Vorlage Katalog, oder bei einer Größe „Katalog“).",
                reihen.join(", ")
            ),
            format!(
                "Choice without numbers: {}. With columns it becomes a catalog (template Catalog, or “Catalog” at a quantity).",
                reihen.join(", ")
            )
        )
    };
    // Eine neue Zeile bekommt die Werte der letzten (wie im Reiter Punkte).
    let letzte: Vec<String> = a
        .katalog
        .as_ref()
        .and_then(|t| t.zeilen.eintraege().last())
        .map_or_else(Vec::new, |z| z.werte.iter().map(|w| kurz(*w)).collect());
    let zeile_dazu = {
        let name = name.clone();
        let neu = freie_zeile(&reihen);
        move |_| {
            b.fuehre(
                Befehl::Katalog(protokoll::Katalogaenderung::ZeileAnlegen {
                    katalog: name.clone(),
                    name: neu.clone(),
                    werte: letzte.clone(),
                    nach: None,
                }),
                t!(
                    "Zeile angelegt (Strg+Z holt es zurück)",
                    "Row created (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    let entfernen = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::Entfernen(vec![format!("auswahl:{name}")]),
                t!(
                    "Entfernt (Strg+Z holt es zurück)",
                    "Removed (Ctrl+Z brings it back)"
                ),
            );
        }
    };
    view! {
        <div class="bearbeiten" data-bearbeiten="auswahl">
            <label class="eigenschaft-feld"><span>"Name"</span><Namensfeld art="auswahl" name=name.clone() b/></label>
            <p class="rest">{satz}</p>
            <Blocktext name=name.clone() zeilen groessen=spalten tabelle=true auswahl=true b/>
            <p><button type="button" data-knopf="zeile-dazu" title=t!("Neue Zeile am Ende, mit den Werten der letzten", "New row at the end, with the values of the last one") on:click=zeile_dazu>{t!("+ Zeile", "+ Row")}</button></p>
            <button type="button" class="entfernen" data-knopf="entfernen" on:click=entfernen>{if ist_katalog { t!("Katalog entfernen", "Remove catalog") } else { t!("Auswahl entfernen", "Remove choice") }}</button>
        </div>
    }
}
