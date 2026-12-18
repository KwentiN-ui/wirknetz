//! Verlauf (Meilenstein 7): die gesuchten Größen über einer bekannten Größe.

use protokoll::{
    AmRand, Betroffen, Blockkennung, FallName, Fallwechsel, FrageFehler, Groessenwert, Kennung,
    Kreuzung, Liste, Nachweiswert, NebenastAnfrage, Spanne, Stelle, Tragweite, Tragweitengrenze,
    Uebergang, VERLAUF_PUNKTE, VerlaufAnfrage, VerlaufAntwort, VerlaufEnde, Verlaufspunkt,
};
use wirknetz_kern::{Ende, GroesseId, Modell, VerlaufFehler, Verlaufsfrage, lies_zahl};

use crate::abgleich::rand;
use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet, abstand, einfluss, rechen_fehler};

impl Bestand {
    /// Bildet den Verlauf einer Frage über einer ihrer bekannten Größen, mit höchstens
    /// [`VERLAUF_PUNKTE`] Punkten.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], dazu: Größe nicht bekannt oder ohne
    /// Einfluss (Struktur), Spanne unlesbar, ungültig oder nicht zur Wertart passend
    /// (Eingabe).
    pub fn verlauf(&self, anfrage: &VerlaufAnfrage) -> Result<VerlaufAntwort, FrageFehler> {
        self.verlauf_mit_ast(anfrage, &[])
    }

    /// Der Verlauf auf dem Ast einer Nebenlösung ([`Bestand::weitere_loesungen`]): Die Werte
    /// der Unbekannten der Nebenlösung sind der Start des Orts. Löst der Ort nicht auf
    /// diesem Ast (anderer Wert oder nur mit weiterem Anlauf), ist das ein Fehler der
    /// Rechnung; der Ast fehlt dann im Bild.
    ///
    /// # Errors
    /// Wie [`Bestand::verlauf`], dazu `Rechnung`, wenn der Ort den Ast nicht trifft.
    pub fn verlauf_auf_ast(
        &self,
        anfrage: &NebenastAnfrage,
    ) -> Result<VerlaufAntwort, FrageFehler> {
        self.verlauf_mit_ast(&anfrage.verlauf, &anfrage.belegung)
    }

    /// Wie [`Bestand::verlauf`], aber schrittweise: erst grob, dann mit mehr Punkten dort,
    /// wo die Kurven sich am stärksten ändern (auf mehreren Fäden zugleich). Nach jeder
    /// Runde ruft sie `melde` mit dem Verlauf bis dahin auf; `false` bricht ab, und das
    /// Ergebnis ist der letzte gemeldete Verlauf. [`VERLAUF_PUNKTE`] ist die Höchstzahl der
    /// Punkte; ist der Verlauf glatt, genügen weniger.
    ///
    /// # Errors
    /// Wie [`Bestand::verlauf`].
    pub fn verlauf_schrittweise(
        &self,
        anfrage: &VerlaufAnfrage,
        melde: &mut dyn FnMut(&VerlaufAntwort) -> bool,
    ) -> Result<VerlaufAntwort, FrageFehler> {
        self.verlauf_mit_ast_und_melden(anfrage, &[], Some(melde))
    }

    fn verlauf_mit_ast(
        &self,
        anfrage: &VerlaufAnfrage,
        ast: &[Groessenwert],
    ) -> Result<VerlaufAntwort, FrageFehler> {
        self.verlauf_mit_ast_und_melden(anfrage, ast, None)
    }

    fn verlauf_mit_ast_und_melden(
        &self,
        anfrage: &VerlaufAnfrage,
        ast: &[Groessenwert],
        melde: Option<&mut dyn FnMut(&VerlaufAntwort) -> bool>,
    ) -> Result<VerlaufAntwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                mut belegung,
            },
            weggelassen,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let erwartet = setze_ast(geladen.modell(), &mut belegung, ast)?;
        let ueber = geladen
            .modell()
            .groesse_id(anfrage.ueber.als_str())
            .ok_or_else(|| {
                FrageFehler::UnbekannteKennung(Kennung::Groesse(anfrage.ueber.clone()))
            })?;
        let auftrag = mit_spanne(
            Verlaufsfrage::neu(ueber).mit_punkten(VERLAUF_PUNKTE),
            spanne(anfrage)?,
        );
        if let Some(melde) = melde {
            let mut letzte: Option<VerlaufAntwort> = None;
            let mut fehler: Option<FrageFehler> = None;
            let ergebnis = wirknetz_kern::verlauf_schrittweise(
                &geprueft,
                &belegung,
                &auftrag,
                &erwartet,
                &mut |v| match antwort_aus(
                    self,
                    anfrage,
                    geladen,
                    &geprueft,
                    &weggelassen,
                    v,
                    &(v.ende_unten().clone(), v.ende_oben().clone()),
                ) {
                    Ok(a) => {
                        let weiter = melde(&a);
                        letzte = Some(a);
                        weiter
                    }
                    Err(f) => {
                        fehler = Some(f);
                        false
                    }
                },
            );
            return match ergebnis {
                Ok(v) => {
                    let enden = (v.ende_unten().clone(), v.ende_oben().clone());
                    antwort_aus(self, anfrage, geladen, &geprueft, &weggelassen, &v, &enden)
                }
                Err(wirknetz_kern::VerlaufFehler::Abgebrochen) => match (fehler, letzte) {
                    (Some(f), _) => Err(f),
                    (None, Some(a)) => Ok(a),
                    (None, None) => Err(verlauf_fehler(
                        &wirknetz_kern::VerlaufFehler::Abgebrochen,
                        anfrage,
                    )),
                },
                Err(f) => Err(verlauf_fehler(&f, anfrage)),
            };
        }
        let rechne = |auftrag: &Verlaufsfrage| {
            wirknetz_kern::verlauf_auf_ast(&geprueft, &belegung, auftrag, &erwartet)
        };
        let erster = rechne(&auftrag).map_err(|f| verlauf_fehler(&f, anfrage))?;
        // Endet eine Seite vor dem verlangten Rand, trifft das Raster den gelösten Bereich
        // nur mit wenigen Punkten: ein zweiter Lauf über genau diesen Bereich, mit derselben
        // Punktzahl. Die Enden (Art und Meldung) bleiben die des ersten Laufs.
        let zweiter = feiner_bereich(&erster, geladen.modell(), ueber, auftrag.spanne())
            .and_then(|s| rechne(&mit_spanne(auftrag, s)).ok());
        let enden = (erster.ende_unten().clone(), erster.ende_oben().clone());
        let verlauf = zweiter.unwrap_or(erster);
        antwort_aus(
            self,
            anfrage,
            geladen,
            &geprueft,
            &weggelassen,
            &verlauf,
            &enden,
        )
    }
}

/// Der Verlauf als Antwort der Leitung.
fn antwort_aus(
    bestand: &Bestand,
    anfrage: &VerlaufAnfrage,
    geladen: &crate::bestand::Geladen,
    geprueft: &wirknetz_kern::GepruefteFrage<'_>,
    weggelassen: &crate::frage::Weggelassen,
    verlauf: &wirknetz_kern::Verlauf,
    enden: &(Ende, Ende),
) -> Result<VerlaufAntwort, FrageFehler> {
    let mut t = Uebersetzer::neu(geladen, geprueft);
    let ende_unten = ende(&mut t, &enden.0)?;
    let ende_oben = ende(&mut t, &enden.1)?;
    let (fallbloecke, namen, fallwechsel) = faelle(&mut t, verlauf)?;
    let ueber = t.g(verlauf.ueber())?;
    let gesucht = geprueft
        .gesucht_einzeln()
        .iter()
        .map(|id| t.g(*id))
        .collect::<Result<Vec<_>, _>>()?;
    let nachweise = geprueft
        .nachweise()
        .iter()
        .map(|id| t.b(*id))
        .collect::<Result<Vec<_>, _>>()?;
    let nicht_bewertet = weggelassen.auf_leitung(&mut t)?;
    let punkte = verlauf
        .punkte()
        .iter()
        .zip(namen)
        .map(|(p, faelle)| Verlaufspunkt {
            stelle: stelle(p.stelle()),
            x: p.x(),
            werte: p
                .werte()
                .iter()
                .map(wirknetz_kern::Punktwert::wert)
                .collect(),
            einfluesse: p.werte().iter().map(|w| einfluss(w.einfluss())).collect(),
            nachweise: p.nachweise().iter().map(nachweiswert).collect(),
            faelle,
        })
        .collect();
    let tragweiten = verlauf
        .tragweiten()
        .iter()
        .map(|w| {
            Ok(Tragweite {
                gesucht: t.g(w.gesucht())?,
                einfluss: einfluss(w.einfluss()),
                unten: grenze(w.unten()),
                oben: grenze(w.oben()),
            })
        })
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    let uebergaenge = verlauf
        .uebergaenge()
        .iter()
        .map(|u| {
            Ok(Uebergang {
                block: t.b(u.block())?,
                unten: kreuzung(u.unten()),
                oben: kreuzung(u.oben()),
                erste_ordnung: u.erste_ordnung().map(abstand),
            })
        })
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    Ok(VerlaufAntwort {
        rechenstand: bestand.rechenstand(&anfrage.frage.modell),
        ueber,
        gesucht,
        nachweise,
        nicht_bewertet,
        punkte,
        ort: verlauf.ort_index(),
        ende_unten,
        ende_oben,
        tragweiten,
        uebergaenge,
        fallbloecke,
        fallwechsel,
        verzeichnis: t.verzeichnis(),
    })
}

/// Schreibt die Werte einer Nebenlösung in die Belegung; gibt sie als erwarteten Stand des
/// Orts zurück.
fn setze_ast(
    modell: &Modell,
    belegung: &mut wirknetz_kern::Belegung,
    ast: &[Groessenwert],
) -> Result<Vec<(GroesseId, f64)>, FrageFehler> {
    ast.iter()
        .map(|w| {
            let id = modell.groesse_id(w.groesse.als_str()).ok_or_else(|| {
                FrageFehler::UnbekannteKennung(Kennung::Groesse(w.groesse.clone()))
            })?;
            belegung.setze(id, w.wert);
            Ok((id, w.wert))
        })
        .collect()
}

/// Fallblöcke des Verlaufs, der Fall je Punkt und Fallblock, die Fallwechsel.
type Faelle = (Vec<Blockkennung>, Vec<Vec<FallName>>, Vec<Fallwechsel>);

fn faelle(
    t: &mut Uebersetzer<'_>,
    verlauf: &wirknetz_kern::Verlauf,
) -> Result<Faelle, FrageFehler> {
    // Fallblöcke in der Reihenfolge, in der der Ort sie nennt.
    let fallbloecke: Vec<wirknetz_kern::Blockkennung> = verlauf
        .ort()
        .map(|p| {
            p.faelle()
                .iter()
                .map(|w| w.block)
                .take(protokoll::HOECHSTENS)
                .collect()
        })
        .unwrap_or_default();
    let mut namen = Vec::with_capacity(verlauf.punkte().len());
    for p in verlauf.punkte() {
        let faelle = fallbloecke
            .iter()
            .map(|b| {
                let nummer = p
                    .faelle()
                    .iter()
                    .find(|w| w.block == *b)
                    .map(|w| w.fall)
                    .ok_or_else(|| FrageFehler::Intern {
                        text: t!("Punkt des Verlaufs ohne Fall", "plot point without a case")
                            .to_owned(),
                    })?;
                t.fall(*b, nummer)
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        namen.push(faelle);
    }
    let fallwechsel = verlauf
        .fallwechsel()
        .iter()
        .take(protokoll::HOECHSTENS)
        .map(|w| {
            Ok(Fallwechsel {
                stelle: stelle(w.stelle()),
                block: t.b(w.block())?,
                von: t.fall(w.block(), w.von())?,
                nach: t.fall(w.block(), w.nach())?,
                punkt_unten: w.punkt_unten(),
            })
        })
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    let fallbloecke = fallbloecke
        .into_iter()
        .map(|b| t.b(b))
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    Ok((fallbloecke, namen, fallwechsel))
}

fn mit_spanne(auftrag: Verlaufsfrage, spanne: wirknetz_kern::Spanne) -> Verlaufsfrage {
    match spanne {
        wirknetz_kern::Spanne::Vorgabe => auftrag,
        wirknetz_kern::Spanne::Faktoren { unten, oben } => auftrag.mit_faktoren(unten, oben),
        wirknetz_kern::Spanne::Werte { von, bis } => auftrag.mit_werten(von, bis),
    }
}

/// Spanne des gelösten Bereichs, wenn eine Seite früh endet und der Bereich spürbar
/// enger ist als verlangt; sonst `None`.
fn feiner_bereich(
    v: &wirknetz_kern::Verlauf,
    modell: &Modell,
    ueber: GroesseId,
    verlangt: wirknetz_kern::Spanne,
) -> Option<wirknetz_kern::Spanne> {
    use wirknetz_kern::{FAKTOR_OBEN_VORGABE, FAKTOR_UNTEN_VORGABE, Spanne as S, Stelle as St};
    let frueh = |e: &Ende| !matches!(e, Ende::Vollstaendig);
    if !frueh(v.ende_unten()) && !frueh(v.ende_oben()) {
        return None;
    }
    let (erste, letzte) = (v.punkte().first()?.stelle(), v.punkte().last()?.stelle());
    match (erste, letzte) {
        (St::Faktor(u), St::Faktor(o)) => {
            let (vu, vo) = match verlangt {
                S::Faktoren { unten, oben } => (unten, oben),
                S::Werte { von, bis } => {
                    let x0 = v.ort()?.x();
                    ((von / x0).clamp(1e-3, 1.0), (bis / x0).max(1.0))
                }
                S::Vorgabe => (FAKTOR_UNTEN_VORGABE, FAKTOR_OBEN_VORGABE),
            };
            let (u, o) = (u.min(1.0), o.max(1.0));
            let eng = (o / u).ln();
            (eng > 1e-3 && eng < 0.99 * (vo / vu).ln()).then_some(S::Faktoren { unten: u, oben: o })
        }
        (St::Wert(u), St::Wert(o)) => {
            let x0 = v.ort()?.x();
            let (vu, vo) = match verlangt {
                S::Werte { von, bis } => (von, bis),
                S::Vorgabe | S::Faktoren { .. } => modell.groesse(ueber)?.bereich()?.spanne_um(x0),
            };
            let (u, o) = (u.min(x0), o.max(x0));
            let breit = vo - vu;
            let eng = o - u;
            (eng > 1e-3 * breit && eng < 0.99 * breit).then_some(S::Werte { von: u, bis: o })
        }
        _ => None,
    }
}

fn spanne(anfrage: &VerlaufAnfrage) -> Result<wirknetz_kern::Spanne, FrageFehler> {
    let lies = |text: &String, was: &str| {
        lies_zahl(&protokoll::dezimalpunkt(text)).map_err(|f| FrageFehler::EingabeUnlesbar {
            groesse: anfrage.ueber.clone(),
            eingabe: text.clone(),
            text: t!(
                format!("{was} des Verlaufs: {f}"),
                format!("{was} of the plot: {f}")
            ),
        })
    };
    Ok(match &anfrage.spanne {
        None => wirknetz_kern::Spanne::Vorgabe,
        Some(Spanne::Faktoren { unten, oben }) => wirknetz_kern::Spanne::Faktoren {
            unten: lies(unten, t!("Faktor", "Factor"))?,
            oben: lies(oben, t!("Faktor", "Factor"))?,
        },
        Some(Spanne::Werte { von, bis }) => wirknetz_kern::Spanne::Werte {
            von: lies(von, t!("Wert", "Value"))?,
            bis: lies(bis, t!("Wert", "Value"))?,
        },
    })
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
                fehlt: Vec::new(),
                text,
            }
        }
        VerlaufFehler::FaktorenUngueltig { unten, oben } => FrageFehler::EingabeUnlesbar {
            groesse: anfrage.ueber.clone(),
            eingabe: format!("{unten} bis {oben}"),
            text,
        },
        VerlaufFehler::WerteUngueltig { von, bis, .. } => FrageFehler::EingabeUnlesbar {
            groesse: anfrage.ueber.clone(),
            eingabe: format!("{von} bis {bis}"),
            text,
        },
        VerlaufFehler::SpanneUnpassend { .. } => FrageFehler::EingabeUnlesbar {
            groesse: anfrage.ueber.clone(),
            eingabe: match &anfrage.spanne {
                Some(Spanne::Faktoren { unten, oben }) => format!("{unten} – {oben}"),
                Some(Spanne::Werte { von, bis }) => format!("{von} – {bis}"),
                None => String::new(),
            },
            text,
        },
        VerlaufFehler::Ort(r) => rechen_fehler(r),
        VerlaufFehler::NichtAufDemAst
        | VerlaufFehler::Punktzahl { .. }
        | VerlaufFehler::Abgebrochen
        | VerlaufFehler::Intern(_) => FrageFehler::Intern { text },
    }
}

fn stelle(s: wirknetz_kern::Stelle) -> Stelle {
    match s {
        wirknetz_kern::Stelle::Faktor(f) => Stelle::Faktor(f),
        wirknetz_kern::Stelle::Wert(x) => Stelle::Wert(x),
    }
}

pub(crate) fn nachweiswert(n: &wirknetz_kern::Nachweiswert) -> Nachweiswert {
    match n {
        wirknetz_kern::Nachweiswert::Auslastung(a) => Nachweiswert::Auslastung(*a),
        wirknetz_kern::Nachweiswert::Abstand(d) => Nachweiswert::Abstand(*d),
        wirknetz_kern::Nachweiswert::NichtBewertbar => Nachweiswert::NichtBewertbar,
    }
}

fn grenze(g: wirknetz_kern::Tragweitengrenze) -> Tragweitengrenze {
    match g {
        wirknetz_kern::Tragweitengrenze::Bei(s) => Tragweitengrenze::Bei(stelle(s)),
        wirknetz_kern::Tragweitengrenze::BisRandDesVerlaufs => Tragweitengrenze::BisRandDesVerlaufs,
    }
}

fn kreuzung(k: wirknetz_kern::Kreuzung) -> Kreuzung {
    match k {
        wirknetz_kern::Kreuzung::Bei(s) => Kreuzung::Bei(stelle(s)),
        wirknetz_kern::Kreuzung::Zwischen { innen, aussen } => Kreuzung::Zwischen {
            innen: stelle(innen),
            aussen: stelle(aussen),
        },
        wirknetz_kern::Kreuzung::KeinUebergangImVerlauf => Kreuzung::KeinUebergangImVerlauf,
    }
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
            stelle: self::stelle(*stelle),
            erreicht: self::stelle(*erreicht),
            am_rand: am_rand(liste)?,
            fehler: rechen_fehler(fehler),
        },
        Ende::AstEndet {
            stelle,
            erreicht,
            am_rand: liste,
        } => VerlaufEnde::AstEndet {
            stelle: self::stelle(*stelle),
            erreicht: self::stelle(*erreicht),
            am_rand: am_rand(liste)?,
        },
    })
}
