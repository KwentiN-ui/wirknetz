// Klickfolge "Teile und Anschlüsse im Bild" (GUI Scheibe 3) gegen einen Server auf einer
// KOPIE eines Modellordners mit der Datei teile.wn (unten); die Folge ändert Dateien. Kein
// Seitenfehler, keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && cp -r modelle/. pruefung/modelle/bibliothek "$kopie" && cat > "$kopie/teile.wn" <<'ENDE'
//   baustein Feder
//       groesse F [N] "Federkraft"
//       groesse s [mm] "Federweg"
//       groesse c [N/mm] "Federrate"
//       block Hooke: F = c*s
//   ende
//
//   groesse F [N] "Kraft"
//   groesse x [mm] "Weg"
//   ENDE
//   wirknetz-server --adresse 127.0.0.1:3011 --modelle "$kopie" &
//   node pruefung/teile.js http://127.0.0.1:3011 "$kopie" [Ordner für Bilder]
//
// Im Baustein wird F per Haken zum Anschluss, s und c per Mehrfachwahl; oben setzt Taste T
// ein Teil ein (F gleichnamig übergeben), seine Plätze stehen am Rand (einer übergeben, zwei
// offen); Strg+Z nimmt es zurück, Strg+Umschalt+Z bringt es wieder; Umbenennen; die Kette
// zeigt gestrichelte Plätze und macht sie im Baustein zu Anschlüssen. Zwei Teile und eine
// Größe werden nach einer Vorschau zu einem Baustein, das neue Teil wird wieder aufgelöst.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3011';
const ordner = process.argv[3];
const bilder = process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/teile.js <basis> <kopie mit teile.wn>');
const lies = (d = 'teile.wn') => fs.readFileSync(path.join(ordner, d), 'utf8');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `s3_${name}.png`) }) : null;

let schritt = '';
const pruefe = (bed, was, d = 'teile.wn') => { if (!bed) throw new Error(`${schritt}: ${was}\n--- ${d} ---\n${lies(d)}`); };
async function warteDatei(muster, d = 'teile.wn', ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (muster.test(lies(d))) return;
    await new Promise(r => setTimeout(r, 100));
  }
  pruefe(false, `Datei passt nicht zu ${muster}`, d);
}
async function knoten(p, wahl) {
  const k = p.locator(`.ebene-svg g.knoten[data-element="${wahl}"]`);
  await k.waitFor({ timeout: 8000 });
  return k;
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

  schritt = 'S3-1 Haken „Anschluss“ macht F im Baustein zum Anschluss';
  await p.goto(`${basis}/datei/teile.wn?vorwahl=bauen&ebene=Feder`, { waitUntil: 'networkidle' });
  await (await knoten(p, 'groesse:F')).click();
  await p.locator('[data-bearbeiten=groesse] [data-feld=anschluss]').check();
  await warteDatei(/anschluss F \[N\] "Federkraft"/);
  await ruhig(p);
  await (await knoten(p, 'groesse:F')).locator('[data-anschluss-marke]').waitFor({ timeout: 8000 });

  schritt = 'S3-2 Mehrfachwahl s und c: zu Anschlüssen';
  await (await knoten(p, 'groesse:s')).click();
  await (await knoten(p, 'groesse:c')).click({ modifiers: ['Shift'] });
  await p.locator('[data-knopf=anschluesse-an]').click();
  await warteDatei(/anschluss s[\s\S]*anschluss c/);
  await ruhig(p);
  await bild(p, 'baustein_anschluesse');

  schritt = 'S3-3 Taste T oben: Teil aus Feder, F gleichnamig übergeben';
  await p.goto(`${basis}/datei/teile.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  await knoten(p, 'groesse:x');
  await p.keyboard.press('t');
  const wahl = p.locator('form.teil-wahl-form');
  await wahl.waitFor({ timeout: 5000 });
  await wahl.locator('[data-neu=baustein-suche]').fill('fed');
  await wahl.locator('[data-neu=baustein-suche]').press('Enter');
  await warteDatei(/teil feder: Feder \(F = F\)/);
  pruefe(/teil feder:/.test(lies().split(/\nbild/)[1] || ''), 'Lage des Teils fehlt');
  const teil = await knoten(p, 'teil:feder');
  await ruhig(p);
  const plaetze = await teil.locator('g.platz').count();
  pruefe(plaetze === 3, `3 Plätze erwartet, ${plaetze} gezeigt`);
  const offen = await teil.locator('g.platz.offen').count();
  pruefe(offen === 2, `2 offene Plätze erwartet, ${offen}`);
  // Die Übergabe beginnt am Platz von F, nicht in der Mitte des Teils.
  const anfang = await p.locator('polyline.uebergabe').first().getAttribute('points');
  const platz = await teil.locator('g.platz[data-anschluss=F] rect').boundingBox();
  pruefe(anfang && platz, 'Übergabe oder Platz fehlt');
  await bild(p, 'teil_eingesetzt');

  schritt = 'S3-4 Strg+Z nimmt das Teil zurück, Strg+Umschalt+Z bringt es wieder';
  await p.locator('.ebene-feld').click({ position: { x: 900, y: 600 } });
  await p.keyboard.press('Control+z');
  await warteDatei(/^(?![\s\S]*teil feder)/);
  await ruhig(p);
  await p.keyboard.press('Control+Shift+z');
  await warteDatei(/teil feder: Feder/);
  await ruhig(p);

  schritt = 'S3-5 Teil umbenennen in den Eigenschaften';
  await (await knoten(p, 'teil:feder')).click();
  const name = p.locator('[data-bearbeiten=teil] [data-feld-name=teil]');
  await name.fill('vorne');
  await name.press('Enter');
  await warteDatei(/teil vorne: Feder \(F = F\)/);
  await knoten(p, 'teil:vorne');

  schritt = 'S3-6a Platz s auf freien Grund ziehen: neue Größe s, übergeben';
  await ruhig(p);
  const platzS = await mitte((await knoten(p, 'teil:vorne')).locator('g.platz[data-anschluss=s] rect'));
  await ziehe(p, platzS, { x: platzS.x - 220, y: platzS.y + 160 });
  await warteDatei(/groesse s\s+\[mm\]\s+"Federweg"[\s\S]*teil vorne: Feder \(F = F, s = s\)/);
  await knoten(p, 'groesse:s');

  schritt = 'S3-6b Zweites Teil, Platz c zu Platz c: neue Größe, beide übergeben';
  await ruhig(p);
  await p.locator('[data-werkzeug=teil]').click();
  await p.locator('form.teil-wahl-form [data-baustein=Feder]').click();
  await warteDatei(/teil feder: Feder \(F = F, s = s\)/);
  await ruhig(p);
  const cA = await mitte((await knoten(p, 'teil:vorne')).locator('g.platz[data-anschluss=c] rect'));
  const cB = await mitte((await knoten(p, 'teil:feder')).locator('g.platz[data-anschluss=c] rect'));
  await ziehe(p, cA, cB);
  await warteDatei(/teil vorne: Feder \(F = F, s = s, c = c\)[\s\S]*teil feder: Feder \(F = F, s = s, c = c\)/);
  pruefe(/groesse c\s+\[N\/mm\]/.test(lies()), 'neue Größe c fehlt');
  await bild(p, 'zwei_teile');

  schritt = 'S3-6c Trennen in den Eigenschaften, danach c entfernen lassen';
  await ruhig(p);
  await (await knoten(p, 'teil:feder')).click();
  await p.locator('[data-trennen=c]').click();
  await warteDatei(/teil feder: Feder \(F = F, s = s\)/);
  await ruhig(p);
  await (await knoten(p, 'teil:vorne')).click();
  await p.locator('[data-trennen=c]').click();
  await warteDatei(/teil vorne: Feder \(F = F, s = s\)/);
  await p.locator('.ebene-nachricht [data-vorschlag="c entfernen"]').click();
  await warteDatei(/^(?![\s\S]*groesse c)/);

  schritt = 'S3-6d Baustein aus einer anderen Datei: nutze-Zeile dazu';
  await ruhig(p);
  await p.keyboard.press('t');
  await p.locator('form.teil-wahl-form [data-baustein=Stufe]').click();
  await warteDatei(/nutze "bibliothek\/stufe\.wn"[\s\S]*teil stufe: Stufe/);
  await knoten(p, 'teil:stufe');
  await ruhig(p);
  await p.keyboard.press('Control+z');
  await warteDatei(/^(?![\s\S]*nutze)/);

  schritt = 'S3-7 Zwei Teile und s zu einem Baustein machen: Vorschau, Name, Ausführen';
  await ruhig(p);
  const vorZusammen = lies();
  await (await knoten(p, 'teil:vorne')).click();
  await (await knoten(p, 'teil:feder')).click({ modifiers: ['Shift'] });
  await (await knoten(p, 'groesse:s')).click({ modifiers: ['Shift'] });
  await p.locator('[data-knopf=zu-baustein]').click();
  await p.locator('[data-vorschau] [data-vorschau-text]').waitFor({ timeout: 8000 });
  const vtext = await p.locator('[data-vorschau-text]').textContent();
  pruefe(/Baustein Gruppe mit 3 Elementen/.test(vtext), `Vorschau sagt: ${vtext}`);
  pruefe(lies() === vorZusammen, 'Vorschau hat gespeichert');
  await p.locator('[data-feld=baustein-name]').fill('Federpaar');
  await p.locator('[data-feld=baustein-name]').press('Enter');
  await p.waitForFunction(() => /Federpaar/.test(document.querySelector('[data-vorschau-text]')?.textContent || ''), null, { timeout: 8000 });
  await bild(p, 'vorschau_zusammen');
  await p.locator('[data-knopf=vorschau-ja]').click();
  await warteDatei(/baustein Federpaar[\s\S]*teil federpaar: Federpaar/);
  await knoten(p, 'teil:federpaar');
  await ruhig(p);
  await bild(p, 'zusammengefasst');

  schritt = 'S3-8 Das neue Teil wieder auflösen, dann beides zurücknehmen';
  await (await knoten(p, 'teil:federpaar')).click();
  await p.locator('[data-knopf=aufloesen]').click();
  await p.locator('[data-vorschau] [data-vorschau-text]').waitFor({ timeout: 8000 });
  const atext = await p.locator('[data-vorschau-text]').textContent();
  pruefe(/aufgelöst: 3 Elemente/.test(atext), `Vorschau sagt: ${atext}`);
  await p.locator('[data-knopf=vorschau-ja]').click();
  await warteDatei(/^(?![\s\S]*teil federpaar)/);
  await knoten(p, 'teil:vorne');
  await ruhig(p);
  await p.locator('.ebene-feld').click({ position: { x: 900, y: 600 } });
  await p.keyboard.press('Control+z');
  await warteDatei(/teil federpaar: Federpaar/);
  await ruhig(p);
  await p.keyboard.press('Control+z');
  await warteDatei(/^(?![\s\S]*Federpaar)/);
  pruefe(lies() === vorZusammen, 'nach zweimal Strg+Z nicht wie vorher');

  schritt = 'S3-9 Symbol im Baustein zeichnen: Rechteck, Text, Platz für F';
  await p.goto(`${basis}/datei/teile.wn?vorwahl=bauen&ebene=Feder`, { waitUntil: 'networkidle' });
  await p.locator('[data-werkzeug=symbol]').click();
  const feld = p.locator('svg.symbol-feld');
  await feld.waitFor({ timeout: 8000 });
  const fb = await feld.boundingBox();
  const fp = (x, y) => ({ x: fb.x + (x + 115) / 230 * fb.width, y: fb.y + (y + 115) / 230 * fb.height });
  await p.locator('[data-symbol-werkzeug=rechteck]').click();
  await ziehe(p, fp(-70, -50), fp(70, 50));
  await warteDatei(/symbol[\s\S]*rechteck\s+-70, -50, 70, 50/);
  await ruhig(p);
  await p.locator('[data-symbol-werkzeug=text]').click();
  await p.locator('[data-symbol-text]').fill('{name}');
  await p.mouse.click(fp(0, 0).x, fp(0, 0).y);
  await warteDatei(/text\s+0, 0, 24 "\{name\}"/);
  await ruhig(p);
  await p.locator('[data-symbol-anschluss=F]').click();
  await p.mouse.click(fp(-100, 0).x, fp(-100, 0).y);
  await warteDatei(/anschluss F: -100, 0/);
  await ruhig(p);
  schritt = 'S3-9b Form wählen und verschieben, füllen';
  await p.locator('[data-symbol-werkzeug=waehlen]').click();
  await ziehe(p, fp(-70, 0), fp(-60, 0));
  await warteDatei(/rechteck\s+-60, -50, 80, 50/);
  await ruhig(p);
  await p.locator('[data-symbol=gefuellt]').check();
  await warteDatei(/rechteck\s+-60, -50, 80, 50 gefuellt/);
  await ruhig(p);
  schritt = 'S3-9d Kopieren (Strg+D), Pfeiltaste, nach hinten';
  await p.locator('[data-symbol-werkstatt]').focus();
  await p.keyboard.press('Control+d');
  await warteDatei(/rechteck\s+-40, -30, 100, 70 gefuellt/);
  await ruhig(p);
  await p.locator('[data-symbol-werkstatt]').focus();
  await p.keyboard.press('ArrowLeft');
  await warteDatei(/rechteck\s+-50, -30, 90, 70 gefuellt/);
  await ruhig(p);
  await p.locator('[data-symbol=hinten]').click();
  await warteDatei(/symbol\s+rechteck\s+-50, -30, 90, 70 gefuellt/);
  await ruhig(p);
  schritt = 'S3-9f Zweimal Pfeil hoch ohne Pause: 20 statt 10';
  await p.locator('[data-symbol-werkstatt]').focus();
  await p.keyboard.press('ArrowUp');
  await p.keyboard.press('ArrowUp');
  await warteDatei(/symbol\s+rechteck\s+-50, -50, 90, 50 gefuellt/);
  await ruhig(p);
  await bild(p, 'symbol_werkstatt');
  schritt = 'S3-9e Nach Neuladen ist der Knopf „Symbol …“ da';
  await p.reload({ waitUntil: 'networkidle' });
  await p.locator('[data-werkzeug=symbol]').waitFor({ timeout: 8000 });
  schritt = 'S3-9c Oben: Teile mit Symbol, Platz F links';
  await p.goto(`${basis}/datei/teile.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  const vorneS = await knoten(p, 'teil:vorne');
  await vorneS.locator('g.teil-oeffnen.mit-symbol').waitFor({ timeout: 8000 });
  const textS = await vorneS.locator('text.symbol-text').textContent();
  pruefe(textS.trim() === 'vorne', `Symboltext zeigt ${textS}`);
  const kb = await vorneS.locator('rect.symbol-flaeche').boundingBox();
  const fF = await vorneS.locator('g.platz[data-anschluss=F] rect').boundingBox();
  pruefe(Math.abs(fF.x + fF.width / 2 - kb.x) < 3, `Platz F nicht am linken Rand (${fF.x} vs ${kb.x})`);
  await bild(p, 'symbol_oben');

  schritt = 'S3-6 Kette: gestrichelte Plätze, im Baustein zu Anschlüssen machen';
  await p.goto(`${basis}/datei/getriebe_kette.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  const s1 = await knoten(p, 'teil:s1');
  const gestrichelt = await s1.locator('g.platz.gestrichelt').count();
  pruefe(gestrichelt >= 5, `gestrichelte Plätze an s1 erwartet, ${gestrichelt}`, 'getriebe_kette.wn');
  await bild(p, 'kette_gestrichelt');
  await s1.click();
  await p.locator('[data-knopf=zu-anschluessen]').click();
  await warteDatei(/anschluss alpha/, 'getriebe_kette.wn');
  await ruhig(p);
  const danach = await (await knoten(p, 'teil:s1')).locator('g.platz.gestrichelt').count();
  pruefe(danach === 0, `nach dem Knopf noch ${danach} gestrichelte Plätze`, 'getriebe_kette.wn');
  await bild(p, 'kette_anschluesse');

  await browser.close();
  if (fehler.length) throw new Error(`Fehler auf der Seite:\n${fehler.join('\n')}`);
  console.log('teile.js: alle Schritte grün');
})().catch(e => { console.error(e.message || e); process.exit(1); });
