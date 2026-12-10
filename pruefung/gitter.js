// Klickfolge "Punkte im Gitter" (GUI Scheibe 4, Teil B) gegen einen Server auf einer KOPIE
// von modelle/; die Folge ändert messgeraet.wn. Kein Seitenfehler, keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && cp -r modelle/. "$kopie"
//   wirknetz-server --adresse 127.0.0.1:3011 --modelle "$kopie" &
//   node pruefung/gitter.js http://127.0.0.1:3011 "$kopie" [Ordner für Bilder]
//
// Am Messgerät eine Frage stellen, die Lösung als Punkt speichern, im Gitter einen Wert
// ändern, filtern, die Spalte als Start der Frage nehmen; gleicher Name fragt nach;
// Strg+Z im Gitter nimmt die letzte Änderung zurück. Ein Katalog steht als Tabelle
// zum Lesen da, eine Zeile lässt sich für die Frage wählen.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3011';
const ordner = process.argv[3];
const bilder = process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/gitter.js <basis> <kopie von modelle>');
const lies = () => fs.readFileSync(path.join(ordner, 'messgeraet.wn'), 'utf8');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `gi_${name}.png`) }) : null;
const punktzeile = name => (lies().match(new RegExp(`^point ${name}:.*$`, 'm')) || [''])[0];

let schritt = '';
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}`); };
async function warte(bed, was, ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (bed()) return;
    await new Promise(r => setTimeout(r, 100));
  }
  pruefe(false, `${was}\n--- messgeraet.wn (Punkte) ---\n${lies().split('\n').filter(z => z.startsWith('point')).join('\n')}`);
}
async function ruhig(p) {
  await p.waitForFunction(() => !document.querySelector('.werkzeug-stand.sichtbar'), null, { timeout: 8000 });
  await p.waitForTimeout(300);
}
const FRAGE = 'bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&gesucht=eps';
const zelle = (p, zeile, spalte) => p.locator(`tr[data-gitter-zeile="${zeile}"] [data-spalte="${spalte}"]`);

(async () => {
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  const fehler = [];
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });

  schritt = 'B1 Frage stellen, Lösung als Punkt speichern';
  await p.goto(`${basis}/modell/messgeraet?${FRAGE}`, { waitUntil: 'networkidle' });
  await p.locator('.kopf-zahl[data-wert]').first().waitFor({ timeout: 15000 });
  await p.locator('[data-als-punkt=oeffnen]').click();
  await p.locator('[data-als-punkt-name]').fill('Messung');
  await p.locator('[data-als-punkt=speichern]').click();
  await warte(() => /^point Messung: S = 50e3, L = 0.2, c = 0.01, b = 0.076, h = 0.0133, E = 210e9, eps = [0-9.e-]+$/.test(punktzeile('Messung')), 'Punkt Messung fehlt oder falsch');
  await ruhig(p);

  schritt = 'B2 Gleicher Name: Rückfrage, dann überschreiben';
  await p.locator('[data-als-punkt=oeffnen]').click();
  await p.locator('[data-als-punkt-name]').fill('Messung');
  await p.locator('[data-als-punkt=speichern]').click();
  await p.locator('[data-als-punkt=ueberschreiben]').waitFor({ timeout: 8000 });
  const vorher = lies();
  await p.locator('[data-als-punkt=ueberschreiben]').click();
  await ruhig(p);
  pruefe((lies().match(/^point Messung:/gm) || []).length === 1, 'Punkt doppelt');
  void vorher;

  schritt = 'B3 Reiter Punkte: Spalten Bezug und Messung, Werte wie im Text mit Komma';
  await p.locator('[data-ansicht=punkte]').click();
  await p.locator('[data-gitter-punkt=Messung]').waitFor({ timeout: 8000 });
  const spalten = await p.locator('[data-gitter-punkt]').evaluateAll(e => e.map(x => x.getAttribute('data-gitter-punkt')));
  pruefe(JSON.stringify(spalten) === JSON.stringify(['Bezug', 'Messung']), `Spalten ${spalten}`);
  const iM = spalten.indexOf('Messung');
  pruefe(await zelle(p, 'L', iM).inputValue() === '0,2', `L zeigt ${await zelle(p, 'L', iM).inputValue()}`);
  await bild(p, 'gitter');

  schritt = 'B4 Zelle ändern: nur das Paar im Text';
  await zelle(p, 'S', iM).fill('60e3');
  await zelle(p, 'S', iM).press('Enter');
  await warte(() => /^point Messung: S = 60e3, L = 0.2/.test(punktzeile('Messung')), 'S nicht geändert');
  await ruhig(p);
  // Nach dem neuen Laden steht der Fokus in der nächsten Zeile derselben Spalte.
  const fokus = await p.evaluate(() => document.activeElement && document.activeElement.getAttribute('data-zelle'));
  pruefe(fokus === `L|${iM}`, `Fokus auf ${fokus}`);

  schritt = 'B5 Zelle leeren entfernt das Paar; Strg+Z holt es zurück';
  await zelle(p, 'c', iM).fill('');
  await zelle(p, 'c', iM).press('Enter');
  await warte(() => !/ c = /.test(punktzeile('Messung')), 'c nicht entfernt');
  await ruhig(p);
  await p.locator('[data-gitter]').focus();
  await p.keyboard.press('Control+z');
  await warte(() => / c = 0.01/.test(punktzeile('Messung')), 'Strg+Z hat c nicht zurückgeholt');
  await ruhig(p);

  schritt = 'B6 Filter und nur Unterschiede';
  await p.locator('[data-gitter-filter]').fill('Dehnung');
  const sichtbar = () => p.locator('tr.gitter-zeile:not(.verborgen)').evaluateAll(e => e.map(x => x.getAttribute('data-gitter-zeile')));
  pruefe(JSON.stringify(await sichtbar()) === '["eps"]', `Filter zeigt ${await sichtbar()}`);
  await p.locator('[data-gitter-filter]').fill('');
  await p.locator('[data-gitter-unterschiede]').check();
  const unterschiede = await sichtbar();
  pruefe(unterschiede.includes('S') && unterschiede.includes('eps') && !unterschiede.includes('L'), `Unterschiede: ${unterschiede}`);
  await p.locator('[data-gitter-unterschiede]').uncheck();

  schritt = 'B7 Zeile wählt die Größe (Adresse)';
  await p.locator('tr[data-gitter-zeile="h"] th').click();
  await p.waitForFunction(() => /element=groesse%3Ah|element=groesse:h/.test(location.search), null, { timeout: 8000 });
  await p.locator('tr[data-gitter-zeile="h"].gewaehlt').waitFor({ timeout: 8000 });

  schritt = 'B8 Neuer Punkt, kopieren, umbenennen, entfernen';
  await p.locator('[data-gitter-knopf=punkt-neu]').click();
  await warte(() => /^point Punkt:\s*$/m.test(lies()), 'leerer Punkt fehlt');
  await ruhig(p);
  await p.locator('[data-gitter-punkt=Messung] [data-gitter-knopf=kopieren]').click();
  await warte(() => /^point Messung2: S = 60e3/m.test(lies()), 'Kopie fehlt');
  await ruhig(p);
  await p.locator('[data-gitter-punkt=Messung2] [data-gitter-knopf=umbenennen]').click();
  await p.locator('[data-gitter-umbenennen]').fill('Schwer');
  await p.locator('[data-gitter-umbenennen]').press('Enter');
  await warte(() => /^point Schwer: S = 60e3/m.test(lies()), 'Umbenennen fehlt');
  await ruhig(p);
  await p.locator('[data-gitter-punkt=Punkt] [data-gitter-knopf=entfernen]').click();
  await warte(() => !/^point Punkt:/m.test(lies()), 'Entfernen fehlt');
  await ruhig(p);

  schritt = 'B9 Spalte als Start der Frage: Eingänge werden bekannt';
  await p.locator('[data-gitter-punkt=Messung] [data-gitter-knopf=start]').click();
  await p.locator('.frage-links').waitFor({ timeout: 8000 });
  await p.waitForFunction(() => /start=Messung/.test(location.search) && /bekannt=S%3A60000|bekannt=S:60000/.test(location.search), null, { timeout: 10000 });
  pruefe(!/bekannt=eps/.test(await p.evaluate(() => location.search)), 'eps (Folge) als bekannt übernommen');
  await bild(p, 'start');

  schritt = 'D1 Katalog im Gitter: Tabelle lesen, Zeile für die Frage wählen';
  await p.goto(`${basis}/datei/kran_katalog.wn?vorwahl=bauen&ansicht=punkte`, { waitUntil: 'networkidle' });
  const katalog = p.locator('[data-gitter-katalog=Werkstoff]');
  await katalog.waitFor({ timeout: 10000 });
  const reihen = await katalog.locator('[data-katalog-zeile]').evaluateAll(e => e.map(x => x.getAttribute('data-katalog-zeile')));
  pruefe(JSON.stringify(reihen) === JSON.stringify(['S235', 'S355', 'S460']), `Zeilen ${reihen}`);
  // Seit Scheibe 5 lassen sich Kataloge im Gitter bearbeiten (Zellen sind Felder).
  pruefe(await katalog.locator('[data-katalog-zelle]').count() > 0, 'Katalogzellen sind Felder');
  await bild(p, 'katalog');
  await katalog.locator('[data-katalog-wahl=S355]').click();
  await p.waitForFunction(() => /wahl=Werkstoff(%3A|:)S355/.test(location.search), null, { timeout: 10000 });
  await p.locator('[data-ansicht=punkte]').click();
  await p.locator('[data-gitter-katalog=Werkstoff] tr.gewaehlt[data-katalog-zeile=S355]').waitFor({ timeout: 10000 });

  await browser.close();
  if (fehler.length) throw new Error(`Fehler auf der Seite:\n${fehler.join('\n')}`);
  console.log('gitter.js: alle Schritte grün');
})().catch(e => { console.error(e.message || e); process.exit(1); });
