//! Fotos der Frage mit der Suche nach dem Besten (unter Xvfb, siehe
//! `app/pruefung/bestesfoto.sh`): öffnet die Datei aus dem ersten Argument im Thema aus
//! `THEMA`, nimmt die gespeicherte Frage mit dem Namen aus dem zweiten Argument (leer: die
//! erste), legt mit `BESTESFOTO_FALL` (`Name:Größe=Wert`) einen Auslegungsfall an, sucht mit
//! `BESTESFOTO_SUCHE=1` das Beste und meldet dann `BILD frage`. `BESTESFOTO_WARTE` hält die
//! App danach so viele Sekunden offen (für Mausklicks von außen).

use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::fenster::{Fenster, Fensterzustand, Start, Vorwahl};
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
        eprintln!("Aufruf: themafoto <datei.wn>");
        std::process::exit(2);
    };
    let start = Startziel::aus_argument(datei, true);
    let fenster = WindowBuilder::new()
        .with_title("wirknetz Themafoto")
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
    warte(1500).await;
    let lage = app::fragen::Fragelage::von(*f);
    let Some(offen) = lage.offen() else {
        melde("FEHLT Datei");
        std::process::exit(1);
    };
    let wunsch = std::env::args().nth(2).unwrap_or_default();
    let schluessel = (offen.ordner.clone(), offen.datei.clone(), *f.stand.peek());
    let liste = app::fragen::daten::gespeicherte(schluessel).unwrap_or_default();
    if let Some(erste) = liste.iter().find(|q| wunsch.is_empty() || q.name == wunsch) {
        let (paare, name) = (erste.abfrage.clone(), erste.name.clone());
        let modell = offen.datei.modell();
        lage.aendere(move |s| {
            *s = app::fragen::Fragestand::aus_paaren(modell, &paare, Some(name));
        });
    }
    if let Ok(fall) = std::env::var("BESTESFOTO_FALL")
        && let Some(l) = protokoll::Auslegungsfall::aus_wert(&fall)
    {
        lage.aendere(move |s| s.nimm_auslegungsfall(l));
    }
    let mut vorwahl = f.vorwahl;
    vorwahl.set(Vorwahl::Fragen);
    warte(4000).await;
    if std::env::var("BESTESFOTO_SUCHE").is_ok()
        && let Some(anfrage) = lage
            .stand_jetzt()
            .filter(|s| !s.frage.achsen.iter().any(|a| a.suche))
            .and_then(|s| s.bestes_anfrage())
    {
        let mut auftrag = lage.zustand().bestes.auftrag;
        auftrag.set(Some((offen.datei.clone(), anfrage)));
        warte(8000).await;
    }
    melde("BILD frage");
    let sekunden: u64 = std::env::var("BESTESFOTO_WARTE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3);
    warte(sekunden * 1000).await;
    std::process::exit(0);
}
