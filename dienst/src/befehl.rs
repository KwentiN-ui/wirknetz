//! Befehle aus dem Bild einer Ebene (GUI Scheibe 2) am Quelltext des Kerns ausführen.
//!
//! Der Dienst setzt keinen Modelltext aus Stücken zusammen, wo der Kern es kann:
//! neue Größen, Blöcke und Nachweise, Entfernen und Umbenennen gehen über die Befehle des
//! `Quelltext`s und über [`wirknetz_kern::umbenennen::benenne_um`]. Nur der Inhalt hinter
//! dem Doppelpunkt eines Blocks (die Leiter der Wissensformen) wird hier geschrieben; der
//! Kern prüft ihn beim Ersetzen. Gespeichert wird in [`crate::Ordner::befehl`], und nur,
//! wenn keine geänderte Datei einen eigenen Fehler hat.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use protokoll::{
    Befehl, Befehlsergebnis, Blockstufe, DateiPfad, Ebenenwahl, Folgevorschlag, Groessenangaben,
};
use wirknetz_kern::ausdruck::{KONSTANTEN, ist_funktionsname};
use wirknetz_kern::bild::Bildart;
use wirknetz_kern::entwurf::{Entwurf, Laufangabe};
use wirknetz_kern::modell::Wissensform;
use wirknetz_kern::quelltext::{
    Aenderungsfehler, Elementart, Platz, Punktaenderung, Quelltext, Teilgroesse, Umbaufehler,
    Umbaunamen,
};
use wirknetz_kern::symbol::{Feldmass, Feldpunkt, Form, Punkte, Symboltext};
use wirknetz_kern::textstelle::Textort;
use wirknetz_kern::verzeichnis::{Auskunft, Verzeichnis};
use wirknetz_kern::{Bereich, Groesse};

use crate::bestand::Bestand;
use crate::lesen::Ordnerquelle;

mod platz;

/// Was ein Befehl ergibt, bevor es gespeichert ist: neue Texte je Datei und was danach
/// gewählt sein soll.
pub(crate) struct Ausgefuehrt {
    pub(crate) texte: Vec<(DateiPfad, String)>,
    pub(crate) waehle: Option<String>,
    /// Ein Satz dazu, leer ohne.
    pub(crate) hinweis: String,
    /// Befehle, die sich danach anbieten.
    pub(crate) angebote: Vec<Folgevorschlag>,
    /// Ein Name, den der Dienst für ein leeres Feld gewählt hat.
    pub(crate) name: Option<String>,
}

/// Der Punkt, den das Einsetzen eines Bausteins mit Beispielpunkt anlegt, wenn die Datei
/// keinen hat.
const BEISPIELPUNKT: &str = "Beispiel";

fn abgelehnt(grund: impl Into<String>) -> Abgewiesen {
    Befehlsergebnis::Abgelehnt {
        grund: grund.into(),
        meldungen: Vec::new(),
        vorschlaege: Vec::new(),
        zeige: Vec::new(),
    }
    .into()
}

/// Ein abgelehnter Befehl, wie er an die Oberfläche geht, und was der Dienst daraus noch
/// anbieten kann.
pub(crate) struct Abgewiesen {
    /// Das Ergebnis für die Oberfläche.
    pub(crate) ergebnis: Befehlsergebnis,
    /// Lehnt der Kern ab, weil eine Größe nicht angelegt ist: ihr Name (aus der Art des
    /// Fehlers, nicht aus dem Satz).
    pub(crate) fehlende_groesse: Option<String>,
}

impl From<Befehlsergebnis> for Abgewiesen {
    fn from(ergebnis: Befehlsergebnis) -> Self {
        Self {
            ergebnis,
            fehlende_groesse: None,
        }
    }
}

fn aus_kern(f: &Aenderungsfehler) -> Abgewiesen {
    let fehlende_groesse = if let Aenderungsfehler::Lesen(l) = f {
        l.ursache.fehlende_groesse().map(str::to_owned)
    } else {
        None
    };
    let Abgewiesen { ergebnis, .. } = abgelehnt(match f {
        Aenderungsfehler::Lesen(l) => t!(
            format!("Das ergäbe einen Fehler: {}", l.ursache),
            format!("That would give an error: {}", l.ursache)
        ),
        Aenderungsfehler::InAndererDatei { datei, .. } => {
            t!(
                format!("Das steht in der genutzten Datei {datei}; dort ändern."),
                format!("That is in the used file {datei}; change it there.")
            )
        }
        anders => {
            let mut s = anders.to_string();
            if let Some(erstes) = s.get(..1) {
                s = erstes.to_uppercase() + s.get(1..).unwrap_or_default();
            }
            s
        }
    });
    Abgewiesen {
        ergebnis,
        fehlende_groesse,
    }
}

/// `art:name` zerlegt, mit der Elementart im Quelltext. `auswahl` meint auch einen Katalog.
fn element(wahl: &str) -> Option<(Elementart, &str)> {
    let (art, name) = wahl.split_once(':')?;
    let art = match art {
        "groesse" => Elementart::Groesse,
        "block" => Elementart::Block,
        "auswahl" => Elementart::Auswahl,
        "teil" => Elementart::Teil,
        "baustein" => Elementart::Baustein,
        "punkt" => Elementart::Punkt,
        "frage" => Elementart::Frage,
        "werkzeug" => Elementart::Werkzeug,
        _ => return None,
    };
    Some((art, name))
}

/// Ein Name für den neuen Baustein, wenn keiner angegeben ist: der des ersten Nachweises
/// in der Auswahl, sonst der des ersten Blocks, mit großem Anfangsbuchstaben; `None`, wenn
/// es keinen gibt oder es den Baustein schon gibt (dann wählt der Kern).
fn namensvorschlag(q: &Quelltext, text: &str, menge: &[(Bildart, &str)]) -> Option<String> {
    let bloecke: Vec<&str> = menge
        .iter()
        .filter(|(a, _)| *a == Bildart::Block)
        .map(|(_, n)| n.trim())
        .collect();
    let ist_nachweis = |name: &str| {
        text.lines().any(|z| {
            z.trim_start()
                .strip_prefix("block")
                .and_then(|r| r.trim_start().split_once(':'))
                .is_some_and(|(n, rest)| {
                    n.trim() == name && ["<", ">", "≤", "≥"].iter().any(|v| rest.contains(v))
                })
        })
    };
    let name = bloecke
        .iter()
        .find(|n| ist_nachweis(n))
        .or_else(|| bloecke.first())?;
    // Blocknamen dürfen Leerzeichen haben, Bausteinnamen nicht: die Wörter mit großem
    // Anfang aneinander ("Nachweis Knicken" wird "Knicken": das Wort Nachweis sagt am
    // Baustein nichts), nur Buchstaben, Ziffern und `_`, vorn ein Buchstabe.
    let mut woerter: Vec<&str> = name.split_whitespace().collect();
    if woerter.len() > 1
        && woerter
            .first()
            .is_some_and(|w| w.eq_ignore_ascii_case("nachweis"))
    {
        woerter.remove(0);
    }
    let gross: String = woerter
        .iter()
        .flat_map(|w| {
            let mut z = w.chars().filter(|c| c.is_alphanumeric() || *c == '_');
            z.next().into_iter().flat_map(char::to_uppercase).chain(z)
        })
        .skip_while(|c| !c.is_alphabetic())
        .collect();
    (!gross.is_empty() && q.finde(Elementart::Baustein, &gross, None).is_none()).then_some(gross)
}

/// Platz eines Elements der Ebene; eine Auswahl darf auch ein Katalog sein.
fn platz(q: &Quelltext, art: Elementart, name: &str, ebene: Option<&str>) -> Option<Platz> {
    // Ein Baustein steht immer oben in der Datei, welche Ebene auch gezeigt ist.
    let ebene = if art == Elementart::Baustein {
        None
    } else {
        ebene
    };
    q.finde(art, name, ebene).or_else(|| {
        (art == Elementart::Auswahl)
            .then(|| q.finde(Elementart::Katalog, name, ebene))
            .flatten()
    })
}

fn bildart(q: &Quelltext, art: Elementart, name: &str, ebene: Option<&str>) -> Option<Bildart> {
    if art == Elementart::Auswahl && q.finde(Elementart::Auswahl, name, ebene).is_none() {
        return Some(Bildart::Katalog);
    }
    if art == Elementart::Werkzeug {
        let platz = q.finde(art, name, ebene)?;
        return q.stuecke().get(platz.nummer())?.bildart();
    }
    Bildart::von_elementart(art)
}

/// Erste Zeile (ab 1) des Stücks an `platz`.
fn erste_zeile(q: &Quelltext, platz: Platz) -> usize {
    q.stuecke()
        .iter()
        .take(platz.nummer())
        .map(|s| s.text().matches('\n').count())
        .sum::<usize>()
        + 1
}

/// Einrückung des Elements an `platz`.
fn einzug(q: &Quelltext, platz: Platz) -> String {
    q.stueck(platz).map_or_else(String::new, |s| {
        let t = s.text();
        t.get(..t.len() - t.trim_start_matches([' ', '\t']).len())
            .unwrap_or_default()
            .to_owned()
    })
}

/// Der Platz des Blocks `block` (einer Gruppe oder eines einzeiligen Blocks) auf der Ebene.
fn gruppenplatz(q: &Quelltext, block: &str, ebene: Option<&str>) -> Result<Platz, Abgewiesen> {
    q.finde(Elementart::Block, block, ebene).ok_or_else(|| {
        abgelehnt(t!(
            format!("Kein Block „{block}“ auf dieser Ebene"),
            format!("No block “{block}” on this level")
        ))
    })
}

/// Der Text nach dem Doppelpunkt der Kopfzeile eines Blocks, ohne Kommentar.
fn blockrest(q: &Quelltext, platz: Platz) -> Option<String> {
    let erste = q.stueck(platz)?.text().lines().next()?;
    let ohne = erste.split('#').next().unwrap_or_default();
    Some(ohne.split_once(':')?.1.trim().to_owned())
}

/// Bereich `a..b` aus Text; eine Seite darf fehlen (`0..`, `..50`).
fn bereich(text: &str) -> Result<Option<Bereich>, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let zahl = |s: &str| -> Result<Option<f64>, String> {
        if s.trim().is_empty() {
            return Ok(None);
        }
        protokoll::dezimalpunkt(s.trim())
            .trim()
            .parse::<f64>()
            .map(Some)
            .map_err(|_| {
                t!(
                    format!("„{}“ ist keine Zahl", s.trim()),
                    format!("“{}” is not a number", s.trim())
                )
            })
    };
    let form = || {
        t!(
            "Bereich bitte als „von..bis“ schreiben, z. B. 0.02..0.1; eine Seite darf fehlen \
             (0.. oder ..50)",
            "Please write the range as “from..to”, e.g. 0.02..0.1; one side may be left out \
             (0.. or ..50)"
        )
        .to_owned()
    };
    let (a, b) = t.split_once("..").ok_or_else(form)?;
    Bereich::aus_grenzen(zahl(a)?, zahl(b)?)
        .ok_or_else(form)?
        .map(Some)
        .map_err(|f| f.to_string())
}

/// Eine Größe des Kerns aus den Angaben, mit Name `name`.
fn groesse(name: &str, a: &Groessenangaben, im_baustein: bool) -> Result<Groesse, String> {
    let einheit = if a.einheit.trim().is_empty() {
        "1"
    } else {
        a.einheit.trim()
    };
    let mut g = Groesse::neu(name.trim(), einheit).mit_anschluss(a.anschluss && im_baustein);
    if let Some(b) = bereich(&a.bereich)? {
        g = g.mit_bereich(b);
    }
    let beschreibung = a.beschreibung.trim().replace('"', "'");
    if !beschreibung.is_empty() {
        g = g.mit_beschreibung(beschreibung);
    }
    Ok(g)
}

/// Die Datei, die die geteilte Zeit anbietet, und ihr Name dort.
const ZEITDATEI: &str = "@std/time.wn";
const ZEIT: &str = "Time";

/// Ein Verlauf über `Time`, den das Modell noch nicht kennt: Die Datei holt die Zeit aus
/// `@std/time.wn` (K9 C3). Der Satz für den Hinweis, wenn eine Zeile dazukam.
fn hole_zeit(
    q: &mut Quelltext,
    ebene: Option<&str>,
    lauf: &protokoll::Laufrolle,
    wurzel: &Ordnerquelle<'_>,
) -> Result<Option<String>, Abgewiesen> {
    let protokoll::Laufrolle::Verlauf { lauf } = lauf else {
        return Ok(None);
    };
    if lauf.trim() != ZEIT || q.finde(Elementart::Groesse, ZEIT, ebene).is_some() {
        return Ok(None);
    }
    let geholt = q
        .hole_import(ZEITDATEI, ZEIT, wurzel)
        .map_err(|f| aus_kern(&f))?;
    Ok(geholt.map(|n| {
        t!(
            format!(
                "Dazu holt die Zeile import \"{n}\" am Dateianfang die gemeinsame Zeit {ZEIT}."
            ),
            format!(
                "The line import \"{n}\" at the start of the file now gets the shared time {ZEIT}."
            )
        )
    }))
}

/// Der Entwurf einer Größe mit ihrer Rolle für Verläufe: Eine Laufgröße braucht beide
/// Grenzen, ein Verlauf den Namen seiner Laufgröße.
fn groessenentwurf(g: Groesse, lauf: &protokoll::Laufrolle) -> Result<Entwurf, String> {
    Ok(match lauf {
        protokoll::Laufrolle::Keine => Entwurf::Groesse(g),
        protokoll::Laufrolle::Laufgroesse { von, bis } => {
            if von.trim().is_empty() || bis.trim().is_empty() {
                return Err(t!(
                    "Eine Laufgröße braucht beide Grenzen, z. B. 0 und T",
                    "A domain needs both bounds, e.g. 0 and T"
                )
                .to_owned());
            }
            Entwurf::Lauf {
                groesse: g,
                angabe: Laufangabe::Laufgroesse {
                    von: von.trim().to_owned(),
                    bis: bis.trim().to_owned(),
                },
            }
        }
        protokoll::Laufrolle::Geteilt => Entwurf::Lauf {
            groesse: g,
            angabe: Laufangabe::Geteilt,
        },
        protokoll::Laufrolle::Verlauf { lauf } => {
            if lauf.trim().is_empty() {
                return Err(t!(
                    "Ein Verlauf braucht seine Laufgröße",
                    "A field needs its domain"
                )
                .to_owned());
            }
            Entwurf::Lauf {
                groesse: g,
                angabe: Laufangabe::Feld {
                    lauf: lauf.trim().to_owned(),
                },
            }
        }
    })
}

/// Der erste Name einer Formel, der eine Größe sein kann: keine Funktion (`der(`, `sin(`)
/// und keine Konstante.
fn erste_groesse(formel: &str) -> String {
    let mut rest = formel;
    loop {
        rest = rest.trim_start_matches(|c: char| !c.is_alphabetic());
        if rest.is_empty() {
            return String::new();
        }
        let laenge = rest
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let (name, danach) = rest.split_at(laenge);
        let funktion = danach.trim_start().starts_with('(') && ist_funktionsname(name);
        if !funktion && !KONSTANTEN.contains(&name) {
            return name.to_owned();
        }
        rest = danach;
    }
}

/// Eine neue Laufgröße darf als Grenze eine Größe nennen, die es noch nicht gibt
/// (`0..t_max` als erstes Element einer Datei): Sie entsteht mit der Einheit der
/// Laufgröße, damit man im Bild nicht erst die Grenze und dann die Laufgröße anlegen muss.
fn grenzgroessen_anlegen(
    q: &mut Quelltext,
    ebene: Option<&str>,
    lauf: &str,
    angaben: &Groessenangaben,
    im_baustein: bool,
) -> Result<(), Abgewiesen> {
    let protokoll::Laufrolle::Laufgroesse { von, bis } = &angaben.lauf else {
        return Ok(());
    };
    let ist_name = |t: &str| {
        let mut z = t.chars();
        z.next().is_some_and(char::is_alphabetic) && z.all(|c| c.is_alphanumeric() || c == '_')
    };
    for (grenze, unten) in [(von.trim(), true), (bis.trim(), false)] {
        if !ist_name(grenze)
            || KONSTANTEN.contains(&grenze)
            || grenze == lauf
            || q.finde(Elementart::Groesse, grenze, ebene).is_some()
        {
            continue;
        }
        let neu = Groessenangaben {
            name: grenze.to_owned(),
            einheit: angaben.einheit.clone(),
            bereich: String::new(),
            beschreibung: if unten {
                t!(format!("Anfang von {lauf}"), format!("Start of {lauf}"))
            } else {
                t!(format!("Ende von {lauf}"), format!("End of {lauf}"))
            },
            // Im Baustein ist die Grenze ein Anschluss: Außen legt man sie fest.
            anschluss: im_baustein,
            lauf: protokoll::Laufrolle::Keine,
            menge: None,
        };
        let g = groesse(grenze, &neu, im_baustein).map_err(abgelehnt)?;
        q.fuege_entwurf_ein(ebene, &Entwurf::Groesse(g))
            .map_err(|f| aus_kern(&f))?;
    }
    Ok(())
}

/// Was sich für eine fehlende Größe `fehlt` aus dem abgewiesenen `befehl` eindeutig ablesen
/// lässt, damit das Formular „Größe anlegen“ es schon trägt: Einheit und Beschreibung (leer,
/// wo nichts eindeutig ist).
///
/// - Grenze einer Laufgröße (`von`/`bis` ist genau dieser Name): die Einheit der Laufgröße.
/// - Seite eines Nachweises (`a <= fehlt` oder `fehlt <= a`, `a` eine Größe): die Einheit
///   von `a`.
pub(crate) fn vorbelegung(
    bestand: &Bestand,
    datei: &DateiPfad,
    ebene: &Ebenenwahl,
    befehl: &Befehl,
    fehlt: &str,
) -> (String, String) {
    let liste: Vec<&Befehl> = match befehl {
        Befehl::Mehrere(v) => v.iter().collect(),
        b => vec![b],
    };
    for b in liste {
        match b {
            Befehl::GroesseAendern { name, angaben } => {
                if let Some(v) = grenzvorbelegung(name, angaben, fehlt) {
                    return v;
                }
            }
            Befehl::GroesseAnlegen { angaben, .. } => {
                if let Some(v) = grenzvorbelegung(&angaben.name, angaben, fehlt) {
                    return v;
                }
            }
            Befehl::NachweisAnlegen { links, rechts, .. } => {
                let (links, rechts) = (links.trim(), rechts.trim());
                let (andere, ist_grenze) = if rechts == fehlt {
                    (links, true)
                } else if links == fehlt {
                    (rechts, false)
                } else {
                    continue;
                };
                let texte = bestand.texte();
                let Some(text) = texte.get(datei).copied() else {
                    continue;
                };
                let wurzel = Ordnerquelle {
                    ordner: "",
                    texte: &texte,
                };
                let q = Quelltext::lies_in(datei.als_str(), text, &wurzel);
                let ebene = match ebene {
                    Ebenenwahl::Oberste => None,
                    Ebenenwahl::Baustein(b) => Some(b.als_str()),
                };
                if let Some(e) = groessen_einheit(&q, ebene, andere) {
                    let beschreibung = if ist_grenze {
                        t!(
                            format!("Grenze für {andere}"),
                            format!("Limit for {andere}")
                        )
                    } else {
                        String::new()
                    };
                    return (e, beschreibung);
                }
            }
            _ => {}
        }
    }
    (String::new(), String::new())
}

/// Ist `fehlt` genau eine Grenze der Laufgröße `lauf`: ihre Einheit und „Anfang/Ende von …“.
fn grenzvorbelegung(
    lauf: &str,
    angaben: &Groessenangaben,
    fehlt: &str,
) -> Option<(String, String)> {
    let protokoll::Laufrolle::Laufgroesse { von, bis } = &angaben.lauf else {
        return None;
    };
    let beschreibung = if von.trim() == fehlt {
        t!(format!("Anfang von {lauf}"), format!("Start of {lauf}"))
    } else if bis.trim() == fehlt {
        t!(format!("Ende von {lauf}"), format!("End of {lauf}"))
    } else {
        return None;
    };
    Some((angaben.einheit.trim().to_owned(), beschreibung))
}

/// Die Einheit der Größe `name` an der Ebene (leer heißt einheitenlos).
fn groessen_einheit(q: &Quelltext, ebene: Option<&str>, name: &str) -> Option<String> {
    let gelesen = q.modell();
    let modell = gelesen.modell.as_ref()?;
    let e = match ebene {
        None => modell.groesse(modell.groesse_id(name)?)?.einheit(),
        Some(b) => {
            let baustein = modell.baustein(modell.baustein_id(b)?)?;
            let netz = baustein.beschreibung();
            netz.groesse(netz.groesse_id(name)?)?.einheit()
        }
    };
    Some(e.to_owned())
}

/// Die Blöcke der obersten Ebene, die `groesse` nennen (ohne Katalogspalten).
fn nutzer_der_groesse(q: &Quelltext, groesse: &str) -> Vec<String> {
    let Some(m) = q.modell().modell else {
        return Vec::new();
    };
    let Some(g) = m.groesse_id(groesse) else {
        return Vec::new();
    };
    m.bloecke()
        .iter()
        .filter(|(id, b)| m.katalog_von(*id).is_none() && b.ports().contains(&g))
        .map(|(_, b)| b.name().to_owned())
        .collect()
}

/// Die Punkte der obersten Ebene, die `groesse` setzen.
fn punkte_mit_wert(q: &Quelltext, groesse: &str) -> Vec<String> {
    let Some(m) = q.modell().modell else {
        return Vec::new();
    };
    let Some(g) = m.groesse_id(groesse) else {
        return Vec::new();
    };
    m.punkte()
        .iter()
        .filter(|p| p.wert(g).is_some())
        .map(|p| p.name().to_owned())
        .collect()
}

/// Die Punkte, die die Tabelle `tabelle` selbst wählen.
fn punkte_mit_wahl(q: &Quelltext, tabelle: &str) -> Vec<String> {
    let Some(m) = q.modell().modell else {
        return Vec::new();
    };
    let Some(a) = m.auswahl_id(tabelle) else {
        return Vec::new();
    };
    m.punkte()
        .iter()
        .filter(|p| p.wahl(a).is_some())
        .map(|p| p.name().to_owned())
        .collect()
}

/// Zeilennamen sind seit Kern M25 jeder Text ohne Anführungszeichen und Zeilenumbruch
/// (6204, 8.8, IPE 200); der Kern schreibt die Anführungszeichen selbst. Die Ablehnung nennt
/// die Regel. Leer heißt: Den Namen wählt der Dienst.
fn zeilenname_pruefen(wunsch: &str) -> Result<(), Abgewiesen> {
    if wunsch.is_empty() || wirknetz_kern::zeilenname::ist_zeilenname(wunsch) {
        return Ok(());
    }
    Err(abgelehnt(t!(
        format!(
            "„{wunsch}“ geht als Zeilenname nicht: Ein Zeilenname darf alles enthalten außer Anführungszeichen und Zeilenumbrüchen"
        ),
        format!(
            "“{wunsch}” does not work as a row name: a row name may contain anything except quotes and line breaks"
        )
    )))
}

/// „A“, „A und B“, „A, B und C“.
fn liste_und(namen: &[String]) -> String {
    match namen {
        [] => String::new(),
        [a] => a.clone(),
        [anfang @ .., letzter] => {
            format!("{} {} {letzter}", anfang.join(", "), t!("und", "and"))
        }
    }
}

/// Ersetzt den Inhalt des Blocks `name` durch `inhalt`, Kopf und Einzug bleiben.
fn setze_inhalt(
    q: &mut Quelltext,
    ebene: Option<&str>,
    name: &str,
    inhalt: &str,
) -> Result<(), Abgewiesen> {
    let p = q.finde(Elementart::Block, name, ebene).ok_or_else(|| {
        abgelehnt(t!(
            format!("Kein Block „{name}“ auf dieser Ebene"),
            format!("No block “{name}” on this level")
        ))
    })?;
    let kopf = q
        .stueck(p)
        .and_then(|s| s.text().lines().next())
        .and_then(|z| z.split_once(':'))
        .map_or_else(|| format!("block {name}"), |(k, _)| k.trim().to_owned());
    let text = format!("{}{kopf}: {}", einzug(q, p), inhalt.trim());
    q.ersetze(p, &text).map_err(|f| aus_kern(&f))
}

/// Ort im Text des Namens eines Elements (in seiner ersten Zeile, hinter dem ersten Wort).
/// Benennt den Namen an `ort` im Text der Datei `datei` in allen Dateien des Ordners um.
/// `None`, wenn dort kein Name steht, den das Verzeichnis kennt.
fn umbenennen_an(
    texte: &BTreeMap<&DateiPfad, &str>,
    datei: &DateiPfad,
    text: &str,
    ort: Textort,
    neu: &str,
) -> Option<Result<Vec<(DateiPfad, String)>, Abgewiesen>> {
    let wurzel = Ordnerquelle { ordner: "", texte };
    let verzeichnis = Verzeichnis::neu(datei.als_str(), text, &wurzel);
    let Auskunft::Name(auskunft) = verzeichnis.auskunft(ort) else {
        return None;
    };
    let alle: BTreeMap<String, String> = texte
        .iter()
        .map(|(p, t)| (p.als_str().to_owned(), (*t).to_owned()))
        .collect();
    Some(
        wirknetz_kern::umbenennen::benenne_um(&alle, &auskunft.ziel, neu)
            .map_err(|f| abgelehnt(f.to_string().trim_end_matches([';', ' ']).to_owned()))
            .and_then(|umbenannt| {
                umbenannt
                    .dateien
                    .into_iter()
                    .map(|d| {
                        DateiPfad::neu(&d.pfad)
                            .map(|p| (p, d.text))
                            .map_err(|f| abgelehnt(f.to_string()))
                    })
                    .collect()
            }),
    )
}

fn namensort(q: &Quelltext, p: Platz, name: &str) -> Option<Textort> {
    let zeile = q.stueck(p)?.text().lines().next()?;
    let wort_ende = {
        let ohne = zeile.trim_start();
        let lead = zeile.len() - ohne.len();
        lead + ohne.find(char::is_whitespace)?
    };
    let rest = zeile.get(wort_ende..)?;
    let im_rest = rest.find(name.trim())?;
    let byte = wort_ende + im_rest;
    Some(Textort {
        zeile: erste_zeile(q, p),
        spalte: zeile.get(..byte)?.chars().count() + 1,
    })
}

/// Führt `befehl` an der Ebene `ebene` der Datei `datei` aus; [`Befehl::Mehrere`] Schritt
/// für Schritt auf den Texten des vorigen Schritts.
pub(crate) fn fuehre_aus(
    bestand: &Bestand,
    datei: &DateiPfad,
    ebene: &Ebenenwahl,
    befehl: &Befehl,
) -> Result<Ausgefuehrt, Abgewiesen> {
    let start = bestand.texte();
    let liste: Vec<&Befehl> = match befehl {
        Befehl::Mehrere(v) => v.iter().collect(),
        b => vec![b],
    };
    let mut geaendert: BTreeMap<DateiPfad, String> = BTreeMap::new();
    let mut waehle = None;
    let mut hinweise: Vec<String> = Vec::new();
    let mut angebote = Vec::new();
    let mut name = None;
    for b in liste {
        let schritt = {
            let mut sicht = start.clone();
            for (p, t) in &geaendert {
                sicht.insert(p, t.as_str());
            }
            eins(&sicht, datei, ebene, b)?
        };
        geaendert.extend(schritt.texte);
        if schritt.waehle.is_some() {
            waehle = schritt.waehle;
        }
        if schritt.name.is_some() {
            name = schritt.name;
        }
        if !schritt.hinweis.is_empty() {
            hinweise.push(schritt.hinweis);
        }
        angebote.extend(schritt.angebote);
    }
    Ok(Ausgefuehrt {
        texte: geaendert.into_iter().collect(),
        waehle,
        hinweis: hinweise.join(" "),
        angebote,
        name,
    })
}

/// Ein Befehl auf den Texten `texte` des Ordners.
#[expect(clippy::too_many_lines, reason = "ein Abschnitt je Befehl")]
fn eins(
    texte: &BTreeMap<&DateiPfad, &str>,
    datei: &DateiPfad,
    ebene: &Ebenenwahl,
    befehl: &Befehl,
) -> Result<Ausgefuehrt, Abgewiesen> {
    let text = texte.get(datei).copied().ok_or_else(|| {
        abgelehnt(t!(
            format!("{datei} ist nicht lesbar"),
            format!("{datei} is not readable")
        ))
    })?;
    // Ab der Wurzel des Ordners gelesen: `import` mit `..` und neue `import`-Zeilen gehen
    // dann über Unterordner hinweg, ein Kreis wird erkannt.
    let wurzel = Ordnerquelle { ordner: "", texte };
    let mut q = Quelltext::lies_in(datei.als_str(), text, &wurzel);
    let ebene_wahl = ebene;
    let ebene: Option<&str> = match ebene {
        Ebenenwahl::Oberste => None,
        Ebenenwahl::Baustein(b) => Some(b.als_str()),
    };
    let im_baustein = ebene.is_some();
    let einzeln = |q: Quelltext, waehle: Option<String>| Ausgefuehrt {
        texte: vec![(datei.clone(), q.schreibe())],
        waehle,
        hinweis: String::new(),
        angebote: Vec::new(),
        name: None,
    };
    match befehl {
        Befehl::GroesseAnlegen { angaben } => {
            let wunsch = if angaben.name.trim().is_empty() {
                "x"
            } else {
                angaben.name.trim()
            };
            let name = q
                .freier_name(ebene, Elementart::Groesse, wunsch)
                .ok_or_else(|| {
                    abgelehnt(t!(
                        format!("„{wunsch}“ ist kein gültiger Name"),
                        format!("“{wunsch}” is not a valid name")
                    ))
                })?;
            let g = groesse(&name, angaben, im_baustein).map_err(abgelehnt)?;
            let entwurf = groessenentwurf(g, &angaben.lauf).map_err(abgelehnt)?;
            grenzgroessen_anlegen(&mut q, ebene, &name, angaben, im_baustein)?;
            let zeit = hole_zeit(&mut q, ebene, &angaben.lauf, &wurzel)?;
            q.fuege_entwurf_ein(ebene, &entwurf)
                .map_err(|f| aus_kern(&f))?;
            let mut a = einzeln(q, Some(format!("groesse:{name}")));
            a.hinweis = zeit.unwrap_or_default();
            Ok(a)
        }
        Befehl::BlockAnlegen { name, groessen } => {
            // Ohne Größen ein leerer Block (`depends` ohne Liste): Größen, Formel und Name
            // kommen danach in den Eigenschaften.
            let name = if name.trim().is_empty() {
                // Vorgabe aus den Größen, damit nicht jeder Block gleich heißt.
                [
                    (!groessen.is_empty()).then(|| {
                        t!(
                            format!("Zusammenhang {}", groessen.join(" ")),
                            format!("Relation {}", groessen.join(" "))
                        )
                    }),
                    Some(t!("Zusammenhang", "Relation").to_owned()),
                ]
                .into_iter()
                .flatten()
                .find_map(|w| q.freier_name(ebene, Elementart::Block, &w))
                .ok_or_else(|| {
                    abgelehnt(t!(
                        "Kein freier Name für den Block",
                        "No free name for the block"
                    ))
                })?
            } else {
                let wunsch = name.trim();
                q.freier_name(ebene, Elementart::Block, wunsch)
                    .ok_or_else(|| {
                        abgelehnt(t!(
                            format!("„{wunsch}“ ist kein gültiger Blockname"),
                            format!("“{wunsch}” is not a valid block name")
                        ))
                    })?
            };
            let entwurf = Entwurf::Abhaengigkeit {
                name: name.clone(),
                groessen: groessen.clone(),
            };
            q.fuege_entwurf_ein(ebene, &entwurf)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{name}"))))
        }
        Befehl::NachweisAnlegen {
            name,
            links,
            rechts,
        } => {
            let name = if name.trim().is_empty() {
                // Vorgabe aus der Beschreibung der Größe, sonst aus ihrem Namen.
                let beschreibung = alte_beschreibung(&q, ebene, links);
                [
                    beschreibung.map(|b| t!(format!("Nachweis {b}"), format!("Check {b}"))),
                    Some(t!(format!("Nachweis {links}"), format!("Check {links}"))),
                    Some(t!("Nachweis", "Check").to_owned()),
                ]
                .into_iter()
                .flatten()
                .find_map(|w| q.freier_name(ebene, Elementart::Block, &w))
                .ok_or_else(|| {
                    abgelehnt(t!(
                        "Kein freier Name für den Nachweis",
                        "No free name for the check"
                    ))
                })?
            } else {
                let wunsch = name.trim();
                q.freier_name(ebene, Elementart::Block, wunsch)
                    .ok_or_else(|| {
                        abgelehnt(t!(
                            format!("„{wunsch}“ ist kein gültiger Blockname"),
                            format!("“{wunsch}” is not a valid block name")
                        ))
                    })?
            };
            let entwurf = Entwurf::Nachweis {
                name: name.clone(),
                links: links.clone(),
                rechts: rechts.clone(),
            };
            q.fuege_entwurf_ein(ebene, &entwurf)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{name}"))))
        }
        Befehl::FormelblockAnlegen { name, formel } => {
            let formel = formel.trim();
            if formel.is_empty() {
                return Err(abgelehnt(t!(
                    "Der Block braucht eine Formel, z. B. v = der(x)",
                    "The block needs a formula, e.g. v = der(x)"
                )));
            }
            let name = if name.trim().is_empty() {
                // Vorgabe: die Beschreibung der ersten Größe (links), sonst ihr Name.
                let erste = erste_groesse(formel);
                let beschreibung = alte_beschreibung(&q, ebene, &erste);
                [
                    beschreibung,
                    (!erste.is_empty())
                        .then(|| t!(format!("Zusammenhang {erste}"), format!("Relation {erste}"))),
                    Some(t!("Zusammenhang", "Relation").to_owned()),
                ]
                .into_iter()
                .flatten()
                .find_map(|w| q.freier_name(ebene, Elementart::Block, &w))
                .ok_or_else(|| {
                    abgelehnt(t!(
                        "Kein freier Name für den Block",
                        "No free name for the block"
                    ))
                })?
            } else {
                let wunsch = name.trim();
                q.freier_name(ebene, Elementart::Block, wunsch)
                    .ok_or_else(|| {
                        abgelehnt(t!(
                            format!("„{wunsch}“ ist kein gültiger Blockname"),
                            format!("“{wunsch}” is not a valid block name")
                        ))
                    })?
            };
            let entwurf = Entwurf::Formel {
                name: name.clone(),
                formel: formel.to_owned(),
            };
            q.fuege_entwurf_ein(ebene, &entwurf)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{name}"))))
        }
        Befehl::RandbedingungAnlegen {
            feld,
            ordnung,
            stelle,
            rechts,
            neu,
        } => {
            let feld = feld.trim();
            let stelle = stelle.trim();
            let rechts = rechts.trim();
            if feld.is_empty() || stelle.is_empty() || rechts.is_empty() {
                return Err(abgelehnt(t!(
                    "Die Bedingung braucht eine Stelle und eine rechte Seite",
                    "The condition needs a position and a right-hand side"
                )));
            }
            let links = randstelle(feld, *ordnung, stelle);
            // Eine neue Größe rechts bekommt die Bedingung als Kurzform ihrer Zeile:
            // `quantity x0 [m] = x(0)` statt eines eigenen Blocks.
            if let Some(angaben) = neu {
                let wunsch = angaben.name.trim();
                let name = q
                    .freier_name(ebene, Elementart::Groesse, wunsch)
                    .ok_or_else(|| {
                        abgelehnt(t!(
                            format!("„{wunsch}“ ist kein gültiger Name"),
                            format!("“{wunsch}” is not a valid name")
                        ))
                    })?;
                let g = groesse(&name, angaben, im_baustein).map_err(abgelehnt)?;
                q.fuege_entwurf_ein(ebene, &Entwurf::Groesse(g))
                    .map_err(|f| aus_kern(&f))?;
                let p = q.finde(Elementart::Groesse, &name, ebene).ok_or_else(|| {
                    abgelehnt(t!(
                        format!("Die neue Größe „{name}“ fehlt"),
                        format!("The new quantity “{name}” is missing")
                    ))
                })?;
                q.setze_groessenformel(p, Some(&links))
                    .map_err(|f| aus_kern(&f))?;
                return Ok(einzeln(q, Some(format!("groesse:{feld}"))));
            }
            let block = [
                t!(format!("Rand {links}"), format!("Boundary {links}")),
                t!(format!("Rand {feld}"), format!("Boundary {feld}")),
                t!("Randbedingung", "Boundary condition").to_owned(),
            ]
            .into_iter()
            .find_map(|w| q.freier_name(ebene, Elementart::Block, &w))
            .ok_or_else(|| {
                abgelehnt(t!(
                    "Kein freier Name für den Block",
                    "No free name for the block"
                ))
            })?;
            let entwurf = Entwurf::Formel {
                name: block,
                formel: format!("{links} = {rechts}"),
            };
            q.fuege_entwurf_ein(ebene, &entwurf)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("groesse:{feld}"))))
        }
        Befehl::Verbinden {
            block,
            groesse,
            loesen,
        } => {
            let p = q.finde(Elementart::Block, block, ebene).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Kein Block „{block}“ auf dieser Ebene"),
                    format!("No block “{block}” on this level")
                ))
            })?;
            let form = q
                .blockinhalt(p)
                .map_or(Wissensform::Verlauf, |b| b.wissensform);
            let rest = blockrest(&q, p).unwrap_or_default();
            let stufe = (form != Wissensform::Verlauf)
                .then(|| Blockstufe::aus_text(&rest))
                .flatten();
            let Some(stufe) = stufe else {
                return Err(abgelehnt(t!(
                    format!(
                        "„{block}“ hat eine Formel: Welche Größen er verbindet, sagt die Formel. In den Eigenschaften die Formel ändern."
                    ),
                    format!(
                        "“{block}” has a formula: the formula says which quantities it connects. Change the formula in the properties."
                    )
                )));
            };
            let Some(neu) = stufe.verbunden(groesse, *loesen) else {
                return Err(Befehlsergebnis::Unveraendert.into());
            };
            setze_inhalt(&mut q, ebene, block, &neu.text())?;
            Ok(einzeln(q, Some(format!("block:{block}"))))
        }
        Befehl::Inhalt { block, stufe } => {
            // Ohne Größen (etwa beim Senken einer Formel): die Größen des Blocks nehmen.
            let stufe = if stufe.groessen().is_empty() {
                let alle = block_groessen(&q, ebene, block).unwrap_or_default();
                match stufe {
                    Blockstufe::Abhaengigkeit(_) => Blockstufe::Abhaengigkeit(alle),
                    Blockstufe::Waage { .. } => {
                        let (l, r) = alle.split_at(alle.len().min(1));
                        Blockstufe::Waage {
                            links: l.to_vec(),
                            rechts: r.to_vec(),
                        }
                    }
                    Blockstufe::Staerke(_) => {
                        Blockstufe::Staerke(alle.into_iter().map(|g| (g, 1.0)).collect())
                    }
                    Blockstufe::Text(t) => Blockstufe::Text(t.clone()),
                }
            } else {
                stufe.clone()
            };
            let inhalt = stufe.text();
            if inhalt.is_empty() {
                return Err(abgelehnt(t!(
                    "Der Inhalt des Blocks ist leer",
                    "The block's content is empty"
                )));
            }
            setze_inhalt(&mut q, ebene, block, &inhalt)?;
            Ok(einzeln(q, Some(format!("block:{block}"))))
        }
        Befehl::Blocktext { block, text } => {
            let p = q.finde(Elementart::Block, block, ebene).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Kein Block „{block}“ auf dieser Ebene"),
                    format!("No block “{block}” on this level")
                ))
            })?;
            let text = ohne_einzug(text);
            if text.trim().is_empty() {
                return Err(abgelehnt(t!(
                    "Der Text des Blocks ist leer",
                    "The block's text is empty"
                )));
            }
            let neu = eingerueckt(&text, &einzug(&q, p));
            q.ersetze(p, &neu).map_err(|f| aus_kern(&f))?;
            let name = blockname_im_kopf(&text).unwrap_or(block);
            Ok(einzeln(q, Some(format!("block:{name}"))))
        }
        Befehl::ZeileEinfuegen {
            block,
            an,
            name,
            inhalt,
        } => {
            let p = gruppenplatz(&q, block, ebene)?;
            // Ein einzeiliger Block wird dabei zum Block mit mehreren Zeilen.
            let (p, an) = if let Ok(zeilen) = q.gruppenzeilen(p) {
                (p, (*an).min(zeilen.len()))
            } else {
                q.block_mehrzeilig(p).map_err(|f| aus_kern(&f))?;
                (gruppenplatz(&q, block, ebene)?, 1)
            };
            q.fuege_gruppenzeile_ein(p, an, name.as_deref(), inhalt)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{block}"))))
        }
        Befehl::ZeileAendern {
            block,
            nummer,
            name,
            inhalt,
        } => {
            let p = gruppenplatz(&q, block, ebene)?;
            q.setze_gruppenzeile(p, *nummer, name.as_deref(), inhalt)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{block}"))))
        }
        Befehl::ZeileEntfernen { block, nummer } => {
            let p = gruppenplatz(&q, block, ebene)?;
            q.entferne_gruppenzeile(p, *nummer)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{block}"))))
        }
        Befehl::ZeileVerschieben { block, von, nach } => {
            let p = gruppenplatz(&q, block, ebene)?;
            q.verschiebe_gruppenzeile(p, *von, *nach)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{block}"))))
        }
        Befehl::BloeckeZusammenfassen { bloecke, name } => {
            let mut plaetze = Vec::new();
            for b in bloecke {
                plaetze.push(gruppenplatz(&q, b, ebene)?);
            }
            q.fasse_bloecke_zusammen(&plaetze, name)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{}", name.trim()))))
        }
        Befehl::GruppeAufteilen { block } => {
            let p = gruppenplatz(&q, block, ebene)?;
            q.teile_gruppe_auf(p).map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, None))
        }
        Befehl::ZeileHerausloesen { block, nummer } => {
            let p = gruppenplatz(&q, block, ebene)?;
            q.loese_zeile_heraus(p, *nummer).map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, None))
        }
        Befehl::Auswahltext { auswahl, text } => {
            let p = platz(&q, Elementart::Auswahl, auswahl, ebene).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Keine Auswahl „{auswahl}“ auf dieser Ebene"),
                    format!("No choice “{auswahl}” on this level")
                ))
            })?;
            let text = text.trim_end();
            let kopf = text
                .lines()
                .map(str::trim_start)
                .find(|z| !z.is_empty() && !z.starts_with('#'))
                .unwrap_or_default();
            let wort = kopf.split_whitespace().next().unwrap_or_default();
            if wort != "variants" {
                return Err(abgelehnt(t!(
                    "Der Text muss mit variants beginnen, z. B.: variants Werkstoff: Re [MPa]",
                    "The text must start with variants, e.g.: variants Material: Re [MPa]"
                )));
            }
            let neu = eingerueckt(text, &einzug(&q, p));
            q.ersetze(p, &neu).map_err(|f| aus_kern(&f))?;
            // `variants Name: …` oder ohne Spalten `variants Name`.
            let name = kopf
                .split_once(char::is_whitespace)
                .map(|(_, r)| r.split(':').next().unwrap_or_default().trim())
                .filter(|n| !n.is_empty())
                .unwrap_or(auswahl);
            Ok(einzeln(q, Some(format!("auswahl:{name}"))))
        }
        Befehl::GroesseAendern { name, angaben }
            if q.finde(Elementart::Groesse, name, ebene).is_none()
                && q.tabelle_der_groesse(name, ebene).is_some() =>
        {
            // Die Größe steht im Kopf einer Tabelle: dort ändert sich ihr Eintrag.
            let alt_menge = match &angaben.menge {
                Some(m) => Some(kern_wertemenge(m)),
                None => alte_wertemenge(&q, ebene, name),
            };
            let mut g = groesse(name, angaben, im_baustein).map_err(abgelehnt)?;
            if let Some(m) = alt_menge {
                g = g.mit_wertemenge(m);
            }
            let entwurf = groessenentwurf(g, &angaben.lauf).map_err(abgelehnt)?;
            let text = entwurf.text();
            let eintrag = text.strip_prefix("quantity ").unwrap_or(&text);
            q.ersetze_kopfgroesse(ebene, name, eintrag)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("groesse:{name}"))))
        }
        Befehl::GroesseAendern { name, angaben } => {
            let p = q.finde(Elementart::Groesse, name, ebene).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Keine Größe „{name}“ auf dieser Ebene"),
                    format!("No quantity “{name}” on this level")
                ))
            })?;
            let alt_menge = match &angaben.menge {
                Some(m) => Some(kern_wertemenge(m)),
                None => alte_wertemenge(&q, ebene, name),
            };
            let mut g = groesse(name, angaben, im_baustein).map_err(abgelehnt)?;
            if let Some(m) = alt_menge {
                g = g.mit_wertemenge(m);
            }
            // Eine Beschreibung je Sprache: nur die Sprache der Oberfläche ändern.
            let alt = q.stueck(p).and_then(|s| {
                wirknetz_kern::mehrsprachig::in_zeile(
                    s.text().split('#').next().unwrap_or_default(),
                )
            });
            if let Some(alt @ wirknetz_kern::mehrsprachig::Beschreibung::Je(_)) = alt {
                let text = angaben.beschreibung.trim().replace('"', "'");
                if !text.is_empty() {
                    g = g.mit_beschreibung(alt.mit(wirknetz_sprache::jetzt(), &text));
                }
            }
            let entwurf = groessenentwurf(g, &angaben.lauf).map_err(abgelehnt)?;
            let text = format!("{}{}", einzug(&q, p), entwurf.text());
            // Erst ersetzen, dann die Zeit holen: Eine neue `import`-Zeile verschiebt die
            // Plätze.
            let zeit_rolle = angaben.lauf.clone();
            // Die Formel der Kurzform bleibt stehen.
            let formel = q.groessenformel(p).map(str::to_owned);
            if formel.is_some() {
                let mut neu = q.clone();
                neu.ersetze(p, &text)
                    .and_then(|()| neu.setze_groessenformel(p, formel.as_deref()))
                    .map_err(|f| aus_kern(&f))?;
                q = neu;
            } else {
                q.ersetze(p, &text).map_err(|f| aus_kern(&f))?;
            }
            let zeit = hole_zeit(&mut q, ebene, &zeit_rolle, &wurzel)?;
            let mut a = einzeln(q, Some(format!("groesse:{name}")));
            a.hinweis = zeit.unwrap_or_default();
            Ok(a)
        }
        Befehl::Groessenformel { name, formel } => {
            let p = q.finde(Elementart::Groesse, name, ebene).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Keine Größe „{name}“ auf dieser Ebene"),
                    format!("No quantity “{name}” on this level")
                ))
            })?;
            let formel = formel.trim();
            let formel = formel.strip_prefix('=').unwrap_or(formel).trim();
            q.setze_groessenformel(p, Some(formel).filter(|f| !f.is_empty()))
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("groesse:{name}"))))
        }
        Befehl::FormelAlsBlock { groesse } => {
            let p = q
                .finde(Elementart::Groesse, groesse, ebene)
                .ok_or_else(|| {
                    abgelehnt(t!(
                        format!("Keine Größe „{groesse}“ auf dieser Ebene"),
                        format!("No quantity “{groesse}” on this level")
                    ))
                })?;
            q.formel_als_block(p).map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("block:{groesse}"))))
        }
        Befehl::BlockAlsFormel { block } => {
            let p = q.finde(Elementart::Block, block, ebene).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Kein Block „{block}“ auf dieser Ebene"),
                    format!("No block “{block}” on this level")
                ))
            })?;
            q.block_als_formel(p).map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("groesse:{block}"))))
        }
        Befehl::Umbenennen { element: e, neu } => {
            let (art, name) = element(e)
                .ok_or_else(|| abgelehnt(t!("Unbekanntes Element", "Unknown element")))?;
            let p = platz(&q, art, name, ebene).ok_or_else(|| {
                abgelehnt(t!(
                    format!("„{name}“ steht nicht auf dieser Ebene"),
                    format!("“{name}” is not on this level")
                ))
            })?;
            let ort = namensort(&q, p, name).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Den Namen „{name}“ finde ich nicht"),
                    format!("I cannot find the name “{name}”")
                ))
            })?;
            let neue = umbenennen_an(texte, datei, text, ort, neu).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Den Namen „{name}“ finde ich nicht"),
                    format!("I cannot find the name “{name}”")
                ))
            })??;
            let art_wort = e.split_once(':').map_or("groesse", |(a, _)| a);
            Ok(Ausgefuehrt {
                texte: neue,
                waehle: Some(format!("{art_wort}:{}", neu.trim())),
                hinweis: String::new(),
                angebote: Vec::new(),
                name: None,
            })
        }
        Befehl::UmbenennenAn { zeile, spalte, neu } => {
            let ort = Textort {
                zeile: *zeile,
                spalte: *spalte,
            };
            let neue = umbenennen_an(texte, datei, text, ort, neu).ok_or_else(|| {
                abgelehnt(t!(
                    "An dieser Stelle steht kein Name, den ich umbenennen kann",
                    "There is no name here that I can rename"
                ))
            })??;
            Ok(Ausgefuehrt {
                texte: neue,
                waehle: None,
                hinweis: String::new(),
                angebote: Vec::new(),
                name: None,
            })
        }
        Befehl::Werkzeug { werkzeug, befehl } => {
            // Neue Achseneinheiten: lehnt ab, was die Skizze danach nicht mehr lesen kann
            // (Maße in der alten Einheit, Bogen bei zwei Einheiten), mit dem Satz des Kerns.
            let vorher = matches!(
                befehl,
                protokoll::Werkzeugbefehl::Eigen(protokoll::Werkzeugeigen::Skizze(
                    protokoll::Skizzenbefehl::Einheiten { .. }
                ))
            )
            .then(|| q.modell().fehler.len());
            crate::werkzeug::fuehre_aus(&mut q, werkzeug, befehl).map_err(|f| aus_kern(&f))?;
            if let Some(vorher) = vorher {
                let danach = q.modell().fehler;
                if danach.len() > vorher {
                    let grund = danach.last().map(|f| f.ursache.to_string());
                    return Err(abgelehnt(t!(
                        format!(
                            "Mit diesen Einheiten ließe sich die Skizze nicht mehr lesen: {}",
                            grund.clone().unwrap_or_default()
                        ),
                        format!(
                            "The sketch could no longer be read with these units: {}",
                            grund.unwrap_or_default()
                        )
                    )));
                }
            }
            Ok(einzeln(q, None))
        }
        Befehl::WerkzeugAnlegen { art, name } => {
            let name = crate::werkzeug::lege_an(&mut q, *art, name).map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("werkzeug:{name}"))))
        }
        Befehl::WerkzeugKopieren { werkzeug } => {
            let name = q.kopiere_werkzeug(werkzeug).map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("werkzeug:{name}"))))
        }
        Befehl::PlatzSetzen(_)
        | Befehl::Drehen(_)
        | Befehl::Spiegeln(_)
        | Befehl::PlatzFreigeben(_)
        | Befehl::PlatzFesthalten(_) => {
            let waehle = platz::fuehre_aus(&mut q, texte, datei, ebene_wahl, befehl)?;
            Ok(einzeln(q, waehle))
        }
        Befehl::Entfernen(liste) => {
            // Eine Größe, die ein Block benutzt, der bleibt: sagen, welche Blöcke es sind.
            let mut nutzer: Vec<String> = Vec::new();
            let mut benutzte: Vec<&str> = Vec::new();
            for e in liste {
                if let Some((Elementart::Groesse, name)) = element(e) {
                    let bleiben: Vec<String> = groessen_nutzer(&q, ebene, name)
                        .into_iter()
                        .filter(|b| !liste.contains(&format!("block:{b}")))
                        .collect();
                    if !bleiben.is_empty() {
                        benutzte.push(name);
                    }
                    for b in bleiben {
                        if !nutzer.contains(&b) {
                            nutzer.push(b);
                        }
                    }
                }
            }
            if !nutzer.is_empty() {
                let mut alle = liste.clone();
                alle.extend(nutzer.iter().map(|b| format!("block:{b}")));
                return Err(Befehlsergebnis::Abgelehnt {
                    grund: t!(
                        format!(
                            "{} {} in {} benutzt.",
                            aufzaehlung(&benutzte),
                            if benutzte.len() == 1 {
                                t!("wird", "is")
                            } else {
                                t!("werden", "are")
                            },
                            aufzaehlung(&nutzer.iter().map(String::as_str).collect::<Vec<_>>())
                        ),
                        format!(
                            "{} {} used in {}.",
                            aufzaehlung(&benutzte),
                            if benutzte.len() == 1 {
                                t!("wird", "is")
                            } else {
                                t!("werden", "are")
                            },
                            aufzaehlung(&nutzer.iter().map(String::as_str).collect::<Vec<_>>())
                        )
                    ),
                    meldungen: Vec::new(),
                    vorschlaege: vec![Folgevorschlag {
                        text: if nutzer.len() == 1 {
                            t!(
                                "mit diesem Block entfernen",
                                "remove together with this block"
                            )
                            .to_owned()
                        } else {
                            t!(
                                "mit diesen Blöcken entfernen",
                                "remove together with these blocks"
                            )
                            .to_owned()
                        },
                        befehl: Befehl::Entfernen(alle),
                    }],
                    zeige: nutzer.iter().map(|b| format!("block:{b}")).collect(),
                }
                .into());
            }
            // Ein Teil, das eine Formel nennt, die bleibt: sagen, welche es sind.
            let mut formeln: Vec<String> = Vec::new();
            let mut genannte: Vec<&str> = Vec::new();
            for e in liste {
                if let Some((Elementart::Teil, name)) = element(e) {
                    let bleiben: Vec<String> = q
                        .nennende_formeln(ebene, name)
                        .into_iter()
                        .map(|(art, n)| match art {
                            Elementart::Groesse => format!("groesse:{n}"),
                            _ => format!("block:{n}"),
                        })
                        .filter(|w| !liste.contains(w))
                        .collect();
                    if !bleiben.is_empty() {
                        genannte.push(name);
                    }
                    for b in bleiben {
                        if !formeln.contains(&b) {
                            formeln.push(b);
                        }
                    }
                }
            }
            if !formeln.is_empty() {
                let namen: Vec<&str> = formeln
                    .iter()
                    .map(|w| w.split_once(':').map_or(w.as_str(), |(_, n)| n))
                    .collect();
                let (f, t) = (aufzaehlung(&namen), aufzaehlung(&genannte));
                let mut alle = liste.clone();
                alle.extend(formeln.iter().cloned());
                return Err(Befehlsergebnis::Abgelehnt {
                    grund: t!(
                        format!("Die Formel von {f} nennt {t}: erst die Formel ändern oder sie mit entfernen."),
                        format!("The formula of {f} names {t}: change the formula first or remove it as well.")
                    ),
                    meldungen: Vec::new(),
                    vorschlaege: vec![Folgevorschlag {
                        text: t!("mit entfernen", "remove together").to_owned(),
                        befehl: Befehl::Entfernen(alle),
                    }],
                    zeige: formeln,
                }
                .into());
            }
            let mut mit = wirknetz_kern::quelltext::Mitgenommen::default();
            for e in liste {
                let Some((art, name)) = element(e) else {
                    continue;
                };
                if matches!(
                    art,
                    Elementart::Teil
                        | Elementart::Groesse
                        | Elementart::Auswahl
                        | Elementart::Katalog
                ) && platz(&q, art, name, ebene).is_some()
                {
                    let m = q.entferne_verweise(ebene, name);
                    mit.uebergaben.extend(m.uebergaben);
                    mit.punktwerte.extend(m.punktwerte);
                    mit.frageeintraege.extend(m.frageeintraege);
                }
                let Some(p) = platz(&q, art, name, ebene) else {
                    continue;
                };
                q.entferne(p).map_err(|f| aus_kern(&f))?;
            }
            let mut a = einzeln(q, None);
            if !mit.ist_leer() {
                a.hinweis = mitgenommen_satz(&mit);
            }
            Ok(a)
        }
        Befehl::Anschluss { groessen, an } => {
            if !im_baustein && *an {
                return Err(abgelehnt(t!(
                    "Anschlüsse gibt es nur in einem Baustein: Sie zeigen, was ein Teil nach außen anbietet.",
                    "Ports exist only in a component: they show what a part offers to the outside."
                )));
            }
            let mut erste = None;
            for name in groessen {
                let p = q.finde(Elementart::Groesse, name, ebene).ok_or_else(|| {
                    abgelehnt(t!(
                        format!("Keine Größe „{name}“ auf dieser Ebene"),
                        format!("No quantity “{name}” on this level")
                    ))
                })?;
                q.setze_anschluss(p, *an).map_err(|f| aus_kern(&f))?;
                erste.get_or_insert_with(|| format!("groesse:{name}"));
            }
            Ok(einzeln(q, erste))
        }
        Befehl::AnschlussAnlegen {
            art,
            name,
            datei: artdatei,
        } => {
            if !im_baustein {
                return Err(abgelehnt(t!(
                    format!(
                        "Ein Anschluss der Art {art} gehört in einen Baustein: Öffne dessen Ebene (oder lege mit „+ Block“ und „Zu Baustein“ einen an) und setze ihn dort ein."
                    ),
                    format!(
                        "A connector of kind {art} belongs in a component: open its level (or make one with “+ Block” and “To component”) and insert it there."
                    )
                )));
            }
            let wunsch = name.trim();
            let name = if wunsch.is_empty() {
                ('a'..='z')
                    .map(String::from)
                    .find(|n| {
                        q.freier_name(ebene, Elementart::Groesse, n).as_deref() == Some(n.as_str())
                    })
                    .unwrap_or_else(|| "p".to_owned())
            } else {
                wunsch.to_owned()
            };
            let name = q
                .freier_name(ebene, Elementart::Groesse, &name)
                .ok_or_else(|| {
                    abgelehnt(t!(
                        format!("„{name}“ ist kein gültiger Name"),
                        format!("“{name}” is not a valid name")
                    ))
                })?;
            let wurzel = Ordnerquelle { ordner: "", texte };
            let entwurf = Entwurf::Anschluss {
                name: name.clone(),
                art: art.clone(),
            };
            let ziel = artdatei.as_ref().unwrap_or(datei);
            let eingesetzt = q
                .fuege_teil_ein(ebene, &entwurf, ziel.als_str(), &wurzel)
                .map_err(|f| aus_kern(&f))?;
            let mut a = einzeln(q, None);
            let mut saetze = vec![t!(
                format!(
                    "{name} ist ein Anschluss der Art {art}, ein Platz am Rand jedes Teils. Seine Glieder heißen {name}.… und stehen in den Formeln des Bausteins zur Verfügung."
                ),
                format!(
                    "{name} is a connector of kind {art}, a place at the edge of every part. Its members are called {name}.… and can be used in the component's formulas."
                )
            )];
            if let Some(n) = eingesetzt.nutze {
                saetze.push(t!(
                    format!("Dazu holt die Zeile import \"{n}\" am Dateianfang die Art {art}."),
                    format!(
                        "The line import \"{n}\" at the start of the file now gets kind {art}."
                    )
                ));
            }
            a.hinweis = saetze.join(" ");
            Ok(a)
        }
        Befehl::TeilAnlegen {
            baustein,
            name,
            gleichnamige,
            datei: bausteindatei,
            beispiel_in,
            platz: ablage,
        } => {
            if ebene == Some(baustein.as_str()) {
                return Err(abgelehnt(t!(
                    "Ein Baustein kann sich nicht selbst enthalten.",
                    "A component cannot contain itself."
                )));
            }
            let wurzel = Ordnerquelle { ordner: "", texte };
            // Die Anschlüsse des Bausteins und sein erster Beispielpunkt: aus dieser Datei
            // oder aus seiner.
            let (anschluesse, beispiel): (Vec<String>, Option<wirknetz_kern::Beispielpunkt>) = {
                let fremd = bausteindatei.as_ref().filter(|d| *d != datei).map(|d| {
                    let text = texte.get(d).copied().unwrap_or_default();
                    Quelltext::lies_in(d.als_str(), text, &wurzel)
                });
                let gelesen = fremd.as_ref().unwrap_or(&q).modell();
                let modell = gelesen.modell.as_ref().ok_or_else(|| {
                    abgelehnt(t!(
                        "Die Datei des Bausteins hat einen Fehler; erst den beheben",
                        "The component's file has an error; fix that first"
                    ))
                })?;
                let b = modell
                    .baustein_id(baustein)
                    .and_then(|id| modell.baustein(id))
                    .ok_or_else(|| {
                        abgelehnt(t!(
                            format!("Keinen Baustein „{baustein}“ gefunden"),
                            format!("No component “{baustein}” found")
                        ))
                    })?;
                (
                    b.anschluesse().map(|(_, g)| g.name().to_owned()).collect(),
                    b.beispiele().first().cloned(),
                )
            };
            let uebergaben: Vec<(String, String)> = if *gleichnamige {
                anschluesse
                    .into_iter()
                    .filter(|n| q.finde(Elementart::Groesse, n, ebene).is_some())
                    .map(|n| (n.clone(), n))
                    .collect()
            } else {
                Vec::new()
            };
            let wunsch = if name.trim().is_empty() {
                teilname_aus(baustein)
            } else {
                name.trim().to_owned()
            };
            let name = q
                .freier_name(ebene, Elementart::Teil, &wunsch)
                .ok_or_else(|| {
                    abgelehnt(t!(
                        format!("„{wunsch}“ ist kein gültiger Name"),
                        format!("“{wunsch}” is not a valid name")
                    ))
                })?;
            let gebunden_innen: Vec<String> = uebergaben.iter().map(|(i, _)| i.clone()).collect();
            // Leer: der erste Punkt der Datei, ohne Punkt einer namens `Beispiel`.
            let beispiel_in = beispiel_in.as_deref().map(str::trim).map(|p| {
                if p.is_empty() {
                    q.modell()
                        .modell
                        .and_then(|m| m.punkte().first().map(|p| p.name().to_owned()))
                        .unwrap_or_else(|| BEISPIELPUNKT.to_owned())
                } else {
                    p.to_owned()
                }
            });
            let entwurf = Entwurf::Teil {
                name: name.clone(),
                baustein: baustein.clone(),
                uebergaben,
            };
            let ziel = bausteindatei.as_ref().unwrap_or(datei);
            let eingesetzt = q
                .fuege_teil_ein(ebene, &entwurf, ziel.als_str(), &wurzel)
                .map_err(|f| aus_kern(&f))?;
            if let Some((x, y)) = ablage
                && let Some(teil) = q.finde(Elementart::Teil, &name, ebene)
            {
                let ort = wirknetz_kern::metadaten::Platz {
                    x: i64::from(*x),
                    y: i64::from(*y),
                }
                .gerastert();
                q.setze_bildplatz(teil, ort).map_err(|f| aus_kern(&f))?;
            }
            let beispiel = match (beispiel_in.as_deref(), beispiel) {
                (Some(punkt), Some(mut beispiel)) if ebene.is_none() => {
                    // Übergebene Größen hängen an der Ebene: Ihr Wert gehört nicht dem Teil.
                    let (frei, gebunden): (Vec<_>, Vec<_>) = beispiel
                        .werte
                        .into_iter()
                        .partition(|w| !gebunden_innen.contains(&w.name));
                    beispiel.werte = frei;
                    let u = q
                        .uebernimm_beispiel(punkt, &name, &beispiel)
                        .map_err(|f| aus_kern(&f))?;
                    let mut aus: Vec<String> = gebunden
                        .into_iter()
                        .map(|w| format!("{name}.{}", w.name))
                        .collect();
                    aus.extend(u.uebersprungen);
                    Some((punkt.to_owned(), u.angelegt, aus))
                }
                _ => None,
            };
            let mut a = einzeln(q, Some(format!("teil:{name}")));
            let mut saetze: Vec<String> = Vec::new();
            if let Some(n) = eingesetzt.nutze {
                saetze.push(t!(
                    format!(
                        "Dazu holt die Zeile import \"{n}\" am Dateianfang den Baustein {baustein}."
                    ),
                    format!(
                        "The line import \"{n}\" at the start of the file now gets component {baustein}."
                    )
                ));
            }
            if let Some((punkt, angelegt, aus)) = beispiel {
                saetze.push(if angelegt {
                    t!(
                        format!("Die Beispielwerte stehen im neuen Punkt {punkt}."),
                        format!("The example values are in the new point {punkt}.")
                    )
                } else {
                    t!(
                        format!("Die Beispielwerte stehen im Punkt {punkt}."),
                        format!("The example values are in point {punkt}.")
                    )
                });
                if !aus.is_empty() {
                    let liste = aus.join(", ");
                    saetze.push(t!(
                        format!("Ohne Beispielwert, weil schon belegt oder übergeben: {liste}."),
                        format!("No example value, as already set or passed: {liste}.")
                    ));
                }
            }
            a.hinweis = saetze.join(" ");
            Ok(a)
        }
        Befehl::Uebergabe {
            teil,
            innen,
            aussen,
        } => {
            let v = q
                .verbinde(ebene, teil, innen, aussen)
                .map_err(|f| aus_kern(&f))?;
            let angebot = v
                .vorher
                .as_deref()
                .and_then(|alt| entfernen_angebot(&q, ebene, alt));
            let mut a = einzeln(q, Some(format!("teil:{teil}")));
            if let Some(vorher) = v.vorher {
                a.hinweis = t!(
                    format!("{teil}.{innen} hing vorher an {vorher}."),
                    format!("{teil}.{innen} was attached to {vorher} before.")
                );
            }
            a.angebote.extend(angebot);
            Ok(a)
        }
        Befehl::TeileVerbinden {
            a: (ta, ga),
            b: (tb, gb),
        } => {
            let v = q
                .verbinde_teile(
                    ebene,
                    Teilgroesse {
                        teil: ta,
                        groesse: ga,
                    },
                    Teilgroesse {
                        teil: tb,
                        groesse: gb,
                    },
                )
                .map_err(|f| aus_kern(&f))?;
            let groesse = v.groesse.clone();
            let mut a = einzeln(q, Some(format!("groesse:{groesse}")));
            a.hinweis = match (v.angelegt.is_some(), v.ersetzt) {
                (true, _) => t!(
                    format!("Neue Größe {groesse} verbindet beide."),
                    format!("New quantity {groesse} connects both.")
                ),
                (false, Some(alt)) => {
                    t!(
                        format!("{tb}.{gb} hängt jetzt an {groesse} statt an {alt}."),
                        format!("{tb}.{gb} is now attached to {groesse} instead of {alt}.")
                    )
                }
                (false, None) => t!(
                    format!("Beide hängen an {groesse}."),
                    format!("Both are attached to {groesse}.")
                ),
            };
            Ok(a)
        }
        Befehl::UebergabeNeu { teil, innen } => {
            let angaben = teilgroesse_angaben(&q, ebene, teil, innen).ok_or_else(|| {
                abgelehnt(t!(
                    format!("„{innen}“ ist keine Größe im Baustein von {teil}"),
                    format!("“{innen}” is not a quantity in the component of {teil}")
                ))
            })?;
            let name = q
                .freier_name(ebene, Elementart::Groesse, innen)
                .ok_or_else(|| {
                    abgelehnt(t!(
                        format!("„{innen}“ ist kein gültiger Name"),
                        format!("“{innen}” is not a valid name")
                    ))
                })?;
            let mut angaben = angaben;
            if name != innen.trim() && !angaben.beschreibung.is_empty() {
                // Zwei herausgeführte Größen gleicher Herkunft sollen sich unterscheiden.
                angaben.beschreibung = format!("{} {teil}", angaben.beschreibung);
            }
            let g = groesse(&name, &angaben, false).map_err(abgelehnt)?;
            q.fuege_entwurf_ein(ebene, &Entwurf::Groesse(g))
                .map_err(|f| aus_kern(&f))?;
            let v = q
                .verbinde(ebene, teil, innen, &name)
                .map_err(|f| aus_kern(&f))?;
            let angebot = v
                .vorher
                .as_deref()
                .and_then(|alt| entfernen_angebot(&q, ebene, alt));
            let mut a = einzeln(q, Some(format!("groesse:{name}")));
            a.hinweis = t!(
                format!("Neue Größe {name} = {teil}.{innen}."),
                format!("New quantity {name} = {teil}.{innen}.")
            );
            if let Some(vorher) = v.vorher {
                let _ = t!(
                    write!(
                        a.hinweis,
                        " Vorher hing {teil}.{innen} an {vorher}; diese Verbindung ist gelöst."
                    ),
                    write!(
                        a.hinweis,
                        " Before, {teil}.{innen} was attached to {vorher}; that connection is released."
                    )
                );
            }
            a.angebote.extend(angebot);
            Ok(a)
        }
        Befehl::Trennen { teil, innen } => {
            let g = q.trenne(ebene, teil, innen).map_err(|f| aus_kern(&f))?;
            let mut a = einzeln(q, Some(format!("teil:{teil}")));
            if g.ohne_verwendung {
                a.hinweis = t!(
                    format!("{} wird jetzt nirgends mehr benutzt.", g.aussen),
                    format!("{} is no longer used anywhere.", g.aussen)
                );
                a.angebote.push(Folgevorschlag {
                    text: format!("{} entfernen", g.aussen),
                    befehl: Befehl::Entfernen(vec![format!("groesse:{}", g.aussen)]),
                });
            }
            Ok(a)
        }
        Befehl::Zusammenfassen {
            elemente,
            baustein,
            teil,
        } => {
            let mut menge: Vec<(Bildart, &str)> = Vec::with_capacity(elemente.len());
            for e in elemente {
                let Some((art, name)) = element(e) else {
                    continue;
                };
                let Some(bild) = bildart(&q, art, name, ebene) else {
                    continue;
                };
                menge.push((bild, name));
            }
            let leer = |t: &str| (!t.trim().is_empty()).then(|| t.trim().to_owned());
            let teil = leer(teil);
            let gegeben = leer(baustein);
            let vorschlag = gegeben
                .is_none()
                .then(|| namensvorschlag(&q, text, &menge))
                .flatten();
            let mit = |name: Option<&str>| {
                q.fasse_zusammen(
                    ebene,
                    &menge,
                    Umbaunamen {
                        baustein: name,
                        teil: teil.as_deref(),
                    },
                )
            };
            // Scheitert es nur am vorgeschlagenen Namen, wählt der Kern selbst.
            let z = match (gegeben.as_deref(), vorschlag.as_deref()) {
                (Some(g), _) => mit(Some(g)),
                (None, Some(v)) => mit(Some(v)).or_else(|_| mit(None)),
                (None, None) => mit(None),
            }
            .map_err(|f| aus_umbau(&f))?;
            let baustein = Some(z.baustein.clone());
            let draussen: Vec<&str> = menge
                .iter()
                .map(|(_, n)| n.trim())
                .filter(|n| !z.gewandert.iter().any(|(_, g)| g == n))
                .collect();
            // Eine Angabe je Zeile, mit den Namen, die dort jetzt über das Teil führen.
            let mut je_zeile: Vec<(usize, Vec<String>)> = Vec::new();
            for st in &z.umgeschrieben {
                let zeile = text.lines().nth(st.zeile.saturating_sub(1)).unwrap_or("");
                let name: String = zeile
                    .chars()
                    .skip(st.spalte.saturating_sub(1))
                    .take(st.laenge)
                    .collect();
                match je_zeile.iter_mut().find(|(z, _)| *z == st.zeile) {
                    Some((_, namen)) => {
                        if !name.is_empty() && !namen.contains(&name) {
                            namen.push(name);
                        }
                    }
                    None => je_zeile.push((
                        st.zeile,
                        [name].into_iter().filter(|n| !n.is_empty()).collect(),
                    )),
                }
            }
            let stellen: Vec<String> = je_zeile
                .iter()
                .map(|(nr, namen)| {
                    let zeile = text.lines().nth(nr.saturating_sub(1)).unwrap_or("");
                    let kopf: Vec<&str> = zeile
                        .split(|c: char| c.is_whitespace() || c == ':')
                        .filter(|w| !w.is_empty())
                        .take(2)
                        .collect();
                    if namen.is_empty() {
                        t!(
                            format!("Zeile {nr} ({})", kopf.join(" ")),
                            format!("Line {nr} ({})", kopf.join(" "))
                        )
                    } else {
                        t!(
                            format!("Zeile {nr} ({}): {}", kopf.join(" "), namen.join(", ")),
                            format!("Line {nr} ({}): {}", kopf.join(" "), namen.join(", "))
                        )
                    }
                })
                .collect();
            let mut satz = zusammengefasst_satz(
                &z.baustein,
                &z.teil,
                z.gewandert.len(),
                &z.anschluesse,
                &stellen,
            );
            // Viele Anschlüsse (U3): sagen, welche Größe dazugewählt welche spart.
            if z.anschluesse.len() >= VIELE_ANSCHLUESSE {
                let sparen = anschluesse_sparen(&q, ebene, &menge, &z, baustein.as_deref());
                if !sparen.is_empty() {
                    let liste: Vec<String> = sparen
                        .iter()
                        .map(|(g, n)| format!("{g} ({n} weniger)"))
                        .collect();
                    let _ = t!(
                        write!(
                            satz,
                            " Viele Anschlüsse; dazugewählt sparen welche: {}.",
                            liste.join(", ")
                        ),
                        write!(
                            satz,
                            " Many ports; selecting these too would save some: {}.",
                            liste.join(", ")
                        )
                    );
                }
            }
            if !draussen.is_empty() {
                let _ = t!(
                    write!(
                        satz,
                        " {} {} auf der Ebene, weil außerhalb der Auswahl benutzt; das Teil bekommt sie übergeben.",
                        aufzaehlung(&draussen),
                        if draussen.len() == 1 {
                            t!("bleibt", "stays")
                        } else {
                            t!("bleiben", "stay")
                        },
                    ),
                    write!(
                        satz,
                        " {} {} on the level because used outside the selection; the part gets them handed over.",
                        aufzaehlung(&draussen),
                        if draussen.len() == 1 {
                            t!("bleibt", "stays")
                        } else {
                            t!("bleiben", "stay")
                        },
                    )
                );
            }
            let mut a = einzeln(z.quelltext, Some(format!("teil:{}", z.teil)));
            a.hinweis = satz;
            a.name = gegeben.is_none().then_some(z.baustein);
            Ok(a)
        }
        Befehl::Aufloesen { teil } => {
            // Der Baustein des Teils, für das Angebot, ihn danach zu entfernen.
            let baustein_name = text.lines().find_map(|z| {
                let rest = z.trim_start().strip_prefix("teil")?.trim_start();
                let (name, rest) = rest.split_once(':')?;
                (name.trim() == teil.trim()).then(|| {
                    rest.split(['(', '#'])
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_owned()
                })
            });
            let g = q.loese_auf(ebene, teil).map_err(|f| aus_umbau(&f))?;
            let mut a = einzeln(g.quelltext, None);
            a.hinweis = aufgeloest_satz(
                teil,
                &g.eingesetzt,
                g.umgeschrieben.len(),
                &g.bereich_verloren,
            );
            if g.baustein_ohne_verwendung {
                a.hinweis.push_str(t!(
                    " Der Baustein wird in dieser Datei nicht mehr verwendet; er bleibt stehen.",
                    " The component is no longer used in this file; it stays."
                ));
                if let Some(b) = baustein_name.filter(|b| !b.is_empty()) {
                    a.angebote.push(Folgevorschlag {
                        text: t!(
                            format!("Baustein {b} entfernen"),
                            format!("Remove component {b}")
                        ),
                        befehl: Befehl::Entfernen(vec![format!("baustein:{b}")]),
                    });
                }
            }
            Ok(a)
        }
        Befehl::Symbol(bild) => {
            let Some(baustein) = ebene else {
                return Err(abgelehnt(t!(
                    "Ein Symbol gehört zu einem Baustein: erst seine Ebene öffnen.",
                    "A symbol belongs to a component: open its level first."
                )));
            };
            let formen = symbolformen(&bild.formen).map_err(abgelehnt)?;
            let mut plaetze = Vec::with_capacity(bild.plaetze.len());
            for (name, (x, y)) in &bild.plaetze {
                let ort = Feldpunkt::neu(*x, *y).ok_or_else(|| {
                    abgelehnt(t!(
                        format!("Der Platz von {name} liegt außerhalb des Felds"),
                        format!("The place of {name} lies outside the field")
                    ))
                })?;
                plaetze.push((name.as_str(), ort));
            }
            q.setze_symbol(baustein, &formen, &plaetze)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, None))
        }
        Befehl::Katalog(a) => katalog_aendern(&mut q, texte, datei, text, ebene, a),
        Befehl::PunktWerte { punkt, aenderungen } => {
            if im_baustein {
                return Err(abgelehnt(t!(
                    "Punkte stehen auf der obersten Ebene einer Datei.",
                    "Points are on the top level of a file."
                )));
            }
            // Dezimalkomma wie überall in der Oberfläche: Der Text bekommt den Punkt.
            let mit_punkt: Vec<String> = aenderungen
                .iter()
                .map(|a| match a {
                    protokoll::Punktsetzung::Wert { wert, .. } => wert.trim().replace(',', "."),
                    _ => String::new(),
                })
                .collect();
            let liste: Vec<Punktaenderung<'_>> = aenderungen
                .iter()
                .zip(&mit_punkt)
                .map(|(a, w)| match a {
                    protokoll::Punktsetzung::Wert { groesse, .. } => Punktaenderung::Wert {
                        groesse,
                        wert: w.as_str(),
                    },
                    protokoll::Punktsetzung::OhneWert { groesse } => {
                        Punktaenderung::OhneWert { groesse }
                    }
                    protokoll::Punktsetzung::Wahl { auswahl, zeile } => Punktaenderung::Wahl {
                        auswahl,
                        zeile: zeile.as_str(),
                    },
                    protokoll::Punktsetzung::OhneWahl { auswahl } => {
                        Punktaenderung::OhneWahl { auswahl }
                    }
                })
                .collect();
            q.setze_punktwerte(punkt, &liste)
                .map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, None))
        }
        Befehl::PunktAnlegen {
            name,
            werte,
            wahlen,
            ersetzen,
        } => {
            if im_baustein {
                return Err(abgelehnt(t!(
                    "Punkte stehen auf der obersten Ebene einer Datei.",
                    "Points are on the top level of a file."
                )));
            }
            let wunsch = if name.trim().is_empty() {
                t!("Punkt", "Point")
            } else {
                name.trim()
            };
            let werte: Vec<(String, String)> = werte
                .iter()
                .map(|(g, w)| (g.clone(), w.trim().replace(',', ".")))
                .collect();
            let bestehend = q.finde(Elementart::Punkt, wunsch, None);
            let name = match bestehend {
                Some(_) if *ersetzen => wunsch.to_owned(),
                _ => q
                    .freier_name(None, Elementart::Punkt, wunsch)
                    .ok_or_else(|| {
                        abgelehnt(t!(
                            format!("„{wunsch}“ geht nicht als Name eines Punkts"),
                            format!("“{wunsch}” does not work as a point name")
                        ))
                    })?,
            };
            let entwurf = Entwurf::Punkt {
                name: name.clone(),
                werte: werte.clone(),
                wahlen: wahlen.clone(),
            };
            match bestehend.filter(|_| *ersetzen) {
                Some(_) => {
                    // Überschreiben setzt die genannten Werte und Wahlen; was der Punkt
                    // sonst nennt (etwa eine Größe, die die Frage nicht kennt), bleibt.
                    let liste: Vec<Punktaenderung<'_>> = werte
                        .iter()
                        .map(|(g, w)| Punktaenderung::Wert {
                            groesse: g,
                            wert: w,
                        })
                        .chain(wahlen.iter().map(|(a, z)| Punktaenderung::Wahl {
                            auswahl: a,
                            zeile: z,
                        }))
                        .collect();
                    q.setze_punktwerte(&name, &liste)
                        .map_err(|f| aus_kern(&f))?;
                }
                None => {
                    q.fuege_entwurf_ein(None, &entwurf)
                        .map_err(|f| aus_kern(&f))?;
                }
            }
            Ok(einzeln(q, Some(format!("punkt:{name}"))))
        }
        Befehl::FrageSpeichern {
            name,
            beschreibung,
            abfrage,
            ersetzen,
        } => {
            if im_baustein {
                return Err(abgelehnt(t!(
                    "Fragen stehen auf der obersten Ebene einer Datei.",
                    "Questions are on the top level of a file."
                )));
            }
            let wunsch = name.trim();
            if wunsch.is_empty() {
                return Err(abgelehnt(t!(
                    "Die Frage braucht einen Namen.",
                    "The question needs a name."
                )));
            }
            if q.finde(Elementart::Frage, wunsch, None).is_some() && !*ersetzen {
                return Err(abgelehnt(t!(
                    format!("Eine Frage „{wunsch}“ gibt es schon."),
                    format!("A question “{wunsch}” already exists.")
                )));
            }
            let entwurf = crate::gespeichert::entwurf_aus(wunsch, beschreibung, abfrage);
            q.setze_frage(&entwurf).map_err(|f| aus_kern(&f))?;
            Ok(einzeln(q, Some(format!("frage:{wunsch}"))))
        }
        Befehl::FragenAufraeumen => {
            if im_baustein {
                return Err(abgelehnt(t!(
                    "Fragen stehen auf der obersten Ebene einer Datei.",
                    "Questions are on the top level of a file."
                )));
            }
            let weg = q.raeume_fragen();
            if weg.is_empty() {
                return Err(Befehlsergebnis::Unveraendert.into());
            }
            let mut a = einzeln(q, None);
            a.hinweis = aufgeraeumt_satz(&weg);
            Ok(a)
        }
        Befehl::Ersetzen {
            zeile,
            spalte,
            laenge,
            alt,
            neu,
        } => {
            let neu_text =
                crate::gespeichert::ersetze_stelle(text, *zeile, *spalte, *laenge, alt, neu)
                    .ok_or_else(|| {
                        abgelehnt(t!(
                            format!("An der Stelle steht nicht mehr „{alt}“."),
                            format!("“{alt}” is no longer at that place.")
                        ))
                    })?;
            Ok(Ausgefuehrt {
                texte: vec![(datei.clone(), neu_text)],
                waehle: None,
                hinweis: String::new(),
                angebote: Vec::new(),
                name: None,
            })
        }
        Befehl::Mehrere(_) => Err(abgelehnt(t!(
            "Mehrere Befehle lassen sich nicht schachteln",
            "Several commands cannot be nested"
        ))),
        Befehl::Zuruecksetzen(liste) => {
            let mut neue = Vec::new();
            for a in liste {
                if texte.get(&a.datei).copied() != Some(a.nachher.as_str()) {
                    return Err(abgelehnt(t!(
                        format!(
                            "{} wurde inzwischen anders geändert; Rückgängig geht hier nicht mehr.",
                            a.datei
                        ),
                        format!(
                            "{} has been changed differently in the meantime; undo is no longer possible here.",
                            a.datei
                        )
                    )));
                }
                neue.push((a.datei.clone(), a.vorher.clone()));
            }
            Ok(Ausgefuehrt {
                texte: neue,
                waehle: None,
                hinweis: String::new(),
                angebote: Vec::new(),
                name: None,
            })
        }
    }
}

fn aus_umbau(f: &Umbaufehler) -> Abgewiesen {
    match f {
        Umbaufehler::Befehl(f) => aus_kern(f),
        Umbaufehler::Verhindert(_) => {
            abgelehnt(t!(format!("Geht nicht: {f}"), format!("Not possible: {f}")))
        }
    }
}

/// Satz zu einem neuen Baustein aus einer Auswahl.
/// Ab so vielen Anschlüssen sagt die Vorschau, welche Größe dazugewählt welche spart.
const VIELE_ANSCHLUESSE: usize = 5;

/// Größen außerhalb der Menge, die dazugewählt Anschlüsse sparen, mit der Zahl: die besten
/// drei. Probiert jede übergebene Größe einzeln (höchstens zwölf).
fn anschluesse_sparen(
    q: &Quelltext,
    ebene: Option<&str>,
    menge: &[(Bildart, &str)],
    z: &wirknetz_kern::quelltext::Zusammengefasst,
    baustein: Option<&str>,
) -> Vec<(String, usize)> {
    let mut sparen: Vec<(String, usize)> = z
        .anschluesse
        .iter()
        .map(|(_, aussen)| aussen.as_str())
        .filter(|a| !menge.iter().any(|(_, n)| n.trim() == *a))
        .filter(|a| q.finde(Elementart::Groesse, a, ebene).is_some())
        .take(12)
        .filter_map(|a| {
            let mut mehr = menge.to_vec();
            mehr.push((Bildart::Groesse, a));
            let probe = q
                .fasse_zusammen(
                    ebene,
                    &mehr,
                    Umbaunamen {
                        baustein,
                        teil: None,
                    },
                )
                .ok()?;
            let weniger = z.anschluesse.len().checked_sub(probe.anschluesse.len())?;
            (weniger > 0).then(|| (a.to_owned(), weniger))
        })
        .collect();
    sparen.sort_by_key(|s| std::cmp::Reverse(s.1));
    sparen.truncate(3);
    sparen
}

fn zusammengefasst_satz(
    baustein: &str,
    teil: &str,
    gewandert: usize,
    anschluesse: &[(String, String)],
    umgeschrieben: &[String],
) -> String {
    let mut satz = t!(
        format!(
            "Baustein {baustein} mit {gewandert} Element{}, an ihrer Stelle das Teil {teil}.",
            if gewandert == 1 { "" } else { "en" }
        ),
        format!(
            "Component {baustein} with {gewandert} element{}, in their place the part {teil}.",
            if gewandert == 1 { "" } else { "s" }
        )
    );
    if anschluesse.is_empty() {
        satz.push_str(t!(" Er hat keine Anschlüsse.", " It has no ports."));
    } else {
        let liste: Vec<String> = anschluesse
            .iter()
            .map(|(innen, aussen)| {
                if innen == aussen {
                    innen.clone()
                } else {
                    format!("{innen} = {aussen}")
                }
            })
            .collect();
        let _ = t!(
            write!(satz, " Anschlüsse: {}.", liste.join(", ")),
            write!(satz, " Ports: {}.", liste.join(", "))
        );
    }
    if !umgeschrieben.is_empty() {
        let n = umgeschrieben.len();
        let liste: Vec<&str> = umgeschrieben.iter().take(4).map(String::as_str).collect();
        let _ = t!(
            write!(
                satz,
                " {n} Zeile{} außerhalb führ{} jetzt über {teil}: {}{}.",
                if n == 1 { "" } else { "n" },
                if n == 1 { "t" } else { "en" },
                liste.join("; "),
                if n > 4 { ", …" } else { "" },
            ),
            write!(
                satz,
                " {n} line{} outside now lead{} via {teil}: {}{}.",
                if n == 1 { "" } else { "s" },
                if n == 1 { "s" } else { "" },
                liste.join("; "),
                if n > 4 { ", …" } else { "" },
            )
        );
    }
    satz
}

/// Satz zu einem aufgelösten Teil.
fn aufgeloest_satz(
    teil: &str,
    eingesetzt: &[(Bildart, String, String)],
    umgeschrieben: usize,
    verloren: &[wirknetz_kern::quelltext::Bereichsverlust],
) -> String {
    let n = eingesetzt.len();
    let mut satz = t!(
        format!(
            "Teil {teil} aufgelöst: {n} Element{} auf der Ebene.",
            if n == 1 { "" } else { "e" }
        ),
        format!(
            "Part {teil} dissolved: {n} element{} on the level.",
            if n == 1 { "" } else { "s" }
        )
    );
    let umbenannt: Vec<String> = eingesetzt
        .iter()
        .filter(|(_, innen, aussen)| innen != aussen)
        .map(|(_, innen, aussen)| {
            t!(
                format!("{innen} heißt jetzt {aussen}"),
                format!("{innen} is now called {aussen}")
            )
        })
        .collect();
    if !umbenannt.is_empty() {
        let _ = write!(satz, " {}.", umbenannt.join(", "));
    }
    if umgeschrieben > 0 {
        let _ = t!(
            write!(
                satz,
                " {umgeschrieben} Stelle{} außerhalb geändert.",
                if umgeschrieben == 1 { "" } else { "n" }
            ),
            write!(
                satz,
                " {umgeschrieben} place{} outside changed.",
                if umgeschrieben == 1 { "" } else { "s" }
            )
        );
    }
    for v in verloren {
        let innen = v.bereich_innen.text(|w| w.to_string());
        let aussen = v.bereich_aussen.as_ref().map_or_else(
            || t!("keinen Bereich", "no range").to_owned(),
            |b| {
                let b = b.text(|w| w.to_string());
                t!(format!("den Bereich {b}"), format!("the range {b}"))
            },
        );
        let _ = t!(
            write!(
                satz,
                " Achtung: der Bereich {innen} von {teil}.{} gilt nicht mehr; {} hat {aussen}.",
                v.innen, v.aussen
            ),
            write!(
                satz,
                " Note: the range {innen} of {teil}.{} no longer applies; {} has {aussen}.",
                v.innen, v.aussen
            )
        );
    }
    satz
}

/// Einheit, Art, Bereich und Beschreibung der Größe `innen` im Baustein des Teils `teil`
/// der Ebene, als Angaben für eine neue Größe.
fn teilgroesse_angaben(
    q: &Quelltext,
    ebene: Option<&str>,
    teil: &str,
    innen: &str,
) -> Option<Groessenangaben> {
    fn baustein_von<E: wirknetz_kern::Ebene>(
        netz: &wirknetz_kern::Modell<E>,
        teil: &str,
    ) -> Option<wirknetz_kern::BausteinId> {
        netz.oberste_teile()
            .filter_map(|t| netz.teil(t))
            .find(|t| t.name() == teil)
            .map(wirknetz_kern::TeilKnoten::baustein_id)
    }
    let gelesen = q.modell();
    let modell = gelesen.modell.as_ref()?;
    let id = match ebene {
        None => baustein_von(modell, teil)?,
        Some(b) => {
            let bs = modell.baustein(modell.baustein_id(b)?)?;
            baustein_von(bs.beschreibung(), teil)?
        }
    };
    let netz = modell.baustein(id)?.beschreibung();
    let g = netz.groesse(netz.groesse_id(innen)?)?;
    Some(Groessenangaben {
        name: g.name().to_owned(),
        einheit: g.einheit().to_owned(),
        bereich: g
            .bereich()
            .map(|b| b.text(|w| w.to_string()))
            .unwrap_or_default(),
        beschreibung: g.beschreibung().unwrap_or_default().to_owned(),
        anschluss: false,
        lauf: crate::text::laufrolle(netz, netz.groesse_id(innen)?),
        menge: None,
    })
}

/// Vorgabe für den Namen eines Teils: der Baustein mit kleinem Anfang (`Stufe` gibt
/// `stufe`, dann `stufe2`, …).
fn teilname_aus(baustein: &str) -> String {
    let mut z = baustein.trim().chars();
    z.next().map_or_else(
        || "teil".to_owned(),
        |c| c.to_lowercase().chain(z).collect(),
    )
}

/// „a“, „a und b“, „a, b und c“.
fn aufzaehlung(namen: &[&str]) -> String {
    match namen {
        [] => String::new(),
        [a] => (*a).to_owned(),
        [kopf @ .., letzter] => format!("{} und {letzter}", kopf.join(", ")),
    }
}

/// Namen der Blöcke auf der Ebene, die die Größe `name` benutzen.
/// Die Formen des Bilds als Formen des Kerns; Fehler als Satz.
fn symbolformen(formen: &[protokoll::Symbolform]) -> Result<Vec<Form>, String> {
    use protokoll::Symbolform as P;
    let punkt = |(x, y): (i32, i32)| {
        Feldpunkt::neu(x, y).ok_or_else(|| {
            t!(
                format!("Der Punkt {x}, {y} liegt außerhalb des Felds"),
                format!("The point {x}, {y} lies outside the field")
            )
        })
    };
    let mass = |m: i32| {
        Feldmass::neu(m).ok_or_else(|| {
            t!(
                format!("Das Maß {m} liegt nicht zwischen 1 und 200"),
                format!("The size {m} is not between 1 and 200")
            )
        })
    };
    formen
        .iter()
        .map(|f| {
            Ok(match f {
                P::Rechteck { von, bis, gefuellt } => Form::Rechteck {
                    von: punkt(*von)?,
                    bis: punkt(*bis)?,
                    gefuellt: *gefuellt,
                },
                P::Ellipse {
                    mitte,
                    rx,
                    ry,
                    gefuellt,
                } => Form::Ellipse {
                    mitte: punkt(*mitte)?,
                    rx: mass(*rx)?,
                    ry: mass(*ry)?,
                    gefuellt: *gefuellt,
                },
                P::Linie { punkte } => Form::Linie {
                    punkte: Punkte::aus(
                        punkte.iter().map(|p| punkt(*p)).collect::<Result<_, _>>()?,
                    )
                    .ok_or(t!(
                        "Eine Linie braucht zwei Punkte",
                        "A line needs two points"
                    ))?,
                },
                P::Vieleck { punkte, gefuellt } => Form::Vieleck {
                    punkte: Punkte::aus(
                        punkte.iter().map(|p| punkt(*p)).collect::<Result<_, _>>()?,
                    )
                    .ok_or(t!(
                        "Ein Vieleck braucht drei Punkte",
                        "A polygon needs three points"
                    ))?,
                    gefuellt: *gefuellt,
                },
                P::Text {
                    mitte,
                    hoehe,
                    inhalt,
                    ..
                } => Form::Text {
                    mitte: punkt(*mitte)?,
                    hoehe: mass(*hoehe)?,
                    inhalt: Symboltext::lies(inhalt).map_err(|f| f.to_string())?,
                },
            })
        })
        .collect()
}

/// Das Angebot „x entfernen“, wenn die Größe `name` der Ebene nach einem Befehl nichts mehr
/// nennt: Ohne sie läse sich die Ebene ohne neuen Fehler.
fn entfernen_angebot(q: &Quelltext, ebene: Option<&str>, name: &str) -> Option<Folgevorschlag> {
    let p = q.finde(Elementart::Groesse, name, ebene)?;
    if !groessen_nutzer(q, ebene, name).is_empty() {
        return None;
    }
    let vorher = q.modell().fehler.len();
    let mut ohne = q.clone();
    ohne.entferne(p).ok()?;
    (ohne.modell().fehler.len() <= vorher).then(|| Folgevorschlag {
        text: format!("{name} entfernen"),
        befehl: Befehl::Entfernen(vec![format!("groesse:{name}")]),
    })
}

/// Was aus den gespeicherten Fragen genommen wurde, als Satz je Frage.
fn aufgeraeumt_satz(weg: &[(String, String)]) -> String {
    let mut fragen: Vec<(&str, Vec<&str>)> = Vec::new();
    for (frage, name) in weg {
        match fragen.iter_mut().find(|(f, _)| f == frage) {
            Some((_, namen)) => namen.push(name),
            None => fragen.push((frage, vec![name])),
        }
    }
    fragen
        .into_iter()
        .map(|(frage, namen)| {
            let liste = namen.join(", ");
            t!(
                format!("Aus der gespeicherten Frage {frage} entfernt: {liste}."),
                format!("Removed from saved question {frage}: {liste}.")
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Was beim Entfernen mitging, als Satz.
fn mitgenommen_satz(m: &wirknetz_kern::quelltext::Mitgenommen) -> String {
    let mut teile: Vec<String> = Vec::new();
    for (teil, innen) in &m.uebergaben {
        teile.push(t!(
            format!("die Übergabe {teil}.{innen}"),
            format!("the binding {teil}.{innen}")
        ));
    }
    for (punkt, name) in &m.punktwerte {
        teile.push(t!(
            format!("{name} im Punkt {punkt}"),
            format!("{name} in point {punkt}")
        ));
    }
    for (frage, name) in &m.frageeintraege {
        teile.push(t!(
            format!("{name} in der Frage {frage}"),
            format!("{name} in question {frage}")
        ));
    }
    let liste = aufzaehlung(&teile.iter().map(String::as_str).collect::<Vec<_>>());
    t!(
        format!("Mit entfernt: {liste}."),
        format!("Also removed: {liste}.")
    )
}

fn groessen_nutzer(q: &Quelltext, ebene: Option<&str>, name: &str) -> Vec<String> {
    fn in_netz<E: wirknetz_kern::Ebene>(
        netz: &wirknetz_kern::Modell<E>,
        name: &str,
    ) -> Vec<String> {
        let Some(id) = netz.groesse_id(name) else {
            return Vec::new();
        };
        netz.bloecke()
            .iter()
            .filter(|(_, b)| b.ports().contains(&id))
            .map(|(_, b)| b.name().to_owned())
            .collect()
    }
    let gelesen = q.modell();
    let Some(modell) = gelesen.modell.as_ref() else {
        return Vec::new();
    };
    match ebene {
        None => in_netz(modell, name),
        Some(b) => modell
            .baustein_id(b)
            .and_then(|id| modell.baustein(id))
            .map(|bs| in_netz(bs.beschreibung(), name))
            .unwrap_or_default(),
    }
}

/// Namen der Größen, die der Block `name` auf der Ebene benutzt.
fn block_groessen(q: &Quelltext, ebene: Option<&str>, name: &str) -> Option<Vec<String>> {
    let gelesen = q.modell();
    let modell = gelesen.modell.as_ref()?;
    match ebene {
        None => {
            let blk = modell.block(modell.block_id(name)?)?;
            blk.ports()
                .into_iter()
                .map(|id| modell.groesse(id).map(|g| g.name().to_owned()))
                .collect()
        }
        Some(b) => {
            let baustein = modell.baustein(modell.baustein_id(b)?)?;
            let netz = baustein.beschreibung();
            let blk = netz.block(netz.block_id(name)?)?;
            blk.ports()
                .into_iter()
                .map(|id| netz.groesse(id).map(|g| g.name().to_owned()))
                .collect()
        }
    }
}

/// Beschreibung der Größe `name` auf der Ebene, falls angegeben.
fn alte_beschreibung(q: &Quelltext, ebene: Option<&str>, name: &str) -> Option<String> {
    let gelesen = q.modell();
    let modell = gelesen.modell.as_ref()?;
    let b = match ebene {
        None => modell.groesse(modell.groesse_id(name)?)?.beschreibung(),
        Some(b) => {
            let baustein = modell.baustein(modell.baustein_id(b)?)?;
            let netz = baustein.beschreibung();
            netz.groesse(netz.groesse_id(name)?)?.beschreibung()
        }
    };
    b.map(str::to_owned)
}

/// `text` ohne Leerzeilen am Anfang und Ende und ohne die gemeinsame Einrückung.
fn ohne_einzug(text: &str) -> String {
    let zeilen: Vec<&str> = text.lines().skip_while(|z| z.trim().is_empty()).collect();
    let einzug = zeilen
        .iter()
        .filter(|z| !z.trim().is_empty())
        .map(|z| z.len() - z.trim_start().len())
        .min()
        .unwrap_or(0);
    zeilen
        .iter()
        .map(|z| z.get(einzug..).unwrap_or_else(|| z.trim_start()))
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_owned()
}

/// `text` mit `einzug` vor jeder nicht leeren Zeile.
fn eingerueckt(text: &str, einzug: &str) -> String {
    text.lines()
        .map(|z| {
            if z.trim().is_empty() {
                String::new()
            } else {
                format!("{einzug}{z}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Der Name im Kopf eines Blocks (erste Zeile, die kein Kommentar ist): hinter dem ersten
/// Wort bis zum Doppelpunkt
/// (`steps Faktor: f over x` gibt `Faktor`).
fn blockname_im_kopf(text: &str) -> Option<&str> {
    let zeile = text
        .lines()
        .map(str::trim)
        .find(|z| !z.is_empty() && !z.starts_with('#'))?;
    let kopf = zeile.split_once(':')?.0.trim();
    let name = kopf.split_once(char::is_whitespace)?.1.trim();
    (!name.is_empty()).then_some(name)
}

/// Die Wertemenge des Protokolls im Kern.
fn kern_wertemenge(m: &protokoll::Wertemenge) -> wirknetz_kern::Wertemenge {
    match m {
        protokoll::Wertemenge::Stetig => wirknetz_kern::Wertemenge::Stetig,
        protokoll::Wertemenge::Ganz => wirknetz_kern::Wertemenge::Ganz,
        protokoll::Wertemenge::Liste(w) => wirknetz_kern::Wertemenge::Liste(w.as_slice().into()),
    }
}

fn alte_wertemenge(
    q: &Quelltext,
    ebene: Option<&str>,
    name: &str,
) -> Option<wirknetz_kern::Wertemenge> {
    let gelesen = q.modell();
    let modell = gelesen.modell.as_ref()?;
    match ebene {
        None => {
            let id = modell.groesse_id(name)?;
            Some(modell.groesse(id)?.wertemenge().clone())
        }
        Some(b) => {
            let baustein = modell.baustein(modell.baustein_id(b)?)?;
            let netz = baustein.beschreibung();
            let id = netz.groesse_id(name)?;
            Some(netz.groesse(id)?.wertemenge().clone())
        }
    }
}

/// Wo der Name der Zeile `zeile` im Katalog oder in der Auswahl auf Platz `p` steht.
fn zeilen_textort(q: &Quelltext, p: Platz, zeile: &str) -> Option<Textort> {
    let text = q.stueck(p)?.text();
    let erste = erste_zeile(q, p);
    // M25: Im Text steht der Name, wo nötig, in Anführungszeichen; der Ort zeigt dann auf
    // das erste Zeichen dahinter.
    let geschrieben = wirknetz_kern::zeilenname::geschrieben(zeile);
    let zeile = geschrieben.as_ref();
    let versatz = usize::from(zeile.starts_with('"'));
    for (i, z) in text.lines().enumerate() {
        if i == 0 {
            continue;
        }
        let ohne = z.trim_start();
        // `S235: …` mit Spalten, ohne Spalten nur der Name (vor einem Kommentar).
        if let Some(rest) = ohne.strip_prefix(zeile)
            && (rest.trim_start().starts_with(':')
                || rest.split('#').next().is_some_and(|r| r.trim().is_empty()))
        {
            let byte = z.len() - ohne.len();
            return Some(Textort {
                zeile: erste + i,
                spalte: z.get(..byte)?.chars().count() + 1 + versatz,
            });
        }
    }
    None
}

/// Was das Entfernen einer Zeile nach sich zieht, als Sätze.
fn verlust_satz(v: &wirknetz_kern::quelltext::Zeilenverlust) -> String {
    use wirknetz_kern::quelltext::Wahlort;
    let mut punkte = Vec::new();
    let mut fragen = Vec::new();
    for w in &v.wahlen {
        match &w.ort {
            Wahlort::Punkt(n) => punkte.push(n.clone()),
            Wahlort::Frage(n) | Wahlort::Block(n) => fragen.push(n.clone()),
        }
    }
    punkte.dedup();
    fragen.dedup();
    let mut saetze = Vec::new();
    match punkte.len() {
        0 => {}
        1 => saetze.push(t!(
            format!("Punkt {} verliert seine Wahl.", punkte.join("")),
            format!("Point {} loses its pick.", punkte.join(""))
        )),
        _ => saetze.push(t!(
            format!("Die Punkte {} verlieren ihre Wahl.", punkte.join(", ")),
            format!("Points {} lose their pick.", punkte.join(", "))
        )),
    }
    if !fragen.is_empty() {
        saetze.push(t!(
            format!(
                "Gespeicherte Frage {} nennt die Zeile weiter (das Lesen weist darauf hin).",
                fragen.join(", ")
            ),
            format!(
                "Saved question {} still names the row (reading points this out).",
                fragen.join(", ")
            )
        ));
    }
    if !v.tabellen.is_empty() {
        saetze.push(t!(
            format!(
                "Stufentabelle {} verliert ihre Spalte.",
                v.tabellen.join(", ")
            ),
            format!("Step table {} loses its column.", v.tabellen.join(", "))
        ));
    }
    saetze.join(" ")
}

/// Der Name einer Zeile ohne Anführungszeichen.
fn ohne_anfuehrung(name: &str) -> &str {
    let n = name.trim();
    n.strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(n)
}

/// Die Änderung, die eine Zeile mit allen Zellen der alten unter neuem Namen direkt
/// dahinter anlegt (Zeile abwandeln).
fn zeile_abwandeln(
    q: &Quelltext,
    ebene: Option<&str>,
    katalog: &str,
    zeile: &str,
    name: &str,
) -> Result<protokoll::Katalogaenderung, Abgewiesen> {
    let tabelle = q
        .variantentexte(ebene)
        .map_err(|f| aus_kern(&f))?
        .into_iter()
        .find(|t| t.name.eq_ignore_ascii_case(katalog.trim()))
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("Die Tabelle „{katalog}“ finde ich nicht"),
                format!("I cannot find the table “{katalog}”")
            ))
        })?;
    let alt = ohne_anfuehrung(zeile);
    let vorlage = tabelle
        .zeilen
        .iter()
        .find(|z| z.name.eq_ignore_ascii_case(alt))
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("Die Zeile „{alt}“ finde ich nicht"),
                format!("I cannot find the row “{alt}”")
            ))
        })?;
    let belegt = |n: &str| {
        tabelle
            .zeilen
            .iter()
            .any(|z| z.name.eq_ignore_ascii_case(n))
    };
    let neu = if name.trim().is_empty() {
        (2..10_000)
            .map(|i| format!("{}_{i}", vorlage.name))
            .find(|n| !belegt(n))
            .ok_or_else(|| abgelehnt(t!("Kein freier Zeilenname", "No free row name")))?
    } else {
        name.trim().to_owned()
    };
    Ok(protokoll::Katalogaenderung::ZeileAnlegen {
        katalog: katalog.to_owned(),
        name: neu,
        werte: vorlage.zellen.iter().map(|z| z.text.clone()).collect(),
        nach: Some(zeile.to_owned()),
    })
}

/// Löst die Spalte `groesse` aus der Tabelle: Die Größe wird wieder eine eigene Zeile
/// `quantity`; jeder Punkt, der eine Zeile der Tabelle wählt, bekommt den Zahlwert ihrer
/// Zelle (eine Formelzelle lässt den Punkt leer). Gibt einen Hinweis, wenn Punkte leer
/// blieben.
fn spalte_herausloesen(
    q: &mut Quelltext,
    ebene: Option<&str>,
    katalog: &str,
    groesse: &str,
) -> Result<String, Abgewiesen> {
    let tabelle = q
        .variantentexte(ebene)
        .map_err(|f| aus_kern(&f))?
        .into_iter()
        .find(|t| t.name.eq_ignore_ascii_case(katalog.trim()))
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("Die Tabelle „{katalog}“ finde ich nicht"),
                format!("I cannot find the table “{katalog}”")
            ))
        })?;
    let nr = tabelle
        .spalten
        .iter()
        .position(|s| s.name.eq_ignore_ascii_case(groesse.trim()))
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("Die Spalte „{groesse}“ finde ich nicht"),
                format!("I cannot find the column “{groesse}”")
            ))
        })?;
    let einheit = tabelle.spalten.get(nr).and_then(|s| s.einheit.clone());
    // Je Punkt, der eine Zeile wählt: der Wert ihrer Zahlzelle (sonst keiner).
    let mut werte: Vec<(String, Option<String>)> = Vec::new();
    if ebene.is_none() {
        for p in q.punktnamen() {
            let Some((_, paare)) = q.punktpaare(Some(&p)) else {
                continue;
            };
            let Some((_, gewaehlt)) = paare
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(&tabelle.name))
            else {
                continue;
            };
            let zelle = tabelle
                .zeilen
                .iter()
                .find(|z| z.name.eq_ignore_ascii_case(ohne_anfuehrung(gewaehlt)))
                .and_then(|z| z.zellen.get(nr))
                .map(|z| z.text.trim().to_owned());
            let wert = zelle.and_then(|z| {
                let (zahl, eigene) = wirknetz_kern::wertangabe::teile(&z);
                let zahl = zahl.trim().replace(',', ".");
                zahl.parse::<f64>().ok()?;
                Some(match (eigene, &einheit) {
                    (Some(e), _) if !e.is_empty() => format!("{zahl}[{e}]"),
                    (_, Some(e)) if !e.is_empty() => format!("{zahl}[{e}]"),
                    _ => zahl,
                })
            });
            werte.push((p, wert));
        }
    }
    q.entferne_katalogspalte(ebene, katalog, groesse)
        .map_err(|f| aus_kern(&f))?;
    let mut leer = Vec::new();
    for (p, wert) in &werte {
        match wert {
            Some(w) => {
                q.setze_punktwerte(
                    p,
                    &[wirknetz_kern::quelltext::Punktaenderung::Wert { groesse, wert: w }],
                )
                .map_err(|f| aus_kern(&f))?;
            }
            None => leer.push(p.clone()),
        }
    }
    Ok(if leer.is_empty() {
        String::new()
    } else {
        t!(
            format!(
                "{groesse} ist wieder eine eigene Größe; {} bekommt{} keinen Wert (Formelzelle).",
                leer.join(", "),
                if leer.len() == 1 { "" } else { "n" }
            ),
            format!(
                "{groesse} is a quantity of its own again; {} get no value (formula cell).",
                leer.join(", ")
            )
        )
    })
}

/// Ein Katalog oder eine Auswahl bearbeiten (Scheibe 5, Teil B).
#[expect(clippy::too_many_lines, reason = "ein Abschnitt je Änderung")]
fn katalog_aendern(
    q: &mut Quelltext,
    texte: &BTreeMap<&DateiPfad, &str>,
    datei: &DateiPfad,
    text: &str,
    ebene: Option<&str>,
    a: &protokoll::Katalogaenderung,
) -> Result<Ausgefuehrt, Abgewiesen> {
    use protokoll::Katalogaenderung as K;
    use wirknetz_kern::quelltext::Zeilenort;
    let mut hinweis = String::new();
    let mut waehle = None;
    if let K::ZeileAbwandeln {
        katalog,
        zeile,
        name,
    } = a
    {
        let anlegen = zeile_abwandeln(q, ebene, katalog, zeile, name)?;
        return katalog_aendern(q, texte, datei, text, ebene, &anlegen);
    }
    match a {
        K::SpalteHerausloesen { katalog, groesse } => {
            hinweis = spalte_herausloesen(q, ebene, katalog, groesse)?;
        }
        K::ZeileAbwandeln { .. } => {}
        K::Zelle {
            katalog,
            zeile,
            spalte,
            wert,
        } => {
            q.setze_katalogzelle(ebene, katalog, zeile, spalte, &zelle_getippt(wert))
                .map_err(|f| aus_kern(&f))?;
        }
        K::ZeileAnlegen {
            katalog,
            name,
            werte,
            nach,
        } => {
            let werte: Vec<String> = werte.iter().map(|w| zelle_getippt(w)).collect();
            let werte: Vec<&str> = werte.iter().map(String::as_str).collect();
            let ort = nach.as_deref().map_or(Zeilenort::AmEnde, Zeilenort::Nach);
            let wunsch = name.trim();
            zeilenname_pruefen(wunsch)?;
            let kandidaten: Vec<String> = if wunsch.is_empty() {
                std::iter::once(t!("Neu", "New").to_owned())
                    .chain((2..1000).map(|i| t!(format!("Neu{i}"), format!("New{i}"))))
                    .collect()
            } else {
                vec![wunsch.to_owned()]
            };
            let mut ergebnis = None;
            for k in &kandidaten {
                match q.fuege_katalogzeile_ein(ebene, katalog, k, &werte, ort, None) {
                    Ok(z) => {
                        ergebnis = Some((k.clone(), z));
                        break;
                    }
                    Err(Aenderungsfehler::ZeileVergeben { .. }) if wunsch.is_empty() => {}
                    Err(f) => return Err(aus_kern(&f)),
                }
            }
            let (neu, z) = ergebnis
                .ok_or_else(|| abgelehnt(t!("Kein freier Zeilenname", "No free row name")))?;
            if !z.tabellen.is_empty() {
                hinweis = t!(
                    format!(
                        "Stufentabelle {} hat für {neu} die Werte der Zeile davor bekommen; bitte prüfen.",
                        z.tabellen.join(", ")
                    ),
                    format!(
                        "Step table {} got the values of the row before for {neu}; please check.",
                        z.tabellen.join(", ")
                    )
                );
            }
            // K6: Eine Zeile mit Vorgabenamen öffnet gleich ihr Umbenennen.
            if wunsch.is_empty() {
                waehle = Some(format!("katalogzeile:{katalog}:{neu}"));
            }
        }
        K::ZeileEntfernen { katalog, zeile } => {
            let v = q
                .entferne_katalogzeile(ebene, katalog, zeile)
                .map_err(|f| aus_kern(&f))?;
            hinweis = verlust_satz(&v);
        }
        K::ZeileUmbenennen {
            katalog,
            zeile,
            neu,
        } => {
            zeilenname_pruefen(neu.trim())?;
            let p = q
                .finde(Elementart::Katalog, katalog, ebene)
                .or_else(|| q.finde(Elementart::Auswahl, katalog, ebene))
                .ok_or_else(|| {
                    abgelehnt(t!(
                        format!("Die Variantentabelle „{katalog}“ finde ich nicht"),
                        format!("I cannot find the variant table “{katalog}”")
                    ))
                })?;
            let ort = zeilen_textort(q, p, zeile).ok_or_else(|| {
                abgelehnt(t!(
                    format!("Die Zeile „{zeile}“ finde ich nicht"),
                    format!("I cannot find the row “{zeile}”")
                ))
            })?;
            let wurzel = Ordnerquelle { ordner: "", texte };
            let verzeichnis = Verzeichnis::neu(datei.als_str(), text, &wurzel);
            let Auskunft::Name(auskunft) = verzeichnis.auskunft(ort) else {
                return Err(abgelehnt(t!(
                    format!("Die Zeile „{zeile}“ finde ich nicht"),
                    format!("I cannot find the row “{zeile}”")
                )));
            };
            let alle: BTreeMap<String, String> = texte
                .iter()
                .map(|(p, t)| (p.als_str().to_owned(), (*t).to_owned()))
                .collect();
            let umbenannt = wirknetz_kern::umbenennen::benenne_um(&alle, &auskunft.ziel, neu)
                .map_err(|f| abgelehnt(f.to_string().trim_end_matches([';', ' ']).to_owned()))?;
            let mut neue = Vec::new();
            for d in umbenannt.dateien {
                let pfad = DateiPfad::neu(&d.pfad).map_err(|f| abgelehnt(f.to_string()))?;
                neue.push((pfad, d.text));
            }
            // A5: Danach steht der Fokus in der ersten Zelle der Zeile.
            return Ok(Ausgefuehrt {
                texte: neue,
                waehle: Some(format!("katalogzelle:{katalog}:{}", neu.trim())),
                hinweis: String::new(),
                angebote: Vec::new(),
                name: None,
            });
        }
        K::SpalteAnlegen {
            katalog,
            groesse,
            werte,
        } => {
            let werte: Vec<String> = werte.iter().map(|w| zelle_getippt(w)).collect();
            let werte: Vec<&str> = werte.iter().map(String::as_str).collect();
            // K4: Setzen Punkte die Größe schon, sagt es der Hinweis.
            let punkte = punkte_mit_wert(q, groesse);
            // Eine Tabelle als Spalte wird von dieser Tabelle bestimmt: Punkte, die sie
            // selbst wählen, verlieren diese Wahl (sonst wäre sie doppelt festgelegt).
            let waehlende = if ebene.is_none() {
                punkte_mit_wahl(q, groesse)
            } else {
                Vec::new()
            };
            q.fuege_katalogspalte_ein(ebene, katalog, groesse, &werte)
                .map_err(|f| aus_kern(&f))?;
            for p in &waehlende {
                q.setze_punktwerte(p, &[Punktaenderung::OhneWahl { auswahl: groesse }])
                    .map_err(|f| aus_kern(&f))?;
            }
            if !waehlende.is_empty() {
                hinweis = t!(
                    format!(
                        "{groesse} folgt jetzt der Zeile von {katalog}; die eigene Wahl in {} ist entfernt.",
                        liste_und(&waehlende)
                    ),
                    format!(
                        "{groesse} now follows the row of {katalog}; its own pick in {} was removed.",
                        liste_und(&waehlende)
                    )
                );
            } else if !punkte.is_empty() {
                hinweis = t!(
                    format!(
                        "{groesse} setzt auch {} {}; dort gilt dann zusätzlich die Zeile der Variantentabelle.",
                        if punkte.len() == 1 {
                            t!("der Punkt", "point")
                        } else {
                            t!("die Punkte", "points")
                        },
                        liste_und(&punkte)
                    ),
                    format!(
                        "{groesse} is also set by {} {}; there the variant table's row then applies in addition.",
                        if punkte.len() == 1 {
                            t!("der Punkt", "point")
                        } else {
                            t!("die Punkte", "points")
                        },
                        liste_und(&punkte)
                    )
                );
            }
        }
        K::SpalteEntfernen { katalog, groesse } => {
            // Die Rückfrage nennt die Blöcke, die die Größe brauchen (K3): danach bestimmt der
            // Katalog sie nicht mehr.
            let nutzer = nutzer_der_groesse(q, groesse);
            q.entferne_katalogspalte(ebene, katalog, groesse)
                .map_err(|f| aus_kern(&f))?;
            if !nutzer.is_empty() {
                hinweis = t!(
                    format!(
                        "{groesse} steht in {}; danach bestimmt die Variantentabelle sie nicht mehr.",
                        liste_und(&nutzer)
                    ),
                    format!(
                        "{groesse} is in {}; after that the variant table no longer determines it.",
                        liste_und(&nutzer)
                    )
                );
            }
        }
        K::Spalteneinheit {
            katalog,
            spalte,
            einheit,
        } => {
            hinweis = spalteneinheit_setzen(q, ebene, katalog, spalte, einheit)?;
        }
        K::ZeileVerschieben {
            katalog,
            zeile,
            nach,
        } => {
            // Hinter `nach`, oder an den Anfang: vor die bisher erste Zeile.
            let erste = q
                .variantentexte(ebene)
                .map_err(|f| aus_kern(&f))?
                .into_iter()
                .find(|t| t.name.eq_ignore_ascii_case(katalog.trim()))
                .and_then(|t| t.zeilen.first().map(|z| z.name.clone()));
            if let Some(n) = nach {
                q.verschiebe_katalogzeile(ebene, katalog, zeile, Zeilenort::Nach(n))
                    .map_err(|f| aus_kern(&f))?;
            } else {
                let Some(erste) = erste.filter(|e| !e.eq_ignore_ascii_case(zeile.trim())) else {
                    return Err(Befehlsergebnis::Unveraendert.into());
                };
                // Erst hinter die erste, dann die erste dahinter.
                let geschrieben = wirknetz_kern::zeilenname::geschrieben(&erste);
                q.verschiebe_katalogzeile(ebene, katalog, zeile, Zeilenort::Nach(&geschrieben))
                    .map_err(|f| aus_kern(&f))?;
                q.verschiebe_katalogzeile(ebene, katalog, &geschrieben, Zeilenort::Nach(zeile))
                    .map_err(|f| aus_kern(&f))?;
            }
        }
        K::Einfuegen {
            katalog,
            zeile,
            spalte,
            zellen,
            namen,
        } => {
            hinweis = if *namen {
                einfuegen_mit_namen(q, ebene, katalog, *spalte, zellen)?
            } else {
                einfuegen(q, ebene, katalog, zeile.as_deref(), *spalte, zellen)?
            };
        }
        K::Parametersatz {
            name,
            groessen,
            punkt,
        } => {
            let (neu, zeilen, punkte) = parametersatz(q, ebene, name, groessen, punkt.as_deref())?;
            waehle = Some(format!("auswahl:{neu}"));
            hinweis = t!(
                format!(
                    "Parametersatz {neu}: {zeilen} Zeile(n) aus den Punkten, {punkte} Punkt(e) wählen ihre Zeile."
                ),
                format!(
                    "Parameter set {neu}: {zeilen} row(s) from the points, {punkte} point(s) pick their row."
                )
            );
        }
        K::Neu { name, spalten } => {
            let wunsch = if name.trim().is_empty() {
                if spalten.is_empty() {
                    t!("Varianten", "Variants")
                } else {
                    t!("Tabelle", "Table")
                }
            } else {
                name.trim()
            };
            let art = if spalten.is_empty() {
                Elementart::Auswahl
            } else {
                Elementart::Katalog
            };
            let name = q.freier_name(ebene, art, wunsch).ok_or_else(|| {
                abgelehnt(t!(
                    format!("„{wunsch}“ ist kein gültiger Name"),
                    format!("“{wunsch}” is not a valid name")
                ))
            })?;
            let entwurf = if spalten.is_empty() {
                Entwurf::Auswahl {
                    name: name.clone(),
                    zeilen: vec![t!("Neu", "New").to_owned(), t!("Neu2", "New2").to_owned()],
                }
            } else {
                Entwurf::Katalog {
                    name: name.clone(),
                    spalten: spalten.clone(),
                    zeilen: vec![("Z1".to_owned(), vec!["1".to_owned(); spalten.len()])],
                }
            };
            q.fuege_entwurf_ein(ebene, &entwurf)
                .map_err(|f| aus_kern(&f))?;
            waehle = Some(format!("auswahl:{name}"));
        }
    }
    Ok(Ausgefuehrt {
        texte: vec![(datei.clone(), q.schreibe())],
        waehle,
        hinweis,
        angebote: Vec::new(),
        name: None,
    })
}

/// Eine Zelle wie getippt: Dezimalkomma in einer Zahl wird zum Punkt, sonst bleibt alles.
/// Ein Wertesatz: Name des ersten Punkts, der ihn nennt, und die Werte.
type Wertesatz = (String, Vec<String>);

/// Die verschiedenen Wertesätze der Größen über die Punkte (Name des ersten Punkts, Werte) und
/// je Punkt mit vollständigem Satz die Zeile, die er wählt.
fn wertesaetze(
    q: &Quelltext,
    punkte: &[String],
    groessen: &[String],
) -> (Vec<Wertesatz>, Vec<(String, String)>) {
    let mut saetze: Vec<Wertesatz> = Vec::new();
    let mut waehlt: Vec<(String, String)> = Vec::new();
    for p in punkte {
        let Some((_, paare)) = q.punktpaare(Some(p)) else {
            continue;
        };
        let werte: Option<Vec<String>> = groessen
            .iter()
            .map(|g| {
                paare
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(g))
                    .map(|(_, w)| w.trim().to_owned())
            })
            .collect();
        let Some(werte) = werte else {
            continue;
        };
        let zeile = if let Some((z, _)) = saetze.iter().find(|(_, w)| *w == werte) {
            z.clone()
        } else {
            saetze.push((p.clone(), werte));
            p.clone()
        };
        waehlt.push((p.clone(), zeile));
    }
    (saetze, waehlt)
}

/// Legt aus `groessen` eine Variantentabelle an, mit einer Zeile je verschiedenem Wertesatz
/// über alle Punkte der obersten Ebene (sonst eine Zeile aus Einsen); jeder Punkt, der alle
/// Größen nennt, wählt seine Zeile statt die Werte zu nennen. Gibt den Namen der Tabelle.
fn parametersatz(
    q: &mut Quelltext,
    ebene: Option<&str>,
    name: &str,
    groessen: &[String],
    punkt: Option<&str>,
) -> Result<(String, usize, usize), Abgewiesen> {
    if groessen.is_empty() {
        return Err(abgelehnt(t!(
            "Für einen Parametersatz braucht es mindestens eine Größe.",
            "A parameter set needs at least one quantity."
        )));
    }
    let wunsch = if name.trim().is_empty() {
        t!("Parametersatz", "ParameterSet")
    } else {
        name.trim()
    };
    let name = q
        .freier_name(ebene, Elementart::Katalog, wunsch)
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("„{wunsch}“ ist kein gültiger Name"),
                format!("“{wunsch}” is not a valid name")
            ))
        })?;
    // Je verschiedenem Wertesatz über alle Punkte der obersten Ebene eine Zeile; Punkte, die
    // nicht alle Größen nennen, bekommen keine Wahl. Der gezeigte Punkt steht zuerst.
    let mut punkte: Vec<String> = if ebene.is_none() {
        q.punktnamen()
    } else {
        Vec::new()
    };
    if let Some(i) =
        punkt.and_then(|p| punkte.iter().position(|n| n.eq_ignore_ascii_case(p.trim())))
    {
        let gezeigt = punkte.remove(i);
        punkte.insert(0, gezeigt);
    }
    let (mut saetze, waehlt) = wertesaetze(q, &punkte, groessen);
    if saetze.is_empty() {
        saetze.push(("Z1".to_owned(), vec!["1".to_owned(); groessen.len()]));
    }
    // Die Einheit des ersten Satzes wandert in den Kopf der Spalte, die Zellen tragen die
    // Zahl; ein Satz mit anderer Einheit behält sie an der Zelle.
    let einheiten: Vec<Option<String>> = groessen
        .iter()
        .enumerate()
        .map(|(i, _)| {
            saetze
                .first()
                .and_then(|(_, w)| match wirknetz_kern::wertangabe::teile(w.get(i)?) {
                    (_, Some(e)) if !e.is_empty() => Some(e.to_owned()),
                    _ => None,
                })
        })
        .collect();
    let zeilen: Vec<(String, Vec<String>)> = saetze
        .iter()
        .map(|(z, werte)| {
            let zellen = werte
                .iter()
                .zip(&einheiten)
                .map(
                    |(w, kopf)| match (wirknetz_kern::wertangabe::teile(w), kopf) {
                        ((zahl, Some(e)), Some(k)) if e == k => zahl.to_owned(),
                        ((zahl, None), _) => zahl.to_owned(),
                        _ => w.clone(),
                    },
                )
                .collect();
            (z.clone(), zellen)
        })
        .collect();
    let entwurf = Entwurf::Katalog {
        name: name.clone(),
        spalten: groessen.to_vec(),
        zeilen,
    };
    q.fuege_entwurf_ein(ebene, &entwurf)
        .map_err(|f| aus_kern(&f))?;
    for (g, e) in groessen.iter().zip(&einheiten) {
        if let Some(e) = e {
            q.setze_spalteneinheit(ebene, &name, g, Some(e))
                .map_err(|f| aus_kern(&f))?;
        }
    }
    // Die Werte nahm schon das Anlegen der Spalten aus den Punkten; jeder Punkt mit
    // vollständigem Satz wählt jetzt seine Zeile.
    for (p, zeile) in &waehlt {
        let aenderungen = [wirknetz_kern::quelltext::Punktaenderung::Wahl {
            auswahl: &name,
            zeile,
        }];
        q.setze_punktwerte(p, &aenderungen)
            .map_err(|f| aus_kern(&f))?;
    }
    Ok((name, saetze.len(), waehlt.len()))
}

fn zelle_getippt(w: &str) -> String {
    let w = w.trim();
    let punkt = w.replace(',', ".");
    let zahl = punkt.split('[').next().unwrap_or_default().trim();
    if zahl.parse::<f64>().is_ok() {
        punkt
    } else {
        w.to_owned()
    }
}

/// Die Einheit der Größe `name` der Ebene aus ihrer Zeile `quantity Name [Einheit] …`;
/// leer ohne.
fn einheit_der_groesse(q: &Quelltext, ebene: Option<&str>, name: &str) -> String {
    let Some(text) = q.groessentext(name, ebene) else {
        return String::new();
    };
    let kopf = text
        .lines()
        .find(|z| !z.trim().is_empty() && !z.trim_start().starts_with('#'))
        .unwrap_or_default()
        .trim_start();
    // `quantity Name [Einheit]`: nach dem Wort und dem Namen.
    let rest = kopf
        .split_once(char::is_whitespace)
        .map_or("", |(_, r)| r)
        .trim_start();
    let rest = rest
        .get(
            rest.find(|c: char| c.is_whitespace() || c == '[')
                .unwrap_or(rest.len())..,
        )
        .unwrap_or_default()
        .trim_start();
    rest.strip_prefix('[')
        .and_then(|r| r.split_once(']'))
        .map(|(e, _)| e.trim().to_owned())
        .unwrap_or_default()
}

/// Setzt die Einheit im Kopf einer Spalte und rechnet blanke Zahlen um, damit ihre Werte
/// bleiben. Gibt einen Hinweis, wenn etwas nicht umzurechnen war.
fn spalteneinheit_setzen(
    q: &mut Quelltext,
    ebene: Option<&str>,
    katalog: &str,
    spalte: &str,
    einheit: &str,
) -> Result<String, Abgewiesen> {
    let tabelle = q
        .variantentexte(ebene)
        .map_err(|f| aus_kern(&f))?
        .into_iter()
        .find(|t| t.name.eq_ignore_ascii_case(katalog.trim()))
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("Die Tabelle „{katalog}“ finde ich nicht"),
                format!("I cannot find the table “{katalog}”")
            ))
        })?;
    let nr = tabelle
        .spalten
        .iter()
        .position(|s| s.name.eq_ignore_ascii_case(spalte.trim()))
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("Die Spalte „{spalte}“ finde ich nicht"),
                format!("I cannot find the column “{spalte}”")
            ))
        })?;
    let groesse = einheit_der_groesse(q, ebene, spalte);
    let alt = tabelle
        .spalten
        .get(nr)
        .and_then(|s| s.einheit.clone())
        .unwrap_or_else(|| groesse.clone());
    let neu = einheit.trim();
    // Ohne Einheit im Kopf gilt die der Größe.
    let neu_gilt = if neu.is_empty() {
        groesse.as_str()
    } else {
        neu
    };
    let lies = |e: &str| wirknetz_kern::einheit::lies(if e.is_empty() { "1" } else { e });
    let von = lies(&alt).map_err(|f| abgelehnt(f.to_string()))?;
    let nach = lies(neu_gilt).map_err(|f| abgelehnt(f.to_string()))?;
    let umrechnung = von.nach(&nach).ok_or_else(|| {
        abgelehnt(t!(
            format!("{neu_gilt} passt nicht zur Einheit der Spalte ({alt})"),
            format!("{neu_gilt} does not fit the column's unit ({alt})")
        ))
    })?;
    let mut uebrig = Vec::new();
    for reihe in &tabelle.zeilen {
        let Some(zelle) = reihe.zellen.get(nr) else {
            continue;
        };
        match zelle.text.parse::<f64>() {
            Ok(x) => {
                let w = format!("{x:.11e}").parse().unwrap_or(x);
                let w = umrechnung.wert(w);
                let w: f64 = format!("{w:.11e}").parse().unwrap_or(w);
                let name = wirknetz_kern::zeilenname::geschrieben(&reihe.name);
                q.setze_katalogzelle(ebene, katalog, &name, spalte, &format!("{w}"))
                    .map_err(|f| aus_kern(&f))?;
            }
            // Eine Zelle mit eigener Einheit oder eine Formel bleibt.
            Err(_) => uebrig.push(reihe.name.clone()),
        }
    }
    q.setze_spalteneinheit(ebene, katalog, spalte, (!neu.is_empty()).then_some(neu))
        .map_err(|f| aus_kern(&f))?;
    // Der Bereich und die Werteliste im Kopf stehen in der Einheit der Größe: mitumrechnen.
    if let Some(text) = q.groessentext(spalte, ebene)
        && let Some(eintrag) = text
            .lines()
            .next()
            .and_then(|z| z.trim().strip_prefix("quantity "))
        && let Some(neu_eintrag) = kopfgrenzen_umrechnen(eintrag, |x| umrechnung.wert(x))
    {
        q.ersetze_kopfgroesse(ebene, spalte, &neu_eintrag)
            .map_err(|f| aus_kern(&f))?;
    }
    Ok(if uebrig.is_empty() {
        String::new()
    } else {
        t!(
            format!(
                "Die Zellen der Zeilen {} haben eine eigene Einheit oder sind Formeln und bleiben, wie sie sind.",
                uebrig.join(", ")
            ),
            format!(
                "The cells of rows {} carry their own unit or are formulas and stay as they are.",
                uebrig.join(", ")
            )
        )
    })
}

/// Ein Kopfeintrag (`Re [MPa] 0.1..500 "Streckgrenze"`) mit umgerechneten Zahlen im Bereich
/// (`von..bis`) und in der Werteliste (`from 1, 2`); `None`, wenn sich nichts ändert.
fn kopfgrenzen_umrechnen(eintrag: &str, um: impl Fn(f64) -> f64) -> Option<String> {
    let zahl = |x: f64| -> String {
        let w: f64 = format!("{x:.11e}").parse().unwrap_or(x);
        format!("{w}")
    };
    let nach = eintrag.find(']')? + 1;
    let (vorn, hinten) = eintrag.split_at(nach);
    let (mitte, beschreibung) = hinten.split_at(hinten.find(['"', '#']).unwrap_or(hinten.len()));
    let mut aus = Vec::new();
    let mut in_liste = false;
    for wort in mitte.split_whitespace() {
        if let Some((von, bis)) = wort.split_once("..") {
            let teil = |t: &str| match t.parse::<f64>() {
                Ok(x) => zahl(um(x)),
                Err(_) => t.to_owned(),
            };
            aus.push(format!("{}..{}", teil(von), teil(bis)));
            continue;
        }
        if wort == "from" {
            in_liste = true;
            aus.push(wort.to_owned());
            continue;
        }
        if in_liste {
            // Zahlen der Liste, mit Klammer vorn, Komma oder Klammer hinten.
            let vorn = wort.len() - wort.trim_start_matches('(').len();
            let hinten = wort.len() - wort.trim_end_matches([',', ')']).len();
            let kern = wort.get(vorn..wort.len() - hinten).unwrap_or(wort);
            match kern.parse::<f64>() {
                Ok(x) => aus.push(format!(
                    "{}{}{}",
                    wort.get(..vorn).unwrap_or_default(),
                    zahl(um(x)),
                    wort.get(wort.len() - hinten..).unwrap_or_default()
                )),
                Err(_) => aus.push(wort.to_owned()),
            }
            continue;
        }
        aus.push(wort.to_owned());
    }
    let mitte_neu = if aus.is_empty() {
        String::new()
    } else {
        format!(" {}", aus.join(" "))
    };
    let beschr = if beschreibung.is_empty() {
        String::new()
    } else {
        format!(" {}", beschreibung.trim_end())
    };
    let neu = format!("{vorn}{mitte_neu}{beschr}");
    (neu != eintrag.trim_end()).then_some(neu)
}

/// Legt am Ende der Tabelle eine Zeile mit dem Namen `wunsch` an, wenn er frei und
/// gültig ist, sonst mit freiem Namen (`Neu`, `Neu2`, …), und den Zellen `werte`.
fn neue_zeile_am_ende(
    q: &mut Quelltext,
    ebene: Option<&str>,
    katalog: &str,
    werte: &[String],
    wunsch: Option<&str>,
) -> Result<(), Abgewiesen> {
    use wirknetz_kern::quelltext::Zeilenort;
    let werte: Vec<&str> = werte.iter().map(String::as_str).collect();
    if let Some(w) = wunsch.map(str::trim).filter(|w| !w.is_empty())
        && zeilenname_pruefen(w).is_ok()
        && q.fuege_katalogzeile_ein(ebene, katalog, w, &werte, Zeilenort::AmEnde, None)
            .is_ok()
    {
        return Ok(());
    }
    for name in std::iter::once(t!("Neu", "New").to_owned())
        .chain((2..10_000).map(|i| t!(format!("Neu{i}"), format!("New{i}"))))
    {
        match q.fuege_katalogzeile_ein(ebene, katalog, &name, &werte, Zeilenort::AmEnde, None) {
            Ok(_) => return Ok(()),
            Err(Aenderungsfehler::ZeileVergeben { .. }) => {}
            Err(f) => return Err(aus_kern(&f)),
        }
    }
    Err(abgelehnt(t!("Kein freier Zeilenname", "No free row name")))
}

/// Überschreibt in `vorlage` ab Spalte `spalte` mit den nicht leeren Zellen von `reihe`.
fn ueberschreibe(vorlage: &mut [String], spalte: usize, reihe: &[String]) {
    for (j, wert) in reihe.iter().enumerate() {
        if let Some(v) = vorlage.get_mut(spalte + j)
            && !wert.trim().is_empty()
        {
            *v = zelle_getippt(wert);
        }
    }
}

/// Fügt einen Block ein, dessen erste Spalte die Zeilennamen trägt: Bekannte Zeilen
/// bekommen die Werte ab Spalte `spalte`, neue werden am Ende angelegt.
fn einfuegen_mit_namen(
    q: &mut Quelltext,
    ebene: Option<&str>,
    katalog: &str,
    spalte: usize,
    zellen: &[Vec<String>],
) -> Result<String, Abgewiesen> {
    let mut neue = 0;
    let mut gesetzt = 0;
    for reihe in zellen {
        let Some((name, werte)) = reihe.split_first() else {
            continue;
        };
        let name = name.trim().trim_matches('"');
        if name.is_empty() {
            continue;
        }
        let tabelle = q
            .variantentexte(ebene)
            .map_err(|f| aus_kern(&f))?
            .into_iter()
            .find(|t| t.name.eq_ignore_ascii_case(katalog.trim()))
            .ok_or_else(|| {
                abgelehnt(t!(
                    format!("Die Tabelle „{katalog}“ finde ich nicht"),
                    format!("I cannot find the table “{katalog}”")
                ))
            })?;
        if let Some(vorhanden) = tabelle.zeilen.iter().find(|z| z.name == name) {
            let geschrieben = wirknetz_kern::zeilenname::geschrieben(&vorhanden.name);
            for (j, wert) in werte.iter().enumerate() {
                let Some(sp) = tabelle.spalten.get(spalte + j) else {
                    break;
                };
                if !wert.trim().is_empty() {
                    q.setze_katalogzelle(
                        ebene,
                        katalog,
                        &geschrieben,
                        &sp.name,
                        &zelle_getippt(wert),
                    )
                    .map_err(|f| aus_kern(&f))?;
                }
            }
            gesetzt += 1;
        } else {
            let mut vorlage: Vec<String> = tabelle.zeilen.last().map_or_else(
                || vec!["1".to_owned(); tabelle.spalten.len()],
                |z| z.zellen.iter().map(|c| c.text.clone()).collect(),
            );
            ueberschreibe(&mut vorlage, spalte, werte);
            neue_zeile_am_ende(q, ebene, katalog, &vorlage, Some(name))?;
            neue += 1;
        }
    }
    Ok(t!(
        format!("{gesetzt} Zeilen geändert, {neue} neu angelegt."),
        format!("{gesetzt} rows changed, {neue} created.")
    ))
}

/// Fügt einen Block von Zellen ab Zeile `zeile` und Spalte `spalte` ein; was über die
/// letzte Zeile hinausgeht, wird zu neuen Zeilen am Ende.
fn einfuegen(
    q: &mut Quelltext,
    ebene: Option<&str>,
    katalog: &str,
    zeile: Option<&str>,
    spalte: usize,
    zellen: &[Vec<String>],
) -> Result<String, Abgewiesen> {
    let tabelle = q
        .variantentexte(ebene)
        .map_err(|f| aus_kern(&f))?
        .into_iter()
        .find(|t| t.name.eq_ignore_ascii_case(katalog.trim()))
        .ok_or_else(|| {
            abgelehnt(t!(
                format!("Die Tabelle „{katalog}“ finde ich nicht"),
                format!("I cannot find the table “{katalog}”")
            ))
        })?;
    let breite = tabelle.spalten.len();
    if breite == 0 || spalte >= breite {
        return Err(abgelehnt(t!(
            "Die Tabelle hat dort keine Spalte zum Einfügen.",
            "The table has no column there to paste into."
        )));
    }
    let start = match zeile {
        Some(z) => tabelle
            .zeilen
            .iter()
            .position(|r| r.name.eq_ignore_ascii_case(z.trim().trim_matches('"')))
            .ok_or_else(|| {
                abgelehnt(t!(
                    format!("Die Zeile „{z}“ finde ich nicht"),
                    format!("I cannot find the row “{z}”")
                ))
            })?,
        None => tabelle.zeilen.len(),
    };
    let abgeschnitten = zellen.iter().any(|r| spalte + r.len() > breite);
    let mut neue = 0;
    // Die Zellen der zuletzt gesetzten Zeile: Vorlage für Lücken in neuen Zeilen.
    let mut vorlage: Vec<String> = tabelle
        .zeilen
        .get(start.saturating_sub(1))
        .or_else(|| tabelle.zeilen.last())
        .map_or_else(
            || vec!["1".to_owned(); breite],
            |z| z.zellen.iter().map(|c| c.text.clone()).collect(),
        );
    for (i, reihe) in zellen.iter().enumerate() {
        if reihe.iter().all(|w| w.trim().is_empty()) {
            continue;
        }
        if let Some(vorhanden) = tabelle.zeilen.get(start + i) {
            let name = wirknetz_kern::zeilenname::geschrieben(&vorhanden.name);
            for (j, wert) in reihe.iter().enumerate() {
                let Some(sp) = tabelle.spalten.get(spalte + j) else {
                    break;
                };
                if !wert.trim().is_empty() {
                    q.setze_katalogzelle(ebene, katalog, &name, &sp.name, &zelle_getippt(wert))
                        .map_err(|f| aus_kern(&f))?;
                }
            }
            vorlage = vorhanden.zellen.iter().map(|c| c.text.clone()).collect();
            ueberschreibe(&mut vorlage, spalte, reihe);
        } else {
            ueberschreibe(&mut vorlage, spalte, reihe);
            neue_zeile_am_ende(q, ebene, katalog, &vorlage, None)?;
            neue += 1;
        }
    }
    let mut saetze = Vec::new();
    if neue > 0 {
        saetze.push(t!(
            format!("{neue} neue Zeilen am Ende, bitte benennen."),
            format!("{neue} new rows at the end, please name them.")
        ));
    }
    if abgeschnitten {
        saetze.push(t!(
            "Was über die letzte Spalte hinausging, ist weggefallen.".to_owned(),
            "What went past the last column was left out.".to_owned()
        ));
    }
    Ok(saetze.join(" "))
}

/// Die linke Seite einer Randbedingung: `w(a)`, `der(w)(a)` oder `der(w, n)(a)`.
#[must_use]
fn randstelle(feld: &str, ordnung: u8, stelle: &str) -> String {
    match ordnung {
        0 => format!("{feld}({stelle})"),
        1 => format!("der({feld})({stelle})"),
        n => format!("der({feld}, {n})({stelle})"),
    }
}
