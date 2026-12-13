//! Die Frage als typisierter Zustand des Fensters, je Datei eine.
//!
//! In der Leptos-Oberfläche stand die Frage in der Adresse; hier ist sie ein Wert
//! ([`Fragestand`]): die `protokoll::Frage`, die Vorgabe der Suche und der Name der geöffneten
//! gespeicherten Frage. Alle Änderungen sind reine Funktionen darauf, damit sie ohne Fenster
//! testbar sind. Die Paare der Adresse gibt es nur noch als Format der gespeicherten Fragen
//! (`question` im Text) und der Vorschläge.

use std::collections::HashMap;

use protokoll::{
    BlockName, DateiPfad, Eintrag, Frage, GespeicherteFrage, GroesseName, ModellName, PunktInfo,
    Rolle, Suchvorgabe,
};

/// Die Rolle einer Größe, wie sie die Tabelle wählt (ohne Wert).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rollenwahl {
    /// Bekannt mit einem Wert.
    Bekannt,
    /// Gesucht.
    Gesucht,
    /// Gewählt, aber nicht in der Frage.
    Frei,
}

impl Rollenwahl {
    /// Alle in der Reihenfolge der Auswahl.
    pub const ALLE: [Self; 3] = [Self::Bekannt, Self::Gesucht, Self::Frei];

    /// Die Wahl zu einer Rolle.
    #[must_use]
    pub fn von(rolle: &Rolle) -> Self {
        match rolle {
            Rolle::Bekannt(_) => Self::Bekannt,
            Rolle::Gesucht => Self::Gesucht,
            Rolle::Frei => Self::Frei,
        }
    }

    /// Name in der Auswahl.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Bekannt => t!("bekannt", "known"),
            Self::Gesucht => t!("gesucht", "sought"),
            Self::Frei => t!("frei", "free"),
        }
    }

    /// Kennwort für das `value` der Auswahl (unabhängig von der Sprache).
    #[must_use]
    pub const fn kennwort(self) -> &'static str {
        match self {
            Self::Bekannt => "bekannt",
            Self::Gesucht => "gesucht",
            Self::Frei => "frei",
        }
    }

    /// Aus dem Kennwort; `None` bei einem fremden Wort.
    #[must_use]
    pub fn aus_kennwort(wort: &str) -> Option<Self> {
        Self::ALLE.into_iter().find(|r| r.kennwort() == wort)
    }
}

/// Die Frage an eine Datei mit allem, was zu ihr gehört.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragestand {
    /// Die Frage.
    pub frage: Frage,
    /// Vorgabe der Suche nach dem Besten (Ziel, optimierte Größen, Auslegungsfälle).
    pub vorgabe: Suchvorgabe,
    /// Die gespeicherte Frage, aus der diese hervorging (Name im Text), falls eine.
    pub gespeichert: Option<String>,
}

impl Fragestand {
    /// Leere Frage an ein Modell.
    #[must_use]
    pub fn leer(modell: ModellName) -> Self {
        Self {
            frage: Frage::leer(modell),
            vorgabe: Suchvorgabe::default(),
            gespeichert: None,
        }
    }

    /// Frage und Vorgabe aus den Paaren einer gespeicherten Frage oder eines Vorschlags.
    #[must_use]
    pub fn aus_paaren(
        modell: ModellName,
        paare: &[(String, String)],
        gespeichert: Option<String>,
    ) -> Self {
        let roh = || paare.iter().map(|(k, w)| (k.as_str(), w.as_str()));
        Self {
            frage: Frage::aus_abfrage(modell, roh()),
            vorgabe: Suchvorgabe::aus_abfrage(roh()),
            gespeichert,
        }
    }

    /// Frage und Vorgabe als Paare zum Speichern (Abschnitt `question`).
    #[must_use]
    pub fn paare(&self) -> Vec<(String, String)> {
        self.frage
            .als_abfrage()
            .into_iter()
            .chain(self.vorgabe.als_abfrage())
            .map(|(k, w)| (k.to_owned(), w))
            .collect()
    }

    /// Ob die Frage leer ist (keine Größe, kein Nachweis).
    #[must_use]
    pub fn ist_leer(&self) -> bool {
        self.frage.groessen.is_empty() && self.frage.nachweise.is_empty()
    }

    /// Ob die Frage von der gespeicherten abweicht, aus der sie hervorging; `None` ohne
    /// gespeicherte Frage oder wenn es sie in der Datei nicht mehr gibt.
    #[must_use]
    pub fn geaendert(&self, gespeicherte: &[GespeicherteFrage]) -> Option<bool> {
        let name = self.gespeichert.as_ref()?;
        let g = gespeicherte.iter().find(|g| &g.name == name)?;
        Some(!g.gleich(&self.frage.modell, &self.frage, &self.vorgabe))
    }

    /// Der Eintrag einer Größe, falls sie in der Frage steht.
    #[must_use]
    pub fn eintrag(&self, g: &GroesseName) -> Option<&Eintrag> {
        self.frage.groessen.iter().find(|e| &e.groesse == g)
    }

    /// Nimmt `g` mit `rolle` auf; steht sie schon in der Frage, bekommt sie die Rolle (ein
    /// Wert bleibt, wenn die neue Rolle bekannt ohne Wert ist).
    pub fn nimm_auf(&mut self, g: GroesseName, rolle: Rolle) {
        match self.frage.groessen.iter_mut().find(|e| e.groesse == g) {
            Some(e) => {
                let alt = std::mem::replace(&mut e.rolle, Rolle::Frei);
                e.rolle = match (alt, rolle) {
                    (Rolle::Bekannt(w), Rolle::Bekannt(neu)) if neu.trim().is_empty() => {
                        Rolle::Bekannt(w)
                    }
                    (_, neu) => neu,
                };
            }
            None => self.frage.groessen.push(Eintrag { groesse: g, rolle }),
        }
    }

    /// Wechselt die Rolle von `g`. Beim Wechsel auf bekannt bekommt die Größe `vorschlag` als
    /// Wert (etwa ihren Wert aus der letzten Antwort), sonst bleibt das Feld leer.
    pub fn setze_rolle(&mut self, g: &GroesseName, wahl: Rollenwahl, vorschlag: Option<String>) {
        let Some(e) = self.frage.groessen.iter_mut().find(|e| &e.groesse == g) else {
            return;
        };
        e.rolle = match (wahl, &e.rolle) {
            (Rollenwahl::Bekannt, Rolle::Bekannt(w)) => Rolle::Bekannt(w.clone()),
            (Rollenwahl::Bekannt, Rolle::Gesucht | Rolle::Frei) => {
                Rolle::Bekannt(vorschlag.unwrap_or_default())
            }
            (Rollenwahl::Gesucht, _) => Rolle::Gesucht,
            (Rollenwahl::Frei, _) => Rolle::Frei,
        };
        if wahl != Rollenwahl::Bekannt {
            self.frage.bereiche.retain(|b| &b.groesse != g);
        }
    }

    /// Setzt den Wert einer bekannten Größe (Text wie eingegeben). Eine Größe, die nicht
    /// bekannt ist, bleibt unverändert.
    pub fn setze_wert(&mut self, g: &GroesseName, text: String) {
        if let Some(Eintrag {
            rolle: Rolle::Bekannt(w),
            ..
        }) = self.frage.groessen.iter_mut().find(|e| &e.groesse == g)
        {
            *w = text;
        }
    }

    /// Nimmt `g` aus der Frage, samt Bereich und Rolle in der Suche.
    pub fn entferne(&mut self, g: &GroesseName) {
        self.frage.groessen.retain(|e| &e.groesse != g);
        self.frage.bereiche.retain(|b| &b.groesse != g);
        self.vorgabe.optimiert.retain(|o| &o.groesse != g);
        if self.vorgabe.ziel.as_ref().is_some_and(|(z, _)| z == g) {
            self.vorgabe.ziel = None;
        }
    }

    /// Nimmt einen Nachweis auf (höchstens einmal).
    pub fn nimm_nachweis(&mut self, b: BlockName) {
        if !self.frage.nachweise.contains(&b) {
            self.frage.nachweise.push(b);
        }
    }

    /// Nimmt einen Nachweis aus der Frage.
    pub fn entferne_nachweis(&mut self, b: &BlockName) {
        self.frage.nachweise.retain(|n| n != b);
    }

    /// Übernimmt einen Punkt: Seine Eingänge (nicht die Folgewerte) werden bekannt mit
    /// seinem Wert, außer wo eine Größe gesucht ist; seine Wahlen gelten; er wird
    /// Startpunkt.
    pub fn uebernimm_punkt(&mut self, punkt: &PunktInfo) {
        for pw in punkt.werte.iter().filter(|pw| !pw.folge) {
            let text = format!("{}", pw.wert);
            match self
                .frage
                .groessen
                .iter_mut()
                .find(|e| e.groesse == pw.groesse.name)
            {
                Some(Eintrag {
                    rolle: Rolle::Gesucht,
                    ..
                }) => {}
                Some(e) => e.rolle = Rolle::Bekannt(text),
                None => self.frage.groessen.push(Eintrag {
                    groesse: pw.groesse.name.clone(),
                    rolle: Rolle::Bekannt(text),
                }),
            }
        }
        for w in &punkt.wahlen {
            self.frage.waehle(w.clone());
        }
        self.frage.start = Some(punkt.name.clone());
    }

    /// Ob die bekannten Eingänge von den Werten des Startpunkts abweichen (dann bietet die
    /// Spalte „zurück zum Punkt“ an).
    #[must_use]
    pub fn weicht_ab_von(&self, punkt: &PunktInfo) -> bool {
        let zahl = |t: &str| protokoll::dezimalpunkt(t).trim().parse::<f64>().ok();
        punkt.werte.iter().filter(|pw| !pw.folge).any(|pw| {
            match self.eintrag(&pw.groesse.name).map(|e| &e.rolle) {
                Some(Rolle::Bekannt(w)) => zahl(w).is_none_or(|x| !nahe(x, pw.wert)),
                Some(Rolle::Gesucht | Rolle::Frei) | None => false,
            }
        }) || punkt.wahlen.iter().any(|w| !self.frage.wahlen.contains(w))
    }
}

/// Gleich bis auf Rundung der Textform.
fn nahe(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(f64::MIN_POSITIVE)
}

/// Die Fragen eines Fensters, je Datei eine. Der Wechsel der Datei behält die Frage der
/// vorigen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fragen {
    je_datei: HashMap<DateiPfad, Fragestand>,
}

impl Fragen {
    /// Die Frage an `datei`; eine leere, wenn noch keine gestellt ist.
    #[must_use]
    pub fn von(&self, datei: &DateiPfad) -> Fragestand {
        self.je_datei
            .get(datei)
            .cloned()
            .unwrap_or_else(|| Fragestand::leer(datei.modell()))
    }

    /// Die Frage an `datei` zum Ändern; legt eine leere an, wenn noch keine da ist.
    pub fn fuer(&mut self, datei: &DateiPfad) -> &mut Fragestand {
        self.je_datei
            .entry(datei.clone())
            .or_insert_with(|| Fragestand::leer(datei.modell()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protokoll::{GroesseInfo, PunktName, PunktWert};

    fn g(n: &str) -> GroesseName {
        GroesseName::neu(n)
    }

    fn stand() -> Fragestand {
        Fragestand::leer(ModellName::neu("m"))
    }

    #[test]
    fn rolle_wechseln_behaelt_wert_nur_als_bekannt() {
        let mut s = stand();
        s.nimm_auf(g("S"), Rolle::Bekannt("50e3".into()));
        s.nimm_auf(g("b"), Rolle::Gesucht);
        // Aufnehmen einer schon bekannten Größe ohne Wert behält den Wert.
        s.nimm_auf(g("S"), Rolle::Bekannt(String::new()));
        assert_eq!(
            s.eintrag(&g("S")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("50e3".into()))
        );
        s.setze_rolle(&g("S"), Rollenwahl::Gesucht, None);
        assert_eq!(s.eintrag(&g("S")).map(|e| &e.rolle), Some(&Rolle::Gesucht));
        // Gesucht → bekannt nimmt den Vorschlag (Wert der letzten Antwort).
        s.setze_rolle(&g("b"), Rollenwahl::Bekannt, Some("0.07".into()));
        assert_eq!(
            s.eintrag(&g("b")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("0.07".into()))
        );
        s.setze_wert(&g("b"), "0,08".into());
        assert_eq!(
            s.eintrag(&g("b")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("0,08".into()))
        );
        // Wert setzen trifft keine gesuchte Größe.
        s.setze_wert(&g("S"), "1".into());
        assert_eq!(s.eintrag(&g("S")).map(|e| &e.rolle), Some(&Rolle::Gesucht));
        s.entferne(&g("S"));
        assert!(s.eintrag(&g("S")).is_none());
        assert_eq!(s.frage.groessen.len(), 1);
    }

    #[test]
    fn speichern_und_oeffnen_ergeben_dieselbe_frage() {
        let mut s = stand();
        s.nimm_auf(g("S"), Rolle::Bekannt("50e3".into()));
        s.nimm_auf(g("eps"), Rolle::Gesucht);
        s.nimm_nachweis(BlockName::neu("Spannung"));
        s.nimm_nachweis(BlockName::neu("Spannung"));
        assert_eq!(s.frage.nachweise.len(), 1);
        let zurueck = Fragestand::aus_paaren(s.frage.modell.clone(), &s.paare(), None);
        assert_eq!(zurueck.frage, s.frage);
        assert_eq!(zurueck.vorgabe, s.vorgabe);
        let gespeichert = GespeicherteFrage {
            name: "Betrieb".into(),
            beschreibung: None,
            zeile: 1,
            abfrage: s.paare(),
            stellbar: true,
            hindernisse: Vec::new(),
        };
        let mut offen = Fragestand::aus_paaren(
            s.frage.modell.clone(),
            &gespeichert.abfrage,
            Some("Betrieb".into()),
        );
        assert_eq!(
            offen.geaendert(std::slice::from_ref(&gespeichert)),
            Some(false)
        );
        offen.setze_wert(&g("S"), "60e3".into());
        assert_eq!(
            offen.geaendert(std::slice::from_ref(&gespeichert)),
            Some(true)
        );
        assert_eq!(stand().geaendert(&[gespeichert]), None);
    }

    #[test]
    fn punkt_uebernehmen_laesst_gesuchte_stehen() {
        let info = |n: &str| GroesseInfo {
            name: g(n),
            einheit: "1".into(),
            art: protokoll::Art::Waehlbar,
            beschreibung: String::new(),
            bereich: None,
            wertart: protokoll::Wertart::Positiv,
            herkunft: protokoll::Herkunft::default(),
            menge: protokoll::Wertemenge::default(),
            anschluss: false,
            lauf: protokoll::Laufrolle::Keine,
            formel: None,
        };
        let punkt = PunktInfo {
            name: PunktName::neu("Bezug"),
            werte: vec![
                PunktWert {
                    groesse: info("a"),
                    wert: 2.0,
                    folge: false,
                },
                PunktWert {
                    groesse: info("b"),
                    wert: 3.0,
                    folge: false,
                },
                PunktWert {
                    groesse: info("c"),
                    wert: 5.0,
                    folge: true,
                },
            ],
            wahlen: Vec::new(),
        };
        let mut s = stand();
        s.nimm_auf(g("b"), Rolle::Gesucht);
        s.uebernimm_punkt(&punkt);
        assert_eq!(
            s.eintrag(&g("a")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("2".into()))
        );
        assert_eq!(s.eintrag(&g("b")).map(|e| &e.rolle), Some(&Rolle::Gesucht));
        assert!(s.eintrag(&g("c")).is_none());
        assert_eq!(s.frage.start, Some(PunktName::neu("Bezug")));
        assert!(!s.weicht_ab_von(&punkt));
        s.setze_wert(&g("a"), "2,5".into());
        assert!(s.weicht_ab_von(&punkt));
    }

    #[test]
    fn fragen_je_datei() {
        let mut f = Fragen::default();
        let a = DateiPfad::aus_modell(&ModellName::neu("a")).ok();
        let b = DateiPfad::aus_modell(&ModellName::neu("b")).ok();
        let (Some(a), Some(b)) = (a, b) else {
            return;
        };
        f.fuer(&a).nimm_auf(g("x"), Rolle::Gesucht);
        assert_eq!(f.von(&a).frage.groessen.len(), 1);
        assert!(f.von(&b).ist_leer());
        assert_eq!(f.von(&b).frage.modell, ModellName::neu("b"));
    }
}
