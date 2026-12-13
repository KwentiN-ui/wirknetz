# Bedienung

Nach dem Start (siehe [README](../README.md#bauen-und-starten)) zeigt
<http://127.0.0.1:3000> die Modelle des Ordners. Jedes Modell öffnet sich in der
**Werkbank**. Sie hat zwei Vorwahlen, **Bauen** und **Fragen**, und vier Felder: links eine
Spalte, in der Mitte das Modell, rechts eine hohe Spalte und unten eine breite Zeile. Jedes
Feld lässt sich zuklappen, die Breiten lassen sich ziehen.

Alles, was die Ansicht zeigt (Vorwahl, Ebene, Frage, gewählter Reiter), steht in der Adresse.
Ein Link oder ein Lesezeichen bringt also genau diesen Stand zurück.

**Strg+K** öffnet die Suche über allen Größen, Blöcken, Teilen und Dateien. Die Suche ist
unscharf, kleine Tippfehler macht sie mit. In einer Frage nimmt sie den Treffer direkt als
gesucht, bekannt oder Nachweis auf.

## Bauen

![Bauen im Bild](bilder/02_bauen_im_bild.png)

Links liegen die Dateien des Modellordners, mit Fehlerzahl je Datei und den Teilen einer
Datei als Unterpunkten. In der Mitte stehen drei Ansichten derselben Datei:

- **Ebene**: das Bild des Modells. Größen sind runde Kästen, Blöcke eckige, Nachweise
  farbig, Teile zeigen das Symbol ihres Bausteins. Gebaut wird mit Gesten:
  - Doppelklick auf die freie Fläche legt eine Größe an, `T` ein Teil.
  - Einen Punkt am Rand eines Kastens auf einen anderen ziehen verbindet die beiden.
  - Den Platz eines Anschlusses am Teil auf eine Größe ziehen übergibt sie an das Teil.
  - Ziehen verschiebt. Mit Umschalt oder einem Rahmen wählt man mehrere Elemente, die sich
    dann zu einem Baustein zusammenfassen lassen.
  - `Entf` entfernt, **Strg+Z** nimmt jede Änderung zurück.
  - Ein Doppelklick auf ein Teil öffnet seine Ebene. Die Leiste über dem Bild führt zurück.
  - „Aufräumen“ ordnet das Bild neu an.
- **Code**: der Text der Datei in einem Editor mit Vorschlägen beim Tippen,
  Unterstreichungen an Fehlern samt Korrekturvorschlag und einer **Kurzreferenz** des
  Formats zum Einfügen. Gespeichert wird nach einer Tipp-Pause, sobald der Text keinen
  eigenen Fehler mehr hat.
- **Punkte**: eine Tabelle mit den Größen als Zeilen und den Punkten des Modells als
  Spalten. Darunter stehen die Kataloge mit ihren Zeilen. Zellen, Zeilen und Spalten lassen
  sich direkt ändern.

Rechts zeigt **Eigenschaften** das gewählte Element: Name, Einheit, Art, Bereich, Formel. Ohne
Wahl steht dort eine Bilanz der Ebene (wie viele Größen, Gleichungen und Nachweise, wie viele
Werte vorzugeben sind). Unten nennen die **Meldungen** Fehler und Hinweise vom Bauen, jeweils
mit einem Sprung an die Stelle.

Alles, was die Oberfläche ändert, landet als Text in der `.wn`-Datei. Umgekehrt übernimmt die
Werkbank Änderungen an der Datei von außen sofort.

## Fragen

![Eine Frage mit Antwort](bilder/06_gespeicherte_frage.png)

Eine Frage sagt, welche Größen **bekannt** (mit Wert) und welche **gesucht** sind, und welche
**Nachweise** die Antwort prüfen soll. So stellt man sie:

- links in der Spalte **Frage**: Größe suchen, Rolle wählen, Wert eintragen,
- oder im Bild eine Größe anklicken,
- oder über **Strg+K**,
- oder aus den Vorschlägen, wenn das Modell gespeicherte Fragen mitbringt.

Unter jedem bekannten Wert liegt ein **Schieber**. Damit verschiebt man den Arbeitspunkt
stufenlos und sieht die Antwort sofort mitlaufen. „Frage speichern“ schreibt die Frage als
Abschnitt `question` in die Datei, „als Punkt speichern“ legt den Stand als Punkt ab.

Fehlt der Frage etwas oder ist sie überbestimmt, sagt wirknetz, was fehlt oder zu viel ist,
und schlägt vor, welche Größe man noch bekannt geben könnte.

### Die Antwort

Oben stehen die gesuchten Werte und der **maßgebende Nachweis**. Im Bild stehen die Werte an
den Größen, an jedem Nachweis ein Balken mit seiner Auslastung. Rechts gibt es fünf Reiter:

| Reiter | Inhalt |
| --- | --- |
| **Einfluss** | Matrix der lokalen Exponenten: Um wie viel Prozent ändert sich jede gesuchte Größe, wenn ein Eingang um 1 % steigt? Das ist der Kern der Intuition: Was groß ist, treibt das Ergebnis. |
| **Nachweise** | Auslastung jedes Nachweises; 100 % ist die Grenze. |
| **Rechengang** | Wie die Zahl entsteht, Block für Block mit eingesetzten Werten und dem Potenzgesetz am Arbeitspunkt. |
| **Bestes** | Vorschlag der Optimierung: Ziel und erlaubte Größen stehen in der Frage unter „Optimierung“, alle Nachweise werden eingehalten, auch über mehrere Auslegungsfälle. |
| **Rechnung** | Was gerechnet wurde: Ausschnitt des Modells, Startwerte, gewählte Fälle, Hinweise. |

Unten zeigt der **Verlauf** eine gesuchte Größe über einem Eingang, mit den Grenzen der
Nachweise als Flächen. Den Punkt im Verlauf kann man ziehen. Den Verlauf öffnet ein Klick auf
eine Zeile in „Einfluss“ oder auf eine bekannte Größe.

Die Ansicht **Rechenweg** in der Mitte zeigt den Ausschnitt des Modells, den die Frage
braucht: von den bekannten Größen links Schritt für Schritt zu den gesuchten.

### Streuung und Bereiche

![Streubereich](bilder/07_streubereich.png)

Ist eine Größe im Modell `unsicher`, zeigt die Antwort zu jedem Wert, wie weit er streut, und
in „Einfluss“, welcher Eingang wie viel zur Streuung beiträgt. Ein Nachweis ist dann
entweder sicher, nur am Wert oder gar nicht erfüllt.

![Frage über einen Bereich](bilder/08_frage_ueber_bereich.png)

Eine bekannte Größe kann statt eines Werts einen **Bereich** bekommen (Rolle „über
Bereich“). wirknetz sucht dann die schlechteste Stelle jedes Nachweises im ganzen Bereich.
„dorthin“ setzt den Arbeitspunkt an diese Stelle.

### Kataloge und ganze Zahlen

Hat eine Frage einen Katalog (Werkstoff, Normteil), rechnet wirknetz jede Zeile durch und
zeigt das Ergebnis je Zeile, oder man wählt eine Zeile fest. Größen, die nur ganze Werte oder
Werte einer Reihe annehmen, rechnet die Antwort stetig und nennt die Nachbarn.

### Frühe Auslegung

Besteht ein Modell noch aus `abhaengig`, `waage` und `staerke` statt Formeln, zeigt die
Antwort Tendenzen (steigt oder fällt) statt Zahlen und sagt, was für Zahlen noch fehlt.

## Abgleich mit Messdaten

Hat ein Modell eine Datenreihe (`daten`), führt „Abgleich mit einer Datenreihe“ in der Frage
zu einer eigenen Seite. Dort legt man fest, welche Spalten gemessen und welche Größen
anzupassen sind, und wirknetz passt diese Größen an die Messungen an.
