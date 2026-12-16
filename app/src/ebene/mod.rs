//! Das Bild einer Ebene: Größen, Blöcke, Auswahlen, Teile und Werkzeuge mit ihren
//! Verbindungen, wie `dienst` sie legt (`OMEdit` als Vorbild). Gehört dem Bauen-Strang; die
//! Vorwahl Fragen zeigt dasselbe Bild und liest [`Ebenenstand`] nur.
//!
//! Aufbau: Die Lage der ganzen Ebene kommt einmal aus `dienst` ([`dienst::Bestand::ebene_ganz`])
//! und wird auf dem Arbeitsfaden zu einer [`Bildlage`] vorbereitet (Linienzüge, Nachbarn,
//! Namen für die Auswahl). Verschieben und Zoomen fragen `dienst` nie; gezeichnet wird nur,
//! was im Blickfeld liegt. Zeigerereignisse nimmt EINE Fläche ab, die Formen darunter sind
//! für den Zeiger durchsichtig; was getroffen ist, rechnet [`treffer`] in Rust.
//!
//! Reine Rechnung steht in eigenen Modulen mit Tests ([`geometrie`], [`treffer`], [`ort`]);
//! die Bauteile hier verdrahten nur.

pub mod aktion;
pub mod bearbeiten;
pub mod geometrie;
pub mod gruppenaktion;
pub mod kaertchen;
pub mod kamera;
pub mod kante;
pub mod leiste;
pub mod ort;
pub mod treffer;
pub mod werkstatt;
pub mod zeichnung;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{
    Bauzustand, DateiPfad, EbenenAnfrage, EbenenFehler, Ebenenbild, Ebenenelement, Ebeneninhalt,
    Ebenenkopf, Ebenenlage, Ebenenwahl, Kasten, Modellgueltigkeit, Ordnerstand, PunktName,
    Rechenstand, Zeilen,
};

use crate::arbeit::{Abfrage, use_abfrage};
use crate::auswahl::{Auswahl, Gewaehlt};
use crate::fenster::Fensterzustand;
use crate::projekt::OrdnerZeiger;
use crate::zeiger::{Kamera, Lagepunkt, Schirmpunkt, Ziehen, radfaktor, radschritte, schirmpunkt};

pub use ort::{Ebenenort, Ebenenstand, Glied};
pub use zeichnung::{
    Ampel, Fragemarken, Geteilt, Innengroesse, Innenrolle, Knotenwert, Knotenwerte, Knotenzustand,
    Teilfrage,
};

use bearbeiten::{Ergebnis, Geste, Quelle};
use geometrie::{Direkt, Linie, Stummelstrich, schneidet, umfang};
use treffer::Treffer;
use zeichnung::Knotenbild;

/// Kleinster Zoom beim Einpassen: Darunter wird die Schrift unlesbar. Passt die Ebene so
/// nicht ins Feld, beginnt die Sicht links oben, und die Übersichtskarte zeigt, wo sie liegt.
const LESBAR: f64 = 0.75;
/// Unter diesem Zoom entfällt die Beschriftung; die Kästen bleiben als Übersicht.
const OHNE_SCHRIFT: f64 = 0.45;
/// Rand beim Einpassen, in Pixeln.
const RAND: f64 = 16.0;
/// Was um das Blickfeld herum noch gezeichnet wird (Pixel), damit beim Verschieben nichts
/// am Rand aufblitzt.
const VORLAUF: f64 = 80.0;
/// Breite der Übersichtskarte in Pixeln.
const KARTE_BREITE: f64 = 150.0;

/// Die Lage einer Ebene, vorbereitet zum Zeichnen (auf dem Arbeitsfaden gerechnet).
#[derive(Debug)]
pub struct Bildlage {
    /// Die offene Datei, zu der das Bild gehört (die Ebene selbst kann in einer anderen
    /// stehen, etwa ein Baustein aus einer Bibliothek).
    pub offen: DateiPfad,
    /// Welche Ebene gezeichnet ist.
    pub ort: Ebenenort,
    /// Auf welchem Stand gezeichnet ist.
    pub rechenstand: Rechenstand,
    /// Was über der Ebene steht.
    pub kopf: Ebenenkopf,
    /// Hinweise vom Bauen.
    pub bau: Bauzustand,
    /// Die Lage aus `dienst`.
    pub lage: Ebenenlage,
    /// Linienzüge der Verbindungen.
    pub linien: Vec<Linie>,
    /// Direkte Linien bei ausgeblendeten Blöcken.
    pub direkte: Vec<Direkt>,
    /// Stummel zu Elementen außerhalb.
    pub stummel: Vec<Stummelstrich>,
    /// Nachbarn je Knoten.
    pub nachbarn: Vec<Vec<usize>>,
    /// Je Knoten, ob er eine innere Größe ist (ausblendbar).
    pub innen: Vec<bool>,
    /// Je Knoten, wie er in der Auswahl heißt.
    pub namen: Vec<Gewaehlt>,
    /// Die Zeilen der Blöcke mit mehreren Zeilen: wie die Zeile in der Auswahl heißt (ihr
    /// Block im Modell), Nummer ihres Knotens und ihre Nummer darin.
    pub zeilen_namen: Vec<(Gewaehlt, usize, usize)>,
    /// Kasten um alle Knoten.
    pub umfang: Kasten,
    /// Kurzstatus der Teile am Punkt (Bauen, oberste Ebene): Kennwerte im Symbol, Nachweise.
    pub am_punkt: Option<zeichnung::Kurzstatus>,
}

/// Der Bereich aus `zeilen`, der `zeile` enthält; bei mehreren der kürzeste.
#[must_use]
pub fn engste(zeilen: &[Zeilen], zeile: usize) -> Option<usize> {
    zeilen
        .iter()
        .enumerate()
        .filter(|(_, z)| z.erste <= zeile && zeile <= z.letzte)
        .min_by_key(|(_, z)| z.letzte - z.erste)
        .map(|(i, _)| i)
}

/// Wie ein Element in der gemeinsamen Auswahl heißt (Namen relativ zur offenen Ebene).
#[must_use]
pub fn gewaehlt_von(element: &Ebenenelement) -> Gewaehlt {
    match element {
        Ebenenelement::Groesse(g) => Gewaehlt::Groesse(g.name.clone()),
        Ebenenelement::Block(b) => Gewaehlt::Block(b.name.clone()),
        Ebenenelement::Auswahl(a) => Gewaehlt::Auswahl(a.name.clone()),
        Ebenenelement::Teil { name, .. } => Gewaehlt::Teil(name.clone()),
        Ebenenelement::Werkzeug(w) => Gewaehlt::Werkzeug(w.name.clone()),
    }
}

impl Bildlage {
    /// Bereitet die Lage vor.
    #[must_use]
    pub fn neu(
        offen: DateiPfad,
        ort: Ebenenort,
        rechenstand: Rechenstand,
        kopf: Ebenenkopf,
        bau: Bauzustand,
        lage: Ebenenlage,
    ) -> Self {
        let innen = geometrie::innen(&lage);
        let umfang = umfang(lage.knoten.iter().map(|k| k.kasten)).unwrap_or(Kasten {
            x: 0.0,
            y: 0.0,
            breite: lage.breite.max(1.0),
            hoehe: lage.hoehe.max(1.0),
        });
        Self {
            linien: geometrie::linien(&lage),
            direkte: geometrie::direkte(&lage),
            stummel: geometrie::stummel(&lage),
            nachbarn: geometrie::nachbarn(&lage),
            namen: lage
                .knoten
                .iter()
                .map(|k| gewaehlt_von(&k.element))
                .collect(),
            zeilen_namen: lage
                .knoten
                .iter()
                .enumerate()
                .flat_map(|(i, k)| -> Vec<(Gewaehlt, usize, usize)> {
                    match &k.element {
                        Ebenenelement::Block(b) if b.ist_gruppe() => b
                            .zeilen
                            .iter()
                            .enumerate()
                            .map(|(z, r)| {
                                (
                                    Gewaehlt::Block(protokoll::Blockkennung::Modell(
                                        r.block.clone(),
                                    )),
                                    i,
                                    z,
                                )
                            })
                            .collect(),
                        // Die Zeile einer Spalte in einer Variantentabelle: ihre Größe.
                        Ebenenelement::Auswahl(a) => a
                            .katalog
                            .iter()
                            .flat_map(|t| t.spalten.iter().enumerate())
                            .map(|(c, g)| (Gewaehlt::Groesse(g.clone()), i, c))
                            .collect(),
                        _ => Vec::new(),
                    }
                })
                .collect(),
            innen,
            umfang,
            offen,
            ort,
            rechenstand,
            kopf,
            am_punkt: None,
            bau,
            lage,
        }
    }

    /// Ob der Text dieser Ebene in der offenen Datei steht (nur dann passen ihre Zeilen
    /// zur Codeansicht).
    #[must_use]
    pub fn im_offenen_text(&self) -> bool {
        self.kopf.datei == self.offen
    }

    /// Die erste Zeile des Elements `g` im Text, wenn es auf dieser Ebene liegt.
    #[must_use]
    pub fn zeile_von(&self, g: &Gewaehlt) -> Option<usize> {
        // Die Zeile eines Blocks mit mehreren Zeilen steht in ihrer eigenen Zeile der Datei.
        if let Some((i, Some(z))) = self.knoten_von(g)
            && let Some(Ebenenelement::Block(b)) = self.lage.knoten.get(i).map(|k| &k.element)
            && let Some(r) = b.zeilen.get(z).filter(|r| r.zeile > 0)
        {
            return Some(r.zeile);
        }
        let i = self.namen.iter().position(|n| n == g)?;
        self.lage.knoten.get(i).map(|k| k.zeilen.erste)
    }

    /// Das Element, in dessen Zeilen `zeile` liegt (das engste, wenn mehrere).
    #[must_use]
    pub fn an_zeile(&self, zeile: usize) -> Option<Gewaehlt> {
        // Steht die Schreibmarke in einer Zeile eines Blocks mit mehreren Zeilen: die Zeile.
        for (name, i, z) in &self.zeilen_namen {
            if let Some(Ebenenelement::Block(b)) = self.lage.knoten.get(*i).map(|k| &k.element)
                && b.zeilen.get(*z).is_some_and(|r| r.zeile == zeile)
            {
                return Some(name.clone());
            }
        }
        let zeilen: Vec<Zeilen> = self.lage.knoten.iter().map(|k| k.zeilen).collect();
        engste(&zeilen, zeile).and_then(|i| self.namen.get(i).cloned())
    }

    /// Ob Knoten `i` gezeichnet wird (nicht ausgeblendet).
    #[must_use]
    pub fn sichtbar(&self, i: usize, bloecke_aus: bool, innen_aus: bool) -> bool {
        let block = matches!(
            self.lage.knoten.get(i).map(|k| &k.element),
            Some(Ebenenelement::Block(_))
        );
        !(bloecke_aus && block || innen_aus && self.innen.get(i).copied().unwrap_or(false))
    }

    /// Die Kante der Verbindung `nr`.
    #[must_use]
    pub fn kante(&self, nr: usize) -> Option<crate::auswahl::Kante> {
        kante::kante(&self.lage, &self.namen, nr)
    }

    /// Die Nummern der Verbindungen, deren Linien in `auswahl` liegen.
    #[must_use]
    pub fn gewaehlte_kanten(&self, auswahl: &Auswahl) -> BTreeSet<usize> {
        let kanten: Vec<&crate::auswahl::Kante> = auswahl
            .elemente()
            .iter()
            .filter_map(|g| match g {
                Gewaehlt::Kante(k) => Some(k),
                _ => None,
            })
            .collect();
        if kanten.is_empty() {
            return BTreeSet::new();
        }
        (0..self.lage.verbindungen.len())
            .filter(|nr| self.kante(*nr).is_some_and(|k| kanten.contains(&&k)))
            .collect()
    }

    /// Die gewählten Zeilen der Blöcke mit mehreren Zeilen: je Knoten die Nummern.
    #[must_use]
    pub fn gewaehlte_zeilen(&self, auswahl: &Auswahl) -> BTreeMap<usize, BTreeSet<usize>> {
        let mut je_knoten: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        if auswahl.ist_leer() {
            return je_knoten;
        }
        for (name, knoten, zeile) in &self.zeilen_namen {
            if auswahl.enthaelt(name) {
                je_knoten.entry(*knoten).or_default().insert(*zeile);
            }
        }
        je_knoten
    }

    /// Der Knoten, in dem `g` liegt: das Element selbst oder die Zeile eines Blocks mit
    /// mehreren Zeilen; dazu die Nummer der Zeile.
    #[must_use]
    pub fn knoten_von(&self, g: &Gewaehlt) -> Option<(usize, Option<usize>)> {
        self.namen
            .iter()
            .position(|n| n == g)
            .map(|i| (i, None))
            .or_else(|| {
                self.zeilen_namen
                    .iter()
                    .find(|(n, _, _)| n == g)
                    .map(|(_, i, z)| (*i, Some(*z)))
            })
    }

    /// Die Zeilen der Blöcke mit mehreren Zeilen, die eine Verbindung zu einem der Knoten
    /// `ziele` nennt: je Knoten mit Zeilen die Nummern.
    #[must_use]
    pub fn zeilen_zu(&self, ziele: &BTreeSet<usize>) -> BTreeMap<usize, BTreeSet<usize>> {
        let mut je_knoten: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for v in &self.lage.verbindungen {
            if v.zeilen.is_empty() || !ziele.contains(&v.b.stelle()) {
                continue;
            }
            je_knoten
                .entry(v.a.stelle())
                .or_default()
                .extend(v.zeilen.iter().copied());
        }
        je_knoten
    }

    /// Die Nummern der Knoten, die in `auswahl` liegen.
    #[must_use]
    pub fn gewaehlte(&self, auswahl: &Auswahl) -> BTreeSet<usize> {
        if auswahl.ist_leer() {
            return BTreeSet::new();
        }
        self.namen
            .iter()
            .enumerate()
            .filter(|(_, n)| auswahl.enthaelt(n))
            .map(|(i, _)| i)
            .collect()
    }
}

/// Was `dienst` zur offenen Ebene sagt.
#[derive(Debug, Clone, PartialEq)]
pub enum Bildantwort {
    /// Die Lage.
    Lage(Geteilt<Bildlage>),
    /// Die Ebene hat zu viele Elemente für eine Lage.
    ZuGross {
        /// Elemente.
        elemente: usize,
        /// Grenze.
        grenze: usize,
    },
    /// Die Ebene gibt es nicht (mehr).
    Fehler(EbenenFehler),
}

/// Bereitet ein Bild der Ebene `ort` aus `dienst` vor.
#[must_use]
pub fn bildantwort(
    offen: DateiPfad,
    ort: Ebenenort,
    bild: Result<Ebenenbild, EbenenFehler>,
) -> Bildantwort {
    let bild = match bild {
        Ok(b) => b,
        Err(f) => return Bildantwort::Fehler(f),
    };
    let am_punkt = bild.am_punkt.as_ref().map(zeichnung::Kurzstatus::aus);
    match bild.inhalt {
        Ebeneninhalt::Lage(lage) => Bildantwort::Lage(Geteilt(Arc::new(Bildlage {
            am_punkt,
            ..Bildlage::neu(offen, ort, bild.rechenstand, bild.kopf, bild.bau, lage)
        }))),
        Ebeneninhalt::ZuGross {
            elemente, grenze, ..
        }
        | Ebeneninhalt::EbeneZuGross { elemente, grenze } => {
            Bildantwort::ZuGross { elemente, grenze }
        }
    }
}

/// Schlüssel der Abfrage: Ordner, Datei, Stand, Ebene, Punkt des Kurzstatus der Teile.
pub type Schluessel = (
    OrdnerZeiger,
    DateiPfad,
    Ordnerstand,
    Ebenenort,
    Option<PunktName>,
    Vec<String>,
);

/// Der Punkt, an dem das Bild den Kurzstatus der Teile zeigt: nur beim Bauen auf der
/// obersten Ebene (in einer Frage zeigt die Frage die Werte). Ein leerer Name ist der erste
/// Punkt der Datei.
#[must_use]
pub fn kurzstatus_punkt(
    bearbeiten: bool,
    ort: &Ebenenort,
    gewaehlt: Option<&PunktName>,
) -> Option<PunktName> {
    (bearbeiten && *ort == Ebenenort::Oberste)
        .then(|| gewaehlt.cloned().unwrap_or_else(|| PunktName::neu("")))
}

/// Holt das Bild der Ebene (Arbeitsfaden; öffentlich für die Vertragstests).
#[must_use]
pub fn hole((ordner, datei, _, ort, punkt, eingeklappt): Schluessel) -> Bildantwort {
    let bild = ordner.0.bestand().ebene_ganz(&EbenenAnfrage {
        datei: datei.clone(),
        ebene: ort.wahl(),
        fenster: None,
        frage: None,
        um: None,
        punkt,
        eingeklappt,
    });
    bildantwort(datei, ort, bild)
}

/// Was ein Klick auf einen Knoten mit mehreren Zeilen meint.
enum Gruppenklick {
    /// Das Dreieck am Kopf der Gruppe mit diesem Namen.
    Klappen(String),
    /// Die Zeile mit diesem Namen in der Auswahl.
    Zeile(Gewaehlt),
}

/// Was ein Klick bei `lp` auf den Knoten `n` meint, wenn er ein Block mit mehreren Zeilen ist;
/// auf den Kopf klickt man wie auf jeden Knoten (`None`).
fn gruppenklick(
    b: &Bildlage,
    n: usize,
    lp: Lagepunkt,
    eingeklappt: &BTreeSet<String>,
) -> Option<Gruppenklick> {
    let k = b.lage.knoten.get(n)?;
    // Eine Zeile in einer Variantentabelle wählt die Größe ihrer Spalte.
    if let Ebenenelement::Auswahl(a) = &k.element
        && let Some(t) = &a.katalog
    {
        let zeile = treffer::tabellenzeile(&k.kasten, lp, t.spalten.len())?;
        return t
            .spalten
            .get(zeile)
            .map(|g| Gruppenklick::Zeile(Gewaehlt::Groesse(g.clone())));
    }
    let Ebenenelement::Block(bl) = &k.element else {
        return None;
    };
    if !bl.ist_gruppe() {
        return None;
    }
    let zu = eingeklappt.contains(bl.name.name().als_str());
    match treffer::gruppenteil(&k.kasten, lp, zu, bl.zeilen.len()) {
        treffer::Gruppenteil::Dreieck => Some(Gruppenklick::Klappen(bl.name.name().to_string())),
        treffer::Gruppenteil::Kopf => None,
        treffer::Gruppenteil::Zeile(z) => bl.zeilen.get(z).map(|r| {
            Gruppenklick::Zeile(Gewaehlt::Block(protokoll::Blockkennung::Modell(
                r.block.clone(),
            )))
        }),
    }
}

/// Wechselt die offene Ebene; die Kamera der alten wird gemerkt, die Auswahl geleert (sie
/// nennt Elemente der offenen Ebene).
pub fn gehe_zu(fenster: Fensterzustand, ort: Ebenenort) {
    let Fensterzustand {
        mut ebene,
        mut kamera,
        mut auswahl,
        ..
    } = fenster;
    let jetzt = *kamera.peek();
    let gemerkt = ebene.with_mut(|e| e.wechsle(ort, jetzt));
    if let Some(k) = gemerkt {
        kamera.set(k);
    }
    auswahl.set(Auswahl::default());
}

/// Kamera beim ersten Zeigen einer Ebene mit den Kästen `kaesten`: alles, wenn es lesbar
/// passt. Sonst lesbar ([`LESBAR`]), links am Rand beginnend und senkrecht mittig auf die
/// Knoten, die dann waagrecht im Feld liegen (die Spalten eines Schichtenbilds stehen
/// mittig übereinander; oben links wäre oft leer).
#[must_use]
pub fn eingepasst(kaesten: &[Kasten], breite: f64, hoehe: f64) -> Kamera {
    let Some(alle) = umfang(kaesten.iter().copied()) else {
        return Kamera::default();
    };
    let k = Kamera::eingepasst(&alle, breite, hoehe, RAND);
    if k.zoom() >= LESBAR {
        return k;
    }
    let zoom = LESBAR;
    let links = alle.x;
    let rechts = links + (breite - 2.0 * RAND) / zoom;
    let senkrecht = umfang(
        kaesten
            .iter()
            .filter(|b| b.x <= rechts && b.x + b.breite >= links)
            .copied(),
    )
    .unwrap_or(alle);
    let platz = hoehe - 2.0 * RAND;
    let mitte_y = if senkrecht.hoehe * zoom <= platz {
        senkrecht.y + senkrecht.hoehe / 2.0
    } else {
        senkrecht.y + platz / zoom / 2.0
    };
    // Kamera mit Zoom `zoom`, die (links, mitte_y) auf (RAND, hoehe/2) legt.
    let basis = Kamera::default().gezoomt(Schirmpunkt { x: 0.0, y: 0.0 }, zoom);
    let ziel = basis.zum_schirm(Lagepunkt {
        x: links,
        y: mitte_y,
    });
    basis.geschwenkt(RAND - ziel.x, hoehe / 2.0 - ziel.y)
}

/// Der Ausschnitt der Lage, den die Kamera auf einem Feld von `breite` × `hoehe` zeigt,
/// mit [`VORLAUF`].
#[must_use]
pub fn blickfeld(kamera: Kamera, breite: f64, hoehe: f64) -> Kasten {
    let a = kamera.zur_lage(Schirmpunkt {
        x: -VORLAUF,
        y: -VORLAUF,
    });
    let b = kamera.zur_lage(Schirmpunkt {
        x: breite + VORLAUF,
        y: hoehe + VORLAUF,
    });
    Kasten {
        x: a.x,
        y: a.y,
        breite: b.x - a.x,
        hoehe: b.y - a.y,
    }
}

/// Das Bild der offenen Ebene der offenen Datei, mit Kopf (Pfad der Ebenen) und Schaltern.
/// `bearbeiten`: Griffe, Ziehen, Verbinden und die Leiste zum Anlegen (Bauen). `werte`:
/// was eine Frage an den Knoten zeigt (Fragen).
#[component]
pub fn Ebenenansicht(
    #[props(default)] bearbeiten: bool,
    #[props(default)] werte: Option<ReadSignal<Knotenwerte>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let antwort = use_abfrage(
        move || {
            let projekt = fenster.projekt.read();
            let offen = projekt.offen()?;
            let ebene = fenster.ebene.read();
            Some((
                OrdnerZeiger(Arc::clone(&offen.projekt.ordner)),
                offen.datei.clone()?,
                (fenster.stand)(),
                ebene.ort.clone(),
                kurzstatus_punkt(bearbeiten, &ebene.ort, ebene.punkt.as_ref()),
                ebene.eingeklappt.iter().cloned().collect(),
            ))
        },
        |k: Option<Schluessel>| k.map(hole),
    );
    let antwort = antwort.read();
    match &*antwort {
        Abfrage::Laeuft => rsx! { p { class: "leer", {t!("Zeichne …", "Drawing …")} } },
        Abfrage::Ausgefallen => rsx! {
            p { class: "meldung fehler", {t!("Das Bild ließ sich nicht rechnen.", "The picture could not be computed.")} }
        },
        Abfrage::Da(None) => rsx! {
            p { class: "leer", {t!("Links eine Datei wählen.", "Choose a file on the left.")} }
        },
        Abfrage::Da(Some(Bildantwort::Fehler(f))) => {
            let text = f.to_string();
            rsx! {
                div { class: "ebene",
                    p { class: "meldung fehler", "{text}" }
                    button { r#type: "button", onclick: move |_| gehe_zu(fenster, Ebenenort::Oberste),
                        {t!("Zur obersten Ebene", "To the top level")}
                    }
                }
            }
        }
        Abfrage::Da(Some(Bildantwort::ZuGross { elemente, grenze })) => rsx! {
            div { class: "ebene",
                Ebenenpfad { kopf: None }
                p { class: "meldung hinweis",
                    {t!(format!("Diese Ebene hat {elemente} Elemente, mehr als {grenze}: ohne Bild. Teile in Bausteine fassen hilft."), format!("This level has {elemente} elements, more than {grenze}: no picture. Grouping into components helps."))}
                }
            }
        },
        Abfrage::Da(Some(Bildantwort::Lage(lage))) => rsx! {
            div { class: "ebene",
                Ebenenpfad { kopf: Some(lage.clone()) }
                if bearbeiten {
                    leiste::Bauleiste {}
                }
                if bearbeiten && lage.0.lage.knoten.is_empty() {
                    LeereEbene {}
                }
                Lagebild { lage: lage.clone(), bearbeiten, werte }
                if bearbeiten {
                    werkstatt::SymbolWerkstatt { lage: lage.clone() }
                    p { class: "ebene-hilfe leise",
                        {t!("N: neue Größe · T: neues Teil · Strg+G: Auswahl zu Baustein · Punkt am Rand ziehen: verbinden · Platz am Teil ziehen: übergeben · Ziehen: Rahmen wählen · mittlere oder rechte Taste ziehen: Ansicht verschieben · Umschalt: dazu wählen · Klick auf eine Linie wählt sie, Entf löst sie · Rechtsklick: Menü · Strg+Z · Strg+K: suchen · Doppelklick ins Leere: alles zeigen",
                            "N: new quantity · T: new part · Ctrl+G: selection to component · drag the dot at the edge: connect · drag a place on a part: hand over · drag: box select · drag with middle or right button: move the view · Shift: add to selection · click a line to select it, Del removes it · right-click: menu · Ctrl+Z · Ctrl+K: search · double-click on empty space: show all")}
                    }
                }
            }
        },
    }
}

/// Hinweis über einer leeren Ebene: womit man anfängt.
#[component]
fn LeereEbene() -> Element {
    let fenster = use_context::<Fensterzustand>();
    rsx! {
        div { class: "meldung hinweis ebene-leer",
            p {
                {t!("Die Ebene ist noch leer. Lege die erste Größe an (oder beginne im Code); danach legt die Taste N weitere an, und eine Linie vom Punkt am Rand einer Größe zu einer anderen zieht einen Block.",
                    "The level is still empty. Create the first quantity (or start in code); then the N key creates more, and a line from the dot at the edge of a quantity to another one draws a block.")}
            }
            div { class: "zeile",
                button {
                    r#type: "button",
                    class: "haupt",
                    onclick: move |_| {
                        let _ = aktion::oeffne(fenster, aktion::Dialog::NeueGroesse(aktion::Vorbelegt::default()));
                    },
                    {t!("Erste Größe anlegen", "Create the first quantity")}
                }
                button {
                    r#type: "button",
                    onclick: move |_| {
                        let mut a = fenster.code.ansicht;
                        a.set(crate::code::Mittelansicht::Code);
                    },
                    {t!("Im Code beginnen", "Start in code")}
                }
            }
        }
    }
}

/// Über dem Bild: Modell › Teil › Teil, jedes Glied öffnet seine Ebene, und was die Ebene
/// ist.
#[component]
fn Ebenenpfad(kopf: Option<Geteilt<Bildlage>>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let ort = fenster.ebene.read().ort.clone();
    let modell = fenster
        .projekt
        .read()
        .offen()
        .and_then(|o| o.datei.as_ref().map(|d| d.modell().to_string()))
        .unwrap_or_default();
    let glieder: Vec<String> = ort.glieder().iter().map(|g| g.teil.to_string()).collect();
    let anzahl = glieder.len();
    let titel = kopf.as_ref().map(|b| match &b.0.kopf.ebene {
        Ebenenwahl::Oberste => t!(
            format!("Oberste Ebene von {modell}"),
            format!("Top level of {modell}")
        ),
        Ebenenwahl::Baustein(name) => {
            let worte = match b.0.kopf.verwendungen.len() {
                1 => t!("1 Verwendung", "1 use").to_owned(),
                n => t!(format!("{n} Verwendungen"), format!("{n} uses")),
            };
            t!(
                format!("Baustein {name}, {worte}"),
                format!("Component {name}, {worte}")
            )
        }
    });
    let fehler = kopf.as_ref().and_then(|b| match &b.0.rechenstand.modell {
        Modellgueltigkeit::Fehlerfrei => None,
        Modellgueltigkeit::LetzterGuterStand { erste, .. } => Some(t!(
            format!(
                "Die Datei hat Fehler; gezeichnet ist der letzte Stand ohne Fehler. {}, Zeile {}: {}",
                erste.datei, erste.stelle.zeile, erste.satz
            ),
            format!(
                "The file has errors; drawn is the last state without errors. {}, line {}: {}",
                erste.datei, erste.stelle.zeile, erste.satz
            )
        )),
    });
    let darueber = ort.darueber();
    let baustein_allein = matches!(ort, Ebenenort::Baustein(_));
    rsx! {
        div { class: "ebene-kopf",
            div { class: "ebene-pfad",
                button {
                    r#type: "button",
                    class: "pfad-glied",
                    title: t!("Ebene darüber (Rücktaste)", "Level above (Backspace)"),
                    disabled: darueber.is_none(),
                    onclick: move |_| if let Some(o) = darueber.clone() { gehe_zu(fenster, o) },
                    "↑"
                }
                button { r#type: "button", class: if anzahl == 0 && !baustein_allein { "pfad-glied aktuell" } else { "pfad-glied" },
                    onclick: move |_| gehe_zu(fenster, Ebenenort::Oberste),
                    "{modell}"
                }
                for (i, g) in glieder.into_iter().enumerate() {
                    span { class: "pfad-trenner", "›" }
                    if i + 1 == anzahl {
                        span { class: "pfad-glied aktuell", "{g}" }
                    } else {
                        button { r#type: "button", class: "pfad-glied",
                            onclick: {
                                let ziel = ort.bis(i + 1);
                                move |_| gehe_zu(fenster, ziel.clone())
                            },
                            "{g}"
                        }
                    }
                }
                if let Some(t) = titel {
                    span { class: "ebene-titel", "{t}" }
                }
            }
            if let Some(f) = fehler {
                p { class: "meldung fehler", "{f}" }
            }
        }
    }
}

/// Ein laufender Druck im Bild.
#[derive(Debug, Clone, PartialEq)]
struct Druck {
    /// Weg des Zeigers.
    ziehen: Ziehen,
    /// Was beim Drücken getroffen war.
    treffer: Treffer,
    /// Kamera beim Drücken (zum Verschieben).
    kamera: Kamera,
    /// Was Ziehen mit der linken Taste tut: Linie oder Rahmen.
    geste: Option<Geste>,
    /// Mittlere oder rechte Taste: Ziehen schwenkt die Ansicht.
    schwenkt: bool,
}

/// Das Bild einer vorbereiteten Lage: Kamera, Auswahl, Zeiger.
#[component]
fn Lagebild(
    lage: Geteilt<Bildlage>,
    bearbeiten: bool,
    werte: Option<ReadSignal<Knotenwerte>>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let Fensterzustand {
        mut kamera,
        mut auswahl,
        mut ebene,
        mut aendern,
        ..
    } = fenster;
    let waehle_innen = use_callback(move |n: protokoll::GroesseName| {
        auswahl.set(Auswahl::nur(Gewaehlt::Groesse(n)));
    });
    // Das gezeigte Bild für Knöpfe und Tasten.
    use_effect(use_reactive!(|lage| {
        if ebene.peek().gezeigt.as_ref() != Some(&lage) {
            ebene.with_mut(|e| e.gezeigt = Some(lage.clone()));
        }
    }));
    // Größe der Zeichenfläche, aus `onresize` (keine Browser-Messung).
    let mut mass = use_signal(|| (0.0_f64, 0.0_f64));
    // Der Knoten unter dem Zeiger: seine Linien leuchten, sein Kärtchen erscheint.
    let mut ueber = use_signal(|| None::<usize>);
    // Die Linie unter dem Zeiger (nur beim Bearbeiten): Sie leuchtet.
    let mut ueber_kante = use_signal(|| None::<usize>);
    // Ein Druck mit der rechten Taste: Ohne Ziehen losgelassen, öffnet er das Menü.
    let mut rechts_druck = use_signal(|| None::<Schirmpunkt>);
    let mut druck = use_signal(|| None::<Druck>);
    // Rad und Schwenken laufen im Webview (sofort im selben Bild), siehe [`kamera`].
    let kamera_feld = kamera::use_schnelle_kamera(fenster);
    // Ob ein Baustein aus der Bibliothek gezogen wird: Das Bild zeigt sich als Ziel.
    let ablage = use_memo(move || crate::bauen::bibliothek::zieht(&fenster));
    // Was das Bild vom Zeiger und von der Kamera braucht, als Memos: Sie melden sich nur,
    // wenn sich ihr Wert ändert. Schwenken und Zoomen ändern so nur das `transform` (in
    // [`Verschoben`]) und zeichnen die Lage erst neu, wenn das grobe Zeichenfenster wechselt.
    let gezogen = use_memo(move || {
        druck
            .read()
            .as_ref()
            .is_some_and(|d| d.ziehen.ist_gezogen())
    });
    let geste = use_memo(move || {
        druck
            .read()
            .as_ref()
            .filter(|d| d.ziehen.ist_gezogen())
            .and_then(|d| d.geste.clone())
    });
    let schwenkt = use_memo(move || {
        druck
            .read()
            .as_ref()
            .is_some_and(|d| d.schwenkt && d.ziehen.ist_gezogen())
    });
    let sicht = use_memo(move || {
        let (w, h) = mass();
        Zeichenfenster::von(kamera(), w, h)
    });
    // Beim ersten Zeigen der Ebene: einpassen, sobald die Größe der Fläche bekannt ist.
    // `use_reactive`: Die Wirkung sieht die neue Lage, wenn das Bild eine andere bekommt.
    use_effect(use_reactive!(|lage| {
        let (w, h) = mass();
        let stand = ebene.read();
        let offen = fenster.projekt.read().offen().and_then(|o| o.datei.clone());
        // Erst, wenn das Bild der offenen Ebene da ist (nicht das alte beim Wechsel von
        // Ebene oder Datei).
        if w < 1.0
            || h < 1.0
            || stand.kamera_steht
            || stand.hinfahren.is_some()
            || stand.ort != lage.0.ort
            || offen.as_ref() != Some(&lage.0.offen)
        {
            return;
        }
        drop(stand);
        let kaesten: Vec<Kasten> = lage.0.lage.knoten.iter().map(|k| k.kasten).collect();
        kamera.set(eingepasst(&kaesten, w, h));
        ebene.with_mut(|e| e.kamera_steht = true);
    }));
    // Zu einem gesuchten Element fahren (Finder), sobald das Bild seiner Ebene da ist.
    use_effect(use_reactive!(|lage| {
        let (w, h) = mass();
        let stand = ebene.read();
        let Some(ziel) = stand.hinfahren.clone() else {
            return;
        };
        let offen = fenster.projekt.read().offen().and_then(|o| o.datei.clone());
        if w < 1.0 || h < 1.0 || stand.ort != lage.0.ort || offen.as_ref() != Some(&lage.0.offen) {
            return;
        }
        drop(stand);
        let kasten = lage
            .0
            .namen
            .iter()
            .position(|n| *n == ziel)
            .and_then(|i| lage.0.lage.knoten.get(i))
            .map(|k| k.kasten);
        if let Some(kasten) = kasten {
            let neu = kamera.peek().mittig_auf(&kasten, w, h, LESBAR);
            kamera.set(neu);
        }
        ebene.with_mut(|e| {
            e.hinfahren = None;
            if kasten.is_some() {
                e.kamera_steht = true;
            }
        });
    }));
    // Zurück aus dem Code: das Element an der Schreibmarke wählen, sobald das Bild der
    // offenen Ebene da ist.
    use_effect(use_reactive!(|lage| {
        let stand = ebene.read();
        let Some(zeile) = stand.aus_code else {
            return;
        };
        let offen = fenster.projekt.read().offen().and_then(|o| o.datei.clone());
        if stand.ort != lage.0.ort || offen.as_ref() != Some(&lage.0.offen) {
            return;
        }
        let (w, h) = stand.flaeche;
        drop(stand);
        let ziel = lage
            .0
            .im_offenen_text()
            .then(|| lage.0.an_zeile(zeile))
            .flatten();
        // Liegt es außerhalb des Blickfelds, fährt die Sicht hin.
        let ausserhalb = ziel.as_ref().is_some_and(|g| {
            let i = lage.0.namen.iter().position(|n| n == g);
            let kasten = i.and_then(|i| lage.0.lage.knoten.get(i)).map(|k| k.kasten);
            w > 0.0 && kasten.is_some_and(|ka| !schneidet(&ka, &blickfeld(*kamera.peek(), w, h)))
        });
        if let Some(g) = &ziel
            && !auswahl.peek().enthaelt(g)
        {
            auswahl.set(Auswahl::nur(g.clone()));
        }
        ebene.with_mut(|e| {
            e.aus_code = None;
            if ausserhalb {
                e.hinfahren.clone_from(&ziel);
            }
        });
    }));
    let b = &lage.0;
    let Zeichenfenster { feld, ohne_schrift } = sicht();
    let stand = ebene.read();
    let (bloecke_aus, innen_aus) = (stand.bloecke_aus, stand.innen_aus);
    let eingeklappt = stand.eingeklappt.clone();
    drop(stand);
    let sichtbar = |i: usize| b.sichtbar(i, bloecke_aus, innen_aus);
    let im_feld = |kasten: &Kasten| feld.is_some_and(|f| schneidet(kasten, &f));
    let gewaehlt = b.gewaehlte(&auswahl.read());
    let kanten_gewaehlt = b.gewaehlte_kanten(&auswahl.read());
    let jetzt_ueber_kante = ueber_kante();
    let mehrere = gewaehlt.len() > 1;
    let nah: BTreeSet<usize> = gewaehlt
        .iter()
        .filter_map(|g| b.nachbarn.get(*g))
        .flatten()
        .copied()
        .filter(|n| !gewaehlt.contains(n))
        .collect();
    let jetzt_ueber = ueber();
    // Zeilen von Blöcken mit mehreren Zeilen: betont, wo die gewählte oder überfahrene Größe
    // vorkommt; gewählt, wo die Zeile selbst gewählt ist. Das ändert nur das Zeichnen.
    let zeilen_gewaehlt = b.gewaehlte_zeilen(&auswahl.read());
    let zeilen_betont = {
        let ziele: BTreeSet<usize> = gewaehlt.iter().copied().chain(jetzt_ueber).collect();
        b.zeilen_zu(&ziele)
    };
    // Die Größen einer gewählten Zeile sind betont wie die Nachbarn eines gewählten Knotens.
    let nah: BTreeSet<usize> = nah
        .into_iter()
        .chain(b.lage.verbindungen.iter().filter_map(|v| {
            let rows = zeilen_gewaehlt.get(&v.a.stelle())?;
            v.zeilen
                .iter()
                .any(|z| rows.contains(z))
                .then_some(v.b.stelle())
        }))
        .collect();
    let ohne_verwendung: BTreeSet<&str> =
        b.bau.ohne_verwendung.iter().map(String::as_str).collect();

    // Was die letzte Ablehnung nennt, leuchtet im Bild.
    let zeige: BTreeSet<usize> = {
        let a = aendern.read();
        b.namen
            .iter()
            .enumerate()
            .filter(|(_, n)| a.zeige.contains(n))
            .map(|(i, _)| i)
            .collect()
    };
    let geste = geste();
    let werte_jetzt = werte.as_ref().map(|w| w.read());
    // In einer Frage wählt ein Klick auf die Rolle einer Größe in einem Teil diese Größe.
    let wahl = werte.is_some().then_some(waehle_innen);
    let wert_von = |i: usize| {
        let w = werte_jetzt.as_ref()?;
        w.get(b.namen.get(i)?).cloned()
    };
    // Knoten im Blickfeld.
    let knoten: Vec<(
        usize,
        Knotenzustand,
        Option<zeichnung::Knotenwert>,
        zeichnung::Zeilenzustand,
    )> = b
        .lage
        .knoten
        .iter()
        .enumerate()
        .filter(|(i, kn)| sichtbar(*i) && im_feld(&kn.kasten))
        .map(|(i, kn)| {
            let zustand = Knotenzustand {
                gewaehlt: gewaehlt.contains(&i),
                markiert: mehrere && gewaehlt.contains(&i),
                nah: nah.contains(&i),
                hervorgehoben: zeige.contains(&i),
                bearbeitbar: bearbeiten,
                einfach: ohne_schrift,
                ohne_verwendung: matches!(&kn.element, Ebenenelement::Groesse(g) if ohne_verwendung.contains(g.name.als_str())),
            };
            let zeilen = zeichnung::Zeilenzustand {
                betont: zeilen_betont.get(&i).cloned().unwrap_or_default(),
                gewaehlt: zeilen_gewaehlt.get(&i).cloned().unwrap_or_default(),
                zu: matches!(&kn.element, Ebenenelement::Block(bl)
                    if bl.ist_gruppe() && eingeklappt.contains(bl.name.name().als_str())),
            };
            (i, zustand, wert_von(i), zeilen)
        })
        .collect();
    let linienklasse = |a: usize, bb: usize, grund: &str| {
        let mut c = grund.to_owned();
        if gewaehlt.contains(&a) || gewaehlt.contains(&bb) {
            c.push_str(" nah");
        }
        if jetzt_ueber.is_some_and(|u| u == a || u == bb) {
            c.push_str(" leuchtet");
        }
        c
    };
    // Gewählte Linien bekommen einen breiten Saum darunter.
    let saeume: Vec<String> = b
        .linien
        .iter()
        .filter(|l| kanten_gewaehlt.contains(&l.nr) && sichtbar(l.a) && sichtbar(l.b))
        .map(|l| geometrie::zug(&l.punkte))
        .collect();
    let linien: Vec<(String, String, String)> = b
        .linien
        .iter()
        .filter(|l| sichtbar(l.a) && sichtbar(l.b) && im_feld(&l.umfang))
        .map(|l| {
            let grund = if l.farbe.is_some() {
                "kante uebergabe mit-art"
            } else {
                l.art.klasse()
            };
            let mut c = linienklasse(l.a, l.b, grund);
            let zeile_gewaehlt = b.lage.verbindungen.get(l.nr).is_some_and(|v| {
                zeilen_gewaehlt
                    .get(&v.a.stelle())
                    .is_some_and(|rows| v.zeilen.iter().any(|z| rows.contains(z)))
            });
            if zeile_gewaehlt {
                c.push_str(" nah");
            }
            if kanten_gewaehlt.contains(&l.nr) {
                c.push_str(" gewaehlt");
            } else if jetzt_ueber_kante == Some(l.nr) {
                c.push_str(" ueber");
            }
            (
                c,
                geometrie::zug(&l.punkte),
                l.farbe
                    .as_ref()
                    .map(|f| format!("--art: {f}"))
                    .unwrap_or_default(),
            )
        })
        .collect();
    let direkte: Vec<(String, String, String)> = if bloecke_aus {
        b.direkte
            .iter()
            .filter(|d| sichtbar(d.a) && sichtbar(d.b))
            .filter(|d| geometrie::umfang_punkte(&[d.von, d.nach]).is_some_and(|u| im_feld(&u)))
            .map(|d| {
                (
                    linienklasse(d.a, d.b, "kante direkt"),
                    geometrie::zug(&[d.von, d.nach]),
                    d.bloecke.join(", "),
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    let abzweige: Vec<(&'static str, f64, f64)> = b
        .lage
        .abzweige
        .iter()
        .filter(|a| {
            im_feld(&Kasten {
                x: a.ort.x,
                y: a.ort.y,
                breite: 0.0,
                hoehe: 0.0,
            })
        })
        .map(|a| (geometrie::abzweig_klasse(a.art), a.ort.x, a.ort.y))
        .collect();
    let stummel: Vec<(String, Stummelstrich)> = b
        .stummel
        .iter()
        .filter(|s| sichtbar(s.innen))
        .map(|s| {
            let c = if gewaehlt.contains(&s.innen) {
                "stummel nah"
            } else {
                "stummel"
            };
            (c.to_owned(), *s)
        })
        .collect();

    // Kärtchen am Knoten unter dem Zeiger (nicht beim Ziehen).
    let hinweis = jetzt_ueber.filter(|_| !gezogen());

    let svg_klasse = if ohne_schrift {
        "bild ebene-svg ohne-schrift"
    } else {
        "bild ebene-svg"
    };

    // Nadeln der gewählten, festen Knoten (nur beim Bearbeiten).
    let nadeln: Vec<(f64, f64)> = if bearbeiten {
        let gew = b.gewaehlte(&auswahl.read());
        gew.iter()
            .filter_map(|n| b.lage.knoten.get(*n))
            .filter(|k| k.platz_fest)
            .map(|k| {
                let p = treffer::nadelplatz(&k.kasten);
                (p.x, p.y)
            })
            .collect()
    } else {
        Vec::new()
    };

    // Gummilinie oder Rahmen während des Ziehens.
    let vorschau = match &geste {
        Some(Geste::Linie { von, bis }) => {
            let start = match von {
                Quelle::Knoten(n) => treffer::anfasser(&b.lage, *n),
                Quelle::Platz { teil, innen } => b.lage.knoten.get(*teil).and_then(|kn| {
                    let Ebenenelement::Teil { anschluesse, .. } = &kn.element else {
                        return None;
                    };
                    kn.plaetze
                        .iter()
                        .zip(anschluesse)
                        .find(|(_, a)| &a.name == innen)
                        .map(|(p, _)| Lagepunkt { x: p.x, y: p.y })
                }),
            };
            start.map(|a| {
                rsx! { line { class: "gummi", x1: a.x, y1: a.y, x2: bis.x, y2: bis.y } }
            })
        }
        Some(Geste::Verschieben { knoten, start, bis }) => {
            let (dx, dy) = bearbeiten::ziehversatz(&b.lage, knoten, *start, *bis);
            Some(rsx! {
                for n in knoten.iter().filter_map(|n| b.lage.knoten.get(*n)) {
                    rect {
                        class: "geist",
                        x: n.kasten.x + dx,
                        y: n.kasten.y + dy,
                        width: n.kasten.breite,
                        height: n.kasten.hoehe,
                    }
                }
            })
        }
        Some(Geste::Rahmen { start, bis }) => Some(rsx! {
            rect {
                class: "rahmen",
                x: start.x.min(bis.x),
                y: start.y.min(bis.y),
                width: (start.x - bis.x).abs(),
                height: (start.y - bis.y).abs(),
            }
        }),
        None => None,
    };

    // Zeiger: eine Fläche nimmt alles ab; Treffer rechnet Rust.
    let treffer_bei = {
        let lage = lage.clone();
        move |p: Schirmpunkt, griffe: bool| {
            let k = *kamera.peek();
            let stand = ebene.peek();
            let (ba, ia) = (stand.bloecke_aus, stand.innen_aus);
            let lp = k.zur_lage(p);
            if griffe
                && let Some(n) = treffer::nadel_bei(
                    &lage.0.lage,
                    &lage.0.gewaehlte(&auswahl.peek()),
                    lp,
                    k.zoom(),
                )
            {
                return Treffer::Nadel(n);
            }
            let t = treffer::treffer(&lage.0.lage, lp, k.zoom(), griffe, |i| {
                lage.0.sichtbar(i, ba, ia)
            });
            if griffe && t == Treffer::Grund {
                // Linien liegen unter den Kästen: erst, wenn kein Knoten getroffen ist.
                if let Some(nr) =
                    kante::kante_bei(&lage.0.linien, lp, k.zoom(), |i| lage.0.sichtbar(i, ba, ia))
                {
                    return Treffer::Kante(nr);
                }
            }
            t
        }
    };
    let drueck = {
        let treffer_bei = treffer_bei.clone();
        let lage = lage.clone();
        move |e: PointerEvent| {
            use dioxus::html::input_data::MouseButton;
            if ebene.peek().menue.is_some() {
                ebene.with_mut(|s| s.menue = None);
            }
            let p = schirmpunkt(e.data().as_ref());
            let k = *kamera.peek();
            // Mittlere oder rechte Taste schwenkt (wie in OMEdit und CAD); die linke wählt.
            let schwenkt = match e.trigger_button() {
                // Ein Finger schwenkt (Touch hat keine mittlere oder rechte Taste).
                Some(MouseButton::Primary) => e.pointer_type() == "touch",
                Some(knopf @ (MouseButton::Auxiliary | MouseButton::Secondary)) => {
                    // Kein Einfügen oder Rollen per Mittelklick.
                    e.prevent_default();
                    // Rechts ohne Ziehen öffnet beim Loslassen das Menü.
                    if bearbeiten && knopf == MouseButton::Secondary {
                        rechts_druck.set(Some(schirmpunkt(e.data().as_ref())));
                    }
                    true
                }
                _ => return,
            };
            let t = if schwenkt {
                Treffer::Grund
            } else {
                treffer_bei(p, bearbeiten)
            };
            let lp = k.zur_lage(p);
            let geste = match &t {
                _ if schwenkt => None,
                Treffer::Anfasser(n) if bearbeiten => Some(Geste::Linie {
                    von: Quelle::Knoten(*n),
                    bis: lp,
                }),
                Treffer::Platz { teil, innen } if bearbeiten => Some(Geste::Linie {
                    von: Quelle::Platz {
                        teil: *teil,
                        innen: innen.clone(),
                    },
                    bis: lp,
                }),
                Treffer::Nadel(_) => None,
                // Ein Knoten lässt sich ziehen (die gewählten gemeinsam); ohne Ziehen
                // bleibt es ein Klick. Links ziehen spannt sonst einen Rahmen auf.
                Treffer::Knoten(n) if bearbeiten => Some(Geste::Verschieben {
                    knoten: bearbeiten::ziehknoten(&lage.0.gewaehlte(&auswahl.peek()), *n),
                    start: lp,
                    bis: lp,
                }),
                _ => Some(Geste::Rahmen { start: lp, bis: lp }),
            };
            if ueber.peek().is_some() {
                ueber.set(None);
            }
            druck.set(Some(Druck {
                ziehen: Ziehen::ab(p),
                treffer: t,
                kamera: k,
                geste,
                schwenkt,
            }));
        }
    };
    let bewege = {
        let treffer_bei = treffer_bei.clone();
        move |e: PointerEvent| {
            let p = schirmpunkt(e.data().as_ref());
            let laufend = druck.peek().clone();
            if let Some(d) = laufend {
                let z = d.ziehen.nach(p);
                let lp = kamera.peek().zur_lage(p);
                let geste = match d.geste.clone() {
                    Some(Geste::Linie { von, .. }) => Some(Geste::Linie { von, bis: lp }),
                    Some(Geste::Rahmen { start, .. }) => Some(Geste::Rahmen { start, bis: lp }),
                    Some(Geste::Verschieben { knoten, start, .. }) => Some(Geste::Verschieben {
                        knoten,
                        start,
                        bis: lp,
                    }),
                    None => {
                        if d.schwenkt && z.ist_gezogen() {
                            kamera.set(d.kamera.geschwenkt(p.x - z.ab.x, p.y - z.ab.y));
                            // Selbst geschwenkt: Kein späteres Einpassen springt zurück.
                            if !ebene.peek().kamera_steht {
                                ebene.with_mut(|s| s.kamera_steht = true);
                            }
                        }
                        None
                    }
                };
                let neu = Druck {
                    ziehen: z,
                    geste,
                    ..d
                };
                if Some(&neu) != druck.peek().as_ref() {
                    druck.set(Some(neu));
                }
                return;
            }
            let t = treffer_bei(p, bearbeiten);
            let n = t.knoten();
            if *ueber.peek() != n {
                ueber.set(n);
            }
            let kante = match t {
                Treffer::Kante(nr) => Some(nr),
                _ => None,
            };
            if *ueber_kante.peek() != kante {
                ueber_kante.set(kante);
            }
        }
    };
    let mut lass_los = {
        let lage = lage.clone();
        let treffer_bei = treffer_bei.clone();
        move |e: PointerEvent| {
            // Ein Baustein aus der Bibliothek, über dem Bild losgelassen.
            let platz = {
                let lp = kamera.peek().zur_lage(schirmpunkt(e.data().as_ref()));
                #[expect(clippy::cast_possible_truncation, reason = "Bildkoordinaten")]
                let ganz = |v: f64| ((v / bearbeiten::RASTER).round() * bearbeiten::RASTER) as i32;
                Some((ganz(lp.x), ganz(lp.y)))
            };
            if crate::bauen::bibliothek::abgelegt(fenster, platz) {
                druck.set(None);
                return;
            }
            // Rechte Taste ohne Ziehen: das Menü zu dem, was darunter liegt.
            if e.trigger_button() == Some(dioxus::html::input_data::MouseButton::Secondary) {
                // Der Druck schwenkte (falls gezogen); fertig.
                druck.set(None);
                let p = schirmpunkt(e.data().as_ref());
                let Some(ab) = rechts_druck.take() else {
                    return;
                };
                if (p.x - ab.x).hypot(p.y - ab.y) > bearbeiten::ZIEHSCHWELLE {
                    return;
                }
                let was = match treffer_bei(p, true) {
                    Treffer::Kante(nr) => lage.0.kante(nr).map(Gewaehlt::Kante),
                    Treffer::Knoten(n) => {
                        // Auf einer Zeile eines Blocks mit mehreren Zeilen: die Zeile.
                        let lp = kamera.peek().zur_lage(p);
                        let zu = ebene.peek().eingeklappt.clone();
                        match gruppenklick(&lage.0, n, lp, &zu) {
                            Some(Gruppenklick::Zeile(g)) => Some(g),
                            _ => lage.0.namen.get(n).cloned(),
                        }
                    }
                    t => t.knoten().and_then(|n| lage.0.namen.get(n).cloned()),
                };
                if let Some(was) = &was
                    && !auswahl.peek().enthaelt(was)
                {
                    auswahl.set(Auswahl::nur(was.clone()));
                }
                ebene.with_mut(|s| {
                    s.menue = Some(aktion::Kontextmenue {
                        x: p.x,
                        y: p.y,
                        was,
                    });
                });
                return;
            }
            let Some(d) = druck.take() else {
                return;
            };
            // Mittlere oder rechte Taste: nur schwenken, nie wählen.
            if d.schwenkt {
                return;
            }
            if d.ziehen.ist_gezogen() {
                let Some(geste) = d.geste else {
                    return;
                };
                let b = &lage.0;
                match geste {
                    Geste::Linie { von, bis } => {
                        let ziel = treffer_bei(schirmpunkt(e.data().as_ref()), true);
                        // Auf eine Zeile eines Blocks mit mehreren Zeilen: wie auf einen Block
                        // mit Formel; die Zeile ist danach gewählt, ihre Formel steht rechts.
                        if let (Quelle::Knoten(a), Treffer::Knoten(n)) = (&von, &ziel)
                            && b.namen
                                .get(*a)
                                .is_some_and(|g| matches!(g, Gewaehlt::Groesse(_)))
                        {
                            let zu = ebene.peek().eingeklappt.clone();
                            let lp = kamera.peek().zur_lage(schirmpunkt(e.data().as_ref()));
                            if let Some(Gruppenklick::Zeile(g)) = gruppenklick(b, *n, lp, &zu) {
                                auswahl.set(Auswahl::nur(g));
                                aendern.with_mut(|a| {
                                    a.melde(
                                        t!(
                                            "Die Zeile hat eine Formel: Welche Größen sie verbindet, sagt die Formel. Rechts in der Formel der Zeile ändern.",
                                            "The line has a formula: the formula says which quantities it connects. Change the line's formula on the right."
                                        ),
                                        false,
                                    );
                                });
                                return;
                            }
                        }
                        match bearbeiten::linie_los(&b.lage, &von, &ziel, bis) {
                            Ergebnis::Befehl { befehl, text } => {
                                crate::aendern::fuehre(fenster, aktion::ziel(b), befehl, text);
                            }
                            Ergebnis::Formel { groessen } => {
                                aktion::block_mit_formel(fenster, &groessen);
                            }
                            Ergebnis::Hinweis(text) => aendern.with_mut(|a| a.melde(text, false)),
                            Ergebnis::Nichts => {}
                        }
                    }
                    Geste::Verschieben { knoten, start, bis } => {
                        let versatz = bearbeiten::ziehversatz(&b.lage, &knoten, start, bis);
                        let plaetze = bearbeiten::neue_plaetze(&b.lage, &knoten, versatz);
                        // Der angefasste Knoten ist danach gewählt, auch wenn er es vorher
                        // nicht war.
                        let erster = knoten.first().and_then(|n| b.namen.get(*n)).cloned();
                        if let Some(g) = erster.filter(|g| !auswahl.peek().enthaelt(g)) {
                            auswahl.set(Auswahl::nur(g));
                        }
                        aktion::platz_setzen(fenster, b, &plaetze);
                    }
                    Geste::Rahmen { start, bis } => {
                        let stand = ebene.peek();
                        let (ba, ia) = (stand.bloecke_aus, stand.innen_aus);
                        drop(stand);
                        let drin =
                            treffer::im_rahmen(&b.lage, start, bis, |i| b.sichtbar(i, ba, ia));
                        // Mit Umschalt (oder Strg) kommt der Rahmen dazu, sonst ersetzt er.
                        let m = e.modifiers();
                        let alt = if m.shift() || m.ctrl() || m.meta() {
                            auswahl.peek().clone()
                        } else {
                            Auswahl::default()
                        };
                        let neu = alt.mit(drin.iter().filter_map(|n| b.namen.get(*n).cloned()));
                        auswahl.set(neu);
                    }
                }
                return;
            }
            if let Treffer::Nadel(n) = d.treffer {
                aktion::knoten_freigeben(fenster, &lage.0, n);
                return;
            }
            let m = e.modifiers();
            let dazu = m.shift() || m.ctrl() || m.meta();
            let name = match d.treffer {
                Treffer::Kante(nr) => lage.0.kante(nr).map(Gewaehlt::Kante),
                Treffer::Knoten(n) => {
                    let lp = kamera.peek().zur_lage(schirmpunkt(e.data().as_ref()));
                    let zu = ebene.peek().eingeklappt.clone();
                    match gruppenklick(&lage.0, n, lp, &zu) {
                        // Das Dreieck klappt ein oder aus und wählt nichts.
                        Some(Gruppenklick::Klappen(gruppe)) => {
                            ebene.with_mut(|s| s.klappe(&gruppe));
                            return;
                        }
                        Some(Gruppenklick::Zeile(g)) => Some(g),
                        None => lage.0.namen.get(n).cloned(),
                    }
                }
                ref t => t.knoten().and_then(|n| lage.0.namen.get(n).cloned()),
            };
            let neu = match (name, dazu) {
                (Some(g), true) => auswahl.peek().clone().umgeschaltet(g),
                (Some(g), false) => Auswahl::nur(g),
                (None, true) => auswahl.peek().clone(),
                (None, false) => Auswahl::default(),
            };
            if *auswahl.peek() != neu {
                auswahl.set(neu);
            }
        }
    };
    // Alles einpassen (⤢ und Doppelklick auf freien Grund).
    let mut alles_zeigen = {
        let u = b.umfang;
        move || {
            let (w, h) = *mass.peek();
            kamera.set(Kamera::eingepasst(&u, w, h, RAND));
        }
    };
    let alles = move |_| alles_zeigen();
    let doppelklick = {
        let lage = lage.clone();
        let treffer_bei = treffer_bei.clone();
        move |e: MouseEvent| {
            // Doppelklick auf freien Grund setzt die Ansicht zurück.
            let Some(n) = treffer_bei(schirmpunkt(e.data().as_ref()), false).knoten() else {
                alles_zeigen();
                return;
            };
            match lage.0.lage.knoten.get(n).map(|k| &k.element) {
                Some(Ebenenelement::Teil { name, baustein, .. }) => {
                    let ziel = ebene.peek().ort.betreten(name.clone(), baustein.clone());
                    gehe_zu(fenster, ziel);
                }
                // Ein Werkzeug (Skizze …) öffnet sich in seiner eigenen Arbeitsfläche.
                Some(Ebenenelement::Werkzeug(w)) => {
                    crate::werkzeuge::oeffne(fenster, w.art, w.name.clone());
                }
                // Eine Variantentabelle öffnet sich im Reiter Varianten.
                Some(Ebenenelement::Auswahl(a)) => {
                    crate::bauen::varianten::zeige_tabelle(fenster, a.name.als_str());
                }
                _ => {}
            }
        }
    };
    let rad = move |e: WheelEvent| {
        let p = schirmpunkt(e.data().as_ref());
        let faktor = radfaktor(radschritte(e.delta()));
        let neu = kamera.peek().gezoomt(p, faktor);
        kamera.set(neu);
        // Nur schreiben, wenn es sich ändert: Jede Schreibung weckt alle Leser des Stands
        // (Baum, Eigenschaften, Leiste …), und das Rad feuert viele Male je Sekunde.
        if !ebene.peek().kamera_steht {
            ebene.with_mut(|s| s.kamera_steht = true);
        }
    };
    let mut zoom = move |faktor: f64| {
        let (w, h) = *mass.peek();
        let neu = kamera.peek().gezoomt(
            Schirmpunkt {
                x: w / 2.0,
                y: h / 2.0,
            },
            faktor,
        );
        kamera.set(neu);
    };

    rsx! {
        div { class: if ablage() { "ebene-rahmen ablage" } else { "ebene-rahmen" },
            if ablage() {
                div { class: "ablage-hinweis", {t!("Loslassen setzt hier ein Teil ein", "Release to insert a part here")} }
            }
            div {
                class: if schwenkt() { "ebene-feld schwenkt" } else { "ebene-feld" },
                "data-kamera": kamera_feld,
                onresize: move |e| {
                    if let Ok(s) = e.get_content_box_size() {
                        let neu = (s.width, s.height);
                        if *mass.peek() != neu {
                            mass.set(neu);
                            ebene.with_mut(|e| e.flaeche = neu);
                        }
                    }
                },
                onpointerdown: drueck,
                onpointermove: bewege,
                onpointerup: lass_los.clone(),
                onpointerleave: move |e| {
                    // Ein Rahmen, der über den Rand gezogen wird, wählt bis zum Rand (ohne
                    // Pointer-Capture kommt das Loslassen draußen nicht mehr an).
                    let rahmen = druck.peek().as_ref().is_some_and(|d| {
                        d.ziehen.ist_gezogen() && matches!(d.geste, Some(Geste::Rahmen { .. }))
                    });
                    if rahmen {
                        lass_los(e);
                    } else {
                        druck.set(None);
                    }
                    rechts_druck.set(None);
                    if ueber.peek().is_some() {
                        ueber.set(None);
                    }
                    if ueber_kante.peek().is_some() {
                        ueber_kante.set(None);
                    }
                },
                // Das Menü des Webviews nicht zeigen: Die rechte Taste hat ihr eigenes.
                oncontextmenu: move |e: MouseEvent| e.prevent_default(),
                ondoubleclick: doppelklick,
                onwheel: rad,
                svg { class: svg_klasse, width: "100%", height: "100%",
                    Verschoben {
                        for zug in saeume {
                            polyline { class: "kante-saum", points: zug }
                        }
                        for (c, zug, stil) in linien {
                            polyline { class: c, points: zug, style: stil }
                        }
                        for (c, zug, bloecke) in direkte {
                            polyline { class: c, points: zug, title { "{bloecke}" } }
                        }
                        for (c, x, y) in abzweige {
                            circle { class: c, cx: x, cy: y, r: 3 }
                        }
                        for (c, s) in stummel {
                            line { class: c, x1: s.von.x, y1: s.von.y, x2: s.nach.x, y2: s.nach.y }
                        }
                        for (nr, zustand, wert, zeilen) in knoten {
                            Knotenbild { key: "{nr}", lage: lage.clone(), nr, zustand, wert, zeilen, wahl }
                        }
                        for (x , y) in nadeln {
                            g { class: "nadel", transform: "translate({x} {y})",
                                title { {t!("Platz ist festgehalten: Klick gibt ihn frei", "Place is pinned: click releases it")} }
                                circle { r: 6 }
                                path { d: "M-2.5 -2.5 L2.5 2.5 M-2.5 2.5 L2.5 -2.5" }
                            }
                        }
                        {vorschau}
                    }
                }
            }
            if bearbeiten {
                leiste::Kontextmenue { breite: mass().0, hoehe: mass().1 }
            }
            if let Some(nr) = hinweis {
                Kaertchen { lage: lage.clone(), nr, mass }
            }
            div { class: "ebene-zoom",
                button { r#type: "button", title: t!("Verkleinern", "Zoom out"), onclick: move |_| zoom(1.0 / 1.25), "−" }
                button { r#type: "button", title: t!("Vergrößern", "Zoom in"), onclick: move |_| zoom(1.25), "+" }
                button { r#type: "button", title: t!("Alles zeigen", "Show all"), onclick: alles, "⤢" }
                button {
                    r#type: "button",
                    title: t!("Bild groß: Seitenfelder zu- und wieder aufklappen", "Large picture: collapse and expand the side panels"),
                    onclick: move |_| {
                        let mut felder = fenster.felder;
                        let neu = felder.peek().bild_gross();
                        felder.set(neu);
                    },
                    "⛶"
                }
            }
            Kartenrand { lage: lage.clone(), mass }
            if bearbeiten {
                div { class: "bild-ueber",
                    leiste::Bilddialog {}
                    leiste::Vorschaukarte {}
                }
            }
        }
        div { class: "ebene-schalter",
            label {
                input {
                    r#type: "checkbox",
                    checked: bloecke_aus,
                    onchange: move |e| ebene.with_mut(|s| s.bloecke_aus = e.checked()),
                }
                {t!(" Blöcke ausblenden", " Hide blocks")}
            }
            label {
                input {
                    r#type: "checkbox",
                    checked: innen_aus,
                    onchange: move |e| ebene.with_mut(|s| s.innen_aus = e.checked()),
                }
                {t!(" Innere Größen ausblenden", " Hide inner quantities")}
            }
            Blickzahl { lage: lage.clone(), mass, bloecke_aus, innen_aus }
            {legende(b)}
        }
    }
}

/// Was die Lage von der Kamera braucht, grob gerastert: Beim Schwenken und Zoomen bleibt es
/// meist gleich, und dann zeichnet [`Lagebild`] nichts neu (nur [`Verschoben`] rückt).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Zeichenfenster {
    /// Was gezeichnet wird: das Blickfeld, großzügig auf ein Raster erweitert (ohne, solange
    /// die Fläche keine Größe hat).
    feld: Option<Kasten>,
    /// Zoom unter [`OHNE_SCHRIFT`].
    ohne_schrift: bool,
}

impl Zeichenfenster {
    fn von(kamera: Kamera, breite: f64, hoehe: f64) -> Self {
        let feld = (breite > 0.0 && hoehe > 0.0).then(|| grob(blickfeld(kamera, breite, hoehe)));
        Self {
            feld,
            ohne_schrift: kamera.zoom() < OHNE_SCHRIFT,
        }
    }
}

/// `feld`, nach allen Seiten um mindestens ein Rasterfeld erweitert und auf das Raster
/// gelegt. Das Raster ist ein Viertel der nächsten Zweierpotenz über der Seite des Felds:
/// Das grobe Feld wechselt erst nach einem Viertel Bild Schwenken oder bei Zoom um den
/// Faktor zwei, und es ist höchstens gut doppelt so breit und hoch wie `feld`.
fn grob(feld: Kasten) -> Kasten {
    let seite = feld.breite.max(feld.hoehe);
    if !seite.is_finite() || seite <= 0.0 {
        return feld;
    }
    let raster = seite.log2().ceil().exp2() / 4.0;
    let ab = |v: f64| (v / raster).floor() * raster - raster;
    let bis = |v: f64| (v / raster).ceil() * raster + raster;
    let (x, y) = (ab(feld.x), ab(feld.y));
    Kasten {
        x,
        y,
        breite: bis(feld.x + feld.breite) - x,
        hoehe: bis(feld.y + feld.hoehe) - y,
    }
}

/// Die Gruppe, die die Kamera verschiebt: Allein sie liest die Kamera bei jeder Bewegung und
/// ändert dann nur ihr `transform`.
#[component]
fn Verschoben(children: Element) -> Element {
    let k = (use_context::<Fensterzustand>().kamera)();
    let v = k.versatz();
    let transform = format!("translate({:.2} {:.2}) scale({:.5})", v.x, v.y, k.zoom());
    rsx! {
        g { transform, {children} }
    }
}

/// Kärtchen am Knoten `nr`, rechts daneben (links, wenn rechts kein Platz ist).
#[component]
fn Kaertchen(lage: Geteilt<Bildlage>, nr: usize, mass: Signal<(f64, f64)>) -> Element {
    let k = (use_context::<Fensterzustand>().kamera)();
    let (w, _) = mass();
    let Some(kn) = lage.0.lage.knoten.get(nr) else {
        return rsx! {};
    };
    let rechts = k.zum_schirm(Lagepunkt {
        x: kn.kasten.x + kn.kasten.breite,
        y: kn.kasten.y,
    });
    let links = k.zum_schirm(Lagepunkt {
        x: kn.kasten.x,
        y: kn.kasten.y,
    });
    let x = if rechts.x + 8.0 + 300.0 > w {
        (links.x - 308.0).max(0.0)
    } else {
        rechts.x + 8.0
    };
    let y = (rechts.y - 4.0).max(0.0);
    rsx! {
        div { class: "ebene-hinweis", style: "left: {x:.0}px; top: {y:.0}px;",
            {kaertchen::kaertchen(&kn.element)}
        }
    }
}

/// Die Übersichtskarte, wenn das Blickfeld nicht alles zeigt.
#[component]
fn Kartenrand(lage: Geteilt<Bildlage>, mass: Signal<(f64, f64)>) -> Element {
    let k = (use_context::<Fensterzustand>().kamera)();
    let (w, h) = mass();
    // Die Kästen hängen nur an der Lage, nicht an der Kamera.
    let kaesten = use_memo(use_reactive!(|lage| Karte::kaesten(&lage.0)));
    let karte = (w > 0.0)
        .then(|| Karte::neu(&lage.0, &kaesten.read(), k, w, h))
        .flatten();
    rsx! {
        if let Some(karte) = karte {
            Uebersicht { karte }
        }
    }
}

/// Wie viele Knoten im Blickfeld liegen.
#[component]
fn Blickzahl(
    lage: Geteilt<Bildlage>,
    mass: Signal<(f64, f64)>,
    bloecke_aus: bool,
    innen_aus: bool,
) -> Element {
    let k = (use_context::<Fensterzustand>().kamera)();
    let (w, h) = mass();
    let b = &lage.0;
    let feld = blickfeld(k, w, h);
    let gezeichnet = b
        .lage
        .knoten
        .iter()
        .enumerate()
        .filter(|(i, kn)| {
            b.sichtbar(*i, bloecke_aus, innen_aus) && w > 0.0 && schneidet(&kn.kasten, &feld)
        })
        .count();
    let gesamt = b.lage.knoten.len();
    rsx! {
        span { class: "rest",
            {t!(format!("{gezeichnet} von {gesamt} im Blickfeld"), format!("{gezeichnet} of {gesamt} in view"))}
        }
    }
}

/// Die Übersichtskarte: alle Kästen klein, darauf das Blickfeld. Nur, wenn das Blickfeld
/// nicht alles zeigt.
#[derive(Debug, Clone, PartialEq)]
struct Karte {
    /// Maßstab Karte je Lage.
    massstab: f64,
    /// Ursprung der Karte in der Lage.
    ursprung: Lagepunkt,
    /// Breite und Höhe in Pixeln.
    breite: f64,
    hoehe: f64,
    /// Kästen in Kartenpixeln.
    kaesten: Geteilt<Vec<(f64, f64, f64, f64)>>,
    /// Das Blickfeld in Kartenpixeln.
    sicht: (f64, f64, f64, f64),
    /// Feldgröße (für das Zentrieren).
    feld: (f64, f64),
    /// Kamera (Zoom bleibt beim Springen).
    kamera: Kamera,
}

/// Ob die Übersichtskarte (`kw`×`kh`) in ein Feld `w`×`h` passt, ohne das Bild zu verdecken:
/// Das Feld ist nicht zu klein, und die Karte nimmt höchstens ein Drittel seiner Breite und
/// Höhe ein (etwa im Bild unter der Antwort der Fragen).
fn karte_passt(w: f64, h: f64, kw: f64, kh: f64) -> bool {
    w >= 420.0 && h >= 260.0 && kw * 3.0 <= w && kh * 3.0 <= h
}

impl Karte {
    /// Maßstab Karte je Lage für die Lage `b`.
    fn massstab(b: &Bildlage) -> f64 {
        (KARTE_BREITE / b.umfang.breite).min(160.0 / b.umfang.hoehe)
    }

    /// Alle Kästen der Lage in Kartenpixeln.
    fn kaesten(b: &Bildlage) -> Geteilt<Vec<(f64, f64, f64, f64)>> {
        let u = b.umfang;
        let massstab = Self::massstab(b);
        Geteilt(Arc::new(
            b.lage
                .knoten
                .iter()
                .map(|kn| {
                    (
                        (kn.kasten.x - u.x) * massstab,
                        (kn.kasten.y - u.y) * massstab,
                        (kn.kasten.breite * massstab).max(1.0),
                        (kn.kasten.hoehe * massstab).max(1.0),
                    )
                })
                .collect(),
        ))
    }

    #[expect(
        clippy::many_single_char_names,
        reason = "Geometrie: Kamera, Maße, Umfang"
    )]
    fn neu(
        b: &Bildlage,
        kaesten: &Geteilt<Vec<(f64, f64, f64, f64)>>,
        k: Kamera,
        w: f64,
        h: f64,
    ) -> Option<Self> {
        let u = b.umfang;
        let oben_links = k.zum_schirm(Lagepunkt { x: u.x, y: u.y });
        let unten_rechts = k.zum_schirm(Lagepunkt {
            x: u.x + u.breite,
            y: u.y + u.hoehe,
        });
        let alles_zu_sehen = oben_links.x >= -1.0
            && oben_links.y >= -1.0
            && unten_rechts.x <= w + 1.0
            && unten_rechts.y <= h + 1.0;
        let massstab = Self::massstab(b);
        if alles_zu_sehen || !karte_passt(w, h, u.breite * massstab, u.hoehe * massstab) {
            return None;
        }
        let a = k.zur_lage(Schirmpunkt { x: 0.0, y: 0.0 });
        let e = k.zur_lage(Schirmpunkt { x: w, y: h });
        Some(Self {
            massstab,
            ursprung: Lagepunkt { x: u.x, y: u.y },
            breite: u.breite * massstab,
            hoehe: u.hoehe * massstab,
            kaesten: kaesten.clone(),
            sicht: (
                (a.x - u.x) * massstab,
                (a.y - u.y) * massstab,
                (e.x - a.x) * massstab,
                (e.y - a.y) * massstab,
            ),
            feld: (w, h),
            kamera: k,
        })
    }

    /// Kamera, die die Mitte des Felds auf den Kartenpunkt `p` legt.
    fn kamera_auf(&self, p: Schirmpunkt) -> Kamera {
        let ziel = Lagepunkt {
            x: self.ursprung.x + p.x / self.massstab,
            y: self.ursprung.y + p.y / self.massstab,
        };
        let jetzt = self.kamera.zum_schirm(ziel);
        self.kamera
            .geschwenkt(self.feld.0 / 2.0 - jetzt.x, self.feld.1 / 2.0 - jetzt.y)
    }
}

#[component]
fn Uebersicht(karte: Karte) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut kamera = fenster.kamera;
    let mut zieht = use_signal(|| false);
    let (sx, sy, sb, sh) = karte.sicht;
    let k1 = karte.clone();
    let k2 = karte.clone();
    rsx! {
        div {
            class: "ebene-karte",
            style: "width: {karte.breite:.0}px; height: {karte.hoehe:.0}px;",
            title: t!("Übersicht: Klick oder Ziehen verschiebt die Sicht", "Overview: click or drag moves the view"),
            onpointerdown: move |e| {
                zieht.set(true);
                kamera.set(k1.kamera_auf(schirmpunkt(e.data().as_ref())));
            },
            onpointermove: move |e| {
                if zieht() {
                    kamera.set(k2.kamera_auf(schirmpunkt(e.data().as_ref())));
                }
            },
            onpointerup: move |_| zieht.set(false),
            onpointerleave: move |_| zieht.set(false),
            svg { width: "100%", height: "100%",
                Kartenkaesten { kaesten: karte.kaesten.clone() }
                rect { class: "karte-sicht", x: sx, y: sy, width: sb, height: sh }
            }
        }
    }
}

/// Die Kästen der Übersichtskarte: eigenes Bauteil, damit Schwenken sie nicht neu zeichnet.
#[component]
fn Kartenkaesten(kaesten: Geteilt<Vec<(f64, f64, f64, f64)>>) -> Element {
    rsx! {
        for (x, y, b, h) in kaesten.0.iter().copied() {
            rect { class: "karte-kasten", x, y, width: b, height: h }
        }
    }
}

/// Legende der Blockformen, die neben der Gleichung vorkommen.
fn legende(b: &Bildlage) -> Option<Element> {
    use protokoll::BlockForm;
    let formen: BTreeSet<u8> = b
        .lage
        .knoten
        .iter()
        .filter_map(|k| match &k.element {
            Ebenenelement::Block(bl) => Some(match bl.form {
                BlockForm::Fallblock | BlockForm::Kennlinie => 1,
                BlockForm::Staerke | BlockForm::Waage | BlockForm::Abhaengigkeit => 2,
                BlockForm::Gleichung | BlockForm::Ungleichung | BlockForm::Katalog => 0,
            }),
            Ebenenelement::Auswahl(_) => Some(3),
            _ => None,
        })
        .filter(|f| *f > 0)
        .collect();
    if formen.is_empty() {
        return None;
    }
    Some(rsx! {
        span { class: "legende bild",
            svg { width: 26, height: 14, class: "block", rect { x: 1, y: 1, width: 24, height: 12 } }
            {t!(" Gleichung ", " Equation ")}
            if formen.contains(&1) {
                svg { width: 26, height: 14, class: "block", g { class: "fall", polygon { points: "1,7 5,1 21,1 25,7 21,13 5,13" } } }
                {t!(" Fallblock ", " Case block ")}
                svg { width: 26, height: 14, class: "block", g { class: "kennlinie", rect { x: 1, y: 1, width: 24, height: 12, rx: 4 } polyline { class: "knick", points: "4,10 8,8 12,3" } } }
                {t!(" Kennlinie ", " Curve ")}
            }
            if formen.contains(&2) {
                svg { width: 26, height: 14, class: "block", g { class: "staerke", rect { x: 1, y: 1, width: 24, height: 12 } rect { class: "innen", x: 3, y: 3, width: 20, height: 8 } } }
                {t!(" Stärke ", " Scaling ")}
                svg { width: 26, height: 14, class: "block", g { class: "abhaengig heben", ellipse { cx: 13, cy: 7, rx: 12, ry: 6 } } }
                {t!(" Abhängigkeit (fehlt für Zahlen)", " Dependency (missing for numbers)")}
            }
            if formen.contains(&3) {
                svg { width: 26, height: 14, class: "auswahl katalog", rect { x: 1, y: 1, width: 24, height: 12, rx: 2 } line { x1: 1, y1: 5, x2: 25, y2: 5 } }
                {t!(" Varianten ", " Variants ")}
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engste_zeilen_gewinnen() {
        let z = |erste, letzte| Zeilen { erste, letzte };
        let zeilen = [z(1, 1), z(3, 9), z(5, 6), z(10, 10)];
        assert_eq!(engste(&zeilen, 1), Some(0));
        assert_eq!(engste(&zeilen, 4), Some(1));
        assert_eq!(engste(&zeilen, 5), Some(2));
        assert_eq!(engste(&zeilen, 2), None);
    }

    #[test]
    fn karte_nur_wenn_sie_wenig_verdeckt() {
        assert!(karte_passt(1000.0, 600.0, 150.0, 60.0));
        assert!(!karte_passt(400.0, 600.0, 100.0, 60.0));
        // Flaches Bild unter der Antwort: eine hohe Karte verdeckt zu viel.
        assert!(!karte_passt(1000.0, 300.0, 100.0, 160.0));
        assert!(karte_passt(1000.0, 300.0, 150.0, 90.0));
    }

    #[test]
    fn einpassen_bleibt_lesbar() {
        let kasten = |x: f64, y: f64| Kasten {
            x,
            y,
            breite: 100.0,
            hoehe: 30.0,
        };
        let klein = [kasten(0.0, 0.0), kasten(300.0, 170.0)];
        assert!((eingepasst(&klein, 1000.0, 600.0).zoom() - 1.0).abs() < 1e-9);
        // Breit: links eine Spalte unten, weit rechts eine hohe Spalte.
        let gross = [
            kasten(50.0, 5000.0),
            kasten(20_000.0, 0.0),
            kasten(20_000.0, 9000.0),
        ];
        let k = eingepasst(&gross, 1000.0, 600.0);
        assert!((k.zoom() - LESBAR).abs() < 1e-9);
        // Die linke Spalte liegt links am Rand, senkrecht in der Mitte.
        let p = k.zum_schirm(Lagepunkt { x: 50.0, y: 5015.0 });
        assert!((p.x - RAND).abs() < 1e-6 && (p.y - 300.0).abs() < 1e-6);
    }

    #[test]
    fn grobes_feld_deckt_das_blickfeld_und_steht_beim_schwenken() {
        let k = Kamera::default().geschwenkt(-300.0, -120.0);
        let a = Zeichenfenster::von(k, 1000.0, 700.0);
        let feld = a.feld.unwrap();
        let blick = blickfeld(k, 1000.0, 700.0);
        assert!(feld.x <= blick.x && feld.y <= blick.y);
        assert!(feld.x + feld.breite >= blick.x + blick.breite);
        assert!(feld.y + feld.hoehe >= blick.y + blick.hoehe);
        assert!(feld.breite <= 3.0 * blick.breite);
        // Ein paar Pixel Schwenken ändern nichts: Die Lage zeichnet nicht neu.
        let b = Zeichenfenster::von(k.geschwenkt(3.0, -2.0), 1000.0, 700.0);
        assert_eq!(a, b);
        // Ohne Größe der Fläche: nichts zeichnen.
        assert_eq!(Zeichenfenster::von(k, 0.0, 0.0).feld, None);
    }

    #[test]
    fn blickfeld_folgt_der_kamera() {
        let k = Kamera::default().geschwenkt(-100.0, -50.0);
        let f = blickfeld(k, 800.0, 600.0);
        assert!((f.x - (100.0 - VORLAUF)).abs() < 1e-9);
        assert!((f.breite - (800.0 + 2.0 * VORLAUF)).abs() < 1e-9);
        let z = k.gezoomt(Schirmpunkt { x: 0.0, y: 0.0 }, 2.0);
        assert!(
            (blickfeld(z, 800.0, 600.0).breite - f64::midpoint(800.0, 2.0 * VORLAUF)).abs() < 1e-9
        );
    }
}

#[cfg(test)]
mod zeit {
    use super::*;
    use std::fmt::Write as _;

    /// Einmal messen: große Ebene holen, vorbereiten, auf das Blickfeld zuschneiden.
    #[test]
    #[ignore = "Messung von Hand: cargo test -p app --release -- --ignored zeit"]
    #[expect(clippy::many_single_char_names, reason = "kurze Messnamen")]
    fn zeit_grosse_ebene() {
        // Ein Netz aus 2000 Größen und 1970 Blöcken, jeder an zwei nahe Größen gehängt.
        let mut text = String::new();
        for i in 0..2000 {
            let _ = writeln!(text, "quantity x{i} [m] \"Größe {i}\"");
        }
        for i in 30..2000 {
            let (a, b) = (i - 1 - i % 29, i - 2 - (i * 7) % 28);
            let _ = writeln!(text, "block b{i}: x{i} = x{a} + x{b}");
        }
        let datei = DateiPfad::neu("gross.wn").unwrap();
        let b = dienst::Bestand::aus_dateien([(datei.clone(), dienst::Quelle::Text(text))]);
        let anfrage = EbenenAnfrage {
            datei,
            ebene: Ebenenwahl::Oberste,
            fenster: None,
            frage: None,
            um: None,
            punkt: None,
            eingeklappt: Vec::new(),
        };
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let bild = b.ebene_ganz(&anfrage);
            let t1 = t.elapsed();
            let a = bildantwort(anfrage.datei.clone(), Ebenenort::Oberste, bild);
            let t2 = t.elapsed();
            let Bildantwort::Lage(l) = a else {
                panic!("keine Lage")
            };
            // Weit herausgezoomt: rund 1000 Knoten im Blickfeld.
            let feld = blickfeld(
                Kamera::default().gezoomt(Schirmpunkt { x: 0.0, y: 0.0 }, 0.08),
                1200.0,
                800.0,
            );
            let t3 = std::time::Instant::now();
            let n =
                l.0.lage
                    .knoten
                    .iter()
                    .filter(|k| schneidet(&k.kasten, &feld))
                    .count();
            let m =
                l.0.linien
                    .iter()
                    .filter(|k| schneidet(&k.umfang, &feld))
                    .count();
            println!(
                "{} Knoten: dienst {t1:.2?}, vorbereitet {t2:.2?}, zuschneiden {:.2?} ({n} Knoten, {m} Linien im Feld)",
                l.0.lage.knoten.len(),
                t3.elapsed()
            );
        }
    }
}
