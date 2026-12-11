//! Kurzreferenz des Textformats neben dem Code und das Gerüst für eine leere Datei. Jeder
//! Eintrag lässt sich an der Schreibmarke einfügen.

use leptos::prelude::*;
use wirknetz_sprache::Text;

/// Gerüst einer neuen Modelldatei: kommentiert, rechnet sofort.
pub(crate) const GERUEST: Text = Text {
    de: "\
# Modell: was es beschreibt, welche Annahmen gelten.

# Größen: quantity <Zeichen> [<Einheit>] <Art> <Bereich> \"<Beschreibung>\"
# Art: demand (Vorgabe), design (Entwurf), uncertain; ohne Art folgt sie aus dem Modell.
quantity F        [N]    demand             \"Last\"
quantity d        [m]    design 0.001..0.1  \"Durchmesser\"
quantity A        [m^2]                     \"Querschnittsfläche\"
quantity sig      [Pa]                      \"Spannung\"
quantity sig_zul  [Pa]                      \"Zulässige Spannung\"

# Blöcke: block <Name>: <Gleichung>; eine Ungleichung ist ein Nachweis.
block Querschnitt:       A = pi*d^2/4
block Spannung:          sig = F/A
block Nachweis Spannung: sig <= sig_zul

# Punkte: benannte Arbeitspunkte, Startwerte und Bezug für Fragen.
point Beispiel: F = 1000[N], d = 0.01[m], sig_zul = 200e6[Pa]
",
    en: "\
# Model: what it describes, which assumptions hold.

# Quantities: quantity <symbol> [<unit>] <kind> <range> \"<description>\"
# Kind: demand (requirement), design (free to choose), uncertain; without a kind the model decides.
quantity F        [N]    demand             \"Load\"
quantity d        [m]    design 0.001..0.1  \"Diameter\"
quantity A        [m^2]                     \"Cross-section area\"
quantity sig      [Pa]                      \"Stress\"
quantity sig_zul  [Pa]                      \"Allowable stress\"

# Blocks: block <name>: <equation>; an inequality is a check.
block Cross section:  A = pi*d^2/4
block Stress:         sig = F/A
block Check stress:   sig <= sig_zul

# Points: named working points, start values and reference for questions.
point Example: F = 1000[N], d = 0.01[m], sig_zul = 200e6[Pa]
",
};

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
                text: "quantity x [m] \"Beschreibung\"",
            },
            Eintrag {
                titel: zwei!("Vorgabe", "Requirement"),
                satz: zwei!(
                    "demand: liegt fest (Last, Bauraum); in Fragen meist bekannt.",
                    "demand: fixed (load, installation space); usually known in questions."
                ),
                text: "quantity F [N] demand \"Last\"",
            },
            Eintrag {
                titel: zwei!("Entwurfsgröße mit Bereich", "Design quantity with range"),
                satz: zwei!(
                    "design: darf der Entwurf verstellen; von..bis begrenzt Schieber und Suche.",
                    "design: the design may adjust it; from..to limits slider and search."
                ),
                text: "quantity d [m] design 0.001..0.1 \"Durchmesser\"",
            },
            Eintrag {
                titel: zwei!("Ganze Zahl", "Integer"),
                satz: zwei!(
                    "integer nach dem Bereich: nur ganze Werte (Zahl der Räder, Zähne).",
                    "integer after the range: whole values only (number of gears, teeth)."
                ),
                text: "quantity n [1] design 1..8 integer \"Anzahl\"",
            },
            Eintrag {
                titel: zwei!("Unsichere Größe", "Uncertain quantity"),
                satz: zwei!(
                    "uncertain: streut (Reibwert, Werkstoffkennwert).",
                    "uncertain: scatters (friction coefficient, material property)."
                ),
                text: "quantity mu [1] uncertain 0.1..0.2 \"Reibwert\"",
            },
        ],
    ),
    (
        zwei!("Verläufe über Ort und Zeit", "Curves over space and time"),
        &[
            Eintrag {
                titel: zwei!("Laufgröße", "Domain"),
                satz: zwei!(
                    "Ort oder Zeit, über die Verläufe laufen; Grenzen dürfen Größen sein.",
                    "Space or time that curves run over; bounds may be quantities."
                ),
                text: "domain x [m] 0..L \"Ort längs des Balkens\"",
            },
            Eintrag {
                titel: zwei!("Verlauf", "Curve"),
                satz: zwei!(
                    "Eine Größe über der Laufgröße: ein Block mit ihr gilt an jeder Stelle.",
                    "A quantity over the domain: a block with it holds at every point."
                ),
                text: "quantity w(x) [m] \"Durchbiegung\"",
            },
            Eintrag {
                titel: zwei!("Ableitung", "Derivative"),
                satz: zwei!(
                    "der(w) und der(w, 2) nach der Laufgröße; die Einheit teilt sich durch ihre.",
                    "der(w) and der(w, 2) with respect to the domain; the unit is divided by its unit."
                ),
                text: "block Biegelinie: der(w) = phi",
            },
            Eintrag {
                titel: zwei!("Randbedingung", "Boundary condition"),
                satz: zwei!(
                    "Der Verlauf an einer Stelle ist eine Zahl: w(0), der(w)(L).",
                    "The curve at one point is a number: w(0), der(w)(L)."
                ),
                text: "block Lager: w(L) = 0[m]",
            },
            Eintrag {
                titel: zwei!("Kennwerte", "Characteristics"),
                satz: zwei!(
                    "max, min, argmax, argmin, integral(q), integral(q, a, b), first(w > 0[m]), jump(V, a).",
                    "max, min, argmax, argmin, integral(q), integral(q, a, b), first(w > 0[m]), jump(V, a)."
                ),
                text: "block Größte Durchbiegung: f = max(abs(w))",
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
                text: "block Ahnung: depends a, b",
            },
            Eintrag {
                titel: zwei!("Waage", "Balance"),
                satz: zwei!(
                    "Richtung ohne Zahl: Größen links und rechts vom | bewegen sich gleich, auf derselben Seite gegenläufig.",
                    "Direction without numbers: quantities left and right of | move alike, on the same side oppositely."
                ),
                text: "block Moment: balance M | F, L",
            },
            Eintrag {
                titel: zwei!("Stärke", "Scaling"),
                satz: zwei!(
                    "Potenzgesetz um den Bezugspunkt der Frage: y wächst mit x hoch Exponent.",
                    "Power law around the question's reference point: y grows with x to the exponent."
                ),
                text: "block Masse: scaling m * Q^0.75",
            },
        ],
    ),
    (
        zwei!("Tabellen und Fälle", "Tables and cases"),
        &[
            Eintrag {
                titel: zwei!("Stufen", "Steps"),
                satz: zwei!(
                    "Treppe: der Wert gilt bis zur genannten Grenze der Größe nach over.",
                    "Staircase: the value holds up to the given limit of the quantity after over."
                ),
                text: "steps Faktor: f over q\n  upto 100: 3.2\n  upto 200: 1.7\n  upto 500: 0.7",
            },
            Eintrag {
                titel: zwei!("Kennlinie", "Curve"),
                satz: zwei!(
                    "Stützstellen, dazwischen linear.",
                    "Support points, linear in between."
                ),
                text: "curve Feder: F over s\n  0:    0\n  0.01: 120\n  0.02: 300",
            },
            Eintrag {
                titel: zwei!("Fälle", "Cases"),
                satz: zwei!(
                    "Je Bedingung eine eigene Gleichung; else gilt, wenn keine passt.",
                    "One equation per condition; else holds when none fits."
                ),
                text: "cases Anschlag:\n  if x < 1: y = 0\n  else: y = 10",
            },
            Eintrag {
                titel: zwei!("Katalog", "Catalog"),
                satz: zwei!(
                    "Diskrete Wahl: je Zeile ein Satz Werte; die Frage wählt eine Zeile.",
                    "Discrete pick: one set of values per row; the question picks a row."
                ),
                text: "catalog Werkstoff: sig_y, preis\n  S235: 235e6, 1.0\n  S355: 355e6, 1.15",
            },
        ],
    ),
    (
        zwei!("Bausteine", "Components"),
        &[
            Eintrag {
                titel: zwei!("Baustein", "Component"),
                satz: zwei!(
                    "Wiederverwendbare Einheit mit eigenen Größen und Blöcken, endet mit end.",
                    "Reusable unit with its own quantities and blocks, ends with end."
                ),
                text: "component Stufe\n    quantity T [N*m] \"Drehmoment\"\n    block Moment: T = F*r\nend",
            },
            Eintrag {
                titel: zwei!("Teil", "Part"),
                satz: zwei!(
                    "Verwendung eines Bausteins; in Klammern innen = außen gleichgesetzt.",
                    "Use of a component; in brackets inner = outer are equated."
                ),
                text: "part s1: Stufe (T = T_an)",
            },
            Eintrag {
                titel: zwei!("Andere Datei nutzen", "Use another file"),
                satz: zwei!(
                    "Bausteine aus einer Bibliotheksdatei des Ordners.",
                    "Components from a library file of the folder."
                ),
                text: "use \"bibliothek/stufe.wn\"",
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
                text: "point Beispiel: F = 1000[N], d = 0.01[m]",
            },
            Eintrag {
                titel: zwei!("Datenreihe", "Data series"),
                satz: zwei!(
                    "Messwerte für den Abgleich, je Zeile ein Messpunkt.",
                    "Measurements for the fit, one measuring point per row."
                ),
                text: "data Versuch: F, s\nrow Versuch: 100, 0.002\nrow Versuch: 200, 0.0041",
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
