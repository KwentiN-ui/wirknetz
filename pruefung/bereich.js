// Klickfolge "Scheibe 6, Teil C: Frage über einen Bereich" gegen einen Server auf einem
// Ordner mit einer Kopie von modelle/kran_zahlen.wn. Kein Seitenfehler, keine
// Konsolenfehler.
//
//   ordner=$(mktemp -d) && node pruefung/bereich.js - "$ordner" - anlegen
//   wirknetz-server --adresse 127.0.0.1:3017 --modelle "$ordner" &
//   node pruefung/bereich.js http://127.0.0.1:3017 "$ordner" [Ordner für Bilder]
//
// C1: Nutzlast und Spannweite über einen Bereich (Rolle in der Tabelle, Adresse), Kopf mit
// "von … bis …" je gesuchter Größe und der schlechtesten Stelle, je Nachweis ein Satz.
// C2: "dorthin" öffnet die gewöhnliche Frage an der schlechtesten Stelle als neuen Eintrag
// im Verlauf des Browsers; dort steht dieselbe Auslastung; Zurück führt zum Bereich.
// C3: Verlauf über Q zeigt den Bereich als Fläche und die schlechteste Stelle als Marke.
// C4: Rolle wechseln (bekannt und zurück), Karte im Bild, keine Rolle über Bereich mit Ziel.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3017';
const ordner = process.argv[3];
const bilder = process.argv[4] === '-' ? undefined : process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/bereich.js <basis> <ordner>');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `c_${name}.png`) }) : null;

if (process.argv[5] === 'anlegen') {
  fs.copyFileSync(path.join(__dirname, '..', 'modelle', 'kran_zahlen.wn'), path.join(ordner, 'kran_zahlen.wn'));
  process.exit(0);
}

let schritt = '';
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}`); };

const BEKANNT = ['HK:1', 'v_h:0.13', 'R_zul:80000', 'sig_y:235e6', 'h:1.2', 'b:0.5', 'a:2',
  't_w:0.0075', 't_f:0.008', 'n_R:2'].map(b => `bekannt=${b}`).join('&');
const FRAGE = `${BEKANNT}&bekannt=Q:10000&bekannt=L:22&bereich=Q:5000..12500&bereich=L:15..25`
  + '&gesucht=sig&gesucht=f&gesucht=R&gesucht=m_ges'
  + '&nachweis=Nachweis%20Spannung&nachweis=Nachweis%20Durchbiegung&nachweis=Nachweis%20Beulen'
  + '&nachweis=Nachweis%20Radlast&start=Beispielkran';

(async () => {
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  const fehler = [];
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });
  try {
    schritt = 'C1 Frage über Bereich';
    await p.goto(`${basis}/modell/kran_zahlen?${FRAGE}&werkzeug=nachweise`, { waitUntil: 'networkidle' });
    pruefe(await p.locator('select.rolle[aria-label="Rolle von Q"]').inputValue() === 'bereich', 'Rolle von Q');
    pruefe(await p.locator('[data-ueber-bereich=L] [data-bereich-von]').inputValue() === '15', 'L von');
    const kopf = p.locator('[data-bereich-kopf=""]');
    await kopf.waitFor({ timeout: 30000 });
    const kopfText = await kopf.textContent();
    pruefe(/Nutzlast/.test(kopfText) && /Spannweite/.test(kopfText), `Kopf: ${kopfText}`);
    pruefe(/schlechtesten Stelle/.test(kopfText), `Kopf ohne schlechteste Stelle: ${kopfText}`);
    // C1: Der Durchbiegungsnachweis kippt im Bereich (124 %): sein Knoten im Bild ist rot.
    await p.locator('[data-feld=mitte] g.knoten.bereich-verletzt').first().waitFor({ timeout: 10000 });
    const imBild = await p.locator('[data-feld=mitte] g.knoten.bereich-verletzt text.wert').first().textContent();
    pruefe(/im Bereich bis 124/.test(imBild), `Knoten: ${imBild}`);
    console.log('Kopf:', kopfText.replace(/\s+/g, ' ').trim());
    const vonBis = p.locator('.kopf-von-bis');
    pruefe(await vonBis.count() >= 4, `von-bis im Kopf: ${await vonBis.count()}`);
    // sig wächst mit Q und L: kleinster Wert bei Q 5000, L 15, größter bei Q 12500, L 25.
    const sigVonBis = p.locator('.kopf-wert', { has: p.locator('.kopf-von-bis') }).filter({ hasText: /Spannung|sig/ }).first();
    const vb = sigVonBis.locator('.kopf-von-bis');
    const [sv, sb] = [Number(await vb.getAttribute('data-von')), Number(await vb.getAttribute('data-bis'))];
    pruefe(sv > 0 && sb > sv, `sig ${sv} ${sb}`);
    const titel = await vb.getAttribute('title');
    pruefe(/Nutzlast bei 12[.,\s]?500/.test(titel) || /12,5 t|12500|12 500/.test(titel), `größter Wert nicht bei Q 12500: ${titel}`);
    const saetze = p.locator('[data-nachweis-bereich]');
    pruefe(await saetze.count() === 4, `Sätze je Nachweis: ${await saetze.count()}`);
    await bild(p, '01_kopf');

    schritt = 'C2 dorthin';
    const spannung = p.locator('.nachweis-zeile', { hasText: 'Nachweis Spannung' }).first();
    const satz = await spannung.locator('[data-nachweis-bereich]').textContent();
    const zahl = /am schlechtesten ([\d,]+) %/.exec(satz);
    pruefe(zahl, `Satz ohne Zahl: ${satz}`);
    console.log('Spannung über Bereich:', satz.replace(/\s+/g, ' ').trim());
    const vorher = p.url();
    await spannung.locator('[data-dorthin]').click();
    await p.waitForURL(u => !String(u).includes('bereich='), { timeout: 10000 });
    await p.locator('[data-dort]').waitFor({ timeout: 10000 });
    const url = decodeURIComponent(p.url());
    pruefe(/bekannt=Q:12500/.test(url), `Q nicht an der Stelle: ${url}`);
    await p.waitForFunction(() => !document.querySelector('.ergebniskopf.veraltet'), null, { timeout: 15000 });
    const dort = await p.locator('.nachweis-zeile', { hasText: 'Nachweis Spannung' }).first().locator('.zahl').textContent();
    pruefe(dort.includes(zahl[1]), `dort ${dort}, über den Bereich ${zahl[1]} %`);
    pruefe(await p.locator('[data-bereich-kopf]').count() === 0, 'Bereichskopf in der gewöhnlichen Frage');
    await bild(p, '02_dort');
    await p.goBack();
    await p.waitForURL(u => String(u) === vorher, { timeout: 10000 });
    await p.locator('[data-bereich-kopf=""]').waitFor({ timeout: 30000 });
    pruefe(await p.locator('[data-dort]').count() === 0, 'Wort "dort" nach Zurück');

    schritt = 'C3 Verlauf über Q';
    await p.goto(`${basis}/modell/kran_zahlen?${FRAGE}&verlauf=sig:Q`, { waitUntil: 'networkidle' });
    const flaeche = p.locator('.verlauf-svg rect.bereich-flaeche').first();
    await flaeche.waitFor({ timeout: 30000 });
    const marke = p.locator('.verlauf-svg line.bereich-marke').first();
    await marke.waitFor({ state: 'attached', timeout: 5000 });
    const mx = Number(await marke.getAttribute('data-bereich-marke'));
    pruefe(mx >= 5000 && mx <= 12500, `Marke bei ${mx}`);
    await bild(p, '03_verlauf');

    schritt = 'C4 Rolle wechseln';
    await p.goto(`${basis}/modell/kran_zahlen?${FRAGE}&werkzeug=nachweise`, { waitUntil: 'networkidle' });
    await p.locator('select.rolle[aria-label="Rolle von L"]').selectOption('bekannt');
    await p.waitForURL(u => !decodeURIComponent(String(u)).includes('bereich=L'), { timeout: 10000 });
    pruefe(decodeURIComponent(p.url()).includes('bereich=Q:5000..12500'), 'Q verloren');
    await p.locator('select.rolle[aria-label="Rolle von L"]').selectOption('bereich');
    await p.waitForURL(u => decodeURIComponent(String(u)).includes('bereich=L:15..25'), { timeout: 10000 });
    // Feld bis ändern: die Adresse folgt.
    await p.locator('[data-ueber-bereich=L] [data-bereich-bis]').fill('20');
    await p.waitForURL(u => decodeURIComponent(String(u)).includes('bereich=L:15..20'), { timeout: 10000 });

    schritt = 'C4 Karte im Bild';
    await p.goto(`${basis}/modell/kran_zahlen?${BEKANNT}&bekannt=Q:10000&bekannt=L:22&gesucht=sig&nachweis=Nachweis%20Spannung&start=Beispielkran&ansicht=ebene`, { waitUntil: 'networkidle' });
    const knoten = p.locator('[data-feld=mitte] g.knoten[data-element="groesse:b"]').first();
    await knoten.waitFor({ timeout: 15000 });
    await knoten.click({ force: true });
    await p.locator('[data-karte=bereich]').click();
    await p.waitForURL(u => /bereich=b/.test(decodeURIComponent(String(u))), { timeout: 10000 });
    pruefe(/in der Frage: über Bereich/.test(await p.locator('[data-karte-rolle]').textContent()), 'Karte sagt nicht über Bereich');
    // b hat im Modell den Bereich 0,1 … 2.
    await p.waitForURL(u => /bereich=b:0\.1\.\.2(&|$)/.test(decodeURIComponent(String(u))), { timeout: 10000 });

    schritt = 'C4 nicht mit Ziel';
    await p.goto(`${basis}/modell/kran_zahlen?${BEKANNT}&bekannt=Q:10000&bekannt=L:22&gesucht=m_ges&ziel=m_ges:kleinstes&variiert=h:0.5..2&start=Beispielkran`, { waitUntil: 'networkidle' });
    const opt = p.locator('select.rolle[aria-label="Rolle von L"] option[value=bereich]');
    pruefe(await opt.evaluate(o => o.disabled), 'über Bereich trotz Ziel wählbar');
    pruefe(/Besten/.test(await opt.getAttribute('title')), 'kein Satz, warum');
  } catch (e) {
    console.error(`FEHLER in ${schritt}: ${e.message}`);
    await bild(p, 'fehler');
    await browser.close();
    process.exit(1);
  }
  await browser.close();
  if (fehler.length) {
    console.error('Seitenfehler:\n' + fehler.join('\n'));
    process.exit(1);
  }
  console.log('alles grün');
})();
