//! Eigene Bibliotheken des Projekts (Standardbibliothek S3): eintragen, austragen und als
//! Projekt öffnen. Welche Bibliotheken ein Projekt nutzt, steht in `wirknetz.toml` an seiner
//! Wurzel; die App schreibt die Datei über `wirknetz_platte` (Kommentare bleiben) und
//! gleicht danach ab, ohne auf die Beobachtung zu warten.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dioxus::prelude::*;
use protokoll::{Bibliotheksname, Projektdatei};

use crate::fenster::Fensterzustand;
use crate::projekt::{Startziel, oeffne};

/// Was die Bibliothek links über das offene Projekt wissen muss.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Projektsicht {
    /// Der Projektordner.
    pub wurzel: PathBuf,
    /// Einträge und Meldungen der Projektdatei.
    pub datei: Projektdatei,
    /// Bibliotheken, die eine `import`-Zeile nennt, die das Projekt aber nicht kennt: mit
    /// dem Ordner gleichen Namens neben dem Projekt, wenn es ihn gibt.
    pub unbekannt: Vec<(String, Option<PathBuf>)>,
}

/// Die Sicht des offenen Projekts; liest den Stand mit, damit sie ihm folgt.
#[must_use]
pub fn projektsicht(fenster: &Fensterzustand) -> Option<Projektsicht> {
    let _ = (fenster.stand)();
    let projekt = fenster.projekt.read();
    let offen = projekt.offen()?;
    let bestand = offen.projekt.ordner.bestand();
    let wurzel = offen.projekt.wurzel.clone();
    let unbekannt = bestand
        .unbekannte_bibliotheken()
        .into_iter()
        .map(|name| {
            let daneben = wurzel
                .parent()
                .map(|p| p.join(&name))
                .filter(|p| p.is_dir());
            (name, daneben)
        })
        .collect();
    Some(Projektsicht {
        datei: bestand.projekt().clone(),
        wurzel,
        unbekannt,
    })
}

/// Ein freier Name für den Ordner: sein Name bereinigt, bei Gleichheit mit einer
/// eingetragenen Bibliothek (oder `std`) mit `_2`, `_3` … dahinter.
#[must_use]
pub fn namensvorschlag(ordner: &Path, vergeben: &[String]) -> String {
    let basis = ordner
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(Bibliotheksname::bereinigt)
        .map_or_else(|| "bibliothek".to_owned(), |n| n.als_str().to_owned());
    let frei = |n: &str| n != protokoll::STD_NAME && !vergeben.iter().any(|v| v == n);
    if frei(&basis) {
        return basis;
    }
    (2..1000)
        .map(|i| format!("{basis}_{i}"))
        .find(|n| frei(n))
        .unwrap_or(basis)
}

/// Führt eine Änderung der Projektdatei auf einem Arbeitsfaden aus, gleicht danach ab und
/// meldet das Ergebnis.
fn aendere_projektdatei(
    fenster: &Fensterzustand,
    arbeit: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
    erfolg: String,
) {
    let Some((ordner, wurzel)) = fenster
        .projekt
        .peek()
        .offen()
        .map(|o| (Arc::clone(&o.projekt.ordner), o.projekt.wurzel.clone()))
    else {
        return;
    };
    let mut f = *fenster;
    let _ = dioxus::dioxus_core::spawn_forever(async move {
        let ergebnis = crate::arbeit::im_hintergrund(move || {
            arbeit(&wurzel)?;
            wirknetz_platte::gleiche_ab(&ordner, &wurzel);
            Ok::<_, std::io::Error>(ordner.stand())
        })
        .await;
        match ergebnis {
            Some(Ok(stand)) => {
                f.stand.set(stand);
                f.aendern.with_mut(|a| a.melde(erfolg, false));
            }
            Some(Err(e)) => f.aendern.with_mut(|a| {
                a.melde(
                    t!(
                        format!("wirknetz.toml ließ sich nicht schreiben: {e}"),
                        format!("wirknetz.toml could not be written: {e}")
                    ),
                    true,
                );
            }),
            None => {}
        }
    });
}

/// Trägt den Ordner unter `name` in die Projektdatei ein. `false`, wenn der Name nicht
/// taugt (dann steht eine Meldung da und nichts ist geschrieben).
#[must_use = "false: der Name taugt nicht, das Formular bleibt offen"]
pub fn trage_ein(mut fenster: Fensterzustand, name: &str, ordner: PathBuf) -> bool {
    let Some(name) = Bibliotheksname::neu(name.trim()).filter(|n| !n.ist_std()) else {
        fenster.aendern.with_mut(|a| {
            a.melde(
                t!(
                    "Der Name einer Bibliothek besteht aus Buchstaben, Ziffern und _, beginnt nicht mit einer Ziffer und ist nicht std.",
                    "A library name consists of letters, digits and _, does not start with a digit and is not std."
                ),
                true,
            );
        });
        return false;
    };
    let erfolg = t!(
        format!("Bibliothek @{name} eingetragen; Dateien schreiben import \"@{name}/…\"."),
        format!("Library @{name} added; files write import \"@{name}/…\".")
    );
    aendere_projektdatei(
        &fenster,
        move |wurzel| wirknetz_platte::trage_ein(wurzel, &name, &ordner),
        erfolg,
    );
    true
}

/// Nimmt die Bibliothek aus der Projektdatei; ihre Dateien bleiben.
pub fn trage_aus(fenster: Fensterzustand, name: &Bibliotheksname) {
    let erfolg = t!(
        format!("Bibliothek @{name} aus dem Projekt entfernt; ihre Dateien bleiben."),
        format!("Library @{name} removed from the project; its files stay.")
    );
    let name = name.clone();
    aendere_projektdatei(
        &fenster,
        move |wurzel| wirknetz_platte::trage_aus(wurzel, &name),
        erfolg,
    );
}

/// Öffnet den Ordner einer Bibliothek als Projekt (zum Bearbeiten).
pub fn als_projekt(fenster: Fensterzustand, ordner: &str) {
    oeffne(
        fenster,
        Startziel {
            wurzel: PathBuf::from(ordner),
            datei: None,
        },
    );
}

/// Was unter den Gruppen steht: Meldungen der Projektdatei, nicht eingetragene
/// Bibliotheken und „Bibliothek hinzufügen …“.
#[component]
pub fn Projektbibliotheken(sicht: Projektsicht) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut gewaehlt = use_signal(|| None::<PathBuf>);
    let mut name = use_signal(String::new);
    let vergeben: Vec<String> = sicht
        .datei
        .bibliotheken
        .iter()
        .map(|b| b.name.to_string())
        .collect();
    let ziel = gewaehlt();
    rsx! {
        if !sicht.datei.meldungen.is_empty() {
            div { class: "bib-projektmeldungen", role: "alert",
                div { class: "stark", "wirknetz.toml" }
                for m in sicht.datei.meldungen.iter() {
                    div { class: "bib-projektmeldung",
                        span { class: "mono leise", {t!(format!("Zeile {}, Spalte {}", m.stelle.zeile, m.stelle.spalte), format!("line {}, column {}", m.stelle.zeile, m.stelle.spalte))} }
                        " "
                        span { "{m.satz}" }
                    }
                }
            }
        }
        for (unbekannt, daneben) in sicht.unbekannt.iter().cloned() {
            div { class: "bib-unbekannt",
                span {
                    {t!(format!("@{unbekannt} wird importiert, ist aber nicht eingetragen."), format!("@{unbekannt} is imported but not registered."))}
                }
                if let Some(ordner) = daneben {
                    button { r#type: "button", class: "haupt klein",
                        title: ordner.display().to_string(),
                        onclick: {
                            let n = unbekannt.clone();
                            // Der Name kommt aus einer import-Zeile und taugt immer.
                            move |_| {
                                let _ = trage_ein(fenster, &n, ordner.clone());
                            }
                        },
                        {t!(format!("In wirknetz.toml eintragen (../{unbekannt})"), format!("Add to wirknetz.toml (../{unbekannt})"))}
                    }
                }
            }
        }
        if let Some(ordner) = ziel {
            div { class: "bib-hinzufuegen-form",
                div { class: "stark", {t!("Bibliothek hinzufügen", "Add library")} }
                div { class: "leise klein mono", "{ordner.display()}" }
                label { class: "klein", {t!("Name (Dateien schreiben @name/…)", "Name (files write @name/…)")} }
                crate::feld::Eingabefeld { wert: name, class: "mono", fokus: true,
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Enter {
                            // Bei ungültigem Namen bleibt das Formular offen.
                            if let Some(o) = gewaehlt()
                                && trage_ein(fenster, &name.peek(), o)
                            {
                                gewaehlt.set(None);
                            }
                        } else if e.key() == Key::Escape {
                            gewaehlt.set(None);
                        }
                    },
                }
                div { class: "knopfzeile",
                    button { r#type: "button", class: "haupt",
                        onclick: move |_| {
                            if let Some(o) = gewaehlt()
                                && trage_ein(fenster, &name.peek(), o)
                            {
                                gewaehlt.set(None);
                            }
                        },
                        {t!("Eintragen", "Add")}
                    }
                    button { r#type: "button", onclick: move |_| gewaehlt.set(None), {t!("Abbrechen", "Cancel")} }
                }
            }
        } else {
            button { r#type: "button", class: "bib-hinzufuegen",
                title: t!("Einen Ordner mit .wn-Dateien als Bibliothek in wirknetz.toml eintragen", "Register a folder with .wn files as a library in wirknetz.toml"),
                onclick: move |_| {
                    let vergeben = vergeben.clone();
                    spawn(async move {
                        let ordner = rfd::AsyncFileDialog::new()
                            .set_title(t!("Ordner der Bibliothek wählen", "Choose the library folder"))
                            .pick_folder()
                            .await;
                        if let Some(o) = ordner {
                            let pfad = o.path().to_path_buf();
                            name.set(namensvorschlag(&pfad, &vergeben));
                            gewaehlt.set(Some(pfad));
                        }
                    });
                },
                {t!("Bibliothek hinzufügen …", "Add library …")}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::namensvorschlag;
    use std::path::Path;

    #[test]
    fn vorschlag_frei_und_bereinigt() {
        let v = |o: &str, vergeben: &[&str]| {
            let vergeben: Vec<String> = vergeben.iter().map(|s| (*s).to_owned()).collect();
            namensvorschlag(Path::new(o), &vergeben)
        };
        assert_eq!(v("/x/Meine Hydraulik", &[]), "meine_hydraulik");
        assert_eq!(v("/x/werk", &["werk"]), "werk_2");
        assert_eq!(v("/x/std", &[]), "std_2");
    }
}
