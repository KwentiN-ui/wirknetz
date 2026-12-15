//! Die rechte Spalte der Vorwahl Bauen: was über das gewählte Element bekannt ist, und sein
//! Formular. Eine Wahl zeigt das Formular ihrer Art (Größe, Block, Auswahl/Katalog, Teil,
//! Werkzeug), mehrere eine Sammelkarte, keine die Bilanz der Ebene.
//!
//! Jede Änderung ist ein Befehl über [`crate::aendern`] an die Ebene des gezeigten Bilds.
//! Die Karte liest das Bild aus [`crate::ebene::Ebenenstand::gezeigt`]; jedes neue Bild baut
//! das Formular neu (mit den Werten aus der Datei).

use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{Befehl, Blockinhalt, Ebenenelement, Ebenenknoten, Ebenenwahl, GroesseInfo};

use super::saetze::{
    bereich_text, bilanz_satz, form_wort, menge_text, werkzeug_anteil, werkzeug_wort, zeilen_text,
};
use crate::aendern::{self, Ziel};
use crate::auswahl::Gewaehlt;
use crate::ebene::Bildlage;
use crate::ebene::Geteilt;
use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;

/// Das Bild, auf dem die Karte arbeitet, mit dem, was die Formulare daraus brauchen.
#[derive(Clone, PartialEq)]
pub struct Karte(pub Geteilt<Bildlage>);

/// Kurz: Name, Spalten und Zeilen einer Auswahl oder eines Katalogs der Ebene.
#[derive(Debug, Clone, PartialEq)]
pub struct Katalogkurz {
    /// Name.
    pub name: String,
    /// Spalten (leer bei einer Auswahl ohne Zahlen).
    pub spalten: Vec<String>,
    /// Zeilennamen.
    pub zeilen: Vec<String>,
    /// Ob es ein Katalog ist.
    pub katalog: bool,
}

impl Karte {
    fn b(&self) -> &Bildlage {
        &self.0.0
    }

    /// Wohin Befehle gehen.
    #[must_use]
    pub fn ziel(&self) -> Ziel {
        crate::ebene::aktion::ziel(self.b())
    }

    /// Wohin Befehle an den Baustein `baustein` gehen (aus seiner Datei).
    #[must_use]
    pub fn ziel_im_baustein(&self, baustein: &str) -> Ziel {
        let kopf = &self.b().kopf;
        let datei = kopf
            .einsetzbar
            .iter()
            .find(|w| !w.ist_anschlussart() && w.name.als_str() == baustein)
            .and_then(|w| w.aus.clone())
            .unwrap_or_else(|| kopf.datei.clone());
        Ziel {
            datei,
            ebene: Ebenenwahl::Baustein(protokoll::BausteinName::neu(baustein)),
        }
    }

    /// Die Anschlussarten, die sich in dieser Ebene als `port` einsetzen lassen.
    #[must_use]
    pub fn anschlussarten(&self) -> Vec<protokoll::Bausteinwahl> {
        self.b()
            .kopf
            .einsetzbar
            .iter()
            .filter(|w| w.ist_anschlussart())
            .cloned()
            .collect()
    }

    /// Ob die Ebene ein Baustein ist.
    #[must_use]
    pub fn im_baustein(&self) -> bool {
        matches!(self.b().kopf.ebene, Ebenenwahl::Baustein(_))
    }

    /// Ob die Ebene die oberste der offenen Datei ist.
    #[must_use]
    pub fn oberste(&self) -> bool {
        self.b().kopf.ebene == Ebenenwahl::Oberste
    }

    /// Alle Größen der Ebene.
    #[must_use]
    pub fn groessen(&self) -> Vec<GroesseInfo> {
        self.b()
            .lage
            .knoten
            .iter()
            .filter_map(|k| match &k.element {
                Ebenenelement::Groesse(g) => Some(g.clone()),
                _ => None,
            })
            .collect()
    }

    /// Die Laufgrößen der Ebene.
    #[must_use]
    pub fn laufgroessen(&self) -> Vec<String> {
        self.groessen()
            .into_iter()
            .filter(|g| matches!(g.lauf, protokoll::Laufrolle::Laufgroesse { .. }))
            .map(|g| g.name.to_string())
            .collect()
    }

    /// Die untere Grenze der Laufgröße `lauf`, wenn sie im Bild steht.
    #[must_use]
    pub fn untere_grenze(&self, lauf: &str) -> Option<String> {
        self.groessen()
            .into_iter()
            .find(|g| g.name.als_str() == lauf)
            .and_then(|g| match g.lauf {
                protokoll::Laufrolle::Laufgroesse { von, .. } => Some(von),
                _ => None,
            })
    }

    /// Die Blöcke der Ebene, die den Verlauf `feld` an einzelnen Stellen lesen: seine
    /// Randbedingungen, in der Reihenfolge des Bilds.
    #[must_use]
    pub fn randbedingungen(&self, feld: &str) -> Vec<protokoll::BlockInfo> {
        self.b()
            .lage
            .knoten
            .iter()
            .filter_map(|k| match &k.element {
                Ebenenelement::Block(b)
                    if b.randbedingung_fuer.iter().any(|g| g.als_str() == feld) =>
                {
                    Some(b.clone())
                }
                _ => None,
            })
            .collect()
    }

    /// Die Größen der Ebene, deren Kurzform den Verlauf `feld` an einzelnen Stellen liest
    /// (`quantity x0 [m] = x(0)`): Randbedingungen in einer Zeile.
    #[must_use]
    pub fn randgroessen(&self, feld: &str) -> Vec<GroesseInfo> {
        self.groessen()
            .into_iter()
            .filter(|g| g.randbedingung_fuer.iter().any(|f| f.als_str() == feld))
            .collect()
    }

    /// Auswahlen und Kataloge der Ebene.
    #[must_use]
    pub fn kataloge(&self) -> Vec<Katalogkurz> {
        self.b()
            .lage
            .knoten
            .iter()
            .filter_map(|k| match &k.element {
                Ebenenelement::Auswahl(a) => Some(Katalogkurz {
                    name: a.name.to_string(),
                    spalten: a.katalog.as_ref().map_or_else(Vec::new, |t| {
                        t.spalten.iter().map(ToString::to_string).collect()
                    }),
                    zeilen: a
                        .zeilen
                        .eintraege()
                        .iter()
                        .map(ToString::to_string)
                        .collect(),
                    katalog: a.katalog.is_some(),
                }),
                _ => None,
            })
            .collect()
    }

    /// Der Knoten zu `g`.
    #[must_use]
    pub fn knoten(&self, g: &Gewaehlt) -> Option<&Ebenenknoten> {
        let b = self.b();
        let (i, _) = b.knoten_von(g)?;
        b.lage.knoten.get(i)
    }

    /// Der Bauzustand (Hinweise vom Bauen).
    #[must_use]
    pub fn bau(&self) -> &protokoll::Bauzustand {
        &self.b().bau
    }

    /// Die Datei der Ebene.
    #[must_use]
    pub fn datei(&self) -> protokoll::DateiPfad {
        self.b().kopf.datei.clone()
    }

    /// Die Ebene.
    #[must_use]
    pub fn ebene(&self) -> Ebenenwahl {
        self.b().kopf.ebene.clone()
    }

    /// Eine Nummer, die sich mit jedem neuen Bild ändert (Schlüssel der Formulare).
    #[must_use]
    pub fn nummer(&self) -> usize {
        Arc::as_ptr(&self.0.0) as usize
    }
}

/// Führt `befehl` an der Ebene der Karte aus.
pub fn fuehre(fenster: Fensterzustand, karte: &Karte, befehl: Befehl, erledigt: &str) {
    aendern::fuehre(fenster, karte.ziel(), befehl, erledigt);
}

/// Die rechte Spalte.
#[component]
pub fn Eigenschaften() -> Element {
    let fenster = use_context::<Fensterzustand>();
    let gezeigt = {
        let e = fenster.ebene.read();
        e.gezeigt.clone().filter(|b| b.0.ort == e.ort)
    };
    let Some(bild) = gezeigt else {
        return rsx! {
            p { class: "rest", {t!("Die Eigenschaften zeigen sich zum Bild der Ebene (Reiter Ebene).", "Properties appear alongside the level picture (Level tab).")} }
        };
    };
    let karte = Karte(bild);
    let elemente = fenster.auswahl.read().elemente().to_vec();
    match elemente.as_slice() {
        [] => rsx! { Leer { karte } },
        [eins] => {
            let schluessel = format!("{eins:?}{}", karte.nummer());
            let g = eins.clone();
            rsx! {
                for s in std::iter::once(schluessel) {
                    div { key: "{s}", class: "eigenschaften-karte",
                        Einzeln { karte: karte.clone(), gewaehlt: g.clone() }
                    }
                }
            }
        }
        viele => rsx! { Mehrfach { karte, gewaehlt: viele.to_vec() } },
    }
}

/// Nichts gewählt: ein Satz dazu und die Bilanz der Ebene.
#[component]
fn Leer(karte: Karte) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let punkte = (fenster.code.ansicht)() == crate::code::Mittelansicht::Punkte;
    let bau = karte.bau();
    let bilanz = bau
        .bilanz
        .map(|z| bilanz_satz(z, karte.im_baustein()) + &werkzeug_anteil(&bau.werkzeuge));
    rsx! {
        if punkte {
            p { class: "rest", {t!("Klick auf eine Zeile der Tabelle zeigt hier ihre Größe.", "Clicking a row of the table shows its quantity here.")} }
        } else {
            p { class: "rest", {t!("Wähle ein Element im Bild der Ebene.", "Pick an element in the level picture.")} }
        }
        if let Some(t) = bilanz { p { class: "bilanz", "{t}" } }
        if karte.im_baustein() && !punkte {
            NeuerArtanschluss { karte: karte.clone() }
        }
    }
}

/// In der Ebene eines Bausteins: einen Anschluss mit Art (`port a: Flange`) anlegen, die
/// Art aus allen, die das Projekt und die Bibliotheken kennen.
#[component]
fn NeuerArtanschluss(karte: Karte) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let arten = karte.anschlussarten();
    let mut gewaehlt = use_signal(String::new);
    let name = use_signal(String::new);
    if arten.is_empty() {
        return rsx! {};
    }
    let schluessel = |w: &protokoll::Bausteinwahl| {
        format!(
            "{}|{}",
            w.aus.as_ref().map(ToString::to_string).unwrap_or_default(),
            w.name
        )
    };
    let jetzt = gewaehlt();
    let wahl = arten
        .iter()
        .find(|w| schluessel(w) == jetzt)
        .or_else(|| arten.first())
        .cloned();
    rsx! {
        div { class: "eigenschaft-feld artanschluss-neu",
            title: t!("Ein Anschluss mit Art bündelt Größen (etwa Weg und Kraft eines Flange): Teile verbinden ihn mit einer Linie, Flüsse summieren sich im Knoten zu null.", "A connector with a kind bundles quantities (e.g. position and force of a Flange): parts connect it with one line, flows sum to zero at the node."),
            span { {t!("Anschluss mit Art", "Connector")} }
            div { class: "artanschluss-zeile",
                select {
                    onchange: move |e| gewaehlt.set(e.value()),
                    for w in arten.iter() {
                        option { value: "{schluessel(w)}", selected: wahl.as_ref() == Some(w),
                            title: w.aus.as_ref().map(ToString::to_string).unwrap_or_default(),
                            "{w.name}"
                        }
                    }
                }
                crate::feld::Eingabefeld { wert: name, class: "mono artanschluss-name", platzhalter: t!("Name (a)", "name (a)") }
                button { r#type: "button",
                    disabled: wahl.is_none(),
                    onclick: move |_| {
                        if let Some(w) = &wahl {
                            crate::ebene::aktion::anschluss_anlegen(fenster, w.name.als_str(), w.aus.clone(), &name.peek());
                        }
                    },
                    {t!("Anlegen", "Add")}
                }
            }
        }
    }
}

/// Mehrere gewählt: anlegen als Anschlüsse, zu Baustein, entfernen.
#[component]
fn Mehrfach(karte: Karte, gewaehlt: Vec<Gewaehlt>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let n = gewaehlt.len();
    let groessen: Vec<String> = gewaehlt
        .iter()
        .filter_map(|g| match g {
            Gewaehlt::Groesse(n) => Some(n.to_string()),
            _ => None,
        })
        .collect();
    let k = groessen.len();
    let anschluesse = karte.im_baustein() && k > 0;
    let (an, ab) = (groessen.clone(), groessen);
    let (k1, k2) = (karte.clone(), karte.clone());
    rsx! {
        div { class: "bearbeiten",
            p { strong { {t!(format!("{n} Elemente gewählt"), format!("{n} elements chosen"))} } }
            p { class: "rest", {t!("Ziehen verschiebt alle; Umschalt+Klick nimmt eines dazu oder heraus; Taste B macht aus den gewählten Größen einen Block.", "Dragging moves all; Shift+click adds or removes one; key B makes a block from the chosen quantities.")} }
            if anschluesse {
                p {
                    button { r#type: "button",
                        onclick: move |_| fuehre(fenster, &k1, Befehl::Anschluss { groessen: an.clone(), an: true }, t!("Zu Anschlüssen gemacht", "Made into ports")),
                        {t!(format!("{k} Größen zu Anschlüssen machen"), format!("Make {k} quantities ports"))}
                    }
                    " "
                    button { r#type: "button",
                        onclick: move |_| fuehre(fenster, &k2, Befehl::Anschluss { groessen: ab.clone(), an: false }, t!("Keine Anschlüsse mehr", "No ports any more")),
                        {t!("keine Anschlüsse", "no ports")}
                    }
                }
            }
            p {
                button { r#type: "button",
                    title: t!("Die gewählten Elemente wandern in einen neuen Baustein; an ihrer Stelle steht ein Teil. Erst kommt eine Vorschau.", "The chosen elements move into a new component; a part takes their place. A preview comes first."),
                    onclick: move |_| { let _ = crate::ebene::aktion::zu_baustein(fenster); },
                    {t!("Zu Baustein machen …", "Make component …")}
                }
                if k > 0 {
                    " "
                    button { r#type: "button",
                        title: t!("Die gewählten Größen werden Spalten einer Variantentabelle; ihre Werte im Punkt werden die erste Zeile, und der Punkt wählt sie.", "The selected quantities become columns of a variant table; their values in the point become the first row, and the point picks it."),
                        onclick: move |_| crate::ebene::aktion::zu_parametersatz(fenster),
                        {t!(format!("{k} Größen zu Parametersatz machen"), format!("Make {k} quantities a parameter set"))}
                    }
                }
            }
            button { r#type: "button", class: "entfernen",
                onclick: move |_| { let _ = crate::ebene::aktion::loeschen(fenster); },
                {t!(format!("{n} entfernen"), format!("remove {n}"))}
            }
        }
    }
}

/// Ein Element gewählt: sein Formular, darunter (eingeklappt, wo das Formular es schon zeigt)
/// was im Text steht.
#[component]
fn Einzeln(karte: Karte, gewaehlt: Gewaehlt) -> Element {
    if let Gewaehlt::Kante(k) = &gewaehlt {
        return rsx! { Kantenkarte { karte, kante: k.clone() } };
    }
    let Some(k) = karte.knoten(&gewaehlt).cloned() else {
        if let Gewaehlt::Auswahl(a) = &gewaehlt {
            return rsx! {
                p { class: "rest", {t!(
                    format!("Variantentabelle {a}: Noch braucht keine Spalte von ihr ein Block, darum steht sie nicht im Bild. Bearbeiten im Reiter Varianten."),
                    format!("Variant table {a}: no block uses any of its columns yet, so it is not in the picture. Edit it in the Variants tab.")
                )} }
            };
        }
        let wahl = gewaehlt.als_wahl().unwrap_or_default();
        let name = wahl.split_once(':').map_or(wahl.as_str(), |(_, n)| n);
        return rsx! {
            p { class: "rest", {t!(format!("{name} steht nicht im Bild dieser Ebene."), format!("{name} is not in the picture of this level."))} }
        };
    };
    // Was das Formular schon zeigt, steht nur noch eingeklappt darunter.
    let doppelt = match &k.element {
        Ebenenelement::Groesse(_) | Ebenenelement::Auswahl(_) => true,
        Ebenenelement::Block(b) => matches!(b.inhalt, Blockinhalt::Formel),
        // Auf der obersten Ebene zeigt das Bündel das Teil schon.
        Ebenenelement::Teil { .. } => !karte.im_baustein(),
        Ebenenelement::Werkzeug(_) => false,
    };
    let formular = match &k.element {
        Ebenenelement::Groesse(g) => rsx! {
            super::groesse::BauSatz { karte: karte.clone(), name: g.name.to_string() }
            if let Some(v) = &g.glied_von {
                super::groesse::GliedEinesAnschlusses { von: (**v).clone(), g: g.clone() }
            } else {
                super::groesse::GroesseBearbeiten { karte: karte.clone(), g: g.clone() }
            }
        },
        Ebenenelement::Block(b) if b.ist_gruppe() => rsx! {
            super::gruppe::GruppeBearbeiten { karte: karte.clone(), blk: b.clone() }
        },
        Ebenenelement::Block(b) => rsx! {
            super::block::BlockBearbeiten { karte: karte.clone(), blk: b.clone(), zeilen: k.zeilen }
        },
        Ebenenelement::Auswahl(a) => rsx! {
            super::katalog::AuswahlBearbeiten { karte: karte.clone(), a: a.clone(), zeilen: k.zeilen }
        },
        Ebenenelement::Teil {
            name,
            baustein,
            anschluesse,
            symbol,
            ..
        } => rsx! {
            if !karte.im_baustein() {
                super::teilform::TeilFormular {
                    karte: karte.clone(),
                    teil: name.to_string(),
                    baustein: baustein.to_string(),
                    symbol: symbol.clone(),
                    anschluesse: anschluesse.iter().filter(|a| a.anschluss).map(|a| a.name.clone()).collect::<Vec<_>>(),
                }
            }
            super::teil::TeilBearbeiten {
                karte: karte.clone(),
                name: name.to_string(),
                baustein: baustein.to_string(),
                anschluesse: anschluesse.clone(),
            }
        },
        Ebenenelement::Werkzeug(w) => rsx! {
            div { class: "bearbeiten",
                label { class: "eigenschaft-feld", span { {t!("Name", "Name")} }
                    Namensfeld { karte: karte.clone(), art: "werkzeug", name: w.name.clone() }
                }
            }
        },
    };
    let info = Angaben(AngabenProps {
        karte: karte.clone(),
        knoten: k.clone(),
    });
    rsx! {
        {formular}
        if doppelt {
            details { class: "im-text",
                summary { {t!("Wie es im Text steht", "As written in the text")} }
                {info}
            }
        } else {
            {info}
        }
    }
}

/// Eine Zeile der Angaben.
fn zeile(name: &str, wert: impl std::fmt::Display) -> Element {
    rsx! { tr { th { "{name}" } td { "{wert}" } } }
}

/// Was über ein Element im Text steht (nur lesend).
#[component]
fn Angaben(karte: Karte, knoten: Ebenenknoten) -> Element {
    let zeilen = zeilen_text(knoten.zeilen);
    let titel_zeilen = t!("Zeilen", "Lines");
    match &knoten.element {
        Ebenenelement::Werkzeug(w) => rsx! {
            h3 { class: "eigenschaft-titel",
                span { class: "beschreibung", {w.beschreibung.clone().unwrap_or_default()} }
                " " span { class: "name", "{w.name}" }
            }
            table { class: "eigenschaften",
                {zeile(werkzeug_wort(w.art), w.name.clone())}
                {zeile(titel_zeilen, zeilen)}
            }
            p { class: "rest", {t!("Doppelklick auf den Knoten öffnet das Werkzeug.", "Double-click the node to open the tool.")} }
        },
        Ebenenelement::Groesse(g) => {
            let bereich = match bereich_text(g.bereich) {
                b if b.is_empty() => t!("ohne", "none").to_owned(),
                b => b,
            };
            rsx! {
                h3 { class: "eigenschaft-titel",
                    span { class: "beschreibung", "{g.beschreibung}" } " " span { class: "name", "{g.name}" }
                }
                table { class: "eigenschaften",
                    {zeile(t!("Größe", "Quantity"), g.name.to_string())}
                    {zeile(t!("Beschreibung", "Description"), g.beschreibung.clone())}
                    {zeile(t!("Einheit", "Unit"), g.einheit.clone())}
                    {zeile(t!("Bereich", "Range"), bereich)}
                    {zeile(t!("Wertemenge", "Value set"), menge_text(&g.menge, g.wertart))}
                    if let Some(v) = &g.glied_von {
                        {zeile(t!("Anschluss", "Port"), t!(
                            format!("Teil von Anschluss {} ({})", v.anschluss, v.art),
                            format!("part of port {} ({})", v.anschluss, v.art)
                        ))}
                    } else if g.anschluss {
                        {zeile(t!("Anschluss", "Port"), t!("ja, am Rand jedes Teils", "yes, at the edge of every part").to_owned())}
                    }
                    {zeile(titel_zeilen, zeilen)}
                }
            }
        }
        Ebenenelement::Block(b) => {
            let text = match &b.inhalt {
                Blockinhalt::Formel => b.formel.clone(),
                Blockinhalt::Faelle { faelle, .. } => faelle
                    .eintraege()
                    .iter()
                    .map(|f| format!("{}: {}", f.name, f.gleichung))
                    .collect::<Vec<_>>()
                    .join("\n"),
                Blockinhalt::Kennlinie(k) => t!(
                    format!("{} über {}", k.y, k.x),
                    format!("{} over {}", k.y, k.x)
                ),
                Blockinhalt::Katalogspalte { katalog, spalte } => t!(
                    format!("Spalte {spalte} aus der Variantentabelle {katalog}"),
                    format!("Column {spalte} from variant table {katalog}")
                ),
            };
            rsx! {
                h3 { class: "eigenschaft-titel", span { class: "name", "{b.name}" } }
                table { class: "eigenschaften",
                    {zeile("Block", b.name.to_string())}
                    {zeile(t!("Wissensform", "Form of knowledge"), form_wort(b.form).to_owned())}
                    {zeile(titel_zeilen, zeilen)}
                }
                pre { class: "block-inhalt", "{text}" }
            }
        }
        Ebenenelement::Auswahl(a) => {
            let werte = a
                .zeilen
                .eintraege()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            let art = t!("Variantentabelle", "Variant table");
            rsx! {
                h3 { class: "eigenschaft-titel", span { class: "name", "{a.name}" } }
                table { class: "eigenschaften",
                    {zeile(art, a.name.to_string())}
                    {zeile(t!("Zeilen der Wahl", "Rows of the pick"), werte)}
                    {zeile(titel_zeilen, zeilen)}
                }
            }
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
            let weitere: Vec<_> = gleichgesetzt
                .iter()
                .filter(|g| !anschluesse.iter().any(|a| a.name == g.innen))
                .cloned()
                .collect();
            let benutzt: Vec<String> = aussen_benutzt.iter().map(ToString::to_string).collect();
            let teil = name.to_string();
            rsx! {
                h3 { class: "eigenschaft-titel", span { class: "name", "{name}" } }
                table { class: "eigenschaften",
                    {zeile(t!("Teil", "Part"), name.to_string())}
                    {zeile(t!("Baustein", "Component"), baustein.to_string())}
                    {zeile(t!("Verwendungen", "Uses"), verwendungen.to_string())}
                    {zeile(titel_zeilen, zeilen)}
                }
                if !anschluesse.is_empty() {
                    h4 { {t!("Anschlüsse", "Ports")} }
                    table { class: "uebergaben plaetze",
                        for a in anschluesse.iter().cloned() {
                            Platzzeile { key: "{a.name}", karte: karte.clone(), teil: teil.clone(), a }
                        }
                    }
                }
                if !weitere.is_empty() {
                    h4 { {t!("Weitere Übergaben", "Further hand-overs")} }
                    table { class: "uebergaben",
                        for g in weitere {
                            tr { key: "{g.innen}", td { class: "name", "{g.innen}" } td { "= " span { class: "name", "{g.aussen}" } } }
                        }
                    }
                }
                if anschluesse.is_empty() && gleichgesetzt.is_empty() {
                    p { class: "rest", {t!("Der Baustein hat keine Anschlüsse, und nichts ist übergeben.", "The component has no ports, and nothing is handed over.")} }
                }
                if !benutzt.is_empty() {
                    h4 { {t!("Von außen benutzt", "Used from outside")} }
                    p { class: "name", {benutzt.join(", ")} }
                }
            }
        }
    }
}

/// Ein Platz am Rand eines Teils: offen oder mit der Größe außen, lösbar.
#[component]
fn Platzzeile(karte: Karte, teil: String, a: protokoll::Teilanschluss) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let art = if a.anschluss {
        t!("Anschluss", "Port")
    } else {
        t!(
            "Von außen benutzte Größe (kein Anschluss)",
            "Quantity used from outside (not a port)"
        )
    };
    let innen = a.name.clone();
    rsx! {
        tr { class: if a.anschluss { "" } else { "gestrichelt" }, title: art,
            td { class: "name", "{a.name}" }
            td { "{a.beschreibung}" }
            td {
                match &a.aussen {
                    // Die Spalte einer Tabelle im Teil: man wählt dessen Zeile, nicht den Wert.
                    None if a.spalte_von.is_some() => rsx! {
                        span { class: "rest",
                            title: t!("Der Wert folgt der gewählten Zeile der Tabelle; man bindet die Tabelle, nicht die Spalte.", "The value follows the picked row of the table; you bind the table, not the column."),
                            {t!(format!("Spalte von ▦ {}", a.spalte_von.clone().unwrap_or_default()), format!("column of ▦ {}", a.spalte_von.clone().unwrap_or_default()))}
                        }
                    },
                    None => rsx! { span { class: "rest", {t!("offen", "open")} } },
                    Some(g) => rsx! {
                        "= " span { class: "name", "{g}" } " "
                        button { r#type: "button", class: "trennen", title: t!("Übergabe lösen", "Release the hand-over"),
                            onclick: move |_| fuehre(fenster, &karte, Befehl::Trennen { teil: teil.clone(), innen: innen.clone() }, t!("Getrennt", "Separated")),
                            "×"
                        }
                    },
                }
            }
        }
    }
}

/// Name eines Elements, änderbar: Eingabe oder Verlassen des Felds benennt um, überall.
#[component]
pub fn Namensfeld(
    karte: Karte,
    art: &'static str,
    name: String,
    /// Beim Einhängen den Fokus nehmen und den Namen markieren (ein neuer Block).
    #[props(default)]
    fokus: bool,
    /// Beim ersten Tippen oder Übernehmen.
    ongetippt: Option<EventHandler<()>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let wert = use_signal(|| name.clone());
    let los = move || {
        if let Some(h) = ongetippt {
            h.call(());
        }
        let neu = wert.peek().trim().to_owned();
        if neu.is_empty() || neu == name {
            return;
        }
        fuehre(
            fenster,
            &karte,
            Befehl::Umbenennen {
                element: format!("{art}:{name}"),
                neu,
            },
            t!(
                "Umbenannt, auch überall, wo der Name vorkommt",
                "Renamed, also everywhere the name occurs"
            ),
        );
    };
    let los2 = los.clone();
    let los3 = los;
    let id = if fokus { NAMENSFELD_NEU } else { "" };
    rsx! {
        Eingabefeld { wert, class: "name-feld mono", id,
            oneingabe: move |_| {
                if let Some(h) = ongetippt {
                    h.call(());
                }
            },
            onmounted: move |_| {
                if fokus {
                    // Fokus und Markierung: Tippen ersetzt den vorgegebenen Namen.
                    let _ = document::eval(&format!(
                        "const e = document.getElementById('{NAMENSFELD_NEU}'); if (e) {{ e.focus(); e.select(); }}"
                    ));
                }
            },
            onchange: move |()| los2(),
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Enter {
                    e.prevent_default();
                    los3();
                }
            },
        }
    }
}

/// Id des Namensfelds, das beim Einhängen den Fokus nimmt (es gibt höchstens eins).
const NAMENSFELD_NEU: &str = "namensfeld-neu";

/// Ein Textfeld der Karte, das bei Änderung (Verlassen oder Eingabe) `los` ruft.
#[component]
pub fn Feld(
    titel: String,
    wert: Signal<String>,
    #[props(default)] platzhalter: String,
    los: EventHandler<()>,
    #[props(default)] mono: bool,
) -> Element {
    rsx! {
        label { class: "eigenschaft-feld",
            span { "{titel}" }
            Eingabefeld { wert, class: if mono { "mono" } else { "" }, platzhalter,
                onchange: move |()| los.call(()),
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Enter {
                        e.prevent_default();
                        los.call(());
                    }
                },
            }
        }
    }
}

/// Eine Linie gewählt: was sie verbindet, was sie bedeutet, und lösen (oder wo man sie
/// ändert, wenn sie aus einer Formel folgt).
#[component]
fn Kantenkarte(karte: Karte, kante: crate::auswahl::Kante) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let titel = crate::ebene::kante::titel(&kante);
    let bedeutung = crate::ebene::kante::bedeutung(&kante);
    let fehlt = karte
        .0
        .0
        .gewaehlte_kanten(&crate::auswahl::Auswahl::nur(Gewaehlt::Kante(
            kante.clone(),
        )))
        .is_empty();

    if fehlt {
        return rsx! {
            p { class: "rest", {t!("Diese Verbindung gibt es nicht mehr.", "This connection no longer exists.")} }
        };
    }
    let enden = [kante.a.as_ref().clone(), kante.b.as_ref().clone()];
    rsx! {
        div { class: "bearbeiten",
            p { strong { {t!("Verbindung", "Connection")} } " " code { "{titel}" } }
            p { class: "rest", "{bedeutung}" }
            match crate::ebene::kante::loesen(&kante) {
                Ok(_) => rsx! {
                    button { r#type: "button", class: "entfernen",
                        title: t!("Nimmt die Verbindung aus dem Text (Entf)", "Removes the connection from the text (Del)"),
                        onclick: move |_| { let _ = crate::ebene::aktion::loeschen(fenster); },
                        {t!("Verbindung lösen", "Remove connection")}
                    }
                },
                Err(grund) => rsx! { p { class: "rest", "{grund}" } },
            }
            p { class: "rest kantenenden",
                {t!("Enden: ", "Ends: ")}
                for (i, g) in enden.into_iter().enumerate() {
                    if i > 0 { ", " }
                    button { r#type: "button", class: "link",
                        onclick: {
                            let g = g.clone();
                            move |_| {
                                let mut a = fenster.auswahl;
                                a.set(crate::auswahl::Auswahl::nur(g.clone()));
                            }
                        },
                        {g.als_wahl().and_then(|w| w.split_once(':').map(|(_, n)| n.to_owned())).unwrap_or_default()}
                    }
                }
            }
        }
    }
}
