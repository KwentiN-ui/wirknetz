// Klickfolgen für die frühe Auslegung (M13 Teil B) gegen einen laufenden Server mit
// modelle/ (nicht Teil der CI). Keine Panik, keine Konsolenfehler.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   node pruefung/frueh.js http://127.0.0.1:3000 [Ordner für Bilder]
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const bilder = process.argv[3];
const VORGABEN = 'bekannt=Q:10000&bekannt=L:22&bekannt=HK:1&bekannt=v_h:0.13&bekannt=H_max:2'
  + '&bekannt=R_zul:80000&bekannt=h:1&bekannt=b:0.5&bekannt=t_w:0.005757585914120929'
  + '&bekannt=t_f:0.0058645107948606685&bekannt=a:2&bekannt=sig_y:235000000'
  + '&bekannt=n_R:1.0849336447381461&bekannt=D_R:0.4';
const KRAN = `${basis}/modell/kran_frueh?${VORGABEN}`;
const MIT_PUNKT = `${KRAN}&gesucht=eta_sig&gesucht=m_ges&start=Beispielkran`;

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
async function keinFehler(p) {
  const f = p.locator('section.feld.rechts .meldung.fehler, .kopf-fehler .meldung.fehler');
  if (await f.count()) throw new Error('Fehlermeldung: ' + (await f.first().innerText()));
}
const wert = async (p, name) => {
  const t = await p.locator('p.ergebnis', { hasText: name + ' = ' }).first().innerText();
  return Number(t.split('=')[1].trim().split(' ')[0]);
};
const tendenzen = p => p.locator('table.tendenzen').first().innerText();

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse, Bild, Fehler erlaubt]
const FOLGEN = [
  ['1 Kran mit Punkt: m_ges mit Kennzeichnung, eta_sig ohne Zahl mit Tabelle; neu laden', async p => {
    const t = await antwortText(p);
    if (!/m_ges = \d+/.test(t)) throw new Error('m_ges ohne Zahl');
    if (!/Näherung um den Punkt Beispielkran, über Stärke-Blöcke: .*Katzmasse/.test(t)) throw new Error('Kennzeichnung fehlt');
    if (await p.locator('p.kennzeichnung').first().evaluate(e => e.closest('.meldung'))) throw new Error('Kennzeichnung als Meldung');
    if (!/eta_sig: keine Zahl, weil: .*\(.*Waage.*\)/.test(t)) throw new Error('Satz ohne Zahl: ' + t.slice(0, 500));
    const tab = await tendenzen(p);
    if (!/h\s+gegenläufig\s+steigt über .*; fällt über .*Widerstandsmoment/.test(tab)) throw new Error('h gegenläufig: ' + tab.slice(0, 600));
    if (!/kein Einfluss/.test(tab)) throw new Error('kein Einfluss fehlt');
    if (!/Was fehlt für Zahlen/.test(t)) throw new Error('Abschnitt heben fehlt');
    if (!/eta_sig: keine Waage ohne Zahl/.test(t)) throw new Error('Satz statt Waage fehlt');
    if (bilder) await p.locator('section.bereich').nth(1).screenshot({ path: `${bilder}/m13b_antwort.png` });
    await p.reload(); await ruhig(p); await keinFehler(p);
    if (!/eta_sig: keine Zahl/.test(await antwortText(p))) throw new Error('nach Neuladen');
  }, /keine Zahl/, MIT_PUNKT],
  ['2 m_T nur aus Formeln ohne Hinweis, eta_B ohne Zahl', async p => {
    const t = await antwortText(p);
    if (!/m_T = \d+/.test(t)) throw new Error('m_T ohne Zahl');
    if (await p.locator('p.kennzeichnung').count()) throw new Error('Hinweis bei m_T');
    if (!/eta_B: keine Zahl/.test(t)) throw new Error('eta_B');
    if (!/(offen wegen|steigt|fällt|gegenläufig)/.test(await tendenzen(p))) throw new Error('Richtung fehlt');
  }, /eta_B: keine Zahl/, `${KRAN}&gesucht=m_T&gesucht=eta_B&start=Beispielkran`],
  ['3 Ohne Punkt: Satz zum fehlenden Bezug, Knopf behebt ihn', async p => {
    const t = await antwortText(p);
    if (!/ist eine Stärke und braucht einen Punkt als Bezug, der .* belegt/.test(t)) throw new Error('Satz: ' + t.slice(0, 400));
    await p.click('button.bezug'); await ruhig(p);
    await keinFehler(p);
    if (abfrage(p).get('start') !== 'Beispielkran') throw new Error('start fehlt: ' + p.url());
    if (!/m_ges = \d+/.test(await antwortText(p))) throw new Error('keine Zahl nach dem Knopf');
  }, /m_ges = /, `${KRAN}&gesucht=eta_sig&gesucht=m_ges`, null, true],
  ['4 Schieber an h: m_ges ändert sich, Tabelle von eta_sig bleibt', async p => {
    const m0 = await wert(p, 'm_ges');
    const t0 = await tendenzen(p);
    const regler = p.locator('input[aria-label="h stufenlos verstellen"]');
    await regler.scrollIntoViewIfNeeded();
    const box = await regler.boundingBox();
    const y = box.y + box.height / 2, x0 = box.x + box.width / 2;
    await p.mouse.move(x0, y); await p.mouse.down();
    for (let i = 1; i <= 8; i++) { await p.mouse.move(x0 + 0.2 * box.width * i / 8, y); await p.waitForTimeout(40); }
    await p.mouse.up(); await ruhig(p);
    await keinFehler(p);
    const m1 = await wert(p, 'm_ges');
    if (!(m1 > m0)) throw new Error(`m_ges ändert sich nicht: ${m0} -> ${m1}`);
    if (await tendenzen(p) !== t0) throw new Error('Tabelle von eta_sig geändert');
  }, /keine Zahl/, MIT_PUNKT],
  ['5 Rechengang von m_ges: Stärke-Schritt gilt nahe dem Bezug', async p => {
    const t = await p.locator('details.rechengang[open]').first().innerText();
    if (!/gilt nahe dem Bezug \(Punkt Beispielkran\)/.test(t)) throw new Error('Hinweis fehlt: ' + t.slice(0, 800));
  }, /Rechengang von m_ges/, `${MIT_PUNKT}&gang=m_ges`],
  ['6 Blockbild: vier Formen, heben hervorgehoben, Legende', async p => {
    const bild = p.locator('div.bild').first();
    for (const k of ['staerke', 'waage', 'block']) {
      if (await bild.locator(`svg g.block.${k}`).count() < 1) throw new Error('Form fehlt: ' + k);
    }
    if (await bild.locator('svg g.block.heben').count() < 5) throw new Error('heben nicht hervorgehoben');
    const legende = await bild.locator('p.legende').innerText();
    if (!/Gleichung.*Stärke.*Waage.*Abhängigkeit/s.test(legende)) throw new Error('Legende: ' + legende);
    // Ein Block aus „Was fehlt für Zahlen“ hebt im Bild hervor.
    await p.locator('ul.heben .blockknopf').first().hover();
    if (await bild.locator('svg g.block.hervor').count() !== 1) throw new Error('Hervorheben aus der Liste');
    if (bilder) await bild.screenshot({ path: `${bilder}/m13b_blockbild.png` });
  }, /Was fehlt für Zahlen/, MIT_PUNKT],
  ['7 Verlauf m_ges über Q: Kurve mit Hinweis auf die Näherung', async p => {
    if (await p.locator('.verlauf-svg polyline.modell').count() < 1) throw new Error('keine Kurve');
    const t = await p.locator('div.verlauf').first().innerText();
    if (!/Näherung um den Punkt Beispielkran/.test(t)) throw new Error('Hinweis fehlt: ' + t.slice(0, 300));
  }, /Verlauf von m_ges über Q/, `${MIT_PUNKT}&verlauf=m_ges:Q&faktoren=0.5:2`],
  ['8 Nachweis mit Zahl bewertet, Nachweis über eine Waage nicht: Satz in Antwort und Verlauf', async p => {
    const t = await antwortText(p);
    if (/Kein Nachweis gewählt/.test(t)) throw new Error('Nachweis still verschwunden');
    if (/Z: nicht bewertbar/.test(t)) throw new Error('Z fälschlich nicht bewertet: ' + t.slice(0, 600));
    if (!/S: nicht bewertbar wegen [^.]*Widerstandsmoment \(Waage\)/.test(t)) throw new Error('Satz zu S fehlt: ' + t.slice(0, 600));
    const v = await p.locator('div.verlauf').first().innerText();
    if (!/S: nicht bewertbar wegen/.test(v)) throw new Error('Satz im Verlauf fehlt: ' + v.slice(0, 300));
  }, /S: nicht bewertbar/, `${MIT_PUNKT}&zusatz=${encodeURIComponent('Z: R <= R_zul')}&zusatz=${encodeURIComponent('S: sig <= sig_y')}&nachweis=Z&nachweis=S&verlauf=m_ges:Q`],
];

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge, erwartet, adresse, , fehlerErlaubt] of FOLGEN) {
    const p = await b.newPage({ viewport: { width: 1400, height: 1000 }, deviceScaleFactor: bilder ? 2 : 1 });
    const probleme = [];
    p.on('pageerror', e => probleme.push('Seitenfehler: ' + e.message));
    p.on('console', m => { if (m.type() === 'error') probleme.push('Konsole: ' + m.text().split('\n').slice(0, 2).join(' ')); });
    p.setDefaultTimeout(8000);
    try {
      await p.goto(adresse); await ruhig(p);
      await folge(p);
      if (!fehlerErlaubt) await keinFehler(p);
      const text = await antwortText(p);
      if (!erwartet.test(text)) probleme.push('erwartet ' + erwartet + ', steht: ' + text.slice(0, 300).replace(/\n/g, ' | '));
      if (/Panik|panicked/.test(text)) probleme.push('Panik');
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
