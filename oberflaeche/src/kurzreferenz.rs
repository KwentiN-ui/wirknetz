//! Kurzreferenz des Textformats neben dem Code und das Gerüst für eine leere Datei. Jeder
//! Eintrag lässt sich an der Schreibmarke einfügen.

use leptos::prelude::*;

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
    titel: &'static str,
    satz: &'static str,
    text: &'static str,
}

/// Abschnitte der Kurzreferenz.
const ABSCHNITTE: &[(&str, &[Eintrag])] = &[
    (
        "Größen",
        &[
            Eintrag {
                titel: "Größe",
                satz: "Zeichen, Einheit in eckigen Klammern, Beschreibung in Anführungszeichen.",
                text: "groesse x [m] \"Beschreibung\"",
            },
            Eintrag {
                titel: "Vorgabe",
                satz: "abzudecken: liegt fest (Last, Bauraum); in Fragen meist bekannt.",
                text: "groesse F [N] abzudecken \"Last\"",
            },
            Eintrag {
                titel: "Entwurfsgröße mit Bereich",
                satz: "waehlbar: darf der Entwurf verstellen; von..bis begrenzt Schieber und Suche.",
                text: "groesse d [m] waehlbar 0.001..0.1 \"Durchmesser\"",
            },
            Eintrag {
                titel: "Ganze Zahl",
                satz: "ganz nach dem Bereich: nur ganze Werte (Zahl der Räder, Zähne).",
                text: "groesse n [1] waehlbar 1..8 ganz \"Anzahl\"",
            },
            Eintrag {
                titel: "Unsichere Größe",
                satz: "unsicher: streut (Reibwert, Werkstoffkennwert).",
                text: "groesse mu [1] unsicher 0.1..0.2 \"Reibwert\"",
            },
        ],
    ),
    (
        "Blöcke",
        &[
            Eintrag {
                titel: "Gleichung",
                satz: "Ungerichtet: jede Größe kann gesucht oder bekannt sein. + - * / ^, sqrt, sin, cos, tan, exp, ln, abs, min, max, pi.",
                text: "block Spannung: sig = F/A",
            },
            Eintrag {
                titel: "Zahl mit Einheit",
                satz: "Formeln werden auf ihre Dimension geprüft; eine Konstante trägt ihre Einheit in eckigen Klammern.",
                text: "block Gewicht: G = m*9.81[m/s^2]",
            },
            Eintrag {
                titel: "Nachweis",
                satz: "Eine Ungleichung (<= oder >=) ist ein Nachweis; die Antwort zeigt seine Auslastung.",
                text: "block Nachweis Spannung: sig <= sig_zul",
            },
            Eintrag {
                titel: "Abhängigkeit",
                satz: "Frühe Auslegung: nur dass die Größen zusammenhängen, ohne Formel.",
                text: "block Ahnung: abhaengig a, b",
            },
            Eintrag {
                titel: "Waage",
                satz: "Richtung ohne Zahl: Größen links und rechts vom | bewegen sich gleich, auf derselben Seite gegenläufig.",
                text: "block Moment: waage M | F, L",
            },
            Eintrag {
                titel: "Stärke",
                satz: "Potenzgesetz um den Bezugspunkt der Frage: y wächst mit x hoch Exponent.",
                text: "block Masse: staerke m * Q^0.75",
            },
        ],
    ),
    (
        "Tabellen und Fälle",
        &[
            Eintrag {
                titel: "Stufen",
                satz: "Treppe: der Wert gilt bis zur genannten Grenze der Größe nach ueber.",
                text: "stufen Faktor: f ueber q\n  bis 100: 3.2\n  bis 200: 1.7\n  bis 500: 0.7",
            },
            Eintrag {
                titel: "Kennlinie",
                satz: "Stützstellen, dazwischen linear.",
                text: "kennlinie Feder: F ueber s\n  0:    0\n  0.01: 120\n  0.02: 300",
            },
            Eintrag {
                titel: "Fälle",
                satz: "Je Bedingung eine eigene Gleichung; sonst gilt, wenn keine passt.",
                text: "faelle Anschlag:\n  wenn x < 1: y = 0\n  sonst: y = 10",
            },
            Eintrag {
                titel: "Katalog",
                satz: "Diskrete Wahl: je Zeile ein Satz Werte; die Frage wählt eine Zeile.",
                text: "katalog Werkstoff: sig_y, preis\n  S235: 235e6, 1.0\n  S355: 355e6, 1.15",
            },
        ],
    ),
    (
        "Bausteine",
        &[
            Eintrag {
                titel: "Baustein",
                satz: "Wiederverwendbare Einheit mit eigenen Größen und Blöcken, endet mit ende.",
                text: "baustein Stufe\n    groesse T [N*m] \"Drehmoment\"\n    block Moment: T = F*r\nende",
            },
            Eintrag {
                titel: "Teil",
                satz: "Verwendung eines Bausteins; in Klammern innen = außen gleichgesetzt.",
                text: "teil s1: Stufe (T = T_an)",
            },
            Eintrag {
                titel: "Andere Datei nutzen",
                satz: "Bausteine aus einer Bibliotheksdatei des Ordners.",
                text: "nutze \"bibliothek/stufe.wn\"",
            },
        ],
    ),
    (
        "Punkte und Daten",
        &[
            Eintrag {
                titel: "Punkt",
                satz: "Benannter Arbeitspunkt: Startwerte und Bezug für Fragen.",
                text: "punkt Beispiel: F = 1000[N], d = 0.01[m]",
            },
            Eintrag {
                titel: "Datenreihe",
                satz: "Messwerte für den Abgleich, je Zeile ein Messpunkt.",
                text: "daten Versuch: F, s\nzeile Versuch: 100, 0.002\nzeile Versuch: 200, 0.0041",
            },
            Eintrag {
                titel: "Kommentar",
                satz: "Alles hinter # bis zum Zeilenende.",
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
                                <b>{e.titel}</b>
                                <button type="button" class="ref-einfuegen" title="an der Schreibmarke einfügen" on:click=move |_| einfuegen.run(text.to_owned())>"einfügen"</button>
                            </div>
                            <p>{e.satz}</p>
                            <pre>{text}</pre>
                        </li>
                    }
                })
                .collect_view();
            view! {
                <details open>
                    <summary>{*titel}</summary>
                    <ul>{liste}</ul>
                </details>
            }
        })
        .collect_view();
    view! {
        <aside class="kurzreferenz" aria-label="Kurzreferenz des Textformats">
            {abschnitte}
        </aside>
    }
}
