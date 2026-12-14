// Zoomen und Schwenken im Ebenenbild direkt im Webview (siehe app/src/ebene/kamera.rs).
// Ohne dieses Skript ginge jedes Rad- und Zeigerereignis synchron an Rust, und das Bild
// folgte erst zwei Bilder später. Hier folgt es im selben Bild: Die Gruppe unter dem SVG
// bekommt ein `style.transform`, das ihr `transform`-Attribut (von Rust) überdeckt, bis Rust
// den Stand übernommen hat.
//
// Rust → hier: einmal {feld}, der Wert von data-kamera an der Zeichenfläche.
// Hier → Rust: [x, y, zoom] höchstens einmal je Bild, solange sich etwas bewegt.
const start = await dioxus.recv();
let feld = null;
for (let i = 0; i < 300 && !feld; i++) {
  feld = document.querySelector(`[data-kamera="${start.feld}"]`);
  if (!feld) await new Promise((weiter) => setTimeout(weiter, 10));
}
if (!feld) return;
// Wie Zoombereich::EBENE, ZIEH_SCHWELLE, radfaktor und radschritte in app/src/zeiger.rs.
const MIN = 0.05;
const MAX = 8;
const SCHWELLE = 4;
const gruppe = () => feld.querySelector("svg > g");
const ZAHL = "(-?[\\d.]+(?:e[-+]?\\d+)?)";
const MUSTER = new RegExp(`translate\\(${ZAHL}[ ,]+${ZAHL}\\)\\s*scale\\(${ZAHL}\\)`);
const attribut = () => {
  const m = MUSTER.exec(gruppe()?.getAttribute("transform") || "");
  return m ? { x: +m[1], y: +m[2], z: +m[3] } : null;
};
// Gleich bis auf die Rundung, mit der Rust das Attribut schreibt (2 und 5 Stellen).
const gleich = (a, b) =>
  Math.abs(a.x - b.x) < 0.006 && Math.abs(a.y - b.y) < 0.006 && Math.abs(a.z - b.z) < 6e-6;

let schwenk = null; // Ein laufender Druck zum Schwenken.
let k = null; // Die eigene Kamera, solange sie das Attribut überdeckt.
let rad = false; // Das Rad dreht gerade (bis 150 ms Pause).
const bewegt = () => rad || (schwenk !== null && schwenk.gezogen);
let ende = 0; // Wann die letzte Bewegung endete.
let gesendet = []; // Die zuletzt an Rust geschickten Stände (Echos davon sind nicht neu).
let plan = 0;
let radpause = 0;
const zeige = () => {
  const g = gruppe();
  if (g && k) g.style.transform = `translate(${k.x}px, ${k.y}px) scale(${k.z})`;
};
const freigeben = () => {
  const g = gruppe();
  if (g) g.style.transform = "";
  k = null;
};
const schicke = () => {
  if (plan) return;
  plan = requestAnimationFrame(() => {
    plan = 0;
    if (!k || ![k.x, k.y, k.z].every(Number.isFinite)) return;
    gesendet.push(k);
    if (gesendet.length > 30) gesendet = gesendet.slice(-30);
    dioxus.send([k.x, k.y, k.z]);
  });
};
// Übernimmt Rust den Stand (oder setzt selbst einen neuen: Einpassen, Knöpfe, Karte), gilt
// wieder das Attribut.
// Ein Attribut, das keiner der geschickten Stände ist, hat Rust selbst gesetzt: sofort
// freigeben, auch mitten in einer Bewegung (deren nächster Schritt geht dann davon aus).
const pruefe = () => {
  if (!k) return;
  const a = attribut();
  const fremd = a && !gesendet.some((g) => gleich(a, g));
  if (fremd) {
    freigeben();
    if (schwenk) schwenk.a = a;
    return;
  }
  if (bewegt()) return;
  if ((a && gleich(a, k)) || performance.now() - ende > 400) {
    freigeben();
    gesendet = [];
  }
};
new MutationObserver(pruefe).observe(feld, {
  attributes: true,
  subtree: true,
  attributeFilter: ["transform"],
});
const beendet = () => {
  if (bewegt()) return;
  ende = performance.now();
  schicke();
  setTimeout(pruefe, 450);
};
const jetzt = () => k || attribut();

feld.addEventListener(
  "wheel",
  (e) => {
    const a = jetzt();
    // Ohne lesbare Kamera übernimmt der Rust-Handler (Ersatzweg).
    if (!a) return;
    e.preventDefault();
    e.stopPropagation();
    const r = feld.getBoundingClientRect();
    const px = e.clientX - r.left;
    const py = e.clientY - r.top;
    const schritte = -(e.deltaMode === 1 ? e.deltaY / 3 : e.deltaMode === 2 ? e.deltaY * 4 : e.deltaY / 100);
    const z = Math.min(MAX, Math.max(MIN, a.z * Math.pow(1.15, schritte)));
    const lx = (px - a.x) / a.z;
    const ly = (py - a.y) / a.z;
    k = { x: px - lx * z, y: py - ly * z, z };
    rad = true;
    zeige();
    schicke();
    clearTimeout(radpause);
    radpause = setTimeout(() => {
      rad = false;
      beendet();
    }, 150);
  },
  { passive: false },
);

// Schwenken: mittlere oder rechte Taste, ein Finger. Drücken und Loslassen sieht Rust
// weiterhin (Rechtsklick ohne Ziehen öffnet das Menü), die Bewegungen dazwischen nicht.
feld.addEventListener("pointerdown", (e) => {
  const taste = e.button === 1 || e.button === 2 || (e.button === 0 && e.pointerType === "touch");
  const a = taste && jetzt();
  if (!a) return;
  schwenk = { id: e.pointerId, x: e.clientX, y: e.clientY, a, gezogen: false };
  // Läuft dazwischen das Rad, schwenkt es von dessen Stand weiter (siehe pointermove).
  try {
    feld.setPointerCapture(e.pointerId);
  } catch (_) {}
});
feld.addEventListener("pointermove", (e) => {
  if (!schwenk || e.pointerId !== schwenk.id) return;
  e.stopPropagation();
  const dx = e.clientX - schwenk.x;
  const dy = e.clientY - schwenk.y;
  if (!schwenk.gezogen && Math.hypot(dx, dy) < SCHWELLE) return;
  if (!schwenk.gezogen) {
    schwenk.gezogen = true;
    feld.classList.add("schwenkt");
  }
  // Schrittweise vom letzten Stand: So zählt auch ein Radschritt mitten im Schwenken.
  const basis = k || schwenk.a;
  k = { x: basis.x + dx - (schwenk.dx || 0), y: basis.y + dy - (schwenk.dy || 0), z: basis.z };
  schwenk.dx = dx;
  schwenk.dy = dy;
  zeige();
  schicke();
});
const losgelassen = (e) => {
  if (!schwenk || e.pointerId !== schwenk.id) return;
  const gezogen = schwenk.gezogen;
  schwenk = null;
  feld.classList.remove("schwenkt");
  if (gezogen) beendet();
};
feld.addEventListener("pointerup", losgelassen);
feld.addEventListener("pointercancel", losgelassen);
