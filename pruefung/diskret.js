// Klickfolgen für diskrete Größen (M14 Teil B) gegen einen laufenden Server mit modelle/
// (nicht Teil der CI): Katalog und Auswahl, ganze Zahlen und Listen, Nachbarwahl, Verlauf
// über eine Menge und über eine Auswahl, Blockbild. Keine Panik, keine Konsolenfehler.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   node pruefung/diskret.js http://127.0.0.1:3000 [Ordner für Bilder]
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const bilder = process.argv[3];
const KRAN_VORGABEN = 'bekannt=Q:10000&bekannt=L:22&bekannt=h:1&bekannt=b:0.5'
  + '&bekannt=t_w:0.005757585914120929&bekannt=t_f:0.0058645107948606685&bekannt=R_zul:80000'
  + '&nachweis=Radlast%20zulaessig&gesucht=eta_R&gesucht=K&start=Beispielkran';
const KRAN = (n) => `${basis}/modell/kran_katalog?${KRAN_VORGABEN}&bekannt=n_R:${n}`;
const GETRIEBE = `${basis}/modell/getriebestufe_diskret?bekannt=T:205.0593&bekannt=n:25`
  + '&bekannt=z1:21&bekannt=z2:60&bekannt=m:0.003&bekannt=a:0.125&bekannt=bw:0.035'
  + '&bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=ZE:0.1898&gesucht=sigH1'
  + '&start=AP2_Stufe1';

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
const wahlfeld = (p, a) => p.locator(`select[aria-label="Wahl von ${a}"]`);
const nachbarteil = (p, q) => p.locator('details.nachbarwahl', { has: p.locator('summary', { hasText: q + ':' }) });

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse, Fehler erlaubt]
const FOLGEN = [
  ['1 Katalog: Wahl S355 ändert K, steht in der Adresse, bleibt nach Neuladen', async p => {
    if (await wahlfeld(p, 'Werkstoff').inputValue() !== 'S235') throw new Error('Wahl aus dem Punkt fehlt');
    if (!/sig_y = 235e6/.test(await p.locator('.wahl-zeile').first().innerText())) throw new Error('Katalogwerte fehlen');
    const k0 = await wert(p, 'K');
    await wahlfeld(p, 'Werkstoff').selectOption('S355'); await ruhig(p);
    await keinFehler(p);
    if (!abfrage(p).getAll('wahl').includes('Werkstoff:S355')) throw new Error('wahl fehlt: ' + p.url());
    const k1 = await wert(p, 'K');
    if (!(k1 > k0)) throw new Error(`K ändert sich nicht: ${k0} -> ${k1}`);
    await p.reload(); await ruhig(p);
    if (await wahlfeld(p, 'Werkstoff').inputValue() !== 'S355') throw new Error('Wahl nach Neuladen');
    if (await wert(p, 'K') !== k1) throw new Error('K nach Neuladen');
    if (!/Wahl: Werkstoff: S355/.test(await antwortText(p))) throw new Error('Wahl in den Stützen');
  }, /K = /, KRAN(2)],
  ['2 Nachbarwahl: Werkstoff und n_R, verletzt hervorgehoben, Knopf übernimmt drei Räder', async p => {
    for (const q of ['Werkstoff', 'n_R']) {
      await nachbarteil(p, q).locator('summary').click(); await ruhig(p);
      if (!abfrage(p).getAll('nachbar').includes(q)) throw new Error('nachbar fehlt: ' + q);
    }
    const w = await nachbarteil(p, 'Werkstoff').innerText();
    if (!/S355.*\+14[.,]\d %/s.test(w) || !/S460/.test(w)) throw new Error('Werkstoff: ' + w);
    const n = nachbarteil(p, 'n_R');
    if (!/n_R = 1\b/.test(await n.innerText())) throw new Error('n_R = 1 fehlt');
    if (await n.locator('td.verletzt').count() < 1) throw new Error('verletzt nicht hervorgehoben');
    if (bilder) await p.locator('section.bereich').nth(1).locator('h3', { hasText: 'Was die Nachbarwahl ändert' }).evaluate(e => e.scrollIntoView());
    if (bilder) await p.screenshot({ path: `${bilder}/m14b_nachbarwahl.png` });
    await n.getByRole('button', { name: 'n_R = 3 übernehmen' }).click(); await ruhig(p);
    await keinFehler(p);
    if (!abfrage(p).getAll('bekannt').includes('n_R:3')) throw new Error('n_R nicht übernommen: ' + p.url());
  }, /eta_R = /, KRAN(2)],
  ['3 n_R = 2.5: Meldung mit den Knöpfen 2 und 3', async p => {
    const t = await antwortText(p);
    if (!/n_R = 2\.5 ist kein erlaubter Wert; die nächsten sind 2 und 3/.test(t)) throw new Error('Meldung: ' + t.slice(0, 300));
    await p.getByRole('button', { name: 'n_R = 3' }).click(); await ruhig(p);
    await keinFehler(p);
    if (!abfrage(p).getAll('bekannt').includes('n_R:3')) throw new Error('Knopf: ' + p.url());
  }, /eta_R = /, KRAN('2.5'), true],
  ['4 n_R gesucht: „zwischen 1 und 2“ neben dem Wert', async p => {
    const t = await p.locator('p.ergebnis', { hasText: 'n_R = ' }).innerText();
    if (!/zwischen 1 und 2/.test(t)) throw new Error('zwischen fehlt: ' + t);
  }, /n_R = /, `${basis}/modell/kran_katalog?${KRAN_VORGABEN.replace('gesucht=eta_R', 'gesucht=n_R')}&bekannt=eta_R:0.6`],
  ['5 Diskretes Getriebe: Modul aus der Liste, Q8, Spalte der Stufentabelle, Rechengang für die Wahl', async p => {
    const s0 = await wert(p, 'sigH1');
    const modul = p.locator('select[aria-label="Wert von m"]');
    if (await modul.locator('option').count() !== 11) throw new Error('Normreihe nicht im Auswahlfeld');
    if (await modul.inputValue() !== '0.003') throw new Error('m: ' + await modul.inputValue());
    // Kleinerer Modul braucht einen kleineren Achsabstand.
    await p.locator('input[aria-label="Wert von a"]').fill('0.105');
    await modul.selectOption('0.0025');
    await p.waitForTimeout(600); await ruhig(p);
    await keinFehler(p);
    if (!abfrage(p).getAll('bekannt').includes('m:0.0025')) throw new Error('m fehlt: ' + p.url());
    const s1 = await wert(p, 'sigH1');
    if (s1 === s0) throw new Error('sigH1 unverändert');
    await wahlfeld(p, 'Qualitaet').selectOption('Q8'); await ruhig(p);
    await keinFehler(p);
    if (await wert(p, 'sigH1') === s1) throw new Error('sigH1 nach Q8 unverändert');
    const fall = p.locator('details.fall', { hasText: 'Linienlastfaktor' }).first();
    await fall.locator('summary').click(); await ruhig(p);
    const kopf = await fall.locator('table.stufen th.spalte').innerText();
    if (!/Q8/.test(kopf)) throw new Error('Spalte: ' + kopf);
    if (await fall.locator('table.stufen td.treffer').count() !== 1) throw new Error('Treffer der Stufe fehlt');
    const gang = p.locator('details.rechengang', { hasText: 'Rechengang von sigH1' }).first();
    await gang.locator('summary').click(); await ruhig(p);
    const g = await gang.innerText();
    if (!/gilt für die Wahl Q8 von Qualitaet/.test(g)) throw new Error('Rechengang: ' + g.slice(0, 600));
  }, /sigH1 = /, GETRIEBE],
  ['6 Verlauf eta_R über n_R: 8 Punkte, kippt zwischen 1 und 2, Ziehen rastet', async p => {
    const v = p.locator('div.verlauf').first();
    if (await v.locator('svg circle.stufe').count() !== 8) throw new Error('Punkte: ' + await v.locator('svg circle.stufe').count());
    if (await v.locator('svg rect.tragweite').count()) throw new Error('Tragweitenband');
    const vt = await v.innerText();
    if (!/kippt zwischen 1 und 2; stetig gerechnet bei n_R ≈ \d/.test(vt)) throw new Error('kippt zwischen fehlt: ' + vt.slice(0, 400));
    if (/erste Näherung/.test(vt)) throw new Error('erste Näherung über einer Menge');
    if (/Faktoren um den Ort/.test(vt) || !/Werte von n_R/.test(vt)) throw new Error('Spannenfeld: Werte erwartet');
    if ((await v.locator('table th').allInnerTexts()).includes('Faktor')) throw new Error('Spalte Faktor über einer Menge');
    if (bilder) await v.screenshot({ path: `${bilder}/m14b_verlauf_menge.png` });
    const box = await p.locator('svg.verlauf-svg').boundingBox();
    const y = box.y + box.height / 2;
    const ort = await p.locator('svg.verlauf-svg circle.ort').boundingBox();
    await p.mouse.move(ort.x + ort.width / 2, y); await p.mouse.down();
    for (let i = 1; i <= 10; i++) { await p.mouse.move(ort.x + ort.width / 2 + 9 * i, y); await p.waitForTimeout(40); }
    await p.mouse.up(); await ruhig(p);
    await keinFehler(p);
    const n = abfrage(p).getAll('bekannt').find(b => b.startsWith('n_R:'));
    const x = Number(n.split(':')[1]);
    if (!(Number.isInteger(x) && x > 2)) throw new Error('nicht gerastet: ' + n);
  }, /Verlauf von eta_R über n_R/, `${KRAN(2)}&verlauf=eta_R:n_R`],
  ['7 Verlauf K über Werkstoff: drei Balken, Klick wählt die Zeile', async p => {
    const svg = p.locator('svg.wahlverlauf-svg');
    if (await svg.locator('rect.saeule').count() !== 3) throw new Error('Balken');
    const namen = await svg.locator('g.zeile text').allTextContents();
    if (namen.join(',') !== 'S235,S355,S460') throw new Error('Reihenfolge: ' + namen);
    if (!/S235/.test(await svg.locator('g.zeile.gewaehlt').textContent())) throw new Error('gewählte Zeile');
    await svg.locator('g.zeile', { hasText: 'S460' }).locator('rect').click(); await ruhig(p);
    await keinFehler(p);
    if (!abfrage(p).getAll('wahl').includes('Werkstoff:S460')) throw new Error('Klick: ' + p.url());
    if (!/S460/.test(await p.locator('svg.wahlverlauf-svg g.zeile.gewaehlt').textContent())) throw new Error('nach Klick');
  }, /Verlauf von K über Werkstoff/, `${KRAN(2)}&wahlverlauf=K:Werkstoff`],
  ['8 Blockbild: Katalog als ein Kasten mit gewählter Zeile, Legende', async p => {
    const bild = p.locator('div.bild').first();
    const kasten = bild.locator('svg g.auswahl');
    if (await kasten.count() !== 1) throw new Error('Kasten: ' + await kasten.count());
    if (!/S235.*S355.*S460/s.test(await kasten.textContent())) throw new Error('Zeilen fehlen');
    if (!/S235/.test(await kasten.locator('g.zeile.gewaehlt').textContent())) throw new Error('gewählte Zeile');
    if (!/Katalog/.test(await bild.locator('p.legende').innerText())) throw new Error('Legende');
    // Kanten des Katalogs kreuzen keinen fremden Knoten.
    const kreuzt = await bild.evaluate(e => {
      const box = g => { const b = g.getBBox(); return [b.x, b.y, b.x + b.width, b.y + b.height]; };
      const k = box(e.querySelector('svg g.auswahl'));
      const mitte = [(k[0] + k[2]) / 2, (k[1] + k[3]) / 2];
      const knoten = [...e.querySelectorAll('svg g.groesse, svg g.block')].map(box);
      const drin = (b, x, y) => x > b[0] + 1 && x < b[2] - 1 && y > b[1] + 1 && y < b[3] - 1;
      const treffer = [];
      for (const l of e.querySelectorAll('svg line.kante')) {
        const [x1, y1, x2, y2] = ['x1', 'y1', 'x2', 'y2'].map(a => +l.getAttribute(a));
        const ende = Math.hypot(x1 - mitte[0], y1 - mitte[1]) < 1 ? [x2, y2] : Math.hypot(x2 - mitte[0], y2 - mitte[1]) < 1 ? [x1, y1] : null;
        if (!ende) continue;
        for (const b of knoten) {
          if (drin(b, ende[0], ende[1])) continue;
          for (let t = 0.02; t < 1; t += 0.02) {
            const x = mitte[0] + t * (ende[0] - mitte[0]), y = mitte[1] + t * (ende[1] - mitte[1]);
            if (drin(b, x, y) && !drin(k, x, y)) { treffer.push(b.join(',')); break; }
          }
        }
      }
      return treffer;
    });
    if (kreuzt.length) throw new Error('Kante des Katalogs kreuzt: ' + kreuzt.join(' | '));
    if (bilder) await bild.screenshot({ path: `${bilder}/m14b_blockbild.png` });
  }, /K = /, KRAN(2)],
  ['9 Verlauf über n_R: Spanne als Werte von 1 bis 4', async p => {
    await p.fill('input[aria-label="Werte von"]', '1');
    await p.fill('input[aria-label="Werte bis"]', '4');
    await p.click('button:has-text("Spanne setzen")'); await ruhig(p);
    await keinFehler(p);
    if (abfrage(p).get('faktoren') !== '0.5:2') throw new Error('Spanne: ' + p.url());
    const n = await p.locator('div.verlauf svg circle.stufe').count();
    if (n !== 4) throw new Error('Punkte 1 bis 4: ' + n);
  }, /Verlauf von eta_R über n_R/, `${KRAN(2)}&verlauf=eta_R:n_R`],
  ['10 Unbekannte Zeile S999: die vorhandenen Zeilen als Knöpfe', async p => {
    const z = p.locator('.wahl-zeile p.naechste');
    if (!/Die Zeile „S999“ gibt es in Werkstoff nicht/.test(await z.innerText())) throw new Error('Satz: ' + await z.innerText());
    if ((await z.locator('button').allInnerTexts()).join(',') !== 'S235,S355,S460') throw new Error('Knöpfe');
    await z.getByRole('button', { name: 'S355' }).click(); await ruhig(p);
    await keinFehler(p);
    if (!abfrage(p).getAll('wahl').includes('Werkstoff:S355')) throw new Error('Knopf: ' + p.url());
  }, /K = /, `${KRAN(2)}&wahl=Werkstoff:S999`, true],
];

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge, erwartet, adresse, fehlerErlaubt] of FOLGEN) {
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
