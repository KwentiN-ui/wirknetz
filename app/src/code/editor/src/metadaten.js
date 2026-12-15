// Platz und Metadaten am Zeilenende (`@ x, y` und `{Schlüssel: Wert}`): wo sie im Text stehen,
// damit der Editor sie grau setzt und auf Wunsch zu `@…` und `{…}` einklappt. Reine
// Rechnung auf dem Text, ohne CodeMirror; `@` und `{` kommen im Format sonst nur in `"…"`
// vor (Konzept metadaten_inline, Abschnitt 2).

// Alle Bereiche des Texts: {von, bis, art} mit art "platz" (`@ x, y`) oder "klammer"
// (`{…}`, auch über mehrere Zeilen). Positionen sind Zeichen im Text mit Zeilentrenner `\n`
// oder `\r\n` (gezählt wird, was CodeMirror zählt: UTF-16-Einheiten).
export function metaBereiche(text) {
  const bereiche = [];
  let tiefe = 0;
  let klammerVon = -1;
  let pos = 0;
  for (const zeile of text.split("\n")) {
    const ende = pos + zeile.length;
    let inText = false;
    let platzVon = -1;
    let i = 0;
    for (; i < zeile.length; i++) {
      const c = zeile[i];
      if (inText) {
        if (c === '"') inText = false;
        continue;
      }
      if (tiefe === 0) {
        if (c === '"') inText = true;
        else if (c === "#") break;
        else if (c === "@" && platzVon < 0) platzVon = i;
        else if (c === "{") {
          schliessePlatz();
          tiefe = 1;
          klammerVon = pos + i;
        }
      } else if (c === '"') {
        inText = true;
      } else if (c === "#") {
        // Kommentar in der Klammer: bis zum Zeilenende ohne Klammern lesen.
        break;
      } else if (c === "{") {
        tiefe += 1;
      } else if (c === "}") {
        tiefe -= 1;
        if (tiefe === 0) {
          bereiche.push({ von: klammerVon, bis: pos + i + 1, art: "klammer" });
          klammerVon = -1;
        }
      }
    }
    schliessePlatz();
    pos = ende + 1;

    function schliessePlatz() {
      if (platzVon < 0) return;
      const rest = zeile.slice(platzVon, i);
      const kurz = rest.replace(/\s+$/, "");
      bereiche.push({ von: pos + platzVon, bis: pos + platzVon + kurz.length, art: "platz" });
      platzVon = -1;
    }
  }
  // Eine nie geschlossene Klammer geht bis zum Textende.
  if (tiefe > 0 && klammerVon >= 0) bereiche.push({ von: klammerVon, bis: text.length, art: "klammer" });
  return bereiche;
}
