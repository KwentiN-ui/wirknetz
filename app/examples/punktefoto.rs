//! Fotos der Ansicht Punkte (zu und aufgeklappt) in Hell oder Dunkel (unter Xvfb, siehe
//! `app/pruefung/punktefoto.sh`): öffnet die Datei aus dem ersten Argument im Thema aus
//! `THEMA` (`hell`/`dunkel`) und zeigt nacheinander Ebene, Code, Skizze (das erste Werkzeug
//! der Datei, `THEMAFOTO_SKIZZE`), die erste gespeicherte Frage und den Verlauf über
//! `THEMAFOTO_VERLAUF`. Vor jedem Foto meldet sie `BILD <name>` und
//! wartet zwei Sekunden; am Ende endet sie mit 0.

use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::code::Mittelansicht;
use app::fenster::{Fenster, Fensterzustand, Start};
use app::projekt::Startziel;
use app::thema::Thema;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;

fn melde(zeile: &str) {
    let mut aus = std::io::stdout().lock();
    let _ = writeln!(aus, "{zeile}");
    let _ = aus.flush();
}

fn main() {
    let Some(datei) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Aufruf: punktefoto <datei.wn>");
        std::process::exit(2);
    };
    let start = Startziel::aus_argument(datei, true);
    let fenster = WindowBuilder::new()
        .with_title("wirknetz Punktefoto")
        .with_inner_size(LogicalSize::new(1600.0, 1000.0));
    dioxus::LaunchBuilder::desktop()
        .with_cfg(Config::new().with_window(fenster).with_menu(None))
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

async fn warte(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

async fn foto(name: &str) {
    melde(&format!("BILD {name}"));
    warte(2000).await;
}

async fn ablauf(f: &Fensterzustand) {
    let thema = std::env::var("THEMA")
        .ok()
        .and_then(|t| Thema::aus_kuerzel(&t))
        .unwrap_or(Thema::Hell);
    app::thema::waehle(thema);
    let beginn = Instant::now();
    while f
        .ebene
        .peek()
        .gezeigt
        .as_ref()
        .is_none_or(|b| b.0.namen.is_empty())
    {
        if beginn.elapsed() > Duration::from_mins(1) {
            melde("FEHLT Ebene");
            std::process::exit(1);
        }
        warte(100).await;
    }
    let mut ansicht = f.code.ansicht;
    ansicht.set(Mittelansicht::Punkte);
    warte(2500).await;
    foto("punkte_zu").await;
    let _ = dioxus::document::eval(
        "document.querySelectorAll('.punkte-pfeil').forEach(b => b.click())",
    )
    .await;
    warte(1500).await;
    foto("punkte_auf").await;
    ansicht.set(Mittelansicht::Varianten);
    warte(2000).await;
    foto("varianten").await;
    std::process::exit(0);
}
