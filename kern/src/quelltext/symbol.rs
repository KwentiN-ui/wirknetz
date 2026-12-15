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

use super::{Aenderungsfehler, Elementart, Platz, Quelltext, Schluessel, Stueck, Stueckart};
use crate::ausdruck::gefaltet;
use crate::formatieren::EINRUECKUNG;
use crate::lesen::{erstes_wort, ohne_kommentar};
use crate::metadaten::{Wert, erster_anhang};
use crate::symbol::{ANSCHLUSS, Feldpunkt, Form, PIN, SYMBOL, lies_form};
use std::fmt::Write as _;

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

/// Ein Eintrag der Auflistung oder ein Kommentar zwischen den Einträgen.
#[derive(Debug, Clone)]
struct Zeile {
    /// Die Form, wenn der Eintrag lesbar ist.
    form: Option<Form>,
    /// Der Eintrag, wie er dasteht (ohne Einzug), oder die Kommentarzeile.
    text: String,
    /// Der Kommentar hinter dem Eintrag.
    kommentar: String,
}

impl Zeile {
    fn form(form: &Form) -> Self {
        Self {
            form: Some(form.clone()),
            text: form.to_string(),
            kommentar: String::new(),
        }
    }
}

/// Der Block eines Bausteins, zerlegt.
struct Zerlegt {
    /// Die Einrückung der Klammer `{`.
    einzug: String,
    /// Die Einträge der Auflistung und Kommentare dazwischen.
    zeilen: Vec<Zeile>,
    /// Die anderen Paare des Blocks, wie sie dastehen.
    uebrige: Vec<String>,
}

fn einzug(zeile: &str) -> &str {
    let inhalt = zeile.trim_start_matches([' ', '\t']);
    zeile.get(..zeile.len() - inhalt.len()).unwrap_or_default()
}

/// Kommentare und Leerzeilen im Stück `luecke` zwischen zwei Einträgen: der Rest der Zeile
/// des vorigen Eintrags (sein Kommentar) und die Kommentarzeilen danach.
fn rest(z: &str) -> Option<&str> {
    z.find('#')
        .map(|i| z.get(i..).unwrap_or_default().trim_end())
}

fn kommentare(luecke: &str, hat_vorigen: bool) -> (String, Vec<String>) {
    let mut zeilen = luecke.split('\n');
    let erste = zeilen.next().unwrap_or_default();
    let mut eigene: Vec<String> = Vec::new();
    let mut hinten = String::new();
    match rest(erste) {
        Some(k) if hat_vorigen => k.clone_into(&mut hinten),
        Some(k) => eigene.push(k.to_owned()),
        None => {}
    }
    for z in zeilen {
        if let Some(k) = rest(z.trim_start()).filter(|_| z.trim_start().starts_with('#')) {
            eigene.push(k.to_owned());
        }
    }
    (hinten, eigene)
}

impl Zerlegt {
    fn leer(einzug: &str) -> Self {
        Self {
            einzug: einzug.to_owned(),
            zeilen: Vec::new(),
            uebrige: Vec::new(),
        }
    }

    /// Zerlegt den Text eines Blocks (von `{` bis `}`).
    fn aus(text: &str) -> Self {
        let mut zerlegt = Self::leer(einzug(text));
        let Some(ort) = erster_anhang(text) else {
            return zerlegt;
        };
        for paar in &ort.anhang.block.paare {
            let eigen = text
                .get(paar.spanne.von..paar.spanne.bis)
                .unwrap_or_default();
            let Wert::Liste(objekte) = &paar.wert else {
                if paar.schluessel != SYMBOL {
                    zerlegt.uebrige.push(eigen.trim().to_owned());
                }
                continue;
            };
            if paar.schluessel != SYMBOL {
                zerlegt.uebrige.push(eigen.trim().to_owned());
                continue;
            }
            let mut ab = eigen
                .find('[')
                .map_or(paar.spanne.von, |i| paar.spanne.von + i + 1);
            for objekt in objekte {
                let luecke = text.get(ab..objekt.spanne.von).unwrap_or_default();
                let (hinten, eigene) = kommentare(luecke, !zerlegt.zeilen.is_empty());
                if !hinten.is_empty()
                    && let Some(letzte) = zerlegt.zeilen.last_mut()
                    && letzte.kommentar.is_empty()
                {
                    letzte.kommentar = hinten;
                }
                for k in eigene {
                    zerlegt.zeilen.push(Zeile {
                        form: None,
                        text: k,
                        kommentar: String::new(),
                    });
                }
                let objekt_text = text
                    .get(objekt.spanne.von..objekt.spanne.bis)
                    .unwrap_or_default();
                zerlegt.zeilen.push(Zeile {
                    form: lies_form(objekt, objekt_text).ok(),
                    text: objekt_text.to_owned(),
                    kommentar: String::new(),
                });
                ab = objekt.spanne.bis;
            }
            let luecke = text.get(ab..paar.spanne.bis).unwrap_or_default();
            let (hinten, eigene) = kommentare(luecke, !zerlegt.zeilen.is_empty());
            if !hinten.is_empty()
                && let Some(letzte) = zerlegt.zeilen.last_mut()
                && letzte.kommentar.is_empty()
            {
                letzte.kommentar = hinten;
            }
            for k in eigene {
                zerlegt.zeilen.push(Zeile {
                    form: None,
                    text: k,
                    kommentar: String::new(),
                });
            }
        }
        zerlegt
    }

    /// Ob der Block nichts mehr trägt.
    fn ist_leer(&self) -> bool {
        self.zeilen.is_empty() && self.uebrige.is_empty()
    }

    /// Platz (in `zeilen`) der Form mit dieser Nummer.
    fn form(&self, nummer: usize) -> Result<usize, Aenderungsfehler> {
        self.zeilen
            .iter()
            .enumerate()
            .filter(|(_, z)| z.form.is_some())
            .nth(nummer)
            .map(|(i, _)| i)
            .ok_or(Aenderungsfehler::KeineForm { nummer })
    }

    /// Der Block als Text, mit Zeilenende am Schluss.
    fn text(&self, zeilenende: &str) -> String {
        let tiefe = format!("{}{EINRUECKUNG}", self.einzug);
        let mut aus = format!("{}{{{zeilenende}", self.einzug);
        let abgesetzt = self.zeilen.len() > 1
            || self
                .zeilen
                .iter()
                .any(|z| z.form.is_none() || !z.kommentar.is_empty());
        if !self.zeilen.is_empty() {
            if abgesetzt {
                let _ = write!(aus, "{tiefe}{SYMBOL}: [{zeilenende}");
                for zeile in &self.zeilen {
                    aus.push_str(&tiefe);
                    aus.push_str(EINRUECKUNG);
                    aus.push_str(&zeile.text);
                    if !zeile.kommentar.is_empty() {
                        aus.push_str("  ");
                        aus.push_str(&zeile.kommentar);
                    }
                    aus.push_str(zeilenende);
                }
                let _ = write!(aus, "{tiefe}]{zeilenende}");
            } else if let Some(zeile) = self.zeilen.first() {
                let _ = write!(aus, "{tiefe}{SYMBOL}: [{}]{zeilenende}", zeile.text);
            }
        }
        for uebriges in &self.uebrige {
            let _ = write!(aus, "{tiefe}{uebriges}{zeilenende}");
        }
        let _ = write!(aus, "{}}}{zeilenende}", self.einzug);
        aus
    }
}

/// Der Text einer `port`-Zeile mit `pin` (oder ohne, bei `None`).
fn mit_pin(alt: &str, ort: Option<Feldpunkt>) -> String {
    let paar = ort.map(|o| format!("{PIN}: {o}"));
    let Some(gefunden) = erster_anhang(alt) else {
        let Some(paar) = paar else {
            return alt.to_owned();
        };
        // Hinter den Kopf, vor den Kommentar.
        let zeile_ende = alt.find('\n').unwrap_or(alt.len());
        let erste = alt.get(..zeile_ende).unwrap_or_default();
        let kopf_bis = ohne_kommentar(erste.trim_end_matches('\r'))
            .trim_end()
            .len();
        return format!(
            "{}  {{{paar}}}{}",
            alt.get(..kopf_bis).unwrap_or_default(),
            alt.get(kopf_bis..).unwrap_or_default()
        );
    };
    let block_von = alt
        .get(gefunden.von..gefunden.bis)
        .and_then(|a| a.find('{'))
        .map(|i| gefunden.von + i);
    let vorhanden = gefunden
        .anhang
        .block
        .paare
        .iter()
        .find(|p| p.schluessel == PIN);
    match (paar, vorhanden, block_von) {
        (Some(paar), Some(p), _) => format!(
            "{}{paar}{}",
            alt.get(..p.spanne.von).unwrap_or_default(),
            alt.get(p.spanne.bis..).unwrap_or_default()
        ),
        (Some(paar), None, Some(von)) => {
            // Vor die schließende Klammer, hinter die anderen Paare.
            let schliesst = gefunden.bis.saturating_sub(1);
            let innen = alt.get(von + 1..schliesst).unwrap_or_default();
            let trenner = if innen.trim().is_empty() { "" } else { "; " };
            let davor = alt.get(..schliesst).unwrap_or_default().trim_end();
            format!(
                "{davor}{trenner}{paar}{}",
                alt.get(schliesst..).unwrap_or_default()
            )
        }
        (Some(paar), None, None) => format!(
            "{} {{{paar}}}{}",
            alt.get(..gefunden.bis).unwrap_or_default(),
            alt.get(gefunden.bis..).unwrap_or_default()
        ),
        (None, Some(p), Some(von)) => {
            let allein = gefunden.anhang.block.paare.len() == 1;
            if allein {
                // Der ganze Block geht, samt Leerraum davor.
                let davor = alt.get(..von).unwrap_or_default().trim_end();
                format!("{davor}{}", alt.get(gefunden.bis..).unwrap_or_default())
            } else {
                let vor = alt.get(..p.spanne.von).unwrap_or_default();
                let nach = alt.get(p.spanne.bis..).unwrap_or_default();
                let nach = nach.trim_start_matches([' ', '\t']);
                if let Some(rest) = nach.strip_prefix(';') {
                    format!("{vor}{}", rest.trim_start_matches([' ', '\t']))
                } else {
                    let vor = vor.trim_end_matches([' ', '\t']);
                    let vor = vor.strip_suffix(';').unwrap_or(vor).trim_end();
                    format!("{vor}{nach}")
                }
            }
        }
        (None, _, _) => alt.to_owned(),
    }
}

/// Der Text einer Zeile ohne `pin`: für eine Größe, die kein Anschluss mehr ist.
pub(super) fn ohne_pin(alt: &str) -> String {
    mit_pin(alt, None)
}

impl Quelltext {
    /// Platz des Blocks des Bausteins `component` (gefaltet); der erste, wenn es fälschlich
    /// mehrere gibt.
    pub(super) fn symbolplatz(&self, baustein: &str) -> Option<usize> {
        self.stuecke.iter().position(|s| {
            s.schluessel().is_some_and(|k| {
                k.art == Elementart::Symbol && k.baustein.as_deref() == Some(baustein)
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

    /// Setzt `pin` der `port`-Zeile an `platz` (`None` entfernt ihn).
    fn setze_pin(&mut self, platz: usize, ort: Option<Feldpunkt>) {
        if let Some(stueck) = self.stuecke.get_mut(platz) {
            let neu = mit_pin(&stueck.text, ort);
            stueck.text = neu;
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
        let mut zerlegt = platz
            .and_then(|p| self.stuecke.get(p))
            .map_or_else(|| Zerlegt::leer(EINRUECKUNG), |s| Zerlegt::aus(&s.text));
        let ergebnis = aendere(&mut zerlegt)?;
        let leer = zerlegt.ist_leer();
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
                if let Some(stueck) = self.stuecke.get_mut(p) {
                    stueck.text = zerlegt.text(zeilenende);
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
                            art: Elementart::Symbol,
                            name: String::new(),
                            baustein: Some(name),
                        }),
                        text: zerlegt.text(zeilenende),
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
        self.aendere_symbol(baustein, |zerlegt| {
            zerlegt.zeilen = formen.iter().map(Zeile::form).collect();
            Ok(())
        })?;
        let ports: Vec<(usize, String)> = self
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
            self.setze_pin(platz, ort);
        }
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
            let formen = zerlegt.zeilen.iter().filter(|z| z.form.is_some()).count();
            let stelle = zerlegt
                .zeilen
                .iter()
                .rposition(|z| z.form.is_some())
                .map_or(zerlegt.zeilen.len(), |i| i + 1);
            zerlegt.zeilen.insert(stelle, Zeile::form(form));
            Ok(formen)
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
            if let Some(zeile) = zerlegt.zeilen.get_mut(platz) {
                zeile.form = Some(form.clone());
                zeile.text = form.to_string();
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
            zerlegt.zeilen.remove(platz);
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
            let plaetze: Vec<usize> = zerlegt
                .zeilen
                .iter()
                .enumerate()
                .filter(|(_, z)| z.form.is_some())
                .map(|(i, _)| i)
                .collect();
            let letzte = plaetze.len().saturating_sub(1);
            let ziel = match wohin {
                Reihung::NachVorn => (nummer + 1).min(letzte),
                Reihung::NachHinten => nummer.saturating_sub(1),
                Reihung::GanzNachVorn => letzte,
                Reihung::GanzNachHinten => 0,
            };
            // Die Form wandert Schritt für Schritt: Jeder Schritt tauscht zwei Einträge.
            let mut hier = nummer;
            while hier != ziel {
                let naechste = if hier < ziel { hier + 1 } else { hier - 1 };
                if let (Some(a), Some(b)) = (plaetze.get(hier), plaetze.get(naechste)) {
                    zerlegt.zeilen.swap(*a, *b);
                }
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
            let mut plaetze = nummern
                .iter()
                .map(|n| zerlegt.form(*n).map(|p| (*n, p)))
                .collect::<Result<Vec<_>, _>>()?;
            plaetze.sort_unstable();
            plaetze.dedup();
            let mut neue = Vec::with_capacity(plaetze.len());
            for (nummer, platz) in plaetze {
                let Some(Zeile {
                    form: Some(form), ..
                }) = zerlegt.zeilen.get(platz)
                else {
                    return Err(Aenderungsfehler::KeineForm { nummer });
                };
                let form = form
                    .verschoben(dx, dy)
                    .ok_or(Aenderungsfehler::AusserhalbFeld { nummer })?;
                neue.push((platz, form));
            }
            for (platz, form) in neue {
                if let Some(zeile) = zerlegt.zeilen.get_mut(platz) {
                    zeile.text = form.to_string();
                    zeile.form = Some(form);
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
            (Some(platz), ort) => self.setze_pin(platz, ort),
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
