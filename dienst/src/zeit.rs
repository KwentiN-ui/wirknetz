//! Die geteilte Zeit in der Frage (K9 C): Angaben für die Zeile „Zeit“ und Anfangswerte
//! aus der stationären Antwort.

use protokoll::{
    Anfangswertinfo, Eintrag, Frage, FrageFehler, GroesseName, ModellName, Rolle, Zeitangaben,
};

use crate::bestand::Bestand;
use crate::text::{groesse_info, laufrolle};

impl Bestand {
    /// Die geteilte Laufgröße ohne Spanne eines Modells mit Speichern, Größen nur mit
    /// Zeitspanne und Anfangswerten; `None`, wenn das Modell keine hat.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn zeitangaben(&self, modell: &ModellName) -> Result<Option<Zeitangaben>, FrageFehler> {
        let m = self.geladen(modell)?.modell();
        if !m.hat_zeitmodelle() {
            return Ok(None);
        }
        let Some(lauf) = m
            .groessen()
            .iter()
            .map(|(id, _)| id)
            .find(|id| laufrolle(m, *id) == protokoll::Laufrolle::Geteilt)
            .and_then(|id| groesse_info(m, id))
        else {
            return Ok(None);
        };
        let s = m.stationaer();
        let name = |id| m.groesse(id).map(|g| GroesseName::neu(g.name()));
        Ok(Some(Zeitangaben {
            lauf,
            speicher: s.hat_speicher(),
            nur_mit_spanne: s.nur_mit_spanne().iter().filter_map(|g| name(*g)).collect(),
            anfangswerte: s
                .anfangswerte()
                .iter()
                .filter_map(|a| {
                    Some(Anfangswertinfo {
                        groesse: groesse_info(m, a.groesse)?,
                        verlauf: name(a.verlauf)?,
                        ordnung: a.ordnung,
                    })
                })
                .collect(),
        }))
    }

    /// Die Anfangswerte aus der stationären Antwort derselben Frage: Start im
    /// Gleichgewicht. Gerechnet wird die Frage ohne Spanne mit den Verläufen der
    /// Anfangswerte als gesucht (die übrigen Gesuchten fallen weg); `w_0` ist dann der Wert
    /// von `w` in der Einheit von `w_0`, ein Anfangswert einer Ableitung 0. Jeder Wert in
    /// der Einheit seiner Größe.
    ///
    /// # Errors
    /// Unbekanntes Modell oder die stationäre Frage scheitert.
    pub fn stationaere_anfangswerte(
        &self,
        frage: &Frage,
    ) -> Result<Vec<(GroesseName, f64)>, FrageFehler> {
        let Some(zeit) = self.zeitangaben(&frage.modell)? else {
            return Ok(Vec::new());
        };
        let mut stationaer = frage.clone();
        stationaer.spanne = None;
        for e in &mut stationaer.groessen {
            if e.rolle == Rolle::Gesucht {
                e.rolle = Rolle::Frei;
            }
        }
        let mut gesucht: Vec<GroesseName> = Vec::new();
        for a in zeit.anfangswerte.iter().filter(|a| a.ordnung == 0) {
            if gesucht.contains(&a.verlauf) {
                continue;
            }
            gesucht.push(a.verlauf.clone());
            match stationaer
                .groessen
                .iter_mut()
                .find(|e| e.groesse == a.verlauf)
            {
                Some(e) if !matches!(e.rolle, Rolle::Bekannt(_)) => e.rolle = Rolle::Gesucht,
                Some(_) => {}
                None => stationaer.groessen.push(Eintrag {
                    groesse: a.verlauf.clone(),
                    rolle: Rolle::Gesucht,
                }),
            }
        }
        let werte: Vec<(GroesseName, f64)> = if gesucht.is_empty() {
            Vec::new()
        } else {
            self.frage(&stationaer)?
                .ergebnisse
                .iter()
                .filter_map(|e| e.mit_zahl().map(|z| (z.gesucht.clone(), z.wert)))
                .collect()
        };
        let m = self.geladen(&frage.modell)?.modell();
        let groesse = |n: &GroesseName| m.groesse_id(n.als_str()).and_then(|id| m.groesse(id));
        Ok(zeit
            .anfangswerte
            .iter()
            .filter_map(|a| {
                if a.ordnung > 0 {
                    return Some((a.groesse.name.clone(), 0.0));
                }
                let wert = werte
                    .iter()
                    .find(|(n, _)| *n == a.verlauf)
                    .map(|(_, w)| *w)?;
                let umrechnung = groesse(&a.verlauf)?.umrechnung_nach(groesse(&a.groesse.name)?)?;
                Some((a.groesse.name.clone(), umrechnung.wert(wert)))
            })
            .collect())
    }
}
