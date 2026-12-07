//! Die Lage im Bild ändern: Zeilen im Abschnitt `bild` einer Ebene setzen und entfernen.
//!
//! Die Befehle lesen kein Modell und sind linear in der Länge des Texts. Sie ändern nur die
//! betroffenen Zeilen des Abschnitts; alles andere in der Datei bleibt zeichengenau.

use std::collections::{HashMap, HashSet};

use super::{Aenderungsfehler, Elementart, Quelltext, Schluessel, Stueck, Stueckart};
use crate::ausdruck::gefaltet;
use crate::bild::{BILD, Bildart, Bildort};
use crate::formatieren::EINRUECKUNG;
use crate::lesen::{erstes_wort, normalform, ohne_kommentar};

/// Ein Element und der Bildort, an den es soll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lagewunsch<'a> {
    /// Art des Elements.
    pub art: Bildart,
    /// Sein Name, wie er im Text steht.
    pub name: &'a str,
    /// Der Bildort seiner Mitte.
    pub ort: Bildort,
}

/// Eine Zeile des Abschnitts, zerlegt, soweit sie ein Eintrag ist.
struct Eintragszeile<'a> {
    art: Bildart,
    /// Name, gefaltet.
    name: String,
    /// Die Bytes der Zeile, in denen der Bildort steht (leer direkt hinter dem Doppelpunkt,
    /// wenn er fehlt).
    ort: (usize, usize),
    /// Die Zeichen vom ersten Zeichen der Zeile bis zum Bildort.
    spalte: usize,
    einzug: &'a str,
}

/// Byte, an dem `teil` in `ganz` beginnt.
fn versatz(ganz: &str, teil: &str) -> usize {
    teil.as_ptr().addr().saturating_sub(ganz.as_ptr().addr())
}

fn einzug(zeile: &str) -> &str {
    let inhalt = zeile.trim_start_matches([' ', '\t']);
    zeile.get(..zeile.len() - inhalt.len()).unwrap_or_default()
}

/// Erstes Wort einer Zeile ohne Kommentar, in der Schreibweise ohne Umlaut.
fn anfang(zeile: &str) -> &str {
    normalform(erstes_wort(ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim()).0)
}

fn eintragszeile(zeile: &str) -> Option<Eintragszeile<'_>> {
    let inhalt = ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim();
    let (wort, rest) = erstes_wort(inhalt);
    let art = Bildart::von(wort)?;
    let (name, nach) = rest.split_once(':')?;
    let ort = nach.trim();
    let von = if ort.is_empty() {
        versatz(zeile, nach)
    } else {
        versatz(zeile, ort)
    };
    let einzug = einzug(zeile);
    Some(Eintragszeile {
        art,
        name: gefaltet(name.trim()).into_owned(),
        ort: (von, von + ort.len()),
        spalte: zeile
            .get(einzug.len()..von)
            .map_or(0, |t| t.chars().count())
            + usize::from(ort.is_empty()),
        einzug,
    })
}

/// Der Kopf eines neuen Eintrags: `art name:`.
fn kopf(wunsch: &Lagewunsch<'_>) -> String {
    format!("{} {}:", wunsch.art.wort(), wunsch.name.trim())
}

impl Quelltext {
    /// Prüft die Ebene eines Befehls: `None` ist die oberste Ebene der Datei, sonst der
    /// Baustein dieses Namens in dieser Datei. Gibt den gefalteten Namen und den Platz der
    /// Kopfzeile.
    pub(super) fn ebene(
        &self,
        ebene: Option<&str>,
    ) -> Result<Option<(String, usize)>, Aenderungsfehler> {
        let Some(name) = ebene else { return Ok(None) };
        let gefaltet = gefaltet(name.trim()).into_owned();
        if let Some(platz) = self.finde(Elementart::Baustein, name, None) {
            return Ok(Some((gefaltet, platz.0)));
        }
        Err(match self.datei_mit_baustein(&gefaltet) {
            Some(datei) => Aenderungsfehler::InAndererDatei {
                name: name.to_owned(),
                datei: datei.to_owned(),
            },
            None => Aenderungsfehler::UnbekannterBaustein {
                name: name.to_owned(),
            },
        })
    }

    /// Platz des Abschnitts `bild` der Ebene (der erste, wenn es fälschlich mehrere gibt).
    pub(super) fn bildplatz(&self, ebene: Option<&str>) -> Option<usize> {
        self.stuecke.iter().position(|s| {
            s.schluessel()
                .is_some_and(|k| k.art == Elementart::Bild && k.baustein.as_deref() == ebene)
        })
    }

    /// Platz des ersten Abschnitts (`symbol` oder `bild`) der Ebene: Davor stehen ihre
    /// Elemente.
    pub(super) fn abschnitt(&self, ebene: Option<&str>) -> Option<usize> {
        self.stuecke.iter().position(|s| {
            s.schluessel().is_some_and(|k| {
                matches!(k.art, Elementart::Bild | Elementart::Symbol)
                    && k.baustein.as_deref() == ebene
            })
        })
    }

    /// Setzt die Lage einer Menge von Elementen einer Ebene in einem Zug. `ebene` ist der
    /// Name des Bausteins oder `None` für die oberste Ebene der Datei. Legt den Abschnitt
    /// `bild` am Ende der Ebene an, wenn er fehlt; ändert sonst nur die Zeilen der
    /// genannten Elemente und fügt neue ans Ende des Abschnitts. Alles andere in der Datei
    /// bleibt zeichengenau. Nennt die Liste ein Element zweimal, gilt der letzte Bildort.
    ///
    /// # Errors
    /// [`Aenderungsfehler::InAndererDatei`] für einen Baustein einer genutzten Datei (die
    /// Lage ändert man in dieser Datei), [`Aenderungsfehler::UnbekannterBaustein`],
    /// [`Aenderungsfehler::UnbekannterName`] für ein Element, das auf der Ebene nicht
    /// steht. Der Quelltext ist dann unverändert.
    pub fn setze_lage(
        &mut self,
        ebene: Option<&str>,
        orte: &[Lagewunsch<'_>],
    ) -> Result<(), Aenderungsfehler> {
        let ebene = self.ebene(ebene)?;
        let name = ebene.as_ref().map(|(n, _)| n.as_str());
        // Je Element der letzte Wunsch, in der Reihenfolge des ersten Auftretens.
        let mut folge: Vec<(Bildart, String)> = Vec::with_capacity(orte.len());
        let mut wuensche: HashMap<(Bildart, String), &Lagewunsch<'_>> =
            HashMap::with_capacity(orte.len());
        for wunsch in orte {
            let schluessel = (wunsch.art, gefaltet(wunsch.name.trim()).into_owned());
            if wuensche.insert(schluessel.clone(), wunsch).is_none() {
                folge.push(schluessel);
            }
        }
        if folge.is_empty() {
            return Ok(());
        }
        // Jedes Element muss auf der Ebene stehen.
        let mut offen: HashSet<(Elementart, &str)> = folge
            .iter()
            .map(|(art, name)| (art.elementart(), name.as_str()))
            .collect();
        for k in self.stuecke.iter().filter_map(Stueck::schluessel) {
            if k.baustein.as_deref() == name {
                offen.remove(&(k.art, k.name.as_str()));
                if offen.is_empty() {
                    break;
                }
            }
        }
        if let Some((art, fehlt)) = folge
            .iter()
            .find(|(art, n)| offen.contains(&(art.elementart(), n.as_str())))
        {
            let name = wuensche
                .get(&(*art, fehlt.clone()))
                .map_or(fehlt.as_str(), |w| w.name);
            return Err(Aenderungsfehler::UnbekannterName {
                name: name.to_owned(),
            });
        }
        let zeilenende = self.zeilenende;
        if let Some(platz) = self.bildplatz(name) {
            if let Some(stueck) = self.stuecke.get_mut(platz) {
                stueck.text = setze_im_abschnitt(&stueck.text, &folge, &wuensche, zeilenende);
            }
            return Ok(());
        }
        // Neuer Abschnitt am Ende der Ebene.
        let tiefe = if name.is_some() { EINRUECKUNG } else { "" };
        let kopfzeile = format!("{tiefe}{BILD}{zeilenende}{tiefe}ende{zeilenende}");
        let text = setze_im_abschnitt(&kopfzeile, &folge, &wuensche, zeilenende);
        let neu = Stueck {
            art: Stueckart::Element(Schluessel {
                art: Elementart::Bild,
                name: String::new(),
                baustein: name.map(str::to_owned),
            }),
            text,
        };
        let stelle = match &ebene {
            Some((_, kopf)) => {
                let ende = self.ende_von(*kopf);
                // Fehlt das `ende` des Bausteins, kommt der Abschnitt hinter sein letztes
                // Stück.
                let ist_ende = self
                    .stuecke
                    .get(ende)
                    .and_then(Stueck::schluessel)
                    .is_some_and(|k| k.art == Elementart::Ende);
                if ist_ende { ende } else { ende + 1 }
            }
            None => {
                // Hinter das letzte Stück mit Inhalt, mit einer Leerzeile davor.
                self.stuecke
                    .iter()
                    .rposition(|s| s.art != Stueckart::Leerzeile)
                    .map_or(0, |i| i + 1)
            }
        };
        let stelle = stelle.min(self.stuecke.len());
        if let Some(davor) = stelle.checked_sub(1).and_then(|i| self.stuecke.get_mut(i))
            && !davor.text.ends_with('\n')
        {
            davor.text.push_str(zeilenende);
        }
        let mut neue = Vec::with_capacity(2);
        if ebene.is_none() && stelle > 0 {
            neue.push(Stueck {
                art: Stueckart::Leerzeile,
                text: zeilenende.to_owned(),
            });
        }
        neue.push(neu);
        self.stuecke.splice(stelle..stelle, neue);
        Ok(())
    }

    /// Entfernt die Lage einer Menge von Elementen einer Ebene (`elemente` mit Art und
    /// Name) oder, mit `None`, der ganzen Ebene ("neu anordnen lassen"). Ein Abschnitt
    /// ohne Eintrag wird ganz entfernt. Ein Element ohne Eintrag ist kein Fehler.
    ///
    /// # Errors
    /// [`Aenderungsfehler::InAndererDatei`] und [`Aenderungsfehler::UnbekannterBaustein`]
    /// wie bei [`Quelltext::setze_lage`].
    pub fn entferne_lage(
        &mut self,
        ebene: Option<&str>,
        elemente: Option<&[(Bildart, &str)]>,
    ) -> Result<(), Aenderungsfehler> {
        let ebene = self.ebene(ebene)?;
        let name = ebene.as_ref().map(|(n, _)| n.as_str());
        let gefaltete: Option<Vec<(Bildart, String)>> = elemente.map(|liste| {
            liste
                .iter()
                .map(|(art, n)| (*art, gefaltet(n.trim()).into_owned()))
                .collect()
        });
        self.entferne_lagezeilen(name, gefaltete.as_deref());
        Ok(())
    }

    /// Entfernt Zeilen aus dem Abschnitt `bild` der Ebene `ebene` (gefaltet): die der
    /// Elemente (Art und gefalteter Name) oder alle. Bleibt kein Eintrag, geht der
    /// Abschnitt, und mit ihm eine Leerzeile, die ihn allein vom Rest trennt.
    pub(super) fn entferne_lagezeilen(
        &mut self,
        ebene: Option<&str>,
        elemente: Option<&[(Bildart, String)]>,
    ) {
        let Some(platz) = self.bildplatz(ebene) else {
            return;
        };
        let Some(stueck) = self.stuecke.get_mut(platz) else {
            return;
        };
        let mut eintraege = 0;
        if let Some(elemente) = elemente {
            let mut text = String::with_capacity(stueck.text.len());
            for (i, zeile) in stueck.text.split_inclusive('\n').enumerate() {
                let geht = i > 0
                    && eintragszeile(zeile).is_some_and(|e| {
                        elemente
                            .iter()
                            .any(|(art, n)| *art == e.art && *n == e.name)
                    });
                if geht {
                    continue;
                }
                let wort = anfang(zeile);
                eintraege += usize::from(i > 0 && !wort.is_empty() && wort != "ende");
                text.push_str(zeile);
            }
            if eintraege > 0 {
                stueck.text = text;
                return;
            }
        }
        let leer = |s: Option<&Stueck>| s.is_none_or(|s| s.art == Stueckart::Leerzeile);
        let davor_leer = platz > 0 && leer(self.stuecke.get(platz - 1));
        let von = if davor_leer && leer(self.stuecke.get(platz + 1)) {
            platz - 1
        } else {
            platz
        };
        self.stuecke.drain(von..=platz);
    }
}

/// Der Text eines Abschnitts mit den Wünschen: Zeilen genannter Elemente bekommen den
/// neuen Bildort, die übrigen Wünsche kommen als neue Zeilen vor `ende`.
fn setze_im_abschnitt(
    text: &str,
    folge: &[(Bildart, String)],
    wuensche: &HashMap<(Bildart, String), &Lagewunsch<'_>>,
    zeilenende: &str,
) -> String {
    let mut aus = String::with_capacity(text.len() + folge.len() * 32);
    let mut gesetzt: HashSet<(Bildart, String)> = HashSet::with_capacity(folge.len());
    let mut spalte = 0;
    let mut tiefe: Option<String> = None;
    let mut kopf_einzug = "";
    let mut ende = "";
    for (i, zeile) in text.split_inclusive('\n').enumerate() {
        if i == 0 {
            kopf_einzug = einzug(zeile);
            aus.push_str(zeile);
            continue;
        }
        if anfang(zeile) == "ende" {
            ende = text.get(versatz(text, zeile)..).unwrap_or_default();
            break;
        }
        let Some(eintrag) = eintragszeile(zeile) else {
            aus.push_str(zeile);
            continue;
        };
        tiefe = Some(eintrag.einzug.to_owned());
        let schluessel = (eintrag.art, eintrag.name);
        match wuensche.get(&schluessel) {
            Some(wunsch) if !gesetzt.contains(&schluessel) => {
                let (von, bis) = eintrag.ort;
                aus.push_str(zeile.get(..von).unwrap_or_default());
                if von == bis {
                    aus.push(' ');
                }
                aus.push_str(&wunsch.ort.to_string());
                aus.push_str(zeile.get(bis..).unwrap_or_default());
                gesetzt.insert(schluessel);
            }
            _ => aus.push_str(zeile),
        }
        spalte = spalte.max(eintrag.spalte);
    }
    if !aus.ends_with('\n') {
        aus.push_str(zeilenende);
    }
    let neue: Vec<&Lagewunsch<'_>> = folge
        .iter()
        .filter(|s| !gesetzt.contains(*s))
        .filter_map(|s| wuensche.get(s).copied())
        .collect();
    let spalte = neue
        .iter()
        .map(|w| kopf(w).chars().count() + 1)
        .fold(spalte, usize::max);
    let tiefe = tiefe.unwrap_or_else(|| format!("{kopf_einzug}{EINRUECKUNG}"));
    for wunsch in neue {
        let kopf = kopf(wunsch);
        aus.push_str(&tiefe);
        aus.push_str(&kopf);
        for _ in kopf.chars().count()..spalte {
            aus.push(' ');
        }
        aus.push_str(&wunsch.ort.to_string());
        aus.push_str(zeilenende);
    }
    aus.push_str(ende);
    aus
}
