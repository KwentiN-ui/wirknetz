//! Werte einer Größe im Text: `S = 20e3[N]`, `range Q = 1000..5000[kg/h]`.
//!
//! Ein Wert, den der Text einer Größe gibt (Punkt, `known`, `designcase`, `range`,
//! `optimize` in einer Frage), trägt seine Einheit in eckigen Klammern direkt hinter der
//! Zahl, so wie eine Zahl in einer Formel (`9.81[m/s^2]`). Die Einheit muss nicht die der
//! Größe sein, nur dieselbe Dimension haben: `S = 20[kN]` bei `S [N]` ist `20000`.
//!
//! Ohne Einheit geht ein Wert nur bei einer dimensionslosen Größe (`[1]`, `[%]`, `[°]`);
//! er steht dann in ihrer Einheit. Einer Größe mit Dimension fehlt sonst die Einheit: Das
//! ist ein Lesefehler mit dem Vorschlag, die Einheit der Größe dazuzuschreiben.
//!
//! Eine Spanne `von..bis` darf die Einheit einmal am Ende tragen; sie gilt dann für beide
//! Enden (`0.03..0.1[m]`). Trägt jedes Ende eine, gilt jede für sich.
//!
//! Werte in Tabellen (Katalog, Stufen, Fälle, Kennlinie, Daten) und der Bereich in der
//! Zeile `quantity` stehen weiter ohne Einheit in der Einheit der Größe: Die steht dort im
//! Kopf oder in derselben Zeile.

use std::fmt;

use crate::ausdruck::lies_zahl;
use crate::einheit::{self, Einheit, EinheitFehler};
use crate::modell::Groesse;

/// Warum ein Wert einer Größe nicht gelesen wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wertfehler {
    /// Vor der Einheit steht keine Zahl.
    KeineZahl {
        /// Der Text vor der Einheit.
        text: String,
    },
    /// Die Einheit in den Klammern ist keine.
    EinheitUnlesbar {
        /// Die Einheit, wie sie dasteht.
        einheit: String,
        /// Warum sie nicht gelesen wird.
        fehler: EinheitFehler,
    },
    /// Die Einheit hat eine andere Dimension als die der Größe.
    EinheitPasstNicht {
        /// Die Einheit des Werts.
        einheit: String,
        /// Die Einheit der Größe.
        groesse: String,
    },
    /// Der Wert hat keine Einheit, die Größe aber eine Dimension.
    EinheitFehlt {
        /// Die Einheit der Größe, wie sie dasteht.
        groesse: String,
    },
}

impl fmt::Display for Wertfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeineZahl { text } => {
                schreibe!(f, "\"{text}\" ist keine Zahl", "\"{text}\" is not a number")
            }
            Self::EinheitUnlesbar { einheit, fehler } => {
                write!(f, "[{einheit}]: {fehler}")
            }
            Self::EinheitPasstNicht { einheit, groesse } => schreibe!(
                f,
                "[{einheit}] lässt sich nicht in [{groesse}] umrechnen, die Einheit der Größe",
                "[{einheit}] cannot be converted into [{groesse}], the unit of the quantity"
            ),
            Self::EinheitFehlt { groesse } => schreibe!(
                f,
                "der Wert braucht eine Einheit, z. B. die der Größe: [{groesse}]",
                "the value needs a unit, e.g. that of the quantity: [{groesse}]"
            ),
        }
    }
}

impl std::error::Error for Wertfehler {}

/// Teilt einen Wert in Zahl und Einheit: `20e3[N]` in `20e3` und `Some("N")`, `20e3` in
/// `20e3` und `None`. Leerraum am Rand fällt weg, auch vor der Klammer.
#[must_use]
pub fn teile(text: &str) -> (&str, Option<&str>) {
    let text = text.trim();
    if let Some(ohne) = text.strip_suffix(']')
        && let Some((zahl, einheit)) = ohne.rsplit_once('[')
    {
        return (zahl.trim_end(), Some(einheit.trim()));
    }
    (text, None)
}

/// Ob ein Wert einer Größe in dieser Einheit eine Einheit tragen muss: wenn die Einheit
/// eine Dimension hat. Eine unlesbare Einheit verlangt keine.
#[must_use]
pub fn braucht_einheit(einheit: &str) -> bool {
    einheit::lies(einheit).is_ok_and(|e| !e.dimension().ist_eins())
}

/// Der Wert, wie er im Text stehen soll: `wert` mit der Einheit `einheit` dahinter, wenn
/// er keine trägt und die Größe eine braucht ([`braucht_einheit`]); sonst wie er ist.
#[must_use]
pub fn mit_einheit(wert: &str, einheit: &str) -> String {
    let wert = wert.trim();
    match teile(wert) {
        (_, Some(_)) => wert.to_owned(),
        (zahl, None) if braucht_einheit(einheit) => format!("{zahl}[{}]", einheit.trim()),
        (zahl, None) => zahl.to_owned(),
    }
}

/// Eine Spanne `von..bis`, wie sie im Text stehen soll: Trägt kein Ende eine Einheit und
/// braucht die Größe eine, steht die ihre einmal am Ende (`0.03..0.1[m]`).
#[must_use]
pub fn spanne_mit_einheit(von: &str, bis: &str, einheit: &str) -> String {
    let (von, bis) = (von.trim(), bis.trim());
    match (teile(von).1, teile(bis).1) {
        (None, None) => format!("{von}..{}", mit_einheit(bis, einheit)),
        _ => format!("{von}..{bis}"),
    }
}

/// Liest die Zahl vor der Einheit (alles, was [`lies_zahl`] kann).
fn zahl(text: &str) -> Result<f64, Wertfehler> {
    lies_zahl(text).map_err(|_| Wertfehler::KeineZahl {
        text: text.trim().to_owned(),
    })
}

/// Liest eine Einheit in Klammern.
fn einheit_von(text: &str) -> Result<Einheit, Wertfehler> {
    einheit::lies(text).map_err(|fehler| Wertfehler::EinheitUnlesbar {
        einheit: text.to_owned(),
        fehler,
    })
}

/// Rechnet `x` in `von` in die Einheit der Größe um.
pub(crate) fn umgerechnet(x: f64, von: &str, groesse: &Groesse) -> Result<f64, Wertfehler> {
    let von_e = einheit_von(von)?;
    let Some(ziel) = groesse.gelesene_einheit() else {
        // Ohne lesbare Einheit der Größe gilt nur dieselbe Schreibweise.
        return if von.trim() == groesse.einheit().trim() {
            Ok(x)
        } else {
            Err(Wertfehler::EinheitPasstNicht {
                einheit: von.to_owned(),
                groesse: groesse.einheit().to_owned(),
            })
        };
    };
    von_e
        .nach(&ziel)
        .map(|u| u.wert(x))
        .ok_or_else(|| Wertfehler::EinheitPasstNicht {
            einheit: von.to_owned(),
            groesse: groesse.einheit().to_owned(),
        })
}

/// Ob der Wert einer Größe ohne Einheit dastehen darf.
fn ohne_einheit_erlaubt(groesse: &Groesse) -> bool {
    groesse
        .gelesene_einheit()
        .is_none_or(|e| e.dimension().ist_eins())
}

/// Liest einen Wert der Größe `quantity`, in ihrer Einheit.
///
/// # Errors
/// [`Wertfehler`]: keine Zahl, unlesbare oder unpassende Einheit, fehlende Einheit bei
/// einer Größe mit Dimension.
pub fn lies_wert(text: &str, groesse: &Groesse) -> Result<f64, Wertfehler> {
    match teile(text) {
        (z, Some(e)) => umgerechnet(zahl(z)?, e, groesse),
        (z, None) => {
            let x = zahl(z)?;
            if ohne_einheit_erlaubt(groesse) {
                Ok(x)
            } else {
                Err(Wertfehler::EinheitFehlt {
                    groesse: groesse.einheit().trim().to_owned(),
                })
            }
        }
    }
}

/// Liest eine Spanne `von..bis` der Größe `quantity`, in ihrer Einheit. `None`, wenn kein
/// `..` darin steht.
///
/// # Errors
/// Wie [`lies_wert`]; eine Einheit nur am Ende gilt für beide Enden.
#[must_use]
pub fn lies_spanne(text: &str, groesse: &Groesse) -> Option<Result<(f64, f64), Wertfehler>> {
    let (von, bis) = text.split_once("..")?;
    let (von_z, von_e) = teile(von);
    let (bis_z, bis_e) = teile(bis);
    let gemeinsam = bis_e.or(von_e);
    let ende = |z: &str, e: Option<&str>| match e.or(gemeinsam) {
        Some(e) => umgerechnet(zahl(z)?, e, groesse),
        None => lies_wert(z, groesse),
    };
    Some(ende(von_z, von_e).and_then(|u| Ok((u, ende(bis_z, bis_e)?))))
}

/// Liest eine Eingabe aus der Oberfläche für die Größe `quantity`, in ihrer Einheit: eine
/// bloße Zahl gilt in der Einheit der Größe, eine Einheit darf in Klammern (`20[cm]`) oder
/// nach Leerraum (`20 cm`) folgen.
///
/// # Errors
/// [`Wertfehler`] wie [`lies_wert`], nur nie [`Wertfehler::EinheitFehlt`].
pub fn lies_eingabe(text: &str, groesse: &Groesse) -> Result<f64, Wertfehler> {
    let text = text.trim();
    if let Ok(x) = lies_zahl(text) {
        return Ok(x);
    }
    if let (z, Some(e)) = teile(text) {
        return umgerechnet(zahl(z)?, e, groesse);
    }
    if let Some((z, e)) = text.rsplit_once(char::is_whitespace)
        && let Ok(x) = lies_zahl(z)
    {
        return umgerechnet(x, e.trim(), groesse);
    }
    zahl(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(einheit: &str) -> Groesse {
        Groesse::neu("x", einheit)
    }

    #[test]
    fn wert_mit_und_ohne_einheit() {
        assert_eq!(lies_wert("20e3[N]", &g("N")), Ok(20e3));
        assert_eq!(lies_wert("20 [kN]", &g("N")), Ok(20e3));
        assert_eq!(lies_wert("5[%]", &g("1")), Ok(0.05));
        assert_eq!(lies_wert("0.3", &g("1")), Ok(0.3));
        assert_eq!(lies_wert("5", &g("%")), Ok(5.0));
        assert_eq!(
            lies_wert("0.2", &g("m")),
            Err(Wertfehler::EinheitFehlt {
                groesse: "m".to_owned()
            })
        );
        assert!(matches!(
            lies_wert("2[kg]", &g("m")),
            Err(Wertfehler::EinheitPasstNicht { .. })
        ));
        assert!(matches!(
            lies_wert("2[Nx]", &g("N*m")),
            Err(Wertfehler::EinheitUnlesbar { .. })
        ));
    }

    #[test]
    fn spanne_mit_gemeinsamer_einheit() {
        let mm = |t: &str| lies_spanne(t, &g("m")).map(|r| r.map(|(a, b)| (a * 1e3, b * 1e3)));
        assert!(
            matches!(mm("30..100[mm]"), Some(Ok((a, b))) if (a - 30.0).abs() < 1e-9 && (b - 100.0).abs() < 1e-9)
        );
        assert!(
            matches!(mm("0.03[m]..100[mm]"), Some(Ok((a, b))) if (a - 30.0).abs() < 1e-9 && (b - 100.0).abs() < 1e-9)
        );
        assert!(matches!(
            mm("0.03..0.1"),
            Some(Err(Wertfehler::EinheitFehlt { .. }))
        ));
        assert!(mm("0.03").is_none());
    }

    #[test]
    fn eingabe_der_oberflaeche() {
        assert_eq!(lies_eingabe("0.2", &g("m")), Ok(0.2));
        assert!((lies_eingabe("20 cm", &g("m")).unwrap_or(0.0) - 0.2).abs() < 1e-12);
        assert!((lies_eingabe("20[cm]", &g("m")).unwrap_or(0.0) - 0.2).abs() < 1e-12);
        assert!(matches!(
            lies_eingabe("20 kg", &g("m")),
            Err(Wertfehler::EinheitPasstNicht { .. })
        ));
    }

    #[test]
    fn schreibt_die_einheit_dazu() {
        assert_eq!(mit_einheit("20e3", "N"), "20e3[N]");
        assert_eq!(mit_einheit("20[kN]", "N"), "20[kN]");
        assert_eq!(mit_einheit("0.3", "1"), "0.3");
        assert_eq!(spanne_mit_einheit("0.03", "0.1", "m"), "0.03..0.1[m]");
        assert_eq!(spanne_mit_einheit("1", "2", "1"), "1..2");
    }
}
