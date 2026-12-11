//! Eine Auswahl zu einem Baustein machen und ein Teil wieder auflösen.
//!
//! [`Quelltext::fasse_zusammen`] macht aus einer Menge von Größen, Blöcken, Teilen,
//! Auswahlen und Katalogen einer Ebene einen neuen Baustein und setzt an ihre Stelle ein
//! Teil; [`Quelltext::loese_auf`] ist die Umkehrung für ein Teil. Beide rechnen danach
//! dasselbe Modell: Antworten auf feste Fragen bleiben gleich, die Größen heißen nur
//! anders (`teil.name`).
//!
//! Beide ändern den Quelltext nicht, sondern geben den neuen Stand mit einem Bericht
//! zurück, was wandert, was Anschluss wird und welche Stellen außen sich ändern. Die
//! Abfrage vorab und der Befehl sind so dieselbe Funktion: Wer nur wissen will, was
//! geschähe, liest den Bericht; wer es will, übernimmt [`Zusammengefasst::quelltext`]
//! oder [`Aufgeloest::quelltext`]. Bei einem Hindernis gibt es keinen neuen Stand, und der
//! Fehler nennt alle Hindernisse mit ihren Stellen.
//!
//!
//! Die Regeln stehen an den beiden Funktionen.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};

use super::teile::Teilzeile;
use super::{
    Aenderungsfehler, Elementart, Lagewunsch, Platz, Quelltext, Schluessel, Stueck, Stueckart,
    gliedere, rohzeilen,
};
use crate::ausdruck::gefaltet;
use crate::bibliothek::{ordner_von, relativ};
use crate::bild::{Bildart, Bildort, Hinweis, Hinweisursache};
use crate::formatieren::EINRUECKUNG;
use crate::lesen::{Fehlerart, LeseFehler, erstes_wort, ohne_kommentar};
use crate::modell::{Bereich, Groesse, groesse_text};
use crate::textstelle::{Datei, Stelle};
use crate::verzeichnis::{Info, Verzeichnis, Vorkommen};

/// Die Namen für den neuen Baustein und sein Teil; `None` lässt den Kern einen freien
/// wählen (`Gruppe`, `Gruppe2`, …; das Teil heißt wie der Baustein, klein begonnen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Umbaunamen<'a> {
    /// Name des neuen Bausteins.
    pub baustein: Option<&'a str>,
    /// Name des Teils an seiner Stelle.
    pub teil: Option<&'a str>,
}

/// Was [`Quelltext::fasse_zusammen`] ergibt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zusammengefasst {
    /// Der neue Stand.
    pub quelltext: Quelltext,
    /// Name des neuen Bausteins.
    pub baustein: String,
    /// Name des Teils.
    pub teil: String,
    /// Was in den Baustein gewandert ist, in der Reihenfolge des Texts.
    pub gewandert: Vec<(Bildart, String)>,
    /// Die Anschlüsse des Bausteins mit dem, was ihnen übergeben ist (`innen`, `aussen`),
    /// in der Reihenfolge der Übergaben. Auswahlen stehen mit darin.
    pub anschluesse: Vec<(String, String)>,
    /// Die Stellen außerhalb der Menge im alten Text, die sich geändert haben: Namen, die
    /// jetzt über das Teil führen.
    pub umgeschrieben: Vec<Stelle>,
}

/// Was [`Quelltext::loese_auf`] ergibt.
#[derive(Debug, Clone, PartialEq)]
pub struct Aufgeloest {
    /// Der neue Stand.
    pub quelltext: Quelltext,
    /// Die Elemente, die auf der Ebene dazugekommen sind, mit ihrem Namen im Baustein und
    /// ihrem Namen auf der Ebene.
    pub eingesetzt: Vec<(Bildart, String, String)>,
    /// Die Stellen außerhalb des Teils im alten Text, die sich geändert haben.
    pub umgeschrieben: Vec<Stelle>,
    /// Ob der Baustein in dieser Datei steht und in ihr jetzt keine Verwendung mehr hat.
    /// Entfernt wird er nicht von selbst.
    pub baustein_ohne_verwendung: bool,
    /// Die Bereiche, die mit dem Auflösen nicht mehr gelten: je übergebener Größe, deren
    /// Bereich im Baustein enger war als der der Größe außen. Leer im Normalfall. Kein
    /// Hindernis; die Vorschau kann es sagen.
    pub bereich_verloren: Vec<Bereichsverlust>,
}

/// Ein Bereich, der beim Auflösen verloren geht: Die Größe im Baustein war übergeben und
/// fällt weg, an ihrer Stelle steht die Größe außen, deren Bereich weiter ist oder fehlt.
#[derive(Debug, Clone, PartialEq)]
pub struct Bereichsverlust {
    /// Name der Größe im Baustein.
    pub innen: String,
    /// Was ihr übergeben war, wie es in der Zeile `part` steht.
    pub aussen: String,
    /// Der Bereich im Baustein, der nicht mehr gilt.
    pub bereich_innen: Bereich,
    /// Der Bereich der Größe außen, der bleibt; `None`, wenn sie keinen hat.
    pub bereich_aussen: Option<Bereich>,
}

/// Was einen Umbau verhindert.
#[derive(Debug, Clone, PartialEq)]
pub enum Umbauhindernis {
    /// Die Menge ist leer.
    Leer,
    /// Auf der Ebene steht kein solches Element.
    Unbekannt {
        /// Seine Art.
        art: Bildart,
        /// Sein Name.
        name: String,
    },
    /// Der Name für den Baustein oder das Teil ist vergeben.
    NameVergeben {
        /// Der Name.
        name: String,
        /// Wo er festgelegt ist (für einen Baustein einer genutzten Datei in dieser).
        stelle: Stelle,
    },
    /// Der Name ist kein gültiger Name.
    UngueltigerName {
        /// Der Name.
        name: String,
    },
    /// Die Ebene hat einen eigenen Lesefehler.
    Lesefehler(LeseFehler),
    /// Ein Katalog würde über die Grenze des Bausteins hinweg gebraucht.
    KatalogUeberGrenze {
        /// Der Katalog.
        name: String,
        /// Die Verwendung auf der anderen Seite.
        stelle: Stelle,
    },
    /// Ein Werkzeug würde über die Grenze des Bausteins hinweg gebraucht: Seine Ergebnisse
    /// und Koordinaten sind keine Anschlüsse.
    WerkzeugUeberGrenze {
        /// Das Werkzeug.
        name: String,
        /// Die Verwendung auf der anderen Seite.
        stelle: Stelle,
    },
    /// Etwas in der Menge nennt über ein Teil außerhalb etwas anderes als eine Größe.
    PfadNachAussen {
        /// Die Stelle des Pfads.
        stelle: Stelle,
    },
    /// Etwas außerhalb der Menge, das kein Punkt ist, nennt eine Größe eines Teils der
    /// Menge; der Zugriff ginge an den Anschlüssen des neuen Bausteins vorbei.
    VerweisInTeil {
        /// Die Stelle des Pfads.
        stelle: Stelle,
    },
    /// Eine Übergabe des Teils nennt innen einen Pfad; das löst der Kern nicht auf.
    UebergabeMitPfad {
        /// Der Pfad.
        name: String,
    },
    /// Der Baustein des Teils ist nicht zu finden.
    BausteinFehlt {
        /// Sein Name.
        name: String,
    },
    /// Der neue Stand hätte einen Hinweis am neuen Baustein, den der alte nicht hatte. Die
    /// Stelle zählt im neuen Text.
    Hinweis(Hinweis),
    /// Der neue Stand hätte einen Lesefehler, den der alte nicht hatte (etwa weil eine
    /// Schreibweise im Baustein nicht erlaubt ist). Die Stelle zählt im neuen Text.
    Ergebnis(LeseFehler),
}

impl fmt::Display for Umbauhindernis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Leer => schreibe!(f, "die Menge ist leer", "the set is empty"),
            Self::Unbekannt { art, name } => {
                schreibe!(
                    f,
                    "auf der Ebene steht kein {art} \"{name}\"",
                    "there is no {art} \"{name}\" on the level"
                )
            }
            Self::NameVergeben { name, stelle } => {
                schreibe!(
                    f,
                    "\"{name}\" ist schon vergeben ({stelle})",
                    "\"{name}\" is already taken ({stelle})"
                )
            }
            Self::UngueltigerName { name } => schreibe!(
                f,
                "\"{name}\" ist kein gültiger Name",
                "\"{name}\" is not a valid name"
            ),
            Self::Lesefehler(fehler) => schreibe!(
                f,
                "die Ebene hat einen Lesefehler: {fehler}",
                "the level has a read error: {fehler}"
            ),
            Self::KatalogUeberGrenze { name, stelle } => schreibe!(
                f,
                "der Katalog \"{name}\" würde innen und außen gebraucht ({stelle})",
                "the catalog \"{name}\" would be needed inside and outside ({stelle})"
            ),
            Self::WerkzeugUeberGrenze { name, stelle } => schreibe!(
                f,
                "das Werkzeug \"{name}\" würde innen und außen gebraucht ({stelle})",
                "the tool \"{name}\" would be needed inside and outside ({stelle})"
            ),
            Self::PfadNachAussen { stelle } => schreibe!(
                f,
                "{stelle}: der Pfad führt über ein Teil außerhalb der Menge zu keiner Größe",
                "{stelle}: the path leads through a part outside the set to no quantity"
            ),
            Self::VerweisInTeil { stelle } => schreibe!(
                f,
                "{stelle}: der Pfad führt von außen in ein Teil der Menge, an den Anschlüssen vorbei",
                "{stelle}: the path leads from outside into a part of the set, bypassing the ports"
            ),
            Self::UebergabeMitPfad { name } => {
                schreibe!(
                    f,
                    "die Übergabe an \"{name}\" nennt innen einen Pfad",
                    "the passing to \"{name}\" names a path inside"
                )
            }
            Self::BausteinFehlt { name } => {
                schreibe!(f, "kein Baustein \"{name}\"", "no component \"{name}\"")
            }
            Self::Hinweis(hinweis) => schreibe!(
                f,
                "der neue Text hätte einen Hinweis: {}: {}",
                "the new text would have a hint: {}: {}",
                hinweis.stelle,
                hinweis.ursache
            ),
            Self::Ergebnis(fehler) => schreibe!(
                f,
                "der neue Text hätte einen Fehler: {fehler}",
                "the new text would have an error: {fehler}"
            ),
        }
    }
}

/// Warum ein Umbau nicht geht. Es gibt dann keinen neuen Stand.
#[derive(Debug, Clone, PartialEq)]
pub enum Umbaufehler {
    /// Die Ebene oder das Teil des Befehls (wie bei den Befehlen am Quelltext).
    Befehl(Aenderungsfehler),
    /// Die Hindernisse, alle mit ihren Stellen; mindestens eines.
    Verhindert(Vec<Umbauhindernis>),
}

impl fmt::Display for Umbaufehler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Befehl(fehler) => fehler.fmt(f),
            Self::Verhindert(hindernisse) => {
                for (i, hindernis) in hindernisse.iter().enumerate() {
                    if i > 0 {
                        f.write_str("; ")?;
                    }
                    hindernis.fmt(f)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Umbaufehler {}

impl From<Aenderungsfehler> for Umbaufehler {
    fn from(fehler: Aenderungsfehler) -> Self {
        Self::Befehl(fehler)
    }
}

/// Ein Pfad aus der Menge in ein Teil außerhalb: wie er dasteht, der Eintrag seiner Größe
/// und seine Stellen mit ihrer Länge.
type Aussenpfad = (String, usize, Vec<(Stelle, usize)>);

/// Eine Ersetzung in einer Zeile: Spalte (ab 1, in Zeichen), Länge in Zeichen, neuer Text.
type Ersetzung = (usize, usize, String);

/// Ersetzungen je Zeile (ab 1) eines Texts.
#[derive(Default)]
struct Ersetzungen(HashMap<usize, Vec<Ersetzung>>);

impl Ersetzungen {
    fn setze(&mut self, stelle: Stelle, laenge: usize, neu: String) {
        self.0
            .entry(stelle.zeile)
            .or_default()
            .push((stelle.spalte, laenge, neu));
    }

    /// Die Zeile `nummer` mit ihren Ersetzungen.
    fn zeile(&self, nummer: usize, zeile: &str) -> String {
        let Some(liste) = self.0.get(&nummer) else {
            return zeile.to_owned();
        };
        let mut liste: Vec<&Ersetzung> = liste.iter().collect();
        liste.sort();
        liste.dedup();
        let mut aus = String::with_capacity(zeile.len() + 16);
        let mut naechste = liste.into_iter().peekable();
        let mut ueberspringen = 0;
        for (i, zeichen) in zeile.chars().enumerate() {
            while let Some((_, laenge, neu)) = naechste.next_if(|(spalte, _, _)| *spalte == i + 1) {
                aus.push_str(neu);
                ueberspringen = ueberspringen.max(*laenge);
            }
            if ueberspringen > 0 {
                ueberspringen -= 1;
            } else {
                aus.push(zeichen);
            }
        }
        aus
    }

    /// Der Text ab Zeile `erste` mit seinen Ersetzungen.
    fn text(&self, erste: usize, text: &str) -> String {
        text.split_inclusive('\n')
            .enumerate()
            .map(|(i, zeile)| self.zeile(erste + i, zeile))
            .collect()
    }
}

/// Eine Lagezeile: Art, gefalteter Name, Bildort.
fn lagezeile(zeile: &str) -> Option<(Bildart, String, Bildort)> {
    let inhalt = ohne_kommentar(zeile.trim_end_matches(['\n', '\r'])).trim();
    let (wort, rest) = erstes_wort(inhalt);
    let art = Bildart::von(wort)?;
    let (name, ort) = rest.split_once(':')?;
    let (x, y) = ort.split_once(',')?;
    Some((
        art,
        gefaltet(name.trim()).into_owned(),
        Bildort {
            x: x.trim().parse().ok()?,
            y: y.trim().parse().ok()?,
        },
    ))
}

/// Die Mitte des kleinsten Rechtecks um die Bildorte.
fn mitte(orte: impl Iterator<Item = Bildort>) -> Option<Bildort> {
    let mut grenzen: Option<(i32, i32, i32, i32)> = None;
    for ort in orte {
        grenzen = Some(match grenzen {
            None => (ort.x, ort.x, ort.y, ort.y),
            Some((x0, x1, y0, y1)) => (x0.min(ort.x), x1.max(ort.x), y0.min(ort.y), y1.max(ort.y)),
        });
    }
    grenzen.map(|(x0, x1, y0, y1)| Bildort {
        x: x0.midpoint(x1),
        y: y0.midpoint(y1),
    })
}

/// Der Text einer Zeile ohne Einzug und mit einem anderen ersten Wort.
fn mit_wort(zeile: &str, wort: &str) -> String {
    let inhalt = zeile.trim_start_matches([' ', '\t']);
    let (altes, _) = erstes_wort(inhalt);
    format!("{wort}{}", inhalt.get(altes.len()..).unwrap_or_default())
}

/// Die Zeile einer Größe ohne ihre Art (`design`, `demand`, `uncertain`). In einer
/// Zeile mit Spalten bleibt die Spalte leer stehen, sonst fällt das Wort mit einem
/// Leerzeichen weg.
fn ohne_art(zeile: &str) -> String {
    let kopf = zeile
        .find(['"', '#'])
        .and_then(|ende| zeile.get(..ende))
        .unwrap_or(zeile);
    let mut anfang: Option<usize> = None;
    let mut wort: Option<(usize, usize)> = None;
    for (i, zeichen) in kopf.char_indices().chain([(kopf.len(), ' ')]) {
        if !zeichen.is_whitespace() {
            anfang.get_or_insert(i);
            continue;
        }
        if let Some(von) = anfang.take()
            && kopf.get(von..i).is_some_and(|w| ARTEN.contains(&w))
        {
            wort = Some((von, i));
            break;
        }
    }
    let Some((von, bis)) = wort else {
        return zeile.to_owned();
    };
    let (davor, rest) = (
        zeile.get(..von).unwrap_or_default(),
        zeile.get(bis..).unwrap_or_default(),
    );
    let danach = rest.trim_start_matches(' ');
    if danach.trim().is_empty() {
        davor.trim_end().to_owned()
    } else if rest.len() - danach.len() > 1 {
        let breite = zeile.get(von..bis).map_or(0, |w| w.chars().count());
        format!("{davor}{}{rest}", " ".repeat(breite))
    } else {
        format!("{davor}{danach}")
    }
}

/// Die Wörter für die Art einer Größe.
const ARTEN: [&str; 3] = ["design", "demand", "uncertain"];

/// Der erste Name aus `wunsch`, `wunsch2`, …, den `vergeben` (gefaltet) nicht enthält.
fn frei(wunsch: &str, vergeben: &HashSet<String>) -> String {
    std::iter::once(wunsch.to_owned())
        .chain((2..).map(|n| format!("{wunsch}{n}")))
        .take(vergeben.len() + 2)
        .find(|name| !vergeben.contains(gefaltet(name).as_ref()))
        .unwrap_or_else(|| wunsch.to_owned())
}

/// Der Quelltext mit dem, was ein Umbau über ihn wissen muss.
struct Lage<'q> {
    q: &'q Quelltext,
    v: Verzeichnis,
    /// Erste Zeile (ab 1) je Stück.
    erste: Vec<usize>,
    /// Die Ebene, gefaltet.
    ebene: Option<String>,
    /// Der Sichtbereich der Ebene im Verzeichnis.
    bereich: usize,
}

impl<'q> Lage<'q> {
    fn neu(q: &'q Quelltext, ebene: Option<&str>) -> Result<Self, Umbaufehler> {
        let ebene = q.ebene(ebene)?.map(|(name, _)| name);
        let v = q.verzeichnis();
        let bereich = v
            .bereiche
            .iter()
            .position(|b| b.datei == 0 && b.sicht.baustein == ebene)
            .unwrap_or(0);
        let mut erste = Vec::with_capacity(q.stuecke.len());
        let mut zeile = 1;
        for stueck in &q.stuecke {
            erste.push(zeile);
            zeile += stueck.text.matches('\n').count();
        }
        Ok(Self {
            q,
            v,
            erste,
            ebene,
            bereich,
        })
    }

    /// Das Stück, in dem die Zeile liegt.
    fn stueck_bei(&self, zeile: usize) -> usize {
        self.erste
            .partition_point(|e| *e <= zeile)
            .saturating_sub(1)
    }

    fn schluessel(&self, stueck: usize) -> Option<&'q Schluessel> {
        self.q.stuecke.get(stueck).and_then(Stueck::schluessel)
    }

    /// Ob das Stück ein Element der Ebene ist (auch ihr Abschnitt `layout`, auf der
    /// obersten Ebene auch Punkte und Datenreihen).
    fn auf_ebene(&self, stueck: usize) -> bool {
        self.schluessel(stueck).is_some_and(|k| {
            k.baustein == self.ebene
                && !matches!(
                    k.art,
                    Elementart::Baustein | Elementart::Ende | Elementart::Nutze
                )
        })
    }

    /// Die eigenen Lesefehler der Ebene.
    fn lesefehler(&self) -> Vec<Umbauhindernis> {
        self.q
            .modell()
            .fehler
            .into_iter()
            .filter(|f| {
                f.art == Fehlerart::Eigen
                    && f.stelle.datei == Datei::HAUPT
                    && self
                        .schluessel(self.stueck_bei(f.stelle.zeile))
                        .is_some_and(|k| match k.art {
                            Elementart::Baustein => Some(&k.name) == self.ebene.as_ref(),
                            _ => k.baustein == self.ebene,
                        })
            })
            .map(Umbauhindernis::Lesefehler)
            .collect()
    }

    /// Ob das Stück ein Punkt oder eine Frage ist: Sie nennen eine Größe im Baustein über
    /// einen Pfad und machen sie nicht zum Anschluss (Punkte und Fragen gehen nicht durch
    /// den Rand eines Teils).
    fn weich(&self, stueck: usize) -> bool {
        self.schluessel(stueck)
            .is_some_and(|k| matches!(k.art, Elementart::Punkt | Elementart::Frage))
    }

    /// Ob direkt hinter der Stelle ein Punkt steht und dort `naechste` beginnt: zwei
    /// Glieder desselben Pfads.
    fn folgt(&self, stelle: Stelle, naechste: Stelle) -> bool {
        naechste.zeile == stelle.zeile
            && naechste.spalte == stelle.spalte + stelle.laenge + 1
            && self
                .v
                .zeile(stelle.zeile)
                .and_then(|z| z.chars().nth(stelle.spalte + stelle.laenge - 1))
                == Some('.')
    }

    /// Die Vorkommen, die direkt hinter dem Vorkommen `nummer` als weitere Glieder
    /// desselben Pfads stehen.
    fn weitere_glieder(&self, nummer: usize) -> Vec<&Vorkommen> {
        let mut glieder = Vec::new();
        let Some(mut letztes) = self.v.vorkommen.get(nummer) else {
            return glieder;
        };
        for vorkommen in self.v.vorkommen.get(nummer + 1..).unwrap_or_default() {
            if !self.folgt(letztes.stelle, vorkommen.stelle) {
                break;
            }
            glieder.push(vorkommen);
            letztes = vorkommen;
        }
        glieder
    }

    /// Ob das Vorkommen `nummer` ein hinteres Glied eines Pfads ist (`G` in `f.G`).
    fn ist_glied(&self, nummer: usize) -> bool {
        let (Some(davor), Some(dieses)) = (
            nummer.checked_sub(1).and_then(|i| self.v.vorkommen.get(i)),
            self.v.vorkommen.get(nummer),
        ) else {
            return false;
        };
        self.folgt(davor.stelle, dieses.stelle)
    }

    /// Die Lagezeilen der Ebene.
    fn lagezeilen(&self) -> Vec<(Bildart, String, Bildort)> {
        self.q
            .bildplatz(self.ebene.as_deref())
            .and_then(|p| self.q.stuecke.get(p))
            .map(|s| s.text.lines().skip(1).filter_map(lagezeile).collect())
            .unwrap_or_default()
    }

    /// Die Plätze der Kommentarzeilen direkt über dem Stück.
    fn kommentare_ueber(&self, stueck: usize) -> std::ops::Range<usize> {
        let mut von = stueck;
        while von > 0
            && self
                .q
                .stuecke
                .get(von - 1)
                .is_some_and(|s| s.art == Stueckart::Kommentar)
        {
            von -= 1;
        }
        von..stueck
    }

    /// Prüft den neuen Stand: Ein Lesefehler auf der Ebene oder in `component` (gefaltet),
    /// den es vorher nicht gab, verhindert den Umbau.
    fn pruefe(&self, neu: &Quelltext, baustein: Option<&str>) -> Vec<Umbauhindernis> {
        let mut erste = Vec::with_capacity(neu.stuecke.len());
        let mut zeile = 1;
        for stueck in &neu.stuecke {
            erste.push(zeile);
            zeile += stueck.text.matches('\n').count();
        }
        let gelesen = neu.modell();
        let hinweise = gelesen.hinweise.into_iter().filter(|h| match &h.ursache {
            Hinweisursache::VorbeiAmAnschluss { baustein: b, .. } => {
                baustein.is_some_and(|neuer| gefaltet(b) == neuer)
            }
            _ => false,
        });
        gelesen
            .fehler
            .into_iter()
            .filter(|f| {
                let platz = erste
                    .partition_point(|e| *e <= f.stelle.zeile)
                    .saturating_sub(1);
                f.art == Fehlerart::Eigen
                    && f.stelle.datei == Datei::HAUPT
                    && neu
                        .stuecke
                        .get(platz)
                        .and_then(Stueck::schluessel)
                        .is_some_and(|k| {
                            let in_ebene = match k.art {
                                Elementart::Baustein => Some(&k.name) == self.ebene.as_ref(),
                                _ => k.baustein == self.ebene,
                            };
                            let im_neuen = baustein.is_some_and(|b| {
                                k.baustein.as_deref() == Some(b)
                                    || (k.art == Elementart::Baustein && k.name == b)
                            });
                            in_ebene || im_neuen
                        })
            })
            .map(Umbauhindernis::Ergebnis)
            .chain(hinweise.map(Umbauhindernis::Hinweis))
            .collect()
    }
}

/// Die Größe, die `pfad` (`x` oder `s1.x`) im Sichtbereich `range` nennt, aus ihrer
/// Zeile gelesen; `None`, wenn der Pfad nichts nennt oder die Zeile nicht lesbar ist.
fn groesse_am_pfad(v: &Verzeichnis, bereich: usize, pfad: &str) -> Option<Groesse> {
    let mut bereich = bereich;
    let mut glieder = pfad.trim().split('.').peekable();
    while let Some(glied) = glieder.next() {
        let eintrag = v
            .bereiche
            .get(bereich)?
            .namen
            .get(gefaltet(glied.trim()).as_ref())
            .and_then(|e| v.eintraege.get(*e))?;
        if glieder.peek().is_none() {
            return v.groesse(eintrag);
        }
        let Info::Teil { baustein, .. } = &eintrag.info else {
            return None;
        };
        bereich = match v
            .bausteine
            .get(baustein)
            .and_then(|e| v.eintraege.get(*e))?
            .info
        {
            Info::Baustein { bereich } => bereich,
            _ => return None,
        };
    }
    None
}

/// Richtet den Abschnitt `layout` der Ebene `ebene` (gefaltet) in Spalten aus, wie der
/// Formatierer ihn schreibt. Liest nur den Abschnitt.
fn richte_bild_aus(neu: &mut Quelltext, ebene: Option<&str>) {
    let Some(platz) = neu.bildplatz(ebene) else {
        return;
    };
    let Some(stueck) = neu.stuecke.get(platz) else {
        return;
    };
    let ausschnitt = Quelltext {
        stuecke: vec![stueck.clone()],
        zeilenende: neu.zeilenende,
        ..Quelltext::default()
    };
    if let Some(formatiert) = ausschnitt.formatiert_stueck_bei(Platz(0), &[])
        && !formatiert.text.is_empty()
        && let Some(stueck) = neu.stuecke.get_mut(platz)
    {
        stueck.text = formatiert.text;
    }
}

/// Rückt jede Zeile mit Inhalt um eine Stufe ein.
fn eingerueckt(text: &str, aus: &mut String) {
    for zeile in text.split_inclusive('\n') {
        if !zeile.trim().is_empty() {
            aus.push_str(EINRUECKUNG);
        }
        aus.push_str(zeile);
    }
}

/// Nimmt jeder Zeile eine Stufe Einzug.
fn ausgerueckt(text: &str, aus: &mut String) {
    for zeile in text.split_inclusive('\n') {
        aus.push_str(
            zeile
                .strip_prefix(EINRUECKUNG)
                .or_else(|| zeile.strip_prefix('\t'))
                .unwrap_or_else(|| zeile.trim_start_matches(' ')),
        );
    }
}

impl Quelltext {
    /// Macht aus der Menge `menge` von Elementen der Ebene `ebene` (Art und Name; Größen,
    /// Blöcke, Teile, Auswahlen, Kataloge) einen neuen Baustein und setzt an ihre Stelle
    /// ein Teil. Der Quelltext selbst bleibt unverändert; das Ergebnis trägt den neuen
    /// Stand und den Bericht.
    ///
    /// - Eine Größe der Menge, die außerhalb nur Punkte nennen, wandert in den Baustein;
    ///   diese Punkte nennen sie danach über den Pfad `teil.name`.
    /// - Eine Größe der Menge, die außerhalb sonst gebraucht wird (Formel, Nachweis, Fälle,
    ///   Übergabe an ein Teil, Datenreihe, …), bleibt als Größe der Ebene stehen, wo sie
    ///   ist; im Baustein steht sie gleichnamig als `port` und wird übergeben. Ein
    ///   Anschluss des neuen Bausteins trägt keine Art: Sie bleibt an der Größe außen und
    ///   kommt von dort.
    /// - Eine Größe außerhalb der Menge, die etwas in der Menge nennt, bekommt im Baustein
    ///   ebenso einen gleichnamigen `port` und wird übergeben. Für Auswahlen gilt
    ///   dasselbe (als Kopie ihrer Zeile).
    /// - Nennt etwas in der Menge eine Größe eines Teils außerhalb (`s2.n`), entsteht im
    ///   Baustein ein Anschluss `s2_n`, dem der Pfad übergeben wird.
    /// - Punkte, die in ein Teil der Menge zeigen (`s1.T`), führen danach durch das neue Teil
    ///   (`gruppe.s1.T`). Nennt ein Block oder eine Übergabe außerhalb eine Größe eines Teils
    ///   der Menge, ist das ein Hindernis, sobald der Baustein Anschlüsse hat: Der Zugriff
    ///   ginge an ihnen vorbei ([`crate::bild::Hinweisursache::VorbeiAmAnschluss`]), und ein
    ///   Umbau erzeugt weder Lesefehler noch Hinweise. Dann gehört der Block mit in die Menge
    ///   oder das Teil nicht.
    /// - Der Baustein steht vor der Ebene: auf der obersten Ebene vor ihrem ersten Element
    ///   (aber hinter den Bausteinen, die Teile der Menge verwenden), für eine Ebene in einem
    ///   Baustein vor diesem. Das Teil steht hinter der letzten Teilzeile der Ebene, ohne eine hinter
    ///   ihrer letzten Größe oder Auswahl.
    /// - Die Lagezeilen der Menge wandern in den Abschnitt `layout` des Bausteins, die Orte
    ///   bleiben; das Teil bekommt die Mitte der Menge.
    /// - Ein Katalog, der über die Grenze hinweg gebraucht würde, ist ein Hindernis: Eine
    ///   Kopie verdoppelte seine Gleichungen.
    /// - Für eine Ebene in einem Baustein: Pfade aus anderen Ebenen dieser Datei durch ein
    ///   Teil dieses Bausteins (`f.G`) führen danach durch das neue Teil (`f.gruppe.G`); eine
    ///   Größe, die ein Teil dieses Bausteins übergeben bekommt (`G = x`), bleibt stehen und
    ///   wird Anschluss. Andere Dateien, die den Baustein nutzen, sieht der Befehl nicht:
    ///   Ihre Pfade auf Hineingewandertes stimmen danach nicht mehr.
    ///
    ///
    /// Liest das Modell vorher und nachher (zwei Lesen) und das Verzeichnis der Namen.
    ///
    /// # Errors
    /// [`Umbaufehler::Befehl`] für die Ebene ([`Aenderungsfehler::InAndererDatei`],
    /// [`Aenderungsfehler::UnbekannterBaustein`]); [`Umbaufehler::Verhindert`] mit allen
    /// Hindernissen: leere Menge, unbekanntes Element, vergebener oder ungültiger Name,
    /// eigene Lesefehler der Ebene, ein Katalog über die Grenze.
    #[expect(
        clippy::too_many_lines,
        reason = "ein Durchgang vom Befund zum neuen Text"
    )]
    pub fn fasse_zusammen(
        &self,
        ebene: Option<&str>,
        menge: &[(Bildart, &str)],
        namen: Umbaunamen<'_>,
    ) -> Result<Zusammengefasst, Umbaufehler> {
        let lage = Lage::neu(self, ebene)?;
        let name = lage.ebene.as_deref();
        let mut hindernisse = lage.lesefehler();
        if menge.is_empty() {
            hindernisse.push(Umbauhindernis::Leer);
        }
        // Die Menge als Plätze.
        let mut gewaehlt: BTreeSet<usize> = BTreeSet::new();
        for (art, element) in menge {
            match self.finde(art.elementart(), element, name) {
                Some(platz) => {
                    gewaehlt.insert(platz.0);
                }
                None => hindernisse.push(Umbauhindernis::Unbekannt {
                    art: *art,
                    name: element.trim().to_owned(),
                }),
            }
        }
        // Ein Anschluss der Ebene bleibt ihr Anschluss: Andere Dateien können ihn nutzen.
        let mut anschluss: BTreeSet<usize> = BTreeSet::new();
        let mut bleibt: BTreeSet<usize> = BTreeSet::new();
        for platz in &gewaehlt {
            if self.stuecke.get(*platz).is_some_and(|s| {
                s.schluessel().is_some_and(|k| k.art == Elementart::Groesse)
                    && erstes_wort(s.text.trim_start()).0 == "port"
            }) {
                anschluss.insert(*platz);
                bleibt.insert(*platz);
            }
        }
        // Die Namen.
        let baustein = self.umbauname(
            None,
            Elementart::Baustein,
            namen.baustein,
            "Gruppe",
            &lage,
            &mut hindernisse,
        );
        let klein = {
            let mut zeichen = baustein.chars();
            zeichen
                .next()
                .map(|z| z.to_lowercase().chain(zeichen).collect::<String>())
                .unwrap_or_default()
        };
        let teil = self.umbauname(
            name,
            Elementart::Teil,
            namen.teil,
            &klein,
            &lage,
            &mut hindernisse,
        );

        // Was über die Grenze der Menge hinweg genannt wird.
        let v = &lage.v;
        let mut ersetzungen = Ersetzungen::default();
        let mut umgeschrieben: Vec<Stelle> = Vec::new();
        // `anschluss`: Größen und Auswahlen (als Platz ihrer Zeile), die im Baustein
        // Anschluss werden. `bleibt`: die der Menge, die außen gebraucht werden und dort
        // stehen bleiben.
        // Weiche Verweise von außen auf Größen der Menge.
        let mut weich: Vec<(usize, Stelle)> = Vec::new();
        // Pfade aus der Menge in Teile außerhalb: gefalteter Pfad, wie er dasteht, die
        // Zeile des Anschlusses ohne Namen (über den Eintrag der Größe) und die Stellen.
        let mut pfade: BTreeMap<String, Aussenpfad> = BTreeMap::new();
        // Pfade von anderen Ebenen dieser Datei auf etwas in der Menge.
        let mut fremd: Vec<(usize, Stelle)> = Vec::new();
        // Verweise von außen (nicht aus Punkten) in Teile der Menge.
        let mut in_teile: Vec<Stelle> = Vec::new();
        for (nummer, vorkommen) in v.vorkommen.iter().enumerate() {
            if vorkommen.festlegung {
                continue;
            }
            let Some(eintrag) = v.eintraege.get(vorkommen.eintrag) else {
                continue;
            };
            if eintrag.bereich != lage.bereich {
                continue;
            }
            let quelle = lage.stueck_bei(vorkommen.stelle.zeile);
            let ziel = lage.stueck_bei(eintrag.stelle.zeile);
            if quelle == ziel
                || lage
                    .schluessel(quelle)
                    .is_some_and(|k| k.art == Elementart::Bild)
            {
                continue;
            }
            if !lage.auf_ebene(quelle) {
                // Von einer anderen Ebene dieser Datei: ein Pfad durch ein Teil dieses
                // Bausteins (`f.G`) oder die innere Seite einer Übergabe (`G = x`).
                if gewaehlt.contains(&ziel) {
                    if lage.ist_glied(nummer) {
                        fremd.push((ziel, vorkommen.stelle));
                    } else {
                        anschluss.insert(ziel);
                        bleibt.insert(ziel);
                    }
                }
                continue;
            }
            let innen = (gewaehlt.contains(&quelle), gewaehlt.contains(&ziel));
            let katalog = || Umbauhindernis::KatalogUeberGrenze {
                name: eintrag.name.clone(),
                stelle: vorkommen.stelle,
            };
            match (innen, &eintrag.info) {
                // Eine Frage nennt einen Nachweis der Menge: danach über das Teil.
                ((false, true), Info::Block { .. }) if lage.weich(quelle) => {
                    weich.push((ziel, vorkommen.stelle));
                }
                ((true, true) | (false, false), _)
                | (
                    _,
                    Info::Wert { .. }
                    | Info::Block { .. }
                    | Info::Baustein { .. }
                    | Info::Punkt
                    | Info::Datenreihe
                    | Info::Frage
                    | Info::Datei { .. },
                ) => {}
                ((true, false), Info::Groesse | Info::Auswahl { katalog: false, .. }) => {
                    anschluss.insert(ziel);
                }
                ((false, true), Info::Auswahl { katalog: false, .. }) => {
                    anschluss.insert(ziel);
                    bleibt.insert(ziel);
                }
                ((false, true), Info::Groesse) => {
                    if lage.weich(quelle) {
                        weich.push((ziel, vorkommen.stelle));
                    } else {
                        anschluss.insert(ziel);
                        bleibt.insert(ziel);
                    }
                }
                (_, Info::Auswahl { katalog: true, .. }) => hindernisse.push(katalog()),
                (_, Info::Werkzeug(_)) => hindernisse.push(Umbauhindernis::WerkzeugUeberGrenze {
                    name: eintrag.name.clone(),
                    stelle: vorkommen.stelle,
                }),
                ((false, true), Info::Teil { .. }) => {
                    ersetzungen.setze(vorkommen.stelle, 0, format!("{teil}."));
                    umgeschrieben.push(vorkommen.stelle);
                    if !lage.weich(quelle) {
                        in_teile.push(vorkommen.stelle);
                    }
                }
                ((true, false), Info::Teil { .. }) => {
                    let glieder = lage.weitere_glieder(nummer);
                    let groesse = glieder
                        .last()
                        .filter(|g| {
                            v.eintraege
                                .get(g.eintrag)
                                .is_some_and(|e| matches!(e.info, Info::Groesse))
                        })
                        .map(|g| g.eintrag);
                    let laenge = glieder.iter().map(|g| g.stelle.laenge + 1).sum::<usize>()
                        + vorkommen.stelle.laenge;
                    let geschrieben: Option<String> = v.zeile(vorkommen.stelle.zeile).map(|z| {
                        z.chars()
                            .skip(vorkommen.stelle.spalte.saturating_sub(1))
                            .take(laenge)
                            .collect()
                    });
                    match (groesse, geschrieben) {
                        (Some(groesse), Some(geschrieben)) => pfade
                            .entry(gefaltet(&geschrieben).into_owned())
                            .or_insert_with(|| (geschrieben, groesse, Vec::new()))
                            .2
                            .push((vorkommen.stelle, laenge)),
                        _ => hindernisse.push(Umbauhindernis::PfadNachAussen {
                            stelle: vorkommen.stelle,
                        }),
                    }
                }
            }
        }
        if !hindernisse.is_empty() {
            return Err(Umbaufehler::Verhindert(hindernisse));
        }
        // Was wandert: die Menge ohne das, was außen stehen bleibt.
        let wandert: Vec<usize> = gewaehlt.difference(&bleibt).copied().collect();
        for (ziel, stelle) in weich.into_iter().chain(fremd) {
            if !bleibt.contains(&ziel) {
                ersetzungen.setze(stelle, 0, format!("{teil}."));
                umgeschrieben.push(stelle);
            }
        }
        // Namen im Baustein: was wandert, die Anschlüsse und die Anschlüsse für Pfade.
        let mut innen_vergeben: HashSet<String> = wandert
            .iter()
            .chain(&anschluss)
            .filter_map(|p| lage.schluessel(*p))
            .filter(|k| k.art != Elementart::Block)
            .map(|k| k.name.clone())
            .collect();
        let zeilenende = self.zeilenende;
        let mut uebergaben: Vec<(String, String)> = Vec::new();
        let mut kopfzeilen = String::new();
        for (geschrieben, groesse, stellen) in pfade.into_values() {
            let neuer = frei(&geschrieben.replace('.', "_"), &innen_vergeben);
            innen_vergeben.insert(gefaltet(&neuer).into_owned());
            let Some(vorlage) = v.eintraege.get(groesse).and_then(|e| v.groesse(e)) else {
                continue;
            };
            let zeile = groesse_text(
                &vorlage
                    .umbenannt(neuer.clone())
                    .mit_anschluss(true)
                    .ohne_art(),
            );
            let _ = write!(kopfzeilen, "{EINRUECKUNG}{zeile}{zeilenende}");
            for (stelle, laenge) in stellen {
                ersetzungen.setze(stelle, laenge, neuer.clone());
            }
            uebergaben.push((neuer, geschrieben));
        }
        // Die Kopie einer Zeile der Ebene als Anschluss (Größe) oder unverändert (Auswahl).
        let kopie = |platz: usize| -> Option<(String, String)> {
            let stueck = self.stuecke.get(platz)?;
            let k = stueck.schluessel()?;
            let text = stueck.text.trim_end_matches(['\n', '\r']);
            let zeile = match k.art {
                // Die Art bleibt an der Größe der Ebene: Sie kommt von außen.
                Elementart::Groesse => ohne_art(&mit_wort(text, "port")),
                _ => text.trim_start().to_owned(),
            };
            let eintrag = v
                .bereiche
                .get(lage.bereich)
                .and_then(|b| b.namen.get(&k.name))
                .and_then(|e| v.eintraege.get(*e))?;
            Some((
                format!("{EINRUECKUNG}{zeile}{zeilenende}"),
                eintrag.name.clone(),
            ))
        };
        for platz in &anschluss {
            if gewaehlt.contains(platz) {
                continue;
            }
            if let Some((zeile, geschrieben)) = kopie(*platz) {
                kopfzeilen.push_str(&zeile);
                uebergaben.push((geschrieben.clone(), geschrieben));
            }
        }

        // Der Rumpf des Bausteins: was wandert, mit den Kommentaren darüber; Größen der
        // Menge, die außen bleiben, als Anschluss an ihrem Platz.
        let stueck_text = |platz: usize| -> String {
            match (self.stuecke.get(platz), lage.erste.get(platz)) {
                (Some(stueck), Some(erste)) => ersetzungen.text(*erste, &stueck.text),
                _ => String::new(),
            }
        };
        let hinein = |text: &str, aus: &mut String| {
            if name.is_some() {
                aus.push_str(text);
            } else {
                eingerueckt(text, aus);
            }
        };
        let mut rumpf = String::new();
        let mut gewandert: Vec<(Bildart, String)> = Vec::new();
        let mut entfernt: BTreeSet<usize> = BTreeSet::new();
        let mut zuletzt: Option<usize> = None;
        for platz in &gewaehlt {
            // Eine Leerzeile zwischen zwei Elementen der Menge bleibt als Absatz.
            if let Some(davor) = zuletzt {
                let dazwischen = self.stuecke.get(davor + 1..*platz).unwrap_or_default();
                let leer = dazwischen.iter().any(|s| s.art == Stueckart::Leerzeile);
                let nur_leer = dazwischen.iter().enumerate().all(|(i, s)| {
                    s.art == Stueckart::Leerzeile
                        || lage.kommentare_ueber(*platz).contains(&(davor + 1 + i))
                });
                if leer && !rumpf.is_empty() {
                    rumpf.push_str(zeilenende);
                }
                if leer && nur_leer {
                    entfernt.extend((davor + 1..*platz).filter(|i| {
                        self.stuecke
                            .get(*i)
                            .is_some_and(|s| s.art == Stueckart::Leerzeile)
                    }));
                }
            }
            zuletzt = Some(*platz);
            if bleibt.contains(platz) {
                if let Some((zeile, geschrieben)) = kopie(*platz) {
                    rumpf.push_str(&zeile);
                    uebergaben.push((geschrieben.clone(), geschrieben));
                }
                continue;
            }
            for kommentar in lage.kommentare_ueber(*platz) {
                hinein(&stueck_text(kommentar), &mut rumpf);
                entfernt.insert(kommentar);
            }
            hinein(&stueck_text(*platz), &mut rumpf);
            if !rumpf.ends_with('\n') {
                rumpf.push_str(zeilenende);
            }
            entfernt.insert(*platz);
            if let Some(k) = lage.schluessel(*platz)
                && let Some(art) = self.stuecke.get(*platz).and_then(Stueck::bildart)
            {
                let eintrag = v.bereiche.get(lage.bereich).and_then(|b| match art {
                    Bildart::Block => b.bloecke.get(&k.name),
                    _ => b.namen.get(&k.name),
                });
                let geschrieben = eintrag
                    .and_then(|e| v.eintraege.get(*e))
                    .map_or_else(|| k.name.clone(), |e| e.name.clone());
                gewandert.push((art, geschrieben));
            }
        }
        // Die Lage: Zeilen der Menge in den Baustein, das Teil in ihre Mitte.
        let in_menge = |art: Bildart, element: &str| {
            gewaehlt.iter().any(|p| {
                lage.schluessel(*p)
                    .is_some_and(|k| k.art == art.elementart() && k.name == element)
            })
        };
        let lagezeilen: Vec<(Bildart, String, Bildort)> = lage
            .lagezeilen()
            .into_iter()
            .filter(|(art, element, _)| in_menge(*art, element))
            .collect();
        let mut bild = String::new();
        if !lagezeilen.is_empty() {
            let _ = write!(bild, "{EINRUECKUNG}layout{zeilenende}");
            for (art, element, ort) in &lagezeilen {
                // Wie der Name dasteht: beim Gewanderten oder bei den Anschlüssen.
                let geschrieben = gewandert
                    .iter()
                    .find(|(a, n)| a == art && gefaltet(n) == element.as_str())
                    .map(|(_, n)| n.as_str())
                    .or_else(|| {
                        uebergaben
                            .iter()
                            .map(|(innen, _)| innen.as_str())
                            .find(|n| gefaltet(n) == element.as_str())
                    })
                    .unwrap_or(element.as_str());
                let _ = write!(
                    bild,
                    "{EINRUECKUNG}{EINRUECKUNG}{art} {geschrieben}: {ort}{zeilenende}"
                );
            }
            let _ = write!(bild, "{EINRUECKUNG}end{zeilenende}");
        }
        if !uebergaben.is_empty() && !in_teile.is_empty() {
            return Err(Umbaufehler::Verhindert(
                in_teile
                    .into_iter()
                    .map(|stelle| Umbauhindernis::VerweisInTeil { stelle })
                    .collect(),
            ));
        }
        let block = format!(
            "component {baustein}{zeilenende}{kopfzeilen}{rumpf}{bild}end{zeilenende}{zeilenende}"
        );
        let paare: Vec<String> = uebergaben
            .iter()
            .map(|(innen, aussen)| format!("{innen} = {aussen}"))
            .collect();
        let klammer = if paare.is_empty() {
            String::new()
        } else {
            format!(" ({})", paare.join(", "))
        };
        let einzug = if name.is_some() { EINRUECKUNG } else { "" };
        let teilzeile = format!("{einzug}part {teil}: {baustein}{klammer}{zeilenende}");

        // Wohin der Baustein kommt: vor die Ebene, aber hinter die Bausteine dieser Datei,
        // die Teile der Menge verwenden.
        let anfang_der_ebene = match name {
            Some(n) => self.finde(Elementart::Baustein, n, None).map_or(0, |p| p.0),
            None => (0..self.stuecke.len())
                .find(|p| lage.auf_ebene(*p))
                .unwrap_or(self.stuecke.len()),
        };
        let mut ort_baustein = lage.kommentare_ueber(anfang_der_ebene).start;
        if name.is_none() {
            for platz in &wandert {
                let Some(zeile) = self
                    .stuecke
                    .get(*platz)
                    .filter(|s| s.schluessel().is_some_and(|k| k.art == Elementart::Teil))
                    .and_then(|s| Teilzeile::lies(&s.text))
                else {
                    continue;
                };
                if let Some(kopf) = self.finde(Elementart::Baustein, &zeile.baustein, None) {
                    ort_baustein = ort_baustein.max(self.ende_von(kopf.0) + 1);
                }
            }
        }
        // Wohin das Teil kommt: hinter die letzte Teilzeile der Ebene, die bleibt; ohne eine
        // hinter ihre letzte Größe oder Auswahl; ohne die dorthin, wo das erste Element der
        // Menge stand.
        let letztes = |arten: &[Elementart]| {
            (0..self.stuecke.len()).rev().find(|p| {
                !entfernt.contains(p)
                    && lage.auf_ebene(*p)
                    && lage.schluessel(*p).is_some_and(|k| arten.contains(&k.art))
            })
        };
        let ort_teil = letztes(&[Elementart::Teil])
            .or_else(|| letztes(&[Elementart::Groesse, Elementart::Auswahl]))
            .map_or_else(
                || {
                    let erstes = wandert
                        .first()
                        .or(gewaehlt.first())
                        .copied()
                        .unwrap_or(ort_baustein);
                    lage.kommentare_ueber(erstes).start
                },
                |p| p + 1,
            )
            .max(ort_baustein);

        // Der neue Text.
        let mut text = String::with_capacity(self.schreibe().len() + block.len());
        let mut gerade_entfernt = false;
        for platz in 0..=self.stuecke.len() {
            if platz == ort_baustein {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push_str(zeilenende);
                }
                text.push_str(&block);
            }
            if platz == ort_teil {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push_str(zeilenende);
                }
                text.push_str(&teilzeile);
                gerade_entfernt = false;
            }
            let Some(stueck) = self.stuecke.get(platz) else {
                break;
            };
            if entfernt.contains(&platz) {
                gerade_entfernt = true;
                continue;
            }
            // Keine doppelte Leerzeile, wo etwas herausgenommen ist.
            let leer = stueck.art == Stueckart::Leerzeile;
            if leer
                && gerade_entfernt
                && (text.is_empty() || text.ends_with("\n\n") || text.ends_with("\n\r\n"))
            {
                continue;
            }
            gerade_entfernt = gerade_entfernt && leer;
            text.push_str(&stueck_text(platz));
        }
        let mut neu = Self {
            stuecke: gliedere(&rohzeilen(&text), None),
            zeilenende,
            bibliothek: self.bibliothek.clone(),
            pfad: self.pfad.clone(),
        };
        // Die Lage auf der Ebene: Zeilen des Gewanderten weg, das Teil in die Mitte.
        let weg: Vec<(Bildart, String)> = gewandert
            .iter()
            .map(|(art, n)| (*art, gefaltet(n).into_owned()))
            .collect();
        neu.entferne_lagezeilen(name, Some(&weg));
        if let Some(ort) = mitte(lagezeilen.iter().map(|(_, _, ort)| *ort)) {
            neu.setze_lage(
                ebene,
                &[Lagewunsch {
                    art: Bildart::Teil,
                    name: &teil,
                    ort,
                }],
            )?;
        }
        let hindernisse = lage.pruefe(&neu, Some(&gefaltet(&baustein)));
        if !hindernisse.is_empty() {
            return Err(Umbaufehler::Verhindert(hindernisse));
        }
        umgeschrieben.sort();
        umgeschrieben.dedup();
        Ok(Zusammengefasst {
            quelltext: neu,
            baustein,
            teil,
            gewandert,
            anschluesse: uebergaben,
            umgeschrieben,
        })
    }

    /// Der Name für den neuen Baustein oder sein Teil: der gewünschte, wenn er gültig und
    /// frei ist, sonst ein Hindernis; ohne Wunsch der nächste freie nach `vorgabe`.
    fn umbauname(
        &self,
        ebene: Option<&str>,
        art: Elementart,
        wunsch: Option<&str>,
        vorgabe: &str,
        lage: &Lage<'_>,
        hindernisse: &mut Vec<Umbauhindernis>,
    ) -> String {
        let Some(wunsch) = wunsch.map(str::trim) else {
            return self
                .freier_name(ebene, art, vorgabe)
                .or_else(|| self.freier_name(ebene, art, "Gruppe"))
                .unwrap_or_else(|| vorgabe.to_owned());
        };
        match self.freier_name(ebene, art, wunsch) {
            Some(frei) if frei == wunsch => {}
            Some(_) => {
                let gefaltet = gefaltet(wunsch);
                let v = &lage.v;
                let eintrag = match art {
                    Elementart::Baustein => v.bausteine.get(gefaltet.as_ref()),
                    _ => v
                        .bereiche
                        .get(lage.bereich)
                        .and_then(|b| b.namen.get(gefaltet.as_ref())),
                };
                hindernisse.push(Umbauhindernis::NameVergeben {
                    name: wunsch.to_owned(),
                    stelle: eintrag.and_then(|e| v.eintraege.get(*e)).map_or(
                        Stelle {
                            datei: Datei::HAUPT,
                            zeile: 1,
                            spalte: 1,
                            laenge: 0,
                        },
                        |e| e.stelle,
                    ),
                });
            }
            None => hindernisse.push(Umbauhindernis::UngueltigerName {
                name: wunsch.to_owned(),
            }),
        }
        wunsch.to_owned()
    }

    /// Löst das Teil `part` der Ebene `ebene` auf: Der Inhalt seines Bausteins tritt an
    /// seine Stelle. Der Quelltext selbst bleibt unverändert; das Ergebnis trägt den neuen
    /// Stand und den Bericht.
    ///
    /// Der Inhalt des Bausteins tritt an die Stelle des Teils. Ein Name bekommt den Namen des
    /// Teils als Vorsatz (`s2_d1`, bei Blöcken `s2 Teilkreis`), wo er auf der Ebene vergeben
    /// ist, sonst bleibt er. Eine übergebene Größe fällt weg, an ihrer Stelle steht überall,
    /// was übergeben war; ihr Bereich und ihre Wertemenge gelten danach nicht mehr, wenn die
    /// Größe außen keine eigenen hat. Anschlüsse werden Größen. Verweise von außen
    /// (`s2.d1`) nennen den neuen Namen. Die Lage des Inhalts kommt in den Abschnitt `layout`
    /// der Ebene, um die Mitte des Teils. Ein Baustein aus einer genutzten Datei wird als
    /// Kopie aufgelöst, seine Datei bleibt unberührt; verwendet er Bausteine aus Dateien, die
    /// diese Datei nicht nutzt, kommen deren `use`-Zeilen dazu.
    ///
    /// # Errors
    /// [`Umbaufehler::Befehl`] für die Ebene und das Teil
    /// ([`Aenderungsfehler::UnbekannterName`], [`Aenderungsfehler::TeilUnlesbar`], …);
    /// [`Umbaufehler::Verhindert`] mit allen Hindernissen.
    #[expect(
        clippy::too_many_lines,
        reason = "ein Durchgang vom Befund zum neuen Text"
    )]
    pub fn loese_auf(&self, ebene: Option<&str>, teil: &str) -> Result<Aufgeloest, Umbaufehler> {
        let lage = Lage::neu(self, ebene)?;
        let name = lage.ebene.as_deref();
        let (platz, zeile) = self.teilzeile(name, teil)?;
        let mut hindernisse = lage.lesefehler();
        let v = &lage.v;
        let teil_gefaltet = gefaltet(teil.trim()).into_owned();
        let teil_geschrieben = v
            .bereiche
            .get(lage.bereich)
            .and_then(|b| b.namen.get(&teil_gefaltet))
            .and_then(|e| v.eintraege.get(*e))
            .map_or_else(|| teil.trim().to_owned(), |e| e.name.clone());
        let teil_eintrag = v
            .bereiche
            .get(lage.bereich)
            .and_then(|b| b.namen.get(&teil_gefaltet))
            .copied();
        // Der Baustein: in dieser Datei oder als Kopie aus einer genutzten.
        let fehlt = || {
            Umbaufehler::Verhindert(vec![Umbauhindernis::BausteinFehlt {
                name: zeile.baustein.clone(),
            }])
        };
        let bereich_hier = v
            .bausteine
            .get(&zeile.baustein)
            .and_then(|e| v.eintraege.get(*e))
            .and_then(|e| match e.info {
                Info::Baustein { bereich } => Some(bereich),
                _ => None,
            })
            .ok_or_else(fehlt)?;
        let datei = v.bereiche.get(bereich_hier).map_or(0, |b| b.datei);
        let eigener_text;
        let fremd;
        let (vb, text_b): (&Verzeichnis, &str) = if datei == 0 {
            eigener_text = self.schreibe();
            (v, &eigener_text)
        } else {
            let pfad = v.dateien().get(datei).ok_or_else(fehlt)?;
            let text = self.bibliothek.get(pfad).ok_or_else(fehlt)?;
            fremd = Verzeichnis::neu(pfad, text, &self.bibliothek);
            (&fremd, text.as_str())
        };
        let bereich_b = vb
            .bereiche
            .iter()
            .position(|b| b.datei == 0 && b.sicht.baustein.as_deref() == Some(&zeile.baustein))
            .ok_or_else(fehlt)?;
        let Some(netz) = vb.bereiche.get(bereich_b) else {
            return Err(fehlt());
        };
        // Die Übergaben: Name innen (gefaltet) und was außen steht.
        let teiltext = self.stuecke.get(platz).map_or("", |s| s.text.as_str());
        let mut uebergeben: HashMap<String, String> = HashMap::new();
        for paar in &zeile.paare {
            if paar.innen.contains('.') {
                hindernisse.push(Umbauhindernis::UebergabeMitPfad {
                    name: paar.innen.clone(),
                });
            }
            if let Some(aussen) = teiltext.get(paar.aussen.0..paar.aussen.1) {
                uebergeben.insert(paar.innen.clone(), aussen.to_owned());
            }
        }
        if !hindernisse.is_empty() {
            return Err(Umbaufehler::Verhindert(hindernisse));
        }
        // Bereiche im Baustein, die enger sind als die der Größen außen.
        let mut bereich_verloren = Vec::new();
        for paar in &zeile.paare {
            let Some(aussen) = uebergeben.get(&paar.innen) else {
                continue;
            };
            let innen = netz
                .namen
                .get(&paar.innen)
                .and_then(|e| vb.eintraege.get(*e));
            let Some((innen, bereich_innen)) =
                innen.and_then(|e| Some((e, vb.groesse(e)?.bereich()?)))
            else {
                continue;
            };
            let bereich_aussen = groesse_am_pfad(v, lage.bereich, aussen).and_then(|g| g.bereich());
            let enger = bereich_aussen.is_none_or(|a| {
                bereich_innen.untere() > a.untere() || bereich_innen.obere() < a.obere()
            });
            if enger {
                bereich_verloren.push(Bereichsverlust {
                    innen: innen.name.clone(),
                    aussen: aussen.trim().to_owned(),
                    bereich_innen,
                    bereich_aussen,
                });
            }
        }
        // Neue Namen: unverändert, wo frei, sonst mit dem Teil als Vorsatz.
        let ebene_b = v.bereiche.get(lage.bereich);
        let mut vergeben: HashSet<String> = ebene_b
            .map(|b| b.namen.keys().cloned().collect())
            .unwrap_or_default();
        vergeben.remove(&teil_gefaltet);
        let mut bloecke_vergeben: HashSet<String> = ebene_b
            .map(|b| b.bloecke.keys().cloned().collect())
            .unwrap_or_default();
        // Je Eintrag des Bausteins sein Text auf der Ebene.
        let mut neuer_name: HashMap<usize, String> = HashMap::new();
        let mut eingesetzt: Vec<(Bildart, String, String)> = Vec::new();
        let mut in_folge: Vec<usize> = netz.namen.values().copied().collect();
        in_folge.sort_unstable();
        for nummer in in_folge {
            let Some(eintrag) = vb.eintraege.get(nummer) else {
                continue;
            };
            let gefalteter = gefaltet(&eintrag.name).into_owned();
            if let Some(aussen) = uebergeben.get(&gefalteter) {
                neuer_name.insert(nummer, aussen.clone());
                continue;
            }
            let neuer = if vergeben.contains(&gefalteter) {
                frei(&format!("{teil_geschrieben}_{}", eintrag.name), &vergeben)
            } else {
                eintrag.name.clone()
            };
            vergeben.insert(gefaltet(&neuer).into_owned());
            let art = match eintrag.info {
                Info::Groesse => Bildart::Groesse,
                Info::Auswahl { katalog: true, .. } => Bildart::Katalog,
                Info::Auswahl { katalog: false, .. } => Bildart::Auswahl,
                _ => Bildart::Teil,
            };
            eingesetzt.push((art, eintrag.name.clone(), neuer.clone()));
            neuer_name.insert(nummer, neuer);
        }
        let mut bloecke: Vec<usize> = netz.bloecke.values().copied().collect();
        bloecke.sort_unstable();
        for nummer in bloecke {
            let Some(eintrag) = vb.eintraege.get(nummer) else {
                continue;
            };
            let gefalteter = gefaltet(&eintrag.name).into_owned();
            let neuer = if bloecke_vergeben.contains(&gefalteter) {
                frei(
                    &format!("{teil_geschrieben} {}", eintrag.name),
                    &bloecke_vergeben,
                )
            } else {
                eintrag.name.clone()
            };
            bloecke_vergeben.insert(gefaltet(&neuer).into_owned());
            eingesetzt.push((Bildart::Block, eintrag.name.clone(), neuer.clone()));
            neuer_name.insert(nummer, neuer);
        }
        // Der Rumpf des Bausteins mit den neuen Namen.
        let (kopf, ende) = netz.zeilen;
        let mut im_rumpf = Ersetzungen::default();
        let von = vb.vorkommen.partition_point(|x| x.stelle.zeile <= kopf);
        for vorkommen in vb.vorkommen.get(von..).unwrap_or_default() {
            if vorkommen.stelle.zeile >= ende {
                break;
            }
            if let Some(neuer) = neuer_name.get(&vorkommen.eintrag)
                && vb
                    .eintraege
                    .get(vorkommen.eintrag)
                    .is_some_and(|e| e.name != *neuer)
            {
                im_rumpf.setze(vorkommen.stelle, vorkommen.stelle.laenge, neuer.clone());
            }
        }
        let rumpf: String = text_b
            .split_inclusive('\n')
            .skip(kopf)
            .take(ende.saturating_sub(kopf + 1))
            .collect();
        let zeilenende = self.zeilenende;
        let mut eingefuegt = String::new();
        let mut lagezeilen: Vec<(Bildart, String, Bildort)> = Vec::new();
        let mut zeile_im_baustein = kopf + 1;
        let stuecke_b = gliedere(&rohzeilen(&rumpf), Some(zeile.baustein.clone()));
        let mut uebersprungen: HashSet<usize> = HashSet::new();
        for (i, stueck) in stuecke_b.iter().enumerate() {
            let fallen = stueck.schluessel().is_some_and(|k| {
                matches!(k.art, Elementart::Bild | Elementart::Symbol)
                    || (matches!(
                        k.art,
                        Elementart::Groesse | Elementart::Auswahl | Elementart::Katalog
                    ) && uebergeben.contains_key(&k.name))
            });
            if fallen {
                // Kommentare direkt darüber gehen mit.
                let mut j = i;
                while j > 0
                    && stuecke_b
                        .get(j - 1)
                        .is_some_and(|s| s.art == Stueckart::Kommentar)
                {
                    j -= 1;
                    uebersprungen.insert(j);
                }
                uebersprungen.insert(i);
            }
        }
        for (i, stueck) in stuecke_b.iter().enumerate() {
            let erste = zeile_im_baustein;
            zeile_im_baustein += stueck.text.matches('\n').count();
            if let Some(k) = stueck.schluessel()
                && k.art == Elementart::Bild
            {
                lagezeilen.extend(stueck.text.lines().skip(1).filter_map(lagezeile));
            }
            if uebersprungen.contains(&i) {
                continue;
            }
            let mut text = im_rumpf.text(erste, &stueck.text);
            if stueck
                .schluessel()
                .is_some_and(|k| k.art == Elementart::Groesse)
                && erstes_wort(text.trim_start()).0 == "port"
            {
                let einzug = text.len() - text.trim_start().len();
                let laenge = erstes_wort(text.trim_start()).0.len();
                text.replace_range(einzug..einzug + laenge, "quantity");
            }
            if !text.ends_with('\n') {
                text.push_str(if stueck.text.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                });
            }
            if name.is_some() {
                eingefuegt.push_str(&text);
            } else {
                ausgerueckt(&text, &mut eingefuegt);
            }
        }
        if zeilenende == "\r\n" && !eingefuegt.contains("\r\n") {
            eingefuegt = eingefuegt.replace('\n', "\r\n");
        } else if zeilenende == "\n" {
            eingefuegt = eingefuegt.replace("\r\n", "\n");
        }
        // Verweise von außen in das Teil: der Pfad wird zum neuen Namen.
        let mut aussen = Ersetzungen::default();
        let mut umgeschrieben: Vec<Stelle> = Vec::new();
        let namen_b: HashMap<String, &String> = netz
            .namen
            .iter()
            .filter_map(|(n, e)| neuer_name.get(e).map(|neu| (n.clone(), neu)))
            .collect();
        // Nachweise im Teil, die eine Frage über den Pfad nennt.
        let bloecke_b: HashMap<String, &String> = netz
            .bloecke
            .iter()
            .filter_map(|(n, e)| neuer_name.get(e).map(|neu| (n.clone(), neu)))
            .collect();
        if let Some(eintrag) = teil_eintrag {
            for nummer in v.vorkommen_von(eintrag) {
                let Some(vorkommen) = v.vorkommen.get(*nummer) else {
                    continue;
                };
                let quelle = lage.stueck_bei(vorkommen.stelle.zeile);
                if vorkommen.festlegung
                    || lage
                        .schluessel(quelle)
                        .is_some_and(|k| k.art == Elementart::Bild)
                {
                    continue;
                }
                let Some(glied) = lage.weitere_glieder(*nummer).into_iter().next() else {
                    continue;
                };
                let Some(neuer) = v.eintraege.get(glied.eintrag).and_then(|e| {
                    let namen = if matches!(e.info, Info::Block { .. }) {
                        &bloecke_b
                    } else {
                        &namen_b
                    };
                    namen.get(gefaltet(&e.name).as_ref())
                }) else {
                    continue;
                };
                aussen.setze(
                    vorkommen.stelle,
                    vorkommen.stelle.laenge + 1 + glied.stelle.laenge,
                    (*neuer).clone(),
                );
                umgeschrieben.push(vorkommen.stelle);
            }
        }
        // Der neue Text: der Rumpf an der Stelle des Teils.
        let mut text = String::with_capacity(self.schreibe().len() + eingefuegt.len());
        for (i, stueck) in self.stuecke.iter().enumerate() {
            if i == platz {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push_str(zeilenende);
                }
                text.push_str(&eingefuegt);
                continue;
            }
            let erste = lage.erste.get(i).copied().unwrap_or(1);
            text.push_str(&aussen.text(erste, &stueck.text));
        }
        let mut neu = Self {
            stuecke: gliedere(&rohzeilen(&text), None),
            zeilenende,
            bibliothek: self.bibliothek.clone(),
            pfad: self.pfad.clone(),
        };
        // Die Lage: der Inhalt um die Mitte des Teils.
        let ort_teil = lage
            .lagezeilen()
            .into_iter()
            .find(|(art, n, _)| *art == Bildart::Teil && *n == teil_gefaltet)
            .map(|(_, _, ort)| ort);
        neu.entferne_lagezeilen(name, Some(&[(Bildart::Teil, teil_gefaltet.clone())]));
        let (dx, dy) = match (ort_teil, mitte(lagezeilen.iter().map(|(_, _, ort)| *ort))) {
            (Some(ziel), Some(mitte)) => (ziel.x - mitte.x, ziel.y - mitte.y),
            _ => (0, 0),
        };
        let wuensche: Vec<(Bildart, &str, Bildort)> = lagezeilen
            .iter()
            .filter_map(|(art, n, ort)| {
                let (_, _, neuer) = eingesetzt
                    .iter()
                    .find(|(a, alt, _)| a == art && gefaltet(alt) == n.as_str())?;
                Some((
                    *art,
                    neuer.as_str(),
                    Bildort {
                        x: ort.x.saturating_add(dx),
                        y: ort.y.saturating_add(dy),
                    },
                ))
            })
            .collect();
        let wuensche: Vec<Lagewunsch<'_>> = wuensche
            .iter()
            .map(|(art, name, ort)| Lagewunsch {
                art: *art,
                name,
                ort: *ort,
            })
            .collect();
        neu.setze_lage(ebene, &wuensche)?;
        richte_bild_aus(&mut neu, name);
        // Bausteine der Teile im Inhalt, die diese Datei noch nicht sieht.
        if datei != 0 {
            let bibliothek = self.bibliothek.clone();
            for nummer in netz.namen.values() {
                let Some(Info::Teil { baustein, .. }) = vb.eintraege.get(*nummer).map(|e| &e.info)
                else {
                    continue;
                };
                let pfad = vb
                    .bausteine
                    .get(baustein)
                    .and_then(|e| vb.eintraege.get(*e))
                    .and_then(|e| match e.info {
                        Info::Baustein { bereich } => vb.bereiche.get(bereich),
                        _ => None,
                    })
                    .and_then(|b| vb.dateien().get(b.datei));
                if let Some(pfad) = pfad
                    && !pfad.is_empty()
                    && *pfad != self.pfad
                    && !neu.nutzt(pfad)
                {
                    neu.fuege_nutze_ein(&relativ(&ordner_von(&self.pfad), pfad), &bibliothek)?;
                }
            }
        }
        let hindernisse = lage.pruefe(&neu, None);
        if !hindernisse.is_empty() {
            return Err(Umbaufehler::Verhindert(hindernisse));
        }
        let baustein_ohne_verwendung = datei == 0
            && !neu.stuecke.iter().any(|s| {
                s.schluessel().is_some_and(|k| k.art == Elementart::Teil)
                    && Teilzeile::lies(&s.text).is_some_and(|z| z.baustein == zeile.baustein)
            });
        umgeschrieben.sort();
        umgeschrieben.dedup();
        Ok(Aufgeloest {
            quelltext: neu,
            eingesetzt,
            umgeschrieben,
            baustein_ohne_verwendung,
            bereich_verloren,
        })
    }
}
