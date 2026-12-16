//! Die Fläche einer Skizze: geschlossene Konturen finden und ihre Querschnittswerte exakt
//! über Randintegrale (Green) bilden.
//!
//! Was von geschlossenen Konturen umschlossen ist, ist Fläche; eine Kontur in einer anderen
//! ist ein Loch (gerade/ungerade Schachtelung). Konturen, Umlaufsinn und Schachtelung legt
//! die Zeichnung fest (wie der Ast beim Lösen); die Werte selbst sind Formeln der
//! Punktkoordinaten und damit exakt und ableitbar.
//!
//! Für eine Strecke `(y1, z1) → (y2, z2)` mit `a = y1 z2 − y2 z1`:
//! `A = a/2`, `∫y = (y1+y2) a/6`, `∫z = (z1+z2) a/6`, `∫y² = (y1²+y1y2+y2²) a/12`,
//! `∫z² = (z1²+z1z2+z2²) a/12`, `∫yz = (y1z2 + 2y1z1 + 2y2z2 + y2z1) a/24`.
//! Ein Bogen um `M` von `P` nach `Q` ist der Kreissektor `M P Q` minus die Strecken `M → P`
//! und `Q → M`. Sein Winkel ist `Δ = π − 2·atan(s / (r² − c))` mit `c = u·v`, `s = u×v`,
//! `u = P − M`, `v = Q − M`, `r² = |u||v|`: stetig in `(0, 2π)` gegen den Uhrzeiger.

#![expect(
    clippy::many_single_char_names,
    reason = "Formeln mit Punkten wie in der Zeichnung"
)]
use std::fmt;

use super::skizze::{Achse, Form, PunktNr, Skizze, Skizzenelement};
use crate::ausdruck::{Ausdruck, Extrem, Funktion};

/// Zahlen, mit denen die Formeln der Fläche rechnen: `f64` für die Zeichenlage (Startwerte,
/// Umlaufsinn), [`Ausdruck`] für die Gleichungen. So stehen die Formeln nur einmal da.
pub(crate) trait Zahlwerk: Clone {
    /// Eine feste Zahl.
    fn zahl(x: f64) -> Self;
    /// `π`.
    fn pi() -> Self;
    /// Summe.
    #[must_use]
    fn plus(self, b: Self) -> Self;
    /// Differenz.
    #[must_use]
    fn minus(self, b: Self) -> Self;
    /// Produkt.
    #[must_use]
    fn mal(self, b: Self) -> Self;
    /// Quotient.
    #[must_use]
    fn durch(self, b: Self) -> Self;
    /// Quadratwurzel.
    #[must_use]
    fn wurzel(self) -> Self;
    /// Arkustangens.
    #[must_use]
    fn atan(self) -> Self;
    /// Sinus (Bogenmaß).
    #[must_use]
    fn sin(self) -> Self;
    /// Kosinus (Bogenmaß).
    #[must_use]
    fn cos(self) -> Self;
    /// Größerer Wert.
    #[must_use]
    fn max(self, b: Self) -> Self;
    /// Mit einer festen Zahl malnehmen.
    #[must_use]
    fn mal_zahl(self, x: f64) -> Self {
        Self::zahl(x).mal(self)
    }
    /// Quadrat.
    #[must_use]
    fn quadrat(self) -> Self {
        self.clone().mal(self)
    }
}

impl Zahlwerk for f64 {
    fn zahl(x: f64) -> Self {
        x
    }
    fn pi() -> Self {
        std::f64::consts::PI
    }
    fn plus(self, b: Self) -> Self {
        self + b
    }
    fn minus(self, b: Self) -> Self {
        self - b
    }
    fn mal(self, b: Self) -> Self {
        self * b
    }
    fn durch(self, b: Self) -> Self {
        self / b
    }
    fn wurzel(self) -> Self {
        self.sqrt()
    }
    fn atan(self) -> Self {
        f64::atan(self)
    }
    fn sin(self) -> Self {
        f64::sin(self)
    }
    fn cos(self) -> Self {
        f64::cos(self)
    }
    fn max(self, b: Self) -> Self {
        f64::max(self, b)
    }
}

impl<E: crate::id::Ebene> Zahlwerk for Ausdruck<E> {
    fn zahl(x: f64) -> Self {
        Ausdruck::Zahl(x)
    }
    fn pi() -> Self {
        Ausdruck::Pi
    }
    fn plus(self, b: Self) -> Self {
        Ausdruck::Add(Box::new(self), Box::new(b))
    }
    fn minus(self, b: Self) -> Self {
        Ausdruck::Sub(Box::new(self), Box::new(b))
    }
    fn mal(self, b: Self) -> Self {
        Ausdruck::Mul(Box::new(self), Box::new(b))
    }
    fn durch(self, b: Self) -> Self {
        Ausdruck::Div(Box::new(self), Box::new(b))
    }
    fn wurzel(self) -> Self {
        Ausdruck::Fkt(Funktion::Sqrt, Box::new(self))
    }
    fn atan(self) -> Self {
        Ausdruck::Fkt(Funktion::Atan, Box::new(self))
    }
    fn sin(self) -> Self {
        Ausdruck::Fkt(Funktion::Sin, Box::new(self))
    }
    fn cos(self) -> Self {
        Ausdruck::Fkt(Funktion::Cos, Box::new(self))
    }
    fn max(self, b: Self) -> Self {
        Ausdruck::Extrem(Extrem::Max, Box::new(self), Box::new(b))
    }
    fn quadrat(self) -> Self {
        Ausdruck::Pot(Box::new(self), Box::new(Ausdruck::Zahl(2.0)))
    }
}

/// Eine geschlossene Kontur: ihre Kanten mit der Richtung, in der sie durchlaufen werden
/// (`+1` wie definiert, `-1` umgekehrt), und ihr Vorzeichen (`+1` Fläche, `-1` Loch; der
/// Umlaufsinn ist schon eingerechnet).
#[derive(Debug, Clone, PartialEq)]
pub struct Kontur {
    /// Die Kanten mit Richtung.
    pub kanten: Vec<(Form, f64)>,
    /// `+1` für Fläche, `-1` für ein Loch.
    pub vorzeichen: f64,
    /// Umlaufsinn der Kanten an der Zeichnung: `+1` gegen den Uhrzeiger.
    pub sinn: f64,
}

impl Kontur {
    /// Ob die Kontur ein Loch ist.
    #[must_use]
    pub fn ist_loch(&self) -> bool {
        self.vorzeichen < 0.0
    }
}

/// Ein Punkt, der die äußerste Faser bestimmen kann: ein Eckpunkt einer Kontur oder der
/// Scheitel eines Kreises oder Bogens in einer Achsrichtung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Randpunkt {
    /// Ein Punkt der Skizze.
    Punkt(PunktNr),
    /// `mitte ± r` in einer Achse, `r = |rand − mitte|`.
    Scheitel {
        mitte: PunktNr,
        rand: PunktNr,
        achse: Achse,
        richtung: f64,
    },
}

/// Fehler der Konturen einer Skizze.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Konturfehler {
    /// An einem Punkt treffen mehr als zwei Kanten zusammen.
    Verzweigt {
        /// Der Punkt.
        punkt: String,
    },
    /// Zwei Kanten kreuzen sich (an der Zeichenlage).
    Kreuzen {
        /// Das erste Element, wie es dasteht.
        erstes: String,
        /// Das zweite Element.
        zweites: String,
    },
}

impl fmt::Display for Konturfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verzweigt { punkt } => schreibe!(
                f,
                "am Punkt {punkt} treffen mehr als zwei Kanten zusammen",
                "more than two edges meet at point {punkt}"
            ),
            Self::Kreuzen { erstes, zweites } => schreibe!(
                f,
                "{erstes} kreuzt {zweites}; Konturen dürfen sich nicht schneiden",
                "{erstes} crosses {zweites}; contours must not intersect"
            ),
        }
    }
}

impl std::error::Error for Konturfehler {}

/// Die Randintegrale einer Fläche über ihren Ursprung.
#[derive(Debug, Clone)]
pub(crate) struct Integrale<T> {
    pub(crate) a: T,
    pub(crate) sy: T,
    pub(crate) sz: T,
    pub(crate) iyy: T,
    pub(crate) izz: T,
    pub(crate) iyz: T,
}

impl<T: Zahlwerk> Integrale<T> {
    fn null() -> Self {
        Self {
            a: T::zahl(0.0),
            sy: T::zahl(0.0),
            sz: T::zahl(0.0),
            iyy: T::zahl(0.0),
            izz: T::zahl(0.0),
            iyz: T::zahl(0.0),
        }
    }

    fn mal_zahl(self, x: f64) -> Self {
        Self {
            a: self.a.mal_zahl(x),
            sy: self.sy.mal_zahl(x),
            sz: self.sz.mal_zahl(x),
            iyy: self.iyy.mal_zahl(x),
            izz: self.izz.mal_zahl(x),
            iyz: self.iyz.mal_zahl(x),
        }
    }

    fn plus(self, b: Self) -> Self {
        Self {
            a: self.a.plus(b.a),
            sy: self.sy.plus(b.sy),
            sz: self.sz.plus(b.sz),
            iyy: self.iyy.plus(b.iyy),
            izz: self.izz.plus(b.izz),
            iyz: self.iyz.plus(b.iyz),
        }
    }

    fn minus(self, b: Self) -> Self {
        self.plus(b.mal_zahl(-1.0))
    }

    /// Beitrag der Strecke `p → q` (Green).
    fn strecke(p: &[T; 2], q: &[T; 2]) -> Self {
        let [y1, z1] = p.clone();
        let [y2, z2] = q.clone();
        let a = y1.clone().mal(z2.clone()).minus(y2.clone().mal(z1.clone()));
        let yy = y1
            .clone()
            .quadrat()
            .plus(y1.clone().mal(y2.clone()))
            .plus(y2.clone().quadrat());
        let zz = z1
            .clone()
            .quadrat()
            .plus(z1.clone().mal(z2.clone()))
            .plus(z2.clone().quadrat());
        let yz = y1
            .clone()
            .mal(z2.clone())
            .plus(y1.clone().mal(z1.clone()).mal_zahl(2.0))
            .plus(y2.clone().mal(z2.clone()).mal_zahl(2.0))
            .plus(y2.clone().mal(z1.clone()));
        Self {
            sy: y1.plus(y2).mal(a.clone()).durch(T::zahl(6.0)),
            sz: z1.plus(z2).mal(a.clone()).durch(T::zahl(6.0)),
            iyy: yy.mal(a.clone()).durch(T::zahl(12.0)),
            izz: zz.mal(a.clone()).durch(T::zahl(12.0)),
            iyz: yz.mal(a.clone()).durch(T::zahl(24.0)),
            a: a.durch(T::zahl(2.0)),
        }
    }

    /// Beitrag einer Fläche, deren Werte um `m` gegeben sind, verschoben in den Ursprung.
    fn verschoben(lokal: Self, m: &[T; 2]) -> Self {
        let [my, mz] = m.clone();
        Self {
            sy: lokal.sy.clone().plus(my.clone().mal(lokal.a.clone())),
            sz: lokal.sz.clone().plus(mz.clone().mal(lokal.a.clone())),
            iyy: lokal
                .iyy
                .plus(my.clone().mal(lokal.sy.clone()).mal_zahl(2.0))
                .plus(my.clone().quadrat().mal(lokal.a.clone())),
            izz: lokal
                .izz
                .plus(mz.clone().mal(lokal.sz.clone()).mal_zahl(2.0))
                .plus(mz.clone().quadrat().mal(lokal.a.clone())),
            iyz: lokal
                .iyz
                .plus(my.clone().mal(lokal.sz))
                .plus(mz.clone().mal(lokal.sy))
                .plus(my.mal(mz).mal(lokal.a.clone())),
            a: lokal.a,
        }
    }

    /// Beitrag des Bogens um `m` von `p` nach `q` gegen den Uhrzeiger: Sektor minus die
    /// Strecken `m → p` und `q → m`.
    fn bogen(m: &[T; 2], p: &[T; 2], q: &[T; 2]) -> Self {
        let (u, v) = (differenz(p, m), differenz(q, m));
        let [y0, z0] = u.clone();
        let [y1, z1] = v.clone();
        let rr = rr(&u, &v);
        let winkel = sektorwinkel(&u, &v);
        let dyz = y1.clone().mal(z1.clone()).minus(y0.mal(z0.clone()));
        let viertel = rr.clone().quadrat().mal(winkel.clone()).durch(T::zahl(8.0));
        let lokal = Self {
            a: rr.clone().mal(winkel).durch(T::zahl(2.0)),
            sy: rr
                .clone()
                .mal(z1.clone().minus(z0.clone()))
                .durch(T::zahl(3.0)),
            sz: rr
                .clone()
                .mal(u[0].clone().minus(v[0].clone()))
                .durch(T::zahl(3.0)),
            iyy: viertel
                .clone()
                .plus(rr.clone().mal(dyz.clone()).durch(T::zahl(8.0))),
            izz: viertel.minus(rr.clone().mal(dyz).durch(T::zahl(8.0))),
            iyz: rr.mal(z1.quadrat().minus(z0.quadrat())).durch(T::zahl(8.0)),
        };
        Self::verschoben(lokal, m)
            .minus(Self::strecke(m, p))
            .minus(Self::strecke(q, m))
    }

    /// Beitrag eines Kreises um `m` durch `r` (gegen den Uhrzeiger).
    fn kreis(m: &[T; 2], rand: &[T; 2]) -> Self {
        let r2 = betrag_quadrat(&differenz(rand, m));
        let viertel = T::pi().mal(r2.clone().quadrat()).durch(T::zahl(4.0));
        let lokal = Self {
            a: T::pi().mal(r2),
            sy: T::zahl(0.0),
            sz: T::zahl(0.0),
            iyy: viertel.clone(),
            izz: viertel,
            iyz: T::zahl(0.0),
        };
        Self::verschoben(lokal, m)
    }
}

pub(super) fn differenz<T: Zahlwerk>(p: &[T; 2], m: &[T; 2]) -> [T; 2] {
    [
        p[0].clone().minus(m[0].clone()),
        p[1].clone().minus(m[1].clone()),
    ]
}

pub(super) fn betrag_quadrat<T: Zahlwerk>(u: &[T; 2]) -> T {
    u[0].clone().quadrat().plus(u[1].clone().quadrat())
}

/// `r² = |u||v|`: gleich `|u|²`, wenn beide Radien gleich sind, und symmetrisch.
fn rr<T: Zahlwerk>(u: &[T; 2], v: &[T; 2]) -> T {
    betrag_quadrat(u).mal(betrag_quadrat(v)).wurzel()
}

/// Der Winkel von `u` nach `v` gegen den Uhrzeiger in `(0, 2π)`.
fn sektorwinkel<T: Zahlwerk>(u: &[T; 2], v: &[T; 2]) -> T {
    let c = u[0]
        .clone()
        .mal(v[0].clone())
        .plus(u[1].clone().mal(v[1].clone()));
    let s = u[0]
        .clone()
        .mal(v[1].clone())
        .minus(u[1].clone().mal(v[0].clone()));
    T::pi().minus(s.durch(rr(u, v).minus(c)).atan().mal_zahl(2.0))
}

/// Die Länge einer Kante.
fn laenge<T: Zahlwerk>(form: Form, punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>) -> Option<T> {
    Some(match form {
        Form::Linie { anfang, ende } => {
            betrag_quadrat(&differenz(&punkt(ende)?, &punkt(anfang)?)).wurzel()
        }
        Form::Bogen {
            mitte,
            anfang,
            ende,
        } => {
            let m = punkt(mitte)?;
            let (u, v) = (differenz(&punkt(anfang)?, &m), differenz(&punkt(ende)?, &m));
            rr(&u, &v).wurzel().mal(sektorwinkel(&u, &v))
        }
        Form::Kreis { mitte, rand } => betrag_quadrat(&differenz(&punkt(rand)?, &punkt(mitte)?))
            .wurzel()
            .mal(T::pi())
            .mal_zahl(2.0),
    })
}

/// Beitrag einer Kante in ihrer definierten Richtung.
fn kante<T: Zahlwerk>(
    form: Form,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<Integrale<T>> {
    Some(match form {
        Form::Linie { anfang, ende } => Integrale::strecke(&punkt(anfang)?, &punkt(ende)?),
        Form::Bogen {
            mitte,
            anfang,
            ende,
        } => Integrale::bogen(&punkt(mitte)?, &punkt(anfang)?, &punkt(ende)?),
        Form::Kreis { mitte, rand } => Integrale::kreis(&punkt(mitte)?, &punkt(rand)?),
    })
}

/// Die Integrale einer Liste von Konturen und ihr Umfang.
pub(crate) fn integrale<T: Zahlwerk>(
    konturen: &[Kontur],
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<(Integrale<T>, T)> {
    let mut summe = Integrale::null();
    let mut umfang = T::zahl(0.0);
    for kontur in konturen {
        for &(form, richtung) in &kontur.kanten {
            summe = summe.plus(kante(form, punkt)?.mal_zahl(richtung * kontur.vorzeichen));
            umfang = umfang.plus(laenge(form, punkt)?);
        }
    }
    Some((summe, umfang))
}

/// Die Koordinate eines Randpunkts in einer Achse.
pub(crate) fn randkoordinate<T: Zahlwerk>(
    rand: Randpunkt,
    achse: Achse,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<T> {
    let wahl = |p: [T; 2]| match achse {
        Achse::X => p[0].clone(),
        Achse::Y => p[1].clone(),
    };
    match rand {
        Randpunkt::Punkt(p) => punkt(p).map(wahl),
        Randpunkt::Scheitel {
            mitte,
            rand,
            achse: a,
            richtung,
        } => {
            if a != achse {
                return None;
            }
            let m = punkt(mitte)?;
            let r = betrag_quadrat(&differenz(&punkt(rand)?, &m)).wurzel();
            Some(wahl(m).plus(r.mal_zahl(richtung)))
        }
    }
}

/// Die Querschnittswerte um den Schwerpunkt aus den Integralen.
pub(crate) struct Werte<T> {
    pub(crate) flaeche: T,
    pub(crate) umfang: T,
    pub(crate) cy: T,
    pub(crate) cz: T,
    pub(crate) iy: T,
    pub(crate) iz: T,
    pub(crate) iyz: T,
}

/// Die Namen der Ergebnisse, wie sie in Formeln als Funktion stehen.
pub const ERGEBNISSE: [&str; 11] = [
    "area",
    "perimeter",
    "centroid_x",
    "centroid_y",
    "inertia_x",
    "inertia_y",
    "inertia_xy",
    "inertia_1",
    "inertia_2",
    "section_modulus_x",
    "section_modulus_y",
];

/// Potenz der Länge je Ergebnis (`area` ist Länge², …).
pub(crate) fn potenz(ergebnis: &str) -> i32 {
    match ergebnis {
        "area" => 2,
        "section_modulus_x" | "section_modulus_y" => 3,
        "inertia_x" | "inertia_y" | "inertia_xy" | "inertia_1" | "inertia_2" => 4,
        _ => 1,
    }
}

/// Die Integrale der Fläche einer Skizze und ihr Umfang: die der geschlossenen Konturen; ohne
/// sie bei einer Skizze mit zwei Einheiten die Fläche unter den offenen Ketten (bis zur
/// x-Achse). `None` ohne Fläche.
pub(crate) fn flaechenintegrale<T: Zahlwerk>(
    skizze: &Skizze,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<(Integrale<T>, T)> {
    if !skizze.konturen().is_empty() {
        return integrale(skizze.konturen(), punkt);
    }
    if skizze.hat_zwei_einheiten() && !skizze.offene_ketten().is_empty() {
        return Some((unter_ketten(skizze, punkt)?, T::zahl(0.0)));
    }
    None
}

/// Die Fläche zwischen den offenen Ketten und der x-Achse: Jede Kette wird über die Lote auf
/// die x-Achse und die Achse selbst geschlossen; das Vorzeichen folgt der Fläche unter der
/// Kurve (über der Achse positiv), unabhängig davon, in welcher Richtung die Kette gezeichnet ist.
fn unter_ketten<T: Zahlwerk>(
    skizze: &Skizze,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<Integrale<T>> {
    let mut summe = Integrale::null();
    for kette in skizze.offene_ketten() {
        let mut lauf = Integrale::null();
        let mut jetzt = kette.von;
        for &form in &kette.kanten {
            let (anfang, ende) = match form {
                Form::Linie { anfang, ende } | Form::Bogen { anfang, ende, .. } => (anfang, ende),
                Form::Kreis { .. } => return None,
            };
            let (richtung, weiter) = if anfang == jetzt {
                (1.0, ende)
            } else {
                (-1.0, anfang)
            };
            lauf = lauf.plus(kante(form, punkt)?.mal_zahl(richtung));
            jetzt = weiter;
        }
        let (start, ziel) = (punkt(kette.von)?, punkt(kette.bis)?);
        let lot = |p: &[T; 2]| [p[0].clone(), T::zahl(0.0)];
        lauf = lauf
            .plus(Integrale::strecke(&ziel, &lot(&ziel)))
            .plus(Integrale::strecke(&lot(&ziel), &lot(&start)))
            .plus(Integrale::strecke(&lot(&start), &start));
        // Links nach rechts gezeichnet umläuft die Kette mit den Loten im Uhrzeigersinn.
        let nach_rechts = skizze
            .punkt(kette.bis)
            .zip(skizze.punkt(kette.von))
            .is_some_and(|(b, v)| b.lage[0] > v.lage[0]);
        summe = summe.plus(lauf.mal_zahl(if nach_rechts { -1.0 } else { 1.0 }));
    }
    Some(summe)
}

/// Die Werte der Zeichenlage, für die Startwerte der Ergebnisse.
pub(crate) fn werte_an_der_zeichnung(skizze: &Skizze) -> Option<Werte<f64>> {
    let punkt = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    let (i, umfang) = flaechenintegrale(skizze, &punkt)?;
    let cy = i.sy / i.a;
    let cz = i.sz / i.a;
    Some(Werte {
        cy,
        cz,
        iy: i.izz - i.a * cz * cz,
        iz: i.iyy - i.a * cy * cy,
        iyz: i.iyz - i.a * cy * cz,
        flaeche: i.a,
        umfang,
    })
}

/// Die Hauptträgheitsmomente aus `iy`, `iz`, `iyz`. Die Wurzel bekommt einen Zusatz von
/// `1e-15 (iy + iz)` im Quadrat, damit ihre Ableitung bei gleichen Hauptmomenten (Kreis,
/// Quadrat) endlich bleibt; das ändert den Wert um höchstens `1e-15` relativ.
pub(crate) fn hauptmomente<T: Zahlwerk>(iy: T, iz: T, iyz: T) -> (T, T) {
    let mitte = iy.clone().plus(iz.clone()).durch(T::zahl(2.0));
    let halb = iy.clone().minus(iz.clone()).durch(T::zahl(2.0));
    let klein = iy.plus(iz).mal_zahl(1e-15);
    let r = halb
        .quadrat()
        .plus(iyz.quadrat())
        .plus(klein.quadrat())
        .wurzel();
    (mitte.clone().plus(r.clone()), mitte.minus(r))
}

/// Der größte Abstand der Randpunkte vom Schwerpunkt `c` in einer Achse.
pub(crate) fn randabstand<T: Zahlwerk>(
    randpunkte: &[Randpunkt],
    achse: Achse,
    c: &T,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<T> {
    let mut groesster: Option<T> = None;
    for &rand in randpunkte {
        let Some(x) = randkoordinate(rand, achse, punkt) else {
            continue;
        };
        let d = x.clone().minus(c.clone()).max(c.clone().minus(x));
        groesster = Some(match groesster {
            Some(g) => g.max(d),
            None => d,
        });
    }
    groesster
}

/// Eine offene Kette von Elementen: Sie zählt nicht zur Fläche und ist nur ein Hinweis,
/// wie beim Zeichnen im CAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffeneKette {
    /// Die Zeile (unter den Zeilen der Skizze) des Elements am ersten Ende.
    pub zeile: usize,
    /// Der Punkt am ersten Ende.
    pub von: PunktNr,
    /// Der Punkt am anderen Ende.
    pub bis: PunktNr,
    /// Die Kanten der Kette (Strecken und Bögen) von einem Ende zum anderen.
    pub kanten: Vec<Form>,
}

/// Die Konturen einer Skizze, ihre Randpunkte und die offenen Ketten.
pub(crate) type Konturen = (Vec<Kontur>, Vec<Randpunkt>, Vec<OffeneKette>);

/// Findet die Konturen der Elemente (ohne Hilfselemente), ihren Umlaufsinn und ihre
/// Schachtelung an der Zeichenlage, die Randpunkte und die offenen Ketten. Eine offene
/// Kette zählt nicht zur Fläche; ein Punkt mit mehr als zwei Kanten und sich kreuzende
/// Konturen sind Fehler.
#[expect(
    clippy::too_many_lines,
    reason = "Ketten, Umlauf, Schachtelung, Kreuzen der Reihe nach"
)]
pub(crate) fn konturen(skizze: &Skizze) -> Result<Konturen, (usize, Konturfehler)> {
    let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    let zeichnung = |p: PunktNr| skizze.punkt(p).map_or([0.0, 0.0], |p| p.lage);
    let name = |p: PunktNr| skizze.punkt(p).map_or_else(String::new, |p| p.name.clone());
    let elemente: Vec<&Skizzenelement> = skizze
        .elemente()
        .iter()
        .filter(|e| !e.konstruktion)
        .collect();
    // Die Kanten mit Enden; Kreise sind für sich geschlossen.
    let mut ketten: Vec<(usize, Form, PunktNr, PunktNr)> = Vec::new();
    let mut konturen: Vec<(Vec<(Form, f64)>, usize)> = Vec::new();
    for e in &elemente {
        match e.form {
            Form::Linie { anfang, ende } | Form::Bogen { anfang, ende, .. } => {
                ketten.push((e.zeile, e.form, anfang, ende));
            }
            Form::Kreis { .. } => konturen.push((vec![(e.form, 1.0)], e.zeile)),
        }
    }
    let mut grad: std::collections::BTreeMap<PunktNr, Vec<usize>> =
        std::collections::BTreeMap::new();
    for (k, &(_, _, a, b)) in ketten.iter().enumerate() {
        grad.entry(a).or_default().push(k);
        grad.entry(b).or_default().push(k);
    }
    for (&p, kanten) in &grad {
        let zeile = kanten
            .first()
            .and_then(|&k| ketten.get(k))
            .map_or(0, |k| k.0);
        if kanten.len() > 2 {
            return Err((zeile, Konturfehler::Verzweigt { punkt: name(p) }));
        }
    }
    let mut besucht = vec![false; ketten.len()];
    // Offene Ketten von einem Ende zum anderen ablaufen; sie zählen nicht zur Fläche.
    let mut offene = Vec::new();
    for (&p, kanten) in &grad {
        let [erste] = kanten.as_slice() else {
            continue;
        };
        if besucht.get(*erste).copied().unwrap_or(true) {
            continue;
        }
        let (mut k, mut von) = (*erste, p);
        let mut formen = Vec::new();
        while let Some(&(_, form, a, b)) = ketten.get(k) {
            if let Some(v) = besucht.get_mut(k) {
                *v = true;
            }
            formen.push(form);
            let nach = if von == a { b } else { a };
            let naechste = grad
                .get(&nach)
                .and_then(|ks| ks.iter().copied().find(|&j| j != k))
                .filter(|&j| !besucht.get(j).copied().unwrap_or(true));
            von = nach;
            match naechste {
                Some(j) => k = j,
                None => break,
            }
        }
        offene.push(OffeneKette {
            zeile: ketten.get(*erste).map_or(0, |k| k.0),
            von: p,
            bis: von,
            kanten: formen,
        });
    }
    // Die übrigen Ketten sind geschlossen.
    for start in 0..ketten.len() {
        if besucht.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut kanten = Vec::new();
        let Some(&(zeile, _, anfang, _)) = ketten.get(start) else {
            continue;
        };
        let mut k = start;
        let mut von = anfang;
        while let Some((_, form, a, b)) = ketten.get(k).copied() {
            if let Some(v) = besucht.get_mut(k) {
                *v = true;
            }
            let (richtung, nach) = if von == a { (1.0, b) } else { (-1.0, a) };
            kanten.push((form, richtung));
            if nach == anfang {
                break;
            }
            let naechste = grad
                .get(&nach)
                .and_then(|ks| ks.iter().copied().find(|&j| j != k));
            match naechste {
                Some(j) if !besucht.get(j).copied().unwrap_or(true) => {
                    k = j;
                    von = nach;
                }
                _ => break,
            }
        }
        konturen.push((kanten, zeile));
    }
    // Umlaufsinn an der Zeichnung, Vielecke für Schachtelung und Kreuzen.
    let vielecke: Vec<Vec<([f64; 2], usize)>> = konturen
        .iter()
        .map(|(kanten, _)| vieleck(skizze, kanten, &zeichnung))
        .collect();
    let mut fertig = Vec::with_capacity(konturen.len());
    for (i, (kanten, _)) in konturen.iter().enumerate() {
        let einzeln = [Kontur {
            kanten: kanten.clone(),
            vorzeichen: 1.0,
            sinn: 1.0,
        }];
        let flaeche = integrale(&einzeln, &lage).map_or(0.0, |(w, _)| w.a);
        let sinn = if flaeche < 0.0 { -1.0 } else { 1.0 };
        let probe = vielecke
            .get(i)
            .and_then(|v| match v.as_slice() {
                [(a, _), (b, _), ..] => {
                    Some([f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])])
                }
                _ => None,
            })
            .unwrap_or([0.0, 0.0]);
        let tiefe = vielecke
            .iter()
            .enumerate()
            .filter(|&(j, v)| j != i && liegt_innen(probe, v))
            .count();
        let loch = if tiefe % 2 == 1 { -1.0 } else { 1.0 };
        fertig.push(Kontur {
            kanten: kanten.clone(),
            vorzeichen: sinn * loch,
            sinn,
        });
    }
    if let Some((a, b)) = kreuzung(&vielecke) {
        let text = |zeile: usize| {
            skizze
                .elemente()
                .iter()
                .find(|e| e.zeile == zeile)
                .map_or_else(String::new, |e| skizze.elementname(e))
        };
        return Err((
            a,
            Konturfehler::Kreuzen {
                erstes: text(a),
                zweites: text(b),
            },
        ));
    }
    let randpunkte = randpunkte(skizze, &fertig);
    Ok((fertig, randpunkte, offene))
}

/// Die Randpunkte: Ecken der Konturen und die Scheitel von Kreisen und Bögen, die der
/// gezeichnete Bogen überstreicht.
fn randpunkte(skizze: &Skizze, konturen: &[Kontur]) -> Vec<Randpunkt> {
    let mut rand = Vec::new();
    let richtungen = [
        (Achse::X, 1.0, 0.0),
        (Achse::Y, 1.0, 0.5),
        (Achse::X, -1.0, 1.0),
        (Achse::Y, -1.0, 1.5),
    ];
    for kontur in konturen {
        for &(form, _) in &kontur.kanten {
            match form {
                Form::Linie { anfang, ende } => {
                    rand.push(Randpunkt::Punkt(anfang));
                    rand.push(Randpunkt::Punkt(ende));
                }
                Form::Bogen {
                    mitte,
                    anfang,
                    ende,
                } => {
                    rand.push(Randpunkt::Punkt(anfang));
                    rand.push(Randpunkt::Punkt(ende));
                    let winkel = |p: PunktNr| {
                        let (Some(m), Some(p)) = (skizze.punkt(mitte), skizze.punkt(p)) else {
                            return 0.0;
                        };
                        (p.lage[1] - m.lage[1]).atan2(p.lage[0] - m.lage[0])
                    };
                    let tau = std::f64::consts::TAU;
                    let von = winkel(anfang).rem_euclid(tau);
                    let bogen = (winkel(ende) - winkel(anfang)).rem_euclid(tau);
                    for (achse, richtung, halbe) in richtungen {
                        let ziel = halbe * std::f64::consts::PI;
                        if (ziel - von).rem_euclid(tau) < bogen {
                            rand.push(Randpunkt::Scheitel {
                                mitte,
                                rand: anfang,
                                achse,
                                richtung,
                            });
                        }
                    }
                }
                Form::Kreis { mitte, rand: r } => {
                    for (achse, richtung, _) in richtungen {
                        rand.push(Randpunkt::Scheitel {
                            mitte,
                            rand: r,
                            achse,
                            richtung,
                        });
                    }
                }
            }
        }
    }
    rand.dedup();
    rand
}

/// Eine Kontur als Vieleck an der Zeichenlage, je Ecke mit der Zeile ihrer Kante.
fn vieleck(
    skizze: &Skizze,
    kanten: &[(Form, f64)],
    lage: &dyn Fn(PunktNr) -> [f64; 2],
) -> Vec<([f64; 2], usize)> {
    const TEILE: usize = 24;
    let zeile = |form: Form| {
        skizze
            .elemente()
            .iter()
            .find(|e| e.form == form)
            .map_or(0, |e| e.zeile)
    };
    let mut ecken = Vec::new();
    for &(form, richtung) in kanten {
        let z = zeile(form);
        let mut stuecke: Vec<[f64; 2]> = match form {
            Form::Linie { anfang, .. } => vec![lage(anfang)],
            Form::Bogen {
                mitte,
                anfang,
                ende,
            } => {
                let (m, p, q) = (lage(mitte), lage(anfang), lage(ende));
                let (r0, r1) = (abstand(m, p), abstand(m, q));
                let w0 = (p[1] - m[1]).atan2(p[0] - m[0]);
                let bogen =
                    ((q[1] - m[1]).atan2(q[0] - m[0]) - w0).rem_euclid(std::f64::consts::TAU);
                (0..TEILE)
                    .map(|k| {
                        #[expect(clippy::cast_precision_loss, reason = "kleine Zahl")]
                        let t = k as f64 / TEILE as f64;
                        let (r, w) = (r0 + t * (r1 - r0), w0 + t * bogen);
                        [m[0] + r * w.cos(), m[1] + r * w.sin()]
                    })
                    .collect()
            }
            Form::Kreis { mitte, rand } => {
                let (m, p) = (lage(mitte), lage(rand));
                let r = abstand(m, p);
                (0..TEILE)
                    .map(|k| {
                        #[expect(clippy::cast_precision_loss, reason = "kleine Zahl")]
                        let w = std::f64::consts::TAU * k as f64 / TEILE as f64;
                        [m[0] + r * w.cos(), m[1] + r * w.sin()]
                    })
                    .collect()
            }
        };
        if richtung < 0.0 {
            // Rückwärts: vom Ende aus.
            let ende = match form {
                Form::Linie { ende, .. } | Form::Bogen { ende, .. } => Some(lage(ende)),
                Form::Kreis { .. } => None,
            };
            stuecke.reverse();
            if let Some(e) = ende {
                stuecke.pop();
                stuecke.insert(0, e);
            }
        }
        ecken.extend(stuecke.into_iter().map(|p| (p, z)));
    }
    ecken
}

fn abstand(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// Warum eine gelöste Skizze nicht mehr die gezeichnete Fläche hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Klappung {
    /// Eine Kontur dreht ihren Umlaufsinn.
    Umlauf {
        /// Die Punkte der Kontur, wie sie durchlaufen wird.
        kontur: String,
    },
    /// Zwei Kanten kreuzen sich.
    Kreuzen {
        /// Das erste Element.
        erstes: String,
        /// Das zweite Element.
        zweites: String,
    },
}

impl fmt::Display for Klappung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Umlauf { kontur } => schreibe!(
                f,
                "die Kontur {kontur} dreht ihren Umlaufsinn",
                "the contour {kontur} reverses its orientation"
            ),
            Self::Kreuzen { erstes, zweites } => {
                schreibe!(f, "{erstes} kreuzt {zweites}", "{erstes} crosses {zweites}")
            }
        }
    }
}

/// Prüft die gelöste Lage: Jede Kontur behält ihren Umlaufsinn, keine Kanten kreuzen sich.
/// So zählt die Fläche, wie sie gezeichnet ist. `lage` gibt die gelöste Lage eines Punkts.
pub(crate) fn pruefe_lage(
    skizze: &Skizze,
    lage: &dyn Fn(PunktNr) -> Option<[f64; 2]>,
) -> Result<(), Klappung> {
    let name = |p: PunktNr| skizze.punkt(p).map_or("?", |p| p.name.as_str());
    for kontur in skizze.konturen() {
        let einzeln = [Kontur {
            kanten: kontur.kanten.clone(),
            vorzeichen: 1.0,
            sinn: 1.0,
        }];
        let Some((werte, _)) = integrale(&einzeln, lage) else {
            continue;
        };
        if werte.a * kontur.sinn <= 0.0 {
            let punkte: Vec<&str> = kontur
                .kanten
                .iter()
                .map(|&(form, richtung)| match form {
                    Form::Linie { anfang, ende } | Form::Bogen { anfang, ende, .. } => {
                        name(if richtung > 0.0 { anfang } else { ende })
                    }
                    Form::Kreis { mitte, .. } => name(mitte),
                })
                .collect();
            return Err(Klappung::Umlauf {
                kontur: punkte.join(" "),
            });
        }
    }
    let fest = |p: PunktNr| lage(p).unwrap_or([0.0, 0.0]);
    let vielecke: Vec<Vec<([f64; 2], usize)>> = skizze
        .konturen()
        .iter()
        .map(|k| vieleck(skizze, &k.kanten, &fest))
        .collect();
    if let Some((a, b)) = kreuzung(&vielecke) {
        let text = |zeile: usize| {
            skizze
                .elemente()
                .iter()
                .find(|e| e.zeile == zeile)
                .map_or_else(String::new, |e| skizze.elementname(e))
        };
        return Err(Klappung::Kreuzen {
            erstes: text(a),
            zweites: text(b),
        });
    }
    Ok(())
}

/// Gerade/ungerade-Regel.
fn liegt_innen(p: [f64; 2], vieleck: &[([f64; 2], usize)]) -> bool {
    let mut innen = false;
    let n = vieleck.len();
    for i in 0..n {
        let (Some((a, _)), Some((b, _))) = (vieleck.get(i), vieleck.get((i + 1) % n)) else {
            continue;
        };
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let y = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < y {
                innen = !innen;
            }
        }
    }
    innen
}

/// Eine Seite eines Vielecks: Vieleck, Nummer der Seite, Anfang, Ende, Zeile der Kante.
type Seite = (usize, usize, [f64; 2], [f64; 2], usize);

/// Das erste Paar sich echt kreuzender Seiten (nicht benachbart), als Zeilen ihrer Kanten.
fn kreuzung(vielecke: &[Vec<([f64; 2], usize)>]) -> Option<(usize, usize)> {
    let seiten: Vec<Seite> = vielecke
        .iter()
        .enumerate()
        .flat_map(|(v, ecken)| {
            let n = ecken.len();
            (0..n).filter_map(move |i| {
                let (a, z) = ecken.get(i)?;
                let (b, _) = ecken.get((i + 1) % n)?;
                Some((v, i, *a, *b, *z))
            })
        })
        .collect();
    for (k, &(v1, i1, a1, b1, z1)) in seiten.iter().enumerate() {
        for &(v2, i2, a2, b2, z2) in seiten.iter().skip(k + 1) {
            if v1 == v2 {
                let n = vielecke.get(v1).map_or(0, Vec::len);
                if i1.abs_diff(i2) <= 1 || i1.abs_diff(i2) + 1 == n {
                    continue;
                }
            }
            if schneiden(a1, b1, a2, b2) {
                return Some((z1, z2));
            }
        }
    }
    None
}

fn schneiden(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let kreuz = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let (d1, d2) = (kreuz(a, b, c), kreuz(a, b, d));
    let (d3, d4) = (kreuz(c, d, a), kreuz(c, d, b));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// Die Randpunkte der offenen Ketten: Enden und Scheitel ihrer Bögen. Sie zählen nicht zur
/// Fläche, teilen aber die Achse für `top` und `bottom` an offenen Linienzügen.
pub(crate) fn randpunkte_offener(skizze: &Skizze, offene: &[OffeneKette]) -> Vec<Randpunkt> {
    let ketten: Vec<Kontur> = offene
        .iter()
        .map(|k| Kontur {
            kanten: k.kanten.iter().map(|&f| (f, 1.0)).collect(),
            vorzeichen: 1.0,
            sinn: 1.0,
        })
        .collect();
    randpunkte(skizze, &ketten)
}
