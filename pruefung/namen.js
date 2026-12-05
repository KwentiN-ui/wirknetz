// Klickfolgen auf dem Umlaut-Modell messgerät_umlaute gegen einen laufenden Server (nicht
// Teil der CI). Namen mit Umlauten und griechischen Buchstaben müssen den Weg Adresse,
// Server, Antwort, Adresse unverändert überstehen.
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   node pruefung/namen.js http://127.0.0.1:3000
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const SEITE = `${basis}/modell/messgerät_umlaute`;

// Seit M18 B5 steht der Verlauf in der unteren Zeile der Werkbank, die Antwort rechts;
// geprüft wird beides zusammen.
const antwortText = async p => p.evaluate(() => {
  // Fragen-Werkbank: Kopf, alle Werkzeuge (auch verdeckte Reiter) und der Verlauf.
  const ws = [...document.querySelectorAll('.werkzeug.verborgen')];
  ws.forEach(w => w.classList.remove('verborgen'));
  const t = [...document.querySelectorAll('.ergebniskopf, section.feld.rechts .feld-inhalt, section.feld.unten .feld-inhalt')]
    .map(e => e.innerText).join('\n');
  ws.forEach(w => w.classList.add('verborgen'));
  return t;
});
async function groesse(p, suche, name) {
  await p.locator('input[type=search]').nth(0).fill(suche);
  await p.locator('ul.treffer button', { hasText: new RegExp(`^${name} \\[`) }).first().click();
}
async function nachweis(p) {
  await p.locator('input[type=search]').nth(1).fill('Spann');
  await p.locator('ul.treffer button', { hasText: 'Spannungsnachweis' }).first().click();
}
async function fragen(p) {
  await p.waitForTimeout(600);
  await ruhig(p);
}
async function ruhig(p) {
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => /Ergebnis|Fehler|Noch keine Frage/.test(document.querySelectorAll('section.bereich')[1]?.innerText || ''));
  await p.waitForTimeout(200);
}
function frage(p) {
  const q = new URL(p.url()).searchParams;
  return { gesucht: q.getAll('gesucht'), bekannt: q.getAll('bekannt').map(b => b.split(':')[0]) };
}

// [Name, Folge, erwarteter Text im Antwortbereich]
const FOLGEN = [
  ['Punkt, ε (Suche "ε"), Nachweis, Fragen', async p => {
    await p.click('text=Punkt übernehmen: Bezug'); await groesse(p, 'ε', 'ε'); await nachweis(p); await fragen(p);
    const f = frage(p);
    if (!f.gesucht.includes('ε')) throw new Error('ε fehlt in der Adresse: ' + p.url());
    if (!f.bekannt.includes('Rückenhöhe') || !f.bekannt.includes('σ_zul')) throw new Error('Umlaut-Namen fehlen: ' + p.url());
  }, /ε = 0\.001005[\s\S]*Rückenhöhe/],
  ['… neu laden: dieselbe Antwort', async p => {
    await p.click('text=Punkt übernehmen: Bezug'); await groesse(p, 'ε', 'ε'); await fragen(p);
    const vorher = p.url();
    await p.reload(); await ruhig(p);
    if (p.url() !== vorher) throw new Error('Adresse geändert: ' + p.url());
  }, /ε = 0\.001005/],
  ['… zurück: Frage ohne ε, dann wieder vor', async p => {
    await p.click('text=Punkt übernehmen: Bezug'); await fragen(p);
    await groesse(p, 'ε', 'ε'); await fragen(p);
    await p.goBack(); await ruhig(p);
    if (frage(p).gesucht.includes('ε')) throw new Error('nach Zurück noch ε');
    await p.goForward(); await ruhig(p);
  }, /ε = 0\.001005/],
  ['Suche in Großbuchstaben: "RÜCKEN" findet die Masse des Rückens', async p => {
    // Rückenhöhe steht nach dem Punkt schon in der Frage und fehlt unter den Treffern.
    await p.click('text=Punkt übernehmen: Bezug'); await groesse(p, 'ε', 'ε');
    await p.locator('input[type=search]').nth(0).fill('RÜCKEN');
    // Auf die Treffer warten: zählen allein liest die Liste vor der Antwort.
    await p.locator('ul.treffer button', { hasText: /^m \[kg\] Masse des Rückens/ }).first().waitFor().catch(() => { throw new Error('Masse des Rückens nicht gefunden'); });
    await fragen(p);
  }, /ε = 0\.001005/],
  ['Verlauf ε über Rückenhöhe', async p => {
    await p.click('text=Punkt übernehmen: Bezug'); await groesse(p, 'ε', 'ε'); await nachweis(p); await fragen(p);
    await p.locator('td.name a:text-is("Rückenhöhe")').first().click(); await ruhig(p);
    if (new URL(p.url()).searchParams.get('verlauf') !== 'ε:Rückenhöhe') throw new Error('Wahl falsch: ' + p.url());
    if (await p.locator('.verlauf-bild polyline.modell').count() !== 1) throw new Error('kein Bild');
  }, /Verlauf von ε über Rückenhöhe/],
];

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge, erwartet] of FOLGEN) {
    const p = await b.newPage({ viewport: { width: 1400, height: 1000 } });
    const probleme = [];
    p.on('pageerror', e => probleme.push('Seitenfehler: ' + e.message));
    p.on('console', m => { if (m.type() === 'error') probleme.push('Konsole: ' + m.text().split('\n').slice(0, 2).join(' ')); });
    p.setDefaultTimeout(8000);
    try {
      const antwort = await p.goto(SEITE);
      if (antwort.status() !== 200) probleme.push(`Status ${antwort.status()} für die Modellseite`);
      await p.waitForLoadState('networkidle');
      await folge(p);
      const text = await antwortText(p);
      if (!erwartet.test(text)) probleme.push('erwartet ' + erwartet + ', steht: ' + text.slice(0, 300).replace(/\n/g, ' | '));
    } catch (e) {
      probleme.push('Abbruch: ' + e.message.split('\n')[0]);
    }
    console.log(`${probleme.length ? 'FEHLER' : 'ok    '} ${name}`);
    for (const x of probleme) console.log('       ' + x);
    if (probleme.length) fehlgeschlagen++;
    await p.close();
  }
  await b.close();
  process.exit(fehlgeschlagen ? 1 : 0);
})();
