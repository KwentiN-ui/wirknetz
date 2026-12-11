//! Rechengang (M11): Schritte, eingesetzte Formel und Näherung einer gesuchten Größe.

use std::collections::HashMap;

use protokoll::{
    Betroffen, Eingesetzt, Fallwahl, Formel, FormelStueck, FrageFehler, Grund, Gueltigkeit,
    Kennung, Liste, Naeherung, Paar, PunktName, RechengangAnfrage, RechengangAntwort, Schritt,
    Segmentwahl, Term,
};
use wirknetz_kern::{Ausdruck, GRENZE_EINGESETZT, GroesseId, Ort, Rechengang};

use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet, einfluss, rechen_fehler};
use crate::text::wertart;

/// Anfang und Ende einer Größe im geschriebenen Text einer Formel; Zeichen aus dem privaten
/// Bereich, die in keinem Namen und keiner Zahl vorkommen.
const AUF: char = '\u{E000}';
const ZU: char = '\u{E001}';

impl Bestand {
    /// Rechengang einer gesuchten Größe: rechnet die Frage wie [`Bestand::frage`] und
    /// stellt jeden Teil auf dem Weg der Größe nach seiner Unbekannten um.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`], dazu: Ziel unbekannt oder keine Unbekannte
    /// der Frage (Struktur).
    pub fn rechengang(
        &self,
        anfrage: &RechengangAnfrage,
    ) -> Result<RechengangAntwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let ziel = geladen
            .modell()
            .groesse_id(anfrage.ziel.als_str())
            .ok_or_else(|| {
                FrageFehler::UnbekannteKennung(Kennung::Groesse(anfrage.ziel.clone()))
            })?;
        let loesung = Ort::neu(&geprueft, &belegung)
            .and_then(Ort::loese)
            .map_err(|f| rechen_fehler(&f))?;
        let gang = Rechengang::aus(&loesung);
        let keine = || FrageFehler::Struktur {
            betroffen: Betroffen {
                groessen: Liste::aus([anfrage.ziel.clone()]),
                bloecke: Liste::aus(std::iter::empty()),
            },
            fehlt: Vec::new(),
            text: t!(
                format!("{} ist keine gesuchte Größe der Frage", anfrage.ziel),
                format!("{} is not a sought quantity of the question", anfrage.ziel)
            ),
        };
        let weg = gang.fuer(ziel).ok_or_else(keine)?;
        let eingesetzt = gang.eingesetzt(ziel).ok_or_else(keine)?;
        let naeherung = wirknetz_kern::Naeherung::aus(&loesung, ziel).ok_or_else(keine)?;

        let mut t = Uebersetzer::neu(geladen, &geprueft);
        let mut s = Schreiber {
            t: &mut t,
            gang: &gang,
            loesung: &loesung,
            bezug: anfrage.frage.start.clone(),
        };
        let schritte: Vec<Schritt> = weg
            .schritte()
            .iter()
            .take(protokoll::HOECHSTENS)
            .map(|x| s.schritt(x))
            .collect::<Result<_, _>>()?;
        let schritte = Liste::begrenzt(schritte, weg.schritte().len());
        let eingesetzt = match eingesetzt {
            wirknetz_kern::Eingesetzt::Geschlossen {
                ausdruck,
                gueltigkeit: g,
            } => Eingesetzt::Geschlossen {
                formel: s.formel(&ausdruck)?,
                gueltigkeit: s.gueltigkeit(&g)?,
            },
            wirknetz_kern::Eingesetzt::NichtGeschlossen { schritt } => {
                Eingesetzt::NichtGeschlossen {
                    schritt: s.schritt(&schritt)?,
                }
            }
            wirknetz_kern::Eingesetzt::ZuGross { knoten } => Eingesetzt::ZuGross {
                knoten,
                grenze: GRENZE_EINGESETZT,
            },
            wirknetz_kern::Eingesetzt::ProbeGescheitert => Eingesetzt::ProbeGescheitert,
        };
        let terme = naeherung
            .terme()
            .iter()
            .take(protokoll::HOECHSTENS)
            .map(|term| {
                Ok(Term {
                    groesse: t.g(term.groesse())?,
                    x0: term.x0(),
                    einfluss: einfluss(term.einfluss()),
                })
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        Ok(RechengangAntwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            ziel: t.g(ziel)?,
            schritte,
            eingesetzt,
            naeherung: Naeherung {
                z0: naeherung.z0(),
                wertart: wertart(naeherung.wertart()),
                terme: Liste::begrenzt(terme, naeherung.terme().len()),
            },
            verzeichnis: t.verzeichnis(),
        })
    }
}

/// Übersetzt Schritte und Formeln; eine Größe ist berechnet, wenn ein Schritt sie bestimmt.
struct Schreiber<'s, 'g> {
    t: &'s mut Uebersetzer<'g>,
    gang: &'s Rechengang,
    loesung: &'s wirknetz_kern::Loesung<'s, 's>,
    /// Der Bezug der Frage, für Schritte aus Stärke-Blöcken.
    bezug: Option<PunktName>,
}

impl Schreiber<'_, '_> {
    fn wert(&self, g: GroesseId) -> Result<f64, FrageFehler> {
        self.loesung.wert(g).ok_or_else(|| FrageFehler::Intern {
            text: t!(
                "Größe eines Schritts ohne gelösten Wert",
                "quantity of a step without a solved value"
            )
            .to_owned(),
        })
    }

    fn schritt(&mut self, s: &wirknetz_kern::Schritt) -> Result<Schritt, FrageFehler> {
        Ok(match s {
            wirknetz_kern::Schritt::Formel {
                groesse,
                block,
                ausdruck,
                gueltigkeit: g,
            } => Schritt::Formel {
                groesse: self.t.g(*groesse)?,
                wert: self.wert(*groesse)?,
                block: self.t.b(*block)?,
                formel: self.formel(ausdruck)?,
                gueltigkeit: self.gueltigkeit(g)?,
            },
            wirknetz_kern::Schritt::Numerisch {
                groesse,
                block,
                grund: g,
            } => Schritt::Numerisch {
                groesse: self.t.g(*groesse)?,
                wert: self.wert(*groesse)?,
                block: self.t.b(*block)?,
                grund: grund(*g),
            },
            wirknetz_kern::Schritt::Gemeinsam { paare } => Schritt::Gemeinsam {
                paare: paare
                    .iter()
                    .map(|(b, g)| {
                        Ok(Paar {
                            block: self.t.b(*b)?,
                            groesse: self.t.g(*g)?,
                            wert: self.wert(*g)?,
                        })
                    })
                    .collect::<Result<_, FrageFehler>>()?,
            },
        })
    }

    fn fallwahlen(
        &mut self,
        faelle: &[wirknetz_kern::Fallwahl],
    ) -> Result<Vec<Fallwahl>, FrageFehler> {
        faelle
            .iter()
            .map(|f| {
                Ok(Fallwahl {
                    fall: self.t.fall(f.block, f.fall)?,
                    block: self.t.b(f.block)?,
                })
            })
            .collect()
    }

    fn segmentwahlen(
        &mut self,
        segmente: &[wirknetz_kern::Segmentwahl],
    ) -> Result<Vec<Segmentwahl>, FrageFehler> {
        segmente
            .iter()
            .map(|w| {
                let ((von, _), (bis, _)) = self
                    .t
                    .kennlinie_von(w.block)
                    .and_then(|k| k.enden(w.segment))
                    .ok_or_else(|| FrageFehler::Intern {
                        text: t!("Segment ohne Kennlinie", "segment without a curve").to_owned(),
                    })?;
                Ok(Segmentwahl {
                    block: self.t.b(w.block)?,
                    von,
                    bis,
                })
            })
            .collect()
    }

    fn gueltigkeit(&mut self, g: &wirknetz_kern::Gueltigkeit) -> Result<Gueltigkeit, FrageFehler> {
        Ok(match g {
            wirknetz_kern::Gueltigkeit::Allgemein => Gueltigkeit::Allgemein,
            wirknetz_kern::Gueltigkeit::AstDesOrts => Gueltigkeit::AstDesOrts,
            wirknetz_kern::Gueltigkeit::ImFall {
                faelle,
                segmente,
                ast_des_orts,
            } => Gueltigkeit::ImFall {
                faelle: self.fallwahlen(faelle)?,
                segmente: self.segmentwahlen(segmente)?,
                ast_des_orts: *ast_des_orts,
            },
            wirknetz_kern::Gueltigkeit::NaheBezug {
                faelle,
                segmente,
                ast_des_orts,
            } => Gueltigkeit::NaheBezug {
                bezug: self.bezug.clone(),
                faelle: self.fallwahlen(faelle)?,
                segmente: self.segmentwahlen(segmente)?,
                ast_des_orts: *ast_des_orts,
            },
            wirknetz_kern::Gueltigkeit::FuerDieWahl { wahlen, dazu } => Gueltigkeit::FuerDieWahl {
                wahlen: wahlen
                    .iter()
                    .map(|w| self.t.wahl(*w))
                    .collect::<Result<_, _>>()?,
                dazu: Box::new(self.gueltigkeit(dazu)?),
            },
        })
    }

    /// Schreibt den Ausdruck mit Marken statt Namen und zerlegt den Text an den Marken.
    fn formel(&mut self, ausdruck: &Ausdruck) -> Result<Formel, FrageFehler> {
        let ids = ausdruck.groessen();
        let marken: HashMap<GroesseId, String> = ids
            .iter()
            .enumerate()
            .map(|(i, g)| (*g, format!("{AUF}{i}{ZU}")))
            .collect();
        let name = |g: GroesseId| marken.get(&g).map(String::as_str);
        let text = ausdruck.schreibe(&name).to_string();
        let mut stuecke = Vec::new();
        let mut rest = text.as_str();
        while let Some(anfang) = rest.find(AUF) {
            let (vor, ab) = rest.split_at(anfang);
            if !vor.is_empty() {
                stuecke.push(FormelStueck::Text(vor.to_owned()));
            }
            let ab = ab.trim_start_matches(AUF);
            let ende = ab.find(ZU).ok_or_else(fehlende_marke)?;
            let (nummer, nach) = ab.split_at(ende);
            let id = nummer
                .parse::<usize>()
                .ok()
                .and_then(|i| ids.get(i))
                .copied()
                .ok_or_else(fehlende_marke)?;
            let groesse = self.t.g(id)?;
            stuecke.push(if self.gang.schritt(id).is_some() {
                FormelStueck::Berechnet(groesse)
            } else {
                FormelStueck::Bekannt(groesse)
            });
            rest = nach.trim_start_matches(ZU);
        }
        if !rest.is_empty() {
            stuecke.push(FormelStueck::Text(rest.to_owned()));
        }
        Ok(Formel { stuecke })
    }
}

fn fehlende_marke() -> FrageFehler {
    FrageFehler::Intern {
        text: t!(
            "Formel ohne lesbare Marke einer Größe",
            "formula without a readable quantity mark"
        )
        .to_owned(),
    }
}

fn grund(g: wirknetz_kern::Grund) -> Grund {
    match g {
        wirknetz_kern::Grund::Mehrfach { anzahl } => Grund::Mehrfach { anzahl },
        wirknetz_kern::Grund::AndererAst => Grund::AndererAst,
        wirknetz_kern::Grund::ProbeGescheitert => Grund::ProbeGescheitert,
        wirknetz_kern::Grund::Knick => Grund::Knick,
        wirknetz_kern::Grund::KeineGleichung => Grund::KeineGleichung,
        // Verläufe zeigt der Rechengang noch nicht; der Kern rechnet sie in einem eigenen Teil.
        wirknetz_kern::Grund::Intern | wirknetz_kern::Grund::Verlauf => Grund::Intern,
    }
}
