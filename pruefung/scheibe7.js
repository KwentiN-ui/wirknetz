// Klickfolge "Scheibe 7" (Teil A und B): Verlauf über x (Felder über einer Laufgröße) gegen einen
// Server auf einem Ordner mit modelle/balken.wn, pruefung/modelle/hochlauf.wn und
// pruefung/modelle/balken_unsicher.wn.
// Kein Seitenfehler, keine Konsolenfehler.
//
//   ordner=$(mktemp -d) && cp modelle/balken.wn pruefung/modelle/hochlauf.wn pruefung/modelle/balken_unsicher.wn "$ordner"
//   wirknetz-server --adresse 127.0.0.1:3017 --modelle "$ordner" &
//   node pruefung/scheibe7.js http://127.0.0.1:3017 [Ordner für Bilder]
//
// Balken: zwei Karten (w, M) im Kopf, Klick öffnet die Ansicht mit vier Kurven und der
// Auslastung der Spannung; Marke f, Bedingungen als neutrale Marken mit Formeln (keine Lagerzeichen), Fadenkreuz
// mit Werten aller Streifen; die Waage im Einfluss ist da. Überfahren von h im Einfluss zeigt
// Geisterkurven ±10 % (w und phi, nicht M), von L auch über das Ende hinaus. Ziehen von h
// zeigt die Kurven vom Beginn blass, nach dem Loslassen nicht mehr. Hochlauf: Achse t,
// Marke t_95. Band: Balken mit unsicherem q und E und Bereich L zeigt um jeden Verlauf ein
// Band, darunter den Satz mit den drei Größen; das Fadenkreuz nennt die Spanne; beim Ziehen
// verschwindet das Band und kommt nach dem Loslassen wieder. Der Nachweis-Streifen hat Band
// (rot über 100 %) und Geister. Alles in DE und EN.
const { chromium } = require('playwright');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3017';
const bilder = process.argv[3];
const n = encodeURIComponent;
const BALKEN = ['q:10000', 'F:20000', 'a:1.2', 'L:2', 'E:210e9', 'b:0.05', 'h:0.1', 'sig_zul:160e6']
  .map(x => 'bekannt=' + x).join('&') + '&gesucht=f&gesucht=w&gesucht=M'
  + `&nachweis=${n('Nachweis Durchbiegung')}&nachweis=${n('Nachweis Spannung')}`;
const HOEHE = ['q:10000', 'F:0', 'a:1', 'L:2', 'E:210e9', 'b:0.05', 'f:0.004']
  .map(x => 'bekannt=' + x).join('&') + '&gesucht=h';
const HOCHLAUF = ['t_end:30', 'J:2', 'T_k:50', 'omega_0:150'].map(x => 'bekannt=' + x).join('&')
  + '&gesucht=t_95&gesucht=omega';

let fehlschlaege = 0;
function pruefe(bed, text) {
  if (!bed) { fehlschlaege++; console.log(`  FEHLER: ${text}`); } else { console.log(`  ok: ${text}`); }
}

async function lauf(sprache) {
  const browser = await chromium.launch();
  const ctx = await browser.newContext({ viewport: { width: 1600, height: 1000 }, locale: sprache === 'en' ? 'en-US' : 'de-DE', deviceScaleFactor: bilder ? 2 : 1 });
  const p = await ctx.newPage();
  const fehler = [];
  let schritt = '';
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });
  const bild = name => bilder ? p.screenshot({ path: path.join(bilder, `s7_${sprache}_${name}.png`) }) : null;
  const ruhig = () => p.waitForTimeout(1200);

  schritt = 'Karten'; console.log(`[${sprache}] ${schritt}`);
  await p.goto(`${basis}/modell/balken?${BALKEN}`, { waitUntil: 'networkidle' });
  await p.locator('[data-lauf-karte]').first().waitFor({ timeout: 20000 });
  pruefe(await p.locator('[data-lauf-karte]').count() === 2, 'zwei Karten (w, M)');
  pruefe(await p.locator('[data-einfluss-offen]').count() === 0, 'Einfluss: kein Platzhaltersatz');
  pruefe(await p.locator('tr[data-eingang]').count() >= 6, 'Einfluss: Waage mit allen Eingängen');
  await bild('1_werkbank');

  schritt = 'Ansicht'; console.log(`[${sprache}] ${schritt}`);
  await p.locator('[data-lauf-karte="w"]').click();
  await p.locator('svg.lauf-svg').waitFor({ timeout: 10000 });
  await ruhig();
  pruefe(new URL(p.url()).searchParams.get('ansicht') === 'lauf', 'Adresse ansicht=lauf');
  pruefe(await p.locator('[data-ansicht=lauf]:not(.verborgen)').count() === 1, 'Reiter sichtbar');
  pruefe(await p.locator('g.lauf-streifen').count() === 5, 'vier Verläufe und ein Nachweis');
  pruefe(await p.locator('g.lauf-streifen.gesucht').count() === 2, 'w und M hervorgehoben');
  pruefe(await p.locator('[data-marke=f]').count() === 1, 'Marke f');
  pruefe(await p.locator('[data-marke="ungünstigste"]').count() === 1, 'ungünstigste Stelle der Spannung');
  pruefe(await p.locator('[data-marke=sprung]').count() === 1, 'Sprung der Querkraft');
  const bed = await p.locator('g.lauf-bedingung').evaluateAll(g => g.map(x => [x.dataset.bedingung, x.classList.contains('wert-fest'), x.querySelector('.bedingung-text').textContent]));
  pruefe(JSON.stringify(bed) === JSON.stringify([['w,phi', true, 'w(0) = 0, phi(0) = 0'], ['w,M', true, 'w(L) = 0, M(L) = 0']]), `Bedingungen als Formeln ${JSON.stringify(bed)}`);
  pruefe(await p.locator('g.lauf-schema polygon, g.lauf-schema .wand').count() === 0, 'keine Lagerzeichen');
  await bild('2_ansicht');

  schritt = 'Fadenkreuz'; console.log(`[${sprache}] ${schritt}`);
  const svg = await p.locator('svg.lauf-svg').boundingBox();
  await p.mouse.move(svg.x + svg.width * 0.62, svg.y + svg.height * 0.5);
  await p.waitForTimeout(300);
  pruefe(await p.locator('[data-kreuz]').count() === 5, 'Werte aller Streifen am Fadenkreuz');
  await bild('3_fadenkreuz');

  schritt = 'Geister'; console.log(`[${sprache}] ${schritt}`);
  await p.locator('tr[data-eingang="h"]').hover();
  await p.locator('[data-geist-legende="h"]').waitFor({ timeout: 10000 });
  const geister = await p.locator('g.lauf-streifen').evaluateAll(g => g.filter(x => x.querySelector('[data-geist]')).map(x => x.dataset.streifen));
  pruefe(JSON.stringify(geister.sort()) === JSON.stringify(['nachweis:Nachweis Spannung', 'phi', 'w']), `Geister h nur auf w, phi und dem Nachweis ${JSON.stringify(geister)}`);
  await bild('4_geister_h');
  await p.mouse.move(5, 5);
  await p.waitForTimeout(600);
  pruefe(await p.locator('[data-geist]').count() === 0, 'ohne Zeiger keine Geister');
  await p.locator('tr[data-eingang="L"]').hover();
  await p.locator('[data-geist-legende="L"]').waitFor({ timeout: 10000 });
  pruefe(await p.locator('[data-geist]').count() === 10, 'Geister L auf allen vier Verläufen und dem Nachweis');
  await bild('5_geister_L');
  await p.mouse.move(5, 5);

  schritt = 'Ziehen h'; console.log(`[${sprache}] ${schritt}`);
  const name = sprache === 'en' ? 'Adjust h continuously' : 'h stufenlos verstellen';
  const s = await p.locator(`input[aria-label="${name}"]`).boundingBox();
  const y = s.y + s.height / 2, x0 = s.x + s.width / 2;
  await p.mouse.move(x0, y);
  await p.mouse.down();
  for (let i = 1; i <= 8; i++) { await p.mouse.move(x0 - 0.25 * s.width * i / 8, y); await p.waitForTimeout(150); }
  await p.waitForTimeout(1200);
  pruefe(await p.locator('path[data-blass]').count() >= 4, 'beim Ziehen: Kurven vom Beginn blass');
  await bild('6_ziehen');
  await p.mouse.up();
  await ruhig();
  pruefe(await p.locator('path[data-blass]').count() === 0, 'nach dem Loslassen: nichts blass');

  schritt = 'Umkehrfrage h'; console.log(`[${sprache}] ${schritt}`);
  await p.goto(`${basis}/modell/balken?${HOEHE}&ansicht=lauf`, { waitUntil: 'networkidle' });
  await p.locator('svg.lauf-svg').waitFor({ timeout: 20000 });
  await ruhig();
  pruefe(await p.locator('[data-lauf-karte]').count() === 0, 'keine Karte ohne gesuchten Verlauf');
  pruefe(await p.locator('g.lauf-streifen').count() === 4, 'Verläufe auch ohne find w');
  await bild('7_hoehe');

  schritt = 'Hochlauf'; console.log(`[${sprache}] ${schritt}`);
  await p.goto(`${basis}/modell/hochlauf?${HOCHLAUF}`, { waitUntil: 'networkidle' });
  await p.locator('[data-lauf-karte]').first().waitFor({ timeout: 20000 });
  await p.locator('[data-lauf-karte]').first().click();
  await p.locator('svg.lauf-svg').waitFor({ timeout: 10000 });
  await ruhig();
  pruefe(await p.locator('[data-lauf=t]').count() === 1, 'Achse t');
  pruefe(await p.locator('[data-marke=t_95]').count() === 1, 'Marke t_95');
  await bild('8_hochlauf');

  schritt = 'Band'; console.log(`[${sprache}] ${schritt}`);
  await p.goto(`${basis}/modell/balken_unsicher?${BALKEN}&bereich=L:1.8..2.2&ansicht=lauf`, { waitUntil: 'networkidle' });
  await p.locator('[data-band-satz]').waitFor({ timeout: 20000 });
  await ruhig();
  const baender = await p.locator('path[data-band]').evaluateAll(b => b.map(x => x.dataset.band).sort());
  pruefe(JSON.stringify(baender) === JSON.stringify(['M', 'V', 'nachweis:Nachweis Spannung', 'phi', 'w']), `Band um alle vier Verläufe und den Nachweis ${JSON.stringify(baender)}`);
  const satz = await p.locator('[data-band-satz]').innerText();
  pruefe(['q', 'E', 'L'].every(g => satz.includes(` ${g} `)), `Satz nennt q, E, L: ${satz}`);
  pruefe(await p.locator('[data-band-fehler]').count() === 0, 'kein Fehlersatz');
  pruefe(await p.locator('[data-band="nachweis:Nachweis Spannung"]').count() === 1, 'Band auf dem Nachweis-Streifen');
  pruefe(await p.locator('[data-band-jenseits="nachweis:Nachweis Spannung"]').count() === 1, 'Band über 100 % rot');
  const svg2 = await p.locator('svg.lauf-svg').boundingBox();
  await p.mouse.move(svg2.x + svg2.width * 0.62, svg2.y + svg2.height * 0.5);
  await p.waitForTimeout(300);
  const kreuzW = await p.locator('[data-kreuz=w]').textContent();
  pruefe(kreuzW.includes('…'), `Fadenkreuz mit Spanne: ${kreuzW}`);
  await bild('9_band');
  await p.mouse.move(5, 5);
  const name2 = sprache === 'en' ? 'Adjust h continuously' : 'h stufenlos verstellen';
  await p.locator(`input[aria-label="${name2}"]`).scrollIntoViewIfNeeded();
  const s2 = await p.locator(`input[aria-label="${name2}"]`).boundingBox();
  const y2 = s2.y + s2.height / 2, x2 = s2.x + s2.width / 2;
  await p.mouse.move(x2, y2);
  await p.mouse.down();
  for (let i = 1; i <= 6; i++) { await p.mouse.move(x2 - 0.2 * s2.width * i / 6, y2); await p.waitForTimeout(150); }
  await p.waitForTimeout(600);
  pruefe(await p.locator('path.lauf-band').count() === 0, 'beim Ziehen kein Band');
  await p.mouse.up();
  await p.locator('path.lauf-band').first().waitFor({ timeout: 20000 });
  pruefe(await p.locator('path[data-band]').count() === 5, 'nach dem Loslassen Band wieder da');

  pruefe(fehler.length === 0, `keine Seiten- oder Konsolenfehler ${JSON.stringify(fehler)}`);
  await browser.close();
}

(async () => {
  await lauf('de');
  await lauf('en');
  console.log(fehlschlaege ? `${fehlschlaege} Fehler` : 'alles ok');
  process.exit(fehlschlaege ? 1 : 0);
})();
