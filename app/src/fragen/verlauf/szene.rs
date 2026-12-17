//! Das Bild eines Streifens im Verlauf als reine Daten: was wo gezeichnet wird, in Pixeln.
//! Die Ansicht setzt es nur noch in SVG um; Zeigerlogik (welcher Punkt liegt unter dem
//! Zeiger) steht in [`Lage`].

use protokoll::{
    Fallwechsel, GroesseName, Kreuzung, Nachweiswert, Stelle, Tragweitengrenze, VerlaufAntwort,
    VerlaufEnde, Verlaufspunkt, Verzeichnis, Wertart,
};

use super::saetze::{
    ende_kurz, ende_marke, ende_text, grenzmass, kippt_zwischen, stelle_text, wechsel_marke,
};
use crate::diagramm::{
    Achse, Groessentitel, Mass, auf_kurve, groessentitel, punkte, textbreite, zeilen,
};

/// Rand links (Beschriftung der y-Achse).
pub const LINKS: f64 = 70.0;
/// Rand rechts.
pub const RECHTS: f64 = 20.0;
/// Rand oben (Titel und Marken).
pub const OBEN: f64 = 28.0;
/// Rand unten des untersten Streifens (Beschriftung der x-Achse).
pub const UNTEN: f64 = 45.0;
/// Kleinster Abstand zweier Beschriftungen der y-Achse.
const ZEILE_Y: f64 = 13.0;
/// Breite, solange das Feld noch nicht gemessen ist.
pub const BREITE_VORGABE: f64 = 560.0;

/// Größe eines Streifens und ob er die x-Achse beschriftet (nur der unterste).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rahmen {
    /// Breite in Pixeln.
    pub breite: f64,
    /// Höhe in Pixeln.
    pub hoehe: f64,
    /// Ob die x-Achse beschriftet ist.
    pub x_beschriftet: bool,
}

impl Rahmen {
    /// Unterkante der Zeichenfläche.
    #[must_use]
    pub fn unten(self) -> f64 {
        self.hoehe - if self.x_beschriftet { UNTEN } else { 8.0 }
    }

    /// Rechte Kante der Zeichenfläche.
    #[must_use]
    pub fn rechts(self) -> f64 {
        self.breite - RECHTS
    }
}

/// Maß einer Größe nach ihrer Wertart.
#[must_use]
pub fn mass_von(v: &Verzeichnis, name: &GroesseName) -> Mass {
    match v.groesse(name).map(|g| g.wertart) {
        Some(Wertart::MitVorzeichen) => Mass::Linear,
        Some(Wertart::Positiv) | None => Mass::Log,
    }
}

/// Maß der x-Achse: linear, wenn die Stellen Werte sind.
#[must_use]
pub fn mass_x(v: &VerlaufAntwort) -> Mass {
    match v.punkte.get(v.ort).map(|p| p.stelle) {
        Some(Stelle::Wert(_)) => Mass::Linear,
        Some(Stelle::Faktor(_)) => Mass::Log,
        None => mass_von(&v.verzeichnis, &v.ueber),
    }
}

/// Ob die Größe des Verlaufs eine Wertemenge hat: dann Punkte statt Linie, Achse mit den
/// Werten, keine Tragweite, und der gezogene Punkt rastet.
#[must_use]
pub fn ueber_menge(v: &VerlaufAntwort) -> bool {
    v.verzeichnis
        .groesse(&v.ueber)
        .is_some_and(|g| !g.menge.ist_stetig())
}

/// Punkte (x, y) der k-ten Gesuchten, die auf den Achsen liegen können, aufsteigend in x.
#[must_use]
pub fn kurve(v: &VerlaufAntwort, k: usize, mx: Mass, my: Mass) -> Vec<(f64, f64)> {
    let mut werte: Vec<(f64, f64)> = v
        .punkte
        .iter()
        .filter_map(|p| p.werte.get(k).map(|y| (p.x, *y)))
        .filter(|(x, y)| mx.gilt(*x) && my.gilt(*y))
        .collect();
    werte.sort_by(|a, b| a.0.total_cmp(&b.0));
    werte
}

/// Werte der k-ten Gesuchten direkt vor und nach einem Fallwechsel, wenn sie springt.
#[must_use]
pub fn sprung(v: &VerlaufAntwort, wechsel: &Fallwechsel, k: usize) -> Option<(f64, f64)> {
    let davor = *v.punkte.get(wechsel.punkt_unten)?.werte.get(k)?;
    let danach = *v.punkte.get(wechsel.punkt_unten + 1)?.werte.get(k)?;
    ((davor - danach).abs() > 1e-6 * davor.abs().max(danach.abs())).then_some((davor, danach))
}

/// Maß eines Nachweises an einem Punkt mit der Grenze bei null, positiv verletzt.
fn ueberschuss(n: Nachweiswert) -> Option<f64> {
    match n {
        Nachweiswert::Auslastung(a) if a > 0.0 && a.is_finite() => Some(a.ln()),
        Nachweiswert::Abstand(d) if d.is_finite() => Some(-d),
        Nachweiswert::Auslastung(_) | Nachweiswert::Abstand(_) | Nachweiswert::NichtBewertbar => {
            None
        }
    }
}

/// Bereiche von x, in denen ein Nachweis verletzt ist (Name, von, bis), zwischen den
/// Kreuzungen der Grenze im Maß der x-Achse eingeschätzt.
#[must_use]
pub fn verletzte_strecken(v: &VerlaufAntwort, mx: Mass) -> Vec<(String, f64, f64)> {
    let menge = ueber_menge(v);
    let mut strecken = Vec::new();
    for (j, name) in v.nachweise.iter().enumerate() {
        let mut punkte: Vec<(f64, f64)> = v
            .punkte
            .iter()
            .filter_map(|p| Some((p.x, ueberschuss(*p.nachweise.get(j)?)?)))
            .filter(|(x, _)| mx.gilt(*x))
            .collect();
        punkte.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Über einer Wertemenge gibt es zwischen zwei Werten nichts: die Grenze liegt mittig.
        let kreuzung = |a: (f64, f64), b: (f64, f64)| {
            let t = if menge { 0.5 } else { -a.1 / (b.1 - a.1) };
            mx.her(mx.hin(a.0) + t * (mx.hin(b.0) - mx.hin(a.0)))
        };
        let mut anfang: Option<f64> = None;
        let mut vorher: Option<(f64, f64)> = None;
        for &p in &punkte {
            let verletzt = p.1 > 0.0;
            match (vorher, anfang, verletzt) {
                (None, _, true) => anfang = Some(p.0),
                (Some(a), None, true) => anfang = Some(kreuzung(a, p)),
                (Some(a), Some(von), false) => {
                    strecken.push((name.to_string(), von, kreuzung(a, p)));
                    anfang = None;
                }
                _ => {}
            }
            vorher = Some(p);
        }
        if let (Some(von), Some(letzter)) = (anfang, vorher) {
            strecken.push((name.to_string(), von, letzter.0));
        }
    }
    strecken
}

/// Art einer senkrechten Marke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Markenart {
    /// Grenze eines Nachweises.
    Uebergang,
    /// Fallwechsel.
    Fallwechsel,
    /// Ende einer unvollständigen Seite.
    Ende,
}

impl Markenart {
    /// CSS-Klasse.
    #[must_use]
    pub const fn klasse(self) -> &'static str {
        match self {
            Self::Uebergang => "uebergang",
            Self::Fallwechsel => "fallwechsel",
            Self::Ende => "ende",
        }
    }
}

/// Eine senkrechte Linie mit Beschriftung am oberen Bildrand.
#[derive(Debug, Clone, PartialEq)]
pub struct Marke {
    /// Lage der Linie.
    pub x: f64,
    /// Kurze Beschriftung.
    pub text: String,
    /// Der Satz dazu.
    pub titel: String,
    /// Art.
    pub art: Markenart,
    /// Linker Rand der Beschriftung.
    pub text_x: f64,
    /// Grundlinie der Beschriftung.
    pub text_y: f64,
}

/// Legt die Beschriftungen von links nach rechts in Zeilen: rechts der Linie, am rechten
/// Rand links davon; kommt eine vorige in derselben Zeile zu nahe, eine Zeile tiefer.
pub fn staffeln(marken: &mut [Marke], rechts: f64) {
    marken.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut zeilen: Vec<f64> = Vec::new();
    for m in marken.iter_mut() {
        let breite = textbreite(&m.text);
        let links = if m.x + 3.0 + breite > rechts {
            m.x - 3.0 - breite
        } else {
            m.x + 3.0
        };
        let zeile = if let Some(i) = zeilen.iter().position(|r| links > r + 4.0) {
            if let Some(r) = zeilen.get_mut(i) {
                *r = links + breite;
            }
            i
        } else {
            zeilen.push(links + breite);
            zeilen.len() - 1
        };
        m.text_x = links;
        m.text_y = OBEN + 12.0 + 13.0 * crate::format::anzahl_f64(zeile);
    }
}

/// Eine Linie des Gitters mit Beschriftung.
#[derive(Debug, Clone, PartialEq)]
pub struct Strich {
    /// Lage in Pixeln (x für senkrechte, y für waagerechte).
    pub px: f64,
    /// Beschriftung (leer: keine).
    pub text: String,
}

/// Wo der Zeiger im Streifen auf die Kurve trifft.
#[derive(Debug, Clone, PartialEq)]
pub struct Lage {
    /// Abbildung der x-Achse.
    pub lx: Achse,
    /// Abbildung der y-Achse.
    pub ly: Achse,
    /// Maß der gezeigten x-Achse.
    pub mx: Mass,
    /// Maß der gezeigten y-Achse.
    pub my: Mass,
    /// Die Kurve, aufsteigend in x.
    pub kurve: Vec<(f64, f64)>,
    /// Die Kurven der anderen Lösungen (Name, Punkte aufsteigend in x).
    pub aeste: Vec<(String, Vec<(f64, f64)>)>,
    /// Über einer Wertemenge rastet der Punkt auf die Werte der Kurve.
    pub rastet: bool,
    /// Rechte Kante der Zeichenfläche.
    pub rechts: f64,
}

impl Lage {
    /// Wert von x zur Pixelspalte, nie über ein Ende der Kurve hinaus; über einer
    /// Wertemenge der nächste Wert der Kurve.
    #[must_use]
    pub fn x_bei(&self, px: f64) -> Option<f64> {
        let (erster, letzter) = (self.kurve.first()?, self.kurve.last()?);
        if self.rastet {
            return self
                .kurve
                .iter()
                .min_by(|a, b| {
                    (self.lx.px(a.0) - px)
                        .abs()
                        .total_cmp(&(self.lx.px(b.0) - px).abs())
                })
                .map(|p| p.0);
        }
        Some(
            self.lx
                .wert(px.clamp(LINKS, self.rechts))
                .clamp(erster.0, letzter.0),
        )
    }

    /// Der Punkt der Kurve bei x in Pixeln, mit dem Wert dort.
    #[must_use]
    pub fn punkt(&self, x: f64) -> Option<(f64, f64, f64)> {
        let y = auf_kurve(&self.kurve, x, self.mx, self.my)?;
        Some((self.lx.px(x), self.ly.px(y), y))
    }
}

/// Ausschnitt der x-Achse nach Ziehen um `dx` Pixel: Der gegriffene Wert folgt dem Zeiger.
#[must_use]
pub fn verschoben(lx: Achse, rechts: f64, dx: f64) -> (f64, f64) {
    (lx.wert(LINKS - dx), lx.wert(rechts - dx))
}

/// Ausschnitt der x-Achse nach Zoomen um `faktor` (> 1 hinein) um die Pixelspalte `px`:
/// Der Wert dort bleibt stehen.
#[must_use]
pub fn gezoomt(lx: Achse, rechts: f64, px: f64, faktor: f64) -> (f64, f64) {
    (
        lx.wert(px + (LINKS - px) / faktor),
        lx.wert(px + (rechts - px) / faktor),
    )
}

/// Ausschnitt einer y-Achse nach Zoomen um `faktor` (> 1 hinein) um die Pixelzeile `py`:
/// Der Wert dort bleibt stehen. Aufsteigend (kleinster Wert zuerst).
#[must_use]
pub fn y_gezoomt(ly: Achse, py: f64, faktor: f64) -> (f64, f64) {
    let (a, b) = ly.strecke();
    let (u, o) = (
        ly.wert(py + (a - py) / faktor),
        ly.wert(py + (b - py) / faktor),
    );
    (u.min(o), u.max(o))
}

/// Ausschnitt einer y-Achse nach Verschieben um `dy` Pixel nach unten (die Kurve folgt dem
/// Zeiger). Aufsteigend.
#[must_use]
pub fn y_verschoben(ly: Achse, dy: f64) -> (f64, f64) {
    let (a, b) = ly.strecke();
    let (u, o) = (ly.wert(a - dy), ly.wert(b - dy));
    (u.min(o), u.max(o))
}

/// Ein Ausschnitt in den Bereich der Größe geschoben (`unten`, `oben`, offen: `None`); ist
/// er breiter als der Bereich, füllt er ihn. Auf logarithmischem Maß bleibt er positiv.
#[must_use]
pub fn begrenzt(
    mass: Mass,
    (von, bis): (f64, f64),
    unten: Option<f64>,
    oben: Option<f64>,
) -> Option<(f64, f64)> {
    let grenze =
        |g: Option<f64>, offen: f64| g.filter(|g| mass.gilt(*g)).map_or(offen, |g| mass.hin(g));
    let (gu, go) = (
        grenze(unten, f64::NEG_INFINITY),
        grenze(oben, f64::INFINITY),
    );
    let (mut lo, mut hi) = (mass.hin(von.min(bis)), mass.hin(von.max(bis)));
    if !(lo.is_finite() && hi.is_finite() && hi > lo) {
        return None;
    }
    let breite = hi - lo;
    if lo < gu {
        lo = gu;
        hi = (gu + breite).min(go);
    }
    if hi > go {
        hi = go;
        lo = (go - breite).max(gu);
    }
    (hi > lo).then(|| (mass.her(lo), mass.her(hi)))
}

/// Was neben dem Verlauf selbst in einen Streifen gehört.
#[derive(Debug, Clone, Default)]
pub struct Beiwerk<'a> {
    /// Die Kurve vor dem Verstellen einer anderen Größe (blass).
    pub blass: Option<&'a VerlaufAntwort>,
    /// Die Verläufe auf den Ästen anderer Lösungen (Name, Verlauf), gestrichelt gezeichnet.
    pub aeste: Vec<(String, &'a VerlaufAntwort)>,
    /// Die Äste sind die letzten gerechneten, nicht die zur jetzigen Frage (blass zeichnen).
    pub aeste_blass: bool,
    /// Bereich der Frage über x: von, bis, schlechteste Stelle.
    pub bereich: Option<(f64, f64, Option<f64>)>,
    /// Schlauch der unsicheren Größen: je Stelle (x, kleinster, größter).
    pub schlauch: Vec<(f64, f64, f64)>,
    /// Fester Ausschnitt der x-Achse (von, bis), gezogen oder gezoomt; sonst passt sich die
    /// Achse den Punkten an.
    pub sicht: Option<(f64, f64)>,
    /// Fester Ausschnitt der y-Achse (von, bis), gezogen oder gezoomt; sonst folgt die Achse
    /// den Daten.
    pub sicht_y: Option<(f64, f64)>,
}

/// Ein Streifen: alles, was gezeichnet wird, in Pixeln.
#[derive(Debug, Clone, PartialEq)]
pub struct Streifenbild {
    /// Größe.
    pub rahmen: Rahmen,
    /// Senkrechte Gitterlinien mit Beschriftung (nur am untersten Streifen).
    pub senkrecht: Vec<Strich>,
    /// Waagerechte Gitterlinien mit Beschriftung.
    pub waagerecht: Vec<Strich>,
    /// Lage der Nulllinie (lineare y-Achse).
    pub null: Option<f64>,
    /// Tragweite der Kurzform (x von, bis).
    pub tragweite: Option<(f64, f64)>,
    /// Verletzte Strecken (Name, x von, bis).
    pub verletzt: Vec<(String, f64, f64)>,
    /// Bereich der Frage (x von, bis) und schlechteste Stelle.
    pub bereich: Option<(f64, f64, Option<f64>)>,
    /// Schlauch als Polygon.
    pub schlauch: Option<String>,
    /// Blasse Kurve vor dem Verstellen.
    pub blass: Option<String>,
    /// Kurzform durch den Ort.
    pub kurzform: Option<String>,
    /// Die Äste anderer Lösungen (gestrichelt).
    pub aeste: Vec<Astbild>,
    /// Wo Haupt- und Nebenast zusammenlaufen und enden.
    pub umkehr: Vec<Umkehr>,
    /// Die Kurve in Stücken (an Sprüngen unterbrochen).
    pub stuecke: Vec<String>,
    /// Über einer Wertemenge: je erlaubtem Wert ein Punkt.
    pub stufen: Vec<(f64, f64)>,
    /// Senkrechte Marken.
    pub marken: Vec<Marke>,
    /// Hinweise in der leeren Fläche neben einer vorzeitig endenden Seite.
    pub leer: Vec<Leerhinweis>,
    /// Der Ort.
    pub ort: (f64, f64),
    /// Titel der x-Achse (nur am untersten Streifen).
    pub x_titel: Option<Groessentitel>,
    /// Titel der y-Achse.
    pub y_titel: Groessentitel,
    /// Zeigerlogik.
    pub lage: Lage,
}

/// Ein Ast mit Name, Verlauf und seiner Kurve der gezeigten Gesuchten.
type Astkurve<'a> = (&'a str, &'a VerlaufAntwort, Vec<(f64, f64)>);

/// Der Ast einer anderen Lösung in einem Streifen.
#[derive(Debug, Clone, PartialEq)]
pub struct Astbild {
    /// Name ("Lösung 2").
    pub name: String,
    /// Blass: nicht zur jetzigen Frage gerechnet.
    pub blass: bool,
    /// Die Kurve in Stücken (an Sprüngen unterbrochen).
    pub stuecke: Vec<String>,
    /// Pixel des Ortes dieses Astes (x, y), wenn er im Bild liegt.
    pub ort: (f64, f64),
}

/// Eine Stelle, an der zwei Äste am selben Punkt enden: der Umkehrpunkt.
#[derive(Debug, Clone, PartialEq)]
pub struct Umkehr {
    /// Lage (x, y) in Pixeln.
    pub px: (f64, f64),
    /// Kurze Beschriftung mit dem Wert.
    pub text: String,
    /// Der Satz dazu.
    pub titel: String,
    /// Ob der Umkehrpunkt am oberen Ende der Achse liegt (die Beschriftung steht dann rechts
    /// des Punkts, in der leeren Fläche dahinter).
    pub oben: bool,
}

/// Warum neben der Kurve keine Lösung steht: in der Mitte der leeren Fläche einer Seite,
/// die vor dem Rand des Bilds endet.
#[derive(Debug, Clone, PartialEq)]
pub struct Leerhinweis {
    /// Mitte der Fläche (x).
    pub x: f64,
    /// Grundlinie der ersten Zeile.
    pub y: f64,
    /// Zeilen des kurzen Grunds.
    pub zeilen: Vec<String>,
    /// Der ganze Satz für den Tooltip.
    pub titel: String,
}

/// Schmalste leere Fläche, in der ein [`Leerhinweis`] steht.
const LEER_MIN: f64 = 70.0;

/// Achsentitel für `breite` Pixel: bei Platzmangel nur die Beschreibung gekürzt.
#[must_use]
pub fn titel_in(v: &Verzeichnis, name: &GroesseName, breite: f64) -> Groessentitel {
    let g = v.groesse(name);
    let e = crate::format::einheit_schoen(g.map_or("", |g| g.einheit.as_str()));
    groessentitel(
        g.map_or("", |g| g.beschreibung.as_str()),
        name.als_str(),
        &e,
        breite,
    )
}

/// Punkte am Rand leerer Seiten, damit die x-Achse so weit reicht wie die andere Seite.
fn weitere_x(
    v: &VerlaufAntwort,
    (mx, x0, y0): (Mass, f64, f64),
    werte: &[(f64, f64)],
    beiwerk: &Beiwerk<'_>,
) -> Vec<(f64, f64)> {
    // Nie über den Bereich der Größe hinaus (auch einseitig offen): dort gibt es nichts.
    let (unten, oben) = v
        .verzeichnis
        .groesse(&v.ueber)
        .and_then(|g| g.bereich)
        .map_or((None, None), |g| (g.unten, g.oben));
    leere_seiten(v, mx, x0, werte)
        .into_iter()
        .filter(|_| beiwerk.sicht.is_none() && !ueber_menge(v))
        .map(|x| {
            x.max(unten.unwrap_or(f64::NEG_INFINITY))
                .min(oben.unwrap_or(f64::INFINITY))
        })
        .filter(|x| mx.gilt(*x))
        .map(|x| (x, y0))
        .collect()
}

/// Die blasse Kurve derselben Größe vor dem Verstellen, falls es sie gibt.
fn blasse_kurve(
    v: &VerlaufAntwort,
    gesucht: &GroesseName,
    (mx, my): (Mass, Mass),
    beiwerk: &Beiwerk<'_>,
) -> Option<Vec<(f64, f64)>> {
    let b = beiwerk.blass.filter(|b| b.ueber == v.ueber && *b != v)?;
    let j = b.gesucht.iter().position(|h| h == gesucht)?;
    Some(kurve(b, j, mx, my))
}

/// Das Bild der k-ten Gesuchten. `None`, wenn die Werte nicht auf die Achsen passen (etwa
/// nicht positiv bei logarithmischen Achsen); dann zeigt die Ansicht nur die Zahlen.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "ein Streifen setzt sich aus vielen Teilen zusammen, die dieselben Achsen teilen"
)]
pub fn streifenbild(
    v: &VerlaufAntwort,
    k: usize,
    r: Rahmen,
    linear: bool,
    beiwerk: &Beiwerk<'_>,
) -> Option<Streifenbild> {
    let gesucht = v.gesucht.get(k)?;
    // Maß der Größen (darin ist der Einfluss die Steigung) und Maß der gezeigten Achsen.
    let (mx0, my0) = (mass_x(v), mass_von(&v.verzeichnis, gesucht));
    let (mx, my) = if linear {
        (Mass::Linear, Mass::Linear)
    } else {
        (mx0, my0)
    };
    let werte = kurve(v, k, mx, my);
    let blass = blasse_kurve(v, gesucht, (mx, my), beiwerk);
    let ast_kurven: Vec<Astkurve<'_>> = beiwerk
        .aeste
        .iter()
        .filter(|(_, a)| a.ueber == v.ueber)
        .filter_map(|(n, a)| {
            let j = a.gesucht.iter().position(|h| h == gesucht)?;
            Some((n.as_str(), *a, kurve(a, j, mx, my)))
        })
        .collect();
    let alle = || {
        werte
            .iter()
            .chain(blass.iter().flatten())
            .chain(ast_kurven.iter().flat_map(|(_, _, w)| w.iter()))
    };
    let (x0, y0) = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.werte.get(k).map(|y| (p.x, *y)))
        .filter(|(x, y)| mx.gilt(*x) && my.gilt(*y))?;
    // Endet eine Seite vorzeitig, reicht die x-Achse ohne gewählten Ausschnitt so weit wie
    // die andere Seite: Die leere Fläche zeigt, dass dort keine Lösung ist, und warum.
    let weiter = weitere_x(v, (mx, x0, y0), &werte, beiwerk);
    let sicht = beiwerk
        .sicht
        .or_else(|| nachweis_sicht(v, mx, x0, alle().chain(weiter.iter()).map(|w| w.0)));
    let (lx, ly) = achsen(
        sicht,
        beiwerk.sicht_y,
        (mx, my),
        || alle().chain(weiter.iter()),
        r,
    )?;
    let innen = |px: f64| (LINKS - 0.5..=r.rechts() + 0.5).contains(&px);
    let menge = ueber_menge(v);
    let px = |(x, y): (f64, f64)| (lx.px(x), ly.px(y));

    let stuecke = kurvenstuecke(v, k, &werte, px);
    let gerade = kurzform(v, k, (x0, y0), (mx0, my0), lx, ly);

    let tragweite = (!menge)
        .then(|| v.tragweiten.iter().find(|t| &t.gesucht == gesucht))
        .flatten()
        .map(|t| {
            let rand = |g: Tragweitengrenze, ende: f64| match g {
                Tragweitengrenze::Bei(s) => lx.px(s.x(x0)),
                Tragweitengrenze::BisRandDesVerlaufs => ende,
            };
            (
                rand(t.unten, LINKS).max(LINKS),
                rand(t.oben, r.rechts()).min(r.rechts()),
            )
        });

    let verletzt = verletzte_strecken(v, lx.mass)
        .into_iter()
        .map(|(n, a, b)| (n, lx.px(a).max(LINKS), lx.px(b).min(r.rechts())))
        .collect();

    let (mut senkrecht, waagerecht) = gitter(lx, ly, menge.then_some(werte.as_slice()), r);
    senkrecht.retain(|s| innen(s.px));
    let mut marken = marken(v, lx, x0, &werte);
    marken.retain(|m| innen(m.x));
    staffeln(&mut marken, r.rechts());

    let schlauch = schlauch(&beiwerk.schlauch, lx, ly);
    let aeste = astbilder(&ast_kurven, gesucht, (mx, my), px, beiwerk.aeste_blass);
    let umkehr = umkehrpunkte(v, k, &ast_kurven, (mx, my), (lx, ly), r);
    let leer = leerhinweise(v, lx, &werte, r, &umkehr);
    // Am Umkehrpunkt sagt dessen Marke alles; die Marke "nicht lösbar" daneben entfällt.
    marken.retain(|m| {
        m.art != Markenart::Ende
            || umkehr
                .iter()
                .all(|u| (m.x - u.px.0).abs() > UMKEHR_MARKE_NAEHE)
    });

    Some(Streifenbild {
        rahmen: r,
        senkrecht,
        waagerecht,
        null: (my == Mass::Linear).then(|| ly.px(0.0)),
        tragweite,
        verletzt,
        bereich: bereich_px(beiwerk.bereich, lx, r),
        schlauch,
        blass: blass.map(|b| punkte(b.into_iter().map(px))),
        kurzform: (!menge).then_some(gerade),
        aeste: if menge { Vec::new() } else { aeste },
        umkehr: if menge { Vec::new() } else { umkehr },
        stuecke: if menge {
            Vec::new()
        } else {
            stuecke
                .into_iter()
                .filter(|s| !s.is_empty())
                .map(punkte)
                .collect()
        },
        stufen: if menge {
            werte.iter().map(|&p| px(p)).collect()
        } else {
            Vec::new()
        },
        marken,
        leer,
        ort: px((x0, y0)),
        x_titel: r
            .x_beschriftet
            .then(|| titel_in(&v.verzeichnis, &v.ueber, r.rechts() - LINKS)),
        y_titel: titel_in(&v.verzeichnis, gesucht, r.breite - LINKS - 4.0),
        lage: Lage {
            lx,
            ly,
            mx,
            my,
            kurve: werte,
            aeste: ast_kurven
                .into_iter()
                .map(|(n, _, w)| (n.to_owned(), w))
                .collect(),
            rastet: menge,
            rechts: r.rechts(),
        },
    })
}

/// Wie nah (in Pixeln) eine Marke "Ende der Seite" an einem Umkehrpunkt liegen muss, um
/// durch dessen Marke ersetzt zu werden.
const UMKEHR_MARKE_NAEHE: f64 = 14.0;

/// Wie weit (in Anteilen der Breite der x-Achse) die Enden zweier Äste auseinanderliegen
/// dürfen und noch derselbe Umkehrpunkt sind.
const UMKEHR_NAEHE: f64 = 0.02;

/// Die gestrichelten Bilder der Äste in Pixeln.
fn astbilder(
    aeste: &[Astkurve<'_>],
    gesucht: &GroesseName,
    (mx, my): (Mass, Mass),
    px: impl Fn((f64, f64)) -> (f64, f64) + Copy,
    blass: bool,
) -> Vec<Astbild> {
    aeste
        .iter()
        .map(|(name, ast, werte)| {
            let j = ast.gesucht.iter().position(|h| h == gesucht);
            Astbild {
                name: (*name).to_owned(),
                blass,
                stuecke: j
                    .map(|j| kurvenstuecke(ast, j, werte, px))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|stueck| !stueck.is_empty())
                    .map(punkte)
                    .collect(),
                ort: ast
                    .punkte
                    .get(ast.ort)
                    .and_then(|p| Some((p.x, *p.werte.get(j?)?)))
                    .filter(|(x, y)| mx.gilt(*x) && my.gilt(*y))
                    .map_or((f64::NAN, f64::NAN), px),
            }
        })
        .collect()
}

/// Ob eine Seite vor ihrem Rand endet (Ast endet oder nicht lösbar).
fn endet_vorzeitig(e: &VerlaufEnde) -> bool {
    matches!(
        e,
        VerlaufEnde::AstEndet { .. } | VerlaufEnde::NichtLoesbar { .. }
    )
}

/// Die Umkehrpunkte: Enden Haupt- und Nebenast auf derselben Seite an derselben Stelle,
/// laufen beide dort zusammen; dahinter ist nichts lösbar.
fn umkehrpunkte(
    haupt: &VerlaufAntwort,
    nr: usize,
    aeste: &[Astkurve<'_>],
    (mx, my): (Mass, Mass),
    (lx, ly): (Achse, Achse),
    rahmen: Rahmen,
) -> Vec<Umkehr> {
    let (Some(gesucht), Some(erster), Some(letzter)) = (
        haupt.gesucht.get(nr),
        haupt.punkte.first(),
        haupt.punkte.last(),
    ) else {
        return Vec::new();
    };
    let breite = (mx.hin(letzter.x) - mx.hin(erster.x)).abs();
    let mut aus = Vec::new();
    for oben in [false, true] {
        fn ende(a: &VerlaufAntwort, oben: bool) -> &VerlaufEnde {
            if oben { &a.ende_oben } else { &a.ende_unten }
        }
        fn rand(a: &VerlaufAntwort, oben: bool) -> Option<&Verlaufspunkt> {
            if oben {
                a.punkte.last()
            } else {
                a.punkte.first()
            }
        }
        if !endet_vorzeitig(ende(haupt, oben)) {
            continue;
        }
        let Some(spitze) = rand(haupt, oben) else {
            continue;
        };
        for (_, a, _) in aeste {
            let Some(j) = a.gesucht.iter().position(|h| h == gesucht) else {
                continue;
            };
            let (Some(p), true) = (rand(a, oben), endet_vorzeitig(ende(a, oben))) else {
                continue;
            };
            if !(mx.gilt(p.x) && mx.gilt(spitze.x))
                || (mx.hin(p.x) - mx.hin(spitze.x)).abs() > UMKEHR_NAEHE * breite
            {
                continue;
            }
            let (Some(&y1), Some(&y2)) = (spitze.werte.get(nr), p.werte.get(j)) else {
                continue;
            };
            let y = 0.5 * (y1 + y2);
            if !my.gilt(y) {
                continue;
            }
            let einheit = |n: &GroesseName| {
                haupt
                    .verzeichnis
                    .groesse(n)
                    .map_or(String::new(), |g| g.einheit.clone())
            };
            let wert = crate::format::mit_einheit(y, &einheit(gesucht), 3);
            let bei = crate::format::mit_einheit(spitze.x, &einheit(&haupt.ueber), 3);
            let achse = haupt.ueber.als_str();
            let (px, py) = (lx.px(spitze.x), ly.px(y));
            if (LINKS - 0.5..=rahmen.rechts() + 0.5).contains(&px)
                && !aus.iter().any(|u: &Umkehr| (u.px.0 - px).abs() < 1.0)
            {
                aus.push(Umkehr {
                    px: (px, py),
                    text: t!(
                        format!("Umkehrpunkt bei {achse} = {bei}"),
                        format!("turning point at {achse} = {bei}")
                    ),
                    titel: t!(
                        format!("Umkehrpunkt bei {} = {bei}: {} = {wert}. Beide Lösungen laufen hier zusammen, dahinter ist nichts lösbar.", haupt.ueber, gesucht),
                        format!("Turning point at {} = {bei}: {} = {wert}. Both solutions meet here, beyond it nothing is solvable.", haupt.ueber, gesucht)
                    ),
                    oben,
                });
            }
        }
    }
    aus
}

/// Zusätzliche x-Werte für die Achse: Endet eine Seite vorzeitig, ihr Spiegelbild der
/// anderen Seite um den Ort `x0` (im Maß `mx`); sind beide kurz, eine Dekade bzw. `|x0|`.
fn leere_seiten(v: &VerlaufAntwort, mx: Mass, x0: f64, werte: &[(f64, f64)]) -> Vec<f64> {
    let kurz_unten = ende_kurz(v, &v.ende_unten).is_some();
    let kurz_oben = ende_kurz(v, &v.ende_oben).is_some();
    if !(kurz_unten || kurz_oben) || !mx.gilt(x0) {
        return Vec::new();
    }
    let m0 = mx.hin(x0);
    let (mut a, mut b) = (m0, m0);
    for &(x, _) in werte.iter().filter(|(x, _)| mx.gilt(*x)) {
        a = a.min(mx.hin(x));
        b = b.max(mx.hin(x));
    }
    let mut spanne = (b - m0).max(m0 - a);
    if spanne <= f64::EPSILON * m0.abs().max(1.0) {
        spanne = match mx {
            Mass::Log => std::f64::consts::LN_10,
            Mass::Linear => x0.abs().max(1.0),
        };
    }
    let mut aus = Vec::new();
    if kurz_unten && m0 - spanne < a {
        aus.push(mx.her(m0 - spanne));
    }
    if kurz_oben && m0 + spanne > b {
        aus.push(mx.her(m0 + spanne));
    }
    aus
}

/// Je vorzeitig endender Seite mit genug leerer Fläche daneben ein [`Leerhinweis`].
fn leerhinweise(
    v: &VerlaufAntwort,
    lx: Achse,
    werte: &[(f64, f64)],
    r: Rahmen,
    umkehr: &[Umkehr],
) -> Vec<Leerhinweis> {
    let (Some(erster), Some(letzter)) = (werte.first(), werte.last()) else {
        return Vec::new();
    };
    let mitte_y = f64::midpoint(OBEN, r.unten());
    [
        (&v.ende_unten, LINKS, lx.px(erster.0).max(LINKS), false),
        (
            &v.ende_oben,
            lx.px(letzter.0).min(r.rechts()),
            r.rechts(),
            true,
        ),
    ]
    .into_iter()
    .filter_map(|(ende, a, b, oben)| {
        let nach_umkehr = umkehr.iter().any(|u| u.oben == oben);
        let grund = if nach_umkehr {
            t!(
                "Jenseits des Umkehrpunkts keine Lösung",
                "No solution beyond the turning point"
            )
            .to_owned()
        } else {
            ende_kurz(v, ende)?
        };
        let breite = b - a;
        if breite < LEER_MIN {
            return None;
        }
        let zeichen = ((breite - 12.0) / textbreite("x")).floor().max(8.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "Zeichenzahl ist klein und positiv"
        )]
        let zeilen = zeilen(&grund, zeichen as usize);
        let hoehe = 14.0 * crate::format::anzahl_f64(zeilen.len());
        Some(Leerhinweis {
            x: f64::midpoint(a, b),
            y: mitte_y - 0.5 * hoehe + 11.0,
            zeilen,
            titel: if nach_umkehr {
                grund.clone()
            } else {
                ende_text(v, ende, oben).unwrap_or(grund)
            },
        })
    })
    .collect()
}

/// Der Bereich der Frage (von, bis, schlechteste Stelle) in Pixeln, auf die Zeichenfläche
/// begrenzt; die Stelle nur, wenn sie darauf liegt.
fn bereich_px(
    bereich: Option<(f64, f64, Option<f64>)>,
    lx: Achse,
    r: Rahmen,
) -> Option<(f64, f64, Option<f64>)> {
    let mx = lx.mass;
    let (a, b, s) = bereich.filter(|(a, b, _)| mx.gilt(*a) && mx.gilt(*b))?;
    let rand = |px: f64| px.clamp(LINKS, r.rechts());
    let s = s
        .filter(|s| mx.gilt(*s))
        .map(|s| lx.px(s))
        .filter(|px| (LINKS - 0.5..=r.rechts() + 0.5).contains(px));
    Some((rand(lx.px(a)), rand(lx.px(b)), s))
}

/// Vorgabe-Ausschnitt der x-Achse aus den Nachweisgrenzen: Kippt ein Nachweis auf einer Seite
/// des Orts, reicht die Achse dort nur ein Viertel des Abstands über die (äußerste) Grenze
/// hinaus, nicht bis zum Rand der gerechneten Spanne. `None`, wenn das nichts kürzt.
fn nachweis_sicht(
    v: &VerlaufAntwort,
    mx: Mass,
    x0: f64,
    xs: impl Iterator<Item = f64>,
) -> Option<(f64, f64)> {
    if !mx.gilt(x0) || ueber_menge(v) {
        return None;
    }
    let m0 = mx.hin(x0);
    let (mut a, mut b) = (m0, m0);
    for m in xs.filter(|x| mx.gilt(*x)).map(|x| mx.hin(x)) {
        a = a.min(m);
        b = b.max(m);
    }
    let kreuzungen = |oben: bool| {
        v.uebergaenge
            .iter()
            .filter_map(|u| match if oben { u.oben } else { u.unten } {
                Kreuzung::Bei(s) => Some(s.x(x0)),
                _ => None,
            })
            .filter(|x| mx.gilt(*x))
            .map(|x| mx.hin(x))
            .filter(|m| if oben { *m > m0 } else { *m < m0 })
            .reduce(|p, q| if oben { p.max(q) } else { p.min(q) })
    };
    let (mut lo, mut hi) = (a, b);
    if let Some(m) = kreuzungen(true) {
        hi = hi.min(m + 0.25 * (m - m0));
    }
    if let Some(m) = kreuzungen(false) {
        lo = lo.max(m - 0.25 * (m0 - m));
    }
    ((lo > a || hi < b) && hi > lo).then(|| (mx.her(lo), mx.her(hi)))
}

/// Die Achsen eines Streifens: x fest im Ausschnitt `sicht` oder um alle Punkte, y um die
/// Punkte im Ausschnitt (ohne Punkt dort: um alle).
fn achsen<'a, I: Iterator<Item = &'a (f64, f64)>>(
    sicht: Option<(f64, f64)>,
    sicht_y: Option<(f64, f64)>,
    (mx, my): (Mass, Mass),
    alle: impl Fn() -> I,
    r: Rahmen,
) -> Option<(Achse, Achse)> {
    let fest = sicht.and_then(|(a, b)| Achse::fest(mx, a.min(b), a.max(b), LINKS, r.rechts()));
    let lx = match fest {
        Some(lx) => lx,
        None => Achse::neu(mx, alle().map(|w| w.0), false, LINKS, r.rechts())?,
    };
    let drin = |w: &&(f64, f64)| fest.is_none_or(|l| (l.unten()..=l.oben()).contains(&w.0));
    let fest_y = sicht_y.and_then(|(a, b)| Achse::fest(my, a.min(b), a.max(b), r.unten(), OBEN));
    let ly = if let Some(ly) = fest_y {
        ly
    } else if alle().any(|w| drin(&w)) {
        Achse::neu(my, alle().filter(drin).map(|w| w.1), true, r.unten(), OBEN)?
    } else {
        Achse::neu(my, alle().map(|w| w.1), true, r.unten(), OBEN)?
    };
    Some((lx, ly))
}

/// Die Kurve der k-ten Gesuchten in Pixeln, an einem Sprung unterbrochen.
fn kurvenstuecke(
    v: &VerlaufAntwort,
    k: usize,
    werte: &[(f64, f64)],
    px: impl Fn((f64, f64)) -> (f64, f64),
) -> Vec<Vec<(f64, f64)>> {
    let spruenge: Vec<f64> = v
        .fallwechsel
        .iter()
        .filter(|w| sprung(v, w, k).is_some())
        .filter_map(|w| v.punkte.get(w.punkt_unten + 1).map(|p| p.x))
        .collect();
    let mut stuecke: Vec<Vec<(f64, f64)>> = vec![Vec::new()];
    for &p in werte {
        if spruenge.contains(&p.0) && stuecke.last().is_some_and(|s| !s.is_empty()) {
            stuecke.push(Vec::new());
        }
        if let Some(s) = stuecke.last_mut() {
            s.push(px(p));
        }
    }
    stuecke
}

/// Die Kurzform durch den Ort `(x0, y0)` mit dem Einfluss dort: im Maß der Größen
/// `(mx0, my0)` eine Gerade, auf anders gezeigten Achsen in Stücken.
fn kurzform(
    v: &VerlaufAntwort,
    k: usize,
    (x0, y0): (f64, f64),
    (mx0, my0): (Mass, Mass),
    lx: Achse,
    ly: Achse,
) -> String {
    let (mx, my) = (lx.mass, ly.mass);
    let steigung = v
        .punkte
        .get(v.ort)
        .and_then(|p| p.einfluesse.get(k))
        .map_or(0.0, |e| e.wert);
    let form = |x: f64| my0.her(my0.hin(y0) + steigung * (mx0.hin(x) - mx0.hin(x0)));
    let (xa, xb) = (lx.unten(), lx.oben());
    let teile: u32 = if (mx, my) == (mx0, my0) { 1 } else { 60 };
    punkte(
        (0..=teile)
            .map(|i| {
                let t = f64::from(i) / f64::from(teile);
                mx.her(mx.hin(xa) + t * (mx.hin(xb) - mx.hin(xa)))
            })
            .filter(|&x| mx0.gilt(x))
            .map(|x| (x, form(x)))
            .filter(|&(_, y)| y.is_finite() && my.gilt(y))
            .map(|(x, y)| (lx.px(x), ly.px(y))),
    )
}

/// Gitterlinien: über einer Menge die Werte (höchstens 16 beschriftet), sonst runde
/// Striche; senkrecht nur am untersten Streifen beschriftet.
fn gitter(
    lx: Achse,
    ly: Achse,
    menge: Option<&[(f64, f64)]>,
    r: Rahmen,
) -> (Vec<Strich>, Vec<Strich>) {
    let senkrecht: Vec<Strich> = match menge {
        Some(werte) => {
            let jeder = werte.len().div_ceil(16).max(1);
            werte
                .iter()
                .step_by(jeder)
                .map(|w| Strich {
                    px: lx.px(w.0),
                    text: crate::format::knapp(w.0),
                })
                .collect()
        }
        None => lx
            .striche()
            .into_iter()
            .map(|t| Strich {
                px: lx.px(t.wert),
                text: crate::sprache::dezimal(&t.text),
            })
            .collect(),
    };
    let senkrecht = senkrecht
        .into_iter()
        .map(|s| Strich {
            text: if r.x_beschriftet {
                s.text
            } else {
                String::new()
            },
            ..s
        })
        .collect();
    // Waagerecht so dünn beschriftet, dass die Zahlen sich nicht berühren (flache Streifen).
    let mut zuletzt = f64::INFINITY;
    let mut waagerecht: Vec<Strich> = ly
        .striche()
        .into_iter()
        .map(|t| Strich {
            px: ly.px(t.wert),
            text: crate::sprache::dezimal(&t.text),
        })
        .collect();
    waagerecht.sort_by(|a, b| b.px.total_cmp(&a.px));
    for s in &mut waagerecht {
        if (zuletzt - s.px).abs() < ZEILE_Y {
            s.text.clear();
        } else {
            zuletzt = s.px;
        }
    }
    (senkrecht, waagerecht)
}

/// Der Streubereich als Polygon: oben hin, unten zurück.
fn schlauch(band: &[(f64, f64, f64)], lx: Achse, ly: Achse) -> Option<String> {
    let gilt =
        |(x, lo, hi): &&(f64, f64, f64)| lx.mass.gilt(*x) && ly.mass.gilt(*lo) && ly.mass.gilt(*hi);
    let teil: Vec<&(f64, f64, f64)> = band.iter().filter(gilt).collect();
    (teil.len() >= 2).then(|| {
        punkte(
            teil.iter()
                .map(|(x, _, hi)| (lx.px(*x), ly.px(*hi)))
                .chain(teil.iter().rev().map(|(x, lo, _)| (lx.px(*x), ly.px(*lo)))),
        )
    })
}

/// Senkrechte Marken: Übergang jedes Nachweises, Fallwechsel, Ende jeder unvollständigen
/// Seite (noch ohne Lage der Beschriftung).
fn marken(v: &VerlaufAntwort, lx: Achse, x0: f64, werte: &[(f64, f64)]) -> Vec<Marke> {
    let marke = |x: f64, text: String, titel: String, art: Markenart| Marke {
        x,
        text,
        titel,
        art,
        text_x: 0.0,
        text_y: 0.0,
    };
    let mut marken: Vec<Marke> = Vec::new();
    for (j, u) in v.uebergaenge.iter().enumerate() {
        let name = u.block.to_string();
        for kr in [u.unten, u.oben] {
            match kr {
                Kreuzung::Bei(s) => marken.push(marke(
                    lx.px(s.x(x0)),
                    name.clone(),
                    t!(
                        format!(
                            "{name}: {} bei {}",
                            grenzmass(v, j).grenze(),
                            stelle_text(v, s)
                        ),
                        format!(
                            "{name}: {} at {}",
                            grenzmass(v, j).grenze(),
                            stelle_text(v, s)
                        )
                    ),
                    Markenart::Uebergang,
                )),
                Kreuzung::Zwischen { innen, aussen } => {
                    let (a, b) = (innen.x(x0), aussen.x(x0));
                    marken.push(marke(
                        lx.px(lx.mass.her(0.5 * (lx.mass.hin(a) + lx.mass.hin(b)))),
                        format!("{name} {}", kippt_zwischen(a, b)),
                        format!("{name}: {}", kippt_zwischen(a, b)),
                        Markenart::Uebergang,
                    ));
                }
                Kreuzung::KeinUebergangImVerlauf => {}
            }
        }
    }
    for (i, w) in v.fallwechsel.iter().enumerate() {
        marken.push(marke(
            lx.px(w.stelle.x(x0)),
            wechsel_marke(v, i, w),
            t!(
                format!(
                    "{}: Fallwechsel bei {} von „{}“ zu „{}“",
                    w.block,
                    stelle_text(v, w.stelle),
                    w.von,
                    w.nach
                ),
                format!(
                    "{}: case change at {} from “{}” to “{}”",
                    w.block,
                    stelle_text(v, w.stelle),
                    w.von,
                    w.nach
                )
            ),
            Markenart::Fallwechsel,
        ));
    }
    for (ende, rand, oben) in [
        (&v.ende_unten, werte.first(), false),
        (&v.ende_oben, werte.last(), true),
    ] {
        if let (Some(text), Some((x, _))) = (ende_marke(ende), rand) {
            marken.push(marke(
                lx.px(*x),
                text.to_owned(),
                ende_text(v, ende, oben).unwrap_or_else(|| text.to_owned()),
                Markenart::Ende,
            ));
        }
    }
    marken
}

#[cfg(test)]
pub(in crate::fragen) mod tests {
    use super::*;
    use protokoll::{
        Blockkennung, Einfluss, GroesseInfo, Modellgueltigkeit, Rechenstand, Richtung, VerlaufEnde,
        Verlaufspunkt, Wirkform,
    };

    fn info(n: &str, wertart: Wertart) -> GroesseInfo {
        GroesseInfo {
            name: GroesseName::neu(n),
            einheit: "m".into(),
            beschreibung: String::new(),
            bereich: None,
            wertart,
            herkunft: protokoll::Herkunft::default(),
            menge: protokoll::Wertemenge::default(),
            anschluss: false,
            lauf: protokoll::Laufrolle::Keine,
            formel: None,
            randbedingung_fuer: Vec::new(),
            glied_von: None,
            spalte: None,
        }
    }

    /// y = x² über x von 1 bis 4, Ort bei 2; ein Nachweis mit Auslastung y/9.
    pub(in crate::fragen) fn beispiel() -> VerlaufAntwort {
        let punkte: Vec<Verlaufspunkt> = (0..=30)
            .map(|i| {
                let x = 1.0 + f64::from(i) * 0.1;
                Verlaufspunkt {
                    stelle: Stelle::Faktor(x / 2.0),
                    x,
                    werte: vec![x * x],
                    einfluesse: vec![Einfluss {
                        form: Wirkform::Exponent,
                        wert: 2.0,
                        richtung: Richtung::Steigt,
                    }],
                    nachweise: vec![Nachweiswert::Auslastung(x * x / 9.0)],
                    faelle: Vec::new(),
                }
            })
            .collect();
        let mut verzeichnis = Verzeichnis::default();
        verzeichnis.groessen.push(info("x", Wertart::Positiv));
        verzeichnis.groessen.push(info("y", Wertart::Positiv));
        VerlaufAntwort {
            rechenstand: Rechenstand {
                stand: protokoll::Ordnerstand::ANFANG,
                modell: Modellgueltigkeit::Fehlerfrei,
            },
            ueber: GroesseName::neu("x"),
            gesucht: vec![GroesseName::neu("y")],
            nachweise: vec![Blockkennung::Modell(protokoll::BlockName::neu("Grenze"))],
            nicht_bewertet: Vec::new(),
            punkte,
            ort: 10,
            ende_unten: VerlaufEnde::Vollstaendig,
            ende_oben: VerlaufEnde::BereichVonX,
            tragweiten: Vec::new(),
            uebergaenge: Vec::new(),
            fallbloecke: Vec::new(),
            fallwechsel: Vec::new(),
            verzeichnis,
        }
    }

    /// Zwei Äste, die am oberen Ende zusammenlaufen: gestrichelter Nebenast und eine Marke
    /// "Umkehrpunkt" mit dem Wert; auf dem Fadenkreuz stehen beide Kurven.
    #[test]
    fn zweiter_ast_und_umkehrpunkt() {
        let ende = || VerlaufEnde::AstEndet {
            stelle: Stelle::Faktor(2.1),
            erreicht: Stelle::Faktor(2.0),
            am_rand: Vec::new(),
        };
        let mut haupt = beispiel();
        haupt.ende_oben = ende();
        let mut neben = haupt.clone();
        for p in &mut neben.punkte {
            p.werte = vec![32.0 - p.x * p.x];
        }
        let r = Rahmen {
            breite: 600.0,
            hoehe: 140.0,
            x_beschriftet: true,
        };
        let beiwerk = Beiwerk {
            aeste: vec![("Lösung 2".to_owned(), &neben)],
            ..Beiwerk::default()
        };
        let b = streifenbild(&haupt, 0, r, true, &beiwerk).unwrap();
        assert_eq!(b.aeste.len(), 1);
        assert!(!b.aeste[0].stuecke.is_empty());
        assert_eq!(b.umkehr.len(), 1, "{:?}", b.umkehr);
        assert!(b.umkehr[0].text.contains("x = 4"), "{}", b.umkehr[0].text);
        assert!(b.umkehr[0].titel.contains("16"), "{}", b.umkehr[0].titel);
        assert_eq!(b.lage.aeste.len(), 1);
        // Ohne Nebenast keine Marke.
        let ohne = streifenbild(&haupt, 0, r, true, &Beiwerk::default()).unwrap();
        assert!(ohne.aeste.is_empty() && ohne.umkehr.is_empty());
    }

    #[test]
    fn verletzt_ab_der_grenze() {
        let v = beispiel();
        let s = verletzte_strecken(&v, Mass::Log);
        assert_eq!(s.len(), 1);
        let (_, von, bis) = &s[0];
        // y/9 > 1 ab x = 3, bis zum Ende.
        assert!((von - 3.0).abs() < 0.02, "{von}");
        assert!((bis - 4.0).abs() < 1e-9);
    }

    /// Kippt ein Nachweis oben bei 2,4, reicht die Vorgabe-Achse nur wenig darüber hinaus,
    /// nicht bis 4; ohne Kreuzung bleibt sie ganz.
    #[test]
    fn achse_endet_kurz_hinter_der_nachweisgrenze() {
        let mut v = beispiel();
        let xs = || v.punkte.iter().map(|p| p.x).collect::<Vec<_>>();
        assert_eq!(nachweis_sicht(&v, Mass::Log, 2.0, xs().into_iter()), None);
        let u = protokoll::Uebergang {
            block: v.nachweise[0].clone(),
            unten: Kreuzung::KeinUebergangImVerlauf,
            oben: Kreuzung::Bei(Stelle::Faktor(1.2)),
            erste_ordnung: None,
        };
        v.uebergaenge.push(u);
        let (lo, hi) = nachweis_sicht(&v, Mass::Log, 2.0, xs().into_iter()).expect("Ausschnitt");
        assert!((lo - 1.0).abs() < 1e-9, "{lo}");
        assert!(hi > 2.4 && hi < 2.6, "{hi}");
    }

    /// Ein fester y-Ausschnitt gilt für die y-Achse, und Zoomen hält den Wert unter dem
    /// Zeiger fest.
    #[test]
    fn y_ausschnitt_fest_und_zoom() {
        let v = beispiel();
        let b = streifenbild(
            &v,
            0,
            Rahmen {
                breite: 400.0,
                hoehe: 200.0,
                x_beschriftet: true,
            },
            true,
            &Beiwerk {
                sicht_y: Some((5.0, 7.0)),
                ..Beiwerk::default()
            },
        )
        .expect("Bild");
        assert!((b.lage.ly.unten() - 5.0).abs() < 1e-9);
        assert!((b.lage.ly.oben() - 7.0).abs() < 1e-9);
        let py = b.lage.ly.px(6.0);
        let (u, o) = y_gezoomt(b.lage.ly, py, 2.0);
        assert!((u - 5.5).abs() < 1e-9 && (o - 6.5).abs() < 1e-9, "{u} {o}");
        let (u, o) = y_verschoben(b.lage.ly, 10.0);
        // Die Kurve folgt dem Zeiger nach unten: Der Ausschnitt wandert zu größeren Werten.
        assert!(u > 5.0 && o > 7.0);
    }

    /// Die x-Achse reicht über der Größe mit Bereich `0..` nicht ins Negative, auch wenn die
    /// untere Seite früh ohne Lösung endet.
    #[test]
    fn leere_seite_bleibt_im_bereich() {
        let mut v = beispiel();
        v.verzeichnis.groessen[0].bereich = Some(protokoll::Grenzen {
            unten: Some(0.0),
            oben: None,
        });
        v.ort = 1;
        v.ende_unten = VerlaufEnde::AstEndet {
            stelle: Stelle::Faktor(0.4),
            erreicht: Stelle::Faktor(0.9),
            am_rand: Vec::new(),
        };
        let b = Beiwerk::default();
        let x0 = v.punkte[v.ort].x;
        let w = kurve(&v, 0, Mass::Linear, Mass::Linear);
        let weiter = weitere_x(&v, (Mass::Linear, x0, 1.0), &w, &b);
        assert!(!weiter.is_empty());
        assert!(weiter.iter().all(|p| p.0 >= 0.0), "{weiter:?}");
    }

    /// Endet die obere Seite, weil y (Bereich `0..`) null würde, reicht die x-Achse so weit
    /// wie die untere Seite, und die leere Fläche nennt y und den Bereich.
    #[test]
    fn leere_seite_sagt_warum() {
        let mut v = beispiel();
        v.ort = 25;
        v.punkte.truncate(31);
        v.verzeichnis.groessen[1].bereich = Some(protokoll::Grenzen {
            unten: Some(0.0),
            oben: None,
        });
        v.ende_oben = VerlaufEnde::AstEndet {
            stelle: Stelle::Faktor(1.7),
            erreicht: Stelle::Faktor(4.0 / 3.5),
            am_rand: vec![protokoll::AmRand {
                groesse: GroesseName::neu("y"),
                rand: protokoll::Rand::Unten,
            }],
        };
        let rahmen = Rahmen {
            breite: 600.0,
            hoehe: 200.0,
            x_beschriftet: true,
        };
        let Some(bild) = streifenbild(&v, 0, rahmen, false, &Beiwerk::default()) else {
            panic!("Bild");
        };
        assert_eq!(bild.leer.len(), 1, "{:?}", bild.leer);
        let h = &bild.leer[0];
        assert!(h.x > bild.ort.0, "{h:?}");
        let text = h.zeilen.join(" ");
        assert!(text.contains('y') && text.contains("0.."), "{text}");
        assert!(h.titel.contains("0.."), "{}", h.titel);
        // Vollständige Seite: kein Hinweis, Achse wie bisher.
        v.ende_oben = VerlaufEnde::Vollstaendig;
        let bild = streifenbild(&v, 0, rahmen, false, &Beiwerk::default()).expect("Bild");
        assert!(bild.leer.is_empty());
    }

    #[test]
    fn bild_und_zeiger() {
        let verlauf = beispiel();
        let rahmen = Rahmen {
            breite: 600.0,
            hoehe: 200.0,
            x_beschriftet: true,
        };
        let Some(bild) = streifenbild(&verlauf, 0, rahmen, false, &Beiwerk::default()) else {
            panic!("Bild");
        };
        assert_eq!(bild.stuecke.len(), 1);
        assert!(bild.kurzform.is_some());
        assert_eq!(bild.verletzt.len(), 1);
        // Ende oben am Bereich ist markiert.
        assert!(bild.marken.iter().any(|m| m.art == Markenart::Ende));
        // Zeiger links außerhalb rastet auf den Anfang der Kurve.
        assert_eq!(bild.lage.x_bei(0.0), Some(1.0));
        let stelle = bild.lage.x_bei(bild.ort.0).unwrap_or(f64::NAN);
        assert!((stelle - 2.0).abs() < 1e-6, "{stelle}");
        let Some((_, _, wert)) = bild.lage.punkt(stelle) else {
            panic!("Punkt");
        };
        assert!((wert - 4.0).abs() < 1e-6);
        // Auf linearen Achsen ist die Kurzform in Stücken gezeichnet.
        let lin = streifenbild(&verlauf, 0, rahmen, true, &Beiwerk::default());
        assert!(lin.is_some_and(|l| l.null.is_some()));
        // Der zweite Streifen ohne Beschriftung der x-Achse.
        let oben = streifenbild(
            &verlauf,
            0,
            Rahmen {
                x_beschriftet: false,
                ..rahmen
            },
            false,
            &Beiwerk::default(),
        );
        assert!(
            oben.is_some_and(
                |b| b.x_titel.is_none() && b.senkrecht.iter().all(|s| s.text.is_empty())
            )
        );
    }

    #[test]
    fn ausschnitt_ziehen_und_zoomen() {
        let lx = Achse::fest(Mass::Linear, 0.0, 10.0, LINKS, LINKS + 100.0).expect("Achse");
        let rechts = LINKS + 100.0;
        let (a, b) = verschoben(lx, rechts, 20.0);
        assert!((a + 2.0).abs() < 1e-9 && (b - 8.0).abs() < 1e-9);
        // Um die Mitte doppelt hinein.
        let (a, b) = gezoomt(lx, rechts, LINKS + 50.0, 2.0);
        assert!((a - 2.5).abs() < 1e-9 && (b - 7.5).abs() < 1e-9);
        // An der Grenze geschoben, nicht gestaucht.
        let g = begrenzt(Mass::Linear, (-2.0, 8.0), Some(0.0), None).expect("Ausschnitt");
        assert!((g.0).abs() < 1e-9 && (g.1 - 10.0).abs() < 1e-9);
        let bild = streifenbild(
            &beispiel(),
            0,
            Rahmen {
                breite: 400.0,
                hoehe: 200.0,
                x_beschriftet: true,
            },
            true,
            &Beiwerk {
                sicht: Some((2.5, 3.5)),
                ..Beiwerk::default()
            },
        )
        .expect("Bild");
        assert!((bild.lage.lx.unten() - 2.5).abs() < 1e-9);
        assert!(bild.senkrecht.iter().all(|s| s.px >= LINKS - 0.5));
    }

    #[test]
    fn marken_ueberlappen_nicht() {
        let mut m: Vec<Marke> = [100.0, 102.0, 300.0]
            .into_iter()
            .map(|x| Marke {
                x,
                text: "Nachweis".into(),
                titel: String::new(),
                art: Markenart::Uebergang,
                text_x: 0.0,
                text_y: 0.0,
            })
            .collect();
        staffeln(&mut m, 580.0);
        assert!(m[1].text_y > m[0].text_y);
        assert!((m[2].text_y - m[0].text_y).abs() < 1e-9);
    }
}
