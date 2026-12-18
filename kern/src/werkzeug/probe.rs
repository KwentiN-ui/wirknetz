//! Ein winziges zweites Werkzeug, nur in den Tests: zeigt, dass der Rahmen nicht auf ein
//! bestimmtes Werkzeug zugeschnitten ist. Ein Punkt auf einer Geraden mit Abstand vom
//! Ursprung:
//!
//! ```text
//! probe P [m] "Punkt"
//!     at 2
//!     length = d
//! end
//! ```
//!
//! `at` ist die Zeichenlage (Startwert von `P.x`), `length = …` die Bedingung, `P.double()`
//! das Ergebnis `2·P.x`.

use std::fmt;

use super::{
    Gelesen, Innengroesse, Kopfeinheit, Senke, Werkzeug, WerkzeugFehler, Werkzeugart,
    Werkzeugfehler, Werkzeugkopf, Zeilenort,
};
use crate::ausdruck::Ausdruck;
use crate::lesen::{LeseUrsache, erstes_wort};

/// Das Probewerkzeug.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    /// Zeichenlage.
    pub(crate) lage: f64,
    /// Ort der Formel nach `length =`.
    pub(crate) laenge: Option<Zeilenort>,
}

/// Fehler des Probewerkzeugs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probefehler {
    /// `at` ohne Zahl.
    LageUnlesbar,
}

impl fmt::Display for Probefehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LageUnlesbar => schreibe!(f, "at braucht eine Zahl", "at needs a number"),
        }
    }
}

impl From<Probefehler> for LeseUrsache {
    fn from(fehler: Probefehler) -> Self {
        Self::Werkzeug(WerkzeugFehler::Probe(fehler))
    }
}

impl Werkzeug for Probe {
    const ART: Werkzeugart = Werkzeugart::Probe;
    const WORT: &'static str = "probe";
    const ZEILENWOERTER: &'static [&'static str] = &["at", "length"];
    const ERGEBNISSE: &'static [&'static str] = &["double"];
    const EINHEIT: Kopfeinheit = Kopfeinheit::Laenge;

    fn lies<'a>(_kopf: &Werkzeugkopf, zeilen: &[&'a str]) -> Gelesen<'a, Self> {
        let mut probe = Self {
            lage: 1.0,
            laenge: None,
        };
        let mut fehler = Vec::new();
        for (i, zeile) in zeilen.iter().enumerate() {
            match erstes_wort(zeile) {
                ("at", rest) => match rest.parse::<f64>() {
                    Ok(x) if x.is_finite() => probe.lage = x,
                    _ => fehler.push(Werkzeugfehler {
                        stueck: rest,
                        ursache: Probefehler::LageUnlesbar.into(),
                    }),
                },
                ("length", rest) => {
                    let formel = rest.trim_start_matches('=').trim();
                    probe.laenge = Some(Zeilenort::von(i, zeile, formel));
                }
                _ => {}
            }
        }
        (probe, fehler)
    }

    fn innengroessen(&self, kopf: &Werkzeugkopf) -> Vec<Innengroesse> {
        let einheit = kopf.einheit.clone().unwrap_or_else(|| "m".to_owned());
        vec![
            Innengroesse {
                endung: "x".to_owned(),
                einheit: einheit.clone(),
                start: self.lage,
                bereich: Some((-1e9, 1e9)),
                beschreibung: "Lage".to_owned(),
            },
            Innengroesse {
                endung: "double".to_owned(),
                einheit,
                start: 2.0 * self.lage,
                bereich: Some((-2e9, 2e9)),
                beschreibung: "doppelte Lage".to_owned(),
            },
        ]
    }

    fn gleichungen(&self, _kopf: &Werkzeugkopf, senke: &mut Senke<'_>) {
        let (Some(x), Some(doppelt)) = (senke.innen("x"), senke.innen("double")) else {
            return;
        };
        if let Some(ort) = self.laenge
            && let Some(rechts) = senke.formel(ort)
        {
            senke.gleichung("length".to_owned(), Some(ort), x.clone(), rechts);
        }
        senke.gleichung(
            "double".to_owned(),
            None,
            doppelt,
            Ausdruck::Mul(Box::new(Ausdruck::Zahl(2.0)), Box::new(x)),
        );
    }

    fn ast_treu(&self) -> bool {
        true
    }

    fn formelstuecke(zeile: &str) -> Vec<(usize, usize)> {
        let (wort, rest) = erstes_wort(zeile);
        if wort != "length" {
            return Vec::new();
        }
        let formel = rest.trim_start_matches('=').trim();
        let ort = Zeilenort::von(0, zeile, formel);
        vec![(ort.von, ort.bis)]
    }
}
