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
groesse F      [N]     abzudecken "Betriebskraft"
groesse d      [mm]    "Nenndurchmesser"
groesse A_s    [mm^2]  "Spannungsquerschnitt"
groesse R_p    [MPa]   "Dehngrenze"
groesse sig    [MPa]   "Zugspannung"

block Spannung: sig = F/A_s
block Fliessen: sig <= R_p

katalog Gewinde: d, A_s
  M10: 10, 58.0
  M6: 6, 20.1
  M12: 12, 84.3
  M8: 8, 36.6

punkt Entwurf: Gewinde = M10, F = 20000, R_p = 640
`;
if (process.argv[5] === 'anlegen') {
  fs.writeFileSync(path.join(ordner, 'schraube6.wn'), SCHRAUBE);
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
  pruefe(/hält · 53,9/.test(wert), `Wert am Knoten: ${wert}`);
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

  pruefe(fehler.length === 0, `Fehler: ${fehler.join(' | ')}`);
  await browser.close();
  console.log('scheibe6.js: alles grün');
})().catch(e => { console.error(e.message); process.exit(1); });
