//! Kataloge und Auswahlen bearbeiten: Zellen, Zeilen und Spalten.
//!
//! Im Gitter der Kataloge ist jede Zelle ein Wert einer Zeile unter `variants Name: a, b`.
//! Die Befehle ändern nur die Zeilen des Katalogs und in ihnen nur, was sie betrifft; alle
//! anderen Werte, die Abstände und die Kommentare bleiben zeichengenau:
//! - [`Quelltext::setze_katalogzelle`] ersetzt einen Wert, so wie er übergeben wird
//!   (`355e6` wird nicht zu `355000000`),
//! - [`Quelltext::fuege_katalogzeile_ein`] legt eine Zeile an, eingerückt und in den
//!   Spalten ihrer Nachbarzeile,
//! - [`Quelltext::entferne_katalogzeile`] entfernt eine Zeile und meldet, wer sie wählt,
//! - [`Quelltext::fuege_katalogspalte_ein`] und [`Quelltext::entferne_katalogspalte`]
//!   nehmen eine Größe als Spalte dazu oder heraus (die Größe selbst bleibt).
//!
//! Zeilen anlegen und entfernen geht auch für die Tabelle ohne Spalten `variants Name`, deren
//! Zeilen die Einträge ihrer einen Zeile sind; Zellen und Spalten hat sie nicht
//! ([`Aenderungsfehler::KeinKatalog`]). Ein neuer Katalog oder eine neue Auswahl ist ein
//! Entwurf ([`crate::entwurf::Entwurf::Katalog`]), umbenannt wird mit
//! [`crate::umbenennen::benenne_um`] (auch eine Zeile, mit allen Wahlen), entfernt mit
//! [`Quelltext::entferne`]. Wo die Zellen im Text stehen, sagt
//! [`crate::Modell::katalogstellen`].
//!
//! Die Befehle lesen kein Modell und sind linear in der Länge des Texts. Sie prüfen am
//! Text: Der Katalog ist da und lesbar (jede Zeile `name: wert, ...` mit einem Wert je
//! Spalte), Zeile und Spalte gibt es (oder noch nicht), ein Wert ist eine Zahl, wie der
//! Leser sie in einem Katalog liest, eine neue Spalte ist eine Größe der Ebene. Bei einem
//! Fehler ist der Quelltext unverändert.
//!
//! Kein Befehl hinterlässt einen neuen Lesefehler. Darum ziehen die Befehle für Zeilen mit,
//! was die Zeilen eines Katalogs nennen muss oder nicht mehr nennen darf:
//! - Eine Stufentabelle `per Katalog` nennt in ihrer Zeile `per:` genau die Zeilen des
//!   Katalogs. Eine neue Zeile bekommt dort ihre Spalte neben der einer Vorlagezeile, mit
//!   deren Werten (zum Prüfen genannt in [`Katalogzeile::tabellen`]); mit einer entfernten
//!   Zeile geht ihre Spalte heraus ([`Zeilenverlust::tabellen`]).
//! - Ein Punkt, der eine entfernte Zeile wählt, verliert diese Wahl
//!   ([`Zeilenverlust::wahlen`]). Eine gespeicherte Frage behält ihre; dort ist sie beim
//!   Lesen ein Hinweis.
//! - Nennt die Bedingung eines Fallblocks die Zeile (`if Werkstoff is S235`), wird sie
//!   nicht entfernt ([`Aenderungsfehler::ZeileInBedingung`]).
//!
//! Was das Entfernen einer Zeile nach sich zieht, sagt vorab und ohne Änderung
//! [`Quelltext::folgen_ohne_katalogzeile`].

mod tabellen;

pub use tabellen::{Kopfspalte, Variantentext, Zeilentext, Zellentext};

use super::punkte::Punktzeile;
use super::teile::ersetzt;
use super::{Aenderungsfehler, Elementart, Platz, Quelltext, Stueck, gliedere, kopfname_stueck};
use super::{kopfart, rohzeilen};
use crate::ausdruck::{gefaltet, lies_zahl};
use crate::lesen::{erstes_wort, ohne_kommentar};
use crate::textstelle::{Stelle, Textort};
use crate::verzeichnis::{Auskunft, Ziel};
use crate::zeilenname::{geschrieben, ist_name, ist_zeilenname, ohne_anfuehrungszeichen, teile};

/// Wo eine neue Zeile eines Katalogs oder einer Auswahl hinkommt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zeilenort<'a> {
    /// Direkt hinter die Zeile mit diesem Namen.
    Nach(&'a str),
    /// Hinter die letzte Zeile.
    AmEnde,
}

/// Das Ergebnis von [`Quelltext::fuege_katalogzeile_ein`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Katalogzeile {
    /// Platz des Katalogs oder der Auswahl.
    pub platz: Platz,
    /// Die Namen der Stufentabellen `per Katalog` der Ebene, die eine Spalte für die neue
    /// Zeile bekommen haben, mit den Werten der Vorlagezeile: Diese Werte sind zu prüfen.
    pub tabellen: Vec<String>,
}

/// Wer eine Zeile eines Katalogs oder einer Auswahl nennt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wahlort {
    /// Ein Punkt mit diesem Namen wählt sie (`Werkstoff = S235`).
    Punkt(String),
    /// Eine gespeicherte Frage mit diesem Namen nennt sie (`known Werkstoff = S235` oder
    /// eine Bedingung in einem ihrer Fallblöcke).
    Frage(String),
    /// Ein Block mit diesem Namen nennt sie in der Bedingung eines Falls
    /// (`if Werkstoff is S235`).
    Block(String),
}

/// Eine Stelle, die eine entfernte Zeile nennt oder nannte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wahlstelle {
    /// Wer sie nennt.
    pub ort: Wahlort,
    /// In einer Frage und in einem Block der Name der Zeile. In einem Punkt die Stelle,
    /// an der das entfernte Paar stand (Länge 0). In [`Zeilenverlust`] gilt sie im Text
    /// nach dem Entfernen, in [`Aenderungsfehler::ZeileInBedingung`] im unveränderten.
    pub stelle: Stelle,
}

/// Was das Entfernen einer Zeile nach sich zieht: das Ergebnis von
/// [`Quelltext::entferne_katalogzeile`] und von [`Quelltext::folgen_ohne_katalogzeile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zeilenverlust {
    /// Platz des Katalogs oder der Auswahl.
    pub platz: Platz,
    /// Die Stellen dieser Datei, die die Zeile wählten, in der Reihenfolge des Texts:
    /// Punkte ([`Wahlort::Punkt`]), aus denen das Paar der Wahl entfernt ist, und
    /// gespeicherte Fragen ([`Wahlort::Frage`]), die bleiben, wie sie sind; das Lesen
    /// meldet sie dort als Hinweis.
    pub wahlen: Vec<Wahlstelle>,
    /// Die Namen der Stufentabellen `per Katalog` der Ebene, aus denen die Spalte der
    /// Zeile entfernt ist.
    pub tabellen: Vec<String>,
}

/// Bytes eines Stücks im Text seines Katalogs.
type Bytes = (usize, usize);

/// Eine Zeile `name: wert, ...` unter einem Katalog.
struct Reihe {
    /// Die ganze Zeile mit ihrem Zeilenende.
    zeile: Bytes,
    /// Der Name, wie er dasteht, mit seinen Anführungszeichen.
    name: Bytes,
    /// Der Name, gefaltet und ohne Anführungszeichen.
    gefaltet: String,
    werte: Vec<Bytes>,
}

/// Der Text einer Variantentabelle, zerlegt.
struct Tabelle {
    /// Ob der Kopf Spalten hat (`variants Name: a, b`); ohne (`variants Name`) ist die
    /// Tabelle eine Auswahl, ihre Zeilen tragen nur ihren Namen.
    ist_katalog: bool,
    /// Der Name, wie er im Kopf steht.
    name: String,
    /// Byte hinter dem Doppelpunkt des Kopfs; ohne Spalten hinter dem Namen.
    nach_doppelpunkt: usize,
    /// Die Spalten im Kopf, je mit ihrer Einheit, Beschreibung und was sonst dahinter steht.
    kopf: Vec<Bytes>,
    /// Bytes des Texts der Spalten im Kopf, vom ersten Eintrag bis hinter den letzten, über
    /// die Zeilen eines umbrochenen Kopfs.
    kopftext: Bytes,
    /// Wie viele Zeilen des Texts (ab der ersten mit Inhalt) der Kopf einnimmt.
    kopfzeilen: usize,
    /// Die Zeilen unter dem Kopf.
    reihen: Vec<Reihe>,
    /// Je Zeile des Texts ihre Bytes mit Zeilenende und ob sie nur ein Kommentar ist.
    zeilen: Vec<(Bytes, bool)>,
}

fn spanne(ganz: &str, teil: &str) -> Bytes {
    let von = teil.as_ptr().addr().saturating_sub(ganz.as_ptr().addr());
    (von, von + teil.len())
}

/// Die Einträge einer Liste `a, b, c` als Bytes von `integer`; `None` bei einem leeren Eintrag.
/// Ein Zeilenname in Anführungszeichen ist mit ihnen ein Eintrag, auch mit Komma darin.
/// Eine leere Liste hat keine Einträge.
fn liste(ganz: &str, text: &str) -> Option<Vec<Bytes>> {
    if text.trim().is_empty() {
        return Some(Vec::new());
    }
    teile(text, ',')
        .map(|e| {
            let e = e.trim();
            (!e.is_empty()).then(|| spanne(ganz, e))
        })
        .collect()
}

/// Die Einträge im Kopf einer Tabelle als Bytes: der Text der Spalten in `bytes`.
fn kopfliste(ganz: &str, (von, bis): Bytes) -> Option<Vec<Bytes>> {
    let text = ganz.get(von..bis)?;
    Some(
        crate::lesen::kopfeintraege(text)
            .into_iter()
            .map(|e| spanne(ganz, e))
            .collect(),
    )
}

impl Tabelle {
    /// Zerlegt den Text eines Stücks `variants`. `None`, wenn eine Zeile nicht
    /// `name: wert, ...` (ohne Spalten: `name`) ist, ein Eintrag leer ist oder eine Zeile
    /// nicht einen Wert je Spalte hat.
    fn lies(text: &str) -> Option<Self> {
        let mut tabelle: Option<Self> = None;
        let mut zeilen = Vec::new();
        let mut von = 0;
        // Der Kopf bricht nach einem Komma um: Die Zeilen dazu gehören zu ihm.
        let mut kopf_offen = false;
        for zeile in text.split_inclusive('\n') {
            let bytes = (von, von + zeile.len());
            von = bytes.1;
            let ohne_ende = zeile.trim_end_matches(['\n', '\r']);
            let inhalt = ohne_kommentar(ohne_ende).trim();
            zeilen.push((bytes, inhalt.is_empty() && !ohne_ende.trim().is_empty()));
            if inhalt.is_empty() {
                continue;
            }
            if kopf_offen && let Some(tabelle) = &mut tabelle {
                let bis = spanne(text, inhalt).1;
                tabelle.kopftext.1 = bis;
                tabelle.kopf = kopfliste(text, tabelle.kopftext)?;
                tabelle.kopfzeilen += 1;
                kopf_offen = inhalt.ends_with(',');
                continue;
            }
            let Some(tabelle) = &mut tabelle else {
                let (_, rest) = erstes_wort(inhalt);
                let (name, nach) = crate::lesen::tabellenkopf(rest);
                tabelle = Some(Self {
                    ist_katalog: nach.is_some(),
                    name: name.to_owned(),
                    nach_doppelpunkt: match nach {
                        Some(nach) => spanne(text, nach).0,
                        None => spanne(text, name).1,
                    },
                    kopf: match nach {
                        Some(nach) => kopfliste(text, spanne(text, nach))?,
                        None => Vec::new(),
                    },
                    kopftext: nach.map_or((0, 0), |nach| spanne(text, nach)),
                    kopfzeilen: 1,
                    reihen: Vec::new(),
                    zeilen: Vec::new(),
                });
                kopf_offen = nach.is_some() && inhalt.ends_with(',');
                continue;
            };
            let (name, werte) = match crate::lesen::tabellenzeile(inhalt) {
                (name, Some(werte)) => (name, liste(text, werte)?),
                (name, None) => (name, Vec::new()),
            };
            if werte.len() != tabelle.kopf.len() {
                return None;
            }
            tabelle.reihen.push(Reihe {
                zeile: bytes,
                name: spanne(text, name.trim()),
                gefaltet: gefaltet(ohne_anfuehrungszeichen(name)).into_owned(),
                werte,
            });
        }
        let mut tabelle = tabelle?;
        tabelle.zeilen = zeilen;
        Some(tabelle)
    }

    /// Nummer des Eintrags im Kopf mit diesem gefalteten Namen (ohne Anführungszeichen).
    fn im_kopf(&self, text: &str, name: &str) -> Option<usize> {
        self.kopf.iter().position(|&(von, bis)| {
            text.get(von..bis)
                .is_some_and(|e| ist_name(crate::lesen::tabellenspalte(e).0, name))
        })
    }

    /// Nummer der Zeile mit diesem gefalteten Namen.
    fn zeile(&self, name: &str) -> Option<usize> {
        self.reihen.iter().position(|r| r.gefaltet == name)
    }

    /// Zahl der Zeilen.
    fn zeilenzahl(&self) -> usize {
        self.reihen.len()
    }

    /// Die Bytes des Namens der Zeile mit dieser Nummer.
    fn zeilenname(&self, nummer: usize) -> Option<Bytes> {
        self.reihen.get(nummer).map(|r| r.name)
    }
}

/// Der Text einer Liste ohne ihren Eintrag `k`, mit dem Komma davor oder, beim ersten, dem
/// danach; `leer_ab` ist das Byte, ab dem beim einzigen Eintrag entfernt wird.
fn ohne_eintrag(text: &str, eintraege: &[Bytes], k: usize, leer_ab: usize) -> Option<String> {
    let eintrag = eintraege.get(k)?;
    let davor = k.checked_sub(1).and_then(|i| eintraege.get(i));
    let (von, bis) = match (davor, eintraege.get(k + 1)) {
        (Some(davor), _) => (davor.1, eintrag.1),
        (None, Some(danach)) => (eintrag.0, danach.0),
        (None, None) => (leer_ab, eintrag.1),
    };
    Some(ersetzt(text, von, bis, ""))
}

/// Ob der Leser `wert` in einer Tabelle als endliche Zahl liest (auch `2*pi`), wahlweise
/// mit eigener Einheit (`235[MPa]`); ob die Einheit passt, prüft erst das Lesen.
fn ist_wert(wert: &str) -> bool {
    let zahl = crate::wertangabe::teile(wert).0;
    !wert.contains([',', '#', '\n', '\r'])
        && (zahl.parse::<f64>().is_ok_and(f64::is_finite) || lies_zahl(zahl).is_ok())
}

/// Ob ein Text eine Zelle einer Variantentabelle sein kann: eine Zahl wie bei
/// [`ist_wert`], eine Formel über Namen (`b*h`, `area(Rohr)`) oder ein Zeilenname einer
/// Tabelle in der Spalte (`Rohr`, `"6204"`). Ob die Namen passen, sagt das Lesen des
/// Modells; hier zählt nur, dass die Zelle für sich steht.
fn ist_zelle(wert: &str) -> bool {
    if let Some(innen) = wert.strip_prefix('"').and_then(|w| w.strip_suffix('"')) {
        return !innen.contains(['"', '\n', '\r']) && ist_zeilenname(innen);
    }
    if wert.is_empty() || wert.contains([',', '#', '\n', '\r']) {
        return false;
    }
    if ist_wert(wert) || ist_streuende_zahl(wert) || ist_freie_zelle(wert) {
        return true;
    }
    // Eine Formel: Jeder Name gilt als Größe; Funktionen der Werkzeuge (`area(Rohr)`)
    // kennt erst das Modell.
    let jeder_name = |_: &str| crate::id::Kennung::aus_nummer(0);
    // Ohne Namen ist es eine Zahl und muss als solche gelten (`1/0` nicht).
    match crate::ausdruck::lies::<crate::id::Modellebene, _>(wert, &jeder_name) {
        Ok(formel) => !formel.groessen().is_empty(),
        Err(fehler) => matches!(
            fehler,
            crate::ausdruck::FormelFehler::UnbekannteFunktion { .. }
        ),
    }
}

/// Eine streuende Zahl `210±5`, `210±2%` oder `210+-5`: ein Wert, dann eine Abweichung als
/// Zahl (mit `%` oder in einer Einheit); ob die Abweichung zulässig ist, sagt das Lesen.
fn ist_streuende_zahl(wert: &str) -> bool {
    let Some((links, rechts)) = wert.split_once('±').or_else(|| wert.split_once("+-")) else {
        return false;
    };
    let (rechts, links) = (rechts.trim(), links.trim());
    let zahl = rechts.strip_suffix('%').map_or(rechts, str::trim);
    ist_wert(links) && ist_wert(zahl.trim_start_matches('-'))
}

/// Eine freie Zelle: `-`, ein Bereich `12..40`, `12..`, `..40` oder eine Reihe `from (1, 2)`.
fn ist_freie_zelle(wert: &str) -> bool {
    let w = wert.trim();
    if w == "-" {
        return true;
    }
    if let Some(liste) = w.strip_prefix("from").map(str::trim) {
        let innen = liste
            .strip_prefix('(')
            .and_then(|l| l.strip_suffix(')'))
            .unwrap_or(liste);
        return !innen.is_empty() && innen.split(',').all(|z| ist_wert(z.trim()));
    }
    w.split_once("..").is_some_and(|(von, bis)| {
        let (von, bis) = (von.trim(), bis.trim());
        (!von.is_empty() || !bis.is_empty())
            && (von.is_empty() || ist_wert(von))
            && (bis.is_empty() || ist_wert(bis))
    })
}

/// Zahl der Zeichen von `text` zwischen zwei Bytes.
fn zeichen(text: &str, von: usize, bis: usize) -> usize {
    text.get(von..bis).map_or(0, |t| t.chars().count())
}

/// Die Zeilen einer Stufentabelle unter ihrem Kopf: je Zeile ihre Einträge und ob sie die
/// Zeile `per:` ist. `None`, wenn eine Zeile keinen Doppelpunkt oder einen leeren Eintrag
/// hat, die Zeile `per:` fehlt oder nicht jede Zeile so viele Einträge hat wie sie.
fn stufenzeilen(text: &str) -> Option<Vec<(bool, Vec<Bytes>)>> {
    let mut zeilen = Vec::new();
    for zeile in text
        .lines()
        .skip_while(|z| ohne_kommentar(z).trim().is_empty())
        .skip(1)
    {
        let inhalt = ohne_kommentar(zeile).trim();
        if inhalt.is_empty() {
            continue;
        }
        let (vor, nach) = inhalt.split_once(':')?;
        zeilen.push((vor.trim() == "per", liste(text, nach)?));
    }
    let spalten = zeilen.iter().find(|(je, _)| *je)?.1.len();
    zeilen
        .iter()
        .all(|(_, e)| e.len() == spalten)
        .then_some(zeilen)
}

/// Nummer der Spalte einer Stufentabelle für die Zeile `name` (gefaltet) des Katalogs.
fn stufenspalte(text: &str, zeilen: &[(bool, Vec<Bytes>)], name: &str) -> Option<usize> {
    let (_, je) = zeilen.iter().find(|(je, _)| *je)?;
    je.iter()
        .position(|&(von, bis)| text.get(von..bis).is_some_and(|e| ist_name(e, name)))
}

/// Der Text einer Stufentabelle mit einer Spalte für die Zeile `name` (wie sie im Text
/// steht, mit ihren Anführungszeichen) hinter der Spalte
/// der Zeile `vorlage` (gefaltet), mit deren Werten und in deren Breite. `None`, wenn die
/// Tabelle nicht lesbar ist oder die Vorlage nicht nennt.
fn stufen_mit_spalte(text: &str, vorlage: &str, name: &str) -> Option<String> {
    let zeilen = stufenzeilen(text)?;
    let k = stufenspalte(text, &zeilen, vorlage)?;
    // Hinter der letzten Spalte: alle neuen Einträge in einer Spalte.
    let anfang = |von: usize| {
        text.get(..von)
            .and_then(|t| t.rfind('\n'))
            .map_or(0, |i| i + 1)
    };
    let hinten = zeilen
        .iter()
        .filter_map(|(_, e)| e.last())
        .map(|&(_, bis)| zeichen(text, anfang(bis), bis) + 2)
        .max()?;
    let mut neu = text.to_owned();
    for (je, eintraege) in zeilen.iter().rev() {
        let &(von, bis) = eintraege.get(k)?;
        let wert = if *je { name } else { text.get(von..bis)? };
        if let Some(&(naechster, _)) = eintraege.get(k + 1) {
            // So breit wie die Spalte der Vorlage, mindestens ein Leerzeichen.
            let breite = zeichen(text, von, naechster);
            let luecke = breite.saturating_sub(wert.chars().count() + 1).max(1);
            neu.insert_str(naechster, &format!("{wert},{}", " ".repeat(luecke)));
        } else {
            let luecke = hinten
                .saturating_sub(zeichen(text, anfang(bis), bis) + 1)
                .max(1);
            neu.insert_str(bis, &format!(",{}{wert}", " ".repeat(luecke)));
        }
    }
    Some(neu)
}

/// Der Text einer Stufentabelle ohne die Spalte der Zeile `name` (gefaltet). `None`, wenn
/// die Tabelle nicht lesbar ist, die Zeile nicht nennt oder nur diese Spalte hat.
fn stufen_ohne_spalte(text: &str, name: &str) -> Option<String> {
    let zeilen = stufenzeilen(text)?;
    let k = stufenspalte(text, &zeilen, name)?;
    let mut neu = text.to_owned();
    for (_, eintraege) in zeilen.iter().rev() {
        if eintraege.len() < 2 {
            return None;
        }
        let &(von, bis) = eintraege.get(k)?;
        let bytes = match eintraege.get(k + 1) {
            Some(&(naechster, _)) => von..naechster,
            None => eintraege.get(k.checked_sub(1)?)?.1..bis,
        };
        neu.replace_range(bytes, "");
    }
    Some(neu)
}

/// Der gefundene Katalog: sein Platz, sein Text und seine Zerlegung.
struct Gefunden {
    platz: Platz,
    ebene: Option<String>,
    text: String,
    tabelle: Tabelle,
}

impl Gefunden {
    fn unlesbar(&self) -> Aenderungsfehler {
        Aenderungsfehler::KatalogUnlesbar {
            name: self.tabelle.name.clone(),
        }
    }

    fn keine_zeile(&self, zeile: &str) -> Aenderungsfehler {
        Aenderungsfehler::KeineZeile {
            auswahl: self.tabelle.name.clone(),
            zeile: zeile.trim().to_owned(),
        }
    }

    /// Fehler, wenn es eine Auswahl ohne Spalten ist.
    fn als_katalog(&self) -> Result<(), Aenderungsfehler> {
        if self.tabelle.ist_katalog {
            Ok(())
        } else {
            Err(Aenderungsfehler::KeinKatalog {
                name: self.tabelle.name.clone(),
            })
        }
    }

    /// Nummer der Spalte mit diesem Namen.
    fn spalte(&self, groesse: &str) -> Result<usize, Aenderungsfehler> {
        self.tabelle
            .im_kopf(&self.text, &gefaltet(groesse.trim()))
            .ok_or_else(|| Aenderungsfehler::KeineSpalte {
                katalog: self.tabelle.name.clone(),
                groesse: groesse.trim().to_owned(),
            })
    }

    /// Prüft Zahl und Lesbarkeit von Werten.
    fn pruefe_werte(&self, werte: &[&str], erwartet: usize) -> Result<(), Aenderungsfehler> {
        if werte.len() != erwartet {
            return Err(Aenderungsfehler::FalscheWertezahl {
                katalog: self.tabelle.name.clone(),
                erwartet,
                gefunden: werte.len(),
            });
        }
        match werte.iter().find(|w| !ist_zelle(w.trim())) {
            Some(wert) => Err(Aenderungsfehler::KeineZahl {
                groesse: self.tabelle.name.clone(),
                wert: wert.trim().to_owned(),
            }),
            None => Ok(()),
        }
    }
}

/// Das ausgerechnete Entfernen einer Zeile.
struct OhneZeile {
    verlust: Zeilenverlust,
    gefunden: Gefunden,
    /// Der neue Text des Katalogs.
    katalog: String,
    /// Die neuen Texte der Punkte und Stufentabellen nach ihrem Platz.
    texte: Vec<(usize, String)>,
}

/// Die Größen, die der Kopf einer Tabelle erklärt (Einträge mit Einheit), je als gefalteter
/// Name und Text einer gedachten `quantity`-Zeile.
pub(super) fn kopfgroessen(text: &str) -> Vec<(String, String)> {
    let Some(tabelle) = Tabelle::lies(text) else {
        return Vec::new();
    };
    tabelle
        .kopf
        .iter()
        .filter_map(|&(von, bis)| text.get(von..bis))
        .filter(|e| crate::lesen::tabellenspalte(e).1.is_some())
        .map(|e| {
            (
                gefaltet(crate::lesen::tabellenspalte(e).0).into_owned(),
                format!("quantity {e}"),
            )
        })
        .collect()
}

impl Quelltext {
    /// Der Text der Zeile `quantity …` der Größe `name`: ihre eigene Zeile oder, wenn der Kopf
    /// einer Tabelle sie erklärt, der Eintrag im Kopf mit dem Wort davor.
    #[must_use]
    pub fn groessentext(&self, name: &str, baustein: Option<&str>) -> Option<String> {
        if let Some(platz) = self.finde(Elementart::Groesse, name, baustein) {
            return self.stueck(platz).map(|s| s.text().to_owned());
        }
        let platz = self.tabelle_der_groesse(name, baustein)?;
        let text = self.stueck(platz)?.text();
        let name = gefaltet(name.trim());
        kopfgroessen(text)
            .into_iter()
            .find(|(n, _)| *n == name.as_ref())
            .map(|(_, t)| t)
    }

    /// Ersetzt den Eintrag der Größe `name` im Kopf ihrer Tabelle durch `eintrag`
    /// (`name [Einheit] Bereich "Beschreibung"`, ohne das Wort `quantity`) und gibt den Platz
    /// der Tabelle. Die Zellen bleiben, wie sie stehen.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`], wenn kein Kopf die Größe erklärt;
    /// [`Aenderungsfehler::KatalogUnlesbar`] für einen Eintrag ohne Einheit oder mit Zeilenumbruch.
    pub fn ersetze_kopfgroesse(
        &mut self,
        ebene: Option<&str>,
        name: &str,
        eintrag: &str,
    ) -> Result<Platz, Aenderungsfehler> {
        let unbekannt = || Aenderungsfehler::UnbekannterName {
            name: name.trim().to_owned(),
        };
        let platz = self
            .tabelle_der_groesse(name, ebene)
            .ok_or_else(unbekannt)?;
        let tabellenname = self
            .stuecke
            .get(platz.0)
            .and_then(|s| s.schluessel())
            .map(|k| k.name.clone())
            .ok_or_else(unbekannt)?;
        let gefunden = self.katalog(ebene, &tabellenname)?;
        let eintrag = eintrag.trim();
        if crate::lesen::tabellenspalte(eintrag).1.is_none() || eintrag.contains(['\n', '\r']) {
            return Err(gefunden.unlesbar());
        }
        let nr = gefunden
            .tabelle
            .im_kopf(&gefunden.text, &gefaltet(name.trim()))
            .ok_or_else(unbekannt)?;
        let &(von, bis) = gefunden
            .tabelle
            .kopf
            .get(nr)
            .ok_or_else(|| gefunden.unlesbar())?;
        self.setze_katalog(&gefunden, &ersetzt(&gefunden.text, von, bis, eintrag))?;
        Ok(gefunden.platz)
    }

    /// Der Platz der Tabelle, in deren Kopf die Größe `name` erklärt ist (`variants T: name [E]`).
    #[must_use]
    pub fn tabelle_der_groesse(&self, name: &str, baustein: Option<&str>) -> Option<Platz> {
        let name = gefaltet(name.trim());
        let baustein = baustein.map(|b| gefaltet(b.trim()));
        self.stuecke
            .iter()
            .position(|s| {
                s.schluessel().is_some_and(|k| {
                    k.art == Elementart::Katalog && k.baustein.as_deref() == baustein.as_deref()
                }) && Tabelle::lies(&s.text).is_some_and(|t| t.im_kopf(&s.text, &name).is_some())
            })
            .map(Platz)
    }

    /// Sucht den Katalog oder die Auswahl `name` der Ebene und zerlegt den Text.
    fn katalog(&self, ebene: Option<&str>, name: &str) -> Result<Gefunden, Aenderungsfehler> {
        let ebene = self.ebene(ebene)?.map(|(baustein, _)| baustein);
        let gefaltet = gefaltet(name.trim());
        let (platz, stueck) = self
            .stuecke
            .iter()
            .enumerate()
            .find(|(_, s)| {
                s.schluessel().is_some_and(|k| {
                    matches!(k.art, Elementart::Katalog | Elementart::Auswahl)
                        && k.name == gefaltet.as_ref()
                        && k.baustein == ebene
                })
            })
            .ok_or_else(|| Aenderungsfehler::UnbekannterName {
                name: name.trim().to_owned(),
            })?;
        let tabelle =
            Tabelle::lies(&stueck.text).ok_or_else(|| Aenderungsfehler::KatalogUnlesbar {
                name: name.trim().to_owned(),
            })?;
        Ok(Gefunden {
            platz: Platz(platz),
            ebene,
            text: stueck.text.clone(),
            tabelle,
        })
    }

    /// Setzt den neuen Text des Katalogs an seinen Platz. Er muss ein Element bleiben
    /// (sonst gehört eine Zeile nicht mehr zu ihm); Leerzeilen und Kommentare, die nach
    /// einer entfernten letzten Zeile hinter ihm stehen, werden eigene Stücke.
    fn setze_katalog(&mut self, gefunden: &Gefunden, text: &str) -> Result<(), Aenderungsfehler> {
        let neu = gliedere(&rohzeilen(text), gefunden.ebene.clone());
        let elemente = neu.iter().filter(|s| s.schluessel().is_some()).count();
        if elemente != 1 || neu.first().is_none_or(|s| s.schluessel().is_none()) {
            return Err(Aenderungsfehler::KatalogUnlesbar {
                name: gefunden.tabelle.name.clone(),
            });
        }
        let platz = gefunden.platz.0;
        self.stuecke.splice(platz..=platz, neu);
        Ok(())
    }

    /// Setzt den Wert der Zeile `row` in der Spalte `spalte` (der Name ihrer Größe) des
    /// Katalogs `catalog` der Ebene (`ebene`: Name des Bausteins oder `None` für die
    /// oberste Ebene der Datei) und gibt den Platz des Katalogs. Der Wert steht danach so
    /// im Text, wie er übergeben wurde; nur er ändert sich. Kein Lesen des Modells, linear
    /// in der Länge des Texts.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für den Katalog,
    /// [`Aenderungsfehler::KeinKatalog`] für eine Auswahl ohne Spalten,
    /// [`Aenderungsfehler::KatalogUnlesbar`], [`Aenderungsfehler::KeineZeile`],
    /// [`Aenderungsfehler::KeineSpalte`], [`Aenderungsfehler::KeineZahl`]; für die Ebene
    /// wie [`Quelltext::fuege_entwurf_ein`]. Der Quelltext ist dann unverändert.
    pub fn setze_katalogzelle(
        &mut self,
        ebene: Option<&str>,
        katalog: &str,
        zeile: &str,
        spalte: &str,
        wert: &str,
    ) -> Result<Platz, Aenderungsfehler> {
        let gefunden = self.katalog(ebene, katalog)?;
        gefunden.als_katalog()?;
        let k = gefunden.spalte(spalte)?;
        let &(von, bis) = gefunden
            .tabelle
            .zeile(&gefaltet(zeile.trim()))
            .and_then(|z| gefunden.tabelle.reihen.get(z))
            .ok_or_else(|| gefunden.keine_zeile(zeile))?
            .werte
            .get(k)
            .ok_or_else(|| gefunden.unlesbar())?;
        let wert = wert.trim();
        if !ist_zelle(wert) {
            return Err(Aenderungsfehler::KeineZahl {
                groesse: spalte.trim().to_owned(),
                wert: wert.to_owned(),
            });
        }
        self.setze_katalog(&gefunden, &ersetzt(&gefunden.text, von, bis, wert))?;
        Ok(gefunden.platz)
    }

    /// Legt in einem Katalog die Zeile `name` (ohne Anführungszeichen, jeder Text nach
    /// [`crate::zeilenname`]; im Text steht er mit ihnen, wenn er sie braucht) mit einem Wert je Spalte an, in der
    /// Reihenfolge der Spalten, oder in einer Auswahl die Zeile `name` (dann ist `werte`
    /// leer). Die Zeile ist eingerückt wie ihre Nachbarzeile, ihre Werte stehen in deren
    /// Spalten, soweit sie hineinpassen.
    ///
    /// Jede Stufentabelle `per Katalog` der Ebene bekommt eine Spalte für die neue Zeile,
    /// hinter der Spalte der Vorlagezeile und mit deren Werten ([`Katalogzeile::tabellen`]
    /// nennt sie, die Werte sind zu prüfen). `vorlage` ist der Name der Vorlagezeile; ohne
    /// Angabe ist es die Zeile, hinter der eingefügt wird, bei [`Zeilenort::AmEnde`] die
    /// letzte. Ist `werte` in einem Katalog leer, bekommt die neue Zeile die Werte der
    /// Vorlagezeile, Zeichen für Zeichen wie sie dort getippt stehen (eine Kopie ändert
    /// keine Schreibweise). Kein Lesen des Modells, linear in der Länge des Texts.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für den Katalog,
    /// [`Aenderungsfehler::KatalogUnlesbar`], [`Aenderungsfehler::UngueltigerZeilenname`] und
    /// [`Aenderungsfehler::ZeileVergeben`] für den Namen, [`Aenderungsfehler::KeineZeile`]
    /// für den Ort oder die Vorlage, [`Aenderungsfehler::FalscheWertezahl`],
    /// [`Aenderungsfehler::KeineZahl`]; für die Ebene wie
    /// [`Quelltext::fuege_entwurf_ein`]. Der Quelltext ist dann unverändert.
    pub fn fuege_katalogzeile_ein(
        &mut self,
        ebene: Option<&str>,
        katalog: &str,
        name: &str,
        werte: &[&str],
        ort: Zeilenort<'_>,
        vorlage: Option<&str>,
    ) -> Result<Katalogzeile, Aenderungsfehler> {
        let gefunden = self.katalog(ebene, katalog)?;
        let (tabelle, text) = (&gefunden.tabelle, &gefunden.text);
        let name = name.trim();
        if !ist_zeilenname(name) {
            return Err(Aenderungsfehler::UngueltigerZeilenname {
                name: name.to_owned(),
            });
        }
        // So steht der Name im Text: mit Anführungszeichen, wenn er sie braucht.
        let im_text = geschrieben(name);
        if tabelle.zeile(&gefaltet(name)).is_some() {
            return Err(Aenderungsfehler::ZeileVergeben {
                auswahl: tabelle.name.clone(),
                zeile: name.to_owned(),
            });
        }
        let erwartet = if tabelle.ist_katalog {
            tabelle.kopf.len()
        } else {
            0
        };
        // Die Zeile, hinter die die neue kommt; `None` in einer Tabelle ohne Zeilen.
        let davor = match ort {
            Zeilenort::Nach(zeile) => Some(
                tabelle
                    .zeile(&gefaltet(zeile.trim()))
                    .ok_or_else(|| gefunden.keine_zeile(zeile))?,
            ),
            Zeilenort::AmEnde => tabelle.zeilenzahl().checked_sub(1),
        };
        // Die Vorlage: für die Spalten der Stufentabellen und, ohne eigene Werte, für
        // die Werte der neuen Zeile.
        let vorlage = match vorlage {
            Some(zeile) => Some(
                tabelle
                    .zeile(&gefaltet(zeile.trim()))
                    .ok_or_else(|| gefunden.keine_zeile(zeile))?,
            ),
            None => davor,
        };
        // Ohne Werte: die der Vorlage, Zeichen für Zeichen wie sie dort getippt stehen.
        let kopie: Option<Vec<&str>> = (tabelle.ist_katalog && werte.is_empty())
            .then(|| vorlage.and_then(|k| tabelle.reihen.get(k)))
            .flatten()
            .map(|reihe| {
                reihe
                    .werte
                    .iter()
                    .filter_map(|&(von, bis)| text.get(von..bis))
                    .collect()
            });
        let werte = kopie.as_deref().unwrap_or(werte);
        gefunden.pruefe_werte(werte, erwartet)?;
        let neu = self.mit_reihe(&gefunden, davor, &im_text, werte);
        let vorlage = vorlage
            .and_then(|k| tabelle.zeilenname(k))
            .and_then(|(von, bis)| text.get(von..bis))
            .map(|v| gefaltet(ohne_anfuehrungszeichen(v)).into_owned());
        let mut tabellen = Vec::new();
        let mut neue_tabellen = Vec::new();
        if let Some(vorlage) = &vorlage {
            for (platz, tabellenname) in
                self.stufentabellen_je(gefunden.ebene.as_deref(), &tabelle.name)
            {
                if let Some(mit) = self
                    .stuecke
                    .get(platz)
                    .and_then(|s| stufen_mit_spalte(&s.text, vorlage, &im_text))
                {
                    neue_tabellen.push((platz, mit));
                    tabellen.push(tabellenname);
                }
            }
        }
        self.setze_texte(neue_tabellen);
        self.setze_katalog(&gefunden, &neu)?;
        Ok(Katalogzeile {
            platz: gefunden.platz,
            tabellen,
        })
    }

    /// Setzt neue Texte an ihre Plätze; jeder bleibt ein Stück derselben Art.
    fn setze_texte(&mut self, texte: Vec<(usize, String)>) {
        for (platz, text) in texte {
            if let Some(stueck) = self.stuecke.get_mut(platz) {
                stueck.text = text;
            }
        }
    }

    /// Der Text des Katalogs mit einer neuen Reihe hinter der Reihe `davor` (oder hinter
    /// dem Kopf), in deren Einrückung und Spalten.
    fn mit_reihe(
        &self,
        gefunden: &Gefunden,
        davor: Option<usize>,
        name: &str,
        werte: &[&str],
    ) -> String {
        let (tabelle, text) = (&gefunden.tabelle, &gefunden.text);
        // Vorbild für Einrückung und Spalten: die Zeile davor, sonst die erste.
        let vorbild = davor
            .and_then(|k| tabelle.reihen.get(k))
            .or(tabelle.reihen.first());
        let mut zeile = match vorbild {
            Some(v) => text.get(v.zeile.0..v.name.0).unwrap_or_default().to_owned(),
            None => "  ".to_owned(),
        };
        zeile.push_str(name);
        if tabelle.ist_katalog {
            zeile.push(':');
        }
        for (k, wert) in werte.iter().enumerate() {
            if k > 0 {
                zeile.push(',');
            }
            let spalte = vorbild
                .and_then(|v| Some(zeichen(text, v.zeile.0, v.werte.get(k)?.0)))
                .unwrap_or(0);
            let jetzt = zeile.chars().count();
            zeile.push_str(&" ".repeat(spalte.saturating_sub(jetzt).max(1)));
            zeile.push_str(wert.trim());
        }
        zeile.push_str(self.zeilenende);
        // Hinter die Zeile davor; ohne Zeilen hinter die Kopfzeile.
        let stelle = match davor.and_then(|k| tabelle.reihen.get(k)) {
            Some(reihe) => reihe.zeile.1,
            None => tabelle
                .zeilen
                .iter()
                .find(|&&((von, bis), _)| (von..bis).contains(&tabelle.nach_doppelpunkt))
                .map_or(text.len(), |((_, bis), _)| *bis),
        };
        // Eine letzte Zeile ohne Zeilenende bekommt eins.
        let fehlt = stelle > 0 && !text.get(..stelle).is_some_and(|t| t.ends_with('\n'));
        if fehlt {
            zeile.insert_str(0, self.zeilenende);
            zeile.truncate(zeile.len() - self.zeilenende.len());
        }
        ersetzt(text, stelle, stelle, &zeile)
    }

    /// Platz und Name der Stufentabellen `per <katalog>` der Ebene, in der Reihenfolge des
    /// Texts.
    fn stufentabellen_je(&self, ebene: Option<&str>, katalog: &str) -> Vec<(usize, String)> {
        let katalog = gefaltet(katalog);
        self.stuecke
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.schluessel()
                    .is_some_and(|k| k.art == Elementart::Block && k.baustein.as_deref() == ebene)
            })
            .filter_map(|(platz, s)| {
                let kopf = s.text.lines().map(|z| ohne_kommentar(z).trim()).next()?;
                let (wort, rest) = erstes_wort(kopf);
                if wort != "steps" {
                    return None;
                }
                let (name, nach) = rest.split_once(':')?;
                let mut woerter = nach.split_whitespace().rev();
                let (auswahl, je) = (woerter.next()?, woerter.next()?);
                (je == "per" && gefaltet(auswahl) == katalog)
                    .then(|| (platz, name.trim().to_owned()))
            })
            .collect()
    }

    /// Entfernt die Zeile `row` des Katalogs oder der Auswahl `catalog`, mit einer
    /// Kommentarzeile direkt über ihr, und zieht mit, was sie nennt: Jeder Punkt der Datei,
    /// der sie wählt, verliert das Paar dieser Wahl, und aus jeder Stufentabelle `je
    /// Katalog` der Ebene geht ihre Spalte heraus. Gespeicherte Fragen, die sie wählen,
    /// bleiben stehen; das Lesen meldet sie dort als Hinweis. Das Ergebnis nennt alles
    /// ([`Zeilenverlust`]); vorab und ohne Änderung gibt es
    /// [`Quelltext::folgen_ohne_katalogzeile`].
    ///
    /// Nennt die Bedingung eines Fallblocks die Zeile, wird nichts entfernt. Die letzte
    /// Zeile bleibt, weil ein Katalog ohne Zeile nicht lesbar ist: Dann wird der Katalog
    /// entfernt ([`Quelltext::entferne`]). Kein Lesen des Modells, linear in der Länge des
    /// Texts; steht der Name der Zeile in einem Punkt, einer Frage oder einem Block, kostet
    /// das Suchen der Stellen ein [`crate::verzeichnis::Verzeichnis`] (etwa so viel wie
    /// ein Lesen).
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für den Katalog,
    /// [`Aenderungsfehler::KatalogUnlesbar`], [`Aenderungsfehler::KeineZeile`],
    /// [`Aenderungsfehler::LetzteZeile`], [`Aenderungsfehler::ZeileInBedingung`]; für die
    /// Ebene wie [`Quelltext::fuege_entwurf_ein`]. Der Quelltext ist dann unverändert.
    pub fn entferne_katalogzeile(
        &mut self,
        ebene: Option<&str>,
        katalog: &str,
        zeile: &str,
    ) -> Result<Zeilenverlust, Aenderungsfehler> {
        let ohne = self.ohne_katalogzeile(ebene, katalog, zeile)?;
        self.setze_texte(ohne.texte);
        self.setze_katalog(&ohne.gefunden, &ohne.katalog)?;
        Ok(ohne.verlust)
    }

    /// Was [`Quelltext::entferne_katalogzeile`] nach sich zöge, ohne etwas zu ändern: die
    /// Punkte, die ihre Wahl verlören, die Fragen, die die Zeile weiter nennten, und die
    /// Stufentabellen, die ihre Spalte verlören. Die Stellen gelten im Text nach dem
    /// Entfernen. Aufwand wie das Entfernen.
    ///
    /// # Errors
    /// Wie [`Quelltext::entferne_katalogzeile`]: Der Fehler sagt, warum die Zeile nicht
    /// entfernt würde.
    pub fn folgen_ohne_katalogzeile(
        &self,
        ebene: Option<&str>,
        katalog: &str,
        zeile: &str,
    ) -> Result<Zeilenverlust, Aenderungsfehler> {
        self.ohne_katalogzeile(ebene, katalog, zeile)
            .map(|ohne| ohne.verlust)
    }

    /// Rechnet das Entfernen einer Zeile aus, ohne den Quelltext zu ändern.
    fn ohne_katalogzeile(
        &self,
        ebene: Option<&str>,
        katalog: &str,
        zeile: &str,
    ) -> Result<OhneZeile, Aenderungsfehler> {
        let gefunden = self.katalog(ebene, katalog)?;
        let (tabelle, text) = (&gefunden.tabelle, &gefunden.text);
        let gesucht = gefaltet(zeile.trim());
        let nummer = tabelle
            .zeile(&gesucht)
            .ok_or_else(|| gefunden.keine_zeile(zeile))?;
        if tabelle.zeilenzahl() == 1 {
            return Err(Aenderungsfehler::LetzteZeile {
                auswahl: tabelle.name.clone(),
            });
        }
        let name = tabelle
            .zeilenname(nummer)
            .ok_or_else(|| gefunden.unlesbar())?;
        // Wo die Zeile genannt ist, vor dem Entfernen.
        let erste = self.erste_zeile(gefunden.platz.0);
        let zeile_im_stueck = text.get(..name.0).map_or(0, |t| t.matches('\n').count());
        let zeilenanfang = text
            .get(..name.0)
            .and_then(|t| t.rfind('\n'))
            .map_or(0, |i| i + 1);
        let ort = Textort {
            zeile: erste + zeile_im_stueck,
            spalte: zeichen(text, zeilenanfang, name.0) + 1,
        };
        // Das Verzeichnis kostet etwa so viel wie ein Lesen; es entsteht nur, wenn der Name
        // der Zeile überhaupt in einem Punkt, einer Frage oder einem Block steht.
        let genannt = self.stuecke.iter().any(|s| {
            s.schluessel().is_some_and(|k| {
                matches!(
                    k.art,
                    Elementart::Punkt | Elementart::Frage | Elementart::Block
                )
            }) && gefaltet(&s.text).contains(gesucht.as_ref())
        });
        let verwendungen = match genannt.then(|| self.verzeichnis().auskunft(ort)) {
            Some(Auskunft::Name(auskunft)) if matches!(auskunft.ziel, Ziel::Wert { .. }) => {
                auskunft.verwendungen
            }
            _ => Vec::new(),
        };
        let (katalog, entfernt) = {
            let reihe = tabelle
                .reihen
                .get(nummer)
                .ok_or_else(|| gefunden.unlesbar())?;
            // Kommentarzeilen direkt darüber gehen mit.
            let k = tabelle
                .zeilen
                .iter()
                .position(|(bytes, _)| *bytes == reihe.zeile)
                .unwrap_or(0);
            let mut ab = k;
            while ab > 0
                && tabelle
                    .zeilen
                    .get(ab - 1)
                    .is_some_and(|(_, kommentar)| *kommentar)
            {
                ab -= 1;
            }
            let von = tabelle.zeilen.get(ab).map_or(reihe.zeile.0, |(b, _)| b.0);
            (
                ersetzt(text, von, reihe.zeile.1, ""),
                (erste + ab, k + 1 - ab),
            )
        };
        // Die Stufentabellen je Katalog verlieren ihre Spalte.
        let mut texte = Vec::new();
        let mut tabellen = Vec::new();
        let je = self.stufentabellen_je(gefunden.ebene.as_deref(), &tabelle.name);
        for (platz, tabellenname) in &je {
            if let Some(ohne) = self
                .stuecke
                .get(*platz)
                .and_then(|s| stufen_ohne_spalte(&s.text, &gesucht))
            {
                texte.push((*platz, ohne));
                tabellen.push(tabellenname.clone());
            }
        }
        let behandelt: Vec<usize> = texte.iter().map(|(platz, _)| *platz).collect();
        let (wahlen, bedingungen) =
            self.wahlstellen(&verwendungen, entfernt, &behandelt, &mut texte);
        if !bedingungen.is_empty() {
            return Err(Aenderungsfehler::ZeileInBedingung {
                auswahl: tabelle.name.clone(),
                zeile: zeile.trim().to_owned(),
                stellen: bedingungen,
            });
        }
        Ok(OhneZeile {
            verlust: Zeilenverlust {
                platz: gefunden.platz,
                wahlen,
                tabellen,
            },
            gefunden,
            katalog,
            texte,
        })
    }

    /// Ordnet die Stellen, die eine Zeile nennen, ihren Stücken zu. Punkte verlieren das
    /// Paar der Wahl (ihr neuer Text kommt nach `texte`); Fragen bleiben; Blöcke außer den
    /// schon behandelten Stufentabellen (`behandelt`) sind Bedingungen, die das Entfernen
    /// hindern (zweite Liste, Stellen im unveränderten Text). Die Stellen der ersten Liste
    /// gelten nach dem Entfernen der Zeilen `entfernt` (erste Zeile und Zahl).
    fn wahlstellen(
        &self,
        stellen: &[Stelle],
        entfernt: (usize, usize),
        behandelt: &[usize],
        texte: &mut Vec<(usize, String)>,
    ) -> (Vec<Wahlstelle>, Vec<Wahlstelle>) {
        // Erste Zeile jedes Stücks.
        let mut anfang = Vec::with_capacity(self.stuecke.len());
        let mut zeile = 1;
        for stueck in &self.stuecke {
            anfang.push(zeile);
            zeile += stueck.text.matches('\n').count();
        }
        let name = |stueck: &Stueck| {
            let kopf = stueck
                .text
                .lines()
                .map(|z| ohne_kommentar(z).trim())
                .find(|z| !z.is_empty())?;
            let (wort, rest) = erstes_wort(kopf);
            Some(kopfname_stueck(kopfart(wort), rest).to_owned())
        };
        let verschoben = |stelle: Stelle| Stelle {
            zeile: if stelle.zeile >= entfernt.0 + entfernt.1 {
                stelle.zeile - entfernt.1
            } else {
                stelle.zeile
            },
            ..stelle
        };
        let mut wahlen = Vec::new();
        let mut bedingungen = Vec::new();
        // Je Punkt die Bytes seiner entfernten Paare, aufsteigend.
        let mut punkte: Vec<(usize, Vec<Bytes>)> = Vec::new();
        for &stelle in stellen {
            let Some(k) = anfang
                .partition_point(|&a| a <= stelle.zeile)
                .checked_sub(1)
            else {
                continue;
            };
            let Some((stueck, name)) = self.stuecke.get(k).and_then(|s| Some((s, name(s)?))) else {
                continue;
            };
            match stueck.schluessel().map(|s| s.art) {
                Some(Elementart::Frage) => wahlen.push(Wahlstelle {
                    ort: Wahlort::Frage(name),
                    stelle: verschoben(stelle),
                }),
                Some(Elementart::Block) if !behandelt.contains(&k) => {
                    bedingungen.push(Wahlstelle {
                        ort: Wahlort::Block(name),
                        stelle,
                    });
                }
                Some(Elementart::Punkt) => {
                    // Das Paar, dessen Wert an dieser Spalte beginnt.
                    let text = &stueck.text;
                    let byte = text
                        .char_indices()
                        .nth(stelle.spalte.saturating_sub(1))
                        .map_or(text.len(), |(i, _)| i);
                    let Some(bytes) = Punktzeile::lies(text)
                        .and_then(|z| z.bytes_ohne(z.paare.iter().position(|p| p.wert.0 == byte)?))
                    else {
                        continue;
                    };
                    let schon: usize = match punkte.last_mut() {
                        Some((platz, liste)) if *platz == k => {
                            let schon = liste.iter().map(|&(v, b)| zeichen(text, v, b)).sum();
                            liste.push(bytes);
                            schon
                        }
                        _ => {
                            punkte.push((k, vec![bytes]));
                            0
                        }
                    };
                    wahlen.push(Wahlstelle {
                        ort: Wahlort::Punkt(name),
                        stelle: verschoben(Stelle {
                            spalte: zeichen(text, 0, bytes.0) + 1 - schon,
                            laenge: 0,
                            ..stelle
                        }),
                    });
                }
                _ => {}
            }
        }
        for (platz, bytes) in punkte {
            let Some(mut text) = self.stuecke.get(platz).map(|s| s.text.clone()) else {
                continue;
            };
            for (von, bis) in bytes.into_iter().rev() {
                text.replace_range(von..bis, "");
            }
            texte.push((platz, text));
        }
        (wahlen, bedingungen)
    }

    /// Nimmt die Größe `quantity` der Ebene als weitere Spalte in den Katalog, hinter der
    /// letzten, mit einem Wert je Zeile in der Reihenfolge der Zeilen. Kein Lesen des
    /// Modells, linear in der Länge des Texts. Ob die Größe schon anders bestimmt ist,
    /// sagt die Struktur der nächsten Frage.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für den Katalog oder für eine Größe, die es
    /// auf der Ebene nicht gibt, [`Aenderungsfehler::KeinKatalog`],
    /// [`Aenderungsfehler::KatalogUnlesbar`], [`Aenderungsfehler::SpalteVergeben`],
    /// [`Aenderungsfehler::FalscheWertezahl`], [`Aenderungsfehler::KeineZahl`]; für die
    /// Ebene wie [`Quelltext::fuege_entwurf_ein`]. Der Quelltext ist dann unverändert.
    pub fn fuege_katalogspalte_ein(
        &mut self,
        ebene: Option<&str>,
        katalog: &str,
        groesse: &str,
        werte: &[&str],
    ) -> Result<Platz, Aenderungsfehler> {
        let gefunden = self.katalog(ebene, katalog)?;
        let (tabelle, text) = (&gefunden.tabelle, &gefunden.text);
        let groesse = groesse.trim();
        // Der Name der neuen Spalte: Mit `[Einheit]` erklärt der Kopf eine neue Größe.
        let (name, einheit) = crate::lesen::tabellenspalte(groesse);
        let neu_erklaert = einheit.is_some();
        // Ein Skizzenplatz (`sketch Profil`) ist keine Größe und keine Tabelle.
        let ist_platz = crate::lesen::skizzenplatz(groesse).is_some();
        // Eine Spalte ist eine neue Größe, eine Größe der Ebene (ihre Zeile wandert in den
        // Kopf) oder eine andere Tabelle der Ebene.
        let ebene_ = gefunden.ebene.as_deref();
        let ist_tabelle = !neu_erklaert
            && !ist_platz
            && gefaltet(name) != gefaltet(&tabelle.name)
            && [Elementart::Auswahl, Elementart::Katalog]
                .into_iter()
                .any(|art| self.finde(art, name, ebene_).is_some());
        let alte_zeile = (!neu_erklaert && !ist_tabelle && !ist_platz)
            .then(|| self.finde(Elementart::Groesse, name, ebene_))
            .flatten();
        if tabelle.im_kopf(text, &gefaltet(name)).is_some()
            || (neu_erklaert && self.finde(Elementart::Groesse, name, ebene_).is_some())
        {
            return Err(Aenderungsfehler::SpalteVergeben {
                katalog: tabelle.name.clone(),
                groesse: name.to_owned(),
            });
        }
        if !neu_erklaert && !ist_tabelle && !ist_platz && alte_zeile.is_none() {
            return Err(Aenderungsfehler::UnbekannterName {
                name: name.to_owned(),
            });
        }
        // Die Zeile `quantity …` einer vorhandenen Größe ist der neue Eintrag im Kopf.
        let eintrag = match alte_zeile {
            Some(platz) => {
                let zeile = self
                    .stuecke
                    .get(platz.0)
                    .map(|s| ohne_kommentar(s.text.lines().next().unwrap_or_default()).trim())
                    .unwrap_or_default();
                let (wort, rest) = erstes_wort(zeile);
                let ist_groesse = wort == "quantity"
                    && crate::lesen::formel_der_groessenzeile(rest).is_none()
                    && crate::lesen::tabellenspalte(rest).1.is_some();
                if !ist_groesse {
                    return Err(gefunden.unlesbar());
                }
                crate::formatieren::kopfeintrag(rest)
            }
            None => groesse.to_owned(),
        };
        gefunden.pruefe_werte(werte, tabelle.reihen.len())?;
        // Von hinten nach vorn, damit die Bytes davor gelten.
        let mut neu = text.clone();
        // Ohne Spalten bekommen Kopf und Zeilen ihren Doppelpunkt.
        let doppelpunkt = if tabelle.ist_katalog { "" } else { ":" };
        for (reihe, wert) in tabelle.reihen.iter().zip(werte).rev() {
            let (stelle, davor) = match reihe.werte.last() {
                Some(&(_, bis)) => (bis, ", "),
                None if tabelle.ist_katalog => (reihe.name.1 + 1, " "),
                None => (reihe.name.1, ": "),
            };
            neu.insert_str(stelle, &format!("{davor}{}", wert.trim()));
        }
        let (stelle, davor) = match tabelle.kopf.last() {
            Some(&(_, bis)) => (bis, ", "),
            None => (tabelle.nach_doppelpunkt, " "),
        };
        let davor = format!("{doppelpunkt}{davor}");
        neu.insert_str(stelle, &format!("{davor}{eintrag}"));
        self.setze_katalog(&gefunden, &neu)?;
        if alte_zeile.is_some()
            && let Some(platz) = self.finde(Elementart::Groesse, name, ebene_)
        {
            self.entferne(platz)?;
            if ebene_.is_none() {
                self.werte_aus_punkten(name);
            }
        }
        Ok(self
            .finde(Elementart::Katalog, katalog, ebene_)
            .unwrap_or(gefunden.platz))
    }

    /// Nimmt die Spalte `quantity` mit ihren Werten aus der Tabelle; die Größe selbst
    /// bleibt stehen. Mit der letzten Spalte gehen auch die Doppelpunkte: Die Tabelle hat
    /// dann nur noch Zeilennamen. Kein Lesen des Modells, linear in der Länge des Texts.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für den Katalog,
    /// [`Aenderungsfehler::KeinKatalog`], [`Aenderungsfehler::KatalogUnlesbar`],
    /// [`Aenderungsfehler::KeineSpalte`], [`Aenderungsfehler::LetzteSpalte`]; für die Ebene
    /// wie [`Quelltext::fuege_entwurf_ein`]. Der Quelltext ist dann unverändert.
    pub fn entferne_katalogspalte(
        &mut self,
        ebene: Option<&str>,
        katalog: &str,
        groesse: &str,
    ) -> Result<Platz, Aenderungsfehler> {
        let gefunden = self.katalog(ebene, katalog)?;
        gefunden.als_katalog()?;
        let (tabelle, text) = (&gefunden.tabelle, &gefunden.text);
        let k = gefunden.spalte(groesse)?;
        // Die Größe bleibt: Ihr Eintrag im Kopf wird eine eigene Zeile `quantity`, sonst
        // fehlte sie dort, wo sie gebraucht wird. Eine Spalte, die eine Tabelle ist, hat
        // keine.
        let eintrag = tabelle
            .kopf
            .get(k)
            .and_then(|&(von, bis)| text.get(von..bis))
            .filter(|e| crate::lesen::tabellenspalte(e).1.is_some())
            .map(crate::formatieren::kopfeintrag);
        let einzug: String = text
            .lines()
            .find(|z| !ohne_kommentar(z).trim().is_empty())
            .map(|z| z.chars().take_while(|c| c.is_whitespace()).collect())
            .unwrap_or_default();
        // Von hinten nach vorn, damit die Bytes davor gelten.
        let mut neu = text.clone();
        if tabelle.kopf.len() == 1 {
            // Die letzte Spalte: Zeilen und Kopf verlieren alles ab dem Doppelpunkt.
            for reihe in tabelle.reihen.iter().rev() {
                let bis = reihe.werte.last().map_or(reihe.name.1, |w| w.1);
                neu.replace_range(reihe.name.1..bis, "");
            }
            let kopf_bis = tabelle
                .kopf
                .last()
                .map_or(tabelle.nach_doppelpunkt, |w| w.1);
            let doppelpunkt = text
                .get(..tabelle.nach_doppelpunkt)
                .and_then(|t| t.rfind(':'))
                .ok_or_else(|| gefunden.unlesbar())?;
            neu.replace_range(doppelpunkt..kopf_bis, "");
            self.setze_katalog(&gefunden, &neu)?;
            self.groesse_als_zeile(gefunden.platz, &einzug, eintrag.as_deref())?;
            return Ok(gefunden.platz);
        }
        for reihe in tabelle.reihen.iter().rev() {
            neu = ohne_eintrag(&neu, &reihe.werte, k, reihe.name.1 + 1)
                .ok_or_else(|| gefunden.unlesbar())?;
        }
        neu = ohne_eintrag(&neu, &tabelle.kopf, k, tabelle.nach_doppelpunkt)
            .ok_or_else(|| gefunden.unlesbar())?;
        self.setze_katalog(&gefunden, &neu)?;
        self.groesse_als_zeile(gefunden.platz, &einzug, eintrag.as_deref())?;
        Ok(gefunden.platz)
    }

    /// Legt vor dem Element an `platz` die Zeile `quantity <eintrag>` an, wenn es einen
    /// Eintrag gibt.
    fn groesse_als_zeile(
        &mut self,
        platz: Platz,
        einzug: &str,
        eintrag: Option<&str>,
    ) -> Result<(), Aenderungsfehler> {
        let Some(eintrag) = eintrag else {
            return Ok(());
        };
        // Vor die Tabelle, wie die Größen sonst vor ihrem Gebrauch stehen.
        let ort = (0..platz.0)
            .rev()
            .find(|&i| {
                self.stuecke
                    .get(i)
                    .is_some_and(|s| s.schluessel().is_some_and(|k| k.art != Elementart::Ende))
            })
            .map_or(platz, Platz);
        self.fuege_ein(
            crate::quelltext::Einfuegeort::Nach(ort),
            &format!("{einzug}quantity {eintrag}"),
        )
    }
}
