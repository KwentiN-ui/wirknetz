//! Formatieren von Platz und Metadaten ([`crate::metadaten`]): der Anhang einer Kopfzeile
//! wird vom Kopf getrennt, kanonisch geschrieben und in einer gemeinsamen Spalte der Gruppe
//! wieder angehängt.
//!
//! - Feste Reihenfolge `rotate`, `mirror`, `pin`, dann alles Weitere in der Reihenfolge des
//!   Texts; Vorgabewerte (`rotate: 0`, `mirror: no`) und ein leerer Block entfallen.
//! - Inline bis [`INLINE_BIS`] Zeichen, sonst abgesetzt: ein Paar je Zeile, eine Ebene
//!   eingerückt, `}` allein. Ein Kommentar hinter einem Paar oder auf eigener Zeile im Block
//!   bleibt erhalten und erzwingt den abgesetzten Block.
//! - Ein Anhang, der sich nicht ohne Verlust neu schreiben lässt (kaputte Klammer,
//!   doppelter Schlüssel, Kommentar in einem mehrzeiligen Wert), bleibt zeichengenau.

use crate::lesen::ohne_kommentar;
use crate::metadaten::{Anhang, Atom, Block, Objekt, Paar, Wert, lies_anhang_genau, teile};

/// So lang darf ein Block inline stehen.
pub(super) const INLINE_BIS: usize = 40;
/// So weit rechts darf ein Anhang in der Spalte beginnen: Zeilen, die damit über diese
/// Länge kämen, bleiben aus der Spalte heraus.
pub(super) const SPALTE_BIS: usize = 100;

/// Ein geschriebener Anhang: erste Zeile und Folgezeilen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Geschrieben {
    /// Der Anhang bis zum Ende der ersten Zeile (`@ 10, 20 {rotate: 90}` oder `@ 10, 20 {`).
    pub(crate) erste: String,
    /// Die Folgezeilen: Ebenen unter der des Stücks (`None`: Zeile, wie sie war) und Text.
    pub(crate) folge: Vec<(Option<usize>, String)>,
    /// Der Kommentar hinter dem Anhang.
    pub(super) kommentar: String,
}

/// Ein bearbeitbarer Anhang: Platz, Block und die Kommentare darin.
#[derive(Debug, Clone, Default)]
pub(crate) struct Bearbeitbar {
    anhang: Anhang,
    kommentare: Vec<Kommentare>,
    schwanz: Vec<String>,
}

impl Bearbeitbar {
    /// Liest `text`, wenn er sich ohne Verlust neu schreiben lässt.
    pub(crate) fn lies(text: &str) -> Option<Self> {
        let anhang = lies_anhang_genau(text)?;
        let (kommentare, schwanz) = kommentare(text, &anhang.block);
        let gezaehlt: usize = kommentare
            .iter()
            .map(|k| k.davor.len() + usize::from(!k.dahinter.is_empty()))
            .sum::<usize>()
            + schwanz.len();
        (gezaehlt == kommentarzeilen(text)).then_some(Self {
            anhang,
            kommentare,
            schwanz,
        })
    }

    /// Setzt oder entfernt den Platz.
    pub(crate) fn setze_platz(&mut self, platz: Option<crate::metadaten::Platz>) {
        self.anhang.platz = platz;
    }

    /// Entfernt ein Paar samt seinen Kommentaren.
    pub(crate) fn entferne(&mut self, schluessel: &str) {
        if let Some(i) = self
            .anhang
            .block
            .paare
            .iter()
            .position(|p| p.schluessel == schluessel)
        {
            self.anhang.block.paare.remove(i);
            if i < self.kommentare.len() {
                self.kommentare.remove(i);
            }
        }
    }

    /// Setzt den Wert eines Schlüssels; ein neuer Schlüssel kommt ans Ende.
    pub(crate) fn setze(&mut self, schluessel: &str, wert: Wert) {
        if let Some(p) = self
            .anhang
            .block
            .paare
            .iter_mut()
            .find(|p| p.schluessel == schluessel)
        {
            p.wert = wert;
        } else {
            self.anhang.block.paare.push(Paar {
                schluessel: schluessel.to_owned(),
                wert,
                spanne: crate::metadaten::Spanne { von: 0, bis: 0 },
            });
            self.kommentare.push(Kommentare {
                davor: Vec::new(),
                dahinter: String::new(),
            });
        }
    }

    /// Ob weder Platz noch Paar übrig sind (nach Abzug der Vorgaben).
    pub(crate) fn schreibe(&self) -> Geschrieben {
        let mit_kommentar = self
            .kommentare
            .iter()
            .any(|k| !k.davor.is_empty() || !k.dahinter.is_empty())
            || !self.schwanz.is_empty();
        schreibe_gelesen(
            &self.anhang,
            &self.kommentare,
            &self.schwanz,
            "",
            mit_kommentar,
        )
    }
}

/// Der geschriebene Anhang als Text über mehrere Zeilen, die Folgezeilen für ein Stück der
/// Tiefe `tiefe` eingerückt; ohne Zeilenende am Schluss.
pub(crate) fn als_text(anhang: &Geschrieben, tiefe: usize, zeilenende: &str) -> String {
    let mut aus = anhang.erste.clone();
    for z in folgezeilen(anhang, tiefe) {
        aus.push_str(zeilenende);
        aus.push_str(&z);
    }
    aus
}

/// Ein Stück ohne Anhang an seiner ersten Zeile und der Anhang für sich.
pub(super) struct Getrennt {
    /// Das Stück, wie es der Formatierer sonst liest.
    pub(super) ohne: String,
    pub(super) anhang: Geschrieben,
}

/// Trennt den Anhang von der ersten Zeile des Stücks `text`; `None` ohne Anhang.
pub(super) fn trenne(text: &str) -> Option<Getrennt> {
    let teil = teile(text).into_iter().next()?;
    let anhang = teil.anhang?;
    if teil.kopf.is_empty() {
        return None;
    }
    let von = teil.anhang_von;
    let bis = von + anhang.len();
    // Die Zeile des Endes und was hinter ihm steht: Kommentar.
    let zeilenende = text.get(bis..)?.find('\n').map_or(text.len(), |i| bis + i);
    let hinter = text.get(bis..zeilenende)?.trim();
    let kommentar = if hinter.starts_with('#') { hinter } else { "" };
    let zeilenanfang = text.get(..von)?.rfind('\n').map_or(0, |i| i + 1);
    let kopf_zeile = text.get(zeilenanfang..von)?.trim_end();
    let mut ohne = String::from(kopf_zeile);
    ohne.push_str(text.get(zeilenende..).unwrap_or_default());
    Some(Getrennt {
        ohne,
        anhang: schreibe(anhang, kommentar),
    })
}

/// Die Zahl, wie sie im Text stand (ganze Zahlen ohne Nachkommastellen).
fn zahl(z: f64) -> String {
    #[expect(clippy::cast_possible_truncation, reason = "nur wenn ganz")]
    let i = z as i64;
    // Genau gleich: `1e-100` ist keine ganze Zahl, auch wenn es näher an 0 liegt als EPSILON.
    #[expect(clippy::cast_precision_loss, clippy::float_cmp, reason = "Vergleich")]
    if i as f64 == z && z.abs() < 1e15 {
        i.to_string()
    } else {
        z.to_string()
    }
}

fn atom(a: &Atom) -> String {
    match a {
        Atom::Zahl(z) => zahl(*z),
        Atom::Wort(w) => w.clone(),
        Atom::Text(t) => format!("\"{t}\""),
    }
}

fn atome(a: &[Atom]) -> String {
    a.iter().map(atom).collect::<Vec<_>>().join(", ")
}

fn objekt(o: &Objekt) -> String {
    let mut aus = format!("{}({})", o.name, atome(&o.argumente));
    if let Some(b) = &o.block {
        aus.push(' ');
        aus.push_str(&block_inline(b));
    }
    aus
}

fn wert_inline(w: &Wert) -> String {
    match w {
        Wert::Einfach(a) => atome(a),
        Wert::Block(b) => block_inline(b),
        Wert::Liste(l) => format!("[{}]", l.iter().map(objekt).collect::<Vec<_>>().join(", ")),
    }
}

fn paar_inline(p: &Paar) -> String {
    format!("{}: {}", p.schluessel, wert_inline(&p.wert))
}

fn block_inline(b: &Block) -> String {
    format!(
        "{{{}}}",
        sortiert(b)
            .iter()
            .map(|p| paar_inline(p))
            .collect::<Vec<_>>()
            .join("; ")
    )
}

/// Ob das Paar der Vorgabewert ist und wegfällt.
fn ist_vorgabe(p: &Paar) -> bool {
    match (p.schluessel.as_str(), &p.wert) {
        ("rotate", Wert::Einfach(a)) => {
            matches!(a.as_slice(), [Atom::Zahl(z)] if z.abs() < f64::EPSILON)
        }
        ("mirror", Wert::Einfach(a)) => matches!(a.as_slice(), [Atom::Wort(w)] if w == "no"),
        _ => false,
    }
}

/// Die Paare ohne Vorgaben in fester Reihenfolge: `rotate`, `mirror`, `pin`, der Rest wie im
/// Text.
fn sortiert(b: &Block) -> Vec<&Paar> {
    let mut paare: Vec<&Paar> = b.paare.iter().filter(|p| !ist_vorgabe(p)).collect();
    let rang = |p: &Paar| match p.schluessel.as_str() {
        "rotate" => 0,
        "mirror" => 1,
        "pin" => 2,
        _ => 3,
    };
    paare.sort_by_key(|p| rang(p));
    paare
}

/// Kommentare im Block, je Paar: eigene Zeilen davor und der Rest der Zeile dahinter.
#[derive(Debug, Clone)]
pub(crate) struct Kommentare {
    pub(crate) davor: Vec<String>,
    pub(crate) dahinter: String,
}

/// Die Kommentare im Text des Anhangs `anhang`, in der Reihenfolge der Paare von `block`
/// (Textreihenfolge), und die auf eigenen Zeilen vor der schließenden Klammer.
pub(crate) fn kommentare(anhang: &str, block: &Block) -> (Vec<Kommentare>, Vec<String>) {
    let mut aus = Vec::new();
    let mut ab = 0_usize;
    for p in &block.paare {
        // Zeilen zwischen dem Ende des Vorgängers (Zeilenende) und diesem Paar.
        let region = anhang.get(ab..p.spanne.von).unwrap_or_default();
        let davor = region
            .lines()
            .map(str::trim)
            .filter(|z| z.starts_with('#'))
            .map(str::to_owned)
            .collect();
        let zeilenende = anhang
            .get(p.spanne.bis..)
            .and_then(|r| r.find('\n'))
            .map_or(anhang.len(), |i| p.spanne.bis + i);
        let hinter = anhang
            .get(p.spanne.bis..zeilenende)
            .unwrap_or_default()
            .trim();
        let dahinter = if hinter.starts_with('#') {
            hinter.to_owned()
        } else {
            String::new()
        };
        aus.push(Kommentare { davor, dahinter });
        ab = zeilenende;
    }
    let schwanz = anhang
        .get(ab..)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|z| z.starts_with('#'))
        .map(str::to_owned)
        .collect();
    (aus, schwanz)
}

/// Anzahl der Zeilen mit Kommentar in `text`.
pub(crate) fn kommentarzeilen(text: &str) -> usize {
    text.lines()
        .filter(|z| ohne_kommentar(z).len() != z.len())
        .count()
}

fn wie_es_war(anhang: &str, kommentar: &str) -> Geschrieben {
    let mut zeilen = anhang.split('\n');
    let erste = zeilen.next().unwrap_or_default().trim_end().to_owned();
    Geschrieben {
        erste,
        folge: zeilen.map(|z| (None, z.trim_end().to_owned())).collect(),
        kommentar: kommentar.to_owned(),
    }
}

/// Schreibt den Anhang `anhang` kanonisch; nicht umschreibbare bleiben, wie sie sind.
fn schreibe(anhang: &str, kommentar: &str) -> Geschrieben {
    let Some(gelesen) = lies_anhang_genau(anhang) else {
        return wie_es_war(anhang, kommentar);
    };
    let (kommentare, schwanz) = kommentare(anhang, &gelesen.block);
    // Jeder Kommentar muss einen Platz haben, sonst bleibt der Anhang.
    let gezaehlt: usize = kommentare
        .iter()
        .map(|k| k.davor.len() + usize::from(!k.dahinter.is_empty()))
        .sum::<usize>()
        + schwanz.len();
    if gezaehlt != kommentarzeilen(anhang) {
        return wie_es_war(anhang, kommentar);
    }
    let mit_kommentar = gezaehlt > 0;
    schreibe_gelesen(&gelesen, &kommentare, &schwanz, kommentar, mit_kommentar)
}

pub(crate) fn schreibe_gelesen(
    gelesen: &Anhang,
    kommentare: &[Kommentare],
    schwanz: &[String],
    kommentar: &str,
    mit_kommentar: bool,
) -> Geschrieben {
    let platz = gelesen
        .platz
        .map(|p| format!("@ {}, {}", p.x, p.y))
        .unwrap_or_default();
    let paare = sortiert(&gelesen.block);
    let mut erste = platz;
    let mut folge = Vec::new();
    if !paare.is_empty() {
        let inline = block_inline(&gelesen.block);
        if !mit_kommentar && inline.chars().count() <= INLINE_BIS {
            if !erste.is_empty() {
                erste.push(' ');
            }
            erste.push_str(&inline);
        } else {
            if !erste.is_empty() {
                erste.push(' ');
            }
            erste.push('{');
            for p in &paare {
                let k = gelesen
                    .block
                    .paare
                    .iter()
                    .position(|q| std::ptr::eq(q, *p))
                    .and_then(|i| kommentare.get(i));
                if let Some(k) = k {
                    for d in &k.davor {
                        folge.push((Some(1), d.clone()));
                    }
                }
                let mut zeilen = paar_abgesetzt(p);
                if let (Some(k), Some(letzte)) = (k, zeilen.last_mut())
                    && !k.dahinter.is_empty()
                {
                    letzte.1.push_str("  ");
                    letzte.1.push_str(&k.dahinter);
                }
                folge.extend(zeilen);
            }
            for s in schwanz {
                folge.push((Some(1), s.clone()));
            }
            folge.push((Some(0), "}".to_owned()));
        }
    }
    Geschrieben {
        erste,
        folge,
        kommentar: kommentar.to_owned(),
    }
}

/// Ein Paar abgesetzt: eine Zeile; eine lange Auflistung ein Objekt je Zeile.
fn paar_abgesetzt(p: &Paar) -> Vec<(Option<usize>, String)> {
    if let Wert::Liste(objekte) = &p.wert
        && paar_inline(p).chars().count() > INLINE_BIS
        && !objekte.is_empty()
    {
        let mut zeilen = vec![(Some(1), format!("{}: [", p.schluessel))];
        zeilen.extend(objekte.iter().map(|o| (Some(2), objekt(o))));
        zeilen.push((Some(1), "]".to_owned()));
        return zeilen;
    }
    vec![(Some(1), paar_inline(p))]
}

/// Breite der ersten Zeile eines Texts ohne Kommentar und Leerraum am Ende, in Zeichen.
pub(super) fn breite_der_ersten(text: &str) -> usize {
    let erste = text.split('\n').next().unwrap_or_default();
    let erste = erste.trim_end_matches('\r');
    ohne_kommentar(erste).trim_end().chars().count()
}

/// Hängt den Anhang an die erste Zeile von `text` (ein Stück, dessen erste Zeile höchstens
/// einen Kommentar hat) in der Spalte `spalte` (Zeichen, mindestens Breite + 2).
pub(super) fn haenge_an(
    text: &str,
    anhang: &Geschrieben,
    spalte: usize,
    tiefe: usize,
    zeilenende: &str,
) -> String {
    let (erste, rest) = text.split_once('\n').unwrap_or((text, ""));
    let erste_roh = erste.trim_end_matches('\r');
    let inhalt = ohne_kommentar(erste_roh).trim_end();
    let mut kommentar = erste_roh
        .get(ohne_kommentar(erste_roh).len()..)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let mut aus = String::from(inhalt);
    if anhang.erste.is_empty() {
        // Ein leerer Anhang verschwindet; der Kommentar bleibt.
        let ganz = [kommentar.as_str(), anhang.kommentar.as_str()]
            .into_iter()
            .filter(|k| !k.is_empty())
            .collect::<Vec<_>>()
            .join("  ");
        if !ganz.is_empty() {
            aus.push_str("  ");
            aus.push_str(&ganz);
        }
        aus.push_str(zeilenende);
        aus.push_str(rest);
        return aus;
    }
    for _ in inhalt.chars().count()..spalte.max(inhalt.chars().count() + 2) {
        aus.push(' ');
    }
    aus.push_str(&anhang.erste);
    if !anhang.kommentar.is_empty() {
        if !kommentar.is_empty() {
            kommentar.push_str("  ");
        }
        kommentar.push_str(&anhang.kommentar);
    }
    let mut zeilen = folgezeilen(anhang, tiefe);
    if !kommentar.is_empty() {
        let ziel = zeilen.last_mut().unwrap_or(&mut aus);
        ziel.push_str("  ");
        ziel.push_str(&kommentar);
    }
    aus.push_str(zeilenende);
    for z in zeilen {
        aus.push_str(&z);
        aus.push_str(zeilenende);
    }
    // Der Rest des Stücks hatte sein Zeilenende schon.
    aus.push_str(rest);
    aus
}

/// Die Folgezeilen eines Anhangs, eingerückt für ein Stück der Tiefe `tiefe`.
pub(crate) fn folgezeilen(anhang: &Geschrieben, tiefe: usize) -> Vec<String> {
    anhang
        .folge
        .iter()
        .map(|(ebene, zeile)| match ebene {
            Some(e) => {
                let mut z = String::new();
                for _ in 0..tiefe + e {
                    z.push_str(super::EINRUECKUNG);
                }
                z.push_str(zeile);
                z
            }
            None => zeile.clone(),
        })
        .collect()
}

/// Der eigene Block eines Behälters oder der Datei, kanonisch geschrieben, auf `tiefe`
/// eingerückt und mit Zeilenenden. `None`, wenn `text` kein solcher Block ist oder sich
/// nicht umschreiben lässt; leer, wenn der Block leer ist.
pub(super) fn behaelter(text: &str, tiefe: usize, zeilenende: &str) -> Option<String> {
    let teil = teile(text).into_iter().next()?;
    let anhang = teil.anhang?;
    if !teil.kopf.is_empty() || !anhang.starts_with('{') {
        return None;
    }
    let bis = teil.anhang_von + anhang.len();
    let ende = text.get(bis..)?.find('\n').map_or(text.len(), |i| bis + i);
    let hinter = text.get(bis..ende)?.trim();
    let kommentar = if hinter.starts_with('#') { hinter } else { "" };
    // Nur einen Block, der sich verlustfrei umschreiben lässt, rührt der Formatierer an.
    lies_anhang_genau(anhang)?;
    let g = schreibe(anhang, kommentar);
    if g.erste.is_empty() {
        return Some(String::new());
    }
    if g.folge.first().is_some_and(|(e, _)| e.is_none()) {
        return None;
    }
    let mut zeilen = vec![format!("{}{}", einzug(tiefe), g.erste)];
    zeilen.extend(folgezeilen(&g, tiefe));
    if !g.kommentar.is_empty()
        && let Some(letzte) = zeilen.last_mut()
    {
        letzte.push_str("  ");
        letzte.push_str(&g.kommentar);
    }
    let mut aus = String::new();
    for z in zeilen {
        aus.push_str(&z);
        aus.push_str(zeilenende);
    }
    Some(aus)
}

fn einzug(tiefe: usize) -> String {
    super::EINRUECKUNG.repeat(tiefe)
}
