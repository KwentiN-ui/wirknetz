// Klickfolge "Gespeicherte Fragen" (GUI Scheibe 4, Teil C) gegen einen Server auf einer
// KOPIE von modelle/; die Folge ändert messgeraet_nachweise.wn. Kein Seitenfehler, keine
// Konsolenfehler.
//
//   kopie=$(mktemp -d) && cp -r modelle/. "$kopie"
//   wirknetz-server --adresse 127.0.0.1:3011 --modelle "$kopie" &
//   node pruefung/fragen.js http://127.0.0.1:3011 "$kopie" [Ordner für Bilder]
//
// Einstieg mit den gespeicherten Fragen; eine öffnen gibt die Antwort; ändern zeigt
// „geändert“, zurück stellt sie wieder her; eine neue Frage speichern, Seite neu laden, aus
// dem Baum öffnen, gleiche Antwort; im Baum umbenennen und entfernen; eine nicht stellbare
// Frage zeigt, was fehlt, und ihr Vorschlag behebt es.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

const basis = process.argv[2] || 'http://127.0.0.1:3011';
const ordner = process.argv[3];
const bilder = process.argv[4];
if (!ordner) throw new Error('Aufruf: node pruefung/fragen.js <basis> <kopie von modelle>');
const DATEI = path.join(ordner, 'messgeraet_nachweise.wn');
const lies = () => fs.readFileSync(DATEI, 'utf8');
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `fr_${name}.png`) }) : null;

let schritt = '';
const pruefe = (bed, was) => { if (!bed) throw new Error(`${schritt}: ${was}`); };
async function warte(bed, was, ms = 8000) {
  const ende = Date.now() + ms;
  while (Date.now() < ende) {
    if (await bed()) return;
    await new Promise(r => setTimeout(r, 100));
  }
  pruefe(false, `${was}\n--- Fragen im Text ---\n${lies().split('\n').filter(z => /^(question|    |end)/.test(z)).join('\n')}`);
}
const kopf = async p => {
  await p.locator('.kopf-zahl[data-wert]').first().waitFor({ timeout: 15000 });
  await p.waitForTimeout(600);
  return p.locator('.kopf-zahl[data-wert]').evaluateAll(e => e.map(x => x.getAttribute('data-wert')).join('|'));
};

(async () => {
  const browser = await chromium.launch();
  const p = await browser.newPage({ viewport: { width: 1600, height: 900 } });
  const fehler = [];
  p.on('pageerror', e => fehler.push(`${schritt}: ${String(e).slice(0, 300)}`));
  p.on('console', m => { if (m.type() === 'error') fehler.push(`${schritt}: ${m.text().slice(0, 300)}`); });

  schritt = 'C1 Einstieg: gespeicherte Fragen vor der leeren Frage';
  await p.goto(`${basis}/modell/messgeraet_nachweise`, { waitUntil: 'networkidle' });
  await p.locator('[data-frage-einstieg]').waitFor({ timeout: 15000 });
  const einstieg = await p.locator('[data-frage-oeffnen]').evaluateAll(e => e.map(x => x.getAttribute('data-frage-oeffnen')));
  pruefe(JSON.stringify(einstieg) === JSON.stringify(['Analyse', 'Auslegung', 'Betrieb', 'Toleranz']), `Einstieg ${einstieg}`);
  await bild(p, 'einstieg');

  schritt = 'C2 Betrieb öffnen: Adresse trägt die Frage, Antwort steht';
  await p.locator('[data-frage-oeffnen=Betrieb]').click();
  await p.waitForURL(/gespeichert=Betrieb/, { timeout: 8000 });
  pruefe(/gesucht=S(&|$)/.test(p.url()), `Adresse ${p.url()}`);
  const antwortBetrieb = await kopf(p);
  pruefe(antwortBetrieb.length > 0, 'keine Antwort');
  await p.locator('[data-gespeichert=Betrieb]').waitFor({ timeout: 8000 });
  pruefe(await p.locator('[data-gespeichert-geaendert]').count() === 0, '„geändert“ ohne Änderung');

  schritt = 'C3 Wert ändern: „geändert“; zurück zur gespeicherten';
  const feld = p.locator('input[aria-label="Wert von eps"]');
  await feld.fill('0,9e-3');
  await feld.press('Enter');
  await p.locator('[data-gespeichert-geaendert]').waitFor({ timeout: 8000 });
  await bild(p, 'geaendert');
  await p.locator('[data-gespeichert-knopf=zurueck]').click();
  await p.locator('[data-gespeichert-geaendert]').waitFor({ state: 'detached', timeout: 8000 });
  pruefe(await kopf(p) === antwortBetrieb, 'nach „zurück“ andere Antwort');

  schritt = 'C4 Neue Frage speichern';
  await p.goto(`${basis}/modell/messgeraet_nachweise?bekannt=S:60e3&bekannt=L:0.2&bekannt=c:0.01&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&gesucht=eps`, { waitUntil: 'networkidle' });
  const antwortNeu = await kopf(p);
  await p.locator('[data-gespeichert-knopf=neu]').click();
  await p.locator('[data-frage-name]').fill('Schwer');
  await p.locator('[data-frage-beschreibung]').fill('Dehnung bei 60 kN');
  await p.locator('[data-gespeichert-knopf=anlegen]').click();
  await warte(() => /^question Schwer "Dehnung bei 60 kN"$/m.test(lies()), 'Abschnitt frage Schwer fehlt');
  await p.locator('[data-gespeichert=Schwer]').waitFor({ timeout: 8000 });
  pruefe(/gespeichert=Schwer/.test(p.url()), `Adresse ${p.url()}`);

  schritt = 'C5 Gleicher Name: Rückfrage vor dem Überschreiben';
  await p.goto(`${basis}/modell/messgeraet_nachweise?bekannt=S:70e3&bekannt=L:0.2&bekannt=c:0.01&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&gesucht=eps`, { waitUntil: 'networkidle' });
  await kopf(p);
  await p.locator('[data-gespeichert-knopf=neu]').click();
  await p.locator('[data-frage-name]').fill('Schwer');
  await p.locator('[data-gespeichert-knopf=anlegen]').click();
  await p.locator('[data-gespeichert-knopf=ueberschreiben]').waitFor({ timeout: 8000 });
  pruefe(/S = 60e3/.test(lies()), 'ohne Bestätigung überschrieben');
  await p.locator('[data-frage-beschreibung]').fill('Dehnung bei 60 kN');
  await p.locator('[data-gespeichert-knopf=abbrechen], .frage-speichern-form button:has-text("abbrechen")').first().click();

  schritt = 'C6 Neu laden, aus dem Baum öffnen: gleiche Antwort';
  await p.goto(`${basis}/modell/messgeraet_nachweise`, { waitUntil: 'networkidle' });
  await p.locator('[data-links=dateien]').click();
  const knoten = p.locator('[data-datei="messgeraet_nachweise.wn"] li.baum-frage[data-frage=Schwer] a');
  await knoten.waitFor({ timeout: 8000 });
  await bild(p, 'baum');
  await knoten.click();
  await p.waitForURL(/gespeichert=Schwer/, { timeout: 8000 });
  pruefe(await kopf(p) === antwortNeu, 'aus dem Baum andere Antwort');

  schritt = 'C7 Aus Bauen: Klick im Baum wechselt nach Fragen';
  await p.goto(`${basis}/datei/messgeraet_nachweise.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  await p.locator('li.baum-frage[data-frage=Analyse] a').click();
  await p.waitForURL(/gespeichert=Analyse/, { timeout: 8000 });
  pruefe(/gesucht=eps/.test(p.url()), `Adresse ${p.url()}`);
  pruefe((await kopf(p)).length > 0, 'keine Antwort aus Bauen');

  schritt = 'C8 Im Baum umbenennen und entfernen';
  await p.goto(`${basis}/datei/messgeraet_nachweise.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  const schwer = p.locator('li.baum-frage[data-frage=Schwer]');
  await schwer.hover();
  await schwer.locator('[data-frage-knopf=umbenennen]').click();
  await p.locator('[data-frage-umbenennen]').fill('Schwerlast');
  await p.locator('[data-frage-umbenennen]').press('Enter');
  await warte(() => /^question Schwerlast /m.test(lies()), 'nicht umbenannt');
  const neu = p.locator('li.baum-frage[data-frage=Schwerlast]');
  await neu.waitFor({ timeout: 8000 });
  await neu.hover();
  await neu.locator('[data-frage-knopf=entfernen]').click();
  await warte(() => !/^question Schwerlast/m.test(lies()), 'nicht entfernt');

  schritt = 'C9 Nicht stellbare Frage: Marke, was fehlt, Vorschlag behebt es';
  fs.writeFileSync(DATEI, lies().replace(/(question Betrieb[^\n]*\n    known )L = 0.2/, '$1Lx = 0.2'));
  await p.goto(`${basis}/datei/messgeraet_nachweise.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  await p.locator('li.baum-frage.nicht-stellbar[data-frage=Betrieb]').waitFor({ timeout: 10000 });
  await p.locator('li.baum-frage[data-frage=Betrieb] a').click();
  await p.locator('[data-frage-hindernisse]').waitFor({ timeout: 10000 });
  await bild(p, 'hindernis');
  await p.locator('[data-frage-korrektur=L]').click();
  await warte(() => /question Betrieb[^\n]*\n    known L = 0.2/.test(lies())[m], 'Vorschlag nicht angewandt');
  await p.locator('[data-frage-hindernisse]').waitFor({ state: 'detached', timeout: 10000 });

  schritt = 'C10 Unbekannter Name ohne Vorschlag: aus der Frage nehmen, speichern';
  fs.writeFileSync(DATEI, lies().replace(/(question Betrieb[^\n]*\n    known )/, '$1druck = 3, '));
  await p.goto(`${basis}/datei/messgeraet_nachweise.wn?vorwahl=bauen`, { waitUntil: 'networkidle' });
  await p.locator('li.baum-frage.nicht-stellbar[data-frage=Betrieb] a').click();
  await p.locator('[data-frage-heraus=druck]').click();
  await p.waitForFunction(() => !/druck/.test(decodeURIComponent(location.search)), null, { timeout: 8000 });
  await p.locator('[data-gespeichert-geaendert]').waitFor({ timeout: 8000 });
  await p.locator('[data-gespeichert-knopf=speichern]').click();
  await warte(() => !/druck/.test(lies()), '„druck“ steht noch im Text');
  await p.locator('[data-frage-hindernisse]').waitFor({ state: 'detached', timeout: 10000 });

  pruefe(fehler.length === 0, `Fehler im Browser:\n${fehler.join('\n')}`);
  console.log('fragen.js: alles gut');
  await browser.close();
})().catch(e => { console.error(String(e)); process.exit(1); });
