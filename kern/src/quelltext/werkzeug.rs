//! Befehle an einem Werkzeugabschnitt ([`crate::werkzeug`]): Punkte setzen (nach dem Ziehen),
//! Zeilen einfügen und entfernen, den Wert einer Bedingung setzen (eine Bemaßung an eine
//! Größe binden). Jeder Befehl ändert nur die betroffenen Zeilen; alle anderen bleiben
//! zeichengenau. Kein Lesen des Modells.
//!
//! Zeilen des Abschnitts zählen ab 0 ohne Kopf, `end`, Leer- und Kommentarzeilen; das ist
//! für einen fehlerfreien Abschnitt die Zählung von [`crate::werkzeug::Skizzenpunkt::zeile`],
//! [`crate::werkzeug::Skizzenelement::zeile`] und [`crate::werkzeug::Bedingung::zeile`].

use super::{Aenderungsfehler, Elementart, Platz, Quelltext};
use crate::ausdruck::gefaltet;
use crate::lesen::{erstes_wort, ohne_kommentar};
use crate::werkzeug::Werkzeugart;
use crate::werkzeug::bedingung::Bedingungsart;

/// Eine Inhaltszeile des Abschnitts: Anfang und Ende (Bytes, ohne Zeilenende) im Text.
#[derive(Debug, Clone, Copy)]
struct Inhalt {
    von: usize,
    bis: usize,
}

/// Die Inhaltszeilen eines Werkzeugtexts und der Anfang der Zeile `end` (oder das Textende).
fn inhalt(text: &str) -> (Vec<Inhalt>, usize) {
    let mut zeilen = Vec::new();
    let mut anfang = 0;
    let mut erste = true;
    for zeile in text.split_inclusive('\n') {
        let von = anfang;
        anfang += zeile.len();
        if erste {
            erste = false;
            continue;
        }
        let ohne = ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim();
        if ohne == "end" {
            return (zeilen, von);
        }
        if ohne.is_empty() {
            continue;
        }
        let bis = von + zeile.trim_end_matches(['\n', '\r']).len();
        zeilen.push(Inhalt { von, bis });
    }
    (zeilen, text.len())
}

/// Eine Zahl für die Zeichenlage: auf 1e-6 der Einheit gerundet, ohne überflüssige Stellen.
fn lagezahl(x: f64) -> String {
    let gerundet = (x * 1e6).round() / 1e6;
    let gerundet = if gerundet == 0.0 { 0.0 } else { gerundet };
    format!("{gerundet}")
}

/// Welche Gruppe eine Zeile bildet: Punkte, Elemente, Wege, Bedingungen.
fn gruppe(wort: &str) -> u8 {
    match wort {
        "point" => 0,
        "line" | "arc" | "circle" | "construction" => 1,
        "path" | "note" => 2,
        _ => 3,
    }
}

impl Quelltext {
    /// Platz, Text und Art des Werkzeugs `werkzeug`.
    fn werkzeugtext(
        &self,
        werkzeug: &str,
    ) -> Result<(Platz, String, Werkzeugart), Aenderungsfehler> {
        let unbekannt = || Aenderungsfehler::UnbekannterName {
            name: werkzeug.trim().to_owned(),
        };
        let platz = self
            .finde(Elementart::Werkzeug, werkzeug, None)
            .ok_or_else(unbekannt)?;
        let text = self
            .stuecke
            .get(platz.0)
            .map(|s| s.text.clone())
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let art = Werkzeugart::von(erstes_wort(text.trim_start()).0).ok_or_else(unbekannt)?;
        Ok((platz, text, art))
    }

    /// Legt eine Kopie des Werkzeugs `werkzeug` an, direkt hinter dem Original, unter dem
    /// ersten freien Namen nach `werkzeug` (`Profil2`) und gibt diesen Namen zurück.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`], wenn es das Werkzeug nicht gibt; sonst was das
    /// Einfügen ablehnt. Der Quelltext ist dann unverändert.
    pub fn kopiere_werkzeug(&mut self, werkzeug: &str) -> Result<String, Aenderungsfehler> {
        let (platz, text, _) = self.werkzeugtext(werkzeug)?;
        let alt = werkzeug.trim();
        let name = self
            .freier_name(None, Elementart::Werkzeug, alt)
            .unwrap_or_else(|| format!("{alt}2"));
        let (wort, rest) = erstes_wort(text.trim_start());
        let (_, nach_name) = erstes_wort(rest);
        let mut kopie = format!("{wort} {name} {}", nach_name.trim_start());
        if !kopie.ends_with('\n') {
            kopie.push('\n');
        }
        self.fuege_ein(super::Einfuegeort::Nach(platz), &kopie)?;
        Ok(name)
    }

    fn setze_werkzeugtext(&mut self, platz: Platz, text: String) {
        if let Some(stueck) = self.stuecke.get_mut(platz.0) {
            stueck.text = text;
        }
    }

    /// Setzt die Achseneinheiten im Kopf des Werkzeugs: `[x]` oder `[x, y]`. Beschreibung und
    /// Name bleiben. Ob die Skizze mit den neuen Einheiten noch lesbar ist, prüft erst das
    /// Lesen des Texts danach.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`], wenn es das Werkzeug nicht gibt, oder
    /// [`Aenderungsfehler::KeineWerkzeugzeile`], wenn sein Kopf keine Einheit in eckigen
    /// Klammern hat.
    pub fn setze_werkzeugeinheiten(
        &mut self,
        werkzeug: &str,
        x: &str,
        y: Option<&str>,
    ) -> Result<Platz, Aenderungsfehler> {
        let (platz, mut text, _) = self.werkzeugtext(werkzeug)?;
        let kopf_ende = text.find('\n').unwrap_or(text.len());
        let keine = || Aenderungsfehler::KeineWerkzeugzeile {
            werkzeug: werkzeug.trim().to_owned(),
            zeile: "[…]".to_owned(),
        };
        let kopf = text.get(..kopf_ende).ok_or_else(keine)?;
        let von = kopf.find('[').ok_or_else(keine)?;
        let bis = kopf
            .get(von..)
            .and_then(|r| r.find(']'))
            .ok_or_else(keine)?
            + von;
        let neu = match y {
            Some(y) => format!("[{}, {}]", x.trim(), y.trim()),
            None => format!("[{}]", x.trim()),
        };
        text.replace_range(von..=bis, &neu);
        self.setze_werkzeugtext(platz, text);
        Ok(platz)
    }

    /// Setzt die Zeichenlage der genannten Punkte einer Skizze (`(Name, y, z)` in der
    /// Einheit der Skizze, auf 1e-6 gerundet). Nur Zeilen, deren Zahlen sich ändern, werden
    /// geschrieben; Kommentar und Einrückung bleiben.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für die Skizze,
    /// [`Aenderungsfehler::KeineWerkzeugzeile`] für einen Punkt, den es nicht gibt. Der
    /// Quelltext ist dann unverändert.
    pub fn setze_skizzenpunkte(
        &mut self,
        skizze: &str,
        lagen: &[(&str, f64, f64)],
    ) -> Result<Platz, Aenderungsfehler> {
        let (platz, mut text, _) = self.werkzeugtext(skizze)?;
        let (zeilen, _) = inhalt(&text);
        // Von hinten ersetzen, damit die vorderen Stellen gelten.
        let mut ersatz: Vec<(usize, usize, String)> = Vec::new();
        for &(name, y, z) in lagen {
            let gesucht = gefaltet(name.trim());
            let fund = zeilen.iter().find_map(|z| {
                let zeile = text.get(z.von..z.bis)?;
                let (wort, rest) = erstes_wort(zeile.trim_start());
                let (n, lage) = erstes_wort(rest);
                (wort == "point" && gefaltet(n) == gesucht).then_some((zeile, lage))
            });
            let Some((zeile, lage)) = fund else {
                return Err(Aenderungsfehler::KeineWerkzeugzeile {
                    werkzeug: skizze.trim().to_owned(),
                    zeile: name.trim().to_owned(),
                });
            };
            let lage = ohne_kommentar(lage).trim_end();
            let neu = format!("{}, {}", lagezahl(y), lagezahl(z));
            let gleich = lage
                .split_once(',')
                .and_then(|(a, b)| {
                    Some((a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?))
                })
                .is_some_and(|(a, b)| lagezahl(a) == lagezahl(y) && lagezahl(b) == lagezahl(z));
            if gleich {
                continue;
            }
            let von = lage.as_ptr().addr().saturating_sub(text.as_ptr().addr());
            let von = if lage.is_empty() {
                // Ohne Lage: hinter den Namen, mit einem Leerzeichen.
                ersatz.push((
                    zeile.as_ptr().addr().saturating_sub(text.as_ptr().addr())
                        + ohne_kommentar(zeile).trim_end().len(),
                    0,
                    format!(" {neu}"),
                ));
                continue;
            } else {
                von
            };
            ersatz.push((von, lage.len(), neu));
        }
        ersatz.sort_by_key(|e| std::cmp::Reverse(e.0));
        for (von, laenge, neu) in ersatz {
            if text.get(von..von + laenge).is_some() {
                text.replace_range(von..von + laenge, &neu);
            }
        }
        self.setze_werkzeugtext(platz, text);
        Ok(platz)
    }

    /// Fügt eine Zeile in das Werkzeug ein und gibt ihre Nummer (ab 0, wie oben gezählt)
    /// zurück. Punkte kommen hinter den letzten Punkt, Elemente hinter das letzte Element,
    /// Bedingungen vor `end`; die Einrückung ist die der ersten Zeile (sonst vier Leerzeichen).
    /// Die Zeile wird nicht gelesen, nur ihr erstes Wort geprüft.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für das Werkzeug,
    /// [`Aenderungsfehler::FremdeWerkzeugzeile`], wenn das erste Wort nicht zum Werkzeug
    /// gehört oder die Zeile mehrzeilig ist.
    pub fn fuege_werkzeugzeile_ein(
        &mut self,
        werkzeug: &str,
        zeile: &str,
    ) -> Result<usize, Aenderungsfehler> {
        let (platz, mut text, art) = self.werkzeugtext(werkzeug)?;
        let neu = zeile.trim();
        let wort = erstes_wort(neu).0;
        if neu.contains('\n') || !art.zeilenwoerter().contains(&wort) {
            return Err(Aenderungsfehler::FremdeWerkzeugzeile {
                werkzeug: werkzeug.trim().to_owned(),
                zeile: neu.to_owned(),
            });
        }
        let (zeilen, ende) = inhalt(&text);
        let einrueckung: String = zeilen
            .first()
            .and_then(|z| text.get(z.von..z.bis))
            .map_or_else(
                || "    ".to_owned(),
                |z| z.chars().take_while(|c| c.is_whitespace()).collect(),
            );
        let eigene = gruppe(wort);
        let wort_von =
            |z: &Inhalt| erstes_wort(text.get(z.von..z.bis).unwrap_or_default().trim_start()).0;
        // Hinter die letzte Zeile derselben oder einer früheren Gruppe.
        let nach = zeilen.iter().rposition(|z| gruppe(wort_von(z)) <= eigene);
        let (stelle, nummer) =
            if let Some((i, z)) = nach.and_then(|i| zeilen.get(i).map(|z| (i, z))) {
                let zeilenende = text
                    .get(z.bis..)
                    .map_or(0, |r| r.find('\n').map_or(r.len(), |n| n + 1));
                (z.bis + zeilenende, i + 1)
            } else {
                let nach_kopf = text.find('\n').map_or(text.len(), |n| n + 1);
                (nach_kopf.min(ende), 0)
            };
        let mut einfuegen = format!("{einrueckung}{neu}\n");
        if stelle == text.len() && !text.ends_with('\n') {
            einfuegen.insert(0, '\n');
        }
        text.insert_str(stelle, &einfuegen);
        self.setze_werkzeugtext(platz, text);
        Ok(nummer)
    }

    /// Entfernt die Zeile `nummer` des Werkzeugs (samt Zeilenende). Elemente und
    /// Bedingungen, die einen entfernten Punkt nennen, entfernt die Oberfläche vorher selbst.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`], [`Aenderungsfehler::KeineWerkzeugzeile`].
    pub fn entferne_werkzeugzeile(
        &mut self,
        werkzeug: &str,
        nummer: usize,
    ) -> Result<Platz, Aenderungsfehler> {
        let (platz, mut text, _) = self.werkzeugtext(werkzeug)?;
        let (zeilen, _) = inhalt(&text);
        let z = zeilen
            .get(nummer)
            .ok_or_else(|| Aenderungsfehler::KeineWerkzeugzeile {
                werkzeug: werkzeug.trim().to_owned(),
                zeile: nummer.to_string(),
            })?;
        let bis = text
            .get(z.bis..)
            .map_or(z.bis, |r| z.bis + r.find('\n').map_or(r.len(), |n| n + 1));
        text.replace_range(z.von..bis, "");
        self.setze_werkzeugtext(platz, text);
        Ok(platz)
    }

    /// Setzt den Wert der Bedingung in Zeile `nummer` (der Text rechts vom `=`), etwa eine
    /// Größe `b` oder eine Zahl mit Einheit `40[mm]`. Ohne `=` kommt ` = wert` dazu. Der
    /// Kommentar bleibt.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`], [`Aenderungsfehler::KeineWerkzeugzeile`],
    /// [`Aenderungsfehler::FremdeWerkzeugzeile`], wenn die Zeile keine Bedingung mit Wert ist
    /// oder `wert` leer ist.
    pub fn setze_bedingungswert(
        &mut self,
        werkzeug: &str,
        nummer: usize,
        wert: &str,
    ) -> Result<Platz, Aenderungsfehler> {
        let (platz, mut text, _) = self.werkzeugtext(werkzeug)?;
        let (zeilen, _) = inhalt(&text);
        let z = *zeilen
            .get(nummer)
            .ok_or_else(|| Aenderungsfehler::KeineWerkzeugzeile {
                werkzeug: werkzeug.trim().to_owned(),
                zeile: nummer.to_string(),
            })?;
        let zeile = text.get(z.von..z.bis).unwrap_or_default();
        let ohne = ohne_kommentar(zeile).trim_end();
        let art = Bedingungsart::von(erstes_wort(ohne.trim_start()).0);
        let wert = wert.trim();
        if wert.is_empty() || art.is_none_or(|a| a.werte() == 0) {
            return Err(Aenderungsfehler::FremdeWerkzeugzeile {
                werkzeug: werkzeug.trim().to_owned(),
                zeile: zeile.trim().to_owned(),
            });
        }
        let (von, bis, neu) = match ohne.find('=') {
            Some(gleich) => (z.von + gleich, z.von + ohne.len(), format!("= {wert}")),
            None => (z.von + ohne.len(), z.von + ohne.len(), format!(" = {wert}")),
        };
        text.replace_range(von..bis, &neu);
        self.setze_werkzeugtext(platz, text);
        Ok(platz)
    }
}
