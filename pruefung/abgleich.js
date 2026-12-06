// Klickfolgen auf der Abgleichseite gegen einen laufenden Server (nicht Teil der CI).
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   node pruefung/abgleich.js http://127.0.0.1:3000
//
// Jede Folge startet auf einer frischen Seite von messgeraet_feld und verlangt: keine
// Panik, kein Seitenfehler, am Ende den erwarteten Text (oder die erwartete Meldung).
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const SEITE = `${basis}/modell/messgeraet_feld/abgleich`;

const reihe = (p, name) => p.selectOption('select[aria-label=Datenreihe]', name);
const punkt = p => p.click('text=Punkt übernehmen: Bezug');
const vorschlag = (p, name) => p.click(`button:has-text("als frei übernehmen: ${name}")`);
const wert = (p, name, text) => p.fill(`input[aria-label="Wert von ${name}"]`, text);
const rolle = (p, name, wahl) => p.selectOption(`select[aria-label="Rolle von ${name}"]`, wahl);
const spalte = (p, titel, wahl) => p.selectOption(`select[aria-label="Rolle von ${titel}"]`, wahl);
const vorschlagText = p => p.locator('section.bereich').nth(1).innerText();
async function abgleichen(p) {
  await p.click('button.fragen');
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => !/Gleiche ab …/.test(document.querySelectorAll('section.bereich')[1]?.innerText || ''));
  await p.waitForTimeout(200);
}
async function grundstellung(p, name = 'Feld_ab_zwei') {
  await reihe(p, name); await punkt(p);
  await vorschlag(p, 'kd'); await vorschlag(p, 'E');
  await wert(p, 'kd', '1000'); await wert(p, 'E', '3e9');
}
async function groesse(p, name) {
  await p.locator('input[type=search]').fill(name);
  await p.locator('ul.treffer button', { hasText: new RegExp(`^${name} \\[`) }).first().click();
}

// [Name, Folge, erwarteter Text im Vorschlag, Fehlermeldung erwartet]
const FOLGEN = [
  ['Reihe, Punkt, Vorschläge, Abgleichen', async p => { await grundstellung(p); await abgleichen(p); }, /kd\s+1000 mV\/V\s+162/, false],
  ['… Als Frage öffnen, Zurück, andere Reihe', async p => {
    await grundstellung(p); await abgleichen(p);
    await p.click('text=Als Frage öffnen');
    await p.waitForFunction(() => /^U\b/.test(document.querySelector('.kopf-wert .kopf-name .zeichen')?.textContent || ''));
    if (!/\/modell\/messgeraet_feld\?/.test(p.url())) throw new Error('nicht auf der Arbeitsseite: ' + p.url());
    await p.goBack(); await p.waitForTimeout(800);
    await reihe(p, 'Feld_gewichtet'); await abgleichen(p);
  }, /fest, etwa/, false],
  ['Feldversuch endet am Rand', async p => { await grundstellung(p, 'Feldversuch'); await abgleichen(p); }, /am oberen Rand/, false],
  ['b frei: E und b nur gemeinsam', async p => {
    await grundstellung(p); await rolle(p, 'b', 'frei'); await abgleichen(p);
  }, /(E und b|b und E) nur gemeinsam fest: (E\/b|b\/E) bleibt, wie gestartet/, false],
  ['Rollen tauschen: nichts gemessen, dann zurück', async p => {
    await grundstellung(p); await spalte(p, 'U [mV/V]', 'eingestellt'); await abgleichen(p);
    if (!/keine Spalte ist gemessen/.test(await vorschlagText(p))) throw new Error('Meldung fehlt');
    await spalte(p, 'U [mV/V]', 'gemessen'); await abgleichen(p);
  }, /162/, false],
  ['Startwert unlesbar, dann richtig', async p => {
    await grundstellung(p); await wert(p, 'kd', 'abc'); await abgleichen(p);
    if (await p.locator('tr.fehler').count() !== 1) throw new Error('Zeile kd nicht markiert');
    await wert(p, 'kd', '1000'); await abgleichen(p);
  }, /162/, false],
  ['Startwert -5 und 0, dann richtig', async p => {
    await grundstellung(p);
    for (const start of ['-5', '0']) {
      await wert(p, 'kd', start); await abgleichen(p);
      if (await p.locator('tr.fehler').count() !== 1) throw new Error(`Zeile kd bei ${start} nicht markiert`);
      if (!/für kd muss positiv sein/.test(await vorschlagText(p))) throw new Error(`Meldung bei ${start} fehlt`);
    }
    await wert(p, 'kd', '1000'); await abgleichen(p);
  }, /162/, false],
  ['Suche, Entfernen, Reihe wechseln', async p => {
    // rho steht nach dem Punkt schon da und fehlt deshalb unter den Treffern: erst
    // entfernen, dann wieder suchen.
    await grundstellung(p);
    await p.click('tr:has(td.name:text-is("rho")) button:has-text("Entfernen")');
    await groesse(p, 'rho');
    await p.click('tr:has(td.name:text-is("rho")) button:has-text("Entfernen")');
    await reihe(p, 'Feldversuch'); await reihe(p, 'Feld_gewichtet'); await abgleichen(p);
  }, /fest, etwa/, false],
  ['Keine freie Größe', async p => { await reihe(p, 'Feld_ab_zwei'); await punkt(p); await abgleichen(p); }, /Noch kein Abgleich/, false],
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
      await p.goto(SEITE);
      await p.waitForLoadState('networkidle');
      await folge(p);
      const text = await vorschlagText(p);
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
