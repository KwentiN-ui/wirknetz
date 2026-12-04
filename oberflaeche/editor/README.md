# Codeansicht (CodeMirror 6)

`src/editor.js` setzt CodeMirror 6 an jedes Element mit `data-wn-editor` und spricht mit der
Oberfläche nur über DOM-Ereignisse (siehe Kopf von `src/editor.js`). Gebündelt wird es zu
`server/editor.js`; diese Datei liegt im Repo, der Server bettet sie ein und liefert sie unter
`/editor.js` aus. CI und Server brauchen kein Node.

## Neu bauen

Nach jeder Änderung an `src/editor.js` oder an den Versionen in `package.json`:

```sh
cd oberflaeche/editor
npm ci          # genau die Versionen aus package-lock.json
npm run bauen   # schreibt ../../server/editor.js
```

Der Kopf von `server/editor.js` nennt die gebündelten Pakete mit Version. Beide Dateien
(`package-lock.json` und `server/editor.js`) gehören in denselben Commit.

## Versionen ändern

Versionen stehen fest (ohne `^`) in `package.json`. Neue Version eintragen, `npm install`,
`npm run bauen`, Klickfolgen `pruefung/bauen.js` laufen lassen.
