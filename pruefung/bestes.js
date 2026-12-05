// Klickfolgen zur Frageart „Bestes“ (M15 Teil B, M15c) gegen zwei laufende Server (nicht Teil
// der CI): einer mit modelle/, einer mit pruefung/modelle/. Abschnitt „Optimierung“, Haken
// „optimieren“ mit Suchbereich an der Zeile, Vorschlag aus einem Raster von Starts, Neuladen,
// Übernehmen, Lastfälle, Zusatzgröße, kein zulässiger Entwurf, Tabellenmodell, Fehler mit
// Knöpfen, Verlauf am neuen Ort. Keine Panik, keine Konsolenfehler.
//
//   wirknetz-server --adresse 127.0.0.1:3000 --modelle modelle &
//   wirknetz-server --adresse 127.0.0.1:3001 --modelle pruefung/modelle &
//   node pruefung/bestes.js http://127.0.0.1:3000 http://127.0.0.1:3001 [Ordner für Bilder] [Bild Schritt Q]
const { chromium } = require('playwright');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const pruefung = process.argv[3] || 'http://127.0.0.1:3001';
const bilder = process.argv[4];
const foto = process.argv[5];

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
const kopf = p => p.locator('.vorschlag .kopf').innerText();
// Ziel nachher aus dem Kopf „Vorschlag: m_ges 5990 kg → 4991 kg …“.
const nachher = async p => Number((await kopf(p)).split('→')[1].trim().split(' ')[0]);
async function zielSetzen(p, ziel, richtung) {
  await p.locator('select[aria-label="Ziel"]').selectOption(ziel);
  if (richtung) await p.locator('select[aria-label="Richtung des Ziels"]').selectOption(richtung);
}
async function optimieren(p, namen) {
  for (const g of namen) await p.locator(`input[aria-label="${g} optimieren"]`).check();
}
const zeile = (p, g) => p.locator('table.gewaehlt tr', { has: p.locator('td.name', { hasText: new RegExp(`^${g}$`) }) });
const feld = (p, g, seite) => p.locator(`input[aria-label="Suchbereich von ${g}, ${seite}"]`);
async function bereich(p, g, von, bis) {
  await feld(p, g, 'von').fill(String(von)); await feld(p, g, 'bis').fill(String(bis));
}
async function esFehlt(p) {
  const n = await p.locator('.es-fehlt').count();
  return n ? await p.locator('.es-fehlt').innerText() : '';
}
async function suchen(p) {
  if (await p.locator('button.bestes-suchen').isDisabled()) throw new Error('Knopf aus: ' + await esFehlt(p));
  await p.click('button.bestes-suchen'); await ruhig(p);
  if (abfrage(p).get('suche') !== '1') throw new Error('suche fehlt: ' + p.url());
}
async function bindetMitPreis(p, muster) {
  const b = p.locator('.vorschlag ul.bindend li');
  const texte = await b.allInnerTexts();
  if (!texte.some(t => muster.test(t))) throw new Error('bindend: ' + JSON.stringify(texte));
}

// [Name, Folge, erwarteter Text im Antwortbereich, Startadresse]
async function punkt(p) { await p.click('text=Punkt übernehmen: Bezug'); }
async function groesse(p, name) {
  await p.locator('input[type=search]').nth(0).fill(name);
  await p.locator('ul.treffer button', { hasText: new RegExp(`^${name} \\[`) }).first().click();
}
async function nachweis(p, name) {
  await p.locator('input[type=search]').nth(1).fill(name.slice(0, 5));
  await p.locator('ul.treffer button', { hasText: name }).first().click();
}
// Quentins Fall ohne Adressleiste: Modellseite, Punkt, gesuchte Größe, Nachweise, Fragen.
async function messgeraetVonVorn(p, gesucht) {
  await punkt(p);
  for (const g of gesucht) await groesse(p, g);
  for (const n of ['Spannungsnachweis', 'Mindestbreite']) await nachweis(p, n);
  await p.waitForTimeout(600); await ruhig(p); await keinFehler(p);
}
async function vorschlagKnopf(p, g) {
  if (!(await zeile(p, g).locator('.suchbereich.fehlt').count())) throw new Error(`Felder von ${g} nicht rot`);
  const satz = await zeile(p, g).locator('.suchbereich-satz').innerText();
  if (!satz.includes(`Suchbereich für ${g} angeben`)) throw new Error('Satz: ' + satz);
  await zeile(p, g).locator('button.bereich-vorschlag').click();
  if (!(await feld(p, g, 'von').inputValue()) || !(await feld(p, g, 'bis').inputValue())) throw new Error(`Vorschlag füllt ${g} nicht`);
}

const FOLGEN = [
  ['Q Messgerät von vorn: größtes eps, L und b optimieren, Vorschlag-Knöpfe, suchen, übernehmen', async p => {
    await messgeraetVonVorn(p, ['eps']);
    if (await p.locator('input[aria-label="L optimieren"]').count()) throw new Error('Haken ohne Ziel');
    if (!/Ziel: ?\n?keins/.test(await p.locator('section.optimierung').innerText())) throw new Error('ohne Ziel nicht eine Zeile');
    await zielSetzen(p, 'eps', 'groesstes');
    await optimieren(p, ['L', 'b']);
    if (!(await p.locator('button.bestes-suchen').isDisabled())) throw new Error('Knopf aktiv ohne Suchbereich');
    const f = await esFehlt(p);
    if (!/Es fehlt: Suchbereich für L, Suchbereich für b/.test(f)) throw new Error('Es fehlt: ' + f);
    await vorschlagKnopf(p, 'L'); await vorschlagKnopf(p, 'b');
    if (await esFehlt(p)) throw new Error('fehlt noch: ' + await esFehlt(p));
    await suchen(p); await keinFehler(p);
    const k = await kopf(p);
    if (!/^Vorschlag: eps \(Dehnung am Dehnmessstreifen\) .* → .*\(\+[\d,]+ %\), \d+ Lösungen/.test(k)) throw new Error('Kopf: ' + k);
    const t = await p.locator('.vorschlag').innerText();
    if (!/eps \(Dehnung am Dehnmessstreifen\) ist durch Spannungsnachweis begrenzt; L und b können das nicht weiter verbessern\./.test(t)) throw new Error('begrenzt-Satz fehlt: ' + t);
    // Beschreibung vor Formelzeichen: in der Tabelle neben dem Namen.
    if (!(await p.locator('.vorschlag table.frei .beschreibung', { hasText: 'Stützweite' }).count())) throw new Error('Beschreibung in der Tabelle fehlt');
    if (foto) {
      await p.locator('.vorschlag').evaluate(e => e.scrollIntoView());
      await p.screenshot({ path: foto, fullPage: true });
    }
    // Neuladen behält Ziel, Haken und Suchbereiche.
    const von = await feld(p, 'L', 'von').inputValue();
    await p.reload(); await ruhig(p);
    if (await kopf(p) !== k) throw new Error('Vorschlag nach Neuladen');
    if (await feld(p, 'L', 'von').inputValue() !== von) throw new Error('Suchbereich nach Neuladen');
    await p.click('button.uebernehmen'); await ruhig(p); await keinFehler(p);
    if (abfrage(p).getAll('bekannt').includes('L:0.2')) throw new Error('L nicht übernommen');
  }, /eps = /, `${basis}/modell/messgeraet_nachweise`],
  ['1b Messgerät von vorn: kleinste Masse m, L und b optimieren', async p => {
    await messgeraetVonVorn(p, ['eps', 'm']);
    await zielSetzen(p, 'm', 'kleinstes');
    await optimieren(p, ['L', 'b']);
    await vorschlagKnopf(p, 'L'); await vorschlagKnopf(p, 'b');
    await suchen(p); await keinFehler(p);
    const k = await kopf(p);
    if (!/^Vorschlag: m \(Masse des Rückens\) .* kg → .* kg \(−[\d,]+ %\)/.test(k)) throw new Error('Kopf: ' + k);
    const b = await p.locator('.vorschlag ul.bindend li').allInnerTexts();
    if (!b.length) throw new Error('nichts bindet: ' + await p.locator('.vorschlag').innerText());
    console.log('       1b: ' + k + ' | ' + b.join(' | '));
  }, /m = /, `${basis}/modell/messgeraet_nachweise`],
  ['2 Kran: h vorbelegt, Suchbereich 1 bis 1,3, h am Rand aus der Frage', async p => {
    await zielSetzen(p, 'm_ges', 'kleinstes');
    await optimieren(p, ['h', 'b']);
    if (await feld(p, 'h', 'von').inputValue() !== '0.3' || await feld(p, 'h', 'bis').inputValue() !== '3') throw new Error('h nicht aus dem Modell vorbelegt');
    if (!/Modell: 0[.,]3 … 3/.test(await zeile(p, 'h').locator('.modellbereich').innerText())) throw new Error('Modellbereich');
    await bereich(p, 'h', 1, 1.3);
    await suchen(p); await keinFehler(p);
    if (!abfrage(p).getAll('variiert').includes('h:1..1.3')) throw new Error('Adresse: ' + p.url());
    const r = p.locator('.vorschlag table.frei tbody tr', { hasText: 'h' }).first();
    if (await r.locator('td.zahl').nth(1).innerText() !== '1.300') throw new Error('h nicht am Rand: ' + await r.innerText());
    if (!/am oberen Rand des Suchbereichs/.test(await r.innerText())) throw new Error('Rand: ' + await r.innerText());
    await bindetMitPreis(p, /h .* liegt am oberen Rand des Suchbereichs .*; der Rand kommt aus dem Suchbereich der Frage/);
    // „frei“ steht nur als Rolle.
    const text = (await p.locator('body').innerText()).replaceAll('frei (weder bekannt noch gesucht)', '');
    if (/\bfrei\b/i.test(text)) throw new Error('„frei“ außerhalb der Rolle: ' + text.match(/.{0,40}\bfrei\b.{0,40}/i)[0]);
  }, /m_ges = /, KRAN],
  ['3 Kran: Suchbereich außerhalb des Modellbereichs', async p => {
    await zielSetzen(p, 'm_ges', 'kleinstes');
    await optimieren(p, ['h']);
    await bereich(p, 'h', 5, 6);
    if (!/liegt ganz außerhalb des Modellbereichs/.test(await zeile(p, 'h').locator('.suchbereich-satz').innerText())) throw new Error('kein Satz');
    if (!(await p.locator('button.bestes-suchen').isDisabled())) throw new Error('Knopf aktiv');
    await bereich(p, 'h', 2, 5);
    if (!/Ein Teil des Suchbereichs liegt außerhalb/.test(await zeile(p, 'h').locator('.suchbereich-satz').innerText())) throw new Error('kein Teil-Satz');
    await suchen(p); await keinFehler(p);
    // Der Arbeitspunkt (h = 1,2) liegt außerhalb: kein „vorher“, nur das Ziel am Vorschlag.
    if (!/^Vorschlag: m_ges \(Gesamtmasse\) [\d.]+ kg, \d+ Lösungen/.test(await kopf(p))) throw new Error('Kopf: ' + await kopf(p));
    if (await p.locator('.vorschlag table.frei th', { hasText: 'vorher' }).count()) throw new Error('Spalte vorher');
    if (!/Der Arbeitspunkt liegt außerhalb des Suchbereichs von h; kein Vergleich mit vorher\./.test(await p.locator('.vorschlag').innerText())) throw new Error('Satz außerhalb fehlt');
  }, /m_ges = /, KRAN],
  ['1 Kran: Ziel und Haken, Vorschlag, Neuladen, Übernehmen, keine Verbesserung', async p => {
    await zielSetzen(p, 'm_ges', 'kleinstes');
    await optimieren(p, ['h', 'b', 't_w', 't_f']);
    await suchen(p); await keinFehler(p);
    const k = await kopf(p);
    if (!/^Vorschlag: m_ges .* kg → .* kg \(−[\d,]+ %\), \d+ Lösungen/.test(k)) throw new Error('Kopf: ' + k);
    const st = await p.locator('.vorschlag').innerText();
    if (!/Bestes von 17 Starts, alle enden beim selben Ziel\./.test(st)) throw new Error('Starts-Satz: ' + st);
    if (!/nicht eindeutig bestimmt \(b und t_f\); gezeigt ist der Ort, der dem Arbeitspunkt am nächsten liegt/.test(st)) throw new Error('Eindeutigkeit: ' + st);
    if (await p.locator('.vorschlag .start-unzulaessig').count()) throw new Error('Arbeitspunkt fälschlich unzulässig');
    if (await p.locator('.vorschlag table.frei tbody tr').count() !== 4) throw new Error('Tabelle der optimierten Größen');
    await bindetMitPreis(p, /bindet: 1 % mehr Grenze gibt [\d,]+ % weniger m_ges/);
    const v = abfrage(p);
    if (v.get('ziel') !== 'm_ges:kleinstes' || v.getAll('variiert').length !== 4) throw new Error('Adresse: ' + p.url());
    await p.reload(); await ruhig(p);
    if (await kopf(p) !== k) throw new Error('Vorschlag nach Neuladen');
    if (!(await p.locator('input[aria-label="t_w optimieren"]').isChecked())) throw new Error('Haken nach Neuladen');
    if (await p.locator('svg g.groesse.variiert').count() < 1) throw new Error('optimierte Größen im Bild nicht markiert');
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
  ['2b Lastfall schwer (alte Adresse variiert=h): Vorschlag schwerer, bindender Nachweis nennt den Lastfall', async p => {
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
    await optimieren(p, ['a', 'bw']);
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
    if (!/^Ort kleinster Verletzung: s( \(.*\))? [\d.]+ \(Arbeitspunkt 0\.5\d*\), bestes von \d+ Starts/.test(await p.locator('.vorschlag .kopf').innerText())) throw new Error('Kopf: ' + await p.locator('.vorschlag .kopf').innerText());
    if (!(await p.locator('.vorschlag button.uebernehmen').count())) throw new Error('Übernehmen fehlt');
  }, /Kein zulässiger Entwurf/, UNERFUELLBAR + '&' + q([['ziel', 's:kleinstes'], ['variiert', 'x'], ['variiert', 'y'], ['suche', '1']])],
  ['5 Tabellenmodell: kleinste sigH1, bw optimiert', async p => {
    await zielSetzen(p, 'sigH1', 'kleinstes');
    await optimieren(p, ['bw']);
    await suchen(p); await keinFehler(p);
    if (!/^Vorschlag: sigH1 /.test(await kopf(p))) throw new Error('Kopf: ' + await kopf(p));
    if (await p.locator('.fehler-satz').count()) throw new Error('Fehlersatz: ' + await p.locator('.fehler-satz').first().innerText());
  }, /Vorschlag: sigH1/, TABELLEN],
  ['6 Was fehlt, steht am Knopf; ohne Bereich im Modell rot mit Vorschlag', async p => {
    await zielSetzen(p, 'sigH1', 'kleinstes');
    if (!/Es fehlt: mindestens eine optimierte Größe/.test(await esFehlt(p))) throw new Error('Es fehlt: ' + await esFehlt(p));
    await optimieren(p, ['m']);
    await vorschlagKnopf(p, 'm');
    await suchen(p); await keinFehler(p);
    if (!/^Vorschlag: sigH1/.test(await kopf(p))) throw new Error('Kopf: ' + await kopf(p));
  }, /sigH1 = /, GETRIEBE_OHNE],
  ['6b Alte Adresse ohne Suchbereich: Fehler an der Zeile mit Knöpfen', async p => {
    const s = await zeile(p, 'm').locator('.fehler-satz', { hasText: 'Das Modell nennt keinen Bereich' }).innerText();
    if (!/Suchbereich für m angeben/.test(s)) throw new Error('Zeile: ' + s);
    if (await p.locator('.vorschlag').count()) throw new Error('Vorschlag trotz Fehler');
    if (!(await zeile(p, 'm').locator('.fehler-satz button.bereich-vorschlag').count())) throw new Error('Knopf vorschlagen fehlt');
    await zeile(p, 'm').locator('button.aus-optimierung').click();
    if (await p.locator('input[aria-label="m optimieren"]').isChecked()) throw new Error('m noch optimiert');
  }, /sigH1 = /, GETRIEBE_OHNE + '&' + q([['ziel', 'sigH1:kleinstes'], ['variiert', 'm'], ['suche', '1']])],
  ['7 Messgerät: größtes eps mit b und h, übernehmen, Verlauf am neuen Ort', async p => {
    await zielSetzen(p, 'eps', 'größtes');
    await optimieren(p, ['b', 'h']);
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
