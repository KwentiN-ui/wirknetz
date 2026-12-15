//! Die eine Formatierfunktion für Zahlen.

/// Zahl mit vier signifikanten Stellen. Ab `1e5` und unter `1e-3` (Betrag) in technischer
/// Schreibweise mit Exponent als Vielfaches von 3, etwa `210.0e9` oder `503.6e-6`.
#[must_use]
pub fn zahl(x: f64) -> String {
    if !x.is_finite() {
        return format!("{x}");
    }
    if x == 0.0 {
        return "0".to_owned();
    }
    let betrag = x.abs();
    if (1e-3..1e5).contains(&betrag) {
        return mit_stellen(x);
    }
    let mut exponent = zehnerpotenz(betrag).div_euclid(3) * 3;
    let mut mantisse = x / 10f64.powi(exponent);
    // Rundung kann 999.95 zu 1000 machen: dann eine Stufe weiter.
    if mit_stellen(mantisse.abs()).starts_with("1000") {
        exponent += 3;
        mantisse = x / 10f64.powi(exponent);
    }
    format!("{}e{exponent}", mit_stellen(mantisse))
}

/// Exponent mit Vorzeichen für die Anzeige, etwa `+0,9500` oder `-1,850` (Dezimalzeichen
/// der Sprache).
#[must_use]
pub fn exponent(x: f64) -> String {
    let text = crate::sprache::dezimal(&zahl(x));
    if x > 0.0 { format!("+{text}") } else { text }
}

/// Wert eines Einflusses: ohne Einfluss genau `0`, sonst wie [`exponent`]. Der Kern meldet
/// „kein Einfluss“ mit einer Toleranz; der Rest der Rechnung (etwa `-111.0e-18`) ist Rauschen.
#[must_use]
pub fn wirkung(e: protokoll::Einfluss) -> String {
    match e.richtung {
        protokoll::Richtung::KeinEinfluss => "0".to_owned(),
        protokoll::Richtung::Steigt | protokoll::Richtung::Faellt => exponent(e.wert),
    }
}

/// Name der Form eines Einflusses für Köpfe und Titel.
#[must_use]
pub fn form(f: protokoll::Wirkform) -> &'static str {
    match f {
        protokoll::Wirkform::Exponent => "Exponent",
        protokoll::Wirkform::RelativJeEinheit => t!("relativ je Einheit", "relative per unit"),
        protokoll::Wirkform::EinheitenJeRelativ => t!("Einheiten je relativ", "units per relative"),
        protokoll::Wirkform::Steigung => t!("Steigung", "Slope"),
    }
}

/// Runder Schritt einer Größe mit Vorzeichen für Sätze: 1 % der Maßbreite des Bereichs
/// (geschlossen die Breite, mit offener Seite der Betrag der Grenze, mindestens 1), auf 1, 2
/// oder 5 mal eine Zehnerpotenz gerundet (nächster im logarithmischen Maß). Ohne Bereich 1.
#[must_use]
pub fn schritt(bereich: Option<protokoll::Grenzen>) -> f64 {
    let Some(b) = bereich else {
        return 1.0;
    };
    let roh = 0.01 * b.massbreite();
    if !(roh.is_finite() && roh > 0.0) {
        return 1.0;
    }
    let basis = 10f64.powi(zehnerpotenz(roh));
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|f| f * basis)
        .min_by(|a, b| (a / roh).ln().abs().total_cmp(&(b / roh).ln().abs()))
        .unwrap_or(basis)
}

/// Faktor, mit dem der Wert eines Einflusses in das Maß seines Satzes übergeht: 1 für den
/// Exponenten, 0.01 für „je 1 %“, Δ für „je Δ“, Δ·100 für „% je Δ“.
#[must_use]
pub fn mass_faktor(f: protokoll::Wirkform, bereich_x: Option<protokoll::Grenzen>) -> f64 {
    match f {
        protokoll::Wirkform::Exponent => 1.0,
        protokoll::Wirkform::EinheitenJeRelativ => 0.01,
        protokoll::Wirkform::RelativJeEinheit => schritt(bereich_x) * 100.0,
        protokoll::Wirkform::Steigung => schritt(bereich_x),
    }
}

/// Einheit hinter einer Zahl, mit Leerzeichen davor; `1` und leer ohne.
fn einheit_dahinter(einheit: &str) -> String {
    match einheit {
        "" | "1" => String::new(),
        e => format!(" {e}"),
    }
}

/// Runder Schritt als Text mit dem Dezimalzeichen der Sprache, etwa `0,05` oder `20`.
fn schritt_text(d: f64) -> String {
    let p = zehnerpotenz(d.abs());
    let nach = usize::try_from(-p).unwrap_or(0);
    crate::sprache::dezimal(&format!("{d:.nach$}"))
}

/// Was hinter der Zahl eines Einflusses im Maß seines Satzes steht: leer beim Exponenten,
/// sonst etwa ` je 1 %`, ` m je 1 %`, ` % je 0.05` oder ` m je 0.05`.
#[must_use]
pub fn mass_zusatz(
    f: protokoll::Wirkform,
    bereich_x: Option<protokoll::Grenzen>,
    einheit_x: &str,
    einheit_z: &str,
) -> String {
    // Mit Einheit in handlicher Größe (`10 kN/m` statt `10000 N/m`).
    let delta = || match einheit_x {
        "" | "1" => schritt_text(schritt(bereich_x)),
        e => mit_einheit(schritt(bereich_x), e, 3),
    };
    match f {
        protokoll::Wirkform::Exponent => String::new(),
        protokoll::Wirkform::EinheitenJeRelativ => {
            t!(
                format!("{} je 1 %", einheit_dahinter(einheit_z)),
                format!("{} per 1 %", einheit_dahinter(einheit_z))
            )
        }
        protokoll::Wirkform::RelativJeEinheit => {
            t!(format!(" % je {}", delta()), format!(" % per {}", delta()))
        }
        protokoll::Wirkform::Steigung => t!(
            format!("{} je {}", einheit_dahinter(einheit_z), delta()),
            format!("{} per {}", einheit_dahinter(einheit_z), delta())
        ),
    }
}

/// Einfluss in dem Maß, in dem sein Satz ihn nennt: `+2.176` (Exponent), `-0.1042 je 1 %`,
/// `+2.000 % je 0.05`, `-0.03000 m je 0.05`; ohne Einfluss `0`.
#[must_use]
pub fn einfluss_text(e: protokoll::Einfluss, x: Satzgroesse<'_>, einheit_z: &str) -> String {
    match e.richtung {
        protokoll::Richtung::KeinEinfluss => "0".to_owned(),
        protokoll::Richtung::Steigt | protokoll::Richtung::Faellt => format!(
            "{}{}",
            exponent(e.wert * mass_faktor(e.form, x.bereich)),
            mass_zusatz(e.form, x.bereich, x.einheit, einheit_z)
        ),
    }
}

/// Wert mit Unschärfe im selben Format: dieselbe Schreibweise und Zehnerpotenz wie
/// [`zahl`] für den Wert, beide mit so vielen Nachkommastellen, dass auch die erste
/// geltende Stelle der Unschärfe steht, etwa `0.06200 ± 0.00050` oder `210.0e9 ± 5.0e9`.
#[must_use]
pub fn mit_unschaerfe(wert: f64, unschaerfe: f64) -> String {
    let text = zahl(wert);
    if !wert.is_finite() || !unschaerfe.is_finite() || unschaerfe <= 0.0 {
        return format!("{text} ± {}", zahl(unschaerfe));
    }
    let (mantisse, hoch) = match text.split_once('e') {
        Some((m, e)) => (m, e.parse::<i32>().unwrap_or(0)),
        None => (text.as_str(), 0),
    };
    let stellen = mantisse.split_once('.').map_or(0, |(_, n)| n.len());
    let teiler = 10f64.powi(hoch);
    let u = unschaerfe / teiler;
    let noetig = usize::try_from(-zehnerpotenz(u)).unwrap_or(0);
    let nach = stellen.max(noetig);
    let w = wert / teiler;
    if hoch == 0 {
        format!("{w:.nach$} ± {u:.nach$}")
    } else {
        format!("{w:.nach$}e{hoch} ± {u:.nach$}e{hoch}")
    }
}

/// Eine Größe in einem Satz: Name, Einheit und Bereich (für den Schritt Δ).
#[derive(Debug, Clone, Copy)]
pub struct Satzgroesse<'a> {
    /// Name.
    pub name: &'a protokoll::GroesseName,
    /// Einheit; `1` und leer werden nicht genannt.
    pub einheit: &'a str,
    /// Bereich.
    pub bereich: Option<protokoll::Grenzen>,
    /// Beschreibung; steht im Satz vor dem Zeichen, leer nur das Zeichen.
    pub beschreibung: &'a str,
}

impl Satzgroesse<'_> {
    /// Name im Satz: „Breite des Rückens (b)“, ohne Beschreibung nur „b“.
    #[must_use]
    pub fn benannt(&self) -> String {
        if self.beschreibung.is_empty() {
            self.name.to_string()
        } else {
            format!("{} ({})", self.beschreibung, self.name)
        }
    }

    /// Betrag mit Einheit, etwa `0,05` oder `0,002 m`.
    fn menge(&self, x: f64) -> String {
        match self.einheit {
            "" | "1" => kurz(x),
            e => format!("{} {e}", kurz(x)),
        }
    }
}

/// Eine Zeile der Antwort, die [`satz`] in Worte fasst.
#[derive(Debug, Clone, Copy)]
pub enum Aussage<'a> {
    /// Zeile der Ergebnistabelle: `gesucht` über `bekannt`.
    Wirkung {
        /// Die bekannte Größe.
        bekannt: Satzgroesse<'a>,
        /// Die gesuchte Größe.
        gesucht: Satzgroesse<'a>,
        /// Einfluss in seiner Form.
        einfluss: protokoll::Einfluss,
    },
    /// Zeile der Reichweite: Abstand eines Nachweises über `bekannt`.
    Reichweite {
        /// Die bekannte Größe.
        bekannt: Satzgroesse<'a>,
        /// Der Nachweis.
        nachweis: &'a protokoll::BlockName,
        /// Ob der Nachweis am Ort erfüllt ist.
        zustand: protokoll::Zustand,
        /// Abstand erster Ordnung bis zur Grenze.
        abstand: protokoll::Abstand,
    },
}

/// Ein Satz je Zeile, allein aus den Zahlen, in der Form des Einflusses: „1 % mehr h gibt
/// 1,85 % weniger eps“, „x um 0,05 größer gibt 2 % mehr z“, „1 % mehr a gibt xs um 0,11
/// größer“, „x um 0,05 größer gibt z um 0,03 kleiner“; „S darf um 19,6 % steigen, bis
/// Spannungsnachweis erreicht ist (erste Näherung)“.
#[must_use]
pub fn satz(aussage: Aussage<'_>) -> String {
    match aussage {
        Aussage::Wirkung {
            bekannt,
            gesucht,
            einfluss,
        } => wirkungssatz(bekannt, gesucht, einfluss),
        Aussage::Reichweite {
            bekannt,
            nachweis,
            zustand,
            abstand,
        } => reichweitensatz(bekannt, nachweis, zustand, abstand),
    }
}

fn wirkungssatz(x: Satzgroesse<'_>, z: Satzgroesse<'_>, e: protokoll::Einfluss) -> String {
    use protokoll::{Richtung, Wirkform};
    let (bekannt, gesucht) = (x.benannt(), z.benannt());
    if e.richtung == Richtung::KeinEinfluss {
        return t!(
            format!(
                "{bekannt} wirkt an diesem Punkt nicht auf {gesucht}: Der Einfluss ist hier genau null (etwa weil das Ergebnis hier null ist), an einem anderen Punkt kann er auftauchen"
            ),
            format!(
                "{bekannt} does not act on {gesucht} at this point: the influence is exactly zero here (for example because the result is zero here); at another point it can appear"
            )
        );
    }
    let mehr = |w: f64| {
        if w > 0.0 {
            t!("mehr", "more")
        } else {
            t!("weniger", "less")
        }
    };
    let groesser = |w: f64| {
        if w > 0.0 {
            t!("größer", "larger")
        } else {
            t!("kleiner", "smaller")
        }
    };
    let delta = schritt(x.bereich);
    match e.form {
        Wirkform::Exponent => t!(
            format!(
                "1 % mehr {bekannt} gibt {} % {} {gesucht}",
                kurz(e.wert.abs()),
                mehr(e.wert)
            ),
            format!(
                "1 % more {bekannt} gives {} % {} {gesucht}",
                kurz(e.wert.abs()),
                mehr(e.wert)
            )
        ),
        Wirkform::RelativJeEinheit => {
            let p = e.wert * delta * 100.0;
            t!(
                format!(
                    "{bekannt} um {} größer gibt {} % {} {gesucht}",
                    x.menge(delta),
                    kurz(p.abs()),
                    mehr(p)
                ),
                format!(
                    "{bekannt} larger by {} gives {} % {} {gesucht}",
                    x.menge(delta),
                    kurz(p.abs()),
                    mehr(p)
                )
            )
        }
        Wirkform::EinheitenJeRelativ => {
            let w = e.wert * 0.01;
            t!(
                format!(
                    "1 % mehr {bekannt} gibt {gesucht} um {} {}",
                    z.menge(w.abs()),
                    groesser(w)
                ),
                format!(
                    "1 % more {bekannt} makes {gesucht} {1} by {0}",
                    z.menge(w.abs()),
                    groesser(w)
                )
            )
        }
        Wirkform::Steigung => {
            let w = e.wert * delta;
            t!(
                format!(
                    "{bekannt} um {} größer gibt {gesucht} um {} {}",
                    x.menge(delta),
                    z.menge(w.abs()),
                    groesser(w)
                ),
                format!(
                    "{bekannt} larger by {0} makes {gesucht} {2} by {1}",
                    x.menge(delta),
                    z.menge(w.abs()),
                    groesser(w)
                )
            )
        }
    }
}

fn reichweitensatz(
    bekannt: Satzgroesse<'_>,
    nachweis: &protokoll::BlockName,
    zustand: protokoll::Zustand,
    abstand: protokoll::Abstand,
) -> String {
    use protokoll::{Abstand, Zustand};
    let bekannt = bekannt.benannt();
    match abstand {
        Abstand::KeinEinfluss => t!(
            format!("{bekannt} wirkt nicht auf {nachweis}"),
            format!("{bekannt} does not act on {nachweis}")
        ),
        Abstand::Fern => t!(
            format!(
                "In seiner Reichweite (Faktor 0,1 bis 10 oder Bereich) bringt {bekannt} {nachweis} nicht an die Grenze (erste Näherung)"
            ),
            format!(
                "Within its reach (factor 0.1 to 10 or range) {bekannt} does not bring {nachweis} to the limit (first approximation)"
            )
        ),
        Abstand::Faktor(f) => {
            let (wie, prozent) = if f >= 1.0 {
                (t!("steigen", "rise"), (f - 1.0) * 100.0)
            } else {
                (t!("sinken", "fall"), (1.0 - f) * 100.0)
            };
            match zustand {
                Zustand::Erfuellt => t!(
                    format!(
                        "{bekannt} darf um {} % {wie}, bis {nachweis} erreicht ist (erste Näherung)",
                        kurz(prozent)
                    ),
                    format!(
                        "{bekannt} may {wie} by {} % before {nachweis} is reached (first approximation)",
                        kurz(prozent)
                    )
                ),
                Zustand::Verletzt => t!(
                    format!(
                        "{bekannt} muss um {} % {wie}, bis {nachweis} erfüllt ist (erste Näherung)",
                        kurz(prozent)
                    ),
                    format!(
                        "{bekannt} must {wie} by {} % until {nachweis} is met (first approximation)",
                        kurz(prozent)
                    )
                ),
            }
        }
        Abstand::Wert(x) => match zustand {
            Zustand::Erfuellt => t!(
                format!(
                    "{bekannt} darf bis {} gehen, bis {nachweis} erreicht ist (erste Näherung)",
                    kurz(x)
                ),
                format!(
                    "{bekannt} may go up to {} before {nachweis} is reached (first approximation)",
                    kurz(x)
                )
            ),
            Zustand::Verletzt => t!(
                format!(
                    "{bekannt} muss auf {} gehen, bis {nachweis} erfüllt ist (erste Näherung)",
                    kurz(x)
                ),
                format!(
                    "{bekannt} must go to {} until {nachweis} is met (first approximation)",
                    kurz(x)
                )
            ),
        },
    }
}

/// Zahl wie [`zahl`], ohne Nullen am Ende der Mantisse: `2`, `0.125`, `210e9`.
#[must_use]
pub fn knapp(x: f64) -> String {
    let text = zahl(x);
    let (mantisse, exponent) = text
        .split_once('e')
        .map_or((text.as_str(), None), |(m, e)| (m, Some(e)));
    let mantisse = if mantisse.contains('.') {
        mantisse.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantisse
    };
    exponent.map_or_else(|| mantisse.to_owned(), |e| format!("{mantisse}e{e}"))
}

/// Zahl für einen Satz: drei geltende Stellen ohne Nullen am Ende, mit Dezimalkomma,
/// etwa `1,85`, `0,0914`, `20`. Außerhalb von 1e-3 bis 1e5 wie [`zahl`] mit Komma.
#[must_use]
pub fn kurz(x: f64) -> String {
    geltend(x, 3)
}

/// Faktor für einen Satz: wie [`kurz`], aber mit vier geltenden Stellen, etwa `1,197`.
#[must_use]
pub fn faktor(x: f64) -> String {
    geltend(x, 4)
}

/// Einheiten, vor die ein SI-Vorsatz (k, M, m, µ …) passt.
pub(crate) const MIT_VORSATZ: [&str; 17] = [
    "Pa", "N", "W", "J", "Hz", "V", "A", "Ω", "m", "s", "Nm", "N·m", "N*m", "Wh", "F", "H", "C",
];

/// Ob vor die Einheit ein Vorsatz passt: eine aus [`MIT_VORSATZ`] oder ein Bruch, dessen
/// Zähler eine davon ist (`N/m` → `kN/m`).
fn vorsatzfaehig(einheit: &str) -> bool {
    MIT_VORSATZ.contains(&einheit)
        || einheit
            .split_once('/')
            .is_some_and(|(z, _)| MIT_VORSATZ.contains(&z))
}

/// Wert mit Einheit für Kopf, Werkzeuge und Tabellen: `stellen` geltende Stellen mit
/// Dezimalkomma. Außerhalb von 1e-3 bis 1e5 trägt eine Einheit, vor die ein Vorsatz passt,
/// ihn (`95,26 MPa`, `4,5 µm`); sonst steht die Zehnerpotenz hochgestellt da
/// (`79,34·10⁶ kg`). Ohne Einheit (leer oder `1`) nur die Zahl.
#[must_use]
pub fn mit_einheit(x: f64, einheit: &str, stellen: i32) -> String {
    let ohne = einheit.is_empty() || einheit == "1";
    let schoen = einheit_schoen(einheit);
    let hinten = |zahl: String, vorsatz: &str| {
        if ohne && vorsatz.is_empty() {
            zahl
        } else {
            format!("{zahl} {vorsatz}{schoen}")
        }
    };
    let betrag = x.abs();
    // Mit einer Einheit, vor die ein Vorsatz passt, schon ab 1e4 und unter 0,1 der Vorsatz
    // (47,06 kN, 22,62 mm); sonst erst außerhalb von 1e-3 bis 1e5.
    let vorsatzfaehig = vorsatzfaehig(einheit);
    let schlicht = if vorsatzfaehig { 0.1..1e4 } else { 1e-3..1e5 };
    if !x.is_finite() || x == 0.0 || schlicht.contains(&betrag) {
        return hinten(geltend(x, stellen), "");
    }
    let mut hoch = zehnerpotenz(betrag).div_euclid(3) * 3;
    // Rundung kann 999,96 zu 1000 machen: dann eine Stufe weiter.
    if geltend(betrag / 10f64.powi(hoch), stellen).starts_with("1000") {
        hoch += 3;
    }
    let mantisse = geltend(x / 10f64.powi(hoch), stellen);
    let vorsatz = match hoch {
        -12 => Some("p"),
        -9 => Some("n"),
        -6 => Some("µ"),
        -3 => Some("m"),
        3 => Some("k"),
        6 => Some("M"),
        9 => Some("G"),
        12 => Some("T"),
        _ => None,
    };
    match vorsatz {
        Some(v) if vorsatzfaehig => hinten(mantisse, v),
        _ => hinten(format!("{mantisse}·10{}", hochgestellt(hoch)), ""),
    }
}

/// Einheit zum Lesen: Potenzen hochgestellt, Mal als Punkt (`N/mm^2` → `N/mm²`,
/// `N*m` → `N·m`, `m^-1` → `m⁻¹`).
#[must_use]
pub fn einheit_schoen(einheit: &str) -> String {
    let mut aus = String::with_capacity(einheit.len());
    let mut zeichen = einheit.chars().peekable();
    while let Some(c) = zeichen.next() {
        match c {
            '*' => aus.push('·'),
            '^' => {
                let mut zahl = String::new();
                while let Some(&z) = zeichen.peek() {
                    if z.is_ascii_digit() || (z == '-' && zahl.is_empty()) {
                        zahl.push(z);
                        zeichen.next();
                    } else {
                        break;
                    }
                }
                // Gebrochene Hochzahl (`MPa^0.5`): wie geschrieben, nicht halb hochgestellt.
                if zeichen.peek() == Some(&'.') {
                    zahl.push('.');
                    zeichen.next();
                    while let Some(&z) = zeichen.peek() {
                        if !z.is_ascii_digit() {
                            break;
                        }
                        zahl.push(z);
                        zeichen.next();
                    }
                    aus.push('^');
                    aus.push_str(&zahl);
                } else if let Ok(n) = zahl.parse::<i32>() {
                    aus.push_str(&hochgestellt(n));
                } else {
                    aus.push('^');
                    aus.push_str(&zahl);
                }
            }
            andere => aus.push(andere),
        }
    }
    aus
}

/// Ganze Zahl in hochgestellten Ziffern, etwa `⁻¹²`.
fn hochgestellt(n: i32) -> String {
    n.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            andere => andere,
        })
        .collect()
}

/// Auslastung eines Nachweises in Prozent, etwa `93,3 %`.
#[must_use]
pub fn prozent(anteil: f64) -> String {
    format!("{} %", geltend(anteil * 100.0, 3))
}

/// `stellen` geltende Stellen (2 bis 4) ohne Nullen am Ende, mit Dezimalkomma.
fn geltend(x: f64, stellen: i32) -> String {
    let text = if x.is_finite() && x != 0.0 && (1e-3..1e5).contains(&x.abs()) {
        let p = zehnerpotenz(x.abs());
        if p >= stellen - 1 {
            // Ganze Zahl mit den geltenden Stellen, etwa 59833 zu 59800.
            let stufe = 10f64.powi(p - stellen + 1);
            let gerundet = (x / stufe).round() * stufe;
            return format!("{gerundet:.0}");
        }
        let mut nach = usize::try_from(stellen - 1 - p).unwrap_or(0);
        let mut text = format!("{x:.nach$}");
        // 9.996 wird zu 10.00: eine Stelle weniger.
        let uebergelaufen = text
            .trim_start_matches('-')
            .parse::<f64>()
            .is_ok_and(|g| g >= 10f64.powi(zehnerpotenz(x.abs()) + 1));
        if uebergelaufen && nach > 0 {
            nach -= 1;
            text = format!("{x:.nach$}");
        }
        text
    } else {
        zahl(x)
    };
    let (mantisse, rest) = text
        .split_once('e')
        .map_or((text.as_str(), None), |(m, e)| (m, Some(e)));
    let mantisse = if mantisse.contains('.') {
        mantisse.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantisse
    };
    let mantisse = crate::sprache::dezimal(mantisse);
    match rest {
        Some(e) => format!("{mantisse}e{e}"),
        None => mantisse,
    }
}

/// Eine Spalte von Zahlen mit wahlweiser Unschärfe in einheitlicher Schreibweise: dieselbe
/// Zehnerpotenz und dieselben Nachkommastellen für alle Zeilen. Die Stellen reichen für
/// vier geltende Stellen des größten Werts und die erste geltende Stelle jeder Unschärfe,
/// ohne Unschärfe auch für kleinere Werte, höchstens drei Stellen mehr.
#[must_use]
pub fn spalte(zellen: &[(f64, Option<f64>)]) -> Vec<String> {
    let endlich = |x: &f64| x.is_finite() && *x != 0.0;
    let groesster = zellen
        .iter()
        .map(|(w, _)| w.abs())
        .filter(endlich)
        .fold(0.0, f64::max);
    if groesster == 0.0 {
        return zellen
            .iter()
            .map(|(w, u)| u.map_or_else(|| zahl(*w), |u| mit_unschaerfe(*w, u)))
            .collect();
    }
    let hoch = if (1e-3..1e5).contains(&groesster) {
        0
    } else {
        zehnerpotenz(groesster).div_euclid(3) * 3
    };
    let teiler = 10f64.powi(hoch);
    let stellen =
        |x: f64, geltend: i32| usize::try_from(geltend - 1 - zehnerpotenz(x / teiler)).unwrap_or(0);
    let mut nach = stellen(groesster, 4);
    let unschaerfen: Vec<f64> = zellen
        .iter()
        .filter_map(|(_, u)| *u)
        .filter(endlich)
        .collect();
    if unschaerfen.is_empty() {
        let grenze = nach + 3;
        for (w, _) in zellen {
            if endlich(w) {
                nach = nach.max(stellen(w.abs(), 4).min(grenze));
            }
        }
    } else {
        for u in unschaerfen {
            nach = nach.max(stellen(u.abs(), 1));
        }
    }
    let mit = |x: f64| {
        let m = x / teiler;
        if hoch == 0 {
            format!("{m:.nach$}")
        } else {
            format!("{m:.nach$}e{hoch}")
        }
    };
    zellen
        .iter()
        .map(|(w, u)| match u {
            Some(u) => format!("{} ± {}", mit(*w), mit(*u)),
            None => mit(*w),
        })
        .collect()
}

/// `floor(log10(betrag))` für endliche positive Zahlen; liegt zwischen -324 und 308.
#[expect(
    clippy::cast_possible_truncation,
    reason = "log10 einer endlichen f64 liegt zwischen -324 und 309"
)]
fn zehnerpotenz(betrag: f64) -> i32 {
    betrag.log10().floor() as i32
}

/// Vier signifikante Stellen ohne Exponent.
fn mit_stellen(x: f64) -> String {
    let vor = zehnerpotenz(x.abs()) + 1;
    let nach = usize::try_from(4 - vor).unwrap_or(0);
    let text = format!("{x:.nach$}");
    // Rundet die Zahl über eine Zehnerpotenz (0.99996 zu 1.0000), eine Stelle weniger.
    let uebergelaufen = text
        .trim_start_matches('-')
        .parse::<f64>()
        .is_ok_and(|g| g >= 10f64.powi(vor));
    if uebergelaufen && nach > 0 {
        let nach = nach - 1;
        format!("{x:.nach$}")
    } else {
        text
    }
}

/// Eine kleine Anzahl (Zeilen, Spalten) als Zahl zum Zeichnen; exakt unter 2^52.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "Anzahlen zum Zeichnen sind klein und in f64 exakt"
)]
pub fn anzahl_f64(n: usize) -> f64 {
    n as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wert_mit_einheit_und_vorsatz() {
        assert_eq!(mit_einheit(95.26e6, "Pa", 4), "95,26 MPa");
        assert_eq!(mit_einheit(746.4, "N/mm^2", 4), "746,4 N/mm²");
        assert_eq!(mit_einheit(47_060.0, "N", 4), "47,06 kN");
        assert_eq!(mit_einheit(0.022_62, "m", 4), "22,62 mm");
        assert_eq!(mit_einheit(0.5, "m", 4), "0,5 m");
        assert_eq!(mit_einheit(1500.0, "N*m", 4), "1500 N·m");
        assert_eq!(einheit_schoen("m^-1"), "m⁻¹");
        assert_eq!(einheit_schoen("1000*MPa^0.5"), "1000·MPa^0.5");
        assert_eq!(mit_einheit(79.34e6, "kg", 4), "79,34·10⁶ kg");
        assert_eq!(mit_einheit(4.5e-6, "m", 3), "4,5 µm");
        assert_eq!(mit_einheit(-2.5e5, "", 3), "-250·10³");
        assert_eq!(mit_einheit(999_960.0, "N", 4), "1 MN");
        assert_eq!(mit_einheit(0.0, "N", 4), "0 N");
        assert_eq!(prozent(0.933), "93,3 %");
    }

    #[test]
    fn vier_stellen_und_technisch() {
        assert_eq!(zahl(0.0), "0");
        assert_eq!(zahl(9454.3), "9454");
        assert_eq!(zahl(1.587_2), "1.587");
        assert_eq!(zahl(-0.050_57), "-0.05057");
        assert_eq!(zahl(1.004_97e-3), "0.001005");
        assert_eq!(zahl(5.036e-4), "503.6e-6");
        assert_eq!(zahl(210e9), "210.0e9");
        assert_eq!(zahl(1e5), "100.0e3");
        assert_eq!(zahl(99_999.9), "100000");
        assert_eq!(zahl(999.96e-6), "1.000e-3");
        assert_eq!(exponent(0.95), "+0,9500");
        let rauschen = protokoll::Einfluss {
            form: protokoll::Wirkform::Exponent,
            wert: -111.0e-18,
            richtung: protokoll::Richtung::KeinEinfluss,
        };
        assert_eq!(wirkung(rauschen), "0");
    }

    #[test]
    fn unschaerfe_im_format_des_werts() {
        assert_eq!(mit_unschaerfe(0.062, 0.0005), "0.06200 ± 0.00050");
        assert_eq!(mit_unschaerfe(0.030, 0.005), "0.03000 ± 0.00500");
        assert_eq!(mit_unschaerfe(40.0, 0.25), "40.00 ± 0.25");
        assert_eq!(mit_unschaerfe(210e9, 5e9), "210.0e9 ± 5.0e9");
    }

    #[test]
    fn spalte_einheitlich() {
        assert_eq!(
            spalte(&[(0.118, Some(0.0005)), (0.062, Some(0.0005))]),
            ["0.1180 ± 0.0005", "0.0620 ± 0.0005"]
        );
        assert_eq!(
            spalte(&[(100.0, None), (0.01, None)]),
            ["100.0000", "0.0100"]
        );
        assert_eq!(
            spalte(&[(210e9, None), (200e9, None)]),
            ["210.0e9", "200.0e9"]
        );
    }

    #[test]
    fn saetze() {
        use protokoll::{Abstand, BlockName, Einfluss, GroesseName, Richtung, Wirkform, Zustand};
        let (h, eps, s) = (
            GroesseName::neu("h"),
            GroesseName::neu("eps"),
            GroesseName::neu("S"),
        );
        let n = BlockName::neu("Spannungsnachweis");
        let g = |name| Satzgroesse {
            name,
            einheit: "1",
            bereich: None,
            beschreibung: "",
        };
        let wirkung = |wert, richtung| Aussage::Wirkung {
            bekannt: g(&h),
            gesucht: g(&eps),
            einfluss: Einfluss {
                form: Wirkform::Exponent,
                wert,
                richtung,
            },
        };
        assert_eq!(
            satz(wirkung(-1.85, Richtung::Faellt)),
            "1 % mehr h gibt 1,85 % weniger eps"
        );
        assert_eq!(
            satz(wirkung(1.0, Richtung::Steigt)),
            "1 % mehr h gibt 1 % mehr eps"
        );
        assert_eq!(
            satz(wirkung(-0.091_37, Richtung::Faellt)),
            "1 % mehr h gibt 0,0914 % weniger eps"
        );
        assert_eq!(
            satz(wirkung(0.9501, Richtung::Steigt)),
            "1 % mehr h gibt 0,95 % mehr eps"
        );
        assert_eq!(kurz(9.996), "10");
        assert_eq!(kurz(1.1967), "1,2");
        assert_eq!(kurz(59_833.0), "59800");
        assert_eq!(faktor(1.1967), "1,197");
        assert_eq!(faktor(1.196), "1,196");
        assert_eq!(faktor(0.5447), "0,5447");
        assert_eq!(
            satz(wirkung(1e-18, Richtung::KeinEinfluss)),
            "h wirkt an diesem Punkt nicht auf eps: Der Einfluss ist hier genau null (etwa weil das Ergebnis hier null ist), an einem anderen Punkt kann er auftauchen"
        );
        let reichweite = |zustand, abstand| Aussage::Reichweite {
            bekannt: g(&s),
            nachweis: &n,
            zustand,
            abstand,
        };
        let breite = GroesseName::neu("b");
        assert_eq!(
            satz(Aussage::Wirkung {
                bekannt: Satzgroesse {
                    beschreibung: "Breite des Rückens",
                    ..g(&breite)
                },
                gesucht: Satzgroesse {
                    beschreibung: "Dehnung",
                    ..g(&eps)
                },
                einfluss: Einfluss {
                    form: Wirkform::Exponent,
                    wert: -0.95,
                    richtung: Richtung::Faellt,
                },
            }),
            "1 % mehr Breite des Rückens (b) gibt 0,95 % weniger Dehnung (eps)"
        );
        assert_eq!(
            satz(reichweite(Zustand::Erfuellt, Abstand::Faktor(1.2))),
            "S darf um 20 % steigen, bis Spannungsnachweis erreicht ist (erste Näherung)"
        );
        assert_eq!(
            satz(reichweite(Zustand::Verletzt, Abstand::Faktor(0.8))),
            "S muss um 20 % sinken, bis Spannungsnachweis erfüllt ist (erste Näherung)"
        );
    }

    #[test]
    fn saetze_mit_vorzeichen() {
        use protokoll::{
            Abstand, BlockName, Einfluss, Grenzen, GroesseName, Richtung, Wirkform, Zustand,
        };
        let (x, z) = (GroesseName::neu("x_min"), GroesseName::neu("z"));
        let mit = Satzgroesse {
            name: &x,
            einheit: "1",
            bereich: Some(Grenzen {
                unten: Some(-2.0),
                oben: Some(2.0),
            }),
            beschreibung: "",
        };
        let pos = Satzgroesse {
            name: &z,
            einheit: "m",
            bereich: None,
            beschreibung: "",
        };
        assert!((schritt(mit.bereich) - 0.05).abs() < 1e-15);
        assert!(
            (schritt(Some(Grenzen {
                unten: Some(-1.0),
                oben: Some(10.0)
            })) - 0.1)
                .abs()
                < 1e-15
        );
        let e = |form, wert| Einfluss {
            form,
            wert,
            richtung: Richtung::Steigt,
        };
        assert_eq!(
            satz(Aussage::Wirkung {
                bekannt: mit,
                gesucht: pos,
                einfluss: e(Wirkform::RelativJeEinheit, 0.4)
            }),
            "x_min um 0,05 größer gibt 2 % mehr z"
        );
        assert_eq!(
            satz(Aussage::Wirkung {
                bekannt: pos,
                gesucht: mit,
                einfluss: e(Wirkform::EinheitenJeRelativ, -11.4)
            }),
            "1 % mehr z gibt x_min um 0,114 kleiner"
        );
        assert_eq!(
            satz(Aussage::Wirkung {
                bekannt: mit,
                gesucht: pos,
                einfluss: e(Wirkform::Steigung, -0.6)
            }),
            "x_min um 0,05 größer gibt z um 0,03 m kleiner"
        );
        assert_eq!(
            einfluss_text(e(Wirkform::EinheitenJeRelativ, -10.42), pos, "1"),
            "-0,1042 je 1 %"
        );
        assert_eq!(
            einfluss_text(e(Wirkform::RelativJeEinheit, 0.4), mit, "m"),
            "+2,000 % je 0,05"
        );
        assert_eq!(
            einfluss_text(e(Wirkform::Steigung, -0.6), mit, "m"),
            "-0,03000 m je 0,05"
        );
        let n = BlockName::neu("Unterschnitt Rad");
        assert_eq!(
            satz(Aussage::Reichweite {
                bekannt: mit,
                nachweis: &n,
                zustand: Zustand::Erfuellt,
                abstand: Abstand::Wert(-0.256_75),
            }),
            "x_min darf bis -0,257 gehen, bis Unterschnitt Rad erreicht ist (erste Näherung)"
        );
    }
}

/// Die Abweichung einer streuenden Zelle (`7850±3%`, `210+-5`) lesbar: `± 3 %`, `± 5`;
/// `None`, wenn die Zelle nicht streut.
#[must_use]
pub fn streuung_suffix(zelle: &str) -> Option<String> {
    let (_, d) = zelle.split_once('±').or_else(|| zelle.split_once("+-"))?;
    let d = d.split('[').next()?.trim();
    let (d, prozent) = d.strip_suffix('%').map_or((d, false), |d| (d.trim(), true));
    d.replace(',', ".").parse::<f64>().ok()?;
    Some(format!(
        "± {}{}",
        d.replace('.', ","),
        if prozent { " %" } else { "" }
    ))
}

#[cfg(test)]
mod streuung_tests {
    use super::streuung_suffix;

    #[test]
    fn streuung_wird_lesbar() {
        assert_eq!(streuung_suffix("7850±3%").as_deref(), Some("± 3 %"));
        assert_eq!(streuung_suffix("210 +- 2.5").as_deref(), Some("± 2,5"));
        assert_eq!(streuung_suffix("210"), None);
        assert_eq!(streuung_suffix("a..b"), None);
    }
}
