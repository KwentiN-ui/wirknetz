//! Signaturen der eingebauten Funktionen des Textformats: welche Formen eine Funktion hat,
//! was jedes Argument ist und was die Funktion liefert.
//!
//! Der Editor zeigt in der offenen Klammer einer Funktion (`der(|`) die Signatur mit dem
//! Argument an der Schreibmarke ([`Signaturhilfe`]), und die Vorschläge richten sich nach
//! der [`Argumentart`] dieses Arguments (in `der(…)` nur Verläufe, in `area(…)` nur
//! Skizzen). Eine neue eingebaute Funktion bekommt hier ihre Formen.

use crate::quelltext::FUNKTIONEN;
use crate::werkzeug::abtasten::Abtastart;
use crate::werkzeug::{ABSTAND, MIT_BEZUGSPUNKT, ergebnisfunktionen};

/// Was in einem Argument stehen soll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Argumentart {
    /// Ein Zahlenwert (Formel).
    Zahl,
    /// Ein Winkel im Bogenmaß.
    Winkel,
    /// Ein dimensionsloser Wert.
    Dimensionslos,
    /// Ein Verlauf über einer Laufgröße (`quantity w(x)`).
    Verlauf,
    /// Eine Stelle auf der Laufgröße (Wert mit der Einheit der Laufgröße).
    Stelle,
    /// Die Ordnung einer Ableitung, eine ganze Zahl.
    Ordnung,
    /// Ein Vergleich über einen Verlauf (`w > 0[m]`).
    Bedingung,
    /// Ein Werkzeug (`sketch S`).
    Werkzeug,
    /// Ein Punkt einer Skizze (`P` oder `S.P`).
    Skizzenpunkt,
}

impl Argumentart {
    /// Kurzer Name der Art für die Signatur (`w: Verlauf`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Zahl => t!("Zahl", "number"),
            Self::Winkel => t!("Winkel", "angle"),
            Self::Dimensionslos => t!("dimensionslos", "dimensionless"),
            Self::Verlauf => t!("Verlauf", "curve"),
            Self::Stelle => t!("Stelle", "position"),
            Self::Ordnung => t!("ganze Zahl", "integer"),
            Self::Bedingung => t!("Vergleich", "comparison"),
            Self::Werkzeug => t!("Skizze", "sketch"),
            Self::Skizzenpunkt => t!("Skizzenpunkt", "sketch point"),
        }
    }
}

/// Ein Argument einer Form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    /// Sein Name in der Signatur (`w`, `a`).
    pub name: &'static str,
    /// Was dort stehen soll.
    pub art: Argumentart,
    /// Ein kurzer Satz, was es bedeutet.
    pub beschreibung: &'static str,
}

/// Eine Form einer Funktion (`max(a, b)` und `max(w)` sind zwei Formen von `max`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    /// Die Argumente in ihrer Reihenfolge.
    pub argumente: Vec<Argument>,
    /// Was diese Form liefert, kurz.
    pub beschreibung: &'static str,
}

/// Die Signatur an der Schreibmarke: die Formen der Funktion, deren Klammer offen ist, die
/// passende Form und das Argument, in dem die Marke steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signaturhilfe {
    /// Die Funktion, wie sie im Text steht.
    pub funktion: String,
    /// Alle Formen der Funktion.
    pub formen: Vec<Form>,
    /// Die Form, die zur Zahl der Argumente bis zur Marke passt (Index in `formen`).
    pub form: usize,
    /// Das Argument an der Marke, ab 0.
    pub argument: usize,
}

impl Signaturhilfe {
    /// Die Signaturhilfe für `funktion` mit der Marke im Argument `argument` (ab 0);
    /// `None` für eine Funktion, die der Kern nicht kennt.
    #[must_use]
    pub fn neu(funktion: &str, argument: usize) -> Option<Self> {
        let formen = formen(funktion)?;
        let form = formen
            .iter()
            .position(|f| f.argumente.len() > argument)
            .unwrap_or(formen.len().saturating_sub(1));
        Some(Self {
            funktion: funktion.to_owned(),
            formen,
            form,
            argument,
        })
    }

    /// Die Arten, die das Argument an der Marke in den Formen haben kann, die so viele
    /// Argumente nehmen; ohne Doppelte, in der Reihenfolge der Formen.
    #[must_use]
    pub fn arten(&self) -> Vec<Argumentart> {
        let mut arten = Vec::new();
        for f in &self.formen {
            if let Some(a) = f.argumente.get(self.argument)
                && !arten.contains(&a.art)
            {
                arten.push(a.art);
            }
        }
        arten
    }
}

fn arg(name: &'static str, art: Argumentart, beschreibung: &'static str) -> Argument {
    Argument {
        name,
        art,
        beschreibung,
    }
}

fn form(beschreibung: &'static str, argumente: Vec<Argument>) -> Form {
    Form {
        argumente,
        beschreibung,
    }
}

/// Ob `name` eine eingebaute Funktion mit Signatur ist (die Rechenfunktionen und die
/// Ergebnisfunktionen der Werkzeuge).
#[must_use]
pub fn ist_funktion(name: &str) -> bool {
    FUNKTIONEN.contains(&name)
        || name == ABSTAND
        || ergebnisfunktionen().any(|f| f == name)
        || Abtastart::aus_name(name).is_some()
}

/// Die Formen einer eingebauten Funktion; `None` für einen unbekannten Namen.
#[must_use]
#[expect(clippy::too_many_lines, reason = "eine Liste je Funktion")]
pub fn formen(name: &str) -> Option<Vec<Form>> {
    use Argumentart as A;
    let verlauf = || {
        arg(
            "w",
            A::Verlauf,
            t!(
                "ein Verlauf über der Laufgröße, etwa w aus quantity w(x)",
                "a curve over the domain, e.g. w from quantity w(x)"
            ),
        )
    };
    Some(match name {
        "sin" | "cos" | "tan" => vec![form(
            t!("Winkelfunktion", "trigonometric function"),
            vec![arg(
                "phi",
                A::Winkel,
                t!("Winkel im Bogenmaß", "angle in radians"),
            )],
        )],
        "asin" | "acos" | "atan" => vec![form(
            t!(
                "Umkehrung der Winkelfunktion, Ergebnis im Bogenmaß",
                "inverse trigonometric function, result in radians"
            ),
            vec![arg(
                "x",
                A::Dimensionslos,
                t!("dimensionsloser Wert", "dimensionless value"),
            )],
        )],
        "exp" => vec![form(
            t!("e hoch x", "e to the power of x"),
            vec![arg(
                "x",
                A::Dimensionslos,
                t!("Exponent, dimensionslos", "exponent, dimensionless"),
            )],
        )],
        "ln" => vec![form(
            t!("natürlicher Logarithmus", "natural logarithm"),
            vec![arg(
                "x",
                A::Dimensionslos,
                t!(
                    "positiver dimensionsloser Wert",
                    "positive dimensionless value"
                ),
            )],
        )],
        "sqrt" => vec![form(
            t!("Quadratwurzel", "square root"),
            vec![arg(
                "x",
                A::Zahl,
                t!(
                    "Wert, dessen Wurzel gezogen wird",
                    "value to take the root of"
                ),
            )],
        )],
        "abs" => vec![form(
            t!("Betrag", "absolute value"),
            vec![arg(
                "x",
                A::Zahl,
                t!(
                    "Wert oder Verlauf, dessen Betrag gebildet wird",
                    "value or curve to take the absolute value of"
                ),
            )],
        )],
        "max" | "min" => {
            let groesser = name == "max";
            vec![
                form(
                    if groesser {
                        t!("der größere der beiden Werte", "the larger of both values")
                    } else {
                        t!(
                            "der kleinere der beiden Werte",
                            "the smaller of both values"
                        )
                    },
                    vec![
                        arg("a", A::Zahl, t!("erster Wert", "first value")),
                        arg("b", A::Zahl, t!("zweiter Wert", "second value")),
                    ],
                ),
                form(
                    if groesser {
                        t!(
                            "größter Wert eines Verlaufs über die ganze Laufgröße",
                            "largest value of a curve over the whole domain"
                        )
                    } else {
                        t!(
                            "kleinster Wert eines Verlaufs über die ganze Laufgröße",
                            "smallest value of a curve over the whole domain"
                        )
                    },
                    vec![verlauf()],
                ),
            ]
        }
        "argmax" | "argmin" => vec![form(
            if name == "argmax" {
                t!(
                    "Stelle, an der der Verlauf am größten ist",
                    "position where the curve is largest"
                )
            } else {
                t!(
                    "Stelle, an der der Verlauf am kleinsten ist",
                    "position where the curve is smallest"
                )
            },
            vec![verlauf()],
        )],
        "der" => vec![
            form(
                t!(
                    "Ableitung nach der Laufgröße; der(w)(a) an einer Stelle",
                    "derivative with respect to the domain; der(w)(a) at one position"
                ),
                vec![verlauf()],
            ),
            form(
                t!(
                    "n-te Ableitung nach der Laufgröße",
                    "n-th derivative with respect to the domain"
                ),
                vec![
                    verlauf(),
                    arg(
                        "n",
                        A::Ordnung,
                        t!(
                            "Ordnung der Ableitung, 1 bis 9",
                            "order of the derivative, 1 to 9"
                        ),
                    ),
                ],
            ),
        ],
        "integral" => {
            let q = || {
                arg(
                    "q",
                    A::Verlauf,
                    t!(
                        "der Verlauf (oder eine Formel mit Verläufen), der integriert wird",
                        "the curve (or a formula of curves) to integrate"
                    ),
                )
            };
            vec![
                form(
                    t!(
                        "Integral über die ganze Laufgröße",
                        "integral over the whole domain"
                    ),
                    vec![q()],
                ),
                form(
                    t!(
                        "Integral von a bis b; mit b = Laufgröße ein laufendes Integral",
                        "integral from a to b; with b = domain a running integral"
                    ),
                    vec![
                        q(),
                        arg("a", A::Stelle, t!("untere Grenze", "lower limit")),
                        arg(
                            "b",
                            A::Stelle,
                            t!(
                                "obere Grenze; die Laufgröße selbst für ein laufendes Integral",
                                "upper limit; the domain itself for a running integral"
                            ),
                        ),
                    ],
                ),
            ]
        }
        "first" => vec![form(
            t!(
                "erste Stelle, an der die Bedingung gilt",
                "first position where the condition holds"
            ),
            vec![arg(
                "bedingung",
                A::Bedingung,
                t!(
                    "Vergleich mit einem Verlauf, etwa w > 0[m]",
                    "comparison with a curve, e.g. w > 0[m]"
                ),
            )],
        )],
        "jump" => vec![form(
            t!(
                "Sprung des Verlaufs an einer Stelle (Einzellast)",
                "step of the curve at one position (point load)"
            ),
            vec![
                arg(
                    "w",
                    A::Verlauf,
                    t!(
                        "der Verlauf, der dort springt",
                        "the curve that steps there"
                    ),
                ),
                arg(
                    "a",
                    A::Stelle,
                    t!("innere Stelle des Sprungs", "inner position of the step"),
                ),
            ],
        )],
        ABSTAND => {
            let punkt = |name, beschreibung| arg(name, A::Skizzenpunkt, beschreibung);
            vec![form(
                t!(
                    "Abstand zweier Punkte einer Skizze",
                    "distance between two points of a sketch"
                ),
                vec![
                    punkt("S.A", t!("erster Punkt, S.A", "first point, S.A")),
                    punkt("S.B", t!("zweiter Punkt, S.B", "second point, S.B")),
                ],
            )]
        }
        _ if Abtastart::aus_name(name).is_some() => {
            let art = Abtastart::aus_name(name)?;
            let skizze = || arg("S", A::Werkzeug, t!("die Skizze", "the sketch"));
            if art == Abtastart::Ray {
                return Some(vec![form(
                    abtasttext(art),
                    vec![
                        skizze(),
                        arg(
                            "P",
                            A::Skizzenpunkt,
                            t!("Mittelpunkt der Strahlen", "origin of the rays"),
                        ),
                        arg(
                            "phi",
                            A::Zahl,
                            t!(
                                "der Winkel: eine Zahl oder eine Laufgröße",
                                "the angle: a number or a domain"
                            ),
                        ),
                    ],
                )]);
            }
            if art.ist_weg() {
                let weg = || {
                    arg(
                        "S.Weg",
                        A::Werkzeug,
                        t!("ein Weg der Skizze, S.Weg", "a path of the sketch, S.path"),
                    )
                };
                if !art.hat_stelle() {
                    return Some(vec![form(abtasttext(art), vec![weg()])]);
                }
                return Some(vec![form(
                    abtasttext(art),
                    vec![
                        weg(),
                        arg(
                            "s",
                            A::Zahl,
                            t!(
                                "die Bogenlänge ab dem ersten Punkt: eine Zahl oder eine Laufgröße",
                                "the arc length from the first point: a number or a domain"
                            ),
                        ),
                    ],
                )]);
            }
            if !art.hat_stelle() {
                return Some(vec![form(abtasttext(art), vec![skizze()])]);
            }
            let stelle = || {
                arg(
                    "x",
                    A::Zahl,
                    t!(
                        "die Stelle: eine Zahl oder eine Laufgröße",
                        "the place: a number or a domain"
                    ),
                )
            };
            vec![
                form(abtasttext(art), vec![skizze(), stelle()]),
                form(
                    t!(
                        "wie oben, die Stelle zählt ab einem Punkt der Skizze",
                        "as above, the place is counted from a point of the sketch"
                    ),
                    vec![
                        skizze(),
                        stelle(),
                        arg(
                            "P",
                            A::Skizzenpunkt,
                            t!("Bezugspunkt der Skizze", "reference point of the sketch"),
                        ),
                    ],
                ),
            ]
        }
        _ if ergebnisfunktionen().any(|f| f == name) => {
            let skizze = || arg("S", A::Werkzeug, t!("die Skizze", "the sketch"));
            let mut formen = vec![form(ergebnistext(name), vec![skizze()])];
            if MIT_BEZUGSPUNKT.contains(&name) {
                formen.push(form(
                    t!(
                        "wie oben, bezogen auf einen Punkt der Skizze statt auf den Schwerpunkt",
                        "as above, about a point of the sketch instead of the centroid"
                    ),
                    vec![
                        skizze(),
                        arg(
                            "P",
                            A::Skizzenpunkt,
                            t!("Bezugspunkt der Skizze", "reference point of the sketch"),
                        ),
                    ],
                ));
            }
            formen
        }
        _ => return None,
    })
}

/// Was eine Abtastfunktion der Skizze liefert.
fn abtasttext(art: Abtastart) -> &'static str {
    match art {
        Abtastart::Top => t!(
            "oberste Kante der Fläche an der Stelle",
            "topmost edge of the area at the place"
        ),
        Abtastart::Bottom => t!(
            "unterste Kante der Fläche an der Stelle",
            "lowest edge of the area at the place"
        ),
        Abtastart::CutY => t!(
            "Länge des senkrechten Schnitts durch die Fläche bei x",
            "length of the vertical cut through the area at x"
        ),
        Abtastart::CutX => t!(
            "Länge des waagerechten Schnitts durch die Fläche bei y",
            "length of the horizontal cut through the area at y"
        ),
        Abtastart::MinX => t!("kleinstes x der Konturen", "smallest x of the contours"),
        Abtastart::MaxX => t!("größtes x der Konturen", "largest x of the contours"),
        Abtastart::MinY => t!("kleinstes y der Konturen", "smallest y of the contours"),
        Abtastart::MaxY => t!("größtes y der Konturen", "largest y of the contours"),
        Abtastart::RevolveArea => t!(
            "Fläche des Drehkörpers um die x-Achse, geschnitten bei x",
            "area of the body of revolution about the x axis, cut at x"
        ),
        Abtastart::RevolveInertia => t!(
            "axiales Flächenmoment des Drehkörper-Schnitts bei x",
            "second moment of area of the revolved cut at x"
        ),
        Abtastart::RevolvePolar => t!(
            "polares Flächenmoment des Drehkörper-Schnitts bei x",
            "polar moment of area of the revolved cut at x"
        ),
        Abtastart::Ray => t!(
            "Abstand vom Punkt zur äußersten Kontur unter dem Winkel (gegen den Uhrzeiger ab der x-Achse)",
            "distance from the point to the outermost contour at the angle (counter-clockwise from the x axis)"
        ),
        Abtastart::RevolveVolume => t!(
            "Volumen des Drehkörpers um die x-Achse",
            "volume of the body of revolution about the x axis"
        ),
        Abtastart::Length => t!("Länge des Wegs", "length of the path"),
        Abtastart::XAt => t!("Lage x bei der Bogenlänge s", "position x at arc length s"),
        Abtastart::YAt => t!("Lage y bei der Bogenlänge s", "position y at arc length s"),
        Abtastart::AngleAt => t!(
            "Richtung der Tangente bei der Bogenlänge s (gegen den Uhrzeiger ab der x-Achse, stetig fortgesetzt)",
            "direction of the tangent at arc length s (counter-clockwise from the x axis, continuous)"
        ),
        Abtastart::CurvatureAt => t!(
            "Krümmung bei der Bogenlänge s (0 auf Geraden, 1/r auf Bögen, links positiv)",
            "curvature at arc length s (0 on straight parts, 1/r on arcs, positive to the left)"
        ),
    }
}

/// Was eine Ergebnisfunktion einer Skizze mit einem Argument liefert.
fn ergebnistext(name: &str) -> &'static str {
    match name {
        "area" => t!(
            "Fläche der geschlossenen Konturen",
            "area of the closed contours"
        ),
        "perimeter" => t!("Umfang der Konturen", "perimeter of the contours"),
        "centroid_x" => t!(
            "Schwerpunkt der Fläche in x (nach rechts)",
            "centroid of the area in x (to the right)"
        ),
        "centroid_y" => t!(
            "Schwerpunkt der Fläche in y (nach oben)",
            "centroid of the area in y (upwards)"
        ),
        "inertia_x" => t!(
            "Flächenmoment 2. Grades um die x-Achse durch den Schwerpunkt",
            "second moment of area about the x axis through the centroid"
        ),
        "inertia_y" => t!(
            "Flächenmoment 2. Grades um die y-Achse durch den Schwerpunkt",
            "second moment of area about the y axis through the centroid"
        ),
        "inertia_xy" => t!(
            "Deviationsmoment im Schwerpunkt",
            "product of inertia at the centroid"
        ),
        "inertia_1" => t!(
            "größtes Hauptträgheitsmoment",
            "largest principal moment of area"
        ),
        "inertia_2" => t!(
            "kleinstes Hauptträgheitsmoment",
            "smallest principal moment of area"
        ),
        "section_modulus_x" => t!(
            "Widerstandsmoment um x, zur äußersten Faser",
            "section modulus about x, to the outermost fibre"
        ),
        "section_modulus_y" => t!(
            "Widerstandsmoment um y, zur äußersten Faser",
            "section modulus about y, to the outermost fibre"
        ),
        _ => t!("Ergebnis der Skizze", "result of the sketch"),
    }
}

/// Ein Satz zu einer Funktion (Kärtchen beim Überfahren, Liste der Vorschläge): ihre Formen
/// mit dem, was sie liefern. `None` für einen unbekannten Namen.
#[must_use]
pub fn funktionstext(name: &str) -> Option<String> {
    let formen = formen(name)?;
    Some(
        formen
            .iter()
            .map(|f| format!("{}: {}", schreibweise(name, f), f.beschreibung))
            .collect::<Vec<_>>()
            .join("; "),
    )
}

/// `name(a, b)` für eine Form.
#[must_use]
pub fn schreibweise(name: &str, form: &Form) -> String {
    let argumente: Vec<&str> = form.argumente.iter().map(|a| a.name).collect();
    format!("{name}({})", argumente.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jede_funktion_hat_formen() {
        for f in FUNKTIONEN
            .iter()
            .copied()
            .chain(ergebnisfunktionen())
            .chain(Abtastart::ALLE.map(Abtastart::name))
            .chain([ABSTAND])
        {
            let formen = formen(f).unwrap_or_else(|| panic!("{f} ohne Formen"));
            assert!(!formen.is_empty(), "{f}");
            assert!(formen.iter().all(|x| !x.argumente.is_empty()), "{f}");
        }
    }

    #[test]
    fn form_nach_zahl_der_argumente() {
        let h = Signaturhilfe::neu("der", 0).unwrap();
        assert_eq!((h.form, h.arten()), (0, vec![Argumentart::Verlauf]));
        let h = Signaturhilfe::neu("der", 1).unwrap();
        assert_eq!((h.form, h.arten()), (1, vec![Argumentart::Ordnung]));
        let h = Signaturhilfe::neu("max", 0).unwrap();
        assert_eq!(h.arten(), [Argumentart::Zahl, Argumentart::Verlauf]);
        // Zu viele Argumente: die letzte Form, keine Art.
        let h = Signaturhilfe::neu("sin", 3).unwrap();
        assert_eq!((h.form, h.arten()), (0, vec![]));
        assert!(Signaturhilfe::neu("unbekannt", 0).is_none());
    }
}
