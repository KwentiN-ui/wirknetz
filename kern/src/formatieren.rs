//! Der kanonische Text einer `.wn`-Datei.
//!
//! [`Quelltext::formatiert`] gibt den formatierten Text der ganzen Datei, ohne den
//! Quelltext zu ändern. Die Regeln sind fest:
//! - Einrückung vier Leerzeichen je Ebene: in `component … ende` und für die Zeilen unter
//!   `variants`, `cases`, `steps` und `curve`.
//! - Ein Leerzeichen um `=`, die Vergleiche, zweistelliges `+` und `-` und `|`, eines nach
//!   jedem Komma; keines um `*`, `/`, `^`, innen an Klammern und nach einem Vorzeichen.
//! - Aufeinanderfolgende `quantity`- und `port`-Zeilen stehen gemeinsam in Spalten (Name, Einheit, Art mit Bereich
//!   und Wertemenge, Beschreibung), aufeinanderfolgende `block`-Zeilen und die Zeilen einer
//!   Datenreihe ebenso hinter dem Doppelpunkt. Die Zeilen unter einem Kopf stehen in
//!   Spalten.
//! - Höchstens eine Leerzeile hintereinander, keine am Anfang und am Ende; kein Leerraum
//!   am Zeilenende; die Datei endet mit genau einem Zeilenende.
//!
//! - Der Block `{ … }` eines Bausteins (mit `symbol: [ … ]`) steht am Ende des Bausteins vor
//!   `end`; der Inhalt eines Texts bleibt zeichengenau.
//!
//! - Im Abschnitt `question` stehen die Wörter der Zeilen in einer Spalte, dahinter der Rest
//!   mit dem Leerraum der Regeln; die Zeilen unter `cases`, `steps` und `curve`
//!   stehen wie im Modell in Spalten, eine Ebene tiefer. Der
//!   Abschnitt bleibt, wo er steht, und seine Zeilen in ihrer Reihenfolge.
//!
//! Erhalten bleiben die Reihenfolge der Stücke (bis auf einen versetzten Block), jeder Kommentar, die Art der Zeilenenden,
//! die Schreibweise von Namen, Zahlen und
//! Formeln bis auf den Leerraum. Ein Stück mit eigenem Lesefehler bleibt zeichengenau
//! stehen. Das gelesene Modell ist vor und nach dem Formatieren dasselbe.

pub(crate) mod anhang;

use crate::ausdruck::ist_kombinierend;
use crate::frage::{FRAGE, Fragewort, glieder, richtungswort, zielrichtung};
use crate::lesen::{Fehlerart, LeseFehler, erstes_wort, ohne_kommentar};
use crate::quelltext::{Elementart, Platz, Quelltext, Stueckart};
use crate::textstelle::{Datei, Textort, Textspanne};
use crate::zeilenname;

/// Einrückung einer Ebene.
pub const EINRUECKUNG: &str = "    ";

/// Abstand zwischen zwei Spalten.
const SPALTENABSTAND: usize = 2;

/// Eine Ersetzung im alten Text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ersetzung {
    /// Das ersetzte Stück des alten Texts.
    pub spanne: Textspanne,
    /// Der Text an seiner Stelle.
    pub text: String,
}

/// Ein formatierter Text und der Weg dorthin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatiert {
    /// Der neue Text.
    pub text: String,
    /// Die Ersetzungen, die aus dem alten Text den neuen machen: aufsteigend, ohne
    /// Überlappung, alle Stellen im alten Text. In einer Zeile ist es das kleinste Stück,
    /// das sich ändert; ein Stück, dessen Zeilenzahl sich ändert, ist eine Ersetzung.
    pub ersetzungen: Vec<Ersetzung>,
}

impl Quelltext {
    /// Der formatierte Text der Datei, siehe [`crate::formatieren`]. Liest dafür das
    /// Modell, um Stücke mit Lesefehler zu erkennen; wer die Fehler schon hat, nimmt
    /// [`Quelltext::formatiert_bei`].
    #[must_use]
    pub fn formatiert(&self) -> Formatiert {
        self.formatiert_bei(&self.modell().fehler)
    }

    /// Wie [`Quelltext::formatiert`] mit den schon gelesenen Fehlern dieses Quelltexts
    /// ([`crate::Gelesen::fehler`]). Linear in der Länge des Texts.
    #[must_use]
    pub fn formatiert_bei(&self, fehler: &[LeseFehler]) -> Formatiert {
        let neu = self.neue_stuecke(fehler);
        let mut text = String::with_capacity(neu.iter().map(String::len).sum());
        for stueck in &neu {
            text.push_str(stueck);
        }
        let mut ersetzungen = Vec::new();
        let mut zeile = 1;
        for (alt, neu) in self.stuecke().iter().zip(&neu) {
            ersetze(alt.text(), neu, zeile, &mut ersetzungen);
            zeile += alt.text().matches('\n').count();
        }
        Formatiert { text, ersetzungen }
    }

    /// Der formatierte Text des Stücks an `platz`, so wie er in der formatierten Datei
    /// steht (Spalten richten sich nach den Nachbarn; eine überzählige Leerzeile wird
    /// leer). Die Ersetzungen zählen im Text der ganzen Datei. `None` ohne Stück an dem
    /// Platz.
    #[must_use]
    pub fn formatiert_stueck(&self, platz: Platz) -> Option<Formatiert> {
        self.formatiert_stueck_bei(platz, &self.modell().fehler)
    }

    /// Wie [`Quelltext::formatiert_stueck`] mit den schon gelesenen Fehlern.
    #[must_use]
    pub fn formatiert_stueck_bei(&self, platz: Platz, fehler: &[LeseFehler]) -> Option<Formatiert> {
        let alt = self.stueck(platz)?;
        let text = self.neue_stuecke(fehler).into_iter().nth(platz.nummer())?;
        let zeile = 1 + self
            .stuecke()
            .iter()
            .take(platz.nummer())
            .map(|s| s.text().matches('\n').count())
            .sum::<usize>();
        let mut ersetzungen = Vec::new();
        ersetze(alt.text(), &text, zeile, &mut ersetzungen);
        Some(Formatiert { text, ersetzungen })
    }

    /// Je Stück sein neuer Text.
    #[expect(
        clippy::too_many_lines,
        reason = "eine Folge von Durchgängen über dieselben Stücke"
    )]
    fn neue_stuecke(&self, fehler: &[LeseFehler]) -> Vec<String> {
        let zeilenende = match self.zeilenende() {
            "" => "\n",
            ende => ende,
        };
        let stuecke = self.stuecke();
        let kaputt = self.mit_fehler(fehler);
        // Form und Tiefe je Stück.
        let mut formen = Vec::with_capacity(stuecke.len());
        // Platz und Metadaten je Stück, getrennt von der Kopfzeile.
        let mut anhaenge: Vec<Option<anhang::Geschrieben>> = Vec::with_capacity(stuecke.len());
        let mut im_baustein = false;
        for (stueck, kaputt) in stuecke.iter().zip(&kaputt) {
            let (form, tiefe) = match stueck.art() {
                Stueckart::Leerzeile => (Form::Leer, 0),
                Stueckart::Kommentar => (
                    Form::Zeilen(vec![Zeile::kommentar(0, stueck.text().trim())]),
                    usize::from(im_baustein),
                ),
                Stueckart::Element(schluessel) => {
                    let tiefe = match schluessel.art {
                        Elementart::Baustein => {
                            im_baustein = true;
                            0
                        }
                        Elementart::Ende => {
                            im_baustein = false;
                            0
                        }
                        _ => usize::from(schluessel.baustein.is_some()),
                    };
                    let getrennt = if *kaputt || schluessel.art == Elementart::Metadaten {
                        None
                    } else {
                        anhang::trenne(stueck.text())
                    };
                    let form = if *kaputt {
                        Form::Wie
                    } else if let Some(g) = &getrennt {
                        forme(&g.ohne)
                    } else {
                        forme(stueck.text())
                    };
                    // Was der Formatierer nicht liest, bleibt samt Anhang.
                    let anhang = getrennt
                        .filter(|_| !matches!(form, Form::Wie))
                        .map(|g| g.anhang);
                    anhaenge.push(anhang);
                    (form, tiefe)
                }
            };
            if anhaenge.len() < formen.len() + 1 {
                anhaenge.push(None);
            }
            formen.push((form, tiefe));
        }
        // Text je Stück; Gruppen gleicher Art stehen in Spalten.
        let mut neu: Vec<String> = Vec::with_capacity(stuecke.len());
        let mut i = 0;
        while let Some((form, tiefe)) = formen.get(i) {
            let gruppe = formen
                .get(i..)
                .unwrap_or_default()
                .iter()
                .take_while(|(f, t)| t == tiefe && f.gruppe() == form.gruppe())
                .count()
                .max(1);
            let gruppe = if form.gruppe() == Gruppe::Keine {
                1
            } else {
                gruppe
            };
            let glieder = formen.get(i..i + gruppe).unwrap_or_default();
            let breiten = spaltenbreiten(glieder.iter().map(|(f, _)| f));
            let start = neu.len();
            for (((form, tiefe), stueck), anhang) in glieder
                .iter()
                .zip(stuecke.get(i..).unwrap_or_default())
                .zip(anhaenge.get(i..).unwrap_or_default())
            {
                // Mit Anhang liest der Formatierer das Stück ohne ihn.
                let alt = if anhang.is_some() {
                    anhang::trenne(stueck.text())
                        .map_or_else(|| stueck.text().to_owned(), |g| g.ohne)
                } else {
                    stueck.text().to_owned()
                };
                neu.push(form.text(*tiefe, &breiten, &alt, zeilenende));
            }
            // Platz und Metadaten in einer gemeinsamen Spalte der Gruppe.
            let angehaengt = anhaenge.get(i..i + gruppe).unwrap_or_default();
            let breiten_erste: Vec<usize> = neu
                .get(start..)
                .unwrap_or_default()
                .iter()
                .map(|t| anhang::breite_der_ersten(t))
                .collect();
            let laengste = angehaengt
                .iter()
                .flatten()
                .map(|a| zeichen(&a.erste))
                .max()
                .unwrap_or(0);
            let spalte = breiten_erste
                .iter()
                .filter(|b| **b + SPALTENABSTAND + laengste <= anhang::SPALTE_BIS)
                .map(|b| *b + SPALTENABSTAND)
                .max()
                .unwrap_or(0);
            for (k, (anhang, breite)) in angehaengt.iter().zip(&breiten_erste).enumerate() {
                let (Some(anhang), Some((_, tiefe)), Some(text)) =
                    (anhang, glieder.get(k), neu.get_mut(start + k))
                else {
                    continue;
                };
                let eigene = if spalte > 0 && spalte + zeichen(&anhang.erste) <= anhang::SPALTE_BIS
                {
                    spalte
                } else {
                    *breite + SPALTENABSTAND
                };
                *text = anhang::haenge_an(text, anhang, eigene, *tiefe, zeilenende);
            }
            i += gruppe;
        }
        // Der eigene Block eines Behälters steht am Ende vor dessen `end`, der der Datei am
        // Ende der Datei, je mit einer Leerzeile davor.
        // Hat die Datei Lesefehler, ist der Aufbau nicht sicher: Der Block der Datei bleibt.
        let datei_endet_geschlossen = !kaputt.iter().any(|k| *k)
            && stuecke
                .iter()
                .zip(&kaputt)
                .rev()
                .find_map(|(s, kaputt)| match s.art() {
                    Stueckart::Element(e) => Some((e, s.text(), *kaputt)),
                    Stueckart::Kommentar | Stueckart::Leerzeile => None,
                })
                .is_none_or(|(e, text, kaputt)| {
                    !kaputt
                        && match e.art {
                            Elementart::Ende => true,
                            Elementart::Baustein => false,
                            Elementart::Frage | Elementart::Werkzeug => {
                                text.lines().last().is_some_and(|z| z.trim() == "end")
                            }
                            _ => e.baustein.is_none(),
                        }
                });
        let mut verschoben: Vec<(usize, Option<usize>, String)> = Vec::new();
        for (k, stueck) in stuecke.iter().enumerate() {
            let Stueckart::Element(schluessel) = stueck.art() else {
                continue;
            };
            if schluessel.art != Elementart::Metadaten || kaputt.get(k).copied().unwrap_or(true) {
                continue;
            }
            let ziel = if schluessel.baustein.is_some() {
                // Das erste `end` danach gehört nur dann zu diesem Baustein, wenn kein
                // neuer Baustein davor beginnt; sonst fehlt das `end` und der Block bleibt
                // wörtlich stehen (er würde sonst in den nächsten Baustein wandern).
                let ende = (k + 1..stuecke.len()).find_map(|j| {
                    match stuecke.get(j).map(crate::quelltext::Stueck::art) {
                        Some(Stueckart::Element(e)) if e.art == Elementart::Ende => Some(Some(j)),
                        Some(Stueckart::Element(e)) if e.art == Elementart::Baustein => Some(None),
                        _ => None,
                    }
                });
                let Some(Some(ende)) = ende else {
                    continue;
                };
                Some(ende)
            } else {
                // Der Block der Datei steht am Ende, wenn dort nichts offen ist: Nach einem
                // Abschnitt ohne `end` oder mit Lesefehler gehörte er sonst zu diesem Abschnitt.
                if !datei_endet_geschlossen {
                    continue;
                }
                None
            };
            let tiefe = usize::from(schluessel.baustein.is_some());
            let Some(text) = anhang::behaelter(stueck.text(), tiefe, zeilenende) else {
                continue;
            };
            if let (Some(t), Some(f)) = (neu.get_mut(k), formen.get_mut(k)) {
                t.clear();
                f.0 = Form::Leer;
            }
            verschoben.push((k, ziel, text));
        }
        // Leerzeilen: keine am Anfang, höchstens eine hintereinander, keine am Ende.
        let mut davor_leer = true;
        for ((form, _), text) in formen.iter().zip(&mut neu) {
            let leer = matches!(form, Form::Leer);
            if leer && davor_leer {
                text.clear();
            }
            davor_leer = leer;
        }
        for ((form, _), text) in formen.iter().zip(&mut neu).rev() {
            if !matches!(form, Form::Leer) {
                break;
            }
            text.clear();
        }
        let bereiche: Vec<(usize, Option<usize>)> =
            verschoben.iter().map(|(k, z, _)| (*k, *z)).collect();
        // Mehrere Blöcke desselben Bausteins stehen vor dessen `end` in der Reihenfolge, in
        // der sie standen (sonst vertauschte jedes Formatieren sie).
        let mut vor_end: Vec<(Option<usize>, String)> = Vec::new();
        for (_, ziel, text) in verschoben {
            match vor_end
                .iter_mut()
                .find(|(z, _)| ziel.is_some() && *z == ziel)
            {
                Some((_, gesammelt)) => gesammelt.push_str(&text),
                None => vor_end.push((ziel, text)),
            }
        }
        for (ziel, text) in vor_end {
            if text.is_empty() {
                continue;
            }
            let leer_davor = |neu: &[String], bis: usize| {
                neu.get(..bis)
                    .and_then(|v| v.iter().rev().find(|t| !t.is_empty()))
                    .is_none_or(|t| {
                        t.trim_end_matches(['\r', '\n']).is_empty()
                            || t.ends_with("\n\n")
                            || t.ends_with("\r\n\r\n")
                    })
            };
            if let Some(j) = ziel {
                let blank = if leer_davor(&neu, j) { "" } else { zeilenende };
                if let Some(t) = neu.get_mut(j) {
                    t.insert_str(0, &format!("{blank}{text}"));
                }
            } else {
                {
                    let bis = neu.len();
                    let blank = if leer_davor(&neu, bis) {
                        ""
                    } else {
                        zeilenende
                    };
                    if let Some(letztes) = neu.iter_mut().rev().find(|t| !t.is_empty()) {
                        schliesse(letztes, zeilenende);
                        letztes.push_str(blank);
                        letztes.push_str(&text);
                    } else if let Some(erstes) = neu.first_mut() {
                        erstes.push_str(&text);
                    }
                }
            }
        }
        if let Some(letztes) = neu.iter_mut().rev().find(|t| !t.is_empty()) {
            schliesse(letztes, zeilenende);
        }
        // Ein Block, der schon an seinem Platz stand, soll keine Ersetzung machen, die den
        // Text nicht ändert: Ergibt der Bereich vom Block bis zu seinem Ziel zusammen den
        // alten Text, bleiben alle seine Stücke, wie sie waren.
        // Bereiche, die sich berühren (mehrere Blöcke), zählen zusammen.
        let mut spannen: Vec<(usize, usize)> = bereiche
            .into_iter()
            .map(|(k, ziel)| match ziel {
                Some(j) => (k, j),
                // Ein Block am Ende der Datei hängt am letzten nichtleeren Stück davor.
                None => (
                    (0..=k)
                        .rev()
                        .find(|i| neu.get(*i).is_some_and(|t| !t.is_empty()))
                        .unwrap_or(k),
                    stuecke.len().saturating_sub(1),
                ),
            })
            .collect();
        spannen.sort_unstable();
        let mut zusammen: Vec<(usize, usize)> = Vec::new();
        for (von, bis) in spannen {
            match zusammen.last_mut() {
                Some(letzte) if von <= letzte.1 + 1 => letzte.1 = letzte.1.max(bis),
                _ => zusammen.push((von, bis)),
            }
        }
        for (von, bis) in zusammen {
            let (Some(alt), Some(jetzt)) = (stuecke.get(von..=bis), neu.get_mut(von..=bis)) else {
                continue;
            };
            let alt_text: String = alt.iter().map(crate::quelltext::Stueck::text).collect();
            if alt_text == jetzt.iter().map(String::as_str).collect::<String>() {
                for (n, a) in jetzt.iter_mut().zip(alt) {
                    n.clear();
                    n.push_str(a.text());
                }
            }
        }
        neu
    }

    /// Je Stück, ob in ihm ein eigener Lesefehler der Datei liegt.
    fn mit_fehler(&self, fehler: &[LeseFehler]) -> Vec<bool> {
        let stuecke = self.stuecke();
        let mut erste = Vec::with_capacity(stuecke.len());
        let mut zeile = 1;
        for stueck in stuecke {
            erste.push(zeile);
            zeile += stueck.text().matches('\n').count();
        }
        let mut kaputt = vec![false; stuecke.len()];
        for f in fehler {
            if f.stelle.datei != Datei::HAUPT || f.art != Fehlerart::Eigen {
                continue;
            }
            let platz = erste.partition_point(|&e| e <= f.stelle.zeile);
            if let Some(k) = platz.checked_sub(1).and_then(|p| kaputt.get_mut(p)) {
                *k = true;
            }
        }
        kaputt
    }
}

/// Schließt die letzte Zeile der Datei mit dem Zeilenende ab, falls sie keines hat. Ein
/// einzelnes `\r` am Ende zählt dabei als Zeilenende: Sonst entstünde aus ihm und dem
/// angehängten `\n` ein `\r\n`, das beim nächsten Formatieren die Art der Zeilenenden der
/// ganzen Datei änderte.
fn schliesse(text: &mut String, zeilenende: &str) {
    if text.ends_with('\n') {
        return;
    }
    if zeilenende == "\n" && text.ends_with('\r') {
        text.pop();
    }
    text.push_str(zeilenende);
}

/// Vermerkt die Ersetzungen, die aus `alt` (ab Zeile `row`) `neu` machen.
fn ersetze(alt: &str, neu: &str, zeile: usize, ersetzungen: &mut Vec<Ersetzung>) {
    if alt == neu {
        return;
    }
    let alte: Vec<&str> = alt.split_inclusive('\n').collect();
    let neue: Vec<&str> = neu.split_inclusive('\n').collect();
    if alte.len() == neue.len() {
        for (k, (a, n)) in alte.iter().zip(&neue).enumerate() {
            if a != n {
                ersetzungen.push(in_zeile(a, n, zeile + k));
            }
        }
        return;
    }
    let zeilen = alt.matches('\n').count();
    let bis = if alt.ends_with('\n') {
        Textort {
            zeile: zeile + zeilen,
            spalte: 1,
        }
    } else {
        Textort {
            zeile: zeile + zeilen,
            spalte: alte.last().map_or(0, |z| z.chars().count()) + 1,
        }
    };
    ersetzungen.push(Ersetzung {
        spanne: Textspanne {
            von: Textort { zeile, spalte: 1 },
            bis,
        },
        text: neu.to_owned(),
    });
}

/// Die kleinste Ersetzung, die aus der Zeile `alt` (mit Zeilenende) die Zeile `neu` macht.
fn in_zeile(alt: &str, neu: &str, zeile: usize) -> Ersetzung {
    let (a, n) = (alt.as_bytes(), neu.as_bytes());
    let mut vorn = a.iter().zip(n).take_while(|(x, y)| x == y).count();
    while !alt.is_char_boundary(vorn) {
        vorn -= 1;
    }
    let mut hinten = a
        .iter()
        .rev()
        .zip(n.iter().rev())
        .take_while(|(x, y)| x == y)
        .count()
        .min(a.len().min(n.len()) - vorn);
    while !alt.is_char_boundary(a.len() - hinten) {
        hinten -= 1;
    }
    // Das Zeilenende `\n` ist das letzte Zeichen; ein Ort dahinter ist der Anfang der
    // nächsten Zeile.
    let inhalt = a.len() - usize::from(alt.ends_with('\n'));
    let zeichen = |von: usize, bis: usize| alt.get(von..bis).map_or(0, |t| t.chars().count());
    let ort = |byte: usize, spalte: usize| {
        if byte > inhalt {
            Textort {
                zeile: zeile + 1,
                spalte: 1,
            }
        } else {
            Textort { zeile, spalte }
        }
    };
    let bis = a.len() - hinten;
    let spalte = zeichen(0, vorn) + 1;
    Ersetzung {
        spanne: Textspanne {
            von: ort(vorn, spalte),
            bis: ort(bis, spalte + zeichen(vorn, bis)),
        },
        text: neu
            .get(vorn..n.len() - hinten)
            .unwrap_or_default()
            .to_owned(),
    }
}

/// Eine fertige Zeile eines Stücks: Tiefe unter der des Stücks, Text und Kommentar am Ende.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Zeile {
    tiefe: usize,
    /// Die Zeile bis zum Doppelpunkt (oder ganz, ohne Zellen).
    kopf: String,
    /// Die Werte hinter dem Doppelpunkt, in Spalten.
    zellen: Vec<String>,
    kommentar: String,
}

impl Zeile {
    fn kommentar(tiefe: usize, kommentar: &str) -> Self {
        Self {
            tiefe,
            kopf: String::new(),
            zellen: Vec::new(),
            kommentar: kommentar.to_owned(),
        }
    }

    fn ganz(tiefe: usize, text: String, kommentar: &str) -> Self {
        Self {
            tiefe,
            kopf: text,
            zellen: Vec::new(),
            kommentar: kommentar.to_owned(),
        }
    }
}

/// Welche Stücke miteinander in Spalten stehen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gruppe {
    Keine,
    Groessen,
    Bloecke,
    Messungen,
}

/// Die Form eines Stücks vor dem Ausrichten.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Form {
    /// Eine Leerzeile.
    Leer,
    /// Bleibt, wie es ist.
    Wie,
    /// Fertige Zeilen; die mit Zellen stehen untereinander in Spalten.
    Zeilen(Vec<Zeile>),
    /// Eine `quantity`-Zeile: Schlüsselwort, Name, Einheit, Mitte, `= Formel`,
    /// Beschreibung.
    Groesse([String; 6], String),
    /// Eine `block`-Zeile: Kopf mit Doppelpunkt und Inhalt.
    Block(Zeile),
    /// Eine Zeile `row` oder `uncertainty`: Kopf mit Doppelpunkt und Zellen.
    Messung(Zeile),
}

/// Breiten der Spalten einer Gruppe, in Zeichen.
#[derive(Debug, Default)]
struct Breiten {
    /// Schlüsselwort, Name, Einheit, Mitte und `= Formel` einer `quantity`-Zeile.
    groesse: [usize; 5],
    kopf: usize,
    zellen: Vec<usize>,
}

fn zeichen(text: &str) -> usize {
    text.chars().count()
}

impl Breiten {
    fn nimm(&mut self, zeile: &Zeile) {
        if zeile.zellen.is_empty() {
            return;
        }
        self.kopf = self.kopf.max(zeichen(&zeile.kopf));
        if self.zellen.len() < zeile.zellen.len() {
            self.zellen.resize(zeile.zellen.len(), 0);
        }
        for (breite, zelle) in self.zellen.iter_mut().zip(&zeile.zellen) {
            *breite = (*breite).max(zeichen(zelle));
        }
    }
}

fn spaltenbreiten<'a>(formen: impl Iterator<Item = &'a Form>) -> Breiten {
    let mut breiten = Breiten::default();
    for form in formen {
        match form {
            Form::Groesse(spalten, _) => {
                for (breite, spalte) in breiten.groesse.iter_mut().zip(spalten) {
                    *breite = (*breite).max(zeichen(spalte));
                }
            }
            Form::Block(zeile) | Form::Messung(zeile) => breiten.nimm(zeile),
            Form::Zeilen(zeilen) => zeilen.iter().for_each(|z| breiten.nimm(z)),
            Form::Leer | Form::Wie => {}
        }
    }
    breiten
}

/// Hängt `text` an und füllt mit Leerzeichen auf `breite` Zeichen plus `abstand`.
fn spalte(aus: &mut String, text: &str, breite: usize, abstand: usize) {
    aus.push_str(text);
    for _ in zeichen(text)..breite + abstand {
        aus.push(' ');
    }
}

/// Rückt eine neue Zeile ein.
fn beginne(aus: &mut String, tiefe: usize) {
    for _ in 0..tiefe {
        aus.push_str(EINRUECKUNG);
    }
}

/// Schließt die Zeile ab, die bei `anfang` beginnt und `tiefe` Ebenen eingerückt ist:
/// kein Leerraum am Ende, der Kommentar mit zwei Leerzeichen Abstand hinter dem Inhalt
/// (allein an der Einrückung), dann das Zeilenende.
fn beende(aus: &mut String, anfang: usize, tiefe: usize, kommentar: &str, zeilenende: &str) {
    let inhalt = aus.trim_end_matches(' ').len();
    let einzug = anfang + tiefe * EINRUECKUNG.len();
    if kommentar.is_empty() {
        aus.truncate(inhalt.max(anfang));
    } else {
        if inhalt > einzug {
            aus.truncate(inhalt);
            aus.push_str("  ");
        }
        aus.push_str(kommentar);
    }
    aus.push_str(zeilenende);
}

impl Form {
    fn gruppe(&self) -> Gruppe {
        match self {
            Self::Groesse(..) => Gruppe::Groessen,
            Self::Block(_) => Gruppe::Bloecke,
            Self::Messung(_) => Gruppe::Messungen,
            Self::Leer | Self::Wie | Self::Zeilen(_) => Gruppe::Keine,
        }
    }

    /// Der Text des Stücks mit Zeilenenden. `alt` ist sein bisheriger Text.
    fn text(&self, tiefe: usize, breiten: &Breiten, alt: &str, zeilenende: &str) -> String {
        let mut aus = String::with_capacity(alt.len() + 16);
        let schreibe = |aus: &mut String, zeile: &Zeile| {
            let anfang = aus.len();
            beginne(aus, tiefe + zeile.tiefe);
            if zeile.zellen.is_empty() {
                aus.push_str(&zeile.kopf);
            } else {
                spalte(aus, &zeile.kopf, breiten.kopf, 1);
                let letzte = zeile.zellen.len() - 1;
                for (k, zelle) in zeile.zellen.iter().enumerate() {
                    if k == letzte {
                        aus.push_str(zelle);
                    } else {
                        let breite = breiten.zellen.get(k).copied().unwrap_or(0);
                        spalte(aus, &format!("{zelle},"), breite + 1, 1);
                    }
                }
            }
            beende(
                aus,
                anfang,
                tiefe + zeile.tiefe,
                &zeile.kommentar,
                zeilenende,
            );
        };
        match self {
            Self::Leer => aus.push_str(zeilenende),
            Self::Wie => aus.push_str(alt),
            Self::Zeilen(zeilen) => zeilen.iter().for_each(|z| schreibe(&mut aus, z)),
            Self::Block(zeile) | Self::Messung(zeile) => schreibe(&mut aus, zeile),
            Self::Groesse(spalten, kommentar) => {
                let anfang = aus.len();
                beginne(&mut aus, tiefe);
                let [wort, name, einheit, mitte, formel, beschreibung] = spalten;
                let [b_wort, b_name, b_einheit, b_mitte, b_formel] = breiten.groesse;
                spalte(&mut aus, wort, b_wort, 1);
                spalte(&mut aus, name, b_name, SPALTENABSTAND);
                spalte(&mut aus, einheit, b_einheit, SPALTENABSTAND);
                if b_mitte > 0 {
                    spalte(&mut aus, mitte, b_mitte, SPALTENABSTAND);
                }
                if b_formel > 0 {
                    spalte(&mut aus, formel, b_formel, SPALTENABSTAND);
                }
                aus.push_str(beschreibung);
                beende(&mut aus, anfang, tiefe, kommentar, zeilenende);
            }
        }
        aus
    }
}

/// Eine Zeile ohne Zeilenende, geteilt in Inhalt (ohne Leerraum am Rand) und Kommentar.
fn teile(zeile: &str) -> (&str, &str) {
    let roh = zeile.trim_end_matches(['\n', '\r']);
    let inhalt = ohne_kommentar(roh);
    let kommentar = roh.get(inhalt.len()..).unwrap_or_default().trim_end();
    (inhalt.trim(), kommentar)
}

fn woerter(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Wie [`woerter`], aber Text in Anführungszeichen bleibt zeichengenau (`note P "a  b" ne`).
fn woerter_mit_text(text: &str) -> String {
    let mut aus = String::new();
    for (i, teil) in text.split('"').enumerate() {
        if i % 2 == 1 {
            aus.push('"');
            aus.push_str(teil);
            aus.push('"');
        } else {
            let w = woerter(teil);
            if teil.starts_with(char::is_whitespace) && !aus.is_empty() {
                aus.push(' ');
            }
            aus.push_str(&w);
            if teil.ends_with(char::is_whitespace) && !w.is_empty() {
                aus.push(' ');
            }
        }
    }
    aus.trim().to_owned()
}

/// Ein Stück, das ein Zeilenname in Anführungszeichen sein kann ([`crate::zeilenname`]):
/// Der Name bleibt zeichengenau und behält die Anführungszeichen genau dann, wenn er sie
/// braucht (`"M12"` wird `M12`, `"IPE  200"` bleibt). Alles andere wie [`woerter`].
fn zeilenname_form(text: &str) -> String {
    if !text.contains('"') {
        return woerter(text);
    }
    match zeilenname::lies(text) {
        Ok(gelesen) => zeilenname::geschrieben(gelesen.name).into_owned(),
        Err(_) => text.trim().to_owned(),
    }
}

/// Die Einträge einer Liste, ohne Leerraum am Rand. Ein Komma in Anführungszeichen trennt
/// nicht.
fn eintraege(text: &str) -> Vec<String> {
    zeilenname::teile(text, ',').map(zeilenname_form).collect()
}

/// Der Rest einer Zeile des Abschnitts `question` hinter ihrem Wort, mit dem Leerraum der
/// Regeln. `None`, wenn er sich nicht zerlegen lässt.
fn fragerest(wort: Fragewort, rest: &str) -> Option<String> {
    let liste = |f: fn(&str) -> String| glieder(rest).into_iter().map(f).collect::<Vec<_>>();
    Some(match wort {
        Fragewort::Bekannt => liste(paar).join(", "),
        Fragewort::Bereich => liste(|glied| match glied.split_once('=') {
            Some((name, spanne)) => {
                let spanne: String = spanne.split_whitespace().collect();
                format!("{} = {spanne}", woerter(name))
            }
            None => woerter(glied),
        })
        .join(", "),
        Fragewort::Streuung | Fragewort::Spanne => liste(|glied| match glied.split_once('=') {
            Some((name, spanne)) => {
                let spanne: String = spanne.split_whitespace().collect();
                format!("{} = {spanne}", woerter(name))
            }
            None => woerter(glied),
        })
        .join(", "),
        Fragewort::Gesucht | Fragewort::Optimiere | Fragewort::Konstant => {
            liste(woerter).join(", ")
        }
        // Namen von Nachweisen und Gruppen mit Leerraum innen bleiben, wie sie stehen: Der
        // Leser sucht sie so.
        Fragewort::Nachweise => liste(|glied| glied.trim().to_owned()).join(", "),
        Fragewort::Start => woerter(rest),
        Fragewort::Block => {
            let (name, nach) = rest.split_once(':')?;
            format!("{}: {}", woerter(name), formel(nach))
                .trim_end()
                .to_owned()
        }
        Fragewort::Faelle | Fragewort::Stufen | Fragewort::Kennlinie => {
            let (name, nach) = rest.split_once(':')?;
            format!("{}: {}", woerter(name), woerter(nach))
                .trim_end()
                .to_owned()
        }
        Fragewort::Ziel => {
            let (groesse, richtung) = erstes_wort(rest);
            match zielrichtung(richtung) {
                Some(r) => format!("{groesse} {}", richtungswort(r)),
                None => woerter(rest),
            }
        }
        Fragewort::Auslegungsfall => {
            let (name, nach) = rest.split_once(':')?;
            let werte: Vec<String> = glieder(nach).into_iter().map(paar).collect();
            format!("{}: {}", woerter(name), werte.join(", "))
                .trim_end()
                .to_owned()
        }
    })
}

/// Die Form eines Abschnitts `question`: Kopfzeile, die Zeilen mit ihrem Wort in einer
/// Spalte, die Zeilen unter `cases`, `steps` und `curve` eine Ebene tiefer in
/// Spalten, `end`.
fn forme_frage<'a>(
    wort: &str,
    rest: &str,
    kommentar: &str,
    zeilen: impl Iterator<Item = &'a str>,
) -> Form {
    // Name und Beschreibung; die Beschreibung bleibt zeichengenau.
    let (name, beschreibung) =
        rest.split_at(crate::mehrsprachig::anfang(rest).unwrap_or(rest.len()));
    let kopf = format!("{wort} {} {}", woerter(name), beschreibung.trim());
    let mut fertig = vec![Zeile::ganz(0, kopf.trim_end().to_owned(), kommentar)];
    // Je Zeile mit Wort: ihr Platz in `fertig`, das Wort und der Rest.
    let mut inhalte: Vec<(usize, &str, String)> = Vec::new();
    // Die Zeilen unter dem letzten Tabellenkopf: Platz in `fertig`, Kopf und Zellen.
    let mut tabelle: Option<(Fragewort, Vec<(usize, Zeile)>)> = None;
    let mut tabellen: Vec<Vec<(usize, Zeile)>> = Vec::new();
    let mut davor_leer = false;
    for zeile in zeilen {
        let (inhalt, kommentar) = teile(zeile);
        if inhalt.is_empty() {
            if kommentar.is_empty() && davor_leer {
                continue;
            }
            davor_leer = kommentar.is_empty();
            let tiefe = if tabelle.is_some() { 2 } else { 1 };
            fertig.push(Zeile::kommentar(tiefe, kommentar));
            continue;
        }
        davor_leer = false;
        let (wort, rest) = erstes_wort(inhalt);
        if let Some((art, reihen)) = &mut tabelle
            && art.nimmt(wort)
        {
            let Some(Form::Zeilen(mut unter)) =
                forme_tabelle(art.wort(), String::new(), "", "", std::iter::once(zeile))
            else {
                return Form::Wie;
            };
            let Some(unter) = unter.pop() else {
                return Form::Wie;
            };
            reihen.push((fertig.len(), unter));
            fertig.push(Zeile::ganz(2, String::new(), kommentar));
            continue;
        }
        tabellen.extend(tabelle.take().map(|(_, reihen)| reihen));
        if wort == "end" {
            fertig.push(Zeile::ganz(0, woerter(inhalt), kommentar));
            continue;
        }
        let Some(art) = Fragewort::von(wort) else {
            return Form::Wie;
        };
        let Some(rest) = fragerest(art, rest) else {
            return Form::Wie;
        };
        if matches!(
            art,
            Fragewort::Faelle | Fragewort::Stufen | Fragewort::Kennlinie
        ) {
            tabelle = Some((art, Vec::new()));
        }
        inhalte.push((fertig.len(), wort, rest));
        fertig.push(Zeile::ganz(1, String::new(), kommentar));
    }
    tabellen.extend(tabelle.take().map(|(_, reihen)| reihen));
    let breite = inhalte
        .iter()
        .map(|(_, wort, _)| zeichen(wort))
        .max()
        .unwrap_or(0);
    for (nummer, wort, rest) in inhalte {
        let mut text = String::with_capacity(breite + rest.len() + 1);
        spalte(&mut text, wort, breite, 1);
        text.push_str(&rest);
        if let Some(zeile) = fertig.get_mut(nummer) {
            text.trim_end().clone_into(&mut zeile.kopf);
        }
    }
    // Jede Tabelle für sich in Spalten.
    for reihen in tabellen {
        let mut breiten = Breiten::default();
        for (_, z) in &reihen {
            breiten.nimm(z);
        }
        for (nummer, reihe) in reihen {
            let mut text = String::new();
            spalte(&mut text, &reihe.kopf, breiten.kopf, 1);
            let letzte = reihe.zellen.len().saturating_sub(1);
            for (k, zelle) in reihe.zellen.iter().enumerate() {
                if k == letzte {
                    text.push_str(zelle);
                } else {
                    let breite = breiten.zellen.get(k).copied().unwrap_or(0);
                    spalte(&mut text, &format!("{zelle},"), breite + 1, 1);
                }
            }
            if let Some(zeile) = fertig.get_mut(nummer) {
                text.trim_end().clone_into(&mut zeile.kopf);
            }
        }
    }
    Form::Zeilen(fertig)
}

/// Bestimmt die Form eines Elements aus seinem Text.
fn forme(text: &str) -> Form {
    let mut zeilen = text.split_inclusive('\n');
    let Some(erste) = zeilen.next() else {
        return Form::Wie;
    };
    let (inhalt, kommentar) = teile(erste);
    let (wort, rest) = erstes_wort(inhalt);
    let art = wort;
    // `Name: rest`, der Kopf mit Doppelpunkt.
    let benannt = || {
        let (name, nach) = rest.split_once(':')?;
        let name = name.trim();
        (!name.is_empty()).then(|| (format!("{wort} {name}:"), nach.trim()))
    };
    let einzeln = |kopf: String, zellen: Vec<String>| Zeile {
        tiefe: 0,
        kopf,
        zellen,
        kommentar: kommentar.to_owned(),
    };
    let ganz = |text: String| Form::Zeilen(vec![Zeile::ganz(0, text, kommentar)]);
    let mit = |kopf: String, nach: String| {
        if nach.is_empty() {
            ganz(kopf)
        } else {
            ganz(format!("{kopf} {nach}"))
        }
    };
    match art {
        "quantity" | "port" | "domain" | crate::anschlussart::FLOW => {
            groesse(wort, rest).map_or(Form::Wie, |s| Form::Groesse(s, kommentar.into()))
        }
        "block" => benannt().map_or(Form::Wie, |(kopf, nach)| {
            if nach.is_empty() {
                forme_gruppe(kopf, kommentar, zeilen)
            } else {
                Form::Block(einzeln(kopf, vec![formel(nach)]))
            }
        }),
        "row" | "uncertainty" => benannt().map_or(Form::Wie, |(kopf, nach)| {
            Form::Messung(einzeln(kopf, eintraege(nach)))
        }),
        "data" => benannt().map_or(Form::Wie, |(kopf, nach)| {
            mit(kopf, eintraege(nach).join(", "))
        }),
        "point" => benannt().map_or(Form::Wie, |(kopf, nach)| {
            let werte: Vec<String> = zeilenname::teile(nach, ',').map(paar).collect();
            mit(kopf, werte.join(", "))
        }),
        "part" => benannt()
            .and_then(|(kopf, nach)| Some(mit(kopf, teil(nach)?)))
            .unwrap_or(Form::Wie),
        "component" | crate::anschlussart::CONNECTOR | "end" => mit(wort.to_owned(), woerter(rest)),
        crate::bibliothek::IMPORT => match crate::bibliothek::zerlege_import(rest) {
            Ok(crate::bibliothek::Importzeile {
                pfad,
                namen: Ok(namen),
            }) => {
                let namen = match namen {
                    crate::bibliothek::Namen::Alle => "*".to_owned(),
                    crate::bibliothek::Namen::Liste(l) => l
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                };
                mit(wort.to_owned(), format!("\"{pfad}\": {namen}"))
            }
            _ => Form::Wie,
        },
        FRAGE => forme_frage(wort, rest, kommentar, zeilen),
        w if crate::werkzeug::Werkzeugart::von(w).is_some() => {
            forme_werkzeug(wort, rest, kommentar, zeilen)
        }
        crate::lesen::VARIANTEN => forme_variantenkopf(art, wort, rest, kommentar, zeilen),
        "cases" | "steps" | "curve" => benannt()
            .and_then(|(kopf, nach)| forme_tabelle(art, kopf, nach, kommentar, zeilen))
            .unwrap_or(Form::Wie),
        _ => Form::Wie,
    }
}

/// Eine Variantentabelle: der Kopf (er darf nach einem Komma umbrechen) und ihre Zeilen.
fn forme_variantenkopf<'a>(
    art: &str,
    wort: &str,
    rest: &str,
    kommentar: &str,
    zeilen: impl Iterator<Item = &'a str>,
) -> Form {
    let (name, spalten) = crate::lesen::tabellenkopf(rest);
    if name.is_empty() {
        return Form::Wie;
    }
    let kopf = match spalten {
        Some(_) => format!("{wort} {}:", woerter(name)),
        None => format!("{wort} {}", woerter(name)),
    };
    // Der Kopf darf nach einem Komma umbrechen: die Zeilen dazu gehören zu ihm.
    let mut spalten = spalten.unwrap_or_default().to_owned();
    let mut zeilen = zeilen;
    while spalten.trim_end().ends_with(',') {
        let Some(weiter) = zeilen.next() else {
            break;
        };
        let (inhalt, mehr) = teile(weiter);
        if inhalt.is_empty() || !mehr.is_empty() {
            // Ein Kommentar mitten im Kopf bleibt, wo er steht.
            return Form::Wie;
        }
        spalten.push(' ');
        spalten.push_str(inhalt);
    }
    forme_tabelle(art, kopf, &spalten, kommentar, zeilen).unwrap_or(Form::Wie)
}

/// Name und Inhalt einer Zeile eines Blocks mit mehreren Zeilen, wenn sie einen Namen trägt.
fn benannt(inhalt: &str) -> Option<(&str, &str)> {
    zeilenname::teile_einmal(inhalt, ':')
}

/// Ein Block mit mehreren Zeilen: der Kopf, darunter die Zeilen eine Stufe tiefer, ihre
/// Inhalte in einer gemeinsamen Spalte hinter den Zeilennamen. Trägt keine Zeile einen
/// Namen, beginnt der Inhalt an der Einrückung.
fn forme_gruppe<'a>(kopf: String, kommentar: &str, zeilen: impl Iterator<Item = &'a str>) -> Form {
    let zeilen: Vec<(&str, &str)> = zeilen.map(teile).collect();
    let mit_namen = zeilen
        .iter()
        .any(|(inhalt, _)| !inhalt.is_empty() && benannt(inhalt).is_some());
    let mut fertig = vec![Zeile::ganz(0, kopf, kommentar)];
    let mut davor_leer = false;
    for (inhalt, kommentar) in zeilen {
        if inhalt.is_empty() {
            if kommentar.is_empty() && davor_leer {
                continue;
            }
            davor_leer = kommentar.is_empty();
            fertig.push(Zeile::kommentar(1, kommentar));
            continue;
        }
        davor_leer = false;
        let zeile = match benannt(inhalt) {
            Some((name, text)) => Zeile {
                tiefe: 1,
                kopf: format!("{}:", zeilenname_form(name.trim())),
                zellen: vec![formel(text.trim())],
                kommentar: kommentar.to_owned(),
            },
            None if mit_namen => Zeile {
                tiefe: 1,
                kopf: String::new(),
                zellen: vec![formel(inhalt)],
                kommentar: kommentar.to_owned(),
            },
            None => Zeile::ganz(1, formel(inhalt), kommentar),
        };
        fertig.push(zeile);
    }
    Form::Zeilen(fertig)
}

/// Ein Werkzeugabschnitt ([`crate::werkzeug`]): Kopf mit Name, Einheit und Beschreibung (diese
/// zeichengenau), die Zeilen eingerückt mit einfachem Leerraum zwischen den Wörtern, `end`.
fn forme_werkzeug<'a>(
    wort: &str,
    rest: &str,
    kommentar: &str,
    zeilen: impl Iterator<Item = &'a str>,
) -> Form {
    let (vorn, beschreibung) =
        rest.split_at(crate::mehrsprachig::anfang(rest).unwrap_or(rest.len()));
    let kopf = format!("{wort} {} {}", woerter(vorn), beschreibung.trim());
    let mut fertig = vec![Zeile::ganz(0, kopf.trim_end().to_owned(), kommentar)];
    let mut davor_leer = false;
    for zeile in zeilen {
        let (inhalt, kommentar) = teile(zeile);
        if inhalt.is_empty() {
            if kommentar.is_empty() && davor_leer {
                continue;
            }
            davor_leer = kommentar.is_empty();
            fertig.push(Zeile::kommentar(1, kommentar));
            continue;
        }
        davor_leer = false;
        let tiefe = usize::from(erstes_wort(inhalt).0 != "end");
        fertig.push(Zeile::ganz(tiefe, woerter_mit_text(inhalt), kommentar));
    }
    Form::Zeilen(fertig)
}

/// Wie breit die Zeilen eines Tabellenkopfs höchstens sind, bevor er nach einem Komma
/// umbricht.
const KOPFBREITE: usize = 100;

/// Ein Eintrag im Kopf einer Tabelle (`E [GPa] 0.. "Elastizität"`): Name, Einheit und Mitte
/// mit einfachem Leerraum, die Beschreibung zeichengenau.
pub(crate) fn kopfeintrag(eintrag: &str) -> String {
    let (name, einheit) = crate::lesen::tabellenspalte(eintrag);
    let Some(einheit) = einheit else {
        return woerter(eintrag);
    };
    let Some((_, nach_einheit)) = eintrag.split_once(']') else {
        return woerter(eintrag);
    };
    let (mitte, beschreibung) = nach_einheit
        .split_at(crate::mehrsprachig::anfang(nach_einheit).unwrap_or(nach_einheit.len()));
    // Ein Verlauf behält seine Laufgröße (`q(x)`).
    let wort = eintrag
        .trim()
        .split(|c: char| c.is_whitespace() || c == '[')
        .next();
    let name = wort.filter(|w| w.starts_with(name)).unwrap_or(name);
    let mut text = format!("{name} [{einheit}]");
    let mitte = woerter(mitte);
    if !mitte.is_empty() {
        text.push(' ');
        text.push_str(&mitte);
    }
    let beschreibung = beschreibung.trim();
    if !beschreibung.is_empty() {
        text.push(' ');
        text.push_str(beschreibung);
    }
    text
}

/// Der Kopf `kopf` (`variants Name:`) mit seinen Einträgen als Zeilen: eine, wenn sie
/// höchstens [`KOPFBREITE`] Zeichen hat, sonst so viele Einträge je Zeile, wie hineinpassen,
/// jede außer der letzten mit dem Komma am Ende.
fn bruch_kopf(kopf: &str, eintraege: &[String]) -> Vec<String> {
    let einzug = 2 * EINRUECKUNG.len();
    let mut zeilen = vec![kopf.to_owned()];
    let mut breite = zeichen(kopf);
    for (nummer, eintrag) in eintraege.iter().enumerate() {
        let komma = if nummer + 1 == eintraege.len() {
            ""
        } else {
            ","
        };
        let noetig = 1 + zeichen(eintrag) + komma.len();
        // Der erste Eintrag bleibt in der ersten Zeile, wie lang er auch ist.
        if nummer > 0 && breite + noetig > KOPFBREITE {
            zeilen.push(format!("{eintrag}{komma}"));
            breite = einzug + zeichen(eintrag) + komma.len();
        } else if let Some(letzte) = zeilen.last_mut() {
            letzte.push(' ');
            letzte.push_str(eintrag);
            letzte.push_str(komma);
            breite += noetig;
        }
    }
    zeilen
}

/// Katalog, Fallblock, Stufentabelle und Kennlinie: der Kopf und die Zeilen darunter in
/// Spalten. `None`, wenn eine Zeile keinen Doppelpunkt hat.
fn forme_tabelle<'a>(
    art: &str,
    kopf: String,
    nach: &str,
    kommentar: &str,
    zeilen: impl Iterator<Item = &'a str>,
) -> Option<Form> {
    // Ein Kopf, der mit einem Komma endet, geht in der nächsten Zeile weiter; was der Leser
    // dort zuordnet, soll der Formatierer nicht anfassen.
    if art == crate::lesen::VARIANTEN && nach.trim_end().ends_with(',') {
        return None;
    }
    let (nach, umbruch) = match art {
        crate::lesen::VARIANTEN => {
            let eintraege: Vec<String> = crate::lesen::kopfeintraege(nach)
                .into_iter()
                .map(kopfeintrag)
                .collect();
            let mut zeilen = bruch_kopf(&kopf, &eintraege);
            let erste = zeilen.remove(0);
            (erste, zeilen)
        }
        _ => (woerter(nach), Vec::new()),
    };
    let mut fertig = vec![Zeile::ganz(
        0,
        if nach.is_empty() {
            kopf
        } else if art == crate::lesen::VARIANTEN {
            nach
        } else {
            format!("{kopf} {nach}")
        },
        kommentar,
    )];
    // Die Zeilen eines umbrochenen Kopfs stehen eine Ebene tiefer als die Zeilen der Tabelle.
    fertig.extend(umbruch.into_iter().map(|t| Zeile::ganz(2, t, "")));
    let mut davor_leer = false;
    for zeile in zeilen {
        let (inhalt, kommentar) = teile(zeile);
        if inhalt.is_empty() {
            // Leerzeilen zwischen den Zeilen: höchstens eine.
            if kommentar.is_empty() && davor_leer {
                continue;
            }
            davor_leer = kommentar.is_empty();
            fertig.push(Zeile::kommentar(1, kommentar));
            continue;
        }
        davor_leer = false;
        if art == crate::lesen::VARIANTEN {
            // Eine Zeile einer Tabelle: ohne Spalten nur ihr Name, sonst die Zellen in
            // Spalten (ein Komma in Klammern trennt keine Zellen).
            let (vor, nach) = crate::lesen::tabellenzeile(inhalt);
            fertig.push(Zeile {
                tiefe: 1,
                kopf: match nach {
                    Some(_) => format!("{}:", zeilenname_form(vor)),
                    None => zeilenname_form(vor),
                },
                zellen: nach
                    .map(|n| crate::lesen::zellen_von(n).map(formel).collect())
                    .unwrap_or_default(),
                kommentar: kommentar.to_owned(),
            });
            continue;
        }
        let (vor, nach) = zeilenname::teile_einmal(inhalt, ':')?;
        let werte = match art {
            "steps" if vor.trim() == "per" => eintraege(nach),
            "steps" => nach.split(',').map(formel).collect(),
            _ => vec![formel(nach)],
        };
        let kopf = match art {
            "steps" => woerter(vor),
            // Der Leser nimmt `0 + 2: 3` nicht als Zeile einer Kurve, `0+2: 3` schon.
            "curve" => vor.trim().to_owned(),
            _ => formel(vor),
        };
        // Ein Schlüsselwort ohne sein Argument (`upto : 3`) trennt der Leser am Leerraum vor
        // dem Doppelpunkt; mit `upto:` wäre es eine unbekannte Zeile.
        let lose =
            matches!(vor.trim(), "upto" | "if" | "per") && vor.ends_with(char::is_whitespace);
        fertig.push(Zeile {
            tiefe: 1,
            kopf: format!("{kopf}{}:", if lose { " " } else { "" }),
            zellen: werte,
            kommentar: kommentar.to_owned(),
        });
    }
    Some(Form::Zeilen(fertig))
}

/// Die Spalten einer `quantity`-Zeile: Schlüsselwort, Name, Einheit, Mitte (Art, Bereich,
/// Wertemenge), Beschreibung.
fn groesse(wort: &str, rest: &str) -> Option<[String; 6]> {
    let (name, rest) = erstes_wort(rest);
    if name.is_empty() {
        return None;
    }
    let (einheit, rest) = rest.strip_prefix('[')?.split_once(']')?;
    let (mitte, beschreibung) =
        rest.split_at(crate::mehrsprachig::anfang(rest).unwrap_or(rest.len()));
    // Die Kurzform `= Formel` als eigene Spalte vor der Beschreibung.
    let (mitte, rechts) = match mitte.split_once('=') {
        Some((mitte, rechts)) => {
            let neu = formel(rechts);
            // Endet die Formel in einem Wort aus zwei Buchstaben, läse der Leser es als
            // Sprachkennung der Beschreibung, sobald Leerraum davor steht (`a - ea "…"`);
            // dann bleibt die Formel, wie sie ist.
            let probe = format!("{neu} {beschreibung}");
            let formel = if crate::mehrsprachig::anfang(&probe) == Some(neu.len() + 1) {
                neu
            } else {
                rechts.trim().to_owned()
            };
            (mitte, format!("= {formel}"))
        }
        None => (mitte, String::new()),
    };
    Some([
        wort.to_owned(),
        name.to_owned(),
        format!("[{}]", einheit.trim()),
        eintraege(mitte).join(", "),
        rechts,
        beschreibung.trim().to_owned(),
    ])
}

/// `a = b` mit je einem Leerzeichen; anderes ohne Leerraum am Rand.
fn paar(text: &str) -> String {
    match zeilenname::teile_einmal(text, '=') {
        Some((links, rechts)) => format!("{} = {}", woerter(links), zeilenname_form(rechts)),
        None => woerter(text),
    }
}

/// Der Text einer `part`-Zeile nach dem Doppelpunkt: `Baustein (innen = außen, ...)`.
fn teil(text: &str) -> Option<String> {
    let Some((baustein, klammer)) = text.split_once('(') else {
        return Some(woerter(text));
    };
    let innen = klammer.trim_end().strip_suffix(')')?;
    let paare: Vec<String> = if innen.trim().is_empty() {
        Vec::new()
    } else {
        innen.split(',').map(paar).collect()
    };
    Some(format!("{} ({})", woerter(baustein), paare.join(", ")))
}

/// Art eines Zeichens oder Worts einer Formel, für den Leerraum davor und danach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Marke {
    /// Name, Zahl oder Schlüsselwort.
    Wort,
    Auf,
    Zu,
    Komma,
    /// `=`, `<`, `<=`, `>`, `>=`.
    Vergleich,
    /// `|` einer Waage.
    Strich,
    /// Zweistelliges `+` oder `-`.
    Plus,
    /// `+` oder `-` als Vorzeichen.
    Vorzeichen,
    /// `*`, `/`, `^`.
    Mal,
    /// Jedes andere Zeichen: Der Leerraum um es bleibt, wie er ist.
    Sonst,
}

/// Ob zwischen zwei Marken ein Leerzeichen steht. `leer`: ob im Text Leerraum stand.
fn luecke(davor: Marke, danach: Marke, leer: bool) -> bool {
    use Marke::{Auf, Komma, Mal, Plus, Sonst, Strich, Vergleich, Vorzeichen, Wort, Zu};
    match (davor, danach) {
        // Vor einer Klammer bleibt der Leerraum: `wenn (a` ist nicht `wenn(a`. Ebenso nach
        // einer: `der(w)(L)` liest den Verlauf an einer Stelle.
        (Sonst, _) | (_, Sonst) | (Wort | Zu, Auf) => leer,
        (_, Komma | Zu) | (Auf | Vorzeichen, _) => false,
        (Komma | Vergleich | Strich | Plus, _)
        | (_, Vergleich | Strich | Plus)
        | (Wort | Zu, Wort | Vorzeichen) => true,
        (Mal, _) | (_, Mal) => false,
    }
}

/// Länge der Zahl am Anfang von `text` in Bytes, wie der Leser der Formeln sie liest.
fn zahl_laenge(text: &str) -> usize {
    let bytes = text.as_bytes();
    let ziffern = |ab: usize| {
        bytes
            .get(ab..)
            .unwrap_or_default()
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut ende = ziffern(0);
    // `100..300` sind zwei Zahlen und ein Bereich, nicht `100.` und `.300`.
    if bytes.get(ende) == Some(&b'.') && bytes.get(ende + 1) != Some(&b'.') {
        ende += 1 + ziffern(ende + 1);
    }
    if matches!(bytes.get(ende), Some(b'e' | b'E')) {
        let mut exponent = ende + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let stellen = ziffern(exponent);
        if stellen > 0 {
            ende = exponent + stellen;
        }
    }
    ende
}

/// Länge des Namens oder Pfads am Anfang von `text` in Bytes.
fn name_laenge(text: &str) -> usize {
    let mut ende = 0;
    let mut zeichen = text.char_indices().peekable();
    while let Some((i, z)) = zeichen.next() {
        let weiter = z.is_alphanumeric()
            || z == '_'
            || ist_kombinierend(z)
            || (z == '.' && zeichen.peek().is_some_and(|(_, n)| n.is_alphabetic()));
        if !weiter {
            break;
        }
        ende = i + z.len_utf8();
    }
    ende
}

/// Eine Formel, Bedingung oder Liste von Formeln mit dem Leerraum der Regeln. Namen,
/// Zahlen und Zeichen bleiben, wie sie sind.
fn formel(text: &str) -> String {
    let mut aus = String::with_capacity(text.len() + 8);
    let mut davor: Option<Marke> = None;
    let mut rest = text;
    loop {
        let ohne = rest.trim_start();
        let leer = ohne.len() != rest.len();
        rest = ohne;
        let mut zeichen = rest.chars();
        let Some(z) = zeichen.next() else { break };
        let danach = zeichen.next();
        let (marke, laenge) = match z {
            // Ein Zeilenname in Anführungszeichen (hinter `ist`) ist ein Wort.
            '"' => (
                Marke::Wort,
                rest.get(1..)
                    .and_then(|r| r.find('"'))
                    .map_or(rest.len(), |i| i + 2),
            ),
            '0'..='9' => (Marke::Wort, zahl_laenge(rest)),
            '.' if danach.is_some_and(|d| d.is_ascii_digit()) => (Marke::Wort, zahl_laenge(rest)),
            _ if z.is_alphabetic() => (Marke::Wort, name_laenge(rest)),
            // Eine Einheit in `[ … ]` bleibt zeichengenau: Das Modell hält ihren Text fest.
            '[' => (Marke::Sonst, rest.find(']').map_or(1, |i| i + 1)),
            '(' => (Marke::Auf, 1),
            ')' => (Marke::Zu, 1),
            ',' => (Marke::Komma, 1),
            '|' => (Marke::Strich, 1),
            '<' | '>' if danach == Some('=') => (Marke::Vergleich, 2),
            '<' | '>' | '=' => (Marke::Vergleich, 1),
            // `210+-5` ist in einer Zelle eine Streuung; mit Leerraum dazwischen eine Summe.
            '+' if danach == Some('-') => (Marke::Mal, 2),
            '+' | '-' | '\u{2212}' => {
                let zweistellig = matches!(davor, Some(Marke::Wort | Marke::Zu | Marke::Sonst));
                let marke = if zweistellig {
                    Marke::Plus
                } else {
                    Marke::Vorzeichen
                };
                (marke, z.len_utf8())
            }
            '*' | '/' | '^' | '\u{b7}' | '\u{22c5}' => (Marke::Mal, z.len_utf8()),
            _ => (Marke::Sonst, z.len_utf8()),
        };
        let laenge = laenge.max(z.len_utf8());
        // Der Leser trennt das Schlüsselwort einer Waage und ähnlicher Zeilen am Leerraum:
        // `balance ,` darf nicht zu `balance,` und `scaling *A` nicht zu `scaling*A` werden.
        let nach_schluesselwort = !aus.is_empty()
            && matches!(davor, Some(Marke::Wort))
            && matches!(aus.as_str(), "depends" | "balance" | "scaling");
        if let Some(davor) = davor
            && (luecke(davor, marke, leer) || (nach_schluesselwort && leer))
        {
            aus.push(' ');
        }
        let stueck = rest.get(..laenge).unwrap_or_default();
        if z == '"' {
            aus.push_str(&zeilenname_form(stueck));
        } else {
            aus.push_str(stueck);
        }
        rest = rest.get(laenge..).unwrap_or_default();
        davor = Some(marke);
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leerraum_in_formeln() {
        for (roh, erwartet) in [
            ("a=2*b", "a = 2*b"),
            (
                "x1  =xs/2+( 0.5 - xs / 2 )*ln( u )",
                "x1 = xs/2 + (0.5 - xs/2)*ln(u)",
            ),
            ("k = - a ^ - 1 + 1e-5", "k = -a^-1 + 1e-5"),
            ("sigH1<=sigHzul", "sigH1 <= sigHzul"),
            ("balance I|h,t_w", "balance I | h, t_w"),
            ("max(a , b)*-2", "max(a, b)*-2"),
            ("if (a+b) < 1 and W is S235", "if (a + b) < 1 and W is S235"),
            (
                "s1.n/s1.u \u{2212} 2\u{b7}pi",
                "s1.n/s1.u \u{2212} 2\u{b7}pi",
            ),
            ("235e6", "235e6"),
            ("der(w,2)(L)=0", "der(w, 2)(L) = 0"),
        ] {
            assert_eq!(formel(roh), erwartet, "{roh}");
        }
    }

    #[test]
    fn kleinste_ersetzung_in_der_zeile() {
        let e = in_zeile("block B:  a=b\n", "block B: a = b\n", 3);
        assert_eq!(
            (e.spanne.von, e.spanne.bis, e.text.as_str()),
            (
                Textort {
                    zeile: 3,
                    spalte: 10
                },
                Textort {
                    zeile: 3,
                    spalte: 13
                },
                "a = "
            )
        );
        let e = in_zeile("a\r\n", "a\n", 1);
        assert_eq!(
            e.spanne.von,
            Textort {
                zeile: 1,
                spalte: 2
            }
        );
        assert_eq!(
            e.spanne.bis,
            Textort {
                zeile: 1,
                spalte: 3
            }
        );
        assert_eq!(e.text, "");
        let e = in_zeile("a", "a\n", 7);
        assert_eq!(e.spanne.von, e.spanne.bis);
        assert_eq!(e.text, "\n");
    }
}
