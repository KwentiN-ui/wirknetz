//! Die Variantentabellen einer Ebene für den Reiter „Varianten“ (V2): aus dem Text gelesen,
//! damit jede Zelle so erscheint, wie sie getippt ist, und auch dann, wenn das Modell gerade
//! einen Fehler hat. Einheiten und Beschreibungen kommen aus dem letzten guten Modell, die
//! Meldungen des Lesens hängen an ihren Zellen.

use protokoll::{
    EbenenFehler, Ebenenwahl, Meldung, Spaltenart, Spaltenwahl, Tabellenreihe, Textstelle,
    Variantenanfrage, Variantenliste, Variantenspalte, Variantentabelle, Variantenzelle,
};
use wirknetz_kern::quelltext::{Quelltext, Variantentext};
use wirknetz_kern::textstelle::Stelle;
use wirknetz_kern::{Ebene, Modell};

use crate::Bestand;

fn textstelle(s: &Stelle) -> Textstelle {
    Textstelle {
        zeile: s.zeile,
        spalte: s.spalte,
        laenge: s.laenge,
    }
}

/// Ob die Meldung `m` in der Stelle `s` liegt (gleiche Zeile, Spalte innerhalb).
fn trifft(m: &Meldung, s: &Stelle) -> bool {
    m.stelle.zeile == s.zeile
        && m.stelle.spalte >= s.spalte
        && m.stelle.spalte <= s.spalte + s.laenge.max(1)
}

/// Einheit und Beschreibung einer Größe nach ihrem Namen; `None`, wenn das Modell sie nicht
/// kennt.
fn groesse<E: Ebene>(m: Option<&Modell<E>>, name: &str) -> Option<(String, String)> {
    let gefaltet = name.trim().to_lowercase();
    m.and_then(|m| {
        m.groessen()
            .iter()
            .find(|(_, g)| g.name().to_lowercase() == gefaltet)
            .map(|(_, g)| {
                (
                    g.einheit().trim().to_owned(),
                    g.beschreibung().unwrap_or_default().to_owned(),
                )
            })
    })
}

/// Die Größen der Ebene als mögliche Spalten.
fn spaltenwahl<E: Ebene>(m: Option<&Modell<E>>, tabellen: &[Variantentext]) -> Vec<Spaltenwahl> {
    let Some(m) = m else {
        return Vec::new();
    };
    let mut liste: Vec<Spaltenwahl> = m
        .groessen()
        .iter()
        // Größen in Teilen haben einen Pfad; Spalte wird nur eine der Ebene.
        .filter(|(_, g)| !g.name().contains(protokoll::PFAD_TRENNER))
        .map(|(_, g)| Spaltenwahl {
            name: g.name().to_owned(),
            einheit: g.einheit().trim().to_owned(),
            beschreibung: g.beschreibung().unwrap_or_default().to_owned(),
            in_tabelle: tabellen
                .iter()
                .find(|t| {
                    t.spalten
                        .iter()
                        .any(|s| s.name.eq_ignore_ascii_case(g.name()))
                })
                .map(|t| t.name.clone()),
        })
        .collect();
    liste.sort_by_key(|g| g.name.to_lowercase());
    liste
}

/// Je Zeile die Größen, die ihre Formelzellen lesen (aus dem letzten guten Modell; passt
/// die Zeilenzahl nicht mehr, bleibt es leer).
fn braucht<E: Ebene>(m: Option<&Modell<E>>, t: &Variantentext) -> Vec<Vec<String>> {
    m.and_then(|m| {
        let a = m.auswahl_id(&t.name)?;
        let je = m.zeilengroessen(a);
        (je.len() == t.zeilen.len()).then(|| {
            je.into_iter()
                .map(|r| {
                    r.into_iter()
                        .filter_map(|g| m.groesse(g).map(|g| g.name().to_owned()))
                        .collect()
                })
                .collect()
        })
    })
    .unwrap_or_default()
}

/// Baut die Tabellen fürs Protokoll.
#[expect(
    clippy::too_many_lines,
    reason = "eine Tabelle mit ihren Spalten in einem Zug"
)]
fn tabellen<E: Ebene>(
    texte: &[Variantentext],
    m: Option<&Modell<E>>,
    meldungen: &[&Meldung],
) -> Vec<Variantentabelle> {
    texte
        .iter()
        .map(|t| {
            let spalten: Vec<Variantenspalte> = t
                .spalten
                .iter()
                .map(|s| {
                    let andere = texte.iter().find(|o| o.name.eq_ignore_ascii_case(&s.name));
                    let gefunden = groesse(m, &s.name);
                    let bekannt = gefunden.is_some();
                    let (einheit, mut beschreibung) = gefunden.unwrap_or_default();
                    // Ein Skizzenplatz erklärt sich selbst (`sketch Profil "Skizze des Trägers"`).
                    if s.skizzenplatz
                        && let Some(m) = m
                        && let Some(p) = m.skizzenplaetze().iter().find(|p| {
                            p.name().eq_ignore_ascii_case(&s.name)
                                && m.auswahl(p.auswahl())
                                    .is_some_and(|a| a.name().eq_ignore_ascii_case(&t.name))
                        })
                    {
                        p.beschreibung().clone_into(&mut beschreibung);
                    }
                    let art = match andere {
                        _ if s.skizzenplatz => Spaltenart::Skizze(t.skizzen.clone()),
                        Some(o) => {
                            Spaltenart::Tabelle(o.zeilen.iter().map(|z| z.name.clone()).collect())
                        }
                        None if m.is_none_or(|m| {
                            m.groessen()
                                .iter()
                                .any(|(_, g)| g.name().eq_ignore_ascii_case(&s.name))
                        }) =>
                        {
                            Spaltenart::Groesse
                        }
                        None => Spaltenart::Unbekannt,
                    };
                    Variantenspalte {
                        name: s.name.clone(),
                        art,
                        kopfeinheit: s.einheit.clone(),
                        einheit,
                        bekannt,
                        beschreibung,
                        stelle: textstelle(&s.stelle),
                    }
                })
                .collect();
            let mut vergeben = vec![false; meldungen.len()];
            let braucht = braucht(m, t);
            let zeilen = t
                .zeilen
                .iter()
                .enumerate()
                .map(|(i, z)| Tabellenreihe {
                    name: z.name.clone(),
                    stelle: textstelle(&z.stelle),
                    zellen: z
                        .zellen
                        .iter()
                        .map(|c| Variantenzelle {
                            text: c.text.clone(),
                            stelle: textstelle(&c.stelle),
                            meldungen: meldungen
                                .iter()
                                .enumerate()
                                .filter(|(_, m)| trifft(m, &c.stelle))
                                .map(|(i, m)| {
                                    if let Some(v) = vergeben.get_mut(i) {
                                        *v = true;
                                    }
                                    m.satz.clone()
                                })
                                .collect(),
                        })
                        .collect(),
                    braucht: braucht.get(i).cloned().unwrap_or_default(),
                })
                .collect();
            // Was zwischen Kopf und letzter Zeile steht und keiner Zelle gehört.
            let bis = t
                .zeilen
                .last()
                .map_or(t.zeile, |z| z.stelle.zeile)
                .max(t.zeile);
            let rest = meldungen
                .iter()
                .zip(&vergeben)
                .filter(|(m, v)| !**v && (t.zeile..=bis).contains(&m.stelle.zeile))
                .map(|(m, _)| m.satz.clone())
                .collect();
            let bestimmt_von = texte
                .iter()
                .find(|o| {
                    o.spalten
                        .iter()
                        .any(|s| s.name.eq_ignore_ascii_case(&t.name))
                })
                .map(|o| o.name.clone());
            Variantentabelle {
                name: t.name.clone(),
                zeile: t.zeile,
                zeilenzahl: t.zeilen.len(),
                spalten,
                zeilen,
                lesbar: t.lesbar,
                meldungen: rest,
                am_punkt: None,
                bestimmt_von,
            }
        })
        .collect()
}

impl Bestand {
    /// Die gerechneten Werte von Größen, die Formelspalten einer Variantentabelle sind, für
    /// die Zeilen, die `frage` wählt: dieselbe Frage ohne Spanne mit `groessen` als einzigen
    /// Gesuchten. Nur die mit Zahl; jeder Wert in der Einheit seiner Größe. Für die Karten
    /// der Tabellen in der Frage (Formelzelle mit ihrem Wert).
    ///
    /// # Errors
    /// Unbekanntes Modell oder die Frage scheitert.
    pub fn zellenwerte(
        &self,
        frage: &protokoll::Frage,
        groessen: &[protokoll::GroesseName],
    ) -> Result<Vec<(protokoll::GroesseName, f64)>, protokoll::FrageFehler> {
        self.stationaer_loesen(frage, groessen)
    }

    /// Die Variantentabellen einer Ebene, wie sie im Text stehen.
    ///
    /// # Errors
    /// Unbekannte Datei, unlesbarer Text oder unbekannter Baustein.
    #[expect(
        clippy::too_many_lines,
        reason = "Lesen, Ergänzen je Ebene, Antwort in einem Zug"
    )]
    pub fn variantentabellen(
        &self,
        anfrage: &Variantenanfrage,
    ) -> Result<Variantenliste, EbenenFehler> {
        let datei =
            self.dateien
                .get(&anfrage.datei)
                .ok_or_else(|| EbenenFehler::UnbekannteDatei {
                    datei: anfrage.datei.clone(),
                })?;
        let modell = datei.geladen.as_ref().map(|g| g.modell());
        // Die Ebene steht in dieser Datei oder in einer genutzten.
        let (ort, baustein) = match &anfrage.ebene {
            Ebenenwahl::Oberste => (anfrage.datei.clone(), None),
            Ebenenwahl::Baustein(b) => {
                let ort = modell
                    .and_then(|m| {
                        let id = m.baustein_id(b.als_str())?;
                        let nummer = m.baustein(id)?.datei().nummer();
                        Some(crate::ebene::genutzte_datei(&anfrage.datei, m, nummer))
                    })
                    .unwrap_or_else(|| anfrage.datei.clone());
                (ort, Some(b.als_str()))
            }
        };
        let text = self
            .dateien
            .get(&ort)
            .and_then(|d| d.text())
            .ok_or_else(|| EbenenFehler::UnbekannteDatei { datei: ort.clone() })?;
        let q = Quelltext::lies(text);
        let texte = q
            .variantentexte(baustein)
            .map_err(|_| EbenenFehler::UnbekannterBaustein {
                baustein: protokoll::BausteinName::neu(baustein.unwrap_or_default()),
            })?;
        let meldungen: Vec<&Meldung> = datei
            .meldungen
            .jetzt()
            .iter()
            .filter(|m| m.datei == ort)
            .collect();
        let bearbeitbar = ort == anfrage.datei;
        let (mut tabellen, groessen) = match (baustein, modell) {
            (Some(b), Some(m)) => {
                let innen = m
                    .baustein_id(b)
                    .and_then(|id| m.baustein(id))
                    .map(wirknetz_kern::Baustein::beschreibung);
                (
                    tabellen(&texte, innen, &meldungen),
                    spaltenwahl(innen, &texte),
                )
            }
            (_, m) => (tabellen(&texte, m, &meldungen), spaltenwahl(m, &texte)),
        };
        // Auf der obersten Ebene: „braucht“ durch Werkzeuge hindurch bis zu den Größen der
        // Ebene, ohne was alle Zeilen brauchen.
        if let (None, Some(m)) = (baustein, modell) {
            for t in &mut tabellen {
                let Some(a) = m.auswahl_id(&t.name) else {
                    continue;
                };
                let je = m.zeilen_eingaben(a);
                if je.len() != t.zeilen.len() {
                    continue;
                }
                for (z, ein) in t.zeilen.iter_mut().zip(je) {
                    z.braucht = ein
                        .into_iter()
                        .filter_map(|g| m.groesse(g).map(|g| g.name().to_owned()))
                        .collect();
                }
            }
        }
        // Die Zeile des Arbeitspunkts (Punkte stehen auf der obersten Ebene).
        let punkt = modell.and_then(|m| match &anfrage.punkt {
            Some(p) => m.punkte().iter().find(|x| x.name() == p.als_str()),
            None => m.punkte().first(),
        });
        if let (None, Some(m), Some(punkt)) = (baustein, modell, punkt) {
            for &(a, zeile) in punkt.wahlen() {
                let Some(auswahl) = m.auswahl(a) else {
                    continue;
                };
                if let Some(t) = tabellen
                    .iter_mut()
                    .find(|t| t.name.eq_ignore_ascii_case(auswahl.name()))
                {
                    t.am_punkt = auswahl.zeilenname(zeile).map(ToOwned::to_owned);
                }
            }
        }
        if anfrage.kurz {
            for t in &mut tabellen {
                t.zeilen = Vec::new();
                t.spalten = Vec::new();
            }
        }
        let skizzen = texte.first().map(|t| t.skizzen.clone()).unwrap_or_default();
        let skizzenbilder = match (baustein, modell) {
            (None, Some(m)) => m
                .werkzeuge()
                .iter()
                .map(|e| crate::werkzeug::knoteninfo(m, e))
                .collect(),
            _ => Vec::new(),
        };
        Ok(Variantenliste {
            tabellen,
            bearbeitbar,
            groessen,
            skizzen,
            skizzenbilder,
            datei: ort,
        })
    }
}
