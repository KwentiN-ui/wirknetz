//! Die Kurzform `quantity A [m^2] = Formel` in einen Block umwandeln und zurück. Beide
//! Schreibweisen ergeben dasselbe Modell; nur die Zeilen der Größe und des Blocks ändern
//! sich, der Rest bleibt zeichengenau.

use super::{Aenderungsfehler, Einfuegeort, Elementart, Platz, Quelltext};
use crate::ausdruck::gefaltet;
use crate::lesen::{erstes_wort, formel_der_groessenzeile, ohne_kommentar};

/// Die Einrückung am Anfang einer Zeile.
fn einzug(zeile: &str) -> &str {
    let ende = zeile.len() - zeile.trim_start().len();
    zeile.get(..ende).unwrap_or_default()
}

impl Quelltext {
    /// Die Formel der Kurzform in der Zeile der Größe an `platz`, wie sie dasteht (ohne
    /// `=`); `None` ohne Formel oder wenn dort keine Größe steht.
    #[must_use]
    pub fn groessenformel(&self, platz: Platz) -> Option<&str> {
        let stueck = self
            .stuecke
            .get(platz.0)
            .filter(|s| s.schluessel().is_some_and(|k| k.art == Elementart::Groesse))?;
        let (wort, rest) = erstes_wort(ohne_kommentar(stueck.text.lines().next()?));
        (wort != "domain")
            .then(|| formel_der_groessenzeile(rest))
            .flatten()
    }

    /// Setzt die Formel der Kurzform in der Zeile der Größe an `platz`
    /// (`quantity A [m^2] = Formel "…"`), ersetzt sie oder nimmt sie weg (`None` oder
    /// leer). Alles andere in der Zeile bleibt zeichengenau; eine neue Formel steht vor
    /// der Beschreibung, sonst am Ende des Inhalts.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort keine Größe steht (eine Laufgröße hat
    /// keine Formel); sonst wie [`Quelltext::ersetze`]: etwa eine unlesbare Formel oder
    /// ein Block gleichen Namens. Der Quelltext bleibt dann unverändert.
    pub fn setze_groessenformel(
        &mut self,
        platz: Platz,
        formel: Option<&str>,
    ) -> Result<(), Aenderungsfehler> {
        let stueck = self
            .stuecke
            .get(platz.0)
            .filter(|s| s.schluessel().is_some_and(|k| k.art == Elementart::Groesse))
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let zeile = stueck.text.lines().next().unwrap_or_default();
        let inhalt = ohne_kommentar(zeile);
        let (wort, rest) = erstes_wort(inhalt);
        if wort == "domain" {
            return Err(Aenderungsfehler::KeinPlatz { platz });
        }
        let ab = |s: &str| s.as_ptr().addr() - zeile.as_ptr().addr();
        let formel = formel.map(str::trim).filter(|f| !f.is_empty());
        let mut neu = zeile.to_owned();
        if let Some(alt) = formel_der_groessenzeile(rest) {
            // Von `=` (samt Leerraum davor) bis hinter die alte Formel.
            let gleich = zeile.get(..ab(alt)).and_then(|t| t.rfind('=')).unwrap_or(0);
            let von = zeile.get(..gleich).map_or(gleich, |t| t.trim_end().len());
            let mut bis = ab(alt) + alt.len();
            let ersatz = match formel {
                Some(f) => format!(" = {f}"),
                None => {
                    // Ohne Formel trennt ein Leerzeichen vom Rest der Zeile.
                    let danach = zeile.get(bis..).unwrap_or_default();
                    bis += danach.len() - danach.trim_start().len();
                    if danach.trim().is_empty() { "" } else { " " }.to_owned()
                }
            };
            neu.replace_range(von..bis, &ersatz);
        } else if let Some(f) = formel {
            let stelle = inhalt.find('"').map_or_else(
                || ab(inhalt) + inhalt.trim_end().len(),
                |i| ab(inhalt) + inhalt.get(..i).map_or(i, |t| t.trim_end().len()),
            );
            neu.insert_str(stelle, &format!(" = {f}"));
        } else {
            return Ok(());
        }
        self.ersetze(platz, &neu)
    }

    /// Macht aus der Größe an `platz` mit Formel (`quantity A [m^2] = pi*d^2/4`) die Größe
    /// ohne Formel und direkt dahinter den Block `block A: A = pi*d^2/4`.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort keine Größe steht;
    /// [`Aenderungsfehler::NichtUmwandelbar`], wenn ihre Zeile keine Formel trägt; sonst
    /// wie [`Quelltext::ersetze`]. Der Quelltext bleibt dann unverändert.
    pub fn formel_als_block(&mut self, platz: Platz) -> Result<(), Aenderungsfehler> {
        let stueck = self
            .stuecke
            .get(platz.0)
            .filter(|s| s.schluessel().is_some_and(|k| k.art == Elementart::Groesse))
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let zeile = stueck.text.lines().next().unwrap_or_default();
        let (_, rest) = erstes_wort(ohne_kommentar(zeile));
        let name = super::kopfname_stueck(Elementart::Groesse, rest);
        let formel =
            self.groessenformel(platz)
                .ok_or_else(|| Aenderungsfehler::NichtUmwandelbar {
                    name: name.to_owned(),
                })?;
        let block = format!("{}block {name}: {name} = {formel}", einzug(zeile));
        let mut neu = self.clone();
        neu.setze_groessenformel(platz, None)?;
        neu.fuege_ein(Einfuegeort::Nach(platz), &block)?;
        *self = neu;
        Ok(())
    }

    /// Macht aus dem Block an `platz` der Form `block A: A = Formel`, wenn `A` eine Größe
    /// derselben Ebene ohne Formel ist, die Kurzform `quantity A [...] = Formel` in der
    /// Zeile der Größe; der Block (mit seiner Zeile in `layout`) geht weg.
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort kein Block steht;
    /// [`Aenderungsfehler::NichtUmwandelbar`], wenn er nicht diese Form hat oder die Größe
    /// fehlt oder schon eine Formel trägt; sonst wie [`Quelltext::ersetze`]. Der Quelltext
    /// bleibt dann unverändert.
    pub fn block_als_formel(&mut self, platz: Platz) -> Result<(), Aenderungsfehler> {
        let stueck = self
            .stuecke
            .get(platz.0)
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let schluessel = stueck
            .schluessel()
            .filter(|k| k.art == Elementart::Block)
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?
            .clone();
        let zeile = stueck.text.lines().next().unwrap_or_default();
        let (wort, rest) = erstes_wort(ohne_kommentar(zeile));
        let name = super::kopfname_stueck(Elementart::Block, rest).to_owned();
        let nicht = || Aenderungsfehler::NichtUmwandelbar { name: name.clone() };
        if wort != "block" || stueck.text.lines().count() != 1 {
            return Err(nicht());
        }
        let (_, inhalt) = rest.split_once(':').ok_or_else(nicht)?;
        // Nur eine Gleichung, deren linke Seite genau der Name ist.
        let (links, rechts) = inhalt.split_once('=').ok_or_else(nicht)?;
        let ist_gleichung = !inhalt.contains("<=") && !inhalt.contains(">=");
        if !ist_gleichung || gefaltet(links.trim()) != gefaltet(name.trim()) {
            return Err(nicht());
        }
        let rechts = rechts.trim();
        let groesse_platz = self
            .finde(Elementart::Groesse, &name, schluessel.baustein.as_deref())
            .ok_or_else(nicht)?;
        if self.groessenformel(groesse_platz).is_some()
            || self
                .stuecke
                .get(groesse_platz.0)
                .is_some_and(|g| erstes_wort(&g.text).0 == "domain")
        {
            return Err(nicht());
        }
        let mut neu = self.clone();
        // Erst den Block entfernen, sonst gäbe es ihn zweimal.
        neu.entferne(platz)?;
        let dann = neu
            .finde(Elementart::Groesse, &name, schluessel.baustein.as_deref())
            .ok_or_else(nicht)?;
        neu.setze_groessenformel(dann, Some(rechts))?;
        *self = neu;
        Ok(())
    }
}
