# Bedienung

Nach dem Start (siehe [README](../README.md#installieren)) öffnet wirknetz den zuletzt
geöffneten Projektordner oder zeigt die Startseite: „Projekt öffnen“ und die zuletzt
geöffneten Ordner. Ein Projekt ist ein Ordner mit `.wn`-Dateien. Oben in der Kopfleiste
stehen das Projekt, die offene Datei (Klick oder **Strg+O** wählt eine andere oder legt eine
neue an; Rechtsklick auf eine Datei oder **F2** benennt sie um, ein Pfad mit `/` verschiebt
sie in einen Ordner, jede `import`-Zeile im Projekt zieht mit, **Strg+Z** macht es rückgängig)
und der Umschalter Deutsch/Englisch. Jede Datei öffnet sich in der **Werkbank**. Sie hat zwei Vorwahlen, **Bauen** und **Fragen**, und vier Felder: links eine
Spalte, in der Mitte das Modell, rechts eine hohe Spalte und unten eine breite Zeile. Jedes
Feld lässt sich zuklappen, die Breiten lassen sich ziehen.

Was die Ansicht zeigt (Vorwahl, Ebene, Frage, gewählter Reiter), merkt sich das Fenster je
Datei, solange es offen ist. Die Frage selbst bleibt über einen Neustart, wenn man sie als
`question` in der Datei speichert.

**Strg+K** öffnet die Suche über allen Größen, Blöcken, Teilen und Dateien. Die Suche ist
unscharf, kleine Tippfehler macht sie mit. In einer Frage nimmt sie den Treffer direkt als
gesucht, bekannt oder Nachweis auf.

## Bauen

![Bauen im Bild](bilder/02_bauen_ebene.png)

Links steht der **Aufbau** der Datei: oberste Ebene, Teile, Bausteine, Werkzeuge (etwa
Skizzen) und gespeicherte Fragen. In der Mitte stehen vier Ansichten derselben Datei:

- **Ebene**: das Bild des Modells. Größen sind runde Kästen, Blöcke eckige, Nachweise
  farbig, Teile zeigen das Symbol ihres Bausteins. Gebaut wird mit Gesten:
  - Doppelklick auf die freie Fläche legt eine Größe an, `T` ein Teil.
  - Einen Punkt am Rand eines Kastens auf einen anderen ziehen verbindet die beiden.
  - Den Platz eines Anschlusses am Teil auf eine Größe ziehen übergibt sie an das Teil.
    Rot gestrichelte Plätze sind Fehler: Größen ohne `port`, die trotzdem von außen
    benutzt werden. „… Größen zu Anschlüssen machen“ in den Eigenschaften des Teils behebt das.
  - Die App ordnet das Bild selbst an, außer Knoten mit `@ x, y` im Text: Sie stehen genau dort (Mitte). Ziehen mit der linken Taste spannt einen Rahmen
    auf und wählt, was darin liegt (mit Umschalt kommt es zur Auswahl dazu); Ziehen mit der
    mittleren oder rechten Taste verschiebt die Ansicht, das Rad zoomt. Mehrere gewählte
    Elemente lassen sich zu einem Baustein zusammenfassen.
  - `Entf` entfernt, **Strg+Z** nimmt jede Änderung zurück.
  - Ein Doppelklick auf ein Teil öffnet seine Ebene. Die Leiste über dem Bild führt zurück.
![Der Text der Datei](bilder/03_code.png)

- **Code**: der Text der Datei in einem Editor mit Vorschlägen beim Tippen,
  Unterstreichungen an Fehlern samt Korrekturvorschlag und einer **Kurzreferenz** des
  Formats zum Einfügen. Gespeichert wird nach einer Tipp-Pause, sobald der Text keinen
  eigenen Fehler mehr hat.
- **Punkte**: eine Tabelle mit den Größen als Zeilen und den Punkten des Modells als
  Spalten. Zellen, Zeilen und Spalten lassen sich direkt ändern. Die Größen einer
  Variantentabelle (ihre Spalten) stehen hier nicht als Zeilen: Ein Punkt wählt nur die Zeile
  der Tabelle, und der Pfeil ▸ an der Tabelle klappt die Werte dieser Zeile je Punkt auf
  (nur lesen; ein Klick darauf öffnet die Tabelle in den Varianten). Eingaben, die nur manche
  Zeilen brauchen (etwa `d` für den Kreis), sind in Punkten grau, deren Zeile sie nicht
  braucht.
- **Varianten**: die Variantentabellen der Ebene (Werkstoffe, Formen, Normteile). Eine Zeile
  ist eine Variante, eine Zelle eine Zahl, eine Formel (`area(Rohr)`) oder die Zeile einer
  anderen Tabelle. **+ Variantentabelle** legt eine an, **+ Spalte** nimmt eine Größe oder eine
  andere Tabelle als Spalte dazu (die Zellen einer Tabellenspalte sind Auswahllisten; eine
  vorhandene Größe wandert mit ihrer Einheit, ihrem Bereich und ihrer Beschreibung in den
  Kopf der Tabelle, denn der Kopf erklärt die Spalten),
  **aus Zwischenablage …** fügt einen Block aus Excel ein, mit Zeilennamen in der ersten
  Spalte. Ein Doppelklick auf die Einheit im Spaltenkopf rechnet die Spalte um (die Einheit im Kopf ist die der Größe); Zeilen
  ordnet man durch Ziehen am Namen. Die Spalte „braucht“ nennt je Zeile die Größen, die nur
  diese Variante verlangt. Im Bild der Ebene steht jede Tabelle als ein Knoten mit der Zeile
  des Arbeitspunkts; ein Doppelklick darauf öffnet den Reiter.
  Mehrere gewählte Größen werden über **Zu Parametersatz machen** (Kontextmenü oder
  Eigenschaften) zu einer neuen Tabelle: Ihre Werte im Punkt bilden die erste Zeile, und der
  Punkt wählt sie.

Der Reiter **Bibliothek** links zeigt alle Bausteine zum Einsetzen (ins Bild ziehen oder
Doppelklick): zuerst die mitgelieferte **Standardbibliothek** (`@std`), dann jede eigene
Bibliothek des Projekts mit Schloss und Namen, darunter die Dateien des Projekts. **Bibliothek
hinzufügen …** wählt einen Ordner mit `.wn`-Dateien, schlägt seinen Namen vor und trägt ihn in
`wirknetz.toml` ein (siehe „Eigene Bibliotheken“ im Textformat). Das Menü `⋯` einer eigenen
Bibliothek entfernt sie aus dem Projekt (die Dateien bleiben) oder öffnet ihren Ordner als
Projekt, um sie zu bearbeiten. Dateien einer Bibliothek öffnen sich schreibgeschützt; „Als
Kopie übernehmen“ holt eine Datei ins Projekt. Fehler in `wirknetz.toml` und importierte, aber
nicht eingetragene Bibliotheken stehen im Reiter unter den Gruppen; liegt ein Ordner dieses
Namens neben dem Projekt, trägt ein Knopf ihn ein.

Eine **Skizze** (Abschnitt `sketch`) öffnet sich mit Doppelklick in ihrem eigenen Werkzeug:
Punkte, Linien, Bögen und Kreise zeichnen, Bedingungen setzen, Maße an Größen binden. Ihre
Ergebnisse (Fläche, Flächenmomente …) sind im Modell Größen wie alle anderen.

**Plätze im Bild.** Ein Knoten lässt sich mit der linken Taste ziehen (Raster 10, die gewählten
gemeinsam, ein Umriss zeigt das Ziel). Beim Loslassen steht sein Platz als `@ x, y` in seiner
Zeile (nur diese Zeile ändert sich); Strg+Z nimmt es zurück. Pfeiltasten schieben die Auswahl
um einen Rasterschritt. Ziehen auf freiem Grund spannt wie bisher einen Rahmen auf, mittlere
oder rechte Taste schwenkt die Ansicht. In schreibgeschützten Dateien (`@std/…`) ist nichts
ziehbar. Ein Baustein, der aus der Bibliothek ins Bild gezogen wird, bekommt seinen Platz an
der Ablagestelle. **Strg+R** (oder Menü „Drehen“) dreht die gewählten Knoten um 90° im
Uhrzeigersinn (`rotate`), „Spiegeln“ schreibt `mirror`. Das Menü der rechten Taste am Knoten
hat außerdem „Platz festhalten“ und „Platz freigeben“; ein fester, gewählter Knoten zeigt an
seiner Ecke eine Nadel, ein Klick darauf gibt ihn frei. Auf freiem Grund gibt es „Alle
festhalten“ und „Automatisch ausrichten“. Der Knopf **Automatisch ausrichten** (Taste `A`)
gibt Plätze und Drehungen an die Automatik zurück: mit Auswahl die der gewählten Knoten, ohne
Auswahl die der ganzen Ebene; er ist blass, wenn nichts fest ist.
In der **Codeansicht** stehen Platz (`@ x, y`) und Metadaten (`{…}`) am Zeilenende grau;
„Metadaten einklappen“ zeigt sie als `@…` und `{…}` und merkt sich die Wahl in der Sitzung. In `{…}` bietet die Vervollständigung nach `{`, `;` und `:` die Schlüssel und Werte an (`rotate`, `mirror`, …).

**Mehrere Gleichungen in einem Block.** Ein Block mit mehreren Zeilen (`block Balken:` ohne
Text hinter dem Doppelpunkt, die Gleichungen eingerückt darunter) ist im Bild ein Knoten mit
einer Zeile je Gleichung; er wird so breit wie seine längste Zeile (bis etwa 320 Pixel).
Das Dreieck am Kopf klappt die Zeilen ein („3 Gleichungen“, bei einer „1 Gleichung“). Ein Klick
auf eine Zeile wählt sie; über einer Zeile zeigt ein Hinweis die volle Formel und die
Beschreibung jeder Größe. Das Menü der rechten Taste bietet bei zwei oder mehr gewählten
Blöcken **Zusammenfassen** (der Name steht danach rechts zum Tippen bereit), am Kopf
**Aufteilen** (jede Zeile wird wieder ein Block), an einer Zeile **Zeile herauslösen** und
**Zeile löschen**. **Entf** löscht die gewählte Zeile, am gewählten Kopf den ganzen Block.
Alles ist ein Schritt für Strg+Z und stellt den Text zeichengenau wieder her. In
**Eigenschaften** steht die Liste der Zeilen (Name, Formel, Meldungen je Zeile, ▲ ▼ zum
Umsortieren, ✕ zum Entfernen) mit **+ Zeile**; auch ein einzeiliger Block bekommt dort
„+ Zeile“. In der Frage stehen die Ungleichungen einer Gruppe unter ihr aufklappbar, ein Klick
auf „✓ alle“ nimmt alle als Nachweise auf, und im Bild zeigt jede Zeile ihre Auslastung.
Ebene → Code springt bei gewählter Zeile auf deren Zeile, sonst auf den Kopf; Code → Ebene
wählt die Zeile unter der Schreibmarke.

Rechts zeigt **Eigenschaften** das gewählte Element: Name, Einheit, Art, Bereich, Formel. Ohne
Wahl steht dort eine Bilanz der Ebene (wie viele Größen, Gleichungen und Nachweise, wie viele
Werte vorzugeben sind). Unten nennen die **Meldungen** Fehler und Hinweise vom Bauen, jeweils
mit einem Sprung an die Stelle.

Alles, was die Oberfläche ändert, landet als Text in der `.wn`-Datei. Umgekehrt übernimmt die
Werkbank Änderungen an der Datei von außen sofort.

## Fragen

![Eine Frage mit Antwort](bilder/01_frage_mit_bild.png)

Eine Frage sagt, welche Größen **bekannt** (mit Wert) und welche **gesucht** sind, und welche
**Nachweise** die Antwort prüfen soll. So stellt man sie:

- links in der Spalte **Frage**: Größe suchen, Rolle wählen, Wert eintragen; bei Teilen
  auch für alle Größen eines Teils auf einmal,
- oder im Bild unter der Antwort eine Größe anklicken,
- oder über **Strg+K**,
- oder aus den Vorschlägen, wenn das Modell gespeicherte Fragen mitbringt.

Unter jedem bekannten Wert liegt ein **Schieber**. Damit verschiebt man den Arbeitspunkt
stufenlos und sieht die Antwort sofort mitlaufen. „Frage speichern“ schreibt die Frage als
Abschnitt `question` in die Datei, „als Punkt speichern“ legt den Stand als Punkt ab.

Fehlt der Frage etwas oder ist sie überbestimmt, sagt wirknetz, was fehlt oder zu viel ist,
und schlägt vor, welche Größe man noch bekannt geben könnte.

### Die Antwort

Oben stehen die gesuchten Werte und die **Nachweise** mit ihrer Auslastung, darunter das Bild
der Ebene mit den Rollen und Werten der Frage. Rechts unter **Werkzeuge** gibt es vier
Reiter (mit Variantentabelle fünf):

| Reiter | Inhalt |
| --- | --- |
| **Einfluss** | Matrix der lokalen Exponenten: Um wie viel Prozent ändert sich jede gesuchte Größe, wenn ein Eingang um 1 % steigt? Das ist der Kern der Intuition: Was groß ist, treibt das Ergebnis. |
| **Reichweite** | Wie weit sich jeder Eingang bewegen lässt, bis ein Nachweis kippt. |
| **Rechengang** | Wie die Zahl entsteht, Block für Block mit eingesetzten Werten und dem Potenzgesetz am Arbeitspunkt. |
| **Rechnung** | Was gerechnet wurde: Ausschnitt des Modells, Startwerte, gewählte Fälle, Hinweise. |
| **Varianten** | Nur bei einer Variantentabelle: angeheftete Zeilen im Vergleich und Säulen je Achse (siehe unten). |

**Bestes** ist keine eigene Ansicht, sondern Teil der Frage: Eine Größe bekommt in der Liste die
Rolle **optimieren** (mit „suche von … bis …“ in der Zeile, leer: der Bereich im Modell), oben in
der Spalte steht die Zeile **Ziel** (eine gesuchte Größe, kleinstes oder größtes; auch
Rechtsklick auf eine gesuchte Größe, „als Ziel“), und die **Auslegungsfälle** klappen darunter
auf. „Bestes suchen“ über der Antwort schlägt einen Arbeitspunkt vor, bei dem alle Nachweise in
allen Fällen halten. Das Ergebnis ist **eine Tabelle**, auch ohne diskrete Achse: dann mit genau
einer Zeile, dem Vorschlag (Spalten: optimierte Größen, Ziel, Nachweise mit Auslastung).
„als Arbeitspunkt übernehmen“ oder ein Klick auf die Zeile setzt die Werte in die Frage; was
den Vorschlag begrenzt und welches Verfahren lief, steht darunter bei „Woran es hängt“.
Über der Antwort sagt die Suchleiste, was fehlt („Ziel“, „mindestens eine optimierte Größe“,
„Suchbereich für …“). Der Erklärtext steht als Tooltip an der Rolle.

![Bestes](bilder/05_bestes.png)

Unten zeigt der **Verlauf** alle gesuchten Größen über einem Eingang, mit den Grenzen der
Nachweise. Das Fadenkreuz nennt die Werte, ein Klick setzt den Eingang dorthin. Hat das
Modell Verläufe über einen Ort oder die Zeit (`domain`, `field`), zeigt die Antwort die
gesuchten davon als Kurven, mit Band, wenn Eingänge unsicher sind oder über einem Bereich
liegen. Weitere Verläufe nimmt ein Klick auf „+ …“ über dem Bild als gesucht in die Frage.

![Verläufe über x](bilder/07_verlauf_ueber_x.png)

### Streuung und Bereiche

![Bereich und Streuung](bilder/06_bereich_und_streuung.png)

Ist eine Größe im Modell `unsicher`, zeigt die Antwort zu jedem Wert, wie weit er streut, und
in „Einfluss“, welcher Eingang wie viel zur Streuung beiträgt. Ein Nachweis ist dann
entweder sicher, nur am Wert oder gar nicht erfüllt.

Eine bekannte Größe kann statt eines Werts einen **Bereich** bekommen (Rolle „über
Bereich“). wirknetz sucht dann die schlechteste Stelle jedes Nachweises im ganzen Bereich.
„dorthin“ setzt den Arbeitspunkt an diese Stelle.

### Variantentabellen und ganze Zahlen

Links unter **Varianten** hat jede Tabelle eine Karte. Mit der Rolle **bekannt** wählt man
eine Zeile und sieht ihre Werte (Formelzellen mit ihrem gerechneten Wert); eine Tabelle, die
als Spalte einer anderen steht, ist durch deren Zeile bestimmt und nur zu lesen. Eine
Tabelle, die nichts Gesuchtes beeinflusst, ist eingeklappt.

Die Spaltengrößen der Tabelle haben keine eigenen Zeilen in der Frage: Sie stehen in der
Karte, jede Spalte in einer Zeile mit der Marke **?** (gesucht: die Antwort nennt den Wert der
Zeile). Eine Formelspalte hat dazu die Marke **B**: Ist ihr Wert bekannt, steht an der Stelle
des Werts ein Feld, und die Frage rechnet rückwärts auf das, was die Formel braucht. Größen,
die nur eine Zeile verlangt, erscheinen erst mit dieser Zeile („nur für …“). **Zeile
abwandeln** legt eine Kopie der Zeile an und öffnet ihre Zellen: Die Abweichung hat einen
Namen und bleibt vergleichbar. Im Bild der Ebene ist die Tabelle ein Knoten; ihre Spalten
haben keine eigenen Knoten, Linien zu einer Spaltengröße enden an der Tabelle.

**Streuung und freie Zellen.** Streut eine Zelle (`7850±3%`), zeigt die Karte „7850 kg/m³ ± 3 %“
und den Haken **Streuung berücksichtigen**; ohne Haken rechnet die Frage am Nennwert (`fixed`).
Die Antwort zeigt dann das Band („streut 45,69 kg bis 48,51 kg“), im Einfluss steht die streuende
Spaltengröße als Zeile „Werkstoff: Dichte rho“ mit ihrem Anteil, und ein Nachweis, der nur am
Nennwert hält, trägt ein ≈. Lässt die gewählte Zeile eine Größe frei (`-`, `400..900`), steht
sie wie jede Größe in der Liste (alle Rollen) und die Karte nennt die Zelle „frei (400..900)“.
Im Reiter **Punkte** steht eine solche Spaltengröße direkt unter ihrer Tabelle: In Punkten, deren
Zeile sie setzt, ist die Zelle schraffiert und nur zu lesen („Werkstoff = Stahl setzt rho“), in
den anderen ein Eingabefeld. Bei einem Skizzenplatz bietet die Zelle neben den Skizzen
„＋ neue Skizze“ und „⧉ Kopie der gewählten“ an.

Die Rollen **Bereich** und **optimieren** machen die Tabelle zur Achse einer
**Variantentabelle** in der Antwort; die Haken darunter beschränken sie auf einige Zeilen.
Größen, die nur ganze Werte oder Werte einer Reihe annehmen (`integer`, `from …`), haben
dieselben zwei Rollen, mit „Werte von … bis“ (leer: der Bereich im Modell). Alle Achsen
einer Frage haben dieselbe Rolle:

- **Bereich**: Jede Kombination wird gerechnet, die Antwort zeigt das Ergebnis je Zeile.
- **optimieren**: Je Kombination sucht wirknetz das Beste (Ziel, optimierte
  Größen, Auslegungsfälle) und ordnet die Liste nach dem Ziel; ohne Ziel ist die erste
  Zeile gesucht, die alle Nachweise erfüllt (★).

![Variantentabelle](bilder/08_variantentabelle.png)

Die Tabelle steht oben in der Antwort, gruppiert in zulässig, unzulässig (mit dem
verletzten Nachweis) und ohne Lösung. Zeilen ohne Lösung, denen dieselbe Größe fehlt,
stehen unter einem Satz wie „Kreis braucht d (Durchmesser)“ mit dem Knopf „d bekannt
machen“. Ein Klick auf einen Spaltenkopf sortiert, „Spalten“ blendet Spalten aus, ⇤/⇥
markiert Werte am Rand des Suchbereichs. Ein Klick auf eine Zeile macht sie zum
Arbeitspunkt: Bild, Werte und Werkzeuge zeigen dann diese Variante. ○ heftet eine Zeile
oben an; der Werkzeug-Reiter **Varianten** vergleicht die angehefteten nebeneinander
(„+ Punkt“ speichert eine als Punkt) und zeigt je Achse in Säulen, wie gut jeder Wert
bestenfalls ist. „Woran es hängt“ unter der Tabelle nennt den knappsten Nachweis und
Werte, die in jeder Kombination ausfallen.

Ab 20 Kombinationen zeigt die Tabelle den Fortschritt mit „Abbrechen“; abgebrochen bleibt
die Liste bis dahin stehen. Über 20 000 Kombinationen rechnet wirknetz nicht und sagt,
welche Achse man am besten einschränkt.

### Frühe Auslegung

Besteht ein Modell noch aus `abhaengig`, `waage` und `staerke` statt Formeln, zeigt die
Antwort Tendenzen (steigt oder fällt) statt Zahlen und sagt, was für Zahlen noch fehlt.

## Abgleich mit Messdaten

Datenreihen (`daten`) liest der Kern, und der Dienst kann Größen an Messungen anpassen. Die
Desktop-App hat dafür noch keine Ansicht; das Anpassen geht bis dahin in einem externen
Werkzeug.
