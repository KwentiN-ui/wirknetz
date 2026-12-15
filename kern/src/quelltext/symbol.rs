//! Das Symbol eines Bausteins ändern: die Auflistung `symbol` im Block des Bausteins und
//! `pin` an seinen `port`-Zeilen ([`crate::symbol`]).
//!
//! [`Quelltext::setze_symbol`] setzt alles in einem Zug; die übrigen Befehle ändern einzelne
//! Einträge der Auflistung und lassen alles andere in der Datei zeichengenau. Eine Form
//! nennt man über ihre Nummer: die wievielte lesbare Form der Auflistung sie ist, ab 0, wie
//! in [`crate::symbol::Symbol::formen`]. Der Block des Bausteins wird bei jeder Änderung neu
//! geschrieben (ein Eintrag je Zeile, sobald es mehr als einen gibt); Kommentare an
//! Einträgen und zwischen ihnen und andere Schlüssel im Block bleiben. Der Platz eines
//! Anschlusses ändert nur die `port`-Zeile. Die Befehle lesen kein Modell und sind linear
//! in der Länge des Texts. Zahlen außerhalb des Felds lassen sich nicht übergeben:
//! [`crate::symbol::Feldwert`] und [`crate::symbol::Feldmass`] gibt es nur im Feld.

use super::metadaten::lies_wert;
use super::{Aenderungsfehler, Elementart, Platz, Quelltext, Schluessel, Stueck, Stueckart};
use crate::ausdruck::gefaltet;
use crate::formatieren::EINRUECKUNG;
use crate::formatieren::anhang::{Bearbeitbar, Geschrieben, als_text};
use crate::lesen::erstes_wort;
use crate::metadaten::{Wert, erster_anhang, teile};
use crate::symbol::{ANSCHLUSS, Feldpunkt, Form, PIN, SYMBOL, lies_form};

/// Wohin eine Form in der Zeichenfolge rückt. Gezeichnet wird in der Reihenfolge des
/// Texts: Die letzte Form liegt vorn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reihung {
    /// Eine Form weiter nach vorn (im Text eine Form später).
    NachVorn,
    /// Eine Form weiter nach hinten (im Text eine Form früher).
    NachHinten,
    /// Ganz nach vorn (im Text die letzte Form).
    GanzNachVorn,
    /// Ganz nach hinten (im Text die erste Form).
    GanzNachHinten,
}

/// Der Block eines Bausteins, bereit zum Ändern: die Formen der Auflistung `symbol` und der
/// übrige Block samt seinen Kommentaren ([`Bearbeitbar`], wie bei den Metadaten der Knoten).
struct Zerlegt {
    bearbeitbar: Bearbeitbar,
    formen: Vec<Form>,
}

impl Zerlegt {
    fn leer() -> Self {
        Self {
            bearbeitbar: Bearbeitbar::default(),
            formen: Vec::new(),
        }
    }

    /// Zerlegt den Text eines Blocks; `None`, wenn er sich nicht ohne Verlust neu schreiben
    /// lässt (etwa ein Kommentar in der Auflistung) oder eine Form nicht lesbar ist.
    fn aus(text: &str) -> Option<Self> {
        let anhang = teile(text).into_iter().next()?.anhang?;
        let bearbeitbar = Bearbeitbar::lies(anhang)?;
        let ort = erster_anhang(text)?;
        let mut formen = Vec::new();
        for paar in ort
            .anhang
            .block
            .paare
            .iter()
            .filter(|p| p.schluessel == SYMBOL)
        {
            let Wert::Liste(objekte) = &paar.wert else {
                return None;
            };
            for objekt in objekte {
                let eigen = text.get(objekt.spanne.von..objekt.spanne.bis)?;
                formen.push(lies_form(objekt, eigen).ok()?);
            }
        }
        Some(Self {
            bearbeitbar,
            formen,
        })
    }

    /// Prüft die Nummer einer Form.
    fn form(&self, nummer: usize) -> Result<usize, Aenderungsfehler> {
        if nummer < self.formen.len() {
            Ok(nummer)
        } else {
            Err(Aenderungsfehler::KeineForm { nummer })
        }
    }

    /// Schreibt die Formen in den Block; gibt ihn als Geschriebenes, leer, wenn nichts bleibt.
    fn geschrieben(&mut self, platz: Platz) -> Result<Geschrieben, Aenderungsfehler> {
        if self.formen.is_empty() {
            self.bearbeitbar.entferne(SYMBOL);
        } else {
            let liste: Vec<String> = self.formen.iter().map(ToString::to_string).collect();
            let wert = lies_wert(SYMBOL, &format!("[{}]", liste.join(", ")))
                .ok_or(Aenderungsfehler::AnhangUnlesbar { platz })?;
            self.bearbeitbar.setze(SYMBOL, wert);
        }
        Ok(self.bearbeitbar.schreibe())
    }
}

impl Quelltext {
    /// Platz des Blocks des Bausteins `component` (gefaltet); der erste, wenn es fälschlich
    /// mehrere gibt.
    pub(super) fn symbolplatz(&self, baustein: &str) -> Option<usize> {
        self.stuecke.iter().position(|s| {
            s.schluessel().is_some_and(|k| {
                k.art == Elementart::Metadaten && k.baustein.as_deref() == Some(baustein)
            })
        })
    }

    /// Prüft den Baustein eines Befehls am Symbol: Er steht in dieser Datei. Gibt den
    /// gefalteten Namen und den Platz der Kopfzeile.
    fn symbolbaustein(&self, baustein: &str) -> Result<(String, usize), Aenderungsfehler> {
        self.ebene(Some(baustein))?
            .ok_or_else(|| Aenderungsfehler::UnbekannterBaustein {
                name: baustein.to_owned(),
            })
    }

    /// Platz der `port`-Zeile `name` (gefaltet) im Baustein `baustein` (gefaltet).
    fn anschlusszeile(&self, baustein: &str, name: &str) -> Option<usize> {
        self.stuecke.iter().position(|s| {
            s.schluessel().is_some_and(|k| {
                k.art == Elementart::Groesse
                    && k.name == name
                    && k.baustein.as_deref() == Some(baustein)
            }) && erstes_wort(s.text.trim_start()).0 == ANSCHLUSS
        })
    }

    /// Setzt `pin` der `port`-Zeile an `platz` (`None` entfernt ihn); über die Schreibwege der
    /// Metadaten ([`Quelltext::setze_schluessel`]).
    fn setze_pin(&mut self, platz: usize, ort: Option<Feldpunkt>) -> Result<(), Aenderungsfehler> {
        match ort {
            Some(ort) => self.setze_schluessel(Platz(platz), PIN, &ort.to_string()),
            None => self.entferne_schluessel(Platz(platz), PIN),
        }
    }

    /// Wendet `aendere` auf den Block des Bausteins an. Fehlt er, beginnt die Änderung mit
    /// einem leeren; bleibt nichts in ihm, geht er. Bei einem Fehler ist der Quelltext
    /// unverändert.
    fn aendere_symbol<T>(
        &mut self,
        baustein: &str,
        aendere: impl FnOnce(&mut Zerlegt) -> Result<T, Aenderungsfehler>,
    ) -> Result<T, Aenderungsfehler> {
        let (name, kopf) = self.symbolbaustein(baustein)?;
        let zeilenende = self.zeilenende;
        let platz = self.symbolplatz(&name);
        let mut zerlegt = match platz {
            Some(p) => self
                .stuecke
                .get(p)
                .and_then(|s| Zerlegt::aus(&s.text))
                .ok_or(Aenderungsfehler::AnhangUnlesbar { platz: Platz(p) })?,
            None => Zerlegt::leer(),
        };
        let ergebnis = aendere(&mut zerlegt)?;
        let geschrieben = zerlegt.geschrieben(Platz(platz.unwrap_or(0)))?;
        let leer = geschrieben.erste.is_empty();
        match (platz, leer) {
            (Some(p), true) => {
                self.stuecke.remove(p);
                // Die Leerzeile, die den Block vom Rest abgesetzt hat, geht mit.
                let ist_ende = self
                    .stuecke
                    .get(p)
                    .and_then(Stueck::schluessel)
                    .is_some_and(|k| k.art == Elementart::Ende);
                if ist_ende
                    && p > 0
                    && self
                        .stuecke
                        .get(p - 1)
                        .is_some_and(|s| s.art == Stueckart::Leerzeile)
                {
                    self.stuecke.remove(p - 1);
                }
            }
            (Some(p), false) => {
                if let Some(stueck) = self.stuecke.get_mut(p)
                    && let Some(teil) = teile(&stueck.text).into_iter().next()
                    && let Some(anhang) = teil.anhang
                {
                    let einzug = stueck.text.get(..teil.anhang_von).unwrap_or_default();
                    let tiefe = einzug.len() / EINRUECKUNG.len();
                    let ende = teil.anhang_von + anhang.len();
                    let neu = format!(
                        "{einzug}{}{}",
                        als_text(&geschrieben, tiefe, zeilenende),
                        stueck.text.get(ende..).unwrap_or_default()
                    );
                    stueck.text = neu;
                }
            }
            (None, true) => {}
            (None, false) => {
                // Vor das `end` des Bausteins, durch eine Leerzeile abgesetzt.
                let ende = self.ende_von(kopf);
                let ist_ende = self
                    .stuecke
                    .get(ende)
                    .and_then(Stueck::schluessel)
                    .is_some_and(|k| k.art == Elementart::Ende);
                let mut stelle = if ist_ende { ende } else { ende + 1 }.min(self.stuecke.len());
                if let Some(davor) = stelle.checked_sub(1).and_then(|i| self.stuecke.get_mut(i))
                    && !davor.text.ends_with('\n')
                {
                    davor.text.push_str(zeilenende);
                }
                let davor_leer = stelle
                    .checked_sub(1)
                    .and_then(|i| self.stuecke.get(i))
                    .is_some_and(|s| s.art == Stueckart::Leerzeile);
                if !davor_leer {
                    self.stuecke.insert(
                        stelle,
                        Stueck {
                            art: Stueckart::Leerzeile,
                            text: zeilenende.to_owned(),
                        },
                    );
                    stelle += 1;
                }
                self.stuecke.insert(
                    stelle,
                    Stueck {
                        art: Stueckart::Element(Schluessel {
                            art: Elementart::Metadaten,
                            name: String::new(),
                            baustein: Some(name),
                        }),
                        text: format!(
                            "{EINRUECKUNG}{}{zeilenende}",
                            als_text(&geschrieben, 1, zeilenende)
                        ),
                    },
                );
            }
        }
        Ok(ergebnis)
    }

    /// Setzt das Symbol des Bausteins `component` in einem Zug: Die Auflistung `symbol` im
    /// Block des Bausteins trägt danach genau diese Formen in dieser Reihenfolge, und genau
    /// diese Anschlüsse (Name und Punkt) haben ein `pin`. Kommentare in der alten
    /// Auflistung gehen dabei verloren. Legt den Block an, wenn er fehlt (vor `end`); mit
    /// leeren Listen gehen Auflistung und alle `pin`. Nennt die Liste einen Anschluss
    /// zweimal, gilt der letzte Platz. Platzhalter in Texten werden nicht geprüft: Einer
    /// ohne Größe ist ein Hinweis beim Lesen.
    ///
    /// # Errors
    /// [`Aenderungsfehler::InAndererDatei`] für einen Baustein einer genutzten Datei (das
    /// Symbol ändert man in dieser Datei), [`Aenderungsfehler::UnbekannterBaustein`],
    /// [`Aenderungsfehler::KeinAnschluss`] für einen Platz, dessen Name kein Anschluss
    /// des Bausteins ist. Der Quelltext ist dann unverändert.
    pub fn setze_symbol(
        &mut self,
        baustein: &str,
        formen: &[Form],
        plaetze: &[(&str, Feldpunkt)],
    ) -> Result<(), Aenderungsfehler> {
        let (name, _) = self.symbolbaustein(baustein)?;
        let mut gesetzt: Vec<(String, Feldpunkt)> = Vec::with_capacity(plaetze.len());
        for (anschluss, ort) in plaetze {
            let gefalteter = gefaltet(anschluss.trim()).into_owned();
            if self.anschlusszeile(&name, &gefalteter).is_none() {
                return Err(Aenderungsfehler::KeinAnschluss {
                    name: (*anschluss).to_owned(),
                });
            }
            match gesetzt.iter_mut().find(|(g, _)| *g == gefalteter) {
                Some(eintrag) => eintrag.1 = *ort,
                None => gesetzt.push((gefalteter, *ort)),
            }
        }
        let mut kopie = self.clone();
        kopie.aendere_symbol(baustein, |zerlegt| {
            zerlegt.formen = formen.to_vec();
            Ok(())
        })?;
        let ports: Vec<(usize, String)> = kopie
            .stuecke
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let k = s.schluessel()?;
                (k.art == Elementart::Groesse
                    && k.baustein.as_deref() == Some(name.as_str())
                    && erstes_wort(s.text.trim_start()).0 == ANSCHLUSS)
                    .then(|| (i, k.name.clone()))
            })
            .collect();
        for (platz, port) in ports {
            let ort = gesetzt.iter().find(|(g, _)| *g == port).map(|(_, o)| *o);
            kopie.setze_pin(platz, ort)?;
        }
        *self = kopie;
        Ok(())
    }

    /// Fügt dem Symbol des Bausteins eine Form an: hinter die letzte Form, sie liegt damit
    /// vorn. Legt den Block an, wenn er fehlt. Gibt die Nummer der neuen Form.
    ///
    /// # Errors
    /// [`Aenderungsfehler::InAndererDatei`], [`Aenderungsfehler::UnbekannterBaustein`].
    pub fn fuege_form_an(
        &mut self,
        baustein: &str,
        form: &Form,
    ) -> Result<usize, Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt| {
            let nummer = zerlegt.formen.len();
            zerlegt.formen.push(form.clone());
            Ok(nummer)
        })
    }

    /// Ersetzt die Form mit dieser Nummer (ziehen, Größe ändern, Text ändern). Nur ihr
    /// Eintrag ändert sich; ein Kommentar an seinem Ende bleibt.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeineForm`] ohne Form mit dieser Nummer, sonst wie
    /// [`Quelltext::fuege_form_an`].
    pub fn ersetze_form(
        &mut self,
        baustein: &str,
        nummer: usize,
        form: &Form,
    ) -> Result<(), Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt| {
            let platz = zerlegt.form(nummer)?;
            if let Some(alt) = zerlegt.formen.get_mut(platz) {
                *alt = form.clone();
            }
            Ok(())
        })
    }

    /// Entfernt die Form mit dieser Nummer. Bleibt nichts im Block, geht er.
    ///
    /// # Errors
    /// Wie [`Quelltext::ersetze_form`].
    pub fn entferne_form(&mut self, baustein: &str, nummer: usize) -> Result<(), Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt| {
            let platz = zerlegt.form(nummer)?;
            zerlegt.formen.remove(platz);
            Ok(())
        })
    }

    /// Rückt die Form mit dieser Nummer in der Zeichenfolge. Ihr Eintrag tauscht den Platz
    /// mit den Einträgen anderer Formen; Kommentare bleiben, wo sie sind. Gibt die neue
    /// Nummer der Form (dieselbe, wenn sie schon dort liegt).
    ///
    /// # Errors
    /// Wie [`Quelltext::ersetze_form`].
    pub fn reihe_form(
        &mut self,
        baustein: &str,
        nummer: usize,
        wohin: Reihung,
    ) -> Result<usize, Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt| {
            zerlegt.form(nummer)?;
            let letzte = zerlegt.formen.len().saturating_sub(1);
            let ziel = match wohin {
                Reihung::NachVorn => (nummer + 1).min(letzte),
                Reihung::NachHinten => nummer.saturating_sub(1),
                Reihung::GanzNachVorn => letzte,
                Reihung::GanzNachHinten => 0,
            };
            // Die Form wandert Schritt für Schritt: Jeder Schritt tauscht zwei Formen.
            let mut hier = nummer;
            while hier != ziel {
                let naechste = if hier < ziel { hier + 1 } else { hier - 1 };
                zerlegt.formen.swap(hier, naechste);
                hier = naechste;
            }
            Ok(ziel)
        })
    }

    /// Verschiebt die Formen mit diesen Nummern in einem Zug um `dx, dy`. Nur ihre Einträge
    /// ändern sich. Eine Nummer zweimal zählt einmal.
    ///
    /// # Errors
    /// [`Aenderungsfehler::AusserhalbFeld`], wenn eine Form das Feld verließe (dann ist
    /// keine verschoben), sonst wie [`Quelltext::ersetze_form`].
    pub fn verschiebe_formen(
        &mut self,
        baustein: &str,
        nummern: &[usize],
        dx: i32,
        dy: i32,
    ) -> Result<(), Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt| {
            let mut nummern: Vec<usize> = nummern.to_vec();
            nummern.sort_unstable();
            nummern.dedup();
            let mut neue = Vec::with_capacity(nummern.len());
            for nummer in nummern {
                let platz = zerlegt.form(nummer)?;
                let form = zerlegt
                    .formen
                    .get(platz)
                    .and_then(|f| f.verschoben(dx, dy))
                    .ok_or(Aenderungsfehler::AusserhalbFeld { nummer })?;
                neue.push((platz, form));
            }
            for (platz, form) in neue {
                if let Some(alt) = zerlegt.formen.get_mut(platz) {
                    *alt = form;
                }
            }
            Ok(())
        })
    }

    /// Setzt den Platz des Anschlusses `port` im Symbol des Bausteins oder entfernt ihn
    /// (`None`: Die Oberfläche verteilt ihn selbst). Ändert nur das `pin` an der Zeile des
    /// Anschlusses. Ein Platz, den es nicht gibt, lässt sich ohne Fehler entfernen.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinAnschluss`], wenn ein Platz für etwas gesetzt werden soll,
    /// das kein Anschluss des Bausteins ist; sonst wie [`Quelltext::fuege_form_an`].
    pub fn setze_platz(
        &mut self,
        baustein: &str,
        anschluss: &str,
        ort: Option<Feldpunkt>,
    ) -> Result<(), Aenderungsfehler> {
        let (name, _) = self.symbolbaustein(baustein)?;
        let gefalteter = gefaltet(anschluss.trim()).into_owned();
        match (self.anschlusszeile(&name, &gefalteter), ort) {
            (Some(platz), ort) => self.setze_pin(platz, ort)?,
            (None, Some(_)) => {
                return Err(Aenderungsfehler::KeinAnschluss {
                    name: anschluss.to_owned(),
                });
            }
            (None, None) => {}
        }
        Ok(())
    }

    /// Platz des Blocks des Bausteins, für [`Quelltext::formatiert_stueck`] und
    /// [`Quelltext::entferne`]; `None` ohne Block oder für einen Baustein, der nicht in
    /// dieser Datei steht.
    #[must_use]
    pub fn symbol_von(&self, baustein: &str) -> Option<Platz> {
        self.symbolplatz(gefaltet(baustein.trim()).as_ref())
            .map(Platz)
    }
}
