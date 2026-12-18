//! Bausteine für Diagramme als SVG aus Rust: Maß und Abbildung einer Achse, runde
//! Teilstriche, Punktfolgen. Alles rein (ohne Ansicht), damit Zeichnen und Zeigerlogik ohne
//! Fenster testbar sind und keine Browser-Messung brauchen.

pub mod achsen;

/// Maß einer Achse: logarithmisch für positive Größen, linear für Größen mit Vorzeichen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mass {
    /// Logarithmisch (nur positive Werte).
    Log,
    /// Linear.
    Linear,
}

impl Mass {
    /// Wert im Maß der Achse.
    #[must_use]
    pub fn hin(self, w: f64) -> f64 {
        match self {
            Self::Log => w.ln(),
            Self::Linear => w,
        }
    }

    /// Wert zurück aus dem Maß der Achse.
    #[must_use]
    pub fn her(self, m: f64) -> f64 {
        match self {
            Self::Log => m.exp(),
            Self::Linear => m,
        }
    }

    /// Ob der Wert auf einer Achse dieses Maßes liegen kann.
    #[must_use]
    pub fn gilt(self, w: f64) -> bool {
        w.is_finite()
            && match self {
                Self::Log => w > 0.0,
                Self::Linear => true,
            }
    }
}

/// Abbildung eines Wertebereichs auf eine Strecke in Pixeln, im Maß der Achse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Achse {
    /// Maß.
    pub mass: Mass,
    lo: f64,
    hi: f64,
    von: f64,
    bis: f64,
}

impl Achse {
    /// Bereich der Werte mit 5 % Rand auf die Strecke `von`..`bis` (Pixel; für eine
    /// y-Achse `von` unten). Eine lineare Achse mit `mit_null` schließt die Null ein, wenn die Werte sie überdecken
    /// oder nah daran liegen.
    /// `None`, wenn kein Wert auf einer Achse dieses Maßes liegen kann.
    #[must_use]
    pub fn neu(
        mass: Mass,
        werte: impl Iterator<Item = f64>,
        mit_null: bool,
        von: f64,
        bis: f64,
    ) -> Option<Self> {
        let (mut lo, mut hi) = werte
            .filter(|w| mass.gilt(*w))
            .map(|w| mass.hin(w))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            });
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        // Null nur, wenn die Daten sie überdecken oder nah daran liegen (Abstand höchstens
        // die halbe Spannweite); sonst würde eine schmale Kurve flach aussehen.
        if mit_null && mass == Mass::Linear {
            let abstand = if lo <= 0.0 && hi >= 0.0 {
                0.0
            } else {
                lo.abs().min(hi.abs())
            };
            if abstand <= 0.5 * (hi - lo) || hi <= lo && lo == 0.0 {
                lo = lo.min(0.0);
                hi = hi.max(0.0);
            }
        }
        let rand = if hi > lo {
            (hi - lo) * 0.05
        } else {
            match mass {
                Mass::Log => 0.1,
                Mass::Linear => (lo.abs() * 0.1).max(1e-9),
            }
        };
        Some(Self {
            mass,
            lo: lo - rand,
            hi: hi + rand,
            von,
            bis,
        })
    }

    /// Fester Ausschnitt `unten`..`oben` (Werte, ohne Rand) auf die Strecke `von`..`bis`.
    /// `None`, wenn ein Rand nicht auf eine Achse dieses Maßes passt oder der Ausschnitt
    /// leer ist.
    #[must_use]
    pub fn fest(mass: Mass, unten: f64, oben: f64, von: f64, bis: f64) -> Option<Self> {
        let (lo, hi) = (mass.hin(unten), mass.hin(oben));
        (mass.gilt(unten) && mass.gilt(oben) && lo.is_finite() && hi.is_finite() && hi > lo)
            .then_some(Self {
                mass,
                lo,
                hi,
                von,
                bis,
            })
    }

    /// Pixel zum Wert.
    #[must_use]
    pub fn px(self, w: f64) -> f64 {
        self.von + (self.mass.hin(w) - self.lo) / (self.hi - self.lo) * (self.bis - self.von)
    }

    /// Wert zum Pixel, die Umkehrung von [`Achse::px`].
    #[must_use]
    pub fn wert(self, px: f64) -> f64 {
        self.mass
            .her(self.lo + (px - self.von) / (self.bis - self.von) * (self.hi - self.lo))
    }

    /// Kleinster gezeigter Wert.
    #[must_use]
    pub fn unten(self) -> f64 {
        self.mass.her(self.lo)
    }

    /// Größter gezeigter Wert.
    #[must_use]
    pub fn oben(self) -> f64 {
        self.mass.her(self.hi)
    }

    /// Anfang und Ende der Strecke in Pixeln, aufsteigend.
    #[must_use]
    pub fn strecke(self) -> (f64, f64) {
        (self.von.min(self.bis), self.von.max(self.bis))
    }

    /// Runde Teilstriche im Maß der Achse.
    #[must_use]
    pub fn striche(self) -> Vec<achsen::Teilstrich> {
        match self.mass {
            Mass::Log => achsen::logarithmisch(self.unten(), self.oben()),
            Mass::Linear => achsen::linear(self.unten(), self.oben()),
        }
    }
}

/// Punktfolge für `points` eines SVG-Polygonzugs.
#[must_use]
pub fn punkte(p: impl IntoIterator<Item = (f64, f64)>) -> String {
    p.into_iter()
        .map(|(x, y)| format!("{x:.1},{y:.1}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Wert einer Kurve (aufsteigend in x) bei `x`, linear zwischen Nachbarpunkten im Maß
/// beider Achsen; vor dem ersten und hinter dem letzten Punkt dessen Wert.
#[must_use]
pub fn auf_kurve(kurve: &[(f64, f64)], x: f64, mx: Mass, my: Mass) -> Option<f64> {
    let rechts = kurve.partition_point(|p| p.0 < x);
    let links = rechts.checked_sub(1).and_then(|j| kurve.get(j));
    match (links, kurve.get(rechts)) {
        (Some(l), Some(r)) if r.0 > l.0 => {
            let anteil = (mx.hin(x) - mx.hin(l.0)) / (mx.hin(r.0) - mx.hin(l.0));
            Some(my.her(my.hin(l.1) + anteil * (my.hin(r.1) - my.hin(l.1))))
        }
        (_, Some(r)) => Some(r.1),
        (Some(l), None) => Some(l.1),
        (None, None) => None,
    }
}

/// Ungefähre Breite einer Beschriftung in Pixeln (12 px Schrift).
#[must_use]
pub fn textbreite(text: &str) -> f64 {
    crate::format::anzahl_f64(text.chars().count()) * 6.5
}

/// Beschriftung einer Größe in einem Diagramm: Beschreibung neben dem Formelzeichen, dahinter
/// die Einheit. Bei Platzmangel wird nur die Beschreibung gekürzt (mit „…“) oder ganz
/// weggelassen; Zeichen und Einheit bleiben immer ganz. `voll` ist der ungekürzte Text für
/// den Tooltip.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Groessentitel {
    /// Gezeigter Text, auf den Platz gekürzt.
    pub kurz: String,
    /// Ganzer Text: Beschreibung, Zeichen, Einheit.
    pub voll: String,
}

impl Groessentitel {
    /// Ob die Beschreibung gekürzt wurde (dann lohnt der Tooltip).
    #[must_use]
    pub fn gekuerzt(&self) -> bool {
        self.kurz != self.voll
    }
}

/// „[`MPa`]“ hinter dem Zeichen, ohne Einheit (leer oder „1“) nichts.
fn einheit_klammer(einheit: &str) -> String {
    if einheit.is_empty() || einheit == "1" {
        String::new()
    } else {
        format!(" [{einheit}]")
    }
}

/// „Beschreibung zeichen“ oder nur „zeichen“.
fn mit_beschreibung(beschreibung: &str, zeichen: &str) -> String {
    if beschreibung.is_empty() {
        zeichen.to_owned()
    } else {
        format!("{beschreibung} {zeichen}")
    }
}

/// Die längste Kürzung der Beschreibung, für die `passt` gilt: ganz, dann Zeichen für Zeichen
/// kürzer mit „…“, zuletzt leer. Das Zeichen selbst wird nie gekürzt.
fn kuerze(beschreibung: &str, passt: impl Fn(&str) -> bool) -> String {
    let beschreibung = beschreibung.trim();
    if passt(beschreibung) {
        return beschreibung.to_owned();
    }
    let anzahl = beschreibung.chars().count();
    for n in (1..anzahl).rev() {
        let kopf: String = beschreibung.chars().take(n).collect();
        let kurz = format!("{}…", kopf.trim_end());
        if passt(&kurz) {
            return kurz;
        }
    }
    String::new()
}

/// Titel einer Größe in einer Zeile, höchstens `breite` Pixel breit (geschätzt wie
/// [`textbreite`]). `einheit` ist schon schön gesetzt (etwa aus `format::einheit_schoen`).
#[must_use]
pub fn groessentitel(
    beschreibung: &str,
    zeichen: &str,
    einheit: &str,
    breite: f64,
) -> Groessentitel {
    let e = einheit_klammer(einheit);
    let text = |b: &str| format!("{}{e}", mit_beschreibung(b, zeichen));
    let b = kuerze(beschreibung, |b| textbreite(&text(b)) <= breite);
    Groessentitel {
        kurz: text(&b),
        voll: text(beschreibung.trim()),
    }
}

/// Titel einer Größe in höchstens `hoechstens` Zeilen von etwa `breite` Zeichen (ohne
/// Einheit; die steht in der Ansicht eigens darunter). Das Zeichen steht ganz in einer Zeile.
#[must_use]
pub fn titelzeilen(
    beschreibung: &str,
    zeichen: &str,
    breite: usize,
    hoechstens: usize,
) -> (Vec<String>, String) {
    let b = kuerze(beschreibung, |b| {
        zeilen_getrennt(&mit_beschreibung(b, zeichen), breite).len() <= hoechstens
    });
    (
        zeilen_getrennt(&mit_beschreibung(&b, zeichen), breite),
        mit_beschreibung(beschreibung.trim(), zeichen),
    )
}

/// Wie [`zeilen`], aber ein Wort, das allein nicht in eine Zeile passt, wird mit Trennstrich
/// auf mehrere Zeilen verteilt, damit nichts über den Rand ragt.
fn zeilen_getrennt(text: &str, breite: usize) -> Vec<String> {
    let breite = breite.max(3);
    let mut aus: Vec<String> = Vec::new();
    for z in zeilen(text, breite) {
        let mut rest: Vec<char> = z.chars().collect();
        while rest.len() > breite {
            let kopf: String = rest.drain(..breite - 1).collect();
            aus.push(format!("{kopf}-"));
        }
        aus.push(rest.into_iter().collect());
    }
    aus
}

/// Bricht einen Text an Leerzeichen in Zeilen von höchstens etwa `breite` Zeichen.
#[must_use]
pub fn zeilen(text: &str, breite: usize) -> Vec<String> {
    let mut aus: Vec<String> = Vec::new();
    for wort in text.split_whitespace() {
        match aus.last_mut() {
            Some(z) if z.chars().count() + 1 + wort.chars().count() <= breite => {
                z.push(' ');
                z.push_str(wort);
            }
            _ => aus.push(wort.to_owned()),
        }
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titel_kuerzt_nur_die_beschreibung() {
        let t = groessentitel("Zahnfußspannung Ritzel", "sigF1", "MPa", 1000.0);
        assert_eq!(t.kurz, "Zahnfußspannung Ritzel sigF1 [MPa]");
        assert!(!t.gekuerzt());
        let t = groessentitel(
            "Zahnfußspannung Ritzel",
            "sigF1",
            "MPa",
            textbreite("Zahnfuß… sigF1 [MPa]"),
        );
        assert_eq!(t.kurz, "Zahnfuß… sigF1 [MPa]");
        assert_eq!(t.voll, "Zahnfußspannung Ritzel sigF1 [MPa]");
        // Kein Platz: Zeichen und Einheit bleiben ganz.
        let t = groessentitel("Zahnfußspannung", "sigF1", "MPa", 10.0);
        assert_eq!(t.kurz, "sigF1 [MPa]");
        assert_eq!(groessentitel("", "z1", "1", 10.0).kurz, "z1");
    }

    #[test]
    fn titelzeilen_halten_die_zeilenzahl() {
        let (z, voll) = titelzeilen(
            "sehr lange Beschreibung einer Größe im Getriebe",
            "sigH1",
            15,
            3,
        );
        assert!(z.len() <= 3);
        assert_eq!(
            z.last().map(String::as_str).map(|l| l.ends_with("sigH1")),
            Some(true)
        );
        assert_eq!(
            voll,
            "sehr lange Beschreibung einer Größe im Getriebe sigH1"
        );
        // Ein Wort, das nicht in eine Zeile passt, wird getrennt statt abgeschnitten.
        let (z, _) = titelzeilen("Flächenträgheitsmoment", "I", 14, 4);
        assert!(z.iter().all(|l| l.chars().count() <= 14), "{z:?}");
        assert_eq!(z.join("").replace('-', ""), "FlächenträgheitsmomentI");
        // Das Zeichen selbst wird nie gekürzt.
        let (z, _) = titelzeilen("", "einsehrlangeszeichen_ohne_ende", 15, 1);
        assert_eq!(
            z.join("").replace('-', ""),
            "einsehrlangeszeichen_ohne_ende"
        );
    }

    #[test]
    fn achse_hin_und_zurueck() {
        let Some(a) = Achse::neu(Mass::Log, [1.0, 100.0].into_iter(), false, 0.0, 200.0) else {
            panic!("Achse");
        };
        for w in [1.0, 10.0, 100.0] {
            assert!((a.wert(a.px(w)) - w).abs() < 1e-9 * w);
        }
        // 10 liegt im log-Maß in der Mitte.
        assert!((a.px(10.0) - 100.0).abs() < 1e-9);
        assert!(Achse::neu(Mass::Log, [-1.0, 0.0].into_iter(), false, 0.0, 1.0).is_none());
        let Some(l) = Achse::neu(Mass::Linear, [1.0, 4.0].into_iter(), true, 100.0, 0.0) else {
            panic!("Achse");
        };
        assert!(l.unten() < 0.0 && l.px(0.0) < 100.0);
        assert_eq!(l.strecke(), (0.0, 100.0));
        // Schmale Kurve fern der Null: Achse folgt den Daten.
        let Some(n) = Achse::neu(Mass::Linear, [3.2e-4, 3.9e-4].into_iter(), true, 100.0, 0.0)
        else {
            panic!("Achse");
        };
        assert!(n.unten() > 3.0e-4);
    }

    #[test]
    fn kurve_zwischen_punkten() {
        let k = [(1.0, 1.0), (4.0, 16.0)];
        // Im log-log-Maß ist y = x² eine Gerade: bei 2 genau 4.
        let y = auf_kurve(&k, 2.0, Mass::Log, Mass::Log).unwrap_or(f64::NAN);
        assert!((y - 4.0).abs() < 1e-9);
        assert_eq!(auf_kurve(&k, 0.5, Mass::Linear, Mass::Linear), Some(1.0));
        assert_eq!(auf_kurve(&k, 9.0, Mass::Linear, Mass::Linear), Some(16.0));
        assert_eq!(auf_kurve(&[], 1.0, Mass::Linear, Mass::Linear), None);
        assert_eq!(punkte([(1.0, 2.0), (3.26, 4.0)]), "1.0,2.0 3.3,4.0");
    }
}
