//! Diskrete Größen (Meilenstein 14): was die Nachbarwahl ändert und der Verlauf über eine
//! Auswahl, beide als eigene Anfrage, damit die Antwort so schnell bleibt wie ohne.

use protokoll::{
    Betroffen, FrageFehler, Kennung, Liste, Nachbarnachweis, Nachbarwahl, Nachbarzeile,
    Nachgerechnet, Wahlpunkt, Wahlstand, WahlverlaufAnfrage, WahlverlaufAntwort, WirkungAnfrage,
    WirkungAntwort, Wirkungsquelle, ZeilenName, Zustand,
};
use wirknetz_kern::{AuswahlId, GroesseId, Modell, Ort, RechenFehler, VerlaufFehler};

use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet, rechen_fehler};
use crate::verlauf::nachweiswert;

impl Bestand {
    /// Was die Nachbarwahl ändert: die Frage, erneut gelöst mit dem nächsten Wert einer
    /// bekannten Größe mit Wertemenge nach unten und oben, oder mit jeder anderen Zeile einer
    /// Auswahl. Jeder Nachbar kostet eine Lösung.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], dazu: Größe nicht bekannt, stetig oder
    /// nicht im Ausschnitt, Auswahl nicht im Ausschnitt (Struktur).
    pub fn wirkung(&self, anfrage: &WirkungAnfrage) -> Result<WirkungAntwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let modell = geladen.modell();
        let loesung = Ort::neu(&geprueft, &belegung)
            .and_then(Ort::loese)
            .map_err(|f| rechen_fehler(&f))?;
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        let kein = || kein_nachbar(&anfrage.ueber);
        let (eintraege, gesamt, gekuerzt) = match &anfrage.ueber {
            Wirkungsquelle::Groesse(name) => {
                let g = groesse(modell, name)?;
                let s = wirknetz_kern::Schrittwirkung::aus(&loesung, g)
                    .map_err(intern)?
                    .ok_or_else(kein)?;
                let zeilen = [s.unten(), s.oben()]
                    .into_iter()
                    .flatten()
                    .map(|n| {
                        Ok(Nachbarzeile {
                            wahl: Nachbarwahl::Wert(n.wert()),
                            ergebnis: nachgerechnet(&mut t, n.ergebnis())?,
                        })
                    })
                    .collect::<Result<Vec<_>, FrageFehler>>()?;
                let n = zeilen.len();
                (zeilen, n, false)
            }
            Wirkungsquelle::Auswahl(name) => {
                let a = auswahl(modell, name)?;
                let w = wirknetz_kern::Wahlwirkung::aus(&loesung, a)
                    .map_err(intern)?
                    .ok_or_else(kein)?;
                let zeilen = w
                    .zeilen()
                    .iter()
                    .map(|z| {
                        Ok(Nachbarzeile {
                            wahl: Nachbarwahl::Zeile(zeilenname(modell, a, z.zeile())?),
                            ergebnis: nachgerechnet(&mut t, z.ergebnis())?,
                        })
                    })
                    .collect::<Result<Vec<_>, FrageFehler>>()?;
                let gesamt = modell
                    .auswahl(a)
                    .map_or(zeilen.len(), |x| x.zeilen().len().saturating_sub(1));
                (zeilen, gesamt, w.gekuerzt())
            }
        };
        Ok(WirkungAntwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            ueber: anfrage.ueber.clone(),
            zeilen: eintraege,
            gekuerzt,
            gesamt,
            verzeichnis: t.verzeichnis(),
        })
    }

    /// Verlauf über eine Auswahl: die Frage mit jeder Zeile, höchstens
    /// [`protokoll::HOECHSTENS`], die der gewählten nächsten, in Katalogreihenfolge.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], dazu: Auswahl unbekannt oder nicht im
    /// Ausschnitt (Struktur).
    pub fn wahlverlauf(
        &self,
        anfrage: &WahlverlaufAnfrage,
    ) -> Result<WahlverlaufAntwort, FrageFehler> {
        self.wahlverlauf_mit(anfrage, &mut |_, _| true)
    }

    /// Wie [`Bestand::wahlverlauf`], vor jeder Zeile mit `weiter(fertig, alle)`: Fortschritt
    /// für lange Kataloge; `false` bricht ab.
    ///
    /// # Errors
    /// Wie [`Bestand::wahlverlauf`]; abgebrochen als [`FrageFehler::Intern`].
    pub fn wahlverlauf_mit(
        &self,
        anfrage: &WahlverlaufAnfrage,
        weiter: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<WahlverlaufAntwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let modell = geladen.modell();
        let a = auswahl(modell, &anfrage.auswahl)?;
        let verlauf = wirknetz_kern::wahlverlauf_mit(&geprueft, &belegung, a, weiter).map_err(
            |f| match f {
                VerlaufFehler::Ort(r) => rechen_fehler(&r),
                VerlaufFehler::KeinEinfluss { .. } | VerlaufFehler::NichtBekannt { .. } => {
                    kein_nachbar(&Wirkungsquelle::Auswahl(anfrage.auswahl.clone()))
                }
                andere => FrageFehler::Intern {
                    text: andere.to_string(),
                },
            },
        )?;
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        // Gesuchte Verläufe haben keine einzelne Zahl je Zeile; sie bleiben hier weg.
        let einzeln = geprueft.gesucht_einzeln();
        let gesucht = einzeln
            .iter()
            .map(|g| t.g(*g))
            .collect::<Result<Vec<_>, _>>()?;
        let nachweise = geprueft
            .nachweise()
            .iter()
            .map(|b| t.b(*b))
            .collect::<Result<Vec<_>, _>>()?;
        let alle = verlauf.punkte();
        let erste_haltende = if geprueft.nachweise().is_empty() {
            None
        } else {
            alle.iter()
                .find(|p| {
                    p.ergebnis().is_ok_and(|s| {
                        s.nachweise()
                            .iter()
                            .map(nachweiswert)
                            .all(|n| n.erfuellt() == Some(true))
                    })
                })
                .map(|p| zeilenname(modell, a, p.zeile()))
                .transpose()?
        };
        let (von, bis) = fenster(alle.len(), verlauf.ort_index(), protokoll::HOECHSTENS);
        let punkte = alle
            .get(von..bis)
            .unwrap_or_default()
            .iter()
            .map(|p| {
                Ok(Wahlpunkt {
                    zeile: zeilenname(modell, a, p.zeile())?,
                    stand: match p.ergebnis() {
                        Ok(s) => Ok(Wahlstand {
                            werte: einzeln
                                .iter()
                                .map(|g| s.wert(*g).unwrap_or(f64::NAN))
                                .collect(),
                            nachweise: s.nachweise().iter().map(nachweiswert).collect(),
                        }),
                        Err(f) => Err(rechen_fehler(f)),
                    },
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let auswahl = t.a(a)?;
        Ok(WahlverlaufAntwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            auswahl,
            gesucht,
            nachweise,
            punkte,
            gesamt: alle.len(),
            ort: verlauf.ort_index().saturating_sub(von),
            erste_haltende,
            verzeichnis: t.verzeichnis(),
        })
    }
}

/// Höchstens `n` Nummern um `ort` aus `0..laenge`, als halboffener Bereich.
fn fenster(laenge: usize, ort: usize, n: usize) -> (usize, usize) {
    if laenge <= n {
        return (0, laenge);
    }
    let von = ort.saturating_sub(n / 2).min(laenge - n);
    (von, von + n)
}

/// Die am Nachbarn erneut gelöste Frage auf der Leitung.
fn nachgerechnet(
    t: &mut Uebersetzer<'_>,
    e: Result<&wirknetz_kern::Nachgerechnet, &RechenFehler>,
) -> Result<Result<Nachgerechnet, FrageFehler>, FrageFehler> {
    let n = match e {
        Ok(n) => n,
        Err(f) => return Ok(Err(rechen_fehler(f))),
    };
    Ok(Ok(Nachgerechnet {
        werte: n
            .werte()
            .iter()
            .map(|(g, w)| Ok((t.g(*g)?, *w)))
            .collect::<Result<_, FrageFehler>>()?,
        nachweise: n
            .nachweise()
            .iter()
            .map(|(b, z)| {
                Ok(Nachbarnachweis {
                    block: t.b(*b)?,
                    zustand: z
                        .as_ref()
                        .map(|z| match z {
                            wirknetz_kern::Zustand::Erfuellt => Zustand::Erfuellt,
                            wirknetz_kern::Zustand::Verletzt => Zustand::Verletzt,
                        })
                        .map_err(ToString::to_string),
                })
            })
            .collect::<Result<_, FrageFehler>>()?,
    }))
}

fn groesse(modell: &Modell, name: &protokoll::GroesseName) -> Result<GroesseId, FrageFehler> {
    modell
        .groesse_id(name.als_str())
        .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(name.clone())))
}

fn auswahl(modell: &Modell, name: &protokoll::AuswahlName) -> Result<AuswahlId, FrageFehler> {
    modell
        .auswahl_id(name.als_str())
        .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Auswahl(name.clone())))
}

fn zeilenname(modell: &Modell, a: AuswahlId, zeile: usize) -> Result<ZeilenName, FrageFehler> {
    modell
        .auswahl(a)
        .and_then(|x| x.zeilenname(zeile))
        .map(ZeilenName::neu)
        .ok_or_else(|| FrageFehler::Intern {
            text: t!("Zeile ohne Namen", "row without a name").to_owned(),
        })
}

/// Die Quelle hat keine Nachbarn im Ausschnitt: stetig, nicht bekannt oder ohne Einfluss.
fn kein_nachbar(ueber: &Wirkungsquelle) -> FrageFehler {
    let groessen = match ueber {
        Wirkungsquelle::Groesse(g) => Liste::aus([g.clone()]),
        Wirkungsquelle::Auswahl(_) => Liste::aus(std::iter::empty()),
    };
    FrageFehler::Struktur {
        betroffen: Betroffen {
            groessen,
            bloecke: Liste::aus(std::iter::empty()),
        },
        fehlt: Vec::new(),
        text: t!(
            format!(
                "{ueber} hat im Ausschnitt keine Nachbarwahl: nur eine bekannte Größe mit Wertemenge oder eine Auswahl, von der eine gesuchte Größe abhängt"
            ),
            format!(
                "{ueber} has no neighbour pick in the excerpt: only a known quantity with a value set or a choice on which a sought quantity depends"
            )
        ),
    }
}

fn intern(f: wirknetz_kern::AntwortFehler) -> FrageFehler {
    FrageFehler::Intern {
        text: f.to_string(),
    }
}
