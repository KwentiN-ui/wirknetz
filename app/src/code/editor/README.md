# Codeansicht (CodeMirror 6)

`src/codeansicht.js` ist der Kern: CodeMirror 6 an einem Gastelement, angesprochen nur über
DOM-Ereignisse (siehe Kopf der Datei); Anfragen (Vorschläge, Auskunft, Korrekturen,
Formatieren) gehen über eine `frage`-Funktion, die der Einstieg mitgibt.

`src/app.js` legt nur `window.wnCodeansicht` an und wird zu `../codemirror.js` gebündelt. Die
App bettet die Datei ein (`../bruecke.rs`), `../bruecke.js` fragt Rust über den Kanal von
Dioxus. Kein fetch, kein Server.

Die gebaute Datei liegt im Repo. CI und App brauchen kein Node.

## Neu bauen

Nach jeder Änderung an `src/` oder an den Versionen in `package.json`:

```sh
cd app/src/code/editor
npm ci          # genau die Versionen aus package-lock.json
npm run bauen   # schreibt ../codemirror.js
```

Der Kopf der gebauten Datei nennt die gebündelten Pakete mit Version. `package-lock.json`
und die gebaute Datei gehören in denselben Commit.

## Versionen ändern

Versionen stehen fest (ohne `^`) in `package.json`. Neue Version eintragen, `npm install`,
`npm run bauen`, die App starten und in der Codeansicht tippen, vervollständigen, formatieren.
