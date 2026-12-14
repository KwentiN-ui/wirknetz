# Entwickeln

## Grundsätze

- **Die Ansicht wartet nie.** Die App ruft `dienst` direkt auf, immer auf einem Arbeitsfaden;
  gerechnet wird nie im Faden der Oberfläche.
- **Blitz-tauglich.** Kein `web-sys`, kein JavaScript außer in `app/src/code/` (Codeansicht)
  und `app/src/ebene/kamera.js` (Zoomen und Schwenken im Webview, weil jedes Ereignis über
  Rust zwei Bilder Verzug kostet; die Rust-Handler bleiben als Ersatz), Eingaben über
  `app::feld`, Zeichnen und Ziehen in Rust, schlichtes CSS. So kann die App später auf
  Dioxus Native wechseln.
- **Die Ansicht zeigt nie alles.** Keine Liste, deren Länge mit dem Modell wächst, wird
  vollständig gezeichnet. Listen kommen begrenzt vom Dienst und nennen ihre Gesamtzahl.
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
  die die App setzt (oder `mit` für einen Abschnitt). Fehlt eine Übersetzung, baut der Code nicht.
  Was der Dienst aufhebt (Meldungen einer Datei), hält er als `Beide<T>` in jeder Sprache.
  Code liest nie den Satz einer Meldung, um etwas zu entscheiden, sondern ihre Art.

## Vor jedem Push

```sh
cargo build
cargo clippy --all-targets
cargo fmt --all --check
```

Der Bau des ganzen Arbeitsbereichs braucht unter Linux die Bibliotheken der Webview:

```sh
sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libgtk-3-dev
```

Unter Windows ist nichts nötig (WebView2 gehört zu Windows 10 und 11).

## Desktop-App bauen und starten

Die Oberfläche ist eine Desktop-App in Dioxus (Crate `app`, Programm `wirknetz`). Sie
rechnet selbst, ohne Netz. Bauen und starten, unter Linux und Windows gleich:

```sh
cargo run -p app --release                 # leeres Fenster, Ordner wählen
cargo run -p app --release -- modelle      # mit diesem Ordner als Projekt
cargo run -p app --release -- modelle/kran_zahlen.wn   # Ordner der Datei, Datei offen
```

Unter Linux läuft die App nativ unter Wayland (WebKit zeichnet über die Grafikkarte).
Bleibt das Fenster mit einem alten Treiber leer, startet `WIRKNETZ_X11=1 cargo run -p app
--release` sie wie die Vorgabe von Dioxus über XWayland und ohne DMA-BUF. Ohne
Wayland-Sitzung nimmt GTK von selbst X11. Mit dem NVIDIA-Treiber startet die App sich selbst
einmal neu mit `WEBKIT_DISABLE_DMABUF_RENDERER=1`, weil WebKit dort keine GBM-Puffer bekommt
(`WIRKNETZ_DMABUF=1` schaltet das ab).

Ohne Argument öffnet die App den zuletzt geöffneten Ordner, sonst die Startseite. Sprache,
zuletzt geöffnete Ordner sowie Größe und Lage des Fensters (`app/src/fensterlage.rs`) stehen in `einstellungen.txt` im Konfigurationsverzeichnis
(`~/.config/wirknetz/`, unter Windows `%APPDATA%\wirknetz\`).

Aufbau der App: Der Zustand eines Fensters (`Fensterzustand` in `app/src/fenster.rs`:
Projekt mit offener Datei, Stand des Ordners, Vorwahl, Felder) liegt oben im Fenster;
Ansichten holen ihn aus dem Kontext. `dienst` wird direkt aufgerufen, immer auf einem
Arbeitsfaden über `use_abfrage` (`app/src/arbeit.rs`): Der Schlüssel der Abfrage enthält den
Stand des Ordners, Antworten auf ältere Schlüssel werden verworfen. Logik der Ansicht als
reine Funktionen schreiben, damit sie ohne Fenster testbar ist.

Installer (Windows-MSI, Linux-AppImage) baut der Workflow **Installer** (Actions →
Installer → Run workflow, auf jedem Zweig; die Dateien liegen danach als Artefakte am Lauf). Lokal geht es mit der Dioxus-CLI in der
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

## Release

Actions → **Release** → Run workflow, Stufe patch, minor oder major. Der Workflow erhöht die
Version des Arbeitsbereichs, baut je System ein portables Archiv (`wirknetz` + `modelle/` +
LICENSE + README) und die Installer, und erst wenn alles gebaut ist, committet er die
Version auf main, setzt den Tag `vX.Y.Z` und legt das GitHub Release mit allen vier Dateien
an. Schlägt ein Bau fehl, bleibt main unberührt. Mit Haken **Probelauf** oder auf einem
anderen Zweig als main baut er nur (Dateien als Artefakte des Laufs) und veröffentlicht
nichts. Die alte Leptos-Oberfläche mit Server liegt zum Nachschlagen in Commit `8a521c3`.

## Tests

```sh
cargo test -p wirknetz-kern                      # Rechenkern
cargo test -p protokoll -p dienst                # Verträge zwischen Kern und Dienst
cargo test -p app -p wirknetz-platte             # Regeln der App, Verträge App/Dienst, Platte
app/pruefung/rauchtest.sh [bild.png]             # App mit Fenster unter Xvfb (nur Linux)
app/pruefung/ebenenmessung.sh <datei.wn>         # Zoomen/Schwenken im Ebenenbild messen (Xvfb)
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
3. **App** (`app/src/werkzeuge/`): ein Zweig in `eintrag(art)` (Name, Symbol, Fläche,
   Leiste, Tasten) und in `Sicht` (was das Werkzeug im Fenster behält), dazu ein Modul mit
   der Arbeitsfläche (Vorbild `app/src/werkzeuge/skizze/`). Der Compiler zeigt den Rest.

Der Rahmen (`app/src/werkzeuge/mod.rs`) bringt für alle Werkzeuge mit: Kopf mit Name,
Bestimmtheit und Wertquelle (Zeichnung, Frage, Punkt), Rückgängig und Wiederholen über den
Text, die Werkzeugliste, Ergebnisse und Bindungen (Beschreibung vor dem Formelzeichen), den
Dialog „Maß setzen oder binden“ (`binden.rs`) und die Meldungen des Kerns an den Zeilen.
Jede Geste ist ein `Werkzeugbefehl` über `aendern::fuehre`.

## Codeansicht (CodeMirror)

Der Editor der Codeansicht ist JavaScript und liegt gebündelt als `app/src/code/codemirror.js`
im Repo. Bauen braucht deshalb kein Node. Wie man ihn nach einer Änderung neu bündelt, steht
in [`app/src/code/editor/README.md`](../app/src/code/editor/README.md).
