//! Platz und Metadaten eines Elements ändern ([`crate::metadaten`]).
//!
//! Jeder Befehl ersetzt in der Zeile des Elements nur den Anhang (`@ x, y {…}`); Nachbarzeilen
//! bleiben zeichengenau, und was der Anhang an Kommentaren trägt, bleibt. Ein Element ohne
//! Anhang bekommt ihn zwei Leerzeichen hinter die Zeile, vor den Kommentar. Ein Anhang, den
//! sich nicht ohne Verlust neu schreiben lässt, lehnen die Befehle ab
//! ([`Aenderungsfehler::AnhangUnlesbar`]). Die Befehle sind linear in der Länge des Stücks;
//! ein Befehl für mehrere Elemente ist ein Zug.

use super::{Aenderungsfehler, Elementart, Platz, Quelltext, Stueckart};
use crate::formatieren::EINRUECKUNG;
use crate::formatieren::anhang::{Bearbeitbar, als_text};
use crate::lesen::erstes_wort;
use crate::metadaten::{Platz as Bildplatz, Wert, ist_knoten, lies_anhang_genau, teile};

/// Die Schlüssel, die [`Quelltext::entferne_bildplaetze`] mit dem Platz entfernt.
const LAGE: [&str; 2] = ["rotate", "mirror"];

impl Quelltext {
    /// Setzt den Platz des Elements an `platz` im Bild seiner Ebene (`@ x, y`).
    ///
    /// # Errors
    /// [`Aenderungsfehler::KeinPlatz`], wenn dort kein Knoten im Bild steht;
    /// [`Aenderungsfehler::AnhangUnlesbar`]; sonst wie [`Quelltext::ersetze`].
    pub fn setze_bildplatz(
        &mut self,
        platz: Platz,
        ort: Bildplatz,
    ) -> Result<(), Aenderungsfehler> {
        self.aendere_anhang(platz, |a| a.setze_platz(Some(ort)))
    }

    /// Entfernt den Platz des Elements; Metadaten bleiben.
    ///
    /// # Errors
    /// Wie [`Quelltext::setze_bildplatz`].
    pub fn entferne_bildplatz(&mut self, platz: Platz) -> Result<(), Aenderungsfehler> {
        self.aendere_anhang(platz, |a| a.setze_platz(None))
    }

    /// Setzt den Schlüssel `schluessel` im Block des Elements auf `wert`, einen Wert im
    /// Format des Texts (`90`, `yes`, `-100, 0`, `[rect(1, 2, 3, 4)]`). Ein neuer Schlüssel
    /// kommt ans Ende des Blocks.
    ///
    /// # Errors
    /// Wie [`Quelltext::setze_bildplatz`]; [`Aenderungsfehler::AnhangUnlesbar`] auch, wenn
    /// `wert` kein Wert ist.
    pub fn setze_schluessel(
        &mut self,
        platz: Platz,
        schluessel: &str,
        wert: &str,
    ) -> Result<(), Aenderungsfehler> {
        let Some(wert) = lies_wert(schluessel, wert) else {
            return Err(Aenderungsfehler::AnhangUnlesbar { platz });
        };
        self.aendere_anhang(platz, |a| a.setze(schluessel, wert))
    }

    /// Entfernt den Schlüssel `schluessel` aus dem Block des Elements.
    ///
    /// # Errors
    /// Wie [`Quelltext::setze_bildplatz`].
    pub fn entferne_schluessel(
        &mut self,
        platz: Platz,
        schluessel: &str,
    ) -> Result<(), Aenderungsfehler> {
        self.aendere_anhang(platz, |a| a.entferne(schluessel))
    }

    /// Entfernt Plätze und Drehungen (`@`, `rotate`, `mirror`) aller Elemente einer Ebene:
    /// `None` ist die oberste Ebene der Datei, sonst der Baustein dieses Namens. Andere
    /// Metadaten bleiben. Ein Element mit unlesbarem Anhang bleibt, wie es ist.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterBaustein`] und [`Aenderungsfehler::InAndererDatei`];
    /// sonst wie [`Quelltext::ersetze`].
    pub fn entferne_bildplaetze(&mut self, ebene: Option<&str>) -> Result<(), Aenderungsfehler> {
        let gefaltet_name = self.ebene(ebene)?.map(|(name, _)| name);
        let plaetze: Vec<Platz> = self
            .stuecke
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let k = s.schluessel()?;
                (k.baustein == gefaltet_name
                    && !matches!(k.art, Elementart::Baustein | Elementart::Metadaten))
                .then_some(Platz(i))
            })
            .collect();
        let mut kopie = self.clone();
        for platz in plaetze {
            match kopie.aendere_anhang(platz, |a| {
                a.setze_platz(None);
                for schluessel in LAGE {
                    a.entferne(schluessel);
                }
            }) {
                Ok(())
                | Err(
                    Aenderungsfehler::KeinPlatz { .. } | Aenderungsfehler::AnhangUnlesbar { .. },
                ) => {}
                Err(f) => return Err(f),
            }
        }
        *self = kopie;
        Ok(())
    }

    /// Setzt die Plätze mehrerer Elemente auf einmal; scheitert eines, bleibt der Quelltext
    /// unverändert.
    ///
    /// # Errors
    /// Der erste Fehler wie bei [`Quelltext::setze_bildplatz`].
    pub fn setze_bildplaetze(
        &mut self,
        plaetze: &[(Platz, Bildplatz)],
    ) -> Result<(), Aenderungsfehler> {
        let mut kopie = self.clone();
        for (platz, ort) in plaetze {
            kopie.setze_bildplatz(*platz, *ort)?;
        }
        *self = kopie;
        Ok(())
    }

    /// Die Mitte der Plätze der Stücke `platzliste`, aufs Raster gerundet; `None`, wenn eines
    /// keinen Platz hat oder die Liste leer ist.
    pub(super) fn mitte_der_auswahl(
        &self,
        platzliste: &std::collections::BTreeSet<usize>,
    ) -> Option<Bildplatz> {
        let mut summe = (0_i64, 0_i64);
        for platz in platzliste {
            let text = &self.stuecke.get(*platz)?.text;
            let anhang = teile(text).into_iter().next()?.anhang?;
            let gelesen = lies_anhang_genau(anhang)?.platz?;
            summe = (summe.0 + gelesen.x, summe.1 + gelesen.y);
        }
        let n = i64::try_from(platzliste.len()).ok().filter(|n| *n > 0)?;
        Some(
            Bildplatz {
                x: (summe.0 + n / 2).div_euclid(n),
                y: (summe.1 + n / 2).div_euclid(n),
            }
            .gerastert(),
        )
    }

    /// Ändert den Anhang der Kopfzeile des Elements an `platz` mit `aendere`.
    fn aendere_anhang(
        &mut self,
        platz: Platz,
        aendere: impl FnOnce(&mut Bearbeitbar),
    ) -> Result<(), Aenderungsfehler> {
        let stueck = self
            .stuecke
            .get(platz.0)
            .filter(|s| matches!(s.art, Stueckart::Element(_)))
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let text = stueck.text.clone();
        let teil = teile(&text)
            .into_iter()
            .next()
            .filter(|t| !t.kopf.is_empty() && ist_knoten(erstes_wort(t.kopf).0))
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let mut bearbeitbar = match teil.anhang {
            Some(anhang) => {
                Bearbeitbar::lies(anhang).ok_or(Aenderungsfehler::AnhangUnlesbar { platz })?
            }
            None => Bearbeitbar::default(),
        };
        let vorher = bearbeitbar.schreibe();
        aendere(&mut bearbeitbar);
        let nachher = bearbeitbar.schreibe();
        if vorher == nachher {
            return Ok(());
        }
        let einzug = text.len() - text.trim_start_matches([' ', '\t']).len();
        let tiefe = einzug / EINRUECKUNG.len();
        let neu_anhang = als_text(&nachher, tiefe, self.zeilenende);
        let ende = teil
            .anhang
            .map_or(teil.kopf_ende, |a| teil.anhang_von + a.len());
        let mut neu = String::with_capacity(text.len() + neu_anhang.len());
        neu.push_str(text.get(..teil.kopf_ende).unwrap_or_default());
        if !neu_anhang.is_empty() {
            neu.push_str("  ");
            neu.push_str(&neu_anhang);
        }
        neu.push_str(text.get(ende..).unwrap_or_default());
        self.ersetze(platz, &neu)
    }
}

/// Liest einen Wert im Format des Texts.
pub(super) fn lies_wert(schluessel: &str, wert: &str) -> Option<Wert> {
    if schluessel.is_empty() || !schluessel.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let anhang = lies_anhang_genau(&format!("{{{schluessel}: {wert}}}"))?;
    match anhang.block.paare.as_slice() {
        [paar] if paar.schluessel == schluessel => Some(paar.wert.clone()),
        _ => None,
    }
}
