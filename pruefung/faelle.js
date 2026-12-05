// Klickfolgen für Fälle, Stufentabellen und Kennlinien (M12 Teil B) gegen zwei laufende
// Server (nicht Teil der CI): einer mit modelle/, einer mit pruefung/modelle/. Keine Panik,
// keine Konsolenfehler.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   wirknetz-server --adresse 127.0.0.1:3001 --modelle pruefung/modelle &
//   node pruefung/faelle.js http://127.0.0.1:3000 http://127.0.0.1:3001 [Ordner für Bilder]
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const klein = process.argv[3] || 'http://127.0.0.1:3001';
const bilder = process.argv[4];
const TABELLEN = `${basis}/modell/getriebestufe_tabellen?bekannt=T:205.0593&bekannt=n:25`
  + '&bekannt=z1:21&bekannt=z2:60&bekannt=m:0.003&bekannt=a:0.125&bekannt=bw:0.035'
  + '&bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=KHb:1.7&bekannt=K:174'
  + '&bekannt=ZE:0.1898&gesucht=sigH1&start=AP2_Stufe1';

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
const bekannt = (p, n) => Number((abfrage(p).getAll('bekannt').find(b => b.startsWith(n + ':')) || '').split(':')[1]);
async function ruhig(p) {
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => !document.querySelector('.kopf-zustand.rechnet') && !/Rechne/.test(document.querySelector('section.feld.unten')?.innerText || ''));
  await p.waitForTimeout(200);
}
async function keinFehler(p) {
  const n = await p.locator('section.feld.rechts .meldung.fehler, .kopf-fehler .meldung.fehler').count();
  if (n) throw new Error('Fehlermeldung: ' + (await p.locator('section.feld.rechts .meldung.fehler, .kopf-fehler .meldung.fehler').first().innerText()));
}
const fallzeile = p => p.locator('details.fall').first();
const aktiv = p => fallzeile(p).locator('summary .aktiv').innerText();
const wert = async (p, name) => {
  const t = await p.locator('p.ergebnis', { hasText: name + ' = ' }).first().innerText();
  return Number(t.split('=')[1].trim().split(' ')[0]);
};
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

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse, Bild, Fehler erlaubt]
const FOLGEN = [
  ['1 Fälle: aktiver Fall, aufklappen zeigt Vergleiche, bleibt nach Neuladen offen', async p => {
    const kopf = await fallzeile(p).locator('summary').innerText();
    if (!/Linienlastfaktor: bis 200, fF = 1\.67/.test(kopf)) throw new Error('Kopf: ' + kopf);
    if (await fallzeile(p).getAttribute('open') !== null) throw new Error('schon offen');
    await fallzeile(p).locator('summary').click(); await ruhig(p);
    if (!abfrage(p).getAll('fall').includes('Linienlastfaktor')) throw new Error('fall fehlt: ' + p.url());
    const t = await fallzeile(p).innerText();
    if (!/Wechsel zu „bis 100“ bei bw mal [\d,]+/.test(t)) throw new Error('Wechsel zu bis 100 fehlt: ' + t.slice(0, 600));
    if (!/„bis 200“ endet bei bw mal/.test(t)) throw new Error('Ende von bis 200 fehlt');
    if (await fallzeile(p).locator('.verletzt').count()) throw new Error('als Verletzung gefärbt');
    // Stufentabelle als kleine Tabelle, die Zeile des aktiven Falls hervorgehoben.
    if (await p.locator('table.stufen tbody tr').count() !== 8) throw new Error('nicht alle Stufen');
    const aktiv = await p.locator('table.stufen tr.aktiv').innerText();
    if (!/bis 200\s+1\.67/.test(aktiv)) throw new Error('aktive Stufe: ' + aktiv);
    await p.reload(); await ruhig(p);
    if (await fallzeile(p).getAttribute('open') === null) throw new Error('nach Neuladen zu');
    // Blockbild: Fallblock mit eigener Form und Legende.
    if (await p.locator('g.block.fall polygon').count() < 1) throw new Error('Fallblock im Bild nicht erkennbar');
    if (!/Fallblock/.test(await p.locator('.bild .legende').innerText())) throw new Error('Legende fehlt');
  }, /Fälle/, `${TABELLEN}`, 'm12b_faelle.png'],
  ['2 Schieber an bw über die Linienlast 200: Fall wechselt, sigH1 springt', async p => {
    if (await p.locator('.fallmarke').count() < 1) throw new Error('keine Marke des nächsten Fallwechsels');
    const s0 = await wert(p, 'sigH1');
    const regler = p.locator('input[aria-label="bw stufenlos verstellen"]');
    await regler.scrollIntoViewIfNeeded();
    const box = await regler.boundingBox();
    const y = box.y + box.height / 2, x0 = box.x + box.width / 2;
    await p.mouse.move(x0, y); await p.mouse.down();
    for (let i = 1; i <= 8; i++) { await p.mouse.move(x0 + 0.08 * box.width * i / 8, y); await p.waitForTimeout(40); }
    await p.mouse.up(); await ruhig(p);
    if (!(bekannt(p, 'bw') > 0.0358)) throw new Error('bw nicht über den Wechsel: ' + bekannt(p, 'bw'));
    if (await aktiv(p) !== 'bis 100') throw new Error('Fall: ' + await aktiv(p));
    const s1 = await wert(p, 'sigH1');
    // Breiter senkt sigH1 stetig; über den Wechsel steigt fF von 1.67 auf 3.22.
    if (!(s1 > s0)) throw new Error(`sigH1 springt nicht: ${s0} -> ${s1}`);
  }, /bis 100/, TABELLEN],
  ['3 Rechengang von sigH1: fF mit Fall-Hinweis', async p => {
    const t = await p.locator('details.rechengang[open]').first().innerText();
    if (!/gilt im Fall bis 200 von Linienlastfaktor/.test(t)) throw new Error('Hinweis fehlt: ' + t.slice(0, 800));
  }, /Rechengang von sigH1/, `${TABELLEN}&gang=sigH1`],
  ['4 Verlauf sigH1 über bw: Fallwechsel gestrichelt, Kurve unterbrochen, ziehen über den Wechsel', async p => {
    if (await p.locator('.kurve g.fallwechsel').count() < 2) throw new Error('keine Linien an den Fallwechseln');
    if (await p.locator('.verlauf-svg polyline.modell').count() < 3) throw new Error('Kurve nicht unterbrochen');
    // Jede Beschriftung steht an ihrer Linie.
    for (const g of await p.locator('.kurve g.fallwechsel').all()) {
      const linie = await g.locator('line').boundingBox(), text = await g.locator('text').boundingBox();
      const abstand = Math.min(Math.abs(text.x - linie.x), Math.abs(text.x + text.width - linie.x));
      if (abstand > 8) throw new Error(`Beschriftung ${abstand.toFixed(0)} px neben ihrer Linie`);
    }
    const saetze = await p.locator('ul.verlauf-saetze').first().innerText();
    if (!/Fallwechsel bei Faktor 1,02\d* \(bw = [\d,]+\) von „bis 200“ zu „bis 100“; sigH1 springt von \d+ auf \d+/.test(saetze)) throw new Error('Zeile zum Wechsel: ' + saetze);
    if (bilder) await p.locator('.verlauf-bild').first().screenshot({ path: `${bilder}/m12b_verlauf.png` });
    const box = await p.locator('svg.verlauf-svg').boundingBox();
    const ort = await p.locator('circle.ort').boundingBox();
    const von = (ort.x + ort.width / 2 - box.x) / box.width;
    await ziehe(p, von, von + 0.12);
    if (!(bekannt(p, 'bw') > 0.0358)) throw new Error('Arbeitspunkt nicht über den Wechsel: ' + bekannt(p, 'bw'));
    if (await aktiv(p) !== 'bis 100') throw new Error('Fall nach dem Ziehen: ' + await aktiv(p));
  }, /Verlauf von sigH1 über bw/, `${TABELLEN}&verlauf=sigH1:bw&faktoren=0.3:3`, null],
  ['5 Fallsprung: Satz zum Sprung', async p => {
    const t = await antwortText(p);
    if (!/Keine Lösung: in S liegt die Lösung des Falls „(sonst|wenn x < 1)“ im Fall „(sonst|wenn x < 1)“ und umgekehrt\. Die gesuchte Stelle liegt im Sprung\./.test(t)) throw new Error(t);
  }, /liegt im Sprung/, `${klein}/modell/fallsprung?bekannt=s:5&gesucht=x`, null, true],
  ['6 Kennlinie Feder: Segment, Bereich, Verlauf mit Knick und Enden', async p => {
    if (await wert(p, 'F') !== 210) throw new Error('F: ' + await wert(p, 'F'));
    const t = await p.locator('div.faelle').innerText();
    if (!/Feder: zwischen s = 0\.01 und 0\.02/.test(t)) throw new Error('Segmentzeile: ' + t);
    if (!/^Kennlinien$/m.test(await antwortText(p))) throw new Error('Überschrift Kennlinien fehlt');
    if (await p.locator('.kurve g.fallwechsel').count()) throw new Error('Knick als Linie');
    const saetze = await p.locator('ul.verlauf-saetze').first().innerText();
    if ((saetze.match(/am Rand der Kennlinie Feder/g) || []).length !== 2) throw new Error('Endsätze: ' + saetze);
    await p.click('button:text-is("Stützpunkte zeigen")'); await ruhig(p);
    if (await p.locator('table.stuetzpunkte tr').count() !== 3) throw new Error('Stützpunkte');
    await p.goto(`${klein}/modell/feder?bekannt=s:0.03&gesucht=F`); await ruhig(p);
    const f = await antwortText(p);
    if (!/s = 0\.03 liegt außerhalb der Kennlinie Feder, die für s von 0 bis 0\.02 reicht/.test(f)) throw new Error('Satz zum Bereich: ' + f);
    if (await p.locator('tr.fehler, .fehler input, li.fehler, .fehler').count() < 2) throw new Error('Feld nicht markiert');
  }, /außerhalb der Kennlinie/, `${klein}/modell/feder?bekannt=s:0.015&gesucht=F&verlauf=F:s`, null, true],
  ['7 Stufentabelle ohne sonst: Satz mit Hinweis', async p => {
    const t = await antwortText(p);
    if (!/In F trifft kein Fall zu bei .*q = 2\.5.*Der Block hat keinen Fall „sonst“/.test(t)) throw new Error(t);
  }, /kein Fall zu/, `${klein}/modell/stufen?bekannt=q:2.5&gesucht=g`, null, true],
  ['8 Zusatzblock stufen und kennlinie im Feld; fehlerhafte Tabelle zeigt den Lesefehler', async p => {
    await p.fill('textarea.zusatz', 'stufen Erde: g ueber m\n  bis 1: 9.8\n  sonst: 9.81');
    await p.click('button:text-is("Hinzufügen")');
    await p.waitForTimeout(600); await ruhig(p);
    await keinFehler(p);
    if (!abfrage(p).getAll('zusatz').some(z => z.startsWith('stufen Erde'))) throw new Error('zusatz fehlt in der Adresse');
    if (Math.abs(await wert(p, 'sig') - 1962) > 0.5) throw new Error('sig: ' + await wert(p, 'sig'));
    if (!/Erde( Zusatz)?: sonst, g = 9\.81/.test(await p.locator('div.faelle').innerText())) throw new Error('Fall des Zusatzblocks');
    await p.reload(); await ruhig(p);
    if (!/Erde( Zusatz)?: sonst/.test(await antwortText(p))) throw new Error('nach Neuladen');
    await p.click('ul.zusatzbloecke button:text-is("Entfernen")');
    // Eine Kennlinie als Zusatzblock: Segmentzeile im Abschnitt.
    await p.fill('textarea.zusatz', 'kennlinie Erde: g ueber m\n  0: 9.7\n  4: 9.9');
    await p.click('button:text-is("Hinzufügen")');
    await p.waitForTimeout(600); await ruhig(p);
    await keinFehler(p);
    if (Math.abs(await wert(p, 'sig') - 1960) > 0.5) throw new Error('sig mit Kennlinie: ' + await wert(p, 'sig'));
    const seg = await p.locator('div.faelle').innerText();
    if (!/Erde( Zusatz)?: zwischen m = 0 und 4/.test(seg)) throw new Error('Segment des Zusatzblocks: ' + seg);
    await p.click('ul.zusatzbloecke button:text-is("Entfernen")');
    await p.fill('textarea.zusatz', 'stufen Erde: g ueber m\n  bis eins: 9.8');
    await p.click('button:text-is("Hinzufügen")');
    await p.waitForTimeout(600); await ruhig(p);
    const zeile = p.locator('ul.zusatzbloecke li.fehler');
    if (await zeile.count() !== 1) throw new Error('Eintrag nicht markiert');
    if (!(await zeile.locator('.lesefehler').innerText()).length) throw new Error('Lesefehler fehlt am Eintrag');
  }, /Zusatzblock/, `${klein}/modell/kraft?bekannt=m:2&bekannt=A:0.01&gesucht=sig`, null, true],
];

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge, erwartet, adresse, bild, fehlerErlaubt] of FOLGEN) {
    const p = await b.newPage({ viewport: { width: 1400, height: 1000 }, deviceScaleFactor: bild ? 2 : 1 });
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
      if (bild && bilder) await p.locator('div.faelle').first().screenshot({ path: `${bilder}/${bild}` });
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
