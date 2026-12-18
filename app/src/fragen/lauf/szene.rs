//! Das Bild „Verlauf über x“ als reine Daten: alle Verläufe einer Laufgröße untereinander
//! über einer gemeinsamen Achse (wie Schnittgrößenverläufe), darüber die Bedingungen an
//! Stellen, darunter die Nachweise für alle Stellen. Pfade und Lagen in Pixeln; die Ansicht
//! setzt sie nur in SVG um. Das Fadenkreuz rechnet [`Laufszene::kreuz`].

use std::fmt::Write as _;

use protokoll::{
    Bandkurve, Bandnachweis, Geisterbild, GroesseName, Laufbedingung, Laufbewertung, Laufbild,
    Laufkurve, Laufmarke, Markenart, Verzeichnis,
};

use crate::diagramm::{Groessentitel, achsen, groessentitel, titelzeilen};
use crate::format::{anzahl_f64, mit_einheit};

/// Rand links für die Beschriftung der Streifen.
pub const LINKS: f64 = 150.0;
/// Platz der Skala links vom Streifen.
pub const SKALA: f64 = 44.0;
/// Rand rechts.
pub const RECHTS: f64 = 64.0;
/// Höhe eines Streifens.
pub const STREIFEN: f64 = 92.0;
/// Abstand zwischen zwei Streifen.
const LUECKE: f64 = 14.0;
/// Höhe der schematischen Linie oben.
pub const SCHEMA: f64 = 66.0;
/// Höhe der Achse unten.
pub const ACHSE: f64 = 40.0;
/// Höhe des Streifens mit der Skizze über den Kurven.
pub const SKIZZE: f64 = 84.0;
/// Höhe des Streifens mit einer Skizze um einen Punkt (Winkel als Laufgröße).
pub const SKIZZE_POLAR: f64 = 170.0;
/// Höhe des eingeklappten Skizzenstreifens (nur die Kopfzeile).
pub const SKIZZE_ZU: f64 = 18.0;
/// Schmalste Breite des Bilds.
pub const BREITE_MIN: f64 = 420.0;

/// Einheit einer Größe aus dem Verzeichnis.
pub fn einheit<'v>(v: &'v Verzeichnis, n: &GroesseName) -> &'v str {
    v.groesse(n).map_or("", |g| g.einheit.as_str())
}

/// Beschreibung einer Größe, leer ohne.
#[must_use]
pub fn beschreibung<'v>(v: &'v Verzeichnis, n: &GroesseName) -> &'v str {
    v.groesse(n).map_or("", |g| g.beschreibung.as_str())
}

/// Beschreibung vor dem Zeichen: „Durchbiegung w“, ohne Beschreibung nur „w“.
#[must_use]
pub fn benannt(v: &Verzeichnis, n: &GroesseName) -> String {
    match v.groesse(n).map(|g| g.beschreibung.as_str()) {
        Some(b) if !b.is_empty() => format!("{b} {n}"),
        _ => n.to_string(),
    }
}

fn wert(v: &Verzeichnis, n: &GroesseName, x: f64) -> String {
    mit_einheit(x, einheit(v, n), 4)
}

/// SVG-Pfad einer Kurve; Lücken (`NaN`) unterbrechen ihn, an doppelten Stellen fällt er
/// senkrecht.
#[must_use]
pub fn pfad(x: &[f64], y: &[f64], px: impl Fn(f64) -> f64, py: impl Fn(f64) -> f64) -> String {
    let mut d = String::new();
    let mut neu = true;
    for (xi, yi) in x.iter().zip(y) {
        if !yi.is_finite() {
            neu = true;
            continue;
        }
        let befehl = if neu { 'M' } else { 'L' };
        let _ = write!(d, "{befehl}{:.1},{:.1} ", px(*xi), py(*yi));
        neu = false;
    }
    d
}

/// Kleinster und größter Wert über mehreren Reihen, immer mit der Null; Luft nur auf der
/// Seite, auf der der Verlauf von der Null weg reicht.
#[must_use]
pub fn spanne<'a>(reihen: impl Iterator<Item = &'a [f64]>) -> (f64, f64) {
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for r in reihen {
        for v in r.iter().filter(|v| v.is_finite()) {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if hi - lo <= f64::EPSILON * hi.abs().max(lo.abs()).max(1e-300) {
        let m = hi.abs().max(lo.abs()).max(1.0);
        return (lo - m, hi + m);
    }
    let luft = 0.08 * (hi - lo);
    (
        if lo < 0.0 { lo - luft } else { lo },
        if hi > 0.0 { hi + luft } else { hi },
    )
}

/// Einheit mit Vorsatz passend zum größten Betrag (`m` → `mm`) und der Faktor dazu.
#[must_use]
pub fn mit_vorsatz(einheit: &str, groesst: f64) -> (f64, String) {
    if !crate::format::MIT_VORSATZ.contains(&einheit)
        || !groesst.is_finite()
        || groesst == 0.0
        || (0.1..1e4).contains(&groesst)
    {
        return (1.0, einheit.to_owned());
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Zehnerpotenz eines endlichen Werts, klein"
    )]
    let hoch = ((groesst.log10() / 3.0).floor() as i32 * 3).clamp(-12, 12);
    let vorsatz = match hoch {
        -12 => "p",
        -9 => "n",
        -6 => "µ",
        -3 => "m",
        3 => "k",
        6 => "M",
        9 => "G",
        12 => "T",
        _ => return (1.0, einheit.to_owned()),
    };
    (10f64.powi(-hoch), format!("{vorsatz}{einheit}"))
}

/// Wert einer Reihe an der Stelle `x` (linear; an einer doppelten Stelle der linke Wert).
#[must_use]
pub fn an_stelle(xs: &[f64], ys: &[f64], x: f64) -> Option<f64> {
    let i = xs.partition_point(|v| *v < x);
    if i == 0 {
        return ys.first().copied().filter(|v| v.is_finite());
    }
    if i >= xs.len() {
        return ys.last().copied().filter(|v| v.is_finite());
    }
    let (x0, x1, y0, y1) = (*xs.get(i - 1)?, *xs.get(i)?, *ys.get(i - 1)?, *ys.get(i)?);
    let y = if x1 > x0 {
        y0 + (y1 - y0) * (x - x0) / (x1 - x0)
    } else {
        y0
    };
    y.is_finite().then_some(y)
}

/// Sprung einer Reihe an einer doppelten Stelle: rechts minus links.
fn sprung(xs: &[f64], ys: &[f64], x: f64) -> Option<f64> {
    let i = xs.windows(2).position(|w| match w {
        [a, b] => a.to_bits() == b.to_bits() && (a - x).abs() <= 1e-9 * x.abs().max(1.0),
        _ => false,
    })?;
    Some(ys.get(i + 1)? - ys.get(i)?)
}

/// Werte mit Einheit in einer Formel: `0[1/s]` wird `0`, `20[kN]` wird `20 kN`.
#[must_use]
pub fn einheiten_schoen(formel: &str) -> String {
    let mut aus = String::with_capacity(formel.len());
    let mut rest = formel;
    while let Some(auf) = rest.find('[') {
        let (vor, nach) = rest.split_at(auf);
        let Some(zu) = nach.find(']') else {
            break;
        };
        let einheit = nach.get(1..zu).unwrap_or_default();
        let zahl_anfang = vor
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
            .last()
            .map_or(vor.len(), |(i, _)| i);
        let zahl = vor.get(zahl_anfang..).unwrap_or_default();
        aus.push_str(vor);
        match zahl.parse::<f64>() {
            Ok(0.0) => {}
            Ok(_) => {
                aus.push(' ');
                aus.push_str(&crate::format::einheit_schoen(einheit));
            }
            Err(_) => aus.push_str(nach.get(..=zu).unwrap_or_default()),
        }
        rest = nach.get(zu + 1..).unwrap_or_default();
    }
    aus.push_str(rest);
    aus
}

/// Was neben dem Bild selbst dazukommt.
#[derive(Debug, Clone, Copy, Default)]
pub struct Beiwerk<'a> {
    /// Die Kurven beim Beginn der Geste (blass).
    pub alt: Option<&'a Laufbild>,
    /// Geisterkurven ±10 % der überfahrenen bekannten Größe.
    pub geist: Option<&'a Geisterbild>,
    /// Bänder der Verläufe.
    pub band_kurven: &'a [Bandkurve],
    /// Bänder der Nachweise.
    pub band_nachweise: &'a [Bandnachweis],
    /// Stationäre Werte der Verläufe über der Zeit (blasse waagerechte Linie).
    pub stationaer: &'a [(GroesseName, f64)],
    /// Die Skizzenstreifen sind eingeklappt.
    pub skizze_zu: bool,
    /// Der gezoomte Ausschnitt der x-Achse (von, bis); `None` zeigt den ganzen Bereich.
    pub sicht: Option<(f64, f64)>,
    /// Gezoomte y-Skalen einzelner Streifen: (Nummer des Streifens von oben, (unten, oben)).
    pub y_sichten: &'a [(usize, (f64, f64))],
}

/// Ein Band (Stellen, unten, oben; skaliert wie der Streifen).
#[derive(Debug, Clone, PartialEq)]
struct Band {
    x: Vec<f64>,
    unten: Vec<f64>,
    oben: Vec<f64>,
}

/// Geisterkurven ±10 % (Stellen und Werte je Seite).
type Geist = [(Vec<f64>, Vec<f64>); 2];

fn geist_aus(x: &[f64], werte: &[f64], dx: &[f64], dwerte: &[f64], faktor: f64) -> Option<Geist> {
    if dx.len() != x.len() || dwerte.len() != werte.len() {
        return None;
    }
    let seite = |vz: f64| {
        let xs = x.iter().zip(dx).map(|(x, d)| x + vz * d).collect();
        let ys = werte
            .iter()
            .zip(dwerte)
            .map(|(w, d)| (w + vz * d) * faktor)
            .collect();
        (xs, ys)
    };
    Some([seite(1.0), seite(-1.0)])
}

/// Daten eines Streifens vor dem Zeichnen.
#[derive(Debug, Clone)]
struct Reihe {
    /// Beschreibung (leer ohne) und Zeichen bzw. Name des Nachweises.
    beschreibung: String,
    titel: String,
    einheit: String,
    werte: Vec<f64>,
    alt: Option<Vec<f64>>,
    geister: Option<Geist>,
    band: Option<Band>,
    gesucht: bool,
    grenze: Option<f64>,
    feld: Option<GroesseName>,
    stelle: Option<f64>,
    /// Stationärer Wert (skaliert wie die Kurve).
    stationaer: Option<f64>,
    /// Die Stellen der Kurve.
    x: Vec<f64>,
    /// Der gezoomte Ausschnitt der x-Achse: die Skala richtet sich nur nach dem, was darin
    /// zu sehen ist.
    fenster: Option<(f64, f64)>,
}

/// Die Werte `w` an den Stellen `x`, die im Ausschnitt `f` zu sehen sind (samt den Werten
/// an den Rändern); ohne Ausschnitt alle.
fn im_fenster(stellen: &[f64], werte: &[f64], ausschnitt: Option<(f64, f64)>) -> Vec<f64> {
    let Some((von, bis)) = ausschnitt else {
        return werte.to_vec();
    };
    let mut aus: Vec<f64> = stellen
        .iter()
        .zip(werte)
        .filter(|(x, _)| **x >= von && **x <= bis)
        .map(|(_, w)| *w)
        .collect();
    aus.extend(an_stelle(stellen, werte, von));
    aus.extend(an_stelle(stellen, werte, bis));
    aus
}

impl Reihe {
    /// Skala: Kurve, Kurve vor der Geste, Grenze und Band (Geister nicht: die Skala springt
    /// nicht beim Überfahren). Geht das Band eines Nachweises über die Grenze, Luft darüber.
    fn spanne(&self) -> (f64, f64) {
        let f = self.fenster;
        let kurve = im_fenster(&self.x, &self.werte, f);
        let alt = self.alt.as_deref().map(|a| im_fenster(&self.x, a, f));
        let band = self
            .band
            .as_ref()
            .map(|b| (im_fenster(&b.x, &b.unten, f), im_fenster(&b.x, &b.oben, f)));
        let (lo, hi) = spanne(
            std::iter::once(kurve.as_slice())
                .chain(alt.as_deref())
                .chain(self.grenze.as_ref().map(std::slice::from_ref))
                .chain(self.stationaer.as_ref().map(std::slice::from_ref))
                .chain(band.iter().flat_map(|(u, o)| [u.as_slice(), o.as_slice()])),
        );
        match (self.grenze, &self.band) {
            (Some(g), Some(b)) if self.einheit == "%" => {
                let groesst = b
                    .oben
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold(g, f64::max);
                if groesst > g {
                    (lo, hi.max(groesst + 0.25 * (groesst - lo)).max(1.1 * g))
                } else {
                    (lo, hi)
                }
            }
            (Some(g), Some(b)) => {
                let kleinst = b
                    .unten
                    .iter()
                    .copied()
                    .filter(|v| v.is_finite())
                    .fold(g, f64::min);
                if kleinst < g {
                    (lo.min(kleinst - 0.25 * (hi - kleinst)), hi)
                } else {
                    (lo, hi)
                }
            }
            _ => (lo, hi),
        }
    }
}

/// Text an einer Stelle.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// x.
    pub x: f64,
    /// y (Grundlinie).
    pub y: f64,
    /// Inhalt.
    pub inhalt: String,
    /// `start`, `middle` oder `end`.
    pub anker: &'static str,
}

/// Eine Bedingung an einer Stelle auf der schematischen Linie.
#[derive(Debug, Clone, PartialEq)]
pub struct Bedingung {
    /// Lage.
    pub x: f64,
    /// Ein Wert liegt dort fest (gefüllte Marke), sonst nur Ableitungen.
    pub wert_fest: bool,
    /// Die Formeln.
    pub text: Text,
    /// Die Formeln vollständig (Tooltip), auch wenn der Text bei Überlappung fehlt.
    pub voll: String,
    /// Pixelbereich des Texts (für den Vorrang des Fadenkreuzes).
    pub breite: (f64, f64),
}

/// Eine Marke auf einer Kurve (Kennzahl, ungünstigste Stelle, Sprung).
#[derive(Debug, Clone, PartialEq)]
pub struct Marke {
    /// Punkt (fehlt bei einem Sprung).
    pub punkt: Option<(f64, f64)>,
    /// Senkrechte zur Null (bei Orten von Extremen und `first`).
    pub linie: Option<(f64, f64, f64)>,
    /// Beschriftung.
    pub text: Text,
    /// Verletzt (rot).
    pub verletzt: bool,
}

impl Marke {
    /// Die Pixelspalte der Marke.
    #[must_use]
    pub fn x(&self) -> Option<f64> {
        self.punkt.map(|p| p.0).or(self.linie.map(|l| l.0))
    }
}

/// Der Ausschnitt `(von, bis)` nach Verschieben um `dx` Pixel (nach rechts, der Inhalt folgt)
/// im ganzen Bereich `ganz`: Die Breite bleibt, der Ausschnitt bleibt im Bereich.
#[must_use]
pub fn sicht_verschoben(sicht: (f64, f64), innen: f64, dx: f64, ganz: (f64, f64)) -> (f64, f64) {
    let breite = sicht.1 - sicht.0;
    let d = -dx / innen.max(1.0) * breite;
    let von = (sicht.0 + d).clamp(ganz.0, (ganz.1 - breite).max(ganz.0));
    (von, von + breite)
}

/// Der Ausschnitt nach Zoomen um `faktor` (> 1 hinein) um die Stelle `x`, begrenzt auf den
/// ganzen Bereich `ganz`; `None`, wenn nichts mehr zu sehen bleibt (zu klein) oder der ganze
/// Bereich wieder gezeigt wird.
#[must_use]
pub fn sicht_gezoomt(
    sicht: (f64, f64),
    x: f64,
    faktor: f64,
    ganz: (f64, f64),
) -> Option<(f64, f64)> {
    let breite_ganz = ganz.1 - ganz.0;
    if !(faktor.is_finite() && faktor > 0.0 && breite_ganz > 0.0) {
        return None;
    }
    let breite = ((sicht.1 - sicht.0) / faktor).min(breite_ganz);
    if breite >= breite_ganz * (1.0 - 1e-9) {
        return None;
    }
    if breite < breite_ganz * 1e-6 {
        return Some(sicht);
    }
    let anteil = (x - sicht.0) / (sicht.1 - sicht.0);
    let von = (x - anteil * breite).clamp(ganz.0, ganz.1 - breite);
    Some((von, von + breite))
}

/// Die y-Skala `(unten, oben)` eines Streifens nach Zoomen um `faktor` (> 1 hinein) um die
/// Zeile `zeile` (Pixel ab Oberkante des Streifens): Der Wert dort bleibt stehen.
#[must_use]
pub fn y_gezoomt(spanne: (f64, f64), zeile: f64, faktor: f64) -> Option<(f64, f64)> {
    if !(faktor.is_finite() && faktor > 0.0) {
        return None;
    }
    let (lo, hi) = spanne;
    let wert = hi - zeile.clamp(0.0, STREIFEN) / STREIFEN * (hi - lo);
    let neu = (wert - (wert - lo) / faktor, wert + (hi - wert) / faktor);
    // Nicht bis zur Ununterscheidbarkeit hinein.
    let mass = hi.abs().max(lo.abs()).max(1e-300);
    (neu.1 - neu.0 > 1e-9 * mass).then_some(neu)
}

/// Die y-Skala nach Verschieben des Inhalts um `dy` Pixel nach unten.
#[must_use]
pub fn y_verschoben(spanne: (f64, f64), dy: f64) -> (f64, f64) {
    let d = dy / STREIFEN * (spanne.1 - spanne.0);
    (spanne.0 + d, spanne.1 + d)
}

/// Ein Streifen in Pixeln.
#[derive(Debug, Clone, PartialEq)]
pub struct Streifen {
    /// Oberkante.
    pub oben: f64,
    /// Beschriftung links, in Zeilen (Beschreibung bei Platzmangel gekürzt).
    pub titel: Vec<Text>,
    /// Ganze Beschriftung für den Tooltip.
    pub titel_voll: String,
    /// Einheit unter der Beschriftung.
    pub einheit: Option<Text>,
    /// Gitter mit Skala: (y, Text).
    pub skala: Vec<(f64, String)>,
    /// Fläche zur Null.
    pub flaeche: Option<String>,
    /// Nulllinie.
    pub null: Option<f64>,
    /// Grenzlinie mit Wert.
    pub grenze: Option<(f64, String)>,
    /// Band als Fläche.
    pub band: Option<String>,
    /// Teil des Bands jenseits der Grenze: Ausschnitt (y von, bis) und Marke.
    pub jenseits: Option<((f64, f64), Marke)>,
    /// Kurve vor der Geste.
    pub alt: Option<String>,
    /// Stationäre Antwort als waagerechte Linie: y und Beschriftung.
    pub stationaer: Option<(f64, String)>,
    /// Geisterkurven +10 %, −10 %.
    pub geister: Option<(String, String)>,
    /// Die Kurve.
    pub kurve: String,
    /// Gesucht (kräftig).
    pub gesucht: bool,
    /// Marken.
    pub marken: Vec<Marke>,
    /// Die y-Skala (unten, oben), auch wenn gezoomt ist.
    pub spanne: (f64, f64),
}

/// Was das Fadenkreuz an einer Stelle zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct Kreuz {
    /// Die Stelle auf der Achse der Laufgröße.
    pub x: f64,
    /// Lage in Pixeln.
    pub px: f64,
    /// Die Stelle in Worten.
    pub stelle: String,
    /// Je Streifen Punkt (y in Pixeln) und Wert.
    pub werte: Vec<(f64, String)>,
}

/// Das ganze Bild einer Laufgröße.
#[derive(Debug, Clone, PartialEq)]
pub struct Laufszene {
    /// Breite.
    pub breite: f64,
    /// Höhe.
    pub hoehe: f64,
    /// Linie der Bedingungen (x von, bis) und die Bedingungen.
    pub schema: (f64, f64, Vec<Bedingung>),
    /// Bruchstellen.
    pub brueche: Vec<f64>,
    /// Die Skizzen, die über dieser Laufgröße abgetastet werden, über den Kurven.
    pub skizzen: Vec<Skizzenstreifen>,
    /// Die Streifen.
    pub streifen: Vec<Streifen>,
    /// Teilstriche der Achse: (x, Text).
    pub achse: Vec<(f64, String)>,
    /// Titel der Achse.
    pub achsentitel: Groessentitel,
    x0: f64,
    x1: f64,
    ganz: (f64, f64),
    lauf: GroesseName,
    lauf_einheit: String,
    reihen: Vec<Kreuzreihe>,
    x: Vec<f64>,
}

/// Die Skizze als Streifen über den Kurven: auf derselben x-Achse (gleicher Maßstab, bis
/// die Höhe nicht mehr reicht; dann ist y gestaucht).
#[derive(Debug, Clone, PartialEq)]
pub struct Skizzenstreifen {
    /// Titel: Name der Skizze (und ab welchem Punkt `z` zählt).
    pub titel: String,
    /// Name der Skizze (zum Öffnen).
    pub skizze: String,
    /// Erklärung zum Titel (Tooltip), auch ob y gestaucht ist.
    pub erklaerung: String,
    /// Oberkante.
    pub oben: f64,
    /// Höhe (eingeklappt nur die Kopfzeile).
    pub hoehe: f64,
    /// Die Kontur als Pfad; leer, wenn eingeklappt.
    pub pfad: String,
    /// Die geschlossenen Konturen als Pfad zum Füllen (gerade-ungerade); leer ohne.
    pub flaeche: String,
    /// Punkte mit Namen, die als Stelle in Bedingungen stehen: Pixelspalte, Name und ob der
    /// Name links vom Tick endet (am rechten Rand umgeklappt).
    pub punkte: Vec<(f64, String, bool)>,
    /// Die ungünstigste Stelle von Nachweisen: Pixelspalte.
    pub stellen: Vec<f64>,
    /// Ob eingeklappt.
    pub zu: bool,
    /// Bei einem Winkel als Laufgröße: die unverzerrte Skizze mit dem Punkt und dem Strahl
    /// des Fadenkreuzes.
    pub polar: Option<Polar>,
    /// Bei einer Skizze mit zwei Einheiten (gezeichnete Kurve): die y-Achse des Streifens.
    pub achse_y: Option<AchseY>,
}

/// Die y-Achse einer gezeichneten Kurve im Streifen: die Null und die Enden des Bereichs,
/// beschriftet in der Einheit der Skizze für `y`.
#[derive(Debug, Clone, PartialEq)]
pub struct AchseY {
    /// Pixelzeile von `y = 0`.
    pub null: f64,
    /// Pixelzeile und Beschriftung der Enden (oben, gegebenenfalls unten).
    pub marken: Vec<(f64, String)>,
}

/// Die Skizze um einen Punkt im Streifen: Maßstab und Lage, damit das Fadenkreuz den Strahl
/// zeichnen kann.
#[derive(Debug, Clone, PartialEq)]
pub struct Polar {
    /// Die Linienzüge der Kontur in Koordinaten der Skizze.
    umriss: Vec<Vec<[f64; 2]>>,
    /// Der Punkt, von dem die Strahlen ausgehen, in Koordinaten der Skizze.
    mitte: [f64; 2],
    /// Pixel je Einheit der Skizze.
    massstab: f64,
    /// Pixel der Skizzenkoordinaten (0, 0).
    ursprung: (f64, f64),
    /// Bei einem Weg: Bogenlänge (Einheit der Laufgröße) und Lage in Koordinaten der Skizze.
    weg: Vec<(f64, [f64; 2])>,
}

impl Polar {
    /// Ob die Skizze einen Weg zeigt (statt Strahlen).
    #[must_use]
    pub fn ist_weg(&self) -> bool {
        !self.weg.is_empty()
    }

    /// Der Weg als Pfad in Pixeln.
    #[must_use]
    pub fn weg_pfad(&self) -> String {
        let mut d = String::new();
        for (i, (_, p)) in self.weg.iter().enumerate() {
            let (x, y) = self.zum_schirm(*p);
            let _ = write!(d, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
        }
        d
    }

    /// Die Marke auf dem Weg an der Bogenlänge `s` (Einheit der Laufgröße) in Pixeln;
    /// außerhalb des Wegs der nächste Rand.
    #[must_use]
    pub fn marke(&self, s: f64) -> Option<(f64, f64)> {
        let (erste, letzte) = (self.weg.first()?, self.weg.last()?);
        if self.weg.len() < 2 {
            return Some(self.zum_schirm(erste.1));
        }
        let stelle = s.clamp(erste.0, letzte.0);
        let nach = self
            .weg
            .partition_point(|(t, _)| *t <= stelle)
            .clamp(1, self.weg.len() - 1);
        let (vor, hinter) = (self.weg.get(nach - 1)?, self.weg.get(nach)?);
        let anteil = if hinter.0 > vor.0 {
            (stelle - vor.0) / (hinter.0 - vor.0)
        } else {
            0.0
        };
        Some(self.zum_schirm([
            vor.1[0] + (hinter.1[0] - vor.1[0]) * anteil,
            vor.1[1] + (hinter.1[1] - vor.1[1]) * anteil,
        ]))
    }

    /// Der Punkt in Pixeln.
    #[must_use]
    pub fn mitte_px(&self) -> (f64, f64) {
        self.zum_schirm(self.mitte)
    }

    fn zum_schirm(&self, p: [f64; 2]) -> (f64, f64) {
        (
            self.ursprung.0 + p[0] * self.massstab,
            self.ursprung.1 - p[1] * self.massstab,
        )
    }

    /// Das Ende des Strahls unter dem Winkel `phi` (Bogenmaß, gegen den Uhrzeiger ab der
    /// x-Achse) in Pixeln und seine Länge in Einheiten der Skizze: der fernste Schnitt mit der
    /// Kontur, wie `ray` ihn rechnet. `None`, wenn der Strahl nichts trifft.
    #[must_use]
    pub fn strahl(&self, phi: f64) -> Option<((f64, f64), f64)> {
        let (dx, dy) = (phi.cos(), phi.sin());
        let [mx, my] = self.mitte;
        let mut weit: Option<f64> = None;
        for zug in &self.umriss {
            for paar in zug.windows(2) {
                let [a, b] = paar else { continue };
                let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
                let nenner = dx * ey - dy * ex;
                if nenner.abs() < 1e-14 {
                    continue;
                }
                // mitte + t·d = a + u·e
                let (qx, qy) = (a[0] - mx, a[1] - my);
                let t = (qx * ey - qy * ex) / nenner;
                let u = (qx * dy - qy * dx) / nenner;
                if t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&u) {
                    weit = Some(weit.map_or(t, |w| w.max(t)));
                }
            }
        }
        let t = weit?;
        Some((self.zum_schirm([mx + t * dx, my + t * dy]), t))
    }
}

/// Was das Fadenkreuz von einem Streifen braucht.
#[derive(Debug, Clone, PartialEq)]
struct Kreuzreihe {
    oben: f64,
    spanne: (f64, f64),
    einheit: String,
    band: Option<Band>,
    werte: Vec<f64>,
}

impl Laufszene {
    /// Unterkante der Streifen (Achse).
    #[must_use]
    pub fn unten(&self) -> f64 {
        self.hoehe - ACHSE
    }

    fn px(&self, x: f64) -> f64 {
        LINKS
            + (self.breite - LINKS - RECHTS) * (x - self.x0)
                / (self.x1 - self.x0).max(f64::MIN_POSITIVE)
    }

    /// Der gezeigte Ausschnitt der x-Achse (von, bis).
    #[must_use]
    pub fn bereich(&self) -> (f64, f64) {
        (self.x0, self.x1)
    }

    /// Der ganze Bereich der Daten (von, bis), auch wenn gezoomt ist.
    #[must_use]
    pub fn ganzer_bereich(&self) -> (f64, f64) {
        self.ganz
    }

    /// Die Stelle unter der Pixelspalte, `None` außerhalb des Bereichs.
    #[must_use]
    pub fn stelle_bei(&self, px: f64) -> Option<f64> {
        let b = self.breite - LINKS - RECHTS;
        let x = self.x0 + (px - LINKS) / b * (self.x1 - self.x0);
        (self.x0..=self.x1).contains(&x).then_some(x)
    }

    /// Das Fadenkreuz an der Stelle `x`: Werte aller Streifen dort, mit Band dahinter.
    #[must_use]
    pub fn kreuz(&self, x: f64) -> Kreuz {
        let werte = self
            .reihen
            .iter()
            .filter_map(|r| {
                let (lo, hi) = r.spanne;
                let y = an_stelle(&self.x, &r.werte, x)?;
                let py = r.oben + STREIFEN - STREIFEN * (y - lo) / (hi - lo);
                let mut text = mit_einheit(y, &r.einheit, 4);
                if let Some(b) = &r.band
                    && let (Some(u), Some(o)) =
                        (an_stelle(&b.x, &b.unten, x), an_stelle(&b.x, &b.oben, x))
                {
                    let _ = write!(
                        text,
                        " ({} … {})",
                        mit_einheit(u, "", 3),
                        mit_einheit(o, "", 3)
                    );
                }
                Some((py, text))
            })
            .collect();
        Kreuz {
            x,
            px: self.px(x),
            stelle: format!("{} = {}", self.lauf, mit_einheit(x, &self.lauf_einheit, 4)),
            werte,
        }
    }
}

/// Ob `lauf` eine geteilte Laufgröße ist (`Time` aus `@std/time.wn`).
fn geteilt(v: &Verzeichnis, lauf: &GroesseName) -> bool {
    v.groesse(lauf)
        .is_some_and(|g| g.lauf == protokoll::Laufrolle::Geteilt)
}

/// Das Teil eines Verlaufs (`k` von `k.b.s`), leer auf der obersten Ebene.
fn teil(feld: &GroesseName) -> &str {
    feld.als_str()
        .split_once(protokoll::PFAD_TRENNER)
        .map_or("", |(t, _)| t)
}

/// Die Reihen eines Bilds: Verläufe nach Stufe absteigend (V, M, phi, w), ohne Stufe am
/// Ende, dann die Nachweise.
fn reihen(bild: &Laufbild, v: &Verzeichnis, b: &Beiwerk<'_>) -> Vec<Reihe> {
    let mut kurven: Vec<&Laufkurve> = bild.kurven.iter().collect();
    kurven.sort_by_key(|k| std::cmp::Reverse(k.stufe.map_or(-1, i16::from)));
    // Über der geteilten Zeit nach Teil gruppiert (stabil: innerhalb wie bisher).
    if geteilt(v, &bild.lauf) {
        kurven.sort_by(|a, b| teil(&a.feld).cmp(teil(&b.feld)));
    }
    let mut aus: Vec<Reihe> = kurven
        .iter()
        .map(|k| {
            let groesst = k.groesster_betrag().map_or(0.0, |(_, y)| y.abs());
            let (faktor, einheit) = mit_vorsatz(einheit(v, &k.feld), groesst);
            let skaliert = |w: &[f64]| w.iter().map(|y| y * faktor).collect::<Vec<_>>();
            Reihe {
                beschreibung: v
                    .groesse(&k.feld)
                    .map_or_else(String::new, |g| g.beschreibung.clone()),
                titel: k.feld.to_string(),
                einheit,
                werte: skaliert(&k.werte),
                alt: b
                    .alt
                    .filter(|a| a.x.len() == bild.x.len())
                    .and_then(|a| a.kurve(&k.feld))
                    .map(|a| skaliert(&a.werte)),
                geister: b
                    .geist
                    .and_then(|g| g.kurven.iter().find(|d| d.feld == k.feld))
                    .and_then(|d| geist_aus(&bild.x, &k.werte, &d.dx, &d.dwerte, faktor)),
                band: b
                    .band_kurven
                    .iter()
                    .find(|c| c.feld == k.feld)
                    .filter(|c| c.unten.len() == c.x.len() && c.oben.len() == c.x.len())
                    .map(|c| Band {
                        x: c.x.clone(),
                        unten: skaliert(&c.unten),
                        oben: skaliert(&c.oben),
                    }),
                // Das Bild zeigt nur gesuchte Verläufe.
                gesucht: true,
                grenze: None,
                feld: Some(k.feld.clone()),
                stelle: None,
                stationaer: b
                    .stationaer
                    .iter()
                    .find(|(n, _)| *n == k.feld)
                    .map(|(_, w)| w * faktor)
                    .filter(|w| w.is_finite()),
                x: bild.x.clone(),
                fenster: b.sicht,
            }
        })
        .collect();
    for n in &bild.nachweise {
        let (faktor, einheit, grenze) = match n.bewertung {
            Laufbewertung::Auslastung => (100.0, "%".to_owned(), 100.0),
            Laufbewertung::Abstand => (1.0, String::new(), 0.0),
        };
        let skaliert = |w: &[f64]| w.iter().map(|y| y * faktor).collect::<Vec<_>>();
        aus.push(Reihe {
            beschreibung: String::new(),
            titel: n.block.name().to_string(),
            einheit,
            werte: skaliert(&n.werte),
            alt: None,
            geister: b
                .geist
                .and_then(|g| g.nachweise.iter().find(|d| d.block == n.block))
                .and_then(|d| geist_aus(&bild.x, &n.werte, &d.dx, &d.dwerte, faktor)),
            band: b
                .band_nachweise
                .iter()
                .find(|c| c.block == n.block)
                .filter(|c| c.unten.len() == c.x.len() && c.oben.len() == c.x.len())
                .map(|c| Band {
                    x: c.x.clone(),
                    unten: skaliert(&c.unten),
                    oben: skaliert(&c.oben),
                }),
            gesucht: false,
            grenze: Some(grenze),
            feld: None,
            stelle: n.stelle,
            stationaer: None,
            x: bild.x.clone(),
            fenster: b.sicht,
        });
    }
    aus
}

/// Das Bild einer Laufgröße bei der Breite `breite` (Pixel).
#[must_use]
pub fn laufszene(bild: &Laufbild, v: &Verzeichnis, breite: f64, b: &Beiwerk<'_>) -> Laufszene {
    let breite = breite.max(BREITE_MIN);
    let ganz = bild.bereich().unwrap_or((0.0, 1.0));
    let (x0, x1) = b.sicht.unwrap_or(ganz);
    let innen = breite - LINKS - RECHTS;
    let px = move |x: f64| LINKS + innen * (x - x0) / (x1 - x0).max(f64::MIN_POSITIVE);
    let reihen = reihen(bild, v, b);
    let skizzen = skizzenstreifen(bild, v, breite, b.skizze_zu, px);
    let skizzen_platz: f64 = skizzen.iter().map(|k| k.hoehe + LUECKE).sum();
    let hoehe = SCHEMA + skizzen_platz + anzahl_f64(reihen.len()) * (STREIFEN + LUECKE) + ACHSE;
    let oben = |i: usize| SCHEMA + skizzen_platz + anzahl_f64(i) * (STREIFEN + LUECKE);
    let spannen: Vec<(f64, f64)> = reihen
        .iter()
        .enumerate()
        .map(|(i, r)| {
            b.y_sichten
                .iter()
                .find(|(k, _)| *k == i)
                .map_or_else(|| r.spanne(), |(_, s)| *s)
        })
        .collect();
    let streifen: Vec<Streifen> = reihen
        .iter()
        .zip(&spannen)
        .enumerate()
        .map(|(i, (r, sp))| streifen(r, *sp, oben(i), bild, v, breite, px))
        .collect();
    let achse = achsen::linear(x0, x1)
        .into_iter()
        .map(|t| (px(t.wert), crate::sprache::dezimal(&t.text)))
        .collect();
    let lauf_einheit = einheit(v, &bild.lauf).to_owned();
    let achsentitel = groessentitel(
        v.groesse(&bild.lauf)
            .map_or("", |g| g.beschreibung.as_str()),
        bild.lauf.als_str(),
        &crate::format::einheit_schoen(&lauf_einheit),
        innen,
    );
    Laufszene {
        breite,
        hoehe,
        schema: (px(x0), px(x1), schema(bild, v, px)),
        brueche: bild.bruchstellen.iter().map(|x| px(*x)).collect(),
        achse,
        achsentitel,
        x0,
        x1,
        ganz,
        lauf: bild.lauf.clone(),
        lauf_einheit,
        reihen: reihen
            .iter()
            .zip(&spannen)
            .enumerate()
            .map(|(i, (r, sp))| Kreuzreihe {
                oben: oben(i),
                spanne: *sp,
                einheit: r.einheit.clone(),
                band: r.band.clone(),
                werte: r.werte.clone(),
            })
            .collect(),
        x: bild.x.clone(),
        skizzen,
        streifen,
    }
}

/// Namen der Skizzenpunkte, die als Stelle in Bedingungen stehen, als Text neben einem Tick
/// (Pixelspalte, Name, ob er links vom Tick endet): am rechten Rand klappen sie nach links,
/// bei Überlappung entfällt der spätere.
fn punktnamen(
    bild: &Laufbild,
    punkte: &[(String, f64)],
    rechts: f64,
    toleranz: f64,
    px: &impl Fn(f64) -> f64,
) -> Vec<(f64, String, bool)> {
    let mut aus: Vec<(f64, String, bool)> = Vec::new();
    let mut belegt_bis = f64::NEG_INFINITY;
    let mut kandidaten: Vec<(f64, &String)> = punkte
        .iter()
        .filter(|(_, z)| {
            bild.bedingungen
                .iter()
                .any(|b| (b.stelle - z).abs() <= toleranz)
        })
        .map(|(n, z)| (px(*z), n))
        .collect();
    kandidaten.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (x, n) in kandidaten {
        let breite_text = 6.5 * anzahl_f64(n.chars().count()) + 6.0;
        let links = x + breite_text > rechts;
        let (von, bis) = if links {
            (x - breite_text, x)
        } else {
            (x, x + breite_text)
        };
        if von < belegt_bis {
            continue;
        }
        belegt_bis = bis;
        aus.push((x, n.clone(), links));
    }
    aus
}

/// Der Tooltip des Skizzenstreifens: was über der Laufgröße abtastet und ob y gestaucht ist.
fn erklaerung(
    k: &protokoll::Laufskizze,
    lauf: &GroesseName,
    einheit: &str,
    gestaucht: bool,
) -> String {
    let mut text = format!(
        "{}: {} über {} ({})",
        k.name,
        k.funktionen.join(", "),
        lauf,
        einheit
    );
    if gestaucht {
        text.push_str(t!(
            ". Höhe nicht maßstäblich: y ist gestaucht, damit die Skizze in den Streifen passt.",
            ". Height not to scale: y is compressed so that the sketch fits the strip."
        ));
    }
    text
}

/// Die Skizzen über den Kurven, untereinander zwischen Bedingungen und Kurven.
#[expect(
    clippy::too_many_lines,
    reason = "Pfade, Punkte und Stellen der Reihe nach"
)]
fn skizzenstreifen(
    bild: &Laufbild,
    v: &Verzeichnis,
    breite: f64,
    zu: bool,
    px: impl Fn(f64) -> f64,
) -> Vec<Skizzenstreifen> {
    let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
    let innen = breite - LINKS - RECHTS;
    // Pixel je Einheit der Laufgröße.
    let massstab = innen / (x1 - x0).max(f64::MIN_POSITIVE);
    let toleranz = 1e-6 * (x1 - x0).abs();
    let einheit = einheit(v, &bild.lauf);
    let mut unten = SCHEMA;
    bild.skizzen
        .iter()
        .map(|k| {
            let oben = unten;
            let hoehe = if zu {
                SKIZZE_ZU
            } else if k.polar.is_some() || k.weg.is_some() {
                SKIZZE_POLAR
            } else {
                SKIZZE
            };
            unten += hoehe + LUECKE;
            let titel = match &k.bezug {
                Some(b) => format!("{} ({} {b})", k.name, t!("ab", "from")),
                None => k.name.clone(),
            };
            if zu {
                return Skizzenstreifen {
                    titel,
                    skizze: k.name.clone(),
                    erklaerung: String::new(),
                    oben,
                    hoehe,
                    pfad: String::new(),
                    flaeche: String::new(),
                    punkte: Vec::new(),
                    stellen: Vec::new(),
                    zu,
                    polar: None,
                    achse_y: None,
                };
            }
            if let Some(mitte) = k.polar {
                return polarstreifen(k, mitte, titel, oben, hoehe, breite);
            }
            if let Some(w) = &k.weg
                && let Some((_, erster)) = w.stuetzen.first()
            {
                return polarstreifen(k, *erster, titel, oben, hoehe, breite);
            }
            let ys = || k.umriss.iter().flatten().map(|p| p[1]);
            let (y0, y1) = ys().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), y| {
                (a.min(y), b.max(y))
            });
            // Eine gezeichnete Kurve hat ihre eigene y-Einheit: Die Null gehört dazu, und
            // die Höhe des Streifens gehört ganz der Kurve.
            let (y0, y1) = if k.einheit_y.is_some() {
                (y0.min(0.0), y1.max(0.0))
            } else {
                (y0, y1)
            };
            let rand = 8.0;
            let verfuegbar = hoehe - 2.0 * rand;
            let spanne_y = (y1 - y0).max(f64::MIN_POSITIVE);
            // Gleicher Maßstab wie x, bis die Höhe nicht reicht.
            let sy = if k.einheit_y.is_some() {
                verfuegbar / spanne_y
            } else {
                massstab.min(verfuegbar / spanne_y)
            };
            let gestaucht = k.einheit_y.is_none() && sy < massstab * 0.999;
            let mitte = oben + hoehe / 2.0;
            let ym = f64::midpoint(y0, y1);
            let py = |y: f64| mitte - (y - ym) * sy;
            let mut pfad = String::new();
            for zug in &k.umriss {
                for (i, p) in zug.iter().enumerate() {
                    let _ = write!(
                        pfad,
                        "{}{:.1} {:.1}",
                        if i == 0 { "M" } else { "L" },
                        px(p[0]),
                        py(p[1])
                    );
                }
            }
            let mut flaeche = String::new();
            for kette in verkette(&k.umriss) {
                if kette.len() > 2 && kette.first() == kette.last() {
                    for (i, p) in kette.iter().enumerate() {
                        let _ = write!(
                            flaeche,
                            "{}{:.1} {:.1}",
                            if i == 0 { "M" } else { "L" },
                            px(p[0]),
                            py(p[1])
                        );
                    }
                    flaeche.push('Z');
                }
            }
            let punkte = punktnamen(bild, &k.punkte, breite - RECHTS, toleranz, &px);
            let stellen = bild
                .nachweise
                .iter()
                .filter_map(|n| n.stelle)
                .map(&px)
                .collect();
            let erklaerung = erklaerung(k, &bild.lauf, einheit, gestaucht);
            let achse_y = k.einheit_y.as_deref().map(|u| {
                let mut marken = vec![(py(y1), crate::format::mit_einheit(y1, u, 3))];
                if y0 < 0.0 {
                    marken.push((py(y0), crate::format::mit_einheit(y0, u, 3)));
                }
                AchseY {
                    null: py(0.0),
                    marken,
                }
            });
            Skizzenstreifen {
                titel,
                skizze: k.name.clone(),
                erklaerung,
                oben,
                hoehe,
                pfad,
                flaeche,
                punkte,
                stellen,
                zu,
                polar: None,
                achse_y,
            }
        })
        .collect()
}

/// Der Streifen einer Skizze um einen Punkt: die Kontur unverzerrt am linken Rand, so groß,
/// wie die Höhe erlaubt.
fn polarstreifen(
    k: &protokoll::Laufskizze,
    mitte: [f64; 2],
    titel: String,
    oben: f64,
    hoehe: f64,
    breite: f64,
) -> Skizzenstreifen {
    let punkte = || k.umriss.iter().flatten().copied().chain([mitte]);
    let (x0, x1, y0, y1) = punkte().fold(
        (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ),
        |(a, b, c, d), p| (a.min(p[0]), b.max(p[0]), c.min(p[1]), d.max(p[1])),
    );
    let rand = 10.0;
    let platz_b = (breite - LINKS - RECHTS - 2.0 * rand)
        .max(40.0)
        .min(hoehe * 1.8);
    let platz_h = hoehe - 2.0 * rand;
    let massstab = (platz_b / (x1 - x0).max(f64::MIN_POSITIVE))
        .min(platz_h / (y1 - y0).max(f64::MIN_POSITIVE));
    // Die Skizze liegt mittig im Platz am linken Rand des Streifens.
    let cx = LINKS + rand + platz_b / 2.0;
    let cy = oben + hoehe / 2.0;
    let polar = Polar {
        umriss: k.umriss.clone(),
        mitte,
        massstab,
        ursprung: (
            cx - f64::midpoint(x0, x1) * massstab,
            cy + f64::midpoint(y0, y1) * massstab,
        ),
        weg: k
            .weg
            .as_ref()
            .map(|w| w.stuetzen.clone())
            .unwrap_or_default(),
    };
    let mut pfad = String::new();
    for zug in &k.umriss {
        for (i, p) in zug.iter().enumerate() {
            let (px, py) = polar.zum_schirm(*p);
            let _ = write!(pfad, "{}{px:.1} {py:.1}", if i == 0 { "M" } else { "L" });
        }
    }
    let mut flaeche = String::new();
    for kette in verkette(&k.umriss) {
        if kette.len() > 2 && kette.first() == kette.last() {
            for (i, p) in kette.iter().enumerate() {
                let (px, py) = polar.zum_schirm(*p);
                let _ = write!(flaeche, "{}{px:.1} {py:.1}", if i == 0 { "M" } else { "L" });
            }
            flaeche.push('Z');
        }
    }
    Skizzenstreifen {
        titel,
        skizze: k.name.clone(),
        erklaerung: format!(
            "{} {}",
            k.funktionen.join(", "),
            if k.weg.is_some() {
                t!(
                    "tasten den Weg der Skizze über seine Bogenlänge ab; die Marke zeigt die Stelle des Fadenkreuzes.",
                    "sample the path of the sketch along its arc length; the mark shows the position of the crosshair."
                )
            } else {
                t!(
                    "tastet die Skizze unter dem Winkel um den markierten Punkt ab; der Strahl zeigt die Stelle des Fadenkreuzes.",
                    "samples the sketch at the angle about the marked point; the ray shows the position of the crosshair."
                )
            }
        ),
        oben,
        hoehe,
        pfad,
        flaeche,
        punkte: Vec::new(),
        stellen: Vec::new(),
        zu: false,
        polar: Some(polar),
        achse_y: None,
    }
}

/// Die Bedingungen an Stellen, nach Stelle gruppiert, Text zur Mitte hin.
fn schema(bild: &Laufbild, v: &Verzeichnis, px: impl Fn(f64) -> f64) -> Vec<Bedingung> {
    let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
    let mut gruppen: Vec<(f64, Vec<&Laufbedingung>)> = Vec::new();
    for b in &bild.bedingungen {
        match gruppen
            .iter_mut()
            .find(|(s, _)| (s - b.stelle).abs() <= 1e-9 * (x1 - x0).abs().max(1e-300))
        {
            Some((_, l)) => l.push(b),
            None => gruppen.push((b.stelle, vec![b])),
        }
    }
    gruppen.sort_by(|a, b| a.0.total_cmp(&b.0));
    gruppen
        .into_iter()
        .map(|(stelle, liste)| {
            let x = px(stelle);
            let links = (stelle - x0).abs() <= (x1 - stelle).abs();
            let formeln: Vec<String> = liste
                .iter()
                .map(|b| {
                    v.block(b.block.name())
                        .map(|i| einheiten_schoen(&i.formel))
                        .filter(|f| !f.is_empty())
                        .unwrap_or_else(|| b.block.name().to_string())
                })
                .collect();
            let (anker, tx) = if links {
                ("start", x + 2.0)
            } else {
                ("end", x - 2.0)
            };
            let voll = formeln.join(", ");
            let w = 6.0 * anzahl_f64(voll.chars().count());
            let breite = if links { (tx, tx + w) } else { (tx - w, tx) };
            Bedingung {
                x,
                wert_fest: liste.iter().any(|b| b.ordnung == 0),
                text: Text {
                    x: tx,
                    y: 50.0,
                    inhalt: voll.clone(),
                    anker,
                },
                voll,
                breite,
            }
        })
        .collect::<Vec<_>>()
        .into_iter()
        .fold(Vec::<Bedingung>::new(), |mut aus, mut b| {
            // Überlappt der Text den vorigen gezeigten, bleibt nur die Marke (Text im Tooltip).
            let belegt = aus
                .iter()
                .rev()
                .find(|a| !a.text.inhalt.is_empty())
                .is_some_and(|a| a.breite.1 + 4.0 > b.breite.0 && a.breite.0 < b.breite.1);
            if belegt {
                b.text.inhalt.clear();
            }
            aus.push(b);
            aus
        })
}

#[expect(
    clippy::too_many_lines,
    reason = "ein Streifen mit Kurve, Skala, Grenze, Band und Marken teilt eine Abbildung"
)]
fn streifen(
    reihe: &Reihe,
    spanne: (f64, f64),
    oben: f64,
    bild: &Laufbild,
    verz: &Verzeichnis,
    breite: f64,
    px: impl Fn(f64) -> f64 + Copy,
) -> Streifen {
    let rechts = breite - RECHTS;
    let (lo, hi) = spanne;
    let py = move |y: f64| oben + STREIFEN - STREIFEN * (y - lo) / (hi - lo);
    let kurve = pfad(&bild.x, &reihe.werte, px, py);
    let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
    let lauf_einheit = einheit(verz, &bild.lauf);

    let band = reihe.band.as_ref().and_then(|b| {
        let hin = pfad(&b.x, &b.unten, px, py);
        let rx: Vec<f64> = b.x.iter().rev().copied().collect();
        let ro: Vec<f64> = b.oben.iter().rev().copied().collect();
        let zurueck = pfad(&rx, &ro, px, py);
        let ganz = b.unten.iter().chain(&b.oben).all(|w| w.is_finite());
        (ganz && !hin.is_empty()).then(|| format!("{hin}L{}Z", zurueck.trim_start_matches('M')))
    });
    // Teil des Bands jenseits der Grenze mit der schlechtesten Stelle.
    let jenseits = reihe.band.as_ref().zip(reihe.grenze).and_then(|(b, g)| {
        band.as_ref()?;
        let auslastung = reihe.einheit == "%";
        let schlimm = if auslastung { &b.oben } else { &b.unten };
        let (i, w) = schlimm
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, w)| if auslastung { *w > g } else { *w < g })
            .max_by(|a, c| {
                if auslastung {
                    a.1.total_cmp(&c.1)
                } else {
                    c.1.total_cmp(&a.1)
                }
            })?;
        let x = *b.x.get(i)?;
        let yg = py(g).clamp(oben - 6.0, oben + STREIFEN + 6.0);
        let ausschnitt = if auslastung {
            (oben - 6.0, yg)
        } else {
            (yg, oben + STREIFEN + 6.0)
        };
        let (mx, my) = (px(x), py(w));
        let links_haelfte = mx < f64::midpoint(LINKS, rechts);
        let (tx, anker) = if links_haelfte {
            (mx + 9.0, "start")
        } else {
            (mx - 9.0, "end")
        };
        Some((
            ausschnitt,
            Marke {
                punkt: Some((mx, my)),
                linie: None,
                text: Text {
                    x: tx,
                    y: my + 4.0,
                    inhalt: t!(
                        format!(
                            "Band bis {} bei {} = {}",
                            mit_einheit(w, &reihe.einheit, 3),
                            bild.lauf,
                            mit_einheit(x, lauf_einheit, 3)
                        ),
                        format!(
                            "band up to {} at {} = {}",
                            mit_einheit(w, &reihe.einheit, 3),
                            bild.lauf,
                            mit_einheit(x, lauf_einheit, 3)
                        )
                    ),
                    anker,
                },
                verletzt: true,
            },
        ))
    });
    let flaeche = {
        let null = py(0.0).clamp(oben, oben + STREIFEN);
        let rand = format!("L{:.1},{null:.1} L{:.1},{null:.1} Z", px(x1), px(x0));
        let innen = kurve.trim_start_matches('M');
        (!innen.is_empty() && reihe.werte.iter().all(|w| w.is_finite()))
            .then(|| format!("M{:.1},{null:.1} L{innen}{rand}", px(x0)))
    };
    let mut marken: Vec<Marke> = Vec::new();
    // Ungünstigste Stelle eines Nachweises.
    if let Some(x) = reihe.stelle
        && let Some(y) = an_stelle(&bild.x, &reihe.werte, x)
    {
        let verletzt = reihe.grenze.is_some_and(|g| match reihe.einheit.as_str() {
            "%" => y > g,
            _ => y < g,
        });
        let auf_grenze = reihe
            .grenze
            .is_some_and(|g| (py(y) - 7.0 - py(g)).abs() < 12.0);
        let ty = if py(y) - oben < 18.0 || auf_grenze {
            py(y) + 17.0
        } else {
            py(y) - 7.0
        };
        marken.push(Marke {
            punkt: Some((px(x), py(y))),
            linie: None,
            text: Text {
                x: px(x) + 8.0,
                y: ty,
                inhalt: t!(
                    format!(
                        "{} bei {} = {}",
                        mit_einheit(y, &reihe.einheit, 3),
                        bild.lauf,
                        mit_einheit(x, lauf_einheit, 3)
                    ),
                    format!(
                        "{} at {} = {}",
                        mit_einheit(y, &reihe.einheit, 3),
                        bild.lauf,
                        mit_einheit(x, lauf_einheit, 3)
                    )
                ),
                anker: "start",
            },
            verletzt,
        });
    }
    if let Some(f) = &reihe.feld {
        marken.extend(
            bild.marken
                .iter()
                .filter(|m| m.feld.as_ref() == Some(f))
                .filter_map(|m| marke(m, bild, reihe, verz, px, py)),
        );
    }
    // Beschriftung links in Zeilen.
    // Höchstens vier Zeilen; bei Platzmangel wird nur die Beschreibung gekürzt.
    let (titelzeilen, titel_voll) = titelzeilen(&reihe.beschreibung, &reihe.titel, 14, 4);
    let n = titelzeilen.len();
    let mitte = oben + STREIFEN / 2.0 - (anzahl_f64(n) - 1.0) * 7.5;
    let titel = titelzeilen
        .into_iter()
        .enumerate()
        .map(|(i, z)| Text {
            x: LINKS - SKALA,
            y: mitte - 2.0 + anzahl_f64(i) * 15.0,
            inhalt: z,
            anker: "end",
        })
        .collect();
    let e = crate::format::einheit_schoen(&reihe.einheit);
    let einheit = (!e.is_empty() && e != "1").then(|| Text {
        x: LINKS - SKALA,
        y: mitte + anzahl_f64(n) * 15.0 - 1.0,
        inhalt: format!("[{e}]"),
        anker: "end",
    });
    // Höchstens vier beschriftete Striche, ausgedünnt um die Null herum.
    let striche: Vec<achsen::Teilstrich> = achsen::linear(lo, hi)
        .into_iter()
        .filter(|t| t.wert >= lo && t.wert <= hi)
        .collect();
    let jeder = striche.len().div_ceil(4).max(1);
    let null_strich = striche
        .iter()
        .position(|t| t.wert.abs() < f64::MIN_POSITIVE)
        .unwrap_or(0);
    let skala = striche
        .into_iter()
        .enumerate()
        .filter(|(i, _)| i.abs_diff(null_strich) % jeder == 0)
        .map(|(_, t)| (py(t.wert), crate::sprache::dezimal(&t.text)))
        .collect();
    Streifen {
        oben,
        titel,
        titel_voll,
        einheit,
        skala,
        flaeche,
        null: (lo < 0.0 && hi > 0.0).then(|| py(0.0)),
        grenze: reihe
            .grenze
            .map(|g| (py(g), mit_einheit(g, &reihe.einheit, 3))),
        band,
        jenseits,
        alt: reihe.alt.as_ref().map(|a| pfad(&bild.x, a, px, py)),
        stationaer: reihe.stationaer.map(|w| {
            (
                py(w),
                t!(
                    format!("stationär {}", mit_einheit(w, &reihe.einheit, 4)),
                    format!("steady state {}", mit_einheit(w, &reihe.einheit, 4))
                ),
            )
        }),
        geister: reihe.geister.as_ref().map(|[plus, minus]| {
            (
                pfad(&plus.0, &plus.1, px, py),
                pfad(&minus.0, &minus.1, px, py),
            )
        }),
        kurve,
        gesucht: reihe.gesucht,
        marken,
        spanne,
    }
}

/// Eine Kennzahl auf der Kurve.
fn marke(
    lm: &Laufmarke,
    bild: &Laufbild,
    reihe: &Reihe,
    verz: &Verzeichnis,
    px: impl Fn(f64) -> f64,
    py: impl Fn(f64) -> f64,
) -> Option<Marke> {
    let x = lm.stelle;
    let lauf_wert = mit_einheit(x, einheit(verz, &bild.lauf), 3);
    let block = lm.block.name().to_string();
    let y = an_stelle(&bild.x, &reihe.werte, x).unwrap_or(0.0);
    let name = lm
        .groesse
        .as_ref()
        .map_or_else(|| block.clone(), |(g, _)| g.to_string());
    Some(match lm.art {
        Markenart::Sprung => {
            let d = sprung(&bild.x, &reihe.werte, x)?;
            let feld = reihe
                .feld
                .as_ref()
                .map_or_else(String::new, ToString::to_string);
            Marke {
                punkt: None,
                linie: None,
                text: Text {
                    x: px(x) + 6.0,
                    y: py(y) + 14.0,
                    inhalt: format!("Δ{feld} = {}", mit_einheit(d, &reihe.einheit, 3)),
                    anker: "start",
                },
                verletzt: false,
            }
        }
        Markenart::Erste | Markenart::OrtGroesster | Markenart::OrtKleinster => Marke {
            punkt: Some((px(x), py(y))),
            linie: Some((px(x), py(y), py(0.0))),
            text: Text {
                x: px(x) + 7.0,
                y: py(y) - 6.0,
                inhalt: format!("{name} = {lauf_wert}"),
                anker: "start",
            },
            verletzt: false,
        },
        Markenart::Groesster | Markenart::Kleinster => {
            let text = match &lm.groesse {
                Some((g, w)) => t!(
                    format!(
                        "{g} = {} bei {} = {lauf_wert}",
                        wert(verz, g, *w),
                        bild.lauf
                    ),
                    format!("{g} = {} at {} = {lauf_wert}", wert(verz, g, *w), bild.lauf)
                ),
                None => format!("{block}: {} = {lauf_wert}", bild.lauf),
            };
            // Ein zweiter Buckel fast gleich hoch: Der Einfluss gilt nur in eine Richtung.
            let text = if lm.knapp.is_some() {
                format!("{text} ⚠")
            } else {
                text
            };
            let (x0, x1) = bild.bereich().unwrap_or((0.0, 1.0));
            let rechts = x > f64::midpoint(x0, x1);
            Marke {
                punkt: Some((px(x), py(y))),
                linie: None,
                text: Text {
                    x: if rechts { px(x) - 7.0 } else { px(x) + 7.0 },
                    y: if y >= 0.0 { py(y) - 7.0 } else { py(y) + 15.0 },
                    inhalt: text,
                    anker: if rechts { "end" } else { "start" },
                },
                verletzt: false,
            }
        }
    })
}

/// Sätze zu Marken mit knappem zweitem Buckel (unter dem Bild).
#[must_use]
pub fn knappe_buckel(bild: &Laufbild) -> Vec<String> {
    bild.marken
        .iter()
        .filter_map(|m| {
            let d = m.knapp?;
            let prozent = crate::format::kurz(d * 100.0);
            Some(t!(
                format!("{}: Ein zweiter Buckel ist nur {prozent} % niedriger; wächst er, springt die Stelle dorthin, und der Einfluss gilt nur in eine Richtung.", m.block.name()),
                format!("{}: a second hump is only {prozent} % lower; if it grows, the location jumps there, and the influence holds in one direction only.", m.block.name())
            ))
        })
        .collect()
}

/// Hängt Linienzüge mit gleichem End- und Anfangspunkt aneinander (die Kanten einer
/// Kontur), damit sich geschlossene Konturen füllen lassen.
fn verkette(zuege: &[Vec<[f64; 2]>]) -> Vec<Vec<[f64; 2]>> {
    let nah = |a: [f64; 2], b: [f64; 2]| {
        (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-9 * (1.0 + a[0].abs() + a[1].abs())
    };
    let mut offen: Vec<Vec<[f64; 2]>> = zuege.iter().filter(|z| z.len() >= 2).cloned().collect();
    let mut fertig = Vec::new();
    while let Some(mut kette) = offen.pop() {
        while let (Some(ende), Some(anfang)) = (kette.last().copied(), kette.first().copied()) {
            if kette.len() > 2 && nah(ende, anfang) {
                break;
            }
            let Some(i) = offen.iter().position(|z| {
                z.first().is_some_and(|p| nah(*p, ende)) || z.last().is_some_and(|p| nah(*p, ende))
            }) else {
                break;
            };
            let mut z = offen.swap_remove(i);
            if z.first().is_some_and(|p| nah(*p, ende)) {
                kette.extend(z.drain(1..));
            } else {
                z.reverse();
                kette.extend(z.drain(1..));
            }
        }
        fertig.push(kette);
    }
    fertig
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{BlockName, Blockkennung, Laufnachweis};

    fn bild() -> Laufbild {
        let x: Vec<f64> = (0..=10).map(|i| f64::from(i) * 0.1).collect();
        Laufbild {
            lauf: GroesseName::neu("x"),
            kurven: vec![Laufkurve {
                feld: GroesseName::neu("w"),
                stufe: Some(0),
                werte: x.iter().map(|x| -x * (1.0 - x) * 1e-3).collect(),
            }],
            marken: Vec::new(),
            nachweise: vec![Laufnachweis {
                block: Blockkennung::Modell(BlockName::neu("Spannung")),
                bewertung: Laufbewertung::Auslastung,
                werte: x.iter().map(|x| 0.5 + x).collect(),
                stelle: Some(1.0),
            }],
            bedingungen: Vec::new(),
            bruchstellen: Vec::new(),
            skizzen: Vec::new(),
            x,
        }
    }

    #[test]
    fn strahl_trifft_die_aeusserste_kontur() {
        // Quadrat 40 × 40 um den Ursprung, innen ein Loch 10 × 10.
        let quadrat = |h: f64| vec![[-h, -h], [h, -h], [h, h], [-h, h], [-h, -h]];
        let p = Polar {
            umriss: vec![quadrat(20.0), quadrat(5.0)],
            mitte: [0.0, 0.0],
            massstab: 2.0,
            ursprung: (100.0, 100.0),
            weg: Vec::new(),
        };
        let (ende, laenge) = p.strahl(0.0).unwrap();
        assert!((laenge - 20.0).abs() < 1e-9, "{laenge}");
        // Pixel: 100 + 20·2 nach rechts, y bleibt.
        assert!((ende.0 - 140.0).abs() < 1e-9 && (ende.1 - 100.0).abs() < 1e-9);
        let (_, diagonal) = p.strahl(std::f64::consts::FRAC_PI_4).unwrap();
        assert!((diagonal - 20.0 * 2f64.sqrt()).abs() < 1e-9, "{diagonal}");
        // Gegen den Uhrzeiger: 90° geht nach oben, auf dem Schirm kleineres y.
        let (oben, _) = p.strahl(std::f64::consts::FRAC_PI_2).unwrap();
        assert!(oben.1 < 100.0);
    }

    #[test]
    fn y_zoomen() {
        // Um die Mitte hinein: der Wert dort bleibt.
        let z = y_gezoomt((0.0, 10.0), STREIFEN / 2.0, 2.0).expect("Skala");
        assert!((z.0 - 2.5).abs() < 1e-9 && (z.1 - 7.5).abs() < 1e-9);
        // Der Inhalt folgt dem Zeiger nach unten: die Skala wandert nach oben.
        let v = y_verschoben((0.0, 10.0), STREIFEN / 10.0);
        assert!((v.0 - 1.0).abs() < 1e-9 && (v.1 - 11.0).abs() < 1e-9);
        assert!(y_gezoomt((0.0, 1.0), 10.0, f64::NAN).is_none());
    }

    #[test]
    fn zoomen_und_verschieben() {
        let ganz = (0.0, 10.0);
        // Hineinzoomen um 5 hält die Stelle fest und bleibt im Bereich.
        let z = sicht_gezoomt(ganz, 5.0, 2.0, ganz).expect("Ausschnitt");
        assert!((z.0 - 2.5).abs() < 1e-9 && (z.1 - 7.5).abs() < 1e-9);
        // Am Rand wird der Ausschnitt in den Bereich geschoben.
        let r = sicht_gezoomt(ganz, 0.0, 4.0, ganz).expect("Ausschnitt");
        assert!(r.0 >= 0.0 && (r.1 - r.0 - 2.5).abs() < 1e-9);
        // Hinauszoomen bis zum Ganzen hebt den Ausschnitt auf.
        assert!(sicht_gezoomt(z, 5.0, 0.5, ganz).is_none());
        // Verschieben nach rechts zeigt Früheres, bleibt aber im Bereich.
        let v = sicht_verschoben((2.0, 4.0), 100.0, 1000.0, ganz);
        assert_eq!(v, (0.0, 2.0));
        let v = sicht_verschoben((2.0, 4.0), 100.0, -10.0, ganz);
        assert!((v.0 - 2.2).abs() < 1e-9 && (v.1 - 4.2).abs() < 1e-9);
    }

    #[test]
    fn skala_folgt_dem_ausschnitt() {
        // Eine Parabel: im Ausschnitt rechts ist die Skala deutlich höher als im ganzen Bild.
        let x: Vec<f64> = (0..=10).map(f64::from).collect();
        let w: Vec<f64> = x.iter().map(|x| x * x).collect();
        let mut bild = bild();
        bild.x = x;
        bild.kurven[0].werte = w;
        let v = Verzeichnis::default();
        let ganz = laufszene(&bild, &v, 800.0, &Beiwerk::default());
        let auf = Beiwerk {
            sicht: Some((0.0, 3.0)),
            ..Beiwerk::default()
        };
        let nah = laufszene(&bild, &v, 800.0, &auf);
        assert_eq!(nah.bereich(), (0.0, 3.0));
        assert_eq!(ganz.bereich(), nah.ganzer_bereich());
        assert!(!nah.streifen[0].skala.is_empty());
        assert!(nah.reihen[0].spanne.1 < ganz.reihen[0].spanne.1 / 4.0);
    }

    #[test]
    fn streifen_und_fadenkreuz() {
        let laufbild = bild();
        let szene = laufszene(
            &laufbild,
            &Verzeichnis::default(),
            800.0,
            &Beiwerk::default(),
        );
        assert_eq!(szene.streifen.len(), 2);
        // Der Nachweis hat eine Grenze bei 100 % und ist am Ende verletzt.
        let nachweis = &szene.streifen[1];
        assert!(nachweis.grenze.is_some());
        assert!(nachweis.marken.iter().any(|m| m.verletzt));
        // Fadenkreuz in der Mitte: zwei Werte, die Stelle in Worten.
        let mitte = szene.stelle_bei(f64::midpoint(LINKS, 800.0 - RECHTS));
        let stelle = mitte.unwrap_or(f64::NAN);
        assert!((stelle - 0.5).abs() < 1e-9);
        let kreuz = szene.kreuz(stelle);
        assert_eq!(kreuz.werte.len(), 2);
        assert!(kreuz.stelle.starts_with("x = "));
        assert!(szene.stelle_bei(0.0).is_none());
    }

    #[test]
    fn hilfen() {
        assert_eq!(einheiten_schoen("omega(0) = 0[1/s]"), "omega(0) = 0");
        assert_eq!(einheiten_schoen("a[i] = 1"), "a[i] = 1");
        assert_eq!(mit_vorsatz("m", 0.003).1, "mm");
        assert_eq!(mit_vorsatz("kg", 0.003).1, "kg");
        let (lo, hi) = spanne([[1.0, 2.0].as_slice()].into_iter());
        assert!(lo == 0.0 && hi > 2.0);
        assert_eq!(an_stelle(&[0.0, 1.0], &[0.0, 2.0], 0.5), Some(1.0));
        assert_eq!(
            sprung(&[0.0, 1.0, 1.0, 2.0], &[0.0, 1.0, 3.0, 3.0], 1.0),
            Some(2.0)
        );
        assert_eq!(
            crate::diagramm::zeilen("eine lange Beschreibung hier", 10).len(),
            3
        );
        assert_eq!(
            pfad(&[0.0, 1.0, 2.0], &[1.0, f64::NAN, 1.0], |x| x, |y| y)
                .matches('M')
                .count(),
            2
        );
    }
}
