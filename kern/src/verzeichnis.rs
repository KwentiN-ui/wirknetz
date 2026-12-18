//! Das Verzeichnis der Namen einer `.wn`-Datei: was wo festgelegt und wo verwendet ist.
//!
//! Ein [`Verzeichnis`] entsteht aus dem Text ([`Quelltext::verzeichnis`]), nicht aus dem
//! Modell: Es gilt auch für eine Datei mit Fehlern. Es kennt je Sichtbereich (die Datei
//! selbst und jeder Baustein, auch der genutzter Dateien) die Größen, Auswahlen mit ihren
//! Werten, Kataloge, Teile und Blöcke, dazu Punkte, Datenreihen, Bausteine und genutzte
//! Dateien, und jedes Vorkommen eines dieser Namen im Text der Datei. Ein Pfad wie
//! `s1.sigH1` löst je Glied auf: `s1` ist das Teil, `sigH1` die Größe in seinem Baustein.
//! Ein Name, der sich nicht ohne Zweifel auflösen lässt, ist kein Vorkommen.
//!
//! [`Verzeichnis::auskunft`] sagt, was an einem Ort des Texts steht. Die Bedeutung eines
//! Namens ist ein [`Ziel`]; [`Ziel::element`] gibt dazu das Element des gelesenen Modells.
//! Das Verzeichnis gehört zu einem Stand des Texts: Nach einer Änderung wird es neu gebaut
//! (linear in der Länge des Texts), die Abfragen darauf sind schnell.

use std::collections::HashMap;

use crate::ausdruck::{KONSTANTEN, gefaltet, ist_funktionsname, ist_kombinierend};
use crate::bibliothek::{
    Fehlend, IMPORT, Namen, Quelle, lade_in, loese_auf, ordner_von, zerlege_import,
};
use crate::frage::{FRAGE, Fragewort, Fragezeile, zerlege_zeile};
use crate::id::{BausteinId, Bausteinebene, Ebene};
use crate::lesen::{
    Blockart, Fallzeile, erstes_wort, ist_katalogzeile, ist_stuetzpunkt, lies_groesse,
    ohne_kommentar,
};
use crate::metadaten::{Anhangsart, Anhangsgang};
use crate::modell::{Groesse, Modell};
use crate::quelltext::{Elementart, FUNKTIONEN, Quelltext, RESERVIERT, kopfart, kopfname_stueck};
use crate::symbol::platzhalter_der_zeile;
use crate::textstelle::{Datei, Element, Stelle, Textort};
use crate::werkzeug::Werkzeugart;
use crate::zeilenname::{ohne_anfuehrungszeichen, teile, teile_einmal, woerter};

/// Ein Sichtbereich: die Ebene einer Datei selbst oder ein Baustein in ihr.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Sichtbereich {
    /// Pfad der Datei (leer für die gelesene Datei, wenn ihr Pfad nicht bekannt ist).
    pub datei: String,
    /// Der Baustein, gefaltet; `None` für die Ebene der Datei.
    pub baustein: Option<String>,
}

/// Die Bedeutung eines Namens: was er benennt, unabhängig von der Stelle. Alle Namen sind
/// gefaltet ([`crate::gefaltet`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Ziel {
    /// Eine Größe.
    Groesse {
        /// Wo sie festgelegt ist.
        bereich: Sichtbereich,
        /// Ihr Name.
        name: String,
    },
    /// Eine Auswahl oder ein Katalog.
    Auswahl {
        /// Wo sie festgelegt ist.
        bereich: Sichtbereich,
        /// Ihr Name.
        name: String,
    },
    /// Ein Wert einer Auswahl oder eine Zeile eines Katalogs.
    Wert {
        /// Wo die Auswahl festgelegt ist.
        bereich: Sichtbereich,
        /// Name der Auswahl.
        auswahl: String,
        /// Der Wert.
        name: String,
    },
    /// Ein Block jeder Wissensform.
    Block {
        /// Wo er festgelegt ist.
        bereich: Sichtbereich,
        /// Sein Name.
        name: String,
    },
    /// Eine benannte Zeile eines Blocks mit mehreren Zeilen ([`crate::gruppe`]); als Block
    /// heißt sie `Gruppe: Zeile`.
    Zeile {
        /// Wo die Gruppe festgelegt ist.
        bereich: Sichtbereich,
        /// Name der Gruppe.
        gruppe: String,
        /// Der Zeilenname.
        name: String,
    },
    /// Ein Teil.
    Teil {
        /// Wo es festgelegt ist.
        bereich: Sichtbereich,
        /// Sein Name.
        name: String,
    },
    /// Ein Werkzeug (`sketch`): sein Name steht im Kopf, in `f(Name)`, vor den Pfaden
    /// seiner inneren Größen (`Name.P.y`).
    Werkzeug {
        /// Wo es festgelegt ist.
        bereich: Sichtbereich,
        /// Sein Name.
        name: String,
    },
    /// Ein Baustein.
    Baustein {
        /// Pfad seiner Datei.
        datei: String,
        /// Sein Name.
        name: String,
    },
    /// Ein Punkt.
    Punkt {
        /// Pfad seiner Datei.
        datei: String,
        /// Sein Name.
        name: String,
    },
    /// Eine Datenreihe.
    Datenreihe {
        /// Pfad ihrer Datei.
        datei: String,
        /// Ihr Name.
        name: String,
    },
    /// Eine im Text gespeicherte Frage (Abschnitt `question`).
    Frage {
        /// Pfad ihrer Datei.
        datei: String,
        /// Ihr Name.
        name: String,
    },
    /// Eine mit `import` genannte Datei.
    Datei {
        /// Ihr Pfad, aufgelöst gegen den Ordner der nutzenden Datei.
        pfad: String,
    },
}

/// Ein [`Ziel`] als Element des gelesenen Modells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modellelement<'a> {
    /// Ein Element des Modells selbst.
    ImModell(Element<'a>),
    /// Ein Element in der Beschreibung eines Bausteins.
    ImBaustein(BausteinId, Element<'a, Bausteinebene>),
}

/// Das Element mit diesem Namen in einem Netz (Modell oder Beschreibung).
fn element_in<'a, E: Ebene>(netz: &Modell<E>, ziel: &'a Ziel) -> Option<Element<'a, E>> {
    match ziel {
        Ziel::Groesse { name, .. } => netz.groesse_id(name).map(Element::Groesse),
        Ziel::Auswahl { name, .. } => netz.auswahl_id(name).map(Element::Auswahl),
        Ziel::Block { name, .. } => netz
            .bloecke()
            .iter()
            .find(|(_, b)| gefaltet(b.name()) == name.as_str())
            .map(|(id, _)| Element::Block(id)),
        Ziel::Teil { name, .. } => netz
            .oberste_teile()
            .find(|id| {
                netz.teil(*id)
                    .is_some_and(|t| gefaltet(t.name()) == name.as_str())
            })
            .map(Element::Teil),
        Ziel::Punkt { name, .. } => netz
            .punkte()
            .iter()
            .position(|p| gefaltet(p.name()) == name.as_str())
            .map(Element::Punkt),
        Ziel::Datenreihe { name, .. } => netz.datenreihe_id(name).map(Element::Datenreihe),
        Ziel::Baustein { name, .. } => Some(Element::Baustein(name)),
        Ziel::Zeile { gruppe, name, .. } => netz
            .bloecke()
            .iter()
            .find(|(_, b)| gefaltet(b.name()) == format!("{gruppe}: {name}"))
            .map(|(id, _)| Element::Block(id)),
        Ziel::Wert { .. } | Ziel::Datei { .. } | Ziel::Frage { .. } | Ziel::Werkzeug { .. } => None,
    }
}

impl Ziel {
    /// Der Sichtbereich, in dem das Ziel festgelegt ist; `None` für Bausteine, Punkte,
    /// Datenreihen, Fragen und Dateien.
    #[must_use]
    pub fn bereich(&self) -> Option<&Sichtbereich> {
        match self {
            Self::Groesse { bereich, .. }
            | Self::Auswahl { bereich, .. }
            | Self::Wert { bereich, .. }
            | Self::Block { bereich, .. }
            | Self::Zeile { bereich, .. }
            | Self::Teil { bereich, .. }
            | Self::Werkzeug { bereich, .. } => Some(bereich),
            Self::Baustein { .. }
            | Self::Punkt { .. }
            | Self::Datenreihe { .. }
            | Self::Frage { .. }
            | Self::Datei { .. } => None,
        }
    }

    /// Das Element des Modells zu diesem Ziel. `modell` ist das Modell desselben Texts, aus
    /// dem das Verzeichnis stammt. `None`, wenn das Modell es nicht hat (das Element hat
    /// einen Lesefehler) und für Werte einer Auswahl, Dateien und Fragen, die kein Element
    /// sind (eine Frage gibt [`Modell::frage`] mit ihrem Namen).
    /// Der Weg zurück ist [`Modell::stelle`].
    #[must_use]
    pub fn element<'a>(&'a self, modell: &Modell) -> Option<Modellelement<'a>> {
        if let Self::Baustein { name, .. } = self {
            return modell
                .baustein_id(name)
                .map(|_| Modellelement::ImModell(Element::Baustein(name)));
        }
        match self.bereich().and_then(|b| b.baustein.as_deref()) {
            Some(baustein) => {
                let id = modell.baustein_id(baustein)?;
                let netz = modell.baustein(id)?.beschreibung();
                element_in(netz, self).map(|e| Modellelement::ImBaustein(id, e))
            }
            None => element_in(modell, self).map(Modellelement::ImModell),
        }
    }
}

/// Was ein Name bedeutet, mit dem, was der Text darüber sagt.
#[derive(Debug, Clone, PartialEq)]
pub enum Bedeutung {
    /// Eine Größe mit Einheit, Art, Bereich, Wertemenge und Beschreibung; `None`, wenn
    /// ihre Zeile nicht lesbar ist.
    Groesse(Option<Groesse>),
    /// Eine Auswahl mit ihren Werten.
    Auswahl {
        /// Die Werte, wie sie im Text stehen.
        werte: Vec<String>,
    },
    /// Ein Katalog mit seinen Zeilen.
    Katalog {
        /// Die Namen der Zeilen, wie sie im Text stehen.
        zeilen: Vec<String>,
    },
    /// Ein Wert einer Auswahl oder eine Zeile eines Katalogs.
    Wert {
        /// Name der Auswahl, wie er im Text steht.
        auswahl: String,
    },
    /// Ein Block.
    Block {
        /// Ob er ein Nachweis ist: eine Zeile `block` mit `<=` oder `>=`.
        nachweis: bool,
    },
    /// Eine benannte Zeile eines Blocks mit mehreren Zeilen.
    Zeile {
        /// Der Name der Gruppe, wie er im Text steht.
        gruppe: String,
        /// Ob die Zeile ein Nachweis ist (`<=`, `>=`).
        nachweis: bool,
    },
    /// Ein Teil.
    Teil {
        /// Der Baustein, den es verwendet, wie er im Text steht.
        baustein: String,
    },
    /// Ein Baustein.
    Baustein,
    /// Ein Werkzeug dieser Art.
    Werkzeug(Werkzeugart),
    /// Ein Punkt.
    Punkt,
    /// Eine Datenreihe.
    Datenreihe,
    /// Eine gespeicherte Frage.
    Frage,
    /// Eine genutzte Datei.
    Datei,
}

/// Ein Name im Text mit allem, was das Verzeichnis über ihn weiß.
#[derive(Debug, Clone, PartialEq)]
pub struct Namensauskunft {
    /// Der Name an dem Ort (bei einem Pfad das Glied).
    pub stelle: Stelle,
    /// Der Name, wie er an seiner Festlegung steht.
    pub name: String,
    /// Was er benennt.
    pub ziel: Ziel,
    /// Was der Text darüber sagt.
    pub bedeutung: Bedeutung,
    /// Wo er festgelegt ist, auch in einer genutzten Datei ([`Verzeichnis::dateien`] nennt
    /// ihren Pfad). `None` für eine Datei, die nicht geladen ist.
    pub festlegung: Option<Stelle>,
    /// Alle Verwendungen in dieser Datei, in der Reihenfolge des Texts, ohne die
    /// Festlegung.
    pub verwendungen: Vec<Stelle>,
}

/// Was an einem Ort des Texts steht.
#[derive(Debug, Clone, PartialEq)]
pub enum Auskunft {
    /// Nichts, das der Kern benennen kann (Leerraum, Kommentar, Zahl, Beschreibung, ein
    /// unbekannter Name).
    Nichts,
    /// Ein Schlüsselwort.
    Schluesselwort {
        /// Das Wort.
        wort: String,
        /// Wo es steht.
        stelle: Stelle,
    },
    /// Eine Funktion in einer Formel.
    Funktion {
        /// Ihr Name.
        name: String,
        /// Wo er steht.
        stelle: Stelle,
    },
    /// Die Konstante `pi`.
    Konstante {
        /// Wo sie steht.
        stelle: Stelle,
    },
    /// Ein Name.
    Name(Box<Namensauskunft>),
}

/// Was das Verzeichnis zu einem Eintrag festhält.
#[derive(Debug, Clone)]
pub(crate) enum Info {
    /// Ihre Zeile wird erst bei einer Abfrage gelesen ([`Verzeichnis::groesse`]).
    Groesse,
    Auswahl {
        werte: Vec<usize>,
        katalog: bool,
    },
    Wert {
        auswahl: usize,
    },
    Block {
        nachweis: bool,
    },
    /// Eine benannte Zeile unter dem Kopf `gruppe` (Nummer seines Eintrags).
    Zeile {
        gruppe: usize,
        nachweis: bool,
    },
    /// Der Baustein, gefaltet und wie er dasteht.
    Teil {
        baustein: String,
        geschrieben: String,
    },
    Baustein {
        bereich: usize,
    },
    Werkzeug(Werkzeugart),
    Punkt,
    Datenreihe,
    Frage,
    /// Der aufgelöste Pfad und ob die Datei geladen ist.
    Datei {
        pfad: String,
        geladen: bool,
    },
}

/// Ein festgelegter Name.
#[derive(Debug, Clone)]
pub(crate) struct Eintrag {
    /// Der Sichtbereich, in dem er festgelegt ist (für Bausteine, Punkte, Datenreihen und
    /// Dateien die Ebene der Datei).
    pub(crate) bereich: usize,
    /// Der Name, wie er dasteht.
    pub(crate) name: String,
    pub(crate) stelle: Stelle,
    pub(crate) info: Info,
}

/// Die Namen eines Sichtbereichs.
#[derive(Debug, Clone)]
pub(crate) struct Bereich {
    pub(crate) sicht: Sichtbereich,
    /// Nummer seiner Datei.
    pub(crate) datei: usize,
    /// Größen, Auswahlen, Kataloge und Teile nach gefaltetem Namen.
    pub(crate) namen: HashMap<String, usize>,
    /// Blöcke nach gefaltetem Namen.
    pub(crate) bloecke: HashMap<String, usize>,
    /// Größen, Auswahlen, Kataloge und Teile in der Reihenfolge des Texts.
    pub(crate) folge: Vec<usize>,
    /// Erste und letzte Zeile (für Bausteine der gelesenen Datei: `component` bis `end`).
    pub(crate) zeilen: (usize, usize),
}

/// Ein Name im Text der gelesenen Datei.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Vorkommen {
    pub(crate) stelle: Stelle,
    pub(crate) eintrag: usize,
    pub(crate) festlegung: bool,
}

/// Das Verzeichnis der Namen einer Datei, siehe [`crate::verzeichnis`].
#[derive(Debug, Clone)]
pub struct Verzeichnis {
    /// Pfade der Dateien nach [`Datei::nummer`].
    dateien: Vec<String>,
    /// Je Datei die Bausteine, die sie importiert (gefaltet), mit der Datei, in der sie
    /// stehen.
    importiert: Vec<HashMap<String, usize>>,
    /// Je Datei die importierten Bausteine, die dort anders heißen: Name dort, Name in
    /// ihrer Datei (beide gefaltet).
    aliase: Vec<HashMap<String, String>>,
    /// Je Datei ihre Bausteine, die das Modell braucht (gefaltet).
    gebraucht: Vec<std::collections::HashSet<String>>,
    pub(crate) eintraege: Vec<Eintrag>,
    pub(crate) bereiche: Vec<Bereich>,
    /// Bausteine nach Datei und gefaltetem Namen dort; ein Alias der gelesenen Datei
    /// steht unter ihr.
    pub(crate) bausteine: HashMap<(usize, String), usize>,
    /// Bausteine in der Reihenfolge, in der sie gelesen werden.
    pub(crate) bausteinfolge: Vec<usize>,
    pub(crate) punkte: HashMap<String, usize>,
    pub(crate) daten: HashMap<String, usize>,
    /// Gespeicherte Fragen nach gefaltetem Namen.
    pub(crate) fragen: HashMap<String, usize>,
    dateiziele: HashMap<String, usize>,
    /// Aufsteigend nach Zeile und Spalte.
    pub(crate) vorkommen: Vec<Vorkommen>,
    /// Die Nummern der Vorkommen, nach Eintrag geordnet, und je Eintrag der Anfang seiner
    /// Vorkommen darin (ein Eintrag mehr als Einträge, als Ende des letzten).
    nach_eintrag: Vec<usize>,
    ab: Vec<usize>,
    /// Die Blöcke der Bausteine in der gelesenen Datei: Sichtbereich des Bausteins, erste
    /// und letzte Zeile des Blocks.
    pub(crate) symbole: Vec<(usize, usize, usize)>,
    /// Die Abschnitte `question` der gelesenen Datei: Zeile von `question` und Zeile von `end`
    /// (fehlt es, die letzte Zeile des Abschnitts).
    pub(crate) fragenabschnitte: Vec<(usize, usize)>,
    /// Die Texte der Dateien nach [`Datei::nummer`].
    pub(crate) texte: Vec<String>,
    /// Byte, an dem jede Zeile der gelesenen Datei beginnt.
    anfaenge: Vec<usize>,
}

/// Eine Zeile mit Inhalt: Nummer, die ganze Zeile, der Inhalt ohne Kommentar und Leerraum
/// am Rand, sein erstes Wort und der Rest.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Zeile<'a> {
    pub(crate) nummer: usize,
    pub(crate) roh: &'a str,
    pub(crate) inhalt: &'a str,
    pub(crate) wort: &'a str,
    pub(crate) rest: &'a str,
}

impl<'a> Zeile<'a> {
    pub(crate) fn neu(nummer: usize, roh: &'a str) -> Self {
        Self::mit_inhalt(nummer, roh, ohne_kommentar(roh).trim())
    }

    /// Eine Zeile, deren Inhalt (ein Stück von `roh`) schon ohne Kommentar und ohne den
    /// Anhang `@ x, y {…}` bestimmt ist.
    pub(crate) fn mit_inhalt(nummer: usize, roh: &'a str, inhalt: &'a str) -> Self {
        let (wort, rest) = erstes_wort(inhalt);
        Self {
            nummer,
            roh,
            inhalt,
            wort,
            rest,
        }
    }

    /// Stelle eines Stücks dieser Zeile.
    pub(crate) fn stelle(&self, datei: usize, stueck: &str) -> Stelle {
        let anfang = stueck
            .as_ptr()
            .addr()
            .saturating_sub(self.roh.as_ptr().addr());
        Stelle {
            datei: Datei(datei),
            zeile: self.nummer,
            spalte: self.roh.get(..anfang).map_or(0, |t| t.chars().count()) + 1,
            laenge: stueck.chars().count(),
        }
    }

    /// Name und Text nach dem Doppelpunkt.
    fn benannt(&self) -> Option<(&'a str, &'a str)> {
        let (name, nach) = self.rest.split_once(':')?;
        Some((name.trim(), nach))
    }
}

/// Unter welchem Kopf eine Zeile steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reihenart {
    Katalog,
    Faelle,
    Stufen,
    Kennlinie,
    /// Die erste Zeile des Blocks `{ … }` eines Bausteins.
    Block,
    /// Eine weitere Zeile dieses Blocks, bis zur schließenden Klammer.
    Symbol,
    /// Im Abschnitt `question`, bis zu seinem `end` (eingeschlossen).
    Frage,
    /// In einem Werkzeugabschnitt, bis zu seinem `end` (eingeschlossen).
    Werkzeug(Werkzeugart),
    /// Unter `block Name:` ohne Inhalt, eingerückt: die Zeilen des Blocks
    /// ([`crate::gruppe`]). Nur [`gang`] kennt sie: Sie hängen am Einzug, nicht am Wort.
    Gruppe,
}

impl Reihenart {
    pub(crate) fn von(kopf: &str) -> Option<Self> {
        match kopf {
            crate::lesen::VARIANTEN => Some(Self::Katalog),
            "cases" => Some(Self::Faelle),
            "steps" => Some(Self::Stufen),
            "curve" => Some(Self::Kennlinie),
            FRAGE => Some(Self::Frage),
            w => Werkzeugart::von(w).map(Self::Werkzeug),
        }
    }

    /// Ob eine Zeile mit diesem ersten Wort unter den Kopf gehört.
    pub(crate) fn nimmt(self, wort: &str) -> bool {
        match self {
            Self::Katalog => ist_katalogzeile(wort),
            Self::Faelle => Fallzeile::von(wort).is_some_and(|z| z.passt_zu(Blockart::Faelle)),
            Self::Stufen => Fallzeile::von(wort).is_some_and(|z| z.passt_zu(Blockart::Stufen)),
            Self::Kennlinie => ist_stuetzpunkt(wort),
            Self::Block | Self::Symbol => false,
            Self::Werkzeug(_) => !matches!(wort, "component" | crate::anschlussart::CONNECTOR),
            Self::Frage => !matches!(wort, "component" | crate::anschlussart::CONNECTOR | FRAGE),
            Self::Gruppe => true,
        }
    }
}

/// Die Zeilen eines Texts mit Inhalt; je Zeile, ob sie unter einem Kopf steht.
pub(crate) fn gang(text: &str) -> impl Iterator<Item = (Zeile<'_>, Option<Reihenart>)> {
    let mut kopf: Option<Reihenart> = None;
    let mut anhang = Anhangsgang::default();
    // Der Einzug des Kopfs `block Name:` ohne Inhalt, dessen eingerückte Zeilen laufen.
    let mut gruppe: Option<usize> = None;
    text.lines().enumerate().filter_map(move |(i, roh)| {
        let (art, inhalt) = anhang.zeile(roh);
        match art {
            Anhangsart::Block => {
                return Some((Zeile::neu(i + 1, roh), Some(Reihenart::Block)));
            }
            Anhangsart::Folge => {
                return Some((Zeile::neu(i + 1, roh), Some(Reihenart::Symbol)));
            }
            Anhangsart::Kopf => {}
        }
        let zeile = Zeile::mit_inhalt(i + 1, roh, inhalt);
        if zeile.inhalt.is_empty() {
            return None;
        }
        let einzug = roh.chars().take_while(|z| z.is_whitespace()).count();
        if let Some(kopf_einzug) = gruppe {
            if einzug > kopf_einzug {
                return Some((zeile, Some(Reihenart::Gruppe)));
            }
            gruppe = None;
        }
        if zeile.wort == "block"
            && zeile
                .rest
                .split_once(':')
                .is_some_and(|(n, r)| !n.trim().is_empty() && r.trim().is_empty())
        {
            gruppe = Some(einzug);
        }
        if let Some(art) = kopf
            && art.nimmt(zeile.wort)
        {
            if matches!(art, Reihenart::Frage | Reihenart::Werkzeug(_)) && zeile.wort == "end" {
                kopf = None;
            }
            return Some((zeile, Some(art)));
        }
        kopf = Reihenart::von(zeile.wort);
        Some((zeile, None))
    })
}

fn ist_namenszeichen(z: char) -> bool {
    z.is_alphanumeric() || z == '_' || ist_kombinierend(z)
}

/// Die Namen und Pfade in einem Stück Formel: Wörter aus Buchstaben, Ziffern, `_` und `.`,
/// die nicht mit einer Ziffer beginnen und nicht als Funktion aufgerufen werden. Ein Punkt
/// der Skizze ohne ihren Namen davor (`P` in `inertia_x(S, P)`) ist keine Größe des Modells
/// und fehlt.
/// Die Stücke eines Texts außerhalb eckiger Klammern: `0.355[GPa]*b` gibt `0.355` und `*b`.
fn ohne_einheiten(text: &str) -> Vec<&str> {
    let mut stuecke = Vec::new();
    let mut anfang = Some(0);
    for (i, z) in text.char_indices() {
        match z {
            '[' => {
                if let Some(a) = anfang.take() {
                    stuecke.push(text.get(a..i).unwrap_or_default());
                }
            }
            ']' => anfang = Some(i + 1),
            _ => {}
        }
    }
    if let Some(a) = anfang {
        stuecke.push(text.get(a..).unwrap_or_default());
    }
    stuecke
}

pub(crate) fn namen_in(text: &str) -> Vec<&str> {
    let mut woerter = Vec::new();
    let mut anfang = None;
    // Je offene Klammer: ob sie zu einer Funktion mit Bezugspunkt gehört, und das wievielte
    // Argument gerade läuft.
    let mut klammern: Vec<(Option<usize>, usize)> = Vec::new();
    let mut bezug_folgt = None;
    for (i, z) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        let namenszeichen = ist_namenszeichen(z) || z == '.';
        if let (Some(a), false) = (anfang, namenszeichen) {
            anfang = None;
            let wort = text.get(a..i).unwrap_or_default();
            let aufruf = text
                .get(i..)
                .is_some_and(|danach| danach.trim_start().starts_with('('));
            // Methodenform `S.inertia_x(P)`, `S.top(x, P)`, `S.ray(P, phi)`: Das Objekt vor
            // dem Punkt ist der Name, der Punkt der Skizze ist das erste oder zweite Argument.
            let methode = aufruf
                .then(|| wort.rsplit_once('.'))
                .flatten()
                .filter(|(_, f)| {
                    crate::werkzeug::ist_ergebnisfunktion(f)
                        || crate::werkzeug::abtasten::Abtastart::aus_name(f).is_some()
                });
            bezug_folgt = match methode {
                Some((_, f)) if crate::werkzeug::MIT_BEZUGSPUNKT.contains(&f) => Some(0),
                // `S.top(x, P)`: der Punkt ist das zweite Argument; `S.ray(P, phi)` das erste.
                Some((_, f)) => crate::werkzeug::abtasten::Abtastart::aus_name(f)
                    .filter(|a| a.hat_stelle())
                    .map(|a| usize::from(a != crate::werkzeug::abtasten::Abtastart::Ray)),
                None => None,
            };
            let punkt_der_skizze = !wort.contains('.')
                && klammern
                    .last()
                    .is_some_and(|&(bezug, argument)| bezug == Some(argument));
            // `w(L)`: der Wert eines Verlaufs an einer Stelle nennt `w`.
            if let Some((objekt, _)) = methode {
                woerter.push(objekt);
            } else if !(aufruf && ist_funktionsname(wort) || punkt_der_skizze)
                && wort.starts_with(char::is_alphabetic)
            {
                woerter.push(wort);
            }
        }
        match z {
            _ if namenszeichen => {
                if anfang.is_none() {
                    anfang = Some(i);
                }
            }
            '(' => klammern.push((bezug_folgt.take(), 0)),
            ')' => {
                klammern.pop();
            }
            ',' => {
                if let Some((_, argument)) = klammern.last_mut() {
                    *argument += 1;
                }
            }
            _ => {}
        }
    }
    woerter
}

impl Quelltext {
    /// Das Verzeichnis der Namen dieses Quelltexts mit den beim Lesen geladenen Dateien.
    #[must_use]
    pub fn verzeichnis(&self) -> Verzeichnis {
        Verzeichnis::neu(self.pfad(), &self.schreibe(), self.bibliothek())
    }
}

impl Verzeichnis {
    /// Das Verzeichnis eines Texts. `pfad` ist der Pfad der Datei unter dem Ordner, auf
    /// den sich `quelle` bezieht (leer, wenn die Datei in diesem Ordner liegt und ihr Name
    /// keine Rolle spielt); ihre `import`-Zeilen gelten relativ zu ihrem eigenen Ordner und
    /// dürfen mit `..` bis zur Wurzel der Quelle führen. Alle Pfade des Verzeichnisses
    /// zählen ab dieser Wurzel.
    #[must_use]
    pub fn neu(pfad: &str, text: &str, quelle: &dyn Quelle) -> Self {
        let ladung = lade_in(text, pfad, quelle, Fehlend::Fehlt);
        let mut v = Self {
            dateien: ladung
                .dateien
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    if i == 0 {
                        pfad.to_owned()
                    } else {
                        d.pfad.clone()
                    }
                })
                .collect(),
            importiert: ladung
                .dateien
                .iter()
                .map(|d| d.importiert.clone())
                .collect(),
            aliase: ladung.dateien.iter().map(|d| d.aliase.clone()).collect(),
            gebraucht: ladung.dateien.iter().map(|d| d.gebraucht.clone()).collect(),
            eintraege: Vec::new(),
            bereiche: Vec::new(),
            bausteine: HashMap::new(),
            bausteinfolge: Vec::new(),
            punkte: HashMap::new(),
            daten: HashMap::new(),
            fragen: HashMap::new(),
            dateiziele: HashMap::new(),
            vorkommen: Vec::new(),
            nach_eintrag: Vec::new(),
            ab: Vec::new(),
            symbole: Vec::new(),
            fragenabschnitte: Vec::new(),
            texte: ladung
                .dateien
                .iter()
                .map(|d| d.text.as_ref().to_owned())
                .collect(),
            anfaenge: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                .collect(),
        };
        v.bereiche.push(Bereich {
            sicht: Sichtbereich {
                datei: pfad.to_owned(),
                baustein: None,
            },
            datei: 0,
            namen: HashMap::new(),
            bloecke: HashMap::new(),
            folge: Vec::new(),
            zeilen: (1, text.lines().count()),
        });
        // Wie der Leser: jede Datei nach denen, die sie nutzt, die gelesene zuletzt.
        for &nummer in &ladung.reihenfolge {
            if let Some(datei) = ladung.dateien.get(nummer) {
                if nummer == 0 {
                    v.aliase_anlegen(text);
                }
                v.sammle(nummer, &datei.text);
            }
        }
        v.verweise(text, &ordner_von(pfad));
        v.vorkommen
            .sort_by_key(|v| (v.stelle.zeile, v.stelle.spalte));
        // Vorkommen je Eintrag, durch Zählen geordnet.
        let mut ab = vec![0; v.eintraege.len() + 1];
        for vorkommen in &v.vorkommen {
            if let Some(zahl) = ab.get_mut(vorkommen.eintrag + 1) {
                *zahl += 1;
            }
        }
        let mut summe = 0;
        for zahl in &mut ab {
            summe += *zahl;
            *zahl = summe;
        }
        let mut naechster = ab.clone();
        let mut nach_eintrag = vec![0; v.vorkommen.len()];
        for (i, vorkommen) in v.vorkommen.iter().enumerate() {
            if let Some(platz) = naechster.get_mut(vorkommen.eintrag) {
                if let Some(ziel) = nach_eintrag.get_mut(*platz) {
                    *ziel = i;
                }
                *platz += 1;
            }
        }
        v.nach_eintrag = nach_eintrag;
        v.ab = ab;
        v
    }

    /// Die Pfade der Dateien nach [`Datei::nummer`]: die gelesene, dann die genutzten.
    #[must_use]
    pub fn dateien(&self) -> &[String] {
        &self.dateien
    }

    /// Der Eintrag des Bausteins `name` (gefaltet), wie ihn die Datei `von` sieht: ein
    /// eigener, ein Alias der gelesenen Datei oder ein importierter.
    pub(crate) fn baustein_fuer(&self, von: usize, name: &str) -> Option<usize> {
        if let Some(e) = self.bausteine.get(&(von, name.to_owned())) {
            return Some(*e);
        }
        let ort = *self.importiert.get(von)?.get(name)?;
        let dort = self
            .aliase
            .get(von)
            .and_then(|a| a.get(name))
            .map_or(name, String::as_str);
        self.bausteine.get(&(ort, dort.to_owned())).copied()
    }

    /// Der Sichtbereich des Bausteins `name` (gefaltet), wenn der Sichtbereich `von` ihn
    /// sieht.
    pub(crate) fn bereich_des_bausteins(&self, von: usize, name: &str) -> Option<usize> {
        let von = self.bereiche.get(von)?.datei;
        let eintrag = self.eintraege.get(self.baustein_fuer(von, name)?)?;
        let Info::Baustein { bereich } = eintrag.info else {
            return None;
        };
        Some(bereich)
    }

    /// Legt für jeden Alias der gelesenen Datei (`import "…": Name as Anders`) einen
    /// Eintrag an, der auf den Sichtbereich des Bausteins zeigt: Umbenennen trifft dann nur
    /// den Alias.
    fn aliase_anlegen(&mut self, text: &str) {
        let mut im_baustein = false;
        for (z, reihe) in gang(text) {
            if reihe.is_some() {
                continue;
            }
            match z.wort {
                "component" => im_baustein = true,
                "end" => im_baustein = false,
                IMPORT if !im_baustein => {
                    let Ok(zeile) = zerlege_import(z.rest) else {
                        continue;
                    };
                    let Ok(Namen::Liste(namen)) = zeile.namen else {
                        continue;
                    };
                    for n in namen {
                        let Some(alias) = n.alias else { continue };
                        let g = gefaltet(alias).into_owned();
                        if self.bausteine.contains_key(&(0, g.clone())) {
                            continue;
                        }
                        let Some(ziel) = self.baustein_fuer(0, &g) else {
                            continue;
                        };
                        let Some(Info::Baustein { bereich }) =
                            self.eintraege.get(ziel).map(|e| e.info.clone())
                        else {
                            continue;
                        };
                        let e =
                            self.lege_an(0, alias, z.stelle(0, alias), Info::Baustein { bereich });
                        self.bausteine.insert((0, g), e);
                        self.bausteinfolge.push(e);
                    }
                }
                _ => {}
            }
        }
    }

    fn lege_an(&mut self, bereich: usize, name: &str, stelle: Stelle, info: Info) -> usize {
        self.eintraege.push(Eintrag {
            bereich,
            name: name.to_owned(),
            stelle,
            info,
        });
        self.eintraege.len() - 1
    }

    /// Legt einen Namen im Sichtbereich an; `None`, wenn er leer oder schon vergeben ist.
    /// Die Größen, die ein Stück des Kopfs einer Tabelle erklärt: jede Spalte mit `[Einheit]`.
    fn kopfgroessen(&mut self, bereich: usize, datei: usize, z: &Zeile<'_>, spalten: &str) {
        for eintrag in crate::lesen::kopfeintraege(spalten) {
            if let Some((platz, _)) = crate::lesen::skizzenplatz(eintrag) {
                self.benenne(bereich, platz, z.stelle(datei, platz), Info::Groesse);
                continue;
            }
            let (name, einheit) = crate::lesen::tabellenspalte(eintrag);
            if einheit.is_some() {
                self.benenne(bereich, name, z.stelle(datei, name), Info::Groesse);
            }
        }
    }

    /// Die Spalten eines Stücks vom Kopf einer Tabelle im zweiten Durchgang: Eine Größe ist
    /// dort erklärt (ihr Name ist ein Vorkommen), eine Tabelle als Spalte ein Verweis.
    /// `spalten` bekommt je Spalte die Tabelle, wenn sie eine ist.
    fn kopfspalten(
        &mut self,
        bereich: usize,
        z: &Zeile<'_>,
        text: &str,
        spalten: &mut Vec<Option<usize>>,
    ) {
        for eintrag in crate::lesen::kopfeintraege(text) {
            if let Some((platz, _)) = crate::lesen::skizzenplatz(eintrag) {
                let e = self
                    .bereiche
                    .get(bereich)
                    .and_then(|b| b.namen.get(gefaltet(platz).as_ref()))
                    .copied();
                if let Some(e) = e {
                    self.vermerke(e, z.stelle(0, platz));
                }
                spalten.push(None);
                continue;
            }
            let (name, einheit) = crate::lesen::tabellenspalte(eintrag);
            let e = self
                .bereiche
                .get(bereich)
                .and_then(|b| b.namen.get(gefaltet(name).as_ref()))
                .copied();
            if einheit.is_some() {
                if let Some(e) = e {
                    self.vermerke(e, z.stelle(0, name));
                }
                spalten.push(None);
                continue;
            }
            let tabelle = e.filter(|e| {
                matches!(
                    self.eintraege.get(*e).map(|e| &e.info),
                    Some(Info::Auswahl { .. })
                )
            });
            match tabelle {
                Some(e) => self.vermerke(e, z.stelle(0, name)),
                // Ein Glied eines Anschlusses (`m.E`) oder eine Größe von anderswo.
                None => self.formel(bereich, z, name),
            }
            spalten.push(tabelle);
        }
    }

    fn benenne(&mut self, bereich: usize, name: &str, stelle: Stelle, info: Info) -> Option<usize> {
        let g = gefaltet(name).into_owned();
        let b = self.bereiche.get(bereich)?;
        let block = matches!(info, Info::Block { .. });
        let vergeben = if block {
            b.bloecke.contains_key(&g)
        } else {
            b.namen.contains_key(&g)
        };
        if name.is_empty() || vergeben {
            return None;
        }
        if !matches!(
            info,
            Info::Groesse
                | Info::Auswahl { .. }
                | Info::Teil { .. }
                | Info::Block { .. }
                | Info::Werkzeug(_)
        ) {
            return None;
        }
        let e = self.lege_an(bereich, name, stelle, info);
        let b = self.bereiche.get_mut(bereich)?;
        if block {
            b.bloecke.insert(g, e);
        } else {
            b.namen.insert(g, e);
            b.folge.push(e);
        }
        Some(e)
    }

    /// Legt die benannte Zeile `name` des Blocks mit mehreren Zeilen an, dessen Kopf der
    /// Eintrag `gruppe` ist. Sie steht im Sichtbereich unter `Gruppe: Zeile` bei den
    /// Blöcken; `stelle` ist die des Zeilennamens.
    fn gruppenzeile(&mut self, gruppe: usize, name: &str, stelle: Stelle, nachweis: bool) {
        let Some(kopf) = self.eintraege.get(gruppe) else {
            return;
        };
        let (bereich, schluessel) = (
            kopf.bereich,
            format!("{}: {}", gefaltet(&kopf.name), gefaltet(name)),
        );
        let Some(b) = self.bereiche.get(bereich) else {
            return;
        };
        if name.is_empty() || b.bloecke.contains_key(&schluessel) {
            return;
        }
        let e = self.lege_an(bereich, name, stelle, Info::Zeile { gruppe, nachweis });
        if let Some(b) = self.bereiche.get_mut(bereich) {
            b.bloecke.insert(schluessel, e);
        }
    }

    /// Legt eine Zeile der Variantentabelle `choice` an: `name` ohne Anführungszeichen, `stelle`
    /// ist die des Namens, wie er dasteht (mit ihnen).
    fn wert(&mut self, auswahl: usize, name: &str, stelle: Stelle) {
        let Some(bereich) = self.eintraege.get(auswahl).map(|a| a.bereich) else {
            return;
        };
        if name.is_empty() || self.wert_von(auswahl, gefaltet(name).as_ref()).is_some() {
            return;
        }
        let e = self.lege_an(bereich, name, stelle, Info::Wert { auswahl });
        if let Some(Eintrag {
            info: Info::Auswahl { werte, .. },
            ..
        }) = self.eintraege.get_mut(auswahl)
        {
            werte.push(e);
        }
    }

    /// Der Wert der Auswahl, den ein Stück Text nennt, mit oder ohne Anführungszeichen
    /// geschrieben.
    pub(crate) fn wert_im_text(&self, auswahl: usize, stueck: &str) -> Option<usize> {
        self.wert_von(auswahl, gefaltet(ohne_anfuehrungszeichen(stueck)).as_ref())
    }

    /// Der Wert `name` (gefaltet, ohne Anführungszeichen) der Auswahl.
    pub(crate) fn wert_von(&self, auswahl: usize, name: &str) -> Option<usize> {
        let Info::Auswahl { werte, .. } = &self.eintraege.get(auswahl)?.info else {
            return None;
        };
        werte.iter().copied().find(|w| {
            self.eintraege
                .get(*w)
                .is_some_and(|e| gefaltet(&e.name) == name)
        })
    }

    /// Das Ziel eines Eintrags.
    pub(crate) fn ziel(&self, eintrag: &Eintrag) -> Ziel {
        let sicht = || {
            self.bereiche.get(eintrag.bereich).map_or_else(
                || Sichtbereich {
                    datei: String::new(),
                    baustein: None,
                },
                |b| b.sicht.clone(),
            )
        };
        let name = gefaltet(&eintrag.name).into_owned();
        match &eintrag.info {
            Info::Groesse => Ziel::Groesse {
                bereich: sicht(),
                name,
            },
            Info::Auswahl { .. } => Ziel::Auswahl {
                bereich: sicht(),
                name,
            },
            Info::Wert { auswahl } => Ziel::Wert {
                bereich: sicht(),
                auswahl: self
                    .eintraege
                    .get(*auswahl)
                    .map(|a| gefaltet(&a.name).into_owned())
                    .unwrap_or_default(),
                name,
            },
            Info::Block { .. } => Ziel::Block {
                bereich: sicht(),
                name,
            },
            Info::Zeile { gruppe, .. } => Ziel::Zeile {
                bereich: sicht(),
                gruppe: self
                    .eintraege
                    .get(*gruppe)
                    .map(|g| gefaltet(&g.name).into_owned())
                    .unwrap_or_default(),
                name,
            },
            Info::Teil { .. } => Ziel::Teil {
                bereich: sicht(),
                name,
            },
            Info::Werkzeug(_) => Ziel::Werkzeug {
                bereich: sicht(),
                name,
            },
            Info::Baustein { .. } => Ziel::Baustein {
                datei: sicht().datei,
                name,
            },
            Info::Punkt => Ziel::Punkt {
                datei: sicht().datei,
                name,
            },
            Info::Datenreihe => Ziel::Datenreihe {
                datei: sicht().datei,
                name,
            },
            Info::Frage => Ziel::Frage {
                datei: sicht().datei,
                name,
            },
            Info::Datei { pfad, .. } => Ziel::Datei { pfad: pfad.clone() },
        }
    }

    /// Die Zeile `nummer` (ab 1) der gelesenen Datei, ohne Zeilenende.
    pub(crate) fn zeile(&self, nummer: usize) -> Option<&str> {
        let text = self.texte.first()?;
        let von = *self.anfaenge.get(nummer.checked_sub(1)?)?;
        let bis = self.anfaenge.get(nummer).copied().unwrap_or(text.len());
        Some(text.get(von..bis)?.trim_end_matches(['\n', '\r']))
    }

    /// Zahl der Zeilen der gelesenen Datei.
    pub(crate) fn anzahl_zeilen(&self) -> usize {
        self.anfaenge.len()
    }

    /// Die Zeile, in der ein Eintrag festgelegt ist, auch in einer genutzten Datei.
    pub(crate) fn zeile_des_eintrags(&self, eintrag: &Eintrag) -> Option<Zeile<'_>> {
        let datei = eintrag.stelle.datei.nummer();
        let zeile = if datei == 0 {
            self.zeile(eintrag.stelle.zeile)?
        } else {
            self.texte
                .get(datei)?
                .lines()
                .nth(eintrag.stelle.zeile.checked_sub(1)?)?
        };
        Some(Zeile::neu(eintrag.stelle.zeile, zeile))
    }

    /// Die Größe eines Eintrags, aus ihrer Zeile gelesen; `None`, wenn die Zeile nicht
    /// lesbar ist.
    /// Für einen Anschluss mit Art (`port a: Flange "…"`) der Text hinter dem Doppelpunkt
    /// (Art und Beschreibung), wie er dasteht; `None` für alles andere.
    pub(crate) fn hinter_anschlussart(&self, eintrag: &Eintrag) -> Option<&str> {
        let zeile = self.zeile_des_eintrags(eintrag)?;
        if zeile.wort != "port" {
            return None;
        }
        crate::lesen::buendelzeile(zeile.rest).map(|(_, hinter)| hinter.trim())
    }

    pub(crate) fn groesse(&self, eintrag: &Eintrag) -> Option<Groesse> {
        let zeile = self.zeile_des_eintrags(eintrag)?;
        let anschluss = zeile.wort == "port"
            && self
                .bereiche
                .get(eintrag.bereich)
                .is_some_and(|b| b.sicht.baustein.is_some());
        lies_groesse(zeile.rest)
            .ok()
            .map(|g| g.mit_anschluss(anschluss))
    }

    /// Erster Durchgang über eine Datei: was sie festlegt.
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Art von Zeile")]
    fn sammle(&mut self, datei: usize, text: &str) {
        let haupt = datei == 0;
        let wurzel = haupt.then_some(0);
        let mut aktuell = wurzel;
        let mut katalog = None;
        // Der Kopf der Tabelle bricht nach einem Komma um: In welchem Bereich die Zeilen
        // darunter noch Spalten erklären.
        let mut kopf_offen: Option<usize> = None;
        // Der Eintrag des Kopfs `block Name:` ohne Inhalt, unter dem die Zeilen laufen.
        let mut gruppenkopf: Option<usize> = None;
        let pfad = self.dateien.get(datei).cloned().unwrap_or_default();
        for (z, reihe) in gang(text) {
            match reihe {
                Some(Reihenart::Katalog) => {
                    if let Some(bereich) = kopf_offen {
                        self.kopfgroessen(bereich, datei, &z, z.inhalt);
                        if !z.inhalt.ends_with(',') {
                            kopf_offen = None;
                        }
                        continue;
                    }
                    if let Some(k) = katalog {
                        let name = crate::lesen::tabellenzeile(z.inhalt).0;
                        self.wert(k, ohne_anfuehrungszeichen(name), z.stelle(datei, name));
                    }
                    continue;
                }
                Some(Reihenart::Block) => {
                    if haupt && let Some(bereich) = aktuell {
                        self.symbole.push((bereich, z.nummer, z.nummer));
                    }
                    continue;
                }
                Some(Reihenart::Symbol) => {
                    if haupt && let Some(symbol) = self.symbole.last_mut() {
                        symbol.2 = z.nummer;
                    }
                    continue;
                }
                Some(Reihenart::Frage) => {
                    if haupt && let Some(frage) = self.fragenabschnitte.last_mut() {
                        frage.1 = z.nummer;
                    }
                    continue;
                }
                Some(Reihenart::Gruppe) => {
                    if let Some(kopf) = gruppenkopf {
                        let nachweis = z.inhalt.contains("<=") || z.inhalt.contains(">=");
                        if nachweis
                            && let Some(Info::Block { nachweis }) =
                                self.eintraege.get_mut(kopf).map(|e| &mut e.info)
                        {
                            *nachweis = true;
                        }
                        if let Some((name, _)) = teile_einmal(z.inhalt, ':') {
                            let name = name.trim();
                            self.gruppenzeile(kopf, name, z.stelle(datei, name), nachweis);
                        }
                    }
                    continue;
                }
                Some(_) => continue,
                None => katalog = None,
            }
            gruppenkopf = None;
            let wort = z.wort;
            if wort == FRAGE {
                if haupt {
                    self.fragenabschnitte.push((z.nummer, z.nummer));
                    let name = erstes_wort(z.rest).0;
                    let g = gefaltet(name).into_owned();
                    if aktuell == wurzel && !name.is_empty() && !self.fragen.contains_key(&g) {
                        let e = self.lege_an(0, name, z.stelle(datei, name), Info::Frage);
                        self.fragen.insert(g, e);
                    }
                }
                continue;
            }
            if matches!(wort, "component" | crate::anschlussart::CONNECTOR) {
                let name = erstes_wort(z.rest).0;
                let g = gefaltet(name).into_owned();
                if let Some(offen) = aktuell.filter(|b| Some(*b) != wurzel)
                    && let Some(b) = self.bereiche.get_mut(offen)
                {
                    b.zeilen.1 = z.nummer.saturating_sub(1);
                }
                aktuell = None;
                let gebraucht = haupt || self.gebraucht.get(datei).is_some_and(|b| b.contains(&g));
                if gebraucht
                    && !name.is_empty()
                    && !self.bausteine.contains_key(&(datei, g.clone()))
                {
                    let bereich = self.bereiche.len();
                    self.bereiche.push(Bereich {
                        sicht: Sichtbereich {
                            datei: pfad.clone(),
                            baustein: Some(g.clone()),
                        },
                        datei,
                        namen: HashMap::new(),
                        bloecke: HashMap::new(),
                        folge: Vec::new(),
                        zeilen: (z.nummer, usize::MAX),
                    });
                    let e = self.lege_an(
                        bereich,
                        name,
                        z.stelle(datei, name),
                        Info::Baustein { bereich },
                    );
                    self.bausteine.insert((datei, g), e);
                    self.bausteinfolge.push(e);
                    aktuell = Some(bereich);
                }
                continue;
            }
            if wort == "end" {
                if let Some(offen) = aktuell.filter(|b| Some(*b) != wurzel)
                    && let Some(b) = self.bereiche.get_mut(offen)
                {
                    b.zeilen.1 = z.nummer;
                }
                aktuell = wurzel;
                continue;
            }
            let Some(bereich) = aktuell else { continue };
            match wort {
                "quantity" | "port" | "domain" | crate::anschlussart::FLOW => {
                    let name = kopfname_stueck(Elementart::Groesse, z.rest);
                    self.benenne(bereich, name, z.stelle(datei, name), Info::Groesse);
                }
                crate::lesen::VARIANTEN => {
                    let (name, spalten) = crate::lesen::tabellenkopf(z.rest);
                    let info = Info::Auswahl {
                        werte: Vec::new(),
                        katalog: spalten.is_some(),
                    };
                    let Some(e) = self.benenne(bereich, name, z.stelle(datei, name), info) else {
                        continue;
                    };
                    katalog = Some(e);
                    if let Some(spalten) = spalten {
                        // Der Kopf erklärt seine Größen.
                        self.kopfgroessen(bereich, datei, &z, spalten);
                        kopf_offen = z.inhalt.ends_with(',').then_some(bereich);
                    }
                }
                "part" => {
                    let Some((name, nach)) = z.benannt() else {
                        continue;
                    };
                    let baustein = nach.split_once('(').map_or(nach, |(b, _)| b).trim();
                    let info = Info::Teil {
                        baustein: gefaltet(baustein).into_owned(),
                        geschrieben: baustein.to_owned(),
                    };
                    self.benenne(bereich, name, z.stelle(datei, name), info);
                }
                "block" | "cases" | "steps" | "curve" => {
                    let Some((name, nach)) = z.benannt() else {
                        continue;
                    };
                    let nachweis = wort == "block" && (nach.contains("<=") || nach.contains(">="));
                    let info = Info::Block { nachweis };
                    let e = self.benenne(bereich, name, z.stelle(datei, name), info);
                    gruppenkopf = e.filter(|_| wort == "block" && nach.trim().is_empty());
                }
                w if Werkzeugart::von(w).is_some() => {
                    if let Some(art) = Werkzeugart::von(w) {
                        let name = erstes_wort(z.rest).0;
                        self.benenne(bereich, name, z.stelle(datei, name), Info::Werkzeug(art));
                    }
                }
                "point" | "data" if haupt && bereich == 0 => {
                    let Some((name, _)) = z.benannt() else {
                        continue;
                    };
                    let g = gefaltet(name).into_owned();
                    let punkt = wort == "point";
                    let vergeben = if punkt {
                        self.punkte.contains_key(&g)
                    } else {
                        self.daten.contains_key(&g)
                    };
                    if name.is_empty() || vergeben {
                        continue;
                    }
                    let info = if punkt { Info::Punkt } else { Info::Datenreihe };
                    let e = self.lege_an(0, name, z.stelle(datei, name), info);
                    if punkt {
                        self.punkte.insert(g, e);
                    } else {
                        self.daten.insert(g, e);
                    }
                }
                _ => {}
            }
        }
        if let Some(offen) = aktuell.filter(|b| Some(*b) != wurzel)
            && let Some(b) = self.bereiche.get_mut(offen)
        {
            b.zeilen.1 = text.lines().count();
        }
    }

    /// Vermerkt ein Vorkommen des Eintrags.
    fn vermerke(&mut self, eintrag: usize, stelle: Stelle) {
        let festlegung = self
            .eintraege
            .get(eintrag)
            .is_some_and(|e| e.stelle == stelle);
        self.vorkommen.push(Vorkommen {
            stelle,
            eintrag,
            festlegung,
        });
    }

    /// Löst einen Namen oder Pfad im Sichtbereich auf: je aufgelöstem Glied sein Stück und
    /// sein Eintrag. Bricht am ersten Glied ab, das sich nicht auflösen lässt.
    pub(crate) fn glieder<'a>(&self, bereich: usize, pfad: &'a str) -> Vec<(&'a str, usize)> {
        let mut gefunden = Vec::new();
        let mut bereich = bereich;
        let mut glieder = pfad.split('.').peekable();
        while let Some(glied) = glieder.next() {
            let Some(&e) = self
                .bereiche
                .get(bereich)
                .and_then(|b| b.namen.get(gefaltet(glied).as_ref()))
            else {
                break;
            };
            gefunden.push((glied, e));
            if glieder.peek().is_none() {
                break;
            }
            let Some(naechster) = self.eintraege.get(e).and_then(|e| self.bereich_hinter(e)) else {
                break;
            };
            bereich = naechster;
        }
        gefunden
    }

    /// Der Sichtbereich, in den ein Glied eines Pfads führt: für ein Teil sein Baustein,
    /// für einen Anschluss mit Art (`port n: Pin`) die Anschlussart; sonst `None`.
    pub(crate) fn bereich_hinter(&self, eintrag: &Eintrag) -> Option<usize> {
        match &eintrag.info {
            Info::Teil { baustein, .. } => self.bereich_des_bausteins(eintrag.bereich, baustein),
            Info::Groesse => {
                let art = erstes_wort(self.hinter_anschlussart(eintrag)?).0;
                self.bereich_des_bausteins(eintrag.bereich, &gefaltet(art))
            }
            _ => None,
        }
    }

    /// Ob der Sichtbereich eine Anschlussart ist (`connector Pin`): Alle ihre Glieder sind
    /// von außen erreichbar.
    pub(crate) fn ist_anschlussart(&self, bereich: usize) -> bool {
        let Some(b) = self.bereiche.get(bereich) else {
            return false;
        };
        b.sicht.baustein.is_some()
            && self
                .texte
                .get(b.datei)
                .and_then(|t| t.lines().nth(b.zeilen.0.checked_sub(1)?))
                .is_some_and(|z| erstes_wort(z.trim_start()).0 == crate::anschlussart::CONNECTOR)
    }

    /// Vermerkt die Glieder eines Pfads; gibt den Eintrag des ganzen Pfads, wenn er sich
    /// ganz auflösen lässt.
    fn pfad(&mut self, bereich: usize, z: &Zeile<'_>, pfad: &str) -> Option<usize> {
        let glieder = self.glieder(bereich, pfad);
        let ganz = glieder.len() == pfad.split('.').count();
        let letzter = glieder.last().map(|(_, e)| *e);
        for (glied, e) in glieder {
            self.vermerke(e, z.stelle(0, glied));
        }
        letzter.filter(|_| ganz)
    }

    /// Vermerkt alle Namen einer Formel oder Liste.
    fn formel(&mut self, bereich: usize, z: &Zeile<'_>, text: &str) {
        for wort in namen_in(text) {
            if !KONSTANTEN.contains(&wort) {
                self.pfad(bereich, z, wort);
            }
        }
    }

    /// Vermerkt die Namen einer Bedingung; nach `Auswahl is` steht einer ihrer Werte.
    fn bedingung(&mut self, bereich: usize, z: &Zeile<'_>, text: &str) {
        let mut vorher = None;
        let mut nach_ist = false;
        for wort in woerter(text) {
            match wort {
                "is" => {
                    nach_ist = true;
                    continue;
                }
                "and" | "or" => {
                    vorher = None;
                    nach_ist = false;
                    continue;
                }
                _ => {}
            }
            if nach_ist {
                if let Some(a) = vorher
                    && let Some(w) = self.wert_im_text(a, wort)
                {
                    self.vermerke(w, z.stelle(0, wort));
                }
                vorher = None;
                nach_ist = false;
            } else {
                // Ein Stück eines Vergleichs oder der Name vor `ist`.
                vorher = None;
                for name in namen_in(wort) {
                    if !KONSTANTEN.contains(&name) {
                        vorher = self.pfad(bereich, z, name);
                    }
                }
            }
        }
    }

    /// Eine Zeile `if`/`else` unter `cases`.
    fn fallzeile(&mut self, bereich: usize, z: &Zeile<'_>) {
        let (vor, nach) = teile_einmal(z.inhalt, ':').unwrap_or((z.inhalt, ""));
        if Fallzeile::von(z.wort) == Some(Fallzeile::Wenn) {
            self.bedingung(bereich, z, erstes_wort(vor).1);
        }
        self.formel(bereich, z, nach);
    }

    /// Eine Zeile unter `steps`: `per` nennt Werte der Auswahl.
    fn stufenzeile(&mut self, auswahl: Option<usize>, z: &Zeile<'_>) {
        if Fallzeile::von(z.wort) == Some(Fallzeile::Je)
            && let (Some(a), Some((_, nach))) = (auswahl, z.inhalt.split_once(':'))
        {
            for w in teile(nach, ',').map(str::trim) {
                if let Some(e) = self.wert_im_text(a, w) {
                    self.vermerke(e, z.stelle(0, w));
                }
            }
        }
    }

    /// Die Namen im Inhalt einer Zeile `block`, `cases`, `steps` oder `curve` nach
    /// dem Doppelpunkt; gibt die Auswahl hinter `per`.
    fn blockinhalt(
        &mut self,
        bereich: usize,
        z: &Zeile<'_>,
        wort: &str,
        nach: &str,
    ) -> Option<usize> {
        let mut auswahl = None;
        match wort {
            "block" => {
                let (erstes, weiter) = erstes_wort(nach);
                let inhalt = match erstes {
                    "depends" | "balance" | "scaling" => weiter,
                    _ => nach,
                };
                self.formel(bereich, z, inhalt);
            }
            "cases" => {}
            _ => {
                // `ziel ueber groesse [je Auswahl]`
                let mut nach_je = false;
                for w in namen_in(nach) {
                    match w {
                        "over" => {}
                        "per" => nach_je = true,
                        _ => {
                            let e = self.pfad(bereich, z, w);
                            if nach_je {
                                auswahl = e;
                            }
                        }
                    }
                }
            }
        }
        auswahl
    }

    /// Löst den Namen eines Nachweises auf der obersten Ebene auf: ein Block der Ebene
    /// oder, über Teile (`s1.Flanke`), ein Block in ihrem Baustein. Je Glied sein Stück
    /// und sein Eintrag; leer, wenn sich der Name nicht ganz auflösen lässt.
    pub(crate) fn nachweisglieder<'a>(&self, name: &'a str) -> Vec<(&'a str, usize)> {
        let mut gefunden = Vec::new();
        let mut bereich = 0;
        let mut rest = name;
        loop {
            let Some(b) = self.bereiche.get(bereich) else {
                return Vec::new();
            };
            if let Some(&e) = b.bloecke.get(gefaltet(rest.trim()).as_ref()) {
                gefunden.push((rest.trim(), e));
                return gefunden;
            }
            let Some((teil, weiter)) = rest.split_once('.') else {
                return Vec::new();
            };
            let Some(&e) = b.namen.get(gefaltet(teil.trim()).as_ref()) else {
                return Vec::new();
            };
            let Some(Eintrag {
                info: Info::Teil { baustein, .. },
                ..
            }) = self.eintraege.get(e)
            else {
                return Vec::new();
            };
            let Some(naechster) = self.bereich_des_bausteins(bereich, baustein) else {
                return Vec::new();
            };
            gefunden.push((teil.trim(), e));
            bereich = naechster;
            rest = weiter;
        }
    }

    /// Eine Zeile im Abschnitt `question`: die Namen des Modells, die sie nennt. Die eigenen
    /// Größen und Blöcke der Frage kennt das Verzeichnis nicht.
    fn fragezeile(
        &mut self,
        z: &Zeile<'_>,
        tabelle: &mut Option<Fragewort>,
        auswahl: &mut Option<usize>,
    ) {
        let Some(wort) = Fragewort::von(z.wort) else {
            // Zeilen unter `faelle` und `stufen`.
            match *tabelle {
                Some(Fragewort::Faelle) => self.fallzeile(0, z),
                Some(Fragewort::Stufen) => self.stufenzeile(*auswahl, z),
                _ => {}
            }
            return;
        };
        *tabelle = None;
        let Ok(zeile) = zerlege_zeile(wort, z.rest) else {
            return;
        };
        match zeile {
            // `known Tabelle = Zeile` nennt auch die Zeile, selbst wenn ihr Name unlesbar
            // ist: Die Korrektur findet sie so (`6204` ohne Anführungszeichen).
            Fragezeile::Bekannt(paare) => {
                for paar in paare {
                    if let Some(e) = self.pfad(0, z, paar.name)
                        && let Some(w) = self.wert_im_text(e, paar.wert)
                    {
                        self.vermerke(w, z.stelle(0, paar.wert));
                    }
                }
            }
            Fragezeile::Streuung(paare) | Fragezeile::Spanne(paare) => {
                for paar in paare {
                    self.pfad(0, z, paar.name);
                }
            }
            Fragezeile::Gesucht(namen) | Fragezeile::Konstant(namen) => {
                for name in namen {
                    self.pfad(0, z, name);
                }
            }
            Fragezeile::Nachweise(namen) => {
                for name in namen {
                    // `Gruppe: Zeile`: Der Kopf und, wenn sie einen Namen trägt, die Zeile.
                    if let Some((gruppe, zeile)) = teile_einmal(name, ':')
                        && let Some(kopf) = self.bereiche.first().and_then(|b| {
                            b.bloecke
                                .get(gefaltet(gruppe.trim()).as_ref())
                                .copied()
                                .filter(|e| {
                                    matches!(
                                        self.eintraege.get(*e).map(|e| &e.info),
                                        Some(Info::Block { .. })
                                    )
                                })
                        })
                    {
                        self.vermerke(kopf, z.stelle(0, gruppe.trim()));
                        let schluessel =
                            format!("{}: {}", gefaltet(gruppe.trim()), gefaltet(zeile.trim()));
                        if let Some(e) = self
                            .bereiche
                            .first()
                            .and_then(|b| b.bloecke.get(&schluessel))
                            .copied()
                        {
                            self.vermerke(e, z.stelle(0, zeile.trim()));
                        }
                        continue;
                    }
                    for (glied, e) in self.nachweisglieder(name) {
                        self.vermerke(e, z.stelle(0, glied));
                    }
                }
            }
            Fragezeile::Start(name) => {
                if let Some(&e) = self.punkte.get(gefaltet(name).as_ref()) {
                    self.vermerke(e, z.stelle(0, name));
                }
            }
            Fragezeile::Block(rest) => {
                if let Some((_, nach)) = rest.split_once(':') {
                    self.blockinhalt(0, z, "block", nach);
                }
            }
            Fragezeile::Tabelle(art) => {
                *tabelle = Some(art);
                if let Some((_, nach)) = z.benannt() {
                    *auswahl = self.blockinhalt(0, z, art.wort(), nach);
                }
            }
            Fragezeile::Ziel { groesse, .. } => {
                self.pfad(0, z, groesse);
            }
            Fragezeile::Optimiere(freie) | Fragezeile::Bereich(freie) => {
                for frei in freie {
                    self.pfad(0, z, frei.name);
                }
            }
            Fragezeile::Auslegungsfall { werte, .. } => {
                for paar in werte {
                    self.pfad(0, z, paar.name);
                }
            }
        }
    }

    /// Zweiter Durchgang über die gelesene Datei: jedes Vorkommen eines Namens.
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Art von Zeile")]
    fn verweise(&mut self, text: &str, ordner: &[&str]) {
        let mut aktuell = Some(0);
        // Der Katalog oder die Auswahl hinter `je`, deren Werte die Zeilen nennen.
        let mut auswahl: Option<usize> = None;
        // Je Spalte der Tabelle darüber: die Tabelle, wenn die Spalte eine ist.
        let mut tabellenspalten: Vec<Option<usize>> = Vec::new();
        // Der Kopf der Tabelle bricht nach einem Komma um.
        let mut kopf_offen = false;
        // Der Kopf (`faelle`, `stufen`), unter dem die Zeilen einer Frage gerade stehen.
        let mut tabelle: Option<Fragewort> = None;
        // Der Eintrag des Kopfs `block Name:` ohne Inhalt, unter dem die Zeilen laufen.
        let mut gruppenkopf: Option<usize> = None;
        for (z, reihe) in gang(text) {
            if reihe != Some(Reihenart::Gruppe) {
                gruppenkopf = None;
            }
            match reihe {
                Some(Reihenart::Katalog) => {
                    if kopf_offen {
                        if let Some(bereich) = aktuell {
                            self.kopfspalten(bereich, &z, z.inhalt, &mut tabellenspalten);
                        }
                        kopf_offen = z.inhalt.ends_with(',');
                        continue;
                    }
                    let (name, zellen) = crate::lesen::tabellenzeile(z.inhalt);
                    if let Some(k) = auswahl
                        && let Some(w) = self.wert_im_text(k, name)
                    {
                        self.vermerke(w, z.stelle(0, name));
                    }
                    // Eine Zelle mit Formel nennt Größen; Einheiten in `[...]` nicht.
                    if let (Some(bereich), Some(zellen)) = (aktuell, zellen) {
                        for (k, zelle) in crate::lesen::zellen_von(zellen).enumerate() {
                            // Eine Spalte, die eine Tabelle ist: Die Zelle nennt deren Zeile.
                            if let Some(Some(innen)) = tabellenspalten.get(k) {
                                if let Some(w) = self.wert_im_text(*innen, zelle) {
                                    self.vermerke(w, z.stelle(0, zelle));
                                }
                                continue;
                            }
                            for stueck in ohne_einheiten(zelle) {
                                self.formel(bereich, &z, stueck);
                            }
                        }
                    }
                    continue;
                }
                Some(Reihenart::Faelle) => {
                    let Some(bereich) = aktuell else { continue };
                    self.fallzeile(bereich, &z);
                    continue;
                }
                Some(Reihenart::Stufen) => {
                    self.stufenzeile(auswahl, &z);
                    continue;
                }
                Some(Reihenart::Kennlinie) => continue,
                Some(Reihenart::Gruppe) => {
                    // Die Zeile eines Blocks: `Name: Inhalt` oder nur der Inhalt.
                    let Some(bereich) = aktuell else { continue };
                    let benannt = crate::zeilenname::teile_einmal(z.inhalt, ':');
                    if let Some((name, _)) = benannt
                        && let Some(kopf) = gruppenkopf
                    {
                        let name = name.trim();
                        let e = self
                            .eintraege
                            .get(kopf)
                            .and_then(|k| {
                                self.bereiche.get(bereich)?.bloecke.get(&format!(
                                    "{}: {}",
                                    gefaltet(&k.name),
                                    gefaltet(name)
                                ))
                            })
                            .copied();
                        if let Some(e) = e {
                            self.vermerke(e, z.stelle(0, name));
                        }
                    }
                    let inhalt = benannt.map_or(z.inhalt, |(_, nach)| nach.trim());
                    self.blockinhalt(bereich, &z, "block", inhalt);
                    continue;
                }
                Some(Reihenart::Block | Reihenart::Symbol) => {
                    // Die Größen in den Platzhaltern der Texte im Block.
                    let Some(bereich) = aktuell else { continue };
                    for name in platzhalter_der_zeile(z.inhalt) {
                        self.pfad(bereich, &z, name);
                    }
                    continue;
                }
                Some(Reihenart::Frage) => {
                    if aktuell == Some(0) {
                        self.fragezeile(&z, &mut tabelle, &mut auswahl);
                    }
                    continue;
                }
                Some(Reihenart::Werkzeug(art)) => {
                    // Die Größen des Modells in den Formeln des Werkzeugs.
                    let Some(bereich) = aktuell else { continue };
                    for (von, bis) in crate::werkzeug::formelstuecke(art, z.inhalt) {
                        for name in namen_in(z.inhalt.get(von..bis).unwrap_or_default()) {
                            self.pfad(bereich, &z, name);
                        }
                    }
                    continue;
                }
                None => auswahl = None,
            }
            let wort = z.wort;
            match wort {
                FRAGE => {
                    let name = erstes_wort(z.rest).0;
                    let stelle = z.stelle(0, name);
                    if let Some(&e) = self.fragen.get(gefaltet(name).as_ref())
                        && self.eintraege.get(e).is_some_and(|f| f.stelle == stelle)
                    {
                        self.vermerke(e, stelle);
                    }
                    tabelle = None;
                    continue;
                }
                "component" | crate::anschlussart::CONNECTOR => {
                    let name = erstes_wort(z.rest).0;
                    let stelle = z.stelle(0, name);
                    aktuell = None;
                    if let Some(&e) = self.bausteine.get(&(0, gefaltet(name).into_owned()))
                        && let Some(Eintrag {
                            info: Info::Baustein { bereich },
                            stelle: fest,
                            ..
                        }) = self.eintraege.get(e)
                        && *fest == stelle
                    {
                        aktuell = Some(*bereich);
                        self.vermerke(e, stelle);
                    }
                    continue;
                }
                "end" => {
                    aktuell = Some(0);
                    continue;
                }
                IMPORT => {
                    // Die Namen hinter `:` meinen die importierten Bausteine.
                    if let Ok(zeile) = zerlege_import(z.rest)
                        && let Ok(Namen::Liste(namen)) = zeile.namen
                    {
                        for n in namen {
                            let lokal = gefaltet(n.lokal()).into_owned();
                            let Some(&herkunft) =
                                self.importiert.first().and_then(|i| i.get(&lokal))
                            else {
                                continue;
                            };
                            // Der Name meint den Baustein in seiner Datei, der Alias den
                            // Eintrag der gelesenen Datei.
                            if let Some(&e) = self
                                .bausteine
                                .get(&(herkunft, gefaltet(n.name).into_owned()))
                            {
                                self.vermerke(e, z.stelle(0, n.name));
                            }
                            if let Some(alias) = n.alias
                                && let Some(&e) = self.bausteine.get(&(0, lokal.clone()))
                            {
                                self.vermerke(e, z.stelle(0, alias));
                            }
                        }
                    }
                    let geschrieben = kopfname_stueck(Elementart::Nutze, z.rest);
                    let Ok(pfad) = loese_auf(ordner, geschrieben) else {
                        continue;
                    };
                    let e = if let Some(e) = self.dateiziele.get(&pfad) {
                        *e
                    } else {
                        let nummer = self.dateien.iter().skip(1).position(|d| *d == pfad);
                        let stelle = Stelle {
                            datei: Datei(nummer.map_or(0, |n| n + 1)),
                            zeile: 1,
                            spalte: 1,
                            laenge: 0,
                        };
                        let info = Info::Datei {
                            pfad: pfad.clone(),
                            geladen: nummer.is_some(),
                        };
                        let e = self.lege_an(0, geschrieben, stelle, info);
                        self.dateiziele.insert(pfad, e);
                        e
                    };
                    self.vermerke(e, z.stelle(0, geschrieben));
                    continue;
                }
                _ => {}
            }
            let Some(bereich) = aktuell else { continue };
            let fest = |v: &mut Self, raum: Option<usize>, name: &str| {
                if let Some(e) = raum {
                    v.vermerke(e, z.stelle(0, name));
                }
            };
            let name_in = |v: &Self, name: &str| {
                v.bereiche
                    .get(bereich)
                    .and_then(|b| b.namen.get(gefaltet(name).as_ref()))
                    .copied()
            };
            match wort {
                "quantity" | "port" | "domain" | crate::anschlussart::FLOW => {
                    let name = kopfname_stueck(Elementart::Groesse, z.rest);
                    let e = name_in(self, name);
                    fest(self, e, name);
                    // Die Kurzform `quantity A [m^2] = Formel` nennt Größen.
                    if wort != "domain"
                        && let Some(formel) = crate::lesen::formel_der_groessenzeile(z.rest)
                    {
                        self.formel(bereich, &z, formel);
                    }
                    // `quantity w(x)` nennt die Laufgröße, `domain x [m] 0..L` die Grenzen.
                    let kopf = erstes_wort(z.rest).0;
                    if let Some(lauf) = kopf
                        .strip_prefix(name)
                        .and_then(|r| r.strip_prefix('('))
                        .and_then(|r| r.strip_suffix(')'))
                    {
                        self.formel(bereich, &z, lauf);
                    }
                    if wort == "domain"
                        && let Some((_, nach)) = z.rest.split_once(']')
                    {
                        // `0..L`: Der Punkt gehört sonst zum Namen (`s1.n`).
                        let grenzen = nach.split('"').next().unwrap_or_default();
                        for grenze in grenzen.split("..") {
                            self.formel(bereich, &z, grenze);
                        }
                    }
                }
                w if Werkzeugart::von(w).is_some() => {
                    let name = erstes_wort(z.rest).0;
                    let e = name_in(self, name);
                    fest(self, e, name);
                }
                crate::lesen::VARIANTEN => {
                    let (name, spalten) = crate::lesen::tabellenkopf(z.rest);
                    let e = name_in(self, name);
                    fest(self, e, name);
                    auswahl = e;
                    tabellenspalten.clear();
                    kopf_offen = false;
                    if let Some(spalten) = spalten {
                        self.kopfspalten(bereich, &z, spalten, &mut tabellenspalten);
                        kopf_offen = z.inhalt.ends_with(',');
                    }
                }
                "block" | "cases" | "steps" | "curve" => {
                    let Some((name, nach)) = z.benannt() else {
                        continue;
                    };
                    let e = self
                        .bereiche
                        .get(bereich)
                        .and_then(|b| b.bloecke.get(gefaltet(name).as_ref()))
                        .copied();
                    fest(self, e, name);
                    gruppenkopf = e.filter(|_| wort == "block" && nach.trim().is_empty());
                    if let Some(a) = self.blockinhalt(bereich, &z, wort, nach) {
                        auswahl = Some(a);
                    }
                }
                "part" => {
                    let Some((name, nach)) = z.benannt() else {
                        continue;
                    };
                    let e = name_in(self, name);
                    fest(self, e, name);
                    let (baustein, klammer) = match nach.split_once('(') {
                        Some((b, k)) => (b.trim(), Some(k)),
                        None => (nach.trim(), None),
                    };
                    let innen = self.bereich_des_bausteins(bereich, gefaltet(baustein).as_ref());
                    if innen.is_some() {
                        let datei = self.bereiche.get(bereich).map_or(0, |b| b.datei);
                        let e = self.baustein_fuer(datei, gefaltet(baustein).as_ref());
                        fest(self, e, baustein);
                    }
                    let Some(klammer) = klammer else { continue };
                    let klammer = klammer.trim_end();
                    for paar in klammer.strip_suffix(')').unwrap_or(klammer).split(',') {
                        let (links, rechts) = match paar.split_once('=') {
                            Some((l, r)) => (l.trim(), Some(r.trim())),
                            None => (paar.trim(), None),
                        };
                        if let Some(innen) = innen {
                            self.pfad(innen, &z, links);
                        }
                        if let Some(rechts) = rechts {
                            self.pfad(bereich, &z, rechts);
                        }
                    }
                }
                "point" => {
                    let Some((name, nach)) = z.benannt() else {
                        continue;
                    };
                    let e = self.punkte.get(gefaltet(name).as_ref()).copied();
                    fest(self, e, name);
                    for wert in teile(nach, ',') {
                        let (links, rechts) = match teile_einmal(wert, '=') {
                            Some((l, r)) => (l.trim(), r.trim()),
                            None => (wert.trim(), ""),
                        };
                        if let Some(e) = self.pfad(bereich, &z, links)
                            && let Some(w) = self.wert_im_text(e, rechts)
                        {
                            self.vermerke(w, z.stelle(0, rechts));
                        }
                    }
                }
                "data" | "uncertainty" | "row" => {
                    let Some((name, nach)) = z.benannt() else {
                        continue;
                    };
                    let e = self.daten.get(gefaltet(name).as_ref()).copied();
                    fest(self, e, name);
                    if wort == "data" {
                        self.formel(bereich, &z, nach);
                    }
                }
                _ => {}
            }
        }
    }

    /// Die Nummern der Vorkommen eines Eintrags, in der Reihenfolge des Texts.
    pub(crate) fn vorkommen_von(&self, eintrag: usize) -> &[usize] {
        let von = self.ab.get(eintrag).copied().unwrap_or(0);
        let bis = self.ab.get(eintrag + 1).copied().unwrap_or(von);
        self.nach_eintrag.get(von..bis).unwrap_or_default()
    }

    /// Das Vorkommen an einem Ort: der Name, auf dem oder an dessen Rand der Ort liegt.
    pub(crate) fn vorkommen_an(&self, ort: Textort) -> Option<&Vorkommen> {
        let nach = self
            .vorkommen
            .partition_point(|v| (v.stelle.zeile, v.stelle.spalte) <= (ort.zeile, ort.spalte));
        nach.checked_sub(1)
            .and_then(|i| self.vorkommen.get(i))
            .filter(|v| v.stelle.trifft(ort))
    }

    pub(crate) fn bedeutung(&self, eintrag: &Eintrag) -> Bedeutung {
        let namen = |liste: &[usize]| {
            liste
                .iter()
                .filter_map(|w| self.eintraege.get(*w))
                .map(|w| w.name.clone())
                .collect()
        };
        match &eintrag.info {
            Info::Groesse => Bedeutung::Groesse(self.groesse(eintrag)),
            Info::Auswahl {
                werte,
                katalog: false,
            } => Bedeutung::Auswahl {
                werte: namen(werte),
            },
            Info::Auswahl {
                werte,
                katalog: true,
            } => Bedeutung::Katalog {
                zeilen: namen(werte),
            },
            Info::Wert { auswahl } => Bedeutung::Wert {
                auswahl: self
                    .eintraege
                    .get(*auswahl)
                    .map(|a| a.name.clone())
                    .unwrap_or_default(),
            },
            Info::Block { nachweis } => Bedeutung::Block {
                nachweis: *nachweis,
            },
            Info::Zeile { gruppe, nachweis } => Bedeutung::Zeile {
                gruppe: self
                    .eintraege
                    .get(*gruppe)
                    .map(|g| g.name.clone())
                    .unwrap_or_default(),
                nachweis: *nachweis,
            },
            Info::Teil { geschrieben, .. } => Bedeutung::Teil {
                baustein: geschrieben.clone(),
            },
            Info::Baustein { .. } => Bedeutung::Baustein,
            Info::Werkzeug(art) => Bedeutung::Werkzeug(*art),
            Info::Punkt => Bedeutung::Punkt,
            Info::Datenreihe => Bedeutung::Datenreihe,
            Info::Frage => Bedeutung::Frage,
            Info::Datei { .. } => Bedeutung::Datei,
        }
    }

    /// Was an einem Ort der gelesenen Datei steht: ein Name mit Bedeutung, Festlegung und
    /// Verwendungen, ein Schlüsselwort, eine Funktion oder nichts. Die Schreibmarke direkt
    /// hinter einem Wort zählt zu ihm.
    #[must_use]
    pub fn auskunft(&self, ort: Textort) -> Auskunft {
        if let Some(v) = self.vorkommen_an(ort)
            && let Some(eintrag) = self.eintraege.get(v.eintrag)
        {
            let verwendungen = self
                .vorkommen_von(v.eintrag)
                .iter()
                .filter_map(|i| self.vorkommen.get(*i))
                .filter(|v| !v.festlegung)
                .map(|v| v.stelle)
                .collect();
            let geladen = !matches!(eintrag.info, Info::Datei { geladen: false, .. });
            return Auskunft::Name(Box::new(Namensauskunft {
                stelle: v.stelle,
                name: eintrag.name.clone(),
                ziel: self.ziel(eintrag),
                bedeutung: self.bedeutung(eintrag),
                festlegung: geladen.then_some(eintrag.stelle),
                verwendungen,
            }));
        }
        self.wort_an(ort).unwrap_or(Auskunft::Nichts)
    }

    /// Schlüsselwort, Funktion oder Konstante an einem Ort.
    fn wort_an(&self, ort: Textort) -> Option<Auskunft> {
        let zeile = self.zeile(ort.zeile)?;
        let zeichen: Vec<char> = zeile.chars().collect();
        let marke = ort.spalte.checked_sub(1)?;
        let davor = zeichen.get(..marke)?;
        // Nicht im Kommentar und nicht in einer Beschreibung.
        if marke > ohne_kommentar(zeile).chars().count()
            || davor.iter().filter(|z| **z == '"').count() % 2 == 1
        {
            return None;
        }
        let ist_wort = |z: &char| z.is_alphanumeric() || *z == '_';
        let anfang = marke - davor.iter().rev().take_while(|z| ist_wort(z)).count();
        let ende = marke
            + zeichen
                .get(marke..)?
                .iter()
                .take_while(|z| ist_wort(z))
                .count();
        let wort: String = zeichen.get(anfang..ende)?.iter().collect();
        if wort.is_empty() {
            return None;
        }
        let stelle = Stelle {
            datei: Datei::HAUPT,
            zeile: ort.zeile,
            spalte: anfang + 1,
            laenge: ende - anfang,
        };
        let erstes = zeichen.get(..anfang)?.iter().all(|z| z.is_whitespace());
        let schluessel = if erstes {
            kopfart(&wort) != Elementart::Unbekannt || Fallzeile::von(&wort).is_some()
        } else {
            RESERVIERT.contains(&wort.as_str()) || wort == "scaling"
        };
        if schluessel {
            return Some(Auskunft::Schluesselwort {
                wort: wort.clone(),
                stelle,
            });
        }
        let aufruf = zeichen.get(ende..)?.iter().find(|z| !z.is_whitespace()) == Some(&'(');
        if aufruf
            && (FUNKTIONEN.contains(&wort.as_str()) || crate::werkzeug::ist_ergebnisfunktion(&wort))
        {
            return Some(Auskunft::Funktion { name: wort, stelle });
        }
        KONSTANTEN
            .contains(&wort.as_str())
            .then_some(Auskunft::Konstante { stelle })
    }
}
