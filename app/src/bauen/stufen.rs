//! Reine Funktionen für das Bearbeiten von Blöcken, Größen und Katalogen: die Leiter der
//! Wissensformen (Abhängigkeit, Waage, Stärke, Formel), Vorlagen für Blöcke aus Zeilen,
//! das Textstück eines Blocks, Wertemengen und Katalogzeilen.

use protokoll::{BlockForm, Blockstufe, Laufrolle, Wertemenge};

/// Die Stufen der Leiter, von unten nach oben.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stufe {
    /// Diese Größen hängen zusammen.
    Abhaengigkeit,
    /// Welche gemeinsam steigen, welche einander ausgleichen.
    Waage,
    /// Exponenten eines Potenzgesetzes.
    Staerke,
    /// Der volle Zusammenhang als Gleichung oder Nachweis.
    Formel,
}

impl Stufe {
    /// Alle, von unten nach oben.
    pub const ALLE: [Self; 4] = [
        Self::Abhaengigkeit,
        Self::Waage,
        Self::Staerke,
        Self::Formel,
    ];

    /// Name auf dem Knopf.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Abhaengigkeit => t!("Abhängigkeit", "Dependency"),
            Self::Waage => t!("Waage", "Balance"),
            Self::Staerke => t!("Stärke", "Scaling"),
            Self::Formel => t!("Formel", "Formula"),
        }
    }

    /// Was die Stufe sagt.
    #[must_use]
    pub fn hilfe(self) -> &'static str {
        match self {
            Self::Abhaengigkeit => t!(
                "Diese Größen hängen zusammen; mehr ist nicht bekannt.",
                "These quantities are related; nothing more is known."
            ),
            Self::Waage => t!(
                "Welche Größen gemeinsam steigen und welche einander ausgleichen.",
                "Which quantities rise together and which balance each other."
            ),
            Self::Staerke => t!(
                "Wie stark jede Größe wirkt: Exponent eines Potenzgesetzes.",
                "How strongly each quantity acts: exponent of a power law."
            ),
            Self::Formel => t!(
                "Der volle Zusammenhang als Gleichung oder Nachweis.",
                "The full relation as an equation or check."
            ),
        }
    }

    /// Die Stufe eines Blocks dieser Form; `None` für Fälle, Kennlinien, Katalogspalten.
    #[must_use]
    pub const fn von(form: BlockForm) -> Option<Self> {
        match form {
            BlockForm::Abhaengigkeit => Some(Self::Abhaengigkeit),
            BlockForm::Waage => Some(Self::Waage),
            BlockForm::Staerke => Some(Self::Staerke),
            BlockForm::Gleichung | BlockForm::Ungleichung => Some(Self::Formel),
            BlockForm::Fallblock | BlockForm::Kennlinie | BlockForm::Katalog => None,
        }
    }
}

/// Exponenten aus einer Waage (links +1, rechts −1), einer Stärke oder einer Formel, die ein
/// Produkt von Potenzen ist.
#[must_use]
pub fn exponenten(stufe: Option<&Blockstufe>) -> Option<Vec<(String, f64)>> {
    match stufe? {
        Blockstufe::Waage { links, rechts } => Some(
            links
                .iter()
                .map(|g| (g.clone(), 1.0))
                .chain(rechts.iter().map(|g| (g.clone(), -1.0)))
                .collect(),
        ),
        Blockstufe::Staerke(v) => Some(v.clone()),
        Blockstufe::Text(t) => super::potenz::exponenten(t),
        Blockstufe::Abhaengigkeit(_) => None,
    }
}

/// Waage aus Exponenten: positive links, negative rechts; `None`, wenn eine Seite leer
/// bliebe.
#[must_use]
pub fn waage_aus(v: &[(String, f64)]) -> Option<Blockstufe> {
    let seite = |links: bool| -> Vec<String> {
        v.iter()
            .filter(|(_, e)| if links { *e > 0.0 } else { *e < 0.0 })
            .map(|(g, _)| g.clone())
            .collect()
    };
    let (links, rechts) = (seite(true), seite(false));
    (!links.is_empty() && !rechts.is_empty()).then_some(Blockstufe::Waage { links, rechts })
}

/// Zahl kurz (`2`, `0.5`, `-0.75`).
#[must_use]
pub fn kurz(x: f64) -> String {
    let t = format!("{x}");
    t.strip_suffix(".0").map_or(t.clone(), str::to_owned)
}

/// Formel aus einem Potenzgesetz: nach der letzten Größe mit negativem Exponenten, für die
/// `folgt` gilt (sonst einer anderen), aufgelöst, mit einem Beiwert `k`. Aus
/// `p * s^-1 * sig^-1 * D` wird `sig = k*p*D/s`.
#[must_use]
pub fn formel_vorschlag(v: &[(String, f64)], folgt: impl Fn(&str) -> bool) -> Option<String> {
    let (ziel, e_ziel) = v
        .iter()
        .rev()
        .find(|(g, e)| *e < 0.0 && folgt(g))
        .or_else(|| v.iter().rev().find(|(g, _)| folgt(g)))
        .or_else(|| v.iter().rev().find(|(_, e)| *e < 0.0))
        .or_else(|| v.last())
        .cloned()?;
    if e_ziel == 0.0 {
        return None;
    }
    let potenz = |g: &str, e: f64| {
        if (e - 1.0).abs() < 1e-12 {
            g.to_owned()
        } else {
            format!("{g}^{}", kurz(e))
        }
    };
    let mut oben = vec!["k".to_owned()];
    let mut unten = Vec::new();
    for (g, e) in v.iter().filter(|(g, _)| *g != ziel) {
        let f = -e / e_ziel;
        if f > 0.0 {
            oben.push(potenz(g, f));
        } else if f < 0.0 {
            unten.push(potenz(g, -f));
        }
    }
    let rechts = match unten.len() {
        0 => oben.join("*"),
        1 => format!("{}/{}", oben.join("*"), unten.join("*")),
        _ => format!("{}/({})", oben.join("*"), unten.join("*")),
    };
    Some(format!("{ziel} = {rechts}"))
}

/// Die Zeilen `erste..=letzte` (ab 1) aus `text`, ohne die gemeinsame Einrückung.
#[must_use]
pub fn textstueck(text: &str, erste: usize, letzte: usize) -> String {
    let stueck: Vec<&str> = text
        .lines()
        .skip(erste.saturating_sub(1))
        .take(letzte.saturating_add(1).saturating_sub(erste))
        .collect();
    let einzug = stueck
        .iter()
        .filter(|z| !z.trim().is_empty())
        .map(|z| z.len() - z.trim_start().len())
        .min()
        .unwrap_or(0);
    stueck
        .iter()
        .map(|z| z.get(einzug..).unwrap_or(z.trim_start()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Der Name im Kopf eines Blocks (erste Zeile, die kein Kommentar ist): `steps S: …` → `S`.
#[must_use]
pub fn blockname_im_kopf(text: &str) -> Option<&str> {
    let zeile = text
        .lines()
        .map(str::trim)
        .find(|z| !z.is_empty() && !z.starts_with('#'))?;
    let name = zeile
        .split_once(':')?
        .0
        .trim()
        .split_once(char::is_whitespace)?
        .1
        .trim();
    (!name.is_empty()).then_some(name)
}

/// Vorlagen für einen Block aus Zeilen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vorlage {
    /// Stufentabelle `steps`.
    Stufen,
    /// Kennlinie `curve`.
    Kennlinie,
    /// Fälle `cases`.
    Faelle,
    /// Auswahl `choice`.
    Auswahl,
    /// Katalog `catalog`.
    Katalog,
}

impl Vorlage {
    /// Vorlagen für einen Block.
    pub const BLOCK: [Self; 3] = [Self::Stufen, Self::Kennlinie, Self::Faelle];
    /// Vorlagen für eine Auswahl.
    pub const AUSWAHL: [Self; 2] = [Self::Auswahl, Self::Katalog];

    /// Name auf dem Knopf.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Stufen => t!("Stufen", "Steps"),
            Self::Kennlinie => t!("Kennlinie", "Curve"),
            Self::Faelle => t!("Fälle", "Cases"),
            Self::Auswahl => t!("Varianten ohne Werte", "Variants without values"),
            Self::Katalog => t!("Varianten mit Spalten", "Variants with columns"),
        }
    }

    /// Der Text der Vorlage; `y` und `x` aus den Größen des Blocks, wo bekannt.
    #[must_use]
    pub fn text(self, name: &str, groessen: &[String]) -> String {
        let y = groessen.last().map_or("y", String::as_str);
        let x = groessen
            .first()
            .filter(|x| *x != y)
            .map_or("x", String::as_str);
        match self {
            Self::Stufen => format!("steps {name}: {y} over {x}\n    upto 1: 0\n    upto 2: 1\n"),
            Self::Kennlinie => {
                format!("curve {name}: {y} over {x}\n    0: 0\n    1: 1\n    2: 4\n")
            }
            Self::Auswahl => format!("variants {name}\n    A\n    B\n    C\n"),
            Self::Katalog => {
                let spalten = if groessen.is_empty() {
                    "d, m".to_owned()
                } else {
                    groessen.join(", ")
                };
                let n = groessen.len().max(2);
                let eins = vec!["1"; n].join(", ");
                let zwei = vec!["2"; n].join(", ");
                format!("variants {name}: {spalten}\n    Z1: {eins}\n    Z2: {zwei}\n")
            }
            Self::Faelle => {
                format!("cases {name}:\n    if {x} < 1: {y} = 0\n    else:   {y} = 1\n")
            }
        }
    }
}

/// Die Wahl der Wertemenge im Formular.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mengenwahl {
    /// Jeder Wert.
    Stetig,
    /// Ganze Zahlen (`integer`).
    Ganz,
    /// Aus einer Liste (`from 1, 2, 5`).
    Liste,
}

impl Mengenwahl {
    /// Alle in der Reihenfolge des Formulars.
    pub const ALLE: [Self; 3] = [Self::Stetig, Self::Ganz, Self::Liste];

    /// Wert im `select`.
    #[must_use]
    pub const fn wert(self) -> &'static str {
        match self {
            Self::Stetig => "stetig",
            Self::Ganz => "ganz",
            Self::Liste => "liste",
        }
    }

    /// Text der Wahl.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::Stetig => t!("jeder Wert", "any value"),
            Self::Ganz => t!("ganze Zahlen (integer)", "whole numbers (integer)"),
            Self::Liste => t!("aus einer Liste (from)", "from a list (from)"),
        }
    }

    /// Die Wahl und der Listentext einer Wertemenge.
    #[must_use]
    pub fn von(m: &Wertemenge) -> (Self, String) {
        match m {
            Wertemenge::Stetig => (Self::Stetig, String::new()),
            Wertemenge::Ganz => (Self::Ganz, String::new()),
            Wertemenge::Liste(w) => (
                Self::Liste,
                w.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
        }
    }

    /// Die Wertemenge aus Wahl und Liste; `None`, solange die Liste nicht lesbar ist
    /// (steigende Zahlen mit Komma dazwischen).
    #[must_use]
    pub fn menge(self, liste: &str) -> Option<Wertemenge> {
        match self {
            Self::Stetig => Some(Wertemenge::Stetig),
            Self::Ganz => Some(Wertemenge::Ganz),
            Self::Liste => {
                let werte = liste
                    .split(',')
                    .map(|w| w.trim().parse::<f64>().ok())
                    .collect::<Option<Vec<f64>>>()?;
                let steigend = werte.windows(2).all(|p| matches!(p, [a, b] if a < b));
                (!werte.is_empty() && steigend).then_some(Wertemenge::Liste(werte))
            }
        }
    }
}

/// Name der gemeinsamen Zeit aus `@std/time.wn`.
const ZEIT: &str = "Time";

/// Was eine Größe ist: eine Zahl, eine Laufgröße oder ein Verlauf über einer Laufgröße.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rollenwahl {
    /// Eine Zahl.
    Zahl,
    /// Eine Laufgröße (Domain) mit Grenzen.
    Lauf,
    /// Ein Verlauf über der Laufgröße mit diesem Namen.
    Verlauf(String),
}

impl Rollenwahl {
    /// Die Wahl zu einer Rolle.
    #[must_use]
    pub fn von(r: &Laufrolle) -> Self {
        match r {
            Laufrolle::Keine => Self::Zahl,
            Laufrolle::Laufgroesse { .. } | Laufrolle::Geteilt => Self::Lauf,
            Laufrolle::Verlauf { lauf } => Self::Verlauf(lauf.clone()),
        }
    }

    /// Wert im `select` (`""` Zahl, `@lauf` Laufgröße, sonst der Name der Laufgröße).
    #[must_use]
    pub fn wert(&self) -> &str {
        match self {
            Self::Zahl => "",
            Self::Lauf => "@lauf",
            Self::Verlauf(l) => l,
        }
    }

    /// Aus dem Wert im `select`.
    #[must_use]
    pub fn aus_wert(w: &str) -> Self {
        match w {
            "" => Self::Zahl,
            "@lauf" => Self::Lauf,
            l => Self::Verlauf(l.to_owned()),
        }
    }

    /// Die Rolle mit den Grenzen einer Laufgröße.
    #[must_use]
    pub fn rolle(&self, von: &str, bis: &str) -> Laufrolle {
        match self {
            Self::Zahl => Laufrolle::Keine,
            Self::Lauf => Laufrolle::Laufgroesse {
                von: von.trim().to_owned(),
                bis: bis.trim().to_owned(),
            },
            Self::Verlauf(l) => Laufrolle::Verlauf { lauf: l.clone() },
        }
    }

    /// Die Wahlmöglichkeiten: Zahl, Verlauf über der gemeinsamen Zeit `Time` (holt sie aus
    /// `@std/time.wn`, wenn nötig), Verlauf über jeder eigenen Laufgröße außer `selbst`,
    /// zuletzt eine neue Laufgröße.
    #[must_use]
    pub fn optionen(laeufe: &[String], selbst: &str) -> Vec<(Self, String)> {
        let mut o = vec![(Self::Zahl, t!("eine Zahl", "a number").to_owned())];
        if selbst != ZEIT {
            o.push((
                Self::Verlauf(ZEIT.to_owned()),
                t!("Verlauf über Zeit (Time)", "field over time (Time)").to_owned(),
            ));
        }
        o.extend(
            laeufe
                .iter()
                .filter(|l| l.as_str() != selbst && l.as_str() != ZEIT)
                .map(|l| {
                    (
                        Self::Verlauf(l.clone()),
                        t!(
                            format!("Verlauf über eigene Laufgröße {l}"),
                            format!("field over own domain {l}")
                        ),
                    )
                }),
        );
        o.push((
            Self::Lauf,
            t!("Laufgröße (Domain), z. B. Ort x", "domain, e.g. position x").to_owned(),
        ));
        o
    }

    /// Ein Satz unter der Wahl: was eine Laufgröße oder ein Verlauf tut.
    #[must_use]
    pub fn hinweis(&self, name: &str) -> Option<String> {
        let n = if name.trim().is_empty() {
            "x"
        } else {
            name.trim()
        };
        match self {
            Self::Zahl => None,
            Self::Lauf => Some(t!(
                format!(
                    "Über {n} laufen Verläufe, zwischen den Grenzen. Danach eine Größe als „Verlauf über {n}“ anlegen."
                ),
                format!(
                    "Fields run over {n}, between the bounds. Then create a quantity as “field over {n}”."
                )
            )),
            Self::Verlauf(lauf) => Some(t!(
                format!(
                    "Ein Verlauf hat an jeder Stelle von {lauf} einen Wert. In Formeln: der({n}) ist die Ableitung nach {lauf}, {n}(0) der Wert am Anfang, max({n}) der größte."
                ),
                format!(
                    "A field has a value at every point of {lauf}. In formulas: der({n}) is the derivative with respect to {lauf}, {n}(0) the value at the start, max({n}) the largest."
                )
            )),
        }
    }
}

/// Ein Zeilenname, wie er in der Datei steht: in Anführungszeichen, wenn er kein
/// Bezeichner ist (`"6204"`, `"M10x1,5"`).
#[must_use]
pub fn zeilenname_im_text(z: &str) -> String {
    let mut zeichen = z.chars();
    let bezeichner = zeichen
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
        && zeichen.all(|c| c.is_alphanumeric() || c == '_');
    if bezeichner {
        z.to_owned()
    } else {
        format!("\"{z}\"")
    }
}

/// Der Text eines Katalogs aus einer einfachen Auswahl mit `groesse` als einziger Spalte;
/// jede Zeile bekommt den Wert 1.
#[must_use]
pub fn katalog_aus_auswahl(name: &str, zeilen: &[String], groesse: &str) -> String {
    use std::fmt::Write as _;
    let mut text = format!("variants {name}: {groesse}\n");
    for z in zeilen {
        let _ = writeln!(text, "    {}: 1", zeilenname_im_text(z));
    }
    text
}

/// Der erste freie Zeilenname `Z1`, `Z2` … neben `zeilen`.
#[must_use]
pub fn freie_zeile(zeilen: &[String]) -> String {
    (1..=zeilen.len() + 1)
        .map(|i| format!("Z{i}"))
        .find(|z| !zeilen.contains(z))
        .unwrap_or_default()
}

/// Dimension der Einheit einer Größe (leer heißt `1`).
fn dimension_von(g: &protokoll::GroesseInfo) -> Option<wirknetz_einheit::Dimension> {
    let text = g.einheit.trim();
    let text = if text.is_empty() { "1" } else { text };
    wirknetz_einheit::lies(text).ok().map(|e| e.dimension())
}

/// Ob ein Block mit diesen Größen eine Formel braucht: Verläufe und Laufgrößen kennen
/// keine Abhängigkeit (`depends`), nur Formeln.
#[must_use]
pub fn braucht_formel(groessen: &[protokoll::GroesseInfo]) -> bool {
    groessen.iter().any(|g| g.lauf != Laufrolle::Keine)
}

/// `a = der(b)` oder `a = der(b, 2)`, wenn `b` ein Verlauf ist und die Einheit von `a` die
/// von `b` durch die der Laufgröße (hoch eins oder zwei) ist.
fn ableitung_zwischen(
    a: &protokoll::GroesseInfo,
    b: &protokoll::GroesseInfo,
    alle: &[protokoll::GroesseInfo],
) -> Option<String> {
    let Laufrolle::Verlauf { lauf } = &b.lauf else {
        return None;
    };
    match &a.lauf {
        Laufrolle::Laufgroesse { .. } | Laufrolle::Geteilt => return None,
        Laufrolle::Verlauf { lauf: anderer } if anderer != lauf => return None,
        Laufrolle::Verlauf { .. } | Laufrolle::Keine => {}
    }
    let l = alle.iter().find(|g| g.name.als_str() == lauf)?;
    let (da, db, dl) = (dimension_von(a)?, dimension_von(b)?, dimension_von(l)?);
    let einmal = db.durch(&dl)?;
    if da == einmal {
        return Some(format!("{} = der({})", a.name, b.name));
    }
    (da == einmal.durch(&dl)?).then(|| format!("{} = der({}, 2)", a.name, b.name))
}

/// Vorschlag für die Formel eines Blocks mit Verläufen (`beteiligt`): eine Ableitung, wenn
/// die Einheiten sie nahelegen (`v = der(x)`), eine Gleichsetzung bei gleicher Einheit und
/// Rolle, sonst keiner. Bei einer einzigen Größe sucht er unter den übrigen Verläufen `alle`.
#[must_use]
pub fn verlauf_vorschlag(
    beteiligt: &[protokoll::GroesseInfo],
    alle: &[protokoll::GroesseInfo],
) -> Option<String> {
    let erste = beteiligt.first()?;
    let paar = |a: &protokoll::GroesseInfo, b: &protokoll::GroesseInfo| {
        ableitung_zwischen(a, b, alle).or_else(|| ableitung_zwischen(b, a, alle))
    };
    if let [a, b] = beteiligt {
        if let Some(f) = paar(a, b) {
            return Some(f);
        }
        let gleich = dimension_von(a).is_some() && dimension_von(a) == dimension_von(b);
        let lauf = |g: &protokoll::GroesseInfo| matches!(g.lauf, Laufrolle::Laufgroesse { .. });
        if gleich && a.lauf == b.lauf && !lauf(a) {
            return Some(format!("{} = {}", a.name, b.name));
        }
    }
    if beteiligt.len() == 1 {
        return alle
            .iter()
            .filter(|g| g.name != erste.name && matches!(g.lauf, Laufrolle::Verlauf { .. }))
            .find_map(|g| paar(erste, g));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leiter_senken_und_heben() {
        let v = vec![
            ("p".to_owned(), 1.0),
            ("s".to_owned(), -1.0),
            ("sig".to_owned(), -1.0),
            ("D".to_owned(), 1.0),
        ];
        assert_eq!(
            formel_vorschlag(&v, |g| g == "sig").as_deref(),
            Some("sig = k*p*D/s")
        );
        assert_eq!(
            waage_aus(&v),
            Some(Blockstufe::Waage {
                links: vec!["p".into(), "D".into()],
                rechts: vec!["s".into(), "sig".into()],
            })
        );
        assert_eq!(waage_aus(&[("a".to_owned(), 1.0)]), None);
        let aus_formel = exponenten(Some(&Blockstufe::Text("f = F*l^3/(48*E*I)".into())));
        assert!(
            aus_formel.is_some_and(|e| e.iter().any(|(g, x)| g == "l" && (*x - 3.0).abs() < 1e-9))
        );
    }

    #[test]
    fn blocktext_aus_der_datei() {
        let text = "a\n    steps S: y over x\n      upto 1: 0\nb\n";
        let stueck = textstueck(text, 2, 3);
        assert_eq!(stueck, "steps S: y over x\n  upto 1: 0");
        assert_eq!(blockname_im_kopf(&stueck), Some("S"));
        assert_eq!(blockname_im_kopf("# nur Kommentar"), None);
    }

    #[test]
    fn mengen_und_zeilen() {
        assert_eq!(
            Mengenwahl::Liste.menge("1, 2, 5"),
            Some(Wertemenge::Liste(vec![1.0, 2.0, 5.0]))
        );
        assert_eq!(Mengenwahl::Liste.menge("2, 1"), None);
        assert_eq!(Mengenwahl::Liste.menge("1, x"), None);
        assert_eq!(zeilenname_im_text("6204"), "\"6204\"");
        assert_eq!(zeilenname_im_text("S235"), "S235");
        assert_eq!(freie_zeile(&["Z1".into(), "Z3".into()]), "Z2");
        assert_eq!(
            katalog_aus_auswahl("W", &["S235".into()], "R_e"),
            "variants W: R_e\n    S235: 1\n"
        );
    }

    #[test]
    fn zeit_zuerst_und_nie_als_eigene_laufgroesse() {
        let o = Rollenwahl::optionen(&["x".into(), "Time".into()], "v");
        let wahl: Vec<_> = o.iter().map(|(r, _)| r.clone()).collect();
        assert_eq!(
            wahl,
            [
                Rollenwahl::Zahl,
                Rollenwahl::Verlauf("Time".into()),
                Rollenwahl::Verlauf("x".into()),
                Rollenwahl::Lauf,
            ]
        );
        // Die Zeit selbst bekommt keinen Verlauf über sich.
        let o = Rollenwahl::optionen(&[], "Time");
        assert!(!o.iter().any(|(r, _)| matches!(r, Rollenwahl::Verlauf(_))));
    }

    #[test]
    fn rollen_hin_und_zurueck() {
        for r in [
            Rollenwahl::Zahl,
            Rollenwahl::Lauf,
            Rollenwahl::Verlauf("t".into()),
        ] {
            assert_eq!(Rollenwahl::aus_wert(r.wert()), r);
        }
        assert_eq!(
            Rollenwahl::Lauf.rolle(" 0 ", "T"),
            Laufrolle::Laufgroesse {
                von: "0".into(),
                bis: "T".into()
            }
        );
    }
}
