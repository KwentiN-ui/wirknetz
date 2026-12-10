// Klickfolge "Bearbeiten im Bild" (GUI Scheibe 2) gegen einen Server auf einer KOPIE eines
// Modellordners mit einer leeren Datei leer.wn; die Folge ändert Dateien. Kein Seitenfehler,
// keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && cp -r modelle/. "$kopie" && : > "$kopie/leer.wn"
//   wirknetz-server --adresse 127.0.0.1:3011 --modelle "$kopie" &
//   node pruefung/zeichnen.js http://127.0.0.1:3011 "$kopie" [Ordner für Bilder]
//
// Ein Modell entsteht nur im Bild: drei Größen (die erste auf der leeren Ebene), eine Linie
// zieht einen Block (Abhängigkeit), eine dritte Größe wird angehängt, die Leiter hebt ihn zur
// Waage und zur Formel, er wird umbenannt, ein Knoten wird verschoben, Strg+Z und
// Strg+Umschalt+Z, Entfernen einer benutzten Größe wird abgelehnt, Neu anordnen.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3011';
const ordner = process.argv[3];
const bilder = process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/zeichnen.js <basis> <kopie mit leer.wn>');
const lies = () => fs.readFileSync(path.join(ordner, 'leer.wn'), 'utf8');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `s2_${name}.png`) }) : null;

let schritt = '';
let seite = null;
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}\n--- leer.wn ---\n${lies()}`); };
async function warteDatei(muster, ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (muster.test(lies())) return;
    await new Promise(r => setTimeout(r, 100));
  }
  pruefe(false, `Datei passt nicht zu ${muster}`);
}
// Wartet, bis das Bild einen Knoten zeigt und kein Befehl mehr läuft.
async function knoten(p, wahl) {
  const k = p.locator(`.ebene-svg g.knoten[data-element="${wahl}"]`);
  await k.waitFor({ timeout: 8000 });
  return k;
}
async function ruhig(p) {
  await p.waitForFunction(() => !document.querySelector('.werkzeug-stand.sichtbar'), null, { timeout: 8000 });
  await p.waitForTimeout(250);
}
async function mitte(loc) {
  const b = await loc.boundingBox();
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
}
async function ziehe(p, von, nach) {
  await p.mouse.move(von.x, von.y);
  await p.mouse.down();
  for (let i = 1; i <= 8; i++) {
    await p.mouse.move(von.x + (nach.x - von.x) * i / 8, von.y + (nach.y - von.y) * i / 8);
  }
  await p.mouse.up();
}
async function anfasser(p, wahl) {
  const k = await knoten(p, wahl);
  await k.hover();
  return mitte(k.locator('circle.anfasser'));
}
async function neueGroesse(p, beschreibung, name, einheit) {
  const f = p.locator('form.neue-groesse');
  await f.waitFor({ timeout: 5000 });
  await f.locator('[data-neu=beschreibung]').fill(beschreibung);
  await f.locator('[data-neu=name]').fill(name);
  await f.locator('[data-neu=einheit]').fill(einheit);
  await f.locator('[data-neu=beschreibung]').press('Enter');
}
async function nachricht(p, klasse = '') {
  const n = p.locator(`.ebene-nachricht${klasse}`);
  await n.waitFor({ timeout: 8000 });
  return { text: await n.innerText(), fehler: await n.evaluate(e => e.classList.contains('fehler')) };
}

(async () => {
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  seite = p;
  const fehler = [];
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });

  schritt = 'S2-1 leere Ebene: erste Größe im Bild';
  await p.goto(`${basis}/datei/leer.wn?vorwahl=bauen`);
  await p.locator('[data-knopf=erste-groesse]').click();
  await neueGroesse(p, 'Kraft', 'F', 'N');
  await warteDatei(/quantity F\s+\[N\]\s+"Kraft"[\s\S]*layout[\s\S]*quantity F:/);
  await knoten(p, 'groesse:F');

  schritt = 'S2-2 Doppelklick legt eine zweite Größe an';
  await ruhig(p);
  const feld = await p.locator('.ebene-feld').boundingBox();
  const f = await mitte(await knoten(p, 'groesse:F'));
  await p.mouse.dblclick(f.x + 260, f.y + 10);
  await neueGroesse(p, 'Fläche', 'A', 'mm^2');
  await warteDatei(/quantity A\s+\[mm\^2\]\s+"Fläche"/);
  await knoten(p, 'groesse:A');
  pruefe(/quantity A:/.test(lies()), 'Lage der neuen Größe fehlt');

  schritt = 'S2-3 Taste N legt eine dritte Größe an';
  await ruhig(p);
  await p.mouse.click(feld.x + 30, feld.y + feld.height - 60);
  await p.keyboard.press('n');
  await neueGroesse(p, 'Spannung', 'sig', 'MPa');
  await warteDatei(/quantity sig\s+\[MPa\]/);
  await knoten(p, 'groesse:sig');

  schritt = 'S2-4 Linie von F nach A zieht einen Block';
  await ruhig(p);
  await ziehe(p, await anfasser(p, 'groesse:F'), await mitte(await knoten(p, 'groesse:A')));
  await warteDatei(/block Zusammenhang F A: abhaengig F, A/);
  await knoten(p, 'block:Zusammenhang F A');
  await bild(p, 'block_gezogen');

  schritt = 'S2-5 Linie von sig zum Block hängt sig an';
  await ruhig(p);
  await ziehe(p, await anfasser(p, 'groesse:sig'), await mitte(await knoten(p, 'block:Zusammenhang F A')));
  await warteDatei(/abhaengig F, A, sig/);

  schritt = 'S2-6 Leiter: Waage, Seite wechseln, Formel';
  await ruhig(p);
  await (await knoten(p, 'block:Zusammenhang F A')).click();
  await p.locator('[data-bearbeiten=block] [data-stufe="1"]').click();
  await warteDatei(/block Zusammenhang F A: waage F \| A, sig/);
  await ruhig(p);
  await p.locator('[data-bearbeiten=block] [data-waage=A]').click();
  await warteDatei(/waage F, A \| sig/);
  await ruhig(p);
  await p.locator('[data-bearbeiten=block] [data-stufe="3"]').click();
  await p.locator('[data-bearbeiten=block] [data-feld=formel]').fill('F = sig*A');
  await p.locator('[data-bearbeiten=block] [data-feld=formel]').press('Enter');
  await warteDatei(/block Zusammenhang F A: F = sig\*A/);

  schritt = 'S2-7 Umbenennen in den Eigenschaften';
  await ruhig(p);
  const nameFeld = p.locator('[data-bearbeiten=block] [data-feld-name=block]');
  await nameFeld.fill('Kraft aus Spannung');
  await nameFeld.press('Enter');
  await warteDatei(/block Kraft aus Spannung: F = sig\*A/);
  pruefe(/block Kraft aus Spannung:/.test(lies().split(/\nbild/)[1] || ''), 'Lagezeile nicht mit umbenannt');
  await knoten(p, 'block:Kraft aus Spannung');

  schritt = 'S2-8 Größe ändern: Einheit und Art';
  await ruhig(p);
  await (await knoten(p, 'groesse:A')).click();
  await p.locator('[data-bearbeiten=groesse] [data-feld=einheit]').fill('m^2');
  await p.locator('[data-bearbeiten=groesse] [data-feld=einheit]').press('Tab');
  await warteDatei(/quantity A\s+\[m\^2\]/);
  await ruhig(p);
  await p.locator('[data-bearbeiten=groesse] [data-feld=art]').selectOption('waehlbar');
  await warteDatei(/quantity A\s+\[m\^2\]\s+design/);

  schritt = 'S2-9 Ziehen schreibt die Lage, Strg+Z und Strg+Umschalt+Z';
  await ruhig(p);
  const vorher = lies();
  const a = await mitte(await knoten(p, 'groesse:A'));
  await ziehe(p, a, { x: a.x + 120, y: a.y + 80 });
  await p.waitForFunction(v => true, vorher);
  const ende = Date.now() + 8000;
  while (lies() === vorher && Date.now() < ende) await new Promise(r => setTimeout(r, 100));
  const gezogen = lies();
  pruefe(gezogen !== vorher, 'Ziehen hat die Datei nicht geändert');
  pruefe(gezogen.replace(/\nbild[\s\S]*$/, '') === vorher.replace(/\nbild[\s\S]*$/, ''), 'Ziehen hat mehr als die Lage geändert');
  await ruhig(p);
  await p.mouse.click(feld.x + 20, feld.y + feld.height - 40);
  await p.keyboard.press('Control+z');
  await warteDatei(new RegExp('^' + vorher.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '$'));
  await ruhig(p);
  await p.keyboard.press('Control+Shift+z');
  await warteDatei(new RegExp('^' + gezogen.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '$'));

  schritt = 'S2-10 Entfernen einer benutzten Größe wird abgelehnt';
  await ruhig(p);
  const stand = lies();
  await (await knoten(p, 'groesse:sig')).click();
  await p.keyboard.press('Delete');
  const n = await nachricht(p, '.fehler');
  pruefe(n.fehler, `keine Ablehnung: ${n.text}`);
  pruefe(/sig wird in .* benutzt/.test(n.text), `Ablehnung nennt den Block nicht: ${n.text}`);
  pruefe(await p.locator('.ebene-nachricht [data-vorschlag]').count() === 1, 'kein Knopf „mit diesem Block entfernen“');
  pruefe(lies() === stand, 'Datei trotz Ablehnung geändert');

  schritt = 'S2-11 Mehrfachwahl und Entfernen von Block und Größe';
  await ruhig(p);
  await (await knoten(p, 'block:Kraft aus Spannung')).click();
  await (await knoten(p, 'groesse:sig')).click({ modifiers: ['Shift'] });
  await p.keyboard.press('Delete');
  await p.waitForFunction(() => !document.querySelector('.ebene-svg g.knoten[data-element="groesse:sig"]'), null, { timeout: 8000 });
  pruefe(!/sig/.test(lies()) && !/Kraft aus Spannung/.test(lies()), 'Block oder sig noch in der Datei');

  schritt = 'S2-12 Aufräumen, dann Neu anordnen nimmt den Abschnitt bild weg';
  await ruhig(p);
  await p.locator('[data-werkzeug=aufraeumen]').click();
  await nachricht(p);
  await ruhig(p);
  await p.locator('[data-werkzeug=anordnen]').click();
  await p.waitForFunction(() => true);
  const ende2 = Date.now() + 8000;
  while (/\bbild\b/.test(lies()) && Date.now() < ende2) await new Promise(r => setTimeout(r, 100));
  pruefe(!/^\s*layout\s*$/m.test(lies()), 'Abschnitt bild noch da');
  await knoten(p, 'groesse:F');
  await bild(p, 'ende');

  if (fehler.length) throw new Error('Konsolen- oder Seitenfehler:\n' + fehler.join('\n'));
  await browser.close();
  console.log('zeichnen.js: alle Schritte bestanden');
})().catch(async e => {
  console.error(e.message || e);
  if (seite && bilder) await seite.screenshot({ path: path.join(bilder, 's2_fehler.png') }).catch(() => {});
  process.exit(1);
});
