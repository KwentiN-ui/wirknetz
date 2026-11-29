// Klickfolgen im Browser gegen einen laufenden Server (nicht Teil der CI).
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   node pruefung/folgen.js http://127.0.0.1:3000
//
// Jede Folge startet auf einer frischen Seite, klickt wie ein Mensch und verlangt am Ende:
// keine Panik, keinen Seitenfehler, eine Antwort ohne Fehlermeldung.
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const MODELL = 'messgeraet_nachweise';

async function groesse(p, name) {
  const suche = p.locator('input[type=search]').nth(0);
  await suche.fill(name);
  const knopf = p.locator('ul.treffer button', { hasText: new RegExp(`^${name} \\[`) }).first();
  await knopf.click();
}
async function punkt(p) { await p.click('text=Punkt übernehmen: Bezug'); }
async function nachweis(p, name = 'Spannungsnachweis') {
  await p.locator('input[type=search]').nth(1).fill(name.slice(0, 5));
  await p.locator('ul.treffer button', { hasText: name }).first().click();
}
async function fragen(p) {
  await p.click('button.fragen');
  await p.waitForFunction(() => /Ergebnis|Reichweite|Fehler/.test(document.querySelectorAll('section.bereich')[1]?.innerText || ''));
  await p.waitForTimeout(400);
}
async function rolle(p, name, wahl) {
  await p.selectOption(`select[aria-label="Rolle von ${name}"]`, wahl);
}
async function entferne(p, name) {
  await p.locator('tr', { has: p.locator('td.name', { hasText: new RegExp(`^${name}$`) }) })
    .locator('button', { hasText: 'Entfernen' }).click();
}

const FOLGEN = {
  'Punkt, eps, N, Fragen': async p => { await punkt(p); await groesse(p, 'eps'); await groesse(p, 'N'); await fragen(p); },
  'Punkt, eps, Nachweis, Fragen, N, Fragen': async p => {
    await punkt(p); await groesse(p, 'eps'); await nachweis(p); await fragen(p); await groesse(p, 'N'); await fragen(p);
  },
  'eps, N, m, Punkt, Fragen': async p => { await groesse(p, 'eps'); await groesse(p, 'N'); await groesse(p, 'm'); await punkt(p); await fragen(p); },
  'Punkt, Nachweis, Fragen (nur Nachweis)': async p => { await punkt(p); await nachweis(p); await fragen(p); },
  'N, eps, Punkt, Fragen, m, Fragen, Fragen': async p => {
    await groesse(p, 'N'); await groesse(p, 'eps'); await punkt(p); await fragen(p); await groesse(p, 'm'); await fragen(p); await fragen(p);
  },
  'Punkt, eps, N, eps entfernen, m, Fragen': async p => {
    await punkt(p); await groesse(p, 'eps'); await groesse(p, 'N'); await entferne(p, 'eps'); await groesse(p, 'm'); await fragen(p);
  },
  'Punkt, eps, N, Fragen, N auf frei, eps, Fragen': async p => {
    await punkt(p); await groesse(p, 'eps'); await groesse(p, 'N'); await fragen(p); await rolle(p, 'N', 'frei'); await groesse(p, 'm'); await fragen(p);
  },
  'Punkt, eps, Fragen, Zurück, N, Fragen': async p => {
    await punkt(p); await groesse(p, 'eps'); await fragen(p); await p.goBack(); await p.waitForTimeout(600); await groesse(p, 'N'); await fragen(p);
  },
};

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge] of Object.entries(FOLGEN)) {
    const p = await b.newPage();
    const probleme = [];
    p.on('pageerror', e => probleme.push('Seitenfehler: ' + e.message));
    p.on('console', m => { if (m.type() === 'error') probleme.push('Konsole: ' + m.text().split('\n').slice(0, 2).join(' ')); });
    p.setDefaultTimeout(8000);
    try {
      await p.goto(`${basis}/modell/${MODELL}`);
      await p.waitForLoadState('networkidle');
      await folge(p);
      const antwort = await p.locator('section.bereich').nth(1).innerText();
      if (await p.locator('section.bereich').nth(1).locator('.meldung.fehler').count() > 0) {
        probleme.push('Fehlermeldung in der Antwort: ' + antwort.slice(0, 200));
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
