//! Platz und Metadaten am Ende einer Kopfzeile: `@ x, y {Schlüssel: Wert; …}`.
//!
//! ```text
//! <Element> <Beschreibung>  @ x, y  {rotate: 90; mirror: yes}  # Kommentar
//! ```
//!
//! Der Anhang beginnt am ersten `@` oder `{` außerhalb von `"…"` und endet am Zeilenende
//! (ein abgesetzter Block `{ … }` darf über mehrere Zeilen gehen). Alle Leser der
//! Elementzeilen sehen nur den Rest ([`teile`]); der Anhang kann so keine Formel und keine
//! Beschreibung stören. Die Rechnung merkt nichts davon.
//!
//! Ein Wert ist einfach (Zahlen, Wörter und Texte, mit Komma getrennt), ein Block `{ … }`
//! aus Paaren oder eine Auflistung `[ … ]` aus Objekten `name(Argumente)` mit wahlweisem
//! Block dahinter. Inline trennt `;` die Paare und `,` die Einträge einer Auflistung,
//! abgesetzt das Zeilenende. Jeder Schlüssel steht in einem Block einmal.
//!
//! Bekannt sind `rotate` und `mirror` (typisierte Sichten [`Anhang::drehung`],
//! [`Anhang::spiegelung`]); jeder andere Schlüssel bleibt stehen und gibt einen Hinweis.
//! Kaputte Angaben geben einen Hinweis mit Korrektur, das Element gilt weiter. Ein Anhang
//! an einer Zeile, die kein Knoten im Bild ist, ist ein Fehler ([`LeseUrsache::AnhangOhneKnoten`]).
//!
//! `component`, `connector` und die Datei tragen ihre Metadaten als eigenen Block `{ … }`
//! (eine Zeile, die mit `{` beginnt) in ihrem Inneren ([`BehaelterBlock`]).

use std::fmt;

use crate::bild::{Hinweis, Hinweisursache};
use crate::lesen::{LeseFehler, LeseUrsache, erstes_wort, ohne_kommentar};
use crate::textstelle::{Karten, Stelle};

/// Plätze liegen im Raster von dieser Größe.
pub const RASTER: i64 = 10;

/// Die Mitte eines Knotens im Bild seiner Ebene, `y` nach unten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Platz {
    /// Von links.
    pub x: i64,
    /// Von oben.
    pub y: i64,
}

impl Platz {
    /// Ob beide Zahlen im Raster liegen.
    #[must_use]
    pub fn im_raster(self) -> bool {
        self.x % RASTER == 0 && self.y % RASTER == 0
    }

    /// Auf das Raster gerundet (halbe Schritte nach außen).
    #[must_use]
    pub fn gerastert(self) -> Self {
        fn runde(z: i64) -> i64 {
            let halb = RASTER / 2;
            let rest = z.rem_euclid(RASTER);
            let unten = z - rest;
            if z >= 0 {
                if rest >= halb { unten + RASTER } else { unten }
            } else if rest > halb {
                unten + RASTER
            } else {
                unten
            }
        }
        Self {
            x: runde(self.x),
            y: runde(self.y),
        }
    }
}

/// Drehung im Uhrzeigersinn (`rotate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Drehwinkel {
    /// 0 Grad.
    Null,
    /// 90 Grad.
    Neunzig,
    /// 180 Grad.
    Hundertachtzig,
    /// 270 Grad.
    Zweihundertsiebzig,
}

impl Drehwinkel {
    /// Alle vier, im Uhrzeigersinn.
    pub const ALLE: [Self; 4] = [
        Self::Null,
        Self::Neunzig,
        Self::Hundertachtzig,
        Self::Zweihundertsiebzig,
    ];

    /// Die Grad.
    #[must_use]
    pub fn grad(self) -> u16 {
        match self {
            Self::Null => 0,
            Self::Neunzig => 90,
            Self::Hundertachtzig => 180,
            Self::Zweihundertsiebzig => 270,
        }
    }

    /// Aus Grad; `None` für alles außer 0, 90, 180, 270.
    #[must_use]
    pub fn aus_grad(grad: i64) -> Option<Self> {
        Self::ALLE.into_iter().find(|d| i64::from(d.grad()) == grad)
    }
}

/// Spiegelung vor der Drehung (`mirror`): links und rechts getauscht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spiegelung {
    /// `no`.
    Nein,
    /// `yes`.
    Ja,
}

/// Ein Stück des Texts als Bytes der Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Spanne {
    /// Erstes Byte.
    pub von: usize,
    /// Byte hinter dem letzten.
    pub bis: usize,
}

/// Ein einfacher Wert.
#[derive(Debug, Clone, PartialEq)]
pub enum Atom {
    /// Eine Zahl.
    Zahl(f64),
    /// Ein Wort (`yes`, `below`).
    Wort(String),
    /// Ein Text in `"…"`, ohne die Anführungszeichen.
    Text(String),
}

/// Der Wert eines Paars.
#[derive(Debug, Clone, PartialEq)]
pub enum Wert {
    /// Zahlen, Wörter und Texte, mit Komma getrennt.
    Einfach(Vec<Atom>),
    /// Ein Block aus Paaren.
    Block(Block),
    /// Eine Auflistung von Objekten; die Reihenfolge zählt.
    Liste(Vec<Objekt>),
}

/// Ein Objekt einer Auflistung: `rect(-50, -15, 50, 15)`, wahlweise mit Block dahinter.
#[derive(Debug, Clone, PartialEq)]
pub struct Objekt {
    /// Der Name.
    pub name: String,
    /// Die Argumente in den runden Klammern.
    pub argumente: Vec<Atom>,
    /// Der Block dahinter.
    pub block: Option<Block>,
    /// Wo das Objekt im Text steht, vom Namen bis zur letzten Klammer.
    pub spanne: Spanne,
}

/// Ein Paar `Schlüssel: Wert`.
#[derive(Debug, Clone, PartialEq)]
pub struct Paar {
    /// Der Schlüssel.
    pub schluessel: String,
    /// Der Wert.
    pub wert: Wert,
    /// Wo das Paar im Text steht.
    pub spanne: Spanne,
}

/// Ein Block `{ … }` aus Paaren; jeder Schlüssel steht einmal (der erste gilt).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    /// Die Paare in der Reihenfolge des Texts, ohne doppelte Schlüssel.
    pub paare: Vec<Paar>,
}

impl Block {
    /// Der Wert eines Schlüssels.
    #[must_use]
    pub fn wert(&self, schluessel: &str) -> Option<&Wert> {
        self.paare
            .iter()
            .find(|p| p.schluessel == schluessel)
            .map(|p| &p.wert)
    }

    /// Ob der Block kein Paar hat.
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.paare.is_empty()
    }
}

/// Der Anhang einer Kopfzeile: Platz und Metadaten.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Anhang {
    /// Der Platz hinter `@`.
    pub platz: Option<Platz>,
    /// Die Metadaten im Block.
    pub block: Block,
    /// Der ganze Anhang im Text.
    pub spanne: Option<Spanne>,
}

impl Anhang {
    /// Die Drehung; `None`, wenn sie fehlt oder kaputt ist.
    #[must_use]
    pub fn drehung(&self) -> Option<Drehwinkel> {
        match self.block.wert("rotate")? {
            Wert::Einfach(a) => match a.as_slice() {
                [Atom::Zahl(z)] => ganz(*z).and_then(Drehwinkel::aus_grad),
                _ => None,
            },
            _ => None,
        }
    }

    /// Die Spiegelung; `None`, wenn sie fehlt oder kaputt ist.
    #[must_use]
    pub fn spiegelung(&self) -> Option<Spiegelung> {
        match self.block.wert("mirror")? {
            Wert::Einfach(a) => match a.as_slice() {
                [Atom::Wort(w)] if w == "yes" => Some(Spiegelung::Ja),
                [Atom::Wort(w)] if w == "no" => Some(Spiegelung::Nein),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Der Anhang einer Elementzeile.
#[derive(Debug, Clone, PartialEq)]
pub struct KnotenAnhang {
    /// Die Zeile des Kopfs, ab 1.
    pub zeile: usize,
    /// Das Schlüsselwort der Zeile (`quantity`, `block`, …).
    pub wort: String,
    /// Der Name des Elements, wie er dasteht (leer, wenn die Zeile keinen nennt).
    pub name: String,
    /// Platz und Metadaten.
    pub anhang: Anhang,
}

/// Der eigene Block eines Behälters oder der Datei.
#[derive(Debug, Clone, PartialEq)]
pub struct BehaelterBlock {
    /// Die erste Zeile des Blocks, ab 1.
    pub zeile: usize,
    /// Der Baustein oder die Anschlussart; `None` für die Datei.
    pub behaelter: Option<String>,
    /// Die Metadaten.
    pub block: Block,
}

/// Alle gelesenen Metadaten der gelesenen Datei.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Metadaten {
    /// Die Anhänge der Elementzeilen, in der Reihenfolge des Texts.
    pub knoten: Vec<KnotenAnhang>,
    /// Die Blöcke der Behälter und der Datei.
    pub behaelter: Vec<BehaelterBlock>,
}

impl Metadaten {
    /// Der Anhang der Elementzeile `zeile`.
    #[must_use]
    pub fn an_zeile(&self, zeile: usize) -> Option<&KnotenAnhang> {
        self.knoten.iter().find(|k| k.zeile == zeile)
    }
}

/// Wo ein Anhang im Text steht, für Ausgrauen und Falten im Editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anhangsstelle {
    /// Zeile des ersten Zeichens (`@` oder `{`), ab 1.
    pub zeile: usize,
    /// Spalte des ersten Zeichens in Zeichen, ab 1.
    pub spalte: usize,
    /// Letzte Zeile des Anhangs, ab 1; größer als `zeile` bei einem abgesetzten Block.
    pub bis_zeile: usize,
}

impl Metadaten {
    /// Die Stellen aller Anhänge von Elementzeilen im Text, in Textreihenfolge.
    /// `text` muss der Text sein, aus dem gelesen wurde.
    #[must_use]
    pub fn anhangsstellen(&self, text: &str) -> Vec<Anhangsstelle> {
        let ort = |byte: usize| {
            let davor = text.get(..byte).unwrap_or("");
            let zeile = davor.matches('\n').count() + 1;
            let anfang = davor.rfind('\n').map_or(0, |i| i + 1);
            let spalte = davor.get(anfang..).map_or(0, |s| s.chars().count()) + 1;
            (zeile, spalte)
        };
        let mut stellen: Vec<Anhangsstelle> = self
            .knoten
            .iter()
            .filter_map(|k| k.anhang.spanne)
            .map(|sp| {
                let (zeile, spalte) = ort(sp.von);
                let (bis_zeile, _) = ort(sp.bis.saturating_sub(1).max(sp.von));
                Anhangsstelle {
                    zeile,
                    spalte,
                    bis_zeile,
                }
            })
            .collect();
        stellen.sort_by_key(|s| (s.zeile, s.spalte));
        stellen
    }
}

fn ganz(z: f64) -> Option<i64> {
    #[expect(clippy::cast_possible_truncation, reason = "geprüft gleich danach")]
    let i = z as i64;
    #[expect(clippy::cast_precision_loss, reason = "Vergleich mit der Eingabe")]
    let gleich = (i as f64 - z).abs() < f64::EPSILON && z.abs() < 1e12;
    gleich.then_some(i)
}

// ---------------------------------------------------------------------------------------
// Zeilen mit Anhang abtrennen

/// Eine Kopfzeile oder ein Block eines Behälters, vom Anhang getrennt.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Teil<'a> {
    /// Nummer der ersten Zeile, ab 1.
    pub(crate) nummer: usize,
    /// Die Zeile ohne Kommentar und Anhang, ohne Leerraum am Rand; leer bei einem Block.
    pub(crate) kopf: &'a str,
    /// Byte, an dem der Kopf endet (dahinter beginnt der Leerraum vor dem Anhang).
    pub(crate) kopf_ende: usize,
    /// Der Anhang von `@` oder `{` bis zum letzten Zeichen, über mehrere Zeilen bei einem
    /// abgesetzten Block, ohne den Kommentar dahinter.
    pub(crate) anhang: Option<&'a str>,
    /// Byte, an dem der Anhang beginnt.
    pub(crate) anhang_von: usize,
}

/// Byte, an dem `stueck` in `text` beginnt (`stueck` muss ein Stück von `text` sein).
fn versatz(text: &str, stueck: &str) -> usize {
    stueck.as_ptr().addr().saturating_sub(text.as_ptr().addr())
}

/// Erstes `@` oder `{` außerhalb von `"…"`.
pub(crate) fn anhangsanfang(inhalt: &str) -> Option<usize> {
    let mut in_text = false;
    for (i, z) in inhalt.char_indices() {
        match z {
            '"' => in_text = !in_text,
            '@' | '{' if !in_text => return Some(i),
            _ => {}
        }
    }
    None
}

/// Die bekannten Schlüssel und je Schlüssel die erlaubten Werte, für die Vervollständigung.
pub(crate) const BEKANNTE: [(&str, &[&str]); 2] = [
    ("rotate", &["0", "90", "180", "270"]),
    ("mirror", &["yes", "no"]),
];

/// Tiefe der Klammern `{` und `[` hinter einer Zeile, gegeben die Tiefe davor.
pub(crate) fn tiefe_nach(zeile: &str, mut tiefe: usize) -> usize {
    let mut in_text = false;
    for z in zeile.chars() {
        match z {
            '"' => in_text = !in_text,
            '{' | '[' if !in_text => tiefe += 1,
            '}' | ']' if !in_text => tiefe = tiefe.saturating_sub(1),
            _ => {}
        }
    }
    tiefe
}

/// Wie eine Zeile zum Anhang `@ x, y {…}` steht, Zeile für Zeile gelesen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Anhangsart {
    /// Eine Zeile mit Kopf (auch leer, ein Kommentar oder eine Leerzeile); `inhalt` ist
    /// der Kopf ohne Kommentar und Anhang.
    Kopf,
    /// Eine Zeile, die mit einem Anhang beginnt, ohne Kopf: der Block eines Behälters.
    Block,
    /// Eine Folgezeile eines abgesetzten Anhangs oder Blocks.
    Folge,
}

/// Liest Zeilen eines Texts nacheinander und merkt, ob ein abgesetzter Anhang offen ist.
#[derive(Debug, Default)]
pub(crate) struct Anhangsgang {
    tiefe: usize,
}

impl Anhangsgang {
    /// Die Art der nächsten Zeile und ihr Inhalt: ohne Kommentar, ohne Anhang, ohne
    /// Leerraum am Rand (leer bei `Block` und bei `Folge`).
    pub(crate) fn zeile<'a>(&mut self, roh: &'a str) -> (Anhangsart, &'a str) {
        let roh = roh.trim_end_matches(['\n', '\r']);
        let inhalt = ohne_kommentar(roh);
        if self.tiefe > 0 {
            if roh.trim().is_empty() {
                self.tiefe = 0;
            } else {
                self.tiefe = tiefe_nach(inhalt, self.tiefe);
                return (Anhangsart::Folge, "");
            }
        }
        match anhangsanfang(inhalt) {
            None => (Anhangsart::Kopf, inhalt.trim()),
            Some(start) => {
                self.tiefe = tiefe_nach(inhalt.get(start..).unwrap_or_default(), 0);
                let kopf = inhalt.get(..start).unwrap_or_default().trim();
                if kopf.is_empty() {
                    (Anhangsart::Block, "")
                } else {
                    (Anhangsart::Kopf, kopf)
                }
            }
        }
    }
}

/// Der Anhang der ersten Zeile eines Stücks Text, mit seinen Stellen im Stück.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Anhangsort {
    /// Byte, an dem der Kopf endet.
    pub(crate) kopf_ende: usize,
    /// Byte, an dem der Anhang beginnt.
    pub(crate) von: usize,
    /// Byte hinter dem Anhang.
    pub(crate) bis: usize,
    /// Der gelesene Anhang.
    pub(crate) anhang: Anhang,
}

/// Der Anhang der ersten Zeile mit Inhalt in `text`; `None` ohne Anhang.
pub(crate) fn erster_anhang(text: &str) -> Option<Anhangsort> {
    let teil = teile(text).into_iter().next()?;
    let anhang_text = teil.anhang?;
    let bis = teil.anhang_von + anhang_text.len();
    let (anhang, _) = lies_anhang(text, teil.anhang_von, bis);
    Some(Anhangsort {
        kopf_ende: teil.kopf_ende,
        von: teil.anhang_von,
        bis,
        anhang,
    })
}

/// Tiefe der Klammern, die der Anhang einer Zeile (ohne Kommentar) offen lässt.
pub(crate) fn anhangs_tiefe(inhalt: &str) -> usize {
    anhangsanfang(inhalt).map_or(0, |p| tiefe_nach(inhalt.get(p..).unwrap_or_default(), 0))
}

/// Teilt einen Text in Kopfzeilen und Blöcke von Behältern, ohne Kommentare und Leerzeilen,
/// den Anhang je Zeile abgetrennt.
pub(crate) fn teile(text: &str) -> Vec<Teil<'_>> {
    let mut offset = 0_usize;
    let zeilen: Vec<(usize, &str)> = text
        .split('\n')
        .map(|zeile| {
            let von = offset;
            offset += zeile.len() + 1;
            (von, zeile.strip_suffix('\r').unwrap_or(zeile))
        })
        .collect();
    let mut aus = Vec::new();
    let mut index = 0;
    while let Some(&(von, roh)) = zeilen.get(index) {
        let nummer = index + 1;
        index += 1;
        let inhalt = ohne_kommentar(roh);
        let Some(start) = anhangsanfang(inhalt) else {
            let kopf = inhalt.trim();
            if !kopf.is_empty() {
                aus.push(Teil {
                    nummer,
                    kopf,
                    kopf_ende: versatz(text, kopf) + kopf.len(),
                    anhang: None,
                    anhang_von: 0,
                });
            }
            continue;
        };
        let kopf = inhalt.get(..start).unwrap_or_default().trim();
        let anhang_von = von + start;
        let mut ende = anhang_von + inhalt.get(start..).unwrap_or_default().trim_end().len();
        let mut tiefe = tiefe_nach(inhalt.get(start..).unwrap_or_default(), 0);
        while tiefe > 0 {
            let Some(&(zeilenstart, folge)) = zeilen.get(index) else {
                break;
            };
            if folge.trim().is_empty() {
                break;
            }
            let inhalt_folge = ohne_kommentar(folge);
            tiefe = tiefe_nach(inhalt_folge, tiefe);
            if !inhalt_folge.trim().is_empty() {
                ende = zeilenstart + inhalt_folge.trim_end().len();
            }
            index += 1;
        }
        aus.push(Teil {
            nummer,
            kopf,
            kopf_ende: if kopf.is_empty() {
                von
            } else {
                versatz(text, kopf) + kopf.len()
            },
            anhang: text.get(anhang_von..ende),
            anhang_von,
        });
    }
    aus
}

// ---------------------------------------------------------------------------------------
// Lesen des Anhangs

/// Was am Anhang nicht stimmt; die Stellen sind Bytes der Datei.
#[derive(Debug, Clone, PartialEq)]
enum Befund {
    Unbekannt {
        schluessel: String,
        paar: Spanne,
    },
    Kaputt {
        schluessel: String,
        soll: &'static str,
        paar: Spanne,
    },
    Doppelt {
        schluessel: String,
        paar: Spanne,
    },
    PlatzKaputt {
        platz: Spanne,
    },
    PlatzRaster {
        platz: Spanne,
        gelesen: Platz,
    },
    Offen {
        schliessen: String,
        ende: usize,
    },
    Unlesbar {
        rest: Spanne,
    },
}

struct Leser<'a> {
    text: &'a str,
    pos: usize,
    bis: usize,
    /// Klammern, die offen blieben, innerste zuerst.
    offen: String,
}

type Lesen<T> = Result<T, ()>;

fn ist_wortzeichen(z: char) -> bool {
    z.is_alphanumeric() || z == '_'
}

impl Leser<'_> {
    fn peek(&self) -> Option<char> {
        self.text
            .get(self.pos..self.bis)
            .and_then(|t| t.chars().next())
    }

    fn weiter(&mut self) {
        if let Some(z) = self.peek() {
            self.pos += z.len_utf8();
        }
    }

    /// Leerzeichen und Tabs.
    fn leerraum(&mut self) {
        while self.peek().is_some_and(|z| z == ' ' || z == '\t') {
            self.weiter();
        }
    }

    /// Leerraum, Zeilenenden, Kommentare und `;`: was Paare trennt.
    fn trenner(&mut self) {
        while let Some(z) = self.peek() {
            match z {
                z if z.is_whitespace() || z == ';' => self.weiter(),
                '#' => {
                    while self.peek().is_some_and(|z| z != '\n') {
                        self.weiter();
                    }
                }
                _ => break,
            }
        }
    }

    /// Leerraum, Zeilenenden, Kommentare und `,`: was Einträge einer Auflistung trennt.
    fn listentrenner(&mut self) {
        while let Some(z) = self.peek() {
            match z {
                z if z.is_whitespace() || z == ',' => self.weiter(),
                '#' => {
                    while self.peek().is_some_and(|z| z != '\n') {
                        self.weiter();
                    }
                }
                _ => break,
            }
        }
    }

    fn wort(&mut self) -> Option<String> {
        let von = self.pos;
        while self.peek().is_some_and(ist_wortzeichen) {
            self.weiter();
        }
        (self.pos > von).then(|| self.text.get(von..self.pos).unwrap_or_default().to_owned())
    }

    fn atom(&mut self) -> Lesen<Atom> {
        match self.peek() {
            Some('"') => {
                self.weiter();
                let von = self.pos;
                while self.peek().is_some_and(|z| z != '"' && z != '\n') {
                    self.weiter();
                }
                let text = self.text.get(von..self.pos).unwrap_or_default().to_owned();
                if self.peek() == Some('"') {
                    self.weiter();
                    Ok(Atom::Text(text))
                } else {
                    Err(())
                }
            }
            Some(z) if z.is_ascii_digit() || z == '-' || z == '+' || z == '.' => {
                let von = self.pos;
                self.weiter();
                while self
                    .peek()
                    .is_some_and(|z| z.is_ascii_digit() || matches!(z, '.' | 'e' | 'E' | '-' | '+'))
                {
                    self.weiter();
                }
                self.text
                    .get(von..self.pos)
                    .and_then(|t| t.parse::<f64>().ok())
                    .filter(|z| z.is_finite())
                    .map(Atom::Zahl)
                    .ok_or(())
            }
            Some(z) if ist_wortzeichen(z) => self.wort().map(Atom::Wort).ok_or(()),
            _ => Err(()),
        }
    }

    /// Einfache Werte, mit Komma getrennt, bis `stop` (nicht verbraucht).
    fn atome(&mut self, stop: impl Fn(char) -> bool) -> Lesen<Vec<Atom>> {
        let mut atome = Vec::new();
        loop {
            self.leerraum();
            atome.push(self.atom()?);
            self.leerraum();
            match self.peek() {
                Some(',') => self.weiter(),
                Some(z) if stop(z) || z == '#' || z == '\n' || z == ';' || z == '}' => {
                    return Ok(atome);
                }
                None => return Ok(atome),
                _ => return Err(()),
            }
        }
    }

    fn objekt(&mut self, befunde: &mut Vec<Befund>) -> Lesen<Objekt> {
        let von = self.pos;
        let name = self.wort().ok_or(())?;
        self.leerraum();
        if self.peek() != Some('(') {
            return Err(());
        }
        self.weiter();
        self.leerraum();
        let argumente = if self.peek() == Some(')') {
            Vec::new()
        } else {
            self.atome(|z| z == ')')?
        };
        if self.peek() == Some(')') {
            self.weiter();
        } else if self.peek().is_none() {
            self.offen.push(')');
            return Err(());
        } else {
            return Err(());
        }
        self.leerraum();
        let block = if self.peek() == Some('{') {
            Some(self.block(befunde)?)
        } else {
            None
        };
        Ok(Objekt {
            name,
            argumente,
            block,
            spanne: Spanne { von, bis: self.pos },
        })
    }

    fn liste(&mut self, befunde: &mut Vec<Befund>) -> Lesen<Vec<Objekt>> {
        self.weiter(); // [
        let mut objekte = Vec::new();
        loop {
            self.listentrenner();
            match self.peek() {
                Some(']') => {
                    self.weiter();
                    return Ok(objekte);
                }
                None => {
                    self.offen.push(']');
                    return Err(());
                }
                _ => {
                    let Ok(objekt) = self.objekt(befunde) else {
                        if self.peek().is_none() {
                            self.offen.push(']');
                        }
                        return Err(());
                    };
                    objekte.push(objekt);
                }
            }
        }
    }

    fn wert(&mut self, befunde: &mut Vec<Befund>) -> Lesen<Wert> {
        self.leerraum();
        match self.peek() {
            Some('[') => self.liste(befunde).map(Wert::Liste),
            Some('{') => self.block(befunde).map(Wert::Block),
            _ => self.atome(|_| false).map(Wert::Einfach),
        }
    }

    /// Ein Block ab `{`.
    fn block(&mut self, befunde: &mut Vec<Befund>) -> Lesen<Block> {
        self.weiter(); // {
        let mut block = Block::default();
        loop {
            self.trenner();
            match self.peek() {
                Some('}') => {
                    self.weiter();
                    return Ok(block);
                }
                None => {
                    self.offen.push('}');
                    return Err(());
                }
                Some(_) => {}
            }
            let von = self.pos;
            let Some(schluessel) = self.wort() else {
                return Err(());
            };
            self.leerraum();
            if self.peek() != Some(':') {
                self.pos = von;
                return Err(());
            }
            self.weiter();
            let Ok(wert) = self.wert(befunde) else {
                if self.peek().is_none() {
                    self.offen.push('}');
                }
                return Err(());
            };
            let spanne = Spanne { von, bis: self.pos };
            if block.paare.iter().any(|p| p.schluessel == schluessel) {
                befunde.push(Befund::Doppelt {
                    schluessel,
                    paar: spanne,
                });
            } else {
                block.paare.push(Paar {
                    schluessel,
                    wert,
                    spanne,
                });
            }
        }
    }
}

/// Prüft die Schlüssel des Blocks: bekannte auf ihren Wert, andere melden.
fn pruefe_schluessel(block: &Block, befunde: &mut Vec<Befund>) {
    for paar in &block.paare {
        let kaputt = |soll| Befund::Kaputt {
            schluessel: paar.schluessel.clone(),
            soll,
            paar: paar.spanne,
        };
        match paar.schluessel.as_str() {
            "rotate" => {
                let gut = matches!(&paar.wert, Wert::Einfach(a) if matches!(a.as_slice(), [Atom::Zahl(z)] if ganz(*z).and_then(Drehwinkel::aus_grad).is_some()));
                if !gut {
                    befunde.push(kaputt("0, 90, 180, 270"));
                }
            }
            "mirror" => {
                let gut = matches!(&paar.wert, Wert::Einfach(a) if matches!(a.as_slice(), [Atom::Wort(w)] if w == "yes" || w == "no"));
                if !gut {
                    befunde.push(kaputt("yes, no"));
                }
            }
            // Der Wert wird dort geprüft, wo er gelesen wird ([`crate::symbol`]).
            "pin" | "symbol" => {}
            _ => befunde.push(Befund::Unbekannt {
                schluessel: paar.schluessel.clone(),
                paar: paar.spanne,
            }),
        }
    }
}

/// Liest den Anhang `text` ganz, nur wenn er sich ohne Verlust neu schreiben lässt: ohne
/// doppelte Schlüssel, unlesbaren Rest, offene Klammer und kaputten Platz.
pub(crate) fn lies_anhang_genau(text: &str) -> Option<Anhang> {
    let (anhang, befunde) = lies_anhang(text, 0, text.len());
    befunde
        .iter()
        .all(|b| {
            matches!(
                b,
                Befund::Unbekannt { .. } | Befund::Kaputt { .. } | Befund::PlatzRaster { .. }
            )
        })
        .then_some(anhang)
}

/// Liest den Anhang `text[von..bis]`.
fn lies_anhang(text: &str, von: usize, bis: usize) -> (Anhang, Vec<Befund>) {
    let mut anhang = Anhang {
        spanne: Some(Spanne { von, bis }),
        ..Anhang::default()
    };
    let mut befunde = Vec::new();
    let mut leser = Leser {
        text,
        pos: von,
        bis,
        offen: String::new(),
    };
    if leser.peek() == Some('@') {
        let at = leser.pos;
        leser.weiter();
        // Bis zur Klammer oder zum Ende der Zeile.
        let ab = leser.pos;
        let mut in_text = false;
        while let Some(z) = leser.peek() {
            if z == '"' {
                in_text = !in_text;
            }
            if !in_text && (z == '{' || z == '\n') {
                break;
            }
            leser.weiter();
        }
        let region = text.get(ab..leser.pos).unwrap_or_default();
        let platz = Spanne {
            von: at,
            bis: ab + region.trim_end().len(),
        };
        let zahlen: Option<Vec<i64>> = region
            .split(',')
            .map(|s| {
                let s = s.trim();
                s.parse::<i64>().ok().filter(|_| !s.starts_with('+'))
            })
            .collect();
        match zahlen.as_deref() {
            Some(&[x, y]) => {
                let p = Platz { x, y };
                anhang.platz = Some(p);
                if !p.im_raster() {
                    befunde.push(Befund::PlatzRaster { platz, gelesen: p });
                }
            }
            _ => befunde.push(Befund::PlatzKaputt { platz }),
        }
    }
    leser.leerraum();
    if leser.peek() == Some('{') {
        if let Ok(block) = leser.block(&mut befunde) {
            anhang.block = block;
        } else {
            if leser.offen.is_empty() {
                let rest_von = leser.pos.min(bis);
                befunde.push(Befund::Unlesbar {
                    rest: Spanne { von: rest_von, bis },
                });
            } else {
                befunde.push(Befund::Offen {
                    schliessen: leser.offen.clone(),
                    ende: bis,
                });
            }
            return (anhang, befunde);
        }
    }
    leser.leerraum();
    if leser.pos < bis {
        befunde.push(Befund::Unlesbar {
            rest: Spanne {
                von: leser.pos,
                bis,
            },
        });
    }
    pruefe_schluessel(&anhang.block, &mut befunde);
    // Die Befunde in der Reihenfolge des Texts.
    befunde.sort_by_key(befund_ort);
    (anhang, befunde)
}

fn befund_ort(b: &Befund) -> usize {
    match b {
        Befund::Unbekannt { paar, .. }
        | Befund::Kaputt { paar, .. }
        | Befund::Doppelt { paar, .. } => paar.von,
        Befund::PlatzKaputt { platz } | Befund::PlatzRaster { platz, .. } => platz.von,
        Befund::Offen { ende, .. } => *ende,
        Befund::Unlesbar { rest } => rest.von,
    }
}

// ---------------------------------------------------------------------------------------
// Meldungen

/// Eine Änderung des Texts, die einen Hinweis behebt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aenderung {
    /// Ein Stück ersetzen.
    Ersetze {
        /// Die Stelle in der gelesenen Datei.
        stelle: Stelle,
        /// Der neue Text.
        text: String,
    },
    /// Eine ganze Zeile entfernen.
    ZeileEntfernen {
        /// Die Zeile, ab 1.
        zeile: usize,
    },
}

/// Was an Platz und Metadaten einer Zeile nicht stimmt. Das Element und das Modell gelten
/// weiter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetadatenHinweis {
    /// Ein Schlüssel, den der Kern nicht kennt; er bleibt stehen.
    UnbekannterSchluessel {
        /// Der Schlüssel.
        schluessel: String,
    },
    /// Der Wert eines bekannten Schlüssels ist kaputt.
    WertKaputt {
        /// Der Schlüssel.
        schluessel: String,
        /// Was gilt, zum Lesen.
        soll: String,
    },
    /// Ein Schlüssel steht zweimal im Block; der erste gilt.
    DoppelterSchluessel {
        /// Der Schlüssel.
        schluessel: String,
    },
    /// Hinter `@` stehen nicht zwei ganze Zahlen.
    PlatzUnlesbar,
    /// Der Platz liegt nicht im 10er-Raster.
    PlatzNichtImRaster {
        /// Der Platz, wie er dasteht.
        x: i64,
        /// Der Platz, wie er dasteht.
        y: i64,
    },
    /// Eine Klammer ist nicht geschlossen.
    KlammerOffen {
        /// Die fehlenden Zeichen.
        schliessen: String,
    },
    /// Der Rest des Anhangs ist nicht lesbar.
    AnhangUnlesbar,
    /// Ein Behälter hat schon einen Block; weitere zählen nicht.
    ZweiterBlock,
    /// `pin` steht an einer Zeile, die kein `port` in einem Baustein ist.
    PinOhnePort,
    /// `symbol` steht nicht im Block eines Bausteins.
    SymbolOhneBaustein,
}

impl fmt::Display for MetadatenHinweis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnbekannterSchluessel { schluessel } => schreibe!(
                f,
                "Schlüssel \"{schluessel}\" kennt der Kern nicht; er bleibt stehen und ändert nichts",
                "the core does not know the key \"{schluessel}\"; it stays and changes nothing"
            ),
            Self::WertKaputt { schluessel, soll } => schreibe!(
                f,
                "Der Wert von \"{schluessel}\" ist nicht lesbar; erlaubt: {soll}",
                "the value of \"{schluessel}\" is not readable; allowed: {soll}"
            ),
            Self::DoppelterSchluessel { schluessel } => schreibe!(
                f,
                "Schlüssel \"{schluessel}\" steht zweimal im Block; der erste gilt",
                "the key \"{schluessel}\" appears twice in the block; the first one counts"
            ),
            Self::PlatzUnlesbar => schreibe!(
                f,
                "Hinter @ gehören zwei ganze Zahlen, etwa `@ 40, 480`",
                "@ must be followed by two whole numbers, like `@ 40, 480`"
            ),
            Self::PlatzNichtImRaster { x, y } => schreibe!(
                f,
                "Der Platz {x}, {y} liegt nicht im 10er-Raster",
                "the place {x}, {y} is not on the grid of 10"
            ),
            Self::KlammerOffen { schliessen } => schreibe!(
                f,
                "Klammer nicht geschlossen; es fehlt `{schliessen}`",
                "bracket not closed; `{schliessen}` is missing"
            ),
            Self::AnhangUnlesbar => schreibe!(
                f,
                "Dieser Teil des Anhangs ist nicht lesbar",
                "this part of the attachment is not readable"
            ),
            Self::ZweiterBlock => schreibe!(
                f,
                "Ein Behälter trägt höchstens einen eigenen Block; dieser zählt nicht",
                "a container carries at most one block of its own; this one does not count"
            ),
            Self::PinOhnePort => schreibe!(
                f,
                "`pin` gehört an die Zeile eines `port` in einem Baustein; hier ändert es nichts",
                "`pin` belongs on the line of a `port` in a component; here it changes nothing"
            ),
            Self::SymbolOhneBaustein => schreibe!(
                f,
                "`symbol` gehört in den Block eines Bausteins; hier ändert es nichts",
                "`symbol` belongs in the block of a component; here it changes nothing"
            ),
        }
    }
}

/// Die Stelle eines Stücks der Datei; über mehrere Zeilen nur die erste.
pub(crate) fn stelle_von(text: &str, karten: &Karten<'_>, von: usize, bis: usize) -> Stelle {
    let stueck = text.get(von..bis).unwrap_or_default();
    let erste = stueck.split('\n').next().unwrap_or_default();
    karten.stelle(erste)
}

/// Ob `von..bis` in einer Zeile liegt.
fn einzeilig(text: &str, von: usize, bis: usize) -> bool {
    text.get(von..bis).is_some_and(|s| !s.contains('\n'))
}

fn ersetze(
    text: &str,
    karten: &Karten<'_>,
    von: usize,
    bis: usize,
    neu: &str,
) -> Option<Aenderung> {
    einzeilig(text, von, bis).then(|| Aenderung::Ersetze {
        stelle: stelle_von(text, karten, von, bis),
        text: neu.to_owned(),
    })
}

/// Entfernt `von..bis` samt Leerraum davor.
fn entferne_mit_leerraum(
    text: &str,
    karten: &Karten<'_>,
    von: usize,
    bis: usize,
) -> Option<Aenderung> {
    let vor = text.get(..von)?;
    let nach_leerraum = vor.trim_end_matches([' ', '\t']).len();
    ersetze(text, karten, nach_leerraum, bis, "")
}

/// Entfernt ein Paar samt einem Trenner: das ganze Zeilenende, wenn es allein in der Zeile
/// steht.
fn entferne_paar(text: &str, karten: &Karten<'_>, paar: Spanne) -> Option<Aenderung> {
    let zeilenanfang = text.get(..paar.von)?.rfind('\n').map_or(0, |i| i + 1);
    let zeilenende = text
        .get(paar.bis..)?
        .find('\n')
        .map_or(text.len(), |i| paar.bis + i);
    let davor = text.get(zeilenanfang..paar.von)?;
    let dahinter = text.get(paar.bis..zeilenende)?;
    let dahinter_inhalt = ohne_kommentar(dahinter).trim();
    if davor.trim().is_empty() && dahinter_inhalt.is_empty() {
        let nummer = text.get(..paar.von)?.matches('\n').count() + 1;
        return Some(Aenderung::ZeileEntfernen { zeile: nummer });
    }
    // Inline: das Paar mit dem `;` davor, sonst mit dem `;` dahinter.
    let vor = text.get(..paar.von)?.trim_end_matches([' ', '\t']);
    if let Some(ohne) = vor.strip_suffix(';') {
        let von = ohne.trim_end_matches([' ', '\t']).len();
        return ersetze(text, karten, von, paar.bis, "");
    }
    let rest = text.get(paar.bis..)?;
    let nach = rest.trim_start_matches([' ', '\t']);
    let nach = nach.strip_prefix(';').unwrap_or(nach);
    let nach = nach.trim_start_matches([' ', '\t']);
    let bis = text.len() - nach.len();
    ersetze(text, karten, paar.von, bis, "")
}

fn hinweis_aus(
    text: &str,
    karten: &Karten<'_>,
    befund: Befund,
    ende_anhang: usize,
    kopf_ende: usize,
) -> Hinweis {
    let (stelle, meldung, aenderung) = match befund {
        Befund::Unbekannt { schluessel, paar } => (
            stelle_von(text, karten, paar.von, paar.bis),
            MetadatenHinweis::UnbekannterSchluessel { schluessel },
            None,
        ),
        Befund::Kaputt {
            schluessel,
            soll,
            paar,
        } => (
            stelle_von(text, karten, paar.von, paar.bis),
            MetadatenHinweis::WertKaputt {
                schluessel,
                soll: soll.to_owned(),
            },
            entferne_paar(text, karten, paar),
        ),
        Befund::Doppelt { schluessel, paar } => (
            stelle_von(text, karten, paar.von, paar.bis),
            MetadatenHinweis::DoppelterSchluessel { schluessel },
            entferne_paar(text, karten, paar),
        ),
        Befund::PlatzKaputt { platz } => (
            stelle_von(text, karten, platz.von, platz.bis),
            MetadatenHinweis::PlatzUnlesbar,
            entferne_mit_leerraum(text, karten, platz.von, platz.bis),
        ),
        Befund::PlatzRaster { platz, gelesen } => {
            let rund = gelesen.gerastert();
            (
                stelle_von(text, karten, platz.von, platz.bis),
                MetadatenHinweis::PlatzNichtImRaster {
                    x: gelesen.x,
                    y: gelesen.y,
                },
                ersetze(
                    text,
                    karten,
                    platz.von,
                    platz.bis,
                    &format!("@ {}, {}", rund.x, rund.y),
                ),
            )
        }
        Befund::Offen { schliessen, ende } => {
            let ende = ende.min(ende_anhang);
            let zeichen = text.get(..ende).and_then(|t| t.chars().next_back());
            let vor = ende.saturating_sub(zeichen.map_or(0, char::len_utf8));
            let stelle = stelle_von(text, karten, vor, ende);
            (
                stelle,
                MetadatenHinweis::KlammerOffen {
                    schliessen: schliessen.clone(),
                },
                Some(Aenderung::Ersetze {
                    stelle: Stelle {
                        spalte: stelle.spalte + stelle.laenge,
                        laenge: 0,
                        ..stelle
                    },
                    text: schliessen,
                }),
            )
        }
        Befund::Unlesbar { rest } => (
            stelle_von(text, karten, rest.von, rest.bis),
            MetadatenHinweis::AnhangUnlesbar,
            entferne_mit_leerraum(text, karten, rest.von.max(kopf_ende), rest.bis),
        ),
    };
    Hinweis {
        stelle,
        ursache: Hinweisursache::Metadaten { meldung, aenderung },
    }
}

/// Zeilen, die ein Knoten im Bild sind und einen Anhang tragen dürfen.
pub(crate) fn ist_knoten(wort: &str) -> bool {
    matches!(
        wort,
        "quantity"
            | "port"
            | "block"
            | "part"
            | "domain"
            | "variants"
            | "cases"
            | "steps"
            | "curve"
    ) || crate::werkzeug::woerter().any(|w| w == wort)
}

/// Zeilen, die bis `end` reichen.
fn eroeffnet_abschnitt(wort: &str) -> bool {
    matches!(wort, "component" | "connector" | "question")
        || crate::werkzeug::woerter().any(|w| w == wort)
}

/// Hinweise für `pin` und `symbol` an der falschen Stelle, mit Korrektur „entfernen“.
fn fehlplatziert(
    text: &str,
    karten: &Karten<'_>,
    block: &Block,
    pin_erlaubt: bool,
    symbol_erlaubt: bool,
    hinweise: &mut Vec<Hinweis>,
) {
    for paar in &block.paare {
        let meldung = match paar.schluessel.as_str() {
            "pin" if !pin_erlaubt => MetadatenHinweis::PinOhnePort,
            "symbol" if !symbol_erlaubt => MetadatenHinweis::SymbolOhneBaustein,
            _ => continue,
        };
        hinweise.push(Hinweis {
            stelle: stelle_von(text, karten, paar.spanne.von, paar.spanne.bis),
            ursache: Hinweisursache::Metadaten {
                meldung,
                aenderung: entferne_paar(text, karten, paar.spanne),
            },
        });
    }
}

/// Liest Platz und Metadaten der gelesenen Datei: Fehler an Zeilen ohne Knoten, Hinweise
/// zu allem anderen.
#[expect(clippy::too_many_lines, reason = "ein Schritt je Art von Metadaten")]
pub(crate) fn lies_metadaten(
    text: &str,
    karten: &Karten<'_>,
) -> (Metadaten, Vec<LeseFehler>, Vec<Hinweis>) {
    let mut metadaten = Metadaten::default();
    let mut fehler = Vec::new();
    let mut hinweise = Vec::new();
    // Offene Abschnitte: Wort und Name.
    let mut stapel: Vec<(String, String)> = Vec::new();
    for teil in teile(text) {
        let Some(anhang_text) = teil.anhang else {
            let (wort, rest) = erstes_wort(teil.kopf);
            if wort == "end" {
                stapel.pop();
            } else if eroeffnet_abschnitt(wort) {
                stapel.push((wort.to_owned(), name_von(rest)));
            }
            continue;
        };
        let bis = teil.anhang_von + anhang_text.len();
        let (wort, rest) = erstes_wort(teil.kopf);
        if teil.kopf.is_empty() && anhang_text.starts_with('{') {
            // Der eigene Block eines Behälters oder der Datei.
            let eigner = match stapel.last() {
                None => Some(None),
                Some((w, n)) if w == "component" || w == "connector" => Some(Some(n.clone())),
                Some(_) => None,
            };
            let Some(eigner) = eigner else {
                let w = stapel.last().map_or("", |(w, _)| w.as_str()).to_owned();
                fehler.push(LeseFehler {
                    stelle: stelle_von(text, karten, teil.anhang_von, bis),
                    ursache: LeseUrsache::AnhangOhneKnoten {
                        wort: w,
                        entfernbar: false,
                    },
                    art: crate::lesen::Fehlerart::Eigen,
                });
                continue;
            };
            let (anhang, befunde) = lies_anhang(text, teil.anhang_von, bis);
            for b in befunde {
                hinweise.push(hinweis_aus(text, karten, b, bis, teil.kopf_ende));
            }
            let im_baustein = stapel.last().is_some_and(|(w, _)| w == "component");
            fehlplatziert(
                text,
                karten,
                &anhang.block,
                false,
                im_baustein,
                &mut hinweise,
            );
            if metadaten.behaelter.iter().any(|b| b.behaelter == eigner) {
                hinweise.push(Hinweis {
                    stelle: stelle_von(text, karten, teil.anhang_von, bis),
                    ursache: Hinweisursache::Metadaten {
                        meldung: MetadatenHinweis::ZweiterBlock,
                        aenderung: None,
                    },
                });
            } else {
                metadaten.behaelter.push(BehaelterBlock {
                    zeile: teil.nummer,
                    behaelter: eigner,
                    block: anhang.block,
                });
            }
            continue;
        }
        if !ist_knoten(wort) {
            let entfernbar = einzeilig(text, teil.kopf_ende, bis);
            fehler.push(LeseFehler {
                stelle: stelle_von(text, karten, teil.kopf_ende, bis),
                ursache: LeseUrsache::AnhangOhneKnoten {
                    wort: wort.to_owned(),
                    entfernbar,
                },
                art: crate::lesen::Fehlerart::Eigen,
            });
            if wort == "end" {
                stapel.pop();
            } else if eroeffnet_abschnitt(wort) {
                stapel.push((wort.to_owned(), name_von(rest)));
            }
            continue;
        }
        let (anhang, befunde) = lies_anhang(text, teil.anhang_von, bis);
        for b in befunde {
            hinweise.push(hinweis_aus(text, karten, b, bis, teil.kopf_ende));
        }
        let pin_erlaubt = wort == "port" && stapel.last().is_some_and(|(w, _)| w == "component");
        fehlplatziert(
            text,
            karten,
            &anhang.block,
            pin_erlaubt,
            false,
            &mut hinweise,
        );
        metadaten.knoten.push(KnotenAnhang {
            zeile: teil.nummer,
            wort: wort.to_owned(),
            name: name_von(rest),
            anhang,
        });
        if eroeffnet_abschnitt(wort) {
            stapel.push((wort.to_owned(), name_von(rest)));
        }
    }
    (metadaten, fehler, hinweise)
}

/// Der Name hinter dem Schlüsselwort, ohne `:`.
fn name_von(rest: &str) -> String {
    erstes_wort(rest)
        .0
        .trim_end_matches(':')
        .trim_matches('"')
        .to_owned()
}

/// Das Stück `text` mit unkenntlich gemachtem Anhang an der Kopfzeile, damit ein Umbenennen
/// Namen im Anhang nicht anfasst, und der Anhang für sich. Jedes Zeichen des Anhangs außer
/// dem Zeilenende wird zu `\u{1}`.
pub(crate) fn maskiere_anhang(text: &str) -> (String, Option<String>) {
    let Some(teil) = teile(text).into_iter().next() else {
        return (text.to_owned(), None);
    };
    let Some(anhang) = teil.anhang else {
        return (text.to_owned(), None);
    };
    let von = teil.anhang_von;
    let bis = von + anhang.len();
    let maske: String = anhang
        .chars()
        .map(|c| if c == '\n' || c == '\r' { c } else { '\u{1}' })
        .collect();
    let mut aus = String::with_capacity(text.len());
    aus.push_str(text.get(..von).unwrap_or_default());
    aus.push_str(&maske);
    aus.push_str(text.get(bis..).unwrap_or_default());
    (aus, Some(anhang.to_owned()))
}

/// Setzt den Anhang, den [`maskiere_anhang`] verborgen hat, wieder ein.
pub(crate) fn stelle_anhang_wieder(text: String, anhang: Option<String>) -> String {
    let Some(anhang) = anhang else {
        return text;
    };
    let Some(von) = text.find('\u{1}') else {
        return text;
    };
    let bis = text.rfind('\u{1}').map_or(von, |i| i + '\u{1}'.len_utf8());
    let mut aus = String::with_capacity(text.len() + anhang.len());
    aus.push_str(text.get(..von).unwrap_or_default());
    aus.push_str(&anhang);
    aus.push_str(text.get(bis..).unwrap_or_default());
    aus
}
