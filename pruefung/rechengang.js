// Klickfolgen für den Rechengang (M11 Teil B) gegen zwei laufende Server (nicht Teil der
// CI): einer mit modelle/, einer mit pruefung/modelle/. Kein Seitenfehler, keine
// Konsolenfehler, keine Fehlermeldung im Antwortbereich.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   wirknetz-server --adresse 127.0.0.1:3001 --modelle pruefung/modelle &
//   node pruefung/rechengang.js http://127.0.0.1:3000 http://127.0.0.1:3001 [Ordner für Bilder]
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const klein = process.argv[3] || 'http://127.0.0.1:3001';
const bilder = process.argv[4];
const AP2 = 'bekannt=T:205.0593&bekannt=n:25&bekannt=z1:21&bekannt=z2:60&bekannt=m:0.003'
  + '&bekannt=bw:0.035&bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=KHb:1.7'
  + '&bekannt=fK:290.58&bekannt=ZE:0.1898&bekannt=sigHzul:1200&bekannt=x_max:1.5&start=AP2_Stufe1';
const VORWAERTS = `${basis}/modell/getriebestufe_gerade?${AP2}&bekannt=a:0.125&gesucht=sigH1`;
const RUECKWAERTS = `${basis}/modell/getriebestufe_gerade?${AP2}&bekannt=xs:0.5&gesucht=a&gang=a`;
const KETTE = `${basis}/modell/getriebe_kette?bekannt=s1.T:205.0593&bekannt=s1.n:25`
  + '&bekannt=s1.z1:21&bekannt=s1.z2:60&bekannt=s1.m:0.003&bekannt=s1.a:0.125&bekannt=s1.bw:0.035'
  + '&bekannt=s1.KHb:1.7&bekannt=s1.fK:290.58&bekannt=alpha:0.3490658503988659&bekannt=KA:1.1'
  + '&bekannt=ZE:0.1898&bekannt=sigHzul:1200&bekannt=x_max:1.5&bekannt=s2.T:585.9&bekannt=s2.z1:21'
  + '&bekannt=s2.z2:60&bekannt=s2.m:0.004&bekannt=s2.a:0.165&bekannt=s2.bw:0.045&bekannt=s2.KHb:1.7'
  + '&bekannt=s2.fK:290.58&gesucht=s2.sigH1&start=AP2_Stufe1&gang=s2.sigH1';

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
const gangText = p => p.locator('details.rechengang[open]').first().innerText();
const kopie = p => p.locator('details.rechengang[open] pre.gang-text').first().textContent();
const abfrage = p => new URL(p.url()).searchParams;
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
const zeilen = p => p.locator('details.rechengang[open] table.gang tbody tr').count();

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse, Bild]
const FOLGEN = [
  ['1 Vorwärts: aufklappen, 20 Schritte, bleibt nach Neuladen offen', async p => {
    if (await p.locator('details.rechengang[open]').count()) throw new Error('schon offen');
    await p.click('details.rechengang > summary'); await ruhig(p);
    if (!abfrage(p).getAll('gang').includes('sigH1')) throw new Error('gang fehlt: ' + p.url());
    const n = await zeilen(p);
    if (n !== 20) throw new Error(`${n} Schritte statt 20`);
    const t = await kopie(p);
    if (!t.includes('atw = acos(m*(z1 + z2)*cos(alpha)/(2*a))')) throw new Error('atw fehlt: ' + t.slice(0, 300));
    if (!/zu groß/.test(t)) throw new Error('„zu groß“ fehlt');
    if (!/^sigH1 ≈ [\d.]+ MPa · \(/m.test(t)) throw new Error('Näherung fehlt');
    if (t.split('\n').length !== 22) throw new Error('nicht eine Zeile je Schritt: ' + t.split('\n').length);
    if (await p.locator('details.rechengang[open] .berechnet').count() < 5) throw new Error('berechnete Größen nicht abgesetzt');
    if (!/und \d+ weitere/.test(await gangText(p))) throw new Error('„und n weitere“ fehlt');
    await p.reload(); await ruhig(p);
    if (await zeilen(p) !== 20) throw new Error('nach Neuladen zu');
    // Zuklappen nimmt gang aus der Adresse.
    await p.click('details.rechengang > summary'); await ruhig(p);
    if (abfrage(p).getAll('gang').length) throw new Error('gang nach Zuklappen: ' + p.url());
    await p.click('details.rechengang > summary'); await ruhig(p);
  }, /Rechengang von sigH1/, VORWAERTS, 'm11b_rechengang.png'],
  ['2 Rückwärts: atw numerisch, a als Formel, nicht geschlossen', async p => {
    const t = await gangText(p);
    if (!/numerisch aus Block Verschiebungssumme, weil atw dort zweimal vorkommt/.test(t)) throw new Error('Satz zu atw fehlt: ' + t.slice(0, 500));
    if (!/^a = .*atw/m.test(await kopie(p))) throw new Error('a nicht als Formel');
    if (!/nicht geschlossen, atw wird numerisch gelöst/.test(t)) throw new Error('„nicht geschlossen“ fehlt');
  }, /Rechengang von a/, RUECKWAERTS],
  ['3 Kleines Modell: sig = m*g/A', async p => {
    const t = await gangText(p);
    if (!/Eingesetzt: sig = m\*g\/A/.test(t)) throw new Error('eingesetzt fehlt: ' + t);
    if (!/sig ≈ 1962 Pa · \(m\/2\)\^1/.test(t)) throw new Error('Näherung: ' + t);
  }, /Rechengang von sig/, `${klein}/modell/kraft?bekannt=m:2&bekannt=g:9.81&bekannt=A:0.01&gesucht=sig&gang=sig`],
  ['4 Wurzel auf dem Ast: x = -sqrt(y + 4)', async p => {
    const t = await gangText(p);
    if (!/= -sqrt\(y \+ 4\)/.test(t)) throw new Error('Formel fehlt: ' + t);
    if (!/gilt auf dem Ast dieses Arbeitspunkts/.test(t)) throw new Error('Ast fehlt');
    if (!/x ≈ -3 − 0\.1667·\(y − 5\)/.test(await kopie(p))) throw new Error('Näherung mit Vorzeichen: ' + await kopie(p));
  }, /Rechengang von x/, `${klein}/modell/wurzel?bekannt=y:5&gesucht=x&gang=x`],
  ['5 Kette: Pfade grau, Schritte aus beiden Teilen', async p => {
    if (await p.locator('details.rechengang[open] table.gang .pfad').count() < 3) throw new Error('keine Pfade');
    const t = await kopie(p);
    if (!/^s1\./m.test(t) || !/^s2\./m.test(t)) throw new Error('nicht beide Teile: ' + t.slice(0, 600));
  }, /Rechengang von s2\.sigH1/, KETTE],
  ['6 Schieber an a bei offenem Rechengang', async p => {
    const vorher = await kopie(p);
    const regler = p.locator('input[aria-label="a stufenlos verstellen"]');
    await regler.scrollIntoViewIfNeeded();
    const box = await regler.boundingBox();
    const y = box.y + box.height / 2;
    await p.mouse.move(box.x + box.width / 2, y); await p.mouse.down();
    for (let i = 1; i <= 8; i++) { await p.mouse.move(box.x + box.width * (0.5 + 0.05 * i / 8), y); await p.waitForTimeout(40); }
    await p.mouse.up(); await ruhig(p);
    if (abfrage(p).getAll('bekannt').includes('a:0.125')) throw new Error('a nicht verstellt');
    if (!abfrage(p).getAll('gang').includes('sigH1')) throw new Error('gang beim Erkunden verloren: ' + p.url());
    const nachher = await kopie(p);
    if (nachher === vorher) throw new Error('Rechengang nicht nachgeführt');
    if (await zeilen(p) !== 20) throw new Error('Rechengang zu');
  }, /Rechengang von sigH1/, `${VORWAERTS}&gang=sigH1`],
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
      await keinFehler(p);
      const text = await antwortText(p);
      if (!erwartet.test(text)) probleme.push('erwartet ' + erwartet + ', steht: ' + text.slice(0, 300).replace(/\n/g, ' | '));
      if (/Panik|panicked/.test(text)) probleme.push('Panik');
      if (bild && bilder) await p.locator('details.rechengang[open]').first().screenshot({ path: `${bilder}/${bild}` });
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
