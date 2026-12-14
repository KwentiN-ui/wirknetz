//! Rauchprobe der ganzen App mit Fenster (unter Xvfb, siehe `app/pruefung/rauchtest.sh`).
//!
//! Startet das echte Fenster mit dem Ordner aus dem ersten Argument, wartet, bis das
//! Projekt offen ist und Bauen die Ebene gezeichnet hat, stellt dann in Fragen eine Frage
//! (`a` bekannt mit dem zweiten Argument, `b` gesucht) und wartet auf die Antwort. Jeder
//! Schritt geht als Zeile auf die Standardausgabe (`OFFEN`, `EBENE`, `ANTWORT`); danach
//! `FERTIG` und Ende mit 0. Hängt ein Schritt länger als eine Minute: `FEHLT <Schritt>`
//! und Ende mit 1.

use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::arbeit::Abfrage;
use app::fenster::{Fenster, Fensterzustand, Start, Vorwahl};
use app::projekt::Startziel;
use dioxus::desktop::{Config, LogicalSize, WindowBuilder};
use dioxus::prelude::*;
use protokoll::{GroesseName, Rolle};

fn melde(zeile: &str) {
    let mut aus = std::io::stdout().lock();
    let _ = writeln!(aus, "{zeile}");
    let _ = aus.flush();
}

fn main() {
    let mut argumente = std::env::args_os().skip(1);
    let Some(ordner) = argumente.next().map(PathBuf::from) else {
        eprintln!("Aufruf: rauchprobe <Ordner mit modell.wn> [Wert von a]");
        std::process::exit(2);
    };
    let wert = argumente
        .next()
        .and_then(|w| w.into_string().ok())
        .unwrap_or_else(|| "3".to_owned());
    let start = Startziel::aus_argument(ordner.join("modell.wn"), true);
    let fenster = WindowBuilder::new()
        .with_title("wirknetz Rauchprobe")
        .with_inner_size(LogicalSize::new(1400.0, 900.0));
    dioxus::LaunchBuilder::desktop()
        .with_cfg(Config::new().with_window(fenster).with_menu(None))
        .with_context(Start(Some(start)))
        .with_context(Wert(wert))
        .launch(Probe);
}

/// Der Wert von `a` in der Frage.
#[derive(Clone)]
struct Wert(String);

#[component]
fn Probe() -> Element {
    // Der Zustand liegt hier oben; `Fenster` übernimmt ihn, so sieht die Probe ihn.
    let f = use_context_provider(Fensterzustand::neu);
    let wert = use_context::<Wert>().0;
    use_hook(move || {
        let _ = spawn(async move { ablauf(&f, wert).await });
    });
    rsx! { Fenster {} }
}

/// Wartet höchstens eine Minute auf `bedingung`, sonst Ende mit `FEHLT schritt`.
async fn warte<T>(schritt: &str, mut bedingung: impl FnMut() -> Option<T>) -> T {
    let beginn = Instant::now();
    loop {
        if let Some(t) = bedingung() {
            return t;
        }
        if beginn.elapsed() > Duration::from_mins(1) {
            melde(&format!("FEHLT {schritt}"));
            std::process::exit(1);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn ablauf(f: &Fensterzustand, wert: String) {
    let datei = warte("Projekt", || {
        f.projekt.peek().offen().and_then(|o| o.datei.clone())
    })
    .await;
    melde(&format!("OFFEN {datei}"));

    let elemente = warte("Ebene", || {
        f.ebene
            .peek()
            .gezeigt
            .as_ref()
            .map(|b| b.0.namen.len())
            .filter(|n| *n > 0)
    })
    .await;
    melde(&format!("EBENE {elemente} Elemente"));

    let mut fragen = f.fragen.fragen;
    fragen.with_mut(|x| {
        let s = x.fuer(&datei);
        s.nimm_auf(GroesseName::neu("a"), Rolle::Bekannt(wert));
        s.nimm_auf(GroesseName::neu("b"), Rolle::Gesucht);
    });
    let mut vorwahl = f.vorwahl;
    vorwahl.set(Vorwahl::Fragen);
    let b = warte("Antwort", || match &*f.fragen.antwort.ergebnis.peek() {
        Abfrage::Da(Some(Ok(a))) => a.mit_zahl().next().map(|e| e.wert),
        Abfrage::Da(Some(Err(fehler))) => {
            melde(&format!("FEHLER {fehler:?}"));
            std::process::exit(1);
        }
        Abfrage::Da(None) | Abfrage::Laeuft | Abfrage::Ausgefallen => None,
    })
    .await;
    // Auf neun Stellen gerundet: Der Löser trifft 6 bis auf Rundungsreste.
    let b = (b * 1e9).round() / 1e9;
    melde(&format!("ANTWORT b = {b}"));
    // Zeit für ein Bildschirmfoto des Skripts.
    tokio::time::sleep(Duration::from_secs(2)).await;
    melde("FERTIG");
    std::process::exit(0);
}
