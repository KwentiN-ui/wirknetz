//! Die Vorgabe der Suche prüfen, rein: was an einem Suchbereich fehlt, ein Vorschlag für
//! einen, was vor dem Suchen noch fehlt, und welche Größe oder welcher Auslegungsfall von
//! einem Fehler des Kerns betroffen ist.

use protokoll::{Bereich, BestesFehler, Grenzen, GroesseInfo, GroesseName, Wertart};

use super::super::Fragestand;

/// Was an einem Suchbereich fehlt, bevor gesucht werden kann.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mangel {
    /// Kein Suchbereich, und der Bereich im Modell ist nicht geschlossen.
    Fehlt,
    /// „von“ ist nicht kleiner als „bis“.
    Verkehrt,
    /// Eine positive Größe mit „von“ bei null oder darunter.
    NichtPositiv,
    /// Ganz außerhalb des Bereichs im Modell.
    AusserhalbModell(Grenzen),
}

impl Mangel {
    /// Satz an der Zeile: was zu tun ist.
    #[must_use]
    pub fn satz(self, name: &GroesseName) -> String {
        match self {
            Self::Fehlt => t!(
                format!("Suchbereich für {name} angeben"),
                format!("Give a search range for {name}")
            ),
            Self::Verkehrt => t!(
                format!("Suchbereich für {name}: „von“ muss kleiner als „bis“ sein"),
                format!("Search range for {name}: “from” must be smaller than “to”")
            ),
            Self::NichtPositiv => t!(
                format!("Suchbereich für {name}: {name} ist positiv, „von“ muss größer als 0 sein"),
                format!(
                    "Search range for {name}: {name} is positive, “from” must be greater than 0"
                )
            ),
            Self::AusserhalbModell(m) => {
                let b = super::super::lesen::bereich_text(Some(m), "");
                t!(
                    format!(
                        "Suchbereich für {name} liegt ganz außerhalb des Modellbereichs {b}; dort gilt das Modell nicht"
                    ),
                    format!(
                        "Search range for {name} lies entirely outside the model range {b}; the model does not hold there"
                    )
                )
            }
        }
    }
}

/// Der Bereich, in dem gesucht wird: der eigene Suchbereich, sonst der geschlossene Bereich im
/// Modell.
#[must_use]
pub fn wirksam(suchbereich: Option<Bereich>, info: &GroesseInfo) -> Option<Bereich> {
    suchbereich.or_else(|| info.bereich.and_then(|b| b.geschlossen()))
}

/// Prüft den Suchbereich einer optimierten Größe. `Ok(Some(b))`: Ein Teil liegt außerhalb des
/// Modellbereichs `b`; die Suche bleibt im Schnitt.
///
/// # Errors
/// Was fehlt oder falsch ist.
pub fn pruefe(suchbereich: Option<Bereich>, info: &GroesseInfo) -> Result<Option<Grenzen>, Mangel> {
    let s = wirksam(suchbereich, info).ok_or(Mangel::Fehlt)?;
    if s.unten >= s.oben {
        return Err(Mangel::Verkehrt);
    }
    if info.wertart == Wertart::Positiv && s.unten <= 0.0 {
        return Err(Mangel::NichtPositiv);
    }
    let Some(m) = info.bereich else {
        return Ok(None);
    };
    let unten = m.unten.unwrap_or(f64::NEG_INFINITY);
    let oben = m.oben.unwrap_or(f64::INFINITY);
    if s.unten.max(unten) >= s.oben.min(oben) {
        return Err(Mangel::AusserhalbModell(m));
    }
    Ok((s.unten < unten || s.oben > oben).then_some(m))
}

/// Vorschlag für einen Suchbereich um den Wert am Arbeitspunkt: Hälfte bis Doppeltes bei
/// positiven Größen, Wert ± Betrag bei Größen mit Vorzeichen; keiner bei 0.
#[must_use]
pub fn bereich_vorschlag(wert: f64, wertart: Wertart) -> Option<Bereich> {
    if !wert.is_finite() || wert == 0.0 {
        return None;
    }
    match wertart {
        Wertart::Positiv => (wert > 0.0).then(|| Bereich {
            unten: wert / 2.0,
            oben: wert * 2.0,
        }),
        Wertart::MitVorzeichen => Some(Bereich {
            unten: wert - wert.abs(),
            oben: wert + wert.abs(),
        }),
    }
}

/// Was vor dem Suchen fehlt, als Teile des Satzes „Es fehlt: …“; leer, wenn gesucht werden
/// kann. `infos` sind die Angaben der Größen der Frage.
#[must_use]
pub fn was_fehlt(s: &Fragestand, infos: &[GroesseInfo]) -> Vec<String> {
    let mut fehlt = Vec::new();
    if s.vorgabe.ziel.is_none() {
        fehlt.push(t!("Ziel", "goal").to_owned());
        return fehlt;
    }
    let mut optimiert = 0;
    for o in &s.vorgabe.optimiert {
        let Some(info) = infos.iter().find(|i| i.name == o.groesse) else {
            continue;
        };
        optimiert += 1;
        match pruefe(o.suchbereich, info) {
            Ok(_) => {}
            Err(Mangel::Fehlt) => fehlt.push(t!(
                format!("Suchbereich für {}", o.groesse),
                format!("search range for {}", o.groesse)
            )),
            Err(_) => fehlt.push(t!(
                format!("gültiger Suchbereich für {}", o.groesse),
                format!("valid search range for {}", o.groesse)
            )),
        }
    }
    if optimiert == 0 {
        fehlt.insert(
            0,
            t!(
                "mindestens eine optimierte Größe",
                "at least one optimised quantity"
            )
            .to_owned(),
        );
    }
    fehlt
}

/// Ein Punkt als Auslegungsfall: seine Werte bekannter, nicht optimierter Größen der Frage
/// (Eingänge, keine Folgewerte); `None`, wenn er keine nennt.
#[must_use]
pub fn punkt_als_auslegungsfall(
    s: &Fragestand,
    p: &protokoll::PunktInfo,
) -> Option<protokoll::Auslegungsfall> {
    let werte: Vec<(GroesseName, String)> = p
        .werte
        .iter()
        .filter(|w| !w.folge)
        .filter(|w| {
            let g = &w.groesse.name;
            s.optimiert(g).is_none()
                && s.eintrag(g)
                    .is_some_and(|e| matches!(e.rolle, protokoll::Rolle::Bekannt(_)))
        })
        .map(|w| (w.groesse.name.clone(), super::super::zustand::rund(w.wert)))
        .collect();
    (!werte.is_empty()).then(|| protokoll::Auslegungsfall {
        name: p.name.to_string(),
        werte,
    })
}

/// Die Größe, die ein Fehler der Suche betrifft.
#[must_use]
pub fn betroffene_groesse(f: &BestesFehler) -> Option<&GroesseName> {
    match f {
        BestesFehler::FreieNichtBekannt { groesse }
        | BestesFehler::FreieOhneBereich { groesse }
        | BestesFehler::FreieBereichOffen { groesse }
        | BestesFehler::SuchbereichUngueltig { groesse, .. }
        | BestesFehler::SuchbereichNichtPositiv { groesse, .. }
        | BestesFehler::SuchbereichAusserhalbModell { groesse, .. }
        | BestesFehler::SuchbereichDoppelt { groesse }
        | BestesFehler::FreieIstAchse { groesse, .. } => Some(groesse),
        _ => None,
    }
}

/// Der Auslegungsfall, den ein Fehler der Suche nennt.
#[must_use]
pub fn betroffener_auslegungsfall(f: &BestesFehler) -> Option<&str> {
    match f {
        BestesFehler::AuslegungsfallBelegtFreie { auslegungsfall, .. }
        | BestesFehler::AuslegungsfallBelegtUnbekannte { auslegungsfall, .. }
        | BestesFehler::AuslegungsfallUnlesbar { auslegungsfall, .. }
        | BestesFehler::AuslegungsfallDoppelt { auslegungsfall }
        | BestesFehler::AuslegungsfallNichtLoesbar { auslegungsfall, .. } => Some(auslegungsfall),
        _ => None,
    }
}

/// Text einer Grenze im Feld: sechs geltende Stellen, außerhalb von 1e-3 bis 1e5 mit
/// Zehnerpotenz in Eingabeform (`2e11`), damit das Feld lesbar bleibt und sich wieder
/// einlesen lässt.
#[must_use]
pub fn feldtext(x: f64) -> String {
    let rund = super::super::zustand::rund(x);
    if x == 0.0 || !x.is_finite() || (1e-3..1e5).contains(&x.abs()) {
        return rund;
    }
    let wissenschaftlich = format!("{x:.5e}");
    match wissenschaftlich.split_once('e') {
        Some((mantisse, hoch)) => {
            let mantisse = mantisse.trim_end_matches('0').trim_end_matches('.');
            format!("{mantisse}e{hoch}")
        }
        None => rund,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::ModellName;

    fn info(bereich: Option<Grenzen>, wertart: Wertart) -> GroesseInfo {
        GroesseInfo {
            herkunft: protokoll::Herkunft::direkt("h"),
            name: GroesseName::neu("h"),
            einheit: "m".into(),
            beschreibung: String::new(),
            bereich,
            wertart,
            menge: protokoll::Wertemenge::Stetig,
            anschluss: false,
            lauf: protokoll::Laufrolle::Keine,
            formel: None,
            randbedingung_fuer: Vec::new(),
            glied_von: None,
            spalte: None,
        }
    }

    fn b(unten: f64, oben: f64) -> Bereich {
        Bereich { unten, oben }
    }

    #[test]
    fn feldtext_lesbar() {
        assert_eq!(feldtext(2e11), "2e11");
        assert_eq!(feldtext(2.15e11), "2.15e11");
        assert_eq!(feldtext(0.038), "0.038");
        assert_eq!(feldtext(4.5e-6), "4.5e-6");
        assert_eq!(feldtext(0.0), "0");
    }

    #[test]
    fn suchbereich_pruefen() {
        let offen = info(None, Wertart::Positiv);
        assert_eq!(pruefe(None, &offen), Err(Mangel::Fehlt));
        assert_eq!(pruefe(Some(b(2.0, 1.0)), &offen), Err(Mangel::Verkehrt));
        assert_eq!(pruefe(Some(b(0.0, 1.0)), &offen), Err(Mangel::NichtPositiv));
        let m = Grenzen {
            unten: Some(1.0),
            oben: Some(2.0),
        };
        let im = info(Some(m), Wertart::Positiv);
        // Ohne Suchbereich gilt der geschlossene Modellbereich.
        assert_eq!(pruefe(None, &im), Ok(None));
        assert_eq!(pruefe(Some(b(0.5, 1.5)), &im), Ok(Some(m)));
        assert_eq!(
            pruefe(Some(b(3.0, 4.0)), &im),
            Err(Mangel::AusserhalbModell(m))
        );
        assert_eq!(bereich_vorschlag(2.0, Wertart::Positiv), Some(b(1.0, 4.0)));
        assert_eq!(
            bereich_vorschlag(-2.0, Wertart::MitVorzeichen),
            Some(b(-4.0, 0.0))
        );
        assert_eq!(bereich_vorschlag(0.0, Wertart::Positiv), None);
    }

    #[test]
    fn was_vor_dem_suchen_fehlt() {
        let mut s = Fragestand::leer(ModellName::neu("m"));
        assert_eq!(was_fehlt(&s, &[]), vec!["Ziel".to_owned()]);
        s.setze_ziel(Some(GroesseName::neu("m")));
        assert_eq!(was_fehlt(&s, &[]).len(), 1);
        s.optimiere(&GroesseName::neu("h"), true, None);
        let i = info(None, Wertart::Positiv);
        assert_eq!(
            was_fehlt(&s, std::slice::from_ref(&i)),
            vec!["Suchbereich für h".to_owned()]
        );
        s.setze_suchbereich(&GroesseName::neu("h"), Some(b(1.0, 2.0)));
        assert!(was_fehlt(&s, &[i]).is_empty());
    }
}
