// Brücke zwischen CodeMirror (window.wnCodeansicht aus codemirror.js) und Rust
// (app/src/code/bruecke.rs) über den Kanal von Dioxus (dioxus.send / dioxus.recv). Das
// einzige JavaScript der App neben dem gebündelten CodeMirror.
//
// Rust → hier: zuerst {gast, englisch}, danach
//   {art: "antwort", nr, wert}     Antwort auf eine Frage des Editors
//   {art: "befehl", name, detail}  Ereignis an das Gastelement (wn-text, wn-springe, …)
//   {art: "ende"}                  Die Ansicht verschwindet.
// Hier → Rust:
//   {art: "frage", nr, frage: {endpunkt, anfrage}}  Vorschläge, Auskunft, Korrekturen, …
//   {art: "bereit"} | {art: "pause", text} | {art: "marke", zeile}
//   {art: "umbenennen", zeile, spalte, alt, neu} | {art: "fehlt"}
const start = await dioxus.recv();
let gast = null;
for (let i = 0; i < 300 && !gast; i++) {
  gast = document.getElementById(start.gast);
  if (!gast) await new Promise((weiter) => setTimeout(weiter, 10));
}
if (!gast || !window.wnCodeansicht || gast.wnEditor) {
  dioxus.send({ art: "fehlt" });
  return;
}
const offen = new Map();
let nr = 0;
const frage = (endpunkt, anfrage) =>
  new Promise((fertig) => {
    nr += 1;
    offen.set(nr, fertig);
    dioxus.send({ art: "frage", nr, frage: { endpunkt, anfrage } });
  });
gast.addEventListener("wn-bereit", () => dioxus.send({ art: "bereit" }));
gast.addEventListener("wn-pause", (e) => dioxus.send({ art: "pause", text: e.detail }));
gast.addEventListener("wn-marke", (e) => dioxus.send({ art: "marke", zeile: Number(e.detail) }));
gast.addEventListener("wn-umbenennen", (e) => {
  const [zeile, spalte, alt, neu] = e.detail.split("\t");
  dioxus.send({ art: "umbenennen", zeile: Number(zeile), spalte: Number(spalte), alt, neu });
});
window.wnCodeansicht(gast, { frage, englisch: () => start.englisch });
for (;;) {
  const b = await dioxus.recv();
  if (b.art === "antwort") {
    const fertig = offen.get(b.nr);
    offen.delete(b.nr);
    if (fertig) fertig(b.wert);
  } else if (b.art === "befehl") {
    gast.dispatchEvent(new CustomEvent(b.name, { detail: b.detail }));
  } else if (b.art === "ende") {
    break;
  }
}
