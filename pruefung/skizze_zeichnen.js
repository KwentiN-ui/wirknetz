// Klickfolge "Skizze zeichnen und bedingen" (GUI Scheibe 8 Teil B) gegen einen Server auf
// einem Ordner mit einer Datei leer.wn (eine Größe `d`); die Folge ändert leer.wn. Kein
// Seitenfehler, keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && printf 'quantity d [mm] "Dicke"\n' > "$kopie/leer.wn"
//   wirknetz-server --adresse 127.0.0.1:3010 --modelle "$kopie" &
//   node pruefung/skizze_zeichnen.js http://127.0.0.1:3010 "$kopie" [Ordner für Bilder] [de-DE|en-US]
//
// In der Ebene „+ Skizze“, Doppelklick öffnet sie. Ein L-Profil als geschlossenen Linienzug
// zeichnen (waagrecht/senkrecht kommen von selbst), vier Maße setzen: voll bestimmt, schiefe
// Hauptachsen. Ein überzähliges Maß wird rot, Strg+Z. Ein Maß an die Größe d binden: In der
// Ebene führt eine Kante von der Skizze zu d. Eine zweite Skizze: Rohr aus zwei Kreisen.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3010';
const ordner = process.argv[3];
const bilder = process.argv[4];
const sprache = process.argv[5] || 'de-DE';
if (!ordner) throw new Error('Aufruf: node pruefung/skizze_zeichnen.js <basis> <ordner mit leer.wn>');
const datei = path.join(ordner, 'leer.wn');
const lies = () => fs.readFileSync(datei, 'utf8');
const kurz = sprache.slice(0, 2);
const wort = kurz === 'de' ? 'Skizze' : 'Sketch';
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `s8b_${kurz}_${name}.png`) }) : null;

let schritt = '';
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}`); };
async function warte(bed, ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (await bed()) return true;
    await new Promise(r => setTimeout(r, 100));
  }
  return false;
}

(async () => {
  const browser = await chromium.launch();
  const seite = await browser.newPage({ viewport: { width: 1500, height: 900 }, locale: sprache });
  const fehler = [];
  seite.on('pageerror', e => fehler.push(`Seitenfehler: ${e.message}`));
  seite.on('console', m => { if (m.type() === 'error') fehler.push(`Konsole: ${m.text()}`); });
  // Mitte eines Punkts der Skizze auf dem Bildschirm.
  const punkt = async name => {
    const b = await seite.locator(`.skizze-punkt[data-punkt="${name}"] circle`).first().boundingBox();
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  };
  const zwischen = async (a, b) => {
    const [p, q] = [await punkt(a), await punkt(b)];
    return { x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 };
  };
  const waehle = async (stellen) => {
    await seite.keyboard.press('Escape');
    for (const [i, s] of stellen.entries()) {
      await seite.mouse.move(s.x, s.y);
      if (i > 0) await seite.keyboard.down('Shift');
      await seite.mouse.down();
      await seite.mouse.up();
      if (i > 0) await seite.keyboard.up('Shift');
    }
  };
  const bedinge = async (taste, stellen, muster) => {
    const vorher = lies();
    await waehle(stellen);
    await seite.keyboard.press(taste);
    pruefe(await warte(() => lies() !== vorher && muster.test(lies())), `Zeile ${muster} geschrieben`);
    await seite.waitForTimeout(500);
  };
  try {
    schritt = 'Skizze anlegen';
    await seite.goto(`${basis}/datei/leer.wn?vorwahl=bauen`);
    await seite.waitForSelector('[data-werkzeug=skizze]', { timeout: 20000 });
    await seite.click('[data-werkzeug=skizze]');
    pruefe(await warte(() => new RegExp(`sketch ${wort} \\[mm\\]`).test(lies())), 'Abschnitt sketch im Text');
    await seite.waitForSelector(`[data-werkzeug-knoten=${wort}]`, { timeout: 8000 });
    await seite.dblclick(`[data-werkzeug-knoten=${wort}] rect`);
    await seite.waitForSelector('.skizze-feld', { timeout: 8000 });
    await seite.waitForTimeout(600);

    schritt = 'L-Profil zeichnen';
    const feld = await seite.locator('.skizze-feld').boundingBox();
    const ox = feld.x + feld.width / 2 - 150, oy = feld.y + feld.height / 2 + 150;
    const ecken = [[0, 0], [240, 0], [240, 40], [40, 40], [40, 300], [0, 300]];
    await seite.keyboard.press('l');
    for (const [x, y] of ecken) {
      await seite.mouse.click(ox + x, oy - y);
      await seite.waitForTimeout(80);
    }
    await seite.mouse.click(ox, oy); // auf den ersten Punkt: schließt
    pruefe(await warte(() => (lies().match(/^\s*line /gm) || []).length === 6), 'sechs Linien');
    const lage = (lies().match(/^\s*(horizontal|vertical) /gm) || []).length;
    pruefe(lage === 6, `sechs Lagebedingungen, nicht ${lage}`);
    await seite.keyboard.press('Escape');
    await seite.waitForSelector('.skizze-punkt[data-punkt=F]', { timeout: 8000 });
    await seite.waitForTimeout(400);
    await bild(seite, '1_gezeichnet');

    schritt = 'Maße setzen';
    await bedinge('d', [await zwischen('A', 'B')], /distance A B = /);
    await bedinge('d', [await zwischen('F', 'A')], /distance F A = /);
    await bedinge('d', [await zwischen('B', 'C')], /distance B C = /);
    await bedinge('d', [await zwischen('E', 'F')], /distance E F = /);
    pruefe(await warte(async () => (await seite.locator('.werkzeug-frei.bestimmt').count()) === 1), 'voll bestimmt');
    await seite.click('[data-knopf=ergebnisse]');
    pruefe(await seite.locator('[data-schwerpunkt]').count() === 1, 'Schwerpunkt sichtbar');
    const iyz = await seite.locator('[data-ergebnis=inertia_yz] td.wert').innerText();
    pruefe(!/^0(\s|$)/.test(iyz), `I_yz ist nicht null (${iyz})`);
    await seite.waitForTimeout(400);
    await bild(seite, '2_bestimmt');

    schritt = 'überzähliges Maß';
    await bedinge('d', [await zwischen('C', 'D')], /distance C D = /);
    pruefe(await warte(async () => (await seite.locator('.skizze-feld [stroke="#c62828"]').count()) > 0), 'rot markiert');
    pruefe(await warte(async () => (await seite.locator('.werkzeug-frei.ueber').count()) === 1), 'Abzeichen überbestimmt');
    const masse = await seite.locator('.skizze-masstext').allTextContents();
    pruefe(masse.some(m => /^\d+(\.\d+)? mm$/.test(m)), `Maße als „2 mm“ (${masse.join(', ')})`);
    await seite.waitForTimeout(300);
    await bild(seite, '3_ueberbestimmt');
    const mitCd = lies();
    await seite.keyboard.press('Control+z');
    pruefe(await warte(() => lies() !== mitCd && !/distance C D/.test(lies())), 'Strg+Z nimmt es zurück');

    schritt = 'Maß an d binden';
    await seite.waitForTimeout(500);
    const mass = seite.locator('.skizze-masstext').filter({ hasText: /^B C|^\d/ }).first();
    const zeile = lies();
    await seite.locator('.skizze-mass').nth(2).locator('.skizze-masstext').dblclick();
    await seite.fill('[data-binden=wert]', 'd');
    await seite.keyboard.press('Enter');
    pruefe(await warte(() => lies() !== zeile && /distance B C = d/.test(lies())), 'B C an d gebunden');
    await seite.click('[data-werkzeug-schliessen]');
    await seite.waitForSelector(`[data-werkzeug-knoten=${wort}]`, { timeout: 8000 });
    await seite.waitForTimeout(600);
    await bild(seite, '4_ebene');

    schritt = 'Rohr aus zwei Kreisen';
    await seite.click('[data-werkzeug=skizze]');
    pruefe(await warte(() => new RegExp(`sketch ${wort}2 \\[mm\\]`).test(lies())), 'zweite Skizze');
    await seite.waitForSelector(`[data-werkzeug-knoten=${wort}2]`, { timeout: 8000 });
    await seite.dblclick(`[data-werkzeug-knoten=${wort}2] rect`);
    await seite.waitForFunction(() => document.querySelectorAll('.skizze-punkt').length === 0 && document.querySelector('.skizze-feld'));
    await seite.waitForTimeout(500);
    const f2 = await seite.locator('.skizze-feld').boundingBox();
    const mx = f2.x + f2.width / 2, my = f2.y + f2.height / 2;
    await seite.keyboard.press('c');
    await seite.mouse.click(mx, my);
    await seite.mouse.click(mx + 200, my);
    pruefe(await warte(() => /circle A B/.test(lies())), 'erster Kreis');
    await seite.waitForSelector('.skizze-punkt[data-punkt=A]');
    await seite.waitForTimeout(300);
    const m = await punkt('A');
    await seite.mouse.click(m.x, m.y);
    await seite.mouse.click(m.x + 140, m.y);
    pruefe(await warte(() => /circle A C/.test(lies())), 'zweiter Kreis um dieselbe Mitte');
    await seite.keyboard.press('Escape');
    await seite.waitForTimeout(800);
    for (const rand of ['B', 'C']) {
      const [a, r] = [await punkt('A'), await punkt(rand)];
      await bedinge('r', [{ x: a.x, y: a.y - (r.x - a.x) }], new RegExp(`radius A ${rand} = `));
    }
    pruefe(await warte(async () => (await seite.locator('.werkzeug-frei.bestimmt').count()) === 1), 'Rohr voll bestimmt');
    const flaeche = await seite.locator('[data-ergebnis=area] td.wert').innerText();
    pruefe(flaeche !== '–', `Ringfläche (${flaeche})`);
    await seite.click('[data-knopf=ergebnisse]');
    await seite.waitForTimeout(300);
    await bild(seite, '5_kreisrohr');

    schritt = 'Rahmenauswahl';
    const f3 = await seite.locator('.skizze-feld').boundingBox();
    await seite.keyboard.press('Escape');
    await seite.keyboard.down('Shift');
    await seite.mouse.move(f3.x + 10, f3.y + 10);
    await seite.mouse.down();
    await seite.mouse.move(f3.x + f3.width / 2, f3.y + f3.height / 2, { steps: 4 });
    await seite.mouse.move(f3.x + f3.width - 10, f3.y + f3.height - 10, { steps: 4 });
    await seite.mouse.up();
    await seite.keyboard.up('Shift');
    pruefe(await warte(async () => (await seite.locator('.skizze-feld [stroke="#e37400"]').count()) >= 2), 'beide Kreise gewählt');
    await seite.keyboard.press('Escape');

    schritt = 'Umbenennen';
    const vorUm = lies();
    await seite.fill('[data-werkzeug-name]', 'Rohr');
    await seite.keyboard.press('Enter');
    pruefe(await warte(() => lies() !== vorUm && /sketch Rohr \[mm\]/.test(lies())), 'Kopf heißt Rohr');
    pruefe(await warte(() => seite.url().includes('werkzeugname=Rohr')), `Adresse folgt dem Namen (${seite.url()})`);
    await seite.waitForSelector('.skizze-punkt[data-punkt=A]', { timeout: 8000 });

    pruefe(fehler.length === 0, fehler.join('\n'));
    console.log('alles gut');
  } catch (e) {
    console.error(e.message);
    if (fehler.length) console.error(fehler.join('\n'));
    await seite.screenshot({ path: '/tmp/s8b_fehler.png' });
    process.exitCode = 1;
  } finally {
    await browser.close();
  }
})();
