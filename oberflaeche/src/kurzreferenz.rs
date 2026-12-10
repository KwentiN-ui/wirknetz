//! Kurzreferenz des Textformats neben dem Code und das Gerüst für eine leere Datei. Jeder
//! Eintrag lässt sich an der Schreibmarke einfügen.

use leptos::prelude::*;
use wirknetz_sprache::Text;

/// Gerüst einer neuen Modelldatei: kommentiert, rechnet sofort.
pub(crate) const GERUEST: &str = "\
# Modell: was es beschreibt, welche Annahmen gelten.

# Größen: groesse <Zeichen> [<Einheit>] <Art> <Bereich> \"<Beschreibung>\"
# Art: abzudecken (Vorgabe), waehlbar (Entwurf), unsicher; ohne Art folgt sie aus dem Modell.
groesse F       [N]   abzudecken          \"Last\"
groesse d       [m]   waehlbar 0.001..0.1 \"Durchmesser\"
groesse A       [m^2]                     \"Querschnittsfläche\"
groesse sig     [Pa]                      \"Spannung\"
groesse sig_zul [Pa]                      \"Zulässige Spannung\"

# Blöcke: block <Name>: <Gleichung>; eine Ungleichung ist ein Nachweis.
block Querschnitt:       A = pi*d^2/4
block Spannung:          sig = F/A
block Nachweis Spannung: sig <= sig_zul

# Punkte: benannte Arbeitspunkte, Startwerte und Bezug für Fragen.
punkt Beispiel: F = 1000[N], d = 0.01[m], sig_zul = 200e6[Pa]
";

/// Ein Eintrag der Kurzreferenz: Überschrift, Erklärung und Text zum Einfügen.
struct Eintrag {
    titel: Text,
    satz: Text,
    text: &'static str,
}

/// Fester Text in beiden Sprachen.
macro_rules! zwei {
    ($de:expr, $en:expr $(,)?) => {
        Text { de: $de, en: $en }
    };
}

/// Abschnitte der Kurzreferenz.
const ABSCHNITTE: &[(Text, &[Eintrag])] = &[
    (
        zwei!("Größen", "Quantities"),
        &[
            Eintrag {
                titel: zwei!("Größe", "Quantity"),
                satz: zwei!(
                    "Zeichen, Einheit in eckigen Klammern, Beschreibung in Anführungszeichen.",
                    "Symbol, unit in square brackets, description in quotes."
                ),
                text: "groesse x [m] \"Beschreibung\"",
            },
            Eintrag {
                titel: zwei!("Vorgabe", "Requirement"),
                satz: zwei!(
                    "abzudecken: liegt fest (Last, Bauraum); in Fragen meist bekannt.",
                    "demand: fixed (load, installation space); usually known in questions."
                ),
                text: "groesse F [N] abzudecken \"Last\"",
            },
            Eintrag {
                titel: zwei!("Entwurfsgröße mit Bereich", "Design quantity with range"),
                satz: zwei!(
                    "waehlbar: darf der Entwurf verstellen; von..bis begrenzt Schieber und Suche.",
                    "design: the design may adjust it; from..to limits slider and search."
                ),
                text: "groesse d [m] waehlbar 0.001..0.1 \"Durchmesser\"",
            },
            Eintrag {
                titel: zwei!("Ganze Zahl", "Integer"),
                satz: zwei!(
                    "ganz nach dem Bereich: nur ganze Werte (Zahl der Räder, Zähne).",
                    "integer after the range: whole values only (number of gears, teeth)."
                ),
                text: "groesse n [1] waehlbar 1..8 ganz \"Anzahl\"",
            },
            Eintrag {
                titel: zwei!("Unsichere Größe", "Uncertain quantity"),
                satz: zwei!(
                    "unsicher: streut (Reibwert, Werkstoffkennwert).",
                    "uncertain: scatters (friction coefficient, material property)."
                ),
                text: "groesse mu [1] unsicher 0.1..0.2 \"Reibwert\"",
            },
        ],
    ),
    (
        zwei!("Blöcke", "Blocks"),
        &[
            Eintrag {
                titel: zwei!("Gleichung", "Equation"),
                satz: zwei!(
                    "Ungerichtet: jede Größe kann gesucht oder bekannt sein. + - * / ^, sqrt, sin, cos, tan, exp, ln, abs, min, max, pi.",
                    "Undirected: every quantity can be sought or known. + - * / ^, sqrt, sin, cos, tan, exp, ln, abs, min, max, pi."
                ),
                text: "block Spannung: sig = F/A",
            },
            Eintrag {
                titel: zwei!("Zahl mit Einheit", "Number with unit"),
                satz: zwei!(
                    "Formeln werden auf ihre Dimension geprüft; eine Konstante trägt ihre Einheit in eckigen Klammern.",
                    "Formulas are checked for their dimension; a constant carries its unit in square brackets."
                ),
                text: "block Gewicht: G = m*9.81[m/s^2]",
            },
            Eintrag {
                titel: zwei!("Nachweis", "Check"),
                satz: zwei!(
                    "Eine Ungleichung (<= oder >=) ist ein Nachweis; die Antwort zeigt seine Auslastung.",
                    "An inequality (<= or >=) is a check; the answer shows its utilisation."
                ),
                text: "block Nachweis Spannung: sig <= sig_zul",
            },
            Eintrag {
                titel: zwei!("Abhängigkeit", "Dependency"),
                satz: zwei!(
                    "Frühe Auslegung: nur dass die Größen zusammenhängen, ohne Formel.",
                    "Early design: only that the quantities are related, without a formula."
                ),
                text: "block Ahnung: abhaengig a, b",
            },
            Eintrag {
                titel: zwei!("Waage", "Balance"),
                satz: zwei!(
                    "Richtung ohne Zahl: Größen links und rechts vom | bewegen sich gleich, auf derselben Seite gegenläufig.",
                    "Direction without numbers: quantities left and right of | move alike, on the same side oppositely."
                ),
                text: "block Moment: waage M | F, L",
            },
            Eintrag {
                titel: zwei!("Stärke", "Scaling"),
                satz: zwei!(
                    "Potenzgesetz um den Bezugspunkt der Frage: y wächst mit x hoch Exponent.",
                    "Power law around the question's reference point: y grows with x to the exponent."
                ),
                text: "block Masse: staerke m * Q^0.75",
            },
        ],
    ),
    (
        zwei!("Tabellen und Fälle", "Tables and cases"),
        &[
            Eintrag {
                titel: zwei!("Stufen", "Steps"),
                satz: zwei!(
                    "Treppe: der Wert gilt bis zur genannten Grenze der Größe nach ueber.",
                    "Staircase: the value holds up to the given limit of the quantity after over."
                ),
                text: "stufen Faktor: f ueber q\n  bis 100: 3.2\n  bis 200: 1.7\n  bis 500: 0.7",
            },
            Eintrag {
                titel: zwei!("Kennlinie", "Curve"),
                satz: zwei!(
                    "Stützstellen, dazwischen linear.",
                    "Support points, linear in between."
                ),
                text: "kennlinie Feder: F ueber s\n  0:    0\n  0.01: 120\n  0.02: 300",
            },
            Eintrag {
                titel: zwei!("Fälle", "Cases"),
                satz: zwei!(
                    "Je Bedingung eine eigene Gleichung; sonst gilt, wenn keine passt.",
                    "One equation per condition; else holds when none fits."
                ),
                text: "faelle Anschlag:\n  wenn x < 1: y = 0\n  sonst: y = 10",
            },
            Eintrag {
                titel: zwei!("Katalog", "Catalog"),
                satz: zwei!(
                    "Diskrete Wahl: je Zeile ein Satz Werte; die Frage wählt eine Zeile.",
                    "Discrete pick: one set of values per row; the question picks a row."
                ),
                text: "katalog Werkstoff: sig_y, preis\n  S235: 235e6, 1.0\n  S355: 355e6, 1.15",
            },
        ],
    ),
    (
        zwei!("Bausteine", "Components"),
        &[
            Eintrag {
                titel: zwei!("Baustein", "Component"),
                satz: zwei!(
                    "Wiederverwendbare Einheit mit eigenen Größen und Blöcken, endet mit ende.",
                    "Reusable unit with its own quantities and blocks, ends with end."
                ),
                text: "baustein Stufe\n    groesse T [N*m] \"Drehmoment\"\n    block Moment: T = F*r\nende",
            },
            Eintrag {
                titel: zwei!("Teil", "Part"),
                satz: zwei!(
                    "Verwendung eines Bausteins; in Klammern innen = außen gleichgesetzt.",
                    "Use of a component; in brackets inner = outer are equated."
                ),
                text: "teil s1: Stufe (T = T_an)",
            },
            Eintrag {
                titel: zwei!("Andere Datei nutzen", "Use another file"),
                satz: zwei!(
                    "Bausteine aus einer Bibliotheksdatei des Ordners.",
                    "Components from a library file of the folder."
                ),
                text: "nutze \"bibliothek/stufe.wn\"",
            },
        ],
    ),
    (
        zwei!("Punkte und Daten", "Points and data"),
        &[
            Eintrag {
                titel: zwei!("Punkt", "Point"),
                satz: zwei!(
                    "Benannter Arbeitspunkt: Startwerte und Bezug für Fragen.",
                    "Named working point: start values and reference for questions."
                ),
                text: "punkt Beispiel: F = 1000[N], d = 0.01[m]",
            },
            Eintrag {
                titel: zwei!("Datenreihe", "Data series"),
                satz: zwei!(
                    "Messwerte für den Abgleich, je Zeile ein Messpunkt.",
                    "Measurements for the fit, one measuring point per row."
                ),
                text: "daten Versuch: F, s\nzeile Versuch: 100, 0.002\nzeile Versuch: 200, 0.0041",
            },
            Eintrag {
                titel: zwei!("Kommentar", "Comment"),
                satz: zwei!(
                    "Alles hinter # bis zum Zeilenende.",
                    "Everything after # up to the end of the line."
                ),
                text: "# Annahme: ",
            },
        ],
    ),
];

/// Die Kurzreferenz; `einfuegen` setzt den Text eines Eintrags an die Schreibmarke.
#[component]
pub(crate) fn Kurzreferenz(einfuegen: Callback<String>) -> impl IntoView {
    let abschnitte = ABSCHNITTE
        .iter()
        .map(|(titel, eintraege)| {
            let liste = eintraege
                .iter()
                .map(|e| {
                    let text = e.text;
                    view! {
                        <li>
                            <div class="ref-kopf">
                                <b>{crate::sprache::text(e.titel)}</b>
                                <button type="button" class="ref-einfuegen" title=t!("an der Schreibmarke einfügen", "insert at the cursor") on:click=move |_| einfuegen.run(text.to_owned())>{t!("einfügen", "insert")}</button>
                            </div>
                            <p>{crate::sprache::text(e.satz)}</p>
                            <pre>{text}</pre>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <details open>
                    <summary>{crate::sprache::text(*titel)}</summary>
                    <ul>{liste}</ul>
                </details>
            }
        })
        .collect_view();
    view! {
        <aside class="kurzreferenz" aria-label=t!("Kurzreferenz des Textformats", "Quick reference of the text format")>
            {abschnitte}
        </aside>
    }
}
