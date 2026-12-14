//! Diskrete Größen in der Antwort (Meilenstein 14): Nachbarn, Schrittwirkung und
//! Wahlwirkung.
//!
//! Innerhalb einer Wahl rechnet der Kern stetig. Die Antwort sagt zusätzlich, was der
//! nächste erlaubte Wert einer bekannten Größe mit [`crate::Wertemenge`] oder eine andere
//! Zeile einer Auswahl ändern würde, und zwar nachgerechnet: Die Frage wird mit dem
//! Nachbarn von der Lösung aus erneut gelöst, nicht abgeleitet. Jeder Nachbar kostet eine
//! Lösung; gerechnet wird nur für Größen und Auswahlen des Ausschnitts.

use crate::antwort::{AntwortFehler, NachweisFehler, Zustand, bewerte};
use crate::id::{AuswahlId, GroesseId};
use crate::modell::{Groesse, Zeilenwahl};
use crate::rechnen::{Belegung, Loesung, Ort, RechenFehler};
use crate::struktur::GepruefteFrage;
use crate::zusatz::Blockkennung;

/// Höchstzahl der anderen Zeilen je Auswahl in einer [`Wahlwirkung`]. Bei mehr Zeilen
/// nennt sie die der gewählten nächsten in Katalogreihenfolge.
pub const GRENZE_WAHLWIRKUNG: usize = 32;

/// Die erlaubten Werte um einen stetig gelösten Wert einer Größe mit Wertemenge: der
/// größte nicht darüber und der kleinste nicht darunter. Liegt der Wert auf einem
/// erlaubten, sind beide dieser; am Rand der Menge fehlt einer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nachbarn {
    pub(crate) darunter: Option<f64>,
    pub(crate) darueber: Option<f64>,
}

impl Nachbarn {
    /// Der größte erlaubte Wert nicht über dem gelösten.
    #[must_use]
    pub fn darunter(&self) -> Option<f64> {
        self.darunter
    }

    /// Der kleinste erlaubte Wert nicht unter dem gelösten.
    #[must_use]
    pub fn darueber(&self) -> Option<f64> {
        self.darueber
    }
}

/// Die Frage, erneut gelöst mit einem anderen Wert oder einer anderen Wahl.
#[derive(Debug, Clone, PartialEq)]
pub struct Nachgerechnet {
    werte: Vec<(GroesseId, f64)>,
    nachweise: Vec<(Blockkennung, Result<Zustand, NachweisFehler>)>,
}

impl Nachgerechnet {
    /// Wert jeder gesuchten Größe, in der Reihenfolge der Frage.
    #[must_use]
    pub fn werte(&self) -> &[(GroesseId, f64)] {
        &self.werte
    }

    /// Wert einer gesuchten Größe.
    #[must_use]
    pub fn wert(&self, gesucht: GroesseId) -> Option<f64> {
        self.werte
            .iter()
            .find(|(g, _)| *g == gesucht)
            .map(|(_, w)| *w)
    }

    /// Zustand jedes Nachweises der Frage, in ihrer Reihenfolge.
    pub fn nachweise(&self) -> &[(Blockkennung, Result<Zustand, NachweisFehler>)] {
        &self.nachweise
    }

    /// Zustand eines Nachweises.
    #[must_use]
    pub fn nachweis(
        &self,
        block: impl Into<Blockkennung>,
    ) -> Option<&Result<Zustand, NachweisFehler>> {
        let block = block.into();
        self.nachweise
            .iter()
            .find(|(b, _)| *b == block)
            .map(|(_, z)| z)
    }
}

/// Ein Nachbarwert einer bekannten Größe und was die Frage mit ihm ergibt.
#[derive(Debug, Clone, PartialEq)]
pub struct Nachbar {
    wert: f64,
    ergebnis: Result<Nachgerechnet, RechenFehler>,
}

impl Nachbar {
    /// Der Nachbarwert.
    #[must_use]
    pub fn wert(&self) -> f64 {
        self.wert
    }

    /// Die erneut gelöste Frage.
    ///
    /// # Errors
    /// Der Grund, wenn die Frage mit diesem Wert nicht lösbar ist.
    pub fn ergebnis(&self) -> Result<&Nachgerechnet, &RechenFehler> {
        self.ergebnis.as_ref()
    }
}

/// Wirkung des nächsten erlaubten Werts einer bekannten Größe mit Wertemenge, nach unten
/// und nach oben. Am Rand der Menge fehlt eine Seite.
#[derive(Debug, Clone, PartialEq)]
pub struct Schrittwirkung {
    bekannt: GroesseId,
    unten: Option<Nachbar>,
    oben: Option<Nachbar>,
}

impl Schrittwirkung {
    /// Die bekannte Größe.
    #[must_use]
    pub fn bekannt(&self) -> GroesseId {
        self.bekannt
    }

    /// Der nächste erlaubte Wert darunter.
    #[must_use]
    pub fn unten(&self) -> Option<&Nachbar> {
        self.unten.as_ref()
    }

    /// Der nächste erlaubte Wert darüber.
    #[must_use]
    pub fn oben(&self) -> Option<&Nachbar> {
        self.oben.as_ref()
    }
}

/// Eine andere Zeile einer Auswahl und was die Frage mit ihr ergibt.
#[derive(Debug, Clone, PartialEq)]
pub struct Zeilenwirkung {
    zeile: usize,
    ergebnis: Result<Nachgerechnet, RechenFehler>,
}

impl Zeilenwirkung {
    /// Nummer der Zeile in der Auswahl.
    #[must_use]
    pub fn zeile(&self) -> usize {
        self.zeile
    }

    /// Die erneut gelöste Frage.
    ///
    /// # Errors
    /// Der Grund, wenn die Frage mit dieser Zeile nicht lösbar ist.
    pub fn ergebnis(&self) -> Result<&Nachgerechnet, &RechenFehler> {
        self.ergebnis.as_ref()
    }
}

/// Wirkung der anderen Zeilen einer Auswahl des Ausschnitts.
#[derive(Debug, Clone, PartialEq)]
pub struct Wahlwirkung {
    wahl: Zeilenwahl,
    zeilen: Vec<Zeilenwirkung>,
    gekuerzt: bool,
}

impl Wahlwirkung {
    /// Die Auswahl und ihre gewählte Zeile.
    #[must_use]
    pub fn wahl(&self) -> Zeilenwahl {
        self.wahl
    }

    /// Die anderen Zeilen in Katalogreihenfolge, höchstens [`GRENZE_WAHLWIRKUNG`].
    #[must_use]
    pub fn zeilen(&self) -> &[Zeilenwirkung] {
        &self.zeilen
    }

    /// Eine bestimmte andere Zeile.
    #[must_use]
    pub fn zeile(&self, zeile: usize) -> Option<&Zeilenwirkung> {
        self.zeilen.iter().find(|z| z.zeile == zeile)
    }

    /// `true`, wenn die Auswahl mehr andere Zeilen hat, als genannt sind.
    #[must_use]
    pub fn gekuerzt(&self) -> bool {
        self.gekuerzt
    }
}

/// Löst die Frage der Lösung erneut, mit der Belegung der Lösung als Start und der
/// Änderung `aendern`. Der äußere Fehler ist ein innerer, der innere der Grund, warum die
/// Frage so nicht lösbar ist.
fn nachgerechnet(
    loesung: &Loesung<'_, '_>,
    aendern: impl FnOnce(&mut Belegung),
) -> Result<Result<Nachgerechnet, RechenFehler>, AntwortFehler> {
    nachgerechnet_mit(loesung.ort().frage(), loesung, aendern)
}

/// Wie [`nachgerechnet`], aber in einer anderen Fassung derselben Frage (gleiche Größen,
/// andere feste Wahl).
fn nachgerechnet_mit(
    frage: &GepruefteFrage<'_>,
    loesung: &Loesung<'_, '_>,
    aendern: impl FnOnce(&mut Belegung),
) -> Result<Result<Nachgerechnet, RechenFehler>, AntwortFehler> {
    let mut belegung = loesung.belegung();
    aendern(&mut belegung);
    let neu = match Ort::neu(frage, &belegung).and_then(Ort::loese) {
        Ok(neu) => neu,
        Err(fehler) => return Ok(Err(fehler)),
    };
    let werte = frage
        .gesucht_einzeln()
        .iter()
        .map(|&g| Some((g, neu.wert(g)?)))
        .collect::<Option<Vec<_>>>()
        .ok_or(AntwortFehler::intern())?;
    let nachweise = frage
        .nachweise()
        .iter()
        .map(|&b| Ok((b, bewerte(&neu, b)?.map(|bewertung| bewertung.zustand()))))
        .collect::<Result<Vec<_>, AntwortFehler>>()?;
    Ok(Ok(Nachgerechnet { werte, nachweise }))
}

/// Nachbarn eines gelösten Werts, `None` für eine stetige Größe.
pub(crate) fn nachbarn(
    frage: &GepruefteFrage<'_>,
    gesucht: GroesseId,
    wert: f64,
) -> Option<Nachbarn> {
    let groesse = frage.groesse(gesucht)?;
    let menge = groesse.wertemenge();
    if menge.ist_stetig() {
        return None;
    }
    let (darunter, darueber) = menge.nachbarn(wert, groesse.bereich());
    Some(Nachbarn { darunter, darueber })
}

/// Schritt- und Wahlwirkungen einer Lösung, getrennt von der [`crate::Antwort`], weil jeder
/// Nachbar und jede andere Zeile eine weitere Lösung kostet. Der Dienst holt sie als eigene
/// Anfrage, wie Blockbild und Rechengang; einzeln geht es mit [`Schrittwirkung::from`] und
/// [`Wahlwirkung::from`].
#[derive(Debug, Clone, PartialEq)]
pub struct Wirkungen {
    schritte: Vec<Schrittwirkung>,
    wahlen: Vec<Wahlwirkung>,
}

impl Wirkungen {
    /// Schrittwirkung jeder bekannten Größe des Ausschnitts mit Wertemenge, in der
    /// Reihenfolge des Ausschnitts, und Wahlwirkung jeder Auswahl des Ausschnitts,
    /// aufsteigend nach Kennung. Aufwand: eine Lösung je Nachbar und je anderer Zeile.
    ///
    /// # Errors
    /// [`AntwortFehler::intern()`], wenn die Lösung nicht zu ihrer Frage passt.
    pub fn aus(loesung: &Loesung<'_, '_>) -> Result<Self, AntwortFehler> {
        let frage = loesung.ort().frage();
        let mut schritte = Vec::new();
        for &bekannt in frage.bekannt_im_ausschnitt() {
            if let Some(schritt) = Schrittwirkung::aus(loesung, bekannt)? {
                schritte.push(schritt);
            }
        }
        // Eine Tabelle, die Spalte einer anderen ist, wechselt nur mit der äußeren.
        let modell = frage.modell();
        let wahlen = loesung
            .ort()
            .wahlen()
            .iter()
            .filter(|(auswahl, _)| modell.bestimmt_durch(*auswahl).is_none())
            .map(|&(auswahl, gewaehlt)| wahlwirkung(loesung, auswahl, gewaehlt))
            .collect::<Result<_, _>>()?;
        Ok(Self { schritte, wahlen })
    }

    /// Alle Schrittwirkungen in der Reihenfolge des Ausschnitts.
    #[must_use]
    pub fn schrittwirkungen(&self) -> &[Schrittwirkung] {
        &self.schritte
    }

    /// Schrittwirkung einer bestimmten bekannten Größe.
    #[must_use]
    pub fn schrittwirkung(&self, bekannt: GroesseId) -> Option<&Schrittwirkung> {
        self.schritte.iter().find(|s| s.bekannt == bekannt)
    }

    /// Alle Wahlwirkungen, aufsteigend nach Auswahl.
    #[must_use]
    pub fn wahlwirkungen(&self) -> &[Wahlwirkung] {
        &self.wahlen
    }

    /// Wahlwirkung einer bestimmten Auswahl.
    #[must_use]
    pub fn wahlwirkung(&self, auswahl: AuswahlId) -> Option<&Wahlwirkung> {
        self.wahlen.iter().find(|w| w.wahl.auswahl == auswahl)
    }
}

impl Schrittwirkung {
    /// Schrittwirkung einer bekannten Größe des Ausschnitts: der nächste erlaubte Wert nach
    /// unten und oben, je erneut gelöst. `None`, wenn die Größe stetig oder nicht bekannt im
    /// Ausschnitt ist. Aufwand: höchstens zwei Lösungen.
    ///
    /// # Errors
    /// [`AntwortFehler::intern()`], wenn die Lösung nicht zu ihrer Frage passt.
    pub fn aus(
        loesung: &Loesung<'_, '_>,
        bekannt: GroesseId,
    ) -> Result<Option<Self>, AntwortFehler> {
        let frage = loesung.ort().frage();
        if !frage.bekannt_im_ausschnitt().contains(&bekannt) {
            return Ok(None);
        }
        let groesse = frage
            .modell()
            .groesse(bekannt)
            .ok_or(AntwortFehler::intern())?;
        if groesse.wertemenge().ist_stetig() {
            return Ok(None);
        }
        let wert = loesung.wert(bekannt).ok_or(AntwortFehler::intern())?;
        let (unten, oben) = groesse
            .wertemenge()
            .schritte(wert, Groesse::bereich(groesse));
        let nachbar = |neu: Option<f64>| -> Result<Option<Nachbar>, AntwortFehler> {
            let Some(neu) = neu else {
                return Ok(None);
            };
            Ok(Some(Nachbar {
                wert: neu,
                ergebnis: nachgerechnet(loesung, |b| b.setze(bekannt, neu))?,
            }))
        };
        Ok(Some(Self {
            bekannt,
            unten: nachbar(unten)?,
            oben: nachbar(oben)?,
        }))
    }
}

impl Wahlwirkung {
    /// Wahlwirkung einer Auswahl des Ausschnitts: jede andere Zeile, höchstens
    /// [`GRENZE_WAHLWIRKUNG`], je erneut gelöst. `None`, wenn die Auswahl nicht im
    /// Ausschnitt ist. Aufwand: eine Lösung je anderer Zeile.
    ///
    /// # Errors
    /// [`AntwortFehler::intern()`], wenn die Lösung nicht zu ihrer Frage passt.
    pub fn aus(
        loesung: &Loesung<'_, '_>,
        auswahl: AuswahlId,
    ) -> Result<Option<Self>, AntwortFehler> {
        match loesung.ort().wahl(auswahl) {
            Some(gewaehlt) => wahlwirkung(loesung, auswahl, gewaehlt).map(Some),
            None => Ok(None),
        }
    }
}

/// Die Lösung nachgerechnet mit einer anderen Zeile der Auswahl. Schließt die feste Wahl
/// der Frage Fälle aus, wird die Frage für die Zeile neu geprüft.
fn mit_zeile(
    loesung: &Loesung<'_, '_>,
    auswahl: AuswahlId,
    zeile: usize,
) -> Result<Result<Nachgerechnet, RechenFehler>, AntwortFehler> {
    let frage = loesung.ort().frage();
    if frage.gilt_mit_wahl(auswahl, zeile) {
        return nachgerechnet(loesung, |b| b.waehle(auswahl, zeile));
    }
    match frage.mit_wahl(auswahl, zeile) {
        Ok(neu) => nachgerechnet_mit(&neu, loesung, |b| b.waehle(auswahl, zeile)),
        Err(grund) => Ok(Err(zeile_unbestimmt(frage, auswahl, zeile, grund))),
    }
}

/// [`RechenFehler::ZeileUnbestimmt`] mit den Namen von Auswahl und Zeile.
pub(crate) fn zeile_unbestimmt(
    frage: &GepruefteFrage<'_>,
    auswahl: AuswahlId,
    zeile: usize,
    grund: crate::struktur::StrukturFehler,
) -> RechenFehler {
    let modell = frage.modell();
    RechenFehler::ZeileUnbestimmt {
        auswahl: modell.auswahlname_oder_kennung(auswahl),
        zeile: modell
            .auswahl(auswahl)
            .and_then(|a| a.zeilenname(zeile))
            .map_or_else(|| zeile.to_string(), str::to_owned),
        grund: Box::new(grund),
    }
}

fn wahlwirkung(
    loesung: &Loesung<'_, '_>,
    auswahl: AuswahlId,
    gewaehlt: usize,
) -> Result<Wahlwirkung, AntwortFehler> {
    let anzahl = loesung
        .ort()
        .frage()
        .modell()
        .auswahl(auswahl)
        .ok_or(AntwortFehler::intern())?
        .zeilen()
        .len();
    let (zeilen, gekuerzt) = andere_zeilen(anzahl, gewaehlt);
    let zeilen = zeilen
        .into_iter()
        .map(|zeile| {
            Ok(Zeilenwirkung {
                zeile,
                ergebnis: mit_zeile(loesung, auswahl, zeile)?,
            })
        })
        .collect::<Result<_, AntwortFehler>>()?;
    Ok(Wahlwirkung {
        wahl: Zeilenwahl {
            auswahl,
            zeile: gewaehlt,
        },
        zeilen,
        gekuerzt,
    })
}

/// Die anderen Zeilen außer `gewaehlt`, höchstens [`GRENZE_WAHLWIRKUNG`] der nächsten,
/// in Katalogreihenfolge; dazu, ob gekürzt wurde.
fn andere_zeilen(anzahl: usize, gewaehlt: usize) -> (Vec<usize>, bool) {
    let mut zeilen: Vec<usize> = (0..anzahl).filter(|&z| z != gewaehlt).collect();
    let gekuerzt = zeilen.len() > GRENZE_WAHLWIRKUNG;
    if gekuerzt {
        // Nach Abstand zur gewählten, bei gleichem Abstand die frühere zuerst.
        zeilen.sort_by_key(|&z| (z.abs_diff(gewaehlt), z));
        zeilen.truncate(GRENZE_WAHLWIRKUNG);
        zeilen.sort_unstable();
    }
    (zeilen, gekuerzt)
}

/// Die Auswahlen, von denen eine gesuchte Größe abhängt, mit ihrer Wahl am Ort.
pub(crate) fn wahlen_von(loesung: &Loesung<'_, '_>, gesucht: GroesseId) -> Vec<Zeilenwahl> {
    let ort = loesung.ort();
    if ort.wahlen().is_empty() {
        return Vec::new();
    }
    let frage = ort.frage();
    let mut auswahlen: Vec<AuswahlId> = frage
        .bloecke_auf_dem_weg(gesucht)
        .unwrap_or_default()
        .into_iter()
        .flat_map(|b| frage.auswahlen_von(b))
        .collect();
    auswahlen.sort_unstable();
    auswahlen.dedup();
    auswahlen
        .into_iter()
        .filter_map(|auswahl| {
            Some(Zeilenwahl {
                auswahl,
                zeile: ort.wahl(auswahl)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kuerzt_auf_die_naechsten_zeilen() {
        assert_eq!(andere_zeilen(3, 0), (vec![1, 2], false));
        let (zeilen, gekuerzt) = andere_zeilen(40, 5);
        assert!(gekuerzt);
        assert_eq!(zeilen.len(), GRENZE_WAHLWIRKUNG);
        assert_eq!(zeilen.first(), Some(&0));
        assert_eq!(zeilen.last(), Some(&32));
        assert!(!zeilen.contains(&5));
    }
}
