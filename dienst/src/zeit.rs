//! Die geteilte Zeit in der Frage (K9 C): Angaben für die Zeile „Zeit“ und Anfangswerte
//! aus der stationären Antwort.

use protokoll::{
    Anfangswertinfo, Eintrag, Frage, FrageFehler, GroesseName, ModellName, Rolle, Zeitangaben,
};

use crate::bestand::Bestand;
use crate::text::{groesse_info, laufrolle};

impl Bestand {
    /// Die stationären Werte der gesuchten Verläufe über der geteilten Laufgröße einer
    /// Frage mit Spanne: dieselbe Frage ohne Spanne, die Verläufe als gesucht. Für die
    /// blasse Linie je Verlauf (eingeschwungener Zustand). Leer ohne Spanne oder ohne
    /// solche Verläufe; jeder Wert in der Einheit seines Verlaufs.
    ///
    /// # Errors
    /// Unbekanntes Modell oder die stationäre Frage scheitert.
    pub fn stationaere_werte(&self, frage: &Frage) -> Result<Vec<(GroesseName, f64)>, FrageFehler> {
        let Some(spanne) = &frage.spanne else {
            return Ok(Vec::new());
        };
        let m = self.geladen(&frage.modell)?.modell();
        let felder: Vec<GroesseName> = frage
            .groessen
            .iter()
            .filter(|e| e.rolle == Rolle::Gesucht)
            .filter(|e| {
                m.groesse_id(e.groesse.als_str()).is_some_and(|id| {
                    matches!(laufrolle(m, id), protokoll::Laufrolle::Verlauf { lauf }
                        if lauf == spanne.groesse.als_str())
                })
            })
            .map(|e| e.groesse.clone())
            .collect();
        self.stationaer_loesen(frage, &felder)
    }

    /// Löst `frage` ohne Spanne mit `felder` als einzigen Gesuchten; die Werte, die eine
    /// Zahl haben.
    pub(crate) fn stationaer_loesen(
        &self,
        frage: &Frage,
        felder: &[GroesseName],
    ) -> Result<Vec<(GroesseName, f64)>, FrageFehler> {
        if felder.is_empty() {
            return Ok(Vec::new());
        }
        let mut stationaer = frage.clone();
        stationaer.spanne = None;
        for e in &mut stationaer.groessen {
            if e.rolle == Rolle::Gesucht {
                e.rolle = Rolle::Frei;
            }
        }
        for f in felder {
            match stationaer.groessen.iter_mut().find(|e| &e.groesse == f) {
                Some(e) if !matches!(e.rolle, Rolle::Bekannt(_)) => e.rolle = Rolle::Gesucht,
                Some(_) => {}
                None => stationaer.groessen.push(Eintrag {
                    groesse: f.clone(),
                    rolle: Rolle::Gesucht,
                }),
            }
        }
        Ok(self
            .frage(&stationaer)?
            .ergebnisse
            .iter()
            .filter_map(|e| e.mit_zahl().map(|z| (z.gesucht.clone(), z.wert)))
            .collect())
    }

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
        let felder: Vec<GroesseName> = zeit
            .anfangswerte
            .iter()
            .filter(|a| a.ordnung == 0)
            .map(|a| a.verlauf.clone())
            .collect();
        let werte = self.stationaer_loesen(frage, &felder)?;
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
