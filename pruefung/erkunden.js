// Klickfolgen zum Erkunden (Arbeitspunkt ziehen, Schieber an den Bekannten) auf
// messgeraet_nachweise gegen einen laufenden Server (nicht Teil der CI).
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   node pruefung/erkunden.js http://127.0.0.1:3000
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const FRAGE = `${basis}/modell/messgeraet_nachweise?bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01` +
  '&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&bekannt=rho:7850&bekannt=sig_zul:250e6' +
  '&bekannt=b_min:0.030&gesucht=eps&nachweis=Spannungsnachweis&start=Bezug&verlauf=eps:S';

const antwortText = p => p.locator('section.bereich').nth(1).innerText();
const q = p => new URL(p.url()).searchParams;
const bekannt = (p, n) => (q(p).getAll('bekannt').find(b => b.startsWith(n + ':')) || '').split(':')[1];
async function ruhig(p) {
  await p.waitForTimeout(400);
  await p.waitForLoadState('networkidle');
  await p.waitForTimeout(200);
}
async function ziehe(p, von, bis, schritte = 12) {
  const box = await p.locator('svg.verlauf-svg').boundingBox();
  const y = box.y + box.height / 2;
  await p.mouse.move(box.x + von * box.width, y);
  await p.mouse.down();
  for (let i = 1; i <= schritte; i++) {
    await p.mouse.move(box.x + (von + (bis - von) * i / schritte) * box.width, y);
    await p.waitForTimeout(30);
  }
  await p.mouse.up();
  await ruhig(p);
}

const FOLGEN = [
  ['Ort im Verlauf nach rechts ziehen: S wächst, ein Eintrag im Verlauf', async p => {
    const vorher = p.url();
    const s0 = Number(bekannt(p, 'S'));
    await ziehe(p, 0.55, 0.8);
    const s1 = Number(bekannt(p, 'S'));
    if (!(s1 > s0 * 1.5)) throw new Error(`S nicht gewachsen: ${s0} -> ${s1}`);
    if (q(p).get('verlauf') !== 'eps:S') throw new Error('Verlauf aus der Adresse verloren');
    const feld = await p.inputValue('input[aria-label="Wert von S"]');
    if (Number(feld) !== s1) throw new Error(`Wertfeld ${feld} statt ${s1}`);
    if (!/abweichend von Punkt Bezug/.test(await p.locator('section.bereich').nth(0).innerText())) throw new Error('kein Hinweis „abweichend“');
    await p.goBack(); await ruhig(p);
    if (p.url() !== vorher) throw new Error('Zurück landet nicht vor dem Ziehen: ' + p.url());
  }, /eps = /],
  ['Ziehen weit nach links hält am Ende der Kurve', async p => {
    await ziehe(p, 0.55, -0.5);
    const s = Number(bekannt(p, 'S'));
    if (!(s > 0 && s < 50e3)) throw new Error('S: ' + s);
  }, /eps = /],
  ['Schieber an h: Kurve kommt neu, alte bleibt blass', async p => {
    const regler = p.locator('input[aria-label="h stufenlos verstellen"]');
    const box = await regler.boundingBox();
    await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await p.mouse.down();
    for (let i = 1; i <= 8; i++) { await p.mouse.move(box.x + box.width / 2 + i * 6, box.y + box.height / 2); await p.waitForTimeout(40); }
    await p.mouse.up();
    await ruhig(p);
    const h = Number(bekannt(p, 'h'));
    if (!(h > 0.0133)) throw new Error('h nicht gewachsen: ' + h);
    if (await p.locator('polyline.blass').count() !== 1) throw new Error('keine blasse Kurve');
  }, /eps = /],
  ['Zurück zu Punkt Bezug', async p => {
    await ziehe(p, 0.55, 0.75);
    await p.click('button:text-is("zurück zu Punkt Bezug")'); await ruhig(p);
    if (Number(bekannt(p, 'S')) !== 50000) throw new Error('S nicht zurück: ' + bekannt(p, 'S'));
    if (await p.locator('.abweichend').count()) throw new Error('noch abweichend');
  }, /eps = 0\.001005/],
  ['Verletzte Strecke getönt', async p => {
    if (await p.locator('rect.verletzt').count() < 1) throw new Error('keine Tönung');
  }, /Spannungsnachweis/],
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
      await p.goto(FRAGE); await ruhig(p);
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
