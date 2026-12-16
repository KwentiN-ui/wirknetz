//! Bild einer Ebene (M18 A5): die Elemente eines Bausteins oder der obersten Ebene eines
//! Modells, unaufgelöst, mit einer Lage ohne Frage.
//!
//! Die Lage folgt allein aus den Elementen und ihren Verbindungen, ohne Zufall
//! ([`crate::anordnung`]): Bänder je zusammenhängender Gruppe, Spalten nach dem Abstand vom
//! ersten Element im Text, Kästen auf der Höhe ihrer Anschlüsse, rechtwinklige Linien in
//! Kanälen zwischen den Spalten.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use protokoll::{
    BausteinEintrag, BausteinName, DateiPfad, Dateiart, Dateiuebersicht, EbenenAnfrage,
    EbenenFehler, Ebenenbild, Ebenenelement, Ebeneninhalt, Ebenenknoten, Ebenenkopf, Ebenenlage,
    Ebenenwahl, Einsatz, Elementwert, FUNDE_HOECHSTENS, FindAnfrage, Findvorschlag, Frage,
    FrageFehler, Fund, GRENZE_BILD, GRENZE_EBENE, Gleichsetzung, GroesseName, Herkunft,
    KATALOG_ZEILEN_BILD, Kasten, KnotenNr, Rolle, Stummel, TeilEintrag, TeilName, TeilPfad,
    Teilanschluss, UebersichtAnfrage, VORSCHLAEGE_HOECHSTENS, Verbindung, Verbindungsart,
    Verwendung, Verwendungswerte, Zeilen,
};
use wirknetz_kern::entwurf::Laufangabe;
use wirknetz_kern::textstelle::{Element, Fundort};
use wirknetz_kern::{
    AuswahlId, Baustein, BlockId, Ebene, GroesseId, GruppenId, Inhalt, Modell, Modellebene, TeilId,
};

use crate::Bestand;
use crate::bestand::{Datei, Dateiinhalt};
use crate::bild::teil_pfad;
use crate::text::{auswahl_info, block_angaben, groesse_angaben};

/// Breite und Höhe des Kastens einer Größe.
const GROESSE: (f64, f64) = (120.0, 40.0);
/// So viele Zeichen der Beschreibung einer Größe bestimmen die Breite ihres Kastens höchstens.
const BESCHREIBUNG_ZEICHEN: usize = 24;
/// Breite und Höhe des Kastens eines Blocks.
const BLOCK: (f64, f64) = (140.0, 40.0);
/// Breite und Höhe des Kastens eines Teils.
const TEIL: (f64, f64) = (160.0, 56.0);
/// Breite einer Auswahl; die Höhe wächst beim Katalog mit den Zeilen.
const AUSWAHL_BREITE: f64 = 150.0;
/// Höhe einer Zeile der Tabelle eines Katalogs.
const KATALOG_ZEILE: f64 = 15.0;
/// Größte Breite eines Kastens; was darüber hinausgeht, kürzt die App (der volle Name
/// steht im Hinweis).
const GROESSTE_BREITE: f64 = 280.0;
/// Was eine Form links und rechts innerhalb ihres Kastens frei lässt: Größe, Block.
/// Rand unter den Zeilen eines Knotens mit mehreren Zeilen.
const GRUPPE_RAND: f64 = 6.0;
/// Größte Breite eines Knotens mit mehreren Zeilen; erst darüber kürzt die App.
pub const GRUPPE_GROESSTE_BREITE: f64 = 320.0;
const EINZUG_GROESSE: f64 = 8.0;
const EINZUG_BLOCK: f64 = 10.0;

/// Kasten, in den die Beschriftung `text` passt, mindestens `grund`, höchstens
/// [`GROESSTE_BREITE`].
fn nach_text(grund: (f64, f64), zeichen: usize, einzug: f64) -> (f64, f64) {
    let breite = (protokoll::breite_fuer(zeichen) + einzug).min(GROESSTE_BREITE);
    (grund.0.max(breite), grund.1)
}

/// Breite eines Knotens mit mehreren Zeilen: wächst mit der längsten Zeile (Name plus
/// Formel) bis [`GRUPPE_GROESSTE_BREITE`].
fn gruppenbreite(zeichen: usize) -> f64 {
    (protokoll::breite_fuer(zeichen) + 2.0)
        .max(BLOCK.0)
        .min(GRUPPE_GROESSTE_BREITE)
}

/// Kasten einer Größe: Die Beschreibung steht darin über dem Zeichen; sehr lange kürzt die
/// App (die ganze steht im Kärtchen).
fn groesse_masse(
    g: &wirknetz_kern::Groesse,
    rolle: &protokoll::Laufrolle,
    formel: Option<&str>,
) -> (f64, f64) {
    // Ein Verlauf und eine Laufgröße tragen vor dem Zeichen ein kleines Bild (zwei Zeichen).
    let bild = if *rolle == protokoll::Laufrolle::Keine {
        0
    } else {
        2
    };
    // Mit Formel steht `A = Formel` in der Zeile des Zeichens, gekürzt wie eine
    // Beschreibung.
    let formel = formel.map_or(0, |f| (f.chars().count() + 3).min(BESCHREIBUNG_ZEICHEN));
    let zeichen = (rolle.zeichen(g.name()).chars().count() + bild + formel).max(
        g.beschreibung()
            .map_or(0, |b| b.chars().count().min(BESCHREIBUNG_ZEICHEN)),
    );
    nach_text(GROESSE, zeichen, EINZUG_GROESSE)
}

/// Kasten eines Teils: Name, darunter "Baustein · n×" in kleinerer Schrift (vier Fünftel),
/// darunter die Plätze der Anschlüsse links und rechts mit ihrem Namen (ebenso klein).
fn teil_masse(
    name: &str,
    baustein: &str,
    anschluesse: &[Teilanschluss],
    nachweise: usize,
) -> (f64, f64) {
    // Die zweite Zeile: Baustein · n× (· k Nachweise), in kleinerer Schrift.
    let marke = if nachweise > 0 { 14 } else { 0 };
    let zeichen = name
        .chars()
        .count()
        .max((baustein.chars().count() + 5 + marke) * 4 / 5);
    let (breite, hoehe) = nach_text(TEIL, zeichen, 0.0);
    let reihen = protokoll::anschlussreihen(anschluesse.len());
    if reihen == 0 {
        return (breite, hoehe);
    }
    // Je Reihe ein Name links und einer rechts, mit Luft dazwischen (Schrift vier Fünftel).
    let laenge = |a: &Teilanschluss| a.name.chars().count();
    let paar = (0..reihen)
        .map(|r| {
            anschluesse.get(r).map_or(0, laenge) + anschluesse.get(r + reihen).map_or(0, laenge)
        })
        .max()
        .unwrap_or(0);
    let breite = breite
        .max(protokoll::breite_fuer((paar + 3) * 4 / 5) + 16.0)
        .min(GROESSTE_BREITE);
    let hoehe = hoehe.max(protokoll::TEIL_KOPF + to_f64(reihen) * protokoll::TEIL_ANSCHLUSS + 6.0);
    (breite, hoehe)
}

/// Eine geteilte Laufgröße wie `Time`, die diese Ebene nicht selbst schreibt, sondern
/// über ihre Teile mitbringt: Sie verbindet alles, was über die Zeit verläuft, und steht
/// deshalb weder als Knoten noch als Platz noch als Linie im Bild.
fn mitgebrachte_zeit<E: Ebene>(netz: &Modell<E>, g: GroesseId<E>) -> bool {
    matches!(netz.laufangabe(g), Some(Laufangabe::Geteilt))
        && netz.stelle(Element::Groesse(g)).is_none()
}

/// Die Plätze am Rand eines Teils: die Anschlüsse seines Bausteins, dann die übrigen Größen,
/// die von außen benutzt werden (übergeben oder über einen Pfad), mit ihrer Übergabe.
fn teilanschluesse<E: Ebene>(
    netz: &Modell<E>,
    modell: &Modell,
    t: TeilId<E>,
    teil: &wirknetz_kern::TeilKnoten<E>,
    benutzt: &BTreeSet<String>,
) -> Vec<Teilanschluss> {
    let Some(baustein) = modell.baustein(teil.baustein_id()) else {
        return Vec::new();
    };
    let innen = baustein.beschreibung();
    let uebergabe = |name: &str| {
        teil.gleichgesetzt()
            .find(|(i, _)| *i == name)
            .and_then(|(_, g)| netz.name(g))
            .map(GroesseName::neu)
    };
    let symbol = baustein.symbol();
    let platz = |id, g: &wirknetz_kern::Groesse, anschluss: bool| Teilanschluss {
        name: g.name().to_owned(),
        beschreibung: g.beschreibung().unwrap_or_default().to_owned(),
        einheit: g.einheit().to_owned(),
        anschluss,
        aussen: uebergabe(g.name()),
        symbolort: symbol.platz(id).map(feldpunkt),
        art: None,
        spalte_von: crate::text::spaltenauskunft(innen, id).map(|a| a.tabelle),
    };
    // Anschlüsse mit Art: ein Platz je Anschluss statt je Glied.
    let buendel = teilbuendel(netz, t, teil);
    let glied_von = |name: &str| {
        name.split_once(protokoll::PFAD_TRENNER)
            .and_then(|(vorn, _)| buendel.iter().find(|(n, _)| n == vorn))
    };
    let mut liste: Vec<Teilanschluss> = Vec::new();
    for (id, g) in baustein.anschluesse() {
        match glied_von(g.name()) {
            Some((name, b)) => {
                if liste.iter().any(|a| a.name == *name) {
                    continue;
                }
                liste.push(Teilanschluss {
                    name: name.clone(),
                    beschreibung: b.beschreibung().unwrap_or_default().to_owned(),
                    einheit: String::new(),
                    anschluss: true,
                    aussen: b.an().map(GroesseName::neu),
                    symbolort: symbol.platz(id).map(feldpunkt),
                    art: Some(protokoll::Anschlussartbild {
                        name: b.art().name().to_owned(),
                        fluss: b.art().hat_fluss(),
                        offen: b.ist_offen(),
                        glieder: b
                            .art()
                            .glieder()
                            .iter()
                            .map(|gl| gl.name().to_owned())
                            .collect(),
                    }),
                    spalte_von: None,
                });
            }
            None => liste.push(platz(id, g, true)),
        }
    }
    // Übergeben oder über einen Pfad `teil.name` benutzt, aber kein Anschluss.
    let vorsatz = format!("{}{}", teil.name(), protokoll::PFAD_TRENNER);
    let andere: Vec<String> = teil
        .gleichgesetzt()
        .filter(|(_, g)| !mitgebrachte_zeit(netz, *g))
        .map(|(i, _)| i.to_owned())
        .chain(
            benutzt
                .iter()
                .filter_map(|n| n.strip_prefix(vorsatz.as_str()))
                .filter(|n| !n.contains(protokoll::PFAD_TRENNER))
                .map(str::to_owned),
        )
        .collect();
    for name in andere {
        if liste.iter().any(|a| a.name == name) || glied_von(&name).is_some() {
            continue;
        }
        if let Some((id, g)) = innen
            .groesse_id(&name)
            .and_then(|id| innen.groesse(id).map(|g| (id, g)))
        {
            liste.push(platz(id, g, false));
        }
    }
    liste
}

/// Der eigene Anschluss mit Art (`port a: Flange`), dessen Glied die Größe `g` ist.
fn glied_von<E: Ebene>(netz: &Modell<E>, g: GroesseId<E>) -> Option<Box<protokoll::Gliedvon>> {
    let b = netz
        .buendel()
        .iter()
        .find(|b| b.teil().is_none() && b.glieder().contains(&g))?;
    Some(Box::new(protokoll::Gliedvon {
        anschluss: b.name().to_owned(),
        art: b.art().name().to_owned(),
        glieder: b
            .glieder()
            .iter()
            .filter_map(|x| netz.name(*x))
            .map(GroesseName::neu)
            .collect(),
    }))
}

/// Die Anschlüsse mit Art des Teils `t`: Name im Baustein (`a`) und Bündel.
fn teilbuendel<'n, E: Ebene>(
    netz: &'n Modell<E>,
    t: TeilId<E>,
    teil: &wirknetz_kern::TeilKnoten<E>,
) -> Vec<(String, &'n wirknetz_kern::anschlussart::Buendel<E>)> {
    let vorsatz = format!("{}{}", teil.name(), protokoll::PFAD_TRENNER);
    netz.buendel()
        .iter()
        .filter(|b| b.teil() == Some(t))
        .filter_map(|b| {
            let name = b.name().strip_prefix(vorsatz.as_str())?;
            (!name.contains(protokoll::PFAD_TRENNER)).then(|| (name.to_owned(), b))
        })
        .collect()
}

fn feldpunkt(p: wirknetz_kern::symbol::Feldpunkt) -> (i32, i32) {
    (p.x.wert(), p.y.wert())
}

/// Das Symbol eines Bausteins für das Bild; `None` ohne Abschnitt `symbol` oder leer.
pub(crate) fn symbolbild(baustein: &wirknetz_kern::Baustein) -> Option<protokoll::Symbolbild> {
    use protokoll::{Symbolform as P, Symboltextstueck as T};
    use wirknetz_kern::symbol::{Form, Textstueck};
    let symbol = baustein.symbol();
    if symbol.ist_leer() {
        return None;
    }
    let innen = baustein.beschreibung();
    let formen = symbol
        .formen()
        .iter()
        .map(|f| match &f.form {
            Form::Rechteck { von, bis, gefuellt } => P::Rechteck {
                von: feldpunkt(*von),
                bis: feldpunkt(*bis),
                gefuellt: *gefuellt,
            },
            Form::Ellipse {
                mitte,
                rx,
                ry,
                gefuellt,
            } => P::Ellipse {
                mitte: feldpunkt(*mitte),
                rx: rx.wert(),
                ry: ry.wert(),
                gefuellt: *gefuellt,
            },
            Form::Linie { punkte } => P::Linie {
                punkte: punkte.iter().map(feldpunkt).collect(),
            },
            Form::Vieleck { punkte, gefuellt } => P::Vieleck {
                punkte: punkte.iter().map(feldpunkt).collect(),
                gefuellt: *gefuellt,
            },
            Form::Text {
                mitte,
                hoehe,
                inhalt,
            } => P::Text {
                mitte: feldpunkt(*mitte),
                hoehe: hoehe.wert(),
                inhalt: inhalt.to_string(),
                stuecke: inhalt
                    .stuecke()
                    .iter()
                    .map(|s| match s {
                        Textstueck::Fest(t) => T::Fest(t.clone()),
                        Textstueck::Name => T::Name,
                        Textstueck::Baustein => T::Baustein,
                        Textstueck::Groesse(g) => T::Groesse(g.clone()),
                    })
                    .collect(),
            },
        })
        .collect();
    let plaetze = symbol
        .plaetze()
        .iter()
        .filter_map(|p| Some((innen.name(p.anschluss)?.to_owned(), feldpunkt(p.ort))))
        .collect();
    Some(protokoll::Symbolbild { formen, plaetze })
}

/// Wofür ein Knoten im Modell steht, damit die Werte einer Frage ihn finden.
#[derive(Clone, Copy)]
enum Bezug<E: Ebene> {
    Groesse(GroesseId<E>),
    Block(BlockId<E>),
    Gruppe(GruppenId<E>),
    Auswahl(AuswahlId<E>),
    Teil(TeilId<E>),
    Werkzeug(wirknetz_kern::id::WerkzeugId<E>),
}

/// Ein Element der Ebene vor der Lage.
struct Roh<E: Ebene> {
    element: Ebenenelement,
    zeilen: Zeilen,
    bezug: Bezug<E>,
    /// Breite und Höhe.
    groesse: (f64, f64),
    /// Platz und Drehung aus dem Text.
    vorgabe: crate::anordnung::Vorgabe,
}

/// Die Ebene mit Elementen in der Reihenfolge des Texts und den Verbindungen.
struct Gezeichnet<E: Ebene> {
    roh: Vec<Roh<E>>,
    verbindungen: BTreeSet<Kantenschluessel>,
    /// Zu den Verbindungen eines Blocks mit mehreren Zeilen: die Zeilen, die sie nennen.
    kantenzeilen: Kantenzeilen,
}

/// Was zur Ebene gehört, in Kennungen ihrer Beschreibung.
struct Elemente<E: Ebene> {
    groessen: Vec<GroesseId<E>>,
    bloecke: Vec<BlockId<E>>,
    /// Blöcke mit mehreren Zeilen: je einer ein Knoten; ihre Zeilenblöcke stehen nicht in
    /// `bloecke`.
    gruppen: Vec<GruppenId<E>>,
    auswahlen: Vec<AuswahlId<E>>,
    teile: Vec<TeilId<E>>,
    /// Werkzeuge als je ein Knoten (nur auf der obersten Ebene).
    werkzeuge: Vec<Werkzeugknoten<E>>,
    /// Blöcke der Kurzform `quantity A [m^2] = Formel` mit ihrer Größe: kein eigener
    /// Knoten, ihre Linien gehen von der Größe aus.
    formeln: Vec<(BlockId<E>, GroesseId<E>)>,
}

/// Ein Werkzeug der Ebene mit allem, was der Knoten braucht.
struct Werkzeugknoten<E: Ebene> {
    id: wirknetz_kern::id::WerkzeugId<E>,
    info: protokoll::WerkzeugInfo,
    zeilen: Option<Zeilen>,
    gebunden: Vec<GroesseId<E>>,
    nutzer: Vec<BlockId<E>>,
}

impl Elemente<Modellebene> {
    /// Die oberste Ebene eines Modells: was nicht aus einem Teil stammt, und die äußersten
    /// Teile.
    fn oberste(m: &Modell) -> Self {
        Self {
            groessen: m
                .groessen()
                .iter()
                .map(|(id, _)| id)
                .filter(|g| m.herkunft(*g).is_some_and(|h| h.pfad().is_empty()))
                .filter(|g| m.werkzeug_von_groesse(*g).is_none())
                .filter(|g| !mitgebrachte_zeit(m, *g))
                .collect(),
            bloecke: m
                .bloecke()
                .iter()
                .filter(|(id, _)| {
                    m.katalog_von(*id).is_none()
                        && m.block_herkunft(*id).is_some_and(|h| h.pfad().is_empty())
                        && !m.ist_innenblock(*id)
                        && m.groesse_der_formel(*id).is_none()
                        && m.gruppe_von_block(*id).is_none()
                })
                .map(|(id, _)| id)
                .collect(),
            gruppen: m
                .gruppen()
                .iter()
                .filter_map(|g| {
                    let id = m.gruppe_id(g.name())?;
                    let erste = g.zeilen().first()?.block;
                    m.block_herkunft(erste)
                        .is_some_and(|h| h.pfad().is_empty())
                        .then_some(id)
                })
                .collect(),
            formeln: m
                .bloecke()
                .iter()
                .filter_map(|(id, _)| Some((id, m.groesse_der_formel(id)?)))
                .filter(|(id, _)| m.block_herkunft(*id).is_some_and(|h| h.pfad().is_empty()))
                .collect(),
            // Auswahlen aus Teilen heißen nach ihrem Pfad (`s1.Werkstoff`).
            auswahlen: m
                .auswahlen()
                .iter()
                .filter(|(_, a)| !a.name().contains(protokoll::PFAD_TRENNER))
                .map(|(id, _)| id)
                .collect(),
            teile: m.oberste_teile().collect(),
            werkzeuge: m
                .werkzeuge()
                .iter()
                .filter_map(|w| {
                    let id = m.werkzeug_id(&w.kopf.name)?;
                    let kanten = m.werkzeugkanten(id)?;
                    Some(Werkzeugknoten {
                        id,
                        info: crate::werkzeug::knoteninfo(m, w),
                        zeilen: None,
                        gebunden: kanten.gebunden,
                        nutzer: kanten.nutzer,
                    })
                })
                .collect(),
        }
    }

    /// Die Zeilen der Werkzeuge aus dem Text der Datei.
    fn mit_zeilen(mut self, text: Option<&str>) -> Self {
        if let Some(text) = text {
            for w in &mut self.werkzeuge {
                w.zeilen = crate::werkzeug::abschnitt_von_bis(text, &w.info.name)
                    .map(|(erste, letzte)| Zeilen { erste, letzte });
            }
        }
        self
    }
}

impl Elemente<wirknetz_kern::Bausteinebene> {
    /// Die eigene Ebene eines Bausteins.
    fn baustein(b: &Baustein) -> Self {
        let netz = b.beschreibung();
        Self {
            groessen: b
                .groessen()
                .map(|(id, _)| id)
                .filter(|g| !mitgebrachte_zeit(netz, *g))
                .collect(),
            bloecke: b
                .bloecke()
                .filter(|(id, _)| {
                    netz.katalog_von(*id).is_none()
                        && netz.groesse_der_formel(*id).is_none()
                        && netz.gruppe_von_block(*id).is_none()
                })
                .map(|(id, _)| id)
                .collect(),
            gruppen: netz
                .gruppen()
                .iter()
                .filter_map(|g| netz.gruppe_id(g.name()))
                .collect(),
            formeln: b
                .bloecke()
                .filter_map(|(id, _)| Some((id, netz.groesse_der_formel(id)?)))
                .collect(),
            auswahlen: b.auswahlen().map(|(id, _)| id).collect(),
            teile: b.teile().map(|(id, _)| id).collect(),
            werkzeuge: Vec::new(),
        }
    }
}

fn zeilen(f: &Fundort) -> Zeilen {
    Zeilen {
        erste: f.zeilen.erste,
        letzte: f.zeilen.letzte,
    }
}

/// Höhe einer Auswahl im Bild: eine Variantentabelle zeigt Name, Zeile am Punkt und
/// Spalten in drei Zeilen, nicht ihre ganze Tabelle (die zeigt der Reiter Varianten).
fn auswahl_hoehe(spalten: Option<usize>) -> f64 {
    if let Some(n) = spalten {
        // Name, Zeile am Punkt, dann je Spalte eine Zeile.
        ((to_f64(n) + 2.9) * KATALOG_ZEILE).max(GROESSE.1)
    } else {
        GROESSE.1
    }
}

/// Trägt in die Auswahlen der Lage die Zeilen ein, die eine Frage wählt.
fn zeilen_der_frage(modell: &Modell, wahlen: &[protokoll::Wahl], inhalt: &mut Ebeneninhalt) {
    let Ebeneninhalt::Lage(lage) = inhalt else {
        return;
    };
    for k in &mut lage.knoten {
        if let Ebenenelement::Auswahl(info) = &mut k.element
            && let Some(w) = wahlen.iter().find(|w| w.auswahl == info.name)
        {
            info.am_punkt = Some(w.zeile.clone());
            weitere_am_punkt(modell, info);
        }
    }
    // Skizzen an einem Skizzenplatz, die keine gewählte Zeile wählt, werden abgeblendet.
    let mut gewaehlt: Vec<&str> = Vec::new();
    let mut platzskizzen: Vec<&str> = Vec::new();
    for p in modell.skizzenplaetze() {
        platzskizzen.extend(p.skizzen().iter().map(String::as_str));
        let Some(auswahl) = modell.auswahl(p.auswahl()) else {
            continue;
        };
        let Some(w) = wahlen
            .iter()
            .find(|w| w.auswahl.als_str() == auswahl.name())
        else {
            // Ohne gewählte Zeile bleibt jede Skizze des Platzes im Spiel.
            gewaehlt.extend(p.skizzen().iter().map(String::as_str));
            continue;
        };
        let zeile = (0..auswahl.zeilen().len()).find(|&i| {
            auswahl
                .zeilenname(i)
                .is_some_and(|n| n == w.zeile.als_str())
        });
        if let Some(s) = zeile.and_then(|i| p.skizzen().get(i)) {
            gewaehlt.push(s.as_str());
        }
    }
    for k in &mut lage.knoten {
        if let Ebenenelement::Werkzeug(w) = &mut k.element {
            w.abgeblendet =
                platzskizzen.contains(&w.name.as_str()) && !gewaehlt.contains(&w.name.as_str());
        }
    }
}

/// Trägt bei den weiteren Spalten einer Tabelle ein, was ihre Zeile am Punkt wählt: die
/// Skizze eines Skizzenplatzes, die Zeile einer inneren Tabelle.
fn weitere_am_punkt(modell: &Modell, info: &mut protokoll::AuswahlInfo) {
    let Some(zeile) = info.am_punkt.as_ref() else {
        return;
    };
    let Some(id) = modell.auswahl_id(info.name.als_str()) else {
        return;
    };
    let Some(nr) = modell
        .auswahl(id)
        .and_then(|a| (0..a.zeilen().len()).find(|&i| a.zeilenname(i) == Some(zeile.als_str())))
    else {
        return;
    };
    for (w, z) in info
        .weitere
        .iter_mut()
        .zip(crate::text::zusatzspalten(modell, id))
    {
        w.am_punkt = match z {
            crate::text::Zusatz::Platz(p) => p.skizzen().get(nr).cloned(),
            crate::text::Zusatz::Kette(k, _) => k
                .zeilen()
                .get(nr)
                .and_then(|&r| modell.auswahl(k.innen())?.zeilenname(r))
                .map(str::to_owned),
        };
    }
}

/// Trägt in die Auswahlen der Lage die Zeile ein, die der Punkt wählt (ohne Namen: der
/// erste Punkt der Datei; ein leerer Name ebenso).
fn zeilen_am_punkt(
    modell: &Modell,
    punkt: Option<&protokoll::PunktName>,
    inhalt: &mut Ebeneninhalt,
) {
    let Ebeneninhalt::Lage(lage) = inhalt else {
        return;
    };
    let gefunden = match punkt {
        Some(p) if !p.als_str().is_empty() => {
            modell.punkte().iter().find(|x| x.name() == p.als_str())
        }
        _ => modell.punkte().first(),
    };
    let Some(punkt) = gefunden else {
        return;
    };
    for &(a, zeile) in punkt.wahlen() {
        let Some(auswahl) = modell.auswahl(a) else {
            continue;
        };
        let Some(name) = auswahl.zeilenname(zeile) else {
            continue;
        };
        for k in &mut lage.knoten {
            if let Ebenenelement::Auswahl(info) = &mut k.element
                && info.name.als_str() == auswahl.name()
            {
                info.am_punkt = Some(protokoll::ZeilenName::neu(name));
                weitere_am_punkt(modell, info);
            }
        }
    }
}

/// Baut die Elemente der Ebene `netz` mit ihren Verbindungen; `verwendungen` zählt die
/// Verwendungen eines Bausteins im Modell der angefragten Datei, `ersatz` sind die Zeilen
/// für ein Element ohne Stelle.
#[expect(
    clippy::too_many_lines,
    reason = "ein Abschnitt je Art des Elements, nebeneinander lesbar"
)]
fn zeichne<E: Ebene>(
    netz: &Modell<E>,
    el: &Elemente<E>,
    modell: &Modell,
    ersatz: Zeilen,
    eingeklappt: &[String],
) -> Gezeichnet<E> {
    let verwendungen = |id| modell.baustein(id).map_or(0, |b| b.verwendungen().len());
    let mut roh: Vec<(usize, u8, Roh<E>)> = Vec::new();
    let stelle = |e: Element<'_, E>| netz.stelle(e).map_or(ersatz, zeilen);
    for &g in &el.groessen {
        let Some(groesse) = netz.groesse(g) else {
            continue;
        };
        // Eine Spaltengröße ist ein Ausgang ihrer Tabelle, kein eigener Knoten.
        if netz.spalte_von(g).is_some() {
            continue;
        }
        let z = stelle(Element::Groesse(g));
        let lauf = crate::text::laufrolle(netz, g);
        let formel = crate::text::groessenformel(netz, g);
        let masse = groesse_masse(groesse, &lauf, formel.as_deref());
        roh.push((
            z.erste,
            0,
            Roh {
                element: Ebenenelement::Groesse(protokoll::GroesseInfo {
                    lauf,
                    formel,
                    randbedingung_fuer: crate::text::randbedingung_der_formel(netz, g),
                    glied_von: glied_von(netz, g),
                    spalte: crate::text::spaltenauskunft(netz, g),
                    ..groesse_angaben(groesse, Herkunft::direkt(groesse.name()))
                }),
                zeilen: z,
                bezug: Bezug::Groesse(g),
                groesse: masse,
                vorgabe: crate::anordnung::Vorgabe::default(),
            },
        ));
    }
    for &a in &el.auswahlen {
        let Some(mut info) = auswahl_info(netz, a) else {
            continue;
        };
        let zeilenzahl = info.katalog.as_ref().map_or(0, |k| k.spalten.len()) + info.weitere.len();
        let hoehe = auswahl_hoehe((info.katalog.is_some() || zeilenzahl > 0).then_some(zeilenzahl));
        if let Some(k) = info.katalog.as_mut() {
            k.zeilen = protokoll::Liste::begrenzt(
                k.zeilen
                    .eintraege()
                    .iter()
                    .take(KATALOG_ZEILEN_BILD)
                    .cloned()
                    .collect(),
                k.zeilen.gesamt(),
            );
        }
        let z = stelle(Element::Auswahl(a));
        roh.push((
            z.erste,
            1,
            Roh {
                element: Ebenenelement::Auswahl(info),
                zeilen: z,
                bezug: Bezug::Auswahl(a),
                groesse: (AUSWAHL_BREITE, hoehe),
                vorgabe: crate::anordnung::Vorgabe::default(),
            },
        ));
    }
    for &b in &el.bloecke {
        let Some(block) = netz.block(b) else {
            continue;
        };
        let Some(info) = block_angaben(netz, b, Herkunft::direkt(block.name())) else {
            continue;
        };
        let z = stelle(Element::Block(b));
        roh.push((
            z.erste,
            2,
            Roh {
                element: Ebenenelement::Block(info),
                zeilen: z,
                bezug: Bezug::Block(b),
                groesse: nach_text(BLOCK, block.name().chars().count(), EINZUG_BLOCK),
                vorgabe: crate::anordnung::Vorgabe::default(),
            },
        ));
    }
    for &g in &el.gruppen {
        let Some(gruppe) = netz.gruppe(g) else {
            continue;
        };
        let Some(info) = crate::text::gruppe_angaben(netz, g, &Herkunft::direkt(gruppe.name()))
        else {
            continue;
        };
        let z = netz.stelle(Element::Gruppe(g)).map_or(ersatz, zeilen);
        let zu = eingeklappt.iter().any(|n| n == gruppe.name());
        let breit = info
            .zeilen
            .iter()
            .map(|r| {
                // Eine Ungleichung trägt in der Frage ihre Auslastung rechts („87,9 %“).
                let wert = if r.form == protokoll::BlockForm::Ungleichung {
                    8
                } else {
                    0
                };
                r.name.as_ref().map_or(0, |n| n.chars().count() + 2)
                    + r.formel.chars().count()
                    + wert
            })
            .chain([gruppe.name().chars().count() + 4])
            .max()
            .unwrap_or(0);
        let hoehe = protokoll::GRUPPE_KOPF
            + GRUPPE_RAND
            + if zu {
                protokoll::GRUPPE_ZEILE
            } else {
                protokoll::GRUPPE_ZEILE * to_f64(info.zeilen.len())
            };
        roh.push((
            z.erste,
            2,
            Roh {
                element: Ebenenelement::Block(info),
                zeilen: z,
                bezug: Bezug::Gruppe(g),
                groesse: (gruppenbreite(breit), hoehe),
                vorgabe: crate::anordnung::Vorgabe::default(),
            },
        ));
    }
    let mut benutzt = aussen_benutzt(netz, el);
    for &t in &el.teile {
        let Some(teil) = netz.teil(t) else {
            continue;
        };
        let z = stelle(Element::Teil(t));
        let benutzt_hier = benutzt.remove(&t).unwrap_or_default();
        let anschluesse = teilanschluesse(netz, modell, t, teil, &benutzt_hier);
        let symbol = modell.baustein(teil.baustein_id()).and_then(symbolbild);
        let nachweise = nachweise_im_baustein(modell, teil.baustein_id());
        let masse = if symbol.is_some() {
            (protokoll::SYMBOL_KASTEN, protokoll::SYMBOL_KASTEN)
        } else {
            teil_masse(teil.name(), teil.baustein(), &anschluesse, nachweise)
        };
        roh.push((
            z.erste,
            3,
            Roh {
                element: Ebenenelement::Teil {
                    name: TeilName::neu(teil.name()),
                    baustein: BausteinName::neu(teil.baustein()),
                    verwendungen: verwendungen(teil.baustein_id()),
                    gleichgesetzt: teil
                        .gleichgesetzt()
                        .map(|(innen, g)| Gleichsetzung {
                            innen: innen.to_owned(),
                            aussen: GroesseName::neu(netz.name(g).unwrap_or("?")),
                        })
                        .collect(),
                    aussen_benutzt: benutzt_hier.into_iter().map(GroesseName::neu).collect(),
                    anschluesse,
                    symbol,
                    nachweise,
                    speicher: modell
                        .baustein(teil.baustein_id())
                        .is_some_and(wirknetz_kern::Baustein::speicher),
                },
                zeilen: z,
                bezug: Bezug::Teil(t),
                groesse: masse,
                vorgabe: crate::anordnung::Vorgabe::default(),
            },
        ));
    }
    for w in &el.werkzeuge {
        let z = w.zeilen.unwrap_or(ersatz);
        roh.push((
            z.erste,
            4,
            Roh {
                element: Ebenenelement::Werkzeug(w.info.clone()),
                zeilen: z,
                bezug: Bezug::Werkzeug(w.id),
                groesse: (protokoll::SYMBOL_KASTEN, protokoll::SYMBOL_KASTEN),
                vorgabe: crate::anordnung::Vorgabe::default(),
            },
        ));
    }
    // Reihenfolge des Texts; der Sortierschlüssel ist eindeutig genug, sort_by_key ist
    // stabil.
    roh.sort_by_key(|(zeile, art, _)| (*zeile, *art));
    let roh: Vec<Roh<E>> = roh.into_iter().map(|(_, _, r)| r).collect();
    let (verbindungen, kantenzeilen) = verbindungen(netz, &roh, &el.werkzeuge, &el.formeln);
    Gezeichnet {
        roh,
        verbindungen,
        kantenzeilen,
    }
}

/// Nachweise (Ungleichungen) im Baustein `id`, auch in seinen Teilen: Die Blöcke der
/// Beschreibung eines Bausteins enthalten die seiner Teile schon.
fn nachweise_im_baustein(modell: &Modell, id: wirknetz_kern::BausteinId) -> usize {
    modell.baustein(id).map_or(0, |b| {
        b.beschreibung()
            .bloecke()
            .iter()
            .filter(|(_, blk)| matches!(blk.inhalt(), Inhalt::Ungleichung { .. }))
            .count()
    })
}

/// Größen in Teilen, die Blöcke der Ebene direkt verwenden (etwa `links.p`), je Teil.
fn aussen_benutzt<E: Ebene>(
    netz: &Modell<E>,
    el: &Elemente<E>,
) -> HashMap<TeilId<E>, BTreeSet<String>> {
    let mut benutzt: HashMap<TeilId<E>, BTreeSet<String>> = HashMap::new();
    let zeilenbloecke = el
        .gruppen
        .iter()
        .filter_map(|g| netz.gruppe(*g))
        .flat_map(wirknetz_kern::gruppe::Gruppe::bloecke);
    for b in el
        .bloecke
        .iter()
        .copied()
        .chain(el.formeln.iter().map(|(b, _)| *b))
        .chain(zeilenbloecke)
    {
        let Some(block) = netz.block(b) else {
            continue;
        };
        for g in block.ports() {
            if let Some(t) = netz.herkunft(g).and_then(|h| h.pfad().first().copied())
                && let Some(n) = netz.name(g)
            {
                benutzt.entry(t).or_default().insert(n.to_owned());
            }
        }
    }
    benutzt
}

/// Eine Verbindung als zwei Knotennummern und ihre Art.
type Kantenschluessel = (usize, usize, Verbindungsart, Tabellenplaetze);
/// Die Plätze am ersten und am zweiten Ende einer Verbindung, wenn das Ende eine
/// Variantentabelle ist: Spalte `c` einer Tabelle mit `n` Spalten hat den Platz `c` für die
/// Linien zu denen, die die Spalte verwenden, und `n + c` für die Eingaben ihrer Formelzellen.
type Tabellenplaetze = (Option<usize>, Option<usize>);
/// Je Verbindung die Zeilen eines Blocks mit mehreren Zeilen am ersten Ende, die sie nennen.
type Kantenzeilen = BTreeMap<Kantenschluessel, BTreeSet<usize>>;

/// Die Verbindungen zwischen den Elementen `roh` der Ebene `netz`, als Nummern in `roh`.
#[expect(
    clippy::too_many_lines,
    reason = "eine Schleife je Art der Verbindung, nebeneinander lesbar"
)]
fn verbindungen<E: Ebene>(
    netz: &Modell<E>,
    roh: &[Roh<E>],
    werkzeuge: &[Werkzeugknoten<E>],
    formeln: &[(BlockId<E>, GroesseId<E>)],
) -> (BTreeSet<Kantenschluessel>, Kantenzeilen) {
    let mut werkzeug_nr: HashMap<wirknetz_kern::id::WerkzeugId<E>, usize> = HashMap::new();
    let mut groesse_nr: HashMap<GroesseId<E>, usize> = HashMap::new();
    let mut block_nr: HashMap<BlockId<E>, usize> = HashMap::new();
    let mut auswahl_nr: HashMap<AuswahlId<E>, usize> = HashMap::new();
    let mut teil_nr: HashMap<TeilId<E>, usize> = HashMap::new();
    // Die Zeile eines Blocks mit mehreren Zeilen: Nummer unter den Zeilen ihres Knotens.
    let mut zeile_nr: HashMap<BlockId<E>, usize> = HashMap::new();
    for (i, r) in roh.iter().enumerate() {
        match r.bezug {
            Bezug::Gruppe(g) => {
                if let Some(gruppe) = netz.gruppe(g) {
                    for (nr, b) in gruppe.bloecke().enumerate() {
                        block_nr.insert(b, i);
                        zeile_nr.insert(b, nr);
                    }
                }
            }
            Bezug::Groesse(g) => {
                groesse_nr.insert(g, i);
            }
            Bezug::Block(b) => {
                block_nr.insert(b, i);
            }
            Bezug::Auswahl(a) => {
                auswahl_nr.insert(a, i);
            }
            Bezug::Teil(t) => {
                teil_nr.insert(t, i);
            }
            Bezug::Werkzeug(w) => {
                werkzeug_nr.insert(w, i);
            }
        }
    }

    // Die Spaltengrößen einer Tabelle enden an deren Knoten, an der Zeile ihrer Spalte.
    let mut spalte_nr: HashMap<GroesseId<E>, (usize, usize)> = HashMap::new();
    for k in netz.kataloge() {
        if let Some(&i) = auswahl_nr.get(&k.auswahl()) {
            for (c, (g, _)) in k.spalten().iter().enumerate() {
                groesse_nr.insert(*g, i);
                spalte_nr.insert(*g, (i, c));
            }
        }
    }
    // Der Platz der Spalte `g` an ihrem Knoten `j`.
    let spaltenplatz =
        |g: GroesseId<E>, j: usize| spalte_nr.get(&g).filter(|(t, _)| *t == j).map(|&(_, c)| c);
    // Eine Größe der Ebene oder das Teil, in dem sie liegt.
    let ziel = |g: GroesseId<E>| -> Option<usize> {
        groesse_nr.get(&g).copied().or_else(|| {
            let aussen = netz.herkunft(g)?.pfad().first().copied()?;
            teil_nr.get(&aussen).copied()
        })
    };
    // Die Zeile einer Tabelle `a`, die der Block `b` mit seinen Fällen füllt: seine Spalte
    // oder sein Skizzenplatz.
    let wahlplatz = |b: BlockId<E>, a: AuswahlId<E>| -> Option<usize> {
        let katalog = netz.kataloge().iter().find(|k| k.auswahl() == a);
        let klen = katalog.map_or(0, |k| k.spalten().len());
        katalog
            .and_then(|k| k.spalten().iter().position(|(_, bl)| *bl == b))
            .or_else(|| {
                crate::text::zusatzspalten(netz, a)
                    .iter()
                    .position(
                        |z| matches!(z, crate::text::Zusatz::Platz(p) if p.bloecke().contains(&b)),
                    )
                    .map(|r| klen + r)
            })
    };
    let mut verbindungen = BTreeSet::new();
    let mut zeilen_je_kante: Kantenzeilen = BTreeMap::new();
    // Die Blöcke mit eigenem Knoten und die Formeln von Größen: deren Linien gehen von der
    // Größe aus, ohne die zu ihr selbst.
    let quellen = block_nr.iter().map(|(&b, &i)| (b, i, None)).chain(
        formeln
            .iter()
            .filter_map(|&(b, g)| Some((b, *groesse_nr.get(&g)?, Some(g)))),
    );
    // Die Verbindung zur Größe `g` mit Knoten `j`; eine Größe direkt in einem Teil
    // (`s1.n`): die Linie endet an ihrem Platz.
    let art_zu = |g: GroesseId<E>, j: usize| {
        let platz = match (&roh.get(j).map(|r| &r.element), netz.name(g)) {
            // Ein Glied eines Anschlusses mit Art (`r.n.v`): die Linie endet am Platz des
            // Anschlusses `n`.
            (
                Some(Ebenenelement::Teil {
                    name, anschluesse, ..
                }),
                Some(voll),
            ) => voll
                .strip_prefix(name.als_str())
                .and_then(|r| r.strip_prefix(protokoll::PFAD_TRENNER))
                .and_then(|r| match r.split_once(protokoll::PFAD_TRENNER) {
                    None => Some(r),
                    Some((vorn, _)) => anschluesse
                        .iter()
                        .any(|a| a.name == vorn && a.art.is_some())
                        .then_some(vorn),
                })
                .map(str::to_owned),
            _ => None,
        };
        platz.map_or(Verbindungsart::Port, |innen| Verbindungsart::Teilgroesse {
            innen,
        })
    };
    for (b, i, selbst) in quellen {
        let Some(block) = netz.block(b) else {
            continue;
        };
        for g in block.ports() {
            if Some(g) == selbst {
                continue;
            }
            let Some(j) = ziel(g) else {
                continue;
            };
            let kante = (i, j, art_zu(g, j), (None, spaltenplatz(g, j)));
            if let Some(&z) = zeile_nr.get(&b) {
                zeilen_je_kante.entry(kante.clone()).or_default().insert(z);
            }
            verbindungen.insert(kante);
        }
        for a in block.inhalt().auswahlen() {
            if let Some(&j) = auswahl_nr.get(&a) {
                let kante = (i, j, Verbindungsart::Wahl, (None, wahlplatz(b, a)));
                if let Some(&z) = zeile_nr.get(&b) {
                    zeilen_je_kante.entry(kante.clone()).or_default().insert(z);
                }
                verbindungen.insert(kante);
            }
        }
    }
    // Eine Laufgröße hängt an den Größen in ihren Grenzen (`domain t 0..t_end`), auch wenn
    // die Grenze eine Formel ist: Die Linie geht von der Laufgröße aus.
    for (_, lauf) in netz.laeufe().alle().iter() {
        let Some(&i) = groesse_nr.get(&lauf.groesse()) else {
            continue;
        };
        for g in lauf.grenzgroessen() {
            if let Some(j) = ziel(g).filter(|j| *j != i) {
                verbindungen.insert((i, j, art_zu(g, j), (None, spaltenplatz(g, j))));
            }
        }
    }
    for k in netz.kataloge() {
        let Some(&i) = auswahl_nr.get(&k.auswahl()) else {
            continue;
        };
        let n = k.spalten().len() + crate::text::zusatzspalten(netz, k.auswahl()).len();
        for (c, (g, _)) in k.spalten().iter().enumerate() {
            if let Some(j) = ziel(*g).filter(|j| *j != i) {
                verbindungen.insert((i, j, Verbindungsart::Spalte, (Some(c), None)));
            }
        }
        // Die Größen in den Formeln der Zellen: Die Tabelle verwendet sie, je Spalte an
        // der linken Seite ihrer Zeile.
        let spalten: Vec<GroesseId<E>> = k.spalten().iter().map(|(g, _)| *g).collect();
        let mut je_spalte: BTreeSet<GroesseId<E>> = BTreeSet::new();
        for (c, gelesen) in netz.spaltengroessen_gelesen(k.auswahl()).iter().enumerate() {
            for &g in gelesen {
                je_spalte.insert(g);
                if let Some(j) = ziel(g).filter(|j| *j != i) {
                    verbindungen.insert((i, j, art_zu(g, j), (Some(n + c), spaltenplatz(g, j))));
                }
            }
        }
        for g in netz.zeilengroessen(k.auswahl()).into_iter().flatten() {
            if spalten.contains(&g) || je_spalte.contains(&g) {
                continue;
            }
            if let Some(j) = ziel(g).filter(|j| *j != i) {
                verbindungen.insert((i, j, art_zu(g, j), (None, spaltenplatz(g, j))));
            }
        }
    }
    // Eine Tabelle als Spalte einer anderen: Die äußere wählt die Zeile der inneren.
    for kette in netz.ketten() {
        if let (Some(&i), Some(&j)) = (
            auswahl_nr.get(&kette.aussen()),
            auswahl_nr.get(&kette.innen()),
        ) {
            let klen = netz
                .kataloge()
                .iter()
                .find(|k| k.auswahl() == kette.aussen())
                .map_or(0, |k| k.spalten().len());
            let zeile = crate::text::zusatzspalten(netz, kette.aussen())
                .iter()
                .position(
                    |z| matches!(z, crate::text::Zusatz::Kette(k, _) if k.innen() == kette.innen()),
                )
                .map(|r| klen + r);
            verbindungen.insert((i, j, Verbindungsart::Wahl, (zeile, None)));
        }
    }
    // Ein Skizzenplatz wählt je Zeile eine Skizze: eine Linie von seiner Zeile zu jeder.
    for (&a, &i) in &auswahl_nr {
        let klen = netz
            .kataloge()
            .iter()
            .find(|k| k.auswahl() == a)
            .map_or(0, |k| k.spalten().len());
        for (r, z) in crate::text::zusatzspalten(netz, a).iter().enumerate() {
            let crate::text::Zusatz::Platz(p) = z else {
                continue;
            };
            let namen: BTreeSet<&str> = p.skizzen().iter().map(String::as_str).collect();
            for w in werkzeuge
                .iter()
                .filter(|w| namen.contains(w.info.name.as_str()))
            {
                if let Some(&j) = werkzeug_nr.get(&w.id) {
                    verbindungen.insert((i, j, Verbindungsart::Wahl, (Some(klen + r), None)));
                }
            }
        }
    }
    for (&t, &i) in &teil_nr {
        let Some(teil) = netz.teil(t) else {
            continue;
        };
        // Ein Anschluss mit Art: eine Linie je Anschluss zu dem, an dem er hängt, statt
        // einer je Glied.
        let buendel = teilbuendel(netz, t, teil);
        let ist_glied = |innen: &str| {
            innen
                .split_once(protokoll::PFAD_TRENNER)
                .is_some_and(|(vorn, _)| buendel.iter().any(|(n, _)| n == vorn))
        };
        for (name, b) in &buendel {
            let Some(an) = b.an().and_then(|an| netz.buendel_namens(an)) else {
                continue;
            };
            let j = match an.teil() {
                Some(t2) => teil_nr.get(&t2).copied(),
                None => an
                    .glieder()
                    .first()
                    .and_then(|g| groesse_nr.get(g).copied()),
            };
            if let Some(j) = j.filter(|j| *j != i) {
                verbindungen.insert((
                    i,
                    j,
                    Verbindungsart::Uebergabe {
                        innen: name.clone(),
                    },
                    (None, None),
                ));
            }
        }
        for (innen, g) in teil.gleichgesetzt() {
            if ist_glied(innen) {
                continue;
            }
            if let Some(j) = ziel(g).filter(|j| *j != i) {
                verbindungen.insert((
                    i,
                    j,
                    Verbindungsart::Uebergabe {
                        innen: innen.to_owned(),
                    },
                    (None, spaltenplatz(g, j)),
                ));
            }
        }
        for (innen, a) in teil.gleichgesetzte_wahlen() {
            if let Some(&j) = auswahl_nr.get(&a) {
                verbindungen.insert((
                    i,
                    j,
                    Verbindungsart::Uebergabe {
                        innen: innen.to_owned(),
                    },
                    (None, None),
                ));
            }
        }
    }
    // Ein Werkzeug ist an die Größen gebunden, die seine Maße nennen; Blöcke nutzen seine
    // Ergebnisse.
    for w in werkzeuge {
        let Some(&i) = werkzeug_nr.get(&w.id) else {
            continue;
        };
        for &g in &w.gebunden {
            if let Some(j) = ziel(g) {
                verbindungen.insert((i, j, Verbindungsart::Port, (None, spaltenplatz(g, j))));
            }
        }
        for b in &w.nutzer {
            // Ein Block der Kurzform nutzt es über seine Größe.
            let knoten = block_nr.get(b).copied().or_else(|| {
                let (_, g) = formeln.iter().find(|(f, _)| f == b)?;
                groesse_nr.get(g).copied()
            });
            if let Some(j) = knoten {
                if let Some(&z) = zeile_nr.get(b) {
                    zeilen_je_kante
                        .entry((j, i, Verbindungsart::Port, (None, None)))
                        .or_default()
                        .insert(z);
                }
                verbindungen.insert((j, i, Verbindungsart::Port, (None, None)));
            }
        }
    }
    (verbindungen, zeilen_je_kante)
}

fn schneidet(a: &Kasten, b: &Kasten) -> bool {
    a.x < b.x + b.breite && b.x < a.x + a.breite && a.y < b.y + b.hoehe && b.y < a.y + a.hoehe
}

/// Die gerechnete Lage einer Ebene: Kästen in der Reihenfolge der Elemente, Größe.
pub(crate) struct Gelegt {
    kaesten: Vec<Kasten>,
    /// Je Verbindung (in der Reihenfolge von [`verbindungen`]) die Zwischenpunkte.
    wege: Vec<Vec<protokoll::Wegpunkt>>,
    /// Knotenpunkte gebündelter Stränge.
    abzweige: Vec<protokoll::Abzweig>,
    /// Je Element die Plätze am Rand (nur bei Teilen).
    plaetze: Vec<Vec<protokoll::Platzlage>>,
    /// Je Element die Drehung seines Symbols.
    drehungen: Vec<protokoll::Drehung>,
    breite: f64,
    hoehe: f64,
}

/// Die gemerkten Lagen der Ebenen eines Modells.
#[derive(Default)]
pub(crate) struct Lagen(Mutex<HashMap<Lagenschluessel, Arc<Gelegt>>>);

/// Die Ebene und welche Blöcke mit mehreren Zeilen eingeklappt sind: Beides bestimmt die Lage.
type Lagenschluessel = (Ebenenwahl, Vec<String>);

impl Lagen {
    /// Die Lage der Ebene, gemerkt oder mit `rechne` gerechnet und gemerkt. Gerechnet wird
    /// ohne Sperre; rechnen zwei Anfragen zugleich, gilt die zuerst gemerkte.
    fn hole(
        &self,
        ebene: &Ebenenwahl,
        eingeklappt: &[String],
        rechne: impl FnOnce() -> Gelegt,
    ) -> Arc<Gelegt> {
        let schluessel = (ebene.clone(), eingeklappt.to_vec());
        let gemerkt = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&schluessel)
            .cloned();
        if let Some(g) = gemerkt {
            return g;
        }
        let neu = Arc::new(rechne());
        Arc::clone(
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(schluessel)
                .or_insert(neu),
        )
    }
}

/// Lage einer ganzen Ebene: Kästen ohne Überdeckung und die Wege der Verbindungen
/// ([`crate::anordnung`]).
#[expect(
    clippy::too_many_lines,
    reason = "Formen der Elemente und Enden der Verbindungen hängen an denselben Nummern"
)]
fn lege_ebene<E: Ebene>(roh: &[Roh<E>], verbindungen: &BTreeSet<Kantenschluessel>) -> Gelegt {
    use crate::anordnung::{Ende, Form, Kante, Knoten, Platzform, Teilform};
    let knoten: Vec<Knoten> = roh
        .iter()
        .map(|r| {
            let form = match &r.element {
                Ebenenelement::Block(_) => Form::Block,
                Ebenenelement::Teil {
                    anschluesse,
                    symbol,
                    baustein,
                    ..
                } => Form::Teil(Teilform {
                    symbol: symbol.is_some(),
                    baustein: baustein.als_str().to_owned(),
                    tabelle: false,
                    plaetze: anschluesse
                        .iter()
                        .map(|a| Platzform {
                            symbolort: a.symbolort.filter(|_| symbol.is_some()),
                            namenszone: if symbol.is_some() {
                                crate::anordnung::namenszone(&a.name)
                            } else {
                                0.0
                            },
                            fest_dy: None,
                        })
                        .collect(),
                }),
                // Eine Variantentabelle: ein Platz je Spalte (für die Linien dorthin) und je
                // Spalte einer für die Eingaben ihrer Formelzellen, auf der Höhe der Zeile.
                Ebenenelement::Auswahl(a) if a.katalog.is_some() || !a.weitere.is_empty() => {
                    let n = a.katalog.as_ref().map_or(0, |k| k.spalten.len()) + a.weitere.len();
                    Form::Teil(Teilform {
                        symbol: false,
                        baustein: String::new(),
                        tabelle: true,
                        plaetze: (0..2 * n)
                            .map(|p| Platzform {
                                symbolort: None,
                                namenszone: 0.0,
                                fest_dy: Some(protokoll::spaltenzeile_dy(p % n)),
                            })
                            .collect(),
                    })
                }
                Ebenenelement::Groesse(_)
                | Ebenenelement::Auswahl(_)
                | Ebenenelement::Werkzeug(_) => Form::Kasten,
            };
            Knoten {
                breite: r.groesse.0,
                hoehe: r.groesse.1,
                form,
                platz: r.vorgabe.platz,
                drehung: r.vorgabe.drehung,
            }
        })
        .collect();
    // Eine Größe oder Auswahl teilt sich ihren Stift mit allen, die sie verwenden; ein
    // Teil nur an seinen Plätzen.
    let teilt = |i: usize| {
        matches!(
            roh.get(i).map(|r| &r.element),
            Some(
                Ebenenelement::Groesse(_) | Ebenenelement::Auswahl(_) | Ebenenelement::Werkzeug(_)
            )
        )
    };
    let kanten: Vec<Kante> = verbindungen
        .iter()
        .map(|(a, b, art, tabelle)| {
            let (pa, pb) = match art {
                Verbindungsart::Uebergabe { innen } => (
                    platz_nr(roh, *a, innen),
                    uebergabe_am_teil(roh, *a, *b, innen),
                ),
                Verbindungsart::Teilgroesse { innen } => (None, platz_nr(roh, *b, innen)),
                Verbindungsart::Port | Verbindungsart::Wahl | Verbindungsart::Spalte => *tabelle,
            };
            Kante {
                a: Ende {
                    knoten: *a,
                    platz: pa,
                    geteilt: matches!(art, Verbindungsart::Uebergabe { .. }) && teilt(*a),
                },
                b: Ende {
                    knoten: *b,
                    platz: pb,
                    geteilt: teilt(*b),
                },
                uebergabe: matches!(art, Verbindungsart::Uebergabe { .. }),
            }
        })
        .collect();
    let a = crate::anordnung::ordne(&knoten, &kanten);
    let abzweige = a
        .abzweige
        .iter()
        .map(|k| protokoll::Abzweig {
            ort: k.ort,
            art: if k.uebergabe {
                protokoll::Abzweigart::Uebergabe
            } else {
                protokoll::Abzweigart::Kante
            },
        })
        .collect();
    Gelegt {
        kaesten: a.kaesten,
        wege: a.wege,
        abzweige,
        plaetze: a.plaetze,
        drehungen: a.drehungen,
        breite: a.breite,
        hoehe: a.hoehe,
    }
}

/// Name des Platzes `innen` eines Teils als Nummer in seinen Anschlüssen.
fn platz_nr<E: Ebene>(roh: &[Roh<E>], teil: usize, innen: &str) -> Option<usize> {
    match &roh.get(teil)?.element {
        Ebenenelement::Teil { anschluesse, .. } => anschluesse.iter().position(|a| a.name == innen),
        _ => None,
    }
}

/// Bei einer Übergabe vom Teil `a` (Platz `innen`) an einen Pfad in das Teil `b`
/// (`n = s1.n`): der Platz an `b`.
fn uebergabe_am_teil<E: Ebene>(roh: &[Roh<E>], a: usize, b: usize, innen: &str) -> Option<usize> {
    let Ebenenelement::Teil { anschluesse, .. } = &roh.get(a)?.element else {
        return None;
    };
    let aussen = anschluesse
        .iter()
        .find(|p| p.name == innen)?
        .aussen
        .clone()?;
    let Ebenenelement::Teil { name, .. } = &roh.get(b)?.element else {
        return None;
    };
    let rest = aussen
        .als_str()
        .strip_prefix(name.als_str())?
        .strip_prefix(protokoll::PFAD_TRENNER)?
        .to_owned();
    platz_nr(roh, b, &rest)
}

/// Ein Element in der Schreibweise der Adresse (`element=`): `art:name`.
pub(crate) fn adresswert(e: &Ebenenelement) -> String {
    match e {
        Ebenenelement::Groesse(g) => format!("groesse:{}", g.name),
        Ebenenelement::Block(b) => format!("block:{}", b.name),
        Ebenenelement::Auswahl(a) => format!("auswahl:{}", a.name),
        Ebenenelement::Teil { name, .. } => format!("teil:{name}"),
        Ebenenelement::Werkzeug(w) => format!("werkzeug:{}", w.name),
    }
}

/// Lage oder Zahlen, dazu die Nummer im Bild je Element im Fenster. Die Lage der ganzen
/// Ebene kommt aus `lagen` oder wird dort gemerkt.
#[expect(
    clippy::too_many_lines,
    reason = "Fenster, Knoten, Verbindungen und Stummel hängen an denselben Nummern"
)]
fn inhalt<E: Ebene>(
    gezeichnet: Gezeichnet<E>,
    fenster: Option<&Kasten>,
    um: Option<&str>,
    lagen: &Lagen,
    ebene: &Ebenenwahl,
    eingeklappt: &[String],
    grenze: usize,
) -> (Ebeneninhalt, Vec<(Bezug<E>, KnotenNr)>) {
    let Gezeichnet {
        roh,
        verbindungen,
        kantenzeilen,
    } = gezeichnet;
    let gelegt = lagen.hole(ebene, eingeklappt, || lege_ebene(&roh, &verbindungen));
    // Fenster um ein Element: dieselbe Größe, mittig um seinen Kasten, in der Lage.
    let gelegt_fenster = fenster.map(|f| {
        let ziel = um.and_then(|u| {
            roh.iter()
                .position(|r| adresswert(&r.element) == u)
                .and_then(|i| gelegt.kaesten.get(i))
        });
        ziel.map_or(*f, |k| Kasten {
            x: (k.x + k.breite / 2.0 - f.breite / 2.0)
                .min(gelegt.breite - f.breite)
                .max(0.0),
            y: (k.y + k.hoehe / 2.0 - f.hoehe / 2.0)
                .min(gelegt.hoehe - f.hoehe)
                .max(0.0),
            breite: f.breite,
            hoehe: f.hoehe,
        })
    });
    let fenster = gelegt_fenster.as_ref();
    let drin: Vec<bool> = gelegt
        .kaesten
        .iter()
        .map(|k| fenster.is_none_or(|f| schneidet(k, f)))
        .collect();
    let ist_drin = |i: usize| drin.get(i) == Some(&true);
    let zahl = drin.iter().filter(|d| **d).count();
    if zahl > grenze {
        let kanten = verbindungen
            .iter()
            .filter(|(a, b, ..)| ist_drin(*a) && ist_drin(*b))
            .count();
        return (
            Ebeneninhalt::ZuGross {
                elemente: zahl,
                verbindungen: kanten,
                grenze,
                breite: gelegt.breite,
                hoehe: gelegt.hoehe,
            },
            Vec::new(),
        );
    }
    let mut nr: Vec<Option<KnotenNr>> = Vec::with_capacity(roh.len());
    let mut knoten = Vec::with_capacity(zahl);
    let mut bezuege = Vec::with_capacity(zahl);
    for (i, r) in roh.into_iter().enumerate() {
        let Some(kasten) = gelegt.kaesten.get(i).filter(|_| ist_drin(i)) else {
            nr.push(None);
            continue;
        };
        let k = KnotenNr::aus_stelle(knoten.len());
        nr.push(k);
        if let Some(k) = k {
            bezuege.push((r.bezug, k));
        }
        knoten.push(Ebenenknoten {
            element: r.element,
            kasten: *kasten,
            zeilen: r.zeilen,
            plaetze: gelegt.plaetze.get(i).cloned().unwrap_or_default(),
            drehung: gelegt.drehungen.get(i).copied().unwrap_or_default(),
            platz_fest: r.vorgabe.platz.is_some(),
            drehung_fest: r.vorgabe.drehung.is_some(),
        });
    }
    let nummer = |i: usize| nr.get(i).copied().flatten();
    let mut innen = Vec::new();
    let mut stummel = Vec::new();
    for (i, (a, b, art, tabelle)) in verbindungen.into_iter().enumerate() {
        let schluessel = Some((a, b, art.clone(), tabelle));
        match (nummer(a), nummer(b)) {
            (Some(a), Some(b)) => innen.push(Verbindung {
                a,
                b,
                zeilen: schluessel
                    .and_then(|k| kantenzeilen.get(&k))
                    .map(|z| z.iter().copied().collect())
                    .unwrap_or_default(),
                art,
                weg: gelegt.wege.get(i).cloned().unwrap_or_default(),
            }),
            (Some(k), None) | (None, Some(k)) => {
                let (aussen, innen_ist_a) = if nummer(a).is_some() {
                    (b, true)
                } else {
                    (a, false)
                };
                if let Some(kasten) = gelegt.kaesten.get(aussen) {
                    stummel.push(Stummel {
                        innen: k,
                        aussen: *kasten,
                        art,
                        innen_ist_a,
                    });
                }
            }
            (None, None) => {}
        }
    }
    (
        Ebeneninhalt::Lage(Ebenenlage {
            breite: gelegt.breite,
            hoehe: gelegt.hoehe,
            knoten,
            verbindungen: innen,
            stummel,
            ausserhalb: drin.iter().filter(|d| !**d).count(),
            fenster: gelegt_fenster,
            abzweige: gelegt
                .abzweige
                .iter()
                .filter(|a| {
                    fenster.is_none_or(|f| {
                        (f.x..=f.x + f.breite).contains(&a.ort.x)
                            && (f.y..=f.y + f.hoehe).contains(&a.ort.y)
                    })
                })
                .copied()
                .collect(),
        }),
        bezuege,
    )
}

/// Inhalt der Ebene `netz` mit den Elementen `el`: ohne Lage, wenn sie mehr als
/// [`GRENZE_EBENE`] Elemente hat, sonst mit der gemerkten oder neu gerechneten Lage.
#[expect(
    clippy::too_many_arguments,
    reason = "ein Aufruf je Ebene; die Teile gehören zusammen"
)]
fn zeichne_ebene<E: Ebene>(
    netz: &Modell<E>,
    el: &Elemente<E>,
    modell: &Modell,
    ersatz: Zeilen,
    anfrage: &EbenenAnfrage,
    lagen: &Lagen,
    grenze: usize,
    metadaten: Option<&wirknetz_kern::metadaten::Metadaten>,
) -> (Ebeneninhalt, Vec<(Bezug<E>, KnotenNr)>) {
    let elemente = el.groessen.len()
        + el.bloecke.len()
        + el.gruppen.len()
        + el.auswahlen.len()
        + el.teile.len()
        + el.werkzeuge.len();
    if elemente > GRENZE_EBENE {
        return (
            Ebeneninhalt::EbeneZuGross {
                elemente,
                grenze: GRENZE_EBENE,
            },
            Vec::new(),
        );
    }
    let mut eingeklappt = anfrage.eingeklappt.clone();
    eingeklappt.sort();
    eingeklappt.dedup();
    let mut gezeichnet = zeichne(netz, el, modell, ersatz, &eingeklappt);
    if let Some(md) = metadaten {
        for r in &mut gezeichnet.roh {
            if let Some(k) = md.an_zeile(r.zeilen.erste) {
                r.vorgabe = vorgabe_aus(&k.anhang);
            }
        }
    }
    inhalt(
        gezeichnet,
        anfrage.fenster.as_ref(),
        anfrage.um.as_deref(),
        lagen,
        &anfrage.ebene,
        &eingeklappt,
        grenze,
    )
}

/// Platz und Drehung aus dem Anhang einer Zeile. `rotate` oder `mirror` allein gelten; was
/// fehlt, ist 0 Grad und nicht gespiegelt.
fn vorgabe_aus(a: &wirknetz_kern::metadaten::Anhang) -> crate::anordnung::Vorgabe {
    use wirknetz_kern::metadaten::Spiegelung;
    let dreh = a.drehung();
    let spiegel = a.spiegelung();
    let drehung = (dreh.is_some() || spiegel.is_some()).then(|| {
        let viertel = dreh.map_or(0, |d| u8::try_from(d.grad() / 90).unwrap_or(0));
        protokoll::Drehung::neu(viertel, spiegel == Some(Spiegelung::Ja))
    });
    #[expect(
        clippy::cast_precision_loss,
        reason = "Plätze sind kleine ganze Zahlen"
    )]
    let platz = a.platz.map(|p| (p.x as f64, p.y as f64));
    crate::anordnung::Vorgabe { platz, drehung }
}

/// Rolle und Wert eines Elements mit Namen im Modell, aus Frage und Antwort.
struct Werte<'a> {
    bekannt: HashMap<&'a str, &'a str>,
    gesucht: HashMap<&'a str, Option<f64>>,
    nachweise: HashMap<&'a str, Option<protokoll::Zustand>>,
    /// Auslastung der bewerteten Nachweise ohne Größe mit Vorzeichen.
    auslastung: HashMap<&'a str, f64>,
    /// Namen der Größen und Blöcke im Ausschnitt (im Modell), mit dem Wert, den eine Größe
    /// beim Lösen bekam.
    ausschnitt: HashMap<String, Option<f64>>,
}

impl<'a> Werte<'a> {
    fn neu(
        frage: &'a protokoll::Frage,
        antwort: Option<&'a protokoll::Antwort>,
        ausschnitt: HashMap<String, Option<f64>>,
    ) -> Self {
        let mut bekannt = HashMap::new();
        let mut gesucht = HashMap::new();
        for e in &frage.groessen {
            match &e.rolle {
                Rolle::Bekannt(w) => {
                    bekannt.insert(e.groesse.als_str(), w.as_str());
                }
                Rolle::Gesucht => {
                    gesucht.insert(e.groesse.als_str(), None);
                }
                Rolle::Frei => {}
            }
        }
        let mut nachweise: HashMap<&'a str, Option<protokoll::Zustand>> = frage
            .nachweise
            .iter()
            .map(|n| (n.als_str(), None))
            .collect();
        let mut auslastung = HashMap::new();
        if let Some(antwort) = antwort {
            for r in &antwort.ergebnisse {
                gesucht.insert(r.gesucht().als_str(), r.mit_zahl().map(|e| e.wert));
            }
            for n in antwort
                .nachweise
                .iter()
                .filter(|n| matches!(n.block, protokoll::Blockkennung::Modell(_)))
            {
                let zustand = match &n.stand {
                    protokoll::NachweisStand::Bewertet(b) => Some(b.zustand()),
                    protokoll::NachweisStand::NichtBewertbar { .. } => None,
                };
                if let protokoll::NachweisStand::Bewertet(protokoll::Bewertung::Auslastung(r)) =
                    &n.stand
                {
                    auslastung.insert(n.block.name().als_str(), r.auslastung);
                }
                nachweise.insert(n.block.name().als_str(), zustand);
            }
        }
        Self {
            bekannt,
            gesucht,
            nachweise,
            auslastung,
            ausschnitt,
        }
    }

    /// Die Nachweise der Frage, deren Name mit `vorne` beginnt, zusammengefasst; `None`,
    /// wenn keiner.
    fn nachweise_unter(&self, vorne: &str) -> Option<protokoll::Teilnachweise> {
        let mut t = protokoll::Teilnachweise {
            anzahl: 0,
            verletzt: 0,
            hoechste: None,
            massgebend: String::new(),
        };
        for (name, zustand) in &self.nachweise {
            if !name.starts_with(vorne) {
                continue;
            }
            t.anzahl += 1;
            if *zustand == Some(protokoll::Zustand::Verletzt) {
                t.verletzt += 1;
            }
            if let Some(&a) = self.auslastung.get(name)
                && t.hoechste.is_none_or(|h| a > h)
            {
                t.hoechste = Some(a);
                name.strip_prefix(vorne)
                    .unwrap_or(name)
                    .clone_into(&mut t.massgebend);
            }
        }
        (t.anzahl > 0).then_some(t)
    }

    fn groesse(&self, name: &str) -> Option<Elementwert> {
        if let Some(w) = self.bekannt.get(name) {
            return Some(Elementwert::Bekannt {
                wert: (*w).to_owned(),
            });
        }
        self.gesucht
            .get(name)
            .map(|w| Elementwert::Gesucht { wert: *w })
            .or_else(|| {
                self.ausschnitt.get(name).map(|w| match w {
                    Some(wert) => Elementwert::Zwischen { wert: *wert },
                    None => Elementwert::ImAusschnitt,
                })
            })
    }

    fn block(&self, name: &str) -> Option<Elementwert> {
        self.nachweise
            .get(name)
            .map(|z| Elementwert::Nachweis {
                zustand: *z,
                auslastung: self.auslastung.get(name).copied(),
            })
            .or_else(|| {
                self.ausschnitt
                    .contains_key(name)
                    .then_some(Elementwert::ImAusschnitt)
            })
    }
}

/// Werte einer Verwendung: `groesse` und `block` übersetzen Kennungen der Ebene ins Modell.
fn verwendungswerte<E: Ebene>(
    pfad: TeilPfad,
    modell: &Modell,
    bezuege: &[(Bezug<E>, KnotenNr)],
    werte: &Werte<'_>,
    groesse: impl Fn(GroesseId<E>) -> Option<GroesseId>,
    block: impl Fn(BlockId<E>) -> Option<BlockId>,
    zeilen: impl Fn(GruppenId<E>) -> Vec<BlockId<E>>,
) -> Verwendungswerte {
    let mut zeilenwerte = Vec::new();
    for (bezug, nr) in bezuege {
        if let Bezug::Gruppe(g) = bezug {
            for (z, b) in zeilen(*g).into_iter().enumerate() {
                if let Some(w) = block(b)
                    .and_then(|b| modell.block(b))
                    .and_then(|b| werte.block(b.name()))
                {
                    zeilenwerte.push((*nr, z, w));
                }
            }
        }
    }
    let werte = bezuege
        .iter()
        .filter_map(|(bezug, nr)| {
            let wert = match *bezug {
                Bezug::Groesse(g) => werte.groesse(modell.name(groesse(g)?)?),
                Bezug::Block(b) => werte.block(modell.block(block(b)?)?.name()),
                Bezug::Gruppe(_) | Bezug::Auswahl(_) | Bezug::Teil(_) | Bezug::Werkzeug(_) => None,
            }?;
            Some((*nr, wert))
        })
        .collect();
    Verwendungswerte {
        pfad,
        werte,
        zeilenwerte,
        in_teilen: Vec::new(),
        nachweise_in_teilen: Vec::new(),
    }
}

/// Die Nachweise der Frage in jedem Teil der Ebene, für die Verwendung `pfad`.
fn nachweise_in_teilen(
    inhalt: &Ebeneninhalt,
    pfad: &TeilPfad,
    werte: &Werte<'_>,
) -> Vec<(protokoll::TeilName, protokoll::Teilnachweise)> {
    let Ebeneninhalt::Lage(l) = inhalt else {
        return Vec::new();
    };
    l.knoten
        .iter()
        .filter_map(|k| match &k.element {
            Ebenenelement::Teil { name, .. } => {
                let vorne = if pfad.als_str().is_empty() {
                    format!("{}{}", name.als_str(), protokoll::PFAD_TRENNER)
                } else {
                    format!(
                        "{pfad}{t}{}{t}",
                        name.als_str(),
                        t = protokoll::PFAD_TRENNER
                    )
                };
                werte.nachweise_unter(&vorne).map(|n| (name.clone(), n))
            }
            _ => None,
        })
        .collect()
}

/// Werte der Größen in Teilen, die Blöcke der Ebene verwenden, an Plätzen und in Symbolen
/// stehen oder die die Frage nennt, für die Verwendung `pfad`.
fn in_teilen(
    modell: &Modell,
    inhalt: &Ebeneninhalt,
    pfad: &TeilPfad,
    werte: &Werte<'_>,
) -> Vec<(GroesseName, Elementwert, String)> {
    let Ebeneninhalt::Lage(l) = inhalt else {
        return Vec::new();
    };
    // Von außen benutzte Größen, dazu die Anschlüsse (Werte an den Plätzen) und die Größen,
    // die ein Text des Symbols nennt (`{x}`), jede einmal; mit dem Namen, unter dem die Frage
    // sie kennt: Ein übergebener Anschluss ist dieselbe Größe wie die der Ebene.
    let mut namen: Vec<(GroesseName, String)> = Vec::new();
    for k in &l.knoten {
        let Ebenenelement::Teil {
            name,
            aussen_benutzt,
            anschluesse,
            symbol,
            ..
        } = &k.element
        else {
            continue;
        };
        let im_symbol = symbol.iter().flat_map(|s| &s.formen).flat_map(|f| match f {
            protokoll::Symbolform::Text { stuecke, .. } => stuecke
                .iter()
                .filter_map(|s| match s {
                    protokoll::Symboltextstueck::Groesse(g) => Some(g.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        });
        let innen = anschluesse.iter().map(|a| a.name.as_str()).chain(im_symbol);
        let neu = aussen_benutzt
            .iter()
            .map(|n| (n.clone(), n.to_string()))
            .chain(innen.map(|i| {
                let voll = format!("{}{}{i}", name.als_str(), protokoll::PFAD_TRENNER);
                let frage = anschluesse
                    .iter()
                    .find(|a| a.name == i)
                    .and_then(|a| a.aussen.as_ref())
                    .map_or_else(|| voll.clone(), ToString::to_string);
                (GroesseName::neu(voll), frage)
            }));
        // Dazu jede Größe im Teil (in allen Tiefen), die die Frage nennt: Das Bild zeigt ihre
        // Rolle am Teil.
        let vorne_hier = format!("{}{}", name.als_str(), protokoll::PFAD_TRENNER);
        let vorne = if pfad.als_str().is_empty() {
            vorne_hier.clone()
        } else {
            format!("{pfad}{}{vorne_hier}", protokoll::PFAD_TRENNER)
        };
        let mut genannt: Vec<&str> = werte
            .bekannt
            .keys()
            .chain(werte.gesucht.keys())
            .filter_map(|g| g.strip_prefix(vorne.as_str()))
            .collect();
        genannt.sort_unstable();
        let neu = neu.chain(genannt.into_iter().map(|i| {
            let hier = format!("{vorne_hier}{i}");
            (GroesseName::neu(hier.clone()), hier)
        }));
        for n in neu {
            if !namen.iter().any(|(m, _)| *m == n.0) {
                namen.push(n);
            }
        }
    }
    namen
        .into_iter()
        .filter_map(|(n, frage)| {
            let voll = if pfad.als_str().is_empty() {
                frage
            } else {
                format!("{pfad}{}{frage}", protokoll::PFAD_TRENNER)
            };
            let einheit = modell
                .groesse_id(&voll)
                .and_then(|id| crate::text::groesse_info(modell, id))
                .map(|i| i.einheit)
                .unwrap_or_default();
            werte.groesse(&voll).map(|w| (n, w, einheit))
        })
        .collect()
}

/// Werte jeder Verwendung eines Bausteins, in der Reihenfolge der Verwendungen.
fn bausteinwerte(
    modell: &Modell,
    baustein: &Baustein,
    bezuege: &[(Bezug<wirknetz_kern::Bausteinebene>, KnotenNr)],
    werte: &Werte<'_>,
) -> Vec<Verwendungswerte> {
    baustein
        .verwendungen()
        .iter()
        .map(|&t| {
            verwendungswerte(
                teil_pfad(modell, t),
                modell,
                bezuege,
                werte,
                |g| modell.groesse_im_teil(t, g),
                |b| modell.block_im_teil(t, b),
                // Gruppen im Baustein kennen die Nachweise der Frage nicht einzeln.
                |_| Vec::new(),
            )
        })
        .collect()
}

/// Bilanz einer Ebene für das Protokoll.
fn bilanz<E: Ebene>(f: &wirknetz_kern::modell::Freiheiten<E>) -> protokoll::Bilanz {
    protokoll::Bilanz {
        groessen: f.groessen_gesamt(),
        gleichungen: f.gleichungen_gesamt(),
        nachweise: f.nachweise,
        vorzugeben: f.vorzugeben(),
    }
}

/// Die Hinweise vom Bauen einer Ebene (`None`: oberste) aus den Meldungen der Datei.
fn bauzustand(
    meldungen: &[protokoll::Meldung],
    baustein: Option<&str>,
    bilanz: impl Into<Option<protokoll::Bilanz>>,
) -> protokoll::Bauzustand {
    let mut z = protokoll::Bauzustand {
        bilanz: bilanz.into(),
        ..protokoll::Bauzustand::default()
    };
    for b in meldungen.iter().filter_map(|m| m.bau.as_ref()) {
        if b.baustein.as_deref() != baustein {
            continue;
        }
        let Some(name) = b.element.strip_prefix("groesse:") else {
            continue;
        };
        match &b.art {
            protokoll::Bauhinweisart::GroesseOhneVerwendung => {
                z.ohne_verwendung.push(name.to_owned());
            }
            protokoll::Bauhinweisart::GroesseInEinemBlock {
                katalog: Some(k), ..
            } => {
                z.nur_aus_katalog.push((name.to_owned(), k.clone()));
            }
            protokoll::Bauhinweisart::GroesseInEinemBlock { block, .. } => {
                z.in_einem_block.push((name.to_owned(), block.clone()));
            }
            protokoll::Bauhinweisart::BausteinOhneVerwendung
            | protokoll::Bauhinweisart::BeschreibungFehlt => {}
        }
    }
    z
}

impl Bestand {
    /// Bild einer Ebene (M18 A5): Elemente, Verbindungen und Lage ohne Frage, auf dem
    /// letzten fehlerfreien Stand der Datei; mit Frage dazu die Werte je Verwendung.
    ///
    /// # Errors
    /// Unbekannte Datei, Datei ohne guten Stand, unbekannter Baustein.
    pub fn ebene(&self, anfrage: &EbenenAnfrage) -> Result<Ebenenbild, EbenenFehler> {
        self.ebene_bis(anfrage, GRENZE_BILD)
    }

    /// Wie [`Bestand::ebene`], aber ohne die Grenze [`GRENZE_BILD`] für Elemente im
    /// Fenster (die gilt nur für die Übertragung zur App): bis [`GRENZE_EBENE`]
    /// Elemente kommt die ganze Lage. Für Oberflächen im selben Prozess, die selbst nur
    /// zeichnen, was im Blickfeld liegt.
    ///
    /// # Errors
    /// Wie [`Bestand::ebene`].
    pub fn ebene_ganz(&self, anfrage: &EbenenAnfrage) -> Result<Ebenenbild, EbenenFehler> {
        self.ebene_bis(anfrage, GRENZE_EBENE)
    }

    /// Bild einer Ebene mit höchstens `grenze` Elementen im Fenster.
    #[expect(
        clippy::too_many_lines,
        reason = "zwei Fälle: oberste Ebene und Baustein"
    )]
    fn ebene_bis(
        &self,
        anfrage: &EbenenAnfrage,
        grenze: usize,
    ) -> Result<Ebenenbild, EbenenFehler> {
        let datei =
            self.dateien
                .get(&anfrage.datei)
                .ok_or_else(|| EbenenFehler::UnbekannteDatei {
                    datei: anfrage.datei.clone(),
                })?;
        let geladen = datei
            .geladen
            .as_ref()
            .ok_or_else(|| EbenenFehler::KeinGuterStand {
                datei: anfrage.datei.clone(),
            })?;
        let modell = geladen.modell();
        let rechenstand = self.rechenstand(&anfrage.datei.modell());
        let beantwortet = anfrage.frage.as_ref().map(|frage| {
            if frage.modell != anfrage.datei.modell() {
                return Err(FrageFehler::UnbekannteKennung(protokoll::Kennung::Modell(
                    frage.modell.clone(),
                )));
            }
            // Scheitert die Frage (etwa unbestimmt), stehen wenigstens die Werte der
            // Bekannten und die Gesuchten ohne Zahl im Bild; den Fehler zeigt die Antwort.
            match self.frage(frage) {
                Ok(antwort) => Ok((frage, Some(antwort), self.ausschnitt_namen(frage))),
                Err(FrageFehler::UnbekannteKennung(k)) => Err(FrageFehler::UnbekannteKennung(k)),
                Err(_) => Ok((frage, None, HashMap::new())),
            }
        });
        match &anfrage.ebene {
            Ebenenwahl::Oberste => {
                let ersatz = Zeilen {
                    erste: 1,
                    letzte: datei.text().map_or(1, |t| t.lines().count().max(1)),
                };
                let el = Elemente::oberste(modell).mit_zeilen(datei.text().map(AsRef::as_ref));
                let (inhalt, bezuege) = zeichne_ebene(
                    modell,
                    &el,
                    modell,
                    ersatz,
                    anfrage,
                    &geladen.lagen,
                    grenze,
                    Some(&geladen.metadaten),
                );
                let werte = beantwortet.map(|r| {
                    r.map(|(frage, antwort, ausschnitt)| {
                        let w = Werte::neu(frage, antwort.as_ref(), ausschnitt);
                        let mut v = verwendungswerte(
                            TeilPfad::neu(""),
                            modell,
                            &bezuege,
                            &w,
                            Some,
                            Some,
                            |g| {
                                modell
                                    .gruppe(g)
                                    .map(|x| x.bloecke().collect())
                                    .unwrap_or_default()
                            },
                        );
                        v.in_teilen = in_teilen(modell, &inhalt, &v.pfad, &w);
                        v.nachweise_in_teilen = nachweise_in_teilen(&inhalt, &v.pfad, &w);
                        vec![v]
                    })
                });
                let mut inhalt = inhalt;
                match &anfrage.frage {
                    None => zeilen_am_punkt(modell, anfrage.punkt.as_ref(), &mut inhalt),
                    // Im Bild einer Frage: die Zeilen, die die Frage wählt.
                    Some(f) => zeilen_der_frage(modell, &f.wahlen, &mut inhalt),
                }
                let am_punkt = match (&anfrage.frage, &anfrage.punkt) {
                    (None, Some(p)) => self.kurzstatus(
                        &anfrage.datei.modell(),
                        modell,
                        geladen.struktur(),
                        p,
                        &inhalt,
                    ),
                    _ => None,
                };
                Ok(Ebenenbild {
                    rechenstand,
                    kopf: Ebenenkopf {
                        ebene: Ebenenwahl::Oberste,
                        datei: anfrage.datei.clone(),
                        zeilen: ersatz,
                        verwendungen: Vec::new(),
                        alle_verwendungen: Vec::new(),
                        eingesetzt_in: Vec::new(),
                        bausteine: bausteine_der_datei(&anfrage.datei, modell),
                        einsetzbar: self.mit_weiteren(
                            &anfrage.datei,
                            einsetzbar(&anfrage.datei, &anfrage.datei, modell, None),
                        ),
                        symbol: None,
                        anschluesse: Vec::new(),
                    },
                    inhalt,
                    werte,
                    bau: protokoll::Bauzustand {
                        werkzeuge: crate::werkzeug::anteile(modell),
                        ..bauzustand(datei.meldungen.jetzt(), None, bilanz(&modell.freiheiten()))
                    },
                    am_punkt,
                })
            }
            Ebenenwahl::Baustein(name) => {
                let baustein = modell
                    .baustein_id(name.als_str())
                    .and_then(|id| modell.baustein(id))
                    .filter(|b| b.sichtbar())
                    .ok_or_else(|| EbenenFehler::UnbekannterBaustein {
                        baustein: name.clone(),
                    })?;
                let ort = genutzte_datei(&anfrage.datei, modell, baustein.datei().nummer());
                let kopfzeilen = zeilen(baustein.stelle());
                let el = Elemente::baustein(baustein);
                let (inhalt, bezuege) = zeichne_ebene(
                    baustein.beschreibung(),
                    &el,
                    modell,
                    kopfzeilen,
                    anfrage,
                    &geladen.lagen,
                    grenze,
                    // Plätze stehen in der Datei, die gelesen wurde; ein Baustein aus einer
                    // anderen Datei zeigt ihre Zeilen nicht.
                    (baustein.datei() == wirknetz_kern::textstelle::Datei::HAUPT)
                        .then_some(&geladen.metadaten),
                );
                let werte = beantwortet.map(|r| {
                    r.map(|(frage, antwort, ausschnitt)| {
                        let w = Werte::neu(frage, antwort.as_ref(), ausschnitt);
                        let mut liste = bausteinwerte(modell, baustein, &bezuege, &w);
                        for v in &mut liste {
                            v.in_teilen = in_teilen(modell, &inhalt, &v.pfad, &w);
                            v.nachweise_in_teilen = nachweise_in_teilen(&inhalt, &v.pfad, &w);
                        }
                        liste
                    })
                });
                Ok(Ebenenbild {
                    rechenstand,
                    kopf: self.bausteinkopf(anfrage, modell, baustein, ort, kopfzeilen),
                    inhalt,
                    werte,
                    bau: bauzustand(
                        datei.meldungen.jetzt(),
                        Some(baustein.name()),
                        modell
                            .baustein_id(name.als_str())
                            .and_then(|id| modell.freiheiten_im_baustein(id))
                            .map(|f| bilanz(&f)),
                    ),
                    am_punkt: None,
                })
            }
        }
    }

    /// Namen der Größen und Modellblöcke im Ausschnitt einer Frage, eine Größe mit dem Wert,
    /// den sie beim Lösen bekam (Zwischenergebnis); leer, wenn sich die Frage nicht prüfen
    /// lässt (dann hat schon die Antwort den Fehler).
    fn ausschnitt_namen(&self, frage: &protokoll::Frage) -> HashMap<String, Option<f64>> {
        let Ok((v, _)) = self.bereite_vor_nachsichtig(frage) else {
            return HashMap::new();
        };
        // Zwischenwerte aus der Lösung der Größen mit Zahl; scheitert sie, bleiben sie leer.
        let mut zwischen: HashMap<String, f64> = HashMap::new();
        if let Ok((teil, _)) = self.bereite_vor_mit_zahl(frage)
            && let Ok((loesung, _)) = crate::frage::loese(&teil)
        {
            let modell = teil.geladen.modell();
            for id in teil.geprueft.groessen_im_ausschnitt() {
                if let (Some(n), Some(w)) = (modell.name(id), loesung.wert(id))
                    && w.is_finite()
                {
                    zwischen.insert(n.to_owned(), w);
                }
            }
        }
        let modell = v.geladen.modell();
        let g = &v.geprueft;
        let mut namen: HashSet<String> = HashSet::new();
        let mut block = |b: wirknetz_kern::Blockkennung| {
            if let wirknetz_kern::Blockkennung::Modell(id) = b
                && let Some(b) = modell.block(id)
            {
                namen.insert(b.name().to_owned());
            }
        };
        for teil in g.teile() {
            for &(b, _) in teil.paare() {
                block(b);
            }
        }
        for &b in g.nachweise() {
            block(b);
        }
        for id in g.groessen_im_ausschnitt() {
            if let Some(n) = modell.name(id) {
                namen.insert(n.to_owned());
            }
        }
        namen
            .into_iter()
            .map(|n| {
                let w = zwischen.get(&n).copied();
                (n, w)
            })
            .collect()
    }

    /// Kopfzeile eines Bausteins, der in der Datei `ort` steht.
    fn bausteinkopf(
        &self,
        anfrage: &EbenenAnfrage,
        modell: &Modell,
        baustein: &Baustein,
        ort: DateiPfad,
        zeilen: Zeilen,
    ) -> Ebenenkopf {
        let name = BausteinName::neu(baustein.name());
        let ort_kopf = ort.clone();
        Ebenenkopf {
            ebene: anfrage.ebene.clone(),
            alle_verwendungen: self.alle_verwendungen(&anfrage.datei, &ort, &name),
            datei: ort,
            zeilen,
            verwendungen: baustein
                .verwendungen()
                .iter()
                .map(|t| teil_pfad(modell, *t))
                .collect(),
            eingesetzt_in: baustein
                .eingesetzt_in()
                .iter()
                .filter_map(|(aussen, teil)| {
                    let b = modell.baustein(*aussen)?;
                    Some(Einsatz {
                        baustein: BausteinName::neu(b.name()),
                        teil: TeilName::neu(b.beschreibung().teil(*teil)?.name()),
                    })
                })
                .collect(),
            bausteine: Vec::new(),
            einsetzbar: modell
                .baustein_id(baustein.name())
                .map(|id| {
                    self.mit_weiteren(
                        &ort_kopf,
                        einsetzbar(&anfrage.datei, &ort_kopf, modell, Some(id)),
                    )
                })
                .unwrap_or_default(),
            symbol: Some(symbolbild(baustein).unwrap_or_default()),
            anschluesse: baustein
                .anschluesse()
                .map(|(_, g)| g.name().to_owned())
                .collect(),
        }
    }

    /// Übersicht einer Datei für den Baum: Bausteine in ihr, Teile (die äußersten oder die
    /// Kinder eines Teils) und die Größen der Datei für Hinweise im Code.
    ///
    /// # Errors
    /// Unbekannte Datei oder Datei ohne guten Stand; ein unbekanntes Teil gibt eine leere
    /// Liste der Teile.
    pub fn uebersicht(&self, anfrage: &UebersichtAnfrage) -> Result<Dateiuebersicht, EbenenFehler> {
        let datei =
            self.dateien
                .get(&anfrage.datei)
                .ok_or_else(|| EbenenFehler::UnbekannteDatei {
                    datei: anfrage.datei.clone(),
                })?;
        let modell = datei
            .geladen
            .as_ref()
            .ok_or_else(|| EbenenFehler::KeinGuterStand {
                datei: anfrage.datei.clone(),
            })?
            .modell();
        let hier: Vec<&Baustein> = modell
            .bausteine()
            .iter()
            .map(|(_, b)| b)
            .filter(|b| genutzte_datei(&anfrage.datei, modell, b.datei().nummer()) == anfrage.datei)
            .collect();
        let teile: Vec<TeilId> = match &anfrage.unter {
            None => modell.oberste_teile().collect(),
            Some(pfad) => modell
                .teile()
                .iter()
                .find(|(t, _)| &teil_pfad(modell, *t) == pfad)
                .map(|(_, k)| k.kinder().to_vec())
                .unwrap_or_default(),
        };
        let mut groessen: Vec<protokoll::GroesseInfo> = Vec::new();
        let mut gesehen = std::collections::HashSet::new();
        let oberste = Elemente::oberste(modell);
        // Die Rolle für Verläufe kennen die obersten Größen (Ziele von „Verlauf abgreifen“).
        let alle = oberste
            .groessen
            .iter()
            .filter_map(|id| Some((modell.groesse(*id)?, Some(*id))))
            .chain(
                hier.iter()
                    .flat_map(|b| b.groessen().map(|(_, g)| (g, None))),
            );
        for (g, id) in alle {
            if gesehen.insert(g.name()) {
                let mut info = groesse_angaben(g, Herkunft::direkt(g.name()));
                if let Some(id) = id {
                    info.lauf = crate::text::laufrolle(modell, id);
                }
                groessen.push(info);
            }
        }
        let fragen = if anfrage.unter.is_none() {
            self.fragen_von(&anfrage.datei, datei, modell)
        } else {
            Vec::new()
        };
        Ok(Dateiuebersicht {
            fragen,
            werkzeuge: if anfrage.unter.is_none() {
                crate::werkzeug::eintraege(modell)
            } else {
                Vec::new()
            },
            bausteine: hier
                .iter()
                .map(|b| BausteinEintrag {
                    name: BausteinName::neu(b.name()),
                    zeilen: zeilen(b.stelle()),
                    // Über alle Modelle des Ordners (eine Bibliotheksdatei benutzt ihre
                    // Bausteine selten selbst).
                    verwendungen: self
                        .alle_verwendungen(
                            &anfrage.datei,
                            &anfrage.datei,
                            &BausteinName::neu(b.name()),
                        )
                        .len(),
                })
                .collect(),
            teile: teile
                .into_iter()
                .filter_map(|t| {
                    let k = modell.teil(t)?;
                    Some(TeilEintrag {
                        pfad: teil_pfad(modell, t),
                        name: TeilName::neu(k.name()),
                        baustein: BausteinName::neu(k.baustein()),
                        kinder: k.kinder().len(),
                    })
                })
                .collect(),
            groessen,
        })
    }

    /// Verwendungen des Bausteins `name` aus der Datei `ort` in allen Modellen des
    /// Ordners, die des Modells der Datei `zuerst` zuerst.
    /// `liste` und dazu die eigenen Bausteine der übrigen Dateien des Ordners (Bibliotheken
    /// und Modelle), die die Datei `ort` noch nicht kennt: Beim Einsetzen kommt der Name in
    /// die `import`-Zeile. Ohne Dateien, die `ort` (mittelbar) importieren, sonst entstünde
    /// ein Kreis.
    fn mit_weiteren(
        &self,
        ort: &DateiPfad,
        mut liste: Vec<protokoll::Bausteinwahl>,
    ) -> Vec<protokoll::Bausteinwahl> {
        let mut dateien: Vec<(&DateiPfad, &Datei)> = self
            .dateien
            .iter()
            // Auch aus Modellen: `import` holt nur die genannten Bausteine.
            .filter(|(p, d)| *p != ort && !matches!(d.art, Dateiart::Unlesbar { .. }))
            .map(|(p, d)| (p, d.as_ref()))
            .collect();
        dateien.sort_by_key(|(p, _)| *p);
        for (pfad, datei) in dateien {
            let Some(g) = &datei.geladen else {
                continue;
            };
            let m = g.modell();
            let nutzt_ort = (1..m.dateien().len()).any(|i| genutzte_datei(pfad, m, i) == *ort);
            if nutzt_ort {
                continue;
            }
            for (_, b) in m.bausteine().iter() {
                if !b.sichtbar()
                    || genutzte_datei(pfad, m, b.datei().nummer()) != *pfad
                    || liste.iter().any(|w| w.name.als_str() == b.name())
                {
                    continue;
                }
                liste.push(protokoll::Bausteinwahl {
                    name: BausteinName::neu(b.name()),
                    anschluesse: b.anschluesse().map(|(_, g)| g.name().to_owned()).collect(),
                    aus: Some(pfad.clone()),
                    beschreibung: String::new(),
                    symbol: symbolbild(b),
                    anschlussart: None,
                    speicher: b.speicher(),
                });
            }
            for art in m.anschlussarten() {
                if genutzte_datei(pfad, m, art.stelle().name.datei.nummer()) != *pfad
                    || liste.iter().any(|w| w.name.als_str() == art.name())
                {
                    continue;
                }
                liste.push(artwahl(art, Some(pfad.clone())));
            }
        }
        // Die Beschreibung aus dem Text der Datei, in der der Baustein steht.
        for w in &mut liste {
            let datei = w.aus.as_ref().unwrap_or(ort);
            if let Some(Dateiinhalt::Text(text)) = self.dateien.get(datei).map(|d| &d.inhalt) {
                w.beschreibung = kommentar_ueber(text, w.name.als_str());
            }
        }
        liste
    }

    fn alle_verwendungen(
        &self,
        zuerst: &DateiPfad,
        ort: &DateiPfad,
        name: &BausteinName,
    ) -> Vec<Verwendung> {
        let mut dateien: Vec<(&DateiPfad, &Datei)> = self
            .dateien
            .iter()
            .filter(|(_, d)| matches!(d.art, Dateiart::Modell))
            .map(|(p, d)| (p, d.as_ref()))
            .collect();
        dateien.sort_by_key(|(p, _)| *p != zuerst);
        let mut alle = Vec::new();
        for (pfad, datei) in dateien {
            let Some(g) = &datei.geladen else {
                continue;
            };
            let m = g.modell();
            let Some(b) = m.baustein_id(name.als_str()).and_then(|id| m.baustein(id)) else {
                continue;
            };
            if &genutzte_datei(pfad, m, b.datei().nummer()) != ort {
                continue;
            }
            alle.extend(b.verwendungen().iter().map(|t| Verwendung {
                modell: pfad.modell(),
                pfad: teil_pfad(m, *t),
            }));
        }
        alle
    }
}

/// Die Bausteine, die sich in der Ebene `ausser` (oder der obersten Ebene) der Datei `ort`
/// einsetzen lassen: alle sichtbaren außer `ausser` und denen, die ihn (auch über weitere
/// Teile) verwenden. `gelesen` ist die Datei, deren Modell gelesen ist.
fn einsetzbar(
    gelesen: &DateiPfad,
    ort: &DateiPfad,
    modell: &Modell,
    ausser: Option<wirknetz_kern::BausteinId>,
) -> Vec<protokoll::Bausteinwahl> {
    let mut gesperrt: HashSet<wirknetz_kern::BausteinId> = HashSet::new();
    let mut offen: Vec<wirknetz_kern::BausteinId> = ausser.into_iter().collect();
    while let Some(id) = offen.pop() {
        if !gesperrt.insert(id) {
            continue;
        }
        if let Some(b) = modell.baustein(id) {
            offen.extend(b.eingesetzt_in().iter().map(|(aussen, _)| *aussen));
        }
    }
    let mut liste: Vec<protokoll::Bausteinwahl> = modell
        .bausteine()
        .iter()
        .filter(|(id, b)| b.sichtbar() && !gesperrt.contains(id))
        .map(|(_, b)| {
            let datei = genutzte_datei(gelesen, modell, b.datei().nummer());
            protokoll::Bausteinwahl {
                name: BausteinName::neu(b.name()),
                anschluesse: b.anschluesse().map(|(_, g)| g.name().to_owned()).collect(),
                aus: (datei != *ort).then_some(datei),
                beschreibung: String::new(),
                symbol: symbolbild(b),
                anschlussart: None,
                speicher: b.speicher(),
            }
        })
        .collect();
    // Die Anschlussarten: einsetzbar als `port` in einem Baustein.
    liste.extend(modell.anschlussarten().iter().map(|art| {
        let datei = genutzte_datei(gelesen, modell, art.stelle().name.datei.nummer());
        artwahl(art, (datei != *ort).then_some(datei))
    }));
    liste.sort_by(|a, b| {
        (a.aus.is_some(), a.name.als_str()).cmp(&(b.aus.is_some(), b.name.als_str()))
    });
    liste
}

/// Eine Anschlussart als Eintrag der Bibliothek (Beschreibung trägt
/// `Bestand::mit_weiteren` nach).
fn artwahl(
    art: &wirknetz_kern::anschlussart::Anschlussart,
    aus: Option<DateiPfad>,
) -> protokoll::Bausteinwahl {
    protokoll::Bausteinwahl {
        name: BausteinName::neu(art.name()),
        anschluesse: Vec::new(),
        aus,
        beschreibung: String::new(),
        symbol: None,
        speicher: false,
        anschlussart: Some(
            art.glieder()
                .iter()
                .map(|g| protokoll::Artglied {
                    name: g.name().to_owned(),
                    einheit: g.groesse().einheit().to_owned(),
                    fluss: g.ist_fluss(),
                    beschreibung: g.groesse().beschreibung().unwrap_or_default().to_owned(),
                })
                .collect(),
        ),
    }
}

/// Die Kommentarzeilen direkt über der Kopfzeile `component name` in `text`, ohne `#` und
/// ohne Leerraum am Rand, mit Zeilenumbrüchen verbunden, in der Sprache der Oberfläche
/// (`# de: …`, `# en: …`, [`wirknetz_kern::mehrsprachig`]); leer, wenn keine darüber stehen.
fn kommentar_ueber(text: &str, name: &str) -> String {
    wirknetz_kern::mehrsprachig::ueber_baustein(text, name)
        .map(|b| b.jetzt().trim().to_owned())
        .unwrap_or_default()
}

/// Die Bausteine, die in der Datei `datei` selbst stehen (nicht in genutzten).
fn bausteine_der_datei(datei: &DateiPfad, modell: &Modell) -> Vec<BausteinName> {
    modell
        .bausteine()
        .iter()
        .map(|(_, b)| b)
        .filter(|b| genutzte_datei(datei, modell, b.datei().nummer()) == *datei)
        .map(|b| BausteinName::neu(b.name()))
        .collect()
}

/// Die Datei mit der Nummer `nummer` beim Lesen von `gelesen`: diese selbst oder eine
/// genutzte, als Pfad im Modellordner.
pub(crate) fn genutzte_datei(gelesen: &DateiPfad, modell: &Modell, nummer: usize) -> DateiPfad {
    if nummer == wirknetz_kern::textstelle::Datei::HAUPT.nummer() {
        return gelesen.clone();
    }
    modell
        .dateien()
        .get(nummer)
        .and_then(|pfad| crate::lesen::im_modellordner(pfad))
        .unwrap_or_else(|| gelesen.clone())
}

/// Zahlen unter [`GRENZE_BILD`] und Zeilen eines Katalogs sind in `f64` exakt.
#[expect(
    clippy::cast_precision_loss,
    reason = "kleine Zahlen sind in f64 exakt darstellbar"
)]
pub(crate) fn to_f64(n: usize) -> f64 {
    n as f64
}

/// Text zum Suchen: klein, Umlaute ausgeschrieben, alles außer Buchstaben und Ziffern als
/// Trenner. So findet „emodul“ das „E-Modul“ und „rueckenhoehe“ die „Rückenhöhe“.
fn suchform(text: &str) -> String {
    let mut aus = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => aus.push_str("ae"),
            'ö' => aus.push_str("oe"),
            'ü' => aus.push_str("ue"),
            'ß' => aus.push_str("ss"),
            c if c.is_alphanumeric() => aus.push(c),
            _ => aus.push(' '),
        }
    }
    aus
}

/// Abstand nach Levenshtein, abgebrochen über `grenze`.
fn abstand(a: &str, b: &str, grenze: usize) -> Option<usize> {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > grenze {
        return None;
    }
    let mut vorher: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut jetzt = Vec::with_capacity(b.len() + 1);
        jetzt.push(i + 1);
        // vorher[j], vorher[j + 1] und das zuletzt gerechnete jetzt[j] laufen mit.
        for ((cb, diagonal), oben) in b.iter().zip(&vorher).zip(vorher.iter().skip(1)) {
            let links = jetzt.last().copied().unwrap_or(usize::MAX - 1);
            let kosten = usize::from(ca != cb);
            jetzt.push((diagonal + kosten).min(oben + 1).min(links + 1));
        }
        vorher = jetzt;
    }
    vorher.last().copied().filter(|d| *d <= grenze)
}

/// Wie gut ein Suchwort in einen Text (in Suchform) passt; kleiner ist besser. Ganzes Wort,
/// Wortanfang, irgendwo (auch über Trenner hinweg, „emodul“ in „e modul“), dann mit
/// Tippfehlern (ab 4 Zeichen einer, ab 8 zwei) gegen ein Wort oder dessen Anfang.
fn wortguete(text: &str, wort: &str) -> Option<u16> {
    if text.is_empty() || wort.is_empty() {
        return None;
    }
    let woerter: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    if woerter.contains(&wort) {
        return Some(0);
    }
    if woerter.iter().any(|w| w.starts_with(wort)) {
        return Some(1);
    }
    let dicht: String = woerter.concat();
    if dicht.starts_with(wort) {
        return Some(2);
    }
    if dicht.contains(wort) {
        return Some(3);
    }
    // Kurzform mit Anfangsbuchstaben: „emodul“ für „Elastizitätsmodul“, „zkraft“ für
    // „Zahnkraft“.
    let mut zeichen = wort.chars();
    if let Some(erstes) = zeichen.next() {
        let schluss = zeichen.as_str();
        if schluss.chars().count() >= 3
            && woerter
                .iter()
                .any(|w| w.starts_with(erstes) && w.len() > wort.len() && w.ends_with(schluss))
        {
            return Some(4);
        }
    }
    let n = wort.chars().count();
    let grenze = match n {
        0..=3 => return None,
        4..=7 => 1,
        _ => 2,
    };
    let nah = woerter.iter().any(|w| {
        abstand(w, wort, grenze).is_some()
            || (w.chars().count() > n
                && abstand(&w.chars().take(n).collect::<String>(), wort, grenze).is_some())
    });
    nah.then_some(6)
}

/// Güte eines Treffers über alle Suchwörter: jedes Wort muss im Namen oder im übrigen Text
/// (Beschreibung, Formel, Einheit) vorkommen, im Namen zählt es besser. `None`: passt nicht.
fn guete(name: &str, rest: &str, nadel: &[String]) -> Option<u16> {
    guete_vor(&suchform(name), &suchform(rest), nadel)
}

/// Wie [`guete`], Name und Rest schon in [`suchform`].
fn guete_vor(name: &str, rest: &str, nadel: &[String]) -> Option<u16> {
    let mut summe = 0u16;
    for wort in nadel {
        let n = wortguete(name, wort);
        let r = wortguete(rest, wort).map(|g| g + 2);
        summe += match (n, r) {
            (Some(a), Some(b)) => a.min(b),
            (a, b) => a.or(b)?,
        };
    }
    // Genau der Name: ganz vorn.
    if nadel.len() == 1 && nadel.first().map(String::as_str) == Some(name) {
        return Some(0);
    }
    Some(summe + 1)
}

/// Name und übriger Suchtext eines Elements.
fn suchtexte(element: &Ebenenelement) -> (String, String) {
    match element {
        Ebenenelement::Groesse(g) => (
            g.name.to_string(),
            format!(
                "{} {} {}",
                g.beschreibung,
                g.einheit,
                g.formel.as_deref().unwrap_or_default()
            ),
        ),
        Ebenenelement::Block(b) => (b.name.to_string(), b.formel.clone()),
        Ebenenelement::Auswahl(a) => (a.name.to_string(), String::new()),
        Ebenenelement::Teil { name, baustein, .. } => (name.to_string(), baustein.to_string()),
        Ebenenelement::Werkzeug(w) => (w.name.clone(), w.beschreibung.clone().unwrap_or_default()),
    }
}

/// Eine Zeile der Liste des Finders: Name und Rest schon in [`suchform`].
pub(crate) struct Findzeile {
    /// Der Baustein, in dem das Element steht (`None`: oberste Ebene oder ein Baustein selbst).
    ebene: Option<BausteinName>,
    name: String,
    rest: String,
    art: Findart,
}

enum Findart {
    /// Ein Baustein mit der Zahl seiner Verwendungen.
    Baustein {
        name: BausteinName,
        verwendungen: usize,
    },
    /// Ein Element mit den Orten, an denen es steht (`None`: ohne Teilpfad).
    Element {
        element: Box<Ebenenelement>,
        zeilen: Zeilen,
        orte: Vec<Option<TeilPfad>>,
    },
}

/// Alles, was der Finder findet: die oberste Ebene, dann je sichtbaren Baustein er selbst
/// und seine Elemente.
fn findliste(modell: &Modell) -> Vec<Findzeile> {
    let element = |ebene: Option<BausteinName>,
                   (element, zeilen): (Ebenenelement, Zeilen),
                   orte: Vec<Option<TeilPfad>>| {
        let (name, rest) = suchtexte(&element);
        Findzeile {
            ebene,
            name: suchform(&name),
            rest: suchform(&rest),
            art: Findart::Element {
                element: Box::new(element),
                zeilen,
                orte,
            },
        }
    };
    let ersatz = Zeilen {
        erste: 1,
        letzte: 1,
    };
    let mut liste: Vec<Findzeile> =
        zeichne(modell, &Elemente::oberste(modell), modell, ersatz, &[])
            .roh
            .into_iter()
            .map(|r| element(None, (r.element, r.zeilen), vec![None]))
            .collect();
    for (_, b) in modell.bausteine().iter().filter(|(_, b)| b.sichtbar()) {
        let name = BausteinName::neu(b.name());
        liste.push(Findzeile {
            ebene: None,
            name: suchform(b.name()),
            rest: String::new(),
            art: Findart::Baustein {
                name: name.clone(),
                verwendungen: b.verwendungen().len(),
            },
        });
        let orte: Vec<Option<TeilPfad>> =
            if (1..=VERWENDUNGEN_EINZELN).contains(&b.verwendungen().len()) {
                b.verwendungen()
                    .iter()
                    .map(|t| Some(teil_pfad(modell, *t)))
                    .collect()
            } else {
                vec![None]
            };
        let innen = zeichne(
            b.beschreibung(),
            &Elemente::baustein(b),
            modell,
            zeilen(b.stelle()),
            &[],
        );
        for r in innen.roh {
            liste.push(element(
                Some(name.clone()),
                (r.element, r.zeilen),
                orte.clone(),
            ));
        }
    }
    liste
}

/// Höchstens so viele Verwendungen eines Bausteins bekommen je einen Treffer; darüber steht
/// der Treffer einmal für den Baustein.
const VERWENDUNGEN_EINZELN: usize = 8;

impl Bestand {
    /// Vorschläge des leeren Finders aus dem Zustand der Frage: was einer unbestimmten
    /// Frage fehlt (je unbestimmter Größe der erste Vorschlag), Nachweise, die sich mit ihr
    /// auswerten lassen, und ohne gesuchte Größe die Ergebnisgrößen (Art „folgt“) der
    /// obersten Ebene. Höchstens [`VORSCHLAEGE_HOECHSTENS`].
    ///
    /// # Errors
    /// Unbekannte Datei.
    pub fn vorschlage(
        &self,
        datei: &DateiPfad,
        frage: &Frage,
    ) -> Result<Vec<Findvorschlag>, EbenenFehler> {
        let d = self
            .dateien
            .get(datei)
            .ok_or_else(|| EbenenFehler::UnbekannteDatei {
                datei: datei.clone(),
            })?;
        let Some(geladen) = d.geladen.as_ref() else {
            return Ok(Vec::new());
        };
        let modell = geladen.modell();
        let ersatz = Zeilen {
            erste: 1,
            letzte: 1,
        };
        let oben = zeichne(modell, &Elemente::oberste(modell), modell, ersatz, &[]);
        let element = |name: &str| {
            oben.roh.iter().find(|r| match &r.element {
                Ebenenelement::Groesse(g) => g.name.als_str() == name,
                Ebenenelement::Block(b) => b.name.name().als_str() == name,
                _ => false,
            })
        };
        let als_fund = |e: Ebenenelement, zeilen: Zeilen| Fund::Element {
            ebene: None,
            element: Box::new(e),
            zeilen,
            ort: None,
        };
        let in_frage: HashSet<&str> = frage.groessen.iter().map(|e| e.groesse.als_str()).collect();
        let mut liste = Vec::new();
        let (fehlt, passend) = self.fehlt_und_passend(frage);
        for f in &fehlt {
            for info in f.vorschlaege.first().into_iter().flatten() {
                let (e, z) = element(info.name.als_str()).map_or_else(
                    || (Ebenenelement::Groesse(info.clone()), ersatz),
                    |r| (r.element.clone(), r.zeilen),
                );
                liste.push(Findvorschlag {
                    grund: t!(
                        format!("fehlt für {}", f.gesucht),
                        format!("missing for {}", f.gesucht)
                    ),
                    fund: als_fund(e, z),
                });
            }
        }
        for b in passend {
            let (e, z) = element(b.name.name().als_str()).map_or_else(
                || (Ebenenelement::Block(b.clone()), ersatz),
                |r| (r.element.clone(), r.zeilen),
            );
            liste.push(Findvorschlag {
                grund: t!("Nachweis lässt sich auswerten", "check can be evaluated").to_owned(),
                fund: als_fund(e, z),
            });
        }
        let ohne_gesucht = !frage
            .groessen
            .iter()
            .any(|e| matches!(e.rolle, Rolle::Gesucht));
        if ohne_gesucht {
            // Nur Größen, die ein Block festlegen kann (eine ohne Block ist kein Ergebnis).
            // Ein Nachweis (Ungleichung) legt nichts fest: nur andere Blöcke zählen.
            let legt_fest = |j: usize| {
                matches!(oben.roh.get(j).map(|r| &r.element),
                    Some(Ebenenelement::Block(b)) if b.form != protokoll::BlockForm::Ungleichung)
            };
            // Eine Größe mit Formel legt ihre Formel fest.
            let an_block = |i: usize| {
                matches!(oben.roh.get(i).map(|r| &r.element),
                    Some(Ebenenelement::Groesse(g)) if g.formel.is_some())
                    || oben.verbindungen.iter().any(|(a, b, art, _)| {
                        *art == Verbindungsart::Port
                            && ((*a == i && legt_fest(*b)) || (*b == i && legt_fest(*a)))
                    })
            };
            for (i, r) in oben.roh.iter().enumerate() {
                if let Ebenenelement::Groesse(g) = &r.element
                    && !in_frage.contains(g.name.als_str())
                    && an_block(i)
                {
                    liste.push(Findvorschlag {
                        grund: t!("Ergebnis, noch nicht gefragt", "result, not asked yet")
                            .to_owned(),
                        fund: als_fund(r.element.clone(), r.zeilen),
                    });
                }
            }
        }
        liste.truncate(VORSCHLAEGE_HOECHSTENS);
        Ok(liste)
    }

    /// Finder (Strg+K): Größen, Blöcke, Auswahlen und Teile jeder Ebene, die die Datei
    /// sieht (oberste und Bausteine), Bausteine und andere Dateien des Ordners, deren Name,
    /// Beschreibung oder Formel den Suchtext enthält. Höchstens [`FUNDE_HOECHSTENS`], die
    /// besten zuerst, sonst in der Reihenfolge der Ebenen und des Texts.
    ///
    /// # Errors
    /// Unbekannte Datei. Eine Datei ohne guten Stand findet nur Dateien.
    pub fn finde(&self, anfrage: &FindAnfrage) -> Result<Vec<Fund>, EbenenFehler> {
        let datei =
            self.dateien
                .get(&anfrage.datei)
                .ok_or_else(|| EbenenFehler::UnbekannteDatei {
                    datei: anfrage.datei.clone(),
                })?;
        let nadel: Vec<String> = suchform(&anfrage.text)
            .split(' ')
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect();
        if nadel.is_empty() {
            return Ok(Vec::new());
        }
        let mut funde: Vec<(u16, Fund)> = Vec::new();
        if let Some(geladen) = datei.geladen.as_ref() {
            // Die Liste hängt nur vom Modell ab: einmal gezeichnet, danach je Tastendruck
            // nur verglichen (große Modelle).
            let liste = geladen
                .findliste
                .get_or_init(|| findliste(geladen.modell()));
            for z in liste {
                let Some(g) = guete_vor(&z.name, &z.rest, &nadel) else {
                    continue;
                };
                match &z.art {
                    Findart::Baustein { name, verwendungen } => funde.push((
                        g,
                        Fund::Baustein {
                            name: name.clone(),
                            verwendungen: *verwendungen,
                        },
                    )),
                    Findart::Element {
                        element,
                        zeilen,
                        orte,
                    } => {
                        for ort in orte {
                            funde.push((
                                g + u16::from(z.ebene.is_some()),
                                Fund::Element {
                                    ebene: z.ebene.clone(),
                                    element: element.clone(),
                                    zeilen: *zeilen,
                                    ort: ort.clone(),
                                },
                            ));
                        }
                    }
                }
            }
        }
        for pfad in self.dateien.keys().filter(|p| **p != anfrage.datei) {
            if let Some(g) = guete(&pfad.to_string(), "", &nadel) {
                funde.push((g + 2, Fund::Datei { pfad: pfad.clone() }));
            }
        }
        // Stabil: bei gleichem Rang die Reihenfolge der Ebenen und des Texts.
        funde.sort_by_key(|(g, _)| *g);
        Ok(funde
            .into_iter()
            .take(FUNDE_HOECHSTENS)
            .map(|(_, f)| f)
            .collect())
    }
}

/// Größen, die Texte der Symbole der Teile einer Ebene nennen (`{x}`), mit vollem Namen.
fn symbolgroessen(inhalt: &Ebeneninhalt) -> Vec<String> {
    let Ebeneninhalt::Lage(l) = inhalt else {
        return Vec::new();
    };
    let mut namen = Vec::new();
    for k in &l.knoten {
        let Ebenenelement::Teil {
            name,
            symbol: Some(symbol),
            ..
        } = &k.element
        else {
            continue;
        };
        for f in &symbol.formen {
            let protokoll::Symbolform::Text { stuecke, .. } = f else {
                continue;
            };
            for s in stuecke {
                if let protokoll::Symboltextstueck::Groesse(g) = s {
                    let voll = format!("{}{}{g}", name.als_str(), protokoll::PFAD_TRENNER);
                    if !namen.contains(&voll) {
                        namen.push(voll);
                    }
                }
            }
        }
    }
    namen
}

impl Bestand {
    /// Ohne Frage auf der obersten Ebene: der Kurzstatus der Teile an einem Punkt, also ihre
    /// Nachweise (größte Auslastung) und die Werte, die Texte ihrer Symbole nennen.
    fn kurzstatus(
        &self,
        modell_name: &protokoll::ModellName,
        modell: &Modell,
        struktur: &wirknetz_kern::Struktur<'_>,
        punkt: &protokoll::PunktName,
        inhalt: &Ebeneninhalt,
    ) -> Option<Verwendungswerte> {
        // Ein leerer Name heißt: der erste Punkt der Datei.
        let p = modell
            .punkte()
            .iter()
            .find(|p| punkt.als_str().is_empty() || p.name() == punkt.als_str())?;
        let im_symbol = symbolgroessen(inhalt);
        let pfad = TeilPfad::neu("");
        let mut in_teilen_alle = Vec::new();
        let mut nachweise_alle = Vec::new();
        // Je Teil eine eigene Frage: Ein Teil, das der Punkt nicht festlegt, nimmt den
        // übrigen ihren Status nicht.
        for t in modell.oberste_teile() {
            let Some(name) = modell.teil(t).map(|k| k.name().to_owned()) else {
                continue;
            };
            let vorne = format!("{name}{}", protokoll::PFAD_TRENNER);
            let nachweise: Vec<protokoll::BlockName> =
                crate::teilform::nachweise_im_teil(modell, t)
                    .into_iter()
                    .map(|b| b.name.name().clone())
                    .collect();
            let gesucht: Vec<GroesseName> = im_symbol
                .iter()
                .filter(|n| n.starts_with(&vorne) && modell.groesse_id(n).is_some())
                .map(GroesseName::neu)
                .collect();
            if nachweise.is_empty() && gesucht.is_empty() {
                continue;
            }
            let frage = crate::teilform::frage_am_punkt(
                modell_name,
                modell,
                struktur,
                p,
                &gesucht,
                nachweise,
            );
            // Die Werte des Punkts zeigt das Symbol auch ohne Antwort: Nennt es nur
            // Kennwerte, die der Punkt vorgibt, bleibt nichts zu suchen, und die Frage
            // ohne Gesuchtes hat keine Antwort.
            let antwort = self.frage(&frage).ok();
            let w = Werte::neu(&frage, antwort.as_ref(), HashMap::new());
            in_teilen_alle.extend(
                in_teilen(modell, inhalt, &pfad, &w)
                    .into_iter()
                    .filter(|(n, _, _)| n.als_str().starts_with(&vorne)),
            );
            if antwort.is_some() {
                nachweise_alle.extend(
                    nachweise_in_teilen(inhalt, &pfad, &w)
                        .into_iter()
                        .filter(|(n, _)| n.als_str() == name),
                );
            }
        }
        let in_teilen = in_teilen_alle
            .into_iter()
            .filter(|(n, _, _)| im_symbol.iter().any(|s| s == n.als_str()))
            .collect();
        let nachweise_in_teilen = nachweise_alle;
        Some(Verwendungswerte {
            pfad,
            werte: Vec::new(),
            zeilenwerte: Vec::new(),
            in_teilen,
            nachweise_in_teilen,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::kommentar_ueber;

    #[test]
    fn beschreibung_aus_kommentar_ueber_dem_baustein() {
        let text = "# Kopf der Datei\n\n# Stirnradstufe\n#   nach DIN 3990\ncomponent Stufe\nend\ncomponent Welle\nend\n";
        assert_eq!(
            kommentar_ueber(text, "Stufe"),
            "Stirnradstufe\nnach DIN 3990"
        );
        assert_eq!(kommentar_ueber(text, "Welle"), "");
        assert_eq!(kommentar_ueber(text, "Lager"), "");
        let text = "# Feder\n# de: Druckfeder\n# en: compression spring\ncomponent F\nend\n";
        let en =
            wirknetz_sprache::mit(wirknetz_sprache::Sprache::En, || kommentar_ueber(text, "F"));
        assert_eq!(en, "Feder\ncompression spring");
    }
}
