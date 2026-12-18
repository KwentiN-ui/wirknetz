//! Kurzreferenz des Textformats und das Gerüst für eine leere Datei: die Inhalte, die die
//! App neben dem Code zeigt. Jeder Eintrag lässt sich an der Schreibmarke einfügen.

use wirknetz_sprache::Text;

/// Gerüst einer neuen Modelldatei: winzig, ohne Meldung, rechnet sofort; alles Weitere
/// steht in der Kurzreferenz.
pub const GERUEST: Text = Text {
    de: "\
# Spannung in einem Stab.
quantity F    [N]  \"Kraft\"
quantity A    [m^2] 0..  \"Querschnitt\"
quantity sig  [Pa]           \"Spannung\"

block Spannung: sig = F/A
block Nachweis: sig <= 200e6[Pa]

point Beispiel: F = 1000[N], A = 1e-4[m^2]
",
    en: "\
# Stress in a bar.
quantity F    [N]  \"Force\"
quantity A    [m^2] 0..  \"Cross section\"
quantity sig  [Pa]           \"Stress\"

block Stress: sig = F/A
block Check:  sig <= 200e6[Pa]

point Example: F = 1000[N], A = 1e-4[m^2]
",
};

/// Ein Eintrag der Kurzreferenz: Überschrift, Erklärung und Text zum Einfügen.
#[derive(Debug, Clone, Copy)]
pub struct Eintrag {
    /// Überschrift.
    pub titel: Text,
    /// Ein Satz dazu.
    pub satz: Text,
    /// Der Text, der an der Schreibmarke eingefügt wird.
    pub text: &'static str,
}

/// Fester Text in beiden Sprachen.
macro_rules! zwei {
    ($de:expr, $en:expr $(,)?) => {
        Text { de: $de, en: $en }
    };
}

/// Abschnitte der Kurzreferenz: Überschrift und Einträge.
pub const ABSCHNITTE: &[(Text, &[Eintrag])] = &[
    (
        zwei!("Größen", "Quantities"),
        &[
            Eintrag {
                titel: zwei!("Größe", "Quantity"),
                satz: zwei!(
                    "Zeichen, Einheit in eckigen Klammern, Beschreibung in Anführungszeichen.",
                    "Symbol, unit in square brackets, description in quotes."
                ),
                text: "quantity x [m] 0.. \"Beschreibung\"",
            },
            Eintrag {
                titel: zwei!("Bereich und Vorzeichen", "Range and sign"),
                satz: zwei!(
                    "Ohne Bereich ist eine Größe positiv. von..bis (Zahlen in der Einheit der Größe) setzt Unter- und Obergrenze; eine Untergrenze ≤ 0 erlaubt null und Vorzeichen.",
                    "Without a range a quantity is positive. from..to (numbers in the quantity's unit) sets lower and upper bound; a lower bound ≤ 0 allows zero and a sign."
                ),
                text: "quantity v0 [m/s] -50..50 \"Anfangsgeschwindigkeit\"",
            },
            Eintrag {
                titel: zwei!("Offene Grenze", "Open bound"),
                satz: zwei!(
                    "Eine Seite darf fehlen: 0.. heißt ab null, nach oben offen (Startwert 0 erlaubt); ..50 heißt bis 50, nach unten offen (mit Vorzeichen). Die Suche nach dem Besten braucht dann einen Suchbereich.",
                    "One side may be left out: 0.. means from zero, open upwards (start value 0 allowed); ..50 means up to 50, open downwards (with sign). The search for the best then needs a search range."
                ),
                text: "quantity v0 [m/s] 0.. \"Anfangsgeschwindigkeit\"",
            },
            Eintrag {
                titel: zwei!("Ganze Zahl", "Integer"),
                satz: zwei!(
                    "integer nach dem Bereich: nur ganze Werte (Zahl der Räder, Zähne).",
                    "integer after the range: whole values only (number of gears, teeth)."
                ),
                text: "quantity n [1] 1..8 integer \"Anzahl\"",
            },
            Eintrag {
                titel: zwei!("Werte aus einer Liste", "Values from a list"),
                satz: zwei!(
                    "from mit steigender Liste: nur diese Werte (Normreihe, Modul).",
                    "from with a rising list: only these values (standard series, module)."
                ),
                text: "quantity m [mm] from 1, 1.25, 1.5, 2 \"Modul\"",
            },
            Eintrag {
                titel: zwei!("Größe mit Formel", "Quantity with formula"),
                satz: zwei!(
                    "= Formel vor der Beschreibung: kurz für einen gleichnamigen Block A: A = …, auch rückwärts lösbar. Für Nachweise, Fälle oder Stufen einen Block schreiben.",
                    "= formula before the description: short for a block of the same name A: A = …, also solvable backwards. For checks, cases or steps write a block."
                ),
                text: "quantity A [m^2] 0.. = pi*d^2/4 \"Querschnitt\"",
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
                titel: zwei!("Ableitung an einer Stelle", "Derivative at one point"),
                satz: zwei!(
                    "der(w)(L): die Ableitung an der Stelle L, z. B. für ein Gelenk oder eine Einspannung.",
                    "der(w)(L): the derivative at position L, e.g. for a hinge or a clamped end."
                ),
                text: "block Einspannung Winkel: der(w)(0[m]) = 0",
            },
            Eintrag {
                titel: zwei!("Größter und kleinster Wert", "Largest and smallest value"),
                satz: zwei!(
                    "max(w), min(w) mit einem Verlauf: sein größter oder kleinster Wert im Bereich.",
                    "max(w), min(w) with one curve: its largest or smallest value in the domain."
                ),
                text: "block Größte Durchbiegung: f = max(abs(w))",
            },
            Eintrag {
                titel: zwei!("Stelle des Größten", "Position of the largest"),
                satz: zwei!(
                    "argmax(w), argmin(w): die Stelle, an der der Verlauf am größten oder kleinsten ist.",
                    "argmax(w), argmin(w): the position where the curve is largest or smallest."
                ),
                text: "block Ort des größten Moments: x_M = argmax(abs(M))",
            },
            Eintrag {
                titel: zwei!("Integral", "Integral"),
                satz: zwei!(
                    "integral(q): über den ganzen Bereich; die Einheit wird mit der der Laufgröße malgenommen.",
                    "integral(q): over the whole domain; the unit is multiplied by the domain's unit."
                ),
                text: "block Gesamtlast: Q = integral(q)",
            },
            Eintrag {
                titel: zwei!("Integral in Grenzen", "Integral between bounds"),
                satz: zwei!(
                    "integral(q, a, b): von a bis b; die Grenzen dürfen Größen sein.",
                    "integral(q, a, b): from a to b; the bounds may be quantities."
                ),
                text: "block Teillast: Q_1 = integral(q, 0[m], a)",
            },
            Eintrag {
                titel: zwei!("Laufendes Integral", "Running integral"),
                satz: zwei!(
                    "integral(q, 0, x) mit der Laufgröße als oberer Grenze ist wieder ein Verlauf.",
                    "integral(q, 0, x) with the domain as upper bound is a curve again."
                ),
                text: "block Querkraft aus Last: V = V_0 - integral(q, 0[m], x)",
            },
            Eintrag {
                titel: zwei!("Erste Stelle", "First position"),
                satz: zwei!(
                    "first(Bedingung): die erste Stelle, an der die Bedingung gilt (Anschlag, Grenze).",
                    "first(condition): the first position where the condition holds (stop, limit)."
                ),
                text: "block Anschlag: t_a = first(s >= s_max)",
            },
            Eintrag {
                titel: zwei!("Sprung", "Step"),
                satz: zwei!(
                    "jump(V, a): Sprung des Verlaufs an der Stelle a, z. B. unter einer Einzellast.",
                    "jump(V, a): step of the curve at position a, e.g. under a point load."
                ),
                text: "block Einzellast: jump(V, a) = -F",
            },
        ],
    ),
    (
        zwei!("Skizzen", "Sketches"),
        &[
            Eintrag {
                titel: zwei!("Skizze", "Sketch"),
                satz: zwei!(
                    "Ebene Geometrie mit Bedingungen, endet mit end: beliebige geometrische Beziehungen zwischen Größen des Modells (hier b und h). Die Zahlen hinter point sind nur die Zeichenlage.",
                    "Planar geometry with constraints, ends with end: any geometric relations between quantities of the model (here b and h). The numbers after point are only the drawn position."
                ),
                text: "sketch Profil [mm] \"Rechteck\"\n    point A  0,  0\n    point B 60,  0\n    point C 60, 40\n    point D  0, 40\n    line A B\n    line B C\n    line C D\n    line D A\n    horizontal A B\n    vertical   B C\n    horizontal C D\n    vertical   D A\n    distance A B = b\n    distance B C = h\nend",
            },
            Eintrag {
                titel: zwei!("Punkt", "Point"),
                satz: zwei!(
                    "point P x, y: x nach rechts, y nach oben, in der Einheit der Skizze.",
                    "point P x, y: x to the right, y upwards, in the sketch's unit."
                ),
                text: "    point P 10, 20",
            },
            Eintrag {
                titel: zwei!("Strecke", "Line"),
                satz: zwei!(
                    "line P Q: Strecke von P nach Q.",
                    "line P Q: line from P to Q."
                ),
                text: "    line P Q",
            },
            Eintrag {
                titel: zwei!("Bogen", "Arc"),
                satz: zwei!(
                    "arc M P Q: Bogen um M von P nach Q gegen den Uhrzeiger.",
                    "arc M P Q: arc around M from P to Q counter-clockwise."
                ),
                text: "    arc M P Q",
            },
            Eintrag {
                titel: zwei!("Kreis", "Circle"),
                satz: zwei!(
                    "circle M P: Kreis um M durch den Randpunkt P.",
                    "circle M P: circle around M through the rim point P."
                ),
                text: "    circle M P",
            },
            Eintrag {
                titel: zwei!("Hilfselement", "Construction element"),
                satz: zwei!(
                    "construction vor line, arc oder circle: zählt nicht zur Fläche.",
                    "construction before line, arc or circle: does not count towards the area."
                ),
                text: "    construction line A C",
            },
            Eintrag {
                titel: zwei!("Anmerkung", "Note"),
                satz: zwei!(
                    "note P \"Text\" ne: Text am Punkt P; der Anker (n, ne, e, se, s, sw, w, nw, center) nennt die Seite des Punkts.",
                    "note P \"text\" ne: text at point P; the anchor (n, ne, e, se, s, sw, w, nw, center) names the side of the point."
                ),
                text: "    note A \"Festlager\" sw",
            },
            Eintrag {
                titel: zwei!("Lagebedingungen", "Geometric constraints"),
                satz: zwei!(
                    "horizontal, vertical, coincident (zwei Punkte); parallel, perpendicular, equal (zwei Elemente); on P, A B; tangent; symmetric P Q, A B; midpoint P, A B; fix P = x, y.",
                    "horizontal, vertical, coincident (two points); parallel, perpendicular, equal (two elements); on P, A B; tangent; symmetric P Q, A B; midpoint P, A B; fix P = x, y."
                ),
                text: "    parallel A B, C D",
            },
            Eintrag {
                titel: zwei!("Maße", "Dimensions"),
                satz: zwei!(
                    "distance (Punkte, Punkt zu Gerade, zwei Geraden), distance_x, distance_y, angle, radius, diameter; = Größe oder Zahl mit Einheit.",
                    "distance (points, point to line, two lines), distance_x, distance_y, angle, radius, diameter; = quantity or number with unit."
                ),
                text: "    distance A B, C D = t",
            },
            Eintrag {
                titel: zwei!("Fläche und Umfang", "Area and perimeter"),
                satz: zwei!(
                    "S.area(), S.perimeter(): aus den geschlossenen Konturen der Skizze S (offene Linien zählen nicht).",
                    "S.area(), S.perimeter(): from the closed contours of sketch S (open lines do not count)."
                ),
                text: "block Fläche: A = Profil.area()",
            },
            Eintrag {
                titel: zwei!("Schwerpunkt", "Centroid"),
                satz: zwei!(
                    "S.centroid_x(), S.centroid_y(): Lage des Flächenschwerpunkts.",
                    "S.centroid_x(), S.centroid_y(): position of the centroid."
                ),
                text: "block Schwerpunkt: e = Profil.centroid_y()",
            },
            Eintrag {
                titel: zwei!("Flächenmomente", "Second moments of area"),
                satz: zwei!(
                    "S.inertia_x(), S.inertia_y(), S.inertia_xy() um den Schwerpunkt; S.inertia_1(), S.inertia_2(): größtes und kleinstes Hauptmoment.",
                    "S.inertia_x(), S.inertia_y(), S.inertia_xy() about the centroid; S.inertia_1(), S.inertia_2(): largest and smallest principal moment."
                ),
                text: "block Flächenmoment: I = Profil.inertia_x()",
            },
            Eintrag {
                titel: zwei!("Um einen Punkt", "About a point"),
                satz: zwei!(
                    "Schwerpunkt und Flächenmomente nehmen als zweites Argument einen Punkt der Skizze: Dann gelten sie um diesen Punkt statt um den Schwerpunkt (Steiner).",
                    "Centroid and second moments take a point of the sketch as second argument: then they hold about that point instead of the centroid (parallel axis)."
                ),
                text: "block Um die Kante: I_A = Profil.inertia_x(A)",
            },
            Eintrag {
                titel: zwei!("Widerstandsmoment", "Section modulus"),
                satz: zwei!(
                    "S.section_modulus_x(), S.section_modulus_y(): Flächenmoment durch den Abstand der äußersten Faser.",
                    "S.section_modulus_x(), S.section_modulus_y(): second moment of area divided by the distance of the outermost fibre."
                ),
                text: "block Widerstandsmoment: W = Profil.section_modulus_x()",
            },
            Eintrag {
                titel: zwei!("Skizze abtasten", "Sampling a sketch"),
                satz: zwei!(
                    "S.top(x), S.bottom(x), S.cut_y(x), S.cut_x(y): Kante und Schnittlänge an einer Stelle; S.revolve_area(x), S.revolve_inertia(x), S.revolve_polar(x), S.revolve_volume(): Drehkörper um die x-Achse (nur die Hälfte über der Achse zeichnen); S.min_x(), S.max_x(), S.min_y(), S.max_y(): Ausdehnung; S.ray(P, phi): Abstand vom Punkt P zur äußersten Kontur unter dem Winkel phi; Weg path Weg A B C: S.Weg.length(), x_at/y_at/angle_at/S.Weg.curvature_at(s) über der Bogenlänge s. Ein Skizzenpunkt als letztes Argument zählt die Stelle ab ihm.",
                    "S.top(x), S.bottom(x), S.cut_y(x), S.cut_x(y): edge and cut length at a place; S.revolve_area(x), S.revolve_inertia(x), S.revolve_polar(x), S.revolve_volume(): body of revolution about the x axis (draw only the half above the axis); S.min_x(), S.max_x(), S.min_y(), S.max_y(): extent; S.ray(P, phi): distance from point P to the outermost contour at the angle phi; path `path Path A B C`: S.Path.length(), x_at/y_at/angle_at/S.Path.curvature_at(s) over the arc length s. A sketch point as last argument counts the place from it."
                ),
                text: "block Durchmesser: d = 2*Welle.top(20[mm])",
            },
            Eintrag {
                titel: zwei!("Abstand und Koordinate", "Distance and coordinate"),
                satz: zwei!(
                    "S.A.distance(S.B): Abstand zweier Punkte; S.A.x, S.A.y: Koordinate eines Punkts.",
                    "S.A.distance(S.B): distance between two points; S.A.x, S.A.y: coordinate of a point."
                ),
                text: "block Diagonale: d = Profil.A.distance(Profil.C)",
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
                titel: zwei!(
                    "Mehrere Gleichungen in einem Block",
                    "Several equations in one block"
                ),
                satz: zwei!(
                    "Nichts nach dem Doppelpunkt, die Gleichungen eingerückt darunter, jede mit eigenem Namen oder ohne. Im Bild ein Knoten mit seinen Zeilen; gerechnet wird jede Zeile für sich.",
                    "Nothing after the colon, the equations indented below, each with its own name or without. In the picture one node with its lines; each line is solved on its own."
                ),
                text: "block Balken:\n    Fläche: A = b*h\n    I = b*h^3/12\n    W = I/(h/2)",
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
                titel: zwei!("Variantentabelle", "Variant table"),
                satz: zwei!(
                    "Je Zeile ein Satz Werte. Der Kopf erklärt jede Spalte als Größe (Einheit, Bereich, Beschreibung); eine eigene quantity-Zeile entfällt. Die Frage wählt eine Zeile mit known Werkstoff = S355.",
                    "One set of values per row. The head declares each column as a quantity (unit, range, description); no own quantity line. The question picks a row with known Material = S355."
                ),
                text: "variants Werkstoff: Re [MPa] 0.. \"Streckgrenze\", preis [1] 0..\n  S235: 235, 1.0\n  S355: 355, 1.15",
            },
            Eintrag {
                titel: zwei!(
                    "Variantentabelle mit Formeln",
                    "Variant table with formulas"
                ),
                satz: zwei!(
                    "Eine Zelle darf eine Formel sein; die gewählte Zeile setzt Spalte = Zelle.",
                    "A cell may be a formula; the chosen row sets column = cell."
                ),
                text: "variants Form: A [mm^2] 0.., I [mm^4] 0..\n  Rohr: Rohr.area(), Rohr.inertia_x()\n  Kreis: Kreis.area(), Kreis.inertia_x()",
            },
            Eintrag {
                titel: zwei!("Tabelle als Spalte", "Table as a column"),
                satz: zwei!(
                    "Eine Spalte darf eine andere Tabelle sein; die Zeile der äußeren wählt die Zeilen der inneren.",
                    "A column may be another table; the row of the outer one picks the rows of the inner ones."
                ),
                text: "variants Ausführung: Form, Werkstoff, t [mm]\n  leicht: Rohr, S355, 2\n  schwer: Platte, S235, 10",
            },
            Eintrag {
                titel: zwei!(
                    "Variantentabelle ohne Spalten",
                    "Variant table without columns"
                ),
                satz: zwei!(
                    "Nur Namen, z. B. für Fälle (if Qualitaet is Q8).",
                    "Names only, e.g. for cases (if Quality is Q8)."
                ),
                text: "variants Qualitaet\n  Q8\n  Q10\n  Q12",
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
                text: "component Stufe\n    quantity T [N*m] 0.. \"Drehmoment\"\n    block Moment: T = F*r\nend",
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
                titel: zwei!("Bausteine importieren", "Import components"),
                satz: zwei!(
                    "Bausteine aus einer anderen Datei des Ordners, auch aus einem Modell; `*` holt alle.",
                    "Components from another file of the folder, also from a model; `*` imports all."
                ),
                text: "import \"bibliothek/stufe.wn\": Stufe, Getriebe",
            },
            Eintrag {
                titel: zwei!("Symbol", "Symbol"),
                satz: zwei!(
                    "Bild eines Bausteins im Blockbild: Liste von Formen, Texte mit {Größe}; Anschlusslagen als `pin: x, y` an der Port-Zeile.",
                    "Picture of a component in the block view: a list of shapes, texts with {quantity}; port positions as `pin: x, y` on the port line."
                ),
                text: "    port T: Pin  {pin: -100, 0}\n    {\n        symbol: [\n            rect(-100, -60, 100, 60)\n            text(0, -80, 14, \"{name}\")\n        ]\n    }",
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
                titel: zwei!("Frage", "Question"),
                satz: zwei!(
                    "Gespeicherte Frage: bekannt, gesucht, Nachweise; optional goal, optimize, range.",
                    "Saved question: known, sought, checks; optionally goal, optimize, range."
                ),
                text: "question Spannung \"Hält der Stab?\"\n    known F = 1[kN], A = 20[mm^2]\n    find  sig\n    checks Nachweis Spannung\nend",
            },
            Eintrag {
                titel: zwei!(
                    "Fest und streuend in der Frage",
                    "Fixed and scattering in the question"
                ),
                satz: zwei!(
                    "fixed: bekannte Größen ohne Schieber, nicht im Einfluss. uncertain: bekannte Größe streut von..bis (Reibwert, Werkstoffkennwert); die Antwort zeigt das Band.",
                    "fixed: known quantities without slider, not in influence. uncertain: a known quantity scatters from..to (friction coefficient, material property); the answer shows the band."
                ),
                text: "question Reibung\n    known F = 1[kN], mu = 0.15\n    fixed F\n    uncertain mu = 0.1..0.2\n    find  R\nend",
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
            Eintrag {
                titel: zwei!("Platz und Metadaten", "Position and metadata"),
                satz: zwei!(
                    "Am Zeilenende: @ x, y setzt den Platz im Bild (sonst ordnet die Automatik an), {Schlüssel: Wert} hängt Metadaten an, etwa rotate: 90.",
                    "At the end of a line: @ x, y sets the place in the picture (otherwise the layout is automatic), {key: value} attaches metadata, e.g. rotate: 90."
                ),
                text: "block Spannung: sig = F/A  @ 200, 480 {rotate: 90}",
            },
        ],
    ),
];
