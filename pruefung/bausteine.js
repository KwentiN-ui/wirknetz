// Klickfolgen für Bausteine (M9 Teil B) gegen laufende Server (nicht Teil der CI):
// getriebe_kette aus modelle/ und das geschachtelte getriebe_paar aus pruefung/modelle/.
// Kein Seitenfehler, keine Konsolenfehler.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   wirknetz-server --adresse 127.0.0.1:3001 --modelle pruefung/modelle &
//   node pruefung/bausteine.js http://127.0.0.1:3000 http://127.0.0.1:3001
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const basis2 = process.argv[3] || 'http://127.0.0.1:3001';

const STUFE1 = 'bekannt=s1.T:205.0593&bekannt=s1.n:25&bekannt=s1.z1:21&bekannt=s1.z2:60' +
  '&bekannt=s1.m:0.003&bekannt=s1.a:0.125&bekannt=s1.bw:0.035&bekannt=s1.KHb:1.7&bekannt=s1.fK:290.58';
const AUSSEN = 'bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=ZE:0.1898' +
  '&bekannt=sigHzul:1200&bekannt=x_max:1.5';
const S2 = { T: '585.9', z1: '21', z2: '60', m: '0.004', a: '0.165', bw: '0.045', KHb: '1.7', fK: '290.58' };
const s2Abfrage = vorne => Object.entries(S2).map(([n, w]) => `bekannt=${vorne}s2.${n}:${w}`).join('&');
const KETTE = `${basis}/modell/getriebe_kette`;
const KETTE_S2 = `${KETTE}?${STUFE1}&${AUSSEN}&${s2Abfrage('')}&gesucht=s2.sigH1&start=AP2_Stufe1`;
const mitP = q => q.replace(/bekannt=/g, 'bekannt=p.').replace('gesucht=', 'gesucht=p.');
const PAAR_S2 = `${basis2}/modell/getriebe_paar?${mitP(`${STUFE1}&${AUSSEN}&${s2Abfrage('')}&gesucht=s2.sigH1`)}&start=AP2_Stufe1`;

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
  await p.waitForTimeout(200);
}
async function treffer(p, text, name) {
  await p.locator('input[type=search]').nth(0).fill(text);
  await p.locator('ul.treffer button', { hasText: new RegExp(`^${name.replace(/\./g, '\\.')} \\[`) }).first().click();
}
const teilAuf = (p, pfad) => p.click(`svg g[aria-label="Teil ${pfad} aufklappen"]`);
const teilZu = (p, pfad) => p.click(`svg g[aria-label="Teil ${pfad} zuklappen"]`);
const rahmen = p => p.locator('svg g.rahmen').count();

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse]
const FOLGEN = [
  ['Kette: Punkt übernehmen, s2-Werte eintragen, s2.sigH1 suchen und fragen', async p => {
    await p.click('text=Punkt übernehmen: AP2_Stufe1');
    // Ein Klick auf s2 in der Übersicht setzt die Suche auf das Teil.
    await p.click('button.teil-wahl:text-is("s2")');
    if (await p.inputValue('input[type=search] >> nth=0') !== 's2.') throw new Error('Suche nicht auf s2 gesetzt');
    for (const [n, w] of Object.entries(S2)) {
      await treffer(p, 's2.', `s2.${n}`);
      await p.selectOption(`select[aria-label="Rolle von s2.${n}"]`, 'bekannt');
      await p.fill(`input[aria-label="Wert von s2.${n}"]`, w);
    }
    await treffer(p, 'sigH1', 's2.sigH1');
    await p.waitForTimeout(600); await ruhig(p);
    if (!abfrage(p).getAll('gesucht').includes('s2.sigH1')) throw new Error('gesucht fehlt: ' + p.url());
    // Pfad abgesetzt in Frage und Antwort.
    if (await p.locator('table.gewaehlt td.name .pfad', { hasText: 's2.' }).count() < 9) throw new Error('Pfad in der Frage fehlt');
    if (await p.locator('p.ergebnis .pfad:text-is("s2.")').count() !== 1) throw new Error('Pfad im Ergebnis fehlt');
  }, /s2\.sigH1 = \d+/, KETTE],
  ['Kette: s1 im Blockbild aufklappen, neu laden, zurück', async p => {
    if (await p.locator('svg g.teil').count() !== 2) throw new Error('zwei Kästen erwartet');
    if (await p.locator('svg g.teil.beteiligt').count() < 1) throw new Error('kein Teil als beteiligt markiert');
    await teilAuf(p, 's1'); await ruhig(p);
    if (!abfrage(p).getAll('offen').includes('s1')) throw new Error('offen fehlt: ' + p.url());
    if (await rahmen(p) !== 1) throw new Error('kein Rahmen um s1');
    await p.reload(); await ruhig(p);
    if (await rahmen(p) !== 1) throw new Error('Rahmen nach Neuladen weg');
    await p.goBack(); await ruhig(p);
    if (abfrage(p).getAll('offen').length) throw new Error('zurück lässt s1 offen: ' + p.url());
    if (await rahmen(p) !== 0 || await p.locator('svg g.teil').count() !== 2) throw new Error('zurück zeigt nicht beide Kästen');
  }, /s2\.sigH1 = /, KETTE_S2],
  ['Kette: Suche über Teile und gleichgesetzte Namen', async p => {
    await p.locator('input[type=search]').nth(0).fill('sigH1'); await ruhig(p);
    const liste = await p.locator('ul.treffer').innerText();
    if (!/^s1\.sigH1 \[/m.test(liste) || !/^s2\.sigH1 \[/m.test(liste)) throw new Error('Treffer fehlen: ' + liste);
    if (await p.locator('ul.treffer .pfad', { hasText: 's1.' }).count() < 1) throw new Error('Pfad im Treffer nicht abgesetzt');
    await p.locator('input[type=search]').nth(0).fill('s1.alpha'); await ruhig(p);
    const alpha = await p.locator('ul.treffer').innerText();
    if (!/^alpha \[1\]/m.test(alpha)) throw new Error('s1.alpha findet alpha nicht: ' + alpha);
  }, /Noch keine Frage/, KETTE],
  ['Kette: Verlauf über s2.a, Schieber an s2.bw, Zusatzblock mit Pfadnamen', async p => {
    await p.click('section.bereich >> nth=1 >> td.name a:has-text("s2.a")'); await ruhig(p);
    if (abfrage(p).get('verlauf') !== 's2.sigH1:s2.a') throw new Error('Verlauf fehlt: ' + p.url());
    if (await p.locator('svg.verlauf-svg').count() !== 1) throw new Error('kein Verlaufsbild');
    const regler = p.locator('input[aria-label="s2.bw stufenlos verstellen"]');
    await regler.scrollIntoViewIfNeeded();
    const box = await regler.boundingBox();
    await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2); await p.mouse.down();
    for (let i = 1; i <= 6; i++) { await p.mouse.move(box.x + box.width / 2 + i * 5, box.y + box.height / 2); await p.waitForTimeout(40); }
    await p.mouse.up(); await ruhig(p);
    const bw = Number((abfrage(p).getAll('bekannt').find(b => b.startsWith('s2.bw:')) || '').split(':')[1]);
    if (!(bw > 0.045)) throw new Error('s2.bw nicht verstellt: ' + bw);
    await p.fill('textarea.zusatz', 'Probe: s2.sigH1 <= 900');
    await p.click('button:text-is("Hinzufügen")');
    await p.locator('ul.zusatzbloecke li', { hasText: 'Probe' }).locator('input[type=checkbox]').check();
    await p.waitForTimeout(600); await ruhig(p);
    if (!/Probe[\s\S]*Auslastung/.test(await antwortText(p))) throw new Error('Zusatzblock nicht bewertet');
  }, /s2\.sigH1 = /, KETTE_S2],
  ['Paar: Aufklappen über zwei Ebenen, neu laden, zurück', async p => {
    if (await p.locator('svg g.teil').count() !== 1) throw new Error('ein Kasten p erwartet');
    await teilAuf(p, 'p'); await ruhig(p);
    if (await rahmen(p) !== 1 || await p.locator('svg g.teil').count() !== 2) throw new Error('p offen: Rahmen und zwei Kästen erwartet');
    await teilAuf(p, 'p.s2'); await ruhig(p);
    if (await rahmen(p) !== 2) throw new Error('zwei Rahmen erwartet');
    if (abfrage(p).getAll('offen').join(',') !== 'p,p.s2') throw new Error('Adresse: ' + p.url());
    await p.reload(); await ruhig(p);
    if (await rahmen(p) !== 2) throw new Error('Rahmen nach Neuladen weg');
    await teilZu(p, 'p'); await ruhig(p);
    if (await rahmen(p) !== 0) throw new Error('p zugeklappt, trotzdem Rahmen');
    await p.goBack(); await ruhig(p);
    if (await rahmen(p) !== 2) throw new Error('zurück stellt zwei Rahmen nicht her');
    await p.goBack(); await ruhig(p);
    if (await rahmen(p) !== 1) throw new Error('zweimal zurück: ein Rahmen erwartet');
    const baum = await p.locator('.teile-uebersicht').innerText();
    if (!/p: Paar/.test(baum) || !/s1: Stufe/.test(baum) || !/s2: Stufe/.test(baum)) throw new Error('Übersicht: ' + baum);
  }, /p\.s2\.sigH1 = /, PAAR_S2],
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
      await p.goto(adresse); await ruhig(p);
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
