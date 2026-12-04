//! Frageart "Bestes" (Meilenstein 15): die Suche des Kerns Schritt für Schritt im Server,
//! mit einer Obergrenze an Zeit. Das Ergebnis ist ein Vorschlag für einen neuen
//! Arbeitspunkt.

use std::time::{Duration, Instant};

use protokoll::{
    ARBEITSPUNKT, BestesAnfrage, BestesAntwort, BestesErgebnis, BestesFehler, Bindend, FrageFehler,
    Freiwert, GroesseName, Guete, Kennung, Loesbarkeitsgrenze, Nachweiswert, Rand, Randherkunft,
    Suchrand, Verletzt, Vorschlag, Vorschlagsnachweis, Zielrichtung,
};
use wirknetz_kern::{
    Belegung, BestesFrage, GepruefteFrage, GroesseId, Lastfall, Ort, Suchbereich, Suche, Suchort,
    Suchstand, Variiert, Ziel, lies_zahl,
};

use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet, einfluss, kennung, rechen_fehler};

/// Vorgabe der Zeitgrenze einer Suche.
pub const FRIST: Duration = Duration::from_secs(5);

impl Bestand {
    /// Sucht vom Arbeitspunkt der Frage aus lokal das Beste, höchstens [`FRIST`] lang.
    ///
    /// # Errors
    /// [`BestesFehler`] je Fehler der Frage oder des Baus der Suche.
    pub fn bestes(&self, anfrage: &BestesAnfrage) -> Result<BestesAntwort, BestesFehler> {
        self.bestes_mit_frist(anfrage, FRIST)
    }

    /// Wie [`Bestand::bestes`] mit eigener Zeitgrenze; bei ihrem Erreichen kommt der beste
    /// Stand als [`BestesErgebnis::Abgebrochen`].
    ///
    /// # Errors
    /// Wie [`Bestand::bestes`].
    pub fn bestes_mit_frist(
        &self,
        anfrage: &BestesAnfrage,
        frist: Duration,
    ) -> Result<BestesAntwort, BestesFehler> {
        let beginn = Instant::now();
        let Vorbereitet {
            geladen,
            geprueft,
            belegung,
        } = self.bereite_vor(&anfrage.frage).map_err(frage_fehler)?;
        let id = |name: &GroesseName| {
            geprueft.groesse_id(name.als_str()).ok_or_else(|| {
                frage_fehler(FrageFehler::UnbekannteKennung(Kennung::Groesse(
                    name.clone(),
                )))
            })
        };
        let ziel = Ziel {
            groesse: id(&anfrage.ziel)?,
            richtung: match anfrage.richtung {
                Zielrichtung::Kleinstes => wirknetz_kern::Zielrichtung::Kleinstes,
                Zielrichtung::Groesstes => wirknetz_kern::Zielrichtung::Groesstes,
            },
        };
        let frei = anfrage
            .optimiert
            .iter()
            .map(|o| {
                let suchbereich = o
                    .suchbereich
                    .map(|b| {
                        Suchbereich::neu(b.unten, b.oben).map_err(|_| {
                            BestesFehler::SuchbereichUngueltig {
                                groesse: o.groesse.clone(),
                                suchbereich: b,
                            }
                        })
                    })
                    .transpose()?;
                Ok(Variiert {
                    groesse: id(&o.groesse)?,
                    suchbereich,
                })
            })
            .collect::<Result<Vec<_>, BestesFehler>>()?;
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        // Das Ziel steht im Verzeichnis, auch eine Zusatzgröße.
        t.g(ziel.groesse).map_err(frage_fehler)?;
        let mut frage = BestesFrage::neu(&geprueft, ziel, &frei, belegung).map_err(fehler)?;
        let (namen, lastfaelle) = lastfaelle(anfrage, &id)?;
        if !anfrage.lastfaelle.is_empty() {
            frage = frage.mit_lastfaellen(lastfaelle).map_err(fehler)?;
        }
        let mut suche = Suche::neu(&frage).map_err(fehler)?;
        let start = suche.bester();
        let start_verletzt = suche.start_verletzt().to_vec();
        let mut schritte = 0;
        let ende = loop {
            if beginn.elapsed() >= frist {
                break None;
            }
            match suche.schritt() {
                Suchstand::Laeuft { schritt, .. } => schritte = schritt,
                Suchstand::Fertig(bestes) => break Some(bestes),
            }
        };
        let mut b = Bau {
            t: &mut t,
            geprueft: &geprueft,
            frage: &frage,
            namen: &namen,
            start: &start,
            start_verletzt: &start_verletzt,
        };
        let ergebnis = match ende {
            None => BestesErgebnis::Abgebrochen {
                vorschlag: b.vorschlag(&suche.bester(), schritte, suche.loesungen())?,
                sekunden: frist.as_secs_f64(),
            },
            Some(wirknetz_kern::Bestes::Gefunden(g)) => BestesErgebnis::Gefunden {
                vorschlag: b.vorschlag(&g.ort, g.schritte, g.loesungen)?,
                bindend: g
                    .bindend
                    .iter()
                    .map(|x| b.bindend(x))
                    .collect::<Result<_, _>>()?,
            },
            Some(wirknetz_kern::Bestes::Schrittgrenze(g)) => BestesErgebnis::Schrittgrenze {
                vorschlag: b.vorschlag(&g.ort, g.schritte, g.loesungen)?,
            },
            Some(wirknetz_kern::Bestes::NichtErfuellbar(n)) => BestesErgebnis::NichtErfuellbar {
                vorschlag: b.vorschlag(&n.ort, n.schritte, n.loesungen)?,
                verletzt: b.verletzt(&n.verletzt)?,
            },
        };
        Ok(BestesAntwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            ziel: anfrage.ziel.clone(),
            richtung: anfrage.richtung,
            lastfaelle: namen,
            ergebnis,
            verzeichnis: t.verzeichnis(),
        })
    }
}

/// Namen der Lastfälle (der Arbeitspunkt zuerst) und die Lastfälle des Kerns.
fn lastfaelle(
    anfrage: &BestesAnfrage,
    id: &dyn Fn(&GroesseName) -> Result<wirknetz_kern::GroesseId, BestesFehler>,
) -> Result<(Vec<String>, Vec<Lastfall>), BestesFehler> {
    let mut namen = vec![ARBEITSPUNKT.to_owned()];
    let mut lastfaelle = vec![Lastfall::neu(ARBEITSPUNKT, Vec::new())];
    for l in &anfrage.lastfaelle {
        if namen.contains(&l.name) {
            return Err(BestesFehler::LastfallDoppelt {
                lastfall: l.name.clone(),
            });
        }
        let werte = l
            .werte
            .iter()
            .map(|(g, text)| {
                let wert = lies_zahl(text).map_err(|_| BestesFehler::LastfallUnlesbar {
                    lastfall: l.name.clone(),
                    groesse: g.clone(),
                    eingabe: text.clone(),
                })?;
                Ok((id(g)?, wert))
            })
            .collect::<Result<Vec<_>, BestesFehler>>()?;
        namen.push(l.name.clone());
        lastfaelle.push(Lastfall::neu(l.name.clone(), werte));
    }
    Ok((namen, lastfaelle))
}

/// Auslastung oder Abstand einer Bewertung.
fn nachweiswert(b: &wirknetz_kern::Bewertung) -> Nachweiswert {
    match b {
        wirknetz_kern::Bewertung::Auslastung(r) => Nachweiswert::Auslastung(r.auslastung()),
        wirknetz_kern::Bewertung::Abstand(s) => Nachweiswert::Abstand(s.abstand()),
    }
}

/// Wie schlecht ein Nachweis steht, zum Vergleich der Lastfälle: größer ist maßgebend.
fn schaerfe(w: Nachweiswert) -> f64 {
    match w {
        Nachweiswert::Auslastung(a) => a,
        Nachweiswert::Abstand(d) => -d,
        Nachweiswert::NichtBewertbar => f64::NEG_INFINITY,
    }
}

fn herkunft(h: wirknetz_kern::Randherkunft) -> Randherkunft {
    match h {
        wirknetz_kern::Randherkunft::Modell => Randherkunft::Modell,
        wirknetz_kern::Randherkunft::Frage => Randherkunft::Frage,
    }
}

fn bereich(b: wirknetz_kern::Bereich) -> protokoll::Bereich {
    protokoll::Bereich {
        unten: b.untere(),
        oben: b.obere(),
    }
}

fn suchbereich(b: Suchbereich) -> protokoll::Bereich {
    protokoll::Bereich {
        unten: b.untere(),
        oben: b.obere(),
    }
}

fn rand(r: wirknetz_kern::Rand) -> Rand {
    match r {
        wirknetz_kern::Rand::Unten => Rand::Unten,
        wirknetz_kern::Rand::Oben => Rand::Oben,
    }
}

/// Baut die Teile der Antwort mit den Namen der Frage.
struct Bau<'a, 'g> {
    t: &'a mut Uebersetzer<'g>,
    geprueft: &'a GepruefteFrage<'a>,
    frage: &'a BestesFrage<'a, 'a>,
    namen: &'a [String],
    start: &'a Suchort,
    start_verletzt: &'a [wirknetz_kern::Verletzt],
}

impl Bau<'_, '_> {
    /// Verletzte Nachweise mit den Namen der Frage.
    fn verletzt(&mut self, v: &[wirknetz_kern::Verletzt]) -> Result<Vec<Verletzt>, BestesFehler> {
        v.iter()
            .map(|v| {
                Ok(Verletzt {
                    block: self.t.b(v.block).map_err(frage_fehler)?,
                    lastfall: self.lastfall(v.lastfall),
                    wert: nachweiswert(&v.bewertung),
                })
            })
            .collect()
    }

    fn lastfall(&self, k: usize) -> String {
        self.namen.get(k).cloned().unwrap_or_default()
    }

    fn g(&mut self, id: GroesseId) -> Result<GroesseName, BestesFehler> {
        self.t.g(id).map_err(frage_fehler)
    }

    fn vorschlag(
        &mut self,
        ort: &Suchort,
        schritte: usize,
        loesungen: u64,
    ) -> Result<Vorschlag, BestesFehler> {
        let mut frei = Vec::with_capacity(ort.frei().len());
        for (&(g, nachher), &(_, vorher)) in ort.frei().iter().zip(self.start.frei()) {
            let nah = |r: f64| (nachher - r).abs() <= 1e-9 * r.abs().max(1e-300);
            let am_rand = [wirknetz_kern::Rand::Unten, wirknetz_kern::Rand::Oben]
                .into_iter()
                .find_map(|r| {
                    let (x, h) = self.frage.grenze(g, r)?;
                    nah(x).then(|| Suchrand {
                        rand: rand(r),
                        herkunft: herkunft(h),
                    })
                });
            frei.push(Freiwert {
                groesse: self.g(g)?,
                vorher,
                nachher,
                am_rand,
            });
        }
        Ok(Vorschlag {
            frei,
            ziel_vorher: self.start.ziel(),
            ziel_nachher: ort.ziel(),
            zulaessig: ort.zulaessig(),
            start_verletzt: self.verletzt(self.start_verletzt)?,
            schritte,
            loesungen,
            guete: Guete::LokalVomArbeitspunkt,
            nachweise: self.nachweise(ort)?,
        })
    }

    /// Jeder Nachweis am Ort, im maßgebenden Lastfall.
    fn nachweise(&mut self, ort: &Suchort) -> Result<Vec<Vorschlagsnachweis>, BestesFehler> {
        let mut je_block: Vec<(wirknetz_kern::Blockkennung, usize, Nachweiswert)> = Vec::new();
        let belegungen: Vec<&Belegung> = std::iter::once(ort.belegung())
            .chain(ort.weitere_lastfaelle())
            .collect();
        for (k, belegung) in belegungen.into_iter().enumerate() {
            let Ok(loesung) = Ort::neu(self.geprueft, belegung).and_then(Ort::loese) else {
                continue;
            };
            let antwort =
                wirknetz_kern::Antwort::aus(&loesung).map_err(|f| BestesFehler::Intern {
                    text: f.to_string(),
                })?;
            for n in antwort.nachweise() {
                let wert = n
                    .bewertung()
                    .map_or(Nachweiswert::NichtBewertbar, nachweiswert);
                match je_block.iter_mut().find(|(b, ..)| *b == n.block()) {
                    Some(e) if schaerfe(wert) > schaerfe(e.2) => *e = (n.block(), k, wert),
                    Some(_) => {}
                    None => je_block.push((n.block(), k, wert)),
                }
            }
        }
        je_block
            .into_iter()
            .map(|(b, k, wert)| {
                Ok(Vorschlagsnachweis {
                    block: self.t.b(b).map_err(frage_fehler)?,
                    lastfall: self.lastfall(k),
                    wert,
                })
            })
            .collect()
    }

    fn bindend(&mut self, b: &wirknetz_kern::Bindend) -> Result<Bindend, BestesFehler> {
        Ok(match b {
            wirknetz_kern::Bindend::Nachweis {
                block,
                lastfall,
                preis,
            } => Bindend::Nachweis {
                block: self.t.b(*block).map_err(frage_fehler)?,
                lastfall: self.lastfall(*lastfall),
                preis: einfluss(*preis),
            },
            wirknetz_kern::Bindend::Rand {
                groesse,
                rand: r,
                preis,
                herkunft: h,
            } => {
                let wert = self.frage.grenze(*groesse, *r).map_or(f64::NAN, |(x, _)| x);
                Bindend::Rand {
                    groesse: self.g(*groesse)?,
                    rand: rand(*r),
                    herkunft: herkunft(*h),
                    wert,
                    preis: einfluss(*preis),
                }
            }
            wirknetz_kern::Bindend::Fallgrenze {
                block,
                lastfall,
                fall,
                nachbar,
            } => Bindend::Fallgrenze {
                block: self.t.b(*block).map_err(frage_fehler)?,
                lastfall: self.lastfall(*lastfall),
                fall: self.t.fall(*block, *fall).map_err(frage_fehler)?,
                nachbar: self.t.fall(*block, *nachbar).map_err(frage_fehler)?,
            },
            wirknetz_kern::Bindend::Loesbarkeit { lastfall, grenze } => Bindend::Loesbarkeit {
                lastfall: self.lastfall(*lastfall),
                grenze: match grenze {
                    wirknetz_kern::Loesbarkeitsgrenze::Bereich { groesse, rand: r } => {
                        Loesbarkeitsgrenze::Bereich {
                            groesse: self.g(*groesse)?,
                            rand: rand(*r),
                        }
                    }
                    wirknetz_kern::Loesbarkeitsgrenze::Fehler(f) => {
                        Loesbarkeitsgrenze::Fehler(rechen_fehler(f))
                    }
                },
            },
        })
    }
}

/// Ein Fehler des Kerns beim Bau oder Start der Suche, mit den Namen der Frage.
fn fehler(f: wirknetz_kern::BestesFehler) -> BestesFehler {
    use wirknetz_kern::BestesFehler as K;
    let g = |name: String| GroesseName::neu(name);
    match f {
        K::KeineFreieGroesse => BestesFehler::KeineFreieGroesse,
        K::ZielNichtGesucht { name } => BestesFehler::ZielNichtGesucht { ziel: g(name) },
        K::FreieNichtBekannt { name } => BestesFehler::FreieNichtBekannt { groesse: g(name) },
        K::FreieOhneBereich { name } => BestesFehler::FreieOhneBereich { groesse: g(name) },
        K::FreieDiskret { name } => BestesFehler::FreieDiskret { groesse: g(name) },
        K::ZielOhneFreie { name } => BestesFehler::ZielOhneFreie { ziel: g(name) },
        K::UnterStaerke { bloecke } => BestesFehler::UnterStaerke {
            bloecke: bloecke.iter().map(kennung).collect(),
        },
        K::Arbeitspunkt(e) => BestesFehler::Arbeitspunkt(Box::new(rechen_fehler(&e))),
        K::NachweisAmArbeitspunkt(e) => BestesFehler::NachweisAmArbeitspunkt {
            text: e.to_string(),
        },
        K::SuchbereichDoppelt { name } => BestesFehler::SuchbereichDoppelt { groesse: g(name) },
        K::SuchbereichNichtPositiv {
            name,
            suchbereich: s,
        } => BestesFehler::SuchbereichNichtPositiv {
            groesse: g(name),
            suchbereich: suchbereich(s),
        },
        K::SuchbereichAusserhalbModell {
            name,
            suchbereich: s,
            modell,
        } => BestesFehler::SuchbereichAusserhalbModell {
            groesse: g(name),
            suchbereich: suchbereich(s),
            modell: bereich(modell),
        },
        K::KeinLastfall => BestesFehler::Intern {
            text: "keine Lastfälle".to_owned(),
        },
        K::LastfallBelegtFreie { lastfall, name } => BestesFehler::LastfallBelegtFreie {
            lastfall,
            groesse: g(name),
        },
        K::LastfallBelegtUnbekannte { lastfall, name } => BestesFehler::LastfallBelegtUnbekannte {
            lastfall,
            groesse: g(name),
        },
        K::LastfallNichtLoesbar { lastfall, fehler } => BestesFehler::LastfallNichtLoesbar {
            lastfall,
            fehler: Box::new(rechen_fehler(&fehler)),
        },
        K::Intern => BestesFehler::Intern {
            text: "Annahme der Suche verletzt".to_owned(),
        },
    }
}

/// Ein Fehler der Frage als Fehler der Suche.
fn frage_fehler(f: FrageFehler) -> BestesFehler {
    BestesFehler::Frage(Box::new(f))
}
