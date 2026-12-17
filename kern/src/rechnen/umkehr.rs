//! Meldung am Umkehrpunkt: Scheitert ein Teil, weil ein bekannter Wert über das Erreichbare
//! hinausgeht (`A = 25,1` bei `A = x*(10 - x)`), sagt [`Ort::loese_erklaert`], bis wohin der
//! Wert noch lösbar ist.

use super::{Mass, Ort, RechenFehler, Teilart};
use crate::GepruefteFrage;
use crate::id::GroesseId;

/// Höchstzahl der Newton-Läufe der Suche, über alle Kandidaten.
const HOECHSTE_PROBEN: usize = 60;
/// Höchstzahl der Newton-Läufe je bekannter Größe.
const PROBEN_JE_GROESSE: usize = 30;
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
    /// Die gesuchten Größen der Frage unter ihnen; nur sie nennt der Text.
    pub gesucht: Vec<String>,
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
        let genannt: Vec<&(String, f64, String)> = {
            let gesucht: Vec<_> = self
                .bei
                .iter()
                .filter(|(n, ..)| self.gesucht.contains(n))
                .collect();
            if gesucht.is_empty() {
                self.bei.iter().take(3).collect()
            } else {
                gesucht
            }
        };
        if !genannt.is_empty() {
            let bei: Vec<String> = genannt
                .iter()
                .map(|(n, w, e)| {
                    let w = gerundet_nah(*w);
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

/// Auf vier gültige Stellen gerundet, damit die Meldung keine Rechenreste zeigt, zur
/// lösbaren Seite hin (`abwaerts`: der lösbare Wert liegt unter dem verlangten), damit der
/// genannte Wert sicher lösbar ist.
fn gerundet(x: f64, abwaerts: bool) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    let stellen = 3.0 - x.abs().log10().floor();
    #[expect(clippy::cast_possible_truncation, reason = "kleine ganze Zahl")]
    let faktor = 10f64.powi(stellen as i32);
    let y = x * faktor;
    (if abwaerts { y.floor() } else { y.ceil() }) / faktor
}

/// Auf vier gültige Stellen zum nächsten Wert gerundet (für Angaben im Text).
fn gerundet_nah(x: f64) -> f64 {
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
    /// Die Suche besteht nur aus einzelnen, warm gestarteten Newton-Läufen des gescheiterten
    /// Teils (höchstens 60) und kostet nur im Fehlerfall; ohne Verläufe in der Frage.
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
                let erreichbar = (!immer_singulaer && vorher.frage.bedarf().is_empty())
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
        let nr = frage.teile().iter().position(|t| {
            t.bloecke()
                .map(|b| frage.blockname(b))
                .eq(bloecke.iter().cloned())
        })?;
        let zeilen = self.zeilen_der_teile(None).ok()?;
        let teile = frage.teile();
        let teil = teile.get(nr)?;
        let ports = |t: &crate::Teil| -> Vec<GroesseId> {
            t.bloecke().flat_map(|b| frage.ports(b)).collect()
        };
        // Die Teile davor einmal lösen; hängt eine Größe von ihnen ab, wird sie je Probe neu
        // gelöst.
        let mut basis = self.clone();
        for (t, z) in teile.iter().zip(&zeilen).take(nr) {
            basis.loese_teil(t, &Teilart::Gewoehnlich(z)).ok()?;
        }
        let bekannt = frage.bekannt_im_ausschnitt();
        let mut kandidaten: Vec<GroesseId> = Vec::new();
        for g in ports(teil) {
            if bekannt.contains(&g) && !kandidaten.contains(&g) {
                kandidaten.push(g);
            }
        }
        let mut proben = 0;
        let mut bester: Option<(f64, Erreichbar)> = None;
        for g in kandidaten {
            if proben >= HOECHSTE_PROBEN {
                break;
            }
            let frueh = teile.iter().take(nr).any(|t| ports(t).contains(&g));
            let Some(gefunden) =
                self.grenze_einer_groesse(g, nr, &zeilen, &basis, frueh, &mut proben)
            else {
                continue;
            };
            let weg = (gefunden.erreichbar - gefunden.verlangt).abs() / gefunden.verlangt.abs();
            if bester.as_ref().is_none_or(|(w, _)| weg < *w) {
                bester = Some((weg, gefunden));
            }
        }
        bester.map(|(_, e)| e)
    }

    /// Sucht für die bekannte Größe `g` den lösbaren Wert nahe dem verlangten. `basis` ist
    /// der Ort nach den Teilen vor dem gescheiterten; hängt `g` von ihnen ab (`frueh`), werden
    /// sie je Probe neu gelöst.
    #[expect(
        clippy::too_many_lines,
        reason = "Proben, Klammerung und Halbierung in einem Durchgang"
    )]
    fn grenze_einer_groesse(
        &self,
        g: GroesseId,
        nr: usize,
        zeilen: &[Vec<super::Zeile>],
        basis: &Ort<'f, 'm>,
        frueh: bool,
        proben: &mut usize,
    ) -> Option<Erreichbar> {
        let frage = self.frage;
        let i = *self.index.get(&g)?;
        let verlangt = *self.werte.get(i)?;
        let groesse = frage.groesse(g)?;
        if verlangt == 0.0 || !groesse.wertemenge().ist_stetig() {
            return None;
        }
        let teil = frage.teile().get(nr)?;
        let zeilen_teil = zeilen.get(nr)?;
        let unbekannt: Vec<usize> = teil
            .groessen()
            .map(|u| self.index.get(&u).copied())
            .collect::<Option<_>>()?;
        let mass: Mass = *self.masse.get(i)?;
        let grenzen = self.grenzen.get(i).copied().flatten();
        let start0: Vec<f64> = unbekannt
            .iter()
            .map(|&u| basis.werte.get(u).copied())
            .collect::<Option<_>>()?;
        let mut eigene = 0;
        // Ein einzelner Newton-Lauf des Teils mit `g = x`, gestartet bei `start`.
        let mut probe = |x: f64, start: &[f64], proben: &mut usize| -> Option<Vec<f64>> {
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
            let mut ort = basis.clone();
            *ort.werte.get_mut(i)? = x;
            if frueh {
                for (t, z) in frage.teile().iter().zip(zeilen).take(nr) {
                    ort.loese_teil(t, &Teilart::Gewoehnlich(z)).ok()?;
                }
            }
            for (&u, &w) in unbekannt.iter().zip(start) {
                *ort.werte.get_mut(u)? = w;
            }
            ort.newton_art(teil, &Teilart::Gewoehnlich(zeilen_teil))
                .ok()?;
            unbekannt
                .iter()
                .map(|&u| ort.werte.get(u).copied())
                .collect()
        };
        // Kalte Starts: der erste Start des Teils und zwei gestreute (ein Start auf einer
        // singulären Stelle, etwa x = y = 1 bei Kreis und Gerade, löst sonst nichts).
        let mut kalt = vec![start0.clone()];
        for n in 1..=2 {
            let mut start = Vec::with_capacity(unbekannt.len());
            for (j, (&u, &x0)) in unbekannt.iter().zip(&start0).enumerate() {
                let basis_zahl = super::HALTON_BASEN
                    .get(j % super::HALTON_BASEN.len())
                    .copied()?;
                let h = super::van_der_corput(n, basis_zahl);
                let m = *self.masse.get(u)?;
                start.push(m.x(self.anlauf_u(u, x0, n, h).ok()?));
            }
            kalt.push(start);
        }
        let (mut lieb, mut loesung) = FAKTOREN.iter().find_map(|f| {
            let x = verlangt * f;
            kalt.iter()
                .find_map(|start| probe(x, start, proben))
                .map(|l| (x, l))
        })?;
        let mut schlecht = verlangt;
        for _ in 0..HALBIERUNGEN {
            let mitte = mass.x(0.5 * (mass.u(lieb) + mass.u(schlecht)));
            match probe(mitte, &loesung, proben) {
                Some(l) => {
                    lieb = mitte;
                    loesung = l;
                }
                None => schlecht = mitte,
            }
        }
        let gesucht_ids = frage.gesucht();
        let bei = teil
            .groessen()
            .zip(&loesung)
            .filter_map(|(u, &w)| {
                Some((
                    frage.name_oder_kennung(u),
                    w,
                    frage.groesse(u)?.einheit().to_owned(),
                ))
            })
            .collect();
        let gesucht = teil
            .groessen()
            .filter(|u| gesucht_ids.contains(u))
            .map(|u| frage.name_oder_kennung(u))
            .collect();
        Some(Erreichbar {
            groesse: frage.name_oder_kennung(g),
            einheit: groesse.einheit().to_owned(),
            verlangt,
            erreichbar: gerundet(lieb, lieb < verlangt),
            bei,
            gesucht,
        })
    }
}
