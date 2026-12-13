// Klickfolge "Scheibe 6, Teil A" gegen einen Server auf einem Ordner, in den das Skript
// ein Modell schreibt (schraube6.wn). Kein Seitenfehler, keine Konsolenfehler.
//
//   ordner=$(mktemp -d) && node pruefung/scheibe6.js - "$ordner" - anlegen
//   wirknetz-server --adresse 127.0.0.1:3016 --modelle "$ordner" &
//   node pruefung/scheibe6.js http://127.0.0.1:3016 "$ordner" [Ordner für Bilder]
//
// A1: In Fragen trägt der Nachweis im Bild einen Auslastungsbalken (dieselbe Zahl wie im
// Werkzeug Nachweise); Klick wählt ihn auch in der Auswahl. A2: Klick auf einen Spaltenkopf
// der Katalogtabelle sortiert nur die Anzeige (auch nach Ergebnisspalten), gemerkt nach
// dem Neuladen; der dritte Klick stellt die Reihenfolge des Texts wieder her.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3016';
const ordner = process.argv[3];
const bilder = process.argv[4] === '-' ? undefined : process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/scheibe6.js <basis> <ordner>');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `s6_${name}.png`) }) : null;

const SCHRAUBE = `# Schraube unter Zugkraft: Gewinde aus einem Katalog.
quantity F      [N]     demand "Betriebskraft"
quantity d      [mm]    "Nenndurchmesser"
quantity A_s    [mm^2]  "Spannungsquerschnitt"
quantity R_p    [MPa]   "Dehngrenze"
quantity sig    [MPa]   "Zugspannung"

block Spannung: sig = F/A_s
block Fliessen: sig <= R_p

catalog Gewinde: d, A_s
  M10: 10, 58.0
  M6: 6, 20.1
  M12: 12, 84.3
  M8: 8, 36.6

point Entwurf: Gewinde = M10, F = 20000[N], R_p = 640[MPa]
`;
if (process.argv[5] === 'anlegen') {
  fs.writeFileSync(path.join(ordner, 'schraube6.wn'), SCHRAUBE);
  fs.copyFileSync(path.join(__dirname, '..', 'modelle', 'messgeraet_nachweise.wn'), path.join(ordner, 'messgeraet_nachweise.wn'));
  process.exit(0);
}

let schritt = '';
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}`); };

(async () => {
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  const fehler = [];
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });
  const frage = 'bekannt=F:20000&bekannt=R_p:640&gesucht=sig&nachweis=Fliessen&wahl=Gewinde:M10';

  schritt = 'A1 Auslastung am Nachweis im Bild';
  await p.goto(`${basis}/modell/schraube6?${frage}&ansicht=ebene&werkzeug=nachweise`, { waitUntil: 'networkidle' });
  const balken = p.locator('[data-feld=mitte] g.knoten.nachweis .auslastung-balken');
  await balken.first().waitFor({ timeout: 15000 });
  // sig = 20000/58 = 344,8; Auslastung 344,8/640 = 53,9 %.
  const a = Number(await balken.first().getAttribute('data-auslastung'));
  pruefe(Math.abs(a - 20000 / 58 / 640) < 1e-3, `Auslastung ${a}`);
  const wert = await p.locator('[data-feld=mitte] g.knoten.nachweis text.wert').first().textContent();
  pruefe(/erfüllt · 53,9/.test(wert), `Wert am Knoten: ${wert}`);
  // D1: Der Nachweis liegt im Ausschnitt.
  const imFeld = await p.evaluate(() => {
    const f = document.querySelector('[data-feld=mitte] .ebene-feld').getBoundingClientRect();
    const k = document.querySelector('[data-feld=mitte] g.knoten.nachweis').getBoundingClientRect();
    return k.left >= f.left && k.right <= f.right && k.top >= f.top && k.bottom <= f.bottom;
  });
  pruefe(imFeld, 'Nachweis außerhalb des Ausschnitts');
  await bild(p, '01_balken');
  await p.locator('[data-feld=mitte] g.knoten.nachweis').first().click();
  await p.waitForURL(/auswahl=n%3AFliessen|auswahl=n:Fliessen/, { timeout: 8000 });
  await p.locator('.nachweis-zeile.gewaehlt').first().waitFor({ timeout: 8000 });

  schritt = 'A2 Katalog sortieren';
  await p.goto(`${basis}/modell/schraube6?${frage}&ansicht=punkte`, { waitUntil: 'networkidle' });
  const gewinde = p.locator('[data-gitter-katalog="Gewinde"]');
  await gewinde.locator('td.katalog-ergebnis').first().waitFor({ timeout: 15000 });
  await p.waitForFunction(() => !document.querySelector('.katalog-rechnet.sichtbar'), null, { timeout: 15000 });
  const folge = () => gewinde.locator('tbody tr[data-katalog-zeile]').evaluateAll(z => z.map(e => e.dataset.katalogZeile).join(','));
  pruefe(await folge() === 'M10,M6,M12,M8', `Text: ${await folge()}`);
  // Auf die Beschreibung klicken: in der Mitte eines schmalen Kopfs kann der Knopf × liegen.
  const kopf = t => gewinde.locator('thead th.sortierbar', { hasText: t }).first();
  const klick = t => kopf(t).locator('.gitter-beschreibung').count().then(n => n ? kopf(t).locator('.gitter-beschreibung').click() : kopf(t).click());
  await klick('Zeile');
  pruefe(await folge() === 'M6,M8,M10,M12', `Name auf: ${await folge()}`);
  // Nach der Ergebnisspalte Zugspannung, absteigend: die dünnste Schraube oben.
  await klick('Zugspannung');
  await klick('Zugspannung');
  pruefe(await folge() === 'M6,M8,M10,M12', `sig ab: ${await folge()}`);
  pruefe((await kopf('Zugspannung').innerText()).includes('▼'), 'Zeichen ▼');
  await klick('Spannungsquerschnitt');
  pruefe(await folge() === 'M6,M8,M10,M12', `A_s auf: ${await folge()}`);
  await klick('Spannungsquerschnitt');
  pruefe(await folge() === 'M12,M10,M8,M6', `A_s ab: ${await folge()}`);
  await bild(p, '02_sortiert');
  schritt = 'A2 gemerkt nach dem Neuladen';
  await p.reload({ waitUntil: 'networkidle' });
  await p.waitForFunction(() => [...document.querySelectorAll('[data-gitter-katalog="Gewinde"] tbody tr[data-katalog-zeile]')].map(e => e.dataset.katalogZeile).join(',') === 'M12,M10,M8,M6', null, { timeout: 8000 })
    .catch(async () => pruefe(false, `nach Neuladen: ${await folge()}`));
  await klick('Spannungsquerschnitt');
  pruefe(await folge() === 'M10,M6,M12,M8', `zurück zum Text: ${await folge()}`);
  const text = fs.readFileSync(path.join(ordner, 'schraube6.wn'), 'utf8');
  pruefe(text === SCHRAUBE, 'Text unverändert');
  schritt = 'D4 sortiert, dann + darunter: Namensfeld hat den Fokus';
  await p.goto(`${basis}/datei/schraube6.wn?ansicht=punkte`, { waitUntil: 'networkidle' });
  await klick('Spannungsquerschnitt');
  await klick('Spannungsquerschnitt');
  pruefe(await folge() === 'M12,M10,M8,M6', `ab: ${await folge()}`);
  await gewinde.locator('tr[data-katalog-zeile="M8"] [data-katalog-knopf="zeile-darunter"]').click();
  await gewinde.locator('[data-katalog-umbenennen]').waitFor({ timeout: 8000 });
  await p.waitForFunction(() => document.activeElement?.matches('[data-katalog-umbenennen]'), null, { timeout: 4000 })
    .catch(() => pruefe(false, 'Fokus nicht im Namensfeld'));
  await p.keyboard.type('M9');
  await p.keyboard.press('Enter');
  await gewinde.locator('tr[data-katalog-zeile="M9"]').waitFor({ timeout: 8000 });
  pruefe(fs.readFileSync(path.join(ordner, 'schraube6.wn'), 'utf8').includes('M9: 8, 36.6'), 'neue Zeile M9 im Text');
  // Die neue Zeile steht in der Sortierung an ihrem Platz.
  pruefe(await folge() === 'M12,M10,M9,M8,M6' || await folge() === 'M12,M10,M8,M9,M6', `nach M9: ${await folge()}`);

  schritt = 'B Band im Kopf und Nachweis hält nur am Wert (Messgerät, Frage Toleranz)';
  const tol = 'bekannt=S:56e3&bekannt=L:0.2&bekannt=c:0.01&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&bekannt=sig_zul:250e6&gesucht=eps&nachweis=Spannungsnachweis&start=Bezug&werkzeug=nachweise';
  await p.goto(`${basis}/modell/messgeraet_nachweise?${tol}`, { waitUntil: 'networkidle' });
  const band = p.locator('.kopf-band').first();
  await band.waitFor({ timeout: 20000 });
  await p.waitForFunction(() => !document.querySelector('.kopf-band.veraltet'), null, { timeout: 20000 });
  // eps = sig/E bei fast fester Spannung: größter Wert am kleinsten E (200e9).
  const von = Number(await band.getAttribute('data-band-von'));
  const bis = Number(await band.getAttribute('data-band-bis'));
  pruefe(von < bis && Math.abs(bis / von - 215 / 200) < 0.01, `Band ${von}..${bis}`);
  pruefe(/streut 0,001094 bis 0,001171/.test(await band.innerText()), `Text: ${await band.innerText()}`);
  const satz = p.locator('.nachweis-zeile [data-bandzustand="nur-am-wert"]');
  await satz.waitFor({ timeout: 8000 });
  const st = await satz.innerText();
  // Am Wert 94 %; an E = 215e9, sig_zul = 230e6: 235,2 MPa / 230 MPa = 102 %.
  pruefe(/Elastizitätsmodul des Rückens bei 215 GPa/.test(st) && /230 MPa/.test(st) && /102 %/.test(st), st);
  pruefe((await p.locator('.nachweis-zeile [data-nachweis-bis]').first().innerText()).includes('bis 102'), 'bis 102 % neben der Zahl');
  await bild(p, '03_band');
  await satz.locator('[data-zur-stelle]').click();
  await p.waitForURL(/E%3A215000000000|E:215000000000/, { timeout: 8000 });
  await p.locator('[data-an-stelle]').waitFor({ timeout: 8000 });
  await p.goBack();
  await p.waitForURL(/E%3A210e9|E:210e9/, { timeout: 8000 });

  schritt = 'B Nachweis im Bild orange mit Band (U1)';
  await p.goto(`${basis}/modell/messgeraet_nachweise?${tol}&ansicht=ebene`, { waitUntil: 'networkidle' });
  await p.locator('[data-feld=mitte] g.knoten.nachweis.nur-am-wert').first().waitFor({ timeout: 20000 });
  pruefe((await p.locator('[data-feld=mitte] g.knoten.nachweis text.wert').first().textContent()).includes('bis 102'), 'Wert am Knoten mit bis');
  pruefe(await p.locator('[data-feld=mitte] g.knoten.nachweis g.auslastung-band rect.band').count() === 1, 'Band am Balken');
  await bild(p, '04_bild_orange');

  schritt = 'B Anteil an der Unschärfe im Einfluss';
  await p.goto(`${basis}/modell/messgeraet_nachweise?${tol.replace('werkzeug=nachweise', 'werkzeug=einfluss')}`, { waitUntil: 'networkidle' });
  await p.locator('[data-anteil-kopf]').waitFor({ timeout: 20000 });
  const anteilE = Number(await p.locator('tr', { has: p.locator('.eingang', { hasText: 'Elastizitätsmodul' }) }).locator('td.anteil').getAttribute('data-anteil'));
  // eps hängt nur am E-Modul: sein Anteil ist das ganze Band.
  pruefe(Math.abs(anteilE - 1) < 0.02, `Anteil E ${anteilE}`);
  await bild(p, '05_anteil');

  schritt = 'B Schlauch im Verlauf';
  await p.goto(`${basis}/modell/messgeraet_nachweise?${tol}&verlauf=eps:S`, { waitUntil: 'networkidle' });
  const schalter = p.locator('[data-schlauch]');
  await schalter.waitFor({ timeout: 20000 });
  await schalter.click();
  await p.waitForURL(/schlauch=1/, { timeout: 8000 });
  await p.locator('polygon.schlauch:not(.veraltet)').first().waitFor({ timeout: 30000 });
  const n = Number(await p.locator('polygon.schlauch').first().getAttribute('data-schlauch-punkte'));
  pruefe(n >= 5, `Schlauch mit ${n} Stellen`);
  await bild(p, '06_schlauch');
  await schalter.click();
  await p.waitForFunction(() => !location.search.includes('schlauch=1') && !document.querySelector('polygon.schlauch'), null, { timeout: 8000 });

  pruefe(fehler.length === 0, `Fehler: ${fehler.join(' | ')}`);
  await browser.close();
  console.log('scheibe6.js: alles grün');
})().catch(e => { console.error(`${schritt}: ${e.message}`); process.exit(1); });
