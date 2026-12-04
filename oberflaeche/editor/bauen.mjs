// Baut ../../server/editor.js aus src/editor.js. Im Kopf der gebauten Datei stehen die
// Versionen aller gebündelten Pakete, so wie sie in node_modules liegen.
import { build } from "esbuild";
import { readFileSync, readdirSync } from "node:fs";

const lock = JSON.parse(readFileSync("package-lock.json", "utf8"));
const pakete = Object.entries(lock.packages)
  .filter(([pfad, p]) => pfad.startsWith("node_modules/") && !p.dev_only && pfad !== "node_modules/esbuild" && !pfad.startsWith("node_modules/@esbuild/"))
  .map(([pfad, p]) => `${pfad.slice("node_modules/".length)} ${p.version}`)
  .sort();
readdirSync("node_modules"); // bricht ab, wenn npm ci fehlt

await build({
  entryPoints: ["src/editor.js"],
  bundle: true,
  minify: true,
  format: "iife",
  target: "es2020",
  legalComments: "eof",
  outfile: "../../server/editor.js",
  banner: {
    js: `/* wirknetz Codeansicht, gebaut mit esbuild ${lock.packages["node_modules/esbuild"].version} aus oberflaeche/editor.\n * Gebündelt: ${pakete.join(", ")} */`,
  },
});
