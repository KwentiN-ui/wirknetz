//! Punkte bearbeiten: einzelne Werte und Wahlen in der Zeile `point Name: a = 1, W = S235`.
//!
//! Im Gitter der Punkte ist jede Zelle ein Paar einer solchen Zeile.
//! [`Quelltext::setze_punktwerte`] wendet eine Liste von [`Punktaenderung`]en auf einen
//! Punkt an: Wert einer Größe setzen (ersetzt den bestehenden oder hängt ein Paar an),
//! Wert entfernen, Wahl einer Auswahl setzen oder entfernen. Nur die Zeile des Punkts
//! ändert sich, und in ihr nur die betroffenen Paare; alle anderen Paare, die Abstände und
//! ein Kommentar am Zeilenende bleiben zeichengenau. Der Wert steht danach so im Text, wie
//! er übergeben wurde (`50e3` wird nicht zu `50000`).
//!
//! Der Befehl liest kein Modell und ist linear in der Länge des Texts. Er prüft am Text:
//! Der Punkt ist da und seine Zeile lesbar; jeder Name ist eine Größe (für einen Wert) oder
//! eine Auswahl oder ein Katalog (für eine Wahl) der obersten Ebene, auch als Pfad `s1.n`
//! in ein Teil; ein Wert ist eine endliche Zahl, wie der Leser sie in einem Punkt liest,
//! wahlweise mit Einheit (`20[kN]`); fehlt sie und braucht die Größe eine, schreibt der
//! Befehl die Einheit der Größe dazu ([`crate::wertangabe`]);
//! die Zeile ist eine Zeile der Auswahl. Bereich und Wertemenge der Größe prüft er nicht,
//! das meldet das Lesen. Bei einem Fehler ist der Quelltext unverändert, auch wenn frühere
//! Änderungen der Liste gegangen wären.
//!
//! Einen neuen Punkt legt [`crate::entwurf::Entwurf::Punkt`] an, entfernt wird er mit
//! [`Quelltext::entferne`], umbenannt mit [`crate::umbenennen::benenne_um`]. Wo die Paare
//! im Text stehen, sagt [`crate::Modell::punktpaare`].

use std::collections::{HashMap, HashSet};

use super::teile::{BENANNT, Fund, ersetzt};
use super::{Aenderungsfehler, Elementart, Platz, Quelltext};
use crate::ausdruck::{gefaltet, lies_zahl};
use crate::lesen::{erstes_wort, ohne_kommentar};
use crate::wertangabe::{self, Wertfehler};
use crate::zeilenname::{geschrieben, ohne_anfuehrungszeichen, teile, teile_einmal};

/// Eine Änderung an einem Punkt ([`Quelltext::setze_punktwerte`]). Namen sind Namen der
/// obersten Ebene oder Pfade in ein Teil (`s1.n`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Punktaenderung<'a> {
    /// Setzt den Wert einer Größe: ersetzt ihn, wenn der Punkt die Größe schon nennt,
    /// sonst kommt das Paar ans Ende der Zeile.
    Wert {
        /// Die Größe.
        groesse: &'a str,
        /// Der Wert als Text, so wie er im Text stehen soll.
        wert: &'a str,
    },
    /// Nimmt den Wert einer Größe aus dem Punkt.
    OhneWert {
        /// Die Größe.
        groesse: &'a str,
    },
    /// Wählt eine Zeile einer Auswahl oder eines Katalogs: ersetzt die bestehende Wahl
    /// oder hängt das Paar an.
    Wahl {
        /// Die Auswahl oder der Katalog.
        auswahl: &'a str,
        /// Der Name der Zeile.
        zeile: &'a str,
    },
    /// Nimmt die Wahl einer Auswahl aus dem Punkt.
    OhneWahl {
        /// Die Auswahl oder der Katalog.
        auswahl: &'a str,
    },
}

impl<'a> Punktaenderung<'a> {
    /// Der Name der Größe oder Auswahl, ohne Leerraum am Rand.
    fn name(&self) -> &'a str {
        match self {
            Self::Wert { groesse, .. } | Self::OhneWert { groesse } => groesse.trim(),
            Self::Wahl { auswahl, .. } | Self::OhneWahl { auswahl } => auswahl.trim(),
        }
    }

    /// Ob die Änderung eine Auswahl meint (sonst eine Größe).
    fn meint_auswahl(&self) -> bool {
        matches!(self, Self::Wahl { .. } | Self::OhneWahl { .. })
    }
}

/// Ein Paar `name = wert` in der Zeile eines Punkts, als Bytes der Zeile.
pub(super) struct Paar {
    pub(super) ganz: (usize, usize),
    /// Der Name, gefaltet.
    name: String,
    pub(super) wert: (usize, usize),
}

impl Paar {
    /// Der Name, gefaltet.
    pub(super) fn name(&self) -> &str {
        &self.name
    }
}

/// Die Zeile eines Punkts, zerlegt.
pub(super) struct Punktzeile {
    /// Byte hinter dem Doppelpunkt nach dem Namen.
    nach_doppelpunkt: usize,
    /// Byte hinter dem letzten Zeichen der Zeile vor Kommentar und Zeilenende.
    ende: usize,
    pub(super) paare: Vec<Paar>,
}

fn spanne(ganz: &str, teil: &str) -> (usize, usize) {
    let von = teil.as_ptr().addr().saturating_sub(ganz.as_ptr().addr());
    (von, von + teil.len())
}

impl Punktzeile {
    /// Zerlegt den Text eines Stücks `point`. `None`, wenn der Doppelpunkt fehlt oder ein
    /// Eintrag kein Paar `name = wert` ist.
    pub(super) fn lies(text: &str) -> Option<Self> {
        let inhalt = ohne_kommentar(text.trim_end_matches(['\n', '\r'])).trim();
        let (_, rest) = erstes_wort(inhalt);
        let (_, nach) = rest.split_once(':')?;
        let mut paare = Vec::new();
        for eintrag in teile(nach, ',').map(str::trim).filter(|e| !e.is_empty()) {
            let (name, wert) = teile_einmal(eintrag, '=')?;
            paare.push(Paar {
                ganz: spanne(text, eintrag),
                name: gefaltet(name.trim()).into_owned(),
                wert: spanne(text, wert.trim()),
            });
        }
        Some(Self {
            nach_doppelpunkt: spanne(text, nach).0,
            ende: spanne(text, inhalt).1,
            paare,
        })
    }

    /// Der Text der Zeile mit dem Paar `name = wert`: Der Wert ist ersetzt, wenn der Name
    /// schon ein Paar hat, sonst steht das Paar als letztes.
    fn mit(&self, text: &str, name: &str, wert: &str) -> String {
        let gefaltet = gefaltet(name);
        match (
            self.paare.iter().find(|p| p.name == gefaltet.as_ref()),
            self.paare.last(),
        ) {
            (Some(paar), _) => ersetzt(text, paar.wert.0, paar.wert.1, wert),
            (None, Some(letztes)) => ersetzt(
                text,
                letztes.ganz.1,
                letztes.ganz.1,
                &format!(", {name} = {wert}"),
            ),
            (None, None) => ersetzt(text, self.ende, self.ende, &format!(" {name} = {wert}")),
        }
    }

    /// Der Text der Zeile ohne das Paar von `name` (gefaltet), mit dem Komma davor oder,
    /// beim ersten Paar, dem danach; beim einzigen bleibt `point Name:`.
    fn ohne(&self, text: &str, name: &str) -> Option<String> {
        let k = self.paare.iter().position(|p| p.name == name)?;
        let (von, bis) = self.bytes_ohne(k)?;
        Some(ersetzt(text, von, bis, ""))
    }

    /// Die Bytes, die mit dem Paar `k` aus der Zeile gehen: das Paar mit dem Komma davor
    /// oder, beim ersten, dem danach.
    pub(super) fn bytes_ohne(&self, k: usize) -> Option<(usize, usize)> {
        let paar = self.paare.get(k)?;
        let davor = k.checked_sub(1).and_then(|i| self.paare.get(i));
        Some(match (davor, self.paare.get(k + 1)) {
            (Some(davor), _) => (davor.ganz.1, paar.ganz.1),
            (None, Some(danach)) => (paar.ganz.0, danach.ganz.0),
            (None, None) => (self.nach_doppelpunkt, paar.ganz.1),
        })
    }
}

/// Die gefalteten Namen (ohne Anführungszeichen) der Zeilen einer Variantentabelle
/// (die Zeilen `x` oder `x: 1, 2` unter ihrem Kopf), aus dem Text ihres Stücks.
fn zeilen_von(fund: &Fund) -> HashSet<String> {
    fund.text
        .lines()
        .map(|z| ohne_kommentar(z).trim())
        .filter(|z| !z.is_empty())
        .skip(1)
        .map(|z| gefaltet(ohne_anfuehrungszeichen(crate::lesen::tabellenzeile(z).0)).into_owned())
        .filter(|z| !z.is_empty())
        .collect()
}

/// Der Wert `wert` der Größe `name` (gefunden als `fund`), wie er im Punkt stehen soll:
/// mit der Einheit der Größe, wenn er keine trägt und sie eine braucht
/// ([`crate::wertangabe`]).
///
/// # Errors
/// [`Aenderungsfehler::KeineZahl`], [`Aenderungsfehler::Werteinheit`] für eine unlesbare
/// oder unpassende Einheit.
pub(super) fn geschriebener_wert(
    name: &str,
    wert: &str,
    fund: &Fund,
) -> Result<String, Aenderungsfehler> {
    let wert = wert.trim();
    let keine_zahl = || Aenderungsfehler::KeineZahl {
        groesse: name.to_owned(),
        wert: wert.to_owned(),
    };
    let Some(groesse) = fund.groesse() else {
        return lies_zahl(wert)
            .map(|_| wert.to_owned())
            .map_err(|_| keine_zahl());
    };
    match wertangabe::lies_wert(wert, &groesse) {
        Ok(_) | Err(Wertfehler::EinheitFehlt { .. }) => {
            Ok(wertangabe::mit_einheit(wert, groesse.einheit()))
        }
        Err(Wertfehler::KeineZahl { .. }) => Err(keine_zahl()),
        Err(fehler) => Err(Aenderungsfehler::Werteinheit {
            groesse: name.to_owned(),
            fehler: Box::new(fehler),
        }),
    }
}

/// Was [`Quelltext::uebernimm_beispiel`] getan hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beispieluebernahme {
    /// Der Platz des Punkts.
    pub platz: Platz,
    /// Ob der Punkt neu angelegt wurde.
    pub angelegt: bool,
    /// Die Pfade (`f1.c`), die der Punkt schon nannte: Ihr Wert blieb, wie er war.
    pub uebersprungen: Vec<String>,
}

impl Quelltext {
    /// Schreibt die Werte des Beispielpunkts `beispiel` eines Bausteins mit dem Namen des
    /// Teils davor (`f1.c = 12[N/mm]`) in den Punkt `punkt` der obersten Ebene; gibt es ihn
    /// nicht, wird er angelegt. Werte und Wahlen stehen danach so wie im Baustein (mit
    /// ihrer Einheit). Nennt der Punkt einen Pfad schon, bleibt sein Wert, und der Pfad
    /// steht in [`Beispieluebernahme::uebersprungen`]. Liest kein Modell; ob die Pfade
    /// gelten, meldet das Lesen.
    ///
    /// # Errors
    /// Was [`Quelltext::fuege_entwurf_ein`] für einen neuen Punkt meldet (ungültiger
    /// Name); [`Aenderungsfehler::PunktUnlesbar`]. Der Quelltext ist dann unverändert.
    pub fn uebernimm_beispiel(
        &mut self,
        punkt: &str,
        teil: &str,
        beispiel: &crate::Beispielpunkt,
    ) -> Result<Beispieluebernahme, Aenderungsfehler> {
        let mut neu = self.clone();
        let angelegt = neu.finde(Elementart::Punkt, punkt, None).is_none();
        if angelegt {
            neu.fuege_entwurf_ein(
                None,
                &crate::entwurf::Entwurf::Punkt {
                    name: punkt.trim().to_owned(),
                    werte: Vec::new(),
                    wahlen: Vec::new(),
                },
            )?;
        }
        let platz = neu.finde(Elementart::Punkt, punkt, None).ok_or_else(|| {
            Aenderungsfehler::UnbekannterName {
                name: punkt.trim().to_owned(),
            }
        })?;
        let unlesbar = || Aenderungsfehler::PunktUnlesbar {
            name: punkt.trim().to_owned(),
        };
        let mut text = neu
            .stuecke
            .get(platz.0)
            .map(|s| s.text.clone())
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        let mut uebersprungen = Vec::new();
        for wert in &beispiel.werte {
            let pfad = format!("{}.{}", teil.trim(), wert.name);
            let zeile = Punktzeile::lies(&text).ok_or_else(unlesbar)?;
            let schon = gefaltet(&pfad);
            if zeile.paare.iter().any(|p| p.name == schon.as_ref()) {
                uebersprungen.push(pfad);
                continue;
            }
            text = zeile.mit(&text, &pfad, &wert.wert);
        }
        if let Some(stueck) = neu.stuecke.get_mut(platz.0) {
            stueck.text = text;
        }
        *self = neu;
        Ok(Beispieluebernahme {
            platz,
            angelegt,
            uebersprungen,
        })
    }

    /// Die Größen, Auswahlen und Kataloge der obersten Ebene mit diesen gefalteten Namen,
    /// in einem Durchgang.
    fn funde(&self, namen: &HashSet<String>) -> HashMap<String, Fund> {
        let mut funde = HashMap::with_capacity(namen.len());
        for stueck in &self.stuecke {
            let Some(k) = stueck.schluessel() else {
                continue;
            };
            if k.baustein.is_none() && k.art == Elementart::Katalog {
                // Eine Größe im Kopf einer Tabelle gilt wie ihre `quantity`-Zeile.
                for (name, text) in super::katalog::kopfgroessen(&stueck.text) {
                    if namen.contains(&name) {
                        funde.entry(name).or_insert(Fund {
                            art: Elementart::Groesse,
                            text,
                        });
                    }
                }
            }
            if k.baustein.is_none() && BENANNT.contains(&k.art) && namen.contains(&k.name) {
                funde.entry(k.name.clone()).or_insert_with(|| Fund {
                    art: k.art,
                    text: stueck.text.clone(),
                });
            }
        }
        funde
    }

    /// Nimmt den Wert der Größe `name` aus allen Punkten der obersten Ebene, die ihn nennen:
    /// Eine Größe, die Spalte einer Tabelle wird, setzt ihr Wert nicht mehr der Punkt.
    pub(super) fn werte_aus_punkten(&mut self, name: &str) {
        let punkte: Vec<String> = self
            .stuecke
            .iter()
            .filter_map(|s| s.schluessel())
            .filter(|k| k.art == Elementart::Punkt && k.baustein.is_none())
            .map(|k| k.name.clone())
            .collect();
        for punkt in punkte {
            let nennt = self
                .punktpaare(Some(&punkt))
                .is_some_and(|(_, paare)| paare.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)));
            if nennt {
                let _ =
                    self.setze_punktwerte(&punkt, &[Punktaenderung::OhneWert { groesse: name }]);
            }
        }
    }

    /// Die Namen aller Punkte der obersten Ebene in der Reihenfolge des Textes.
    #[must_use]
    pub fn punktnamen(&self) -> Vec<String> {
        self.stuecke
            .iter()
            .filter_map(|s| s.schluessel())
            .filter(|k| k.art == Elementart::Punkt && k.baustein.is_none())
            .map(|k| k.name.clone())
            .collect()
    }

    /// Name und Paare `(Name, Wert als Text)` des Punkts `punkt` (ohne Namen: der erste
    /// Punkt des Texts), in der Reihenfolge der Zeile; `None` ohne solchen Punkt oder wenn
    /// seine Zeile unlesbar ist.
    #[must_use]
    pub fn punktpaare(&self, punkt: Option<&str>) -> Option<(String, Vec<(String, String)>)> {
        let stueck = self.stuecke.iter().find(|s| {
            s.schluessel().is_some_and(|k| {
                k.art == Elementart::Punkt
                    && k.baustein.is_none()
                    && punkt.is_none_or(|p| k.name == gefaltet(p.trim()))
            })
        })?;
        let zeile = Punktzeile::lies(&stueck.text)?;
        let teil = |(von, bis): (usize, usize)| stueck.text.get(von..bis).unwrap_or_default();
        let paare = zeile
            .paare
            .iter()
            .map(|p| {
                let ganz = teil(p.ganz);
                let name = ganz.split_once('=').map_or(ganz, |(n, _)| n).trim();
                (name.to_owned(), teil(p.wert).to_owned())
            })
            .collect();
        let name = stueck
            .schluessel()
            .map(|k| k.name.clone())
            .unwrap_or_default();
        Some((name, paare))
    }

    /// Wendet `aenderungen` der Reihe nach auf den Punkt `point` an und gibt seinen Platz,
    /// siehe [`crate::quelltext`] und [`Punktaenderung`]. Nur die Zeile des Punkts ändert
    /// sich, alle anderen Paare bleiben zeichengenau. Kein Lesen des Modells, linear in der
    /// Länge des Texts. Alles oder nichts.
    ///
    /// # Errors
    /// [`Aenderungsfehler::UnbekannterName`] für einen Punkt, eine Größe oder eine
    /// Auswahl, die es nicht gibt; [`Aenderungsfehler::PunktUnlesbar`];
    /// [`Aenderungsfehler::FalscherPunkteintrag`] für eine Zahl an einer Auswahl oder
    /// eine Wahl an einer Größe; [`Aenderungsfehler::KeineZahl`];
    /// [`Aenderungsfehler::KeineZeile`]; [`Aenderungsfehler::KeinPunktwert`], wenn es
    /// nichts zu entfernen gibt. Der Quelltext ist dann unverändert.
    pub fn setze_punktwerte(
        &mut self,
        punkt: &str,
        aenderungen: &[Punktaenderung<'_>],
    ) -> Result<Platz, Aenderungsfehler> {
        let unbekannt = |name: &str| Aenderungsfehler::UnbekannterName {
            name: name.trim().to_owned(),
        };
        let platz = self
            .finde(Elementart::Punkt, punkt, None)
            .ok_or_else(|| unbekannt(punkt))?;
        let unlesbar = || Aenderungsfehler::PunktUnlesbar {
            name: punkt.trim().to_owned(),
        };
        let mut text = self
            .stuecke
            .get(platz.0)
            .map(|s| s.text.clone())
            .ok_or(Aenderungsfehler::KeinPlatz { platz })?;
        // Einfache Namen in einem Durchgang, Pfade einzeln über ihre Teile.
        let einfache: HashSet<String> = aenderungen
            .iter()
            .map(Punktaenderung::name)
            .filter(|n| !n.contains('.'))
            .map(|n| gefaltet(n).into_owned())
            .collect();
        let funde = self.funde(&einfache);
        for aenderung in aenderungen {
            let name = aenderung.name();
            let gefalteter = gefaltet(name);
            let geloest;
            let fund = if name.contains('.') {
                geloest = self.loese(None, name);
                geloest.as_ref()
            } else {
                funde.get(gefalteter.as_ref())
            }
            .filter(|f| f.art != Elementart::Teil)
            .ok_or_else(|| unbekannt(name))?;
            let ist_auswahl = fund.art != Elementart::Groesse;
            if ist_auswahl != aenderung.meint_auswahl() {
                return Err(Aenderungsfehler::FalscherPunkteintrag {
                    name: name.to_owned(),
                    ist_auswahl,
                });
            }
            let zeile = Punktzeile::lies(&text).ok_or_else(unlesbar)?;
            text = match *aenderung {
                Punktaenderung::Wert { wert, .. } => {
                    let wert = geschriebener_wert(name, wert, fund)?;
                    zeile.mit(&text, name, &wert)
                }
                Punktaenderung::Wahl { zeile: wahl, .. } => {
                    let wahl = wahl.trim();
                    if !zeilen_von(fund).contains(gefaltet(wahl).as_ref()) {
                        return Err(Aenderungsfehler::KeineZeile {
                            auswahl: name.to_owned(),
                            zeile: wahl.to_owned(),
                        });
                    }
                    zeile.mit(&text, name, &geschrieben(wahl))
                }
                Punktaenderung::OhneWert { .. } | Punktaenderung::OhneWahl { .. } => zeile
                    .ohne(&text, &gefalteter)
                    .ok_or_else(|| Aenderungsfehler::KeinPunktwert {
                        punkt: punkt.trim().to_owned(),
                        name: name.to_owned(),
                    })?,
            };
        }
        if let Some(stueck) = self.stuecke.get_mut(platz.0) {
            stueck.text = text;
        }
        Ok(platz)
    }
}
