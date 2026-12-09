//! Das Symbol eines Bausteins ändern: der Abschnitt `symbol` ([`crate::symbol`]).
//!
//! [`Quelltext::setze_symbol`] ersetzt den ganzen Abschnitt in einem Zug; die übrigen
//! Befehle ändern einzelne Zeilen und lassen alles andere in der Datei zeichengenau. Eine
//! Form nennt man über ihre Nummer: die wievielte lesbare Form des Abschnitts sie ist, ab
//! 0, wie in [`crate::symbol::Symbol::formen`]. Die Befehle lesen kein Modell und sind
//! linear in der Länge des Texts. Zahlen außerhalb des Felds lassen sich nicht übergeben:
//! [`crate::symbol::Feldwert`] und [`crate::symbol::Feldmass`] gibt es nur im Feld.

use super::{Aenderungsfehler, Elementart, Platz, Quelltext, Schluessel, Stueck, Stueckart};
use crate::ausdruck::gefaltet;
use crate::formatieren::EINRUECKUNG;
use crate::lesen::{erstes_wort, normalform, ohne_kommentar};
use crate::symbol::{ANSCHLUSS, Feldpunkt, Form, SYMBOL, Symbolzeile, lies_symbolzeile};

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

/// Was eine Zeile im Inneren des Abschnitts ist.
enum Zeilenart {
    /// Eine lesbare Form.
    Form(Form),
    /// Der Platz eines Anschlusses, Name gefaltet.
    Platz(String),
    /// Kommentar, Leerzeile oder eine Zeile, die sich nicht lesen lässt.
    Anderes,
}

/// Der Abschnitt, in Zeilen zerlegt.
struct Zerlegt<'a> {
    kopf: &'a str,
    /// Die Zeilen zwischen Kopf und `ende`, mit Zeilenende.
    zeilen: Vec<(Zeilenart, String)>,
    /// `ende` und was im Stück danach steht; leer, wenn es fehlt.
    ende: &'a str,
}

fn einzug(zeile: &str) -> &str {
    let inhalt = zeile.trim_start_matches([' ', '\t']);
    zeile.get(..zeile.len() - inhalt.len()).unwrap_or_default()
}

/// Inhalt einer Zeile ohne Kommentar, Zeilenende und Leerraum am Rand.
fn inhalt(zeile: &str) -> &str {
    ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim()
}

fn zerlege(text: &str) -> Zerlegt<'_> {
    let mut zeilen = Vec::new();
    let mut kopf = "";
    let mut ende = "";
    for (i, zeile) in text.split_inclusive('\n').enumerate() {
        if i == 0 {
            kopf = zeile;
            continue;
        }
        let inhalt = inhalt(zeile);
        if normalform(erstes_wort(inhalt).0) == "ende" {
            let von = zeile.as_ptr().addr().saturating_sub(text.as_ptr().addr());
            ende = text.get(von..).unwrap_or_default();
            break;
        }
        let art = match lies_symbolzeile(inhalt) {
            Ok(Symbolzeile::Form(form)) if !inhalt.is_empty() => Zeilenart::Form(form),
            Ok(Symbolzeile::Platz { name, .. }) => Zeilenart::Platz(gefaltet(name).into_owned()),
            Ok(Symbolzeile::Form(_)) | Err(_) => Zeilenart::Anderes,
        };
        zeilen.push((art, zeile.to_owned()));
    }
    Zerlegt { kopf, zeilen, ende }
}

impl Zerlegt<'_> {
    /// Die Einrückung der Zeilen im Abschnitt.
    fn tiefe(&self) -> String {
        self.zeilen
            .iter()
            .find(|(art, _)| !matches!(art, Zeilenart::Anderes))
            .map_or_else(
                || format!("{}{EINRUECKUNG}", einzug(self.kopf)),
                |(_, zeile)| einzug(zeile).to_owned(),
            )
    }

    /// Die Spalte (in Zeichen hinter der Einrückung), in der bei den Zeilen dieser Art
    /// der Rest hinter dem Kopf beginnt; 0 ohne solche Zeile.
    fn spalte(&self, plaetze: bool) -> usize {
        self.zeilen
            .iter()
            .filter(|(art, _)| match art {
                Zeilenart::Form(_) => !plaetze,
                Zeilenart::Platz(_) => plaetze,
                Zeilenart::Anderes => false,
            })
            .map(|(_, zeile)| {
                let inhalt = zeile.trim_start_matches([' ', '\t']);
                let kopf = if plaetze {
                    inhalt.split_once(':').map_or(0, |(vor, _)| vor.len() + 1)
                } else {
                    erstes_wort(inhalt).0.len()
                };
                let rest = inhalt.get(kopf..).unwrap_or_default();
                let luecke = rest.len() - rest.trim_start_matches(' ').len();
                inhalt
                    .get(..kopf + luecke)
                    .map_or(0, |vor| vor.chars().count())
            })
            .max()
            .unwrap_or(0)
    }

    /// Eine neue Zeile: Kopf, in der Spalte der Nachbarn der Rest, Kommentar der alten
    /// Zeile (wenn sie eine ersetzt).
    fn zeile(
        &self,
        kopf: &str,
        rest: &str,
        plaetze: bool,
        alt: Option<&str>,
        ende: &str,
    ) -> String {
        let tiefe = alt.map_or_else(|| self.tiefe(), |zeile| einzug(zeile).to_owned());
        let spalte = self.spalte(plaetze).max(kopf.chars().count() + 1);
        let mut neu = format!("{tiefe}{kopf}");
        for _ in kopf.chars().count()..spalte {
            neu.push(' ');
        }
        neu.push_str(rest);
        if let Some(alt) = alt {
            let roh = alt.trim_end_matches(['\n', '\r']);
            let kommentar = roh.get(ohne_kommentar(roh).len()..).unwrap_or_default();
            if !kommentar.is_empty() {
                neu.push_str("  ");
                neu.push_str(kommentar.trim_end());
            }
        }
        neu.push_str(ende);
        neu
    }

    fn formzeile(&self, form: &Form, alt: Option<&str>, ende: &str) -> String {
        self.zeile(form.wort(), &form.rest(), false, alt, ende)
    }

    /// Platz (in `zeilen`) der Form mit dieser Nummer.
    fn form(&self, nummer: usize) -> Result<usize, Aenderungsfehler> {
        self.zeilen
            .iter()
            .enumerate()
            .filter(|(_, (art, _))| matches!(art, Zeilenart::Form(_)))
            .nth(nummer)
            .map(|(i, _)| i)
            .ok_or(Aenderungsfehler::KeineForm { nummer })
    }

    /// Ob der Abschnitt nichts mehr trägt (auch keinen Kommentar).
    fn leer(&self) -> bool {
        self.zeilen.iter().all(|(_, zeile)| zeile.trim().is_empty())
    }

    fn text(&self, zeilenende: &str) -> String {
        let mut aus = String::from(self.kopf);
        if !aus.ends_with('\n') {
            aus.push_str(zeilenende);
        }
        for (_, zeile) in &self.zeilen {
            aus.push_str(zeile);
            if !zeile.ends_with('\n') {
                aus.push_str(zeilenende);
            }
        }
        if self.ende.is_empty() {
            aus.push_str(einzug(self.kopf));
            aus.push_str("ende");
            aus.push_str(zeilenende);
        } else {
            aus.push_str(self.ende);
        }
        aus
    }
}

impl Quelltext {
    /// Platz des Abschnitts `symbol` des Bausteins `baustein` (gefaltet); der erste, wenn
    /// es fälschlich mehrere gibt.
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

    /// Ob `name` (gefaltet) ein Anschluss des Bausteins `baustein` (gefaltet) ist.
    fn ist_anschluss(&self, baustein: &str, name: &str) -> bool {
        self.stuecke.iter().any(|s| {
            s.schluessel().is_some_and(|k| {
                k.art == Elementart::Groesse
                    && k.name == name
                    && k.baustein.as_deref() == Some(baustein)
            }) && erstes_wort(s.text.trim_start()).0 == ANSCHLUSS
        })
    }

    /// Wendet `aendere` auf den Abschnitt `symbol` des Bausteins an. Fehlt er, beginnt
    /// die Änderung mit einem leeren Abschnitt; bleibt nichts in ihm, geht er. Bei einem
    /// Fehler ist der Quelltext unverändert.
    fn aendere_symbol<T>(
        &mut self,
        baustein: &str,
        aendere: impl FnOnce(&mut Zerlegt<'_>, &str) -> Result<T, Aenderungsfehler>,
    ) -> Result<T, Aenderungsfehler> {
        let (name, kopf) = self.symbolbaustein(baustein)?;
        let zeilenende = self.zeilenende;
        let platz = self.symbolplatz(&name);
        let leer_abschnitt =
            format!("{EINRUECKUNG}{SYMBOL}{zeilenende}{EINRUECKUNG}ende{zeilenende}");
        let alt = platz
            .and_then(|p| self.stuecke.get(p))
            .map_or(leer_abschnitt.as_str(), |s| s.text.as_str());
        let mut zerlegt = zerlege(alt);
        let ergebnis = aendere(&mut zerlegt, zeilenende)?;
        let leer = zerlegt.leer();
        let text = zerlegt.text(zeilenende);
        match (platz, leer) {
            (Some(p), true) => {
                self.stuecke.remove(p);
            }
            (Some(p), false) => {
                if let Some(stueck) = self.stuecke.get_mut(p) {
                    stueck.text = text;
                }
            }
            (None, true) => {}
            (None, false) => {
                // Vor den Abschnitt `bild` des Bausteins, sonst vor sein `ende`.
                let ende = self.ende_von(kopf);
                let ist_ende = self
                    .stuecke
                    .get(ende)
                    .and_then(Stueck::schluessel)
                    .is_some_and(|k| k.art == Elementart::Ende);
                let stelle = self
                    .bildplatz(Some(&name))
                    .unwrap_or(if ist_ende { ende } else { ende + 1 })
                    .min(self.stuecke.len());
                if let Some(davor) = stelle.checked_sub(1).and_then(|i| self.stuecke.get_mut(i))
                    && !davor.text.ends_with('\n')
                {
                    davor.text.push_str(zeilenende);
                }
                self.stuecke.insert(
                    stelle,
                    Stueck {
                        art: Stueckart::Element(Schluessel {
                            art: Elementart::Symbol,
                            name: String::new(),
                            baustein: Some(name),
                        }),
                        text,
                    },
                );
            }
        }
        Ok(ergebnis)
    }

    /// Setzt das Symbol des Bausteins `baustein` in einem Zug: Der Abschnitt `symbol`
    /// trägt danach genau diese Formen in dieser Reihenfolge und diese Plätze von
    /// Anschlüssen (Name und Punkt), in Spalten wie der Formatierer sie schreibt.
    /// Kommentare und unlesbare Zeilen im alten Abschnitt gehen dabei verloren. Legt den
    /// Abschnitt an, wenn er fehlt (vor dem Abschnitt `bild`, sonst vor `ende`); mit
    /// leeren Listen wird er entfernt. Nennt die Liste einen Anschluss zweimal, gilt der
    /// letzte Platz. Platzhalter in Texten werden nicht geprüft: Einer ohne Größe ist ein
    /// Hinweis beim Lesen.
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
        let mut gesetzt: Vec<(String, &str, Feldpunkt)> = Vec::with_capacity(plaetze.len());
        for (anschluss, ort) in plaetze {
            let gefalteter = gefaltet(anschluss.trim()).into_owned();
            if !self.ist_anschluss(&name, &gefalteter) {
                return Err(Aenderungsfehler::KeinAnschluss {
                    name: (*anschluss).to_owned(),
                });
            }
            match gesetzt.iter_mut().find(|(g, _, _)| *g == gefalteter) {
                Some(eintrag) => eintrag.2 = *ort,
                None => gesetzt.push((gefalteter, anschluss.trim(), *ort)),
            }
        }
        self.aendere_symbol(baustein, |zerlegt, zeilenende| {
            zerlegt.zeilen.clear();
            let breite = formen.iter().map(|f| f.wort().len()).max().unwrap_or(0);
            let tiefe = format!("{}{EINRUECKUNG}", einzug(zerlegt.kopf));
            for form in formen {
                let zeile = format!(
                    "{tiefe}{:<breite$} {}{zeilenende}",
                    form.wort(),
                    form.rest()
                );
                zerlegt.zeilen.push((Zeilenart::Form(form.clone()), zeile));
            }
            let breite = gesetzt
                .iter()
                .map(|(_, n, _)| n.chars().count())
                .max()
                .unwrap_or(0)
                + ANSCHLUSS.len()
                + 2;
            for (gefalteter, geschrieben, ort) in &gesetzt {
                let kopf = format!("{ANSCHLUSS} {geschrieben}:");
                let mut zeile = format!("{tiefe}{kopf}");
                for _ in kopf.chars().count()..breite {
                    zeile.push(' ');
                }
                zeile.push(' ');
                zeile.push_str(&ort.to_string());
                zeile.push_str(zeilenende);
                zerlegt
                    .zeilen
                    .push((Zeilenart::Platz(gefalteter.clone()), zeile));
            }
            Ok(())
        })
    }

    /// Fügt dem Symbol des Bausteins eine Form an: hinter die letzte Form, sie liegt damit
    /// vorn. Legt den Abschnitt an, wenn er fehlt. Gibt die Nummer der neuen Form.
    ///
    /// # Errors
    /// [`Aenderungsfehler::InAndererDatei`], [`Aenderungsfehler::UnbekannterBaustein`].
    pub fn fuege_form_an(
        &mut self,
        baustein: &str,
        form: &Form,
    ) -> Result<usize, Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt, zeilenende| {
            let formen = zerlegt
                .zeilen
                .iter()
                .filter(|(art, _)| matches!(art, Zeilenart::Form(_)))
                .count();
            // Hinter die letzte Form; ohne Form vor den ersten Platz.
            let stelle = zerlegt
                .zeilen
                .iter()
                .rposition(|(art, _)| matches!(art, Zeilenart::Form(_)))
                .map(|i| i + 1)
                .or_else(|| {
                    zerlegt
                        .zeilen
                        .iter()
                        .position(|(art, _)| matches!(art, Zeilenart::Platz(_)))
                })
                .unwrap_or(zerlegt.zeilen.len());
            let zeile = zerlegt.formzeile(form, None, zeilenende);
            zerlegt
                .zeilen
                .insert(stelle, (Zeilenart::Form(form.clone()), zeile));
            Ok(formen)
        })
    }

    /// Ersetzt die Form mit dieser Nummer (ziehen, Größe ändern, Text ändern). Nur ihre
    /// Zeile ändert sich; ein Kommentar an ihrem Ende bleibt.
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
        self.aendere_symbol(baustein, |zerlegt, zeilenende| {
            let platz = zerlegt.form(nummer)?;
            let alt = zerlegt.zeilen.get(platz).map(|(_, z)| z.clone());
            let ende = match &alt {
                Some(alt) if alt.ends_with("\r\n") => "\r\n",
                Some(alt) if alt.ends_with('\n') => "\n",
                _ => zeilenende,
            };
            let zeile = zerlegt.formzeile(form, alt.as_deref(), ende);
            if let Some(eintrag) = zerlegt.zeilen.get_mut(platz) {
                *eintrag = (Zeilenart::Form(form.clone()), zeile);
            }
            Ok(())
        })
    }

    /// Entfernt die Form mit dieser Nummer. Bleibt nichts im Abschnitt, geht er.
    ///
    /// # Errors
    /// Wie [`Quelltext::ersetze_form`].
    pub fn entferne_form(&mut self, baustein: &str, nummer: usize) -> Result<(), Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt, _| {
            let platz = zerlegt.form(nummer)?;
            zerlegt.zeilen.remove(platz);
            Ok(())
        })
    }

    /// Rückt die Form mit dieser Nummer in der Zeichenfolge. Ihre Zeile tauscht den Platz
    /// mit den Zeilen anderer Formen; Kommentare und Plätze bleiben, wo sie sind. Gibt
    /// die neue Nummer der Form (dieselbe, wenn sie schon dort liegt).
    ///
    /// # Errors
    /// Wie [`Quelltext::ersetze_form`].
    pub fn reihe_form(
        &mut self,
        baustein: &str,
        nummer: usize,
        wohin: Reihung,
    ) -> Result<usize, Aenderungsfehler> {
        self.aendere_symbol(baustein, |zerlegt, _| {
            zerlegt.form(nummer)?;
            let plaetze: Vec<usize> = zerlegt
                .zeilen
                .iter()
                .enumerate()
                .filter(|(_, (art, _))| matches!(art, Zeilenart::Form(_)))
                .map(|(i, _)| i)
                .collect();
            let letzte = plaetze.len().saturating_sub(1);
            let ziel = match wohin {
                Reihung::NachVorn => (nummer + 1).min(letzte),
                Reihung::NachHinten => nummer.saturating_sub(1),
                Reihung::GanzNachVorn => letzte,
                Reihung::GanzNachHinten => 0,
            };
            // Die Form wandert Schritt für Schritt: Jeder Schritt tauscht zwei Formzeilen.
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

    /// Verschiebt die Formen mit diesen Nummern in einem Zug um `dx, dy`. Nur ihre Zeilen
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
        self.aendere_symbol(baustein, |zerlegt, zeilenende| {
            let mut plaetze = nummern
                .iter()
                .map(|n| zerlegt.form(*n).map(|p| (*n, p)))
                .collect::<Result<Vec<_>, _>>()?;
            plaetze.sort_unstable();
            plaetze.dedup();
            let mut neue = Vec::with_capacity(plaetze.len());
            for (nummer, platz) in plaetze {
                let Some((Zeilenart::Form(form), alt)) = zerlegt.zeilen.get(platz) else {
                    return Err(Aenderungsfehler::KeineForm { nummer });
                };
                let form = form
                    .verschoben(dx, dy)
                    .ok_or(Aenderungsfehler::AusserhalbFeld { nummer })?;
                let ende = if alt.ends_with("\r\n") {
                    "\r\n"
                } else if alt.ends_with('\n') {
                    "\n"
                } else {
                    zeilenende
                };
                let zeile = zerlegt.formzeile(&form, Some(alt), ende);
                neue.push((platz, form, zeile));
            }
            for (platz, form, zeile) in neue {
                if let Some(eintrag) = zerlegt.zeilen.get_mut(platz) {
                    *eintrag = (Zeilenart::Form(form), zeile);
                }
            }
            Ok(())
        })
    }

    /// Setzt den Platz des Anschlusses `anschluss` im Symbol des Bausteins oder entfernt
    /// ihn (`None`: Die Oberfläche verteilt ihn selbst). Ändert die Zeile des Anschlusses
    /// oder fügt sie vor `ende` an; legt den Abschnitt an, wenn er fehlt. Ein Platz, den
    /// es nicht gibt, lässt sich ohne Fehler entfernen.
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
        if ort.is_some() && !self.ist_anschluss(&name, &gefalteter) {
            return Err(Aenderungsfehler::KeinAnschluss {
                name: anschluss.to_owned(),
            });
        }
        self.aendere_symbol(baustein, |zerlegt, zeilenende| {
            let vorhanden = zerlegt
                .zeilen
                .iter()
                .position(|(art, _)| matches!(art, Zeilenart::Platz(n) if *n == gefalteter));
            let Some(ort) = ort else {
                zerlegt
                    .zeilen
                    .retain(|(art, _)| !matches!(art, Zeilenart::Platz(n) if *n == gefalteter));
                return Ok(());
            };
            let kopf = format!("{ANSCHLUSS} {}:", anschluss.trim());
            if let Some(platz) = vorhanden {
                // Der Name bleibt, wie er dasteht; nur der Punkt ändert sich.
                let alt = zerlegt.zeilen.get(platz).map(|(_, z)| z.clone());
                if let Some(alt) = alt
                    && let Some((vor, _)) = inhalt(&alt).split_once(':')
                {
                    let ende = if alt.ends_with("\r\n") {
                        "\r\n"
                    } else if alt.ends_with('\n') {
                        "\n"
                    } else {
                        zeilenende
                    };
                    let kopf = format!("{}:", vor.trim_end());
                    let zeile = zerlegt.zeile(&kopf, &ort.to_string(), true, Some(&alt), ende);
                    if let Some(eintrag) = zerlegt.zeilen.get_mut(platz) {
                        eintrag.1 = zeile;
                    }
                }
            } else {
                let zeile = zerlegt.zeile(&kopf, &ort.to_string(), true, None, zeilenende);
                zerlegt
                    .zeilen
                    .push((Zeilenart::Platz(gefalteter.clone()), zeile));
            }
            Ok(())
        })
    }

    /// Entfernt den Platz des Anschlusses `name` (gefaltet) aus dem Symbol des Bausteins
    /// `baustein` (gefaltet), wenn es ihn gibt: Die Größe geht oder ist kein Anschluss
    /// mehr.
    pub(super) fn entferne_platzzeile(&mut self, baustein: &str, name: &str) {
        let Some(platz) = self.symbolplatz(baustein) else {
            return;
        };
        let Some(stueck) = self.stuecke.get(platz) else {
            return;
        };
        let mut zerlegt = zerlege(&stueck.text);
        let vorher = zerlegt.zeilen.len();
        zerlegt
            .zeilen
            .retain(|(art, _)| !matches!(art, Zeilenart::Platz(n) if n == name));
        if zerlegt.zeilen.len() == vorher {
            return;
        }
        if zerlegt.leer() {
            self.stuecke.remove(platz);
            return;
        }
        let text = zerlegt.text(self.zeilenende);
        if let Some(stueck) = self.stuecke.get_mut(platz) {
            stueck.text = text;
        }
    }

    /// Platz des Abschnitts `symbol` des Bausteins, für [`Quelltext::formatiert_stueck`]
    /// und [`Quelltext::entferne`]; `None` ohne Abschnitt oder für einen Baustein, der
    /// nicht in dieser Datei steht.
    #[must_use]
    pub fn symbol_von(&self, baustein: &str) -> Option<Platz> {
        self.symbolplatz(gefaltet(baustein.trim()).as_ref())
            .map(Platz)
    }
}
