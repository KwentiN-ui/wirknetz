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

## Tests

```sh
cargo test -p wirknetz-kern                                     # Rechenkern
cargo test -p protokoll -p dienst -p oberflaeche -p server     # Verträge und Seiten
```

Getestet wird gezielt: die Verträge zwischen den Crates und wichtiges Verhalten, keine
Nebensächlichkeiten. Beide Workflows in `.github/workflows/` haben Pfadfilter. Eine Änderung
nur an der Oberfläche startet die Tests des Kerns nicht. Eine Änderung am Kern prüft auch den
Bau von Protokoll, Dienst und Server.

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

## Klickfolgen im Browser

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
| `bestes.js` | Optimierung, Lastfälle |
| `teile.js` | Teile, Anschlüsse und Symbole im Bild |
| `bauen.js`, `zeichnen.js` | Bauen in Code und Bild, ein Modell nur aus Gesten |
| `fragen.js`, `gitter.js` | gespeicherte Fragen, Punkte im Gitter |
| `nachzug.js`, `scheibe4.js` … `scheibe6.js`, `bereich.js` | Werte an Plätzen, Werkstatt, Einstieg, Kataloge, Streuung, Frage über einen Bereich |
