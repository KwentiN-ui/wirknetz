//! Anfragen der App.

use serde::{Deserialize, Serialize};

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
    /// Bekannte Größen, die statt eines Werts eine Spanne durchlaufen (Frage über einen
    /// Bereich, Scheibe 6 Teil C). Jede steht zugleich unter [`Frage::groessen`] als bekannt
    /// mit dem Wert, an dem die übrigen Werkzeuge rechnen.
    #[serde(default)]
    pub bereiche: Vec<Bereichsangabe>,
    /// Bekannte Größen, die um ihren Wert streuen (`uncertain`), mit der Spanne, in der
    /// der wahre Wert liegen kann. Jede steht zugleich unter [`Frage::groessen`] als
    /// bekannt (oder ist eine Katalogspalte); die Antwort zeigt das Unschärfe-Band.
    #[serde(default)]
    pub streuungen: Vec<Bereichsangabe>,
    /// Bekannte Größen, die in dieser Frage fest bleiben (`fixed`): ohne Schieber, nicht
    /// im Einfluss. Jede steht zugleich unter [`Frage::groessen`] als bekannt.
    #[serde(default)]
    pub konstanten: Vec<GroesseName>,
    /// Die Spanne der geteilten Laufgröße (`span Time = 0..t_end`, K9): Laufgröße und
    /// Grenzen als Text (Zahl mit Einheit oder Formel). Ohne sie ist die Frage stationär.
    /// In der Adresse `spanne=Time:0[s]..2[s]`.
    #[serde(default)]
    pub spanne: Option<Bereichsangabe>,
    /// Diskrete Achsen (V4): Variantentabellen und Größen mit Wertemenge unter `range`
    /// oder `optimize`, in der Reihenfolge der Frage (die letzte läuft am schnellsten).
    /// Ihr Wert am Arbeitspunkt (Wahl der Tabelle, Wert der Größe) steht wie sonst unter
    /// [`Frage::wahlen`] und [`Frage::groessen`]; [`Frage::ohne_achsenwerte`] nimmt ihn
    /// heraus. In der Adresse `bereichstabelle=Form`, `suchgroesse=n_R:2..8`,
    /// `achsenzeile=Form:Rohr`.
    #[serde(default)]
    pub achsen: Vec<Frageachse>,
}

/// Eine diskrete Achse der Frage: über einen Bereich (`range`, jede Kombination wird
/// gerechnet) oder gesucht (`optimize`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frageachse {
    /// Tabelle mit Zeilen oder Größe mit Spanne.
    pub angabe: crate::Achsenangabe,
    /// `true` unter `optimize`, `false` unter `range`.
    pub suche: bool,
}

impl Frageachse {
    /// Name der Tabelle oder Größe.
    #[must_use]
    pub fn name(&self) -> &str {
        match &self.angabe {
            crate::Achsenangabe::Tabelle { tabelle, .. } => tabelle.als_str(),
            crate::Achsenangabe::Groesse { groesse, .. } => groesse.als_str(),
        }
    }

    /// `true` für eine Variantentabelle.
    #[must_use]
    pub const fn ist_tabelle(&self) -> bool {
        matches!(self.angabe, crate::Achsenangabe::Tabelle { .. })
    }
}

/// Eine bekannte Größe über einer Spanne, die Grenzen als Text wie eingegeben; beide leer
/// heißt: der Bereich der Größe im Modell. In der Adresse `bereich=Q:1000..5000`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bereichsangabe {
    /// Die Größe.
    pub groesse: GroesseName,
    /// Untere Grenze.
    pub von: String,
    /// Obere Grenze.
    pub bis: String,
}

impl Bereichsangabe {
    /// Aus dem Wert in der Adresse (`Q:1000..5000` oder `Q`).
    #[must_use]
    pub fn aus_wert(wert: &str) -> Self {
        let (name, spanne) = wert.split_once(':').unwrap_or((wert, ""));
        let (von, bis) = spanne.split_once("..").unwrap_or((spanne, ""));
        Self {
            groesse: GroesseName::neu(name.trim()),
            von: von.trim().to_owned(),
            bis: bis.trim().to_owned(),
        }
    }

    /// Der Wert in der Adresse.
    #[must_use]
    pub fn als_wert(&self) -> String {
        if self.von.trim().is_empty() && self.bis.trim().is_empty() {
            self.groesse.to_string()
        } else {
            format!("{}:{}..{}", self.groesse, self.von.trim(), self.bis.trim())
        }
    }

    /// Die Spanne als Zahlen (Dezimalkomma erlaubt); `None`, wenn eine Grenze fehlt oder
    /// keine endliche Zahl ist.
    #[must_use]
    pub fn spanne(&self) -> Option<(f64, f64)> {
        let lies = |t: &str| {
            dezimalpunkt(t.trim())
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite())
        };
        Some((lies(&self.von)?, lies(&self.bis)?))
    }
}

/// Schlüssel im Abfrageteil der Adresse.
const BEKANNT: &str = "bekannt";
const GESUCHT: &str = "gesucht";
const FREI: &str = "frei";
const NACHWEIS: &str = "nachweis";
const START: &str = "start";
const ZUSATZ: &str = "zusatz";
const WAHL: &str = "wahl";
/// Schlüssel einer Größe über einem Bereich (mehrfach), Wert `Q:1000..5000`.
pub const BEREICH_SCHLUESSEL: &str = "bereich";
/// Schlüssel einer streuenden Größe (mehrfach), Wert `E:200e9..215e9`.
pub const STREUT: &str = "streut";
/// Schlüssel der Spanne der geteilten Laufgröße (einmal), Wert `Time:0[s]..2[s]`.
pub const SPANNE: &str = "spanne";
/// Schlüssel einer festen Größe (mehrfach), Wert der Name.
pub const KONSTANT: &str = "konstant";
/// Schlüssel einer Tabelle unter `range` (mehrfach), Wert der Name.
pub const BEREICHSTABELLE: &str = "bereichstabelle";
/// Schlüssel einer Tabelle unter `optimize` (mehrfach), Wert der Name.
pub const SUCHTABELLE: &str = "suchtabelle";
/// Schlüssel einer Größe mit Wertemenge unter `range`, Wert `n_R:2..8` oder `n_R`.
pub const BEREICHSGROESSE: &str = "bereichsgroesse";
/// Schlüssel einer Größe mit Wertemenge unter `optimize`, Wert wie [`BEREICHSGROESSE`].
pub const SUCHGROESSE: &str = "suchgroesse";
/// Schlüssel einer Zeile der Teilmenge einer Tabellenachse (mehrfach), Wert `Form:Rohr`.
/// Ohne solche Zeilen läuft die Achse über alle Zeilen.
pub const ACHSENZEILE: &str = "achsenzeile";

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
            bereiche: Vec::new(),
            streuungen: Vec::new(),
            konstanten: Vec::new(),
            spanne: None,
            achsen: Vec::new(),
        }
    }

    /// Die Achse einer Tabelle oder Größe, wenn sie eine ist.
    #[must_use]
    pub fn achse(&self, name: &str) -> Option<&Frageachse> {
        self.achsen.iter().find(|a| a.name() == name)
    }

    /// `true`, wenn die Frage über diskrete Achsen geht (Antwort als Variantentabelle).
    #[must_use]
    pub fn hat_achsen(&self) -> bool {
        !self.achsen.is_empty()
    }

    /// Die Frage ohne die Werte der Achsen am Arbeitspunkt: keine Wahl einer Tabellenachse,
    /// keine Größenachse und keine der `optimiert` genannten Größen (ihr Wert ist der der
    /// gezeigten Variante; ohne ihn sucht der Kern vom Raster aus). So
    /// gespeichert oder verglichen, hängt sie nicht davon ab, welche Variante gerade der
    /// Arbeitspunkt ist; die Variantentabelle rechnet mit ihr.
    #[must_use]
    pub fn ohne_achsenwerte(&self, optimiert: &[GroesseName]) -> Self {
        let mut f = self.clone();
        if f.achsen.is_empty() {
            return f;
        }
        let achsen = f.achsen.clone();
        f.wahlen.retain(|w| {
            !achsen
                .iter()
                .any(|a| a.ist_tabelle() && a.name() == w.auswahl.als_str())
        });
        f.groessen.retain(|e| {
            !optimiert.contains(&e.groesse)
                && !achsen
                    .iter()
                    .any(|a| !a.ist_tabelle() && a.name() == e.groesse.als_str())
        });
        f
    }

    /// Die Spanne einer streuenden Größe.
    #[must_use]
    pub fn streuung(&self, g: &GroesseName) -> Option<&Bereichsangabe> {
        self.streuungen.iter().find(|b| b.groesse == *g)
    }

    /// Ob eine Größe in dieser Frage fest bleibt.
    #[must_use]
    pub fn ist_konstant(&self, g: &GroesseName) -> bool {
        self.konstanten.contains(g)
    }

    /// Die Spanne einer Größe über einem Bereich.
    #[must_use]
    pub fn bereich(&self, g: &GroesseName) -> Option<&Bereichsangabe> {
        self.bereiche.iter().find(|b| b.groesse == *g)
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
            self.bereiche
                .iter()
                .map(|b| (BEREICH_SCHLUESSEL, b.als_wert())),
        );
        paare.extend(self.spanne.iter().map(|b| (SPANNE, b.als_wert())));
        paare.extend(self.streuungen.iter().map(|b| (STREUT, b.als_wert())));
        paare.extend(self.konstanten.iter().map(|g| (KONSTANT, g.to_string())));
        for a in &self.achsen {
            match &a.angabe {
                crate::Achsenangabe::Tabelle { tabelle, zeilen } => {
                    let k = if a.suche {
                        SUCHTABELLE
                    } else {
                        BEREICHSTABELLE
                    };
                    paare.push((k, tabelle.to_string()));
                    paare.extend(
                        zeilen
                            .iter()
                            .map(|z| (ACHSENZEILE, format!("{tabelle}:{z}"))),
                    );
                }
                crate::Achsenangabe::Groesse { groesse, von, bis } => {
                    let k = if a.suche {
                        SUCHGROESSE
                    } else {
                        BEREICHSGROESSE
                    };
                    let b = Bereichsangabe {
                        groesse: groesse.clone(),
                        von: von.clone(),
                        bis: bis.clone(),
                    };
                    paare.push((k, b.als_wert()));
                }
            }
        }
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

    /// Nimmt ein Paar der Adresse zu einer Achse auf (`bereichstabelle`, `suchgroesse`,
    /// `achsenzeile` …); jede Achse höchstens einmal.
    fn nimm_achsenpaar(&mut self, schluessel: &str, wert: &str) {
        let frage = self;
        match schluessel {
            BEREICHSTABELLE | SUCHTABELLE => {
                let name = wert.trim();
                if !name.is_empty() && frage.achse(name).is_none() {
                    frage.achsen.push(Frageachse {
                        angabe: crate::Achsenangabe::Tabelle {
                            tabelle: crate::AuswahlName::neu(name),
                            zeilen: Vec::new(),
                        },
                        suche: schluessel == SUCHTABELLE,
                    });
                }
            }
            BEREICHSGROESSE | SUCHGROESSE => {
                let b = Bereichsangabe::aus_wert(wert);
                if !b.groesse.als_str().is_empty() && frage.achse(b.groesse.als_str()).is_none() {
                    frage.achsen.push(Frageachse {
                        angabe: crate::Achsenangabe::Groesse {
                            groesse: b.groesse,
                            von: b.von,
                            bis: b.bis,
                        },
                        suche: schluessel == SUCHGROESSE,
                    });
                }
            }
            ACHSENZEILE => {
                if let Some((tabelle, zeile)) = wert.split_once(':') {
                    let zeile = crate::ZeilenName::neu(zeile.trim());
                    if let Some(Frageachse {
                        angabe: crate::Achsenangabe::Tabelle { tabelle: t, zeilen },
                        ..
                    }) = frage.achsen.iter_mut().find(|a| a.name() == tabelle.trim())
                        && *t == crate::AuswahlName::neu(tabelle.trim())
                        && !zeilen.contains(&zeile)
                    {
                        zeilen.push(zeile);
                    }
                }
            }
            _ => {}
        }
    }

    /// Liest die Frage aus den Paaren des Abfrageteils. Unbekannte Schlüssel werden
    /// übergangen; ob die Namen im Modell stehen, prüft der Dienst.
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
                WAHL => {
                    if let Some((auswahl, zeile)) = wert.split_once(':') {
                        frage.waehle(crate::Wahl {
                            auswahl: crate::AuswahlName::neu(auswahl.trim()),
                            zeile: crate::ZeilenName::neu(zeile.trim()),
                        });
                    }
                }
                STREUT => {
                    let b = Bereichsangabe::aus_wert(wert);
                    if !b.groesse.als_str().is_empty() && frage.streuung(&b.groesse).is_none() {
                        frage.streuungen.push(b);
                    }
                }
                SPANNE => {
                    let b = Bereichsangabe::aus_wert(wert);
                    if !b.groesse.als_str().is_empty() {
                        frage.spanne = Some(b);
                    }
                }
                KONSTANT => {
                    let g = GroesseName::neu(wert.trim());
                    if !g.als_str().is_empty() && !frage.ist_konstant(&g) {
                        frage.konstanten.push(g);
                    }
                }
                BEREICH_SCHLUESSEL => {
                    let b = Bereichsangabe::aus_wert(wert);
                    if !b.groesse.als_str().is_empty() && frage.bereich(&b.groesse).is_none() {
                        frage.bereiche.push(b);
                    }
                }
                BEREICHSTABELLE | SUCHTABELLE | BEREICHSGROESSE | SUCHGROESSE | ACHSENZEILE => {
                    frage.nimm_achsenpaar(schluessel, wert);
                }
                _ => {}
            }
        }
        // Eine Größe über einem Bereich ist bekannt; fehlt ihr Wert in der Adresse, wählt
        // ihn der Dienst (Startpunkt oder Mitte der Spanne).
        for b in &frage.bereiche {
            if !frage.groessen.iter().any(|e| e.groesse == b.groesse) {
                frage.groessen.push(Eintrag {
                    groesse: b.groesse.clone(),
                    rolle: Rolle::Bekannt(String::new()),
                });
            }
        }
        frage
    }
}

/// Name eines Zusatzblocks aus seiner Eingabe `Name: Formel` oder `faelle Name:` bzw.
/// `steps Name: y over x` mit Zeilen darunter, `None` ohne Doppelpunkt oder ohne Namen.
/// Den Zusatzblock selbst liest der Dienst.
#[must_use]
pub fn zusatz_name(eingabe: &str) -> Option<&str> {
    let (name, _) = eingabe.split_once(':')?;
    let name = name.trim();
    let name = zusatz_fallwort(eingabe).map_or(name, |w| {
        name.get(w.len()..).unwrap_or_default().trim_start()
    });
    (!name.is_empty()).then_some(name)
}

/// Schlüsselwort eines Blocks aus mehreren Zeilen (`cases`, `steps`, `curve`) am
/// Anfang der Eingabe.
fn zusatz_fallwort(eingabe: &str) -> Option<&'static str> {
    let erstes = eingabe.split_whitespace().next()?;
    ["cases", "steps", "curve"]
        .into_iter()
        .find(|w| *w == erstes)
}

/// `true`, wenn die Eingabe ein Block aus mehreren Zeilen ist: ein Fallblock, eine
/// Stufentabelle oder eine Kennlinie (`cases Name:`, `steps Name: y over x`,
/// `curve Name: y over x`, Fälle oder Stützpunkte in den Zeilen darunter).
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
        let e = exponent.get(1..).unwrap_or_default();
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
        let t = "steps Z: f over q\n  upto 1: 5\n  else: 7";
        assert_eq!(zusatz_name(t), Some("Z"));
        assert!(zusatz_ist_mehrzeilig(t));
        let f = "cases Y:\n  if x <= 1: y = 0\n  else: y = 1";
        assert_eq!(zusatz_name(f), Some("Y"));
        assert!(!zusatz_ist_ungleichung(f));
        assert_eq!(zusatz_name("Probe: a <= b"), Some("Probe"));
        assert!(zusatz_ist_ungleichung("Probe: a <= b"));
        assert!(!zusatz_ist_mehrzeilig("faellig: a = b"));
        let k = "curve K: F over s\n  0: 0\n  0.01: 100";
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
            bereiche: Vec::new(),
            streuungen: vec![Bereichsangabe::aus_wert("E:200e9..215e9")],
            konstanten: vec![GroesseName::neu("S")],
            spanne: None,
            achsen: Vec::new(),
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
