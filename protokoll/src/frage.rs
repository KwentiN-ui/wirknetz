//! Anfragen des Browsers.

use serde::{Deserialize, Serialize};

use crate::antwort::Art;
use crate::kennung::{BlockName, GroesseName, ModellName, PunktName};

/// Rolle einer Größe in einer Frage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rolle {
    /// Bekannt mit diesem Wert, als Text so wie eingegeben (etwa `50e3`).
    Bekannt(String),
    /// Gesucht.
    Gesucht,
    /// Gewählt, aber weder bekannt noch gesucht; geht nicht in die Frage ein.
    Frei,
}

/// Eine Größe der Frage mit ihrer Rolle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eintrag {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Ihre Rolle.
    pub rolle: Rolle,
}

/// Eine Frage an ein Modell, Frageart "Verhalten".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frage {
    /// Das Modell.
    pub modell: ModellName,
    /// Gewählte Größen mit Rolle, in der Reihenfolge der Tabelle.
    pub groessen: Vec<Eintrag>,
    /// Ungleichungs-Blöcke, die als Nachweise ausgewertet werden.
    pub nachweise: Vec<BlockName>,
    /// Punkt, dessen Werte als Startwerte der Unbekannten dienen.
    pub start: Option<PunktName>,
    /// Zusatzblöcke der Frage als Text `Name: Formel`, etwa `Verhaeltnis: h = 0.175*b`.
    /// Sie gelten nur für diese Frage; eine Zusatz-Ungleichung wird Nachweis, wenn ihr Name
    /// unter [`Frage::nachweise`] steht.
    pub zusatz: Vec<String>,
    /// Gewählte Zeilen von Auswahlen, jede Auswahl höchstens einmal; überschreiben die
    /// Wahl des Startpunkts.
    pub wahlen: Vec<crate::Wahl>,
    /// Zusatzgrößen der Frage als Text wie eine `groesse`-Zeile ohne Schlüsselwort, etwa
    /// `vol [m^3] 1e-6..1 "Bauvolumen"`. Zusatzblöcke dürfen sie nennen, die Frage darf sie
    /// suchen, etwa als zusammengesetztes Ziel.
    pub zusatzgroessen: Vec<String>,
}

/// Schlüssel im Abfrageteil der Adresse.
const BEKANNT: &str = "bekannt";
const GESUCHT: &str = "gesucht";
const FREI: &str = "frei";
const NACHWEIS: &str = "nachweis";
const START: &str = "start";
const ZUSATZ: &str = "zusatz";
const WAHL: &str = "wahl";
const ZUSATZGROESSE: &str = "zusatzgroesse";

/// Alle Schlüssel, mit denen eine Frage im Abfrageteil steht; was sonst dort steht (Ansicht,
/// Auswahl, Verlauf), gehört nicht zur Frage.
pub const FRAGE_SCHLUESSEL: [&str; 8] = [
    BEKANNT,
    GESUCHT,
    FREI,
    NACHWEIS,
    START,
    ZUSATZ,
    WAHL,
    ZUSATZGROESSE,
];

impl Frage {
    /// Leere Frage an ein Modell.
    #[must_use]
    pub fn leer(modell: ModellName) -> Self {
        Self {
            modell,
            groessen: Vec::new(),
            nachweise: Vec::new(),
            start: None,
            zusatz: Vec::new(),
            wahlen: Vec::new(),
            zusatzgroessen: Vec::new(),
        }
    }

    /// Setzt die Wahl einer Auswahl; eine frühere Wahl derselben Auswahl wird ersetzt.
    pub fn waehle(&mut self, wahl: crate::Wahl) {
        match self.wahlen.iter_mut().find(|w| w.auswahl == wahl.auswahl) {
            Some(w) => *w = wahl,
            None => self.wahlen.push(wahl),
        }
    }

    /// `true`, wenn die Frage etwas sucht und damit gestellt werden kann: eine gesuchte
    /// Größe oder ein Nachweis.
    #[must_use]
    pub fn sucht_etwas(&self) -> bool {
        !self.nachweise.is_empty()
            || self.groessen.iter().any(|e| match e.rolle {
                Rolle::Gesucht => true,
                Rolle::Bekannt(_) | Rolle::Frei => false,
            })
    }

    /// Die Frage als Schlüssel-Wert-Paare für den Abfrageteil der Adresse, ohne Modell
    /// (das steht im Pfad). Bekannte Größen als `bekannt=S:50e3`.
    #[must_use]
    pub fn als_abfrage(&self) -> Vec<(&'static str, String)> {
        let mut paare: Vec<(&'static str, String)> = self
            .groessen
            .iter()
            .map(|e| match &e.rolle {
                Rolle::Bekannt(wert) => (BEKANNT, format!("{}:{wert}", e.groesse)),
                Rolle::Gesucht => (GESUCHT, e.groesse.to_string()),
                Rolle::Frei => (FREI, e.groesse.to_string()),
            })
            .collect();
        paare.extend(
            self.zusatzgroessen
                .iter()
                .map(|z| (ZUSATZGROESSE, z.clone())),
        );
        paare.extend(self.zusatz.iter().map(|z| (ZUSATZ, z.clone())));
        paare.extend(
            self.wahlen
                .iter()
                .map(|w| (WAHL, format!("{}:{}", w.auswahl, w.zeile))),
        );
        paare.extend(self.nachweise.iter().map(|b| (NACHWEIS, b.to_string())));
        if let Some(start) = &self.start {
            paare.push((START, start.to_string()));
        }
        paare
    }

    /// Liest die Frage aus den Paaren des Abfrageteils. Unbekannte Schlüssel werden
    /// übergangen; ob die Namen im Modell stehen, prüft der Server.
    #[must_use]
    pub fn aus_abfrage<'a>(
        modell: ModellName,
        paare: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        let mut frage = Self::leer(modell);
        for (schluessel, wert) in paare {
            let eintrag = |rolle| Eintrag {
                groesse: GroesseName::neu(wert),
                rolle,
            };
            match schluessel {
                BEKANNT => {
                    let (name, zahl) = wert.split_once(':').unwrap_or((wert, ""));
                    frage.groessen.push(Eintrag {
                        groesse: GroesseName::neu(name),
                        rolle: Rolle::Bekannt(zahl.to_owned()),
                    });
                }
                GESUCHT => frage.groessen.push(eintrag(Rolle::Gesucht)),
                FREI => frage.groessen.push(eintrag(Rolle::Frei)),
                NACHWEIS => frage.nachweise.push(BlockName::neu(wert)),
                START => frage.start = Some(PunktName::neu(wert)),
                ZUSATZ => frage.zusatz.push(wert.to_owned()),
                ZUSATZGROESSE => frage.zusatzgroessen.push(wert.to_owned()),
                WAHL => {
                    if let Some((auswahl, zeile)) = wert.split_once(':') {
                        frage.waehle(crate::Wahl {
                            auswahl: crate::AuswahlName::neu(auswahl.trim()),
                            zeile: crate::ZeilenName::neu(zeile.trim()),
                        });
                    }
                }
                _ => {}
            }
        }
        frage
    }
}

/// Name eines Zusatzblocks aus seiner Eingabe `Name: Formel` oder `faelle Name:` bzw.
/// `stufen Name: y ueber x` mit Zeilen darunter, `None` ohne Doppelpunkt oder ohne Namen.
/// Den Zusatzblock selbst liest der Server.
#[must_use]
pub fn zusatz_name(eingabe: &str) -> Option<&str> {
    let (name, _) = eingabe.split_once(':')?;
    let name = name.trim();
    let name = zusatz_fallwort(eingabe).map_or(name, |w| name[w.len()..].trim_start());
    (!name.is_empty()).then_some(name)
}

/// Schlüsselwort eines Blocks aus mehreren Zeilen (`faelle`, `stufen`, `kennlinie`) am
/// Anfang der Eingabe.
fn zusatz_fallwort(eingabe: &str) -> Option<&'static str> {
    let erstes = eingabe.split_whitespace().next()?;
    ["faelle", "stufen", "kennlinie"]
        .into_iter()
        .find(|w| *w == erstes)
}

/// `true`, wenn die Eingabe ein Block aus mehreren Zeilen ist: ein Fallblock, eine
/// Stufentabelle oder eine Kennlinie (`faelle Name:`, `stufen Name: y ueber x`,
/// `kennlinie Name: y ueber x`, Fälle oder Stützpunkte in den Zeilen darunter).
#[must_use]
pub fn zusatz_ist_mehrzeilig(eingabe: &str) -> bool {
    zusatz_fallwort(eingabe).is_some()
}

/// `true`, wenn die Eingabe eines Zusatzblocks eine Ungleichung ist (`<=` oder `>=`); nur
/// eine Ungleichung kann Nachweis sein. Ein Block aus mehreren Zeilen ist keine.
#[must_use]
pub fn zusatz_ist_ungleichung(eingabe: &str) -> bool {
    !zusatz_ist_mehrzeilig(eingabe)
        && eingabe
            .split_once(':')
            .is_some_and(|(_, formel)| formel.contains("<=") || formel.contains(">="))
}

/// Vorgeschlagener Zusatzblock für eine Formel im Wertfeld einer Größe: `Formel g: g = Formel`.
#[must_use]
pub fn zusatz_aus_wertfeld(groesse: &GroesseName, eingabe: &str) -> String {
    format!("Formel {groesse}: {groesse} = {}", eingabe.trim())
}

/// Suche nach Größen oder Nachweis-Blöcken eines Modells.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuchAnfrage {
    /// Das Modell.
    pub modell: ModellName,
    /// Suchtext; Groß- und Kleinschreibung zählt nicht.
    pub text: String,
    /// Nur Größen dieser Art; bei der Suche nach Blöcken ohne Bedeutung.
    pub art: Option<Art>,
    /// Größen, die schon in der Auflistung stehen; sie zählen nicht als Treffer.
    /// Bei der Suche nach Blöcken ohne Bedeutung.
    pub ohne: Vec<GroesseName>,
    /// Nachweise, die schon gewählt sind; sie zählen nicht als Treffer.
    /// Bei der Suche nach Größen ohne Bedeutung.
    #[serde(default)]
    pub ohne_bloecke: Vec<BlockName>,
}

/// Eingabe einer Zahl mit Dezimalkomma (`4,5`, `-0,25e3`, `,5`) in Punktschreibweise; jede
/// andere Eingabe (auch eine Formel wie `max(a, b)`) bleibt, wie sie ist.
#[must_use]
pub fn dezimalpunkt(text: &str) -> std::borrow::Cow<'_, str> {
    let t = text.trim();
    let ohne_vorzeichen = t.strip_prefix(['+', '-']).unwrap_or(t);
    let (mantisse, exponent) = match ohne_vorzeichen.find(['e', 'E']) {
        Some(i) => ohne_vorzeichen.split_at(i),
        None => (ohne_vorzeichen, ""),
    };
    let exponent_gut = exponent.is_empty() || {
        let e = &exponent[1..];
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && e.bytes().all(|b| b.is_ascii_digit())
    };
    let zahl_mit_komma = mantisse.split_once(',').is_some_and(|(vor, nach)| {
        !nach.is_empty()
            && vor.bytes().all(|b| b.is_ascii_digit())
            && nach.bytes().all(|b| b.is_ascii_digit())
    });
    if zahl_mit_komma && exponent_gut {
        std::borrow::Cow::Owned(t.replacen(',', ".", 1))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zusatz_fallblock_name() {
        let t = "stufen Z: f ueber q\n  bis 1: 5\n  sonst: 7";
        assert_eq!(zusatz_name(t), Some("Z"));
        assert!(zusatz_ist_mehrzeilig(t));
        let f = "faelle Y:\n  wenn x <= 1: y = 0\n  sonst: y = 1";
        assert_eq!(zusatz_name(f), Some("Y"));
        assert!(!zusatz_ist_ungleichung(f));
        assert_eq!(zusatz_name("Probe: a <= b"), Some("Probe"));
        assert!(zusatz_ist_ungleichung("Probe: a <= b"));
        assert!(!zusatz_ist_mehrzeilig("faellig: a = b"));
        let k = "kennlinie K: F ueber s\n  0: 0\n  0.01: 100";
        assert_eq!(zusatz_name(k), Some("K"));
        assert!(zusatz_ist_mehrzeilig(k));
    }

    #[test]
    fn adresse_hin_und_zurueck() {
        let frage = Frage {
            modell: ModellName::neu("messgeraet"),
            groessen: vec![
                Eintrag {
                    groesse: GroesseName::neu("S"),
                    rolle: Rolle::Bekannt("50e3".into()),
                },
                Eintrag {
                    groesse: GroesseName::neu("eps"),
                    rolle: Rolle::Gesucht,
                },
                Eintrag {
                    groesse: GroesseName::neu("m"),
                    rolle: Rolle::Frei,
                },
            ],
            nachweise: vec![BlockName::neu("Spannungs nachweis, 1")],
            start: Some(PunktName::neu("Bezug")),
            zusatz: vec![
                "Verhaeltnis: h = 0.175*b".into(),
                "Probe: eps*E <= 200e6".into(),
            ],
            wahlen: vec![crate::Wahl {
                auswahl: crate::AuswahlName::neu("Werkstoff"),
                zeile: crate::ZeilenName::neu("S355"),
            }],
            zusatzgroessen: vec![],
        };
        let paare = frage.als_abfrage();
        let zurueck = Frage::aus_abfrage(
            ModellName::neu("messgeraet"),
            paare.iter().map(|(k, v)| (*k, v.as_str())),
        );
        assert_eq!(zurueck, frage);
    }

    #[test]
    fn dezimalkomma_wird_punkt() {
        assert_eq!(dezimalpunkt("4,5"), "4.5");
        assert_eq!(dezimalpunkt(" -0,25e3 "), "-0.25e3");
        assert_eq!(dezimalpunkt(",5"), ".5");
        assert_eq!(dezimalpunkt("4.5"), "4.5");
        assert_eq!(dezimalpunkt("max(a, b)"), "max(a, b)");
        assert_eq!(dezimalpunkt("1,2,3"), "1,2,3");
        assert_eq!(dezimalpunkt("4,"), "4,");
    }

    /// Zeilennamen der Praxis (Kern M25: jeder Text ohne Anführungszeichen und
    /// Zeilenumbruch) kommen heil durch die Paare der Adresse: Getrennt wird am ersten
    /// Doppelpunkt, und der Name einer Auswahl hat keinen.
    #[test]
    fn wahl_mit_sonderzeichen_hin_und_zurueck() {
        let mut frage = Frage::leer(ModellName::neu("lager"));
        for (auswahl, zeile) in [
            ("Lager", "6204"),
            ("Klasse", "8.8"),
            ("Gewinde", "M10x1,5"),
            ("Profil", "IPE 200"),
            ("s1.Passung", "H7/h6: fest = 1 & \u{fc}"),
        ] {
            frage.waehle(crate::Wahl {
                auswahl: crate::AuswahlName::neu(auswahl),
                zeile: crate::ZeilenName::neu(zeile),
            });
        }
        let paare = frage.als_abfrage();
        assert_eq!(paare[2], (WAHL, "Gewinde:M10x1,5".to_owned()));
        let zurueck = Frage::aus_abfrage(
            ModellName::neu("lager"),
            paare.iter().map(|(k, v)| (*k, v.as_str())),
        );
        assert_eq!(zurueck, frage);
    }
}
