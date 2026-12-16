//! Verläufe über einer Laufgröße (Scheibe 7): die gelösten Felder einer Frage als
//! [`Laufbild`] mit Kennzahlen, Nachweisen für alle Stellen und Bedingungen an Stellen.
//!
//! Der Kern liefert die Kurven ([`wirknetz_kern::Loesung::verlauf`]) und die ungünstigste
//! Stelle eines Nachweises. Kennstellen (`max`, `first`) und die Auslastung je Stelle wertet
//! der Dienst auf den Stützstellen der Kurven aus, ohne neu zu lösen: Die Formeln des Kerns
//! stehen in SI und lesen die Größen in ihren Einheiten, die Kurven sind in diesen Einheiten.

use protokoll::{
    BandAnfrage, Bandantwort, Bandgroesse, Bandherkunft, Bandkurve, Bandnachweis, FrageFehler,
    GeisterAnfrage, Geisterantwort, Geisterbild, Geisterkurve, Geisternachweis, Kennung, Laufband,
    Laufbedingung, Laufbewertung, Laufbild, Laufkurve, Laufmarke, Laufnachweis, Markenart,
};
use wirknetz_kern::{
    Ausdruck, Blockart, Blockkennung, Feldknoten, Feldkurve, Feldrolle, GroesseId, Inhalt, Kennart,
    LaufId, Loesung, Modell, Schwelle,
};

use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, loese};

/// Änderung der bekannten Größe für die Geisterkurven: 10 %.
const GEISTERSCHRITT: f64 = 0.1;

impl Bestand {
    /// Geisterkurven: wie sich die Verläufe der Frage ändern, wenn die bekannte Größe um
    /// 10 % steigt, in erster Näherung aus den Ableitungen des Kerns (ohne neues Lösen am
    /// geänderten Ort). Die Stützstellen sind die der [`Laufbild`]er der Antwort.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`]; die Größe unbekannt (Kennung).
    pub fn geister(&self, anfrage: &GeisterAnfrage) -> Result<Geisterantwort, FrageFehler> {
        let (voll, _) = self.bereite_vor_nachsichtig(&anfrage.frage)?;
        let modell = voll.geladen.modell();
        let bekannt = modell
            .groesse_id(anfrage.bekannt.als_str())
            .ok_or_else(|| {
                FrageFehler::UnbekannteKennung(Kennung::Groesse(anfrage.bekannt.clone()))
            })?;
        let (loesung, _) = loese(&voll)?;
        let mut t = Uebersetzer::neu(voll.geladen, &voll.geprueft);
        let wert = loesung.wert(bekannt).unwrap_or(0.0).abs();
        // Je relativer Änderung: 10 % sind 0,1; je Einheit: 10 % des Werts. Ohne sichtbare
        // Änderung (M hängt nicht von h ab) kein Geist.
        let schritt_fuer = |je_relativ: bool, x: &[f64], w: &[f64], dx: &[f64], dw: &[f64]| {
            let schritt = if je_relativ {
                GEISTERSCHRITT
            } else {
                GEISTERSCHRITT * wert
            };
            let groesst = |v: &[f64]| {
                v.iter()
                    .filter(|w| w.is_finite())
                    .fold(0.0_f64, |m, w| m.max(w.abs()))
            };
            let sichtbar = groesst(dx) * schritt > 1e-6 * groesst(x)
                || groesst(dw) * schritt > 1e-6 * groesst(w);
            (schritt != 0.0 && schritt.is_finite() && sichtbar).then_some(schritt)
        };
        let mut laeufe = Vec::new();
        for (lauf_id, lauf) in modell.laeufe().alle().iter() {
            let mut kurven = Vec::new();
            let gesucht = loesung.ort().frage().gesucht();
            for feld in modell.laeufe().felder(lauf_id) {
                // Nur gesuchte Verläufe stehen im Bild.
                if !gesucht.contains(&feld) {
                    continue;
                }
                let Some(a) = loesung
                    .verlauf_ableitungen(feld)
                    .and_then(|v| v.into_iter().find(|a| a.bekannt() == bekannt))
                else {
                    continue;
                };
                let Some(schritt) =
                    schritt_fuer(a.je_relativ(), a.x(), a.werte(), a.dx(), a.dwerte())
                else {
                    continue;
                };
                let auswahl = ausduennen(a.x());
                kurven.push(Geisterkurve {
                    feld: t.g(feld)?,
                    dx: mal(&auswahl, a.dx(), schritt),
                    dwerte: mal(&auswahl, a.dwerte(), schritt),
                });
            }
            let mut nachweise = Vec::new();
            for &block in loesung.ort().frage().nachweise() {
                let Some(a) = loesung.nachweis_ableitungen(block).and_then(|v| {
                    v.into_iter()
                        .find(|a| a.bekannt() == bekannt && a.lauf() == lauf_id)
                }) else {
                    continue;
                };
                let Some(schritt) =
                    schritt_fuer(a.je_relativ(), a.x(), a.werte(), a.dx(), a.dwerte())
                else {
                    continue;
                };
                let auswahl = ausduennen(a.x());
                nachweise.push(Geisternachweis {
                    block: t.b(block)?,
                    dx: mal(&auswahl, a.dx(), schritt),
                    dwerte: mal(&auswahl, a.dwerte(), schritt),
                });
            }
            if !kurven.is_empty() || !nachweise.is_empty() {
                laeufe.push(Geisterbild {
                    lauf: t.g(lauf.groesse())?,
                    kurven,
                    nachweise,
                });
            }
        }
        Ok(Geisterantwort {
            bekannt: anfrage.bekannt.clone(),
            laeufe,
        })
    }
}

/// Ausgewählte Stützstellen einer Ableitung, mal dem Schritt.
fn mal(auswahl: &[usize], v: &[f64], schritt: f64) -> Vec<f64> {
    auswahl
        .iter()
        .map(|&i| v.get(i).map_or(f64::NAN, |d| d * schritt))
        .collect()
}

/// Gleich verteilte Stellen des Bands über einem Bereich (dazu je Bruchstelle zwei).
const BANDPUNKTE: usize = 41;

impl Bestand {
    /// Das Band um die Verläufe der Frage: je Verlauf an [`BANDPUNKTE`] Stellen (und
    /// beiderseits jeder Bruchstelle) der kleinste und größte Wert, wenn die unsicheren
    /// Größen mit Bereich und die Größen über einem Bereich der Frage ihre Spannen
    /// durchlaufen (Ecken des Kastens, [`wirknetz_kern::verlaufsbaender`]). Ohne solche
    /// Größen ein leerer Kasten, ohne zu rechnen. Ein Band, das sich nicht rechnen lässt,
    /// steht als Satz in der Antwort.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`]; eine Größe unbekannt (Kennung).
    pub fn band(&self, anfrage: &BandAnfrage) -> Result<Bandantwort, FrageFehler> {
        let (voll, _) = self.bereite_vor_nachsichtig(&anfrage.frage)?;
        let modell = voll.geladen.modell();
        // Kasten: unsichere Größen mit Bereich, darüber die Bereiche der Frage.
        let mut kasten: Vec<(wirknetz_kern::Kastengroesse, Bandherkunft)> =
            wirknetz_kern::Unsichere::der_frage(&voll.geprueft, &voll.belegung, None)
                .kasten
                .into_iter()
                .map(|k| (k, Bandherkunft::Unsicher))
                .collect();
        for a in &anfrage.frage.bereiche {
            let id = modell.groesse_id(a.groesse.als_str()).ok_or_else(|| {
                FrageFehler::UnbekannteKennung(Kennung::Groesse(a.groesse.clone()))
            })?;
            let Some(k) = crate::frage::spanne(modell, id, a)
                .and_then(|(von, bis)| wirknetz_kern::Kastengroesse::neu(id, von, bis).ok())
            else {
                // Ohne Spanne meldet die Antwort über den Bereich den Fehler.
                continue;
            };
            kasten.retain(|(u, _)| u.groesse() != id);
            kasten.push((k, Bandherkunft::Bereich));
        }
        if kasten.is_empty() {
            return Ok(Bandantwort {
                kasten: Vec::new(),
                baender: Ok(Vec::new()),
            });
        }
        let (loesung, _) = loese(&voll)?;
        let vorlage = loesung.vorlage();
        let mut t = Uebersetzer::neu(voll.geladen, &voll.geprueft);
        let groessen: Vec<wirknetz_kern::Kastengroesse> = kasten.iter().map(|(k, _)| *k).collect();
        let mut laeufe = Vec::new();
        for (lauf_id, lauf) in modell.laeufe().alle().iter() {
            let felder: Vec<GroesseId> = modell
                .laeufe()
                .felder(lauf_id)
                .into_iter()
                .filter(|&f| loesung.verlauf(f).is_some())
                .collect();
            // Stützstellen wie im Laufbild (erste Kurve), Bänder nur für gesuchte Verläufe.
            let x = felder.first().and_then(|&f| loesung.verlauf(f));
            let felder: Vec<GroesseId> = felder
                .into_iter()
                .filter(|f| loesung.ort().frage().gesucht().contains(f))
                .collect();
            let Some(x) = x.map(|k| k.x().to_vec()) else {
                continue;
            };
            let nachweise: Vec<wirknetz_kern::Blockkennung> = voll.geprueft.nachweise().to_vec();
            if felder.is_empty() && nachweise.is_empty() {
                continue;
            }
            let baender = match wirknetz_kern::verlaufsbaender(
                &voll.geprueft,
                &voll.belegung,
                &groessen,
                &felder,
                &nachweise,
                &bandanteile(&x),
                Some(&vorlage),
            ) {
                Ok(b) => b,
                Err(f) => {
                    return Ok(Bandantwort {
                        kasten: bandkasten(&mut t, &kasten)?,
                        baender: Err(f.to_string()),
                    });
                }
            };
            laeufe.push(laufband(&mut t, &baender, lauf_id, lauf.groesse())?);
        }
        Ok(Bandantwort {
            kasten: bandkasten(&mut t, &kasten)?,
            baender: Ok(laeufe),
        })
    }
}

/// Die Bänder einer Laufgröße in Namen des Protokolls.
fn laufband(
    t: &mut Uebersetzer<'_>,
    baender: &wirknetz_kern::Verlaufsbaender,
    lauf_id: LaufId,
    lauf: GroesseId,
) -> Result<Laufband, FrageFehler> {
    let mut namen = |g: &[GroesseId]| g.iter().map(|&g| t.g(g)).collect::<Result<Vec<_>, _>>();
    let mut kurven = Vec::with_capacity(baender.verlaeufe.len());
    for b in &baender.verlaeufe {
        kurven.push(Bandkurve {
            feld: namen(&[b.feld()])?.remove(0),
            x: b.x().to_vec(),
            unten: b.unten().to_vec(),
            oben: b.oben().to_vec(),
            wirkende: namen(b.wirkende())?,
        });
    }
    let mut nachweise = Vec::new();
    for b in baender.nachweise.iter().filter(|b| b.lauf() == lauf_id) {
        nachweise.push(Bandnachweis {
            block: t.b(b.block())?,
            x: b.x().to_vec(),
            unten: b.unten().to_vec(),
            oben: b.oben().to_vec(),
            wirkende: b
                .wirkende()
                .iter()
                .map(|&g| t.g(g))
                .collect::<Result<_, _>>()?,
        });
    }
    Ok(Laufband {
        lauf: t.g(lauf)?,
        kurven,
        nachweise,
    })
}

/// Der Kasten des Bands in Namen des Protokolls.
fn bandkasten(
    t: &mut Uebersetzer<'_>,
    kasten: &[(wirknetz_kern::Kastengroesse, Bandherkunft)],
) -> Result<Vec<Bandgroesse>, FrageFehler> {
    kasten
        .iter()
        .map(|(k, herkunft)| {
            Ok(Bandgroesse {
                groesse: t.g(k.groesse())?,
                herkunft: *herkunft,
                von: k.von(),
                bis: k.bis(),
            })
        })
        .collect()
}

/// Anteile des Bereichs für das Band: [`BANDPUNKTE`] gleich verteilt, dazu je innerer
/// Bruchstelle der Stützstellen `x` eine Stelle knapp links und die Bruchstelle selbst
/// (der Kern liest dort den Wert rechts), damit Sprünge senkrecht bleiben.
fn bandanteile(x: &[f64]) -> Vec<f64> {
    #[expect(
        clippy::cast_precision_loss,
        reason = "Punktzahl klein, exakt als f64 darstellbar"
    )]
    let mut anteile: Vec<f64> = (0..BANDPUNKTE)
        .map(|i| i as f64 / (BANDPUNKTE - 1) as f64)
        .collect();
    if let (Some(&x0), Some(&x1)) = (x.first(), x.last())
        && x1 > x0
    {
        for b in bruchstellen(x) {
            let s = (b - x0) / (x1 - x0);
            anteile.extend([s - 1e-9, s]);
        }
    }
    anteile.retain(|s| (0.0..=1.0).contains(s));
    anteile.sort_by(f64::total_cmp);
    anteile.dedup();
    anteile
}

/// Größte Zahl an Stützstellen eines Laufbilds auf der Leitung; feinere Kurven werden
/// gleichmäßig ausgedünnt (Bruchstellen bleiben).
const HOECHSTENS: usize = 2000;

impl Uebersetzer<'_> {
    /// Die Laufbilder einer gelösten Frage, eines je Laufgröße mit gelösten Verläufen.
    pub(crate) fn laeufe(
        &mut self,
        loesung: &Loesung<'_, '_>,
        antwort: &wirknetz_kern::Antwort,
    ) -> Result<Vec<Laufbild>, FrageFehler> {
        let modell = self.modell();
        let gesucht = loesung.ort().frage().gesucht().to_vec();
        let mut bilder = Vec::new();
        for (lauf_id, lauf) in modell.laeufe().alle().iter() {
            let mut felder: Vec<GroesseId> = modell.laeufe().felder(lauf_id);
            // Gesuchte zuerst, in der Reihenfolge der Frage (die erste Kurve gibt die
            // Stützstellen vor).
            felder.sort_by_key(|f| gesucht.iter().position(|g| g == f).unwrap_or(usize::MAX));
            let kurven: Vec<Feldkurve> =
                felder.iter().filter_map(|&f| loesung.verlauf(f)).collect();
            let Some(erste) = kurven.first() else {
                continue;
            };
            let x = erste.x().to_vec();
            let kurven: Vec<&Feldkurve> =
                kurven.iter().filter(|k| k.x().len() == x.len()).collect();
            let auswahl = ausduennen(&x);
            let rechner = Stellenrechner {
                modell,
                loesung,
                lauf: lauf.groesse(),
                x: &x,
                kurven: &kurven,
            };
            let mut bild = Laufbild {
                lauf: self.g(lauf.groesse())?,
                x: auswahl.iter().filter_map(|&i| x.get(i).copied()).collect(),
                kurven: Vec::with_capacity(kurven.len()),
                marken: Vec::new(),
                nachweise: Vec::new(),
                bedingungen: Vec::new(),
                bruchstellen: bruchstellen(&x),
                skizzen: skizzenstreifen(modell, loesung, lauf.groesse()),
            };
            let stufen = stufen(modell, lauf_id);
            // Gezeigt werden nur die gesuchten Verläufe; die übrigen braucht der Rechner für
            // Nachweise und Kennzahlen.
            for k in kurven.iter().filter(|k| gesucht.contains(&k.feld())) {
                bild.kurven.push(Laufkurve {
                    feld: self.g(k.feld())?,
                    stufe: stufen.iter().find(|(f, _)| *f == k.feld()).map(|(_, s)| *s),
                    werte: auswahl
                        .iter()
                        .map(|&i| k.werte().get(i).copied().unwrap_or(f64::NAN))
                        .collect(),
                });
            }
            self.bezuege(&rechner, lauf_id, &mut bild)?;
            let gezeigt = &bild.kurven;
            bild.marken.retain(|m| {
                m.feld
                    .as_ref()
                    .is_none_or(|f| gezeigt.iter().any(|k| &k.feld == f))
            });
            for n in antwort.nachweise() {
                let Some(inhalt) = self.inhalt(n.block()) else {
                    continue;
                };
                let Inhalt::Ungleichung { links, rechts } = inhalt else {
                    continue;
                };
                if !rechner.liest_lauf(links) && !rechner.liest_lauf(rechts) {
                    continue;
                }
                let bewertung = match n.bewertung() {
                    Ok(wirknetz_kern::Bewertung::Abstand(_)) => Laufbewertung::Abstand,
                    _ => Laufbewertung::Auslastung,
                };
                let werte = auswahl
                    .iter()
                    .map(|&i| {
                        let l = rechner.an(links, i).unwrap_or(f64::NAN);
                        let r = rechner.an(rechts, i).unwrap_or(f64::NAN);
                        match bewertung {
                            Laufbewertung::Auslastung => l / r,
                            Laufbewertung::Abstand => r - l,
                        }
                    })
                    .collect();
                bild.nachweise.push(Laufnachweis {
                    block: self.b(n.block())?,
                    bewertung,
                    werte,
                    stelle: n.stelle(),
                });
            }
            if bild.kurven.is_empty() && bild.nachweise.is_empty() {
                continue;
            }
            bilder.push(bild);
        }
        Ok(bilder)
    }

    fn inhalt(&self, block: Blockkennung) -> Option<&Inhalt> {
        match block {
            Blockkennung::Modell(id) => self.modell().block(id).map(wirknetz_kern::Block::inhalt),
            Blockkennung::Zusatz(_) => None,
        }
    }

    /// Bedingungen an Stellen und Kennzahlen aus den Blöcken, die die Verläufe der
    /// Laufgröße lesen.
    fn bezuege(
        &mut self,
        r: &Stellenrechner<'_, '_>,
        lauf: LaufId,
        bild: &mut Laufbild,
    ) -> Result<(), FrageFehler> {
        let modell = self.modell();
        for (id, block) in modell.bloecke().iter() {
            if !matches!(modell.feldsystem().blockart(id), Blockart::Bezug(l) if l.contains(&lauf))
            {
                continue;
            }
            let Inhalt::Gleichung { links, rechts } = block.inhalt() else {
                continue;
            };
            let kennung = Blockkennung::Modell(id);
            // Bedingung: eine Seite ist ein Stellenwert, die andere enthält keinen Verlauf.
            for (seite, andere) in [(links, rechts), (rechts, links)] {
                if let Some((feld, ordnung, an)) = stellenwert(seite)
                    && !andere.hat_feldknoten()
                    && let Some(stelle) = r.stelle(an)
                {
                    bild.bedingungen.push(Laufbedingung {
                        block: self.b(kennung)?,
                        feld: self.g(feld)?,
                        ordnung,
                        stelle,
                    });
                }
            }
            // Kennzahlen: alle Feldknoten des Blocks, die eine Stelle haben.
            let mut knoten = Vec::new();
            sammle(links, &mut knoten);
            sammle(rechts, &mut knoten);
            let traeger = traeger(links, rechts);
            for k in knoten {
                let Some((art, feld, stelle)) = r.kennstelle(k) else {
                    continue;
                };
                let groesse = match traeger {
                    Some(g) if !matches!(art, Markenart::Sprung) => r
                        .loesung
                        .wert(g)
                        .map(|w| Ok::<_, FrageFehler>((self.g(g)?, w)))
                        .transpose()?,
                    _ => None,
                };
                let knapp = matches!(art, Markenart::Groesster | Markenart::Kleinster)
                    .then(|| {
                        r.loesung
                            .knappe_extreme()
                            .iter()
                            .find(|k| k.block() == kennung)
                            .map(wirknetz_kern::Knappesextrem::abstand)
                    })
                    .flatten();
                bild.marken.push(Laufmarke {
                    block: self.b(kennung)?,
                    art,
                    feld: feld.map(|f| self.g(f)).transpose()?,
                    stelle,
                    groesse,
                    knapp,
                });
            }
        }
        bild.bedingungen
            .sort_by(|a, b| a.stelle.total_cmp(&b.stelle));
        Ok(())
    }
}

/// Wertet Formeln an den Stützstellen der Kurven aus.
struct Stellenrechner<'a, 'l> {
    modell: &'a Modell,
    loesung: &'a Loesung<'l, 'l>,
    lauf: GroesseId,
    x: &'a [f64],
    kurven: &'a [&'a Feldkurve],
}

impl Stellenrechner<'_, '_> {
    /// Ob ein Ausdruck einen Verlauf oder die Laufgröße liest.
    fn liest_lauf(&self, a: &Ausdruck) -> bool {
        a.hat_feldknoten()
            || a.groessen()
                .iter()
                .any(|g| *g == self.lauf || self.kurven.iter().any(|k| k.feld() == *g))
    }

    /// Wert (SI) eines Ausdrucks ohne Feldknoten an der Stützstelle `i`.
    fn an(&self, a: &Ausdruck, i: usize) -> Option<f64> {
        let x = *self.x.get(i)?;
        let v = a.wert(&|g| {
            if g == self.lauf {
                return Some(x);
            }
            if let Some(k) = self.kurven.iter().find(|k| k.feld() == g) {
                return k.werte().get(i).copied();
            }
            if self.modell.feldrolle(g).is_some() {
                return None;
            }
            self.loesung.wert(g)
        })?;
        v.is_finite().then_some(v)
    }

    /// Eine Stelle aus einem skalaren Ausdruck (SI) in der Einheit der Laufgröße.
    fn stelle(&self, a: &Ausdruck) -> Option<f64> {
        let si = a.wert(&|g| self.loesung.wert(g))?;
        let e = self.modell.groesse(self.lauf)?.gelesene_einheit()?;
        let x = (si - e.versatz()) / e.faktor();
        x.is_finite().then_some(x)
    }

    /// Die genaue Stelle einer Kennzahl aus dem Kern (ein Knoten des Gitters), wenn sie
    /// auf dieser Laufgröße liegt.
    fn kennort(&self, k: &Feldknoten) -> Option<f64> {
        let o = self.loesung.kennort(k)?;
        let hier = self.modell.feldrolle(self.lauf)?.lauf();
        (o.lauf() == hier && o.ort().is_finite()).then(|| o.ort())
    }

    /// Art, Verlauf und Stelle einer Kennzahl. Die Stelle kommt genau aus dem Kern; nur
    /// wenn er keine meldet, wird sie auf den Stützstellen gesucht.
    fn kennstelle(&self, k: &Feldknoten) -> Option<(Markenart, Option<GroesseId>, f64)> {
        let (art, feld, gesucht) = self.gesuchte_kennstelle(k)?;
        Some((art, feld, self.kennort(k).unwrap_or(gesucht)))
    }

    /// Art, Verlauf und Stelle einer Kennzahl, auf den Stützstellen gesucht.
    fn gesuchte_kennstelle(&self, k: &Feldknoten) -> Option<(Markenart, Option<GroesseId>, f64)> {
        match k {
            Feldknoten::Kennwert { art, verlauf } => {
                let werte: Vec<(usize, f64)> = (0..self.x.len())
                    .filter_map(|i| self.an(verlauf, i).map(|v| (i, v)))
                    .collect();
                let gross = matches!(art, Kennart::Max | Kennart::ArgMax);
                let (i, _) = werte.into_iter().max_by(|a, b| {
                    if gross {
                        a.1.total_cmp(&b.1)
                    } else {
                        b.1.total_cmp(&a.1)
                    }
                })?;
                let art = match art {
                    Kennart::Max => Markenart::Groesster,
                    Kennart::Min => Markenart::Kleinster,
                    Kennart::ArgMax => Markenart::OrtGroesster,
                    Kennart::ArgMin => Markenart::OrtKleinster,
                };
                Some((art, self.ein_feld(verlauf), *self.x.get(i)?))
            }
            Feldknoten::Erste {
                links,
                schwelle,
                rechts,
            } => {
                let gilt = |i: usize| -> Option<bool> {
                    let l = self.an(links, i)?;
                    let r = self.an(rechts, i)?;
                    Some(match schwelle {
                        Schwelle::AbGleich => l >= r,
                        Schwelle::Ueber => l > r,
                        Schwelle::BisGleich => l <= r,
                        Schwelle::Unter => l < r,
                    })
                };
                let i = (0..self.x.len()).find(|&i| gilt(i) == Some(true))?;
                // Linear zwischen der letzten Stelle ohne und der ersten mit Treffer.
                let x = match i.checked_sub(1) {
                    Some(j) => {
                        let d = |n: usize| Some(self.an(links, n)? - self.an(rechts, n)?);
                        let (dj, di) = (d(j)?, d(i)?);
                        let (xj, xi) = (*self.x.get(j)?, *self.x.get(i)?);
                        if (di - dj).abs() > 0.0 {
                            xj + (xi - xj) * (-dj / (di - dj)).clamp(0.0, 1.0)
                        } else {
                            xi
                        }
                    }
                    None => *self.x.get(i)?,
                };
                let feld = self.ein_feld(links).or_else(|| self.ein_feld(rechts));
                Some((Markenart::Erste, feld, x))
            }
            Feldknoten::Sprung { feld, an } => {
                Some((Markenart::Sprung, Some(*feld), self.stelle(an)?))
            }
            Feldknoten::Ableitung { .. }
            | Feldknoten::Stelle { .. }
            | Feldknoten::Abtastung { .. }
            | Feldknoten::Integral { .. } => None,
        }
    }

    /// Der einzige Verlauf, den ein Ausdruck liest; `None` bei keinem oder mehreren.
    fn ein_feld(&self, a: &Ausdruck) -> Option<GroesseId> {
        let mut felder: Vec<GroesseId> = a
            .groessen()
            .into_iter()
            .filter(|g| matches!(self.modell.feldrolle(*g), Some(Feldrolle::Feld(_))))
            .collect();
        felder.dedup();
        match felder.as_slice() {
            [f] => Some(*f),
            _ => None,
        }
    }
}

/// Stufe jedes Verlaufs in der Kette der Ableitungen: Aus `der(a, n) = …b…` folgt
/// `stufe(b) = stufe(a) + n`, ausgehend von Verläufen, die nie rechts einer solchen
/// Gleichung stehen.
fn stufen(modell: &Modell, lauf: LaufId) -> Vec<(GroesseId, u8)> {
    let feldbloecke: Vec<wirknetz_kern::BlockId> = modell
        .feldsystem()
        .netze_von_lauf(lauf)
        .flat_map(|(_, s)| s.feldbloecke().iter().copied())
        .collect();
    // Kanten (a, n, b): b ist n-te Ableitung von a.
    let mut kanten: Vec<(GroesseId, u8, GroesseId)> = Vec::new();
    for &id in &feldbloecke {
        let Some(Inhalt::Gleichung { links, rechts }) =
            modell.block(id).map(wirknetz_kern::Block::inhalt)
        else {
            continue;
        };
        for (seite, andere) in [(links, rechts), (rechts, links)] {
            let Ausdruck::Feld(k) = roh(seite) else {
                continue;
            };
            let Feldknoten::Ableitung { feld, ordnung, .. } = &**k else {
                continue;
            };
            for g in andere.groessen() {
                if g != *feld
                    && matches!(modell.feldrolle(g), Some(Feldrolle::Feld(l)) if l == lauf)
                {
                    kanten.push((*feld, ordnung.get(), g));
                }
            }
        }
    }
    let felder = modell.laeufe().felder(lauf);
    let mut stufe: Vec<(GroesseId, u8)> = felder
        .iter()
        .filter(|f| {
            kanten.iter().any(|(a, _, _)| a == *f) && !kanten.iter().any(|(_, _, b)| b == *f)
        })
        .map(|f| (*f, 0))
        .collect();
    // Höchstens so viele Runden wie Verläufe: Kreise brechen ab.
    for _ in 0..felder.len() {
        let mut neu = false;
        for (a, n, b) in &kanten {
            let Some(sa) = stufe.iter().find(|(f, _)| f == a).map(|(_, s)| *s) else {
                continue;
            };
            if !stufe.iter().any(|(f, _)| f == b) {
                stufe.push((*b, sa.saturating_add(*n)));
                neu = true;
            }
        }
        if !neu {
            break;
        }
    }
    stufe
}

/// Ohne Umrechnung: der innere Ausdruck.
fn roh(a: &Ausdruck) -> &Ausdruck {
    match a {
        Ausdruck::Umgerechnet { innen, .. } => roh(innen),
        andere => andere,
    }
}

/// `w(a)` oder `der(w, n)(a)`: Verlauf, Ordnung und Stelle.
fn stellenwert(a: &Ausdruck) -> Option<(GroesseId, u8, &Ausdruck)> {
    let Ausdruck::Feld(k) = roh(a) else {
        return None;
    };
    let Feldknoten::Stelle { verlauf, an } = &**k else {
        return None;
    };
    match roh(verlauf) {
        Ausdruck::Groesse(g) => Some((*g, 0, an)),
        Ausdruck::Feld(innen) => match &**innen {
            Feldknoten::Ableitung { feld, ordnung, .. } => Some((*feld, ordnung.get(), an)),
            _ => None,
        },
        _ => None,
    }
}

/// Die Größe, die eine Kennzahl trägt: eine Seite ist nur eine Größe, die andere nur ein
/// Feldknoten.
fn traeger(links: &Ausdruck, rechts: &Ausdruck) -> Option<GroesseId> {
    for (g, k) in [(links, rechts), (rechts, links)] {
        if let (Ausdruck::Groesse(g), Ausdruck::Feld(_)) = (roh(g), roh(k)) {
            return Some(*g);
        }
    }
    None
}

/// Alle Feldknoten eines Ausdrucks, äußere zuerst.
fn sammle<'a>(a: &'a Ausdruck, aus: &mut Vec<&'a Feldknoten>) {
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::Pi
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Groesse(_) => {}
        Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) | Ausdruck::Umgerechnet { innen: x, .. } => {
            sammle(x, aus);
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => {
            sammle(x, aus);
            sammle(y, aus);
        }
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => {
            for t in [links, rechts, dann, sonst] {
                sammle(t, aus);
            }
        }
        Ausdruck::Feld(k) => aus.push(k),
    }
}

/// Innere Stellen, die doppelt vorkommen (links und rechts eines Abschnittsendes), und an
/// denen eine Kurve springen darf.
fn bruchstellen(x: &[f64]) -> Vec<f64> {
    let mut aus: Vec<f64> = x
        .windows(2)
        .enumerate()
        .filter_map(|(i, w)| match w {
            [a, b] if i > 0 && i + 2 < x.len() && a.to_bits() == b.to_bits() => Some(*a),
            _ => None,
        })
        .collect();
    aus.dedup();
    aus
}

/// Indizes der Stützstellen auf der Leitung: alle, oder gleichmäßig ausgedünnt mit allen
/// doppelten Stellen und beiden Enden.
fn ausduennen(x: &[f64]) -> Vec<usize> {
    if x.len() <= HOECHSTENS {
        return (0..x.len()).collect();
    }
    let schritt = x.len().div_ceil(HOECHSTENS);
    (0..x.len())
        .filter(|&i| {
            i % schritt == 0
                || i + 1 == x.len()
                || x.get(i + 1) == x.get(i)
                || (i > 0 && x.get(i - 1) == x.get(i))
        })
        .collect()
}

/// Stützstellen eines Wegs: Bogenlänge (mal `faktor`, in der Einheit der Laufgröße) und Lage.
/// Dicht genug für die Marke; die Wegpunkte sind immer dabei.
fn weg_stuetzen(
    skizze: &wirknetz_kern::werkzeug::Skizze,
    weg: &str,
    lagen: &[[f64; 2]],
    faktor: f64,
) -> Vec<(f64, [f64; 2])> {
    const SCHRITTE: usize = 240;
    let Some(gesamt) = skizze.weg_laenge(weg, lagen) else {
        return Vec::new();
    };
    let mut stellen: Vec<f64> = (0..=SCHRITTE)
        .map(|i| {
            gesamt * f64::from(u32::try_from(i).unwrap_or(0))
                / f64::from(u32::try_from(SCHRITTE).unwrap_or(1))
        })
        .collect();
    stellen.extend(skizze.weg_grenzen(weg, lagen).unwrap_or_default());
    stellen.sort_by(f64::total_cmp);
    stellen.dedup();
    stellen
        .into_iter()
        .filter_map(|s| {
            let st = skizze.weg_stelle(weg, lagen, s)?;
            Some((s * faktor, st.lage))
        })
        .collect()
}

/// Die Skizzen, die Größen des Modells über der Laufgröße `lauf` abtasten, in der Lage der
/// Antwort: Kontur und Punkte als `[z, y]` in der Einheit der Laufgröße, `z` ab dem
/// Bezugspunkt gezählt. Koordinaten, die die Lösung nicht kennt, nimmt es aus der Zeichnung.
#[expect(
    clippy::too_many_lines,
    reason = "Lage, Einheit, Kontur und Weg der Reihe nach"
)]
fn skizzenstreifen(
    modell: &Modell,
    loesung: &Loesung<'_, '_>,
    lauf: GroesseId,
) -> Vec<protokoll::Laufskizze> {
    use wirknetz_kern::Skizzenachse;
    let lauf_einheit = modell.groesse(lauf).and_then(|g| {
        wirknetz_kern::einheit::lies(if g.einheit().is_empty() {
            "1"
        } else {
            g.einheit()
        })
        .ok()
    });
    let mut aus: Vec<protokoll::Laufskizze> = Vec::new();
    for a in modell.abtastungen() {
        if a.lauf() != Some(lauf) || a.achse() == Skizzenachse::Y {
            continue;
        }
        let polar = a.achse() == Skizzenachse::Winkel;
        let funktion = a.funktion().name().to_owned();
        let bezug = a.bezugspunkt().map(str::to_owned);
        let wegname = if a.achse() == Skizzenachse::Weg {
            a.weg().map(str::to_owned)
        } else {
            None
        };
        if let Some(s) = aus.iter_mut().find(|s| {
            s.name == a.skizze()
                && s.bezug == bezug
                && s.weg.as_ref().map(|w| &w.name) == wegname.as_ref()
        }) {
            if !s.funktionen.contains(&funktion) {
                s.funktionen.push(funktion);
            }
            continue;
        }
        let Some(eintrag) = modell.werkzeug(a.skizze()) else {
            continue;
        };
        let wirknetz_kern::werkzeug::Werkzeugblock::Skizze(skizze) = &eintrag.block;
        let skizzen_einheit = eintrag
            .kopf
            .einheit
            .as_deref()
            .and_then(|e| wirknetz_kern::einheit::lies(e).ok());
        // Die inneren Größen der Skizze stehen in der Einheit der Skizze.
        let start: Vec<f64> = eintrag
            .groessen
            .iter()
            .map(|&g| {
                modell
                    .groesse(g)
                    .and_then(wirknetz_kern::modell::Groesse::start)
                    .unwrap_or(0.0)
            })
            .collect();
        let x: Vec<f64> = eintrag
            .groessen
            .iter()
            .zip(&start)
            .map(|(&g, &st)| loesung.wert(g).unwrap_or(st))
            .collect();
        let lagen = crate::werkzeug::punktlagen(skizze, &x);
        // Von der Einheit der Skizze in die der Laufgröße.
        let faktor = match (&skizzen_einheit, &lauf_einheit) {
            (Some(s), Some(l)) => s.in_si(1.0) / l.in_si(1.0),
            _ => 1.0,
        };
        let null = a
            .bezugspunkt()
            .and_then(|n| skizze.punkte().iter().position(|p| p.name == n))
            .and_then(|i| lagen.get(i))
            .map_or(0.0, |l| l[0]);
        let nach = |p: [f64; 2]| {
            if polar {
                // Um einen Punkt: die Skizze, wie sie ist, in ihrer Einheit.
                p
            } else if eintrag.kopf.einheit_y.is_some() {
                // Zwei Einheiten: y bleibt in der eigenen Einheit (`einheit_y`).
                [(p[0] - null) * faktor, p[1]]
            } else {
                [(p[0] - null) * faktor, p[1] * faktor]
            }
        };
        let mitte = a
            .bezugspunkt()
            .and_then(|n| skizze.punkte().iter().position(|p| p.name == n))
            .and_then(|i| lagen.get(i))
            .copied();
        // Ein Weg: die Stützstellen der Bogenlänge für die Marke (Skizze unverzerrt).
        let weg = wegname.as_ref().map(|n| protokoll::Laufweg {
            name: n.clone(),
            stuetzen: weg_stuetzen(skizze, n, &lagen, faktor),
        });
        let polar = polar || weg.is_some();
        let nach = |p: [f64; 2]| if weg.is_some() { p } else { nach(p) };
        aus.push(protokoll::Laufskizze {
            name: a.skizze().to_owned(),
            bezug,
            umriss: crate::werkzeug::skizzenzuege(skizze, &lagen)
                .into_iter()
                .map(|z| z.into_iter().map(nach).collect())
                .collect(),
            punkte: skizze
                .punkte()
                .iter()
                .zip(&lagen)
                .map(|(p, l)| (p.name.clone(), nach(*l)[0]))
                .collect(),
            funktionen: vec![funktion],
            polar: if polar && weg.is_none() { mitte } else { None },
            weg,
            einheit_y: eintrag.kopf.einheit_y.clone(),
        });
    }
    aus
}
