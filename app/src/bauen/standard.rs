//! Dateien einer Bibliothek (`@std/…` und eigene aus `wirknetz.toml`) in Bauen: Sie öffnen sich schreibgeschützt
//! (Ebene ohne Bearbeiten, der Dienst lehnt jede Änderung ab) mit einem Streifen oben und
//! dem Knopf „Als Kopie übernehmen“, der die Datei nach `bibliothek/` im Projektordner
//! kopiert und die `import`-Zeilen dorthin umstellt ([`dienst::Ordner::uebernimm_kopie`]).

use dioxus::prelude::*;
use protokoll::{DateiPfad, KopieAnfrage};

use crate::fenster::Fensterzustand;
use crate::projekt::waehle_datei;

/// Die offene Datei, wenn sie in einer Bibliothek liegt.
#[must_use]
pub fn offene_bibliotheksdatei(fenster: &Fensterzustand) -> Option<DateiPfad> {
    fenster
        .projekt
        .read()
        .offen()
        .and_then(|o| o.datei.clone())
        .filter(|d| d.bibliothek().is_some())
}

/// Öffnet eine Datei der Bibliothek (schreibgeschützt) im Bild ihrer Ebene, etwa um ihr
/// Beispiel anzusehen.
pub fn oeffne(fenster: Fensterzustand, datei: DateiPfad) {
    let mut f = fenster;
    f.vorwahl.set(crate::fenster::Vorwahl::Bauen);
    f.code.ansicht.set(crate::code::Mittelansicht::Ebene);
    waehle_datei(fenster, datei);
}

/// Kopiert die Datei der Bibliothek in den Projektordner, stellt die `import`-Zeilen um
/// und öffnet die Kopie.
pub fn als_kopie(fenster: Fensterzustand, datei: DateiPfad) {
    let Some(ordner) = fenster
        .projekt
        .peek()
        .offen()
        .map(|o| std::sync::Arc::clone(&o.projekt.ordner))
    else {
        return;
    };
    let stand = *fenster.stand.peek();
    let mut f = fenster;
    let _ = dioxus::dioxus_core::spawn_forever(async move {
        let anfrage = KopieAnfrage { datei, stand };
        match crate::arbeit::im_hintergrund(move || ordner.uebernimm_kopie(&anfrage)).await {
            Some(Ok(k)) => {
                f.stand.set(k.stand);
                waehle_datei(f, k.pfad.clone());
                let umgestellt = k
                    .umgestellt
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                let text = if umgestellt.is_empty() {
                    t!(
                        format!("Kopie {} angelegt; sie lässt sich ändern.", k.pfad),
                        format!("Copy {} created; it can be changed.", k.pfad)
                    )
                } else {
                    t!(
                        format!(
                            "Kopie {} angelegt; die import-Zeilen in {umgestellt} zeigen jetzt dorthin.",
                            k.pfad
                        ),
                        format!(
                            "Copy {} created; the import lines in {umgestellt} now point to it.",
                            k.pfad
                        )
                    )
                };
                f.aendern.with_mut(|a| a.melde(text, false));
            }
            Some(Err(e)) => f.aendern.with_mut(|a| a.melde(e.to_string(), true)),
            None => f.aendern.with_mut(|a| {
                a.melde(t!("Kopieren brach ab.", "Copying aborted."), true);
            }),
        }
    });
}

/// Der Streifen über Ebene, Code und Punkten einer Datei der Bibliothek.
#[component]
pub fn Schreibschutz(datei: DateiPfad) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let bibliothek = match datei.bibliothek() {
        Some(protokoll::STD_NAME) | None => t!(
            "Standardbibliothek, schreibgeschützt: ",
            "Standard library, read-only: "
        )
        .to_owned(),
        Some(name) => t!(
            format!("Bibliothek @{name}, schreibgeschützt: "),
            format!("Library @{name}, read-only: ")
        ),
    };
    rsx! {
        div { class: "schreibschutz", role: "status",
            span { class: "schloss", "🔒" }
            span { class: "schreibschutz-text",
                "{bibliothek}"
                span { class: "mono", "{datei}" }
            }
            button {
                r#type: "button",
                class: "haupt",
                title: t!(
                    "Kopiert die Datei nach bibliothek/ im Projektordner und stellt die import-Zeilen des Projekts auf die Kopie um",
                    "Copies the file to bibliothek/ in the project folder and points the project's import lines to the copy"
                ),
                onclick: {
                    let d = datei.clone();
                    move |_| als_kopie(fenster, d.clone())
                },
                {t!("Als Kopie übernehmen", "Copy into project")}
            }
        }
    }
}
