// Klickfolgen für Zusatzblöcke (M6 Teil B) auf messgeraet_nachweise gegen einen laufenden
// Server (nicht Teil der CI): anlegen, fragen, entfernen, fragen, aus dem Wertfeld
// umwandeln, zurück. Kein Seitenfehler, keine Konsolenfehler.
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   node pruefung/zusatz.js http://127.0.0.1:3000
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const SEITE = `${basis}/modell/messgeraet_nachweise`;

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
async function groesse(p, name) {
  await p.locator('input[type=search]').nth(0).fill(name);
  await p.locator('ul.treffer button', { hasText: new RegExp(`^${name} \\[`) }).first().click();
}
async function rolle(p, name, wahl, wert) {
  await p.selectOption(`select[aria-label="Rolle von ${name}"]`, wahl);
  if (wert !== undefined) await p.fill(`input[aria-label="Wert von ${name}"]`, wert);
}
async function zusatz(p, text) {
  await p.fill('textarea.zusatz', text);
  await p.click('button:text-is("Hinzufügen")');
}
const zeile = (p, text) => p.locator('ul.zusatzbloecke li', { hasText: text });
async function fragen(p) {
  await p.waitForTimeout(600);
  await ruhig(p);
}
async function ruhig(p) {
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => /Ergebnis|Fehler|Noch keine Frage|Formel|Zusatzblock/.test(document.querySelectorAll('section.bereich')[1]?.innerText || ''));
  await p.waitForTimeout(200);
}
const abfrage = p => new URL(p.url()).searchParams;
async function grundfrage(p) {
  await p.click('text=Punkt übernehmen: Bezug');
  await groesse(p, 'eps');
}
const PROBE = 'Probe: eps*E <= 200e6';

// [Name, Folge, erwarteter Text im Antwortbereich]
const FOLGEN = [
  ['Anlegen: Probe als Nachweis, Fragen', async p => {
    await grundfrage(p); await zusatz(p, PROBE);
    await zeile(p, 'Probe').locator('input[type=checkbox]').check();
    await fragen(p);
    const q = abfrage(p);
    if (!q.getAll('zusatz').includes(PROBE)) throw new Error('zusatz fehlt in der Adresse: ' + p.url());
    if (!q.getAll('nachweis').includes('Probe')) throw new Error('Nachweis fehlt: ' + p.url());
    if (await p.locator('.nachweis .etikett:text-is("Zusatz")').count() !== 1) throw new Error('Etikett in der Reichweite fehlt');
    if (await p.locator('g.block.zusatz').count() !== 1) throw new Error('Zusatzblock im Bild nicht gestrichelt');
  }, /Probe[\s\S]*Auslastung 1[.,]05[\s\S]*verletzt/],
  ['… Entfernen, Fragen: kein Zusatzblock mehr', async p => {
    await grundfrage(p); await zusatz(p, PROBE);
    await zeile(p, 'Probe').locator('input[type=checkbox]').check();
    await fragen(p);
    await zeile(p, 'Probe').locator('button:text-is("Entfernen")').click();
    await fragen(p);
    const q = abfrage(p);
    if (q.getAll('zusatz').length || q.getAll('nachweis').length) throw new Error('Reste in der Adresse: ' + p.url());
  }, /Kein Nachweis gewählt/],
  ['Ungleichung ohne Nachweis: Hinweis „geht nicht ein“', async p => {
    await grundfrage(p); await zusatz(p, PROBE); await fragen(p);
  }, /Zusatzblock Probe geht nicht in die Antwort ein/],
  ['Überzählig: Fehler markiert die Zeile', async p => {
    await grundfrage(p); await zusatz(p, 'Verhaeltnis: h = 0.175*b'); await fragen(p);
    if (await p.locator('ul.zusatzbloecke li.fehler').count() !== 1) throw new Error('Zeile nicht markiert');
  }, /Zusatzblock Verhaeltnis/],
  ['Unlesbar: Fehler nennt die Eingabe, Zeile markiert', async p => {
    await grundfrage(p); await zusatz(p, 'X: h = 2*gibtsnicht'); await fragen(p);
    if (await p.locator('ul.zusatzbloecke li.fehler').count() !== 1) throw new Error('Zeile nicht markiert');
  }, /Zusatzblock "X: h = 2\*gibtsnicht"/],
  ['Waage mit Zustellung: Etikett Zusatz', async p => {
    await grundfrage(p); await rolle(p, 'c', 'frei'); await zusatz(p, 'Zustellung: c = 0.05*L'); await fragen(p);
    if (await p.locator('.waage-name .etikett').count() < 1) throw new Error('Etikett in der Waage fehlt');
  }, /eps über L: Exponent \+?0[.,]9/],
  ['Modellzeile kopieren', async p => {
    await grundfrage(p); await zusatz(p, PROBE);
    await zeile(p, 'Probe').locator('button:text-is("Als Modellzeile kopieren")').click();
    const wert = await p.locator('.modellzeile').inputValue();
    if (wert !== 'block ' + PROBE) throw new Error('Modellzeile: ' + wert);
    await fragen(p);
  }, /Ergebnis/],
  ['Umwandeln aus dem Wertfeld, dann zurück', async p => {
    await p.click('text=Punkt übernehmen: Bezug');
    await groesse(p, 'eps'); await rolle(p, 'eps', 'bekannt', '1.00497e-3');
    await rolle(p, 'b', 'gesucht'); await rolle(p, 'h', 'bekannt', '0.175*b');
    await fragen(p);
    if (!/keine Zahl, sondern eine Formel/.test(await antwortText(p))) throw new Error('kein Formel-Fehler: ' + (await antwortText(p)).slice(0, 200));
    const fehlerAdresse = p.url();
    await p.click('button:text-is("Als Zusatzblock übernehmen")'); await ruhig(p);
    const q = abfrage(p);
    if (!q.getAll('zusatz').includes('Formel h: h = 0.175*b')) throw new Error('Zusatzblock fehlt: ' + p.url());
    if (!q.getAll('frei').includes('h')) throw new Error('h nicht frei: ' + p.url());
    if (!/b = 0[.,]07[56]/.test(await antwortText(p))) throw new Error('b falsch: ' + (await antwortText(p)).slice(0, 200));
    await p.goBack(); await ruhig(p);
    if (p.url() !== fehlerAdresse) throw new Error('Zurück landet auf ' + p.url());
    await p.goForward(); await ruhig(p);
  }, /b = 0[.,]07[56]/],
  ['Neu laden: Zusatzblock und Nachweis bleiben', async p => {
    await grundfrage(p); await zusatz(p, PROBE);
    await zeile(p, 'Probe').locator('input[type=checkbox]').check();
    await fragen(p);
    await p.reload(); await ruhig(p);
    if (!(await zeile(p, 'Probe').locator('input[type=checkbox]').isChecked())) throw new Error('Nachweis nicht gewählt');
    await fragen(p);
    if (!abfrage(p).getAll('nachweis').includes('Probe')) throw new Error('Nachweis verloren: ' + p.url());
  }, /verletzt/],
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
