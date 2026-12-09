//! Einheiten: Dimension, Faktor und Versatz zu einem Einheitentext.
//!
//! Eine Größe trägt ihre Einheit als Text (`[mm]`, `[N*m]`, `[N/mm^2]`, `[MPa^0.5]`). Der
//! Kern liest daraus eine [`Einheit`]: die [`Dimension`] in den sieben SI-Basisgrößen und
//! wie ein Wert in dieser Einheit in SI umgerechnet wird, `si = faktor * wert + versatz`.
//! Einen Versatz hat nur `°C`.
//!
//! Werte stehen überall in der Einheit ihrer Größe. Formeln rechnen in SI: Beim Anlegen
//! eines Blocks prüft [`dimension`] beide Seiten, danach wird jede Größe der Formel in SI
//! umgerechnet ([`crate::Ausdruck::Umgerechnet`]). So stimmt `d1 = m*z1` mit `m [mm]` und
//! `d1 [m]`, und `sigma = F/A` mit `F [N]`, `A [mm^2]`, `sigma [MPa]`.
//!
//! **Schreibweise.** Produkt mit `*` oder `·`, Quotient mit `/`, Potenz mit `^` und einer
//! ganzen Zahl, einem Dezimalbruch oder einem Bruch in Klammern (`m^2`, `s^-1`, `MPa^0.5`,
//! `m^(1/3)`), hochgestellt `²`, `³`, `⁻¹`, Klammern, eine Zahl als Faktor (`1/min`).
//! Bekannte Namen stehen in [`NAMEN`], Vorsätze in [`VORSAETZE`].

use std::fmt;

use crate::ausdruck::{Ausdruck, Funktion, umgerechnet};
use crate::id::{Ebene, GroesseId};

/// Zahl der Basisgrößen: Länge, Masse, Zeit, Strom, Temperatur, Stoffmenge, Lichtstärke.
const BASIS: usize = 7;

/// Zeichen der Basiseinheiten, in der Reihenfolge der Exponenten einer [`Dimension`].
const BASISZEICHEN: [&str; BASIS] = ["kg", "m", "s", "A", "K", "mol", "cd"];

/// Größter Nenner eines Exponenten, der aus einer Dezimalzahl gelesen wird.
const GROESSTER_NENNER: i64 = 12;

/// Ein gekürzter Bruch mit positivem Nenner, für Exponenten einer Dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bruch {
    zaehler: i16,
    nenner: i16,
}

impl Bruch {
    /// Null.
    pub const NULL: Self = Self {
        zaehler: 0,
        nenner: 1,
    };

    /// Eine ganze Zahl.
    #[must_use]
    pub const fn ganz(zahl: i16) -> Self {
        Self {
            zaehler: zahl,
            nenner: 1,
        }
    }

    /// Gekürzter Bruch; `None` bei Nenner null oder Überlauf.
    #[must_use]
    pub fn neu(zaehler: i64, nenner: i64) -> Option<Self> {
        if nenner == 0 {
            return None;
        }
        let teiler = ggt(zaehler.checked_abs()?, nenner.checked_abs()?).max(1);
        let vorzeichen = if nenner < 0 { -1 } else { 1 };
        Some(Self {
            zaehler: i16::try_from(zaehler.checked_mul(vorzeichen)? / teiler).ok()?,
            nenner: i16::try_from(nenner.checked_mul(vorzeichen)? / teiler).ok()?,
        })
    }

    /// Bruch zu einer Dezimalzahl mit Nenner bis [`GROESSTER_NENNER`]; `None`, wenn es keinen
    /// gibt.
    #[must_use]
    pub fn aus_zahl(x: f64) -> Option<Self> {
        if !x.is_finite() || x.abs() > 1e6 {
            return None;
        }
        (1..=GROESSTER_NENNER).find_map(|nenner| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "Nenner bis 12, exakt darstellbar"
            )]
            let z = x * nenner as f64;
            let gerundet = z.round();
            #[expect(
                clippy::cast_possible_truncation,
                reason = "Betrag unter 1,2e7, gerundet"
            )]
            let ganz = gerundet as i64;
            ((z - gerundet).abs() <= 1e-9 * (1.0 + z.abs()))
                .then(|| Self::neu(ganz, nenner))
                .flatten()
        })
    }

    /// `true` bei null.
    #[must_use]
    pub fn ist_null(self) -> bool {
        self.zaehler == 0
    }

    /// Zähler.
    #[must_use]
    pub fn zaehler(self) -> i16 {
        self.zaehler
    }

    /// Nenner, positiv.
    #[must_use]
    pub fn nenner(self) -> i16 {
        self.nenner
    }

    /// Wert als Zahl.
    #[must_use]
    pub fn wert(self) -> f64 {
        f64::from(self.zaehler) / f64::from(self.nenner)
    }

    fn plus(self, b: Self) -> Option<Self> {
        let (z1, n1, z2, n2) = (
            i64::from(self.zaehler),
            i64::from(self.nenner),
            i64::from(b.zaehler),
            i64::from(b.nenner),
        );
        Self::neu(z1 * n2 + z2 * n1, n1 * n2)
    }

    fn mal(self, b: Self) -> Option<Self> {
        Self::neu(
            i64::from(self.zaehler) * i64::from(b.zaehler),
            i64::from(self.nenner) * i64::from(b.nenner),
        )
    }
}

impl fmt::Display for Bruch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.nenner == 1 {
            write!(f, "{}", self.zaehler)
        } else {
            write!(f, "({}/{})", self.zaehler, self.nenner)
        }
    }
}

fn ggt(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Dimension: Exponenten der sieben SI-Basisgrößen (Reihenfolge wie [`BASISZEICHEN`]:
/// Masse, Länge, Zeit, Strom, Temperatur, Stoffmenge, Lichtstärke).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Dimension([Bruch; BASIS]);

impl Dimension {
    /// Dimensionslos.
    pub const EINS: Self = Self([Bruch::NULL; BASIS]);

    const fn basis(kg: i16, m: i16, s: i16, a: i16, k: i16, mol: i16, cd: i16) -> Self {
        Self([
            Bruch::ganz(kg),
            Bruch::ganz(m),
            Bruch::ganz(s),
            Bruch::ganz(a),
            Bruch::ganz(k),
            Bruch::ganz(mol),
            Bruch::ganz(cd),
        ])
    }

    /// `true`, wenn dimensionslos.
    #[must_use]
    pub fn ist_eins(&self) -> bool {
        self.0.iter().all(|b| b.ist_null())
    }

    /// Produkt zweier Dimensionen; `None` bei Überlauf.
    #[must_use]
    pub fn mal(&self, b: &Self) -> Option<Self> {
        self.verknuepft(b, Bruch::plus)
    }

    /// Quotient zweier Dimensionen; `None` bei Überlauf.
    #[must_use]
    pub fn durch(&self, b: &Self) -> Option<Self> {
        self.verknuepft(b, |x, y| x.plus(y.mal(Bruch::ganz(-1))?))
    }

    /// Potenz; `None` bei Überlauf.
    #[must_use]
    pub fn hoch(&self, exponent: Bruch) -> Option<Self> {
        let mut aus = [Bruch::NULL; BASIS];
        for (ziel, quelle) in aus.iter_mut().zip(&self.0) {
            *ziel = quelle.mal(exponent)?;
        }
        Some(Self(aus))
    }

    fn verknuepft(&self, b: &Self, f: impl Fn(Bruch, Bruch) -> Option<Bruch>) -> Option<Self> {
        let mut aus = [Bruch::NULL; BASIS];
        for ((ziel, x), y) in aus.iter_mut().zip(&self.0).zip(&b.0) {
            *ziel = f(*x, *y)?;
        }
        Some(Self(aus))
    }

    /// Die Dimension in SI-Basiseinheiten geschrieben, etwa `kg*m/s^2`; dimensionslos `1`.
    /// Mit [`Dimension::name`] steht davor ein abgeleiteter Name, wenn es einen gibt.
    fn basisform(&self) -> String {
        let potenz = |zeichen: &str, e: Bruch| {
            if e == Bruch::ganz(1) {
                zeichen.to_owned()
            } else {
                format!("{zeichen}^{e}")
            }
        };
        let mut oben = Vec::new();
        let mut unten = Vec::new();
        for (zeichen, e) in BASISZEICHEN.iter().zip(&self.0) {
            if e.zaehler > 0 {
                oben.push(potenz(zeichen, *e));
            } else if e.zaehler < 0 {
                let positiv = Bruch {
                    zaehler: -e.zaehler,
                    nenner: e.nenner,
                };
                unten.push(potenz(zeichen, positiv));
            }
        }
        let oben = if oben.is_empty() {
            "1".to_owned()
        } else {
            oben.join("*")
        };
        match unten.len() {
            0 => oben,
            1 => format!("{oben}/{}", unten.join("*")),
            _ => format!("{oben}/({})", unten.join("*")),
        }
    }

    /// Abgeleiteter Name der Dimension, wenn sie genau einer bekannten Einheit mit Faktor 1
    /// entspricht (`N`, `Pa`, `N*m`, `W`, `V`, `Ohm`, `C`).
    #[must_use]
    pub fn name(&self) -> Option<&'static str> {
        ["N", "Pa", "N*m", "W", "V", "Ohm", "C"]
            .into_iter()
            .find(|n| lies(n).is_ok_and(|e| e.dimension == *self))
    }
}

impl fmt::Display for Dimension {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = self.name() {
            return write!(f, "{name}");
        }
        // Potenz einer benannten Einheit, etwa Pa^(1/2) oder N^(3/4).
        for name in ["N", "Pa", "N*m", "W"] {
            let Ok(e) = lies(name) else { continue };
            for (z, n) in [
                (1, 2),
                (1, 3),
                (2, 3),
                (3, 4),
                (-1, 2),
                (-1, 1),
                (2, 1),
                (3, 1),
            ] {
                if let Some(b) = Bruch::neu(z, n)
                    && e.dimension.hoch(b) == Some(*self)
                {
                    return write!(f, "{name}^{b}");
                }
            }
        }
        write!(f, "{}", self.basisform())
    }
}

/// Eine gelesene Einheit: Dimension und Umrechnung in SI, `si = faktor * wert + versatz`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Einheit {
    dimension: Dimension,
    faktor: f64,
    versatz: f64,
}

impl Einheit {
    /// Dimensionslos mit Faktor 1 (`[1]`).
    pub const EINS: Self = Self {
        dimension: Dimension::EINS,
        faktor: 1.0,
        versatz: 0.0,
    };

    /// Die Dimension.
    #[must_use]
    pub fn dimension(&self) -> Dimension {
        self.dimension
    }

    /// Faktor nach SI.
    #[must_use]
    pub fn faktor(&self) -> f64 {
        self.faktor
    }

    /// Versatz nach SI (nur `°C`).
    #[must_use]
    pub fn versatz(&self) -> f64 {
        self.versatz
    }

    /// Ein Wert dieser Einheit in SI.
    #[must_use]
    pub fn in_si(&self, wert: f64) -> f64 {
        self.faktor * wert + self.versatz
    }

    /// Ein Wert in SI in dieser Einheit.
    #[must_use]
    pub fn aus_si(&self, si: f64) -> f64 {
        (si - self.versatz) / self.faktor
    }

    /// `true`, wenn Werte dieser Einheit schon SI sind (Faktor 1, kein Versatz).
    #[must_use]
    pub fn ist_si(&self) -> bool {
        self.versatz == 0.0 && (self.faktor - 1.0).abs() <= 4.0 * f64::EPSILON
    }

    /// Die Umrechnung eines Werts von dieser Einheit in `ziel`; `None` bei verschiedener
    /// Dimension.
    #[must_use]
    pub fn nach(&self, ziel: &Einheit) -> Option<Umrechnung> {
        (self.dimension == ziel.dimension).then(|| Umrechnung {
            faktor: self.faktor / ziel.faktor,
            versatz: (self.versatz - ziel.versatz) / ziel.faktor,
        })
    }

    fn mal(self, b: Self) -> Result<Self, EinheitFehler> {
        if self.versatz != 0.0 || b.versatz != 0.0 {
            return Err(EinheitFehler::VersatzNichtAllein);
        }
        Ok(Self {
            dimension: self
                .dimension
                .mal(&b.dimension)
                .ok_or(EinheitFehler::ZuGross)?,
            faktor: self.faktor * b.faktor,
            versatz: 0.0,
        })
    }

    fn hoch(self, exponent: Bruch) -> Result<Self, EinheitFehler> {
        if self.versatz != 0.0 {
            return Err(EinheitFehler::VersatzNichtAllein);
        }
        Ok(Self {
            dimension: self
                .dimension
                .hoch(exponent)
                .ok_or(EinheitFehler::ZuGross)?,
            faktor: self.faktor.powf(exponent.wert()),
            versatz: 0.0,
        })
    }
}

/// Lineare Umrechnung eines Werts zwischen zwei Einheiten gleicher Dimension,
/// `neu = faktor * alt + versatz`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Umrechnung {
    /// Faktor.
    pub faktor: f64,
    /// Versatz (nur bei `°C` nicht null).
    pub versatz: f64,
}

impl Umrechnung {
    /// Der umgerechnete Wert.
    #[must_use]
    pub fn wert(&self, alt: f64) -> f64 {
        self.faktor * alt + self.versatz
    }

    /// `true`, wenn sich kein Wert ändert.
    #[must_use]
    pub fn ist_gleich(&self) -> bool {
        self.versatz == 0.0 && (self.faktor - 1.0).abs() <= 4.0 * f64::EPSILON
    }
}

/// Warum ein Einheitentext nicht gelesen wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EinheitFehler {
    /// Der Text ist leer.
    Leer,
    /// Ein Name ist keine bekannte Einheit; mit Vorschlag, wenn es einen gibt.
    Unbekannt {
        /// Der Name.
        name: String,
        /// Vorschlag, etwa `N*m` für `Nm` oder `N/mm^2` für `N/mm2`.
        vorschlag: Option<String>,
    },
    /// Ein Zeichen passt nicht an diese Stelle.
    Zeichen {
        /// Das Zeichen.
        zeichen: char,
    },
    /// Nach `^` steht kein Exponent oder einer, der kein Bruch mit kleinem Nenner ist.
    Exponent,
    /// Eine Klammer fehlt.
    Klammer,
    /// Der Text endet mitten in der Einheit.
    Ende,
    /// `°C` steht nicht allein. Temperaturdifferenzen und zusammengesetzte Einheiten
    /// brauchen `K`.
    VersatzNichtAllein,
    /// Exponenten laufen über.
    ZuGross,
    /// Eine Zahl als Faktor ist null, negativ oder nicht endlich.
    Zahl,
}

impl fmt::Display for EinheitFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Leer => write!(f, "die Einheit ist leer; dimensionslos ist 1"),
            Self::Unbekannt {
                name,
                vorschlag: Some(v),
            } => write!(f, "Einheit \"{name}\" ist unbekannt; gemeint ist wohl {v}"),
            Self::Unbekannt {
                name,
                vorschlag: None,
            } => write!(
                f,
                "Einheit \"{name}\" ist unbekannt; bekannt sind SI-Einheiten mit Vorsatz (mm, kN, MPa), min, h, bar, l, °, %, °C und daraus zusammengesetzte wie N*m oder 1/min"
            ),
            Self::Zeichen { zeichen } => write!(f, "\"{zeichen}\" gehört nicht in eine Einheit"),
            Self::Exponent => write!(
                f,
                "nach ^ steht eine ganze Zahl, ein Dezimalbruch oder ein Bruch in Klammern, etwa m^2, s^-1, MPa^0.5 oder m^(1/3)"
            ),
            Self::Klammer => write!(f, "in der Einheit fehlt eine Klammer"),
            Self::Ende => write!(f, "die Einheit endet zu früh"),
            Self::VersatzNichtAllein => write!(
                f,
                "°C steht nur allein (absolute Temperatur); für Temperaturdifferenzen und zusammengesetzte Einheiten K verwenden"
            ),
            Self::ZuGross => write!(f, "die Exponenten der Einheit sind zu groß"),
            Self::Zahl => write!(f, "eine Zahl in der Einheit muss positiv sein"),
        }
    }
}

impl std::error::Error for EinheitFehler {}

/// Ein bekannter Einheitenname.
struct Bekannt {
    name: &'static str,
    dimension: Dimension,
    faktor: f64,
    versatz: f64,
    /// Ob Vorsätze davor stehen dürfen (`mm`, `kN`).
    vorsatz: bool,
}

const fn name(name: &'static str, dimension: Dimension, faktor: f64, vorsatz: bool) -> Bekannt {
    Bekannt {
        name,
        dimension,
        faktor,
        versatz: 0.0,
        vorsatz,
    }
}

const D_EINS: Dimension = Dimension::EINS;
const D_LAENGE: Dimension = Dimension::basis(0, 1, 0, 0, 0, 0, 0);
const D_MASSE: Dimension = Dimension::basis(1, 0, 0, 0, 0, 0, 0);
const D_ZEIT: Dimension = Dimension::basis(0, 0, 1, 0, 0, 0, 0);
const D_STROM: Dimension = Dimension::basis(0, 0, 0, 1, 0, 0, 0);
const D_TEMPERATUR: Dimension = Dimension::basis(0, 0, 0, 0, 1, 0, 0);
const D_KRAFT: Dimension = Dimension::basis(1, 1, -2, 0, 0, 0, 0);
const D_DRUCK: Dimension = Dimension::basis(1, -1, -2, 0, 0, 0, 0);
const D_ENERGIE: Dimension = Dimension::basis(1, 2, -2, 0, 0, 0, 0);
const D_LEISTUNG: Dimension = Dimension::basis(1, 2, -3, 0, 0, 0, 0);
const D_SPANNUNG: Dimension = Dimension::basis(1, 2, -3, -1, 0, 0, 0);
const D_WIDERSTAND: Dimension = Dimension::basis(1, 2, -3, -2, 0, 0, 0);
const D_VOLUMEN: Dimension = Dimension::basis(0, 3, 0, 0, 0, 0, 0);

/// Die bekannten Einheitennamen.
const NAMEN: &[Bekannt] = &[
    name("1", D_EINS, 1.0, false),
    name("m", D_LAENGE, 1.0, true),
    name("g", D_MASSE, 1e-3, true),
    name("s", D_ZEIT, 1.0, true),
    name("A", D_STROM, 1.0, true),
    name("K", D_TEMPERATUR, 1.0, true),
    name("mol", Dimension::basis(0, 0, 0, 0, 0, 1, 0), 1.0, true),
    name("cd", Dimension::basis(0, 0, 0, 0, 0, 0, 1), 1.0, true),
    name("N", D_KRAFT, 1.0, true),
    name("Nm", D_ENERGIE, 1.0, true),
    name("Pa", D_DRUCK, 1.0, true),
    name("bar", D_DRUCK, 1e5, true),
    name("J", D_ENERGIE, 1.0, true),
    name("Wh", D_ENERGIE, 3600.0, true),
    name("W", D_LEISTUNG, 1.0, true),
    name("Hz", Dimension::basis(0, 0, -1, 0, 0, 0, 0), 1.0, true),
    name("C", Dimension::basis(0, 0, 1, 1, 0, 0, 0), 1.0, true),
    name("V", D_SPANNUNG, 1.0, true),
    name("Ohm", D_WIDERSTAND, 1.0, true),
    name("Ω", D_WIDERSTAND, 1.0, true),
    name("l", D_VOLUMEN, 1e-3, true),
    name("L", D_VOLUMEN, 1e-3, true),
    name("t", D_MASSE, 1e3, false),
    name("min", D_ZEIT, 60.0, false),
    name("h", D_ZEIT, 3600.0, false),
    name("d", D_ZEIT, 86400.0, false),
    name("rad", D_EINS, 1.0, true),
    name("°", D_EINS, std::f64::consts::PI / 180.0, false),
    name("deg", D_EINS, std::f64::consts::PI / 180.0, false),
    name("U", D_EINS, 1.0, false),
    name("%", D_EINS, 1e-2, false),
    Bekannt {
        name: "°C",
        dimension: D_TEMPERATUR,
        faktor: 1.0,
        versatz: 273.15,
        vorsatz: false,
    },
];

/// Vorsätze vor einer Einheit, deren Name sie erlaubt.
const VORSAETZE: &[(&str, f64)] = &[
    ("p", 1e-12),
    ("n", 1e-9),
    ("µ", 1e-6),
    ("μ", 1e-6),
    ("u", 1e-6),
    ("m", 1e-3),
    ("c", 1e-2),
    ("d", 1e-1),
    ("h", 1e2),
    ("k", 1e3),
    ("M", 1e6),
    ("G", 1e9),
    ("T", 1e12),
];

/// Üblich geschriebene, aber hier anders lautende Namen und was gemeint ist.
const GEMEINT: &[(&str, &str)] = &[
    ("sec", "s"),
    ("Std", "h"),
    ("std", "h"),
    ("rpm", "1/min"),
    ("grad", "°"),
    ("Grad", "°"),
    ("Liter", "l"),
    ("liter", "l"),
    ("ohm", "Ohm"),
    ("kgf", "N (1 kgf = 9,81 N)"),
];

/// Einheit eines einzelnen Namens, mit Vorsatz.
fn finde_name(text: &str) -> Option<Einheit> {
    if let Some(n) = NAMEN.iter().find(|n| n.name == text) {
        return Some(Einheit {
            dimension: n.dimension,
            faktor: n.faktor,
            versatz: n.versatz,
        });
    }
    VORSAETZE.iter().find_map(|(vorsatz, faktor)| {
        let rest = text.strip_prefix(vorsatz)?;
        let n = NAMEN.iter().find(|n| n.name == rest && n.vorsatz)?;
        Some(Einheit {
            dimension: n.dimension,
            faktor: faktor * n.faktor,
            versatz: 0.0,
        })
    })
}

/// Vorschlag zu einem unbekannten Namen.
fn vorschlag(name: &str) -> Option<String> {
    if let Some((_, gemeint)) = GEMEINT.iter().find(|(n, _)| *n == name) {
        return Some((*gemeint).to_owned());
    }
    // `mm2` statt `mm^2`.
    let ohne_ziffern = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if ohne_ziffern.len() < name.len() && finde_name(ohne_ziffern).is_some() {
        return Some(format!(
            "{ohne_ziffern}^{}",
            name.get(ohne_ziffern.len()..).unwrap_or_default()
        ));
    }
    // Groß und klein verwechselt: `Mpa`, `KN`.
    let klein = name.to_lowercase();
    let mut kandidaten: Vec<String> = NAMEN
        .iter()
        .map(|n| n.name.to_owned())
        .chain(VORSAETZE.iter().flat_map(|(v, _)| {
            NAMEN
                .iter()
                .filter(|n| n.vorsatz)
                .map(move |n| format!("{v}{}", n.name))
        }))
        .filter(|k| k.to_lowercase() == klein)
        .collect::<Vec<_>>();
    // Der Kandidat mit den wenigsten anders geschriebenen Zeichen.
    kandidaten.sort_by_key(|k| k.chars().zip(name.chars()).filter(|(a, b)| a != b).count());
    kandidaten.into_iter().next()
}

/// Liest einen Einheitentext.
///
/// # Errors
/// Leerer Text, unbekannter Name, falsches Zeichen, fehlende Klammer, ungültiger Exponent,
/// `°C` in einer zusammengesetzten Einheit.
pub fn lies(text: &str) -> Result<Einheit, EinheitFehler> {
    let zeichen: Vec<char> = text.trim().chars().collect();
    if zeichen.is_empty() {
        return Err(EinheitFehler::Leer);
    }
    let mut leser = Leser { zeichen, stelle: 0 };
    let einheit = leser.produkt(0)?;
    match leser.jetzt() {
        None => Ok(einheit),
        Some(')') => Err(EinheitFehler::Klammer),
        Some(c) => Err(EinheitFehler::Zeichen { zeichen: c }),
    }
}

/// Höchste Schachtelung von Klammern in einer Einheit.
const HOECHSTE_TIEFE: usize = 16;

struct Leser {
    zeichen: Vec<char>,
    stelle: usize,
}

fn ist_namenszeichen(c: char) -> bool {
    c.is_alphabetic() || matches!(c, '°' | '%' | 'Ω' | 'µ' | 'μ')
}

fn hochgestellt(c: char) -> Option<char> {
    Some(match c {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴' => '4',
        '⁵' => '5',
        '⁶' => '6',
        '⁷' => '7',
        '⁸' => '8',
        '⁹' => '9',
        '⁻' => '-',
        _ => return None,
    })
}

impl Leser {
    fn jetzt(&self) -> Option<char> {
        self.zeichen.get(self.stelle).copied()
    }

    fn leerraum(&mut self) {
        while self.jetzt().is_some_and(char::is_whitespace) {
            self.stelle += 1;
        }
    }

    fn produkt(&mut self, tiefe: usize) -> Result<Einheit, EinheitFehler> {
        let mut einheit = self.faktor(tiefe)?;
        loop {
            self.leerraum();
            match self.jetzt() {
                Some('*' | '·' | '⋅') => {
                    self.stelle += 1;
                    einheit = einheit.mal(self.faktor(tiefe)?)?;
                }
                Some('/') => {
                    self.stelle += 1;
                    let nenner = self.faktor(tiefe)?.hoch(Bruch::ganz(-1))?;
                    einheit = einheit.mal(nenner)?;
                }
                _ => return Ok(einheit),
            }
        }
    }

    fn faktor(&mut self, tiefe: usize) -> Result<Einheit, EinheitFehler> {
        self.leerraum();
        let basis = match self.jetzt() {
            None => return Err(EinheitFehler::Ende),
            Some('(') => {
                if tiefe >= HOECHSTE_TIEFE {
                    return Err(EinheitFehler::Klammer);
                }
                self.stelle += 1;
                let innen = self.produkt(tiefe + 1)?;
                self.leerraum();
                if self.jetzt() != Some(')') {
                    return Err(EinheitFehler::Klammer);
                }
                self.stelle += 1;
                innen
            }
            Some(c) if c.is_ascii_digit() => {
                let zahl = self.zahl()?;
                if !(zahl.is_finite() && zahl > 0.0) {
                    return Err(EinheitFehler::Zahl);
                }
                Einheit {
                    faktor: zahl,
                    ..Einheit::EINS
                }
            }
            Some(c) if ist_namenszeichen(c) => {
                let start = self.stelle;
                while self.jetzt().is_some_and(ist_namenszeichen) {
                    self.stelle += 1;
                }
                let name: String = self
                    .zeichen
                    .get(start..self.stelle)
                    .unwrap_or_default()
                    .iter()
                    .collect();
                // `mm2` als `mm^2` lesen wäre bequem, aber mehrdeutig; daher Vorschlag.
                if self.jetzt().is_some_and(|c| c.is_ascii_digit()) {
                    let mut voll = name.clone();
                    while let Some(c) = self.jetzt().filter(char::is_ascii_digit) {
                        voll.push(c);
                        self.stelle += 1;
                    }
                    return Err(EinheitFehler::Unbekannt {
                        vorschlag: vorschlag(&voll),
                        name: voll,
                    });
                }
                finde_name(&name).ok_or_else(|| EinheitFehler::Unbekannt {
                    vorschlag: vorschlag(&name),
                    name,
                })?
            }
            Some(c) => return Err(EinheitFehler::Zeichen { zeichen: c }),
        };
        self.leerraum();
        if self.jetzt() == Some('^') {
            self.stelle += 1;
            let exponent = self.exponent()?;
            return basis.hoch(exponent);
        }
        if self.jetzt().and_then(hochgestellt).is_some() {
            let mut text = String::new();
            while let Some(c) = self.jetzt().and_then(hochgestellt) {
                text.push(c);
                self.stelle += 1;
            }
            let exponent = text.parse::<i16>().map_err(|_| EinheitFehler::Exponent)?;
            return basis.hoch(Bruch::ganz(exponent));
        }
        Ok(basis)
    }

    fn zahl(&mut self) -> Result<f64, EinheitFehler> {
        let start = self.stelle;
        while self.jetzt().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.stelle += 1;
        }
        // Zehnerpotenz `1e3`, nur wenn danach eine Ziffer folgt.
        if matches!(self.jetzt(), Some('e' | 'E'))
            && self
                .zeichen
                .get(self.stelle + 1)
                .is_some_and(|c| c.is_ascii_digit() || *c == '-')
        {
            self.stelle += 2;
            while self.jetzt().is_some_and(|c| c.is_ascii_digit()) {
                self.stelle += 1;
            }
        }
        let text: String = self
            .zeichen
            .get(start..self.stelle)
            .unwrap_or_default()
            .iter()
            .collect();
        text.parse::<f64>().map_err(|_| EinheitFehler::Zahl)
    }

    fn exponent(&mut self) -> Result<Bruch, EinheitFehler> {
        self.leerraum();
        let klammer = self.jetzt() == Some('(');
        if klammer {
            self.stelle += 1;
            self.leerraum();
        }
        let minus = self.jetzt() == Some('-');
        if minus {
            self.stelle += 1;
        }
        if !self.jetzt().is_some_and(|c| c.is_ascii_digit()) {
            return Err(EinheitFehler::Exponent);
        }
        let zaehler = self.zahl().map_err(|_| EinheitFehler::Exponent)?;
        let mut wert = Bruch::aus_zahl(zaehler).ok_or(EinheitFehler::Exponent)?;
        if klammer {
            self.leerraum();
            if self.jetzt() == Some('/') {
                self.stelle += 1;
                self.leerraum();
                let nenner = self.zahl().map_err(|_| EinheitFehler::Exponent)?;
                let nenner = Bruch::aus_zahl(nenner)
                    .filter(|b| !b.ist_null())
                    .ok_or(EinheitFehler::Exponent)?;
                wert = wert
                    .mal(
                        Bruch::neu(i64::from(nenner.nenner), i64::from(nenner.zaehler))
                            .ok_or(EinheitFehler::Exponent)?,
                    )
                    .ok_or(EinheitFehler::ZuGross)?;
            }
            self.leerraum();
            if self.jetzt() != Some(')') {
                return Err(EinheitFehler::Klammer);
            }
            self.stelle += 1;
        }
        if minus {
            wert = wert.mal(Bruch::ganz(-1)).ok_or(EinheitFehler::ZuGross)?;
        }
        Ok(wert)
    }
}

// ---------------------------------------------------------------------------------------
// Prüfen und Umrechnen von Formeln
// ---------------------------------------------------------------------------------------

/// Längster Ausschnitt einer Formel in einer Meldung.
const LAENGSTER_AUSSCHNITT: usize = 60;

/// Dimension eines Teilausdrucks beim Prüfen: fest oder frei. Frei ist die Zahl `0` und
/// eine schon in eine Einheit gesetzte Zahl: Sie passt zu jeder Dimension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dim {
    Fest(Dimension),
    Frei,
}

/// Was in einer Formel nicht zusammenpasst. Die Ausdrücke stehen als Text darin, wie im
/// Modell geschrieben und gekürzt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unstimmigkeit {
    /// Zwei Seiten, zwei Summanden oder die Arme von `min`/`max` haben verschiedene
    /// Dimensionen.
    Ungleich {
        /// Was verglichen wird: `Seiten` oder `Summanden`.
        was: Paarart,
        /// Linker Ausdruck.
        links: String,
        /// Seine Dimension.
        links_dim: Dimension,
        /// Rechter Ausdruck.
        rechts: String,
        /// Seine Dimension.
        rechts_dim: Dimension,
    },
    /// Eine Funktion wie `sin`, `exp`, `ln` bekommt ein Argument mit Dimension.
    Argument {
        /// Name der Funktion.
        funktion: &'static str,
        /// Das Argument.
        argument: String,
        /// Seine Dimension.
        dim: Dimension,
    },
    /// Ein Exponent hat eine Dimension.
    ExponentMitDimension {
        /// Der Exponent.
        exponent: String,
        /// Seine Dimension.
        dim: Dimension,
    },
    /// Eine Basis mit Dimension hat einen Exponenten, der keine feste Zahl ist, oder einen,
    /// der kein Bruch mit kleinem Nenner ist.
    ExponentNichtFest {
        /// Die Basis.
        basis: String,
        /// Ihre Dimension.
        dim: Dimension,
        /// Der Exponent.
        exponent: String,
    },
    /// Die Exponenten der Dimension laufen über.
    ZuGross,
}

/// Was in [`Unstimmigkeit::Ungleich`] verglichen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paarart {
    /// Die beiden Seiten einer Gleichung, Ungleichung oder eines Vergleichs.
    Seiten,
    /// Zwei Summanden.
    Summanden,
    /// Die Arme von `min` oder `max`.
    Arme,
}

impl fmt::Display for Unstimmigkeit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ungleich {
                was,
                links,
                links_dim,
                rechts,
                rechts_dim,
            } => {
                let (wort, hinten) = match was {
                    Paarart::Seiten => ("Die Seiten", "auf der rechten Seite"),
                    Paarart::Summanden => ("Die Summanden", "am rechten Summanden"),
                    Paarart::Arme => ("Die Arme von min/max", "am rechten Arm"),
                };
                write!(
                    f,
                    "{wort} haben verschiedene Dimensionen: {links} hat {links_dim}, {rechts} hat {rechts_dim}"
                )?;
                if let Some(fehlt) = links_dim.durch(rechts_dim) {
                    write!(
                        f,
                        ". Ist es eine Näherungsformel, macht sie ein Beiwert mit Einheit {fehlt} {hinten} stimmig; eine Konstante schreibt sich mit Einheit, etwa 9.81[m/s^2]"
                    )?;
                }
                Ok(())
            }
            Self::Argument {
                funktion,
                argument,
                dim,
            } => write!(
                f,
                "{funktion}({argument}): das Argument hat {dim}, braucht aber keine Dimension (Einheit 1, rad oder °)"
            ),
            Self::ExponentMitDimension { exponent, dim } => write!(
                f,
                "der Exponent {exponent} hat {dim}, braucht aber keine Dimension"
            ),
            Self::ExponentNichtFest {
                basis,
                dim,
                exponent,
            } => write!(
                f,
                "{basis} hat {dim}; ihr Exponent {exponent} muss dann eine feste Zahl sein (etwa 2, 0.5 oder 1/3)"
            ),
            Self::ZuGross => write!(f, "die Dimension der Formel ist zu verwickelt"),
        }
    }
}

/// Prüft Formeln gegen die Einheiten ihrer Größen.
pub(crate) struct Pruefer<'a, E: Ebene> {
    /// Einheit einer Größe; `None` für eine Größe ohne lesbare Einheit, deren Dimension
    /// dann nicht geprüft wird.
    pub(crate) einheit: &'a dyn Fn(GroesseId<E>) -> Option<Einheit>,
    /// Name einer Größe für Meldungen.
    pub(crate) name: &'a dyn Fn(GroesseId<E>) -> Option<&'a str>,
}

/// Steht da eine Größe allein?
fn allein_groesse<E: Ebene>(a: &Ausdruck<E>) -> Option<GroesseId<E>> {
    match a {
        Ausdruck::Groesse(g) => Some(*g),
        _ => None,
    }
}

/// Steht da eine Zahl allein (auch mit Minus)?
fn allein_zahl<E: Ebene>(a: &Ausdruck<E>) -> bool {
    match a {
        Ausdruck::Zahl(_) => true,
        Ausdruck::Neg(innen) => matches!(**innen, Ausdruck::Zahl(_)),
        _ => false,
    }
}

impl<E: Ebene> Pruefer<'_, E> {
    fn text(&self, a: &Ausdruck<E>) -> String {
        let name = |g| (self.name)(g);
        let voll = a.schreibe(&name).to_string();
        if voll.chars().count() <= LAENGSTER_AUSSCHNITT {
            voll
        } else {
            let mut kurz: String = voll.chars().take(LAENGSTER_AUSSCHNITT - 1).collect();
            kurz.push('…');
            kurz
        }
    }

    /// Prüft `links ~ rechts` (Gleichung, Ungleichung, Vergleich) und setzt eine Zahl, die
    /// allein einer Größe allein gegenübersteht, in deren Einheit.
    ///
    /// # Errors
    /// [`Unstimmigkeit`] mit dem ersten Teil, der nicht passt.
    pub(crate) fn beziehung(
        &self,
        links: &mut Ausdruck<E>,
        rechts: &mut Ausdruck<E>,
    ) -> Result<(), Unstimmigkeit> {
        let setze = |zahl: &mut Ausdruck<E>, g: GroesseId<E>| {
            if let Some(e) = (self.einheit)(g) {
                let alt = std::mem::replace(zahl, Ausdruck::Zahl(0.0));
                *zahl = umgerechnet(alt, e.faktor, e.versatz);
            }
        };
        if let Some(g) = allein_groesse(links)
            && allein_zahl(rechts)
        {
            setze(rechts, g);
            return Ok(());
        }
        if let Some(g) = allein_groesse(rechts)
            && allein_zahl(links)
        {
            setze(links, g);
            return Ok(());
        }
        let l = self.dim(links)?;
        let r = self.dim(rechts)?;
        self.vereint(Paarart::Seiten, (links, l), (rechts, r))
            .map(|_| ())
    }

    fn vereint(
        &self,
        was: Paarart,
        (a, da): (&Ausdruck<E>, Dim),
        (b, db): (&Ausdruck<E>, Dim),
    ) -> Result<Dim, Unstimmigkeit> {
        match (da, db) {
            (Dim::Frei, d) | (d, Dim::Frei) => Ok(d),
            (Dim::Fest(x), Dim::Fest(y)) if x == y => Ok(da),
            (Dim::Fest(x), Dim::Fest(y)) => Err(Unstimmigkeit::Ungleich {
                was,
                links: self.text(a),
                links_dim: x,
                rechts: self.text(b),
                rechts_dim: y,
            }),
        }
    }

    fn dim(&self, ausdruck: &Ausdruck<E>) -> Result<Dim, Unstimmigkeit> {
        let eins = Dim::Fest(Dimension::EINS);
        Ok(match ausdruck {
            Ausdruck::Zahl(x) if *x == 0.0 => Dim::Frei,
            Ausdruck::Zahl(_) | Ausdruck::Pi => eins,
            Ausdruck::ZahlMitEinheit { einheit, .. } => {
                lies(einheit).map_or(Dim::Frei, |e| Dim::Fest(e.dimension))
            }
            Ausdruck::Groesse(g) => {
                (self.einheit)(*g).map_or(Dim::Frei, |e| Dim::Fest(e.dimension))
            }
            Ausdruck::Umgerechnet { innen, .. } => match **innen {
                Ausdruck::Zahl(_) => Dim::Frei,
                _ => self.dim(innen)?,
            },
            Ausdruck::Neg(x) => self.dim(x)?,
            Ausdruck::Add(x, y) | Ausdruck::Sub(x, y) => {
                self.vereint(Paarart::Summanden, (x, self.dim(x)?), (y, self.dim(y)?))?
            }
            Ausdruck::Extrem(_, x, y) => {
                self.vereint(Paarart::Arme, (x, self.dim(x)?), (y, self.dim(y)?))?
            }
            Ausdruck::Zweig {
                links,
                rechts,
                dann,
                sonst,
            } => {
                self.vereint(
                    Paarart::Seiten,
                    (links, self.dim(links)?),
                    (rechts, self.dim(rechts)?),
                )?;
                self.vereint(
                    Paarart::Arme,
                    (dann, self.dim(dann)?),
                    (sonst, self.dim(sonst)?),
                )?
            }
            Ausdruck::Mul(x, y) => match (self.dim(x)?, self.dim(y)?) {
                (Dim::Frei, _) | (_, Dim::Frei) => Dim::Frei,
                (Dim::Fest(p), Dim::Fest(q)) => Dim::Fest(p.mal(&q).ok_or(Unstimmigkeit::ZuGross)?),
            },
            Ausdruck::Div(x, y) => match (self.dim(x)?, self.dim(y)?) {
                (Dim::Frei, _) => Dim::Frei,
                (d, Dim::Frei) => d,
                (Dim::Fest(p), Dim::Fest(q)) => {
                    Dim::Fest(p.durch(&q).ok_or(Unstimmigkeit::ZuGross)?)
                }
            },
            Ausdruck::Pot(x, y) => {
                if let Dim::Fest(d) = self.dim(y)?
                    && !d.ist_eins()
                {
                    return Err(Unstimmigkeit::ExponentMitDimension {
                        exponent: self.text(y),
                        dim: d,
                    });
                }
                match self.dim(x)? {
                    Dim::Frei => Dim::Frei,
                    Dim::Fest(d) if d.ist_eins() => eins,
                    Dim::Fest(d) => {
                        let fest = y.wert(&|_| None).and_then(Bruch::aus_zahl);
                        let Some(exponent) = fest else {
                            return Err(Unstimmigkeit::ExponentNichtFest {
                                basis: self.text(x),
                                dim: d,
                                exponent: self.text(y),
                            });
                        };
                        Dim::Fest(d.hoch(exponent).ok_or(Unstimmigkeit::ZuGross)?)
                    }
                }
            }
            Ausdruck::Fkt(f, x) => match (f, self.dim(x)?) {
                (_, Dim::Frei) => Dim::Frei,
                (Funktion::Abs, d) => d,
                (Funktion::Sqrt, Dim::Fest(d)) => Dim::Fest(
                    d.hoch(Bruch::neu(1, 2).ok_or(Unstimmigkeit::ZuGross)?)
                        .ok_or(Unstimmigkeit::ZuGross)?,
                ),
                (_, Dim::Fest(d)) if d.ist_eins() => eins,
                (funktion, Dim::Fest(d)) => {
                    return Err(Unstimmigkeit::Argument {
                        funktion: funktion.name(),
                        argument: self.text(x),
                        dim: d,
                    });
                }
            },
        })
    }
}

/// Setzt jede Größe in `a` in SI um: `einheit` gibt ihre Einheit. Schon umgerechnete
/// Größen bekommen die Umrechnung ihrer jetzigen Einheit (nach dem Gleichsetzen in einem
/// Teil die von außen); eine in eine Einheit gesetzte Zahl bleibt, wie sie ist.
pub(crate) fn in_si<E: Ebene>(
    a: &mut Ausdruck<E>,
    einheit: &dyn Fn(GroesseId<E>) -> Option<Einheit>,
) {
    let groesse = match a {
        Ausdruck::Groesse(g) => Some(*g),
        Ausdruck::Umgerechnet { innen, .. } => match **innen {
            Ausdruck::Groesse(g) => Some(g),
            _ => None,
        },
        _ => None,
    };
    if let Some(g) = groesse {
        let e = einheit(g).unwrap_or(Einheit::EINS);
        *a = umgerechnet(Ausdruck::Groesse(g), e.faktor, e.versatz);
        return;
    }
    match a {
        Ausdruck::Zahl(_)
        | Ausdruck::ZahlMitEinheit { .. }
        | Ausdruck::Pi
        | Ausdruck::Groesse(_) => {}
        Ausdruck::Umgerechnet { innen: x, .. } | Ausdruck::Neg(x) | Ausdruck::Fkt(_, x) => {
            in_si(x, einheit);
        }
        Ausdruck::Add(x, y)
        | Ausdruck::Sub(x, y)
        | Ausdruck::Mul(x, y)
        | Ausdruck::Div(x, y)
        | Ausdruck::Pot(x, y)
        | Ausdruck::Extrem(_, x, y) => {
            in_si(x, einheit);
            in_si(y, einheit);
        }
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => {
            for t in [links, rechts, dann, sonst] {
                in_si(t, einheit);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nah(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
    }

    #[test]
    fn liest_uebliche_einheiten() {
        let mm = lies("mm").unwrap();
        assert_eq!(mm.dimension(), D_LAENGE);
        assert!(nah(mm.faktor(), 1e-3));
        let mpa = lies("MPa").unwrap();
        let n_mm2 = lies("N/mm^2").unwrap();
        assert_eq!(mpa.dimension(), n_mm2.dimension());
        assert!(nah(mpa.faktor(), n_mm2.faktor()));
        assert_eq!(lies("N*m").unwrap().dimension(), D_ENERGIE);
        assert_eq!(lies("Nm").unwrap().dimension(), D_ENERGIE);
        assert!(nah(lies("1/min").unwrap().faktor(), 1.0 / 60.0));
        assert!(nah(lies("kg").unwrap().faktor(), 1.0));
        assert_eq!(
            lies("kg/m^3").unwrap().dimension(),
            Dimension::basis(1, -3, 0, 0, 0, 0, 0)
        );
        assert_eq!(lies("m²").unwrap(), lies("m^2").unwrap());
        assert_eq!(lies("s⁻¹").unwrap(), lies("1/s").unwrap());
        assert!(nah(lies("bar*min/l").unwrap().faktor(), 1e5 * 60.0 / 1e-3));
        assert_eq!(lies("mV/V").unwrap().dimension(), D_EINS);
        assert!(nah(lies("mV/V").unwrap().faktor(), 1e-3));
        assert_eq!(lies("kg/(m*s^2)").unwrap().dimension(), D_DRUCK);
        let wurzel = lies("MPa^0.5").unwrap();
        assert_eq!(wurzel, lies("MPa^(1/2)").unwrap());
        assert!(nah(wurzel.faktor(), 1e3));
        assert!(nah(
            lies("°").unwrap().faktor(),
            std::f64::consts::PI / 180.0
        ));
        assert!(nah(lies("°C").unwrap().in_si(20.0), 293.15));
        assert_eq!(lies("1").unwrap(), Einheit::EINS);
    }

    #[test]
    fn meldet_unbekanntes_mit_vorschlag() {
        let vorschlag_zu = |text: &str| match lies(text) {
            Err(EinheitFehler::Unbekannt { vorschlag, .. }) => vorschlag,
            anders => panic!("{text}: {anders:?}"),
        };
        assert_eq!(vorschlag_zu("N/mm2").as_deref(), Some("mm^2"));
        assert_eq!(vorschlag_zu("Mpa").as_deref(), Some("MPa"));
        assert_eq!(vorschlag_zu("KN").as_deref(), Some("kN"));
        assert_eq!(vorschlag_zu("rpm").as_deref(), Some("1/min"));
        assert_eq!(vorschlag_zu("Fass"), None);
        assert_eq!(lies("°C/s"), Err(EinheitFehler::VersatzNichtAllein));
        assert_eq!(lies("m^x"), Err(EinheitFehler::Exponent));
        assert_eq!(lies("(m"), Err(EinheitFehler::Klammer));
        assert_eq!(lies(""), Err(EinheitFehler::Leer));
    }

    #[test]
    fn schreibt_dimensionen() {
        assert_eq!(lies("N").unwrap().dimension().to_string(), "N");
        assert_eq!(lies("MPa").unwrap().dimension().to_string(), "Pa");
        assert_eq!(lies("m/s").unwrap().dimension().to_string(), "m/s");
        assert_eq!(lies("1/s").unwrap().dimension().to_string(), "1/s");
        assert_eq!(lies("m^4").unwrap().dimension().to_string(), "m^4");
        assert_eq!(lies("MPa^0.5").unwrap().dimension().to_string(), "Pa^(1/2)");
        assert_eq!(lies("%").unwrap().dimension().to_string(), "1");
    }

    #[test]
    fn bruch_aus_zahl() {
        assert_eq!(Bruch::aus_zahl(0.5), Bruch::neu(1, 2));
        assert_eq!(Bruch::aus_zahl(-1.0 / 3.0), Bruch::neu(-1, 3));
        assert_eq!(Bruch::aus_zahl(2.0), Some(Bruch::ganz(2)));
        assert_eq!(Bruch::aus_zahl(0.123_456), None);
    }

    #[test]
    fn umrechnung_zwischen_einheiten() {
        let mm = lies("mm").unwrap();
        let m = lies("m").unwrap();
        let u = mm.nach(&m).unwrap();
        assert!(nah(u.wert(3.0), 0.003));
        assert!(lies("N").unwrap().nach(&m).is_none());
        let c = lies("°C").unwrap();
        let k = lies("K").unwrap();
        assert!(nah(c.nach(&k).unwrap().wert(20.0), 293.15));
    }
}
