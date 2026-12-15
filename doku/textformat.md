# Das Textformat `.wn`

Ein wirknetz-Modell ist eine Textdatei mit der Endung `.wn` in UTF-8. Jede Zeile beginnt mit
einem Schlüsselwort. `#` leitet einen Kommentar bis zum Zeilenende ein, Leerzeilen sind
erlaubt. Die Reihenfolge der Zeilen ist weitgehend frei: Eine Größe darf auch nach dem Block
stehen, der sie benutzt.

Die Schlüsselwörter sind englisch (`quantity`, `block`, `component`, `question` …), damit das
Format auch außerhalb des deutschen Sprachraums lesbar ist. Namen, Beschreibungen und
Kommentare sind frei; Namen dürfen Umlaute und griechische Buchstaben enthalten (`σ_zul`,
`µ`). Ältere Dateien mit deutschen Schlüsselwörtern (`groesse`, `baustein`, `frage` …) stellt
`python3 werkzeuge/auf_englisch.py <Datei oder Ordner>` um; die Tabelle am Ende dieser Seite
zeigt die Zuordnung.

Die Oberfläche liest und schreibt genau dieses Format. Ändert sie etwas, ändert sie nur die
betroffenen Zeilen. Kommentare, Reihenfolge und Ausrichtung des übrigen Texts bleiben stehen.
Eine Datei darf während des Bearbeitens Fehler enthalten: Jeder Fehler nennt Zeile und
Spalte, der Rest des Modells bleibt rechenbar.

In der Oberfläche steht neben dem Code eine **Kurzreferenz**, aus der sich jedes Beispiel an
der Schreibmarke einfügen lässt.

## Größen

```text
quantity <Name> [<Einheit>] <von>..<bis> <integer | from …> = <Formel> "<Beschreibung>"
```

Nur Name und Einheit sind Pflicht. Die Einheit steht in eckigen Klammern, dimensionslos ist
`[1]`. Alles Weitere ist wahlweise und steht in dieser Reihenfolge.

```text
quantity F    [N]                      "Last"
quantity d    [m]   0.001..0.1         "Durchmesser"
quantity z    [1]   12..80 integer     "Zähnezahl"
quantity m    [mm]  from 1, 1.5, 2, 3  "Modul (Normreihe)"
quantity mu   [1]   0.1..0.2           "Reibwert"
quantity sig  [Pa]                     "Spannung"
```

Das Netz ist ungerichtet: Eine Größe sagt nicht, ob sie vorgegeben, gewählt, gesucht oder
unsicher ist. Das sagt erst die Frage (`known`, `fixed`, `find`, `optimize`, `range`,
`uncertain`). Der Bereich einer Größe begrenzt, welche Werte sie annehmen darf (Schieber,
Suche, Vorzeichen).

`integer` lässt nur ganze Zahlen zu, `from` nur die Werte einer Liste.

### Beschreibungen in mehreren Sprachen

Überall, wo eine Beschreibung `"…"` steht (`quantity`, `port`, `domain`, `flow`,
Werkzeugabschnitte, `question`), darf statt des einen Texts ein Wörterbuch stehen: vor jedem
Text eine Sprachkennung.

```text
quantity c [N/mm] de "Federsteifigkeit" en "spring stiffness"
```

Bekannt sind `de` und `en`. Ein einzelner Text ohne Kennung gilt für alle Sprachen. Eine
unbekannte oder doppelte Kennung und ein Text ohne Kennung neben Texten mit Kennung sind Fehler;
die Korrektur setzt eine Kennung. Die App zeigt den Text in der Sprache der Oberfläche
(Rückfall: die erste Sprache). Ändert man eine Beschreibung in der App, ändert sich nur der
Eintrag dieser Sprache.

Die Beschreibung eines Bausteins sind die `#`-Zeilen direkt über `component`. Zeilen
`# de: …` und `# en: …` sind die Fassungen je Sprache, Zeilen ohne Kennung gelten für alle:

```text
# Zylindrische Schraubendruckfeder, DIN EN 13906-1, statisch.
# de: Druckfeder aus Runddraht
# en: compression spring of round wire
component CompressionSpring
```

Anders als bei `"…"` ist das Mischen hier gewollt: Ein Kommentar kann einen gemeinsamen Teil
haben (Norm, Quelle, Formelzeichen), der nicht übersetzt werden muss. Die App zeigt zuerst die
Zeilen ohne Kennung und darunter die Zeilen der Sprache der Oberfläche; im Beispiel auf Deutsch
„Zylindrische Schraubendruckfeder, DIN EN 13906-1, statisch.“ und „Druckfeder aus Runddraht“.

### Bereich und Vorzeichen

Ohne Bereich ist eine Größe **positiv**: Der Kern rechnet sie in `ln x`, ihre Einflüsse sind
Exponenten (Potenzgesetz). Null und negative Werte gehen dann nicht, auch nicht als Startwert.
Ein Bereich mit unterer Grenze von null oder darunter macht die Größe zu einer **mit
Vorzeichen**; sie darf null und negativ werden, ihre Einflüsse sind Steigungen.

Eine Seite des Bereichs darf fehlen:

```text
quantity v0 [m/s] 0..     "Anfangsgeschwindigkeit, ab null, nach oben offen"
quantity dv [m/s] ..50    "Zuwachs, bis 50, nach unten offen (immer mit Vorzeichen)"
quantity d  [mm]  2..     "Durchmesser, ab 2 mm, positiv"
quantity F  [N]   ..      "Kraft, beide Seiten offen: mit Vorzeichen, Maßstab 1 N"
```

Was eine offene Seite bedeutet:

- **Maßstab**: Eine Größe mit Vorzeichen rechnet der Kern bezogen auf die Breite ihres
  Bereichs. Mit offener Seite gilt der Betrag der vorhandenen Grenze, mindestens 1 in der
  Einheit der Größe (`0..` gibt 1, `..50` gibt 50).
- **Start ohne Wert**: einen solchen Maßstab von der Grenze in die offene Richtung (`0..`
  startet bei 1, `..50` bei 0, `2..` bei 4).
- **Schieber**: Er verstellt um den Wert herum und hält an der vorhandenen Grenze; mit
  offener Seite reicht er ±10 % des Werts (mindestens ±10 % des Maßstabs).
- **Suche nach dem Besten**: Sie braucht beide Grenzen. Fehlt eine im Modell, nennt die
  Frage einen Suchbereich: `optimize v0 0..30[m/s]`. Die vorhandene Grenze des Modells gilt
  weiter.
- **`range`** braucht eine Spanne mit beiden Enden: Ohne Spanne in der Frage geht `range` nur
  über einen geschlossenen Bereich. `uncertain` nennt seine Spanne immer selbst.

Steht in einem Punkt der Wert null (oder ein negativer) einer Größe ohne Bereich, zeigt der
Editor einen Hinweis und bietet an, `0..` hinter ihrer Einheit zu ergänzen.

### Einheiten

Bekannt sind die SI-Einheiten mit Vorsatz (`mm`, `kN`, `MPa`, `GPa`), dazu `min`, `h`, `bar`,
`l`, `°`, `%`, `°C` und daraus Zusammengesetztes: `N*m`, `N/mm^2`, `1/min`, `kg/m^3`,
`MPa^0.5`, `m^(1/3)`. Ein Zahlfaktor ist erlaubt (`[1000*MPa^0.5]`). `°C` steht nur allein
und meint die absolute Temperatur; Temperaturdifferenzen und zusammengesetzte Einheiten
nehmen `K`.

Ein Wert, den der Text einer Größe gibt (`point`, `known`, `designcase`, `range`,
`optimize`), trägt seine Einheit in eckigen Klammern direkt hinter der Zahl:
`S = 20e3[N]`. Es darf jede Einheit derselben Dimension sein, umgerechnet wird von selbst:
`S = 20[kN]` ist dasselbe. Eine Spanne trägt die Einheit einmal am Ende, sie gilt für beide
Enden: `range Q = 1000..5000[kg/h]`. Nur Werte dimensionsloser Größen (`[1]`, `[%]`,
`[°]`) dürfen ohne Einheit stehen; sie gelten dann in der Einheit der Größe. Fehlt eine
Einheit, ist das ein Lesefehler; der Editor bietet an, die Einheit der Größe zu ergänzen,
für eine Zeile oder die ganze Datei auf einmal.

Werte in Tabellen (Variantentabelle, Stufen, Fälle, Kennlinie, Messdaten) und der Bereich in der
Zeile `quantity` stehen ohne Einheit in der Einheit der Größe, die dort im Kopf oder in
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
mit passender Einheit oder eine dimensionslose Hilfsgröße: `quantity d_rel [1]` mit
`block Bezug: d_rel = d/1[mm]`.

### Größe mit Formel

Oft hat eine Größe genau eine Formel, die sie festlegt. Dafür gibt es eine Kurzform: die
Formel mit `=` hinter Einheit, Bereich und Wertemenge, vor der Beschreibung.

```text
quantity A   [mm^2] = pi*d^2/4  "Querschnitt"
quantity sig [MPa]  = F/A       "Spannung"
```

Das ist genau dasselbe wie die Größe ohne Formel und ein gleichnamiger Block
`block A: A = pi*d^2/4`. Der Block ist ungerichtet wie jeder andere: Eine Frage darf `A`
kennen und `d` suchen. Rechenweg und Meldungen nennen ihn mit dem Namen der Größe; in der
Ebene steht die Formel im Knoten der Größe statt in einem eigenen Block.

Die Kurzform ist bewusst einfach: nur eine Gleichung mit der Größe allein links. Für einen
Nachweis (`<=`), Fälle, Stufen, eine Kennlinie oder eine Formel, die mehrere Größen
verbindet, steht ein Block. Einen zweiten Block gleichen Namens gibt es daneben nicht. Der
Editor wandelt per Klick zwischen beiden Schreibweisen um (Eigenschaften der Größe oder des
Blocks).

## Blöcke

Ein Block ist eine ungerichtete Beziehung zwischen Größen. Welche Größe aus welcher folgt,
legt erst die Frage fest.

```text
block Querschnitt:       A = pi*d^2/4
block Spannung:          sig = F/A
block Nachweis Spannung: sig <= sig_zul
```

Formeln kennen `+ - * / ^`, Klammern, `sqrt`, `sin`, `cos`, `tan`, `exp`, `ln`, `abs`,
`min`, `max` und `pi`; für Verläufe auch `der`, `integral` und weitere (siehe
[Verläufe über Ort und Zeit](#verläufe-über-ort-und-zeit)). Eine **Ungleichung** (`<=` oder `>=`) ist ein **Nachweis**: Die
Antwort zeigt ihre Auslastung, die Optimierung hält sie ein.

### Mehrere Gleichungen in einem Block

Steht hinter dem Doppelpunkt von `block Name:` nichts, gehören die tiefer eingerückten Zeilen
darunter zum Block. Er fasst Zusammengehöriges unter einem Namen zusammen, etwa die Gleichungen
eines Balkens, seine Randbedingungen oder seine Nachweise.

```text
block Balken:
    Biegelinie: der(w) = phi        # Zeile mit Namen
    Krümmung:   der(phi) = M/(E*I)
    der(M) = V                      # Zeile ohne Namen
    der(V) = -q

block Nachweise:
    Durchbiegung: f <= L/300
    Spannung:     abs(M)/W <= sig_zul
```

- Eine Zeile ist alles, was einzeilig hinter `block Name:` stehen darf: Gleichung, Ungleichung,
  `depends`, `balance`, `scaling`. Der Name davor (`Krümmung:`) ist wahlweise. Leerzeilen und
  Kommentarzeilen dazwischen sind erlaubt. `cases`, `steps`, `curve`, `quantity` und alle
  anderen Elemente stehen nicht in einem Block.
- **Der Block rechnet nichts Eigenes.** Er ist gleichbedeutend mit seinen Zeilen als einzelnen
  Blöcken: Der Kern nennt sie `Balken: Biegelinie`, `Balken: der(M) = V` und löst jede für sich.
  Der Block muss weder quadratisch noch für sich lösbar sein. Meldungen und der Rechenweg nennen
  die Zeile mit diesem Namen und zeigen auf sie.
- Der Name des Blocks teilt den Namensraum der Blöcke; zwei Zeilen eines Blocks heißen nie
  gleich (auch ohne Namen gilt der Text der Zeile als Name).
- `block Name: depends` ohne Liste bleibt der leere einzeilige Block. `block Name:` ganz ohne
  Zeilen ist ein Fehler; der Editor bietet an, es zu `depends` zu machen.
- In einer Frage meint `checks Nachweise` alle Ungleichungen des Blocks, `checks Nachweise:
  Spannung` eine einzelne. Eine Frage darf ihre Zusatzblöcke ebenso mehrzeilig schreiben.
- Im Bild liegt der Block als **ein** Element; die Leitungen sind die seiner Zeilen.

**Block oder Baustein?** Ein Block hat keine eigenen Größen, ist nicht wiederverwendbar, hat
keine Anschlüsse und keine eigene Ebene im Bild. Braucht die Gruppe eigene Hilfsgrößen oder soll
sie mehrfach vorkommen, ist es ein [Baustein](#bausteine-und-teile); sonst ein Block.

### Frühe Auslegung, ohne Formel

Solange es noch keine Formel gibt, sagen drei Formen, *dass* und *wie* Größen zusammenhängen.
Die Antwort zeigt dann Tendenzen statt Zahlen und nennt, was für Zahlen noch fehlt.

```text
block Ahnung: depends a, b, c     # nur: hängt zusammen
block Moment: balance M | F, L    # links und rechts vom | gleichläufig, auf einer Seite gegenläufig
block Masse:  scaling m * Q^0.75  # Potenzgesetz um den Bezugspunkt der Frage
```

## Verläufe über Ort und Zeit

Eine **Laufgröße** ist der Ort oder die Zeit, über der Größen verlaufen. Ihre Grenzen sind
Zahlen mit Einheit oder Formeln aus gewöhnlichen Größen; eine Grenze wie `L` kann gesucht
sein. Ein Modell darf mehrere Laufgrößen haben.

```text
domain x [m] 0..L "Ort entlang des Balkens"

quantity w(x) [m]   "Durchbiegung"
quantity M(x) [N*m] "Biegemoment"
```

Ein **Verlauf** `quantity w(x)` ist eine Größe an jeder Stelle von `x`, auch in Bausteinen.
In Formeln stehen:

| Schreibweise           | Bedeutung                                                    | Art     |
|------------------------|--------------------------------------------------------------|---------|
| `der(w)`, `der(w, 2)`  | erste, zweite Ableitung nach der Laufgröße (Einheit `m/m`, `m/m^2`) | Verlauf |
| `der(w, x)`, `der(w, x, 2)` | dasselbe, die Laufgröße genannt (muss die von `w` sein)  | Verlauf |
| `x`                    | die Laufgröße selbst, etwa in `q0*x/L`                        | Verlauf |
| `w(L)`, `der(w)(0)`    | Wert an einer Stelle                                          | Zahl    |
| `max(w)`, `min(w)`     | größter, kleinster Wert (mit einem Argument)                  | Zahl    |
| `argmax(w)`, `argmin(w)` | Stelle des größten, kleinsten Werts                         | Zahl    |
| `integral(q)`          | Integral über die ganze Laufgröße (Einheit mal `m`)           | Zahl    |
| `integral(q, a, b)`    | Integral von `a` bis `b`                                     | Zahl    |
| `integral(q, 0, x)`    | laufendes Integral                                            | Verlauf |
| `first(w > 2[mm])`     | erste Stelle, an der die Bedingung gilt                       | Zahl    |
| `jump(V, a)`           | Sprung des Verlaufs `V` an der Stelle `a`                     | Zahl    |

Ein Verlauf läuft heute über **eine** Laufgröße. Die Schreibweise für mehrere steht schon fest:
`quantity T(X, Time) [K]` mit `der(T, X, 2)` und `der(T, Time)`; der Kern liest sie und meldet
„noch nicht“.

Was ein Block ist, folgt aus seiner Formel:

- Eine Gleichung mit einem Verlauf (`der(M) = V`) gilt an **jeder Stelle**. Ein Fallblock
  über `x` und eine Kennlinie über `x` (`curve q over x`) ebenso.
- Eine Gleichung nur aus Zahlen (`w(0) = 0`, `jump(V, a) = -F`, `f = max(abs(w))`) ist eine
  gewöhnliche Gleichung: eine Rand- oder Übergangsbedingung oder eine Kennzahl.
- Eine Ungleichung mit einem Verlauf (`abs(M)/W <= sig_zul`) ist ein Nachweis an jeder
  Stelle.

Jede Ableitung braucht eine Bedingung: `der(w)`, `der(phi)`, `der(M)` und `der(V)` des Balkens
brauchen vier, jeder `jump` eine weitere. Fehlt eine, sagt der Kern in Worten, wie viele er
braucht, welche gegeben sind und an welchen Verläufen es fehlt. Ein Verlauf kann nicht unter
`known` stehen, eine Laufgröße nicht unter `find`; unter `find` darf ein Verlauf stehen. Ein
Beispiel ist [`modelle/balken.wn`](../modelle/balken.wn).

Der Kern löst Verläufe per Gauß-Kollokation und passt das Gitter selbst an, bis jeder
Verlauf auf etwa 1e-8 relativ genau ist; reicht die Höchstzahl an Intervallen nicht, sagt er
die erreichte Genauigkeit. Die Stellen von `max`, `min`, `argmax`, `argmin` und `first`
werden Gitterpunkte, ebenso Fallwechsel (`if x < a`) und Stützstellen einer Kennlinie über
`x`; Kennzahlen sind dort so genau wie die Werte an den Gitterpunkten. Gesuchte Grenzen
wie `L` und gesuchte Stellen dürfen sich dabei bewegen. Die Antwort zeigt jeden gesuchten
Verlauf als Kurve; ein Nachweis über einen Verlauf nennt die ungünstigste Stelle. Ein
Fallvergleich über `x` muss `x` allein auf einer Seite haben (`x < a`, nicht `2*x < a`).
Eine Kennzahl darf auch in einem Block für alle Stellen stehen (`der(w) = phi*max(V)/V0`)
und in einer anderen Kennzahl (`max(w - w(0[m]))`); ein laufendes Integral
`integral(q, 0[m], x)` ist ein Verlauf. Der Kern macht daraus innere Größen mit eigener
Bedingung (`max(V) = max(V)`, bzw. ein Verlauf `I` mit `der(I) = q` und `I(0[m]) = 0`), die
im Bild nicht erscheinen. Ein Fallblock aus Rand- oder Übergangsbedingungen, dessen Fall
nur von Auswahlen abhängt (`if Lagerung is Krag: M(L) = 0`), gilt, sobald die Frage die
Tabelle fest wählt (`known Lagerung = Krag` oder Punkt); so wählt eine Variantentabelle die Lagerung eines Balkens.
Noch nicht gelöst werden (der Kern sagt es in Worten): Fälle über
einen Verlauf und Ableitungen über der Ordnung der Gleichungen. `argmax`, `argmin` und
`first` dürfen auch Bedingung sein (`t_95 = first(omega >= 0.95*omega_0)` mit bekanntem
`t_95` und gesuchtem `J`); eine Stelle von `jump` oder `w(a)` mit gesuchtem `a` im selben
Teil geht noch nicht.

Einflüsse, Exponenten, Waage und Grenzabstände gibt es auch bei Fragen mit Verläufen. Der Kern
leitet dazu das ganze diskrete System ab (das Gitter wandert mit Grenzen wie `L` und Stellen
wie `a`), die Zahlen passen also genau zu den angezeigten Werten. `max` und `min` wirken über
den Wert an ihrer Stelle, `argmax`, `argmin` und `first` über das Wandern der Stelle. Hat ein
`max` einen zweiten, fast gleich hohen Buckel, kennzeichnet die Antwort das: Der Einfluss gilt
dann nur in Richtung des heutigen Buckels. Ist das System an der Lösung singulär, fehlt der
Einfluss, und die Antwort sagt warum.

Damit gehen auch `goal`/`optimize`, `range` und `uncertain` mit Verläufen: Kennzahlen dürfen Ziel
sein, und ein Nachweis „für alle x“ zählt mit seiner ungünstigsten Stelle (Frage
`Leichtester` und `Baureihe` in `modelle/balken.wn`). Für die Oberfläche gibt es auf Anforderung
das Band eines ganzen Verlaufs über einen Kasten: an gleich verteilten Anteilen des Bereichs der
kleinste und größte Wert über die Ecken.

### Geteilte Laufgrößen: eine Zeit für alle Bausteine

Eine `domain`-Zeile **ohne Spanne auf oberster Ebene** ist eine geteilte Laufgröße. Die Datei
bietet sie an wie einen Baustein; wer sie importiert, meint dieselbe:

```text
# @std/time.wn
domain Time [s] de "Zeit" en "time"

# eine Bibliothek
import "@std/time.wn": Time
component Speicher
    quantity u(Time) [V] .. "Spannung"
    ...
end
```

Bausteine nennen sie direkt (`quantity u(Time)`), ohne Durchreichen am Teil. Gleich ist sie
über ihre Herkunft (Datei und Name), nicht über den Namen am Einsatzort: `import
"@std/time.wn": Time as t` gibt dieselbe Zeit unter dem Namen `t`. Ein Modell hat jede
geteilte Laufgröße einmal; Teile, deren Bausteine sie nennen, teilen sie. Setzt ein Teil sie
gleich (`part m: Speicher (Time = tau)`), ist das ein Fehler.

| Zeile | Wo | Bedeutung |
|---|---|---|
| `domain x [m] 0..L` | im Baustein | eigene, je Teil eine |
| `domain t [s] 0..t_end` | oberste Ebene | Laufgröße dieses Modells mit fester Spanne; Bausteine sehen sie nicht |
| `domain Time [s]` | oberste Ebene | geteilt, importierbar; die Spanne gibt die Frage |
| `domain x [m]` | im Baustein | Fehler; Korrektur ergänzt ` 0..L` |

Ein Verlauf über einer eigenen Laufgröße verlässt sein Teil nur als Zahl (`w(L)`,
`max(abs(M))`); als Anschluss (`port`) ist das ein Fehler.

**Spanne in der Frage.** Die Spanne einer geteilten Laufgröße gibt die Frage mit `span`:

```text
question Sprung
    span  Time = 0[s]..2[s]       # Zahlen mit Einheit oder Formeln, auch über gesuchte Größen
    known m1.m = 2[kg], ...
    find  s_max
end
```

Der Kern rechnet dann über `Time.start .. Time.end`, zwei Größen, die die Frage belegt (eine
Zahl wird bekannt, eine Formel wie `0[s]..t_end` ein Zusatzblock `Time.end = t_end`).
Anfangswerte stehen bei `Time = 0`; eine Spanne, die 0 nicht enthält, meldet der Kern wie
jede Stelle außerhalb.

Eine Spannenfrage braucht nur die Werte der Verläufe auf ihrem Weg. Verläufe, die kein
Feldblock und kein Formelteil wie `max(a - b)` verbindet, bilden getrennte **Teilnetze**;
in einem Teilnetz braucht ein Verlauf nur die Verläufe, von denen er abhängt. Zwei
Beispielnetze in einer Datei (ein Spannungsteiler und ein RC-Glied) sind getrennte
Teilnetze: Die Frage nach der Kondensatorspannung kennt nur Quelle, Widerstand und
Kondensator des RC-Glieds. Hängen RC- und RL-Glied an derselben Quelle, braucht die
Spannung am Kondensator die Spule trotzdem nicht; nur der Strom aus der Quelle braucht beide.

**Ohne `span` ist die Frage stationär:**

| Im Text | stationär |
|---|---|
| Verlauf `v(Time)` | einfache Größe `v` |
| `der(v)`, `der(v, 2)` | 0 |
| Block für alle Stellen | gewöhnlicher Block |
| Block mit Stellen- oder Kennwert (`s(0) = s_0`, `max(s)`) | ruht |
| Block, der `Time` selbst nennt (`F0*sin(w*Time)`) | ruht |

Was nur ruhende Blöcke bestimmen (`s_0`, `s_max`), gibt es nur mit Zeitspanne; die Antwort
sagt das statt eines Vorschlags für bekannte Größen. Ein Modell ohne geteilte Laufgröße merkt
von alldem nichts. Ein Verlauf, den eine Gleichung für alle Stellen aus gewöhnlichen Größen
festlegt (`a.s = s0` am Festpunkt), steht über die Zeit fest: Seine Ableitungen sind 0, so
wird ein Festpunkt am Dämpfer kein Zustand ohne Anfangswert.

## Tabellen, Kennlinien und Fälle

```text
steps Faktor: f over q      # Treppe: der Wert gilt bis zur Grenze
  upto 100: 3.2
  upto 200: 1.7
  else:     0.7

curve Feder: F over s       # Stützstellen, dazwischen linear
  0:    0
  0.01: 120
  0.02: 300

cases Anschlag:             # je Bedingung eine eigene Gleichung
  if x < 1: y = 0
  else:     y = 10
```

## Variantentabellen

Eine **Variantentabelle** (`variants`) hat benannte Zeilen und wahlweise Spalten. Ihr Wert ist
einer ihrer Zeilennamen. Jede Spalte ist eine Größe; die gewählte Zeile setzt sie auf den Wert
ihrer Zelle. So steht ein Parametersatz (Werkstoff, Normteil) in einer Zeile.

**Der Kopf erklärt die Spalten.** Jeder Eintrag im Kopf ist die Zeile `quantity` dieser Größe
ohne das Wort: Name, Einheit in `[ ]`, wahlweise Bereich und Beschreibung. Eine eigene
`quantity`-Zeile für eine Spaltengröße gibt es nicht (ein Lesefehler mit Klick, der sie in den
Kopf schiebt). Der Kopf darf nach einem Komma umbrechen.

```text
# Parametersatz: Die Einheit im Kopf ist die der Größe und gilt für jede blanke Zahl.
variants Werkstoff: E [GPa] 0.. "E-Modul", Re [MPa] 0.. "Streckgrenze",
                    rho [kg/m^3] 0.., preis [1] 0..
    S235:    210, 235, 7850, 1.0
    S355:    210, 355, 7850, 1.15
    AlMgSi1:  70, 240, 2700, 3.4

# Nur Namen, ohne Spalten.
variants Schmierung
    Fett
    Oel

variants Gewinde: d [mm], A_s [mm^2]
    "M10":     10, 58
    "M10x1,5": 10, 61.2
```

- Die Einheit im Kopf ist die Einheit der Größe; eine blanke Zahl der Spalte steht in ihr.
  Eine Zelle darf ihre Einheit selbst tragen (`0.21[GPa]`); sie muss die Dimension der Größe
  haben.
- Eine Zelle darf ein Ausdruck ohne Namen sein (`2*105`, `pi/4`, `210e3/1.1`): er wird
  gerechnet, im Text bleibt er stehen. Ein Ausdruck, der keine Zahl ergibt (`1/0`), ist ein
  Lesefehler an der Zelle.
- Ein Eintrag ohne `[Einheit]` im Kopf nennt eine Tabelle (siehe unten) oder ein
  Bausteinglied (`m.E`, erklärt der Baustein); eine Größe steht nur dann ohne Einheit im Kopf,
  wenn sie keine `quantity`-Zeile hat und also unbekannt ist: das meldet das Lesen.
- Jede Zeile hat eine Zelle je Spalte. Zeilennamen sind eindeutig, mindestens eine Zeile.
- Eine Größe ist Spalte höchstens einer Tabelle.
- Ein Zeilenname, der kein Bezeichner ist (`6204`, `M10x1,5`, `IPE 200`), steht in
  Anführungszeichen.

Eine Frage wählt eine Zeile mit `known Werkstoff = S355`, ein Punkt mit `Werkstoff = S355`.

**Skizze als Spalte.** `sketch Name "Beschreibung"` im Kopf erklärt einen Skizzenplatz; die
Zelle jeder Zeile nennt eine Skizze der Ebene. Der Platz darf in Formeln stehen, wo ein
Skizzenname stehen darf, und meint die Skizze der gewählten Zeile:

```text
quantity A [mm^2] 0.. = area(Profil)       "Fläche"
quantity I [mm^4] 0.. = inertia_x(Profil)  "Flächenmoment"

variants Form: sketch Profil "Skizze des Trägers", k "Beiwert"
    Rechteck: Rechteck, 1.5
    Rohr:     Rohr,     1.2
    Kreis:    Kreis,    1.0
```

- Gerechnet wird wie bei einer Formelspalte: ein Fall je Zeile mit der Skizze der Zeile, die
  Frage braucht nur die Maße der gewählten Skizze (`known Form = Kreis` braucht nur `d`).
  Unter `range Form` rechnet die Tabelle über alle Skizzen. `A` und `I` sind dann wie
  Formelspalten der Tabelle (siehe unten).
- Lesefehler mit Korrektur: eine Zelle nennt keine Skizze (die Korrektur bietet die Skizzen
  der Datei an), der Platz heißt wie eine Größe oder Skizze, und eine Skizze der Spalte hat
  den Punkt nicht, den die Formel über den Platz nennt (etwa den Bezugspunkt in
  `inertia_x(Profil, P)`); die Meldung nennt die Skizze.
- Skizze und Platz lassen sich umbenennen; Zellen und Formeln folgen.

**Streuende Zellen.** Eine Zahl in einer Zahlenspalte darf streuen: `210±5` (Abweichung in
der Einheit der Zelle, sonst des Kopfs), `210±2%` oder, wie getippt, `210+-5`. Die Abweichung
gilt nach oben und unten und ist nicht negativ. Wählt die Frage diese Zeile, streut die Größe
wie unter `uncertain` (Band, Anteil, Nachweise „sicher“ oder „nur am Wert“); unter `range`
gilt das je Zeile, und die Liste nennt je Nachweis, ob er über dem Band hält. Eine Größe
unter `uncertain` in der Frage geht vor. `fixed Werkstoff` (der Name der Tabelle) schaltet die
Streuung der Tabelle ab: Die Frage rechnet mit den Nennwerten. `±` hinter einer Formel und
eine streuende Zelle in einer Spalte mit Formeln sind Fehler mit Korrektur. Streuende,
gesetzte und freie Zellen dürfen sich in einer Spalte mischen (`640±40`, `240`, `100..300`, `-`):
Jede Zeile gilt für sich; nur eine Formel- oder Zeilenzelle in derselben Spalte verbietet `±`.

**Freie Zellen.** Eine Zelle darf die Größe in ihrer Zeile frei lassen: `-` (frei, wie der
Kopf es erklärt), Grenzen `12..40`, `12..`, `..40` oder eine Reihe `from (1, 1.5, 2)`; die
Zahlen in der Einheit der Zelle, sonst des Kopfs. In dieser Zeile ist die Größe eine
gewöhnliche Größe (bekannt, gesucht, im Punkt mit einem Wert); in den anderen Zeilen setzt die
Zelle sie, und ein Wert dafür ist doppelt festgelegt. Ein Bereich oder eine Reihe im Kopf
(`m [mm] from (1, 1.5, 2)`, `z [1] integer 1..100`) gilt für alle Zeilen; ein Komma in einer
Liste steht dort in Klammern; `integer` darf im Kopf ohne Bereich stehen, wenn jede Zeile
die Größe setzt oder beidseitig begrenzt (der Bereich der Größe ist dann der aller Zeilen).
Was eine Zelle sein darf, nennt die Meldung zu einer Zelle, die nichts davon ist.

In der Frage gilt für die Zeile, die `known Tabelle = Zeile` wählt und die Größe frei lässt:
`known z = 20` (in den Grenzen der Zelle, sonst „außerhalb“), `range z = 15..20`, `optimize z`
(sucht nur in den Grenzen der Zelle, eingeengt um einen Suchbereich der Frage) und
`find z`. Steht in der Zelle der gewählten Zeile eine Reihe `from (1, 1.5, 2)`, ist `range m`
(auch `range m = 1.5..2`) und `optimize m` eine diskrete Achse über die Werte der Reihe; die
Zeile muss dafür vorher in der Frage stehen (`known Radsatz = klein`). Setzt die gewählte Zeile die Größe, ist ein Wert dafür doppelt festgelegt. Ein Punkt
darf `z = 20` nennen, wenn seine Zeile `z` frei lässt, in den Grenzen der Zelle.

**Spaltengrößen gehören der Tabelle.** Nur die Zeile wird von außen gewählt; die Werte der
Spalten folgen aus ihr und sind nicht einzeln setzbar:

- Ein Punkt, der eine Spaltengröße nennt (`point P: E = 200`), ist ein Lesefehler; die
  Korrektur streicht das Glied. Ein Punktwert, der beim Verschieben einer Größe in einen Kopf
  schon da war, wird dabei entfernt.
- In einer Frage sind `range`, `optimize` und `uncertain` einer Spaltengröße nicht erlaubt.
  `known E = 210` ist es bei einer Zahlspalte auch nicht: die Meldung nennt die Zeile, die
  passt, und die Korrektur setzt `known Werkstoff = S235`. Eine Spalte mit Formelzellen darf
  `known` sein; die gewählte Zeile wird dann rückwärts gelöst.
- Ist die Größe einer Formelspalte bekannt und die Zelle der gewählten Zeile eine Zahl (oder
  ein Ausdruck ohne Größen), ist die Frage überbestimmt: Mit fester Zeile meldet die Prüfung
  einen überzähligen Block, unter `range`/`optimize` über die Tabelle steht die Zeile mit
  dem Grund „überbestimmt“ in der Liste. Hat die Spalte keine Formelzelle (nur Zahlen,
  Streuung, freie Zellen), gilt die Angabe (`known z`, `optimize z`) nur für die Zeilen, die
  die Größe frei lassen; Zeilen, die sie mit einer Zahl setzen, bleiben in der Liste und
  rechnen mit ihrem Wert. So lässt sich ein Katalog mit teils freien, teils gesetzten Zellen
  als Ganzes vergleichen.
- Im Bild der Ebene gibt es keinen Knoten je Spaltengröße: Die Tabelle ist ein Knoten, Linien
  zu ihren Spaltengrößen enden an ihr (nur die Tabelle hat eine Stelle `@ x, y`).
- `find` und `goal` auf einer Spaltengröße sowie ihre Prüfungen bleiben erlaubt.
- **Ein Verlauf als Spalte:** Der Kopf erklärt ihn wie die `quantity`-Zeile
  (`variants Last: q(x) [N/m] "Streckenlast"`); eine eigene `quantity q(x)`-Zeile daneben ist
  `GroesseImKopf`. Eine Zelle ist ein Wert (konstanter Verlauf) oder eine Formel über der
  Laufgröße (`10e3[N/m]*x/1[m]`). `±`, `-`, `a..b` und `from (…)` sind dort ein Lesefehler
  (`ZelleBeiVerlauf`). Randbedingungen stehen außerhalb der Tabelle. `range`, Einfluss und
  Rechengang rechnen je gewählter Zeile wie bei Formelspalten.
- Ein Teil bindet eine Spaltengröße seines Bausteins nicht einzeln (`part s1: Stab (E = Ea)`
  ist ein Lesefehler); zu binden ist die Tabelle (`Werkstoff = Werkstoff`). Gibt es außen
  eine gleichnamige Tabelle, bietet die Korrektur genau das an.
- Die Auskunft zu einer Größe (`GroesseInfo.spalte`) nennt ihre Tabelle und ob die Spalte
  Formeln enthält.

Eine Zelle darf auch eine **Formel** über Größen des Modells sein, mit Funktionen von
Skizzen und Verläufen. Dann gilt die Gleichung `Spalte = Zelle` der gewählten Zeile. Wählt
die Frage die Zeile fest (`known` oder Punkt), gehört nur ihre Zelle zur Frage, ebenso
alles, was nur sie braucht. So schaltet eine Tabelle etwa zwischen Skizzen um, und die Frage
braucht nur die Maße der gewählten:

```text
variants Form: A [mm^2] 0.., I [mm^4] 0..
    Rechteck: area(Rechteck), inertia_x(Rechteck)
    Rohr:     area(Rohr),     inertia_x(Rohr)
    Kreis:    area(Kreis),    inertia_x(Kreis)
```

- Eine Spalte darf Zahlen und Formeln mischen. Eine blanke Zahl gilt auch dann in der
  Einheit der Größe; eine Formel trägt ihre Einheiten selbst und wird wie jede Gleichung
  auf Einheiten geprüft.
- Einfluss, Rechengang und der Vergleich mit anderen Zeilen gehen durch die Zelle der
  gewählten Zeile.

Ohne feste Wahl kann jede Zeile gelten, und die Frage braucht alles, was die Zellen nennen.
Der Vergleich mit anderen Zeilen prüft die Frage je Zeile neu und sagt, was einer Zeile
fehlt. Ein Beispiel ist [`modelle/kragarm_formen.wn`](../modelle/kragarm_formen.wn).

Eine Spalte darf auch eine **andere Tabelle** sein. Ihre Zellen nennen dann Zeilen dieser
Tabelle, und die Zeile der äußeren Tabelle legt die Zeilen der inneren fest. So wird aus
einzelnen Tabellen eine stimmige Ausführung, die mehrere Eigenschaften auf einmal setzt:

```text
variants Ausführung: Form, Werkstoff, t [mm] 0..
    leicht: Rohr,   S355, 2
    schwer: Platte, S235, 10
```

- Gewählt wird nur die äußere Tabelle (`known Ausführung = leicht`, im Punkt
  `Ausführung = leicht`). Eine Tabelle, die Spalte einer anderen ist, selbst zu wählen, ist
  ein Fehler, der auf die äußere zeigt.
- Eine Tabelle ist Spalte höchstens einer anderen, und Tabellen dürfen nicht im Kreis
  Spalten voneinander sein. Ketten über mehrere Stufen sind erlaubt. Ebenso ist eine Größe
  Spalte höchstens einer Tabelle.
- Der Vergleich mit anderen Zeilen wechselt die äußere Tabelle; die inneren wechseln mit.
- Die Tabelle in der Spalte steht in derselben Datei oder demselben Baustein.

Ein Fallblock kann ebenso nach der Zeile einer Tabelle unterscheiden
(`if Form is Rohr: …`); für eine Größe je Zeile ist die Spalte kürzer.

Bis Dezember 2026 hießen Tabellen ohne Spalten `choice Name: a, b` und mit Spalten
`catalog`, die Wahl in der Frage `pick`. Diese Wörter werden nicht mehr gelesen; der Editor
bietet die Umstellung als Korrektur an.

## Punkte

Ein Punkt ist ein benannter Arbeitspunkt: Startwerte für das Rechnen und Bezug für Fragen.

```text
point Beispiel: F = 1000[N], d = 10[mm], Werkstoff = S235
```

Ein `point` in einem Baustein ist ein **Beispielpunkt**: Er nennt nur Größen und
Variantentabellen des Bausteins (auch Pfade in seine Teile, `w.d = 20[mm]`) und ist kein Punkt des
Modells. Setzt die App ein Teil des Bausteins ein, übernimmt sie seine Werte mit dem Namen des
Teils davor (`f1.c = 12[N/mm]`) in den aktuellen Punkt; Werte, die der Punkt schon hat, bleiben.
Verläufe und Laufgrößen stehen nie in einem Punkt, nur ihre Grenzen und Startwerte als
gewöhnliche Größen.

## Bausteine und Teile

Ein **Baustein** ist ein wiederverwendbares Teilnetz mit eigenen Größen und Blöcken.
`port` statt `quantity` macht eine Größe zum Anschluss, an den das Modell außen etwas
anschließt. Ein **Teil** setzt einen Baustein ein. In den Klammern steht, welche Größe innen
welcher Größe außen gleich ist. Die Größen eines Teils heißen danach `teil.name`, etwa `s1.T_ab`.

Von außen ist jede Größe eines Teils erreichbar, auch tief (`g.i.x`, `point P: s1.u = 3`):
Die Klammern eines Teils, Formeln und Punkte dürfen sie nennen. Ein Anschluss ist nur
hervorgehoben: Er ist ein Platz am Rand des Teils im Bild, trägt eine Anschlussart und steht
in der Vervollständigung vor den übrigen Größen.

```text
component Stufe
    port     T_an  [N*m]          "Drehmoment am Ritzel"
    port     T_ab  [N*m]          "Drehmoment am Rad"
    quantity u     [1]            "Übersetzung"
    block Moment: T_ab = u*T_an
end

quantity T_motor  [N*m]          "Motormoment"
quantity T_rad    [N*m]          "Moment am Rad"

part s1: Stufe (T_an = T_motor)
part s2: Stufe (T_an = s1.T_ab, T_ab = T_rad)
```

Bausteine aus anderen Dateien des Modellordners holt `import`, mit ihren Namen oder mit `*`
für alle eigenen Bausteine der Datei:

```text
import "bibliothek/stufe.wn": Stufe, Getriebe
import "lager.wn": *
```

Die andere Datei darf ein ganzes Modell sein, mit eigenen Größen, Blöcken, Punkten und Fragen.
Von ihr zählen nur die genannten Bausteine und die, die diese als Teile brauchen; der Rest der
Datei wird nicht gelesen, auch seine Fehler nicht. Der Pfad gilt relativ zur importierenden
Datei. Eine Datei sieht ihre eigenen Bausteine und die, die sie selbst importiert: Was eine
importierte Datei ihrerseits importiert, muss man mit Namen nochmal holen, wenn man es selbst
als Teil einsetzen will. Mit Namen geht das auch über eine Datei, die den Baustein ihrerseits
importiert; `*` holt nur die eigenen. Dateien, die sich im Kreis importieren, sind ein Fehler.

`Name as Anders` holt einen Baustein unter einem anderen Namen. In der importierenden Datei heißt
er nur so; ihr eigener Baustein `Name` bleibt daneben bestehen:

```text
import "@std/mechanik/translation.wn": Spring as StdSpring, Fixed
```

Ein Pfad, der mit `@name/` beginnt, meint eine Bibliothek; `@std/` ist die mitgelieferte
Standardbibliothek (schreibgeschützt, Version = Version der App). Ein solcher Pfad gilt nicht
relativ zur Datei, `@name/` steht nur am Anfang, und `..` führt nicht aus der Bibliothek heraus.
Dateien einer Bibliothek importieren einander relativ (`import "../werkstoffe/stahl.wn"`).
Die Standardbibliothek liegt im Repo unter `bibliothek/` und wird beim Bauen in die App
eingebettet; ein Ordner `@std` im Projektordner zählt nicht. In der App öffnet sich eine Datei
unter `@std/` nur lesend; „Als Kopie übernehmen“ legt sie (mit dem, was sie relativ importiert)
unter `bibliothek/` im Projektordner ab und stellt die `import`-Zeilen des Projekts auf die Kopie
um. Jede Datei der Standardbibliothek muss den Vertrag in `kern/tests/bibliothek_vertrag.rs`
halten: ohne Fehler und Hinweise lesbar, jede gespeicherte Frage rechnet, Bausteine und ihre
Größen mit Einheit und Beschreibung in `de` und `en`, ein Symbol nennt alle Anschlüsse.
Braucht eine Datei einen Baustein, den die gelesene unter einem Alias holt, selbst unter seinem
eigenen Namen (als Teil eines anderen ihrer Bausteine), und hat die gelesene Datei einen eigenen
Baustein dieses Namens, ist das der Fehler „Baustein steht in zwei Dateien“.

### Eigene Bibliotheken

Eigene Bibliotheken bindet ein Projekt über die Datei `wirknetz.toml` an der Wurzel des
Projektordners ein; sie ist wahlweise vorhanden. Es gibt keine globalen Suchpfade: Welche
Bibliotheken ein Projekt nutzt, steht im Projekt selbst.

```toml
# Bibliotheken dieses Projekts. Dateien sprechen sie als @name/… an.
[libraries]
hydraulik = { path = "../hydraulik" }
werkstatt = { path = "C:/Users/quentin/wirknetz/werkstatt" }
```

Eine Bibliothek ist ein Ordner mit `.wn`-Dateien (auch in Unterordnern, ohne versteckte).
Dateien des Projekts schreiben `import "@hydraulik/ventile.wn": Drossel`. Der Name ist ein
Bezeichner aus Buchstaben, Ziffern und `_`; `std` ist reserviert. `path` gilt relativ zum Ordner
von `wirknetz.toml` oder absolut, `/` und `\` trennen beide. Bekannt ist nur `path`; `git` und
`rev` sind für später vorgesehen und bis dahin eine Meldung. Ein Fehler in der Datei (Syntax,
Name, fehlender Ordner, unbekannter Schlüssel) ist eine Meldung mit Zeile und Spalte und
verhindert nichts: Es gelten die gültigen Einträge.

Dateien einer eigenen Bibliothek sind im Projekt schreibgeschützt wie `@std/`; zum Ändern die
Bibliothek als eigenes Projekt öffnen oder „Als Kopie übernehmen“. Ändert sich eine Datei der
Bibliothek auf der Platte, liest die App neu. Liegt der Ordner einer Bibliothek im Projektordner,
zählen seine Dateien nur unter `@name/…`. Eine Bibliothek darf `@std/` und sich selbst relativ
importieren; eine andere benannte Bibliothek nur, wenn das Projekt sie auch nennt. Nennt eine
`import`-Zeile eine Bibliothek, die das Projekt nicht kennt, sagt die Meldung, wie man sie
einträgt, und die Korrektur bietet dieselbe Datei in einer bekannten Bibliothek an.

### Anschlussarten mit Fluss

Ein physikalischer Anschluss sind oft mehrere Größen (Weg und Kraft, Spannung und Strom, sieben
Werkstoffkennwerte). Eine **Anschlussart** fasst sie zusammen; sie steht auf oberster Ebene einer
Datei und lässt sich importieren wie ein Baustein:

```text
connector Flange
    quantity s [mm] -1000..1000 "Weg"
    flow     F [N]              "Kraft in den Baustein"
end

component Spring
    port a: Flange "linkes Ende"
    port b: Flange "rechtes Ende"
    quantity c [N/mm] "Federsteifigkeit"
    block Balance: a.F + b.F = 0
    block Hooke:   b.F = c*(b.s - a.s)
end

part f1: Spring
part f2: Spring (a = f1.b)
part f3: Spring (a = f1.b, b = f2.b)    # f3 parallel zu f2
```

- In einer Art stehen nur `quantity` und `flow`. `flow` hat immer ein Vorzeichen: ohne Bereich
  gilt `..`, ein positiver Bereich ist ein Fehler. Eine Art ohne `flow` ist ein reines Bündel
  (etwa ein Werkstoff): eine Linie im Bild, alle Glieder gleichgesetzt.
- `port a: Flange` legt im Baustein die Glieder `a.s` und `a.F` an. Von außen heißen sie
  `f1.a.s`; sie zählen als Teil des Anschlusses und dürfen in Blöcken und Übergaben stehen.
  Eine Variantentabelle darf sie als Spalten haben (`variants Grade: m.E, m.Re`).
- `(a = f1.b)` verbindet zwei Anschlüsse gleicher Art, sonst ist es ein Fehler, der beide Arten
  nennt. Einzelne Glieder binden geht weiter (`a.s = x`). Ein Anschluss des umgebenden
  Bausteins darf innen gebunden werden (`part inner: Spring (a = a)`).
- Alle Anschlüsse, die so zusammenhängen, bilden einen **Knoten**: Die `quantity`-Glieder sind
  dieselbe Größe, je `flow`-Glied gilt „Summe null“. Ein Anschluss des umgebenden Bausteins
  zählt mit umgekehrtem Vorzeichen, sein Fluss wird nach außen durchgereicht. Der Kern legt
  die Summen als innere Blöcke an; im Bild stehen sie nicht einzeln.
- Ein Anschluss ohne Verbindung bekommt **keine** Gleichung: Sein Fluss ist eine gewöhnliche
  Größe der Frage (`known f2.b.F = 100[N]` ist dann die Last). Die Bauhinweise nennen ihn
  „offen“ und bieten an, den Fluss null zu setzen; das schreibt einen gewöhnlichen Block hinter
  die Zeile des Teils: `block f2_b_frei: f2.b.F = 0`.
- Glieder dürfen über einer **geteilten Laufgröße** verlaufen (`quantity s(Time) [mm]`,
  `flow F(Time) [N]`, siehe „Geteilte Laufgrößen“). Dann sind `a.s` und `a.F` in jedem Teil
  Verläufe über derselben Zeit, und die Knotensummen gelten für alle Stellen. In Blöcken
  stehen die Pfade wie jeder Verlauf: `m*der(a.s, 2) = a.F`, `a.s(0) = s_0`,
  `der(a.s)(0) = v_0`, außen `max(k.b.s)`. Ein Glied über einer eigenen Laufgröße geht nicht.

### Symbol eines Bausteins

Wie ein Teil im Bild aussieht, steht als Metadatum im Baustein: die Formen als Liste
`symbol: [ … ]` in einem Block `{ … }` vor `end`, die Lage eines Anschlusses als `pin: x, y`
an seiner `port`-Zeile. Einen Abschnitt `symbol … end` gibt es nicht mehr. Die
Koordinaten sind ganze Zahlen von −100 bis 100, `y` zeigt nach unten. `{name}` setzt den
Namen des Teils ein, `{component}` den des Bausteins, `{x}` den Wert der Größe `x`.

```text
component Rohr
    port Q   [m^3/s]  "Durchfluss"  {pin: -60, 0}
    port dp  [Pa]     "Druckabfall"  {pin: 60, 0}
    {
        symbol: [
            rect(-60, -10, 60, 10)
            text(0, -30, 14, "{name}")
        ]
    }
end
```

Formen sind `rect(x0, y0, x1, y1)`, `ellipse(x, y, rx, ry)`, `line(x, y, …)`, `polygon(x, y, …)`
und `text(x, y, höhe, "Text")`; `rect`, `ellipse` und `polygon` wahlweise mit `filled` als
letztem Argument. Eine Liste mit mehr als einer Form steht abgesetzt, je Form eine Zeile.
Ein `pin` an einer anderen Zeile als einer `port`-Zeile eines Bausteins gibt einen Hinweis.

## Platz und Metadaten

Am Ende der Kopfzeile eines Elements, das im Bild ein Knoten ist (`quantity`, `port`,
`block`, `part`, `domain`, `variants`, `cases`, `steps`, `curve` und Werkzeuge wie
`sketch`), stehen in dieser Reihenfolge und beide wahlweise der Platz, die Metadaten und
ein Kommentar:

```text
<Element> <Beschreibung>  @ x, y  {Schlüssel: Wert; Schlüssel: Wert}  # Kommentar
```

```text
quantity F   [N]                 "Last"         @ 40, 480
quantity A   [mm^2] = pi*d^2/4   "Querschnitt"  @ 200, 400
block Spannung: sig = F/A                       @ 200, 480
block Nachweis: sig <= sig_zul                                    # ohne Platz: automatisch
part s1: Stufe (T_an = T_motor)                 @ 400, 300 {rotate: 90}
```

**`@ x, y`** ist die Mitte des Knotens im Bild seiner Ebene: zwei ganze Zahlen im
10er-Raster (auch negativ), `y` nach unten. Leerraum um `@` und nach dem Komma ist frei.
Ohne `@` ordnet die App den Knoten selbst an.

**`{…}`** trägt weitere Eigenschaften als `Schlüssel: Wert`, kurz in der Zeile mit `;`
getrennt, lang abgesetzt mit einem Paar je Zeile (der Block darf über mehrere Zeilen gehen):

```text
part R1: Resistor (p = U1.p, n = C1.a)  @ 300, 120 {
    rotate: 90
    mirror: yes
    label: below        # Beispiel für später
}
```

Ein Wert ist eines von dreien:

- Zahlen, Wörter und Texte in `"…"`, mit Komma getrennt (`pin: -100, 0`, `label: below`);
- ein Block `{ … }` aus Paaren;
- eine Auflistung `[ … ]` aus Objekten `name(Argumente)`, wahlweise mit einem Block dahinter
  (`rect(-50, -15, 50, 15)`, `text(0, -35, 16, "{name}") {color: red}`). Inline trennt ein
  Komma die Einträge, abgesetzt das Zeilenende.

Jeder Schlüssel steht in einem Block einmal. `@`, `{` und `[` in `"…"` zählen nicht; der
Anhang beginnt am ersten `@` oder `{` außerhalb von Anführungszeichen und stört so weder
Formel noch Beschreibung.

Bekannt sind `rotate` (Drehung im Uhrzeigersinn: 0, 90, 180, 270) und `mirror` (`yes` oder
`no`, links und rechts vor der Drehung getauscht). Ein anderer Schlüssel bleibt stehen und
gibt nur einen Hinweis. Ein kaputter Wert eines bekannten Schlüssels, ein doppelter
Schlüssel, ein `@` ohne zwei ganze Zahlen, ein Platz außerhalb des Rasters und eine nicht
geschlossene Klammer geben je einen Hinweis an dieser Stelle mit Korrektur (entfernen,
aufs Raster runden, Klammer schließen); das Element gilt weiter. Ein Anhang an einer Zeile,
die kein Knoten ist (`point`, `import`, Zeilen in `question`), ist ein Fehler; die Korrektur
entfernt ihn. Eine Klammer, die vor einer Leerzeile oder dem Dateiende offen bleibt, endet
dort.

`component`, `connector` und die Datei tragen ihre Metadaten als eigenen Block in ihrem
Inneren, eine Zeile, die mit `{` beginnt (höchstens einen):

```text
component Resistor
    quantity R [Ohm] 0.. "Widerstand"

    {
        symbol: [rect(-50, -15, 50, 15)]
    }
end
```

**Der Formatierer** (Speichern) hält Anhänge lesbar: Innerhalb einer Gruppe untereinander
stehender Zeilen beginnen die Anhänge in einer gemeinsamen Spalte, zwei Leerzeichen hinter
der längsten Zeile (Zeilen, die dadurch über 100 Zeichen kämen, bleiben aus der Spalte).
Ein Anhang bis 40 Zeichen steht in der Zeile, ein längerer wird abgesetzt: ein Paar je Zeile,
eingerückt, `}` allein. Die Reihenfolge ist `rotate`, `mirror`, `pin`, dann der Rest. Vorgaben
(`rotate: 0`, `mirror: no`) und ein leerer Block verschwinden. Der Block von `component`,
`connector` oder der Datei wandert ans Ende vor `end` (die Datei: ans Ende), mit Leerzeile
davor. Ein Anhang, den der Formatierer nicht verlustfrei umschreiben kann (doppelter
Schlüssel, offene Klammer, kaputter Platz), bleibt zeichengenau.

**Ändern per Befehl** (`Quelltext`): `setze_bildplatz` und `entferne_bildplatz` ändern genau
die Zeile des Elements, `setze_bildplaetze` mehrere in einem Zug oder gar nicht,
`setze_schluessel` und `entferne_schluessel` einen Schlüssel, `entferne_bildplaetze` alle
Plätze, Drehungen und Spiegelungen einer Ebene. Ein unlesbarer Anhang wird nicht angefasst
(`Aenderungsfehler::AnhangUnlesbar`). Umbenennen und Entfernen eines Elements nehmen den
Anhang mit, Namen innerhalb des Anhangs werden nicht umbenannt. `Metadaten::anhangsstellen`
nennt Zeile, Spalte und letzte Zeile jedes Anhangs zum Ausgrauen und Falten. Die
Vervollständigung bietet nach `{` die Schlüssel und nach `rotate:` oder `mirror:` die Werte.

**Metadaten ändern nie eine Rechnung.** Der Kern liest sie, reicht sie durch
(`Gelesen::metadaten`) und prüft nur ihre Form.

## Anordnung im Bild

Ohne `@` ordnet die App das Bild selbst aus den Beziehungen der Elemente an: derselbe Text
gibt dasselbe Bild. Einen Abschnitt für eine eigene Anordnung gibt es nicht; ein alter
Abschnitt `layout` ist ein Lesefehler und wird von Hand entfernt. Ein Knoten mit `@` steht
an diesem Platz (siehe „Platz und Metadaten“).

Wie feste und automatische Knoten zusammenleben (`dienst/src/anordnung/fest.rs`):

1. Die Ordnung läuft wie ohne `@` über **alle** Knoten; feste nehmen dabei ihren Platz in
   der Spalte weiter ein. Ein Knoten, der seinen automatischen Platz als `@` bekommt, bewegt
   nichts; zieht man einen weg, bleibt jeder andere stehen.
2. `rotate` und `mirror` gelten für jeden Knoten (die App meldet sie am Knoten). Bei einem
   Teil mit Symbol wählt die Anordnung im Schaltplan nur für Teile ohne Angabe selbst; die
   Plätze des Symbols liegen nach der Drehung.
3. Ein Knoten mit `@` sitzt mit der Mitte genau dort, auch bei negativen Zahlen.
4. Ein automatischer Knoten, der nun unter einem anderen läge, weicht auf den nächsten
   freien Rasterplatz aus.
5. Eine Linie, deren Ende sich gegen die freie Anordnung bewegt hat, wird frei rechtwinklig
   im Raster (10 Einheiten) verlegt (`dienst/src/anordnung/frei.rs`): nicht durch Kästen,
   wenige Knicke, gemeinsame Stämme je Netz mit Knotenpunkten. Findet die Suche in ihrem
   Rahmen keinen Weg, läuft die Linie mit einem Knick in der Mitte.
6. Bei Größe und Block wandern die Seiten, an denen die Linien ansetzen, mit `rotate` und
   `mirror` (Schrift bleibt aufrecht).

Die App schreibt diese Angaben über Befehle (`dienst/src/befehl/platz.rs`), jeder mit
Rückweg im Text: `PlatzSetzen` (rundet aufs 10er Raster, mehrere Elemente in einem Zug),
`Drehen`/`Spiegeln` (ausgehend von der im Bild gezeigten Lage), `PlatzFreigeben` (nimmt
`@`, `rotate`, `mirror` zurück) und `PlatzFesthalten` (schreibt die gerade gezeigten
Plätze) für eine Auswahl oder die ganze Ebene. `TeilAnlegen` nimmt optional einen Platz mit.

Ein Werkzeug wie eine Skizze ist im Bild ein Knoten, verbunden mit den Größen, die seine
Bedingungen nennen, und den Blöcken, die seine Ergebnisse (`area(Profil)`) oder Koordinaten
(`Profil.C.y`) nutzen. Seine inneren Größen und Blöcke erscheinen nicht einzeln.

## Gespeicherte Fragen

Ein Modell bringt seine Fragen mit. Jede Zeile im Abschnitt `question … end` beginnt mit einem
Fragewort. Alle Wörter dürfen mehrfach stehen, die Reihenfolge ist frei.

```text
question Auslegung "Balken für gegebene Seilkraft auslegen"
    known  S = 50e3[N], L = 0.2[m], c = 0.01[m], Werkstoff = S235
    find   b, h
    checks Spannungsnachweis, Mindestbreite
    start  Bezug
end
```

| Wort | Bedeutung |
| --- | --- |
| `known` | Größen mit Wert, die feststehen, und gewählte Zeilen von Variantentabellen (`Werkstoff = S235`) |
| `fixed` | bekannte Größen, die in dieser Frage fest bleiben: kein Schieber, nicht im Einfluss: `fixed g, rho` |
| `uncertain` | bekannte Größe, die in einer Spanne streut (Werkstoffkennwert, Reibwert); die Antwort zeigt das Band: `uncertain E = 200e9..215e9[Pa], mu = 0.1..0.2` |
| `find` | Größen, die die Antwort liefern soll |
| `range` | bekannte Größe, die statt eines Werts eine Spanne durchläuft: `range Q = 1000..5000[kg/h]`; oder diskrete Achsen, deren Kombinationen alle gerechnet werden (siehe unten) |
| `checks` | Ungleichungen (oder ganze mehrzeilige Blöcke), deren Auslastung die Antwort zeigt |
| `start` | Punkt mit Startwerten |
| `block`, `cases`, `steps`, `curve` | Zusatzblöcke, die nur in dieser Frage gelten; Größen legt das Modell an |
| `goal` | für die Suche nach dem Besten: `goal m min` oder `goal P max` |
| `optimize` | Größen, die die Suche verändern darf, wahlweise mit Suchbereich: `optimize b 0.03..0.1[m], h`; dazu diskrete Achsen, die die Suche aufzählt (siehe unten) |
| `designcase` | weiterer Auslegungsfall mit abweichenden Werten: `designcase schwer: S = 80e3[N]` |

Ein Fehler in einer Frage macht nie das Modell unlesbar. Nur die Frage fällt weg.

### Diskrete Achsen: Variantentabellen und ganze Zahlen

Unter `range` und `optimize` dürfen auch Variantentabellen und Größen mit Wertemenge
(`integer`, `from …`) stehen. Jede ist eine diskrete Achse:

```text
range    Form, Werkstoff = S235, S355      # alle Zeilen; nur diese Zeilen
range    n_R = 2..6                        # die ganzen Zahlen der Spanne
optimize Werkstoff, Radsatz = "DRS 250", "DRS 315", n_R = 2..8, h 0.8..1.5[m]
```

- Eine Tabelle ohne `=` läuft über alle Zeilen in Tabellenreihenfolge, mit `= Zeile, Zeile`
  über diese. Glieder hinter einer Teilmenge ohne `=` und ohne `..` sind weitere Zeilen; eine
  Achse nach einer Teilmenge beginnt darum mit `=` oder in einer neuen Zeile. Steht dort der
  Name einer Tabelle oder Größe (`range Werkstoff = S235, S355, Form`), sagt der Hinweis das,
  und ein Klick setzt `Form` in eine eigene Zeile `range Form`.
- Eine Größe mit Wertemenge läuft über ihre Werte in der Spanne, ohne Spanne über alle.
- Nur freie Tabellen sind Achsen. Eine Tabelle, die Spalte einer anderen ist, folgt aus deren
  Zeile; unter `range` oder `optimize` nennt der Hinweis die äußere Tabelle.
- Eine Achse steht unter höchstens einem der Wörter `known`, `range`, `optimize`.
- `range` rechnet jede Kombination; die letzte Achse läuft am schnellsten. Höchstens
  20 000 Kombinationen. Eine stetige Größe unter `range` zusammen mit diskreten Achsen ist
  noch nicht unterstützt.
- `optimize` zählt bis zu 2 000 Kombinationen auf und sucht in jeder das Beste über die
  stetigen optimierten Größen, alle Auslegungsfälle wie sonst. Die Antwort ist eine
  Rangliste: die zulässigen nach dem Ziel, dann die unzulässigen nach ihrer größten
  Verletzung, dann die ohne Lösung mit Grund; bei Gleichstand die Tabellenreihenfolge. Ohne `goal` (nur mit
  diskreten Achsen erlaubt) gilt die erste Kombination, deren Nachweise alle halten:
  „das nächstgrößere Lager, das hält“.
- Fehlt einer Kombination etwas (eine Zeile braucht eine Größe, die die Frage nicht kennt),
  steht sie mit diesem Grund in der Antwort; die anderen rechnen.

## Werkzeuge und Skizzen

Manche Blöcke bearbeitet die Oberfläche in einem eigenen Werkzeug statt als Formel. Im Text
ist jedes ein Abschnitt derselben Form: `<wort> Name [Einheit] "Beschreibung" … end`. Für
alle gilt: Zahlen, die nur die Zeichenlage angeben, sind keine Bedingungen. Bezüge auf
Größen des Modells sind Formeln mit Einheitenprüfung. Ergebnisse stehen als Funktion
`f(Name)` in Formeln, innere Größen als `Name.teil.größe`. Ein Werkzeug darf in einem
Baustein stehen.

Das erste Werkzeug ist die ebene Skizze:

```text
sketch Profil [mm] "Winkel"
    point A 0, 0
    point B 60, 0
    point M 30, 20
    point R 40, 20
    line A B
    arc M R B
    construction circle M R
end
```

| Zeile | Bedeutung |
| --- | --- |
| `point P x, y` | Punkt mit seiner Zeichenlage (`x` nach rechts, `y` nach oben); die Koordinaten heißen `Profil.P.x`, `Profil.P.y` |
| `line P Q` | Strecke |
| `arc M P Q` | Kreisbogen um `M` von `P` nach `Q` gegen den Uhrzeiger |
| `circle M P` | Kreis um `M` durch `P` |
| `construction …` | Hilfselement, zählt nicht zur Fläche |

Bedingungen legen die Skizze fest. Rechts vom `=` steht eine Formel über Größen des Modells
oder eine Zahl mit Einheit (`distance A B = b`, `radius M R = 5[mm]`). Ein Bezug auf ein
Element sind seine Punkte: zwei für eine Gerade (`A B`) oder einen Kreis (`M R`), drei für
einen Bogen (`M P Q`). Mehrere Bezüge trennt ein Komma.

| Zeile | Bedeutung |
| --- | --- |
| `fix P = x, y` | Punkt fest |
| `coincident P Q` | Punkte fallen zusammen |
| `on P, A B` / `on P, M R` | Punkt auf der Geraden / auf dem Kreis |
| `horizontal A B`, `vertical A B` | waagerecht / senkrecht |
| `parallel A B, C D`, `perpendicular A B, C D` | parallel / rechtwinklig |
| `tangent A B, M R` / `tangent M R, N S` | Gerade berührt Kreis / Kreise berühren sich (außen oder innen wie gezeichnet) |
| `equal A B, C D` / `equal M R, N S` | gleich lang / gleicher Radius |
| `symmetric P Q, A B` | `P` und `Q` spiegelbildlich zur Geraden `A B` |
| `midpoint P, A B` | `P` liegt in der Mitte der Strecke `A B` |
| `distance P Q = e` | Abstand zweier Punkte |
| `distance P, A B = e` | Abstand Punkt–Gerade (auf der Seite wie gezeichnet) |
| `distance A B, C D = e` | `C D` parallel zu `A B` im Abstand `e` |
| `distance_x P Q = e`, `distance_y P Q = e` | `Q.y - P.y = e` / `Q.z - P.z = e` |
| `angle A B, C D = a` | Winkel von `A B` nach `C D` gegen den Uhrzeiger |
| `radius M R = r`, `diameter M R = d` | Radius / Durchmesser eines Kreises oder Bogens |

Was die Bedingungen von der Lage der ganzen Skizze freilassen, bleibt wie gezeichnet: Ohne
`fix` liegt der erste Punkt fest, ohne Bedingung zur Richtung (`horizontal`, `vertical`,
`distance_x`, `distance_y` oder zwei `fix`) die Richtung der ersten Strecke. Ebenso bleibt der
Winkel eines Randpunkts wie gezeichnet, der nur seinen Kreis trägt (`circle M R` mit
höchstens `radius`, `diameter`, `equal` oder `tangent` über den Kreis). Der Löser
startet an der Zeichenlage und bleibt auf dem Ast, der ihr am nächsten liegt; findet er
keine Lösung, nennt die Meldung die Bedingungen, die verletzt bleiben. Fehlen Bedingungen,
nennt ein Hinweis die Punkte, die noch frei sind; eine Bedingung, die schon aus früheren
folgt oder ihnen widerspricht, bekommt einen Hinweis an ihrer Zeile.

Was von geschlossenen Konturen umschlossen ist, ist Fläche; eine Kontur in einer anderen
ist ein Loch (gerade/ungerade). Hilfselemente (`construction`) zählen nicht. Eine offene
Kette ist ein Hinweis und zählt nicht zur Fläche, wie beim Zeichnen; ohne geschlossene
Kontur hat die Skizze keine Ergebnisse, `area(Profil)` ist dann ein Fehler an der Formel.
Ein Punkt mit mehr als zwei Kanten und sich kreuzende Konturen sind Fehler. Die
Querschnittswerte sind exakt (Randintegrale über Strecken und Bögen) und stehen als
Funktionen in Formeln, in der Einheit der Skizze hoch der passenden Potenz:

| Funktion | Bedeutung |
| --- | --- |
| `area(S)`, `perimeter(S)` | Fläche, Umfang aller Konturen |
| `centroid_x(S)`, `centroid_y(S)` | Schwerpunkt |
| `inertia_x(S)`, `inertia_y(S)`, `inertia_xy(S)` | Flächenmomente um den Schwerpunkt (`inertia_x` = ∫y² dA) |
| `inertia_1(S)`, `inertia_2(S)` | Hauptträgheitsmomente |
| `section_modulus_x(S)`, `section_modulus_y(S)` | Widerstandsmomente zur äußersten Faser |
| `distance(S.A, S.B)` | Abstand zweier Punkte |

Schwerpunkt und Flächenmomente nehmen als zweites Argument einen Punkt der Skizze und gelten
dann um ihn statt um den Schwerpunkt: `inertia_x(S, A)` ist das Flächenmoment um die
waagrechte Achse durch `A` (Steiner), `centroid_x(S, A)` der Abstand des Schwerpunkts von `A`
in x, `inertia_1(S, A)`, `inertia_2(S, A)` die Hauptmomente um `A`. Der Punkt darf auch
`S.A` heißen. Widerstandsmomente, Fläche und Umfang nehmen keinen Punkt.

Punktkoordinaten heißen `S.A.x`, `S.A.y`. Die Fragerichtung ist frei: Aus `inertia_x`
gegeben lässt sich etwa die Wanddicke suchen (`modelle/rechteckrohr.wn`).

## Messdaten

Für den Abgleich mit Messungen nimmt eine Datenreihe Spalten und Zeilen auf. Eine Zelle darf
ihre eigene Unschärfe tragen.

```text
data Versuch: F, s
uncertainty Versuch: 5, -
row Versuch: 100, 0.002
row Versuch: 200, 0.0041±0.0002
```

## Beispiele

Der Ordner [`modelle/`](../modelle) enthält Beispielmodelle (Brückenkran, Seilkraft-Messgerät,
Getriebestufen und eine Kette aus Getriebestufen). Kleinere Modelle für einzelne Formen
liegen in [`pruefung/modelle/`](../pruefung/modelle).

Die vollständige und verbindliche Beschreibung steht in den Kommentaren des Kerns, vor allem
in `kern/src/lesen.rs` (Größen, Blöcke, Tabellen, Bausteine), `kern/src/frage.rs` (Fragen)
und `kern/src/symbol.rs` (Symbole).

## Deutsche Schlüsselwörter (bis Dezember 2026)

Bis Dezember 2026 waren die Schlüsselwörter deutsch. Sie werden nicht mehr gelesen;
`werkzeuge/auf_englisch.py` stellt alte Dateien nach dieser Tabelle um und lässt Namen,
Beschreibungen, Kommentare und Text in Anführungszeichen unverändert.

| Deutsch | Englisch | Deutsch | Englisch |
| --- | --- | --- | --- |
| `groesse` | `quantity` | `frage` | `question` |
| `anschluss` | `port` | `bekannt` | `known` |
| `auswahl` | `variants` | `gesucht` | `find` |
| `katalog` | `variants` | `bereich` | `range` |
| `faelle` | `cases` | `nachweise` | `checks` |
| `wenn` / `sonst` | `if` / `else` | `wahl` | `known` |
| `stufen` | `steps` | `ziel` | `goal` |
| `bis` / `je` | `upto` / `per` | `kleinstes` / `groesstes` | `min` / `max` |
| `kennlinie` | `curve` | `optimiere` | `optimize` |
| `ueber` | `over` | `lastfall` | `designcase` |
| `baustein` | `component` | `bild` | (entfallen) |
| `teil` | `part` | `rechteck` | `rect` |
| `nutze` | `import` | `linie` | `line` |
| `ende` | `end` | `vieleck` | `polygon` |
| `punkt` | `point` | `gefuellt` | `filled` |
| `daten` | `data` | `{baustein}` | `{component}` |
| `unschaerfe` | `uncertainty` | `abhaengig` | `depends` |
| `zeile` | `row` | `waage` | `balance` |
| `staerke` | `scaling` | `ist` / `und` / `oder` | `is` / `and` / `or` |
| `ganz` | `integer` | `aus` | `from` |

`block`, `symbol`, `start`, `ellipse` und `text` bleiben, wie sie sind.
