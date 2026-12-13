# Codeansicht (CodeMirror 6)

`src/codeansicht.js` ist der gemeinsame Kern: CodeMirror 6 an einem Gastelement, angesprochen
nur über DOM-Ereignisse (siehe Kopf der Datei); Anfragen (Vorschläge, Auskunft, Korrekturen,
Formatieren) gehen über eine `frage`-Funktion, die der Einstieg mitgibt. Zwei Einstiege:

- `src/editor.js` (Leptos-Oberfläche): fragt den Server über fetch, gebündelt zu
  `server/editor.js` (der Server bettet sie ein und liefert sie unter `/editor.js` aus).
- `src/app.js` (Desktop-App): legt nur `window.wnCodeansicht` an, gebündelt zu
  `app/src/code/codemirror.js`; die App bettet sie ein, `app/src/code/bruecke.js` fragt Rust
  über den Kanal von Dioxus.

Beide gebauten Dateien liegen im Repo. CI, Server und App brauchen kein Node.

## Neu bauen

Nach jeder Änderung an `src/editor.js` oder an den Versionen in `package.json`:

```sh
cd oberflaeche/editor
npm ci          # genau die Versionen aus package-lock.json
npm run bauen   # schreibt ../../server/editor.js und ../../app/src/code/codemirror.js
```

Der Kopf der gebauten Dateien nennt die gebündelten Pakete mit Version. `package-lock.json`
und beide gebauten Dateien gehören in denselben Commit.

## Versionen ändern

Versionen stehen fest (ohne `^`) in `package.json`. Neue Version eintragen, `npm install`,
`npm run bauen`, Klickfolgen `pruefung/bauen.js` laufen lassen.
