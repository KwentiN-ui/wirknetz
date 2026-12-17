//! Bildschirmfotos der Hauptansichten in Hell oder Dunkel (unter Xvfb, siehe
//! `app/pruefung/themafoto.sh`): öffnet die Datei aus dem ersten Argument im Thema aus
//! `THEMA` (`hell`/`dunkel`) und zeigt nacheinander Ebene, Code, Skizze (das erste Werkzeug
//! der Datei, `THEMAFOTO_SKIZZE`), die erste gespeicherte Frage und den Verlauf über
//! `THEMAFOTO_VERLAUF`; mit `THEMAFOTO_WEITERE` danach die aufgeklappte Tabelle der weiteren
//! Lösungen. Vor jedem Foto meldet sie `BILD <name>` und
//! wartet zwei Sekunden; am Ende endet sie mit 0.

use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use app::code::Mittelansicht;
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
    let hoehe: f64 = std::env::var("THEMAFOTO_HOEHE")
        .ok()
        .and_then(|h| h.parse().ok())
        .unwrap_or(1000.0);
    let fenster = WindowBuilder::new()
        .with_title("wirknetz Themafoto")
        .with_inner_size(LogicalSize::new(1600.0, hoehe));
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
    warte(1500).await;
    foto("ebene").await;

    let mut ansicht = f.code.ansicht;
    ansicht.set(Mittelansicht::Code);
    warte(2500).await;
    foto("code").await;
    ansicht.set(Mittelansicht::Ebene);

    let lage = app::fragen::Fragelage::von(*f);
    let Some(offen) = lage.offen() else {
        melde("FEHLT Datei");
        std::process::exit(1);
    };
    if let Ok(name) = std::env::var("THEMAFOTO_SKIZZE") {
        app::werkzeuge::oeffne(*f, protokoll::Werkzeugart::Skizze, name);
        warte(2500).await;
        foto("skizze").await;
        let mut w = f.werkzeug.offen;
        w.set(None);
    }

    let schluessel = (offen.ordner.clone(), offen.datei.clone(), *f.stand.peek());
    if let Some(erste) = app::fragen::daten::gespeicherte(schluessel)
        .ok()
        .and_then(|l| {
            // `THEMAFOTO_FRAGE=Vergleich` wählt die gespeicherte Frage dieses Namens.
            let gewuenscht = std::env::var("THEMAFOTO_FRAGE").ok();
            match gewuenscht {
                Some(n) => l.into_iter().find(|f| f.name == n),
                None => l.into_iter().next(),
            }
        })
    {
        let (paare, name) = (erste.abfrage.clone(), erste.name.clone());
        let modell = offen.datei.modell();
        lage.aendere(move |s| {
            *s = app::fragen::Fragestand::aus_paaren(modell, &paare, Some(name));
        });
    }
    let mut vorwahl = f.vorwahl;
    vorwahl.set(Vorwahl::Fragen);
    warte(5000).await;
    foto("fragen").await;
    if std::env::var("THEMAFOTO_WEITERE").is_ok() {
        // Die Tabelle der weiteren Lösungen aufklappen.
        let _ = dioxus::document::eval("document.querySelector('details.weitere').open = true;");
        warte(1000).await;
        foto("weitere").await;
        // „diese nehmen“ und „Bereich einengen“: die Formulare darunter.
        let _ = dioxus::document::eval(
            "document.querySelector('table.weitere-tabelle thead th button').click();",
        );
        warte(1000).await;
        foto("weitere_nehmen").await;
        let _ = dioxus::document::eval(
            "document.querySelector('table.weitere-tabelle tbody td button').click();",
        );
        warte(1000).await;
        foto("weitere_engen").await;
    }
    if let Ok(g) = std::env::var("THEMAFOTO_VERLAUF") {
        lage.aendere(move |s| s.waehle_verlauf(protokoll::GroesseName::neu(&g)));
        warte(5000).await;
        // Das untere Feld höher stellen, damit die Streifen ganz auf dem Bild sind.
        let _ = dioxus::document::eval(
            "const w = document.querySelector('.werkbank'); if (w) { w.style.gridTemplateRows = 'minmax(0, 1fr) 1px 560px'; }",
        );
        warte(800).await;
        foto("verlauf").await;
    }
    std::process::exit(0);
}
