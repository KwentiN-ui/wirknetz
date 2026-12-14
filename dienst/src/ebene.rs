//! Bild einer Ebene (M18 A5): die Elemente eines Bausteins oder der obersten Ebene eines
//! Modells, unaufgelöst, mit einer Lage ohne Frage.
//!
//! Die Lage ist ungerichtet und ohne Zufall: Die Elemente stehen in der Reihenfolge des
//! Texts. Jede zusammenhängende Gruppe bekommt ein eigenes Band; darin steht jedes Element
//! in der Spalte seines Abstands (Zahl der Verbindungen) vom ersten Element der Gruppe im
//! Text, in seiner Spalte nach dem mittleren Platz seiner Nachbarn in der Spalte davor.
//! Elemente ohne Verbindung stehen zuletzt in Reihen. Die Kästen überdecken sich nicht,
//! weil jede Spalte ihre Kästen untereinander stapelt und die Spalten nebeneinander stehen.
//! Aufwand linear in Elementen und Verbindungen bis auf das Sortieren je Spalte.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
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
use wirknetz_kern::bild::{Bildelement, Bildort};
use wirknetz_kern::textstelle::{Element, Fundort};
use wirknetz_kern::{
    AuswahlId, Baustein, BlockId, Ebene, GroesseId, Inhalt, Modell, Modellebene, TeilId,
};

use crate::Bestand;
use crate::bestand::Datei;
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
const EINZUG_GROESSE: f64 = 8.0;
const EINZUG_BLOCK: f64 = 10.0;

/// Kasten, in den die Beschriftung `text` passt, mindestens `grund`, höchstens
/// [`GROESSTE_BREITE`].
fn nach_text(grund: (f64, f64), zeichen: usize, einzug: f64) -> (f64, f64) {
    let breite = (protokoll::breite_fuer(zeichen) + einzug).min(GROESSTE_BREITE);
    (grund.0.max(breite), grund.1)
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

/// Die Plätze am Rand eines Teils: die Anschlüsse seines Bausteins, dann die übrigen Größen,
/// die von außen benutzt werden (übergeben oder über einen Pfad), mit ihrer Übergabe.
fn teilanschluesse<E: Ebene>(
    netz: &Modell<E>,
    modell: &Modell,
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
    };
    let mut liste: Vec<Teilanschluss> = baustein
        .anschluesse()
        .map(|(id, g)| platz(id, g, true))
        .collect();
    // Übergeben oder über einen Pfad `teil.name` benutzt, aber kein Anschluss.
    let vorsatz = format!("{}{}", teil.name(), protokoll::PFAD_TRENNER);
    let andere: Vec<String> = teil
        .gleichgesetzt()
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
        if liste.iter().any(|a| a.name == name) {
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

/// Waagerechter Abstand zwischen Spalten: Platz für die Verbindungen.
const SPALTENABSTAND: f64 = 60.0;
/// Senkrechter Abstand zwischen Kästen: Platz für eine Zeile Beschreibung darunter.
const ZEILENABSTAND: f64 = 24.0;
/// Abstand zwischen den Bändern.
const BANDABSTAND: f64 = 48.0;
/// Rand der Lage.
const RAND: f64 = 12.0;
/// Elemente ohne Verbindung je Reihe.
const REIHE: usize = 6;

/// Wofür ein Knoten im Modell steht, damit die Werte einer Frage ihn finden.
#[derive(Clone, Copy)]
enum Bezug<E: Ebene> {
    Groesse(GroesseId<E>),
    Block(BlockId<E>),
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
    /// Ort der Mitte, wenn der Text ihn nennt.
    ort: Option<Bildort>,
}

/// Die Ebene mit Elementen in der Reihenfolge des Texts und den Verbindungen.
struct Gezeichnet<E: Ebene> {
    roh: Vec<Roh<E>>,
    verbindungen: BTreeSet<(usize, usize, Verbindungsart)>,
}

/// Was zur Ebene gehört, in Kennungen ihrer Beschreibung.
struct Elemente<E: Ebene> {
    groessen: Vec<GroesseId<E>>,
    bloecke: Vec<BlockId<E>>,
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
                .collect(),
            bloecke: m
                .bloecke()
                .iter()
                .filter(|(id, b)| {
                    !matches!(b.inhalt(), Inhalt::Katalogspalte { .. })
                        && m.block_herkunft(*id).is_some_and(|h| h.pfad().is_empty())
                        && !m.ist_innenblock(*id)
                        && m.groesse_der_formel(*id).is_none()
                })
                .map(|(id, _)| id)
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
            groessen: b.groessen().map(|(id, _)| id).collect(),
            bloecke: b
                .bloecke()
                .filter(|(id, k)| {
                    !matches!(k.inhalt(), Inhalt::Katalogspalte { .. })
                        && netz.groesse_der_formel(*id).is_none()
                })
                .map(|(id, _)| id)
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

fn auswahl_hoehe(zeilen: usize, katalog: bool) -> f64 {
    if katalog {
        (to_f64(zeilen.min(KATALOG_ZEILEN_BILD) + 2) * KATALOG_ZEILE).max(GROESSE.1)
    } else {
        GROESSE.1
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
) -> Gezeichnet<E> {
    let verwendungen = |id| modell.baustein(id).map_or(0, |b| b.verwendungen().len());
    let mut roh: Vec<(usize, u8, Roh<E>)> = Vec::new();
    let stelle = |e: Element<'_, E>| netz.stelle(e).map_or(ersatz, zeilen);
    for &g in &el.groessen {
        let Some(groesse) = netz.groesse(g) else {
            continue;
        };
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
                    ..groesse_angaben(groesse, Herkunft::direkt(groesse.name()))
                }),
                zeilen: z,
                bezug: Bezug::Groesse(g),
                groesse: masse,
                ort: netz.lage().ort(Bildelement::Groesse(g)),
            },
        ));
    }
    for &a in &el.auswahlen {
        let Some(mut info) = auswahl_info(netz, a) else {
            continue;
        };
        let hoehe = auswahl_hoehe(info.zeilen.gesamt(), info.katalog.is_some());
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
                ort: netz.lage().ort(Bildelement::Auswahl(a)),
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
                ort: netz.lage().ort(Bildelement::Block(b)),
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
        let anschluesse = teilanschluesse(netz, modell, teil, &benutzt_hier);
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
                },
                zeilen: z,
                bezug: Bezug::Teil(t),
                groesse: masse,
                ort: netz.lage().ort(Bildelement::Teil(t)),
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
                ort: netz.lage().ort(Bildelement::Werkzeug(w.id)),
            },
        ));
    }
    // Reihenfolge des Texts; der Sortierschlüssel ist eindeutig genug, sort_by_key ist
    // stabil.
    roh.sort_by_key(|(zeile, art, _)| (*zeile, *art));
    let roh: Vec<Roh<E>> = roh.into_iter().map(|(_, _, r)| r).collect();
    let verbindungen = verbindungen(netz, &roh, &el.werkzeuge, &el.formeln);
    Gezeichnet { roh, verbindungen }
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
    for &b in el.bloecke.iter().chain(el.formeln.iter().map(|(b, _)| b)) {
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
) -> BTreeSet<(usize, usize, Verbindungsart)> {
    let mut werkzeug_nr: HashMap<wirknetz_kern::id::WerkzeugId<E>, usize> = HashMap::new();
    let mut groesse_nr: HashMap<GroesseId<E>, usize> = HashMap::new();
    let mut block_nr: HashMap<BlockId<E>, usize> = HashMap::new();
    let mut auswahl_nr: HashMap<AuswahlId<E>, usize> = HashMap::new();
    let mut teil_nr: HashMap<TeilId<E>, usize> = HashMap::new();
    for (i, r) in roh.iter().enumerate() {
        match r.bezug {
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

    // Eine Größe der Ebene oder das Teil, in dem sie liegt.
    let ziel = |g: GroesseId<E>| -> Option<usize> {
        groesse_nr.get(&g).copied().or_else(|| {
            let aussen = netz.herkunft(g)?.pfad().first().copied()?;
            teil_nr.get(&aussen).copied()
        })
    };
    let mut verbindungen = BTreeSet::new();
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
            (Some(Ebenenelement::Teil { name, .. }), Some(voll)) => voll
                .strip_prefix(name.als_str())
                .and_then(|r| r.strip_prefix(protokoll::PFAD_TRENNER))
                .filter(|r| !r.contains(protokoll::PFAD_TRENNER))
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
            verbindungen.insert((i, j, art_zu(g, j)));
        }
        for a in block.inhalt().auswahlen() {
            if let Some(&j) = auswahl_nr.get(&a) {
                verbindungen.insert((i, j, Verbindungsart::Wahl));
            }
        }
    }
    // Eine Laufgröße hängt an den Größen in ihren Grenzen (`domain t 0..t_end`), auch wenn
    // die Grenze eine Formel ist: Die Linie geht von der Laufgröße aus.
    for (_, lauf) in netz.laeufe().alle().iter() {
        let Some(&i) = groesse_nr.get(&lauf.groesse()) else {
            continue;
        };
        for g in lauf
            .von()
            .groessen()
            .into_iter()
            .chain(lauf.bis().groessen())
        {
            if let Some(j) = ziel(g).filter(|j| *j != i) {
                verbindungen.insert((i, j, art_zu(g, j)));
            }
        }
    }
    for k in netz.kataloge() {
        let Some(&i) = auswahl_nr.get(&k.auswahl()) else {
            continue;
        };
        for (g, _) in k.spalten() {
            if let Some(j) = ziel(*g) {
                verbindungen.insert((i, j, Verbindungsart::Spalte));
            }
        }
    }
    for (&t, &i) in &teil_nr {
        let Some(teil) = netz.teil(t) else {
            continue;
        };
        for (innen, g) in teil.gleichgesetzt() {
            if let Some(j) = ziel(g).filter(|j| *j != i) {
                verbindungen.insert((
                    i,
                    j,
                    Verbindungsart::Uebergabe {
                        innen: innen.to_owned(),
                    },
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
                verbindungen.insert((i, j, Verbindungsart::Port));
            }
        }
        for b in &w.nutzer {
            // Ein Block der Kurzform nutzt es über seine Größe.
            let knoten = block_nr.get(b).copied().or_else(|| {
                let (_, g) = formeln.iter().find(|(f, _)| f == b)?;
                groesse_nr.get(g).copied()
            });
            if let Some(j) = knoten {
                verbindungen.insert((j, i, Verbindungsart::Port));
            }
        }
    }
    verbindungen
}

/// Lage der Kästen mit Breite und Höhe `groessen` (in der Reihenfolge des Texts) und den
/// Nachbarn je Element: Kästen und Größe der ganzen Lage.
fn lege(groessen: &[(f64, f64)], nachbarn: &[Vec<usize>]) -> (Vec<Kasten>, f64, f64) {
    let mut kaesten: Vec<Kasten> = groessen
        .iter()
        .map(|&(breite, hoehe)| Kasten {
            x: 0.0,
            y: 0.0,
            breite,
            hoehe,
        })
        .collect();
    let mut abstand: Vec<Option<usize>> = vec![None; groessen.len()];
    let mut einzeln = Vec::new();
    let mut y0 = RAND;
    for start in 0..groessen.len() {
        if abstand.get(start).is_some_and(Option::is_some) {
            continue;
        }
        let spalten = gruppe(start, nachbarn, &mut abstand);
        if spalten.len() == 1 && spalten.first().is_some_and(|s| s.len() == 1) {
            einzeln.push(start);
            continue;
        }
        y0 += setze_band(&spalten, y0, &mut kaesten) + BANDABSTAND;
    }
    // Elemente ohne Verbindung in Reihen.
    for reihe in einzeln.chunks(REIHE) {
        let mut x = RAND;
        let mut hoehe: f64 = 0.0;
        for &u in reihe {
            if let Some(k) = kaesten.get_mut(u) {
                k.x = x;
                k.y = y0;
                x += k.breite + SPALTENABSTAND;
                hoehe = hoehe.max(k.hoehe);
            }
        }
        y0 += hoehe + ZEILENABSTAND;
    }
    let rechts = kaesten.iter().map(|k| k.x + k.breite).fold(RAND, f64::max);
    let unten = kaesten.iter().map(|k| k.y + k.hoehe).fold(RAND, f64::max);
    (kaesten, rechts + RAND, unten + RAND)
}

/// Die Gruppe des Elements `start` in Spalten nach dem Abstand von ihm (Breitensuche, die
/// Nachbarn in der Reihenfolge des Texts), jede Spalte nach dem mittleren Platz der
/// Nachbarn in der Spalte davor geordnet. Trägt den Abstand jedes Elements ein.
fn gruppe(start: usize, nachbarn: &[Vec<usize>], abstand: &mut [Option<usize>]) -> Vec<Vec<usize>> {
    let mut spalten: Vec<Vec<usize>> = Vec::new();
    let mut schlange = VecDeque::from([start]);
    if let Some(a) = abstand.get_mut(start) {
        *a = Some(0);
    }
    while let Some(u) = schlange.pop_front() {
        let Some(d) = abstand.get(u).copied().flatten() else {
            continue;
        };
        if spalten.len() <= d {
            spalten.resize_with(d + 1, Vec::new);
        }
        if let Some(s) = spalten.get_mut(d) {
            s.push(u);
        }
        for &v in nachbarn.get(u).map_or(&[][..], Vec::as_slice) {
            if let Some(a) = abstand.get_mut(v)
                && a.is_none()
            {
                *a = Some(d + 1);
                schlange.push_back(v);
            }
        }
    }
    let mut platz: HashMap<usize, usize> = HashMap::new();
    for spalte in &mut spalten {
        let mitte = |u: usize| -> (usize, usize) {
            let mut summe = 0;
            let mut zahl = 0;
            for v in nachbarn.get(u).map_or(&[][..], Vec::as_slice) {
                if let Some(p) = platz.get(v) {
                    summe += p;
                    zahl += 1;
                }
            }
            // Mittel mal 1000 als Ganzzahl: ohne Gleitkomma im Vergleich.
            ((summe * 1000).checked_div(zahl).unwrap_or(0), u)
        };
        spalte.sort_by_cached_key(|u| mitte(*u));
        for (i, u) in spalte.iter().enumerate() {
            platz.insert(*u, i);
        }
    }
    beruhige(&mut spalten, nachbarn);
    spalten
}

/// Größte Gruppe, deren Spalten noch nachsortiert werden (Zählen der Kreuzungen wächst
/// quadratisch mit den Verbindungen zwischen zwei Spalten).
const BERUHIGEN_BIS: usize = 2000;
/// Durchgänge hin und zurück.
const DURCHGAENGE: usize = 3;

/// Weniger Kreuzungen: einige Durchgänge, die jede Spalte nach dem mittleren Platz ihrer
/// Nachbarn in der Spalte dahinter, dann davor sortieren. Übernommen wird die Ordnung mit
/// den wenigsten Kreuzungen, die erste bei Gleichstand; ohne Zufall.
fn beruhige(spalten: &mut Vec<Vec<usize>>, nachbarn: &[Vec<usize>]) {
    if spalten.iter().map(Vec::len).sum::<usize>() > BERUHIGEN_BIS || spalten.len() < 2 {
        return;
    }
    let mut beste = spalten.clone();
    let mut wenigste = kreuzungen(spalten, nachbarn);
    for _ in 0..DURCHGAENGE {
        for i in (0..spalten.len() - 1).rev() {
            ordne(spalten, i, i + 1, nachbarn);
        }
        for i in 1..spalten.len() {
            ordne(spalten, i, i - 1, nachbarn);
        }
        let zahl = kreuzungen(spalten, nachbarn);
        if zahl < wenigste {
            wenigste = zahl;
            beste.clone_from(spalten);
        }
    }
    *spalten = beste;
}

/// Sortiert Spalte `i` nach dem mittleren Platz der Nachbarn in Spalte `nach`; ohne
/// Nachbarn dort bleibt ein Element an seinem Platz.
fn ordne(spalten: &mut [Vec<usize>], i: usize, nach: usize, nachbarn: &[Vec<usize>]) {
    let platz: HashMap<usize, usize> = spalten
        .get(nach)
        .map(|s| s.iter().enumerate().map(|(p, u)| (*u, p)).collect())
        .unwrap_or_default();
    let Some(spalte) = spalten.get_mut(i) else {
        return;
    };
    let schluessel: HashMap<usize, (usize, usize)> = spalte
        .iter()
        .enumerate()
        .map(|(jetzt, &u)| {
            let mut summe = 0;
            let mut zahl = 0;
            for v in nachbarn.get(u).map_or(&[][..], Vec::as_slice) {
                if let Some(p) = platz.get(v) {
                    summe += p * 1000;
                    zahl += 1;
                }
            }
            (u, (summe.checked_div(zahl).unwrap_or(jetzt * 1000), jetzt))
        })
        .collect();
    spalte.sort_by_key(|u| schluessel.get(u).copied().unwrap_or_default());
}

/// Kreuzungen der Verbindungen zwischen benachbarten Spalten.
fn kreuzungen(spalten: &[Vec<usize>], nachbarn: &[Vec<usize>]) -> usize {
    let mut zahl = 0;
    for paar in spalten.windows(2) {
        let [links, rechts] = paar else {
            continue;
        };
        let rechts_platz: HashMap<usize, usize> =
            rechts.iter().enumerate().map(|(p, u)| (*u, p)).collect();
        let mut kanten: Vec<(usize, usize)> = Vec::new();
        for (pl, u) in links.iter().enumerate() {
            for v in nachbarn.get(*u).map_or(&[][..], Vec::as_slice) {
                if let Some(pr) = rechts_platz.get(v) {
                    kanten.push((pl, *pr));
                }
            }
        }
        for (i, (a1, b1)) in kanten.iter().enumerate() {
            for (a2, b2) in kanten.iter().skip(i + 1) {
                if (a1 < a2 && b1 > b2) || (a1 > a2 && b1 < b2) {
                    zahl += 1;
                }
            }
        }
    }
    zahl
}

/// Setzt die Spalten einer Gruppe nebeneinander ab der Höhe `y0`, jede in der Höhe des
/// Bands mittig, die Kästen einer Spalte untereinander. Gibt die Höhe des Bands zurück.
fn setze_band(spalten: &[Vec<usize>], y0: f64, kaesten: &mut [Kasten]) -> f64 {
    let mass = |s: &Vec<usize>| -> (f64, f64) {
        let mut breite: f64 = 0.0;
        let mut hoehe = -ZEILENABSTAND;
        for k in s.iter().filter_map(|u| kaesten.get(*u)) {
            breite = breite.max(k.breite);
            hoehe += k.hoehe + ZEILENABSTAND;
        }
        (breite, hoehe.max(0.0))
    };
    let masse: Vec<(f64, f64)> = spalten.iter().map(mass).collect();
    let band = masse.iter().map(|(_, h)| *h).fold(0.0, f64::max);
    let mut x = RAND;
    for (spalte, (breite, hoehe)) in spalten.iter().zip(masse) {
        let mut y = y0 + (band - hoehe) / 2.0;
        for &u in spalte {
            if let Some(k) = kaesten.get_mut(u) {
                k.x = x + (breite - k.breite) / 2.0;
                k.y = y;
                y += k.hoehe + ZEILENABSTAND;
            }
        }
        x += breite + SPALTENABSTAND;
    }
    band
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
    breite: f64,
    hoehe: f64,
    /// Je Element, ob der Text seinen Ort nennt.
    fest: Vec<bool>,
    /// Ursprung der Orte des Texts in der Lage.
    ursprung: protokoll::Wegpunkt,
}

/// Die gemerkten Lagen der Ebenen eines Modells.
#[derive(Default)]
pub(crate) struct Lagen(Mutex<HashMap<Ebenenwahl, Arc<Gelegt>>>);

impl Lagen {
    /// Die Lage der Ebene, gemerkt oder mit `rechne` gerechnet und gemerkt. Gerechnet wird
    /// ohne Sperre; rechnen zwei Anfragen zugleich, gilt die zuerst gemerkte.
    fn hole(&self, ebene: &Ebenenwahl, rechne: impl FnOnce() -> Gelegt) -> Arc<Gelegt> {
        let gemerkt = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(ebene)
            .cloned();
        if let Some(g) = gemerkt {
            return g;
        }
        let neu = Arc::new(rechne());
        Arc::clone(
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(ebene.clone())
                .or_insert(neu),
        )
    }
}

/// Lage einer ganzen Ebene: Kästen ohne Überdeckung und die Wege der Verbindungen.
fn lege_ebene<E: Ebene>(
    roh: &[Roh<E>],
    verbindungen: &BTreeSet<(usize, usize, Verbindungsart)>,
) -> Gelegt {
    let mut nachbarn: Vec<Vec<usize>> = vec![Vec::new(); roh.len()];
    for (a, b, _) in verbindungen {
        if let Some(n) = nachbarn.get_mut(*a) {
            n.push(*b);
        }
        if let Some(n) = nachbarn.get_mut(*b) {
            n.push(*a);
        }
    }
    for n in &mut nachbarn {
        n.sort_unstable();
        n.dedup();
    }
    let groessen: Vec<(f64, f64)> = roh.iter().map(|r| r.groesse).collect();
    let orte: Vec<Option<Bildort>> = roh.iter().map(|r| r.ort).collect();
    let (kaesten, breite, hoehe, ursprung) = if orte.iter().all(Option::is_none) {
        let (k, b, h) = lege(&groessen, &nachbarn);
        (k, b, h, protokoll::Wegpunkt::default())
    } else {
        lege_mit_orten(&groessen, &orte, &nachbarn)
    };
    let mut kaesten = kaesten;
    strecke_teile(roh, verbindungen, &mut kaesten);
    // Ein Teil mit Ort im Text, dessen Kasten gewachsen ist (Symbol, mehr Plätze), liegt
    // womöglich auf anderen: Es rückt im Bild frei und gilt bis zur nächsten Geste als
    // nicht festgelegt (die nächste Geste schreibt dann den neuen Ort).
    let mut fest: Vec<bool> = orte.iter().map(Option::is_some).collect();
    let (mut breite, mut hoehe) = (breite, hoehe);
    for i in ruecke_teile_frei(roh, &mut kaesten) {
        if let Some(f) = fest.get_mut(i) {
            *f = false;
        }
        if let Some(k) = kaesten.get(i) {
            breite = breite.max(k.x + k.breite + RAND);
            hoehe = hoehe.max(k.y + k.hoehe + RAND);
        }
    }
    let kanten: Vec<(usize, usize)> = verbindungen.iter().map(|(a, b, _)| (*a, *b)).collect();
    let plaetze = plaetze_der_teile(roh, verbindungen, &kaesten);
    // Am Symbol stehen die Platznamen außen: Für die Wege gehört ihr Streifen zum Kasten,
    // damit keine Linie über einen Namen läuft.
    let zonen = namenszonen(roh, &plaetze);
    let huellen: Vec<Kasten> = kaesten
        .iter()
        .zip(&zonen)
        .map(|(k, &(l, r))| Kasten {
            x: k.x - l,
            y: k.y,
            breite: k.breite + l + r,
            hoehe: k.hoehe,
        })
        .collect();
    let enden: Vec<(crate::weg::Platzende, crate::weg::Platzende)> = verbindungen
        .iter()
        .map(|(a, b, art)| platzenden(roh, &plaetze, &zonen, *a, *b, art))
        .collect();
    let leitungen = crate::weg::wege_mit_plaetzen(&huellen, &kanten, &enden);
    let arten: Vec<&Verbindungsart> = verbindungen.iter().map(|(_, _, art)| art).collect();
    let abzweige = leitungen
        .abzweige
        .iter()
        .filter_map(|k| {
            let art = match arten.get(k.verbindung)? {
                Verbindungsart::Uebergabe { .. } => protokoll::Abzweigart::Uebergabe,
                Verbindungsart::Teilgroesse { .. } => protokoll::Abzweigart::Teilgroesse,
                Verbindungsart::Port | Verbindungsart::Wahl | Verbindungsart::Spalte => {
                    return None;
                }
            };
            Some(protokoll::Abzweig { ort: k.ort, art })
        })
        .collect();
    Gelegt {
        kaesten,
        wege: leitungen.wege,
        abzweige,
        plaetze,
        breite,
        hoehe,
        fest,
        ursprung,
    }
}

/// Teile, die auf einem anderen Kasten liegen, an den nächsten freien Platz rücken (in
/// Ringen um ihren Ort). Gibt die Nummern der gerückten zurück.
fn ruecke_teile_frei<E: Ebene>(roh: &[Roh<E>], kaesten: &mut [Kasten]) -> Vec<usize> {
    let ueber = |a: &Kasten, b: &Kasten| {
        a.x < b.x + b.breite + 8.0
            && b.x < a.x + a.breite + 8.0
            && a.y < b.y + b.hoehe + 8.0
            && b.y < a.y + a.hoehe + 8.0
    };
    let mut gerueckt = Vec::new();
    for i in 0..kaesten.len() {
        if !matches!(
            roh.get(i).map(|r| &r.element),
            Some(Ebenenelement::Teil { .. })
        ) {
            continue;
        }
        let Some(k) = kaesten.get(i).copied() else {
            continue;
        };
        let liegt_auf = |c: &Kasten, kaesten: &[Kasten]| {
            kaesten
                .iter()
                .enumerate()
                .any(|(j, o)| j != i && ueber(c, o))
        };
        if !liegt_auf(&k, kaesten) {
            continue;
        }
        let mut versuche: Vec<(f64, f64)> = Vec::new();
        for ring in 1..=12_i32 {
            let (dx, dy) = (f64::from(ring) * 40.0, f64::from(ring) * 30.0);
            for (sx, sy) in [
                (1.0, 0.0),
                (-1.0, 0.0),
                (0.0, 1.0),
                (0.0, -1.0),
                (1.0, 1.0),
                (-1.0, 1.0),
                (1.0, -1.0),
                (-1.0, -1.0),
            ] {
                versuche.push((sx * dx, sy * dy));
            }
        }
        versuche.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
        let frei = versuche.into_iter().find_map(|(dx, dy)| {
            let c = Kasten {
                x: k.x + dx,
                y: k.y + dy,
                ..k
            };
            (c.x >= 0.0 && c.y >= 0.0 && !liegt_auf(&c, kaesten)).then_some(c)
        });
        if let (Some(c), Some(ziel)) = (frei, kaesten.get_mut(i)) {
            *ziel = c;
            gerueckt.push(i);
        }
    }
    gerueckt
}

/// Ein Teil, dessen Plätze ihrer Ziele wegen mehr auf eine Seite wollen, als sein Kasten
/// Reihen hat, wird nach unten länger, wenn dort Platz ist; sonst wechseln Plätze die Seite.
fn strecke_teile<E: Ebene>(
    roh: &[Roh<E>],
    verbindungen: &BTreeSet<(usize, usize, Verbindungsart)>,
    kaesten: &mut [Kasten],
) {
    let lang: Vec<Kasten> = kaesten
        .iter()
        .zip(roh)
        .map(|(k, r)| match &r.element {
            Ebenenelement::Teil {
                anschluesse,
                symbol: None,
                ..
            } => Kasten {
                hoehe: k.hoehe.max(
                    protokoll::TEIL_KOPF
                        + to_f64(anschluesse.len()) * protokoll::TEIL_ANSCHLUSS
                        + 6.0,
                ),
                ..*k
            },
            _ => *k,
        })
        .collect();
    let gewuenscht = plaetze_der_teile(roh, verbindungen, &lang);
    for (i, plaetze) in gewuenscht.iter().enumerate() {
        let mit_symbol = roh.get(i).is_some_and(|r| {
            matches!(
                r.element,
                Ebenenelement::Teil {
                    symbol: Some(_),
                    ..
                }
            )
        });
        if plaetze.is_empty() || mit_symbol {
            continue;
        }
        let links = plaetze.iter().filter(|p| p.links).count();
        let reihen = links.max(plaetze.len() - links);
        let Some(k) = kaesten.get(i).copied() else {
            continue;
        };
        let noetig = protokoll::TEIL_KOPF + to_f64(reihen) * protokoll::TEIL_ANSCHLUSS + 6.0;
        if noetig <= k.hoehe {
            continue;
        }
        let neu = Kasten { hoehe: noetig, ..k };
        let frei = kaesten.iter().enumerate().all(|(j, o)| {
            j == i
                || o.x + o.breite + 8.0 <= neu.x
                || neu.x + neu.breite + 8.0 <= o.x
                || o.y + o.hoehe + 8.0 <= neu.y
                || neu.y + neu.hoehe + 8.0 <= o.y
        });
        if frei && let Some(k) = kaesten.get_mut(i) {
            *k = neu;
        }
    }
}

/// Name des Platzes `innen` eines Teils als Nummer in seinen Anschlüssen.
fn platz_nr<E: Ebene>(roh: &[Roh<E>], teil: usize, innen: &str) -> Option<usize> {
    match &roh.get(teil)?.element {
        Ebenenelement::Teil { anschluesse, .. } => anschluesse.iter().position(|a| a.name == innen),
        _ => None,
    }
}

/// Plätze ohne Ort im Symbol: die Seite nach dem Ziel (ohne Grenze je Seite), auf der
/// Seite gleichmäßig über die ganze Höhe des Symbols, in der Reihenfolge der Ziele.
fn verteile_am_symbol(
    kasten: &Kasten,
    ziele: &[Option<(f64, f64)>],
    feste: &[(f64, bool)],
) -> Vec<(f64, f64, bool)> {
    let hoch = Kasten {
        hoehe: protokoll::TEIL_KOPF + to_f64(ziele.len()) * protokoll::TEIL_ANSCHLUSS + 6.0,
        ..*kasten
    };
    let mut plaetze = protokoll::anschlussplaetze(&hoch, ziele);
    for seite in [true, false] {
        let mut nr: Vec<usize> = (0..plaetze.len())
            .filter(|&i| plaetze.get(i).is_some_and(|p| p.2 == seite))
            .collect();
        nr.sort_by(|&a, &b| {
            let ya = plaetze.get(a).map_or(0.0, |p| p.1);
            let yb = plaetze.get(b).map_or(0.0, |p| p.1);
            ya.total_cmp(&yb)
        });
        // Reihen über die ganze Höhe; Reihen an festen Plätzen dieser Seite bleiben frei.
        let fest_hier: Vec<f64> = feste
            .iter()
            .filter(|(_, l)| *l == seite)
            .map(|(y, _)| *y)
            .collect();
        let gesamt = nr.len() + fest_hier.len();
        let m = to_f64(gesamt);
        let reihen = (0..gesamt)
            .map(|k| kasten.y + (to_f64(k) + 1.0) * kasten.hoehe / (m + 1.0))
            .filter(|y| {
                fest_hier
                    .iter()
                    .all(|f| (f - y).abs() >= protokoll::TEIL_ANSCHLUSS * 0.8)
            });
        for (i, y) in nr.into_iter().zip(reihen) {
            if let Some(p) = plaetze.get_mut(i) {
                p.1 = y;
            }
        }
    }
    plaetze
}

/// Die Plätze am Rand jedes Teils, jeder auf der Seite des Elements, zu dem seine Linie
/// führt ([`protokoll::anschlussplaetze`]).
fn plaetze_der_teile<E: Ebene>(
    roh: &[Roh<E>],
    verbindungen: &BTreeSet<(usize, usize, Verbindungsart)>,
    kaesten: &[Kasten],
) -> Vec<Vec<protokoll::Platzlage>> {
    let mitte = |k: &Kasten| (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0);
    roh.iter()
        .enumerate()
        .map(|(i, r)| {
            let Ebenenelement::Teil {
                anschluesse,
                symbol,
                ..
            } = &r.element
            else {
                return Vec::new();
            };
            let Some(eigener) = kaesten.get(i) else {
                return Vec::new();
            };
            let mut ziele: Vec<Option<(f64, f64)>> = vec![None; anschluesse.len()];
            for (a, b, art) in verbindungen {
                let (andere, innen) = match art {
                    Verbindungsart::Uebergabe { innen } if *a == i => (*b, innen),
                    Verbindungsart::Teilgroesse { innen } if *b == i => (*a, innen),
                    _ => continue,
                };
                if let (Some(nr), Some(k)) = (platz_nr(roh, i, innen), kaesten.get(andere))
                    && let Some(z) = ziele.get_mut(nr)
                    && z.is_none()
                {
                    *z = Some(mitte(k));
                }
            }
            // Plätze, die das Symbol vorgibt, sitzen dort; die übrigen verteilt das Bild.
            let frei: Vec<usize> = (0..anschluesse.len())
                .filter(|&nr| anschluesse.get(nr).is_none_or(|a| a.symbolort.is_none()))
                .collect();
            let frei_ziele: Vec<Option<(f64, f64)>> = frei
                .iter()
                .map(|&nr| ziele.get(nr).copied().flatten())
                .collect();
            let mit_symbol = symbol.is_some();
            let mut verteilt = if mit_symbol {
                let feste: Vec<(f64, bool)> = anschluesse
                    .iter()
                    .filter_map(|a| a.symbolort)
                    .map(|ort| (protokoll::symbolpunkt(eigener, ort).1, ort.0 <= 0))
                    .collect();
                verteile_am_symbol(eigener, &frei_ziele, &feste).into_iter()
            } else {
                protokoll::anschlussplaetze(eigener, &frei_ziele).into_iter()
            };
            anschluesse
                .iter()
                .map(|a| {
                    let (x, y, links) = match a.symbolort {
                        Some(ort) => {
                            let (x, y) = protokoll::symbolpunkt(eigener, ort);
                            (x, y, ort.0 <= 0)
                        }
                        None => verteilt.next().unwrap_or((eigener.x, eigener.y, true)),
                    };
                    protokoll::Platzlage { x, y, links }
                })
                .collect()
        })
        .collect()
}

/// Je Element die Breite des Streifens links und rechts, in dem die Namen seiner Plätze
/// außen stehen (Teil mit Symbol), sonst null.
fn namenszonen<E: Ebene>(roh: &[Roh<E>], plaetze: &[Vec<protokoll::Platzlage>]) -> Vec<(f64, f64)> {
    roh.iter()
        .zip(plaetze)
        .map(|(r, lagen)| match &r.element {
            Ebenenelement::Teil {
                anschluesse,
                symbol: Some(_),
                ..
            } => {
                let mut zone = (0.0_f64, 0.0_f64);
                for (a, l) in anschluesse.iter().zip(lagen) {
                    let b = crate::weg::namenszone(&a.name);
                    if l.links {
                        zone.0 = zone.0.max(b);
                    } else {
                        zone.1 = zone.1.max(b);
                    }
                }
                zone
            }
            _ => (0.0, 0.0),
        })
        .collect()
}

/// Die Enden einer Verbindung, die an einem Platz liegen ([`protokoll::platzenden`]).
fn platzenden<E: Ebene>(
    roh: &[Roh<E>],
    plaetze: &[Vec<protokoll::Platzlage>],
    zonen: &[(f64, f64)],
    a: usize,
    b: usize,
    art: &Verbindungsart,
) -> (crate::weg::Platzende, crate::weg::Platzende) {
    let seite = |i: usize| -> Option<(&Ebenenelement, &[protokoll::Platzlage])> {
        Some((&roh.get(i)?.element, plaetze.get(i)?.as_slice()))
    };
    let (Some(sa), Some(sb)) = (seite(a), seite(b)) else {
        return (None, None);
    };
    let (pa, pb) = protokoll::platzenden(sa, sb, art);
    // Am Symbol stehen die Namen außen: Der Stummel reicht über den längsten der Seite.
    let ende = |i: usize, p: Option<protokoll::Platzlage>| {
        p.map(|p| {
            let zone = zonen
                .get(i)
                .map_or(0.0, |&(l, r)| if p.links { l } else { r });
            ((p.x, p.y), p.links, crate::weg::STUMMEL + zone)
        })
    };
    (ende(a, pa), ende(b, pb))
}

/// Lage, wenn der Text für einige Elemente einen Ort nennt: Diese stehen mit ihrer Mitte
/// dort; die übrigen ordnet [`lege`] unter ihnen an. Dann wird alles so verschoben, dass
/// die Lage bei [`RAND`] beginnt; der Ursprung der Orte des Texts wandert mit.
fn lege_mit_orten(
    groessen: &[(f64, f64)],
    orte: &[Option<Bildort>],
    nachbarn: &[Vec<usize>],
) -> (Vec<Kasten>, f64, f64, protokoll::Wegpunkt) {
    let frei: Vec<usize> = (0..groessen.len())
        .filter(|i| orte.get(*i).is_some_and(Option::is_none))
        .collect();
    let mut nummer_in_frei: Vec<Option<usize>> = vec![None; groessen.len()];
    for (j, &i) in frei.iter().enumerate() {
        if let Some(n) = nummer_in_frei.get_mut(i) {
            *n = Some(j);
        }
    }
    let frei_groessen: Vec<(f64, f64)> = frei
        .iter()
        .filter_map(|i| groessen.get(*i).copied())
        .collect();
    let frei_nachbarn: Vec<Vec<usize>> = frei
        .iter()
        .map(|i| {
            nachbarn
                .get(*i)
                .map(|n| {
                    n.iter()
                        .filter_map(|m| nummer_in_frei.get(*m).copied().flatten())
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect();
    let (frei_kaesten, _, _) = lege(&frei_groessen, &frei_nachbarn);
    let mut kaesten: Vec<Kasten> = groessen
        .iter()
        .zip(orte)
        .map(|(&(breite, hoehe), ort)| {
            let (x, y) = ort.map_or((0.0, 0.0), |o| {
                (f64::from(o.x) - breite / 2.0, f64::from(o.y) - hoehe / 2.0)
            });
            Kasten {
                x,
                y,
                breite,
                hoehe,
            }
        })
        .collect();
    let gesetzt: Vec<Kasten> = kaesten
        .iter()
        .zip(orte)
        .filter(|(_, o)| o.is_some())
        .map(|(k, _)| *k)
        .collect();
    let links = gesetzt.iter().map(|k| k.x).fold(f64::INFINITY, f64::min);
    let unten = gesetzt
        .iter()
        .map(|k| k.y + k.hoehe)
        .fold(f64::NEG_INFINITY, f64::max);
    let nah_gelegt = lege_nahe_nachbarn(&mut kaesten, groessen, orte, nachbarn, &frei);
    // Die übrigen frei angeordneten unter die gesetzten, links bündig.
    for (j, &i) in frei.iter().enumerate() {
        if nah_gelegt.get(j).copied().unwrap_or(false) {
            continue;
        }
        if let (Some(k), Some(f)) = (kaesten.get_mut(i), frei_kaesten.get(j)) {
            k.x = f.x - RAND + links;
            k.y = f.y - RAND + unten + BANDABSTAND;
        }
    }
    let x0 = kaesten.iter().map(|k| k.x).fold(f64::INFINITY, f64::min);
    let y0 = kaesten.iter().map(|k| k.y).fold(f64::INFINITY, f64::min);
    let (dx, dy) = (RAND - x0, RAND - y0);
    for k in &mut kaesten {
        k.x += dx;
        k.y += dy;
    }
    let rechts = kaesten.iter().map(|k| k.x + k.breite).fold(RAND, f64::max);
    let tief = kaesten.iter().map(|k| k.y + k.hoehe).fold(RAND, f64::max);
    (
        kaesten,
        rechts + RAND,
        tief + RAND,
        protokoll::Wegpunkt { x: dx, y: dy },
    )
}

/// Ein ungelegtes Element mit gelegten Nachbarn (etwa ein neuer Nachweis an einer
/// Größe) kommt auf einen freien Platz nahe ihnen. Je Eintrag von `frei`: ob so gelegt.
fn lege_nahe_nachbarn(
    kaesten: &mut [Kasten],
    groessen: &[(f64, f64)],
    orte: &[Option<Bildort>],
    nachbarn: &[Vec<usize>],
    frei: &[usize],
) -> Vec<bool> {
    let mut liegt: Vec<bool> = orte.iter().map(Option::is_some).collect();
    let mut nah_gelegt = vec![false; frei.len()];
    for (j, &i) in frei.iter().enumerate() {
        let mitten: Vec<(f64, f64)> = nachbarn
            .get(i)
            .into_iter()
            .flatten()
            .filter(|m| liegt.get(**m).copied().unwrap_or(false))
            .filter_map(|m| kaesten.get(*m))
            .map(|k| (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0))
            .collect();
        if mitten.is_empty() {
            continue;
        }
        #[expect(clippy::cast_precision_loss, reason = "wenige Nachbarn")]
        let n = mitten.len() as f64;
        let ziel = (
            mitten.iter().map(|p| p.0).sum::<f64>() / n,
            mitten.iter().map(|p| p.1).sum::<f64>() / n,
        );
        let Some(&(breite, hoehe)) = groessen.get(i) else {
            continue;
        };
        let belegt: Vec<Kasten> = kaesten
            .iter()
            .zip(&liegt)
            .filter(|(_, l)| **l)
            .map(|(k, _)| *k)
            .collect();
        let (x, y) = freier_platz(ziel, breite, hoehe, &belegt);
        if let Some(k) = kaesten.get_mut(i) {
            k.x = x - breite / 2.0;
            k.y = y - hoehe / 2.0;
        }
        if let Some(l) = liegt.get_mut(i) {
            *l = true;
        }
        if let Some(g) = nah_gelegt.get_mut(j) {
            *g = true;
        }
    }
    nah_gelegt
}

/// Mitte eines freien Platzes für einen Kasten `breite` × `hoehe` nahe `ziel`: in Ringen
/// um das Ziel, nächste zuerst, ohne einen der Kästen `belegt` zu berühren.
fn freier_platz(ziel: (f64, f64), breite: f64, hoehe: f64, belegt: &[Kasten]) -> (f64, f64) {
    let frei = |p: (f64, f64)| {
        belegt.iter().all(|k| {
            let (mx, my) = (k.x + k.breite / 2.0, k.y + k.hoehe / 2.0);
            (p.0 - mx).abs() >= f64::midpoint(breite, k.breite) + 12.0
                || (p.1 - my).abs() >= f64::midpoint(hoehe, k.hoehe) + 12.0
        })
    };
    let mut plaetze: Vec<(f64, f64)> = vec![(0.0, 0.0)];
    for ring in 1..=12_i32 {
        let (dx, dy) = (f64::from(ring) * 40.0, f64::from(ring) * 30.0);
        for (sx, sy) in [
            (0.0, 1.0),
            (0.0, -1.0),
            (1.0, 0.0),
            (-1.0, 0.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (1.0, -1.0),
            (-1.0, -1.0),
        ] {
            plaetze.push((sx * dx, sy * dy));
        }
    }
    plaetze.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
    plaetze
        .into_iter()
        .map(|(dx, dy)| (ziel.0 + dx, ziel.1 + dy))
        .find(|p| frei(*p))
        .unwrap_or((ziel.0, ziel.1 + 400.0))
}

/// Ein Element in der Schreibweise der Adresse (`element=`): `art:name`.
fn adresswert(e: &Ebenenelement) -> String {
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
    grenze: usize,
) -> (Ebeneninhalt, Vec<(Bezug<E>, KnotenNr)>) {
    let Gezeichnet { roh, verbindungen } = gezeichnet;
    let gelegt = lagen.hole(ebene, || lege_ebene(&roh, &verbindungen));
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
            .filter(|(a, b, _)| ist_drin(*a) && ist_drin(*b))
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
            fest: gelegt.fest.get(i).copied().unwrap_or(false),
            plaetze: gelegt.plaetze.get(i).cloned().unwrap_or_default(),
        });
    }
    let nummer = |i: usize| nr.get(i).copied().flatten();
    let mut innen = Vec::new();
    let mut stummel = Vec::new();
    for (i, (a, b, art)) in verbindungen.into_iter().enumerate() {
        match (nummer(a), nummer(b)) {
            (Some(a), Some(b)) => innen.push(Verbindung {
                a,
                b,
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
            ursprung: gelegt.ursprung,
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
fn zeichne_ebene<E: Ebene>(
    netz: &Modell<E>,
    el: &Elemente<E>,
    modell: &Modell,
    ersatz: Zeilen,
    anfrage: &EbenenAnfrage,
    lagen: &Lagen,
    grenze: usize,
) -> (Ebeneninhalt, Vec<(Bezug<E>, KnotenNr)>) {
    let elemente = el.groessen.len()
        + el.bloecke.len()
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
    inhalt(
        zeichne(netz, el, modell, ersatz),
        anfrage.fenster.as_ref(),
        anfrage.um.as_deref(),
        lagen,
        &anfrage.ebene,
        grenze,
    )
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
) -> Verwendungswerte {
    let werte = bezuege
        .iter()
        .filter_map(|(bezug, nr)| {
            let wert = match *bezug {
                Bezug::Groesse(g) => werte.groesse(modell.name(groesse(g)?)?),
                Bezug::Block(b) => werte.block(modell.block(block(b)?)?.name()),
                Bezug::Auswahl(_) | Bezug::Teil(_) | Bezug::Werkzeug(_) => None,
            }?;
            Some((*nr, wert))
        })
        .collect();
    Verwendungswerte {
        pfad,
        werte,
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

/// Werte der Größen in Teilen, die Blöcke der Ebene verwenden, für die Verwendung `pfad`.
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
                let (inhalt, bezuege) =
                    zeichne_ebene(modell, &el, modell, ersatz, anfrage, &geladen.lagen, grenze);
                let werte = beantwortet.map(|r| {
                    r.map(|(frage, antwort, ausschnitt)| {
                        let w = Werte::neu(frage, antwort.as_ref(), ausschnitt);
                        let mut v =
                            verwendungswerte(TeilPfad::neu(""), modell, &bezuege, &w, Some, Some);
                        v.in_teilen = in_teilen(modell, &inhalt, &v.pfad, &w);
                        v.nachweise_in_teilen = nachweise_in_teilen(&inhalt, &v.pfad, &w);
                        vec![v]
                    })
                });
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
        let alle = oberste
            .groessen
            .iter()
            .filter_map(|g| modell.groesse(*g))
            .chain(hier.iter().flat_map(|b| b.groessen().map(|(_, g)| g)));
        for g in alle {
            if gesehen.insert(g.name()) {
                groessen.push(groesse_angaben(g, Herkunft::direkt(g.name())));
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
    /// `liste` und dazu die Bausteine der Bibliotheken des Ordners, die die Datei `ort`
    /// noch nicht kennt: Beim Einsetzen kommt die `use`-Zeile dazu. Ohne Dateien, die
    /// `ort` (mittelbar) nutzen, sonst entstünde ein Kreis.
    fn mit_weiteren(
        &self,
        ort: &DateiPfad,
        mut liste: Vec<protokoll::Bausteinwahl>,
    ) -> Vec<protokoll::Bausteinwahl> {
        let mut dateien: Vec<(&DateiPfad, &Datei)> = self
            .dateien
            .iter()
            // Nur Bibliotheken: Eine genutzte Datei darf nur Bausteine und `use` enthalten.
            .filter(|(p, d)| *p != ort && matches!(d.art, Dateiart::Bibliothek))
            .map(|(p, d)| (p, d.as_ref()))
            .collect();
        dateien.sort_by_key(|(p, _)| *p);
        for (pfad, datei) in dateien {
            let Some(g) = &datei.geladen else {
                continue;
            };
            let m = g.modell();
            let nutzt_ort = m
                .bausteine()
                .iter()
                .any(|(_, b)| genutzte_datei(pfad, m, b.datei().nummer()) == *ort);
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
                });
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
            }
        })
        .collect();
    liste.sort_by(|a, b| {
        (a.aus.is_some(), a.name.als_str()).cmp(&(b.aus.is_some(), b.name.als_str()))
    });
    liste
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
fn genutzte_datei(gelesen: &DateiPfad, modell: &Modell, nummer: usize) -> DateiPfad {
    if nummer == wirknetz_kern::textstelle::Datei::HAUPT.nummer() {
        return gelesen.clone();
    }
    modell
        .dateien()
        .get(nummer)
        .and_then(|relativ| crate::lesen::im_ordner_von(gelesen, relativ))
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
    let mut liste: Vec<Findzeile> = zeichne(modell, &Elemente::oberste(modell), modell, ersatz)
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
        let oben = zeichne(modell, &Elemente::oberste(modell), modell, ersatz);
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
                    || oben.verbindungen.iter().any(|(a, b, art)| {
                        *art == Verbindungsart::Port
                            && ((*a == i && legt_fest(*b)) || (*b == i && legt_fest(*a)))
                    })
            };
            for (i, r) in oben.roh.iter().enumerate() {
                if let Ebenenelement::Groesse(g) = &r.element
                    && g.art == protokoll::Art::Folgt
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
            let Ok(antwort) = self.frage(&frage) else {
                continue;
            };
            let w = Werte::neu(&frage, Some(&antwort), HashMap::new());
            in_teilen_alle.extend(
                in_teilen(modell, inhalt, &pfad, &w)
                    .into_iter()
                    .filter(|(n, _, _)| n.als_str().starts_with(&vorne)),
            );
            nachweise_alle.extend(
                nachweise_in_teilen(inhalt, &pfad, &w)
                    .into_iter()
                    .filter(|(n, _)| n.als_str() == name),
            );
        }
        let in_teilen = in_teilen_alle
            .into_iter()
            .filter(|(n, _, _)| im_symbol.iter().any(|s| s == n.als_str()))
            .collect();
        let nachweise_in_teilen = nachweise_alle;
        Some(Verwendungswerte {
            pfad,
            werte: Vec::new(),
            in_teilen,
            nachweise_in_teilen,
        })
    }
}
