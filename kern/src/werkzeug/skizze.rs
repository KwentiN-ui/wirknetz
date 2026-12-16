//! Das Werkzeug `sketch`: eine ebene Skizze aus Punkten, Strecken, Bögen und Kreisen
//! (Konzept `konzept_dgl.md`, Abschnitt 4).
//!
//! ```text
//! sketch Profil [mm] "Rechteckrohr"
//!     point A 0, 0
//!     point B 60, 0
//!     point M 30, 20
//!     point R 40, 20
//!     line A B
//!     construction circle M R
//! end
//! ```
//!
//! - `point P x, y`: ein Punkt mit seiner Zeichenlage in der Einheit der Skizze. Die Zahlen
//!   sind keine Bedingung, nur der Startwert der Koordinaten `Profil.P.x` und `Profil.P.y`
//!   (Größen mit Vorzeichen). `x` zeigt nach rechts, `y` nach oben.
//! - `line P Q`: Strecke von `P` nach `Q`.
//! - `arc M P Q`: Kreisbogen um `M` von `P` nach `Q` gegen den Uhrzeiger. Der Bogen selbst
//!   verlangt `|MQ| = |MP|`.
//! - `circle M P`: Kreis um `M` durch `P` (der Randpunkt trägt den Radius; so sind alle
//!   Unbekannten Punktkoordinaten).
//! - `construction` vor einem Element: Hilfselement, es zählt nicht zur Fläche.

use std::collections::HashMap;
use std::fmt;

use super::bedingung::{self, Bedingung, Bedingungsart, Bedingungsfehler, Bezug, lies_bedingung};
use super::flaeche::{self, Kontur, Konturfehler, Randpunkt, Zahlwerk as _};
use super::{
    Gelesen, Innengroesse, Kopfeinheit, Senke, Werkzeug, WerkzeugFehler, Werkzeugart,
    Werkzeugeintrag, Werkzeugfehler, Werkzeugfreiheit, Werkzeugkopf, Zeilenort,
};
use crate::ausdruck::{Ausdruck, gefaltet, ist_groessenname};
use crate::lesen::{LeseUrsache, erstes_wort};

/// Das Schlüsselwort der Skizze.
pub const SKIZZE: &str = "sketch";

/// Faktor zwischen der größten Koordinate der Zeichnung und der Grenze des Bereichs der
/// Koordinaten: Der Bereich gibt nur den Maßstab, er soll nie greifen.
const BEREICH_JE_AUSDEHNUNG: f64 = 1e3;

/// Nummer eines Punkts in [`Skizze::punkte`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PunktNr(usize);

impl PunktNr {
    /// Die Nummer `i` (Platz in [`Skizze::punkte`]).
    #[must_use]
    pub fn aus(i: usize) -> Self {
        Self(i)
    }

    /// Die Nummer, ab 0.
    #[must_use]
    pub fn nummer(self) -> usize {
        self.0
    }
}

/// Ein Punkt der Skizze.
#[derive(Debug, Clone, PartialEq)]
pub struct Skizzenpunkt {
    /// Name, gefaltet.
    pub name: String,
    /// Zeichenlage `[x, y]` in der Einheit der Skizze.
    pub lage: [f64; 2],
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
}

/// Die Form eines Elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Form {
    /// Strecke von `anfang` nach `ende`.
    Linie {
        /// Anfang.
        anfang: PunktNr,
        /// Ende.
        ende: PunktNr,
    },
    /// Bogen um `mitte` von `anfang` nach `ende` gegen den Uhrzeiger.
    Bogen {
        /// Mittelpunkt.
        mitte: PunktNr,
        /// Anfang.
        anfang: PunktNr,
        /// Ende.
        ende: PunktNr,
    },
    /// Kreis um `mitte` durch `rand`.
    Kreis {
        /// Mittelpunkt.
        mitte: PunktNr,
        /// Ein Punkt auf dem Kreis.
        rand: PunktNr,
    },
}

impl Form {
    /// Das Wort der Zeile.
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::Linie { .. } => "line",
            Self::Bogen { .. } => "arc",
            Self::Kreis { .. } => "circle",
        }
    }

    /// Die Punkte in der Reihenfolge der Zeile.
    #[must_use]
    pub fn punkte(self) -> Vec<PunktNr> {
        match self {
            Self::Linie { anfang, ende } => vec![anfang, ende],
            Self::Bogen {
                mitte,
                anfang,
                ende,
            } => vec![mitte, anfang, ende],
            Self::Kreis { mitte, rand } => vec![mitte, rand],
        }
    }
}

/// Ein Element der Skizze.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skizzenelement {
    /// Seine Form.
    pub form: Form,
    /// Hilfselement: zählt nicht zur Fläche.
    pub konstruktion: bool,
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
}

/// Eine gelesene Skizze.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skizze {
    punkte: Vec<Skizzenpunkt>,
    elemente: Vec<Skizzenelement>,
    bedingungen: Vec<Bedingung>,
    konturen: Vec<Kontur>,
    randpunkte: Vec<Randpunkt>,
    offene: Vec<flaeche::OffeneKette>,
    offene_randpunkte: Vec<Randpunkt>,
}

impl Skizze {
    /// Die Punkte in der Reihenfolge des Texts.
    #[must_use]
    pub fn punkte(&self) -> &[Skizzenpunkt] {
        &self.punkte
    }

    /// Die Elemente in der Reihenfolge des Texts.
    #[must_use]
    pub fn elemente(&self) -> &[Skizzenelement] {
        &self.elemente
    }

    /// Die Randpunkte der Konturen: Ecken und Scheitel.
    pub(crate) fn randpunkte(&self) -> &[Randpunkt] {
        &self.randpunkte
    }

    /// Die Randpunkte der offenen Ketten (Enden, Bogenscheitel).
    pub(crate) fn offene_randpunkte(&self) -> &[Randpunkt] {
        &self.offene_randpunkte
    }

    /// Die Bedingungen in der Reihenfolge des Texts.
    #[must_use]
    pub fn bedingungen(&self) -> &[Bedingung] {
        &self.bedingungen
    }

    /// Ob die Bedingungen eine Verschiebung der ganzen Skizze verbieten (`fix`).
    fn haelt_verschiebung(&self) -> bool {
        self.bedingungen
            .iter()
            .any(|b| b.art == Bedingungsart::Fest)
    }

    /// Ob die Bedingungen eine Drehung der ganzen Skizze verbieten: eine Bedingung zu den
    /// Achsen oder zwei feste Punkte.
    fn haelt_drehung(&self) -> bool {
        let feste = self
            .bedingungen
            .iter()
            .filter(|b| b.art == Bedingungsart::Fest)
            .count();
        feste >= 2 || self.bedingungen.iter().any(|b| b.art.haelt_drehung())
    }

    /// Der Punkt mit dieser Nummer.
    #[must_use]
    pub fn punkt(&self, nr: PunktNr) -> Option<&Skizzenpunkt> {
        self.punkte.get(nr.0)
    }

    /// Die Nummer des Punkts mit diesem Namen.
    #[must_use]
    pub fn punkt_nr(&self, name: &str) -> Option<PunktNr> {
        let name = gefaltet(name.trim());
        self.punkte.iter().position(|p| p.name == name).map(PunktNr)
    }

    /// Endung der Koordinate `x` (`0`) oder `y` (`1`) eines Punkts: `P.x`, `P.y`.
    fn koordinate(&self, nr: PunktNr, achse: Achse) -> Option<String> {
        self.punkt(nr)
            .map(|p| format!("{}.{}", p.name, achse.wort()))
    }

    /// Größte Koordinate der Zeichnung, mindestens 1.
    pub(super) fn ausdehnung(&self) -> f64 {
        self.punkte
            .iter()
            .flat_map(|p| p.lage)
            .map(f64::abs)
            .fold(1.0, f64::max)
    }
}

/// Achse einer Koordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Achse {
    /// Nach rechts.
    X,
    /// Nach oben.
    Y,
}

impl Achse {
    fn wort(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
        }
    }
}

/// Fehler in einer Skizze.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkizzenFehler {
    /// Nach `point` fehlt der Name.
    PunktOhneName,
    /// Der Punktname ist kein gültiger Name.
    PunktnameUngueltig {
        /// Der Name.
        name: String,
    },
    /// Zwei Punkte gleichen Namens.
    PunktDoppelt {
        /// Der Name.
        name: String,
    },
    /// Die Zeichenlage ist nicht `x, y` mit zwei Zahlen.
    LageUnlesbar {
        /// Der Text.
        text: String,
    },
    /// Ein Element nennt einen Punkt, den es nicht gibt.
    PunktUnbekannt {
        /// Der Name.
        name: String,
    },
    /// Ein Element hat zu wenige oder zu viele Punkte.
    PunktzahlFalsch {
        /// Das Wort des Elements.
        wort: &'static str,
        /// So viele braucht es.
        noetig: usize,
        /// So viele stehen da.
        gefunden: usize,
    },
    /// Ein Element nennt denselben Punkt zweimal.
    PunktZweimal {
        /// Der Name.
        name: String,
    },
    /// `construction` ohne Element dahinter.
    KonstruktionOhneElement,
    /// Fehler einer Bedingung.
    Bedingung(Bedingungsfehler),
    /// Eine Kontur ist offen, verzweigt oder kreuzt eine andere.
    Kontur(Konturfehler),
}

impl fmt::Display for SkizzenFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PunktOhneName => schreibe!(
                f,
                "nach point fehlt der Name des Punkts",
                "point needs the name of the point"
            ),
            Self::PunktnameUngueltig { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Punktname (Buchstabe, dann Buchstaben, Ziffern oder _)",
                "\"{name}\" is not a valid point name (a letter, then letters, digits or _)"
            ),
            Self::PunktDoppelt { name } => schreibe!(
                f,
                "der Punkt {name} steht schon in der Skizze",
                "the point {name} already exists in the sketch"
            ),
            Self::LageUnlesbar { text } => schreibe!(
                f,
                "\"{text}\": die Zeichenlage ist x, y mit zwei Zahlen, z. B. 10, 20",
                "\"{text}\": the drawing position is x, y with two numbers, such as 10, 20"
            ),
            Self::PunktUnbekannt { name } => schreibe!(
                f,
                "die Skizze hat keinen Punkt {name}",
                "the sketch has no point {name}"
            ),
            Self::PunktzahlFalsch {
                wort,
                noetig,
                gefunden,
            } => schreibe!(
                f,
                "{wort} braucht {noetig} Punkte, hier stehen {gefunden}",
                "{wort} needs {noetig} points, found {gefunden}"
            ),
            Self::PunktZweimal { name } => schreibe!(
                f,
                "der Punkt {name} steht zweimal im selben Element",
                "the point {name} appears twice in the same element"
            ),
            Self::KonstruktionOhneElement => schreibe!(
                f,
                "nach construction folgt line, arc oder circle",
                "construction is followed by line, arc or circle"
            ),
            Self::Bedingung(fehler) => write!(f, "{fehler}"),
            Self::Kontur(fehler) => write!(f, "{fehler}"),
        }
    }
}

impl std::error::Error for SkizzenFehler {}

impl From<SkizzenFehler> for LeseUrsache {
    fn from(fehler: SkizzenFehler) -> Self {
        Self::Werkzeug(WerkzeugFehler::Skizze(fehler))
    }
}

/// Ein Fehler an einem Stück.
fn fehler(stueck: &str, f: SkizzenFehler) -> Werkzeugfehler<'_> {
    Werkzeugfehler {
        stueck,
        ursache: f.into(),
    }
}

/// Liest `x, y`.
fn lies_lage(text: &str) -> Option<[f64; 2]> {
    let (y, z) = text.split_once(',')?;
    let zahl = |t: &str| t.trim().parse::<f64>().ok().filter(|x| x.is_finite());
    Some([zahl(y)?, zahl(z)?])
}

/// Die Punkte nach dem Wort eines Elements.
fn element_punkte<'a>(
    namen: &HashMap<String, PunktNr>,
    rest: &'a str,
    wort: &'static str,
    noetig: usize,
    alle: &'a str,
) -> Result<Vec<PunktNr>, Werkzeugfehler<'a>> {
    let stuecke: Vec<&str> = rest.split_whitespace().collect();
    if stuecke.len() != noetig {
        return Err(fehler(
            alle,
            SkizzenFehler::PunktzahlFalsch {
                wort,
                noetig,
                gefunden: stuecke.len(),
            },
        ));
    }
    let mut punkte: Vec<PunktNr> = Vec::with_capacity(noetig);
    for stueck in stuecke {
        let nr = namen
            .get(gefaltet(stueck).as_ref())
            .copied()
            .ok_or_else(|| {
                fehler(
                    stueck,
                    SkizzenFehler::PunktUnbekannt {
                        name: stueck.to_owned(),
                    },
                )
            })?;
        if punkte.contains(&nr) {
            return Err(fehler(
                stueck,
                SkizzenFehler::PunktZweimal {
                    name: stueck.to_owned(),
                },
            ));
        }
        punkte.push(nr);
    }
    Ok(punkte)
}

/// Liest die Zeile eines Elements (ohne `construction`).
fn lies_element<'a>(
    namen: &HashMap<String, PunktNr>,
    zeile: &'a str,
) -> Result<Option<Form>, Werkzeugfehler<'a>> {
    let (wort, rest) = erstes_wort(zeile);
    let form = match wort {
        "line" => match element_punkte(namen, rest, "line", 2, zeile)?.as_slice() {
            &[anfang, ende] => Form::Linie { anfang, ende },
            _ => return Ok(None),
        },
        "arc" => match element_punkte(namen, rest, "arc", 3, zeile)?.as_slice() {
            &[mitte, anfang, ende] => Form::Bogen {
                mitte,
                anfang,
                ende,
            },
            _ => return Ok(None),
        },
        "circle" => match element_punkte(namen, rest, "circle", 2, zeile)?.as_slice() {
            &[mitte, rand] => Form::Kreis { mitte, rand },
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    Ok(Some(form))
}

/// Die Wörter der Elemente.
const ELEMENTWOERTER: [&str; 3] = ["line", "arc", "circle"];

impl Werkzeug for Skizze {
    const ART: Werkzeugart = Werkzeugart::Skizze;
    const WORT: &'static str = SKIZZE;
    const ZEILENWOERTER: &'static [&'static str] = &[
        "point",
        "line",
        "arc",
        "circle",
        "construction",
        "fix",
        "coincident",
        "on",
        "horizontal",
        "vertical",
        "parallel",
        "perpendicular",
        "tangent",
        "equal",
        "symmetric",
        "midpoint",
        "distance",
        "distance_x",
        "distance_y",
        "angle",
        "radius",
        "diameter",
    ];
    const ERGEBNISSE: &'static [&'static str] = &flaeche::ERGEBNISSE;
    const EINHEIT: Kopfeinheit = Kopfeinheit::Laenge;

    fn lies<'a>(_kopf: &Werkzeugkopf, zeilen: &[&'a str]) -> Gelesen<'a, Self> {
        let mut skizze = Self::default();
        let mut fehlerliste = Vec::new();
        let mut namen: HashMap<String, PunktNr> = HashMap::new();
        // Erst die Punkte: Elemente dürfen Punkte nennen, die später stehen.
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            if wort != "point" {
                continue;
            }
            let (name, lage) = erstes_wort(rest);
            if name.is_empty() {
                fehlerliste.push(fehler(wort, SkizzenFehler::PunktOhneName));
                continue;
            }
            let gefaltet_name = gefaltet(name).into_owned();
            if !ist_groessenname(&gefaltet_name) {
                fehlerliste.push(fehler(
                    name,
                    SkizzenFehler::PunktnameUngueltig {
                        name: name.to_owned(),
                    },
                ));
                continue;
            }
            // Eine unlesbare Lage ist ein Fehler, der Punkt bleibt bekannt: Elemente, die ihn
            // nennen, melden nichts dazu.
            let lage_zahlen = lies_lage(lage).unwrap_or_else(|| {
                let stueck = if lage.is_empty() { name } else { lage };
                fehlerliste.push(fehler(
                    stueck,
                    SkizzenFehler::LageUnlesbar {
                        text: lage.to_owned(),
                    },
                ));
                [0.0, 0.0]
            });
            if namen.contains_key(&gefaltet_name) {
                fehlerliste.push(fehler(
                    name,
                    SkizzenFehler::PunktDoppelt {
                        name: name.to_owned(),
                    },
                ));
                continue;
            }
            namen.insert(gefaltet_name.clone(), PunktNr(skizze.punkte.len()));
            skizze.punkte.push(Skizzenpunkt {
                name: gefaltet_name,
                lage: lage_zahlen,
                zeile: i,
            });
        }
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            let (konstruktion, element) = match wort {
                "construction" => (true, rest),
                w if ELEMENTWOERTER.contains(&w) => (false, *zeile),
                _ => continue,
            };
            match lies_element(&namen, element) {
                Ok(Some(form)) => skizze.elemente.push(Skizzenelement {
                    form,
                    konstruktion,
                    zeile: i,
                }),
                Ok(None) => {
                    fehlerliste.push(fehler(zeile, SkizzenFehler::KonstruktionOhneElement));
                }
                Err(f) => fehlerliste.push(f),
            }
        }
        // Die Konturen, wenn die Elemente fehlerfrei sind.
        if fehlerliste.is_empty() {
            match flaeche::konturen(&skizze) {
                Ok((konturen, randpunkte, offene)) => {
                    skizze.konturen = konturen;
                    skizze.randpunkte = randpunkte;
                    skizze.offene_randpunkte = flaeche::randpunkte_offener(&skizze, &offene);
                    skizze.offene = offene;
                }
                Err((zeile, f)) => fehlerliste.push(fehler(
                    zeilen.get(zeile).copied().unwrap_or_default(),
                    SkizzenFehler::Kontur(f),
                )),
            }
        }
        // Zuletzt die Bedingungen: Sie nennen Punkte und Elemente.
        for (i, zeile) in zeilen.iter().enumerate() {
            let (wort, rest) = erstes_wort(zeile);
            let Some(art) = Bedingungsart::von(wort) else {
                continue;
            };
            match lies_bedingung(&skizze, art, zeile, rest, i) {
                Ok(b) => skizze.bedingungen.push(b),
                Err(f) => fehlerliste.push(f),
            }
        }
        (skizze, fehlerliste)
    }

    fn innengroessen(&self, kopf: &Werkzeugkopf) -> Vec<Innengroesse> {
        let einheit = kopf.einheit.clone().unwrap_or_else(|| "m".to_owned());
        let grenze = BEREICH_JE_AUSDEHNUNG * self.ausdehnung();
        let mut groessen = Vec::with_capacity(2 * self.punkte.len());
        for punkt in &self.punkte {
            for (achse, start) in [Achse::X, Achse::Y].into_iter().zip(punkt.lage) {
                groessen.push(Innengroesse {
                    endung: format!("{}.{}", punkt.name, achse.wort()),
                    einheit: einheit.clone(),
                    start,
                    bereich: Some((-grenze, grenze)),
                    beschreibung: format!("{} {}", punkt.name, achse.wort()),
                });
            }
        }
        if let Some(w) = flaeche::werte_an_der_zeichnung(self) {
            let punkt = |p: PunktNr| self.punkt(p).map(|p| p.lage);
            let (i1, i2) = flaeche::hauptmomente(w.iy, w.iz, w.iyz);
            let rand = |achse, c: f64| {
                flaeche::randabstand(&self.randpunkte, achse, &c, &punkt).unwrap_or(1.0)
            };
            let starts = [
                w.flaeche,
                w.umfang,
                w.cy,
                w.cz,
                w.iy,
                w.iz,
                w.iyz,
                i1,
                i2,
                w.iy / rand(Achse::Y, w.cz),
                w.iz / rand(Achse::X, w.cy),
            ];
            for (ergebnis, start) in flaeche::ERGEBNISSE.into_iter().zip(starts) {
                let k = flaeche::potenz(ergebnis);
                let einheit = match k {
                    1 => einheit.clone(),
                    k => format!("{einheit}^{k}"),
                };
                let g = grenze.powi(k);
                groessen.push(Innengroesse {
                    endung: ergebnis.to_owned(),
                    einheit,
                    start,
                    bereich: Some((-g, g)),
                    beschreibung: ergebnis.to_owned(),
                });
            }
        }
        groessen
    }

    fn gleichungen(&self, _kopf: &Werkzeugkopf, senke: &mut Senke<'_>) {
        // Der Bogen selbst verlangt gleichen Abstand von Anfang und Ende zur Mitte.
        for element in &self.elemente {
            if let Form::Bogen {
                mitte,
                anfang,
                ende,
            } = element.form
            {
                let (Some(a), Some(e)) = (
                    self.abstand_quadrat(senke, mitte, anfang),
                    self.abstand_quadrat(senke, mitte, ende),
                ) else {
                    continue;
                };
                let ort = Zeilenort {
                    zeile: element.zeile,
                    von: 0,
                    bis: 0,
                };
                senke.gleichung(self.elementname(element), Some(ort), e, a);
            }
        }
        for b in &self.bedingungen {
            let ort = Zeilenort {
                zeile: b.zeile,
                von: 0,
                bis: 0,
            };
            if let Some(paare) = bedingung::gleichungen(self, b, senke) {
                for (links, rechts) in paare {
                    senke.gleichung(b.name.clone(), Some(ort), links, rechts);
                }
            }
        }
        self.feste_lage(senke);
        self.flaechengleichungen(senke);
    }

    fn ast_treu(&self) -> bool {
        true
    }

    fn hinweise(&self, kopf: &Werkzeugkopf) -> Vec<super::Werkzeughinweis> {
        let name = |p: PunktNr| self.punkt(p).map_or_else(String::new, |p| p.name.clone());
        self.offene
            .iter()
            .map(|k| super::Werkzeughinweis {
                zeile: k.zeile,
                wort: name(k.von),
                ursache: crate::bild::Hinweisursache::KonturOffen {
                    werkzeug: kopf.name.clone(),
                    von: name(k.von),
                    bis: name(k.bis),
                },
            })
            .collect()
    }

    fn formelstuecke(zeile: &str) -> Vec<(usize, usize)> {
        let (wort, rest) = erstes_wort(zeile);
        if Bedingungsart::von(wort).is_none() {
            return Vec::new();
        }
        let Some((_, nach)) = rest.split_once('=') else {
            return Vec::new();
        };
        nach.split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| {
                let ort = Zeilenort::von(0, zeile, w);
                (ort.von, ort.bis)
            })
            .collect()
    }
}

impl Skizze {
    /// Legt fest, was nach den Bedingungen von der Lage der ganzen Skizze noch frei ist: die
    /// Verschiebung am ersten Punkt, die Drehung an der Richtung der ersten Strecke (ohne
    /// Strecke an den ersten beiden Punkten). Beides wie gezeichnet.
    fn feste_lage(&self, senke: &mut Senke<'_>) {
        let Some(erster) = self.punkte.first() else {
            return;
        };
        let p0 = PunktNr(0);
        if !self.haelt_verschiebung() {
            for (achse, wert) in [Achse::X, Achse::Y].into_iter().zip(erster.lage) {
                if let Some(k) = self.koord(senke, p0, achse) {
                    senke.gleichung(
                        format!("{} {}", erster.name, achse.wort()),
                        None,
                        k,
                        Ausdruck::Zahl(wert),
                    );
                }
            }
        }
        // Ein Randpunkt, der nur seinen Kreis trägt: Sein Winkel ist keine Freiheit der
        // Geometrie, er bleibt wie gezeichnet.
        let raender = self.nur_randpunkte();
        for &(m, p) in &raender {
            self.richtung_wie_gezeichnet(senke, m, p);
        }
        if self.haelt_drehung() {
            return;
        }
        let strecke = self.elemente.iter().find_map(|e| match e.form {
            Form::Linie { anfang, ende } => Some((anfang, ende)),
            Form::Bogen { .. } | Form::Kreis { .. } => None,
        });
        let Some((a, b)) = strecke.or_else(|| (self.punkte.len() >= 2).then_some((p0, PunktNr(1))))
        else {
            return;
        };
        if raender.contains(&(a, b)) {
            return;
        }
        self.richtung_wie_gezeichnet(senke, a, b);
    }

    /// Die Kreise `M P`, deren Randpunkt `P` nirgends sonst vorkommt (kein anderes Element,
    /// keine Bedingung außer über den Kreis selbst).
    fn nur_randpunkte(&self) -> Vec<(PunktNr, PunktNr)> {
        let mut raender = Vec::new();
        for (i, e) in self.elemente.iter().enumerate() {
            let Form::Kreis { mitte, rand } = e.form else {
                continue;
            };
            let in_element = self
                .elemente
                .iter()
                .enumerate()
                .any(|(j, f)| j != i && f.form.punkte().contains(&rand));
            let in_bedingung = self.bedingungen.iter().any(|b| {
                b.bezuege.iter().any(|z| match *z {
                    Bezug::Punkt(p) => p == rand,
                    Bezug::Gerade(a, b) => a == rand || b == rand,
                    Bezug::Rund { mitte: m, rand: r } => r == rand && m != mitte,
                })
            });
            if !in_element && !in_bedingung && !raender.contains(&(mitte, rand)) {
                raender.push((mitte, rand));
            }
        }
        raender
    }

    /// `(B − A) × Richtung wie gezeichnet = 0`.
    fn richtung_wie_gezeichnet(&self, senke: &mut Senke<'_>, a: PunktNr, b: PunktNr) {
        let (Some(pa), Some(pb)) = (self.punkt(a), self.punkt(b)) else {
            return;
        };
        let richtung = [pb.lage[0] - pa.lage[0], pb.lage[1] - pa.lage[1]];
        let d = |achse| -> Option<Ausdruck> {
            Some(sub(
                self.koord(senke, b, achse)?,
                self.koord(senke, a, achse)?,
            ))
        };
        let (Some(dy), Some(dz)) = (d(Achse::X), d(Achse::Y)) else {
            return;
        };
        // (B - A) × Richtung = 0
        let kreuz = sub(
            Ausdruck::Mul(Box::new(dy), Box::new(Ausdruck::Zahl(richtung[1]))),
            Ausdruck::Mul(Box::new(dz), Box::new(Ausdruck::Zahl(richtung[0]))),
        );
        senke.gleichung(
            format!("{} {}", pa.name, pb.name),
            None,
            kreuz,
            Ausdruck::Zahl(0.0),
        );
    }

    /// Die Punkte, die nach `freiheit` noch beweglich sind.
    #[must_use]
    pub fn freie_punkte(
        &self,
        eintrag: &Werkzeugeintrag,
        freiheit: &Werkzeugfreiheit,
    ) -> Vec<PunktNr> {
        let frei = |i: usize| {
            eintrag
                .groessen
                .get(i)
                .is_some_and(|g| freiheit.freie.contains(g))
        };
        (0..self.punkte.len())
            .filter(|&k| frei(2 * k) || frei(2 * k + 1))
            .map(PunktNr)
            .collect()
    }

    /// Die Elemente (Plätze in [`Skizze::elemente`]), die einen freien Punkt haben.
    #[must_use]
    pub fn freie_elemente(&self, freie: &[PunktNr]) -> Vec<usize> {
        self.elemente
            .iter()
            .enumerate()
            .filter(|(_, e)| e.form.punkte().iter().any(|p| freie.contains(p)))
            .map(|(i, _)| i)
            .collect()
    }

    /// Die Bedingungen (Plätze in [`Skizze::bedingungen`]), die nach `freiheit` von
    /// früheren abhängen: überbestimmt.
    #[must_use]
    pub fn ueberbestimmte(
        &self,
        eintrag: &Werkzeugeintrag,
        freiheit: &Werkzeugfreiheit,
    ) -> Vec<usize> {
        let zeilen = eintrag.abhaengige_zeilen(freiheit);
        self.bedingungen
            .iter()
            .enumerate()
            .filter(|(_, b)| zeilen.contains(&b.zeile))
            .map(|(i, _)| i)
            .collect()
    }

    /// Die offenen Ketten: Sie zählen nicht zur Fläche ([`flaeche::konturen`]).
    #[must_use]
    pub fn offene_ketten(&self) -> &[flaeche::OffeneKette] {
        &self.offene
    }

    /// Die Konturen der Fläche ([`flaeche`]), leer ohne geschlossene Kontur.
    #[must_use]
    pub fn konturen(&self) -> &[Kontur] {
        &self.konturen
    }

    /// Die Gleichungen der Querschnittswerte, wenn die Skizze Fläche hat.
    fn flaechengleichungen(&self, senke: &mut Senke<'_>) {
        if self.konturen.is_empty() {
            return;
        }
        let punkt = |p: PunktNr| -> Option<[Ausdruck; 2]> {
            Some([
                self.koord(senke, p, Achse::X)?,
                self.koord(senke, p, Achse::Y)?,
            ])
        };
        let Some((i, umfang)) = flaeche::integrale(&self.konturen, &punkt) else {
            return;
        };
        let q = |n: &str| senke.innen(n);
        let (
            Some(area),
            Some(perimeter),
            Some(cy),
            Some(cz),
            Some(iy),
            Some(iz),
            Some(iyz),
            Some(i1),
            Some(i2),
            Some(wy),
            Some(wz),
        ) = (
            q("area"),
            q("perimeter"),
            q("centroid_x"),
            q("centroid_y"),
            q("inertia_x"),
            q("inertia_y"),
            q("inertia_xy"),
            q("inertia_1"),
            q("inertia_2"),
            q("section_modulus_x"),
            q("section_modulus_y"),
        )
        else {
            return;
        };
        let rand_z = flaeche::randabstand(&self.randpunkte, Achse::Y, &cz, &punkt);
        let rand_y = flaeche::randabstand(&self.randpunkte, Achse::X, &cy, &punkt);
        let (h1, h2) = flaeche::hauptmomente(iy.clone(), iz.clone(), iyz.clone());
        let mut gleichungen = vec![
            ("area", area.clone(), i.a),
            ("perimeter", perimeter, umfang),
            ("centroid_x", cy.clone(), i.sy.durch(area.clone())),
            ("centroid_y", cz.clone(), i.sz.durch(area.clone())),
            (
                "inertia_x",
                iy.clone(),
                i.izz.minus(area.clone().mal(cz.clone().quadrat())),
            ),
            (
                "inertia_y",
                iz.clone(),
                i.iyy.minus(area.clone().mal(cy.clone().quadrat())),
            ),
            ("inertia_xy", iyz, i.iyz.minus(area.mal(cy).mal(cz))),
            ("inertia_1", i1, h1),
            ("inertia_2", i2, h2),
        ];
        if let (Some(ez), Some(ey)) = (rand_z, rand_y) {
            gleichungen.push(("section_modulus_x", wy, iy.durch(ez)));
            gleichungen.push(("section_modulus_y", wz, iz.durch(ey)));
        }
        for (name, links, rechts) in gleichungen {
            senke.gleichung(name.to_owned(), None, links, rechts);
        }
    }

    /// Die Koordinate eines Punkts als Formel.
    pub(crate) fn koord(&self, senke: &Senke<'_>, nr: PunktNr, achse: Achse) -> Option<Ausdruck> {
        senke.innen(&self.koordinate(nr, achse)?)
    }

    /// `(Q.x - P.x)^2 + (Q.y - P.y)^2`.
    fn abstand_quadrat(&self, senke: &Senke<'_>, p: PunktNr, q: PunktNr) -> Option<Ausdruck> {
        let d = |achse| -> Option<Ausdruck> {
            Some(quadrat(sub(
                self.koord(senke, q, achse)?,
                self.koord(senke, p, achse)?,
            )))
        };
        Some(add(d(Achse::X)?, d(Achse::Y)?))
    }

    /// Name eines Elements wie in seiner Zeile: `line A B`.
    pub(crate) fn elementname(&self, element: &Skizzenelement) -> String {
        let mut name = element.form.wort().to_owned();
        for nr in element.form.punkte() {
            name.push(' ');
            name.push_str(self.punkt(nr).map_or("?", |p| p.name.as_str()));
        }
        name
    }
}

pub(crate) fn add(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    Ausdruck::Add(Box::new(a), Box::new(b))
}

pub(crate) fn sub(a: Ausdruck, b: Ausdruck) -> Ausdruck {
    Ausdruck::Sub(Box::new(a), Box::new(b))
}

pub(crate) fn quadrat(a: Ausdruck) -> Ausdruck {
    Ausdruck::Pot(Box::new(a), Box::new(Ausdruck::Zahl(2.0)))
}
