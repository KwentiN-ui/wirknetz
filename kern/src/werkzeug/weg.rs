//! Wege der Skizze (`path Weg A B C`): Lage, Richtung und Krümmung über der Bogenlänge.
//!
//! Der Weg besteht aus Stücken (Strecke oder Bogen), die in der Reihenfolge der Punkte
//! durchlaufen werden. Jedes Stück hat eine geschlossene Formel der Punktkoordinaten und der
//! Bogenlänge `t` ab seinem Anfang; die Formeln stehen einmal da, für die Zeichenlage (`f64`)
//! und für die Gleichungen (`Ausdruck`) mit dem [`Zahlwerk`] der Fläche.
//!
//! Die Richtung der Tangente wird stetig fortgesetzt: Der Anfangswinkel ist der der
//! gezeichneten Lage (`atan2`, eine Konstante), alle Änderungen danach sind Winkel zwischen
//! Vektoren (`2·atan(s / (|u||v| + c))`) und Bogenwinkel. So bleibt der Winkel auch bei
//! geändertem Maß auf demselben Ast und wird nie auf ±π gefaltet.

use super::flaeche::{Zahlwerk, betrag_quadrat, differenz, laenge, rr, sektorwinkel};
use super::skizze::{Form, PunktNr, Skizze, Weg, Wegstueck};

/// Die Art eines Stücks mit seinen Größen.
#[derive(Debug, Clone)]
enum Teilart<T> {
    /// Strecke ab `anfang` in Richtung `richtung` (Einheitsvektor).
    Gerade { anfang: [T; 2], richtung: [T; 2] },
    /// Bogen um `mitte`, der Anfangsradius `u` (Vektor von der Mitte zum Anfang des Stücks)
    /// wird mit `vorzeichen` (`+1` gegen den Uhrzeiger) gedreht.
    Bogen {
        mitte: [T; 2],
        u: [T; 2],
        radius: T,
        vorzeichen: f64,
    },
}

/// Ein Stück des Wegs mit seiner Lage auf der Bogenlänge.
#[derive(Debug, Clone)]
pub(crate) struct Wegteil<T> {
    /// Bogenlänge am Anfang des Stücks.
    pub(crate) anfang: T,
    /// Länge des Stücks.
    pub(crate) laenge: T,
    /// Winkel der Tangente am Anfang des Stücks.
    winkel: T,
    art: Teilart<T>,
}

/// Anfangs- und Endtangente (nicht normiert) eines Stücks in Laufrichtung des Wegs.
fn tangenten<T: Zahlwerk>(
    stueck: Wegstueck,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<([T; 2], [T; 2])> {
    let drehe = |u: &[T; 2], links: bool| {
        if links {
            [u[1].clone().mal_zahl(-1.0), u[0].clone()]
        } else {
            [u[1].clone(), u[0].clone().mal_zahl(-1.0)]
        }
    };
    Some(match stueck.form {
        Form::Linie { anfang, ende } => {
            let d = differenz(&punkt(ende)?, &punkt(anfang)?);
            if stueck.vorwaerts {
                (d.clone(), d)
            } else {
                let d = [d[0].clone().mal_zahl(-1.0), d[1].clone().mal_zahl(-1.0)];
                (d.clone(), d)
            }
        }
        Form::Bogen {
            mitte,
            anfang,
            ende,
        } => {
            let m = punkt(mitte)?;
            let (ua, ue) = (differenz(&punkt(anfang)?, &m), differenz(&punkt(ende)?, &m));
            if stueck.vorwaerts {
                (drehe(&ua, true), drehe(&ue, true))
            } else {
                (drehe(&ue, false), drehe(&ua, false))
            }
        }
        Form::Kreis { .. } => return None,
    })
}

/// Der Winkel von `u` nach `v` in `(-π, π)`, ohne `atan2`: `2·atan(u×v / (|u||v| + u·v))`.
fn zwischen<T: Zahlwerk>(u: &[T; 2], v: &[T; 2]) -> T {
    let c = u[0]
        .clone()
        .mal(v[0].clone())
        .plus(u[1].clone().mal(v[1].clone()));
    let s = u[0]
        .clone()
        .mal(v[1].clone())
        .minus(u[1].clone().mal(v[0].clone()));
    s.durch(rr(u, v).plus(c)).atan().mal_zahl(2.0)
}

/// Die Stücke des Wegs `weg` mit Lage und Winkel. `None`, wenn ein Punkt fehlt.
#[must_use]
pub(crate) fn wegteile<T: Zahlwerk>(
    skizze: &Skizze,
    weg: &Weg,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<Vec<Wegteil<T>>> {
    // Der Winkel der gezeichneten Anfangsrichtung ist der Bezug aller Winkel.
    let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    let (erste, _) = tangenten::<f64>(*weg.stuecke.first()?, &lage)?;
    let bezug = erste[1].atan2(erste[0]);
    let bezugsvektor = [T::zahl(bezug.cos()), T::zahl(bezug.sin())];
    let mut teile: Vec<Wegteil<T>> = Vec::with_capacity(weg.stuecke.len());
    let mut bisher = T::zahl(0.0);
    let mut ende_winkel: Option<(T, [T; 2])> = None;
    for &stueck in &weg.stuecke {
        let (t0, t1) = tangenten(stueck, punkt)?;
        let winkel = match ende_winkel {
            None => T::zahl(bezug).plus(zwischen(&bezugsvektor, &t0)),
            Some((w, ref t)) => w.plus(zwischen(t, &t0)),
        };
        let (l, art, drehung) = match stueck.form {
            Form::Linie { anfang, ende } => {
                let (a, e) = if stueck.vorwaerts {
                    (anfang, ende)
                } else {
                    (ende, anfang)
                };
                let (a, e) = (punkt(a)?, punkt(e)?);
                let l = laenge(stueck.form, punkt)?;
                let d = differenz(&e, &a);
                let richtung = [d[0].clone().durch(l.clone()), d[1].clone().durch(l.clone())];
                (
                    l,
                    Teilart::Gerade {
                        anfang: a,
                        richtung,
                    },
                    T::zahl(0.0),
                )
            }
            Form::Bogen {
                mitte,
                anfang,
                ende,
            } => {
                let m = punkt(mitte)?;
                let rand = if stueck.vorwaerts { anfang } else { ende };
                let u = differenz(&punkt(rand)?, &m);
                let radius = betrag_quadrat(&u).wurzel();
                let (ua, ue) = (differenz(&punkt(anfang)?, &m), differenz(&punkt(ende)?, &m));
                let winkelbogen = sektorwinkel(&ua, &ue);
                let vorzeichen = if stueck.vorwaerts { 1.0 } else { -1.0 };
                (
                    laenge(stueck.form, punkt)?,
                    Teilart::Bogen {
                        mitte: m,
                        u,
                        radius,
                        vorzeichen,
                    },
                    winkelbogen.mal_zahl(vorzeichen),
                )
            }
            Form::Kreis { .. } => return None,
        };
        ende_winkel = Some((winkel.clone().plus(drehung), t1));
        teile.push(Wegteil {
            anfang: bisher.clone(),
            laenge: l.clone(),
            winkel,
            art,
        });
        bisher = bisher.plus(l);
    }
    Some(teile)
}

/// Die Länge des ganzen Wegs.
#[must_use]
pub(crate) fn gesamtlaenge<T: Zahlwerk>(teile: &[Wegteil<T>]) -> T {
    teile
        .iter()
        .fold(T::zahl(0.0), |s, t| s.plus(t.laenge.clone()))
}

/// Was an einer Stelle des Wegs abgetastet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wegwert {
    /// Lage `x`.
    X,
    /// Lage `y`.
    Y,
    /// Winkel der Tangente.
    Winkel,
    /// Krümmung (links positiv).
    Kruemmung,
}

impl<T: Zahlwerk> Wegteil<T> {
    /// Der Wert an der Bogenlänge `s` des ganzen Wegs (die Formel gilt im Stück).
    pub(crate) fn wert(&self, was: Wegwert, s: &T) -> T {
        let t = s.clone().minus(self.anfang.clone());
        match &self.art {
            Teilart::Gerade { anfang, richtung } => match was {
                Wegwert::X => anfang[0].clone().plus(richtung[0].clone().mal(t)),
                Wegwert::Y => anfang[1].clone().plus(richtung[1].clone().mal(t)),
                Wegwert::Winkel => self.winkel.clone(),
                Wegwert::Kruemmung => T::zahl(0.0),
            },
            Teilart::Bogen {
                mitte,
                u,
                radius,
                vorzeichen,
            } => {
                let a = t.mal_zahl(*vorzeichen).durch(radius.clone());
                match was {
                    Wegwert::X => mitte[0].clone().plus(
                        a.clone()
                            .cos()
                            .mal(u[0].clone())
                            .minus(a.sin().mal(u[1].clone())),
                    ),
                    Wegwert::Y => mitte[1].clone().plus(
                        a.clone()
                            .sin()
                            .mal(u[0].clone())
                            .plus(a.cos().mal(u[1].clone())),
                    ),
                    Wegwert::Winkel => self.winkel.clone().plus(a),
                    Wegwert::Kruemmung => T::zahl(*vorzeichen).durch(radius.clone()),
                }
            }
        }
    }
}

/// Lage, Richtung und Krümmung eines Wegs an einer Bogenlänge (für die Zeichnung).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wegstelle {
    /// Lage `[x, y]` in der Einheit der Skizze.
    pub lage: [f64; 2],
    /// Richtung der Tangente (Bogenmaß, stetig fortgesetzt).
    pub winkel: f64,
    /// Krümmung (links positiv), 1/Einheit der Skizze.
    pub kruemmung: f64,
}

impl Skizze {
    /// Die Länge des Wegs `weg` mit den Punktlagen `lagen` (Platz wie in
    /// [`Skizze::punkte`]), in der Einheit der Skizze.
    #[must_use]
    pub fn weg_laenge(&self, weg: &str, lagen: &[[f64; 2]]) -> Option<f64> {
        let teile = self.weg_teile(weg, lagen)?;
        Some(gesamtlaenge(&teile))
    }

    /// Lage, Richtung und Krümmung des Wegs `weg` an der Bogenlänge `s` (ab seinem ersten
    /// Punkt); `None` außerhalb `0..=Länge` oder bei unbekanntem Weg.
    #[must_use]
    pub fn weg_stelle(&self, weg: &str, lagen: &[[f64; 2]], s: f64) -> Option<Wegstelle> {
        let teile = self.weg_teile(weg, lagen)?;
        let gesamt = gesamtlaenge(&teile);
        let eps = 1e-9 * gesamt.max(1.0);
        if !s.is_finite() || s < -eps || s > gesamt + eps {
            return None;
        }
        let s = s.clamp(0.0, gesamt);
        let teil = teile
            .iter()
            .rev()
            .find(|t| s >= t.anfang)
            .or_else(|| teile.first())?;
        Some(Wegstelle {
            lage: [teil.wert(Wegwert::X, &s), teil.wert(Wegwert::Y, &s)],
            winkel: teil.wert(Wegwert::Winkel, &s),
            kruemmung: teil.wert(Wegwert::Kruemmung, &s),
        })
    }

    /// Die Bogenlängen der Wegpunkte (Länge = Punkte des Wegs, beginnt mit 0).
    #[must_use]
    pub fn weg_grenzen(&self, weg: &str, lagen: &[[f64; 2]]) -> Option<Vec<f64>> {
        let teile = self.weg_teile(weg, lagen)?;
        let mut g: Vec<f64> = teile.iter().map(|t| t.anfang).collect();
        g.push(gesamtlaenge(&teile));
        Some(g)
    }

    fn weg_teile(&self, weg: &str, lagen: &[[f64; 2]]) -> Option<Vec<Wegteil<f64>>> {
        let w = self.weg(weg)?;
        wegteile::<f64>(self, w, &|p: PunktNr| lagen.get(p.nummer()).copied())
    }
}
