//! Weitere Lösungen (L1 Teil C): Nebenlösungen einzelner Teile nach der Lösung der Frage.

use protokoll::{
    FrageFehler, Groessenwert, Nebenloesung, TeilNebenloesungen, Vollstaendigkeit,
    WeitereLoesungenAnfrage, WeitereLoesungenAntwort,
};
use wirknetz_kern::{GroesseId, Ort, Suchgrenze, Unvollstaendig};

use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet, rechen_fehler};

impl Bestand {
    /// Sucht weitere Lösungen: löst die Frage wie [`Bestand::frage`] und lässt den Kern je
    /// nichtlinearem Teil nach anderen Lösungen suchen. Das kostet bis zu
    /// [`Suchgrenze::default`] Lösungsläufe; `abbruch` wird vor jedem Lauf gefragt, `true`
    /// beendet die Suche mit dem, was bis dahin gefunden ist.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`].
    pub fn weitere_loesungen(
        &self,
        anfrage: &WeitereLoesungenAnfrage,
        abbruch: &dyn Fn() -> bool,
    ) -> Result<WeitereLoesungenAntwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let loesung = Ort::neu(&geprueft, &belegung)
            .and_then(Ort::loese)
            .map_err(|f| rechen_fehler(&f))?;
        let grenze = anfrage
            .laeufe
            .map_or_else(Suchgrenze::default, |n| Suchgrenze { laeufe: n as usize });
        let auskunft = loesung
            .weitere_loesungen(grenze, &mut || abbruch())
            .map_err(|f| rechen_fehler(&f))?;
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        let werte = |t: &mut Uebersetzer<'_>,
                     w: &[(GroesseId, f64)]|
         -> Result<Vec<Groessenwert>, FrageFehler> {
            w.iter()
                .map(|&(g, wert)| {
                    Ok(Groessenwert {
                        groesse: t.g(g)?,
                        wert,
                    })
                })
                .collect()
        };
        let mut teile = Vec::with_capacity(auskunft.teile.len());
        for teil in &auskunft.teile {
            let mut neben = Vec::with_capacity(teil.nebenloesungen.len());
            for n in &teil.nebenloesungen {
                neben.push(Nebenloesung {
                    belegung: werte(&mut t, &n.belegung)?,
                    gesucht: werte(&mut t, &n.gesucht)?,
                    faelle: n
                        .faelle
                        .iter()
                        .map(|f| {
                            Ok(protokoll::Fallwahl {
                                block: t.b(f.block)?,
                                fall: t.fall(f.block, f.fall)?,
                            })
                        })
                        .collect::<Result<_, FrageFehler>>()?,
                    vollstaendig: match &n.vollstaendig {
                        Ok(()) => Vollstaendigkeit::Vollstaendig,
                        Err(Unvollstaendig::Fehler(f)) => Vollstaendigkeit::Gescheitert {
                            text: f.to_string(),
                        },
                        Err(Unvollstaendig::VerlaufDanach) => Vollstaendigkeit::VerlaufDanach,
                        Err(Unvollstaendig::Abgebrochen) => Vollstaendigkeit::Abgebrochen,
                    },
                });
            }
            teile.push(TeilNebenloesungen {
                unbekannte: teil
                    .unbekannte
                    .iter()
                    .map(|&g| t.g(g))
                    .collect::<Result<_, _>>()?,
                jetzt: jetzt(&mut t, &loesung, teil.unbekannte.iter().copied())?,
                jetzt_gesucht: jetzt(&mut t, &loesung, geprueft.gesucht().iter().copied())?,
                nebenloesungen: neben,
                mehr: teil.mehr,
            });
        }
        let namen = |t: &mut Uebersetzer<'_>, g: &[GroesseId]| {
            g.iter()
                .map(|&g| t.g(g))
                .collect::<Result<Vec<_>, FrageFehler>>()
        };
        let ohne_bereich = namen(&mut t, &auskunft.ohne_bereich)?;
        let nicht_abgesucht = namen(&mut t, &auskunft.nicht_abgesucht)?;
        Ok(WeitereLoesungenAntwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            teile,
            ohne_bereich,
            nicht_abgesucht,
            laeufe: u32::try_from(auskunft.laeufe).unwrap_or(u32::MAX),
            begrenzt: auskunft.begrenzt,
            abgebrochen: auskunft.abgebrochen,
            verzeichnis: t.verzeichnis(),
        })
    }
}

/// Die Werte der Größen `ids` bei der Lösung der Frage.
fn jetzt(
    t: &mut Uebersetzer<'_>,
    loesung: &wirknetz_kern::Loesung<'_, '_>,
    ids: impl Iterator<Item = GroesseId>,
) -> Result<Vec<Groessenwert>, FrageFehler> {
    ids.filter_map(|g| loesung.wert(g).map(|w| (g, w)))
        .map(|(g, wert)| {
            Ok(Groessenwert {
                groesse: t.g(g)?,
                wert,
            })
        })
        .collect()
}
