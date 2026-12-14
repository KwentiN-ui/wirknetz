//! Ein Projekt ist ein Ordner mit `.wn`-Dateien, gelesen in einen `dienst::Ordner` und
//! beobachtet: Änderungen auf der Platte (anderer Editor, git) werden zu neuen Ständen.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dienst::Ordner;
use dioxus::prelude::*;
use protokoll::DateiPfad;
use wirknetz_platte::Beobachtung;

use crate::arbeit::im_hintergrund;
use crate::fenster::Fensterzustand;

/// Ein offenes Projekt.
pub struct Projekt {
    /// Der Ordner auf der Platte.
    pub wurzel: PathBuf,
    /// Die Dateien des Ordners im Dienst.
    pub ordner: Arc<Ordner>,
    /// Unterscheidet Projekte, auch dasselbe Verzeichnis zweimal geöffnet.
    nummer: u64,
    /// Hält die Beobachtung, solange das Projekt offen ist.
    _beobachtung: Option<Beobachtung>,
}

impl Projekt {
    /// Name für Kopfleiste und Fenstertitel: der letzte Teil des Pfads.
    #[must_use]
    pub fn name(&self) -> String {
        ordnername(&self.wurzel)
    }
}

impl PartialEq for Projekt {
    fn eq(&self, anderes: &Self) -> bool {
        self.nummer == anderes.nummer
    }
}

/// Der Ordner eines Projekts als Schlüssel einer Abfrage: gleich, wenn es derselbe ist.
#[derive(Clone)]
pub struct OrdnerZeiger(pub Arc<Ordner>);

impl PartialEq for OrdnerZeiger {
    fn eq(&self, anderes: &Self) -> bool {
        Arc::ptr_eq(&self.0, &anderes.0)
    }
}

/// Der letzte Teil eines Pfads, sonst der ganze Pfad.
#[must_use]
pub fn ordnername(pfad: &Path) -> String {
    pfad.file_name()
        .unwrap_or(pfad.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Was im Fenster offen ist. Eine Datei gibt es nur in einem offenen Projekt.
#[derive(Clone, PartialEq)]
pub enum Projektzustand {
    /// Noch kein Projekt: Startseite.
    Keins,
    /// Der Ordner wird gelesen.
    Oeffnet {
        /// Der Ordner.
        wurzel: PathBuf,
    },
    /// Der Ordner ließ sich nicht öffnen.
    Fehler {
        /// Der Ordner.
        wurzel: PathBuf,
        /// Meldung des Betriebssystems.
        meldung: String,
    },
    /// Ein Projekt ist offen.
    Offen(Offen),
}

/// Ein offenes Projekt mit der gewählten Datei.
#[derive(Clone, PartialEq)]
pub struct Offen {
    /// Das Projekt.
    pub projekt: Arc<Projekt>,
    /// Die offene Datei.
    pub datei: Option<DateiPfad>,
}

impl Projektzustand {
    /// Das offene Projekt, falls eines offen ist.
    #[must_use]
    pub fn offen(&self) -> Option<&Offen> {
        match self {
            Self::Offen(o) => Some(o),
            Self::Keins | Self::Oeffnet { .. } | Self::Fehler { .. } => None,
        }
    }
}

/// Womit die App startet: ein Ordner, und darin vielleicht eine Datei (Doppelklick auf eine
/// `.wn` gibt die Datei; dann ist ihr Ordner das Projekt).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startziel {
    /// Der Ordner.
    pub wurzel: PathBuf,
    /// Die Datei darin.
    pub datei: Option<DateiPfad>,
}

impl Startziel {
    /// Aus dem Argument der Befehlszeile. `ist_datei` sagt, ob der Pfad eine Datei ist (von
    /// außen, damit die Funktion rein bleibt).
    #[must_use]
    pub fn aus_argument(pfad: PathBuf, ist_datei: bool) -> Self {
        if !ist_datei {
            return Self {
                wurzel: pfad,
                datei: None,
            };
        }
        let datei = pfad
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| DateiPfad::neu(n).ok());
        let wurzel = pfad
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        Self { wurzel, datei }
    }
}

/// Zähler für [`Projekt::nummer`].
static NUMMER: AtomicU64 = AtomicU64::new(1);

/// Öffnet `ziel` als Projekt dieses Fensters; das bisherige wird geschlossen. Liest auf
/// einem Arbeitsfaden, merkt den Ordner in den Einstellungen und hebt danach bei jeder
/// Änderung auf der Platte den Stand des Fensters.
pub fn oeffne(fenster: Fensterzustand, ziel: Startziel) {
    let Fensterzustand {
        mut projekt,
        mut stand,
        ..
    } = fenster;
    // Absolut, damit Titel, Einstellungen und Beobachtung denselben Pfad sehen.
    let wurzel = std::path::absolute(&ziel.wurzel).unwrap_or(ziel.wurzel);
    // Ohne genannte Datei: die letzte Sitzung in diesem Ordner (Datei, Vorwahl, Ebene, Frage).
    let sitzung = ziel
        .datei
        .is_none()
        .then(|| crate::sitzung::gemerkt(&wurzel))
        .flatten();
    projekt.set(Projektzustand::Oeffnet {
        wurzel: wurzel.clone(),
    });
    // Unabhängig vom Bauteil, das den Knopf trug: läuft, bis die Beobachtung endet.
    dioxus::dioxus_core::spawn_forever(async move {
        let (wecken, mut geweckt) = tokio::sync::mpsc::unbounded_channel::<()>();
        let w = wurzel.clone();
        let gelesen = im_hintergrund(move || {
            let ordner = Arc::new(wirknetz_platte::lade_ordner(&w)?);
            let beobachtung = match wirknetz_platte::beobachte(Arc::clone(&ordner), w.clone(), {
                move || {
                    // Ist das Fenster fort, gibt es nichts zu wecken.
                    let _ = wecken.send(());
                }
            }) {
                Ok(b) => Some(b),
                Err(fehler) => {
                    eprintln!("Ordner {} wird nicht beobachtet: {fehler}", w.display());
                    None
                }
            };
            let wieder = sitzung.and_then(|s| crate::sitzung::pruefe(s, &ordner));
            Ok::<_, std::io::Error>((
                Projekt {
                    wurzel: w,
                    ordner,
                    nummer: NUMMER.fetch_add(1, Ordering::Relaxed),
                    _beobachtung: beobachtung,
                },
                wieder,
            ))
        })
        .await;
        // Wurde inzwischen etwas anderes geöffnet, verfällt dieses Ergebnis.
        let noch_gewollt =
            matches!(&*projekt.peek(), Projektzustand::Oeffnet { wurzel: w } if *w == wurzel);
        if !noch_gewollt {
            return;
        }
        let (neu, wieder) = match gelesen {
            Some(Ok((p, wieder))) => (Arc::new(p), wieder),
            Some(Err(fehler)) => {
                projekt.set(Projektzustand::Fehler {
                    wurzel,
                    meldung: fehler.to_string(),
                });
                return;
            }
            None => {
                projekt.set(Projektzustand::Fehler {
                    wurzel,
                    meldung: t!("Lesen abgebrochen", "Reading aborted").to_owned(),
                });
                return;
            }
        };
        crate::einstellungen::aendere(|e| e.merke(wurzel.clone()));
        let datei = ziel
            .datei
            .filter(|d| neu.ordner.bestand().pfade().contains(d))
            .or_else(|| wieder.as_ref().map(|w| w.datei.clone()))
            .or_else(|| erste_modelldatei(&neu.ordner));
        stand.set(neu.ordner.stand());
        let schwach = Arc::downgrade(&neu);
        fenster.projekt_gewechselt();
        if let Some(w) = wieder {
            crate::sitzung::setze(fenster, w);
        }
        projekt.set(Projektzustand::Offen(Offen {
            projekt: neu,
            datei,
        }));
        // Die Schleife hält das Projekt nicht fest: Schließt es, endet die Beobachtung, der
        // Sender fällt weg und die Schleife mit ihm.
        while geweckt.recv().await.is_some() {
            let Some(p) = schwach.upgrade() else {
                return;
            };
            let ist_offen = projekt
                .peek()
                .offen()
                .is_some_and(|o| Arc::ptr_eq(&o.projekt, &p));
            if ist_offen {
                stand.set(p.ordner.stand());
            }
        }
    });
}

/// Die erste Modelldatei (keine Bibliothek) des Ordners.
fn erste_modelldatei(ordner: &Ordner) -> Option<DateiPfad> {
    ordner
        .bestand()
        .dateiliste()
        .dateien
        .into_iter()
        .find(|d| matches!(d.art, protokoll::Dateiart::Modell) && d.pfad.bibliothek().is_none())
        .map(|d| d.pfad)
}

/// Öffnet den Ordnerdialog und danach den gewählten Ordner.
pub fn waehle_ordner(fenster: Fensterzustand) {
    spawn(async move {
        let gewaehlt = rfd::AsyncFileDialog::new()
            .set_title(t!("Projektordner öffnen", "Open project folder"))
            .pick_folder()
            .await;
        if let Some(ordner) = gewaehlt {
            oeffne(
                fenster,
                Startziel {
                    wurzel: ordner.path().to_path_buf(),
                    datei: None,
                },
            );
        }
    });
}

/// Wählt `datei` im offenen Projekt.
pub fn waehle_datei(fenster: Fensterzustand, datei: DateiPfad) {
    let mut projekt = fenster.projekt;
    let neu = match &*projekt.peek() {
        Projektzustand::Offen(o) => Projektzustand::Offen(Offen {
            projekt: Arc::clone(&o.projekt),
            datei: Some(datei),
        }),
        Projektzustand::Keins | Projektzustand::Oeffnet { .. } | Projektzustand::Fehler { .. } => {
            return;
        }
    };
    fenster.datei_gewechselt();
    projekt.set(neu);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datei_als_argument_oeffnet_ihren_ordner() {
        let z = Startziel::aus_argument(PathBuf::from("/m/kran.wn"), true);
        assert_eq!(z.wurzel, PathBuf::from("/m"));
        assert_eq!(z.datei, Some(DateiPfad::neu("kran.wn").unwrap()));
        let z = Startziel::aus_argument(PathBuf::from("kran.wn"), true);
        assert_eq!(z.wurzel, PathBuf::from("."));
        let z = Startziel::aus_argument(PathBuf::from("/m"), false);
        assert_eq!(z.datei, None);
        // Keine .wn: Ordner trotzdem, aber keine Datei.
        let z = Startziel::aus_argument(PathBuf::from("/m/notiz.txt"), true);
        assert_eq!((z.wurzel, z.datei), (PathBuf::from("/m"), None));
    }
}
