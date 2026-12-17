//! Meldung am Umkehrpunkt: Scheitert ein Teil, weil ein bekannter Wert über das Erreichbare
//! hinausgeht (`A = 25,1` bei `A = x*(10 - x)`), sagt [`Ort::loese_erklaert`], bis wohin der
//! Wert noch lösbar ist.

use super::{Mass, Ort, RechenFehler};
use crate::GepruefteFrage;
use crate::id::GroesseId;

/// Höchstzahl der Lösungsläufe der Suche, über alle Kandidaten.
const HOECHSTE_PROBEN: usize = 72;
/// Höchstzahl der Lösungsläufe je bekannter Größe.
const PROBEN_JE_GROESSE: usize = 24;
/// Schritte der Halbierung zwischen lösbarem und verlangtem Wert.
const HALBIERUNGEN: usize = 14;
/// Faktoren auf den verlangten Wert, in der Reihenfolge, in der ein lösbarer Wert gesucht
/// wird: erst nah, dann weit.
const FAKTOREN: [f64; 10] = [0.9, 1.1, 0.7, 1.4, 0.5, 2.0, 0.25, 4.0, 0.1, 10.0];

/// Bis wohin ein bekannter Wert noch lösbar ist.
#[derive(Debug, Clone, PartialEq)]
pub struct Erreichbar {
    /// Name der bekannten Größe.
    pub groesse: String,
    /// Ihre Einheit, wie in der Zeile `quantity`.
    pub einheit: String,
    /// Der verlangte Wert.
    pub verlangt: f64,
    /// Der Wert nahe dem verlangten, der noch lösbar ist (auf etwa vier Stellen).
    pub erreichbar: f64,
    /// Die Unbekannten des gescheiterten Teils am erreichbaren Punkt: Name, Wert, Einheit.
    pub bei: Vec<(String, f64, String)>,
}

impl std::fmt::Display for Erreichbar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            groesse,
            einheit,
            verlangt,
            erreichbar,
            ..
        } = self;
        let wert = |w: &f64| {
            if einheit == "1" {
                format!("{w}")
            } else {
                format!("{w}[{einheit}]")
            }
        };
        let (verlangt, erreichbar) = (wert(verlangt), wert(erreichbar));
        let richtung = self.verlangt > self.erreichbar;
        match (wirknetz_sprache::jetzt(), richtung) {
            (wirknetz_sprache::Sprache::De, true) => write!(
                f,
                "{groesse} = {verlangt} ist nicht erreichbar: lösbar bis etwa {erreichbar}"
            ),
            (wirknetz_sprache::Sprache::De, false) => write!(
                f,
                "{groesse} = {verlangt} ist nicht erreichbar: lösbar ab etwa {erreichbar}"
            ),
            (wirknetz_sprache::Sprache::En, true) => write!(
                f,
                "{groesse} = {verlangt} is not reachable: solvable up to about {erreichbar}"
            ),
            (wirknetz_sprache::Sprache::En, false) => write!(
                f,
                "{groesse} = {verlangt} is not reachable: solvable from about {erreichbar}"
            ),
        }?;
        if !self.bei.is_empty() {
            let bei: Vec<String> = self
                .bei
                .iter()
                .map(|(n, w, e)| {
                    if e == "1" {
                        format!("{n} = {w}")
                    } else {
                        format!("{n} = {w}[{e}]")
                    }
                })
                .collect();
            let bei = bei.join(", ");
            match wirknetz_sprache::jetzt() {
                wirknetz_sprache::Sprache::De => write!(f, " (bei {bei})"),
                wirknetz_sprache::Sprache::En => write!(f, " (at {bei})"),
            }?;
        }
        Ok(())
    }
}

/// Auf vier gültige Stellen gerundet, damit die Meldung keine Rechenreste zeigt.
fn gerundet(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let stellen = 3.0 - x.abs().log10().floor();
    #[expect(clippy::cast_possible_truncation, reason = "kleine ganze Zahl")]
    let faktor = 10f64.powi(stellen as i32);
    (x * faktor).round() / faktor
}

impl<'f, 'm> Ort<'f, 'm> {
    /// Wie [`Ort::loese`], und scheitert ein Teil an einem bekannten Wert, sagt die Meldung,
    /// bis wohin dieser Wert lösbar ist ([`RechenFehler::KeineLoesung`], Feld `erreichbar`).
    ///
    /// Die Suche kostet im Fehlerfall bis zu rund 70 weitere Lösungsläufe (ein lösbarer Wert
    /// nahe dem verlangten, dann Halbierung); im Erfolgsfall nichts. Sie gehört in die
    /// Antwort auf eine Frage, nicht in Schleifen, die viele Orte lösen (Optimierung, Kasten).
    ///
    /// # Errors
    /// Wie [`Ort::loese`].
    pub fn loese_erklaert(self) -> Result<super::Loesung<'f, 'm>, RechenFehler> {
        let vorher = self.clone();
        match self.loese() {
            Err(RechenFehler::KeineLoesung {
                bloecke,
                anlaeufe,
                ohne_bereich,
                erster,
                immer_singulaer,
                erreichbar: _,
            }) => {
                let erreichbar = (!immer_singulaer
                    && matches!(
                        *erster,
                        RechenFehler::KeineKonvergenz { .. } | RechenFehler::NichtAuswertbar { .. }
                    ))
                .then(|| vorher.umkehrpunkt(&bloecke))
                .flatten()
                .map(Box::new);
                Err(RechenFehler::KeineLoesung {
                    bloecke,
                    anlaeufe,
                    ohne_bereich,
                    erster,
                    immer_singulaer,
                    erreichbar,
                })
            }
            ergebnis => ergebnis,
        }
    }

    /// Die bekannte Größe, deren Rücknahme zum Erfolg führt, mit dem kleinsten relativen Weg.
    fn umkehrpunkt(&self, bloecke: &[super::Blockname]) -> Option<Erreichbar> {
        let frage: &GepruefteFrage<'_> = self.frage;
        let teil = frage.teile().iter().find(|t| {
            t.bloecke()
                .map(|b| frage.blockname(b))
                .eq(bloecke.iter().cloned())
        })?;
        let bekannt = frage.bekannt_im_ausschnitt();
        let mut kandidaten: Vec<GroesseId> = Vec::new();
        for b in teil.bloecke() {
            for g in frage.ports(b) {
                if bekannt.contains(&g) && !kandidaten.contains(&g) {
                    kandidaten.push(g);
                }
            }
        }
        let mut proben = 0;
        let mut bester: Option<(f64, Erreichbar)> = None;
        for g in kandidaten {
            if proben >= HOECHSTE_PROBEN {
                break;
            }
            let Some(gefunden) = self.grenze_einer_groesse(g, teil, &mut proben) else {
                continue;
            };
            let weg = (gefunden.erreichbar - gefunden.verlangt).abs() / gefunden.verlangt.abs();
            if bester.as_ref().is_none_or(|(w, _)| weg < *w) {
                bester = Some((weg, gefunden));
            }
        }
        bester.map(|(_, e)| e)
    }

    /// Sucht für die bekannte Größe `g` den lösbaren Wert nahe dem verlangten.
    fn grenze_einer_groesse(
        &self,
        g: GroesseId,
        teil: &crate::Teil,
        proben: &mut usize,
    ) -> Option<Erreichbar> {
        let i = *self.index.get(&g)?;
        let verlangt = *self.werte.get(i)?;
        let groesse = self.frage.groesse(g)?;
        if verlangt == 0.0 || !groesse.wertemenge().ist_stetig() {
            return None;
        }
        let mass: Mass = *self.masse.get(i)?;
        let grenzen = self.grenzen.get(i).copied().flatten();
        let mut eigene = 0;
        let mut probe = |x: f64, proben: &mut usize| -> Option<super::Loesung<'f, 'm>> {
            if eigene >= PROBEN_JE_GROESSE || *proben >= HOECHSTE_PROBEN {
                return None;
            }
            if let Some((u, o)) = grenzen {
                let ux = mass.u(x);
                if !(ux >= u && ux <= o) {
                    return None;
                }
            }
            eigene += 1;
            *proben += 1;
            let mut ort = self.clone();
            *ort.werte.get_mut(i)? = x;
            ort.loese_innen().ok()
        };
        let (mut lieb, mut loesung) = FAKTOREN.iter().find_map(|f| {
            let x = verlangt * f;
            probe(x, proben).map(|l| (x, l))
        })?;
        let mut schlecht = verlangt;
        for _ in 0..HALBIERUNGEN {
            let mitte = mass.x(0.5 * (mass.u(lieb) + mass.u(schlecht)));
            match probe(mitte, proben) {
                Some(l) => {
                    lieb = mitte;
                    loesung = l;
                }
                None => schlecht = mitte,
            }
        }
        let bei = teil
            .groessen()
            .filter_map(|u| {
                Some((
                    self.frage.name_oder_kennung(u),
                    gerundet(loesung.wert(u)?),
                    self.frage.groesse(u)?.einheit().to_owned(),
                ))
            })
            .collect();
        Some(Erreichbar {
            groesse: self.frage.name_oder_kennung(g),
            einheit: groesse.einheit().to_owned(),
            verlangt,
            erreichbar: gerundet(lieb),
            bei,
        })
    }
}
