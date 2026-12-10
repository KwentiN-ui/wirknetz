# Das Textformat `.wn`

Ein wirknetz-Modell ist eine Textdatei mit der Endung `.wn` in UTF-8. Jede Zeile beginnt mit
einem Schlüsselwort. `#` leitet einen Kommentar bis zum Zeilenende ein, Leerzeilen sind
erlaubt. Die Reihenfolge der Zeilen ist weitgehend frei: Eine Größe darf auch nach dem Block
stehen, der sie benutzt.

Schlüsselwörter mit Umlaut gehen in beiden Schreibweisen (`groesse` oder `größe`, `waehlbar`
oder `wählbar`, `faelle` oder `fälle` …). Namen dürfen Umlaute und griechische Buchstaben
enthalten (`σ_zul`, `µ`).

Die Oberfläche liest und schreibt genau dieses Format. Ändert sie etwas, ändert sie nur die
betroffenen Zeilen. Kommentare, Reihenfolge und Ausrichtung des übrigen Texts bleiben stehen.
Eine Datei darf während des Bearbeitens Fehler enthalten: Jeder Fehler nennt Zeile und
Spalte, der Rest des Modells bleibt rechenbar.

In der Oberfläche steht neben dem Code eine **Kurzreferenz**, aus der sich jedes Beispiel an
der Schreibmarke einfügen lässt.

## Größen

```text
groesse <Name> [<Einheit>] <Art> <von>..<bis> <ganz | aus …> "<Beschreibung>"
```

Nur Name und Einheit sind Pflicht. Die Einheit steht in eckigen Klammern, dimensionslos ist
`[1]`. Alles Weitere ist wahlweise und steht in dieser Reihenfolge.

```text
groesse F     [N]    abzudecken                "Last"
groesse d     [m]    waehlbar 0.001..0.1       "Durchmesser"
groesse z     [1]    waehlbar 12..80 ganz      "Zähnezahl"
groesse m     [mm]   waehlbar aus 1, 1.5, 2, 3 "Modul (Normreihe)"
groesse mu    [1]    unsicher 0.1..0.2         "Reibwert"
groesse sig   [Pa]                             "Spannung"
```

| Art | Bedeutung |
| --- | --- |
| `abzudecken` | Vorgabe, die der Entwurf erfüllen muss (Last, Bauraum). In Fragen meist bekannt. |
| `waehlbar` | Darf der Entwurf verstellen. Der Bereich begrenzt Schieber und Suche. |
| `unsicher` | Streut im angegebenen Bereich (Werkstoffkennwert, Reibwert). Die Antwort zeigt das Band. |
| ohne Art | Folgt aus dem Modell. |

`ganz` lässt nur ganze Zahlen zu, `aus` nur die Werte einer Liste.

### Einheiten

Bekannt sind die SI-Einheiten mit Vorsatz (`mm`, `kN`, `MPa`, `GPa`), dazu `min`, `h`, `bar`,
`l`, `°`, `%`, `°C` und daraus Zusammengesetztes: `N*m`, `N/mm^2`, `1/min`, `kg/m^3`,
`MPa^0.5`, `m^(1/3)`. Ein Zahlfaktor ist erlaubt (`[1000*MPa^0.5]`). `°C` steht nur allein
und meint die absolute Temperatur; Temperaturdifferenzen und zusammengesetzte Einheiten
nehmen `K`.

Ein Wert, den der Text einer Größe gibt (Punkt, `bekannt`, `lastfall`, `bereich`,
`optimiere`), trägt seine Einheit in eckigen Klammern direkt hinter der Zahl:
`S = 20e3[N]`. Es darf jede Einheit derselben Dimension sein, umgerechnet wird von selbst:
`S = 20[kN]` ist dasselbe. Eine Spanne trägt die Einheit einmal am Ende, sie gilt für beide
Enden: `bereich Q = 1000..5000[kg/h]`. Nur Werte dimensionsloser Größen (`[1]`, `[%]`,
`[°]`) dürfen ohne Einheit stehen; sie gelten dann in der Einheit der Größe. Fehlt eine
Einheit, ist das ein Lesefehler; der Editor bietet an, die Einheit der Größe zu ergänzen,
für eine Zeile oder die ganze Datei auf einmal.

Werte in Tabellen (Katalog, Stufen, Fälle, Kennlinie, Messdaten) und der Bereich in der
Zeile `groesse` stehen ohne Einheit in der Einheit der Größe, die dort im Kopf oder in
derselben Zeile steht. Gerechnet wird intern in SI. Ein Teil darf eine Größe in `[mm]` an
eine in `[m]` binden; nur die Dimension muss gleich sein. In der Oberfläche darf man eine
Einheit dazuschreiben: `3 mm` im Feld einer Größe in `[m]` wird zu `0,003`. Was die
Oberfläche in den Text schreibt (Punkt speichern, Gitter, Frage speichern), trägt die
Einheit der Größe.

Jede Formel wird auf ihre **Dimension** geprüft. Passt sie nicht, ist der Block ein Fehler;
die Meldung nennt beide Seiten mit ihrer Dimension. Zahlen in Formeln sind dimensionslos,
mit drei Ausnahmen:

- `0` passt zu jeder Dimension (`x >= 0`).
- Eine Zahl, die einer einzelnen Größe gegenübersteht, gilt in deren Einheit
  (`d <= 0.05` bei `d [m]`).
- Eine Zahl darf ihre Einheit in eckigen Klammern tragen: `9.81[m/s^2]`,
  `7850[kg/m^3]`, `210e9[Pa]`.

Für Näherungs- und Zahlenwertgleichungen, deren Einheiten nicht aufgehen, hilft ein Beiwert
mit passender Einheit oder eine dimensionslose Hilfsgröße: `groesse d_rel [1]` mit
`block Bezug: d_rel = d/1[mm]`.

## Blöcke

Ein Block ist eine ungerichtete Beziehung zwischen Größen. Welche Größe aus welcher folgt,
legt erst die Frage fest.

```text
block Querschnitt:       A = pi*d^2/4
block Spannung:          sig = F/A
block Nachweis Spannung: sig <= sig_zul
```

Formeln kennen `+ - * / ^`, Klammern, `sqrt`, `sin`, `cos`, `tan`, `exp`, `ln`, `abs`,
`min`, `max` und `pi`. Eine **Ungleichung** (`<=` oder `>=`) ist ein **Nachweis**: Die
Antwort zeigt ihre Auslastung, die Optimierung hält sie ein.

### Frühe Auslegung, ohne Formel

Solange es noch keine Formel gibt, sagen drei Formen, *dass* und *wie* Größen zusammenhängen.
Die Antwort zeigt dann Tendenzen statt Zahlen und nennt, was für Zahlen noch fehlt.

```text
block Ahnung: abhaengig a, b, c          # nur: hängt zusammen
block Moment: waage M | F, L             # links und rechts vom | gleichläufig, auf einer Seite gegenläufig
block Masse:  staerke m * Q^0.75         # Potenzgesetz um den Bezugspunkt der Frage
```

## Tabellen, Kennlinien und Fälle

```text
stufen Faktor: f ueber q          # Treppe: der Wert gilt bis zur Grenze
  bis 100: 3.2
  bis 200: 1.7
  sonst:   0.7

kennlinie Feder: F ueber s        # Stützstellen, dazwischen linear
  0:    0
  0.01: 120
  0.02: 300

faelle Anschlag:                  # je Bedingung eine eigene Gleichung
  wenn x < 1: y = 0
  sonst:      y = 10
```

## Auswahlen und Kataloge

Eine **Auswahl** ist eine Größe ohne Zahl: Ihr Wert ist einer ihrer Zeilennamen. Ein
**Katalog** ist eine Auswahl, deren Zeilen je Spalte einen Wert tragen, etwa Normteile oder
Werkstoffe.

```text
auswahl Schmierung: Fett, Oel

katalog Werkstoff: sig_y, preis
  S235: 235e6, 1.0
  S355: 355e6, 1.15

katalog Gewinde: d, A_s
  "M10":    10, 58
  "M10x1,5": 10, 61.2
```

Ein Zeilenname, der kein Bezeichner ist (`6204`, `M10x1,5`, `IPE 200`), steht in
Anführungszeichen. Eine Frage kann eine Zeile fest wählen oder alle Zeilen durchrechnen.

## Punkte

Ein Punkt ist ein benannter Arbeitspunkt: Startwerte für das Rechnen und Bezug für Fragen.

```text
punkt Beispiel: F = 1000[N], d = 10[mm], Werkstoff = S235
```

## Bausteine und Teile

Ein **Baustein** ist ein wiederverwendbares Teilnetz mit eigenen Größen und Blöcken.
`anschluss` statt `groesse` macht eine Größe zum Anschluss, an den das Modell außen etwas
anschließt. Ein **Teil** setzt einen Baustein ein. In den Klammern steht, welche Größe innen
welcher Größe außen gleich ist. Die Größen eines Teils heißen danach `teil.name`.

```text
baustein Stufe
    anschluss T_an [N*m] "Drehmoment am Ritzel"
    anschluss T_ab [N*m] "Drehmoment am Rad"
    groesse   u    [1]   waehlbar "Übersetzung"
    block Moment: T_ab = u*T_an
ende

groesse T_motor [N*m] abzudecken "Motormoment"
groesse T_rad   [N*m]            "Moment am Rad"

teil s1: Stufe (T_an = T_motor)
teil s2: Stufe (T_an = s1.T_ab, T_ab = T_rad)
```

Bausteine aus anderen Dateien des Modellordners holt `nutze`:

```text
nutze "bibliothek/stufe.wn"
```

### Symbol eines Bausteins

Wie ein Teil im Bild aussieht, beschreibt ein Abschnitt `symbol … ende` im Baustein. Die
Koordinaten sind ganze Zahlen von −100 bis 100, `y` zeigt nach unten. `{name}` setzt den
Namen des Teils ein, `{x}` den Wert der Größe `x`.

```text
baustein Rohr
    anschluss Q  [m^3/s] "Durchfluss"
    anschluss dp [Pa]    "Druckabfall"
    symbol
        rechteck -60, -10, 60, 10
        text     0, -30, 14 "{name}"
        anschluss Q:  -60, 0
        anschluss dp:  60, 0
    ende
ende
```

Formen sind `rechteck`, `ellipse`, `linie`, `vieleck` und `text`, die ersten drei
geschlossenen wahlweise `gefuellt`.

## Lage im Bild

Wo die Elemente einer Ebene im Bild stehen, steht im Abschnitt `bild`. Die Oberfläche
schreibt ihn beim Verschieben selbst. Fehlt er, ordnet der Server das Bild selbst an. Das
Modell rechnet mit und ohne Abschnitt gleich.

```text
bild
    groesse F:          40, 480
    block Spannung:     200, 480
    teil s1:            400, 300
ende
```

## Gespeicherte Fragen

Ein Modell bringt seine Fragen mit. Jede Zeile im Abschnitt `frage … ende` beginnt mit einem
Fragewort. Alle Wörter dürfen mehrfach stehen, die Reihenfolge ist frei.

```text
frage Auslegung "Balken für gegebene Seilkraft auslegen"
    bekannt   S = 50e3[N], L = 0.2[m], c = 0.01[m]
    gesucht   b, h
    nachweise Spannungsnachweis, Mindestbreite
    start     Bezug
    wahl      Werkstoff = S235
ende
```

| Wort | Bedeutung |
| --- | --- |
| `bekannt` | Größen mit Wert, die feststehen |
| `gesucht` | Größen, die die Antwort liefern soll |
| `bereich` | bekannte Größe, die statt eines Werts eine Spanne durchläuft: `bereich Q = 1000..5000[kg/h]` |
| `nachweise` | Ungleichungen, deren Auslastung die Antwort zeigt |
| `start` | Punkt mit Startwerten |
| `wahl` | feste Zeile einer Auswahl oder eines Katalogs |
| `groesse`, `block`, `faelle`, `stufen`, `kennlinie` | Zusätze, die nur in dieser Frage gelten |
| `ziel` | für die Suche nach dem Besten: `ziel m kleinstes` oder `ziel P groesstes` |
| `optimiere` | Größen, die die Suche verändern darf, wahlweise mit Suchbereich: `optimiere b 0.03..0.1[m], h` |
| `lastfall` | weiterer Lastfall mit abweichenden Werten: `lastfall schwer: S = 80e3[N]` |

Ein Fehler in einer Frage macht nie das Modell unlesbar. Nur die Frage fällt weg.

## Messdaten

Für den Abgleich mit Messungen nimmt eine Datenreihe Spalten und Zeilen auf. Eine Zelle darf
ihre eigene Unschärfe tragen.

```text
daten Versuch: F, s
unschaerfe Versuch: 5, -
zeile Versuch: 100, 0.002
zeile Versuch: 200, 0.0041±0.0002
```

## Beispiele

Der Ordner [`modelle/`](../modelle) enthält Beispielmodelle (Brückenkran, Seilkraft-Messgerät,
Getriebestufen und eine Kette aus Getriebestufen). Kleinere Modelle für einzelne Formen
liegen in [`pruefung/modelle/`](../pruefung/modelle).

Die vollständige und verbindliche Beschreibung steht in den Kommentaren des Kerns, vor allem
in `kern/src/lesen.rs` (Größen, Blöcke, Tabellen, Bausteine), `kern/src/frage.rs` (Fragen),
`kern/src/bild.rs` (Lage) und `kern/src/symbol.rs` (Symbole).
