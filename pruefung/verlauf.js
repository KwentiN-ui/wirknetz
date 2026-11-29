// Klickfolgen zum Verlauf auf der Arbeitsseite gegen einen laufenden Server (nicht Teil
// der CI).
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   node pruefung/verlauf.js http://127.0.0.1:3000
//
// Jede Folge startet auf Frage A von messgeraet_nachweise und verlangt: keine Panik, kein
// Seitenfehler, am Ende den erwarteten Text im Antwortbereich und die erwartete Adresse.
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const FRAGE_A = `${basis}/modell/messgeraet_nachweise?bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01`
  + '&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&bekannt=rho:7850'
  + '&bekannt=sig_zul:250e6&bekannt=b_min:0.030&gesucht=eps&gesucht=N'
  + '&nachweis=Spannungsnachweis&start=Bezug';

const antwortText = p => p.locator('section.bereich').nth(1).innerText();
async function ruhig(p) {
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => !/Rechne/.test(document.querySelectorAll('section.bereich')[1]?.innerText || ''));
  await p.waitForTimeout(200);
}
// Zeile "über x" unter der Tabelle der gesuchten Größe wählen.
async function zeile(p, gesucht, ueber) {
  const tabelle = p.locator(`p.ergebnis:text-matches("^${gesucht} = ") + table`);
  await tabelle.locator(`td.name a:text-is("${ueber}")`).click();
  await ruhig(p);
}
function adresse(p, soll) {
  const ist = new URL(p.url()).searchParams.get('verlauf');
  if (ist !== soll) throw new Error(`verlauf=${ist} statt ${soll}`);
}
async function bild(p, gesucht, ueber) {
  const t = await antwortText(p);
  if (!new RegExp(`Verlauf von ${gesucht} über ${ueber}`).test(t)) throw new Error(`Verlauf ${gesucht} über ${ueber} fehlt`);
  if (await p.locator('.verlauf-bild svg polyline.modell').count() !== 1) throw new Error('genau ein Bild erwartet');
}

// [Name, Folge, erwarteter Text im Antwortbereich]
const FOLGEN = [
  ['eps über S wählen', async p => {
    await zeile(p, 'eps', 'S'); adresse(p, 'eps:S'); await bild(p, 'eps', 'S');
  }, /Spannungsnachweis: Auslastung 1 bei Faktor 1\.19\d/],
  ['… andere Zeile: eps über h', async p => {
    await zeile(p, 'eps', 'S'); await zeile(p, 'eps', 'h'); adresse(p, 'eps:h'); await bild(p, 'eps', 'h');
  }, /Spannungsnachweis: Auslastung 1 bei Faktor 0\.\d+/],
  ['… andere Gesuchte: N über S', async p => {
    await zeile(p, 'eps', 'S'); await zeile(p, 'N', 'S'); adresse(p, 'N:S'); await bild(p, 'N', 'S');
  }, /Verlauf von N über S/],
  ['Frage ändern: Nachweis entfernen und fragen', async p => {
    await zeile(p, 'eps', 'S');
    await p.click('button:has-text("Entfernen") >> nth=-1');
    await p.click('button.fragen'); await ruhig(p);
    if (await p.locator('.verlauf-bild').count() !== 0) throw new Error('Bild nach geänderter Frage');
  }, /eps = /],
  ['Zurück und vor', async p => {
    await zeile(p, 'eps', 'S'); await zeile(p, 'eps', 'h');
    await p.goBack(); await ruhig(p); adresse(p, 'eps:S'); await bild(p, 'eps', 'S');
    await p.goBack(); await ruhig(p); adresse(p, null);
    if (await p.locator('.verlauf-bild').count() !== 0) throw new Error('Bild ohne Wahl');
    await p.goForward(); await ruhig(p); adresse(p, 'eps:S');
  }, /Verlauf von eps über S/],
  ['Schließen', async p => {
    await zeile(p, 'eps', 'S'); await p.click('.verlauf-kopf a:text-is("schließen")'); await ruhig(p);
    adresse(p, null);
    if (await p.locator('.verlauf').count() !== 0) throw new Error('Verlauf nicht geschlossen');
  }, /1 % mehr S gibt/],
  ['Ohne Einfluss: Fehler statt Bild, dann andere Zeile', async p => {
    await p.goto(`${FRAGE_A}&verlauf=eps:rho`); await ruhig(p);
    if (await p.locator('.verlauf .meldung.fehler').count() !== 1) throw new Error('Fehlermeldung fehlt');
    await zeile(p, 'eps', 'S'); await bild(p, 'eps', 'S');
  }, /Verlauf von eps über S/],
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
      await p.goto(FRAGE_A);
      await ruhig(p);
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
