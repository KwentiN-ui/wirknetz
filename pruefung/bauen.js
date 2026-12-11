// Klickfolge "Modell bauen" (M18 Teil B) gegen einen Server auf einer KOPIE der Modellordner;
// die Folge ändert Dateien. Kein Seitenfehler, keine Konsolenfehler.
//
//   kopie=$(mktemp -d) && cp -r modelle/. "$kopie" && cp -rn pruefung/modelle/. "$kopie"
//   wirknetz-server --adresse 127.0.0.1:3010 --modelle "$kopie" &
//   node pruefung/bauen.js http://127.0.0.1:3010 "$kopie" [Anfang der Namen, etwa 6]
//
// B-1 prüft Startseite, Baum, Code, Meldungen und Speichern (Schritte 1, 3 bis 9, 12 der
// Abnahme, dazu den Hinweis im Code). B-2 bringt das Bild der Ebene: Schritte 1b, 2, 4b, 7b,
// 11, die Schalter und den Hinweis im Bild. Ohne `ansicht=` zeigt die Werkbank das Bild;
// Folgen, die im Code tippen, öffnen `ansicht=code`, und der Baum behält die Ansicht.
// B-3 bringt die Frageseite in die Werkbank (Schritt 10) und prüft die Beschriftung der
// Kästen. Mit einem fünften Argument (Ordner) legt die Folge die Bilder m18_*.png ab.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const { antwortText } = require('./hilfe.js');

const basis = process.argv[2] || 'http://127.0.0.1:3010';
const ordner = process.argv[3];
const nur = process.argv[4];
const bilder = process.argv[5];
const bild = (p, name) => bilder ? p.screenshot({ path: path.join(bilder, `m18_${name}.png`) }) : null;
if (!ordner) throw new Error('Aufruf: node pruefung/bauen.js <basis> <kopie des Modellordners>');

const datei = name => path.join(ordner, name);
const CODE = '?ansicht=code';
const lies = name => fs.readFileSync(datei(name), 'utf8');

// Datei wechseln: über die Dateiwahl in der Kopfleiste, den einen Ort dafür.
async function oeffne(p, name) {
  await p.click('[data-dateiwahl]');
  await p.click(`.dateiwahl [data-datei="${name}"] a`);
}

// --- Helfer für die Codeansicht -------------------------------------------------------
const speicher = p => p.locator('.code-kopf .speicher').innerText();
async function warteSpeicher(p, muster, ms = 8000) {
  await p.waitForFunction(m => {
    const s = document.querySelector('.code-kopf .speicher');
    return s && new RegExp(m).test(s.textContent);
  }, muster.source, { timeout: ms });
}
// Editor steht, Kopf sagt "gespeichert" und der Text im Editor ist genau der Text der Datei
// aus der Adresse auf der Platte (mit ihren Zeilenenden).
const editorText = p => p.evaluate(() => {
  const g = document.querySelector('[data-wn-editor]');
  return g && g.wnEditor ? g.wnEditor.state.sliceDoc() : null;
});
const dateiDerAdresse = p => decodeURIComponent(new URL(p.url()).pathname.replace(/^\/datei\//, ''));
async function editorBereit(p) {
  await p.waitForFunction(() => {
    const g = document.querySelector('[data-wn-editor]');
    const s = document.querySelector('.code-kopf .speicher');
    return g && g.wnEditor && s && s.textContent === 'gespeichert';
  }, null, { timeout: 10000 });
  const name = dateiDerAdresse(p);
  const kopf = await p.locator('.code-kopf').innerText();
  if (!kopf.startsWith(name + ' ')) throw new Error(`Kopf "${kopf}" passt nicht zu ${name}`);
  if (await editorText(p) !== lies(name)) throw new Error(`Editor zeigt nicht den Text von ${name}`);
}
const text = p => p.evaluate(() => document.querySelector('[data-wn-editor]').wnEditor.state.doc.toString());
// Wählt das `nr`-te Vorkommen von `suche` im Editor und setzt den Fokus dorthin.
async function waehle(p, suche, nr = 0) {
  const ok = await p.evaluate(([s, nr]) => {
    const v = document.querySelector('[data-wn-editor]').wnEditor;
    const t = v.state.doc.toString();
    let i = -1;
    for (let k = 0; k <= nr; k++) { i = t.indexOf(s, i + 1); if (i < 0) return false; }
    v.dispatch({ selection: { anchor: i, head: i + s.length }, scrollIntoView: true });
    v.focus();
    return true;
  }, [suche, nr]);
  if (!ok) throw new Error(`"${suche}" steht nicht im Editor`);
}
// Tippt `neu` an die Stelle von `alt` und wartet auf die Antwort des Servers.
async function ersetze(p, alt, neu, nr = 0) {
  await waehle(p, alt, nr);
  const antwort = p.waitForResponse(r => r.url().includes('text_setzen'), { timeout: 8000 });
  if (neu === '') await p.keyboard.press('Backspace'); else await p.keyboard.type(neu);
  await antwort;
  await p.waitForTimeout(150);
}
const zeileDerMarke = p => p.evaluate(() => {
  const v = document.querySelector('[data-wn-editor]').wnEditor;
  return v.state.doc.lineAt(v.state.selection.main.head).number;
});
// Genau die Zeilen `erwartet` (Nummern ab 1) unterscheiden sich, sonst nichts.
function geaendert(vorher, nachher, trenner = '\n') {
  const a = vorher.split(trenner), b = nachher.split(trenner);
  if (a.length !== b.length) return null;
  return a.map((z, i) => (z === b[i] ? 0 : i + 1)).filter(Boolean);
}
async function ruhig(p) {
  await p.waitForTimeout(250);
  await p.waitForLoadState('networkidle');
}

// --- Helfer für das Bild der Ebene ----------------------------------------------------
const element = name => `g[data-element="${name}"]`;
async function bildBereit(p) {
  await p.waitForSelector('.ebene-svg g[data-element]', { timeout: 10000 });
  await ruhig(p);
}
const titel = p => p.locator('[data-ebene-titel]').innerText();
const wertAn = (p, name) => p.locator(`${element(name)} text.wert`).textContent();
// Eine Frage an getriebe_kette, die an beiden Stufen rechnet (Werte von AP2, s2 größer).
const STUFE = (s, w) => Object.entries(w).map(([n, x]) => `bekannt=${s}.${n}:${x}`).join('&');
const FRAGE_KETTE = [
  STUFE('s1', { T: '205.0593', n: '25', z1: '21', z2: '60', m: '0.003', a: '0.125', bw: '0.035', KHb: '1.7', fK: '290.58' }),
  STUFE('s2', { T: '585.9', z1: '21', z2: '60', m: '0.004', a: '0.165', bw: '0.045', KHb: '1.7', fK: '290.58' }),
  'bekannt=alpha:0.3490658503988659&bekannt=KA:1.1&bekannt=ZE:0.1898&bekannt=sigHzul:1200&bekannt=x_max:1.5',
  'gesucht=s1.sigH1&gesucht=s2.sigH1',
].join('&');

// --- Die Folgen -----------------------------------------------------------------------
const FOLGEN = [
  ['1 Startseite, getriebe_kette öffnen: vier Felder, Baum mit Baustein und Teilen', async p => {
    await p.goto(basis + '/', { waitUntil: 'networkidle' });
    for (const titel of ['Modelle', 'Bibliotheken', 'Dateien mit Fehlern']) {
      if (await p.locator('h2', { hasText: titel }).count() !== 1) throw new Error(`Abschnitt ${titel} fehlt`);
    }
    if (await p.locator('.bibliotheken a.bauen', { hasText: 'bibliothek/stufe.wn' }).count() !== 1) throw new Error('Bibliothek fehlt');
    await p.click('.modelle a.bauen:text-is("getriebe_kette.wn")');
    await editorBereit(p);
    if (await p.locator('[data-feld]').count() !== 4) throw new Error('vier Felder erwartet');
    await p.waitForSelector('.baum-datei.offen .baum-baustein');
    const baum = await p.locator('.baum-datei.offen').innerText();
    for (const t of ['Stufe', '2 Verwendungen', 's1', 's2']) {
      if (!baum.includes(t)) throw new Error(`Baum ohne ${t}: ${baum}`);
    }
  }],
  ['1b Oberste Ebene von getriebe_kette: die Teile s1 und s2 als Kästen', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    for (const t of ['teil:s1', 'teil:s2']) {
      if (await p.locator(element(t)).count() !== 1) throw new Error(`${t} fehlt im Bild`);
    }
    if (!(await titel(p)).startsWith('Oberste Ebene')) throw new Error('Titel: ' + await titel(p));
  }],
  ['2a Teil s2 im Baum: Ebene Stufe am Ort s2, Code springt zum Baustein', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    await p.click('.baum-teil[data-teil="s2"] a');
    await p.waitForURL(/ebene=Stufe/);
    const q = new URL(p.url()).searchParams;
    if (q.get('ort') !== 's2') throw new Error('Ort fehlt: ' + p.url());
    await p.waitForTimeout(300);
    const zeile = lies('getriebe_kette.wn').split('\n').findIndex(z => z.startsWith('component Stufe')) + 1;
    const sicht = await p.evaluate(() => {
      const v = document.querySelector('[data-wn-editor]').wnEditor;
      return v.state.doc.lineAt(v.state.selection.main.head).number;
    });
    if (sicht !== zeile) throw new Error(`Schreibmarke auf Zeile ${sicht}, erwartet ${zeile}`);
  }],
  ['2b Schneller Wechsel im Baum, auch mit ungespeichertem Text: Editor und Platte stimmen', async p => {
    const a = 'getriebe_kette.wn', b = 'kraft.wn', c = 'falte.wn';
    await p.goto(`${basis}/datei/${a}${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    const vorher = { [a]: lies(a), [b]: lies(b), [c]: lies(c) };
    // Ungespeicherter Fehler in A, dann sofort B und C.
    await ersetze(p, 'n2 = s1.n/s1.u', 'n2 = s1.n/s1.uu');
    await warteSpeicher(p, /^nicht gespeichert/);
    await oeffne(p, b);
    await oeffne(p, c);
    await p.waitForURL(new RegExp(c.replace('.', '\\.')));
    await editorBereit(p);
    for (const n of [a, b, c]) if (lies(n) !== vorher[n]) throw new Error(`${n} auf der Platte geändert`);
    // Speicherbare Änderung in C und sofort, vor der Tipp-Pause, zurück nach A: sie landet in C.
    await waehle(p, 'groesse');
    await p.keyboard.press('End');
    const antwort = p.waitForResponse(r => r.url().includes('text_setzen'), { timeout: 8000 });
    await p.keyboard.type(' # Wechsel');
    await oeffne(p, a);
    await antwort;
    await p.waitForURL(new RegExp(a.replace('.', '\\.')));
    // Der ungespeicherte Fehler in A kommt als Entwurf zurück; verwerfen zeigt die Datei.
    await p.waitForSelector('.entwurf-hinweis');
    await warteSpeicher(p, /^nicht gespeichert/);
    if (!(await editorText(p)).includes('s1.uu')) throw new Error('Entwurf von A nicht wiederhergestellt');
    await p.click('.entwurf-hinweis button.verwerfen');
    await editorBereit(p);
    if (!lies(c).includes(' # Wechsel')) throw new Error('ausstehende Änderung nicht in ihrer Datei gespeichert');
    if (lies(a) !== vorher[a] || lies(b) !== vorher[b]) throw new Error('fremder Text in A oder B');
    fs.writeFileSync(datei(c), vorher[c]);
  }],
  ['2 Doppelklick auf Teil s2 im Bild: Ebene Stufe am Ort s2, der Pfad führt zurück', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    await p.dblclick(`${element('teil:s2')} .teil-oeffnen`);
    await p.waitForURL(/ebene=Stufe/);
    if (new URL(p.url()).searchParams.get('ort') !== 's2') throw new Error('Ort fehlt: ' + p.url());
    await bildBereit(p);
    const t = await titel(p);
    if (!t.includes('Baustein Stufe') || !t.includes('2 Verwendungen')) throw new Error('Titel: ' + t);
    await bild(p, 'ebene_stufe');
    if (await p.locator(element('groesse:sigH1')).count() !== 1) throw new Error('sigH1 fehlt in der Ebene Stufe');
    await p.locator('.ebene-pfad button.pfad-glied').first().click();
    await p.waitForURL(u => !new URL(u).searchParams.has('ebene'));
    await bildBereit(p);
    if (await p.locator(element('teil:s2')).count() !== 1) throw new Error('zurück: s2 fehlt');
  }],
  ['3 Zahl im Punkt ändern: gespeichert, genau diese Zeile auf der Platte, Frage zeigt den Wert', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    const vorher = lies('getriebe_kette.wn');
    await ersetze(p, '205.0593', '210.0593');
    await warteSpeicher(p, /^gespeichert$/);
    const nachher = lies('getriebe_kette.wn');
    const zeilen = geaendert(vorher, nachher);
    const punkt = vorher.split('\n').findIndex(z => z.startsWith('point AP2_Stufe1')) + 1;
    if (!zeilen || zeilen.length !== 1 || zeilen[0] !== punkt) throw new Error('geänderte Zeilen: ' + zeilen);
    if (!nachher.includes('s1.T = 210.0593')) throw new Error('neuer Wert fehlt auf der Platte');
    const f = await p.context().newPage();
    await f.goto(`${basis}/modell/getriebe_kette`, { waitUntil: 'networkidle' });
    await f.click('text=Punkt übernehmen: AP2_Stufe1');
    await f.waitForSelector('input[aria-label="Wert von s1.T"]');
    const wert = await f.inputValue('input[aria-label="Wert von s1.T"]');
    await f.close();
    if (wert !== '210.0593') throw new Error('Frage zeigt ' + wert);
    await ersetze(p, '210.0593', '205.0593');
    await warteSpeicher(p, /^gespeichert$/);
  }],
  ['4 Tippfehler in einer Formel: Unterstreichung, nicht gespeichert, Datei unverändert; behoben: gespeichert', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    const vorher = lies('getriebe_kette.wn');
    await ersetze(p, 'n2 = s1.n/s1.u', 'n2 = s1.n/s1.uu');
    await warteSpeicher(p, /^nicht gespeichert: \d+ Fehler$/);
    await p.waitForSelector('.editor .wn-eigen');
    const satz = await p.locator('.meldungszeile.eigen .satz').first().innerText();
    if (!satz) throw new Error('kein Satz im Meldungsfeld');
    if (lies('getriebe_kette.wn') !== vorher) throw new Error('Datei mit Fehler geschrieben');
    // Der Satz des Kerns steht auch an der Unterstreichung.
    const amText = await p.evaluate(() => {
      const r = document.querySelector('.editor .wn-eigen').getBoundingClientRect();
      return [r.x + 2, r.y + r.height / 2];
    });
    await p.mouse.move(amText[0], amText[1]);
    await p.waitForSelector('.cm-tooltip-lint', { timeout: 4000 });
    if (!(await p.locator('.cm-tooltip-lint').innerText()).includes(satz)) throw new Error('Satz fehlt an der Unterstreichung');
    await bild(p, 'tippfehler');
    await ersetze(p, 's1.uu', 's1.u');
    await warteSpeicher(p, /^gespeichert$/);
    if (lies('getriebe_kette.wn') !== vorher) throw new Error('Datei nach Beheben nicht wie vorher');
  }],
  ['4b Fehler im Code: das Bild bleibt; Fehler von außen: Hinweis auf den letzten guten Stand', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    await ersetze(p, 'n2 = s1.n/s1.u', 'n2 = s1.n/s1.uu');
    await warteSpeicher(p, /^nicht gespeichert/);
    await p.click('button.reiter-knopf[data-ansicht="ebene"]');
    await bildBereit(p);
    if (await p.locator(element('teil:s2')).count() !== 1) throw new Error('Bild verschwindet beim Tippfehler');
    await p.click('button.reiter-knopf[data-ansicht="code"]');
    await ersetze(p, 's1.uu', 's1.u');
    await warteSpeicher(p, /^gespeichert$/);
    const gut = lies('getriebe_kette.wn');
    fs.writeFileSync(datei('getriebe_kette.wn'), gut.replace('n2 = s1.n/s1.u', 'n2 = s1.n/s1.uu'));
    try {
      await p.waitForTimeout(1500);
      await p.goto(`${basis}/datei/getriebe_kette.wn`, { waitUntil: 'networkidle' });
      await bildBereit(p);
      const kopf = p.locator('.ebene-kopf .meldung.fehler');
      await kopf.waitFor({ timeout: 8000 });
      if (!(await kopf.innerText()).includes('letzte Stand ohne Fehler')) throw new Error('Hinweis: ' + await kopf.innerText());
      await bild(p, 'letzter_guter_stand');
      if (await p.locator(element('teil:s2')).count() !== 1) throw new Error('Bild fehlt beim letzten guten Stand');
    } finally {
      fs.writeFileSync(datei('getriebe_kette.wn'), gut);
      await p.waitForTimeout(1500);
    }
  }],
  ['5 Größe entfernen, die mehrere Blöcke nutzen: Meldungen im Feld, Klick springt zur Stelle', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn?ebene=Stufe&ansicht=code`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    const vorher = lies('getriebe_kette.wn');
    const zeile = vorher.split('\n').find(z => /^\s*quantity d1\s/.test(z));
    await ersetze(p, zeile + '\n', '');
    await warteSpeicher(p, /^nicht gespeichert/);
    await p.waitForSelector('.meldungszeile');
    const zahl = await p.locator('.meldungszeile').count();
    if (zahl < 1) throw new Error('keine Meldung');
    const ziel = Number(await p.locator('.meldungszeile button').last().getAttribute('data-zeile'));
    await p.locator('.meldungszeile button').last().click();
    await p.waitForTimeout(200);
    if (await zeileDerMarke(p) !== ziel) throw new Error(`Sprung auf ${await zeileDerMarke(p)}, erwartet ${ziel}`);
    if (lies('getriebe_kette.wn') !== vorher) throw new Error('Datei mit Fehler geschrieben');
    // Rückgängig im Editor stellt den Text wieder her und speichert.
    await p.evaluate(() => document.querySelector('[data-wn-editor]').wnEditor.focus());
    const antwort = p.waitForResponse(r => r.url().includes('text_setzen'));
    await p.keyboard.press('Control+z');
    await antwort;
    await warteSpeicher(p, /^gespeichert$/);
    if (await p.locator('.meldungszeile').count() !== 0) throw new Error('Meldungen bleiben stehen');
  }],
  ['6 Neue Datei anlegen, kleines Modell tippen, Frage stellen', async p => {
    if (fs.existsSync(datei('klein_neu.wn'))) throw new Error('klein_neu.wn gibt es schon: bitte eine frische Kopie');
    await p.goto(`${basis}/datei/getriebe_kette.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    await p.click('[data-dateiwahl]');
    await p.click('.dateiwahl button.neue-datei-knopf');
    await p.fill('input.neue-datei-name', 'klein_neu');
    await p.click('button.anlegen');
    await p.waitForURL(/\/datei\/klein_neu\.wn/);
    await editorBereit(p);
    if (!fs.existsSync(datei('klein_neu.wn'))) throw new Error('Datei nicht angelegt');
    await p.evaluate(() => document.querySelector('[data-wn-editor]').wnEditor.focus());
    const antwort = p.waitForResponse(r => r.url().includes('text_setzen'));
    await p.keyboard.type('quantity a [m] "Länge"\nquantity b [m] "Doppelte Länge"\nblock Doppelt: b = 2*a\npoint P: a = 3[m]\n');
    await antwort;
    await warteSpeicher(p, /^gespeichert$/);
    await p.waitForTimeout(300);
    if (!lies('klein_neu.wn').includes('block Doppelt')) throw new Error('Text nicht auf der Platte');
    if (await p.locator('.baum-datei[data-datei="klein_neu.wn"]').count() !== 1) throw new Error('neue Datei fehlt im Baum');
    await p.goto(`${basis}/modell/klein_neu?bekannt=a:3&gesucht=b`, { waitUntil: 'networkidle' });
    await ruhig(p);
    const ergebnis = await antwortText(p);
    if (!/^b = 6\b/m.test(ergebnis)) throw new Error('Antwort: ' + ergebnis.slice(0, 300));
  }],
  ['7 Bibliothek öffnen und eine Formel ändern: kette_mit_nutze rechnet neu', async p => {
    const frage = `${basis}/modell/kette_mit_nutze?bekannt=s1.m:0.003&bekannt=s1.z1:21&gesucht=s1.d1`;
    const f = await p.context().newPage();
    await f.goto(frage, { waitUntil: 'networkidle' });
    await ruhig(f);
    const vorher = (await antwortText(f)).split('\n')[0];
    await p.goto(`${basis}/datei/bibliothek/stufe.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    if (!(await p.locator('.baum-datei.offen').innerText()).includes('Stufe')) throw new Error('Baustein fehlt im Baum');
    await ersetze(p, 'd1 = m*z1', 'd1 = 2*m*z1');
    await warteSpeicher(p, /^gespeichert$/);
    await f.goto(frage, { waitUntil: 'networkidle' });
    await ruhig(f);
    const nachher = (await antwortText(f)).split('\n')[0];
    await f.close();
    if (vorher === nachher) throw new Error('kette_mit_nutze rechnet nicht neu: ' + nachher);
    await ersetze(p, 'd1 = 2*m*z1', 'd1 = m*z1');
    await warteSpeicher(p, /^gespeichert$/);
  }],
  ['7b Baustein der Bibliothek: Bild ohne Werte, die Verwendungen werden angeboten', async p => {
    await p.goto(`${basis}/datei/bibliothek/stufe.wn?ebene=Stufe`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    if (await p.locator('.ebene-svg text.wert').count() !== 0) throw new Error('Werte ohne Verwendung');
    const angebot = await p.locator('.ebene-kopf .verwendungen').innerText();
    if (!angebot.includes('kette_mit_nutze')) throw new Error('Angebot: ' + angebot);
    await p.locator('.ebene-kopf a.verwendung').first().click();
    await p.waitForURL(/kette_mit_nutze.*ort=/);
    await bildBereit(p);
  }],
  ['8 Zwei Fenster auf derselben Datei: Hinweis auf veralteten Stand, beide Knöpfe arbeiten', async p => {
    const adresse = `${basis}/datei/getriebe_kette.wn${CODE}`;
    await p.goto(adresse, { waitUntil: 'networkidle' });
    await editorBereit(p);
    const b = await p.context().newPage();
    await b.goto(adresse, { waitUntil: 'networkidle' });
    await editorBereit(b);
    // Fenster 2 tippt einen Fehler (nichts gespeichert), Fenster 1 speichert.
    await ersetze(b, 'sigHzul = 1200', 'sigHzul = 1200 +');
    await warteSpeicher(b, /^nicht gespeichert/);
    await ersetze(p, 'x_max = 1.5', 'x_max = 1.4');
    await warteSpeicher(p, /^gespeichert$/);
    // Fenster 2 erfährt vom neuen Stand (Abfrage oder Tippen) und zeigt den Hinweis.
    await ersetze(b, 'sigHzul = 1200 +', 'sigHzul = 1100');
    await b.waitForSelector('.veraltet-hinweis', { timeout: 8000 });
    // "neu laden": Text von Fenster 1.
    await b.click('.veraltet-hinweis button.neu-laden');
    await warteSpeicher(b, /^gespeichert$/);
    if (!(await text(b)).includes('x_max = 1.4')) throw new Error('neu laden zeigt nicht den neuen Text');
    // Noch einmal: Fenster 2 tippt, Fenster 1 speichert, Fenster 2 behält seinen Text.
    await ersetze(b, 'sigHzul = 1200', 'sigHzul = 1200 +');
    await warteSpeicher(b, /^nicht gespeichert/);
    await ersetze(p, 'x_max = 1.4', 'x_max = 1.5');
    await warteSpeicher(p, /^gespeichert$/);
    await ersetze(b, 'sigHzul = 1200 +', 'sigHzul = 1100');
    await b.waitForSelector('.veraltet-hinweis', { timeout: 8000 });
    await b.click('.veraltet-hinweis button.behalten');
    await warteSpeicher(b, /^gespeichert$/);
    const platte = lies('getriebe_kette.wn');
    if (!platte.includes('sigHzul = 1100') || !platte.includes('x_max = 1.4')) throw new Error('behaltener Text nicht gespeichert');
    await ersetze(b, 'sigHzul = 1100', 'sigHzul = 1200');
    await ersetze(b, 'x_max = 1.4', 'x_max = 1.5');
    await warteSpeicher(b, /^gespeichert$/);
    await b.close();
  }],
  ['9 Datei von außen ändern: das Fenster zeigt den neuen Text', async p => {
    await p.goto(`${basis}/datei/kraft.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    const alt = lies('kraft.wn');
    fs.writeFileSync(datei('kraft.wn'), alt.replace('m = 2,', 'm = 4,'));
    await p.waitForFunction(() => document.querySelector('[data-wn-editor]').wnEditor.state.doc.toString().includes('m = 4,'), null, { timeout: 8000 });
    if (await speicher(p) !== 'gespeichert') throw new Error('Zustand nach Änderung von außen: ' + await speicher(p));
  }],
  ['12 Datei mit \\r\\n und Tabulatoren: nach einer Änderung bleibt alles andere gleich', async p => {
    const roh = '# Zeilenenden\r\nquantity a\t[m]\t"Länge"\r\nquantity b\t[m]\t"Breite"\r\nblock Fläche:\tb = 2*a\r\npoint P:\ta = 3\r\n';
    fs.writeFileSync(datei('zeilenenden.wn'), roh);
    await p.waitForTimeout(1500);
    await p.goto(`${basis}/datei/zeilenenden.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    await ersetze(p, 'a = 3', 'a = 4');
    await warteSpeicher(p, /^gespeichert$/);
    const neu = lies('zeilenenden.wn');
    if (neu !== roh.replace('a = 3', 'a = 4')) throw new Error('Datei anders als erwartet: ' + JSON.stringify(neu));
  }],
  ['10 Vorwahl Fragen am Kran: Frage links, Antwort im Kopf und rechts, Verlauf unten, Ebene mit Frage in der Mitte, Rechenweg als Reiter; alte Adresse gleich', async p => {
    const VORGABEN = 'bekannt=Q:10000&bekannt=L:22&bekannt=HK:1&bekannt=v_h:0.13&bekannt=H_max:2'
      + '&bekannt=R_zul:80000&bekannt=h:1&bekannt=b:0.5&bekannt=t_w:0.005757585914120929'
      + '&bekannt=t_f:0.0058645107948606685&bekannt=a:2&bekannt=sig_y:235000000'
      + '&bekannt=n_R:1.0849336447381461&bekannt=D_R:0.4';
    const frage = `${VORGABEN}&gesucht=eta_sig&gesucht=m_ges&start=Beispielkran&verlauf=m_ges:Q&faktoren=0.5:2`;
    const fertig = async () => {
      await p.waitForFunction(() => {
        const kopf = document.querySelector('.ergebniskopf .kopf-werte')?.innerText || '';
        const t = (document.querySelector('[data-feld="rechts"]')?.innerText || '') + (document.querySelector('[data-feld="unten"]')?.innerText || '');
        return /\d/.test(kopf) && !/Rechne/.test(t) && !document.querySelector('.kopf-zustand.rechnet');
      }, null, { timeout: 15000 });
      await ruhig(p);
    };
    // Aus Bauen über die Vorwahl: die Frage der Adresse geht mit.
    await p.goto(`${basis}/datei/kran_frueh.wn?${frage}`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    await p.click('.vorwahl a[data-vorwahl="fragen"]');
    await p.waitForURL(/\/modell\/kran_frueh\?/);
    await fertig();
    if (await p.locator('[data-feld="links"] table.gewaehlt').count() !== 1) throw new Error('Frage nicht links');
    if (await p.locator('.ergebniskopf .kopf-wert').count() !== 2) throw new Error('Antwort nicht im Kopf');
    if (await p.locator('[data-feld="rechts"] [data-werkzeug]').count() < 3) throw new Error('Werkzeuge der Antwort nicht rechts');
    if (await p.locator('[data-feld="unten"] .verlauf-svg polyline.modell').count() < 1) throw new Error('Verlauf nicht unten');
    if (!(await p.locator('[data-feld="mitte"] button.reiter-knopf.aktiv').innerText()).includes('Ebene')) throw new Error('Mitte nicht auf der Ebene');
    await p.waitForSelector('[data-feld="mitte"] .ebene-svg.mit-frage .knoten.gesucht', { timeout: 15000 });
    if (await p.locator('[data-feld="mitte"] .ebene-svg .knoten.abseits').count() < 1) throw new Error('Ebene: nichts außerhalb der Frage blass');
    await p.click('[data-feld="mitte"] button[data-ansicht="frage"]');
    await p.waitForSelector('[data-feld="mitte"] .frage-bild svg g.block', { timeout: 15000 });
    if (await p.locator('[data-feld="mitte"] .frage-bild svg g.block').count() < 5) throw new Error('Rechenweg fehlt');
    await bild(p, 'fragen_kran');
    const antwort = await antwortText(p);
    // Die alte Adresse aus frueh.js: dieselbe Antwort an denselben Plätzen.
    await p.goto(`${basis}/modell/kran_frueh?${frage}`, { waitUntil: 'networkidle' });
    await fertig();
    if (await antwortText(p) !== antwort) throw new Error('alte Adresse gibt eine andere Antwort');
    if (await p.locator('[data-feld="unten"] .verlauf-svg polyline.modell').count() < 1) throw new Error('alte Adresse: Verlauf fehlt');
    // Zurück nach Bauen: Ebene in der Mitte, Eigenschaften rechts.
    await p.click('.vorwahl a[data-vorwahl="bauen"]');
    await p.waitForURL(/\/datei\/kran_frueh\.wn/);
    await bildBereit(p);
    if (!(await p.locator('[data-feld="rechts"] .feld-titel').innerText()).includes('Eigenschaften')) throw new Error('rechts nicht Eigenschaften');
  }],
  ['Beschriftung: kein Name breiter als sein Kasten (Kette, Stufe, Kran, Katalog, Messgerät)', async p => {
    const seiten = ['getriebe_kette.wn', 'getriebe_kette.wn?ebene=Stufe', 'kran_frueh.wn', 'kran_katalog.wn', 'messgeraet_nachweise.wn'];
    for (const s of seiten) {
      await p.goto(`${basis}/datei/${s}`, { waitUntil: 'networkidle' });
      await bildBereit(p);
      const zu_breit = await p.evaluate(() => {
        const aus = [];
        for (const g of document.querySelectorAll('.ebene-svg g[data-element]')) {
          const formen = [...g.querySelectorAll('rect, polygon, ellipse')].filter(e => !e.classList.contains('innen'));
          if (!formen.length) continue;
          const links = Math.min(...formen.map(e => e.getBBox().x));
          const rechts = Math.max(...formen.map(e => { const b = e.getBBox(); return b.x + b.width; }));
          for (const t of g.querySelectorAll('text')) {
            if (t.classList.contains('wert') || t.classList.contains('beschreibung') || t.closest('g.auswahl')) continue;
            const b = t.getBBox();
            if (b.x < links - 0.5 || b.x + b.width > rechts + 0.5) aus.push(`${g.dataset.element}: "${t.textContent}" ${b.width.toFixed(0)} > ${(rechts - links).toFixed(0)}`);
          }
        }
        return aus;
      });
      if (zu_breit.length) throw new Error(`${s}: ${zu_breit.join('; ')}`);
    }
  }],
  ['11 Auswahl Bild und Code über die Adresse, auch nach Neuladen; Werte an s2 anders als an s1', async p => {
    const stufe = `${basis}/datei/getriebe_kette.wn?ebene=Stufe&${FRAGE_KETTE}`;
    await p.goto(`${stufe}&ort=s2`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    await p.waitForSelector(`${element('groesse:sigH1')} text.wert`, { state: 'attached' });
    const an2 = await wertAn(p, 'groesse:sigH1');
    if (!(await p.locator('.ebene-kopf .werte-von').innerText()).includes('Ort s2')) throw new Error('Ort der Werte fehlt');
    // Lesbar eingepasst passt die Stufe nicht ganz ins Feld: das ganze Bild zeigen.
    await p.click('[data-feld="mitte"] button[data-ganz]');
    await p.click(element('groesse:sigH1'));
    await p.waitForURL(/element=groesse%3AsigH1|element=groesse:sigH1/);
    const eig = p.locator('.eigenschaft[data-eigenschaft="groesse:sigH1"]');
    await eig.waitFor();
    if (!(await eig.innerText()).includes('Beschreibung')) throw new Error('Eigenschaften ohne Beschreibung');
    await p.click('button.reiter-knopf[data-ansicht="code"]');
    await editorBereit(p);
    await p.waitForTimeout(300);
    const zeile = await p.evaluate(() => {
      const v = document.querySelector('[data-wn-editor]').wnEditor;
      return v.state.doc.lineAt(v.state.selection.main.head).text.trim();
    });
    if (!zeile.startsWith('quantity sigH1')) throw new Error('Code steht auf: ' + zeile);
    // Zurück: die Schreibmarke im Code wählt das Element im Bild.
    await waehle(p, 'quantity d1');
    await p.click('button.reiter-knopf[data-ansicht="ebene"]');
    await p.waitForURL(/element=groesse(%3A|:)d1/);
    await p.reload({ waitUntil: 'networkidle' });
    await bildBereit(p);
    await p.waitForSelector(`${element('groesse:d1')}.gewaehlt`);
    await p.locator('.eigenschaft[data-eigenschaft="groesse:d1"]').waitFor();
    // Dieselbe Frage am Ort s1.
    await p.goto(`${stufe}&ort=s1`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    await p.waitForSelector(`${element('groesse:sigH1')} text.wert`, { state: 'attached' });
    const an1 = await wertAn(p, 'groesse:sigH1');
    if (an1 === an2) throw new Error(`gleiche Werte an s1 und s2: ${an1}`);
  }],
  ['Schalter: Blöcke und innere Größen ausblenden, über die Adresse', async p => {
    await p.goto(`${basis}/datei/getriebe_kette.wn?ebene=Stufe`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    // Ausgeblendete Elemente bleiben im Bild, mit der Klasse "weg".
    const bloecke = () => p.locator('.ebene-svg g[data-element^="block:"]:not(.weg)').count();
    const groessen = () => p.locator('.ebene-svg g[data-element^="groesse:"]:not(.weg)').count();
    const [b0, g0] = [await bloecke(), await groessen()];
    if (b0 === 0) throw new Error('keine Blöcke im Bild');
    await p.click('input[data-schalter="bloecke"]');
    await p.waitForURL(/bloecke=aus/);
    await p.waitForFunction(() => !document.querySelector('.ebene-svg g[data-element^="block:"]:not(.weg)'));
    await p.click('input[data-schalter="innen"]');
    await p.waitForURL(/innen=aus/);
    await p.waitForFunction(n => document.querySelectorAll('.ebene-svg g[data-element^="groesse:"]:not(.weg)').length < n, g0);
  }],
  ['Hinweis im Code: "Nutzlast" beim Überfahren von Q am Kran', async p => {
    await p.goto(`${basis}/datei/kran_frueh.wn${CODE}`, { waitUntil: 'networkidle' });
    await editorBereit(p);
    await p.evaluate(() => {
      const v = document.querySelector('[data-wn-editor]').wnEditor;
      const i = v.state.doc.toString().indexOf('scaling m_K * Q^') + 'scaling m_K * '.length;
      v.dispatch({ scrollIntoView: true, selection: { anchor: i } });
    });
    await p.waitForTimeout(200);
    const k = await p.evaluate(() => {
      const v = document.querySelector('[data-wn-editor]').wnEditor;
      const i = v.state.selection.main.head;
      const c = v.coordsAtPos(i);
      return [c.left + 3, (c.top + c.bottom) / 2];
    });
    await p.mouse.move(k[0], k[1]);
    await p.waitForSelector('.wn-hinweis', { timeout: 4000 });
    const hinweis = await p.locator('.wn-hinweis').innerText();
    if (!hinweis.includes('Nutzlast') || !hinweis.includes('kg')) throw new Error('Hinweis: ' + hinweis);
  }],
  ['Hinweis im Bild: "Nutzlast" beim Überfahren von Q am Kran', async p => {
    await p.goto(`${basis}/datei/kran_frueh.wn`, { waitUntil: 'networkidle' });
    await bildBereit(p);
    await p.hover(element('groesse:Q'));
    await p.waitForSelector('.ebene-hinweis', { timeout: 4000 });
    const hinweis = await p.locator('.ebene-hinweis').innerText();
    if (!hinweis.includes('Nutzlast') || !hinweis.includes('kg')) throw new Error('Hinweis: ' + hinweis);
  }],
];

(async () => {
  const browser = await chromium.launch();
  const kontext = await browser.newContext({ viewport: { width: 1400, height: 900 } });
  const fehler = [];
  kontext.on('page', s => {
    // Verlassen mit ungespeichertem Text fragt der Browser nach; die Folgen gehen weiter.
    s.on('dialog', d => d.accept());
    s.on('pageerror', e => fehler.push(`${s.url()}: ${e.message}`));
    s.on('console', m => { if (m.type() === 'error') fehler.push(`${s.url()}: ${m.text()}`); });
  });
  let gescheitert = 0;
  for (const [name, folge] of FOLGEN.filter(([n]) => !nur || n.split(' ')[0] === nur)) {
    const p = await kontext.newPage();
    // Jede Folge beginnt ohne gemerkte Entwürfe einer früheren Folge.
    await p.goto(basis, { waitUntil: 'domcontentloaded' });
    await p.evaluate(() => localStorage.clear());
    const vorher = fehler.length;
    try {
      await folge(p);
      if (fehler.length > vorher) throw new Error('Konsole: ' + fehler.slice(vorher).join(' | '));
      console.log(`ok    ${name}`);
    } catch (e) {
      gescheitert++;
      console.log(`FEHLER ${name}: ${e.message.split('\n')[0]}`);
      await p.screenshot({ path: `bauen-fehler-${name.split(' ')[0]}.png` }).catch(() => {});
    }
    await p.close();
  }
  await browser.close();
  process.exit(gescheitert ? 1 : 0);
})();
