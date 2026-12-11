// Klickfolge "Skizze bearbeiten" (GUI Scheibe 8) gegen einen Server auf einer KOPIE von
// modelle/; die Folge ändert rechteckrohr.wn. Kein Seitenfehler, keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && cp -r modelle/. "$kopie"
//   wirknetz-server --adresse 127.0.0.1:3010 --modelle "$kopie" &
//   node pruefung/skizze.js http://127.0.0.1:3010 "$kopie" [Ordner für Bilder] [de-DE|en-US]
//
// Das Profil des Rechteckrohrs öffnen, Werte aus der Frage „Wanddicke“ (gelöst; t bleibt beim Ziehen frei), die innere
// Ecke G ziehen (b und h halten, die Maße t folgen), Strg+Z, ein Maß per Doppelklick an eine Zahl
// binden, Strg+Z, Schwerpunkt und Hauptachsen einblenden.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3010';
const ordner = process.argv[3];
const bilder = process.argv[4];
const sprache = process.argv[5] || 'de-DE';
if (!ordner) throw new Error('Aufruf: node pruefung/skizze.js <basis> <kopie von modelle/>');
const datei = path.join(ordner, 'rechteckrohr.wn');
const lies = () => fs.readFileSync(datei, 'utf8');
const kurz = sprache.slice(0, 2);
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `s8_${kurz}_${name}.png`) }) : null;

let schritt = '';
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}`); };
async function warte(bed, ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (bed()) return true;
    await new Promise(r => setTimeout(r, 100));
  }
  return false;
}

(async () => {
  const anfang = lies();
  const browser = await chromium.launch();
  const seite = await browser.newPage({ viewport: { width: 1500, height: 900 }, locale: sprache });
  const fehler = [];
  seite.on('pageerror', e => fehler.push(`Seitenfehler: ${e.message}`));
  seite.on('console', m => { if (m.type() === 'error') fehler.push(`Konsole: ${m.text()}`); });
  try {
    schritt = 'öffnen';
    await seite.goto(`${basis}/datei/rechteckrohr.wn?vorwahl=bauen&ansicht=werkzeug&werkzeugname=Profil`);
    await seite.waitForSelector('.skizze-bild', { timeout: 20000 });
    pruefe(await seite.locator('.skizze-punkt').count() === 8, 'acht Punkte');
    pruefe(await seite.locator('[data-ergebnis=area] td.wert').innerText() !== '–', 'Fläche hat einen Wert');
    await seite.click('[data-knopf=ergebnisse]');
    pruefe(await seite.locator('[data-schwerpunkt]').count() === 1, 'Schwerpunkt sichtbar');
    await bild(seite, '1_zeichnung');

    schritt = 'Werte aus der Frage Wanddicke';
    await seite.selectOption('[data-werkzeug-werte]', 'Wanddicke');
    await seite.waitForFunction(() => document.querySelector('[data-bindung=b] td.wert')?.innerText.startsWith('80'));
    pruefe(/\d/.test(await seite.locator('[data-bindung=t] td.wert').innerText()), 't hat den Wert der gelösten Frage');
    await seite.waitForTimeout(400);
    await bild(seite, '2_wanddicke');

    schritt = 'Ecke G ziehen';
    const g = await seite.locator('[data-punkt=G] circle').nth(1).boundingBox();
    const vorher = lies();
    await seite.mouse.move(g.x + g.width / 2, g.y + g.height / 2);
    await seite.mouse.down();
    for (let i = 1; i <= 8; i++) {
      await seite.mouse.move(g.x + g.width / 2 - 4 * i, g.y + g.height / 2 + 4 * i);
      await seite.waitForTimeout(60);
    }
    await seite.waitForTimeout(300);
    await bild(seite, '3_ziehen');
    await seite.mouse.up();
    pruefe(await warte(() => lies() !== vorher), 'Text ändert sich nach dem Loslassen');
    const nach = lies();
    const zeile = (t, n) => t.split('\n').find(z => z.trim().startsWith(`point ${n} `));
    pruefe(zeile(nach, 'G') !== zeile(vorher, 'G'), 'G hat neue Lage');
    // b und h sind gebunden und halten; die Skizze darf sich als Ganzes mitbewegen.
    await seite.waitForTimeout(800);
    const masse = await seite.locator('.skizze-masstext').allTextContents();
    pruefe(masse.some(m => /^b = 80/.test(m)) && masse.some(m => /^h = 50/.test(m)), `b und h halten (${masse.join(', ')})`);

    schritt = 'Rückgängig';
    await seite.locator('.skizze-feld').click({ position: { x: 5, y: 5 } });
    await seite.keyboard.press('Control+z');
    pruefe(await warte(() => lies() === vorher), 'Strg+Z stellt den Text her');

    schritt = 'Maß binden';
    await seite.selectOption('[data-werkzeug-werte]', '');
    await seite.waitForTimeout(800);
    const h = seite.locator('.skizze-masstext', { hasText: /^h / }).first();
    await h.dblclick();
    await seite.waitForSelector('[data-binden=wert]');
    await seite.fill('[data-binden=wert]', '45[mm]');
    await bild(seite, '4_binden');
    await seite.press('[data-binden=wert]', 'Enter');
    pruefe(await warte(() => lies().includes('distance B C = 45[mm]')), 'Maß gesetzt');
    await seite.waitForTimeout(800);
    await bild(seite, '5_gebunden');
    await seite.keyboard.press('Control+z');
    pruefe(await warte(() => lies() === anfang), 'Strg+Z stellt den Anfang her');

    pruefe(fehler.length === 0, fehler.join('\n'));
    console.log('skizze.js: alles gut');
  } catch (e) {
    console.error(e.message);
    console.error(fehler.join('\n'));
    process.exitCode = 1;
  } finally {
    await browser.close();
  }
})();
