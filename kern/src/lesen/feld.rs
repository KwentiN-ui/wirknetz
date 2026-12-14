//! Lesen von Laufgrößen (`domain x [m] 0..L "…"`) und Verläufen (`quantity w(x) [m]`).
//!
//! Im ersten Durchgang legt der Leser die Größe der Laufgröße und jeden Verlauf als
//! gewöhnliche Größe an und merkt sich, was offen ist: Die Grenzen einer Laufgröße sind
//! Formeln und dürfen Größen nennen, die erst weiter unten stehen; ein Verlauf darf vor
//! seiner Laufgröße stehen. Direkt nach dem ersten Durchgang, vor den Blöcken, setzt
//! [`setze_offene`] die Rollen.

use super::{
    Abbruch, LeseUrsache, Roh, Sammler, Seite, Zeile, erstes_wort, groesse_mit_einheit, roh,
};
use crate::ausdruck::{self, Ausdruck};
use crate::id::GroesseId;
use crate::modell::{ModellBauer, ModellFehler};
use crate::textstelle::Element;

/// Eine Laufgröße oder ein Verlauf, deren Rolle noch zu setzen ist.
pub(super) enum Offen<'a> {
    /// `domain x [m] von..bis`: die Größe, die Texte der Grenzen und der ganze Bereich.
    Lauf {
        groesse: GroesseId,
        von: &'a str,
        bis: &'a str,
        bereich: &'a str,
        zeile: Zeile<'a>,
    },
    /// `quantity w(x)`: der Verlauf, der Name der Laufgröße und das Stück `w(x)`.
    Feld {
        groesse: GroesseId,
        lauf: &'a str,
        stueck: &'a str,
        zeile: Zeile<'a>,
    },
}

/// Trennt `w(x)` in Name und Laufgröße; `None` ohne Klammer.
pub(crate) fn name_und_lauf(wort: &str) -> Option<(&str, &str)> {
    let innen = wort.strip_suffix(')')?;
    let (name, lauf) = innen.split_once('(')?;
    Some((name.trim(), lauf.trim()))
}

/// Der Name einer `domain`-Zeile ohne Spanne (`domain Time [s] "Zeit"`), auf oberster Ebene
/// eine geteilte Laufgröße; `None` mit Spanne oder ohne lesbare Einheit.
pub(crate) fn ohne_spanne(rest: &str) -> Option<&str> {
    let (name, danach) = erstes_wort(rest);
    if name.is_empty() || name.contains('(') {
        return None;
    }
    let (_, nach_einheit) = danach.trim_start().strip_prefix('[')?.split_once(']')?;
    let ende = crate::mehrsprachig::anfang(nach_einheit).unwrap_or(nach_einheit.len());
    nach_einheit.get(..ende)?.trim().is_empty().then_some(name)
}

/// Liest eine geteilte Laufgröße (`domain Time [s] "Zeit"` auf oberster Ebene) aus ihrer
/// Zeile; `pfad` ist die Datei, in der sie steht. `None`, wenn die Zeile fehlerhaft ist
/// (gemeldet).
pub(crate) fn lies_geteilten(
    baustein: &crate::baustein::RohBaustein<'_>,
    pfad: &str,
    sammler: &mut Sammler<'_, '_>,
) -> Result<Option<crate::feld::GeteilterLauf>, Abbruch> {
    let Some(zeile) = baustein.zeilen.first() else {
        return Ok(None);
    };
    let ergebnis = (|| {
        let (name, rest) = erstes_wort(zeile.rest);
        crate::modell::pruefe_groessenname(name).map_err(|f| roh(name, f))?;
        let (mut groesse, rest) = groesse_mit_einheit(name, rest)?;
        if let Some((beschreibung, nach)) = super::lies_beschreibung(rest.trim_start())? {
            groesse = groesse.mit_beschreibung(beschreibung);
            let nach = nach.trim();
            if !nach.is_empty() {
                return Err(roh(
                    nach,
                    LeseUrsache::UnerwarteterText {
                        text: nach.to_owned(),
                    },
                ));
            }
        }
        let herkunft = crate::feld::Laufherkunft::neu(pfad, &crate::ausdruck::gefaltet(name));
        Ok(crate::feld::GeteilterLauf::neu(herkunft, groesse))
    })();
    sammler.element(zeile, ergebnis)
}

/// Liest den Rest einer `domain`-Zeile und legt die Größe an; die Grenzen bleiben offen.
pub(super) fn lies_lauf<'a>(
    zeile: &Zeile<'a>,
    bauer: &mut ModellBauer,
    sammler: &mut Sammler<'_, '_>,
    offen: &mut Vec<Offen<'a>>,
) -> Result<(), Abbruch> {
    let ergebnis = lauf_teile(zeile.rest).and_then(|(groesse, name, bereich, von, bis)| {
        bauer
            .groesse(groesse)
            .map_err(|f| roh(name, f))
            .map(|id| (id, name, bereich, von, bis))
    });
    if let Some((id, name, bereich, von, bis)) = sammler.element(zeile, ergebnis)? {
        let fundort = sammler.fundort(name, zeile.nummer, zeile.nummer);
        bauer.fundort(Element::Groesse(id), fundort);
        offen.push(Offen::Lauf {
            groesse: id,
            von,
            bis,
            bereich,
            zeile: *zeile,
        });
    }
    Ok(())
}

/// Stücke einer `domain`-Zeile: Größe, Name, Bereich, untere und obere Grenze.
type Laufteile<'a> = (crate::modell::Groesse, &'a str, &'a str, &'a str, &'a str);

fn lauf_teile(rest: &str) -> Result<Laufteile<'_>, Roh<'_>> {
    let ganz = rest;
    let (name, rest) = erstes_wort(rest);
    if name.is_empty() {
        return Err(roh(ganz, LeseUrsache::NameFehlt));
    }
    let (mut groesse, rest) = groesse_mit_einheit(name, rest)?;
    let rest = rest.trim_start();
    let ende = crate::mehrsprachig::anfang(rest).unwrap_or(rest.len());
    let (bereich, danach) = rest.split_at(ende);
    let bereich = bereich.trim_end();
    let Some((von, bis)) = bereich.split_once("..") else {
        return Err(roh(
            if bereich.is_empty() { ganz } else { bereich },
            LeseUrsache::LaufOhneBereich {
                name: name.to_owned(),
            },
        ));
    };
    let danach = danach.trim_start();
    if let Some((beschreibung, nach)) = super::lies_beschreibung(danach)? {
        groesse = groesse.mit_beschreibung(beschreibung);
        let nach = nach.trim();
        if !nach.is_empty() {
            return Err(roh(
                nach,
                LeseUrsache::UnerwarteterText {
                    text: nach.to_owned(),
                },
            ));
        }
    }
    Ok((groesse, name, bereich, von.trim(), bis.trim()))
}

/// Setzt die Rollen: zuerst alle Laufgrößen (ihre Grenzen nennen jetzt bekannte Größen),
/// dann die Verläufe.
pub(super) fn setze_offene(
    offen: Vec<Offen<'_>>,
    bauer: &mut ModellBauer,
    vorlagen: &crate::baustein::Vorlagen,
    sammler: &mut Sammler<'_, '_>,
) -> Result<(), Abbruch> {
    let (laeufe, felder): (Vec<_>, Vec<_>) = offen
        .into_iter()
        .partition(|o| matches!(o, Offen::Lauf { .. }));
    for lauf in laeufe {
        let Offen::Lauf {
            groesse,
            von,
            bis,
            bereich,
            zeile,
        } = lauf
        else {
            continue;
        };
        let ergebnis = grenzen(bauer, von, bis).and_then(|(a, b)| {
            bauer
                .lauf(groesse, a, b)
                .map(|_| ())
                .map_err(|f| roh(bereich, f))
        });
        sammler.element(&zeile, ergebnis)?;
    }
    for feld in felder {
        let Offen::Feld {
            groesse,
            lauf,
            stueck,
            zeile,
        } = feld
        else {
            continue;
        };
        // Eine geteilte Laufgröße, die die Datei sieht, entsteht hier beim ersten Verlauf
        // über ihr (im Baustein); dieselbe Herkunft ist dieselbe Größe.
        let gefunden = bauer.groesse_id(lauf).map(Ok).or_else(|| {
            vorlagen
                .finde_lauf(lauf, zeile.datei)
                .map(|g| bauer.geteilter_lauf(&std::sync::Arc::clone(g), lauf))
        });
        let ergebnis = if let Some(l) = gefunden {
            l.and_then(|l| bauer.feld(groesse, l))
                .map_err(|f| roh(stueck, f))
        } else {
            let name = bauer
                .groesse_von(groesse)
                .map(|g| g.name().to_owned())
                .unwrap_or_default();
            Err(roh(
                stueck,
                ModellFehler::Feld(Box::new(crate::feld::FeldFehler::KeineLaufgroesse {
                    feld: name,
                    name: lauf.to_owned(),
                })),
            ))
        };
        sammler.element(&zeile, ergebnis)?;
    }
    Ok(())
}

/// Liest die beiden Grenzen als Formeln.
fn grenzen<'a>(
    bauer: &ModellBauer,
    von: &'a str,
    bis: &'a str,
) -> Result<(Ausdruck, Ausdruck), Roh<'a>> {
    let finde = |name: &str| bauer.groesse_id(name);
    let lies = |text: &'a str, seite: Seite| {
        ausdruck::lies(text, &finde)
            .map_err(|fehler| roh(text, LeseUrsache::Formel { seite, fehler }))
    };
    Ok((lies(von, Seite::Links)?, lies(bis, Seite::Rechts)?))
}

impl<'a> Offen<'a> {
    /// Ein Verlauf aus einer `quantity`-Zeile.
    pub(super) fn feld(
        groesse: GroesseId,
        lauf: &'a str,
        stueck: &'a str,
        zeile: Zeile<'a>,
    ) -> Self {
        Self::Feld {
            groesse,
            lauf,
            stueck,
            zeile,
        }
    }
}
