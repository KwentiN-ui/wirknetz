//! Entwürfe einfügen, freie Namen und der Inhalt eines Blocks ([`crate::entwurf`]).

use std::collections::HashSet;

use super::{
    Aenderungsfehler, Elementart, FUNKTIONEN, Platz, Quelltext, RESERVIERT, Stueck, Stueckart,
    gliedere, rohzeilen,
};
use crate::ausdruck::gefaltet;
use crate::entwurf::{Blockinhalt, Entwurf};
use crate::lesen::{erstes_wort, ist_schluesselwort, ohne_kommentar};
use crate::modell::{Wissensform, pruefe_groessenname};
use crate::textstelle::{Textort, Textspanne};

impl Quelltext {
    /// Fügt ein neues Element aus einem Entwurf in die Ebene ein (`ebene`: Name des
    /// Bausteins oder `None` für die oberste Ebene der Datei) und gibt seinen Platz:
    /// Größen hinter die letzte Größe der Ebene, Blöcke hinter den letzten Block, Teile
    /// hinter das letzte Teil, Punkte hinter den letzten Punkt (Punkte gibt es nur auf der
    /// obersten Ebene); gibt es noch keins dieser Art, ans Ende der Ebene vor den
    /// Abschnitt `symbol`. Das Element steht in den Spalten seiner Nachbarn, wie der
    /// Formatierer es schreibt.
    ///
    /// # Errors
    /// [`Aenderungsfehler::Lesen`], wenn der Entwurf kein gültiges Element ergibt (Name
    /// vergeben oder ungültig, unbekannte Größe, unbekannter Baustein, …);
    /// [`Aenderungsfehler::InAndererDatei`] und [`Aenderungsfehler::UnbekannterBaustein`]
    /// für die Ebene. Der Quelltext ist dann unverändert.
    pub fn fuege_entwurf_ein(
        &mut self,
        ebene: Option<&str>,
        entwurf: &Entwurf,
    ) -> Result<Platz, Aenderungsfehler> {
        self.fuege_entwurf_ein_aus(ebene, entwurf, true)
    }

    /// Die Einträge für den Kopf einer neuen Tabelle, wenn einige Spalten Größen der Ebene
    /// ohne Einheit nennen: statt des Namens die Zeile `quantity` der Größe (ohne das Wort)
    /// und die Namen dieser Größen. `None`, wenn keine Spalte so eine Größe ist.
    fn kopf_aus_groessen(
        &self,
        ebene: Option<&str>,
        spalten: &[String],
    ) -> Option<(Vec<String>, Vec<String>)> {
        let mut alte = Vec::new();
        let neu: Vec<String> = spalten
            .iter()
            .map(|eintrag| {
                let eintrag = eintrag.trim();
                let (name, einheit) = crate::lesen::tabellenspalte(eintrag);
                if einheit.is_some() {
                    return eintrag.to_owned();
                }
                let rest = self
                    .finde(Elementart::Groesse, name, ebene)
                    .and_then(|p| self.stuecke.get(p.0))
                    .and_then(|s| s.text.lines().next())
                    .map(|z| crate::lesen::ohne_kommentar(z).trim())
                    .and_then(|z| z.strip_prefix("quantity"))
                    .map(str::trim)
                    .filter(|r| {
                        crate::lesen::formel_der_groessenzeile(r).is_none()
                            && crate::lesen::tabellenspalte(r).1.is_some()
                    });
                match rest {
                    Some(rest) => {
                        alte.push(name.to_owned());
                        crate::formatieren::kopfeintrag(rest)
                    }
                    None => eintrag.to_owned(),
                }
            })
            .collect();
        (!alte.is_empty()).then_some((neu, alte))
    }

    /// Ein Punkt, dessen Werte die Einheit ihrer Größe tragen, wo sie eine brauchen
    /// ([`crate::wertangabe`]); `None` für andere Entwürfe. Eine Größe, die es nicht gibt,
    /// meldet erst das Lesen.
    fn punkt_mit_einheiten(&self, entwurf: &Entwurf) -> Option<Entwurf> {
        let Entwurf::Punkt {
            name,
            werte,
            wahlen,
        } = entwurf
        else {
            return None;
        };
        let werte = werte
            .iter()
            .map(|(groesse, wert)| {
                // Was sich nicht lesen lässt, meldet das Lesen des neuen Texts.
                let wert = self
                    .loese(None, groesse)
                    .and_then(|fund| super::punkte::geschriebener_wert(groesse, wert, &fund).ok())
                    .unwrap_or_else(|| wert.clone());
                (groesse.clone(), wert)
            })
            .collect();
        Some(Entwurf::Punkt {
            name: name.clone(),
            werte,
            wahlen: wahlen.clone(),
        })
    }

    /// Wie [`Quelltext::fuege_entwurf_ein`]. Ohne `pruefen` wird der neue Text nicht
    /// gelesen (kein Lesen des Modells): nur für Entwürfe, die der Kern selbst aus
    /// gelesenem Text und einem freien Namen gebaut hat.
    #[expect(
        clippy::too_many_lines,
        reason = "Stelle, Einfügen und Ausrichten in einem Durchgang"
    )]
    pub(super) fn fuege_entwurf_ein_aus(
        &mut self,
        ebene: Option<&str>,
        entwurf: &Entwurf,
        pruefen: bool,
    ) -> Result<Platz, Aenderungsfehler> {
        // Eine Tabelle erklärt ihre Spalten selbst: Nennt der Entwurf Größen der Ebene ohne
        // Einheit, wandert deren Zeile `quantity` in den Kopf.
        if let Entwurf::Katalog {
            name,
            spalten,
            zeilen,
        } = entwurf
            && let Some((neu, alte)) = self.kopf_aus_groessen(ebene, spalten)
        {
            let mut arbeit = self.clone();
            for g in &alte {
                if let Some(platz) = arbeit.finde(Elementart::Groesse, g, ebene) {
                    arbeit.entferne(platz)?;
                }
            }
            let platz = arbeit.fuege_entwurf_ein_aus(
                ebene,
                &Entwurf::Katalog {
                    name: name.clone(),
                    spalten: neu,
                    zeilen: zeilen.clone(),
                },
                pruefen,
            )?;
            if ebene.is_none() {
                for g in &alte {
                    arbeit.werte_aus_punkten(g);
                }
            }
            *self = arbeit;
            return Ok(platz);
        }
        let gefunden = self.ebene(ebene)?;
        let baustein = gefunden.as_ref().map(|(n, _)| n.clone());
        let art = entwurf.elementart();
        let letztes = self.letztes_verwandtes(art, baustein.as_ref());
        let stelle = match (letztes, self.abschnitt(baustein.as_deref()), &gefunden) {
            (Some(letztes), _, _) => letztes + 1,
            // Vor die Abschnitte und die Leerzeile, die sie vom Rest trennt.
            (None, Some(bild), _) => {
                let davor_leer = bild > 0
                    && self
                        .stuecke
                        .get(bild - 1)
                        .is_some_and(|s| s.art == Stueckart::Leerzeile);
                bild - usize::from(davor_leer)
            }
            (None, None, Some((_, kopf))) => {
                let ende = self.ende_von(*kopf);
                let ist_ende = self
                    .stuecke
                    .get(ende)
                    .and_then(Stueck::schluessel)
                    .is_some_and(|k| k.art == Elementart::Ende);
                if ist_ende { ende } else { ende + 1 }
            }
            (None, None, None) => self
                .stuecke
                .iter()
                .rposition(|s| s.art != Stueckart::Leerzeile)
                .map_or(0, |i| i + 1),
        };
        let mit_einheiten = self.punkt_mit_einheiten(entwurf);
        let entwurf = mit_einheiten.as_ref().unwrap_or(entwurf);
        let mut neu = self.clone();
        let text = entwurf.text().replace('\n', self.zeilenende);
        let stuecke = neu.neues_element(&text, baustein.as_ref())?;
        if stuecke.len() != 1 {
            return Err(Aenderungsfehler::KeinElement {
                stuecke: stuecke.len(),
            });
        }
        // Eine Tabelle hinter einer Tabelle: mit einer Leerzeile davor, wie Abschnitte.
        let leer_davor =
            matches!(art, Elementart::Katalog | Elementart::Auswahl) && letztes.is_some();
        let mut stuecke = stuecke;
        if leer_davor {
            stuecke.insert(
                0,
                Stueck {
                    art: Stueckart::Leerzeile,
                    text: self.zeilenende.to_owned(),
                },
            );
        }
        if let Some(davor) = stelle.checked_sub(1).and_then(|i| neu.stuecke.get_mut(i))
            && !davor.text.ends_with('\n')
        {
            davor.text.push_str(neu.zeilenende);
        }
        let fehler = if pruefen {
            neu.setze(stelle, stelle, stuecke, None)?
        } else {
            neu.stuecke.splice(stelle..stelle, stuecke);
            Vec::new()
        };
        let stelle = stelle + usize::from(leer_davor);
        let platz = Platz(stelle);
        // In die Spalten der Nachbarn, damit der Formatierer die Zeile nicht mehr ändert.
        let formatiert = if pruefen {
            neu.formatiert_stueck_bei(platz, &fehler)
        } else {
            // Ohne Lesen: Die Spalten bestimmen nur die Nachbarn derselben Art in Folge.
            let gleich = |s: &Stueck| {
                s.schluessel()
                    .is_some_and(|k| k.art == art && k.baustein == baustein)
            };
            let von = neu
                .stuecke
                .get(..stelle)
                .unwrap_or_default()
                .iter()
                .rposition(|s| !gleich(s))
                .map_or(0, |i| i + 1);
            let nachbarn: Vec<Stueck> = neu
                .stuecke
                .get(von..)
                .unwrap_or_default()
                .iter()
                .take_while(|s| gleich(s))
                .cloned()
                .collect();
            let ausschnitt = Quelltext {
                stuecke: nachbarn,
                zeilenende: neu.zeilenende,
                ..Quelltext::default()
            };
            ausschnitt.formatiert_stueck_bei(Platz(stelle - von), &[])
        };
        if let Some(formatiert) = formatiert
            && !formatiert.text.is_empty()
            && let Some(stueck) = neu.stuecke.get_mut(stelle)
        {
            stueck.text = formatiert.text;
        }
        *self = neu;
        Ok(platz)
    }

    /// Platz des letzten Elements dieser Art auf der Ebene; Kataloge und Auswahlen stehen
    /// beieinander und zählen als eine Art.
    fn letztes_verwandtes(&self, art: Elementart, baustein: Option<&String>) -> Option<usize> {
        let tabelle = |a| matches!(a, Elementart::Katalog | Elementart::Auswahl);
        self.stuecke.iter().rposition(|s| {
            s.schluessel().is_some_and(|k| {
                (k.art == art || (tabelle(art) && tabelle(k.art)))
                    && k.baustein.as_ref() == baustein
            })
        })
    }

    /// Der nächste freie gültige Name für ein neues Element dieser Art auf der Ebene:
    /// `wunsch`, sonst `wunsch2`, `wunsch3`, … Größen, Auswahlen, Kataloge und Teile
    /// teilen sich die Namen ihrer Ebene, Blöcke haben eigene; Bausteine, Punkte, Fragen und
    /// Datenreihen gelten für die ganze Datei (Bausteine auch der genutzten Dateien).
    /// `None`, wenn `wunsch` selbst kein gültiger Name ist (leer, ein Schlüsselwort, eine
    /// Funktion, unerlaubte Zeichen) oder die Art keinen Namen trägt. Die Ebene wird nicht
    /// geprüft: Für einen Baustein, der hier nicht steht, sind alle Namen frei.
    #[must_use]
    pub fn freier_name(
        &self,
        ebene: Option<&str>,
        art: Elementart,
        wunsch: &str,
    ) -> Option<String> {
        let wunsch = wunsch.trim();
        let ebene = ebene.map(|e| gefaltet(e.trim()).into_owned());
        let (arten, in_ebene): (&[Elementart], bool) = match art {
            Elementart::Groesse
            | Elementart::Auswahl
            | Elementart::Katalog
            | Elementart::Teil
            | Elementart::Werkzeug => (
                &[
                    Elementart::Groesse,
                    Elementart::Auswahl,
                    Elementart::Katalog,
                    Elementart::Teil,
                    Elementart::Werkzeug,
                ],
                true,
            ),
            Elementart::Block => (&[Elementart::Block], true),
            Elementart::Baustein => (&[Elementart::Baustein], false),
            Elementart::Punkt => (&[Elementart::Punkt], false),
            Elementart::Daten => (&[Elementart::Daten], false),
            Elementart::Frage => (&[Elementart::Frage], false),
            Elementart::Unschaerfe
            | Elementart::Messung
            | Elementart::Ende
            | Elementart::Symbol
            | Elementart::Nutze
            | Elementart::Metadaten
            | Elementart::Unbekannt => return None,
        };
        let gueltig = match art {
            Elementart::Groesse
            | Elementart::Teil
            | Elementart::Baustein
            | Elementart::Frage
            | Elementart::Werkzeug => {
                pruefe_groessenname(wunsch).is_ok()
                    && !FUNKTIONEN.contains(&gefaltet(wunsch).as_ref())
            }
            _ => !wunsch.is_empty() && !wunsch.contains([':', '#', '"', '\n', '\r']),
        };
        if !gueltig || ist_schluesselwort(wunsch) || RESERVIERT.contains(&wunsch) {
            return None;
        }
        let mut vergeben: HashSet<String> = self
            .stuecke
            .iter()
            .filter_map(Stueck::schluessel)
            .filter(|k| arten.contains(&k.art) && (!in_ebene || k.baustein == ebene))
            .map(|k| k.name.clone())
            .collect();
        if art == Elementart::Baustein {
            for text in self.bibliothek.values() {
                vergeben.extend(
                    gliedere(&rohzeilen(text), None)
                        .iter()
                        .filter_map(Stueck::schluessel)
                        .filter(|k| k.art == Elementart::Baustein)
                        .map(|k| k.name.clone()),
                );
            }
        }
        std::iter::once(wunsch.to_owned())
            .chain((2..).map(|n| format!("{wunsch}{n}")))
            .take(vergeben.len() + 2)
            .find(|name| !vergeben.contains(gefaltet(name).as_ref()))
    }

    /// Für den Block an `platz` (auch Fallblock, Stufentabelle, Kennlinie) die Spanne
    /// seines Inhalts im Text und seine Wissensform. `None`, wenn dort kein Block steht
    /// oder seiner Kopfzeile der Doppelpunkt fehlt.
    #[must_use]
    pub fn blockinhalt(&self, platz: Platz) -> Option<Blockinhalt> {
        let stueck = self.stuecke.get(platz.0)?;
        if stueck.schluessel()?.art != Elementart::Block {
            return None;
        }
        let erste = self.erste_zeile(platz.0);
        let mut von = None;
        let mut bis = None;
        let mut wissensform = Wissensform::Verlauf;
        for (i, zeile) in stueck.text.lines().enumerate() {
            let inhalt = ohne_kommentar(zeile).trim();
            if inhalt.is_empty() {
                continue;
            }
            let spalte = |stueck: &str| {
                let byte = stueck.as_ptr().addr().saturating_sub(zeile.as_ptr().addr());
                zeile.get(..byte).map_or(0, |t| t.chars().count()) + 1
            };
            if von.is_none() {
                let (wort, rest) = erstes_wort(inhalt);
                let nach = rest.split_once(':')?.1.trim();
                if wort == "block" {
                    wissensform = match erstes_wort(nach).0 {
                        "depends" => Wissensform::Abhaengigkeit,
                        "balance" => Wissensform::Richtung,
                        "scaling" => Wissensform::Staerke,
                        _ => Wissensform::Verlauf,
                    };
                }
                // Ohne Inhalt: die Stelle am Ende der Kopfzeile.
                let ab = if nach.is_empty() {
                    spalte(inhalt) + inhalt.chars().count()
                } else {
                    spalte(nach)
                };
                let ort = Textort {
                    zeile: erste + i,
                    spalte: ab,
                };
                von = Some(ort);
                bis = Some(Textort {
                    spalte: ab + nach.chars().count(),
                    ..ort
                });
                continue;
            }
            bis = Some(Textort {
                zeile: erste + i,
                spalte: spalte(inhalt) + inhalt.chars().count(),
            });
        }
        Some(Blockinhalt {
            spanne: Textspanne {
                von: von?,
                bis: bis?,
            },
            wissensform,
        })
    }
}
