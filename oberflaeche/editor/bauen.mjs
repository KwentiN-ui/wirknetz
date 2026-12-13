// Baut ../../server/editor.js aus src/editor.js (Leptos) und ../../app/src/code/codemirror.js
// aus src/app.js (Desktop-App). Im Kopf der gebauten Datei stehen die
// Versionen aller gebündelten Pakete, so wie sie in node_modules liegen.
import { build } from "esbuild";
import { readFileSync, readdirSync } from "node:fs";

const lock = JSON.parse(readFileSync("package-lock.json", "utf8"));
const pakete = Object.entries(lock.packages)
  .filter(([pfad, p]) => pfad.startsWith("node_modules/") && !p.dev_only && pfad !== "node_modules/esbuild" && !pfad.startsWith("node_modules/@esbuild/"))
  .map(([pfad, p]) => `${pfad.slice("node_modules/".length)} ${p.version}`)
  .sort();
readdirSync("node_modules"); // bricht ab, wenn npm ci fehlt

const kopf = (wo) =>
  `/* wirknetz Codeansicht (${wo}), gebaut mit esbuild ${lock.packages["node_modules/esbuild"].version} aus oberflaeche/editor.\n * Gebündelt: ${pakete.join(", ")} */`;
const gemeinsam = { bundle: true, minify: true, format: "iife", target: "es2020", legalComments: "eof" };

// Leptos-Oberfläche (Server liefert /editor.js aus).
await build({
  ...gemeinsam,
  entryPoints: ["src/editor.js"],
  outfile: "../../server/editor.js",
  banner: { js: kopf("Server") },
});

// Desktop-App: einziges JavaScript der App, eingebettet in app/src/code/.
await build({
  ...gemeinsam,
  entryPoints: ["src/app.js"],
  outfile: "../../app/src/code/codemirror.js",
  banner: { js: kopf("Desktop-App") },
});
