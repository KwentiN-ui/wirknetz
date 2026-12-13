// Klickfolge "Bogen durch drei Punkte" gegen einen Server auf einem Ordner mit leer.wn; die
// Folge ändert leer.wn. Kein Seitenfehler, keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && printf 'quantity d [mm] "Dicke"\n' > "$kopie/leer.wn"
//   wirknetz-server --adresse 127.0.0.1:3010 --modelle "$kopie" &
//   node pruefung/bogen.js http://127.0.0.1:3010 "$kopie" [Ordner für Bilder] [de-DE|en-US]
//
// Eine Strecke zeichnen, dann mit A einen Bogen: Anfang auf das Ende der Strecke gefangen,
// Ende frei, Maus zur Seite (Vorschau ist ein Bogen), Klick. Im Text: neue Mitte und `arc`.
// Ein zweiter Bogen unten herum durch einen vorhandenen Punkt bekommt `on`.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3010';
const ordner = process.argv[3];
const bilder = process.argv[4];
const sprache = process.argv[5] || 'de-DE';
if (!ordner) throw new Error('Aufruf: node pruefung/bogen.js <basis> <ordner mit leer.wn>');
const datei = path.join(ordner, 'leer.wn');
const lies = () => fs.readFileSync(datei, 'utf8');
const kurz = sprache.slice(0, 2);
const wort = kurz === 'de' ? 'Skizze' : 'Sketch';
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `bogen_${kurz}_${name}.png`) }) : null;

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

    schritt = 'Strecke';
    const feld = await seite.locator('.skizze-feld').boundingBox();
    const ox = feld.x + feld.width / 2 - 150, oy = feld.y + feld.height / 2;
    await seite.keyboard.press('l');
    await seite.mouse.click(ox, oy);
    await seite.waitForTimeout(80);
    await seite.mouse.click(ox + 200, oy);
    await seite.keyboard.press('Escape');
    pruefe(await warte(() => /line A B/.test(lies())), 'line A B');
    await seite.waitForSelector('.skizze-punkt[data-punkt=B]', { timeout: 8000 });
    await seite.waitForTimeout(400);

    schritt = 'Bogen rechts herum';
    const b = await punkt('B');
    await seite.keyboard.press('a');
    await seite.mouse.move(b.x + 2, b.y + 1);
    await seite.mouse.click(b.x + 2, b.y + 1); // auf B gefangen
    await seite.waitForTimeout(80);
    await seite.mouse.click(b.x, b.y - 200);
    await seite.waitForTimeout(80);
    // Auf der Geraden: abgelehnt, nichts geschrieben.
    const vorher = lies();
    await seite.mouse.click(b.x, b.y - 100);
    await seite.waitForTimeout(400);
    pruefe(lies() === vorher, 'kein Bogen aus drei Punkten auf einer Geraden');
    await seite.mouse.move(b.x + 80, b.y - 100, { steps: 5 });
    await seite.waitForTimeout(200);
    const d = await seite.locator('.skizze-entwurf path').first().getAttribute('d');
    pruefe((d.match(/L/g) || []).length > 20, `Vorschau ist ein Bogen (${d.slice(0, 60)}…)`);
    await bild(seite, '1_vorschau');
    await seite.mouse.click(b.x + 100, b.y - 100);
    pruefe(await warte(() => /arc \w+ B C|arc \w+ C B/.test(lies())), `arc im Text:\n${lies()}`);
    const t = lies();
    pruefe(/point C /.test(t) && /point D /.test(t), 'Ende C und Mitte D');
    // Rechts herum von B (unten) nach C (oben): gegen den Uhrzeiger.
    pruefe(/arc D B C/.test(t), `arc D B C:\n${t}`);
    await seite.keyboard.press('Escape');
    await seite.waitForTimeout(500);
    await bild(seite, '2_gezeichnet');

    schritt = 'Bogen durch vorhandenen Punkt';
    const [pa, pb] = [await punkt('A'), await punkt('B')];
    await seite.keyboard.press('a');
    await seite.mouse.click(pa.x, pa.y); // A
    await seite.waitForTimeout(80);
    await seite.mouse.click(pa.x - 100, pa.y - 100);
    await seite.waitForTimeout(80);
    const vor2 = lies();
    await seite.mouse.move(pb.x - 1, pb.y + 1, { steps: 3 });
    await seite.mouse.click(pb.x - 1, pb.y + 1); // auf B gefangen
    pruefe(await warte(() => lies() !== vor2 && (lies().match(/^\s*arc /gm) || []).length === 2), 'zweiter Bogen');
    pruefe(/on B, /.test(lies()), `on B für den Bogen durch B:\n${lies()}`);
    await seite.keyboard.press('Escape');
    await seite.waitForTimeout(500);
    await bild(seite, '3_zwei_boegen');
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
