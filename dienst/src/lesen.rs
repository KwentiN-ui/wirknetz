//! Eine Datei des Modellordners lesen: Art, Meldungen mit Datei und Stelle, genutzte
//! Dateien und, wenn der Text keinen Fehler hat, das Modell.

use std::collections::BTreeMap;

use protokoll::{DateiPfad, Dateiart, LadeFehler, Meldung, Meldungsart, Textstelle};
use wirknetz_kern::quelltext::{Elementart, Quelltext, Stueckart};
use wirknetz_kern::{Fehlerart, LeseFehler, Modell, lies_modell_alles_in};
use wirknetz_sprache::Beide;

use crate::bestand::lade_fehler;

/// Was das Lesen einer Datei ergibt.
pub(crate) struct Lesung {
    pub(crate) art: Dateiart,
    /// Alle Meldungen, die der gelesenen Datei zuerst, dann nach Datei und Stelle; in
    /// beiden Sprachen.
    pub(crate) meldungen: Beide<Vec<Meldung>>,
    /// Der erste Fehler für die Modellliste, in beiden Sprachen.
    pub(crate) erster: Beide<Option<LadeFehler>>,
    /// Die Dateien, die das Lesen (auch mittelbar) geladen hat, ohne die gelesene.
    pub(crate) nutzt: Vec<DateiPfad>,
    /// Das Modell, nur wenn es keine Meldung gibt.
    pub(crate) modell: Option<Modell>,
    /// Ist der erste eigene Fehler der gelesenen Datei eine Größe, die nicht angelegt ist:
    /// ihr Name (für das Angebot, sie anzulegen; aus der Art des Fehlers, nicht aus dem Satz).
    pub(crate) fehlende_groesse: Option<String>,
    /// Platz und Metadaten der Elementzeilen der gelesenen Datei.
    pub(crate) metadaten: wirknetz_kern::metadaten::Metadaten,
}

impl Lesung {
    /// Ob die gelesene Datei selbst einen eigenen Fehler hat; dann wird sie nicht
    /// gespeichert.
    pub(crate) fn hat_eigene_fehler(&self, pfad: &DateiPfad) -> bool {
        self.meldungen
            .jetzt()
            .iter()
            .any(|m| m.art == Meldungsart::Eigen && &m.datei == pfad)
    }
}

/// Die Texte des Modellordners für `import`: Pfade ab der Wurzel des Ordners `ordner`
/// (meist leer: der Modellordner selbst).
pub(crate) struct Ordnerquelle<'a> {
    pub(crate) ordner: &'a str,
    pub(crate) texte: &'a BTreeMap<&'a DateiPfad, &'a str>,
}

impl Ordnerquelle<'_> {
    fn pfad(&self, relativ: &str) -> Option<DateiPfad> {
        im_ordner(self.ordner, relativ)
    }
}

/// Eine Datei der Ladung (Pfad ab der Wurzel, wie [`wirknetz_kern::Gelesen::dateien`] und
/// `Modell::dateien` ihn nennen) als Pfad im Modellordner.
pub(crate) fn im_modellordner(pfad: &str) -> Option<DateiPfad> {
    DateiPfad::neu(pfad).ok()
}

/// `relativ` im Ordner `ordner`; ein Pfad in einer Bibliothek (`@std/…`) gilt ab der
/// Wurzel, gleich aus welchem Ordner.
fn im_ordner(ordner: &str, relativ: &str) -> Option<DateiPfad> {
    if wirknetz_kern::bibliothek_von(relativ).is_some() {
        return DateiPfad::neu(relativ).ok();
    }
    DateiPfad::neu(&format!("{ordner}{relativ}")).ok()
}

impl wirknetz_kern::Quelle for Ordnerquelle<'_> {
    fn text(&self, pfad: &str) -> Option<String> {
        let pfad = self.pfad(pfad)?;
        self.texte.get(&pfad).map(|t| (*t).to_owned())
    }

    /// Die Dateien unter dem Ordner (ohne ihn davor) und alle der Bibliotheken: für
    /// Vorschläge hinter `import` und die Meldung zu einer Bibliothek, die das Projekt
    /// nicht nennt.
    fn pfade(&self) -> Vec<String> {
        self.texte
            .keys()
            .filter_map(|p| {
                if p.bibliothek().is_some() {
                    return Some(p.als_str().to_owned());
                }
                p.als_str().strip_prefix(self.ordner).map(ToOwned::to_owned)
            })
            .collect()
    }
}

/// Liest die Datei `pfad` mit dem Text `text`; `import` findet die anderen Dateien in
/// `texte` (der Text von `pfad` selbst darf dort fehlen oder veraltet sein).
pub(crate) fn lies(pfad: &DateiPfad, text: &str, texte: &BTreeMap<&DateiPfad, &str>) -> Lesung {
    // Ab der Wurzel gelesen: `import "../x.wn"` aus einem Unterordner (oder aus
    // `@std/a/`) führt so nicht über die Wurzel der gelesenen Datei hinaus.
    let quelle = Ordnerquelle { ordner: "", texte };
    let gelesen = lies_modell_alles_in(text, pfad.als_str(), &quelle);
    let datei_von = |nummer: usize| -> DateiPfad {
        if nummer == wirknetz_kern::textstelle::Datei::HAUPT.nummer() {
            return pfad.clone();
        }
        gelesen
            .dateien
            .get(nummer)
            .and_then(|relativ| quelle.pfad(relativ))
            .unwrap_or_else(|| pfad.clone())
    };
    let nutzt = gelesen
        .dateien
        .iter()
        .skip(1)
        .filter_map(|relativ| quelle.pfad(relativ))
        .collect();
    let fehlende_groesse = gelesen
        .fehler
        .iter()
        .find(|f| {
            f.art == Fehlerart::Eigen && f.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
        })
        .and_then(|f| f.ursache.fehlende_groesse())
        .map(str::to_owned);
    let gelesenes = gelesen.modell.as_ref();
    // Die Sätze in jeder Sprache; gelesen wird nur einmal.
    let meldungen = Beide::bilde(|| {
        let mut meldungen: Vec<Meldung> = gelesen
            .fehler
            .iter()
            .map(|f| {
                let mut m = meldung(f, datei_von(f.stelle.datei.nummer()));
                if f.stelle.datei == wirknetz_kern::textstelle::Datei::HAUPT
                    && let Some(hinweis) = text
                        .lines()
                        .nth(f.stelle.zeile.saturating_sub(1))
                        .and_then(komma_hinweis)
                {
                    m.satz.push_str(&hinweis);
                }
                m
            })
            .collect();
        meldungen.extend(gelesen.hinweise.iter().map(|h| {
            Meldung {
                datei: datei_von(h.stelle.datei.nummer()),
                stelle: Textstelle {
                    zeile: h.stelle.zeile,
                    spalte: h.stelle.spalte,
                    laenge: h.stelle.laenge,
                },
                art: Meldungsart::Hinweis,
                satz: gelesenes
                    .and_then(|m| bausatz(m, &h.ursache))
                    .unwrap_or_else(|| h.ursache.to_string()),
                bau: bauhinweis(gelesenes, &h.ursache),
            }
        }));
        meldungen
    });
    let erster = Beide::bilde(|| gelesen.fehler.first().map(lade_fehler));
    let modell = gelesen.modell.filter(|_| gelesen.fehler.is_empty());
    Lesung {
        art: art(text),
        meldungen,
        erster,
        nutzt,
        modell,
        fehlende_groesse,
        metadaten: gelesen.metadaten,
    }
}

/// Steht in der Zeile eine Zahl mit Komma (`0,04`), ein Hinweis auf den Dezimalpunkt.
fn komma_hinweis(zeile: &str) -> Option<String> {
    let ohne_kommentar = zeile.split('#').next().unwrap_or_default();
    // Text in Anführungszeichen (Beschreibungen) zählt nicht.
    let mut in_text = false;
    let zeichen: Vec<char> = ohne_kommentar
        .chars()
        .map(|c| {
            if c == '"' {
                in_text = !in_text;
            }
            if in_text { ' ' } else { c }
        })
        .collect();
    let i = zeichen
        .windows(3)
        .position(|w| matches!(w, [a, ',', b] if a.is_ascii_digit() && b.is_ascii_digit()))?;
    // Die ganze Zahl um das Komma herum.
    let mut a = i;
    while a > 0 && zeichen.get(a - 1).is_some_and(char::is_ascii_digit) {
        a -= 1;
    }
    let mut e = i + 2;
    while zeichen.get(e + 1).is_some_and(char::is_ascii_digit) {
        e += 1;
    }
    let zahl: String = zeichen.get(a..=e)?.iter().collect();
    Some(t!(
        format!(
            " Zahlen mit Dezimalpunkt schreiben: „{}“ statt „{zahl}“.",
            zahl.replace(',', ".")
        ),
        format!(
            " Write numbers with a decimal point: “{}” instead of “{zahl}”.",
            zahl.replace(',', ".")
        )
    ))
}

/// Meldung eines Lesefehlers in der Datei `datei`.
fn meldung(f: &LeseFehler, datei: DateiPfad) -> Meldung {
    Meldung {
        datei,
        stelle: Textstelle {
            zeile: f.stelle.zeile,
            spalte: f.stelle.spalte,
            laenge: f.stelle.laenge,
        },
        art: match f.art {
            Fehlerart::Eigen => Meldungsart::Eigen,
            Fehlerart::Folge => Meldungsart::Folge,
        },
        satz: f.ursache.to_string(),
        bau: None,
    }
}

/// Ein Hinweis vom Bauen für die Oberfläche; `None` für andere Hinweise.
/// Der Satz eines Hinweises vom Bauen, Beschreibung vor Formelzeichen (C3); eine
/// Katalogspalte heißt Katalog, nicht Block (C2). `None`: den Satz des Kerns nehmen.
fn bausatz(m: &wirknetz_kern::Modell, u: &wirknetz_kern::bild::Hinweisursache) -> Option<String> {
    use wirknetz_kern::bild::Hinweisursache as H;
    match u {
        H::GroesseOhneVerwendung { groesse, baustein } => Some(t!(
            format!(
                "{} nennt kein Block und kein Teil; hier fehlt wohl noch ein Block",
                wort(m, baustein.as_deref(), groesse)
            ),
            format!(
                "{} is named by no block and no part; a block is probably still missing here",
                wort(m, baustein.as_deref(), groesse)
            )
        )),
        H::GroesseInEinemBlock {
            groesse,
            block,
            baustein,
        } => {
            let w = wort(m, baustein.as_deref(), groesse);
            Some(match katalog_von(m, baustein.as_deref(), block) {
                Some(k) => t!(
                    format!(
                        "{w} kommt nur aus der Variantentabelle {k} und steht sonst nirgends (Eingang oder Ergebnis)"
                    ),
                    format!(
                        "{w} comes only from the variant table {k} and appears nowhere else (input or result)"
                    )
                ),
                None => t!(
                    format!(
                        "{w} steht nur im Block „{block}“ und hat keine Gegenwirkung (Eingang oder Ergebnis)"
                    ),
                    format!(
                        "{w} appears only in block “{block}” and has no counterpart (input or result)"
                    )
                ),
            })
        }
        _ => None,
    }
}

/// „Kraft F“ oder nur „F“, wenn die Größe keine Beschreibung hat.
fn wort(m: &wirknetz_kern::Modell, baustein: Option<&str>, groesse: &str) -> String {
    let beschreibung = match baustein {
        None => m
            .groesse_id(groesse)
            .and_then(|g| m.groesse(g))
            .and_then(|g| g.beschreibung().map(ToOwned::to_owned)),
        Some(b) => m
            .baustein_id(b)
            .and_then(|id| m.baustein(id))
            .and_then(|b| {
                let e = b.beschreibung();
                e.groesse_id(groesse)
                    .and_then(|g| e.groesse(g))
                    .and_then(|g| g.beschreibung().map(ToOwned::to_owned))
            }),
    };
    match beschreibung {
        Some(t) if !t.trim().is_empty() => format!("{t} {groesse}"),
        _ => groesse.to_owned(),
    }
}

/// Der Katalog, wenn `block` (auf der Ebene `baustein`) eine Katalogspalte ist.
fn katalog_von(m: &wirknetz_kern::Modell, baustein: Option<&str>, block: &str) -> Option<String> {
    match baustein {
        None => katalog_der_spalte(m, block),
        Some(b) => m
            .baustein_id(b)
            .and_then(|id| m.baustein(id))
            .and_then(|b| katalog_der_spalte(b.beschreibung(), block)),
    }
}

/// Der Name des Katalogs, wenn `block` eine seiner Spalten ist.
fn katalog_der_spalte<E: wirknetz_kern::Ebene>(
    m: &wirknetz_kern::Modell<E>,
    block: &str,
) -> Option<String> {
    m.bloecke().iter().find_map(|(_, b)| match b.inhalt() {
        wirknetz_kern::Inhalt::Katalogspalte { auswahl, .. } if b.name() == block => {
            m.auswahl(*auswahl).map(|a| a.name().to_owned())
        }
        _ => None,
    })
}

fn bauhinweis(
    m: Option<&wirknetz_kern::Modell>,
    u: &wirknetz_kern::bild::Hinweisursache,
) -> Option<protokoll::Bauhinweis> {
    use protokoll::{Bauhinweis, Bauhinweisart};
    use wirknetz_kern::bild::Hinweisursache as H;
    match u {
        H::GroesseOhneVerwendung { groesse, baustein } => Some(Bauhinweis {
            element: format!("groesse:{groesse}"),
            baustein: baustein.clone(),
            art: Bauhinweisart::GroesseOhneVerwendung,
        }),
        H::GroesseInEinemBlock {
            groesse,
            block,
            baustein,
        } => Some(Bauhinweis {
            element: format!("groesse:{groesse}"),
            baustein: baustein.clone(),
            art: Bauhinweisart::GroesseInEinemBlock {
                block: block.clone(),
                katalog: m.and_then(|m| katalog_von(m, baustein.as_deref(), block)),
            },
        }),
        H::BausteinOhneVerwendung { baustein } => Some(Bauhinweis {
            element: format!("baustein:{baustein}"),
            baustein: None,
            art: Bauhinweisart::BausteinOhneVerwendung,
        }),
        H::BeschreibungFehlt { groesse, baustein } => Some(Bauhinweis {
            element: format!("groesse:{groesse}"),
            baustein: baustein.clone(),
            art: Bauhinweisart::BeschreibungFehlt,
        }),
        _ => None,
    }
}

/// Bibliothek, wenn der Text mindestens einen Baustein und außerhalb von Bausteinen nur
/// `import` hat; sonst Modell (auch leer).
fn art(text: &str) -> Dateiart {
    let quelltext = Quelltext::lies(text);
    let mut bausteine = false;
    for stueck in quelltext.stuecke() {
        let Stueckart::Element(s) = stueck.art() else {
            continue;
        };
        match s.art {
            Elementart::Baustein => bausteine = true,
            Elementart::Ende | Elementart::Nutze => {}
            Elementart::Groesse
            | Elementart::Auswahl
            | Elementart::Katalog
            | Elementart::Block
            | Elementart::Teil
            | Elementart::Punkt
            | Elementart::Daten
            | Elementart::Unschaerfe
            | Elementart::Messung
            | Elementart::Symbol
            | Elementart::Frage
            | Elementart::Werkzeug
            | Elementart::Metadaten
            | Elementart::Unbekannt => {
                if s.baustein.is_none() {
                    return Dateiart::Modell;
                }
            }
        }
    }
    if bausteine {
        Dateiart::Bibliothek
    } else {
        Dateiart::Modell
    }
}

#[cfg(test)]
mod komma_tests {
    use super::komma_hinweis;

    #[test]
    fn komma_in_zahl_aber_nicht_in_beschreibung() {
        assert_eq!(
            komma_hinweis("quantity b [m] 0,04..0,2 \"Breite\"").as_deref(),
            Some(" Zahlen mit Dezimalpunkt schreiben: „0.04“ statt „0,04“.")
        );
        assert_eq!(komma_hinweis("quantity b [m] 0.. \"Maß 1,5 fach\""), None);
    }
}
