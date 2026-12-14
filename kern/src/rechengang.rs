//! Formeln der Ausgabegrößen (Meilenstein 11): wie sich die gesuchten Größen am Ort einer
//! Lösung aus den bekannten zusammensetzen.
//!
//! Das Modell ist ungerichtet; eine Formel ist daher eine Sicht am Ort einer gelösten Frage,
//! wie Waage und Stützen. Es gibt drei Sichten:
//!
//! 1. Der [`Rechengang`]: die Schritte in Lösereihenfolge, jeder nach seiner Unbekannten
//!    umgestellt ([`Schritt::Formel`]) oder als numerisch gekennzeichnet.
//! 2. Die [`Eingesetzt`]e Formel einer Größe nur über bekannte Größen, wenn alle Schritte
//!    auf ihrem Weg Formeln sind und sie klein bleibt.
//! 3. Die [`Naeherung`] am Ort aus den Einflüssen der Lösung.
//!
//! Grundsatz: Keine Formel, die am Ort nicht den gelösten Wert ergibt. Jede umgestellte und
//! jede eingesetzte Formel besteht eine Probe am Ort ([`GENAUIGKEIT_PROBE`]).

use std::collections::{BTreeSet, HashMap};
use std::f64::consts::{FRAC_PI_2, PI};
use std::fmt::{self, Write as _};

use crate::antwort::{Einfluss, Richtung, Wirkform};
use crate::ausdruck::{Ausdruck, Funktion};
use crate::fall::Fallwahl;
use crate::id::AuswahlId;
use crate::id::GroesseId;
use crate::kennlinie::{Kennlinie, Segmentwahl};
use crate::modell::{StaerkePort, Wertart, Zeilenwahl};
use crate::rechnen::{Belegung, Loesung, Mass, bezugswerte};
use crate::struktur::{GepruefteFrage, Seiten};
use crate::zusatz::Blockkennung;

/// Größte Zahl von Knoten einer eingesetzten Formel. Darüber ist sie
/// [`Eingesetzt::ZuGross`].
pub const GRENZE_EINGESETZT: u64 = 200;

/// Genauigkeit der Probe am Ort: relativ für positive Größen, bezogen auf die Breite des
/// Bereichs für Größen mit Vorzeichen.
pub const GENAUIGKEIT_PROBE: f64 = 1e-9;

/// Warum ein Teil mit einem Block nicht als Formel umgestellt wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grund {
    /// Die Unbekannte kommt nicht genau einmal in der Gleichung vor.
    Mehrfach {
        /// Wie oft sie vorkommt.
        anzahl: usize,
    },
    /// Die Umkehrung einer Winkelfunktion gibt nur ihren Hauptwert; der gelöste Wert liegt
    /// auf einem anderen Ast.
    AndererAst,
    /// Die umgestellte Formel ergibt am Ort nicht den gelösten Wert.
    ProbeGescheitert,
    /// Der Weg zur Unbekannten führt durch `min`, `max` oder `abs`. Diese haben einen Knick
    /// und werden nicht umgestellt.
    Knick,
    /// Der Block ist keine Gleichung. Kommt in einer gelösten Frage nicht vor.
    KeineGleichung,
    /// Der Weg zur Unbekannten führt durch einen Verlauf (`der(w)`, `w(L)`, `max(w)` …);
    /// der Rechengang für Verläufe kommt später.
    Verlauf,
    /// Das Umstellen fand die Unbekannte nicht, obwohl sie einmal vorkommt. Kommt nicht vor.
    Intern,
}

impl fmt::Display for Grund {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Mehrfach { anzahl } => {
                schreibe!(
                    f,
                    "die Größe kommt {anzahl} Mal in der Gleichung vor",
                    "the quantity occurs {anzahl} times in the equation"
                )
            }
            Self::AndererAst => schreibe!(
                f,
                "die Umkehrung gibt nur den Hauptwert, der gelöste Wert liegt auf einem anderen Ast",
                "the inverse only gives the principal value, the solved value lies on another branch"
            ),
            Self::ProbeGescheitert => schreibe!(
                f,
                "die umgestellte Formel ergibt am Ort nicht den gelösten Wert",
                "the rearranged formula does not give the solved value at the location"
            ),
            Self::Knick => schreibe!(
                f,
                "die Größe steht in min, max oder abs, diese werden nicht umgestellt",
                "the quantity is inside min, max or abs, these are not rearranged"
            ),
            Self::KeineGleichung => schreibe!(
                f,
                "der Block ist keine Gleichung",
                "the block is not an equation"
            ),
            Self::Verlauf => schreibe!(
                f,
                "der Weg führt durch einen Verlauf; der Rechengang für Verläufe kommt später",
                "the way leads through a field; the derivation for fields comes later"
            ),
            Self::Intern => schreibe!(
                f,
                "interner Fehler beim Umstellen",
                "internal error while rearranging"
            ),
        }
    }
}

/// Wo eine umgestellte oder eingesetzte Formel gilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gueltigkeit {
    /// Überall, wo sie einen Wert hat.
    Allgemein,
    /// Nur auf dem Ast des Orts: Beim Umstellen wurde das Vorzeichen einer Wurzel gewählt
    /// (Potenz mit der Unbekannten in der Basis) oder der Hauptwert einer Winkelfunktion
    /// genommen. Auf einem anderen Ast hat die Gleichung weitere Lösungen.
    AstDesOrts,
    /// Nur im Fall oder Segment des Orts: Die Formel stammt aus dem aktiven Fall eines
    /// Fallblocks oder dem aktiven Segment einer Kennlinie, oder eine eingesetzte Formel
    /// enthält solche Schritte. Außerhalb davon gilt eine andere Gleichung.
    ImFall {
        /// Die Fälle, in der Reihenfolge des Rechengangs.
        faelle: Vec<Fallwahl>,
        /// Die Segmente von Kennlinien, in der Reihenfolge des Rechengangs. Fälle und
        /// Segmente sind nicht beide leer.
        segmente: Vec<Segmentwahl>,
        /// Zusätzlich nur auf dem Ast des Orts, siehe [`Gueltigkeit::AstDesOrts`].
        ast_des_orts: bool,
    },
    /// Nur nahe dem Bezug der Frage ([`GepruefteFrage::bezug`]): Die Formel stammt aus
    /// einem Stärke-Block oder eine eingesetzte Formel enthält einen solchen Schritt. Das
    /// Potenzgesetz ist eine Näherung um den Bezug; je weiter davon entfernt, desto
    /// ungenauer, außer der wahre Zusammenhang ist selbst ein Potenzgesetz.
    NaheBezug {
        /// Zusätzlich nur in diesen Fällen, siehe [`Gueltigkeit::ImFall`].
        faelle: Vec<Fallwahl>,
        /// Zusätzlich nur in diesen Segmenten, siehe [`Gueltigkeit::ImFall`].
        segmente: Vec<Segmentwahl>,
        /// Zusätzlich nur auf dem Ast des Orts, siehe [`Gueltigkeit::AstDesOrts`].
        ast_des_orts: bool,
    },
    /// Nur für die Wahl des Orts: Die Formel stammt aus einer Katalogspalte (der Wert der
    /// gewählten Zeile) oder eine eingesetzte Formel enthält einen solchen Schritt. Mit
    /// einer anderen Zeile gilt ein anderer Wert.
    FuerDieWahl {
        /// Die Wahlen, in der Reihenfolge des Rechengangs, mindestens eine.
        wahlen: Vec<Zeilenwahl>,
        /// Was außerdem gilt; nie selbst `FuerDieWahl`.
        dazu: Box<Gueltigkeit>,
    },
}

impl Gueltigkeit {
    /// Die engere zweier Gültigkeiten: Fälle und Segmente beider, Ast des Orts und Nähe
    /// zum Bezug, wenn eine sie verlangt.
    #[must_use]
    pub fn und(self, andere: Self) -> Self {
        let (mut wahlen, ohne) = self.ohne_wahl();
        let (weitere, andere) = andere.ohne_wahl();
        for wahl in weitere {
            if !wahlen.contains(&wahl) {
                wahlen.push(wahl);
            }
        }
        let dazu = ohne.und_ohne_wahl(andere);
        if wahlen.is_empty() {
            dazu
        } else {
            Self::FuerDieWahl {
                wahlen,
                dazu: Box::new(dazu),
            }
        }
    }

    /// Die Wahlen und was ohne sie gilt.
    fn ohne_wahl(self) -> (Vec<Zeilenwahl>, Self) {
        match self {
            Self::FuerDieWahl { wahlen, dazu } => {
                let (mehr, dazu) = dazu.ohne_wahl();
                let mut alle = wahlen;
                alle.extend(mehr);
                (alle, dazu)
            }
            andere @ (Self::Allgemein
            | Self::AstDesOrts
            | Self::ImFall { .. }
            | Self::NaheBezug { .. }) => (Vec::new(), andere),
        }
    }

    /// [`Gueltigkeit::and`] für zwei Gültigkeiten ohne Wahl.
    fn und_ohne_wahl(self, andere: Self) -> Self {
        let teile = |g: Self| match g {
            // `FuerDieWahl` kommt nicht vor: `und` nimmt die Wahlen vorher heraus.
            Self::Allgemein | Self::FuerDieWahl { .. } => (Vec::new(), Vec::new(), false, false),
            Self::AstDesOrts => (Vec::new(), Vec::new(), true, false),
            Self::ImFall {
                faelle,
                segmente,
                ast_des_orts,
            } => (faelle, segmente, ast_des_orts, false),
            Self::NaheBezug {
                faelle,
                segmente,
                ast_des_orts,
            } => (faelle, segmente, ast_des_orts, true),
        };
        let (mut faelle, mut segmente, ast_a, nahe_a) = teile(self);
        let (weitere, weitere_segmente, ast_b, nahe_b) = teile(andere);
        for wahl in weitere {
            if !faelle.contains(&wahl) {
                faelle.push(wahl);
            }
        }
        for wahl in weitere_segmente {
            if !segmente.contains(&wahl) {
                segmente.push(wahl);
            }
        }
        let ast_des_orts = ast_a || ast_b;
        if nahe_a || nahe_b {
            return Self::NaheBezug {
                faelle,
                segmente,
                ast_des_orts,
            };
        }
        match (faelle.is_empty() && segmente.is_empty(), ast_des_orts) {
            (true, false) => Self::Allgemein,
            (true, true) => Self::AstDesOrts,
            (false, _) => Self::ImFall {
                faelle,
                segmente,
                ast_des_orts,
            },
        }
    }
}

/// Ein Schritt des Rechengangs: ein Teil der Frage.
#[derive(Debug, Clone, PartialEq)]
pub enum Schritt {
    /// Teil mit einem Block, nach seiner Unbekannten umgestellt. `ausdruck` enthält nur
    /// bekannte Größen und Größen früherer Schritte und ergibt am Ort den gelösten Wert.
    Formel {
        /// Die Unbekannte.
        groesse: GroesseId,
        /// Der Block.
        block: Blockkennung,
        /// `quantity = ausdruck`.
        ausdruck: Ausdruck,
        /// Ob die Formel allgemein gilt oder nur auf dem Ast des Orts.
        gueltigkeit: Gueltigkeit,
    },
    /// Teil mit einem Block, der nicht umgestellt wird; die Größe wird numerisch gelöst.
    Numerisch {
        /// Die Unbekannte.
        groesse: GroesseId,
        /// Der Block.
        block: Blockkennung,
        /// Warum keine Formel.
        grund: Grund,
    },
    /// Teil mit mehreren Blöcken (Schleife), gemeinsam numerisch gelöst.
    Gemeinsam {
        /// Paare aus Block und zugeordneter Größe.
        paare: Vec<(Blockkennung, GroesseId)>,
    },
}

impl Schritt {
    /// Größen, die der Schritt bestimmt.
    pub fn groessen(&self) -> impl Iterator<Item = GroesseId> + '_ {
        let (eine, paare) = match self {
            Self::Formel { groesse, .. } | Self::Numerisch { groesse, .. } => {
                (Some(*groesse), [].as_slice())
            }
            Self::Gemeinsam { paare } => (None, paare.as_slice()),
        };
        eine.into_iter().chain(paare.iter().map(|(_, g)| *g))
    }

    /// Blöcke des Schritts.
    pub fn bloecke(&self) -> impl Iterator<Item = Blockkennung> + '_ {
        let (einer, paare) = match self {
            Self::Formel { block, .. } | Self::Numerisch { block, .. } => {
                (Some(*block), [].as_slice())
            }
            Self::Gemeinsam { paare } => (None, paare.as_slice()),
        };
        einer.into_iter().chain(paare.iter().map(|(b, _)| *b))
    }
}

/// Der Weg zu einem Ziel: die Schritte, von denen es abhängt, und die bekannten Größen.
#[derive(Debug, Clone, PartialEq)]
pub struct Weg<'r> {
    schritte: Vec<&'r Schritt>,
    bekannt: Vec<GroesseId>,
}

impl<'r> Weg<'r> {
    /// Schritte in Lösereihenfolge, der des Ziels zuletzt.
    #[must_use]
    pub fn schritte(&self) -> &[&'r Schritt] {
        &self.schritte
    }

    /// Bekannte Größen, die in diesen Schritten vorkommen, aufsteigend nach Kennung.
    #[must_use]
    pub fn bekannt(&self) -> &[GroesseId] {
        &self.bekannt
    }
}

/// Die eingesetzte Formel einer Größe.
#[derive(Debug, Clone, PartialEq)]
pub enum Eingesetzt {
    /// Alle Schritte auf dem Weg sind Formeln; eingesetzt bleiben nur bekannte Größen.
    /// Die Formel besteht die Probe am Ort.
    Geschlossen {
        /// Die Formel.
        ausdruck: Ausdruck,
        /// Nur auf dem Ast des Orts, sobald ein Schritt auf dem Weg es ist.
        gueltigkeit: Gueltigkeit,
    },
    /// Ein Schritt auf dem Weg ist numerisch oder gemeinsam; der erste davon.
    NichtGeschlossen {
        /// Der erste solche Schritt in Lösereihenfolge.
        schritt: Schritt,
    },
    /// Die Formel hätte mehr als [`GRENZE_EINGESETZT`] Knoten. Gezählt, ohne sie zu bauen;
    /// gemeinsame Zwischengrößen zählen bei jedem Vorkommen.
    ZuGross {
        /// Zahl der Knoten, höchstens `u64::MAX`.
        knoten: u64,
    },
    /// Alle Schritte bestehen ihre Probe, die eingesetzte Formel aber nicht (Rundung über
    /// viele Schritte).
    ProbeGescheitert,
}

/// Der Rechengang einer gelösten Frage: je Teil ein Schritt, in Lösereihenfolge.
#[derive(Debug, Clone)]
pub struct Rechengang {
    schritte: Vec<Schritt>,
    /// Je Schritt: Größen, von denen er abhängt (Ports seiner Blöcke ohne die eigenen).
    abhaengig: Vec<Vec<GroesseId>>,
    /// Schritt jeder Unbekannten.
    schritt_von: HashMap<GroesseId, usize>,
    /// Gelöste Werte des Ausschnitts.
    werte: Belegung,
    /// Maß jeder Unbekannten, für die Probe.
    masse: HashMap<GroesseId, Mass>,
}

impl Rechengang {
    /// Baut den Rechengang aus den Teilen der Frage in ihrer Reihenfolge. Zusatzblöcke
    /// zählen wie Modellblöcke.
    #[must_use]
    pub fn aus(loesung: &Loesung<'_, '_>) -> Self {
        let frage = loesung.ort().frage();
        let werte = loesung.belegung();
        let teile = frage.teile();
        let mut schritte = Vec::with_capacity(teile.len());
        let mut abhaengig = Vec::with_capacity(teile.len());
        let mut schritt_von = HashMap::with_capacity(teile.len());
        let mut masse = HashMap::with_capacity(teile.len());
        for (i, teil) in teile.iter().enumerate() {
            let eigene: Vec<GroesseId> = teil.groessen().collect();
            let mut ports: Vec<GroesseId> = teil
                .bloecke()
                .flat_map(|b| frage.ports(b))
                .filter(|g| !eigene.contains(g))
                .collect();
            ports.sort_unstable();
            ports.dedup();
            abhaengig.push(ports);
            for g in &eigene {
                schritt_von.insert(*g, i);
                masse.insert(*g, loesung.mass_oder_log(*g));
            }
            let schritt = match teil.paare() {
                [(block, groesse)] => {
                    let mass = loesung.mass_oder_log(*groesse);
                    let wahl = Wahl {
                        fall: loesung.fall(*block),
                        segment: loesung.segment(*block),
                        wahlen: loesung.ort().wahlen(),
                    };
                    match umgestellt(frage, *block, *groesse, &werte, mass, wahl) {
                        Ok((ausdruck, gueltigkeit)) => Schritt::Formel {
                            groesse: *groesse,
                            block: *block,
                            ausdruck,
                            gueltigkeit,
                        },
                        Err(grund) => Schritt::Numerisch {
                            groesse: *groesse,
                            block: *block,
                            grund,
                        },
                    }
                }
                paare => Schritt::Gemeinsam {
                    paare: paare.to_vec(),
                },
            };
            schritte.push(schritt);
        }
        Self {
            schritte,
            abhaengig,
            schritt_von,
            werte,
            masse,
        }
    }

    /// Alle Schritte in Lösereihenfolge.
    #[must_use]
    pub fn schritte(&self) -> &[Schritt] {
        &self.schritte
    }

    /// Der Schritt, der eine Unbekannte bestimmt.
    #[must_use]
    pub fn schritt(&self, groesse: GroesseId) -> Option<&Schritt> {
        self.schritt_von
            .get(&groesse)
            .and_then(|i| self.schritte.get(*i))
    }

    /// Die Schritte, von denen `goal` abhängt, in Lösereihenfolge, und die bekannten Größen,
    /// die darin vorkommen. Strukturell: dieselben bekannten Größen, auf die die Lösung
    /// eine Wirkung für `goal` bestimmt. Einzige Ausnahme: Ist die Wirkung eines früheren
    /// Teils am Ort genau null (etwa `y = x^2` bei `x = 0`), übergeht die Lösung dessen
    /// bekannte Größen, der Weg nennt sie. `None`, wenn `goal` keine Unbekannte der Frage ist.
    #[must_use]
    pub fn fuer(&self, ziel: GroesseId) -> Option<Weg<'_>> {
        let (indizes, bekannt) = self.weg(ziel)?;
        let schritte = indizes
            .iter()
            .filter_map(|i| self.schritte.get(*i))
            .collect();
        Some(Weg { schritte, bekannt })
    }

    /// Schrittnummern des Wegs zu `goal`, aufsteigend, und seine bekannten Größen.
    fn weg(&self, ziel: GroesseId) -> Option<(Vec<usize>, Vec<GroesseId>)> {
        let start = *self.schritt_von.get(&ziel)?;
        let mut besucht = vec![false; self.schritte.len()];
        let mut offen = vec![start];
        let mut indizes = Vec::new();
        let mut bekannt = BTreeSet::new();
        if let Some(b) = besucht.get_mut(start) {
            *b = true;
        }
        while let Some(i) = offen.pop() {
            indizes.push(i);
            for g in self.abhaengig.get(i).map_or(&[][..], Vec::as_slice) {
                match self.schritt_von.get(g) {
                    Some(&j) => {
                        if let Some(b) = besucht.get_mut(j)
                            && !*b
                        {
                            *b = true;
                            offen.push(j);
                        }
                    }
                    None => {
                        bekannt.insert(*g);
                    }
                }
            }
        }
        indizes.sort_unstable();
        Some((indizes, bekannt.into_iter().collect()))
    }

    /// Die eingesetzte Formel von `goal`. `None`, wenn `goal` keine Unbekannte der Frage
    /// ist. Die Knotenzahl wird ohne Aufbau des Baums bestimmt; der Aufwand ist linear in der
    /// Länge des Wegs.
    #[must_use]
    pub fn eingesetzt(&self, ziel: GroesseId) -> Option<Eingesetzt> {
        let (indizes, _) = self.weg(ziel)?;
        let mut formeln = Vec::with_capacity(indizes.len());
        let mut gesamt_gueltig = Gueltigkeit::Allgemein;
        for i in &indizes {
            match self.schritte.get(*i)? {
                Schritt::Formel {
                    ausdruck,
                    gueltigkeit,
                    ..
                } => {
                    gesamt_gueltig = gesamt_gueltig.und(gueltigkeit.clone());
                    formeln.push((*i, ausdruck));
                }
                andere @ (Schritt::Numerisch { .. } | Schritt::Gemeinsam { .. }) => {
                    return Some(Eingesetzt::NichtGeschlossen {
                        schritt: andere.clone(),
                    });
                }
            }
        }
        // Knoten je Schritt: eine Größe eines früheren Schritts zählt mit dessen Knoten.
        let mut knoten: HashMap<usize, u64> = HashMap::with_capacity(formeln.len());
        for (i, ausdruck) in &formeln {
            let zahl = gewichtet(ausdruck, &|g| {
                self.schritt_von
                    .get(&g)
                    .and_then(|j| knoten.get(j))
                    .copied()
                    .unwrap_or(1)
            });
            knoten.insert(*i, zahl);
        }
        let ende = *self.schritt_von.get(&ziel)?;
        let gesamt = *knoten.get(&ende)?;
        if gesamt > GRENZE_EINGESETZT {
            return Some(Eingesetzt::ZuGross { knoten: gesamt });
        }
        let mut gebaut: HashMap<usize, Ausdruck> = HashMap::with_capacity(formeln.len());
        for (i, ausdruck) in &formeln {
            let neu = ersetzt(ausdruck, &|g| {
                self.schritt_von
                    .get(&g)
                    .and_then(|j| gebaut.get(j))
                    .cloned()
            });
            gebaut.insert(*i, neu);
        }
        let formel = gebaut.remove(&ende)?.vereinfacht();
        let mass = *self.masse.get(&ziel)?;
        let soll = self.werte.wert(ziel)?;
        Some(if trifft(&formel, &self.werte, soll, mass) {
            Eingesetzt::Geschlossen {
                ausdruck: formel,
                gueltigkeit: gesamt_gueltig,
            }
        } else {
            Eingesetzt::ProbeGescheitert
        })
    }

    /// Der Rechengang als Text, eine Zeile je Schritt: `quantity = ausdruck` oder ein Satz
    /// mit Block und Grund. Für Tests und Fehlersuche; Texte für Menschen sind Sache der
    /// Oberfläche.
    #[must_use]
    pub fn text(&self, frage: &GepruefteFrage<'_>) -> String {
        let name = |g: GroesseId| frage.name(g);
        let mut text = String::new();
        for schritt in &self.schritte {
            let _ = match schritt {
                Schritt::Formel {
                    groesse,
                    ausdruck,
                    gueltigkeit,
                    ..
                } => writeln!(
                    text,
                    "{} = {}{}",
                    name(*groesse).unwrap_or("?"),
                    ausdruck.schreibe(&name),
                    gueltigkeit_text(gueltigkeit, frage)
                ),
                Schritt::Numerisch {
                    groesse,
                    block,
                    grund,
                } => schreibe_zeile!(
                    text,
                    "{} numerisch aus \"{}\": {grund}",
                    "{} numerically from \"{}\": {grund}",
                    name(*groesse).unwrap_or("?"),
                    frage.blockname(*block)
                ),
                Schritt::Gemeinsam { paare } => {
                    let groessen: Vec<&str> =
                        paare.iter().map(|(_, g)| name(*g).unwrap_or("?")).collect();
                    let bloecke: Vec<String> = paare
                        .iter()
                        .map(|(b, _)| format!("\"{}\"", frage.blockname(*b)))
                        .collect();
                    schreibe_zeile!(
                        text,
                        "{} gemeinsam numerisch aus {}",
                        "{} jointly numerically from {}",
                        groessen.join(", "),
                        bloecke.join(", ")
                    )
                }
            };
        }
        text
    }
}

/// Zusatz zu einer Formel im Text des Rechengangs: die Fälle und Segmente, in denen sie
/// gilt; leer ohne beides.
#[expect(
    clippy::too_many_lines,
    reason = "eine Meldung je Fall, in zwei Sprachen"
)]
fn gueltigkeit_text(gueltigkeit: &Gueltigkeit, frage: &GepruefteFrage<'_>) -> String {
    match gueltigkeit {
        Gueltigkeit::Allgemein | Gueltigkeit::AstDesOrts => String::new(),
        Gueltigkeit::FuerDieWahl { wahlen, dazu } => {
            let modell = frage.modell();
            let namen: Vec<String> = wahlen
                .iter()
                .map(|w| {
                    let auswahl = modell.auswahl(w.auswahl);
                    formatiere!(
                        "für die Wahl {} ({})",
                        "for the pick {} ({})",
                        auswahl
                            .and_then(|a| a.zeilenname(w.zeile))
                            .map_or_else(|| (w.zeile + 1).to_string(), str::to_owned),
                        auswahl.map_or("?", |a| a.name())
                    )
                })
                .collect();
            let rest = gueltigkeit_text(dazu, frage);
            let rest = rest
                .trim()
                .strip_prefix('(')
                .and_then(|r| r.strip_suffix(')'))
                .map(|r| format!(", {r}"))
                .unwrap_or_default();
            format!(" ({}{rest})", namen.join(", "))
        }
        Gueltigkeit::ImFall {
            faelle,
            segmente,
            ast_des_orts,
        }
        | Gueltigkeit::NaheBezug {
            faelle,
            segmente,
            ast_des_orts,
        } => {
            let faelle = faelle.iter().map(|wahl| {
                let fall = match frage.seiten(wahl.block) {
                    Some(Seiten::Faelle(f)) => f.fall(wahl.fall).map(|f| f.name().to_owned()),
                    Some(
                        Seiten::Gleichung(..)
                        | Seiten::Ungleichung(..)
                        | Seiten::Kennlinie(_)
                        | Seiten::Staerke(_)
                        | Seiten::Katalogspalte { .. }
                        | Seiten::Keine,
                    )
                    | None => None,
                };
                formatiere!(
                    "im Fall {} von {}",
                    "in case {} of {}",
                    fall.unwrap_or_else(|| (wahl.fall + 1).to_string()),
                    frage.blockname(wahl.block)
                )
            });
            let segmente = segmente.iter().map(|wahl| {
                let enden = match frage.seiten(wahl.block) {
                    Some(Seiten::Kennlinie(k)) => k.enden(wahl.segment),
                    Some(
                        Seiten::Gleichung(..)
                        | Seiten::Ungleichung(..)
                        | Seiten::Faelle(_)
                        | Seiten::Staerke(_)
                        | Seiten::Katalogspalte { .. }
                        | Seiten::Keine,
                    )
                    | None => None,
                };
                let wo = enden.map_or_else(
                    || (wahl.segment + 1).to_string(),
                    |((x0, _), (x1, _))| formatiere!("{x0} bis {x1}", "{x0} to {x1}"),
                );
                formatiere!(
                    "im Segment {wo} von {}",
                    "in segment {wo} of {}",
                    frage.blockname(wahl.block)
                )
            });
            let bezug = matches!(gueltigkeit, Gueltigkeit::NaheBezug { .. }).then(|| {
                frage.bezug().map_or_else(
                    || t!("nahe dem Bezug", "near the reference").to_owned(),
                    |p| formatiere!("nahe dem Bezug {}", "near the reference {}", p.name()),
                )
            });
            let namen: Vec<String> = bezug.into_iter().chain(faelle).chain(segmente).collect();
            format!(
                " ({}{})",
                namen.join(", "),
                if *ast_des_orts {
                    t!(
                        ", nur auf dem Ast des Orts",
                        ", only on the branch of the location"
                    )
                } else {
                    ""
                }
            )
        }
    }
}

/// Knoten eines Ausdrucks, eine Größe mit dem Gewicht `per`, gesättigt.
fn gewichtet(ausdruck: &Ausdruck, je: &impl Fn(GroesseId) -> u64) -> u64 {
    match ausdruck {
        Ausdruck::Zahl(_) | Ausdruck::Pi | Ausdruck::ZahlMitEinheit { .. } => 1,
        Ausdruck::Groesse(g) => je(*g),
        Ausdruck::Umgerechnet { innen, .. } => gewichtet(innen, je),
        Ausdruck::Neg(a) | Ausdruck::Fkt(_, a) => gewichtet(a, je).saturating_add(1),
        Ausdruck::Add(a, b)
        | Ausdruck::Sub(a, b)
        | Ausdruck::Mul(a, b)
        | Ausdruck::Div(a, b)
        | Ausdruck::Pot(a, b)
        | Ausdruck::Extrem(_, a, b) => gewichtet(a, je)
            .saturating_add(gewichtet(b, je))
            .saturating_add(1),
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => [links, rechts, dann, sonst]
            .into_iter()
            .fold(1_u64, |summe, t| summe.saturating_add(gewichtet(t, je))),
        Ausdruck::Feld(k) => k
            .teile()
            .into_iter()
            .fold(1_u64, |summe, t| summe.saturating_add(gewichtet(t, je))),
    }
}

/// Der Ausdruck mit jeder Größe, für die `neu` einen Ausdruck gibt, durch diesen ersetzt.
fn ersetzt(ausdruck: &Ausdruck, neu: &impl Fn(GroesseId) -> Option<Ausdruck>) -> Ausdruck {
    let b = |a: &Ausdruck| Box::new(ersetzt(a, neu));
    match ausdruck {
        Ausdruck::Zahl(_) | Ausdruck::Pi | Ausdruck::ZahlMitEinheit { .. } => ausdruck.clone(),
        Ausdruck::Groesse(g) => neu(*g).unwrap_or(Ausdruck::Groesse(*g)),
        Ausdruck::Umgerechnet {
            innen,
            faktor,
            versatz,
        } => Ausdruck::Umgerechnet {
            innen: b(innen),
            faktor: *faktor,
            versatz: *versatz,
        },
        Ausdruck::Neg(a) => Ausdruck::Neg(b(a)),
        Ausdruck::Fkt(f, a) => Ausdruck::Fkt(*f, b(a)),
        Ausdruck::Add(x, y) => Ausdruck::Add(b(x), b(y)),
        Ausdruck::Sub(x, y) => Ausdruck::Sub(b(x), b(y)),
        Ausdruck::Mul(x, y) => Ausdruck::Mul(b(x), b(y)),
        Ausdruck::Div(x, y) => Ausdruck::Div(b(x), b(y)),
        Ausdruck::Pot(x, y) => Ausdruck::Pot(b(x), b(y)),
        Ausdruck::Extrem(e, x, y) => Ausdruck::Extrem(*e, b(x), b(y)),
        Ausdruck::Zweig {
            links,
            rechts,
            dann,
            sonst,
        } => Ausdruck::Zweig {
            links: b(links),
            rechts: b(rechts),
            dann: b(dann),
            sonst: b(sonst),
        },
        Ausdruck::Feld(k) => {
            let mut neu_k = (**k).clone();
            for t in neu_k.teile_mut() {
                *t = ersetzt(t, neu);
            }
            Ausdruck::Feld(Box::new(neu_k))
        }
    }
}

/// `true`, wenn `formel` am Ort den Wert `soll` trifft ([`GENAUIGKEIT_PROBE`]).
fn trifft(formel: &Ausdruck, werte: &Belegung, soll: f64, mass: Mass) -> bool {
    let Some(ist) = formel.wert(&|g| werte.wert(g)) else {
        return false;
    };
    if !ist.is_finite() {
        return false;
    }
    let abweichung = match mass {
        Mass::Log => (ist / soll - 1.0).abs(),
        Mass::Linear { breite } => (ist - soll).abs() / breite,
    };
    abweichung <= GENAUIGKEIT_PROBE
}

/// Aktiver Fall und aktives Segment eines Blocks am Ort.
#[derive(Debug, Clone, Copy)]
struct Wahl<'w> {
    fall: Option<usize>,
    segment: Option<usize>,
    wahlen: &'w [(AuswahlId, usize)],
}

/// Die Gleichung eines Segments einer Kennlinie: `y = y0 + m * (x - x0)`.
fn segmentgleichung(kennlinie: &Kennlinie, segment: usize) -> Option<(Ausdruck, Ausdruck)> {
    let ((x0, y0), _) = kennlinie.enden(segment)?;
    let m = kennlinie.steigung(segment)?;
    let zahl = |z: f64| Box::new(Ausdruck::Zahl(z));
    let anstieg = Ausdruck::Mul(
        zahl(m),
        Box::new(Ausdruck::Sub(
            Box::new(Ausdruck::Groesse(kennlinie.x())),
            zahl(x0),
        )),
    );
    Some((
        Ausdruck::Groesse(kennlinie.y()),
        Ausdruck::Add(zahl(y0), Box::new(anstieg)),
    ))
}

/// Die Gleichung eines Blocks nach `u` umgestellt, vereinfacht und am Ort geprüft. Von
/// einem Fallblock die Gleichung des aktiven Falls, von einer Kennlinie die des aktiven
/// Segments; die Formel gilt dann nur dort.
fn umgestellt(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    u: GroesseId,
    werte: &Belegung,
    mass: Mass,
    wahl: Wahl<'_>,
) -> Result<(Ausdruck, Gueltigkeit), Grund> {
    let segment_seiten: (Ausdruck, Ausdruck);
    let (links, rechts, dort) = match frage.seiten(block) {
        Some(Seiten::Gleichung(links, rechts)) => (links, rechts, Gueltigkeit::Allgemein),
        Some(Seiten::Faelle(faelle)) => {
            let nummer = wahl.fall.ok_or(Grund::Intern)?;
            let eintrag = faelle.fall(nummer).ok_or(Grund::Intern)?;
            // Eine Spalte mit Formeln einer Variantentabelle: Ihr Fall ist die Zeile, die
            // Formel gilt für die Wahl wie der Wert einer Spalte von Zahlen.
            let zeile_der_tabelle = match (block, eintrag.bedingung()) {
                (Blockkennung::Modell(id), crate::fall::Bedingung::Wenn { ist, .. })
                    if frage.modell().katalog_von(id).is_some() =>
                {
                    ist.first().copied()
                }
                _ => None,
            };
            let dort = match zeile_der_tabelle {
                Some(wahl) => Gueltigkeit::FuerDieWahl {
                    wahlen: vec![wahl],
                    dazu: Box::new(Gueltigkeit::Allgemein),
                },
                None => Gueltigkeit::ImFall {
                    faelle: vec![Fallwahl {
                        block,
                        fall: nummer,
                    }],
                    segmente: Vec::new(),
                    ast_des_orts: false,
                },
            };
            (eintrag.links(), eintrag.rechts(), dort)
        }
        Some(Seiten::Kennlinie(kennlinie)) => {
            let segment = wahl.segment.ok_or(Grund::Intern)?;
            segment_seiten = segmentgleichung(kennlinie, segment).ok_or(Grund::Intern)?;
            (
                &segment_seiten.0,
                &segment_seiten.1,
                Gueltigkeit::ImFall {
                    faelle: Vec::new(),
                    segmente: vec![Segmentwahl { block, segment }],
                    ast_des_orts: false,
                },
            )
        }
        Some(Seiten::Staerke(ports)) => {
            return staerke_umgestellt(frage, block, ports, u, werte, mass);
        }
        Some(Seiten::Katalogspalte {
            auswahl, werte: w, ..
        }) => {
            let zeile = wahl
                .wahlen
                .iter()
                .find(|(a, _)| *a == auswahl)
                .map(|(_, z)| *z)
                .ok_or(Grund::Intern)?;
            let ausdruck = Ausdruck::Zahl(*w.get(zeile).ok_or(Grund::Intern)?);
            let soll = werte.wert(u).ok_or(Grund::ProbeGescheitert)?;
            return if trifft(&ausdruck, werte, soll, mass) {
                Ok((
                    ausdruck,
                    Gueltigkeit::FuerDieWahl {
                        wahlen: vec![Zeilenwahl { auswahl, zeile }],
                        dazu: Box::new(Gueltigkeit::Allgemein),
                    },
                ))
            } else {
                Err(Grund::ProbeGescheitert)
            };
        }
        Some(Seiten::Ungleichung(..) | Seiten::Keine) | None => {
            return Err(Grund::KeineGleichung);
        }
    };
    let (ausdruck, gueltigkeit) = stelle_um(links, rechts, u, werte)?;
    let gueltigkeit = gueltigkeit.und(dort);
    let ausdruck = ausdruck.vereinfacht();
    let soll = werte.wert(u).ok_or(Grund::ProbeGescheitert)?;
    if trifft(&ausdruck, werte, soll, mass) {
        Ok((ausdruck, gueltigkeit))
    } else {
        Err(Grund::ProbeGescheitert)
    }
}

/// Ein Stärke-Block nach `u` umgestellt: `u = u0 * Π (x_i / x_i0)^(-e_i / e_u)` über die
/// anderen Ports, mit den Werten am Bezug. Gilt nahe dem Bezug.
fn staerke_umgestellt(
    frage: &GepruefteFrage<'_>,
    block: Blockkennung,
    ports: &[StaerkePort],
    u: GroesseId,
    werte: &Belegung,
    mass: Mass,
) -> Result<(Ausdruck, Gueltigkeit), Grund> {
    let bezug = bezugswerte(frage, block, ports).map_err(|_| Grund::Intern)?;
    let (eigen, u0) = bezug
        .iter()
        .find(|(p, _)| p.groesse == u)
        .ok_or(Grund::Intern)?;
    if eigen.exponent.abs() <= 0.0 {
        return Err(Grund::Mehrfach { anzahl: 0 });
    }
    let mut ausdruck = Ausdruck::Zahl(*u0);
    for (port, x0) in bezug.iter().filter(|(p, _)| p.groesse != u) {
        let exponent = -port.exponent / eigen.exponent;
        let verhaeltnis = Ausdruck::Div(
            Box::new(Ausdruck::Groesse(port.groesse)),
            Box::new(Ausdruck::Zahl(*x0)),
        );
        let faktor = if (exponent - 1.0).abs() > 0.0 {
            Ausdruck::Pot(Box::new(verhaeltnis), Box::new(Ausdruck::Zahl(exponent)))
        } else {
            verhaeltnis
        };
        ausdruck = Ausdruck::Mul(Box::new(ausdruck), Box::new(faktor));
    }
    let soll = werte.wert(u).ok_or(Grund::ProbeGescheitert)?;
    if trifft(&ausdruck, werte, soll, mass) {
        Ok((
            ausdruck,
            Gueltigkeit::NaheBezug {
                faelle: Vec::new(),
                segmente: Vec::new(),
                ast_des_orts: false,
            },
        ))
    } else {
        Err(Grund::ProbeGescheitert)
    }
}

/// Stellt `links = rechts` nach `u` um, wenn `u` genau einmal vorkommt: entlang des Pfads
/// zu `u` wird jede Rechnung umgekehrt. Mehrdeutige Umkehrungen nehmen den Ast des gelösten
/// Werts; dann gilt die Formel nur auf dem Ast des Orts.
fn stelle_um(
    links: &Ausdruck,
    rechts: &Ausdruck,
    u: GroesseId,
    werte: &Belegung,
) -> Result<(Ausdruck, Gueltigkeit), Grund> {
    let anzahl = links.vorkommen(u) + rechts.vorkommen(u);
    if anzahl != 1 {
        return Err(Grund::Mehrfach { anzahl });
    }
    let (mut seite, mut andere) = if links.vorkommen(u) == 1 {
        (links, rechts.clone())
    } else {
        (rechts, links.clone())
    };
    let wert = |a: &Ausdruck| a.wert(&|g| werte.wert(g)).unwrap_or(f64::NAN);
    let kiste = |a: Ausdruck| Box::new(a);
    let kopie = |a: &Ausdruck| Box::new(a.clone());
    let mut gueltigkeit = Gueltigkeit::Allgemein;
    loop {
        // `seite = andere`; `seite` enthält `u` genau einmal.
        (seite, andere) = match seite {
            Ausdruck::Groesse(g) if *g == u => return Ok((andere, gueltigkeit)),
            Ausdruck::Zahl(_)
            | Ausdruck::Pi
            | Ausdruck::ZahlMitEinheit { .. }
            | Ausdruck::Groesse(_) => {
                return Err(Grund::Intern);
            }
            Ausdruck::Feld(_) => return Err(Grund::Verlauf),
            Ausdruck::Neg(a) => (&**a, Ausdruck::Neg(kiste(andere))),
            // faktor * a + versatz = andere: a = (andere - versatz) / faktor, unsichtbar
            // wie die Umrechnung selbst.
            Ausdruck::Umgerechnet {
                innen,
                faktor,
                versatz,
            } => (
                &**innen,
                crate::ausdruck::umgerechnet(andere, 1.0 / faktor, -versatz / faktor),
            ),
            Ausdruck::Add(x, y) => {
                if x.vorkommen(u) > 0 {
                    (&**x, Ausdruck::Sub(kiste(andere), kopie(y)))
                } else {
                    (&**y, Ausdruck::Sub(kiste(andere), kopie(x)))
                }
            }
            Ausdruck::Sub(x, y) => {
                if x.vorkommen(u) > 0 {
                    (&**x, Ausdruck::Add(kiste(andere), kopie(y)))
                } else {
                    (&**y, Ausdruck::Sub(kopie(x), kiste(andere)))
                }
            }
            Ausdruck::Mul(x, y) => {
                if x.vorkommen(u) > 0 {
                    (&**x, Ausdruck::Div(kiste(andere), kopie(y)))
                } else {
                    (&**y, Ausdruck::Div(kiste(andere), kopie(x)))
                }
            }
            Ausdruck::Div(x, y) => {
                if x.vorkommen(u) > 0 {
                    (&**x, Ausdruck::Mul(kiste(andere), kopie(y)))
                } else {
                    (&**y, Ausdruck::Div(kopie(x), kiste(andere)))
                }
            }
            Ausdruck::Pot(x, y) => {
                if x.vorkommen(u) > 0 {
                    // Nur ein Exponent, der keine ganze Zahl ist, lässt einer reellen Basis
                    // kein zweites Vorzeichen.
                    if !matches!(&**y, Ausdruck::Zahl(n) if n.fract() != 0.0) {
                        gueltigkeit = Gueltigkeit::AstDesOrts;
                    }
                    let o = wert(&andere);
                    (&**x, wurzel(andere, y, wert(x), o))
                } else {
                    // x^y = o: y = ln(o) / ln(x)
                    let zaehler = Ausdruck::Fkt(Funktion::Ln, kiste(andere));
                    let nenner = Ausdruck::Fkt(Funktion::Ln, kopie(x));
                    (&**y, Ausdruck::Div(kiste(zaehler), kiste(nenner)))
                }
            }
            Ausdruck::Fkt(Funktion::Abs, _) | Ausdruck::Extrem(..) | Ausdruck::Zweig { .. } => {
                return Err(Grund::Knick);
            }
            Ausdruck::Fkt(f, a) => {
                if matches!(f, Funktion::Sin | Funktion::Cos | Funktion::Tan) {
                    gueltigkeit = Gueltigkeit::AstDesOrts;
                }
                (&**a, umkehrung(*f, andere, wert(a))?)
            }
        };
    }
}

/// `x` aus `x^y = o` auf dem Ast des gelösten Werts `x0`: der Betrag als Wurzel aus `|o|`,
/// das Vorzeichen das von `x0`. `o0` ist der Wert von `o` am Ort.
fn wurzel(o: Ausdruck, y: &Ausdruck, x0: f64, o0: f64) -> Ausdruck {
    let innen = if o0 < 0.0 {
        Ausdruck::Neg(Box::new(o))
    } else {
        o
    };
    let betrag = if matches!(y, Ausdruck::Zahl(n) if (n - 2.0).abs() < f64::EPSILON) {
        Ausdruck::Fkt(Funktion::Sqrt, Box::new(innen))
    } else {
        let kehrwert = Ausdruck::Div(Box::new(Ausdruck::Zahl(1.0)), Box::new(y.clone()));
        Ausdruck::Pot(Box::new(innen), Box::new(kehrwert))
    };
    if x0 < 0.0 {
        Ausdruck::Neg(Box::new(betrag))
    } else {
        betrag
    }
}

/// `a` aus `f(a) = o`. Winkelfunktionen nur mit dem Hauptwert der Umkehrung: liegt der
/// gelöste Wert `a0` nicht darin, [`Grund::AndererAst`].
fn umkehrung(f: Funktion, o: Ausdruck, a0: f64) -> Result<Ausdruck, Grund> {
    let toleranz = 1e-12 * (1.0 + a0.abs());
    let im_ast = |unten: f64, oben: f64| a0 >= unten - toleranz && a0 <= oben + toleranz;
    let fkt = |g: Funktion, o: Ausdruck| Ausdruck::Fkt(g, Box::new(o));
    Ok(match f {
        Funktion::Exp => fkt(Funktion::Ln, o),
        Funktion::Ln => fkt(Funktion::Exp, o),
        Funktion::Sqrt => Ausdruck::Pot(Box::new(o), Box::new(Ausdruck::Zahl(2.0))),
        Funktion::Asin => fkt(Funktion::Sin, o),
        Funktion::Acos => fkt(Funktion::Cos, o),
        Funktion::Atan => fkt(Funktion::Tan, o),
        Funktion::Sin if im_ast(-FRAC_PI_2, FRAC_PI_2) => fkt(Funktion::Asin, o),
        Funktion::Cos if im_ast(0.0, PI) => fkt(Funktion::Acos, o),
        Funktion::Tan if im_ast(-FRAC_PI_2, FRAC_PI_2) => fkt(Funktion::Atan, o),
        Funktion::Sin | Funktion::Cos | Funktion::Tan => return Err(Grund::AndererAst),
        Funktion::Abs => return Err(Grund::Knick),
    })
}

/// Ein Term der Näherung: der Einfluss einer bekannten Größe am Ort.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Term {
    groesse: GroesseId,
    x0: f64,
    einfluss: Einfluss,
}

impl Term {
    /// Die bekannte Größe.
    #[must_use]
    pub fn groesse(&self) -> GroesseId {
        self.groesse
    }

    /// Ihr Wert am Ort.
    #[must_use]
    pub fn x0(&self) -> f64 {
        self.x0
    }

    /// Ihr Einfluss am Ort; seine Form ergibt sich aus den Wertarten.
    #[must_use]
    pub fn einfluss(&self) -> Einfluss {
        self.einfluss
    }

    /// Beitrag zu `ln z` (gesuchte positiv) oder zu `z` (gesuchte mit Vorzeichen):
    /// `wert * ln(x/x0)` für positive `x`, `wert * (x - x0)` für `x` mit Vorzeichen.
    fn beitrag(&self, x: f64) -> f64 {
        let wert = self.einfluss.wert();
        match self.einfluss.form() {
            Wirkform::Exponent | Wirkform::EinheitenJeRelativ => wert * (x / self.x0).ln(),
            Wirkform::RelativJeEinheit | Wirkform::Steigung => wert * (x - self.x0),
        }
    }
}

/// Näherung einer gesuchten Größe am Ort aus den Einflüssen der Lösung:
///
/// - gesuchte positiv: `z ≈ z0 · Π (x/x0)^e · exp(Σ r·(x − x0))`, mit dem Exponenten `e`
///   für positive `x` und `r` relativ je Einheit für `x` mit Vorzeichen;
/// - gesuchte mit Vorzeichen: `z ≈ z0 + Σ w·ln(x/x0) + Σ s·(x − x0)`.
///
/// Die Terme sind nach dem Betrag des bezogenen Einflusses geordnet; bekannte Größen ohne
/// Einfluss ([`Richtung::KeinEinfluss`]) fehlen. Wie weit die Näherung trägt, sagt sie nicht;
/// das zeigt der Verlauf je Größe.
#[derive(Debug, Clone, PartialEq)]
pub struct Naeherung {
    ziel: GroesseId,
    z0: f64,
    wertart: Wertart,
    terme: Vec<Term>,
}

impl Naeherung {
    /// Näherung von `goal` am Ort. `None`, wenn `goal` kein Ziel der Frage ist.
    #[must_use]
    pub fn aus(loesung: &Loesung<'_, '_>, ziel: GroesseId) -> Option<Self> {
        let z0 = loesung.wert(ziel)?;
        let wertart = loesung.mass(ziel)?.wertart();
        let mut terme = Vec::new();
        for (groesse, _) in loesung.wirkungen(ziel)? {
            let einfluss = loesung.einfluss(ziel, groesse)?;
            if einfluss.richtung() == Richtung::KeinEinfluss {
                continue;
            }
            terme.push(Term {
                groesse,
                x0: loesung.wert(groesse)?,
                einfluss,
            });
        }
        terme.sort_by(|a, b| {
            b.einfluss
                .bezogen()
                .abs()
                .total_cmp(&a.einfluss.bezogen().abs())
        });
        Some(Self {
            ziel,
            z0,
            wertart,
            terme,
        })
    }

    /// Die gesuchte Größe.
    #[must_use]
    pub fn ziel(&self) -> GroesseId {
        self.ziel
    }

    /// Ihr Wert am Ort.
    #[must_use]
    pub fn z0(&self) -> f64 {
        self.z0
    }

    /// Ihre Wertart; sie bestimmt die Form der Näherung.
    #[must_use]
    pub fn wertart(&self) -> Wertart {
        self.wertart
    }

    /// Terme je bekannter Größe mit Einfluss, nach Betrag des bezogenen Einflusses.
    #[must_use]
    pub fn terme(&self) -> &[Term] {
        &self.terme
    }

    /// Wert der Näherung für die Werte in `belegung`. Eine Größe ohne Wert in `belegung`
    /// bleibt auf ihrem Wert am Ort. `None`, wenn das Ergebnis nicht endlich ist (etwa eine
    /// positive Größe mit einem Wert ≤ 0).
    #[must_use]
    pub fn wert(&self, belegung: &Belegung) -> Option<f64> {
        let summe: f64 = self
            .terme
            .iter()
            .map(|t| t.beitrag(belegung.wert(t.groesse).unwrap_or(t.x0)))
            .sum();
        let wert = match self.wertart {
            Wertart::Positiv => self.z0 * summe.exp(),
            Wertart::MitVorzeichen => self.z0 + summe,
        };
        wert.is_finite().then_some(wert)
    }
}
