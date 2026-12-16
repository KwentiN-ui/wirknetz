//! „Verlauf abgreifen“: aus einer Skizze eine Größe über einer Laufgröße machen (die Kante
//! oben, die Schnittlänge, bei einem Drehkörper Durchmesser, Fläche oder Flächenmoment).
//!
//! Das Werkzeug schreibt nur Modelltext über die vorhandenen Befehle des Dienstes
//! (`domain …`, `quantity d(z) [mm] = 2*top(Welle, z)`) in EINEM Rückgängig-Schritt. Die
//! Funktionen und ihre Namen legt der Kern fest (`top`, `bottom`, `cut_y`, `cut_x`,
//! `revolve_area`, `revolve_inertia`, `revolve_polar`, `min_x` …).

use dioxus::prelude::*;
use protokoll::{Befehl, Ebenenwahl, Groessenangaben, Laufrolle};

use crate::feld::Eingabefeld;
use crate::fenster::Fensterzustand;

/// Was das offene Formular abgreifen will, für die Vorschau im Sketcher: Name der Laufgröße,
/// Achse und Bezugspunkt. `None`, wenn das Formular zu ist.
pub static VORSCHAU: GlobalSignal<Option<(String, protokoll::Skizzenachse, Option<String>)>> =
    Signal::global(|| None);

/// In welcher Richtung die Skizze abgegriffen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Richtung {
    /// Senkrechte Schnitte, die Stelle läuft entlang `x`.
    Senkrecht,
    /// Waagerechte Schnitte, die Stelle läuft entlang `y`.
    Waagerecht,
    /// Die Skizze als Drehkörper um die x-Achse, die Stelle läuft entlang `x`.
    Dreh,
    /// Strahlen um einen Punkt: Die Stelle ist der Winkel (`ray`).
    Um,
    /// Entlang eines Wegs der Skizze: Die Stelle ist die Bogenlänge (`x_at`, `y_at` …).
    Weg,
}

/// Was an der Stelle abgegriffen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Was {
    /// Oberste Kante (`top`).
    KanteOben,
    /// Unterste Kante (`bottom`).
    KanteUnten,
    /// Die gezeichnete Kurve eines offenen Linienzugs (`top`): y über der Stelle.
    Kurve,
    /// Länge des Schnitts durch die Fläche.
    Schnitt,
    /// Durchmesser des Drehkörpers (`2*top`).
    Durchmesser,
    /// Fläche des Drehkörpers.
    Flaeche,
    /// Abstand vom Punkt zur Kontur unter dem Winkel (`ray`).
    Abstand,
    /// Axiales Flächenmoment des Drehkörpers.
    Axial,
    /// Polares Flächenmoment des Drehkörpers.
    Polar,
    /// Höhe `y` des Wegs an der Bogenlänge (`y_at`).
    WegHoehe,
    /// Lage `x` des Wegs (`x_at`).
    WegLage,
    /// Richtung der Tangente des Wegs (`angle_at`).
    WegRichtung,
    /// Krümmung des Wegs (`curvature_at`).
    WegKruemmung,
}

impl Richtung {
    /// Alle Richtungen mit Beschriftung.
    #[must_use]
    pub fn alle() -> [(Self, &'static str); 5] {
        [
            (
                Self::Senkrecht,
                t!("senkrecht, entlang x", "vertical cut, along x"),
            ),
            (
                Self::Waagerecht,
                t!("waagerecht, entlang y", "horizontal cut, along y"),
            ),
            (
                Self::Dreh,
                t!(
                    "als Drehkörper um die x-Achse",
                    "as a body of revolution about x"
                ),
            ),
            (
                Self::Um,
                t!(
                    "Strahlen um einen Punkt (Winkel)",
                    "rays about a point (angle)"
                ),
            ),
            (
                Self::Weg,
                t!(
                    "entlang eines Wegs (Bogenlänge)",
                    "along a path (arc length)"
                ),
            ),
        ]
    }

    /// Was in dieser Richtung abgegriffen werden kann; der erste Eintrag ist die Vorgabe.
    /// Bei einem offenen Linienzug steht die Kurve vorn, bei zwei Einheiten ist sie alles.
    #[must_use]
    pub const fn optionen(self, offen: bool, zwei: bool) -> &'static [Was] {
        match self {
            Self::Senkrecht if zwei => &[Was::Kurve],
            Self::Senkrecht if offen => {
                &[Was::Kurve, Was::KanteOben, Was::KanteUnten, Was::Schnitt]
            }
            Self::Senkrecht => &[Was::KanteOben, Was::KanteUnten, Was::Schnitt],
            Self::Waagerecht => &[Was::Schnitt],
            Self::Dreh => &[Was::Durchmesser, Was::Flaeche, Was::Axial, Was::Polar],
            Self::Um => &[Was::Abstand],
            Self::Weg => &[
                Was::WegHoehe,
                Was::WegLage,
                Was::WegRichtung,
                Was::WegKruemmung,
            ],
        }
    }

    /// Die Achse, entlang der die Stelle läuft.
    const fn achse(self) -> char {
        match self {
            Self::Senkrecht | Self::Dreh => 'x',
            Self::Waagerecht => 'y',
            Self::Um => 'w',
            Self::Weg => 'p',
        }
    }
}

impl Was {
    /// Beschriftung.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::KanteOben => t!("Kante oben", "upper edge"),
            Self::KanteUnten => t!("Kante unten", "lower edge"),
            Self::Kurve => t!("Kurve (y über der Stelle)", "curve (y over the position)"),
            Self::Schnitt => t!("Schnittlänge", "cut length"),
            Self::Durchmesser => t!("Durchmesser", "diameter"),
            Self::Abstand => t!("Abstand zur Kontur", "distance to the contour"),
            Self::Flaeche => t!("Fläche", "area"),
            Self::Axial => t!("axiales Flächenmoment", "second moment of area"),
            Self::Polar => t!("polares Flächenmoment", "polar moment of area"),
            Self::WegHoehe => t!("Höhe y", "height y"),
            Self::WegLage => t!("Lage x", "position x"),
            Self::WegRichtung => t!("Richtung der Tangente", "direction of the tangent"),
            Self::WegKruemmung => t!("Krümmung", "curvature"),
        }
    }

    /// Der Name der Größe, die man meist meint.
    const fn vorschlag(self) -> &'static str {
        match self {
            Self::Kurve => "q",
            Self::KanteOben => "y_top",
            Self::KanteUnten => "y_bottom",
            Self::Schnitt | Self::WegHoehe => "h",
            Self::Durchmesser => "d",
            Self::Abstand => "r",
            Self::Flaeche => "A",
            Self::Axial => "I",
            Self::Polar => "I_p",
            Self::WegLage => "x_w",
            Self::WegRichtung => "alpha",
            Self::WegKruemmung => "kappa",
        }
    }

    /// Die Potenz der Länge in der Einheit.
    const fn potenz(self) -> u8 {
        match self {
            Self::Kurve
            | Self::KanteOben
            | Self::KanteUnten
            | Self::Schnitt
            | Self::Durchmesser
            | Self::Abstand
            | Self::WegHoehe
            | Self::WegLage => 1,
            Self::Flaeche => 2,
            Self::Axial | Self::Polar => 4,
            // Winkel (`1`) und Krümmung (`1/Länge`) haben ihre eigene Einheit.
            Self::WegRichtung | Self::WegKruemmung => 0,
        }
    }

    /// Die Einheit der neuen Größe aus der Einheit der Skizze (`mm` → `mm^4`).
    #[must_use]
    pub fn einheit(self, skizze: &str) -> String {
        let s = skizze.trim();
        let einfach = s.chars().all(char::is_alphanumeric);
        match self.potenz() {
            0 if self == Self::WegRichtung => "rad".to_owned(),
            0 if s.is_empty() => String::new(),
            0 if einfach => format!("1/{s}"),
            0 => format!("1/({s})"),
            1 => s.to_owned(),
            _ if s.is_empty() => String::new(),
            n if einfach => format!("{s}^{n}"),
            n => format!("({s})^{n}"),
        }
    }
}

/// Die Einheit der neuen Größe: bei einer gezeichneten Kurve (zwei Einheiten) die der
/// `y`-Achse, sonst die Potenz der Längeneinheit der Skizze.
#[must_use]
pub fn ergebnis_einheit(
    was: Was,
    richtung: Richtung,
    einheit: &str,
    einheit_y: Option<&str>,
) -> String {
    match (einheit_y, was, richtung) {
        (
            Some(y),
            Was::Kurve | Was::KanteOben | Was::KanteUnten | Was::Schnitt,
            Richtung::Senkrecht,
        ) => y.to_owned(),
        (Some(_), Was::Schnitt, Richtung::Waagerecht) => einheit.to_owned(),
        _ => was.einheit(einheit),
    }
}

/// Alles, was das Formular wählt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wahl {
    /// Name der Skizze.
    pub skizze: String,
    /// Einheit der Skizze (leer: ohne).
    pub einheit: String,
    /// Richtung.
    pub richtung: Richtung,
    /// Was.
    pub was: Was,
    /// Name der Laufgröße.
    pub lauf: String,
    /// Ob die Laufgröße neu angelegt wird.
    pub lauf_neu: bool,
    /// Ein Skizzenpunkt, ab dem die Stelle zählt.
    pub bezug: Option<String>,
    /// Bei [`Richtung::Weg`]: der Name des Wegs.
    pub weg: Option<String>,
    /// Name der neuen Größe.
    pub name: String,
    /// Einheit der neuen Größe.
    pub groesse_einheit: String,
    /// Beschreibung der neuen Größe (leer: keine).
    pub beschreibung: String,
}

impl Wahl {
    /// Die Formel der neuen Größe (rechte Seite).
    #[must_use]
    pub fn formel(&self) -> String {
        let (s, l) = (&self.skizze, &self.lauf);
        let bezug = self
            .bezug
            .as_ref()
            .map(|p| format!(", {p}"))
            .unwrap_or_default();
        if self.richtung == Richtung::Weg {
            let f = match self.was {
                Was::WegLage => "x_at",
                Was::WegRichtung => "angle_at",
                Was::WegKruemmung => "curvature_at",
                _ => "y_at",
            };
            return format!("{f}({s}.{}, {l})", self.weg.clone().unwrap_or_default());
        }
        if self.richtung == Richtung::Um {
            // Der Punkt, von dem die Strahlen ausgehen, steht vor dem Winkel.
            let p = self.bezug.clone().unwrap_or_default();
            return format!("ray({s}, {p}, {l})");
        }
        let (f, doppelt) = match (self.richtung, self.was) {
            (Richtung::Waagerecht, _) => ("cut_x", false),
            (_, Was::KanteOben | Was::Kurve) => ("top", false),
            (_, Was::KanteUnten) => ("bottom", false),
            (_, Was::Schnitt) => ("cut_y", false),
            (_, Was::Durchmesser) => ("top", true),
            (_, Was::Abstand) => ("ray", false),
            (_, Was::Flaeche) => ("revolve_area", false),
            (_, Was::Axial) => ("revolve_inertia", false),
            (_, Was::Polar) => ("revolve_polar", false),
            (_, Was::WegHoehe | Was::WegLage | Was::WegRichtung | Was::WegKruemmung) => {
                ("y_at", false)
            }
        };
        let aufruf = format!("{f}({s}, {l}{bezug})");
        if doppelt {
            format!("2*{aufruf}")
        } else {
            aufruf
        }
    }

    /// Der Name der Größe für das Ende einer neuen Laufgröße (Grenzen sind einfache Formeln,
    /// Abtastfunktionen der Skizze stehen dort nicht).
    #[must_use]
    pub fn ende_name(&self) -> String {
        format!("L_{}", self.lauf)
    }

    /// Die Formel der Länge: Ende der Skizze, vom Bezugspunkt an gezählt.
    #[must_use]
    pub fn ende_formel(&self) -> String {
        if self.richtung == Richtung::Um {
            return "2*pi".to_owned();
        }
        if self.richtung == Richtung::Weg {
            return self.grenzen().1;
        }
        let a = self.richtung.achse();
        let versatz = self
            .bezug
            .as_ref()
            .map(|p| format!(" - {}.{p}.{a}", self.skizze))
            .unwrap_or_default();
        format!("max_{a}({}){versatz}", self.skizze)
    }

    /// Die Grenzen einer neuen Laufgröße: von 0 bis zur Länge der Skizze.
    #[must_use]
    pub fn grenzen(&self) -> (String, String) {
        if self.richtung == Richtung::Weg {
            let weg = self.weg.clone().unwrap_or_default();
            return ("0".to_owned(), format!("length({}.{weg})", self.skizze));
        }
        if self.richtung == Richtung::Um {
            return ("0".to_owned(), "2*pi".to_owned());
        }
        ("0".to_owned(), self.ende_name())
    }

    /// Die Befehle in einem Schritt: die Laufgröße (wenn neu), die Größe, ihre Formel.
    #[must_use]
    pub fn befehl(&self) -> Befehl {
        let mut v = Vec::new();
        if self.lauf_neu && matches!(self.richtung, Richtung::Um | Richtung::Weg) {
            // Ein Winkel um den Punkt: Umlauf von 0 bis 2π im Bogenmaß, ohne Hilfsgröße. Ein
            // Weg: von 0 bis zu seiner Länge (`length` steht in der Grenze).
            let (von, bis) = self.grenzen();
            let einheit = if self.richtung == Richtung::Um {
                "rad".to_owned()
            } else {
                self.einheit.clone()
            };
            v.push(Befehl::GroesseAnlegen {
                angaben: Groessenangaben {
                    name: self.lauf.clone(),
                    einheit,
                    bereich: String::new(),
                    beschreibung: String::new(),
                    anschluss: false,
                    lauf: Laufrolle::Laufgroesse { von, bis },
                    menge: None,
                },
            });
        } else if self.lauf_neu {
            let (von, bis) = self.grenzen();
            let ende = |lauf| Groessenangaben {
                name: self.ende_name(),
                einheit: self.einheit.clone(),
                bereich: String::new(),
                beschreibung: format!("Ende von {}", self.skizze),
                anschluss: false,
                lauf,
                menge: None,
            };
            v.push(Befehl::GroesseAnlegen {
                angaben: ende(Laufrolle::Keine),
            });
            v.push(Befehl::Groessenformel {
                name: self.ende_name(),
                formel: self.ende_formel(),
            });
            v.push(Befehl::GroesseAnlegen {
                angaben: Groessenangaben {
                    name: self.lauf.clone(),
                    einheit: self.einheit.clone(),
                    bereich: String::new(),
                    beschreibung: String::new(),
                    anschluss: false,
                    lauf: Laufrolle::Laufgroesse { von, bis },
                    menge: None,
                },
            });
        }
        v.push(Befehl::GroesseAnlegen {
            angaben: Groessenangaben {
                name: self.name.clone(),
                einheit: self.groesse_einheit.clone(),
                bereich: String::new(),
                beschreibung: self.beschreibung.trim().to_owned(),
                anschluss: false,
                lauf: Laufrolle::Verlauf {
                    lauf: self.lauf.clone(),
                },
                menge: None,
            },
        });
        v.push(Befehl::Groessenformel {
            name: self.name.clone(),
            formel: self.formel(),
        });
        Befehl::Mehrere(v)
    }
}

/// Wählt `neu`; ein unverändert vorgeschlagener Name folgt der Wahl.
fn waehle(mut was: Signal<Was>, mut name: Signal<String>, neu: Was) {
    if name.peek().as_str() == was.peek().vorschlag() {
        name.set(neu.vorschlag().to_owned());
    }
    was.set(neu);
}

/// Ob `name` ein Name ist, den die Datei noch nicht kennt und der sich so schreiben lässt.
#[must_use]
pub fn frei(name: &str, groessen: &[String]) -> bool {
    super::binden::ist_neu(name, groessen)
}

/// Der Dialog, solange er offen ist. `groessen`: alle Größen der Datei, `laufgroessen`: die mit
/// Spanne.
#[component]
pub fn Abgreifdialog(groessen: Vec<String>, laufgroessen: Vec<String>) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let offen = fenster.werkzeug.offen.read().clone();
    let Some(o) = offen.filter(|o| o.abgreifen) else {
        return rsx! {};
    };
    let Some(stand) = fenster.werkzeug.geladen() else {
        return rsx! {};
    };
    let (punkte, wege): (Vec<String>, Vec<String>) = match &stand.inhalt {
        protokoll::Werkzeuginhalt::Skizze(b) => (
            b.punkte.iter().map(|p| p.name.clone()).collect(),
            b.wege.iter().map(|w| w.name.clone()).collect(),
        ),
    };
    rsx! {
        Formular {
            datei: o.datei.clone(),
            skizze: stand.kopf.name.clone(),
            einheit: stand.kopf.einheit.clone().unwrap_or_default(),
            einheit_y: stand.kopf.einheit_y.clone(),
            offen: match &stand.inhalt {
                protokoll::Werkzeuginhalt::Skizze(b) => b.offen,
            },
            punkte,
            wege,
            groessen,
            laufgroessen,
        }
    }
}

/// Öffnet den Dialog.
pub fn oeffne(fenster: Fensterzustand) {
    let mut offen = fenster.werkzeug.offen;
    offen.with_mut(|o| {
        if let Some(o) = o {
            o.abgreifen = true;
            o.binden = None;
        }
    });
}

/// Schließt den Dialog; `true`, wenn er offen war.
#[must_use = "`false`: Es war nichts offen."]
pub fn schliesse(fenster: Fensterzustand) -> bool {
    let mut offen = fenster.werkzeug.offen;
    let war = offen.peek().as_ref().is_some_and(|o| o.abgreifen);
    if war {
        offen.with_mut(|o| {
            if let Some(o) = o {
                o.abgreifen = false;
            }
        });
        crate::tasten::fokus_zurueck();
    }
    war
}

#[component]
fn Formular(
    datei: protokoll::DateiPfad,
    skizze: String,
    einheit: String,
    einheit_y: Option<String>,
    offen: bool,
    punkte: Vec<String>,
    wege: Vec<String>,
    groessen: Vec<String>,
    laufgroessen: Vec<String>,
) -> Element {
    let fenster = use_context::<Fensterzustand>();
    let mut weg_wahl = use_signal(String::new);
    let zwei = einheit_y.is_some();
    let mut richtung = use_signal(|| Richtung::Senkrecht);
    let erste = Richtung::Senkrecht
        .optionen(offen, zwei)
        .first()
        .copied()
        .unwrap_or(Was::KanteOben);
    let was = use_signal(move || erste);
    // Die gewählte Laufgröße; `None`: noch nicht gewählt (die erste vorhandene, sonst neu),
    // `Some(None)`: neu anlegen.
    let mut lauf_wahl: Signal<Option<Option<usize>>> = use_signal(|| None);
    let lauf_index = match lauf_wahl() {
        Some(w) => w.filter(|i| *i < laufgroessen.len()),
        None => (!laufgroessen.is_empty()).then_some(0),
    };
    let mut lauf_name = use_signal(|| "z".to_owned());
    let mut bezug = use_signal(String::new);
    let name = use_signal(move || erste.vorschlag().to_owned());
    let beschreibung = use_signal(String::new);
    let wahl = {
        let neu = lauf_index.is_none();
        Wahl {
            skizze: skizze.clone(),
            einheit: einheit.clone(),
            richtung: richtung(),
            was: was(),
            lauf: if neu {
                lauf_name().trim().to_owned()
            } else {
                lauf_index
                    .and_then(|i| laufgroessen.get(i).cloned())
                    .unwrap_or_default()
            },
            lauf_neu: neu,
            // Strahlen brauchen einen Punkt: ohne Wahl der erste der Skizze.
            bezug: Some(bezug()).filter(|b| !b.is_empty()).or_else(|| {
                (richtung() == Richtung::Um)
                    .then(|| punkte.first().cloned())
                    .flatten()
            }),
            weg: (richtung() == Richtung::Weg)
                .then(|| {
                    Some(weg_wahl())
                        .filter(|w| wege.contains(w))
                        .or_else(|| wege.first().cloned())
                })
                .flatten(),
            name: name().trim().to_owned(),
            groesse_einheit: ergebnis_einheit(was(), richtung(), &einheit, einheit_y.as_deref()),
            beschreibung: beschreibung(),
        }
    };
    let lauf_ok = !wahl.lauf_neu
        || (frei(&wahl.lauf, &groessen)
            && (matches!(wahl.richtung, Richtung::Um | Richtung::Weg)
                || frei(&wahl.ende_name(), &groessen)));
    let name_ok = frei(&wahl.name, &groessen) && wahl.name != wahl.lauf;
    let gueltig = lauf_ok
        && name_ok
        && !wahl.lauf.is_empty()
        && (wahl.richtung != Richtung::Um || wahl.bezug.is_some())
        && (wahl.richtung != Richtung::Weg || wahl.weg.is_some());
    let vorschau = if gueltig {
        format!(
            "quantity {}({}) [{}] = {}",
            wahl.name,
            wahl.lauf,
            wahl.groesse_einheit,
            wahl.formel()
        )
    } else {
        String::new()
    };
    let anlegen = {
        let wahl = wahl.clone();
        use_callback(move |()| {
            if !gueltig {
                return;
            }
            crate::aendern::fuehre(
                fenster,
                crate::aendern::Ziel {
                    datei: datei.clone(),
                    ebene: Ebenenwahl::Oberste,
                },
                wahl.befehl(),
                t!(
                    "Verlauf abgegriffen (Strg+Z nimmt alles zurück)",
                    "Profile taken from the sketch (Ctrl+Z takes it all back)"
                ),
            );
            let _ = schliesse(fenster);
        })
    };
    // Die Vorschau im Sketcher folgt dem Formular und endet mit ihm.
    {
        let (lauf, achse, bezug) = (
            wahl.lauf.clone(),
            match wahl.richtung.achse() {
                'y' => protokoll::Skizzenachse::Y,
                'w' => protokoll::Skizzenachse::Winkel,
                'p' => protokoll::Skizzenachse::Weg,
                _ => protokoll::Skizzenachse::X,
            },
            wahl.bezug.clone(),
        );
        // Folgt den Wahlen (ein `use_effect` allein behielte die der ersten Zeichnung).
        use_effect(use_reactive!(|(lauf, achse, bezug)| {
            let neu = Some((lauf, achse, bezug));
            if *VORSCHAU.peek() != neu {
                *VORSCHAU.write() = neu;
            }
        }));
    }
    use_drop(|| *VORSCHAU.write() = None);
    let optionen = richtung().optionen(offen, zwei);
    rsx! {
        div { class: "bilddialog werkzeug-binden werkzeug-abgreifen", role: "dialog",
            h4 { {t!("Verlauf abgreifen", "Take a profile from the sketch")} }
            label { {t!("Richtung", "Direction")}
                select {
                    onchange: move |e: Event<FormData>| {
                        let i: usize = e.value().parse().unwrap_or(0);
                        if let Some((r, _)) = Richtung::alle().get(i).copied() {
                            richtung.set(r);
                            // Ein Winkel heißt gewöhnlich phi, eine Länge z.
                            let vorgabe = |n: &str| matches!(n, "z" | "phi");
                            let vorgabe_s = |n: &str| matches!(n, "z" | "phi" | "s");
                            if vorgabe_s(lauf_name.peek().as_str()) || vorgabe(lauf_name.peek().as_str()) {
                                lauf_name.set(match r {
                                    Richtung::Um => "phi",
                                    Richtung::Weg => "s",
                                    _ => "z",
                                }.to_owned());
                            }
                            if let Some(w) = r.optionen(offen, zwei).first() {
                                waehle(was, name, *w);
                            }
                        }
                    },
                    // Bei zwei Einheiten gibt es nur senkrechte Schnitte: Die anderen Richtungen
                    // mischen x und y.
                    for (i, (r, text)) in Richtung::alle().into_iter().enumerate().filter(|(_, (r, _))| !zwei || *r == Richtung::Senkrecht) {
                        option { key: "{i}", value: "{i}", selected: r == richtung(), "{text}" }
                    }
                }
            }
            label { {t!("Was", "What")}
                select {
                    onchange: move |e: Event<FormData>| {
                        let i: usize = e.value().parse().unwrap_or(0);
                        if let Some(w) = optionen.get(i) {
                            waehle(was, name, *w);
                        }
                    },
                    for (i, w) in optionen.iter().enumerate() {
                        option { key: "{i}", value: "{i}", selected: *w == was(), "{w.name()}" }
                    }
                }
            }
            label { {t!("Laufgröße", "Domain")}
                select {
                    onchange: move |e: Event<FormData>| {
                        lauf_wahl.set(Some(e.value().parse().ok()));
                    },
                    for (i, l) in laufgroessen.iter().enumerate() {
                        option { key: "{i}", value: "{i}", selected: lauf_index == Some(i), "{l}" }
                    }
                    option { value: "neu", selected: lauf_index.is_none(),
                        {t!("neu anlegen …", "create new …")} }
                }
            }
            if richtung() == Richtung::Weg {
                if wege.is_empty() {
                    p { class: "meldung fehler",
                        {t!("Die Skizze hat noch keinen Weg: mit dem Werkzeug ↝ (G) Punkte der Reihe nach anklicken.", "The sketch has no path yet: use the tool ↝ (G) and click points one after another.")}
                    }
                } else {
                    label { {t!("Weg", "Path")}
                        select {
                            onchange: move |e: Event<FormData>| weg_wahl.set(e.value()),
                            for w in wege.iter() {
                                option { key: "{w}", value: "{w}", selected: wahl.weg.as_deref() == Some(w.as_str()), "{w}" }
                            }
                        }
                    }
                }
            }
            if wahl.lauf_neu {
                label { {t!("Name der neuen Laufgröße", "Name of the new domain")}
                    Eingabefeld { wert: lauf_name, platzhalter: "z" }
                }
                p { class: "leise",
                    {t!("Grenzen:", "Bounds:")} " "
                    {wahl.grenzen().0} " … " {wahl.grenzen().1}
                    if matches!(wahl.richtung, Richtung::Senkrecht | Richtung::Waagerecht | Richtung::Dreh) {
                        " = " {wahl.ende_formel()}
                    } else if wahl.richtung == Richtung::Um {
                        " [rad]"
                    } else {
                        " [" {einheit.clone()} "]"
                    }
                }
            }
            if !punkte.is_empty() && richtung() != Richtung::Weg {
                label {
                    if richtung() == Richtung::Um {
                        {t!("Strahlen gehen von Punkt", "Rays start at point")}
                    } else {
                        {t!("Stelle zählt ab Punkt", "Position counts from point")}
                    }
                    select {
                        onchange: move |e: Event<FormData>| bezug.set(e.value()),
                        if richtung() != Richtung::Um {
                            option { value: "", selected: bezug().is_empty(),
                                {t!("Ursprung der Skizze", "sketch origin")} }
                        }
                        for p in punkte.iter() {
                            option {
                                key: "{p}",
                                value: "{p}",
                                selected: wahl.bezug.as_deref() == Some(p.as_str()),
                                "{p}"
                            }
                        }
                    }
                }
            }
            label { {t!("Name der neuen Größe", "Name of the new quantity")}
                Eingabefeld { wert: name, platzhalter: "d" }
            }
            label { {t!("Beschreibung", "Description")}
                Eingabefeld { wert: beschreibung,
                    platzhalter: t!("z. B. Durchmesser der Welle", "e.g. shaft diameter"),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Enter {
                            e.prevent_default();
                            anlegen.call(());
                        }
                    },
                }
            }
            if !vorschau.is_empty() {
                p { class: "leise", code { "{vorschau}" } }
            } else if !lauf_ok {
                p { class: "meldung fehler",
                    {t!("Die Laufgröße heißt wie eine vorhandene Größe oder ist kein Name.", "The domain name is taken or not a name.")}
                }
            } else if !name_ok {
                p { class: "meldung fehler",
                    {t!("Die Größe heißt wie eine vorhandene oder ist kein Name.", "The quantity name is taken or not a name.")}
                }
            }
            div { class: "knoepfe",
                button { r#type: "button", class: "haupt", disabled: !gueltig,
                    onclick: move |_| anlegen.call(()),
                    {t!("Anlegen", "Create")}
                }
                button { r#type: "button", onclick: move |_| { let _ = schliesse(fenster); },
                    {t!("Abbrechen (Esc)", "Cancel (Esc)")}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wahl(richtung: Richtung, was: Was) -> Wahl {
        Wahl {
            skizze: "Welle".into(),
            einheit: "mm".into(),
            richtung,
            was,
            lauf: "z".into(),
            lauf_neu: true,
            bezug: None,
            weg: None,
            name: "d".into(),
            groesse_einheit: was.einheit("mm"),
            beschreibung: String::new(),
        }
    }

    #[test]
    fn formeln_der_funktionen() {
        assert_eq!(
            wahl(Richtung::Dreh, Was::Durchmesser).formel(),
            "2*top(Welle, z)"
        );
        assert_eq!(
            wahl(Richtung::Senkrecht, Was::KanteUnten).formel(),
            "bottom(Welle, z)"
        );
        assert_eq!(
            wahl(Richtung::Senkrecht, Was::Schnitt).formel(),
            "cut_y(Welle, z)"
        );
        assert_eq!(
            wahl(Richtung::Waagerecht, Was::Schnitt).formel(),
            "cut_x(Welle, z)"
        );
        assert_eq!(
            wahl(Richtung::Dreh, Was::Axial).formel(),
            "revolve_inertia(Welle, z)"
        );
    }

    #[test]
    fn strahlen_um_einen_punkt() {
        let mut w = wahl(Richtung::Um, Was::Abstand);
        w.bezug = Some("M".into());
        w.lauf = "phi".into();
        assert_eq!(w.formel(), "ray(Welle, M, phi)");
        assert_eq!(w.grenzen(), ("0".into(), "2*pi".into()));
        let Befehl::Mehrere(v) = w.befehl() else {
            panic!("ein Schritt aus mehreren Befehlen");
        };
        // Laufgröße (Bogenmaß, ohne Hilfsgröße), Größe, Formel.
        assert_eq!(v.len(), 3);
        assert!(matches!(&v[0], Befehl::GroesseAnlegen { angaben } if angaben.einheit == "rad"));
    }

    #[test]
    fn bezugspunkt_und_grenzen() {
        let mut w = wahl(Richtung::Dreh, Was::Polar);
        assert_eq!(w.grenzen(), ("0".into(), "L_z".into()));
        assert_eq!(w.ende_formel(), "max_x(Welle)");
        w.bezug = Some("A".into());
        assert_eq!(w.formel(), "revolve_polar(Welle, z, A)");
        assert_eq!(w.ende_formel(), "max_x(Welle) - Welle.A.x");
        let h = wahl(Richtung::Waagerecht, Was::Schnitt);
        assert_eq!(h.ende_formel(), "max_y(Welle)");
    }

    #[test]
    fn einheiten_folgen_der_funktion() {
        assert_eq!(Was::Durchmesser.einheit("mm"), "mm");
        assert_eq!(Was::Flaeche.einheit("mm"), "mm^2");
        assert_eq!(Was::Axial.einheit("mm"), "mm^4");
    }

    #[test]
    fn befehl_legt_laufgroesse_groesse_und_formel_an() {
        let Befehl::Mehrere(v) = wahl(Richtung::Dreh, Was::Durchmesser).befehl() else {
            panic!("ein Schritt aus mehreren Befehlen");
        };
        assert_eq!(v.len(), 5);
        assert!(
            matches!(&v[4], Befehl::Groessenformel { formel, .. } if formel == "2*top(Welle, z)")
        );
        let mut vorhanden = wahl(Richtung::Dreh, Was::Durchmesser);
        vorhanden.lauf_neu = false;
        let Befehl::Mehrere(v) = vorhanden.befehl() else {
            panic!()
        };
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn kurve_hat_die_einheit_der_y_achse() {
        // Eine gezeichnete Kurve `[s, m/s]`: x ist die Stelle, y der Wert.
        assert_eq!(
            ergebnis_einheit(Was::Kurve, Richtung::Senkrecht, "s", Some("m/s")),
            "m/s"
        );
        // Mit einer Einheit bleibt es bei der Länge der Skizze.
        assert_eq!(
            ergebnis_einheit(Was::KanteOben, Richtung::Senkrecht, "mm", None),
            "mm"
        );
        assert_eq!(
            wahl(Richtung::Senkrecht, Was::Kurve).formel(),
            "top(Welle, z)"
        );
    }

    #[test]
    fn optionen_folgen_dem_zug() {
        // Offener Zug: die Kurve vorn; bei zwei Einheiten ist sie die einzige Wahl.
        assert_eq!(Richtung::Senkrecht.optionen(true, false)[0], Was::Kurve);
        assert_eq!(Richtung::Senkrecht.optionen(true, true), &[Was::Kurve]);
        assert_eq!(
            Richtung::Senkrecht.optionen(false, false)[0],
            Was::KanteOben
        );
    }
}
