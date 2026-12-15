//! Welche Ebene offen ist ([`Ebenenort`]) und was das Bild je Fenster über sie behält
//! ([`Ebenenstand`]): gemerkte Kameras je Ebene, ausgeblendete Elemente, aufgeklappte
//! Einträge des Baums. Liegt im Fensterzustand, damit ein Sprachwechsel es nicht verliert.

use std::collections::{HashMap, HashSet};

use protokoll::{BausteinName, Ebenenwahl, PFAD_TRENNER, PunktName, TeilName, TeilPfad};

use crate::zeiger::Kamera;

/// Eine Stufe auf dem Weg in die Teile: das Teil und sein Baustein.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Glied {
    /// Das Teil in der Ebene darüber.
    pub teil: TeilName,
    /// Sein Baustein (dessen Ebene man betritt).
    pub baustein: BausteinName,
}

/// Die offene Ebene einer Datei.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Ebenenort {
    /// Die oberste Ebene des Modells der Datei.
    #[default]
    Oberste,
    /// Ein Baustein für sich, ohne Verwendung (aus dem Baum).
    Baustein(BausteinName),
    /// Ein Teil, von oben über alle Stufen betreten: `vorher` die Stufen darüber, `letztes`
    /// das Teil, dessen Baustein offen ist. Nie leer.
    Teil {
        /// Stufen über dem offenen Teil.
        vorher: Vec<Glied>,
        /// Das offene Teil.
        letztes: Glied,
    },
}

impl Ebenenort {
    /// Das Teil am Pfad `glieder` (von oben); `None` ohne Glieder.
    #[must_use]
    pub fn teil(mut glieder: Vec<Glied>) -> Option<Self> {
        let letztes = glieder.pop()?;
        Some(Self::Teil {
            vorher: glieder,
            letztes,
        })
    }

    /// Die Ebene für `dienst`.
    #[must_use]
    pub fn wahl(&self) -> Ebenenwahl {
        match self {
            Self::Oberste => Ebenenwahl::Oberste,
            Self::Baustein(b)
            | Self::Teil {
                letztes: Glied { baustein: b, .. },
                ..
            } => Ebenenwahl::Baustein(b.clone()),
        }
    }

    /// Die Glieder von oben (leer für Oberste und Baustein ohne Verwendung).
    #[must_use]
    pub fn glieder(&self) -> Vec<&Glied> {
        match self {
            Self::Oberste | Self::Baustein(_) => Vec::new(),
            Self::Teil { vorher, letztes } => {
                vorher.iter().chain(std::iter::once(letztes)).collect()
            }
        }
    }

    /// Der Pfad des offenen Teils im Modell (`s1.lager`), wenn eines offen ist.
    #[must_use]
    pub fn ort(&self) -> Option<TeilPfad> {
        let glieder = self.glieder();
        (!glieder.is_empty()).then(|| {
            TeilPfad::neu(
                glieder
                    .iter()
                    .map(|g| g.teil.als_str())
                    .collect::<Vec<_>>()
                    .join(&PFAD_TRENNER.to_string()),
            )
        })
    }

    /// Das Teil `teil` (Baustein `baustein`) dieser Ebene betreten. In einem Baustein ohne
    /// Verwendung gibt es keinen Pfad: Dann öffnet sich der innere Baustein für sich.
    #[must_use]
    pub fn betreten(&self, teil: TeilName, baustein: BausteinName) -> Self {
        let glied = Glied { teil, baustein };
        match self {
            Self::Oberste => Self::Teil {
                vorher: Vec::new(),
                letztes: glied,
            },
            Self::Baustein(_) => Self::Baustein(glied.baustein),
            Self::Teil { vorher, letztes } => {
                let mut v = vorher.clone();
                v.push(letztes.clone());
                Self::Teil {
                    vorher: v,
                    letztes: glied,
                }
            }
        }
    }

    /// Die Ebene darüber (`None` auf der obersten). Ein Baustein ohne Verwendung führt zur
    /// obersten Ebene der Datei.
    #[must_use]
    pub fn darueber(&self) -> Option<Self> {
        match self {
            Self::Oberste => None,
            Self::Baustein(_) => Some(Self::Oberste),
            Self::Teil { vorher, .. } => Some(Self::teil(vorher.clone()).unwrap_or(Self::Oberste)),
        }
    }

    /// Die ersten `n` Glieder (für die Glieder des Pfads über dem Bild); 0 ist die oberste
    /// Ebene.
    #[must_use]
    pub fn bis(&self, n: usize) -> Self {
        let glieder: Vec<Glied> = self.glieder().into_iter().take(n).cloned().collect();
        Self::teil(glieder).unwrap_or(Self::Oberste)
    }
}

/// Was das Ebenenbild eines Fensters behält. Gehört zur offenen Datei.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ebenenstand {
    /// Die offene Ebene.
    pub ort: Ebenenort,
    /// Ob die Kamera für diese Ebene schon steht (sonst passt das Bild beim ersten
    /// Zeichnen ein).
    pub kamera_steht: bool,
    /// Kameras der verlassenen Ebenen: Wer zurückkehrt, sieht die Ebene wie vorher.
    pub kameras: HashMap<Ebenenort, Kamera>,
    /// Blöcke ausblenden (Größen hängen dann direkt aneinander).
    pub bloecke_aus: bool,
    /// Größen ohne Art und ohne Übergabe ausblenden.
    pub innen_aus: bool,
    /// Aufgeklappte Teile im Baum.
    pub baum_auf: HashSet<TeilPfad>,
    /// Das gezeigte Bild (für Knöpfe und Tasten, die darauf wirken).
    pub gezeigt: Option<super::zeichnung::Geteilt<super::Bildlage>>,
    /// Größe der Zeichenfläche in Bildpunkten (aus `onresize`).
    pub flaeche: (f64, f64),
    /// Ein offenes Formular am Bild.
    pub dialog: Option<super::aktion::Dialog>,
    /// Das offene Menü der rechten Maustaste.
    pub menue: Option<super::aktion::Kontextmenue>,
    /// Der Punkt, an dem Teil-Formular und Bild die Werte der Teile zeigen; `None`: der
    /// erste Punkt der Datei.
    pub punkt: Option<PunktName>,
    /// Die Symbol-Werkstatt, wenn sie offen ist (nur auf der Ebene eines Bausteins).
    pub werkstatt: Option<super::werkstatt::formen::Werkstattstand>,
    /// Ein Element, zu dem die Sicht fahren soll, sobald das Bild seiner Ebene da ist
    /// (etwa ein Treffer des Finders); danach wieder `None`.
    pub hinfahren: Option<crate::auswahl::Gewaehlt>,
    /// Zeile der Schreibmarke im Code beim Wechsel zurück zur Ebene: Das Element dieser
    /// Zeile wird gewählt, sobald das Bild da ist; danach wieder `None`.
    pub aus_code: Option<usize>,
    /// Blöcke mit mehreren Zeilen (Namen der Gruppen), die das Bild eingeklappt zeigt; die
    /// Sitzung merkt es je Knoten.
    pub eingeklappt: std::collections::BTreeSet<String>,
}

impl Ebenenstand {
    /// Klappt die Gruppe `name` ein oder aus.
    pub fn klappe(&mut self, name: &str) {
        if !self.eingeklappt.remove(name) {
            self.eingeklappt.insert(name.to_owned());
        }
    }

    /// Wechsel zur Ebene `ort`: Die Kamera der alten Ebene wird gemerkt, die der neuen
    /// zurückgeholt (oder eingepasst, wenn sie neu ist). Gibt die Kamera für die neue
    /// Ebene, wenn es eine gemerkte gibt.
    pub fn wechsle(&mut self, ort: Ebenenort, kamera_jetzt: Kamera) -> Option<Kamera> {
        if ort == self.ort {
            return None;
        }
        if self.kamera_steht {
            self.kameras.insert(self.ort.clone(), kamera_jetzt);
        }
        self.ort = ort;
        self.werkstatt = None;
        self.menue = None;
        let gemerkt = self.kameras.get(&self.ort).copied();
        self.kamera_steht = gemerkt.is_some();
        gemerkt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glied(t: &str, b: &str) -> Glied {
        Glied {
            teil: TeilName::neu(t),
            baustein: BausteinName::neu(b),
        }
    }

    #[test]
    fn hinein_und_hinaus() {
        let oben = Ebenenort::Oberste;
        let s1 = oben.betreten(TeilName::neu("s1"), BausteinName::neu("Stufe"));
        let lager = s1.betreten(TeilName::neu("lager"), BausteinName::neu("Lager"));
        assert_eq!(lager.ort(), Some(TeilPfad::neu("s1.lager")));
        assert_eq!(
            lager.wahl(),
            Ebenenwahl::Baustein(BausteinName::neu("Lager"))
        );
        assert_eq!(lager.darueber(), Some(s1.clone()));
        assert_eq!(s1.darueber(), Some(Ebenenort::Oberste));
        assert_eq!(lager.bis(0), Ebenenort::Oberste);
        assert_eq!(lager.bis(1), s1);
        assert_eq!(oben.ort(), None);
        assert_eq!(oben.darueber(), None);
        // Ohne Verwendung: kein Pfad, der innere Baustein für sich.
        let b = Ebenenort::Baustein(BausteinName::neu("Stufe"));
        assert_eq!(
            b.betreten(TeilName::neu("lager"), BausteinName::neu("Lager")),
            Ebenenort::Baustein(BausteinName::neu("Lager"))
        );
        assert_eq!(Ebenenort::teil(vec![]), None);
        assert_eq!(Ebenenort::teil(vec![glied("s1", "Stufe")]), Some(s1));
    }

    #[test]
    fn kamera_je_ebene_gemerkt() {
        let mut stand = Ebenenstand {
            kamera_steht: true,
            ..Ebenenstand::default()
        };
        let k = Kamera::default().geschwenkt(10.0, 20.0);
        let s1 = Ebenenort::Oberste.betreten(TeilName::neu("s1"), BausteinName::neu("Stufe"));
        assert_eq!(stand.wechsle(s1, k), None);
        assert!(!stand.kamera_steht, "neue Ebene wird eingepasst");
        stand.kamera_steht = true;
        assert_eq!(
            stand.wechsle(Ebenenort::Oberste, Kamera::default()),
            Some(k)
        );
        assert!(stand.kamera_steht);
    }
}
