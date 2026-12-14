//! Anfangswertprobleme Schritt für Schritt (M28 Teil B, Konzept 3.2).
//!
//! Stehen alle Bedingungen eines Teils am Anfang des Bereichs (nur Stellenwerte der
//! Zustände an der unteren Grenze, keine skalare Unbekannte, kein Sprung), löst der Löser
//! das Gitter nicht als ein globales System, sondern marschiert vorwärts: Radau IIA mit drei
//! Stufen (L-stabil, also auch für steife Systeme), je Schritt ein kleiner Newton über die
//! Stufen, Schrittweite aus dem Vergleich eines Schritts mit zwei halben (Ordnung 5 an den
//! Knoten). Das Ergebnis ist ein gewöhnliches Gitter mit Radau-Netz: Kennzahlen, Kurven und
//! Nachweise lesen es wie ein Gauß-Gitter.
//!
//! Kennstellen (`first`, Orte von Extremen) werden Knoten wie in Teil A: nach dem Marsch
//! rückt ihr Ort per Newton aus den Knotenwerten nach; ab der frühesten geänderten Stelle
//! wird neu marschiert (die Schritte davor bleiben).

use std::collections::HashMap;
use std::sync::Arc;

use super::{
    Aufbau, Feldrechnung, Feldteil, Formel, Geometrie, Kennzahl, Lage, Laufplan, Netz, Platz,
    STUFEN, Stand, Verfahren, fest, setze_punkt,
};
use super::{HOECHSTE_ANPASSUNGEN, HOECHSTE_INTERVALLE};
use crate::feld::Teilnetz;
use crate::feld::Verlaufsgrund;
use crate::rechnen::{Ort, RechenFehler, loese_linear};
use crate::struktur::Teil;

use super::Gitterloesung;

/// Ziel des geschätzten lokalen Fehlers je Schritt, bezogen auf die Größenordnung jedes
/// Zustands. Kleiner als [`super::GENAUIGKEIT`], weil sich die Fehler über die Schritte
/// summieren.
const LOKAL: f64 = 1e-12;
/// Höchstzahl der Newton-Schritte über die Stufen eines Schritts.
const STUFEN_NEWTON: usize = 25;
/// Ein Newton-Schritt der Stufen unter diesem Anteil ihrer Größenordnung: gelöst.
const STUFEN_GELOEST: f64 = 1e-13;
/// Beträge unter diesem Anteil des größten Betrags aller Unbekannten sind Rundungsrauschen
/// einer Größe, die eigentlich null ist; als Größenordnung zählt dann 1 wie bei null.
const RAUSCHEN: f64 = 1e-12;
/// Erster Schritt als Anteil des Abschnitts.
const ERSTER_SCHRITT: f64 = 1e-3;
/// Kleinster Schritt als Anteil des Bereichs; darunter meldet der Löser die erreichte
/// Genauigkeit.
const KLEINSTER_SCHRITT: f64 = 1e-14;

/// Ergebnis eines Marsches: Netz, Gitter, gerechnete Schritte. Fehler: erreichte Genauigkeit
/// und Intervalle (Schritt zu klein, zu viele Intervalle) oder `None` (intern).
type Marschergebnis = Result<(Netz, Vec<f64>, usize), Option<(f64, usize)>>;

/// Ein gelöstes Intervall: Anfang, Breite, Werte (Zustände am Anfang, Steigungen und
/// algebraische Werte je Stufe wie im Gitter).
#[derive(Debug, Clone)]
struct Schritt {
    x: f64,
    h: f64,
    daten: Vec<f64>,
}

/// Erkennt einen Teil, der sich vorwärts lösen lässt: ein aktiver Plan, kein Schwanz,
/// nur Bedingungen, jede liest nur Zustände an der unteren Grenze, so viele wie Zustände,
/// und so viele Feldblöcke wie höchste Ableitungen und algebraische Verläufe.
pub(super) fn anfangswertproblem(
    rechnung: &Feldrechnung,
    feldteil: Option<&Feldteil>,
    aufbau: &Aufbau,
    lagen: &HashMap<usize, Lage>,
) -> Option<usize> {
    let teil = feldteil?;
    let [(nr, _)] = aufbau.aktiv.as_slice() else {
        return None;
    };
    let nr = *nr;
    let plan = rechnung.plaene.get(nr)?;
    let lage = lagen.get(&nr)?;
    let passt = aufbau.schwanz.is_empty()
        && plan.spruenge.is_empty()
        && plan.ny() > 0
        && plan.bloecke.len() == plan.nf() + plan.alg
        && teil.zeilen.len() == plan.ny()
        && teil.zeilen.iter().all(|z| z.bedingung)
        && teil.kennzahlen.iter().all(|k| match k {
            Kennzahl::Stelle {
                plan: p,
                formel,
                stelle,
            } => {
                *p == nr
                    && lage.platz.get(*stelle) == Some(&0)
                    && formel.ableitungen.iter().all(|(platz, _)| match platz {
                        Platz::Punkt(o) => *o <= plan.ny(),
                        Platz::Skalar(_) => true,
                        Platz::Kennzahl(_) => false,
                    })
            }
            Kennzahl::Extrem { .. }
            | Kennzahl::Integral { .. }
            | Kennzahl::Erste { .. }
            | Kennzahl::Sprung { .. } => false,
        });
    passt.then_some(nr)
}

impl Laufplan {
    /// Die Zustände am Ende eines Intervalls aus seinen Werten.
    fn ende(&self, h: f64, daten: &[f64]) -> Option<Vec<f64>> {
        let b = Verfahren::Radau.basis(1.0).int;
        (0..self.ny())
            .map(|s| {
                let mut summe = 0.0;
                for (q, bq) in b.iter().enumerate() {
                    summe += bq * daten.get(self.spalte_k(0, q, s))?;
                }
                Some(daten.get(s)? + h * summe)
            })
            .collect()
    }
}

/// Der Marsch über einen Plan: Formeln, Belegung, Größenordnungen.
struct Marsch<'p> {
    plan: &'p Laufplan,
    wahl: Vec<Vec<usize>>,
    werte: Vec<f64>,
    stapel: Vec<f64>,
    /// Größter Betrag jedes Zustands und jedes algebraischen Verlaufs bisher.
    zustand: Vec<f64>,
    alg: Vec<f64>,
    netz: Arc<Netz>,
}

impl Marsch<'_> {
    /// Löst die Stufen eines Schritts von `x` mit Breite `h` im Abschnitt `k` aus den
    /// Zuständen `y`; `start` sind Startwerte der Stufen. Ergebnis: die Werte des
    /// Intervalls wie im Gitter.
    fn stufen(&mut self, x: f64, h: f64, k: usize, y: &[f64], start: &[f64]) -> Option<Vec<f64>> {
        let plan = self.plan;
        let ny = plan.ny();
        let m = STUFEN * (ny + plan.alg);
        let geo = Geometrie {
            p: vec![x, x + h],
            dp: Vec::new(),
            netz: Arc::clone(&self.netz),
        };
        let mut gitter = Vec::with_capacity(plan.gitterspalten(1));
        gitter.extend_from_slice(y);
        gitter.extend_from_slice(start.get(..m)?);
        gitter.extend(std::iter::repeat_n(0.0, ny));
        // Größenordnung jeder Unbekannten.
        let groesster = self.groesster();
        let mut ref_u = Vec::with_capacity(m);
        for _ in 0..STUFEN {
            for s in 0..ny {
                ref_u.push(ordnung(*self.zustand.get(s)?, groesster) / h);
            }
        }
        for _ in 0..STUFEN {
            ref_u.extend(self.alg.iter().map(|&a| ordnung(a, groesster)));
        }
        let c = Verfahren::Radau.stellen();
        for _ in 0..STUFEN_NEWTON {
            let mut a = Vec::with_capacity(m);
            let mut r = Vec::with_capacity(m);
            for &cq in &c {
                let punkt = plan.punkt(&geo, &gitter, 0, cq)?;
                let q = c.iter().position(|&v| v.total_cmp(&cq).is_eq())?;
                for s in 0..ny {
                    if plan.oben.contains(&s) {
                        continue;
                    }
                    let mut zeile = vec![0.0; m];
                    *zeile.get_mut(plan.spalte_k(0, q, s) - ny)? += 1.0;
                    for &(spalte, f) in plan.spalten(&punkt, 2 + s).iter() {
                        if let Some(z) = spalte.checked_sub(ny).and_then(|j| zeile.get_mut(j)) {
                            *z -= f;
                        }
                    }
                    a.push(zeile);
                    r.push(gitter.get(plan.spalte_k(0, q, s))? - punkt.werte.get(2 + s)?);
                }
                setze_punkt(&mut self.werte, plan.basis, &punkt.werte)?;
                for b in 0..plan.bloecke.len() {
                    let formel: &Formel = plan.blockformel(b, k, &self.wahl)?;
                    let wert = formel.wert(&self.werte, &mut self.stapel)?;
                    let mut zeile = vec![0.0; m];
                    for (platz, d) in formel.ableitungen(&self.werte, &mut self.stapel)? {
                        match platz {
                            Platz::Punkt(o) => {
                                for &(spalte, f) in plan.spalten(&punkt, o).iter() {
                                    if let Some(z) =
                                        spalte.checked_sub(ny).and_then(|j| zeile.get_mut(j))
                                    {
                                        *z += d * f;
                                    }
                                }
                            }
                            Platz::Skalar(_) => {}
                            Platz::Kennzahl(_) => return None,
                        }
                    }
                    a.push(zeile);
                    r.push(wert);
                }
            }
            // Zeilen auf ihren größten Eintrag beziehen.
            for (zeile, rest) in a.iter_mut().zip(r.iter_mut()) {
                let g = zeile.iter().fold(0.0_f64, |g, v| g.max(v.abs()));
                if g > 0.0 {
                    for v in zeile.iter_mut() {
                        *v /= g;
                    }
                    *rest /= g;
                }
            }
            let d = loese_linear(a, r.iter().map(|v| -v).collect())?;
            let mut groesster = 0.0_f64;
            for (j, dj) in d.iter().enumerate() {
                let u = gitter.get_mut(ny + j)?;
                *u += dj;
                let bezug = ref_u.get(j)?.max(u.abs());
                groesster = groesster.max(dj.abs() / bezug);
            }
            if !groesster.is_finite() {
                return None;
            }
            if groesster <= STUFEN_GELOEST {
                gitter.truncate(plan.je_intervall());
                return Some(gitter);
            }
        }
        None
    }

    /// Größenordnung je Zustand für den Fehler eines Schritts.
    fn skala(&self, s: usize, y: &[f64], neu: &[f64], groesster: f64) -> f64 {
        let z = self.zustand.get(s).copied().unwrap_or(0.0);
        let a = y.get(s).map_or(0.0, |v| v.abs());
        let b = neu.get(s).map_or(0.0, |v| v.abs());
        ordnung(z.max(a).max(b), groesster)
    }

    /// Der größte bisher gesehene Betrag aller Unbekannten, für [`ordnung`].
    fn groesster(&self) -> f64 {
        self.zustand
            .iter()
            .chain(&self.alg)
            .fold(0.0_f64, |g, v| g.max(*v))
    }

    /// Merkt die Beträge eines angenommenen Intervalls.
    fn merke(&mut self, daten: &[f64]) {
        let plan = self.plan;
        for (s, z) in self.zustand.iter_mut().enumerate() {
            if let Some(y) = daten.get(s) {
                *z = z.max(y.abs());
            }
        }
        for q in 0..STUFEN {
            for (a, z) in self.alg.iter_mut().enumerate() {
                if let Some(v) = daten.get(plan.spalte_z(0, q, a)) {
                    *z = z.max(v.abs());
                }
            }
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "Schritt, halbe Schritte, Fehler und Netz in einem Gang"
    )]
    /// Marschiert über alle Abschnitte `p`, nach den schon gelösten Schritten `vorne`.
    /// Ergebnis: Netz und Gitter.
    fn laufe(&mut self, p: &[f64], y0: &[f64], vorne: Vec<Schritt>) -> Marschergebnis {
        let plan = self.plan;
        let ny = plan.ny();
        let m = STUFEN * (ny + plan.alg);
        let spanne = match (p.first(), p.last()) {
            (Some(a), Some(b)) => b - a,
            _ => return Err(None),
        };
        let mut schritte = vorne;
        let mut y = y0.to_vec();
        let mut start = vec![0.0; m];
        let mut h = f64::NAN;
        if let Some(letzter) = schritte.last() {
            y = plan.ende(letzter.h, &letzter.daten).ok_or(None)?;
            start = letzter.daten.get(ny..).ok_or(None)?.to_vec();
            h = letzter.h;
        }
        for d in schritte.iter().map(|s| s.daten.clone()).collect::<Vec<_>>() {
            self.merke(&d);
        }
        let mut gerechnet = 0;
        for (k, w) in p.windows(2).enumerate() {
            let [a, b] = w else {
                return Err(None);
            };
            let (a, b) = (*a, *b);
            let mut x = schritte.last().map_or(a, |s| s.x + s.h).max(a);
            if x >= b - KLEINSTER_SCHRITT * spanne {
                continue;
            }
            if !h.is_finite() {
                h = ERSTER_SCHRITT * (b - a);
            }
            while x < b {
                let rest = b - x;
                if h >= rest || rest - h < 0.1 * h {
                    h = rest;
                }
                if h <= KLEINSTER_SCHRITT * spanne {
                    return Err(Some((f64::NAN, schritte.len())));
                }
                if schritte.len() + 2 > HOECHSTE_INTERVALLE {
                    return Err(Some((f64::NAN, schritte.len())));
                }
                let halb = 0.5 * h;
                let ganz = self.stufen(x, h, k, &y, &start);
                let erste = ganz
                    .as_ref()
                    .and_then(|_| self.stufen(x, halb, k, &y, &start));
                let ym = erste.as_ref().and_then(|e| plan.ende(halb, e));
                let zweite = match (&erste, &ym) {
                    (Some(e), Some(ym)) => {
                        let s = e.get(ny..).map(<[f64]>::to_vec);
                        s.and_then(|s| self.stufen(x + halb, halb, k, ym, &s))
                    }
                    _ => None,
                };
                gerechnet += 3;
                let (Some(ganz), Some(erste), Some(_), Some(zweite)) = (ganz, erste, ym, zweite)
                else {
                    h *= 0.25;
                    continue;
                };
                let (Some(y_ganz), Some(y_halb)) = (plan.ende(h, &ganz), plan.ende(halb, &zweite))
                else {
                    h *= 0.25;
                    continue;
                };
                let mut fehler = 0.0_f64;
                let groesster = self.groesster();
                for s in 0..ny {
                    let d = y_ganz.get(s).zip(y_halb.get(s)).map(|(g, hb)| g - hb);
                    let d = d.unwrap_or(f64::NAN);
                    fehler = fehler.max(d.abs() / 31.0 / self.skala(s, &y, &y_halb, groesster));
                }
                if fehler.is_nan() {
                    h *= 0.25;
                    continue;
                }
                let faktor = if fehler > 0.0 {
                    (0.9 * (LOKAL / fehler).powf(1.0 / 6.0)).clamp(0.2, 4.0)
                } else {
                    4.0
                };
                if fehler > LOKAL {
                    h *= faktor.min(0.9);
                    continue;
                }
                self.merke(&erste);
                self.merke(&zweite);
                start = zweite.get(ny..).ok_or(None)?.to_vec();
                schritte.push(Schritt {
                    x,
                    h: halb,
                    daten: erste,
                });
                schritte.push(Schritt {
                    x: x + halb,
                    h: halb,
                    daten: zweite,
                });
                y = y_halb;
                x = if h >= rest { b } else { x + h };
                h *= faktor;
            }
        }
        // Netz und Gitter: Knoten je Abschnitt bezogen auf seine Bruchstellen.
        let mut anteile: Vec<Vec<f64>> = vec![vec![0.0]; p.len().saturating_sub(1)];
        let mut gitter = Vec::with_capacity(schritte.len() * plan.je_intervall() + ny);
        for s in &schritte {
            let ende = s.x + s.h;
            let k = p
                .partition_point(|&q| q <= s.x + 0.5 * s.h)
                .saturating_sub(1)
                .min(anteile.len().saturating_sub(1));
            let (Some(a), Some(b)) = (p.get(k), p.get(k + 1)) else {
                return Err(None);
            };
            let liste = anteile.get_mut(k).ok_or(None)?;
            liste.push(if (b - ende).abs() <= KLEINSTER_SCHRITT * spanne {
                1.0
            } else {
                (ende - a) / (b - a)
            });
            gitter.extend_from_slice(&s.daten);
        }
        if anteile.iter().any(|a| a.len() < 2) {
            return Err(None);
        }
        let letzter = schritte.last().ok_or(None)?;
        gitter.extend(plan.ende(letzter.h, &letzter.daten).ok_or(None)?);
        Ok((Netz::aus(anteile, Verfahren::Radau), gitter, gerechnet))
    }
}

impl Ort<'_, '_> {
    /// Zustände am Anfang aus den Bedingungen (kleiner Newton über die Zustände).
    fn startwerte(
        &self,
        rechnung: &Feldrechnung,
        teil: &Feldteil,
        plan: &Laufplan,
        von: f64,
    ) -> Option<Vec<f64>> {
        let ny = plan.ny();
        let mut y: Vec<f64> = plan
            .zustaende
            .iter()
            .map(|z| self.index.get(z).and_then(|&i| self.werte.get(i)).copied())
            .collect::<Option<_>>()?;
        let mut werte = vec![0.0; rechnung.laenge];
        werte
            .get_mut(..self.werte.len())?
            .copy_from_slice(&self.werte);
        let mut stapel = Vec::new();
        for _ in 0..STUFEN_NEWTON {
            let mut punkt = vec![0.0; plan.breite()];
            *punkt.first_mut()? = von;
            punkt.get_mut(1..=ny)?.copy_from_slice(&y);
            // Kennzahlen (Stellenwerte am Anfang) und ihre Ableitungen nach den Zuständen.
            let mut d_kenn = Vec::with_capacity(teil.kennzahlen.len());
            for (k, kennzahl) in teil.kennzahlen.iter().enumerate() {
                let Kennzahl::Stelle { formel, .. } = kennzahl else {
                    return None;
                };
                setze_punkt(&mut werte, plan.basis, &punkt)?;
                let wert = formel.wert(&werte, &mut stapel)?;
                let mut d = vec![0.0; ny];
                for (platz, ab) in formel.ableitungen(&werte, &mut stapel)? {
                    if let Platz::Punkt(o) = platz
                        && o >= 1
                        && let Some(v) = d.get_mut(o - 1)
                    {
                        *v += ab;
                    }
                }
                *werte.get_mut(teil.basis + k)? = wert;
                d_kenn.push(d);
            }
            let mut a = Vec::with_capacity(ny);
            let mut r = Vec::with_capacity(ny);
            for zeile in &teil.zeilen {
                let rest = zeile.formel.wert(&werte, &mut stapel)?;
                let mut reihe = vec![0.0; ny];
                for (platz, ab) in zeile.formel.ableitungen(&werte, &mut stapel)? {
                    if let Platz::Kennzahl(k) = platz {
                        for (v, dk) in reihe.iter_mut().zip(d_kenn.get(k)?) {
                            *v += ab * dk;
                        }
                    }
                }
                let g = reihe.iter().fold(0.0_f64, |g, v| g.max(v.abs()));
                if g > 0.0 {
                    for v in &mut reihe {
                        *v /= g;
                    }
                }
                a.push(reihe);
                r.push(-rest / g.max(f64::MIN_POSITIVE));
            }
            let d = loese_linear(a, r)?;
            let mut groesster = 0.0_f64;
            for (yi, di) in y.iter_mut().zip(&d) {
                *yi += di;
                groesster = groesster.max(di.abs() / fest(yi.abs()));
            }
            if !groesster.is_finite() {
                return None;
            }
            if groesster <= STUFEN_GELOEST {
                return Some(y);
            }
        }
        None
    }

    /// Löst ein Anfangswertproblem vorwärts (siehe Modul). Setzt Lage, Aufbau und Stand
    /// so, wie sie der globale Newton hinterlässt.
    #[expect(
        clippy::too_many_arguments,
        reason = "Rechnung, Aufbau, Lagen und Stand eines Teils wie im Newton"
    )]
    pub(super) fn marschiere(
        &mut self,
        rechnung: &Feldrechnung,
        nr: usize,
        feldteil: &Feldteil,
        teil: Option<&Teil>,
        aufbau: &mut Aufbau,
        lagen: &mut HashMap<usize, Lage>,
        fest_gitter: &HashMap<Teilnetz, Gitterloesung>,
        stand: &mut Stand,
    ) -> Result<usize, RechenFehler> {
        let plan = rechnung.plaene.get(nr).ok_or(RechenFehler::intern())?;
        let bloecke = teil.map(|t| self.blocknamen(t)).unwrap_or_default();
        let ort_wert = |werte: &[f64], g| self.index.get(&g).and_then(|&i| werte.get(i)).copied();
        let mut anteile: Vec<Option<f64>> = vec![None; plan.kennstellen.len()];
        let werte = self.werte.clone();
        let (lage, p) = rechnung.lage(nr, &|g| ort_wert(&werte, g), &anteile)?;
        let von = *p.first().ok_or(RechenFehler::intern())?;
        let y0 = self
            .startwerte(rechnung, feldteil, plan, von)
            .ok_or_else(|| RechenFehler::Singulaer {
                bloecke: bloecke.clone(),
            })?;
        let mut ort = vec![0.0; rechnung.laenge];
        ort.get_mut(..self.werte.len())
            .ok_or(RechenFehler::intern())?
            .copy_from_slice(&self.werte);
        let mut marsch = Marsch {
            plan,
            wahl: Vec::new(),
            werte: ort,
            stapel: Vec::new(),
            zustand: vec![0.0; plan.ny()],
            alg: vec![0.0; plan.alg],
            netz: Arc::new(Netz::aus(vec![vec![0.0, 1.0]], Verfahren::Radau)),
        };
        let mut vorne = Vec::new();
        let mut lage = lage;
        let mut p = p;
        for runde in 0..=HOECHSTE_ANPASSUNGEN {
            let geo = Geometrie {
                p: p.clone(),
                dp: Vec::new(),
                netz: Arc::clone(&lage.netz),
            };
            marsch.wahl = plan
                .waehle(&geo, &mut marsch.werte, &mut marsch.stapel)
                .ok_or(RechenFehler::intern())?;
            marsch.zustand.iter_mut().for_each(|z| *z = 0.0);
            marsch.alg.iter_mut().for_each(|z| *z = 0.0);
            let (netz, gitter, _) = marsch.laufe(&p, &y0, vorne).map_err(|e| match e {
                Some((erreicht, intervalle)) => RechenFehler::Verlauf(Verlaufsgrund::Ungenau {
                    lauf: plan.name.clone(),
                    erreicht,
                    intervalle,
                }),
                None => RechenFehler::intern(),
            })?;
            lage.netz = Arc::new(netz);
            aufbau.aktiv = vec![(nr, 0)];
            aufbau.gitter = gitter.len();
            stand.gitter = gitter;
            lagen.insert(nr, lage.clone());
            self.geometrie_setzen(rechnung, aufbau, lagen, fest_gitter, stand)
                .ok_or(RechenFehler::intern())?;
            // Kennstellen nachrücken.
            let rechner = rechnung.rechner(aufbau, &self.masse, fest_gitter, lagen);
            let nutzbar = aufbau.nutzbar.get(&nr);
            let mut neu = Vec::with_capacity(anteile.len());
            for k in 0..anteile.len() {
                if nutzbar.is_some_and(|n| n.get(k).copied().unwrap_or(false)) {
                    neu.push(rechner.kennstelle_neu(stand, nr, k, &self.werte)?);
                } else {
                    neu.push(None);
                }
            }
            if neu == anteile || runde == HOECHSTE_ANPASSUNGEN {
                // Schritte: die Intervalle des Netzes (jeder angenommene Schritt sind zwei).
                return Ok(stand.geometrie.get(&nr).map_or(0, Geometrie::intervalle));
            }
            // Ab der frühesten geänderten Kennstelle neu marschieren.
            let spanne = p.last().copied().unwrap_or(von) - von;
            let mut ab = f64::INFINITY;
            for (alt, jetzt) in anteile.iter().zip(&neu) {
                if alt != jetzt {
                    for a in [alt, jetzt].into_iter().flatten() {
                        ab = ab.min(von + a * spanne);
                    }
                }
            }
            let geo = stand.geometrie.get(&nr).ok_or(RechenFehler::intern())?;
            let je = plan.je_intervall();
            vorne = Vec::new();
            for i in 0..geo.intervalle() {
                let iv = geo.intervall(i).ok_or(RechenFehler::intern())?;
                if iv.x + iv.h >= ab - 1e-9 * spanne {
                    break;
                }
                let daten = stand
                    .gitter
                    .get(i * je..(i + 1) * je)
                    .ok_or(RechenFehler::intern())?
                    .to_vec();
                vorne.push(Schritt {
                    x: iv.x,
                    h: iv.h,
                    daten,
                });
            }
            anteile = neu;
            let werte = self.werte.clone();
            (lage, p) = rechnung.lage(nr, &|g| ort_wert(&werte, g), &anteile)?;
        }
        Err(RechenFehler::intern())
    }
}

/// Größenordnung eines Betrags: Rundungsrauschen (unter [`RAUSCHEN`] mal dem größten
/// bisher gesehenen Betrag `groesster`) zählt wie null. Sonst würde eine Größe, die
/// eigentlich null ist, an ihrem Rauschen von 1e-32 gemessen, und der Newton der Stufen
/// käme nie an.
fn ordnung(betrag: f64, groesster: f64) -> f64 {
    fest(if betrag > RAUSCHEN * groesster {
        betrag
    } else {
        0.0
    })
}
