//! Messprobe für Zoomen und Schwenken im Ebenenbild (unter Xvfb, siehe
//! `app/pruefung/ebenenmessung.sh`): öffnet die Datei aus dem ersten Argument, wartet auf
//! die Ebene und schickt dann im Webview schnelle Folgen von Rad- und Zeigerereignissen an
//! die Zeichenfläche, wie eine Maus mit hoher Abtastrate. Gemessen wird in Millisekunden:
//! wie lange das Abschicken aller Ereignisse den Webview blockiert und wann das Bild den
//! letzten Stand zeigt. Geschwenkt wird mit der mittleren Taste; `rahmen` prüft vorab die
//! Rechteckauswahl mit der linken (über den Rand hinaus gezogen). Jede Messung geht als Zeile `MESSUNG …` auf die
//! Standardausgabe, danach `FERTIG`.
//!
//! Auf dem eigenen Rechner (ohne Xvfb), um Varianten der Webview zu vergleichen:
//! `cargo run -r -p app --example ebenenmessung -- modelle/leistungsanpassung.wn`

use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::fenster::{Fenster, Fensterzustand, Start};
use app::projekt::Startziel;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;

fn melde(zeile: &str) {
    let mut aus = std::io::stdout().lock();
    let _ = writeln!(aus, "{zeile}");
    let _ = aus.flush();
}

fn main() {
    let Some(datei) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Aufruf: ebenenmessung <datei.wn>");
        std::process::exit(2);
    };
    // Dieselbe Webview wie die App (Wayland nativ, NVIDIA ohne DMA-BUF), damit die Messung
    // auf dem eigenen Rechner zeigt, was die App erlebt.
    if let Some(code) = app::neu_ohne_dmabuf() {
        std::process::exit(code);
    }
    let umgebung = [
        "XDG_SESSION_TYPE",
        "WAYLAND_DISPLAY",
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
        "WIRKNETZ_X11",
        "GDK_BACKEND",
    ]
    .iter()
    .map(|v| format!("{v}={}", std::env::var(v).unwrap_or_default()))
    .collect::<Vec<_>>()
    .join(" ");
    melde(&format!("UMGEBUNG {umgebung}"));
    let start = Startziel::aus_argument(datei, true);
    let fenster = WindowBuilder::new()
        .with_title("wirknetz Ebenenmessung")
        .with_inner_size(LogicalSize::new(1400.0, 900.0));
    dioxus::LaunchBuilder::desktop()
        .with_cfg(
            Config::new()
                .with_window(fenster)
                .with_menu(None)
                .with_disable_dma_buf_on_wayland(!app::wayland_nativ()),
        )
        .with_context(Start(Some(start)))
        .launch(Probe);
}

#[component]
fn Probe() -> Element {
    let f = use_context_provider(Fensterzustand::neu);
    use_hook(move || {
        let _ = spawn(async move { ablauf(&f).await });
    });
    rsx! { Fenster {} }
}

/// Schickt `n` Ereignisse der Art `art` an `.ebene-feld`, misst und meldet das Ergebnis.
const MESSEN: &str = r"
const [art, n] = await dioxus.recv();
const feld = document.querySelector('.ebene-feld');
const g = feld && feld.querySelector('svg > g');
if (!feld || !g) { dioxus.send('kein Bild'); return; }
const r = feld.getBoundingClientRect();
const cx = r.left + r.width / 2, cy = r.top + r.height / 2;
const vorher = g.style.transform || g.getAttribute('transform');
const zeiger = (typ, x, y, knopf) => feld.dispatchEvent(new PointerEvent(typ, {
  bubbles: true, clientX: x, clientY: y, button: knopf, buttons: knopf === 1 ? 4 : knopf === 0 ? 1 : 0,
  pointerId: 1, pointerType: 'mouse', isPrimary: true }));
const t0 = performance.now();
if (art === 'rad') {
  for (let i = 0; i < n; i++) {
    feld.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true,
      clientX: cx, clientY: cy, deltaY: (i % 2 ? 1 : -1) * 53, deltaMode: 0 }));
  }
  feld.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true,
    clientX: cx, clientY: cy, deltaY: -53, deltaMode: 0 }));
} else if (art === 'ziehen') {
  // Schwenken mit der mittleren Taste.
  zeiger('pointerdown', cx, cy, 1);
  for (let i = 1; i <= n; i++) zeiger('pointermove', cx + i, cy + i / 2, 1);
  zeiger('pointerup', cx + n, cy + n / 2, 1);
} else if (art === 'ruhe') {
  // Nach den Bewegungen: Rust hat die Kamera übernommen, das Attribut gilt wieder.
  await new Promise(a => setTimeout(a, 800));
  dioxus.send(JSON.stringify({ art, uebernommen: g.style.transform === '',
    attribut: g.getAttribute('transform') }));
  return;
} else if (art === 'rahmen') {
  // Links über das ganze Feld ziehen: Rahmen wählt alles darin, die Sicht bleibt stehen.
  zeiger('pointerdown', r.left + 2, r.top + 2, 0);
  for (let i = 1; i <= n; i++) {
    zeiger('pointermove', r.left + 2 + i * (r.width - 4) / n, r.top + 2 + i * (r.height - 4) / n, 0);
  }
  // Über den Rand hinaus: Verlassen der Fläche schließt den Rahmen ab.
  zeiger('pointerleave', r.right + 20, r.bottom + 20, 0);
  await new Promise(a => setTimeout(a, 300));
  dioxus.send(JSON.stringify({ art, gewaehlt: document.querySelectorAll('.ebene-feld .knoten.gewaehlt').length,
    knoten: document.querySelectorAll('.ebene-feld .knoten').length,
    bewegt: vorher !== g.getAttribute('transform') }));
  return;
} else if (art === 'rad_takt' || art === 'ziehen_takt') {
  // Ein Ereignis je Bild, wie bei echter Bedienung: Zeit vom Ereignis, bis das Bild es zeigt.
  // Was man sieht: das transform des Webviews (style) vor dem von Rust (Attribut).
  const lies = () => { const g = document.querySelector('.ebene-feld svg > g');
    return g && (g.style.transform || g.getAttribute('transform')); };
  const wartezeiten = [];
  if (art === 'ziehen_takt') zeiger('pointerdown', cx, cy, 1);
  for (let i = 1; i <= n; i++) {
    const alt = lies(), a = performance.now();
    if (art === 'rad_takt') {
      feld.dispatchEvent(new WheelEvent('wheel', { bubbles: true, cancelable: true,
        clientX: cx, clientY: cy, deltaY: (i % 2 ? 1 : -1) * 53, deltaMode: 0 }));
    } else {
      zeiger('pointermove', cx + 5 * i, cy + 2 * i, 1);
    }
    // Bis zum ersten Bild, das die Änderung zeigt.
    let k = 0;
    do { await new Promise(r => requestAnimationFrame(r)); } while (lies() === alt && k++ < 60);
    wartezeiten.push(performance.now() - a);
  }
  if (art === 'ziehen_takt') zeiger('pointerup', cx + 5 * n, cy + 2 * n, 1);
  wartezeiten.sort((x, y) => x - y);
  const t = performance.now();
  dioxus.send(JSON.stringify({ art, n, gesamt_ms: +(t - t0).toFixed(1),
    median_ms: +wartezeiten[n >> 1].toFixed(1), p90_ms: +wartezeiten[Math.floor(n * 0.9)].toFixed(1) }));
  return;
} else {
  for (let i = 1; i <= n; i++) zeiger('pointermove', cx + (i % 200), cy, -1);
}
const t1 = performance.now();
// Warten, bis das Bild sich nicht mehr ändert (letzte Änderung gilt als „fertig“).
const sicht = () => { const h = document.querySelector('.ebene-feld svg > g');
  return h && (h.style.transform || h.getAttribute('transform')); };
let letzte = sicht(), seit = performance.now(), fertig = t1;
while (performance.now() - seit < 300) {
  await new Promise(a => requestAnimationFrame(a));
  const jetzt = sicht();
  if (jetzt !== letzte) { letzte = jetzt; seit = performance.now(); fertig = seit; }
}
dioxus.send(JSON.stringify({ art, n, blockiert_ms: +(t1 - t0).toFixed(1),
  je_ereignis_ms: +((t1 - t0) / n).toFixed(3), bis_bild_ms: +(fertig - t0).toFixed(1),
  bewegt: vorher !== letzte }));
";

/// Prozessorzeit dieses Prozesses (App und Dioxus, ohne die Prozesse von `WebKit`) in
/// Millisekunden, aus `/proc/self/stat` (nur Linux; sonst 0). Nimmt 100 Ticks je Sekunde an
/// (`CLK_TCK` der üblichen Kernel).
fn rechenzeit_ms() -> u64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else {
        return 0;
    };
    // Nach dem Programmnamen in Klammern: Feld 14 und 15 (utime, stime) in Ticks zu 10 ms.
    let rest = stat.rsplit_once(')').map_or("", |(_, r)| r);
    let felder: Vec<&str> = rest.split_whitespace().collect();
    let tick = |i: usize| {
        felder
            .get(i)
            .and_then(|f| f.parse::<u64>().ok())
            .unwrap_or(0)
    };
    (tick(11) + tick(12)) * 10
}

async fn ablauf(f: &Fensterzustand) {
    let beginn = Instant::now();
    loop {
        let da = f
            .ebene
            .peek()
            .gezeigt
            .as_ref()
            .is_some_and(|b| !b.0.namen.is_empty());
        if da {
            break;
        }
        if beginn.elapsed() > Duration::from_mins(1) {
            melde("FEHLT Ebene");
            std::process::exit(1);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    for (art, n) in [
        ("rahmen", 20),
        ("rad", 200),
        ("ziehen", 300),
        ("zeigen", 300),
        ("rad_takt", 100),
        ("ziehen_takt", 100),
        ("ruhe", 0),
    ] {
        let mut e = document::eval(MESSEN);
        let vorher = rechenzeit_ms();
        let _ = e.send((art, n));
        match e.recv::<String>().await {
            Ok(s) => melde(&format!(
                "MESSUNG {s} app_cpu_ms={}",
                rechenzeit_ms().saturating_sub(vorher)
            )),
            Err(err) => melde(&format!("FEHLER {err:?}")),
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    melde("FERTIG");
    std::process::exit(0);
}
