//! Bänder über einem Kasten (Kern M26): Unschärfe der Antwort (Scheibe 6, Teil B) und
//! Frage über einen Bereich (Teil C).

use protokoll::{FrageFehler, UnschaerfeAnfrage};
use wirknetz_kern::{Kastenergebnis, Kastenziel, Zielmass};

use crate::bestand::Bestand;
use crate::frage::{Uebersetzer, Vorbereitet};

impl Bestand {
    /// Die Unschärfe der Antwort: die Bänder der gesuchten Größen und Nachweise, wenn die
    /// unsicheren bekannten Größen ihren Bereich durchlaufen; je Nachweis, ob er im Band
    /// hält; je unsicherer Größe ihr Anteil. Ohne unsichere Größen mit Bereich ist der
    /// Kasten leer.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`]; ein Kasten, der sich nicht durchsuchen
    /// lässt, als Rechenfehler.
    pub fn unschaerfe(
        &self,
        anfrage: &UnschaerfeAnfrage,
    ) -> Result<protokoll::Unschaerfeantwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let u =
            wirknetz_kern::unschaerfe(&geprueft, &belegung).map_err(|f| FrageFehler::Rechnen {
                betroffen: crate::frage::betroffen(&[], &[]),
                text: f.to_string(),
            })?;
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        let gesamt = baender(&mut t, u.gesamt())?;
        let zustaende = u
            .gesamt()
            .ziele()
            .iter()
            .filter_map(|z| match z.ziel() {
                Kastenziel::Nachweis(b) => Some(b),
                Kastenziel::Groesse(_) => None,
            })
            .filter_map(|b| u.zustand(b).map(|z| (b, z)))
            .map(|(b, z)| {
                let z = match z {
                    wirknetz_kern::Bandzustand::HaeltImBand => protokoll::Bandzustand::HaeltImBand,
                    wirknetz_kern::Bandzustand::HaeltNicht => protokoll::Bandzustand::HaeltNicht,
                    wirknetz_kern::Bandzustand::HaeltNurAmWert { kippt } => {
                        protokoll::Bandzustand::HaeltNurAmWert {
                            kippt: stelle(&mut t, &kippt)?,
                        }
                    }
                };
                Ok((t.b(b)?, z))
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let einzeln = u
            .unsichere()
            .iter()
            .filter_map(|k| u.nur(k.groesse()).map(|e| (k.groesse(), e)))
            .map(|(g, e)| Ok((t.g(g)?, baender(&mut t, e)?)))
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let ohne_wert = u
            .ohne_wert()
            .iter()
            .map(|g| t.g(*g))
            .collect::<Result<Vec<_>, _>>()?;
        let ausserhalb = u
            .ausserhalb()
            .iter()
            .map(|g| t.g(*g))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(protokoll::Unschaerfeantwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            gesamt,
            zustaende,
            einzeln,
            ohne_wert,
            ausserhalb,
            verzeichnis: t.verzeichnis(),
        })
    }
}

impl Bestand {
    /// Die Antwort über die Bereiche der Frage: je gesuchter Größe kleinster und größter
    /// Wert, je Nachweis schlechteste und beste Stelle. Die übrigen bekannten Größen stehen
    /// auf ihrem Wert.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`]; eine Größe über einem Bereich ohne
    /// Spanne (weder angegeben noch im Modell) oder ein Kasten, der sich nicht durchsuchen
    /// lässt, als Rechenfehler.
    pub fn bereich(
        &self,
        anfrage: &protokoll::BereichAnfrage,
    ) -> Result<protokoll::Bereichsantwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let modell = geladen.modell();
        let rechnen = |text: String, name: &protokoll::GroesseName| FrageFehler::Rechnen {
            betroffen: crate::frage::betroffen(&[&name.to_string()], &[]),
            text,
        };
        let kasten = anfrage
            .frage
            .bereiche
            .iter()
            .map(|a| {
                let id = modell.groesse_id(a.groesse.als_str()).ok_or_else(|| {
                    FrageFehler::UnbekannteKennung(protokoll::Kennung::Groesse(a.groesse.clone()))
                })?;
                let (von, bis) = crate::frage::spanne(modell, id, a).ok_or_else(|| {
                    rechnen(
                        t!(format!(
                            "{} hat weder eine Spanne in der Frage noch einen Bereich im Modell",
                            a.groesse
                        ), format!(
                            "{} has neither a span in the question nor a range in the model",
                            a.groesse
                        )),
                        &a.groesse,
                    )
                })?;
                wirknetz_kern::Kastengroesse::neu(id, von, bis)
                    .map_err(|f| rechnen(f.to_string(), &a.groesse))
            })
            .collect::<Result<Vec<_>, FrageFehler>>()?;
        let antwort =
            wirknetz_kern::bereichsantwort(&geprueft, &belegung, &kasten).map_err(|f| {
                FrageFehler::Rechnen {
                    betroffen: crate::frage::betroffen(&[], &[]),
                    text: f.to_string(),
                }
            })?;
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        let baender = baender(&mut t, antwort.ergebnis())?;
        Ok(protokoll::Bereichsantwort {
            rechenstand: self.rechenstand(&anfrage.frage.modell),
            baender,
            verzeichnis: t.verzeichnis(),
        })
    }

    /// Der Schlauch um einen Verlauf: an jeder Stelle von `ueber` die Bänder über den
    /// unsicheren Größen (ohne `ueber` selbst), höchstens [`SCHLAUCH_STELLEN`] Stellen.
    ///
    /// # Errors
    /// [`FrageFehler`] wie bei [`Bestand::frage`]; `ueber` unbekannt; ein Kasten, der sich
    /// nicht durchsuchen lässt, als Rechenfehler.
    pub fn schlauch(
        &self,
        anfrage: &protokoll::SchlauchAnfrage,
    ) -> Result<protokoll::Schlauchantwort, FrageFehler> {
        let (
            Vorbereitet {
                geladen,
                geprueft,
                belegung,
            },
            _,
        ) = self.bereite_vor_mit_zahl(&anfrage.frage)?;
        let ueber = geladen
            .modell()
            .groesse_id(anfrage.ueber.als_str())
            .ok_or_else(|| {
                FrageFehler::UnbekannteKennung(protokoll::Kennung::Groesse(anfrage.ueber.clone()))
            })?;
        let stellen: Vec<f64> = anfrage
            .stellen
            .iter()
            .copied()
            .filter(|x| x.is_finite())
            .take(SCHLAUCH_STELLEN)
            .collect();
        let punkte = wirknetz_kern::Schlauchsuche::neu(
            &geprueft,
            &belegung,
            ueber,
            &stellen,
            SCHLAUCH_RECHNUNGEN,
        )
        .map_err(|f| FrageFehler::Rechnen {
            betroffen: crate::frage::betroffen(&[], &[]),
            text: f.to_string(),
        })?
        .loese();
        let mut t = Uebersetzer::neu(geladen, &geprueft);
        Ok(protokoll::Schlauchantwort {
            ueber: anfrage.ueber.clone(),
            punkte: punkte
                .iter()
                .map(|p| Ok((p.x, baender(&mut t, &p.ergebnis)?)))
                .collect::<Result<Vec<_>, FrageFehler>>()?,
        })
    }
}

/// Höchstzahl der Stellen eines Schlauchs.
pub const SCHLAUCH_STELLEN: usize = 25;
/// Obergrenze der Rechnungen je Stelle des Schlauchs.
const SCHLAUCH_RECHNUNGEN: u64 = 2_000;

/// Eine Stelle im Kasten.
pub(crate) fn stelle(
    t: &mut Uebersetzer<'_>,
    s: &wirknetz_kern::Kastenstelle,
) -> Result<protokoll::Kastenstelle, FrageFehler> {
    Ok(protokoll::Kastenstelle {
        werte: s
            .werte()
            .iter()
            .map(|(g, w)| Ok((t.g(*g)?, *w)))
            .collect::<Result<Vec<_>, FrageFehler>>()?,
        wirkende: s
            .wirkende()
            .iter()
            .map(|g| t.g(*g))
            .collect::<Result<Vec<_>, _>>()?,
        katalogwerte: s
            .werte()
            .iter()
            .filter(|(g, _)| s.ist_katalogwert(*g))
            .map(|(g, _)| t.g(*g))
            .collect::<Result<Vec<_>, _>>()?,
    })
}

fn extrem(
    t: &mut Uebersetzer<'_>,
    e: &wirknetz_kern::Kastenextrem,
) -> Result<protokoll::Kastenextrem, FrageFehler> {
    Ok(protokoll::Kastenextrem {
        wert: e.wert(),
        stelle: stelle(t, e.stelle())?,
        guete: match e.guete() {
            wirknetz_kern::Kastenguete::AlleEcken => protokoll::Kastenguete::AlleEcken,
            wirknetz_kern::Kastenguete::Gesucht { starts } => {
                protokoll::Kastenguete::Gesucht { starts }
            }
        },
    })
}

/// Das Band eines Ziels.
pub(crate) fn zielband(
    t: &mut Uebersetzer<'_>,
    z: &wirknetz_kern::Zielband,
) -> Result<protokoll::Zielband, FrageFehler> {
    let (kleinster, groesster) = match z.band() {
        Some(b) => (
            Some(extrem(t, b.kleinster())?),
            Some(extrem(t, b.groesster())?),
        ),
        None => (None, None),
    };
    Ok(protokoll::Zielband {
        mass: match z.mass() {
            Zielmass::Wert => protokoll::Zielmass::Wert,
            Zielmass::Auslastung => protokoll::Zielmass::Auslastung,
            Zielmass::Abstand => protokoll::Zielmass::Abstand,
        },
        am_wert: z.am_wert(),
        kleinster,
        groesster,
    })
}

/// Die Bänder aller Ziele eines Kastenergebnisses.
pub(crate) fn baender(
    t: &mut Uebersetzer<'_>,
    e: &Kastenergebnis,
) -> Result<protokoll::Kastenbaender, FrageFehler> {
    let mut gesucht = Vec::new();
    let mut nachweise = Vec::new();
    for z in e.ziele() {
        let band = zielband(t, z)?;
        match z.ziel() {
            Kastenziel::Groesse(g) => gesucht.push((t.g(g)?, band)),
            Kastenziel::Nachweis(b) => nachweise.push((t.b(b)?, band)),
        }
    }
    Ok(protokoll::Kastenbaender {
        kasten: e
            .kasten()
            .iter()
            .map(|k| Ok((t.g(k.groesse())?, k.von(), k.bis())))
            .collect::<Result<Vec<_>, FrageFehler>>()?,
        gesucht,
        nachweise,
        nicht_rechenbar: match e.nicht_rechenbar() {
            Some((s, f)) => Some((stelle(t, s)?, f.to_string())),
            None => None,
        },
        anderer_ast: match e.anderer_ast() {
            Some((s, n)) => Some((stelle(t, s)?, u32::try_from(*n).unwrap_or(u32::MAX))),
            None => None,
        },
        abgebrochen: e.abgebrochen(),
        rechnungen: e.rechnungen(),
    })
}
