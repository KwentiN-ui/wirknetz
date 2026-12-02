//! Verlauf (Meilenstein 7): die gesuchten Größen über einer bekannten Größe.

use protokoll::{
    AmRand, Betroffen, FrageFehler, Kennung, Kreuzung, Liste, Tragweite, Tragweitengrenze,
    Uebergang, VERLAUF_PUNKTE, VerlaufAnfrage, VerlaufAntwort, VerlaufEnde, Verlaufspunkt,
};
use wirknetz_kern::{
    Einfluss, Ende, FAKTOR_OBEN_VORGABE, FAKTOR_UNTEN_VORGABE, Nachweiswert, Stelle, VerlaufFehler,
    Verlaufsfrage, Wirkform, lies_zahl,
};

use crate::abgleich::rand;
use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet, abstand, rechen_fehler, vorzeichen_fehlt};

impl Bestand {
    /// Bildet den Verlauf einer Frage über einer ihrer bekannten Größen, mit höchstens
    /// [`VERLAUF_PUNKTE`] Punkten.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], dazu: Größe nicht bekannt oder ohne
    /// Einfluss (Struktur), Faktoren unlesbar oder ungültig (Eingabe).
    pub fn verlauf(&self, anfrage: &VerlaufAnfrage) -> Result<VerlaufAntwort, FrageFehler> {
        let Vorbereitet {
            geladen,
            geprueft,
            belegung,
        } = self.bereite_vor(&anfrage.frage)?;
        let ueber = geladen
            .modell
            .groesse_id(anfrage.ueber.als_str())
            .ok_or_else(|| {
                FrageFehler::UnbekannteKennung(Kennung::Groesse(anfrage.ueber.clone()))
            })?;
        let (unten, oben) = faktoren(anfrage)?;
        let auftrag = Verlaufsfrage::neu(ueber)
            .mit_faktoren(unten, oben)
            .mit_punkten(VERLAUF_PUNKTE);
        let erster = wirknetz_kern::verlauf(&geprueft, &belegung, &auftrag)
            .map_err(|f| verlauf_fehler(&f, anfrage))?;
        // Endet eine Seite vor dem verlangten Rand, trifft das Raster den gelösten Bereich
        // nur mit wenigen Punkten: ein zweiter Lauf über genau diesen Bereich, mit derselben
        // Punktzahl. Die Enden (Art und Meldung) bleiben die des ersten Laufs.
        let zweiter = feiner_bereich(&erster, unten, oben).and_then(|(u, o)| {
            wirknetz_kern::verlauf(&geprueft, &belegung, &auftrag.mit_faktoren(u, o)).ok()
        });
        let enden = (erster.ende_unten().clone(), erster.ende_oben().clone());
        let verlauf = zweiter.unwrap_or(erster);

        let mut t = Uebersetzer::neu(geladen, geprueft.zusatzbloecke());
        let ende_unten = ende(&mut t, &enden.0)?;
        let ende_oben = ende(&mut t, &enden.1)?;
        let ueber = t.g(verlauf.ueber())?;
        let gesucht = geprueft
            .gesucht()
            .iter()
            .map(|id| t.g(*id))
            .collect::<Result<Vec<_>, _>>()?;
        let nachweise = geprueft
            .nachweise()
            .iter()
            .map(|id| t.b(*id))
            .collect::<Result<Vec<_>, _>>()?;
        let punkte = verlauf
            .punkte()
            .iter()
            .map(|p| {
                Ok(Verlaufspunkt {
                    faktor: faktor(p.stelle())?,
                    x: p.x(),
                    werte: p
                        .werte()
                        .iter()
                        .map(wirknetz_kern::Punktwert::wert)
                        .collect(),
                    exponenten: p
                        .werte()
                        .iter()
                        .map(|w| exponent(w.einfluss()))
                        .collect::<Result<_, _>>()?,
                    auslastungen: p.nachweise().iter().map(auslastung).collect(),
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let tragweiten = verlauf
            .tragweiten()
            .iter()
            .map(|w| {
                Ok(Tragweite {
                    gesucht: t.g(w.gesucht())?,
                    exponent: exponent(w.einfluss())?,
                    unten: grenze(w.unten())?,
                    oben: grenze(w.oben())?,
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let uebergaenge = verlauf
            .uebergaenge()
            .iter()
            .map(|u| {
                Ok(Uebergang {
                    block: t.b(u.block())?,
                    unten: kreuzung(u.unten())?,
                    oben: kreuzung(u.oben())?,
                    erste_ordnung: u.erste_ordnung().map(abstand).transpose()?,
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        Ok(VerlaufAntwort {
            ueber,
            gesucht,
            nachweise,
            punkte,
            ort: verlauf.ort_index(),
            ende_unten,
            ende_oben,
            tragweiten,
            uebergaenge,
            verzeichnis: t.verzeichnis(),
        })
    }
}

/// Faktoren des gelösten Bereichs, wenn eine Seite früh endet und der Bereich spürbar
/// enger ist als verlangt; sonst `None`.
fn feiner_bereich(v: &wirknetz_kern::Verlauf, unten: f64, oben: f64) -> Option<(f64, f64)> {
    let frueh = |e: &Ende| !matches!(e, Ende::Vollstaendig);
    if !frueh(v.ende_unten()) && !frueh(v.ende_oben()) {
        return None;
    }
    let u = v.punkte().first()?.stelle().faktor()?.min(1.0);
    let o = v.punkte().last()?.stelle().faktor()?.max(1.0);
    let breit = (oben / unten).ln();
    let eng = (o / u).ln();
    (eng > 1e-3 && eng < 0.99 * breit).then_some((u, o))
}

fn faktoren(anfrage: &VerlaufAnfrage) -> Result<(f64, f64), FrageFehler> {
    let Some((unten, oben)) = &anfrage.faktoren else {
        return Ok((FAKTOR_UNTEN_VORGABE, FAKTOR_OBEN_VORGABE));
    };
    let lies = |text: &String| {
        lies_zahl(text).map_err(|f| FrageFehler::EingabeUnlesbar {
            groesse: anfrage.ueber.clone(),
            eingabe: text.clone(),
            text: format!("Faktor des Verlaufs: {f}"),
        })
    };
    Ok((lies(unten)?, lies(oben)?))
}

fn verlauf_fehler(f: &VerlaufFehler, anfrage: &VerlaufAnfrage) -> FrageFehler {
    let text = f.to_string();
    match f {
        VerlaufFehler::NichtBekannt { .. } | VerlaufFehler::KeinEinfluss { .. } => {
            FrageFehler::Struktur {
                betroffen: Betroffen {
                    groessen: Liste::aus([anfrage.ueber.clone()]),
                    bloecke: Liste::aus(std::iter::empty()),
                },
                text,
            }
        }
        VerlaufFehler::FaktorenUngueltig { unten, oben } => FrageFehler::EingabeUnlesbar {
            groesse: anfrage.ueber.clone(),
            eingabe: format!("{unten} bis {oben}"),
            text,
        },
        // Verläufe über Werte bildet das Protokoll noch nicht ab.
        VerlaufFehler::WerteUngueltig { .. } | VerlaufFehler::SpanneUnpassend { .. } => {
            FrageFehler::EingabeUnlesbar {
                groesse: anfrage.ueber.clone(),
                eingabe: String::new(),
                text,
            }
        }
        VerlaufFehler::Ort(r) => rechen_fehler(r),
        VerlaufFehler::Punktzahl { .. } | VerlaufFehler::Intern => FrageFehler::Intern { text },
    }
}

/// Faktor einer Stelle; Stellen als Werte (über Größen mit Vorzeichen) zeigt die
/// Oberfläche noch nicht.
fn faktor(s: Stelle) -> Result<f64, FrageFehler> {
    match s {
        Stelle::Faktor(f) => Ok(f),
        Stelle::Wert(_) => Err(vorzeichen_fehlt()),
    }
}

/// Exponent eines Einflusses; andere Wirkformen zeigt die Oberfläche noch nicht.
fn exponent(e: Einfluss) -> Result<f64, FrageFehler> {
    match e.form() {
        Wirkform::Exponent => Ok(e.wert()),
        Wirkform::RelativJeEinheit | Wirkform::EinheitenJeRelativ | Wirkform::Steigung => {
            Err(vorzeichen_fehlt())
        }
    }
}

/// Auslastung eines Nachweises am Punkt; Abstände zeigt die Oberfläche noch nicht.
fn auslastung(n: &Nachweiswert) -> Option<f64> {
    match n {
        Nachweiswert::Auslastung(a) => Some(*a),
        Nachweiswert::Abstand(_) | Nachweiswert::NichtBewertbar => None,
    }
}

fn grenze(g: wirknetz_kern::Tragweitengrenze) -> Result<Tragweitengrenze, FrageFehler> {
    Ok(match g {
        wirknetz_kern::Tragweitengrenze::Bei(s) => Tragweitengrenze::Bei(faktor(s)?),
        wirknetz_kern::Tragweitengrenze::BisRandDesVerlaufs => Tragweitengrenze::BisRandDesVerlaufs,
    })
}

fn kreuzung(k: wirknetz_kern::Kreuzung) -> Result<Kreuzung, FrageFehler> {
    Ok(match k {
        wirknetz_kern::Kreuzung::Bei(s) => Kreuzung::Bei(faktor(s)?),
        wirknetz_kern::Kreuzung::KeinUebergangImVerlauf => Kreuzung::KeinUebergangImVerlauf,
    })
}

fn ende(t: &mut Uebersetzer<'_>, e: &Ende) -> Result<VerlaufEnde, FrageFehler> {
    let mut am_rand = |liste: &[wirknetz_kern::AmRand]| {
        liste
            .iter()
            .map(|r| {
                Ok(AmRand {
                    groesse: t.g(r.groesse())?,
                    rand: rand(r.rand()),
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()
    };
    Ok(match e {
        Ende::Vollstaendig => VerlaufEnde::Vollstaendig,
        Ende::BereichVonX => VerlaufEnde::BereichVonX,
        Ende::NichtLoesbar {
            stelle,
            erreicht,
            fehler,
            am_rand: liste,
        } => VerlaufEnde::NichtLoesbar {
            faktor: faktor(*stelle)?,
            erreicht: faktor(*erreicht)?,
            am_rand: am_rand(liste)?,
            fehler: rechen_fehler(fehler),
        },
        Ende::AstEndet {
            stelle,
            erreicht,
            am_rand: liste,
        } => VerlaufEnde::AstEndet {
            faktor: faktor(*stelle)?,
            erreicht: faktor(*erreicht)?,
            am_rand: am_rand(liste)?,
        },
    })
}
