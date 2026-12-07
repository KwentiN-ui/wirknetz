// Gemeinsame Helfer der Klickskripte für die Fragen-Werkbank (Revision 2).
//
// Die Antwort steht im Ergebniskopf (Wert je gesuchter Größe), in den Werkzeugen rechts
// (Reiter, auch verdeckte) und im Verlauf unten. `antwortText` liest alles zusammen und
// schreibt die Werte des Kopfs als Zeilen `name = zahl` (Punkt statt Komma, ohne „≈“), damit
// die Prüfungen eine einheitliche Form haben.

const antwortText = async p => p.evaluate(() => {
  // Vier geltende Stellen in der Schreibweise der Prüfungen: Punkt als Dezimalzeichen,
  // außerhalb von 1e-3 bis 1e5 mit Zehnerpotenz in Dreierschritten (`95.26e6`).
  function vierStellen(x) {
    if (!Number.isFinite(x)) return String(x);
    if (x === 0) return '0';
    const stellen = 4;
    const p = b => Math.floor(Math.log10(b));
    const geltend = y => {
      const b = Math.abs(y);
      const q = p(b);
      if (q >= stellen - 1) {
        const stufe = 10 ** (q - stellen + 1);
        return String(Math.round(y / stufe) * stufe);
      }
      let t = y.toFixed(stellen - 1 - q);
      if (Math.abs(Number(t)) >= 10 ** (q + 1) && stellen - 1 - q > 0) t = y.toFixed(stellen - 2 - q);
      return t.includes('.') ? t.replace(/0+$/, '').replace(/\.$/, '') : t;
    };
    const b = Math.abs(x);
    if (b >= 1e-3 && b < 1e5) return geltend(x);
    let ex = Math.floor(p(b) / 3) * 3;
    let m = x / 10 ** ex;
    if (geltend(Math.abs(m)).startsWith('1000')) { ex += 3; m = x / 10 ** ex; }
    return `${geltend(m)}e${ex}`;
  }
  const verdeckt = [...document.querySelectorAll('.werkzeug.verborgen')];
  verdeckt.forEach(w => w.classList.remove('verborgen'));
  // Sätze und Zahlen des Verlaufs stehen eingeklappt darunter.
  const zu = [...document.querySelectorAll('details.verlauf-details:not([open])')];
  zu.forEach(d => { d.open = true; });
  const kopf = [...document.querySelectorAll('.ergebniskopf .kopf-wert')].map(k => {
    const name = (k.querySelector('.kopf-name .zeichen')?.textContent || '').trim();
    const z = k.querySelector('.kopf-zahl');
    const roh = z?.dataset.wert;
    if (!roh) return `${name} = ${(z?.textContent || '').trim()}`;
    const e = z.dataset.einheit || '';
    const zahl = vierStellen(Number(roh)) + (e && e !== '1' ? ' ' + e : '');
    return `${name} = ${zahl}`;
  }).join('\n');
  const rest = [...document.querySelectorAll('.ergebniskopf, .kopf-fehler, section.feld.rechts .feld-inhalt, section.feld.unten .feld-inhalt')]
    .map(e => e.innerText).join('\n');
  verdeckt.forEach(w => w.classList.add('verborgen'));
  zu.forEach(d => { d.open = false; });
  return kopf + '\n' + rest;
});

// Zahl einer gesuchten Größe aus dem Kopf; NaN, wenn sie keine Zahl hat.
const wert = async (p, name) => p.evaluate(n => {
  for (const k of document.querySelectorAll('.ergebniskopf .kopf-wert')) {
    if ((k.querySelector('.kopf-name .zeichen')?.textContent || '').trim() !== n) continue;
    const t = k.querySelector('.kopf-zahl')?.dataset.wert;
    return t ? Number(t) : NaN;
  }
  return NaN;
}, name);

// Ruhe: keine Rechnung unterwegs, kein Verlauf im Bau.
async function ruhig(p) {
  await p.waitForTimeout(500);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => !document.querySelector('.kopf-zustand.rechnet')
    && !/Rechne|Suche …/.test(document.querySelector('section.feld.unten')?.innerText || ''));
  await p.waitForTimeout(200);
}

// Fehler der Frage (schwebt unter dem Kopf) oder leer.
const fehlerText = async p => {
  const f = p.locator('.kopf-fehler');
  return (await f.count()) ? f.first().innerText() : '';
};

// Wählt einen Eingang in der Einfluss-Matrix: die x-Achse des Verlaufs folgt.
async function verlaufUeber(p, ueber) {
  await p.click('[data-werkzeug="einfluss"]');
  // textContent statt :text-is: der Pfad eines Teils steht in einem eigenen Element.
  const zeichen = new RegExp(`^${ueber.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`);
  await p.locator('table.matrix td.eingang', { has: p.locator('.zeichen', { hasText: zeichen }) }).first().click();
  await ruhig(p);
}

// Öffnet einen Reiter der Werkzeuge rechts (einfluss, nachweise, rechengang, bestes, rechnung).
async function reiter(p, name) {
  await p.click(`[data-werkzeug="${name}"]`);
  await p.waitForTimeout(100);
}

// Klappt einen Abschnitt der Frage auf (details.frage-abschnitt, Titel am Anfang).
async function abschnitt(p, titel) {
  await p.evaluate(t => {
    for (const d of document.querySelectorAll('details.frage-abschnitt')) {
      if ((d.querySelector('summary')?.textContent || '').trim().startsWith(t)) d.open = true;
    }
  }, titel);
}

// Klappt unter den Verlaufsstreifen „Legende, Sätze und Zahlen“ auf.
async function verlaufDetails(p) {
  await p.evaluate(() => document.querySelectorAll('details.verlauf-details').forEach(d => { d.open = true; }));
}

// Nachweis in die Frage nehmen. Passende Nachweise kommen mit einer neuen gesuchten Größe von
// selbst dazu; steht er schon da, bleibt es dabei.
async function nachweisDazu(p, name) {
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  if (await p.locator('ul.nachweise li', { hasText: name }).count()) return;
  await p.locator('input[type=search]').nth(1).fill(name.slice(0, 5));
  await p.locator('ul.treffer button', { hasText: name }).first().click();
}

module.exports = { nachweisDazu, antwortText, wert, ruhig, fehlerText, verlaufUeber, reiter, abschnitt, verlaufDetails };
