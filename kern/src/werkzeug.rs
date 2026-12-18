//! Werkzeugblöcke: Abschnitte, deren Inhalt nicht als Formel, sondern in einem eigenen
//! Werkzeug der Oberfläche bearbeitet wird (Konzept `konzept_dgl.md`, Abschnitt 4.5).
//!
//! Jedes Werkzeug ist ein Abschnitt derselben Form:
//!
//! ```text
//! <wort> Name [Einheit] "Beschreibung"
//!     …
//! end
//! ```
//!
//! Gemeinsame Regeln für alle Werkzeuge:
//!
//! - Den Kopf liest ein gemeinsamer Leser ([`Werkzeugkopf`]); das Werkzeug liest nur die
//!   Zeilen innen.
//! - Zahlen, die nur die Zeichenlage angeben, sind keine Bedingungen: Sie
//!   werden Startwerte der inneren Unbekannten ([`Innengroesse::start`]).
//! - Bezüge auf Modellgrößen sind gewöhnliche Formeln mit Einheitenprüfung
//!   ([`Senke::formel`]).
//! - Ergebnisse stehen als Funktionen `f(Name)` in Formeln ([`Werkzeug::ERGEBNISSE`]), innere
//!   Größen als `Name.teil.größe`.
//! - Ein Werkzeug darf in einem Baustein stehen; dann gehört es zu jedem Teil.
//!
//! Im Kern wird ein Werkzeug **abgesenkt**: Seine inneren Unbekannten werden Größen
//! `Name.…`, seine Bedingungen und Ergebnisse Blöcke. Struktur, Löser, Einfluss, Bestes und
//! Rechengang arbeiten damit ohne Sonderfall; die Ableitungen sind die symbolischen der
//! Formeln. Was ein Werkzeug darüber hinaus braucht, sagt es über den Trait [`Werkzeug`]:
//! Startwerte, Ast-Treue (keine gestreuten Anläufe), Ergebnisfunktionen.
//!
//! Die Werkzeuge stehen in einer festen Liste ([`Werkzeugart`], [`Werkzeugblock`]), kein
//! Laden zur Laufzeit: Jede Fallunterscheidung bleibt vollständig. Ein neues Werkzeug ist
//! ein neuer Zweig in beiden `enum`s plus ein Modul mit einer Umsetzung von [`Werkzeug`];
//! Leser, Gliederung, Formatierer, Verzeichnis und Umbenennen laufen über den Rahmen
//! (siehe `doku/entwickeln.md`).

use std::collections::HashMap;
use std::fmt;

use crate::ausdruck::Ausdruck;
use crate::einheit::{self, Einheit};
use crate::id::{BlockId, Ebene, GroesseId, Modellebene};
use crate::lesen::{Abbruch, LeseUrsache, Sammler, Seite};
use crate::modell::{Bereich, Groesse, Inhalt, ModellBauer};
use crate::textstelle::Element;

pub mod abtasten;
pub mod bedingung;
pub mod flaeche;
pub mod freiheit;
#[cfg(test)]
mod probe;
pub mod skizze;
pub(crate) mod strahl;
pub mod weg;
mod ziehen;
pub use ziehen::{Gezogen, Skizzenzug};

pub use bedingung::{Bedingung, Bedingungsart, Bedingungsfehler, Bezug};
pub use flaeche::{Klappung, Kontur, Konturfehler, OffeneKette};
pub use freiheit::Werkzeugfreiheit;
pub use skizze::{
    Anker, Anmerkung, Form, PunktNr, SKIZZE, Skizze, SkizzenFehler, Skizzenelement, Skizzenpunkt,
};
pub use weg::Wegstelle;

/// Die Werkzeuge, die es gibt: die geschlossene Liste. Jedes hat ein Schlüsselwort, mit dem
/// sein Abschnitt beginnt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Werkzeugart {
    /// Die ebene Skizze `sketch` ([`skizze`]).
    Skizze,
    /// Nur in den Tests: ein winziges zweites Werkzeug, das zeigt, dass der Rahmen nicht auf
    /// ein bestimmtes Werkzeug zugeschnitten ist.
    #[cfg(test)]
    Probe,
}

impl Werkzeugart {
    /// Alle Werkzeuge in fester Reihenfolge.
    #[cfg(not(test))]
    pub const ALLE: [Self; 1] = [Self::Skizze];
    /// Alle Werkzeuge in fester Reihenfolge.
    #[cfg(test)]
    pub const ALLE: [Self; 2] = [Self::Skizze, Self::Probe];

    /// Das Schlüsselwort, mit dem der Abschnitt beginnt.
    #[must_use]
    pub fn wort(self) -> &'static str {
        match self {
            Self::Skizze => skizze::Skizze::WORT,
            #[cfg(test)]
            Self::Probe => probe::Probe::WORT,
        }
    }

    /// Das Werkzeug zu einem Schlüsselwort.
    #[must_use]
    pub fn von(wort: &str) -> Option<Self> {
        Self::ALLE.into_iter().find(|a| a.wort() == wort)
    }

    /// Die Wörter, mit denen Zeilen im Abschnitt beginnen.
    #[must_use]
    pub fn zeilenwoerter(self) -> &'static [&'static str] {
        match self {
            Self::Skizze => skizze::Skizze::ZEILENWOERTER,
            #[cfg(test)]
            Self::Probe => probe::Probe::ZEILENWOERTER,
        }
    }

    /// Die Namen der Ergebnisfunktionen `f(Name)`.
    #[must_use]
    pub fn ergebnisse(self) -> &'static [&'static str] {
        match self {
            Self::Skizze => skizze::Skizze::ERGEBNISSE,
            #[cfg(test)]
            Self::Probe => probe::Probe::ERGEBNISSE,
        }
    }

    /// Ob das Werkzeug eine Einheit im Kopf verlangt, und welche Dimension sie haben muss
    /// (`None`: keine Einheit erlaubt oder jede).
    fn einheit(self) -> Kopfeinheit {
        match self {
            Self::Skizze => skizze::Skizze::EINHEIT,
            #[cfg(test)]
            Self::Probe => probe::Probe::EINHEIT,
        }
    }

    /// Liest die Zeilen eines Abschnitts dieses Werkzeugs.
    fn lies<'a>(self, kopf: &Werkzeugkopf, zeilen: &[&'a str]) -> Gelesen<'a, Werkzeugblock> {
        match self {
            Self::Skizze => {
                let (w, f) = skizze::Skizze::lies(kopf, zeilen);
                (Werkzeugblock::Skizze(w), f)
            }
            #[cfg(test)]
            Self::Probe => {
                let (w, f) = probe::Probe::lies(kopf, zeilen);
                (Werkzeugblock::Probe(w), f)
            }
        }
    }
}

/// Alle Schlüsselwörter der Werkzeuge.
pub fn woerter() -> impl Iterator<Item = &'static str> {
    Werkzeugart::ALLE.into_iter().map(Werkzeugart::wort)
}

/// Alle Wörter, mit denen Zeilen in Werkzeugabschnitten beginnen.
pub fn zeilenwoerter() -> impl Iterator<Item = &'static str> {
    Werkzeugart::ALLE
        .into_iter()
        .flat_map(|a| a.zeilenwoerter().iter().copied())
}

/// Alle Namen von Ergebnisfunktionen: kein Funktionsname in Formeln, der eine Größe meint.
pub fn ergebnisfunktionen() -> impl Iterator<Item = &'static str> {
    Werkzeugart::ALLE
        .into_iter()
        .flat_map(|a| a.ergebnisse().iter().copied())
}

/// Was ein Werkzeug als Einheit im Kopf erwartet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kopfeinheit {
    /// Keine Einheit.
    Keine,
    /// Eine Einheit, die eine Länge ist (`[mm]`, `[m]`).
    Laenge,
}

/// Der Kopf eines Werkzeugabschnitts: `<wort> Name [Einheit] "Beschreibung"`.
#[derive(Debug, Clone, PartialEq)]
pub struct Werkzeugkopf {
    /// Welches Werkzeug.
    pub art: Werkzeugart,
    /// Der Name, gefaltet. Innere Größen heißen `Name.…`.
    pub name: String,
    /// Die Einheit, wie sie dasteht (ohne Klammern), falls das Werkzeug eine hat. Bei einer
    /// Skizze mit zwei Einheiten (`sketch Last [m, N/m]`) die erste, für die x-Achse.
    pub einheit: Option<String>,
    /// Die zweite Einheit einer Skizze mit zwei Einheiten, für die y-Achse; `None` bei einer
    /// Einheit für beide Achsen.
    pub einheit_y: Option<String>,
    /// Die Beschreibung ohne Anführungszeichen (auch je Sprache).
    pub beschreibung: Option<crate::mehrsprachig::Beschreibung>,
}

impl Werkzeugkopf {
    /// Die gelesene Einheit; `None` ohne Einheit.
    #[must_use]
    pub fn gelesene_einheit(&self) -> Option<Einheit> {
        self.einheit.as_deref().and_then(|e| einheit::lies(e).ok())
    }

    /// Ob die Skizze je Achse eine eigene Einheit hat.
    #[must_use]
    pub fn hat_zwei_einheiten(&self) -> bool {
        self.einheit_y.is_some()
    }

    /// Die Einheit der y-Achse: die zweite, sonst die eine.
    #[must_use]
    pub fn einheit_der_y_achse(&self) -> Option<&str> {
        self.einheit_y.as_deref().or(self.einheit.as_deref())
    }

    /// Der Name einer inneren Größe: `Name.endung`.
    #[must_use]
    pub fn innen(&self, endung: &str) -> String {
        format!("{}.{endung}", self.name)
    }
}

/// Wo im Abschnitt etwas steht: Zeile (0 ist die erste Zeile nach dem Kopf) und die Bytes
/// in deren Text (ohne Kommentar und ohne Leerraum am Rand).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Zeilenort {
    /// Zeile im Abschnitt, ab 0.
    pub zeile: usize,
    /// Erstes Byte.
    pub von: usize,
    /// Byte nach dem letzten.
    pub bis: usize,
}

impl Zeilenort {
    /// Der Ort eines Stücks `stueck` der Zeile `zeile` mit dem Text `text`. Liegt das Stück
    /// nicht in der Zeile, die ganze Zeile.
    #[must_use]
    pub fn von(zeile: usize, text: &str, stueck: &str) -> Self {
        let anfang = stueck
            .as_ptr()
            .addr()
            .checked_sub(text.as_ptr().addr())
            .filter(|a| a + stueck.len() <= text.len());
        match anfang {
            Some(von) => Self {
                zeile,
                von,
                bis: von + stueck.len(),
            },
            None => Self {
                zeile,
                von: 0,
                bis: text.len(),
            },
        }
    }

    /// Das Stück dieser Stelle in den Zeilen; die erste Zeile, wenn es sie nicht gibt.
    pub(crate) fn in_zeilen<'a>(self, zeilen: &[&'a str]) -> &'a str {
        zeilen
            .get(self.zeile)
            .and_then(|z| z.get(self.von..self.bis))
            .unwrap_or_default()
    }
}

/// Ein Fehler beim Lesen eines Werkzeugabschnitts: wo, und was.
#[derive(Debug, Clone, PartialEq)]
pub struct Werkzeugfehler<'a> {
    /// Das Stück der Zeile, das er trifft (ein Stück des gelesenen Texts).
    pub stueck: &'a str,
    /// Was nicht stimmt.
    pub ursache: LeseUrsache,
}

/// Ergebnis des Lesens: das Werkzeug aus allem Lesbaren und die Fehler.
pub type Gelesen<'a, T> = (T, Vec<Werkzeugfehler<'a>>);

/// Eine innere Größe eines Werkzeugs, die der Kern als Größe `Name.endung` anlegt.
#[derive(Debug, Clone, PartialEq)]
pub struct Innengroesse {
    /// Endung des Namens hinter `Name.`.
    pub endung: String,
    /// Einheit.
    pub einheit: String,
    /// Startwert in dieser Einheit (aus der Zeichenlage).
    pub start: f64,
    /// Bereich für Größen mit Vorzeichen; `None` für positive Größen.
    pub bereich: Option<(f64, f64)>,
    /// Beschreibung.
    pub beschreibung: String,
}

/// Eine Gleichung, die ein Werkzeug an die Struktur gibt.
#[derive(Debug, Clone, PartialEq)]
pub struct Innengleichung {
    /// Name des Blocks hinter `Name: ` (etwa die Zeile der Bedingung).
    pub name: String,
    /// Wo sie im Abschnitt steht; `None` für Gleichungen ohne eigene Zeile (Ergebnisse,
    /// feste Lage): Sie stehen am Kopf.
    pub ort: Option<Zeilenort>,
    /// Linke Seite.
    pub links: Ausdruck,
    /// Rechte Seite.
    pub rechts: Ausdruck,
}

/// Wohin ein Werkzeug beim Absenken seine Gleichungen gibt. Kennt die inneren Größen und die
/// Größen des Modells.
pub struct Senke<'s> {
    innen: &'s HashMap<String, GroesseId>,
    finde: &'s dyn Fn(&str) -> Option<GroesseId>,
    zeilen: &'s [&'s str],
    pub(crate) gleichungen: Vec<Innengleichung>,
    pub(crate) fehler: Vec<(Zeilenort, LeseUrsache)>,
}

impl<'s> Senke<'s> {
    pub(crate) fn neu(
        innen: &'s HashMap<String, GroesseId>,
        finde: &'s dyn Fn(&str) -> Option<GroesseId>,
        zeilen: &'s [&'s str],
    ) -> Self {
        Self {
            innen,
            finde,
            zeilen,
            gleichungen: Vec::new(),
            fehler: Vec::new(),
        }
    }

    /// Die innere Größe mit dieser Endung als Formel.
    #[must_use]
    pub fn innen(&self, endung: &str) -> Option<Ausdruck> {
        self.innen.get(endung).copied().map(Ausdruck::Groesse)
    }

    /// Liest eine Formel über Größen des Modells (rechts vom `=` einer Bedingung). Ein Fehler
    /// wird an der Stelle vermerkt; dann `None`.
    pub fn formel(&mut self, ort: Zeilenort) -> Option<Ausdruck> {
        let text = ort.in_zeilen(self.zeilen);
        match crate::ausdruck::lies(text, &|n: &str| (self.finde)(n)) {
            Ok(a) => Some(a),
            Err(fehler) => {
                self.fehler.push((
                    ort,
                    LeseUrsache::Formel {
                        seite: Seite::Rechts,
                        fehler,
                    },
                ));
                None
            }
        }
    }

    /// Gibt eine Gleichung `links = rechts` an die Struktur.
    pub fn gleichung(
        &mut self,
        name: String,
        ort: Option<Zeilenort>,
        links: Ausdruck,
        rechts: Ausdruck,
    ) {
        self.gleichungen.push(Innengleichung {
            name,
            ort,
            links,
            rechts,
        });
    }

    /// Vermerkt einen Fehler an einer Stelle.
    pub fn fehler(&mut self, ort: Zeilenort, ursache: impl Into<LeseUrsache>) {
        self.fehler.push((ort, ursache.into()));
    }
}

/// Was jedes Werkzeug kann. Eine Umsetzung je Werkzeug, aufgerufen über [`Werkzeugblock`].
pub trait Werkzeug: Sized + Clone + fmt::Debug + PartialEq {
    /// Welches Werkzeug.
    const ART: Werkzeugart;
    /// Das Schlüsselwort des Abschnitts.
    const WORT: &'static str;
    /// Die Wörter, mit denen Zeilen innen beginnen.
    const ZEILENWOERTER: &'static [&'static str];
    /// Die Ergebnisfunktionen `f(Name)`; jede ist die innere Größe `Name.f`.
    const ERGEBNISSE: &'static [&'static str];
    /// Was das Werkzeug als Einheit im Kopf erwartet.
    const EINHEIT: Kopfeinheit;

    /// Liest die Zeilen zwischen Kopf und `end` (ohne Kommentare und Leerzeilen, ohne
    /// Leerraum am Rand). Liest weiter nach einem Fehler, damit alle Fehler auf einmal
    /// kommen; was nicht lesbar war, fehlt im Ergebnis.
    fn lies<'a>(kopf: &Werkzeugkopf, zeilen: &[&'a str]) -> Gelesen<'a, Self>;

    /// Die inneren Unbekannten mit Startwerten.
    fn innengroessen(&self, kopf: &Werkzeugkopf) -> Vec<Innengroesse>;

    /// Gibt die Gleichungen an die Struktur: Bedingungen, Ergebnisse und, was danach noch
    /// frei ist, feste Lage.
    fn gleichungen(&self, kopf: &Werkzeugkopf, senke: &mut Senke<'_>);

    /// `true`, wenn der Löser nur vom Startwert aus suchen soll: Gestreute weitere Anläufe
    /// könnten auf einem anderen Ast landen (eine Skizze würde umklappen).
    fn ast_treu(&self) -> bool {
        false
    }

    /// Hinweise des fehlerfrei gelesenen Werkzeugs (bei der Skizze offene Ketten).
    fn hinweise(&self, _kopf: &Werkzeugkopf) -> Vec<Werkzeughinweis> {
        Vec::new()
    }

    /// Die Stücke einer Zeile (Bytes), die Formeln über Größen des Modells sind: für
    /// Verzeichnis, Umbenennen und Hervorhebung.
    fn formelstuecke(zeile: &str) -> Vec<(usize, usize)>;
}

/// Ein Hinweis eines Werkzeugs zu einer seiner Zeilen, siehe [`Werkzeug::hinweise`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Werkzeughinweis {
    /// Die Zeile (unter den gelesenen Zeilen des Abschnitts).
    pub zeile: usize,
    /// Das Wort der Zeile, auf das er zeigt; die ganze Zeile, wenn es dort nicht steht.
    pub wort: String,
    /// Warum er steht.
    pub ursache: crate::bild::Hinweisursache,
}

/// Ein gelesenes Werkzeug, welcher Art auch immer.
#[derive(Debug, Clone, PartialEq)]
pub enum Werkzeugblock {
    /// Eine Skizze.
    Skizze(Skizze),
    /// Nur in den Tests, siehe [`Werkzeugart::Probe`].
    #[cfg(test)]
    Probe(probe::Probe),
}

impl Werkzeugblock {
    /// Welches Werkzeug.
    #[must_use]
    pub fn art(&self) -> Werkzeugart {
        match self {
            Self::Skizze(_) => skizze::Skizze::ART,
            #[cfg(test)]
            Self::Probe(_) => probe::Probe::ART,
        }
    }

    /// Die inneren Unbekannten mit Startwerten, siehe [`Werkzeug::innengroessen`].
    #[must_use]
    pub fn innengroessen(&self, kopf: &Werkzeugkopf) -> Vec<Innengroesse> {
        match self {
            Self::Skizze(w) => w.innengroessen(kopf),
            #[cfg(test)]
            Self::Probe(w) => w.innengroessen(kopf),
        }
    }

    /// Siehe [`Werkzeug::gleichungen`].
    pub fn gleichungen(&self, kopf: &Werkzeugkopf, senke: &mut Senke<'_>) {
        match self {
            Self::Skizze(w) => w.gleichungen(kopf, senke),
            #[cfg(test)]
            Self::Probe(w) => w.gleichungen(kopf, senke),
        }
    }

    /// Siehe [`Werkzeug::ast_treu`].
    #[must_use]
    pub fn ast_treu(&self) -> bool {
        match self {
            Self::Skizze(w) => w.ast_treu(),
            #[cfg(test)]
            Self::Probe(w) => w.ast_treu(),
        }
    }

    /// Siehe [`Werkzeug::hinweise`].
    #[must_use]
    pub fn hinweise(&self, kopf: &Werkzeugkopf) -> Vec<Werkzeughinweis> {
        match self {
            Self::Skizze(w) => w.hinweise(kopf),
            #[cfg(test)]
            Self::Probe(w) => w.hinweise(kopf),
        }
    }
}

impl Werkzeugblock {
    /// Was nach `freiheit` an diesem Werkzeug noch frei ist, in den Namen des Werkzeugs
    /// (bei der Skizze die Punkte).
    #[must_use]
    #[cfg_attr(
        not(test),
        expect(unused_variables, reason = "nur die Probe nennt Größen des Modells")
    )]
    pub fn freie_namen(
        &self,
        eintrag: &Werkzeugeintrag,
        freiheit: &Werkzeugfreiheit,
        modell: &crate::modell::Modell,
    ) -> Vec<String> {
        match self {
            Self::Skizze(s) => s
                .freie_punkte(eintrag, freiheit)
                .into_iter()
                .filter_map(|p| s.punkt(p).map(|p| p.name.clone()))
                .collect(),
            #[cfg(test)]
            Self::Probe(_) => freiheit
                .freie
                .iter()
                .filter_map(|&g| modell.groesse(g).map(|g| g.name().to_owned()))
                .collect(),
        }
    }
}

impl Werkzeugblock {
    /// Prüft eine gelöste Lage des Werkzeugs; `wert` gibt den Wert einer inneren Größe in
    /// ihrer Einheit. Fehlt ein Wert, gilt die Lage als nicht gelöst und wird nicht geprüft.
    ///
    /// # Errors
    /// [`Klappung`], wenn die Skizze umgeklappt ist.
    pub fn pruefe_loesung(
        &self,
        eintrag: &Werkzeugeintrag,
        wert: &dyn Fn(GroesseId) -> Option<f64>,
    ) -> Result<(), Klappung> {
        match self {
            Self::Skizze(s) => {
                let koord = |i: usize| eintrag.groessen.get(i).and_then(|&g| wert(g));
                let k = |p: skizze::PunktNr| -> Option<[f64; 2]> {
                    Some([koord(2 * p.nummer())?, koord(2 * p.nummer() + 1)?])
                };
                if (0..s.punkte().len()).any(|i| k(skizze::PunktNr::aus(i)).is_none()) {
                    return Ok(());
                }
                flaeche::pruefe_lage(s, &k)
            }
            #[cfg(test)]
            Self::Probe(_) => Ok(()),
        }
    }
}

impl Werkzeugblock {
    /// Die Vorzeichen der Lage, an denen man den Ast der Lösung erkennt: die Reihenfolge je
    /// zweier Punkte in x und y und je Bogen der Drehsinn (Kreuzprodukt `(anfang - mitte) x
    /// (ende - mitte)`). Ein Anteil, der null ist (senkrechte oder waagerechte Lage), zählt
    /// als 0 und ist kein Merkmal. Kippt ein Vorzeichen, ist die Skizze auf den anderen
    /// Ast der Lösungen gesprungen (ein Punkt unter statt über dem Mittelpunkt, eine Strecke
    /// rückwärts).
    #[must_use]
    #[expect(
        clippy::many_single_char_names,
        reason = "Vektorrechnung: Punkte u, v, m, a, e"
    )]
    pub fn lagezeichen(
        &self,
        eintrag: &Werkzeugeintrag,
        wert: &dyn Fn(GroesseId) -> Option<f64>,
    ) -> Vec<i8> {
        let vorzeichen = |x: f64, mass: f64| -> i8 {
            if x.abs() <= 1e-9 * mass {
                0
            } else if x > 0.0 {
                1
            } else {
                -1
            }
        };
        match self {
            Self::Skizze(s) => {
                let koord = |i: usize| eintrag.groessen.get(i).and_then(|&g| wert(g));
                let k = |p: skizze::PunktNr| -> Option<[f64; 2]> {
                    Some([koord(2 * p.nummer())?, koord(2 * p.nummer() + 1)?])
                };
                let mut zeichen = Vec::new();
                // Die Reihenfolge je zweier Punkte in x und in y (für kleine Skizzen): Ein
                // Maß ohne Vorzeichen (`distance`) lässt den Punkt auf beiden Seiten zu.
                let punkte: Vec<Option<[f64; 2]>> = (0..s.punkte().len())
                    .map(|i| k(skizze::PunktNr::aus(i)))
                    .collect();
                let umfang = punkte
                    .iter()
                    .flatten()
                    .flat_map(|p| [p[0].abs(), p[1].abs()])
                    .fold(0.0_f64, f64::max);
                if punkte.len() <= 40 {
                    for (i, p) in punkte.iter().enumerate() {
                        for q in punkte.iter().skip(i + 1) {
                            let (Some(p), Some(q)) = (p, q) else {
                                zeichen.extend([0, 0]);
                                continue;
                            };
                            zeichen.extend([
                                vorzeichen(q[0] - p[0], umfang),
                                vorzeichen(q[1] - p[1], umfang),
                            ]);
                        }
                    }
                }
                for e in s.elemente() {
                    if let skizze::Form::Bogen {
                        mitte,
                        anfang,
                        ende,
                    } = e.form
                    {
                        let (Some(m), Some(a), Some(e)) = (k(mitte), k(anfang), k(ende)) else {
                            zeichen.push(0);
                            continue;
                        };
                        let (u, v) = ([a[0] - m[0], a[1] - m[1]], [e[0] - m[0], e[1] - m[1]]);
                        let kreuz = u[0] * v[1] - u[1] * v[0];
                        zeichen.push(vorzeichen(kreuz, u[0].hypot(u[1]) * v[0].hypot(v[1])));
                    }
                }
                zeichen
            }
            #[cfg(test)]
            Self::Probe(_) => Vec::new(),
        }
    }
}

/// Die Verbindungen eines Werkzeugs zur Ebene: für die Kanten des Werkzeugknotens im Bild.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Werkzeugkanten {
    /// Die Größen des Modells, die das Werkzeug bindet (sie stehen in seinen Bedingungen,
    /// etwa `distance A B = b`), in der Reihenfolge der Kennungen.
    pub gebunden: Vec<GroesseId>,
    /// Die Blöcke außerhalb des Werkzeugs, die seine Ergebnisse oder Koordinaten nutzen
    /// (etwa `I = inertia_x(Profil)`), in der Reihenfolge der Kennungen.
    pub nutzer: Vec<BlockId>,
}

impl crate::modell::Modell {
    /// Das Werkzeug mit dieser Kennung.
    #[must_use]
    pub fn werkzeug_nach_id(&self, id: crate::id::WerkzeugId) -> Option<&Werkzeugeintrag> {
        use crate::id::Kennung as _;
        self.werkzeuge().get(id.nummer())
    }

    /// Die Kennung des Werkzeugs mit diesem Namen.
    #[must_use]
    pub fn werkzeug_id(&self, name: &str) -> Option<crate::id::WerkzeugId> {
        use crate::id::Kennung as _;
        let name = crate::ausdruck::gefaltet(name.trim());
        self.werkzeuge()
            .iter()
            .position(|w| w.kopf.name == name)
            .and_then(crate::id::WerkzeugId::aus_nummer)
    }

    /// Die Kanten des Werkzeugs `id` im Bild der Ebene.
    #[must_use]
    pub fn werkzeugkanten(&self, id: crate::id::WerkzeugId) -> Option<Werkzeugkanten> {
        let eintrag = self.werkzeug_nach_id(id)?;
        let mut innen: std::collections::HashSet<GroesseId> =
            eintrag.groessen.iter().copied().collect();
        // Die versteckten Größen der Abtastungen (`max_x(S)`, `top(S, z)` …) gehören zur
        // Skizze: Blöcke, die sie verwenden, nutzen die Skizze.
        innen.extend(
            self.abtastungen()
                .iter()
                .filter(|a| a.skizze() == eintrag.kopf.name)
                .map(crate::modell::Abtastung::groesse),
        );
        let mut gebunden = std::collections::BTreeSet::new();
        for &b in &eintrag.bloecke {
            for g in self
                .block(b)
                .map(|b| b.inhalt().ports())
                .unwrap_or_default()
            {
                if !innen.contains(&g) {
                    gebunden.insert(g);
                }
            }
        }
        let nutzer = self
            .bloecke()
            .iter()
            .filter(|(b, _)| !self.ist_innenblock(*b))
            .filter(|(_, block)| block.inhalt().ports().iter().any(|g| innen.contains(g)))
            .map(|(b, _)| b)
            .collect();
        Some(Werkzeugkanten {
            gebunden: gebunden.into_iter().collect(),
            nutzer,
        })
    }
}

/// Die Stücke einer Zeile eines Abschnitts dieser Art, die Formeln über Größen des Modells
/// sind, siehe [`Werkzeug::formelstuecke`].
#[must_use]
pub fn formelstuecke(art: Werkzeugart, zeile: &str) -> Vec<(usize, usize)> {
    match art {
        Werkzeugart::Skizze => skizze::Skizze::formelstuecke(zeile),
        #[cfg(test)]
        Werkzeugart::Probe => probe::Probe::formelstuecke(zeile),
    }
}

/// Ein Werkzeug im gelesenen Modell: Kopf, Inhalt und was der Kern daraus angelegt hat.
#[derive(Debug, Clone, PartialEq)]
pub struct Werkzeugeintrag<E: Ebene = Modellebene> {
    /// Der Kopf.
    pub kopf: Werkzeugkopf,
    /// Der Inhalt.
    pub block: Werkzeugblock,
    /// Die inneren Größen in der Reihenfolge von [`Werkzeug::innengroessen`].
    pub groessen: Vec<GroesseId<E>>,
    /// Die Blöcke der Gleichungen in der Reihenfolge von [`Werkzeug::gleichungen`].
    pub bloecke: Vec<BlockId<E>>,
    /// Zu jedem Block in `bloecke` die Zeile im Abschnitt (ab 0), aus der er stammt;
    /// `None` für eine Gleichung, die das Werkzeug selbst setzt (etwa die feste Lage).
    pub blockzeilen: Vec<Option<usize>>,
}

/// Ein Werkzeugabschnitt, wie ihn die Gliederung findet: Kopf, Zeilen bis vor `end`.
#[derive(Debug, Clone)]
pub(crate) struct RohWerkzeug<'a> {
    /// Welches Werkzeug.
    pub(crate) art: Werkzeugart,
    /// Die Kopfzeile.
    pub(crate) kopf: crate::lesen::Zeile<'a>,
    /// Die Zeilen zwischen Kopf und `end`.
    pub(crate) zeilen: Vec<crate::lesen::Zeile<'a>>,
    /// Die Nummer der letzten Zeile (`end` oder die letzte gelesene).
    pub(crate) ende: usize,
    /// Der Abschnitt hat einen Fehler in seiner Gliederung (kein `end`).
    pub(crate) kaputt: bool,
}

/// Fehler im gemeinsamen Rahmen eines Werkzeugabschnitts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rahmenfehler {
    /// Nach dem Schlüsselwort fehlt der Name.
    NameFehlt {
        /// Das Schlüsselwort.
        wort: &'static str,
    },
    /// Der Name ist kein gültiger Name (Buchstabe, dann Buchstaben, Ziffern, `_`).
    NameUngueltig {
        /// Der Name.
        name: String,
    },
    /// Zwei Werkzeuge gleichen Namens.
    NameDoppelt {
        /// Der Name.
        name: String,
    },
    /// Das Werkzeug braucht eine Längeneinheit in eckigen Klammern.
    LaengeFehlt {
        /// Das Schlüsselwort.
        wort: &'static str,
    },
    /// Die Einheit ist unlesbar oder keine Länge.
    EinheitFalsch {
        /// Die Einheit, wie sie dasteht.
        einheit: String,
    },
    /// Eine der zwei Einheiten einer Skizze ist unlesbar, oder es sind mehr als zwei.
    AchseneinheitFalsch {
        /// Der Text in den Klammern.
        text: String,
    },
    /// Das Werkzeug hat keine Einheit.
    EinheitUnerwartet {
        /// Das Schlüsselwort.
        wort: &'static str,
    },
    /// Die Beschreibung ist nicht mit `"` geschlossen.
    BeschreibungOffen,
    /// Eine mehrsprachige Beschreibung ist falsch geschrieben.
    Beschreibung(crate::mehrsprachig::Beschreibungsfehler),
    /// Text nach der Beschreibung.
    UnerwarteterText {
        /// Der Text.
        text: String,
    },
    /// Eine Zeile beginnt mit keinem Wort dieses Werkzeugs.
    UnbekannteZeile {
        /// Das Schlüsselwort des Werkzeugs.
        werkzeug: &'static str,
        /// Das erste Wort der Zeile.
        wort: String,
    },
    /// Der Abschnitt hat kein `end`.
    EndeFehlt {
        /// Das Schlüsselwort.
        wort: &'static str,
    },
    /// Das Schlüsselwort steht als Name einer Zeile (`sketch: …`).
    AlsName {
        /// Das Schlüsselwort.
        wort: &'static str,
    },
    /// Ein Werkzeug in einem anderen Abschnitt.
    Verschachtelt {
        /// Das Schlüsselwort.
        wort: &'static str,
    },
}

impl fmt::Display for Rahmenfehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameFehlt { wort } => {
                schreibe!(f, "nach {wort} fehlt der Name", "{wort} needs a name")
            }
            Self::NameUngueltig { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Name (Buchstabe, dann Buchstaben, Ziffern oder _)",
                "\"{name}\" is not a valid name (a letter, then letters, digits or _)"
            ),
            Self::NameDoppelt { name } => schreibe!(
                f,
                "\"{name}\" steht schon: zwei Werkzeuge dürfen nicht gleich heißen",
                "\"{name}\" already exists: two tools may not share a name"
            ),
            Self::LaengeFehlt { wort } => schreibe!(
                f,
                "{wort} braucht eine Längeneinheit in eckigen Klammern, z. B. [mm]",
                "{wort} needs a length unit in square brackets, such as [mm]"
            ),
            Self::EinheitFalsch { einheit } => schreibe!(
                f,
                "[{einheit}] ist keine Längeneinheit",
                "[{einheit}] is not a unit of length"
            ),
            Self::AchseneinheitFalsch { text } => schreibe!(
                f,
                "[{text}] ist keine lesbare Einheit; eine Skizze hat eine Längeneinheit [mm] oder zwei Einheiten, erst für x, dann für y, z. B. [m, N/m]",
                "[{text}] is not a readable unit; a sketch has one length unit [mm] or two units, first for x, then for y, e.g. [m, N/m]"
            ),
            Self::EinheitUnerwartet { wort } => {
                schreibe!(f, "{wort} hat keine Einheit", "{wort} takes no unit")
            }
            Self::Beschreibung(fehler) => write!(f, "{fehler}"),
            Self::BeschreibungOffen => schreibe!(
                f,
                "die Beschreibung ist nicht mit \" geschlossen",
                "the description is not closed with \""
            ),
            Self::UnerwarteterText { text } => {
                schreibe!(
                    f,
                    "unerwarteter Text \"{text}\"",
                    "unexpected text \"{text}\""
                )
            }
            Self::UnbekannteZeile { werkzeug, wort } => {
                let erlaubt = Werkzeugart::von(werkzeug)
                    .map(|a| a.zeilenwoerter().join(", "))
                    .unwrap_or_default();
                schreibe!(
                    f,
                    "\"{wort}\": eine Zeile in {werkzeug} beginnt mit {erlaubt} oder end",
                    "\"{wort}\": a line in {werkzeug} starts with {erlaubt} or end"
                )
            }
            Self::EndeFehlt { wort } => schreibe!(
                f,
                "{wort} ohne end: der Abschnitt endet mit einer Zeile end",
                "{wort} without end: the section ends with a line end"
            ),
            Self::AlsName { wort } => schreibe!(
                f,
                "{wort} ist ein Abschnitt und kein Name",
                "{wort} starts a section and is not a name"
            ),
            Self::Verschachtelt { wort } => schreibe!(
                f,
                "{wort} darf nicht in einem anderen Abschnitt stehen",
                "{wort} may not stand inside another section"
            ),
        }
    }
}

impl std::error::Error for Rahmenfehler {}

/// Fehler in einem Werkzeugabschnitt: im gemeinsamen Rahmen oder in einem Werkzeug.
#[derive(Debug, Clone, PartialEq)]
pub enum WerkzeugFehler {
    /// Im gemeinsamen Rahmen.
    Rahmen(Rahmenfehler),
    /// In einer Skizze.
    Skizze(SkizzenFehler),
    /// Im Werkzeug [`Werkzeugart::Probe`].
    #[cfg(test)]
    Probe(probe::Probefehler),
}

impl fmt::Display for WerkzeugFehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rahmen(fehler) => write!(f, "{fehler}"),
            Self::Skizze(fehler) => write!(f, "{fehler}"),
            #[cfg(test)]
            Self::Probe(fehler) => write!(f, "{fehler}"),
        }
    }
}

impl std::error::Error for WerkzeugFehler {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Rahmen(fehler) => Some(fehler),
            Self::Skizze(fehler) => Some(fehler),
            #[cfg(test)]
            Self::Probe(_) => None,
        }
    }
}

impl From<Rahmenfehler> for LeseUrsache {
    fn from(fehler: Rahmenfehler) -> Self {
        Self::Werkzeug(WerkzeugFehler::Rahmen(fehler))
    }
}

/// Liest den Kopf `Name [Einheit] "Beschreibung"` nach dem Schlüsselwort. Gibt den Kopf und
/// das Stück des Namens.
#[expect(
    clippy::too_many_lines,
    reason = "Name, Einheit(en) und Beschreibung der Reihe nach"
)]
pub(crate) fn lies_kopf<'a>(
    art: Werkzeugart,
    rest: &'a str,
    ganz: &'a str,
) -> Result<(Werkzeugkopf, &'a str), Werkzeugfehler<'a>> {
    let fehler = |stueck: &'a str, f: Rahmenfehler| Werkzeugfehler {
        stueck,
        ursache: f.into(),
    };
    let wort = art.wort();
    let (name, mut nach) = crate::lesen::erstes_wort(rest);
    if name.is_empty() {
        return Err(fehler(ganz, Rahmenfehler::NameFehlt { wort }));
    }
    let name_gefaltet = crate::ausdruck::gefaltet(name).into_owned();
    if !crate::ausdruck::ist_groessenname(&name_gefaltet) {
        return Err(fehler(
            name,
            Rahmenfehler::NameUngueltig {
                name: name.to_owned(),
            },
        ));
    }
    let mut einheit = None;
    let mut einheit_y = None;
    if let Some(innen) = nach.strip_prefix('[') {
        let Some((text, danach)) = innen.split_once(']') else {
            return Err(fehler(
                nach,
                Rahmenfehler::EinheitFalsch {
                    einheit: innen.to_owned(),
                },
            ));
        };
        let text_stueck = text.trim();
        match art.einheit() {
            Kopfeinheit::Keine => {
                return Err(fehler(text, Rahmenfehler::EinheitUnerwartet { wort }));
            }
            Kopfeinheit::Laenge if text_stueck.contains(',') => {
                // Zwei Einheiten, erst für x, dann für y; jede von beliebiger Dimension.
                let teile: Vec<&str> = text_stueck.split(',').map(str::trim).collect();
                let gut = teile.len() == 2 && teile.iter().all(|t| einheit::lies(t).is_ok());
                if !gut {
                    return Err(fehler(
                        text,
                        Rahmenfehler::AchseneinheitFalsch {
                            text: text_stueck.to_owned(),
                        },
                    ));
                }
                einheit_y = teile.get(1).map(|t| (*t).to_owned());
            }
            Kopfeinheit::Laenge => {
                let laenge = einheit::lies("m").ok().map(|m| m.dimension());
                let passt = einheit::lies(text_stueck)
                    .ok()
                    .is_some_and(|e| Some(e.dimension()) == laenge);
                if !passt {
                    return Err(fehler(
                        text,
                        Rahmenfehler::EinheitFalsch {
                            einheit: text_stueck.to_owned(),
                        },
                    ));
                }
            }
        }
        einheit = Some(match &einheit_y {
            Some(_) => text_stueck
                .split(',')
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned(),
            None => text_stueck.to_owned(),
        });
        nach = danach.trim_start();
    } else if art.einheit() == Kopfeinheit::Laenge {
        return Err(fehler(name, Rahmenfehler::LaengeFehlt { wort }));
    }
    let mut beschreibung = None;
    match crate::mehrsprachig::lies(nach) {
        Ok(Some((b, danach))) => {
            beschreibung = Some(b);
            nach = danach.trim_start();
        }
        Ok(None) => {}
        Err((stueck, crate::mehrsprachig::Beschreibungsfehler::Offen)) => {
            return Err(fehler(stueck, Rahmenfehler::BeschreibungOffen));
        }
        Err((stueck, andere)) => return Err(fehler(stueck, Rahmenfehler::Beschreibung(andere))),
    }
    if !nach.is_empty() {
        return Err(fehler(
            nach,
            Rahmenfehler::UnerwarteterText {
                text: nach.to_owned(),
            },
        ));
    }
    Ok((
        Werkzeugkopf {
            art,
            name: name_gefaltet,
            einheit,
            einheit_y,
            beschreibung,
        },
        name,
    ))
}

/// Liest den Inhalt eines Abschnitts: prüft zuerst, dass jede Zeile mit einem Wort des
/// Werkzeugs beginnt (die übrigen sind Fehler und fallen weg), dann liest das Werkzeug.
pub(crate) fn lies_inhalt<'a>(
    kopf: &Werkzeugkopf,
    zeilen: &[&'a str],
) -> (Werkzeugblock, Vec<Werkzeugfehler<'a>>, Vec<usize>) {
    let erlaubt = kopf.art.zeilenwoerter();
    let mut fehler = Vec::new();
    let mut lesbar = Vec::with_capacity(zeilen.len());
    let mut nummern = Vec::with_capacity(zeilen.len());
    for (i, zeile) in zeilen.iter().enumerate() {
        let (wort, _) = crate::lesen::erstes_wort(zeile);
        if erlaubt.contains(&wort) {
            lesbar.push(*zeile);
            nummern.push(i);
        } else {
            fehler.push(Werkzeugfehler {
                stueck: wort,
                ursache: Rahmenfehler::UnbekannteZeile {
                    werkzeug: kopf.art.wort(),
                    wort: wort.to_owned(),
                }
                .into(),
            });
        }
    }
    let (block, mut weitere) = kopf.art.lies(kopf, &lesbar);
    fehler.append(&mut weitere);
    (block, fehler, nummern)
}

/// Warum sich eine Ergebnisfunktion nicht auflösen lässt, siehe [`formelfunktion`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Funktionsfehler {
    /// Eine Größe fehlt: das Werkzeug oder der Punkt. `name` ist, was fehlt, `argument` das
    /// Argument, in dem es steht.
    Fehlt {
        /// Der gesuchte Name.
        name: String,
        /// Welches Argument (ab 0).
        argument: usize,
    },
    /// Die Funktion nimmt keinen Bezugspunkt.
    OhneBezugspunkt,
    /// Die Funktion mischt beide Achsen einer Skizze mit zwei Einheiten.
    Gemischt,
}

/// Die Ergebnisfunktionen mit Lagebezug: Sie nehmen als zweites Argument einen Punkt der
/// Skizze und gelten dann um ihn statt um den Schwerpunkt (`inertia_x(S, P)`).
pub const MIT_BEZUGSPUNKT: [&str; 7] = [
    "centroid_x",
    "centroid_y",
    "inertia_x",
    "inertia_y",
    "inertia_xy",
    "inertia_1",
    "inertia_2",
];

/// Löst in einer Formel eine Funktion `f(Name)` eines Werkzeugs auf: die innere Größe
/// `Name.f`. Mit einem Punkt als zweitem Argument (`inertia_x(Name, P)`) gilt sie um diesen
/// Punkt statt um den Schwerpunkt ([`MIT_BEZUGSPUNKT`]). `None`, wenn `name` keine
/// Ergebnisfunktion ist oder die Zahl der Argumente nicht passt; `Some(Err(…))`, wenn eine
/// Größe fehlt oder die Funktion keinen Bezugspunkt nimmt.
pub(crate) fn formelfunktion<E: Ebene>(
    name: &str,
    argumente: &[&str],
    finde: &dyn Fn(&str) -> Option<GroesseId<E>>,
) -> Option<Result<Ausdruck<E>, Funktionsfehler>> {
    if name == ABSTAND {
        return abstand(argumente, finde);
    }
    if !ergebnisfunktionen().any(|f| f == name) {
        return None;
    }
    let groesse = |voll: String, argument: usize| {
        finde(&voll)
            .map(Ausdruck::Groesse)
            .ok_or(Funktionsfehler::Fehlt {
                name: voll,
                argument,
            })
    };
    // Eine Skizze mit zwei Einheiten hat nur Fläche und Schwerpunkt: Fehlt ihr `perimeter` und
    // anderes, das beide Achsen mischt, sagt das eine eigene Meldung.
    let gemischt = |werkzeug: &str| {
        !["area", "centroid_x", "centroid_y"].contains(&name)
            && finde(&format!("{werkzeug}.area")).is_some()
            && finde(&format!("{werkzeug}.{name}")).is_none()
    };
    match argumente {
        [werkzeug] | [werkzeug, _] if gemischt(werkzeug) => Some(Err(Funktionsfehler::Gemischt)),
        [werkzeug] => Some(groesse(format!("{werkzeug}.{name}"), 0)),
        [_, _] if !MIT_BEZUGSPUNKT.contains(&name) => Some(Err(Funktionsfehler::OhneBezugspunkt)),
        [werkzeug, punkt] => Some(um_punkt(name, werkzeug, punkt, &groesse)),
        _ => None,
    }
}

/// Eine Ergebnisfunktion mit Lagebezug um den Punkt `punkt` der Skizze `werkzeug` (Steiner):
/// `inertia_x(S, P) = I_x + A (y_S − P.y)²`, `centroid_x(S, P) = x_S − P.x`, die Hauptmomente
/// aus den verschobenen Momenten. Der Punkt steht mit oder ohne Namen der Skizze davor
/// (`P` oder `S.P`).
fn um_punkt<E: Ebene>(
    name: &str,
    werkzeug: &str,
    punkt: &str,
    groesse: &dyn Fn(String, usize) -> Result<Ausdruck<E>, Funktionsfehler>,
) -> Result<Ausdruck<E>, Funktionsfehler> {
    use flaeche::Zahlwerk as _;
    let gefaltet_werkzeug = crate::ausdruck::gefaltet(werkzeug);
    let punkt = punkt
        .split_once('.')
        .filter(|(vor, _)| crate::ausdruck::gefaltet(vor) == gefaltet_werkzeug)
        .map_or(punkt, |(_, p)| p);
    let koordinate = |achse: &str| {
        groesse(format!("{werkzeug}.{punkt}.{achse}"), 1).map_err(|f| match f {
            Funktionsfehler::Fehlt { argument, .. } => Funktionsfehler::Fehlt {
                name: format!("{werkzeug}.{punkt}"),
                argument,
            },
            Funktionsfehler::OhneBezugspunkt => Funktionsfehler::OhneBezugspunkt,
            Funktionsfehler::Gemischt => Funktionsfehler::Gemischt,
        })
    };
    let ergebnis = |f: &str| groesse(format!("{werkzeug}.{f}"), 0);
    let px = koordinate("x")?;
    let py = koordinate("y")?;
    // Abstand des Schwerpunkts vom Punkt.
    let dx = ergebnis("centroid_x")?.minus(px);
    let dy = ergebnis("centroid_y")?.minus(py);
    if name == "centroid_x" {
        return Ok(dx);
    }
    if name == "centroid_y" {
        return Ok(dy);
    }
    let a = ergebnis("area")?;
    let ix = ergebnis("inertia_x")?.plus(a.clone().mal(dy.clone().quadrat()));
    let iy = ergebnis("inertia_y")?.plus(a.clone().mal(dx.clone().quadrat()));
    let ixy = ergebnis("inertia_xy")?.plus(a.mal(dx).mal(dy));
    Ok(match name {
        "inertia_x" => ix,
        "inertia_y" => iy,
        "inertia_xy" => ixy,
        "inertia_1" => flaeche::hauptmomente(ix, iy, ixy).0,
        _ => flaeche::hauptmomente(ix, iy, ixy).1,
    })
}

/// Ob ein Formelfehler von einer Ergebnisfunktion kommt, deren Werkzeug fehlt.
#[must_use]
pub fn ist_ergebnisfunktion(name: &str) -> bool {
    name == ABSTAND
        || ergebnisfunktionen().any(|f| f == name)
        || abtasten::Abtastart::aus_name(name).is_some()
}

/// Die Funktion `distance(S.A, S.B)`: Abstand zweier Punkte einer Skizze.
pub const ABSTAND: &str = "distance";

/// `distance(S.A, S.B)` als `sqrt((B.x − A.x)² + (B.y − A.y)²)`.
fn abstand<E: Ebene>(
    argumente: &[&str],
    finde: &dyn Fn(&str) -> Option<GroesseId<E>>,
) -> Option<Result<Ausdruck<E>, Funktionsfehler>> {
    let [a, b] = argumente else {
        return None;
    };
    let koordinate = |p: &str, achse: &str| {
        let voll = format!("{p}.{achse}");
        finde(&voll)
            .map(Ausdruck::Groesse)
            .ok_or(Funktionsfehler::Fehlt {
                name: voll,
                argument: usize::from(p == *b),
            })
    };
    let quadrat = |achse: &str| -> Result<Ausdruck<E>, Funktionsfehler> {
        let d = Ausdruck::Sub(
            Box::new(koordinate(b, achse)?),
            Box::new(koordinate(a, achse)?),
        );
        Ok(Ausdruck::Pot(Box::new(d), Box::new(Ausdruck::Zahl(2.0))))
    };
    Some((|| {
        Ok(Ausdruck::Fkt(
            crate::ausdruck::Funktion::Sqrt,
            Box::new(Ausdruck::Add(
                Box::new(quadrat("x")?),
                Box::new(quadrat("y")?),
            )),
        ))
    })())
}

/// Ein Werkzeug nach dem Anlegen seiner inneren Größen, vor seinen Gleichungen.
pub(crate) struct Angelegt<'r, 'a> {
    roh: &'r RohWerkzeug<'a>,
    kopf: Werkzeugkopf,
    name_stueck: &'a str,
    block: Werkzeugblock,
    /// Die lesbaren Zeilen (Texte) und ihre Nummern in der Datei.
    texte: Vec<&'a str>,
    nummern: Vec<usize>,
    innen: HashMap<String, GroesseId>,
    groessen: Vec<GroesseId>,
}

/// Erster Schritt des Absenkens: Kopf und Inhalt lesen, innere Größen anlegen. `None`, wenn
/// das Werkzeug Fehler hat; dann gilt sein Name als fehlend, Formeln `f(Name)` melden nur
/// eine Folge.
pub(crate) fn lies_groessen<'r, 'a>(
    roh: &'r RohWerkzeug<'a>,
    bauer: &mut ModellBauer,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Option<Angelegt<'r, 'a>>, Abbruch> {
    let melde = |sammler: &mut Sammler<'_, '_>, f: Werkzeugfehler<'_>| {
        sammler.melde(crate::lesen::roh(f.stueck, f.ursache))
    };
    let (kopf, name_stueck) = match lies_kopf(roh.art, roh.kopf.rest, roh.kopf.ganz) {
        Ok(k) => k,
        Err(f) => {
            sammler.werkzeug_fehlt(crate::lesen::erstes_wort(roh.kopf.rest).0);
            melde(sammler, f)?;
            return Ok(None);
        }
    };
    if bauer.hat_werkzeug(&kopf.name) {
        sammler.melde(crate::lesen::roh(
            name_stueck,
            Rahmenfehler::NameDoppelt {
                name: name_stueck.to_owned(),
            },
        ))?;
        return Ok(None);
    }
    let alle: Vec<&'a str> = roh.zeilen.iter().map(|z| z.ganz).collect();
    let (block, fehler, lesbar) = lies_inhalt(&kopf, &alle);
    let gut = fehler.is_empty() && !roh.kaputt;
    for f in fehler {
        melde(sammler, f)?;
    }
    if !gut {
        sammler.werkzeug_fehlt(&kopf.name);
        return Ok(None);
    }
    let texte: Vec<&'a str> = lesbar
        .iter()
        .filter_map(|&i| alle.get(i).copied())
        .collect();
    for h in block.hinweise(&kopf) {
        let Some(zeile) = texte.get(h.zeile) else {
            continue;
        };
        let stueck = zeile
            .split(|z: char| !(z.is_alphanumeric() || z == '_'))
            .find(|w| *w == h.wort)
            .unwrap_or(zeile);
        sammler.hinweis(crate::bild::Hinweis {
            stelle: sammler.karten.stelle(stueck),
            ursache: h.ursache,
        });
    }
    let nummern: Vec<usize> = lesbar
        .iter()
        .filter_map(|&i| roh.zeilen.get(i).map(|z| z.nummer))
        .collect();
    let ast_treu = block.ast_treu();
    let mut innen = HashMap::new();
    let mut groessen = Vec::new();
    for g in block.innengroessen(&kopf) {
        let mut groesse = Groesse::neu(kopf.innen(&g.endung), g.einheit)
            .mit_beschreibung(g.beschreibung)
            .mit_start(g.start, ast_treu);
        if let Some((unten, oben)) = g.bereich
            && let Ok(bereich) = Bereich::neu(unten, oben)
        {
            groesse = groesse.mit_bereich(bereich);
        }
        match bauer.innengroesse(groesse) {
            Ok(id) => {
                let fundort = sammler.fundort(name_stueck, roh.kopf.nummer, roh.ende);
                bauer.fundort(Element::Groesse(id), fundort);
                innen.insert(g.endung, id);
                groessen.push(id);
            }
            Err(f) => {
                sammler.werkzeug_fehlt(&kopf.name);
                sammler.melde(crate::lesen::roh(name_stueck, f))?;
                return Ok(None);
            }
        }
    }
    match &block {
        Werkzeugblock::Skizze(skizze) => bauer.abtastbar(
            &kopf.name,
            crate::modell::Abtastskizze {
                skizze: skizze.clone(),
                innen: innen.clone(),
                einheit: kopf.einheit.clone().unwrap_or_else(|| "m".to_owned()),
                einheit_y: kopf.einheit_y.clone(),
            },
        ),
        #[cfg(test)]
        Werkzeugblock::Probe(_) => {}
    }
    Ok(Some(Angelegt {
        roh,
        kopf,
        name_stueck,
        block,
        texte,
        nummern,
        innen,
        groessen,
    }))
}

/// Zweiter Schritt des Absenkens: die Gleichungen als Blöcke anlegen und das Werkzeug im
/// Modell vermerken.
pub(crate) fn lies_gleichungen(
    angelegt: Angelegt<'_, '_>,
    bauer: &mut ModellBauer,
    sammler: &mut Sammler<'_, '_>,
) -> Result<(), Abbruch> {
    let Angelegt {
        roh,
        kopf,
        name_stueck,
        block,
        texte,
        nummern,
        innen,
        groessen,
    } = angelegt;
    let (gleichungen, fehler) = {
        let finde = |name: &str| bauer.groesse_id(name);
        let mut senke = Senke::neu(&innen, &finde, &texte);
        block.gleichungen(&kopf, &mut senke);
        (senke.gleichungen, senke.fehler)
    };
    let mut gut = fehler.is_empty();
    for (ort, ursache) in fehler {
        sammler.melde(crate::lesen::roh(ort.in_zeilen(&texte), ursache))?;
    }
    let mut bloecke = Vec::with_capacity(gleichungen.len());
    let mut blockzeilen = Vec::with_capacity(gleichungen.len());
    let mut namen: HashMap<String, usize> = HashMap::new();
    for g in gleichungen {
        let zaehler = namen.entry(g.name.clone()).or_insert(0);
        *zaehler += 1;
        let name = match *zaehler {
            1 => format!("{}: {}", kopf.name, g.name),
            n => format!("{}: {} ({n})", kopf.name, g.name),
        };
        let g_zeile = g.ort.map(|o| o.zeile);
        let (stueck, zeile) = match g.ort {
            Some(ort) => (
                texte.get(ort.zeile).copied().unwrap_or(name_stueck),
                nummern.get(ort.zeile).copied().unwrap_or(roh.kopf.nummer),
            ),
            None => (name_stueck, roh.kopf.nummer),
        };
        let inhalt = Inhalt::Gleichung {
            links: g.links,
            rechts: g.rechts,
        };
        match bauer.innenblock(name, inhalt) {
            Ok(id) => {
                let fundort = sammler.fundort(stueck, zeile, zeile);
                bauer.fundort(Element::Block(id), fundort);
                bloecke.push(id);
                blockzeilen.push(g_zeile);
            }
            Err(f) => {
                gut = false;
                sammler.melde(crate::lesen::roh(stueck, f))?;
            }
        }
    }
    if !gut {
        sammler.werkzeug_fehlt(&kopf.name);
    }
    bauer.werkzeug(Werkzeugeintrag {
        kopf,
        block,
        groessen,
        bloecke,
        blockzeilen,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Belegung, Frage, Ort, Struktur, lies_modell, lies_modell_alles};

    const PROBE: &str = "\
quantity d [m] 0.. \"Abstand\"
quantity y [m] 0.. \"Ergebnis\"
probe P [mm] \"Punkt\"
    at 2000   # Zeichenlage
    length = d
end
block Ergebnis: y = P.double()
";

    fn loese(modell: &crate::Modell, bekannt: &[(&str, f64)], gesucht: &str) -> f64 {
        let id = |n: &str| modell.groesse_id(n).unwrap();
        let struktur = Struktur::neu(modell);
        let frage = struktur
            .pruefe(&Frage::neu(
                bekannt.iter().map(|(n, _)| id(n)).collect(),
                vec![id(gesucht)],
            ))
            .unwrap();
        let mut belegung = Belegung::default();
        for (n, w) in bekannt {
            belegung.setze(id(n), *w);
        }
        Ort::neu(&frage, &belegung)
            .unwrap()
            .loese()
            .unwrap()
            .wert(id(gesucht))
            .unwrap()
    }

    /// Ein zweites Werkzeug läuft durch denselben Rahmen: Kopf, innere Größen mit
    /// Startwert, Gleichungen, Ergebnisfunktion, ungerichtet.
    #[test]
    fn probewerkzeug_durch_den_rahmen() {
        let modell = lies_modell(PROBE).unwrap();
        let [eintrag] = modell.werkzeuge() else {
            panic!("ein Werkzeug erwartet");
        };
        assert_eq!(eintrag.kopf.art, Werkzeugart::Probe);
        assert_eq!(eintrag.kopf.einheit.as_deref(), Some("mm"));
        assert_eq!(
            eintrag
                .kopf
                .beschreibung
                .as_ref()
                .map(crate::mehrsprachig::Beschreibung::jetzt),
            Some("Punkt")
        );
        let x = modell.groesse(modell.groesse_id("P.x").unwrap()).unwrap();
        assert_eq!(x.start(), Some(2000.0));
        assert!(x.ist_ast_treu());
        // d [m] → P.x [mm] → double [mm] → y [m].
        let y = loese(&modell, &[("d", 3.0)], "y");
        assert!((y - 6.0).abs() < 1e-12, "{y}");
        // Umgekehrt: aus dem Ergebnis die Bemaßung.
        let d = loese(&modell, &[("y", 5.0)], "d");
        assert!((d - 2.5).abs() < 1e-12, "{d}");
        let block = modell.block_id("P: length").unwrap();
        assert_eq!(modell.werkzeug_von_block(block), Some(eintrag));
    }

    /// Fehler im Rahmen und im Werkzeug stehen an ihrer Stelle; Formeln, die das
    /// fehlerhafte Werkzeug nennen, melden nur eine Folge.
    #[test]
    fn fehler_an_der_stelle() {
        let text = PROBE
            .replace("at 2000", "at zwei")
            .replace("length", "lenght");
        let gelesen = lies_modell_alles(&text);
        let meldungen: Vec<(usize, String, crate::Fehlerart)> = gelesen
            .fehler
            .iter()
            .map(|f| (f.stelle.zeile, f.ursache.to_string(), f.art))
            .collect();
        assert_eq!(meldungen.len(), 3, "{meldungen:?}");
        assert_eq!(meldungen[0].0, 4, "{meldungen:?}");
        assert_eq!(meldungen[1].0, 5, "{meldungen:?}");
        assert!(meldungen[1].1.contains("lenght"), "{meldungen:?}");
        assert_eq!(meldungen[2].0, 7, "{meldungen:?}");
        assert_eq!(meldungen[2].2, crate::Fehlerart::Folge, "{meldungen:?}");
        // Ohne end endet der Abschnitt mit einem Fehler am Kopf.
        let ohne_ende = PROBE.replace("end\n", "");
        let gelesen = lies_modell_alles(&ohne_ende);
        assert!(
            gelesen
                .fehler
                .iter()
                .any(|f| f.stelle.zeile == 3 && f.ursache.to_string().contains("end")),
            "{:?}",
            gelesen.fehler
        );
        // Die Einheit im Kopf muss eine Länge sein.
        let gelesen = lies_modell_alles(&PROBE.replace("[mm]", "[kg]"));
        assert_eq!(gelesen.fehler[0].stelle.zeile, 3);
    }

    /// Im Baustein gehört das Werkzeug zu jedem Teil.
    #[test]
    fn im_baustein() {
        let text = "\
component Halter
    port d [m]
    port y [m]
    probe P [m]
        at 1
        length = d
    end
    block Ergebnis: y = P.double()
end
part h1: Halter
part h2: Halter
";
        let modell = lies_modell(text).unwrap();
        assert!(modell.groesse_id("h1.P.x").is_some());
        assert!(modell.groesse_id("h2.P.double").is_some());
        let y = loese(&modell, &[("h2.d", 4.0)], "h2.y");
        assert!((y - 8.0).abs() < 1e-12, "{y}");
    }
}
