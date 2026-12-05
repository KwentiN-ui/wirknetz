// Klickfolgen für Größen mit Vorzeichen (M10 Teil B) auf getriebestufe_vorzeichen gegen
// einen laufenden Server (nicht Teil der CI). Kein Seitenfehler, keine Konsolenfehler,
// keine Fehlermeldung im Antwortbereich, wo keine erwartet ist.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   node pruefung/vorzeichen.js http://127.0.0.1:3000 [Ordner für Bilder]
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const bilder = process.argv[3];
const SEITE = `${basis}/modell/getriebestufe_vorzeichen`;
const PUNKT = 'bekannt=T:205.0593&bekannt=n:25&bekannt=z1:21&bekannt=bw:0.035'
  + '&bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=KHb:1.7&bekannt=fK:290.58'
  + '&bekannt=ZE:0.1898&bekannt=sigHzul:1200&bekannt=x_max:1.5';
const fall = (a, xMin) => `${SEITE}?${PUNKT}&bekannt=z2:70&bekannt=m:0.00275&bekannt=a:${a}`
  + `&bekannt=x_min:${xMin}&gesucht=xs&gesucht=x2&nachweis=Unterschnitt%20Rad&start=AP2_Stufe1`;
const FALL_2 = fall('0.125', '-0.3');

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
const abfrage = p => new URL(p.url()).searchParams;
async function ruhig(p) {
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => !document.querySelector('.kopf-zustand.rechnet') && !/Rechne/.test(document.querySelector('section.feld.unten')?.innerText || ''));
  await p.waitForTimeout(200);
}
async function treffer(p, name) {
  await p.locator('input[type=search]').nth(0).fill(name);
  await p.locator('ul.treffer button', { hasText: new RegExp(`^${name} \\[`) }).first().click();
}
async function wert(p, name, w) {
  await p.fill(`input[aria-label="Wert von ${name}"]`, w);
}
async function fragen(p) { await p.waitForTimeout(600); await ruhig(p); }
const bekannt = (p, name) => (abfrage(p).getAll('bekannt').find(b => b.startsWith(name + ':')) || '').split(':')[1];
async function keinFehler(p) {
  const n = await p.locator('section.feld.rechts .meldung.fehler, .kopf-fehler .meldung.fehler').count();
  if (n) throw new Error('Fehlermeldung: ' + (await p.locator('section.feld.rechts .meldung.fehler, .kopf-fehler .meldung.fehler').first().innerText()));
}
// Schieber an einer Stelle zwischen 0 und 1 seiner Breite loslassen.
async function schiebe(p, name, anteil) {
  const regler = p.locator(`input[aria-label="${name} stufenlos verstellen"]`);
  await regler.scrollIntoViewIfNeeded();
  const box = await regler.boundingBox();
  const y = box.y + box.height / 2;
  await p.mouse.move(box.x + box.width / 2, y); await p.mouse.down();
  for (let i = 1; i <= 8; i++) {
    await p.mouse.move(box.x + box.width * (0.5 + (anteil - 0.5) * i / 8), y);
    await p.waitForTimeout(40);
  }
  await p.mouse.up(); await ruhig(p);
}
// Kreuzt die Kurve des Verlaufs die Nulllinie?
const kreuztNull = p => p.evaluate(() => {
  const null_ = document.querySelector('svg.verlauf-svg line.null');
  const linie = document.querySelector('svg.verlauf-svg polyline.modell');
  if (!null_ || !linie) return false;
  const y0 = Number(null_.getAttribute('y1'));
  const ys = linie.getAttribute('points').trim().split(/\s+/).map(q => Number(q.split(',')[1]));
  return ys.some(y => y < y0) && ys.some(y => y > y0);
});

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse, Bild]
const FOLGEN = [
  ['1 Punkt übernehmen, z2 und m eintragen, xs und x2 fragen', async p => {
    await p.click('text=Punkt übernehmen: AP2_Stufe1');
    await wert(p, 'z2', '70'); await wert(p, 'm', '0.00275');
    await treffer(p, 'xs'); await treffer(p, 'x2');
    await fragen(p); await keinFehler(p);
    const t = await antwortText(p);
    if (!/x2 = -0\.2567/.test(t)) throw new Error('x2 negativ fehlt');
    if (!/1 % mehr a gibt xs um [\d,]+ (größer|kleiner)/.test(t)) throw new Error('Satz „Einheiten je relativ“ über a fehlt');
    if (!/\+0\.4511 je 1 %/.test(t)) throw new Error('Einfluss im Maß des Satzes fehlt');
    if (!/xs über a: \+0\.4511 je 1 %/.test(t)) throw new Error('Waage im Maß des Satzes fehlt');
    // Der Bereich steht beim Feld einer Größe mit Vorzeichen.
    if (await p.locator('tr', { has: p.locator('td.name:text-is("x_min")') }).locator('.bereich-angabe').innerText() !== '-2 … 2') throw new Error('Bereich von x_min am Feld fehlt');
  }, /xs = -0\.04528/, SEITE, 'm10b_antwort_vorzeichen.png'],
  ['2 a = 0.125125: xs als 0', async p => {
    await keinFehler(p);
  }, /xs = 0\n/, fall('0.125125', '-0.3')],
  ['3 Unterschnitt Rad: Abstand erfüllt, x_min per Schieber über -0.257 verletzt', async p => {
    const t = await antwortText(p);
    if (!/Abstand 0\.04325, erfüllt/.test(t)) throw new Error('Abstand fehlt: ' + t.slice(0, 600));
    if (!/Grenze bei x_min = -0\.2567/.test(t)) throw new Error('Grenze als Wert fehlt');
    if (!/Flanke|x_min darf bis -0,257 gehen/.test(t)) throw new Error('Satz zur Grenze fehlt');
    // Linear: ±10 % der Breite 4 um -0.3, also -0.7 bis 0.1; 0.66 liegt bei etwa -0.17.
    await schiebe(p, 'x_min', 0.66);
    const x = Number(bekannt(p, 'x_min'));
    if (!(x > -0.257 && x < 0)) throw new Error('x_min nicht verstellt: ' + x);
    if (!/Abstand -[\d.]+, verletzt/.test(await antwortText(p))) throw new Error('nicht verletzt');
    if (await p.locator('.nachweis p.verletzt').count() !== 1) throw new Error('verletzt nicht hervorgehoben');
  }, /verletzt/, FALL_2],
  ['4 x_min = 0 und -0.5 eintragen, neu laden', async p => {
    for (const w of ['0', '-0.5']) {
      await wert(p, 'x_min', w); await fragen(p); await keinFehler(p);
      await p.reload(); await ruhig(p);
      if (bekannt(p, 'x_min') !== w) throw new Error(`x_min ${w} nicht in der Adresse: ` + p.url());
      if (await p.inputValue('input[aria-label="Wert von x_min"]') !== w) throw new Error(`x_min ${w} nicht im Feld`);
    }
    if (!/Abstand 0\.2433, erfüllt/.test(await antwortText(p))) throw new Error('Abstand bei -0.5');
  }, /Abstand/, FALL_2],
  ['5 Verlauf xs über a, Spanne 0.99 bis 1.01: kreuzt die Nulllinie', async p => {
    await p.locator('p.ergebnis:text-matches("^xs = ") + table').locator('td.name a:text-is("a")').click(); await ruhig(p);
    await p.fill('input[aria-label="Faktoren von"]', '0.99');
    await p.fill('input[aria-label="Faktoren bis"]', '1.01');
    await p.click('button:text-is("Spanne setzen")'); await ruhig(p);
    if (abfrage(p).get('faktoren') !== '0.99:1.01') throw new Error('Spanne fehlt: ' + p.url());
    if (!await kreuztNull(p)) throw new Error('Kurve kreuzt die Nulllinie nicht');
    const t = await antwortText(p);
    if (/nicht lösbar|Lösungsast/.test(t)) throw new Error('Ende im Verlauf');
    if (!/Die Gerade mit 0,45\d? je 1 %/.test(t)) throw new Error('Gerade fehlt');
    if (!/\(a = 0,1248\)/.test(t)) throw new Error('Wert neben dem Faktor nicht mit 4 Stellen');
    const striche = await p.locator('svg.verlauf-svg > text').evaluateAll(es => es.map(e => e.textContent));
    if (!striche.includes('0.1250') || striche.some(x => /e-1$/.test(x))) throw new Error('Achse: ' + striche.join(' '));
    if (!/Unterschnitt Rad: (im Verlauf kein Übergang|Abstand null bei)/.test(t)) throw new Error('Übergang fehlt');
    await p.reload(); await ruhig(p);
    if (!await kreuztNull(p)) throw new Error('nach Neuladen kein Bild');
  }, /Verlauf von xs über a/, FALL_2, 'm10b_verlauf_xs_ueber_a.png'],
  ['6 Verlauf x2 über x_min in Werten: linear, Übergang markiert, Punkt ziehen', async p => {
    const t = await antwortText(p);
    if (!/Unterschnitt Rad: Abstand null bei x_min = -0,2567/.test(t)) throw new Error('Übergang fehlt: ' + t.slice(0, 900));
    if (await p.locator('svg.verlauf-svg g.uebergang').count() < 1) throw new Error('Übergang nicht markiert');
    const striche = await p.locator('svg.verlauf-svg > text').evaluateAll(es => es.map(e => e.textContent));
    if (!striche.some(s => /^-0\.[1-4]$/.test(s))) throw new Error('keine lineare x-Achse: ' + striche.join(' '));
    // Den Ort auf der linearen Achse nach links ziehen.
    await p.locator('svg.verlauf-svg').scrollIntoViewIfNeeded();
    const ort = await p.locator('svg.verlauf-svg circle.ort').boundingBox();
    const y = ort.y + ort.height / 2;
    await p.mouse.move(ort.x + ort.width / 2, y); await p.mouse.down();
    for (let i = 1; i <= 6; i++) { await p.mouse.move(ort.x + ort.width / 2 - i * 10, y); await p.waitForTimeout(40); }
    await p.mouse.up(); await ruhig(p);
    const x = Number(bekannt(p, 'x_min'));
    if (!(x < -0.3 && x > -0.5)) throw new Error('x_min nicht gezogen: ' + x);
  }, /Verlauf von x2 über x_min/, `${FALL_2}&verlauf=x2:x_min&werte=-0.5:0`],
];

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge, erwartet, adresse, bild] of FOLGEN) {
    const p = await b.newPage({ viewport: { width: 1400, height: 1000 }, deviceScaleFactor: bild ? 2 : 1 });
    const probleme = [];
    p.on('pageerror', e => probleme.push('Seitenfehler: ' + e.message));
    p.on('console', m => { if (m.type() === 'error') probleme.push('Konsole: ' + m.text().split('\n').slice(0, 2).join(' ')); });
    p.setDefaultTimeout(8000);
    try {
      await p.goto(adresse); await ruhig(p);
      await folge(p);
      const text = await antwortText(p);
      if (!erwartet.test(text)) probleme.push('erwartet ' + erwartet + ', steht: ' + text.slice(0, 300).replace(/\n/g, ' | '));
      if (/Panik|panicked/.test(text)) probleme.push('Panik');
      if (bild && bilder) {
        const ziel = name.startsWith('5') ? p.locator('div.verlauf') : p.locator('section.bereich').nth(1);
        await ziel.screenshot({ path: `${bilder}/${bild}` });
      }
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
