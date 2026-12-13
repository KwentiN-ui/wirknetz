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
        let text = stueck.text.clone();
        let zeile = text.lines().next().unwrap_or_default();
        let inhalt = ohne_kommentar(zeile);
        let (_, rest) = erstes_wort(inhalt);
        let name = super::kopfname_stueck(Elementart::Groesse, rest);
        let formel =
            formel_der_groessenzeile(rest).ok_or_else(|| Aenderungsfehler::NichtUmwandelbar {
                name: name.to_owned(),
            })?;
        // Von `=` bis vor die Beschreibung (oder das Ende des Inhalts) samt Leerraum davor.
        let ab = |s: &str| s.as_ptr().addr() - text.as_ptr().addr();
        let ende = ab(formel) + formel.len();
        let gleich = text
            .get(..ab(formel))
            .and_then(|t| t.rfind('='))
            .unwrap_or(0);
        let von = text.get(..gleich).map_or(gleich, |t| t.trim_end().len());
        let hinten = text.get(ende..).unwrap_or_default();
        let mut groesse = format!("{}{}", text.get(..von).unwrap_or_default(), {
            if hinten.trim_start().starts_with('"') {
                format!(" {}", hinten.trim_start())
            } else {
                hinten.to_owned()
            }
        });
        if groesse.ends_with('\n') {
            groesse.pop();
            if groesse.ends_with('\r') {
                groesse.pop();
            }
        }
        let block = format!("{}block {name}: {name} = {formel}", einzug(zeile));
        let mut neu = self.clone();
        neu.ersetze(platz, &groesse)?;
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
        let groesse = self.stuecke.get(groesse_platz.0).ok_or_else(nicht)?;
        let gzeile = groesse.text.lines().next().unwrap_or_default();
        let ginhalt = ohne_kommentar(gzeile);
        let (gwort, grest) = erstes_wort(ginhalt);
        if gwort == "domain" || formel_der_groessenzeile(grest).is_some() {
            return Err(nicht());
        }
        // ` = Formel` vor die Beschreibung, sonst ans Ende des Inhalts.
        let ab = |s: &str| s.as_ptr().addr() - gzeile.as_ptr().addr();
        let stelle = ginhalt
            .find('"')
            .map_or(ab(ginhalt) + ginhalt.trim_end().len(), |i| {
                ab(ginhalt) + ginhalt.get(..i).map_or(i, |t| t.trim_end().len())
            });
        let mut neue_zeile = gzeile.to_owned();
        let einschub = format!(" = {rechts}");
        neue_zeile.insert_str(stelle, &einschub);
        let mut neu = self.clone();
        // Erst den Block entfernen, sonst gäbe es ihn zweimal.
        let (erst, dann) = (platz, groesse_platz);
        neu.entferne(erst)?;
        let dann = if dann.0 > erst.0 {
            neu.finde(Elementart::Groesse, &name, schluessel.baustein.as_deref())
                .ok_or_else(nicht)?
        } else {
            dann
        };
        neu.ersetze(dann, neue_zeile.trim_end_matches(['\r', '\n']))?;
        *self = neu;
        Ok(())
    }
}
