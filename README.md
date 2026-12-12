# wirknetz

**wirknetz** ist ein Werkzeug für die Auslegung technischer Systeme im Maschinenbau. Es soll
ein Gefühl dafür geben, wie in einem verzweigten Modell Ursache und Wirkung zusammenhängen:
Welche Größe treibt das Ergebnis, welcher Nachweis wird knapp, was passiert, wenn ich hier
etwas ändere? Die Physik ist kompliziert genug, also soll das Werkzeug dabei nicht im Weg stehen.

![Eine Frage an das Modell eines Seilkraft-Messgeräts: links die Frage, in der Mitte das Bild des Modells mit Werten und Auslastung der Nachweise, rechts der Einfluss jedes Eingangs auf jede gesuchte Größe](doku/bilder/06_gespeicherte_frage.png)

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
quantity F        [N]    demand                  "Last"
quantity d        [m]    design 0.001..0.1       "Durchmesser"
quantity A        [m^2]                          "Querschnittsfläche"
quantity sig      [Pa]                           "Spannung"
quantity sig_zul  [Pa]   uncertain 180e6..220e6  "Zulässige Spannung"

block Querschnitt:       A = pi*d^2/4
block Spannung:          sig = F/A
block Nachweis Spannung: sig <= sig_zul

point Beispiel: F = 1000[N], d = 10[mm], sig_zul = 200[MPa]

question Auslegung "Durchmesser für die Last bei gewählter Spannung"
    known  F = 1000[N], sig = 150[MPa], sig_zul = 200[MPa]
    find   d
    checks Nachweis Spannung
    start  Beispiel
end
```

Mehr dazu in [doku/textformat.md](doku/textformat.md). Die Oberfläche schreibt dasselbe
Format: Was im Bild gebaut wird, steht danach als lesbarer Text in der Datei, und eine Datei,
die im Editor geändert wird, erscheint sofort im Bild.

## Bilder

| | |
| --- | --- |
| ![Bauen im Bild: Größen und Blöcke eines Brückenkrans als Netz](doku/bilder/02_bauen_im_bild.png) | ![Teile mit eigenem Symbol und Anschlüssen](doku/bilder/03_teile_mit_symbol.png) |
| **Bauen im Bild**: Größen und Blöcke eines Brückenkrans als Netz | **Teile** aus Bausteinen, mit Symbol und Anschlüssen |
| ![Punkte und Kataloge als Tabelle](doku/bilder/05_punkte_und_kataloge_im_gitter.png) | ![Einstieg ohne Frage mit Vorschlägen](doku/bilder/01_einstieg_vorschlaege.png) |
| **Punkte und Kataloge** als Tabelle bearbeiten | **Einstieg**: Vorschläge, was man das Modell fragen kann |
| ![Streubereich einer Antwort mit unsicheren Eingängen](doku/bilder/07_streubereich.png) | ![Frage über einen Bereich: wo ist ein Nachweis nicht erfüllt](doku/bilder/08_frage_ueber_bereich.png) |
| **Streuung**: Band der Antwort bei unsicherem Werkstoff | **Frage über einen Bereich**: die schlechteste Stelle eines Nachweises |

## Bauen und Starten

wirknetz ist in Rust geschrieben. Die Oberfläche läuft im Browser (Leptos, als WebAssembly),
gerechnet wird ausschließlich auf einem lokalen Server: ein natives Programm, das die
Modelldateien eines Ordners liest, beobachtet und schreibt. Der Browser bekommt nur den
Ausschnitt, den er anzeigt.

Voraussetzung ist [`rustup`](https://rustup.rs). Die passende Toolchain (Rust 1.97) steht in
`rust-toolchain.toml` und wird beim ersten Aufruf von selbst geholt.

**Fertig gebaut:** Unter [Releases](https://github.com/KwentiN-ui/wirknetz/releases) liegt
wirknetz für Linux und Windows. Archiv entpacken und `starten.sh` bzw. `starten.cmd`
ausführen; der Server startet mit den Beispielmodellen auf <http://127.0.0.1:3000>.

**Selbst bauen unter Linux und macOS:**

```sh
./starten.sh
```

Das Skript installiert beim ersten Mal `cargo-leptos` 0.3.12 und das WASM-Ziel, baut alles
und startet den Server mit den Beispielmodellen aus `modelle/` auf <http://127.0.0.1:3000>.
Weitere Argumente gehen an den Server, etwa `./starten.sh --adresse 127.0.0.1:8080`.

**Windows** (PowerShell), oder Schritt für Schritt auf jedem System:

```sh
cargo install cargo-leptos --version 0.3.12 --locked   # einmalig
rustup target add wasm32-unknown-unknown               # einmalig
cargo leptos build --release --precompress
./target/release/wirknetz-server --modelle modelle
```

Der Server bettet WASM, CSS und Editor ein. `target/release/wirknetz-server` läuft danach
auch allein, an jedem Ort und mit jedem Modellordner:

```text
wirknetz-server --modelle <Ordner> [--adresse 127.0.0.1:3000] [--nur-lesen]
```

- `--modelle`: Ordner mit `.wn`-Dateien (auch in Unterordnern). Änderungen an den Dateien
  von außen, etwa aus einem anderen Editor, übernimmt der Server sofort.
- `--adresse`: Adresse und Port, Vorgabe `127.0.0.1:3000`.
- `--nur-lesen`: Die Oberfläche kann nichts speichern.

> [!WARNING]
> Der Server hat keine Anmeldung und schreibt in den Modellordner. Er hört daher
> standardmäßig nur auf `127.0.0.1`. Bitte nicht ohne Schutz auf eine öffentliche Adresse
> legen.

Wie man mit der Oberfläche arbeitet, steht in [doku/bedienung.md](doku/bedienung.md).

## Aufbau

| Crate | Aufgabe |
| --- | --- |
| `kern` | Rechenkern: Formeln, Modell, Textformat, Strukturanalyse, Rechnen, Antwort, Optimierung. Keine Ein- und Ausgabe. |
| `einheit` | Einheiten lesen, Dimension, Umrechnung. Ohne Kern, damit auch der Browser `3 mm` umrechnen kann. |
| `protokoll` | Datentypen auf der Leitung zwischen Server und Browser (serde), ohne Kern. |
| `dienst` | Hält die Modelle, übersetzt Protokoll in Kern-Aufrufe und zurück, rechnet die Lage des Bilds. Nur nativ. |
| `oberflaeche` | Leptos-Komponenten und Server-Funktionen. |
| `browser` | Einstieg für die Hydration im Browser (WASM). Kern und Dienst kommen darin nicht vor. |
| `server` | Programm `wirknetz-server`: axum, Leptos-Routen, eingebettete Dateien, Modellordner. |

Weiteres im Verzeichnis `doku/`:

- [doku/textformat.md](doku/textformat.md): das Textformat `.wn`
- [doku/bedienung.md](doku/bedienung.md): die Oberfläche
- [doku/entwickeln.md](doku/entwickeln.md): Regeln im Code, Tests, CI und Klickfolgen im Browser

## Lizenz

wirknetz steht unter der [GNU Affero General Public License, Version 3](LICENSE)
(`AGPL-3.0-only`). Wer eine veränderte Fassung weitergibt oder anderen über ein Netz zur
Nutzung anbietet, muss ihnen den Quelltext dieser Fassung unter derselben Lizenz zugänglich
machen.
