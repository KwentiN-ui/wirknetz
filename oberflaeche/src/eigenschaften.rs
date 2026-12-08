//! Rechte Spalte der Vorwahl Bauen (M18 B6): was der Kern über das gewählte Element weiß,
//! nur lesend. Beschreibung und Formelzeichen nebeneinander.

use leptos::prelude::*;
use protokoll::{BlockForm, Blockinhalt, Ebenenelement, Ebenenknoten, Wertart, Wertemenge};

use crate::ebenenbild::{Bildstand, Wahl};
use crate::teile::{art, bereich_text};
use crate::zeichnen::{ARTEN, Bearbeiten, art_aus, art_wert};
use protokoll::{Befehl, BlockInfo, Blockstufe, GroesseInfo, Groessenangaben};

fn zeile(name: &'static str, wert: String) -> impl IntoView + use<> {
    view! { <tr><th>{name}</th><td>{wert}</td></tr> }
}

fn form_wort(f: BlockForm) -> &'static str {
    match f {
        BlockForm::Abhaengigkeit => "Abhängigkeit (Wissen ohne Zahl)",
        BlockForm::Waage => "Waage (Wissen ohne Zahl)",
        BlockForm::Staerke => "Stärke (Potenzgesetz)",
        BlockForm::Gleichung => "Gleichung",
        BlockForm::Ungleichung => "Ungleichung (Nachweis)",
        BlockForm::Fallblock => "Fallblock",
        BlockForm::Kennlinie => "Kennlinie",
        BlockForm::Katalog => "Katalogspalte",
    }
}

fn menge_text(m: &Wertemenge, wa: Wertart) -> String {
    let menge = match m {
        Wertemenge::Stetig => "stetig".to_owned(),
        Wertemenge::Ganz => "ganzzahlig".to_owned(),
        Wertemenge::Liste(w) => format!(
            "nur {}",
            w.iter()
                .map(|x| crate::format::zahl(*x))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let vorzeichen = match wa {
        Wertart::Positiv => "positiv",
        Wertart::MitVorzeichen => "mit Vorzeichen",
    };
    format!("{menge}, {vorzeichen}")
}

#[expect(clippy::too_many_lines, reason = "eine Ansicht je Art des Elements")]
fn inhalt(k: &Ebenenknoten) -> AnyView {
    let zeilen = if k.zeilen.erste == k.zeilen.letzte {
        format!("{}", k.zeilen.erste)
    } else {
        format!("{} bis {}", k.zeilen.erste, k.zeilen.letzte)
    };
    match &k.element {
        Ebenenelement::Groesse(g) => view! {
            <h3 class="eigenschaft-titel">
                <span class="beschreibung">{g.beschreibung.clone()}</span>
                " " <span class="name">{g.name.to_string()}</span>
            </h3>
            <table class="eigenschaften">
                {zeile("Größe", g.name.to_string())}
                {zeile("Beschreibung", g.beschreibung.clone())}
                {zeile("Einheit", g.einheit.clone())}
                {zeile("Art", match art(g.art) { "" => "folgt aus dem Modell".to_owned(), a => a.to_owned() })}
                {zeile("Bereich", match bereich_text(g.bereich) { b if b.is_empty() => "ohne".to_owned(), b => b })}
                {zeile("Wertemenge", menge_text(&g.menge, g.wertart))}
                {g.anschluss.then(|| zeile("Anschluss", "ja, am Rand jedes Teils".to_owned()))}
                {zeile("Zeilen", zeilen)}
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
                Blockinhalt::Kennlinie(k) => format!("{} über {}", k.y, k.x),
                Blockinhalt::Katalogspalte { katalog, spalte } => {
                    format!("Spalte {spalte} aus Katalog {katalog}")
                }
            };
            view! {
                <h3 class="eigenschaft-titel"><span class="name">{b.name.to_string()}</span></h3>
                <table class="eigenschaften">
                    {zeile("Block", b.name.to_string())}
                    {zeile("Wissensform", form_wort(b.form).to_owned())}
                    {zeile("Zeilen", zeilen)}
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
                    {zeile(if a.katalog.is_some() { "Katalog" } else { "Auswahl" }, a.name.to_string())}
                    {zeile("Zeilen der Wahl", werte)}
                    {zeile("Zeilen", zeilen)}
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
                            <button type="button" class="trennen" data-trennen=innen.clone() title="Übergabe lösen"
                                on:click=move |_| b.fuehre(Befehl::Trennen { teil: teil.clone(), innen: innen.clone() }, "Getrennt")>"×"</button>
                        }
                    });
                    let rechts = a.aussen.as_ref().map_or_else(
                        || view! { <span class="rest">"offen"</span> }.into_any(),
                        |g| view! { "= "<span class="name">{g.to_string()}</span> " " {trennen} }.into_any(),
                    );
                    let art = if a.anschluss { "Anschluss" } else { "kein Anschluss, von außen benutzt" };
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
                <h4>"Anschlüsse"</h4>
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
                    <h4>"Von außen benutzt"</h4>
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
                    {zeile("Teil", name.to_string())}
                    {zeile("Baustein", baustein.to_string())}
                    {zeile("Verwendungen", verwendungen.to_string())}
                    {zeile("Zeilen", zeilen)}
                </table>
                {anschluesse_view}
                {(!gleichgesetzt.is_empty()).then(|| view! {
                    <h4>"Weitere Übergaben"</h4>
                    <table class="uebergaben">{uebergaben}</table>
                })}
                {(anschluesse.is_empty() && gleichgesetzt.is_empty()).then(|| view! {
                    <p class="rest">"Der Baustein hat keine Anschlüsse, und nichts ist übergeben."</p>
                })}
                {benutzt}
            }
            .into_any()
        }
    }
}

/// Eigenschaften des gewählten Elements.
#[component]
pub(crate) fn Eigenschaften(wahl: Memo<Option<Wahl>>) -> impl IntoView {
    let bildstand = use_context::<Bildstand>();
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
                            <button type="button" data-knopf="anschluesse-an" on:click=move |_| b.fuehre(Befehl::Anschluss { groessen: an.clone(), an: true }, "Zu Anschlüssen gemacht")>{format!("{k} Größen zu Anschlüssen machen")}</button>
                            " "
                            <button type="button" data-knopf="anschluesse-ab" on:click=move |_| b.fuehre(Befehl::Anschluss { groessen: ab.clone(), an: false }, "Keine Anschlüsse mehr")>"keine Anschlüsse"</button>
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
                            crate::zeichnen::ZU_BAUSTEIN,
                        );
                    }
                };
                let weg = move |_| {
                    b.fuehre(
                        Befehl::Entfernen(liste.clone()),
                        "Entfernt (Strg+Z holt alles zurück)",
                    );
                };
                return view! {
                    <div class="bearbeiten" data-bearbeiten="mehrere">
                        <p><strong>{format!("{n} Elemente gewählt")}</strong></p>
                        <p class="rest">"Ziehen verschiebt alle; Umschalt+Klick nimmt eines dazu oder heraus; Taste B macht aus den gewählten Größen einen Block."</p>
                        {anschluss_knoepfe}
                        <p><button type="button" data-knopf="zu-baustein" title="Die gewählten Elemente wandern in einen neuen Baustein; an ihrer Stelle steht ein Teil. Erst kommt eine Vorschau." on:click=zu_baustein>"Zu Baustein machen …"</button></p>
                        <button type="button" class="entfernen" data-knopf="entfernen" on:click=weg>{format!("{n} entfernen")}</button>
                    </div>
                }
                .into_any();
            }
        }
        let Some(w) = wahl.get() else {
            let bilanz = bildstand.and_then(ebenenbilanz);
            return view! {
                <p class="rest">"Wähle ein Element im Bild der Ebene."</p>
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
                        view! { <BlockBearbeiten blk=blk.clone() b/> }.into_any()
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
                    _ => ().into_any(),
                };
                view! { <div class="eigenschaft" data-eigenschaft=w.als_wert()>{teil}{inhalt(&k)}</div> }
                    .into_any()
            }
            None => {
                view! { <p class="rest">{format!("{} steht nicht im Bild.", w.als_wert())}</p> }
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
        b.bau.bilanz.map(|z| bilanz_satz(z, im_baustein))
    })
}

/// Die Bilanz einer Ebene als ein Satz: Größen, Gleichungen, Werte vorzugeben.
fn bilanz_satz(z: protokoll::Bilanz, im_baustein: bool) -> String {
    let wer = if im_baustein {
        "Dieser Baustein für sich"
    } else {
        "Diese Ebene samt ihrer Teile"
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
        format!(" und {}", zahl(z.nachweise, "Nachweis", "Nachweise"))
    };
    let folge = match z.vorzugeben {
        0 => "nichts ist vorzugeben.".to_owned(),
        1 => "1 Wert ist vorzugeben.".to_owned(),
        n if n > 1 => format!("{n} Werte sind vorzugeben."),
        n => format!(
            "{} mehr als Größen: Etwas ist doppelt bestimmt.",
            zahl(n.unsigned_abs(), "Gleichung", "Gleichungen")
        ),
    };
    format!(
        "{wer}: {}, {}{nachweise}; {folge}",
        zahl(z.groessen, "Größe", "Größen"),
        zahl(z.gleichungen, "Gleichung", "Gleichungen"),
    )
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
        let mit_block = name.to_owned();
        return Some(
            view! {
                <p class="bau-satz" data-bau-satz="ohne-verwendung">
                    "Kein Block und kein Teil nennt diese Größe; sie wirkt noch nicht."
                    <button type="button" data-bau-knopf="block" title="Legt einen Block mit dieser Größe an; weitere Größen hängt man per Linie an." on:click=move |_| {
                        FORMEL_FOKUS.with(|f| f.set(crate::erkunden::jetzt_ms()));
                        b.fuehre(
                            Befehl::BlockAnlegen { name: String::new(), groessen: vec![mit_block.clone()], ort: None },
                            "Block angelegt. Weitere Größen per Linie vom Rand anhängen.",
                        );
                    }>"Block mit ihr anlegen"</button>
                </p>
            }
            .into_any(),
        );
    }
    block.map(|(blk, katalog)| {
        let satz = if katalog {
            format!("Die Größe kommt nur aus dem Katalog {blk} und steht sonst nirgends. Das ist oft gewollt, etwa für einen Wert zum Ablesen.")
        } else {
            format!("Nur der Block „{blk}“ nennt diese Größe: Sie hängt an nichts sonst. Das ist oft gewollt, etwa für ein Ergebnis zum Ablesen.")
        };
        view! {
            <p class="bau-satz" data-bau-satz="in-einem-block">
                {satz}
            </p>
        }
        .into_any()
    })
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
            "Umbenannt, auch überall, wo der Name vorkommt",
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

/// Eine Größe bearbeiten: Name, Beschreibung, Einheit, Art, Bereich; einen Nachweis an
/// ihr anlegen; entfernen.
#[component]
fn GroesseBearbeiten(g: GroesseInfo, b: Bearbeiten) -> impl IntoView {
    let name = g.name.to_string();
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
                    "Kein Anschluss mehr (Strg+Z holt ihn zurück)"
                } else {
                    "Ist jetzt Anschluss: am Rand jedes Teils sichtbar"
                },
            );
        };
        view! {
            <label class="eigenschaft-feld anschluss-schalter" title="Ein Anschluss ist eine Größe, die der Baustein nach außen zeigt: ein Platz am Rand jedes Teils, an den man von außen eine Größe übergibt.">
                <span>"Anschluss"</span>
                <input type="checkbox" data-feld="anschluss" prop:checked=anschluss on:change=umschalten/>
                <span class="rest">"am Rand jedes Teils zeigen"</span>
            </label>
        }
    });
    let beschreibung = RwSignal::new(g.beschreibung.clone());
    let einheit = RwSignal::new(g.einheit.clone());
    let art = RwSignal::new(g.art);
    let bereich = RwSignal::new(
        g.bereich
            .map(|x| format!("{}..{}", x.unten, x.oben))
            .unwrap_or_default(),
    );
    let aendern = {
        let name = name.clone();
        move || {
            let (Some(einheit), Some(art), Some(bereich), Some(beschreibung)) = (
                einheit.try_get_untracked(),
                art.try_get_untracked(),
                bereich.try_get_untracked(),
                beschreibung.try_get_untracked(),
            ) else {
                return;
            };
            b.fuehre(
                Befehl::GroesseAendern {
                    name: name.clone(),
                    angaben: Groessenangaben {
                        name: name.clone(),
                        einheit,
                        art,
                        bereich,
                        beschreibung,
                        anschluss,
                    },
                },
                "Größe geändert",
            );
        }
    };
    let aendern_art = aendern.clone();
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
                "Nachweis angelegt",
            );
            rechts.try_set(String::new());
        }
    };
    let nachweis2 = nachweis.clone();
    let entfernen = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::Entfernen(vec![format!("groesse:{name}")]),
                "Größe entfernt (Strg+Z holt sie zurück)",
            );
        }
    };
    view! {
        <div class="bearbeiten" data-bearbeiten="groesse">
            <label class="eigenschaft-feld"><span>"Zeichen"</span><Namensfeld art="groesse" name=name.clone() b/></label>
            {feld("Beschreibung", "beschreibung", beschreibung, "wofür die Größe steht")}
            {feld("Einheit", "einheit", einheit, "1")}
            <label class="eigenschaft-feld">
                <span>"Art"</span>
                <select data-feld="art" on:change=move |ev| { art.try_set(art_aus(&event_target_value(&ev))); aendern_art(); }>
                    {ARTEN.iter().map(|(a, t)| view! { <option value=art_wert(*a) selected=*a == g.art>{*t}</option> }).collect_view()}
                </select>
            </label>
            {feld("Bereich", "bereich", bereich, "von..bis, etwa 0.02..0.1")}
            // Unsicher ohne Bereich: Die Antwort kann ihre Unschärfe nicht zeigen (Scheibe 6).
            {move || (art.try_get() == Some(protokoll::Art::Unsicher) && bereich.try_with(|b| b.trim().is_empty()).unwrap_or(false)).then(|| view! {
                <p class="rest unsicher-ohne-bereich" data-unsicher-ohne-bereich="">
                    "Unsicher, aber ohne Bereich: Erst mit von..bis zeigt die Antwort, wie weit sie sich bewegt, wenn diese Größe streut."
                </p>
            })}
            {schalter}
            <div class="eigenschaft-feld nachweis-neu">
                <span>"Nachweis"</span>
                <span class="name">{name.clone()}</span>" ≤ "
                <input type="text" data-feld="nachweis" placeholder="Grenze, etwa tau_zul"
                    prop:value=move || rechts.get()
                    on:input=move |ev| rechts.set(event_target_value(&ev))
                    on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); nachweis(); }
                />
                <button type="button" data-knopf="nachweis" on:click=move |_| nachweis2()>"anlegen"</button>
            </div>
            <button type="button" class="entfernen" data-knopf="entfernen" on:click=entfernen>"Größe entfernen"</button>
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
            format!("{} im Baustein zum Anschluss machen", gestrichelt.join(""))
        } else {
            format!("{n} benutzte Größen im Baustein zu Anschlüssen machen")
        };
        let klick = move |_| {
            b.fuehre_im_baustein(
                &baustein,
                Befehl::Anschluss {
                    groessen: gestrichelt.clone(),
                    an: true,
                },
                "Im Baustein zu Anschlüssen gemacht (gilt für jedes Teil)",
            );
        };
        view! {
            <button type="button" data-knopf="zu-anschluessen" title="Gestrichelte Plätze: Größen, die von außen benutzt werden, ohne dass der Baustein sie als Anschluss zeigt." on:click=klick>{text}</button>
        }
    });
    let hinweis = ohne.then(|| {
        view! {
            <p class="rest">"Der Baustein zeigt noch keine Anschlüsse. Doppelklick auf das Teil öffnet ihn; dort macht der Haken „Anschluss“ an einer Größe sie zum Platz am Rand."</p>
        }
    });
    let aufloesen = {
        let teil = name.clone();
        move |_| {
            b.pruefe(
                Befehl::Aufloesen { teil: teil.clone() },
                crate::zeichnen::AUFGELOEST,
            );
        }
    };
    let entfernen = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::Entfernen(vec![format!("teil:{name}")]),
                "Teil entfernt (Strg+Z holt es zurück)",
            );
        }
    };
    view! {
        <div class="bearbeiten" data-bearbeiten="teil">
            <label class="eigenschaft-feld"><span>"Name"</span><Namensfeld art="teil" name=name.clone() b/></label>
            {zu_anschluessen}
            {hinweis}
            <p><button type="button" data-knopf="aufloesen" title="Der Inhalt des Teils kommt auf diese Ebene, das Teil fällt weg. Erst kommt eine Vorschau." on:click=aufloesen>"Auflösen …"</button></p>
            <button type="button" class="entfernen" data-knopf="entfernen" on:click=entfernen>"Teil entfernen"</button>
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

/// Einen Block bearbeiten: Name, Leiter der Wissensformen mit dem Editor der Stufe,
/// entfernen.
#[component]
fn BlockBearbeiten(blk: BlockInfo, b: Bearbeiten) -> impl IntoView {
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
        let namen = ["Abhängigkeit", "Waage", "Stärke", "Formel"];
        let hilfe = [
            "Diese Größen hängen zusammen; mehr ist nicht bekannt.",
            "Welche Größen gemeinsam steigen und welche einander ausgleichen.",
            "Wie stark jede Größe wirkt: Exponent eines Potenzgesetzes.",
            "Der volle Zusammenhang als Gleichung oder Nachweis.",
        ];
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
                    let nach = if senken { "Gesenkt" } else { "Gehoben" };
                    match i {
                        0 => setze(Blockstufe::Abhaengigkeit(groessen.clone()), &format!("{nach}: Abhängigkeit (Strg+Z holt das Wissen zurück)")),
                        1 => {
                            let waage = exp.as_deref().and_then(waage_aus).unwrap_or_else(|| {
                                let (l, r) = groessen.split_at(groessen.len().min(1));
                                Blockstufe::Waage { links: l.to_vec(), rechts: r.to_vec() }
                            });
                            setze(waage, &format!("{nach}: Waage. Die Seiten unten prüfen."));
                        }
                        2 => {
                            let v = exp.unwrap_or_else(|| groessen.iter().map(|g| (g.clone(), 1.0)).collect());
                            setze(Blockstufe::Staerke(v), &format!("{nach}: Stärke. Die Exponenten unten prüfen."));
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
                    <button type="button" class="stufe" class:aktiv=Some(i) == jetzt class:erreicht=jetzt.is_some_and(|j| i < j) data-stufe=i title=hilfe.get(i).copied().unwrap_or_default() on:click=klick>{*t}</button>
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
                            <button type="button" title="vom Block lösen" on:click=move |_| b.fuehre(Befehl::Verbinden { block: name.clone(), groesse: g2.clone(), loesen: true }, "Gelöst")>"×"</button>
                        </span>
                    }
                })
                .collect_view();
            view! {
                <p class="rest">"Weitere Größen: im Bild eine Linie vom Punkt am Rand einer Größe zum Block ziehen."</p>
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
                            setze(Blockstufe::Waage { links: l, rechts: r }, "Seite gewechselt");
                        };
                        view! { <button type="button" class="chip" data-waage=g.clone() title="auf die andere Seite" on:click=wechsel>{g.clone()}" ⇄"</button> }
                    })
                    .collect_view()
            };
            view! {
                <p class="rest">"Links und rechts steigen gemeinsam; auf derselben Seite gleicht eine Größe die andere aus. Klick wechselt die Seite."</p>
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
                                                setze(Blockstufe::Staerke(w), "Exponent geändert");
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
                <p class="rest">"Exponent je Größe: Das Produkt der Potenzen bleibt gleich. 1 heißt verhältnisgleich, −1 umgekehrt."</p>
                {zeilen}
            }
            .into_any()
        }
        _ => ().into_any(),
    };
    let formel_editor = {
        let setze = setze.clone();
        let setze2 = setze.clone();
        move || {
            let setze = setze.clone();
            let setze2 = setze2.clone();
            formel_offen.get().then(|| view! {
                <label class="eigenschaft-feld formel">
                    <span>"Formel"</span>
                    <input type="text" data-feld="formel" node_ref=formel_feld placeholder="etwa P = M*om oder tau <= tau_zul"
                        prop:value=move || formel.get()
                        on:input=move |ev| formel.set(event_target_value(&ev))
                        on:keydown=move |ev| if ev.key() == "Enter" { ev.prevent_default(); if let Some(f) = formel.try_get_untracked() { setze(Blockstufe::Text(f), "Formel gespeichert"); } }
                    />
                    <button type="button" data-knopf="formel" on:click=move |_| if let Some(f) = formel.try_get_untracked() { setze2(Blockstufe::Text(f), "Formel gespeichert"); }>"übernehmen"</button>
                </label>
            })
        }
    };
    let entfernen = {
        let name = name.clone();
        move |_| {
            b.fuehre(
                Befehl::Entfernen(vec![format!("block:{name}")]),
                "Block entfernt (Strg+Z holt ihn zurück)",
            );
        }
    };
    view! {
        <div class="bearbeiten" data-bearbeiten="block">
            <label class="eigenschaft-feld"><span>"Name"</span><Namensfeld art="block" name=name.clone() b/></label>
            {jetzt.is_some().then(|| view! { <div class="leiter" role="group" aria-label="Wissensform">{leiter}</div> })}
            {editor}
            {formel_editor}
            <button type="button" class="entfernen" data-knopf="entfernen" on:click=entfernen>"Block entfernen"</button>
        </div>
    }
}
