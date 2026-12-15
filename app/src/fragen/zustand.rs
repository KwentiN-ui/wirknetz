//! Die Frage als typisierter Zustand des Fensters, je Datei eine.
//!
//! Die Frage ist ein Wert ([`Fragestand`]): die `protokoll::Frage`, die Vorgabe der Suche und der Name der geöffneten
//! gespeicherten Frage. Alle Änderungen sind reine Funktionen darauf, damit sie ohne Fenster
//! testbar sind. Die Paare der Adresse gibt es nur noch als Format der gespeicherten Fragen
//! (`question` im Text) und der Vorschläge.

use std::collections::HashMap;

use protokoll::{
    Auslegungsfall, Bereichsangabe, BestesAnfrage, BlockName, DateiPfad, Eintrag, Frage,
    GespeicherteFrage, Grenzen, GroesseName, Kastenstelle, Kennung, ModellName, Optimiert,
    PunktInfo, Rolle, Suchvorgabe, Zielrichtung,
};

/// Die Rolle einer Größe, wie sie die Tabelle wählt (ohne Wert).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rollenwahl {
    /// Bekannt mit einem Wert, am Schieber verstellbar.
    Bekannt,
    /// Bekannt mit einem festen Wert (`fixed`): ohne Schieber, nicht im Einfluss.
    Konstant,
    /// Gesucht.
    Gesucht,
    /// Gewählt, aber nicht in der Frage.
    Frei,
    /// Bekannt, durchläuft aber eine Spanne von … bis … (Frage über einen Bereich); die
    /// übrigen Werkzeuge rechnen am Wert.
    Bereich,
    /// Bekannt, streut aber von … bis … (`uncertain`): Die Antwort zeigt, wie weit sie sich
    /// dadurch bewegt (Unschärfe-Band); gerechnet wird am Wert.
    Streut,
    /// Der beste Wert wird gesucht (`optimize`): bei einer Größe mit Wertemenge (`integer`,
    /// `from …`) als Achse der Variantentabelle, bei einer stetigen als Größe der Suche nach
    /// dem Besten mit Suchbereich. „Bereich“ macht eine Größe mit Wertemenge ebenfalls zur
    /// Achse (`range`), statt stetig zu laufen.
    Optimieren,
}

impl Rollenwahl {
    /// Alle in der Reihenfolge der Auswahl.
    pub const ALLE: [Self; 7] = [
        Self::Bekannt,
        Self::Konstant,
        Self::Streut,
        Self::Bereich,
        Self::Optimieren,
        Self::Gesucht,
        Self::Frei,
    ];

    /// Ob die Wahl einer Größe mit dieser Wertemenge offensteht: „streut“ nur stetig.
    #[must_use]
    pub fn passt_zu(self, diskret: bool) -> bool {
        match self {
            Self::Streut => !diskret,
            _ => true,
        }
    }

    /// Die Wahl zu einer Rolle (ohne Bereich, Streuung und Konstante; die kennt nur die Frage, siehe
    /// [`Fragestand::wahl`]).
    #[must_use]
    pub fn von(rolle: &Rolle) -> Self {
        match rolle {
            Rolle::Bekannt(_) => Self::Bekannt,
            Rolle::Gesucht => Self::Gesucht,
            Rolle::Frei => Self::Frei,
        }
    }

    /// Ob die Größe einen Wert hat (bekannt, auch über Bereich oder streuend).
    #[must_use]
    pub const fn mit_wert(self) -> bool {
        matches!(
            self,
            Self::Bekannt | Self::Konstant | Self::Bereich | Self::Streut | Self::Optimieren
        )
    }

    /// Ob die Größe eine Spanne trägt (über Bereich oder streuend).
    #[must_use]
    pub const fn mit_spanne(self) -> bool {
        matches!(self, Self::Bereich | Self::Streut)
    }

    /// Name in der Auswahl.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Bekannt => t!("bekannt", "known"),
            Self::Konstant => t!("konstant", "fixed"),
            Self::Gesucht => t!("gesucht", "sought"),
            Self::Frei => t!("frei", "free"),
            Self::Bereich => t!("Bereich", "range"),
            Self::Streut => t!("streut", "scatters"),
            Self::Optimieren => t!("optimieren", "optimize"),
        }
    }

    /// Erklärung für den Tooltip: was die Rolle für die Rechnung bedeutet.
    #[must_use]
    pub fn erklaerung(self) -> &'static str {
        match self {
            Self::Bekannt => t!(
                "Bekannt: Die Größe hat einen festen Wert, den du vorgibst. Sie steht in der Einfluss-Tabelle, und ein Regler kann sie verschieben.",
                "Known: the quantity has a fixed value you set. It appears in the influence table, and a slider can move it."
            ),
            Self::Konstant => t!(
                "Konstant: Ein Wert, der feststeht und nicht zur Debatte steht (Naturkonstante, Vorgabe). Kein Regler, nicht in der Einfluss-Tabelle.",
                "Fixed: a value that is settled and not up for debate (natural constant, requirement). No slider, not in the influence table."
            ),
            Self::Streut => t!(
                "Streut: Nennwert mit Unsicherheit (Toleranz, Werkstoffkennwert). Gerechnet wird am Nennwert; um das Ergebnis legt sich ein Unschärfeband: Wie stark wackelt die Antwort?",
                "Scatters: nominal value with an uncertainty (tolerance, material value). Computed at the nominal value; an uncertainty band surrounds the result: how much does the answer wobble?"
            ),
            Self::Bereich => t!(
                "Bereich: Die Größe kann irgendwo im Intervall liegen, und alles muss überall funktionieren (Worst Case). Die Antwort zeigt kleinsten und größten Wert; Nachweise müssen im ganzen Bereich halten.",
                "Range: the quantity can lie anywhere in the interval, and everything must work everywhere (worst case). The answer shows the smallest and largest value; checks must hold over the whole range."
            ),
            Self::Gesucht => t!(
                "Gesucht: Die Größe wird aus den bekannten berechnet und mit ihren Einflüssen gezeigt.",
                "Sought: the quantity is computed from the known ones and shown with its influences."
            ),
            Self::Frei => t!(
                "Frei: Weder vorgegeben noch gesucht. Der Löser bestimmt sie, wenn er sie braucht, zeigt sie aber nicht als Ergebnis.",
                "Free: neither given nor sought. The solver determines it if needed but does not show it as a result."
            ),
            Self::Optimieren => t!(
                "Optimieren: Der beste Wert wird gesucht, sobald du „Bestes suchen“ drückst: bei einer stetigen Größe im Suchbereich von … bis … (leer: Bereich im Modell), sonst über jeden erlaubten Wert. Das Ziel steht oben („Ziel“), die Nachweise gelten in allen Auslegungsfällen; ohne Ziel gilt die erste Zeile, die alles erfüllt. Nichts ändert sich, bis du den Vorschlag als Arbeitspunkt übernimmst.",
                "Optimize: the best value is searched when you press “Search best”: for a continuous quantity within the search range from … to … (empty: the model range), otherwise over every allowed value. The goal is set at the top (“Goal”), the checks hold in all design cases; without a goal the first row that meets everything counts. Nothing changes until you take the proposal as the working point."
            ),
        }
    }

    /// Kennwort für das `value` der Auswahl (unabhängig von der Sprache).
    #[must_use]
    pub const fn kennwort(self) -> &'static str {
        match self {
            Self::Bekannt => "bekannt",
            Self::Konstant => "konstant",
            Self::Gesucht => "gesucht",
            Self::Frei => "frei",
            Self::Bereich => "bereich",
            Self::Streut => "streut",
            Self::Optimieren => "optimieren",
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
    /// Der Verlauf unten: über welche bekannte Größe, mit welcher Spanne.
    pub verlauf: Option<Verlaufswahl>,
    /// Der Verlauf unten über die Zeilen einer Auswahl (statt über eine Größe).
    pub wahlverlauf: Option<protokoll::AuswahlName>,
}

/// Wahl des Verlaufs: über welche bekannte Größe, wahlweise mit eigenem Ausschnitt der
/// x-Achse.
#[derive(Debug, Clone, PartialEq)]
pub struct Verlaufswahl {
    /// Die bekannte Größe der x-Achse.
    pub ueber: GroesseName,
    /// Der gezeigte Ausschnitt der x-Achse (durch Ziehen und Zoomen); ohne Angabe die
    /// Vorgabe des Kerns.
    pub sicht: Option<Sicht>,
}

/// Gezeigter Ausschnitt der x-Achse eines Verlaufs, in Werten der Größe (ihrer Einheit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sicht {
    /// Linker Rand.
    pub von: f64,
    /// Rechter Rand.
    pub bis: f64,
    /// Ob der Kern über diese Größe in Faktoren um den Ort rechnet (positive Größe oder
    /// Wertemenge) statt in Werten.
    pub faktoren: bool,
}

impl Sicht {
    /// Die Spanne, die der Kern rechnen soll, damit der Ausschnitt gefüllt ist: Sie schließt
    /// immer den Ort `x0` ein (von dort rechnet der Kern weiter), reicht also über den
    /// Ausschnitt hinaus, wenn der Ort außerhalb liegt. `None`, wenn das nicht geht (Ort
    /// nicht positiv bei Faktoren, Ränder nicht endlich).
    #[must_use]
    pub fn spanne(self, x0: f64) -> Option<protokoll::Spanne> {
        let (von, bis) = (self.von.min(self.bis), self.von.max(self.bis));
        if !(von.is_finite() && bis.is_finite() && x0.is_finite()) {
            return None;
        }
        if self.faktoren {
            if x0 <= 0.0 || von <= 0.0 {
                return None;
            }
            Some(protokoll::Spanne::Faktoren {
                unten: format!("{}", (von / x0).min(1.0)),
                oben: format!("{}", (bis / x0).max(1.0)),
            })
        } else {
            Some(protokoll::Spanne::Werte {
                von: format!("{}", von.min(x0)),
                bis: format!("{}", bis.max(x0)),
            })
        }
    }
}

impl Fragestand {
    /// Leere Frage an ein Modell.
    #[must_use]
    pub fn leer(modell: ModellName) -> Self {
        Self {
            frage: Frage::leer(modell),
            vorgabe: Suchvorgabe::default(),
            gespeichert: None,
            verlauf: None,
            wahlverlauf: None,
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
            verlauf: None,
            wahlverlauf: None,
        }
    }

    /// Frage und Vorgabe als Paare zum Speichern (Abschnitt `question`). Die Wahl am
    /// Arbeitspunkt einer Achse (die gezeigte Variante) gehört nicht dazu.
    #[must_use]
    pub fn paare(&self) -> Vec<(String, String)> {
        self.frage
            .ohne_achsenwerte(&[])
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

    /// Die Rolle von `g` in der Tabelle, mit Bereich; `None`, wenn sie nicht in der Frage
    /// steht.
    #[must_use]
    pub fn wahl(&self, g: &GroesseName) -> Option<Rollenwahl> {
        if let Some(a) = self.frage.achse(g.als_str()) {
            return Some(if a.suche {
                Rollenwahl::Optimieren
            } else {
                Rollenwahl::Bereich
            });
        }
        let e = self.eintrag(g)?;
        let bereich = self.frage.bereiche.iter().any(|b| &b.groesse == g);
        let streut = self.frage.streuung(g).is_some();
        Some(match Rollenwahl::von(&e.rolle) {
            Rollenwahl::Bekannt if self.optimiert(g).is_some() => Rollenwahl::Optimieren,
            Rollenwahl::Bekannt if bereich => Rollenwahl::Bereich,
            Rollenwahl::Bekannt if streut => Rollenwahl::Streut,
            Rollenwahl::Bekannt if self.ist_konstant(g) => Rollenwahl::Konstant,
            w => w,
        })
    }

    /// Ob `g` als feste Größe in der Frage steht (`fixed`).
    #[must_use]
    pub fn ist_konstant(&self, g: &GroesseName) -> bool {
        self.frage.konstanten.contains(g)
    }

    /// Die Spanne von `g`, falls sie über einem Bereich steht oder streut.
    #[must_use]
    pub fn bereich(&self, g: &GroesseName) -> Option<&Bereichsangabe> {
        self.frage
            .bereiche
            .iter()
            .chain(&self.frage.streuungen)
            .find(|b| &b.groesse == g)
    }

    /// Die Spanne von `g` zum Ändern, über Bereich oder streuend.
    fn spanne_mut(&mut self, g: &GroesseName) -> Option<&mut Bereichsangabe> {
        self.frage
            .bereiche
            .iter_mut()
            .chain(&mut self.frage.streuungen)
            .find(|b| &b.groesse == g)
    }

    /// Stellt die Frage stationär (`None`) oder über die Spanne der geteilten Laufgröße
    /// (`span Time = 0..t_end`).
    pub fn setze_spanne(&mut self, spanne: Option<Bereichsangabe>) {
        self.frage.spanne = spanne;
    }

    /// Setzt eine Grenze der Spanne der geteilten Laufgröße (oben: das Ende); ohne Spanne
    /// nichts.
    pub fn setze_spannengrenze(&mut self, oben: bool, text: String) {
        if let Some(b) = &mut self.frage.spanne {
            if oben {
                b.bis = text;
            } else {
                b.von = text;
            }
        }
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
        // Eine Größenachse ohne Eintrag (noch kein Wert aus der Tabelle) bekommt einen.
        if self.frage.achse(g.als_str()).is_some() && self.eintrag(g).is_none() {
            self.frage.groessen.push(Eintrag {
                groesse: g.clone(),
                rolle: Rolle::Bekannt(String::new()),
            });
        }
        let Some(e) = self.frage.groessen.iter_mut().find(|e| &e.groesse == g) else {
            return;
        };
        e.rolle = match (wahl, &e.rolle) {
            (
                Rollenwahl::Bekannt
                | Rollenwahl::Konstant
                | Rollenwahl::Bereich
                | Rollenwahl::Streut
                | Rollenwahl::Optimieren,
                Rolle::Bekannt(w),
            ) => Rolle::Bekannt(w.clone()),
            (
                Rollenwahl::Bekannt
                | Rollenwahl::Konstant
                | Rollenwahl::Bereich
                | Rollenwahl::Streut
                | Rollenwahl::Optimieren,
                Rolle::Gesucht | Rolle::Frei,
            ) => Rolle::Bekannt(vorschlag.unwrap_or_default()),
            (Rollenwahl::Gesucht, _) => Rolle::Gesucht,
            (Rollenwahl::Frei, _) => Rolle::Frei,
        };
        // Eine Spanne wechselt mit: von Bereich zu streuend und zurück bleibt sie stehen.
        let alt = self.bereich(g).cloned();
        self.frage.bereiche.retain(|b| &b.groesse != g);
        self.frage.streuungen.retain(|b| &b.groesse != g);
        self.frage.konstanten.retain(|k| k != g);
        self.frage.achsen.retain(|a| a.name() != g.als_str());
        if matches!(wahl, Rollenwahl::Gesucht | Rollenwahl::Frei) {
            self.optimiere(g, false, None);
        }
        let spanne = || {
            alt.clone().unwrap_or_else(|| Bereichsangabe {
                groesse: g.clone(),
                von: String::new(),
                bis: String::new(),
            })
        };
        match wahl {
            Rollenwahl::Bereich => self.frage.bereiche.push(spanne()),
            Rollenwahl::Streut => self.frage.streuungen.push(spanne()),
            Rollenwahl::Konstant => self.frage.konstanten.push(g.clone()),
            Rollenwahl::Optimieren => self.setze_achse(g, true),
            Rollenwahl::Bekannt | Rollenwahl::Gesucht | Rollenwahl::Frei => {}
        }
    }

    /// Die Rolle einer Größe mit Wertemenge (`integer`, `from …`): „Bereich“ und
    /// „optimieren“ machen sie zur Achse der Variantentabelle (über ihre ganze Menge im
    /// Bereich des Modells, enger mit von … bis …); die übrigen Rollen wie
    /// [`Fragestand::setze_rolle`].
    pub fn setze_diskrete_rolle(
        &mut self,
        g: &GroesseName,
        wahl: Rollenwahl,
        vorschlag: Option<String>,
    ) {
        // Die Grenzen der Achse bleiben beim Wechsel zwischen Bereich und optimieren stehen.
        let alt = self.achsengrenzen(g);
        match wahl {
            Rollenwahl::Bereich => {
                self.setze_rolle(g, Rollenwahl::Bekannt, vorschlag);
                self.setze_achse(g, false);
            }
            w => self.setze_rolle(g, w, vorschlag),
        }
        if let (Some((von, bis)), Rollenwahl::Bereich | Rollenwahl::Optimieren) = (alt, wahl) {
            self.setze_achsengrenze(g, false, von);
            self.setze_achsengrenze(g, true, bis);
        }
    }

    /// Die Rolle einer stetigen Größe: „optimieren“ nimmt sie mit ihrem Suchbereich in die
    /// Suche nach dem Besten (ihr Wert bleibt der Startwert); jede andere Rolle nimmt sie
    /// wieder heraus.
    pub fn setze_stetige_rolle(
        &mut self,
        g: &GroesseName,
        wahl: Rollenwahl,
        vorschlag: Option<String>,
    ) {
        let suchbereich = self.optimiert(g).and_then(|o| o.suchbereich);
        match wahl {
            Rollenwahl::Optimieren => {
                self.setze_rolle(g, Rollenwahl::Bekannt, vorschlag);
                self.optimiere(g, true, suchbereich);
            }
            w => {
                self.setze_rolle(g, w, vorschlag);
                self.optimiere(g, false, None);
            }
        }
    }

    /// Macht die Größe `g` zur Achse (`suche`: `optimize`); die anderen Achsen folgen der
    /// Art, denn der Kern mischt `range` und `optimize` nicht.
    fn setze_achse(&mut self, g: &GroesseName, suche: bool) {
        for a in &mut self.frage.achsen {
            a.suche = suche;
        }
        if self.frage.achse(g.als_str()).is_none() {
            self.frage.achsen.push(protokoll::Frageachse {
                angabe: protokoll::Achsenangabe::Groesse {
                    groesse: g.clone(),
                    von: String::new(),
                    bis: String::new(),
                },
                suche,
            });
        }
    }

    /// Die Grenzen der Achse `g` (von, bis; leer: die ganze Menge), falls `g` eine
    /// Größenachse ist.
    #[must_use]
    pub fn achsengrenzen(&self, g: &GroesseName) -> Option<(String, String)> {
        match &self.frage.achse(g.als_str())?.angabe {
            protokoll::Achsenangabe::Groesse { von, bis, .. } => Some((von.clone(), bis.clone())),
            protokoll::Achsenangabe::Tabelle { .. } => None,
        }
    }

    /// Setzt eine Grenze der Größenachse `g` (Text wie eingegeben).
    pub fn setze_achsengrenze(&mut self, g: &GroesseName, oben: bool, text: String) {
        if let Some(protokoll::Frageachse {
            angabe: protokoll::Achsenangabe::Groesse { von, bis, .. },
            ..
        }) = self
            .frage
            .achsen
            .iter_mut()
            .find(|a| a.name() == g.als_str())
        {
            if oben {
                *bis = text;
            } else {
                *von = text;
            }
        }
    }

    /// Füllt eine leere Spanne von `g` vor: mit dem Bereich im Modell (`grenzen`), bei
    /// einer offenen Seite um den Wert herum, ohne Bereich ±20 % um den Wert. Eine
    /// streuende Größe bekommt immer ±20 % um den Wert.
    pub fn belege_spanne(&mut self, g: &GroesseName, grenzen: Option<Grenzen>) {
        let wert = match self.eintrag(g).map(|e| &e.rolle) {
            Some(Rolle::Bekannt(w)) => protokoll::dezimalpunkt(w).trim().parse::<f64>().ok(),
            _ => None,
        };
        // Eine Streuung liegt um den Wert, nicht über dem ganzen Bereich im Modell.
        let grenzen = if self.frage.streuung(g).is_some() {
            None
        } else {
            grenzen
        };
        let Some(b) = self.spanne_mut(g) else {
            return;
        };
        if !(b.von.trim().is_empty() && b.bis.trim().is_empty()) {
            return;
        }
        if let Some((von, bis)) = spanne_vorschlag(grenzen, wert) {
            b.von = format!("{von}");
            b.bis = format!("{bis}");
        }
    }

    /// Setzt eine Grenze der Spanne von `g` (Text wie eingegeben).
    pub fn setze_grenze(&mut self, g: &GroesseName, oben: bool, text: String) {
        if let Some(b) = self.spanne_mut(g) {
            if oben {
                b.bis = text;
            } else {
                b.von = text;
            }
        }
    }

    /// Stellt die Frage an eine Stelle eines Bands: Die bekannten Größen der Stelle bekommen
    /// ihren Wert dort (sechs geltende Stellen). Mit `ohne_bereiche` werden die Spannen
    /// gewöhnliche bekannte Werte (dorthin aus der Frage über einen Bereich).
    pub fn an_stelle(&mut self, stelle: &Kastenstelle, ohne_bereiche: bool) {
        for (g, x) in &stelle.werte {
            self.setze_wert(g, rund(*x));
        }
        if ohne_bereiche {
            self.frage.bereiche.clear();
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
        self.frage.streuungen.retain(|b| &b.groesse != g);
        self.frage.konstanten.retain(|k| k != g);
        self.vorgabe.optimiert.retain(|o| &o.groesse != g);
        if self.verlauf.as_ref().is_some_and(|v| &v.ueber == g) {
            self.verlauf = None;
        }
        if self.vorgabe.ziel.as_ref().is_some_and(|(z, _)| z == g) {
            self.vorgabe.ziel = None;
        }
    }

    /// Die bekannten Größen der Frage (auch über Bereich): Kandidaten für die x-Achse eines
    /// Verlaufs.
    #[must_use]
    pub fn bekannte(&self) -> Vec<GroesseName> {
        self.frage
            .groessen
            .iter()
            .filter(|e| matches!(e.rolle, Rolle::Bekannt(_)))
            .map(|e| e.groesse.clone())
            .collect()
    }

    /// Wählt den Verlauf über `g` (eine neue Größe beginnt ohne eigene Spanne); dieselbe
    /// noch einmal schließt ihn.
    pub fn waehle_verlauf(&mut self, g: GroesseName) {
        self.wahlverlauf = None;
        self.verlauf = match self.verlauf.take() {
            Some(v) if v.ueber == g => None,
            _ => Some(Verlaufswahl {
                ueber: g,
                sicht: None,
            }),
        };
    }

    /// Zeigt unten den Verlauf über die Zeilen einer Auswahl (statt über eine Größe) oder
    /// keinen.
    pub fn zeige_wahlverlauf(&mut self, a: Option<protokoll::AuswahlName>) {
        if a.is_some() {
            self.verlauf = None;
        }
        self.wahlverlauf = a;
    }

    /// Der gültige Verlauf über eine Auswahl: nur, solange die Frage sie wählt.
    #[must_use]
    pub fn wahlverlaufwahl(&self) -> Option<&protokoll::AuswahlName> {
        self.wahlverlauf
            .as_ref()
            .filter(|a| self.frage.wahlen.iter().any(|w| &w.auswahl == *a))
    }

    /// Nimmt die Wahl einer Tabelle aus der Frage.
    pub fn ohne_wahl(&mut self, a: &protokoll::AuswahlName) {
        self.frage.wahlen.retain(|w| &w.auswahl != a);
        if self.wahlverlauf.as_ref() == Some(a) {
            self.wahlverlauf = None;
        }
    }

    /// Wählt eine Zeile einer Auswahl (eine frühere Wahl derselben Auswahl weicht).
    pub fn waehle(&mut self, w: protokoll::Wahl) {
        self.frage.waehle(w);
    }

    /// Zeigt den Verlauf über `g` (bleibt er, bleibt seine Spanne) oder keinen.
    pub fn zeige_verlauf(&mut self, g: Option<GroesseName>) {
        if g.is_some() {
            self.wahlverlauf = None;
        }
        self.verlauf = match (self.verlauf.take(), g) {
            (Some(v), Some(g)) if v.ueber == g => Some(v),
            (_, Some(g)) => Some(Verlaufswahl {
                ueber: g,
                sicht: None,
            }),
            (_, None) => None,
        };
    }

    /// Die Spanne für den Kern aus dem Ausschnitt des Verlaufs (am Wert der Größe in der
    /// Frage); `None`: die Vorgabe des Kerns.
    #[must_use]
    pub fn verlaufsspanne(&self) -> Option<protokoll::Spanne> {
        let w = self.verlaufswahl()?;
        let x0 = match self.eintrag(&w.ueber).map(|e| &e.rolle) {
            Some(Rolle::Bekannt(t)) => super::schieber::zahl(t)?,
            _ => return None,
        };
        w.sicht?.spanne(x0)
    }

    /// Setzt den Ausschnitt der x-Achse des Verlaufs über `g` (`None`: Vorgabe des Kerns).
    pub fn setze_sicht(&mut self, g: &GroesseName, sicht: Option<Sicht>) {
        if let Some(w) = self.verlauf.as_mut().filter(|w| &w.ueber == g) {
            w.sicht = sicht;
        }
    }

    /// Der gültige Verlauf: nur über eine Größe, die (noch) bekannt ist.
    #[must_use]
    pub fn verlaufswahl(&self) -> Option<&Verlaufswahl> {
        self.verlauf.as_ref().filter(|v| {
            self.eintrag(&v.ueber)
                .is_some_and(|e| matches!(e.rolle, Rolle::Bekannt(_)))
        })
    }

    /// Nimmt aus Frage und Vorgabe der Suche, was `weg` nennt (was es im Modell nicht mehr
    /// gibt, siehe `dienst::Bestand::verschwunden`).
    pub fn ohne(&mut self, weg: &[Kennung]) {
        for k in weg {
            match k {
                Kennung::Groesse(g) => {
                    self.entferne(g);
                    for f in &mut self.vorgabe.auslegungsfaelle {
                        f.werte.retain(|(n, _)| n != g);
                    }
                }
                Kennung::Block(b) => self.entferne_nachweis(b),
                Kennung::Punkt(p) => {
                    if self.frage.start.as_ref() == Some(p) {
                        self.frage.start = None;
                    }
                }
                Kennung::Auswahl(a) => self.frage.wahlen.retain(|w| &w.auswahl != a),
                Kennung::Zeile(w) => self.frage.wahlen.retain(|x| x != w),
                Kennung::Modell(_) | Kennung::Reihe(_) => {}
            }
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

    /// Setzt das Ziel der Suche nach dem Besten (die Richtung bleibt, sonst kleinstes);
    /// `None` nimmt es weg.
    pub fn setze_ziel(&mut self, g: Option<GroesseName>) {
        let richtung = self
            .vorgabe
            .ziel
            .as_ref()
            .map_or(Zielrichtung::Kleinstes, |(_, r)| *r);
        self.vorgabe.ziel = g.map(|g| (g, richtung));
    }

    /// Setzt die Richtung des Ziels, wenn es eins gibt.
    pub fn setze_richtung(&mut self, r: Zielrichtung) {
        if let Some((_, alt)) = &mut self.vorgabe.ziel {
            *alt = r;
        }
    }

    /// Ob `g` optimiert wird.
    #[must_use]
    pub fn optimiert(&self, g: &GroesseName) -> Option<&Optimiert> {
        self.vorgabe.optimiert.iter().find(|o| &o.groesse == g)
    }

    /// Nimmt `g` in die Optimierung (mit `suchbereich` als Vorbelegung) oder heraus.
    pub fn optimiere(
        &mut self,
        g: &GroesseName,
        ja: bool,
        suchbereich: Option<protokoll::Bereich>,
    ) {
        if ja {
            if self.optimiert(g).is_none() {
                self.vorgabe.optimiert.push(Optimiert {
                    groesse: g.clone(),
                    suchbereich,
                });
            }
        } else {
            self.vorgabe.optimiert.retain(|o| &o.groesse != g);
        }
    }

    /// Setzt den Suchbereich einer optimierten Größe.
    pub fn setze_suchbereich(&mut self, g: &GroesseName, b: Option<protokoll::Bereich>) {
        if let Some(o) = self.vorgabe.optimiert.iter_mut().find(|o| &o.groesse == g) {
            o.suchbereich = b;
        }
    }

    /// Nimmt einen Auslegungsfall auf; einer gleichen Namens weicht.
    pub fn nimm_auslegungsfall(&mut self, l: Auslegungsfall) {
        self.vorgabe.auslegungsfaelle.retain(|x| x.name != l.name);
        self.vorgabe.auslegungsfaelle.push(l);
    }

    /// Nimmt einen Auslegungsfall heraus.
    pub fn entferne_auslegungsfall(&mut self, name: &str) {
        self.vorgabe.auslegungsfaelle.retain(|x| x.name != name);
    }

    /// Die Anfrage nach dem Besten; `None` ohne Ziel.
    #[must_use]
    pub fn bestes_anfrage(&self) -> Option<BestesAnfrage> {
        let (ziel, richtung) = self.vorgabe.ziel.clone()?;
        Some(BestesAnfrage {
            frage: self.frage.clone(),
            ziel,
            richtung,
            optimiert: self.vorgabe.optimiert.clone(),
            auslegungsfaelle: self.vorgabe.auslegungsfaelle.clone(),
        })
    }

    /// Übernimmt einen Vorschlag: Die optimierten Größen bekommen ihren Wert dort (sechs
    /// geltende Stellen).
    pub fn uebernimm_vorschlag(&mut self, werte: &[(GroesseName, f64)]) {
        // Ungerundet: am bindenden Nachweis kippt schon die sechste Stelle ins Verletzte.
        for (g, x) in werte {
            self.setze_wert(g, format!("{x}"));
        }
    }

    /// Hängt einen Zusatzblock an (Text `Name: Formel`, oder ein Block aus mehreren Zeilen),
    /// wenn derselbe Text noch fehlt. `false` für eine leere Eingabe.
    pub fn nimm_zusatz(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        if !self.frage.zusatz.iter().any(|z| z == text) {
            self.frage.zusatz.push(text.to_owned());
        }
        true
    }

    /// Nimmt einen Zusatzblock aus der Frage, samt seinem Nachweis.
    pub fn entferne_zusatz(&mut self, text: &str) {
        if let Some(n) = protokoll::zusatz_name(text) {
            self.frage.nachweise.retain(|b| b.als_str() != n);
        }
        self.frage.zusatz.retain(|z| z != text);
    }

    /// Ob ein Zusatzblock als Nachweis gewählt ist.
    #[must_use]
    pub fn zusatz_ist_nachweis(&self, text: &str) -> bool {
        protokoll::zusatz_name(text)
            .is_some_and(|n| self.frage.nachweise.iter().any(|b| b.als_str() == n))
    }

    /// Wählt eine Zusatz-Ungleichung als Nachweis oder nimmt sie heraus; andere Zusatzblöcke
    /// bleiben unverändert.
    pub fn zusatz_als_nachweis(&mut self, text: &str, ja: bool) {
        if !protokoll::zusatz_ist_ungleichung(text) {
            return;
        }
        let Some(n) = protokoll::zusatz_name(text) else {
            return;
        };
        let b = BlockName::neu(n);
        if ja {
            self.nimm_nachweis(b);
        } else {
            self.entferne_nachweis(&b);
        }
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

/// Vorschlag für eine leere Spanne: der Bereich im Modell, bei einer offenen Seite die
/// Vorgabespanne um den Wert, ohne Bereich ±20 % um den Wert.
#[must_use]
pub fn spanne_vorschlag(grenzen: Option<Grenzen>, wert: Option<f64>) -> Option<(f64, f64)> {
    match (grenzen, wert) {
        (Some(m), x) => match (m.geschlossen(), x) {
            (Some(b), _) => Some((b.unten, b.oben)),
            (None, Some(x)) => Some(m.spanne_um(x)),
            (None, None) => None,
        },
        (None, Some(x)) => {
            let (a, b) = (0.8 * x, 1.2 * x);
            Some((a.min(b), a.max(b)))
        }
        (None, None) => None,
    }
}

/// Ein Wert für die Frage: sechs geltende Stellen, Punkt als Dezimalzeichen.
#[must_use]
pub fn rund(x: f64) -> String {
    let r: f64 = format!("{x:.5e}").parse().unwrap_or(x);
    format!("{r}")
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

    /// Die Datei `von` heißt jetzt `nach`: Ihre Frage zieht mit, mit dem neuen Modellnamen.
    pub fn benenne_um(&mut self, von: &DateiPfad, nach: &DateiPfad) {
        if let Some(mut stand) = self.je_datei.remove(von) {
            stand.frage.modell = nach.modell();
            self.je_datei.insert(nach.clone(), stand);
        }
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
    fn groesse_mit_wertemenge_als_achse() {
        let mut s = stand();
        s.nimm_auf(g("n"), Rolle::Bekannt("2".into()));
        s.setze_diskrete_rolle(&g("n"), Rollenwahl::Bereich, None);
        assert_eq!(s.wahl(&g("n")), Some(Rollenwahl::Bereich));
        assert!(s.frage.bereiche.is_empty(), "keine stetige Spanne");
        assert_eq!(
            s.achsengrenzen(&g("n")),
            Some((String::new(), String::new()))
        );
        s.setze_achsengrenze(&g("n"), true, "4".into());
        assert_eq!(s.achsengrenzen(&g("n")), Some((String::new(), "4".into())));
        s.setze_diskrete_rolle(&g("n"), Rollenwahl::Optimieren, None);
        assert_eq!(s.wahl(&g("n")), Some(Rollenwahl::Optimieren));
        assert_eq!(s.frage.achsen.len(), 1);
        assert_eq!(s.achsengrenzen(&g("n")), Some((String::new(), "4".into())));
        // Zurück auf bekannt: keine Achse mehr, der Wert bleibt.
        s.setze_diskrete_rolle(&g("n"), Rollenwahl::Bekannt, None);
        assert!(s.frage.achsen.is_empty());
        assert_eq!(
            s.eintrag(&g("n")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("2".into()))
        );
        assert!(Rollenwahl::Optimieren.passt_zu(true) && Rollenwahl::Optimieren.passt_zu(false));
    }

    #[test]
    fn stetige_groesse_optimieren_schreibt_die_vorgabe() {
        let mut s = stand();
        s.nimm_auf(g("h"), Rolle::Bekannt("1".into()));
        s.setze_stetige_rolle(&g("h"), Rollenwahl::Optimieren, None);
        assert_eq!(s.wahl(&g("h")), Some(Rollenwahl::Optimieren));
        assert!(s.frage.achsen.is_empty(), "stetig: keine Achse");
        s.setze_suchbereich(
            &g("h"),
            Some(protokoll::Bereich {
                unten: 0.8,
                oben: 1.5,
            }),
        );
        assert!(
            s.paare()
                .iter()
                .any(|(k, w)| k == "variiert" && w.starts_with('h')),
            "{:?}",
            s.paare()
        );
        // Wechsel auf Bereich nimmt sie aus der Suche, behält aber den Suchbereich nicht.
        s.setze_stetige_rolle(&g("h"), Rollenwahl::Bereich, None);
        assert_eq!(s.wahl(&g("h")), Some(Rollenwahl::Bereich));
        assert!(s.vorgabe.optimiert.is_empty());
        // Gesucht nimmt sie ebenfalls heraus, auch ohne den stetigen Weg.
        s.setze_stetige_rolle(&g("h"), Rollenwahl::Optimieren, None);
        s.setze_rolle(&g("h"), Rollenwahl::Gesucht, None);
        assert!(s.vorgabe.optimiert.is_empty());
    }

    #[test]
    fn gespeicherte_frage_mit_optimierung_bleibt_gleich() {
        let mut s = stand();
        s.nimm_auf(g("h"), Rolle::Bekannt("1".into()));
        s.nimm_auf(g("m"), Rolle::Gesucht);
        s.setze_stetige_rolle(&g("h"), Rollenwahl::Optimieren, None);
        s.setze_suchbereich(
            &g("h"),
            Some(protokoll::Bereich {
                unten: 0.8,
                oben: 1.5,
            }),
        );
        s.setze_ziel(Some(g("m")));
        s.setze_richtung(Zielrichtung::Groesstes);
        s.nimm_auslegungsfall(Auslegungsfall::aus_wert("Sturm:Q=16000").expect("Fall"));
        // Speichern und wieder laden (Abschnitt `question`): dieselben Angaben.
        let geladen = Fragestand::aus_paaren(s.frage.modell.clone(), &s.paare(), None);
        assert_eq!(geladen.vorgabe, s.vorgabe);
        assert_eq!(geladen.frage, s.frage);
        assert_eq!(geladen.wahl(&g("h")), Some(Rollenwahl::Optimieren));
        assert_eq!(geladen.vorgabe.auslegungsfaelle.len(), 1);
        assert_eq!(
            geladen.vorgabe.ziel,
            Some((g("m"), Zielrichtung::Groesstes))
        );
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
    fn bereich_als_rolle() {
        let mut s = stand();
        s.nimm_auf(g("Q"), Rolle::Bekannt("2000".into()));
        s.setze_rolle(&g("Q"), Rollenwahl::Bereich, None);
        assert_eq!(s.wahl(&g("Q")), Some(Rollenwahl::Bereich));
        // Ohne Bereich im Modell ±20 % um den Wert.
        s.belege_spanne(&g("Q"), None);
        let b = s.bereich(&g("Q")).cloned();
        assert_eq!(
            b.map(|b| (b.von, b.bis)),
            Some(("1600".into(), "2400".into()))
        );
        // Mit geschlossenem Bereich im Modell bleibt eine eingetragene Spanne stehen.
        s.setze_grenze(&g("Q"), true, "5000".into());
        s.belege_spanne(
            &g("Q"),
            Some(Grenzen {
                unten: Some(0.0),
                oben: Some(1.0),
            }),
        );
        assert_eq!(s.bereich(&g("Q")).map(|b| b.bis.as_str()), Some("5000"));
        // Wert an einer Stelle übernehmen, Bereiche fallen weg.
        let stelle = Kastenstelle {
            werte: vec![(g("Q"), 4_321.987_654)],
            wirkende: vec![g("Q")],
            katalogwerte: Vec::new(),
        };
        s.an_stelle(&stelle, true);
        assert_eq!(s.wahl(&g("Q")), Some(Rollenwahl::Bekannt));
        assert_eq!(
            s.eintrag(&g("Q")).map(|e| &e.rolle),
            Some(&Rolle::Bekannt("4321.99".into()))
        );
        // Zurück auf bekannt nimmt den Bereich.
        s.setze_rolle(&g("Q"), Rollenwahl::Bereich, None);
        s.setze_rolle(&g("Q"), Rollenwahl::Bekannt, None);
        assert!(s.frage.bereiche.is_empty());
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
            beschreibung: String::new(),
            bereich: None,
            wertart: protokoll::Wertart::Positiv,
            herkunft: protokoll::Herkunft::default(),
            menge: protokoll::Wertemenge::default(),
            anschluss: false,
            lauf: protokoll::Laufrolle::Keine,
            formel: None,
            randbedingung_fuer: Vec::new(),
            glied_von: None,
            spalte: None,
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
    fn ausschnitt_schliesst_den_ort_ein() {
        let mut s = stand();
        s.nimm_auf(g("F"), Rolle::Bekannt("10".into()));
        s.nimm_auf(g("y"), Rolle::Gesucht);
        s.waehle_verlauf(g("F"));
        assert_eq!(s.verlaufsspanne(), None);
        // Ausschnitt rechts vom Ort: die Spanne reicht vom Ort bis zum rechten Rand.
        let sicht = Sicht {
            von: 20.0,
            bis: 40.0,
            faktoren: true,
        };
        s.setze_sicht(&g("F"), Some(sicht));
        assert_eq!(
            s.verlaufsspanne(),
            Some(protokoll::Spanne::Faktoren {
                unten: "1".into(),
                oben: "4".into()
            })
        );
        let werte = Sicht {
            von: -5.0,
            bis: 5.0,
            faktoren: false,
        };
        assert_eq!(
            werte.spanne(10.0),
            Some(protokoll::Spanne::Werte {
                von: "-5".into(),
                bis: "10".into()
            })
        );
        // Faktoren um einen Ort, der nicht positiv ist, gibt es nicht.
        assert_eq!(sicht.spanne(0.0), None);
    }

    #[test]
    fn verlauf_nur_ueber_bekannte() {
        let mut s = stand();
        s.nimm_auf(g("F"), Rolle::Bekannt("10".into()));
        s.nimm_auf(g("y"), Rolle::Gesucht);
        assert_eq!(s.bekannte(), vec![g("F")]);
        s.waehle_verlauf(g("F"));
        assert_eq!(s.verlaufswahl().map(|v| &v.ueber), Some(&g("F")));
        // Wird die Größe gesucht, gilt der Verlauf nicht mehr.
        s.setze_rolle(&g("F"), Rollenwahl::Gesucht, None);
        assert!(s.verlaufswahl().is_none());
        s.setze_rolle(&g("F"), Rollenwahl::Bekannt, Some("10".into()));
        assert!(s.verlaufswahl().is_some());
        // Dieselbe Größe noch einmal schließt; Entfernen auch.
        s.waehle_verlauf(g("F"));
        assert!(s.verlauf.is_none());
        s.waehle_verlauf(g("F"));
        s.entferne(&g("F"));
        assert!(s.verlauf.is_none());
    }

    #[test]
    fn zusatzbloecke() {
        let mut s = stand();
        assert!(!s.nimm_zusatz("  "));
        assert!(s.nimm_zusatz("Grenze: h <= 2*b "));
        assert!(s.nimm_zusatz("Grenze: h <= 2*b"));
        assert_eq!(s.frage.zusatz, vec!["Grenze: h <= 2*b".to_owned()]);
        s.zusatz_als_nachweis("Grenze: h <= 2*b", true);
        assert!(s.zusatz_ist_nachweis("Grenze: h <= 2*b"));
        // Eine Gleichung wird kein Nachweis.
        s.nimm_zusatz("Verh: h = 0.175*b");
        s.zusatz_als_nachweis("Verh: h = 0.175*b", true);
        assert!(!s.zusatz_ist_nachweis("Verh: h = 0.175*b"));
        s.entferne_zusatz("Grenze: h <= 2*b");
        assert!(s.frage.nachweise.is_empty());
        assert_eq!(s.frage.zusatz.len(), 1);
    }

    #[test]
    fn vorgabe_der_suche() {
        let mut s = stand();
        assert_eq!(s.bestes_anfrage(), None);
        s.nimm_auf(g("m"), Rolle::Gesucht);
        s.nimm_auf(g("h"), Rolle::Bekannt("2".into()));
        s.setze_ziel(Some(g("m")));
        s.setze_richtung(Zielrichtung::Groesstes);
        s.setze_ziel(Some(g("m")));
        assert_eq!(s.vorgabe.ziel, Some((g("m"), Zielrichtung::Groesstes)));
        let b = protokoll::Bereich {
            unten: 1.0,
            oben: 4.0,
        };
        s.optimiere(&g("h"), true, Some(b));
        s.optimiere(&g("h"), true, None);
        assert_eq!(s.vorgabe.optimiert.len(), 1);
        assert_eq!(s.optimiert(&g("h")).and_then(|o| o.suchbereich), Some(b));
        s.nimm_auslegungsfall(Auslegungsfall {
            name: "schwer".into(),
            werte: Vec::new(),
        });
        s.nimm_auslegungsfall(Auslegungsfall {
            name: "schwer".into(),
            werte: Vec::new(),
        });
        assert_eq!(s.vorgabe.auslegungsfaelle.len(), 1);
        let a = s.bestes_anfrage();
        assert_eq!(a.as_ref().map(|a| a.optimiert.len()), Some(1));
        s.uebernimm_vorschlag(&[(g("h"), 1.234_567_89)]);
        assert_eq!(
            s.eintrag(&g("h")).map(|e| e.rolle.clone()),
            Some(Rolle::Bekannt("1.23456789".into()))
        );
        // Entfernen nimmt die Größe auch aus Ziel und Optimierung.
        s.entferne(&g("h"));
        assert!(s.vorgabe.optimiert.is_empty());
        s.entferne_auslegungsfall("schwer");
        assert!(s.vorgabe.auslegungsfaelle.is_empty());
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
