//! Abtastfunktionen der Skizze: Eine Skizze wird an einer Stelle abgetastet (`top(S, x)`,
//! `cut_y(S, x)`, `revolve_inertia(S, x)` …) oder als Ganzes ausgemessen (`min_x(S)`,
//! `revolve_volume(S)`).
//!
//! Welche Kanten bei einer Stelle liegen, legt die Zeichnung fest, wie der Umlaufsinn der
//! Konturen: Die Lagen der Konturecken (und die Scheitel von Bögen) teilen die Achse in
//! Abschnitte, in jedem Abschnitt hat die Fläche feste Kanten. Der Wert in einem Abschnitt
//! ist eine geschlossene Formel der Punktkoordinaten und der Stelle; die Formeln stehen
//! einmal da, für die Zeichenlage (`f64`) und für die Gleichungen ([`Ausdruck`]) mit dem
//! [`Zahlwerk`] der Fläche. Die Grenzen sind Formeln der Punkte und wandern mit den Maßen;
//! die Reihenfolge der Zeichnung bleibt gültig.

#![expect(
    clippy::many_single_char_names,
    reason = "Formeln mit Punkten wie in der Zeichnung"
)]

use std::fmt;

use super::flaeche::{Randpunkt, Zahlwerk, betrag_quadrat, differenz, integrale, randkoordinate};
use super::skizze::{Achse, Form, PunktNr, Skizze};

/// Die Laufachse einer Skizze, entlang der abgetastet wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Skizzenachse {
    /// Die x-Achse der Zeichnung.
    X,
    /// Die y-Achse der Zeichnung.
    Y,
    /// Der Winkel um einen Punkt der Skizze (`ray`), gegen den Uhrzeiger ab der x-Achse.
    Winkel,
    /// Die Bogenlänge eines Wegs (`path`): `x_at(S.Weg, s)` und Verwandte.
    Weg,
}

impl Abtastart {
    /// Die Laufachse der Skizze für diese Funktion.
    #[must_use]
    pub fn laufachse(self) -> Skizzenachse {
        if self == Self::Ray {
            Skizzenachse::Winkel
        } else if self.ist_weg() {
            Skizzenachse::Weg
        } else if self.lauf() == Achse::X {
            Skizzenachse::X
        } else {
            Skizzenachse::Y
        }
    }
}

/// Die Abtastfunktionen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Abtastart {
    /// `top(S, x)`: oberste Kante der Fläche an der Stelle `x`.
    Top,
    /// `bottom(S, x)`: unterste Kante.
    Bottom,
    /// `cut_y(S, x)`: Länge des senkrechten Schnitts bei `x`.
    CutY,
    /// `cut_x(S, y)`: Länge des waagerechten Schnitts bei `y`.
    CutX,
    /// `min_x(S)`.
    MinX,
    /// `max_x(S)`.
    MaxX,
    /// `min_y(S)`.
    MinY,
    /// `max_y(S)`.
    MaxY,
    /// `revolve_area(S, x)`: Fläche des Drehkörpers um die x-Achse, geschnitten bei `x`.
    RevolveArea,
    /// `revolve_inertia(S, x)`: axiales Flächenmoment dieses Schnitts.
    RevolveInertia,
    /// `revolve_polar(S, x)`: polares Flächenmoment dieses Schnitts.
    RevolvePolar,
    /// `revolve_volume(S)`: Volumen des ganzen Drehkörpers.
    RevolveVolume,
    /// `ray(S, P, phi)`: Abstand vom Punkt `P` zur äußersten Kontur unter dem Winkel `phi`.
    Ray,
    /// `length(S.Weg)`: Länge des Wegs.
    Length,
    /// `x_at(S.Weg, s)`: Lage `x` bei der Bogenlänge `s`.
    XAt,
    /// `y_at(S.Weg, s)`: Lage `y` bei der Bogenlänge `s`.
    YAt,
    /// `angle_at(S.Weg, s)`: Richtung der Tangente bei der Bogenlänge `s`.
    AngleAt,
    /// `curvature_at(S.Weg, s)`: Krümmung bei der Bogenlänge `s`, links positiv.
    CurvatureAt,
}

impl Abtastart {
    /// Alle Abtastfunktionen.
    pub const ALLE: [Self; 18] = [
        Self::Top,
        Self::Bottom,
        Self::CutY,
        Self::CutX,
        Self::MinX,
        Self::MaxX,
        Self::MinY,
        Self::MaxY,
        Self::RevolveArea,
        Self::RevolveInertia,
        Self::RevolvePolar,
        Self::RevolveVolume,
        Self::Ray,
        Self::Length,
        Self::XAt,
        Self::YAt,
        Self::AngleAt,
        Self::CurvatureAt,
    ];

    /// Der Name, wie er in Formeln steht.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::CutY => "cut_y",
            Self::CutX => "cut_x",
            Self::MinX => "min_x",
            Self::MaxX => "max_x",
            Self::MinY => "min_y",
            Self::MaxY => "max_y",
            Self::RevolveArea => "revolve_area",
            Self::RevolveInertia => "revolve_inertia",
            Self::RevolvePolar => "revolve_polar",
            Self::RevolveVolume => "revolve_volume",
            Self::Ray => "ray",
            Self::Length => "length",
            Self::XAt => "x_at",
            Self::YAt => "y_at",
            Self::AngleAt => "angle_at",
            Self::CurvatureAt => "curvature_at",
        }
    }

    /// Die Abtastfunktion dieses Namens (gefaltet).
    #[must_use]
    pub fn aus_name(name: &str) -> Option<Self> {
        Self::ALLE.into_iter().find(|a| a.name() == name)
    }

    /// Ob die Funktion eine Stelle nimmt (sonst misst sie die ganze Skizze).
    #[must_use]
    pub fn hat_stelle(self) -> bool {
        !matches!(
            self,
            Self::MinX | Self::MaxX | Self::MinY | Self::MaxY | Self::RevolveVolume | Self::Length
        )
    }

    /// Ob die Funktion einen Weg der Skizze abtastet (`S.Weg`) und die Stelle die Bogenlänge
    /// ist.
    #[must_use]
    pub fn ist_weg(self) -> bool {
        matches!(
            self,
            Self::Length | Self::XAt | Self::YAt | Self::AngleAt | Self::CurvatureAt
        )
    }

    /// Ob das Ergebnis in der Einheit der x-Achse liegt (sonst in der der y-Achse): Maße in x
    /// und der waagerechte Schnitt; bei `top`, `bottom` und `cut_y` ist es die y-Achse.
    #[must_use]
    pub fn ergebnis_in_x(self) -> bool {
        matches!(self, Self::CutX | Self::MinX | Self::MaxX)
    }

    /// Ob die Funktion auch offene Linienzüge abtastet (`top`, `bottom`).
    #[must_use]
    pub fn tastet_offene(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    /// Ob die Funktion die Fläche um die x-Achse dreht.
    #[must_use]
    pub fn dreht(self) -> bool {
        matches!(
            self,
            Self::RevolveArea | Self::RevolveInertia | Self::RevolvePolar | Self::RevolveVolume
        )
    }

    /// Potenz der Länge im Ergebnis (`revolve_area` ist Länge², …).
    #[must_use]
    pub fn potenz(self) -> i32 {
        match self {
            Self::RevolveArea => 2,
            Self::RevolveVolume => 3,
            Self::RevolveInertia | Self::RevolvePolar => 4,
            _ => 1,
        }
    }

    /// Die Achse, entlang der die Stelle zählt.
    pub(crate) fn lauf(self) -> Achse {
        if self == Self::CutX {
            Achse::Y
        } else {
            Achse::X
        }
    }

    /// Ohne Material an der Stelle: Der Wert dort ist null (sonst ein Fehler).
    #[must_use]
    pub fn null_ausserhalb(self) -> bool {
        !(matches!(self, Self::Top | Self::Bottom | Self::Ray) || self.ist_weg())
    }
}

/// Warum sich eine Skizze nicht abtasten lässt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Abtastfehler {
    /// Die Skizze hat keine geschlossene Kontur.
    OhneKontur {
        /// Name der Skizze.
        skizze: String,
    },
    /// Eine Kontur kreuzt die Drehachse (die x-Achse der Skizze).
    KreuztAchse {
        /// Name der Skizze.
        skizze: String,
    },
    /// Die Kanten an einer Stelle lassen sich nicht zu Material und Lücken paaren.
    KeinMaterial {
        /// Name der Skizze.
        skizze: String,
    },
    /// Die Skizze gibt es nicht.
    SkizzeFehlt {
        /// Der Name, wie er dasteht.
        name: String,
    },
    /// Der Bezugspunkt ist kein Punkt der Skizze.
    PunktFehlt {
        /// Name der Skizze.
        skizze: String,
        /// Der Punkt, wie er dasteht.
        punkt: String,
    },
    /// Die Funktion nimmt keine Stelle oder keinen Bezugspunkt, oder ihr fehlt die Stelle.
    Argumente {
        /// Die Funktion.
        funktion: &'static str,
        /// Ob die Funktion eine Stelle verlangt.
        mit_stelle: bool,
    },
    /// Die Stelle ist keine Länge.
    StelleKeineLaenge {
        /// Die Funktion.
        funktion: &'static str,
        /// Die Einheit der Stelle in SI-Basiseinheiten, `1` für eine Zahl ohne Einheit.
        einheit: String,
        /// Die Einheit der Skizze für den Vorschlag.
        skizze_einheit: String,
    },
    /// Der Winkel von `ray` hat eine Einheit, die kein Winkel ist.
    WinkelKeinWinkel {
        /// Die Einheit des Winkels in SI-Basiseinheiten.
        einheit: String,
    },
    /// Die Laufgröße von `ray` überstreicht mehr Winkel, als die Abschnitte abdecken.
    WinkelBereich {
        /// Anfang der Laufgröße.
        von: String,
        /// Ende der Laufgröße.
        bis: String,
    },
    /// Der Strahl von `ray` trifft unter keinem Winkel eine Kontur, oder der Punkt liegt
    /// außerhalb der Fläche.
    StrahlTrifftNichts {
        /// Name der Skizze.
        skizze: String,
        /// Der Punkt, wie er dasteht.
        punkt: String,
    },
    /// Die Funktion mischt beide Achsen und gibt es in einer Skizze mit zwei Einheiten nicht.
    MischtAchsen {
        /// Die Funktion.
        funktion: &'static str,
    },
    /// Die Stelle hat nicht die Einheit der Achse einer Skizze mit zwei Einheiten.
    StelleFalscheEinheit {
        /// Die Funktion.
        funktion: &'static str,
        /// Die Einheit der Stelle in SI-Basiseinheiten, `1` für eine Zahl ohne Einheit.
        einheit: String,
        /// Die Einheit der Achse, wie sie im Kopf der Skizze steht.
        achse: String,
    },
    /// Das erste Argument einer Wegfunktion ist kein Pfad `Skizze.Weg`.
    WegPfadFehlt {
        /// Die Funktion.
        funktion: &'static str,
        /// Was dasteht.
        text: String,
    },
    /// Die Skizze hat keinen Weg dieses Namens.
    WegFehlt {
        /// Name der Skizze.
        skizze: String,
        /// Der Weg, wie er dasteht.
        weg: String,
    },
    /// Die Stelle ist weder eine Laufgröße noch eine Zahl.
    StelleVerlauf {
        /// Die Funktion.
        funktion: &'static str,
    },
}

impl fmt::Display for Abtastfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OhneKontur { skizze } => schreibe!(
                f,
                "Skizze {skizze} hat keine geschlossene Kontur; zum Abtasten muss die Fläche mit Linien und Bögen umschlossen sein",
                "sketch {skizze} has no closed contour; to sample it the area must be enclosed by lines and arcs"
            ),
            Self::KreuztAchse { skizze } => schreibe!(
                f,
                "eine Kontur der Skizze {skizze} kreuzt die Drehachse (die x-Achse der Skizze); für einen Drehkörper nur die Hälfte über der Achse zeichnen, oder cut_y nehmen",
                "a contour of sketch {skizze} crosses the axis of revolution (the x axis of the sketch); for a body of revolution draw only the half above the axis, or use cut_y"
            ),
            Self::KeinMaterial { skizze } => schreibe!(
                f,
                "an einer Stelle der Skizze {skizze} lassen sich die Kanten nicht zu Fläche und Lücke paaren; die Konturen müssen geschlossen sein und sich nicht berühren",
                "at a place of sketch {skizze} the edges cannot be paired into area and gap; contours must be closed and must not touch"
            ),
            Self::SkizzeFehlt { name } => schreibe!(
                f,
                "Skizze \"{name}\" ist nicht angelegt; das erste Argument ist der Name einer Skizze",
                "sketch \"{name}\" is not defined; the first argument is the name of a sketch"
            ),
            Self::PunktFehlt { skizze, punkt } => schreibe!(
                f,
                "\"{punkt}\" ist kein Punkt der Skizze {skizze}; das letzte Argument nennt den Punkt, ab dem die Stelle zählt",
                "\"{punkt}\" is not a point of sketch {skizze}; the last argument names the point the place is counted from"
            ),
            Self::Argumente {
                funktion,
                mit_stelle: true,
            } => schreibe!(
                f,
                "{funktion} braucht eine Stelle, z. B. {funktion}(Skizze, x) oder {funktion}(Skizze, x, Punkt)",
                "{funktion} needs a place, e.g. {funktion}(sketch, x) or {funktion}(sketch, x, point)"
            ),
            Self::Argumente {
                funktion,
                mit_stelle: false,
            } => schreibe!(
                f,
                "{funktion} nimmt keine Stelle und keinen Punkt, nur die Skizze: {funktion}(Skizze)",
                "{funktion} takes no place and no point, only the sketch: {funktion}(sketch)"
            ),
            Self::StelleKeineLaenge {
                funktion,
                einheit,
                skizze_einheit,
            } => schreibe!(
                f,
                "die Stelle von {funktion} ist eine Länge, hier hat sie die Einheit {einheit}; eine Zahl braucht die Einheit, z. B. 20[{skizze_einheit}]",
                "the place of {funktion} is a length, here its unit is {einheit}; a number needs the unit, e.g. 20[{skizze_einheit}]"
            ),
            Self::WinkelKeinWinkel { einheit } => schreibe!(
                f,
                "der Winkel von ray hat die Einheit {einheit}, ein Winkel hat keine Einheit außer rad oder deg; eine Zahl braucht die Einheit, z. B. 30[deg]",
                "the angle of ray has the unit {einheit}, an angle has no unit besides rad or deg; a number needs the unit, e.g. 30[deg]"
            ),
            Self::WinkelBereich { von, bis } => schreibe!(
                f,
                "der Winkel von ray läuft von {von} bis {bis} rad; die Abschnitte der Skizze decken -2π bis 6π ab (zwei volle Umläufe nach beiden Seiten); die Laufgröße enger fassen, z. B. 0..2*pi",
                "the angle of ray runs from {von} to {bis} rad; the sections of the sketch cover -2π to 6π (two full turns to either side); narrow the domain, e.g. 0..2*pi"
            ),
            Self::StrahlTrifftNichts { skizze, punkt } => schreibe!(
                f,
                "von Punkt {punkt} der Skizze {skizze} aus trifft der Strahl unter keinem Winkel eine Kontur; der Punkt muss in der Fläche oder in einem Loch liegen, das die Kontur umschließt",
                "from point {punkt} of sketch {skizze} the ray hits no contour at any angle; the point must lie in the area or in a hole enclosed by the contour"
            ),
            Self::MischtAchsen { funktion } => schreibe!(
                f,
                "{funktion} mischt beide Achsen und gibt es in einer Skizze mit zwei Einheiten nicht; mit top, bottom, cut_y, cut_x, min_x, max_x, min_y, max_y und area lässt sich die Skizze abtasten",
                "{funktion} mixes both axes and does not exist in a sketch with two units; such a sketch can be sampled with top, bottom, cut_y, cut_x, min_x, max_x, min_y, max_y and area"
            ),
            Self::StelleFalscheEinheit {
                funktion,
                einheit,
                achse,
            } => schreibe!(
                f,
                "die Stelle von {funktion} läuft auf der Achse mit der Einheit [{achse}], hier hat sie die Einheit {einheit}; eine Zahl braucht die Einheit, z. B. 20[{achse}]",
                "the place of {funktion} runs on the axis with the unit [{achse}], here its unit is {einheit}; a number needs the unit, e.g. 20[{achse}]"
            ),
            Self::WegPfadFehlt { funktion, text } => schreibe!(
                f,
                "{funktion} tastet einen Weg einer Skizze ab; das erste Argument ist der Pfad Skizze.Weg, hier steht \"{text}\"",
                "{funktion} samples a path of a sketch; the first argument is the path sketch.path, found \"{text}\""
            ),
            Self::WegFehlt { skizze, weg } => schreibe!(
                f,
                "die Skizze {skizze} hat keinen Weg \"{weg}\"; ein Weg steht in der Skizze als path {weg} A B C",
                "sketch {skizze} has no path \"{weg}\"; a path is written in the sketch as path {weg} A B C"
            ),
            Self::StelleVerlauf { funktion } => schreibe!(
                f,
                "die Stelle von {funktion} ist eine Laufgröße allein (z) oder eine Zahl; ein Verlauf oder eine Formel mit der Laufgröße ist als Stelle noch nicht möglich",
                "the place of {funktion} is a domain alone (z) or a number; a field or a formula containing the domain is not yet possible as a place"
            ),
        }
    }
}

impl std::error::Error for Abtastfehler {}

/// Eine Kante des Rands als Höhe über der Stelle: eine Gerade oder ein Ast eines Kreises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ast {
    /// Gerade von `anfang` nach `ende`, nicht senkrecht zur Laufachse.
    Linie { anfang: PunktNr, ende: PunktNr },
    /// Ast eines Kreises um `mitte` mit Radius `|rand − mitte|`: darüber (`oben`) oder
    /// darunter.
    Kreis {
        mitte: PunktNr,
        rand: PunktNr,
        oben: bool,
    },
}

impl Ast {
    /// Die Höhe der Kante (quer zur Laufachse `lauf`) an der Stelle `x` der Laufachse.
    pub(crate) fn hoehe<T: Zahlwerk>(
        self,
        x: &T,
        lauf: Achse,
        punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
    ) -> Option<T> {
        let (l, q) = indizes(lauf);
        match self {
            Self::Linie { anfang, ende } => {
                let (a, e) = (punkt(anfang)?, punkt(ende)?);
                let anteil = x
                    .clone()
                    .minus(komp(&a, l))
                    .durch(komp(&e, l).clone().minus(komp(&a, l)));
                Some(
                    komp(&a, q)
                        .clone()
                        .plus(komp(&e, q).clone().minus(komp(&a, q).clone()).mal(anteil)),
                )
            }
            Self::Kreis { mitte, rand, oben } => {
                let m = punkt(mitte)?;
                let r2 = betrag_quadrat(&differenz(&punkt(rand)?, &m));
                let dx = x.clone().minus(komp(&m, l).clone());
                // Ein Rest knapp unter null (Rundung am Scheitel, ein Gebietsende einen Rundungsfehler
                // hinter dem Kreis) zählt als null. Die Untergrenze ist knapp über null statt null,
                // weil die Wurzel aus null keine endliche Ableitung hat: Dort ist die Ableitung des
                // Maximums null, und das Produkt bliebe sonst `0 · ∞`.
                let untergrenze = r2.clone().mal_zahl(KLEINSTER_ANTEIL);
                let h = r2.minus(dx.quadrat()).max(untergrenze).wurzel();
                Some(if oben {
                    komp(&m, q).clone().plus(h)
                } else {
                    komp(&m, q).clone().minus(h)
                })
            }
        }
    }
}

/// Die Komponente `i` (0: x, 1: y) eines Punkts.
fn komp<T: Clone>(p: &[T; 2], i: usize) -> T {
    if i == 0 { p[0].clone() } else { p[1].clone() }
}

/// Plätze der Laufachse und der Querachse in `[x, y]`.
fn indizes(lauf: Achse) -> (usize, usize) {
    match lauf {
        Achse::X => (0, 1),
        Achse::Y => (1, 0),
    }
}

/// Ein Stück Material zwischen zwei Kanten: unten und oben (quer zur Laufachse).
pub(crate) type Stueck = (Ast, Ast);

/// Die Zerlegung der Laufachse: Grenzen (aufsteigend an der Zeichnung) und je Abschnitt
/// zwischen zwei Grenzen die Stücke Material, von unten nach oben.
#[derive(Debug, Clone)]
pub(crate) struct Zerlegung {
    pub(crate) grenzen: Vec<Randpunkt>,
    pub(crate) abschnitte: Vec<Vec<Stueck>>,
    /// Je Abschnitt zusätzliche Stützstellen als Anteile in `(0, 1)` der Breite, aufsteigend:
    /// zum Ende eines Kreisastes mit senkrechter Tangente hin geometrisch dichter, weil dort
    /// die Wurzel der Höhe die Genauigkeit des Verlaufs sonst begrenzt.
    pub(crate) teilung: Vec<Vec<f64>>,
    /// Randpunkte, die in der Zeichnung mit einer Grenze zusammenfielen und darum in ihr
    /// aufgingen: `(Grenze, aufgegangener Punkt)`, Grenze als Randpunkt. Nach dem Lösen können
    /// beide auseinanderliegen ([`crate::Abtastung::zusammenfaelle`]).
    pub(crate) zusammen: Vec<(Randpunkt, Randpunkt)>,
    /// Je Abschnitt die Kanten offener Linienzüge, die ihn überspannen (nur `top`/`bottom`).
    pub(crate) offene: Vec<Vec<Ast>>,
}

/// Untergrenze des Radikanden `r² − dx²` eines Kreisastes als Anteil von `r²`: Die Höhe am
/// Scheitel wird `1e-20 · r` statt null.
const KLEINSTER_ANTEIL: f64 = 1e-40;

/// Stufen der Verdichtung zum Ende eines Kreisastes mit senkrechter Tangente.
const VERDICHTUNG: i32 = 24;

/// Zerlegt die Laufachse der Skizze `skizze` (Name `name` für Meldungen). Mit `dreht` wird
/// geprüft, dass keine Kontur die Drehachse kreuzt.
pub(crate) fn zerlege(
    skizze: &Skizze,
    name: &str,
    art: Abtastart,
) -> Result<Zerlegung, Abtastfehler> {
    let mit_offenen = art.tastet_offene() && !skizze.offene_ketten().is_empty();
    if skizze.konturen().is_empty() && !mit_offenen {
        return Err(Abtastfehler::OhneKontur {
            skizze: name.to_owned(),
        });
    }
    pruefe_achse(skizze, name, art)?;
    let lauf = art.lauf();
    let (l, q) = indizes(lauf);
    let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    let eps = 1e-9 * skizze.ausdehnung();
    // Grenzen: alle Randpunkte, die eine Lage auf der Laufachse haben.
    let offene_rand: &[Randpunkt] = if mit_offenen {
        skizze.offene_randpunkte()
    } else {
        &[]
    };
    let mut kandidaten: Vec<(f64, Randpunkt)> = skizze
        .randpunkte()
        .iter()
        .chain(offene_rand)
        .filter_map(|&r| randkoordinate(r, lauf, &lage).map(|x| (x, r)))
        .collect();
    kandidaten.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut grenzen: Vec<(f64, Randpunkt)> = Vec::new();
    let mut zusammen: Vec<(Randpunkt, Randpunkt)> = Vec::new();
    for (x, r) in kandidaten {
        match grenzen.last_mut() {
            Some((letzte, rand)) if (x - *letzte).abs() <= eps => {
                // Ein Eckpunkt ist die einfachere Formel als der Scheitel eines Kreises.
                if matches!(r, Randpunkt::Punkt(_)) && !matches!(rand, Randpunkt::Punkt(_)) {
                    zusammen.push((r, *rand));
                    *rand = r;
                } else {
                    zusammen.push((*rand, r));
                }
            }
            _ => grenzen.push((x, r)),
        }
    }
    let mut abschnitte = Vec::with_capacity(grenzen.len().saturating_sub(1));
    let mut teilung = Vec::with_capacity(grenzen.len().saturating_sub(1));
    let mut offene = Vec::with_capacity(grenzen.len().saturating_sub(1));
    for paar in grenzen.windows(2) {
        let [(von, _), (bis, _)] = paar else {
            continue;
        };
        let mitte = f64::midpoint(*von, *bis);
        let mut kreuzungen: Vec<(f64, Ast)> = Vec::new();
        for kontur in skizze.konturen() {
            for &(form, _) in &kontur.kanten {
                kanten_bei(skizze, form, mitte, (l, q), &mut kreuzungen);
            }
        }
        kreuzungen.sort_by(|a, b| a.0.total_cmp(&b.0));
        if !kreuzungen.len().is_multiple_of(2) {
            return Err(Abtastfehler::KeinMaterial {
                skizze: name.to_owned(),
            });
        }
        let stuecke: Vec<Stueck> = kreuzungen
            .chunks(2)
            .filter_map(|c| match c {
                [(_, unten), (_, oben)] => Some((*unten, *oben)),
                _ => None,
            })
            .collect();
        teilung.push(verdichtung(skizze, &stuecke, (*von, *bis), l, eps));
        abschnitte.push(stuecke);
        let mut ast: Vec<(f64, Ast)> = Vec::new();
        if mit_offenen {
            for kette in skizze.offene_ketten() {
                for &form in &kette.kanten {
                    kanten_bei(skizze, form, mitte, (l, q), &mut ast);
                }
            }
        }
        ast.sort_by(|a, b| a.0.total_cmp(&b.0));
        offene.push(ast.into_iter().map(|(_, a)| a).collect());
    }
    Ok(Zerlegung {
        grenzen: grenzen.into_iter().map(|(_, r)| r).collect(),
        abschnitte,
        teilung,
        zusammen,
        offene,
    })
}

/// Stützstellen (Anteile der Breite) eines Abschnitts `(von, bis)`: dichter zu einem Ende
/// hin, an dem ein Kreisast senkrecht zur Laufachse steht (`mitte ± r`).
fn verdichtung(
    skizze: &Skizze,
    stuecke: &[Stueck],
    (von, bis): (f64, f64),
    l: usize,
    eps: f64,
) -> Vec<f64> {
    let (mut am_anfang, mut am_ende) = (false, false);
    for ast in stuecke.iter().flat_map(|(u, o)| [u, o]) {
        let Ast::Kreis { mitte, rand, .. } = ast else {
            continue;
        };
        let (Some(m), Some(r)) = (
            skizze.punkt(*mitte).map(|p| p.lage),
            skizze.punkt(*rand).map(|p| p.lage),
        ) else {
            continue;
        };
        let radius = (r[0] - m[0]).hypot(r[1] - m[1]);
        for x in [komp(&m, l) - radius, komp(&m, l) + radius] {
            am_anfang |= (x - von).abs() <= eps;
            am_ende |= (x - bis).abs() <= eps;
        }
    }
    let mut anteile = Vec::new();
    if am_anfang {
        anteile.extend((1..=VERDICHTUNG).rev().map(|k| 0.5_f64.powi(k)));
    }
    if am_ende {
        anteile.extend((1..=VERDICHTUNG).map(|k| 1.0 - 0.5_f64.powi(k)));
    }
    anteile.sort_by(f64::total_cmp);
    anteile.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    anteile.retain(|a| *a > 0.0 && *a < 1.0);
    anteile
}

/// Eine Kontur darf die Drehachse (die x-Achse) nicht kreuzen: Alle Randpunkte liegen bei
/// `y >= 0`.
fn pruefe_achse(skizze: &Skizze, name: &str, art: Abtastart) -> Result<(), Abtastfehler> {
    if !art.dreht() {
        return Ok(());
    }
    let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    let eps = 1e-9 * skizze.ausdehnung();
    let unter = skizze
        .randpunkte()
        .iter()
        .filter_map(|&r| randkoordinate(r, Achse::Y, &lage))
        .any(|y| y < -eps);
    if unter {
        return Err(Abtastfehler::KreuztAchse {
            skizze: name.to_owned(),
        });
    }
    Ok(())
}

/// Die Äste der Kante `form`, die die Linie `lauf = mitte` kreuzen, mit ihrer Höhe dort.
fn kanten_bei(
    skizze: &Skizze,
    form: Form,
    mitte: f64,
    (l, q): (usize, usize),
    ziel: &mut Vec<(f64, Ast)>,
) {
    let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    match form {
        Form::Linie { anfang, ende } => {
            let (Some(a), Some(e)) = (lage(anfang), lage(ende)) else {
                return;
            };
            if (komp(&a, l) - komp(&e, l)).abs() < f64::EPSILON
                || mitte <= komp(&a, l).min(komp(&e, l))
                || mitte >= komp(&a, l).max(komp(&e, l))
            {
                return;
            }
            let hoehe = komp(&a, q)
                + (komp(&e, q) - komp(&a, q)) * (mitte - komp(&a, l)) / (komp(&e, l) - komp(&a, l));
            ziel.push((hoehe, Ast::Linie { anfang, ende }));
        }
        Form::Bogen {
            mitte: m,
            anfang,
            ende,
        } => kreisaeste(skizze, m, anfang, Some(ende), mitte, (l, q), ziel),
        Form::Kreis { mitte: m, rand } => kreisaeste(skizze, m, rand, None, mitte, (l, q), ziel),
    }
}

/// Die Äste eines Kreises (oder Bogens bis `ende`) bei `lauf = x`.
fn kreisaeste(
    skizze: &Skizze,
    m: PunktNr,
    rand: PunktNr,
    ende: Option<PunktNr>,
    x: f64,
    (l, q): (usize, usize),
    ziel: &mut Vec<(f64, Ast)>,
) {
    let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    let (Some(mp), Some(rp)) = (lage(m), lage(rand)) else {
        return;
    };
    let r2 = (rp[0] - mp[0]).powi(2) + (rp[1] - mp[1]).powi(2);
    let dx = x - komp(&mp, l);
    if dx * dx >= r2 {
        return;
    }
    let h = (r2 - dx * dx).sqrt();
    let tau = std::f64::consts::TAU;
    let winkel = |p: [f64; 2]| (p[1] - mp[1]).atan2(p[0] - mp[0]).rem_euclid(tau);
    let bogen = ende.and_then(lage).map(|e| {
        let von = winkel(rp);
        (von, (winkel(e) - von).rem_euclid(tau))
    });
    for oben in [true, false] {
        let hoehe = if oben {
            komp(&mp, q) + h
        } else {
            komp(&mp, q) - h
        };
        let p = if l == 0 { [x, hoehe] } else { [hoehe, x] };
        let drauf = bogen.is_none_or(|(von, laenge)| (winkel(p) - von).rem_euclid(tau) <= laenge);
        if drauf {
            ziel.push((
                hoehe,
                Ast::Kreis {
                    mitte: m,
                    rand,
                    oben,
                },
            ));
        }
    }
}

/// Der Wert einer Abtastfunktion in einem Abschnitt, an der Stelle `x` der Laufachse.
/// `None`, wenn der Abschnitt kein Material hat und die Funktion dort keinen Wert hat
/// (`top`, `bottom`), oder ein Punkt fehlt.
pub(crate) fn abschnittswert<T: Zahlwerk>(
    art: Abtastart,
    stuecke: &[Stueck],
    offene: &[Ast],
    x: &T,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Option<T> {
    let lauf = art.lauf();
    let hoehe = |ast: Ast| ast.hoehe(x, lauf, punkt);
    let summe = |f: &dyn Fn(T, T) -> T| -> Option<T> {
        let mut s = T::zahl(0.0);
        for &(unten, oben) in stuecke {
            s = s.plus(f(hoehe(unten)?, hoehe(oben)?));
        }
        Some(s)
    };
    let hoch4 = |a: T| a.quadrat().quadrat();
    match art {
        Abtastart::Top => {
            // Die oberste Kante aller Elemente: der Rand der Fläche und offene Linienzüge.
            let mut hoehen = stuecke
                .last()
                .into_iter()
                .map(|s| s.1)
                .chain(offene.iter().copied());
            let erste = hoehe(hoehen.next()?)?;
            hoehen.try_fold(erste, |g, a| Some(g.max(hoehe(a)?)))
        }
        Abtastart::Bottom => {
            let mut hoehen = stuecke
                .first()
                .into_iter()
                .map(|s| s.0)
                .chain(offene.iter().copied());
            let erste = hoehe(hoehen.next()?)?;
            // Das Kleinste ist das Negativ des Größten der Negative.
            hoehen
                .try_fold(erste.mal_zahl(-1.0), |g, a| {
                    Some(g.max(hoehe(a)?.mal_zahl(-1.0)))
                })
                .map(|g| g.mal_zahl(-1.0))
        }
        Abtastart::CutY | Abtastart::CutX => summe(&|u, o| o.minus(u)),
        Abtastart::RevolveArea => summe(&|u, o| T::pi().mal(o.quadrat().minus(u.quadrat()))),
        Abtastart::RevolveInertia => {
            summe(&|u, o| T::pi().mal(hoch4(o).minus(hoch4(u))).durch(T::zahl(4.0)))
        }
        Abtastart::RevolvePolar => {
            summe(&|u, o| T::pi().mal(hoch4(o).minus(hoch4(u))).durch(T::zahl(2.0)))
        }
        Abtastart::MinX
        | Abtastart::MaxX
        | Abtastart::MinY
        | Abtastart::MaxY
        | Abtastart::RevolveVolume
        | Abtastart::Ray
        | Abtastart::Length
        | Abtastart::XAt
        | Abtastart::YAt
        | Abtastart::AngleAt
        | Abtastart::CurvatureAt => None,
    }
}

/// Die Ausdehnung der gezeichneten Konturen auf der Laufachse der Funktion.
pub(crate) fn ausdehnung(skizze: &Skizze, art: Abtastart) -> Option<(f64, f64)> {
    let lage = |p: PunktNr| skizze.punkt(p).map(|p| p.lage);
    let achse = art.lauf();
    let offene: &[Randpunkt] = if art.tastet_offene() || skizze.konturen().is_empty() {
        skizze.offene_randpunkte()
    } else {
        &[]
    };
    skizze
        .randpunkte()
        .iter()
        .chain(offene)
        .filter_map(|&r| randkoordinate(r, achse, &lage))
        .fold(None, |a, x| match a {
            None => Some((x, x)),
            Some((von, bis)) => Some((von.min(x), bis.max(x))),
        })
}

/// Der Wert einer Abtastfunktion ohne Stelle (`min_x`, `max_x`, `min_y`, `max_y`,
/// `revolve_volume`).
pub(crate) fn ganzwert<T: Zahlwerk>(
    art: Abtastart,
    skizze: &Skizze,
    name: &str,
    punkt: &dyn Fn(PunktNr) -> Option<[T; 2]>,
) -> Result<Option<T>, Abtastfehler> {
    // Eine Skizze nur aus offenen Zügen hat Ausdehnung, aber keine Fläche.
    let nur_offene = skizze.konturen().is_empty() && !skizze.offene_ketten().is_empty();
    if skizze.konturen().is_empty()
        && !(nur_offene
            && matches!(
                art,
                Abtastart::MinX | Abtastart::MaxX | Abtastart::MinY | Abtastart::MaxY
            ))
    {
        return Err(Abtastfehler::OhneKontur {
            skizze: name.to_owned(),
        });
    }
    pruefe_achse(skizze, name, art)?;
    if art == Abtastart::RevolveVolume {
        // Satz von Pappus: V = 2 π ∫ y dA.
        return Ok(
            integrale(skizze.konturen(), punkt).map(|(i, _)| T::pi().mal_zahl(2.0).mal(i.sz))
        );
    }
    let (achse, kleinster) = match art {
        Abtastart::MinX => (Achse::X, true),
        Abtastart::MaxX => (Achse::X, false),
        Abtastart::MinY => (Achse::Y, true),
        _ => (Achse::Y, false),
    };
    let vorzeichen = if kleinster { -1.0 } else { 1.0 };
    let mut groesster: Option<T> = None;
    let offene: &[Randpunkt] = if nur_offene {
        skizze.offene_randpunkte()
    } else {
        &[]
    };
    for &rand in skizze.randpunkte().iter().chain(offene) {
        let Some(x) = randkoordinate(rand, achse, punkt) else {
            continue;
        };
        let x = x.mal_zahl(vorzeichen);
        groesster = Some(match groesster {
            Some(g) => g.max(x),
            None => x,
        });
    }
    Ok(groesster.map(|g| g.mal_zahl(vorzeichen)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namen_sind_eindeutig() {
        for a in Abtastart::ALLE {
            assert_eq!(Abtastart::aus_name(a.name()), Some(a));
        }
    }
}
