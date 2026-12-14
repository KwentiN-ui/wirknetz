// Baut ../codemirror.js (app/src/code/codemirror.js) aus src/app.js. Im Kopf der gebauten
// Datei stehen die Versionen aller gebündelten Pakete, so wie sie in node_modules liegen.
import { build } from "esbuild";
import { readFileSync, readdirSync } from "node:fs";

const lock = JSON.parse(readFileSync("package-lock.json", "utf8"));
const pakete = Object.entries(lock.packages)
  .filter(([pfad, p]) => pfad.startsWith("node_modules/") && !p.dev_only && pfad !== "node_modules/esbuild" && !pfad.startsWith("node_modules/@esbuild/"))
  .map(([pfad, p]) => `${pfad.slice("node_modules/".length)} ${p.version}`)
  .sort();
readdirSync("node_modules"); // bricht ab, wenn npm ci fehlt

const kopf = `/* wirknetz Codeansicht (Desktop-App), gebaut mit esbuild ${lock.packages["node_modules/esbuild"].version} aus app/src/code/editor.\n * Gebündelt: ${pakete.join(", ")} */`;

// JavaScript der Codeansicht neben bruecke.js (sonst nur app/src/ebene/kamera.js), eingebettet über include_str! in bruecke.rs.
await build({
  entryPoints: ["src/app.js"],
  outfile: "../codemirror.js",
  bundle: true,
  minify: true,
  format: "iife",
  target: "es2020",
  legalComments: "eof",
  banner: { js: kopf },
});
