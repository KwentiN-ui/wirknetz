// Klickfolge "Ursprung der Skizze" gegen einen Server auf einem Ordner mit leer.wn; die
// Folge ändert leer.wn. Kein Seitenfehler, keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && printf 'quantity d [mm] "Dicke"\n' > "$kopie/leer.wn"
//   wirknetz-server --adresse 127.0.0.1:3010 --modelle "$kopie" &
//   node pruefung/ursprung.js http://127.0.0.1:3010 "$kopie" [Ordner für Bilder] [de-DE|en-US]
//
// Eine Strecke vom Ursprung aus zeichnen: Im Text steht ein bei 0, 0 fester Punkt O, die
// Strecke beginnt an ihm. Eine zweite Strecke vom Ursprung nimmt denselben Punkt O.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3010';
const ordner = process.argv[3];
const bilder = process.argv[4];
const sprache = process.argv[5] || 'de-DE';
if (!ordner) throw new Error('Aufruf: node pruefung/ursprung.js <basis> <ordner mit leer.wn>');
const datei = path.join(ordner, 'leer.wn');
const lies = () => fs.readFileSync(datei, 'utf8');
const kurz = sprache.slice(0, 2);
const wort = kurz === 'de' ? 'Skizze' : 'Sketch';
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `ursprung_${kurz}_${name}.png`) }) : null;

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
  // Mitte eines Punkts der Skizze auf dem Bildschirm (die Ansicht passt sich dem Inhalt an).
  const punkt = async name => {
    const b = await seite.locator(`.skizze-punkt[data-punkt="${name}"] circle`).first().boundingBox();
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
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

    schritt = 'Strecke vom Ursprung';
    const u = await seite.locator('[data-ursprung] circle').boundingBox();
    const o = { x: u.x + u.width / 2, y: u.y + u.height / 2 };
    await seite.keyboard.press('l');
    await seite.mouse.move(o.x + 3, o.y - 2);
    await seite.waitForTimeout(100);
    pruefe(await seite.locator('.skizze-fang.auf-punkt').count() === 1, 'Ring zeigt Fang auf dem Ursprung');
    await seite.mouse.click(o.x + 3, o.y - 2);
    await seite.waitForTimeout(80);
    await seite.mouse.click(o.x + 200, o.y - 80);
    await seite.keyboard.press('Escape');
    pruefe(await warte(() => /point O 0, 0/.test(lies()) && /fix O = 0\[mm\], 0\[mm\]/.test(lies()) && /line O A/.test(lies())), `O fest, line O A:\n${lies()}`);
    await seite.waitForSelector('.skizze-punkt[data-punkt=A]', { timeout: 8000 });
    await seite.waitForTimeout(400);
    await bild(seite, '1_strecke');

    schritt = 'zweite Strecke vom Ursprung';
    const p = await (async () => {
      const b = await seite.locator('.skizze-punkt[data-punkt="O"] circle').first().boundingBox();
      return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
    })();
    await seite.keyboard.press('l');
    await seite.mouse.click(p.x + 1, p.y + 1);
    await seite.waitForTimeout(80);
    await seite.mouse.click(p.x - 150, p.y - 120);
    await seite.keyboard.press('Escape');
    pruefe(await warte(() => /line O B/.test(lies())), `line O B:\n${lies()}`);
    pruefe((lies().match(/^\s*fix /gm) || []).length === 1, 'nur ein fix');
    await seite.waitForTimeout(400);
    await bild(seite, '2_zweite');
    pruefe(fehler.length === 0, fehler.join('\n'));
    console.log('OK');
    console.log(lies());
  } catch (e) {
    console.log(`FEHLER ${e.message}`);
    console.log(fehler.join('\n'));
    await bild(seite, 'fehler');
    process.exitCode = 1;
  } finally {
    await browser.close();
  }
})();
