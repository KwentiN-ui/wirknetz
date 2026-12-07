// Klickfolge "Scheibe 3 Nachzug" gegen einen Server auf einer KOPIE eines Modellordners mit
// der Datei nachzug.wn (unten); die Folge ändert Dateien. Kein Seitenfehler, keine
// Konsolenfehler.
//
//   kopie=$(mktemp -d) && cp -r modelle/. "$kopie" && cat > "$kopie/nachzug.wn" <<'ENDE'
//   baustein Feder
//       anschluss F    [N]    "Federkraft"
//       anschluss s    [mm]   "Federweg"
//       groesse   c    [N/mm] "Federrate"
//       groesse   smax [mm]   "Grenzweg"
//       block Hooke: F = c*s
//       block Grenze: s <= smax
//       symbol
//           rechteck -80, -40, 80, 40
//           text     0, 10, 24 "c = {c}"
//           anschluss F: -100, 0
//           anschluss s: 100, 0
//       ende
//   ende
//
//   baustein Halter
//       anschluss L [N] "Last"
//       groesse   w [mm] "Weg"
//       teil f: Feder (F = L, s = w)
//   ende
//
//   groesse F [N]  "Kraft"
//   groesse G [N]  "Grenzkraft"
//   teil feder: Feder (F = F)
//   teil halter: Halter (L = F)
//   block Nachweis Grenzlast: F <= G
//   punkt Entwurf: F = 100, G = 150
//   ENDE
//   wirknetz-server --adresse 127.0.0.1:3011 --modelle "$kopie" &
//   node pruefung/nachzug.js http://127.0.0.1:3011 "$kopie" [Ordner für Bilder]
//
// In einer Frage stehen die Werte an den offenen Plätzen der Teile (an übergebenen zeigt
// sie die Größe der Ebene) und `{c}` im Symbol als Wert;
// Teile mit Nachweisen tragen eine Marke. In der Werkstatt ändern Griffe die Größe, Linie
// und Vieleck entstehen Klick für Klick. Zusammenfassen schlägt den Namen des Nachweises
// vor (ohne Leerzeichen, im Feld vorbelegt); nach dem Auflösen entfernt ein Knopf den
// unbenutzten Baustein.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3011';
const ordner = process.argv[3];
const bilder = process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/nachzug.js <basis> <kopie mit nachzug.wn>');
const lies = () => fs.readFileSync(path.join(ordner, 'nachzug.wn'), 'utf8');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `nz_${name}.png`) }) : null;

let schritt = '';
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}\n--- nachzug.wn ---\n${lies()}`); };
async function warteDatei(muster, ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (muster.test(lies())) return;
    await new Promise(r => setTimeout(r, 100));
  }
  pruefe(false, `Datei passt nicht zu ${muster}`);
}
async function knoten(p, wahl) {
  const k = p.locator(`.ebene-svg g.knoten[data-element="${wahl}"]`);
  await k.waitFor({ timeout: 8000 });
  return k;
}
async function ziehe(p, von, nach) {
  await p.mouse.move(von.x, von.y);
  await p.mouse.down();
  for (let i = 1; i <= 8; i++) {
    await p.mouse.move(von.x + (nach.x - von.x) * i / 8, von.y + (nach.y - von.y) * i / 8);
  }
  await p.mouse.up();
}
async function ruhig(p) {
  await p.waitForFunction(() => !document.querySelector('.werkzeug-stand.sichtbar'), null, { timeout: 8000 });
  await p.waitForTimeout(250);
}

(async () => {
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  const fehler = [];
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });

  schritt = 'N1 Frage: Werte an den Plätzen, {c} als Wert, Nachweis-Marken';
  await p.goto(`${basis}/modell/nachzug?bekannt=F:100&bekannt=feder.c:10&bekannt=feder.smax:20&gesucht=feder.s`, { waitUntil: 'networkidle' });
  const feder = await knoten(p, 'teil:feder');
  await feder.locator('[data-platz-wert]').first().waitFor({ timeout: 8000 });
  const wertS = (await feder.locator('g.platz[data-anschluss=s] [data-platz-wert]').textContent()).trim();
  pruefe(wertS === '10 mm', `Platz s zeigt ${wertS}`);
  pruefe((await feder.locator('g.platz[data-anschluss=F] [data-platz-wert]').count()) === 0, 'Wert am übergebenen Platz F doppelt');
  pruefe(/100 N/.test(await feder.locator('g.platz[data-anschluss=F] title').textContent()), 'Wert fehlt im Tipp von F');
  const symText = (await feder.locator('text.symbol-text').textContent()).trim();
  pruefe(symText === 'c = 10 N/mm', `Symboltext zeigt ${symText}`);
  const halter = await knoten(p, 'teil:halter');
  pruefe((await halter.locator('[data-teil-nachweise]').getAttribute('data-teil-nachweise')) === '1', 'Marke am Halter fehlt oder falsch');
  pruefe((await feder.locator('[data-teil-nachweise]').count()) === 1, 'Marke an feder fehlt');
  await bild(p, 'frage');

  schritt = 'N2 Ohne Frage: Formelzeichen im Symbol, keine Werte an den Plätzen';
  await p.goto(`${basis}/datei/nachzug.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  const federB = await knoten(p, 'teil:feder');
  pruefe((await federB.locator('text.symbol-text').textContent()).trim() === 'c = c', 'Symboltext ohne Frage');
  pruefe((await federB.locator('[data-platz-wert]').count()) === 0, 'Werte ohne Frage');

  schritt = 'N3 Werkstatt: Ecke des Rechtecks ziehen ändert die Größe';
  await p.goto(`${basis}/datei/nachzug.wn?vorwahl=bauen&ebene=Feder`, { waitUntil: 'networkidle' });
  await p.locator('[data-werkzeug=symbol]').click();
  const feld = p.locator('svg.symbol-feld');
  await feld.waitFor({ timeout: 8000 });
  const fb = await feld.boundingBox();
  const fp = (x, y) => ({ x: fb.x + (x + 115) / 230 * fb.width, y: fb.y + (y + 115) / 230 * fb.height });
  await p.locator('[data-symbol-werkzeug=waehlen]').click();
  await p.mouse.click(fp(-80, -20).x, fp(-80, -20).y);
  await p.locator('[data-griff="2"]').waitFor({ timeout: 8000 });
  pruefe((await p.locator('[data-griff]').count()) === 4, 'vier Griffe am Rechteck erwartet');
  await ziehe(p, fp(80, 40), fp(60, 70));
  await warteDatei(/rechteck\s+-80, -40, 60, 70/);
  await ruhig(p);

  schritt = 'N4 Vieleck Klick für Klick, Doppelklick beendet';
  await p.locator('[data-symbol-werkzeug=vieleck]').click();
  await p.mouse.click(fp(-50, -60).x, fp(-50, -60).y);
  await p.mouse.click(fp(50, -60).x, fp(50, -60).y);
  await p.locator('[data-zug]').waitFor({ state: 'attached', timeout: 8000 });
  await p.mouse.dblclick(fp(0, -90).x, fp(0, -90).y);
  await warteDatei(/vieleck\s+-50, -60, 50, -60, 0, -90/);
  await ruhig(p);

  schritt = 'N5 Linie mit drei Punkten, Eingabe beendet; Punkt ziehen';
  await p.locator('[data-symbol-werkzeug=linie]').click();
  await p.mouse.click(fp(-90, 80).x, fp(-90, 80).y);
  await p.mouse.click(fp(0, 90).x, fp(0, 90).y);
  await p.mouse.click(fp(90, 80).x, fp(90, 80).y);
  await p.locator('[data-symbol-werkstatt]').focus();
  await p.keyboard.press('Enter');
  await warteDatei(/linie\s+-90, 80, 0, 90, 90, 80/);
  await ruhig(p);
  await p.locator('[data-symbol-werkzeug=waehlen]').click();
  await p.locator('[data-griff="1"]').waitFor({ timeout: 8000 });
  await ziehe(p, fp(0, 90), fp(0, 100));
  await warteDatei(/linie\s+-90, 80, 0, 100, 90, 80/);
  await ruhig(p);
  await bild(p, 'werkstatt');

  schritt = 'N6 Nachweis und Grenzkraft zusammenfassen: Name aus dem Nachweis';
  await p.goto(`${basis}/datei/nachzug.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  const vorher = lies();
  await (await knoten(p, 'block:Nachweis Grenzlast')).click();
  await (await knoten(p, 'groesse:G')).click({ modifiers: ['Shift'] });
  await p.locator('[data-knopf=zu-baustein]').click();
  await p.locator('[data-vorschau] [data-vorschau-text]').waitFor({ timeout: 8000 });
  const vtext = await p.locator('[data-vorschau-text]').textContent();
  pruefe(/Baustein Grenzlast mit 2 Elementen/.test(vtext), `Vorschau sagt: ${vtext}`);
  pruefe(/1 Zeile außerhalb führt jetzt über grenzlast: Zeile \d+ \(punkt Entwurf\): G\./.test(vtext), `Stellen in der Vorschau: ${vtext}`);
  const feldWert = await p.locator('[data-feld=baustein-name]').inputValue();
  pruefe(feldWert === 'Grenzlast', `Namensfeld zeigt "${feldWert}"`);
  await p.locator('[data-knopf=vorschau-ja]').click();
  await warteDatei(/baustein Grenzlast[\s\S]*teil grenzlast: Grenzlast/);
  await ruhig(p);
  pruefe((await (await knoten(p, 'teil:grenzlast')).locator('[data-teil-nachweise]').count()) === 1, 'Marke am neuen Teil fehlt');

  schritt = 'N7 Auflösen, dann den unbenutzten Baustein per Knopf entfernen';
  await (await knoten(p, 'teil:grenzlast')).click();
  await p.locator('[data-knopf=aufloesen]').click();
  await p.locator('[data-vorschau] [data-vorschau-text]').waitFor({ timeout: 8000 });
  await p.locator('[data-knopf=vorschau-ja]').click();
  await warteDatei(/^(?![\s\S]*teil grenzlast)/);
  await p.locator('.ebene-nachricht [data-vorschlag="Baustein Grenzlast entfernen"]').click();
  await warteDatei(/^(?![\s\S]*baustein Grenzlast)/);
  await ruhig(p);
  pruefe(/block Nachweis Grenzlast/.test(lies()), 'Der Block ist mit verschwunden');
  await bild(p, 'aufgeloest');
  // Der Text weicht nur in Leerraum und Lage ab.
  const kern = t => t.replace(/\n\s*bild[\s\S]*?\n\s*ende/g, '').replace(/\s+/g, ' ').trim();
  pruefe(kern(lies()).includes('block Nachweis Grenzlast: F <= G'), 'Block nicht wie vorher');
  void vorher;

  await browser.close();
  if (fehler.length) throw new Error(`Fehler auf der Seite:\n${fehler.join('\n')}`);
  console.log('nachzug.js: alle Schritte grün');
})().catch(e => { console.error(e.message || e); process.exit(1); });
