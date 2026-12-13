// Vervollständigen in Formelfeldern der Oberfläche (Eigenschaften, neuer Block, Zusatzblock
// der Frage): dieselben Vorschläge wie im Code-Editor, ohne CodeMirror.
//
// Ein Feld (`input` oder `textarea`) mit `data-wn-formel` bekommt die Liste. Der Server
// (/api/formel_vorschlaege) setzt die Zeile des Felds an ihren Platz in der Datei und fragt
// dort wie der Editor. Das Feld nennt dazu:
//   data-datei  die Datei des Bilds
//   data-ebene  leer für die oberste Ebene, sonst der Name des Bausteins
//   data-block  der Block, dessen Inhalt das Feld ist (leer: die Formel eines neuen
//               Blocks); ohne das Merkmal ist das Feld `Name: Formel` eines neuen Blocks
// In einem mehrzeiligen Feld schlägt nur die erste Zeile vor (die Kopfzeile des Blocks).
//
// Übernehmen setzt den Wert und schickt ein `input`-Ereignis, damit die Oberfläche ihn
// sieht. Solange die Liste offen ist, gehören Pfeile, Eingabe, Tab und Escape ihr.

const WARTEN_MS = 120;
const HOECHSTENS = 60;

// Zeichen (wie der Kern zählt) in UTF-16-Einheiten (wie das Feld zählt) und zurück.
const utf16Bis = (text, zeichen) => Array.from(text).slice(0, Math.max(0, zeichen)).join("").length;
const zeichenBis = (text, utf16) => Array.from(text.slice(0, utf16)).length;

let offen = null; // { feld, liste, wahl, von, bis, dom }
let nr = 0;
let messer = null;

function schliessen() {
  if (!offen) return;
  offen.dom.remove();
  offen = null;
}

// Wie CodeMirror: erst Treffer am Anfang, dann irgendwo; sonst die Reihenfolge des Kerns.
function gefiltert(liste, wort) {
  const w = wort.toLowerCase();
  const rest = liste.filter((v) => v.text !== wort);
  if (!w) return rest.slice(0, HOECHSTENS);
  const vorne = rest.filter((v) => v.text.toLowerCase().startsWith(w));
  const drin = rest.filter((v) => !v.text.toLowerCase().startsWith(w) && v.text.toLowerCase().includes(w));
  return vorne.concat(drin).slice(0, HOECHSTENS);
}

// Wo die Schreibmarke im Feld steht (für die Lage der Liste), grob über die Textbreite.
function markeX(feld, text) {
  if (!messer) messer = document.createElement("canvas").getContext("2d");
  const s = getComputedStyle(feld);
  messer.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
  const links = parseFloat(s.paddingLeft) + parseFloat(s.borderLeftWidth);
  return links + messer.measureText(text).width - feld.scrollLeft;
}

function zeige(feld, liste, von, bis, vorText) {
  schliessen();
  if (liste.length === 0) return;
  const dom = document.createElement("ul");
  dom.className = "wn-formelliste";
  dom.setAttribute("role", "listbox");
  liste.forEach((v, i) => {
    const li = document.createElement("li");
    li.setAttribute("role", "option");
    li.dataset.nr = String(i);
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = v.text;
    li.append(name);
    if (v.info) {
      const info = document.createElement("span");
      info.className = "info";
      info.textContent = v.info;
      li.append(info);
    }
    // Auf mousedown, damit das Feld den Fokus behält.
    li.addEventListener("mousedown", (e) => {
      e.preventDefault();
      if (offen) {
        offen.wahl = i;
        uebernehmen();
      }
    });
    dom.append(li);
  });
  document.body.append(dom);
  const r = feld.getBoundingClientRect();
  const x = Math.min(r.left + Math.max(0, markeX(feld, vorText)), window.innerWidth - dom.offsetWidth - 8);
  dom.style.left = `${Math.max(4, x)}px`;
  // In einem mehrzeiligen Feld unter der ersten Zeile, sonst unter dem Feld.
  let unten = r.bottom + 2;
  if (feld.tagName === "TEXTAREA") {
    const s = getComputedStyle(feld);
    const zeile = parseFloat(s.lineHeight) || parseFloat(s.fontSize) * 1.3;
    unten = Math.min(unten, r.top + parseFloat(s.borderTopWidth) + parseFloat(s.paddingTop) + zeile - feld.scrollTop + 2);
  }
  dom.style.top = unten + dom.offsetHeight > window.innerHeight && r.top > dom.offsetHeight
    ? `${r.top - dom.offsetHeight - 2}px`
    : `${unten}px`;
  offen = { feld, liste, wahl: 0, von, bis, dom };
  markiere();
}

function markiere() {
  if (!offen) return;
  for (const li of offen.dom.children) {
    const an = Number(li.dataset.nr) === offen.wahl;
    li.classList.toggle("gewaehlt", an);
    li.setAttribute("aria-selected", an ? "true" : "false");
    if (an) li.scrollIntoView({ block: "nearest" });
  }
}

function uebernehmen() {
  if (!offen) return;
  const { feld, liste, wahl, von, bis } = offen;
  const v = liste[wahl];
  schliessen();
  if (!v) return;
  const wert = feld.value;
  feld.value = wert.slice(0, von) + v.text + wert.slice(bis);
  const marke = von + v.text.length;
  feld.setSelectionRange(marke, marke);
  feld.dispatchEvent(new Event("input", { bubbles: true }));
}

async function frage(feld, ausdruecklich) {
  const marke = feld.selectionStart ?? feld.value.length;
  if (feld.selectionEnd !== marke) return schliessen();
  const wert = feld.value;
  // Nur die erste Zeile eines mehrzeiligen Felds.
  const zeilenende = wert.indexOf("\n");
  if (zeilenende !== -1 && marke > zeilenende) return schliessen();
  const zeile = zeilenende === -1 ? wert : wert.slice(0, zeilenende);
  const davor = zeile.slice(0, marke);
  const wort = /[\p{L}\p{N}_]+$/u.exec(davor);
  const nachPunkt = /[\p{L}\p{N}_]\.$/u.test(davor);
  if (!ausdruecklich && !wort && !nachPunkt) return schliessen();
  const datei = feld.dataset.datei;
  if (!datei) return schliessen();
  const meine = ++nr;
  let antwort = null;
  try {
    const r = await fetch("/api/formel_vorschlaege", {
      method: "POST",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      body: JSON.stringify({
        anfrage: {
          datei,
          ebene: feld.dataset.ebene ? { Baustein: feld.dataset.ebene } : "Oberste",
          block: "block" in feld.dataset ? feld.dataset.block : null,
          text: zeile,
          spalte: zeichenBis(zeile, marke) + 1,
        },
      }),
    });
    antwort = r.ok ? await r.json() : null;
  } catch {
    antwort = null;
  }
  // Nur die Antwort auf die letzte Frage, und nur, wenn das Feld noch dasselbe zeigt.
  if (meine !== nr || document.activeElement !== feld || feld.value !== wert || feld.selectionStart !== marke) return;
  if (!antwort || !Array.isArray(antwort.liste)) return schliessen();
  const von = utf16Bis(zeile, antwort.spalte - 1);
  if (von > marke) return schliessen();
  zeige(feld, gefiltert(antwort.liste, zeile.slice(von, marke)), von, marke, zeile.slice(0, von));
}

let warten = null;
const spaeter = (feld) => {
  clearTimeout(warten);
  warten = setTimeout(() => frage(feld, false), WARTEN_MS);
};

const formelfeld = (z) => z instanceof HTMLElement && z.matches("input[data-wn-formel], textarea[data-wn-formel]");

document.addEventListener("input", (e) => {
  if (!formelfeld(e.target) || !e.isTrusted) return;
  spaeter(e.target);
}, true);

// Vor den Tasten der Oberfläche (Eingabe übernimmt dort die Formel): darum in der
// Fangphase am Dokument.
document.addEventListener("keydown", (e) => {
  if (!formelfeld(e.target)) return;
  if (e.key === " " && (e.ctrlKey || e.metaKey)) {
    e.preventDefault();
    frage(e.target, true);
    return;
  }
  if (!offen || offen.feld !== e.target) return;
  const weg = () => {
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
  };
  const n = offen.liste.length;
  switch (e.key) {
    case "ArrowDown":
      weg();
      offen.wahl = (offen.wahl + 1) % n;
      markiere();
      break;
    case "ArrowUp":
      weg();
      offen.wahl = (offen.wahl - 1 + n) % n;
      markiere();
      break;
    case "PageDown":
      weg();
      offen.wahl = Math.min(n - 1, offen.wahl + 8);
      markiere();
      break;
    case "PageUp":
      weg();
      offen.wahl = Math.max(0, offen.wahl - 8);
      markiere();
      break;
    case "Enter":
    case "Tab":
      if (e.ctrlKey || e.metaKey || e.shiftKey) return schliessen();
      weg();
      uebernehmen();
      break;
    case "Escape":
      weg();
      schliessen();
      break;
    case "ArrowLeft":
    case "ArrowRight":
    case "Home":
    case "End":
      schliessen();
      break;
    default:
  }
}, true);

document.addEventListener("focusout", (e) => {
  if (offen && e.target === offen.feld) schliessen();
}, true);
document.addEventListener("scroll", (e) => {
  if (offen && !offen.dom.contains(e.target)) schliessen();
}, true);
window.addEventListener("resize", schliessen);
