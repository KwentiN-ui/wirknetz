//! Fragen über diskrete Achsen (V3): die Variantensuche des Kerns Schritt für Schritt, mit
//! einer Obergrenze an Zeit; beim Erreichen kommt die Liste bis dahin, als abgebrochen
//! gekennzeichnet.

use std::time::{Duration, Instant};

use protokoll::{
    Achsenangabe, Achsenwert, FrageFehler, GroesseName, Kennung, Rolle, VariantenAnfrage,
    Variantenachse, Variantenantwort, Variantenergebnis, Variantennachweis, Variantenzeile,
};
use wirknetz_kern::{
    Achsenart, Achswert, Auslegungsfall, DiskreteAchse, GroesseId, Modell, Suchbereich,
    Variantenauftrag, Variantengrund, Variantensuche, Variiert, Ziel, lies_zahl,
};

use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet, rechen_fehler, struktur_fehler};

/// Vorgabe der Zeitgrenze einer Variantensuche.
pub const FRIST_VARIANTEN: Duration = Duration::from_secs(20);

impl Bestand {
    /// Wie viele Kombinationen die Anfrage hat, ohne zu rechnen (Hinweis vor dem Rechnen).
    ///
    /// # Errors
    /// Unbekanntes Modell, eine Achse, die sich nicht bilden lässt.
    pub fn variantenumfang(
        &self,
        anfrage: &VariantenAnfrage,
    ) -> Result<protokoll::Variantenumfang, FrageFehler> {
        let geladen = self.geladen(&anfrage.frage.modell)?;
        let modell = geladen.modell();
        let achsen = anfrage
            .achsen
            .iter()
            .map(|a| achse(modell, a).map(|a| (a.name().to_owned(), a.len())))
            .collect::<Result<Vec<_>, _>>()?;
        let kombinationen = achsen
            .iter()
            .fold(1_usize, |p, (_, n)| p.saturating_mul(*n));
        let grenze = if anfrage.suche.is_some() {
            wirknetz_kern::GRENZE_AUFZAEHLEN
        } else {
            wirknetz_kern::GRENZE_VARIANTEN
        };
        Ok(protokoll::Variantenumfang {
            achsen,
            kombinationen,
            grenze,
        })
    }

    /// Die Frage über die Achsen der Anfrage, höchstens [`FRIST_VARIANTEN`] lang.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`]; eine Achse, die sich nicht bilden lässt,
    /// oder zu viele Kombinationen als Rechenfehler.
    pub fn varianten(&self, anfrage: &VariantenAnfrage) -> Result<Variantenantwort, FrageFehler> {
        self.varianten_mit_frist(anfrage, FRIST_VARIANTEN)
    }

    /// Wie [`Bestand::varianten`] mit eigener Zeitgrenze.
    ///
    /// # Errors
    /// Wie [`Bestand::varianten`].
    pub fn varianten_mit_frist(
        &self,
        anfrage: &VariantenAnfrage,
        frist: Duration,
    ) -> Result<Variantenantwort, FrageFehler> {
        self.varianten_mit(anfrage, frist, &mut |_, _| true)
    }

    /// Wie [`Bestand::varianten_mit_frist`], dazu nach jedem Schritt `melde(fertig, alle)`;
    /// gibt es `false`, hört die Suche auf und die Liste bis dahin kommt als abgebrochen
    /// (für Fortschritt und „Abbrechen“ in der Oberfläche).
    ///
    /// # Errors
    /// Wie [`Bestand::varianten`].
    #[expect(
        clippy::too_many_lines,
        reason = "Anfrage übersetzen, rechnen, Antwort übersetzen"
    )]
    pub fn varianten_mit(
        &self,
        anfrage: &VariantenAnfrage,
        frist: Duration,
        melde: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Variantenantwort, FrageFehler> {
        let beginn = Instant::now();
        let geladen = self.geladen(&anfrage.frage.modell)?;
        let modell = geladen.modell();
        let achsen = anfrage
            .achsen
            .iter()
            .map(|a| achse(modell, a))
            .collect::<Result<Vec<_>, _>>()?;
        // Am Arbeitspunkt steht jede Achse ohne eigenen Wert auf ihrem ersten.
        let mut frage = anfrage.frage.clone();
        for (angabe, achse) in anfrage.achsen.iter().zip(&achsen) {
            match (angabe, achse.wert(0)) {
                (Achsenangabe::Tabelle { tabelle, .. }, Some(Achswert::Zeile(z))) => {
                    if !frage.wahlen.iter().any(|w| w.auswahl == *tabelle) {
                        let zeile = modell
                            .auswahl_id(tabelle.als_str())
                            .and_then(|t| modell.auswahl(t))
                            .and_then(|t| t.zeilenname(z))
                            .ok_or_else(intern)?;
                        frage.waehle(protokoll::Wahl {
                            auswahl: tabelle.clone(),
                            zeile: protokoll::ZeilenName::neu(zeile),
                        });
                    }
                }
                (Achsenangabe::Groesse { groesse, .. }, Some(Achswert::Wert(x))) => {
                    setze_bekannt(&mut frage, groesse, || x.to_string(), false);
                }
                _ => return Err(intern()),
            }
        }
        // Eine stetige optimierte Größe ohne Wert startet nur aus dem Raster: Für die
        // Prüfung steht ein Platzhalter da, der danach wieder herauskommt.
        let mut ohne_wert = Vec::new();
        if let Some(suche) = &anfrage.suche {
            for o in &suche.optimiert {
                if setze_bekannt(&mut frage, &o.groesse, || "1".to_owned(), false) {
                    ohne_wert.push(o.groesse.clone());
                }
            }
        }
        let (
            Vorbereitet {
                geladen,
                geprueft,
                mut belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&frage)?;
        let id = |name: &GroesseName| {
            geprueft
                .groesse_id(name.als_str())
                .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(name.clone())))
        };
        for name in &ohne_wert {
            belegung.entferne(id(name)?);
        }
        let auftrag = match &anfrage.suche {
            None => Variantenauftrag::Bereich,
            Some(s) => Variantenauftrag::Suche {
                ziel: s
                    .ziel
                    .as_ref()
                    .map(|(g, r)| {
                        Ok::<_, FrageFehler>(Ziel {
                            groesse: id(g)?,
                            richtung: match r {
                                protokoll::Zielrichtung::Kleinstes => {
                                    wirknetz_kern::Zielrichtung::Kleinstes
                                }
                                protokoll::Zielrichtung::Groesstes => {
                                    wirknetz_kern::Zielrichtung::Groesstes
                                }
                            },
                        })
                    })
                    .transpose()?,
                frei: s
                    .optimiert
                    .iter()
                    .map(|o| {
                        let suchbereich = o
                            .suchbereich
                            .map(|b| Suchbereich::neu(b.unten, b.oben))
                            .transpose()
                            .map_err(|f| rechnen(&f.to_string()))?;
                        Ok(Variiert {
                            groesse: id(&o.groesse)?,
                            suchbereich,
                        })
                    })
                    .collect::<Result<Vec<_>, FrageFehler>>()?,
                auslegungsfaelle: s
                    .auslegungsfaelle
                    .iter()
                    .map(|l| {
                        let werte = l
                            .werte
                            .iter()
                            .map(|(g, text)| {
                                let x = lies_zahl(&protokoll::dezimalpunkt(text))
                                    .map_err(|f| rechnen(&f.to_string()))?;
                                Ok((id(g)?, x))
                            })
                            .collect::<Result<Vec<_>, FrageFehler>>()?;
                        Ok(Auslegungsfall::neu(l.name.clone(), werte))
                    })
                    .collect::<Result<Vec<_>, FrageFehler>>()?,
            },
        };
        let mut suche = Variantensuche::neu(&geprueft, &belegung, achsen, auftrag)
            .map_err(|f| rechnen(&f.to_string()))?;
        while !suche.ist_fertig() && beginn.elapsed() < frist {
            suche.schritt();
            if !melde(suche.fertig(), suche.kombinationen()) {
                break;
            }
        }
        let liste = suche.abbrechen();
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        let fallnamen: Vec<String> = std::iter::once(protokoll::ARBEITSPUNKT.to_owned())
            .chain(
                anfrage
                    .suche
                    .iter()
                    .flat_map(|s| s.auslegungsfaelle.iter().map(|l| l.name.clone())),
            )
            .collect();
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
        let frei_ids: Vec<GroesseId> = match liste.auftrag() {
            Variantenauftrag::Bereich => Vec::new(),
            Variantenauftrag::Suche { frei, .. } => frei.iter().map(|v| v.groesse).collect(),
        };
        let frei = frei_ids
            .iter()
            .map(|g| t.g(*g))
            .collect::<Result<Vec<_>, _>>()?;
        let wert = |w: Achswert, art: Achsenart| -> Result<Achsenwert, FrageFehler> {
            match (w, art) {
                (Achswert::Zeile(z), Achsenart::Tabelle(a)) => {
                    Ok(Achsenwert::Zeile(protokoll::ZeilenName::neu(
                        modell
                            .auswahl(a)
                            .and_then(|t| t.zeilenname(z))
                            .ok_or_else(intern)?,
                    )))
                }
                (Achswert::Wert(x), Achsenart::Groesse(_)) => Ok(Achsenwert::Wert(x)),
                _ => Err(intern()),
            }
        };
        let achsen = liste
            .achsen()
            .iter()
            .map(|a| {
                Ok(Variantenachse {
                    name: a.name().to_owned(),
                    tabelle: matches!(a.art(), Achsenart::Tabelle(_)),
                    werte: a
                        .werte()
                        .into_iter()
                        .map(|w| wert(w, a.art()))
                        .collect::<Result<_, FrageFehler>>()?,
                    eingaben: match a.art() {
                        Achsenart::Tabelle(tab) => {
                            let je_zeile = modell.zeilen_eingaben(tab);
                            a.werte()
                                .into_iter()
                                .map(|w| match w {
                                    Achswert::Zeile(z) => {
                                        je_zeile.get(z).map_or(Ok(Vec::new()), |gs| {
                                            gs.iter().map(|g| t.g(*g)).collect()
                                        })
                                    }
                                    Achswert::Wert(_) => Ok(Vec::new()),
                                })
                                .collect::<Result<_, FrageFehler>>()?
                        }
                        Achsenart::Groesse(_) => Vec::new(),
                    },
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let varianten = liste
            .varianten()
            .iter()
            .map(|v| {
                let wahl = v
                    .wahl()
                    .iter()
                    .zip(liste.achsen())
                    .map(|(w, a)| wert(*w, a.art()))
                    .collect::<Result<Vec<_>, _>>()?;
                let ergebnis = match v.ergebnis() {
                    Ok(s) => Ok(Variantenergebnis {
                        frei: frei_ids
                            .iter()
                            .map(|g| {
                                s.frei()
                                    .iter()
                                    .find(|(f, _)| f == g)
                                    .map_or(f64::NAN, |(_, x)| *x)
                            })
                            .collect(),
                        werte: einzeln
                            .iter()
                            .map(|g| s.wert(*g).unwrap_or(f64::NAN))
                            .collect(),
                        nachweise: s
                            .nachweise()
                            .iter()
                            .map(|n| Variantennachweis {
                                wert: crate::verlauf::nachweiswert(&n.wert),
                                auslegungsfall: n.auslegungsfall,
                                verletzung: n.verletzung,
                                haelt: n.haelt(),
                                sicher: n.sicher,
                            })
                            .collect(),
                        ziel: s.ziel(),
                        zulaessig: s.zulaessig(),
                        groesste_verletzung: s.groesste_verletzung(),
                        // Am Rand der Suche steht die freie Größe auf dem Rand.
                        bindend: s
                            .bindend()
                            .iter()
                            .map(|b| {
                                crate::bestes::bindend(&mut t, &fallnamen, b, |g, _| {
                                    s.frei()
                                        .iter()
                                        .find(|(f, _)| *f == g)
                                        .map_or(f64::NAN, |(_, x)| *x)
                                })
                            })
                            .collect::<Result<_, _>>()?,
                    }),
                    Err(Variantengrund::Struktur(f)) => Err(struktur_fehler(f, Some(modell))),
                    Err(Variantengrund::Rechnen(f)) => Err(rechen_fehler(f)),
                    Err(Variantengrund::Suche(f)) => Err(rechnen(&f.to_string())),
                    Err(g @ Variantengrund::Ueberbestimmt { .. }) => Err(rechnen(&g.to_string())),
                };
                Ok(Variantenzeile {
                    nummer: v.nummer(),
                    wahl,
                    ergebnis,
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let platz = |v: Option<&wirknetz_kern::Variante>| {
            v.and_then(|v| {
                liste
                    .varianten()
                    .iter()
                    .position(|w| w.nummer() == v.nummer())
            })
        };
        let beste_je_wert = (0..liste.achsen().len())
            .map(|k| {
                liste
                    .beste_je_wert(k)
                    .into_iter()
                    .map(|(_, v)| platz(v))
                    .collect()
            })
            .collect();
        Ok(Variantenantwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            achsen,
            frei,
            gesucht,
            nachweise,
            kombinationen: liste.kombinationen(),
            vollstaendig: liste.vollstaendig(),
            abgebrochen: liste.abgebrochen(),
            beste: platz(liste.beste()),
            kleinste_verletzung: platz(liste.kleinste_verletzung()),
            beste_je_wert,
            varianten,
            verzeichnis: t.verzeichnis(),
        })
    }
}

impl Bestand {
    /// Die gewöhnliche Frage am Ort der Kombination `nummer` (Aufzählnummer,
    /// [`protokoll::Variantenzeile::nummer`]): jede Tabelle der Achsen auf ihrer Zeile
    /// gewählt, jede Größe der Achsen und jede stetig optimierte Größe mit ihrem Wert dieser
    /// Kombination bekannt. Die App stellt sie nach einem Klick auf eine Zeile als
    /// Arbeitspunkt. Rechnet nur diese eine Kombination; hat sie kein Ergebnis, stehen nur
    /// die Achsen in der Frage.
    ///
    /// # Errors
    /// Wie [`Bestand::varianten`]; eine Nummer außerhalb der Kombinationen als Rechenfehler.
    pub fn variante_als_frage(
        &self,
        anfrage: &VariantenAnfrage,
        nummer: usize,
    ) -> Result<protokoll::Frage, FrageFehler> {
        let geladen = self.geladen(&anfrage.frage.modell)?;
        let modell = geladen.modell();
        let achsen = anfrage
            .achsen
            .iter()
            .map(|a| achse(modell, a))
            .collect::<Result<Vec<_>, _>>()?;
        let alle: usize = achsen.iter().map(DiskreteAchse::len).product();
        if nummer >= alle {
            return Err(rechnen(&t!(
                format!("Kombination {nummer} gibt es nicht ({alle} Kombinationen)"),
                format!("combination {nummer} does not exist ({alle} combinations)")
            )));
        }
        // Gemischte Basis, die letzte Achse läuft am schnellsten.
        let mut rest = nummer;
        let mut stellen: Vec<usize> = achsen
            .iter()
            .rev()
            .map(|a| {
                let i = rest % a.len();
                rest /= a.len();
                i
            })
            .collect();
        stellen.reverse();
        let mut einzeln = anfrage.clone();
        let mut frage = anfrage.frage.clone();
        for ((angabe, achse), &i) in einzeln.achsen.iter_mut().zip(&achsen).zip(&stellen) {
            match (angabe, achse.wert(i)) {
                (Achsenangabe::Tabelle { tabelle, zeilen }, Some(Achswert::Zeile(z))) => {
                    let zeile = protokoll::ZeilenName::neu(
                        modell
                            .auswahl_id(tabelle.als_str())
                            .and_then(|t| modell.auswahl(t))
                            .and_then(|t| t.zeilenname(z))
                            .ok_or_else(intern)?,
                    );
                    *zeilen = vec![zeile.clone()];
                    frage.waehle(protokoll::Wahl {
                        auswahl: tabelle.clone(),
                        zeile,
                    });
                }
                (Achsenangabe::Groesse { groesse, von, bis }, Some(Achswert::Wert(x))) => {
                    (*von, *bis) = (x.to_string(), x.to_string());
                    setze_bekannt(&mut frage, groesse, || x.to_string(), true);
                }
                _ => return Err(intern()),
            }
        }
        let antwort = self.varianten(&einzeln)?;
        if let Some(Ok(e)) = antwort.varianten.first().map(|v| &v.ergebnis) {
            for (g, x) in antwort.frei.iter().zip(&e.frei) {
                if x.is_finite() {
                    setze_bekannt(&mut frage, g, || x.to_string(), true);
                }
            }
        }
        Ok(frage)
    }
}

/// Die Achse des Kerns zu einer Angabe.
fn achse(modell: &Modell, angabe: &Achsenangabe) -> Result<DiskreteAchse, FrageFehler> {
    match angabe {
        Achsenangabe::Tabelle { tabelle, zeilen } => {
            let id = modell
                .auswahl_id(tabelle.als_str())
                .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Auswahl(tabelle.clone())))?;
            let t = modell.auswahl(id).ok_or_else(intern)?;
            let nummern = zeilen
                .iter()
                .map(|z| {
                    t.zeile(z.als_str()).ok_or_else(|| {
                        FrageFehler::UnbekannteKennung(Kennung::Zeile(protokoll::Wahl {
                            auswahl: tabelle.clone(),
                            zeile: z.clone(),
                        }))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let teilmenge = (!nummern.is_empty()).then_some(nummern);
            DiskreteAchse::tabelle(modell, id, teilmenge).map_err(|f| rechnen(&f.to_string()))
        }
        Achsenangabe::Groesse { groesse, von, bis } => {
            let id = modell
                .groesse_id(groesse.als_str())
                .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(groesse.clone())))?;
            let g = modell.groesse(id).ok_or_else(intern)?;
            // Eine leere Seite heißt: bis zur Grenze im Modell (die Achse schneidet mit ihr).
            let seite = |t: &str, offen: f64| -> Result<f64, FrageFehler> {
                if t.trim().is_empty() {
                    return Ok(offen);
                }
                let t = protokoll::dezimalpunkt(t.trim());
                wirknetz_kern::wertangabe::lies_eingabe(&t, g).map_err(|f| rechnen(&f.to_string()))
            };
            let spanne = if von.trim().is_empty() && bis.trim().is_empty() {
                None
            } else {
                Some((seite(von, f64::NEG_INFINITY)?, seite(bis, f64::INFINITY)?))
            };
            DiskreteAchse::groesse(modell, id, spanne).map_err(|f| rechnen(&f.to_string()))
        }
    }
}

/// Setzt eine Größe der Frage bekannt mit `wert`, wenn sie keinen Wert hat (oder nicht
/// bekannt ist); `true`, wenn gesetzt. `ersetzen` setzt auch über einen Wert.
fn setze_bekannt(
    frage: &mut protokoll::Frage,
    groesse: &GroesseName,
    wert: impl FnOnce() -> String,
    ersetzen: bool,
) -> bool {
    if let Some(e) = frage.groessen.iter_mut().find(|e| e.groesse == *groesse) {
        if let Rolle::Bekannt(text) = &e.rolle
            && !text.trim().is_empty()
            && !ersetzen
        {
            return false;
        }
        e.rolle = Rolle::Bekannt(wert());
    } else {
        frage.groessen.push(protokoll::Eintrag {
            groesse: groesse.clone(),
            rolle: Rolle::Bekannt(wert()),
        });
    }
    true
}

fn rechnen(text: &str) -> FrageFehler {
    FrageFehler::Rechnen {
        betroffen: crate::frage::betroffen(&[], &[]),
        text: text.to_owned(),
    }
}

fn intern() -> FrageFehler {
    FrageFehler::Intern {
        text: "Variantensuche".to_owned(),
    }
}
