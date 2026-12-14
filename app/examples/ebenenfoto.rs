//! Bildschirmfoto des Ebenenbilds einer Datei (unter Xvfb, siehe
//! `app/pruefung/ebenenfoto.sh`): öffnet die Datei aus dem ersten Argument, wartet auf die
//! Ebene, klappt die Seitenfelder zu („Bild groß“) und meldet `BILD`, sobald das Bild steht.
//! Danach bleibt das Fenster drei Sekunden offen und die Probe endet mit 0.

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
        eprintln!("Aufruf: ebenenfoto <datei.wn>");
        std::process::exit(2);
    };
    let start = Startziel::aus_argument(datei, true);
    let fenster = WindowBuilder::new()
        .with_title("wirknetz Ebenenfoto")
        .with_inner_size(LogicalSize::new(1800.0, 1100.0));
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
    // Wahlweise einen Baustein öffnen und eine Größe wählen (Eigenschaften bleiben offen):
    // EBENENFOTO_BAUSTEIN=Spring EBENENFOTO_GROESSE=a.s
    if let Ok(baustein) = std::env::var("EBENENFOTO_BAUSTEIN") {
        app::ebene::gehe_zu(
            *f,
            app::ebene::ort::Ebenenort::Baustein(protokoll::BausteinName::neu(&baustein)),
        );
        tokio::time::sleep(Duration::from_millis(1500)).await;
        if let Ok(groesse) = std::env::var("EBENENFOTO_GROESSE") {
            let mut auswahl = f.auswahl;
            auswahl.set(app::auswahl::Auswahl::nur(app::auswahl::Gewaehlt::Groesse(
                protokoll::GroesseName::neu(&groesse),
            )));
        }
    } else {
        let mut felder = f.felder;
        let neu = felder.peek().bild_gross();
        felder.set(neu);
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    melde("BILD");
    tokio::time::sleep(Duration::from_secs(3)).await;
    std::process::exit(0);
}
