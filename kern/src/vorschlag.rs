//! Vorschläge zum Vervollständigen an einem Ort des Texts.
//!
//! [`Verzeichnis::vorschlaege`] gibt für einen Ort, auch mitten in einer unfertigen Zeile
//! und in einer Datei mit Fehlern, was dort stehen kann: das angefangene Wort, das ersetzt
//! wird, und alle am Ort gültigen Vorschläge. Der Kern ordnet nicht nach Tippnähe und
//! filtert nicht nach dem angefangenen Wort; das macht der Editor. Die Reihenfolge ist
//! fest: die Namen der Ebene in der Reihenfolge des Texts, dann die Teile, dann Funktionen
//! und Wörter.
//!
//! Was vorgeschlagen wird, hängt am Ort ([`Vorschlagsort`]). Vorgeschlagen wird nur, was
//! dort gültig ist: keine Größe einer fremden Ebene, kein Baustein, den die Datei nicht
//! sieht. Hinter einem Teil und einem Punkt (`s1.`) stehen die Größen seines Bausteins.
//! Eine neue Art von Zeile kommt in [`Verzeichnis::vorschlaege`] als ein Zweig dazu.

use std::collections::HashMap;

use crate::Zielrichtung;
use crate::ausdruck::{KONSTANTEN, gefaltet, ist_kombinierend};
use crate::baustein::VERBOTEN_IM_BAUSTEIN;
use crate::bibliothek::{
    IMPORT, Quelle, bausteine_in, loese_auf, ordner_von, relativ, zerlege_import,
};
use crate::frage::{FRAGE, Fragewort, glieder, richtungswort};
use crate::lesen::{Fallzeile, ZEILENANFAENGE, erstes_wort, ohne_kommentar};
use crate::quelltext::{Elementart, FUNKTIONEN, kopfart};
use crate::signatur::{Argumentart, Signaturhilfe};
use crate::symbol::FORMEN;
use crate::textstelle::{Datei, Stelle, Textort};
use crate::verzeichnis::{Eintrag, Info, Reihenart, Sichtbereich, Verzeichnis, Zeile};
use crate::werkzeug::Werkzeugart;
use crate::zeilenname::geschrieben;

/// So viele Teile tief nennen die Vorschläge hinter `checks` die Nachweise in Teilen.
const TIEFE_NACHWEISE: usize = 8;
/// So viele Nachweise des Modells nennen die Vorschläge hinter `checks` höchstens.
const GRENZE_NACHWEISE: usize = 200;

/// An was für einem Ort die Vorschläge stehen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vorschlagsort {
    /// Hier schlägt der Kern nichts vor (Kommentar, Beschreibung, Name einer Festlegung,
    /// Zahl).
    Nichts,
    /// Am Anfang einer Zeile: die dort erlaubten Schlüsselwörter.
    Zeilenanfang,
    /// In einer Formel: Größen der Ebene, Teile, Funktionen.
    Formel,
    /// In der Bedingung eines Falls: wie in einer Formel, dazu Auswahlen.
    Bedingung,
    /// In einer Liste von Größen (Katalogspalten, Datenspalten, `depends`, `balance`,
    /// `scaling`, Kopf einer Stufentabelle oder Kennlinie).
    Groessen,
    /// Hinter `per`: die Auswahlen der Ebene.
    Auswahlen,
    /// Hinter `part x:`: die sichtbaren Bausteine.
    Bausteine,
    /// In den Klammern eines Teils links vom `=`: die Größen und Auswahlen des Bausteins,
    /// die noch nicht übergeben sind.
    UebergabeInnen,
    /// In den Klammern eines Teils rechts vom `=`: die Größen und Auswahlen der Ebene.
    UebergabeAussen,
    /// In einem Punkt vor dem `=`: Größen, Auswahlen und Teile, die er noch nicht nennt.
    Punkt,
    /// Hinter `is`, in der Zeile `per:` und in einem Punkt hinter `Auswahl =`: die Werte
    /// der Auswahl.
    Werte,
    /// Hinter `import "`: die Dateien der Quelle.
    Dateien,
    /// In den eckigen Klammern einer Größe: die Einheiten, die schon vorkommen.
    Einheiten,
    /// In einer `quantity`-Zeile hinter der Einheit: Art und Wertemenge.
    Merkmale,
    /// Hinter `uncertainty` und `row`: die Datenreihen.
    Datenreihen,
    /// Im Block eines Bausteins in einem Text von `symbol` hinter `{`: `name`, `component` und die Größen
    /// des Bausteins.
    Platzhalter,
    /// Im Abschnitt `question` hinter `checks`: die Nachweise des Modells und der Frage,
    /// die die Zeile noch nicht nennt.
    Nachweise,
    /// Im Abschnitt `question` hinter `start`: die Punkte.
    Punkte,
    /// Im Abschnitt `question` hinter `goal` und der Größe: `min`, `max`.
    Richtung,
    /// In einem Block `{ … }` am Ende einer Kopfzeile ([`crate::metadaten`]) an der Stelle
    /// eines Schlüssels: die bekannten Schlüssel.
    MetadatenSchluessel,
    /// In einem Block `{ … }` hinter `schluessel:`: die Werte, die der Schlüssel annimmt.
    MetadatenWerte,
}

/// Was ein Vorschlag ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vorschlagsart {
    /// Ein Schlüsselwort am Anfang einer Zeile.
    Zeilenanfang,
    /// Eine Größe.
    Groesse,
    /// Eine Auswahl.
    Auswahl,
    /// Ein Katalog.
    Katalog,
    /// Ein Teil; dahinter folgt `.` und eine Größe seines Bausteins.
    Teil,
    /// Ein Baustein.
    Baustein,
    /// Ein Wert einer Auswahl oder eine Zeile eines Katalogs.
    Wert,
    /// Eine Funktion; dahinter folgt `(`.
    Funktion,
    /// Die Konstante `pi`.
    Konstante,
    /// Ein Schlüsselwort innerhalb einer Zeile (`over`, `balance`, `from`).
    Wort,
    /// Eine Datei.
    Datei,
    /// Eine Einheit.
    Einheit,
    /// Eine Datenreihe.
    Datenreihe,
    /// Ein Block (als Nachweis im Abschnitt `question`).
    Block,
    /// Ein Punkt (im Abschnitt `question` hinter `start`) oder ein Punkt einer Skizze (als
    /// Bezugspunkt in `inertia_x(S, …)`).
    Punkt,
    /// Ein Werkzeug (`sketch`), in den Klammern einer Ergebnisfunktion wie `area(…)`.
    Werkzeug,
}

/// Ein Vorschlag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vorschlag {
    /// Was er ist.
    pub art: Vorschlagsart,
    /// Der einzusetzende Text.
    pub text: String,
    /// Für eine Größe ihre Beschreibung.
    pub beschreibung: Option<String>,
    /// Für eine Größe ihre Einheit.
    pub einheit: Option<String>,
    /// Für ein Teil der Baustein, den es verwendet; für einen Anschluss mit Art (`port n:
    /// Pin`) die Art.
    pub baustein: Option<String>,
    /// Für Größen, Auswahlen, Kataloge und Teile: wo sie festgelegt sind (die Ebene der
    /// Datei oder ein Baustein, auch einer genutzten Datei).
    pub herkunft: Option<Sichtbereich>,
    /// So viele Zeichen vor dem angefangenen Wort ersetzt der Vorschlag mit (der Pfad samt
    /// Punkt): `Skizze.` wird zum Aufruf `top(Skizze, )`. 0: nur das Wort.
    pub davor: usize,
}

impl Vorschlag {
    fn wort(art: Vorschlagsart, text: &str) -> Self {
        Self {
            art,
            text: text.to_owned(),
            beschreibung: None,
            einheit: None,
            baustein: None,
            herkunft: None,
            davor: 0,
        }
    }
}

/// Die Vorschläge an einem Ort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vorschlaege {
    /// An was für einem Ort.
    pub ort: Vorschlagsort,
    /// Das angefangene Wort, das ein Vorschlag ersetzt (Länge 0 ohne angefangenes Wort).
    /// Bei einem Pfad nur das letzte Glied.
    pub ersetzt: Stelle,
    /// Alle am Ort gültigen Vorschläge in fester Reihenfolge.
    pub liste: Vec<Vorschlag>,
    /// In der offenen Klammer einer eingebauten Funktion: ihre Signatur mit dem Argument an
    /// der Marke. Die Vorschläge richten sich dann nach der Art dieses Arguments.
    pub signatur: Option<Signaturhilfe>,
}

/// Was in einer Zeile des Abschnitts `question` hinter ihrem Wort vorgeschlagen wird.
enum InFrage {
    /// Die Zeile ist wie im Modell zu behandeln (`quantity`, `block`, Tabellen).
    WieImModell,
    Nichts,
    Liste(Vorschlagsort, Vec<Vorschlag>),
}

/// Welche Namen einer Ebene ein Ort annimmt.
#[derive(Debug, Clone, Copy)]
struct Namen {
    auswahlen: bool,
    teile: bool,
    /// Hinter einem Pfad und in den Klammern eines Teils die Anschlüsse des Bausteins zuerst
    /// (Formeln und Übergaben): Von außen ist jede Größe erreichbar, Anschlüsse sind nur
    /// hervorgehoben.
    anschluesse: bool,
}

impl Namen {
    /// Jede Größe, auch hinter einem Pfad (Fragen, Punkte, Datenreihen).
    const fn jede(auswahlen: bool, teile: bool) -> Self {
        Self {
            auswahlen,
            teile,
            anschluesse: false,
        }
    }
}

/// Einheit und Beschreibung aus dem Rest einer `quantity`-Zeile, ohne sie ganz zu lesen.
fn einheit_und_beschreibung(rest: &str) -> (Option<&str>, Option<&str>) {
    let Some((_, nach)) = rest.split_once('[') else {
        return (None, None);
    };
    let Some((einheit, nach)) = nach.split_once(']') else {
        return (None, None);
    };
    let beschreibung = nach
        .split_once('"')
        .and_then(|(_, b)| b.split_once('"'))
        .map(|(b, _)| b);
    (Some(einheit.trim()), beschreibung)
}

/// Hinter `Auswahl is`: der Name der Auswahl.
fn nach_ist(text: &str) -> Option<&str> {
    let mut woerter = text.split_whitespace().rev();
    (woerter.next() == Some("is"))
        .then(|| woerter.next())
        .flatten()
}

/// `distance(S.A, S.B)` gehört zur Skizze: Abstand zweier ihrer Punkte.
fn abstand_von(art: Werkzeugart) -> &'static [&'static str] {
    match art {
        Werkzeugart::Skizze => &[crate::werkzeug::ABSTAND],
        #[cfg(test)]
        Werkzeugart::Probe => &[],
    }
}

/// Der Name der Funktion, in deren noch offener Klammer `davor` endet (`area(`,
/// `distance(S.A, `); `None` außerhalb jeder Klammer.
fn offene_funktion(davor: &str) -> Option<&str> {
    let mut tiefe = 0usize;
    for (i, z) in davor.char_indices().rev() {
        match z {
            ')' => tiefe += 1,
            '(' if tiefe > 0 => tiefe -= 1,
            '(' => {
                let vorher = davor.get(..i)?.trim_end();
                let anfang = vorher
                    .char_indices()
                    .rev()
                    .take_while(|(_, z)| ist_wortzeichen(*z))
                    .last()
                    .map_or(vorher.len(), |(i, _)| i);
                return vorher.get(anfang..).filter(|n| !n.is_empty());
            }
            _ => {}
        }
    }
    None
}

/// Die innerste offene Funktion vor der Marke mit ihren Argumenten bis dahin (das letzte
/// ist das, in dem die Marke steht): `inertia_x(S, P` gibt `("inertia_x", ["S", " P"])`.
fn offene_argumente(davor: &str) -> Option<(&str, Vec<&str>)> {
    let funktion = offene_funktion(davor)?;
    let mut tiefe = 0usize;
    let mut ende = davor.len();
    let mut argumente = Vec::new();
    for (i, z) in davor.char_indices().rev() {
        match z {
            ')' => tiefe += 1,
            '(' if tiefe > 0 => tiefe -= 1,
            '(' => {
                argumente.push(davor.get(i + 1..ende)?);
                argumente.reverse();
                return Some((funktion, argumente));
            }
            ',' if tiefe == 0 => {
                argumente.push(davor.get(i + 1..ende)?);
                ende = i;
            }
            _ => {}
        }
    }
    None
}

pub(crate) fn ist_wortzeichen(z: char) -> bool {
    z.is_alphanumeric() || z == '_' || ist_kombinierend(z)
}

impl Verzeichnis {
    /// Der Sichtbereich, in dem eine Zeile der gelesenen Datei steht: ein Baustein, wenn
    /// sie nach seiner Kopfzeile bis zu seinem `end` steht, sonst die Ebene der Datei.
    pub(crate) fn bereich_der_zeile(&self, zeile: usize) -> usize {
        self.bereiche
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, b)| b.datei == 0 && b.zeilen.0 < zeile && zeile <= b.zeilen.1)
            .map_or(0, |(i, _)| i)
    }

    /// Der Kopf (`variants`, `cases`, `steps`, `curve`), unter dem die Zeile stehen
    /// kann, mit seiner Zeile: Zwischen ihm und der Zeile stehen nur seine Zeilen.
    fn kopf_ueber(&self, zeile: usize) -> Option<(Reihenart, Zeile<'_>)> {
        let mut dazwischen: Vec<&str> = Vec::new();
        for nummer in (1..zeile).rev() {
            let z = Zeile::neu(nummer, self.zeile(nummer)?);
            if z.inhalt.is_empty() {
                continue;
            }
            if let Some(art) = Reihenart::von(z.wort) {
                // Ein Werkzeugabschnitt endet mit seinem `end`.
                let beendet = matches!(art, Reihenart::Werkzeug(_)) && dazwischen.contains(&"end");
                return (!beendet && dazwischen.iter().all(|w| art.nimmt(w))).then_some((art, z));
            }
            // Zeilen eines Werkzeugs dürfen mit Wörtern beginnen, die außen Elemente sind
            // (`point`).
            if kopfart(z.wort) != Elementart::Unbekannt
                && !crate::werkzeug::zeilenwoerter().any(|w| w == z.wort)
            {
                return None;
            }
            dazwischen.push(z.wort);
        }
        None
    }

    /// Ob die Zeile eine Folgezeile eines Blocks mit mehreren Zeilen ist: Die nächste Zeile
    /// darüber, die weniger weit eingerückt ist als `einzug` Zeichen, ist `block Name:`
    /// ohne Inhalt.
    fn ist_gruppenzeile(&self, zeile: usize, einzug: usize) -> bool {
        if einzug == 0 {
            return false;
        }
        for nummer in (1..zeile).rev() {
            let Some(roh) = self.zeile(nummer) else {
                return false;
            };
            let z = Zeile::neu(nummer, roh);
            if z.inhalt.is_empty() {
                continue;
            }
            if roh.chars().take_while(|c| c.is_whitespace()).count() >= einzug {
                continue;
            }
            return z.wort == "block"
                && z.rest
                    .split_once(':')
                    .is_some_and(|(n, r)| !n.trim().is_empty() && r.trim().is_empty());
        }
        false
    }

    /// Ob die Größe des Eintrags ein Anschluss ist (`port` am Anfang ihrer Zeile).
    fn ist_anschluss(&self, eintrag: &Eintrag) -> bool {
        self.zeile_des_eintrags(eintrag)
            .is_some_and(|z| z.wort == "port")
    }

    fn groessenvorschlag(&self, eintrag: &Eintrag) -> Vorschlag {
        // `port n: Pin de "…"`: statt einer Einheit die Art, hinter ihr die Beschreibung.
        if let Some(hinter) = self.hinter_anschlussart(eintrag) {
            let (art, rest) = erstes_wort(hinter);
            let beschreibung = rest
                .split_once('"')
                .and_then(|(_, b)| b.split_once('"'))
                .map(|(b, _)| b.to_owned());
            return Vorschlag {
                beschreibung,
                baustein: Some(art.to_owned()),
                ..Vorschlag::wort(Vorschlagsart::Groesse, &eintrag.name)
            };
        }
        let zeile = if eintrag.stelle.datei == Datei::HAUPT {
            self.zeile(eintrag.stelle.zeile)
        } else {
            None
        };
        let (einheit, beschreibung) = match zeile {
            Some(zeile) => {
                let (e, b) = einheit_und_beschreibung(ohne_kommentar(zeile));
                (e.map(str::to_owned), b.map(str::to_owned))
            }
            // Genutzte Dateien sind klein: die Zeile ganz lesen.
            None => self.groesse(eintrag).map_or((None, None), |g| {
                (
                    Some(g.einheit().to_owned()),
                    g.beschreibung().map(str::to_owned),
                )
            }),
        };
        Vorschlag {
            beschreibung,
            einheit,
            ..Vorschlag::wort(Vorschlagsart::Groesse, &eintrag.name)
        }
    }

    /// Die Namen des Sichtbereichs, in den `pfad` (die Glieder vor dem letzten Punkt) von
    /// `range` aus führt: Größen und Auswahlen in der Reihenfolge des Texts, dann Teile.
    fn namen(
        &self,
        bereich: usize,
        pfad: Option<&str>,
        was: Namen,
        ohne: &[&str],
    ) -> Vec<Vorschlag> {
        let bereich = match pfad {
            None => Some(bereich),
            Some(pfad) => {
                let glieder = self.glieder(bereich, pfad);
                let ganz = glieder.len() == pfad.split('.').count();
                glieder
                    .last()
                    .filter(|_| ganz && was.teile)
                    .and_then(|(_, e)| self.eintraege.get(*e))
                    .and_then(|e| self.bereich_hinter(e))
            }
        };
        let Some(b) = bereich.and_then(|b| self.bereiche.get(b)) else {
            return Vec::new();
        };
        // In einer Anschlussart sind alle Glieder erreichbar (`r.n.v`, `r.n.i`).
        let art = bereich.is_some_and(|b| self.ist_anschlussart(b));
        let ohne: Vec<_> = ohne.iter().map(|n| gefaltet(n)).collect();
        let eintraege = || {
            b.folge
                .iter()
                .filter_map(|e| self.eintraege.get(*e))
                .filter(|e| !ohne.iter().any(|o| *o == gefaltet(&e.name)))
        };
        let herkunft = Some(b.sicht.clone());
        // Hinter einem Pfad oder in den Klammern eines Teils (innen) die Anschlüsse zuerst.
        let anschluesse_zuerst = was.anschluesse && !art && (pfad.is_some() || !was.teile);
        let mut liste = Vec::with_capacity(b.folge.len());
        if anschluesse_zuerst {
            let anschluesse =
                eintraege().filter(|e| matches!(e.info, Info::Groesse) && self.ist_anschluss(e));
            for e in anschluesse {
                liste.push(Vorschlag {
                    herkunft: herkunft.clone(),
                    ..self.groessenvorschlag(e)
                });
            }
        }
        for e in eintraege() {
            match &e.info {
                Info::Groesse if anschluesse_zuerst && self.ist_anschluss(e) => {}
                Info::Groesse => liste.push(Vorschlag {
                    herkunft: herkunft.clone(),
                    ..self.groessenvorschlag(e)
                }),
                Info::Auswahl { katalog, .. } if was.auswahlen => {
                    let art = if *katalog {
                        Vorschlagsart::Katalog
                    } else {
                        Vorschlagsart::Auswahl
                    };
                    liste.push(Vorschlag {
                        herkunft: herkunft.clone(),
                        ..Vorschlag::wort(art, &e.name)
                    });
                }
                _ => {}
            }
        }
        if was.teile {
            for e in eintraege() {
                if let Info::Teil { geschrieben, .. } = &e.info {
                    liste.push(Vorschlag {
                        baustein: Some(geschrieben.clone()),
                        herkunft: herkunft.clone(),
                        ..Vorschlag::wort(Vorschlagsart::Teil, &e.name)
                    });
                }
            }
        }
        liste
    }

    /// Die Werte der Auswahl, auf die `name` im Sichtbereich zeigt.
    fn werte(&self, bereich: usize, name: &str) -> Vec<Vorschlag> {
        let glieder = self.glieder(bereich, name);
        if glieder.len() != name.split('.').count() {
            return Vec::new();
        }
        let Some(Eintrag {
            info: Info::Auswahl { werte, .. },
            ..
        }) = glieder.last().and_then(|(_, e)| self.eintraege.get(*e))
        else {
            return Vec::new();
        };
        werte
            .iter()
            .filter_map(|w| self.eintraege.get(*w))
            // Gleich so, wie der Name im Text steht: `"6204"`, `S235`.
            .map(|w| Vorschlag::wort(Vorschlagsart::Wert, &geschrieben(&w.name)))
            .collect()
    }

    fn funktionen() -> impl Iterator<Item = Vorschlag> {
        FUNKTIONEN
            .iter()
            .map(|f| Vorschlag::wort(Vorschlagsart::Funktion, f))
            .chain(
                KONSTANTEN
                    .first()
                    .map(|k| Vorschlag::wort(Vorschlagsart::Konstante, k)),
            )
    }

    /// Die Größen des Sichtbereichs, die Verläufe sind (`quantity w(x)`, `true`) oder
    /// Laufgrößen (`domain x`, `false`), in der Reihenfolge des Texts.
    fn laufende(&self, bereich: usize, verlauf: bool) -> Vec<Vorschlag> {
        let Some(b) = self.bereiche.get(bereich) else {
            return Vec::new();
        };
        b.folge
            .iter()
            .filter_map(|e| self.eintraege.get(*e))
            .filter(|e| matches!(e.info, Info::Groesse))
            .filter(|e| {
                self.zeile_des_eintrags(e).is_some_and(|z| {
                    if verlauf {
                        matches!(z.wort, "quantity" | "port") && erstes_wort(z.rest).0.contains('(')
                    } else {
                        z.wort == "domain"
                    }
                })
            })
            .map(|e| Vorschlag {
                herkunft: Some(b.sicht.clone()),
                ..self.groessenvorschlag(e)
            })
            .collect()
    }

    /// Die Vorschläge einer Formel, geordnet nach der Art des Arguments an der Marke: in
    /// einem Verlauf nur die Verläufe (gibt es keine, alles), in einer Ordnung nichts, an
    /// einer Stelle die Laufgrößen zuerst; kann das Argument ein Verlauf oder etwas anderes
    /// sein (`max(…)`), die Verläufe zuerst.
    fn nach_argument(
        &self,
        bereich: usize,
        arten: &[Argumentart],
        alle: Vec<Vorschlag>,
    ) -> Vec<Vorschlag> {
        let vorn = |vorn: Vec<Vorschlag>| {
            let mut liste = vorn;
            for v in &alle {
                if !liste.iter().any(|x| x.text == v.text) {
                    liste.push(v.clone());
                }
            }
            liste
        };
        match arten {
            [Argumentart::Ordnung] => Vec::new(),
            [Argumentart::Verlauf] => {
                let verlaeufe = self.laufende(bereich, true);
                if verlaeufe.is_empty() {
                    alle
                } else {
                    verlaeufe
                }
            }
            _ if arten
                .iter()
                .any(|a| matches!(a, Argumentart::Verlauf | Argumentart::Bedingung)) =>
            {
                vorn(self.laufende(bereich, true))
            }
            _ if arten.contains(&Argumentart::Stelle) => vorn(self.laufende(bereich, false)),
            _ => alle,
        }
    }

    /// Die Werkzeuge des Sichtbereichs mit ihrer Art, in der Reihenfolge des Texts.
    fn werkzeuge(&self, bereich: usize) -> Vec<(&Eintrag, Werkzeugart)> {
        let Some(b) = self.bereiche.get(bereich) else {
            return Vec::new();
        };
        b.folge
            .iter()
            .filter_map(|e| self.eintraege.get(*e))
            .filter_map(|e| match e.info {
                Info::Werkzeug(art) => Some((e, art)),
                _ => None,
            })
            .collect()
    }

    /// Die Ergebnisfunktionen (`area`, `inertia_x`, `distance`) der Werkzeugarten, die im
    /// Sichtbereich vorkommen: Ohne Skizze wäre `area` nur Rauschen in der Liste.
    fn ergebnisfunktionen(&self, bereich: usize) -> Vec<Vorschlag> {
        let mut arten: Vec<Werkzeugart> = Vec::new();
        for (_, art) in self.werkzeuge(bereich) {
            if !arten.contains(&art) {
                arten.push(art);
            }
        }
        let mut namen: Vec<&str> = Vec::new();
        for &art in &arten {
            for f in art.ergebnisse().iter().chain(abstand_von(art)).copied() {
                if !namen.contains(&f) {
                    namen.push(f);
                }
            }
        }
        if arten.contains(&Werkzeugart::Skizze) {
            namen.extend(
                crate::werkzeug::abtasten::Abtastart::ALLE
                    .map(crate::werkzeug::abtasten::Abtastart::name),
            );
        }
        namen
            .into_iter()
            .map(|f| Vorschlag::wort(Vorschlagsart::Funktion, f))
            .collect()
    }

    /// In den Klammern der Ergebnisfunktion `funktion`: die Werkzeuge des Sichtbereichs,
    /// die sie liefern; `None`, wenn `funktion` keine Ergebnisfunktion ist.
    fn werkzeuge_fuer(&self, bereich: usize, funktion: &str) -> Option<Vec<Vorschlag>> {
        if !crate::werkzeug::ist_ergebnisfunktion(funktion) {
            return None;
        }
        let herkunft = self.bereiche.get(bereich).map(|b| b.sicht.clone());
        Some(
            self.werkzeuge(bereich)
                .into_iter()
                .filter(|(_, art)| {
                    art.ergebnisse().contains(&funktion)
                        || abstand_von(*art).contains(&funktion)
                        || (*art == Werkzeugart::Skizze
                            && crate::werkzeug::abtasten::Abtastart::aus_name(funktion).is_some())
                })
                .map(|(e, _)| Vorschlag {
                    herkunft: herkunft.clone(),
                    ..Vorschlag::wort(Vorschlagsart::Werkzeug, &e.name)
                })
                .collect(),
        )
    }

    /// Im zweiten Argument einer Ergebnisfunktion mit Lagebezug (`inertia_x(S, …)`): die
    /// Punkte der Skizze `S`, wie sie in ihren `point`-Zeilen stehen. `None` außerhalb.
    fn bezugspunkte(&self, bereich: usize, davor: &str) -> Option<Vec<Vorschlag>> {
        let (funktion, argumente) = offene_argumente(davor)?;
        let abtast =
            crate::werkzeug::abtasten::Abtastart::aus_name(funktion).filter(|a| a.hat_stelle());
        let werkzeug = match argumente.as_slice() {
            [werkzeug, _] if crate::werkzeug::MIT_BEZUGSPUNKT.contains(&funktion) => werkzeug,
            [werkzeug, _] if funktion == "ray" => werkzeug,
            [werkzeug, _, _]
                if abtast.is_some_and(|a| a != crate::werkzeug::abtasten::Abtastart::Ray) =>
            {
                werkzeug
            }
            _ => return None,
        };
        self.punkte_der_skizze(bereich, werkzeug)
    }

    /// Die Punkte der Skizze `name`, wie sie in ihren `point`-Zeilen stehen; `None`, wenn es
    /// im Sichtbereich keine Skizze dieses Namens gibt.
    fn punkte_der_skizze(&self, bereich: usize, name: &str) -> Option<Vec<Vorschlag>> {
        let gesucht = gefaltet(name.trim());
        let (eintrag, _) = self
            .werkzeuge(bereich)
            .into_iter()
            .find(|(e, _)| gefaltet(&e.name) == gesucht)?;
        let mut punkte = Vec::new();
        if eintrag.stelle.datei == Datei::HAUPT {
            for nummer in eintrag.stelle.zeile + 1..=self.anzahl_zeilen() {
                let zeile = self.zeile(nummer).map(ohne_kommentar).unwrap_or_default();
                let (wort, rest) = erstes_wort(zeile.trim());
                match wort {
                    "end" => break,
                    "point" => {
                        if let Some(name) = rest.split_whitespace().next() {
                            punkte.push(Vorschlag::wort(Vorschlagsart::Punkt, name));
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(punkte)
    }

    /// Hinter `Skizze.` die Punkte der Skizze und die Funktionen, die sie nehmen (angenommen
    /// als Aufruf `f(Skizze, …)`); hinter `Skizze.P.` die Koordinaten `x` und `y`. `None`,
    /// wenn `pfad` nicht in eine Skizze führt.
    fn skizzenglieder(&self, bereich: usize, pfad: &str) -> Option<Vec<Vorschlag>> {
        let glieder: Vec<&str> = pfad.split('.').collect();
        let punkte = self.punkte_der_skizze(bereich, glieder.first()?)?;
        match glieder.as_slice() {
            [skizze] => {
                let mut liste = punkte;
                let davor = skizze.chars().count() + 1;
                for f in Self::skizzenfunktionen() {
                    let zwei = Signaturhilfe::neu(f, 0)
                        .and_then(|h| h.formen.first().map(|f| f.argumente.len()))
                        .is_some_and(|n| n > 1);
                    let text = format!("{f}({skizze}{})", if zwei { ", " } else { "" });
                    let mut v = Vorschlag::wort(Vorschlagsart::Funktion, f);
                    v.text = text;
                    v.davor = davor;
                    liste.push(v);
                }
                Some(liste)
            }
            [_, punkt] => {
                let da = punkte
                    .iter()
                    .any(|p| gefaltet(&p.text) == gefaltet(punkt.trim()));
                da.then(|| {
                    [
                        ("x", "x-Koordinate", "x coordinate"),
                        ("y", "y-Koordinate", "y coordinate"),
                    ]
                    .into_iter()
                    .map(|(n, de, en)| Vorschlag {
                        beschreibung: Some(t!(de, en).to_owned()),
                        ..Vorschlag::wort(Vorschlagsart::Groesse, n)
                    })
                    .collect()
                })
            }
            _ => None,
        }
    }

    /// Die Funktionen, die eine Skizze als erstes Argument nehmen.
    fn skizzenfunktionen() -> Vec<&'static str> {
        let mut namen: Vec<&str> = Vec::new();
        for f in Werkzeugart::Skizze
            .ergebnisse()
            .iter()
            .chain(abstand_von(Werkzeugart::Skizze))
            .copied()
            .chain(
                crate::werkzeug::abtasten::Abtastart::ALLE
                    .map(crate::werkzeug::abtasten::Abtastart::name),
            )
        {
            if !namen.contains(&f) {
                namen.push(f);
            }
        }
        namen
    }

    /// Die Einheiten aller Größen, die häufigste zuerst, bei Gleichstand die frühere.
    fn einheiten(&self) -> Vec<Vorschlag> {
        let mut zahl: HashMap<String, (usize, usize)> = HashMap::new();
        for (i, e) in self.eintraege.iter().enumerate() {
            if !matches!(e.info, Info::Groesse) {
                continue;
            }
            let einheit = if e.stelle.datei == Datei::HAUPT {
                self.zeile(e.stelle.zeile)
                    .and_then(|z| einheit_und_beschreibung(ohne_kommentar(z)).0)
                    .map(str::to_owned)
            } else {
                self.groesse(e).map(|g| g.einheit().to_owned())
            };
            if let Some(einheit) = einheit.filter(|e| !e.is_empty()) {
                zahl.entry(einheit).or_insert((0, i)).0 += 1;
            }
        }
        let mut einheiten: Vec<_> = zahl.into_iter().collect();
        einheiten.sort_by(|(_, (za, ia)), (_, (zb, ib))| zb.cmp(za).then(ia.cmp(ib)));
        einheiten
            .into_iter()
            .map(|(e, _)| Vorschlag::wort(Vorschlagsart::Einheit, &e))
            .collect()
    }

    /// Die Schlüsselwörter, mit denen eine Zeile an dieser Stelle beginnen kann.
    fn zeilenanfaenge(bereich: usize, kopf: Option<Reihenart>) -> Vec<Vorschlag> {
        if let Some(Reihenart::Werkzeug(art)) = kopf {
            return art
                .zeilenwoerter()
                .iter()
                .chain(&["end"])
                .map(|w| Vorschlag::wort(Vorschlagsart::Zeilenanfang, w))
                .collect();
        }
        let reihen: &[&str] = match kopf {
            Some(Reihenart::Faelle) => &["if", "else"],
            Some(Reihenart::Stufen) => &["per", "upto", "else"],
            Some(
                Reihenart::Katalog
                | Reihenart::Kennlinie
                | Reihenart::Block
                | Reihenart::Symbol
                | Reihenart::Frage
                | Reihenart::Gruppe
                | Reihenart::Werkzeug(_),
            )
            | None => &[],
        };
        let mut woerter: Vec<&str> = reihen
            .iter()
            .chain(ZEILENANFAENGE.iter().filter(|w| {
                if bereich == 0 {
                    !matches!(**w, "end" | "port" | crate::anschlussart::FLOW)
                } else {
                    !VERBOTEN_IM_BAUSTEIN.contains(w)
                        && **w != FRAGE
                        && **w != crate::anschlussart::FLOW
                }
            }))
            .copied()
            .collect();
        // Die Werkzeuge vor `end`.
        let ende = woerter
            .iter()
            .position(|w| *w == "end")
            .unwrap_or(woerter.len());
        let nach: Vec<&str> = woerter.split_off(ende);
        woerter.extend(crate::werkzeug::woerter());
        woerter.extend(nach);
        woerter
            .into_iter()
            .map(|w| Vorschlag::wort(Vorschlagsart::Zeilenanfang, w))
            .collect()
    }

    /// Die Vorschläge in einer Zeile des Abschnitts `question` hinter ihrem Wort. `rest` ist
    /// die Zeile nach dem Wort bis zum angefangenen Wort.
    fn in_frage(
        &self,
        wort: Fragewort,
        rest: &str,
        pfad: Option<&str>,
        abschnitt: (usize, usize),
        hier: usize,
    ) -> InFrage {
        let aus = |v: Option<(Vorschlagsort, Vec<Vorschlag>)>| match v {
            Some((ort, liste)) => InFrage::Liste(ort, liste),
            None => InFrage::Nichts,
        };
        let groessen = Namen::jede(false, true);
        // Das Glied der Liste, in dem die Marke steht, und die Glieder davor.
        let (liste, eintrag) = match rest.rsplit_once(',') {
            Some((davor, eintrag)) => (davor, eintrag),
            None => ("", rest),
        };
        let genannt: Vec<&str> = glieder(liste)
            .into_iter()
            .map(|g| erstes_wort(g.split_once('=').map_or(g, |(n, _)| n).trim()).0)
            .collect();
        let frei = eintrag.trim().is_empty();
        let ohne_pfad = pfad.is_none();
        aus(match wort {
            Fragewort::Block | Fragewort::Faelle | Fragewort::Stufen | Fragewort::Kennlinie => {
                return InFrage::WieImModell;
            }
            Fragewort::Bekannt => match eintrag.split_once('=') {
                // `known Tabelle = ` bietet die Zeilen der Tabelle an.
                Some((auswahl, gewaehlt)) => {
                    let werte = self.werte(0, auswahl.trim());
                    (gewaehlt.trim().is_empty() && ohne_pfad && !werte.is_empty())
                        .then_some((Vorschlagsort::Werte, werte))
                }
                None => frei.then(|| {
                    (
                        Vorschlagsort::Groessen,
                        self.namen(0, pfad, Namen::jede(true, true), &genannt),
                    )
                }),
            },
            Fragewort::Spanne
            | Fragewort::Bereich
            | Fragewort::Streuung
            | Fragewort::Konstant
            | Fragewort::Gesucht
            | Fragewort::Optimiere => frei.then(|| {
                (
                    Vorschlagsort::Groessen,
                    self.namen(0, pfad, groessen, &genannt),
                )
            }),
            Fragewort::Auslegungsfall => {
                // `auslegungsfall Name: Größe = Wert, …`
                rest.split_once(':')
                    .filter(|(_, werte)| {
                        werte.rsplit(',').next().unwrap_or(werte).trim().is_empty()
                    })
                    .map(|_| (Vorschlagsort::Groessen, self.namen(0, pfad, groessen, &[])))
            }
            Fragewort::Nachweise => Some({
                let genannt: Vec<_> = glieder(liste).into_iter().map(gefaltet).collect();
                let nachweise = self.nachweise_der_ebene();
                let mut liste: Vec<Vorschlag> = nachweise
                    .iter()
                    .map(String::as_str)
                    .chain(self.eigene_nachweise_der_frage(abschnitt, hier))
                    .filter(|n| !genannt.iter().any(|g| *g == gefaltet(n)))
                    .map(|n| Vorschlag::wort(Vorschlagsart::Block, n))
                    .collect();
                liste.dedup();
                (Vorschlagsort::Nachweise, liste)
            }),
            Fragewort::Start => Some({
                let mut punkte: Vec<&Eintrag> = self
                    .punkte
                    .values()
                    .filter_map(|e| self.eintraege.get(*e))
                    .collect();
                punkte.sort_by_key(|e| (e.stelle.zeile, e.stelle.spalte));
                (
                    Vorschlagsort::Punkte,
                    punkte
                        .into_iter()
                        .map(|e| Vorschlag::wort(Vorschlagsart::Punkt, &e.name))
                        .collect(),
                )
            }),
            Fragewort::Ziel => {
                let woerter = rest.split_whitespace().count();
                match woerter {
                    0 => Some((Vorschlagsort::Groessen, self.namen(0, pfad, groessen, &[]))),
                    1 if ohne_pfad => Some((
                        Vorschlagsort::Richtung,
                        [Zielrichtung::Kleinstes, Zielrichtung::Groesstes]
                            .into_iter()
                            .map(|r| Vorschlag::wort(Vorschlagsart::Wort, richtungswort(r)))
                            .collect(),
                    )),
                    _ => None,
                }
            }
        })
    }

    /// Die Nachweise des Modells, wie eine Frage sie nennt: erst die der Ebene in der
    /// Reihenfolge des Texts, dann die der Teile als `teil.Name`, nahe vor fern, höchstens
    /// [`TIEFE_NACHWEISE`] Teile tief und höchstens [`GRENZE_NACHWEISE`] Einträge.
    fn nachweise_der_ebene(&self) -> Vec<String> {
        let mut liste = Vec::new();
        let mut reihe = vec![(0_usize, String::new())];
        for _ in 0..=TIEFE_NACHWEISE {
            let mut naechste = Vec::new();
            for (bereich, vor) in reihe {
                let Some(b) = self.bereiche.get(bereich) else {
                    continue;
                };
                let mut eigene: Vec<&Eintrag> = b
                    .bloecke
                    .values()
                    .filter_map(|e| self.eintraege.get(*e))
                    .filter(|e| {
                        matches!(
                            e.info,
                            Info::Block { nachweis: true } | Info::Zeile { nachweis: true, .. }
                        )
                    })
                    .collect();
                // Eine Gruppe mit Nachweisen vor ihren Zeilen: Der Kopf steht zuerst.
                eigene.sort_by_key(|e| (e.stelle.zeile, e.stelle.spalte));
                for eintrag in eigene {
                    if liste.len() >= GRENZE_NACHWEISE {
                        return liste;
                    }
                    let name = match eintrag.info {
                        Info::Zeile { gruppe, .. } => format!(
                            "{}: {}",
                            self.eintraege.get(gruppe).map_or("", |g| g.name.as_str()),
                            eintrag.name
                        ),
                        _ => eintrag.name.clone(),
                    };
                    liste.push(format!("{vor}{name}"));
                }
                for eintrag in b.folge.iter().filter_map(|e| self.eintraege.get(*e)) {
                    if naechste.len() < GRENZE_NACHWEISE
                        && let Info::Teil { baustein, .. } = &eintrag.info
                        && let Some(innen) = self.bereich_des_bausteins(bereich, baustein)
                    {
                        naechste.push((innen, format!("{vor}{}.", eintrag.name)));
                    }
                }
            }
            reihe = naechste;
        }
        liste
    }

    /// Die Namen der eigenen Nachweise (`block` mit `<=`, `>=`) einer Frage, in der
    /// Reihenfolge des Texts; die Zeile `hier` zählt nicht mit.
    fn eigene_nachweise_der_frage(&self, abschnitt: (usize, usize), hier: usize) -> Vec<&str> {
        (abschnitt.0 + 1..=abschnitt.1.min(self.anzahl_zeilen()))
            .filter(|nummer| *nummer != hier)
            .filter_map(|nummer| {
                let z = Zeile::neu(nummer, self.zeile(nummer)?);
                if Fragewort::von(z.wort) != Some(Fragewort::Block) {
                    return None;
                }
                let (name, nach) = z.rest.split_once(':')?;
                (nach.contains("<=") || nach.contains(">=")).then_some(name.trim())
            })
            .filter(|n| !n.is_empty())
            .collect()
    }

    /// Ob der Ort in einem Block `{ … }` am Ende einer Kopfzeile liegt, genau eine Ebene
    /// tief; gibt den Teil der Zeile vor dem Ort seit dem letzten `{` oder `;`. `vor` ist
    /// die Zeile `nummer` bis zum Ort.
    fn im_anhang(&self, nummer: usize, vor: &str) -> Option<String> {
        use crate::metadaten::{anhangsanfang, tiefe_nach};
        let mut tiefe = 0_usize;
        let mut kopf = None;
        // Zurück zur Kopfzeile des Anhangs, nicht über eine Leerzeile.
        for l in (nummer.saturating_sub(100).max(1)..=nummer).rev() {
            let text = if l == nummer { vor } else { self.zeile(l)? };
            if l != nummer && text.trim().is_empty() {
                return None;
            }
            if anhangsanfang(ohne_kommentar(text)).is_some() {
                kopf = Some(l);
                break;
            }
        }
        let kopf = kopf?;
        for l in kopf..=nummer {
            let text = if l == nummer { vor } else { self.zeile(l)? };
            let inhalt = ohne_kommentar(text);
            let ab = if l == kopf {
                anhangsanfang(inhalt).unwrap_or(0)
            } else {
                0
            };
            tiefe = tiefe_nach(inhalt.get(ab..).unwrap_or_default(), tiefe);
        }
        if tiefe != 1 {
            return None;
        }
        // Der Teil seit dem letzten `{` oder `;` außerhalb von Anführungszeichen.
        let mut in_text = false;
        let mut start = 0;
        for (i, z) in vor.char_indices() {
            match z {
                '"' => in_text = !in_text,
                '{' | ';' if !in_text => start = i + 1,
                _ => {}
            }
        }
        // Ohne `{` in dieser Zeile gilt nur eine Fortsetzungszeile.
        if kopf == nummer && !vor.contains('{') {
            return None;
        }
        Some(vor.get(start..).unwrap_or_default().to_owned())
    }

    /// Die Vorschläge an einem Ort der gelesenen Datei, siehe [`crate::vorschlag`].
    /// `quelle` nennt die Dateien für `import`.
    #[must_use]
    #[expect(clippy::too_many_lines, reason = "ein Zweig je Art von Zeile")]
    pub fn vorschlaege(&self, ort: Textort, quelle: &dyn Quelle) -> Vorschlaege {
        let stelle = |spalte: usize, laenge: usize| Stelle {
            datei: Datei::HAUPT,
            zeile: ort.zeile,
            spalte,
            laenge,
        };
        let nichts = Vorschlaege {
            ort: Vorschlagsort::Nichts,
            ersetzt: stelle(ort.spalte, 0),
            liste: Vec::new(),
            signatur: None,
        };
        let Some(zeile) = self.zeile(ort.zeile) else {
            return nichts;
        };
        let Some(marke) = ort.spalte.checked_sub(1) else {
            return nichts;
        };
        let byte = zeile
            .char_indices()
            .nth(marke)
            .map_or(zeile.len(), |(i, _)| i);
        let vor = zeile.get(..byte).unwrap_or(zeile);
        if ohne_kommentar(vor).len() != vor.len() {
            return nichts;
        }
        let in_text = vor.matches('"').count() % 2 == 1;
        if let Some(segment) = self.im_anhang(ort.zeile, vor) {
            let anfang_glied = vor
                .char_indices()
                .rev()
                .take_while(|(_, z)| ist_wortzeichen(*z))
                .last()
                .map_or(vor.len(), |(i, _)| i);
            let laenge = vor.get(anfang_glied..).map_or(0, |g| g.chars().count());
            let ersetzt = stelle(ort.spalte - laenge, laenge);
            if in_text {
                return nichts;
            }
            let (ort_art, liste) = match segment.split_once(':') {
                Some((schluessel, _)) => (
                    Vorschlagsort::MetadatenWerte,
                    crate::metadaten::BEKANNTE
                        .iter()
                        .find(|(k, _)| *k == schluessel.trim())
                        .map(|(_, werte)| *werte)
                        .unwrap_or_default()
                        .iter()
                        .map(|w| Vorschlag::wort(Vorschlagsart::Wort, w))
                        .collect(),
                ),
                None => (
                    Vorschlagsort::MetadatenSchluessel,
                    crate::metadaten::BEKANNTE
                        .iter()
                        .map(|(k, _)| Vorschlag::wort(Vorschlagsart::Wort, k))
                        .collect(),
                ),
            };
            return Vorschlaege {
                ort: ort_art,
                ersetzt,
                liste,
                signatur: None,
            };
        }
        // Das angefangene Wort: bei einem Pfad die Glieder davor und das letzte Glied.
        let anfang = vor
            .char_indices()
            .rev()
            .take_while(|(_, z)| ist_wortzeichen(*z) || *z == '.')
            .last()
            .map_or(vor.len(), |(i, _)| i);
        let (davor, angefangen) = vor.split_at(anfang);
        let (pfad, glied) = match angefangen.rsplit_once('.') {
            Some((pfad, glied)) => (Some(pfad), glied),
            None => (None, angefangen),
        };
        let glied_zeichen = glied.chars().count();
        let ersetzt = stelle(ort.spalte - glied_zeichen, glied_zeichen);
        let fertig = |ort, liste| Vorschlaege {
            ort,
            ersetzt,
            liste,
            signatur: None,
        };
        let bereich = self.bereich_der_zeile(ort.zeile);
        if let Some(&(bereich, _, _)) = self
            .symbole
            .iter()
            .find(|(_, kopf, letzte)| *kopf < ort.zeile && ort.zeile <= *letzte)
        {
            if in_text {
                let bis_hier = davor.trim_end();
                if !bis_hier.ends_with('{') || bis_hier.ends_with("{{") {
                    return nichts;
                }
                let mut liste = Vec::new();
                if pfad.is_none() {
                    liste.extend(
                        ["name", "component"]
                            .iter()
                            .map(|w| Vorschlag::wort(Vorschlagsart::Wort, w)),
                    );
                }
                liste.extend(self.namen(
                    bereich,
                    pfad,
                    Namen {
                        auswahlen: false,
                        teile: true,
                        anschluesse: false,
                    },
                    &[],
                ));
                return fertig(Vorschlagsort::Platzhalter, liste);
            }
            if pfad.is_some() {
                return nichts;
            }
            if davor.trim().is_empty() {
                return fertig(
                    Vorschlagsort::Zeilenanfang,
                    FORMEN
                        .iter()
                        .map(|w| Vorschlag::wort(Vorschlagsart::Zeilenanfang, w))
                        .collect(),
                );
            }
            return nichts;
        }
        let in_frage = self
            .fragenabschnitte
            .iter()
            .find(|(kopf, letzte)| *kopf < ort.zeile && ort.zeile <= *letzte)
            .copied();
        let kopf = self
            .kopf_ueber(ort.zeile)
            .filter(|(art, _)| *art != Reihenart::Frage);
        if let Some(abschnitt) = in_frage {
            if davor.trim().is_empty() {
                if pfad.is_some() || in_text {
                    return nichts;
                }
                // Unter einem Fallblock oder einer Stufentabelle auch deren Zeilen.
                let reihen: &[&str] = match kopf {
                    Some((Reihenart::Faelle, _)) => &["if", "else"],
                    Some((Reihenart::Stufen, _)) => &["per", "upto", "else"],
                    _ => &[],
                };
                return fertig(
                    Vorschlagsort::Zeilenanfang,
                    reihen
                        .iter()
                        .copied()
                        .chain(Fragewort::ALLE.iter().map(|w| w.wort()))
                        .chain(std::iter::once("end"))
                        .map(|w| Vorschlag::wort(Vorschlagsart::Zeilenanfang, w))
                        .collect(),
                );
            }
            let (wort, rest) = erstes_wort(davor);
            if let Some(wort) = Fragewort::von(wort)
                && let Some(v) = match self.in_frage(wort, rest, pfad, abschnitt, ort.zeile) {
                    InFrage::WieImModell => None,
                    InFrage::Nichts => Some(None),
                    InFrage::Liste(ort, liste) => Some(Some((ort, liste))),
                }
            {
                if in_text {
                    return nichts;
                }
                return match v {
                    // Namen von Nachweisen und Punkten dürfen Leerzeichen tragen: Ersetzt
                    // wird das ganze Glied der Liste.
                    Some((art @ (Vorschlagsort::Nachweise | Vorschlagsort::Punkte), liste)) => {
                        let glied = vor
                            .get(vor.len() - rest.len() - angefangen.len()..)
                            .unwrap_or_default();
                        let glied = glied.rsplit(',').next().unwrap_or(glied).trim_start();
                        let zeichen = glied.chars().count();
                        Vorschlaege {
                            ort: art,
                            ersetzt: stelle(ort.spalte - zeichen, zeichen),
                            liste,
                            signatur: None,
                        }
                    }
                    Some((ort, liste)) => fertig(ort, liste),
                    None => nichts,
                };
            }
        }
        // Die Zeile eines Blocks mit mehreren Zeilen: `Name: Inhalt` oder nur der Inhalt.
        let gruppenzeile = self.ist_gruppenzeile(
            ort.zeile,
            vor.chars().take_while(|c| c.is_whitespace()).count(),
        );
        if davor.trim().is_empty() && !gruppenzeile {
            if pfad.is_some() || in_text {
                return nichts;
            }
            return fertig(
                Vorschlagsort::Zeilenanfang,
                Self::zeilenanfaenge(bereich, kopf.map(|(art, _)| art)),
            );
        }
        let (wort, rest) = erstes_wort(davor);
        let alles = Namen {
            auswahlen: true,
            teile: true,
            anschluesse: true,
        };
        let groessen = Namen {
            auswahlen: false,
            teile: true,
            anschluesse: true,
        };
        // In der offenen Klammer einer eingebauten Funktion: ihre Signatur, und ob das
        // Argument an der Marke vor dem angefangenen Wort noch leer ist.
        let klammer = offene_argumente(davor).and_then(|(f, argumente)| {
            let leer = argumente.last().is_none_or(|a| a.trim().is_empty());
            Some((
                Signaturhilfe::neu(f, argumente.len().checked_sub(1)?)?,
                leer,
            ))
        });
        let formel = |ort: Vorschlagsort| {
            let signatur = klammer.as_ref().map(|(h, _)| h.clone());
            let mit = |liste| Vorschlaege {
                signatur: signatur.clone(),
                ..fertig(ort, liste)
            };
            // Im zweiten Argument von `inertia_x(S, …)`: die Punkte der Skizze.
            if pfad.is_none()
                && let Some(liste) = self.bezugspunkte(bereich, davor)
            {
                return mit(liste);
            }
            // Hinter `Skizze.`: ihre Punkte und Funktionen, hinter `Skizze.P.` x und y.
            if let Some(liste) = pfad.and_then(|p| self.skizzenglieder(bereich, p)) {
                return mit(liste);
            }
            // In `area(…)`, `distance(…)`: die Werkzeuge, die die Funktion liefern.
            if pfad.is_none()
                && let Some(liste) =
                    offene_funktion(davor).and_then(|f| self.werkzeuge_fuer(bereich, f))
            {
                return mit(liste);
            }
            let mut liste = self.namen(bereich, pfad, groessen, &[]);
            if pfad.is_none() {
                liste.extend(Self::funktionen());
                liste.extend(self.ergebnisfunktionen(bereich));
                // Am Anfang eines Arguments: was zu seiner Art passt, zuerst oder allein.
                if let Some((h, true)) = &klammer {
                    liste = self.nach_argument(bereich, &h.arten(), liste);
                }
            }
            mit(liste)
        };
        if gruppenzeile && !in_text {
            let nach = crate::zeilenname::teile_einmal(davor, ':').map_or(davor, |(_, n)| n);
            let mut v = formel(Vorschlagsort::Formel);
            if nach.trim().is_empty() && pfad.is_none() {
                v.liste.extend(
                    ["depends", "balance", "scaling"]
                        .iter()
                        .map(|w| Vorschlag::wort(Vorschlagsart::Wort, w)),
                );
            }
            return v;
        }
        // Eine Zeile unter einem Kopf.
        if let Some((art, kopfzeile)) = kopf
            && art.nimmt(wort)
        {
            let nach = davor.split_once(':').map(|(_, n)| n);
            return match (art, Fallzeile::von(wort), nach) {
                (Reihenart::Faelle, Some(Fallzeile::Wenn), None) => match nach_ist(rest) {
                    Some(auswahl) if pfad.is_none() => {
                        fertig(Vorschlagsort::Werte, self.werte(bereich, auswahl))
                    }
                    Some(_) => nichts,
                    None => {
                        let mut liste = self.namen(bereich, pfad, alles, &[]);
                        if pfad.is_none() {
                            liste.extend(Self::funktionen());
                            liste.extend(self.ergebnisfunktionen(bereich));
                        }
                        fertig(Vorschlagsort::Bedingung, liste)
                    }
                },
                (Reihenart::Faelle, _, Some(_)) => formel(Vorschlagsort::Formel),
                (Reihenart::Stufen, Some(Fallzeile::Je), Some(_)) if pfad.is_none() => {
                    let auswahl = kopfzeile
                        .rest
                        .split_whitespace()
                        .next_back()
                        .unwrap_or_default();
                    fertig(Vorschlagsort::Werte, self.werte(bereich, auswahl))
                }
                _ => nichts,
            };
        }
        let nach = rest.split_once(':').map(|(_, n)| n);
        if wort == IMPORT {
            // Hinter `"…":` die Bausteine der Datei, die noch nicht dastehen.
            if !in_text && pfad.is_none() {
                let Ok(zeile) = zerlege_import(rest) else {
                    return nichts;
                };
                let Some(liste) = rest.split_once(':').map(|(_, l)| l) else {
                    return nichts;
                };
                let schon: Vec<String> = liste
                    .split(',')
                    .map(|n| gefaltet(n.trim()).into_owned())
                    .collect();
                let eigene = self.dateien().first().cloned().unwrap_or_default();
                let Ok(ziel) = loese_auf(&ordner_von(&eigene), zeile.pfad) else {
                    return nichts;
                };
                let text = self
                    .dateien()
                    .iter()
                    .skip(1)
                    .position(|d| *d == ziel)
                    .and_then(|i| self.texte.get(i + 1));
                let Some(text) = text else { return nichts };
                let namen = bausteine_in(text)
                    .into_iter()
                    .filter(|n| {
                        !schon.contains(&gefaltet(n).into_owned()) || gefaltet(n) == gefaltet(glied)
                    })
                    .map(|n| Vorschlag::wort(Vorschlagsart::Baustein, &n))
                    .collect();
                return fertig(Vorschlagsort::Bausteine, namen);
            }
            let Some((_, pfad)) = vor.rsplit_once('"').filter(|_| in_text) else {
                return nichts;
            };
            let zeichen = pfad.chars().count();
            let eigene = self.dateien().first().cloned().unwrap_or_default();
            return Vorschlaege {
                ort: Vorschlagsort::Dateien,
                ersetzt: stelle(ort.spalte - zeichen, zeichen),
                // Wie sie die Datei schreibt: relativ zu ihrem Ordner.
                liste: quelle
                    .pfade()
                    .iter()
                    .filter(|p| **p != eigene)
                    .map(|p| {
                        Vorschlag::wort(Vorschlagsart::Datei, &relativ(&ordner_von(&eigene), p))
                    })
                    .collect(),
                signatur: None,
            };
        }
        if in_text {
            return nichts;
        }
        match (wort, nach) {
            ("quantity" | "port", _) => {
                // Die Zeile bis zur Schreibmarke, mit dem angefangenen Wort.
                let bisher = vor.trim_start().get(wort.len()..).unwrap_or_default();
                // Hinter `=` die Formel der Kurzform `quantity A [m^2] = Formel`.
                if bisher
                    .split_once(']')
                    .is_some_and(|(_, hinten)| hinten.contains('='))
                {
                    return formel(Vorschlagsort::Formel);
                }
                match (bisher.rsplit_once('['), bisher.contains(']')) {
                    (Some((_, einheit)), false) => {
                        let zeichen = einheit.trim_start().chars().count();
                        Vorschlaege {
                            ort: Vorschlagsort::Einheiten,
                            ersetzt: stelle(ort.spalte - zeichen, zeichen),
                            liste: self.einheiten(),
                            signatur: None,
                        }
                    }
                    (Some(_), true) if pfad.is_none() => fertig(
                        Vorschlagsort::Merkmale,
                        ["integer", "from"]
                            .iter()
                            .map(|w| Vorschlag::wort(Vorschlagsart::Wort, w))
                            .collect(),
                    ),
                    _ => nichts,
                }
            }
            ("block", Some(nach)) => {
                let (erstes, weiter) = erstes_wort(nach);
                match erstes {
                    "depends" | "balance" | "scaling"
                        if !weiter.is_empty() || nach.ends_with(char::is_whitespace) =>
                    {
                        fertig(
                            Vorschlagsort::Groessen,
                            self.namen(bereich, pfad, groessen, &[]),
                        )
                    }
                    _ => {
                        let mut v = formel(Vorschlagsort::Formel);
                        if nach.trim().is_empty() && pfad.is_none() {
                            v.liste.extend(
                                ["depends", "balance", "scaling"]
                                    .iter()
                                    .map(|w| Vorschlag::wort(Vorschlagsart::Wort, w)),
                            );
                        }
                        v
                    }
                }
            }
            ("part", Some(nach)) => {
                let Some((baustein, klammer)) = nach.split_once('(') else {
                    if !nach.trim().is_empty() || pfad.is_some() {
                        return nichts;
                    }
                    // Sichtbare Bausteine: die eigenen, die vor der Zeile stehen, ohne den,
                    // in dem die Zeile steht, und die der genutzten Dateien.
                    let datei = self.bereiche.get(bereich).map_or(0, |b| b.datei);
                    let liste = self
                        .bausteinfolge
                        .iter()
                        .filter_map(|n| Some((*n, self.eintraege.get(*n)?)))
                        .filter(|(n, e)| {
                            let Info::Baustein { bereich: innen } = e.info else {
                                return false;
                            };
                            innen != bereich
                                && self.baustein_fuer(datei, gefaltet(&e.name).as_ref()) == Some(*n)
                                && (e.stelle.datei != Datei::HAUPT || e.stelle.zeile < ort.zeile)
                        })
                        .map(|(_, e)| e)
                        .map(|e| Vorschlag::wort(Vorschlagsart::Baustein, &e.name))
                        .collect();
                    return fertig(Vorschlagsort::Bausteine, liste);
                };
                let glied_davor = klammer.rsplit(',').next().unwrap_or(klammer);
                if glied_davor.contains('=') {
                    return fertig(
                        Vorschlagsort::UebergabeAussen,
                        self.namen(bereich, pfad, alles, &[]),
                    );
                }
                let Some(innen) =
                    self.bereich_des_bausteins(bereich, gefaltet(baustein.trim()).as_ref())
                else {
                    return fertig(Vorschlagsort::UebergabeInnen, Vec::new());
                };
                // Schon übergeben: die linken Seiten der anderen Paare der ganzen Zeile.
                let ganz = ohne_kommentar(zeile);
                let klammer_ganz = ganz.split_once('(').map_or("", |(_, k)| k);
                let ab = ganz.len() - klammer_ganz.len();
                let mut uebergeben = Vec::new();
                let mut versatz = ab;
                for paar in klammer_ganz.split(',') {
                    let hier = versatz..=versatz + paar.len();
                    versatz += paar.len() + 1;
                    if hier.contains(&byte) {
                        continue;
                    }
                    if let Some((links, _)) = paar.split_once('=') {
                        uebergeben.push(links.trim());
                    }
                }
                fertig(
                    Vorschlagsort::UebergabeInnen,
                    self.namen(
                        innen,
                        pfad,
                        Namen {
                            auswahlen: true,
                            teile: false,
                            anschluesse: true,
                        },
                        &uebergeben,
                    ),
                )
            }
            ("point", Some(nach)) => {
                let eintrag = nach.rsplit(',').next().unwrap_or(nach);
                if let Some((links, wert)) = eintrag.split_once('=') {
                    if !wert.trim().is_empty() || pfad.is_some() {
                        return nichts;
                    }
                    let werte = self.werte(bereich, links.trim());
                    if werte.is_empty() {
                        return nichts;
                    }
                    return fertig(Vorschlagsort::Werte, werte);
                }
                if !eintrag.trim().is_empty() {
                    return nichts;
                }
                // Schon gesetzt: die linken Seiten der ganzen Zeile, außer der an der Marke.
                let ganz = ohne_kommentar(zeile);
                let gesetzt: Vec<&str> = ganz
                    .split_once(':')
                    .map_or("", |(_, n)| n)
                    .split(',')
                    .filter_map(|e| e.split_once('='))
                    .map(|(l, _)| l.trim())
                    .filter(|l| *l != angefangen)
                    .collect();
                // Ein Punkt darf jede Größe eines Teils setzen, nicht nur Anschlüsse.
                let jede = Namen {
                    anschluesse: false,
                    ..alles
                };
                fertig(
                    Vorschlagsort::Punkt,
                    self.namen(bereich, pfad, jede, &gesetzt),
                )
            }
            (crate::lesen::VARIANTEN, Some(_)) => fertig(
                Vorschlagsort::Groessen,
                self.namen(
                    bereich,
                    pfad,
                    Namen {
                        auswahlen: false,
                        teile: false,
                        anschluesse: false,
                    },
                    &[],
                ),
            ),
            ("data", Some(_)) => fertig(
                Vorschlagsort::Groessen,
                self.namen(
                    bereich,
                    pfad,
                    Namen {
                        anschluesse: false,
                        ..groessen
                    },
                    &[],
                ),
            ),
            ("steps" | "curve", Some(nach)) => {
                let woerter: Vec<&str> = nach.split_whitespace().collect();
                let stufen = wort == "steps";
                match woerter.as_slice() {
                    [.., je] if stufen && *je == "per" && pfad.is_none() => fertig(
                        Vorschlagsort::Auswahlen,
                        self.namen(bereich, None, alles, &[])
                            .into_iter()
                            .filter(|v| {
                                matches!(v.art, Vorschlagsart::Auswahl | Vorschlagsart::Katalog)
                            })
                            .collect(),
                    ),
                    [_] if pfad.is_none() => fertig(
                        Vorschlagsort::Groessen,
                        vec![Vorschlag::wort(Vorschlagsart::Wort, "over")],
                    ),
                    [_, _, _] if stufen && pfad.is_none() => fertig(
                        Vorschlagsort::Groessen,
                        vec![Vorschlag::wort(Vorschlagsart::Wort, "per")],
                    ),
                    [] | [_, _] => fertig(
                        Vorschlagsort::Groessen,
                        self.namen(bereich, pfad, groessen, &[]),
                    ),
                    _ => nichts,
                }
            }
            ("uncertainty" | "row", None) if pfad.is_none() && rest.trim().is_empty() => {
                let mut reihen: Vec<&Eintrag> = self
                    .daten
                    .values()
                    .filter_map(|e| self.eintraege.get(*e))
                    .collect();
                reihen.sort_by_key(|e| e.stelle.zeile);
                fertig(
                    Vorschlagsort::Datenreihen,
                    reihen
                        .iter()
                        .map(|e| Vorschlag::wort(Vorschlagsart::Datenreihe, &e.name))
                        .collect(),
                )
            }
            _ => nichts,
        }
    }
}
