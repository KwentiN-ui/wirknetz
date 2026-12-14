# Entwickeln

## Grundsätze

- **Gerechnet wird nur auf dem Server.** Der Kern (`kern`) und der Dienst (`dienst`) kommen
  nie in die WASM-Datei des Browsers. Die CI prüft das am Abhängigkeitsbaum von `browser`. Nur der
  kleine Einheitenleser (`einheit`) darf hinein: Er rechnet Eingaben wie `3 mm` um.
- **Die Ansicht zeigt nie alles.** Keine Liste, deren Länge mit dem Modell wächst, wird
  vollständig gezeichnet. Listen kommen begrenzt vom Server und nennen ihre Gesamtzahl.
  Modelle mit Tausenden Größen sollen flüssig bleiben.
- **Keine Panik außerhalb von Tests.** `unwrap`, `expect`, `panic!`, Indexzugriff mit `[]`,
  `todo!`, `unimplemented!` und `unreachable!` sind per Clippy verboten, `unsafe` ebenso.
  Ausnahmen gibt es nur einzeln mit `#[expect(…, reason = "…")]`. Die Lints stehen im
  `Cargo.toml` des Arbeitsbereichs, `clippy::pedantic` ist an.
- **Feste Versionen.** Die Toolchain steht in `rust-toolchain.toml`, Abhängigkeiten sind mit
  `=` festgelegt, damit lokal und in der CI dieselben Lints greifen.
- **Bezeichner sind deutsch**, wie das Textformat.
- **Jeder Text für Menschen steht deutsch und englisch** (Crate `sprache`). Kern, Protokoll
  und Dienst schreiben Meldungen mit `t!(de, en)` und `schreibe!(f, de, en, …)` (im Kern
  auch `formatiere!` und `schreibe_zeile!`); die Sprache kommt aus `wirknetz_sprache::jetzt()`,
  die der Server je Anfrage mit `mit` setzt. Fehlt eine Übersetzung, baut der Code nicht.
  Was der Dienst aufhebt (Meldungen einer Datei), hält er als `Beide<T>` in jeder Sprache.
  Code liest nie den Satz einer Meldung, um etwas zu entscheiden, sondern ihre Art.

## Vor jedem Push

```sh
cargo build
cargo clippy --all-targets
cargo fmt --all --check
```

Seit es die Desktop-App (`app`) gibt, braucht der Bau des ganzen Arbeitsbereichs unter
Linux die Bibliotheken der Webview:

```sh
sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libgtk-3-dev
```

Unter Windows ist nichts nötig (WebView2 gehört zu Windows 10 und 11).

## Desktop-App bauen und starten

Die neue Oberfläche ist eine Desktop-App in Dioxus (Crate `app`, Programm `wirknetz`). Sie
rechnet selbst, ohne Server und ohne Browser. Bauen und starten, unter Linux und Windows
gleich:

```sh
cargo run -p app --release                 # leeres Fenster, Ordner wählen
cargo run -p app --release -- modelle      # mit diesem Ordner als Projekt
cargo run -p app --release -- modelle/kran_zahlen.wn   # Ordner der Datei, Datei offen
```

Ohne Argument öffnet die App den zuletzt geöffneten Ordner, sonst die Startseite. Sprache
und zuletzt geöffnete Ordner stehen in `einstellungen.txt` im Konfigurationsverzeichnis
(`~/.config/wirknetz/`, unter Windows `%APPDATA%\wirknetz\`).

Aufbau der App: Der Zustand eines Fensters (`Fensterzustand` in `app/src/fenster.rs`:
Projekt mit offener Datei, Stand des Ordners, Vorwahl, Felder) liegt oben im Fenster;
Ansichten holen ihn aus dem Kontext. `dienst` wird direkt aufgerufen, immer auf einem
Arbeitsfaden über `use_abfrage` (`app/src/arbeit.rs`): Der Schlüssel der Abfrage enthält den
Stand des Ordners, Antworten auf ältere Schlüssel werden verworfen. Logik der Ansicht als
reine Funktionen schreiben, damit sie ohne Fenster testbar ist.

Installer (Windows-MSI, Linux-AppImage) baut der Workflow **Installer** (Actions →
Installer → Run workflow, auf jedem Zweig; die Dateien liegen danach als Artefakte am Lauf).
Der Release-Workflow hängt beide an jedes Release. Lokal geht es mit der Dioxus-CLI in der
Version aus `.github/workflows/installer.yml`:

```sh
cargo binstall dioxus-cli@0.7.10           # oder: cargo install dioxus-cli@0.7.10 --locked
cd app
dx bundle --platform desktop --package-types appimage --release   # Linux
dx bundle --platform desktop --package-types msi --release        # Windows
```

Die CLI muss dieselbe Version wie Dioxus in `Cargo.toml` haben. Die Dateien landen in
`target/bundle/`. Name, Symbol (`app/symbole/`, Quelle `wirknetz.svg`) und die Zuordnung der
Endung `.wn` stehen in `app/Dioxus.toml` und `app/bundle/`. Die Installer sind nicht
signiert: Windows warnt beim ersten Start (SmartScreen, „Weitere Informationen" →
„Trotzdem ausführen"). Die AppImage ordnet `.wn` erst zu, wenn sie ins System eingebunden
ist (etwa mit AppImageLauncher).

Die Leptos-Oberfläche (`oberflaeche`, `browser`, `server`) bleibt bis zum Ende des Neubaus
lauffähig und unverändert.

## Tests

```sh
cargo test -p wirknetz-kern                      # Rechenkern
cargo test -p protokoll -p dienst                # Verträge zwischen Kern und Dienst
cargo test -p app -p wirknetz-platte             # Regeln der App, Verträge App/Dienst, Platte
app/pruefung/rauchtest.sh [bild.png]             # App mit Fenster unter Xvfb (nur Linux)
```

Getestet wird gezielt: die Verträge zwischen den Crates und wichtiges Verhalten, keine
Nebensächlichkeiten. Für die App in drei Schichten:

1. Reine Regeln als Unit-Tests neben dem Code (Treffer, Formen, Geschichte, Fragestand …);
   was Signale braucht, prüft ein `VirtualDom` ohne Fenster (`fenster.rs`: Datei- und
   Projektwechsel, Sperre bei Fehlern im Code).
2. `app/tests/vertraege.rs`: je Arbeitsgang dieselben `dienst`-Aufrufe wie die Ansichten
   (öffnen, großes Modell, Befehl mit Rückgängig über Dateien, Frage, Bestes, Skizze).
3. Ein Rauchtest mit Fenster (`app/examples/rauchprobe.rs`): startet die App, öffnet ein
   Modell, wartet auf die Ebene und eine Antwort, beendet sich.

Die Workflows in `.github/workflows/` haben Pfadfilter: `ci.yml` (Kern), `dienst.yml`
(Protokoll, Dienst, Zeitgrenzen im Release-Profil), `app.yml` (App und Platte; Windows nur bei
Änderungen an App oder Bau). Eine Änderung nur an der App startet die Tests des Kerns nie;
eine Änderung am Kern prüft auch die Verträge von Dienst und App.

## Ein neues Werkzeug anlegen

Ein Werkzeug ist ein Block, den die Oberfläche mit einem eigenen Werkzeug bearbeitet (die
Skizze `sketch` ist das erste). Im Text ist es ein Abschnitt `<wort> Name [Einheit] "…" … end`.
Der Rahmen steht in `kern/src/werkzeug.rs`. Der Kern senkt jedes Werkzeug ab: Seine inneren
Unbekannten werden Größen `Name.…`, seine Bedingungen und Ergebnisse Blöcke. Struktur,
Löser, Einfluss und Rechengang brauchen daher keinen Sonderfall.

1. Modul `kern/src/werkzeug/<name>.rs` mit einem Typ, der `Werkzeug` umsetzt: `WORT`,
   `ZEILENWOERTER`, `ERGEBNISSE` (Funktionen `f(Name)`, jede ist die innere Größe `Name.f`),
   `EINHEIT` (was im Kopf in eckigen Klammern steht), `lies` (nur die Zeilen innen),
   `innengroessen` (mit Startwert aus der Zeichenlage), `gleichungen` (über `Senke`:
   `innen`, `formel` für Bezüge auf Modellgrößen, `gleichung`), `ast_treu` und
   `formelstuecke` (welche Stücke einer Zeile Formeln über Modellgrößen sind).
2. Einen Zweig in `Werkzeugart` und `Werkzeugblock` und in deren `match`es; der Compiler
   zeigt jede Stelle. Fehler des Werkzeugs als eigenes `enum` mit Zweig in `WerkzeugFehler`.
3. Sonst nichts: Leser, Gliederung, Formatierer, Verzeichnis, Vorschläge und Umbenennen
   lesen die Wörter und Formelstücke über den Rahmen. Das Testwerkzeug `probe`
   (`kern/src/werkzeug/probe.rs`, nur in Tests) zeigt den kleinsten vollständigen Fall.

## Ein Werkzeug in der Oberfläche anlegen

Im Kern steht ein Werkzeug, sobald die Schritte oben getan sind. In Protokoll, Dienst und
Oberfläche kommt es über einen gemeinsamen Rahmen dazu. Die Nachrichten sind für alle
Werkzeuge dieselben:

- **Öffnen**: `WerkzeugAnfrage` → `Werkzeugstand`.
- **Befehl**: `Befehl::Werkzeug` mit `Werkzeugbefehl` (Zeilen einfügen, Zeilen entfernen,
  Wert setzen).
- **Ziehen**: `ZiehAnfrage` → `ZiehAntwort`.

Was je Werkzeug verschieden ist, steht in einem `enum` je Art im gemeinsamen Umschlag
(`protokoll/src/werkzeug.rs`). Der Compiler zeigt jede Stelle:

1. **Protokoll**: einen Zweig in `Werkzeugart`. Dazu je einen in `Werkzeuginhalt` (was die
   Arbeitsfläche zeigt), in `Werkzeugeigen` (eigene Befehle, falls die drei allgemeinen
   nicht reichen), in `Werkzeuggriff` (was sich ziehen lässt) und in `Werkzeuglage` (die
   Lage beim Ziehen).
2. **Dienst** (`dienst/src/werkzeug.rs`): je ein Zweig in `art`, `inhalt` (aus dem
   `Werkzeugblock` des Kerns), `fuehre_aus` für die eigenen Befehle, `mitzuentfernen` und
   `ziehe_werkzeug`. Kopf, Zeilen, Ergebnisse mit Werten, Meldungen an Zeilen,
   Bindungen, Freiheitsgrade und das Lösen nahe der Zeichnung sind gemeinsam. Die
   Wertquelle (Zeichnung oder eine gespeicherte Frage) ist es auch.
3. **Oberfläche**: ein Modul mit der Arbeitsfläche (Vorbild `oberflaeche/src/skizze.rs`)
   und ein `Registereintrag`: Name, Symbol, Knöpfe der Werkzeugleiste (Modus, Handlung,
   Schalter, je mit Taste) und `flaeche`. Dazu ein Zweig in `werkzeugrahmen::eintrag`.

Der Rahmen (`oberflaeche/src/werkzeugrahmen.rs`) bringt für alle Werkzeuge mit:

- den Reiter in der Werkbank (`?ansicht=werkzeug&werkzeug=Name`) und den Eintrag im Baum,
- den Kopf mit Titel, Einheit, Beschreibung und Freiheitsgraden,
- die Wertquelle,
- Rückgängig und Wiederholen über den Text (Strg+Z, Strg+Y),
- die Werkzeugleiste mit Tasten,
- den Dialog „Maß binden“ (`Werkzeugkontext::binden`). Er bindet an eine Größe oder legt
  eine neue an.
- die Ergebnisliste (Beschreibung vor dem Formelzeichen) und die gebundenen Größen,
- die Meldungen des Kerns an den gewählten Zeilen.

Die Arbeitsfläche schickt alles über den `Werkzeugkontext`: `sende`, `sende_alle`, `ziehe`
und `ziehen_vorbei`. Sie meldet ihre möglichen Handlungen (`moeglich`) und die gewählten
Zeilen (`gewaehlt`).

## Entwickeln mit Neuladen

```sh
cargo leptos watch
```

baut bei jeder Änderung neu (Server auf <http://127.0.0.1:3000>). Liegt `target/site/pkg`
neben dem Aufruf, liefert der Server WASM und CSS von dort statt aus der eingebetteten Kopie.

## Codeansicht (CodeMirror)

Der Editor der Codeansicht ist JavaScript und liegt gebündelt als `server/editor.js` im Repo.
Bauen und Server brauchen deshalb kein Node. Wie man ihn nach einer Änderung neu bündelt,
steht in [`oberflaeche/editor/README.md`](../oberflaeche/editor/README.md).

## Klickfolgen im Browser (alte Oberfläche)

Die Klickfolgen gehören zur alten Oberfläche und entfallen mit ihr; die App prüfen die Tests
oben.

`pruefung/*.js` sind Klickfolgen mit Playwright gegen einen laufenden Server. Sie klicken
wie ein Mensch und melden Panik, Seitenfehler, Konsolenfehler und Fehlermeldungen. Sie laufen
nicht in der CI, sondern lokal. Der Kopf jedes Skripts nennt den genauen Aufruf. Die meisten
brauchen einen Server mit `modelle/`, manche zusätzlich einen zweiten mit `pruefung/modelle/`:

```sh
./starten.sh --adresse 127.0.0.1:3000 &
target/release/wirknetz-server --adresse 127.0.0.1:3001 --modelle pruefung/modelle &
node pruefung/folgen.js http://127.0.0.1:3000
node pruefung/rechengang.js http://127.0.0.1:3000 http://127.0.0.1:3001
```

Folgen, die Dateien ändern (`bauen.js`, `zeichnen.js`, `fragen.js`, `gitter.js`,
`nachzug.js`, `teile.js`, `scheibe4.js` bis `scheibe6.js`, `bereich.js`), laufen gegen eine Kopie des
Modellordners:

```sh
kopie=$(mktemp -d) && cp -r modelle/. pruefung/modelle/. "$kopie" && : > "$kopie/leer.wn"
target/release/wirknetz-server --adresse 127.0.0.1:3010 --modelle "$kopie" &
node pruefung/bauen.js http://127.0.0.1:3010 "$kopie"
node pruefung/zeichnen.js http://127.0.0.1:3010 "$kopie"
```

| Skript | Prüft |
| --- | --- |
| `folgen.js` | Suche, Punkt, Nachweis und Fragen |
| `abgleich.js` | Abgleichseite `/modell/<name>/abgleich` |
| `verlauf.js` | Verlauf einer Ergebniszeile |
| `namen.js` | Namen mit Umlauten und griechischen Buchstaben (`messgerät_umlaute`) |
| `zusatz.js` | Zusatzblöcke der Frage (`messgeraet_nachweise`) |
| `erkunden.js` | Arbeitspunkt ziehen, Schieber an den Bekannten |
| `bausteine.js` | Teile auf `getriebe_kette` und geschachtelt auf `getriebe_paar` |
| `vorzeichen.js` | Größen mit Vorzeichen (`getriebestufe_vorzeichen`) |
| `rechengang.js` | aufklappbarer Rechengang |
| `faelle.js` | Fallblöcke, Stufentabellen, Kennlinien |
| `frueh.js` | frühe Auslegung (`kran_frueh`) |
| `diskret.js` | Kataloge, Auswahlen, ganze Zahlen, Nachbarwahl |
| `bestes.js` | Optimierung, Auslegungsfälle |
| `teile.js` | Teile, Anschlüsse und Symbole im Bild |
| `skizze.js` | Skizze öffnen, Werte aus einer Frage, Punkt ziehen, Maß binden, Rückgängig (ändert Dateien) |
| `skizze_zeichnen.js` | „+ Skizze“ in der Ebene, L-Profil zeichnen und bemaßen (voll bestimmt, überbestimmt rot), Maß an eine Größe binden, Kreisrohr, Rahmenauswahl, Umbenennen (ändert Dateien) |
| `bauen.js`, `zeichnen.js` | Bauen in Code und Bild, ein Modell nur aus Gesten |
| `fragen.js`, `gitter.js` | gespeicherte Fragen, Punkte im Gitter |
| `nachzug.js`, `scheibe4.js` … `scheibe6.js`, `bereich.js` | Werte an Plätzen, Werkstatt, Einstieg, Kataloge, Streuung, Frage über einen Bereich |
