// Klickfolge "Scheibe 4" gegen einen Server auf einer KOPIE eines Modellordners mit der
// Datei nachzug.wn (Kopf von pruefung/nachzug.js); die Folge ändert Dateien. Kein
// Seitenfehler, keine Konsolenfehler.
//
//   wirknetz-server --adresse 127.0.0.1:3011 --modelle "$kopie" &
//   node pruefung/scheibe4.js http://127.0.0.1:3011 "$kopie" [Ordner für Bilder]
//
// A1: In der Werkstatt wählen Umschalt+Klick, ein Rahmen und Strg+A mehrere Formen; sie
// rücken gemeinsam, werden gemeinsam kopiert und entfernt. A2: In einer Frage mit Nachweisen
// zeigt die Marke am Teil die höchste Auslastung. A3: Am Symbol reicht der Stummel über den
// Namen des Platzes hinaus.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3011';
const ordner = process.argv[3];
const bilder = process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/scheibe4.js <basis> <kopie mit nachzug.wn>');
const lies = () => fs.readFileSync(path.join(ordner, 'nachzug.wn'), 'utf8');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `s4_${name}.png`) }) : null;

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
const formen = () => {
  const m = lies().match(/baustein Feder[\s\S]*?\n\s*symbol\n([\s\S]*?)\n\s*ende/);
  return m ? m[1].split('\n').map(z => z.trim()).filter(z => z && !z.startsWith('anschluss')) : [];
};

async function warteZahl(n, ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (formen().length === n) return;
    await new Promise(r => setTimeout(r, 100));
  }
  pruefe(false, `${formen().length} Formen, erwartet ${n}`);
}

(async () => {
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  const fehler = [];
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });

  schritt = 'A2 Frage mit Nachweis im Teil: Marke zeigt die höchste Auslastung';
  await p.goto(`${basis}/modell/nachzug?bekannt=F:100&bekannt=feder.c:10&bekannt=feder.smax:20&gesucht=feder.s&nachweis=feder.Grenze`, { waitUntil: 'networkidle' });
  const feder = await knoten(p, 'teil:feder');
  const marke = feder.locator('[data-teil-nachweise]');
  await marke.waitFor({ timeout: 8000 });
  const text = (await marke.textContent()).trim();
  pruefe(/max\. 50 %/.test(text), `Marke zeigt "${text}"`);
  pruefe(!(await marke.getAttribute('class')).includes('verletzt'), 'Marke rot, obwohl erfüllt');
  await p.goto(`${basis}/modell/nachzug?bekannt=F:100&bekannt=feder.c:2&bekannt=feder.smax:20&gesucht=feder.s&nachweis=feder.Grenze`, { waitUntil: 'networkidle' });
  const marke2 = (await knoten(p, 'teil:feder')).locator('[data-teil-nachweise]');
  await marke2.waitFor({ timeout: 8000 });
  const text2 = (await marke2.textContent()).trim();
  pruefe(/max\. 250 %/.test(text2), `Marke zeigt "${text2}"`);
  pruefe((await marke2.getAttribute('class')).includes('verletzt'), 'Marke nicht rot bei Verletzung');
  // Ohne den Nachweis in der Frage: wie bisher die Zahl der Nachweise.
  const halter = await knoten(p, 'teil:halter');
  pruefe(/1 Nachweis/.test(await halter.locator('[data-teil-nachweise]').textContent()), 'Marke am Halter');
  await bild(p, 'marke');

  for (const [datei, teil] of [['nachzug.wn', 'teil:feder'], ['getriebe_kette.wn', 'teil:s1']]) {
    schritt = `A3 Platznamen am Symbol liegen frei (${datei})`;
    await p.goto(`${basis}/datei/${datei}?vorwahl=bauen`, { waitUntil: 'networkidle' });
    await knoten(p, teil);
    const gekreuzt = await p.evaluate(() => {
      // Kein senkrechtes Stück einer Linie läuft durch einen Platznamen.
      const namen = [...document.querySelectorAll('.ebene-svg g.knoten.teil .platz-name')].map(t => [t.textContent, t.getBBox()]);
      const stuecke = [];
      for (const l of document.querySelectorAll('.ebene-svg polyline.kante')) {
        const pk = l.getAttribute('points').trim().split(/\s+/).map(s => s.split(',').map(Number));
        for (let i = 1; i < pk.length; i++) {
          const [a, b] = [pk[i - 1], pk[i]];
          if (Math.abs(a[0] - b[0]) < 0.5) stuecke.push([a[0], Math.min(a[1], b[1]), Math.max(a[1], b[1])]);
        }
      }
      return namen.filter(([, n]) => stuecke.some(([x, y0, y1]) => x > n.x + 1 && x < n.x + n.width - 1 && y1 > n.y && y0 < n.y + n.height)).map(([t]) => t);
    });
    pruefe(gekreuzt.length === 0, `Linien kreuzen die Platznamen ${gekreuzt.join(', ')}`);
    await bild(p, `namen_${datei.replace('.wn', '')}`);
  }

  schritt = 'A1 Werkstatt: zwei Formen mit Umschalt wählen und gemeinsam verschieben';
  await p.goto(`${basis}/datei/nachzug.wn?vorwahl=bauen&ebene=Feder`, { waitUntil: 'networkidle' });
  await p.locator('[data-werkzeug=symbol]').click();
  const feld = p.locator('svg.symbol-feld');
  await feld.waitFor({ timeout: 8000 });
  const fb = await feld.boundingBox();
  const fp = (x, y) => ({ x: fb.x + (x + 115) / 230 * fb.width, y: fb.y + (y + 115) / 230 * fb.height });
  // Eine Ellipse dazu, damit zwei Formen da sind.
  await p.locator('[data-symbol-werkzeug=ellipse]').click();
  await ziehe(p, fp(-60, 50), fp(-20, 90));
  await warteDatei(/ellipse\s+-40, 70, 20, 20/);
  await ruhig(p);
  await p.locator('[data-symbol-werkzeug=waehlen]').click();
  await p.mouse.click(fp(-80, -20).x, fp(-80, -20).y);
  await p.keyboard.down('Shift');
  await p.mouse.click(fp(-60, 70).x, fp(-60, 70).y);
  await p.keyboard.up('Shift');
  await p.locator('[data-symbol-wahl-anzahl="2"]').waitFor({ timeout: 8000 });
  pruefe((await p.locator('[data-griff]').count()) === 0, 'Griffe bei zwei gewählten Formen');
  await ziehe(p, fp(-80, -20), fp(-80, -30));
  await warteDatei(/rechteck\s+-80, -50, 80, 30[\s\S]*ellipse\s+-40, 60, 20, 20/);
  await ruhig(p);

  schritt = 'A1 Pfeiltaste rückt beide';
  await p.locator('[data-symbol-werkstatt]').focus();
  await p.keyboard.press('ArrowDown');
  await warteDatei(/rechteck\s+-80, -40, 80, 40[\s\S]*ellipse\s+-40, 70, 20, 20/);
  await ruhig(p);

  schritt = 'A1 Kopieren: zwei neue Formen, gewählt';
  const vorKopie = formen().length;
  await p.locator('[data-symbol=kopieren]').click();
  await warteZahl(vorKopie + 2);
  await ruhig(p);
  pruefe(formen().length === vorKopie + 2, `${formen().length} Formen nach dem Kopieren, erwartet ${vorKopie + 2}`);
  await p.locator('[data-symbol-wahl-anzahl="2"]').waitFor({ timeout: 8000 });

  schritt = 'A1 Entfernen: beide Kopien weg';
  await p.locator('[data-symbol=entfernen]').click();
  await warteZahl(vorKopie);
  await ruhig(p);
  pruefe(formen().length === vorKopie, `${formen().length} Formen nach dem Entfernen, erwartet ${vorKopie}`);

  schritt = 'A1 Rahmen wählt, was ganz drin liegt; Strg+A alle';
  await ziehe(p, fp(-70, 46), fp(-10, 100));
  await p.locator('[data-rahmenwahl]').waitFor({ state: 'detached', timeout: 8000 });
  await p.locator('[data-symbol=entfernen]').waitFor({ timeout: 8000 });
  pruefe((await p.locator('[data-griff]').count()) === 4, 'Rahmen hat nicht genau die Ellipse gewählt');
  await p.locator('[data-symbol-werkstatt]').focus();
  await p.keyboard.press('Control+a');
  await p.locator(`[data-symbol-wahl-anzahl="${vorKopie}"]`).waitFor({ timeout: 8000 });
  await bild(p, 'werkstatt');

  await browser.close();
  if (fehler.length) throw new Error(`Fehler auf der Seite:\n${fehler.join('\n')}`);
  console.log('scheibe4.js: alle Schritte grün');
})().catch(e => { console.error(e.message || e); process.exit(1); });
