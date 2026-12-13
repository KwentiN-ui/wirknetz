// Einstieg der Leptos-Oberfläche: CodeMirror (codeansicht.js) an jedem Element mit
// data-wn-editor, Anfragen an den Server über fetch (/api/editor_…, JSON), Sprache aus
// `<html lang>`. Die Ereignisse am Gastelement beschreibt der Kopf von codeansicht.js.
import { erzeuge } from "./codeansicht.js";
// Vervollständigen in Formelfeldern der Oberfläche (ohne CodeMirror, im selben Bündel).
import "./formel.js";

/** Sprache der Seite: der Server schreibt sie in `<html lang>`. */
const englisch = () => document.documentElement.lang === "en";

async function frageServer(endpunkt, anfrage) {
  try {
    const r = await fetch(`/api/${endpunkt}`, {
      method: "POST",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      body: anfrage === null ? "{}" : JSON.stringify({ anfrage }),
    });
    if (!r.ok) return null;
    return await r.json();
  } catch {
    return null;
  }
}

// Jedes Element mit data-wn-editor bekommt genau einen Editor, auch wenn die Oberfläche
// es erst später einsetzt.
function suche() {
  for (const gast of document.querySelectorAll("[data-wn-editor]")) {
    if (!gast.wnEditor) erzeuge(gast, { frage: frageServer, englisch });
  }
}

new MutationObserver(suche).observe(document.documentElement, { childList: true, subtree: true });
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", suche);
} else {
  suche();
}
