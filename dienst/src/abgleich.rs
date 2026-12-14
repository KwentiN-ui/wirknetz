//! Datenreihen auflisten und abgleichen: Protokoll prüfen, Kern rufen, Ergebnis übersetzen.

use std::collections::BTreeSet;

use protokoll::{
    AbgleichAnfrage, AbgleichAntwort, Begrenzung, Datenreihe, Eintrag, Festlegung, Frage,
    FrageFehler, FreiesErgebnis, Freiheit, GRENZE_BILD, GroesseName, Halt, Kennung, Kurve,
    Kurvenpunkt, Liste, ModellName, Rand, ReiheName, Rolle, SpaltenRolle, Stand, StartVorschlag,
    Vergleich, Verzeichnis, Zelle,
};
use wirknetz_kern::{AbgleichFehler, Abgleichsfrage, GroesseId, Modell, gleiche_ab, lies_zahl};

use crate::bestand::Bestand;
use crate::frage::{betroffen, kennung, rechen_fehler, struktur_fehler};
use crate::text::groesse_info;

impl Bestand {
    /// Datenreihen eines Modells, je Reihe die ersten [`protokoll::HOECHSTENS`] Zeilen.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn datenreihen(&self, modell: &ModellName) -> Result<Liste<Datenreihe>, FrageFehler> {
        let m = self.geladen(modell)?.modell();
        Ok(Liste::aus(m.datenreihen().iter().map(|(_, r)| {
            Datenreihe {
                name: ReiheName::neu(r.name()),
                spalten: r
                    .spalten()
                    .iter()
                    .filter_map(|g| groesse_info(m, *g))
                    .collect(),
                zeilen: Liste::begrenzt(
                    r.zeilen()
                        .take(protokoll::HOECHSTENS)
                        .map(|zeile| {
                            zeile
                                .iter()
                                .enumerate()
                                .map(|(spalte, z)| Zelle {
                                    wert: z.wert(),
                                    unschaerfe: r.unschaerfe(spalte, z),
                                })
                                .collect()
                        })
                        .collect(),
                    r.zeilenzahl(),
                ),
            }
        })))
    }

    /// Größen der Art "unsicher" mit einem Startwert, als freie Größen vorgeschlagen.
    ///
    /// # Errors
    /// Unbekanntes oder nicht geladenes Modell.
    pub fn startvorschlaege(
        &self,
        modell: &ModellName,
    ) -> Result<Liste<StartVorschlag>, FrageFehler> {
        let m = self.geladen(modell)?.modell();
        Ok(Liste::aus(
            m.groessen()
                .iter()
                .filter(|(_, g)| g.art() == Some(wirknetz_kern::Art::Unsicher))
                .filter_map(|(id, g)| {
                    Some(StartVorschlag {
                        groesse: groesse_info(m, id)?,
                        start: g.bereich().map_or(1.0, |b| b.mitte()),
                    })
                }),
        ))
    }

    /// Gleicht die freien Größen an eine Datenreihe an. Jede Kennung wird gegen das Modell
    /// geprüft, jede Zahl mit der Zahlenregel des Kerns gelesen.
    ///
    /// # Errors
    /// [`FrageFehler`] nach Ursache: Modell, Kennung, Eingabe, Abgleich, Struktur, Rechnen.
    pub fn gleiche_ab(&self, anfrage: &AbgleichAnfrage) -> Result<AbgleichAntwort, FrageFehler> {
        let geladen = self.geladen(&anfrage.modell)?;
        let modell = geladen.modell();
        let frage = abgleichsfrage(modell, anfrage)?;
        let reihe = modell.datenreihe(frage.reihe()).ok_or_else(intern)?;
        let abgleich = gleiche_ab(geladen.struktur(), &frage).map_err(|f| abgleich_fehler(&f))?;

        let mut genannt = BTreeSet::new();
        let mut name = |g: GroesseId| -> Result<GroesseName, FrageFehler> {
            genannt.insert(g);
            modell
                .groesse(g)
                .map(|x| GroesseName::neu(x.name()))
                .ok_or_else(intern)
        };

        let (freie, freiheiten, begrenzt_durch) = vorschlag(&abgleich, &mut name)?;
        let wirkungslos = abgleich
            .wirkungslose_spalten()
            .iter()
            .map(|g| name(*g))
            .collect::<Result<Vec<_>, _>>()?;

        let eingestellt: Vec<GroesseId> = frage
            .rollen()
            .iter()
            .filter(|(_, r)| *r == wirknetz_kern::Rolle::Eingestellt)
            .map(|(g, _)| *g)
            .collect();
        let gemessen: Vec<GroesseId> = frage
            .rollen()
            .iter()
            .filter(|(_, r)| *r == wirknetz_kern::Rolle::Gemessen)
            .map(|(g, _)| *g)
            .collect();

        // Vergleiche: die ersten 50 auf die Leitung, alle ins Bild.
        let mut liste = Vec::new();
        for v in abgleich.vergleiche().iter().take(protokoll::HOECHSTENS) {
            liste.push(Vergleich {
                zeile: v.zeile() + 1,
                groesse: name(v.groesse())?,
                messung: v.messung(),
                modell: v.modell(),
                abweichung: v.abweichung(),
                stand: stand(v.stand()),
            });
        }
        let vergleiche = Liste::begrenzt(liste, abgleich.vergleiche().len());

        let zeilen: Vec<&[wirknetz_kern::Zelle]> = reihe.zeilen().collect();
        let kurven = kurven(
            &abgleich,
            reihe,
            &zeilen,
            &eingestellt,
            &gemessen,
            &mut name,
        )?;

        let als_frage = als_frage(
            &anfrage.modell,
            &abgleich,
            &eingestellt,
            &gemessen,
            &zeilen,
            reihe,
            &mut name,
        )?;

        let verzeichnis = Verzeichnis {
            groessen: genannt
                .iter()
                .filter_map(|g| groesse_info(modell, *g))
                .collect(),
            bloecke: Vec::new(),
            auswahlen: Vec::new(),
        };
        Ok(AbgleichAntwort {
            rechenstand: self.rechenstand(&anfrage.modell),
            freie,
            freiheiten,
            vergleiche,
            kurven,
            rms_ln: abgleich.rms_ln(),
            summe_normiert: abgleich.summe_normiert(),
            auswertungen: abgleich.auswertungen(),
            gewichtet: abgleich.gewichtet(),
            begrenzt_durch,
            wirkungslos,
            als_frage,
            verzeichnis,
        })
    }
}

/// Freie Größen, Freiheiten und Begrenzungen.
type Vorschlag = (Vec<FreiesErgebnis>, Vec<Freiheit>, Vec<Begrenzung>);

/// Freie Größen, Freiheiten und Begrenzungen auf der Leitung.
fn vorschlag(
    abgleich: &wirknetz_kern::Abgleich,
    name: &mut impl FnMut(GroesseId) -> Result<GroesseName, FrageFehler>,
) -> Result<Vorschlag, FrageFehler> {
    let freie = abgleich
        .freie()
        .iter()
        .map(|f| {
            Ok(FreiesErgebnis {
                groesse: name(f.groesse())?,
                start: f.start(),
                wert: f.wert(),
                halt: halt(f.halt()),
            })
        })
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    let freiheiten = abgleich
        .freiheiten()
        .iter()
        .map(|f| {
            Ok(Freiheit {
                anteile: f
                    .anteile()
                    .iter()
                    .map(|&(g, a)| Ok((name(g)?, a)))
                    .collect::<Result<_, FrageFehler>>()?,
                festlegung: match f.festlegung() {
                    wirknetz_kern::Festlegung::Bestimmt { sigma_ln } => {
                        Festlegung::Bestimmt { sigma_ln }
                    }
                    wirknetz_kern::Festlegung::Unbestimmt => Festlegung::Unbestimmt,
                    wirknetz_kern::Festlegung::OhneStreuung => Festlegung::OhneStreuung,
                },
            })
        })
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    let begrenzt_durch = abgleich
        .begrenzt_durch()
        .iter()
        .map(|b| {
            Ok(Begrenzung {
                groesse: name(b.groesse())?,
                rand: rand(b.rand()),
            })
        })
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    Ok((freie, freiheiten, begrenzt_durch))
}

/// Die Abgleichsfrage des Kerns aus der Anfrage: Kennungen geprüft, Zahlen gelesen.
fn abgleichsfrage(
    modell: &Modell,
    anfrage: &AbgleichAnfrage,
) -> Result<Abgleichsfrage, FrageFehler> {
    let reihe_name = anfrage
        .reihe
        .as_ref()
        .ok_or_else(|| FrageFehler::Abgleich {
            betroffen: betroffen(&[], &[]),
            text: t!("keine Datenreihe gewählt", "no data series chosen").to_owned(),
        })?;
    let reihe_id = modell
        .datenreihe_id(reihe_name.als_str())
        .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Reihe(reihe_name.clone())))?;
    let id = |name: &GroesseName| {
        modell
            .groesse_id(name.als_str())
            .ok_or_else(|| FrageFehler::UnbekannteKennung(Kennung::Groesse(name.clone())))
    };
    let werte = |liste: &[(GroesseName, String)]| {
        liste
            .iter()
            .map(|(name, text)| {
                let wert = lies_zahl(&protokoll::dezimalpunkt(text)).map_err(|f| {
                    FrageFehler::EingabeUnlesbar {
                        groesse: name.clone(),
                        eingabe: text.clone(),
                        text: f.to_string(),
                    }
                })?;
                Ok((id(name)?, wert))
            })
            .collect::<Result<Vec<_>, FrageFehler>>()
    };
    let rollen = anfrage
        .rollen
        .iter()
        .map(|(name, rolle)| {
            Ok((
                id(name)?,
                match rolle {
                    SpaltenRolle::Eingestellt => wirknetz_kern::Rolle::Eingestellt,
                    SpaltenRolle::Gemessen => wirknetz_kern::Rolle::Gemessen,
                },
            ))
        })
        .collect::<Result<Vec<_>, FrageFehler>>()?;
    Ok(Abgleichsfrage::neu(
        reihe_id,
        rollen,
        werte(&anfrage.fest)?,
        werte(&anfrage.frei)?,
    ))
}

/// Je gemessener Spalte das Bild über der ersten eingestellten, ausgedünnt.
fn kurven(
    abgleich: &wirknetz_kern::Abgleich,
    reihe: &wirknetz_kern::Datenreihe,
    zeilen: &[&[wirknetz_kern::Zelle]],
    eingestellt: &[GroesseId],
    gemessen: &[GroesseId],
    name: &mut impl FnMut(GroesseId) -> Result<GroesseName, FrageFehler>,
) -> Result<Vec<Kurve>, FrageFehler> {
    let x_spalte = eingestellt.first().and_then(|g| reihe.spalte(*g));
    let x_name = eingestellt.first().map(|g| name(*g)).transpose()?;
    let mut kurven = Vec::new();
    for &y in gemessen {
        let spalte = reihe.spalte(y).ok_or_else(intern)?;
        let mut punkte: Vec<Kurvenpunkt> = abgleich
            .vergleiche()
            .iter()
            .filter(|v| v.groesse() == y)
            .filter_map(|v| {
                let zeile = zeilen.get(v.zeile())?;
                let gemessene_zelle = zeile.get(spalte)?;
                let x = match x_spalte {
                    Some(s) => zeile.get(s)?.wert(),
                    None => zahl(v.zeile() + 1),
                };
                Some(Kurvenpunkt {
                    x,
                    messung: v.messung(),
                    unschaerfe: reihe.unschaerfe(spalte, gemessene_zelle),
                    modell: v.modell(),
                })
            })
            .collect();
        punkte.sort_by(|a, b| a.x.total_cmp(&b.x));
        let gesamt = punkte.len();
        kurven.push(Kurve {
            x: x_name.clone(),
            y: name(y)?,
            punkte: duenne_aus(punkte, GRENZE_BILD),
            gesamt,
        });
    }
    Ok(kurven)
}

/// Die Frage am Abgleich: Belegung bekannt, eingestellte Spalten mit dem Wert der letzten
/// Zeile, gemessene gesucht.
fn als_frage(
    modell_name: &ModellName,
    abgleich: &wirknetz_kern::Abgleich,
    eingestellt: &[GroesseId],
    gemessen: &[GroesseId],
    zeilen: &[&[wirknetz_kern::Zelle]],
    reihe: &wirknetz_kern::Datenreihe,
    name: &mut impl FnMut(GroesseId) -> Result<GroesseName, FrageFehler>,
) -> Result<Frage, FrageFehler> {
    let mut groessen = Vec::new();
    for (g, w) in abgleich.belegung().iter() {
        groessen.push(Eintrag {
            groesse: name(g)?,
            rolle: Rolle::Bekannt(format!("{w}")),
        });
    }
    let letzte = zeilen.last();
    for &g in eingestellt {
        let wert = letzte
            .and_then(|z| reihe.spalte(g).and_then(|s| z.get(s)))
            .map(wirknetz_kern::Zelle::wert)
            .ok_or_else(intern)?;
        groessen.push(Eintrag {
            groesse: name(g)?,
            rolle: Rolle::Bekannt(format!("{wert}")),
        });
    }
    for &g in gemessen {
        groessen.push(Eintrag {
            groesse: name(g)?,
            rolle: Rolle::Gesucht,
        });
    }
    Ok(Frage {
        modell: modell_name.clone(),
        groessen,
        nachweise: Vec::new(),
        start: None,
        zusatz: Vec::new(),
        wahlen: Vec::new(),
        zusatzgroessen: vec![],
        bereiche: Vec::new(),
        konstanten: Vec::new(),
    })
}

/// Höchstens `grenze` Punkte, gleichmäßig über die Reihe verteilt, erster und letzter
/// bleiben.
fn duenne_aus<T: Copy>(punkte: Vec<T>, grenze: usize) -> Vec<T> {
    let n = punkte.len();
    if n <= grenze || grenze < 2 {
        return punkte;
    }
    (0..grenze)
        .filter_map(|i| punkte.get(i * (n - 1) / (grenze - 1)).copied())
        .collect()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "Zeilennummern bleiben weit unter 2^53"
)]
fn zahl(n: usize) -> f64 {
    n as f64
}

fn intern() -> FrageFehler {
    FrageFehler::Intern {
        text: t!(
            "Kennung aus dem Kern ohne Namen",
            "identifier from the core without a name"
        )
        .to_owned(),
    }
}

pub(crate) fn rand(r: wirknetz_kern::Rand) -> Rand {
    match r {
        wirknetz_kern::Rand::Unten => Rand::Unten,
        wirknetz_kern::Rand::Oben => Rand::Oben,
    }
}

fn halt(h: wirknetz_kern::Halt) -> Halt {
    match h {
        wirknetz_kern::Halt::Fest { sigma_ln } => Halt::Fest { sigma_ln },
        wirknetz_kern::Halt::Schwach { sigma_ln } => Halt::Schwach { sigma_ln },
        wirknetz_kern::Halt::Unbestimmt => Halt::Unbestimmt,
        wirknetz_kern::Halt::OhneStreuung => Halt::OhneStreuung,
        wirknetz_kern::Halt::AmRand { rand: r } => Halt::AmRand { rand: rand(r) },
    }
}

fn stand(s: wirknetz_kern::Stand) -> Stand {
    match s {
        wirknetz_kern::Stand::Innerhalb => Stand::Innerhalb,
        wirknetz_kern::Stand::Ausserhalb => Stand::Ausserhalb,
        wirknetz_kern::Stand::OhneUnschaerfe => Stand::OhneUnschaerfe,
    }
}

fn abgleich_fehler(f: &AbgleichFehler) -> FrageFehler {
    let text = f.to_string();
    let eingabe = |groessen: &[&String]| FrageFehler::Abgleich {
        betroffen: betroffen(groessen, &[]),
        text: text.clone(),
    };
    match f {
        AbgleichFehler::UnbekannteDatenreihe { name } => {
            FrageFehler::UnbekannteKennung(Kennung::Reihe(ReiheName::neu(name.as_str())))
        }
        AbgleichFehler::UnbekannteGroesse { name } => {
            FrageFehler::UnbekannteKennung(Kennung::Groesse(GroesseName::neu(name.as_str())))
        }
        AbgleichFehler::KeineSpalte { name }
        | AbgleichFehler::OhneRolle { name }
        | AbgleichFehler::MehrfachAngegeben { name }
        | AbgleichFehler::SpalteFreiOderFest { name }
        | AbgleichFehler::VorzeichenNochNicht { name } => eingabe(&[name]),
        // Der Kern prüft feste Werte und Startwerte; die Meldung bleibt die der Eingabe.
        AbgleichFehler::UngueltigerWert { name, wert, .. } => FrageFehler::WertNichtPositiv {
            groesse: GroesseName::neu(name.as_str()),
            eingabe: wert.to_string(),
        },
        AbgleichFehler::KeineEingestellteWirkt {
            spalten,
            abgeschnitten_durch,
        } => {
            let alle: Vec<&String> = spalten.iter().chain(abgeschnitten_durch).collect();
            eingabe(&alle)
        }
        AbgleichFehler::KeineGemesseneSpalte
        | AbgleichFehler::KeineFreieGroesse
        | AbgleichFehler::ZuWenigMesswerte { .. }
        | AbgleichFehler::TeilweiseUnschaerfe { .. } => eingabe(&[]),
        AbgleichFehler::DiskretNochNicht { .. } => FrageFehler::DiskretImAbgleich {
            text: f.to_string(),
        },
        AbgleichFehler::WissensformNochNicht { bloecke } => FrageFehler::WissensformImAbgleich {
            bloecke: Liste::aus(bloecke.iter().map(kennung)),
        },
        AbgleichFehler::FallblockNochNicht { bloecke } => FrageFehler::FallblockImAbgleich {
            bloecke: Liste::aus(bloecke.iter().map(kennung)),
        },
        AbgleichFehler::Struktur(s) => struktur_fehler(s, None),
        AbgleichFehler::Rechnen { zeile, fehler } => match rechen_fehler(fehler) {
            FrageFehler::Rechnen { betroffen, text } => FrageFehler::Rechnen {
                betroffen,
                text: t!(
                    format!("Zeile {zeile} der Reihe: {text}"),
                    format!("Row {zeile} of the series: {text}")
                ),
            },
            anders => anders,
        },
        AbgleichFehler::FremdeDatenreihe | AbgleichFehler::Intern => FrageFehler::Intern { text },
    }
}
