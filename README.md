# wirknetz

**wirknetz** ist ein Werkzeug für die Auslegung technischer Systeme im Maschinenbau. Es soll
ein Gefühl dafür geben, wie in einem verzweigten Modell Ursache und Wirkung zusammenhängen:
Welche Größe treibt das Ergebnis, welcher Nachweis wird knapp, was passiert, wenn ich hier
etwas ändere? Die Physik ist kompliziert genug, also soll das Werkzeug dabei nicht im Weg stehen.

![Eine Frage an das Modell einer zweistufigen Getriebekette: links die Frage mit Schiebern, in der Mitte Ergebnis, Nachweis und das Bild des Modells mit Werten, rechts der Einfluss jedes Eingangs auf die gesuchte Größe](doku/bilder/01_frage_mit_bild.png)

## Die Idee

Ein **Modell** besteht aus **Größen** (Kraft, Durchmesser, Spannung …) und **Blöcken**, die
beschreiben, wie diese Größen zusammenhängen. Die Blöcke sind **ungerichtet**: `sig = F/A`
legt nicht fest, was Eingang und was Ergebnis ist.

Das legt erst eine **Frage** fest. Sie sagt, welche Größen bekannt sind und welche gesucht.
Dieselbe Gleichung dient so zum Nachrechnen (Spannung aus Kraft und Querschnitt), zum
Auslegen (Querschnitt aus Kraft und zulässiger Spannung) und zum Rückwärtsrechnen im Betrieb
(Kraft aus gemessener Dehnung). wirknetz sucht sich den Teil des Modells heraus, von dem die
Antwort abhängt, und rechnet nur diesen. Deshalb bleibt auch ein sehr großes Modell schnell.

Die **Antwort** besteht nicht nur aus Zahlen. Sie zeigt auch:

- **Einfluss**: wie stark jede gesuchte Größe auf jeden Eingang reagiert, als lokaler
  Exponent (1 % mehr Eingang gibt so viel % mehr oder weniger Ergebnis),
- **Nachweise**: die Auslastung jeder Ungleichung, und was maßgebend ist,
- **Rechengang**: wie die Zahl entsteht, Block für Block mit eingesetzten Werten,
- **Verlauf**: wie sich eine Größe über einer anderen ändert, mit den Grenzen der Nachweise,
- **Bestes**: einen Vorschlag der Optimierung für ein Ziel unter allen Nachweisen,
- **Streuung**: wie weit das Ergebnis schwankt, wenn Eingänge unsicher sind, und wo im
  Bereich einer Größe ein Nachweis am knappsten wird.

Modelle lassen sich aus wiederverwendbaren **Bausteinen** zusammensetzen, die als Teile mit
Anschlüssen in andere Modelle eingesetzt werden, ähnlich wie bei Modelica. Kataloge
(Normteile, Werkstoffe), Tabellen, Kennlinien und Fallunterscheidungen gehören zum Format.
Auch eine frühe Auslegung ist möglich, bevor es Formeln gibt: Mit „hängt ab von“ und
„wächst mit“ zeigt wirknetz schon Tendenzen.

> [!NOTE]
> wirknetz ist ein Prototyp in aktiver Entwicklung. Textformat und Oberfläche ändern sich
> noch. Die Beispielmodelle sind Spielzeugmodelle, mit denen die Methode erprobt wird. Sie
> sind keine Berechnung nach Norm.

## Ein Modell im Text

Ein Modell ist eine Textdatei `.wn`. Die Schlüsselwörter sind englisch, Namen und Beschreibungen frei:

```text
# Zugstab: Durchmesser so wählen, dass die Spannung hält.
quantity F        [N]                 "Last"
quantity d        [m]    0.001..0.1   "Durchmesser"
quantity A        [m^2]               "Querschnittsfläche"
quantity sig      [Pa]                "Spannung"
quantity sig_zul  [Pa]                "Zulässige Spannung"

block Querschnitt:       A = pi*d^2/4
block Spannung:          sig = F/A
block Nachweis Spannung: sig <= sig_zul

point Beispiel: F = 1000[N], d = 10[mm], sig_zul = 200[MPa]

question Auslegung "Durchmesser für die Last bei gewählter Spannung"
    known     F = 1000[N], sig = 150[MPa], sig_zul = 200[MPa]
    fixed     F
    uncertain sig_zul = 180..220[MPa]
    find      d
    checks    Nachweis Spannung
    start     Beispiel
end
```

Mehr dazu in [doku/textformat.md](doku/textformat.md). Die App schreibt dasselbe
Format: Was im Bild gebaut wird, steht danach als lesbarer Text in der Datei, und eine Datei,
die im Editor geändert wird, erscheint sofort im Bild.

## Bilder

| | |
| --- | --- |
| ![Bauen im Bild: Teile mit Anschlüssen und Größen einer Getriebekette](doku/bilder/02_bauen_ebene.png) | ![Der Text der Datei im Editor](doku/bilder/03_code.png) |
| **Bauen im Bild**: Größen, Blöcke und Teile mit Anschlüssen | **Code**: derselbe Stand als Text, mit Vorschlägen und Kurzreferenz |
| ![Punkte als Tabelle](doku/bilder/04_punkte.png) | ![Vorschlag der Optimierung](doku/bilder/05_bestes.png) |
| **Punkte und Kataloge** als Tabelle bearbeiten | **Bestes**: Vorschlag unter allen Nachweisen |
| ![Frage über einen Bereich mit Streuung](doku/bilder/06_bereich_und_streuung.png) | ![Verläufe über den Ort eines Balkens mit Band](doku/bilder/07_verlauf_ueber_x.png) |
| **Bereich und Streuung**: die schlechteste Stelle eines Nachweises | **Verläufe über x**: Biegelinie eines Balkens mit Band der unsicheren Eingänge |

## Installieren

wirknetz ist eine Desktop-App für Windows und Linux. Unter
[Releases](https://github.com/KwentiN-ui/wirknetz/releases) liegen je Version:

- **Windows**: `Wirknetz_<Version>_x64.msi` installieren. Der Installer ist nicht
  signiert; Windows warnt beim ersten Start (SmartScreen: „Weitere Informationen“ →
  „Trotzdem ausführen“). Danach öffnet ein Doppelklick auf eine `.wn`-Datei wirknetz.
- **Linux**: `wirknetz_<Version>_x86_64.AppImage` ausführbar machen (`chmod +x`) und starten.
  Mit AppImageLauncher eingebunden, öffnet sie auch `.wn`-Dateien.
- **Portabel**: `wirknetz-<Version>-windows-x86_64.zip` bzw. `…-linux-x86_64.tar.gz`
  entpacken; darin liegen das Programm `wirknetz`, die Beispielmodelle `modelle/`, LICENSE
  und README. Unter Linux braucht das Programm WebKitGTK 4.1 und GTK 3 (unter Debian/Ubuntu
  `sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0`), die AppImage bringt sie mit.

**Aus den Quellen** mit [`rustup`](https://rustup.rs) (die Toolchain aus
`rust-toolchain.toml` holt Cargo beim ersten Aufruf selbst). Unter Linux zuerst
`sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libgtk-3-dev`, unter Windows ist nichts
nötig (WebView2 gehört zu Windows 10 und 11):

```sh
cargo run -p app --release -- modelle
```

## Projekte

Ein Projekt ist ein **Ordner mit `.wn`-Dateien** (auch in Unterordnern, Bibliotheken mit
Bausteinen eingeschlossen). wirknetz öffnet ihn, liest alle Dateien und schreibt jede
Änderung sofort als Text zurück. Ändert sich eine Datei von außen, etwa durch `git pull`
oder einen anderen Editor, übernimmt die App den neuen Stand. So lassen sich Projekte
einfach mit **git** versionieren, vergleichen und zusammenführen: Es gibt keine Datenbank
und keine Binärdateien.

```text
wirknetz                    # zuletzt geöffneter Ordner, sonst die Startseite
wirknetz pfad/zum/projekt   # diesen Ordner öffnen
wirknetz pfad/modell.wn     # den Ordner der Datei öffnen, die Datei vorn
```

Die Startseite nennt die zuletzt geöffneten Ordner. Sprache (Deutsch/Englisch), diese Liste
sowie Größe und Lage des Fensters stehen in `einstellungen.txt` im Konfigurationsverzeichnis
(`~/.config/wirknetz/`, unter Windows `%APPDATA%\wirknetz\`).

Wie man mit der App arbeitet, steht in [doku/bedienung.md](doku/bedienung.md).

## Aufbau

| Crate | Aufgabe |
| --- | --- |
| `kern` | Rechenkern: Formeln, Modell, Textformat, Strukturanalyse, Rechnen, Antwort, Optimierung. Keine Ein- und Ausgabe. |
| `einheit` | Einheiten lesen, Dimension, Umrechnung. Ohne Kern. |
| `sprache` | Texte für Menschen in Deutsch und Englisch (`t!(de, en)`). |
| `protokoll` | Datentypen zwischen App und Dienst, ohne Kern. |
| `dienst` | Hält die Dateien eines Projekts, übersetzt Protokoll in Kern-Aufrufe und zurück, rechnet die Lage des Bilds. |
| `platte` | Der Projektordner auf der Platte: lesen, über eine Zwischendatei schreiben, beobachten. |
| `app` | Die Desktop-App (Dioxus), Programm `wirknetz`. Ruft `dienst` direkt auf, ohne Netz. |

Weiteres im Verzeichnis `doku/`:

- [doku/textformat.md](doku/textformat.md): das Textformat `.wn`
- [doku/bedienung.md](doku/bedienung.md): die App
- [doku/entwickeln.md](doku/entwickeln.md): Regeln im Code, Tests, CI, Installer und Release

## Lizenz

wirknetz steht unter der [GNU Affero General Public License, Version 3](LICENSE)
(`AGPL-3.0-only`). Wer eine veränderte Fassung weitergibt oder anderen über ein Netz zur
Nutzung anbietet, muss ihnen den Quelltext dieser Fassung unter derselben Lizenz zugänglich
machen.
