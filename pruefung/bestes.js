// Klickfolgen zur Frageart „Bestes“ (M15 Teil B) gegen zwei laufende Server (nicht Teil der
// CI): einer mit modelle/, einer mit pruefung/modelle/. Ziel und Haken „frei“, Vorschlag,
// Neuladen, Übernehmen, Lastfälle, Zusatzgröße, kein zulässiger Entwurf, Tabellenmodell,
// Fehler an der Eingabe, Verlauf am neuen Ort. Keine Panik, keine Konsolenfehler.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   wirknetz-server --adresse 127.0.0.1:3001 --modelle pruefung/modelle &
//   node pruefung/bestes.js http://127.0.0.1:3000 http://127.0.0.1:3001 [Ordner für Bilder]
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const pruefung = process.argv[3] || 'http://127.0.0.1:3001';
const bilder = process.argv[4];

const q = paare => paare.map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
const bekannt = werte => werte.map(([g, w]) => ['bekannt', `${g}:${w}`]);
const KRAN = `${basis}/modell/kran_zahlen?` + q([
  ...bekannt([['Q', 10000], ['L', 22], ['HK', 1], ['v_h', 0.13], ['R_zul', 80000], ['sig_y', '235e6'],
    ['h', 1.2], ['b', 0.5], ['a', 2], ['t_w', 0.0075], ['t_f', 0.008], ['n_R', 2]]),
  ['gesucht', 'm_ges'],
  ...['Nachweis Spannung', 'Nachweis Durchbiegung', 'Nachweis Beulen', 'Nachweis Radlast'].map(n => ['nachweis', n]),
  ['start', 'Beispielkran'],
]);
const KRAN_SUCHE = KRAN + '&' + q([['ziel', 'm_ges:kleinstes'], ...['h', 'b', 't_w', 't_f'].map(g => ['variiert', g]), ['suche', '1']]);
const GETRIEBE_WERTE = [['T', 205.0593], ['n', 25], ['z1', 21], ['z2', 60], ['m', 0.003], ['a', 0.125],
  ['bw', 0.035], ['alpha', 0.3490658503988659], ['KA', 1.1], ['KHb', 1.7], ['fK', 290.58], ['ZE', 0.1898],
  ['sigHzul', 1200], ['x_max', 1.5]];
const GETRIEBE = `${pruefung}/modell/getriebe_bereiche?` + q([
  ...bekannt(GETRIEBE_WERTE), ['nachweis', 'Flanke Ritzel'], ['start', 'AP2_Stufe1'],
]);
const GETRIEBE_OHNE = `${basis}/modell/getriebestufe_gerade?` + q([
  ...bekannt(GETRIEBE_WERTE), ['gesucht', 'sigH1'], ['start', 'AP2_Stufe1'],
]);
const UNERFUELLBAR = `${pruefung}/modell/unerfuellbar?` + q([
  ...bekannt([['x', 0.3], ['y', 0.2]]), ['gesucht', 's'], ['nachweis', 'Produkt'], ['start', 'Start'],
]);
const TABELLEN = `${pruefung}/modell/tabellen_bereiche?` + q([
  ...bekannt([['T', 205.0593], ['n', 25], ['z1', 21], ['z2', 60], ['m', 0.003], ['a', 0.125], ['bw', 0.02],
    ['alpha', 0.3490658503988659], ['KA', 1.1], ['KHb', 1.7], ['K', 174], ['ZE', 0.1898]]),
  ['gesucht', 'sigH1'], ['start', 'AP2_Stufe1'],
]);
const MESSGERAET = `${pruefung}/modell/messgeraet_bereiche?` + q([
  ...bekannt([['S', '50e3'], ['L', 0.2], ['c', 0.01], ['b', 0.076], ['h', 0.0133], ['E', '210e9'], ['rho', 7850],
    ['sig_zul', '250e6'], ['b_min', 0.03]]),
  ['gesucht', 'eps'], ['nachweis', 'Spannungsnachweis'], ['nachweis', 'Mindestbreite'], ['start', 'Bezug'],
]);

const antwortText = p => p.locator('section.bereich').nth(1).innerText();
const abfrage = p => new URL(p.url()).searchParams;
async function ruhig(p) {
  await p.waitForTimeout(300);
  await p.waitForLoadState('networkidle');
  await p.waitForFunction(() => !/Rechne|Suche …/.test(document.querySelectorAll('section.bereich')[1]?.innerText || ''));
  await p.waitForTimeout(200);
}
async function keinFehler(p) {
  const f = p.locator('section.bereich >> nth=1 >> .meldung.fehler');
  if (await f.count()) throw new Error('Fehlermeldung: ' + (await f.first().innerText()));
}
const kopf = p => p.locator('.vorschlag .kopf').innerText();
// Ziel nachher aus dem Kopf „Vorschlag: m_ges 5990 kg → 4991 kg …“.
const nachher = async p => Number((await kopf(p)).split('→')[1].trim().split(' ')[0]);
async function zielSetzen(p, ziel, richtung) {
  await p.locator('select[aria-label="Ziel"]').selectOption(ziel);
  if (richtung) await p.locator('select[aria-label="Richtung des Ziels"]').selectOption(richtung);
}
async function frei(p, namen) {
  for (const g of namen) await p.locator(`input[aria-label="${g} frei"]`).check();
}
async function suchen(p) {
  await p.click('button.bestes-suchen'); await ruhig(p);
  if (abfrage(p).get('suche') !== '1') throw new Error('suche fehlt: ' + p.url());
}
async function bindetMitPreis(p, muster) {
  const b = p.locator('.vorschlag ul.bindend li');
  const texte = await b.allInnerTexts();
  if (!texte.some(t => muster.test(t))) throw new Error('bindend: ' + JSON.stringify(texte));
}

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse]
const FOLGEN = [
  ['1 Kran: Ziel und Haken, Vorschlag, Neuladen, Übernehmen, keine Verbesserung', async p => {
    await zielSetzen(p, 'm_ges', 'kleinstes');
    await frei(p, ['h', 'b', 't_w', 't_f']);
    await suchen(p); await keinFehler(p);
    const k = await kopf(p);
    if (!/^Vorschlag: m_ges .* kg → .* kg \(−[\d,]+ %\), lokal vom Arbeitspunkt aus, \d+ Lösungen/.test(k)) throw new Error('Kopf: ' + k);
    if (await p.locator('.vorschlag .start-unzulaessig').count()) throw new Error('Arbeitspunkt fälschlich unzulässig');
    if (await p.locator('.vorschlag table.frei tbody tr').count() !== 4) throw new Error('Tabelle der freien Größen');
    await bindetMitPreis(p, /bindet: 1 % mehr Grenze gibt [\d,]+ % weniger m_ges/);
    const v = abfrage(p);
    if (v.get('ziel') !== 'm_ges:kleinstes' || v.getAll('variiert').length !== 4) throw new Error('Adresse: ' + p.url());
    await p.reload(); await ruhig(p);
    if (await kopf(p) !== k) throw new Error('Vorschlag nach Neuladen');
    if (!(await p.locator('input[aria-label="t_w frei"]').isChecked())) throw new Error('Haken nach Neuladen');
    if (await p.locator('svg g.groesse.variiert').count() < 1) throw new Error('freie Größen im Bild nicht markiert');
    if (await p.locator('svg g.block.bindend').count() < 1) throw new Error('bindender Nachweis im Bild nicht hervorgehoben');
    const m = await nachher(p);
    const h0 = abfrage(p).getAll('bekannt').find(x => x.startsWith('h:'));
    await p.click('button.uebernehmen'); await ruhig(p); await keinFehler(p);
    if (abfrage(p).get('suche') !== null) throw new Error('suche nach Übernehmen: ' + p.url());
    if (await p.locator('.vorschlag').count() !== 0) throw new Error('Vorschlag nach Übernehmen');
    if (abfrage(p).getAll('bekannt').find(x => x.startsWith('h:')) === h0) throw new Error('h nicht übernommen');
    const t = await p.locator('p.ergebnis', { hasText: 'm_ges = ' }).first().innerText();
    const neu = Number(t.split('=')[1].trim().split(' ')[0]);
    if (Math.abs(neu - m) > 0.01 * m) throw new Error(`Antwort ${neu} statt ${m}`);
    await suchen(p);
    if (!/^Keine Verbesserung/.test(await kopf(p))) throw new Error('erneut: ' + await kopf(p));
  }, /m_ges = /, KRAN],
  ['2 Lastfall schwer: Vorschlag schwerer, bindender Nachweis nennt den Lastfall', async p => {
    const leicht = await nachher(p);
    await p.fill('input[aria-label="Name des Lastfalls"]', 'schwer');
    await p.fill('input[aria-label="Werte des Lastfalls"]', 'Q=16000, L=26');
    await p.click('button:has-text("Lastfall anlegen")');
    await suchen(p); await keinFehler(p);
    if (!abfrage(p).getAll('lastfall').includes('schwer:Q=16000,L=26')) throw new Error('lastfall fehlt: ' + p.url());
    const schwer = await nachher(p);
    if (!(schwer > leicht)) throw new Error(`nicht schwerer: ${leicht} -> ${schwer}`);
    const start = await p.locator('.vorschlag .start-unzulaessig').innerText();
    if (!/^Der Arbeitspunkt verletzt Nachweis \S+ \(Auslastung [\d,]+\)( und Nachweis \S+ \(Auslastung [\d,]+\))* im Lastfall schwer; der Vorschlag ist der beste zulässige Entwurf von dort aus\.$/.test(start)) throw new Error('Satz zum Arbeitspunkt: ' + start);
    await bindetMitPreis(p, /bindet im Lastfall schwer: 1 % mehr Grenze gibt [\d,]+ % weniger m_ges/);
    if (bilder) {
      await p.locator('.vorschlag').evaluate(e => e.scrollIntoView());
      await p.screenshot({ path: `${bilder}/m15b_vorschlag.png` });
    }
  }, /Vorschlag: m_ges/, KRAN_SUCHE],
  ['3 Getriebe: Zusatzgröße vol = a^2*bw, kleinstes vol mit Flanke Ritzel', async p => {
    await p.fill('input[aria-label="Zusatzgröße"]', 'vol [m^3]');
    await p.click('button:has-text("Zusatzgröße anlegen")');
    await p.fill('textarea.zusatz', 'Volumen: vol = a^2*bw');
    await p.click('label.zusatz-eingabe button:has-text("Hinzufügen")');
    await zielSetzen(p, 'vol', 'kleinstes');
    await frei(p, ['a', 'bw']);
    await suchen(p); await keinFehler(p);
    if (!abfrage(p).getAll('zusatzgroesse').includes('vol [m^3]')) throw new Error('zusatzgroesse fehlt: ' + p.url());
    if (!/^Vorschlag: vol /.test(await kopf(p))) throw new Error('Kopf: ' + await kopf(p));
    await bindetMitPreis(p, /Flanke Ritzel bindet: 1 % mehr Grenze gibt [\d,]+ % (weniger|mehr) vol/);
    await p.reload(); await ruhig(p);
    if (!/^Vorschlag: vol /.test(await kopf(p))) throw new Error('nach Neuladen');
  }, /Vorschlag: vol/, GETRIEBE],
  ['4 Kleines Modell: kein zulässiger Entwurf', async p => {
    const t = await p.locator('.vorschlag').innerText();
    if (!/Kein zulässiger Entwurf gefunden/.test(t) || !/Produkt verletzt/.test(t)) throw new Error(t);
    if (!/^Ort kleinster Verletzung: s [\d.]+ \(Arbeitspunkt 0\.5\d*\), lokal vom Arbeitspunkt aus/.test(await p.locator('.vorschlag .kopf').innerText())) throw new Error('Kopf: ' + await p.locator('.vorschlag .kopf').innerText());
    if (!(await p.locator('.vorschlag button.uebernehmen').count())) throw new Error('Übernehmen fehlt');
  }, /Kein zulässiger Entwurf/, UNERFUELLBAR + '&' + q([['ziel', 's:kleinstes'], ['variiert', 'x'], ['variiert', 'y'], ['suche', '1']])],
  ['5 Tabellenmodell: kleinste sigH1, frei bw', async p => {
    await zielSetzen(p, 'sigH1', 'kleinstes');
    await frei(p, ['bw']);
    await suchen(p); await keinFehler(p);
    if (!/^Vorschlag: sigH1 /.test(await kopf(p))) throw new Error('Kopf: ' + await kopf(p));
    if (await p.locator('.fehler-satz').count()) throw new Error('Fehlersatz: ' + await p.locator('.fehler-satz').first().innerText());
  }, /Vorschlag: sigH1/, TABELLEN],
  ['6 Fehler an der Eingabe: Ziel ohne freie Größe, freie Größe ohne Bereich', async p => {
    await zielSetzen(p, 'sigH1', 'kleinstes');
    await suchen(p);
    const z = await p.locator('.ziel .fehler-satz').innerText();
    if (!/Keine freie Größe/.test(z)) throw new Error('Ziel: ' + z);
    if (!(await p.locator('.ziel.fehler').count())) throw new Error('Ziel nicht markiert');
    await frei(p, ['m']);
    await suchen(p);
    const zeile = p.locator('tr.fehler', { has: p.locator('td.name', { hasText: /^m$/ }) });
    const s = await zeile.locator('.fehler-satz').innerText();
    if (!/m hat keinen Bereich/.test(s)) throw new Error('Zeile: ' + s);
    if (await p.locator('.vorschlag').count()) throw new Error('Vorschlag trotz Fehler');
  }, /sigH1 = /, GETRIEBE_OHNE],
  ['7 Messgerät: größtes eps mit b und h, übernehmen, Verlauf am neuen Ort', async p => {
    await zielSetzen(p, 'eps', 'größtes');
    await frei(p, ['b', 'h']);
    await suchen(p); await keinFehler(p);
    if (!/^Vorschlag: eps .*\(\+[\d,]+ %\)/.test(await kopf(p))) throw new Error('Kopf: ' + await kopf(p));
    const b1 = await p.locator('.vorschlag table.frei tbody tr', { hasText: 'b' }).first().locator('td.zahl').nth(1).innerText();
    await p.click('button.uebernehmen'); await ruhig(p); await keinFehler(p);
    const b = abfrage(p).getAll('bekannt').find(x => x.startsWith('b:'));
    if (b === 'b:0.076') throw new Error('b nicht übernommen: ' + b1);
    const tabelle = p.locator('p.ergebnis:text-matches("^eps = ") + table');
    await tabelle.locator('td.name a:text-is("b")').click(); await ruhig(p);
    if (abfrage(p).get('verlauf') !== 'eps:b') throw new Error('verlauf: ' + p.url());
    if (await p.locator('.verlauf-bild svg polyline.modell').count() !== 1) throw new Error('Verlauf fehlt');
  }, /Verlauf von eps über b/, MESSGERAET],
];

(async () => {
  const b = await chromium.launch();
  let fehler = 0;
  for (const [name, folge, erwartet, adresse] of FOLGEN) {
    const p = await b.newPage({ viewport: { width: 1400, height: 1000 }, deviceScaleFactor: bilder ? 2 : 1 });
    const probleme = [];
    p.on('pageerror', e => probleme.push('Seitenfehler: ' + e.message));
    p.on('console', m => { if (m.type() === 'error') probleme.push('Konsole: ' + m.text().split('\n').slice(0, 2).join(' ')); });
    try {
      await p.goto(adresse); await ruhig(p);
      await folge(p);
      const t = await antwortText(p);
      if (!erwartet.test(t)) probleme.push('erwartet ' + erwartet + ', Antwort: ' + t.slice(0, 300));
    } catch (e) {
      probleme.push(e.message.split('\n')[0]);
    }
    if (probleme.length) fehler += 1;
    console.log(`${probleme.length ? 'FEHLER' : 'ok    '} ${name}`);
    for (const x of probleme) console.log('       ' + x);
    await p.close();
  }
  await b.close();
  process.exit(fehler ? 1 : 0);
})();
