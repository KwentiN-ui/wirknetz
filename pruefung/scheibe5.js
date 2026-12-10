// Klickfolge "Scheibe 5, Teil A" gegen einen Server auf einem Ordner, in den das Skript
// zwei Modelle schreibt (schraube5.wn, spannung5.wn). Kein Seitenfehler, keine
// Konsolenfehler.
//
//   ordner=$(mktemp -d) && node pruefung/scheibe5.js - "$ordner" - anlegen
//   wirknetz-server --adresse 127.0.0.1:3015 --modelle "$ordner" &
//   node pruefung/scheibe5.js http://127.0.0.1:3015 "$ordner" [Ordner für Bilder]
//
// H6: Ein Modell ohne gespeicherte Frage schlägt „Was folgt am Punkt …?“ und „Hält
// Nachweis … am Punkt …?“ vor; ein Klick stellt die Frage. G7: Im Gitter ist ein Wert, der
// aus dem Modell folgt, abgesetzt; widerspricht er, steht der Wert des Modells darunter.
// P5: In Fragen zeigt die Katalogtabelle je Zeile die gesuchten Größen und färbt verletzte
// Nachweise. P6: Aus Bauen heißt der Knopf „in Fragen wählen“ und nimmt den ersten Punkt mit.
// B: Im Gitter eine Katalogzelle ändern, eine Zeile anlegen, umbenennen, entfernen (mit
// Rückfrage, wer sie wählt), Strg+Z holt sie zurück; eine Spalte entfernen; eine einfache
// Auswahl anlegen.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3015';
const ordner = process.argv[3];
const bilder = process.argv[4] === '-' ? undefined : process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/scheibe5.js <basis> <ordner>');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `s5_${name}.png`) }) : null;

const SCHRAUBE = `# Schraube unter Zugkraft: Gewinde und Festigkeitsklasse aus Katalogen.
quantity F      [N]     demand "Betriebskraft"
quantity d      [mm]    "Nenndurchmesser"
quantity A_s    [mm^2]  "Spannungsquerschnitt"
quantity P      [mm]    "Steigung"
quantity R_p    [MPa]   "Dehngrenze"
quantity R_m    [MPa]   "Zugfestigkeit"
quantity sig    [MPa]   "Zugspannung"
quantity S      [1]     "Sicherheit gegen Fließen"

block Spannung: sig = F/A_s
block Sicherheit: S = R_p/sig
block Fliessen: S >= 1.5

catalog Gewinde: d, A_s, P
  M6: 6, 20.1, 1.0
  M8: 8, 36.6, 1.25
  M10: 10, 58.0, 1.5
  M12: 12, 84.3, 1.75

catalog Klasse: R_p, R_m
  K8_8: 640, 800
  K10_9: 900, 1000

point Entwurf: Gewinde = M10, Klasse = K8_8, F = 20000[N]
`;
const SPANNUNG = `quantity F [N] "Kraft"
quantity A [mm^2] "Fläche"
quantity sig [MPa] "Spannung"

block Spannung: sig = F/A

point Passt: F = 500[N], A = 10[mm^2], sig = 50[MPa]
point Falsch: F = 500[N], A = 10[mm^2], sig = 60[MPa]
`;
if (process.argv[5] === 'anlegen') {
  fs.writeFileSync(path.join(ordner, 'schraube5.wn'), SCHRAUBE);
  fs.writeFileSync(path.join(ordner, 'spannung5.wn'), SPANNUNG);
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

  schritt = 'H6 Vorschläge ohne gespeicherte Frage';
  await p.goto(`${basis}/modell/schraube5`, { waitUntil: 'networkidle' });
  const vorschlaege = p.locator('[data-frage-einstieg="vorschlaege"] [data-frage-vorschlag]');
  await vorschlaege.first().waitFor({ timeout: 15000 });
  const titel = await vorschlaege.allTextContents();
  pruefe(titel.some(t => t.includes('Was folgt am Punkt Entwurf?')), `Vorschläge: ${titel}`);
  pruefe(titel.some(t => t.includes('Hält Nachweis Fliessen am Punkt Entwurf?')), `Vorschläge: ${titel}`);
  pruefe(!titel.some(t => t.includes('Nachweis Nachweis')), `Vorschläge: ${titel}`);
  await bild(p, '01_einstieg');
  await p.locator('[data-frage-vorschlag="Hält Nachweis Fliessen am Punkt Entwurf?"]').click();
  await p.waitForURL(/nachweis=Fliessen/, { timeout: 8000 });
  await p.locator('[data-frage-einstieg]').waitFor({ state: 'detached', timeout: 8000 });
  pruefe(!(await p.locator('[data-gespeichert="Entwurf"]').count()), 'nichts gespeichert');
  pruefe(!fs.readFileSync(path.join(ordner, 'schraube5.wn'), 'utf8').includes('\nquestion '), 'Datei unverändert');
  await bild(p, '02_vorschlag_gestellt');

  schritt = 'P5 Ergebnis je Katalogzeile';
  await p.goto(`${basis}/modell/schraube5?bekannt=F:20000&gesucht=S&nachweis=Fliessen&start=Entwurf&ansicht=punkte`, { waitUntil: 'networkidle' });
  const gewinde = p.locator('[data-gitter-katalog="Gewinde"]');
  await gewinde.locator('td.katalog-ergebnis').first().waitFor({ timeout: 15000 });
  await p.waitForFunction(() => !document.querySelector('.katalog-rechnet.sichtbar'), null, { timeout: 15000 });
  const m6 = await gewinde.locator('tr[data-katalog-zeile="M6"] td.katalog-ergebnis').allTextContents();
  const m12 = await gewinde.locator('tr[data-katalog-zeile="M12"] td.katalog-ergebnis').allTextContents();
  // S = 640 / (20000/20,1) = 0,643 (verletzt); M12: 640/(20000/84,3) = 2,698.
  pruefe(m6[0].startsWith('0,64'), `M6: ${m6}`);
  pruefe(m12[0].startsWith('2,69'), `M12: ${m12}`);
  pruefe(await gewinde.locator('tr[data-katalog-zeile="M6"] td.katalog-ergebnis.verletzt').count() === 1, 'M6 verletzt');
  pruefe(await gewinde.locator('tr[data-katalog-zeile="M12"] td.katalog-ergebnis.verletzt').count() === 0, 'M12 hält');
  await bild(p, '03_katalog_ergebnis');
  // Wählen bleibt im Gitter, die Zahlen bleiben stehen.
  await gewinde.locator('[data-katalog-wahl="M12"]').click();
  await p.waitForURL(/wahl=Gewinde%3AM12|wahl=Gewinde:M12/, { timeout: 8000 });
  pruefe(await gewinde.isVisible(), 'Gitter bleibt offen');
  // K1: Eine Zelle in Fragen ändern rechnet auch den Kopf neu (S = 640/(20000/42,15) = 1,349).
  const kopfText = () => p.locator('.ergebniskopf .kopf-werte').innerText();
  await p.waitForFunction(() => (document.querySelector('.ergebniskopf .kopf-werte')?.innerText || '').includes('2,69'), null, { timeout: 15000 });
  await gewinde.locator('[data-katalog-zelle="M12|1"]').fill('42,15');
  await gewinde.locator('[data-katalog-zelle="M12|1"]').press('Enter');
  await p.waitForFunction(() => (document.querySelector('.ergebniskopf .kopf-werte')?.innerText || '').includes('1,349'), null, { timeout: 15000 })
    .catch(async () => pruefe(false, `Kopf rechnet nicht neu: ${await kopfText()}`));

  schritt = 'P6 aus Bauen';
  await p.goto(`${basis}/datei/schraube5.wn?ansicht=punkte`, { waitUntil: 'networkidle' });
  const knopf = p.locator('[data-gitter-katalog="Klasse"] [data-katalog-wahl="K10_9"]');
  await knopf.waitFor({ timeout: 15000 });
  pruefe((await knopf.textContent()).trim() === 'in Fragen wählen', `Knopf: ${await knopf.textContent()}`);
  await knopf.click();
  await p.waitForURL(/\/modell\/schraube5/, { timeout: 8000 });
  await p.waitForFunction(() => /bekannt=F/.test(location.search), null, { timeout: 10000 });
  pruefe(/wahl=Klasse(%3A|:)K10_9/.test(p.url()), `Adresse: ${p.url()}`);

  schritt = 'B Kataloge im Gitter bearbeiten';
  const lies = () => fs.readFileSync(path.join(ordner, 'schraube5.wn'), 'utf8');
  async function warteDatei(bed, was, ms = 8000) {
    const ende = Date.now() + ms;
    while (Date.now() < ende) {
      if (bed(lies())) return;
      await new Promise(r => setTimeout(r, 100));
    }
    pruefe(false, `${was}\n--- schraube5.wn ---\n${lies()}`);
  }
  async function ruhig() {
    await p.waitForFunction(() => !document.querySelector('.werkzeug-stand.sichtbar'), null, { timeout: 8000 });
    await p.waitForTimeout(400);
  }
  await p.goto(`${basis}/datei/schraube5.wn?ansicht=punkte`, { waitUntil: 'networkidle' });
  const gw = () => p.locator('[data-gitter-katalog="Gewinde"]');
  await gw().locator('[data-katalog-zelle="M8|1"]').waitFor({ timeout: 15000 });
  pruefe(!(await gw().locator('summary').textContent()).includes('nur lesen'), 'Überschrift ohne „nur lesen“');
  await gw().locator('[data-katalog-zelle="M8|1"]').fill('36,7');
  await gw().locator('[data-katalog-zelle="M8|1"]').press('Enter');
  await warteDatei(t => /M8: 8, 36\.7\b/.test(t), 'Zelle geändert');
  await ruhig();
  await gw().locator('tr[data-katalog-zeile="M10"] [data-katalog-knopf="zeile-darunter"]').click();
  await warteDatei(t => /M10: 10, 58\.0?, 1\.5\n\s+Neu: 10, 58,\s+1\.5/.test(t), 'Zeile darunter');
  // K6: Die neue Zeile öffnet gleich ihr Umbenennen, mit Fokus.
  await p.locator('[data-katalog-umbenennen]').waitFor({ timeout: 8000 });
  await p.waitForFunction(() => document.activeElement?.hasAttribute('data-katalog-umbenennen'), null, { timeout: 4000 });
  // K5/M25: Zeilennamen dürfen Leerzeichen, Komma, Ziffern vorn haben; nur kein Anführungszeichen.
  await p.keyboard.press('Control+a');
  await p.keyboard.type('a"b');
  await p.keyboard.press('Enter');
  await p.locator('.gitter-nachricht.fehler').waitFor({ timeout: 8000 });
  pruefe((await p.locator('.gitter-nachricht.fehler').textContent()).includes('Anführungszeichen'), `Regel: ${await p.locator('.gitter-nachricht.fehler').textContent()}`);
  await ruhig();
  await gw().locator('tr[data-katalog-zeile="Neu"] th code').dblclick();
  await p.locator('[data-katalog-umbenennen]').fill('M10x1,5');
  await p.locator('[data-katalog-umbenennen]').press('Enter');
  await warteDatei(t => /\n\s+"M10x1,5": 10/.test(t), 'Name mit Komma in Anführungszeichen');
  await ruhig();
  await gw().locator('tr[data-katalog-zeile="M10x1,5"] [data-katalog-zelle="M10x1,5|1"]').waitFor({ timeout: 8000 });
  await gw().locator('tr[data-katalog-zeile="M10x1,5"] th code').dblclick();
  await p.locator('[data-katalog-umbenennen]').fill('M11');
  await p.locator('[data-katalog-umbenennen]').press('Enter');
  await warteDatei(t => /\n\s+M11: 10/.test(t), 'umbenannt');
  // A5: danach Fokus in der ersten Zelle der Zeile.
  await p.waitForFunction(() => document.activeElement?.dataset?.katalogZelle === 'M11|0', null, { timeout: 8000 })
    .catch(async () => pruefe(false, `Fokus nach Umbenennen: ${await p.evaluate(() => document.activeElement?.outerHTML.slice(0, 120))}`));
  // B1: der Inhalt ist markiert, Tippen ersetzt ihn.
  pruefe(await p.evaluate(() => { const e = document.activeElement; return e.selectionStart === 0 && e.selectionEnd === e.value.length; }), 'Zelle markiert');
  await ruhig();
  await bild(p, '05_katalog_bearbeitet');
  await gw().locator('tr[data-katalog-zeile="M10"] [data-katalog-knopf="zeile-entfernen"]').click();
  const rueck = p.locator('[data-katalog-rueckfrage]');
  await rueck.waitFor({ timeout: 8000 });
  pruefe((await rueck.textContent()).includes('Punkt Entwurf verliert seine Wahl.'), `Rückfrage: ${await rueck.textContent()}`);
  await bild(p, '06_rueckfrage');
  await p.locator('[data-katalog-knopf="entfernen-ja"]').click();
  await warteDatei(t => !/\n\s+M10:/.test(t) && !/Gewinde = M10/.test(t), 'Zeile entfernt, Wahl weg');
  await ruhig();
  // K2: Strg+Z wirkt auch ohne Klick ins Gitter.
  await p.evaluate(() => document.activeElement?.blur());
  await p.keyboard.press('Control+z');
  await warteDatei(t => /\n\s+M10:/.test(t) && /Gewinde = M10/.test(t), 'Strg+Z holt die Zeile zurück');
  await ruhig();
  // K3: Spalte entfernen fragt nach und nennt die Blöcke, die die Größe brauchen.
  await gw().locator('th:has(code:text-is("A_s")) [data-katalog-knopf="spalte-entfernen"]').click();
  await rueck.waitFor({ timeout: 8000 });
  pruefe((await rueck.textContent()).includes('A_s steht in Spannung'), `Rückfrage Spalte: ${await rueck.textContent()}`);
  await rueck.locator('button:text-is("abbrechen")').click();
  await gw().locator('th:has(code:text-is("P")) [data-katalog-knopf="spalte-entfernen"]').click();
  await rueck.waitFor({ timeout: 8000 });
  pruefe((await rueck.textContent()).includes('Kein Block braucht die Größe'), `Rückfrage P: ${await rueck.textContent()}`);
  await p.locator('[data-katalog-knopf="entfernen-ja"]').click();
  await warteDatei(t => /catalog Gewinde: d, A_s\n/.test(t), 'Spalte entfernt');
  await ruhig();
  // K4: F ist abzudecken; die neue Spalte sagt es.
  await gw().locator('[data-katalog-neue-spalte]').fill('F');
  await gw().locator('[data-katalog-neue-spalte]').press('Enter');
  await warteDatei(t => /catalog Gewinde: d, A_s, F\n/.test(t), 'Spalte F');
  await p.locator('.gitter-nachricht', { hasText: 'abzudecken' }).waitFor({ timeout: 8000 });
  await ruhig();
  await p.keyboard.press('Control+z');
  await warteDatei(t => /catalog Gewinde: d, A_s\n/.test(t), 'Spalte F zurück');
  await ruhig();
  await p.locator('[data-katalog-knopf="neu"]').click();
  await p.locator('[data-katalog-neu-name]').fill('Farbe');
  await p.locator('[data-katalog-knopf="neu-anlegen"]').click();
  await warteDatei(t => /choice Farbe: A, B/.test(t), 'Auswahl angelegt');
  await p.locator('[data-gitter-katalog="Farbe"]').waitFor({ timeout: 8000 });

  schritt = 'G7 Folge und Widerspruch im Gitter';
  await p.goto(`${basis}/datei/spannung5.wn?ansicht=punkte`, { waitUntil: 'networkidle' });
  await p.locator('tr[data-gitter-zeile="sig"]').waitFor({ timeout: 15000 });
  const sig0 = p.locator('tr[data-gitter-zeile="sig"] [data-spalte="0"]');
  const sig1 = p.locator('tr[data-gitter-zeile="sig"] [data-spalte="1"]');
  pruefe(await sig0.evaluate(e => e.classList.contains('folge')), 'sig in Passt ist Folge');
  pruefe((await sig0.getAttribute('title')).includes('Folgt sonst aus dem Modell'), 'Tooltip Folge');
  pruefe(await sig1.evaluate(e => e.classList.contains('widerspricht')), 'sig in Falsch widerspricht');
  const mw = await p.locator('tr[data-gitter-zeile="sig"] [data-modellwert]').allTextContents();
  pruefe(mw.length === 1 && mw[0].includes('50'), `Modellwert: ${mw}`);
  pruefe(!(await p.locator('tr[data-gitter-zeile="F"] .gitter-wert.folge').count()), 'F ist Eingang');
  await bild(p, '04_folge_widerspruch');
  // Pfeil rechts am Ende des Texts wechselt die Spalte.
  await p.locator('tr[data-gitter-zeile="F"] [data-spalte="0"]').click();
  await p.keyboard.press('End');
  await p.keyboard.press('ArrowRight');
  pruefe(await p.evaluate(() => document.activeElement?.dataset?.spalte) === '1', 'Pfeil rechts');

  schritt = 'C Hinweise vom Bauen';
  const BAU = 'quantity F [N] "Kraft"\nquantity A [mm^2] "Fläche"\nquantity sig [MPa] "Spannung"\nquantity x [mm] "Übrig"\n\nblock Spannung: sig = F/A\n';
  fs.writeFileSync(path.join(ordner, 'bau5.wn'), BAU);
  await p.waitForTimeout(1500);
  await p.evaluate(() => localStorage.removeItem('wn-bauhinweise-offen'));
  await p.goto(`${basis}/datei/bau5.wn`, { waitUntil: 'networkidle' });
  const gruppe = p.locator('details[data-bauhinweise]');
  await gruppe.waitFor({ timeout: 15000 });
  pruefe(!(await gruppe.evaluate(e => e.open)), 'Gruppe zu Beginn zu');
  // C1: laut und leise getrennt gezählt.
  pruefe((await gruppe.locator('summary').textContent()).trim() === '1 Hinweis vom Bauen · 3 nur an einem Block', `Kopf: ${await gruppe.locator('summary').textContent()}`);
  pruefe((await p.locator('.keine-meldungen').textContent()).includes('Keine Fehler'), 'keine Fehler');
  const xKnoten = p.locator('.ebene-svg g.knoten[data-element="groesse:x"]');
  await xKnoten.waitFor({ timeout: 15000 });
  pruefe(await xKnoten.evaluate(e => e.classList.contains('ohne-verwendung')), 'x trägt die Marke');
  pruefe(!(await p.locator('.ebene-svg g.knoten[data-element="groesse:F"].ohne-verwendung').count()), 'F ohne Marke (leise)');
  pruefe((await p.locator('[data-bilanz]').textContent()).includes('4 Größen, 1 Gleichung; 3 Werte sind vorzugeben'), `Bilanz: ${await p.locator('[data-bilanz]').textContent()}`);
  await gruppe.locator('summary').click();
  // C3: Beschreibung vor dem Formelzeichen.
  pruefe((await p.locator('[data-bauhinweis="groesse:x"]').textContent()).includes('Übrig x nennt kein Block'), `Satz: ${await p.locator('[data-bauhinweis="groesse:x"]').textContent()}`);
  await p.locator('[data-bauhinweis="groesse:x"]').click();
  await p.waitForURL(/element=groesse(%3A|:)x/, { timeout: 8000 });
  await p.locator('[data-bau-satz="ohne-verwendung"]').waitFor({ timeout: 8000 });
  await bild(p, '07_bauhinweise');
  await p.reload({ waitUntil: 'networkidle' });
  await p.locator('details[data-bauhinweise]').waitFor({ timeout: 15000 });
  await p.waitForTimeout(300);
  pruefe(await p.locator('details[data-bauhinweise]').evaluate(e => e.open), 'Gruppe bleibt offen');
  await p.locator('[data-bau-knopf="block"]').click();
  const liesBau = () => fs.readFileSync(path.join(ordner, 'bau5.wn'), 'utf8');
  for (let i = 0; i < 80 && !/block .*: x\b|block .*x\)/.test(liesBau()) && !/\bblock [^\n]*\bx\b/.test(liesBau()); i++) await p.waitForTimeout(100);
  pruefe(/\bblock [^\n]*\bx\b/.test(liesBau()), `Block mit x:\n${liesBau()}`);
  await p.waitForFunction(() => !document.querySelector('.ebene-svg g.knoten.ohne-verwendung'), null, { timeout: 8000 });
  // C4: Fokus in der Formel des neuen Blocks.
  await p.waitForFunction(() => document.activeElement?.dataset?.feld === 'formel', null, { timeout: 8000 })
    .catch(async () => pruefe(false, `Fokus: ${await p.evaluate(() => document.activeElement?.outerHTML.slice(0, 120))}`));
  await p.locator('[data-element="groesse:F"]').first().click();
  await p.locator('[data-bau-satz="in-einem-block"]').waitFor({ timeout: 8000 });

  schritt = 'M25 Zeilennamen mit Leerzeichen';
  fs.writeFileSync(path.join(ordner, 'profil5.wn'), 'quantity W [mm^3] "Widerstandsmoment"\nquantity M [N*mm] "Moment"\nquantity sig [MPa] "Biegespannung"\n\nblock Biegung: sig = M/W\n\ncatalog Profil: W\n    "IPE 200": 194000\n    "IPE 240": 324000\n\npoint Entwurf: M = 1e7[N*mm], Profil = "IPE 200"\n');
  await p.waitForTimeout(1500);
  await p.goto(`${basis}/datei/profil5.wn?ansicht=punkte`, { waitUntil: 'networkidle' });
  const wahlZelle = p.locator('select.gitter-wahl').first();
  await wahlZelle.waitFor({ timeout: 15000 });
  pruefe(await wahlZelle.inputValue() === 'IPE 200', `Wahl im Gitter: ${await wahlZelle.inputValue()}`);
  await p.goto(`${basis}/modell/profil5?bekannt=M:1e7&gesucht=sig&wahl=${encodeURIComponent('Profil:IPE 240')}&ansicht=punkte`, { waitUntil: 'networkidle' });
  await p.waitForFunction(() => (document.querySelector('.ergebniskopf .kopf-werte')?.innerText || '').includes('30,86'), null, { timeout: 15000 })
    .catch(async () => pruefe(false, `IPE 240: ${await p.locator('.ergebniskopf .kopf-werte').innerText()}`));
  await p.locator('[data-gitter-katalog="Profil"] [data-katalog-wahl="IPE 200"]').click();
  await p.waitForFunction(() => (document.querySelector('.ergebniskopf .kopf-werte')?.innerText || '').includes('51,5'), null, { timeout: 15000 })
    .catch(async () => pruefe(false, `IPE 200: ${await p.locator('.ergebniskopf .kopf-werte').innerText()} ${p.url()}`));
  await bild(p, '08_profil_mit_leerzeichen');

  schritt = 'H6 Lücke ohne Punkt';
  fs.writeFileSync(path.join(ordner, 'leer5.wn'), 'quantity F [N] "Kraft"\n');
  await p.waitForTimeout(1500);
  await p.goto(`${basis}/modell/leer5`, { waitUntil: 'networkidle' });
  await p.locator('[data-frage-einstieg="luecke"]').waitFor({ timeout: 15000 });
  await p.locator('[data-einstieg-knopf="punkte"]').click();
  await p.waitForURL(/ansicht=punkte/, { timeout: 8000 });

  pruefe(fehler.length === 0, `Konsolen- oder Seitenfehler:\n${fehler.join('\n')}`);
  console.log('scheibe5: alles gut');
  await browser.close();
})().catch(e => { console.error(String(e.stack || e)); process.exit(1); });
