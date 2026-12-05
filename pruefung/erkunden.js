// Klickfolgen zum Erkunden (Arbeitspunkt ziehen, Schieber an den Bekannten) auf
// messgeraet_nachweise und getriebestufe_gerade gegen einen laufenden Server (nicht Teil der CI).
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   node pruefung/erkunden.js http://127.0.0.1:3000
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const FRAGE = `${basis}/modell/messgeraet_nachweise?bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01` +
  '&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&bekannt=rho:7850&bekannt=sig_zul:250e6' +
  '&bekannt=b_min:0.030&gesucht=eps&nachweis=Spannungsnachweis&start=Bezug&verlauf=eps:S';

const GETRIEBE = `${basis}/modell/getriebestufe_gerade?bekannt=T:205.0593&bekannt=n:25&bekannt=z1:21` +
  '&bekannt=z2:60&bekannt=m:0.003&bekannt=a:0.125&bekannt=bw:0.035&bekannt=alpha:0.3490658503988659' +
  '&bekannt=KA:1.1&bekannt=KHb:1.7&bekannt=fK:290.58&bekannt=ZE:0.1898&bekannt=sigHzul:1200' +
  '&bekannt=x_max:1.5&gesucht=sigH1&start=AP2_Stufe1&verlauf=sigH1:a';

// Seit M18 B5 steht der Verlauf in der unteren Zeile der Werkbank, die Antwort rechts;
// geprüft wird beides zusammen.
const antwortText = async p => p.evaluate(() => {
  // Fragen-Werkbank: Kopf, alle Werkzeuge (auch verdeckte Reiter) und der Verlauf.
  const ws = [...document.querySelectorAll('.werkzeug.verborgen')];
  ws.forEach(w => w.classList.remove('verborgen'));
  const t = [...document.querySelectorAll('.ergebniskopf, section.feld.rechts .feld-inhalt, section.feld.unten .feld-inhalt')]
    .map(e => e.innerText).join('\n');
  ws.forEach(w => w.classList.add('verborgen'));
  return t;
});
const q = p => new URL(p.url()).searchParams;
const bekannt = (p, n) => (q(p).getAll('bekannt').find(b => b.startsWith(n + ':')) || '').split(':')[1];
async function ruhig(p) {
  await p.waitForTimeout(400);
  await p.waitForLoadState('networkidle');
  await p.waitForTimeout(200);
}
// Schieber einer Größe um einen Bruchteil seiner Breite aus der Mitte ziehen.
async function schiebe(p, name, anteil) {
  const box = await p.locator(`input[aria-label="${name} stufenlos verstellen"]`).boundingBox();
  const y = box.y + box.height / 2, x0 = box.x + box.width / 2;
  await p.mouse.move(x0, y);
  await p.mouse.down();
  for (let i = 1; i <= 8; i++) { await p.mouse.move(x0 + anteil * box.width * i / 8, y); await p.waitForTimeout(40); }
  await p.mouse.up();
  await ruhig(p);
}
const stellung = (p, name) => p.inputValue(`input[aria-label="${name} stufenlos verstellen"]`);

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
  ['Getriebe: m ins Unlösbare schieben springt zurück, Adresse bleibt lösbar', async p => {
    await schiebe(p, 'm', 0.45);
    const m = Number(bekannt(p, 'm'));
    if (!(m >= 0.003 && m < 0.0034)) throw new Error('m nicht zurück auf gültigen Wert: ' + m);
    if (Number(await p.inputValue('input[aria-label="Wert von m"]')) !== m) throw new Error('Wertfeld passt nicht zur Adresse');
    const hinweis = await p.locator('.gescheitert').innerText();
    if (!/keine Lösung/.test(hinweis) || !/zurück auf den letzten gültigen Wert m = /.test(hinweis)) throw new Error('Hinweis: ' + hinweis);
    if (await stellung(p, 'm') !== '500') throw new Error('Schieber nicht mittig');
    await schiebe(p, 'z1', 0.3); await schiebe(p, 'alpha', -0.3);
    if (await p.locator('.veraltet').count()) throw new Error('Antwort gehört nicht zum Formular');
    await p.reload(); await ruhig(p);
  }, /sigH1 = /, GETRIEBE],
  ['Getriebe: Schieber fein (m um wenige Prozent, bw um 15 %)', async p => {
    await schiebe(p, 'm', 0.04);
    const m = Number(bekannt(p, 'm'));
    if (!(m > 0.00301 && m < 0.0032)) throw new Error('m: ' + m);
    if (await stellung(p, 'm') !== '500') throw new Error('Schieber nicht mittig');
    await schiebe(p, 'bw', 0.1);
    const bw = Number(bekannt(p, 'bw'));
    if (!(bw > 0.037 && bw < 0.042)) throw new Error('bw: ' + bw);
  }, /sigH1 = /, GETRIEBE],
  ['Getriebe: fünf Pfeiltasten am Stück sind ein Eintrag', async p => {
    const vorher = await p.evaluate(() => history.length);
    await p.focus('input[aria-label="bw stufenlos verstellen"]');
    for (let i = 0; i < 5; i++) { await p.keyboard.press('PageUp'); await p.waitForTimeout(80); }
    await p.waitForTimeout(900); await ruhig(p);
    const nachher = await p.evaluate(() => history.length);
    if (nachher !== vorher + 1) throw new Error(`Einträge: ${nachher - vorher}`);
    if (!(Number(bekannt(p, 'bw')) > 0.05)) throw new Error('bw nicht gewachsen: ' + bekannt(p, 'bw'));
    if (await stellung(p, 'bw') !== '500') throw new Error('Schieber nicht mittig');
  }, /sigH1 = /, GETRIEBE],
  ['Verletzte Strecke getönt', async p => {
    if (await p.locator('rect.verletzt').count() < 1) throw new Error('keine Tönung');
  }, /Spannungsnachweis/],
];

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge, erwartet, adresse] of FOLGEN) {
    const p = await b.newPage({ viewport: { width: 1400, height: 1000 } });
    const probleme = [];
    p.on('pageerror', e => probleme.push('Seitenfehler: ' + e.message));
    p.on('console', m => { if (m.type() === 'error') probleme.push('Konsole: ' + m.text().split('\n').slice(0, 2).join(' ')); });
    p.setDefaultTimeout(8000);
    try {
      await p.goto(adresse || FRAGE); await ruhig(p);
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
