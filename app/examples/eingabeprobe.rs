//! Probe für schnelles Tippen (unter Xvfb mit `xdotool`, siehe `app/pruefung/eingabe.sh`).
//!
//! Zwei Felder: links das alte Muster (`value` + `oninput`), rechts [`app::feld::Eingabefeld`].
//! Jede Eingabe zeichnet eine schwere Liste neu, und ein Takt im Hintergrund zeichnet alle
//! 3 ms neu (wie Antworten vom Arbeitsfaden). Jede Änderung geht als `FELD <name> <text>` auf
//! die Standardausgabe. Esc im rechten Feld setzt den Text von außen auf `neu:`; danach muss
//! das Feld den Fokus behalten.

use std::io::Write as _;
use std::time::Duration;

use app::feld::Eingabefeld;
use dioxus::prelude::*;

fn melde(name: &str, text: &str) {
    let mut aus = std::io::stdout().lock();
    let _ = writeln!(aus, "FELD {name} {text}");
    let _ = aus.flush();
}

fn main() {
    dioxus::LaunchBuilder::desktop()
        .with_cfg(dioxus::desktop::Config::new().with_menu(None))
        .launch(Probe);
}

#[component]
fn Probe() -> Element {
    let mut alt = use_signal(String::new);
    let mut neu = use_signal(String::new);
    let mut takt = use_signal(|| 0u64);
    app::feld::use_vorauswahl();
    use_hook(|| {
        spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(3)).await;
                takt += 1;
            }
        })
    });
    let t = takt();
    let a = alt();
    let n = neu();
    rsx! {
        div { style: "display:flex; gap:20px; padding:20px",
            input { id: "alt", r#type: "text", style: "width:400px; font-size:20px", value: "{alt}",
                oninput: move |e| {
                    let v = e.value();
                    melde("alt", &v);
                    alt.set(v);
                },
            }
            Eingabefeld { wert: neu, class: "neu",
                oneingabe: move |v: String| melde("neu", &v),
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Escape {
                        neu.set("neu:".to_owned());
                        melde("neu", "neu:");
                    }
                },
            }
        }
        div { "Takt {t}" }
        div {
            for i in 0..1500u32 {
                span { key: "{i}", "{a}{n}{i} " }
            }
        }
    }
}
