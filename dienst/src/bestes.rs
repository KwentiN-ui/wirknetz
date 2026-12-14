//! Frageart "Bestes" (Meilenstein 15, Raster von Starts aus M15c): die Suche des Kerns von
//! mehreren Starts aus Schritt für Schritt im Dienst, mit einer Obergrenze an Zeit. Das Ergebnis ist ein Vorschlag für einen neuen
//! Arbeitspunkt.

use std::time::{Duration, Instant};

use protokoll::{
    ARBEITSPUNKT, AuswahlName, BestesAnfrage, BestesAntwort, BestesErgebnis, BestesFehler, Bindend,
    FrageFehler, Freiwert, GroesseName, Guete, Kennung, Loesbarkeitsgrenze, Nachweiswert, Rand,
    Randherkunft, Rolle, Suchrand, Verletzt, Vorschlag, Vorschlagsnachweis, Zielrichtung,
};
use wirknetz_kern::{
    Auslegungsfall, Belegung, BestesFrage, GepruefteFrage, GroesseId, Mehrstand, Mehrstart, Ort,
    Startausgang, Suchbereich, Suchort, Variiert, Ziel, lies_zahl,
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
        // Eine optimierte Größe ohne Wert startet nur aus dem Raster: Für die Prüfung der
        // Frage steht ein Platzhalter da, der danach wieder herauskommt.
        let mut gefragt = anfrage.frage.clone();
        let mut ohne_wert = Vec::new();
        for e in &mut gefragt.groessen {
            if let Rolle::Bekannt(text) = &mut e.rolle
                && text.trim().is_empty()
                && anfrage.optimiert.iter().any(|o| o.groesse == e.groesse)
            {
                "1".clone_into(text);
                ohne_wert.push(e.groesse.clone());
            }
        }
        let Vorbereitet {
            geladen,
            geprueft,
            mut belegung,
        } = self.bereite_vor(&gefragt).map_err(frage_fehler)?;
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
        let frei = variierte(anfrage, &id)?;
        for name in &ohne_wert {
            belegung.entferne(id(name)?);
        }
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        // Das Ziel steht im Verzeichnis.
        t.g(ziel.groesse).map_err(frage_fehler)?;
        // Werte der optimierten Größen am Arbeitspunkt, wie eingegeben.
        let am_arbeitspunkt: Vec<Option<f64>> =
            frei.iter().map(|v| belegung.wert(v.groesse)).collect();
        let mut frage = BestesFrage::neu(&geprueft, ziel, &frei, belegung).map_err(fehler)?;
        let (namen, faelle) = auslegungsfaelle(anfrage, &id)?;
        if !anfrage.auslegungsfaelle.is_empty() {
            frage = frage.mit_auslegungsfaellen(faelle).map_err(fehler)?;
        }
        let mut mehr = Mehrstart::neu(&frage).map_err(fehler)?;
        let (m, abgebrochen) = loop {
            if beginn.elapsed() >= frist {
                break (mehr.abbrechen(), true);
            }
            if let Mehrstand::Fertig(e) = mehr.schritt() {
                break (*e, false);
            }
        };
        let m = m.map_err(fehler)?;
        // Ein Arbeitspunkt außerhalb des Suchbereichs startet am nächsten Punkt darin; als
        // „vorher“ taugt der nicht, die Antwort zeigt dann nur den Vorschlag.
        let start_ausserhalb: Vec<GroesseId> = m
            .arbeitspunkt
            .iter()
            .flat_map(|(ort, _)| ort.frei().iter().zip(&am_arbeitspunkt))
            .filter(|(o, a)| a.is_some_and(|a| (a - o.1).abs() > 1e-12 * a.abs()))
            .map(|(&(g, _), _)| g)
            .collect();
        let (start, start_verletzt) =
            match &m.arbeitspunkt {
                Some((ort, verletzt))
                    if ort.frei().iter().zip(&am_arbeitspunkt).all(|(&(_, x), a)| {
                        a.is_some_and(|a| (a - x).abs() <= 1e-12 * a.abs())
                    }) =>
                {
                    (Some(ort), verletzt.as_slice())
                }
                Some(_) | None => (None, [].as_slice()),
            };
        let loesungen = loesungen_aller(&m);
        let mut b = Bau {
            t: &mut t,
            geprueft: &geprueft,
            frage: &frage,
            namen: &namen,
            start,
            start_verletzt,
            guete: Guete::BestesVonStarts {
                starts: m.starts,
                gelaufen: m.gelaufen(),
                zulaessig: m.zulaessig(),
                verschiedene: m.verschiedene,
            },
            weitere: m.ergebnisse.iter().skip(1).map(|w| w.ziel).collect(),
            mehrdeutig: mehrdeutig(&m),
            start_ausserhalb,
            loesungen,
        };
        let ergebnis = b.ergebnis(&m.bestes, abgebrochen.then_some(frist))?;
        Ok(BestesAntwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            ziel: anfrage.ziel.clone(),
            richtung: anfrage.richtung,
            auslegungsfaelle: namen,
            ergebnis,
            verzeichnis: t.verzeichnis(),
        })
    }
}

/// Die optimierten Größen mit ihrem Suchbereich für den Kern.
fn variierte(
    anfrage: &BestesAnfrage,
    id: &dyn Fn(&GroesseName) -> Result<wirknetz_kern::GroesseId, BestesFehler>,
) -> Result<Vec<Variiert>, BestesFehler> {
    anfrage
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
        .collect()
}

/// Lösungen des Netzes über alle Starts.
fn loesungen_aller(m: &wirknetz_kern::Mehrergebnis) -> u64 {
    m.ausgaenge
        .iter()
        .map(|(_, a)| match a {
            Startausgang::Ergebnis(
                wirknetz_kern::Bestes::Gefunden(g) | wirknetz_kern::Bestes::Schrittgrenze(g),
            ) => g.loesungen,
            Startausgang::Ergebnis(wirknetz_kern::Bestes::NichtErfuellbar(n)) => n.loesungen,
            Startausgang::Uebersprungen(_) => 0,
        })
        .sum()
}

/// Namen der Auslegungsfälle (der Arbeitspunkt zuerst) und die Auslegungsfälle des Kerns.
fn auslegungsfaelle(
    anfrage: &BestesAnfrage,
    id: &dyn Fn(&GroesseName) -> Result<wirknetz_kern::GroesseId, BestesFehler>,
) -> Result<(Vec<String>, Vec<Auslegungsfall>), BestesFehler> {
    let mut namen = vec![ARBEITSPUNKT.to_owned()];
    let mut auslegungsfaelle = vec![Auslegungsfall::neu(ARBEITSPUNKT, Vec::new())];
    for l in &anfrage.auslegungsfaelle {
        if namen.contains(&l.name) {
            return Err(BestesFehler::AuslegungsfallDoppelt {
                auslegungsfall: l.name.clone(),
            });
        }
        let werte = l
            .werte
            .iter()
            .map(|(g, text)| {
                let wert = lies_zahl(&protokoll::dezimalpunkt(text)).map_err(|_| {
                    BestesFehler::AuslegungsfallUnlesbar {
                        auslegungsfall: l.name.clone(),
                        groesse: g.clone(),
                        eingabe: text.clone(),
                    }
                })?;
                Ok((id(g)?, wert))
            })
            .collect::<Result<Vec<_>, BestesFehler>>()?;
        namen.push(l.name.clone());
        auslegungsfaelle.push(Auslegungsfall::neu(l.name.clone(), werte));
    }
    Ok((namen, auslegungsfaelle))
}

/// Auslastung oder Abstand einer Bewertung.
fn nachweiswert(b: &wirknetz_kern::Bewertung) -> Nachweiswert {
    match b {
        wirknetz_kern::Bewertung::Auslastung(r) => Nachweiswert::Auslastung(r.auslastung()),
        wirknetz_kern::Bewertung::Abstand(s) => Nachweiswert::Abstand(s.abstand()),
    }
}

/// Wie schlecht ein Nachweis steht, zum Vergleich der Auslegungsfälle: größer ist maßgebend.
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

fn bereich(b: wirknetz_kern::Bereich) -> protokoll::Grenzen {
    protokoll::Grenzen {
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

/// Ein bindendes Ding mit den Namen der Frage; `namen` sind die Auslegungsfälle (der
/// Arbeitspunkt zuerst), `grenze` gibt den Wert eines Rands der Suche.
pub(crate) fn bindend(
    t: &mut Uebersetzer<'_>,
    namen: &[String],
    b: &wirknetz_kern::Bindend,
    grenze: impl Fn(GroesseId, wirknetz_kern::Rand) -> f64,
) -> Result<Bindend, FrageFehler> {
    let fallname = |k: usize| namen.get(k).cloned().unwrap_or_default();
    Ok(match b {
        wirknetz_kern::Bindend::Nachweis {
            block,
            auslegungsfall,
            preis,
        } => Bindend::Nachweis {
            block: t.b(*block)?,
            auslegungsfall: fallname(*auslegungsfall),
            preis: einfluss(*preis),
        },
        wirknetz_kern::Bindend::Rand {
            groesse,
            rand: r,
            preis,
            herkunft: h,
        } => {
            let wert = grenze(*groesse, *r);
            Bindend::Rand {
                groesse: t.g(*groesse)?,
                rand: rand(*r),
                herkunft: herkunft(*h),
                wert,
                preis: einfluss(*preis),
            }
        }
        wirknetz_kern::Bindend::Fallgrenze {
            block,
            auslegungsfall,
            fall,
            nachbar,
        } => Bindend::Fallgrenze {
            block: t.b(*block)?,
            auslegungsfall: fallname(*auslegungsfall),
            fall: t.fall(*block, *fall)?,
            nachbar: t.fall(*block, *nachbar)?,
        },
        wirknetz_kern::Bindend::Loesbarkeit {
            auslegungsfall,
            grenze,
        } => Bindend::Loesbarkeit {
            auslegungsfall: fallname(*auslegungsfall),
            grenze: match grenze {
                wirknetz_kern::Loesbarkeitsgrenze::Bereich { groesse, rand: r } => {
                    Loesbarkeitsgrenze::Bereich {
                        groesse: t.g(*groesse)?,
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

/// Baut die Teile der Antwort mit den Namen der Frage.
struct Bau<'a, 'g> {
    t: &'a mut Uebersetzer<'g>,
    geprueft: &'a GepruefteFrage<'a>,
    frage: &'a BestesFrage<'a, 'a>,
    namen: &'a [String],
    /// Ort am Arbeitspunkt, wenn er ein Start war.
    start: Option<&'a Suchort>,
    start_verletzt: &'a [wirknetz_kern::Verletzt],
    guete: Guete,
    weitere: Vec<f64>,
    /// Optimierte Größen, die zwischen den Orten des besten Ziels verschieden sind.
    mehrdeutig: Vec<GroesseId>,
    /// Optimierte Größen mit Wert am Arbeitspunkt außerhalb ihres Suchbereichs.
    start_ausserhalb: Vec<GroesseId>,
    loesungen: u64,
}

/// Die optimierten Größen, in denen sich die Orte des besten Zielwerts unterscheiden; leer,
/// wenn er nur an einem Ort liegt.
fn mehrdeutig(m: &wirknetz_kern::Mehrergebnis) -> Vec<GroesseId> {
    let Some(w) = m.ergebnisse.first() else {
        return Vec::new();
    };
    if w.eindeutigkeit == wirknetz_kern::Eindeutigkeit::Eindeutig {
        return Vec::new();
    }
    let Some(erster) = w.orte.first() else {
        return Vec::new();
    };
    erster
        .ort
        .frei()
        .iter()
        .enumerate()
        .filter(|&(i, &(_, x))| {
            w.orte.iter().any(|t| {
                t.ort
                    .frei()
                    .get(i)
                    .is_some_and(|&(_, y)| (y - x).abs() > 1e-4 * x.abs().max(y.abs()))
            })
        })
        .map(|(_, &(g, _))| g)
        .collect()
}

impl Bau<'_, '_> {
    /// Das Ergebnis am besten Ort; mit `frist` als abgebrochen nach dieser Zeit.
    fn ergebnis(
        &mut self,
        bestes: &wirknetz_kern::Bestes,
        frist: Option<Duration>,
    ) -> Result<BestesErgebnis, BestesFehler> {
        Ok(match bestes {
            wirknetz_kern::Bestes::Gefunden(g) | wirknetz_kern::Bestes::Schrittgrenze(g)
                if frist.is_some() =>
            {
                BestesErgebnis::Abgebrochen {
                    vorschlag: self.vorschlag(&g.ort, g.schritte)?,
                    sekunden: frist.map_or(0.0, |d| d.as_secs_f64()),
                }
            }
            wirknetz_kern::Bestes::Gefunden(g) => BestesErgebnis::Gefunden {
                vorschlag: self.vorschlag(&g.ort, g.schritte)?,
                bindend: g
                    .bindend
                    .iter()
                    .map(|x| self.bindend(x))
                    .collect::<Result<_, _>>()?,
            },
            wirknetz_kern::Bestes::Schrittgrenze(g) => BestesErgebnis::Schrittgrenze {
                vorschlag: self.vorschlag(&g.ort, g.schritte)?,
            },
            wirknetz_kern::Bestes::NichtErfuellbar(n) => BestesErgebnis::NichtErfuellbar {
                vorschlag: self.vorschlag(&n.ort, n.schritte)?,
                verletzt: self.verletzt(&n.verletzt)?,
            },
        })
    }

    /// Verletzte Nachweise mit den Namen der Frage.
    fn verletzt(&mut self, v: &[wirknetz_kern::Verletzt]) -> Result<Vec<Verletzt>, BestesFehler> {
        v.iter()
            .map(|v| {
                Ok(Verletzt {
                    block: self.t.b(v.block).map_err(frage_fehler)?,
                    auslegungsfall: self.auslegungsfall(v.auslegungsfall),
                    wert: nachweiswert(&v.bewertung),
                })
            })
            .collect()
    }

    fn auslegungsfall(&self, k: usize) -> String {
        self.namen.get(k).cloned().unwrap_or_default()
    }

    fn g(&mut self, id: GroesseId) -> Result<GroesseName, BestesFehler> {
        self.t.g(id).map_err(frage_fehler)
    }

    fn vorschlag(&mut self, ort: &Suchort, schritte: usize) -> Result<Vorschlag, BestesFehler> {
        let mut frei = Vec::with_capacity(ort.frei().len());
        for (i, &(g, nachher)) in ort.frei().iter().enumerate() {
            let vorher = self.start.and_then(|s| s.frei().get(i)).map(|&(_, x)| x);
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
            ziel_vorher: self.start.map(Suchort::ziel),
            ziel_nachher: ort.ziel(),
            zulaessig: ort.zulaessig(),
            start_verletzt: self.verletzt(self.start_verletzt)?,
            schritte,
            loesungen: self.loesungen,
            guete: self.guete,
            weitere: self.weitere.clone(),
            mehrdeutig: self
                .mehrdeutig
                .clone()
                .into_iter()
                .map(|g| self.g(g))
                .collect::<Result<_, _>>()?,
            start_ausserhalb: self
                .start_ausserhalb
                .clone()
                .into_iter()
                .map(|g| self.g(g))
                .collect::<Result<_, _>>()?,
            nachweise: self.nachweise(ort)?,
        })
    }

    /// Jeder Nachweis am Ort, im maßgebenden Auslegungsfall.
    fn nachweise(&mut self, ort: &Suchort) -> Result<Vec<Vorschlagsnachweis>, BestesFehler> {
        let mut je_block: Vec<(wirknetz_kern::Blockkennung, usize, Nachweiswert)> = Vec::new();
        let belegungen: Vec<&Belegung> = std::iter::once(ort.belegung())
            .chain(ort.weitere_auslegungsfaelle())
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
                    auslegungsfall: self.auslegungsfall(k),
                    wert,
                })
            })
            .collect()
    }

    fn bindend(&mut self, b: &wirknetz_kern::Bindend) -> Result<Bindend, BestesFehler> {
        let frage = self.frage;
        bindend(self.t, self.namen, b, |g, r| {
            frage.grenze(g, r).map_or(f64::NAN, |(x, _)| x)
        })
        .map_err(frage_fehler)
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
        K::FreieBereichOffen { name, .. } => BestesFehler::FreieBereichOffen { groesse: g(name) },
        K::FreieIstAchse { name, tabelle } => BestesFehler::FreieIstAchse {
            groesse: g(name),
            tabelle: tabelle.map(AuswahlName::neu),
        },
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
        K::KeinStartLoesbar { starts, erster } => BestesFehler::KeinStartLoesbar {
            starts,
            erster: Box::new(fehler(*erster)),
        },
        K::KeinAuslegungsfall => BestesFehler::Intern {
            text: t!("keine Auslegungsfälle", "no design cases").to_owned(),
        },
        K::AuslegungsfallBelegtFreie {
            auslegungsfall,
            name,
        } => BestesFehler::AuslegungsfallBelegtFreie {
            auslegungsfall,
            groesse: g(name),
        },
        K::AuslegungsfallBelegtUnbekannte {
            auslegungsfall,
            name,
        } => BestesFehler::AuslegungsfallBelegtUnbekannte {
            auslegungsfall,
            groesse: g(name),
        },
        K::AuslegungsfallNichtLoesbar {
            auslegungsfall,
            fehler,
        } => BestesFehler::AuslegungsfallNichtLoesbar {
            auslegungsfall,
            fehler: Box::new(rechen_fehler(&fehler)),
        },
        K::Intern(stelle) => BestesFehler::Intern {
            text: t!(
                format!("Annahme der Suche verletzt (an {stelle})"),
                format!("assumption of the search violated (at {stelle})")
            ),
        },
    }
}

/// Ein Fehler der Frage als Fehler der Suche.
fn frage_fehler(f: FrageFehler) -> BestesFehler {
    BestesFehler::Frage(Box::new(f))
}
