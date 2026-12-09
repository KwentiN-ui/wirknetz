// Klickfolgen zum Verlauf auf der Arbeitsseite gegen einen laufenden Server (nicht Teil
// der CI).
//
//   ./starten.sh --adresse 127.0.0.1:3000 &
//   target/release/wirknetz-server --modelle pruefung/modelle --adresse 127.0.0.1:3001 &
//   node pruefung/verlauf.js http://127.0.0.1:3000 http://127.0.0.1:3001
//
// Der zweite Server trägt das Faltenmodell aus pruefung/modelle; ohne ihn entfällt die
// Folge zum früh endenden Verlauf (mit Hinweis).
// Jede Folge startet auf Frage A von messgeraet_nachweise und verlangt: keine Panik, kein
// Seitenfehler, am Ende den erwarteten Text im Antwortbereich und die erwartete Adresse.
const { chromium } = require('playwright');
const { antwortText, ruhig, fehlerText, verlaufUeber } = require('./hilfe');

const basis = process.argv[2] || 'http://127.0.0.1:3000';
const falteBasis = process.argv[3];
const FRAGE_A = `${basis}/modell/messgeraet_nachweise?bekannt=S:50e3&bekannt=L:0.2&bekannt=c:0.01`
  + '&bekannt=b:0.076&bekannt=h:0.0133&bekannt=E:210e9&bekannt=rho:7850'
  + '&bekannt=sig_zul:250e6&bekannt=b_min:0.030&gesucht=eps&gesucht=N'
  + '&nachweis=Spannungsnachweis&start=Bezug';

// Seit M18 B5 steht der Verlauf in der unteren Zeile der Werkbank, die Antwort rechts;
// geprüft wird beides zusammen.
// Zeile "über x" unter der Tabelle der gesuchten Größe wählen.
async function zeile(p, gesucht, ueber) {
  // Seit Revision 2: der Eingang in der Einfluss-Matrix wählt die x-Achse; alle Gesuchten
  // erscheinen als Streifen.
  await verlaufUeber(p, ueber);
}
function adresse(p, soll) {
  const ist = new URL(p.url()).searchParams.get('verlauf');
  if (ist !== soll) throw new Error(`verlauf=${ist} statt ${soll}`);
}
async function bild(p, gesucht, ueber) {
  const t = await antwortText(p);
  if (!new RegExp(`Über ${ueber}`).test(t)) throw new Error(`Verlauf über ${ueber} fehlt`);
  const titel = await p.locator('.streifen-titel .zeichen').allTextContents();
  if (!titel.includes(gesucht)) throw new Error(`kein Streifen für ${gesucht}: ${titel}`);
}

// [Name, Folge, erwarteter Text im Antwortbereich]
const FOLGEN = [
  ['eps über S wählen', async p => {
    await zeile(p, 'eps', 'S'); adresse(p, 'eps:S'); await bild(p, 'eps', 'S');
  }, /Spannungsnachweis: Auslastung 1 bei Faktor 1,197 \(S = 598[0-9]0\); erste Näherung 1,196/],
  ['… andere Zeile: eps über h', async p => {
    await zeile(p, 'eps', 'S'); await zeile(p, 'eps', 'h'); adresse(p, 'eps:h'); await bild(p, 'eps', 'h');
  }, /Spannungsnachweis: Auslastung 1 bei Faktor 0,911/],
  ['… nur N gewählt: ein Streifen für N über S', async p => {
    await zeile(p, 'eps', 'S');
    await p.locator('.kopf-wert', { has: p.locator('.zeichen:text-is("N")') }).click(); await ruhig(p);
    adresse(p, 'eps:S'); await bild(p, 'N', 'S');
    if (await p.locator('.streifen').count() !== 1) throw new Error('mehr als ein Streifen');
  }, /Über S/],
  ['Frage ändern: Nachweis entfernen, der Verlauf bleibt stehen', async p => {
    await zeile(p, 'eps', 'S');
    await p.click('button:has-text("Entfernen") >> nth=-1');
    await p.waitForTimeout(600); await ruhig(p);
    if (await p.locator('.verlauf-bild').count() < 1) throw new Error('Bild nach geänderter Frage weg');
  }, /eps = /],
  ['Neu laden behält die Wahl', async p => {
    await zeile(p, 'eps', 'S'); await zeile(p, 'eps', 'h');
    await p.reload(); await ruhig(p); adresse(p, 'eps:h'); await bild(p, 'eps', 'h');
  }, /Über h/],
  ['Schließen', async p => {
    await zeile(p, 'eps', 'S'); await p.click('.verlauf-kopf a:text-is("schließen")'); await ruhig(p);
    adresse(p, null);
    if (await p.locator('.verlauf').count() !== 0) throw new Error('Verlauf nicht geschlossen');
  }, /Für einen Verlauf eine bekannte Größe wählen/],
  ['Ohne Einfluss: Fehler statt Bild, dann andere Zeile', async p => {
    await p.goto(`${FRAGE_A}&verlauf=eps:rho`); await ruhig(p);
    if (await p.locator('.verlauf .meldung.fehler').count() !== 1) throw new Error('Fehlermeldung fehlt');
    await zeile(p, 'eps', 'S'); await bild(p, 'eps', 'S');
  }, /Über S/],
];
if (falteBasis) {
  FOLGEN.push(['Früh endend auf beiden Seiten (Falte)', async p => {
    await p.goto(`${falteBasis}/modell/falte?bekannt=a:2&bekannt=lim:2&gesucht=y&nachweis=N&start=Start&verlauf=y:a`, { timeout: 60000 }); await ruhig(p);
    adresse(p, 'y:a'); await bild(p, 'y', 'a');
    const t = await antwortText(p);
    if (!/Nach oben endet der Lösungsast bei Faktor 2,\d+, vor Faktor/.test(t)) throw new Error('Ast-Ende oben fehlt');
    if (/Falte/.test(t)) throw new Error('"Falte" im Text');
    if (!/Nach unten .*, weil y den unteren Rand seines Bereichs erreicht/.test(t)) throw new Error('Ende unten mit Grund fehlt');
    const punkte = (await p.locator('.verlauf-bild polyline.modell').getAttribute('points')).split(' ').length;
    if (punkte < 150) throw new Error(`nur ${punkte} Punkte in der Kurve`);
    if (await p.locator('.verlauf-zahlen tbody tr').count() > 41) throw new Error('Tabelle über 41 Zeilen');
    if (await p.locator('.verlauf-bild g.ende').count() !== 2) throw new Error('zwei Enden im Bild erwartet');
  }, /jede \d+\. Zeile/]);
} else {
  console.log('Hinweis: ohne zweiten Server (pruefung/modelle) entfällt die Folge zur Falte.');
}

(async () => {
  const b = await chromium.launch();
  let fehlgeschlagen = 0;
  for (const [name, folge, erwartet] of FOLGEN) {
    const p = await b.newPage({ viewport: { width: 1400, height: 1000 } });
    const probleme = [];
    p.on('pageerror', e => probleme.push('Seitenfehler: ' + e.message));
    p.on('console', m => { if (m.type() === 'error') probleme.push('Konsole: ' + m.text().split('\n').slice(0, 2).join(' ')); });
    p.setDefaultTimeout(8000);
    try {
      await p.goto(FRAGE_A);
      await ruhig(p);
      await folge(p);
      const text = await antwortText(p);
      if (!erwartet.test(text)) probleme.push('erwartet ' + erwartet + ', steht: ' + text.slice(0, 300).replace(/\n/g, ' | '));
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
