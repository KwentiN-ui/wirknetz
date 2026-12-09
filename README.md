# wirknetz

wirknetz ist ein Werkzeug für die Auslegung technischer Systeme, in dem ein Modell aus Größen und ungerichteten Blöcken besteht, die beschreiben, wie diese Größen zusammenhängen.
Eine Frage legt fest, welche Größen bekannt und welche gesucht sind, und wirknetz rechnet nur den Ausschnitt des Modells, von dem die Antwort abhängt.
Die Antwort nennt Werte und lokale Exponenten (wie stark jede gesuchte Größe auf jede bekannte reagiert), damit Zusammenhänge auch in sehr großen Modellen sichtbar bleiben.

## Starten

Voraussetzung ist `rustup`; die Toolchain steht in `rust-toolchain.toml`.

```sh
./starten.sh
```

baut alles und startet den Server auf <http://127.0.0.1:3000> mit den Modellen aus `modelle/`. Beim ersten Mal installiert das Skript `cargo-leptos` 0.3.12. Weitere Argumente gehen an den Server, etwa `./starten.sh --adresse 127.0.0.1:8080`.

Dasselbe in zwei Befehlen:

```sh
cargo leptos build --release --precompress
target/release/wirknetz-server --modelle modelle [--adresse 127.0.0.1:3000]
```

`--precompress` sorgt dafür, dass cargo-leptos zuerst WASM und CSS und danach den Server baut. Der Server bettet diese Dateien ein, `target/release/wirknetz-server` läuft danach auch allein, an jedem Ort. Liegt `target/site/pkg` neben dem Aufruf, liefert der Server die Dateien von dort (praktisch beim Entwickeln).

## Aufbau

| Crate | Aufgabe |
| --- | --- |
| `kern` | Rechenkern: Formeln, Modell, Textformat, Strukturanalyse, Rechnen, Antwort. Keine Ein- und Ausgabe. |
| `protokoll` | Datentypen auf der Leitung zwischen Server und Browser (serde), ohne Kern. |
| `dienst` | Hält die Modelle, übersetzt Protokoll in Kern-Aufrufe und zurück, rechnet die Lage des Blockbilds. Nur nativ. |
| `oberflaeche` | Leptos-Komponenten und Server-Funktionen. |
| `browser` | Einstieg für die Hydration im Browser (WASM). Kern und Dienst kommen darin nicht vor. |
| `server` | Binary `wirknetz-server`: axum, Leptos-Routen, statische Dateien. |

## Klickfolgen im Browser

`pruefung/folgen.js` klickt Folgen aus Suche, Punkt, Nachweis und „Fragen“ gegen einen
laufenden Server und meldet Panik, Seitenfehler und Fehlermeldungen. Es läuft nicht in
der CI, sondern lokal mit Playwright:

    ./starten.sh --adresse 127.0.0.1:3000 &
    node pruefung/folgen.js http://127.0.0.1:3000
    node pruefung/abgleich.js http://127.0.0.1:3000
    node pruefung/verlauf.js http://127.0.0.1:3000
    node pruefung/namen.js http://127.0.0.1:3000
    node pruefung/zusatz.js http://127.0.0.1:3000
    node pruefung/erkunden.js http://127.0.0.1:3000
    node pruefung/bausteine.js http://127.0.0.1:3000 http://127.0.0.1:3001
    node pruefung/vorzeichen.js http://127.0.0.1:3000
    node pruefung/rechengang.js http://127.0.0.1:3000 http://127.0.0.1:3001
    node pruefung/faelle.js http://127.0.0.1:3000 http://127.0.0.1:3001
    node pruefung/frueh.js http://127.0.0.1:3000

Zwei Folgen ändern Dateien und laufen deshalb gegen eine Kopie des Modellordners:
`pruefung/bauen.js` (Werkbank Bauen, Code und Bild) und `pruefung/zeichnen.js` (Bearbeiten im
Bild: ein Modell entsteht auf einer leeren Datei nur durch Gesten):

    kopie=$(mktemp -d) && cp -r modelle/. pruefung/modelle/. "$kopie" && : > "$kopie/leer.wn"
    wirknetz-server --adresse 127.0.0.1:3010 --modelle "$kopie" &
    node pruefung/bauen.js http://127.0.0.1:3010 "$kopie"
    node pruefung/zeichnen.js http://127.0.0.1:3010 "$kopie"

`pruefung/abgleich.js` tut dasselbe für die Abgleichseite `/modell/<name>/abgleich`,
`pruefung/verlauf.js` für den Verlauf einer Ergebniszeile (Adresse `verlauf=gesucht:über`),
`pruefung/namen.js` für Namen mit Umlauten und griechischen Buchstaben (`messgerät_umlaute`),
`pruefung/zusatz.js` für Zusatzblöcke der Frage (`messgeraet_nachweise`),
`pruefung/erkunden.js` für das Ziehen des Arbeitspunkts und die Schieber an den Bekannten,
`pruefung/bausteine.js` für Teile auf `getriebe_kette` und dem geschachtelten
`pruefung/modelle/getriebe_paar.wn` (zweiter Server mit `--modelle pruefung/modelle`),
`pruefung/vorzeichen.js` für Größen mit Vorzeichen auf `getriebestufe_vorzeichen` (Sätze je
Wirkform, Nachweis mit Abstand, lineare Achsen und Schieber, Spanne `faktoren=`/`werte=`),
`pruefung/rechengang.js` für den aufklappbaren Rechengang (Adresse `gang=sigH1`) auf
`getriebestufe_gerade`, `getriebe_kette` und den kleinen Modellen `pruefung/modelle/kraft.wn`
und `wurzel.wn`, `pruefung/faelle.js` für Fallblöcke, Stufentabellen und Kennlinien
(Abschnitt „Fälle“, Adresse `fall=Block`) auf `getriebestufe_tabellen` und den kleinen
Modellen `pruefung/modelle/fallsprung.wn`, `feder.wn` und `stufen.wn`,
`pruefung/frueh.js` für die frühe Auslegung auf `kran_frueh` (Zahl mit Kennzeichnung auf
Stärke, Antwort ohne Zahl mit Tendenzen, „Was fehlt für Zahlen“, fehlender Bezug).
