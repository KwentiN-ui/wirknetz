//! Variantentabellen als Text lesen, wie sie dastehen, und zwei Befehle, die nur den Text
//! einer Tabelle umstellen: die Einheit im Spaltenkopf setzen und eine Zeile verschieben.
//!
//! Die App zeigt im Reiter „Varianten“ jede Zelle so, wie sie getippt ist (eine Formel
//! bleibt eine Formel, `355e6` bleibt `355e6`). Darum liest [`Quelltext::variantentexte`]
//! den Text und nicht das Modell: Es gibt die Tabellen einer Ebene mit Kopf, Zeilen und
//! Zellen als Text samt ihren Stellen, auch wenn das Modell gerade nicht lesbar ist.

use super::{Bytes, Gefunden, Tabelle, Zeilenort, ersetzt, zeichen};
use crate::ausdruck::gefaltet;
use crate::quelltext::{Aenderungsfehler, Elementart, Platz, Quelltext};
use crate::textstelle::{Datei, Stelle};
use crate::zeilenname::ohne_anfuehrungszeichen;

/// Eine Spalte im Kopf einer Variantentabelle, wie sie dasteht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kopfspalte {
    /// Name der Größe oder Tabelle (ohne Einheit).
    pub name: String,
    /// Die Einheit im Kopf (`Re [MPa]` gibt `MPa`), `None` ohne.
    pub einheit: Option<String>,
    /// Stelle des ganzen Eintrags im Kopf.
    pub stelle: Stelle,
    /// Der ganze Eintrag, wie er dasteht: `E [GPa] 0.. "Elastizitätsmodul"`. Hinter Name
    /// und Einheit stehen Bereich und Beschreibung der Größe.
    pub eintrag: String,
    /// Ob die Spalte ein Skizzenplatz ist (`sketch Profil "…"`): Ihre Zellen nennen Skizzen.
    pub skizzenplatz: bool,
}

/// Eine Zelle einer Variantentabelle, wie sie dasteht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zellentext {
    /// Der Text der Zelle, ohne Leerraum davor und danach.
    pub text: String,
    /// Stelle im Text.
    pub stelle: Stelle,
}

/// Eine Zeile einer Variantentabelle, wie sie dasteht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zeilentext {
    /// Der Name ohne Anführungszeichen.
    pub name: String,
    /// Stelle des Namens (mit seinen Anführungszeichen).
    pub stelle: Stelle,
    /// Je Spalte die Zelle.
    pub zellen: Vec<Zellentext>,
}

/// Eine Variantentabelle einer Ebene, wie sie im Text steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variantentext {
    /// Platz im Quelltext.
    pub platz: Platz,
    /// Der Name, wie er im Kopf steht.
    pub name: String,
    /// Zeile des Kopfs, ab 1.
    pub zeile: usize,
    /// Die Spalten; leer für eine Tabelle ohne Spalten.
    pub spalten: Vec<Kopfspalte>,
    /// Die Zeilen; leer, wenn der Text der Tabelle nicht lesbar ist.
    pub zeilen: Vec<Zeilentext>,
    /// Ob sich der Text als Tabelle zerlegen ließ (jede Zeile hat einen Eintrag je Spalte).
    pub lesbar: bool,
    /// Die Skizzen der Ebene (für die Zellen eines Skizzenplatzes), in der Reihenfolge des
    /// Texts.
    pub skizzen: Vec<String>,
}

/// Die Zeilenanfänge eines Texts (Bytes), um Stellen ohne erneutes Zählen zu finden.
struct Zeilenanfaenge<'a> {
    text: &'a str,
    erste: usize,
    anfaenge: Vec<usize>,
}

impl<'a> Zeilenanfaenge<'a> {
    /// Für `text`, der in Zeile `erste` (ab 1) beginnt.
    fn neu(text: &'a str, erste: usize) -> Self {
        let anfaenge = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self {
            text,
            erste,
            anfaenge,
        }
    }

    /// Stelle der Bytes `(von, bis)`.
    fn stelle(&self, (von, bis): Bytes) -> Stelle {
        let nr = self
            .anfaenge
            .partition_point(|&a| a <= von)
            .saturating_sub(1);
        let anfang = self.anfaenge.get(nr).copied().unwrap_or(0);
        Stelle {
            datei: Datei::HAUPT,
            zeile: self.erste + nr,
            spalte: zeichen(self.text, anfang, von) + 1,
            laenge: zeichen(self.text, von, bis),
        }
    }
}

impl Quelltext {
    /// Die Variantentabellen der Ebene (`ebene`: Name des Bausteins oder `None` für die
    /// oberste Ebene der Datei) in der Reihenfolge des Texts, mit Kopf, Zeilen und Zellen
    /// als Text. Liest kein Modell; linear in der Länge des Texts.
    ///
    /// # Errors
    /// Für die Ebene wie [`Quelltext::fuege_entwurf_ein`].
    pub fn variantentexte(
        &self,
        ebene: Option<&str>,
    ) -> Result<Vec<Variantentext>, Aenderungsfehler> {
        let ebene = self.ebene(ebene)?.map(|(baustein, _)| baustein);
        let skizzen: Vec<String> = self
            .stuecke
            .iter()
            .filter_map(|s| s.schluessel())
            .filter(|k| k.art == Elementart::Werkzeug && k.baustein == ebene)
            .map(|k| k.name.clone())
            .collect();
        let mut zeile = 1;
        let mut liste = Vec::new();
        for (platz, stueck) in self.stuecke.iter().enumerate() {
            let erste = zeile;
            zeile += stueck.text.matches('\n').count();
            let Some(k) = stueck.schluessel() else {
                continue;
            };
            if !matches!(k.art, Elementart::Katalog | Elementart::Auswahl) || k.baustein != ebene {
                continue;
            }
            let text = &stueck.text;
            // Der Kopf beginnt nach Leerzeilen und Kommentaren davor.
            let kopfzeile = erste
                + text
                    .lines()
                    .take_while(|z| crate::lesen::ohne_kommentar(z).trim().is_empty())
                    .count();
            let Some(tabelle) = Tabelle::lies(text) else {
                liste.push(Variantentext {
                    platz: Platz(platz),
                    name: k.name.clone(),
                    zeile: kopfzeile,
                    spalten: Vec::new(),
                    zeilen: Vec::new(),
                    lesbar: false,
                    skizzen: skizzen.clone(),
                });
                continue;
            };
            let orte = Zeilenanfaenge::neu(text, erste);
            let spalten = tabelle
                .kopf
                .iter()
                .map(|&b| {
                    let eintrag = text.get(b.0..b.1).unwrap_or_default();
                    let (name, einheit) = crate::lesen::tabellenspalte(eintrag);
                    Kopfspalte {
                        name: name.to_owned(),
                        einheit: einheit.map(ToOwned::to_owned),
                        stelle: orte.stelle(b),
                        eintrag: eintrag.to_owned(),
                        skizzenplatz: crate::lesen::skizzenplatz(eintrag).is_some(),
                    }
                })
                .collect();
            let zeilen = tabelle
                .reihen
                .iter()
                .map(|r| Zeilentext {
                    name: ohne_anfuehrungszeichen(text.get(r.name.0..r.name.1).unwrap_or_default())
                        .to_owned(),
                    stelle: orte.stelle(r.name),
                    zellen: r
                        .werte
                        .iter()
                        .map(|&b| Zellentext {
                            text: text.get(b.0..b.1).unwrap_or_default().to_owned(),
                            stelle: orte.stelle(b),
                        })
                        .collect(),
                })
                .collect();
            liste.push(Variantentext {
                platz: Platz(platz),
                name: tabelle.name.clone(),
                zeile: kopfzeile,
                spalten,
                zeilen,
                lesbar: true,
                skizzen: skizzen.clone(),
            });
        }
        Ok(liste)
    }

    /// Setzt die Einheit im Kopf der Spalte `spalte` des Katalogs `katalog` der Ebene:
    /// `Some("MPa")` schreibt `Re [MPa]`, `None` nimmt die Einheit weg. Nur der Kopf
    /// ändert sich; die Zellen bleiben, wie sie sind (umrechnen muss, wer das will, vorher
    /// mit [`Quelltext::setze_katalogzelle`]). Kein Lesen des Modells.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für den Katalog,
    /// [`Aenderungsfehler::KeinKatalog`], [`Aenderungsfehler::KatalogUnlesbar`] (auch für
    /// eine Einheit mit `[`, `]`, `,`, `#` oder Zeilenende),
    /// [`Aenderungsfehler::KeineSpalte`]; für die Ebene wie
    /// [`Quelltext::fuege_entwurf_ein`]. Der Quelltext ist dann unverändert.
    pub fn setze_spalteneinheit(
        &mut self,
        ebene: Option<&str>,
        katalog: &str,
        spalte: &str,
        einheit: Option<&str>,
    ) -> Result<Platz, Aenderungsfehler> {
        let gefunden = self.katalog(ebene, katalog)?;
        gefunden.als_katalog()?;
        let k = gefunden.spalte(spalte)?;
        let einheit = einheit.map(str::trim).filter(|e| !e.is_empty());
        if einheit.is_some_and(|e| e.contains(['[', ']', ',', '#', '\n', '\r'])) {
            return Err(gefunden.unlesbar());
        }
        let &(von, bis) = gefunden
            .tabelle
            .kopf
            .get(k)
            .ok_or_else(|| gefunden.unlesbar())?;
        let eintrag = gefunden.text.get(von..bis).unwrap_or_default();
        let name = crate::lesen::tabellenspalte(eintrag).0;
        // Der Kopf erklärt die Größe: Ohne Einheit wäre der Eintrag keine Größe mehr.
        let Some(einheit) = einheit else {
            return Err(gefunden.unlesbar());
        };
        // Nur die Einheit tauscht; Bereich und Beschreibung dahinter bleiben.
        let nach = eintrag.get(name.len()..).unwrap_or_default();
        let hinten = nach.split_once(']').map_or(nach, |(_, h)| h);
        let neu = format!("{name} [{einheit}]{hinten}");
        self.setze_katalog(&gefunden, &ersetzt(&gefunden.text, von, bis, &neu))?;
        Ok(gefunden.platz)
    }

    /// Verschiebt die Zeile `zeile` des Katalogs oder der Auswahl `katalog` der Ebene vor
    /// die Zeile `vor` (`Zeilenort::Nach(x)`: hinter `x`; `Zeilenort::AmEnde`: ans Ende).
    /// Die Zeile wandert mit ihrer Einrückung und einem Kommentar am Zeilenende; sonst
    /// ändert sich nichts. Die Reihenfolge hat Bedeutung (die erste passende Zeile).
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für den Katalog,
    /// [`Aenderungsfehler::KatalogUnlesbar`], [`Aenderungsfehler::KeineZeile`] für beide
    /// Zeilen; für die Ebene wie [`Quelltext::fuege_entwurf_ein`]. Der Quelltext ist dann
    /// unverändert.
    pub fn verschiebe_katalogzeile(
        &mut self,
        ebene: Option<&str>,
        katalog: &str,
        zeile: &str,
        ort: Zeilenort<'_>,
    ) -> Result<Platz, Aenderungsfehler> {
        let gefunden = self.katalog(ebene, katalog)?;
        let neu = mit_verschobener_zeile(&gefunden, zeile, ort)?;
        if neu != gefunden.text {
            self.setze_katalog(&gefunden, &neu)?;
        }
        Ok(gefunden.platz)
    }
}

/// Der Text des Katalogs mit der Zeile `zeile` an ihrem neuen Ort.
fn mit_verschobener_zeile(
    gefunden: &Gefunden,
    zeile: &str,
    ort: Zeilenort<'_>,
) -> Result<String, Aenderungsfehler> {
    let tabelle = &gefunden.tabelle;
    let text = &gefunden.text;
    let nummer = |name: &str| {
        tabelle
            .zeile(&gefaltet(ohne_anfuehrungszeichen(name.trim())))
            .ok_or_else(|| gefunden.keine_zeile(name))
    };
    let i = nummer(zeile)?;
    let ziel = match ort {
        Zeilenort::Nach(x) => nummer(x)? + 1,
        Zeilenort::AmEnde => tabelle.zeilenzahl(),
    };
    // Hinter sich selbst oder direkt vor sich: nichts zu tun.
    if ziel == i || ziel == i + 1 {
        return Ok(text.clone());
    }
    let reihe = tabelle.reihen.get(i).ok_or_else(|| gefunden.unlesbar())?;
    let mut stueck = text
        .get(reihe.zeile.0..reihe.zeile.1)
        .unwrap_or_default()
        .to_owned();
    // Die letzte Zeile hat womöglich kein Zeilenende.
    let ende = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if !stueck.ends_with('\n') {
        stueck.push_str(ende);
    }
    // Einfügen an der Stelle der Zielzeile (vor ihr) oder hinter der letzten.
    let einfuegen = match tabelle.reihen.get(ziel) {
        Some(r) => r.zeile.0,
        None => tabelle.reihen.last().map_or(text.len(), |r| r.zeile.1),
    };
    let mut neu = String::with_capacity(text.len() + ende.len());
    let (weg_von, weg_bis) = reihe.zeile;
    if einfuegen <= weg_von {
        neu.push_str(text.get(..einfuegen).unwrap_or_default());
        neu.push_str(&stueck);
        neu.push_str(text.get(einfuegen..weg_von).unwrap_or_default());
        neu.push_str(text.get(weg_bis..).unwrap_or_default());
    } else {
        neu.push_str(text.get(..weg_von).unwrap_or_default());
        let mitte = text.get(weg_bis..einfuegen).unwrap_or_default();
        neu.push_str(mitte);
        // Die bisher letzte Zeile ohne Zeilenende bekommt eins, wenn etwas dahinter kommt.
        if !mitte.is_empty() && !mitte.ends_with('\n') {
            neu.push_str(ende);
        }
        neu.push_str(&stueck);
        neu.push_str(text.get(einfuegen..).unwrap_or_default());
    }
    // Endete der Text vorher ohne Zeilenende, endet er so auch danach.
    if !text.ends_with('\n') && neu.ends_with('\n') {
        let n = neu.trim_end_matches(['\n', '\r']).len();
        neu.truncate(n);
    }
    Ok(neu)
}
