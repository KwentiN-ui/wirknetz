// Codeansicht von wirknetz: CodeMirror 6 an einem Element, angesprochen nur über
// DOM-Ereignisse, damit die App ohne eigene JS-Bindung auskommt. Die Desktop-App ruft ihn
// über app.js (fragt Rust über den Kanal von Dioxus): `erzeuge(gast, umgebung)` mit
// umgebung = { frage(endpunkt, anfrage) → Promise<Antwort|null>, englisch() → bool }.
//
// Ereignisse vom Editor an das Gastelement (detail):
//   wn-bereit      ""                       Editor steht (gast.wnEditor ist gesetzt)
//   wn-pause       Text                     Tipp-Pause nach einer Änderung: der ganze Text
//   wn-marke       "Zeile"                  Schreibmarke auf neuer Zeile (ab 1, als Text)
//   wn-umbenennen  "Zeile\tSpalte\tAlt\tNeu" F2: den Namen an der Stelle umbenennen (Spalte
//                                           ab 1 in Zeichen), in allen Dateien
// Ereignisse an das Gastelement, auf die der Editor hört (detail als JSON-Text):
//   wn-text        {text, behalten}         ganzer Text; behalten: Schreibmarke halten
//   wn-meldungen   [{von, bis, art, satz}]  Unterstreichungen (UTF-16 im Dokument)
//   wn-woerter     {name: hinweis}          Hinweise beim Überfahren von Namen
//   wn-springe     {zeile}                  zur Zeile springen, sie zeigen, Fokus
//   wn-einfuegen   {text}                   Text an der Schreibmarke einfügen, auf eigener
//                                           Zeile, wenn die Zeile nicht leer ist
//   wn-formatieren ""                       den Text formatieren
//   wn-metadaten   {zu}                     Platz und Metadaten einklappen (`@…`, `{…}`) oder zeigen
//
// Formatiert wird beim Verlassen des Editors, mit Strg+S (speichert danach sofort) und mit
// Umschalt+Alt+F; die Ersetzungen holt der Editor über umgebung.frage (editor_formatieren).
// Nicht bei jeder Tipp-Pause: sonst verschwänden beim Tippen Leerzeichen.
//
// Vorschläge beim Tippen, Kärtchen beim Überfahren, Korrekturen an den Meldungen und das
// Formatieren holt der Editor selbst über umgebung.frage (editor_vorschlaege,
// editor_auskunft, editor_korrekturen, editor_formatieren; in Rust beantwortet), für
// die Datei in data-datei des Gastelements. Der Kern
// zählt Spalten in Zeichen, CodeMirror in UTF-16: umgerechnet wird hier.
//
// Signaturhilfe wie in VS Code: Steht die Marke in der offenen Klammer einer eingebauten
// Funktion, zeigt ein Kärtchen über der Zeile die Formen der Funktion mit dem Argument an der
// Marke und seiner Beschreibung (aus editor_vorschlaege, Feld signatur); die Vorschläge
// nennen dann, was zum Argument passt. Eine Funktion kommt mit ihren Klammern, die Marke
// dazwischen.
//
// Zeilenenden: Der Text behält die Zeilenenden der Datei (\r\n oder \n), weil der Editor
// mit dem Trenner der Datei liest und schreibt.

import { EditorState, EditorSelection, Compartment, StateField, StateEffect } from "@codemirror/state";
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  drawSelection,
  hoverTooltip,
  showTooltip,
  Decoration,
  WidgetType,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentMore, indentLess } from "@codemirror/commands";
import { StreamLanguage, syntaxHighlighting, HighlightStyle, indentUnit, indentOnInput } from "@codemirror/language";
import { autocompletion, completionKeymap, acceptCompletion, closeBrackets, closeBracketsKeymap, startCompletion } from "@codemirror/autocomplete";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { setDiagnostics, lintGutter } from "@codemirror/lint";
import { tags } from "@lezer/highlight";
import { metaBereiche } from "./metadaten.js";

const PAUSE_MS = 400;

const TABWEITE = 4;

// Tab fügt an der Schreibmarke Leerzeichen bis zur nächsten Tabstelle ein (die Modelle
// sind mit Leerzeichen ausgerichtet); nur eine Auswahl über mehrere Zeilen rückt die
// Zeilen ein. Shift+Tab rückt die Zeilen aus.
function tabEinfuegen(view) {
  const { state } = view;
  if (state.readOnly) return false;
  const mehrzeilig = state.selection.ranges.some(
    (r) => state.doc.lineAt(r.from).number !== state.doc.lineAt(r.to).number,
  );
  if (mehrzeilig) return indentMore(view);
  view.dispatch(
    state.changeByRange((r) => {
      const zeile = state.doc.lineAt(r.from);
      const spalte = r.from - zeile.from;
      const leer = " ".repeat(TABWEITE - (spalte % TABWEITE));
      return {
        changes: { from: r.from, to: r.to, insert: leer },
        range: EditorSelection.cursor(r.from + leer.length),
      };
    }),
    { scrollIntoView: true, userEvent: "input" },
  );
  return true;
}
const tabTasten = [
  { key: "Tab", run: tabEinfuegen, shift: indentLess },
];

// Schlüsselwörter: die Liste kommt vom Kern (editor_schluessel); bis sie da ist, gilt diese Grundliste. Zeilenanfänge sind nur als
// erstes Wort einer Zeile Schlüsselwort, sonst dürfen sie Namen sein.
let zeilenanfang = new Set([
  "quantity", "port", "variants", "block", "cases", "steps", "curve", "part",
  "point", "data", "uncertainty", "row", "use", "component", "question", "layout",
  "symbol", "end", "if", "per", "upto", "else", "known", "fixed", "uncertain", "range",
  "find", "checks", "start", "goal", "optimize", "designcase",
]);
let ueberall = new Set([
  "over", "per", "is", "and", "or", "from", "integer",
  "depends", "balance", "scaling", "if", "upto", "else", "min", "max",
]);
const sprachFach = new Compartment();
const offeneEditoren = new Set();
let schluesselGeholt = null;
function holeSchluessel(frage) {
  if (schluesselGeholt) return schluesselGeholt;
  schluesselGeholt = frage("editor_schluessel", null)
    .then((w) => {
      if (!w || !Array.isArray(w.zeilenanfang) || !Array.isArray(w.ueberall)) return;
      zeilenanfang = new Set(w.zeilenanfang);
      ueberall = new Set(w.ueberall);
      // Neu einfärben: die Sprache neu setzen, damit schon gelesene Zeilen neu zählen.
      for (const v of offeneEditoren) {
        if (!v.dom.isConnected) {
          offeneEditoren.delete(v);
          continue;
        }
        v.dispatch({ effects: sprachFach.reconfigure(macheSprache()) });
      }
    })
    .catch(() => {});
  return schluesselGeholt;
}

// Der Zustand zählt, wie tief die Zeile in `component … end` steht: Enter rückt danach
// ein, eine Zeile `end` rückt wieder aus.
const macheSprache = () => StreamLanguage.define({
  name: "wirknetz",
  startState: () => ({ tiefe: 0, erstes: true }),
  copyState: (s) => ({ tiefe: s.tiefe, erstes: s.erstes }),
  token(stream, state) {
    if (stream.sol()) state.erstes = true;
    if (stream.eatSpace()) return null;
    const erstes = state.erstes;
    state.erstes = false;
    if (stream.peek() === "#") {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.peek() === '"') {
      stream.next();
      while (!stream.eol()) {
        if (stream.next() === '"') break;
      }
      return "string";
    }
    if (stream.match(/^-?\d+(\.\d*)?([eE][-+]?\d+)?/)) return "number";
    if (stream.match(/^[\p{L}_][\p{L}\p{N}_]*/u)) {
      const wort = stream.current();
      if (erstes && wort === "component") state.tiefe += 1;
      if (erstes && wort === "end") state.tiefe = Math.max(0, state.tiefe - 1);
      const schluessel = ueberall.has(wort) || (erstes && zeilenanfang.has(wort));
      return schluessel ? "keyword" : "variableName";
    }
    stream.next();
    return null;
  },
  indent(state, textAfter, cx) {
    const tiefe = /^\s*end\b/.test(textAfter) ? state.tiefe - 1 : state.tiefe;
    return Math.max(0, tiefe) * cx.unit;
  },
  languageData: {
    commentTokens: { line: "#" },
    indentOnInput: /^\s*end$/,
    // Klammern und Anführungszeichen schließen sich selbst; die schließende wird beim
    // Tippen übersprungen, Rücktaste löscht das leere Paar.
    closeBrackets: { brackets: ["(", "[", '"'] },
  },
});

// Zeichen (wie der Kern zählt) in UTF-16-Einheiten (wie CodeMirror zählt) und zurück.
function utf16Bis(text, zeichen) {
  return Array.from(text).slice(0, Math.max(0, zeichen)).join("").length;
}
function zeichenBis(text, utf16) {
  return Array.from(text.slice(0, utf16)).length;
}

const TYPEN = {
  "Größe": "variable",
  "Schlüsselwort": "keyword",
  "Funktion": "function",
  "Konstante": "constant",
  "Teil": "class",
  "Baustein": "type",
  "Auswahl": "enum",
  "Katalog": "enum",
  "Wert": "enum",
  "Einheit": "constant",
  "Datei": "namespace",
  "Datenreihe": "namespace",
};

// Kleinste Änderung von `alt` nach `neu`: gleicher Anfang und gleiches Ende bleiben, damit
// Schreibmarke und Rollstand möglichst stehen bleiben.
function aenderung(alt, neu) {
  let a = 0;
  while (a < alt.length && a < neu.length && alt[a] === neu[a]) a++;
  let e = 0;
  while (e < alt.length - a && e < neu.length - a && alt[alt.length - 1 - e] === neu[neu.length - 1 - e]) e++;
  return { from: a, to: alt.length - e, insert: neu.slice(a, neu.length - e) };
}

const stil = HighlightStyle.define([
  { tag: tags.keyword, color: "var(--code-schluessel, #7a3e9d)", fontWeight: "600" },
  { tag: tags.comment, color: "var(--code-kommentar, #6a737d)", fontStyle: "italic" },
  { tag: tags.number, color: "var(--code-zahl, #005cc5)" },
  { tag: tags.string, color: "var(--code-text, #22863a)" },
]);

function wortBei(state, pos) {
  const zeile = state.doc.lineAt(pos);
  const text = zeile.text;
  let a = pos - zeile.from;
  let b = a;
  const teil = /[\p{L}\p{N}_.]/u;
  while (a > 0 && teil.test(text[a - 1])) a--;
  while (b < text.length && teil.test(text[b])) b++;
  if (a === b) return null;
  return { von: zeile.from + a, bis: zeile.from + b, wort: text.slice(a, b) };
}

// Platz und Metadaten: grau gesetzt, auf Wunsch zu `@…` und `{…}` eingeklappt.
class MetaPunkte extends WidgetType {
  constructor(art) {
    super();
    this.art = art;
  }
  eq(anderes) {
    return anderes.art === this.art;
  }
  toDOM() {
    const el = document.createElement("span");
    el.className = "cm-meta cm-meta-zu";
    el.textContent = this.art === "platz" ? "@…" : "{…}";
    return el;
  }
}
const metaMarke = Decoration.mark({ class: "cm-meta" });
function metaDekoration(text, zu) {
  const von = metaBereiche(text).filter((b) => b.bis > b.von);
  return Decoration.set(
    von.map((b) =>
      (zu ? Decoration.replace({ widget: new MetaPunkte(b.art) }) : metaMarke).range(b.von, b.bis),
    ),
    true,
  );
}
const setzeMetaZu = StateEffect.define();

function trennerVon(text) {
  return text.includes("\r\n") ? "\r\n" : "\n";
}

export function erzeuge(gast, umgebung) {
  const frageServer = umgebung.frage;
  const englisch = umgebung.englisch;
  let woerter = {};
  let warten = null;
  let letzteZeile = 0;
  const trenner = new Compartment();

  const melde = (name, detail) =>
    gast.dispatchEvent(new CustomEvent(name, { detail, bubbles: false }));

  const kaertchen = (w, text) => ({
    pos: w.von,
    end: w.bis,
    above: true,
    create() {
      const dom = document.createElement("div");
      dom.className = "wn-hinweis";
      dom.textContent = text;
      return { dom };
    },
  });
  // Erst der Kern (Bedeutung, Festlegung, Verwendungen), sonst die Hinweise der Oberfläche.
  const hinweis = hoverTooltip(async (view, pos) => {
    const w = wortBei(view.state, pos);
    if (!w) return null;
    const lokal = woerter[w.wort] ?? woerter[w.wort.split(".").pop()];
    const datei = gast.dataset.datei;
    if (datei) {
      const zeile = view.state.doc.lineAt(pos);
      const auskunft = await frageServer("editor_auskunft", {
        datei,
        text: view.state.sliceDoc(),
        zeile: zeile.number,
        spalte: zeichenBis(zeile.text, pos - zeile.from) + 1,
      });
      if (auskunft) return kaertchen(w, auskunft);
    }
    return lokal ? kaertchen(w, lokal) : null;
  });

  // Eine Funktion mit ihren Klammern einsetzen, die Marke dazwischen (folgt schon eine
  // Klammer, nur der Name), und gleich die Vorschläge für das erste Argument zeigen.
  const mitKlammern = (v, vorschlag, from, to) => {
    const name = vorschlag.label;
    const folgt = /^\s*\(/.test(v.state.sliceDoc(to, Math.min(to + 20, v.state.doc.length)));
    const insert = folgt ? name : `${name}()`;
    const marke = from + name.length + (folgt ? 0 : 1);
    v.dispatch({
      changes: { from, to, insert },
      selection: { anchor: marke },
      userEvent: "input.complete",
    });
    if (!folgt) setTimeout(() => startCompletion(v), 0);
  };

  // Ein Aufruf aus `Skizze.`: der Pfad samt Punkt wird zum Aufruf `top(Skizze, )`, die Marke
  // steht vor der letzten Klammer.
  const alsAufruf = (davor, text) => (v, vorschlag, from, to) => {
    const ab = Math.max(0, from - davor);
    v.dispatch({
      changes: { from: ab, to, insert: text },
      selection: { anchor: ab + text.length - 1 },
      userEvent: "input.complete",
    });
  };

  // Vorschläge des Kerns an der Schreibmarke; CodeMirror filtert sie nach dem Wort.
  const vorschlaege = async (ctx) => {
    const datei = gast.dataset.datei;
    if (!datei) return null;
    const zeile = ctx.state.doc.lineAt(ctx.pos);
    const davor = zeile.text.slice(0, ctx.pos - zeile.from);
    const wort = ctx.matchBefore(/[\p{L}\p{N}_]+$/u);
    const nachPunkt = /[\p{L}\p{N}_]\.$/u.test(davor);
    // Am Anfang eines Arguments (`der(`, `integral(q, `): was zum Argument passt.
    const inKlammer = /[(,]\s*$/.test(davor);
    // In `{…}` am Zeilenende: nach `{`, `;` und `:` (und auf leerer Zeile im Block) kommen
    // die Schlüssel und Werte der Metadaten vom Kern.
    const text = ctx.state.sliceDoc();
    const inMeta =
      /(^|[{;:])\s*$/.test(davor) &&
      metaBereiche(text).some((m) => m.art === "klammer" && m.von < ctx.pos && m.bis >= ctx.pos);
    if (!ctx.explicit && !wort && !nachPunkt && !inKlammer && !inMeta) return null;
    const antwort = await frageServer("editor_vorschlaege", {
      datei,
      text,
      zeile: zeile.number,
      spalte: zeichenBis(zeile.text, ctx.pos - zeile.from) + 1,
    });
    if (ctx.aborted || !antwort || !antwort.liste || antwort.liste.length === 0) return null;
    // Ein fertig getipptes Wort braucht keinen Vorschlag (sonst nähme Enter ihn statt
    // eine neue Zeile zu beginnen).
    const getippt = wort ? wort.text : "";
    const liste = antwort.liste.filter((v) => v.text !== getippt);
    if (liste.length === 0) return null;
    return {
      from: zeile.from + utf16Bis(zeile.text, antwort.spalte - 1),
      options: liste.map((v, i) => ({
        label: v.davor ? v.text.split("(")[0] : v.text,
        detail: v.info,
        type: v.klammer || v.davor ? "function" : TYPEN[v.art] ?? "text",
        ...(v.davor ? { apply: alsAufruf(v.davor, v.text) } : v.klammer ? { apply: mitKlammern } : {}),
        // Reihenfolge des Kerns (Namen der Ebene zuerst) bei gleicher Tippnähe.
        boost: -Math.min(i, 99) / 100,
      })),
      // Kein validFor: jede Taste fragt neu, damit ein fertiges Wort keinen Vorschlag
      // mehr zeigt.
    };
  };

  // Korrekturen des Kerns zu den Meldungen: als Knöpfe an der Unterstreichung. Die
  // Unterstreichungen kommen allein aus den Meldungen der App (dieselben wie in der
  // Meldungsliste); der Editor erfindet keine eigenen.
  let letzteMeldungen = [];
  let korrekturNr = 0;
  const zeigeMeldungen = (korrekturen) => {
    const doc = view.state.doc;
    const laenge = doc.length;
    const liste = letzteMeldungen.map((m) => ({
      from: Math.min(m.von, laenge),
      to: Math.min(Math.max(m.bis, m.von), laenge),
      severity: m.art === "eigen" ? "error" : m.art === "hinweis" ? "info" : "warning",
      markClass: m.art === "eigen" ? "wn-eigen" : m.art === "hinweis" ? "wn-hinweis-leer" : "wn-folge",
      message: m.satz,
      actions: [],
    }));
    for (const k of korrekturen) {
      if (k.zeile < 1 || k.zeile > doc.lines) continue;
      const z = doc.line(k.zeile);
      const pos = z.from + utf16Bis(z.text, k.spalte - 1);
      const d = liste.find((d) => d.from === pos) ?? liste.find((d) => d.from >= z.from && d.from <= z.to);
      if (!d) continue;
      d.actions.push({
        name: k.titel,
        apply(v) {
          const c = aenderung(v.state.sliceDoc(), k.text);
          // Nach „Größe … anlegen“ gleich die Einheit überschreiben können.
          const ab = k.text.lastIndexOf("\n", Math.max(c.from - 1, 0)) + 1;
          const ende = c.from + c.insert.length;
          const neueZeile = /^[ \t]*(quantity|port) \S+ \[(1)\]/gm;
          neueZeile.lastIndex = ab;
          const m = neueZeile.exec(k.text);
          const einheit = m && m.index <= ende ? m.index + m[0].length - 2 : -1;
          v.dispatch({
            changes: c,
            userEvent: "input",
            ...(einheit >= 0 ? { selection: EditorSelection.single(einheit, einheit + 1), scrollIntoView: true } : {}),
          });
          v.focus();
        },
      });
    }
    view.dispatch(setDiagnostics(view.state, liste));
  };

  // Ort des Kerns (Zeile, Spalte ab 1, in Zeichen) im Dokument; hinter der letzten Zeile
  // das Ende.
  const ortImDokument = (doc, zeile, spalte) => {
    if (zeile > doc.lines) return doc.length;
    const z = doc.line(Math.max(1, zeile));
    return z.from + utf16Bis(z.text, spalte - 1);
  };

  // Formatiert den Text mit den Ersetzungen des Kerns, als eine Änderung (Rückgängig holt
  // den alten Text zurück; die Schreibmarke wandert mit). Hat sich der Text inzwischen
  // geändert, bleibt er, wie er ist. Gibt zurück, ob sich etwas geändert hat.
  const formatieren = async () => {
    const datei = gast.dataset.datei;
    if (!datei) return false;
    const text = view.state.sliceDoc();
    const liste = await frageServer("editor_formatieren", { datei, text });
    if (!Array.isArray(liste) || liste.length === 0 || view.state.sliceDoc() !== text) return false;
    const doc = view.state.doc;
    const changes = liste.map((e) => ({
      from: ortImDokument(doc, e.von_zeile, e.von_spalte),
      to: ortImDokument(doc, e.bis_zeile, e.bis_spalte),
      insert: e.text,
    }));
    view.dispatch({ changes, userEvent: "input.format" });
    return true;
  };

  // Die Tipp-Pause sofort melden (speichert), wenn eine aussteht.
  const jetztMelden = () => {
    if (warten === null) return;
    clearTimeout(warten);
    warten = null;
    melde("wn-pause", view.state.sliceDoc());
  };

  // F2: Feld mit dem Namen an der Schreibmarke (bei `s1.n` der Teil unter der Marke);
  // Enter meldet ihn zum Umbenennen, Escape bricht ab. Vorher wird formatiert und
  // gespeichert, damit die Stelle zum gespeicherten Text passt.
  let umbenennenOffen = false;
  const umbenennen = async () => {
    if (umbenennenOffen) return;
    umbenennenOffen = true;
    await formatieren();
    jetztMelden();
    const state = view.state;
    const kopf = state.selection.main.head;
    const w = wortBei(state, kopf);
    if (!w) {
      umbenennenOffen = false;
      return;
    }
    // Der Teil zwischen zwei Punkten, in dem die Marke steht.
    let von = w.von;
    for (const teil of w.wort.split(".")) {
      if (kopf <= von + teil.length) break;
      von += teil.length + 1;
    }
    const rest = state.sliceDoc(von, w.bis);
    const alt = rest.split(".")[0];
    if (!alt) {
      umbenennenOffen = false;
      return;
    }
    const zeile = state.doc.lineAt(von);
    const spalte = zeichenBis(zeile.text, von - zeile.from) + 1;
    const ort = view.coordsAtPos(von);
    const feld = document.createElement("input");
    feld.className = "wn-umbenennen";
    feld.value = alt;
    feld.setAttribute("aria-label", englisch() ? `Rename ${alt}` : `${alt} umbenennen`);
    feld.title = englisch()
      ? "New name (Enter: rename everywhere, Escape: cancel)"
      : "Neuer Name (Enter: überall umbenennen, Escape: abbrechen)";
    Object.assign(feld.style, {
      position: "fixed",
      left: `${ort ? ort.left : 0}px`,
      top: `${ort ? ort.bottom + 2 : 0}px`,
      zIndex: 1000,
    });
    let fertig = false;
    const weg = () => {
      if (fertig) return;
      fertig = true;
      feld.remove();
      umbenennenOffen = false;
    };
    feld.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        const neu = feld.value.trim();
        weg();
        view.focus();
        if (neu && neu !== alt) melde("wn-umbenennen", `${zeile.number}\t${spalte}\t${alt}\t${neu}`);
      } else if (e.key === "Escape") {
        e.preventDefault();
        weg();
        view.focus();
      }
    });
    feld.addEventListener("blur", weg);
    document.body.appendChild(feld);
    feld.focus();
    feld.select();
  };

  const formatTasten = [
    { key: "F2", run: () => (umbenennen(), true), preventDefault: true },
    { key: "Shift-Alt-f", run: () => (formatieren(), true), preventDefault: true },
    {
      key: "Mod-s",
      run: () => {
        formatieren().finally(jetztMelden);
        return true;
      },
      preventDefault: true,
    },
  ];

  const zuhoeren = EditorView.updateListener.of((u) => {
    if (u.docChanged) {
      clearTimeout(warten);
      warten = setTimeout(() => {
        warten = null;
        melde("wn-pause", u.state.sliceDoc());
      }, PAUSE_MS);
    }
    if (u.selectionSet || u.docChanged) {
      const zeile = u.state.doc.lineAt(u.state.selection.main.head).number;
      if (zeile !== letzteZeile) {
        letzteZeile = zeile;
        melde("wn-marke", String(zeile));
      }
    }
  });

  // Signaturhilfe: ein Kärtchen über der Marke, solange sie in der Klammer einer
  // eingebauten Funktion steht. Gefragt wird nach einer kurzen Pause und nur, wenn vor der
  // Marke in der Zeile eine Klammer offen ist.
  const setzeSignatur = StateEffect.define();
  const signaturFeld = StateField.define({
    create: () => null,
    update(wert, tr) {
      for (const e of tr.effects) if (e.is(setzeSignatur)) return e.value;
      if (!wert) return wert;
      if (tr.docChanged) return { ...wert, pos: tr.changes.mapPos(wert.pos) };
      return wert;
    },
    provide: (f) => showTooltip.from(f),
  });
  const signaturKarte = (pos, s) => ({
    pos,
    above: true,
    strictSide: true,
    arrow: false,
    create() {
      const dom = document.createElement("div");
      dom.className = "wn-signatur";
      s.formen.forEach((form, i) => {
        const zeile = document.createElement("div");
        zeile.className = i === s.form ? "wn-form wn-an" : "wn-form";
        const code = document.createElement("span");
        code.className = "wn-code";
        code.append(`${s.funktion}(`);
        form.argumente.forEach((a, j) => {
          if (j > 0) code.append(", ");
          const arg = document.createElement("span");
          arg.textContent = a.name;
          if (i === s.form && j === s.argument) arg.className = "wn-argument";
          code.append(arg);
        });
        code.append(")");
        zeile.append(code);
        const satz = document.createElement("span");
        satz.className = "wn-leise";
        satz.textContent = ` · ${form.beschreibung}`;
        zeile.append(satz);
        dom.append(zeile);
      });
      const a = s.formen[s.form]?.argumente[s.argument];
      if (a) {
        const zeile = document.createElement("div");
        zeile.className = "wn-argumenttext";
        const name = document.createElement("span");
        name.className = "wn-code wn-argument";
        name.textContent = a.name;
        const art = document.createElement("span");
        art.className = "wn-leise";
        art.textContent = ` (${a.art}): `;
        zeile.append(name, art, a.beschreibung);
        dom.append(zeile);
      }
      return { dom };
    },
  });
  // Ob vor `bis` in der Zeile eine Klammer offen ist.
  const klammerOffen = (text) => {
    let tiefe = 0;
    for (const z of text) {
      if (z === "#") break;
      if (z === "(") tiefe++;
      else if (z === ")") tiefe = Math.max(0, tiefe - 1);
    }
    return tiefe > 0;
  };
  let signaturWarten = null;
  let signaturNr = 0;
  const frageSignatur = (v) => {
    clearTimeout(signaturWarten);
    signaturWarten = setTimeout(async () => {
      signaturWarten = null;
      const nr = ++signaturNr;
      const state = v.state;
      const pos = state.selection.main.head;
      const zeile = state.doc.lineAt(pos);
      const davor = zeile.text.slice(0, pos - zeile.from);
      const datei = gast.dataset.datei;
      const aus = () => {
        if (v.state.field(signaturFeld, false)) v.dispatch({ effects: setzeSignatur.of(null) });
      };
      if (!datei || !state.selection.main.empty || !klammerOffen(davor)) return aus();
      const antwort = await frageServer("editor_vorschlaege", {
        datei,
        text: state.sliceDoc(),
        zeile: zeile.number,
        spalte: zeichenBis(zeile.text, pos - zeile.from) + 1,
      });
      if (nr !== signaturNr || v.state.doc !== state.doc || v.state.selection.main.head !== pos) return;
      if (!antwort || !antwort.signatur) return aus();
      v.dispatch({ effects: setzeSignatur.of(signaturKarte(pos, antwort.signatur)) });
    }, 120);
  };
  const signatur = [
    signaturFeld,
    EditorView.updateListener.of((u) => {
      if (u.docChanged || u.selectionSet) frageSignatur(u.view);
    }),
    EditorView.domEventHandlers({
      blur(_, v) {
        clearTimeout(signaturWarten);
        if (v.state.field(signaturFeld, false)) v.dispatch({ effects: setzeSignatur.of(null) });
        return false;
      },
    }),
  ];
  const signaturTasten = [
    {
      key: "Escape",
      run: (v) => {
        if (!v.state.field(signaturFeld, false)) return false;
        v.dispatch({ effects: setzeSignatur.of(null) });
        return true;
      },
    },
  ];

  // Ob Platz und Metadaten eingeklappt sind; gilt auch für später gesetzte Texte.
  let metaZu = false;
  const metaFeld = StateField.define({
    create: (state) => metaDekoration(state.doc.toString(), metaZu),
    update(deko, tr) {
      const neu = tr.effects.find((e) => e.is(setzeMetaZu));
      if (neu) return metaDekoration(tr.state.doc.toString(), neu.value);
      return tr.docChanged ? metaDekoration(tr.state.doc.toString(), metaZu) : deko;
    },
    provide: (f) => EditorView.decorations.from(f),
  });

  const zustand = (text) =>
    EditorState.create({
      doc: text,
      extensions: [
        trenner.of(EditorState.lineSeparator.of(trennerVon(text))),
        lineNumbers(),
        highlightActiveLineGutter(),
        highlightActiveLine(),
        drawSelection(),
        history(),
        lintGutter(),
        sprachFach.of(macheSprache()),
        syntaxHighlighting(stil),
        metaFeld,
        highlightSelectionMatches(),
        hinweis,
        signatur,
        autocompletion({ override: [vorschlaege], activateOnTypingDelay: 150 }),
        indentOnInput(),
        closeBrackets(),
        zuhoeren,
        EditorState.tabSize.of(TABWEITE),
        indentUnit.of(" ".repeat(TABWEITE)),
        EditorView.domEventHandlers({
          blur() {
            if (!umbenennenOffen) formatieren();
            return false;
          },
        }),
        keymap.of([
          ...formatTasten,
          ...completionKeymap,
          ...signaturTasten,
          { key: "Tab", run: acceptCompletion },
          ...closeBracketsKeymap,
          ...defaultKeymap,
          ...historyKeymap,
          ...searchKeymap,
          ...tabTasten,
        ]),
      ],
    });

  const view = new EditorView({ state: zustand(""), parent: gast });
  offeneEditoren.add(view);
  holeSchluessel(frageServer);

  // Wird das Feld kleiner (etwa weil unten die Meldungen aufgehen), bleibt die
  // Schreibmarke sichtbar: sonst verschwindet gerade die Zeile mit dem Fehler.
  let hoeheVorher = 0;
  new ResizeObserver(() => {
    const h = view.dom.clientHeight;
    const kleiner = h > 0 && h < hoeheVorher;
    hoeheVorher = h;
    if (!kleiner) return;
    requestAnimationFrame(() =>
      view.dispatch({ effects: EditorView.scrollIntoView(view.state.selection.main.head, { y: "nearest", yMargin: 20 }) }),
    );
  }).observe(view.dom);

  gast.addEventListener("wn-text", (e) => {
    const { text, behalten } = JSON.parse(e.detail);
    if (behalten) {
      // Neuer Text von außen in denselben Editor: als eine Änderung, damit Rückgängig
      // und Rollstand bleiben.
      const kopf = Math.min(view.state.selection.main.head, text.length);
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: text },
        selection: { anchor: Math.min(kopf, view.state.doc.length) },
        effects: trenner.reconfigure(EditorState.lineSeparator.of(trennerVon(text))),
      });
      clearTimeout(warten);
      warten = null;
    } else {
      // Ausstehende Tipp-Pause gehört zum alten Text: jetzt melden, nie mit neuem Text.
      if (warten !== null) {
        clearTimeout(warten);
        warten = null;
        melde("wn-pause", view.state.sliceDoc());
      }
      view.setState(zustand(text));
      letzteZeile = 0;
    }
  });

  gast.addEventListener("wn-meldungen", async (e) => {
    letzteMeldungen = JSON.parse(e.detail);
    zeigeMeldungen([]);
    const datei = gast.dataset.datei;
    // Auch Hinweise können Vorschläge haben (etwa ein Name in einer gespeicherten Frage).
    if (!datei || !letzteMeldungen.some((m) => m.art === "eigen" || m.art === "hinweis")) return;
    const nr = ++korrekturNr;
    const text = view.state.sliceDoc();
    const korrekturen = await frageServer("editor_korrekturen", { datei, text });
    // Nur, wenn der Text noch derselbe ist und keine neueren Meldungen kamen.
    if (nr !== korrekturNr || view.state.sliceDoc() !== text || !Array.isArray(korrekturen)) return;
    zeigeMeldungen(korrekturen);
  });

  gast.addEventListener("wn-woerter", (e) => {
    woerter = JSON.parse(e.detail);
  });

  gast.addEventListener("wn-springe", (e) => {
    const { zeile } = JSON.parse(e.detail);
    const n = Math.max(1, Math.min(zeile, view.state.doc.lines));
    const ort = view.state.doc.line(n).from;
    view.dispatch({
      selection: { anchor: ort },
      effects: EditorView.scrollIntoView(ort, { y: "start", yMargin: 24 }),
    });
    letzteZeile = n;
    // Die Schreibmarke soll zu sehen sein: der Editor bekommt den Fokus.
    view.focus();
  });

  gast.addEventListener("wn-einfuegen", (e) => {
    const { text } = JSON.parse(e.detail);
    const state = view.state;
    const nl = state.lineBreak;
    const zeile = state.doc.lineAt(state.selection.main.head);
    const leer = zeile.text.trim() === "";
    const stueck = text.split("\n").join(nl);
    const von = leer ? zeile.from : zeile.to;
    const bis = leer ? zeile.to : zeile.to;
    const einsatz = leer ? stueck : nl + stueck;
    view.dispatch({
      changes: { from: von, to: bis, insert: einsatz },
      selection: { anchor: von + einsatz.length },
      scrollIntoView: true,
      userEvent: "input",
    });
    view.focus();
  });

  gast.addEventListener("wn-metadaten", (e) => {
    metaZu = JSON.parse(e.detail).zu === true;
    view.dispatch({ effects: setzeMetaZu.of(metaZu) });
  });
  gast.addEventListener("wn-formatieren", () => {
    formatieren().finally(jetztMelden);
  });

  gast.wnEditor = view;
  melde("wn-bereit", "");
}
